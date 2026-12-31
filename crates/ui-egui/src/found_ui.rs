//! The words a search found, marked in the message list (Tinta): a tint and an underline under
//! each occurrence in the sender, the subject and the preview of a row. The words come from the
//! query ([`ibercorreo_engine::found_words`]); folding (case, Latin accents) is the
//! search's own, so `jose` marks `José`.

use egui::{Color32, Galley, Painter, Pos2, Rect, Stroke, epaint::text::cursor::CCursor};

/// Mark `ranges` (characters) of the one-line `galley` drawn at `pos`; a range the line is cut
/// short of (it ends in "…") is left out.
pub(crate) fn paint(painter: &Painter, pos: Pos2, galley: &Galley, ranges: &[(usize, usize)], tint: Color32, line: Color32) {
    let shown = galley.rows.first().map_or(0, |r| r.glyphs.len().saturating_sub(usize::from(r.ends_with_newline)));
    for &(a, b) in ranges {
        // The last shown glyph may be the "…" that stands for the rest.
        if b >= shown && shown > 0 && galley.text().chars().count() > shown {
            continue;
        }
        let from = galley.pos_from_cursor(CCursor::new(a));
        let to = galley.pos_from_cursor(CCursor::new(b));
        let rect = Rect::from_min_max(pos + from.min.to_vec2(), pos + egui::vec2(to.min.x, from.max.y));
        painter.rect_filled(rect, 2.0, tint);
        painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.5, line));
    }
}

/// [`paint`] for text that may wrap over several lines (a paragraph of the reading pane): every
/// range is marked, on the line it is on.
pub(crate) fn paint_wrapped(painter: &Painter, pos: Pos2, galley: &Galley, ranges: &[(usize, usize)], tint: Color32, line: Color32) {
    for &(a, b) in ranges {
        let from = galley.pos_from_cursor(CCursor::new(a));
        let to = galley.pos_from_cursor(CCursor::new(b));
        // A word does not wrap, but one that ends a line may end past its right edge: stay on its line.
        if (from.min.y - to.min.y).abs() > 1.0 {
            continue;
        }
        let rect = Rect::from_min_max(pos + from.min.to_vec2(), pos + egui::vec2(to.min.x, from.max.y));
        painter.rect_filled(rect, 2.0, tint);
        painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.5, line));
    }
}
