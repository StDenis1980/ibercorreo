//! The engine, L4: a [`Session`] holds the store, what is selected and the undo history, and every
//! user-visible action is a command in [`commands::REGISTRY`] (id, label, ribbon group, shortcut,
//! parameter doc, `run`). The interface, the CLI and MCP (`ibercorreo-cli mcp`) all dispatch by id, so anything a
//! person can click a script can do too. Programmatic calls never open dialogs.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod addresses;
pub mod attach_reminder;
pub mod attachments;
pub mod birthdays;
pub mod commands;
pub mod conversations;
pub mod export;
pub mod instance;
pub mod keys;
pub mod mailto;
pub mod pst;
pub mod sample;
pub mod series;

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::Arc;

use ibercorreo_core::{AccountId, Date, DateTime, Error, EventId, FolderId, FolderRole, Message, MessageId, Result, Zone};
use ibercorreo_store::Store;
use serde_json::Value;

/// How many steps undo goes back.
pub const UNDO_DEPTH: usize = 50;
/// The most messages one conversation lists.
pub const MAX_CONVERSATION: usize = 500;

/// Which of the three Outlook-style views is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum View {
    Mail,
    Calendar,
    Contacts,
}

/// How much time the calendar shows at once, as Outlook's Day, Work Week, Week and Month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CalendarMode {
    Day,
    WorkWeek,
    Week,
    Month,
}

impl CalendarMode {
    pub fn id(self) -> &'static str {
        match self {
            CalendarMode::Day => "day",
            CalendarMode::WorkWeek => "workWeek",
            CalendarMode::Week => "week",
            CalendarMode::Month => "month",
        }
    }
}

/// Which mail a search looks through, as Outlook's search scope; the mailbox and the folder are
/// the selected folder's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchScope {
    #[default]
    All,
    Mailbox,
    Folder,
}

impl SearchScope {
    pub const ALL: [SearchScope; 3] = [SearchScope::All, SearchScope::Mailbox, SearchScope::Folder];

    pub fn id(self) -> &'static str {
        match self {
            SearchScope::All => "all",
            SearchScope::Mailbox => "mailbox",
            SearchScope::Folder => "folder",
        }
    }

    pub fn from_id(id: &str) -> Option<SearchScope> {
        SearchScope::ALL.into_iter().find(|s| s.id().eq_ignore_ascii_case(id.trim()))
    }
}

#[derive(Debug, Clone)]
pub struct Session {
    pub store: Store,
    /// Where `file.save` writes; `None` until saved once or opened from a file.
    pub path: Option<PathBuf>,
    pub view: View,
    /// The open folder. With [`Session::all_inboxes`] it is the Inbox of the open message's
    /// account (else the first account's), so new mail and replies go from there.
    pub folder: FolderId,
    /// Tinta: All Inboxes is open: the list shows every account's Inbox together, as Outlook's
    /// does. A command that opens a folder other than an Inbox closes it.
    pub all_inboxes: bool,
    pub message: Option<MessageId>,
    pub event: Option<EventId>,
    /// The day the calendar view is centred on.
    pub day: Date,
    /// Day, work week, week or month.
    pub calendar_mode: CalendarMode,
    pub search: String,
    /// Tinta: how dates are written in what the engine composes (a reply's quote line); the front
    /// end sets it from the language. Default: `2026-12-29`.
    pub date_style: ibercorreo_core::DateStyle,
    /// The line above a quoted message, with `{when}` and `{who}`: set by the front end in the
    /// language of the interface.
    pub quote_line: String,
    /// What `{time}` stands for in `status`, when it says so.
    pub status_time: String,
    /// Where `search` looks.
    pub search_scope: SearchScope,
    /// Set by commands that change the store; cleared by `file.save`.
    pub dirty: bool,
    /// The last status line (what the last command did), for the status bar.
    pub status: String,
    /// Set by `account.sync`: the front end runs the sync (it owns the network) and clears it.
    pub sync_requested: bool,
    /// Tinta Office: `help.whatsNew` asked the window to open What's new (the window takes it).
    pub whats_new_requested: bool,
    /// Tinta Office: `help.checkForUpdates` asked the window to look for a new version (the window
    /// takes it).
    pub update_check_requested: bool,
    /// Show HTML mail as its plain text (`view.plainText`).
    pub plain_text: bool,
    /// Tinta: messages whose pictures on the web the person asked to load in this session
    /// (`message.loadPictures`).
    pub pictures_shown: std::collections::HashSet<MessageId>,
    /// Tinta: header-only messages whose text the person asked for (`message.download`), fetched
    /// at the next Send/Receive.
    pub bodies_wanted: std::collections::HashSet<MessageId>,
    /// Tinta: the original source of messages being moved to another account, fetched from their
    /// own server and kept here (not saved) until the target's server has taken the copy.
    pub transfer_raw: std::collections::HashMap<MessageId, Vec<u8>>,
    /// The current time in UTC, set by the front end (the engine never reads the clock, so it runs
    /// the same in tests, scripts and wasm).
    now: DateTime,
    /// The first time the front end set (UTC): when this run began. A letter whose send time is
    /// before it passed while the program was closed.
    opened_at: Option<DateTime>,
    /// The computer's zone, set by the front end (UTC until it does).
    system_zone: Zone,
    /// The zone times are shown in: the store's choice, else the computer's. Kept in step with
    /// the store after every command.
    zone: Zone,
    /// Shared, so the copy of the session each command starts from does not copy the history.
    undo: Vec<Arc<Store>>,
    redo: Vec<Arc<Store>>,
}

