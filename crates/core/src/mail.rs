//! Accounts, folders, messages and addresses.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{DateTime, Error, MAX_FIELD_LEN, Result, clamp_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FolderId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MessageId(pub u64);

/// An account in the store. Stores from before several accounts hold one, with id 0, which owns
/// every folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub u32);

/// What a folder is for, so the interface can name and order it in the person's language whatever
/// the server calls it (RFC 6154 special-use).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FolderRole {
    Inbox,
    Drafts,
    Sent,
    Archive,
    Junk,
    Trash,
    Outbox,
    Other,
}

impl FolderRole {
    /// Sort key for the folder pane: Inbox first, then the usual Outlook order.
    pub fn order(self) -> u8 {
        match self {
            FolderRole::Inbox => 0,
            FolderRole::Drafts => 1,
            FolderRole::Sent => 2,
            FolderRole::Outbox => 3,
            FolderRole::Archive => 4,
            FolderRole::Junk => 5,
            FolderRole::Trash => 6,
            FolderRole::Other => 7,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: FolderId,
    /// The account whose mail it holds.
    #[serde(default)]
    pub account: AccountId,
    pub name: String,
    pub role: FolderRole,
    /// The server mailbox this folder mirrors; `None` for a folder that only exists here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteFolder>,
}

/// Where a folder lives on the account's IMAP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteFolder {
    /// The mailbox name as the server spells it (modified UTF-7), used in commands.
    pub path: String,
    /// `UIDVALIDITY`: when the server changes it, every UID it gave before is void (RFC 9051 §2.3.1.1).
    pub uid_validity: u32,
}

/// What the server last reported for a message. Where the message's own fields differ (it was
/// read, flagged or moved here), the change is still to be sent to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRef {
    /// The folder whose server mailbox holds the message.
    pub folder: FolderId,
    /// The IMAP UID; for a message synced over Microsoft Graph, a number given here in the order
    /// messages were first seen, with the server's own id in [`RemoteRef::id`].
    pub uid: u32,
    pub seen: bool,
    pub flagged: bool,
    /// The server's id for the message, when it is not the UID (Microsoft Graph's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Arc<str>>,
}

/// How a connection to a server is encrypted. There is no unencrypted choice: passwords never
/// travel in the clear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Security {
    /// TLS from the first byte (IMAP 993, SMTP 465); RFC 8314 recommends it.
    #[default]
    Tls,
    /// Plain first, then `STARTTLS` (IMAP 143, SMTP 587).
    StartTls,
}

impl Security {
    pub fn default_imap_port(self) -> u16 {
        match self {
            Security::Tls => 993,
            Security::StartTls => 143,
        }
    }

    pub fn default_smtp_port(self) -> u16 {
        match self {
            Security::Tls => 465,
            Security::StartTls => 587,
        }
    }
}

/// How an account reaches its server. The password is never here: it lives in the operating
/// system's credential store, under the account's user name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountKind {
    Local,
    Imap {
        imap_host: String,
        imap_port: u16,
        smtp_host: String,
        smtp_port: u16,
        /// The sign-in name; empty means the email address.
        #[serde(default)]
        user: String,
        #[serde(default)]
        imap_security: Security,
        #[serde(default)]
        smtp_security: Security,
        /// The OAuth 2.0 provider signed in with ([`OAUTH_PROVIDERS`]: `google`, `microsoft`);
        /// empty means a password.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        oauth: String,
        /// Mail goes over Microsoft Graph, not IMAP and SMTP: for a Microsoft 365 work account
        /// whose organisation turned IMAP off. Only with the `microsoft` sign-in.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        graph: bool,
        /// Mail goes over Exchange Web Services at this address
        /// (`https://mail.example.org/EWS/Exchange.asmx`), not IMAP and SMTP: for an Exchange
        /// Server the organisation runs itself. Signed in to with the password.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        ews: String,
    },
}

/// A provider whose servers take OAuth 2.0 sign-in (XOAUTH2) in place of a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OAuthProvider {
    /// The id kept in the account (`AccountKind::Imap::oauth`).
    pub id: &'static str,
    pub name: &'static str,
    /// The domains of its mail servers: a server is the provider's when its name is one of these
    /// or ends in `.` and one of these.
    pub domains: &'static [&'static str],
    /// Its SMTP server files what it sends in the Sent mailbox itself, so no copy is saved there.
    pub saves_sent: bool,
    /// Its IMAP server (port 993, TLS).
    pub imap_host: &'static str,
    /// Its SMTP server, and whether it takes STARTTLS on port 587 (else TLS on 465).
    pub smtp_host: &'static str,
    pub smtp_starttls: bool,
    /// Address domains whose mail it serves, so choosing it can fill in the servers.
    pub mail_domains: &'static [&'static str],
    /// Where a person makes an app password for it, when that is the way in offered first: no
    /// browser sign-in, so no OAuth app review by the provider is needed.
    pub app_password_url: Option<&'static str>,
    /// The provider has not reviewed this app's sign-in yet, so its page warns before it goes on.
    pub unverified: bool,
}

