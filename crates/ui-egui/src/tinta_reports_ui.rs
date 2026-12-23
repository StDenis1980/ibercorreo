//! Tinta Office: the first-start question about automatic error reports, and the title bar's
//! Error reports menu that changes it ([`ibercorreo_store::tinta_reports`] keeps the choice in the
//! store, `file.errorReports` changes it; the desktop app writes and sends the reports). Both show
//! only in builds that can send reports: the desktop app sets [`App::error_reports_dir`] then.

use egui::{RichText, Ui};
use serde_json::json;

use crate::App;
use crate::chrome::{self, Kind, Part};
use crate::i18n::{tf, tl};

pub(crate) const TITLE: &str = "Send error reports automatically?";
pub(crate) const WHAT: &str = "When the app crashes or stops responding, it can send a report so the problem gets fixed without you writing to us. A report holds the app version, the system, the language, where in the code the error happened and the last lines of the technical log. Never the text of your documents, file names, folders, e-mail addresses or passwords.";
pub(crate) const RIGHTS: &str = "Reports go to Tinta Office (report.tintaoffice.com, stored in the EU) and are deleted after 90 days. You can change this at any time from “Error reports” in the status bar and delete your reports from the server there. Details: tintaoffice.com/aviso-legal";
pub(crate) const YES: &str = "Yes, send reports";
pub(crate) const NO: &str = "No";
pub(crate) const SECTION: &str = "Error reports";
pub(crate) const CHECKBOX: &str = "Send error reports automatically";
pub(crate) const ID: &str = "Installation id: {id}";
pub(crate) const FORGET: &str = "Delete my reports from the server";
pub(crate) const PENDING: &str = "Deletion requested: it completes the next time the app is online.";
pub(crate) const FOLDER: &str = "Open the reports folder";

#[cfg(test)]
const STRINGS: [&str; 11] = [TITLE, WHAT, RIGHTS, YES, NO, SECTION, CHECKBOX, ID, FORGET, PENDING, FOLDER];

/// Whether the question is due: a build that sends, and no answer yet.
pub(crate) fn asks(app: &App) -> bool {
    app.error_reports_dir.is_some() && app.session.store.error_reports.consent.is_none()
}

/// The question, over everything, until it is answered once.
pub(crate) fn first_start(app: &mut App, ctx: &egui::Context) {
    if !asks(app) {
        return;
    }
    let t = app.tokens;
    chrome::modal_dialog(ctx, &t, "tinta.errorReports", tl(TITLE), 500.0, None, |ui, part| match part {
        Part::Body => {
            ui.label(tl(WHAT));
            ui.add_space(8.0);
            ui.label(RichText::new(tl(RIGHTS)).small().color(t.text_weak));
        }
        Part::Footer => chrome::footer_right(ui, |ui| {
            if chrome::button(ui, &t, Kind::Primary, None, YES, true).clicked() {
                app.run("file.errorReports", json!({"value": true}));
            }
            if chrome::button(ui, &t, Kind::Secondary, None, NO, true).clicked() {
                app.run("file.errorReports", json!({"value": false}));
            }
        }),
    });
}

/// The title bar's Error reports menu.
pub(crate) fn menu(app: &mut App, ui: &mut Ui) {
    let Some(dir) = app.error_reports_dir.clone() else { return };
    let r = app.session.store.error_reports.clone();
    let mut action = None;
    let t = app.tokens;
    app.icon_menu(ui, crate::icons::Icon::Report, tl(SECTION), |ui| {
        ui.set_max_width(400.0);
        chrome::menu_title(ui, &t, tl(SECTION));
        let mut on = r.consent == Some(true);
        if ui.checkbox(&mut on, tl(CHECKBOX)).changed() {
            action = Some(json!({"value": on}));
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(tl(WHAT)).small().color(t.text_weak)).wrap());
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(tl(RIGHTS)).small().color(t.text_weak)).wrap());
        if !r.install_id.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(tf(ID, &[("id", &r.install_id)])).small().monospace().color(t.text_weak));
        }
        if r.forget_pending.is_some() {
            ui.add(egui::Label::new(RichText::new(tl(PENDING)).small().color(t.text_weak)).wrap());
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if chrome::button(ui, &t, Kind::Quiet, None, FOLDER, true).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("file://{}", dir.display())));
            }
            if chrome::button(ui, &t, Kind::Danger, Some(crate::icons::Icon::Trash), FORGET, !r.install_id.is_empty()).clicked() {
                action = Some(json!({"forget": true}));
            }
        });
    });
    if let Some(params) = action {
        app.run("file.errorReports", params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, has};

    fn app(dir: Option<std::path::PathBuf>) -> App {
        let session = ibercorreo_engine::Session::new(ibercorreo_store::Store::new(), ibercorreo_core::Date::EPOCH);
        let mut app = App::new(session);
        app.error_reports_dir = dir;
        app
    }

    /// Only a build that sends asks, and only until the question is answered.
    #[test]
    fn asks_once_and_only_in_builds_that_send() {
        assert!(!asks(&app(None)));
        let mut a = app(Some(std::env::temp_dir().join("tinta-reports-test")));
        assert!(asks(&a));
        a.run("file.errorReports", json!({"value": false}));
        assert!(!asks(&a));
        assert!(a.session.dirty, "the answer is saved with the mailbox");
    }

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1360.0, 860.0)));
        let input = egui::RawInput { screen_rect, events, ..Default::default() };
        ctx.run_ui(input, |ui| app.ui(ui)).textures_delta.clear();
    }

    /// While the question is up, shortcuts must not reach the mailbox under it: the mouse is blocked by
    /// the modal, and the keyboard has to be as well.
    #[test]
    fn keys_under_the_question_do_not_switch_the_view() {
        use crate::View;
        let ctx = egui::Context::default();
        let mut a = app(None);
        frame(&mut a, &ctx, vec![]);
        frame(&mut a, &ctx, vec![egui::Event::ModifiersChanged(egui::Modifiers::COMMAND)]);
        let ctrl_2 =
            || vec![egui::Event::Key { key: egui::Key::Num2, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }];
        frame(&mut a, &ctx, ctrl_2());
        assert!(a.session.view == View::Calendar, "the key switches the view when nothing is open");
        a.session.view = View::Mail;
        a.error_reports_dir = Some(std::env::temp_dir().join("tinta-reports-test"));
        frame(&mut a, &ctx, vec![]);
        assert!(asks(&a));
        frame(&mut a, &ctx, ctrl_2());
        assert!(a.session.view == View::Mail, "a key switched the view under the question");
    }

    /// The question and the menu draw without a panic, in a frame with no window.
    #[test]
    fn the_question_and_the_menu_draw() {
        let mut a = app(Some(std::env::temp_dir().join("tinta-reports-test")));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            first_start(&mut a, ui.ctx());
            menu(&mut a, ui);
        });
        // No renderer here: the font atlas upload is dropped on purpose.
        out.textures_delta.clear();
        assert!(asks(&a));
    }

    /// Every string is translated in every language the app offers.
    #[test]
    fn every_string_is_translated() {
        for lang in Language::ALL {
            if lang == Language::En {
                continue;
            }
            for s in STRINGS {
                assert!(has(lang, s), "{}: {s:?}", lang.code());
            }
        }
    }
}
