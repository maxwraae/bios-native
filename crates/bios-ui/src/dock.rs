//! The dock at the foot of the work column: Projects, Edit, Build and Verify, like the tabs at the
//! foot of the Claude app. The one you are in is a soft grey pill with its icon and its name; the
//! others are icons alone, each opening into a pill with its name on hover. They stand at the band's left end, Undo and
//! Redo at its right, and the island on the same line between them (`lane`).
//!
//! It replaced the Edit / Build / Verify group in the sidebar's head and the sidebar's "All
//! projects" row (the v1 redesign, 2026-12-10): which of Bios you are in is said once, at the
//! foot, wherever you are, the projects page included.

use egui::{Align2, Color32, CornerRadius, CursorIcon, Mesh, Pos2, Rect, Sense, pos2, vec2};

use crate::icon::{self, Node};
use crate::lucide;
use crate::primitives;
use crate::sidebar::Place;
use crate::theme::{self, Weight};

/// One of the dock's items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Projects,
    Place(Place),
}

impl Item {
    pub const ALL: [Item; 4] = [Item::Projects, Item::Place(Place::Edit), Item::Place(Place::Build), Item::Place(Place::Verify)];

    pub fn label(self) -> &'static str {
        match self {
            Item::Projects => "Projects",
            Item::Place(place) => place.label(),
        }
    }

    fn glyph(self) -> &'static [Node] {
        match self {
            Item::Projects => PANEL_TOP,
            Item::Place(place) => place.icon(),
        }
    }
}

/// Lucide `PanelTop` (ISC, as the rest of `lucide.rs`): a window with its title bar, for every
/// project.
const PANEL_TOP: &[Node] = &[Node::Rect { x: 3.0, y: 3.0, w: 18.0, h: 18.0, rx: 2.0 }, Node::Path("M3 9h18")];

/// What the dock shows.
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    /// The item you are in.
    pub current: Item,
    /// Edit, Build and Verify can be gone to: there is a project to go into.
    pub places: bool,
    /// The ground of the column it stands in, which its band is laid in.
    pub ground: Color32,
}

/// Why Edit, Build and Verify are dimmed on the projects page.
pub const NO_PROJECT: &str = "Open a project first";

/// The band's one line: as tall as the island at rest, which stands on it between the items and
/// Undo and Redo (Max, 2026-12-14: the bar down where the four items are, for more of the rows).
fn line_h() -> f32 {
    theme::TOKENS.island.height.max(theme::TOKENS.dock.h)
}

/// The middle of the band's line, which the items, the island and Undo and Redo all stand on.
fn line_y(work: Rect) -> f32 {
    work.bottom() - theme::TOKENS.dock.bottom - line_h() / 2.0
}

/// The top of the dock's band in the work column `work`: what is drawn above it stays clear of it.
pub fn top(work: Rect) -> f32 {
    work.bottom() - theme::TOKENS.dock.bottom - line_h() - theme::TOKENS.dock.bottom
}

/// The top of the island at rest, on the band's line.
pub fn island_top(work: Rect) -> f32 {
    line_y(work) - theme::TOKENS.island.height / 2.0
}

/// From the work column's edge to the first item, and to Redo at the other end.
fn margin() -> f32 {
    theme::TOKENS.dock.bottom + theme::TOKENS.space.md
}

/// The stretch of the band the island has: centred in the column (Max, 2026-12-14: "it has to be
/// centre"), as wide as it can be while clear of the items on the left and Undo on the right, with
/// air either side.
pub fn lane(ui: &egui::Ui, work: Rect, current: Item, history: bool) -> egui::Rangef {
    let right = if history { history_slots(work)[0].1.left() } else { work.right() - margin() };
    centred(work, reach(ui, work, current, compact(ui, work, current)), right)
}

/// The stretch centred in `work` between `left` and `right`, less air either side.
fn centred(work: Rect, left: f32, right: f32) -> egui::Rangef {
    let air = theme::TOKENS.space.xl;
    let middle = work.center().x;
    let half = (middle - left - air).min(right - air - middle).max(0.0);
    egui::Rangef::new(middle - half, middle + half)
}

/// In a column too narrow for the island to stand centred between the items and Undo at half its
/// width, the item you are in shows its icon alone and none opens on hover, which gives the
/// island the room back.
pub fn compact(ui: &egui::Ui, work: Rect, current: Item) -> bool {
    let undo = history_slots(work)[0].1.left();
    centred(work, reach(ui, work, current, false), undo).span() < theme::TOKENS.island.width / 2.0
}

