use std::io::{Read, Write};

use ibercorreo_core::{Message, RemoteFolder};

use super::*;

const A: AccountId = AccountId(0);

struct Script {
    replies: std::io::Cursor<Vec<u8>>,
    sent: Vec<u8>,
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.replies.read(buf)
    }
}

impl Write for Script {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.sent.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn client(replies: &str) -> Client<Script> {
    let script = Script { replies: std::io::Cursor::new(replies.replace('\n', "\r\n").into_bytes()), sent: Vec::new() };
    Client::new(script, true).unwrap()
}

fn sent(c: Client<Script>) -> String {
    String::from_utf8(c.into_stream().sent).unwrap().replace("\r\n", "\n")
}

fn mailbox(raw: &str, attrs: &[&str]) -> Mailbox {
    Mailbox { raw: raw.into(), name: raw.into(), delimiter: Some('/'), attributes: attrs.iter().map(|s| s.to_string()).collect() }
}

fn raw(subject: &str) -> Vec<u8> {
    format!("From: Ana <ana@example.org>\r\nSubject: {subject}\r\nDate: Thu, 22 Oct 2026 09:00:00 +0000\r\n\r\nbody of {subject}\r\n").into_bytes()
}

fn first_sync() -> Batch {
    Batch {
        mailboxes: vec![mailbox("INBOX", &[]), mailbox("Sent Items", &["\\Sent"]), mailbox("Work/2026", &[]), mailbox("Work", &["\\Noselect"])],
        folders: vec![
            FolderSync {
                path: "INBOX".into(),
                uid_validity: 7,
                new: vec![
                    NewMessage { uid: 1, flags: vec!["\\Seen".into()], raw: raw("one"), id: None, arrived: true, partial: false },
                    NewMessage { uid: 2, flags: vec![], raw: raw("two"), id: None, arrived: true, partial: false },
                ],
                remaining: 3,
                ..FolderSync::default()
            },
            FolderSync {
                path: "Sent Items".into(),
                uid_validity: 9,
                new: vec![NewMessage { uid: 5, flags: vec!["\\Seen".into()], raw: raw("sent"), id: None, arrived: true, partial: false }],
                ..FolderSync::default()
            },
            FolderSync { path: "Work/2026".into(), uid_validity: 1, ..FolderSync::default() },
        ],
        ..Batch::default()
    }
}

fn by_subject(store: &Store, subject: &str) -> Message {
    store.all_messages().find(|m| m.subject == subject).cloned().unwrap()
}

#[test]
fn first_sync_links_standard_folders_and_adds_mail() {
    let mut store = Store::new();
    let folders_before = store.folders().len();
    let report = apply(&mut store, A, first_sync());
    assert_eq!((report.added, report.folders_added, report.remaining), (3, 1, 3), "{report:?}");
    assert_eq!(store.folders().len(), folders_before + 1, "INBOX and Sent Items reuse Inbox and Sent; Work is not selectable");
    let inbox = store.folder_by_role(A, FolderRole::Inbox).unwrap();
    assert_eq!(store.folder(inbox).unwrap().remote, Some(RemoteFolder { path: "INBOX".into(), uid_validity: 7 }));
    assert_eq!(store.folder_by_path(A, "Work/2026").map(|f| store.folder(f).unwrap().name.clone()).as_deref(), Some("Work/2026"));
    let one = by_subject(&store, "one");
    assert!(one.seen && one.folder == inbox);
    assert_eq!(one.remote, Some(RemoteRef { folder: inbox, uid: 1, seen: true, flagged: false, id: None }));
    // Applying the same batch again changes nothing.
    let again = apply(&mut store, A, first_sync());
    assert_eq!((again.added, again.folders_added), (0, 0));
}

#[test]
fn local_changes_become_pushes_and_known_uids() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let inbox = store.folder_by_role(A, FolderRole::Inbox).unwrap();
    let sent_folder = store.folder_by_role(A, FolderRole::Sent).unwrap();
    let archive = store.folder_by_role(A, FolderRole::Archive).unwrap();
    let two = by_subject(&store, "two").id;
    store.message_mut(two).unwrap().seen = true;
    store.message_mut(two).unwrap().flagged = true;
    let one = by_subject(&store, "one").id;
    store.move_message(one, archive).unwrap(); // Archive has no server mailbox: nothing to send
    let sent_msg = by_subject(&store, "sent").id;
    store.remove_message(sent_msg).unwrap();

    let s = state(&store, A);
    assert_eq!(
        s.pushes,
        [Push::Flags { path: "INBOX".into(), uid: 2, seen: true, flagged: true }, Push::Expunge { path: "Sent Items".into(), uid: 5 },]
    );
    let inbox_known = s.known.iter().find(|k| k.path == "INBOX").unwrap();
    assert_eq!(inbox_known.uids.iter().copied().collect::<Vec<_>>(), [1, 2], "a moved message is still held in its server mailbox");
    let sent_known = s.known.iter().find(|k| k.path == "Sent Items").unwrap();
    assert!(sent_known.uids.contains(&5), "a deleted message stays known until the server deletes it, so it is not downloaded again");

    // Moving to a synced folder is a push.
    store.move_message(one, sent_folder).unwrap();
    assert!(state(&store, A).pushes.contains(&Push::Move { path: "INBOX".into(), uid: 1, to: "Sent Items".into() }));
    let _ = inbox;
}

#[test]
fn second_sync_updates_flags_removes_vanished_and_keeps_unsent_changes() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let one = by_subject(&store, "one").id;
    let two = by_subject(&store, "two").id;
    // Read here but not yet sent: the server's older "unread" must not undo it.
    store.message_mut(two).unwrap().seen = true;
    let batch = Batch {
        mailboxes: first_sync().mailboxes,
        folders: vec![FolderSync {
            path: "INBOX".into(),
            uid_validity: 7,
            flags: vec![(2, vec!["\\Flagged".into()])],
            vanished: vec![1],
            ..FolderSync::default()
        }],
        ..Batch::default()
    };
    let report = apply(&mut store, A, batch);
    assert_eq!((report.removed, report.updated), (1, 1));
    assert!(store.message(one).is_err());
    let m = store.message(two).unwrap();
    assert!(m.seen && m.flagged, "the local read survives, the server's flag arrives");
    assert_eq!(m.remote.as_ref().map(|r| (r.seen, r.flagged)), Some((false, true)));
}

