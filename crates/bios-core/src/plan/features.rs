//! Which features the child carries.
//!
//! A ring of pieces is not an edit, so `edits.rs` cannot map features across one: there is no
//! single insertion point, and a piece may come from anywhere on the parent or from nothing at
//! all. What IS true of every method is narrower, and enough: **a piece's `middle` is a stretch of
//! some molecule, and where that molecule is the parent, the features on that stretch come with
//! it.**
//!
//! So nothing here reads a coordinate the method chose. It SEARCHES — where the piece's own bases
//! sit on the parent, and where they sit on the product. The difference between those two is that
//! piece's offset, and a parent feature lying inside that piece moves by exactly that.
//!
//! **A feature may run off the end of its piece, and whether it survives turns on one question:
//! was anything it annotated thrown away?** If the piece that carries on from where this one stops
//! is the piece holding the parent's very next base, then nothing of the feature was lost — bases
//! may have been *added* between them, and a feature with new DNA inside it is still that feature,
//! longer. That is the commonest edit there is: a point change inside a coding sequence. But if no
//! piece carries on from there, the opening cut the feature, and it is dropped and reported —
//! because half a coding sequence annotated as a whole one reads as correct, which is worse than
//! no annotation at all.
//!
//! A joined location, an uncertain end, or a location Bios could not interpret is never moved;
//! `edits.rs` refuses to move those too.

use crate::edits::{FeatureDelta, TruncatedFeature};
use crate::model::{Construct, Feature, Segment, Strand};
use crate::plan::kernel::{Carry, End, Piece, Seam, Side};

/// A piece's own bases, found on the parent and found on the product.
struct Placement {
    at_parent: usize,
    at_child: usize,
    len: usize,
}

/// The features the product carries, and what became of the parent's.
pub fn carried(parent: &Construct, pieces: &[Piece], product: &str) -> (Vec<Feature>, FeatureDelta) {
    let mut out: Vec<Feature> = Vec::new();
    let mut delta = FeatureDelta::default();
    let (plen, clen) = (parent.sequence.len(), product.len());
    if plen == 0 || clen == 0 {
        return (out, delta);
    }

    let mut places: Vec<Placement> = Vec::new();
    for piece in pieces {
        if piece.middle.is_empty() {
            continue;
        }
        let Some(at_child) = only_at(product, &piece.middle) else { continue };
        match only_at(&parent.sequence, &piece.middle) {
            Some(at_parent) => places.push(Placement { at_parent, at_child, len: piece.middle.len() }),
            // Not the parent's DNA, so there is nothing to carry across. It gets a feature of its
            // own name instead: a child whose new DNA is unmarked is one nobody can read later.
            None => {
                let made = named(&piece.name, at_child, piece.middle.len(), clen);
                delta.added.push(made.clone());
                out.push(made);
            }
        }
    }

    for f in &parent.features {
        if !movable(f) {
            delta.removed.push(f.clone());
            continue;
        }
        match shift(f, plen, clen, &places) {
            Some((moved, grew)) => {
                if grew > 0 {
                    // Bases were added inside it. No annotated base was lost getting here — the
                    // walk only steps to the piece holding the parent's next base — so this is a
                    // feature that grew, not one that was damaged.
                    delta.truncated.push(TruncatedFeature { before: f.clone(), after: moved.clone(), lost_bases: 0, bridged: true });
                } else if moved.start != f.start || moved.end != f.end {
                    delta.shifted.push(moved.clone());
                }
                out.push(moved);
            }
            None => delta.removed.push(f.clone()),
        }
    }
    out.sort_by_key(|f| (f.start, f.end));
    (out, delta)
}

/// Where `needle` sits on circular `haystack` — but only when it sits in exactly one place.
///
/// One place is the whole point. A stretch that occurs twice offers two offsets, and picking one
/// would annotate the product from a guess. A repeat is rare and entirely real, and the right
/// answer there is to carry nothing across that piece rather than something wrong.
fn only_at(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let hay = haystack.to_uppercase();
    let find = needle.to_uppercase();
    let doubled = format!("{hay}{hay}");
    let mut found: Option<usize> = None;
    let mut from = 0usize;
    // Only a start inside the first copy is a distinct placement on the ring; one past it is the
    // same placement counted twice.
    while let Some(i) = doubled.get(from..).and_then(|rest| rest.find(&find)) {
        let at = from + i;
        if at >= hay.len() {
            break;
        }
        if found.is_some() {
            return None;
        }
        found = Some(at);
        from = at + 1;
    }
    found
}

/// Is this feature one that may be moved at all?
fn movable(f: &Feature) -> bool {
    f.segments.len() <= 1 && f.start_fuzzy.is_none() && f.end_fuzzy.is_none() && f.location_unsupported.is_none()
}

/// Does this placement hold that base of the parent?
fn holds(p: &Placement, pos: usize, plen: usize) -> bool {
    ((pos as i64 - p.at_parent as i64).rem_euclid(plen as i64) as usize) < p.len
}

