//! Messages in and out, L1.
//!
//! [`parse`] reads a raw RFC 5322 message (an `.eml` file, an IMAP `BODY[]`) into a
//! [`Message`] through Stalwart's `mail-parser` (Apache-2.0 OR MIT). HTML is read into safe
//! formatted text by [`html`]; nothing remote is fetched. [`write`] turns a message being sent into RFC 5322 text:
//! UTF-8 headers as RFC 2047 encoded words, the body as base64 when it is not plain ASCII, and no
//! header value can carry a line break (header injection). A meeting invitation's `text/calendar`
//! part is kept in [`Message::invite`]; a message carrying one is written as
//! `multipart/alternative` with the calendar as its second part (iMIP, RFC 6047).
//! [`archive`] writes messages for keeping outside the app: `.eml` text and mbox files.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::sync::Arc;

use ibercorreo_core::mail::{Attachment, MAX_INVITE_BYTES};
use ibercorreo_core::{Address, Content, Date, DateTime, Error, FolderId, MAX_FIELD_LEN, Message, MessageId, Result, clamp_text};
use mail_parser::{MessageParser, MimeHeaders, PartType};

pub mod archive;
pub mod html;

/// Largest message read: 64 MiB, above what common servers accept (Gmail 25 MB, Exchange Online 150 MB is rare).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
/// Largest body text kept in the model; longer bodies are cut at a char boundary.
pub const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_ADDRESSES: usize = 2_000;
const MAX_ATTACHMENTS: usize = 1_000;

/// Read `raw` as one message placed in `folder` under `id`.
pub fn parse(raw: &[u8], id: MessageId, folder: FolderId) -> Result<Message> {
    read(raw, id, folder, false).map(|(m, _)| m)
}

/// [`parse`], and the contents of the message's attachments, one per [`Message::attachments`]
/// entry in the same order (decoded from their transfer encoding).
pub fn parse_with_files(raw: &[u8], id: MessageId, folder: FolderId) -> Result<(Message, Vec<Vec<u8>>)> {
    read(raw, id, folder, true)
}

fn read(raw: &[u8], id: MessageId, folder: FolderId, keep_files: bool) -> Result<(Message, Vec<Vec<u8>>)> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Err(Error::TooLarge { what: "message", size: raw.len(), limit: MAX_MESSAGE_BYTES });
    }
    let parsed = MessageParser::default().parse(raw).ok_or_else(|| Error::invalid("message", "not an RFC 5322 message"))?;
    let mut m = Message::new(id, folder);
    m.from = parsed.from().and_then(|a| addresses(a).into_iter().next());
    m.to = parsed.to().map(addresses).unwrap_or_default();
    m.cc = parsed.cc().map(addresses).unwrap_or_default();
    m.set_subject(&unmangled(parsed.subject().unwrap_or("")));
    m.date = parsed.date().and_then(convert_date);
    let ids = ibercorreo_core::mail::ThreadIds {
        message_id: parsed.message_id().and_then(ibercorreo_core::mail::clean_message_id),
        references: reference_ids(&parsed),
    };
    m.set_thread(&ids);
    let html = parsed.html_part(0).and_then(|p| match &p.body {
        PartType::Html(h) => Some(read_again(&parsed, p, h.as_ref())),
        _ => None,
    });
    let rich = html.as_deref().map(html::to_rich);
    // HTML-only mail: the plain text comes from the same safe reading, without hidden preheaders.
    let text_is_html = parsed.text_part(0).is_some_and(|p| matches!(p.body, PartType::Html(_)));
    let body = match (&rich, text_is_html) {
        (Some(rich), true) => rich.to_text(),
        _ => match (parsed.text_part(0), parsed.body_text(0)) {
            (Some(part), Some(text)) => read_again(&parsed, part, &text).into_owned(),
            (_, text) => text.map(|b| b.into_owned()).unwrap_or_default(),
        },
    };
    let body = clamp_text(&body.replace("\r\n", "\n"), MAX_BODY_BYTES).to_string();
    let parts: Vec<&mail_parser::MessagePart<'_>> = parsed
        .attachments()
        // An invitation's calendar sent as an alternative to the text is not a file (it is kept
        // in `invite` below); one attached under a name still shows.
        .filter(|part| file_name(part).is_some() || !is_calendar(part))
        .take(MAX_ATTACHMENTS)
        .collect();
    let files = if keep_files { parts.iter().map(|part| part.contents().to_vec()).collect() } else { Vec::new() };
    m.attachments = parts
        .iter()
        .map(|part| Attachment {
            name: clamp_text(&unmangled(file_name(part).as_deref().unwrap_or("attachment")), 1024).to_string(),
            mime_type: part
                .content_type()
                .map(|ct| match ct.subtype() {
                    Some(sub) => format!("{}/{}", ct.ctype(), sub),
                    None => ct.ctype().to_string(),
                })
                .unwrap_or_else(|| "application/octet-stream".into()),
            size: part.contents().len(),
            sha256: None,
            content_id: part.content_id().and_then(ibercorreo_core::mail::content_id_key),
        })
        .collect();
    m.set_content(Arc::new(Content { body, rich, invite: invite(&parsed), ids }));
    Ok((m, files))
}

/// A text part whose bytes are not UTF-8 and whose charset was not one the reader knows comes out
/// as `\u{fffd}` signs. Its bytes are read as Latin-1 instead (every byte a letter, so nothing is
/// lost), and then as Cyrillic if they look like it ([`unmangled`]). Text that read cleanly is
/// only passed through [`unmangled`].
fn read_again<'a>(parsed: &mail_parser::Message<'_>, part: &mail_parser::MessagePart<'_>, text: &'a str) -> std::borrow::Cow<'a, str> {
    // The part's own bytes, which are the text only when it was sent as 7bit, 8bit or binary.
    let plain = part.content_transfer_encoding().is_none_or(|e| ["7bit", "8bit", "binary"].iter().any(|p| e.eq_ignore_ascii_case(p)));
    let bytes = parsed.raw_message().get(part.raw_body_offset() as usize..part.raw_end_offset() as usize).unwrap_or_default();
    // A part that says it is UTF-8 is that, with a damaged byte or two: the rest stays as read (a
    // Latin-1 reading of it would turn all of its Cyrillic into noise).
    let says_utf8 =
        part.content_type().and_then(|c| c.attribute("charset")).is_some_and(|c| c.eq_ignore_ascii_case("utf-8") || c.eq_ignore_ascii_case("utf8"));
    if plain && !says_utf8 && text.contains('\u{fffd}') && std::str::from_utf8(bytes).is_err() {
        let latin: String = bytes.iter().map(|&b| char::from(b)).collect();
        return unmangled(&latin).into_owned().into();
    }
    unmangled(text)
}

/// The name of an attachment. A part may give it twice, as `filename="plain.pdf"` and the RFC 2231
/// `filename*=UTF-8''…` that `mail-parser` reads into a second `filename`; the one with the
/// letters the other cannot hold (the 2231 form, which RFC 6266 says wins) is taken.
fn file_name(part: &mail_parser::MessagePart<'_>) -> Option<String> {
    let from = |attrs: Option<&Vec<mail_parser::Attribute<'_>>>, key: &str| -> Vec<String> {
        attrs.map(|a| a.as_slice()).unwrap_or_default().iter().filter(|a| a.name.eq_ignore_ascii_case(key)).map(|a| a.value.to_string()).collect()
    };
    let mut names = from(part.content_disposition().and_then(|d| d.attributes.as_ref()), "filename");
    names.extend(from(part.content_type().and_then(|c| c.attributes.as_ref()), "name"));
    names.iter().find(|n| !n.is_ascii()).or_else(|| names.first()).cloned().or_else(|| part.attachment_name().map(str::to_string))
}

