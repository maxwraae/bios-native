//! The molecule model a plan is made of: pieces, their ends, and the seams between them.
//!
//! Nothing here knows a method's name. An end records HOW it was built — a copy of the
//! neighbour's bases, new bases on a tail, whatever the enzyme left — and a method file decides
//! which of those a piece gets.
//!
//! **A ring of one is self-closure.** The seams of a ring are `(i.right → (i+1) % n .left)`, and
//! at `n == 1` that is the one piece's right end joined to its own left end. Whole-plasmid
//! mutagenesis therefore needs no branch anywhere in this module, which is the main reason the
//! ring is the only topology.
//!
//! Coordinate frames are carried in field names, as the rest of the crate does: `parent_*` is
//! 0-based inclusive on the parent with `end < start` wrapping the origin, `child_*` the same on
//! the product. Nothing here is 1-based.

use crate::digest::FragmentEnd;
use crate::gibson::Uniqueness;

/// One linear double-stranded thing that goes in a tube.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    pub source: Source,
    /// The bases that are neither end's carry, 5'→3' on this piece's top strand. Uppercase, and
    /// it MAY hold IUPAC: a degenerate library is a real design.
    pub middle: String,
    /// The end at the 5' end of this piece's top strand.
    pub left: End,
    /// The end at the 3' end of its top strand.
    pub right: End,
    /// Whether this piece may go into the tube turned round. False for the piece carrying the
    /// parent's origin: its orientation is what defines the product's.
    pub flippable: bool,
    /// Set for one option at a pooled combinatorial slot. Such a piece's seams are left out of
    /// the "two seams must differ" rule inside its tube, because every option at one slot sharing
    /// an end IS the library rather than an ambiguity.
    pub pooled: bool,
    /// What the method has to say about THIS piece: a length below what a supplier will make, a
    /// stretch that will be hard to synthesise.
    ///
    /// A note about one piece belongs on that piece. Said as a warning about the whole plan it
    /// reaches the order sheet as a sentence against every row at once, so the row it is actually
    /// about is the one thing it cannot point at.
    pub notes: Vec<String>,
}

impl Piece {
    /// Left carry + middle + right carry: exactly the string a supplier is sent.
    pub fn strand(&self) -> String {
        format!("{}{}{}", self.left.carry_bases, self.middle, self.right.carry_bases)
    }

    /// How long that is.
    pub fn length(&self) -> usize {
        self.left.carry_bases.len() + self.middle.len() + self.right.carry_bases.len()
    }

    /// Is this piece bought?
    pub fn bought(&self) -> bool {
        matches!(self.source, Source::Order { .. })
    }
}

/// One end of one piece: everything that decides whether it joins, and what the seam reads.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub carry: Carry,
    /// The bases this end adds beyond `middle`, 5'→3' on this piece's top strand. Empty for an
    /// end that adds nothing.
    pub carry_bases: String,
    /// For an end a restriction enzyme made: the end as `digest.rs` describes it, so that the
    /// overhang's kind, length and bases come from the enzyme table and are never typed.
    pub cut: Option<FragmentEnd>,
    /// Can a ligase seal this bond? `digest::FragmentEnd` has no such field and must not grow one,
    /// so the kernel carries it alongside. This is the field that explains why KLD has a kinase
    /// in it, and why a blunt ligation of two plain PCR ends cannot work.
    pub phosphate: Phosphate,
    /// Where the bases this end anneals over sit on the parent, 0-based inclusive, wrapping.
    /// `None` for a carry of new DNA.
    pub parent_anneal: Option<(i64, i64)>,
    /// The duplex temperature at this end, by the model the method named. `None` when the carry
    /// holds any non-ACGT base — NEVER 0.0. `gibson_tm` returns nothing for an ambiguous base and
    /// most of its callers coerce that to zero; nothing in `plan` may.
    pub tm: Option<f64>,
    /// The oligo that built this end, as an index into the plan's oligos.
    pub built_by: Option<usize>,
    /// The enzyme that left this end, where the method named one.
    ///
    /// `Carry::Tail` already names the enzyme that takes the tail off, but a plain cut had nowhere
    /// to say what cut it: `cut` was written for `digest::FragmentEnd` and nothing on the plan path
    /// has ever filled it. So a sticky end could not say it came off EcoRI, and the overhang's own
    /// bases cannot be worked back to one enzyme — EcoRI and MfeI both leave `AATT`. The method
    /// chose the sites and knows; this is where it says so.
    pub made_by: Option<String>,
}

