//! Mail sync, L3: keeping the local store and an IMAP account (or one over Microsoft Graph,
//! [`graph_mail`]) in step.
//!
//! A sync has three parts, so the slow one can run off the interface thread:
//! 1. [`state`] (fast, on the store): what the store knows per mailbox, and the local changes not
//!    yet on the server (read, flagged, moved, deleted for good).
//! 2. [`run`] (slow, on the connection): send those changes, then list mailboxes and fetch what is
//!    new, what changed and what vanished. It never touches the store.
//! 3. [`apply`] (fast, on the store): fold the result in.
//!
//! Local changes are found by comparing each message with what the server last reported
//! ([`RemoteRef`]), so nothing is lost if a sync fails halfway: the next one sees the same difference.
//! UIDs are only trusted while `UIDVALIDITY` stays the same (RFC 9051 §2.3.1.1).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::sync::Arc;

use ibercorreo_core::{AccountId, FolderId, FolderRole, MessageId, RemoteFolder, RemoteRef};
use ibercorreo_imap::{Client, Items, Mailbox, uid_set};
use ibercorreo_store::Store;
use serde::Serialize;

pub use ibercorreo_imap::{Error, Result};

pub mod calendar;
pub mod contacts;
pub mod ews_mail;
pub mod ews_pim;
pub mod graph_calendar;
pub mod graph_contacts;
pub mod graph_mail;
pub mod outbox;
pub mod server_mail;

#[cfg(test)]
mod tests;

/// Tinta: most texts of header-only messages fetched in one sync.
pub const MAX_BODIES: usize = 50;

/// How much one sync may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most new messages downloaded per mailbox per sync, newest first. Older mail follows on
    /// later syncs.
    pub new_per_folder: usize,
    /// Messages per `UID FETCH` of whole messages.
    pub fetch_batch: usize,
    /// UIDs per `UID FETCH` of flags.
    pub flag_batch: usize,
    /// The most mailboxes synced.
    pub folders: usize,
    /// Tinta: mail that arrived before this day comes as its header only (over IMAP); its text is
    /// downloaded when the person opens it ([`State::bodies`]). `None`: every message whole.
    pub full_since: Option<ibercorreo_core::Date>,
    /// Tinta: a message of more than this many bytes comes as its header only, whatever its age
    /// (over IMAP, which tells the size before the message is fetched). `None`: no limit.
    pub max_whole_bytes: Option<u32>,
    /// Tinta: only the Inbox this time (an account's first sync over IMAP), so it shows in
    /// minutes; the other mailboxes follow at once in the next sync ([`Batch::folders_left`]).
    pub inbox_only: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { new_per_folder: 500, fetch_batch: 25, flag_batch: 1000, folders: 500, full_since: None, max_whole_bytes: None, inbox_only: false }
    }
}

/// A local change to send to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Push {
    /// Set `\Seen` / `\Flagged` to the local values.
    Flags { path: String, uid: u32, seen: bool, flagged: bool },
    /// The message was moved to another synced folder here.
    Move { path: String, uid: u32, to: String },
    /// The message was deleted for good here.
    Expunge { path: String, uid: u32 },
}

impl Push {
    fn path(&self) -> &str {
        match self {
            Push::Flags { path, .. } | Push::Move { path, .. } | Push::Expunge { path, .. } => path,
        }
    }
}

/// What the store knows about one server mailbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub path: String,
    pub uid_validity: u32,
    /// UIDs held here, including deleted ones still waiting for [`Push::Expunge`].
    pub uids: BTreeSet<u32>,
    /// The server's own id of each UID that has one (mail over Microsoft Graph).
    pub ids: BTreeMap<u32, Arc<str>>,
}

/// The input to [`run`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub known: Vec<Known>,
    pub pushes: Vec<Push>,
    /// Tinta: held messages that came as their header only and whose text is wanted now, by
    /// mailbox and UID.
    pub bodies: Vec<(String, u32)>,
    /// Tinta: messages of other accounts (or this one) to copy into a mailbox of this server.
    /// Filled by the session, which renders them ([`Upload`]).
    pub uploads: Vec<Upload>,
    /// Tinta: messages whose original source is to be fetched, to be copied to another account
    /// exactly as the server holds them ([`Source`]).
    pub sources: Vec<Source>,
}

