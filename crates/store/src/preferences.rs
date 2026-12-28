//! Tinta: the person's own choices as one file, to keep and restore after a reinstall or on another
//! computer (File › Export settings / Import settings).
//!
//! The file is JSON in the suite's settings-bundle shape (`format` `craft-settings`, as
//! `craft_settings::bundle` writes it for the other four apps), so one reader understands them all.
//!
//! What goes in is a list written out here, not "everything but a few keys": a field added to the
//! store later stays out until someone adds it to [`Preferences`]. Accounts, passwords, sign-in
//! tokens, mail, calendars and contacts never go in; the passwords and tokens are not in the store
//! at all but in the credential store, and the accounts are set up again on the new computer. The
//! error-report consent is not carried either: the person is asked again.

use std::collections::BTreeMap;

use ibercorreo_core::Category;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{MAX_FORGOTTEN, MAX_PICTURE_SENDERS, MAX_SAVED_SEARCHES, MAX_SEARCH_TEXT, MAX_SYNC_MINUTES, MAX_WHOLE_KB};
use crate::{Store, THEMES, ZOOM_RANGE};

/// The bundle's `format`.
pub const FORMAT: &str = "craft-settings";
/// The application the bundle is for.
pub const APP: &str = "ibercorreo";
/// The bundle version written and read.
pub const VERSION: u64 = 1;
/// Version of the `settings` section; bump it when a field changes meaning.
pub const SCHEMA_VERSION: u32 = 1;
/// Largest file [`Store::import_preferences`] reads, in bytes.
pub const MAX_BYTES: usize = 1 << 20;
/// Most shortcut changes kept.
pub const MAX_SHORTCUTS: usize = 500;
/// Longest command id or key text in a shortcut change.
pub const MAX_SHORTCUT_LEN: usize = 64;

/// The choices that travel. Every field is optional on reading: a file from an older version, or one
/// edited by hand, changes only what it names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_hours: Option<(u16, u16)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_days: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week_start: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_folder_pane: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_my_day: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_months: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole_max_kb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_reminder: Option<Vec<i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversations: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_birthdays: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forgotten_addresses: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_searches: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pictures_from: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<Vec<Category>>,
    /// Keys the person changed: command id to key text (`Ctrl+Shift+N`); an empty text is "no key".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcuts: Option<BTreeMap<String, String>>,
}

/// Why a file was refused; nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreferencesError {
    /// Not a settings file.
    BadFile,
    /// For another application.
    WrongApp,
    /// Written by a newer version.
    Newer,
    /// Over [`MAX_BYTES`].
    TooLarge,
}

impl std::fmt::Display for PreferencesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadFile => "not a settings file",
            Self::WrongApp => "settings of another application",
            Self::Newer => "settings from a newer version",
            Self::TooLarge => "settings file too large",
        })
    }
}

impl std::error::Error for PreferencesError {}

impl Store {
    /// The person's choices as a settings file.
    pub fn export_preferences(&self) -> String {
        let prefs = Preferences {
            time_zone: self.time_zone.clone(),
            second_zone: self.second_zone.clone(),
            language: self.language.clone(),
            sync_minutes: self.sync_minutes,
            work_hours: self.work_hours,
            work_days: self.work_days,
            week_start: self.week_start,
            theme: self.theme.clone(),
            appearance: self.appearance.clone(),
            hide_folder_pane: Some(self.hide_folder_pane),
            hide_my_day: Some(self.hide_my_day),
            full_months: self.full_months,
            whole_max_kb: self.whole_max_kb,
            default_reminder: self.default_reminder.clone(),
            conversations: Some(self.conversations),
            zoom: self.zoom,
            hide_birthdays: Some(self.hide_birthdays),
            forgotten_addresses: Some(self.forgotten_addresses.clone()),
            saved_searches: Some(self.saved_searches.clone()),
            pictures_from: Some(self.pictures_from.clone()),
            categories: Some(self.categories.clone()),
            shortcuts: Some(self.shortcuts.clone()),
        };
        let bundle = json!({
            "format": FORMAT,
            "version": VERSION,
            "app": APP,
            "schemaVersion": SCHEMA_VERSION,
            "settings": prefs,
        });
        serde_json::to_string_pretty(&bundle).unwrap_or_default()
    }