/// How wide the pill for `item` is: its padding, icon, the gap and its name.
fn pill_width(ui: &egui::Ui, item: Item) -> f32 {
    let t = theme::TOKENS.dock;
    let words = primitives::text_width(ui, item.label(), font());
    t.pill_x * 2.0 + t.icon + t.label_gap + words
}

fn font() -> egui::FontId {
    theme::sans_weight(theme::TOKENS.dock.text, Weight::Semibold)
}

/// Where each item stands: from the left end of the band, on its line. The one you are in is a
/// pill with its name; another opens into one while the pointer is on it (Max, 2026-12-14: "you
/// hover it, it expands, shows what it is"), easing open and shut.
pub fn slots(ui: &egui::Ui, work: Rect, current: Item) -> Vec<(Item, Rect)> {
    let t = theme::TOKENS.dock;
    let compact = compact(ui, work, current);
    let hovered: Option<Item> = if compact { None } else { ui.ctx().data(|d| d.get_temp::<Option<Item>>(hover_id())).flatten() };
    let y = line_y(work) - t.h / 2.0;
    let mut x = work.left() + margin();
    Item::ALL
        .iter()
        .map(|item| {
            let open = if *item == current && !compact {
                1.0
            } else {
                primitives::hover_amount(ui, egui::Id::unique(("dock-open", item.label())), hovered == Some(*item))
            };
            let w = t.item + (pill_width(ui, *item) - t.item) * open;
            let r = Rect::from_min_size(pos2(x, y), vec2(w, t.h));
            x += w + t.gap;
            (*item, r)
        })
        .collect()
}

/// Where the item under the pointer is remembered from one frame to the next, so the slots can
/// open it.
fn hover_id() -> egui::Id {
    egui::Id::unique("dock-hovered")
}

/// The right end of the items, with the widest of the others open beside the one you are in: the
/// island's lane starts past it, so an item opening under the pointer never moves the island.
/// Compact, every item is its icon alone.
fn reach(ui: &egui::Ui, work: Rect, current: Item, compact: bool) -> f32 {
    let t = theme::TOKENS.dock;
    let width = |item: Item| if item == current && !compact { pill_width(ui, item) } else { t.item };
    let all: f32 = Item::ALL.iter().map(|i| width(*i)).sum::<f32>() + t.gap * (Item::ALL.len() as f32 - 1.0);
    let grow = if compact { 0.0 } else { Item::ALL.iter().filter(|i| **i != current).map(|i| pill_width(ui, *i) - t.item).fold(0.0, f32::max) };
    work.left() + margin() + all + grow
}

/// Draws the dock at the foot of the work column `work`, over whatever is drawn there, and says
/// which item was pressed. Pressing the one you are in does nothing.
pub fn show(ui: &mut egui::Ui, work: Rect, dock: Dock) -> Option<Item> {
    let t = theme::TOKENS.dock;
    let painter = ui.painter().with_clip_rect(work);
    // The work column's ground under the dock, fading in above it so what scrolls under it goes
    // quietly rather than being cut.
    let ground = dock.ground;
    let band = Rect::from_min_max(pos2(work.left(), top(work)), work.max);
    painter.rect_filled(band, 0.0, ground);
    let fade = Rect::from_min_max(pos2(work.left(), band.top() - t.fade), pos2(work.right(), band.top()));
    let mut mesh = Mesh::default();
    let clear = Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), 0);
    mesh.colored_vertex(fade.left_top(), clear);
    mesh.colored_vertex(fade.right_top(), clear);
    mesh.colored_vertex(fade.right_bottom(), ground);
    mesh.colored_vertex(fade.left_bottom(), ground);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);

    let mut pressed = None;
    let mut under = None;
    let compact = compact(ui, work, dock.current);
    for (item, r) in slots(ui, work, dock.current) {
        let active = item == dock.current;
        let enabled = active || dock.places || item == Item::Projects;
        let response = ui.interact(r, ui.scope_id().with(("dock", item.label())), if enabled { Sense::click() } else { Sense::hover() });
        if response.hovered() {
            under = Some(item);
        }
        let hovered = enabled && response.hovered();
        let radius = CornerRadius::same((t.h / 2.0) as u8);
        if active {
            painter.rect_filled(r, radius, theme::TOKENS.color.row_active);
        } else if r.width() > t.item + 0.5 || hovered {
            painter.rect_filled(r, radius, theme::TOKENS.color.row_hover);
        }
        if hovered && !active {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ink = if active || hovered {
            theme::TOKENS.color.ink
        } else if !enabled {
            theme::alpha(theme::TOKENS.color.muted, 0.4)
        } else {
            theme::TOKENS.color.glyph
        };
        // How far the pill is open: its icon slides from the middle of the slot to the pill's
        // left, and its name fades in behind it, clipped to the pill as it opens.
        let open = ((r.width() - t.item) / (pill_width(ui, item) - t.item).max(1.0)).clamp(0.0, 1.0);
        let icon_x = r.center().x + (r.left() + t.pill_x + t.icon / 2.0 - r.center().x) * open;
        icon::paint(&painter, Pos2::new(icon_x, r.center().y), t.icon, item.glyph(), ink);
        if open > 0.0 {
            painter.with_clip_rect(r.intersect(work)).text(
                pos2(r.left() + t.pill_x + t.icon + t.label_gap, r.center().y),
                Align2::LEFT_CENTER,
                item.label(),
                font(),
                theme::alpha(ink, open),
            );
        }
        let response = if !enabled {
            response.on_hover_text(NO_PROJECT)
        } else if open < 1.0 && compact {
            response.on_hover_text(item.label())
        } else {
            response
        };
        if enabled && !active && response.clicked() {
            pressed = Some(item);
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(hover_id(), under));
    pressed
}

/// Undo or Redo, pressed in the dock's band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    Undo,
    Redo,
}

