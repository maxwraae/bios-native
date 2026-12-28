//! The editor's top right (the v1 redesign, Max 2026-12-10): only a round "•••". What is on the
//! plasmid is opened from the island, which can send a list to the Contents panel on the right
//! (Max 2026-12-11), so the Contents button that stood here is gone. "•••" holds what
//! is rarely needed — the map as a line or a circle, what the map shows, undo and redo, export,
//! help — in a soft white menu. The view trio, the map's shape buttons, Back and Forward, the
//! scissors and the tags that used to stand here are gone: the divider gives either side the whole
//! window, a plasmid's shape follows its topology, and the keys still undo and redo.

use egui::{Align2, Area, CornerRadius, CursorIcon, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::primitives::shadow;
use crate::theme;
use crate::{icon, lucide};

/// What hangs from the top right while it is open. Only one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popover {
    /// "•••"'s menu.
    Menu,
    /// What the map shows: the layers (`view_tab`), opened from the menu.
    Layers,
}

/// What a press in the top right asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open "•••"'s menu, or close it.
    Menu,
    /// Leave the project for the projects page.
    Projects,
}

/// Where the button stands, for a popover to hang from.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub dots: Rect,
    /// The way back to the projects, left of "•••".
    pub projects: Rect,
}

/// Air between the two round buttons.
const GAP: f32 = 6.0;

/// How wide the top right stands, for whoever has to make room for it.
pub fn width(_ui: &Ui) -> f32 {
    2.0 * theme::TOKENS.contents.button_h + GAP
}

/// Draws one round button of the top right, and says whether it was pressed.
fn round(ui: &mut Ui, at: Rect, glyph: &'static [crate::icon::Node], tip: &'static str, id: &'static str, lit: bool) -> bool {
    let t = &theme::TOKENS.contents;
    let painter = ui.painter().clone();
    let response = ui.interact(at, ui.scope_id().with(id), Sense::click()).on_hover_text(tip);
    shadow(&painter, at, t.button_h / 2.0, theme::TOKENS.shadow.one);
    let ground = if lit || response.hovered() { theme::TOKENS.color.row_hover } else { theme::TOKENS.color.float };
    painter.circle_filled(at.center(), t.button_h / 2.0, ground);
    painter.circle_stroke(at.center(), t.button_h / 2.0 - 0.5, Stroke::new(1.0, theme::TOKENS.color.hairline));
    icon::paint(&painter, at.center(), t.button_text, glyph, theme::TOKENS.color.ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

/// Draws the way back to the projects and "•••", right-aligned to `right` and centred on `mid_y`.
/// `menu` says the menu is open.
///
/// The dock at the foot is the other way out to the projects, and keeps its own place there. This
/// one is in the corner the hand is already in (Max, 2026-12-15: "it is where I reach the most"),
/// and carries the dock's own Projects glyph so the two read as the same door.
pub fn show(ui: &mut Ui, right: f32, mid_y: f32, menu: bool) -> (Option<Action>, Placed) {
    let t = &theme::TOKENS.contents;
    let dots = Rect::from_center_size(pos2(right - t.button_h / 2.0, mid_y), vec2(t.button_h, t.button_h)).round();
    let projects = Rect::from_center_size(pos2(dots.left() - GAP - t.button_h / 2.0, mid_y), vec2(t.button_h, t.button_h)).round();
    let mut action = None;
    if round(ui, projects, lucide::PANEL_TOP, "All projects", "editor-top-projects", false) {
        action = Some(Action::Projects);
    }
    if round(ui, dots, lucide::MORE_HORIZONTAL, "More", "editor-top-dots", menu) {
        action = Some(Action::Menu);
    }
    (action, Placed { dots, projects })
}

/// One line of the menu.
#[derive(Clone, Copy, Debug)]
pub enum Entry<'a> {
    /// Its words, its keys, and whether it can run now.
    Item {
        label: &'a str,
        keys: Option<&'a str>,
        enabled: bool,
    },
    Separator,
}

/// What the menu did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// The `n`th entry was chosen (counting separators).
    Entry(usize),
    /// A press elsewhere, or Escape: close it.
    Close,
}