    /// Applies a settings file. What it names replaces what is here, what it leaves out stays; a value that makes
    /// no sense (a theme that does not exist, a zoom out of range) is left as it is. Returns how many values were
    /// applied.
    pub fn import_preferences(&mut self, text: &str) -> Result<usize, PreferencesError> {
        if text.len() > MAX_BYTES {
            return Err(PreferencesError::TooLarge);
        }
        let root: Value = serde_json::from_str(text).map_err(|_| PreferencesError::BadFile)?;
        if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PreferencesError::BadFile);
        }
        match root.get("version").and_then(Value::as_u64) {
            Some(v) if v == VERSION => {}
            Some(v) if v > VERSION => return Err(PreferencesError::Newer),
            _ => return Err(PreferencesError::BadFile),
        }
        if root.get("app").and_then(Value::as_str) != Some(APP) {
            return Err(PreferencesError::WrongApp);
        }
        if root.get("schemaVersion").and_then(Value::as_u64).is_some_and(|v| v > u64::from(SCHEMA_VERSION)) {
            return Err(PreferencesError::Newer);
        }
        let Some(Value::Object(settings)) = root.get("settings") else {
            return Err(PreferencesError::BadFile);
        };
        // One field at a time: a value of the wrong type costs that field, not its neighbours.
        let field = |name: &str| settings.get(name).filter(|v| !v.is_null());
        let mut applied = 0;
        macro_rules! take {
            ($name:literal, $ty:ty, |$v:ident| $body:block) => {
                if let Some(Ok($v)) = field($name).map(|v| serde_json::from_value::<$ty>(v.clone())) {
                    if $body {
                        applied += 1;
                    }
                }
            };
        }
        take!("time_zone", String, |v| {
            self.time_zone = Some(v.chars().take(64).collect());
            true
        });
        take!("second_zone", String, |v| {
            self.second_zone = Some(v.chars().take(64).collect());
            true
        });
        take!("language", String, |v| {
            self.language = Some(v.chars().take(16).collect());
            true
        });
        take!("sync_minutes", u32, |v| {
            self.sync_minutes = Some(v.min(MAX_SYNC_MINUTES));
            true
        });
        take!("work_hours", (u16, u16), |v| {
            self.work_hours = Some(v);
            true
        });
        take!("work_days", u8, |v| {
            self.work_days = Some(v & 0b111_1111);
            true
        });
        take!("week_start", u8, |v| {
            let ok = v < 7;
            if ok {
                self.week_start = Some(v);
            }
            ok
        });
        take!("theme", String, |v| {
            let ok = THEMES.contains(&v.as_str());
            if ok {
                self.theme = Some(v);
            }
            ok
        });
        take!("appearance", String, |v| {
            let ok = matches!(v.as_str(), "light" | "dark");
            if ok {
                self.appearance = Some(v);
            }
            ok
        });
        take!("hide_folder_pane", bool, |v| {
            self.hide_folder_pane = v;
            true
        });
        take!("hide_my_day", bool, |v| {
            self.hide_my_day = v;
            true
        });
        take!("full_months", u32, |v| {
            self.full_months = Some(v);
            true
        });
        take!("whole_max_kb", u32, |v| {
            self.whole_max_kb = Some(v.min(MAX_WHOLE_KB));
            true
        });
        take!("default_reminder", Vec<i32>, |v| {
            self.default_reminder = Some(ibercorreo_core::calendar::clean_reminders(v.into_iter().map(i64::from).collect()));
            true
        });
        take!("conversations", bool, |v| {
            self.conversations = v;
            true
        });
        take!("zoom", u16, |v| {
            let ok = ZOOM_RANGE.contains(&v);
            if ok {
                self.zoom = Some(v);
            }
            ok
        });
        take!("hide_birthdays", bool, |v| {
            self.hide_birthdays = v;
            true
        });
        take!("saved_searches", Vec<String>, |v| {
            self.saved_searches = v.into_iter().map(|q| q.chars().take(MAX_SEARCH_TEXT).collect()).take(MAX_SAVED_SEARCHES).collect();
            true
        });
        take!("forgotten_addresses", Vec<String>, |v| {
            self.forgotten_addresses = v.into_iter().map(|a| a.to_lowercase()).take(MAX_FORGOTTEN).collect();
            true
        });
        take!("pictures_from", Vec<String>, |v| {
            self.pictures_from = v.into_iter().take(MAX_PICTURE_SENDERS).collect();
            true
        });
        take!("categories", Vec<Category>, |v| {
            let mut v = v;
            v.truncate(ibercorreo_core::mail::MAX_CATEGORIES);
            for c in &mut v {
                c.color = c.color.min(ibercorreo_core::mail::CATEGORY_COLORS.len() as u8 - 1);
            }
            self.categories = v;
            true
        });
        take!("shortcuts", BTreeMap<String, String>, |v| {
            self.shortcuts = v
                .into_iter()
                .filter(|(id, key)| id.len() <= MAX_SHORTCUT_LEN && key.len() <= MAX_SHORTCUT_LEN && !id.is_empty())
                .take(MAX_SHORTCUTS)
                .collect();
            true
        });
        Ok(applied)
    }
}

