//! Send later (Tinta): a letter waits in the Outbox for the time the person chose and goes out
//! only while the program is open. The person sees it in the Outbox with its time and can send it
//! now, change the time or take it back to Drafts. A time that passed while the program was closed
//! is never sent silently: the letter says so and waits for the person's choice
//! ([`ibercorreo_engine::commands::Schedule::Missed`]).

use egui::{Context, Id, Key, RichText, Ui};
use serde_json::json;

use ibercorreo_engine::commands::Schedule;

use crate::App;
use crate::chrome;
use crate::datetime_ui;
use crate::i18n::{self, tf, tl};

pub(crate) const TITLE: &str = "Send later";
pub(crate) const CHANGE_TITLE: &str = "Change send time";
pub(crate) const ASK: &str = "The letter waits in the Outbox and is sent at this time, while Tinta Correo is open.";
pub(crate) const PAST: &str = "Choose a time that has not passed.";
pub(crate) const CHANGE: &str = "Change time";
pub(crate) const SEND_NOW: &str = "Send now";
pub(crate) const TAKE_BACK: &str = "Back to Drafts";
pub(crate) const WAITING: &str = "Scheduled: it is sent on {time}, while Tinta Correo is open.";
pub(crate) const MISSED: &str =
    "Not sent: its time ({time}) passed while Tinta Correo was closed. Send it now, choose another time or take it back to Drafts.";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const REMIND_TITLE: &str = "Remind me";
pub(crate) const PROPOSE_TITLE: &str = "Propose new time";
pub(crate) const PROPOSE_ASK: &str = "The organizer is asked to move the meeting to this time. Your own calendar does not change.";
pub(crate) const REMIND_ASK: &str = "Tinta Correo reminds you about this message at this time, while it is open.";

#[derive(Clone, Default)]
struct Later {
    /// The draft, or the letter in the Outbox whose time changes.
    id: u64,
    /// The time as ISO, local.
    at: String,
    /// A letter in the Outbox (`message.reschedule`), not a draft (`message.send`).
    change: bool,
    /// A reminder about a message (`message.remind`), not a sending time.
    remind: bool,
    /// Another time for a meeting (`invite.propose`).
    propose: bool,
}

fn state_id() -> Id {
    Id::new("tinta-send-later")
}

/// Open the question for draft `id` (or, with `change`, for a letter already in the Outbox).
pub(crate) fn ask(ctx: &Context, id: u64, change: bool, suggested: String) {
    ctx.data_mut(|d| d.insert_temp(state_id(), Later { id, at: suggested, change, remind: false, propose: false }));
}

/// Open the question for a reminder about message `id`.
pub(crate) fn ask_remind(ctx: &Context, id: u64, suggested: String) {
    ctx.data_mut(|d| d.insert_temp(state_id(), Later { id, at: suggested, change: false, remind: true, propose: false }));
}

/// Open the question for a new time for the meeting message `id` announces.
pub(crate) fn ask_propose(ctx: &Context, id: u64, suggested: String) {
    ctx.data_mut(|d| d.insert_temp(state_id(), Later { id, at: suggested, change: false, remind: false, propose: true }));
}

/// Tomorrow at 08:00, local: where the question starts.
pub(crate) fn tomorrow_morning(app: &App) -> String {
    let day = app.session.today().add_days(1).unwrap_or(app.session.today());
    format!("{day}T08:00")
}

impl App {
    pub(crate) fn ask_send_later(&mut self, ctx: &Context, id: u64, change: bool) {
        let at = match self
            .session
            .store
            .message(ibercorreo_core::MessageId(id))
            .ok()
            .and_then(|m| m.send_at)
            .filter(|at| change && *at > self.session.now())
        {
            Some(utc) => {
                let t = self.session.zone().from_utc(utc);
                format!("{}T{:02}:{:02}", t.date, t.hour(), t.minute())
            }
            None => tomorrow_morning(self),
        };
        ask(ctx, id, change, at);
    }

