//! Undo send (Tinta): with a wait chosen under the compose buttons, a letter sent now stays in the
//! Outbox for a few seconds, and a small window in the corner counts them down with an Undo
//! button that takes the letter back into Drafts, open again for editing.

use egui::{RichText, Ui};
use serde_json::json;

use ibercorreo_core::{FolderRole, MessageId};

use crate::App;
use crate::chrome;
use crate::i18n::{tf, tl};

/// The waits offered, in seconds (0 is off).
pub(crate) const WAITS: [u8; 5] = [0, 5, 10, 20, 30];

pub(crate) const LABEL: &str = "Undo send";

pub(crate) fn wait_label(seconds: u8) -> String {
    match seconds {
        0 => tl("Off").to_string(),
        n => tf("{n} s", &[("n", &n.to_string())]),
    }
}

impl App {
    /// Remember a letter just sent so the corner window can offer Undo; nothing when it was not
    /// held back.
    pub(crate) fn note_undo(&mut self, id: u64) {
        let held = self.session.store.message(MessageId(id)).is_ok_and(|m| m.send_at.is_some()) && self.session.store.undo_send_seconds() > 0;
        self.undo_toast = held.then_some(id);
    }

    /// The corner window with the seconds left and Undo; it goes when the letter does.
    pub(crate) fn undo_send_window(&mut self, ui: &mut Ui) {
        let Some(id) = self.undo_toast else { return };
        let ctx = ui.ctx().clone();
        let t = self.tokens;
        let left = self.session.store.message(MessageId(id)).ok().and_then(|m| {
            let in_outbox = self.session.store.folder(m.folder).is_ok_and(|f| f.role == FolderRole::Outbox);
            let at = m.send_at.filter(|_| in_outbox)?;
            Some(at.to_unix().saturating_sub(self.session.now().to_unix()))
        });
        let Some(left) = left.filter(|l| *l > 0) else {
            self.undo_toast = None;
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let mut undo = false;
        chrome::corner_window(&ctx, "undo-send", tl(LABEL), [-16.0, -40.0], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf("Sent. {n} s left to undo", &[("n", &left.to_string())])).color(t.text));
                undo = chrome::button(ui, &t, chrome::Kind::Primary, None, "Undo", true).clicked();
            });
        });
        if undo {
            self.undo_toast = None;
            self.run("message.cancelSend", json!({ "id": id }));
            self.run("message.select", json!({ "id": id }));
        }
    }
}
