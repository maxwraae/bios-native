//! Contents: what is on the open plasmid, one click from going there (the v1 redesign, Max
//! 2026-12-10). One panel on the editor's right, opened by the Contents button and open until it
//! is closed, so primers can be clicked through one after another: the Features (colour, name,
//! where), the Primers (direction, name, where) and the enzymes that cut once (where), then the
//! parts, binders and stated interactions when there are any. "Enzymes ›" turns the same panel
//! into the full enzyme view (`enzymes_panel`).
//!
//! A press on a feature selects it and opens its card; on anything else it selects it. Parts,
//! binders and the enzyme rows are not read from the file here: whoever holds them hands them in
//! ([`Listed`], [`BinderRow`], [`OnceRow`]), so the panel lists what the map draws.

use bios_core::{Construct, Strand};
use bios_layout::overview::display::{is_primer_bind, is_source, is_splice_scan};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::side_panel;
use crate::theme::{self, Weight};
use crate::{icon, lucide};
use bios_core::acts::{Edge, Graph, Target};

/// A part, as the parts lane holds it: its name and span, 0-based inclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub forward: bool,
}

/// One binder held against the construct: one row per oligo, not per site (`binderRows`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinderRow {
    pub name: String,
    pub bases: String,
    /// Where it binds cleanly, 0-based inclusive, when it binds anywhere.
    pub home: Option<(usize, usize)>,
    pub forward: bool,
    /// How many other places it also binds.
    pub strays: usize,
}

/// An enzyme that cuts once: its name and its recognition site, 0-based inclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnceRow {
    pub name: &'static str,
    pub start: usize,
    pub end: usize,
}

/// What the panel asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Close,
    /// Select these bases, 0-based inclusive.
    Select(usize, usize),
    /// Select the construct's `index`th feature and open its card.
    Feature(usize),
    /// Take the `index`th binder off.
    RemoveBinder(usize),
    /// Turn the panel into the enzyme view.
    Enzymes,
}

/// What the panel remembers while it is open. Nothing yet: every section stands open.
#[derive(Clone, Debug, Default)]
pub struct ContentsPanel;

/// What the panel is handed besides the construct.
pub struct Given<'a> {
    pub selection: Option<(usize, usize)>,
    /// Whether splice-map hits are drawn, and so listed.
    pub splice_scan: bool,
    pub parts: &'a [Listed],
    pub binders: &'a [BinderRow],
    /// The enzymes of the chosen set that cut once, in the order they cut.
    pub once: &'a [OnceRow],
}

/// `1–120`, thousands grouped: GenBank counts from 1.
fn range(start: usize, end: usize) -> String {
    format!("{}–{}", grouped(start + 1), grouped(end + 1))
}

/// Thousands grouped, as a person writes a position.
pub fn grouped(n: usize) -> String {
    bios_layout::overview::scene::group_thousands(n as f64)
}

/// The features a list shows, in the order a plasmid reads: by where they start. What the editor
/// does not draw is not listed (`extractHidden`): the whole-molecule `source`, and splice-map hits
/// unless they are asked for. Primer sites have their own list, and parts theirs.
pub fn listed_features(c: &Construct, show_splice_scan: bool) -> Vec<usize> {
    let shown = |f: &bios_core::Feature| {
        !is_primer_bind(&f.kind) && !bios_core::parts::is_part(f) && !is_source(&f.kind) && (show_splice_scan || !is_splice_scan(&f.name))
    };
    let mut list: Vec<usize> = (0..c.features.len()).filter(|i| c.features.get(*i).is_some_and(shown)).collect();
    list.sort_by_key(|i| c.features.get(*i).map_or(0, |f| f.start));
    list
}

/// The primer sites (`primer_bind` features), in the order they start, as the Primers section
/// lists them.
pub fn listed_primers(c: &Construct) -> Vec<usize> {
    let mut list: Vec<usize> = (0..c.features.len()).filter(|i| c.features.get(*i).is_some_and(|f| is_primer_bind(&f.kind))).collect();
    list.sort_by_key(|i| c.features.get(*i).map_or(0, |f| f.start));
    list
}

/// Features with no stated relationship, once anything on the construct has one: a promoter with
/// nothing to read it is a finding (`idle`).
pub fn idle(c: &Construct, edges: &[Edge], show_splice_scan: bool) -> Vec<usize> {
    if edges.is_empty() {
        return Vec::new();
    }
    listed_features(c, show_splice_scan).into_iter().filter(|i| !edges.iter().any(|e| e.actor == *i || e.target == Target::Feature(*i))).collect()
}

