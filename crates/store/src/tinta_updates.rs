//! Tinta Office: whether the app looks for a new version when it starts, and when a found one was
//! last offered, so the offer comes at most once a day. The engine changes the choice
//! (`file.updateCheck`); the desktop app makes the check.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Seconds between two offers that nobody asked for.
const PAUSE: i64 = 24 * 60 * 60;

/// The saved choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrefs {
    pub at_start: bool,
    /// Unix seconds of the last offer, 0 before the first.
    pub last_offer: i64,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self { at_start: true, last_offer: 0 }
    }
}

impl UpdatePrefs {
    pub fn is_default(&self) -> bool {
        *self == UpdatePrefs::default()
    }

    /// Whether a start at `now` (Unix seconds) looks for a new version. A last offer in the future
    /// (the clock was set back) doesn't stop it.
    pub fn due(&self, now: i64) -> bool {
        self.at_start && !(0..PAUSE).contains(&now.saturating_sub(self.last_offer))
    }
}

/// A damaged saved value reads as the default and never stops the other preferences from loading.
pub fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<UpdatePrefs, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_start_looks_once_a_day_until_it_is_turned_off() {
        let now = 1_800_000_000;
        let mut p = UpdatePrefs::default();
        assert!(p.due(now), "on by default");
        p.last_offer = now;
        assert!(!p.due(now + 60));
        assert!(p.due(now + PAUSE));
        assert!(p.due(now - 60), "the clock was set back");
        p.at_start = false;
        assert!(!p.due(now + PAUSE));
    }

    #[test]
    fn a_damaged_choice_reads_as_the_default() {
        #[derive(Deserialize)]
        struct W {
            #[serde(deserialize_with = "lenient")]
            u: UpdatePrefs,
        }
        let w: W = serde_json::from_value(json!({"u": {"at_start": "maybe"}})).unwrap();
        assert_eq!(w.u, UpdatePrefs::default());
    }
}
