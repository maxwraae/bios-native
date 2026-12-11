//! Finding in the open plasmid: an enzyme's sites, or where a sequence is, on both strands and
//! through the origin. The island asks for it (⌘K, ⌘F) and steps through what it finds (⏎ next,
//! ⇧⏎ previous), selecting each; nothing here draws. It never filters what is drawn.
//!
//! Ported from the web app's `editor/findMatches.ts` (`findMatches`, the Exact path 67-132).
//!
//! Close is the default, as Find's alignment was: an imperfect fit is the normal case a researcher
//! is looking at ("a primer from a colleague often does not match perfectly"), and an exact-match
//! tool answers "no" to most real questions. Close finds every place the bases fit letter for
//! letter with up to a quarter of them different (at most ten), or where most of it binds behind
//! a tail, from the aligner's fits, and says how many bases differ.

use bios_core::Construct;
use bios_core::align::AlignOp;
use bios_core::enzymes::{find_cut_sites, get_enzyme};
use bios_core::find_align::{AlignHit, alignment_hits, describe_hit};
use bios_core::search::{SearchOptions, find_binding_sites};
use bios_core::seq::{clean_seq, revcomp};

/// One place the query was found, its span 0-based on the plus strand (`end < start` wraps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindMatch {
    pub start: usize,
    pub end: usize,
    pub forward: bool,
    /// What this landing is: `EcoRI`, or `18 bp · minus strand`.
    pub label: String,
    /// How many of the query's bases differ from the plasmid's here: 0 for an exact place.
    pub differences: usize,
}

/// Every match of `query` in `c`, ascending by start: an enzyme's sites, or where a sequence of at
/// least two bases occurs exactly on either strand (`findMatches`, Exact).
pub fn find_matches(c: &Construct, query: &str) -> Vec<FindMatch> {
    matches_within(c, query)
}

/// The most bases a Close place may have different: a quarter of the query, at least one, at most
/// ten. For 13 bases that is 3, which finds in pUC19 the four places the redesign shows.
pub fn close_budget(bases: usize) -> usize {
    (bases / 4).clamp(1, 10)
}

/// The aligned stretch a Close place needs, at least, to be kept for a long query whose ends do
/// not fit (a primer behind a cloning tail), and how alike the stretch must be.
const CLOSE_CORE: usize = 18;
const CLOSE_IDENTITY: f64 = 0.85;

/// The places the aligner's fits of `query` make in `c`, as Close lists them, best first: each fit
/// that differs from the plasmid in at most [`close_budget`] bases, or whose aligned stretch is
/// long and alike enough to be the query binding with a tail. A fit with no gap is laid over the
/// whole query's footprint, so its overhanging ends count as the bases they differ by.
pub fn close_matches(c: &Construct, query: &str, hits: &[AlignHit]) -> Vec<FindMatch> {
    let n = c.len();
    if n == 0 {
        return Vec::new();
    }
    let budget = close_budget(clean_seq(query.trim()).len());
    let mut out: Vec<FindMatch> = hits
        .iter()
        .filter_map(|h| {
            let a = &h.alignment;
            let (start, end, differences) = match h.gapless_footprint(n, c.circular) {
                Some((start, end)) => {
                    let top = if a.forward { h.oligo.clone() } else { revcomp(&h.oligo) };
                    let theirs = (0..top.len()).filter_map(|k| c.sequence.as_bytes().get((start + k) % n).map(u8::to_ascii_uppercase));
                    let differences = top.bytes().zip(theirs).filter(|(q, t)| q != t).count();
                    (start, end, differences)
                }
                None => {
                    let gaps: usize = a
                        .blocks
                        .iter()
                        .filter(|b| b.op != AlignOp::Match && b.op != AlignOp::Mismatch)
                        .map(|b| b.query_length.max(b.target_length))
                        .sum();
                    (a.start % n, a.end % n, a.mismatch_positions.len() + gaps + a.leading_overhang + a.trailing_overhang)
                }
            };
            let core = h.oligo.len().saturating_sub(a.leading_overhang + a.trailing_overhang);
            let binds = core >= CLOSE_CORE && a.identity >= CLOSE_IDENTITY;
            (differences <= budget || binds).then(|| FindMatch { start, end, forward: a.forward, label: describe_hit(h, Some(n)), differences })
        })
        .collect();
    out.sort_by(|a, b| a.differences.cmp(&b.differences).then(a.start.cmp(&b.start)).then(b.forward.cmp(&a.forward)));
    out.dedup_by(|a, b| (a.start, a.end) == (b.start, b.end));
    out
}

