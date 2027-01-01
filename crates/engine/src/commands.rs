//! The command registry. Each entry is everything a front end needs to show and run one action.

use std::sync::Arc;

use ibercorreo_core::calendar::When;
use ibercorreo_core::mail::{Account, AccountKind};
use ibercorreo_core::{
    AccountId, Address, Contact, Content, Date, DateTime, Error, Event, EventId, FolderId, FolderRole, Message, MessageId, Phone, Result, Security,
    Zone,
};
use serde_json::{Value, json};

use ibercorreo_store::FavoritePlace;
use ibercorreo_store::rules::{Rule, RuleAction};

use crate::{CalendarMode, Session, View};

mod categories;

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Ribbon tab and group, `Home/Delete`.
    pub group: &'static str,
    pub shortcut: Option<&'static str>,
    /// One line per parameter: `name: type — meaning`.
    pub params: &'static str,
    /// Whether the command can change the store (and so takes an undo step).
    pub edits: bool,
    pub run: fn(&mut Session, &Value) -> Result<Value>,
}

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    REGISTRY.iter().find(|c| c.id == id)
}

pub static REGISTRY: &[CommandSpec] = &[
    CommandSpec {
        id: "view.mail",
        label: "Mail",
        group: "View/Navigate",
        shortcut: Some("Ctrl+1"),
        params: "",
        edits: false,
        run: |s, _| set_view(s, View::Mail),
    },
    CommandSpec {
        id: "view.calendar",
        label: "Calendar",
        group: "View/Navigate",
        shortcut: Some("Ctrl+2"),
        params: "",
        edits: false,
        run: |s, _| set_view(s, View::Calendar),
    },
    CommandSpec {
        id: "view.contacts",
        label: "People",
        group: "View/Navigate",
        shortcut: Some("Ctrl+3"),
        params: "",
        edits: false,
        run: |s, _| set_view(s, View::Contacts),
    },
    CommandSpec {
        id: "view.sort",
        label: "Sort Messages",
        group: "View/Arrangement",
        shortcut: None,
        params: "by?: \"newest\" | \"oldest\" | \"sender\" | \"subject\" | \"unread\" | \"flagged\" — how a folder's messages are ordered (unread and flagged come first, then newest first); leave it out to just say which is chosen",
        edits: true,
        run: view_sort,
    },
    CommandSpec {
        id: "view.filter",
        label: "Filter Messages",
        group: "View/Arrangement",
        shortcut: None,
        params: "only?: \"all\" | \"unread\" | \"flagged\" | \"attachments\" — narrow a folder's list to those messages; leave it out to just say which is chosen",
        edits: true,
        run: view_filter,
    },
    CommandSpec {
        id: "view.conversations",
        label: "Conversations",
        group: "View/Messages",
        shortcut: None,
        params: "on?: bool — group the message list by conversation (default: toggle); saved, not undone",
        edits: false,
        run: view_conversations,
    },
    CommandSpec {
        id: "message.conversation",
        label: "Show conversation",
        group: "Message/Conversation",
        shortcut: None,
        params: "id?: number (default: the open message) — the messages of its account with the same subject once Re:, Fwd: and the like are taken off, newest first, at most 500",
        edits: false,
        run: message_conversation,
    },
    CommandSpec {
        id: "view.plainText",
        label: "Plain text",
        group: "View/Message",
        shortcut: None,
        params: "on?: bool — show HTML mail as plain text (default: toggle)",
        edits: false,
        run: view_plain_text,
    },
    CommandSpec {
        id: "message.loadPictures",
        label: "Download pictures",
        group: "Message/Pictures",
        shortcut: None,
        params: "id?: number (default: the open message); always?: bool — true: always for its sender, false: never again for its sender (default: this message, until Tinta Correo closes)",
        edits: true,
        run: message_load_pictures,
    },
    CommandSpec {
        id: "message.categorize",
        label: "Categorize",
        group: "Home/Tags",
        shortcut: None,
        params: "id?: number (default: the open message)\ncategory: string — its name; a new name makes a new category\non?: bool — default: toggle",
        edits: true,
        run: categories::categorize,
    },
    CommandSpec { id: "category.list", label: "Categories", group: "Home/Tags", shortcut: None, params: "", edits: false, run: categories::list },
    CommandSpec {
        id: "category.create",
        label: "New category",
        group: "Home/Tags",
        shortcut: None,
        params: "name: string\ncolor?: red | orange | yellow | green | teal | blue | purple | grey (or 0–7) — default: one not used yet",
        edits: true,
        run: categories::create,
    },
    CommandSpec {
        id: "category.edit",
        label: "Edit category",
        group: "Home/Tags",
        shortcut: None,
        params: "name: string\nto?: string — a new name (mail keeps the category)\ncolor?: as for category.create",
        edits: true,
        run: categories::edit,
    },
    CommandSpec {
        id: "category.delete",
        label: "Delete category",
        group: "Home/Tags",
        shortcut: None,
        params: "name: string — it is taken off every message too",
        edits: true,
        run: categories::delete,
    },
    CommandSpec { id: "folder.list", label: "List folders", group: "Folder/Folders", shortcut: None, params: "", edits: false, run: folder_list },
    CommandSpec {
        id: "folder.select",
        label: "Open folder",
        group: "Folder/Folders",
        shortcut: None,
        params: "folder: number | role (inbox, drafts, sent, outbox, archive, junk, trash) | \"allInboxes\" (every account's Inbox together)",
        edits: false,
        run: folder_select,
    },
    CommandSpec {
        id: "folder.favorite",
        label: "Show in Favorites",
        group: "Folder/Favorites",
        shortcut: None,
        params: "folder?: number | role — default the open folder\nfavorite?: boolean — default true; false takes it out of Favorites",
        edits: true,
        run: folder_favorite,
    },
    CommandSpec {
        id: "folder.favoriteMove",
        label: "Move in Favorites",
        group: "Folder/Favorites",
        shortcut: None,
        params: "folder?: number | role — default the open folder; it must be in Favorites\nto: \"up\" | \"down\" | \"first\" | \"last\" | a place, 0 for first",
        edits: true,
        run: folder_favorite_move,
    },
    CommandSpec {
        id: "folder.markAllRead",
        label: "Mark All as Read",
        group: "Folder/Actions",
        shortcut: None,
        params: "folder?: number | role — default the open folder",
        edits: true,
        run: folder_mark_all_read,
    },
    CommandSpec {
        id: "folder.empty",
        label: "Empty Folder",
        group: "Folder/Actions",
        shortcut: None,
        params: "folder?: number | role — Deleted Items or Junk only; default the open folder\nconfirm: number — how many messages it holds now (read folder.list or message.list first): they are deleted for good, also from the server at the next Send/Receive",
        edits: true,
        run: folder_empty,
    },
    CommandSpec {
        id: "folder.delete",
        label: "Delete folder",
        group: "Folder/Actions",
        shortcut: None,
        params: "folder?: number — default the open folder; only your own folders kept on this computer (not a standard folder or one the server mirrors), with the mail in them",
        edits: true,
        run: folder_delete,
    },
    CommandSpec {
        id: "message.list",
        label: "List messages",
        group: "Home/Find",
        shortcut: None,
        params: "folder?: number | role — default: the open folder (with All Inboxes open, every Inbox)\noffset?: number — skip this many, newest first\nlimit?: number — at most this many",
        edits: false,
        run: message_list,
    },
    CommandSpec {
        id: "message.select",
        label: "Open message",
        group: "Home/Find",
        shortcut: None,
        params: "id: number\nkeepFolder?: boolean — leave the open folder as it is (for a message of the same conversation kept in another folder)",
        edits: true,
        run: message_select,
    },
    CommandSpec {
        id: "message.markRead",
        label: "Mark as read",
        group: "Home/Tags",
        shortcut: Some("Ctrl+Q"),
        params: "id?: number — default: the open message\nread?: bool — default true",
        edits: true,
        run: message_mark_read,
    },
    CommandSpec {
        id: "message.flag",
        label: "Flag",
        group: "Home/Tags",
        shortcut: Some("Insert"),
        params: "id?: number\nflagged?: bool — default: toggle",
        edits: true,
        run: message_flag,
    },
    CommandSpec {
        id: "message.move",
        label: "Move",
        group: "Home/Move",
        shortcut: Some("Ctrl+Shift+V"),
        params: "id?: number\nfolder: number | role (a folder of another account: the message is copied there at the next Send/Receive and removed here once the server has the copy)",
        edits: true,
        run: message_move,
    },
    CommandSpec {
        id: "message.archive",
        label: "Archive",
        group: "Home/Delete",
        shortcut: Some("Backspace"),
        params: "id?: number",
        edits: true,
        run: |s, p| move_to_role(s, p, FolderRole::Archive),
    },
    CommandSpec {
        id: "message.delete",
        label: "Delete",
        group: "Home/Delete",
        shortcut: Some("Delete"),
        params: "id?: number — moves to Trash; in Trash, deletes for good",
        edits: true,
        run: message_delete,
    },
    CommandSpec {
        id: "conversation.delete",
        label: "Delete conversation",
        group: "Home/Delete",
        shortcut: None,
        params: "id?: number — a message of the conversation; every message of it (told by subject) in the same folder moves to Trash; one undo step brings them back. In Trash it deletes for good and needs confirm: the number of messages it would delete (the error says it)\nconfirm?: number",
        edits: true,
        run: conversation_delete,
    },
    CommandSpec {
        id: "conversation.archive",
        label: "Archive conversation",
        group: "Home/Delete",
        shortcut: None,
        params: "id?: number — a message of the conversation; every message of it in the same folder moves to Archive; one undo step",
        edits: true,
        run: conversation_archive,
    },
    CommandSpec {
        id: "conversation.categorize",
        label: "Categorize conversation",
        group: "Home/Tags",
        shortcut: None,
        params: "id?: number — a message of the conversation\ncategory: string — its name; a new name makes a new category\non?: bool — default: the opposite of what the named message has; applies to every message of the conversation in its folder",
        edits: true,
        run: categories::categorize_conversation,
    },
    CommandSpec {
        id: "conversation.move",
        label: "Move conversation",
        group: "Home/Move",
        shortcut: None,
        params: "id?: number — a message of the conversation\nfolder: number | role — a folder of the same account; every message of the conversation in the message's folder moves there; one undo step",
        edits: true,
        run: conversation_move,
    },
    CommandSpec {
        id: "message.compose",
        label: "New Email",
        group: "Home/New",
        shortcut: Some("Ctrl+N"),
        params: "to?: string — comma-separated addresses\ncc?: string\nbcc?: string — blind copies: sent to, never shown to the others\nsubject?: string\nbody?: string\naccount?: number — the account it is sent from; default the one whose folder is open\nsignature?: boolean — add the account's signature under the body; default true",
        edits: true,
        run: message_compose,
    },
    CommandSpec {
        id: "message.composeMailto",
        label: "New Email from a link",
        group: "Home/New",
        shortcut: None,
        params: "uri: string — a mailto: link (RFC 6068), as the system passes it when Tinta Correo is the mail app; to, cc, bcc, subject and body are taken, anything else (attachments above all) is left out\naccount?: number — the account it is sent from; default the one whose folder is open",
        edits: true,
        run: message_compose_mailto,
    },
    CommandSpec {
        id: "message.update",
        label: "Edit draft",
        group: "Message/Basic Text",
        shortcut: None,
        params: "id?: number — a draft\nto?: string\ncc?: string\nbcc?: string\nsubject?: string\nbody?: string",
        edits: true,
        run: message_update,
    },
    CommandSpec {
        id: "message.attach",
        label: "Attach File",
        group: "Message/Include",
        shortcut: None,
        params: "id?: number — a draft\nname: string — the file's name as the recipient sees it\ndata: string — its contents in base64\ntype?: string — its media type; default from the name's extension",
        edits: true,
        run: message_attach,
    },
    CommandSpec {
        id: "message.detach",
        label: "Remove attachment",
        group: "Message/Include",
        shortcut: None,
        params: "id?: number — a draft\nindex: number — the attachment's place in the draft's attachmentList",
        edits: true,
        run: message_detach,
    },
    CommandSpec {
        id: "message.reply",
        label: "Reply",
        group: "Home/Respond",
        shortcut: Some("Ctrl+R"),
        params: "id?: number\nbody?: string — the text written above the quoted message",
        edits: true,
        run: |s, p| reply(s, p, false),
    },
    CommandSpec {
        id: "message.replyAll",
        label: "Reply All",
        group: "Home/Respond",
        shortcut: Some("Ctrl+Shift+R"),
        params: "id?: number\nbody?: string — the text written above the quoted message",
        edits: true,
        run: |s, p| reply(s, p, true),
    },
    CommandSpec {
        id: "message.forward",
        label: "Forward",
        group: "Home/Respond",
        shortcut: Some("Ctrl+F"),
        params: "id?: number\nto?: string\nbody?: string — the text written above the forwarded message",
        edits: true,
        run: forward,
    },
    CommandSpec {
        id: "message.send",
        label: "Send",
        group: "Message/Send",
        shortcut: Some("Ctrl+Enter"),
        params: "id?: number — a draft; queued in Outbox and sent at the next Send/Receive\nat?: string — send it later: a local time in the future, `YYYY-MM-DDTHH:MM` or the person's own form. The letter waits in the Outbox, shown with its time, and goes out only while Tinta Correo is open; if the time passes while it is closed the letter is NOT sent: it stays in the Outbox as missed until message.reschedule (send now or another time) or message.cancelSend\ncontentHash?: string — the draft's `contentHash` as message.read gave it: when given, a draft changed since then (recipients, subject, text, attachments) is not sent",
        edits: true,
        run: message_send,
    },
    CommandSpec {
        id: "message.remind",
        label: "Remind me about this message",
        group: "Message/Actions",
        shortcut: None,
        params: "id?: number — default: the open message\nat?: string — local time in the future, `YYYY-MM-DDTHH:MM` or the person's own form\nminutes?: number — from now, at most a year (instead of `at`)\nWithout `at` and `minutes` the reminder is cleared. Due reminders are listed by message.remindDue",
        edits: true,
        run: message_remind,
    },
    CommandSpec {
        id: "message.remindDue",
        label: "Messages to remind about",
        group: "View/Window",
        shortcut: None,
        params: "",
        edits: false,
        run: message_remind_due,
    },
    CommandSpec {
        id: "message.reschedule",
        label: "Change send time",
        group: "Message/Send",
        shortcut: None,
        params: "id: number — a letter in the Outbox that waits for its time, or whose time passed while Tinta Correo was closed\nat?: string — the new time, local, `YYYY-MM-DDTHH:MM` or the person's own form, in the future. Without it the letter is sent at the next sync",
        edits: true,
        run: message_reschedule,
    },
    CommandSpec {
        id: "message.cancelSend",
        label: "Cancel scheduled send",
        group: "Message/Send",
        shortcut: None,
        params: "id: number — a letter in the Outbox that waits for its time (or missed it): it goes back to Drafts, not sent",
        edits: true,
        run: message_cancel_send,
    },
    CommandSpec {
        id: "message.read",
        label: "Read message",
        group: "Message/Actions",
        shortcut: None,
        params: "id?: number — the message with its text, its formatted body made safe (`rich`) when it has HTML, `attachmentList` (index, name, type, size, and `kept` with its `sha256` when Tinta Correo keeps the file) and `contentHash` (what message.send checks); for a draft, `forgotAttachment`: its words say a file is attached but it carries none",
        edits: false,
        run: message_read,
    },
    CommandSpec {
        id: "message.source",
        label: "View source",
        group: "Message/Actions",
        shortcut: None,
        params: "id?: number — the message as RFC 5322 text",
        edits: false,
        run: message_source,
    },
    CommandSpec {
        id: "message.importEml",
        label: "Import .eml",
        group: "File/Open",
        shortcut: None,
        params: "raw: string — the message text\nfolder?: number | role — default inbox",
        edits: true,
        run: import_eml,
    },
    CommandSpec {
        id: "message.importMsg",
        label: "Import Outlook .msg",
        group: "File/Open",
        shortcut: None,
        params: "data: string — the .msg file, base64\nfolder?: number | role — default inbox",
        edits: true,
        run: import_msg,
    },
    CommandSpec {
        id: "message.importPst",
        label: "Import Outlook data file (.pst)",
        group: "File/Open",
        shortcut: None,
        params: "data: string — the .pst file, base64 (large archives: `ibercorreo-cli pst FILE --store STORE`); mail goes to local folders, calendars to local calendars, contacts to local address books, each named after the archive's folder\naccount?: number — whose local folders receive the mail, default the current account",
        edits: true,
        run: import_pst,
    },
    CommandSpec {
        id: "folder.exportMbox",
        label: "Export folder (.mbox)",
        group: "File/Save",
        shortcut: None,
        params: "folder?: number — default: the current folder\nreturns { mbox: string — the folder's mail, oldest first, as an mbox file (mboxrd) that Thunderbird, Apple Mail and Evolution import; messages: number; failed: number — messages whose text could not be read }",
        edits: false,
        run: export_mbox,
    },
    CommandSpec {
        id: "search.messages",
        label: "Search",
        group: "Home/Find",
        shortcut: Some("Ctrl+E"),
        params: "limit?: number — at most this many results, 500 at most and by default\nlist?: boolean — false sets the query and scope and lists nothing (the window lists the results itself, without waiting for the search index); default true\nquery: string — words (all must match, each from its start, accents ignored), \"a phrase\", -word, OR, from: to: cc: subject: body: attachment:, has:attachment, is:unread, is:read, is:flagged, category:, after: before: on: YYYY-MM-DD\nscope?: \"all\" | \"mailbox\" | \"folder\" — every account, the selected folder's account or the selected folder; default: the last scope set (all at first)",
        edits: false,
        run: search,
    },
    CommandSpec {
        id: "calendar.goto",
        label: "Go to date",
        group: "Calendar/Go To",
        shortcut: Some("Ctrl+G"),
        params: "date: YYYY-MM-DD | \"today\"",
        edits: false,
        run: calendar_goto,
    },
    CommandSpec {
        id: "calendar.nextMonth",
        label: "Next month",
        group: "Calendar/Go To",
        shortcut: Some("Alt+PageDown"),
        params: "",
        edits: false,
        run: |s, _| shift_month(s, 1),
    },
    CommandSpec {
        id: "calendar.prevMonth",
        label: "Previous month",
        group: "Calendar/Go To",
        shortcut: Some("Alt+PageUp"),
        params: "",
        edits: false,
        run: |s, _| shift_month(s, -1),
    },
    CommandSpec {
        id: "calendar.next",
        label: "Forward",
        group: "Calendar/Go To",
        shortcut: Some("Alt+Right"),
        params: "",
        edits: false,
        run: |s, _| shift_period(s, 1),
    },
    CommandSpec {
        id: "calendar.prev",
        label: "Back",
        group: "Calendar/Go To",
        shortcut: Some("Alt+Left"),
        params: "",
        edits: false,
        run: |s, _| shift_period(s, -1),
    },
    CommandSpec {
        id: "calendar.timeZone",
        label: "Time zone",
        group: "File/Options",
        shortcut: None,
        params: "zone?: an IANA id (Europe/Lisbon), a Windows name (GMT Standard Time) or \"system\" — default: just say which is in use",
        edits: true,
        run: time_zone,
    },
    CommandSpec {
        id: "calendar.defaultReminder",
        label: "Default reminder",
        group: "File/Options",
        shortcut: None,
        params: "reminder?: minutes before the start | \"none\" | \"default\" (15 minutes) — what a new timed appointment, or a meeting you accept, reminds you with; leave it out to just say which is chosen. All-day events get none.",
        edits: true,
        run: default_reminder,
    },
    CommandSpec {
        id: "calendar.secondTimeZone",
        label: "Second time zone",
        group: "File/Options",
        shortcut: None,
        params: "zone?: an IANA id (Europe/Lisbon), a Windows name or \"none\" — a second column of hours in the day and week views; leave it out to just say which is chosen",
        edits: true,
        run: second_time_zone,
    },
    CommandSpec {
        id: "calendar.workHours",
        label: "Work hours",
        group: "File/Options",
        shortcut: None,
        params: "start?: \"HH:MM\" — when the working day starts; end?: \"HH:MM\" (up to 24:00) — when it ends; start \"default\" for 08:00–17:00 — leave both out to just say which are chosen. The day and week views open at the start and shade the hours outside.",
        edits: true,
        run: work_hours,
    },
    CommandSpec {
        id: "calendar.workWeek",
        label: "Work week",
        group: "File/Options",
        shortcut: None,
        params: "days?: the working days, a list of weekday names ([\"mon\", \"tue\", …] or in full) or \"default\" (Monday to Friday) — the Work Week view shows them; firstDay?: the weekday weeks start on (\"monday\", \"sunday\", …) or \"default\" (Monday) — leave both out to just say which are chosen",
        edits: true,
        run: work_week,
    },
    CommandSpec {
        id: "settings.undoSend",
        label: "Undo send",
        group: "Send-Receive/Send & Receive",
        shortcut: None,
        params: "seconds?: number — how long a letter waits in the Outbox after Send so message.cancelSend can take it back, 0 (off, send at once) to 60; leave it out to just say which is chosen",
        edits: true,
        run: undo_send_setting,
    },
    CommandSpec {
        id: "account.syncInterval",
        label: "Send/Receive every",
        group: "Send-Receive/Send & Receive",
        shortcut: None,
        params: "minutes?: number — how often Tinta Correo sends and receives on its own, 1 to 1440; 0 only at start, by hand (F9) and when the server pushes new mail; \"default\" for the default (5) — leave it out to just say which is chosen",
        edits: true,
        run: sync_interval,
    },
    CommandSpec {
        id: "account.fullMail",
        label: "Download whole messages",
        group: "Send-Receive/Send & Receive",
        shortcut: None,
        params: "months?: number — download whole only the mail of the last this many months (1 to 120); older mail comes as its header, and its text when it is opened; 0 for all mail whole (the default) — maxKb?: number — a message of more than this many kilobytes comes as its header whatever its age, and its text when it is opened (IMAP accounts only); 0 for no limit (the default). Leave both out to just say which are chosen. IMAP accounts only.",
        edits: true,
        run: full_mail,
    },
    CommandSpec {
        id: "message.download",
        label: "Download message",
        group: "Message/Download",
        shortcut: None,
        params: "id?: number (default: the open message) — fetch the text of a message that came as its header only, at a Send/Receive started now",
        edits: false,
        run: message_download,
    },
    CommandSpec {
        id: "app.share",
        label: "Share Tinta Office",
        group: "File/Share",
        shortcut: None,
        params: "none — the link to the Tinta Office website, to send to someone (the window also copies it to the clipboard)",
        edits: false,
        run: |_, _| Ok(json!({ "url": "https://tintaoffice.com/?ref=app" })),
    },
    CommandSpec {
        id: "app.language",
        label: "Interface language",
        group: "File/Options",
        shortcut: None,
        params: "language?: a language code (uk, es, ca, gl, eu, it, fr, de, pl, en, es-ES) or \"auto\" to follow the computer — default: just say which is chosen",
        edits: true,
        run: language,
    },
    CommandSpec {
        id: "shortcut.list",
        label: "Keyboard shortcuts",
        group: "File/Options",
        shortcut: None,
        params: "",
        edits: false,
        run: crate::keys::list,
    },
    CommandSpec {
        id: "shortcut.set",
        label: "Change a shortcut",
        group: "File/Options",
        shortcut: None,
        params: "command: a command id\nkey?: such as Ctrl+Shift+N; empty takes the key away\nreplace?: true to take the key from the command that has it — default: refuse",
        edits: false,
        run: crate::keys::set,
    },
    CommandSpec {
        id: "shortcut.reset",
        label: "Reset shortcuts",
        group: "File/Options",
        shortcut: None,
        params: "command?: one command — default: all",
        edits: false,
        run: crate::keys::reset,
    },
    CommandSpec {
        id: "settings.export",
        label: "Export settings",
        group: "File/Options",
        shortcut: None,
        params: "",
        edits: false,
        run: crate::keys::export_settings,
    },
    CommandSpec {
        id: "settings.import",
        label: "Import settings",
        group: "File/Options",
        shortcut: None,
        params: "text: the contents of a settings file",
        edits: false,
        run: crate::keys::import_settings,
    },
    CommandSpec {
        id: "view.theme",
        label: "Theme",
        group: "View/Appearance",
        shortcut: None,
        params: "theme?: teal, terracotta, sea, lavender, olive or azulejo; mode?: light, dark or system — default: just say which are chosen",
        // Saved, but not undone: Undo is for mail.
        edits: false,
        run: theme,
    },
    CommandSpec {
        id: "view.folderPane",
        label: "Folder Pane",
        group: "View/Layout",
        shortcut: None,
        params: "visible?: true or false — default: show it if hidden, hide it if shown",
        edits: false,
        run: |s, p| toggle_pane(s, p, Pane::Folders),
    },
    CommandSpec {
        id: "view.folded",
        label: "Folded in the folder pane",
        group: "View/Layout",
        shortcut: None,
        params: "keys?: [string] — what is folded shut in the folder pane, as the window names it (accounts, Favorites, folders with subfolders); replaces what was kept — default: just say it",
        edits: false,
        run: folded,
    },
    CommandSpec {
        id: "view.myDay",
        label: "My Day",
        group: "View/Layout",
        shortcut: None,
        params: "visible?: true or false — default: show it if hidden, hide it if shown",
        edits: false,
        run: |s, p| toggle_pane(s, p, Pane::MyDay),
    },
    CommandSpec {
        id: "view.zoom",
        label: "Size",
        group: "View/Appearance",
        shortcut: Some("Ctrl+= / Ctrl+- / Ctrl+0"),
        params: "percent?: 80–200; step?: 1 (larger) or -1 (smaller), by 10; reset?: true (back to the default) — default: just say the size",
        edits: false,
        run: zoom,
    },
    CommandSpec {
        id: "file.errorReports",
        label: "Error reports",
        group: "File/Options",
        shortcut: None,
        params: "value?: true or false (send error reports automatically); forget?: true (delete this installation's reports from the server) — default: just say what is chosen",
        // Saved, but not undone: Undo is for mail, and undoing an answer would ask again.
        edits: false,
        run: error_reports,
    },
    CommandSpec {
        id: "file.updateCheck",
        label: "Check for new versions at start",
        group: "File/Options",
        shortcut: None,
        params: "value?: true or false (the desktop app asks GitHub for a newer version when it starts) — default: just say what is chosen",
        // Saved, but not undone, like the answer about error reports.
        edits: false,
        run: update_check,
    },
    CommandSpec {
        id: "help.checkForUpdates",
        label: "Check for updates",
        group: "File/Options",
        shortcut: None,
        params: "none — asks the desktop app's window to look for a new version and say what it found (the command line has no window)",
        edits: false,
        run: check_for_updates,
    },
    CommandSpec {
        id: "help.whatsNew",
        label: "What's new",
        group: "File/Options",
        shortcut: None,
        params: "none — asks the desktop app's window to show this release's highlights (the command line has no window)",
        edits: false,
        run: whats_new,
    },
    CommandSpec {
        id: "calendar.viewDay",
        label: "Day",
        group: "Calendar/Arrange",
        shortcut: Some("Ctrl+Alt+1"),
        params: "",
        edits: false,
        run: |s, _| set_calendar_mode(s, CalendarMode::Day),
    },
    CommandSpec {
        id: "calendar.viewWorkWeek",
        label: "Work Week",
        group: "Calendar/Arrange",
        shortcut: Some("Ctrl+Alt+2"),
        params: "",
        edits: false,
        run: |s, _| set_calendar_mode(s, CalendarMode::WorkWeek),
    },
    CommandSpec {
        id: "calendar.viewWeek",
        label: "Week",
        group: "Calendar/Arrange",
        shortcut: Some("Ctrl+Alt+3"),
        params: "",
        edits: false,
        run: |s, _| set_calendar_mode(s, CalendarMode::Week),
    },
    CommandSpec {
        id: "calendar.viewMonth",
        label: "Month",
        group: "Calendar/Arrange",
        shortcut: Some("Ctrl+Alt+4"),
        params: "",
        edits: false,
        run: |s, _| set_calendar_mode(s, CalendarMode::Month),
    },
    CommandSpec {
        id: "event.list",
        label: "List events",
        group: "Calendar/Arrange",
        shortcut: None,
        params: "date?: YYYY-MM-DD | \"today\" — default: the calendar's day\nfrom?, to?: YYYY-MM-DD — every occurrence in the range instead (at most 366 days); \"view\" for from takes what the calendar shows",
        edits: false,
        run: event_list,
    },
    CommandSpec {
        id: "event.add",
        label: "New Appointment",
        group: "Calendar/New",
        shortcut: Some("Ctrl+Shift+A"),
        params: "summary: string\nstart: YYYY-MM-DD (all day) | YYYY-MM-DDTHH:MM\nend?: same form — default: one hour, or one day\nlocation?: string\ndescription?: string\nrepeat?: daily | weekdays | weekly | monthly | yearly\nrrule?: string — an iCalendar RRULE, instead of repeat\nuntil?: YYYY-MM-DD — the last day it repeats\nreminder?: minutes before | \"none\" — default 15, none for all-day\ncalendar?: number — the calendar's id (calendar.list), default the first one",
        edits: true,
        run: event_add,
    },
    CommandSpec {
        id: "event.invite",
        label: "Invite attendees",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\nattendees: string — addresses, comma separated (added to those already invited)\nsend?: send | edit — put the invitation in the Outbox (default) or in Drafts to edit first\naccount?: number — the account it is sent from, default the open one\n(Tinta: turns the appointment into a meeting; asking again sends an update with a higher sequence)",
        edits: true,
        run: event_invite,
    },
    CommandSpec {
        id: "event.uninvite",
        label: "Remove attendee",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\nattendee: string — the address to take off the meeting\nsend?: send | edit — as event.invite\n(Tinta: tells that person the meeting is cancelled for them; the others are not contacted)",
        edits: true,
        run: event_uninvite,
    },
    CommandSpec {
        id: "event.cancelMeeting",
        label: "Cancel meeting",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\nsend?: send | edit — as event.invite\n(Tinta: tells the attendees the meeting is cancelled and removes it from the calendar)",
        edits: true,
        run: event_cancel_meeting,
    },
    CommandSpec {
        id: "invite.applyReply",
        label: "Record answer",
        group: "Message/Actions",
        shortcut: None,
        params: "id?: number — the message holding an attendee's answer (METHOD:REPLY); default the selected message\n(Tinta: sets that attendee's answer on the meeting)",
        edits: true,
        run: invite_apply_reply,
    },
    CommandSpec {
        id: "event.delete",
        label: "Delete appointment",
        group: "Calendar/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\noccurrence?: YYYY-MM-DD — for a repeating event, delete only that day's occurrence",
        edits: true,
        run: event_delete,
    },
    CommandSpec {
        id: "event.move",
        label: "Move appointment",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\nstart: YYYY-MM-DDTHH:MM — the new start, as the calendar shows times; YYYY-MM-DD for an all-day event\nend?: same form — default: the same length as before (for an all-day event, the day after its last, as in event.add)\noccurrence?: YYYY-MM-DD — for a repeating appointment (required): the day of the occurrence moved, as the calendar shows it\nseries?: bool — with occurrence: move every occurrence by as much (default false: that one only, which becomes a changed occurrence)\n(Tinta: dragging it in the calendar)",
        edits: true,
        run: event_move,
    },
    CommandSpec {
        id: "event.moveToCalendar",
        label: "Move appointment to another calendar",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event (a repeating one moves with its changed occurrences)\ncalendar: number — the calendar's id (calendar.list)\n(Tinta) On a server calendar the appointment is deleted there and added to the new calendar at the next sync",
        edits: true,
        run: event_to_calendar,
    },
    CommandSpec {
        id: "event.update",
        label: "Edit appointment",
        group: "Appointment/Actions",
        shortcut: None,
        params: "id?: number — default: the selected event\nsummary?, location?, description?: string — left out stays as it is\nstart?, end?: as event.move — a new time\nreminder?: minutes before | \"none\"\noccurrence?: YYYY-MM-DD — for a repeating appointment: the occurrence changed, as the calendar shows it; it becomes a changed occurrence\nseries?: bool — with occurrence: change the whole series instead (a new time moves every occurrence by as much)",
        edits: true,
        run: event_update,
    },
    CommandSpec {
        id: "event.setReminder",
        label: "Reminder",
        group: "Appointment/Options",
        shortcut: None,
        params: "id?: number — default: the selected event\nreminder: minutes before the start (negative: after) | \"none\"",
        edits: true,
        run: event_set_reminder,
    },
    CommandSpec { id: "reminder.list", label: "Reminders", group: "View/Window", shortcut: None, params: "", edits: false, run: reminder_list },
    CommandSpec {
        id: "reminder.dismiss",
        label: "Dismiss",
        group: "Reminders/Reminder",
        shortcut: None,
        params: "id?: number, start?: as reminder.list gives it — default: every due reminder",
        edits: true,
        run: reminder_dismiss,
    },
    CommandSpec {
        id: "reminder.snooze",
        label: "Snooze",
        group: "Reminders/Reminder",
        shortcut: None,
        params: "id?: number, start?: as reminder.list gives it — default: every due reminder\nminutes?: number — default 5, at most a week",
        edits: true,
        run: reminder_snooze,
    },
    CommandSpec {
        id: "calendar.show",
        label: "Show or hide a calendar",
        group: "Calendar/Manage Calendars",
        shortcut: None,
        params: "id?: number — the calendar; visible?: true or false (default: the other way round); only?: true — show it and hide every other; all?: true — show every calendar",
        edits: false,
        run: calendar_show,
    },
    CommandSpec {
        id: "calendar.list",
        label: "Calendars",
        group: "Calendar/Manage Calendars",
        shortcut: None,
        params: "",
        edits: false,
        run: calendar_list,
    },
    CommandSpec {
        id: "calendar.importIcs",
        label: "Import calendar (.ics)",
        group: "File/Open",
        shortcut: None,
        params: "text: string — iCalendar\ncalendar?: number — default 0",
        edits: true,
        run: import_ics,
    },
    CommandSpec {
        id: "calendar.exportIcs",
        label: "Export calendar (.ics)",
        group: "File/Save",
        shortcut: None,
        params: "calendar?: number — default: all",
        edits: false,
        run: export_ics,
    },
    CommandSpec {
        id: "contact.add",
        label: "New Contact",
        group: "People/New",
        shortcut: Some("Ctrl+Shift+C"),
        params: CONTACT_FIELDS,
        edits: true,
        run: contact_add,
    },
    CommandSpec {
        id: "contact.update",
        label: "Edit Contact",
        group: "People/Current View",
        shortcut: None,
        params: "id: number\n(then any of the fields of contact.add; a field left out stays as it is, \"\" clears it; a new book moves it)",
        edits: true,
        run: contact_update,
    },
    CommandSpec {
        id: "contact.delete",
        label: "Delete Contact",
        group: "People/Delete",
        shortcut: None,
        params: "id: number",
        edits: true,
        run: contact_delete,
    },
    CommandSpec {
        id: "contact.get",
        label: "Show contact",
        group: "People/Current View",
        shortcut: None,
        params: "id: number",
        edits: false,
        run: contact_get,
    },
    CommandSpec {
        id: "contact.list",
        label: "List contacts",
        group: "People/Find",
        shortcut: None,
        params: "query?: string\nbook?: number — only this address book",
        edits: false,
        run: contact_list,
    },
    CommandSpec {
        id: "contact.addSender",
        label: "Add to Contacts",
        group: "Home/Contacts",
        shortcut: None,
        params: "id?: number — a message (default: the one open); its sender becomes a contact, named as the message names them\nbook?: number — the address book (default: the first)\n(a sender already in the contacts is not added again: the result says existing: true)",
        edits: true,
        run: contact_add_sender,
    },
    CommandSpec {
        id: "search.remember",
        label: "Remember a search",
        group: "Search/Options",
        shortcut: None,
        params: "query: string — a search that was run; the last 10 are offered when the box is empty (no undo step)",
        edits: false,
        run: search_remember,
    },
    CommandSpec {
        id: "search.save",
        label: "Save a search",
        group: "Search/Options",
        shortcut: None,
        params: "query: string — the search text\nsaved?: boolean — true (default) keeps it, false removes it (at most 50; no undo step)",
        edits: false,
        run: search_save,
    },
    CommandSpec {
        id: "search.history",
        label: "Saved and recent searches",
        group: "Search/Options",
        shortcut: None,
        params: "clear?: boolean — true forgets the recent searches (saved ones stay)\n(returns {saved, recent})",
        edits: false,
        run: search_history,
    },
    CommandSpec {
        id: "contact.forgetSuggestion",
        label: "Forget a suggested address",
        group: "People/Find",
        shortcut: None,
        params: "email: string — an address offered because it was written to; it is no longer offered (a contact's address cannot be forgotten this way)",
        edits: true,
        run: contact_forget_suggestion,
    },
    CommandSpec {
        id: "contact.suggest",
        label: "Suggest addresses",
        group: "People/Find",
        shortcut: None,
        params: "text: string — what is typed after the last comma of a To, Cc or Bcc field\nlimit?: number — at most this many (default 8, at most 20)\n(contacts first, then the people written to, the most written to first; name words and address parts match from their start, case and accents ignored)",
        edits: false,
        run: contact_suggest,
    },
    CommandSpec {
        id: "contact.birthdays",
        label: "Birthdays",
        group: "People/Find",
        shortcut: None,
        params: "from?: YYYY-MM-DD | \"today\" — default today\nto?: YYYY-MM-DD — default 30 days on (at most 366 days in all)\n(each contact's birthday in the range, with the age turned when the year is known)",
        edits: false,
        run: contact_birthdays,
    },
    CommandSpec {
        id: "calendar.birthdays",
        label: "Birthdays",
        group: "Calendar/Calendars",
        shortcut: None,
        params: "show?: bool — default: the other way round from now\n(the contacts' birthdays in the calendar views)",
        edits: false,
        run: calendar_birthdays,
    },
    CommandSpec {
        id: "contact.listBooks",
        label: "Address books",
        group: "People/Address Books",
        shortcut: None,
        params: "",
        edits: false,
        run: contact_books,
    },
    CommandSpec {
        id: "contact.importVcf",
        label: "Import contacts (.vcf)",
        group: "File/Open",
        shortcut: None,
        params: "text: string — vCard 2.1, 3.0 or 4.0; a card whose UID (or, without one, an address) is already here updates that contact\nbook?: number — where new contacts go (default: the first address book)",
        edits: true,
        run: contact_import,
    },
    CommandSpec {
        id: "contact.exportVcf",
        label: "Export contacts (.vcf)",
        group: "File/Save",
        shortcut: None,
        params: "id?: number — one contact (default: all)",
        edits: false,
        run: contact_export,
    },
    CommandSpec {
        id: "edit.undo",
        label: "Undo",
        group: "Quick Access",
        shortcut: Some("Ctrl+Z"),
        params: "",
        edits: false,
        run: |s, _| s.undo().map(|()| json!({})),
    },
    CommandSpec {
        id: "edit.redo",
        label: "Redo",
        group: "Quick Access",
        shortcut: Some("Ctrl+Y"),
        params: "",
        edits: false,
        run: |s, _| s.redo().map(|()| json!({})),
    },
    CommandSpec {
        id: "account.set",
        label: "Account settings",
        group: "File/Account",
        shortcut: None,
        params: "id?: number — the account to change (account.list); default the one whose folder is open, or a new one when there is none\nemail: string — the address mail is sent from\nname?: string — shown to recipients\nimapHost: string\nimapPort?: number — default 993 (TLS) or 143 (STARTTLS)\nimapSecurity?: \"tls\" | \"starttls\" — default tls\nsmtpHost: string\nsmtpPort?: number — default 465 (TLS) or 587 (STARTTLS)\nsmtpSecurity?: \"tls\" | \"starttls\" — default tls\nuser?: string — sign-in name, default the email address\ncaldav?: string — CalDAV address (https://…: the server, your principal or one calendar), signed in to with the same name and password; omitted keeps the current one, \"\" stops syncing calendars\noauth?: \"google\" | \"microsoft\" | \"\" — sign in through the provider in the browser (OAuth 2.0) instead of with a password; default \"\" (a password)\ngraphMail?: boolean — receive and send over Microsoft Graph instead of IMAP and SMTP, for a Microsoft 365 work account whose IMAP is turned off; needs oauth \"microsoft\"; omitted keeps the current choice\news?: string — receive and send over Exchange Web Services, for an Exchange Server the organisation runs itself: its EWS address (https://mail.example.org/EWS/Exchange.asmx) or just the server's name; signed in to with the password (no oauth); imapHost and smtpHost may then be left out; omitted keeps the current one, \"\" goes back to IMAP and SMTP\nsignature?: string — plain text added to new messages, replies and forwards (at most 8 KB); omitted keeps the current one, \"\" none\ngoa?: string — the GNOME Online Accounts account (its id, account_…) the mail signs in through: GNOME Settings is asked for the password or token at each sign-in and nothing is kept here; no oauth or ews with it; omitted keeps the current one, \"\" none\ndavGoa?: string — the GNOME Online Accounts account the calendars and contacts (caldav) sign in through, with its own name, when it is not the mail's (Nextcloud in GNOME Settings); omitted keeps the current one, \"\" none\n(Neither the password nor OAuth tokens are parameters: the app keeps them in the system's credential store.)",
        edits: true,
        run: account_set,
    },
    CommandSpec {
        id: "account.add",
        label: "Add account",
        group: "File/Account",
        shortcut: None,
        params: "(the parameters of account.set, without id): a new account with folders of its own; its Inbox opens",
        edits: true,
        run: account_add,
    },
    CommandSpec {
        id: "account.remove",
        label: "Remove account",
        group: "File/Account",
        shortcut: None,
        params: "id?: number — the account (account.list); default the one whose folder is open\n(Its folders and the mail kept here go; nothing is deleted on the server.)",
        edits: true,
        run: account_remove,
    },
    CommandSpec {
        id: "account.get",
        label: "Show account",
        group: "File/Account",
        shortcut: None,
        params: "id?: number — default the account whose folder is open",
        edits: false,
        run: account_get,
    },
    CommandSpec { id: "account.list", label: "Accounts", group: "File/Account", shortcut: None, params: "", edits: false, run: account_list },
    CommandSpec {
        id: "account.sync",
        label: "Send/Receive",
        group: "Send-Receive/Send & Receive",
        shortcut: Some("F9"),
        params: "",
        edits: false,
        run: account_sync,
    },
    CommandSpec {
        id: "invite.respond",
        label: "Respond",
        group: "Home/Respond",
        shortcut: None,
        params: "response: \"accept\" | \"tentative\" | \"decline\"\nid?: number — the invitation (default: the open message)\nreply?: \"send\" | \"edit\" | \"none\" — send the answer to the organizer now (default), open it as a draft first, or answer nobody\ncomment?: string — added to the answer\ncalendar?: number — where an accepted meeting goes (default: where it already is, else the first calendar)",
        edits: true,
        run: invite_respond,
    },
    CommandSpec {
        id: "invite.propose",
        label: "Propose New Time",
        group: "Home/Respond",
        shortcut: None,
        params: "at: string — the time proposed, local, `YYYY-MM-DDTHH:MM` (not in the past)\nminutes?: number — how long the meeting lasts at the new time (default: as long as the organizer wrote)\nid?: number — the invitation (default: the open message)\ncomment?: string\nreply?: \"send\" | \"edit\" — send the proposal to the organizer now (default) or open it as a draft first\n(Tinta: a proposal for one meeting, not a series; the calendar here is not changed)",
        edits: true,
        run: invite_propose,
    },
    CommandSpec {
        id: "invite.acceptCounter",
        label: "Accept New Time",
        group: "Home/Respond",
        shortcut: None,
        params: "id?: number — the message that proposes the time (default: the open message)\nsend?: send | edit — as event.invite\n(Tinta: moves the meeting you organise to the time an attendee proposed and sends everyone the updated invitation)",
        edits: true,
        run: invite_accept_counter,
    },
    CommandSpec {
        id: "invite.remove",
        label: "Remove from Calendar",
        group: "Home/Respond",
        shortcut: None,
        params: "id?: number — the cancellation or invitation (default: the open message)",
        edits: true,
        run: invite_remove,
    },
    CommandSpec {
        id: "rule.list",
        label: "Rules",
        group: "Home/Rules",
        shortcut: None,
        params: "(none) — the rules in the order they run",
        edits: false,
        run: rule_list,
    },
    CommandSpec { id: "rule.add", label: "Create Rule", group: "Home/Rules", shortcut: None, params: RULE_PARAMS, edits: true, run: rule_add },
    CommandSpec {
        id: "rule.set",
        label: "Edit Rule",
        group: "Home/Rules",
        shortcut: None,
        params: "id: number\n(then as rule.add; what is left out stays as it was)",
        edits: true,
        run: rule_set,
    },
    CommandSpec { id: "rule.delete", label: "Delete Rule", group: "Home/Rules", shortcut: None, params: "id: number", edits: true, run: rule_delete },
    CommandSpec {
        id: "rule.move",
        label: "Move Rule",
        group: "Home/Rules",
        shortcut: None,
        params: "id: number\nup?: boolean — default true; false moves it later in the order",
        edits: true,
        run: rule_move,
    },
    CommandSpec {
        id: "rule.run",
        label: "Run Rules Now",
        group: "Home/Rules",
        shortcut: None,
        params: "folder?: number | role — default the open folder\nid?: number — only this rule (even if turned off); default every rule that is on",
        edits: true,
        run: rule_run,
    },
    CommandSpec {
        id: "file.save",
        label: "Save",
        group: "File/Save",
        shortcut: Some("Ctrl+S"),
        params: "path?: string — default: where it was opened from",
        edits: false,
        run: file_save,
    },
];