#[test]
fn uidvalidity_change_voids_held_messages() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let inbox = store.folder_by_role(A, FolderRole::Inbox).unwrap();
    let mut local = Message::new(MessageId(0), inbox);
    local.set_subject("local only");
    store.add_message(local).unwrap();
    let batch = Batch {
        mailboxes: first_sync().mailboxes,
        folders: vec![FolderSync {
            path: "INBOX".into(),
            uid_validity: 8,
            reset: true,
            new: vec![NewMessage { uid: 1, flags: vec![], raw: raw("renumbered"), id: None, arrived: true, partial: false }],
            ..FolderSync::default()
        }],
        ..Batch::default()
    };
    let report = apply(&mut store, A, batch);
    assert_eq!((report.removed, report.added), (2, 1));
    let subjects: Vec<_> = store.messages_in(inbox).iter().map(|m| m.subject.clone()).collect();
    assert_eq!(subjects.len(), 2);
    assert!(subjects.contains(&"local only".to_string()) && subjects.contains(&"renumbered".to_string()));
    assert_eq!(store.folder(inbox).unwrap().remote.as_ref().map(|r| r.uid_validity), Some(8));
}

#[test]
fn successful_pushes_are_recorded() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let two = by_subject(&store, "two").id;
    store.message_mut(two).unwrap().seen = true;
    let sent_msg = by_subject(&store, "sent").id;
    store.remove_message(sent_msg).unwrap();
    let pushes = state(&store, A).pushes;
    let batch = Batch { pushed: pushes.into_iter().map(|p| (p, Ok(()))).collect(), ..Batch::default() };
    let report = apply(&mut store, A, batch);
    assert_eq!(report.pushed, 2);
    assert!(state(&store, A).pushes.is_empty());
    assert!(store.tombstones().is_empty());
}

#[test]
fn run_pushes_then_fetches() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let two = by_subject(&store, "two").id;
    store.message_mut(two).unwrap().flagged = true;
    let s = state(&store, A);
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1 UIDPLUS] hi
a1 OK [READ-WRITE] selected
a2 OK stored
a3 OK stored
* LIST () \"/\" INBOX
* LIST (\\Noselect) \"/\" Work
a4 OK listed
* 4 EXISTS
* OK [UIDVALIDITY 7] ok
a5 OK [READ-ONLY] examined
* SEARCH 2 3 4 10
a6 OK searched
* 1 FETCH (UID 2 FLAGS (\\Flagged))
a7 OK fetched
* 2 FETCH (UID 4 FLAGS () BODY[] {4}
four)
* 3 FETCH (UID 10 FLAGS (\\Seen) BODY[] {3}
ten)
a8 OK fetched
",
    );
    let limits = Limits { new_per_folder: 2, ..Limits::default() };
    let mut steps = Vec::new();
    let batch = run_with(&mut c, &s, &limits, &mut |p| steps.push((p.folder.clone(), p.index, p.folders, p.fetched, p.to_fetch))).unwrap();
    assert!(batch.listed_all, "every mailbox fits the limit");
    let inbox = || "INBOX".to_string();
    // The Noselect folder is not counted; the Inbox starts, then its two new messages come.
    assert_eq!(steps, [(inbox(), 0, 1, 0, 0), (inbox(), 0, 1, 0, 2), (inbox(), 0, 1, 2, 2)]);
    let done = Progress { folder: inbox(), index: 0, folders: 1, fetched: 2, to_fetch: 2 };
    assert!((done.fraction() - 1.0).abs() < f32::EPSILON);
    let half = Progress { index: 1, folders: 4, fetched: 50, to_fetch: 100, ..done.clone() };
    assert!((half.fraction() - 0.375).abs() < 1e-6);
    assert!((Progress::default().fraction() - 1.0).abs() < f32::EPSILON, "nothing to do is done");
    assert_eq!(batch.pushed.len(), 1);
    assert!(batch.errors.is_empty(), "{:?}", batch.errors);
    let inbox = batch.folders.first().unwrap();
    assert_eq!(inbox.vanished, [1]);
    assert_eq!(inbox.remaining, 1, "UID 3 waits for the next sync; the newest come first");
    assert_eq!(inbox.new.iter().map(|n| n.uid).collect::<Vec<_>>(), [4, 10]);
    assert!(inbox.new.iter().all(|n| n.arrived && n.id.is_none()), "both newer than UID 2, the newest held");
    assert_eq!(
        sent(c),
        "a1 SELECT INBOX
a2 UID STORE 2 +FLAGS.SILENT (\\Flagged)
a3 UID STORE 2 -FLAGS.SILENT (\\Seen)
a4 LIST \"\" \"*\"
a5 EXAMINE INBOX
a6 UID SEARCH UID 1:*
a7 UID FETCH 2 (UID FLAGS RFC822.SIZE INTERNALDATE)
a8 UID FETCH 4,10 (UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[])
"
    );
}

#[test]
fn one_failing_mailbox_does_not_stop_the_others() {
    let s = State::default();
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* LIST () \"/\" Broken
* LIST () \"/\" INBOX
a1 OK listed
a2 NO no such mailbox
* 0 EXISTS
* OK [UIDVALIDITY 3] ok
a3 OK examined
",
    );
    let batch = run(&mut c, &s, &Limits::default()).unwrap();
    assert_eq!(batch.errors.len(), 1);
    assert_eq!(batch.folders.len(), 1);
    // A connection lost mid-sync is an error for the whole sync.
    let mut c = client("* OK [CAPABILITY IMAP4rev1] hi\n* LIST () \"/\" INBOX\na1 OK listed\n");
    assert_eq!(run(&mut c, &s, &Limits::default()), Err(Error::Closed));
}

