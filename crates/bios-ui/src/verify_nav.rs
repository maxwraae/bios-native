//! Verify's panel: the project's verifications side by side, each a tinted folder of maps, each map
//! with its alignments under it. Ported from the web's `layout/SessionNav.tsx` as it draws a
//! verification folder (`typedFolders`, `nestRuns`, `renderConstruct` with run children) and
//! `layout/sessionConstructs.ts` (`runNote`, `siblingLabels` per map).
//!
//! A folder's name opens its board; a map opens its first file nobody has called; a run opens.

use std::collections::BTreeSet;

use bios_core::verify::runs::Tone;
use egui::{Align2, CursorIcon, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::primitives::text_width;
use crate::session_nav::clip;
use crate::theme;
use crate::theme::Weight;
use crate::{icon, kind_icons, lucide, verify_kit};

/// One alignment under its map.
#[derive(Clone, Debug, PartialEq)]
pub struct NavRun {
    pub name: String,
    pub label: String,
    pub tone: Tone,
    pub note: String,
    pub stale: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavMap {
    pub id: String,
    pub name: String,
    pub circular: bool,
    pub runs: Vec<NavRun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavFolder {
    /// The folder's path in the project.
    pub folder: String,
    pub maps: Vec<NavMap>,
}

/// What is on screen, for the lit row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavOpen {
    Nothing,
    Folder(String),
    Run { folder: String, name: String, map: Option<String> },
}

/// What the person chose in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavChosen {
    /// The front door: a new run.
    NewRun,
    Folder(String),
    Map {
        folder: String,
        map: String,
    },
    Run {
        folder: String,
        name: String,
        map: String,
    },
}

/// The panel's state: which folders and maps are shut.
#[derive(Default)]
pub struct VerifyNav {
    shut: BTreeSet<String>,
}

/// One row's slot, the same as Edit's and Build's, so the three lists read as one sidebar.
const ROW: f32 = theme::TOKENS.sidebar.row;
const INDENT: f32 = theme::TOKENS.space.tree_indent;
/// Where a row's glyph sits, from the row's left edge at its depth.
const GLYPH_AT: f32 = theme::TOKENS.sidebar.glyph_x + theme::TOKENS.sidebar.icon / 2.0;

impl VerifyNav {
    /// Draws the list in `rect`, under the sidebar's head (`sidebar`), which holds the project's
    /// name, the way out and the new run.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, folders: &[NavFolder], open: &NavOpen) -> Vec<NavChosen> {
        let mut out = Vec::new();
        let body = rect;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("verify-nav").show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if folders.is_empty() {
                    let text = "No plates yet. Press + and drop the reads that came back.";
                    // Lined up with the glyphs of the rows above it, as Build's is.
                    let inset = theme::TOKENS.space.xs + theme::TOKENS.sidebar.glyph_x;
                    let pad = theme::TOKENS.space.md;
                    let g = ui.fonts_mut(|f| {
                        f.layout(text.to_string(), theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted, body.width() - 2.0 * inset)
                    });
                    let (r, _) = ui.allocate_exact_size(vec2(body.width(), g.size().y + 2.0 * pad), Sense::hover());
                    ui.painter().galley(pos2(r.left() + inset, r.top() + pad), g, theme::TOKENS.color.muted);
                }
                for f in folders {
                    self.folder(ui, f, open, &mut out);
                }
            });
        });
        out
    }

    fn folder(&mut self, ui: &mut Ui, f: &NavFolder, open: &NavOpen, out: &mut Vec<NavChosen>) {
        let is_open = !self.shut.contains(&f.folder);
        let lit = *open == NavOpen::Folder(f.folder.clone());
        let (row, resp) = row_rect(ui);
        let painter = ui.painter().clone();
        let hovered = resp.hovered();
        crate::primitives::row_ground(&painter, row, hovered, lit);
        // The sidebar's one row (DESIGN.md): the glyph and the name in the columns every other row
        // keeps, the chevron at the right end as on Edit's folders and Build's builds, and only
        // when there is something under it to show.
        let side = theme::TOKENS.sidebar;
        let has_maps = !f.maps.is_empty();
        let chevron_at = pos2(row.right() - side.glyph_x - side.chevron / 2.0, row.center().y);
        let chevron = Rect::from_center_size(chevron_at, vec2(side.icon + theme::TOKENS.space.xs, side.icon + theme::TOKENS.space.xs));
        if has_maps {
            let ink = if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
            icon::paint(&painter, chevron_at, side.chevron, if is_open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT }, ink);
        }
        verify_kit::verification_mark(&painter, pos2(row.left() + GLYPH_AT, row.center().y), side.icon);
        let name = f.folder.rsplit('/').next().unwrap_or(&f.folder);
        let left = row.left() + side.words_x;
        let right = if has_maps { chevron.left() } else { row.right() - side.glyph_x };
        let font = theme::sans_weight(side.text, if lit { Weight::Book } else { Weight::Regular });
        let shown = clip(ui, name, &font, (right - left).max(0.0));
        painter.text(pos2(left, row.center().y), Align2::LEFT_CENTER, shown, font, theme::TOKENS.color.ink);
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            let on_chevron = has_maps && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| chevron.contains(p));
            if on_chevron || lit {
                if is_open {
                    self.shut.insert(f.folder.clone());
                } else {
                    self.shut.remove(&f.folder);
                }
            } else {
                out.push(NavChosen::Folder(f.folder.clone()));
            }
        }
        if !is_open {
            return;
        }
        let kids_top = ui.cursor().top();
        for m in &f.maps {
            self.map(ui, f, m, open, out);
        }
        let kids_bottom = ui.cursor().top();
        if kids_bottom > kids_top {
            // Hung from the middle of the folder's glyph, down through its maps and their runs.
            let margin = theme::TOKENS.space.row_margin_y;
            let x = (ui.max_rect().left() + theme::TOKENS.space.xs + GLYPH_AT).round() + 0.5;
            ui.painter().line_segment(
                [pos2(x, kids_top - margin), pos2(x, kids_bottom - margin)],
                Stroke::new(1.0, theme::alpha(theme::TOKENS.color.place_verify, 0.45)),
            );
        }
    }

    fn map(&mut self, ui: &mut Ui, f: &NavFolder, m: &NavMap, open: &NavOpen, out: &mut Vec<NavChosen>) {
        let key = format!("{}\u{0}{}", f.folder, m.id);
        let kids_open = !m.runs.is_empty() && !self.shut.contains(&key);
        let lit = matches!(open, NavOpen::Run { folder, map, .. } if *folder == f.folder && map.as_deref() == Some(m.id.as_str()));
        let (row, resp) = row_rect(ui);
        let painter = ui.painter().clone();
        let hovered = resp.hovered();
        crate::primitives::row_ground(&painter, row, hovered, lit);
        // A map is a plasmid row one indent in, drawn as Edit draws a plasmid.
        let side = theme::TOKENS.sidebar;
        let left = row.left() + INDENT;
        let mark = pos2(left + GLYPH_AT, row.center().y);
        let mark_ink = if lit || hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.glyph };
        match (m.circular, lit) {
            (true, true) => kind_icons::paint_plasmid_filled(&painter, mark, side.icon, mark_ink),
            (true, false) => kind_icons::paint(&painter, mark, side.icon, kind_icons::PLASMID, mark_ink),
            (false, _) => kind_icons::paint(&painter, mark, side.icon, kind_icons::LINEAR, mark_ink),
        }
        let has_runs = !m.runs.is_empty();
        let toggle_at = pos2(row.right() - side.glyph_x - side.chevron / 2.0, row.center().y);
        let toggle = Rect::from_center_size(toggle_at, vec2(side.icon + theme::TOKENS.space.xs, side.icon + theme::TOKENS.space.xs));
        let x = left + side.words_x;
        let right = if has_runs { toggle.left() } else { row.right() - side.glyph_x };
        let font = theme::sans_weight(side.text, if lit { Weight::Book } else { Weight::Regular });
        let name = crate::session_nav::fit_name(ui, &m.name, &font, (right - x).max(0.0));
        painter.text(pos2(x, row.center().y), Align2::LEFT_CENTER, name, font, theme::TOKENS.color.ink);
        if has_runs {
            let ink = if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
            icon::paint(&painter, toggle_at, side.chevron, if kids_open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT }, ink);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let resp = resp.on_hover_text(&m.name);
        if resp.clicked() {
            let on_toggle = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| toggle.contains(p));
            if on_toggle && !m.runs.is_empty() {
                if kids_open {
                    self.shut.insert(key.clone());
                } else {
                    self.shut.remove(&key);
                }
            } else {
                out.push(NavChosen::Map { folder: f.folder.clone(), map: m.id.clone() });
            }
        }
        if !kids_open {
            return;
        }
        for r in &m.runs {
            let lit =
                matches!(open, NavOpen::Run { folder, name, map } if *folder == f.folder && *name == r.name && map.as_deref() == Some(m.id.as_str()));
            let (row, resp) = row_rect(ui);
            let painter = ui.painter().clone();
            crate::primitives::row_ground(&painter, row, resp.hovered(), lit);
            // An alignment is a row two indents in, its tone's dot where a glyph would be.
            let side = theme::TOKENS.sidebar;
            let left = row.left() + 2.0 * INDENT;
            verify_kit::dot(&painter, pos2(left + GLYPH_AT, row.center().y), r.tone, r.stale);
            let note_font = theme::sans(theme::TOKENS.text.small);
            let font = theme::sans_weight(side.text, if lit { Weight::Book } else { Weight::Regular });
            let x = left + side.words_x;
            let end = row.right() - side.glyph_x;
            // The name is the row's identity and is kept whole when it can be; the note gets the rest.
            let room = end - x;
            let label_w = text_width(ui, &r.label, font.clone()).min(room * 0.7);
            let note = clip(ui, &r.note, &note_font, (room - label_w - theme::TOKENS.space.md).max(0.0));
            painter.text(pos2(end, row.center().y), Align2::RIGHT_CENTER, note, note_font, theme::TOKENS.color.muted);
            let label = clip(ui, &r.label, &font, label_w + 1.0);
            painter.text(pos2(x, row.center().y), Align2::LEFT_CENTER, label, font, theme::TOKENS.color.ink);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.on_hover_text(&r.name).clicked() {
                out.push(NavChosen::Run { folder: f.folder.clone(), name: r.name.clone(), map: m.id.clone() });
            }
        }
    }
}

fn row_rect(ui: &mut Ui) -> (Rect, egui::Response) {
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
    let resp = ui.interact(row, ui.scope_id().with(("vrow", slot.top() as i32)), Sense::click());
    (row, resp)
}
