//! The sidebar's frame and head: one column from the window's left edge, in the rail's ground, with
//! the window's traffic lights and the panel toggle in its first row, then the project's name,
//! then the place's own list (the project's folders and plasmids, Build's builds, Verify's runs),
//! and at its foot the place's actions as rows (glyph and words).
//!
//! Which of Bios you are in is not said here: the dock at the foot of the work column says it
//! (`dock.rs`, the v1 redesign, 2026-12-10). The sidebar is just the project you are in. Its name
//! opens a menu of the projects opened lately, so you can switch without going through Projects,
//! with All projects… and Rename under them.
//!
//! A deliberate departure from the web app (Max, 2026-11-22 and 23), modelled on the Claude desktop
//! app's sidebar. The toggle in the first row puts the panel away, and stays in the head band
//! while it is away.

use egui::{Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::icon::{self, Node};
use crate::rail_menu::{Item, Menu, Shown};
use crate::session_nav::clip;
use crate::theme::{self, Weight};
use crate::{app_layout, lucide};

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
    pub fn icon(self) -> &'static [Node] {
        match self {
            Place::Edit => lucide::PEN_LINE,
            Place::Build => lucide::BLOCKS,
            Place::Verify => lucide::CIRCLE_CHECK,
        }
    }

    /// The tooltip, with its chord as the web's keymap has it (keys/commands.ts: `Mod+Alt+1`…).
    pub fn tip(self) -> &'static str {
        match self {
            Place::Edit => "Edit (⌥⌘1)",
            Place::Build => "Build (⌥⌘2)",
            Place::Verify => "Verify (⌥⌘3)",
        }
    }
}

/// One of the foot's actions: a glyph, what it does, and whether it is what the list shows now
/// (Recently deleted, while the deleted plasmids fill the list).
#[derive(Clone, Copy, Debug)]
pub struct Act<'a> {
    pub glyph: &'a [Node],
    pub label: &'a str,
    pub active: bool,
}

/// A project in the name's menu.
#[derive(Clone, Copy, Debug)]
pub struct Recent<'a> {
    pub name: &'a str,
    /// The project open now, which the menu checks.
    pub current: bool,
}

/// What the head shows.
pub struct Head<'a> {
    pub project: &'a str,
    /// The projects opened lately, the latest first, for the name's menu.
    pub recents: &'a [Recent<'a>],
    /// The actions at the sidebar's foot, top to bottom.
    pub foot: &'a [Act<'a>],
}

/// What the head keeps between frames: the project's name while it is being retyped, and the
/// name's menu while it is open.
#[derive(Default)]
pub struct HeadState {
    naming: Option<(String, bool)>,
    menu: Option<Menu<NamePick>>,
}

impl HeadState {
    /// The name's menu is open.
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// Opens the name's menu in the sidebar `rect`, as a click on the name does.
    pub fn open_menu(&mut self, rect: Rect, recents: &[Recent<'_>]) {
        self.menu = Some(Menu::new(menu_at(rect), name_menu(recents)));
    }
}

/// The name's slot in the sidebar `rect`: the line under the head band, inset as a row is.
fn name_slot(rect: Rect) -> Rect {
    let top = rect.top() + theme::TOKENS.size.head_h + theme::TOKENS.space.xs;
    Rect::from_min_max(
        pos2(rect.left() + theme::TOKENS.space.xs, top + theme::TOKENS.space.xxs),
        pos2(rect.right() - theme::TOKENS.space.xs, top + NAME_H - theme::TOKENS.space.xxs),
    )
}

/// Where the name's menu hangs: just under the name, from its left edge.
fn menu_at(rect: Rect) -> Pos2 {
    let slot = name_slot(rect);
    pos2(slot.left(), slot.bottom() + theme::TOKENS.space.xxs)
}

/// What the name's menu offers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NamePick {
    Project(usize),
    All,
    Rename,
}

/// What was pressed in the head.
#[derive(Clone, Debug, PartialEq)]
pub enum Pressed {
    /// The toggle in the first row: put the panel away (View > Hide Panel).
    TogglePanel,
    /// The action at this index of `Head::foot`, and the row it was pressed in, for a menu to
    /// open over.
    Act(usize, Rect),
    /// The project's name was retyped to this.
    Rename(String),
    /// The project at this index of `Head::recents` was picked from the name's menu.
    Open(usize),
    /// All projects… in the name's menu.
    AllProjects,
}

