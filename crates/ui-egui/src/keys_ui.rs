//! Tinta: the Keyboard shortcuts window, and Export settings / Import settings, in the title bar's
//! settings menu. Everything the window does is a command ([`ibercorreo_engine::keys`]:
//! `shortcut.list`, `shortcut.set`, `shortcut.reset`, `settings.export`, `settings.import`).
//!
//! Choosing a key: **Change** on a row, then press the keys. Escape cancels; a key another command
//! has is not taken without asking. Files are read and written by the app shell
//! ([`App::take_settings_request`]), which owns the file dialogs.

use egui::{Context, InputState, Key, RichText, Ui};
use serde_json::{Value, json};

use ibercorreo_engine::Session;
use ibercorreo_engine::keys::{self, Chord};

use crate::App;
use crate::chrome::{self, Kind, Part};
use crate::i18n::tl;

pub(crate) const TITLE: &str = "Keyboard shortcuts";
pub(crate) const MENU_EXPORT: &str = "Export settings…";
pub(crate) const MENU_IMPORT: &str = "Import settings…";
pub(crate) const MENU_TIP: &str = "Keyboard shortcuts and settings";
pub(crate) const HELP: &str = "Choose Change, then press the keys you want. Escape cancels. Keys typed in a field are never shortcuts.";
pub(crate) const CHANGE: &str = "Change";
pub(crate) const RESET: &str = "Reset";
pub(crate) const RESET_ALL: &str = "Reset all";
pub(crate) const PRESS: &str = "Press the keys… (Esc cancels)";
pub(crate) const NONE: &str = "None";
pub(crate) const NO_KEY: &str = "Commands without a key";
pub(crate) const TAKE: &str = "Use it here";
pub(crate) const TAKEN: &str = "{key} is already the key of “{name}”.";
pub(crate) const EXPORTED: &str = "Settings saved to {name}. Accounts and passwords are not in it.";
pub(crate) const IMPORTED: &str = "Settings restored: {n} values.";
pub(crate) const IMPORT_FAILED: &str = "These settings could not be restored: {why}";

/// The strings this module shows, for the translation test.
#[cfg(test)]
pub(crate) const STRINGS: &[&str] =
    &[TITLE, MENU_EXPORT, MENU_IMPORT, MENU_TIP, HELP, CHANGE, RESET, RESET_ALL, PRESS, NONE, TAKE, TAKEN, EXPORTED, IMPORTED, IMPORT_FAILED];

/// What the shell is asked to do with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsFile {
    /// Ask where to save the settings file, and write [`App::settings_text`] there.
    Export,
    /// Ask which settings file to read, and give its text to [`App::import_settings_text`].
    Import,
}

#[derive(Debug, Default)]
pub(crate) struct State {
    pub(crate) open: bool,
    /// The command whose key is being chosen.
    pub(crate) recording: Option<String>,
    /// A key another command has, and what the person chose: command, key, the other's name.
    taken: Option<(String, String, String)>,
    file: Option<SettingsFile>,
}

/// The search box, which the key of `search.messages` moves the keyboard to.
pub(crate) fn search_id() -> egui::Id {
    egui::Id::new("tinta-search-box")
}

/// The commands the window runs on a key now, with their keys.
pub(crate) fn bound(session: &Session) -> Vec<(&'static str, Chord)> {
    let store = &session.store;
    let mut out = Vec::new();
    let mut ids: Vec<&'static str> = keys::DEFAULTS.iter().map(|(id, _)| *id).collect();
    for id in store.shortcuts.keys() {
        if let Some(spec) = ibercorreo_engine::commands::find(id).filter(|spec| !ids.contains(&spec.id)) {
            ids.push(spec.id);
        }
    }
    for id in ids {
        if let Some(chord) = keys::effective(store, id) {
            out.push((id, chord));
        }
    }
    out
}

/// Whether `chord` was pressed this frame.
pub(crate) fn pressed(input: &InputState, chord: &Chord) -> bool {
    Key::from_name(&chord.key).is_some_and(|key| {
        input.key_pressed(key) && input.modifiers.command == chord.ctrl && input.modifiers.alt == chord.alt && input.modifiers.shift == chord.shift
    })
}

/// The key being pressed this frame, as stored text, once it is more than a modifier.
fn pressed_chord(input: &InputState) -> Option<String> {
    input.events.iter().find_map(|e| match e {
        egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => {
            let chord = Chord { ctrl: modifiers.command, alt: modifiers.alt, shift: modifiers.shift, key: key.name().to_string() };
            // A modifier on its own (Control pressed first) is not the key yet.
            Chord::parse(&chord.text()).map(|c| c.text())
        }
        _ => None,
    })
}