    /// The question, while one is open.
    pub(crate) fn send_later_window(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(mut later) = ctx.data(|d| d.get_temp::<Later>(state_id())) else { return };
        let t = self.tokens;
        let now = self.session.local_now();
        let now_iso = format!("{}T{:02}:{:02}", now.date, now.hour(), now.minute());
        let field = Id::new("send-later-at");
        let (mut open, mut done, mut cancelled) = (true, false, false);
        let title = if later.propose {
            PROPOSE_TITLE
        } else if later.remind {
            REMIND_TITLE
        } else if later.change {
            CHANGE_TITLE
        } else {
            TITLE
        };
        chrome::dialog(&ctx, &t, "send-later", tl(title), 440.0, &mut open, |ui, part| {
            use chrome::{Kind, Part};
            let ready = later.at.len() == 16 && later.at > now_iso && !datetime_ui::is_bad(ui.ctx(), field);
            match part {
                Part::Footer => {
                    ui.horizontal(|ui| {
                        chrome::footer_right(ui, |ui| {
                            if chrome::button(ui, &t, Kind::Primary, None, title, ready).clicked() {
                                done = true;
                            }
                            if chrome::button(ui, &t, Kind::Secondary, None, CANCEL, true).clicked() {
                                cancelled = true;
                            }
                        });
                    });
                }
                Part::Body => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tl(if later.propose {
                                PROPOSE_ASK
                            } else if later.remind {
                                REMIND_ASK
                            } else {
                                ASK
                            }))
                            .color(t.text),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    let when = (now.date, self.session.store.week_start());
                    datetime_ui::field(ui, &t, field, &mut later.at, when, false, false);
                    if later.at.len() == 16 && later.at <= now_iso {
                        ui.label(RichText::new(tl(PAST)).small().color(t.flag));
                    }
                }
            }
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) || !open || cancelled {
            ctx.data_mut(|d| d.remove::<Later>(state_id()));
            return;
        }
        if !done {
            ctx.data_mut(|d| d.insert_temp(state_id(), later));
            return;
        }
        ctx.data_mut(|d| d.remove::<Later>(state_id()));
        if later.propose {
            self.run("invite.propose", json!({ "id": later.id, "at": later.at }));
        } else if later.remind {
            self.run("message.remind", json!({ "id": later.id, "at": later.at }));
        } else if later.change {
            self.run("message.reschedule", json!({ "id": later.id, "at": later.at }));
        } else {
            self.send_draft_at(&ctx, later.id, Some(later.at));
        }
    }

    /// What the reading pane says about a letter in the Outbox with a time, and the three ways to
    /// answer it. Nothing for a letter without one.
    pub(crate) fn schedule_strip(&mut self, ui: &mut Ui, id: ibercorreo_core::MessageId) {
        let t = self.tokens;
        let Some(sc) = self.session.store.message(id).ok().and_then(|m| self.session.schedule_of(m)) else { return };
        let (at, missed) = match sc {
            Schedule::Waiting(at) | Schedule::Due(at) => (at, false),
            Schedule::Missed(at) => (at, true),
        };
        let time = i18n::date_style().date_time(self.session.zone().from_utc(at));
        let text = tf(if missed { MISSED } else { WAITING }, &[("time", &time)]);
        let (mut now, mut change, mut back) = (false, false, false);
        egui::Frame::new().fill(t.card).corner_radius(8).inner_margin(10).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).color(if missed { t.flag } else { t.text })).wrap());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                now = chrome::button(ui, &t, chrome::Kind::Primary, None, SEND_NOW, true).clicked();
                change = chrome::button(ui, &t, chrome::Kind::Secondary, None, CHANGE, true).clicked();
                back = chrome::button(ui, &t, chrome::Kind::Secondary, None, TAKE_BACK, true).clicked();
            });
        });
        ui.add_space(8.0);
        if now {
            self.run("message.reschedule", json!({ "id": id.0 }));
        } else if change {
            self.ask_send_later(&ui.ctx().clone(), id.0, true);
        } else if back {
            self.run("message.cancelSend", json!({ "id": id.0 }));
        }
    }
}