// ---- rules ----

const RULE_PARAMS: &str = "name?: string — default: the condition\nquery?: string — the condition, in search syntax (search.messages); blank: every message\nexcept?: string — an except-if condition: a message this condition (search syntax) matches is left alone by the rule; blank: no exception\naccount?: number — only this account's mail; default: the move target's account, else every account\nmarkRead?: boolean\nflag?: boolean\ncategory?: string | false — give this colour category; false: none\nmoveTo?: number | role | false — move to this folder; false: no move\ndelete?: boolean — move to Deleted Items\nstop?: boolean — stop processing more rules\nenabled?: boolean — default true";

fn rule_json(s: &Session, r: &Rule) -> Value {
    let move_to = r.actions.iter().find_map(|a| match a {
        RuleAction::Move { folder } => Some(*folder),
        _ => None,
    });
    json!({
        "id": r.id,
        "name": r.name,
        "enabled": r.enabled,
        "account": r.account.map(|a| a.0),
        "query": r.query,
        "except": r.except,
        "markRead": r.actions.contains(&RuleAction::MarkRead),
        "flag": r.actions.contains(&RuleAction::Flag),
        "category": r.actions.iter().find_map(|a| match a {
            RuleAction::Categorize { name } => Some(name.clone()),
            _ => None,
        }),
        "moveTo": move_to.map(|f| f.0),
        "moveToName": move_to.and_then(|f| s.store.folder(f).ok()).map(|f| f.name.clone()),
        "delete": r.actions.contains(&RuleAction::Delete),
        "stop": r.stop,
    })
}

fn rule_list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(s.store.rules().iter().map(|r| rule_json(s, r)).collect()))
}