/// Every place of `query` in `c` as `mode` finds it, best first. An enzyme's name is its sites
/// either way. Close aligns here, on this thread: the window aligns off it and hands the fits to
/// [`close_matches`].
pub fn matches(c: &Construct, query: &str, mode: Mode) -> Vec<FindMatch> {
    match mode {
        Mode::Close if !is_enzyme(query) => close_matches(c, query, &alignment_hits(&c.sequence, c.circular, query)),
        _ => find_matches(c, query),
    }
}

fn matches_within(c: &Construct, query: &str) -> Vec<FindMatch> {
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
                FindMatch {
                    start: site.recognition_start,
                    end,
                    forward: site.strand != bios_core::Strand::Reverse,
                    label: enzyme.name.to_string(),
                    differences: 0,
                }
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
            if !b.forward && !palindromic {
                parts.push("minus strand".to_string());
            }
            FindMatch { start: b.start, end: b.end, forward: b.forward, label: parts.join(" · "), differences: 0 }
        })
        .collect();
    out.sort_by(|a, b| a.start.cmp(&b.start).then(b.forward.cmp(&a.forward)));
    out
}

/// How a sequence is found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Close: where it fits with a few bases different, as well as exactly.
    #[default]
    Close,
    Exact,
}

/// Whether the query names an enzyme: then it is that enzyme's sites in either mode.
pub fn is_enzyme(query: &str) -> bool {
    get_enzyme(query.trim()).is_some()
}

/// The search that is live: what was looked for, how, and which of its places is current. The
/// window keeps it with what it found while the island steps through them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindBar {
    pub query: String,
    pub mode: Mode,
    /// Which match is current.
    pub index: usize,
}

impl FindBar {
    pub fn new(query: impl Into<String>, mode: Mode) -> FindBar {
        FindBar { query: query.into(), mode, index: 0 }
    }
}

#[cfg(test)]
mod tests {
    use bios_core::Construct;

    use super::{Mode, close_budget, find_matches, matches};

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
    fn under_two_bases_nothing_is_searched() {
        let c = construct("AAACCCAAACCC", false);
        assert!(find_matches(&c, "a").is_empty());
        assert!(find_matches(&c, "   ").is_empty());
        assert_eq!(find_matches(&c, "AAAC").len(), 2);
    }

    #[test]
    fn close_finds_the_four_places_of_the_redesign_in_puc19_and_says_how_many_differ() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../bios-core/tests/fixtures/pUC19.gb");
        let c = bios_core::genbank::read(&std::fs::read_to_string(path).unwrap()).unwrap();
        let found: Vec<(usize, usize, bool, usize)> =
            matches(&c, "CAGCTGGCGAAAG", Mode::Close).iter().map(|m| (m.start + 1, m.end + 1, m.forward, m.differences)).collect();
        assert_eq!(found, [(306, 318, true, 0), (299, 311, false, 2), (921, 933, true, 3), (2396, 2408, false, 3)]);
        let exact: Vec<(usize, usize)> = matches(&c, "CAGCTGGCGAAAG", Mode::Exact).iter().map(|m| (m.start + 1, m.end + 1)).collect();
        assert_eq!(exact, [(306, 318)]);
        assert_eq!(close_budget(13), 3);
        assert_eq!(close_budget(6), 1);
        assert_eq!(close_budget(400), 10);
    }
}