#[cfg(test)]
mod tests {
    use ibercorreo_core::mail::AccountKind;
    use ibercorreo_core::{Account, AccountId, Address};

    use super::*;

    fn account(email: &str, oauth: &str) -> Account {
        Account {
            id: AccountId(99),
            name: "Secret Name".into(),
            address: Address::parse(email).unwrap(),
            kind: AccountKind::Imap {
                imap_host: "imap.secret-host.example".into(),
                imap_port: 993,
                smtp_host: "smtp.secret-host.example".into(),
                smtp_port: 465,
                user: "secret-login".into(),
                imap_security: Default::default(),
                smtp_security: Default::default(),
                oauth: oauth.into(),
                graph: false,
                ews: String::new(),
            },
            caldav: "https://dav.secret-host.example/".into(),
            signature: "secret signature".into(),
            goa: "account_secret".into(),
            dav_goa: String::new(),
        }
    }

    fn chosen() -> Store {
        let mut s = Store::new();
        s.add_account(account("ana@secret-host.example", "google:ana@secret-host.example")).unwrap();
        s.language = Some("uk".into());
        s.theme = Some("sea".into());
        s.zoom = Some(130);
        s.conversations = true;
        s.categories = vec![Category { name: "Work".into(), color: 3 }];
        s.shortcuts.insert("message.compose".into(), "Ctrl+Shift+N".into());
        s
    }

    /// The point of the file: the choices come back, and nothing that identifies an account, signs
    /// in to one or belongs to the mail goes out with them.
    #[test]
    fn choices_travel_and_nothing_of_the_accounts_does() {
        let text = chosen().export_preferences();
        for secret in ["secret", "ana@", "google:", "oauth", "password", "token", "imap", "caldav", "signature"] {
            assert!(!text.to_lowercase().contains(secret), "{secret} is in the settings file:\n{text}");
        }
        let mut fresh = Store::new();
        assert!(fresh.import_preferences(&text).unwrap() > 0);
        assert_eq!((fresh.language.as_deref(), fresh.theme.as_deref(), fresh.zoom), (Some("uk"), Some("sea"), Some(130)));
        assert!(fresh.conversations);
        assert_eq!(fresh.categories, chosen().categories);
        assert_eq!(fresh.shortcuts.get("message.compose").map(String::as_str), Some("Ctrl+Shift+N"));
        assert!(fresh.accounts.is_empty(), "accounts are set up again on the new computer");
    }

    #[test]
    fn a_bad_value_or_file_changes_only_itself() {
        let mut s = Store::new();
        s.zoom = Some(100);
        let text =
            r#"{"format":"craft-settings","version":1,"app":"ibercorreo","settings":{"zoom":9999,"theme":"nope","language":"es","week_start":"x"}}"#;
        assert_eq!(s.import_preferences(text), Ok(1));
        assert_eq!((s.zoom, s.theme.clone(), s.language.as_deref(), s.week_start), (Some(100), None, Some("es"), None));

        let before = s.clone();
        for bad in ["nope", "[]", r#"{"format":"craft-keymap"}"#, r#"{"format":"craft-settings","version":1,"app":"texto","settings":{}}"#] {
            assert!(s.import_preferences(bad).is_err());
        }
        let newer = r#"{"format":"craft-settings","version":2,"app":"ibercorreo","settings":{}}"#;
        assert_eq!(s.import_preferences(newer), Err(PreferencesError::Newer));
        assert_eq!(s, before);
    }
}
