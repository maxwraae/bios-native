//! What is selected, in numbers: one white pill at the foot of the pane, and the two verbs,
//! + Primer and + Annotate, by the selection itself.
//!
//! Ported from the web app's `editor/SelectionReadout.tsx` (its numbers 52-103 and `Verb` 464-477)
//! and the rules in `styles.css` 5837-5974 (`.readout-pill`, `.selection-readout`).
//!
//! Where native differs (PARITY.md, Max 2026-12-04/05): the pill has one home, the foot of the
//! pane, centred, or beside the Find bar while Find is open; the foot is for what is being made or
//! searched for, and nothing else stands there. It is never hidden while there is a selection: not
//! while dragging, not over a primer, not on a Find hit, which it describes instead. It always says
//! the same fields in the same order (a Tm it cannot give is "—"), so nothing jumps. The verbs stand
//! by the number on the selection's last base, where the person is making it ("right there where
//! I am making it"); only when that number is off screen do they ride in the pill. Both open the
//! same sheet (`ask.rs`), above the pill.

use bios_core::Construct;
use bios_core::primer_quality::primer_flags;
use bios_core::seq::{DNA_TM_DEFAULTS, revcomp, tm};
use egui::{Align2, CornerRadius, CursorIcon, FontId, Id, Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::ask::What;
use crate::primitives::{self, text_width};
use crate::theme::{self, Weight};

/// The band where an occurrence count is worth giving: long enough to be a specific probe, short
/// enough that "does this stretch repeat?" is a real question.
const SPEC: std::ops::RangeInclusive<usize> = 6..=60;
/// The lengths a Tm is given for, and the most it can say and still be a temperature.
const TM_LENGTHS: std::ops::RangeInclusive<usize> = 8..=120;
const TM_CEILING: f64 = 95.0;
/// Up to this a selection is plausibly a primer, so its design liabilities are worth flagging.
const OLIGO: std::ops::RangeInclusive<usize> = 12..=45;
/// `.readout-pill`: 34 high, 16 either side, a gap of 7 between its parts.
const HEIGHT: f32 = 34.0;
const PAD: f32 = theme::TOKENS.space.xl;
const GAP: f32 = theme::TOKENS.space.readout_gap;

/// The selected bases, 5' to 3' on the top strand. `end < start` runs through the origin.
pub fn selected_bases(c: &Construct, start: usize, end: usize) -> String {
    let s = &c.sequence;
    if start <= end {
        s.get(start..=end).unwrap_or_default().to_string()
    } else {
        [s.get(start..).unwrap_or_default(), s.get(..=end).unwrap_or_default()].concat()
    }
}

/// JavaScript's `Math.round`: halves go up, also below zero.
fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// The pill's three numbers, worded: `11 bp`, `Tm 31°C` and `55% GC`. Where a Tm means nothing
/// (under 8 or over 120 bases, an N in it) it is `Tm —`: the field stays, so nothing after it moves.
pub fn numbers(bases: &str) -> Vec<String> {
    let len = bases.len();
    let mut out = vec![format!("{} bp", thousands(len))];
    let t = TM_LENGTHS
        .contains(&len)
        .then(|| tm(bases, DNA_TM_DEFAULTS.concentration_nm, DNA_TM_DEFAULTS.sodium_mm))
        .flatten()
        .filter(|t| *t <= TM_CEILING);
    out.push(t.map_or_else(|| "Tm —".to_string(), |t| format!("Tm {}°C", js_round(t))));
    let gc = bases.bytes().filter(|b| matches!(b.to_ascii_uppercase(), b'G' | b'C')).count();
    let fraction = if len == 0 { 0.0 } else { gc as f64 / len as f64 };
    out.push(format!("{}% GC", js_round(fraction * 100.0)));
    out
}

/// Overlapping count of `needle` in `hay`: a primer can anneal at overlapping registers.
fn count(hay: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    (0..hay.len()).filter(|&i| hay.get(i..).is_some_and(|rest| rest.starts_with(needle))).count()
}

/// How many places this exact stretch could anneal in the construct: the top strand and its
/// reverse complement, through the origin of a circular one. The selection itself is one.
pub fn anneal_sites(seq: &str, sub: &str, circular: bool) -> usize {
    if seq.is_empty() || sub.is_empty() || sub.len() > seq.len() {
        return 0;
    }
    let f = sub.to_uppercase();
    let wrap = if circular { seq.get(..f.len() - 1).unwrap_or_default() } else { "" };
    let hay = format!("{seq}{wrap}").to_uppercase();
    let mut n = count(&hay, &f);
    let r = revcomp(&f);
    // A palindrome would count its own site twice.
    if r != f {
        n += count(&hay, &r);
    }
    n
}

/// What the primer ask says beside its name: how many places it anneals and whether the design
/// is clean. The words, whether to warn, and the flags for the tooltip.
pub fn verdict(sub: &str, sites: Option<usize>) -> Option<(String, bool, Vec<String>)> {
    let flags = OLIGO.contains(&sub.len()).then(|| primer_flags(sub));
    let clean = flags.as_ref().is_none_or(|f| f.warnings.is_empty());
    let mut words = Vec::new();
    if let Some(sites) = sites {
        words.push(if sites <= 1 { "unique".to_string() } else { format!("{sites} sites") });
    }
    if let Some(f) = &flags {
        let n = f.warnings.len();
        words.push(if clean { "clean".to_string() } else { format!("{n} flag{}", if n > 1 { "s" } else { "" }) });
    }
    if words.is_empty() {
        return None;
    }
    let warn = sites.is_some_and(|s| s > 1) || !clean;
    Some((words.join(" · "), warn, flags.map(|f| f.warnings).unwrap_or_default()))
}

/// The selection the pill is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    pub start: usize,
    pub end: usize,
    pub bases: String,
    /// How many places it anneals, for a stretch in the band where that is worth saying.
    pub sites: Option<usize>,
}

