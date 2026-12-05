//! The sidebar's frame and head: one column from the window's left edge, in the rail's ground, with
//! the window's traffic lights, the panel toggle and the places in its first row, then the
//! project's name, then its actions as rows (glyph and words). The place's own list (the
//! project's folders and plasmids, or Verify's verifications) fills the rest.
//!
//! The places are not rows here: they are one small group of icons at the first row's right end
//! ([`head`]) — and, while the sidebar is away, at the head band's left end, right of the toggle
//! ([`places`]).
//!
//! A deliberate departure from the web app (Max, 2026-11-22 and 23), modelled on the Claude desktop
//! app's sidebar: the web's separate places strip (`layout/PlaceStrip.tsx`, `layout/placeStrip.css`)
//! is gone, and the "‹ All projects" row became a small "← Projects" link. The toggle in the first
//! row puts the panel away, and stays reachable in the tab strip's left end while it is away.

use egui::{Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::icon::{self, Node};
use crate::primitives::{Face, Material, Segment};
use crate::session_nav::clip;
use crate::theme::{self, Weight};
use crate::{app_layout, lucide, primitives};

/// The three places (`MODES` in mode.tsx; Run is gated off there and has no counterpart here).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    #[default]
    Edit,
    Build,
    Verify,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::Edit, Place::Build, Place::Verify];

    pub fn label(self) -> &'static str {
        match self {
            Place::Edit => "Edit",
            Place::Build => "Build",
            Place::Verify => "Verify",
        }
    }

    /// `--place-edit` / `--place-build` / `--place-verify`.
    pub fn color(self) -> Color32 {
        match self {
            Place::Edit => theme::TOKENS.color.place_edit,
            Place::Build => theme::TOKENS.color.place_build,
            Place::Verify => theme::TOKENS.color.place_verify,
        }
    }

    /// The glyph each place goes by, as the web's strip has them (`layout/PlaceStrip.tsx`).
    fn icon(self) -> &'static [Node] {
        match self {
            Place::Edit => lucide::PEN_LINE,
            Place::Build => lucide::BLOCKS,
            Place::Verify => lucide::CIRCLE_CHECK,
        }
    }

    /// The tooltip, with its chord as the web's keymap has it (keys/commands.ts: `Mod+Alt+1`…).
    fn tip(self) -> &'static str {
        match self {
            Place::Edit => "Edit (⌥⌘1)",
            Place::Build => "Build (⌥⌘2)",
            Place::Verify => "Verify (⌥⌘3)",
        }
    }
}

/// One of the head's actions: a glyph, what it does, and whether it is what the list shows now
/// (Recently deleted, while the deleted plasmids fill the list).
#[derive(Clone, Copy, Debug)]
pub struct Act<'a> {
    pub glyph: &'a [Node],
    pub label: &'a str,
    pub active: bool,
}

/// What the head shows.
pub struct Head<'a> {
    pub project: &'a str,
    /// Which place the window is in, for the group in the first row.
    pub place: Place,
    /// The actions under the project's name, top to bottom.
    pub acts: &'a [Act<'a>],
}

/// What the head keeps between frames: the project's name while it is being retyped.
#[derive(Default)]
pub struct HeadState {
    naming: Option<(String, bool)>,
}

/// What was pressed in the head.
#[derive(Clone, Debug, PartialEq)]
pub enum Pressed {
    /// The toggle in the first row: put the panel away (View > Hide Panel).
    TogglePanel,
    /// One of the places in the first row: go there.
    Go(Place),
    /// The action at this index of `Head::acts`, and the row it was pressed in, for a menu to
    /// open under.
    Act(usize, Rect),
    /// The project's name was retyped to this.
    Rename(String),
}

