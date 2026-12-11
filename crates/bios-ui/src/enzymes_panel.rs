//! The enzymes, inside the Contents panel (the v1 redesign, Max 2026-12-10): "Enzymes ›" turns the
//! panel into this view, and "‹ Contents" turns it back. Search by name, alias or site; choose
//! which cutters the map shows (the ones that cut once, up to twice, up to three times, any number,
//! or none: the scissors dial that used to hang off the tool row, moved here, so one control
//! drives the map, the rows and this list); pick the set (common, all, Type IIS, blunt); browse the
//! enzymes grouped by how often they cut, each with a small line of the plasmid ticked where it
//! cuts. Resting on a row lights its cuts on the map; a press goes to its first site, and the
//! sites of an enzyme that cuts more than once can be stepped through. The dot at a row's left puts
//! that one enzyme on the map, or takes it off, whatever the choice above.
//!
//! The model is `bios_core::enzyme_list`, which the `list_enzymes` command also reads.

use std::collections::{HashMap, HashSet};

use bios_core::Construct;
use bios_core::enzyme_list::{EnzymeFilter, EnzymeHit, EnzymeRow, GroupKey, enzyme_rows, group_rows};
use bios_core::enzymes::{CutSite, enzymes};
use egui::{Align2, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::contents_panel::{self, OnceRow, grouped};
use crate::cut_view::{CutsiteView, LIMITS, names_in};
use crate::primitives::{shadow, text_width};
use crate::side_panel;
use crate::theme::{self, Weight};
use crate::{icon, lucide};

/// What the view asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// "‹ Contents".
    Back,
    Close,
    /// The limit or the set changed.
    View(CutsiteView),
    /// Put this one enzyme on the map, or take it off: `on` says whether it is on it now.
    Toggle {
        name: &'static str,
        on: bool,
    },
    /// Select these bases, 0-based inclusive: a site's recognition sequence.
    GoTo(usize, usize),
}

/// The groups, by how often an enzyme cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CutGroup {
    Once,
    Twice,
    Many,
    None,
}

impl CutGroup {
    pub fn label(self) -> &'static str {
        match self {
            CutGroup::Once => "Cut once",
            CutGroup::Twice => "Cut twice",
            CutGroup::Many => "Cut 3 times or more",
            CutGroup::None => "Don't cut",
        }
    }
}

/// One group and its rows: indices into the rows given, and why each matched a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grouped {
    pub key: CutGroup,
    pub rows: Vec<(usize, EnzymeHit)>,
}

/// The rows of `set` that answer `query`, grouped by how often each cuts, in the order the view
/// draws them, the cutters in the order they first cut. A search looks at the whole table when the set is the common one.
pub fn cut_groups(rows: &[EnzymeRow], query: &str, set: EnzymeFilter) -> Vec<Grouped> {
    group_rows(rows, query, set, &[])
        .into_iter()
        .filter_map(|g| {
            let key = match g.key {
                GroupKey::Once => CutGroup::Once,
                GroupKey::Twice => CutGroup::Twice,
                GroupKey::Few => CutGroup::Many,
                GroupKey::None => CutGroup::None,
                GroupKey::Shown => return None,
            };
            let mut list = g.rows;
            // Cutters in the order they cut, as a plasmid reads; the rest by name.
            if key != CutGroup::None {
                list.sort_by_key(|(i, _)| rows.get(*i).and_then(|r| r.sites.first()).map_or(usize::MAX, |s| s.recognition_start));
            }
            Some(Grouped { key, rows: list })
        })
        .collect()
}

/// The enzymes of `set` that cut once, in the order they cut, as Contents lists them.
pub fn once_rows(rows: &[EnzymeRow], set: EnzymeFilter) -> Vec<OnceRow> {
    let mut once: Vec<OnceRow> = cut_groups(rows, "", set)
        .into_iter()
        .filter(|g| g.key == CutGroup::Once)
        .flat_map(|g| g.rows)
        .filter_map(|(i, _)| {
            let row = rows.get(i)?;
            let site = row.sites.first()?;
            let (start, end) = site_span(row, site);
            Some(OnceRow { name: row.name, start, end })
        })
        .collect();
    once.sort_by_key(|o| o.start);
    once
}

