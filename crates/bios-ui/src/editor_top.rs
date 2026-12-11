//! The editor's top right (the v1 redesign, Max 2026-12-10): only a "Contents" button and a round
//! "•••". Contents opens the panel on the right, and is dark while it is open. "•••" holds what
//! is rarely needed — the map as a line or a circle, what the map shows, undo and redo, export,
//! help — in a soft white menu. The view trio, the map's shape buttons, Back and Forward, the
//! scissors and the tags that used to stand here are gone: the divider gives either side the whole
//! window, a plasmid's shape follows its topology, and the keys still undo and redo.

use egui::{Align2, Area, CornerRadius, CursorIcon, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::primitives::{shadow, text_width};
use crate::theme::{self, Weight};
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
    /// Open the Contents panel, or close it.
    Contents,
    /// Open "•••"'s menu, or close it.
    Menu,
}

/// Where the two buttons stand, for a popover to hang from.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub contents: Rect,
    pub dots: Rect,
}

const LABEL: &str = "Contents";

fn contents_width(ui: &Ui) -> f32 {
    let t = &theme::TOKENS.contents;
    let s = &theme::TOKENS.space;
    s.xl + t.button_text + s.md + text_width(ui, LABEL, theme::sans_weight(t.button_text, Weight::Semibold)) + s.xl
}

/// How wide the two buttons stand together, for whoever has to make room for them.
pub fn width(ui: &Ui) -> f32 {
    let t = &theme::TOKENS.contents;
    contents_width(ui) + t.button_gap + t.button_h
}

/// Draws the two buttons, right-aligned to `right` and centred on `mid_y`. `open` says the
/// Contents panel is open, `menu` that "•••"'s menu is.
pub fn show(ui: &mut Ui, right: f32, mid_y: f32, open: bool, menu: bool) -> (Option<Action>, Placed) {
    let t = &theme::TOKENS.contents;
    let dots = Rect::from_center_size(pos2(right - t.button_h / 2.0, mid_y), vec2(t.button_h, t.button_h)).round();
    let w = contents_width(ui);
    let contents = Rect::from_min_size(pos2(dots.left() - t.button_gap - w, dots.top()), vec2(w, t.button_h));
    let mut action = None;
    let painter = ui.painter().clone();

    let response = ui.interact(contents, ui.scope_id().with("editor-top-contents"), Sense::click()).on_hover_text("What is on this plasmid");
    let pill = CornerRadius::same((t.button_h / 2.0) as u8);
    let ink = if open {
        painter.rect_filled(contents, pill, if response.hovered() { theme::TOKENS.color.accent_hover } else { theme::TOKENS.color.accent });
        theme::TOKENS.color.on_accent
    } else {
        shadow(&painter, contents, t.button_h / 2.0, theme::TOKENS.shadow.one);
        painter.rect_filled(contents, pill, if response.hovered() { theme::TOKENS.color.row_hover } else { theme::TOKENS.color.float });
        painter.rect_stroke(contents, pill, Stroke::new(1.0, theme::TOKENS.color.hairline), StrokeKind::Inside);
        theme::TOKENS.color.ink
    };
    let icon_mid = pos2(contents.left() + theme::TOKENS.space.xl + t.button_text / 2.0, contents.center().y);
    icon::paint(&painter, icon_mid, t.button_text, lucide::LIST, ink);
    painter.text(
        pos2(icon_mid.x + t.button_text / 2.0 + theme::TOKENS.space.md, contents.center().y),
        Align2::LEFT_CENTER,
        LABEL,
        theme::sans_weight(t.button_text, Weight::Semibold),
        ink,
    );
    if response.clicked() {
        action = Some(Action::Contents);
    }

    let response = ui.interact(dots, ui.scope_id().with("editor-top-dots"), Sense::click()).on_hover_text("More");
    shadow(&painter, dots, t.button_h / 2.0, theme::TOKENS.shadow.one);
    let ground = if menu || response.hovered() { theme::TOKENS.color.row_hover } else { theme::TOKENS.color.float };
    painter.circle_filled(dots.center(), t.button_h / 2.0, ground);
    painter.circle_stroke(dots.center(), t.button_h / 2.0 - 0.5, Stroke::new(1.0, theme::TOKENS.color.hairline));
    icon::paint(&painter, dots.center(), t.button_text, lucide::MORE_HORIZONTAL, theme::TOKENS.color.ink);
    if response.clicked() {
        action = Some(Action::Menu);
    }
    for r in [&contents, &dots] {
        if ui.rect_contains_pointer(*r) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    (action, Placed { contents, dots })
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
