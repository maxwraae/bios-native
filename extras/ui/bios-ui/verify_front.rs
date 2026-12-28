//! VERIFY'S FRONT DOOR: name the run, drop it in. A big title, one sentence, the run's name and a
//! soft drop box with one black Choose files pill.
//!
//! One door, and it asks for a run: reads, maps, or both. The drop makes a verification folder and
//! the folder's board is where maps become rows. Nothing is aligned here.

use egui::{Align2, CornerRadius, Rect, Stroke, StrokeKind, Ui, pos2};

use crate::page;
use crate::theme::{self, Weight};

/// What the front door asks for this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontAction {
    /// "or choose files…".
    ChooseFiles,
}

/// The door's own state: the name field.
pub struct Front {
    pub name: String,
}

impl Front {
    pub fn new(stamp: String) -> Front {
        Front { name: stamp }
    }

    /// Draws the door in `cell`. `dropping` while files hover over the window; `busy` names what is
    /// happening after a drop; `error` is the last failure.
    pub fn show(&mut self, ui: &mut Ui, cell: Rect, dropping: bool, busy: Option<&str>, error: Option<&str>) -> Option<FrontAction> {
        let painter = ui.painter().with_clip_rect(cell);
        painter.rect_filled(cell, 0.0, theme::TOKENS.color.cell);
        crate::verify_board::band(ui, cell, "");
        let p = theme::TOKENS.page;
        let space = theme::TOKENS.space;
        let width = (cell.width() - 2.0 * space.xxl - 2.0 * space.xl).min(p.column - 4.0 * space.md);
        let left = cell.center().x - width / 2.0;
        let right = left + width;
        let mut y = cell.top() + theme::TOKENS.size.head_h + space.xxl + space.xxl;

        let title = page::title(&painter, pos2(left, y), "Verify");
        y = title.bottom() + space.md;
        let lede = "Drop in what came back from sequencing. Bios matches each sample to its map and shows you before anything runs.";
        y += page::lead(ui, &painter, pos2(left, y), lede, width) + space.xxl + space.md;

        // The run's name, over its field.
        painter.text(
            pos2(left, y),
            Align2::LEFT_TOP,
            "Run name",
            theme::sans_weight(theme::TOKENS.text.body, Weight::Semibold),
            theme::TOKENS.color.muted,
        );
        y += theme::TOKENS.text.body + space.md;
        let field = Rect::from_min_max(pos2(left, y), pos2(right, y + p.pill_h + space.md));
        let round = CornerRadius::same(p.field_radius as u8);
        painter.rect_filled(field, round, theme::TOKENS.color.soft);
        let edit = egui::TextEdit::singleline(&mut self.name)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(theme::sans(p.row_when + 1.0))
            .text_color(theme::TOKENS.color.ink)
            .desired_width(field.width() - 2.0 * space.xl);
        let inner = Rect::from_min_max(
            pos2(field.left() + space.xl, field.center().y - space.lg),
            pos2(field.right() - space.xl, field.center().y + space.lg),
        );
        let response = ui.put(inner, edit);
        if response.has_focus() {
            painter.rect_stroke(field, round, Stroke::new(1.5, theme::TOKENS.color.accent), StrokeKind::Middle);
        }
        y = field.bottom() + space.xxl;

        // The drop: a soft box, and one black pill for those who would rather choose.
        let drop = Rect::from_min_max(pos2(left, y), pos2(right, y + p.drop_h.min((cell.bottom() - p.foot - y).max(p.drop_h * 0.7))));
        let chose = page::drop_box(
            ui,
            drop,
            dropping,
            "Drop reads and maps here",
            "As many as came back. Every plasmid in this project can be a match. Mapping runs on this machine.",
            busy,
        );
        if let Some(e) = error {
            painter.text(
                pos2(drop.center().x, drop.bottom() + space.lg),
                Align2::CENTER_TOP,
                e,
                theme::sans(theme::TOKENS.text.ui),
                theme::TOKENS.color.danger_text,
            );
        }
        chose.then_some(FrontAction::ChooseFiles)
    }
}
