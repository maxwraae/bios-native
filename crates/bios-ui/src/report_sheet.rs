//! Help ▸ Report a Problem…: a line saying what went wrong and room to say more, for the engine's
//! `report_problem` to send to the people who make Bios. What goes with it is said under the
//! fields, so nothing leaves the computer that the person did not see. A report that did not go
//! keeps what was written and says why.

use egui::{Align, Align2, Key, Layout, RichText, Stroke, vec2};

use crate::ask::{Outcome, WIDTH, chip};
use crate::theme;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportSheet {
    pub summary: String,
    pub details: String,
    /// Why the last try did not go.
    pub problem: Option<String>,
    /// A report is on its way: the button waits and says so.
    pub sending: bool,
    focused: bool,
}

impl ReportSheet {
    /// A sheet with `summary` already written in, or empty.
    pub fn new(summary: impl Into<String>) -> ReportSheet {
        ReportSheet { summary: summary.into(), ..ReportSheet::default() }
    }

    /// The line, without space at its ends.
    pub fn summary(&self) -> String {
        self.summary.trim().to_string()
    }

    pub fn details(&self) -> String {
        self.details.trim().to_string()
    }
}

/// Draws the sheet hanging from `top`, the middle of its top edge, and says whether it was
/// settled: [`Outcome::Done`] is "send it". Nothing sends while the line is empty or a report is
/// already on its way; Escape lets go.
pub fn show(ui: &mut egui::Ui, top: egui::Pos2, sheet: &mut ReportSheet) -> Option<Outcome> {
    let mut outcome = None;
    let area =
        egui::Area::new(egui::Id::unique("report_sheet")).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(top).fade_in(false);
    area.show(ui.ctx(), |ui| {
        egui::Frame::new().fill(theme::TOKENS.color.canvas).stroke(Stroke::new(1.0, theme::TOKENS.color.hairline_strong)).corner_radius(theme::TOKENS.radius.tab).inner_margin(theme::TOKENS.space.lg).show(
            ui,
            |ui| {
                ui.set_width(WIDTH - 24.0);
                ui.spacing_mut().item_spacing = vec2(theme::TOKENS.space.sm, theme::TOKENS.space.md);
                ui.label(RichText::new("Report a problem to the people who make Bios").font(theme::sans(theme::TOKENS.text.small)).color(theme::TOKENS.color.muted));
                let field = ui.add(
                    egui::TextEdit::singleline(&mut sheet.summary)
                        .hint_text("What went wrong, in a line")
                        .char_limit(200)
                        .desired_width(f32::INFINITY)
                        .font(theme::sans(theme::TOKENS.text.lead)),
                );
                if !sheet.focused {
                    field.request_focus();
                    sheet.focused = true;
                }
                ui.add(
                    egui::TextEdit::multiline(&mut sheet.details)
                        .hint_text("What you did, what you expected, and what happened instead")
                        .char_limit(4000)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .font(theme::sans(theme::TOKENS.text.body)),
                );
                ui.label(
                    RichText::new("Sent to usebios.bio with Bios's version and your operating system. Describe it in words: a report holding a sequence is not sent.")
                        .font(theme::sans(theme::TOKENS.text.small))
                        .color(theme::TOKENS.color.muted),
                );
                if let Some(problem) = &sheet.problem {
                    ui.label(RichText::new(problem).font(theme::sans(theme::TOKENS.text.ui)).color(theme::TOKENS.color.danger_text));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if sheet.sending {
                        ui.label(RichText::new("Sending…").font(theme::sans(theme::TOKENS.text.ui)).color(theme::TOKENS.color.muted));
                    } else if !sheet.summary().is_empty() && chip(ui, "Send report", true) {
                        outcome = Some(Outcome::Done);
                    }
                    if chip(ui, "Cancel", false) {
                        outcome = Some(Outcome::Cancelled);
                    }
                });
            },
        );
    });
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        outcome = Some(Outcome::Cancelled);
    }
    outcome
}