/// The menu's height for `entries`.
fn menu_height(entries: &[Entry]) -> f32 {
    let t = &theme::TOKENS.contents;
    let s = &theme::TOKENS.space;
    entries.iter().map(|e| if matches!(e, Entry::Separator) { s.lg + 1.0 } else { t.menu_item_h }).sum::<f32>() + 2.0 * s.sm
}

/// Draws the menu hanging under `trigger`, its right edge on the trigger's.
pub fn menu(ui: &mut Ui, trigger: Rect, entries: &[Entry]) -> Option<Picked> {
    let t = &theme::TOKENS.contents;
    let s = &theme::TOKENS.space;
    let rect = Rect::from_min_size(pos2(trigger.right() - t.menu_w, trigger.bottom() + s.md), vec2(t.menu_w, menu_height(entries)));
    let mut picked = None;
    Area::new(Id::unique("editor-top-menu")).order(Order::Foreground).fixed_pos(rect.min).fade_in(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        let painter = ui.painter().clone();
        let r = CornerRadius::same(t.menu_radius as u8);
        shadow(&painter, rect, t.menu_radius, t.shadow);
        painter.rect_filled(rect, r, theme::TOKENS.color.float);
        painter.rect_stroke(rect, r, Stroke::new(1.0, theme::alpha(theme::TOKENS.color.hairline, 0.6)), StrokeKind::Outside);
        ui.allocate_rect(rect, Sense::click());
        let mut y = rect.top() + s.sm;
        for (n, entry) in entries.iter().enumerate() {
            match entry {
                Entry::Separator => {
                    let mid = (y + (s.lg + 1.0) / 2.0).round() - 0.5;
                    painter.hline((rect.left() + s.lg)..=(rect.right() - s.lg), mid, Stroke::new(1.0, theme::TOKENS.color.hairline));
                    y += s.lg + 1.0;
                }
                Entry::Item { label, keys, enabled } => {
                    let item = Rect::from_min_size(pos2(rect.left() + s.sm, y), vec2(rect.width() - 2.0 * s.sm, t.menu_item_h));
                    let response =
                        ui.interact(item, ui.scope_id().with(("editor-top-item", n)), if *enabled { Sense::click() } else { Sense::hover() });
                    if *enabled && response.hovered() {
                        painter.rect_filled(item, CornerRadius::same(theme::TOKENS.radius.sm as u8), theme::TOKENS.color.row_hover);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let ink = if *enabled { theme::TOKENS.color.ink } else { theme::alpha(theme::TOKENS.color.muted, 0.5) };
                    painter.text(pos2(item.left() + s.md + s.xs, item.center().y), Align2::LEFT_CENTER, *label, theme::sans(t.menu_text), ink);
                    if let Some(keys) = keys {
                        painter.text(
                            pos2(item.right() - s.md - s.xs, item.center().y),
                            Align2::RIGHT_CENTER,
                            *keys,
                            theme::sans(theme::TOKENS.text.small),
                            theme::TOKENS.color.muted,
                        );
                    }
                    if *enabled && response.clicked() {
                        picked = Some(Picked::Entry(n));
                    }
                    y += t.menu_item_h;
                }
            }
        }
    });
    if picked.is_some() {
        return picked;
    }
    let pressed_away =
        ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p: Pos2| !rect.contains(p) && !trigger.contains(p)));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (pressed_away || escape).then_some(Picked::Close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_as_tall_as_its_items_and_separators() {
        let t = &theme::TOKENS.contents;
        let s = &theme::TOKENS.space;
        let entries = [
            Entry::Item { label: "Show as a line", keys: None, enabled: true },
            Entry::Separator,
            Entry::Item { label: "Undo", keys: Some("⌘Z"), enabled: false },
        ];
        assert_eq!(menu_height(&entries), 2.0 * t.menu_item_h + s.lg + 1.0 + 2.0 * s.sm);
    }
}