impl Selected {
    pub fn of(c: &Construct, start: usize, end: usize) -> Selected {
        let bases = selected_bases(c, start, end);
        let sites = SPEC.contains(&bases.len()).then(|| anneal_sites(&c.sequence, &bases, c.circular));
        Selected { start, end, bases, sites }
    }
}

/// What the person did on the pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// + Primer was pressed.
    Primer,
    /// + Annotate was pressed: a feature is made.
    Feature,
}

/// The pill as drawn: what was pressed, where it stands, and where its two verbs are, which the
/// sheet a verb opens points at.
pub struct Drawn {
    pub outcome: Option<Outcome>,
    pub rect: Rect,
    /// The width of its fullest version, which [`bar_shift`] makes room for.
    pub full: f32,
    pub primer: Rect,
    pub feature: Rect,
}

/// Where the pill stands, given the width of each version of it, fullest first. With Find open
/// (`bar`), on its line, to its right, else to its left, and only then a shorter version; above
/// the bar only when no version fits on either side. Without, centred at the foot, its bottom at
/// `bottom`. Gives which version and its top-left.
///
/// One place, whatever is going on (Max, 2026-12-04: "not always where you expect it to be").
pub fn dock(widths: &[f32], bar: Option<Rect>, bottom: f32, room: Rect) -> (usize, Pos2) {
    const SPACE: f32 = theme::TOKENS.space.lg;
    let room_w = room.width() - 2.0 * SPACE;
    let fits = |within: f32| widths.iter().position(|&w| w <= within).unwrap_or(widths.len().saturating_sub(1));
    let Some(tools) = bar else {
        let pick = fits(room_w);
        let w = widths.get(pick).copied().unwrap_or(0.0);
        return (pick, pos2((room.center().x - w / 2.0).max(room.left() + SPACE).round(), bottom - HEIGHT));
    };
    let y = tools.center().y - HEIGHT / 2.0;
    let right = room.right() - SPACE - (tools.right() + SPACE);
    let left = tools.left() - SPACE - (room.left() + SPACE);
    for (i, &w) in widths.iter().enumerate() {
        if w <= right {
            return (i, pos2(tools.right() + SPACE, y));
        }
        if w <= left {
            return (i, pos2(tools.left() - SPACE - w, y));
        }
    }
    let last = fits(room_w);
    let w = widths.get(last).copied().unwrap_or(0.0);
    let x = (tools.center().x - w / 2.0).min(room.right() - SPACE - w).max(room.left() + SPACE);
    (last, pos2(x, tools.top() - SPACE - HEIGHT))
}

