//! Tinta: the person's own keys. The window reacts to a short list of keys ([`DEFAULTS`]); the
//! person can give a command another key, take its key away, or give any command that needs no
//! parameters a key of its own. The choices are kept in the store (`Store::shortcuts`) and travel
//! with the settings file ([`ibercorreo_store::preferences`]). Everything here is a command too
//! (`shortcut.list`, `shortcut.set`, `shortcut.reset`), so scripts and agents can do what the
//! Keyboard shortcuts window does.
//!
//! A key is written `Ctrl+Shift+N`: modifiers `Ctrl` (the Command key on a Mac), `Alt`, `Shift`,
//! then one key. Written another way (`ctrl+n`, `Shift+Ctrl+N`), it is read and stored in this
//! shape, so two spellings of one key are one key.

use ibercorreo_core::{Error, Result};
use ibercorreo_store::Store;
use ibercorreo_store::preferences::{MAX_SHORTCUT_LEN, MAX_SHORTCUTS};
use serde_json::{Value, json};

/// Largest settings file the app reads.
pub const MAX_SETTINGS_BYTES: usize = ibercorreo_store::preferences::MAX_BYTES;

use crate::Session;
use crate::commands::{REGISTRY, bool_param, required_str, str_param};

/// The commands the window runs on a key, and the key each has until the person changes it.
pub const DEFAULTS: &[(&str, &str)] = &[
    ("account.sync", "F9"),
    ("calendar.viewDay", "Ctrl+Alt+1"),
    ("calendar.viewWorkWeek", "Ctrl+Alt+2"),
    ("calendar.viewWeek", "Ctrl+Alt+3"),
    ("calendar.viewMonth", "Ctrl+Alt+4"),
    ("calendar.prev", "Alt+Left"),
    ("calendar.next", "Alt+Right"),
    ("message.compose", "Ctrl+N"),
    ("message.reply", "Ctrl+R"),
    ("message.replyAll", "Ctrl+Shift+R"),
    ("message.delete", "Delete"),
    ("view.mail", "Ctrl+1"),
    ("view.calendar", "Ctrl+2"),
    ("view.contacts", "Ctrl+3"),
    ("edit.undo", "Ctrl+Z"),
    ("edit.redo", "Ctrl+Y"),
    ("message.markRead", "Ctrl+Q"),
    ("message.flag", "Insert"),
    ("message.archive", "Backspace"),
    ("message.forward", "Ctrl+F"),
    ("message.send", "Ctrl+Enter"),
    ("search.messages", "Ctrl+E"),
    ("calendar.nextMonth", "Alt+PageDown"),
    ("calendar.prevMonth", "Alt+PageUp"),
    ("event.add", "Ctrl+Shift+A"),
    ("contact.add", "Ctrl+Shift+C"),
    ("file.save", "Ctrl+S"),
];

/// Commands the registry lists a key for that a key cannot run on its own, and why: the key the registry names is
/// shown, not changed.
pub const NEEDS_A_CHOICE: &[(&str, &str)] = &[
    ("message.move", "Needs a choice of folder: use its button"),
    ("calendar.goto", "Needs a date: use its button"),
    ("view.zoom", "Three keys that work together: use the size control"),
];

