//! What a cloning method may call.
//!
//! A method is code, so the interesting question is not what it may SAY but what it may DO. These
//! are the only functions a method has: Bios's own DNA maths, and nothing else. There is no file,
//! no network, no clock and no way to reach the rest of Bios, because the language context is
//! built with `with_config(false)` and nothing is installed but this module.
//!
//! Every one of them is pure and finishes in time linear in the sequence it is given, which is
//! what makes the instruction budget meaningful: Rune's budget is counted per VM instruction, so a
//! native function that looped for a long time would escape it. None of these can.

use rune::{Any, ContextError, Module};

use crate::enzymes::{OverhangKind, find_cut_sites};
use crate::gibson::gibson_tm;
use crate::primer_design::anneal_tm;
use crate::seq::{clean_seq, revcomp as rc};

/// Where one enzyme cuts, as Bios's own enzyme table reports it.
///
/// A method never types a cut's geometry. The overhang's kind, length and bases come from here,
/// which is what lets one method file work with any enzyme in the table.
#[derive(Any, Clone, Debug)]
#[rune(item = ::bios)]
pub struct Site {
    /// The enzyme's canonical name.
    #[rune(get)]
    pub enzyme: String,
    /// 0-based, plus strand: the leftmost base of the recognition match.
    #[rune(get)]
    pub recognition_start: i64,
    /// Where the top strand is cut, as a gap coordinate.
    #[rune(get)]
    pub top_cut: i64,
    /// Where the bottom strand is cut, as a gap coordinate.
    #[rune(get)]
    pub bottom_cut: i64,
    /// The single-stranded bases the cut leaves, empty when blunt.
    #[rune(get)]
    pub overhang: String,
    /// `"5'"`, `"3'"` or `"blunt"`.
    #[rune(get)]
    pub overhang_kind: String,
    /// The recognition sequence itself, from the table — so a method that has to put this site on
    /// a primer tail never types the bases.
    #[rune(get)]
    pub site: String,
}

/// How many times a stretch reads on a molecule.
#[derive(Any, Clone, Copy, Debug)]
#[rune(item = ::bios)]
pub struct Counted {
    #[rune(get)]
    pub forward: i64,
    #[rune(get)]
    pub reverse: i64,
}

/// The parent, as a method sees it.
#[derive(Any, Clone, Debug)]
#[rune(item = ::bios)]
pub struct Parent {
    #[rune(get)]
    pub name: String,
    #[rune(get)]
    pub bases: String,
    #[rune(get)]
    pub circular: bool,
    #[rune(get)]
    pub length: i64,
}

/// Where the parent opens, as the job asked for it.
#[derive(Any, Clone, Debug)]
#[rune(item = ::bios)]
pub struct At {
    /// `"point"`, `"span"`, `"enzymes"` or `"whole"`.
    #[rune(get)]
    pub kind: String,
    /// For a point: the base the new DNA goes after, 1-based as a person counts.
    #[rune(get)]
    pub after: i64,
    /// For a span: the first and last base of what leaves, 1-based inclusive.
    #[rune(get)]
    pub from: i64,
    #[rune(get)]
    pub to: i64,
    /// For an enzyme opening: the two names the job gave. Reached by `at.enzymes()`.
    pub enzymes: Vec<String>,
    /// WHICH OF THE TWO ARCS LEAVES, for an enzyme opening: `"between"` the two sites, or
    /// `"origin"` the other way round. Two cuts on a circle define both, and nothing in the pair
    /// says which was meant — on most plasmids one of the two carries the origin and the marker.
    /// Empty where the cell did not say, and a method is then free to choose.
    #[rune(get)]
    pub arc: String,
}

/// One thing that goes in.
#[derive(Any, Clone, Debug)]
#[rune(item = ::bios)]
pub struct InsertRef {
    #[rune(get)]
    pub name: String,
    #[rune(get)]
    pub bases: String,
    #[rune(get)]
    pub length: i64,
}

/// Everything a method is handed.
#[derive(Any, Clone, Debug)]
#[rune(item = ::bios)]
pub struct Job {
    pub parent: Parent,
    pub at: At,
    pub inserts: Vec<InsertRef>,
}