/// One message of this server whose whole original (RFC 5322 source) is wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub message: ibercorreo_core::MessageId,
    pub path: String,
    pub uid_validity: u32,
    pub uid: u32,
}

/// One message to copy into a mailbox with `APPEND`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// The local message the copy is made from; it is removed only once the server took the copy.
    pub message: ibercorreo_core::MessageId,
    pub path: String,
    pub seen: bool,
    pub flagged: bool,
    pub raw: Vec<u8>,
}

/// Read what the store knows of `account`'s server and which local changes it has not seen.
pub fn state(store: &Store, account: AccountId) -> State {
    let mut known: BTreeMap<FolderId, Known> = BTreeMap::new();
    for f in store.folders_of(account) {
        if let Some(r) = &f.remote {
            known.insert(f.id, Known { path: r.path.clone(), uid_validity: r.uid_validity, uids: BTreeSet::new(), ids: BTreeMap::new() });
        }
    }
    let path = |id: FolderId| known.get(&id).map(|k| k.path.clone());
    let mut pushes = Vec::new();
    let mut held: Vec<(FolderId, u32, Option<Arc<str>>)> = Vec::new();
    for m in store.all_messages() {
        let Some(r) = &m.remote else { continue };
        let Some(from) = path(r.folder) else { continue };
        held.push((r.folder, r.uid, r.id.clone()));
        if m.folder != r.folder {
            // Moved here. To a folder that is not on the server: nothing to send.
            if let Some(to) = path(m.folder) {
                pushes.push(Push::Move { path: from, uid: r.uid, to });
            }
        } else if m.seen != r.seen || m.flagged != r.flagged {
            pushes.push(Push::Flags { path: from, uid: r.uid, seen: m.seen, flagged: m.flagged });
        }
    }
    for t in store.tombstones() {
        if let Some(from) = path(t.folder) {
            held.push((t.folder, t.uid, t.id.clone()));
            pushes.push(Push::Expunge { path: from, uid: t.uid });
        }
    }
    for (folder, uid, id) in held {
        if let Some(k) = known.get_mut(&folder) {
            k.uids.insert(uid);
            if let Some(id) = id {
                k.ids.insert(uid, id);
            }
        }
    }
    State { known: known.into_values().collect(), pushes, bodies: Vec::new(), uploads: Vec::new(), sources: Vec::new() }
}

/// A message seen for the first time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMessage {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
    /// The server's own id, when it is not the UID (Microsoft Graph's).
    pub id: Option<Arc<str>>,
    /// Newer than everything held of the mailbox: mail that came in since the last sync, not
    /// older mail fetched later.
    pub arrived: bool,
    /// Tinta: `raw` is the header only ([`Limits::full_since`]).
    pub partial: bool,
}

/// One message the server moved, as `COPYUID` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedTo {
    pub from_path: String,
    pub from_uid: u32,
    pub to_path: String,
    pub to_validity: u32,
    pub to_uid: u32,
}

/// What [`run`] found in one mailbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderSync {
    pub path: String,
    pub uid_validity: u32,
    /// `UIDVALIDITY` changed: everything held for this mailbox is void.
    pub reset: bool,
    pub new: Vec<NewMessage>,
    /// Current flags of messages already held.
    pub flags: Vec<(u32, Vec<String>)>,
    /// Held UIDs the server no longer has.
    pub vanished: Vec<u32>,
    /// UIDs on the server not downloaded yet (past [`Limits::new_per_folder`]).
    pub remaining: usize,
    /// Tinta: whole messages for held ones that had only their header ([`State::bodies`]).
    pub bodies: Vec<(u32, Vec<u8>)>,
}