#[test]
fn a_first_sync_brings_the_inbox_alone_and_says_folders_are_left() {
    // Gmail lists the Inbox after its other mailboxes; the first sync (#91) takes the Inbox only.
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* LIST () \"/\" Work
* LIST (\\Noselect) \"/\" [Gmail]
* LIST (\\All) \"/\" \"[Gmail]/All Mail\"
* LIST () \"/\" INBOX
a1 OK listed
* 1 EXISTS
* OK [UIDVALIDITY 9] ok
a2 OK examined
* SEARCH 5
a3 OK searched
* 1 FETCH (UID 5 FLAGS () BODY[] {4}
five)
a4 OK fetched
",
    );
    let limits = Limits { inbox_only: true, ..Limits::default() };
    let batch = run(&mut c, &State::default(), &limits).unwrap();
    assert_eq!(batch.folders.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["INBOX"]);
    assert_eq!(batch.folders_left, 2, "Work and All Mail; the Noselect parent is no folder");
    assert!(!batch.listed_all, "the list was cut: nothing may be unlinked for missing from it");
    assert!(sent(c).contains("a2 EXAMINE INBOX\n"), "the Inbox is the only mailbox opened");
    let mut store = Store::new();
    let report = apply(&mut store, A, batch);
    assert_eq!((report.added, report.folders_left), (1, 2), "{report:?}");
    let inbox = store.folders_of(A).iter().find(|f| f.role == FolderRole::Inbox).map(|f| f.id).unwrap();
    assert_eq!(store.messages_in(inbox).len(), 1, "the Inbox shows its mail after the first round");

    // Without the limit the Inbox still comes first.
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* LIST () \"/\" Work
* LIST () \"/\" INBOX
a1 OK listed
* 0 EXISTS
* OK [UIDVALIDITY 9] ok
a2 OK examined
* 0 EXISTS
* OK [UIDVALIDITY 3] ok
a3 OK examined
",
    );
    let batch = run(&mut c, &State::default(), &Limits::default()).unwrap();
    assert_eq!(batch.folders.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["INBOX", "Work"]);
    assert_eq!(batch.folders_left, 0);
}

mod sending {
    use super::super::outbox::{Outcome, Outgoing, Sent, send};
    use super::*;

    fn smtp(replies: &str) -> ibercorreo_smtp::Client<Script> {
        let s = Script { replies: std::io::Cursor::new(replies.replace('\n', "\r\n").into_bytes()), sent: Vec::new() };
        ibercorreo_smtp::Client::new(s, true, "h").unwrap()
    }

    fn mail(id: u64, to: &str) -> Outgoing {
        Outgoing { id: MessageId(id), from: "me@example.org".into(), to: vec![to.into()], raw: b"Subject: x\r\n\r\nhi\r\n".to_vec() }
    }

    #[test]
    fn outcomes_by_reply() {
        let mut c = smtp(
            "220 hi
250 hello
250 ok
250 ok
354 go
250 queued
250 ok
550 no such user
250 reset
451 busy
",
        );
        let results = send(&mut c, &[mail(1, "a@b.c"), mail(2, "nobody@b.c"), mail(3, "c@d.e"), mail(4, "f@g.h")]);
        let outcomes: Vec<_> = results.iter().map(|r: &Sent| r.outcome.clone()).collect();
        assert!(matches!(outcomes.first(), Some(Outcome::Sent { saved: false })));
        assert!(matches!(outcomes.get(1), Some(Outcome::Failed(e)) if e.contains("550")));
        assert!(matches!(outcomes.get(2), Some(Outcome::Later(e)) if e.contains("451")));
        // The script ends: the connection is lost, and what is left waits for the next try.
        assert!(matches!(outcomes.get(3), Some(Outcome::Later(_))));
        assert_eq!(results.len(), 4);
    }

    #[test]
    fn saved_copies_go_to_sent() {
        let mut results =
            vec![Sent { id: MessageId(1), outcome: Outcome::Sent { saved: false } }, Sent { id: MessageId(2), outcome: Outcome::Later("x".into()) }];
        let mut c = client("* OK [CAPABILITY IMAP4rev1 LITERAL+] hi\na1 OK appended\n");
        super::super::outbox::save_sent(&mut c, "Sent", &[mail(1, "a@b.c"), mail(2, "c@d.e")], &mut results);
        assert!(matches!(results.first().map(|r| &r.outcome), Some(Outcome::Sent { saved: true })));
        assert_eq!(sent(c), "a1 APPEND Sent (\\Seen) {18+}\nSubject: x\n\nhi\n\n");
    }

    #[test]
    fn a_server_that_files_sent_mail_itself_gets_no_copy() {
        let mut results =
            vec![Sent { id: MessageId(1), outcome: Outcome::Sent { saved: false } }, Sent { id: MessageId(2), outcome: Outcome::Later("x".into()) }];
        super::super::outbox::server_saved(&mut results);
        assert!(matches!(results.first().map(|r| &r.outcome), Some(Outcome::Sent { saved: true })), "its copy comes with the next sync");
        assert!(matches!(results.get(1).map(|r| &r.outcome), Some(Outcome::Later(_))), "unsent mail stays queued");
        let gmail = ibercorreo_core::mail::OAuthProvider::for_host("smtp.gmail.com");
        assert!(gmail.is_some_and(|p| p.saves_sent));
        // Outlook.com and Exchange Online too: an APPEND made a second copy in Sent.
        for host in ["smtp.office365.com", "smtp-mail.outlook.com"] {
            assert!(ibercorreo_core::mail::OAuthProvider::for_host(host).is_some_and(|p| p.saves_sent), "{host}");
        }
        assert!(ibercorreo_core::mail::OAuthProvider::for_host("smtp.example.org").is_none(), "others get a copy saved");
    }
}

