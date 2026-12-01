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
use crate::session_nav::clip;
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

const ROW: f32 = 32.0;
const INDENT: f32 = 13.0;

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
                let text = "No builds yet. Press New build to start one.";
                let g = ui.fonts_mut(|f| f.layout(text.to_string(), theme::sans(13.0), theme::MUTED, rect.width() - 40.0));
                let (r, _) = ui.allocate_exact_size(vec2(rect.width(), g.size().y + 20.0), Sense::hover());
                ui.painter().galley(pos2(r.left() + 14.0, r.top() + 10.0), g, theme::MUTED);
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
        crate::primitives::row_ground(&painter, row, resp.hovered(), lit);
        let chevron = Rect::from_center_size(pos2(row.left() + 4.0 + 10.0, row.center().y), vec2(20.0, 20.0));
        icon::paint(&painter, chevron.center(), 14.0, if is_open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT }, theme::MUTED);
        // A job is a table of combinations and its mark says so; the console's own folder keeps
        // BUILD's blocks. Both in Build's colour, as the sections had them.
        let mark = if build.job { lucide::ROWS_2 } else { lucide::BLOCKS };
        icon::paint(&painter, pos2(row.left() + 4.0 + 20.0 + 10.0, row.center().y), 16.0, mark, theme::PLACE_BUILD);
        let left = row.left() + 4.0 + 20.0 + 20.0 + 8.0;
        let shown = clip(ui, &build.name, &theme::sans(13.0), (row.right() - 8.0 - left).max(0.0));
        painter.text(pos2(left, row.center().y), Align2::LEFT_CENTER, shown, theme::sans(13.0), theme::INK);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.on_hover_text(&build.folder).clicked() {
            let on_chevron = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| chevron.contains(p));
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
        // own row no longer knows where they end — the list may start halfway down them.
        painter.line_segment(
            [pos2(row.left() + 13.5, row.top() - 1.0), pos2(row.left() + 13.5, row.bottom() + 1.0)],
            Stroke::new(1.0, theme::alpha(theme::PLACE_BUILD, 0.45)),
        );
        let x = row.left() + 4.0 + INDENT + 12.0;
        // Worked out and sound, worked out and wanting a person, or not worked out yet: the
        // colour is the only thing that says which, and a child nobody has run says so by being
        // quiet rather than by claiming either.
        let (ink, tip) = match child.ok {
            Some(true) => (theme::PLACE_VERIFY, "planned and checked"),
            Some(false) => (theme::DANGER_TEXT, "planned, and not everything about it could be checked"),
            None => (theme::alpha(theme::MUTED, 0.5), "not worked out yet: press Run"),
        };
        painter.circle_filled(pos2(x + 5.0, row.center().y), 4.0, ink);
        let note = match (child.bp, child.made) {
            (Some(bp), true) => format!("{bp} bp ·"),
            (Some(bp), false) => format!("{bp} bp"),
            (None, _) => String::new(),
        };
        let note_font = theme::mono(10.5);
        let room = row.right() - 8.0 - (x + 18.0);
        let note_w = text_width(ui, &note, note_font.clone());
        // A child that has been written down is a plasmid as well as a plan, and the mark says
        // so where the length is, rather than taking the press: pressing it gives how it is made,
        // which is the picture you cannot get anywhere else.
        if child.made {
            icon::paint(&painter, pos2(row.right() - 8.0 - 7.0, row.center().y), 13.0, lucide::DNA, theme::MUTED);
        }
        let right = row.right() - 8.0 - if child.made { 20.0 } else { 0.0 };
        painter.text(pos2(right, row.center().y), Align2::RIGHT_CENTER, &note, note_font, theme::MUTED);
        let name = fit_child(ui, &child.name, (room - note_w - 24.0).max(0.0));
        painter.text(pos2(x + 18.0, row.center().y), Align2::LEFT_CENTER, name, theme::sans(13.0), theme::INK);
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
fn fit_child(ui: &Ui, name: &str, width: f32) -> String {
    let font = theme::sans(13.0);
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
    format!("{}{tail}", clip(ui, &name[..name.len() - tail.len()], &font, room))
}

fn row_rect(ui: &mut Ui, what: &str) -> (Rect, egui::Response) {
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let row = Rect::from_min_max(pos2(slot.left() + 4.0, slot.top() + 1.0), pos2(slot.right() - 4.0, slot.bottom() - 1.0));
    let resp = ui.interact(row, ui.scope_id().with((what, slot.top() as i32)), Sense::click());
    (row, resp)
}
