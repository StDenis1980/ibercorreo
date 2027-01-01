//! The Tinta Correo desktop app.
//!
//! ```text
//! ibercorreo [--sample] [--store FILE] [--view mail|calendar|contacts|day|workweek|week|month] [FILE.eml | FILE.msg | FILE.pst | FILE.ics | FILE.vcf | file://… | mailto:…]...
//! ```
//!
//! The mailbox is one store file in the platform's data folder (`--store` picks another).
//! `--sample` opens the sample mailbox instead, without touching the store. `.eml`, `.ics` and
//! `.vcf` files on the command line (or from the file manager's "Open with", also as `file://`
//! URIs) are imported, and each `mailto:` link opens a new draft (`message.composeMailto`).
//! While a window is open on the mailbox, a later start hands its files and links to that window
//! and exits (`single_instance`).
//!
//! Send/Receive runs on a background thread (`ibercorreo_net::job`, one job per account, one
//! after another), at start, every five minutes and on request; each account's result is applied
//! to the session on the interface thread as it comes. While a folder still has mail on the
//! server to download (a sync takes the newest few hundred), another Send/Receive follows at
//! once. Passwords live in the system's credential store, never in the store file; so do OAuth
//! accounts' refresh tokens (Gmail, Microsoft 365: signed in through the browser on a thread of
//! its own, `ibercorreo_net::oauth`), whose access tokens are renewed as they run out. Once a sync has
//! signed in to an account, another thread keeps an IMAP `IDLE` session on its Inbox, so new mail
//! starts a Send/Receive at once. `IBERCORREO_CA`
//! names a DER certificate to trust instead of the system's (a company CA, or a test server).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gnome_calendar;
mod goa;
mod single_instance;
mod tinta_feedback_send;
mod tinta_report;
mod tinta_update_check;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ibercorreo_core::mail::{KEYRING_SERVICE, OAUTH_KEYRING_SERVICE};
use ibercorreo_core::{AccountId, Date, DateTime};
use ibercorreo_engine::Session;
use ibercorreo_net::oauth::{self, Credential};
use ibercorreo_store::Store;
use ibercorreo_ui_egui::{App, NAME};

/// Largest file imported from the command line.
const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;
/// How often unsaved changes are written while the app runs.
const AUTOSAVE: Duration = Duration::from_secs(20);
/// Tinta: a search waiting for the index starts another warm-up at most this often (#108).
const WARM_AGAIN_AFTER: Duration = Duration::from_secs(5);

