//! Dates and times a person types or picks (Tinta): a field that shows `29.12.2026 16:00` (by the
//! language, see [`crate::i18n::date_style`]), reads what is typed in that form or in ISO, and a
//! small calendar with a list of times to pick from. The program's form stays
//! `YYYY-MM-DDTHH:MM` (`YYYY-MM-DD` for a whole day): the value this edits.

use egui::{Align2, Color32, Id, Key, Order, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use ibercorreo_core::Date;

use crate::chrome;
use crate::i18n::{date_style, tl};
use crate::icons::Icon;
use crate::theme::Tokens;

/// The pattern to write, as a hint: `dd.mm.yyyy hh:mm`.
pub(crate) fn hint(with_time: bool) -> String {
    let p = date_style().pattern(tl("dd"), tl("mm"), tl("yyyy"));
    if with_time { format!("{p} {}", tl("hh:mm")) } else { p }
}

/// What a field keeps between frames.
#[derive(Clone, Default)]
struct Typed {
    /// What the person sees in the box.
    text: String,
    /// The value `text` was made from or read as.
    iso: String,
    /// The text is not a date.
    bad: bool,
    /// The month the small calendar shows.
    month: Option<Date>,
    /// The small calendar is open.
    open: bool,
    /// The list of times was open in the last frame.
    time_open: bool,
    /// The box has the keyboard focus.
    focused: bool,
}

/// The value as the box shows it: the style's form, with the time when there is one.
pub(crate) fn shown(iso: &str) -> String {
    match date_style().parse(iso) {
        Some((d, Some((h, m)))) => format!("{} {h:02}:{m:02}", date_style().date(d)),
        Some((d, None)) => date_style().date(d),
        None => iso.to_string(),
    }
}

/// Whether the person is typing in the field `id`.
pub(crate) fn is_editing(ctx: &egui::Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<Typed>(id)).is_some_and(|t| t.focused)
}

/// Whether the field `id` holds text that is not a date (a save should wait).
pub(crate) fn is_bad(ctx: &egui::Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<Typed>(id)).is_some_and(|t| t.bad)
}

/// A date (and time) field editing `iso`; `optional` lets it be empty; `all_day` offers a day without a time. Returns whether `iso`
/// changed.
pub(crate) fn field(ui: &mut Ui, t: &Tokens, id: Id, iso: &mut String, (today, week_start): (Date, u8), optional: bool, all_day: bool) -> bool {
    let mut st: Typed = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    // Something else changed the value (the end moved with the start): show it.
    if st.iso != *iso {
        st = Typed { text: shown(iso), iso: iso.clone(), bad: false, month: st.month, open: st.open, time_open: st.time_open, focused: st.focused };
    }
    let mut changed = false;
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 40.0).max(80.0);
            let edit = egui::TextEdit::singleline(&mut st.text).hint_text(hint(true)).desired_width(width);
            let r = crate::theme::field(ui, edit);
            if r.changed() {
                let typed = st.text.trim();
                if typed.is_empty() && optional {
                    st.bad = false;
                    *iso = String::new();
                } else if let Some(v) = date_style().parse_to_iso(typed) {
                    st.bad = false;
                    *iso = v;
                } else {
                    st.bad = true;
                }
                st.iso = iso.clone();
                changed = true;
            }
            st.focused = r.has_focus();
            if st.bad {
                ui.painter().rect_stroke(r.rect, 6.0, Stroke::new(1.5, t.flag), StrokeKind::Outside);
            }
            if !r.has_focus() && !st.bad {
                // Written the way the style writes it once the person leaves the box.
                st.text = shown(iso);
            }
            let button = chrome::icon_action(ui, t, Icon::Calendar, "Pick a date", false);
            let popup_id = id.with("pick");
            if button.clicked() {
                st.month = Some(date_style().parse(iso).map_or(today, |(d, _)| d).first_of_month());
                st.open = !st.open;
            }
            if st.open {
                let area = egui::Area::new(popup_id).order(Order::Foreground).fixed_pos(button.rect.right_bottom() + vec2(-250.0, 4.0));
                let inner = area.show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| picker(ui, t, &mut st, iso, (today, week_start), (optional, all_day), &mut changed))
                });
                let pressed_outside = ui.input(|i| i.pointer.any_pressed()) && !inner.response.contains_pointer() && !button.contains_pointer();
                if pressed_outside || ui.input(|i| i.key_pressed(Key::Escape)) {
                    st.open = false;
                }
            }
        });
        if st.bad {
            ui.label(RichText::new(format!("{} {}", tl("Write it like"), hint(true))).small().color(t.flag));
        }
    });
    if changed {
        st.iso = iso.clone();
    }
    ui.data_mut(|d| d.insert_temp(id, st));
    changed
}