/// Where the toggle's centre sits from the window's left edge: just after the traffic lights,
/// which run from 19 to 71, with room to breathe as the Claude app leaves.
///
/// Only a Mac puts the window's buttons inside the head. Windows draws its own title bar above
/// it, so there is nothing to clear there and the 100pt would be an empty gutter down the left of
/// every window.
const TOGGLE_X: f32 = if cfg!(target_os = "macos") { 100.0 } else { 16.0 };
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

/// Where the foot's `count` actions start, in a sidebar whose bottom is `bottom`.
pub fn foot_top(bottom: f32, count: usize) -> f32 {
    bottom - theme::TOKENS.space.md - count as f32 * ROW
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

/// Draws the head in the top of the sidebar `rect` and its actions at the foot, and says where
/// the place's own list goes between them, and what was pressed.
///
/// THE CLAUDE APP'S SIDEBAR, READ FOR BIOS (Max, 2026-12-02: "look how simple this is"): the
/// first row holds the window's buttons and the toggle; then the project's name, the one title in
/// the column; then the list. The v1 redesign (2026-12-10) took the places to the dock and "All
/// projects" and "Search" out (the dock and the island do those jobs), and put New and Recently
/// deleted at the foot.
pub fn head(ui: &mut egui::Ui, rect: Rect, head: &Head<'_>, state: &mut HeadState) -> (Rect, Option<Pressed>) {
    let painter = ui.painter().with_clip_rect(rect);
    let mut pressed = None;
    if toggle(ui, rect.left(), rect.top(), false) {
        pressed = Some(Pressed::TogglePanel);
    }
    // The project's name, in the place's words' column. A click opens its menu: the projects
    // opened lately, All projects…, and Rename, which retypes it in place.
    let slot = name_slot(rect);
    let top = slot.bottom() + theme::TOKENS.space.xxs;
    let name_left = slot.left() + theme::TOKENS.sidebar.glyph_x;
    let name_font = theme::sans_weight(theme::TOKENS.sidebar.title, Weight::Bold);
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
        if (response.hovered() || state.menu.is_some()) && named {
            painter.rect_filled(slot, radius(), theme::TOKENS.color.row_hover);
        }
        if response.hovered() && named {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let room = (slot.right() - theme::TOKENS.space.md - name_left).max(0.0);
        let (shown, font, ink) = if named {
            (clip(ui, head.project, &name_font, room), name_font, theme::TOKENS.color.ink)
        } else {
            ("Untitled project".to_string(), theme::sans(theme::TOKENS.sidebar.title), theme::TOKENS.color.muted)
        };
        painter.text(pos2(name_left, slot.center().y), Align2::LEFT_CENTER, shown, font, ink);
        if named && response.on_hover_text("Switch project or rename").clicked() && state.menu.is_none() {
            state.open_menu(rect, head.recents);
        }
    }
    if let Some(menu) = state.menu.as_mut() {
        match menu.show(ui) {
            Shown::StillOpen => {}
            Shown::Closed => state.menu = None,
            Shown::Picked(pick) => {
                state.menu = None;
                match pick {
                    NamePick::Project(i) => {
                        if head.recents.get(i).is_some_and(|r| !r.current) {
                            pressed = Some(Pressed::Open(i));
                        }
                    }
                    NamePick::All => pressed = Some(Pressed::AllProjects),
                    NamePick::Rename => state.naming = Some((head.project.to_string(), false)),
                }
            }
        }
    }

    // The actions at the foot, a row each: the glyph and what it does.
    let foot = foot_top(rect.bottom(), head.foot.len());
    for (i, act) in head.foot.iter().enumerate() {
        let row = Rect::from_min_size(pos2(rect.left() + theme::TOKENS.space.xs, foot + i as f32 * ROW + 1.0), vec2(rect.width() - 8.0, ROW - 2.0));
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

    let list = Rect::from_min_max(pos2(rect.left(), top + theme::TOKENS.space.md), pos2(rect.right(), foot - theme::TOKENS.space.xs));
    (list, pressed)
}

/// The name's menu: the projects opened lately with the one open now checked, All projects…, and
/// under a rule, Rename.
fn name_menu(recents: &[Recent<'_>]) -> Vec<Vec<Item<NamePick>>> {
    let mut projects: Vec<Item<NamePick>> =
        recents.iter().enumerate().map(|(i, r)| Item::new(r.name, NamePick::Project(i)).checked(r.current)).collect();
    projects.push(Item::new("All projects\u{2026}", NamePick::All));
    vec![projects, vec![Item::new("Rename", NamePick::Rename)]]
}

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

    use super::{Act, Head, HeadState, Pressed, Recent, TOGGLE_X, head};

    /// Clicks at each of `at` in turn, over a few frames each, in the head of a sidebar `width`
    /// wide, and says what was pressed and where the list is.
    fn clicks_in(width: f32, at: &[Pos2]) -> (Vec<Pressed>, Rect) {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0));
        let mut out = Vec::new();
        let mut state = HeadState::default();
        let mut list = Rect::NOTHING;
        for &at in at {
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![], vec![]] {
                let input = egui::RawInput { events, screen_rect: Some(rect), ..egui::RawInput::default() };
                ctx.run_ui(input, |ui| {
                    let foot = [
                        Act { glyph: crate::lucide::PLUS, label: "New", active: false },
                        Act { glyph: crate::lucide::TRASH_2, label: "Recently deleted", active: false },
                    ];
                    let recents = [Recent { name: "Reporter plasmids", current: true }, Recent { name: "Golden Gate parts", current: false }];
                    let (l, pressed) = head(ui, rect, &Head { project: "Reporter plasmids", recents: &recents, foot: &foot }, &mut state);
                    list = l;
                    out.extend(pressed);
                })
                .drop_without_applying_deltas();
            }
        }
        (out, list)
    }

    fn click(at: Pos2) -> Vec<Pressed> {
        clicks_in(232.0, &[at]).0
    }

    /// Where the name's line is: the band, 4 of air, the 36 of the name.
    const NAME_Y: f32 = crate::theme::TOKENS.size.head_h + 4.0 + 18.0;
    /// The middle of the foot's first and second rows, in a sidebar 900 high: 8 of air under them.
    const FIRST_ACT_Y: f32 = 900.0 - 8.0 - 2.0 * 34.0 + 17.0;

    #[test]
    fn the_first_row_holds_the_toggle_clear_of_the_window_s_own_buttons() {
        assert_eq!(click(pos2(TOGGLE_X, 19.0)), [Pressed::TogglePanel]);
        if cfg!(target_os = "macos") {
            assert!(click(pos2(45.0, 19.0)).is_empty());
        }
    }

    /// THE PLACES ARE NOT IN THE HEAD ANY MORE (the v1 redesign): the dock holds them, and the
    /// band's right end presses nothing.
    #[test]
    fn the_head_band_holds_no_places() {
        assert!(click(pos2(200.0, 19.0)).is_empty());
    }

    /// NEW AND RECENTLY DELETED STAND AT THE FOOT, New above, and the list fills what is between
    /// the name and them.
    #[test]
    fn the_actions_stand_at_the_foot_and_the_list_between() {
        assert!(matches!(click(pos2(150.0, FIRST_ACT_Y)).as_slice(), [Pressed::Act(0, _)]));
        assert!(matches!(click(pos2(150.0, FIRST_ACT_Y + 34.0)).as_slice(), [Pressed::Act(1, _)]));
        let (_, list) = clicks_in(232.0, &[pos2(0.0, 300.0)]);
        assert!(list.top() > NAME_Y + 18.0, "the list starts under the name");
        assert!(list.bottom() < FIRST_ACT_Y - 17.0, "and ends over the foot");
    }

    /// THE NAME OPENS A MENU of the projects opened lately: the one open now does nothing, another
    /// opens, All projects… leaves, and Rename retypes the name in place.
    #[test]
    fn the_name_opens_the_recent_projects_and_rename() {
        // The menu hangs 2 under the name's slot (which ends 2 over the line's foot), its rows 28
        // high from 4 of margin and its 1-point edge.
        let name = pos2(60.0, NAME_Y);
        let row = |n: f32| pos2(60.0, NAME_Y + 18.0 + 1.0 + 4.0 + 14.0 + n * 28.0);
        assert!(click(name).is_empty(), "the menu opens; nothing is pressed yet");
        assert!(clicks_in(232.0, &[name, row(0.0)]).0.is_empty(), "the project open now");
        assert_eq!(clicks_in(232.0, &[name, row(1.0)]).0, [Pressed::Open(1)]);
        assert_eq!(clicks_in(232.0, &[name, row(2.0)]).0, [Pressed::AllProjects]);
    }
}