/// Text that was sent in Cyrillic with the wrong (or no) charset: a windows-1251 or KOI8-U body
/// labelled `us-ascii` or `iso-8859-1` reads as `Ïðèâ³ò`. When nearly every letter is one of the
/// accented ones a Latin-1 reading gives for Cyrillic bytes, the bytes are read again as the
/// Cyrillic charset their capitals and small letters fit. Anything else comes back unchanged.
fn unmangled(text: &str) -> std::borrow::Cow<'_, str> {
    // Any character above U+00FF means a charset that was read right.
    let (mut letters, mut high, mut upper_half, mut lower_half) = (0usize, 0usize, 0usize, 0usize);
    for c in text.chars() {
        let code = u32::from(c);
        if code > 0xFF {
            return text.into();
        }
        if c.is_ascii_alphabetic() {
            letters += 1;
        } else if code >= 0xC0 {
            letters += 1;
            high += 1;
            if code >= 0xE0 {
                upper_half += 1;
            } else {
                lower_half += 1;
            }
        } else if code >= 0x80 && !(0xA0..0xC0).contains(&code) {
            // A C1 control: not text that any of these charsets gives.
            return text.into();
        }
    }
    if high < 4 || high * 10 < letters * 7 {
        return text.into();
    }
    // Small letters sit at E0–FF in windows-1251 and at C0–DF in KOI8-U.
    let koi8 = lower_half > upper_half;
    text.chars().map(|c| u8::try_from(u32::from(c)).map_or('?', |b| if koi8 { koi8u_char(b) } else { cp1251_char(b) })).collect::<String>().into()
}

fn cp1251_char(b: u8) -> char {
    match b {
        0xC0..=0xFF => char::from_u32(0x0410 + u32::from(b - 0xC0)).unwrap_or('?'),
        0xA8 => 'Ё',
        0xB8 => 'ё',
        0xAA => 'Є',
        0xBA => 'є',
        0xB2 => 'І',
        0xB3 => 'і',
        0xAF => 'Ї',
        0xBF => 'ї',
        0xA5 => 'Ґ',
        0xB4 => 'ґ',
        other => char::from(other),
    }
}

fn koi8u_char(b: u8) -> char {
    const SMALL: [char; 32] = [
        'ю', 'а', 'б', 'ц', 'д', 'е', 'ф', 'г', 'х', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п', 'я', 'р', 'с', 'т', 'у', 'ж', 'в', 'ь', 'ы', 'з', 'ш',
        'э', 'щ', 'ч', 'ъ',
    ];
    match b {
        0xC0..=0xDF => SMALL.get(usize::from(b - 0xC0)).copied().unwrap_or('?'),
        0xE0..=0xFF => SMALL.get(usize::from(b - 0xE0)).and_then(|c| c.to_uppercase().next()).unwrap_or('?'),
        0xA3 => 'ё',
        0xB3 => 'Ё',
        0xA4 => 'є',
        0xB4 => 'Є',
        0xA6 => 'і',
        0xB6 => 'І',
        0xA7 => 'ї',
        0xB7 => 'Ї',
        0xAD => 'ґ',
        0xBD => 'Ґ',
        other => char::from(other),
    }
}

/// The ids this message answers: `References`, then `In-Reply-To` when it names one not already
/// there. The first (the thread's root) and the newest are kept when there are too many.
fn reference_ids(parsed: &mail_parser::Message<'_>) -> Vec<String> {
    use ibercorreo_core::mail::{MAX_REFERENCES, clean_message_id};
    let mut ids: Vec<String> = Vec::new();
    for h in [parsed.references(), parsed.in_reply_to()] {
        let list: Vec<&str> = match h {
            mail_parser::HeaderValue::Text(t) => vec![t.as_ref()],
            mail_parser::HeaderValue::TextList(l) => l.iter().map(|c| c.as_ref()).collect(),
            _ => Vec::new(),
        };
        for raw in list.into_iter().flat_map(str::split_whitespace) {
            if let Some(id) = clean_message_id(raw)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    if ids.len() > MAX_REFERENCES {
        let tail = ids.split_off(ids.len() - (MAX_REFERENCES - 1));
        ids.truncate(1);
        ids.extend(tail);
    }
    ids
}

fn is_calendar(part: &mail_parser::MessagePart<'_>) -> bool {
    part.content_type().is_some_and(|ct| ct.ctype().eq_ignore_ascii_case("text") && ct.subtype().is_some_and(|s| s.eq_ignore_ascii_case("calendar")))
}

/// The first `text/calendar` part, inline or attached (iMIP, RFC 6047 §2.4), when it fits.
fn invite(parsed: &mail_parser::Message<'_>) -> Option<String> {
    let part = parsed.parts.iter().find(|p| is_calendar(p))?;
    let bytes = part.contents();
    if bytes.len() > MAX_INVITE_BYTES {
        return None;
    }
    let text = String::from_utf8_lossy(bytes);
    text.contains("BEGIN:VCALENDAR").then(|| text.into_owned())
}

fn addresses(a: &mail_parser::Address<'_>) -> Vec<Address> {
    a.iter()
        .take(MAX_ADDRESSES)
        .filter_map(|addr| {
            let email = addr.address()?;
            Address::new(addr.name(), email).ok()
        })
        .collect()
}

/// The sender's wall-clock time as written in the `Date:` header (the offset is not applied, so the
/// list shows what the sender saw; time zones arrive in M3).
/// The `Date:` header as UTC: its offset is taken off, so mail from every zone sorts and shows
/// right.
fn convert_date(d: &mail_parser::DateTime) -> Option<DateTime> {
    let date = Date::new(i32::from(d.year), d.month, d.day).ok()?;
    let local = DateTime::new(date, d.hour, d.minute, d.second).ok()?;
    // Offsets beyond ±18 hours are not real; read them as none.
    let offset = (i64::from(d.tz_hour) * 3600 + i64::from(d.tz_minute) * 60).min(18 * 3600);
    let offset = if d.tz_before_gmt { -offset } else { offset };
    DateTime::from_unix(local.to_unix().checked_sub(offset)?).ok()
}

/// What [`write`] needs besides the message itself.
pub struct Outgoing<'a> {
    pub from: &'a Address,
    /// The `Date:` header, already formatted per RFC 5322 (`Thu, 22 Oct 2026 14:05:00 +0000`).
    pub date: &'a str,
    /// Unique part of the `Message-ID:` (the domain comes from the sender's address).
    pub message_id: &'a str,
}

/// A file sent with a message ([`write_with_files`]).
#[derive(Clone, Copy, Debug)]
pub struct OutFile<'a> {
    /// The file's name as the recipient sees it.
    pub name: &'a str,
    /// Its media type (`application/pdf`); anything that is not `type/subtype` is sent as
    /// `application/octet-stream`.
    pub mime_type: &'a str,
    pub bytes: &'a [u8],
}

/// RFC 5322 text for `m`, which says `content`, ready for SMTP `DATA` or saving as `.eml`. Lines
/// end in CRLF.
pub fn write(m: &Message, content: &Content, out: &Outgoing<'_>) -> Result<String> {
    write_with_files(m, content, out, &[])
}

/// [`write`], with `files` attached: the message becomes `multipart/mixed` (RFC 2046 §5.1.3), the
/// text (or the text and its meeting part) first, then each file in base64 with its name in both
/// the RFC 2231 form and the RFC 2047 one older programs read. A whole message larger than
/// [`MAX_MESSAGE_BYTES`] is refused.
pub fn write_with_files(m: &Message, content: &Content, out: &Outgoing<'_>, files: &[OutFile<'_>]) -> Result<String> {
    // Bcc is never written: blind copies go only in the SMTP envelope.
    if m.to.is_empty() && m.cc.is_empty() && m.bcc.is_empty() {
        return Err(Error::invalid("message", "no recipients"));
    }
    let size: usize = files.iter().map(|f| f.bytes.len().div_ceil(3).saturating_mul(4)).fold(0, usize::saturating_add);
    if size > MAX_MESSAGE_BYTES {
        return Err(Error::TooLarge { what: "message", size, limit: MAX_MESSAGE_BYTES });
    }
    let domain = out.from.email.rsplit_once('@').map(|(_, d)| d).unwrap_or("localhost");
    let mut s = String::new();
    header(&mut s, "From", &address_list(std::slice::from_ref(out.from)));
    if !m.to.is_empty() {
        header(&mut s, "To", &address_list(&m.to));
    }
    if !m.cc.is_empty() {
        header(&mut s, "Cc", &address_list(&m.cc));
    }
    header(&mut s, "Subject", &encode_word(&single_line(clamp_text(&m.subject, MAX_FIELD_LEN))));
    header(&mut s, "Date", &single_line(out.date));
    header(&mut s, "Message-ID", &format!("<{}@{}>", single_line(out.message_id).replace(['<', '>', '@', ' '], ""), domain));
    // Tinta: what a reply answers, so that the other side's mail program threads it too.
    if let Some(parent) = content.ids.references.last() {
        header(&mut s, "In-Reply-To", &format!("<{}>", single_line(parent).replace(['<', '>', ' '], "")));
        let all: Vec<String> = content.ids.references.iter().map(|r| format!("<{}>", single_line(r).replace(['<', '>', ' '], ""))).collect();
        // Folded one id to a line: a long chain must stay under the 998-byte line limit.
        header(&mut s, "References", &all.join("\r\n "));
    }
    header(&mut s, "MIME-Version", "1.0");
    // Boundaries come from the Message-ID, so the same message always renders to the same bytes.
    let unique: String = base64(out.message_id.as_bytes()).chars().filter(char::is_ascii_alphanumeric).take(40).collect();
    if files.is_empty() {
        body_part(&mut s, content, &unique);
    } else {
        let boundary = format!("=_ibercorreo_mixed_{unique}");
        header(&mut s, "Content-Type", &format!("multipart/mixed; boundary=\"{boundary}\""));
        s.push_str("\r\n");
        s.push_str(&format!("--{boundary}\r\n"));
        body_part(&mut s, content, &unique);
        for f in files {
            s.push_str(&format!("--{boundary}\r\n"));
            file_part(&mut s, f);
        }
        s.push_str(&format!("--{boundary}--\r\n"));
    }
    if s.len() > MAX_MESSAGE_BYTES {
        return Err(Error::TooLarge { what: "message", size: s.len(), limit: MAX_MESSAGE_BYTES });
    }
    Ok(s)
}