/// How long after its Undo-send time a letter still goes without asking (the program was closed
/// right after Send and is opened again soon).
const UNDO_GRACE_SECONDS: i64 = 15 * 60;

impl Session {
    pub fn new(store: Store, today: Date) -> Session {
        let folder = store.folder_by_role(store.first_account(), FolderRole::Inbox).unwrap_or(FolderId(0));
        let mut s = Session {
            store,
            path: None,
            view: View::Mail,
            folder,
            all_inboxes: false,
            message: None,
            event: None,
            day: today,
            calendar_mode: CalendarMode::Month,
            search: String::new(),
            date_style: ibercorreo_core::DateStyle::ISO,
            quote_line: "On {when}, {who} wrote:".into(),
            status_time: String::new(),
            search_scope: SearchScope::All,
            dirty: false,
            status: String::new(),
            sync_requested: false,
            whats_new_requested: false,
            update_check_requested: false,
            plain_text: false,
            pictures_shown: std::collections::HashSet::new(),
            bodies_wanted: std::collections::HashSet::new(),
            transfer_raw: std::collections::HashMap::new(),
            now: DateTime::midnight(today),
            opened_at: None,
            system_zone: Zone::utc(),
            zone: Zone::utc(),
            undo: Vec::new(),
            redo: Vec::new(),
        };
        s.refresh_zone();
        s
    }

    /// Run command `id` with `params` (a JSON object; `null` counts as `{}`).
    ///
    /// An unknown id or bad parameter is an `Err`. A panic that escapes a command is turned into an
    /// error and the store is put back as it was: a safety net, not a licence.
    pub fn run(&mut self, id: &str, params: &Value) -> Result<Value> {
        let out = self.run_inner(id, params);
        self.refresh_zone();
        if self.all_inboxes && !self.store.folder(self.folder).is_ok_and(|f| f.role == FolderRole::Inbox) {
            self.all_inboxes = false;
        }
        out
    }