/// `base` with the rule parameters in `p` applied.
fn rule_from_params(s: &Session, p: &Value, mut base: Rule) -> Result<Rule> {
    if let Some(name) = str_param(p, "name")? {
        base.name = name.to_string();
    }
    if let Some(q) = str_param(p, "query")? {
        base.query = q.to_string();
    }
    if let Some(e) = str_param(p, "except")? {
        base.except = e.to_string();
    }
    if let Some(a) = account_param(s, p)? {
        base.account = Some(a);
    }
    for (key, action) in [("markRead", RuleAction::MarkRead), ("flag", RuleAction::Flag), ("delete", RuleAction::Delete)] {
        match bool_param(p, key)? {
            Some(true) if !base.actions.contains(&action) => base.actions.push(action),
            Some(false) => base.actions.retain(|a| *a != action),
            _ => {}
        }
    }
    match p.get("category") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(false)) => base.actions.retain(|a| !matches!(a, RuleAction::Categorize { .. })),
        Some(Value::String(raw)) => {
            let name = ibercorreo_core::mail::category_name(raw).ok_or_else(|| Error::invalid("category", "a category name"))?;
            // The category's own spelling, so the rule shows and gives it as made.
            let Some(name) = s.store.categories.iter().find(|c| c.name.eq_ignore_ascii_case(&name)).map(|c| c.name.clone()) else {
                return Err(Error::invalid("category", "no such category; make it first with category.create"));
            };
            base.actions.retain(|a| !matches!(a, RuleAction::Categorize { .. }));
            base.actions.push(RuleAction::Categorize { name });
        }
        Some(_) => return Err(Error::invalid("category", "a category name or false")),
    }
    match p.get("moveTo") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(false)) => {
            // Without a move the rule is for every account again, unless one was given.
            if base.actions.iter().any(|a| matches!(a, RuleAction::Move { .. })) && p.get("account").is_none_or(Value::is_null) {
                base.account = None;
            }
            base.actions.retain(|a| !matches!(a, RuleAction::Move { .. }));
        }
        Some(_) => {
            let folder = folder_param(s, p, "moveTo")?.ok_or_else(|| Error::invalid("params", "moveTo must be a folder"))?;
            base.actions.retain(|a| !matches!(a, RuleAction::Move { .. }));
            base.actions.push(RuleAction::Move { folder });
            // The rule follows the folder's account unless one was given.
            if p.get("account").is_none_or(Value::is_null) {
                base.account = None;
            }
        }
    }
    if let Some(stop) = bool_param(p, "stop")? {
        base.stop = stop;
    }
    if let Some(on) = bool_param(p, "enabled")? {
        base.enabled = on;
    }
    Ok(base)
}

fn rule_add(s: &mut Session, p: &Value) -> Result<Value> {
    let rule = rule_from_params(s, p, Rule::new("", "", Vec::new()))?;
    let id = s.store.add_rule(rule)?;
    let r = s.store.rule(id)?;
    s.status = format!("Rule \u{201c}{}\u{201d} created", r.name);
    Ok(rule_json(s, r))
}

fn rule_set(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u32_param(p, "id")?.ok_or_else(|| Error::invalid("params", "id is required"))?;
    let rule = rule_from_params(s, p, s.store.rule(id)?.clone())?;
    s.store.set_rule(rule)?;
    Ok(rule_json(s, s.store.rule(id)?))
}

fn rule_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u32_param(p, "id")?.ok_or_else(|| Error::invalid("params", "id is required"))?;
    let r = s.store.remove_rule(id)?;
    s.status = format!("Rule \u{201c}{}\u{201d} deleted", r.name);
    Ok(json!({ "id": id }))
}

fn rule_move(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u32_param(p, "id")?.ok_or_else(|| Error::invalid("params", "id is required"))?;
    s.store.move_rule(id, bool_param(p, "up")?.unwrap_or(true))?;
    Ok(Value::Array(s.store.rules().iter().map(|r| json!(r.id)).collect()))
}

fn rule_run(s: &mut Session, p: &Value) -> Result<Value> {
    let folder = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    s.store.folder(folder)?;
    let only = u32_param(p, "id")?;
    if let Some(id) = only {
        s.store.rule(id)?;
    }
    let ids: Vec<MessageId> = s.store.messages_in(folder).iter().map(|m| m.id).collect();
    let report = s.store.run_rules(&ids, only);
    s.status = rules_status(&report);
    s.fix_selection();
    serde_json::to_value(&report).map_err(|e| Error::invalid("rules", e.to_string()))
}

/// The status line for what rules did.
pub(crate) fn rules_status(r: &ibercorreo_store::rules::RulesReport) -> String {
    let mut parts = Vec::new();
    for (n, what) in
        [(r.moved, "moved"), (r.deleted, "deleted"), (r.marked_read, "marked read"), (r.flagged, "flagged"), (r.categorized, "categorized")]
    {
        if n > 0 {
            parts.push(format!("{n} {what}"));
        }
    }
    let mut line = format!("Rules matched {} messages", r.matched);
    if !parts.is_empty() {
        line.push_str(&format!(": {}", parts.join(", ")));
    }
    if r.skipped > 0 {
        line.push_str(&format!(" ({} moves skipped: the folder is gone or in another account)", r.skipped));
    }
    line
}

// ---- parameters ----

pub(crate) fn str_param<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(Error::invalid("params", format!("{key} must be a string"))),
    }
}

pub(crate) fn required_str<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    str_param(p, key)?.ok_or_else(|| Error::invalid("params", format!("{key} is required")))
}

fn u64_param(p: &Value, key: &str) -> Result<Option<u64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_u64().map(Some).ok_or_else(|| Error::invalid("params", format!("{key} must be a whole number ≥ 0"))),
        Some(Value::String(s)) => s.trim().parse().map(Some).map_err(|_| Error::invalid("params", format!("{key} must be a whole number"))),
        Some(_) => Err(Error::invalid("params", format!("{key} must be a number"))),
    }
}

/// `reminder`: minutes before the start (negative: after), or `"none"` / `false` for none.
fn reminder_param(p: &Value) -> Result<Option<Vec<i32>>> {
    let bad = || Error::invalid("params", "reminder must be minutes before the start, or \"none\"");
    Ok(match p.get("reminder") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(false)) => Some(Vec::new()),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => Some(Vec::new()),
        Some(Value::String(s)) => Some(ibercorreo_core::calendar::clean_reminders(vec![s.trim().parse::<i64>().map_err(|_| bad())?])),
        Some(Value::Number(n)) => Some(ibercorreo_core::calendar::clean_reminders(vec![n.as_i64().ok_or_else(bad)?])),
        Some(_) => return Err(bad()),
    })
}

pub(crate) fn bool_param(p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(Error::invalid("params", format!("{key} must be true or false"))),
    }
}

fn u32_param(p: &Value, key: &str) -> Result<Option<u32>> {
    u64_param(p, key)?.map(|v| u32::try_from(v).map_err(|_| Error::invalid("params", format!("{key} is too large")))).transpose()
}

/// The message a command acts on: `id`, or the open one.
fn target_message(s: &Session, p: &Value) -> Result<MessageId> {
    let id = match u64_param(p, "id")? {
        Some(id) => MessageId(id),
        None => s.message.ok_or_else(|| Error::invalid("params", "no message is open; pass id"))?,
    };
    s.store.message(id)?;
    Ok(id)
}

/// The `account` parameter (an account id), checked to exist.
fn account_param(s: &Session, p: &Value) -> Result<Option<AccountId>> {
    match u32_param(p, "account")? {
        Some(id) => Ok(Some(s.store.account(AccountId(id))?.id)),
        None => Ok(None),
    }
}

/// The account of the folder message `id` is in.
fn account_of_message(s: &Session, id: MessageId) -> Result<AccountId> {
    s.store.account_of(s.store.message(id)?.folder)
}

fn folder_param(s: &Session, p: &Value, key: &str) -> Result<Option<FolderId>> {
    let role = |name: &str| match name.trim().to_ascii_lowercase().as_str() {
        "inbox" => Some(FolderRole::Inbox),
        "drafts" => Some(FolderRole::Drafts),
        "sent" => Some(FolderRole::Sent),
        "outbox" => Some(FolderRole::Outbox),
        "archive" => Some(FolderRole::Archive),
        "junk" | "spam" => Some(FolderRole::Junk),
        "trash" | "deleted" => Some(FolderRole::Trash),
        _ => None,
    };
    let id = match p.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(name)) if role(name).is_some() => s.role_folder(account_param(s, p)?, role(name).unwrap_or(FolderRole::Inbox))?,
        _ => FolderId(u32_param(p, key)?.ok_or_else(|| Error::invalid("params", format!("{key} is required")))?),
    };
    s.store.folder(id)?;
    Ok(Some(id))
}

fn summary(m: &Message) -> Value {
    json!({
        "id": m.id.0,
        "folder": m.folder.0,
        "from": m.from.as_ref().map(ToString::to_string),
        "to": m.to.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "subject": m.subject,
        "date": m.date.map(|d| format!("{d}Z")),
        "seen": m.seen,
        "flagged": m.flagged,
        "sendAt": m.send_at.map(|d| format!("{d}Z")),
        "remindAt": m.remind_at.map(|d| format!("{d}Z")),
        "categories": m.categories,
        "partial": m.partial,
        "attachments": m.attachments.len(),
        "html": m.is_html(),
        "invite": m.has_invite(),
    })
}

/// The `rrule` for `event.add`: a raw rule, or one built from `repeat` (and `until`).
fn repeat_param(p: &Value, when: When) -> Result<Option<String>> {
    let rule = match (str_param(p, "rrule")?, str_param(p, "repeat")?) {
        (Some(r), _) => {
            let r = r.trim();
            if r.len() > 1024 || r.contains(['\r', '\n']) {
                return Err(Error::invalid("rrule", "one line of at most 1024 characters"));
            }
            ibercorreo_core::recur::Rule::parse(r)?
        }
        (None, None) => return Ok(None),
        (None, Some(kind)) => {
            let text = match kind.trim().to_ascii_lowercase().as_str() {
                "" | "none" | "never" => return Ok(None),
                "daily" => "FREQ=DAILY",
                "weekdays" => "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
                "weekly" => "FREQ=WEEKLY",
                "monthly" => "FREQ=MONTHLY",
                "yearly" => "FREQ=YEARLY",
                other => return Err(Error::invalid("repeat", format!("{other:?}: use daily, weekdays, weekly, monthly or yearly"))),
            };
            ibercorreo_core::recur::Rule::parse(text)?
        }
    };
    let mut rule = rule;
    if let Some(until) = str_param(p, "until")? {
        let until = Date::parse(until)?;
        if until < when.start_date() {
            return Err(Error::invalid("until", "before the start"));
        }
        rule.until = Some((until, None));
    }
    Ok(Some(rule.to_text()))
}

fn event_json(e: &Event, when: When) -> Value {
    let (start, end, all_day) = match when {
        When::AllDay { start, end } => (start.to_string(), end.to_string(), true),
        When::Timed { start, end, .. } => (start.to_string(), end.to_string(), false),
    };
    json!({
        "id": e.id.0, "summary": e.summary, "start": start, "end": end, "allDay": all_day, "location": e.location,
        "calendar": e.calendar, "repeat": e.rrule, "repeatUnderstood": e.rrule.is_none() || e.rule().is_some(),
        "timeZone": e.tzid, "timeZoneUnderstood": e.tzid.is_none() || e.zone().is_some(), "reminders": e.reminders,
        "occurrenceOf": e.recurrence_id.map(|d| d.to_string()),
        "organizer": e.organizer, "attendees": e.attendees.iter().map(|a| json!({"email": a.email, "name": a.name, "status": a.status})).collect::<Vec<_>>(),
    })
}

// ---- mail ----

fn set_view(s: &mut Session, v: View) -> Result<Value> {
    s.view = v;
    Ok(json!({}))
}

fn folder_list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(
        s.store
            .folders()
            .iter()
            .map(|f| {
                json!({
                    "id": f.id.0, "account": f.account.0, "name": f.name, "role": format!("{:?}", f.role),
                    "unread": s.store.unread_count(f.id), "favorite": s.store.is_favorite(f.id),
                })
            })
            .collect(),
    ))
}

fn folder_select(s: &mut Session, p: &Value) -> Result<Value> {
    // Tinta: All Inboxes, as Outlook's: every account's Inbox in one list.
    let all = p.get("folder").and_then(Value::as_str).is_some_and(|n| {
        let n: String = n.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        n.eq_ignore_ascii_case("allinboxes")
    });
    if all {
        let first = s.inboxes().first().copied().ok_or_else(|| Error::not_found("folder", "Inbox"))?;
        s.folder = first;
        s.all_inboxes = true;
        s.view = View::Mail;
        s.message = None;
        return Ok(json!({ "folder": "allInboxes", "inboxes": s.inboxes().iter().map(|f| f.0).collect::<Vec<_>>() }));
    }
    let f = folder_param(s, p, "folder")?.ok_or_else(|| Error::invalid("params", "folder is required"))?;
    s.folder = f;
    s.all_inboxes = false;
    s.view = View::Mail;
    s.message = None;
    Ok(json!({ "folder": f.0 }))
}

fn folder_favorite(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    let favorite = bool_param(p, "favorite")?.unwrap_or(true);
    s.store.set_favorite(f, favorite)?;
    let name = s.store.folder(f)?.name.clone();
    s.status = if favorite { format!("{name} added to Favorites") } else { format!("{name} removed from Favorites") };
    Ok(json!({ "folder": f.0, "favorite": favorite }))
}

fn folder_favorite_move(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    let to = match (p.get("to").and_then(Value::as_str), p.get("to").and_then(Value::as_u64)) {
        (Some("up"), _) => FavoritePlace::Up,
        (Some("down"), _) => FavoritePlace::Down,
        (Some("first"), _) => FavoritePlace::First,
        (Some("last"), _) => FavoritePlace::Last,
        (_, Some(i)) => FavoritePlace::At(usize::try_from(i).unwrap_or(usize::MAX)),
        _ => return Err(Error::invalid("to", "to must be up, down, first, last or a place (0 is first)")),
    };
    let moved = s.store.move_favorite(f, to)?;
    let at = s.store.favorites().iter().position(|x| *x == f).unwrap_or(0);
    Ok(json!({ "folder": f.0, "moved": moved, "position": at }))
}

/// Tinta: every unread message of a folder becomes read.
fn folder_mark_all_read(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    s.store.folder(f)?;
    let unread: Vec<MessageId> = s.store.messages_in(f).into_iter().filter(|m| !m.seen).map(|m| m.id).collect();
    for id in &unread {
        s.store.message_mut(*id)?.seen = true;
    }
    s.status = format!("{} marked as read", plural_messages(unread.len()));
    Ok(json!({ "folder": f.0, "marked": unread.len() }))
}

/// Tinta: delete everything in Deleted Items or Junk for good. Like deleting a conversation for
/// good, it needs the number of messages back.
fn folder_empty(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    if !matches!(s.store.folder(f)?.role, FolderRole::Trash | FolderRole::Junk) {
        return Err(Error::invalid("folder", "only Deleted Items and Junk can be emptied"));
    }
    let ids: Vec<MessageId> = s.store.messages_in(f).into_iter().map(|m| m.id).collect();
    if u64_param(p, "confirm")? != Some(ids.len() as u64) {
        return Err(Error::invalid("confirm", format!("this deletes {} messages for good; pass confirm: {} to do it", ids.len(), ids.len())));
    }
    for id in &ids {
        s.store.remove_message(*id)?;
    }
    s.fix_selection();
    s.status = format!("{} deleted for good", plural_messages(ids.len()));
    Ok(json!({ "folder": f.0, "deleted": ids.len() }))
}

fn folder_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    let name = s.store.folder(f)?.name.clone();
    let messages = s.store.remove_folder(f)?;
    s.fix_selection();
    s.status = format!("Deleted {name} and its {messages} messages (Ctrl+Z brings them back)");
    Ok(json!({ "folder": f.0, "messages": messages }))
}

fn message_list(s: &mut Session, p: &Value) -> Result<Value> {
    let f = folder_param(s, p, "folder")?;
    let offset = usize::try_from(u64_param(p, "offset")?.unwrap_or(0)).unwrap_or(usize::MAX);
    let limit = usize::try_from(u64_param(p, "limit")?.unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
    let listed = match f {
        Some(f) => s.store.messages_in(f),
        None => s.listed(),
    };
    Ok(Value::Array(listed.into_iter().skip(offset).take(limit).map(summary).collect()))
}

fn message_select(s: &mut Session, p: &Value) -> Result<Value> {
    let id = MessageId(u64_param(p, "id")?.ok_or_else(|| Error::invalid("params", "id is required"))?);
    let m = s.store.message_mut(id)?;
    // Opening a message marks it read, as Outlook does by default.
    m.seen = true;
    // Tinta: a message shown under a conversation (its Sent mail) is read where the list is.
    if !bool_param(p, "keepFolder")?.unwrap_or(false) {
        s.folder = m.folder;
    }
    s.message = Some(id);
    // Selected even when its text cannot be read back; the reply says so.
    let body = s.store.content(id).map(|c| c.body.clone());
    // Tinta: opening an attendee's answer to a meeting organised here records it on the meeting.
    let sender = s.store.message(id)?.from.as_ref().map(|a| a.email.clone());
    let recorded = s
        .store
        .content(id)
        .ok()
        .and_then(|c| c.invite.clone())
        .and_then(|text| ibercorreo_ical::invite(&text).ok())
        .filter(|inv| inv.method == "REPLY")
        .map(|inv| apply_reply(s, &inv, sender.as_deref()))
        .transpose()?
        .unwrap_or(0);
    if recorded > 0 {
        s.status = format!("{recorded} answers recorded on the meeting");
    }
    let m = s.store.message(id)?;
    let mut v = summary(m);
    if let Some(o) = v.as_object_mut() {
        match body {
            Ok(body) => o.insert("body".into(), Value::String(body)),
            Err(e) => o.insert("bodyError".into(), Value::String(e.to_string())),
        };
    }
    Ok(v)
}

fn message_mark_read(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let read = bool_param(p, "read")?.unwrap_or(true);
    s.store.message_mut(id)?.seen = read;
    Ok(json!({ "id": id.0, "read": read }))
}

fn message_flag(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let m = s.store.message_mut(id)?;
    m.flagged = bool_param(p, "flagged")?.unwrap_or(!m.flagged);
    Ok(json!({ "id": id.0, "flagged": m.flagged }))
}

fn message_move(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let to = folder_param(s, p, "folder")?.ok_or_else(|| Error::invalid("params", "folder is required"))?;
    let from = account_of_message(s, id)?;
    let target = s.store.account_of(to)?;
    if target != from {
        return transfer_message(s, id, to, target);
    }
    s.store.move_message(id, to)?;
    s.fix_selection();
    Ok(json!({ "id": id.0, "folder": to.0 }))
}

/// Tinta: move mail to a folder of another account as copy, confirm, delete. The copy is the server's own original. The message stays
/// where it is, and shows there, until the target's server has taken the copy at the next
/// Send/Receive; only then is it removed here ([`ibercorreo_store::Store::finish_transfer`]). Only
/// into a folder linked to a mailbox of an IMAP account: the other accounts have no way to take a
/// copy yet, and say so instead of losing the mail.
fn transfer_message(s: &mut Session, id: MessageId, to: FolderId, target: AccountId) -> Result<Value> {
    let name = s.store.folder(to)?.name.clone();
    let account = s.store.account(target)?;
    if account.mail_over_graph() || account.mail_over_ews().is_some() {
        return Err(Error::invalid(
            "folder",
            "copying mail into a Microsoft 365 or Exchange account is not supported yet; the message was not moved",
        ));
    }
    if !matches!(account.kind, ibercorreo_core::mail::AccountKind::Imap { .. }) {
        return Err(Error::invalid("folder", "that account has no mail server to copy the message to; the message was not moved"));
    }
    if s.store.folder(to)?.remote.is_none() {
        return Err(Error::invalid(
            "folder",
            "that folder is not linked to a mailbox on the server yet (run Send/Receive first); the message was not moved",
        ));
    }
    if s.store.folder(s.store.message(id)?.folder)?.role == FolderRole::Outbox {
        return Err(Error::invalid("message", "mail waiting to be sent cannot be moved to another account"));
    }
    // The copy is the message as its server holds it, headers and signatures untouched: fetched
    // from the server first. Only a message that exists only here is written out from what is
    // stored, and one that cannot be (an attachment not kept here) is refused now, not after a sync.
    if s.store.message(id)?.remote.is_some() {
        let from = s.store.account(account_of_message(s, id)?)?;
        if from.mail_over_graph() || from.mail_over_ews().is_some() {
            return Err(Error::invalid(
                "message",
                "its original cannot be fetched from a Microsoft 365 or Exchange account yet; the message was not moved",
            ));
        }
    } else {
        render(s, id).map_err(|e| Error::invalid("message", format!("it cannot be copied to another account: {e}")))?;
    }
    s.store.queue_transfer(id, to)?;
    s.status = format!("Will be moved to {name} at the next Send/Receive, once the copy is on the server");
    Ok(json!({ "id": id.0, "folder": to.0, "transfer": "pending" }))
}

fn move_to_role(s: &mut Session, p: &Value, role: FolderRole) -> Result<Value> {
    let id = target_message(s, p)?;
    let to = s.store.folder_by_role(account_of_message(s, id)?, role)?;
    s.store.move_message(id, to)?;
    s.fix_selection();
    s.status = format!("Moved to {}", s.store.folder(to)?.name);
    Ok(json!({ "id": id.0, "folder": to.0 }))
}

fn message_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let trash = s.store.folder_by_role(account_of_message(s, id)?, FolderRole::Trash)?;
    if s.store.message(id)?.folder == trash {
        s.store.remove_message(id)?;
        s.fix_selection();
        s.status = "Deleted for good".into();
        Ok(json!({ "id": id.0, "deleted": true }))
    } else {
        move_to_role(s, p, FolderRole::Trash)
    }
}

/// Tinta: the ids of the conversation `id` belongs to, limited to its own folder (Sent mail
/// and other folders stay where they are), oldest first.
fn conversation_in_folder(s: &Session, id: MessageId) -> Result<Vec<MessageId>> {
    let folder = s.store.message(id)?.folder;
    let here: Vec<&Message> = s.store.all_messages().filter(|o| o.folder == folder).collect();
    let mut ids = ibercorreo_core::mail::conversations(&here)
        .into_iter()
        .find(|g| g.iter().any(|&i| here.get(i).is_some_and(|m| m.id == id)))
        .map(|g| g.into_iter().filter_map(|i| here.get(i)).map(|m| (m.date, m.id)).collect::<Vec<_>>())
        .unwrap_or_default();
    ids.sort();
    Ok(ids.into_iter().map(|(_, i)| i).collect())
}

fn conversation_move_to(s: &mut Session, id: MessageId, to: FolderId) -> Result<Value> {
    let account = account_of_message(s, id)?;
    if s.store.account_of(to)? != account {
        return Err(Error::invalid("folder", "a conversation moves within its account; move messages to another account one by one"));
    }
    let ids = conversation_in_folder(s, id)?;
    for m in &ids {
        s.store.move_message(*m, to)?;
    }
    s.fix_selection();
    s.status = format!("{} moved to {}", plural_messages(ids.len()), s.store.folder(to)?.name);
    Ok(json!({ "folder": to.0, "ids": ids.iter().map(|i| i.0).collect::<Vec<_>>() }))
}

fn plural_messages(n: usize) -> String {
    if n == 1 { "1 message".into() } else { format!("{n} messages") }
}

fn conversation_archive(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let to = s.store.folder_by_role(account_of_message(s, id)?, FolderRole::Archive)?;
    conversation_move_to(s, id, to)
}

fn conversation_move(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let to = folder_param(s, p, "folder")?.ok_or_else(|| Error::invalid("params", "folder is required"))?;
    conversation_move_to(s, id, to)
}

fn conversation_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let trash = s.store.folder_by_role(account_of_message(s, id)?, FolderRole::Trash)?;
    if s.store.message(id)?.folder != trash {
        return conversation_move_to(s, id, trash);
    }
    let ids = conversation_in_folder(s, id)?;
    // A conversation is told by its subject alone, so it may hold mail of unrelated people: deleting
    // it for good needs the number of messages back, which a script has to read first.
    if u64_param(p, "confirm")? != Some(ids.len() as u64) {
        return Err(Error::invalid(
            "confirm",
            format!("this deletes {} messages for good; pass confirm: {} to do it, or move them to Trash first", ids.len(), ids.len()),
        ));
    }
    for m in &ids {
        s.store.remove_message(*m)?;
    }
    s.fix_selection();
    s.status = format!("{} deleted for good", plural_messages(ids.len()));
    Ok(json!({ "deleted": true, "ids": ids.iter().map(|i| i.0).collect::<Vec<_>>() }))
}

/// Who writes from `account`: its address (a store without accounts: a placeholder).
pub(crate) fn the_user(s: &Session, account: AccountId) -> Address {
    s.store
        .account(account)
        .ok()
        .or(s.store.accounts.first())
        .map(|a| a.address.clone())
        .unwrap_or_else(|| Address { name: Some("Me".into()), email: "me@localhost".into() })
}

