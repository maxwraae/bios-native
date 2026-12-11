//! Which cut sites the map, the seam and the rows draw: the enzymes that cut at most so many times,
//! from one set of the table, plus any put on the map by name and less any taken off it. One
//! control in the Contents panel's enzyme view drives it (`enzymes_panel`), so the map, the rows
//! and the list always agree. Ported from Bios `editor/cutsites.ts` (`CutsiteView`,
//! `computeCutSites`, `withNamed`).

use std::collections::HashSet;

use bios_core::Construct;
use bios_core::enzyme_list::{EnzymeFilter, describe_enzyme};
use bios_core::enzymes::{COMMON_ENZYMES, CutSite, enzymes, find_cut_sites, get_enzyme};

use crate::rows::dial_sites;

/// How many times an enzyme may cut and still be drawn: none, once, at most twice or three times,
/// or `None` for any number (`CutLimit`).
pub type CutLimit = Option<usize>;

/// Which enzymes the map considers and how many times they may cut (`CutsiteView`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutsiteView {
    pub limit: CutLimit,
    /// The set of the table: the common workhorses, all of it, Type IIS or blunt cutters. The
    /// enzyme list shows the same set.
    pub set: EnzymeFilter,
}

/// `CUTSITE_VIEW_DEFAULT`: the common enzymes that cut once.
pub const CUTSITE_VIEW_DEFAULT: CutsiteView = CutsiteView { limit: Some(1), set: EnzymeFilter::Common };

impl Default for CutsiteView {
    fn default() -> Self {
        CUTSITE_VIEW_DEFAULT
    }
}

/// "Show on the map the ones that cut": its choices in order, each its value and its word.
pub const LIMITS: [(CutLimit, &str); 5] = [(Some(1), "Once"), (Some(2), "Up to 2"), (Some(3), "Up to 3"), (None, "Any"), (Some(0), "None")];

/// The names in `set`, in the table's order.
pub fn names_in(set: EnzymeFilter) -> Vec<&'static str> {
    match set {
        // The table's own rows named in the common list, as the enzyme list counts them: a name
        // there that is only another enzyme's alias does not make a row of its own.
        EnzymeFilter::Common => {
            let common: HashSet<String> = COMMON_ENZYMES.iter().map(|n| n.to_uppercase()).collect();
            enzymes().iter().filter(|e| common.contains(&e.name.to_uppercase())).map(|e| e.name).collect()
        }
        EnzymeFilter::All => enzymes().iter().map(|e| e.name).collect(),
        EnzymeFilter::TypeIis => enzymes().iter().filter(|e| e.type2s).map(|e| e.name).collect(),
        EnzymeFilter::Blunt => {
            enzymes().iter().filter(|e| describe_enzyme(e.name).is_some_and(|d| d.overhang_text == "blunt")).map(|e| e.name).collect()
        }
    }
}

/// The cut sites `view` draws on `c`, with nothing asked for by name.
pub fn cut_sites(c: &Construct, view: CutsiteView) -> Vec<CutSite> {
    cut_sites_with(c, view, &[], &[])
}

/// The cut sites `view` draws on `c`, plus every site of each enzyme in `shown` and less every
/// site of each in `hidden`, both chosen one at a time from the enzyme list whatever the limit says
/// (`computeCutSites`, `withNamed`). In position order.
pub fn cut_sites_with(c: &Construct, view: CutsiteView, shown: &[String], hidden: &[String]) -> Vec<CutSite> {
    if c.sequence.is_empty() {
        return Vec::new();
    }
    let off: HashSet<String> = hidden.iter().map(|n| n.to_uppercase()).collect();
    let mut sites = dial_sites(&c.sequence, c.circular, &names_in(view.set), view.limit);
    sites.retain(|s| !off.contains(&s.enzyme.to_uppercase()));
    let already: HashSet<&str> = sites.iter().map(|s| s.enzyme).collect();
    let missing: Vec<&str> =
        shown.iter().filter_map(|n| get_enzyme(n)).map(|e| e.name).filter(|n| !already.contains(n) && !off.contains(&n.to_uppercase())).collect();
    if missing.is_empty() {
        return sites;
    }
    sites.extend(find_cut_sites(&c.sequence, &missing, c.circular));
    sites.sort_by_key(|s| s.top_cut);
    sites
}