/// Where an enzyme cuts, as its row says it: one position, two, or how many times.
pub fn positions(row: &EnzymeRow) -> String {
    match row.sites.as_slice() {
        [] => String::new(),
        [one] => grouped(one.recognition_start + 1),
        [a, b] => format!("{} · {}", grouped(a.recognition_start + 1), grouped(b.recognition_start + 1)),
        many => format!("{}×", many.len()),
    }
}

/// A site's recognition sequence, 0-based inclusive.
pub fn site_span(row: &EnzymeRow, site: &CutSite) -> (usize, usize) {
    (site.recognition_start, site.recognition_start + row.site.len().max(1) - 1)
}

/// The enzyme pressed in the view, which of its sites was gone to, and all its sites (each a
/// recognition sequence, 0-based inclusive), for whatever steps through them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedSites {
    pub name: &'static str,
    pub at: usize,
    pub sites: Vec<(usize, usize)>,
}

/// What the view remembers while the panel is open.
#[derive(Clone, Debug, Default)]
pub struct EnzymesPanel {
    pub query: String,
    /// Groups opened past their first rows, and "Don't cut" unfolded.
    open: HashMap<CutGroup, bool>,
    /// The whole table against the construct, worked out once per revision of what is drawn.
    rows: Option<(u64, Vec<EnzymeRow>)>,
    /// The enzyme the pointer is on, whose cuts the map lights.
    pub hovered: Option<&'static str>,
    /// The enzyme pressed, and which of its sites was gone to.
    pub picked: Option<(&'static str, usize)>,
}

impl EnzymesPanel {
    /// The rows for `revision` of `c`.
    pub fn rows(&mut self, revision: u64, c: &Construct) -> &[EnzymeRow] {
        if self.rows.as_ref().is_none_or(|(r, _)| *r != revision) {
            self.rows = Some((revision, enzyme_rows(&c.sequence, c.circular)));
        }
        self.rows.as_ref().map_or(&[], |(_, rows)| rows.as_slice())
    }

    /// The enzyme whose cuts the map lights: the one under the pointer, else the one pressed.
    pub fn lit(&self) -> Option<&'static str> {
        self.hovered.or(self.picked.map(|(name, _)| name))
    }

    /// The cuts the map lights, as positions on the molecule.
    pub fn lit_cuts(&self) -> Vec<usize> {
        let Some(name) = self.lit() else {
            return Vec::new();
        };
        self.row(name).map(|r| r.sites.iter().map(|s| s.top_cut).collect()).unwrap_or_default()
    }

    fn row(&self, name: &str) -> Option<&EnzymeRow> {
        self.rows.as_ref()?.1.iter().find(|r| r.name == name)
    }

    /// The enzyme pressed, which of its sites is gone to, and every one of its sites, for whatever
    /// steps through them (the island).
    pub fn picked_sites(&self) -> Option<PickedSites> {
        let (name, at) = self.picked?;
        let row = self.row(name)?;
        Some(PickedSites { name, at, sites: row.sites.iter().map(|s| site_span(row, s)).collect() })
    }

    /// Steps the enzyme pressed to its next (`by` 1) or previous (`by` -1) site, round the ends.
    /// The site to go to.
    pub fn step(&mut self, by: isize) -> Option<(usize, usize)> {
        let PickedSites { name, at, sites } = self.picked_sites()?;
        let n = sites.len() as isize;
        if n == 0 {
            return None;
        }
        let next = (at as isize + by).rem_euclid(n) as usize;
        self.picked = Some((name, next));
        sites.get(next).copied()
    }

