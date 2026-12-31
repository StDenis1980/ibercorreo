//! Sorting and narrowing the message list (Tinta): a funnel beside the folder's name opens a menu
//! with what to show (all, unread, flagged, with attachments) and the order (newest, oldest,
//! sender, subject, unread first, flagged first). The choice is kept with the mail
//! (`view.filter`, `view.sort`).

use egui::Ui;
use serde_json::json;

use crate::App;
use crate::i18n::tl;

pub(crate) const TIP: &str = "Show and sort";
pub(crate) const SHOW: &str = "Show";
pub(crate) const SORT: &str = "Sort by";

/// What to show: the command's word and its label.
pub(crate) const FILTERS: [(&str, &str); 4] =
    [("all", "All messages"), ("unread", "Unread only"), ("flagged", "Flagged only"), ("attachments", "With attachments only")];

/// The orders: the command's word and its label.
pub(crate) const SORTS: [(&str, &str); 6] = [
    ("newest", "Newest first"),
    ("oldest", "Oldest first"),
    ("sender", "Sender"),
    ("subject", "Subject"),
    ("unread", "Unread first"),
    ("flagged", "Flagged first"),
];

#[cfg(test)]
pub(crate) fn strings() -> Vec<&'static str> {
    let mut v = vec![TIP, SHOW, SORT];
    v.extend(FILTERS.iter().map(|(_, l)| *l));
    v.extend(SORTS.iter().map(|(_, l)| *l));
    v
}

impl App {
    /// Whether the list is narrowed or ordered otherwise than newest first.
    pub(crate) fn list_view_changed(&self) -> bool {
        self.session.store.list_filter.is_some() || self.session.store.list_sort.is_some()
    }

    /// The menu under the funnel.
    pub(crate) fn list_view_menu(&mut self, ui: &mut Ui) {
        let filter = self.session.store.list_filter.clone().unwrap_or_else(|| "all".into());
        let sort = self.session.store.list_sort.clone().unwrap_or_else(|| "newest".into());
        ui.label(egui::RichText::new(tl(SHOW)).small().color(self.tokens.text_weak));
        for (word, label) in FILTERS {
            if ui.selectable_label(filter == word, tl(label)).clicked() {
                self.run("view.filter", json!({ "only": word }));
                ui.close();
            }
        }
        ui.separator();
        ui.label(egui::RichText::new(tl(SORT)).small().color(self.tokens.text_weak));
        for (word, label) in SORTS {
            if ui.selectable_label(sort == word, tl(label)).clicked() {
                self.run("view.sort", json!({ "by": word }));
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::{Language, has};

    #[test]
    fn every_string_is_translated() {
        for lang in Language::ALL {
            if lang == Language::En {
                continue;
            }
            for s in super::strings() {
                assert!(has(lang, s), "{lang:?}: {s}");
            }
        }
    }
}
