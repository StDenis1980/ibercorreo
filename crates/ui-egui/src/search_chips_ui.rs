//! Filter buttons under a search (Tinta): Unread, Flagged, Has attachment. Each one adds or takes
//! out a word of the search syntax (`is:unread`, `is:flagged`, `has:attachment`), so the box
//! always shows what is filtered and the same words can be typed by hand or saved.

/// The buttons: label (English, the translation key) and the search word each one stands for.
pub(crate) const CHIPS: [(&str, &str); 3] = [("Unread", "is:unread"), ("Flagged", "is:flagged"), ("Has attachment", "has:attachment")];

/// Whether `query` holds `word` as a word of its own.
pub(crate) fn has_word(query: &str, word: &str) -> bool {
    query.split_whitespace().any(|w| w.eq_ignore_ascii_case(word))
}

/// `query` with `word` added at its end, or taken out where it is.
pub(crate) fn toggled(query: &str, word: &str) -> String {
    if has_word(query, word) {
        query.split_whitespace().filter(|w| !w.eq_ignore_ascii_case(word)).collect::<Vec<_>>().join(" ")
    } else if query.trim().is_empty() {
        word.to_string()
    } else {
        format!("{} {word}", query.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_adds_its_word_and_a_second_press_takes_it_out() {
        let on = toggled("factura", "is:unread");
        assert!(has_word(&on, "is:unread"));
        assert!(on.contains("factura"), "the person's words stay: {on}");
        let off = toggled(&on, "is:unread");
        assert!(!has_word(&off, "is:unread"));
        assert_eq!(off, "factura", "nothing else changed");
    }

    #[test]
    fn a_word_typed_by_hand_counts_and_comes_out_again() {
        assert!(has_word("a IS:Flagged b", "is:flagged"));
        assert!(!has_word("not-is:flagged", "is:flagged"));
        assert!(!has_word(&toggled("a is:flagged b", "is:flagged"), "is:flagged"));
    }
}
