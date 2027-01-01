//! Tinta Office: the update window ([`crate::tinta_updates`]) and its part of the title bar's
//! settings menu: Check for updates and the check at start.

use egui::{Key, RichText, Ui};
use serde_json::{Value, json};

use crate::App;
use crate::chrome::{self, Kind, Part};
use crate::i18n;
use crate::theme::Tokens;
use crate::tinta_updates::{self as updates, Shown};

const APP: &str = "Tinta Correo";

fn tr(text: &'static str) -> &'static str {
    updates::tr(i18n::current().code(), text)
}

/// The items in the settings menu, in builds that can check: the command to run and its
/// parameters when the person chose one.
pub(crate) fn menu(ui: &mut Ui, t: &Tokens, available: bool, at_start: bool) -> Option<(&'static str, Value)> {
    if !available {
        return None;
    }
    let mut action = None;
    ui.separator();
    if chrome::menu_item(ui, t, tr(updates::CHECK), false) {
        action = Some(("help.checkForUpdates", json!({})));
        ui.close();
    }
    let mut on = at_start;
    ui.set_max_width(400.0);
    if ui.checkbox(&mut on, tr(updates::AT_START)).changed() {
        action = Some(("file.updateCheck", json!({"value": on})));
    }
    ui.add(egui::Label::new(RichText::new(tr(updates::NOTE)).small().color(t.text_weak)).wrap());
    action
}

/// Each frame: passes a request on to the desktop app and draws the window while it has
/// something to say, after the first-start question about error reports is answered.
pub(crate) fn show(app: &mut App, ctx: &egui::Context) {
    if std::mem::take(&mut app.session.update_check_requested) {
        if app.tinta_updates.available {
            app.tinta_updates.check(true);
        } else {
            app.session.status = "Updates are checked only in the Tinta Office desktop app".into();
        }
    }
    if crate::tinta_reports_ui::asks(app) {
        return;
    }
    let current = env!("CARGO_PKG_VERSION");
    let (title, text, offer) = match app.tinta_updates.shown() {
        Shown::Nothing => return,
        Shown::Checking => (updates::SECTION, tr(updates::CHECKING).to_owned(), None),
        Shown::Current => (updates::SECTION, tr(updates::CURRENT).replace("{current}", current), None),
        Shown::Failed => (updates::SECTION, tr(updates::FAILED).to_owned(), None),
        Shown::Offer(offer) => {
            let text = tr(updates::OFFER).replace("{app}", APP).replace("{version}", &offer.version).replace("{current}", current);
            (updates::TITLE, text, Some(offer.clone()))
        }
    };
    let t = app.tokens;
    let (mut open, mut close, mut page) = (true, false, None);
    let modal = chrome::modal_dialog(ctx, &t, "tinta-updates", tr(title), 460.0, Some(&mut open), |ui, part| match part {
        Part::Body => {
            let said = ui.add(egui::Label::new(RichText::new(text.as_str()).color(t.text)).wrap());
            // The window comes up by itself: a screen reader reads it at once.
            ui.ctx().accesskit_node_builder(said.id, |node| node.set_live(egui::accesskit::Live::Polite));
        }
        Part::Footer => {
            ui.horizontal(|ui| {
                chrome::footer_right(ui, |ui| {
                    let Some(offer) = &offer else {
                        let button = chrome::button(ui, &t, Kind::Primary, None, tr(updates::CLOSE), true);
                        close |= first_focus(ui, &button).clicked();
                        return;
                    };
                    if chrome::button(ui, &t, Kind::Primary, None, tr(updates::DOWNLOAD), true).clicked() {
                        page = Some(updates::download_page(i18n::current().code()).to_owned());
                    }
                    // Later has the keyboard first: an Enter meant for something else puts the offer off.
                    let later = chrome::button(ui, &t, Kind::Secondary, None, tr(updates::LATER), true);
                    close |= first_focus(ui, &later).clicked();
                    if chrome::button(ui, &t, Kind::Quiet, None, tr(updates::NEWS), true).clicked() {
                        page = Some(offer.page.clone());
                    }
                });
            });
        }
    });
    if let Some(page) = page {
        ctx.open_url(egui::OpenUrl::new_tab(page));
        close = true;
    }
    if close || !open || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.tinta_updates.close();
    }
}

/// Gives `button` the keyboard when nothing in the window has it.
fn first_focus<'a>(ui: &Ui, button: &'a egui::Response) -> &'a egui::Response {
    if ui.memory(|m| m.focused().is_none()) {
        button.request_focus();
    }
    button
}

#[cfg(test)]
mod tests {
    use ibercorreo_core::Date;
    use ibercorreo_engine::Session;

    use super::*;
    use crate::tinta_updates::Offer;

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> (Vec<String>, Vec<String>) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1360.0, 860.0));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| app.ui(ui));
        out.textures_delta.clear();
        let texts = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.job.text.clone()) } else { None });
        (texts.collect(), app.take_links())
    }

    fn key(key: Key) -> Vec<egui::Event> {
        vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]
    }

    fn offered() -> (App, egui::Context) {
        let mut app = App::new(Session::new(ibercorreo_store::Store::new(), Date::EPOCH));
        app.tinta_updates.available = true;
        app.tinta_updates.check(false);
        let page = "https://github.com/owner/app/releases/tag/v99.0.0".to_owned();
        app.tinta_updates.finished(Ok(Some(Offer { version: "99.0.0".into(), page })));
        (app, egui::Context::default())
    }

    /// The offer names both versions; Enter on it as it appears puts it off and opens nothing,
    /// and Tab reaches Download, which opens the website.
    #[test]
    fn the_offer_is_put_off_or_opens_the_download_page_by_keyboard() {
        let (mut app, ctx) = offered();
        let mut texts = Vec::new();
        for _ in 0..3 {
            texts = frame(&mut app, &ctx, Vec::new()).0;
        }
        assert!(texts.iter().any(|t| t.contains("99.0.0") && t.contains(env!("CARGO_PKG_VERSION"))), "{texts:?}");
        let (_, links) = frame(&mut app, &ctx, key(Key::Enter));
        assert!(links.is_empty(), "{links:?}");
        assert_eq!(app.tinta_updates.shown(), &Shown::Nothing);

        let (mut app, ctx) = offered();
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let mut opened = Vec::new();
        for _ in 0..4 {
            frame(&mut app, &ctx, key(Key::Tab));
            frame(&mut app, &ctx, Vec::new());
            if ctx.memory(|m| m.focused()).is_some() {
                opened.extend(frame(&mut app, &ctx, key(Key::Space)).1);
            }
            if app.tinta_updates.shown() == &Shown::Nothing {
                break;
            }
        }
        assert!(!opened.is_empty(), "Tab leads from Later to a button that opens a page");
        assert!(opened.iter().all(|url| url.starts_with("https://")), "{opened:?}");
    }

    /// Without the desktop app behind it, the command says so instead of a window that never ends.
    #[test]
    fn a_build_that_cannot_check_says_so() {
        let (mut app, ctx) = (App::new(Session::new(ibercorreo_store::Store::new(), Date::EPOCH)), egui::Context::default());
        app.run("help.checkForUpdates", json!({}));
        frame(&mut app, &ctx, Vec::new());
        assert_eq!(app.tinta_updates.shown(), &Shown::Nothing);
        assert!(app.session.status.contains("desktop app"), "{}", app.session.status);
    }
}