    /// Draws the view in `rect`, given what the map draws now (`view`, and `drawn`, the cuts drawn).
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, revision: u64, c: &Construct, view: CutsiteView, drawn: &[CutSite]) -> Option<Outcome> {
        let rows = self.rows(revision, c).to_vec();
        let on_map: HashSet<&str> = drawn.iter().map(|s| s.enzyme).collect();
        let length = c.len();
        let mut outcome = None;
        self.hovered = None;
        let head = side_panel::show(ui, rect, "contents", "Enzymes", Some("Contents"), |ui, inner| {
            outcome = self.body(ui, inner, &rows, view, &on_map, length);
        });
        if head.closed {
            Some(Outcome::Close)
        } else if head.back {
            Some(Outcome::Back)
        } else {
            outcome
        }
    }

    fn body(&mut self, ui: &mut Ui, inner: Rect, rows: &[EnzymeRow], view: CutsiteView, on_map: &HashSet<&str>, length: usize) -> Option<Outcome> {
        let t = &theme::TOKENS.contents;
        let mut outcome = None;
        let painter = ui.painter().clone();
        let left = inner.left() + t.pad;
        let width = inner.width() - 2.0 * t.pad;

        // The search field.
        let field = Rect::from_min_size(pos2(left, inner.top()), vec2(width, t.field_h));
        painter.rect_filled(field, CornerRadius::same(t.row_radius as u8), theme::TOKENS.color.row_hover);
        let icon_size = t.heading + 1.0;
        icon::paint(
            &painter,
            pos2(field.left() + theme::TOKENS.space.lg + icon_size / 2.0, field.center().y),
            icon_size,
            lucide::SEARCH,
            theme::TOKENS.color.muted,
        );
        let text_x = field.left() + theme::TOKENS.space.lg + icon_size + theme::TOKENS.space.md;
        let input = Rect::from_min_max(
            pos2(text_x, field.center().y - t.name * 0.65),
            pos2(field.right() - theme::TOKENS.space.lg, field.center().y + t.name * 0.65),
        );
        let edit = egui::TextEdit::singleline(&mut self.query)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(theme::sans(t.name))
            .text_color(theme::TOKENS.color.ink)
            .hint_text(egui::RichText::new("Name, alias or site…").color(theme::TOKENS.color.muted))
            .desired_width(input.width());
        ui.put(input, edit);

        // Which cutters the map shows.
        let mut y = field.bottom() + theme::TOKENS.space.lg;
        painter.text(
            pos2(left, y + t.back_h / 2.0),
            Align2::LEFT_CENTER,
            "Show on the map the ones that cut",
            theme::sans(t.heading),
            theme::TOKENS.color.muted,
        );
        y += t.back_h + theme::TOKENS.space.xs;
        let track = Rect::from_min_size(pos2(left, y), vec2(width, t.field_h));
        if let Some(limit) = segmented(ui, track, view.limit) {
            outcome = Some(Outcome::View(CutsiteView { limit, ..view }));
        }

        // The set.
        y = track.bottom() + theme::TOKENS.space.lg;
        let common = format!("Common {}", names_in(EnzymeFilter::Common).len());
        let all = format!("All {}", enzymes().len());
        let chips = [
            (EnzymeFilter::Common, common.as_str()),
            (EnzymeFilter::All, all.as_str()),
            (EnzymeFilter::TypeIis, "Type IIS"),
            (EnzymeFilter::Blunt, "Blunt"),
        ];
        let mut x = left;
        for (set, label) in chips {
            let font = theme::sans(t.figure);
            let w = text_width(ui, label, font.clone()) + 2.0 * theme::TOKENS.space.md + theme::TOKENS.space.xxs;
            let chip = Rect::from_min_size(pos2(x, y), vec2(w, t.chip_h));
            let response = ui.interact(chip, ui.scope_id().with(("enzyme-set", label)), Sense::click());
            let active = view.set == set;
            let r = CornerRadius::same((t.chip_h / 2.0) as u8);
            if active {
                painter.rect_filled(chip, r, theme::TOKENS.color.accent);
            } else {
                if response.hovered() {
                    painter.rect_filled(chip, r, theme::TOKENS.color.row_hover);
                }
                painter.rect_stroke(chip, r, Stroke::new(1.0, theme::TOKENS.color.hairline_strong), egui::StrokeKind::Inside);
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let ink = if active { theme::TOKENS.color.on_accent } else { theme::TOKENS.color.muted };
            painter.text(chip.center(), Align2::CENTER_CENTER, label, font, ink);
            if response.clicked() && !active {
                outcome = Some(Outcome::View(CutsiteView { set, ..view }));
            }
            x = chip.right() + theme::TOKENS.space.sm;
        }
        y += t.chip_h + theme::TOKENS.space.xs;

        // The groups.
        let list = Rect::from_min_max(pos2(inner.left(), y), inner.max);
        let groups = cut_groups(rows, &self.query, view.set);
        let searching = !self.query.trim().is_empty();
        let hits: usize = groups.iter().map(|g| g.rows.len()).sum();
        let picked = self.picked;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().id_salt("enzymes-list").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if hits == 0 {
                    let text = if searching {
                        format!("No enzyme matches “{}”.", self.query.trim())
                    } else {
                        "No enzyme of this kind in the table.".to_string()
                    };
                    contents_panel::empty(ui, &text);
                }
                for group in groups.iter().filter(|g| !g.rows.is_empty()) {
                    let open = searching || *self.open.get(&group.key).unwrap_or(&false);
                    let folded = group.key == CutGroup::None && !open;
                    if contents_panel::heading(ui, group.key.label(), Some(group.rows.len()), group.key == CutGroup::None).clicked() {
                        self.open.insert(group.key, !open);
                    }
                    if folded {
                        continue;
                    }
                    let room = if open || group.key == CutGroup::None { usize::MAX } else { t.group_rows };
                    for (k, (i, hit)) in group.rows.iter().enumerate() {
                        let Some(row) = rows.get(*i) else { continue };
                        let mine = picked.filter(|(name, _)| *name == row.name).map(|(_, at)| at);
                        // The row pressed stays in sight past the group's first rows.
                        if k >= room && mine.is_none() {
                            continue;
                        }
                        let face = Face { row, via: hit.via, on: on_map.contains(row.name), picked: mine, length };
                        match enzyme_row(ui, &face) {
                            Some(Press::Hover) => self.hovered = Some(row.name),
                            Some(Press::Toggle) => outcome = Some(Outcome::Toggle { name: row.name, on: face.on }),
                            Some(Press::Go) => {
                                self.hovered = Some(row.name);
                                self.picked = Some((row.name, 0));
                                if let Some(site) = row.sites.first() {
                                    let (s, e) = site_span(row, site);
                                    outcome = Some(Outcome::GoTo(s, e));
                                }
                            }
                            None => {}
                        }
                    }
                    let rest = group.rows.len().saturating_sub(room);
                    if rest > 0 && contents_panel::more_line(ui, &format!("{rest} more")).clicked() {
                        self.open.insert(group.key, true);
                    }
                }
                ui.add_space(theme::TOKENS.space.panel_end);
            });
        });
        outcome
    }
}