/// How far left the Find bar stands off the middle of `room`, so that the pill fits beside it on
/// its line: nothing while it fits as it is, else enough to centre
/// the two together, no further than keeps the row inside `room`. `bar` and `pill` are their
/// widths (the pill's fullest, 0 with no selection). The pill's width is rounded up to a step, so
/// the row does not creep as a drag changes a number.
pub fn bar_shift(bar: f32, pill: f32, room: Rect) -> f32 {
    const SPACE: f32 = theme::TOKENS.space.lg;
    const STEP: f32 = 40.0;
    if pill <= 0.0 {
        return 0.0;
    }
    let pill = (pill / STEP).ceil() * STEP;
    let right = room.center().x + bar / 2.0 + SPACE + pill + SPACE;
    if right <= room.right() {
        return 0.0;
    }
    let most = (room.center().x - bar / 2.0 - (room.left() + SPACE)).max(0.0);
    ((SPACE + pill) / 2.0).min(most).round()
}

/// The most room the pill has on the Find bar's line, on whichever side has more, or the whole
/// foot without it.
fn line_room(bar: Option<Rect>, room: Rect) -> f32 {
    const SPACE: f32 = theme::TOKENS.space.lg;
    match bar {
        Some(tools) => (room.right() - SPACE - (tools.right() + SPACE)).max(tools.left() - SPACE - (room.left() + SPACE)),
        None => room.width() - 2.0 * SPACE,
    }
}

/// The selected bases as a person counts them: "1,200–1,800", or one number for one base.
pub fn range(start: usize, end: usize) -> String {
    if start == end { thousands(start + 1) } else { format!("{}–{}", thousands(start + 1), thousands(end + 1)) }
}

/// What a Find hit adds to the pill's numbers: its label less what the numbers already say (its
/// length, a Tm). `None` when nothing is left.
pub fn hit_note(label: &str) -> Option<String> {
    let kept: Vec<&str> = label
        .split(" · ")
        .filter(|p| !(p.starts_with("Tm ") || p.ends_with(" bp") && p.trim_end_matches(" bp").replace(',', "").parse::<usize>().is_ok()))
        .collect();
    (!kept.is_empty()).then(|| kept.join(" · "))
}

/// A part of the pill.
enum Part {
    Words(String),
    /// What a Find hit is, in the quieter ink.
    Note(String),
    Dot,
    Verb(&'static str, &'static str, Outcome),
}

/// The numbers, in the sans the row's buttons speak.
fn mono() -> FontId {
    theme::sans(theme::TOKENS.text.item)
}

/// The row's segment label: 13px Book.
fn verb_font() -> FontId {
    theme::sans_weight(13.0, Weight::Book)
}

/// The pill's parts: the range, the three numbers, the hit's note and, with `verbs`, the verbs;
/// less GC when `gc` is false, less the range when `range` is false and less the note when `note` is.
fn parts(selected: &Selected, note: Option<&str>, keep: (bool, bool, bool), verbs: bool) -> Vec<Part> {
    let (with_range, with_gc, with_note) = keep;
    let mut words = Vec::new();
    if with_range {
        words.push(Part::Words(range(selected.start, selected.end)));
    }
    let numbers = numbers(&selected.bases);
    for (i, n) in numbers.into_iter().enumerate() {
        if i == 2 && !with_gc {
            continue;
        }
        words.push(Part::Words(n));
    }
    if let Some(note) = note.filter(|_| with_note) {
        words.push(Part::Note(note.to_string()));
    }
    let mut out = Vec::new();
    for (i, w) in words.into_iter().enumerate() {
        if i > 0 {
            out.push(Part::Dot);
        }
        out.push(w);
    }
    if verbs {
        for (label, tip, then) in VERBS {
            out.push(Part::Verb(label, tip, then));
        }
    }
    out
}