/// The construct's parts (`/pragma="Teselagen_Part"`), in the order they start, as the Parts
/// section lists them.
pub fn listed_parts(c: &Construct) -> Vec<Listed> {
    let mut parts: Vec<Listed> = c
        .features
        .iter()
        .filter(|f| bios_core::parts::is_part(f))
        .map(|f| Listed { name: f.name.clone(), start: f.start, end: f.end, forward: f.strand != Strand::Reverse })
        .collect();
    parts.sort_by_key(|p| p.start);
    parts
}

/// What a row starts with.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    /// A feature's colour square.
    Swatch(Color32),
    /// A primer's direction, in the primers' colour.
    Arrow {
        forward: bool,
    },
    /// An enzyme's cut.
    Cut,
    Blank,
}

/// A section's heading, laid out next: its name and, at the right end, its count, with a chevron
/// after the count when the heading leads somewhere (`more`). The heading answers presses only then.
pub fn heading(ui: &mut Ui, label: &str, count: Option<usize>, more: bool) -> Response {
    let t = &theme::TOKENS.contents;
    let width = ui.available_width();
    ui.add_space(t.section_gap);
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.section_h), if more { Sense::click() } else { Sense::hover() });
    let hovered = more && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let ink = if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
    let painter = ui.painter();
    let font = theme::sans_weight(t.heading, Weight::Medium);
    painter.text(pos2(rect.left() + t.pad, rect.center().y), Align2::LEFT_CENTER, label, font.clone(), ink);
    let mut right = rect.right() - t.pad;
    if more {
        let size = t.heading;
        icon::paint(painter, pos2(right - size / 2.0, rect.center().y), size, lucide::CHEVRON_RIGHT, ink);
        right -= size + theme::TOKENS.space.xxs;
    }
    if let Some(count) = count {
        painter.text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, grouped(count), font, ink);
    }
    response
}

/// A row, laid out next: its mark, its name and, at the right end, its figure. Selected, it stands
/// on a grey ground, rounded and inset from the panel's sides.
pub fn row(ui: &mut Ui, mark: Mark, name: &str, figure: &str, selected: bool) -> Response {
    let t = &theme::TOKENS.contents;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.row_h), Sense::click());
    let response = response.on_hover_text(name);
    let ground = Rect::from_min_max(pos2(rect.left() + t.row_inset, rect.top()), pos2(rect.right() - t.row_inset, rect.bottom()));
    let painter = ui.painter();
    let radius = CornerRadius::same(t.row_radius as u8);
    if selected {
        painter.rect_filled(ground, radius, theme::TOKENS.color.row_active);
    } else if response.hovered() {
        painter.rect_filled(ground, radius, theme::TOKENS.color.row_hover);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let y = rect.center().y;
    let mark_mid = pos2(rect.left() + t.pad + t.swatch / 2.0, y);
    match mark {
        Mark::Swatch(color) => {
            painter.rect_filled(Rect::from_center_size(mark_mid, vec2(t.swatch, t.swatch)), CornerRadius::from(theme::TOKENS.radius.bar), color);
        }
        Mark::Arrow { forward } => {
            let arrow = if forward { lucide::ARROW_RIGHT } else { lucide::ARROW_LEFT };
            icon::paint(painter, mark_mid + vec2(theme::TOKENS.space.xxs, 0.0), t.heading, arrow, theme::TOKENS.color.primer_ink);
        }
        Mark::Cut => cut_mark(painter, mark_mid, t.swatch + theme::TOKENS.space.xs),
        Mark::Blank => {}
    }
    let x = rect.left() + t.pad + t.swatch + theme::TOKENS.space.lg;
    let figure_rect = painter.text(pos2(rect.right() - t.pad, y), Align2::RIGHT_CENTER, figure, theme::sans(t.figure), theme::TOKENS.color.muted);
    let clip = Rect::from_min_max(pos2(x, rect.top()), pos2((figure_rect.left() - theme::TOKENS.space.md).max(x), rect.bottom()));
    let weight = if selected { Weight::Semibold } else { Weight::Regular };
    painter.with_clip_rect(clip).text(pos2(x, y), Align2::LEFT_CENTER, name, theme::sans_weight(t.name, weight), theme::TOKENS.color.ink);
    response
}

/// An enzyme's cut: a short upright stroke in the cut colour, `height` tall.
pub fn cut_mark(painter: &egui::Painter, mid: egui::Pos2, height: f32) {
    painter.line_segment([mid - vec2(0.0, height / 2.0), mid + vec2(0.0, height / 2.0)], Stroke::new(1.5, theme::TOKENS.color.cut_site));
}

/// A quiet line of words that leads somewhere ("11 more · All enzymes ›"), laid out next.
pub fn more_line(ui: &mut Ui, text: &str) -> Response {
    let t = &theme::TOKENS.contents;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.row_h), Sense::click());
    let ink = if response.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().text(pos2(rect.left() + t.pad, rect.center().y), Align2::LEFT_CENTER, text, theme::sans(t.heading), ink);
    response
}

