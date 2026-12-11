//! The Contents panel's card on the editor's right (one panel, staying open until it is closed,
//! the v1 redesign), and the two shapes the Build panel's lists are still made of: a collapsible
//! section with a count and an optional show-on-map switch, and a row whose name has the width.
//! The sections' look was ported from Bios `leftpanel/propParts.tsx` and `styles.css` (`.prop-*`,
//! 3110-3300).

use egui::{Align2, Area, Color32, CornerRadius, CursorIcon, Id, Order, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::primitives::{shadow, text_width};
use crate::theme::{self, Weight};
use crate::{icon, lucide};

/// What the panel shows: the contents, or the enzymes drilled into from them. Either way it is
/// the one panel, opened and closed by the Contents button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Contents,
    Enzymes,
}

/// The panel's width.
pub const WIDTH: f32 = theme::TOKENS.contents.width;
/// `.prop-section-header`: 9px padding round a 12px label.
pub const SECTION_H: f32 = 9.0 + 15.0 + 9.0;
/// `.prop-row`: 5px padding round a 12.5px name.
pub const ROW_H: f32 = 5.0 + 15.0 + 5.0;
/// `.prop-section-body`'s ceiling: a long list scrolls inside its own section.
const SECTION_BODY_MAX: f32 = 320.0;

/// Where the panel stands in the editor pane (which starts under the tabs): inset from its top,
/// right and foot.
pub fn place(pane: Rect) -> Rect {
    let t = &theme::TOKENS.contents;
    let top = pane.top() + t.inset;
    let bottom = (pane.bottom() - t.inset).max(top + 120.0);
    Rect::from_min_max(pos2(pane.right() - t.inset - WIDTH, top), pos2(pane.right() - t.inset, bottom))
}

/// What was pressed in the card's head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub closed: bool,
    /// The back link over the title ("‹ Contents").
    pub back: bool,
}

/// Draws the card in `rect`: white, round, on a soft shadow; its title (with `back` as a link
/// above it), the round close button, then its body through `body`, given the body's rectangle.
pub fn show(ui: &mut Ui, rect: Rect, id: &str, title: &str, back: Option<&str>, body: impl FnOnce(&mut Ui, Rect)) -> Head {
    let t = &theme::TOKENS.contents;
    let mut head = Head::default();
    Area::new(Id::unique(("side-panel", id))).order(Order::Middle).fixed_pos(rect.min).fade_in(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        let painter = ui.painter().clone();
        let r = CornerRadius::same(t.radius as u8);
        shadow(&painter, rect, t.radius, t.shadow);
        painter.rect_filled(rect, r, theme::TOKENS.color.float);
        painter.rect_stroke(rect, r, Stroke::new(1.0, theme::alpha(theme::TOKENS.color.hairline, 0.6)), StrokeKind::Outside);
        // Presses on the card's own ground stay on the card.
        ui.allocate_rect(rect, Sense::click());
        let head_h = t.head_h + if back.is_some() { t.back_h } else { 0.0 };
        let band = Rect::from_min_size(rect.min, vec2(rect.width(), head_h));
        let title_mid = band.bottom() - t.head_h / 2.0;
        if let Some(back) = back {
            let font = theme::sans(t.heading);
            let w = theme::TOKENS.space.lg + theme::TOKENS.space.xs + text_width(ui, back, font.clone());
            let link = Rect::from_min_size(pos2(rect.left() + t.pad, title_mid - t.head_h / 2.0 - t.back_h / 2.0), vec2(w, t.back_h));
            let response = ui.interact(link, ui.scope_id().with(("side-panel-back", id)), Sense::click());
            let ink = if response.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            icon::paint(&painter, pos2(link.left() + theme::TOKENS.space.lg / 2.0, link.center().y), theme::TOKENS.space.lg, lucide::ARROW_LEFT, ink);
            painter.text(pos2(link.left() + theme::TOKENS.space.lg + theme::TOKENS.space.xs, link.center().y), Align2::LEFT_CENTER, back, font, ink);
            head.back = response.clicked();
        }
        painter.text(
            pos2(rect.left() + t.pad, title_mid),
            Align2::LEFT_CENTER,
            title,
            theme::sans_weight(t.title, Weight::Bold),
            theme::TOKENS.color.ink,
        );
        let close = Rect::from_center_size(pos2(rect.right() - t.pad - t.close / 2.0, title_mid), vec2(t.close, t.close));
        let response = ui.allocate_rect(close, Sense::click()).on_hover_text("Close");
        let hovered = response.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        painter.circle_filled(close.center(), t.close / 2.0, if hovered { theme::TOKENS.color.row_active } else { theme::TOKENS.color.row_hover });
        icon::paint(
            &painter,
            close.center(),
            theme::TOKENS.space.lg,
            lucide::X,
            if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted },
        );
        head.closed = response.clicked();
        let inner = Rect::from_min_max(pos2(rect.left(), band.bottom()), rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(inner.intersect(rect.shrink(1.0)));
            body(ui, inner);
        });
    });
    head
}