fn display(key: &str) -> String {
    if cfg!(target_os = "macos") { key.replace("Ctrl", "⌘") } else { key.to_string() }
}

impl App {
    /// The settings menu in the title bar.
    pub(crate) fn settings_menu(&mut self, ui: &mut Ui) {
        let t = self.tokens;
        let mut open = false;
        let mut file = None;
        let mut updates = None;
        let (available, at_start) = (self.tinta_updates.available, self.session.store.updates.at_start);
        self.icon_menu(ui, crate::icons::Icon::Gear, tl(MENU_TIP), |ui| {
            if chrome::menu_item(ui, &t, tl(TITLE), false) {
                open = true;
            }
            if chrome::menu_item(ui, &t, tl(MENU_EXPORT), false) {
                file = Some(SettingsFile::Export);
            }
            if chrome::menu_item(ui, &t, tl(MENU_IMPORT), false) {
                file = Some(SettingsFile::Import);
            }
            updates = crate::tinta_updates_ui::menu(ui, &t, available, at_start);
        });
        if open {
            self.keys.open = true;
        }
        if file.is_some() {
            self.keys.file = file;
        }
        if let Some((command, params)) = updates {
            self.run(command, params);
        }
    }

    /// Whether the person asked to save or restore settings since the last call. Taken once.
    pub fn take_settings_request(&mut self) -> Option<SettingsFile> {
        self.keys.file.take()
    }

    /// The settings file's text, for the shell to write.
    pub fn settings_text(&mut self) -> Option<String> {
        let out = self.session.run("settings.export", &json!({})).ok()?;
        out.get("settings").and_then(Value::as_str).map(str::to_owned)
    }

    /// The shell wrote the settings file `name`.
    pub fn settings_saved(&mut self, name: &str) {
        self.session.status = tl(EXPORTED).replace("{name}", name);
    }

    /// The shell read a settings file: apply it.
    pub fn import_settings_text(&mut self, text: &str) {
        self.session.status = match self.session.run("settings.import", &json!({ "text": text })) {
            Ok(v) => tl(IMPORTED).replace("{n}", &v.get("applied").and_then(Value::as_u64).unwrap_or(0).to_string()),
            Err(e) => tl(IMPORT_FAILED).replace("{why}", &e.to_string()),
        };
        self.due_checked = None;
    }