pub const OAUTH_PROVIDERS: &[OAuthProvider] = &[
    OAuthProvider {
        id: "google",
        name: "Google",
        domains: &["gmail.com", "googlemail.com"],
        saves_sent: true,
        imap_host: "imap.gmail.com",
        smtp_host: "smtp.gmail.com",
        smtp_starttls: false,
        mail_domains: &["gmail.com", "googlemail.com"],
        app_password_url: Some("https://myaccount.google.com/apppasswords"),
        // Google's review of full mail access waits until after the public release.
        unverified: true,
    },
    OAuthProvider {
        id: "microsoft",
        name: "Microsoft",
        domains: &["office365.com", "outlook.com"],
        // Outlook.com and Exchange Online file what SMTP sends in Sent Items themselves (seen on
        // a real Outlook.com account: an APPEND made a second copy).
        saves_sent: true,
        imap_host: "outlook.office365.com",
        smtp_host: "smtp.office365.com",
        smtp_starttls: true,
        mail_domains: &["outlook.com", "hotmail.com", "live.com", "msn.com", "outlook.es", "hotmail.es"],
        // Outlook.com no longer takes passwords over IMAP: browser sign-in only.
        app_password_url: None,
        unverified: false,
    },
];

impl OAuthProvider {
    pub fn get(id: &str) -> Option<&'static OAuthProvider> {
        OAUTH_PROVIDERS.iter().find(|p| p.id == id)
    }

    /// The provider that serves mail for `email` (`ana@gmail.com` is Google's), by its domain.
    pub fn for_address(email: &str) -> Option<&'static OAuthProvider> {
        let domain = email.trim().rsplit_once('@')?.1.trim_end_matches('.').to_ascii_lowercase();
        OAUTH_PROVIDERS.iter().find(|p| p.mail_domains.iter().any(|d| domain == *d))
    }

    /// The provider whose mail server `host` is (`imap.gmail.com` is Google's).
    pub fn for_host(host: &str) -> Option<&'static OAuthProvider> {
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        OAUTH_PROVIDERS.iter().find(|p| p.domains.iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|rest| rest.ends_with('.'))))
    }
}

impl Account {
    /// The OAuth 2.0 provider this account signs in with, if it does not use a password.
    pub fn oauth(&self) -> Option<&'static OAuthProvider> {
        match &self.kind {
            AccountKind::Imap { oauth, .. } if !oauth.is_empty() => OAuthProvider::get(oauth),
            _ => None,
        }
    }

    /// Whether the mail goes over Microsoft Graph ([`AccountKind::Imap`]'s `graph`).
    pub fn mail_over_graph(&self) -> bool {
        matches!(&self.kind, AccountKind::Imap { graph: true, oauth, .. } if oauth == "microsoft")
    }

    /// The Exchange Web Services address the mail goes over ([`AccountKind::Imap`]'s `ews`),
    /// for an account signed in to with a password.
    pub fn mail_over_ews(&self) -> Option<&str> {
        match &self.kind {
            AccountKind::Imap { ews, oauth, .. } if !ews.is_empty() && oauth.is_empty() => Some(ews),
            _ => None,
        }
    }

    /// The sign-in name for an IMAP account: `user`, or the address when that is empty.
    pub fn login(&self) -> Option<&str> {
        match &self.kind {
            AccountKind::Imap { user, .. } if !user.is_empty() => Some(user),
            AccountKind::Imap { .. } => Some(&self.address.email),
            AccountKind::Local => None,
        }
    }

    /// Where this account's secret lives in the system credential store: the service name and
    /// the entry's key (a password under the sign-in name; an OAuth refresh token under
    /// `provider:login`). The app and `ibercorreo-cli` both read it here, so they find the same
    /// entry. `None` for an account with no sign-in.
    pub fn credential_entry(&self) -> Option<(&'static str, String)> {
        // GNOME Settings keeps it.
        if !self.goa.is_empty() {
            return None;
        }
        let login = self.login()?;
        Some(match self.oauth() {
            Some(p) => (OAUTH_KEYRING_SERVICE, format!("{}:{login}", p.id)),
            None => (KEYRING_SERVICE, login.to_string()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    #[serde(default)]
    pub id: AccountId,
    pub name: String,
    pub address: Address,
    pub kind: AccountKind,
    /// The account's CalDAV address (`https://…`: a server, principal or calendar), signed in to
    /// with the same name and password as the mail; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caldav: String,
    /// Text added to new messages, replies and forwards from this account (plain text, at most
    /// [`MAX_SIGNATURE_LEN`] bytes); empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signature: String,
    /// The GNOME Online Accounts account (its id, `account_…`) the mail signs in through: GNOME
    /// Settings keeps the password or token, and is asked for it at each sign-in; nothing is kept
    /// here or in the credential store. Empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goa: String,
    /// The GNOME Online Accounts account the calendars and contacts ([`Account::caldav`]) sign in
    /// through, with its own name, when it is not the mail's (a Nextcloud account in GNOME
    /// Settings). Empty: as the mail.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dav_goa: String,
}

/// The credential store's service name for account passwords. It keeps the app's first name
/// ("Iber Correo"), so passwords saved before the rename to Tinta Correo are still found.
pub const KEYRING_SERVICE: &str = "Iber Correo";
/// The credential store's service name for OAuth refresh tokens (`provider:login`), kept like
/// [`KEYRING_SERVICE`].
pub const OAUTH_KEYRING_SERVICE: &str = "Iber Correo OAuth";

/// The longest signature kept.
pub const MAX_SIGNATURE_LEN: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Address {
    pub name: Option<String>,
    pub email: String,
}

impl Address {
    pub fn new(name: Option<&str>, email: &str) -> Result<Address> {
        let email = email.trim();
        if !is_plausible_email(email) {
            return Err(Error::invalid("address", format!("{email:?}")));
        }
        let name = name.map(|n| clamp_text(n.trim(), 1024).to_string()).filter(|n| !n.is_empty());
        Ok(Address { name, email: email.to_string() })
    }

    /// `Name <user@host>`, `"Name" <user@host>` or a bare `user@host`.
    pub fn parse(s: &str) -> Result<Address> {
        let s = s.trim();
        match (s.rfind('<'), s.rfind('>')) {
            (Some(lt), Some(gt)) if lt < gt => {
                let email = s.get(lt + 1..gt).unwrap_or("");
                let name = s.get(..lt).unwrap_or("").trim().trim_matches('"').trim();
                Address::new(Some(name), email)
            }
            _ => Address::new(None, s),
        }
    }

    /// A comma-separated list. Commas inside quotes belong to the name.
    pub fn parse_list(s: &str) -> Result<Vec<Address>> {
        let mut out = Vec::new();
        let mut start = 0;
        let mut quoted = false;
        for (i, c) in s.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ',' | ';' if !quoted => {
                    push_part(&mut out, s.get(start..i).unwrap_or(""))?;
                    start = i + c.len_utf8();
                }
                _ => {}
            }
        }
        push_part(&mut out, s.get(start..).unwrap_or(""))?;
        Ok(out)
    }

    /// What the message list shows: the name if there is one, otherwise the address.
    pub fn display(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.email)
    }
}

