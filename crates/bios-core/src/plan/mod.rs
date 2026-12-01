//! Planning a cloning job: what to make, what to buy, and what to combine with what.
//!
//! **A child is a ring of pieces.** You obtain a piece by cutting something, by amplifying
//! something, or by buying it; every piece has two ends; and a method is defined entirely by how
//! ends are made and when two ends fit. A ring of ONE piece, whose two ends join each other, is
//! self-closure — so whole-plasmid mutagenesis needs no special case, it is a ring of one.
//!
//! **No method is named in this code.** There is no `Gibson` variant and no `Q5` variant. The
//! enums are mechanisms — copy the neighbour's bases, carry new bases on a tail, take what the
//! enzyme left — and a method is a file that chooses among them. See [`method`].

pub mod features;
pub mod kernel;
pub mod rows;
pub mod script;
pub mod simulate;
pub mod skills;

use crate::edits::FeatureDelta;
use crate::model::{Construct, Feature};
use crate::plan::kernel::{Piece, Reaction, Seam};
use crate::primer_design::DesignedPrimer;

pub use script::{Assembled, Method, MethodError, compile};

/// The methods Bios ships, each one a script and none of them named in Bios's code.
///
/// They are compiled in, so `bios-core` keeps its promise to do no I/O. A method a person writes
/// is read by exactly the same compiler and runs with exactly the same skills: there is nothing a
/// shipped method can do that one of theirs cannot.
pub fn builtin_methods() -> &'static [(&'static str, &'static str)] {
    &[
        ("gibson", include_str!("methods/gibson.rn")),
        ("q5", include_str!("methods/q5.rn")),
        ("golden-gate", include_str!("methods/golden-gate.rn")),
        ("restriction", include_str!("methods/restriction.rn")),
        ("user", include_str!("methods/user.rn")),
        ("gateway", include_str!("methods/gateway.rn")),
        ("lcr", include_str!("methods/lcr.rn")),
    ]
}

pub fn builtin_method(name: &str) -> Option<&'static str> {
    builtin_methods().iter().find(|(n, _)| *n == name).map(|(_, text)| *text)
}

/// Where the change goes. 1-based inclusive, as every parameter a person or an agent gives is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Where {
    Enzymes {
        names: [String; 2],
        arc: Option<crate::gibson::OpeningArc>,
        keep_sites: bool,
    },
    /// This stretch leaves. `from > to` wraps a circular parent.
    Span {
        from: i64,
        to: i64,
    },
    /// The new DNA goes after this base; 0 means before the first.
    After(i64),
    /// Nothing is cut out: the whole molecule is the template.
    Whole,
}

/// One thing to put in. No arms, no sites, no position: an insert knows none of that, which is
/// what lets the same insert be used with a different method, or in a different parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insert {
    pub name: String,
    pub bases: String,
}

/// An oligo to buy.
#[derive(Clone, Debug, PartialEq)]
pub struct Oligo {
    pub name: String,
    pub primer: DesignedPrimer,
    /// What the method file calls this kind of oligo.
    pub what: String,
}

/// The plasmid this plan makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub sequence: String,
    pub circular: bool,
    /// Carried by `edits.rs`, never by a hand-written carry: a hand-written one once deleted
    /// every feature touching a cut boundary.
    pub features: Vec<Feature>,
    pub delta: FeatureDelta,
}

/// What a method refused, in the method's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The limit's name as the file gave it; empty when the refusal is Bios's own.
    pub limit: String,
    pub measured: i64,
    pub allowed: i64,
    pub says: String,
    /// Methods the file names as the way to do it instead.
    pub instead: Vec<String>,
}

/// What the simulation found. See [`simulate`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    /// The ordered strings put back together the way the reaction does it.
    pub rebuilt: Option<String>,
    /// Why that could not be done: a seam with no shared stretch, a degenerate oligo.
    pub rebuild_note: Option<String>,
    /// The rebuild against the child, as circular molecules: a different origin is not a
    /// difference.
    pub rebuilt_matches: bool,
    /// A second engine's verdict — the PCR predictor, or the ligation simulator. `None` when
    /// none applies, `Some(Err(..))` when it disagreed or could not be run.
    pub second_engine: Option<Result<(), String>>,
    /// Is every piece's own stretch of DNA somewhere on the product?
    ///
    /// The one check that applies to EVERY method, and the reason it is separate: rejoining the
    /// ordered strings cannot work for a method whose tails an enzyme takes off in the tube, so
    /// `rebuilt_matches` is unreachable for Golden Gate and restriction by construction. Treating
    /// that as a failure said those methods did not work when what had happened is that one check
    /// of three does not apply to them.
    pub pieces_present: bool,
}

