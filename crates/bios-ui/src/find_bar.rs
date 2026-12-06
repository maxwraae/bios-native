//! ⌘F: Find in the open plasmid, the way a text editor does it. An enzyme name or a sequence; it
//! collects the matches and jumps through them (⏎ next, ⇧⏎ previous), selecting each. It never
//! filters what is drawn. Escape closes it and leaves the hit selected.
//!
//! Ported from the web app's `editor/FindBar.tsx` (the bar 120-230), `editor/findMatches.ts`
//! (`findMatches`, the Exact path 67-132) and the `.find-bar` rules in `styles.css` 8399-8458.
//!
//! Alignment is the DEFAULT, as on the web: an imperfect fit is the normal case a researcher is
//! looking at, and an exact-match tool answers "no" to most real questions.
//!
//! Where native differs from the web (PARITY.md): the bar stands at the foot of the pane in the
//! tool row's place, in the row's white pills (Max, 2026-12-04), and never moves the document. It
//! holds the query, the count, the mode and the steps; what the current hit is (its strand, or how
//! the alignment fits) is said by the selection's pill beside it, which describes the hit it
//! selected, so the two never say the same thing twice. The web captions each alignment on the
//! rows and puts Exact's label in a pill under the bar; both covered what they described.

use bios_core::Construct;
use bios_core::enzymes::{find_cut_sites, get_enzyme};
use bios_core::find_align::FIND_MIN_NT;
use bios_core::search::{SearchOptions, find_binding_sites};
use bios_core::seq::{clean_seq, revcomp};
use egui::{Align2, Id, Key, Margin, Rect, Ui, pos2, vec2};

use crate::icon;
use crate::lucide;
use crate::primitives::{self, Button, Face, Material, Segment, text_width};
use crate::theme;

/// One place the query was found, its span 0-based on the plus strand (`end < start` wraps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindMatch {
    pub start: usize,
    pub end: usize,
    pub forward: bool,
    /// What this landing is: `EcoRI`, or `18 bp · minus strand`.
    pub label: String,
}

/// Every match of `query` in `c`, ascending by start: an enzyme's sites, or where a sequence of at
/// least two bases occurs exactly on either strand (`findMatches`, Exact).
pub fn find_matches(c: &Construct, query: &str) -> Vec<FindMatch> {
    let q = query.trim();
    if q.is_empty() || c.sequence.is_empty() {
        return Vec::new();
    }
    let length = c.len();
    if let Some(enzyme) = get_enzyme(q) {
        let mut out: Vec<FindMatch> = find_cut_sites(&c.sequence, &[enzyme.name], c.circular)
            .into_iter()
            .map(|site| {
                let mut end = site.recognition_start + enzyme.length.saturating_sub(1);
                if end >= length {
                    end -= length;
                }
                FindMatch { start: site.recognition_start, end, forward: site.strand != bios_core::Strand::Reverse, label: enzyme.name.to_string() }
            })
            .collect();
        out.sort_by_key(|m| m.start);
        return out;
    }
    let s = clean_seq(q);
    if s.len() < 2 || s.len() > length {
        return Vec::new();
    }
    // A palindrome is its own reverse complement: the two scans report one site twice.
    let palindromic = revcomp(&s) == s;
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<FindMatch> = find_binding_sites(&c.sequence, &s, SearchOptions { max_mismatches: 0, circular: c.circular })
        .into_iter()
        .filter(|b| !palindromic || seen.insert((b.start, b.end)))
        .map(|b| {
            let mut parts = vec![format!("{} bp", s.len())];
            if b.mismatches > 0 {
                parts.push(format!("{} mismatch{}", b.mismatches, if b.mismatches > 1 { "es" } else { "" }));
            }
            if !b.forward && !palindromic {
                parts.push("minus strand".to_string());
            }
            FindMatch { start: b.start, end: b.end, forward: b.forward, label: parts.join(" · ") }
        })
        .collect();
    out.sort_by(|a, b| a.start.cmp(&b.start).then(b.forward.cmp(&a.forward)));
    out
}

/// How a sequence is found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// How does this sequence fit here, mismatches, inserts and overhangs included.
    #[default]
    Alignment,
    Exact,
}