/// The parts of a new draft: who to, its subject, the text written (`body`), whether the
/// account's signature follows it, and the message quoted below (for a reply or forward).
struct DraftParts<'a> {
    to: Vec<Address>,
    cc: Vec<Address>,
    bcc: Vec<Address>,
    subject: &'a str,
    body: &'a str,
    signed: bool,
    quoted: &'a str,
    /// The ids a reply answers (what the message answered, then its own id): the draft then names them, so mail
    /// programs thread the two.
    answering: Option<&'a [String]>,
}

fn new_draft(s: &mut Session, account: AccountId, d: DraftParts<'_>) -> Result<Value> {
    let drafts = s.store.folder_by_role(account, FolderRole::Drafts)?;
    let signature = if d.signed { s.store.account(account).map(|a| a.signature.clone()).unwrap_or_default() } else { String::new() };
    // As Outlook does: the signature under the text written, above what is quoted.
    let body = if signature.is_empty() { format!("{}{}", d.body, d.quoted) } else { format!("{}\n\n{signature}{}", d.body, d.quoted) };
    let mut m = Message::new(MessageId(0), drafts);
    m.from = Some(the_user(s, account));
    m.to = d.to;
    m.cc = d.cc;
    m.bcc = d.bcc;
    m.set_subject(d.subject);
    let mut ids = ibercorreo_core::mail::ThreadIds::default();
    if let Some(answered) = d.answering {
        ids.references = answered.to_vec();
        if ids.references.len() > ibercorreo_core::mail::MAX_REFERENCES {
            ids.references.drain(1..ids.references.len() - (ibercorreo_core::mail::MAX_REFERENCES - 1));
        }
        m.set_thread(&ids);
    }
    let body = ibercorreo_core::clamp_text(&body, ibercorreo_mime::MAX_BODY_BYTES).to_string();
    m.set_content(Arc::new(Content { body, ids, ..Content::default() }));
    m.seen = true;
    m.date = Some(s.now());
    let id = s.store.add_message(m)?;
    s.folder = drafts;
    s.message = Some(id);
    s.view = View::Mail;
    Ok(json!({ "id": id.0 }))
}

fn message_compose(s: &mut Session, p: &Value) -> Result<Value> {
    let to = Address::parse_list(str_param(p, "to")?.unwrap_or(""))?;
    let cc = Address::parse_list(str_param(p, "cc")?.unwrap_or(""))?;
    let bcc = Address::parse_list(str_param(p, "bcc")?.unwrap_or(""))?;
    let account = account_param(s, p)?.unwrap_or_else(|| s.current_account());
    let signed = bool_param(p, "signature")?.unwrap_or(true);
    let (subject, body) = (str_param(p, "subject")?.unwrap_or(""), str_param(p, "body")?.unwrap_or(""));
    new_draft(s, account, DraftParts { to, cc, bcc, subject, body, signed, quoted: "", answering: None })
}

/// A `mailto:` link opens a draft with its fields; it never sends.
fn message_compose_mailto(s: &mut Session, p: &Value) -> Result<Value> {
    let m = crate::mailto::parse(required_str(p, "uri")?)?;
    let account = p.get("account").cloned().unwrap_or(Value::Null);
    message_compose(s, &json!({ "to": m.to, "cc": m.cc, "bcc": m.bcc, "subject": m.subject, "body": m.body, "account": account }))
}

fn message_update(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_draft(s, p)?;
    // Parse everything before changing anything.
    let to = str_param(p, "to")?.map(Address::parse_list).transpose()?;
    let cc = str_param(p, "cc")?.map(Address::parse_list).transpose()?;
    let bcc = str_param(p, "bcc")?.map(Address::parse_list).transpose()?;
    let subject = str_param(p, "subject")?;
    let body = str_param(p, "body")?;
    let m = s.store.message_mut(id)?;
    if let Some(to) = to {
        m.to = to;
    }
    if let Some(cc) = cc {
        m.cc = cc;
    }
    if let Some(bcc) = bcc {
        m.bcc = bcc;
    }
    if let Some(subject) = subject {
        m.set_subject(subject);
    }
    if let Some(body) = body {
        s.store.content_mut(id)?.body = ibercorreo_core::clamp_text(body, ibercorreo_mime::MAX_BODY_BYTES).to_string();
    }
    Ok(json!({ "id": id.0 }))
}

/// The draft a command names (`id`, or the open message), refused when it is not in its
/// account's Drafts.
fn target_draft(s: &Session, p: &Value) -> Result<MessageId> {
    let id = target_message(s, p)?;
    let drafts = s.store.folder_by_role(account_of_message(s, id)?, FolderRole::Drafts)?;
    if s.store.message(id)?.folder != drafts {
        return Err(Error::invalid("message", "only drafts can be edited"));
    }
    Ok(id)
}

/// Most bytes of files one draft carries: what still fits in [`ibercorreo_mime::MAX_MESSAGE_BYTES`]
/// once in base64, with room for the text.
pub const MAX_DRAFT_FILES_BYTES: usize = ibercorreo_mime::MAX_MESSAGE_BYTES / 4 * 3 - 4 * 1024 * 1024;
/// Most files one draft carries.
pub const MAX_DRAFT_FILES: usize = 100;

/// Tinta: attach a file to a draft. The contents are kept with the mailbox, like those of mail
/// that arrives (`ibercorreo_store::files`), and are written into the message when it is sent.
fn message_attach(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_draft(s, p)?;
    let name = crate::attachments::file_name(required_str(p, "name")?);
    let data = required_str(p, "data")?;
    // Checked before decoding: base64 is a third larger than what it holds.
    if data.len() / 4 * 3 > MAX_DRAFT_FILES_BYTES.saturating_add(3) {
        return Err(Error::TooLarge { what: "attachment", size: data.len() / 4 * 3, limit: MAX_DRAFT_FILES_BYTES });
    }
    let bytes = ibercorreo_mime::unbase64(data).ok_or_else(|| Error::invalid("data", "not base64"))?;
    let mime_type = match str_param(p, "type")?.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_ascii_lowercase(),
        None => ibercorreo_mime::media_type_for(&name).to_string(),
    };
    attach_bytes(s, id, &name, &mime_type, bytes)
}

/// Attach `bytes` called `name` to draft `id` (already checked to be one).
pub(crate) fn attach_bytes(s: &mut Session, id: MessageId, name: &str, mime_type: &str, bytes: Vec<u8>) -> Result<Value> {
    let m = s.store.message(id)?;
    if m.attachments.len() >= MAX_DRAFT_FILES {
        return Err(Error::invalid("attachment", format!("a message can carry at most {MAX_DRAFT_FILES} files")));
    }
    let carried: usize = m.attachments.iter().map(|a| a.size).fold(0, usize::saturating_add);
    let total = carried.saturating_add(bytes.len());
    if total > MAX_DRAFT_FILES_BYTES {
        return Err(Error::TooLarge { what: "attachments of one message", size: total, limit: MAX_DRAFT_FILES_BYTES });
    }
    let size = bytes.len();
    let sha256 = s.store.keep_file(bytes).ok_or(Error::TooLarge { what: "attachment", size, limit: MAX_DRAFT_FILES_BYTES })?;
    let a =
        ibercorreo_core::mail::Attachment { name: name.to_string(), mime_type: mime_type.to_string(), size, sha256: Some(sha256), content_id: None };
    let m = s.store.message_mut(id)?;
    m.attachments.push(a);
    let index = m.attachments.len() - 1;
    s.status = format!("Attached {name}");
    Ok(
        json!({ "id": id.0, "index": index, "attachmentList": m.attachments.iter().enumerate().map(|(i, a)| attachment_json(i, a)).collect::<Vec<_>>() }),
    )
}

/// Tinta: take a file off a draft.
fn message_detach(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_draft(s, p)?;
    let index = u64_param(p, "index")?.ok_or_else(|| Error::invalid("index", "required: the attachment's place in attachmentList"))?;
    let m = s.store.message_mut(id)?;
    let index = usize::try_from(index)
        .ok()
        .filter(|i| *i < m.attachments.len())
        .ok_or_else(|| Error::invalid("index", format!("the draft has {} attachments, counted from 0", m.attachments.len())))?;
    let gone = m.attachments.remove(index);
    s.status = format!("Removed {}", gone.name);
    let m = s.store.message(id)?;
    Ok(json!({ "id": id.0, "attachmentList": m.attachments.iter().enumerate().map(|(i, a)| attachment_json(i, a)).collect::<Vec<_>>() }))
}

/// `m`, which says `body`, quoted under a reply or forward.
/// The time is the computer's local one, written as the language writes dates (`28.12.2026 08:07`).
fn quote(s: &Session, m: &Message, body: &str) -> String {
    let who = m.from.as_ref().map(ToString::to_string).unwrap_or_default();
    let when = m.date.map(|d| s.date_style.date_time(s.zone().from_utc(d))).unwrap_or_default();
    let quoted: String = body.lines().map(|l| format!("> {l}\n")).collect();
    let line = s.quote_line.replace("{when}", &when).replace("{who}", &who);
    format!("\n\n{line}\n{quoted}")
}

fn prefixed(prefix: &str, subject: &str) -> String {
    let t = subject.trim();
    // Don't stack "Re: Re:"; also accept the Portuguese/Spanish "RE:" and "ENC:"/"RV:" forms.
    let lower = t.to_lowercase();
    if lower.starts_with(&format!("{}:", prefix.to_lowercase())) { t.to_string() } else { format!("{prefix}: {t}") }
}

fn reply(s: &mut Session, p: &Value, all: bool) -> Result<Value> {
    let id = target_message(s, p)?;
    let orig = s.store.message(id)?.clone();
    let text = s.store.content(id)?.body.clone();
    let account = account_of_message(s, id)?;
    let me = the_user(s, account);
    let mut to: Vec<Address> = orig.from.iter().cloned().collect();
    let mut cc = Vec::new();
    if all {
        for a in orig.to.iter().chain(&orig.cc) {
            if a.email != me.email && !to.iter().any(|x| x.email == a.email) && !cc.iter().any(|x: &Address| x.email == a.email) {
                cc.push(a.clone());
            }
        }
    }
    if to.is_empty() {
        to = orig.to.clone();
    }
    let subject = prefixed("Re", &orig.subject);
    let body = str_param(p, "body")?.unwrap_or("");
    let answered: Vec<String> = {
        let c = s.store.content(id)?;
        c.ids.references.iter().cloned().chain(c.ids.message_id.clone()).collect()
    };
    new_draft(
        s,
        account,
        DraftParts { to, cc, bcc: Vec::new(), subject: &subject, body, signed: true, quoted: &quote(s, &orig, &text), answering: Some(&answered) },
    )
}

fn forward(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let orig = s.store.message(id)?.clone();
    let text = s.store.content(id)?.body.clone();
    let to = Address::parse_list(str_param(p, "to")?.unwrap_or(""))?;
    let subject = prefixed("Fwd", &orig.subject);
    let account = account_of_message(s, id)?;
    let body = str_param(p, "body")?.unwrap_or("");
    let out = new_draft(
        s,
        account,
        DraftParts { to, cc: Vec::new(), bcc: Vec::new(), subject: &subject, body, signed: true, quoted: &quote(s, &orig, &text), answering: None },
    )?;
    // Tinta: the attachments go with it, as in Outlook; ones whose contents are not kept here
    // (mail that arrived before Correo kept them) cannot.
    let draft = MessageId(out.get("id").and_then(Value::as_u64).unwrap_or(0));
    let (kept, missing): (Vec<_>, Vec<_>) =
        orig.attachments.iter().cloned().map(|a| ibercorreo_core::mail::Attachment { content_id: None, ..a }).partition(|a| a.sha256.is_some());
    if !kept.is_empty() {
        s.store.message_mut(draft)?.attachments = kept.into_iter().take(MAX_DRAFT_FILES).collect();
    }
    if !missing.is_empty() {
        s.status = "Some attachments are not kept on this computer and were left out".into();
    }
    Ok(out)
}

/// The message as RFC 5322 text. The `Message-ID` is made from the message's id and its date, so
/// rendering the same queued message twice gives the same bytes (what is sent is what is saved).
pub(crate) fn render(s: &Session, id: MessageId) -> Result<String> {
    let m = s.store.message(id)?;
    let from = m.from.clone().unwrap_or_else(|| the_user(s, s.store.account_of(m.folder).unwrap_or_default()));
    let when = m.date.unwrap_or_else(|| s.now());
    let date = ibercorreo_mime::archive::date_header(when);
    let unique = format!("{}.{:05}.{}.ibercorreo", when.date.day_number(), u32::from(when.minute_of_day()) * 60 + u32::from(when.second()), id.0);
    let content = s.store.content(id)?;
    // Tinta: the files attached; one whose contents are not kept here cannot be sent.
    let mut bytes = Vec::with_capacity(m.attachments.len());
    for a in &m.attachments {
        let kept = a.sha256.as_deref().ok_or_else(|| {
            Error::invalid("attachment", format!("{}: its contents are not kept on this computer; remove it and attach the file again", a.name))
        })?;
        bytes.push(s.store.file(kept).map_err(|e| Error::invalid("attachment", format!("{}: {e}", a.name)))?);
    }
    let files: Vec<ibercorreo_mime::OutFile<'_>> =
        m.attachments.iter().zip(&bytes).map(|(a, b)| ibercorreo_mime::OutFile { name: &a.name, mime_type: &a.mime_type, bytes: b }).collect();
    ibercorreo_mime::write_with_files(m, &content, &ibercorreo_mime::Outgoing { from: &from, date: &date, message_id: &unique }, &files)
}

/// A fingerprint of what a message says and who it goes to: the account it is sent from, the
/// sender, the recipients (To, Cc, Bcc), the subject, the text, the formatted body, the meeting
/// part and the attachments' names, types and sizes. `sha256:` and 64 hex digits.
///
/// Whoever shows a draft to a person for approval passes this to `message.send`, which refuses
/// a draft that changed in between, so what is sent is what was approved.
pub fn content_hash(s: &Session, id: MessageId) -> Result<String> {
    use sha2::Digest;
    let m = s.store.message(id)?;
    let content = s.store.content(id)?;
    let addresses = |list: &[Address]| list.iter().map(|a| json!([a.name, a.email])).collect::<Vec<_>>();
    let rich = content.rich.as_ref().map(serde_json::to_value).transpose().map_err(|e| Error::invalid("message", e.to_string()))?;
    // An array, so the order is fixed whatever the map type.
    let canonical = json!([
        "tinta-correo-draft-1",
        s.store.account_of(m.folder)?.0,
        m.from.as_ref().map(|a| json!([a.name, a.email])),
        addresses(&m.to),
        addresses(&m.cc),
        addresses(&m.bcc),
        m.subject,
        content.body,
        rich,
        content.invite,
        m.attachments.iter().map(|a| json!([a.name, a.mime_type, a.size, a.sha256])).collect::<Vec<_>>(),
    ]);
    let bytes = serde_json::to_vec(&canonical).map_err(|e| Error::invalid("message", e.to_string()))?;
    let digest = sha2::Sha256::digest(&bytes);
    Ok(format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

fn message_send(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let account = account_of_message(s, id)?;
    let drafts = s.store.folder_by_role(account, FolderRole::Drafts)?;
    if s.store.message(id)?.folder != drafts {
        return Err(Error::invalid("message", "only drafts can be sent"));
    }
    if let Some(expected) = str_param(p, "contentHash")?
        && !content_hash(s, id)?.eq_ignore_ascii_case(expected.trim())
    {
        return Err(Error::invalid(
            "contentHash",
            "the draft changed since it was shown (recipients, subject, text or attachments): read it again and show it before sending",
        ));
    }
    // Fails on no recipients; proves the message can be written before it leaves Drafts.
    render(s, id)?;
    let later = send_time(s, p)?;
    // Tinta: with Undo send on, a letter sent now waits a few seconds in the Outbox.
    let undo = match (later, s.store.undo_send_seconds()) {
        (None, secs) if secs > 0 => Some(DateTime::from_unix(s.now().to_unix().saturating_add(i64::from(secs)))?),
        _ => None,
    };
    let outbox = s.store.folder_by_role(account, FolderRole::Outbox)?;
    s.store.message_mut(id)?.date = Some(s.now());
    s.store.message_mut(id)?.send_at = later.or(undo);
    s.store.move_message(id, outbox)?;
    s.fix_selection();
    if let Some(at) = undo {
        s.status = "Sent. You can undo it for a few seconds".into();
        return Ok(json!({ "id": id.0, "folder": outbox.0, "queued": true, "undoUntil": format!("{at}Z") }));
    }
    if let Some(at) = later {
        scheduled_status(s, at);
        return Ok(json!({ "id": id.0, "folder": outbox.0, "queued": true, "sendAt": format!("{at}Z") }));
    }
    // The window starts a Send/Receive for it now, or right after the one running.
    s.sync_requested = true;
    s.status = "Queued in Outbox: it is sent at the next sync".into();
    Ok(json!({ "id": id.0, "folder": outbox.0, "queued": true }))
}

/// The status line for a letter that waits for `at` (UTC): the front end translates the line and
/// puts `status_time` where it says `{time}`.
fn scheduled_status(s: &mut Session, at: ibercorreo_core::DateTime) {
    s.status_time = s.date_style.date_time(s.zone().from_utc(at));
    s.status = "Scheduled: it is sent on {time}, while Tinta Correo is open.".into();
}

/// Where a scheduled letter stands (see [`Session::schedule_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// Its time (UTC) has not come.
    Waiting(ibercorreo_core::DateTime),
    /// Its time came while the program was open: it goes at this sync.
    Due(ibercorreo_core::DateTime),
    /// Its time passed while the program was closed: it is not sent unless the person says so.
    Missed(ibercorreo_core::DateTime),
}

/// The `at` parameter: a local time in the future, as UTC. `None` when absent.
fn send_time(s: &Session, p: &Value) -> Result<Option<ibercorreo_core::DateTime>> {
    let Some(text) = str_param(p, "at")? else { return Ok(None) };
    let Some((date, Some((h, m)))) = s.date_style.parse(text) else {
        return Err(Error::invalid("at", "write the date and the time, like 2026-12-29T16:00"));
    };
    let utc = s.zone().to_utc(ibercorreo_core::DateTime::new(date, h, m, 0)?);
    if utc <= s.now() {
        return Err(Error::invalid("at", "that time has passed: choose a later one"));
    }
    Ok(Some(utc))
}

fn waiting_letter(s: &Session, p: &Value) -> Result<MessageId> {
    let id = target_message(s, p)?;
    let m = s.store.message(id)?;
    let in_outbox = s.store.folder(m.folder)?.role == FolderRole::Outbox;
    if !in_outbox || !matches!(s.schedule_of(m), Some(Schedule::Waiting(_) | Schedule::Missed(_))) {
        return Err(Error::invalid(
            "message",
            "only a letter in the Outbox that waits for its time can be changed; the others are sent at the next sync",
        ));
    }
    Ok(id)
}

fn message_remind(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let at = match (send_time(s, p)?, u64_param(p, "minutes")?) {
        (Some(at), _) => Some(at),
        (None, Some(minutes)) => {
            if minutes == 0 || minutes > 525_600 {
                return Err(Error::invalid("minutes", "from 1 minute to a year"));
            }
            let minutes = i64::try_from(minutes).map_err(|_| Error::invalid("minutes", "too many"))?;
            Some(DateTime::from_unix(s.now().to_unix().saturating_add(minutes.saturating_mul(60)))?)
        }
        (None, None) => None,
    };
    s.store.message_mut(id)?.remind_at = at;
    s.status = match at {
        Some(at) => {
            s.status_time = s.date_style.date_time(s.zone().from_utc(at));
            "Reminder set for {time}".into()
        }
        None => "Reminder cleared".into(),
    };
    Ok(json!({ "id": id.0, "remindAt": at.map(|d| format!("{d}Z")) }))
}

fn message_remind_due(s: &mut Session, _: &Value) -> Result<Value> {
    let now = s.now();
    let mut due: Vec<&Message> = s.store.all_messages().filter(|m| m.remind_at.is_some_and(|at| at <= now)).collect();
    due.sort_by_key(|m| m.remind_at);
    Ok(Value::Array(
        due.into_iter()
            .map(|m| {
                let mut v = summary(m);
                if let Some(o) = v.as_object_mut() {
                    o.insert("remindAt".into(), json!(m.remind_at.map(|d| format!("{d}Z"))));
                }
                v
            })
            .collect(),
    ))
}

fn message_reschedule(s: &mut Session, p: &Value) -> Result<Value> {
    let id = waiting_letter(s, p)?;
    let later = send_time(s, p)?;
    s.store.message_mut(id)?.send_at = later;
    if let Some(at) = later {
        scheduled_status(s, at);
        return Ok(json!({ "id": id.0, "sendAt": format!("{at}Z") }));
    }
    s.sync_requested = true;
    s.status = "Queued in Outbox: it is sent at the next sync".into();
    Ok(json!({ "id": id.0, "queued": true }))
}

fn message_cancel_send(s: &mut Session, p: &Value) -> Result<Value> {
    let id = waiting_letter(s, p)?;
    let drafts = s.store.folder_by_role(account_of_message(s, id)?, FolderRole::Drafts)?;
    s.store.message_mut(id)?.send_at = None;
    s.store.move_message(id, drafts)?;
    s.fix_selection();
    s.status = "Not sent: the letter is back in Drafts".into();
    Ok(json!({ "id": id.0, "folder": drafts.0 }))
}

fn message_read(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let m = s.store.message(id)?;
    let content = s.store.content(id)?;
    let mut v = summary(m);
    if let Some(o) = v.as_object_mut() {
        o.insert("cc".into(), json!(m.cc.iter().map(ToString::to_string).collect::<Vec<_>>()));
        o.insert("bcc".into(), json!(m.bcc.iter().map(ToString::to_string).collect::<Vec<_>>()));
        o.insert("body".into(), Value::String(content.body.clone()));
        let rich = content.rich.as_ref().map(serde_json::to_value).transpose().map_err(|e| Error::invalid("message", e.to_string()))?;
        o.insert("rich".into(), rich.unwrap_or(Value::Null));
        o.insert("invite".into(), invite_info(s, m, &content).map(|i| i.to_json()).unwrap_or(Value::Null));
        o.insert("attachmentList".into(), json!(m.attachments.iter().enumerate().map(|(i, a)| attachment_json(i, a)).collect::<Vec<_>>()));
        o.insert("account".into(), json!(s.store.account_of(m.folder)?.0));
        o.insert("contentHash".into(), json!(content_hash(s, id)?));
        if let Some(sc) = s.schedule_of(m) {
            let (state, at) = match sc {
                Schedule::Waiting(at) => ("waiting", at),
                Schedule::Due(at) => ("due", at),
                Schedule::Missed(at) => ("missed", at),
            };
            o.insert("schedule".into(), json!({ "state": state, "at": format!("{at}Z") }));
        }
        if s.store.folder(m.folder).is_ok_and(|f| f.role == FolderRole::Drafts) {
            o.insert("forgotAttachment".into(), json!(crate::attach_reminder::forgot_attachment(m, &content.body)));
        }
    }
    Ok(v)
}

/// One of a message's attachments as `message.read` lists it: its place in the list (`index`),
/// name, type, size, and whether Tinta Correo keeps its contents (`kept`, with their `sha256`,
/// the name of its file beside the mailbox: `ibercorreo_store::files`).
fn attachment_json(index: usize, a: &ibercorreo_core::mail::Attachment) -> Value {
    let mut v = json!({ "index": index, "name": a.name, "type": a.mime_type, "size": a.size, "kept": a.sha256.is_some() });
    if let (Some(o), Some(h)) = (v.as_object_mut(), &a.sha256) {
        o.insert("sha256".into(), json!(h));
    }
    // Tinta: a picture an HTML body shows in its text (`cid:`).
    if let (Some(o), Some(c)) = (v.as_object_mut(), &a.content_id) {
        o.insert("contentId".into(), json!(c));
    }
    v
}

/// Tinta: let a message load its pictures from the web, now or always for its sender. Loading is
/// the front end's job; this only records the person's choice.
fn message_load_pictures(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let always = match p.get("always") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(Error::invalid("always", "expected true or false")),
    };
    let sender = s
        .store
        .message(id)?
        .from
        .as_ref()
        .map(|a| a.email.trim().to_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= ibercorreo_core::MAX_FIELD_LEN);
    match always {
        None => {
            s.pictures_shown.insert(id);
            s.status = "Pictures downloaded for this message".into();
        }
        Some(on) => {
            let sender = sender.clone().ok_or_else(|| Error::invalid("always", "the message has no sender to remember"))?;
            s.store.pictures_from.retain(|e| *e != sender);
            if on {
                if s.store.pictures_from.len() >= ibercorreo_store::MAX_PICTURE_SENDERS {
                    return Err(Error::invalid("always", format!("at most {} senders can be remembered", ibercorreo_store::MAX_PICTURE_SENDERS)));
                }
                s.store.pictures_from.push(sender);
                s.pictures_shown.insert(id);
                s.status = "Pictures from this sender are downloaded from now on".into();
            } else {
                s.pictures_shown.remove(&id);
                s.status = "Pictures from this sender are no longer downloaded".into();
            }
        }
    }
    Ok(json!({ "id": id.0, "sender": sender, "allowed": s.pictures_allowed(id) }))
}

