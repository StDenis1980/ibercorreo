//! Remind me about a message (Tinta): a bell on the toolbar sets a time, the message shows a bell in
//! the list, and when the time comes a small window in the corner lists it with Open, Snooze and
//! Dismiss. The time is kept with the message (`message.remind`, `message.remindDue`).

use egui::{Id, RichText, Ui};
use serde_json::{Value, json};

use ibercorreo_core::MessageId;

use crate::chrome;
use crate::i18n::{self, tf, tl};
use crate::send_later_ui;
use crate::{App, SNOOZES};

pub(crate) const IN_AN_HOUR: &str = "In 1 hour";
pub(crate) const TOMORROW: &str = "Tomorrow morning";
pub(crate) const IN_A_WEEK: &str = "In a week";
pub(crate) const PICK: &str = "Choose a date…";
pub(crate) const CLEAR: &str = "Clear reminder";
pub(crate) const REMINDER_ABOUT: &str = "Reminder about this message: {time}";
pub(crate) const OPEN: &str = "Open";

/// How long the due list is kept before it is read again.
const CHECK_SECS: f64 = 15.0;

impl App {
    /// The menu under the bell: when to be reminded, or to clear the reminder.
    pub(crate) fn remind_menu(&mut self, ui: &mut Ui, id: MessageId) {
        let set = self.session.store.message(id).is_ok_and(|m| m.remind_at.is_some());
        let ctx = ui.ctx().clone();
        if ui.button(tl(IN_AN_HOUR)).clicked() {
            self.run("message.remind", json!({ "id": id.0, "minutes": 60 }));
            ui.close();
        }
        if ui.button(tl(TOMORROW)).clicked() {
            let at = send_later_ui::tomorrow_morning(self);
            self.run("message.remind", json!({ "id": id.0, "at": at }));
            ui.close();
        }
        if ui.button(tl(IN_A_WEEK)).clicked() {
            self.run("message.remind", json!({ "id": id.0, "minutes": 7 * 24 * 60 }));
            ui.close();
        }
        if ui.button(tl(PICK)).clicked() {
            send_later_ui::ask_remind(&ctx, id.0, send_later_ui::tomorrow_morning(self));
            ui.close();
        }
        if set && ui.button(tl(CLEAR)).clicked() {
            self.run("message.remind", json!({ "id": id.0 }));
            ui.close();
        }
    }

    /// What the reading pane says about a reminder on the open message, with the way to clear it.
    pub(crate) fn remind_strip(&mut self, ui: &mut Ui, id: MessageId) {
        let t = self.tokens;
        let Some(at) = self.session.store.message(id).ok().and_then(|m| m.remind_at) else { return };
        let time = i18n::date_style().date_time(self.session.zone().from_utc(at));
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tf(REMINDER_ABOUT, &[("time", &time)])).color(t.accent));
            clear = chrome::button(ui, &t, chrome::Kind::Quiet, None, CLEAR, true).clicked();
        });
        if clear {
            self.run("message.remind", json!({ "id": id.0 }));
        }
    }

    /// The corner window with the messages whose time has come.
    pub(crate) fn message_reminders_window(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        let key = Id::new("tinta-message-reminders");
        let (checked, mut due): (f64, Vec<Value>) = ctx.data(|d| d.get_temp(key)).unwrap_or((f64::NEG_INFINITY, Vec::new()));
        if now - checked >= CHECK_SECS || now < checked {
            due = self.session.run("message.remindDue", &Value::Null).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            ctx.data_mut(|d| d.insert_temp(key, (now, due.clone())));
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(CHECK_SECS));
        if due.is_empty() {
            return;
        }
        let t = self.tokens;
        let mut action: Option<(&'static str, Value)> = None;
        let mut open: Option<u64> = None;
        // Beside the appointments' window when that one is open too, not over it.
        let offset = if self.due.is_empty() { [-16.0, -40.0] } else { [-430.0, -40.0] };
        chrome::corner_window(&ctx, "message-reminders", tl("Message reminders"), offset, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tl("Message reminders")).size(15.0).strong().color(t.text));
            ui.add_space(4.0);
            for m in &due {
                let id = m["id"].as_u64().unwrap_or(0);
                ui.label(RichText::new(m["subject"].as_str().filter(|s| !s.is_empty()).unwrap_or("(no subject)")).strong().color(t.text));
                ui.label(RichText::new(m["from"].as_str().unwrap_or("")).small().color(t.text_weak));
                ui.horizontal(|ui| {
                    if chrome::button(ui, &t, chrome::Kind::Primary, None, OPEN, true).clicked() {
                        open = Some(id);
                    }
                    ui.menu_button(tl("Snooze…"), |ui| {
                        for (minutes, label) in SNOOZES {
                            if ui.button(tl(label)).clicked() {
                                action = Some(("message.remind", json!({ "id": id, "minutes": minutes })));
                                ui.close();
                            }
                        }
                    });
                    if chrome::button(ui, &t, chrome::Kind::Secondary, None, "Dismiss", true).clicked() {
                        action = Some(("message.remind", json!({ "id": id })));
                    }
                });
                ui.add_space(6.0);
            }
        });
        if let Some(id) = open {
            // Opening it ends the reminder: the person has seen the message.
            self.run("message.remind", json!({ "id": id }));
            self.run("message.select", json!({ "id": id }));
        } else if let Some((cmd, params)) = action {
            self.run(cmd, params);
        }
        ctx.data_mut(|d| d.remove::<(f64, Vec<Value>)>(key));
    }
}