/// The two verbs, wherever they stand.
const VERBS: [(&str, &str, Outcome); 2] = [
    ("+ Primer", "Make a primer from this selection (⌘⇧P)", Outcome::Primer),
    ("+ Feature", "Make this selection a feature: name what it is (⌘⇧F)", Outcome::Feature),
];

fn width_of(ui: &Ui, part: &Part) -> f32 {
    match part {
        Part::Words(w) | Part::Note(w) => text_width(ui, w, mono()),
        Part::Dot => text_width(ui, "·", mono()),
        Part::Verb(label, ..) => 4.0 + text_width(ui, label, verb_font()) + 22.0 + 2.0,
    }
}

fn pill_width(ui: &Ui, parts: &[Part]) -> f32 {
    parts.iter().map(|p| width_of(ui, p)).sum::<f32>() + GAP * (parts.len().saturating_sub(1)) as f32 + 2.0 * PAD
}

/// Where the pill stands: at the foot of `room` (the pane less a side panel's strip), its bottom
/// at `bottom`, or beside the Find bar (`bar`) while it is open.
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub bar: Option<Rect>,
    pub bottom: f32,
    pub room: Rect,
}

/// Draws the pill for `selected` at `foot`. `note` is what a Find hit adds; `verbs` puts the two
/// verbs in it, for when the selection's own number is off screen; `open` is the verb whose sheet
/// is up, which stays lit.
pub fn show(ui: &mut Ui, selected: &Selected, note: Option<&str>, foot: Foot, verbs: bool, open: Option<What>) -> Drawn {
    let Foot { bar, bottom, room } = foot;
    // What it gives up when the bar is short of room, in order: GC, then the range (the rows tag
    // the ends), then the note. The same fields in the same order otherwise, always.
    let keeps = [(true, true, true), (true, false, true), (false, false, true), (false, false, false)];
    let mut versions: Vec<Vec<Part>> = keeps.iter().map(|&k| parts(selected, note, k, verbs)).collect();
    // Before the note goes altogether, it is cut to what the line has room for.
    if let Some(note) = note {
        let spare = line_room(bar, room) - pill_width(ui, &versions[3]) - 2.0 * GAP - text_width(ui, "·", mono());
        if spare >= 80.0 {
            let cut = crate::session_nav::clip(ui, note, &mono(), spare);
            versions.insert(3, parts(selected, Some(&cut), (false, false, true), verbs));
        }
    }
    let widths: Vec<f32> = versions.iter().map(|v| pill_width(ui, v)).collect();
    let (pick, at) = dock(&widths, bar, bottom, room);
    let parts = versions.into_iter().nth(pick).unwrap_or_default();
    let size = vec2(widths.get(pick).copied().unwrap_or(0.0), HEIGHT);
    // `animation: sr-in 0.14s ease-out`: it fades in, rising 5 px, each time it appears.
    let shown = primitives::entrance(ui.ctx(), Id::unique("selection-readout"), 0.14);
    let rect = Rect::from_min_size(at + vec2(0.0, 5.0 * (1.0 - shown)), size);
    let mut drawn = Drawn { outcome: None, rect, full: widths.first().copied().unwrap_or(0.0), primer: rect, feature: rect };
    // Above the rows, so a press on a verb is the pill's and not a caret.
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("selection-readout"));
    let mut pill = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(rect));
    pill.set_opacity(shown);
    // The white pill: everything at the foot of the pane is one material (Max, 2026-12-04).
    primitives::float(pill.painter(), rect, HEIGHT / 2.0);
    let mut x = rect.left() + PAD;
    let mid = rect.center().y;
    for part in &parts {
        let w = width_of(&pill, part);
        match part {
            Part::Words(words) => {
                pill.painter().text(pos2(x, mid), Align2::LEFT_CENTER, words, mono(), theme::TOKENS.color.ink);
            }
            Part::Note(words) => {
                let r = pill.painter().text(pos2(x, mid), Align2::LEFT_CENTER, words, mono(), theme::TOKENS.color.muted);
                // Cut short, the whole of it is under the pointer.
                if let Some(whole) = note.filter(|whole| whole != words) {
                    pill.interact(r, Id::unique("sr-note"), Sense::hover()).on_hover_text(whole);
                }
            }
            Part::Dot => {
                pill.painter().text(pos2(x, mid), Align2::LEFT_CENTER, "·", mono(), theme::TOKENS.color.hairline_strong);
            }
            Part::Verb(label, tip, then) => {
                let r = Rect::from_min_size(pos2(x + 4.0, mid - 14.0), vec2(w - 4.0, 28.0));
                let lit = match then {
                    Outcome::Primer => open == Some(What::Primer),
                    Outcome::Feature => open == Some(What::Feature),
                };
                if verb(&mut pill, r, label, tip, lit) {
                    drawn.outcome = Some(*then);
                }
                match then {
                    Outcome::Primer => drawn.primer = r,
                    Outcome::Feature => drawn.feature = r,
                }
            }
        }
        x += w + GAP;
    }
    drawn
}

