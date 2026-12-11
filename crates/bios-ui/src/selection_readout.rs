//! What is selected, in numbers, and the two verbs, + Primer and + Feature, by the selection itself.
//!
//! Ported from the web app's `editor/SelectionReadout.tsx` (its numbers 52-103 and `Verb` 464-477)
//! and the rules in `styles.css` 5837-5974 (`.readout-pill`, `.selection-readout`).
//!
//! Where native differs: the numbers and the two verbs at the foot are the island's now (the v1
//! redesign, `island.rs`), which says the selection in one line with + Primer and + Feature. The
//! verbs also stand by the number on the selection's last base, where the person is making it
//! ("right there where I am making it", Max 2026-12-05). Both open the same sheet (`ask.rs`).

use bios_core::Construct;
use bios_core::primer_quality::primer_flags;
use bios_core::seq::{DNA_TM_DEFAULTS, revcomp, tm};
use egui::{Align2, CornerRadius, CursorIcon, FontId, Id, Rect, Sense, Ui, pos2, vec2};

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

/// The selected bases as a person counts them: "1,200–1,800", or one number for one base.
pub fn range(start: usize, end: usize) -> String {
    if start == end { thousands(start + 1) } else { format!("{}–{}", thousands(start + 1), thousands(end + 1)) }
}

/// The two verbs, wherever they stand.
const VERBS: [(&str, &str, Outcome); 2] = [
    ("+ Primer", "Make a primer from this selection (⌘⇧P)", Outcome::Primer),
    ("+ Feature", "Make this selection a feature: name what it is (⌘⇧F)", Outcome::Feature),
];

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

    use super::{anneal_sites, numbers, range, selected_bases, verdict};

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
    fn the_range_reads_as_a_person_counts() {
        assert_eq!(range(1199, 1799), "1,200–1,800");
        assert_eq!(range(0, 0), "1");
        assert_eq!(range(6000, 99), "6,001–100", "through the origin");
    }
}