#[test]
fn two_accounts_sync_into_their_own_folders() {
    let mut store = Store::new();
    let account = |email: &str| ibercorreo_core::Account {
        id: AccountId(0),
        name: email.into(),
        address: ibercorreo_core::Address::parse(email).unwrap(),
        kind: ibercorreo_core::mail::AccountKind::Local,
        caldav: String::new(),
        signature: String::new(),
        goa: String::new(),
        dav_goa: String::new(),
    };
    let a = store.add_account(account("ana@example.org")).unwrap();
    let b = store.add_account(account("bo@example.net")).unwrap();
    apply(&mut store, a, first_sync());
    let report = apply(&mut store, b, first_sync());
    assert_eq!((report.added, report.folders_added), (3, 1), "the same mailboxes on the second server are new: {report:?}");
    let (ia, ib) = (store.folder_by_role(a, FolderRole::Inbox).unwrap(), store.folder_by_role(b, FolderRole::Inbox).unwrap());
    assert_eq!(store.messages_in(ia).len(), 2);
    assert_eq!(store.messages_in(ib).len(), 2);
    assert!(store.folder_by_path(a, "Work/2026") != store.folder_by_path(b, "Work/2026"));
    // A change in one account is pushed only to its own server.
    let mine = store.messages_in(ib).first().map(|m| m.id).unwrap();
    store.message_mut(mine).unwrap().flagged = true;
    assert!(state(&store, a).pushes.is_empty());
    assert_eq!(state(&store, b).pushes.len(), 1);
    assert!(state(&store, b).known.iter().all(|k| store.folder_by_path(b, &k.path).is_some()));
    // A reset of one account's Inbox leaves the other's mail alone.
    let batch = Batch {
        mailboxes: first_sync().mailboxes,
        folders: vec![FolderSync { path: "INBOX".into(), uid_validity: 8, reset: true, ..FolderSync::default() }],
        ..Batch::default()
    };
    apply(&mut store, a, batch);
    assert!(store.messages_in(ia).is_empty());
    assert_eq!(store.messages_in(ib).len(), 2);
}

#[test]
fn only_mail_newer_than_an_inbox_already_synced_counts_as_arrived() {
    let mut store = Store::new();
    let first = apply(&mut store, A, first_sync());
    assert!(first.arrived.is_empty(), "the first download is not new mail");
    let next = |uids: &[u32]| Batch {
        mailboxes: vec![mailbox("INBOX", &[]), mailbox("Sent Items", &["\\Sent"])],
        folders: vec![
            FolderSync {
                path: "INBOX".into(),
                uid_validity: 7,
                new: uids
                    .iter()
                    .map(|&uid| NewMessage { uid, flags: vec![], raw: raw(&format!("uid {uid}")), id: None, arrived: uid > 2, partial: false })
                    .collect(),
                ..FolderSync::default()
            },
            FolderSync {
                path: "Sent Items".into(),
                uid_validity: 9,
                new: vec![NewMessage { uid: 6, flags: vec![], raw: raw("sent 6"), id: None, arrived: true, partial: false }],
                ..FolderSync::default()
            },
        ],
        ..Batch::default()
    };
    // UID 3 is new mail; UID 0 is older mail still being fetched; Sent is not an Inbox.
    let report = apply(&mut store, A, next(&[3, 0]));
    assert_eq!(report.added, 3);
    let subjects: Vec<String> = report.arrived.iter().map(|id| store.message(*id).unwrap().subject.clone()).collect();
    assert_eq!(subjects, ["uid 3"]);
}

/// What a Gmail server lists, as wrongly applied to an Outlook.com account: its standard folders
/// end up linked to `[Gmail]/…` paths.
fn gmail_sync() -> Batch {
    Batch {
        mailboxes: vec![
            mailbox("INBOX", &[]),
            mailbox("[Gmail]", &["\\Noselect"]),
            mailbox("[Gmail]/Enviados", &["\\Sent"]),
            mailbox("[Gmail]/Borradores", &["\\Drafts"]),
            mailbox("[Gmail]/Papelera", &["\\Trash"]),
        ],
        folders: vec![
            FolderSync { path: "INBOX".into(), uid_validity: 1, ..FolderSync::default() },
            FolderSync {
                path: "[Gmail]/Enviados".into(),
                uid_validity: 2,
                new: vec![NewMessage { uid: 4, flags: vec!["\\Seen".into()], raw: raw("from gmail"), id: None, arrived: true, partial: false }],
                ..FolderSync::default()
            },
            FolderSync { path: "[Gmail]/Borradores".into(), uid_validity: 3, ..FolderSync::default() },
            FolderSync { path: "[Gmail]/Papelera".into(), uid_validity: 4, ..FolderSync::default() },
        ],
        ..Batch::default()
    }
}

/// What Outlook.com lists: its Sent folder without a special-use attribute, found by its name.
fn outlook_sync(listed_all: bool) -> Batch {
    Batch {
        mailboxes: vec![mailbox("INBOX", &[]), mailbox("Надіслані", &[]), mailbox("Deleted", &["\\Trash"]), mailbox("Archive", &[])],
        folders: vec![
            FolderSync { path: "INBOX".into(), uid_validity: 11, ..FolderSync::default() },
            FolderSync {
                path: "Надіслані".into(),
                uid_validity: 12,
                new: vec![NewMessage { uid: 1, flags: vec!["\\Seen".into()], raw: raw("from outlook"), id: None, arrived: true, partial: false }],
                ..FolderSync::default()
            },
            FolderSync { path: "Deleted".into(), uid_validity: 13, ..FolderSync::default() },
            FolderSync { path: "Archive".into(), uid_validity: 14, ..FolderSync::default() },
        ],
        listed_all,
        ..Batch::default()
    }
}

fn linked(store: &Store, role: FolderRole) -> Option<String> {
    let id = store.folder_by_role(A, role).ok()?;
    store.folder(id).ok()?.remote.as_ref().map(|r| r.path.clone())
}