/// What the alignment is doing, for the tally (`FindBar.tsx` `count`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aligning {
    /// The query is being aligned and nothing for it has come back yet.
    pub pending: bool,
    /// The query is longer than this construct admits: the longest it does, in bases.
    pub too_long: Option<usize>,
    /// The aligner's own words when it could not answer.
    pub error: Option<String>,
    /// The answer stopped at the most it reports, so there may be more.
    pub capped: bool,
}

/// Whether the query names an enzyme: then it is that enzyme's sites in either mode.
pub fn is_enzyme(query: &str) -> bool {
    get_enzyme(query.trim()).is_some()
}

/// The bar while it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindBar {
    pub query: String,
    pub mode: Mode,
    /// Which match is current.
    pub index: usize,
    /// The field takes the keyboard (and selects what is in it) on the next frame.
    focus: bool,
}

impl FindBar {
    pub fn new(query: Option<String>) -> FindBar {
        FindBar { query: query.unwrap_or_default(), mode: Mode::Alignment, index: 0, focus: true }
    }

    /// Opened again while open: the field takes the keyboard again.
    pub fn refocus(&mut self) {
        self.focus = true;
    }

    /// Whether the query goes to the aligner: Alignment mode, not an enzyme's name, and long
    /// enough to align. The aligner answers nothing under [`FIND_MIN_NT`] bases, so a shorter query
    /// is found exactly instead: "No matches" for bases that are there is a wrong answer, not a
    /// cautious one.
    pub fn aligns(&self) -> bool {
        self.mode == Mode::Alignment && !is_enzyme(&self.query) && clean_seq(&self.query).len() >= FIND_MIN_NT
    }

    /// Alignment was asked for and the query is too short for it, so what is listed is exact.
    fn exact_for_short(&self) -> bool {
        self.mode == Mode::Alignment && !is_enzyme(&self.query) && !self.aligns()
    }

    /// What the tally says (`FindBar.tsx` `count`): the cap when it was hit ("24+"), "aligning…"
    /// while nothing has come back, the aligner's own words when it could not align, and never
    /// "No matches" for a query that was not searched.
    pub fn count(&self, matches: &[FindMatch], aligning: &Aligning) -> String {
        let aligns = self.aligns();
        if self.query.trim().is_empty() {
            String::new()
        } else if let Some(limit) = aligning.too_long.filter(|_| aligns) {
            format!("Find aligns up to {} bases here", crate::selection_readout::thousands(limit))
        } else if !matches.is_empty() {
            let note = if aligns && aligning.capped {
                "+".to_string()
            } else if self.exact_for_short() {
                format!(" · exact under {FIND_MIN_NT} bases")
            } else {
                String::new()
            };
            format!("{} / {}{note}", self.index + 1, matches.len())
        } else if let Some(error) = aligning.error.as_ref().filter(|_| aligns) {
            error.clone()
        } else if aligns && aligning.pending {
            "aligning…".to_string()
        } else {
            "No matches".to_string()
        }
    }
}

/// What the person did with the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The query changed: find again and go to the first.
    Changed,
    /// Go to the next (1) or the previous (-1) match.
    Step(i32),
    /// The mode was switched.
    Mode(Mode),
    Close,
}

/// The field's least and most width, and the count's least width. The field grows with what is
/// typed, so a pasted sequence is seen whole (Max, 2026-12-05).
const INPUT_W: f32 = 190.0;
const INPUT_MAX: f32 = 520.0;
const COUNT_W: f32 = 40.0;
/// One height for everything at the foot of the pane: the tool row's.
const HEIGHT: f32 = bios_layout::pane::TOOLS_H as f32;
const GAP: f32 = theme::TOKENS.space.tool_group_gap;