/// The verbs as drawn by the selection: what was pressed and where each stands.
pub struct Verbs {
    pub outcome: Option<Outcome>,
    pub rect: Rect,
    pub primer: Rect,
    pub feature: Rect,
}

/// The verbs' small pill, by `tag`, the number on the selection's last base: its length and Tm,
/// then the verbs (Max, 2026-12-05: "also show the bp and Tm up here"). In the same clear gap over
/// the row, just past the number, or just before it where `clip` (the rows) has no room past it.
/// Never over the bases. `open` is the verb whose sheet is up.
pub fn verbs(ui: &mut Ui, tag: Rect, clip: Rect, selected: &Selected, open: Option<What>) -> Verbs {
    const H: f32 = 22.0;
    const INSET: f32 = 3.0;
    const PAD: f32 = 10.0;
    let font = small_verb_font();
    let facts: String = numbers(&selected.bases).into_iter().take(2).collect::<Vec<_>>().join("  ·  ");
    let facts_w = text_width(ui, &facts, font.clone()) + PAD;
    let widths: Vec<f32> = VERBS.iter().map(|(label, ..)| text_width(ui, label, font.clone()) + 16.0).collect();
    let w = facts_w + widths.iter().sum::<f32>() + 2.0 * INSET;
    let after = tag.right() + 4.0;
    let x = if after + w <= clip.right() - 4.0 { after } else { (tag.left() - 4.0 - w).max(clip.left() + 4.0) };
    let rect = Rect::from_min_size(pos2(x.round(), (tag.center().y - H / 2.0).round()), vec2(w, H));
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("selection-verbs"));
    let mut pill = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(rect));
    pill.set_clip_rect(clip);
    primitives::float(pill.painter(), rect, H / 2.0);
    let mut drawn = Verbs { outcome: None, rect, primer: rect, feature: rect };
    pill.painter().text(pos2(rect.left() + PAD, rect.center().y), Align2::LEFT_CENTER, facts, font.clone(), theme::TOKENS.color.ink);
    let mut x = rect.left() + INSET + facts_w;
    for ((label, tip, then), w) in VERBS.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + INSET), vec2(w, H - 2.0 * INSET));
        let lit = match then {
            Outcome::Primer => open == Some(What::Primer),
            Outcome::Feature => open == Some(What::Feature),
        };
        if verb_in(&mut pill, r, label, tip, lit, font.clone()) {
            drawn.outcome = Some(*then);
        }
        match then {
            Outcome::Primer => drawn.primer = r,
            Outcome::Feature => drawn.feature = r,
        }
        x += w;
    }
    drawn
}

/// The verbs' type by the selection, a step under the pill's, to sit in the gap over a row.
fn small_verb_font() -> FontId {
    theme::sans_weight(12.0, Weight::Book)
}

