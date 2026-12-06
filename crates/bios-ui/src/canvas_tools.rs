//! The tool row, `.canvas-tools`: Back and Forward, the view, and the panels, white pills in the
//! top right corner of the sequence, always there (Max, 2026-12-05). The foot of the pane is kept
//! for what is being made or searched for: the row used to stand there, and Find, taking its place,
//! took the view and Back with it.
//!
//! Native keeps only what changes what you EDIT down here (Max, 2026-11-25). The map's style and
//! the layers moved to the map's own top right corner (`map_tools`), because they change what you
//! SEE. The view trio stays: it is how the map comes back when the sequence has the pane. Ported from Bios `editor/HistoryControls.tsx` (60-123), `editor/MapControls.tsx`
//! (139-207) and `styles.css` (`.canvas-tools`, its `::before`, the `--tools-floor` rule and the
//! segment rules, lines 5659-5826; the greyed arrows, 9866-9882).
//!
//! The web's tooltips are its own ink pill after two seconds; here they are egui's.

use bios_layout::pane::{Focus, TOOLS_H};
use egui::{Pos2, Rect, Ui, pos2, vec2};

use crate::lucide;
use crate::primitives::{Face, Material, Segment, group, group_width};
use crate::side_panel::Side;
use crate::theme;

/// The side panels a button in the row opens. Only ever one is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// "What's shown on the map": the layer toggles. Its button is in the map's corner
    /// (`map_tools`), not in this row; it stays a panel so `--panel layers` can open it.
    Layers,
    /// The scissors: which cut sites are drawn.
    Enzymes,
    /// "Features & annotations": the Contents side panel.
    Contents,
}

/// What a press in the row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Back,
    Forward,
    Focus(Focus),
    Panel(Panel),
}

/// What the row shows.
#[derive(Clone, Debug)]
pub struct Tools {
    pub can_undo: bool,
    pub can_redo: bool,
    pub focus: Focus,
    /// The popover whose button is lit.
    pub open: Option<Panel>,
    /// The side panel open on the pane's right, which lights its button too.
    pub side: Option<crate::side_panel::Side>,
}

/// The icon size every button in the row draws at (`size={15}`).
const ICON: f32 = 15.0;
/// Between the history group and the map's controls, and between the map's own groups.
const GAP_OUTER: f32 = theme::TOKENS.space.tool_group_gap;
const GAP_INNER: f32 = theme::TOKENS.space.sm;

/// Where the row put the panels' buttons, for a popover to hang from.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub enzymes: Rect,
    pub contents: Rect,
    /// The whole row.
    pub row: Rect,
}

type Groups<'a> = ([Segment<'a>; 2], [Segment<'a>; 3], [Segment<'a>; 2]);

fn groups(tools: &Tools) -> Groups<'static> {
    let history = [
        Segment { face: Face::Icon(lucide::UNDO_2, ICON), active: false, enabled: tools.can_undo, tip: "Back (⌘Z)" },
        Segment { face: Face::Icon(lucide::REDO_2, ICON), active: false, enabled: tools.can_redo, tip: "Forward (⌘⇧Z)" },
    ];
    let views = [
        Segment { face: Face::Icon(lucide::SQUARE, ICON), active: tools.focus == Focus::Map, enabled: true, tip: "Map only" },
        Segment { face: Face::Icon(lucide::ROWS_2, ICON), active: tools.focus == Focus::Split, enabled: true, tip: "Map and sequence" },
        Segment { face: Face::Icon(lucide::ALIGN_JUSTIFY, ICON), active: tools.focus == Focus::Sequence, enabled: true, tip: "Sequence only" },
    ];
    let panels = [
        Segment {
            face: Face::Icon(lucide::SCISSORS, ICON),
            active: tools.open == Some(Panel::Enzymes) || tools.side == Some(Side::Enzymes),
            enabled: true,
            tip: "Restriction enzymes",
        },
        Segment { face: Face::Icon(lucide::TAGS, ICON), active: tools.side == Some(Side::Contents), enabled: true, tip: "Features & annotations" },
    ];
    (history, views, panels)
}

fn widths(ui: &Ui, (history, views, panels): &Groups) -> [f32; 3] {
    [group_width(ui, history, false), group_width(ui, views, true), group_width(ui, panels, true)]
}

/// The row's width, for whoever has to make room for it.
pub fn width(ui: &Ui, tools: &Tools) -> f32 {
    widths(ui, &groups(tools)).iter().sum::<f32>() + GAP_OUTER + GAP_INNER
}

/// Draws the row with its top right corner at `corner`.
pub fn show(ui: &mut Ui, corner: Pos2, tools: &Tools) -> (Option<Action>, Placed) {
    let all = groups(tools);
    let widths = widths(ui, &all);
    let (history, views, panels) = all;
    let total: f32 = widths.iter().sum::<f32>() + GAP_OUTER + GAP_INNER;
    let top = corner.y.round();
    let mut x = (corner.x - total).round();
    let row = Rect::from_min_size(pos2(x, top), vec2(total, TOOLS_H as f32));
    let mut action = None;
    if let Some(i) = group(ui, pos2(x, top), &history, Material::Float, false) {
        action = Some(if i == 0 { Action::Back } else { Action::Forward });
    }
    x += widths[0] + GAP_OUTER;
    if let Some(i) = group(ui, pos2(x, top), &views, Material::Float, true) {
        action = [Focus::Map, Focus::Split, Focus::Sequence].get(i).map(|f| Action::Focus(*f));
    }
    x += widths[1] + GAP_INNER;
    if let Some(i) = group(ui, pos2(x, top), &panels, Material::Float, true) {
        action = [Panel::Enzymes, Panel::Contents].get(i).map(|p| Action::Panel(*p));
    }
    // 1px ring + 2px padding, then 30-wide segments 1px apart.
    let seg = |i: f32| Rect::from_min_size(pos2(x + 3.0 + i * 31.0, top + 2.0), vec2(30.0, 30.0));
    (action, Placed { enzymes: seg(0.0), contents: seg(1.0), row })
}