/// A muted sentence where a list would be.
pub fn empty(ui: &mut Ui, text: &str) {
    let t = &theme::TOKENS.contents;
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), theme::sans(t.heading), theme::TOKENS.color.muted, (width - 2.0 * t.pad).max(40.0));
    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y + theme::TOKENS.space.md), Sense::hover());
    ui.painter().galley(pos2(rect.left() + t.pad, rect.top() + theme::TOKENS.space.xs), galley, theme::TOKENS.color.muted);
}

impl ContentsPanel {
    /// Draws the panel in `rect` over `c`, with the selection lighting the row it matches.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, c: &Construct, given: &Given) -> Option<Outcome> {
        let mut outcome = None;
        let head = side_panel::show(ui, rect, "contents", "Contents", None, |ui, inner| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                egui::ScrollArea::vertical().id_salt("contents-body").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    outcome = body(ui, c, given);
                    ui.add_space(theme::TOKENS.space.panel_end);
                });
            });
        });
        if head.closed { Some(Outcome::Close) } else { outcome }
    }
}

fn body(ui: &mut Ui, c: &Construct, given: &Given) -> Option<Outcome> {
    let t = &theme::TOKENS.contents;
    let mut outcome = None;
    let selection = given.selection;
    // Features.
    let features = listed_features(c, given.splice_scan);
    heading(ui, "Features", Some(features.len()), false);
    if features.is_empty() {
        empty(ui, "No features on this plasmid.");
    }
    for i in &features {
        let Some(f) = c.features.get(*i) else { continue };
        let name = if f.name.is_empty() { "(unnamed)" } else { &f.name };
        if row(ui, Mark::Swatch(theme::feature_bar_color(f)), name, &range(f.start, f.end), selection == Some((f.start, f.end))).clicked() {
            outcome = Some(Outcome::Feature(*i));
        }
    }

    // Primers.
    let primers = listed_primers(c);
    heading(ui, "Primers", Some(primers.len()), false);
    if primers.is_empty() {
        empty(ui, "No primers. Select some bases and add one.");
    }
    for i in &primers {
        let Some(f) = c.features.get(*i) else { continue };
        let name = if f.name.is_empty() { "(unnamed)" } else { &f.name };
        let mark = Mark::Arrow { forward: f.strand != Strand::Reverse };
        if row(ui, mark, name, &range(f.start, f.end), selection == Some((f.start, f.end))).clicked() {
            outcome = Some(Outcome::Select(f.start, f.end));
        }
    }

    // The enzymes that cut once.
    if heading(ui, "Enzymes that cut once", Some(given.once.len()), true).clicked() {
        outcome = Some(Outcome::Enzymes);
    }
    for e in given.once.iter().take(t.once_rows) {
        if row(ui, Mark::Cut, e.name, &grouped(e.start + 1), selection == Some((e.start, e.end))).clicked() {
            outcome = Some(Outcome::Select(e.start, e.end));
        }
    }
    let rest = given.once.len().saturating_sub(t.once_rows);
    let said = if rest > 0 { format!("{rest} more · All enzymes ›") } else { "All enzymes ›".to_string() };
    if more_line(ui, &said).clicked() {
        outcome = Some(Outcome::Enzymes);
    }

    // Parts, when there are any.
    if !given.parts.is_empty() {
        heading(ui, "Parts", Some(given.parts.len()), false);
        for p in given.parts {
            if row(ui, Mark::Swatch(theme::TOKENS.color.hairline_strong), &p.name, &range(p.start, p.end), selection == Some((p.start, p.end)))
                .clicked()
            {
                outcome = Some(Outcome::Select(p.start, p.end));
            }
        }
    }

    // Binders: the oligos held against the construct, which are not in the file.
    if !given.binders.is_empty() {
        heading(ui, "Binders", Some(given.binders.len()), false);
        for (i, b) in given.binders.iter().enumerate() {
            match binder(ui, b, selection) {
                Some(BinderPress::Row) => {
                    if let Some((s, e)) = b.home {
                        outcome = Some(Outcome::Select(s, e));
                    }
                }
                Some(BinderPress::Remove) => outcome = Some(Outcome::RemoveBinder(i)),
                None => {}
            }
        }
    }

    // Interactions: the graph as a list, and the one place its silences show.
    let edges = Graph::of(&c.features).edges;
    if !edges.is_empty() {
        heading(ui, "Interactions", Some(edges.len()), false);
        interactions(ui, c, &edges, given.splice_scan);
    }
    outcome
}

enum BinderPress {
    Row,
    Remove,
}

