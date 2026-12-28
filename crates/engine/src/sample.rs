//! A sample mailbox and calendar for screenshots, demos and tests. All names, addresses
//! (`example.*`, RFC 2606) and text are invented for Tinta Correo.

use std::sync::Arc;

use ibercorreo_core::calendar::When;
use ibercorreo_core::mail::{Account, AccountKind, Attachment};
use ibercorreo_core::{AccountId, Address, Contact, Content, Date, DateTime, Event, EventId, FolderRole, Message, MessageId, Result};
use ibercorreo_store::Store;

struct Mail {
    from: &'static str,
    subject: &'static str,
    days_ago: i64,
    hour: u8,
    body: &'static str,
    seen: bool,
    flagged: bool,
    attachment: Option<&'static str>,
}

const INBOX: &[Mail] = &[
    Mail {
        from: "Marta Iglesias <marta@example.es>",
        subject: "Presupuesto del segundo trimestre",
        days_ago: 0,
        hour: 9,
        body: "Hola Denys,\n\nTe envío el presupuesto revisado. Las cifras de marketing bajaron un 4 %.\nLo vemos el lunes en la reunión.\n\nUn saludo,\nMarta",
        seen: false,
        flagged: true,
        attachment: Some("presupuesto-t2.xlsx"),
    },
    Mail {
        from: "Rui Carvalho <rui@example.pt>",
        subject: "Formação Tinta Texto: datas",
        days_ago: 0,
        hour: 8,
        body: "Bom dia!\n\nConfirmo a formação para quinta e sexta, das 10h às 13h.\nPrecisamos de projetor na sala 2.\n\nAbraço,\nRui",
        seen: false,
        flagged: false,
        attachment: None,
    },
    Mail {
        from: "Олена Коваль <olena@example.com.ua>",
        subject: "Звіт за жовтень",
        days_ago: 1,
        hour: 17,
        body: "Добрий день!\n\nНадсилаю звіт за жовтень у PDF. Відкриється в Tinta PDF.\n\nЗ повагою,\nОлена",
        seen: true,
        flagged: false,
        attachment: Some("zvit-zhovten.pdf"),
    },
    Mail {
        from: "Support desk <help@example.org>",
        subject: "Ticket #2041 resolved",
        days_ago: 3,
        hour: 11,
        body: "Your ticket about printer setup has been resolved.\nReply to this message to reopen it.",
        seen: true,
        flagged: false,
        attachment: None,
    },
];

/// An HTML newsletter, to show formatted mail with its remote images blocked.
const NEWSLETTER: &str = "<html><head><style>h1{color:#1F7A8C}</style></head><body>\
<div style=\"display:none\">Esta semana: novo menu de outono&zwnj;&nbsp;&zwnj;&nbsp;</div>\
<p><img src=\"https://cdn.example.net/cafe-azul-logo.png\" alt=\"Café Azul\" width=\"120\"></p>\
<h1>Novidades de outubro</h1>\
<p>Olá Denys,</p><p>O nosso <b>menu de outono</b> já chegou. Esta semana temos:</p>\
<ul><li>Sopa de abóbora com gengibre</li><li>Bolo de castanha, <i>feito na casa</i></li><li>Chá de maçã e canela</li></ul>\
<p>Reserve a sua mesa em <a href=\"https://cafe-azul.example.net/reservas\">cafe-azul.example.net</a>.</p>\
<blockquote>&ldquo;O melhor café do bairro.&rdquo; &mdash; um cliente</blockquote>\
<hr><p style=\"font-size:12px\">Café Azul &middot; Rua das Flores 12 &middot; <a href=\"https://cafe-azul.example.net/sair\">Cancelar subscrição</a></p>\
<img src=\"https://track.example.net/open.gif?u=denys\" width=\"1\" height=\"1\"></body></html>";

/// A phishing-shaped message: its link shows one site and goes to another.
const PHISHING: &str = "<p>Dear customer,</p><p>Your account will be <b>suspended</b> today. Sign in to keep it:</p>\
<p><a href=\"https://login.example.info/verify\">https://www.bank.example/secure</a></p><p>Bank Support</p>";

fn addr(s: &str) -> Result<Address> {
    Address::parse(s)
}