/// The content headers and text of a message's body: plain text, or the text and its meeting
/// part as alternatives.
fn body_part(s: &mut String, content: &Content, unique: &str) {
    match &content.invite {
        // An invitation or a reply to one: the text and the calendar as alternatives (RFC 6047
        // §2.4), the calendar last as the richest.
        Some(cal) => {
            let boundary = format!("=_ibercorreo_{unique}");
            let method = calendar_method(cal);
            header(s, "Content-Type", &format!("multipart/alternative; boundary=\"{boundary}\""));
            s.push_str("\r\n");
            s.push_str(&format!("--{boundary}\r\n"));
            text_part(s, "text/plain; charset=utf-8", &content.body, Some(&boundary));
            s.push_str(&format!("--{boundary}\r\n"));
            text_part(s, &format!("text/calendar; charset=utf-8; method={method}"), clamp_text(cal, MAX_INVITE_BYTES), Some(&boundary));
            s.push_str(&format!("--{boundary}--\r\n"));
        }
        None => text_part(s, "text/plain; charset=utf-8", &content.body, None),
    }
}

/// An attached file: its type and name, then its bytes in base64 lines of 76 characters.
fn file_part(s: &mut String, f: &OutFile<'_>) {
    let mime_type = media_type(f.mime_type);
    let name = single_line(clamp_text(f.name, 255)).replace(['"', '\\'], "_");
    let name = if name.trim().is_empty() { "attachment".to_string() } else { name };
    if name.is_ascii() {
        header(s, "Content-Type", &format!("{mime_type}; name=\"{name}\""));
        header(s, "Content-Disposition", &format!("attachment; filename=\"{name}\""));
    } else {
        // RFC 2231 for programs that read it, an RFC 2047 word for the ones that read only that.
        header(s, "Content-Type", &format!("{mime_type}; name=\"{}\"", encode_word(&name).replace("\r\n ", " ")));
        header(s, "Content-Disposition", &format!("attachment;\r\n filename*=utf-8''{}", percent_encode(&name)));
    }
    header(s, "Content-Transfer-Encoding", "base64");
    s.push_str("\r\n");
    let encoded = base64(f.bytes);
    for chunk in encoded.as_bytes().chunks(76) {
        s.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        s.push_str("\r\n");
    }
}

/// `type/subtype` as given when it is one (lowercased), else `application/octet-stream`: a type
/// can never carry parameters or a line break into the header.
fn media_type(raw: &str) -> String {
    let raw = raw.trim().to_ascii_lowercase();
    let token = |t: &str| !t.is_empty() && t.len() <= 64 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&b));
    match raw.split_once('/') {
        Some((a, b)) if token(a) && token(b) => raw,
        _ => "application/octet-stream".into(),
    }
}