/// Key names that are written another way: what is read → what is stored.
const ALIASES: &[(&str, &str)] = &[
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("esc", "Escape"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("pagedown", "PageDown"),
    ("pageup", "PageUp"),
];

/// A key, as stored: modifiers in the order Ctrl, Alt, Shift, then the key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Chord {
    /// Reads a key. `None` for text that is not one: no key, an unknown modifier, or a key that is
    /// not a letter, a digit, a function key or a name of 2 to 16 letters.
    pub fn parse(text: &str) -> Option<Chord> {
        if text.len() > MAX_SHORTCUT_LEN {
            return None;
        }
        let mut chord = Chord { ctrl: false, alt: false, shift: false, key: String::new() };
        let mut parts = text.split('+').map(str::trim).collect::<Vec<_>>();
        // "Ctrl++" is Ctrl and the plus key.
        if text.trim_end().ends_with('+') && parts.last() == Some(&"") {
            parts.pop();
            if let Some(last) = parts.last_mut().filter(|l| l.is_empty()) {
                *last = "+";
            }
        }
        let key = parts.pop()?;
        for m in parts {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" | "⌘" => chord.ctrl = true,
                "alt" | "option" | "opt" => chord.alt = true,
                "shift" => chord.shift = true,
                _ => return None,
            }
        }
        // A modifier alone is not a key: `Ctrl`, but also `ControlLeft`, `ShiftRight`, `MetaLeft` as a window reports them.
        let lower = key.to_ascii_lowercase();
        if ["ctrl", "control", "cmd", "command", "alt", "option", "opt", "shift", "meta", "super", "win"]
            .iter()
            .any(|m| lower.starts_with(m) && lower.len() >= m.len())
            && lower.len() > 1
        {
            return None;
        }
        chord.key = canonical_key(key)?;
        Some(chord)
    }

    /// The stored text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] {
            if on {
                out.push_str(name);
                out.push('+');
            }
        }
        out.push_str(&self.key);
        out
    }
}

fn canonical_key(key: &str) -> Option<String> {
    let lower = key.to_ascii_lowercase();
    if let Some((_, name)) = ALIASES.iter().find(|(from, _)| *from == lower) {
        return Some((*name).to_string());
    }
    let mut chars = key.chars();
    let (first, rest) = (chars.next()?, chars.as_str());
    if rest.is_empty() {
        return (first.is_ascii_alphanumeric() || "=-,.;/'[]`\\+".contains(first)).then(|| first.to_ascii_uppercase().to_string());
    }
    // F1 … F35, or a name such as Enter, Tab, Space, Backspace, PageDown, ArrowLeft.
    let function =
        (first == 'F' || first == 'f') && rest.bytes().all(|b| b.is_ascii_digit()) && rest.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n));
    if function {
        return Some(format!("F{rest}"));
    }
    (key.len() <= 16 && key.bytes().all(|b| b.is_ascii_alphabetic())).then(|| {
        let mut name = key.to_ascii_lowercase();
        name[..1].make_ascii_uppercase();
        // `PageDown`, `ArrowLeft`: the second capital is kept from what was written.
        let tail = &key[1..];
        if tail.bytes().any(|b| b.is_ascii_uppercase()) { format!("{}{}", first.to_ascii_uppercase(), tail) } else { name }
    })
}

/// The key `id` has now: the person's choice (empty text: none), else its default.
pub fn effective(store: &Store, id: &str) -> Option<Chord> {
    match store.shortcuts.get(id) {
        Some(text) => Chord::parse(text),
        None => default(id).and_then(Chord::parse),
    }
}

/// The key `id` has until the person changes it.
pub fn default(id: &str) -> Option<&'static str> {
    DEFAULTS.iter().find(|(c, _)| *c == id).map(|(_, k)| *k)
}

/// A key shown but not changed here: [`NEEDS_A_CHOICE`]. The key is the one the registry lists (the first of several is
/// shown as written).
fn fixed(id: &str) -> Option<&'static str> {
    NEEDS_A_CHOICE.iter().find(|(c, _)| *c == id)?;
    REGISTRY.iter().find(|c| c.id == id).and_then(|c| c.shortcut)
}

/// Why `id`'s key cannot be changed, if it cannot.
pub fn why_fixed(id: &str) -> Option<&'static str> {
    NEEDS_A_CHOICE.iter().find(|(c, _)| *c == id).map(|(_, why)| *why)
}

/// Whether the command can run from a key: it needs no parameter.
fn bindable(params: &str) -> bool {
    params.lines().map(str::trim).filter(|l| !l.is_empty()).all(|l| l.split_once(':').is_some_and(|(name, _)| name.trim_end().ends_with('?')))
}

