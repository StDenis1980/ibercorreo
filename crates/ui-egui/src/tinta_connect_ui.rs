//! Tinta Office: the title bar's AI assistant menu. One click adds this app's MCP server to the
//! settings of Claude or Cursor, after showing what will change; the file is copied first
//! (`craft-agent-connect`). Sending mail stays off unless the person ticks its own box: the entry
//! then carries `--allow-send`, and the assistant can only send drafts the person approved.
//!
//! The server works on the mailbox of the open window; accounts, passwords and tokens never
//! leave Correo.

use std::path::{Path, PathBuf};

use craft_agent_connect::{Change, Client, Env, Error, Os, Plan, ServerSpec};
use egui::{RichText, Ui};

use crate::App;
use crate::chrome;
use crate::i18n::{tf, tl};

/// The entry name in the assistant's settings.
const SERVER_NAME: &str = "tinta-correo";

/// The MCP server entry: `cli mcp`, plus `--allow-send` when sending is allowed.
pub(crate) fn server_spec(cli: &Path, allow_send: bool) -> ServerSpec {
    let mut args = vec!["mcp".to_string()];
    if allow_send {
        args.push("--allow-send".into());
    }
    ServerSpec { name: SERVER_NAME.into(), command: cli.to_path_buf(), args }
}

/// The CLI that sits beside the running app, when there is one the assistant could start.
fn cli_beside_app() -> Option<PathBuf> {
    // A Flatpak's files are not visible to an assistant outside the sandbox.
    if std::env::var_os("FLATPAK_ID").is_some() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let cli = exe.with_file_name(if cfg!(windows) { "ibercorreo-cli.exe" } else { "ibercorreo-cli" });
    cli.is_file().then_some(cli)
}

/// What the menu remembers between frames.
#[derive(Clone, Default)]
struct State {
    allow_send: bool,
    plan: Option<(Client, Plan)>,
    note: Option<String>,
}

/// The title bar's AI assistant menu; nothing where no CLI sits beside the app.
pub(crate) fn menu(app: &mut App, ui: &mut Ui) {
    let (Some(cli), Some(env)) = (cli_beside_app(), Env::from_process()) else { return };
    let id = egui::Id::new("correo-connect-assistant");
    let mut state = ui.data(|d| d.get_temp::<State>(id)).unwrap_or_default();
    let t = app.tokens;
    app.icon_menu(ui, crate::icons::Icon::Spark, tl("AI assistant"), |ui| {
        ui.set_max_width(400.0);
        chrome::menu_title(ui, &t, tl("Connect an AI assistant"));
        ui.add(egui::Label::new(RichText::new(tl("Correo adds itself to the assistant's settings. The assistant can then read your mail and calendar and prepare drafts. It never sees your passwords. Restart the assistant afterwards.")).small().color(t.text_weak)).wrap());
        ui.add_space(4.0);
        // Sending is its own choice, off until the person turns it on; changing it changes the entry.
        if ui.checkbox(&mut state.allow_send, tl("Let the assistant send drafts I approve")).changed() {
            state.plan = None;
        }
        let spec = server_spec(&cli, state.allow_send);
        for client in Client::ALL.into_iter().filter(|c| craft_agent_connect::is_installed(*c, &env)) {
            if ui.button(tf("Connect {assistant}…", &[("assistant", client.name())])).clicked() {
                state.note = None;
                let path = craft_agent_connect::config_path(client, &env);
                state.plan = match craft_agent_connect::plan(&path, &spec) {
                    Ok(plan) => Some((client, plan)),
                    Err(error) => {
                        state.note = Some(failure(&error));
                        None
                    }
                };
            }
        }
        if let Some((client, plan)) = state.plan.clone() {
            preview(ui, client, &plan, &mut state);
        }
        if let Some(note) = &state.note {
            ui.add(egui::Label::new(RichText::new(note).small().color(t.text_weak)).wrap());
        }
        ui.horizontal_wrapped(|ui| copy_buttons(ui, &spec, env.os));
    });
    ui.data_mut(|d| d.insert_temp(id, state));
}

fn preview(ui: &mut Ui, client: Client, plan: &Plan, state: &mut State) {
    let what = match &plan.change {
        Change::Add => "Adds {server} to {file}. A copy of the file is saved first.",
        Change::Replace { .. } => "Replaces the existing {server} in {file}. A copy of the file is saved first.",
        Change::Unchanged => "{server} is already in {file}. Nothing to change.",
    };
    let file = plan.path.display().to_string();
    ui.add(egui::Label::new(tf(what, &[("server", plan.server.name.as_str()), ("file", &file)])).wrap());
    let go = ui.add_enabled(plan.change != Change::Unchanged, egui::Button::new(tl("Connect"))).clicked();
    if ui.button(tl("Cancel")).clicked() {
        state.plan = None;
    } else if go {
        state.note = Some(match plan.apply() {
            Ok(_) => tf("Connected. Restart {assistant}, then ask it about your mail.", &[("assistant", client.name())]),
            Err(error) => failure(&error),
        });
        state.plan = None;
    }
}

fn failure(error: &Error) -> String {
    tf("Couldn't connect: {error}. Nothing was changed.", &[("error", &error.to_string())])
}

fn copy_buttons(ui: &mut Ui, spec: &ServerSpec, os: Os) {
    if ui.button(tl("Copy settings")).clicked() {
        ui.ctx().copy_text(spec.snippet());
    }
    if ui.button(tl("Copy command for Claude Code")).clicked() {
        ui.ctx().copy_text(spec.claude_code_command(os));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sending is never in the entry unless asked for.
    #[test]
    fn sending_is_off_in_the_entry_unless_allowed() {
        let cli = Path::new("/x/ibercorreo-cli");
        assert!(!server_spec(cli, false).args.contains(&"--allow-send".to_string()));
        assert!(server_spec(cli, true).args.contains(&"--allow-send".to_string()));
    }
}