/// RFC 2231 / RFC 5987 percent-encoding: letters, digits and `!#$&+-.^_`|~` as they are.
fn percent_encode(v: &str) -> String {
    let mut out = String::with_capacity(v.len() * 3);
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The media type for a file called `name`, from its extension: the common document, picture,
/// archive and calendar types, `application/octet-stream` for the rest.
pub fn media_type_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" | "text" | "log" => "text/plain",
        "csv" => "text/csv",
        "htm" | "html" => "text/html",
        "md" => "text/markdown",
        "ics" => "text/calendar",
        "vcf" => "text/vcard",
        "eml" => "message/rfc822",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "heic" => "image/heic",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "gz" => "application/gzip",
        "rar" => "application/vnd.rar",
        "json" => "application/json",
        "xml" => "application/xml",
        "rtf" => "application/rtf",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "xsig" | "xades" => "application/xml",
        "p7s" => "application/pkcs7-signature",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The `METHOD` of a calendar object, for its `Content-Type` (`REQUEST` when it names none or
/// something odd).
fn calendar_method(cal: &str) -> String {
    let method = cal
        .lines()
        .find_map(|l| l.trim().strip_prefix("METHOD:"))
        .map(|v| v.trim().to_ascii_uppercase())
        .filter(|v| !v.is_empty() && v.len() <= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    method.unwrap_or_else(|| "REQUEST".into())
}

/// Content headers and the text of one part: 7bit when it is short-lined ASCII, base64 otherwise
/// (and when the text holds the multipart `boundary`, which base64 never can).
fn text_part(s: &mut String, content_type: &str, text: &str, boundary: Option<&str>) {
    let text = text.replace("\r\n", "\n");
    header(s, "Content-Type", content_type);
    if text.is_ascii() && text.lines().all(|l| l.len() <= 998) && !boundary.is_some_and(|b| text.contains(b)) {
        header(s, "Content-Transfer-Encoding", "7bit");
        s.push_str("\r\n");
        for line in text.lines() {
            // SMTP dot-stuffing is the transport's job; a lone "." stays as written here.
            s.push_str(line);
            s.push_str("\r\n");
        }
    } else {
        header(s, "Content-Transfer-Encoding", "base64");
        s.push_str("\r\n");
        let encoded = base64(text.replace('\n', "\r\n").as_bytes());
        for chunk in encoded.as_bytes().chunks(76) {
            s.push_str(std::str::from_utf8(chunk).unwrap_or(""));
            s.push_str("\r\n");
        }
    }
}

fn header(s: &mut String, name: &str, value: &str) {
    s.push_str(name);
    s.push_str(": ");
    s.push_str(value);
    s.push_str("\r\n");
}

/// Line breaks and other control characters out: a subject can never start a new header.
fn single_line(v: &str) -> String {
    v.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn address_list(list: &[Address]) -> String {
    list.iter()
        .map(|a| match &a.name {
            Some(n) if !n.is_ascii() => format!("{} <{}>", encode_word(&single_line(n)), a.email),
            _ => single_line(&a.to_string()),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// RFC 2047 `=?utf-8?B?…?=` words for non-ASCII text, each under 76 characters, split on char
/// boundaries.
fn encode_word(v: &str) -> String {
    if v.is_ascii() {
        return v.to_string();
    }
    let mut words = Vec::new();
    let mut chunk = String::new();
    for c in v.chars() {
        // 45 bytes of UTF-8 become 60 base64 characters: 72 with the wrapper.
        if chunk.len() + c.len_utf8() > 45 {
            words.push(format!("=?utf-8?B?{}?=", base64(chunk.as_bytes())));
            chunk.clear();
        }
        chunk.push(c);
    }
    if !chunk.is_empty() {
        words.push(format!("=?utf-8?B?{}?=", base64(chunk.as_bytes())));
    }
    words.join("\r\n ")
}

/// Tinta: what a server that is not IMAP (Exchange, Microsoft Graph) tells of a message without
/// its MIME text, for mail downloaded header first.
#[derive(Clone, Debug, Default)]
pub struct Envelope {
    pub from: Option<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub subject: String,
    /// When it was sent, UTC.
    pub date: Option<DateTime>,
    /// `<id@host>`; one that is not plain ASCII is left out.
    pub message_id: Option<String>,
    /// The ids it answers, oldest first (`References`, then `In-Reply-To`), each with or without
    /// angle brackets; they thread the message when only its header came.
    pub references: Vec<String>,
}

/// The header of a message from its [`Envelope`], as RFC 5322 text that ends with the empty
/// line, so it parses like an IMAP `BODY[HEADER]`.
pub fn envelope_header(e: &Envelope) -> Vec<u8> {
    let mut s = String::new();
    if let Some(from) = &e.from {
        header(&mut s, "From", &address_list(std::slice::from_ref(from)));
    }
    if !e.to.is_empty() {
        header(&mut s, "To", &address_list(&e.to));
    }
    if !e.cc.is_empty() {
        header(&mut s, "Cc", &address_list(&e.cc));
    }
    let subject = single_line(clamp_text(&e.subject, MAX_FIELD_LEN));
    if !subject.trim().is_empty() {
        header(&mut s, "Subject", &encode_word(&subject));
    }
    if let Some(date) = e.date {
        header(&mut s, "Date", &archive::date_header(date));
    }
    if let Some(id) = e.message_id.as_deref().map(str::trim).filter(|id| id.len() <= 998 && id.bytes().all(|b| b.is_ascii_graphic())) {
        header(&mut s, "Message-ID", id);
    }
    let refs: Vec<String> =
        e.references.iter().filter_map(|r| ibercorreo_core::mail::clean_message_id(r)).take(ibercorreo_core::mail::MAX_REFERENCES).collect();
    if let Some(parent) = refs.last() {
        header(&mut s, "In-Reply-To", &format!("<{}>", parent.replace(['<', '>'], "")));
        let all: Vec<String> = refs.iter().map(|r| format!("<{}>", r.replace(['<', '>'], ""))).collect();
        header(&mut s, "References", &all.join("\r\n "));
    }
    s.push_str("\r\n");
    s.into_bytes()
}

/// Standard base64 (RFC 4648 §4) on one line, with padding.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sym = |i: u32| char::from(*ALPHABET.get((i & 63) as usize).unwrap_or(&b'A'));
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        out.push(sym(n >> 18));
        out.push(sym(n >> 12));
        out.push(if chunk.len() > 1 { sym(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { sym(n) } else { '=' });
    }
    out
}

/// Read standard base64 (RFC 4648 §4), skipping whitespace and line breaks; `None` for anything
/// else that is not base64 or for misplaced padding.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits, mut padding) = (0u32, 0u32, 0usize);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        acc = ((acc << 6) | value(c)?) & 0xFF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    // Two or three characters of a last group and its padding; a single character is not base64.
    (padding <= 2 && bits != 6 && (padding == 0 || bits > 0)).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_reads_back() {
        for sample in [&b""[..], b"f", b"fo", b"foo", b"foob", "Reunión €".as_bytes(), &[0, 255, 128, 7]] {
            assert_eq!(unbase64(&base64(sample)).as_deref(), Some(sample), "{sample:?}");
        }
        assert_eq!(unbase64("Zm9v\r\nYmFy").as_deref(), Some(&b"foobar"[..]), "line breaks are skipped");
        assert_eq!(unbase64("Zm9vYg"), Some(b"foob".to_vec()), "missing padding is read");
        for bad in ["Zm9v!", "Zg==Zg==", "Z", "Zm9vY", "Zg==="] {
            assert_eq!(unbase64(bad), None, "{bad}");
        }
    }

    const SAMPLE: &str = "From: \"Ana Souza\" <ana@example.org>\r\n\
To: Denys <denys@example.com>, bob@example.org\r\n\
Subject: =?utf-8?B?UmV1bmnDo28gZGUgc2VndW5kYQ==?=\r\n\
Date: Thu, 22 Oct 2026 09:30:00 +0100\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b\"\r\n\
\r\n\
--b\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>Ol&aacute;! <img src=\"https://tracker.example/x.png\">Agenda anexa.</p>\r\n\
--b\r\n\
Content-Type: text/calendar; name=\"agenda.ics\"\r\n\
Content-Disposition: attachment; filename=\"agenda.ics\"\r\n\
\r\n\
BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n\
--b--\r\n";

    #[test]
    fn dates_are_kept_in_utc() {
        let at = |header: &str| {
            let raw = format!("From: a@b.example\r\nDate: {header}\r\nSubject: x\r\n\r\nhi\r\n");
            parse(raw.as_bytes(), MessageId(1), FolderId(0)).unwrap().date.map(|d| d.to_string())
        };
        assert_eq!(at("Thu, 22 Oct 2026 21:00:00 -0330").as_deref(), Some("2026-10-23T00:30"), "St John's evening is the next UTC day");
        assert_eq!(at("Fri, 1 Jan 2027 01:00:00 +0300").as_deref(), Some("2026-12-31T22:00"), "back across a year");
        assert_eq!(at("Thu, 22 Oct 2026 09:30:00 +0000").as_deref(), Some("2026-10-22T09:30"));
        assert_eq!(at("Thu, 22 Oct 2026 09:30:00 GMT").as_deref(), Some("2026-10-22T09:30"));
        // A nonsense offset does not move the time by days.
        let wild = at("Thu, 22 Oct 2026 09:30:00 +9959").unwrap();
        assert!(wild.starts_with("2026-10-2"), "{wild}");
    }

    #[test]
    fn inline_pictures_are_tied_to_their_parts() {
        // multipart/related: the HTML names its logo by Content-ID, as mail programs send it.
        let raw = "From: shop@example.com\r\nSubject: Factura\r\nMIME-Version: 1.0\r\n\
                   Content-Type: multipart/related; boundary=\"b\"\r\n\r\n\
                   --b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
                   <p>Hola <img src=\"cid:Logo%40shop\" alt=\"Shop\"> <img src=\"cid:missing\"></p>\r\n\
                   --b\r\nContent-Type: image/png\r\nContent-ID: <logo@SHOP>\r\n\
                   Content-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\n\
                   iVBORw0KGgo=\r\n--b--\r\n";
        let (m, files) = parse_with_files(raw.as_bytes(), MessageId(1), FolderId(0)).unwrap();
        assert_eq!(m.attachments.len(), 1);
        assert_eq!(m.attachments.first().and_then(|a| a.content_id.as_deref()), Some("logo@shop"));
        assert_eq!(files.first().map(Vec::len), Some(8), "the picture's bytes are kept to show it");
        let content = m.content().unwrap();
        let rich = content.rich.as_ref().unwrap();
        let cids: Vec<_> = rich.blocks.iter().flat_map(|b| &b.spans).filter(|s| s.image).map(|s| s.cid.as_deref()).collect();
        assert_eq!(cids, [Some("logo@shop"), Some("missing")], "both pictures name their part, found or not");
        // A picture on the web never names a part, so nothing of it can be drawn.
        let web = html::to_rich("<img src=\"https://cdn.example/a.png\" alt=\"A\">");
        assert!(web.blocks.iter().flat_map(|b| &b.spans).all(|s| s.cid.is_none()));
    }

    #[test]
    fn content_ids_compare_as_mail_programs_write_them() {
        use ibercorreo_core::mail::content_id_key;
        assert_eq!(content_id_key(" <Part1.ABC@x> ").as_deref(), Some("part1.abc@x"));
        assert_eq!(content_id_key("CID:part1.abc%40x").as_deref(), Some("part1.abc@x"));
        assert_eq!(content_id_key("cid:"), None);
        assert_eq!(content_id_key("<>"), None);
        assert_eq!(content_id_key(&"a".repeat(300)), None, "a hostile id is not kept");
        assert_eq!(content_id_key("%zz%4").as_deref(), Some("%zz%4"), "a broken escape stays as written");
    }

    #[test]
    fn parses_a_multipart_message() {
        let m = parse(SAMPLE.as_bytes(), MessageId(7), FolderId(0)).unwrap();
        assert_eq!(m.from.as_ref().map(|a| a.display()), Some("Ana Souza"));
        assert_eq!(m.to.len(), 2);
        assert_eq!(m.subject, "Reunião de segunda");
        let date = m.date.unwrap();
        assert_eq!((date.date.day(), date.hour(), date.minute()), (22, 8, 30), "09:30 +0100 is 08:30 UTC");
        assert!(m.content().unwrap().body.contains("Olá!"), "{:?}", m.content().unwrap().body);
        assert!(!m.content().unwrap().body.contains("tracker.example"), "remote image URL leaked into text: {:?}", m.content().unwrap().body);
        assert_eq!(m.attachments.len(), 1);
        assert_eq!(m.attachments.first().map(|a| a.name.as_str()), Some("agenda.ics"));
    }

    #[test]
    fn html_is_kept_safe_and_plain_text_preferred() {
        let m = parse(SAMPLE.as_bytes(), MessageId(7), FolderId(0)).unwrap();
        let rich = m.content().unwrap().rich.as_ref().unwrap();
        assert_eq!(rich.remote_images, 1);
        assert!(rich.blocks.iter().flat_map(|b| &b.spans).any(|s| s.image), "the image keeps a placeholder");
        let alternative = "Content-Type: multipart/alternative; boundary=\"a\"\r\n\r\n--a\r\n\
Content-Type: text/plain; charset=utf-8\r\n\r\nThe plain words\r\n--a\r\n\
Content-Type: text/html; charset=utf-8\r\n\r\n<p>The <b>formatted</b> words<script>x()</script></p>\r\n--a--\r\n";
        let m = parse(alternative.as_bytes(), MessageId(8), FolderId(0)).unwrap();
        assert_eq!(m.content().unwrap().body.trim(), "The plain words", "the sender's own text version wins");
        assert_eq!(m.content().unwrap().rich.clone().unwrap().to_text(), "The formatted words");
        let plain = parse(b"Subject: x\r\n\r\njust text", MessageId(9), FolderId(0)).unwrap();
        assert_eq!(plain.content().unwrap().rich, None, "plain mail gets no formatted body");
    }

    #[test]
    fn hostile_input_never_panics() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            b"\r\n\r\n".to_vec(),
            vec![0xff; 4096],
            b"From: <<<@@@>>>\r\nDate: Thu, 99 Foo 99999 99:99:99 +9999\r\n\r\n".to_vec(),
            b"Content-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n--x\r\n--x--".to_vec(),
            "Subject: =?utf-8?B?////?=\r\n\r\nї".as_bytes().to_vec(),
        ];
        for raw in cases {
            let _ = parse(&raw, MessageId(1), FolderId(0));
        }
        let mut nested = String::new();
        for i in 0..500 {
            nested.push_str(&format!("Content-Type: multipart/mixed; boundary=\"b{i}\"\r\n\r\n--b{i}\r\n"));
        }
        let _ = parse(nested.as_bytes(), MessageId(1), FolderId(0));
    }

    #[test]
    fn writes_mail_that_reads_back_and_blocks_header_injection() {
        let from = Address::parse("Denys <denys@example.com>").unwrap();
        let mut m = Message::new(MessageId(1), FolderId(3));
        m.to = Address::parse_list("Ana Souza <ana@example.org>").unwrap();
        m.cc = vec![Address::new(Some("José Ñúñez"), "jose@example.es").unwrap()];
        m.set_subject("Привіт\r\nBcc: victim@example.net");
        m.content_mut().unwrap().body = "Bom dia!\nДо зустрічі.\n".into();
        let raw =
            write(&m, m.content().unwrap(), &Outgoing { from: &from, date: "Thu, 22 Oct 2026 14:05:00 +0000", message_id: "abc\r\n123" }).unwrap();
        assert!(!raw.contains("\r\nBcc:"), "{raw}");
        assert!(raw.contains("Message-ID: <abc  123@example.com>") || raw.contains("Message-ID: <abc123@example.com>"), "{raw}");
        let back = parse(raw.as_bytes(), MessageId(2), FolderId(0)).unwrap();
        assert_eq!(back.subject, "Привіт  Bcc: victim@example.net");
        assert_eq!(back.cc.first().and_then(|a| a.name.as_deref()), Some("José Ñúñez"));
        assert_eq!(back.content().unwrap().body.trim_end(), "Bom dia!\nДо зустрічі.");
        assert!(write(&Message::new(MessageId(3), FolderId(0)), &Content::default(), &Outgoing { from: &from, date: "x", message_id: "y" }).is_err());
    }

    #[test]
    fn blind_copies_never_reach_the_headers() {
        let from = Address::parse("Denys <denys@example.com>").unwrap();
        let mut m = Message::new(MessageId(1), FolderId(3));
        m.bcc = Address::parse_list("Boss <boss@example.net>").unwrap();
        m.content_mut().unwrap().body = "only blind".into();
        let raw = write(&m, m.content().unwrap(), &Outgoing { from: &from, date: "Thu, 22 Oct 2026 14:05:00 +0000", message_id: "b" }).unwrap();
        assert!(!raw.contains("boss@") && !raw.contains("Bcc") && !raw.contains("\r\nTo:"), "{raw}");
    }

    #[test]
    fn long_subjects_fold_into_several_words() {
        let s = encode_word(&"ї".repeat(100));
        assert!(s.lines().all(|l| l.trim_start().len() <= 76), "{s}");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    const REQUEST: &str = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:m1\r\nDTSTART:20261102T100000Z\r\nSUMMARY:Reunião\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn invitations_are_kept_from_any_calendar_part() {
        // Outlook and Gmail: the calendar as an alternative to the text.
        let alternative = format!(
            "From: ana@example.org\r\nSubject: Invitation\r\nContent-Type: multipart/mixed; boundary=\"m\"\r\n\r\n--m\r\n\
Content-Type: multipart/alternative; boundary=\"a\"\r\n\r\n--a\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nYou are invited\r\n\
--a\r\nContent-Type: text/calendar; charset=utf-8; method=REQUEST\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--a--\r\n\
--m\r\nContent-Type: application/ics; name=invite.ics\r\nContent-Disposition: attachment\r\n\r\nX\r\n--m--\r\n",
            base64(REQUEST.as_bytes())
        );
        let m = parse(alternative.as_bytes(), MessageId(1), FolderId(0)).unwrap();
        assert_eq!(m.content().unwrap().invite.as_deref(), Some(REQUEST));
        assert_eq!(m.content().unwrap().body.trim(), "You are invited", "the calendar is not read as the body");
        let files: Vec<&str> = m.attachments.iter().map(|a| a.mime_type.as_str()).collect();
        assert_eq!(files, ["application/ics"], "the unnamed calendar alternative is not a file");
        // An attached .ics counts too.
        assert!(parse(SAMPLE.as_bytes(), MessageId(2), FolderId(0)).unwrap().content().unwrap().invite.is_some());
        // Not a calendar, or too big: none.
        let plain = parse(b"Subject: x\r\n\r\nBEGIN:VCALENDAR", MessageId(3), FolderId(0)).unwrap();
        assert_eq!(plain.content().unwrap().invite, None);
        let huge = format!("Content-Type: text/calendar\r\n\r\nBEGIN:VCALENDAR\r\n{}", "X:y\r\n".repeat(MAX_INVITE_BYTES / 4));
        assert_eq!(parse(huge.as_bytes(), MessageId(4), FolderId(0)).unwrap().content().unwrap().invite, None);
    }

    #[test]
    fn replies_carry_their_calendar_as_an_alternative() {
        let from = Address::parse("Denys <denys@example.com>").unwrap();
        let mut m = Message::new(MessageId(1), FolderId(3));
        m.to = Address::parse_list("ana@example.org").unwrap();
        m.set_subject("Accepted: Reunião");
        m.content_mut().unwrap().body = "Até já.\n--=_ibercorreo_YWJj\n".into();
        m.content_mut().unwrap().invite = Some(REQUEST.replace("METHOD:REQUEST", "METHOD:REPLY"));
        let out = Outgoing { from: &from, date: "Thu, 22 Oct 2026 14:05:00 +0000", message_id: "abc" };
        let raw = write(&m, m.content().unwrap(), &out).unwrap();
        assert_eq!(raw, write(&m, m.content().unwrap(), &out).unwrap(), "the same bytes every time");
        assert!(raw.contains("Content-Type: multipart/alternative; boundary=\"=_ibercorreo_YWJj\""), "{raw}");
        assert!(raw.contains("Content-Type: text/calendar; charset=utf-8; method=REPLY"), "{raw}");
        let back = parse(raw.as_bytes(), MessageId(2), FolderId(0)).unwrap();
        assert_eq!(back.content().unwrap().invite.as_deref(), m.content().unwrap().invite.as_deref());
        assert_eq!(back.content().unwrap().body.trim_end(), "Até já.\n--=_ibercorreo_YWJj", "a body holding the boundary does not break the message");
        // A text that looks like the boundary is base64, so it cannot end the part.
        m.content_mut().unwrap().body = "plain\n--=_ibercorreo_YWJj--\n".into();
        let raw = write(&m, m.content().unwrap(), &out).unwrap();
        assert_eq!(raw.matches("--=_ibercorreo_YWJj--").count(), 1, "{raw}");
        assert_eq!(
            parse(raw.as_bytes(), MessageId(3), FolderId(0)).unwrap().content().unwrap().invite.as_deref(),
            m.content().unwrap().invite.as_deref()
        );
        assert_eq!(calendar_method("METHOD:cancel\r\n"), "CANCEL");
        assert_eq!(calendar_method("METHOD:a;b\r\n"), "REQUEST");
    }

    #[test]
    fn an_envelope_that_answers_mail_threads_when_only_its_header_came() {
        let e = Envelope {
            to: vec![Address::new(None, "you@example.org").unwrap()],
            subject: "Re: Plan".into(),
            message_id: Some("<c@example.org>".into()),
            references: vec!["<a@example.org>".into(), "b@example.org".into(), "bad id\r\nBcc: evil@example.org".into()],
            ..Envelope::default()
        };
        let raw = envelope_header(&e);
        assert!(String::from_utf8_lossy(&raw).lines().all(|l| !l.starts_with("Bcc:")), "an id cannot start a header");
        let m = parse(&raw, MessageId(1), FolderId(0)).unwrap();
        let ids = &m.content().unwrap().ids;
        assert_eq!(ids.message_id.as_deref(), Some("c@example.org"));
        assert_eq!(&ids.references[..2], ["a@example.org", "b@example.org"]);
    }

    #[test]
    fn an_envelope_becomes_a_header_that_parses_back() {
        let e = Envelope {
            from: Some(Address::new(Some("Марта"), "marta@example.org").unwrap()),
            to: vec![Address::new(None, "you@example.org").unwrap()],
            cc: Vec::new(),
            subject: "Presupuesto\r\nBcc: evil@example.org ✓".into(),
            date: DateTime::parse("2025-03-11T09:19:00").ok().map(|(d, _)| d),
            message_id: Some("<bad id>".into()),
            references: Vec::new(),
        };
        let raw = envelope_header(&e);
        let text = String::from_utf8(raw.clone()).unwrap();
        assert!(text.ends_with("\r\n\r\n") && !text.contains("Bcc:") && !text.contains("Message-ID"), "{text}");
        let m = parse(&raw, MessageId(1), FolderId(0)).unwrap();
        assert_eq!(m.subject, "Presupuesto  Bcc: evil@example.org ✓");
        assert_eq!(m.from.as_ref().and_then(|a| a.name.as_deref()), Some("Марта"));
        assert_eq!(m.date.map(|d| d.to_string()).as_deref(), Some("2025-03-11T09:19"));
        assert!(m.preview(40).is_empty());
    }

    #[test]
    fn files_are_attached_and_read_back() {
        let from = Address::parse("Denys <denys@example.com>").unwrap();
        let mut m = Message::new(MessageId(1), FolderId(3));
        m.to = Address::parse_list("ana@example.org").unwrap();
        m.set_subject("Factura");
        m.content_mut().unwrap().body = "Adjunto la factura.\n".into();
        let pdf: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        let files = [
            OutFile { name: "factura 2026.pdf", mime_type: "application/pdf", bytes: &pdf },
            OutFile { name: "Рахунок «листопад».txt", mime_type: "text/plain\r\nBcc: x@y", bytes: "Привіт".as_bytes() },
            OutFile { name: "\"quoted\".bin", mime_type: "", bytes: b"" },
        ];
        let out = Outgoing { from: &from, date: "Thu, 22 Oct 2026 14:05:00 +0000", message_id: "files" };
        let raw = write_with_files(&m, m.content().unwrap(), &out, &files).unwrap();
        assert_eq!(raw, write_with_files(&m, m.content().unwrap(), &out, &files).unwrap(), "the same bytes every time");
        assert!(raw.contains("Content-Type: multipart/mixed; boundary="), "{raw}");
        assert!(!raw.contains("\r\nBcc:"), "a type can't start a header: {raw}");
        assert!(raw.lines().all(|l| l.len() <= 998), "no line too long");
        let (back, contents) = parse_with_files(raw.as_bytes(), MessageId(2), FolderId(0)).unwrap();
        assert_eq!(back.content().unwrap().body.trim_end(), "Adjunto la factura.");
        let names: Vec<(&str, &str, usize)> = back.attachments.iter().map(|a| (a.name.as_str(), a.mime_type.as_str(), a.size)).collect();
        assert_eq!(
            names,
            [
                ("factura 2026.pdf", "application/pdf", 5000),
                ("Рахунок «листопад».txt", "application/octet-stream", 12),
                ("_quoted_.bin", "application/octet-stream", 0)
            ]
        );
        assert_eq!(contents.first().map(Vec::as_slice), Some(pdf.as_slice()));
        assert_eq!(contents.get(1).map(Vec::as_slice), Some("Привіт".as_bytes()));
        // An invitation with a file: the alternative inside the mixed message.
        m.content_mut().unwrap().invite = Some(REQUEST.into());
        let raw = write_with_files(&m, m.content().unwrap(), &out, files.get(..1).unwrap()).unwrap();
        let back = parse(raw.as_bytes(), MessageId(3), FolderId(0)).unwrap();
        assert_eq!(back.content().unwrap().invite.as_deref(), Some(REQUEST));
        assert_eq!(back.attachments.len(), 1);
        // No files: the same text as before.
        assert_eq!(write_with_files(&m, m.content().unwrap(), &out, &[]).unwrap(), write(&m, m.content().unwrap(), &out).unwrap());
    }

    #[test]
    fn media_types_come_from_the_extension() {
        assert_eq!(media_type_for("Factura.PDF"), "application/pdf");
        assert_eq!(media_type_for("informe.odt"), "application/vnd.oasis.opendocument.text");
        assert_eq!(media_type_for("noextension"), "application/octet-stream");
        assert_eq!(media_type("Image/PNG"), "image/png");
        assert_eq!(media_type("text/plain; charset=x"), "application/octet-stream");
    }
}

#[cfg(test)]
mod thread_header_tests {
    use super::*;

    const MAX_REFS: usize = 20;

    #[test]
    fn message_id_and_the_ids_it_answers_are_read_without_brackets_and_in_order() {
        let raw =
            b"From: a@x.org\r\nSubject: Re: t\r\nMessage-ID: <c@x.org>\r\nIn-Reply-To: <b@x.org>\r\nReferences: <a@x.org> <b@x.org>\r\n\r\nhi\r\n";
        let m = parse(raw, MessageId(1), FolderId(0)).unwrap();
        let ids = &m.content().unwrap().ids;
        assert_eq!(ids.message_id.as_deref(), Some("c@x.org"));
        assert_eq!(ids.references, ["a@x.org", "b@x.org"], "In-Reply-To adds nothing already named");
        assert_eq!((m.id_key, m.ref_keys.len()), (Some(ibercorreo_core::mail::id_key("c@x.org")), 2));
        let plain = parse(b"From: a@x.org\r\nSubject: s\r\n\r\nhi\r\n", MessageId(2), FolderId(0)).unwrap();
        assert!(plain.id_key.is_none() && plain.ref_keys.is_empty() && plain.content().unwrap().ids.is_empty());
        let many: String = (0..60).map(|i| format!("<r{i}@x>")).collect::<Vec<_>>().join(" ");
        let long = parse(format!("From: a@x\r\nReferences: {many}\r\n\r\nx\r\n").as_bytes(), MessageId(3), FolderId(0)).unwrap();
        let refs = &long.content().unwrap().ids.references;
        assert_eq!(refs.len(), ibercorreo_core::mail::MAX_REFERENCES);
        assert_eq!(refs.first().map(String::as_str), Some("r0@x"), "the root is kept");
        assert_eq!(refs.last().map(String::as_str), Some("r59@x"));
    }

    #[test]
    fn a_reply_names_what_it_answers_and_reads_back_the_same() {
        let from = Address::new(None, "me@example.org").unwrap();
        let mut m = Message::new(MessageId(1), FolderId(0));
        m.to = vec![Address::new(None, "bo@example.org").unwrap()];
        m.set_subject("Re: Plan");
        let ids = ibercorreo_core::mail::ThreadIds { message_id: None, references: (0..MAX_REFS).map(|i| format!("r{i}@example.org")).collect() };
        let raw = write(
            &m,
            &Content { ids: ids.clone(), ..Content::default() },
            &Outgoing { from: &from, date: "Thu, 22 Oct 2026 14:05:00 +0000", message_id: "x1" },
        )
        .unwrap();
        assert!(raw.lines().all(|l| l.len() < 998), "no line is too long");
        assert!(raw.contains(&format!("In-Reply-To: <r{}@example.org>", MAX_REFS - 1)), "{raw}");
        let back = parse(raw.as_bytes(), MessageId(2), FolderId(0)).unwrap();
        assert_eq!(back.content().unwrap().ids.references, ids.references);
    }
}

#[cfg(test)]
mod odd_mail_tests {
    use super::*;

    fn read_raw(raw: &[u8]) -> Message {
        parse(raw, MessageId(1), FolderId(0)).expect("readable")
    }

    fn with_body(headers: &str, body: &[u8]) -> Vec<u8> {
        let mut v = format!("From: a@example.org\r\nTo: b@example.org\r\n{headers}\r\n\r\n").into_bytes();
        v.extend_from_slice(body);
        v
    }

    const PRYVIT_1251: [u8; 6] = [0xCF, 0xF0, 0xE8, 0xE2, 0xB3, 0xF2];
    const PRYVIT_KOI8U: [u8; 6] = [0xF0, 0xD2, 0xC9, 0xD7, 0xA6, 0xD4];

    #[test]
    fn legacy_charsets_in_bodies_and_headers() {
        let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain; charset=windows-1251\r\nContent-Transfer-Encoding: 8bit", &PRYVIT_1251));
        assert_eq!(m.content().unwrap().body.trim(), "Привіт", "windows-1251 body");
        let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain; charset=koi8-u\r\nContent-Transfer-Encoding: 8bit", &PRYVIT_KOI8U));
        assert_eq!(m.content().unwrap().body.trim(), "Привіт", "KOI8-U body");
        let m = read_raw(&with_body(
            "Subject: x\r\nContent-Type: text/plain; charset=iso-8859-15\r\nContent-Transfer-Encoding: 8bit",
            &[0xA4, b' ', 0xF1],
        ));
        assert_eq!(m.content().unwrap().body.trim(), "€ ñ", "ISO-8859-15 body");
        let m = read_raw(b"Subject: =?windows-1251?B?z/Do4rPy?=\r\nFrom: a@example.org\r\n\r\nx");
        assert_eq!(m.subject, "Привіт", "windows-1251 subject");
        let m = read_raw(b"Subject: =?KOI8-U?Q?=F0=D2=C9=D7=A6=D4?=\r\nFrom: a@example.org\r\n\r\nx");
        assert_eq!(m.subject, "Привіт", "KOI8-U subject");
        let m = read_raw(b"Subject: =?iso-8859-15?Q?caf=E9_=A4?=\r\nFrom: a@example.org\r\n\r\nx");
        assert_eq!(m.subject, "café €");
        let m = read_raw("Subject: =?UTF-8?Q?Dos_?= =?UTF-8?Q?palabras?= ñ\r\nFrom: a@example.org\r\n\r\nx".as_bytes());
        assert!(m.subject.starts_with("Dos palabras"), "adjacent encoded words join: {:?}", m.subject);
    }

    #[test]
    fn a_wrongly_named_charset_still_reads() {
        for label in ["us-ascii", "iso-8859-1", "x-unknown"] {
            let m = read_raw(&with_body(
                &format!("Subject: x\r\nContent-Type: text/plain; charset={label}\r\nContent-Transfer-Encoding: 8bit"),
                &PRYVIT_1251,
            ));
            let body = m.content().unwrap().body.clone();
            assert!(!body.is_empty(), "{label}: some text arrives");
            assert!(body.contains("Привіт"), "{label}: the Cyrillic of a windows-1251 body is recovered, got {body:?}");
        }
        let m = read_raw(&with_body("Subject: x", &PRYVIT_1251));
        assert!(m.content().unwrap().body.contains("Привіт"), "no charset at all: {:?}", m.content().unwrap().body);
    }

    #[test]
    fn mislabelled_cyrillic_is_recovered_and_real_latin_text_is_left_alone() {
        let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: 8bit", &PRYVIT_KOI8U));
        assert!(m.content().unwrap().body.contains("Привіт"), "KOI8-U labelled Latin-1");
        for text in ["Déjà vu: café, crème brûlée, où êtes-vous ?", "Año nuevo: ¡qué día más bonito, señor Núñez!", "Größe und Straße, schön"]
        {
            let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain; charset=utf-8", text.as_bytes()));
            assert_eq!(m.content().unwrap().body.trim(), text);
            assert_eq!(unmangled(text), text);
        }
        // The same words in a legacy Latin charset are real Latin text, not Cyrillic.
        let (latin1, _) = (b"D\xe9j\xe0 vu: caf\xe9, cr\xe8me br\xfbl\xe9e, o\xf9 \xeates-vous ?", ());
        let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: 8bit", latin1));
        assert!(m.content().unwrap().body.contains("café") && m.content().unwrap().body.contains("brûlée"));
    }

    #[test]
    fn utf8_text_with_a_damaged_byte_stays_readable() {
        let mut body = "Привіт, це лист про квартальний план".as_bytes().to_vec();
        body.insert(20, 0xFF);
        for headers in ["Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit", "Content-Type: text/plain; charset=UTF-8"] {
            let m = read_raw(&with_body(&format!("Subject: x\r\n{headers}"), &body));
            let text = m.content().unwrap().body.clone();
            assert!(text.contains("Привіт") && text.contains("квартальний план"), "{headers}: {text:?}");
        }
    }

    fn names_of(raw: &str) -> Vec<String> {
        read_raw(raw.as_bytes()).attachments.iter().map(|a| a.name.clone()).collect()
    }

    fn attached(disposition: &str) -> String {
        format!(
            "From: a@example.org\r\nSubject: x\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nhi\r\n--b\r\n{disposition}\r\nContent-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--b--\r\n"
        )
    }

    #[test]
    fn attachment_names_in_every_encoding() {
        let want = ["Звіт 2026.pdf".to_string()];
        assert_eq!(
            names_of(&attached(
                "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"=?UTF-8?B?0JfQstGW0YIgMjAyNi5wZGY=?=\""
            )),
            want,
            "RFC 2047 in filename"
        );
        assert_eq!(
            names_of(&attached("Content-Type: application/pdf; name=\"=?UTF-8?B?0JfQstGW0YIgMjAyNi5wZGY=?=\"\r\nContent-Disposition: attachment")),
            want,
            "RFC 2047 in name"
        );
        assert_eq!(
            names_of(&attached(
                "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename*=UTF-8''%D0%97%D0%B2%D1%96%D1%82%202026.pdf"
            )),
            want,
            "RFC 2231"
        );
        assert_eq!(
            names_of(&attached(
                "Content-Type: application/pdf\r\nContent-Disposition: attachment;\r\n filename*0*=UTF-8''%D0%97%D0%B2%D1%96;\r\n filename*1*=%D1%82%202026;\r\n filename*2=.pdf"
            )),
            want,
            "RFC 2231 continuations"
        );
        assert_eq!(
            names_of(&attached("Content-Disposition: attachment; filename*=windows-1251''%CF%F0%E8%E2%B3%F2.txt")),
            ["Привіт.txt".to_string()],
            "RFC 2231 in windows-1251"
        );
        assert_eq!(
            names_of(&attached("Content-Disposition: attachment; filename=\"=?windows-1251?Q?=CF=F0=E8=E2=B3=F2.txt?=\"")),
            ["Привіт.txt".to_string()]
        );
        assert_eq!(
            names_of(&attached("Content-Disposition: attachment; filename=\"fallback.pdf\"; filename*=UTF-8''%D0%97%D0%B2%D1%96%D1%82%202026.pdf")),
            want,
            "the RFC 2231 form wins"
        );
    }

    #[test]
    fn nested_multipart_and_a_message_inside_a_message() {
        let inner = "From: c@example.org\r\nSubject: inner\r\nContent-Type: text/plain\r\n\r\nthe inner words\r\n";
        let raw = format!(
            "From: a@example.org\r\nSubject: outer\r\nContent-Type: multipart/mixed; boundary=m\r\n\r\n\
--m\r\nContent-Type: multipart/related; boundary=r\r\n\r\n\
--r\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n\
--a\r\nContent-Type: text/plain\r\n\r\nthe plain words\r\n\
--a\r\nContent-Type: text/html\r\n\r\n<p>the <img src=\"cid:pic1\"> html words</p>\r\n--a--\r\n\
--r\r\nContent-Type: image/png; name=pic.png\r\nContent-ID: <pic1>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--r--\r\n\
--m\r\nContent-Type: message/rfc822\r\nContent-Disposition: attachment; filename=\"forwarded.eml\"\r\n\r\n{inner}\r\n\
--m\r\nContent-Type: message/rfc822\r\n\r\n{inner}\r\n\
--m--\r\n"
        );
        let m = read_raw(raw.as_bytes());
        let body = m.content().unwrap().body.clone();
        assert!(body.contains("the plain words"), "{body:?}");
        assert!(!body.contains("inner words"), "the forwarded message's text is not the outer body: {body:?}");
        let names: Vec<_> = m.attachments.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"pic.png") && names.contains(&"forwarded.eml"), "{names:?}");
        assert!(m.attachments.len() >= 3, "the second, unnamed, message is kept too: {names:?}");
    }

    #[test]
    fn winmail_dat_is_an_attachment_and_never_a_failure() {
        let raw = "From: a@example.org\r\nSubject: x\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nSee the file.\r\n--b\r\nContent-Type: application/ms-tnef; name=\"winmail.dat\"\r\nContent-Transfer-Encoding: base64\r\n\r\neJ8+IgEBEAAyAAAAAAAAAA==\r\n--b--\r\n";
        let m = read_raw(raw.as_bytes());
        assert_eq!(m.attachments.len(), 1);
        assert_eq!(m.attachments.first().map(|a| a.name.as_str()), Some("winmail.dat"));
        assert!(m.content().unwrap().body.contains("See the file"));
    }

    #[test]
    fn broken_base64_keeps_what_can_be_read() {
        let good = "aGVsbG8gd29ybGQgaGVsbG8gd29ybGQ=";
        for broken in [&good[..good.len() - 5], "aGVsbG8gd29ybGQ", "===="] {
            let raw = format!(
                "From: a@example.org\r\nSubject: x\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\n{broken}\r\n--b\r\nContent-Type: application/octet-stream; name=f.bin\r\nContent-Transfer-Encoding: base64\r\n\r\n{broken}\r\n--b--\r\n"
            );
            let (m, files) = parse_with_files(raw.as_bytes(), MessageId(1), FolderId(0)).expect("a damaged part is not a failed message");
            assert_eq!(m.attachments.len(), files.len());
            assert_eq!(m.attachments.len(), 1);
        }
        let raw = "From: a@example.org\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nSGVsbG8gd29ybGQsIHRoaXMgaXMgYSBsb25nZXIgbGluZSBvZiB0ZXh0IHRoYXQgaXMgY3V0IG9m";
        assert!(read_raw(raw.as_bytes()).content().unwrap().body.starts_with("Hello world, this is a longer line"));
    }

    #[test]
    fn very_long_lines_and_heavy_html_are_read_in_bounded_time() {
        let start = std::time::Instant::now();
        let long_body = "x".repeat(8 * 1024 * 1024);
        let m = read_raw(&with_body("Subject: x\r\nContent-Type: text/plain", long_body.as_bytes()));
        assert!(m.content().unwrap().body.len() <= MAX_BODY_BYTES);
        let long_subject = format!("Subject: {}", "word ".repeat(200_000));
        let m = read_raw(&with_body(&long_subject, b"x"));
        assert!(m.subject.len() <= MAX_FIELD_LEN);
        let many_to = format!("To: {}", (0..50_000).map(|i| format!("u{i}@example.org")).collect::<Vec<_>>().join(", "));
        let m = read_raw(&with_body(&many_to, b"x"));
        assert!(m.to.len() <= MAX_ADDRESSES);
        let deep = format!("{}text{}", "<div>".repeat(200_000), "</div>".repeat(200_000));
        let m = read_raw(&with_body("Content-Type: text/html", deep.as_bytes()));
        assert!(m.content().unwrap().body.contains("text"));
        let table = format!("<table>{}</table>", "<tr><td>a</td><td>b</td><td>c</td></tr>".repeat(100_000));
        let _ = read_raw(&with_body("Content-Type: text/html", table.as_bytes()));
        let spans = "<span style=\"color:red\">a</span>".repeat(300_000);
        let _ = read_raw(&with_body("Content-Type: text/html", spans.as_bytes()));
        let unclosed = "<b><i><u><font color=red>".repeat(100_000);
        let _ = read_raw(&with_body("Content-Type: text/html", unclosed.as_bytes()));
        let comments = "<!--".repeat(200_000);
        let _ = read_raw(&with_body("Content-Type: text/html", comments.as_bytes()));
        assert!(start.elapsed() < std::time::Duration::from_secs(20), "took {:?}", start.elapsed());
    }

    /// Small deterministic generator, so a failure repeats.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    #[test]
    fn mutated_mail_never_panics_or_hangs() {
        let seeds: Vec<Vec<u8>> = vec![
            b"From: =?UTF-8?B?0JfQstGW0YI=?= <a@example.org>\r\nTo: b@example.org, \"C, D\" <c@example.org>\r\nSubject: =?windows-1251?B?z/Do4rPy?=\r\nDate: Thu, 22 Oct 2026 09:00:00 +0200\r\nMessage-ID: <1@example.org>\r\nReferences: <0@example.org> <9@example.org>\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n--a\r\nContent-Type: text/plain; charset=koi8-u\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n=F0=D2=C9=D7=A6=D4 =\r\nworld\r\n--a\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<table><tr><td style=\"color:#f00\">x</td></tr></table><img src=\"cid:p\"><a href=\"http://e.org\">l</a>\r\n--a--\r\n--b\r\nContent-Type: image/png; name*=UTF-8''%D0%97.png\r\nContent-ID: <p>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--b\r\nContent-Type: text/calendar; method=REQUEST\r\n\r\nBEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20261026T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n--b\r\nContent-Type: message/rfc822\r\n\r\nFrom: z@example.org\r\n\r\ninner\r\n--b--\r\n".to_vec(),
            b"Subject: x\r\nContent-Type: application/ms-tnef; name=winmail.dat\r\nContent-Transfer-Encoding: base64\r\n\r\neJ8+IgEBEAAyAAAAAAAAAA==\r\n".to_vec(),
        ];
        let start = std::time::Instant::now();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        for round in 0..30_000u32 {
            let Some(seed) = seeds.get(round as usize % seeds.len()) else { continue };
            let mut raw = seed.clone();
            for _ in 0..=(next(&mut state) % 6) {
                let at = (next(&mut state) as usize) % raw.len().max(1);
                match next(&mut state) % 5 {
                    0 => {
                        if let Some(b) = raw.get_mut(at) {
                            *b = (next(&mut state) & 0xff) as u8;
                        }
                    }
                    1 => {
                        if at < raw.len() {
                            raw.remove(at);
                        }
                    }
                    2 => raw.truncate(at),
                    3 => {
                        let end = (at + (next(&mut state) as usize) % 64).min(raw.len());
                        let piece = raw.get(at..end).unwrap_or_default().to_vec();
                        raw.splice(at..at, piece.repeat(1 + (next(&mut state) as usize) % 8));
                    }
                    _ => raw.insert(at.min(raw.len()), b"\r\n"[(next(&mut state) % 2) as usize]),
                }
            }
            let t = std::time::Instant::now();
            let _ = parse_with_files(&raw, MessageId(1), FolderId(0));
            assert!(t.elapsed() < std::time::Duration::from_secs(2), "round {round} took {:?}: {:?}", t.elapsed(), String::from_utf8_lossy(&raw));
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(120), "took {:?}", start.elapsed());
    }
}
