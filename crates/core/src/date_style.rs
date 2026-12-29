//! How a person writes and reads dates (Tinta): `29.12.2026 16:00` or `29/12/2026 16:00`, by the
//! language and region. The program's own form stays `YYYY-MM-DDTHH:MM`; this only changes what
//! is shown and typed. Typing the ISO form is always accepted too.

use crate::date::{Date, DateTime};

/// The order of the day, month and year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
}

/// A way of writing dates: the order and the separator between the parts. Times are always
/// `HH:MM`, 24 hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateStyle {
    pub order: Order,
    pub sep: char,
}

impl Default for DateStyle {
    fn default() -> DateStyle {
        DateStyle::ISO
    }
}

impl DateStyle {
    /// `2026-12-29`.
    pub const ISO: DateStyle = DateStyle { order: Order::YearMonthDay, sep: '-' };

    /// The style for a language code (`uk`, `es`, `pt-br`) and, where the language is spoken in
    /// places that differ (English), a region (`US`, `GB`).
    pub fn for_locale(language: &str, region: Option<&str>) -> DateStyle {
        let lang = language.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        let dmy = |sep| DateStyle { order: Order::DayMonthYear, sep };
        match lang.as_str() {
            "uk" | "de" | "pl" | "ro" | "cs" => dmy('.'),
            "lt" => DateStyle::ISO,
            "en" => match region.map(str::to_ascii_uppercase).as_deref() {
                Some("US" | "PH") => DateStyle { order: Order::MonthDayYear, sep: '/' },
                _ => dmy('/'),
            },
            _ => dmy('/'),
        }
    }

    /// `29.12.2026`.
    pub fn date(self, d: Date) -> String {
        let (y, m, day) = (format!("{:04}", d.year()), format!("{:02}", d.month()), format!("{:02}", d.day()));
        let s = self.sep;
        match self.order {
            Order::DayMonthYear => format!("{day}{s}{m}{s}{y}"),
            Order::MonthDayYear => format!("{m}{s}{day}{s}{y}"),
            Order::YearMonthDay => format!("{y}{s}{m}{s}{day}"),
        }
    }

    /// `29.12.2026 16:00`.
    pub fn date_time(self, t: DateTime) -> String {
        format!("{} {:02}:{:02}", self.date(t.date), t.hour(), t.minute())
    }

    /// The program's form of what `text` says, as typed in this style or in ISO: `2026-12-29`
    /// for a date alone, `2026-12-29T16:00` with a time. `None` when it is neither.
    pub fn parse_to_iso(self, text: &str) -> Option<String> {
        let (date, time) = self.parse(text)?;
        Some(match time {
            Some((h, m)) => format!("{date}T{h:02}:{m:02}"),
            None => date.to_string(),
        })
    }

    /// The date and the time (if one was written) in `text`.
    pub fn parse(self, text: &str) -> Option<(Date, Option<(u8, u8)>)> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        // The ISO form, always.
        if let Ok((dt, _)) = DateTime::parse(text) {
            return Some((dt.date, Some((dt.hour(), dt.minute()))));
        }
        if text.len() == 10
            && text.as_bytes().get(4) == Some(&b'-')
            && let Ok(d) = Date::parse(text)
        {
            return Some((d, None));
        }
        let (date_part, time_part) = match text.split_once([' ', 'T']) {
            Some((d, t)) => (d.trim(), Some(t.trim())),
            None => (text, None),
        };
        let nums: Vec<&str> = date_part.split(['.', '/', '-']).collect();
        let [a, b, c] = nums.as_slice() else { return None };
        let num =
            |s: &str| -> Option<u32> { (!s.is_empty() && s.len() <= 4 && s.bytes().all(|x| x.is_ascii_digit())).then(|| s.parse().ok()).flatten() };
        let (a, b, c) = (num(a)?, num(b)?, num(c)?);
        let (day, month, year) = match self.order {
            Order::DayMonthYear => (a, b, c),
            Order::MonthDayYear => (b, a, c),
            Order::YearMonthDay => (c, b, a),
        };
        let year = if year < 100 { year + 2000 } else { year };
        let date = Date::new(i32::try_from(year).ok()?, u8::try_from(month).ok()?, u8::try_from(day).ok()?).ok()?;
        let time = match time_part.filter(|t| !t.is_empty()) {
            None => None,
            Some(t) => {
                let (h, m) = t.split_once(':')?;
                let (h, m) = (h.trim().parse::<u8>().ok()?, m.trim().parse::<u8>().ok()?);
                (h < 24 && m < 60).then_some((h, m))?.into()
            }
        };
        Some((date, time))
    }

    /// The letters of the pattern for a hint, with the words given: `dd.mm.yyyy`.
    pub fn pattern(self, day: &str, month: &str, year: &str) -> String {
        let s = self.sep;
        match self.order {
            Order::DayMonthYear => format!("{day}{s}{month}{s}{year}"),
            Order::MonthDayYear => format!("{month}{s}{day}{s}{year}"),
            Order::YearMonthDay => format!("{year}{s}{month}{s}{day}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn a_date_is_written_and_read_back_in_each_style() {
        let t = DateTime::new(d(2026, 12, 29), 16, 5, 0).unwrap();
        for (lang, region) in [("uk", None), ("es", None), ("en", Some("US")), ("en", Some("GB")), ("lt", None), ("de", None)] {
            let style = DateStyle::for_locale(lang, region);
            let written = style.date_time(t);
            assert_eq!(style.parse(&written), Some((t.date, Some((16, 5)))), "{lang}: {written}");
            assert_eq!(style.parse(&style.date(t.date)), Some((t.date, None)));
        }
        assert_eq!(DateStyle::for_locale("uk", None).date_time(t), "29.12.2026 16:05");
        assert_eq!(DateStyle::for_locale("es", None).date_time(t), "29/12/2026 16:05");
    }

    #[test]
    fn what_is_typed_is_read_loosely_and_iso_always_works() {
        let uk = DateStyle::for_locale("uk", None);
        assert_eq!(uk.parse_to_iso("29/12/2026 16:00").as_deref(), Some("2026-12-29T16:00"), "another separator");
        assert_eq!(uk.parse_to_iso("9.1.26 9:30").as_deref(), Some("2026-01-09T09:30"), "no zeros, two-digit year");
        assert_eq!(uk.parse_to_iso("2026-12-29T16:00").as_deref(), Some("2026-12-29T16:00"), "the old form");
        assert_eq!(uk.parse_to_iso("2026-12-29").as_deref(), Some("2026-12-29"));
        assert_eq!(uk.parse_to_iso("29.12.2026").as_deref(), Some("2026-12-29"), "a date alone");
        let us = DateStyle::for_locale("en", Some("US"));
        assert_eq!(us.parse_to_iso("12/29/2026 4:00").as_deref(), Some("2026-12-29T04:00"));
        for bad in ["", "tomorrow", "31.02.2026", "29.12.2026 25:00", "29.12.2026 16:61", "29.12", "1.2.3.4"] {
            assert_eq!(uk.parse_to_iso(bad), None, "{bad:?}");
        }
    }
}