/// Draws the bar at the foot of `pane`, its bottom at `bottom`, where the tool row stands: Find
/// takes the row's place while it is open instead of pushing the map and the rows down (Max,
/// 2026-12-04: the document never moves). Every part is the row's white pill. Gives what the
/// person did and the rect the bar took.
pub fn show(ui: &mut Ui, pane: Rect, bottom: f32, bar: &mut FindBar, matches: &[FindMatch], aligning: &Aligning) -> (Option<Outcome>, Rect) {
    let modes = [
        Segment {
            face: Face::Icon(lucide::EQUAL_APPROXIMATELY, 15.0),
            active: bar.mode == Mode::Alignment,
            enabled: true,
            tip: "Alignment — how does this sequence fit here, mismatches, inserts and overhangs included",
        },
        Segment {
            face: Face::Icon(lucide::EQUAL, 15.0),
            active: bar.mode == Mode::Exact,
            enabled: true,
            tip: "Exact — this sequence letter for letter, or an enzyme's site",
        },
    ];
    let steps = [
        Segment { face: Face::Icon(lucide::CHEVRON_UP, 15.0), active: false, enabled: !matches.is_empty(), tip: "Previous (⇧⏎)" },
        Segment { face: Face::Icon(lucide::CHEVRON_DOWN, 15.0), active: false, enabled: !matches.is_empty(), tip: "Next (⏎)" },
    ];
    let small = theme::sans(theme::TOKENS.text.small);
    let count = bar.count(matches, aligning);
    let count_w = text_width(ui, &count, small.clone()).max(COUNT_W);
    let close_button = Button::icon(lucide::X, 15.0, Material::Float);
    let modes_w = primitives::group_width(ui, &modes, true);
    let steps_w = primitives::group_width(ui, &steps, true);
    let rest = modes_w + GAP + steps_w + GAP + close_button.width(ui);
    let font = theme::sans(theme::TOKENS.text.body);
    let typed_w = text_width(ui, &bar.query, font.clone()) + 12.0;
    let field_chrome = 14.0 + 14.0 + 8.0 + 8.0 + count_w + 14.0;
    let most = (pane.width() - 2.0 * GAP - rest - GAP - field_chrome).clamp(INPUT_W, INPUT_MAX);
    let input_w = typed_w.clamp(INPUT_W, most).round();
    let field_w = field_chrome + input_w;
    let width = field_w + GAP + rest;
    let top = bottom - HEIGHT;
    let rect = Rect::from_min_size(pos2((pane.center().x - width / 2.0).round(), top), vec2(width, HEIGHT));
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("find-bar"));
    let mut ui = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(rect.expand(40.0)));
    let painter = ui.painter().clone();
    let mut outcome = None;

    // The field's pill: the glass, what is typed and how many.
    let field = Rect::from_min_size(rect.min, vec2(field_w, HEIGHT));
    primitives::float(&painter, field, HEIGHT / 2.0);
    let mid = field.center().y;
    let mut x = field.left() + 14.0;
    icon::paint(&painter, pos2(x + 7.0, mid), 14.0, lucide::SEARCH, theme::TOKENS.color.muted);
    x += 14.0 + 8.0;
    let field_rect = Rect::from_min_size(pos2(x, mid - 10.0), vec2(input_w, 20.0));
    let id = Id::unique("find-bar-input");
    let edit = egui::TextEdit::singleline(&mut bar.query)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::ZERO))
        .font(font.clone())
        .text_color(theme::TOKENS.color.ink)
        .hint_text(egui::RichText::new("Find enzyme or sequence").font(font).color(theme::TOKENS.color.muted))
        .align(Align2::LEFT_CENTER);
    let typed = ui.put(field_rect, edit);
    if bar.focus {
        typed.request_focus();
        // `inputRef.current?.select()`: what is there is chosen, so typing replaces it.
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(bar.query.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), id);
        bar.focus = false;
    }
    if typed.changed() {
        outcome = Some(Outcome::Changed);
    }
    if typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        outcome = Some(Outcome::Step(if ui.input(|i| i.modifiers.shift) { -1 } else { 1 }));
        typed.request_focus();
    }
    x += input_w + 8.0;
    painter.text(pos2(x + count_w, mid), Align2::RIGHT_CENTER, count, small, theme::TOKENS.color.muted);

    let mut x = field.right() + GAP;
    match primitives::group(&mut ui, pos2(x, top), &modes, Material::Float, true) {
        Some(0) if bar.mode != Mode::Alignment => outcome = Some(Outcome::Mode(Mode::Alignment)),
        Some(1) if bar.mode != Mode::Exact => outcome = Some(Outcome::Mode(Mode::Exact)),
        _ => {}
    }
    x += modes_w + GAP;
    match primitives::group(&mut ui, pos2(x, top), &steps, Material::Float, true) {
        Some(0) => outcome = Some(Outcome::Step(-1)),
        Some(1) => outcome = Some(Outcome::Step(1)),
        _ => {}
    }
    x += steps_w + GAP;
    if close_button.show_at(&mut ui, pos2(x, top)).on_hover_text("Close (Esc)").clicked() {
        outcome = Some(Outcome::Close);
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        outcome = Some(Outcome::Close);
    }
    (outcome, rect)
}