/// What a section's header was pressed for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub toggled: bool,
    pub visibility: bool,
}

/// Where a section header's label starts, from the panel's left edge: past the chevron's 12-point
/// inset, the 13-point chevron and 6 points of air. What a section holds lines up under it.
pub const LABEL_X: f32 = 12.0 + 13.0 + 6.0;

/// A section's header across the width of `ui`, laid out next: chevron, label, count and, when
/// `visible` is given, the show-on-map switch (`Section`).
pub fn header(ui: &mut Ui, label: &str, count: Option<usize>, open: bool, visible: Option<bool>) -> Header {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, SECTION_H), Sense::hover());
    let switch_w = if visible.is_some() { 6.0 + 24.0 + 12.0 } else { 0.0 };
    let expand = Rect::from_min_max(row.min, pos2(row.right() - switch_w, row.bottom()));
    let expand_response = ui.interact(expand, ui.scope_id().with(("section", label)), Sense::click());
    let switch = Rect::from_min_max(pos2(expand.right(), row.top()), row.max);
    let switch_response = visible.map(|on| {
        let tip = format!("{} {} on map", if on { "Hide" } else { "Show" }, label.to_lowercase());
        ui.interact(switch, ui.scope_id().with(("section-vis", label)), Sense::click()).on_hover_text(tip)
    });
    let painter = ui.painter();
    if ui.rect_contains_pointer(row) {
        painter.rect_filled(row, 0.0, theme::TOKENS.color.cell_hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let chevron_at = pos2(row.left() + 12.0 + 6.5, row.center().y);
    let chevron_ink = if open { theme::TOKENS.color.accent } else { theme::TOKENS.color.muted };
    let nodes = if open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT };
    icon::paint(painter, chevron_at, 13.0, nodes, chevron_ink);
    let label_ink = if open { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
    let label_x = row.left() + LABEL_X;
    painter.text(pos2(label_x, row.center().y), Align2::LEFT_CENTER, label, theme::sans_weight(theme::TOKENS.text.ui, Weight::Medium), label_ink);
    if let Some(count) = count {
        let text = count.to_string();
        let w = text_width(ui, &text, theme::mono(theme::TOKENS.text.small)) + 14.0;
        let pill = Rect::from_min_size(pos2(expand.right() - 4.0 - w, row.center().y - 8.0), vec2(w, 16.0));
        painter.rect_filled(pill, CornerRadius::from(theme::TOKENS.radius.sm), theme::TOKENS.color.cell_active);
        painter.text(pill.center(), Align2::CENTER_CENTER, text, theme::mono(theme::TOKENS.text.small), theme::TOKENS.color.muted);
    }
    if let Some(on) = visible {
        let track = Rect::from_min_size(pos2(switch.left() + 6.0, row.center().y - 6.5), vec2(24.0, 13.0));
        painter.rect_filled(
            track,
            CornerRadius::from(theme::TOKENS.radius.control),
            if on { theme::TOKENS.color.accent } else { theme::TOKENS.color.hairline_strong },
        );
        let thumb = Rect::from_min_size(pos2(track.left() + if on { 13.0 } else { 2.0 }, track.top() + 2.0), vec2(9.0, 9.0));
        shadow(painter, thumb, 4.5, theme::TOKENS.shadow.one);
        painter.circle_filled(thumb.center(), 4.5, theme::TOKENS.color.on_accent);
    }
    Header { toggled: expand_response.clicked(), visibility: switch_response.is_some_and(|r| r.clicked()) }
}

/// A section's body: a list with its own scroll once it passes 320px, then 4px under it.
pub fn body<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let out = egui::ScrollArea::vertical().id_salt(("section-body", id)).max_height(SECTION_BODY_MAX).auto_shrink([false, true]).show(ui, add).inner;
    ui.add_space(theme::TOKENS.space.xs);
    out
}

