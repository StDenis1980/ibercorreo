//! Folder actions (Tinta): Mark all as read, and Empty folder for Deleted Items and Junk. The
//! second one deletes for good, also from the server at the next Send/Receive, so the window
//! asks first and names the number of messages (`folder.empty` wants that number back).

use egui::{Key, RichText, Ui};
use serde_json::json;

use ibercorreo_core::FolderId;

use crate::App;
use crate::chrome;
use crate::i18n::{tf, tl};

pub(crate) const MARK_ALL: &str = "Mark all as read";
pub(crate) const EMPTY: &str = "Empty folder…";
pub(crate) const TITLE: &str = "Empty this folder?";
pub(crate) const ASK: &str = "This deletes {n} messages for good, also from the server at the next Send/Receive.";
pub(crate) const DELETE: &str = "Delete for good";

#[cfg(test)]
const STRINGS: &[&str] = &[MARK_ALL, EMPTY, TITLE, ASK, DELETE];

impl App {
    /// The question, while one is open. Enter empties, Escape keeps everything.
    pub(crate) fn empty_folder_window(&mut self, ui: &mut Ui) {
        let Some(folder) = self.confirm_empty else { return };
        let count = self.session.store.messages_in(folder).len();
        if count == 0 {
            self.confirm_empty = None;
            return;
        }
        let t = self.tokens;
        let mut open = true;
        let mut answer: Option<bool> = None;
        chrome::dialog(ui.ctx(), &t, "empty-folder", tl(TITLE), 460.0, &mut open, |ui, part| {
            use chrome::{Kind, Part};
            match part {
                Part::Footer => {
                    ui.horizontal(|ui| {
                        chrome::footer_right(ui, |ui| {
                            if chrome::button(ui, &t, Kind::Primary, None, DELETE, true).clicked() {
                                answer = Some(true);
                            }
                            if chrome::button(ui, &t, Kind::Secondary, None, "Cancel", true).clicked() {
                                answer = Some(false);
                            }
                        });
                    });
                }
                _ => {
                    ui.add(egui::Label::new(RichText::new(tf(ASK, &[("n", &count.to_string())])).color(t.text)).wrap());
                }
            }
        });
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if enter {
            answer = answer.or(Some(true));
        }
        if escape || !open {
            answer = answer.or(Some(false));
        }
        match answer {
            Some(true) => {
                self.confirm_empty = None;
                self.run("folder.empty", json!({ "folder": folder.0, "confirm": count }));
            }
            Some(false) => self.confirm_empty = None,
            None => {}
        }
    }

    pub(crate) fn ask_empty(&mut self, folder: FolderId) {
        self.confirm_empty = Some(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, has};

    #[test]
    fn every_string_is_translated() {
        for lang in Language::ALL {
            if lang == Language::En {
                continue;
            }
            for s in STRINGS {
                assert!(has(lang, s), "{lang:?}: {s}");
            }
        }
    }
}