    fn run_inner(&mut self, id: &str, params: &Value) -> Result<Value> {
        let spec = commands::find(id).ok_or_else(|| Error::not_found("command", id))?;
        let empty = Value::Object(serde_json::Map::new());
        let params = if params.is_null() { &empty } else { params };
        if !params.is_object() {
            return Err(Error::invalid("params", "expected a JSON object"));
        }
        let before = self.clone();
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| (spec.run)(self, params)));
        match outcome {
            Ok(Ok(v)) => {
                if spec.edits && self.store != before.store {
                    self.undo.push(Arc::new(before.store));
                    if self.undo.len() > UNDO_DEPTH {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                    self.dirty = true;
                }
                Ok(v)
            }
            Ok(Err(e)) => {
                *self = before;
                self.status = e.to_string();
                Err(e)
            }
            Err(_) => {
                *self = before;
                let e = Error::invalid("command", format!("{id} failed unexpectedly; nothing was changed"));
                self.status = e.to_string();
                Err(e)
            }
        }
    }

    /// What message `id`'s meeting invitation (or reply, or cancellation) says, if it has one
    /// that can be read.
    /// Tinta: whether message `id` may load its pictures from the web: the person asked for it
    /// in this session, or always for its sender (`message.loadPictures`).
    pub fn pictures_allowed(&self, id: MessageId) -> bool {
        if self.pictures_shown.contains(&id) {
            return true;
        }
        let sender = self.store.message(id).ok().and_then(|m| m.from.as_ref()).map(|a| a.email.to_lowercase());
        sender.is_some_and(|s| self.store.pictures_from.contains(&s))
    }

    pub fn invite_info(&self, id: MessageId) -> Option<commands::InviteInfo> {
        let m = self.store.message(id).ok()?;
        // Read from disk only for a message that has one.
        if !m.has_invite() {
            return None;
        }
        commands::invite_info(self, m, &*self.store.content(id).ok()?)
    }

    /// The first and last day the calendar shows: the day; the working days or the whole of its
    /// week; or the first and last of its month.
    pub fn calendar_range(&self) -> (Date, Date) {
        match self.calendar_mode {
            CalendarMode::Month => {
                let first = self.day.first_of_month();
                let days = i64::from(ibercorreo_core::date::days_in_month(first.year(), first.month())) - 1;
                (first, first.add_days(days).unwrap_or(first))
            }
            _ => {
                let days = self.calendar_days();
                let first = days.first().copied().unwrap_or(self.day);
                (first, days.last().copied().unwrap_or(first))
            }
        }
    }

    /// Tinta: the days the day and week views show as columns: the day; the working days of its
    /// week (`Store::work_days`); or its whole week. Weeks start on `Store::week_start`.
    pub fn calendar_days(&self) -> Vec<Date> {
        let week: Vec<Date> = (0..7).filter_map(|n| self.week_start_of(self.day).add_days(n).ok()).collect();
        match self.calendar_mode {
            CalendarMode::Day | CalendarMode::Month => vec![self.day],
            CalendarMode::Week => week,
            CalendarMode::WorkWeek => week.into_iter().filter(|d| self.store.is_work_day(d.weekday().index())).collect(),
        }
    }

    /// The first day of the week `day` falls in, as the person starts weeks (`Store::week_start`).
    pub fn week_start_of(&self, day: Date) -> Date {
        let back = (i64::from(day.weekday().index()) - i64::from(self.store.week_start())).rem_euclid(7);
        day.add_days(-back).unwrap_or(day)
    }

    /// The zone times are shown in.
    pub fn zone(&self) -> &Zone {
        &self.zone
    }

    /// Tell the session the computer's zone. Front ends call this at start.
    pub fn set_system_zone(&mut self, zone: Zone) {
        self.system_zone = zone;
        self.refresh_zone();
    }

    pub fn system_zone(&self) -> &Zone {
        &self.system_zone
    }

    fn refresh_zone(&mut self) {
        let chosen = self.store.time_zone.as_deref().and_then(Zone::named);
        let zone = chosen.unwrap_or_else(|| self.system_zone.clone());
        if zone != self.zone {
            self.zone = zone;
        }
    }

    /// Now, as wall-clock time in the zone times are shown in.
    pub fn local_now(&self) -> DateTime {
        self.zone.from_utc(self.now)
    }

    /// Today's date where the person is.
    /// Tinta: the contacts' birthdays from `from` to `to` as the calendar shows them: none while
    /// they are hidden ([`birthdays`]).
    pub fn birthdays_between(&self, from: Date, to: Date) -> Vec<birthdays::Birthday> {
        if self.store.hide_birthdays {
            return Vec::new();
        }
        birthdays::between(&self.store, from, to).unwrap_or_default()
    }

    pub fn today(&self) -> Date {
        self.local_now().date
    }

    pub fn now(&self) -> DateTime {
        self.now
    }

    /// Set the clock (UTC). Front ends call this before running commands.
    pub fn set_now(&mut self, now: DateTime) {
        let before = self.now;
        let first = self.opened_at.is_none();
        if first {
            self.opened_at = Some(now);
        }
        self.now = now;
        // A letter whose time has just come is sent now, not at the next timer (checked as the
        // clock moves, so an Undo send of a few seconds is not held for a minute).
        if !first && before != now && self.letters_came_due(before, now) {
            self.sync_requested = true;
            self.status = "The time of a letter has come: sending it".into();
        }
    }

    /// Tests: pretend this run began at `t`.
    #[cfg(test)]
    pub(crate) fn opened_at_for_test(&mut self, t: DateTime) {
        self.opened_at = Some(t);
    }

    /// Where a letter in the Outbox stands against its send time: `None` for one that is not
    /// scheduled (it goes at the next sync).
    pub fn schedule_of(&self, m: &Message) -> Option<commands::Schedule> {
        let at = m.send_at?;
        let opened = self.opened_at.unwrap_or(self.now);
        // A letter held only for Undo send (a few seconds after Send) is one the person meant to
        // send: closing the program inside those seconds does not make it a missed one. Only if the
        // program is back soon: a letter that waited longer (days) is shown as missed, never sent
        // without the person seeing it first.
        let undo_wait = m.date.is_some_and(|sent| at.to_unix().saturating_sub(sent.to_unix()) <= i64::from(ibercorreo_store::MAX_UNDO_SEND))
            && opened.to_unix().saturating_sub(at.to_unix()) <= UNDO_GRACE_SECONDS;
        Some(if at <= opened && !undo_wait {
            commands::Schedule::Missed(at)
        } else if at <= self.now {
            commands::Schedule::Due(at)
        } else {
            commands::Schedule::Waiting(at)
        })
    }

    fn letters_came_due(&self, before: DateTime, now: DateTime) -> bool {
        self.store
            .accounts
            .iter()
            .filter_map(|a| self.store.folder_by_role(a.id, FolderRole::Outbox).ok())
            .flat_map(|f| self.store.messages_in(f))
            .any(|m| m.send_at.is_some_and(|at| at > before && at <= now && Some(at) > self.opened_at))
    }

    /// Tinta: every account's Inbox, in the order of the accounts.
    pub fn inboxes(&self) -> Vec<FolderId> {
        let mut v: Vec<FolderId> = self.store.accounts.iter().filter_map(|a| self.store.folder_by_role(a.id, FolderRole::Inbox).ok()).collect();
        if v.is_empty() {
            v.extend(self.store.folder_by_role(self.store.first_account(), FolderRole::Inbox).ok());
        }
        v
    }

    /// Tinta: the messages the list shows: the open folder's, or with All Inboxes every Inbox's,
    /// newest first.
    pub fn listed(&self) -> Vec<&ibercorreo_core::Message> {
        let mut v = if self.all_inboxes { self.store.messages_in_any(&self.inboxes()) } else { self.store.messages_in(self.folder) };
        match self.store.list_filter.as_deref() {
            Some("unread") => v.retain(|m| !m.seen),
            Some("flagged") => v.retain(|m| m.flagged),
            Some("attachments") => v.retain(|m| !m.attachments.is_empty()),
            _ => {}
        }
        // The lists come newest first; the sorts below are stable, so equal keys keep that order.
        let name = |m: &ibercorreo_core::Message| m.from.as_ref().map(|a| a.display().to_string().to_lowercase()).unwrap_or_default();
        match self.store.list_sort.as_deref() {
            Some("oldest") => v.reverse(),
            Some("sender") => v.sort_by_cached_key(|m| name(m)),
            Some("subject") => v.sort_by_cached_key(|m| m.subject.to_lowercase()),
            Some("unread") => v.sort_by_key(|m| m.seen),
            Some("flagged") => v.sort_by_key(|m| !m.flagged),
            _ => {}
        }
        v
    }

    /// Tinta: whether `folder` is shown in the list now.
    pub fn shows_folder(&self, folder: FolderId) -> bool {
        if self.all_inboxes { self.inboxes().contains(&folder) } else { folder == self.folder }
    }

    /// The messages `query` finds in the current scope, newest first.
    pub fn search_results(&self, query: &str) -> Vec<&ibercorreo_core::Message> {
        self.search_with(query, true).unwrap_or_default()
    }

    /// Tinta: [`Session::search_results`] for the window, which must not wait: `None` while the
    /// search index is busy or still reading the mail ([`ibercorreo_store::Store::try_search_on`]).
    pub fn try_search_results(&self, query: &str) -> Option<Vec<&ibercorreo_core::Message>> {
        self.search_with(query, false)
    }

    fn search_with(&self, query: &str, wait: bool) -> Option<Vec<&ibercorreo_core::Message>> {
        let find = |scope| {
            if wait {
                Some(self.store.search_on(query, scope, Some(self.today())))
            } else {
                self.store.try_search_on(query, scope, Some(self.today()))
            }
        };
        if self.all_inboxes && self.search_scope == SearchScope::Folder {
            let inboxes = self.inboxes();
            let mut found = find(ibercorreo_store::search::Scope::All)?;
            found.retain(|m| inboxes.contains(&m.folder));
            return Some(found);
        }
        let scope = match self.search_scope {
            SearchScope::All => ibercorreo_store::search::Scope::All,
            SearchScope::Mailbox => match self.store.account_of(self.folder) {
                Ok(a) => ibercorreo_store::search::Scope::Account(a),
                Err(_) => ibercorreo_store::search::Scope::All,
            },
            SearchScope::Folder => ibercorreo_store::search::Scope::Folder(self.folder),
        };
        find(scope)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn undo(&mut self) -> Result<()> {
        let prev = self.undo.pop().ok_or_else(|| Error::invalid("undo", "nothing to undo"))?;
        let cur = std::mem::replace(&mut self.store, Arc::unwrap_or_clone(prev));
        self.redo.push(Arc::new(cur));
        self.fix_selection();
        self.dirty = true;
        Ok(())
    }

    fn redo(&mut self) -> Result<()> {
        let next = self.redo.pop().ok_or_else(|| Error::invalid("redo", "nothing to redo"))?;
        let cur = std::mem::replace(&mut self.store, Arc::unwrap_or_clone(next));
        self.undo.push(Arc::new(cur));
        self.fix_selection();
        self.dirty = true;
        Ok(())
    }

    /// The account the open folder belongs to: where new mail is written from, and what
    /// Account settings shows.
    pub fn current_account(&self) -> AccountId {
        self.store.account_of(self.folder).unwrap_or_else(|_| self.store.first_account())
    }

    /// `account`'s folder with `role`, else the current account's.
    pub fn role_folder(&self, account: Option<AccountId>, role: FolderRole) -> Result<FolderId> {
        self.store.folder_by_role(account.unwrap_or_else(|| self.current_account()), role)
    }

    /// What a mail sync of `account` needs from the store: run [`ibercorreo_sync::run`] with it on
    /// a connection (off the interface thread), then give the result to [`Session::apply_sync`].
    pub fn sync_state(&self, account: AccountId) -> ibercorreo_sync::State {
        let mut state = ibercorreo_sync::state(&self.store, account);
        // Tinta: the text of header-only messages the person opened.
        for id in &self.bodies_wanted {
            let Ok(m) = self.store.message(*id) else { continue };
            let Some(r) = m.remote.as_ref().filter(|_| m.partial) else { continue };
            let Ok(folder) = self.store.folder(r.folder) else { continue };
            if self.store.account_of(r.folder).ok() != Some(account) {
                continue;
            }
            if let Some(remote) = &folder.remote {
                state.bodies.push((remote.path.clone(), r.uid));
            }
        }
        // Tinta: moves to another account. A synced message goes as the server holds it: the
        // source account's sync fetches it first, the target's sync then copies it. A message that
        // exists only here is written out from what is stored.
        for t in self.store.transfers() {
            let Ok(m) = self.store.message(t.message) else { continue };
            if let Some(r) = &m.remote {
                let Ok(from) = self.store.folder(r.folder) else { continue };
                if self.store.account_of(r.folder).ok() == Some(account)
                    && !self.transfer_raw.contains_key(&t.message)
                    && let Some(remote) = &from.remote
                {
                    state.sources.push(ibercorreo_sync::Source {
                        message: t.message,
                        path: remote.path.clone(),
                        uid_validity: remote.uid_validity,
                        uid: r.uid,
                    });
                }
            }
            let Ok(folder) = self.store.folder(t.to) else { continue };
            if self.store.account_of(t.to).ok() != Some(account) {
                continue;
            }
            let raw = match (&m.remote, self.transfer_raw.get(&t.message)) {
                (Some(_), Some(raw)) => raw.clone(),
                (Some(_), None) => continue,
                (None, _) => match commands::render(self, t.message) {
                    Ok(raw) => raw.into_bytes(),
                    Err(_) => continue,
                },
            };
            let Some(remote) = &folder.remote else { continue };
            state.uploads.push(ibercorreo_sync::Upload { message: t.message, path: remote.path.clone(), seen: m.seen, flagged: m.flagged, raw });
        }
        state
    }

    /// Tinta: the first day whose mail is downloaded whole; older mail comes as its header
    /// (`account.fullMail`). `None`: all mail whole.
    pub fn full_since(&self) -> Option<Date> {
        let months = self.store.full_months.filter(|m| *m > 0)?;
        self.today().add_months(-i32::try_from(months).ok()?).ok()
    }

    /// Tinta: the messages of `id`'s conversation, newest first, in every folder of its account
    /// (at most [`MAX_CONVERSATION`]). `id` is among them.
    pub fn conversation_of(&self, id: MessageId) -> Result<Vec<MessageId>> {
        let account = self.store.folder(self.store.message(id)?.folder)?.account;
        let folders: std::collections::HashSet<FolderId> = self.store.folders_of(account).iter().map(|f| f.id).collect();
        let all: Vec<&Message> = self.store.all_messages().filter(|m| folders.contains(&m.folder)).collect();
        let mut found: Vec<&Message> = ibercorreo_core::mail::conversations(&all)
            .into_iter()
            .find(|g| g.iter().any(|&i| all.get(i).is_some_and(|m| m.id == id)))
            .map(|g| g.into_iter().filter_map(|i| all.get(i).copied()).collect())
            .unwrap_or_default();
        found.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        found.truncate(MAX_CONVERSATION);
        Ok(found.into_iter().map(|m| m.id).collect())
    }

    /// The limits of a sync: [`Self::full_since`] over the defaults.
    pub fn sync_limits(&self) -> ibercorreo_sync::Limits {
        let max_whole_bytes = self.store.whole_max_kb.filter(|k| *k > 0).map(|k| k.saturating_mul(1024));
        ibercorreo_sync::Limits { full_since: self.full_since(), max_whole_bytes, ..ibercorreo_sync::Limits::default() }
    }

    /// Fold `account`'s sync result into the store. Undo history is cleared: stepping back past a
    /// sync would bring back mail the server has since changed. (Operation-level undo will lift
    /// this; `docs/gaps.md`.)
    pub fn apply_sync(&mut self, account: AccountId, mut batch: ibercorreo_sync::Batch) -> ibercorreo_sync::Report {
        // Tinta: originals fetched for a move to another account wait here (not saved) for the
        // target's sync; one that could not be had cancels the move, and the message stays.
        let mut refused = Vec::new();
        for (id, got) in std::mem::take(&mut batch.sources) {
            match got {
                Ok(raw) => {
                    self.transfer_raw.insert(id, raw);
                }
                Err(e) => {
                    self.store.cancel_transfer(id);
                    refused.push(format!("message {} was not moved to the other account: {e}", id.0));
                }
            }
        }
        batch.errors.extend(refused);
        let report = ibercorreo_sync::apply(&mut self.store, account, batch);
        let store = &self.store;
        self.transfer_raw.retain(|id, _| store.transfers().iter().any(|t| t.message == *id));
        let store = &self.store;
        self.bodies_wanted.retain(|id| store.message(*id).is_ok_and(|m| m.partial));
        let rules = self.store.run_rules(&report.arrived, None);
        self.undo.clear();
        self.redo.clear();
        self.dirty = true;
        self.fix_selection();
        let who = if self.store.accounts.len() > 1 {
            self.store.account(account).map(|a| format!(" {}", a.address.email)).unwrap_or_default()
        } else {
            String::new()
        };
        self.status = format!("Synced{who}: {} new, {} updated, {} removed", report.added, report.updated, report.removed);
        if report.remaining > 0 {
            self.status.push_str(&format!(", {} more on the server still to download", report.remaining));
        }
        if !report.errors.is_empty() {
            self.status.push_str(&format!(" ({} problems)", report.errors.len()));
        }
        if rules.matched > 0 {
            self.status.push_str(&format!("; {}", commands::rules_status(&rules)));
        }
        report
    }

    /// What a calendar sync needs from the store ([`ibercorreo_sync::calendar::run`]).
    pub fn calendar_sync_state(&self) -> ibercorreo_sync::calendar::State {
        ibercorreo_sync::calendar::state(&self.store, self.now)
    }

    /// Fold a calendar sync into the store. Undo history is cleared, as for mail.
    pub fn apply_calendar_sync(&mut self, batch: ibercorreo_sync::calendar::Batch) -> ibercorreo_sync::calendar::Report {
        let report = ibercorreo_sync::calendar::apply(&mut self.store, batch);
        self.undo.clear();
        self.redo.clear();
        self.dirty = true;
        self.fix_selection();
        let changes = report.added.saturating_add(report.updated).saturating_add(report.removed).saturating_add(report.sent);
        let mut line = format!("calendars: {} new, {} updated, {} removed", report.added, report.updated, report.removed);
        if report.sent > 0 {
            line.push_str(&format!(", {} sent", report.sent));
        }
        if report.conflicts > 0 {
            line.push_str(&format!(", {} changed on the server too (the server's copy was kept)", report.conflicts));
        }
        if changes > 0 || !report.errors.is_empty() {
            self.status = if self.status.starts_with("Synced") { format!("{}; {line}", self.status) } else { format!("Synced {line}") };
        }
        if !report.errors.is_empty() {
            self.status.push_str(&format!(" ({} calendar problems)", report.errors.len()));
        }
        report
    }

    /// What a contact sync needs from the store ([`ibercorreo_sync::contacts::run`]).
    pub fn contacts_sync_state(&self) -> ibercorreo_sync::contacts::State {
        ibercorreo_sync::contacts::state(&self.store)
    }

    /// Fold a contact sync into the store. Undo history is cleared, as for mail.
    pub fn apply_contacts_sync(&mut self, batch: ibercorreo_sync::contacts::Batch) -> ibercorreo_sync::contacts::Report {
        let report = ibercorreo_sync::contacts::apply(&mut self.store, batch);
        self.undo.clear();
        self.redo.clear();
        self.dirty = true;
        self.fix_selection();
        let changes = report.added.saturating_add(report.updated).saturating_add(report.removed).saturating_add(report.sent);
        let mut line = format!("contacts: {} new, {} updated, {} removed", report.added, report.updated, report.removed);
        if report.sent > 0 {
            line.push_str(&format!(", {} sent", report.sent));
        }
        if report.conflicts > 0 {
            line.push_str(&format!(", {} changed on the server too (the server's copy was kept)", report.conflicts));
        }
        if changes > 0 || !report.errors.is_empty() {
            self.status = if self.status.starts_with("Synced") { format!("{}; {line}", self.status) } else { format!("Synced {line}") };
        }
        if !report.errors.is_empty() {
            self.status.push_str(&format!(" ({} contact problems)", report.errors.len()));
        }
        report
    }

    /// The server mailbox that holds `account`'s sent copies, once its Sent folder is linked to one.
    pub fn sent_path(&self, account: AccountId) -> Option<String> {
        let sent = self.store.folder_by_role(account, FolderRole::Sent).ok()?;
        self.store.folder(sent).ok()?.remote.as_ref().map(|r| r.path.clone())
    }

    /// `account`'s Outbox, rendered for sending ([`ibercorreo_sync::outbox::send`]). Messages that
    /// cannot be written (no recipients) are left out; `message.send` already refuses those.
    pub fn outbox(&self, account: AccountId) -> Vec<ibercorreo_sync::outbox::Outgoing> {
        let Ok(outbox) = self.store.folder_by_role(account, FolderRole::Outbox) else { return Vec::new() };
        let mut out = Vec::new();
        for m in self.store.messages_in(outbox) {
            // Waiting for its time, or its time passed while the program was closed: it stays.
            if matches!(self.schedule_of(m), Some(commands::Schedule::Waiting(_) | commands::Schedule::Missed(_))) {
                continue;
            }
            let Ok(raw) = commands::render(self, m.id) else { continue };
            let from = m.from.clone().unwrap_or_else(|| commands::the_user(self, account)).email;
            let to = m.to.iter().chain(&m.cc).chain(&m.bcc).map(|a| a.email.clone()).collect();
            out.push(ibercorreo_sync::outbox::Outgoing { id: m.id, from, to, raw: raw.into_bytes() });
        }
        out
    }

    /// Record what sending did: sent mail leaves the Outbox (into Sent, or dropped when the
    /// server's Sent has the copy, which the next sync brings back), mail refused for good goes
    /// back to Drafts, the rest stays queued. Undo history is cleared, so undo can never put a sent
    /// message back in the Outbox to be sent twice.
    pub fn apply_sent(&mut self, results: &[ibercorreo_sync::outbox::Sent]) {
        use ibercorreo_sync::outbox::Outcome;
        let (mut sent, mut later, mut failed) = (0usize, 0usize, Vec::new());
        for r in results {
            // Into the Sent or Drafts of the account it was sent from.
            let account = self.store.message(r.id).and_then(|m| self.store.account_of(m.folder));
            let (sent_to, drafts) = match account {
                Ok(a) => (self.store.folder_by_role(a, FolderRole::Sent), self.store.folder_by_role(a, FolderRole::Drafts)),
                Err(e) => (Err(e.clone()), Err(e)),
            };
            let outcome = match &r.outcome {
                Outcome::Sent { saved: true } => self.store.drop_message(r.id).map(drop),
                Outcome::Sent { saved: false } => sent_to.and_then(|to| self.store.move_message(r.id, to)).map(drop),
                Outcome::Later(_) => Ok(()),
                Outcome::Failed(why) => {
                    failed.push(why.clone());
                    drafts.and_then(|to| self.store.move_message(r.id, to)).map(drop)
                }
            };
            if !matches!(r.outcome, Outcome::Later(_))
                && let Ok(m) = self.store.message_mut(r.id)
            {
                m.send_at = None;
            }
            match (&r.outcome, outcome) {
                (Outcome::Sent { .. }, Ok(())) => {
                    sent = sent.saturating_add(1);
                    if let Ok(m) = self.store.message_mut(r.id) {
                        m.seen = true;
                    }
                }
                (Outcome::Later(_), _) => later = later.saturating_add(1),
                _ => {}
            }
        }
        self.undo.clear();
        self.redo.clear();
        self.dirty = true;
        self.fix_selection();
        self.status = format!("Sent {sent}");
        if later > 0 {
            self.status.push_str(&format!(", {later} waiting in Outbox"));
        }
        if let Some(why) = failed.first() {
            self.status.push_str(&format!(", {} back in Drafts: {why}", failed.len()));
        }
    }

    /// Drop a selection that no longer exists (after undo, delete or a move).
    fn fix_selection(&mut self) {
        if self.store.folder(self.folder).is_err() {
            self.folder = self.store.folder_by_role(self.store.first_account(), FolderRole::Inbox).unwrap_or(FolderId(0));
        }
        if let Some(m) = self.message
            && self.store.message(m).map(|m| !self.shows_folder(m.folder)).unwrap_or(true)
        {
            self.message = None;
        }
        if let Some(e) = self.event
            && self.store.event(e).is_err()
        {
            self.event = None;
        }
    }
}