/// What a list row says (`Row`).
#[derive(Clone, Debug, Default)]
pub struct RowFace<'a> {
    /// The colour the thing has on the map; `None` keeps the swatch's place empty.
    pub color: Option<Color32>,
    pub name: &'a str,
    pub range: &'a str,
    pub reverse: bool,
    pub selected: bool,
    /// How many stated relationships touch it; 0 draws nothing.
    pub acts: usize,
}

/// A row in a section's list, laid out next. Returns its response.
pub fn row(ui: &mut Ui, face: &RowFace) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
    let response = response.on_hover_text(face.name);
    let painter = ui.painter();
    if face.selected {
        painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell_active);
        painter.rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rect.height())), 0.0, theme::TOKENS.color.accent);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell_hover);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut x = rect.left() + 14.0;
    if let Some(color) = face.color {
        painter.rect_filled(Rect::from_min_size(pos2(x, rect.center().y - 4.5), vec2(9.0, 9.0)), CornerRadius::from(theme::TOKENS.radius.bar), color);
    }
    x += 9.0 + 8.0;
    let mut right = rect.right() - 12.0;
    let range = painter.text(
        pos2(right, rect.center().y),
        Align2::RIGHT_CENTER,
        face.range,
        theme::mono(theme::TOKENS.text.caption),
        theme::TOKENS.color.muted,
    );
    right = range.left() - 8.0;
    if face.acts > 0 {
        let acts = painter.text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("⇄{}", face.acts),
            theme::sans(theme::TOKENS.text.caption),
            theme::TOKENS.color.muted,
        );
        right = acts.left() - 8.0;
    }
    if face.reverse {
        let strand =
            painter.text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, "◂", theme::sans(theme::TOKENS.text.small), theme::TOKENS.color.muted);
        right = strand.left() - 8.0;
    }
    let name = Rect::from_min_max(pos2(x, rect.top()), pos2(right.max(x), rect.bottom()));
    painter.with_clip_rect(name).text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        face.name,
        theme::sans(theme::TOKENS.text.item),
        theme::TOKENS.color.ink,
    );
    response
}

/// `.prop-empty`: a muted sentence where a list would be.
pub fn empty(ui: &mut Ui, text: &str) {
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.muted, (width - 28.0).max(40.0));
    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 24.0), Sense::hover());
    ui.painter().galley(pos2(rect.left() + 14.0, rect.top() + 10.0), galley, theme::TOKENS.color.muted);
}

/// The hairline under a section (`.prop-section { border-bottom }`).
pub fn rule(ui: &mut Ui) {
    let rect = rule_room(ui);
    ui.painter().hline(rect.left()..=rect.right(), rect.center().y, Stroke::new(1.0, theme::TOKENS.color.hairline));
}

/// The room a [`rule`] takes, with no line in it: for the first section under a hairline that
/// something else draws, so it stands as far under that as every other section under its rule.
pub fn rule_room(ui: &mut Ui) -> Rect {
    let width = ui.available_width();
    ui.allocate_exact_size(vec2(width, 1.0), Sense::hover()).0
}