/// The output of [`run`], the input to [`apply`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    pub mailboxes: Vec<Mailbox>,
    pub folders: Vec<FolderSync>,
    /// Each local change and whether the server took it.
    pub pushed: Vec<(Push, std::result::Result<(), String>)>,
    /// Tinta: where the server put each message it moved (`COPYUID`): the old mailbox and UID, the
    /// new mailbox and its `UIDVALIDITY`, and the new UID. Lets the moved message keep its
    /// download instead of coming again as new mail.
    pub moved: Vec<MovedTo>,
    /// Tinta: each [`Upload`] and whether the server confirmed the copy (the tagged `OK` of
    /// `APPEND`). Only a confirmed one lets [`apply`] remove the original.
    pub uploaded: Vec<(ibercorreo_core::MessageId, std::result::Result<(), String>)>,
    /// Tinta: the original source of each [`Source`], or why it could not be had.
    pub sources: Vec<(ibercorreo_core::MessageId, std::result::Result<Vec<u8>, String>)>,
    /// Mailboxes that could not be synced, and why; the others still were.
    pub errors: Vec<String>,
    /// `mailboxes` is the server's whole list, not cut at [`Limits::folders`]: a linked folder
    /// whose mailbox is not in it is gone from the server, and [`apply`] unlinks it.
    pub listed_all: bool,
    /// Tinta: mailboxes left out of this sync by [`Limits::inbox_only`], for the next one.
    pub folders_left: usize,
}

fn has(flags: &[String], flag: &str) -> bool {
    flags.iter().any(|f| f.eq_ignore_ascii_case(flag))
}

/// How far a sync has come, for a progress bar: the folder being synced (`index` of `folders`,
/// counting from 0) and how many of its new messages are downloaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub folder: String,
    pub index: usize,
    pub folders: usize,
    pub fetched: usize,
    pub to_fetch: usize,
}

impl Progress {
    /// The share done, 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.folders == 0 {
            return 1.0;
        }
        let within = if self.to_fetch == 0 { 0.0 } else { self.fetched.min(self.to_fetch) as f32 / self.to_fetch as f32 };
        ((self.index as f32 + within) / self.folders as f32).clamp(0.0, 1.0)
    }
}

/// Send local changes, then fetch the account's state. A failure in one mailbox is recorded in
/// [`Batch::errors`] and the others continue; a lost connection ends the sync with an error.
pub fn run<S: Read + Write>(client: &mut Client<S>, state: &State, limits: &Limits) -> Result<Batch> {
    run_with(client, state, limits, &mut |_| {})
}

/// [`run`], telling `progress` as each folder starts and as its new mail comes in.
pub fn run_with<S: Read + Write>(client: &mut Client<S>, state: &State, limits: &Limits, progress: &mut dyn FnMut(&Progress)) -> Result<Batch> {
    let mut batch = Batch::default();
    push(client, state, &mut batch)?;
    upload(client, state, &mut batch)?;
    fetch_sources(client, state, &mut batch)?;

    let mut mailboxes = client.list()?;
    batch.listed_all = mailboxes.len() <= limits.folders;
    mailboxes.truncate(limits.folders);
    // Tinta: the Inbox first, so it is the first folder whose mail comes in.
    mailboxes.sort_by_key(|m| m.role() != FolderRole::Inbox);
    if limits.inbox_only && mailboxes.iter().any(|m| m.role() == FolderRole::Inbox) {
        let before = mailboxes.iter().filter(|m| m.selectable()).count();
        mailboxes.retain(|m| m.role() == FolderRole::Inbox);
        batch.folders_left = before.saturating_sub(mailboxes.iter().filter(|m| m.selectable()).count());
        // Not the whole list: nothing may be unlinked for being absent from it.
        batch.listed_all = false;
    }
    let selectable: Vec<&Mailbox> = mailboxes.iter().filter(|m| m.selectable()).collect();
    let folders = selectable.len();
    for (index, mailbox) in selectable.into_iter().enumerate() {
        let mut at = Progress { folder: mailbox.name.clone(), index, folders, ..Progress::default() };
        progress(&at);
        let mut step = |fetched: usize, to_fetch: usize| {
            at.fetched = fetched;
            at.to_fetch = to_fetch;
            progress(&at);
        };
        match folder(client, mailbox, state, limits, &batch.moved, &mut step) {
            Ok(f) => batch.folders.push(f),
            Err(e @ (Error::Io(_) | Error::Timeout | Error::Closed | Error::Bye(_))) => return Err(e),
            Err(e) => batch.errors.push(format!("{}: {e}", mailbox.name)),
        }
    }
    batch.mailboxes = mailboxes;
    Ok(batch)
}