/// A binder: its row, its bases, and the strays and the remove under them (`.prop-binder`).
fn binder(ui: &mut Ui, b: &BinderRow, selection: Option<(usize, usize)>) -> Option<BinderPress> {
    let t = &theme::TOKENS.contents;
    let figure = b.home.map_or_else(|| "binds nowhere".to_string(), |(s, e)| range(s, e));
    let mark = if b.home.is_some() { Mark::Arrow { forward: b.forward } } else { Mark::Blank };
    let mut pressed = row(ui, mark, &b.name, &figure, b.home.is_some() && selection == b.home).clicked().then_some(BinderPress::Row);
    let width = ui.available_width();
    let x = t.pad + t.swatch + theme::TOKENS.space.lg;
    let galley = ui.painter().layout(b.bases.clone(), theme::mono(theme::TOKENS.text.small), theme::TOKENS.color.muted, width - x - t.pad);
    let (r, _) = ui.allocate_exact_size(vec2(width, galley.size().y + theme::TOKENS.space.xxs), Sense::hover());
    ui.painter().galley(pos2(r.left() + x, r.top()), galley, theme::TOKENS.color.muted);
    let (meta, _) = ui.allocate_exact_size(vec2(width, theme::TOKENS.space.xxl), Sense::hover());
    if b.strays > 0 {
        let said = format!("also binds {} other place{}", b.strays, if b.strays > 1 { "s" } else { "" });
        ui.painter().text(
            pos2(meta.left() + x, meta.center().y),
            Align2::LEFT_CENTER,
            said,
            theme::sans(theme::TOKENS.text.small),
            theme::TOKENS.color.danger_text,
        );
    }
    let remove = Rect::from_min_max(pos2(meta.right() - t.pad - 48.0, meta.top()), meta.max);
    let response = ui.interact(remove, ui.scope_id().with(("binder-remove", &b.name)), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let ink = if response.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
    ui.painter().text(pos2(meta.right() - t.pad, meta.center().y), Align2::RIGHT_CENTER, "remove", theme::sans(theme::TOKENS.text.small), ink);
    if response.clicked() {
        pressed = Some(BinderPress::Remove);
    }
    pressed
}

/// `.prop-inter-row`: actor, verb, target in three columns, then the features wired to nothing.
fn interactions(ui: &mut Ui, c: &Construct, edges: &[Edge], show_splice_scan: bool) {
    let width = ui.available_width();
    let name = |i: usize| c.features.get(i).map_or("—", |f| f.name.as_str());
    for e in edges {
        let (r, _) = ui.allocate_exact_size(vec2(width, 4.0 + 15.0 + 4.0), Sense::hover());
        let painter = ui.painter();
        let verb = painter.layout_no_wrap(e.verb.clone(), theme::sans(theme::TOKENS.text.small), theme::TOKENS.color.muted);
        let mid = r.center().x;
        let verb_rect = Rect::from_center_size(pos2(mid, r.center().y), verb.size());
        let side = ((r.width() - 2.0 * theme::TOKENS.contents.pad - verb_rect.width() - 12.0) / 2.0).max(0.0);
        let actor_clip = Rect::from_min_size(pos2(r.left() + theme::TOKENS.contents.pad, r.top()), vec2(side, r.height()));
        let target_clip = Rect::from_min_size(pos2(r.right() - theme::TOKENS.contents.pad - side, r.top()), vec2(side, r.height()));
        painter.with_clip_rect(actor_clip).text(
            pos2(actor_clip.left(), r.center().y),
            Align2::LEFT_CENTER,
            name(e.actor),
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.ink,
        );
        painter.galley(verb_rect.min, verb, theme::TOKENS.color.muted);
        let target = match e.target {
            Target::Feature(i) => name(i),
            Target::Construct => "this construct",
        };
        painter.with_clip_rect(target_clip).text(
            pos2(target_clip.right(), r.center().y),
            Align2::RIGHT_CENTER,
            target,
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.ink,
        );
    }
    let idle = idle(c, edges, show_splice_scan);
    if let [one] = idle.as_slice() {
        let n = c.features.get(*one).map_or("", |f| f.name.as_str());
        idle_line(ui, &format!("{} is not wired to anything.", if n.is_empty() { "One feature" } else { n }));
    } else if !idle.is_empty() {
        idle_line(ui, &format!("{} features are not wired to anything.", idle.len()));
    }
}

fn idle_line(ui: &mut Ui, text: &str) {
    let width = ui.available_width();
    ui.add_space(theme::TOKENS.space.xs);
    let galley = ui.painter().layout(text.to_string(), theme::sans(theme::TOKENS.text.label), theme::TOKENS.color.muted, width - 12.0);
    let (r, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 12.0), Sense::hover());
    ui.painter().hline(r.left()..=r.right(), r.top() + 0.5, egui::Stroke::new(1.0, theme::TOKENS.color.hairline));
    ui.painter().galley(pos2(r.left() + theme::TOKENS.contents.pad, r.top() + 6.0), galley, theme::TOKENS.color.muted);
}