/// Tinta: group the message list by conversation, or not.
/// Tinta: how the message list is ordered (`Store::list_sort`).
fn view_sort(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(by) = str_param(p, "by")? {
        let by = by.trim().to_ascii_lowercase();
        if !ibercorreo_store::LIST_SORTS.contains(&by.as_str()) {
            return Err(Error::invalid("by", format!("use one of {}", ibercorreo_store::LIST_SORTS.join(", "))));
        }
        s.store.list_sort = (by != "newest").then_some(by);
        s.dirty = true;
    }
    Ok(json!({ "by": s.store.list_sort.as_deref().unwrap_or("newest") }))
}

/// Tinta: what the message list is narrowed to (`Store::list_filter`).
fn view_filter(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(only) = str_param(p, "only")? {
        let only = only.trim().to_ascii_lowercase();
        if only != "all" && !ibercorreo_store::LIST_FILTERS.contains(&only.as_str()) {
            return Err(Error::invalid("only", format!("use all or one of {}", ibercorreo_store::LIST_FILTERS.join(", "))));
        }
        s.store.list_filter = (only != "all").then_some(only);
        s.dirty = true;
        s.fix_selection();
    }
    Ok(json!({ "only": s.store.list_filter.as_deref().unwrap_or("all") }))
}

fn view_conversations(s: &mut Session, p: &Value) -> Result<Value> {
    let was = s.store.conversations;
    s.store.conversations = bool_param(p, "on")?.unwrap_or(!was);
    if s.store.conversations != was {
        s.dirty = true;
    }
    Ok(json!({ "on": s.store.conversations }))
}

/// Tinta: the messages of a conversation, in every folder of the message's account.
fn message_conversation(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let topic = ibercorreo_core::mail::conversation_topic(&s.store.message(id)?.subject);
    let found = s.conversation_of(id)?;
    let messages: Vec<Value> = found.iter().filter_map(|m| s.store.message(*m).ok()).map(summary).collect();
    Ok(json!({ "id": id.0, "topic": topic, "messages": messages }))
}

fn view_plain_text(s: &mut Session, p: &Value) -> Result<Value> {
    s.plain_text = match p.get("on") {
        None | Some(Value::Null) => !s.plain_text,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Error::invalid("on", "expected true or false")),
    };
    s.status = if s.plain_text { "HTML mail is shown as plain text" } else { "HTML mail is shown formatted" }.into();
    Ok(json!({ "plainText": s.plain_text }))
}

fn message_source(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    Ok(Value::String(render(s, id)?))
}

fn import_eml(s: &mut Session, p: &Value) -> Result<Value> {
    let raw = required_str(p, "raw")?;
    let f = match folder_param(s, p, "folder")? {
        Some(f) => f,
        None => s.role_folder(account_param(s, p)?, FolderRole::Inbox)?,
    };
    let id = s.store.import_eml(raw.as_bytes(), f)?;
    Ok(summary(s.store.message(id)?))
}

/// A message saved from Outlook (`.msg`, MS-OXMSG), base64 in the parameters since it is binary.
fn import_msg(s: &mut Session, p: &Value) -> Result<Value> {
    let data = required_str(p, "data")?;
    let bytes = ibercorreo_mime::unbase64(data).ok_or_else(|| Error::invalid("params", "data must be base64"))?;
    let f = match folder_param(s, p, "folder")? {
        Some(f) => f,
        None => s.role_folder(account_param(s, p)?, FolderRole::Inbox)?,
    };
    let (m, files) = ibercorreo_outlook::msg::read_with_files(&bytes, MessageId(0), f)?;
    let keep = |b: Vec<u8>| s.store.keep_file(b);
    let m = crate::pst::with_files(m, files, &keep);
    let id = s.store.add_message(m)?;
    Ok(summary(s.store.message(id)?))
}

/// An Outlook data file (`.pst`): each mail folder becomes a local folder. Undo history is
/// cleared (see [`Session::apply_pst`]).
fn import_pst(s: &mut Session, p: &Value) -> Result<Value> {
    let data = required_str(p, "data")?;
    let account = account_param(s, p)?;
    let bytes = ibercorreo_mime::unbase64(data).ok_or_else(|| Error::invalid("params", "data must be base64"))?;
    let pst = ibercorreo_outlook::pst::Pst::open(bytes)?;
    let keep = s.store.file_keeper();
    let batch = crate::pst::read(&pst, &keep, |_, _| {})?;
    let r = s.apply_pst(account, batch)?;
    Ok(json!({
        "folders": r.folders, "messages": r.messages, "calendars": r.calendars, "events": r.events, "books": r.books,
        "contacts": r.contacts, "duplicates": r.duplicates, "skipped": r.skipped, "failed": r.failed
    }))
}

fn search(s: &mut Session, p: &Value) -> Result<Value> {
    let q = required_str(p, "query")?;
    if let Some(scope) = str_param(p, "scope")? {
        s.search_scope = crate::SearchScope::from_id(scope).ok_or_else(|| Error::invalid("params", "scope must be all, mailbox or folder"))?;
    }
    let limit = usize::try_from(u64_param(p, "limit")?.unwrap_or(500).min(500)).unwrap_or(500);
    s.search = ibercorreo_core::clamp_text(q, 1024).to_string();
    if !bool_param(p, "list")?.unwrap_or(true) {
        return Ok(Value::Null);
    }
    Ok(Value::Array(s.search_results(&s.search).into_iter().take(limit).map(summary).collect()))
}

// ---- meeting invitations (iTIP, RFC 5546, by mail: iMIP, RFC 6047) ----

/// What the reading pane shows about a message's invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteInfo {
    /// `REQUEST` (an invitation or an update), `CANCEL`, `REPLY`, `PUBLISH`…
    pub method: String,
    pub summary: String,
    pub location: String,
    /// The meeting's first event, as shown in the calendar's zone.
    pub when: Option<When>,
    pub repeats: bool,
    /// The organizer, as a display string.
    pub organizer: Option<String>,
    /// For a request: this account's answer so far as the organizer recorded it (`NEEDS-ACTION`
    /// …). For a reply: the attendee who answered and how.
    pub status: Option<String>,
    pub replier: Option<String>,
    /// Whether the meeting (its UID) is in a calendar here.
    pub in_calendar: bool,
    /// For a request: what already in the calendars overlaps the meeting's time (other meetings
    /// and appointments with a time, not the ones this person declined), as `Title (10:00–11:00)`,
    /// at most [`MAX_CONFLICTS`], in time order.
    pub conflicts: Vec<String>,
}

/// Most conflicts named in the strip.
pub const MAX_CONFLICTS: usize = 3;

impl InviteInfo {
    pub fn to_json(&self) -> Value {
        let (start, end, all_day) = match self.when {
            Some(When::AllDay { start, end }) => (Some(start.to_string()), Some(end.to_string()), true),
            Some(When::Timed { start, end, .. }) => (Some(start.to_string()), Some(end.to_string()), false),
            None => (None, None, false),
        };
        json!({
            "method": self.method, "summary": self.summary, "location": self.location, "start": start, "end": end,
            "allDay": all_day, "repeats": self.repeats, "organizer": self.organizer, "status": self.status,
            "replier": self.replier, "inCalendar": self.in_calendar, "conflicts": self.conflicts,
        })
    }
}

fn party_display(p: &ibercorreo_ical::Party) -> String {
    match &p.name {
        Some(n) => format!("{n} <{}>", p.email),
        None => p.email.clone(),
    }
}

/// The invitation `m` (which says `content`) carries, read.
pub(crate) fn invite_info(s: &Session, m: &Message, content: &Content) -> Option<InviteInfo> {
    let inv = ibercorreo_ical::invite(content.invite.as_deref()?).ok()?;
    let me = the_user(s, s.store.account_of(m.folder).ok()?);
    let first = inv.events.iter().find(|e| e.recurrence_id.is_none()).or(inv.events.first());
    let when = first.map(|e| {
        let zone = e.tzid.as_deref().and_then(Zone::named);
        e.when.in_zone(zone.as_ref(), s.zone())
    });
    let uid = first.map(|e| e.uid.as_str());
    let (status, replier) = if matches!(inv.method.as_str(), "REPLY" | "COUNTER") {
        let a = inv.attendees.first();
        (a.and_then(|a| a.status.clone()), a.map(party_display))
    } else {
        (inv.attendees.iter().find(|a| a.email.eq_ignore_ascii_case(&me.email)).and_then(|a| a.status.clone()), None)
    };
    Some(InviteInfo {
        method: inv.method.clone(),
        summary: first.map(|e| e.summary.clone()).unwrap_or_default(),
        location: first.map(|e| e.location.clone()).unwrap_or_default(),
        when,
        repeats: first.is_some_and(|e| e.rrule.is_some()),
        organizer: inv.organizer.as_ref().map(party_display),
        status,
        replier,
        in_calendar: uid.is_some_and(|u| s.store.events().iter().any(|e| e.uid == u)),
        conflicts: match (inv.method.as_str(), when, uid) {
            ("REQUEST" | "PUBLISH", Some(when), Some(uid)) => meeting_conflicts(s, &me.email, uid, when),
            _ => Vec::new(),
        },
    })
}

/// What in the calendars overlaps `when` (the meeting `uid`, in the calendar's zone): timed events
/// of other meetings, each occurrence of a series counted on its own, less the ones `me` declined.
fn meeting_conflicts(s: &Session, me: &str, uid: &str, when: When) -> Vec<String> {
    let When::Timed { start, end, .. } = when else { return Vec::new() };
    let mut found: Vec<(DateTime, String)> = Vec::new();
    for e in s.store.events().iter().filter(|e| e.uid != uid) {
        if e.attendees.iter().any(|a| a.email.eq_ignore_ascii_case(me) && a.status.eq_ignore_ascii_case("DECLINED")) {
            continue;
        }
        for (_, shown) in e.occurrences_in(start.date, end.date, s.zone()) {
            let When::Timed { start: from, end: to, .. } = shown else { continue };
            if from < end && start < to {
                let label = format!("{} ({:02}:{:02}–{:02}:{:02})", e.summary, from.hour(), from.minute(), to.hour(), to.minute());
                found.push((from, label));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, label)| label).take(MAX_CONFLICTS).collect()
}

/// The open (or `id`) message's invitation, read.
fn message_invite(s: &Session, p: &Value) -> Result<(MessageId, String, ibercorreo_ical::Invite)> {
    let id = target_message(s, p)?;
    let text = s.store.content(id)?.invite.clone().ok_or_else(|| Error::invalid("message", "not a meeting invitation"))?;
    let inv = ibercorreo_ical::invite(&text)?;
    if inv.events.is_empty() {
        return Err(Error::invalid("invitation", "it holds no meeting that can be read"));
    }
    Ok((id, text, inv))
}

/// Put the invitation's events in a calendar: a meeting already here (same UID and occurrence)
/// is updated where it is, keeping its reminders; a new one goes to `calendar`, or next to the
/// rest of its series, or to the first calendar. Returns the events' ids.
fn add_meeting(s: &mut Session, inv: &ibercorreo_ical::Invite, calendar: Option<u32>) -> Result<Vec<EventId>> {
    let first_uid = inv.events.first().map(|e| e.uid.clone()).unwrap_or_default();
    let calendar = match calendar {
        Some(c) => s.store.calendar(c)?.id,
        None => match s.store.events().iter().find(|e| e.uid == first_uid) {
            Some(e) => e.calendar,
            None => s.store.calendars().first().map_or(0, |c| c.id),
        },
    };
    let mut ids = Vec::new();
    for ie in &inv.events {
        let existing = s.store.events().iter().find(|e| e.uid == ie.uid && e.recurrence_id == ie.recurrence_id).map(|e| e.id);
        match existing {
            Some(id) => {
                let e = s.store.event_mut(id)?;
                e.summary = ie.summary.clone();
                e.location = ie.location.clone();
                e.description = ie.description.clone();
                e.when = ie.when;
                e.tzid = ie.tzid.clone();
                e.rrule = ie.rrule.clone();
                e.exdates = ie.exdates.clone();
                ids.push(id);
            }
            None => {
                let mut ev = ie.clone().into_event(EventId(0), calendar);
                // As Outlook: an accepted meeting reminds 15 minutes before unless it says otherwise.
                if ev.reminders.is_empty() && matches!(ev.when, When::Timed { .. }) {
                    ev.reminders = s.store.default_reminders();
                }
                ids.push(s.store.add_event(ev)?);
            }
        }
    }
    Ok(ids)
}

/// Take the invitation's meeting out of the calendars: a whole series, or only the occurrences
/// it names (each also cancelled in its series). Returns how many events went.
fn remove_meeting(s: &mut Session, inv: &ibercorreo_ical::Invite) -> Result<usize> {
    let mut removed = 0usize;
    for ie in &inv.events {
        let ids: Vec<EventId> = s
            .store
            .events()
            .iter()
            .filter(|e| e.uid == ie.uid && (ie.recurrence_id.is_none() || e.recurrence_id == ie.recurrence_id))
            .map(|e| e.id)
            .collect();
        for id in ids {
            s.store.remove_event(id)?;
            removed = removed.saturating_add(1);
        }
        if let Some(day) = ie.recurrence_id {
            let series = s.store.events().iter().find(|e| e.uid == ie.uid && e.recurrence_id.is_none() && e.rrule.is_some()).map(|e| e.id);
            if let Some(id) = series {
                let e = s.store.event_mut(id)?;
                if !e.exdates.contains(&day) && e.exdates.len() < 1_000 {
                    e.exdates.push(day);
                    removed = removed.saturating_add(1);
                }
            }
        }
    }
    s.fix_selection();
    Ok(removed)
}

/// Write an iTIP message about `event` to its attendees: into the Outbox (`send`) or Drafts (`edit`).
fn meeting_message(s: &mut Session, p: &Value, event: &Event, method: &str, account: AccountId) -> Result<MessageId> {
    let mode = match str_param(p, "send")?.map(|r| r.trim().to_ascii_lowercase()) {
        None => "send".to_string(),
        Some(r) if matches!(r.as_str(), "send" | "edit") => r,
        Some(r) => return Err(Error::invalid("send", format!("{r:?}: use send or edit"))),
    };
    let me = the_user(s, account);
    let mut m = Message::new(MessageId(0), s.store.folder_by_role(account, if mode == "send" { FolderRole::Outbox } else { FolderRole::Drafts })?);
    m.from = Some(me.clone());
    m.to = event.attendees.iter().map(|a| Address::new(a.name.as_deref(), &a.email)).collect::<Result<Vec<_>>>()?;
    let prefix = if method == "CANCEL" {
        "Cancelled"
    } else if event.sequence > 0 {
        "Updated invitation"
    } else {
        "Invitation"
    };
    m.set_subject(&format!("{prefix}: {}", event.summary));
    let when = event.when.in_zone(event.zone().as_ref(), s.zone());
    let (start, end) = match when {
        When::AllDay { start, end } => (start.to_string(), end.to_string()),
        When::Timed { start, end, .. } => (start.to_string(), end.to_string()),
    };
    let mut body = format!("{}\n{start} – {end}\n", event.summary);
    if !event.location.is_empty() {
        body.push_str(&format!("{}\n", event.location));
    }
    let invite = Some(ibercorreo_ical::itip(event, method, s.now())?);
    m.set_content(Arc::new(Content { body, rich: None, invite, ..Content::default() }));
    m.seen = true;
    m.date = Some(s.now());
    let mid = s.store.add_message(m)?;
    // Proves it can be written before it waits in the Outbox.
    render(s, mid)?;
    if mode == "edit" {
        s.folder = s.store.message(mid)?.folder;
        s.message = Some(mid);
        s.view = View::Mail;
    }
    Ok(mid)
}

fn event_invite(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let account = match u32_param(p, "account")? {
        Some(a) => s.store.account(AccountId(a))?.id,
        None => s.current_account(),
    };
    let me = the_user(s, account);
    let wanted = Address::parse_list(required_str(p, "attendees")?)?;
    let e = s.store.event(id)?;
    if e.recurrence_id.is_some() {
        return Err(Error::invalid("event", "invite to the whole series, not to one changed occurrence"));
    }
    if e.organizer.as_deref().is_some_and(|o| !o.eq_ignore_ascii_case(&me.email)) {
        return Err(Error::invalid("event", "this meeting is organised from another address; send the invitation from that account"));
    }
    if e.remote.is_some() && e.organizer.is_none() {
        return Err(Error::invalid(
            "event",
            "this appointment came from a server calendar and may already have attendees there; create the meeting here instead",
        ));
    }
    let mut attendees = e.attendees.clone();
    let mut added = 0usize;
    for a in wanted {
        if a.email.eq_ignore_ascii_case(&me.email) || attendees.iter().any(|x| x.email.eq_ignore_ascii_case(&a.email)) {
            continue;
        }
        attendees.push(ibercorreo_core::calendar::Attendee { email: a.email.clone(), name: a.name.clone(), status: "NEEDS-ACTION".into() });
        added = added.saturating_add(1);
    }
    if attendees.is_empty() {
        return Err(Error::invalid("attendees", "name at least one address other than your own"));
    }
    if attendees.len() > ibercorreo_core::calendar::MAX_ATTENDEES {
        return Err(Error::invalid("attendees", format!("at most {} people", ibercorreo_core::calendar::MAX_ATTENDEES)));
    }
    let resend = !e.attendees.is_empty();
    let mut meeting = e.clone();
    meeting.attendees = attendees;
    meeting.organizer = Some(me.email.clone());
    meeting.sequence = if resend { meeting.sequence.saturating_add(1) } else { 0 };
    let mid = meeting_message(s, p, &meeting, "REQUEST", account)?;
    *s.store.event_mut(id)? = meeting;
    s.status = format!("Invitation to {} people: sent at the next sync", s.store.event(id)?.attendees.len());
    Ok(json!({ "id": id.0, "message": mid.0, "added": added, "attendees": s.store.event(id)?.attendees.len() }))
}

fn event_cancel_meeting(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let account = s.current_account();
    let mut meeting = s.store.event(id)?.clone();
    let me = the_user(s, account);
    if meeting.attendees.is_empty() || !meeting.organizer.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&me.email)) {
        return Err(Error::invalid("event", "this is not a meeting organised from the open account; use event.delete"));
    }
    meeting.sequence = meeting.sequence.saturating_add(1);
    let mid = meeting_message(s, p, &meeting, "CANCEL", account)?;
    s.store.remove_event(id)?;
    s.fix_selection();
    s.status = "Meeting cancelled: the attendees are told at the next sync".into();
    Ok(json!({ "id": id.0, "message": mid.0 }))
}

fn event_uninvite(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let account = s.current_account();
    let me = the_user(s, account);
    let who = required_str(p, "attendee")?.trim().to_ascii_lowercase();
    let e = s.store.event(id)?;
    if !e.organizer.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&me.email)) {
        return Err(Error::invalid("event", "this is not a meeting organised from the open account"));
    }
    let Some(gone) = e.attendees.iter().find(|a| a.email.eq_ignore_ascii_case(&who)).cloned() else {
        return Err(Error::invalid("attendee", format!("{who} is not invited to this meeting")));
    };
    // The person who goes gets the cancellation; the meeting itself carries on without them.
    let mut told = e.clone();
    told.attendees = vec![gone];
    told.sequence = told.sequence.saturating_add(1);
    let mid = meeting_message(s, p, &told, "CANCEL", account)?;
    let e = s.store.event_mut(id)?;
    e.attendees.retain(|a| !a.email.eq_ignore_ascii_case(&who));
    if e.attendees.is_empty() {
        e.organizer = None;
        e.sequence = 0;
    }
    s.status = format!("{who} is told the meeting is cancelled for them at the next sync");
    Ok(json!({ "id": id.0, "message": mid.0, "attendees": s.store.event(id)?.attendees.len() }))
}

/// Set the attendees' answers in `inv` (a `REPLY`) on the meetings here that this account
/// organises. Only the answer of the person who sent the message counts: the ATTENDEE line in
/// the text is not proof of who wrote it (RFC 6047 §3), so a reply for anyone else is ignored.
/// Returns how many answers changed.
fn apply_reply(s: &mut Session, inv: &ibercorreo_ical::Invite, sender: Option<&str>) -> Result<usize> {
    let Some(sender) = sender else { return Ok(0) };
    let mut changed = 0usize;
    for ie in &inv.events {
        let target = s.store.events().iter().find(|e| e.uid == ie.uid && e.recurrence_id.is_none() && e.organizer.is_some()).map(|e| e.id);
        let Some(target) = target else { continue };
        let e = s.store.event_mut(target)?;
        for who in inv.attendees.iter().filter(|a| a.email.eq_ignore_ascii_case(sender)) {
            let Some(status) = who.status.as_deref().filter(|st| matches!(*st, "ACCEPTED" | "TENTATIVE" | "DECLINED")) else { continue };
            if let Some(a) = e.attendees.iter_mut().find(|a| a.email.eq_ignore_ascii_case(&who.email))
                && a.status != status
            {
                a.status = status.to_string();
                changed = changed.saturating_add(1);
            }
        }
    }
    Ok(changed)
}

fn invite_apply_reply(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, _, inv) = message_invite(s, p)?;
    if inv.method != "REPLY" {
        return Err(Error::invalid("message", format!("a {} message is not an answer to an invitation", inv.method)));
    }
    let sender = s.store.message(id)?.from.as_ref().map(|a| a.email.clone());
    let changed = apply_reply(s, &inv, sender.as_deref())?;
    s.status = if changed > 0 {
        format!("{changed} answers recorded on the meeting")
    } else {
        "No meeting here is waiting for an answer from that sender".into()
    };
    Ok(json!({ "id": id.0, "changed": changed }))
}