fn push_part(out: &mut Vec<Address>, part: &str) -> Result<()> {
    const MAX_RECIPIENTS: usize = 10_000;
    if part.trim().is_empty() {
        return Ok(());
    }
    if out.len() >= MAX_RECIPIENTS {
        return Err(Error::TooLarge { what: "recipient list", size: out.len() + 1, limit: MAX_RECIPIENTS });
    }
    out.push(Address::parse(part)?);
    Ok(())
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.name {
            Some(n) if n.contains([',', '"', '<', '>', ';', '@']) => write!(f, "\"{}\" <{}>", n.replace('"', "'"), self.email),
            Some(n) => write!(f, "{n} <{}>", self.email),
            None => f.write_str(&self.email),
        }
    }
}

/// One `@`, something on each side, no spaces or angle brackets, at most 254 bytes (RFC 5321).
fn is_plausible_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    s.len() <= 254
        && !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';' | '"'))
}

/// Largest invitation kept with a message (a real one is a few KiB, with its time zones).
pub const MAX_INVITE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub mime_type: String,
    pub size: usize,
    /// Tinta: the SHA-256 of the contents (64 lowercase hex digits) when the store keeps them in
    /// its attachment files (`ibercorreo_store::files`); `None` for mail that arrived before
    /// contents were kept, or a file too large to keep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The part's `Content-ID` without its angle brackets, at most [`MAX_CONTENT_ID_BYTES`]: an
    /// HTML body shows the part where it says `cid:` and this id (RFC 2392).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_id: Option<String>,
}

/// Most bytes of an [`Attachment::content_id`] kept.
pub const MAX_CONTENT_ID_BYTES: usize = 256;

/// A `Content-ID` or a `cid:` address made comparable: without `cid:`, angle brackets and
/// surrounding space, percent-escapes decoded (as RFC 2392 writes them in URLs), and lowercased
/// (servers and mail programs differ in case). `None` when nothing is left or it is too long.
pub fn content_id_key(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let raw = match raw.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("cid:") => raw.get(4..).unwrap_or(""),
        _ => raw,
    };
    let raw = raw.trim().trim_start_matches('<').trim_end_matches('>').trim();
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = |j: usize| bytes.get(j).and_then(|c| (*c as char).to_digit(16));
        match (b, hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push(u8::try_from(h * 16 + l).unwrap_or(b'?'));
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
        if out.len() > MAX_CONTENT_ID_BYTES {
            return None;
        }
    }
    let key = String::from_utf8_lossy(&out).to_lowercase();
    if key.is_empty() { None } else { Some(key) }
}