/// The small calendar and the time list.
fn picker(
    ui: &mut Ui,
    t: &Tokens,
    st: &mut Typed,
    iso: &mut String,
    (today, week_start): (Date, u8),
    (optional, all_day_ok): (bool, bool),
    changed: &mut bool,
) {
    let current = date_style().parse(iso);
    let month = st.month.unwrap_or(today).first_of_month();
    ui.set_width(260.0);
    ui.horizontal(|ui| {
        if ui.button("‹").clicked() {
            st.month = month.add_months(-1).ok();
        }
        ui.label(RichText::new(format!("{} {}", crate::month_name(month), month.year())).strong().color(t.text));
        if ui.button("›").clicked() {
            st.month = month.add_months(1).ok();
        }
    });
    let offset = i64::from(month.weekday().index()) - i64::from(week_start);
    let lead = offset.rem_euclid(7);
    egui::Grid::new("date-grid").spacing(vec2(2.0, 2.0)).show(ui, |ui| {
        for i in 0..7usize {
            let wd = crate::WEEKDAYS.get((i + usize::from(week_start)) % 7).copied().map_or("", tl);
            ui.label(RichText::new(wd.chars().take(2).collect::<String>()).small().color(t.text_weak));
        }
        ui.end_row();
        for cell in 0..42i64 {
            let Ok(day) = month.add_days(cell - lead) else {
                ui.label("");
                continue;
            };
            let in_month = day.month() == month.month();
            let picked = current.is_some_and(|(d, _)| d == day);
            let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::click());
            let p = ui.painter();
            if picked {
                p.rect_filled(rect, 5.0, t.accent);
            } else if resp.hovered() {
                p.rect_filled(rect, 5.0, t.accent_soft);
            }
            if day == today && !picked {
                p.rect_stroke(rect.shrink(1.0), 5.0, Stroke::new(1.2, t.accent), StrokeKind::Inside);
            }
            let ink = if picked {
                Color32::WHITE
            } else if in_month {
                t.text
            } else {
                t.text_weak
            };
            p.text(rect.center(), Align2::CENTER_CENTER, day.day().to_string(), egui::FontId::proportional(13.0), ink);
            if resp.clicked() {
                // Keep the time; a day alone stays a day.
                *iso = match current {
                    Some((_, Some((h, m)))) => format!("{day}T{h:02}:{m:02}"),
                    Some((_, None)) => day.to_string(),
                    None => format!("{day}T09:00"),
                };
                *changed = true;
            }
            if cell % 7 == 6 {
                ui.end_row();
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let time = current.and_then(|(_, t)| t);
        let all_day = current.is_some() && time.is_none();
        let label = time.map_or_else(|| tl("Time").to_string(), |(h, m)| format!("{h:02}:{m:02}"));
        ui.add_enabled_ui(current.is_some() && !all_day, |ui| {
            let first_frame = !st.time_open;
            let list = egui::ComboBox::from_id_salt("time-pick").selected_text(label).width(90.0).show_ui(ui, |ui| {
                let mut area = egui::ScrollArea::vertical().max_height(240.0);
                if first_frame {
                    // Open on the chosen time, not on midnight.
                    let at = time.map_or(36, |(h, m)| usize::from(h) * 4 + usize::from(m) / 15);
                    let row = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Button)) + ui.spacing().item_spacing.y;
                    area = area.vertical_scroll_offset((at.saturating_sub(2) as f32) * row);
                }
                area.show(ui, |ui| {
                    for slot in 0..96u32 {
                        let (h, m) = (slot / 4, slot % 4 * 15);
                        let on = time == Some((h as u8, m as u8));
                        if ui.selectable_label(on, format!("{h:02}:{m:02}")).clicked()
                            && let Some((d, _)) = current
                        {
                            *iso = format!("{d}T{h:02}:{m:02}");
                            *changed = true;
                        }
                    }
                });
            });
            st.time_open = list.inner.is_some();
        });
        if let Some((d, _)) = current.filter(|_| all_day_ok) {
            let mut whole = all_day;
            if ui.checkbox(&mut whole, tl("All day")).changed() {
                *iso = if whole { d.to_string() } else { format!("{d}T09:00") };
                *changed = true;
            }
        }
        if optional && !iso.is_empty() && ui.button(tl("Clear")).clicked() {
            iso.clear();
            *changed = true;
        }
    });
    if *changed {
        st.bad = false;
    }
}