/// Every command a key can run, with the key it has now.
fn rows(store: &Store) -> Vec<Value> {
    REGISTRY
        .iter()
        .filter(|c| default(c.id).is_some() || fixed(c.id).is_some() || bindable(c.params))
        .filter(|c| !matches!(c.id, "shortcut.set" | "shortcut.reset" | "shortcut.list" | "settings.import" | "settings.export"))
        .map(|c| {
            let key = fixed(c.id).map(str::to_string).or_else(|| effective(store, c.id).map(|k| k.text()));
            json!({
                "command": c.id,
                "label": c.label,
                "key": key.unwrap_or_default(),
                "default": default(c.id).or_else(|| fixed(c.id)).unwrap_or_default(),
                "fixed": fixed(c.id).is_some(),
                "why": why_fixed(c.id).unwrap_or_default(),
                "changed": store.shortcuts.contains_key(c.id),
            })
        })
        .collect()
}

/// The other command that has `chord` now, if any.
pub fn conflict(store: &Store, id: &str, chord: &Chord) -> Option<&'static str> {
    REGISTRY.iter().map(|c| c.id).filter(|other| *other != id).find(|other| {
        let key = fixed(other).and_then(Chord::parse).or_else(|| effective(store, other));
        key.as_ref() == Some(chord)
    })
}

pub(crate) fn list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({ "shortcuts": rows(&s.store) }))
}

pub(crate) fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let id = required_str(p, "command")?;
    let Some(spec) = REGISTRY.iter().find(|c| c.id == id) else {
        return Err(Error::not_found("command", id));
    };
    if fixed(id).is_some() {
        return Err(Error::invalid("command", why_fixed(id).unwrap_or("this key cannot be changed")));
    }
    if default(id).is_none() && !bindable(spec.params) {
        return Err(Error::invalid("command", "this command needs parameters, so a key cannot run it"));
    }
    let text = str_param(p, "key")?.unwrap_or("").trim().to_string();
    // An empty key takes the key away.
    let stored = if text.is_empty() {
        String::new()
    } else {
        let Some(chord) = Chord::parse(&text) else {
            return Err(Error::invalid("key", "not a key: write modifiers and a key, such as Ctrl+Shift+N"));
        };
        let reserved = chord.key.len() == 1 && !chord.ctrl && !chord.alt;
        if reserved {
            return Err(Error::invalid("key", "a letter or digit alone is typing, not a shortcut: add Ctrl or Alt"));
        }
        if let Some(other) = conflict(&s.store, id, &chord) {
            if fixed(other).is_some() {
                return Err(Error::invalid("key", format!("{} belongs to {other}, which cannot give it up", chord.text())));
            }
            if !bool_param(p, "replace")?.unwrap_or(false) {
                return Err(Error::invalid("key", format!("{} is already the key of {other}", chord.text())));
            }
            s.store.shortcuts.insert(other.to_string(), String::new());
        }
        chord.text()
    };
    if stored.as_str() == default(id).unwrap_or_default() && !stored.is_empty() {
        s.store.shortcuts.remove(id);
    } else {
        if s.store.shortcuts.len() >= MAX_SHORTCUTS && !s.store.shortcuts.contains_key(id) {
            return Err(Error::invalid("key", "too many changed keys"));
        }
        s.store.shortcuts.insert(id.to_string(), stored);
    }
    Ok(json!({ "command": id, "key": effective(&s.store, id).map(|k| k.text()).unwrap_or_default() }))
}

pub(crate) fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    match str_param(p, "command")? {
        Some(id) => {
            s.store.shortcuts.remove(id);
        }
        None => s.store.shortcuts.clear(),
    }
    Ok(json!({ "changed": s.store.shortcuts.len() }))
}

pub(crate) fn export_settings(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({ "settings": s.store.export_preferences() }))
}

