//! Help ▸ Connect an Agent…: the agents on this computer, a Connect button that runs the engine's
//! `connect_agents`, and then what it did for each in a line, with the way to connect one by hand
//! for anything it could not.

use bios_engine::connect::{Agent, Connection, Status};
use egui::{Align, Align2, Key, Layout, RichText, Sense, Stroke, vec2};

use crate::ask::{WIDTH, chip};
use crate::{icon, lucide, theme};

/// What the sheet shows: the last answer of `connect_agents`, and whether one is on its way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectSheet {
    /// The last look (a dry run) or connect; `None` until the first has answered.
    pub found: Option<Connection>,
    /// Why the last one could not run.
    pub problem: Option<String>,
    /// A look or a connect is running: the button waits and says so.
    pub busy: bool,
    /// The text whose Copy was pressed last, so that button says Copied.
    pub copied: Option<String>,
}

/// What was pressed on the sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    Connect,
    /// A Copy, beside this text.
    Copy(String),
    /// Done, Cancel or Escape.
    Close,
}

pub const TITLE: &str = "Connect an agent to Bios";
pub const LEDE: &str = "Any agent that speaks MCP can work on the folders you open in Bios: read, edit, design primers, simulate PCR and more. What it changes shows here as it happens, and can be undone.";

/// What one agent's row says after its name.
pub fn row_text(agent: &Agent) -> String {
    match agent.status {
        Status::Found => "On this computer".into(),
        Status::NotFound => "Not on this computer".into(),
        Status::Connected => {
            let step = step(agent);
            if step.is_empty() { "Connected.".into() } else { format!("Connected. {}", capitalised(&step)) }
        }
        // Its settings are YAML, which Bios does not rewrite: the lines to add are under the row.
        Status::Manual => {
            let step = step(agent);
            if step.is_empty() { "On this computer.".into() } else { format!("On this computer. {}", capitalised(&step)) }
        }
        Status::Failed => format!("{}.", capitalised(agent.why.as_deref().unwrap_or("It did not work"))),
    }
}

/// The person's next step without the agent's name, which the row says itself: "Claude Code: type
/// /mcp and reconnect…" is "type /mcp and reconnect…".
fn step(agent: &Agent) -> String {
    agent.next.as_deref().map(|n| n.split_once(": ").map_or(n, |(_, step)| step)).unwrap_or_default().to_string()
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Draws the sheet hanging from `top`, the middle of its top edge, and says what was pressed.
pub fn show(ui: &mut egui::Ui, top: egui::Pos2, sheet: &ConnectSheet) -> Option<Pressed> {
    let mut pressed = None;
    let area =
        egui::Area::new(egui::Id::unique("connect_sheet")).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(top).fade_in(false);
    area.show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(theme::TOKENS.color.canvas)
            .stroke(Stroke::new(1.0, theme::TOKENS.color.hairline_strong))
            .corner_radius(theme::TOKENS.radius.tab)
            .inner_margin(theme::TOKENS.space.lg)
            .show(ui, |ui| {
                ui.set_width(WIDTH + 80.0);
                ui.spacing_mut().item_spacing = vec2(theme::TOKENS.space.sm, theme::TOKENS.space.md);
                ui.label(RichText::new(TITLE).font(theme::sans(theme::TOKENS.text.small)).color(theme::TOKENS.color.muted));
                ui.label(RichText::new(LEDE).font(theme::sans(theme::TOKENS.text.body)).color(theme::TOKENS.color.ink));
                match &sheet.found {
                    None if sheet.busy => muted(ui, "Looking for agents on this computer…"),
                    None => {}
                    // A dozen agents, each with lines to add, is taller than a short window: the
                    // agents scroll, so the buttons under them are always there to press.
                    Some(found) => {
                        let room = (ui.ctx().content_rect().height() - 260.0).max(240.0);
                        egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                            body(ui, found, sheet.copied.as_deref(), &mut pressed);
                        });
                    }
                }
                if let Some(problem) = &sheet.problem {
                    ui.label(RichText::new(problem).font(theme::sans(theme::TOKENS.text.ui)).color(theme::TOKENS.color.danger_text));
                }
                // The filled button, rightmost, is the one to press: Connect before, Done after.
                let connected = sheet.found.as_ref().is_some_and(|f| !f.dry_run);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if connected && chip(ui, "Done", true) {
                        pressed = Some(Pressed::Close);
                    }
                    if sheet.busy {
                        let doing = if sheet.found.is_some() { "Connecting…" } else { "Looking…" };
                        ui.label(RichText::new(doing).font(theme::sans(theme::TOKENS.text.ui)).color(theme::TOKENS.color.muted));
                    } else if chip(ui, if connected { "Connect again" } else { "Connect" }, !connected) {
                        pressed = Some(Pressed::Connect);
                    }
                    if !connected && chip(ui, "Cancel", false) {
                        pressed = Some(Pressed::Close);
                    }
                });
            });
    });
    // Taken, so no sheet under this one reads the same esc.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        pressed = Some(Pressed::Close);
    }
    pressed
}

fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::sans(theme::TOKENS.text.small)).color(theme::TOKENS.color.muted));
}

/// The agents, one row each, and what to do by hand for any that is not connected.
fn body(ui: &mut egui::Ui, found: &Connection, copied: Option<&str>, pressed: &mut Option<Pressed>) {
    ui.add_space(theme::TOKENS.space.xs);
    for agent in &found.agents {
        row(ui, agent);
        if agent.status == Status::Failed || agent.status == Status::Manual {
            match (&agent.add_to, &agent.under) {
                (Some(file), Some(under)) => muted(ui, &format!("Add this under {under} in {file} yourself:")),
                (Some(file), None) => muted(ui, &format!("Add this in {file} yourself:")),
                (None, _) => muted(ui, "Run this yourself, in a terminal:"),
            }
            well(ui, &agent.manual, copied, pressed);
        }
    }
    ui.add_space(theme::TOKENS.space.xs);
    let missing = |name: &str| found.agents.iter().any(|a| a.agent == name && a.status == Status::NotFound);
    let any = found.agents.iter().any(|a| a.status != Status::NotFound);
    if found.dry_run && any {
        muted(ui, "Connect adds Bios to each one on this computer, replacing an earlier \"bios\", and points it at this copy:");
        ui.label(RichText::new(&found.cli).font(theme::mono(theme::TOKENS.text.label)).color(theme::TOKENS.color.muted));
        return;
    }
    // Anything not found may be somewhere Bios did not look, or be another agent altogether.
    if missing("Claude Code") {
        muted(ui, "For Claude Code, run this in a terminal:");
        well(ui, &found.connect_line, copied, pressed);
    }
    if found.agents.iter().any(|a| a.status == Status::NotFound) {
        muted(ui, "For any other agent, add this to its MCP settings:");
        well(ui, &found.server_json, copied, pressed);
    }
}

/// One agent: a mark for how it stands, its name, and a line saying what happened.
fn row(ui: &mut egui::Ui, agent: &Agent) {
    // Found is a plain dot: an empty ring beside a name reads as something to pick.
    let (mark, color) = match agent.status {
        Status::Connected => (Some(lucide::CIRCLE_CHECK), theme::TOKENS.color.sana_green),
        Status::Failed => (Some(lucide::X), theme::TOKENS.color.danger_text),
        // Found, not connected: a plain dot, as a dry run's rows have.
        Status::Found | Status::Manual => (None, theme::TOKENS.color.ink),
        Status::NotFound => (Some(lucide::MINUS), theme::TOKENS.color.hairline_strong),
    };
    let ink = if agent.status == Status::NotFound { theme::TOKENS.color.muted } else { theme::TOKENS.color.ink };
    let said = if agent.status == Status::Failed { theme::TOKENS.color.danger_text } else { theme::TOKENS.color.muted };
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        match mark {
            Some(mark) => icon::paint(ui.painter(), rect.center(), 16.0, mark, color),
            None => {
                ui.painter().circle_filled(rect.center(), 3.5, color);
            }
        }
        let (name, _) = ui.allocate_exact_size(vec2(96.0, 18.0), Sense::hover());
        ui.painter().text(name.left_center(), Align2::LEFT_CENTER, &agent.agent, theme::sans(theme::TOKENS.text.ui), ink);
        ui.add(egui::Label::new(RichText::new(row_text(agent)).font(theme::sans(theme::TOKENS.text.ui)).color(said)).wrap());
    });
}

/// Text to copy, in a sunken well with Copy at its right.
fn well(ui: &mut egui::Ui, text: &str, copied: Option<&str>, pressed: &mut Option<Pressed>) {
    egui::Frame::new().fill(theme::TOKENS.color.cell_sunken).corner_radius(theme::TOKENS.radius.sm).inner_margin(theme::TOKENS.space.md).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let label = if copied == Some(text) { "Copied" } else { "Copy" };
                let room = ui.available_width() - 72.0;
                ui.allocate_ui(vec2(room.max(80.0), 0.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).font(theme::mono(theme::TOKENS.text.label)).color(theme::TOKENS.color.ink)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if chip(ui, label, false) {
                        *pressed = Some(Pressed::Copy(text.to_string()));
                    }
                });
            });
        },
    );
}