/// What a message says, apart from its headers, so a store can leave it on disk until it is read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Content {
    /// Plain-text body. HTML-only mail is reduced to text by `ibercorreo-mime`; remote content is
    /// never fetched.
    pub body: String,
    /// The formatted body of an HTML message, made safe ([`crate::rich`]); `None` for plain mail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich: Option<crate::rich::Rich>,
    /// The iCalendar part of a meeting invitation, a reply to one or a cancellation (iMIP, RFC
    /// 6047), as text: at most [`MAX_INVITE_BYTES`]. A message being sent carries its reply here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
    /// Tinta: its message id and the ids it answers, as text ([`ThreadIds`]).
    #[serde(default, skip_serializing_if = "ThreadIds::is_empty")]
    pub ids: ThreadIds,
}

/// Most characters kept as a message's [`Message::preview`] while its content is on disk.
pub const SNIPPET_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub folder: FolderId,
    pub from: Option<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    /// Blind copies: sent to, never written into the message's headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<Address>,
    pub subject: String,
    /// When it was sent, in the sender's wall-clock time (UTC offset applied by the parser).
    pub date: Option<DateTime>,
    /// What the message says. `None` while a store keeps it on disk: the store reads it back
    /// when asked (`Store::content`). Written in line with the other fields when present.
    #[serde(flatten)]
    content: Option<Arc<Content>>,
    /// The start of the body, for the message list, kept while the content is on disk; with the
    /// content here, the preview is read from it instead.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    snippet: String,
    /// Whether the content has a formatted body and an invitation, kept like `snippet`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    html: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    has_invite: bool,
    pub attachments: Vec<Attachment>,
    pub seen: bool,
    pub flagged: bool,
    /// The server copy, for a synced message; `None` for one that only exists here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteRef>,
    /// Tinta: the colour categories given to it, by name ([`Category`]), at most
    /// [`MAX_MESSAGE_CATEGORIES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// Tinta: only the header came from the server (mail older than the account's window); the
    /// text is downloaded when the person opens it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// Tinta: a 64-bit key of its `Message-ID` ([`id_key`]), the id itself being kept with the
    /// content on disk ([`ThreadIds`]) so that a mailbox of 150,000 messages holds eight bytes
    /// here. `None` for mail kept before this was read, and for a message written here that has
    /// not been sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_key: Option<u64>,
    /// Tinta: the keys of the ids it answers (`References`, then `In-Reply-To` if that is not
    /// among them), oldest first, at most [`MAX_REFERENCES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ref_keys: Vec<u64>,
    /// Tinta: a letter in the Outbox that waits for this time (UTC) before it is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_at: Option<DateTime>,
    /// Tinta: remind the person about this message at this time (UTC), as a flag with a date does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind_at: Option<DateTime>,
}

/// Tinta: the message ids of a message, as text: its own `Message-ID` and the ids it answers.
/// Kept with the content (on disk for a big mailbox); the message holds only their keys.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadIds {
    /// Its `Message-ID`, without the angle brackets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// The ids it answers, oldest first, at most [`MAX_REFERENCES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
}

impl ThreadIds {
    pub fn is_empty(&self) -> bool {
        self.message_id.is_none() && self.references.is_empty()
    }
}