#[test]
fn standard_folders_linked_to_mailboxes_the_server_lacks_are_relinked() {
    let mut store = Store::new();
    apply(&mut store, A, gmail_sync());
    // The store as found on a real PC: the Outlook.com mailboxes came in as ordinary folders,
    // because the roles were taken by the Gmail paths.
    apply(&mut store, A, outlook_sync(false));
    assert_eq!(linked(&store, FolderRole::Sent).as_deref(), Some("[Gmail]/Enviados"), "a partial list unlinks nothing");
    let sent = store.folder_by_role(A, FolderRole::Sent).unwrap();
    let outlook_sent = store.folder_by_path(A, "Надіслані").unwrap();
    assert_eq!(store.folder(outlook_sent).unwrap().role, FolderRole::Other);
    // Mail written here and never saved on a server (an APPEND to `[Gmail]/Enviados` fails on
    // Outlook.com), a favorite, a rule, and a deletion waiting for the Gmail path.
    let local = ibercorreo_mime::parse(&raw("written here"), MessageId(0), sent).unwrap();
    let local = store.add_message(local).unwrap();
    store.set_favorite(sent, true).unwrap();
    let rule = store
        .add_rule(ibercorreo_store::rules::Rule::new("file", "from:ana", vec![ibercorreo_store::rules::RuleAction::Move { folder: sent }]))
        .unwrap();
    let gmail_copy = by_subject(&store, "from gmail").id;
    store.remove_message(gmail_copy).unwrap();
    assert_eq!(state(&store, A).pushes.len(), 1);
    let before = store.messages_in(sent).len() + store.messages_in(outlook_sent).len();

    let report = apply(&mut store, A, outlook_sync(true));

    assert_eq!(report.folders_unlinked, 3, "Sent, Drafts and Trash: {report:?}");
    assert_eq!(linked(&store, FolderRole::Sent).as_deref(), Some("Надіслані"), "the Outlook.com Sent folder takes the role");
    assert_eq!(linked(&store, FolderRole::Trash).as_deref(), Some("Deleted"));
    assert_eq!(linked(&store, FolderRole::Drafts), None, "Outlook.com lists no Drafts here: the folder stays, kept on this computer");
    let sent = store.folder_by_role(A, FolderRole::Sent).unwrap();
    assert_eq!(sent, outlook_sent);
    assert_eq!(store.message(local).unwrap().folder, sent, "mail written here moves to the right Sent folder");
    assert_eq!(store.messages_in(sent).len(), before, "nothing is lost");
    assert_eq!(store.favorites(), [sent]);
    assert_eq!(store.rules().iter().find(|r| r.id == rule).unwrap().actions, vec![ibercorreo_store::rules::RuleAction::Move { folder: sent }]);
    assert!(state(&store, A).pushes.is_empty(), "nothing is sent to a mailbox the server does not have");
    assert!(store.tombstones().is_empty());
    assert!(store.folders_of(A).iter().all(|f| f.remote.as_ref().is_none_or(|r| !r.path.starts_with("[Gmail]"))));
    assert_eq!(store.folders_of(A).iter().filter(|f| f.role == FolderRole::Sent).count(), 1);
    // Applying it again changes nothing.
    let again = apply(&mut store, A, outlook_sync(true));
    assert_eq!((again.folders_unlinked, again.folders_added), (0, 0));
}

#[test]
fn mail_synced_from_a_vanished_mailbox_is_kept_in_a_folder_of_its_own() {
    let mut store = Store::new();
    apply(&mut store, A, gmail_sync());
    let report = apply(&mut store, A, outlook_sync(true));
    assert_eq!(report.folders_unlinked, 3);
    // Not mirrored yet: the standard Sent folder itself links to the Outlook.com one.
    assert_eq!(linked(&store, FolderRole::Sent).as_deref(), Some("Надіслані"));
    let gmail = by_subject(&store, "from gmail");
    assert_eq!(gmail.remote, None, "kept as mail on this computer");
    let kept = store.folder(gmail.folder).unwrap();
    assert_eq!((kept.name.as_str(), kept.role, kept.remote.is_none()), ("[Gmail]/Enviados", FolderRole::Other, true));
    assert!(store.can_delete_folder(kept.id), "the person can delete it");
    assert_eq!(by_subject(&store, "from outlook").folder, store.folder_by_role(A, FolderRole::Sent).unwrap());
}

#[test]
fn an_ordinary_folder_gone_from_the_server_stays_with_its_mail() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let work = store.folder_by_path(A, "Work/2026").unwrap();
    let mut batch = first_sync();
    batch.mailboxes.retain(|m| m.raw != "Work/2026");
    batch.folders.retain(|f| f.path != "Work/2026");
    batch.listed_all = true;
    let report = apply(&mut store, A, batch.clone());
    assert_eq!(report.folders_unlinked, 1);
    assert!(store.folder(work).unwrap().remote.is_none() && store.can_delete_folder(work));
    // Cut at the limit, the list says nothing about what is missing.
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    batch.listed_all = false;
    assert_eq!(apply(&mut store, A, batch).folders_unlinked, 0);
    assert!(store.folder_by_path(A, "Work/2026").is_some());
}

#[test]
fn sent_copies_go_only_to_a_mailbox_the_server_lists() {
    use super::outbox::sent_mailbox;
    let gmail = gmail_sync().mailboxes;
    let outlook = outlook_sync(true).mailboxes;
    assert_eq!(sent_mailbox(&gmail, Some("[Gmail]/Enviados")).as_deref(), Some("[Gmail]/Enviados"));
    assert_eq!(sent_mailbox(&outlook, Some("[Gmail]/Enviados")).as_deref(), Some("Надіслані"), "found by name when unmarked");
    assert_eq!(sent_mailbox(&gmail, None).as_deref(), Some("[Gmail]/Enviados"));
    let marked = [mailbox("Sent", &[]), mailbox("Elementos enviados", &["\\Sent"])];
    assert_eq!(sent_mailbox(&marked, Some("Gone")).as_deref(), Some("Elementos enviados"), "the special-use mark wins over a name");
    assert_eq!(sent_mailbox(&[mailbox("INBOX", &[])], Some("[Gmail]/Enviados")), None);
    assert_eq!(sent_mailbox(&[mailbox("Sent", &["\\Noselect"])], Some("Sent")), None);
}

