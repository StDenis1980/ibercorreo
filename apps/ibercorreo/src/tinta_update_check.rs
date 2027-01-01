//! Tinta Office: asks GitHub for the list of releases when the update window
//! ([`ibercorreo_ui_egui::tinta_updates`]) wants to know, on a thread of its own. The request
//! carries nothing about the person or the mailbox.

use std::sync::mpsc::{Receiver, channel};

use ibercorreo_ui_egui::App;
use ibercorreo_ui_egui::tinta_updates::{Offer, Shown, newer, releases_url};

/// The fork's repository: its releases are what the website offers.
const REPO: &str = "StDenis1980/ibercorreo";

/// A check that is running.
#[derive(Default)]
pub struct Check {
    running: Option<Receiver<Result<Option<Offer>, String>>>,
}

impl Check {
    /// Each frame, from the desktop app's `ui`: takes a finished check's answer, then starts the
    /// next one when it is due.
    pub fn tick(&mut self, app: &mut App, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        if let Some(rx) = &self.running {
            let found = match rx.try_recv() {
                Ok(found) => found,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("the check stopped".into()),
            };
            self.running = None;
            app.tinta_updates.finished(found);
            if matches!(app.tinta_updates.shown(), Shown::Offer(_)) {
                // The next offer by itself comes a day later.
                app.session.store.updates.last_offer = crate::now().to_unix();
                app.session.dirty = true;
            }
        }
        if !app.tinta_updates.take_due() {
            return;
        }
        let ((tx, rx), ctx) = (channel(), ctx.clone());
        let started = std::thread::Builder::new().name("tinta-update-check".into()).spawn(move || {
            let _ = tx.send(ask());
            ctx.request_repaint();
        });
        match started {
            Ok(_) => self.running = Some(rx),
            Err(e) => app.tinta_updates.finished(Err(e.to_string())),
        }
    }
}

fn ask() -> Result<Option<Offer>, String> {
    let url = ibercorreo_net::dav::Url::parse(&releases_url(REPO)).map_err(|e| e.to_string())?;
    let mut client = ibercorreo_net::dav_anonymous(&url, &crate::tls()?);
    let reply = client.send("GET", &url.path, &[("Accept", "application/vnd.github+json")], b"").map_err(|e| e.to_string())?;
    if reply.status != 200 {
        return Err(format!("GitHub answered {}", reply.status));
    }
    newer(&String::from_utf8_lossy(&reply.body), REPO, env!("CARGO_PKG_VERSION"))
}