/// The time between automatic Send/Receives for a period in minutes; `None` for 0 (none).
fn auto_sync_every(minutes: u32) -> Option<Duration> {
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

fn now() -> DateTime {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    DateTime::from_unix(i64::try_from(secs).unwrap_or(0)).unwrap_or(DateTime::midnight(Date::EPOCH))
}

/// Where Export everything writes: the Documents folder (also where OneDrive keeps it on
/// Windows), else the home folder. Inside Flatpak, which grants no folder outside the app's own,
/// an `Exports` folder in the app's data folder, which the file manager opens from outside.
fn export_parent(env: &dyn Fn(&str) -> Option<PathBuf>, is_dir: &dyn Fn(&std::path::Path) -> bool) -> Option<PathBuf> {
    if env("FLATPAK_ID").is_some() {
        return ibercorreo_engine::instance::data_dir().map(|d| d.join("Exports"));
    }
    let home = env("USERPROFILE").filter(|_| cfg!(windows)).or_else(|| env("HOME"))?;
    [home.join("Documents"), home.join("OneDrive").join("Documents")].into_iter().find(|d| is_dir(d)).or(Some(home))
}

/// Hand the file at `path` to the program the system opens its kind of file with (never a shell:
/// the path is one argument). Inside Flatpak, `xdg-open` goes through the OpenURI portal.
/// On Windows through shell32's `ShellExec_RunDLL`: rundll32 calls its wide (`…W`) form, so a
/// name in Cyrillic or any other script arrives whole. url.dll's `FileProtocolHandler` has only
/// an ANSI form, which turned such a name into question marks, and nothing opened.
fn open_file(path: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(target_os = "windows") {
        let mut c = Command::new("rundll32");
        c.arg("shell32.dll,ShellExec_RunDLL");
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    c.arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|e| format!("could not open it: {e}"))
}

/// Where the store lives (`ibercorreo_engine::instance::data_dir`, shared with the CLI).
fn data_dir() -> Option<PathBuf> {
    ibercorreo_engine::instance::data_dir()
}

struct Shell {
    app: App,
    /// Tinta Office: the check for a new version.
    updates: tinta_update_check::Check,
    last_save: Instant,
    /// The running save, if any: the store is written on another thread, as a big mailbox takes
    /// seconds to write and the window would stop for that long.
    saving: Option<Receiver<Result<(), String>>>,
    /// The sample mailbox is never written to disk.
    persist: bool,
    /// The running Send/Receive, if any.
    worker: Option<Receiver<Progress>>,
    /// When the next automatic Send/Receive is due (`None`: only by hand, at start and when a
    /// server pushes), and the period it was set from, so a new choice applies at once.
    next_sync: Option<Instant>,
    sync_minutes: u32,
    /// What the running Send/Receive found so far: each account's status, and whether a folder
    /// still has mail on the server to download.
    outcome: Vec<String>,
    more: bool,
    /// Passwords for this run (by sign-in name), when the credential store could not keep them.
    passwords: HashMap<String, String>,
    /// The running search for an address's server settings, if any.
    finder: Option<Receiver<Result<ibercorreo_ui_egui::Discovered, String>>>,
    /// Autodiscover looking for an Exchange server.
    exchange_finder: Option<Receiver<Result<String, String>>>,
    /// The threads that keep an `IDLE` session open on each account's Inbox, once a sync has
    /// signed in to it.
    watchers: HashMap<AccountId, Watcher>,
    /// To wake the window from other threads.
    ctx: Option<egui::Context>,
    /// The OAuth accounts' grants (by `provider:login`), shared with the threads.
    credentials: HashMap<String, Credential>,
    /// The running browser sign-in, if any.
    sign_in: Option<SignIn>,
    /// Files and links that later starts handed over (one window per mailbox).
    inbox: Option<single_instance::Inbox>,
    /// The events shown in the GNOME clock panel, where EDS is in use.
    gnome: Option<gnome_calendar::Exporter>,
    /// The GNOME Online Accounts account whose calendars EDS fetches again once the running
    /// Send/Receive has sent Correo's changes to them.
    eds_refresh: Option<String>,
    /// The accounts of GNOME Settings, being listed for Account settings.
    gnome_finder: Option<Receiver<Result<Vec<ibercorreo_ui_egui::GnomeAccount>, String>>>,
    /// Whether Account settings was open last frame (it lists GNOME's accounts as it opens).
    settings_open: bool,
    /// Outlook data files to import, one at a time, and the one being read.
    pst_queue: Vec<PathBuf>,
    pst: Option<PstImport>,
    /// Export everything, being written on another thread.
    export: Option<Receiver<ExportEvent>>,
    /// Tinta: pictures on the web the person chose to see, coming from the download thread.
    pictures: Vec<Receiver<PictureArrived>>,
    /// Tinta: the last search index warm-up started, and when (#108).
    warming: Option<(std::thread::JoinHandle<()>, Instant)>,
    /// Tinta: the system's file picker, open for Attach file: the draft, and the files chosen.
    picking: Option<Receiver<Picked>>,
    /// Tinta: the system's Save dialog, open for Save as…: the attachment, and the file chosen.
    saving_as: Option<Receiver<SaveAsChosen>>,
    /// Tinta: the file dialog open for Export settings / Import settings, and the file chosen.
    settings_dialog: Option<Receiver<(ibercorreo_ui_egui::SettingsFile, Option<PathBuf>)>>,
    /// Tinta: a paste key (V, Insert, Paste) was seen going down as an ordinary key press. egui
    /// swallows the press of a paste shortcut, so a release without one is a Ctrl+V.
    paste_key_typed: bool,
}

/// Tinta: what the Save dialog answered for attachment `index` of a message (`None`: cancelled).
type SaveAsChosen = (ibercorreo_core::MessageId, usize, Option<PathBuf>);

/// Tinta: what the file picker answered for a draft: the files chosen (none when cancelled), and
/// whether it answered too soon for anyone to have seen it (no picker on the system).
type Picked = (ibercorreo_core::MessageId, Vec<PathBuf>, bool);

/// Tinta: a picture on the web, downloaded for a message (or why not).
type PictureArrived = (ibercorreo_core::MessageId, String, Result<Vec<u8>, String>);

/// What the export thread reports.
enum ExportEvent {
    /// Messages written, out of how many there are.
    Wrote(usize, usize),
    Done(Result<ibercorreo_engine::export::Report, String>),
}

/// An Outlook data file (`.pst`) read on another thread: archives run to gigabytes.
struct PstImport {
    name: String,
    rx: Receiver<PstEvent>,
}

enum PstEvent {
    /// Items read, out of how many the folders hold.
    Read(usize, usize),
    Done(Result<ibercorreo_engine::pst::Batch, String>),
}

/// What the Send/Receive thread reports: each account's result, then that it is done.
enum Progress {
    /// How far it has come: what to show, and the share done of every account's sync.
    Step(String, f32),
    Account(AccountId, Box<ibercorreo_net::job::Finished>),
    Done,
}

/// A browser sign-in on its own thread.
struct SignIn {
    /// The account signing in, and its `provider:login`.
    account: AccountId,
    key: String,
    app: oauth::App,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    rx: Receiver<SignInEvent>,
}

enum SignInEvent {
    /// The address opened in the browser.
    Opened(String),
    Done(Result<oauth::Tokens, oauth::Error>),
}

impl Drop for SignIn {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Push mail: a background thread idling on the Inbox ([`ibercorreo_net::idle`]).
struct Watcher {
    /// The account and server it watches; another one means starting again.
    key: String,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// A message each time the Inbox changed.
    changed: Receiver<()>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Watch the Inbox until `stop`: each change is sent on `tx`. Lost connections are retried, less
/// often each time (one minute up to fifteen); a server without IDLE ends the watch (the
/// five-minute Send/Receive still runs).
fn watch_inbox(
    endpoint: ibercorreo_net::Endpoint,
    tls: ibercorreo_net::Tls,
    login: String,
    credential: Credential,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    tx: mpsc::Sender<()>,
    ctx: Option<egui::Context>,
) {
    use std::sync::atomic::Ordering;
    let stopped = || stop.load(Ordering::Relaxed);
    let mut backoff = Duration::from_secs(60);
    while !stopped() {
        // An access token is renewed for each connection; a grant that is gone ends the watch.
        let secret = match credential.secret(&tls) {
            Ok(s) => Ok(s),
            Err(e @ oauth::Error::Network { .. }) => Err(e),
            Err(_) => return,
        };
        let result = secret
            .map_err(ibercorreo_net::Error::from)
            .and_then(|secret| ibercorreo_net::idle::watch(&endpoint, &tls, &login, &secret, "INBOX", &stopped));
        match result {
            Ok(ibercorreo_net::idle::Wake::Changed) => {
                backoff = Duration::from_secs(60);
                if tx.send(()).is_err() {
                    return;
                }
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            }
            Ok(ibercorreo_net::idle::Wake::Stopped) => return,
            Err(ibercorreo_net::Error::Imap(ibercorreo_net::imap::Error::Unsupported(_) | ibercorreo_net::imap::Error::No(_))) => {
                credential.forget_access();
                return;
            }
            Err(_) => {
                let until = Instant::now() + backoff;
                while Instant::now() < until && !stopped() {
                    std::thread::sleep(Duration::from_millis(500));
                }
                backoff = (backoff * 2).min(Duration::from_secs(15 * 60));
            }
        }
    }
}

/// Why nothing was found, in one sentence: the places tried are many and their errors long.
fn short_reason(tried: &[String]) -> String {
    match tried.last() {
        Some(last) if tried.len() > 1 => format!("the provider publishes none, and {last}"),
        Some(last) => last.clone(),
        None => "nothing answered".into(),
    }
}

/// The servers found for an address, as Account settings shows them.
fn discovered(found: ibercorreo_net::autoconfig::Found) -> Result<ibercorreo_ui_egui::Discovered, String> {
    use ibercorreo_net::dav::autoconfig::Socket;
    let s = found.settings;
    let (Some(imap), Some(smtp)) = (s.imap.first(), s.smtp.first()) else { return Err("no servers".into()) };
    Ok(ibercorreo_ui_egui::Discovered {
        provider: s.provider.clone(),
        source: match found.source {
            ibercorreo_net::autoconfig::Source::Published(url) => Some(url),
            ibercorreo_net::autoconfig::Source::Guessed => None,
        },
        imap_host: imap.host.clone(),
        imap_port: imap.port,
        imap_starttls: imap.socket == Socket::StartTls,
        smtp_host: smtp.host.clone(),
        smtp_port: smtp.port,
        smtp_starttls: smtp.socket == Socket::StartTls,
        user: imap.username.clone(),
        oauth_only: imap.oauth_only || smtp.oauth_only,
    })
}

fn keyring_entry(login: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, login).ok()
}

fn oauth_entry(key: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(OAUTH_KEYRING_SERVICE, key).ok()
}

fn tls() -> Result<ibercorreo_net::Tls, String> {
    match std::env::var_os("IBERCORREO_CA") {
        Some(path) => {
            let der = std::fs::read(&path).map_err(|e| format!("{}: {e}", PathBuf::from(&path).display()))?;
            ibercorreo_net::Tls::with_roots(&[der]).map_err(|e| e.to_string())
        }
        None => ibercorreo_net::Tls::platform().map_err(|e| e.to_string()),
    }
}

impl Shell {
    /// A password typed in Account settings: into the credential store, or kept for this run only.
    fn keep_password(&mut self) {
        let Some((account, password)) = self.app.take_password() else { return };
        let Some(login) = self.app.session.store.account(account).ok().and_then(|a| a.login()).map(str::to_owned) else { return };
        let stored = keyring_entry(&login).is_some_and(|e| e.set_password(&password).is_ok());
        if !stored {
            self.app.session.status = "The system credential store is unavailable: the password is kept until Tinta Correo closes".into();
        }
        // A new password is watched with afresh.
        self.watchers.remove(&account);
        self.passwords.insert(login, password);
    }

    /// How the account signs in: its password, or its OAuth grant. `Err` is what Account settings
    /// should ask for.
    fn credential(&mut self, account: &ibercorreo_core::mail::Account) -> Result<Credential, String> {
        let Some(login) = account.login().map(str::to_owned) else { return Err("This account has no sign-in name.".into()) };
        // GNOME Settings is asked at each sign-in.
        if !account.goa.is_empty() {
            return Ok(Credential::External(std::sync::Arc::new(goa::GoaSecret { id: account.goa.clone(), dav: false })));
        }
        let Some(provider) = account.oauth() else {
            let password = self.passwords.get(&login).cloned().or_else(|| keyring_entry(&login).and_then(|e| e.get_password().ok()));
            return password.map(Credential::Password).ok_or_else(|| format!("Enter the password for {}.", account.address.email));
        };
        let key = format!("{}:{login}", provider.id);
        if let Some(c) = self.credentials.get(&key) {
            return Ok(c.clone());
        }
        let app = oauth::app(provider.id).map_err(|e| e.to_string())?;
        let refresh = oauth_entry(&key)
            .and_then(|e| e.get_password().ok())
            .ok_or_else(|| format!("Sign in with {} to send and receive {}'s mail: press Save and sign in.", provider.name, account.address.email))?;
        let credential = Credential::oauth(app, refresh);
        self.credentials.insert(key, credential.clone());
        Ok(credential)
    }

    /// Refresh tokens the providers replaced go into the credential store.
    fn keep_rotated(&mut self) {
        for (key, c) in &self.credentials {
            if let Some(token) = c.take_rotated() {
                // Unstored, it still serves until Tinta Correo closes.
                let _ = oauth_entry(key).map(|e| e.set_password(&token));
            }
        }
    }

    /// Start the browser sign-in Account settings asked for, stop it, or take its outcome.
    fn sign_in(&mut self) {
        if std::mem::take(&mut self.app.oauth_cancel) && self.sign_in.take().is_some() {
            self.app.apply_oauth(Err("cancelled".into()));
        }
        if let Some(account) = self.app.oauth_request.take()
            && self.sign_in.is_none()
        {
            match self.start_sign_in(account) {
                Ok(s) => {
                    self.sign_in = Some(s);
                    self.app.oauth_running = Some(String::new());
                }
                Err(e) => self.app.apply_oauth(Err(e)),
            }
        }
        let Some(s) = &self.sign_in else { return };
        let event = match s.rx.try_recv() {
            Ok(e) => e,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => SignInEvent::Done(Err(oauth::Error::Local("the sign-in stopped unexpectedly".into()))),
        };
        match event {
            SignInEvent::Opened(url) => self.app.oauth_running = Some(url),
            SignInEvent::Done(result) => {
                let Some(s) = self.sign_in.take() else { return };
                match result {
                    Ok(tokens) => {
                        let name = s.app.provider.name.to_string();
                        let stored = tokens.refresh.as_deref().is_some_and(|t| oauth_entry(&s.key).is_some_and(|e| e.set_password(t).is_ok()));
                        self.credentials.insert(s.key.clone(), Credential::signed_in(s.app.clone(), tokens));
                        // Watch the Inbox again with the new sign-in.
                        self.watchers.remove(&s.account);
                        self.app.apply_oauth(Ok(name));
                        if !stored {
                            self.app.session.status =
                                "Signed in; the system credential store is unavailable, so you sign in again after Tinta Correo closes".into();
                        }
                    }
                    // Tinta: the organisation's administrator has to approve Tinta Correo first.
                    Err(oauth::Error::AdminApproval) => self.app.apply_oauth_needs_admin(),
                    Err(e) => self.app.apply_oauth(Err(e.to_string())),
                }
            }
        }
    }

    fn start_sign_in(&mut self, account: AccountId) -> Result<SignIn, String> {
        let account = self.app.session.store.account(account).map_err(|e| e.to_string())?.clone();
        let provider = account.oauth().ok_or("this account signs in with a password")?;
        let login = account.login().ok_or("no sign-in name")?;
        let app = oauth::app(provider.id).map_err(|e| e.to_string())?;
        let tls = tls()?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (thread_app, thread_stop, ctx, hint) = (app.clone(), stop.clone(), self.ctx.clone(), account.address.email.clone());
        std::thread::Builder::new()
            .name("oauth".into())
            .spawn(move || {
                let wake = || {
                    if let Some(ctx) = &ctx {
                        ctx.request_repaint();
                    }
                };
                let mut open = |url: &str| {
                    let _ = tx.send(SignInEvent::Opened(url.to_string()));
                    wake();
                    // Without a browser the person copies the address from Account settings.
                    let _ = oauth::open_browser(url);
                    Ok(())
                };
                let stopped = || thread_stop.load(std::sync::atomic::Ordering::Relaxed);
                let result = oauth::sign_in_with(&mut oauth::Net { tls: &tls }, &thread_app, &hint, &mut open, &stopped);
                let _ = tx.send(SignInEvent::Done(result));
                wake();
            })
            .map_err(|e| e.to_string())?;
        Ok(SignIn { account: account.id, key: format!("{}:{login}", provider.id), app, stop, rx })
    }

    /// Sets the next automatic Send/Receive from the period chosen (`account.syncInterval`).
    fn schedule_sync(&mut self) {
        self.sync_minutes = self.app.session.store.sync_minutes();
        self.next_sync = auto_sync_every(self.sync_minutes).map(|d| Instant::now() + d);
    }

    fn start_sync(&mut self) {
        // A request made while a Send/Receive runs waits for it to finish.
        if self.worker.is_some() {
            return;
        }
        self.app.session.sync_requested = false;
        self.schedule_sync();
        // Removed accounts are no longer watched.
        let store = &self.app.session.store;
        self.watchers.retain(|id, _| store.account(*id).is_ok());
        let accounts: Vec<_> = store.accounts.iter().filter(|a| a.login().is_some()).cloned().collect();
        // A sign-in in the browser comes first.
        if accounts.is_empty() || self.sign_in.is_some() {
            return;
        }
        let tls = match tls() {
            Ok(t) => t,
            Err(e) => {
                self.app.session.status = format!("Secure connections are unavailable: {e}");
                return;
            }
        };
        let mut jobs = Vec::new();
        let mut asked = false;
        for account in accounts {
            let credential = match self.credential(&account) {
                Ok(c) => c,
                Err(note) => {
                    // The others still sync; Account settings asks for the first one missing.
                    self.app.session.status = note.clone();
                    if !asked {
                        asked = true;
                        self.app.open_account_settings(Some(account.id), &note);
                    }
                    continue;
                }
            };
            let s = &self.app.session;
            let id = account.id;
            let state = s.sync_state(id);
            // An account's first Send/Receive brings its Inbox alone, so the mail shows in
            // minutes even when the account holds tens of thousands of messages (#91); the other
            // folders come in the round right after.
            let limits = ibercorreo_sync::Limits { inbox_only: state.known.is_empty(), ..s.sync_limits() };
            jobs.push(ibercorreo_net::job::Job {
                state,
                outbox: s.outbox(id),
                sent_path: s.sent_path(id),
                dav_credential: (!account.dav_goa.is_empty())
                    .then(|| Credential::External(std::sync::Arc::new(goa::GoaSecret { id: account.dav_goa.clone(), dav: true }))),
                account,
                credential,
                tls: tls.clone(),
                limits,
                calendar: s.calendar_sync_state(),
                contacts: s.contacts_sync_state(),
            });
        }
        if jobs.is_empty() {
            return;
        }
        // Changes to calendars EDS mirrors through GNOME Online Accounts: EDS fetches them again
        // once this Send/Receive has sent them.
        self.eds_refresh = gnome_calendar::linked_goa(&self.app.session.store)
            .filter(|_| self.gnome.is_some() && !self.app.session.calendar_sync_state().changes.is_empty());
        self.outcome.clear();
        self.more = false;
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new().name("send-receive".into()).spawn(move || {
            let count = jobs.len().max(1) as f32;
            for (n, job) in jobs.iter().enumerate() {
                let email = job.account.address.email.clone();
                let mut step = |p: &ibercorreo_sync::Progress| {
                    let what = if p.to_fetch > 0 {
                        format!("{email} · {} {} of {}", p.folder, p.fetched, p.to_fetch)
                    } else {
                        format!("{email} · {}", p.folder)
                    };
                    let _ = tx.send(Progress::Step(what, (n as f32 + p.fraction()) / count));
                    if let Some(ctx) = &ctx {
                        ctx.request_repaint();
                    }
                };
                let finished = ibercorreo_net::job::run_with(job, &mut step);
                if tx.send(Progress::Account(job.account.id, Box::new(finished))).is_err() {
                    return;
                }
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            }
            let _ = tx.send(Progress::Done);
        });
        match spawned {
            Ok(_) => self.worker = Some(rx),
            Err(e) => self.app.session.status = format!("Could not start Send/Receive: {e}"),
        }
    }

    /// Take what the running Send/Receive has finished: each account's result as it comes.
    fn finish_sync(&mut self) {
        loop {
            let Some(rx) = &self.worker else { return };
            match rx.try_recv() {
                Ok(Progress::Step(what, done)) => self.app.sync_progress = Some((what, done)),
                Ok(Progress::Account(id, finished)) => self.finish_account(id, *finished),
                Ok(Progress::Done) => {
                    self.worker = None;
                    self.app.sync_progress = None;
                    if let (Some(g), Some(goa)) = (&self.gnome, self.eds_refresh.take()) {
                        g.refresh(&goa);
                    }
                    if !self.outcome.is_empty() {
                        self.app.session.status = self.outcome.join("; ");
                    }
                    self.warming = warm_search(&self.app.session.store).map(|h| (h, Instant::now()));
                    // Mail still on the server: the next part comes at once.
                    if self.more {
                        self.app.session.sync_requested = true;
                    }
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.app.sync_progress = None;
                    self.app.session.status = "Send/Receive stopped unexpectedly; what had not finished was not changed".into();
                    return;
                }
            }
        }
    }

    /// Fold one account's Send/Receive into the session.
    fn finish_account(&mut self, id: AccountId, finished: ibercorreo_net::job::Finished) {
        // The account may have gone while it synced: nothing of it is kept.
        if self.app.session.store.account(id).is_err() {
            return;
        }
        if !finished.sent.is_empty() {
            self.app.session.apply_sent(&finished.sent);
        }
        match finished.batch {
            Ok(batch) => {
                let report = self.app.session.apply_sync(id, batch);
                self.more |= (report.remaining > 0 && report.added > 0) || report.folders_left > 0;
                self.keep_watching(id);
            }
            Err(e) => {
                if e.starts_with("sign-in") {
                    self.signed_out(id, &e);
                }
                let email = self.app.session.store.account(id).map(|a| a.address.email.clone()).unwrap_or_default();
                self.app.session.status = format!("Send/Receive failed for {email}: {e}");
            }
        }
        match finished.calendar {
            Some(Ok(batch)) => {
                self.app.session.apply_calendar_sync(batch);
            }
            Some(Err(e)) => {
                let status = &mut self.app.session.status;
                status.push_str(&format!("; calendars: {e}"));
            }
            None => {}
        }
        match finished.contacts {
            Some(Ok(batch)) => {
                self.app.session.apply_contacts_sync(batch);
            }
            Some(Err(e)) => {
                let status = &mut self.app.session.status;
                status.push_str(&format!("; contacts: {e}"));
            }
            None => {}
        }
        self.outcome.push(self.app.session.status.clone());
    }

    /// The server refused an account's sign-in: a refused password is not kept for the next try,
    /// nor watched with; nor is an OAuth grant the provider says is gone. Account settings opens
    /// for it.
    fn signed_out(&mut self, id: AccountId, e: &str) {
        self.watchers.remove(&id);
        let Ok(account) = self.app.session.store.account(id) else { return };
        let Some(login) = account.login().map(str::to_owned) else { return };
        let note = match account.oauth() {
            // GNOME Settings said why; it is where to sign in again.
            None if !account.goa.is_empty() => e.trim_start_matches("sign-in: ").to_string(),
            Some(provider) => {
                let key = format!("{}:{login}", provider.id);
                match self.credentials.get(&key) {
                    Some(c) if c.revoked() => {
                        self.credentials.remove(&key);
                        let _ = oauth_entry(&key).map(|e| e.delete_credential());
                        format!("{}: press Save and sign in.", e.trim_start_matches("sign-in: "))
                    }
                    _ => format!("The server refused the sign-in: {e}"),
                }
            }
            None => {
                self.passwords.remove(&login);
                format!("The server refused the sign-in: {e}")
            }
        };
        if !self.app.account_settings_open() {
            self.app.open_account_settings(Some(id), &note);
        }
    }

    /// After a sync that signed in: make sure the account's Inbox is watched with its settings.
    fn keep_watching(&mut self, id: AccountId) {
        let Ok(account) = self.app.session.store.account(id).cloned() else {
            self.watchers.remove(&id);
            return;
        };
        let ibercorreo_core::mail::AccountKind::Imap { imap_host, imap_port, imap_security, .. } = &account.kind else { return };
        // Mail over Microsoft Graph or Exchange Web Services has no IMAP connection to watch: it
        // comes with the timed syncs.
        if account.mail_over_graph() || account.mail_over_ews().is_some() {
            if let Some(w) = self.watchers.remove(&id) {
                w.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        }
        let Some(login) = account.login().map(str::to_owned) else { return };
        let key = format!("{login}@{imap_host}:{imap_port}");
        if self.watchers.get(&id).is_some_and(|w| w.key == key) {
            return;
        }
        let Ok(credential) = self.credential(&account) else { return };
        let Ok(tls) = tls() else { return };
        let security = match imap_security {
            ibercorreo_core::Security::Tls => ibercorreo_net::Security::Tls,
            ibercorreo_core::Security::StartTls => ibercorreo_net::Security::StartTls,
        };
        let endpoint = ibercorreo_net::Endpoint { host: imap_host.clone(), port: *imap_port, security };
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (thread_stop, ctx) = (stop.clone(), self.ctx.clone());
        let spawned =
            std::thread::Builder::new().name("idle".into()).spawn(move || watch_inbox(endpoint, tls, login, credential, thread_stop, tx, ctx));
        match spawned {
            Ok(_) => {
                self.watchers.insert(id, Watcher { key, stop, changed: rx });
            }
            Err(_) => {
                self.watchers.remove(&id);
            }
        }
    }

    /// A change a watcher saw asks for a Send/Receive.
    /// Opens what a later start handed over and brings the window to the front.
    fn handed_over(&mut self, ctx: &egui::Context) {
        let Some(inbox) = &self.inbox else { return };
        let _ = inbox.ctx.set(ctx.clone());
        let incoming: Vec<_> = inbox.rx.try_iter().collect();
        for item in incoming {
            match item {
                single_instance::Incoming::Open(request) => {
                    if let Some(e) = open_requested(&mut |id, p| self.app.run_external(id, p), &request, &mut self.pst_queue) {
                        self.app.session.status = e;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                // An assistant's command (`ibercorreo-cli mcp`): runs like a click, without taking
                // the focus; the autosave writes what it changed.
                single_instance::Incoming::Command(c) => {
                    let outcome = self.app.run_external(&c.id, &c.params).map_err(|e| e.to_string());
                    // A message sent goes out now, as one sent from the window does.
                    if c.id == "message.send" && outcome.is_ok() {
                        self.app.session.sync_requested = true;
                    }
                    let _ = c.reply.send(outcome);
                    ctx.request_repaint();
                }
            }
        }
    }

    /// Files dropped on the window open like files opened with the app; Tinta: while a draft is
    /// open they are attached to it instead, as in Outlook.
    fn dropped(&mut self, ctx: &egui::Context) {
        let imports: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| p.is_absolute()).collect());
        if imports.is_empty() {
            return;
        }
        if let Some(draft) = self.app.composing() {
            self.attach_files(draft, &imports);
            return;
        }
        let request = single_instance::Request { imports, mailto: Vec::new() };
        if let Some(e) = open_requested(&mut |id, p| self.app.run_external(id, p), &request, &mut self.pst_queue) {
            self.app.session.status = e;
        }
    }

    /// Tinta: attach the files at `paths` to `draft`, one by one; the status bar names the first
    /// that could not be.
    fn attach_files(&mut self, draft: ibercorreo_core::MessageId, paths: &[PathBuf]) {
        for path in paths {
            let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
            match ibercorreo_engine::attachments::read_to_attach(path) {
                Ok((name, bytes)) => self.app.attach(draft, &name, &bytes),
                Err(e) => {
                    self.app.attach_failed(&shown, &e.to_string());
                    return;
                }
            }
        }
    }

    /// Tinta: Paste in a draft attaches what the clipboard holds: the files copied in a file
    /// manager, or else a picture (a screenshot, an image copied from a page).
    fn paste(&mut self) {
        let Some(draft) = self.app.take_paste_request() else { return };
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            self.app.paste_nothing();
            return;
        };
        if let Some(files) = clipboard_files(&mut clipboard) {
            self.attach_files(draft, &files);
            return;
        }
        match clipboard.get_image() {
            Ok(image) => self.app.paste_picture(draft, image.width, image.height, &image.bytes),
            Err(_) => self.app.paste_nothing(),
        }
    }

    /// Tinta: show the file picker when the window asks for one (on another thread, so the window
    /// keeps drawing), and attach what it answers.
    fn pick_files(&mut self) {
        if let Some(draft) = self.app.take_attach_request()
            && self.picking.is_none()
        {
            let (tx, rx) = mpsc::channel();
            let ctx = self.ctx.clone();
            let title = ibercorreo_ui_egui::i18n::tl("Attach file").to_string();
            let spawned = std::thread::Builder::new().name("file picker".into()).spawn(move || {
                let asked = Instant::now();
                let files = pollster::block_on(rfd::AsyncFileDialog::new().set_title(title).pick_files()).unwrap_or_default();
                // rfd answers "cancelled" at once when Linux has neither a portal nor zenity.
                let unseen = files.is_empty() && cfg!(all(unix, not(target_os = "macos"))) && asked.elapsed() < Duration::from_millis(300);
                let _ = tx.send((draft, files.iter().map(|f| f.path().to_path_buf()).collect(), unseen));
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            });
            match spawned {
                Ok(_) => self.picking = Some(rx),
                Err(e) => self.app.attach_failed("", &e.to_string()),
            }
        }
        let Some(rx) = &self.picking else { return };
        match rx.try_recv() {
            Ok((draft, files, unseen)) => {
                self.picking = None;
                if unseen {
                    self.app.attach_no_picker();
                } else {
                    self.attach_files(draft, &files);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.picking = None,
        }
    }

    /// Start reading the next `.pst` waiting, or take what the one being read reports.
    fn pst_import(&mut self) {
        if self.pst.is_none() && !self.pst_queue.is_empty() {
            let path = self.pst_queue.remove(0);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (tx, rx) = mpsc::channel();
            let ctx = self.ctx.clone();
            // Tinta: the archive's attachment files go beside the mailbox as they are read.
            let keep = self.app.session.store.file_keeper();
            let spawned = std::thread::Builder::new().name("pst import".into()).spawn(move || {
                let wake = || {
                    if let Some(c) = &ctx {
                        c.request_repaint();
                    }
                };
                let result = read_pst(&path, &keep, |done, total| {
                    let _ = tx.send(PstEvent::Read(done, total));
                    wake();
                });
                let _ = tx.send(PstEvent::Done(result));
                wake();
            });
            match spawned {
                Ok(_) => {
                    self.app.session.status = format!("Importing {name}…");
                    self.pst = Some(PstImport { name, rx });
                }
                Err(e) => self.app.session.status = format!("{name}: {e}"),
            }
        }
        let Some(import) = &self.pst else { return };
        let mut done = None;
        loop {
            match import.rx.try_recv() {
                Ok(PstEvent::Read(n, total)) => self.app.session.status = format!("Importing {}: {n} of {total} items read…", import.name),
                Ok(PstEvent::Done(result)) => {
                    done = Some(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    done = Some(Err("the import stopped unexpectedly".into()));
                    break;
                }
            }
        }
        let Some(result) = done else { return };
        let name = import.name.clone();
        self.pst = None;
        let applied = result.and_then(|batch| self.app.session.apply_pst(None, batch).map_err(|e| e.to_string()));
        if let Err(e) = applied {
            self.app.session.status = format!("{name}: {e}");
        }
    }

    /// Open or save the attachments the window asked for (`ibercorreo_engine::attachments`): Save
    /// writes to the Downloads folder under a free name, Open writes a copy to Correo's `Opened`
    /// folder and hands it to the system's opener. Programs and scripts are never opened.
    /// Tinta: download the pictures on the web the person chose to see, one at a time on a
    /// thread of their own ([`ibercorreo_net::pictures`]), and hand each to the window.
    fn pictures(&mut self) {
        let mut arrived = Vec::new();
        self.pictures.retain(|rx| {
            loop {
                match rx.try_recv() {
                    Ok(got) => arrived.push(got),
                    Err(TryRecvError::Empty) => break true,
                    Err(TryRecvError::Disconnected) => break false,
                }
            }
        });
        for (id, url, result) in arrived {
            self.app.picture_loaded(id, url, result);
        }
        let wanted = self.app.take_picture_requests();
        if wanted.is_empty() {
            return;
        }
        let tls = match tls() {
            Ok(t) => t,
            Err(e) => {
                for (id, url) in wanted {
                    self.app.picture_loaded(id, url, Err(e.clone()));
                }
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new().name("pictures".into()).spawn(move || {
            for (id, url) in wanted {
                let result = ibercorreo_net::pictures::fetch(&url, &tls);
                if tx.send((id, url, result)).is_err() {
                    return;
                }
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            }
        });
        match spawned {
            Ok(_) => self.pictures.push(rx),
            Err(e) => self.app.session.status = format!("Could not start downloading pictures: {e}"),
        }
    }

    fn attachments(&mut self) {
        use ibercorreo_engine::attachments;
        use ibercorreo_ui_egui::AttachmentAction;
        self.saved_as();
        for r in self.app.take_attachment_requests() {
            let name =
                self.app.session.store.message(r.message).ok().and_then(|m| m.attachments.get(r.index)).map(|a| a.name.clone()).unwrap_or_default();
            let store = &self.app.session.store;
            let outcome = match r.action {
                AttachmentAction::SaveAs => {
                    self.ask_where_to_save(r.message, r.index, &name);
                    continue;
                }
                AttachmentAction::Save => {
                    let dir = attachments::downloads_dir(&|k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from), &|p| {
                        std::fs::read_to_string(p).ok()
                    });
                    match dir {
                        Some(dir) => attachments::save_into(store, r.message, r.index, &dir).map(|to| (to, false)).map_err(|e| e.to_string()),
                        None => Err("no Downloads folder: neither a home folder nor a profile folder is known".into()),
                    }
                }
                AttachmentAction::Open => match attachments::opened_dir() {
                    Some(dir) => attachments::copy_to_open(store, r.message, r.index, &dir).map(|to| (to, true)).map_err(|e| e.to_string()),
                    None => Err("no data folder to open it from".into()),
                },
            };
            match outcome {
                Ok((to, true)) => match open_file(&to) {
                    Ok(()) => self.app.attachment_opening(&name),
                    Err(e) => self.app.attachment_failed(&name, &e),
                },
                Ok((to, false)) => {
                    let shown = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
                    let folder = to.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    self.app.attachment_saved(&shown, &folder);
                }
                Err(e) => self.app.attachment_failed(&name, &e),
            }
        }
    }

    /// Tinta: Export settings and Import settings show the system's file dialog on another thread, then
    /// write the settings file or read one. A settings file is small: a larger one is refused.
    fn settings_files(&mut self) {
        use ibercorreo_ui_egui::SettingsFile;
        if self.settings_dialog.is_none() {
            let Some(kind) = self.app.take_settings_request() else { return };
            let (tx, rx) = mpsc::channel();
            let ctx = self.ctx.clone();
            let title = ibercorreo_ui_egui::i18n::tl(match kind {
                SettingsFile::Export => "Export settings…",
                SettingsFile::Import => "Import settings…",
            })
            .trim_end_matches('…')
            .to_string();
            let spawned = std::thread::Builder::new().name("settings dialog".into()).spawn(move || {
                let dialog = rfd::AsyncFileDialog::new().set_title(title).add_filter("Tinta Correo", &["json"]);
                let chosen = match kind {
                    SettingsFile::Export => pollster::block_on(dialog.set_file_name("tinta-correo-settings.json").save_file()),
                    SettingsFile::Import => pollster::block_on(dialog.pick_file()),
                }
                .map(|f| f.path().to_path_buf());
                let _ = tx.send((kind, chosen));
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            });
            if spawned.is_ok() {
                self.settings_dialog = Some(rx);
            }
            return;
        }
        let Some(rx) = &self.settings_dialog else { return };
        let (kind, chosen) = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.settings_dialog = None;
                return;
            }
        };
        self.settings_dialog = None;
        let Some(path) = chosen else { return };
        match kind {
            SettingsFile::Export => match self.app.settings_text().map(|text| std::fs::write(&path, text)) {
                Some(Ok(())) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.app.settings_saved(&name);
                }
                Some(Err(e)) => self.app.session.status = e.to_string(),
                None => {}
            },
            SettingsFile::Import => {
                let text = std::fs::metadata(&path)
                    .map_err(|e| e.to_string())
                    .and_then(
                        |m| if m.len() > ibercorreo_engine::keys::MAX_SETTINGS_BYTES as u64 { Err("file too large".to_string()) } else { Ok(()) },
                    )
                    .and_then(|()| std::fs::read_to_string(&path).map_err(|e| e.to_string()));
                match text {
                    Ok(text) => self.app.import_settings_text(&text),
                    Err(e) => self.app.session.status = e,
                }
            }
        }
    }

    /// Tinta: Save as… shows the system's Save dialog on another thread (the window keeps
    /// drawing), starting in the Downloads folder with the attachment's name.
    fn ask_where_to_save(&mut self, message: ibercorreo_core::MessageId, index: usize, name: &str) {
        if self.saving_as.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let title = ibercorreo_ui_egui::i18n::tl("Save as…").to_string();
        let name = ibercorreo_engine::attachments::file_name(name);
        let start = ibercorreo_engine::attachments::downloads_dir(&|k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from), &|p| {
            std::fs::read_to_string(p).ok()
        });
        let spawned = std::thread::Builder::new().name("save dialog".into()).spawn(move || {
            let mut dialog = rfd::AsyncFileDialog::new().set_title(title).set_file_name(name);
            if let Some(dir) = start.filter(|d| d.is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            let chosen = pollster::block_on(dialog.save_file()).map(|f| f.path().to_path_buf());
            let _ = tx.send((message, index, chosen));
            if let Some(c) = &ctx {
                c.request_repaint();
            }
        });
        match spawned {
            Ok(_) => self.saving_as = Some(rx),
            Err(e) => self.app.attachment_failed(&name_of(&self.app, message, index), &e.to_string()),
        }
    }

    /// Tinta: write the attachment where the Save dialog answered, once it has.
    fn saved_as(&mut self) {
        let Some(rx) = &self.saving_as else { return };
        let (message, index, chosen) = match rx.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.saving_as = None;
                return;
            }
        };
        self.saving_as = None;
        let Some(to) = chosen else { return };
        let name = name_of(&self.app, message, index);
        match ibercorreo_engine::attachments::save_as(&self.app.session.store, message, index, &to) {
            Ok(()) => {
                let shown = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
                let folder = to.parent().map(|d| d.display().to_string()).unwrap_or_default();
                self.app.attachment_saved(&shown, &folder);
            }
            Err(e) => self.app.attachment_failed(&name, &e.to_string()),
        }
    }

    /// Start Export everything when the window asks (a copy of the store is written on another
    /// thread, so mail keeps working), or take what the running one reports.
    fn export_all(&mut self) {
        if self.app.take_export_request() && self.export.is_none() {
            let Some(parent) = export_parent(&|k| std::env::var_os(k).map(PathBuf::from), &|p| p.is_dir()) else {
                self.app.session.status = "No folder to export to: neither a home folder nor a data folder is known".into();
                return;
            };
            let store = self.app.session.store.clone();
            let today = self.app.session.today().to_string();
            let (tx, rx) = mpsc::channel();
            let ctx = self.ctx.clone();
            let spawned = std::thread::Builder::new().name("export".into()).spawn(move || {
                let wake = || {
                    if let Some(c) = &ctx {
                        c.request_repaint();
                    }
                };
                let mut last = 0usize;
                let result = ibercorreo_engine::export::write_all(&store, &parent, &today, |done, total| {
                    // A message at a time is too often to wake the window for.
                    if done == total || done.saturating_sub(last) >= 200 {
                        last = done;
                        let _ = tx.send(ExportEvent::Wrote(done, total));
                        wake();
                    }
                });
                let _ = tx.send(ExportEvent::Done(result.map_err(|e| e.to_string())));
                wake();
            });
            match spawned {
                Ok(_) => {
                    self.app.export_started();
                    self.app.session.status = "Exporting…".into();
                    self.export = Some(rx);
                }
                Err(e) => self.app.session.status = format!("Export: {e}"),
            }
        }
        let Some(rx) = &self.export else { return };
        let mut done = None;
        loop {
            match rx.try_recv() {
                Ok(ExportEvent::Wrote(n, total)) => self.app.session.status = format!("Exporting: {n} of {total} messages written…"),
                Ok(ExportEvent::Done(result)) => {
                    done = Some(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    done = Some(Err("the export stopped unexpectedly".into()));
                    break;
                }
            }
        }
        let Some(result) = done else { return };
        self.export = None;
        match result {
            Ok(r) => {
                let failed = if r.failed > 0 { format!(" ({} messages could not be read)", r.failed) } else { String::new() };
                // The folder's name only: the whole path would crowd the status bar, and the
                // export menu opens the folder.
                let name = r.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.app.session.status =
                    format!("Exported {} messages, {} events and {} contacts to the folder {name}{failed}", r.messages, r.events, r.contacts);
                self.app.export_finished(Some(r.dir));
            }
            Err(e) => {
                self.app.session.status = format!("Export: {e}");
                self.app.export_finished(None);
            }
        }
    }

    fn watched(&mut self) {
        let mut gone = Vec::new();
        for (id, w) in &self.watchers {
            match w.changed.try_recv() {
                Ok(()) => {
                    while w.changed.try_recv().is_ok() {}
                    self.app.session.sync_requested = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => gone.push(*id),
            }
        }
        for id in gone {
            self.watchers.remove(&id);
        }
    }

    /// Start looking for the servers of the address Account settings asked about, or take the
    /// answer when it has come.
    fn autoconfig(&mut self) {
        if let Some(email) = self.app.autoconfig_request.take()
            && self.finder.is_none()
        {
            match tls() {
                Ok(tls) => {
                    let (tx, rx) = mpsc::channel();
                    let spawned = std::thread::Builder::new().name("autoconfig".into()).spawn(move || {
                        let found = ibercorreo_net::autoconfig::find(&email, &tls).map_err(|tried| short_reason(&tried)).and_then(discovered);
                        let _ = tx.send(found);
                    });
                    match spawned {
                        Ok(_) => self.finder = Some(rx),
                        Err(e) => self.app.apply_autoconfig(Err(e.to_string())),
                    }
                }
                Err(e) => self.app.apply_autoconfig(Err(e)),
            }
        }
        if let Some(rx) = &self.finder {
            match rx.try_recv() {
                Ok(found) => {
                    self.finder = None;
                    self.app.apply_autoconfig(found);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.finder = None;
                    self.app.apply_autoconfig(Err("the search stopped unexpectedly".into()));
                }
            }
        }
        self.app.autoconfig_running = self.finder.is_some();
    }

    /// Start Autodiscover for the address Account settings asked about, or take the answer.
    fn exchange(&mut self) {
        if let Some(q) = self.app.exchange_request.take()
            && self.exchange_finder.is_none()
        {
            match tls() {
                Ok(tls) => {
                    let (tx, rx) = mpsc::channel();
                    let spawned = std::thread::Builder::new().name("autodiscover".into()).spawn(move || {
                        let found = ibercorreo_net::autodiscover::find(&q.email, &q.login, &q.password, &tls).map_err(|tried| tried.join("; "));
                        let _ = tx.send(found);
                    });
                    match spawned {
                        Ok(_) => self.exchange_finder = Some(rx),
                        Err(e) => self.app.apply_exchange(Err(e.to_string())),
                    }
                }
                Err(e) => self.app.apply_exchange(Err(e)),
            }
        }
        if let Some(rx) = &self.exchange_finder {
            match rx.try_recv() {
                Ok(found) => {
                    self.exchange_finder = None;
                    self.app.apply_exchange(found);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.exchange_finder = None;
                    self.app.apply_exchange(Err("the search stopped unexpectedly".into()));
                }
            }
        }
        self.app.exchange_running = self.exchange_finder.is_some();
    }

    /// Write the store if it changed, on another thread; one save runs at a time.
    fn save_if_dirty(&mut self) {
        self.last_save = Instant::now();
        let session = &mut self.app.session;
        if !self.persist || !session.dirty || self.saving.is_some() {
            return;
        }
        let Some(path) = session.path.clone() else { return };
        // A copy shares the messages with the session, so it is quick to make.
        let store = session.store.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("save".into()).spawn(move || {
            let _ = tx.send(store.save(&path).map_err(|e| e.to_string()));
        });
        match spawned {
            Ok(_) => {
                session.dirty = false;
                self.saving = Some(rx);
            }
            // No thread: save here, as before.
            Err(_) => {
                let _ = session.run("file.save", &serde_json::Value::Null);
            }
        }
    }

    /// As Account settings opens, list the accounts of GNOME Settings for it (on a thread: GNOME
    /// Online Accounts may have to start first); take the list when it comes.
    fn gnome_accounts(&mut self) {
        let open = self.app.account_settings_open();
        if open && !self.settings_open && self.gnome_finder.is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = self.ctx.clone();
            let spawned = std::thread::Builder::new().name("gnome-accounts".into()).spawn(move || {
                let _ = tx.send(goa::list());
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            });
            if spawned.is_ok() {
                self.gnome_finder = Some(rx);
            }
        }
        self.settings_open = open;
        let Some(rx) = &self.gnome_finder else { return };
        match rx.try_recv() {
            // Not answering is no GNOME here: Account settings shows nothing of it.
            Ok(found) => {
                self.app.gnome_accounts = found.ok();
                self.gnome_finder = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.gnome_finder = None,
        }
    }

    /// Tinta: a search in the window waits for the index to read mail that changed (a `.pst`
    /// import, many moves) rather than stop the window while reading it (#108): read it on
    /// another thread, unless a warm-up runs or one started in the last few seconds (the index
    /// may only be busy with a save).
    fn warm_for_search(&mut self) {
        if !self.app.search_waiting() {
            return;
        }
        if self.warming.as_ref().is_some_and(|(h, at)| !h.is_finished() || at.elapsed() < WARM_AGAIN_AFTER) {
            return;
        }
        self.warming = warm_search(&self.app.session.store).map(|h| (h, Instant::now()));
    }

    /// Take the result of the running save: a failed one leaves the store to be saved again.
    fn finish_save(&mut self, wait: bool) {
        let Some(rx) = &self.saving else { return };
        let result = if wait { rx.recv().map_err(|_| TryRecvError::Disconnected) } else { rx.try_recv() };
        let failed = match result {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Some("the save stopped unexpectedly".to_string()),
        };
        self.saving = None;
        if let Some(e) = failed {
            self.app.session.dirty = true;
            self.app.session.status = format!("Could not save the mailbox: {e}");
        }
    }
}

/// The name of attachment `index` of `message`, for the status bar.
fn name_of(app: &ibercorreo_ui_egui::App, message: ibercorreo_core::MessageId, index: usize) -> String {
    app.session.store.message(message).ok().and_then(|m| m.attachments.get(index)).map(|a| a.name.clone()).unwrap_or_default()
}

/// The files on the clipboard (copied in a file manager), when it holds some.
fn clipboard_files(clipboard: &mut arboard::Clipboard) -> Option<Vec<PathBuf>> {
    let files: Vec<PathBuf> = clipboard.get().file_list().ok()?.into_iter().filter(|p| p.is_absolute()).collect();
    (!files.is_empty()).then_some(files)
}

impl eframe::App for Shell {
    /// Tinta: Ctrl+V in a draft while files are on the clipboard attaches them, as Outlook does,
    /// instead of typing their names (a file manager also copies them as text). A picture alone
    /// gives the window no paste to see (egui drops a Ctrl+V with no text on the clipboard, a
    /// picture or files copied in Explorer): the release of the key shows it was one, and then it
    /// does what the Paste button beside Attach file does.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let mut shortcut = false;
        for e in &raw.events {
            if let egui::Event::Key { key: egui::Key::V | egui::Key::Insert | egui::Key::Paste, pressed, .. } = e {
                if *pressed {
                    self.paste_key_typed = true;
                } else {
                    shortcut |= !self.paste_key_typed;
                    self.paste_key_typed = false;
                }
            }
        }
        let Some(draft) = self.app.composing() else { return };
        if !raw.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) {
            // A paste of text has already gone to the field (or to the files, below).
            let text = || arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).is_some_and(|t| !t.is_empty());
            if shortcut && !text() {
                self.app.request_paste(draft);
            }
            return;
        }
        let Some(files) = arboard::Clipboard::new().ok().as_mut().and_then(clipboard_files) else { return };
        raw.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
        self.attach_files(draft, &files);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        tinta_report::busy();
        tinta_report::phase("reports");
        tinta_report::tick(&mut self.app);
        tinta_report::phase("feedback");
        tinta_feedback_send::tick(&mut self.app.tinta_feedback, ibercorreo_ui_egui::i18n::current().code());
        tinta_report::phase("updates");
        self.updates.tick(&mut self.app, ui.ctx());
        self.app.session.set_now(now());
        if self.ctx.is_none() {
            self.ctx = Some(ui.ctx().clone());
        }
        tinta_report::phase("handed_over");
        self.handed_over(ui.ctx());
        tinta_report::phase("dropped");
        self.dropped(ui.ctx());
        tinta_report::phase("pst_import");
        self.pst_import();
        tinta_report::phase("export_all");
        self.export_all();
        self.settings_files();
        tinta_report::phase("finish_save");
        self.finish_save(false);
        tinta_report::phase("finish_sync");
        self.finish_sync();
        tinta_report::phase("watched");
        self.watched();
        self.app.syncing = self.worker.is_some();
        tinta_report::phase("autoconfig");
        self.autoconfig();
        tinta_report::phase("exchange");
        self.exchange();
        tinta_report::phase("gnome_accounts");
        self.gnome_accounts();
        tinta_report::phase("draw");
        self.app.ui(ui);
        tinta_report::phase("search_warmup");
        self.warm_for_search();
        tinta_report::phase("open_links");
        for url in self.app.take_links() {
            if let Err(e) = oauth::open_browser(&url) {
                self.app.session.status = e;
            }
        }
        tinta_report::phase("attachments");
        self.attachments();
        tinta_report::phase("pick_files");
        self.pick_files();
        tinta_report::phase("paste");
        self.paste();
        tinta_report::phase("pictures");
        self.pictures();
        tinta_report::phase("gnome_calendar");
        if let Some(g) = &mut self.gnome {
            g.tick(&mut self.app.session, self.worker.is_some());
        }
        tinta_report::phase("keep_password");
        self.keep_password();
        tinta_report::phase("sign_in");
        self.sign_in();
        tinta_report::phase("keep_rotated");
        self.keep_rotated();
        tinta_report::phase("schedule");
        // A new period counts from now.
        if self.app.session.store.sync_minutes() != self.sync_minutes {
            self.schedule_sync();
        }
        if self.persist && (self.app.session.sync_requested || self.next_sync.is_some_and(|t| Instant::now() >= t)) {
            tinta_report::phase("start_sync");
            self.start_sync();
        }
        if self.last_save.elapsed() >= AUTOSAVE {
            tinta_report::phase("save");
            self.save_if_dirty();
        }
        // Poll a running Send/Receive often; otherwise wake for autosave and the next sync.
        let busy = self.worker.is_some()
            || self.finder.is_some()
            || self.exchange_finder.is_some()
            || self.gnome_finder.is_some()
            || self.sign_in.is_some()
            || self.saving.is_some()
            || self.pst.is_some()
            || self.export.is_some()
            || self.gnome.as_ref().is_some_and(gnome_calendar::Exporter::waiting);
        ui.ctx().request_repaint_after(if busy { Duration::from_millis(200) } else { AUTOSAVE });
        tinta_report::idle();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.watchers.clear();
        self.sign_in = None;
        self.keep_rotated();
        // The last save waits for the one running, then writes what changed since.
        self.finish_save(true);
        self.save_if_dirty();
        self.finish_save(true);
    }
}

