//! Build with no build open: what a build is, in one sentence, and one black pill to start one.

use egui::{Rect, Ui, pos2, vec2};

use crate::{lucide, page, theme};

/// Draws the page in `rect`. True when New build is pressed.
pub fn show(ui: &mut Ui, rect: Rect) -> bool {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    let p = theme::TOKENS.page;
    let space = theme::TOKENS.space;
    let width = (rect.width() - 2.0 * space.xxl - 2.0 * space.xl).min(p.column - 4.0 * space.md);
    let left = rect.center().x - width / 2.0;
    let mut y = rect.top() + space.xxl + space.xxl + space.xxl;
    let title = page::title(&painter, pos2(left, y), "Build");
    y = title.bottom() + space.md;
    let lede = "A build opens one plasmid and puts things into it: one line per plasmid you want. Bios works out every piece, checks it rebuilds, and says what to order.";
    y += page::lead(ui, &painter, pos2(left, y), lede, width) + space.xxl + space.md;
    let w = page::pill_width(ui, "New build", true);
    page::black_pill(ui, Rect::from_min_size(pos2(left, y), vec2(w, p.pill_h)), "New build", Some(lucide::PLUS), true).clicked()
}