/// An attendee proposes another time for the meeting an invitation announces (`METHOD:COUNTER`).
fn invite_propose(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, text, inv) = message_invite(s, p)?;
    if inv.method != "REQUEST" {
        return Err(Error::invalid("invitation", format!("a {} message holds no meeting to propose a time for", inv.method)));
    }
    let reply = match str_param(p, "reply")?.map(|r| r.trim().to_ascii_lowercase()) {
        None => "send".to_string(),
        Some(r) if matches!(r.as_str(), "send" | "edit") => r,
        Some(r) => return Err(Error::invalid("reply", format!("{r:?}: use send or edit"))),
    };
    let account = account_of_message(s, id)?;
    let me = the_user(s, account);
    let org = inv
        .organizer
        .as_ref()
        .filter(|o| !o.email.eq_ignore_ascii_case(&me.email))
        .ok_or_else(|| Error::invalid("invitation", "there is no organizer to propose a time to"))?;
    let first = inv.events.first().ok_or_else(|| Error::invalid("invitation", "it holds no meeting that can be read"))?;
    if inv.events.len() > 1 || first.rrule.is_some() {
        return Err(Error::invalid("invitation", "propose a time for one meeting, not for a series"));
    }
    let ibercorreo_core::calendar::When::Timed { start, end, .. } = first.when else {
        return Err(Error::invalid("invitation", "an all-day meeting has no time to change"));
    };
    let at = required_str(p, "at")?;
    let Some((date, Some((h, m)))) = s.date_style.parse(at) else {
        return Err(Error::invalid("at", "write the date and the time, like 2026-12-29T16:00"));
    };
    let proposed = s.zone().to_utc(DateTime::new(date, h, m, 0)?);
    if proposed <= s.now() {
        return Err(Error::invalid("at", "that time has passed: choose a later one"));
    }
    let minutes = match u64_param(p, "minutes")? {
        Some(0) | None => (end.to_unix().saturating_sub(start.to_unix()) / 60).max(1),
        Some(m) if m <= 24 * 60 => m.try_into().map_err(|_| Error::invalid("minutes", "too many"))?,
        Some(_) => return Err(Error::invalid("minutes", "from 1 minute to a day")),
    };
    let proposed_end = DateTime::from_unix(proposed.to_unix().saturating_add(minutes.saturating_mul(60)))?;
    let comment = ibercorreo_core::clamp_text(str_param(p, "comment")?.unwrap_or(""), ibercorreo_core::MAX_FIELD_LEN).to_string();
    let mut m = Message::new(MessageId(0), s.store.folder_by_role(account, if reply == "send" { FolderRole::Outbox } else { FolderRole::Drafts })?);
    m.from = Some(me.clone());
    m.to = vec![Address::new(org.name.as_deref(), &org.email)?];
    m.set_subject(&format!("New time proposed: {}", first.summary));
    let local = s.zone().from_utc(proposed);
    let body = if comment.is_empty() { format!("{}\n{}\n", first.summary, s.date_style.date_time(local)) } else { comment.clone() };
    let invite = Some(ibercorreo_ical::counter(&text, &me, &comment, proposed, proposed_end, s.now())?);
    m.set_content(Arc::new(Content { body, rich: None, invite, ..Content::default() }));
    m.seen = true;
    m.date = Some(s.now());
    let mid = s.store.add_message(m)?;
    render(s, mid)?;
    if reply == "edit" {
        s.folder = s.store.message(mid)?.folder;
        s.message = Some(mid);
        s.view = View::Mail;
        s.status = "Edit the proposal, then send it".into();
    } else {
        s.status = "New time proposed: it is sent at the next sync".into();
    }
    Ok(json!({ "id": id.0, "proposal": mid.0, "queued": reply == "send", "start": format!("{proposed}Z"), "end": format!("{proposed_end}Z") }))
}

/// The organizer takes an attendee's proposed time: the meeting moves and everyone is told.
fn invite_accept_counter(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, _, inv) = message_invite(s, p)?;
    if inv.method != "COUNTER" {
        return Err(Error::invalid("message", format!("a {} message does not propose a new time", inv.method)));
    }
    let sender = s.store.message(id)?.from.as_ref().map(|a| a.email.clone()).ok_or_else(|| Error::invalid("message", "it has no sender"))?;
    let account = account_of_message(s, id)?;
    let me = the_user(s, account);
    let proposed = inv.events.first().ok_or_else(|| Error::invalid("invitation", "it holds no meeting that can be read"))?;
    let target = s
        .store
        .events()
        .iter()
        .find(|e| e.uid == proposed.uid && e.recurrence_id.is_none() && e.organizer.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&me.email)))
        .map(|e| e.id)
        .ok_or_else(|| Error::invalid("invitation", "no meeting that you organise matches it"))?;
    let e = s.store.event(target)?;
    if !e.attendees.iter().any(|a| a.email.eq_ignore_ascii_case(&sender)) {
        return Err(Error::invalid("invitation", "only a person invited to the meeting can propose a new time"));
    }
    if e.rrule.is_some() {
        return Err(Error::invalid("invitation", "a series is changed by hand, not from a proposal"));
    }
    let ibercorreo_core::calendar::When::Timed { .. } = proposed.when else {
        return Err(Error::invalid("invitation", "the proposal holds no time"));
    };
    let mut meeting = e.clone();
    meeting.when = proposed.when;
    meeting.tzid = proposed.tzid.clone();
    meeting.sequence = meeting.sequence.saturating_add(1);
    // Everyone answers again for the new time.
    for a in &mut meeting.attendees {
        a.status = "NEEDS-ACTION".into();
    }
    let mid = meeting_message(s, p, &meeting, "REQUEST", account)?;
    *s.store.event_mut(target)? = meeting;
    s.status = "The meeting moved to the proposed time: the update is sent at the next sync".into();
    Ok(json!({ "id": id.0, "event": target.0, "message": mid.0 }))
}

fn invite_respond(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, text, inv) = message_invite(s, p)?;
    let (status, verb) = match required_str(p, "response")?.trim().to_ascii_lowercase().as_str() {
        "accept" | "accepted" => ("ACCEPTED", "Accepted"),
        "tentative" | "maybe" => ("TENTATIVE", "Tentative"),
        "decline" | "declined" => ("DECLINED", "Declined"),
        other => return Err(Error::invalid("response", format!("{other:?}: use accept, tentative or decline"))),
    };
    let reply = match str_param(p, "reply")?.map(|r| r.trim().to_ascii_lowercase()) {
        None => "send".to_string(),
        Some(r) if matches!(r.as_str(), "send" | "edit" | "none") => r,
        Some(r) => return Err(Error::invalid("reply", format!("{r:?}: use send, edit or none"))),
    };
    let comment = ibercorreo_core::clamp_text(str_param(p, "comment")?.unwrap_or(""), ibercorreo_core::MAX_FIELD_LEN).to_string();
    match inv.method.as_str() {
        "REQUEST" | "PUBLISH" => {}
        "CANCEL" => return Err(Error::invalid("invitation", "the meeting was cancelled; remove it from the calendar instead")),
        other => return Err(Error::invalid("invitation", format!("a {other} message is not an invitation to answer"))),
    }
    let calendar = u32_param(p, "calendar")?;
    let (events, removed) = if status == "DECLINED" { (Vec::new(), remove_meeting(s, &inv)?) } else { (add_meeting(s, &inv, calendar)?, 0) };
    let account = account_of_message(s, id)?;
    let me = the_user(s, account);
    // A published event (no organizer to tell), or one this account organises, gets no answer.
    let organizer = inv.organizer.as_ref().filter(|o| inv.method == "REQUEST" && !o.email.eq_ignore_ascii_case(&me.email));
    let mut answer = None;
    if let (Some(org), false) = (organizer, reply == "none") {
        let mut m =
            Message::new(MessageId(0), s.store.folder_by_role(account, if reply == "send" { FolderRole::Outbox } else { FolderRole::Drafts })?);
        m.from = Some(me.clone());
        m.to = vec![Address::new(org.name.as_deref(), &org.email)?];
        let summary = inv.events.first().map(|e| e.summary.as_str()).unwrap_or("");
        m.set_subject(&format!("{verb}: {summary}"));
        let invite = Some(ibercorreo_ical::reply(&text, &me, status, &comment, s.now())?);
        m.set_content(Arc::new(Content { body: comment.clone(), rich: None, invite, ..Content::default() }));
        m.seen = true;
        m.date = Some(s.now());
        let mid = s.store.add_message(m)?;
        // Proves it can be written before it waits in the Outbox.
        render(s, mid)?;
        if reply == "edit" {
            s.folder = s.store.message(mid)?.folder;
            s.message = Some(mid);
            s.view = View::Mail;
        }
        answer = Some(mid);
    }
    for e in &events {
        s.store.event_mut(*e)?.tentative = status == "TENTATIVE";
    }
    s.status = match (answer, reply.as_str()) {
        (Some(_), "send") => format!("{verb}: the answer is sent at the next sync"),
        (Some(_), _) => format!("{verb}: edit the answer, then send it"),
        _ => verb.to_string(),
    };
    Ok(json!({
        "id": id.0, "response": status, "events": events.iter().map(|e| e.0).collect::<Vec<_>>(), "removed": removed,
        "reply": answer.map(|m| m.0), "queued": answer.is_some() && reply == "send",
    }))
}

fn invite_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, _, inv) = message_invite(s, p)?;
    if inv.method == "REPLY" {
        return Err(Error::invalid("invitation", "a reply does not change the meeting here"));
    }
    let removed = remove_meeting(s, &inv)?;
    s.status = if removed == 0 { "The meeting was not in the calendar".into() } else { "Removed from the calendar".into() };
    Ok(json!({ "id": id.0, "removed": removed }))
}

// ---- calendar ----

fn calendar_goto(s: &mut Session, p: &Value) -> Result<Value> {
    let d = required_str(p, "date")?;
    s.day = if d.eq_ignore_ascii_case("today") { s.today() } else { Date::parse(d)? };
    s.view = View::Calendar;
    Ok(calendar_state(s))
}

fn shift_month(s: &mut Session, delta: i32) -> Result<Value> {
    s.day = s.day.add_months(delta)?;
    Ok(calendar_state(s))
}

/// What the calendar shows: its day, mode and first and last date.
fn calendar_state(s: &Session) -> Value {
    let (from, to) = s.calendar_range();
    json!({ "date": s.day.to_string(), "mode": s.calendar_mode.id(), "from": from.to_string(), "to": to.to_string() })
}

/// Show or choose the zone the calendar and mail times are shown in.
fn time_zone(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(z) = str_param(p, "zone")? {
        s.store.time_zone = if z.eq_ignore_ascii_case("system") {
            None
        } else {
            let zone = Zone::named(z).ok_or_else(|| Error::not_found("time zone", ibercorreo_core::clamp_text(z, 64)))?;
            Some(zone.name().to_string())
        };
    }
    // The session follows the store after the command; say what it will be.
    let zone = s.store.time_zone.as_deref().and_then(Zone::named).unwrap_or_else(|| s.system_zone().clone());
    Ok(json!({
        "zone": zone.name(),
        "offset": zone.offset_label(s.now()),
        "system": s.system_zone().name(),
        "followsSystem": s.store.time_zone.is_none(),
    }))
}

/// Tinta: a second column of hours beside the day and week views (`Store::second_zone`).
fn second_time_zone(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(z) = str_param(p, "zone")? {
        s.store.second_zone = if z.eq_ignore_ascii_case("none") {
            None
        } else {
            let zone = Zone::named(z).ok_or_else(|| Error::not_found("time zone", ibercorreo_core::clamp_text(z, 64)))?;
            Some(zone.name().to_string())
        };
        s.status = "Second time zone changed".into();
    }
    let zone = s.store.second_zone.as_deref().and_then(Zone::named);
    Ok(json!({ "zone": zone.as_ref().map(Zone::name), "offset": zone.as_ref().map(|z| z.offset_label(s.now())) }))
}

const WEEKDAY_NAMES: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

/// A weekday by its English name or its first two or more letters (`mo`, `mon`, `Monday`): 0 for
/// Monday … 6 for Sunday.
fn weekday_named(key: &'static str, v: &str) -> Result<u8> {
    let v = v.trim().to_ascii_lowercase();
    (v.len() >= 2)
        .then(|| WEEKDAY_NAMES.iter().position(|n| n.starts_with(v.as_str())))
        .flatten()
        .and_then(|i| u8::try_from(i).ok())
        .ok_or_else(|| Error::invalid(key, format!("a weekday (monday … sunday, or mon … sun), not {}", ibercorreo_core::clamp_text(&v, 16))))
}

fn is_default(v: &Value) -> bool {
    v.as_str().is_some_and(|v| v.trim().eq_ignore_ascii_case("default"))
}

/// Tinta: the working days and the first day of the week (`Store::work_days`, `week_start`), as
/// Outlook's Options › Calendar › Work time.
fn work_week(s: &mut Session, p: &Value) -> Result<Value> {
    // Both are read before either is kept, so a wrong one changes nothing.
    let days: Option<Option<u8>> = match p.get("days") {
        None | Some(Value::Null) => None,
        Some(v) if is_default(v) => Some(None),
        Some(Value::Array(list)) => {
            if list.len() > 7 {
                return Err(Error::invalid("days", "at most the seven days of the week"));
            }
            let mut bits = 0u8;
            for d in list {
                let name = d.as_str().ok_or_else(|| Error::invalid("days", "each day is a weekday name, such as \"mon\""))?;
                bits |= 1 << weekday_named("days", name)?;
            }
            if bits == 0 {
                return Err(Error::invalid("days", "name at least one working day"));
            }
            Some(Some(bits))
        }
        Some(_) => return Err(Error::invalid("days", "a list of weekday names, such as [\"mon\", \"tue\"], or \"default\"")),
    };
    let first: Option<Option<u8>> = match p.get("firstDay") {
        None | Some(Value::Null) => None,
        Some(v) if is_default(v) => Some(None),
        Some(Value::String(v)) => Some(Some(weekday_named("firstDay", v)?)),
        Some(_) => return Err(Error::invalid("firstDay", "a weekday name, such as \"sunday\", or \"default\"")),
    };
    if let Some(d) = days {
        s.store.work_days = d;
    }
    if let Some(f) = first {
        s.store.week_start = f;
    }
    if days.is_some() || first.is_some() {
        s.status = "Work week changed".into();
    }
    let days: Vec<&str> = (0..7u8).filter(|d| s.store.is_work_day(*d)).filter_map(|d| WEEKDAY_NAMES.get(usize::from(d)).copied()).collect();
    let first = WEEKDAY_NAMES.get(usize::from(s.store.week_start())).copied().unwrap_or("monday");
    Ok(json!({ "days": days, "firstDay": first, "default": s.store.work_days.is_none() && s.store.week_start.is_none() }))
}

/// `HH:MM` as minutes after midnight, `24:00` included.
fn clock_minutes(key: &'static str, v: &str) -> Result<u16> {
    let bad = || Error::invalid(key, format!("a time of day as HH:MM, 00:00 to 24:00, not {}", ibercorreo_core::clamp_text(v, 16)));
    let (h, m) = v.trim().split_once(':').ok_or_else(bad)?;
    let (h, m) = (h.parse::<u16>().map_err(|_| bad())?, m.parse::<u16>().map_err(|_| bad())?);
    if m > 59 || h > 24 || (h == 24 && m > 0) {
        return Err(bad());
    }
    Ok(h * 60 + m)
}

fn clock(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Tinta: the reminder new appointments get (`Store::default_reminders`).
fn default_reminder(s: &mut Session, p: &Value) -> Result<Value> {
    if matches!(p.get("reminder"), Some(Value::String(v)) if v.trim().eq_ignore_ascii_case("default")) {
        s.store.default_reminder = None;
        s.status = "Default reminder changed".into();
    } else if let Some(r) = reminder_param(p)? {
        s.store.default_reminder = Some(r);
        s.status = "Default reminder changed".into();
    }
    Ok(json!({ "reminders": s.store.default_reminders(), "default": s.store.default_reminder.is_none() }))
}

/// Tinta: the working day in the calendar (`Store::work_hours`), as Outlook's "Work time".
fn work_hours(s: &mut Session, p: &Value) -> Result<Value> {
    let start = str_param(p, "start")?;
    let end = str_param(p, "end")?;
    if start.is_some_and(|v| v.trim().eq_ignore_ascii_case("default")) {
        s.store.work_hours = None;
    } else if start.is_some() || end.is_some() {
        let (old_start, old_end) = s.store.work_hours();
        let start = start.map(|v| clock_minutes("start", v)).transpose()?.unwrap_or(old_start);
        let end = end.map(|v| clock_minutes("end", v)).transpose()?.unwrap_or(old_end);
        if start >= end {
            return Err(Error::invalid("end", format!("the working day must end after it starts ({} – {})", clock(start), clock(end))));
        }
        s.store.work_hours = Some((start, end));
        s.status = "Work hours changed".into();
    }
    let (start, end) = s.store.work_hours();
    Ok(json!({ "start": clock(start), "end": clock(end), "default": s.store.work_hours.is_none() }))
}

/// Show or choose the interface language. The front end decides which languages it can show and
/// falls back to the computer's for a code it has no translation for; here a code is only checked
/// for shape and reduced to its primary subtag (`uk-UA`, `uk_UA.UTF-8` → `uk`).
/// Tinta: how many months of mail are downloaded whole (`Store::full_months`).
fn full_mail(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(m) = u64_param(p, "months")? {
        let m = u32::try_from(m).ok().filter(|m| *m <= 120).ok_or_else(|| Error::invalid("months", "from 0 (all mail whole) to 120"))?;
        s.store.full_months = (m > 0).then_some(m);
        s.status =
            if m == 0 { "All mail is downloaded whole".into() } else { "Older mail is downloaded as its header, and its text when opened".into() };
    }
    if let Some(k) = u64_param(p, "maxKb")? {
        let k = u32::try_from(k)
            .ok()
            .filter(|k| *k <= ibercorreo_store::MAX_WHOLE_KB)
            .ok_or_else(|| Error::invalid("maxKb", format!("from 0 (no limit) to {} kilobytes", ibercorreo_store::MAX_WHOLE_KB)))?;
        s.store.whole_max_kb = (k > 0).then_some(k);
        s.status = if k == 0 {
            "Big messages are downloaded whole".into()
        } else {
            "Big messages are downloaded as their header, and their text when opened".into()
        };
    }
    let months = s.store.full_months.unwrap_or(0);
    Ok(json!({ "months": months, "since": s.full_since().map(|d| d.to_string()), "maxKb": s.store.whole_max_kb.unwrap_or(0) }))
}

/// Tinta: ask for the text of a message that came as its header only.
fn message_download(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let m = s.store.message(id)?;
    if !m.partial {
        return Ok(json!({ "id": id.0, "requested": false, "note": "the whole message is already here" }));
    }
    if m.remote.is_none() {
        return Err(Error::invalid("id", "the message is not on a server"));
    }
    s.bodies_wanted.insert(id);
    s.sync_requested = true;
    s.status = "Downloading the message…".into();
    Ok(json!({ "id": id.0, "requested": true }))
}

/// How long a letter waits after Send so it can be taken back (`Store::undo_send`).
fn undo_send_setting(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(n) = u64_param(p, "seconds")? {
        let n = u8::try_from(n)
            .ok()
            .filter(|n| *n <= ibercorreo_store::MAX_UNDO_SEND)
            .ok_or_else(|| Error::invalid("seconds", format!("from 0 (off) to {}", ibercorreo_store::MAX_UNDO_SEND)))?;
        s.store.undo_send = (n > 0).then_some(n);
    }
    let seconds = s.store.undo_send_seconds();
    s.status = if seconds == 0 {
        "Undo send is off: a letter is sent at once".into()
    } else {
        "Undo send is on: a letter waits a few seconds before it is sent".to_string()
    };
    Ok(json!({ "seconds": seconds }))
}

/// How often the window sends and receives on its own (`Store::sync_minutes`).
fn sync_interval(s: &mut Session, p: &Value) -> Result<Value> {
    use ibercorreo_store::{DEFAULT_SYNC_MINUTES, MAX_SYNC_MINUTES};
    match p.get("minutes") {
        None | Some(Value::Null) => {}
        Some(Value::String(v)) if v.trim().eq_ignore_ascii_case("default") => s.store.sync_minutes = None,
        Some(_) => {
            let m = u64_param(p, "minutes")?.unwrap_or(u64::from(DEFAULT_SYNC_MINUTES));
            let m = u32::try_from(m)
                .ok()
                .filter(|m| *m <= MAX_SYNC_MINUTES)
                .ok_or_else(|| Error::invalid("minutes", format!("from 0 (only by hand) to {MAX_SYNC_MINUTES} (once a day)")))?;
            s.store.sync_minutes = Some(m);
        }
    }
    let minutes = s.store.sync_minutes();
    s.status = match minutes {
        0 => "Send/Receive only at start, by hand (F9) and when new mail is pushed".to_string(),
        1 => "Send/Receive every minute".to_string(),
        m => format!("Send/Receive every {m} minutes"),
    };
    Ok(json!({ "minutes": minutes, "default": s.store.sync_minutes.is_none() }))
}

fn language(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(l) = str_param(p, "language")? {
        let l = l.trim();
        s.store.language = if l.eq_ignore_ascii_case("auto") || l.eq_ignore_ascii_case("system") || l.is_empty() {
            None
        } else {
            let primary = l.split(['-', '_', '.', '@']).next().unwrap_or_default().to_ascii_lowercase();
            if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
                return Err(Error::invalid("language", format!("not a language code: {}", ibercorreo_core::clamp_text(l, 32))));
            }
            Some(primary)
        };
    }
    Ok(json!({ "language": s.store.language.as_deref().unwrap_or("auto"), "followsSystem": s.store.language.is_none() }))
}

/// The colour theme and light or dark: saved with the person's other choices, not undone.
fn theme(s: &mut Session, p: &Value) -> Result<Value> {
    use ibercorreo_store::THEMES;
    let before = (s.store.theme.clone(), s.store.appearance.clone());
    if let Some(t) = str_param(p, "theme")? {
        let t = t.trim().to_ascii_lowercase();
        let Some(id) = THEMES.iter().find(|id| **id == t) else {
            return Err(Error::invalid("theme", format!("one of {}", THEMES.join(", "))));
        };
        s.store.theme = (Some(id) != THEMES.first()).then(|| (*id).to_string());
    }
    if let Some(m) = str_param(p, "mode")? {
        s.store.appearance = match m.trim().to_ascii_lowercase().as_str() {
            "light" => Some("light".to_string()),
            "dark" => Some("dark".to_string()),
            "system" | "auto" | "" => None,
            _ => return Err(Error::invalid("mode", "light, dark or system")),
        };
    }
    if (s.store.theme.clone(), s.store.appearance.clone()) != before {
        s.dirty = true;
    }
    Ok(json!({
        "theme": s.store.theme.as_deref().unwrap_or(THEMES.first().copied().unwrap_or_default()),
        "mode": s.store.appearance.as_deref().unwrap_or("system"),
        "themes": THEMES,
    }))
}

/// What is folded shut in the folder pane (`keys`, as the window names them); saved, not undone.
fn folded(s: &mut Session, p: &Value) -> Result<Value> {
    use ibercorreo_store::{MAX_FOLDED, MAX_FOLDED_LEN};
    if let Some(v) = p.get("keys").filter(|v| !v.is_null()) {
        let list = v.as_array().ok_or_else(|| Error::invalid("keys", "a list of names"))?;
        if list.len() > MAX_FOLDED {
            return Err(Error::invalid("keys", format!("at most {MAX_FOLDED}")));
        }
        let mut keys = Vec::with_capacity(list.len());
        for k in list {
            match k.as_str() {
                Some(k) if !k.is_empty() && k.len() <= MAX_FOLDED_LEN => keys.push(k.to_string()),
                _ => return Err(Error::invalid("keys", format!("names of 1 to {MAX_FOLDED_LEN} bytes"))),
            }
        }
        keys.sort();
        keys.dedup();
        if s.store.folded.as_ref() != Some(&keys) {
            s.store.folded = Some(keys);
            s.dirty = true;
        }
    }
    Ok(json!({ "keys": s.store.folded, "kept": s.store.folded.is_some() }))
}

/// The interface's size (`percent`, a `step` of 10, or `reset`); saved, not undone.
fn zoom(s: &mut Session, p: &Value) -> Result<Value> {
    use ibercorreo_store::{DEFAULT_ZOOM, ZOOM_RANGE};
    let (lo, hi) = (*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
    let before = s.store.zoom;
    let mut size = s.store.zoom();
    if bool_param(p, "reset")?.unwrap_or(false) {
        size = DEFAULT_ZOOM;
    }
    if let Some(v) = p.get("percent").filter(|v| !v.is_null()) {
        let n = v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().trim_end_matches('%').trim().parse().ok()));
        match n {
            Some(n) if n.is_finite() && n >= f64::from(lo) && n <= f64::from(hi) => size = n.round() as u16,
            _ => return Err(Error::invalid("percent", format!("a number from {lo} to {hi}"))),
        }
    }
    if let Some(v) = p.get("step").filter(|v| !v.is_null()) {
        let step = v.as_i64().ok_or_else(|| Error::invalid("step", "1 or -1"))?;
        // Round to the tens first, so a step from 115 lands on 120 or 110.
        let tens = (i64::from(size) + 5) / 10 * 10;
        let next = tens.saturating_add(step.signum().saturating_mul(10)).clamp(i64::from(lo), i64::from(hi));
        size = u16::try_from(next).unwrap_or(DEFAULT_ZOOM);
    }
    s.store.zoom = (size != DEFAULT_ZOOM).then_some(size);
    if s.store.zoom != before {
        s.dirty = true;
    }
    Ok(json!({ "percent": size, "default": DEFAULT_ZOOM, "min": lo, "max": hi }))
}

/// The panes that can be hidden.
enum Pane {
    Folders,
    MyDay,
}

