//! Checking a plan by asking questions it cannot answer for itself.
//!
//! The method said what each end carries and how much of it survives the tube, and `assemble` read
//! those and produced a molecule. A check that read the same bookkeeping again would only agree
//! with itself. So nothing here looks at a carry, a `keep`, or anything else the method declared.
//!
//! **Every piece's own bases are in the product.** Searched for, through the origin. This is the
//! one check that applies to every method there is, and it catches a piece dropped, reversed, or
//! mangled by arithmetic — including a tail the method said would be cut off and that was not.
//!
//! **The ordered strings rejoin by themselves.** Where no end has a tail an enzyme takes off, the
//! strings a supplier would be sent are the whole product, so they can be put back together by
//! SEARCHING for what they share, the way `AssemblyPlan::rebuild` already does elsewhere. An arm
//! sized wrongly shows up as a join that cannot be found. Where a tail IS consumed — Golden Gate,
//! restriction — the ordered string is deliberately not the product, so this check does not apply
//! and says so rather than passing quietly.
//!
//! **A second engine.** `pcr::predict_pcr_product` has its own coordinate model and does the
//! inverse-PCR unwrap itself. It is what catches a change split across two primer tails and
//! reassembled in the wrong order — the easiest mistake in whole-plasmid mutagenesis and the
//! hardest to see by eye.

use crate::gibson::extract_junction_overlap;
use crate::model::Construct;
use crate::pcr::{PcrInput, PcrPrediction, predict_pcr_product};
use crate::plan::kernel::{Carry, Piece, Source};
use crate::plan::{Check, Plan};

/// The shortest and longest stretch two pieces may be joined on when rejoining by search.
const JOIN_MIN: i64 = super::kernel::EVIDENCE_MIN as i64;
const JOIN_MAX: i64 = 120;

pub fn check(plan: &Plan, parent: &Construct) -> Check {
    let Some(child) = &plan.child else { return Check::default() };
    let mut out = Check::default();

    // THE CHECK THAT APPLIES TO EVERY METHOD. A piece whose own bases are not in the product was
    // dropped or mangled, whatever the method believes.
    match every_piece_is_in(plan, &child.sequence) {
        Ok(()) => out.pieces_present = true,
        Err(why) => {
            out.rebuild_note = Some(why);
            out.second_engine = second_engine(plan, parent, &child.sequence);
            return out;
        }
    }

    match rebuild(plan) {
        Ok(rebuilt) => {
            out.rebuilt_matches = same_circle(&rebuilt, &child.sequence);
            out.rebuilt = Some(rebuilt);
        }
        Err(why) => out.rebuild_note = Some(why),
    }
    out.second_engine = second_engine(plan, parent, &child.sequence);
    out
}

/// Is every piece's own stretch somewhere on the product?
///
/// `middle` is the piece's own DNA, with no carry on either side, so this is independent of every
/// number the method chose. A method that claims a tail is cut off and leaves it on fails here,
/// because the product then holds bases between two pieces that belong to neither.
fn every_piece_is_in(plan: &Plan, product: &str) -> Result<(), String> {
    let doubled = format!("{}{}", product.to_uppercase(), product.to_uppercase());
    let mut total = 0usize;
    for piece in &plan.pieces {
        if piece.middle.is_empty() {
            continue;
        }
        total += piece.middle.len();
        if !doubled.contains(&piece.middle.to_uppercase()) {
            return Err(format!(
                "\"{}\" is {} bp and its own bases are not in the {} bp plasmid this plan claims to make",
                piece.name,
                piece.middle.len(),
                product.len()
            ));
        }
    }
    if total > product.len() {
        return Err(format!("the pieces hold {total} bp between them and the plasmid claimed is only {} bp", product.len()));
    }
    Ok(())
}

/// Does any end have a tail an enzyme in the tube takes off?
///
/// Where one does, the string a supplier is sent is deliberately NOT what the product reads, so
/// rejoining the ordered strings cannot be expected to give the product.
fn tails_are_consumed(plan: &Plan) -> bool {
    plan.pieces.iter().any(|p| matches!(p.left.carry, Carry::Tail { .. }) || matches!(p.right.carry, Carry::Tail { .. }))
}

/// The shortest stretch any two ends share, or `None` when none of them shares anything.
fn shortest_join(plan: &Plan) -> Option<usize> {
    let mut shortest = None;
    for piece in &plan.pieces {
        for end in [&piece.left, &piece.right] {
            let n = end.carry_bases.len();
            if n > 0 && shortest.is_none_or(|s| n < s) {
                shortest = Some(n);
            }
        }
    }
    shortest
}