/// Fetch the original of each [`Source`], untouched (`BODY.PEEK[]`, so nothing is marked read).
fn fetch_sources<S: Read + Write>(client: &mut Client<S>, state: &State, batch: &mut Batch) -> Result<()> {
    for src in &state.sources {
        let got = client.select(&src.path, true).and_then(|sel| {
            if sel.uid_validity != Some(src.uid_validity) {
                return Ok(Err("the mailbox was renumbered by the server".to_string()));
            }
            let found = client.uid_fetch(&src.uid.to_string(), Items::Full)?;
            Ok(found
                .into_iter()
                .find(|f| f.uid == Some(src.uid))
                .and_then(|f| f.body)
                .ok_or_else(|| "the message is no longer on the server".to_string()))
        });
        match got {
            Ok(r) => batch.sources.push((src.message, r)),
            Err(e @ (Error::Io(_) | Error::Timeout | Error::Closed | Error::Bye(_))) => return Err(e),
            Err(e) => batch.sources.push((src.message, Err(e.to_string()))),
        }
    }
    Ok(())
}

/// Copy each [`Upload`] into its mailbox. A failure of one message leaves it for the next try;
/// a connection that is gone ends the run.
fn upload<S: Read + Write>(client: &mut Client<S>, state: &State, batch: &mut Batch) -> Result<()> {
    for u in &state.uploads {
        let mut flags = Vec::new();
        if u.seen {
            flags.push("\\Seen");
        }
        if u.flagged {
            flags.push("\\Flagged");
        }
        match client.append(&u.path, &flags, &u.raw) {
            Ok(()) => batch.uploaded.push((u.message, Ok(()))),
            Err(e @ (Error::Io(_) | Error::Timeout | Error::Closed | Error::Bye(_))) => return Err(e),
            Err(e) => batch.uploaded.push((u.message, Err(e.to_string()))),
        }
    }
    Ok(())
}

fn push<S: Read + Write>(client: &mut Client<S>, state: &State, batch: &mut Batch) -> Result<()> {
    let mut by_path: BTreeMap<&str, Vec<&Push>> = BTreeMap::new();
    for p in &state.pushes {
        by_path.entry(p.path()).or_default().push(p);
    }
    for (path, pushes) in by_path {
        if let Err(e) = client.select(path, false) {
            if matches!(e, Error::Io(_) | Error::Timeout | Error::Closed | Error::Bye(_)) {
                return Err(e);
            }
            for p in pushes {
                batch.pushed.push((p.clone(), Err(e.to_string())));
            }
            continue;
        }
        for p in pushes {
            let r = match p {
                Push::Flags { uid, seen, flagged, .. } => {
                    let set = uid.to_string();
                    let mut add = Vec::new();
                    let mut remove = Vec::new();
                    for (on, flag) in [(*seen, "\\Seen"), (*flagged, "\\Flagged")] {
                        if on { add.push(flag) } else { remove.push(flag) }
                    }
                    let r = if add.is_empty() { Ok(()) } else { client.uid_store(&set, true, &add) };
                    r.and_then(|()| if remove.is_empty() { Ok(()) } else { client.uid_store(&set, false, &remove) })
                }
                Push::Move { path, uid, to } => client.uid_move_mapped(&uid.to_string(), to).map(|m| {
                    for (from_uid, to_uid) in m.iter().flat_map(|m| m.uids.iter().map(|&(a, b)| (a, b))) {
                        let to_validity = m.as_ref().map_or(0, |m| m.uid_validity);
                        batch.moved.push(MovedTo { from_path: path.clone(), from_uid, to_path: to.clone(), to_validity, to_uid });
                    }
                }),
                Push::Expunge { uid, .. } => {
                    let set = uid.to_string();
                    client.uid_store(&set, true, &["\\Deleted"]).and_then(|()| client.uid_expunge(&set))
                }
            };
            if let Err(e @ (Error::Io(_) | Error::Timeout | Error::Closed | Error::Bye(_))) = &r {
                return Err(e.clone());
            }
            batch.pushed.push((p.clone(), r.map_err(|e| e.to_string())));
        }
    }
    Ok(())
}

