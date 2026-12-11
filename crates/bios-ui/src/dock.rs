//! The dock at the foot of the work column: Projects, Edit, Build and Verify, like the tabs at the
//! foot of the Claude app. The one you are in is a soft grey pill with its icon and its name; the
//! others are icons alone, each naming itself on hover.
//!
//! It replaced the Edit / Build / Verify group in the sidebar's head and the sidebar's "All
//! projects" row (the v1 redesign, 2026-12-10): which of Bios you are in is said once, at the
//! foot, wherever you are, the projects page included.

use egui::{Align2, Color32, CornerRadius, CursorIcon, Mesh, Pos2, Rect, Sense, pos2, vec2};

use crate::icon::{self, Node};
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

    fn tip(self) -> &'static str {
        match self {
            Item::Projects => "Projects",
            Item::Place(place) => place.tip(),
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

/// The top of the dock's band in the work column `work`: what is drawn above it stays clear of it.
pub fn top(work: Rect) -> f32 {
    work.bottom() - theme::TOKENS.dock.bottom - theme::TOKENS.dock.h - theme::TOKENS.dock.bottom
}

/// The top of the room kept for the island over the dock.
pub fn island_top(work: Rect) -> f32 {
    top(work) - theme::TOKENS.dock.island_room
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

/// Where each item stands, centred in `work` along its foot.
pub fn slots(ui: &egui::Ui, work: Rect, current: Item) -> Vec<(Item, Rect)> {
    let t = theme::TOKENS.dock;
    let widths: Vec<f32> = Item::ALL.iter().map(|item| if *item == current { pill_width(ui, *item) } else { t.item }).collect();
    let total = widths.iter().sum::<f32>() + t.gap * (widths.len() as f32 - 1.0);
    let y = work.bottom() - t.bottom - t.h;
    let mut x = work.center().x - total / 2.0;
    Item::ALL
        .iter()
        .zip(widths)
        .map(|(item, w)| {
            let r = Rect::from_min_size(pos2(x, y), vec2(w, t.h));
            x += w + t.gap;
            (*item, r)
        })
        .collect()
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
    for (item, r) in slots(ui, work, dock.current) {
        let active = item == dock.current;
        let enabled = active || dock.places || item == Item::Projects;
        let response = ui.interact(r, ui.scope_id().with(("dock", item.label())), if enabled { Sense::click() } else { Sense::hover() });
        let hovered = enabled && response.hovered();
        let radius = CornerRadius::same((t.h / 2.0) as u8);
        if active {
            painter.rect_filled(r, radius, theme::TOKENS.color.row_active);
            let at = Pos2::new(r.left() + t.pill_x + t.icon / 2.0, r.center().y);
            icon::paint(&painter, at, t.icon, item.glyph(), theme::TOKENS.color.ink);
            painter.text(
                pos2(r.left() + t.pill_x + t.icon + t.label_gap, r.center().y),
                Align2::LEFT_CENTER,
                item.label(),
                font(),
                theme::TOKENS.color.ink,
            );
            continue;
        }
        if hovered {
            painter.rect_filled(r, radius, theme::TOKENS.color.row_hover);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ink = if !enabled {
            theme::alpha(theme::TOKENS.color.muted, 0.4)
        } else if hovered {
            theme::TOKENS.color.ink
        } else {
            theme::TOKENS.color.glyph
        };
        icon::paint(&painter, r.center(), t.icon, item.glyph(), ink);
        let response = response.on_hover_text(if enabled { item.tip() } else { NO_PROJECT });
        if enabled && response.clicked() {
            pressed = Some(item);
        }
    }
    pressed
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2, Rect, pos2, vec2};

    use super::{Dock, Item, show, slots};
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
    fn the_dock_is_centred_in_the_work_column_and_the_one_you_are_in_is_wider() {
        let ctx = egui::Context::default();
        let work = Rect::from_min_max(pos2(240.0, 0.0), pos2(1440.0, 900.0));
        ctx.run_ui(egui::RawInput { screen_rect: Some(work), ..Default::default() }, |ui| {
            let s = slots(ui, work, Item::Place(Place::Build));
            let (first, last) = (s[0].1, s[3].1);
            assert!(((first.left() + last.right()) / 2.0 - work.center().x).abs() < 0.5);
            assert!(s[2].1.width() > s[1].1.width(), "the pill holds its name too");
            assert!(first.bottom() < work.bottom());
        })
        .drop_without_applying_deltas();
    }
}