/// Read the mail into the search index on another thread, so a search does not wait for it.
fn warm_search(store: &Store) -> Option<std::thread::JoinHandle<()>> {
    let job = store.search_warmup();
    std::thread::Builder::new().name("search index".into()).spawn(job).ok()
}

/// Reads an Outlook data file from disk as it goes, reporting progress.
fn read_pst(
    path: &std::path::Path,
    keep: &dyn Fn(Vec<u8>) -> Option<String>,
    progress: impl FnMut(usize, usize),
) -> Result<ibercorreo_engine::pst::Batch, String> {
    use ibercorreo_engine::pst::{FileSource, Pst, read};
    FileSource::open(path).and_then(Pst::open).and_then(|pst| read(&pst, keep, progress)).map_err(|e| e.to_string())
}

/// Imports the files and opens a draft for each `mailto:` link (never sends); the last error, if
/// any, for the status bar. Outlook data files (`.pst`, `.ost`) are added to `pst`, to be read on
/// another thread.
fn open_requested(
    run: &mut dyn FnMut(&str, &serde_json::Value) -> ibercorreo_core::Result<serde_json::Value>,
    request: &single_instance::Request,
    pst: &mut Vec<PathBuf>,
) -> Option<String> {
    let mut status = None;
    for path in &request.imports {
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
        if matches!(ext.as_deref(), Some("pst" | "ost")) {
            if !pst.contains(path) {
                pst.push(path.clone());
            }
            continue;
        }
        let result = std::fs::metadata(path)
            .map_err(|e| e.to_string())
            .and_then(|m| if m.len() > MAX_IMPORT_BYTES { Err("file too large".to_string()) } else { Ok(()) })
            .and_then(|()| std::fs::read(path).map_err(|e| e.to_string()));
        let outcome = match (result, ext.as_deref()) {
            (Ok(bytes), Some("ics")) => run("calendar.importIcs", &serde_json::json!({ "text": String::from_utf8_lossy(&bytes) })).map(|_| ()),
            (Ok(bytes), Some("vcf" | "vcard")) => {
                run("contact.importVcf", &serde_json::json!({ "text": String::from_utf8_lossy(&bytes) })).map(|_| ())
            }
            (Ok(bytes), Some("msg")) => run("message.importMsg", &serde_json::json!({ "data": ibercorreo_mime::base64(&bytes) })).map(|_| ()),
            (Ok(bytes), _) => run("message.importEml", &serde_json::json!({ "raw": String::from_utf8_lossy(&bytes) })).map(|_| ()),
            (Err(e), _) => Err(ibercorreo_core::Error::Storage(e)),
        };
        if let Err(e) = outcome {
            status = Some(format!("{}: {e}", path.display()));
        }
    }
    // The last link's draft is the one showing.
    for link in &request.mailto {
        if let Err(e) = run("message.composeMailto", &serde_json::json!({ "uri": link })) {
            status = Some(format!("mailto: {e}"));
        }
    }
    status
}