fn folder<S: Read + Write>(
    client: &mut Client<S>,
    mailbox: &Mailbox,
    state: &State,
    limits: &Limits,
    moved: &[MovedTo],
    step: &mut dyn FnMut(usize, usize),
) -> Result<FolderSync> {
    let selected = client.select(&mailbox.raw, true)?;
    // A server without UIDVALIDITY (not allowed by the RFC) gets 0: its UIDs are then never trusted
    // across a change to a real value.
    let uid_validity = selected.uid_validity.unwrap_or(0);
    let known = state.known.iter().find(|k| k.path == mailbox.raw);
    let reset = known.is_some_and(|k| k.uid_validity != uid_validity);
    let mut held: BTreeSet<u32> = match known {
        Some(k) if !reset => k.uids.clone(),
        _ => BTreeSet::new(),
    };
    // Tinta: messages moved here in this sync are held already (see [`apply`]).
    if !reset {
        held.extend(moved.iter().filter(|m| m.to_path == mailbox.raw && Some(m.to_validity) == known.map(|k| k.uid_validity)).map(|m| m.to_uid));
    }
    let on_server: BTreeSet<u32> = if selected.exists == 0 { BTreeSet::new() } else { client.uid_search("1:*")?.into_iter().collect() };

    let mut f = FolderSync { path: mailbox.raw.clone(), uid_validity, reset, ..FolderSync::default() };
    f.vanished = held.difference(&on_server).copied().collect();
    let still: Vec<u32> = held.intersection(&on_server).copied().collect();
    for chunk in still.chunks(limits.flag_batch.max(1)) {
        for item in client.uid_fetch(&uid_set(chunk)?, Items::Summary)? {
            if let (Some(uid), Some(flags)) = (item.uid, item.flags) {
                f.flags.push((uid, flags));
            }
        }
    }
    let unseen: Vec<u32> = on_server.difference(&held).copied().collect();
    let take = unseen.len().min(limits.new_per_folder);
    f.remaining = unseen.len().saturating_sub(take);
    let newest = unseen.get(unseen.len().saturating_sub(take)..).unwrap_or(&[]);
    let top = held.last().copied();
    // Tinta: mail older than the window comes as its header only.
    let recent: Option<BTreeSet<u32>> = match limits.full_since {
        Some(d) if !newest.is_empty() => Some(client.uid_search_since(d.year(), u32::from(d.month()), u32::from(d.day()))?.into_iter().collect()),
        _ => None,
    };
    let mut fetched = 0usize;
    for chunk in newest.chunks(limits.fetch_batch.max(1)) {
        step(fetched, newest.len());
        let (mut whole, mut headers): (Vec<u32>, Vec<u32>) = chunk.iter().partition(|uid| recent.as_ref().is_none_or(|r| r.contains(uid)));
        // Tinta: too big to take whole: the sizes are asked for first (a short answer), and what is
        // over the limit comes as its header like old mail.
        if let (Some(max), false) = (limits.max_whole_bytes, whole.is_empty()) {
            let mut big = BTreeSet::new();
            for item in client.uid_fetch(&uid_set(&whole)?, Items::Summary)? {
                if let (Some(uid), Some(size)) = (item.uid, item.size)
                    && size > max
                {
                    big.insert(uid);
                }
            }
            let (over, under): (Vec<u32>, Vec<u32>) = whole.into_iter().partition(|uid| big.contains(uid));
            whole = under;
            headers.extend(over);
        }
        for (uids, items) in [(whole, Items::Full), (headers, Items::Headers)] {
            if uids.is_empty() {
                continue;
            }
            let partial = items == Items::Headers;
            for item in client.uid_fetch(&uid_set(&uids)?, items)? {
                let raw = if partial { item.header } else { item.body };
                if let (Some(uid), Some(raw)) = (item.uid, raw) {
                    let arrived = top.is_none_or(|t| uid > t);
                    f.new.push(NewMessage { uid, flags: item.flags.unwrap_or_default(), raw, id: None, arrived, partial });
                }
            }
        }
        fetched = fetched.saturating_add(chunk.len());
    }
    if !newest.is_empty() {
        step(fetched, newest.len());
    }
    // Tinta: the text of held messages the person opened.
    let wanted: Vec<u32> =
        state.bodies.iter().filter(|(path, uid)| *path == mailbox.raw && on_server.contains(uid)).map(|(_, uid)| *uid).take(MAX_BODIES).collect();
    for chunk in wanted.chunks(limits.fetch_batch.max(1)) {
        for item in client.uid_fetch(&uid_set(chunk)?, Items::Full)? {
            if let (Some(uid), Some(raw)) = (item.uid, item.body) {
                f.bodies.push((uid, raw));
            }
        }
    }
    Ok(f)
}