/// Tinta: mail older than the window comes as its header; the text of a held header-only
/// message is fetched when asked for, and fills the message in, keeping what was set here.
#[test]
fn old_mail_comes_as_its_header_and_its_text_on_request() {
    let s = State {
        known: vec![Known { path: "INBOX".into(), uid_validity: 3, uids: [2].into(), ids: BTreeMap::new() }],
        pushes: Vec::new(),
        bodies: vec![("INBOX".into(), 2), ("Elsewhere".into(), 2)],
        ..State::default()
    };
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* LIST () \"/\" INBOX
a1 OK listed
* 3 EXISTS
* OK [UIDVALIDITY 3] ok
a2 OK examined
* SEARCH 2 5 9
a3 OK searched
* 1 FETCH (UID 2 FLAGS ())
a4 OK fetched
* SEARCH 9
a5 OK searched
* 3 FETCH (UID 9 FLAGS () BODY[] {4}
nine)
a6 OK fetched
* 2 FETCH (UID 5 FLAGS (\\Seen) BODY[HEADER] {4}
five)
a7 OK fetched
* 1 FETCH (UID 2 FLAGS () BODY[] {3}
two)
a8 OK fetched
",
    );
    let limits = Limits { full_since: Some(ibercorreo_core::Date::new(2026, 8, 15).unwrap()), ..Limits::default() };
    let batch = run(&mut c, &s, &limits).unwrap();
    let inbox = batch.folders.first().unwrap();
    let new: Vec<_> = inbox.new.iter().map(|n| (n.uid, n.partial, n.raw.clone())).collect();
    assert_eq!(new, [(9, false, b"nine".to_vec()), (5, true, b"five".to_vec())]);
    assert_eq!(inbox.bodies, [(2, b"two".to_vec())], "only this mailbox's");
    let asked = sent(c);
    assert!(asked.contains("a5 UID SEARCH SINCE 15-Aug-2026\n"), "{asked}");
    assert!(asked.contains("a7 UID FETCH 5 (UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[HEADER])\n"), "{asked}");
    assert!(asked.contains("a8 UID FETCH 2 (UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[])\n"), "{asked}");

    // Applied: the header-only message is marked, then filled in by its text.
    let mut store = Store::new();
    let head = b"From: Ana <ana@example.org>\r\nSubject: Old news\r\nDate: Thu, 22 Jan 2026 09:00:00 +0000\r\n\r\n".to_vec();
    let first = Batch {
        mailboxes: vec![mailbox("INBOX", &[])],
        folders: vec![FolderSync {
            path: "INBOX".into(),
            uid_validity: 3,
            new: vec![NewMessage { uid: 2, flags: vec![], raw: head, id: None, arrived: false, partial: true }],
            ..FolderSync::default()
        }],
        ..Batch::default()
    };
    apply(&mut store, A, first);
    let held = by_subject(&store, "Old news");
    assert!(held.partial && held.preview(40).is_empty());
    store.message_mut(held.id).unwrap().categories = vec!["Kept".into()];
    let state = state(&store, A);
    assert!(state.bodies.is_empty(), "nothing is asked for by itself");
    let whole = [&raw("Old news")[..]].concat();
    let second = Batch {
        mailboxes: vec![mailbox("INBOX", &[])],
        folders: vec![FolderSync { path: "INBOX".into(), uid_validity: 3, bodies: vec![(2, whole)], ..FolderSync::default() }],
        ..Batch::default()
    };
    apply(&mut store, A, second);
    let filled = store.message(held.id).unwrap();
    assert!(!filled.partial);
    assert!(filled.preview(40).contains("body of Old news"));
    assert_eq!(filled.categories, ["Kept"], "what was set here stays");
    assert!(filled.remote.as_ref().is_some_and(|r| r.uid == 2));
}

/// Tinta: a message over the size limit comes as its header, however new; the others come whole.
#[test]
fn a_message_over_the_size_limit_comes_as_its_header() {
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* LIST () \"/\" INBOX
a1 OK listed
* 2 EXISTS
* OK [UIDVALIDITY 3] ok
a2 OK examined
* SEARCH 4 5
a3 OK searched
* 1 FETCH (UID 4 FLAGS () RFC822.SIZE 50)
* 2 FETCH (UID 5 FLAGS () RFC822.SIZE 5000)
a4 OK sizes
* 1 FETCH (UID 4 FLAGS () BODY[] {5}
small)
a5 OK fetched
* 1 FETCH (UID 5 FLAGS () BODY[HEADER] {3}
big)
a6 OK fetched
",
    );
    let limits = Limits { max_whole_bytes: Some(1000), ..Limits::default() };
    let batch = run(&mut c, &State::default(), &limits).unwrap();
    let new: Vec<_> = batch.folders.first().unwrap().new.iter().map(|n| (n.uid, n.partial)).collect();
    assert_eq!(new, [(4, false), (5, true)]);
    let asked = sent(c);
    assert!(asked.contains("UID FETCH 4:5 (UID FLAGS RFC822.SIZE INTERNALDATE)"), "{asked}");
    assert!(asked.contains("UID FETCH 5 (UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[HEADER])"), "{asked}");
}