/// A path from a `file://` URI's bytes.
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(bytes))
    }
    #[cfg(not(unix))]
    {
        // `file:///C:/x.ics` decodes to `/C:/x.ics`.
        let s = String::from_utf8_lossy(&bytes).into_owned();
        PathBuf::from(s.strip_prefix('/').filter(|r| r.get(1..2) == Some(":")).unwrap_or(&s))
    }
}

fn main() -> eframe::Result {
    let mut sample = false;
    let mut store_path = None;
    let mut imports = Vec::new();
    let mut mailto = Vec::new();
    let mut view: Option<String> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--sample") => sample = true,
            Some("--store") => store_path = args.next().map(PathBuf::from),
            // Opens on a view (mail, calendar, contacts): for screenshots and launchers.
            Some("--view") => view = args.next().and_then(|v| v.into_string().ok()),
            // Like the other four apps: print the version and end, never open a window (a start
            // from a script or a smoke test used to open the mailbox and wait).
            Some("--version" | "-V") => {
                println!("{NAME} {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("--help" | "-h") => {
                println!(
                    "{NAME}\n\nibercorreo [--sample] [--store FILE] [--view mail|calendar|contacts|day|workweek|week|month] [FILE.eml | FILE.msg | FILE.pst | FILE.ics | FILE.vcf | mailto:…]..."
                );
                return Ok(());
            }
            // The desktop passes a link when Tinta Correo is the mail app (`%U` in the launcher).
            Some(link) if link.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")) => mailto.push(link.to_string()),
            Some(uri) if let Some(path) = ibercorreo_engine::mailto::file_uri_path(uri) => imports.push(path_from_bytes(path)),
            _ => imports.push(PathBuf::from(a)),
        }
    }
    let zone = ibercorreo_core::Zone::system();
    let today = zone.from_utc(now()).date;
    let store_path = store_path.or_else(|| data_dir().map(|d| d.join("store.json")));
    let request = single_instance::Request { imports, mailto };
    // A window already open on this mailbox takes the files and links, and this start ends
    // there (never two windows saving the same store).
    let inbox = match store_path.as_deref().filter(|_| !sample).map(|p| single_instance::start(p, &request)) {
        Some(single_instance::Start::Forwarded) => return Ok(()),
        Some(single_instance::Start::First(inbox)) => Some(inbox),
        Some(single_instance::Start::Alone) | None => None,
    };
    let mut status = String::new();
    // Off when a mailbox that could not be read could not be moved aside either: never save over it.
    let mut writable = true;
    let store = if sample {
        ibercorreo_engine::sample::store(today).unwrap_or_default()
    } else {
        match store_path.as_ref().filter(|p| p.exists()) {
            Some(p) => match Store::load(p) {
                Ok(s) => {
                    let n = s.repaired_on_load();
                    if n > 0 {
                        status = format!(
                            "{n} messages in folders the mailbox did not list were left out (the last save was cut short); synced ones come back at the next Send/Receive"
                        );
                    }
                    s
                }
                Err(e) => {
                    // Never overwrite a store we could not read: keep it aside (with its message
                    // shards) and start fresh.
                    status = match Store::set_aside(p) {
                        Ok(aside) => format!("Could not read the mailbox ({e}); it was kept as {}", aside.display()),
                        Err(moved) => {
                            writable = false;
                            format!("Could not read the mailbox ({e}), nor keep it aside ({moved}); nothing is saved over it")
                        }
                    };
                    Store::new()
                }
            },
            None => Store::new(),
        }
    };
    let mut session = Session::new(store, today);
    session.set_now(now());
    session.set_system_zone(zone);
    // The store may name another zone than the computer's; open on today there.
    session.day = session.today();
    if !sample
        && writable
        && let Some(p) = &store_path
    {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // The first save of a store from before shards rewrites it: keep the old file once.
        if let Err(e) = Store::keep_unsharded_copy(p) {
            status = format!("Could not keep a copy of the mailbox before converting it: {e}");
        }
        session.path = Some(p.clone());
        // A mailbox from an older version is written in the current format right away, so the
        // next start keeps message text on disk instead of in memory.
        if session.store.needs_rewrite() {
            session.dirty = true;
        }
    }
    let mut pst_queue = Vec::new();
    if let Some(e) = open_requested(&mut |id, p| session.run(id, p), &request, &mut pst_queue) {
        status = e;
    }
    if let Some(v) = view {
        // The calendar's own views open the calendar on that view.
        let id = match v.as_str() {
            "day" => "calendar.viewDay".to_string(),
            "workweek" => "calendar.viewWorkWeek".to_string(),
            "week" => "calendar.viewWeek".to_string(),
            "month" => "calendar.viewMonth".to_string(),
            other => format!("view.{other}"),
        };
        let _ = session.run(&id, &serde_json::Value::Null);
    }
    if !status.is_empty() {
        session.status = status;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_app_id("io.github.stdenis1980.ibercorreo")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([760.0, 480.0]);
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/app-icon/hicolor/256x256/apps/io.github.stdenis1980.ibercorreo.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let persist = !sample;
    // Tinta Office: error reports, sent only with consent (asked at the first start). Not for
    // the sample mailbox, which is never saved.
    // Tinta Office: the What's new window opens once after an update (not for the sample mailbox).
    ibercorreo_ui_egui::tinta_whats_new::enable(data_dir().filter(|_| persist && store_path.is_some()));
    let reports = tinta_report::dir(data_dir(), persist && store_path.is_some());
    if let Some(dir) = &reports {
        tinta_report::install(dir.clone(), None, "release");
    }
    let saved = persist && store_path.is_some();
    eframe::run_native(
        NAME,
        options,
        Box::new(move |_cc| {
            let warming = warm_search(&session.store).map(|h| (h, Instant::now()));
            let store_sync_minutes = session.store.sync_minutes();
            let mut app = App::new(session);
            app.oauth_ready = oauth::configured().iter().map(|p| p.id.to_string()).collect();
            app.error_reports_dir = reports;
            // Tinta Office: at start only with a mailbox that is saved, never for the sample one.
            app.tinta_updates.available = true;
            if saved && app.session.store.updates.due(now().to_unix()) {
                app.tinta_updates.check(false);
            }
            Ok(Box::new(Shell {
                app,
                updates: tinta_update_check::Check::default(),
                last_save: Instant::now(),
                saving: None,
                persist,
                worker: None,
                outcome: Vec::new(),
                more: false,
                finder: None,
                exchange_finder: None,
                watchers: HashMap::new(),
                ctx: None,
                credentials: HashMap::new(),
                sign_in: None,
                // A first Send/Receive right after start.
                // The first Send/Receive comes at start, whatever the period.
                next_sync: Some(Instant::now()),
                sync_minutes: store_sync_minutes,
                passwords: HashMap::new(),
                inbox,
                gnome: if persist { gnome_calendar::Exporter::start() } else { None },
                eds_refresh: None,
                gnome_finder: None,
                settings_open: false,
                pst_queue,
                pst: None,
                export: None,
                pictures: Vec::new(),
                warming,
                picking: None,
                saving_as: None,
                settings_dialog: None,
                paste_key_typed: false,
            }))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlook_data_files_are_queued_not_read_in_the_window() {
        let dir = std::env::temp_dir().join(format!("ibercorreo-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let eml = dir.join("a.eml");
        std::fs::write(&eml, "Subject: hi\r\n\r\nbody").unwrap();
        let request = single_instance::Request {
            imports: vec![dir.join("Archive.PST"), eml, dir.join("old.ost"), dir.join("Archive.PST")],
            mailto: Vec::new(),
        };
        let mut ran = Vec::new();
        let mut queue = Vec::new();
        let status = open_requested(
            &mut |id, _| {
                ran.push(id.to_string());
                Ok(serde_json::Value::Null)
            },
            &request,
            &mut queue,
        );
        assert_eq!(status, None, "missing archives are not opened here, so no error yet");
        assert_eq!(ran, ["message.importEml"]);
        assert_eq!(queue, [dir.join("Archive.PST"), dir.join("old.ost")], "once each, in order");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exports_go_to_documents_else_home() {
        let home = PathBuf::from("/home/ana");
        let env = |vars: &'static [(&'static str, &'static str)]| move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| PathBuf::from(v));
        let unix = env(&[("HOME", "/home/ana"), ("USERPROFILE", "/home/ana")]);
        let documents = home.join("Documents");
        let onedrive = home.join("OneDrive").join("Documents");
        assert_eq!(export_parent(&unix, &|p| p == documents), Some(documents.clone()));
        assert_eq!(export_parent(&unix, &|p| p == onedrive), Some(onedrive.clone()), "Documents kept by OneDrive");
        assert_eq!(export_parent(&unix, &|_| false), Some(home.clone()), "no Documents: the home folder");
        assert_eq!(export_parent(&env(&[]), &|_| true), None);
        let flatpak = export_parent(&env(&[("HOME", "/home/ana"), ("FLATPAK_ID", "io.github.stdenis1980.ibercorreo")]), &|_| true);
        assert!(flatpak.as_ref().is_none_or(|p| p.ends_with("Exports") && !p.starts_with(&documents)), "the sandbox's own folder: {flatpak:?}");
    }

    #[test]
    fn a_missing_or_foreign_file_is_an_error_not_a_panic() {
        assert!(read_pst(std::path::Path::new("/nonexistent/x.pst"), &|_| None, |_, _| {}).is_err());
        let file = std::env::temp_dir().join(format!("ibercorreo-notpst-{}.pst", std::process::id()));
        std::fs::write(&file, b"not an archive").unwrap();
        assert!(read_pst(&file, &|_| None, |_, _| {}).unwrap_err().contains(".pst"));
        let _ = std::fs::remove_file(&file);
    }
}