/// What [`apply`] changed, for the status bar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub folders_added: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub pushed: usize,
    /// Tinta: messages copied to another account's server and removed from here.
    pub transferred: usize,
    /// Folders unlinked because the server no longer lists their mailbox.
    pub folders_unlinked: usize,
    /// Messages on the server still to download.
    pub remaining: usize,
    /// Tinta: mailboxes not synced yet ([`Limits::inbox_only`]): the next sync should come at once.
    pub folders_left: usize,
    pub errors: Vec<String>,
    /// Mail new in an Inbox that was synced before (newer than everything it held), for the
    /// rules to run on; not the first download of a folder, nor older mail fetched later.
    #[serde(skip)]
    pub arrived: Vec<MessageId>,
}

/// The local folder for a server mailbox: the one that already mirrors it, else a standard folder
/// of the same role not yet linked, else a new folder.
fn local_folder(store: &mut Store, account: AccountId, mailbox: &Mailbox, report: &mut Report) -> FolderId {
    if let Some(id) = store.folder_by_path(account, &mailbox.raw) {
        return id;
    }
    let role = mailbox.role();
    if role != FolderRole::Other
        && let Some(id) = store.folders_of(account).iter().find(|f| f.role == role && f.remote.is_none()).map(|f| f.id)
    {
        return id;
    }
    report.folders_added = report.folders_added.saturating_add(1);
    let name = match mailbox.delimiter {
        Some(d) => mailbox.name.replace(d, "/"),
        None => mailbox.name.clone(),
    };
    // A role already taken (two `\Sent` mailboxes, say) is kept as an ordinary folder.
    store.add_folder(account, &name, FolderRole::Other)
}

