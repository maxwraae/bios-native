//! Build's panel: the project's builds, each with the constructs it makes under it.
//!
//! WHAT A PLACE'S COLUMN HOLDS IS WHAT THAT PLACE IS FOR (Max, 2026-11-28). Edit's column is the
//! project's plasmids, because Edit is where you make them. Build's is the builds and what each
//! one MAKES — "the children are what we MAKE, they should be in the left" — and not what goes
//! into them: a build's parents, its inserts and where it opens are the build's own business and
//! stand on its page, with their lengths and their line counts, where there is room to say more
//! than a name.
//!
//! A child is in the left before it exists. The names come from the table's own first column, so
//! a build says what it makes the moment it is read; Run fills in how big each one is and whether
//! it could be checked, and freezing makes it a plasmid you can open. Nothing about the list
//! changes shape along the way.

use std::collections::BTreeSet;

use egui::{Align2, CursorIcon, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::primitives::text_width;
use crate::session_nav::{chevron_after, clip, hint};
use crate::theme::Weight;
use crate::{icon, lucide, theme};

/// One construct a build makes.
#[derive(Clone, Debug, PartialEq)]
pub struct NavChild {
    pub name: String,
    /// How long it comes out, once the build has been run.
    pub bp: Option<usize>,
    /// Everything that could be checked about it passed. `None` before it has been worked out.
    pub ok: Option<bool>,
    /// It has been written down and is a plasmid of its own now.
    pub made: bool,
}

/// One build in the project: a job folder, or one of the ported console's build folders.
#[derive(Clone, Debug, PartialEq)]
pub struct NavBuild {
    /// The folder's path in the project.
    pub folder: String,
    pub name: String,
    /// A job (a table of combinations) rather than a one-backbone build folder.
    pub job: bool,
    /// What it makes. Only the build whose page is open knows its own: reading a table and
    /// resolving every line of it is a job's worth of work, and no column is worth that for a
    /// build nobody has pressed.
    pub children: Vec<NavChild>,
}

/// What is on screen, for the lit row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavOpen {
    Nothing,
    Build(String),
    Child { folder: String, name: String },
}

/// What the person chose in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavChosen {
    Build(String),
    Child { folder: String, name: String },
}

/// One row of the column: a build, or the `j`th child of the `i`th build.
enum Row {
    Build(usize),
    Child(usize, usize),
}

/// The panel's state: which builds are shut.
#[derive(Default)]
pub struct BuildNav {
    shut: BTreeSet<String>,
}

/// One row's slot, the same as Edit's, so a build and a plasmid read as rows of one list.
const ROW: f32 = theme::TOKENS.sidebar.row;
const INDENT: f32 = theme::TOKENS.space.tree_indent;
/// Where a row's glyph sits, from the row's left edge at its depth.
const GLYPH_AT: f32 = theme::TOKENS.sidebar.glyph_x + theme::TOKENS.sidebar.icon / 2.0;