#[cfg(test)]
mod tests {
    use bios_core::Construct;

    use super::{Aligning, FindBar, FindMatch, Mode, find_matches};

    fn construct(sequence: &str, circular: bool) -> Construct {
        Construct { name: "t".into(), circular, sequence: sequence.into(), ..Construct::default() }
    }

    #[test]
    fn a_sequence_is_found_on_both_strands_and_says_which() {
        // GGATC on the plus strand at 2, and its reverse complement GATCC at 9: a minus-strand hit.
        let c = construct("AAGGATCAAGATCCAA", false);
        let found = find_matches(&c, "ggatc");
        let summary: Vec<(usize, usize, &str)> = found.iter().map(|m| (m.start, m.end, m.label.as_str())).collect();
        assert_eq!(summary, [(2, 6, "5 bp"), (9, 13, "5 bp · minus strand")]);
    }

    #[test]
    fn a_palindrome_is_one_site_and_names_no_strand() {
        let found = find_matches(&construct("AAGAATTCAA", false), "GAATTC");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "6 bp");
    }

    #[test]
    fn an_enzyme_name_finds_its_sites_and_through_the_origin_of_a_circle() {
        let found = find_matches(&construct("ATTCAAAAAAAAAAGA", true), "EcoRI");
        assert_eq!(found.iter().map(|m| (m.start, m.end, m.label.as_str())).collect::<Vec<_>>(), [(14, 3, "EcoRI")]);
    }

    #[test]
    fn under_two_bases_nothing_is_searched_and_the_tally_says_what_is_true() {
        let c = construct("AAACCCAAACCC", false);
        assert!(find_matches(&c, "a").is_empty());
        assert!(find_matches(&c, "   ").is_empty());
        let mut bar = FindBar::new(Some("AAAC".into()));
        bar.mode = Mode::Exact;
        let none = Aligning::default();
        let found = find_matches(&c, &bar.query);
        assert_eq!(bar.count(&found, &none), "1 / 2");
        bar.index = 1;
        assert_eq!(bar.count(&found, &none), "2 / 2");
        bar.query = "TTTT".into();
        assert_eq!(bar.count(&find_matches(&c, &bar.query), &none), "No matches");
        bar.query.clear();
        assert_eq!(bar.count(&[], &none), "");
    }

    #[test]
    fn alignment_is_the_default_and_its_tally_says_what_is_true_right_now() {
        let mut bar = FindBar::new(Some("ACGTACGTAC".into()));
        assert_eq!(bar.mode, Mode::Alignment);
        assert!(bar.aligns());
        let hit = FindMatch { start: 0, end: 9, forward: true, label: String::new() };
        assert_eq!(bar.count(&[], &Aligning { pending: true, ..Aligning::default() }), "aligning…");
        assert_eq!(bar.count(std::slice::from_ref(&hit), &Aligning { capped: true, ..Aligning::default() }), "1 / 1+");
        assert_eq!(bar.count(&[], &Aligning { error: Some("could not align".into()), ..Aligning::default() }), "could not align");
        assert_eq!(bar.count(&[], &Aligning { too_long: Some(5306), ..Aligning::default() }), "Find aligns up to 5,306 bases here");
        assert_eq!(bar.count(&[], &Aligning::default()), "No matches");
        // An enzyme's name is that enzyme's sites in either mode.
        bar.query = "EcoRI".into();
        assert!(!bar.aligns());
        assert_eq!(bar.count(&[hit], &Aligning { capped: true, ..Aligning::default() }), "1 / 1");
    }

    #[test]
    fn a_query_too_short_to_align_is_found_exactly_and_says_so() {
        let c = construct("AAGCGCAAAAGCGCAA", false);
        let mut bar = FindBar::new(Some("gcgc".into()));
        assert_eq!(bar.mode, Mode::Alignment);
        assert!(!bar.aligns(), "five bases or fewer never reach the aligner");
        let found = find_matches(&c, &bar.query);
        assert_eq!(bar.count(&found, &Aligning::default()), "1 / 2 · exact under 6 bases");
        // Exact asked for in so many words needs no explaining.
        bar.mode = Mode::Exact;
        assert_eq!(bar.count(&found, &Aligning::default()), "1 / 2");
        // At six bases it is aligned again.
        bar.mode = Mode::Alignment;
        bar.query = "AGCGCA".into();
        assert!(bar.aligns());
    }
}