/// Where Undo and Redo stand: round, side by side at the right end of the dock's band, on its
/// line (Max, 2026-12-14: the items to the left, undo and redo to the right).
pub fn history_slots(work: Rect) -> [(History, Rect); 2] {
    let t = theme::TOKENS.dock;
    let y = line_y(work) - t.h / 2.0;
    let redo = Rect::from_min_size(pos2(work.right() - margin() - t.h, y), vec2(t.h, t.h));
    let undo = redo.translate(vec2(-(t.h + theme::TOKENS.space.xs), 0.0));
    [(History::Undo, undo), (History::Redo, redo)]
}

/// Draws Undo and Redo at the right end of the dock's band; one that cannot be done now is dimmed
/// and takes no press. Says which was pressed.
pub fn history(ui: &mut egui::Ui, work: Rect, can_undo: bool, can_redo: bool, undo_keys: &str, redo_keys: &str) -> Option<History> {
    let t = theme::TOKENS.dock;
    let painter = ui.painter().with_clip_rect(work);
    let mut pressed = None;
    for (which, r) in history_slots(work) {
        let (enabled, glyph, tip, keys) = match which {
            History::Undo => (can_undo, lucide::UNDO_2, "Undo", undo_keys),
            History::Redo => (can_redo, lucide::REDO_2, "Redo", redo_keys),
        };
        let response = ui.interact(r, ui.scope_id().with(("dock-history", tip)), if enabled { Sense::click() } else { Sense::hover() });
        let hovered = enabled && response.hovered();
        if hovered {
            painter.rect_filled(r, CornerRadius::same((t.h / 2.0) as u8), theme::TOKENS.color.row_hover);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ink = if !enabled {
            theme::alpha(theme::TOKENS.color.muted, 0.4)
        } else if hovered {
            theme::TOKENS.color.ink
        } else {
            theme::TOKENS.color.glyph
        };
        icon::paint(&painter, r.center(), t.icon, glyph, ink);
        let said = if keys.is_empty() { tip.to_string() } else { format!("{tip} ({keys})") };
        if response.on_hover_text(said).clicked() && enabled {
            pressed = Some(which);
        }
    }
    pressed
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2, Rect, pos2, vec2};

    use super::{Dock, History, Item, history, history_slots, island_top, lane, show, slots, top};
    use crate::sidebar::Place;

    /// Clicks at `at` over a few frames of the dock in a work column the width of the window, and
    /// says what was pressed.
    fn click(dock: Dock, which: Item) -> Vec<Item> {
        let ctx = egui::Context::default();
        let work = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0));
        let mut at = pos2(0.0, 0.0);
        ctx.run_ui(egui::RawInput { screen_rect: Some(work), ..Default::default() }, |ui| {
            at = slots(ui, work, dock.current).into_iter().find(|(i, _)| *i == which).map(|(_, r)| r.center()).unwrap_or_default();
        })
        .drop_without_applying_deltas();
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = Vec::new();
        for events in [vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
            let input = egui::RawInput { events, screen_rect: Some(work), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| out.extend(show(ui, work, dock))).drop_without_applying_deltas();
        }
        out
    }

    #[test]
    fn an_item_goes_there_and_the_one_you_are_in_does_nothing() {
        let edit = Dock { current: Item::Place(Place::Edit), places: true, ground: crate::theme::TOKENS.color.cell };
        assert_eq!(click(edit, Item::Place(Place::Build)), [Item::Place(Place::Build)]);
        assert_eq!(click(edit, Item::Projects), [Item::Projects]);
        assert!(click(edit, Item::Place(Place::Edit)).is_empty());
    }

    /// WITH NO PROJECT TO GO INTO the places are dimmed and take no press; Projects still does.
    #[test]
    fn with_no_project_the_places_are_dimmed() {
        let page = Dock { current: Item::Projects, places: false, ground: crate::theme::TOKENS.color.cell };
        assert!(click(page, Item::Place(Place::Build)).is_empty());
        let page = Dock { current: Item::Projects, places: true, ground: crate::theme::TOKENS.color.cell };
        assert_eq!(click(page, Item::Place(Place::Verify)), [Item::Place(Place::Verify)]);
    }

    #[test]
    fn the_items_stand_at_the_left_and_the_island_has_the_line_between_them_and_undo() {
        let ctx = egui::Context::default();
        let work = Rect::from_min_max(pos2(240.0, 0.0), pos2(1440.0, 900.0));
        ctx.run_ui(egui::RawInput { screen_rect: Some(work), ..Default::default() }, |ui| {
            let s = slots(ui, work, Item::Place(Place::Build));
            let (first, last) = (s[0].1, s[3].1);
            assert!(first.left() > work.left() && last.right() < work.center().x, "at the left: {first:?} {last:?}");
            assert!(s[2].1.width() > s[1].1.width(), "the pill holds its name too");
            assert!(first.bottom() < work.bottom());
            let lane = lane(ui, work, Item::Place(Place::Build), true);
            let [(_, undo), _] = history_slots(work);
            assert!(lane.min > last.right() && lane.max < undo.left(), "between the items and Undo: {lane:?}");
            assert!((lane.center() - work.center().x).abs() < 0.5, "centred in the column: {lane:?}");
            assert!(lane.span() >= crate::theme::TOKENS.island.width / 2.0, "room for the island at 1440: {lane:?}");
            let island = island_top(work);
            assert!(island >= top(work) && island + crate::theme::TOKENS.island.height <= work.bottom(), "on the band's line");
            assert!((island + crate::theme::TOKENS.island.height / 2.0 - first.center().y).abs() < 0.5, "one line");
        })
        .drop_without_applying_deltas();
    }

    /// Presses Undo or Redo over a few frames, either of them able or not, and says what was pressed.
    fn press_history(which: History, can_undo: bool, can_redo: bool) -> Vec<History> {
        let ctx = egui::Context::default();
        let work = Rect::from_min_size(pos2(260.0, 0.0), vec2(1200.0, 900.0));
        let at = history_slots(work).into_iter().find(|(h, _)| *h == which).map(|(_, r)| r.center()).unwrap_or_default();
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = Vec::new();
        for events in [vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
            let input =
                egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1460.0, 900.0))), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| out.extend(history(ui, work, can_undo, can_redo, "⌘Z", "⇧⌘Z"))).drop_without_applying_deltas();
        }
        out
    }

    #[test]
    fn undo_and_redo_stand_at_the_bands_right_end_and_a_dimmed_one_takes_no_press() {
        let work = Rect::from_min_size(pos2(260.0, 0.0), vec2(1200.0, 900.0));
        let [(_, undo), (_, redo)] = history_slots(work);
        assert!(redo.right() < work.right() && redo.left() > undo.right(), "side by side at the right: {undo:?} {redo:?}");
        assert!(undo.bottom() < work.bottom() && undo.left() > work.center().x, "in the band's right half");
        assert_eq!(press_history(History::Undo, true, false), [History::Undo]);
        assert!(press_history(History::Redo, true, false).is_empty(), "nothing to redo");
        assert_eq!(press_history(History::Redo, true, true), [History::Redo]);
    }
}