/// Shows or hides a pane (`visible`), or turns it over; saved, not undone.
fn toggle_pane(s: &mut Session, p: &Value, pane: Pane) -> Result<Value> {
    let hidden = match pane {
        Pane::Folders => &mut s.store.hide_folder_pane,
        Pane::MyDay => &mut s.store.hide_my_day,
    };
    let was = *hidden;
    *hidden = match bool_param(p, "visible")? {
        Some(v) => !v,
        None => !was,
    };
    let visible = !*hidden;
    if *hidden != was {
        s.dirty = true;
    }
    Ok(json!({ "visible": visible }))
}

/// Tinta Office: whether error reports may be sent. The desktop app asks at the first start and
/// sends; this keeps the answer with the person's other choices in the store.
/// Tinta Office: the window opens What's new (`ibercorreo_ui_egui::tinta_whats_new`) on its next frame.
fn whats_new(s: &mut Session, _: &Value) -> Result<Value> {
    s.whats_new_requested = true;
    Ok(json!({"requested": true}))
}

/// Tinta Office: the window looks for a new version (`ibercorreo_ui_egui::tinta_updates`) on its next frame.
fn check_for_updates(s: &mut Session, _: &Value) -> Result<Value> {
    s.update_check_requested = true;
    Ok(json!({"requested": true}))
}

fn update_check(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(v) = bool_param(p, "value")?
        && v != s.store.updates.at_start
    {
        s.store.updates.at_start = v;
        s.dirty = true;
    }
    Ok(json!({ "value": s.store.updates.at_start }))
}

fn error_reports(s: &mut Session, p: &Value) -> Result<Value> {
    let value = bool_param(p, "value")?;
    let forget = bool_param(p, "forget")?.unwrap_or(false);
    let r = &mut s.store.error_reports;
    let before = r.clone();
    if let Some(v) = value {
        r.consent = Some(v);
    }
    // The server deletes the old id's reports; later reports go under a new id.
    if forget && !r.install_id.is_empty() {
        r.forget_pending = Some(std::mem::take(&mut r.install_id));
    }
    let changed = *r != before;
    let out = json!({ "value": r.consent, "installId": r.install_id, "forgetPending": r.forget_pending.is_some() });
    if changed {
        s.dirty = true;
    }
    Ok(out)
}

/// One day, week or month forward (`delta` 1) or back (-1), as the calendar mode says.
fn shift_period(s: &mut Session, delta: i32) -> Result<Value> {
    s.day = match s.calendar_mode {
        CalendarMode::Day => s.day.add_days(i64::from(delta))?,
        CalendarMode::WorkWeek | CalendarMode::Week => s.day.add_days(i64::from(delta).saturating_mul(7))?,
        CalendarMode::Month => s.day.add_months(delta)?,
    };
    Ok(calendar_state(s))
}

fn set_calendar_mode(s: &mut Session, mode: CalendarMode) -> Result<Value> {
    s.calendar_mode = mode;
    s.view = View::Calendar;
    Ok(calendar_state(s))
}

/// The longest range `event.list` expands, in days.
const MAX_LIST_DAYS: i64 = 366;

fn event_list(s: &mut Session, p: &Value) -> Result<Value> {
    let date = |s: &Session, d: &str| if d.eq_ignore_ascii_case("today") { Ok(s.today()) } else { Date::parse(d) };
    let (from, to) = match (str_param(p, "from")?, str_param(p, "to")?) {
        (Some(f), _) if f.eq_ignore_ascii_case("view") => s.calendar_range(),
        (Some(f), Some(t)) => (date(s, f)?, date(s, t)?),
        (Some(_), None) | (None, Some(_)) => return Err(Error::invalid("params", "pass both from and to")),
        (None, None) => {
            let day = match str_param(p, "date")? {
                Some(d) => date(s, d)?,
                None => s.day,
            };
            (day, day)
        }
    };
    if to < from {
        return Err(Error::invalid("params", format!("to {to} is before from {from}")));
    }
    let days = to.day_number().saturating_sub(from.day_number()).saturating_add(1);
    if days > MAX_LIST_DAYS {
        return Err(Error::invalid("params", format!("{days} days is more than {MAX_LIST_DAYS}; list a shorter range")));
    }
    // A long event shows once, on the first listed day it touches.
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for n in 0..days {
        let day = from.add_days(n)?;
        for o in s.store.events_on(day, s.zone()) {
            if seen.insert((o.event.id, o.when.start_date())) {
                out.push(event_json(o.event, o.when));
            }
        }
    }
    Ok(Value::Array(out))
}

fn event_add(s: &mut Session, p: &Value) -> Result<Value> {
    let summary = required_str(p, "summary")?;
    let start = required_str(p, "start")?;
    let end = str_param(p, "end")?;
    let when = if start.contains('T') {
        // Times typed without `Z` are in the zone the calendar is shown in.
        let (st, utc) = DateTime::parse(start)?;
        let en = match end {
            Some(e) => DateTime::parse(e)?.0,
            None => {
                let next_hour = st.hour().saturating_add(1);
                if next_hour > 23 {
                    DateTime::new(st.date.add_days(1)?, 0, st.minute(), 0)?
                } else {
                    DateTime::new(st.date, next_hour, st.minute(), 0)?
                }
            }
        };
        When::timed(st, en, utc)?
    } else {
        let st = Date::parse(start)?;
        let en = match end {
            Some(e) => Date::parse(e)?,
            None => st.add_days(1)?,
        };
        When::all_day(st, en)?
    };
    let calendar = match u32_param(p, "calendar")? {
        Some(c) => s.store.calendar(c)?.id,
        None => s.store.calendars().first().map_or(0, |c| c.id),
    };
    let e = Event {
        id: EventId(0),
        calendar,
        uid: new_uid(s, when, summary),
        summary: ibercorreo_core::clamp_text(summary, ibercorreo_core::MAX_FIELD_LEN).to_string(),
        location: ibercorreo_core::clamp_text(str_param(p, "location")?.unwrap_or(""), ibercorreo_core::MAX_FIELD_LEN).to_string(),
        description: ibercorreo_core::clamp_text(str_param(p, "description")?.unwrap_or(""), ibercorreo_core::MAX_FIELD_LEN).to_string(),
        when,
        tzid: match when {
            When::Timed { utc: false, .. } if !s.zone().is_utc() => Some(s.zone().name().to_string()),
            _ => None,
        },
        rrule: repeat_param(p, when)?,
        exdates: Vec::new(),
        recurrence_id: None,
        // As Outlook: the default reminder (15 minutes unless chosen) for an appointment, none for an all-day event.
        reminders: match reminder_param(p)? {
            Some(r) => r,
            None if matches!(when, When::Timed { .. }) => s.store.default_reminders(),
            None => Vec::new(),
        },
        remote: None,
        attendees: Vec::new(),
        organizer: None,
        sequence: 0,
        tentative: false,
    };
    let id = s.store.add_event(e)?;
    s.event = Some(id);
    s.day = when.start_date();
    let e = s.store.event(id)?;
    Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())))
}

/// A UID unique enough to share a CalDAV calendar with other devices: the time it was made, the
/// store's next event number and a hash of them with the title, as RFC 5545 §3.8.4.7 suggests.
fn new_uid(s: &Session, when: When, summary: &str) -> String {
    use std::hash::{Hash, Hasher};
    let unix = s.now().to_unix();
    let seq = s.store.events().len();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (unix, seq, when.start_date().to_string(), summary).hash(&mut h);
    format!("{}-{unix}-{seq}-{:016x}@ibercorreo", when.start_date(), h.finish())
}

fn calendar_list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(
        s.store
            .calendars()
            .iter()
            .map(|c| {
                let shown = !s.store.hidden_calendars.contains(&c.id);
                json!({ "id": c.id, "name": c.name, "color": c.color, "server": c.remote.as_ref().map(|r| r.href.clone()), "shown": shown })
            })
            .collect(),
    ))
}

/// Show or hide calendars in the calendar views and My Day; saved, not undone.
fn calendar_show(s: &mut Session, p: &Value) -> Result<Value> {
    let before = s.store.hidden_calendars.clone();
    if bool_param(p, "all")?.unwrap_or(false) {
        s.store.hidden_calendars.clear();
    } else {
        let id = u64_param(p, "id")?.ok_or_else(|| Error::invalid("id", "a calendar"))?;
        let id = u32::try_from(id).map_err(|_| Error::invalid("id", "a calendar"))?;
        s.store.calendar(id)?;
        if bool_param(p, "only")?.unwrap_or(false) {
            s.store.hidden_calendars = s.store.calendars().iter().map(|c| c.id).filter(|c| *c != id).collect();
        } else {
            let shown = !s.store.hidden_calendars.contains(&id);
            if bool_param(p, "visible")?.unwrap_or(!shown) {
                s.store.hidden_calendars.retain(|c| *c != id);
            } else if shown {
                s.store.hidden_calendars.push(id);
            }
        }
    }
    s.store.hidden_calendars.sort_unstable();
    if s.store.hidden_calendars != before {
        s.dirty = true;
    }
    Ok(json!({ "hidden": s.store.hidden_calendars }))
}

fn event_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    if let Some(day) = str_param(p, "occurrence")? {
        // `day` is as the calendar shows it; EXDATE names the day in the event's own zone.
        let day = Date::parse(day)?;
        let zone = s.zone().clone();
        let e = s.store.event_mut(id)?;
        if e.rrule.is_none() {
            return Err(Error::invalid("occurrence", "the event does not repeat; delete it without occurrence"));
        }
        // The occurrence starting on `day`, or the one running through it.
        let Some((own, _)) = e.occurrences_in(day, day, &zone).into_iter().next() else {
            return Err(Error::invalid("occurrence", format!("the event has no occurrence on {day}")));
        };
        if e.exdates.len() >= 1_000 {
            return Err(Error::invalid("occurrence", "too many deleted occurrences; delete the series"));
        }
        let start = own.start_date();
        e.exdates.push(start);
        return Ok(json!({ "id": id.0, "deleted": start.to_string() }));
    }
    s.store.remove_event(id)?;
    s.fix_selection();
    Ok(json!({ "id": id.0, "deleted": true }))
}

fn import_ics(s: &mut Session, p: &Value) -> Result<Value> {
    let text = required_str(p, "text")?;
    let cal = u32_param(p, "calendar")?.unwrap_or(0);
    let r = s.store.import_ics(text, cal)?;
    s.status = format!("Imported {} new and {} updated events", r.added, r.updated);
    serde_json::to_value(&r).map_err(|e| Error::invalid("report", e.to_string()))
}

fn export_mbox(s: &mut Session, p: &Value) -> Result<Value> {
    let folder = folder_param(s, p, "folder")?.unwrap_or(s.folder);
    let (mbox, messages, failed) = crate::export::mbox(&s.store, folder)?;
    Ok(json!({ "mbox": mbox, "messages": messages, "failed": failed }))
}

fn export_ics(s: &mut Session, p: &Value) -> Result<Value> {
    let cal = u32_param(p, "calendar")?;
    if let Some(c) = cal {
        s.store.calendar(c)?;
    }
    Ok(Value::String(s.store.export_ics(cal)))
}

// ---- reminders ----

/// The reminders due now, as the reminder window lists them.
fn reminder_list(s: &mut Session, _: &Value) -> Result<Value> {
    let now = s.now();
    Ok(Value::Array(
        s.store
            .reminders_due(now, s.zone())
            .into_iter()
            .map(|d| {
                let mut v = event_json(d.event, d.when);
                if let Some(o) = v.as_object_mut() {
                    o.insert("minutesUntil".into(), json!((d.start_utc.to_unix() - now.to_unix()).div_euclid(60)));
                    o.insert("startUtc".into(), json!(format!("{}Z", d.start_utc)));
                }
                v
            })
            .collect(),
    ))
}

/// The due reminders `p` names: `id` and `start` (as `reminder.list` gives it), only `id`
/// (every due one of that event), or nothing (all of them).
fn chosen_reminders(s: &Session, p: &Value) -> Result<Vec<(String, DateTime)>> {
    let id = u64_param(p, "id")?.map(EventId);
    let start = str_param(p, "start")?
        .map(|t| if t.contains('T') { DateTime::parse(t).map(|(d, _)| d) } else { Date::parse(t).map(DateTime::midnight) })
        .transpose()?;
    let picked: Vec<(String, DateTime)> = s
        .store
        .reminders_due(s.now(), s.zone())
        .into_iter()
        .filter(|d| id.is_none_or(|id| d.event.id == id))
        .filter(|d| {
            start.is_none_or(|t| match d.when {
                When::Timed { start, .. } => start == t,
                When::AllDay { start, .. } => DateTime::midnight(start) == t,
            })
        })
        .map(|d| (d.event.uid.clone(), d.start_utc))
        .collect();
    if picked.is_empty() && (id.is_some() || start.is_some()) {
        return Err(Error::invalid("reminder", "no such reminder is due"));
    }
    Ok(picked)
}

fn reminder_dismiss(s: &mut Session, p: &Value) -> Result<Value> {
    let now = s.now();
    let picked = chosen_reminders(s, p)?;
    for (uid, start) in &picked {
        s.store.mark_reminder(uid, *start, None, now);
    }
    Ok(json!({ "dismissed": picked.len() }))
}

/// Longest snooze: a week.
const MAX_SNOOZE_MINUTES: u64 = 7 * 24 * 60;

fn reminder_snooze(s: &mut Session, p: &Value) -> Result<Value> {
    let minutes = u64_param(p, "minutes")?.unwrap_or(5);
    if minutes == 0 || minutes > MAX_SNOOZE_MINUTES {
        return Err(Error::invalid("minutes", format!("snooze for 1 to {MAX_SNOOZE_MINUTES} minutes")));
    }
    let now = s.now();
    // Provably small: at most a week of seconds.
    let until = DateTime::from_unix(now.to_unix().saturating_add(i64::try_from(minutes * 60).unwrap_or(0)))?;
    let picked = chosen_reminders(s, p)?;
    for (uid, start) in &picked {
        s.store.mark_reminder(uid, *start, Some(until), now);
    }
    Ok(json!({ "snoozed": picked.len(), "until": format!("{until}Z") }))
}

/// Minutes since 1970-01-01T00:00 of a wall-clock time (seconds dropped).
fn minutes_of(t: DateTime) -> i64 {
    t.to_unix().div_euclid(60)
}

/// Tinta: move or stretch an appointment, as dragging it does. `start` and `end` are times as the
/// calendar shows them; the event keeps its own zone (or UTC, or floating) and gets the same
/// instants in it.
/// Tinta: move an appointment (with the rest of its series) to another calendar: a copy is added
/// there and the original removed, so a server calendar it came from is told to delete it.
fn event_to_calendar(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let to = u32_param(p, "calendar")?.ok_or_else(|| Error::invalid("params", "calendar is required"))?;
    let to = s.store.calendar(to)?.id;
    let uid = s.store.event(id)?.uid.clone();
    let parts: Vec<EventId> = s.store.events().iter().filter(|e| e.uid == uid && e.calendar != to).map(|e| e.id).collect();
    let mut moved = Vec::new();
    for old in parts {
        let mut copy = s.store.remove_event(old)?;
        copy.calendar = to;
        copy.remote = None;
        moved.push(s.store.add_event(copy)?);
    }
    s.status = if moved.is_empty() { "The appointment is already in that calendar".into() } else { "Appointment moved to the calendar".into() };
    let selected = moved.first().copied().or(Some(id));
    s.event = selected;
    Ok(json!({ "moved": moved.len(), "ids": moved.iter().map(|e| e.0).collect::<Vec<_>>() }))
}

fn event_move(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let start_text = required_str(p, "start")?;
    let view = s.zone().clone();
    let e = s.store.event(id)?;
    // Tinta: a repeating appointment moves one occurrence (which becomes a changed one) or the
    // whole series, as the person chose.
    let id = if e.rrule.is_some() && e.recurrence_id.is_none() {
        let day = occurrence_param(p)?.ok_or_else(|| {
            Error::invalid("occurrence", "the appointment repeats: say which occurrence moves (YYYY-MM-DD), and series: true to move them all")
        })?;
        if p.get("series").and_then(Value::as_bool).unwrap_or(false) {
            crate::series::move_series(s, id, day, start_text, str_param(p, "end")?)?;
            s.day = Date::parse(start_text.get(..10).unwrap_or(start_text)).unwrap_or(s.day);
            let e = s.store.event(id)?;
            return Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())));
        }
        crate::series::detach(s, id, day)?
    } else {
        id
    };
    let e = s.store.event(id)?;
    // Tinta: an all-day event moves by whole days.
    if let When::AllDay { start: old_start, end: old_end } = e.when {
        let start = Date::parse(start_text).map_err(|_| Error::invalid("start", "an all-day event moves to a date: YYYY-MM-DD"))?;
        let end = match str_param(p, "end")? {
            Some(end) => Date::parse(end).map_err(|_| Error::invalid("end", "the day after the last, YYYY-MM-DD"))?,
            None => start.add_days(old_end.day_number().saturating_sub(old_start.day_number()).max(1))?,
        };
        if end <= start {
            return Err(Error::invalid("end", format!("{end} is not after the start {start}")));
        }
        if end.day_number().saturating_sub(start.day_number()) > 366 {
            return Err(Error::invalid("end", "an appointment lasts at most a year"));
        }
        s.store.event_mut(id)?.when = When::all_day(start, end)?;
        s.event = Some(id);
        s.day = start;
        let e = s.store.event(id)?;
        return Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())));
    }
    let (start, _) = DateTime::parse(start_text)?;
    let When::Timed { utc, .. } = e.when else {
        return Err(Error::invalid("event", "not a timed appointment"));
    };
    let own = e.zone();
    let shown = e.when.in_zone(own.as_ref(), &view);
    let end = match str_param(p, "end")? {
        Some(end) => DateTime::parse(end)?.0,
        None => {
            let When::Timed { start: old_start, end: old_end, .. } = shown else { return Err(Error::invalid("event", "not a timed appointment")) };
            let length = minutes_of(old_end).saturating_sub(minutes_of(old_start));
            DateTime::from_unix(minutes_of(start).saturating_add(length).saturating_mul(60))?
        }
    };
    if minutes_of(end) <= minutes_of(start) {
        return Err(Error::invalid("end", format!("{end} is not after the start {start}")));
    }
    if minutes_of(end).saturating_sub(minutes_of(start)) > 366 * 24 * 60 {
        return Err(Error::invalid("end", "an appointment lasts at most a year"));
    }
    // Back from the calendar's zone to the event's own.
    let back = |t: DateTime| match (utc, own.as_ref()) {
        (true, _) => view.to_utc(t),
        (false, Some(own)) if *own != view => own.from_utc(view.to_utc(t)),
        _ => t,
    };
    let when = When::timed(back(start), back(end), utc)?;
    s.store.event_mut(id)?.when = when;
    s.event = Some(id);
    s.day = start.date;
    let e = s.store.event(id)?;
    Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())))
}

/// The `occurrence` param: a day as the calendar shows it.
fn occurrence_param(p: &Value) -> Result<Option<Date>> {
    str_param(p, "occurrence")?.map(|d| Date::parse(d).map_err(|_| Error::invalid("occurrence", "a day: YYYY-MM-DD"))).transpose()
}

/// Tinta: change an appointment, one occurrence of a series (which becomes a changed one) or the
/// whole series, in one undo step.
fn event_update(s: &mut Session, p: &Value) -> Result<Value> {
    let mut id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let e = s.store.event(id)?;
    let day = occurrence_param(p)?;
    let series = p.get("series").and_then(Value::as_bool).unwrap_or(false);
    let repeats = e.rrule.is_some() && e.recurrence_id.is_none();
    if day.is_some() && !repeats {
        return Err(Error::invalid("occurrence", "the appointment does not repeat; leave occurrence out"));
    }
    let mut texts = Vec::new();
    for key in ["summary", "location", "description"] {
        if let Some(v) = str_param(p, key)? {
            texts.push((key, ibercorreo_core::clamp_text(v.trim(), 4096).to_string()));
        }
    }
    if texts.iter().any(|(k, v)| *k == "summary" && v.is_empty()) {
        return Err(Error::invalid("summary", "an appointment needs a title"));
    }
    // Times first: moving one occurrence makes its changed copy.
    if let Some(start) = str_param(p, "start")? {
        let mut m = serde_json::Map::new();
        m.insert("id".into(), json!(id.0));
        m.insert("start".into(), json!(start));
        if let Some(end) = str_param(p, "end")? {
            m.insert("end".into(), json!(end));
        }
        if let Some(day) = day {
            m.insert("occurrence".into(), json!(day.to_string()));
            m.insert("series".into(), json!(series));
        }
        let moved = event_move(s, &Value::Object(m))?;
        id = EventId(moved.get("id").and_then(Value::as_u64).unwrap_or(id.0));
    } else if let (Some(day), false) = (day, series) {
        id = crate::series::detach(s, id, day)?;
    }
    if let Some(r) = p.get("reminder").filter(|v| !v.is_null()) {
        event_set_reminder(s, &json!({ "id": id.0, "reminder": r }))?;
    }
    if !texts.is_empty() {
        let e = s.store.event_mut(id)?;
        for (key, v) in texts {
            match key {
                "summary" => e.summary = v,
                "location" => e.location = v,
                _ => e.description = v,
            }
        }
    }
    s.event = Some(id);
    s.status = "Appointment changed".into();
    let e = s.store.event(id)?;
    Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())))
}

fn event_set_reminder(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match u64_param(p, "id")? {
        Some(id) => EventId(id),
        None => s.event.ok_or_else(|| Error::invalid("params", "no event is selected; pass id"))?,
    };
    let reminders = reminder_param(p)?.ok_or_else(|| Error::invalid("params", "reminder is required (minutes, or \"none\")"))?;
    let e = s.store.event_mut(id)?;
    e.reminders = reminders;
    let e = s.store.event(id)?;
    Ok(event_json(e, e.when.in_zone(e.zone().as_ref(), s.zone())))
}

// ---- people ----

const CONTACT_FIELDS: &str = "name: string\nemail?: string — one address or several, comma-separated\nphone?: string — the main phone\nphoneKind?: \"mobile\" | \"work\" | \"home\" | \"fax\" | \"\" — what the main phone is\nphones?: [{kind, number}] — every phone, instead of phone\norganization?: string\ntitle?: string — job title\nnote?: string\nbirthday?: YYYY-MM-DD\nbook?: number — the address book (contact.listBooks; default: the first)";

fn contact_json(c: &Contact) -> Value {
    json!({
        "id": c.id, "uid": c.uid, "name": c.name, "emails": c.emails.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "phones": c.phones.iter().map(|p| json!({ "kind": p.kind, "number": p.number })).collect::<Vec<_>>(),
        "organization": c.organization, "title": c.title, "note": c.note, "birthday": c.birthday.map(|b| b.to_string()),
        "kept": c.kept.len(), "book": c.book, "synced": c.remote.is_some(), "group": c.is_group(),
    })
}

/// A short text field: trimmed, at most 1024 bytes, `None` when empty.
fn short(v: &str) -> Option<String> {
    Some(ibercorreo_core::clamp_text(v.trim(), 1024).to_string()).filter(|v| !v.is_empty())
}

fn phone_param(p: &Value) -> Result<Option<Vec<Phone>>> {
    let one = |kind: &str, number: &str| -> Result<Phone> {
        let kind = kind.trim().to_ascii_lowercase();
        if !ibercorreo_core::contact::PHONE_KINDS.contains(&kind.as_str()) {
            return Err(Error::invalid("phoneKind", format!("{kind:?}: use mobile, work, home, fax or \"\"")));
        }
        if number.contains(['\r', '\n']) {
            return Err(Error::invalid("phone", "one line"));
        }
        Ok(Phone { kind, number: ibercorreo_core::clamp_text(number.trim(), 256).to_string() })
    };
    match p.get("phones") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => {
            let mut out = Vec::new();
            for item in list.iter().take(50) {
                let number = item.get("number").and_then(Value::as_str).ok_or_else(|| Error::invalid("phones", "each needs a number"))?;
                let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
                if !number.trim().is_empty() {
                    out.push(one(kind, number)?);
                }
            }
            return Ok(Some(out));
        }
        Some(_) => return Err(Error::invalid("phones", "a list of {kind, number}")),
    }
    match str_param(p, "phone")? {
        None => Ok(None),
        Some(n) if n.trim().is_empty() => Ok(Some(Vec::new())),
        Some(n) => Ok(Some(vec![one(str_param(p, "phoneKind")?.unwrap_or(""), n)?])),
    }
}