pub(crate) fn import_settings(s: &mut Session, p: &Value) -> Result<Value> {
    let text = required_str(p, "text")?;
    let applied = s.store.import_preferences(text).map_err(|e| Error::invalid("text", e.to_string()))?;
    Ok(json!({ "applied": applied }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_spellings_of_a_key_are_one_key() {
        let a = Chord::parse("shift+ctrl+n").unwrap();
        assert_eq!(a, Chord::parse("Ctrl+Shift+N").unwrap());
        assert_eq!(a.text(), "Ctrl+Shift+N");
        assert_eq!(Chord::parse("Alt+left"), Chord::parse("Alt+ArrowLeft"));
        assert!(Chord::parse("ControlLeft").is_none() && Chord::parse("Ctrl+ShiftRight").is_none(), "a modifier alone is not a key");
        assert!(Chord::parse("Ctrl+").is_none() && Chord::parse("Hyper+N").is_none() && Chord::parse("").is_none());
    }

    #[test]
    fn every_default_key_is_a_key_and_no_two_commands_share_one() {
        let mut seen = std::collections::HashSet::new();
        for (id, key) in DEFAULTS {
            let chord = Chord::parse(key).unwrap_or_else(|| panic!("{id}: {key}"));
            assert!(seen.insert(chord), "{id} shares its key");
            assert!(crate::commands::find(id).is_some(), "{id} is not a command");
        }
    }

    fn session() -> Session {
        let today = ibercorreo_core::Date::new(2026, 12, 22).unwrap();
        Session::new(Store::new(), today)
    }

    #[test]
    fn a_key_moves_resets_and_refuses_to_clash() {
        let mut s = session();
        let key = |s: &Session, id: &str| effective(&s.store, id).map(|k| k.text());
        s.run("shortcut.set", &json!({"command": "message.compose", "key": "ctrl+shift+m"})).unwrap();
        assert_eq!(key(&s, "message.compose").as_deref(), Some("Ctrl+Shift+M"));
        assert_eq!(key(&s, "message.reply").as_deref(), Some("Ctrl+R"), "other keys stay");

        // Ctrl+R is Reply's: refused, and nothing moves, unless the person says to take it over.
        let clash = json!({"command": "message.compose", "key": "Ctrl+R"});
        assert!(s.run("shortcut.set", &clash).is_err());
        assert_eq!(key(&s, "message.compose").as_deref(), Some("Ctrl+Shift+M"));
        s.run("shortcut.set", &json!({"command": "message.compose", "key": "Ctrl+R", "replace": true})).unwrap();
        assert_eq!(key(&s, "message.reply"), None, "the one that lost its key has none");

        // A bare letter is typing; a command that needs parameters cannot run from a key.
        assert!(s.run("shortcut.set", &json!({"command": "message.compose", "key": "N"})).is_err());
        assert!(s.run("shortcut.set", &json!({"command": "shortcut.set", "key": "Ctrl+9"})).is_err());

        s.run("shortcut.reset", &json!({})).unwrap();
        assert_eq!(key(&s, "message.compose").as_deref(), Some("Ctrl+N"));
        assert_eq!(key(&s, "message.reply").as_deref(), Some("Ctrl+R"));
    }

    /// Only what cannot run from a key alone is shown as fixed; every other command with a key can be changed.
    #[test]
    fn only_commands_that_need_a_choice_are_fixed() {
        let mut s = session();
        let list = s.run("shortcut.list", &json!({})).unwrap();
        for row in list["shortcuts"].as_array().unwrap() {
            let fixed = row["fixed"].as_bool().unwrap();
            let id = row["command"].as_str().unwrap();
            assert_eq!(fixed, NEEDS_A_CHOICE.iter().any(|(c, _)| *c == id), "{id}");
        }
        s.run("shortcut.set", &json!({"command": "message.flag", "key": "Ctrl+Alt+F"})).unwrap();
        assert!(s.run("shortcut.set", &json!({"command": "message.move", "key": "Ctrl+Alt+M"})).is_err());
    }
}