/// Where the toggle's centre sits from the window's left edge: just after the traffic lights,
/// which run from 19 to 71, with room to breathe as the Claude app leaves.
///
/// Only a Mac puts the window's buttons inside the head. Windows draws its own title bar above
/// it, so there is nothing to clear there and the 100pt would be an empty gutter down the left of
/// every window.
const TOGGLE_X: f32 = if cfg!(target_os = "macos") { 100.0 } else { 16.0 };
/// The places' own line, under the first row, for a sidebar dragged too narrow to hold them
/// beside the toggle.
const PLACES_H: f32 = 40.0;
/// The project's name line; the projects page's wordmark stands on the same one.
pub const NAME_H: f32 = 36.0;
/// A row's slot, the row and its 1px margin above and below, as a plasmid row.
const ROW: f32 = theme::TOKENS.sidebar.row;
/// How far right the toggle reaches, from the window's left edge, so what follows it in the head
/// can start clear of it.
pub const TOGGLE_END: f32 = TOGGLE_X + 12.0;

fn radius() -> CornerRadius {
    CornerRadius::same(theme::TOKENS.radius.sm as u8)
}

/// Draws the sidebar's ground in `rect`, before anything else in it.
pub fn ground(ui: &egui::Ui, rect: Rect) {
    ui.painter().with_clip_rect(rect).rect_filled(rect, 0.0, theme::TOKENS.color.rail_ground);
}

/// The panel toggle, centred in the head band whose top is `top`, measured from the window's left
/// edge `left`. `hidden` picks the glyph: open while the panel is away, close while it is shown.
pub fn toggle(ui: &mut egui::Ui, left: f32, top: f32, hidden: bool) -> bool {
    let at = Pos2::new(left + TOGGLE_X, top + theme::TOKENS.size.head_h / 2.0);
    let r = Rect::from_center_size(at, vec2(24.0, 24.0));
    let response = ui.interact(r, ui.scope_id().with("sidebar-toggle"), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter().rect_filled(r, radius(), theme::alpha(theme::TOKENS.color.ink, 0.06));
    }
    let glyph = if hidden { lucide::PANEL_LEFT_OPEN } else { lucide::PANEL_LEFT_CLOSE };
    icon::paint(ui.painter(), at, 16.0, glyph, if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted });
    let tip = if hidden { "Show panel (⌘⇧\\)" } else { "Hide panel (⌘⇧\\)" };
    response.on_hover_text(tip).clicked()
}