/// Everything a method file can call.
pub fn module() -> Result<Module, ContextError> {
    let mut m = Module::with_crate("bios")?;
    m.ty::<Site>()?;
    m.ty::<Counted>()?;
    m.ty::<Parent>()?;
    m.ty::<At>()?;
    m.ty::<InsertRef>()?;
    m.ty::<Job>()?;
    // Reached as methods rather than fields: a field getter needs Rune's own `TryClone`, which a
    // std `Vec` and a nested type of ours do not implement.
    m.associated_function("enzymes", |a: &At| a.enzymes.clone())?;
    m.associated_function("parent", |j: &Job| j.parent.clone())?;
    m.associated_function("at", |j: &Job| j.at.clone())?;
    m.associated_function("inserts", |j: &Job| j.inserts.clone())?;
    m.function("tm", tm).build()?;
    m.function("anneal", anneal).build()?;
    m.function("revcomp", revcomp).build()?;
    m.function("gc", gc).build()?;
    m.function("clean", clean).build()?;
    m.function("arc", arc).build()?;
    m.function("occurrences", occurrences).build()?;
    m.function("find_sites", sites).build()?;
    m.function("is_dna", is_dna).build()?;
    Ok(m)
}

/// The melting temperature Gibson's own solver uses, so a method sizes an arm by the same number
/// the rest of Bios would. `()` for a stretch holding any non-ACGT base — never 0.0, because a
/// temperature an ambiguous base does not have must not read as a cold one.
fn tm(bases: &str) -> Option<f64> {
    gibson_tm(bases)
}

/// What a primer's annealing region melts at, by the model primer design uses.
fn anneal(bases: &str) -> Option<f64> {
    anneal_tm(bases)
}

fn revcomp(bases: &str) -> String {
    rc(&clean_seq(bases))
}

fn clean(bases: &str) -> String {
    clean_seq(bases)
}

fn gc(bases: &str) -> f64 {
    let s = clean_seq(bases);
    if s.is_empty() {
        return 0.0;
    }
    let gc = s.bytes().filter(|b| matches!(b, b'G' | b'C' | b'g' | b'c')).count();
    gc as f64 * 100.0 / s.len() as f64
}

fn is_dna(bases: &str) -> bool {
    let s = clean_seq(bases);
    !s.is_empty() && s.bytes().all(|b| matches!(b, b'A' | b'C' | b'G' | b'T'))
}

/// A stretch of a molecule, 0-based and inclusive at both ends, wrapping the origin when `end` is
/// before `start`.
///
/// This exists so that a method never does its own modular arithmetic. Reading across the origin
/// is where a cloning plan goes quietly wrong, and the one place a script should not be trusted to
/// get right by hand.
fn arc(bases: &str, start: i64, end: i64) -> String {
    let s = clean_seq(bases);
    let n = s.len() as i64;
    if n == 0 {
        return String::new();
    }
    let at = |i: i64| ((i % n) + n) % n;
    let (from, to) = (at(start), at(end));
    let take = if to >= from { (to - from + 1) as usize } else { (n - from + to + 1) as usize };
    s.bytes().cycle().skip(from as usize).take(take.min(n as usize)).map(char::from).collect()
}

/// How many times a stretch reads on a molecule, forward and reverse-complement.
///
/// The question behind every "can this join go wrong" rule, and a skill rather than something a
/// method counts for itself because on a circle a match may run through the origin.
fn occurrences(bases: &str, needle: &str) -> Counted {
    let hay = clean_seq(bases).to_uppercase();
    let needle = clean_seq(needle).to_uppercase();
    let count = |pattern: &str| -> i64 {
        if pattern.is_empty() || pattern.len() > hay.len() {
            return 0;
        }
        let doubled = format!("{hay}{hay}");
        let window = hay.len() + pattern.len() - 1;
        let searchable = doubled.get(..window).unwrap_or(&hay);
        searchable.match_indices(pattern).count() as i64
    };
    Counted { forward: count(&needle), reverse: count(&rc(&needle)) }
}

/// Where the named enzymes cut this molecule.
fn sites(bases: &str, circular: bool, enzymes: Vec<String>) -> Vec<Site> {
    find_cut_sites(bases, &enzymes, circular)
        .into_iter()
        .map(|site| Site {
            enzyme: site.enzyme.to_string(),
            recognition_start: site.recognition_start as i64,
            top_cut: site.top_cut as i64,
            bottom_cut: site.bottom_cut as i64,
            overhang: site.overhang.seq.clone(),
            overhang_kind: match site.overhang.kind {
                OverhangKind::FivePrime => "5'",
                OverhangKind::ThreePrime => "3'",
                OverhangKind::Blunt => "blunt",
            }
            .to_string(),
            site: crate::enzymes::get_enzyme(site.enzyme).map_or(String::new(), |e| e.site.to_string()),
        })
        .collect()
}

/// Describe a value in an error without printing a whole plasmid into it.
pub(crate) fn short(value: &rune::Value) -> String {
    let text = format!("{value:?}");
    if text.len() <= 80 { text } else { format!("{}…", text.get(..80).unwrap_or_default()) }
}

/// GC percentage, for the engine as well as for a method.
pub(crate) fn gc_of(bases: &str) -> f64 {
    gc(bases)
}