fn verb(ui: &mut Ui, r: Rect, label: &str, tip: &str, open: bool) -> bool {
    verb_in(ui, r, label, tip, open, verb_font())
}

/// A verb on the pill, drawn as a segment of the tool row: bare ink, and on hover, or while its
/// sheet is open, the chip a segment shows.
fn verb_in(ui: &mut Ui, r: Rect, label: &str, tip: &str, open: bool, font: FontId) -> bool {
    let response = ui.interact(r, Id::unique(("sr-verb", label)), Sense::click()).on_hover_text(tip);
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let lit = if open { 1.0 } else { primitives::hover_amount(ui, response.id, hovered) };
    let painter = ui.painter();
    if lit > 0.0 {
        painter.rect_filled(r, CornerRadius::from(theme::TOKENS.radius.pill), theme::alpha(theme::TOKENS.color.cell_active, lit));
    }
    painter.text(r.center(), Align2::CENTER_CENTER, label, font, theme::TOKENS.color.ink);
    response.clicked()
}

#[cfg(test)]
mod tests {
    use bios_core::Construct;
    use egui::{Rect, pos2};

    use super::{anneal_sites, bar_shift, dock, hit_note, numbers, range, selected_bases, verdict};

    fn construct(sequence: &str) -> Construct {
        Construct { name: "t".into(), circular: true, sequence: sequence.into(), ..Construct::default() }
    }

    #[test]
    fn a_selection_through_the_origin_reads_round_it() {
        let c = construct("AACCGGTT");
        assert_eq!(selected_bases(&c, 2, 4), "CCG");
        assert_eq!(selected_bases(&c, 6, 1), "TTAA");
    }

    #[test]
    fn the_pill_always_has_the_same_three_fields_and_a_dash_where_a_tm_means_nothing() {
        let c = construct(&"ACGTACGTAG".repeat(80));
        // The web's own pill on wrap_demo, bases 72 to 82: "11 bp · Tm 31°C · 55% GC".
        assert_eq!(numbers(&selected_bases(&c, 71, 81)), ["11 bp", "Tm 31°C", "55% GC"]);
        assert_eq!(numbers("ACGTAC"), ["6 bp", "Tm —", "50% GC"], "under 8 bases a Tm is a dash");
        assert_eq!(numbers(&"ACGTACGTAG".repeat(13)), ["130 bp", "Tm —", "50% GC"], "and above 120");
        assert_eq!(numbers(&"ACGTACGTAG".repeat(100)), ["1,000 bp", "Tm —", "50% GC"]);
        assert_eq!(numbers("ACGTNACGTACG"), ["12 bp", "Tm —", "50% GC"], "no Tm is a dash, not a lie");
    }

    #[test]
    fn a_stretch_is_counted_on_both_strands_and_through_the_origin() {
        assert_eq!(anneal_sites("AAAACCCCGGGG", "ACCC", false), 1);
        // Only through the origin of a circle.
        assert_eq!(anneal_sites("GGTAAAACCC", "ACCCG", true), 1);
        assert_eq!(anneal_sites("GGTAAAACCC", "ACCCG", false), 0);
        assert_eq!(anneal_sites("GGTAAAACCC", "CCGG", true), 1, "a palindrome is one site, not two");
        assert_eq!(anneal_sites("CCAAAAAAGG", "GGCC", true), 1);
        assert_eq!(anneal_sites("AAAA", "AA", false), 3, "overlapping registers count");
    }

    #[test]
    fn the_verdict_says_unique_or_how_many_and_whether_the_design_is_clean() {
        assert_eq!(verdict("ACGTAC", Some(1)), Some(("unique".to_string(), false, Vec::new())));
        let (words, warn, flags) = verdict("ACGTACGTAGA", Some(80)).unwrap();
        assert_eq!((words.as_str(), warn), ("80 sites", true));
        assert!(flags.is_empty(), "under 12 bases the design is not judged");
        let (words, warn, _) = verdict("atcaatgagtacaggatc", Some(1)).unwrap();
        assert_eq!((words.as_str(), warn), ("unique · clean", false));
        assert_eq!(verdict(&"A".repeat(200), None), None);
    }