/// Draws the head in the top of the sidebar `rect` and says where the place's own list starts,
/// and what was pressed.
///
/// THE CLAUDE APP'S SIDEBAR, READ FOR BIOS (Max, 2026-12-02: "look how simple this is"): the
/// first row holds the window's buttons, the toggle and the places; then the project's name, the
/// one title in the column, which a click retypes; then the actions as plain rows of a glyph and
/// words (All projects, Search, New, Recently deleted in Edit). "← Projects" was a row of its own
/// over the name and the places a line of their own; the way out is one of the actions now, and
/// the places stand in the first row whenever the sidebar is wide enough to hold them there.
pub fn head(ui: &mut egui::Ui, rect: Rect, head: &Head<'_>, state: &mut HeadState) -> (f32, Option<Pressed>) {
    let painter = ui.painter().with_clip_rect(rect);
    let mut pressed = None;
    if toggle(ui, rect.left(), rect.top(), false) {
        pressed = Some(Pressed::TogglePanel);
    }

    // The places at the first row's right end, clear of the toggle; on a sidebar dragged too
    // narrow for that, on a line of their own under it, where they stood before.
    let segments = place_segments(head.place);
    let width = primitives::group_small_square_width(ui, &segments);
    let band = theme::TOKENS.size.head_h;
    let in_band = rect.right() - theme::TOKENS.space.md - width >= rect.left() + TOGGLE_END + theme::TOKENS.space.md;
    let (pill_at, mut top) = if in_band {
        (pos2(rect.right() - theme::TOKENS.space.md - width, rect.top() + (band - SMALL_GROUP_H) / 2.0), rect.top() + band)
    } else {
        (pos2(rect.left() + theme::TOKENS.space.md, rect.top() + band + (PLACES_H - SMALL_GROUP_H) / 2.0), rect.top() + band + PLACES_H)
    };
    if let Some(place) = pill(ui, pill_at, head.place) {
        pressed = Some(Pressed::Go(place));
    }

    // The project's name, in the place's words' column. A click retypes it, as a plasmid's name
    // is retyped in its row; Enter or clicking away keeps it, Escape lets it go.
    let name_row = Rect::from_min_size(pos2(rect.left(), top + theme::TOKENS.space.xs), vec2(rect.width(), NAME_H));
    top = name_row.bottom();
    let slot = Rect::from_min_max(
        pos2(rect.left() + theme::TOKENS.space.xs, name_row.top() + theme::TOKENS.space.xxs),
        pos2(rect.right() - theme::TOKENS.space.xs, name_row.bottom() - theme::TOKENS.space.xxs),
    );
    let name_left = slot.left() + theme::TOKENS.sidebar.glyph_x;
    let name_font = theme::sans_weight(theme::TOKENS.sidebar.title, Weight::Semibold);
    if let Some((text, focused)) = state.naming.as_mut() {
        painter.rect_filled(slot, radius(), theme::TOKENS.color.cell);
        painter.rect_stroke(slot, radius(), Stroke::new(1.0, theme::TOKENS.color.hairline_strong), egui::StrokeKind::Inside);
        let field = Rect::from_min_max(pos2(name_left, slot.center().y - 11.0), pos2(slot.right() - theme::TOKENS.space.md, slot.center().y + 11.0));
        let edit = egui::TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(name_font.clone())
            .text_color(theme::TOKENS.color.ink)
            .desired_width(field.width());
        let response = ui.put(field, edit);
        if !*focused {
            response.request_focus();
            *focused = true;
        }
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && (response.has_focus() || response.lost_focus());
        if escaped {
            state.naming = None;
        } else if response.lost_focus() {
            let typed = text.trim().to_string();
            state.naming = None;
            if !typed.is_empty() && typed != head.project {
                pressed = Some(Pressed::Rename(typed));
            }
        }
    } else {
        let response = ui.interact(slot, ui.scope_id().with("sidebar-name"), Sense::click());
        let named = !head.project.is_empty();
        if response.hovered() && named {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
            painter.rect_filled(slot, radius(), theme::TOKENS.color.row_hover);
        }
        let room = (slot.right() - theme::TOKENS.space.md - name_left).max(0.0);
        let (shown, font, ink) = if named {
            (clip(ui, head.project, &name_font, room), name_font, theme::TOKENS.color.ink)
        } else {
            ("Untitled project".to_string(), theme::sans(theme::TOKENS.sidebar.title), theme::TOKENS.color.muted)
        };
        painter.text(pos2(name_left, slot.center().y), Align2::LEFT_CENTER, shown, font, ink);
        if named && response.on_hover_text(format!("{} · click to rename", head.project)).clicked() {
            state.naming = Some((head.project.to_string(), false));
        }
    }

    // The actions, a row each: the glyph and what it does.
    top += theme::TOKENS.space.xs;
    for (i, act) in head.acts.iter().enumerate() {
        let row = Rect::from_min_size(pos2(rect.left() + theme::TOKENS.space.xs, top + 1.0), vec2(rect.width() - 8.0, ROW - 2.0));
        top += ROW;
        let response = ui.interact(row, ui.scope_id().with(("sidebar-act", i)), Sense::click());
        let hovered = response.hovered();
        if act.active {
            painter.rect_filled(row, radius(), theme::TOKENS.color.row_active);
        } else if hovered {
            painter.rect_filled(row, radius(), theme::TOKENS.color.row_hover);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        icon::paint(
            &painter,
            pos2(row.left() + theme::TOKENS.sidebar.glyph_x + theme::TOKENS.sidebar.icon / 2.0, row.center().y),
            theme::TOKENS.sidebar.icon,
            act.glyph,
            if hovered || act.active { theme::TOKENS.color.ink } else { theme::TOKENS.color.glyph },
        );
        painter.text(
            pos2(row.left() + theme::TOKENS.sidebar.words_x, row.center().y),
            Align2::LEFT_CENTER,
            act.label,
            theme::sans(theme::TOKENS.sidebar.text),
            theme::TOKENS.color.ink,
        );
        if response.clicked() {
            pressed = Some(Pressed::Act(i, row));
        }
    }

    (top + theme::TOKENS.space.md, pressed)
}

/// The places as one small group of icons, top-left at `at`: icons alone, as the Claude app's
/// are (Max, 2026-11-28: "the tabs should be up in the left with an icon like here in claude"),
/// each saying its name and chord on hover.
///
/// They were rows in the sidebar, under the project's name, and then words at the band's right
/// end. A row says "a thing in this project", and a place is not that — it is which of Bios you
/// are in, so it belongs with the window's own switches, which on a Mac are the traffic lights
/// and the panel toggle at the top left.
fn pill(ui: &mut egui::Ui, at: Pos2, current: Place) -> Option<Place> {
    let segments = place_segments(current);
    let pressed = primitives::group_small_square(ui, at, &segments, Material::Ghost);
    // The place you are in is where you are: pressing it again does nothing, as its row did.
    pressed.and_then(|i| Place::ALL.get(i).copied()).filter(|place| *place != current)
}

/// The same group at the head band's left end, just right of the panel toggle, for a window whose
/// sidebar is away: there is no line under the window's buttons then, and the switch that says
/// which of Bios you are in cannot go away with the project's own column.
///
/// Measured from the window's left edge `left` and the band's top `top`.
pub fn places(ui: &mut egui::Ui, left: f32, top: f32, nav_right: Option<f32>, current: Place) -> Option<Place> {
    let segments = place_segments(current);
    let width = primitives::group_small_square_width(ui, &segments);
    let at = pos2(left + PLACES_X, top + (theme::TOKENS.size.head_h - SMALL_GROUP_H) / 2.0);
    // The ground behind it, so nothing drawn in the band earlier — the sidebar's divider when the
    // group reaches past a narrow sidebar — runs through the pill: the rail's ground as far as the
    // sidebar goes, the work column's beyond it. It stops short of the band's last point, so the
    // tab strip's foot rule runs on under the group when the sidebar is away.
    let behind = Rect::from_min_max(pos2(at.x - PLACES_GAP, top), pos2(at.x + width + PLACES_GAP, top + theme::TOKENS.size.head_h - 1.0));
    let edge = nav_right.unwrap_or(behind.left()).clamp(behind.left(), behind.right());
    let painter = ui.painter();
    painter.rect_filled(Rect::from_min_max(behind.min, pos2(edge, behind.bottom())), 0.0, theme::TOKENS.color.rail_ground);
    painter.rect_filled(Rect::from_min_max(pos2(edge, behind.top()), behind.max), 0.0, theme::TOKENS.color.canvas);
    pill(ui, at, current)
}

fn place_segments(current: Place) -> Vec<Segment<'static>> {
    Place::ALL
        .iter()
        .map(|place| Segment {
            face: Face::Icon(place.icon(), theme::TOKENS.sidebar.icon),
            active: *place == current,
            enabled: true,
            tip: place.tip(),
        })
        .collect()
}