/// Unlink each folder of `account` whose mailbox is not in the server's whole list `mailboxes`:
/// one deleted or renamed on the server, or one a standard folder was wrongly linked to (another
/// provider's `[Gmail]/Sent Mail` in an Outlook.com account). Its mail is kept, as mail on this
/// computer. A standard folder (Sent, Drafts, Junk…) must stay free to mirror the server's own:
/// the mail synced from the old mailbox moves to a folder of its own named after it, and when
/// the mailbox that carries the role (RFC 6154 special-use, else its name) is already mirrored by
/// an ordinary folder, the standard folder is folded into that one, which takes the role.
fn unlink_gone(store: &mut Store, account: AccountId, mailboxes: &[Mailbox], report: &mut Report) {
    let listed: BTreeSet<&str> = mailboxes.iter().filter(|m| m.selectable()).map(|m| m.raw.as_str()).collect();
    let gone: Vec<(FolderId, FolderRole, String)> = store
        .folders_of(account)
        .iter()
        .filter_map(|f| f.remote.as_ref().filter(|r| !listed.contains(r.path.as_str())).map(|r| (f.id, f.role, r.path.clone())))
        .collect();
    for (id, role, path) in gone {
        let synced: Vec<MessageId> = if role == FolderRole::Other {
            Vec::new()
        } else {
            store.all_messages().filter(|m| m.folder == id && m.remote.as_ref().is_some_and(|r| r.folder == id)).map(|m| m.id).collect()
        };
        if !store.unlink_folder(id) {
            continue;
        }
        report.folders_unlinked = report.folders_unlinked.saturating_add(1);
        if role == FolderRole::Other {
            continue;
        }
        if !synced.is_empty() {
            let name = if path.trim().is_empty() { "Unlinked" } else { path.as_str() };
            let kept = store.add_folder(account, name, FolderRole::Other);
            for m in synced {
                let _ = store.move_message(m, kept);
            }
        }
        let mirrored = mailboxes
            .iter()
            .filter(|m| m.selectable() && m.role() == role)
            .filter_map(|m| store.folder_by_path(account, &m.raw))
            .find(|f| store.folder(*f).is_ok_and(|f| f.role == FolderRole::Other));
        if let Some(into) = mirrored {
            let _ = store.merge_folder(id, into);
        }
    }
}