/// The feature on the product, and how many bases were added inside it.
///
/// `None` when it cannot be followed all the way through: some of what it annotated is not on the
/// product at all.
fn shift(f: &Feature, plen: usize, clen: usize, places: &[Placement]) -> Option<(Feature, usize)> {
    if f.start >= plen || f.end >= plen {
        return None;
    }
    let covers = f.span(plen);
    let first = places.iter().position(|p| holds(p, f.start, plen))?;
    let begin = (f.start as i64 - places[first].at_parent as i64).rem_euclid(plen as i64) as usize;
    let start = (places[first].at_child + begin) % clen;

    let mut at = first;
    // How many of the feature's own bases this placement still supplies, and how many are left.
    let mut supplies = places[at].len.checked_sub(begin)?;
    let mut left = covers;
    let mut added = 0usize;

    // At most one step per placement, and then one more to close a ring on itself.
    for _ in 0..=places.len() {
        if left <= supplies {
            let into = places[at].len - supplies + left - 1;
            let end = (places[at].at_child + into) % clen;
            let mut moved = f.clone();
            moved.start = start;
            moved.end = end;
            // A simple span keeps its one segment; a feature that had none keeps none.
            moved.segments = if f.segments.is_empty() { Vec::new() } else { vec![Segment::new(start, end)] };
            return Some((moved, added));
        }
        left -= supplies;
        // The feature runs on past this piece. Only the piece holding the parent's very NEXT base
        // may carry it: anything else means the bases in between are gone, and this feature with
        // them.
        let next_base = (places[at].at_parent + places[at].len) % plen;
        let next = places.iter().position(|p| p.at_parent == next_base)?;
        // Whatever sits between them on the product is new DNA inside the feature.
        let after = (places[at].at_child + places[at].len) % clen;
        added += (places[next].at_child as i64 - after as i64).rem_euclid(clen as i64) as usize;
        at = next;
        supplies = places[at].len;
    }
    None
}

/// The feature a piece of new DNA gets: its own name, and nothing claimed about what it does.
fn named(name: &str, at: usize, span: usize, clen: usize) -> Feature {
    Feature {
        name: name.to_string(),
        kind: "misc_feature".to_string(),
        start: at,
        end: (at + span - 1) % clen,
        strand: Strand::Forward,
        segments: Vec::new(),
        notes: Vec::new(),
        start_fuzzy: None,
        end_fuzzy: None,
        location_operator: None,
        location_unsupported: None,
    }
}

/// THE OVERLAPS, WRITTEN ONTO THE CHILD.
///
/// A junction is neither something the child inherited nor a piece of new DNA. It is the stretch
/// two pieces SHARE, and it is the method itself: the thing a reader has to look at to believe
/// the assembly. The Build place draws it from the plan, which is no use a fortnight later, when
/// what is in front of somebody is the plasmid. So the child carries its own joins, and they go
/// out through GenBank to whatever tool opens the file next.
///
/// Not directional, because an overlap is double-stranded and belongs to both pieces; the note
/// says the one thing a position cannot, which is how warm it was solved to.
///
/// A BLUNT JOIN IS LEFT OUT. Nothing is read there at all, so there is no stretch to annotate,
/// and a feature of no bases would say two pieces meet where they merely touch.
///
/// AND IT IS CALLED WHAT IT IS. A stretch the two pieces SHARE is an overlap; new DNA where two
/// ends abut — the halves of a change riding on a divergent primer pair — is a junction, and
/// calling that an overlap would say the pieces have a stretch in common when what they have is a
/// bond. Which it is comes from the end's own `Carry`, never from how the bases read.
pub fn overlaps(pieces: &[Piece], seams: &[Seam], clen: usize) -> Vec<Feature> {
    if clen == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for seam in seams {
        let reads = seam.reads.chars().count();
        if reads == 0 {
            continue;
        }
        let shared = upstream(pieces, seam).is_none_or(|end| !matches!(end.carry, Carry::Seam { .. }));
        let start = seam.child_start.rem_euclid(clen as i64) as usize;
        let mut made = named(&tells_it_apart(seam, reads, shared), start, reads, clen);
        made.notes =
            vec![("note".to_string(), vec![format!("bios-description: {}", describes(pieces, seam, reads)), format!("bios-category: {SCAFFOLD}")])];
        out.push(made);
    }
    out
}

/// The longest an overhang may be and still be spelled out in a feature's own name.
///
/// A Type IIS fusion site is four bases and a sticky end four or six; past that it is a homology
/// arm, and a label is not where anybody reads twenty-six bases of one.
const SPELLED: usize = 8;

/// What tells this join from the next one on the same plasmid.
///
/// A Golden Gate ring carries four of these and they ARE the design; four features all named
/// "overlap" say that there are four and nothing whatever about any of them.
///
/// THE NAME'S LENGTH TRACKS THE FEATURE'S. A bar only carries a name that fits inside it — and
/// rightly: half a word on a four-base bar is worse than no word. So a four-base overhang is
/// named by its own bases, which is both the most a bar that size can hold and the whole of what
/// there is to know; and a twenty-six base homology arm, which has room, is named by the two
/// numbers anybody actually checks it on, because nobody reads twenty-six letters off a map.
/// The note carries the full sentence either way, and goes out through GenBank with it.
fn tells_it_apart(seam: &Seam, reads: usize, shared: bool) -> String {
    if reads <= SPELLED {
        return seam.reads.to_ascii_uppercase();
    }
    let said = if shared { "overlap" } else { "junction" };
    match seam.tm {
        Some(tm) => format!("{said} \u{b7} {reads} bp \u{b7} {tm:.1} \u{b0}C"),
        None => format!("{said} \u{b7} {reads} bp"),
    }
}