impl BuildNav {
    /// Draws the list in `rect`, under the sidebar's head, which holds the project's name, the
    /// way out and the new build.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, builds: &[NavBuild], open: &NavOpen) -> Vec<NavChosen> {
        let mut out = Vec::new();
        // THE COLUMN IS LAID OUT BY THE ROWS ON SCREEN. A build of ten thousand children is a
        // list of ten thousand, and allocating and hit-testing every one of them each frame is
        // the cost the page's own list was written to avoid. Every row here is one height, so
        // the headers and the children go through one virtual list together.
        let rows = self.rows(builds);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            if builds.is_empty() {
                // Named after the button above it, which is not a + and never was.
                hint(ui, "No builds yet. Press New build to start one.");
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("build-nav").show_rows(ui, ROW, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for row in &rows[range] {
                    match row {
                        Row::Build(i) => self.build(ui, &builds[*i], open, &mut out),
                        Row::Child(i, j) => self.child(ui, &builds[*i], &builds[*i].children[*j], open, &mut out),
                    }
                }
            });
        });
        out
    }

    /// Every row the column would draw, in order: each build, and the children of the ones that
    /// are open. Indices rather than references, so the list can be built before the closure
    /// that draws it borrows `self`.
    fn rows(&self, builds: &[NavBuild]) -> Vec<Row> {
        let mut rows = Vec::new();
        for (i, build) in builds.iter().enumerate() {
            rows.push(Row::Build(i));
            if self.is_open(build) {
                rows.extend((0..build.children.len()).map(|j| Row::Child(i, j)));
            }
        }
        rows
    }

    /// A build nobody has pressed does not know what it makes yet, so it is drawn shut: an open
    /// chevron over nothing says the build makes nothing, which is a lie about it.
    fn is_open(&self, build: &NavBuild) -> bool {
        !build.children.is_empty() && !self.shut.contains(&build.folder)
    }

    fn build(&mut self, ui: &mut Ui, build: &NavBuild, open: &NavOpen, out: &mut Vec<NavChosen>) {
        let is_open = self.is_open(build);
        let lit = *open == NavOpen::Build(build.folder.clone());
        let (row, resp) = row_rect(ui, "build");
        let painter = ui.painter().clone();
        let hovered = resp.hovered();
        crate::primitives::row_ground(&painter, row, hovered, lit);
        // The chevron sits right after the name, as a folder's does in Edit, and the glyph and the
        // name in the columns every other row of the sidebar keeps. A build that makes nothing yet
        // has nothing to open, so it has no chevron to press.
        let side = theme::TOKENS.sidebar;
        let has_children = !build.children.is_empty();
        // A job is a table of combinations and its mark says so; the console's own folder keeps
        // BUILD's blocks. Both in Build's colour, as the sections had them.
        let mark = if build.job { lucide::ROWS_2 } else { lucide::BLOCKS };
        icon::paint(&painter, pos2(row.left() + GLYPH_AT, row.center().y), side.icon, mark, theme::TOKENS.color.place_build);
        let left = row.left() + side.words_x;
        let right = row.right() - side.glyph_x - if has_children { theme::TOKENS.space.xs + side.chevron } else { 0.0 };
        let font = theme::sans_weight(side.text, if lit { Weight::Book } else { Weight::Regular });
        let shown = clip(ui, &build.name, &font, (right - left).max(0.0));
        let name_w = text_width(ui, &shown, font.clone());
        painter.text(pos2(left, row.center().y), Align2::LEFT_CENTER, shown, font, theme::TOKENS.color.ink);
        let chevron = has_children.then(|| {
            let ink = if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
            chevron_after(&painter, left + name_w, row.center().y, is_open, ink)
        });
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.on_hover_text(&build.folder).clicked() {
            let on_chevron = chevron.is_some_and(|c| ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| c.contains(p)));
            // Pressing the one you are already in only opens and shuts it, as Verify's does.
            if on_chevron || lit {
                if is_open {
                    self.shut.insert(build.folder.clone());
                } else {
                    self.shut.remove(&build.folder);
                }
            } else {
                out.push(NavChosen::Build(build.folder.clone()));
            }
        }
    }

    fn child(&mut self, ui: &mut Ui, build: &NavBuild, child: &NavChild, open: &NavOpen, out: &mut Vec<NavChosen>) {
        let lit = matches!(open, NavOpen::Child { folder, name } if *folder == build.folder && *name == child.name);
        let (row, resp) = row_rect(ui, "child");
        let painter = ui.painter().clone();
        crate::primitives::row_ground(&painter, row, resp.hovered(), lit);
        // The line down the side of a build's children, drawn by each child since the build's
        // own row no longer knows where they end — the list may start halfway down them. It hangs
        // from the middle of the build's glyph, and runs through the margins between the rows.
        let side = theme::TOKENS.sidebar;
        let margin = theme::TOKENS.space.row_margin_y;
        let line_x = (row.left() + GLYPH_AT).round() + 0.5;
        painter.line_segment(
            [pos2(line_x, row.top() - margin), pos2(line_x, row.bottom() + margin)],
            Stroke::new(1.0, theme::alpha(theme::TOKENS.color.place_build, 0.45)),
        );
        let left = row.left() + INDENT;
        // Worked out and sound, worked out and wanting a person, or not worked out yet: the
        // colour is the only thing that says which, and a child nobody has run says so by being
        // quiet rather than by claiming either.
        let (ink, tip) = match child.ok {
            Some(true) => (theme::TOKENS.color.place_verify, "planned and checked"),
            Some(false) => (theme::TOKENS.color.danger_text, "planned, and not everything about it could be checked"),
            None => (theme::alpha(theme::TOKENS.color.muted, 0.5), "not worked out yet: press Run"),
        };
        // A dot where a glyph would be, a quarter of one across.
        painter.circle_filled(pos2(left + GLYPH_AT, row.center().y), side.icon / 4.0, ink);
        let note = match (child.bp, child.made) {
            (Some(bp), true) => format!("{bp} bp ·"),
            (Some(bp), false) => format!("{bp} bp"),
            (None, _) => String::new(),
        };
        let note_font = theme::mono(theme::TOKENS.text.small);
        let x = left + side.words_x;
        let end = row.right() - side.glyph_x;
        let note_w = text_width(ui, &note, note_font.clone());
        // A child that has been written down is a plasmid as well as a plan, and the mark says
        // so where the length is, rather than taking the press: pressing it gives how it is made,
        // which is the picture you cannot get anywhere else.
        // The mark takes the column a build's chevron is in.
        if child.made {
            icon::paint(&painter, pos2(end - side.chevron / 2.0, row.center().y), side.chevron, lucide::DNA, theme::TOKENS.color.muted);
        }
        let right = if child.made { end - side.chevron - theme::TOKENS.space.xs } else { end };
        painter.text(pos2(right, row.center().y), Align2::RIGHT_CENTER, &note, note_font, theme::TOKENS.color.muted);
        let font = theme::sans_weight(side.text, if lit { Weight::Book } else { Weight::Regular });
        let gap = if note.is_empty() { 0.0 } else { theme::TOKENS.space.md };
        let name = fit_child(ui, &child.name, &font, (right - note_w - gap - x).max(0.0));
        painter.text(pos2(x, row.center().y), Align2::LEFT_CENTER, name, font, theme::TOKENS.color.ink);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let said = if child.made { format!("{} — {tip}, and written down", child.name) } else { format!("{} — {tip}", child.name) };
        if resp.on_hover_text(said).clicked() {
            out.push(NavChosen::Child { folder: build.folder.clone(), name: child.name.clone() });
        }
    }
}