/// A stable 64-bit key (FNV-1a) of a message id, for telling ids apart without keeping them in
/// memory. It is written to the store, so it never changes.
pub fn id_key(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Most `References` kept for a message (the newest ones, as the oldest is the thread's root: the
/// first is kept too).
pub const MAX_REFERENCES: usize = 20;
/// Longest message id kept, in bytes.
pub const MAX_MESSAGE_ID_LEN: usize = 255;

/// A `Message-ID` as kept: no angle brackets or spaces, at most [`MAX_MESSAGE_ID_LEN`] bytes;
/// `None` when nothing is left.
pub fn clean_message_id(raw: &str) -> Option<String> {
    let id: String = raw.trim().trim_start_matches('<').trim_end_matches('>').chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
    let id = clamp_text(&id, MAX_MESSAGE_ID_LEN).to_string();
    (!id.is_empty()).then_some(id)
}

/// The messages grouped into conversations, by the indexes in `messages` (which is not reordered):
/// each group in the order of `messages`, the groups in the order of their first member.
///
/// A message that carries `Message-ID` or `References` is joined only to the messages it is linked
/// with by those headers: one answers the other, or both answer the same message. Its subject does
/// not join it to anything, so unrelated mail called "Factura" stays apart. A message with no such
/// headers (mail kept before they were read) is joined by its subject, as before, to others
/// without them ([`conversation_topic`]), and one with no subject is alone.
pub fn conversations(messages: &[&Message]) -> Vec<Vec<usize>> {
    use std::collections::HashMap;
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent.get(i).is_some_and(|&p| p != i) {
            let p = parent.get(i).copied().unwrap_or(i);
            let up = parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = parent.get_mut(i) {
                *slot = up;
            }
            i = up;
        }
        i
    }
    let mut parent: Vec<usize> = (0..messages.len()).collect();
    let join = |parent: &mut Vec<usize>, a: usize, b: usize| {
        let (ra, rb) = (find(parent, a), find(parent, b));
        if ra != rb
            && let Some(slot) = parent.get_mut(ra.max(rb))
        {
            *slot = ra.min(rb);
        }
    };
    let mut by_id: HashMap<u64, usize> = HashMap::new();
    for (i, m) in messages.iter().enumerate() {
        if let Some(id) = m.id_key {
            // Copies of one message (the same id in two folders, or filed twice) are one conversation.
            match by_id.get(&id) {
                Some(&j) => join(&mut parent, i, j),
                None => {
                    by_id.insert(id, i);
                }
            }
        }
    }
    let mut by_ref: HashMap<u64, usize> = HashMap::new();
    let mut by_topic: HashMap<String, usize> = HashMap::new();
    let mut linked: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for (i, m) in messages.iter().enumerate() {
        if m.id_key.is_some() || !m.ref_keys.is_empty() {
            for r in &m.ref_keys {
                if let Some(&j) = by_id.get(r) {
                    join(&mut parent, i, j);
                    linked.insert(i);
                }
                // Two answers to a message that is not here (in another folder) are one conversation.
                match by_ref.get(r) {
                    Some(&j) => {
                        join(&mut parent, i, j);
                        linked.insert(i);
                        linked.insert(j);
                    }
                    None => {
                        by_ref.insert(*r, i);
                    }
                }
            }
        } else if let Some(topic) = conversation_topic(&m.subject) {
            match by_topic.get(&topic) {
                Some(&j) => join(&mut parent, i, j),
                None => {
                    by_topic.insert(topic, i);
                }
            }
        }
    }
    // An answer whose start is not among the messages (mail kept before the headers were read has
    // no id to name) joins the old mail with its subject; a message that answers nothing never does.
    for (i, m) in messages.iter().enumerate() {
        if !m.ref_keys.is_empty()
            && !linked.contains(&i)
            && let Some(&j) = conversation_topic(&m.subject).and_then(|t| by_topic.get(&t))
        {
            join(&mut parent, i, j);
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for i in 0..messages.len() {
        let root = find(&mut parent, i);
        match at.get(&root) {
            Some(&g) => {
                if let Some(group) = groups.get_mut(g) {
                    group.push(i);
                }
            }
            None => {
                at.insert(root, groups.len());
                groups.push(vec![i]);
            }
        }
    }
    groups
}

/// Tinta: a colour category, as mail programs offer them: a name and one of [`CATEGORY_COLORS`].
/// Categories are kept on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    /// An index into [`CATEGORY_COLORS`].
    pub color: u8,
}

/// The colours a category can have, by name (front ends draw them in their own shades).
pub const CATEGORY_COLORS: [&str; 8] = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "grey"];
/// Most categories kept.
pub const MAX_CATEGORIES: usize = 100;
/// Most categories one message can have.
pub const MAX_MESSAGE_CATEGORIES: usize = 16;
/// Longest category name, in bytes.
pub const MAX_CATEGORY_NAME: usize = 64;

/// A category name as kept: one line, spaces collapsed, at most [`MAX_CATEGORY_NAME`] bytes;
/// `None` when nothing is left.
pub fn category_name(raw: &str) -> Option<String> {
    let joined = raw.split_whitespace().filter(|w| !w.chars().all(char::is_control)).collect::<Vec<_>>().join(" ");
    let clean: String = joined.chars().filter(|c| !c.is_control()).collect();
    let name = clamp_text(&clean, MAX_CATEGORY_NAME).trim().to_string();
    (!name.is_empty()).then_some(name)
}

impl Message {
    /// Tinta: whether it has the category `name` (names compare without regard to case).
    pub fn has_category(&self, name: &str) -> bool {
        self.categories.iter().any(|c| c.to_lowercase() == name.to_lowercase())
    }

    /// A blank message in `folder`; callers fill the rest.
    pub fn new(id: MessageId, folder: FolderId) -> Message {
        Message {
            id,
            folder,
            from: None,
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: String::new(),
            date: None,
            content: Some(Arc::default()),
            snippet: String::new(),
            html: false,
            has_invite: false,
            attachments: Vec::new(),
            seen: false,
            flagged: false,
            remote: None,
            categories: Vec::new(),
            partial: false,
            id_key: None,
            ref_keys: Vec::new(),
            send_at: None,
            remind_at: None,
        }
    }

    pub fn set_subject(&mut self, s: &str) {
        self.subject = clamp_text(s, MAX_FIELD_LEN).to_string();
    }

    /// What the message says, if it is here: `None` while a store keeps it on disk.
    pub fn content(&self) -> Option<&Content> {
        self.content.as_deref()
    }

    /// The content shared, for a store that keeps it apart (an `Arc` copy, not the text).
    pub fn shared_content(&self) -> Option<&Arc<Content>> {
        self.content.as_ref()
    }

    /// The content to change, if it is here (copied first if it is shared).
    pub fn content_mut(&mut self) -> Option<&mut Content> {
        self.content.as_mut().map(Arc::make_mut)
    }

    /// Tinta: take what `full` (the whole message, as the server sent it) says, keeping what is
    /// this program's: id, folder, read and flag state, server copy and categories.
    pub fn fill_from(&mut self, full: Message) {
        let keep = (self.id, self.folder, self.seen, self.flagged, self.remote.take(), std::mem::take(&mut self.categories));
        *self = full;
        (self.id, self.folder, self.seen, self.flagged, self.remote, self.categories) = keep;
        self.partial = false;
    }

    /// Tinta: keep the keys of `ids` (the text goes with the content, [`Content::ids`]).
    pub fn set_thread(&mut self, ids: &ThreadIds) {
        self.id_key = ids.message_id.as_deref().map(id_key);
        self.ref_keys = ids.references.iter().map(|r| id_key(r)).collect();
    }

    /// Give the message its content (one read back from disk, or new).
    pub fn set_content(&mut self, content: Arc<Content>) {
        self.content = Some(content);
    }

    /// The message without its content, as a store writes it beside the content it keeps on
    /// disk: the preview is kept, so the message list needs no content.
    pub fn headers_only(&self) -> Message {
        let snippet = self.preview(SNIPPET_CHARS);
        Message { content: None, snippet, html: self.is_html(), has_invite: self.has_invite(), ..self.clone() }
    }

    /// Whether the message has a formatted (HTML) body.
    pub fn is_html(&self) -> bool {
        self.content.as_ref().map_or(self.html, |c| c.rich.is_some())
    }

    /// Whether the message carries a meeting invitation (or a reply to one).
    pub fn has_invite(&self) -> bool {
        self.content.as_ref().map_or(self.has_invite, |c| c.invite.is_some())
    }

    /// The first line of the body, for the message list preview.
    pub fn preview(&self, max_chars: usize) -> String {
        let line = match &self.content {
            Some(c) => c.body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""),
            None => self.snippet.as_str(),
        };
        let mut out: String = line.chars().take(max_chars).collect();
        if line.chars().count() > max_chars {
            out.push('…');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_entries_are_where_the_app_keeps_them() {
        let mut a = Account {
            id: AccountId(0),
            name: String::new(),
            address: Address::parse("ana@gmail.com").unwrap(),
            kind: AccountKind::Local,
            caldav: String::new(),
            signature: String::new(),
            goa: String::new(),
            dav_goa: String::new(),
        };
        assert_eq!(a.credential_entry(), None);
        a.kind = AccountKind::Imap {
            imap_host: "imap.gmail.com".into(),
            imap_port: 993,
            smtp_host: "smtp.gmail.com".into(),
            smtp_port: 465,
            user: "login".into(),
            imap_security: Default::default(),
            smtp_security: Default::default(),
            oauth: String::new(),
            graph: false,
            ews: String::new(),
        };
        assert_eq!(a.credential_entry(), Some((KEYRING_SERVICE, "login".to_string())));
        assert_eq!(a.mail_over_ews(), None);
        if let AccountKind::Imap { ews, .. } = &mut a.kind {
            *ews = "https://mail.contoso.es/EWS/Exchange.asmx".into();
        }
        assert_eq!(a.mail_over_ews(), Some("https://mail.contoso.es/EWS/Exchange.asmx"));
        if let AccountKind::Imap { oauth, .. } = &mut a.kind {
            *oauth = "google".into();
        }
        assert_eq!(a.credential_entry(), Some((OAUTH_KEYRING_SERVICE, "google:login".to_string())));
        // Signed in through GNOME Settings: nothing of it in the credential store.
        a.goa = "account_1700000000_2".into();
        assert_eq!(a.credential_entry(), None);
    }

    #[test]
    fn oauth_providers_by_server_name() {
        assert_eq!(OAuthProvider::for_host("imap.gmail.com").map(|p| p.id), Some("google"));
        assert_eq!(OAuthProvider::for_address("Ana@GMail.com").map(|p| p.id), Some("google"));
        assert_eq!(OAuthProvider::for_address("ana@hotmail.com").map(|p| p.id), Some("microsoft"));
        for other in ["ana@example.org", "ana", "ana@", "@gmail.com.evil.org", "gmail.com"] {
            assert_eq!(OAuthProvider::for_address(other).map(|p| p.id), None, "{other}");
        }
        for p in OAUTH_PROVIDERS {
            assert_eq!(OAuthProvider::for_host(p.imap_host).map(|x| x.id), Some(p.id));
            assert_eq!(OAuthProvider::for_host(p.smtp_host).map(|x| x.id), Some(p.id));
        }
        assert_eq!(OAuthProvider::for_host("SMTP.Office365.com.").map(|p| p.id), Some("microsoft"));
        assert_eq!(OAuthProvider::for_host("outlook.com").map(|p| p.id), Some("microsoft"));
        // Only whole labels: a look-alike domain is not the provider.
        for other in ["imap.notgmail.com", "gmail.com.evil.org", "mail.example.org", ""] {
            assert_eq!(OAuthProvider::for_host(other), None, "{other}");
        }
        assert_eq!(OAuthProvider::get("google").map(|p| p.name), Some("Google"));
        assert!(OAuthProvider::get("").is_none());
    }

    #[test]
    fn parses_addresses() {
        let a = Address::parse("Ana Souza <ana@example.org>").unwrap();
        assert_eq!(a.name.as_deref(), Some("Ana Souza"));
        assert_eq!(a.email, "ana@example.org");
        let b = Address::parse("  bob@example.org ").unwrap();
        assert_eq!(b.name, None);
        assert_eq!(b.display(), "bob@example.org");
        let c = Address::parse("\"Silva, João\" <joao@example.pt>").unwrap();
        assert_eq!(c.to_string(), "\"Silva, João\" <joao@example.pt>");
        for bad in ["", "no-at-sign", "@example.org", "a@", "a@b@c", "a b@c.d", "<>", "Name <>", "><"] {
            assert!(Address::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parses_lists_with_quoted_commas() {
        let l = Address::parse_list("\"Silva, João\" <joao@example.pt>, ana@example.org; ,").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l.first().and_then(|a| a.name.as_deref()), Some("Silva, João"));
        assert!(Address::parse_list("").unwrap().is_empty());
        assert!(Address::parse_list("ok@x.y, broken").is_err());
    }

    #[test]
    fn preview_takes_first_text_line() {
        let mut m = Message::new(MessageId(1), FolderId(0));
        m.content_mut().unwrap().body = "\n\n  Olá, equipa! Segue a agenda da reunião.\nSecond".into();
        assert_eq!(m.preview(10), "Olá, equip…");
        let away = m.headers_only();
        assert_eq!(away.content(), None);
        assert_eq!(away.preview(10), "Olá, equip…", "the preview stays with the headers");
        assert!(!away.is_html() && !away.has_invite());
        m.content_mut().unwrap().invite = Some("BEGIN:VCALENDAR".into());
        m.content_mut().unwrap().rich = Some(crate::rich::Rich::default());
        let away = m.headers_only();
        assert!(away.is_html() && away.has_invite(), "kept with the headers too");
        m.content_mut().unwrap().body.clear();
        assert_eq!(m.preview(10), "");
    }

    /// A message is written with its content in line, as before content could stay on disk; one
    /// written without it reads back without it, never with an empty body.
    #[test]
    fn content_is_written_in_line_and_may_be_left_out() {
        let mut m = Message::new(MessageId(1), FolderId(0));
        m.set_subject("Hola");
        let c = m.content_mut().unwrap();
        c.body = "Bom dia".into();
        c.invite = Some("BEGIN:VCALENDAR".into());
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["body"], "Bom dia");
        assert_eq!(json["invite"], "BEGIN:VCALENDAR");
        let back: Message = serde_json::from_value(json).unwrap();
        assert_eq!(back, m);

        let headers = serde_json::to_value(m.headers_only()).unwrap();
        assert!(headers.get("body").is_none() && headers.get("invite").is_none(), "{headers}");
        let back: Message = serde_json::from_value(headers).unwrap();
        assert_eq!(back.content(), None);
        assert_eq!(back.subject, "Hola");
        assert_eq!(back.preview(20), "Bom dia");
    }
}

/// Tinta: the topic of a conversation, as mail programs group mail: the subject without the
/// `Re:`, `Fwd:` and the like that replies and forwards put before it (in the languages Correo
/// speaks and those mail programs commonly write), lowercased, spaces collapsed. `None` for a
/// subject that is empty once they are gone: such mail is never grouped.
pub fn conversation_topic(subject: &str) -> Option<String> {
    const PREFIXES: &[&str] = &[
        "re",
        "fw",
        "fwd",
        "aw",
        "wg",
        "sv",
        "vs",
        "rv",
        "tr",
        "rif",
        "r",
        "i",
        "odp",
        "pd",
        "res",
        "enc",
        "antw",
        "doorst",
        "ynt",
        "vá",
        "vl",
        "fs",
        "отв",
        "ответ",
        "пер",
        "переслано",
        "відп",
        "відповідь",
        "пересл",
        "ats",
        "per",
        "re[2]",
    ];
    let mut rest = subject.trim().to_lowercase();
    // Bounded: each pass removes at least one character.
    for _ in 0..32 {
        let trimmed = rest.trim_start();
        let Some(colon) = trimmed.find([':', '：']) else { break };
        let head = trimmed.get(..colon).unwrap_or("").trim();
        // `Re[2]:`, `RE(3):` count as one reply prefix.
        let base = head.split(['[', '(']).next().unwrap_or("").trim();
        if !PREFIXES.contains(&base) {
            break;
        }
        let after = trimmed.get(colon..).and_then(|t| t.chars().next().map(|c| colon + c.len_utf8())).unwrap_or(trimmed.len());
        rest = trimmed.get(after..).unwrap_or("").to_string();
    }
    let topic = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    (!topic.is_empty()).then_some(topic)
}

#[cfg(test)]
mod conversation_tests {
    use super::conversation_topic;

    #[test]
    fn replies_and_forwards_share_their_topic() {
        let t = |s: &str| conversation_topic(s);
        let base = t("Presupuesto del segundo trimestre");
        for s in [
            "Re: Presupuesto del segundo trimestre",
            "RE: RE: Fwd:  presupuesto   del segundo trimestre",
            "AW: WG: Presupuesto del segundo trimestre",
            "Re[2]: Presupuesto del segundo trimestre",
            "Відп: Presupuesto del segundo trimestre",
            "RV: Presupuesto del segundo trimestre ",
        ] {
            assert_eq!(t(s), base, "{s}");
        }
        assert_eq!(t("Meeting: Monday").as_deref(), Some("meeting: monday"), "a colon inside the subject stays");
        assert_eq!(t("Re:"), None);
        assert_eq!(t("   "), None);
        assert!(t(&"Re: ".repeat(1000)).is_some(), "bounded: past 32 prefixes the rest is the topic");
        assert_eq!(t("Re: Ünïcödé ✓").as_deref(), Some("ünïcödé ✓"));
    }
}

#[cfg(test)]
mod thread_header_conversation_tests {
    use super::*;
    use crate::FolderId;

    fn msg(id: u64, subject: &str, mid: Option<&str>, refs: &[&str]) -> Message {
        let mut m = Message::new(MessageId(id), FolderId(0));
        m.set_subject(subject);
        m.id_key = mid.map(id_key);
        m.ref_keys = refs.iter().map(|r| id_key(r)).collect();
        m
    }
    fn ids(all: &[Message]) -> Vec<Vec<u64>> {
        let refs: Vec<&Message> = all.iter().collect();
        conversations(&refs).into_iter().map(|g| g.into_iter().map(|i| all[i].id.0).collect()).collect()
    }

    #[test]
    fn the_same_subject_from_unrelated_people_is_not_one_conversation() {
        let all = [msg(1, "Factura", Some("a@x"), &[]), msg(2, "Factura", Some("b@y"), &[]), msg(3, "Re: Factura", Some("c@x"), &["a@x"])];
        assert_eq!(ids(&all), [vec![1, 3], vec![2]]);
    }

    #[test]
    fn answers_join_by_their_references_even_when_the_subject_changed_or_the_start_is_missing() {
        let all =
            [msg(1, "Plan", Some("r1"), &["root"]), msg(2, "Plan (new title)", Some("r2"), &["root", "r1"]), msg(3, "Otro asunto", Some("o1"), &[])];
        assert_eq!(ids(&all), [vec![1, 2], vec![3]], "two answers to a message that is not here belong together");
    }

    #[test]
    fn a_message_kept_with_ids_as_text_still_loads_and_the_keys_survive_a_round_trip() {
        // The first build that read the ids kept them as text in these fields.
        let old = r#"{"id":1,"folder":0,"from":null,"to":[],"cc":[],"subject":"s","date":null,"attachments":[],"seen":false,"flagged":false,"message_id":"a@x","references":["b@x"]}"#;
        let m: Message = serde_json::from_str(old).unwrap();
        assert!(m.id_key.is_none() && m.ref_keys.is_empty(), "read as mail without the headers");
        let mut keyed = msg(2, "t", Some("c@x"), &["a@x"]);
        keyed.set_content(Arc::new(Content {
            ids: ThreadIds { message_id: Some("c@x".into()), references: vec!["a@x".into()] },
            ..Content::default()
        }));
        let back: Message = serde_json::from_str(&serde_json::to_string(&keyed).unwrap()).unwrap();
        assert_eq!((back.id_key, back.ref_keys.clone()), (Some(id_key("c@x")), vec![id_key("a@x")]));
        assert_eq!(back.content().unwrap().ids.references, ["a@x"]);
    }

    #[test]
    fn copies_of_one_message_are_one_conversation() {
        let all = [msg(1, "Factura", Some("same@x"), &[]), msg(2, "Factura", Some("other@y"), &[]), msg(3, "Factura", Some("same@x"), &[])];
        assert_eq!(ids(&all), [vec![1, 3], vec![2]]);
    }

    #[test]
    fn an_answer_to_mail_kept_without_headers_stays_with_it_but_new_mail_does_not_join_it() {
        let all = [
            msg(1, "Plan de obra", None, &[]),
            msg(2, "Re: Plan de obra", Some("n1@x"), &["old-start@x"]),
            msg(3, "Plan de obra", Some("n2@y"), &[]),
        ];
        assert_eq!(ids(&all), [vec![1, 2], vec![3]], "the reply is not cut off from the old mail; unrelated new mail stays apart");
        let answered = [msg(1, "Plan", None, &[]), msg(2, "Re: Plan", Some("a"), &["x"]), msg(3, "Re: Plan", Some("b"), &["a"])];
        assert_eq!(ids(&answered), [vec![1, 2, 3]], "a later answer follows through the reply");
    }

    #[test]
    fn mail_without_the_headers_still_groups_by_subject_and_never_joins_mail_with_them() {
        let all = [msg(1, "Re: Budget", None, &[]), msg(2, "Budget", None, &[]), msg(3, "Budget", Some("n@x"), &[]), msg(4, "", None, &[])];
        assert_eq!(ids(&all), [vec![1, 2], vec![3], vec![4]]);
    }
}