#[test]
fn a_message_the_server_moved_keeps_its_download() {
    let mut store = Store::new();
    apply(&mut store, A, first_sync());
    let one = by_subject(&store, "one").id;
    let sent_folder = store.folder_by_role(A, FolderRole::Sent).unwrap();
    store.move_message(one, sent_folder).unwrap();
    let pushes = state(&store, A).pushes;
    assert_eq!(pushes.len(), 1);
    // The server filed it as UID 6 of Sent Items (validity 9), so INBOX's UID 1 is gone and Sent's UID 6 is there.
    let batch = Batch {
        mailboxes: first_sync().mailboxes,
        pushed: pushes.into_iter().map(|p| (p, Ok(()))).collect(),
        moved: vec![MovedTo { from_path: "INBOX".into(), from_uid: 1, to_path: "Sent Items".into(), to_validity: 9, to_uid: 6 }],
        folders: vec![
            FolderSync { path: "INBOX".into(), uid_validity: 7, vanished: vec![1], ..FolderSync::default() },
            FolderSync { path: "Sent Items".into(), uid_validity: 9, flags: vec![(6, vec!["\\Seen".into()])], ..FolderSync::default() },
        ],
        ..Batch::default()
    };
    apply(&mut store, A, batch);
    let m = by_subject(&store, "one");
    assert_eq!(m.id, one, "still the same message, not a second copy");
    assert_eq!(store.all_messages().filter(|m| m.subject == "one").count(), 1);
    assert_eq!(m.folder, sent_folder);
    let r = m.remote.unwrap();
    assert_eq!((r.folder, r.uid), (sent_folder, 6));
    assert!(state(&store, A).pushes.is_empty());
}

/// Two synced accounts, and a message of the first that is to be copied to the second's Inbox.
fn two_accounts_with_a_transfer() -> (Store, AccountId, AccountId, MessageId, FolderId) {
    let mut store = Store::new();
    let account = |email: &str| ibercorreo_core::Account {
        id: AccountId(0),
        name: email.into(),
        address: ibercorreo_core::Address::parse(email).unwrap(),
        kind: ibercorreo_core::mail::AccountKind::Local,
        caldav: String::new(),
        signature: String::new(),
        goa: String::new(),
        dav_goa: String::new(),
    };
    let a = store.add_account(account("ana@example.org")).unwrap();
    let b = store.add_account(account("bo@example.net")).unwrap();
    apply(&mut store, a, first_sync());
    apply(&mut store, b, first_sync());
    let one = store.messages_in(store.folder_by_role(a, FolderRole::Inbox).unwrap()).into_iter().find(|m| m.subject == "one").map(|m| m.id).unwrap();
    let to = store.folder_by_role(b, FolderRole::Inbox).unwrap();
    store.queue_transfer(one, to).unwrap();
    (store, a, b, one, to)
}

fn upload_of(id: MessageId) -> Upload {
    Upload { message: id, path: "INBOX".into(), seen: true, flagged: false, raw: raw("one") }
}

#[test]
fn the_original_stays_until_the_target_server_confirms_the_copy() {
    let (mut store, a, b, one, _) = two_accounts_with_a_transfer();
    let state = State { uploads: vec![upload_of(one)], ..State::default() };

    // The server refuses the copy: nothing is lost, and the request stays for the next try.
    let mut c = client("* OK [CAPABILITY IMAP4rev1 LITERAL+] hi\na1 NO [OVERQUOTA] mailbox is full\na2 OK listed\n");
    let batch = run_with(&mut c, &state, &Limits::default(), &mut |_| {}).unwrap();
    assert!(matches!(batch.uploaded.as_slice(), [(id, Err(_))] if *id == one), "{:?}", batch.uploaded);
    let report = apply(&mut store, b, batch);
    assert_eq!(report.transferred, 0);
    assert!(store.message(one).is_ok(), "the original is still there");
    assert_eq!(store.transfers().len(), 1);
    assert!(store.tombstones().is_empty(), "so nothing is deleted on its server either");
    assert!(report.errors.iter().any(|e| e.contains("mailbox is full")), "{:?}", report.errors);

    // The server confirms it: only now the original goes, and its own server is told to delete it.
    let mut c = client("* OK [CAPABILITY IMAP4rev1 LITERAL+] hi\na1 OK appended\na2 OK listed\n");
    let batch = run_with(&mut c, &state, &Limits::default(), &mut |_| {}).unwrap();
    assert!(sent(c).contains("APPEND INBOX (\\Seen)"), "the copy is sent with its flags");
    let report = apply(&mut store, b, batch);
    assert_eq!(report.transferred, 1);
    assert!(store.message(one).is_err());
    assert!(store.transfers().is_empty());
    assert_eq!(store.tombstones().len(), 1, "the first server deletes its copy at its next sync");
    assert!(state_of(&store, a).pushes.iter().any(|p| matches!(p, Push::Expunge { .. })));
}

fn state_of(store: &Store, account: AccountId) -> State {
    state(store, account)
}

#[test]
fn a_connection_lost_while_copying_keeps_the_original() {
    let (mut store, _, b, one, _) = two_accounts_with_a_transfer();
    let state = State { uploads: vec![upload_of(one)], ..State::default() };
    // The server hangs up before it answers the APPEND.
    let mut c = client("* OK [CAPABILITY IMAP4rev1 LITERAL+] hi\n");
    assert!(run_with(&mut c, &state, &Limits::default(), &mut |_| {}).is_err());
    assert!(store.message(one).is_ok());
    assert_eq!(store.transfers().len(), 1);
    let _ = apply(&mut store, b, Batch::default());
    assert!(store.message(one).is_ok(), "a sync that copied nothing removes nothing");
}

#[test]
fn a_copy_of_a_message_already_deleted_is_not_an_error() {
    let (mut store, _, b, one, _) = two_accounts_with_a_transfer();
    store.remove_message(one).unwrap();
    let batch = Batch { uploaded: vec![(one, Ok(()))], ..Batch::default() };
    let report = apply(&mut store, b, batch);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(store.transfers().is_empty());
}

#[test]
fn the_original_is_fetched_untouched_and_a_renumbered_mailbox_is_refused() {
    let state = State {
        sources: vec![
            Source { message: MessageId(1), path: "INBOX".into(), uid_validity: 7, uid: 2 },
            Source { message: MessageId(2), path: "INBOX".into(), uid_validity: 99, uid: 2 },
        ],
        ..State::default()
    };
    let mut c = client(
        "* OK [CAPABILITY IMAP4rev1] hi
* 3 EXISTS
* OK [UIDVALIDITY 7] ok
a1 OK [READ-ONLY] examined
* 1 FETCH (UID 2 FLAGS () BODY[] {4}
here)
a2 OK fetched
* 3 EXISTS
* OK [UIDVALIDITY 7] ok
a3 OK [READ-ONLY] examined
a4 OK listed
",
    );
    let batch = run_with(&mut c, &state, &Limits::default(), &mut |_| {}).unwrap();
    let text = sent(c);
    assert!(text.contains("BODY.PEEK[]"), "nothing is marked read on the source: {text}");
    assert!(matches!(batch.sources.first(), Some((MessageId(1), Ok(raw))) if !raw.is_empty()), "{:?}", batch.sources);
    assert!(matches!(batch.sources.get(1), Some((MessageId(2), Err(_)))), "a different UIDVALIDITY is not the same message");
}