    #[test]
    fn the_pill_stays_on_the_find_bars_line_and_gives_up_fields_before_it_moves_off_it() {
        let tools = Rect::from_min_max(pos2(700.0, 816.0), pos2(960.0, 850.0));
        let room = Rect::from_min_max(pos2(232.0, 38.0), pos2(1440.0, 900.0));
        assert_eq!(dock(&[378.0, 330.0], Some(tools), 850.0, room), (0, pos2(972.0, 816.0)), "on the row's line, 12 to its right");
        // A side panel takes the right: the left of the row, still on its line.
        let narrow = Rect::from_min_max(pos2(232.0, 38.0), pos2(1200.0, 900.0));
        assert_eq!(dock(&[378.0, 330.0], Some(tools), 850.0, narrow), (0, pos2(700.0 - 12.0 - 378.0, 816.0)));
        // Neither side has room for all of it: a shorter version, still on the line.
        let tight = Rect::from_min_max(pos2(500.0, 38.0), pos2(1200.0, 900.0));
        assert_eq!(dock(&[378.0, 200.0], Some(tools), 850.0, tight), (1, pos2(972.0, 816.0)));
        // Nothing fits on the line: above the row, the last resort.
        let tiny = Rect::from_min_max(pos2(650.0, 38.0), pos2(1000.0, 900.0));
        let (pick, at) = dock(&[378.0, 200.0], Some(tools), 850.0, tiny);
        assert_eq!((pick, at.y), (1, 816.0 - 12.0 - 34.0));
    }

    #[test]
    fn without_find_the_pill_stands_alone_centred_at_the_foot() {
        let room = Rect::from_min_max(pos2(232.0, 38.0), pos2(1432.0, 900.0));
        assert_eq!(dock(&[378.0, 330.0], None, 884.0, room), (0, pos2(643.0, 850.0)), "centred, its bottom on the foot");
        let narrow = Rect::from_min_max(pos2(232.0, 38.0), pos2(600.0, 900.0));
        assert_eq!(dock(&[378.0, 330.0], None, 884.0, narrow), (1, pos2(251.0, 850.0)), "a shorter version before it spills");
    }

    #[test]
    fn the_row_steps_left_only_as_far_as_the_pill_needs_and_stays_in_the_room() {
        let room = Rect::from_min_max(pos2(232.0, 38.0), pos2(1440.0, 900.0));
        assert_eq!(bar_shift(260.0, 400.0, room), 0.0, "fits to the right as it is");
        assert_eq!(bar_shift(670.0, 0.0, room), 0.0, "no selection, no pill");
        // Find's wide bar and a 330 pill: the two centred together, the pill rounded to 360.
        assert_eq!(bar_shift(670.0, 330.0, room), 186.0);
        // Never past the room's left edge.
        let narrow = Rect::from_min_max(pos2(232.0, 38.0), pos2(1000.0, 900.0));
        assert_eq!(bar_shift(670.0, 330.0, narrow), 37.0);
    }

    #[test]
    fn a_find_hit_adds_only_what_the_numbers_do_not_say() {
        assert_eq!(hit_note("18 bp · minus strand").as_deref(), Some("minus strand"));
        assert_eq!(hit_note("18 bp"), None);
        assert_eq!(hit_note("EcoRI").as_deref(), Some("EcoRI"));
        assert_eq!(
            hit_note("18/20 nt aligned · 90% identity · 3 bp missing · Tm 52°C · would prime").as_deref(),
            Some("18/20 nt aligned · 90% identity · 3 bp missing · would prime")
        );
    }

    #[test]
    fn the_range_reads_as_a_person_counts() {
        assert_eq!(range(1199, 1799), "1,200–1,800");
        assert_eq!(range(0, 0), "1");
        assert_eq!(range(6000, 99), "6,001–100", "through the origin");
    }
}