/// "Once | Up to 2 | Up to 3 | Any | None": a grey track with the choice on a white chip. The
/// limit pressed, when it is not the one chosen.
fn segmented(ui: &mut Ui, track: Rect, limit: Option<usize>) -> Option<Option<usize>> {
    let t = &theme::TOKENS.contents;
    let painter = ui.painter().clone();
    painter.rect_filled(track, CornerRadius::same(t.row_radius as u8), theme::TOKENS.color.row_hover);
    let inner = track.shrink(theme::TOKENS.space.xs);
    let w = inner.width() / LIMITS.len() as f32;
    let mut pressed = None;
    for (k, (value, label)) in LIMITS.iter().enumerate() {
        let seg = Rect::from_min_size(pos2(inner.left() + k as f32 * w, inner.top()), vec2(w, inner.height()));
        let response = ui.interact(seg, ui.scope_id().with(("cut-limit", k)), Sense::click());
        let active = *value == limit;
        if active {
            let r = t.row_radius - theme::TOKENS.space.xs;
            shadow(&painter, seg, r, theme::TOKENS.shadow.one);
            painter.rect_filled(seg, CornerRadius::same(r as u8), theme::TOKENS.color.float);
        }
        if response.hovered() && !active {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ink = if active || response.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
        let weight = if active { Weight::Semibold } else { Weight::Regular };
        painter.text(seg.center(), Align2::CENTER_CENTER, *label, theme::sans_weight(t.figure, weight), ink);
        if response.clicked() && !active {
            pressed = Some(*value);
        }
    }
    pressed
}

/// What an enzyme's row shows.
struct Face<'a> {
    row: &'a EnzymeRow,
    /// The alias a search matched, when the name did not.
    via: Option<&'static str>,
    /// It is on the map now.
    on: bool,
    /// Pressed: which of its sites was gone to.
    picked: Option<usize>,
    /// The molecule's length, for the ticks.
    length: usize,
}

enum Press {
    Hover,
    Toggle,
    Go,
}