mod first_sync_of_server_mail {
    use super::*;
    use crate::server_mail::{Listed, MailServer};

    /// A server (Microsoft Graph or Exchange) with three folders and one message in each,
    /// that counts which folders were listed.
    #[derive(Default)]
    struct Fake {
        listed: Vec<String>,
    }

    impl MailServer for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn folders(&mut self, _max: usize) -> ibercorreo_dav::Result<Vec<ibercorreo_imap::Mailbox>> {
            let b = |raw: &str, attrs: &[&str]| ibercorreo_imap::Mailbox {
                raw: raw.into(),
                name: raw.into(),
                delimiter: None,
                attributes: attrs.iter().map(|a| a.to_string()).collect(),
            };
            // The Inbox is listed last, as Gmail does.
            Ok(vec![b("work", &[]), b("sent-id", &["\\Sent"]), b("inbox-id", &["\\Inbox"])])
        }
        fn list(&mut self, folder: &str) -> ibercorreo_dav::Result<Vec<Listed>> {
            self.listed.push(folder.into());
            Ok(vec![Listed { id: format!("{folder}-1"), flags: Vec::new(), received: None }])
        }
        fn fetch(&mut self, _id: &str) -> ibercorreo_dav::Result<Vec<u8>> {
            Ok(b"From: a@example.org\r\nSubject: s\r\n\r\nhi\r\n".to_vec())
        }
        fn header(&mut self, id: &str) -> ibercorreo_dav::Result<Vec<u8>> {
            self.fetch(id)
        }
        fn set_flags(&mut self, _id: &str, _seen: bool, _flagged: bool) -> ibercorreo_dav::Result<()> {
            Ok(())
        }
        fn move_to(&mut self, _id: &str, _folder: &str) -> ibercorreo_dav::Result<()> {
            Ok(())
        }
        fn delete(&mut self, _id: &str) -> ibercorreo_dav::Result<()> {
            Ok(())
        }
        fn send(&mut self, _raw: &[u8]) -> ibercorreo_dav::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_first_sync_of_graph_or_exchange_mail_brings_the_inbox_alone_and_says_folders_are_left() {
        let mut server = Fake::default();
        let limits = Limits { inbox_only: true, ..Limits::default() };
        let batch = crate::server_mail::run_with(&mut server, &State::default(), &limits, &mut |_| {}).unwrap();
        assert_eq!(server.listed, ["inbox-id"], "only the Inbox is read, though the server lists it last");
        assert_eq!((batch.folders.len(), batch.folders_left, batch.listed_all), (1, 2, false));

        // Later syncs read every folder, the Inbox first.
        let mut server = Fake::default();
        let batch = crate::server_mail::run_with(&mut server, &State::default(), &Limits::default(), &mut |_| {}).unwrap();
        assert_eq!(server.listed.first().map(String::as_str), Some("inbox-id"));
        assert_eq!((server.listed.len(), batch.folders_left), (3, 0));
    }
}

#[test]
fn a_big_folders_flags_vanished_and_new_mail_are_matched_by_uid() {
    let n: u32 = 3_000;
    let mut store = Store::new();
    let inbox = store.folder_by_role(A, FolderRole::Inbox).unwrap();
    store.folder_mut(inbox).unwrap().remote = Some(RemoteFolder { path: "INBOX".into(), uid_validity: 9 });
    for uid in 1..=n {
        let mut m = store.parse_mail(format!("From: a@example.org\r\nSubject: s{uid}\r\n\r\nx").as_bytes(), inbox).unwrap();
        m.remote = Some(RemoteRef { folder: inbox, uid, seen: false, flagged: false, id: None });
        store.add_message(m).unwrap();
    }
    // The server says: every message is read, the first hundred are gone, and 5 (a UID held) and n + 1 (new) arrive.
    let flags: Vec<(u32, Vec<String>)> = (101..=n).map(|u| (u, vec!["\\Seen".to_string()])).collect();
    let new = |uid: u32| NewMessage {
        uid,
        flags: Vec::new(),
        raw: format!("From: b@example.org\r\nSubject: new {uid}\r\n\r\ny").into_bytes(),
        id: None,
        arrived: false,
        partial: false,
    };
    let batch = Batch {
        mailboxes: vec![mailbox("INBOX", &[])],
        folders: vec![FolderSync {
            path: "INBOX".into(),
            uid_validity: 9,
            reset: false,
            new: vec![new(5), new(n + 1)],
            flags,
            vanished: (1..=100).collect(),
            remaining: 0,
            bodies: Vec::new(),
        }],
        listed_all: true,
        ..Batch::default()
    };
    let report = apply(&mut store, A, batch);
    assert_eq!((report.added, report.removed, report.updated), (2, 100, usize::try_from(n - 100).unwrap()), "{report:?}");
    let held = store.remote_uids(inbox);
    assert_eq!(held.len(), usize::try_from(n - 100 + 2).unwrap());
    let five = held.get(&5).and_then(|id| store.message(*id).ok()).map(|m| m.subject.clone());
    assert_eq!(five.as_deref(), Some("new 5"), "UID 5 was gone and came again as new mail, not matched to the old one");
    assert!(held.contains_key(&(n + 1)) && held.contains_key(&101));
    assert!(
        store.messages_in(inbox).iter().filter(|m| m.remote.as_ref().is_some_and(|r| (101..=n).contains(&r.uid))).all(|m| m.seen),
        "every held message is read now"
    );
}