impl End {
    /// An end that adds nothing and joins nothing.
    pub fn native() -> End {
        End {
            carry: Carry::Native,
            carry_bases: String::new(),
            cut: None,
            phosphate: Phosphate::NotApplicable,
            parent_anneal: None,
            tm: None,
            built_by: None,
            made_by: None,
        }
    }
}

/// HOW an end was built. Mechanisms, not methods: `Neighbour` is Gibson and HiFi and NEBuilder
/// and SLIC and CPEC and In-Fusion at once, which is exactly the point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carry {
    /// Whatever cut it. The geometry comes from the enzyme table.
    AsCut,
    /// An end the molecule already had, chemistry unknown. Never joins.
    Native,
    /// A copy of the neighbour's bases, so both pieces spell the same stretch and the seam reads
    /// it once.
    Neighbour { bp: i64 },
    /// New bases, in neither neighbour, riding on the 5' tail of the oligo that made this end.
    Seam { bp: i64 },
    /// A tail an enzyme in the tube cuts off, leaving the overhang named here.
    Tail { enzyme: String, overhang: String },
}

/// Whether a ligase has a phosphate to work with at this end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phosphate {
    Present,
    Absent,
    NotApplicable,
}

/// Where a piece's DNA comes from, and whether anyone has to buy it.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// You have it already, uncut.
    Have { construct: String },
    /// Cut out of something you have. `kept` is 0-based inclusive on the parent, wrapping.
    Cut { construct: String, kept: (i64, i64) },
    /// Amplified off something you have, with these two oligos (indices into the plan's oligos).
    Amplify { template: String, oligos: (usize, usize), product_bp: i64 },
    /// Bought. `what` is the word the METHOD FILE used — Bios owns no vendor's vocabulary.
    Order { what: String, bp: i64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// One bond the reaction has to make: which two ends, and what the product reads there.
#[derive(Clone, Debug, PartialEq)]
pub struct Seam {
    /// The upstream piece's end, and the downstream piece's end. ON A RING OF ONE these are the
    /// two ends of the same piece, and that needs no special case.
    pub from: (usize, Side),
    pub to: (usize, Side),
    /// What the product reads where the two ends meet, 5'→3'.
    pub reads: String,
    /// Where `reads` lands on the child, 0-based inclusive, wrapping.
    pub child_start: i64,
    pub child_end: i64,
    pub tm: Option<f64>,
    /// Forward and reverse-complement hit counts on the product.
    pub unique: Uniqueness,
    /// Computed directly as `reads == revcomp(reads)`, NOT inferred from a zero reverse count:
    /// `check_uniqueness` reports no reverse hits for a palindrome by construction, so the count
    /// alone cannot tell a clean seam from a palindromic one.
    pub palindromic: bool,
}

/// Shorter than this, a stretch of DNA says nothing about the assembly it sits in: it is found
/// in any sequence by chance. `simulate` has declined to judge a rebuild on a join this short
/// since it was written, and the same reasoning governs what a junction may CLAIM — a four-base
/// sticky end that turns up twice in a 2.7 kb plasmid is arithmetic, not a fault, and the
/// nearest-neighbour model has no melting temperature to offer for it either.
pub const EVIDENCE_MIN: usize = 8;

impl Seam {
    /// The rule used throughout the crate: one forward hit, and no reverse hit unless the stretch
    /// is its own reverse complement.
    ///
    /// `None` where the stretch is too short to be evidence either way (`EVIDENCE_MIN`): a check
    /// that cannot discriminate must not report a pass OR a failure.
    pub fn unambiguous(&self) -> Option<bool> {
        if self.reads.chars().count() < EVIDENCE_MIN {
            return None;
        }
        Some(self.unique.fwd == 1 && (self.palindromic || self.unique.rc == 0))
    }
}

/// One tube. Pot rules are per reaction, never per library.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    /// What the method file calls this step. Free prose.
    pub step: String,
    /// Indices into the plan's pieces that go in THIS tube.
    pub pieces: Vec<usize>,
    /// The seams this tube is asked to make, in ring order.
    pub seams: Vec<Seam>,
    /// The one temperature every seam here was solved to, with what was asked for beside it.
    /// `None` for a tube whose method shares no temperature.
    pub one_temperature: Option<Settled>,
    pub enzymes: Vec<String>,
    /// Whether a kinase is in this tube — what turns an unphosphorylated end joinable.
    pub kinase: bool,
}

/// What was asked for, and what was reached. Both, always: a shortfall is never silent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settled {
    pub asked_for: f64,
    pub settled_at: f64,
}