/// One enzyme: the dot, its name over its site, the line of the plasmid ticked at each cut, and
/// where it cuts.
fn enzyme_row(ui: &mut Ui, face: &Face) -> Option<Press> {
    let t = &theme::TOKENS.contents;
    let row = face.row;
    let cuts = row.sites.len();
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.enzyme_row_h), if cuts > 0 { Sense::click() } else { Sense::hover() });
    let ground = Rect::from_min_max(pos2(rect.left() + t.row_inset, rect.top()), pos2(rect.right() - t.row_inset, rect.bottom()));
    let y = rect.center().y;
    let dot_at = pos2(rect.left() + t.pad + t.dot / 2.0, y);
    let dot_hit = Rect::from_center_size(dot_at, vec2(t.dot + 2.0 * theme::TOKENS.space.md, rect.height()));
    let dot = (cuts > 0).then(|| {
        let tip = if face.on { "Take it off the map" } else { "Put it on the map" };
        ui.interact(dot_hit, ui.scope_id().with(("enzyme-dot", row.name)), Sense::click()).on_hover_text(tip)
    });
    let painter = ui.painter().clone();
    let radius = CornerRadius::same(t.row_radius as u8);
    let hovered = response.hovered() || dot.as_ref().is_some_and(|d| d.hovered());
    if face.picked.is_some() {
        painter.rect_filled(ground, radius, theme::TOKENS.color.row_active);
    } else if hovered && cuts > 0 {
        painter.rect_filled(ground, radius, theme::TOKENS.color.row_hover);
    }
    if hovered && cuts > 0 {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if cuts > 0 {
        if face.on {
            painter.circle_filled(dot_at, t.dot / 2.0, theme::TOKENS.color.cut_site);
        } else {
            painter.circle_stroke(dot_at, t.dot / 2.0 - 0.75, Stroke::new(1.5, theme::TOKENS.color.cut_site));
        }
    } else {
        painter.circle_stroke(dot_at, t.dot / 2.0 - 0.75, Stroke::new(1.0, theme::TOKENS.color.hairline_strong));
    }

    // Where it cuts, at the right end; the line of the plasmid before it.
    let figure_font = theme::sans(t.figure);
    let figure_room = text_width(ui, "0,000 · 0,000", figure_font.clone());
    let right = rect.right() - t.pad;
    match face.picked.filter(|_| cuts == 2) {
        // The site gone to in ink, the other muted.
        Some(at) => {
            let parts: Vec<String> = row.sites.iter().map(|s| grouped(s.recognition_start + 1)).collect();
            let mut x = right;
            for (k, part) in parts.iter().enumerate().rev() {
                let ink = if k == at { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
                x = painter.text(pos2(x, y), Align2::RIGHT_CENTER, part, figure_font.clone(), ink).left();
                if k > 0 {
                    x = painter.text(pos2(x, y), Align2::RIGHT_CENTER, " · ", figure_font.clone(), theme::TOKENS.color.muted).left();
                }
            }
        }
        None => {
            let ink = if cuts > 0 { theme::TOKENS.color.muted } else { theme::alpha(theme::TOKENS.color.muted, 0.6) };
            painter.text(pos2(right, y), Align2::RIGHT_CENTER, positions(row), figure_font, ink);
        }
    }
    let line_right = right - figure_room - theme::TOKENS.space.md;
    let line = Rect::from_min_max(pos2(line_right - t.mini_w, y - t.mini_tick / 2.0), pos2(line_right, y + t.mini_tick / 2.0));
    if cuts > 0 && face.length > 0 {
        painter.hline(line.x_range(), y, Stroke::new(1.0, theme::TOKENS.color.hairline_strong));
        for (k, site) in row.sites.iter().enumerate() {
            let x = line.left() + line.width() * (site.top_cut.min(face.length) as f32 / face.length as f32);
            let ink = if face.picked == Some(k) { theme::TOKENS.color.ink } else { theme::TOKENS.color.cut_site };
            painter.line_segment([pos2(x, line.top()), pos2(x, line.bottom())], Stroke::new(1.5, ink));
        }
    }

    // Which site of an enzyme that cuts more than once was gone to; the island at the foot steps
    // through the rest (‹ ›, ⏎).
    let press = None;
    let mut words_right = line.left() - theme::TOKENS.space.md;
    if let (Some(at), true) = (face.picked, cuts > 1) {
        let said = format!("{}/{cuts}", at + 1);
        words_right = painter.text(pos2(words_right, y), Align2::RIGHT_CENTER, said, theme::sans(t.site + 1.5), theme::TOKENS.color.muted).left()
            - theme::TOKENS.space.xs;
    }

    // The name over its site.
    let x = rect.left() + t.pad + t.swatch + theme::TOKENS.space.lg;
    let clip = painter.with_clip_rect(Rect::from_min_max(pos2(x, rect.top()), pos2(words_right.max(x), rect.bottom())));
    let name_ink = if cuts > 0 { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
    let name = clip.text(pos2(x, y - t.site * 0.1), Align2::LEFT_BOTTOM, row.name, theme::sans_weight(t.name, Weight::Medium), name_ink);
    if let Some(via) = face.via {
        clip.text(
            pos2(name.right() + theme::TOKENS.space.sm, name.center().y),
            Align2::LEFT_CENTER,
            via,
            theme::sans(t.site + 1.5),
            theme::TOKENS.color.muted,
        );
    }
    clip.text(
        pos2(x, y + theme::TOKENS.space.xxs),
        Align2::LEFT_TOP,
        row.caret_site.as_deref().unwrap_or(row.site),
        theme::mono(t.site),
        theme::TOKENS.color.muted,
    );

    if press.is_some() {
        return press;
    }
    if dot.as_ref().is_some_and(|d| d.clicked()) {
        return Some(Press::Toggle);
    }
    if response.clicked() {
        return Some(Press::Go);
    }
    hovered.then_some(Press::Hover).filter(|_| cuts > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puc19() -> Construct {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../bios-core/tests/fixtures/pUC19.gb");
        bios_core::genbank::read(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn counts(groups: &[Grouped]) -> Vec<usize> {
        groups.iter().map(|g| g.rows.len()).collect()
    }

    #[test]
    fn puc19_groups_the_common_and_the_whole_table_by_how_often_each_cuts() {
        let c = puc19();
        let rows = enzyme_rows(&c.sequence, c.circular);
        let common = cut_groups(&rows, "", EnzymeFilter::Common);
        assert_eq!(common.iter().map(|g| g.key).collect::<Vec<_>>(), [CutGroup::Once, CutGroup::Twice, CutGroup::Many, CutGroup::None]);
        assert_eq!(counts(&common), [18, 3, 8, 27]);
        assert_eq!(names_in(EnzymeFilter::Common).len(), 56);
        assert_eq!(counts(&cut_groups(&rows, "", EnzymeFilter::All)), [54, 31, 131, 317]);
        let twice: Vec<(&str, String)> = common[1].rows.iter().map(|(i, _)| (rows[*i].name, positions(&rows[*i]))).collect();
        assert_eq!(twice, [("BsmBI", "51 · 2,683".to_string()), ("PvuI", "276 · 2,066".to_string()), ("PvuII", "306 · 628".to_string())]);
    }

    #[test]
    fn contents_lists_the_common_enzymes_that_cut_once_in_the_order_they_cut() {
        let c = puc19();
        let rows = enzyme_rows(&c.sequence, c.circular);
        let once = once_rows(&rows, EnzymeFilter::Common);
        assert_eq!(once.len(), 18);
        assert!(once.windows(2).all(|w| w[0].start <= w[1].start));
        let eco = once.iter().find(|o| o.name == "EcoRI").unwrap();
        assert_eq!((eco.start + 1, eco.end + 1), (396, 401));
    }

    #[test]
    fn a_press_steps_through_an_enzymes_sites_round_the_ends() {
        let c = puc19();
        let mut panel = EnzymesPanel::default();
        panel.rows(1, &c);
        panel.picked = Some(("PvuII", 0));
        let sites = panel.picked_sites().unwrap().sites;
        assert_eq!(sites.iter().map(|s| s.0 + 1).collect::<Vec<_>>(), [306, 628]);
        assert_eq!(panel.step(1).map(|s| s.0 + 1), Some(628));
        assert_eq!(panel.step(1).map(|s| s.0 + 1), Some(306));
        assert_eq!(panel.step(-1).map(|s| s.0 + 1), Some(628));
        assert_eq!(panel.lit_cuts().len(), 2);
    }
}