#[cfg(test)]
mod tests;

/// Tinta: the words of the search `query` a message list marks as found.
pub fn found_words(query: &str) -> Vec<String> {
    ibercorreo_store::search::highlight_words(query)
}

/// Tinta: the character ranges of `text` where one of `words` (already folded) occurs.
pub fn found_marks(text: &str, words: &[String]) -> Vec<(usize, usize)> {
    if words.is_empty() {
        return Vec::new();
    }
    // The folded characters, and which character of `text` each came from (a fold can make two).
    let mut folded: Vec<char> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    for (i, c) in text.chars().take(400).enumerate() {
        for f in ibercorreo_store::search::fold(&c.to_string()).chars() {
            folded.push(f);
            owner.push(i);
        }
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for word in words {
        let w: Vec<char> = word.chars().collect();
        if w.is_empty() || w.len() > folded.len() {
            continue;
        }
        for start in 0..=folded.len() - w.len() {
            if folded.get(start..start + w.len()) == Some(w.as_slice())
                && let (Some(&a), Some(&b)) = (owner.get(start), owner.get(start + w.len() - 1))
            {
                out.push((a, b + 1));
            }
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod found_tests {
    use super::*;

    #[test]
    fn accents_and_case_do_not_hide_a_word_and_the_range_is_in_the_original_text() {
        let found = found_marks("Hola José, nos vemos", &["jose".to_string()]);
        assert_eq!(found, [(5, 9)]);
        assert!(found_marks("nothing here", &["jose".to_string()]).is_empty());
        assert_eq!(found_marks("ana y Ana", &["ana".to_string()]).len(), 2);
        assert_eq!(found_words("from:Ana -spam is:unread José"), ["ana", "jose"]);
    }
}
