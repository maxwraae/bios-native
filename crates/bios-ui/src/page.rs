//! What a page of its own is drawn with (Projects, and Build's and Verify's front pages): a big
//! bold title, one sentence under it, soft boxes with no outline, one black pill to press and a
//! round "•••" beside it. Soft and round: no dashed edges, no boxes inside boxes.

use egui::{Align2, CornerRadius, CursorIcon, Galley, Painter, Pos2, Rect, Response, Sense, Ui, pos2, vec2};
use std::sync::Arc;

use crate::theme::{self, Weight};
use crate::{icon, lucide, primitives};

fn r(v: f32) -> CornerRadius {
    CornerRadius::same(v.round().clamp(0.0, 255.0) as u8)
}

/// The page's title, Bold, its top at `at`. Gives the rectangle it took.
pub fn title(painter: &Painter, at: Pos2, text: &str) -> Rect {
    painter.text(at, Align2::LEFT_TOP, text, theme::sans_weight(theme::TOKENS.page.title, Weight::Bold), theme::TOKENS.color.ink)
}

/// The one sentence under a title, wrapped at `width`, in muted ink. Gives its height.
pub fn lead(ui: &Ui, painter: &Painter, at: Pos2, text: &str, width: f32) -> f32 {
    let galley = wrapped(ui, text, theme::sans(theme::TOKENS.page.lead), width, false);
    let h = galley.size().y;
    painter.galley(at, galley, theme::TOKENS.color.muted);
    h
}

/// `text` laid out in muted ink at `width`, centred when asked.
pub fn wrapped(ui: &Ui, text: &str, font: egui::FontId, width: f32, centred: bool) -> Arc<Galley> {
    ui.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::simple(text.to_string(), font, theme::TOKENS.color.muted, width.max(1.0));
        if centred {
            job.halign = egui::Align::Center;
        }
        f.layout_job(job)
    })
}

/// A soft box: a solid quiet ground at a big radius, no outline. `lit` while files are held over it.
pub fn soft_box(painter: &Painter, rect: Rect, lit: bool) {
    let fill = if lit { theme::TOKENS.color.cell_active } else { theme::TOKENS.color.soft };
    painter.rect_filled(rect, r(theme::TOKENS.page.soft_radius), fill);
}

/// How wide a black pill with `label` (and a glyph before it) is.
pub fn pill_width(ui: &Ui, label: &str, glyph: bool) -> f32 {
    let p = theme::TOKENS.page;
    let words = primitives::text_width(ui, label, theme::sans_weight(p.pill_text, Weight::Semibold));
    let glyph_w = if glyph { theme::TOKENS.sidebar.icon + theme::TOKENS.space.sm } else { 0.0 };
    p.pill_x * 2.0 + glyph_w + words
}

/// The black pill: the one thing on a page to press. `None` for no glyph. A pill that cannot be
/// pressed drops to ink at 35%.
pub fn black_pill(ui: &mut Ui, rect: Rect, label: &str, glyph: Option<&[icon::Node]>, enabled: bool) -> Response {
    let p = theme::TOKENS.page;
    let response = ui.interact(rect, ui.scope_id().with(("black-pill", label)), if enabled { Sense::click() } else { Sense::hover() });
    let fill = match (enabled, response.hovered()) {
        (false, _) => theme::alpha(theme::TOKENS.color.accent, 0.35),
        (true, true) => theme::TOKENS.color.accent_hover,
        (true, false) => theme::TOKENS.color.accent,
    };
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    painter.rect_filled(rect, r(theme::TOKENS.radius.pill), fill);
    let mut x = rect.left() + p.pill_x;
    if let Some(glyph) = glyph {
        let size = theme::TOKENS.sidebar.icon;
        icon::paint(painter, pos2(x + size / 2.0, rect.center().y), size, glyph, theme::TOKENS.color.on_accent);
        x += size + theme::TOKENS.space.sm;
    }
    painter.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::sans_weight(p.pill_text, Weight::Semibold),
        theme::TOKENS.color.on_accent,
    );
    response
}

/// The round "•••" beside a page's pill: white, on a soft lift.
pub fn round_more(ui: &mut Ui, rect: Rect, tip: &str, open: bool) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("round-more", tip)), Sense::click());
    let painter = ui.painter();
    primitives::shadow(painter, rect, rect.height() / 2.0, theme::TOKENS.shadow.two);
    let fill = if open || response.hovered() { theme::TOKENS.color.row_hover } else { theme::TOKENS.color.float };
    painter.circle_filled(rect.center(), rect.height() / 2.0, fill);
    painter.circle_stroke(rect.center(), rect.height() / 2.0 - 0.5, egui::Stroke::new(1.0, theme::TOKENS.color.hairline));
    icon::paint(painter, rect.center(), theme::TOKENS.sidebar.icon, lucide::MORE_HORIZONTAL, theme::TOKENS.color.glyph);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.on_hover_text(tip)
}

/// A soft box holding a drop: its title, a line under it, and the black "Choose files" pill. True
/// when the pill is pressed. `busy` replaces the pill's words while something is happening.
pub fn drop_box(ui: &mut Ui, rect: Rect, lit: bool, title: &str, says: &str, busy: Option<&str>) -> bool {
    let painter = ui.painter().clone();
    soft_box(&painter, rect, lit);
    let mid = rect.center().x;
    let title_font = theme::sans_weight(theme::TOKENS.page.lead, Weight::Semibold);
    let says_galley = wrapped(ui, says, theme::sans(theme::TOKENS.page.row_meta), (rect.width() - 2.0 * theme::TOKENS.space.xxl).min(420.0), true);
    let glyph = theme::TOKENS.page.drop_glyph;
    let p = theme::TOKENS.page;
    let gap = theme::TOKENS.space.sm;
    let total = glyph + gap + p.lead + gap + says_galley.size().y + theme::TOKENS.space.lg + p.pill_h;
    let mut y = rect.center().y - total / 2.0;
    icon::paint(&painter, pos2(mid, y + glyph / 2.0), glyph, lucide::UPLOAD, theme::TOKENS.color.muted);
    y += glyph + gap;
    painter.text(pos2(mid, y), Align2::CENTER_TOP, title, title_font, theme::TOKENS.color.ink);
    y += p.lead + gap;
    let h = says_galley.size().y;
    painter.galley(pos2(mid, y), says_galley, theme::TOKENS.color.muted);
    y += h + theme::TOKENS.space.lg;
    let words = busy.unwrap_or("Choose files");
    let w = pill_width(ui, words, false);
    let pill = Rect::from_min_size(pos2(mid - w / 2.0, y), vec2(w, p.pill_h));
    black_pill(ui, pill, words, None, busy.is_none()).clicked()
}