/// Apply the fields present in `p` to `c` (all parsed before anything changes).
fn apply_contact_fields(c: &mut Contact, p: &Value) -> Result<()> {
    let name = str_param(p, "name")?.map(str::trim);
    if name.is_some_and(str::is_empty) {
        return Err(Error::invalid("name", "a contact needs a name"));
    }
    let emails = str_param(p, "email")?.map(Address::parse_list).transpose()?;
    let phones = phone_param(p)?;
    let organization = str_param(p, "organization")?;
    let title = str_param(p, "title")?;
    let note = str_param(p, "note")?;
    let group = match p.get("group") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(Error::invalid("group", "true or false")),
    };
    let birthday = match str_param(p, "birthday")?.map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(b) => Some(Some(Date::parse(b)?)),
    };
    if let Some(name) = name {
        let name = ibercorreo_core::clamp_text(name, 1024).to_string();
        if name != c.name {
            // The written-out parts of the old name (vCard N) no longer apply.
            c.kept.retain(|l| ibercorreo_vcard::property_name(l).as_deref() != Some("N"));
        }
        c.name = name;
    }
    if let Some(mut emails) = emails {
        emails.truncate(50);
        c.emails = emails;
    }
    if let Some(phones) = phones {
        c.phones = phones;
    }
    if let Some(o) = organization {
        c.organization = short(o);
    }
    if let Some(t) = title {
        c.title = short(t);
    }
    if let Some(n) = note {
        c.note = ibercorreo_core::clamp_text(n.trim(), ibercorreo_core::MAX_FIELD_LEN).to_string();
    }
    if let Some(b) = birthday {
        c.birthday = b;
    }
    if let Some(g) = group {
        c.set_group(g);
    }
    Ok(())
}

fn contact_add(s: &mut Session, p: &Value) -> Result<Value> {
    let name = required_str(p, "name")?;
    if s.store.contact_count() >= ibercorreo_store::Store::MAX_CONTACTS {
        return Err(Error::invalid("contact", "the address book is full"));
    }
    let mut c = Contact::new(name);
    apply_contact_fields(&mut c, p)?;
    c.book = book_param(s, p)?;
    c.uid = {
        use std::hash::{Hash, Hasher};
        let unix = s.now().to_unix();
        let seq = s.store.contact_count();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (unix, seq, &c.name).hash(&mut h);
        format!("{unix}-{seq}-{:016x}@ibercorreo", h.finish())
    };
    let id = s.store.add_contact(c);
    s.status = "Contact added".into();
    Ok(contact_json(s.store.contact(id)?))
}

fn contact_id(p: &Value) -> Result<u64> {
    u64_param(p, "id")?.ok_or_else(|| Error::invalid("params", "id is required"))
}

/// The `book` param: an address book that exists, or the first one when left out.
fn book_param(s: &Session, p: &Value) -> Result<u32> {
    match u64_param(p, "book")? {
        Some(b) => {
            let b = u32::try_from(b).map_err(|_| Error::invalid("book", "no such address book"))?;
            Ok(s.store.book(b)?.id)
        }
        None => s.store.books().first().map(|b| b.id).ok_or_else(|| Error::not_found("address book", "none")),
    }
}

fn contact_update(s: &mut Session, p: &Value) -> Result<Value> {
    let id = contact_id(p)?;
    let book = match p.get("book") {
        None | Some(Value::Null) => None,
        Some(_) => Some(book_param(s, p)?),
    };
    apply_contact_fields(s.store.contact_mut(id)?, p)?;
    if let Some(book) = book {
        s.store.move_contact(id, book)?;
    }
    Ok(contact_json(s.store.contact(id)?))
}

fn contact_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let c = s.store.remove_contact(contact_id(p)?)?;
    s.status = format!("Deleted {}", c.name);
    Ok(json!({ "id": c.id, "deleted": true }))
}

fn contact_get(s: &mut Session, p: &Value) -> Result<Value> {
    Ok(contact_json(s.store.contact(contact_id(p)?)?))
}

fn contact_list(s: &mut Session, p: &Value) -> Result<Value> {
    let q = str_param(p, "query")?.unwrap_or("");
    let book = match p.get("book") {
        None | Some(Value::Null) => None,
        Some(_) => Some(book_param(s, p)?),
    };
    Ok(Value::Array(s.store.contacts(q).into_iter().filter(|c| book.is_none_or(|b| c.book == b)).map(contact_json).collect()))
}

fn contact_add_sender(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target_message(s, p)?;
    let (name, from) = crate::addresses::sender(s, id)?;
    let with_existing = |mut v: Value, existing: bool| {
        if let Value::Object(map) = &mut v {
            map.insert("existing".into(), json!(existing));
        }
        v
    };
    if let Some(existing) = crate::addresses::contact_with(s, &from.email) {
        s.status = "Already in your contacts".into();
        return Ok(with_existing(contact_json(s.store.contact(existing)?), true));
    }
    let mut params = serde_json::Map::new();
    params.insert("name".into(), json!(name));
    params.insert("email".into(), json!(from.email));
    if let Some(book) = p.get("book") {
        params.insert("book".into(), book.clone());
    }
    Ok(with_existing(contact_add(s, &Value::Object(params))?, false))
}

/// The search text of `p`: trimmed, not empty, at most [`ibercorreo_store::MAX_SEARCH_TEXT`] characters.
fn search_text(p: &Value) -> Result<String> {
    let q = required_str(p, "query")?.trim();
    if q.is_empty() {
        return Err(Error::invalid("query", "a search to remember"));
    }
    Ok(q.chars().take(ibercorreo_store::MAX_SEARCH_TEXT).collect())
}

fn search_remember(s: &mut Session, p: &Value) -> Result<Value> {
    let q = search_text(p)?;
    s.store.recent_searches.retain(|r| *r != q);
    s.store.recent_searches.insert(0, q);
    s.store.recent_searches.truncate(ibercorreo_store::MAX_RECENT_SEARCHES);
    s.dirty = true;
    Ok(json!({ "recent": s.store.recent_searches }))
}

fn search_save(s: &mut Session, p: &Value) -> Result<Value> {
    let q = search_text(p)?;
    let keep = match p.get("saved") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Error::invalid("saved", "true or false")),
    };
    s.store.saved_searches.retain(|r| *r != q);
    if keep {
        if s.store.saved_searches.len() >= ibercorreo_store::MAX_SAVED_SEARCHES {
            return Err(Error::invalid("query", "too many saved searches; remove one first"));
        }
        s.store.saved_searches.push(q);
    }
    s.dirty = true;
    s.status = if keep { "Search saved" } else { "Search removed" }.into();
    Ok(json!({ "saved": s.store.saved_searches }))
}

fn search_history(s: &mut Session, p: &Value) -> Result<Value> {
    if matches!(p.get("clear"), Some(Value::Bool(true))) {
        s.store.recent_searches.clear();
        s.dirty = true;
    }
    Ok(json!({ "saved": s.store.saved_searches, "recent": s.store.recent_searches }))
}

fn contact_forget_suggestion(s: &mut Session, p: &Value) -> Result<Value> {
    let email = required_str(p, "email")?;
    let was = crate::addresses::forget(s, email)?;
    s.status = "Address no longer offered".into();
    Ok(json!({ "forgotten": was }))
}

fn contact_suggest(s: &mut Session, p: &Value) -> Result<Value> {
    let text = required_str(p, "text")?;
    let limit = usize::try_from(u64_param(p, "limit")?.unwrap_or(8)).unwrap_or(crate::addresses::MAX_SUGGESTIONS);
    let found = crate::addresses::suggest(s, text, limit);
    Ok(Value::Array(
        found
            .iter()
            .map(|f| json!({ "name": f.name, "email": f.email, "text": f.field_text(), "contact": f.contact, "members": f.members.len() }))
            .collect(),
    ))
}

fn contact_birthdays(s: &mut Session, p: &Value) -> Result<Value> {
    let from = match str_param(p, "from")? {
        None | Some("today") => s.today(),
        Some(d) => Date::parse(d).map_err(|_| Error::invalid("from", "YYYY-MM-DD or today"))?,
    };
    let to = match str_param(p, "to")? {
        None => from.add_days(30)?,
        Some(d) => Date::parse(d).map_err(|_| Error::invalid("to", "YYYY-MM-DD"))?,
    };
    let found = crate::birthdays::between(&s.store, from, to)?;
    serde_json::to_value(&found).map_err(|e| Error::invalid("birthdays", e.to_string()))
}

fn calendar_birthdays(s: &mut Session, p: &Value) -> Result<Value> {
    let show = match p.get("show") {
        None | Some(Value::Null) => s.store.hide_birthdays,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Error::invalid("show", "true or false")),
    };
    s.store.hide_birthdays = !show;
    s.status = if show { "Birthdays shown".into() } else { "Birthdays hidden".into() };
    Ok(json!({ "show": show }))
}

fn contact_books(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(
        s.store
            .books()
            .iter()
            .map(|b| {
                let count = s.store.all_contacts().iter().filter(|c| c.book == b.id).count();
                json!({ "id": b.id, "name": b.name, "server": b.remote.as_ref().map(|r| r.href.clone()), "contacts": count })
            })
            .collect(),
    ))
}

fn contact_import(s: &mut Session, p: &Value) -> Result<Value> {
    let book = book_param(s, p)?;
    let r = s.store.import_vcf(required_str(p, "text")?, book)?;
    s.status = format!("Imported {} new and {} updated contacts", r.added, r.updated);
    serde_json::to_value(&r).map_err(|e| Error::invalid("report", e.to_string()))
}

fn contact_export(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = match u64_param(p, "id")? {
        Some(id) => vec![s.store.contact(id)?.id],
        None => Vec::new(),
    };
    Ok(Value::String(s.store.export_vcf(&ids)))
}

// ---- account ----

/// A server name: letters, digits, dots, hyphens (or an IPv6 literal's colons), at most 253 bytes.
fn host_param(p: &Value, key: &str) -> Result<String> {
    let h = required_str(p, key)?.trim().trim_end_matches('.');
    let ok = !h.is_empty() && h.len() <= 253 && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'));
    if ok { Ok(h.to_ascii_lowercase()) } else { Err(Error::invalid("params", format!("{key} is not a server name"))) }
}

fn security_param(p: &Value, key: &str) -> Result<Security> {
    match str_param(p, key)?.map(str::to_ascii_lowercase).as_deref() {
        None | Some("tls" | "ssl") => Ok(Security::Tls),
        Some("starttls") => Ok(Security::StartTls),
        Some(other) => Err(Error::invalid("params", format!("{key} must be tls or starttls, not {other:?}"))),
    }
}

fn port_param(p: &Value, key: &str, default: u16) -> Result<u16> {
    match u64_param(p, key)? {
        None => Ok(default),
        Some(n) => u16::try_from(n).ok().filter(|&n| n > 0).ok_or_else(|| Error::invalid("params", format!("{key} must be 1–65535"))),
    }
}

/// The account `account.set` changes: `id`, else the current one (`None`: there is none yet).
fn account_target(s: &Session, p: &Value) -> Result<Option<AccountId>> {
    match account_id_param(s, p)? {
        Some(id) => Ok(Some(id)),
        None if s.store.accounts.is_empty() => Ok(None),
        None => Ok(Some(s.current_account())),
    }
}

/// The `id` parameter of the account commands, checked to exist.
fn account_id_param(s: &Session, p: &Value) -> Result<Option<AccountId>> {
    match u32_param(p, "id")? {
        Some(id) => Ok(Some(s.store.account(AccountId(id))?.id)),
        None => Ok(None),
    }
}

/// An account from `account.set` / `account.add` parameters; `old` is the account being changed
/// (its CalDAV address is kept when `caldav` is left out).
fn account_from_params(s: &Session, p: &Value, old: Option<&Account>) -> Result<Account> {
    let email = required_str(p, "email")?;
    let name = str_param(p, "name")?.map(str::trim).filter(|n| !n.is_empty());
    let address = Address::new(name, email)?;
    let imap_security = security_param(p, "imapSecurity")?;
    let smtp_security = security_param(p, "smtpSecurity")?;
    let user = str_param(p, "user")?.map(str::trim).unwrap_or("");
    if user.len() > 320 || user.chars().any(char::is_control) {
        return Err(Error::invalid("params", "user is not a sign-in name"));
    }
    let caldav = match str_param(p, "caldav")?.map(str::trim) {
        None => old.map(|a| a.caldav.clone()).unwrap_or_default(),
        Some("") => String::new(),
        Some(url) => {
            ibercorreo_dav::Url::parse(url).map_err(|e| Error::invalid("caldav", e.to_string()))?;
            url.to_string()
        }
    };
    // Calendars and contacts mirror one server for now: they have no account of their own.
    if !caldav.is_empty()
        && let Some(other) = s.store.accounts.iter().find(|a| !a.caldav.is_empty() && old.is_none_or(|o| o.id != a.id))
    {
        return Err(Error::invalid(
            "caldav",
            format!("calendars and contacts already sync with {}'s server; one account at a time can sync them", other.address.email),
        ));
    }
    let signature = match str_param(p, "signature")? {
        None => old.map(|a| a.signature.clone()).unwrap_or_default(),
        Some(text) => {
            if text.len() > ibercorreo_core::mail::MAX_SIGNATURE_LEN {
                return Err(Error::invalid("signature", format!("longer than {} bytes", ibercorreo_core::mail::MAX_SIGNATURE_LEN)));
            }
            text.trim_end().replace("\r\n", "\n")
        }
    };
    let goa = goa_param(p, "goa", old.map(|a| a.goa.as_str()))?;
    let dav_goa = if caldav.is_empty() { String::new() } else { goa_param(p, "davGoa", old.map(|a| a.dav_goa.as_str()))? };
    let oauth = str_param(p, "oauth")?.map(str::trim).unwrap_or("");
    if !oauth.is_empty() && ibercorreo_core::mail::OAuthProvider::get(oauth).is_none() {
        let known: Vec<_> = ibercorreo_core::mail::OAUTH_PROVIDERS.iter().map(|p| p.id).collect();
        return Err(Error::invalid("oauth", format!("{oauth:?} is not one of {}", known.join(", "))));
    }
    // Kept as it was when left out, so a form that does not show it does not turn it off.
    let graph = match p.get("graphMail") {
        None | Some(Value::Null) => old.is_some_and(|a| matches!(a.kind, AccountKind::Imap { graph: true, .. })),
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Error::invalid("graphMail", "not true or false")),
    };
    if graph && oauth != "microsoft" {
        return Err(Error::invalid("graphMail", "mail over Microsoft Graph needs the Microsoft sign-in (oauth \"microsoft\")"));
    }
    let ews = match str_param(p, "ews")?.map(str::trim) {
        None => match old.map(|a| &a.kind) {
            Some(AccountKind::Imap { ews, .. }) => ews.clone(),
            _ => String::new(),
        },
        Some(address) => ews_address(address)?,
    };
    if !ews.is_empty() && (graph || !oauth.is_empty()) {
        return Err(Error::invalid("ews", "Exchange Web Services is signed in to with the password: no oauth, no graphMail"));
    }
    if !goa.is_empty() && (!oauth.is_empty() || !ews.is_empty()) {
        return Err(Error::invalid("goa", "an account signed in through GNOME Settings has no oauth or ews of its own"));
    }
    // Over EWS the IMAP and SMTP servers are not used: the Exchange server stands in for them.
    let ews_host = ibercorreo_dav::Url::parse(&ews).map(|u| u.host).ok();
    let server = |key: &str| match (p.get(key), &ews_host) {
        (None | Some(Value::Null), Some(host)) => Ok(host.to_ascii_lowercase()),
        (Some(Value::String(given)), Some(host)) if given.trim().is_empty() => Ok(host.to_ascii_lowercase()),
        _ => host_param(p, key),
    };
    let kind = AccountKind::Imap {
        imap_host: server("imapHost")?,
        imap_port: port_param(p, "imapPort", imap_security.default_imap_port())?,
        smtp_host: server("smtpHost")?,
        smtp_port: port_param(p, "smtpPort", smtp_security.default_smtp_port())?,
        user: user.to_string(),
        imap_security,
        smtp_security,
        oauth: oauth.to_string(),
        graph,
        ews,
    };
    Ok(Account { id: old.map(|a| a.id).unwrap_or_default(), name: address.display().to_string(), address, kind, caldav, signature, goa, dav_goa })
}

/// A GNOME Online Accounts id parameter (`account_1700000000_0`): kept as `old` when left out,
/// `""` for none.
fn goa_param(p: &Value, key: &'static str, old: Option<&str>) -> Result<String> {
    match str_param(p, key)?.map(str::trim) {
        None => Ok(old.unwrap_or("").to_string()),
        Some(id) if id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => Ok(id.to_string()),
        Some(_) => Err(Error::invalid(key, "not a GNOME Online Accounts id")),
    }
}

/// The Exchange Web Services address `text` names: `""` for none, a full `https://` address, or
/// just the server's name (`mail.contoso.es`), for its usual `/EWS/Exchange.asmx`.
fn ews_address(text: &str) -> Result<String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    let full = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let mut url = ibercorreo_dav::Url::parse(&full).map_err(|e| Error::invalid("ews", e.to_string()))?;
    if url.path == "/" {
        url.path = "/EWS/Exchange.asmx".into();
    }
    let port = if url.port == 443 { String::new() } else { format!(":{}", url.port) };
    Ok(format!("https://{}{port}{}", url.host.to_ascii_lowercase(), url.path))
}

/// The mailbox an account reads: its IMAP server and sign-in name. Another one is another
/// person's (or another provider's) mail.
fn mailbox_key(a: &Account) -> Option<(String, u16, String)> {
    match &a.kind {
        // Over Graph the server is Microsoft's: the folders and message ids are not IMAP's.
        AccountKind::Imap { .. } if a.mail_over_graph() => Some(("graph.microsoft.com".into(), 443, a.login()?.to_ascii_lowercase())),
        // Over EWS, the Exchange server's address: its message ids are not IMAP's either.
        AccountKind::Imap { .. } if let Some(ews) = a.mail_over_ews() => Some((ews.to_ascii_lowercase(), 443, a.login()?.to_ascii_lowercase())),
        AccountKind::Imap { imap_host, imap_port, .. } => Some((imap_host.to_ascii_lowercase(), *imap_port, a.login()?.to_ascii_lowercase())),
        AccountKind::Local => None,
    }
}

fn account_set(s: &mut Session, p: &Value) -> Result<Value> {
    let Some(id) = account_target(s, p)? else { return account_add(s, p) };
    let old = s.store.account(id)?.clone();
    let account = account_from_params(s, p, Some(&old))?;
    let mailbox_changed = mailbox_key(&old).is_some() && mailbox_key(&old) != mailbox_key(&account);
    let dav_changed = !old.caldav.is_empty() && old.caldav != account.caldav;
    let ews_gone = old.mail_over_ews().filter(|o| account.mail_over_ews() != Some(*o)).map(str::to_string);
    *s.store.account_mut(id)? = account;
    if let Some(ews) = ews_gone {
        forget_exchange(s, &ews);
    }
    // Another mailbox: the mail synced from the old one goes, so the two never mix.
    if mailbox_changed {
        s.store.forget_server_mail(id);
    }
    // Another server (or none): the calendars and address books mirrored from the old one go.
    if dav_changed {
        ibercorreo_sync::calendar::forget(&mut s.store);
        ibercorreo_sync::contacts::forget(&mut s.store);
    }
    s.fix_selection();
    s.status = "Account saved".into();
    account_get(s, &json!({ "id": id.0 }))
}

/// Forget the calendars and address books mirrored from the Exchange server at `ews`: an empty
/// sync of that server's scope removes them.
fn forget_exchange(s: &mut Session, ews: &str) {
    let scope = Some(ibercorreo_sync::ews_pim::prefix(ews));
    ibercorreo_sync::calendar::apply(&mut s.store, ibercorreo_sync::calendar::Batch { scope: scope.clone(), ..Default::default() });
    ibercorreo_sync::contacts::apply(&mut s.store, ibercorreo_sync::contacts::Batch { scope, ..Default::default() });
}

fn account_add(s: &mut Session, p: &Value) -> Result<Value> {
    let account = account_from_params(s, p, None)?;
    let email = account.address.email.clone();
    if s.store.accounts.iter().any(|a| mailbox_key(a).is_some() && mailbox_key(a) == mailbox_key(&account)) {
        return Err(Error::invalid("account", format!("{email} is already set up")));
    }
    let id = s.store.add_account(account)?;
    // The new account's Inbox opens, ready for its first Send/Receive.
    s.folder = s.store.folder_by_role(id, FolderRole::Inbox)?;
    s.message = None;
    s.view = View::Mail;
    s.status = format!("Account {email} added");
    account_get(s, &json!({ "id": id.0 }))
}

fn account_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let id = account_id_param(s, p)?.or_else(|| (!s.store.accounts.is_empty()).then(|| s.current_account()));
    let id = id.ok_or_else(|| Error::not_found("account", "none set up"))?;
    let gone = s.store.remove_account(id)?;
    if let Some(ews) = gone.mail_over_ews() {
        forget_exchange(s, ews);
    }
    if !gone.caldav.is_empty() {
        ibercorreo_sync::calendar::forget(&mut s.store);
        ibercorreo_sync::contacts::forget(&mut s.store);
    }
    s.fix_selection();
    s.status = format!("Account {} removed; its mail on the server is untouched", gone.address.email);
    Ok(json!({ "id": id.0, "email": gone.address.email, "removed": true }))
}

fn account_json(a: &Account) -> Value {
    let mut v = json!({ "id": a.id.0, "name": a.name, "email": a.address.email, "displayName": a.address.name, "caldav": a.caldav, "signature": a.signature, "goa": a.goa, "davGoa": a.dav_goa });
    if let (AccountKind::Imap { imap_host, imap_port, smtp_host, smtp_port, imap_security, smtp_security, .. }, Some(obj)) =
        (&a.kind, v.as_object_mut())
    {
        let sec = |x: &Security| if *x == Security::Tls { "tls" } else { "starttls" };
        for (k, val) in [
            ("imapHost", json!(imap_host)),
            ("imapPort", json!(imap_port)),
            ("imapSecurity", json!(sec(imap_security))),
            ("smtpHost", json!(smtp_host)),
            ("smtpPort", json!(smtp_port)),
            ("smtpSecurity", json!(sec(smtp_security))),
            ("user", json!(a.login())),
            ("oauth", json!(a.oauth().map_or("", |p| p.id))),
            ("graphMail", json!(a.mail_over_graph())),
            ("ews", json!(a.mail_over_ews().unwrap_or(""))),
        ] {
            obj.insert(k.into(), val);
        }
    }
    v
}

fn account_get(s: &mut Session, p: &Value) -> Result<Value> {
    let id = match account_id_param(s, p)? {
        Some(id) => id,
        None if s.store.accounts.is_empty() => return Err(Error::not_found("account", "none set up")),
        None => s.current_account(),
    };
    Ok(account_json(s.store.account(id)?))
}

fn account_list(s: &mut Session, _: &Value) -> Result<Value> {
    let current = s.current_account();
    Ok(Value::Array(
        s.store
            .accounts
            .iter()
            .map(|a| {
                let mut v = account_json(a);
                if let Some(o) = v.as_object_mut() {
                    o.insert("current".into(), json!(a.id == current));
                }
                v
            })
            .collect(),
    ))
}

/// Ask the front end to send the Outbox and sync: the engine never touches the network itself.
fn account_sync(s: &mut Session, _: &Value) -> Result<Value> {
    let has_server = s.store.accounts.iter().any(|a| matches!(a.kind, AccountKind::Imap { .. }));
    if !has_server {
        return Err(Error::invalid("account", "no mail server set up: open Account settings"));
    }
    s.sync_requested = true;
    s.status = "Sending and receiving…".into();
    Ok(json!({ "requested": true }))
}

// ---- file ----

fn file_save(s: &mut Session, p: &Value) -> Result<Value> {
    let path = match str_param(p, "path")? {
        Some(p) => std::path::PathBuf::from(p),
        None => s.path.clone().ok_or_else(|| Error::invalid("params", "no file yet; pass path"))?,
    };
    s.store.save(&path)?;
    s.path = Some(path.clone());
    s.dirty = false;
    s.status = format!("Saved {}", path.display());
    Ok(json!({ "path": path.display().to_string() }))
}