    /// The Keyboard shortcuts window, while it is open.
    pub(crate) fn keys_window(&mut self, ctx: &Context) {
        if !self.keys.open {
            return;
        }
        if let Some(id) = self.keys.recording.clone() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.keys.recording = None;
            } else if let Some(text) = ctx.input(pressed_chord) {
                self.keys.recording = None;
                self.set_key(&id, &text, false);
            }
        } else if self.keys.taken.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.keys.open = false;
            return;
        }
        let mut rows = self
            .session
            .run("shortcut.list", &json!({}))
            .ok()
            .and_then(|v| v.get("shortcuts").cloned())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        // Commands that have a key first; the rest, which a key can be given to, below.
        rows.sort_by_key(|r| r.get("key").and_then(Value::as_str).is_none_or(str::is_empty));
        let t = self.tokens;
        let mut open = true;
        let mut change: Option<String> = None;
        let mut reset: Option<Option<String>> = None;
        let mut take = false;
        let recording = self.keys.recording.clone();
        let taken = self.keys.taken.clone();
        chrome::dialog(ctx, &t, "keyboard-shortcuts", tl(TITLE), 560.0, &mut open, |ui, part| match part {
            Part::Footer => {
                chrome::footer_right(ui, |ui| {
                    if chrome::button(ui, &t, Kind::Secondary, None, RESET_ALL, true).clicked() {
                        reset = Some(None);
                    }
                });
            }
            _ => {
                ui.add(egui::Label::new(RichText::new(tl(HELP)).color(t.text_weak)).wrap());
                if let Some((_, key, name)) = &taken {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tl(TAKEN).replace("{key}", &display(key)).replace("{name}", tl(name))).color(t.flag));
                        if chrome::button(ui, &t, Kind::Primary, None, TAKE, true).clicked() {
                            take = true;
                        }
                    });
                }
                ui.add_space(8.0);
                let mut grid = 0;
                let mut open_grid = |ui: &mut Ui, rows: &[&Value], grid_id: usize| {
                    egui::Grid::new(("keys-grid", grid_id)).num_columns(3).spacing([18.0, 8.0]).show(ui, |ui| {
                        for row in rows {
                            let id = row.get("command").and_then(Value::as_str).unwrap_or_default();
                            let label = row.get("label").and_then(Value::as_str).unwrap_or(id);
                            let key = row.get("key").and_then(Value::as_str).unwrap_or_default();
                            let why = row.get("why").and_then(Value::as_str).unwrap_or_default();
                            let changed = row.get("changed").and_then(Value::as_bool).unwrap_or(false);
                            ui.add(egui::Label::new(RichText::new(tl(label)).color(t.text)).extend());
                            let shown = if recording.as_deref() == Some(id) {
                                tl(PRESS).to_string()
                            } else if key.is_empty() {
                                tl(NONE).to_string()
                            } else {
                                display(key)
                            };
                            ui.add(egui::Label::new(RichText::new(shown).strong().color(t.accent)));
                            if !why.is_empty() {
                                ui.add(egui::Label::new(RichText::new(tl(why)).color(t.text_weak)).wrap());
                            } else {
                                ui.horizontal(|ui| {
                                    if chrome::button(ui, &t, Kind::Quiet, None, CHANGE, true).clicked() {
                                        change = Some(id.to_string());
                                    }
                                    if changed && chrome::button(ui, &t, Kind::Quiet, None, RESET, true).clicked() {
                                        reset = Some(Some(id.to_string()));
                                    }
                                });
                            }
                            ui.end_row();
                        }
                    });
                };
                let with_key: Vec<&Value> = rows.iter().filter(|r| r.get("key").and_then(Value::as_str).is_some_and(|k| !k.is_empty())).collect();
                let without: Vec<&Value> = rows.iter().filter(|r| r.get("key").and_then(Value::as_str).is_none_or(str::is_empty)).collect();
                open_grid(ui, &with_key, grid);
                if !without.is_empty() {
                    grid += 1;
                    ui.add_space(12.0);
                    ui.label(RichText::new(tl(NO_KEY)).strong().color(t.text_weak));
                    ui.add_space(4.0);
                    open_grid(ui, &without, grid);
                }
            }
        });
        if !open {
            self.keys.open = false;
            self.keys.recording = None;
            self.keys.taken = None;
        }
        if let Some(id) = change {
            self.keys.taken = None;
            self.keys.recording = Some(id);
        }
        if let Some(which) = reset {
            let params = which.map_or_else(|| json!({}), |id| json!({ "command": id }));
            self.run("shortcut.reset", params);
            self.keys.taken = None;
        }
        if let Some((id, key, _)) = take.then(|| self.keys.taken.take()).flatten() {
            self.set_key(&id, &key, true);
        }
    }

    /// Gives `id` the key `text`; a key another command has is offered, not taken, unless `replace`.
    fn set_key(&mut self, id: &str, text: &str, replace: bool) {
        match self.session.run("shortcut.set", &json!({ "command": id, "key": text, "replace": replace })) {
            Ok(_) => self.keys.taken = None,
            Err(e) => {
                let message = e.to_string();
                let other = message.rsplit_once("key of ").map(|(_, name)| name.trim().to_string()).filter(|_| message.contains("already the key"));
                match other.and_then(|cmd| ibercorreo_engine::commands::find(&cmd).map(|c| c.label)) {
                    Some(name) => self.keys.taken = Some((id.to_string(), text.to_string(), name.to_string())),
                    None => self.session.status = message,
                }
            }
        }
        self.due_checked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, has};
    use ibercorreo_core::Date;
    use ibercorreo_engine::Session;

    #[test]
    fn every_string_is_translated() {
        for lang in Language::ALL {
            if lang == Language::En {
                continue;
            }
            for s in STRINGS.iter().copied().chain(ibercorreo_engine::keys::NEEDS_A_CHOICE.iter().map(|(_, why)| *why)) {
                assert!(has(lang, s), "{lang:?}: {s}");
            }
        }
    }

    /// The window listens for what the person chose, not for what it shipped with.
    #[test]
    fn a_changed_key_is_the_one_the_window_listens_for() {
        let mut session = Session::new(ibercorreo_store::Store::new(), Date::new(2026, 12, 22).unwrap());
        let keys = |s: &Session, id: &str| bound(s).into_iter().find(|(c, _)| *c == id).map(|(_, k)| k.text());
        assert_eq!(keys(&session, "message.compose").as_deref(), Some("Ctrl+N"));
        session.run("shortcut.set", &json!({"command": "message.compose", "key": "Ctrl+Alt+M"})).unwrap();
        assert_eq!(keys(&session, "message.compose").as_deref(), Some("Ctrl+Alt+M"));
        session.run("shortcut.set", &json!({"command": "message.compose", "key": ""})).unwrap();
        assert_eq!(keys(&session, "message.compose"), None, "a key taken away is not listened for");
    }
}