/// The end this junction is made at, on the piece that runs into it.
fn upstream<'a>(pieces: &'a [Piece], seam: &Seam) -> Option<&'a End> {
    let (which, side) = seam.from;
    pieces.get(which).map(|piece| match side {
        Side::Left => &piece.left,
        Side::Right => &piece.right,
    })
}

/// What a join is said to be, so that every join on the plasmid draws alike whatever it is named.
///
/// A four-base fusion site is named by its own bases and a twenty-six base homology arm by its
/// numbers, because that is what fits on each. Nothing may be read into that difference: the
/// colour comes from what the join IS, stated here, and never from how long its name happens to
/// be.
const SCAFFOLD: &str = "scaffold";

/// Everything about one join, in a sentence: how much of it there is and what kind of end it is,
/// which enzyme left it, which two pieces it holds together, how warm it melts, and — only where
/// the stretch is long enough for the question to mean anything — whether those bases turn up
/// anywhere else on the plasmid they have just made.
///
/// A BAR CARRIES ONLY A NAME THAT FITS INSIDE IT, and `BsaI` will not fit on four bases. So this
/// is where a fusion site says which enzyme made it and which two parts it joins, and it is the
/// reason the name may stay as short as the bar it sits on. It goes out through GenBank with the
/// feature.
fn describes(pieces: &[Piece], seam: &Seam, reads: usize) -> String {
    let mut said = format!("{reads} bp {}", what_it_is(pieces, seam));
    if let Some(enzyme) = made_by(pieces, seam) {
        said.push_str(&format!(", left by {enzyme}"));
    }
    if let Some((from, to)) = between(pieces, seam) {
        said.push_str(&format!(", where {from} runs into {to}"));
    }
    match seam.tm {
        Some(tm) => said.push_str(&format!(". Tm {tm:.1} \u{b0}C.")),
        None => said.push('.'),
    }
    match seam.unambiguous() {
        Some(true) => said.push_str(" These bases are found nowhere else on this plasmid."),
        Some(false) => said.push_str(" These bases are found elsewhere on this plasmid too."),
        None => {}
    }
    said
}

/// What kind of end this join was made at, from the ends' own `Carry` and never from how the bases
/// read. A blunt join never reaches here: nothing is read at it, so `overlaps` leaves it out.
///
/// BOTH ENDS ARE ASKED, because only one of them need know. Gibson puts the whole homology arm on
/// the insert and leaves the backbone's ends bare, so the upstream end of the first seam carries
/// nothing at all — and reading that end alone called a 26 bp homology arm a bare junction while
/// the feature's own name called it an overlap. A join is whatever the more particular of its two
/// ends says it is.
fn what_it_is(pieces: &[Piece], seam: &Seam) -> &'static str {
    let said = |end: Option<&End>| match end.map(|end| &end.carry) {
        Some(Carry::Tail { .. }) => Some("fusion site"),
        Some(Carry::AsCut) => Some("sticky end"),
        Some(Carry::Neighbour { .. }) => Some("homology arm"),
        Some(Carry::Seam { .. }) => Some("of new DNA"),
        _ => None,
    };
    said(upstream(pieces, seam)).or_else(|| said(downstream(pieces, seam))).unwrap_or("junction")
}

/// The enzyme that left this join, where either end names one: the enzyme in the tube that takes a
/// Type IIS tail off, or the one that cut the molecule. The method chose the sites and says so, so
/// nothing here reads an enzyme back out of the bases — `AATT` is EcoRI's overhang and MfeI's too.
fn made_by<'a>(pieces: &'a [Piece], seam: &Seam) -> Option<&'a str> {
    let named = |end: Option<&'a End>| end.and_then(|end| end.made_by.as_deref());
    named(upstream(pieces, seam)).or_else(|| named(downstream(pieces, seam)))
}

/// The end this junction is made at, on the piece that runs out of it.
fn downstream<'a>(pieces: &'a [Piece], seam: &Seam) -> Option<&'a End> {
    let (which, side) = seam.to;
    pieces.get(which).map(|piece| match side {
        Side::Left => &piece.left,
        Side::Right => &piece.right,
    })
}

/// The two pieces this join holds together. `None` on a ring of one, where both ends are the same
/// piece's and naming it twice would say less than saying nothing.
fn between<'a>(pieces: &'a [Piece], seam: &Seam) -> Option<(&'a str, &'a str)> {
    let (from, to) = (seam.from.0, seam.to.0);
    if from == to {
        return None;
    }
    Some((pieces.get(from)?.name.as_str(), pieces.get(to)?.name.as_str()))
}