/// Put the ordered strings back together the way the reaction does, by searching for the joins.
fn rebuild(plan: &Plan) -> Result<String, String> {
    if tails_are_consumed(plan) {
        return Err("this method's pieces carry tails an enzyme takes off in the tube, so the strings a supplier is sent are not the product and cannot be rejoined into it".to_string());
    }
    // A join of three or four bases is not evidence. Searching for one finds it in any sequence by
    // chance, so a method whose junctions are that short cannot be checked this way — and saying
    // so is the point: a check that cannot discriminate must not report a pass OR a failure.
    if let Some(short) = shortest_join(plan).filter(|n| (*n as i64) < JOIN_MIN) {
        return Err(format!(
            "this method's junctions are {short} bases, and a stretch that short is found in any sequence by chance, so rejoining the ordered strings cannot tell a right plan from a wrong one"
        ));
    }
    let strands: Vec<String> = plan.pieces.iter().map(Piece::strand).collect();
    let mut built = strands.first().ok_or_else(|| "there are no pieces".to_string())?.clone();

    for next in strands.iter().skip(1) {
        let shared = extract_junction_overlap(&built, next, JOIN_MIN, JOIN_MAX);
        // Nothing shared is a real answer: blunt pieces are abutted, and that is how they join.
        let rest = next.get(shared.len()..).unwrap_or("");
        built = format!("{built}{rest}");
    }
    // Closing the ring is the same join, between the two ends of what is now one strand. On a ring
    // of one that is the only join there is, which is exactly what self-closure means.
    let closing = extract_junction_overlap(&built, &built, JOIN_MIN, JOIN_MAX);
    let keep = built.len().saturating_sub(closing.len());
    Ok(built.get(..keep).unwrap_or("").to_string())
}

/// A different engine, run on the parent as it was.
fn second_engine(plan: &Plan, parent: &Construct, child: &str) -> Option<Result<(), String>> {
    // Only a piece amplified off THE PARENT can be checked here: this engine is handed the
    // parent's bases, and running it against a piece amplified from an insert would refuse a
    // correct plan for annealing to the wrong molecule. A method with several PCRs gets the one
    // that can be checked, which is the one that matters — it carries the opening.
    let piece = plan.pieces.iter().find(|p| matches!(&p.source, Source::Amplify { template, .. } if template == &parent.name))?;
    let Source::Amplify { oligos: (f, r), .. } = piece.source else { return None };
    let forward = plan.oligos.get(f)?;
    let reverse = plan.oligos.get(r)?;
    if forward.primer.anneal.is_empty() || reverse.primer.anneal.is_empty() {
        return Some(Err("a primer in this plan has no annealing region, so the PCR cannot be predicted".to_string()));
    }

    let input = PcrInput {
        sequence: parent.sequence.clone(),
        circular: parent.circular,
        forward: forward.primer.as_pcr_primer(&forward.name),
        reverse: reverse.primer.as_pcr_primer(&reverse.name),
    };
    match predict_pcr_product(&input) {
        PcrPrediction::Refused { reasons, .. } => Some(Err(format!("the PCR was refused: {}", reasons.join("; ")))),
        // A ring of ONE closes on itself, so the product IS the child and the comparison is
        // circular. Anywhere else the PCR makes one piece among several, and what it has to match
        // is that piece: comparing it to the child would be comparing a part to a whole.
        PcrPrediction::Product { product, .. } if plan.pieces.len() == 1 => {
            if same_circle(&product.sequence, child) {
                Some(Ok(()))
            } else {
                Some(Err(format!("the predicted product closes into {} bp, and the planned plasmid is {} bp", product.sequence.len(), child.len())))
            }
        }
        PcrPrediction::Product { product, .. } => {
            let planned = piece.strand();
            if product.sequence.eq_ignore_ascii_case(&planned) {
                Some(Ok(()))
            } else {
                Some(Err(format!("the predicted product is {} bp and the piece the plan asks for is {} bp", product.sequence.len(), planned.len())))
            }
        }
    }
}

/// The same circular molecule, whatever base either one calls first.
///
/// Doubling one and searching for the other is exact for equality and says nothing about where the
/// origin sits, which is the right test: a plasmid whose origin moved is the same plasmid.
fn same_circle(a: &str, b: &str) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return a == b;
    }
    let a = a.to_uppercase();
    let b = b.to_uppercase();
    format!("{a}{a}").contains(&b)
}