/// The end of an appointment after its start moved from `before` to `after` (both in the
/// program's form): the same distance from the start as before. A whole-day start gives a
/// whole-day end, a timed one a timed end; an end that is empty or not a date stays as it is.
pub(crate) fn moved_end(before: &str, after: &str, end: &str) -> String {
    let style = ibercorreo_core::DateStyle::ISO;
    let (Some((b, bt)), Some((a, at)), Some((e, et))) = (style.parse(before), style.parse(after), style.parse(end)) else {
        return end.to_string();
    };
    match (at, et) {
        // To a whole day: the end is a day too, as far from the start as it was.
        (None, _) => {
            // A whole-day end is the day after the last one, so one day at least.
            let gap = e.day_number().saturating_sub(b.day_number()).max(1);
            Date::from_day_number(a.day_number().saturating_add(gap)).map_or_else(|_| end.to_string(), |d| d.to_string())
        }
        (Some((ah, am)), Some((eh, em))) => {
            let minutes = |d: Date, (h, m): (u8, u8)| d.day_number() * 1440 + i64::from(h) * 60 + i64::from(m);
            let start_before = minutes(b, bt.unwrap_or((0, 0)));
            let gap = minutes(e, (eh, em)) - start_before;
            let new_end = minutes(a, (ah, am)) + gap;
            let (day, rest) = (new_end.div_euclid(1440), new_end.rem_euclid(1440));
            Date::from_day_number(day).map_or_else(|_| end.to_string(), |d| format!("{d}T{:02}:{:02}", rest / 60, rest % 60))
        }
        // A timed start with a whole-day end: leave it for the person.
        (Some(_), None) => end.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::moved_end;

    #[test]
    fn the_end_keeps_its_distance_from_the_start() {
        assert_eq!(moved_end("2026-12-29T16:00", "2026-12-30T10:00", "2026-12-29T17:30"), "2026-12-30T11:30");
        assert_eq!(moved_end("2026-12-29T23:00", "2026-12-29T23:30", "2026-12-30T00:30"), "2026-12-30T01:00", "across midnight");
        assert_eq!(moved_end("2026-12-29T16:00", "2026-12-30", "2026-12-29T17:00"), "2026-12-31", "a whole day start gives a day end");
        assert_eq!(moved_end("2026-12-29T16:00", "2026-12-30T10:00", ""), "", "no end stays none");
        assert_eq!(moved_end("2026-12-29T16:00", "2026-12-30T10:00", "soon"), "soon");
    }
}
