//! What a primer's own bases mean against the footprint it sits on.
//!
//! A primer is a footprint and a direction; the oligo to order is the plasmid's bases there unless
//! the primer carries bases of its own in `/sequence`. Those bases need not agree with the
//! plasmid, and need not be as many as the footprint's columns:
//!
//! - As many as the footprint, they stand one on each column. A base that is not what the template
//!   pairs with is a **change**: a mutagenic primer, or a mismatch a search turned up.
//! - More than the footprint, the LAST of them stand on the columns and the rest hang off the 5'
//!   end as a **tail**: a restriction site, a Gibson arm, a barcode. A primer is extended from its
//!   3' end, so that end is the one anchored on the template and a tail is always 5'. A 3' base
//!   that does not pair is a change on its column, never a tail.
//!
//! One module says this so that the engine, the rows and the cards cannot drift apart on it.

use crate::duplex::{AlignRun, AlignRunKind};
use crate::model::{Feature, Strand};
use crate::seq;

/// A primer's oligo laid against the template under its footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// The whole oligo, 5'→3', as it is ordered.
    pub oligo: String,
    /// How many of its 5' bases sit over no template column.
    pub tail: usize,
    /// 1-based places along the whole oligo whose base is not what the template pairs with. A
    /// tail's bases are not among them: they are over nothing to disagree with.
    pub changes: Vec<usize>,
}

impl Laid {
    /// The stretch that anneals, 5'→3': the oligo past its tail.
    pub fn annealed(&self) -> &str {
        self.oligo.get(self.tail..).unwrap_or("")
    }

    /// Whether anything about it departs from the template.
    pub fn departs(&self) -> bool {
        self.tail > 0 || !self.changes.is_empty()
    }
}

/// Cleans a `/sequence` value the way both the file and a person may write it: any spacing, any case.
pub fn clean(said: &str) -> String {
    said.split_whitespace().collect::<String>().to_uppercase()
}

/// Lays `oligo` against `footprint` (the template's bases under the footprint, read 5'→3' on the
/// primer's own strand). Bases beyond the footprint's length hang off the 5' end.
///
/// An oligo SHORTER than its footprint says nothing about which columns it covers, so it is laid
/// with no tail and only the columns it reaches are judged. Callers that take an oligo from a
/// person refuse that case outright; this one does not guess.
pub fn lay(footprint: &str, oligo: &str) -> Laid {
    let oligo = clean(oligo);
    let tail = oligo.len().saturating_sub(footprint.len());
    let changes = oligo
        .bytes()
        .skip(tail)
        .zip(footprint.bytes())
        .enumerate()
        .filter(|(_, (a, b))| !a.eq_ignore_ascii_case(b))
        .map(|(i, _)| i + tail + 1)
        .collect();
    Laid { oligo, tail, changes }
}

/// The template's bases under a feature's footprint, read 5'→3' on the strand it reads.
pub fn footprint_bases(f: &Feature, sequence: &str) -> Option<String> {
    if f.locations().is_some() || f.location_unsupported.is_some() || f.start_fuzzy.is_some() || f.end_fuzzy.is_some() {
        return None;
    }
    let top = if f.wraps() { [sequence.get(f.start..)?, sequence.get(..=f.end)?].concat() } else { sequence.get(f.start..=f.end)?.to_owned() };
    Some(if f.strand == Strand::Reverse { seq::revcomp(&top) } else { top })
}

/// The bases a primer carries of its own, when it carries enough of them to cover its footprint.
/// Fewer than that and they say nothing about which column each one sits on, so they are left alone
/// (a tail written by another program, a footprint changed since).
pub fn own_bases(f: &Feature, sequence_length: usize) -> Option<String> {
    let said = clean(f.note("sequence")?.first()?);
    (!said.is_empty() && said.len() >= f.span(sequence_length)).then_some(said)
}

/// How a primer's oligo lies against the plasmid: its own bases when it has them, else the
/// plasmid's, which pair all along by definition.
pub fn laid(f: &Feature, sequence: &str) -> Option<Laid> {
    let footprint = footprint_bases(f, sequence)?;
    let oligo = own_bases(f, sequence.len()).unwrap_or_else(|| footprint.clone());
    Some(lay(&footprint, &oligo))
}