/// A child's name in `width`, spending the ellipsis in the middle so the END survives.
///
/// `session_nav::fit_name` leaves a name of eighteen characters or fewer whole and clips it from
/// the right when it still does not fit, which is right for a plasmid somebody named. It is
/// wrong here: one insert into three backbones makes `467-482-into-pUC19`, `467-482-into-rc` and
/// `467-482-into-pSL`, which are the same for twelve characters and differ only at the end, so
/// the end is the one part that may not be dropped.
fn fit_child(ui: &Ui, name: &str, font: &egui::FontId, width: f32) -> String {
    if text_width(ui, name, font.clone()) <= width {
        return name.to_string();
    }
    let chars: Vec<(usize, char)> = name.char_indices().collect();
    let from = 1.max(chars.len().saturating_sub(14));
    let tail = (from..chars.len())
        .rev()
        .find(|&i| chars.get(i).is_some_and(|(_, c)| matches!(c, '_' | '-' | '.' | ' ')))
        .map_or("", |cut| &name[chars[cut].0..]);
    let room = width - text_width(ui, tail, font.clone());
    format!("{}{tail}", clip(ui, &name[..name.len() - tail.len()], font, room))
}

fn row_rect(ui: &mut Ui, what: &str) -> (Rect, egui::Response) {
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
    let resp = ui.interact(row, ui.scope_id().with((what, slot.top() as i32)), Sense::click());
    (row, resp)
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2};

    use super::*;

    const WIDTH: f32 = 232.0;

    fn builds() -> Vec<NavBuild> {
        let child = NavChild { name: "GFP-into-pUC19".into(), bp: None, ok: None, made: false };
        vec![NavBuild { folder: "builds/pUC19".into(), name: "pUC19".into(), job: true, children: vec![child] }]
    }

    /// Presses at `at` over a few frames of a 232-wide list of `builds`, and says what was chosen.
    fn press(nav: &mut BuildNav, at: Pos2) -> Vec<NavChosen> {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, 600.0));
        let listed = builds();
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = Vec::new();
        for events in [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let input = egui::RawInput { events, screen_rect: Some(rect), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| out.extend(nav.show(ui, rect, &listed, &NavOpen::Nothing))).drop_without_applying_deltas();
        }
        out
    }

    /// Where the first row's name ends, in the fonts the test draws with.
    fn name_end() -> f32 {
        let ctx = egui::Context::default();
        let mut end = 0.0;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = theme::sans_weight(theme::TOKENS.sidebar.text, Weight::Regular);
            end = theme::TOKENS.space.xs + theme::TOKENS.sidebar.words_x + text_width(ui, "pUC19", font);
        })
        .drop_without_applying_deltas();
        end
    }

    /// A BUILD OPENS AND SHUTS AS EDIT'S FOLDERS DO (Max, 2026-12-03: folders showed two ways): its
    /// chevron is right after its name, and the row's right end, where it used to be, is the row.
    #[test]
    fn a_build_s_chevron_is_right_after_its_name() {
        let y = ROW / 2.0;
        let chevron = pos2(name_end() + theme::TOKENS.space.xs + theme::TOKENS.sidebar.chevron / 2.0, y);
        let mut nav = BuildNav::default();
        assert!(press(&mut nav, chevron).is_empty(), "pressing the chevron only shuts the build");
        assert!(nav.shut.contains("builds/pUC19"));
        let mut nav = BuildNav::default();
        let end = pos2(WIDTH - theme::TOKENS.sidebar.glyph_x - theme::TOKENS.sidebar.chevron / 2.0, y);
        assert_eq!(press(&mut nav, end), [NavChosen::Build("builds/pUC19".into())]);
        assert!(nav.shut.is_empty());
    }
}