/// How far the places reach from the window's left edge, so the tabs can start clear of them when
/// the sidebar is away or dragged narrower than they are.
pub fn places_end(ui: &egui::Ui) -> f32 {
    PLACES_X + primitives::group_small_square_width(ui, &place_segments(Place::Edit))
}

/// Where the places start, from the window's left edge: clear of the toggle, which is clear of the
/// traffic lights.
const PLACES_X: f32 = TOGGLE_END + 8.0;
/// The air each side of the places, which their ground takes in.
const PLACES_GAP: f32 = theme::TOKENS.space.sm;
/// A small button group's height (`.oge-btn-group-sm`), to centre it in the band.
const SMALL_GROUP_H: f32 = 28.0;

/// The sidebar's right divider and its drag edge (`.nav-slot[data-full]::after`, `.rail-resizer`),
/// drawn last so the edge takes its clicks. Says the width it was dragged to, and whether the drag
/// is over and the width worth remembering.
pub fn edge(ui: &mut egui::Ui, rect: Rect) -> Option<(f32, bool)> {
    let painter = ui.painter().with_clip_rect(rect);
    let edge = rect.right() - 0.5;
    painter.line_segment([pos2(edge, rect.top()), pos2(edge, rect.bottom())], Stroke::new(1.0, theme::TOKENS.color.hairline_strong));
    // Clear of the head band, which moves the window.
    let grip = Rect::from_min_max(pos2(rect.right() - 9.0, rect.top() + theme::TOKENS.size.head_h), rect.max);
    let response = ui.interact(grip, ui.scope_id().with("rail-resizer"), Sense::click_and_drag());
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
        painter.line_segment([pos2(edge, rect.top()), pos2(edge, rect.bottom())], Stroke::new(1.0, theme::TOKENS.color.accent));
    }
    let width = if response.double_clicked() {
        Some((theme::TOKENS.sidebar.width, true))
    } else {
        response
            .interact_pointer_pos()
            .filter(|_| response.dragged() || response.drag_stopped())
            .map(|at| (app_layout::clamp_nav(at.x - rect.left()), response.drag_stopped()))
    };
    response.on_hover_text("Drag to resize · double-click to reset");
    width
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2, Rect, pos2, vec2};

    use super::{Act, Head, HeadState, PLACES_X, Place, Pressed, TOGGLE_X, head, places};

    /// Clicks at `at` over a few frames of the head in a sidebar `width` wide, and says what was
    /// pressed and where the list starts.
    fn click_in(width: f32, at: Pos2) -> (Vec<Pressed>, f32) {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0));
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = Vec::new();
        let mut state = HeadState::default();
        let mut list_top = 0.0;
        for events in [vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
            let input = egui::RawInput { events, screen_rect: Some(rect), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| {
                let acts = [
                    Act { glyph: crate::lucide::PLUS, label: "New", active: false },
                    Act { glyph: crate::lucide::ARROW_LEFT, label: "All projects", active: false },
                ];
                let (top, pressed) = head(ui, rect, &Head { project: "Reporter plasmids", place: Place::Edit, acts: &acts }, &mut state);
                list_top = top;
                out.extend(pressed);
            })
            .drop_without_applying_deltas();
        }
        (out, list_top)
    }

    fn click(at: Pos2) -> Vec<Pressed> {
        click_in(232.0, at).0
    }

    /// Where the name's line and the first action's row are, in a sidebar wide enough to hold
    /// the places in the first row: the band, 4 of air, the 36 of the name, 4 more.
    const NAME_Y: f32 = 38.0 + 4.0 + 18.0;
    const FIRST_ACT_Y: f32 = 38.0 + 4.0 + 36.0 + 4.0 + 17.0;

    #[test]
    fn the_first_row_holds_the_toggle_clear_of_the_window_s_own_buttons() {
        assert_eq!(click(pos2(TOGGLE_X, 19.0)), [Pressed::TogglePanel]);
        if cfg!(target_os = "macos") {
            assert!(click(pos2(45.0, 19.0)).is_empty());
        }
    }

    /// THE NAME COMES FIRST AND THE ACTIONS ARE ROWS UNDER IT (Max, 2026-12-02): there is no
    /// "← Projects" row over the name any more; "All projects" is one of the actions.
    #[test]
    fn the_name_stands_over_the_actions_and_an_action_is_a_row() {
        // A click on the name starts retyping it, which presses nothing yet.
        assert!(click(pos2(60.0, NAME_Y)).is_empty());
        assert!(matches!(click(pos2(150.0, FIRST_ACT_Y)).as_slice(), [Pressed::Act(0, _)]));
        assert!(matches!(click(pos2(150.0, FIRST_ACT_Y + 34.0)).as_slice(), [Pressed::Act(1, _)]));
        let (_, top) = click_in(232.0, pos2(0.0, 899.0));
        assert!(top >= FIRST_ACT_Y + 17.0 + 34.0, "the list starts under the actions");
    }

    /// THE PLACES STAND IN THE FIRST ROW at its right end, and on a sidebar dragged too narrow
    /// for that, on a line of their own under it, with everything under them moved down.
    #[test]
    fn the_places_stand_at_the_first_row_s_right_end_or_under_it_when_narrow() {
        let ctx = egui::Context::default();
        let mut width = 0.0;
        ctx.run_ui(egui::RawInput::default(), |ui| width = super::primitives::group_small_square_width(ui, &super::place_segments(Place::Edit)))
            .drop_without_applying_deltas();
        let left = 232.0 - 8.0 - width;
        let segment = |which: f32| pos2(left + 3.0 + which * 26.0 + 12.0, 19.0);
        assert_eq!(click(segment(1.0)), [Pressed::Go(Place::Build)]);
        assert_eq!(click(segment(2.0)), [Pressed::Go(Place::Verify)]);
        assert!(click(segment(0.0)).is_empty(), "the place you are in does nothing");

        // Just too narrow to hold them beside the toggle, which on Windows stands far further left
        // than after a Mac's window buttons, so a width that wraps on one fits on the other.
        let narrow = super::TOGGLE_END + 16.0 + width - 4.0;
        let under = |which: f32| pos2(8.0 + 3.0 + which * 26.0 + 12.0, 38.0 + 20.0);
        assert_eq!(click_in(narrow, under(1.0)).0, [Pressed::Go(Place::Build)]);
        assert!(click_in(narrow, pos2(narrow - 20.0, FIRST_ACT_Y + 40.0)).0.iter().any(|p| matches!(p, Pressed::Act(0, _))));

        // The narrowest the sidebar can be dragged still holds them in the first row, as the
        // design draws them (Max, 2026-12-03: a sidebar of 200 put them on a line of their own).
        let min = crate::theme::TOKENS.sidebar.min_width;
        let left = min - 8.0 - width;
        assert!(
            left >= super::TOGGLE_END + 8.0,
            "the places fit beside the toggle at min_width {min}: they need {}",
            super::TOGGLE_END + 16.0 + width
        );
        assert_eq!(click_in(min, pos2(left + 3.0 + 26.0 + 12.0, 19.0)).0, [Pressed::Go(Place::Build)]);
    }

    /// Presses at `at` over a few frames of the places in a head band 600 wide, and says where it
    /// asked to go.
    fn press_places(current: Place, at: Pos2) -> Vec<Place> {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 900.0));
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = Vec::new();
        for events in [vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
            let input = egui::RawInput { events, screen_rect: Some(screen), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| out.extend(places(ui, 0.0, 0.0, Some(232.0), current))).drop_without_applying_deltas();
        }
        out
    }

    /// The middle of the `which`th segment of the group, which starts 1 of border and 2 of
    /// padding in and runs 24-wide segments 2 apart.
    fn segment(which: f32) -> Pos2 {
        pos2(PLACES_X + 3.0 + which * 26.0 + 12.0, 19.0)
    }

    #[test]
    fn the_places_stand_at_the_band_s_left_end_and_the_one_you_are_in_does_nothing() {
        assert_eq!(press_places(Place::Edit, segment(1.0)), [Place::Build]);
        assert_eq!(press_places(Place::Edit, segment(2.0)), [Place::Verify]);
        assert!(press_places(Place::Build, segment(1.0)).is_empty());
        // Clear of the window's own buttons and of the toggle, which keep that end of the band.
        assert!(press_places(Place::Edit, pos2(TOGGLE_X, 19.0)).is_empty());
        // What shares the band starts after them.
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 900.0))), ..egui::RawInput::default() };
        let mut end = 0.0;
        ctx.run_ui(input, |ui| end = super::places_end(ui)).drop_without_applying_deltas();
        assert!(end > segment(2.0).x, "the places end past their last segment");
    }
}