/// The oligo to order for a primer: its own bases if it carries them, else the plasmid's.
pub fn oligo(f: &Feature, sequence: &str) -> Option<String> {
    laid(f, sequence).map(|l| l.oligo)
}

/// The drawn runs of a primer that sits on a footprint: a 5' tail over no column, then one run a
/// stretch along the footprint, match and change apart. This is what [`crate::duplex`] makes of a
/// real alignment, made instead from a footprint that already says where every base sits, so the
/// rows draw a saved primer exactly as they draw one Find is holding.
///
/// `f` gives the columns and the strand; `laid` its bases. Columns run the strand's way from the
/// footprint's own 5' end, and the tail continues past it in the same direction.
pub fn runs(f: &Feature, laid: &Laid, length: usize) -> Vec<AlignRun> {
    let (Ok(n), true) = (i64::try_from(length), length > 0) else {
        return Vec::new();
    };
    let footprint = laid.annealed().len();
    let forward = f.strand != Strand::Reverse;
    let step: i64 = if forward { 1 } else { -1 };
    // The column the oligo's first ANNEALED base stands on: the low end going forward, the high
    // end going back. Every other column is this plus a signed offset.
    let anchor = i64::try_from(if forward { f.start } else { f.end }).unwrap_or(0);
    let col = |k: usize| -> i64 { anchor.saturating_add(i64::try_from(k).unwrap_or(i64::MAX).saturating_mul(step)).rem_euclid(n) };
    let mut runs = Vec::new();
    if laid.tail > 0 {
        // The tail lies before the anchor on the oligo's own strand, and carries no columns of its
        // own; its first base is the furthest out.
        runs.push(AlignRun {
            kind: AlignRunKind::Overhang,
            paired: false,
            bases: laid.oligo.get(..laid.tail).unwrap_or("").to_string(),
            oligo_start: Some(0),
            length: laid.tail,
            template_length: 0,
            start_col: col(0).saturating_sub(i64::try_from(laid.tail).unwrap_or(0).saturating_mul(step)).rem_euclid(n),
            step,
            off_template: false,
        });
    }
    // One run for each stretch that is all match or all change, so the rows draw them as Find's do.
    let annealed = laid.annealed().as_bytes();
    let changed = |k: usize| laid.changes.contains(&(k + laid.tail + 1));
    let mut k = 0;
    while k < footprint {
        let kind = changed(k);
        let mut end = k + 1;
        while end < footprint && changed(end) == kind {
            end += 1;
        }
        runs.push(AlignRun {
            kind: if kind { AlignRunKind::Mismatch } else { AlignRunKind::Match },
            paired: true,
            bases: String::from_utf8_lossy(annealed.get(k..end).unwrap_or_default()).into_owned(),
            oligo_start: Some(k + laid.tail),
            length: end - k,
            template_length: end - k,
            start_col: col(k),
            step,
            off_template: false,
        });
        k = end;
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_oligo_as_long_as_its_footprint_stands_one_base_on_each_column() {
        let laid = lay("ACGTACGT", "ACGTACGT");
        assert_eq!(laid.tail, 0);
        assert!(laid.changes.is_empty());
        assert!(!laid.departs());
    }

    #[test]
    fn a_base_that_is_not_the_templates_is_a_change_at_its_place_along_the_oligo() {
        let laid = lay("ACGTACGT", "ACGTTCGT");
        assert_eq!(laid.changes, vec![5]);
        assert_eq!(laid.tail, 0);
    }

    #[test]
    fn bases_beyond_the_footprint_hang_off_the_five_prime_end_and_are_not_changes() {
        let laid = lay("ACGTACGT", "GAATTCACGTACGT");
        assert_eq!(laid.tail, 6);
        assert!(laid.changes.is_empty(), "a tail is over no column, so it disagrees with nothing");
        assert_eq!(laid.annealed(), "ACGTACGT");
        assert!(laid.departs());
    }

    #[test]
    fn a_tail_and_a_change_are_counted_along_the_whole_oligo() {
        let laid = lay("ACGTACGT", "GAATTCACGTTCGT");
        assert_eq!(laid.tail, 6);
        assert_eq!(laid.changes, vec![11], "the fifth annealed base is the eleventh of the oligo");
    }

    #[test]
    fn an_oligo_shorter_than_its_footprint_is_laid_without_guessing_a_tail() {
        let laid = lay("ACGTACGT", "ACGT");
        assert_eq!(laid.tail, 0);
        assert!(laid.changes.is_empty());
    }

    #[test]
    fn spacing_and_case_are_cleaned_off_what_a_file_or_a_person_wrote() {
        assert_eq!(clean(" acgt acgt\n"), "ACGTACGT");
        assert_eq!(lay("ACGTACGT", "acgt acgt").changes, Vec::<usize>::new());
    }

    /// A primer_bind over `start..=end` on `strand`, carrying `oligo` as its own bases.
    fn primer(start: usize, end: usize, strand: Strand, oligo: &str) -> Feature {
        Feature {
            name: "p".into(),
            kind: "primer_bind".into(),
            start,
            end,
            strand,
            segments: vec![crate::model::Segment::new(start, end)],
            notes: vec![("sequence".into(), vec![oligo.to_string()])],
            start_fuzzy: None,
            end_fuzzy: None,
            location_operator: None,
            location_unsupported: None,
        }
    }

    /// The columns a run covers, in the order it walks them.
    fn columns(run: &AlignRun) -> Vec<i64> {
        (0..run.length.max(run.template_length) as i64).map(|k| run.start_col + k * run.step).collect()
    }

    #[test]
    fn a_forward_primers_tail_stands_before_the_low_end_of_its_footprint() {
        // Anneals on 10..=19 reading up; four bases of tail hang off the 5' end, to the left.
        let f = primer(10, 19, Strand::Forward, "TTTTACGTACGTAC");
        let laid = lay("ACGTACGTAC", "TTTTACGTACGTAC");
        assert_eq!(laid.tail, 4);
        let runs = runs(&f, &laid, 40);
        let tail = runs.first().expect("a tail run");
        assert_eq!(tail.kind, AlignRunKind::Overhang);
        assert_eq!(columns(tail), vec![6, 7, 8, 9], "it continues to the left, its first base furthest out");
        assert_eq!(tail.bases, "TTTT");
        assert_eq!(runs.get(1).map(columns).map(|c| (c.first().copied(), c.last().copied())), Some((Some(10), Some(19))));
    }

    #[test]
    fn a_reverse_primers_tail_stands_past_the_high_end_of_its_footprint() {
        // A reverse primer's 5' end is at the HIGH coordinate, so its tail runs the other way.
        let f = primer(10, 19, Strand::Reverse, "TTTTACGTACGTAC");
        let laid = lay("ACGTACGTAC", "TTTTACGTACGTAC");
        let runs = runs(&f, &laid, 40);
        let tail = runs.first().expect("a tail run");
        assert_eq!(tail.kind, AlignRunKind::Overhang);
        assert_eq!(columns(tail), vec![23, 22, 21, 20], "it continues to the right, its first base furthest out");
        assert_eq!(runs.get(1).map(columns).map(|c| (c.first().copied(), c.last().copied())), Some((Some(19), Some(10))));
    }

    #[test]
    fn a_change_breaks_the_annealed_stretch_into_runs_the_rows_can_colour() {
        let f = primer(10, 19, Strand::Forward, "ACGTTCGTAC");
        let laid = lay("ACGTACGTAC", "ACGTTCGTAC");
        assert_eq!(laid.changes, vec![5]);
        let kinds: Vec<(AlignRunKind, Vec<i64>)> = runs(&f, &laid, 40).iter().map(|r| (r.kind, columns(r))).collect();
        assert_eq!(kinds.len(), 3, "match, the one change, match: {kinds:?}");
        assert_eq!(kinds.get(1).map(|(kind, cols)| (*kind, cols.clone())), Some((AlignRunKind::Mismatch, vec![14])));
    }

    #[test]
    fn a_tail_longer_than_the_plasmid_is_laid_without_panicking() {
        let f = primer(0, 3, Strand::Forward, &"A".repeat(200));
        let laid = lay("ACGT", &"A".repeat(200));
        assert_eq!(laid.tail, 196);
        assert!(!runs(&f, &laid, 8).is_empty(), "it still lays out, wrapped, rather than falling over");
    }
}