impl Check {
    /// Did everything that could be checked about this plan pass?
    pub fn sound(&self) -> bool {
        self.pieces_present && self.rebuilt_matches == self.rebuilt.is_some() && !matches!(self.second_engine, Some(Err(_)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The method that made this, by its own name.
    pub method: String,
    /// Ring order, starting from the piece that keeps the parent's origin.
    pub pieces: Vec<Piece>,
    /// Where each of those pieces lands on the child, in the same order: 0-based inclusive, and
    /// `from > to` runs through the origin. Empty when the method refused, because then there is
    /// no child for anything to land on.
    ///
    /// This is the one place the plan reports a position rather than bases, and it is a position
    /// on the CHILD — what the pieces make — never a claim about where they came from. Neighbours
    /// overlap wherever their join is a stretch they share.
    pub places: Vec<(i64, i64)>,
    pub oligos: Vec<Oligo>,
    /// Steps in the order they are done.
    pub reactions: Vec<Reaction>,
    /// `None` when the method refused: there is no plasmid to show.
    pub child: Option<Child>,
    pub warnings: Vec<String>,
    pub refusals: Vec<Refusal>,
    pub check: Check,
}

impl Plan {
    pub(crate) fn refused(method: &str, warnings: Vec<String>, refusals: Vec<Refusal>) -> Plan {
        Plan {
            method: method.to_string(),
            pieces: Vec::new(),
            places: Vec::new(),
            oligos: Vec::new(),
            reactions: Vec::new(),
            child: None,
            warnings,
            refusals,
            check: Check::default(),
        }
    }

    /// Did the method agree to plan this at all?
    pub fn planned(&self) -> bool {
        self.child.is_some() && self.refusals.is_empty()
    }

    /// The pieces someone has to buy, in ring order.
    pub fn to_order(&self) -> Vec<&Piece> {
        self.pieces.iter().filter(|p| p.bought()).collect()
    }
}

/// Plan one child, and check it.
///
/// Three steps, and the method is only the first. It returns a ring of pieces; `assemble` works
/// out the molecule that ring makes, from the bases rather than from anything the method claimed
/// about them; and `simulate` then asks questions the method cannot answer for itself.
pub fn plan(parent: &Construct, at: &Where, inserts: &[Insert], method: &Method) -> Plan {
    let cleaned: Vec<Insert> = inserts
        .iter()
        .map(|i| Insert { name: i.name.clone(), bases: crate::seq::clean_seq(&i.bases).to_uppercase() })
        .filter(|i| !i.bases.is_empty())
        .collect();

    let proposal = match script::run(method, parent, at, &cleaned) {
        Ok(p) => p,
        Err(refusal) => return Plan::refused(&method.name, Vec::new(), vec![refusal]),
    };

    let script::Assembled { sequence, seams, places } = match script::assemble(&proposal.pieces) {
        Ok(made) => made,
        Err(why) => {
            let refusal = Refusal {
                limit: String::new(),
                measured: 0,
                allowed: 0,
                says: format!("the method \"{}\" returned pieces that make no plasmid: {why}", method.name),
                instead: Vec::new(),
            };
            return Plan::refused(&method.name, proposal.warnings, vec![refusal]);
        }
    };

    // THE JOINS ARE PART OF THE CHILD, not just part of the picture of it. Worked out here, where
    // the seams are, so that every child carries them wherever it is made - planned, frozen, or
    // saved by a command - and the plasmid can still say how it was built once the plan is gone.
    let joins = features::overlaps(&proposal.pieces, &seams, sequence.len());
    let reactions = reactions_of(&proposal, seams);
    let (mut features, delta) = features::carried(parent, &proposal.pieces, &sequence);
    features.extend(joins);
    let child = Child { sequence, circular: true, features, delta };
    let mut out = Plan {
        method: method.name.clone(),
        pieces: proposal.pieces,
        places,
        oligos: proposal.oligos,
        reactions,
        child: Some(child),
        warnings: proposal.warnings,
        refusals: Vec::new(),
        check: Check::default(),
    };
    out.check = simulate::check(&out, parent);
    out
}

/// One tube per step the method named, with the bonds it is asked to make.
///
/// The seams go to the first step that holds every piece: that is the step where the ring closes,
/// and a step holding one piece at a time is a digest or a PCR, which makes no bond between two.
fn reactions_of(proposal: &script::Proposal, seams: Vec<Seam>) -> Vec<Reaction> {
    let all: Vec<usize> = (0..proposal.pieces.len()).collect();
    let joining = proposal.steps.iter().position(|s| s.all_pieces);
    proposal
        .steps
        .iter()
        .enumerate()
        .map(|(i, step)| Reaction {
            step: step.name.clone(),
            // Every step is shown against every piece: a step that holds one piece at a time is a
            // digest or a PCR, and which tube each piece sits in is the bench's business, not the
            // plan's. What the plan owes is which BONDS are made, and those go to the joining step.
            pieces: all.clone(),
            seams: if Some(i) == joining { seams.clone() } else { Vec::new() },
            one_temperature: step.one_temperature,
            enzymes: step.enzymes.clone(),
            kinase: step.kinase,
        })
        .collect()
}