/// Fold a [`run`] result for `account` into the store.
pub fn apply(store: &mut Store, account: AccountId, batch: Batch) -> Report {
    let mut report = Report { errors: batch.errors, ..Report::default() };

    let mut pushed_flags: std::collections::HashMap<FolderId, std::collections::HashMap<u32, MessageId>> = std::collections::HashMap::new();
    for (p, outcome) in &batch.pushed {
        match outcome {
            Ok(()) => report.pushed = report.pushed.saturating_add(1),
            Err(e) => report.errors.push(format!("{p:?}: {e}")),
        }
        if let (Push::Expunge { path, uid }, Ok(())) = (p, outcome)
            && let Some(folder) = store.folder_by_path(account, path)
        {
            store.forget_tombstone(folder, *uid);
        }
        if let (Push::Flags { path, uid, seen, flagged }, Ok(())) = (p, outcome)
            && let Some(folder) = store.folder_by_path(account, path)
            // One pass per folder, not one per message: "mark all as read" in a big folder sends thousands.
            && let Some(id) = pushed_flags.entry(folder).or_insert_with(|| store.remote_uids(folder)).get(uid).copied()
            && let Ok(m) = store.message_mut(id)
            && let Some(r) = m.remote.as_mut()
        {
            r.seen = *seen;
            r.flagged = *flagged;
        }
    }

    // Tinta: a copy the server confirmed lets the original go; one it refused stays, with the reason.
    for (id, outcome) in &batch.uploaded {
        match outcome {
            Ok(()) => {
                if store.finish_transfer(*id).is_ok() {
                    report.transferred = report.transferred.saturating_add(1);
                }
            }
            Err(e) => report.errors.push(format!("copy of message {} to another account: {e}", id.0)),
        }
    }

    // Tinta: a message the server moved keeps its download: it is now the message at its new UID.
    for m in &batch.moved {
        let (Some(from), Some(to)) = (store.folder_by_path(account, &m.from_path), store.folder_by_path(account, &m.to_path)) else { continue };
        if store.folder(to).ok().and_then(|f| f.remote.as_ref().map(|r| r.uid_validity)) != Some(m.to_validity)
            || store.find_remote(to, m.to_uid).is_some()
        {
            continue;
        }
        let Some(id) = store.find_remote(from, m.from_uid) else { continue };
        if let Ok(msg) = store.message_mut(id)
            && msg.folder == to
            && let Some(r) = msg.remote.as_mut()
        {
            r.folder = to;
            r.uid = m.to_uid;
        }
    }

    if batch.listed_all {
        unlink_gone(store, account, &batch.mailboxes, &mut report);
    }
    report.folders_left = batch.folders_left;

    let mut folder_ids: BTreeMap<String, FolderId> = BTreeMap::new();
    for mailbox in batch.mailboxes.iter().filter(|m| m.selectable()) {
        let id = local_folder(store, account, mailbox, &mut report);
        folder_ids.insert(mailbox.raw.clone(), id);
    }

    for f in batch.folders {
        let Some(&folder) = folder_ids.get(&f.path) else { continue };
        let inbox_seen_before = store.folder(folder).is_ok_and(|l| l.role == FolderRole::Inbox && l.remote.is_some()) && !f.reset;
        if let Ok(local) = store.folder_mut(folder) {
            local.remote = Some(RemoteFolder { path: f.path.clone(), uid_validity: f.uid_validity });
        }
        report.remaining = report.remaining.saturating_add(f.remaining);
        // Tinta: looked up once. A folder of 50,000 messages answers with 50,000 flags a sync, and a
        // scan of the whole store for each froze the window for seconds (the "finish_sync" reports).
        let mut held = if f.reset { std::collections::HashMap::new() } else { store.remote_uids(folder) };
        if f.reset {
            let void: Vec<MessageId> = store.all_messages().filter(|m| m.remote.as_ref().is_some_and(|r| r.folder == folder)).map(|m| m.id).collect();
            for id in void {
                if store.drop_message(id).is_ok() {
                    report.removed = report.removed.saturating_add(1);
                }
            }
            let stale: Vec<u32> = store.tombstones().iter().filter(|t| t.folder == folder).map(|t| t.uid).collect();
            for uid in stale {
                store.forget_tombstone(folder, uid);
            }
        }
        for uid in f.vanished {
            store.forget_tombstone(folder, uid);
            if let Some(id) = held.remove(&uid)
                && store.drop_message(id).is_ok()
            {
                report.removed = report.removed.saturating_add(1);
            }
        }
        for (uid, flags) in f.flags {
            let (seen, flagged) = (has(&flags, "\\Seen"), has(&flags, "\\Flagged"));
            let Some(&id) = held.get(&uid) else { continue };
            let Ok(m) = store.message_mut(id) else { continue };
            let Some(r) = m.remote.as_mut() else { continue };
            if (r.seen, r.flagged) == (seen, flagged) {
                continue;
            }
            // Take the server's value unless it was changed here and not sent yet.
            if m.seen == r.seen {
                m.seen = seen;
            }
            if m.flagged == r.flagged {
                m.flagged = flagged;
            }
            r.seen = seen;
            r.flagged = flagged;
            report.updated = report.updated.saturating_add(1);
        }
        // Tinta: a header-only message gets its text.
        for (uid, raw) in f.bodies {
            let Some(&id) = held.get(&uid) else { continue };
            match store.parse_mail(&raw, folder) {
                Ok(full) => {
                    if let Ok(m) = store.message_mut(id) {
                        m.fill_from(full);
                        report.updated = report.updated.saturating_add(1);
                    }
                }
                Err(e) => report.errors.push(format!("{} UID {uid}: {e}", f.path)),
            }
        }
        for n in f.new {
            if held.contains_key(&n.uid) {
                continue;
            }
            let mut m = match store.parse_mail(&n.raw, folder) {
                Ok(m) => m,
                Err(e) => {
                    report.errors.push(format!("{} UID {}: {e}", f.path, n.uid));
                    continue;
                }
            };
            let (seen, flagged) = (has(&n.flags, "\\Seen"), has(&n.flags, "\\Flagged"));
            m.seen = seen;
            m.flagged = flagged;
            m.partial = n.partial;
            m.remote = Some(RemoteRef { folder, uid: n.uid, seen, flagged, id: n.id });
            if let Ok(id) = store.add_message(m) {
                held.insert(n.uid, id);
                report.added = report.added.saturating_add(1);
                if inbox_seen_before && n.arrived {
                    report.arrived.push(id);
                }
            }
        }
    }
    report
}