/// The sample store, dated around `today`.
pub fn store(today: Date) -> Result<Store> {
    let mut s = Store::new();
    let work = s.add_account(Account {
        id: AccountId(0),
        name: "Work".into(),
        address: addr("Denys <denys@example.com>")?,
        kind: AccountKind::Local,
        caldav: String::new(),
        signature: String::new(),
        goa: String::new(),
        dav_goa: String::new(),
    })?;
    let inbox = s.folder_by_role(work, FolderRole::Inbox)?;
    let sent = s.folder_by_role(work, FolderRole::Sent)?;
    for (i, mail) in INBOX.iter().enumerate() {
        let mut m = Message::new(MessageId(0), inbox);
        m.from = Some(addr(mail.from)?);
        m.to = vec![addr("Denys <denys@example.com>")?];
        m.set_subject(mail.subject);
        m.date = Some(DateTime::new(today.add_days(-mail.days_ago)?, mail.hour, (i as u8).saturating_mul(7) % 60, 0)?);
        m.set_content(text(mail.body));
        m.seen = mail.seen;
        m.flagged = mail.flagged;
        if let Some(name) = mail.attachment {
            // The PDF's contents are kept, as for mail that arrives, so it can be saved; the
            // spreadsheet's are not, as for mail synced before contents were kept.
            let attachment = if name.ends_with(".pdf") {
                let bytes = sample_pdf();
                let size = bytes.len();
                Attachment { name: name.into(), mime_type: "application/pdf".into(), size, sha256: s.keep_file(bytes), content_id: None }
            } else {
                let mime_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
                Attachment { name: name.into(), mime_type: mime_type.into(), size: 48_213, sha256: None, content_id: None }
            };
            m.attachments.push(attachment);
        }
        s.add_message(m)?;
    }
    for (role, from, subject, days_ago, html) in [
        (FolderRole::Inbox, "Café Azul <novidades@example.net>", "Novidades de outubro", 2, NEWSLETTER),
        (FolderRole::Junk, "Bank Support <support@example.info>", "Confirm your account", 1, PHISHING),
    ] {
        let mut m = Message::new(MessageId(0), s.folder_by_role(work, role)?);
        m.from = Some(addr(from)?);
        m.to = vec![addr("Denys <denys@example.com>")?];
        m.set_subject(subject);
        m.date = Some(DateTime::new(today.add_days(-days_ago)?, 7, 15, 0)?);
        let rich = ibercorreo_mime::html::to_rich(html);
        m.set_content(Arc::new(Content { body: rich.to_text(), rich: Some(rich), invite: None, ..Content::default() }));
        m.seen = role != FolderRole::Inbox;
        s.add_message(m)?;
    }
    // A meeting invitation, to answer from the reading pane.
    let mut m = Message::new(MessageId(0), inbox);
    m.from = Some(addr("Marta Iglesias <marta@example.es>")?);
    m.to = vec![addr("Denys <denys@example.com>")?];
    m.set_subject("Invitación: Revisión del presupuesto");
    m.date = Some(DateTime::new(today, 7, 50, 0)?);
    let body = "Marta Iglesias te invita a una reunión.\n\nRevisión del presupuesto\nMañana, 16:00–17:00 (Madrid), Sala 1\n\nRepasamos las cifras del segundo trimestre.";
    let day = today.add_days(1)?;
    let ymd = format!("{:04}{:02}{:02}", day.year(), day.month(), day.day());
    let invite = Some(format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Tinta Office//Tinta Correo sample//EN\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\n\
UID:sample-budget-review@example.es\r\nSEQUENCE:0\r\nDTSTAMP:{ymd}T065000Z\r\n\
DTSTART;TZID=Europe/Madrid:{ymd}T160000\r\nDTEND;TZID=Europe/Madrid:{ymd}T170000\r\n\
SUMMARY:Revisión del presupuesto\r\nLOCATION:Sala 1\r\nDESCRIPTION:Repasamos las cifras del segundo trimestre.\r\n\
ORGANIZER;CN=Marta Iglesias:mailto:marta@example.es\r\n\
ATTENDEE;CN=Denys;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:denys@example.com\r\n\
ATTENDEE;CN=Rui Carvalho;PARTSTAT=ACCEPTED:mailto:rui@example.pt\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    ));
    m.set_content(Arc::new(Content { body: body.into(), rich: None, invite, ..Content::default() }));
    s.add_message(m)?;
    let mut m = Message::new(MessageId(0), sent);
    m.from = Some(addr("Denys <denys@example.com>")?);
    m.to = vec![addr("Marta Iglesias <marta@example.es>")?];
    m.set_subject("Re: Agenda de la reunión");
    m.date = Some(DateTime::new(today.add_days(-2)?, 15, 40, 0)?);
    m.set_content(text("Perfecto, nos vemos el lunes a las 10.\n\nDenys"));
    m.seen = true;
    s.add_message(m)?;

    let event = |summary: &str, location: &str, when: When| Event {
        id: EventId(0),
        calendar: 0,
        uid: format!("sample-{summary}@ibercorreo.local"),
        summary: summary.into(),
        location: location.into(),
        description: String::new(),
        when,
        tzid: None,
        rrule: None,
        exdates: Vec::new(),
        recurrence_id: None,
        reminders: vec![15],
        remote: None,
        attendees: Vec::new(),
        organizer: None,
        sequence: 0,
        tentative: false,
    };
    let at = |d: Date, h: u8, m: u8| DateTime::new(d, h, m, 0);
    s.add_event(event("Reunión de presupuesto", "Sala 1", When::timed(at(today, 10, 0)?, at(today, 11, 0)?, false)?))?;
    // Overlaps the budget meeting, so the day and week views show two side by side.
    s.add_event(event("Chamada com a Lusodata", "Teams", When::timed(at(today, 10, 30)?, at(today, 11, 30)?, false)?))?;
    s.add_event(event("Almoço com Rui", "Café Azul", When::timed(at(today, 13, 0)?, at(today, 14, 0)?, false)?))?;
    let d2 = today.add_days(2)?;
    s.add_event(event("Formação Tinta Texto", "Sala 2", When::timed(at(d2, 10, 0)?, at(d2, 13, 0)?, false)?))?;
    let d5 = today.add_days(5)?;
    let mut holiday = event("Відпустка", "", When::all_day(d5, d5.add_days(3)?)?);
    holiday.reminders.clear();
    s.add_event(holiday)?;
    // A repeating event: every weekday morning, starting a week ago.
    let first = today.add_days(-7)?;
    let mut standup = event("Stand-up", "Online", When::timed(at(first, 9, 15)?, at(first, 9, 30)?, false)?);
    standup.rrule = Some("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into());
    standup.reminders.clear();
    s.add_event(standup)?;

    for (name, email, org) in [
        ("Marta Iglesias", "marta@example.es", "Iglesias Consultores"),
        ("Rui Carvalho", "rui@example.pt", "Formação RC"),
        ("Олена Коваль", "olena@example.com.ua", "Коваль і партнери"),
    ] {
        let mut c = Contact::new(name);
        c.uid = format!("sample-{email}");
        c.emails = vec![Address::new(Some(name), email)?];
        c.organization = Some(org.into());
        // Tinta: birthdays to show in the calendar: one today, one in three days, one unknown year.
        c.birthday = match email {
            "olena@example.com.ua" => Date::new(today.year() - 34, today.month(), today.day()).ok(),
            "marta@example.es" => today.add_days(3).ok().and_then(|d| Date::new(1604, d.month(), d.day()).ok()),
            _ => None,
        };
        s.add_contact(c);
    }
    // A second account, to show how several sit side by side in the folder pane.
    let home = s.add_account(Account {
        id: AccountId(0),
        name: "Personal".into(),
        address: addr("Denys <denys.home@example.org>")?,
        kind: AccountKind::Local,
        caldav: String::new(),
        signature: String::new(),
        goa: String::new(),
        dav_goa: String::new(),
    })?;
    let mut m = Message::new(MessageId(0), s.folder_by_role(home, FolderRole::Inbox)?);
    m.from = Some(addr("Olena <olena@example.org>")?);
    m.to = vec![addr("Denys <denys.home@example.org>")?];
    m.set_subject("Fotos del fin de semana");
    m.date = Some(DateTime::new(today.add_days(-1)?, 20, 5, 0)?);
    m.set_content(text("¡Hola! Te paso las fotos de Valencia el domingo. Un abrazo, Olena"));
    s.add_message(m)?;
    // Favorites, as Outlook starts them: the Inbox and Sent of the first account.
    s.set_favorite(inbox, true)?;
    s.set_favorite(sent, true)?;
    Ok(s)
}

/// A one-page PDF of our own: the October report attached to a sample message.
pub fn sample_pdf() -> Vec<u8> {
    let text = "BT /F1 18 Tf 72 760 Td (Zvit za zhovten 2026) Tj 0 -28 Td /F1 12 Tf (Tinta Correo sample attachment.) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
    pdf.into_bytes()
}

/// Plain content saying `body`.
fn text(body: &str) -> Arc<Content> {
    Arc::new(Content { body: body.into(), ..Content::default() })
}
