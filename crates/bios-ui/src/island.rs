//! The island: one black pill centred at the foot of every screen, over the dock. At rest it is
//! search ("Search pUC19, or type what to do", ⌘K); typing grows it upward into answers (features,
//! enzymes and places in the open plasmid, things Bios can do, other plasmids); and it changes
//! shape with what is going on: the selection with + Primer and + Feature, "Match k of n" with
//! arrows, an agent's change with Show and Undo, a build's progress, Verify's answer, a notice, a
//! problem, a change that can be undone. It replaces the Find bar, the selection's docked pill, the
//! ⌘P palette's plain search and the notices along the foot of the window (the v1 redesign).
//!
//! This module holds what the island says and draws it; what each choice does is the window's
//! (`apps/bios/src/island.rs`), always through the engine's commands.

use bios_core::Construct;
use bios_core::enzymes::{COMMON_ENZYMES, enzymes, find_cut_sites};
use bios_core::seq::revcomp;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Key, Margin, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use std::sync::Arc;

use crate::contents_panel::OnceRow;
use crate::find_bar::{FindMatch, Mode};
use crate::icon::{self, Node};
use crate::lucide;
use crate::primitives::text_width;
use crate::selection_readout::{Selected, numbers, range, thousands};
use crate::theme::{self, Weight};

/// The fewest bases that read as a sequence to look for rather than a name.
///
/// What tells a sequence from a name is its letters, not its length: `GFP` holds an F and a P and
/// is a name, `ATG` holds only bases and is a sequence (Max, 2026-12-15). Three is where that
/// stops being worth saying — two bases are in every plasmid many times over.
///
/// This is not the aligner's floor ([`bios_core::find_align::FIND_MIN_NT`]), which is higher
/// because a fit of three bases says nothing. A query under that floor is found exactly instead,
/// which is what someone looking for `ATG` or a short site wants anyway.
pub const MIN_BASES: usize = 3;
/// The most rows the words take when they stand on their own above the buttons. Past this the
/// last row ends in an ellipsis: an island taller than this is a wall, not a line.
const MOST_WORD_ROWS: usize = 3;
/// How many of each kind a section lists.
const FEATURES_MAX: usize = 4;
const ENZYMES_MAX: usize = 3;
const DO_MAX: usize = 4;
const OTHERS_MAX: usize = 5;

/// The query as bases, when it is one: only A, C, G, T (U read as T) and N, whitespace and digits
/// ignored, as a pasted sequence has them, and at least [`MIN_BASES`] long. A name such as "lac"
/// or "EcoRI" is not, because of the letters in it.
///
/// A word that happens to be all bases — `CAT`, `TAG` — reads as a sequence, and the island still
/// lists what is named that beside the places it is found, so neither answer is lost.
pub fn as_bases(query: &str) -> Option<String> {
    let kept: String = query.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_digit()).collect();
    if kept.len() < MIN_BASES || !kept.chars().all(|c| matches!(c.to_ascii_uppercase(), 'A' | 'C' | 'G' | 'T' | 'U' | 'N')) {
        return None;
    }
    Some(kept.to_ascii_uppercase().replace('U', "T"))
}

/// How an enzyme cuts, in words: "cuts once, at 396", "cuts twice, at 306 and 628".
pub fn cuts_words(at: &[usize]) -> String {
    let list = |at: &[usize]| {
        let words: Vec<String> = at.iter().map(|p| thousands(*p)).collect();
        match words.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            Some((last, _)) => last.clone(),
            None => String::new(),
        }
    };
    match at.len() {
        0 => "doesn't cut".to_string(),
        1 => format!("cuts once, at {}", list(at)),
        2 => format!("cuts twice, at {}", list(at)),
        3 => format!("cuts 3 times, at {}", list(at)),
        n => format!("cuts {n} times"),
    }
}

/// How a place fits: "exact", "1 difference", "3 differences".
pub fn fit_words(differences: usize) -> String {
    match differences {
        0 => "exact".to_string(),
        1 => "1 difference".to_string(),
        n => format!("{n} differences"),
    }
}

/// The feature a place sits in: the smallest one holding all of it, primers and the whole-record
/// `source` aside. `end < start` runs through the origin.
pub fn feature_around(c: &Construct, start: usize, end: usize) -> Option<String> {
    let n = c.len();
    let span = |s: usize, e: usize| if e >= s { e - s + 1 } else { n.saturating_sub(s) + e + 1 };
    let holds = |fs: usize, fe: usize| {
        let (len, off) = (span(fs, fe), (start + n - fs) % n.max(1));
        off + span(start, end) <= len
    };
    c.features
        .iter()
        .filter(|f| !f.kind.eq_ignore_ascii_case("primer_bind") && !f.kind.eq_ignore_ascii_case("source") && !f.name.is_empty())
        .filter(|f| holds(f.start, f.end))
        .min_by_key(|f| span(f.start, f.end))
        .map(|f| f.name.clone())
}

/// One of the open plasmid's lists the island can be turned into, as the Contents panel lists
/// them (Max, 2026-12-11: what is in the plasmid is one press away on the island).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Primers,
    Features,
    Enzymes,
}

impl List {
    pub const ALL: [List; 3] = [List::Primers, List::Features, List::Enzymes];

    /// Its name, as its entry and its head say it.
    pub fn title(self) -> &'static str {
        match self {
            List::Primers => "Primers",
            List::Features => "Features",
            List::Enzymes => "Enzymes",
        }
    }

    /// What the field says while the list is up.
    fn filter_hint(self) -> &'static str {
        match self {
            List::Primers => "Filter primers",
            List::Features => "Filter features",
            List::Enzymes => "Filter enzymes that cut once",
        }
    }

    /// What the list says when the plasmid has none.
    fn none(self) -> &'static str {
        match self {
            List::Primers => "No primers yet. Select some bases and press + Primer.",
            List::Features => "No features on this plasmid.",
            List::Enzymes => "No enzyme in the set cuts it once.",
        }
    }
}

/// What the open plasmid holds, for the island's lists: the rows the Contents panel lists.
#[derive(Clone, Copy, Debug)]
pub struct Contents<'a> {
    /// The list the island is turned into, if any.
    pub list: Option<List>,
    /// The features and the primers, by index on the plasmid (`contents_panel::listed_features`
    /// and `listed_primers`).
    pub features: &'a [usize],
    pub primers: &'a [usize],
    /// The enzymes that cut once, as the map's set has them.
    pub once: &'a [OnceRow],
    /// The entries for the lists are offered: not while the Contents panel shows them already.
    pub entries: bool,
}

impl Contents<'_> {
    pub fn count(&self, list: List) -> usize {
        match list {
            List::Primers => self.primers.len(),
            List::Features => self.features.len(),
            List::Enzymes => self.once.len(),
        }
    }
}

/// Something the panel lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// One of the open plasmid's lists, and how many it holds: the island turns into it.
    List { list: List, count: usize },
    /// A primer of the open plasmid, by its index there: which way it reads, where it is, its
    /// length and melting temperature, and how many of its bases do not pair with the plasmid.
    Primer { index: usize, name: String, forward: bool, detail: String, mismatches: usize },
    /// A feature of the open plasmid, by its index there.
    Feature { index: usize, name: String, detail: String },
    /// An enzyme, and how it cuts the open plasmid.
    Enzyme { name: &'static str, detail: String },
    /// One of the places the query's bases are, by its index in the live search's matches.
    Place { index: usize, range: String, forward: bool, fit: String, exact: bool, within: Option<String>, at: f32 },
    /// A command Bios can do from here.
    Do { command: &'static str, title: String, detail: String },
    /// Somewhere else: another plasmid, a place in one, or a project, by the window's own index.
    Other { index: usize, name: String, detail: String },
    /// A sentence, not a choice: "None of the other plasmids has it exactly."
    Says(String),
}

impl Item {
    fn choosable(&self) -> bool {
        !matches!(self, Item::Says(_))
    }

    /// What ⏎ does to it, for the hint at the input's end.
    fn hint(&self, first: bool) -> &'static str {
        match self {
            Item::Place { .. } if first => "↵ go to the first",
            Item::Place { .. } | Item::Feature { .. } | Item::Primer { .. } => "↵ go there",
            Item::List { .. } => "↵ open",
            Item::Enzyme { .. } => "↵ go to its sites",
            Item::Do { .. } => "↵ do it",
            Item::Other { .. } => "↵ to open",
            Item::Says(_) => "",
        }
    }
}

/// One titled group of the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: String,
    pub items: Vec<Item>,
}

/// A command the window can do from the island: run as it is, or by opening its own sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doable {
    pub command: &'static str,
    /// What it does, as the row says it: "Reverse-complement pUC19".
    pub title: String,
    /// The registry's description, matched against what is typed.
    pub description: &'static str,
    /// What the title says less the plasmid's name, matched against what is typed: a plasmid's
    /// name is found under its own heading, not as a thing to do.
    pub keywords: String,
}

/// Somewhere else the query was found, as the window describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    pub name: String,
    pub detail: String,
}

/// What the panel is built from.
pub struct Ask<'a> {
    pub query: &'a str,
    /// The plasmid in front, and its name.
    pub plasmid: Option<&'a Construct>,
    /// Where the query's bases are in it, when it is bases: the live search's matches.
    pub places: &'a [FindMatch],
    pub doable: &'a [Doable],
    /// The heading for somewhere else ("Other plasmids in Sample Lab", "Projects"), what was found
    /// there, and what to say when nothing was.
    pub others_title: &'a str,
    pub others: &'a [Other],
    pub none_elsewhere: Option<&'a str>,
    /// What the open plasmid holds, for the entries to its lists and the list the island is
    /// turned into.
    pub contents: Option<Contents<'a>>,
}

/// The panel's sections for what is typed, in order: in the open plasmid, things to do, elsewhere.
/// An empty query lists the entries to the open plasmid's lists, then somewhere else (the
/// plasmids to open, as ⌘P did). While the island is turned into one of the lists, it is all the
/// panel shows, narrowed to what is typed.
pub fn sections(ask: &Ask<'_>) -> Vec<Section> {
    let query = ask.query.trim();
    let mut out = Vec::new();
    if let (Some(c), Some(contents)) = (ask.plasmid, ask.contents.as_ref()) {
        if let Some(list) = contents.list {
            return vec![listed(c, list, query, contents)];
        }
        if query.is_empty() && contents.entries {
            let items = List::ALL.iter().map(|&list| Item::List { list, count: contents.count(list) }).collect();
            out.push(Section { title: format!("In {}", c.name), items });
        }
    }
    let elsewhere = |out: &mut Vec<Section>| {
        let mut items: Vec<Item> = ask
            .others
            .iter()
            .take(OTHERS_MAX)
            .enumerate()
            .map(|(index, o)| Item::Other { index, name: o.name.clone(), detail: o.detail.clone() })
            .collect();
        if items.is_empty()
            && let Some(none) = ask.none_elsewhere
        {
            items.push(Item::Says(none.to_string()));
        }
        if !items.is_empty() {
            out.push(Section { title: ask.others_title.to_string(), items });
        }
    };
    if query.is_empty() {
        elsewhere(&mut out);
        return out;
    }
    let bases = as_bases(query);
    if let Some(c) = ask.plasmid {
        let mut here = Vec::new();
        if bases.is_some() {
            let n = c.len().max(1);
            here.extend(ask.places.iter().enumerate().map(|(index, m)| Item::Place {
                index,
                range: range(m.start, m.end),
                forward: m.forward,
                fit: fit_words(m.differences),
                exact: m.differences == 0,
                within: feature_around(c, m.start, m.end),
                at: m.start as f32 / n as f32,
            }));
        } else {
            here.extend(features_named(c, query));
            here.extend(enzymes_named(c, query));
        }
        if !here.is_empty() {
            let title = if bases.is_some() {
                let n = ask.places.len();
                format!("In {} · {} place{}", c.name, n, if n == 1 { "" } else { "s" })
            } else {
                format!("In {}", c.name)
            };
            out.push(Section { title, items: here });
        }
    }
    if bases.is_none() {
        let doing = doable_matching(ask.doable, query);
        if !doing.is_empty() {
            out.push(Section { title: "Do".to_string(), items: doing });
        }
    }
    elsewhere(&mut out);
    out
}

/// One of the open plasmid's lists, narrowed to the names that hold `query`. Its head is drawn by
/// the panel (`Panel::list`), so the section has no title of its own.
fn listed(c: &Construct, list: List, query: &str, contents: &Contents<'_>) -> Section {
    let q = query.to_lowercase();
    let holds = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
    let feature = |i: &usize| c.features.get(*i).map(|f| (*i, f));
    let items: Vec<Item> = match list {
        List::Primers => contents
            .primers
            .iter()
            .filter_map(feature)
            .filter(|(_, f)| holds(&f.name))
            .map(|(index, f)| {
                let forward = f.strand != bios_core::Strand::Reverse;
                let bases = crate::rows::primer_bases(f, &c.sequence);
                let length = f.span(c.len());
                let tm = bases
                    .as_deref()
                    .and_then(|b| bios_core::seq::tm(b, bios_core::seq::DNA_TM_DEFAULTS.concentration_nm, bios_core::seq::DNA_TM_DEFAULTS.sodium_mm));
                let detail = match tm {
                    Some(tm) => format!("{} · {length} bases · {tm:.0}°", range(f.start, f.end)),
                    None => format!("{} · {length} bases", range(f.start, f.end)),
                };
                let name = if f.name.is_empty() { "(unnamed)".to_string() } else { f.name.clone() };
                Item::Primer { index, name, forward, detail, mismatches: unpaired(c, f, bases.as_deref()) }
            })
            .collect(),
        List::Features => contents
            .features
            .iter()
            .filter_map(feature)
            .filter(|(_, f)| holds(&f.name))
            .map(|(index, f)| {
                let name = if f.name.is_empty() { "(unnamed)".to_string() } else { f.name.clone() };
                Item::Feature { index, name, detail: format!("{} · {}", kind_word(&f.kind), range(f.start, f.end)) }
            })
            .collect(),
        List::Enzymes => {
            contents.once.iter().filter(|e| holds(e.name)).map(|e| Item::Enzyme { name: e.name, detail: cuts_words(&[e.start + 1]) }).collect()
        }
    };
    let fits = theme::TOKENS.island.rows_max;
    let items = if items.is_empty() {
        let said = if contents.count(list) == 0 { list.none().to_string() } else { format!("Nothing here is called \"{query}\".") };
        vec![Item::Says(said)]
    } else if items.len() > fits {
        // What does not fit is said, not cut off unseen: typing narrows the list.
        let more = items.len() - (fits - 1);
        let mut shown: Vec<Item> = items.into_iter().take(fits - 1).collect();
        shown.push(Item::Says(format!("{more} more. Type to narrow them.")));
        shown
    } else {
        items
    };
    Section { title: String::new(), items }
}

/// How many of a primer's bases do not pair with the plasmid under it: its own bases, 5'→3',
/// against the footprint read the same way.
fn unpaired(c: &Construct, f: &bios_core::Feature, bases: Option<&str>) -> usize {
    let Some(bases) = bases else { return 0 };
    let footprint = if f.wraps() {
        [c.sequence.get(f.start..).unwrap_or_default(), c.sequence.get(..=f.end).unwrap_or_default()].concat()
    } else {
        c.sequence.get(f.start..=f.end).unwrap_or_default().to_string()
    };
    let footprint = if f.strand == bios_core::Strand::Reverse { revcomp(&footprint) } else { footprint.to_uppercase() };
    if footprint.len() != bases.len() {
        return 0;
    }
    bases.bytes().zip(footprint.bytes()).filter(|(a, b)| !a.eq_ignore_ascii_case(b)).count()
}

/// The open plasmid's features whose names hold the query, in the plasmid's order.
fn features_named(c: &Construct, query: &str) -> Vec<Item> {
    let q = query.to_lowercase();
    c.features
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.name.is_empty() && f.name.to_lowercase().contains(&q))
        .take(FEATURES_MAX)
        .map(|(index, f)| Item::Feature { index, name: f.name.clone(), detail: format!("{} · {}", kind_word(&f.kind), range(f.start, f.end)) })
        .collect()
}

/// A feature's GenBank type as a person reads it.
fn kind_word(kind: &str) -> String {
    match kind {
        "CDS" => "coding".to_string(),
        "primer_bind" => "primer".to_string(),
        "rep_origin" => "origin".to_string(),
        other => other.replace('_', " "),
    }
}

/// The enzymes whose names begin with the query: the one named exactly first, then the common
/// ones, then those that cut this plasmid; each with how it cuts.
fn enzymes_named(c: &Construct, query: &str) -> Vec<Item> {
    let q = query.to_lowercase();
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let mut found: Vec<(&'static str, Vec<usize>)> = enzymes()
        .iter()
        .filter(|e| e.name.to_lowercase().starts_with(&q))
        .map(|e| {
            let mut at: Vec<usize> = find_cut_sites(&c.sequence, &[e.name], c.circular).iter().map(|s| s.recognition_start + 1).collect();
            at.sort_unstable();
            at.dedup();
            (e.name, at)
        })
        .collect();
    found.sort_by_key(|(name, at)| (name.to_lowercase() != q, !COMMON_ENZYMES.contains(name), at.is_empty(), name.len()));
    found.into_iter().take(ENZYMES_MAX).map(|(name, at)| Item::Enzyme { name, detail: cuts_words(&at) }).collect()
}

/// The commands whose name, title or description hold the query, those whose name or title do
/// first.
fn doable_matching(doable: &[Doable], query: &str) -> Vec<Item> {
    let q = query.to_lowercase();
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let mut hits: Vec<(bool, &Doable)> = doable
        .iter()
        .filter_map(|d| {
            let named = d.command.replace('_', " ").contains(&q) || d.keywords.to_lowercase().contains(&q);
            // A description matches on a word's beginning, so "eco" is not found inside "becomes".
            let described = q.chars().count() >= 3 && d.description.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q));
            (named || described).then_some((!named, d))
        })
        .collect();
    hits.sort_by_key(|(described, _)| *described);
    hits.into_iter()
        .take(DO_MAX)
        .map(|(_, d)| Item::Do { command: d.command, title: d.title.clone(), detail: first_sentence(d.description) })
        .collect()
}

/// A description's first sentence, kept short enough for a row.
fn first_sentence(text: &str) -> String {
    let first = text.split(". ").next().unwrap_or(text).trim_end_matches('.');
    let mut words = String::new();
    for word in first.split_whitespace() {
        if words.len() + word.len() > 48 {
            words.push('…');
            break;
        }
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(word);
    }
    words.to_lowercase()
}

/// The choosable items in order, each with its section and place in it.
pub fn choosable(sections: &[Section]) -> Vec<&Item> {
    sections.iter().flat_map(|s| s.items.iter()).filter(|i| i.choosable()).collect()
}

/// What the island says in a moment, beside whatever else is going on.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Something to know that is not a failure. Gone after a few seconds.
    Notice(String),
    /// Something that went wrong. It stays, tinted, until it is dismissed.
    Problem(String),
    /// A change made here that can be taken back: "lacZ alpha is now teal". Gone after a few seconds.
    Undo(String),
    /// What an agent just did ("inserted 24 bp at 401"), with Show and Undo. It stays until it
    /// is dismissed or another message takes its place.
    Agent(String),
    /// How far something long has got, with Stop: "Building 3 of 6 plasmids".
    Progress { text: String, fraction: Option<f32> },
    /// An answer to come back to, with one action: "12 samples read · 2 to look at", Open.
    Result { text: String, action: &'static str },
}

impl Message {
    /// How long it stays once seen, or `None` for one that stays until it is dismissed or replaced.
    fn lasts(&self) -> Option<f64> {
        match self {
            Message::Notice(_) => Some(theme::TOKENS.island.notice_s),
            Message::Undo(_) => Some(theme::TOKENS.island.undo_s),
            _ => None,
        }
    }

    /// Whether it stands over a match or a selection, being about what was just done.
    fn urgent(&self) -> bool {
        matches!(self, Message::Notice(_) | Message::Problem(_) | Message::Undo(_) | Message::Progress { .. })
    }
}

#[derive(Clone, Debug)]
struct Posted {
    message: Message,
    /// When it was first drawn, in the toolkit's seconds, which its time is counted from.
    seen: Option<f64>,
    /// Which post this was, to tell it from a selection made after it.
    order: u64,
}

/// The island's own state, kept by the window.
#[derive(Clone, Debug, Default)]
pub struct Island {
    /// What is typed.
    pub query: String,
    /// Exact or Close, for bases. Close by default, as Find's alignment was.
    pub mode: Mode,
    /// The panel is up and the field has the keys.
    open: bool,
    /// The field takes the keyboard (with what is in it chosen) on the next frame.
    focus: bool,
    /// Which choosable row the arrow keys are on.
    highlight: usize,
    /// The open plasmid's list the panel is turned into, if any.
    pub list: Option<List>,
    /// While bases are searched the island stays small (the field, where the place is, ‹ ›) so the
    /// places can be seen; this says the full list of places was opened instead (Max, 2026-12-11).
    pub expanded: bool,
    /// The tallest the panel has stood since it opened: it grows to fit what it lists but does not
    /// shrink back while it is open, so typing does not make it bounce.
    tallest: f32,
    message: Option<Posted>,
    posts: u64,
    /// The selection the island last showed, and when it was made, counted as posts are.
    selection: Option<((usize, usize), u64)>,
}

impl Island {
    /// ⌘K, ⌘F, ⌘P: the panel opens and the field takes the keys, what is in it chosen so typing
    /// replaces it.
    pub fn focus(&mut self) {
        self.open = true;
        self.focus = true;
    }

    /// Opens with `query` typed, as a menu's Find does with the selected bases.
    pub fn search(&mut self, query: &str) {
        self.query = query.to_string();
        self.highlight = 0;
        self.open = true;
        self.focus = true;
    }

    /// The panel folds back into the pill. What was typed stays for the next time; a list it was
    /// turned into does not, so it opens on its entries again.
    pub fn close(&mut self) {
        if self.list.take().is_some() {
            self.query.clear();
        }
        self.open = false;
        self.focus = false;
        self.tallest = 0.0;
        self.expanded = false;
    }

    /// Turns the panel into one of the open plasmid's lists, the field empty to narrow it.
    pub fn browse(&mut self, list: List) {
        self.list = Some(list);
        self.query.clear();
        self.highlight = 0;
        self.open = true;
        self.focus = true;
    }

    /// Back from a list to the panel's entries.
    pub fn back(&mut self) {
        self.list = None;
        self.query.clear();
        self.highlight = 0;
        self.focus = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The field takes the keyboard on the next frame.
    pub fn takes_keys(&self) -> bool {
        self.focus
    }

    /// Says something. A newer message takes the place of the one before.
    pub fn say(&mut self, message: Message) {
        self.posts += 1;
        self.message = Some(Posted { message, seen: None, order: self.posts });
    }

    pub fn notice(&mut self, text: impl Into<String>) {
        self.say(Message::Notice(text.into()));
    }

    pub fn problem(&mut self, text: impl Into<String>) {
        self.say(Message::Problem(text.into()));
    }

    /// A change made here, with Undo for a few seconds.
    pub fn undoable(&mut self, text: impl Into<String>) {
        self.say(Message::Undo(text.into()));
    }

    /// What an agent did, with Show and Undo, until it is dismissed or replaced.
    pub fn agent(&mut self, text: impl Into<String>) {
        self.say(Message::Agent(text.into()));
    }

    /// How far something long has got, with Stop. Said again as it moves on; [`Island::done`] ends it.
    pub fn progress(&mut self, text: impl Into<String>, fraction: Option<f32>) {
        let message = Message::Progress { text: text.into(), fraction };
        match &mut self.message {
            // The same run moving on keeps its place rather than starting again.
            Some(posted) if matches!(posted.message, Message::Progress { .. }) => posted.message = message,
            _ => self.say(message),
        }
    }

    /// An answer with one action ("Open"), until it is dismissed or replaced.
    pub fn result(&mut self, text: impl Into<String>, action: &'static str) {
        self.say(Message::Result { text: text.into(), action });
    }

    /// The message is let go of: dismissed, acted on, or no longer true.
    pub fn done(&mut self) {
        self.message = None;
    }

    pub fn message(&self) -> Option<&Message> {
        self.message.as_ref().map(|p| &p.message)
    }

    /// Lets go of a message whose time is up, counting from when it was first drawn at `now`.
    fn tick(&mut self, now: f64) -> Option<f64> {
        let posted = self.message.as_mut()?;
        let seen = *posted.seen.get_or_insert(now);
        let lasts = posted.message.lasts()?;
        let left = seen + lasts - now;
        if left <= 0.0 {
            self.message = None;
            return None;
        }
        Some(left)
    }

    /// The one line the island shows when the panel is down. A problem, a notice, an undo and a
    /// run's progress stand over everything; then the match being stepped through; then the
    /// selection and an agent's change or an answer, the newer of the two; and at rest, `rest`.
    pub fn line(&mut self, stepping: Option<Line>, selection: Option<((usize, usize), Line)>, rest: Line) -> Line {
        // A selection is as new as when it was made.
        let key = selection.as_ref().map(|(span, _)| *span);
        if self.selection.map(|(span, _)| span) != key {
            self.posts += 1;
            self.selection = key.map(|span| (span, self.posts));
        }
        let message = self.message.as_ref();
        if let Some(posted) = message.filter(|p| p.message.urgent()) {
            return Line::of(&posted.message);
        }
        if let Some(line) = stepping {
            return line;
        }
        let made = self.selection.map_or(0, |(_, order)| order);
        match (message, selection) {
            (Some(posted), Some(_)) if posted.order > made => Line::of(&posted.message),
            (_, Some((_, line))) => line,
            (Some(posted), None) => Line::of(&posted.message),
            (None, None) => rest,
        }
    }
}

/// What a button on the island is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Previous,
    Next,
    Primer,
    Feature,
    Undo,
    Show,
    /// A result's one action.
    Open,
    Stop,
    Dismiss,
}

/// A button on the island's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub press: Press,
    pub label: &'static str,
    pub icon: Option<&'static [Node]>,
    /// A white pill; otherwise words, or a round dark button for an icon alone.
    pub solid: bool,
    pub tip: &'static str,
}

impl Button {
    const fn pill(press: Press, label: &'static str, icon: Option<&'static [Node]>, tip: &'static str) -> Button {
        Button { press, label, icon, solid: true, tip }
    }

    const fn round(press: Press, icon: &'static [Node], tip: &'static str) -> Button {
        Button { press, label: "", icon: Some(icon), solid: false, tip }
    }

    const fn words(press: Press, label: &'static str, tip: &'static str) -> Button {
        Button { press, label, icon: None, solid: false, tip }
    }
}

/// A run of words on the line, bold or not, quiet or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub strong: bool,
    pub quiet: bool,
}

fn plain(text: impl Into<String>) -> Word {
    Word { text: text.into(), strong: false, quiet: false }
}

fn strong(text: impl Into<String>) -> Word {
    Word { text: text.into(), strong: true, quiet: false }
}

fn quiet(text: impl Into<String>) -> Word {
    Word { text: text.into(), strong: false, quiet: true }
}

/// One line of the island, as it stands when the panel is down.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub icon: Option<&'static [Node]>,
    /// A short coloured tick before the words: an enzyme's, while its sites are stepped through.
    pub tick: Option<Color32>,
    pub words: Vec<Word>,
    /// The shortcut at the right end, at rest.
    pub key: Option<&'static str>,
    pub buttons: Vec<Button>,
    /// What it says is a problem.
    pub danger: bool,
    /// How far a run has got, drawn along the foot.
    pub progress: Option<f32>,
    /// It is search: a press opens the panel.
    pub rest: bool,
}

impl Line {
    fn new(words: Vec<Word>) -> Line {
        Line { icon: None, tick: None, words, key: None, buttons: Vec::new(), danger: false, progress: None, rest: false }
    }

    /// At rest: search, saying what it searches.
    pub fn rest(placeholder: &str) -> Line {
        Line { icon: Some(lucide::SEARCH), key: Some("⌘K"), rest: true, ..Line::new(vec![quiet(placeholder)]) }
    }

    /// The selection: where, how long, its Tm where one means something, its GC, and the two
    /// things made from it.
    pub fn selection(selected: &Selected) -> Line {
        let mut parts = vec![range(selected.start, selected.end)];
        // Today's Tm rule: given from 8 to 120 bases; where it means nothing it is left out.
        parts.extend(numbers(&selected.bases).into_iter().filter(|n| n != "Tm —"));
        Line {
            buttons: vec![
                Button::pill(Press::Primer, "Primer", Some(lucide::PLUS), "Make a primer from this selection (⌘⇧P)"),
                Button::pill(Press::Feature, "Feature", Some(lucide::PLUS), "Make this selection a feature (⌘⇧F)"),
            ],
            ..Line::new(vec![plain(parts.join(" · "))])
        }
    }

    /// The match being stepped through: "Match 3 of 4 · 921–933 → · 3 differences, in ori".
    pub fn matching(index: usize, m: &FindMatch, count: usize, within: Option<&str>) -> Line {
        let arrow = if m.forward { "→" } else { "←" };
        let mut words = vec![
            plain("Match "),
            strong(format!("{} of {count}", index + 1)),
            plain(format!(" · {} {arrow} · ", range(m.start, m.end))),
            strong(fit_words(m.differences)),
        ];
        if let Some(within) = within {
            words.push(plain(format!(", in {within}")));
        }
        Line { buttons: steps(), ..Line::new(words) }
    }

    /// An enzyme's sites being stepped through: "PvuII cuts twice · site 1 of 2, at 306".
    pub fn sites(enzyme: &str, index: usize, at: &[usize]) -> Line {
        let how = cuts_words(at);
        let how = how.split(", at").next().unwrap_or_default();
        let here = at.get(index).map_or(String::new(), |p| format!(", at {}", thousands(*p)));
        let words = vec![strong(enzyme), plain(format!(" {how} · site {} of {}{here}", index + 1, at.len()))];
        Line { tick: Some(theme::TOKENS.island.enzyme), buttons: steps(), ..Line::new(words) }
    }

    /// Walking through one of the open plasmid's lists, one press on ‹ › (or ⏎ ⇧⏎) at a time:
    /// "findprimer · primer 2 of 10 · 45–66". `start` and `end` are 0-based.
    pub fn walking(list: List, name: &str, index: usize, count: usize, start: usize, end: usize) -> Line {
        let one = match list {
            List::Primers => "primer",
            List::Features => "feature",
            List::Enzymes => "cuts once",
        };
        let words = vec![strong(name), plain(format!(" · {one} {} of {count} · {}", index + 1, range(start, end)))];
        let tick = (list == List::Enzymes).then_some(theme::TOKENS.island.enzyme);
        Line { tick, buttons: steps(), ..Line::new(words) }
    }

    /// A message, with its buttons.
    pub fn of(message: &Message) -> Line {
        let dismiss = Button::round(Press::Dismiss, lucide::X, "Dismiss");
        match message {
            Message::Notice(text) => Line::new(vec![plain(text.clone())]),
            Message::Problem(text) => Line { danger: true, buttons: vec![dismiss], ..Line::new(vec![plain(text.clone())]) },
            Message::Undo(text) => Line {
                buttons: vec![Button::pill(Press::Undo, "Undo", Some(lucide::UNDO_2), "Take this change back")],
                ..Line::new(vec![plain(text.clone())])
            },
            Message::Agent(text) => Line {
                icon: Some(lucide::SPARKLES),
                buttons: vec![
                    Button::words(Press::Show, "Show", "Show what changed"),
                    Button::pill(Press::Undo, "Undo", Some(lucide::UNDO_2), "Take your agent's change back"),
                    dismiss,
                ],
                ..Line::new(vec![quiet("Your agent "), plain(text.clone())])
            },
            Message::Progress { text, fraction } => Line {
                icon: Some(lucide::LOADER_2),
                progress: *fraction,
                buttons: vec![Button::pill(Press::Stop, "Stop", Some(lucide::SQUARE), "Stop")],
                ..Line::new(vec![plain(text.clone())])
            },
            Message::Result { text, action } => Line {
                icon: Some(lucide::CIRCLE_CHECK),
                buttons: vec![Button { press: Press::Open, label: action, icon: None, solid: true, tip: "" }, dismiss],
                ..Line::new(vec![plain(text.clone())])
            },
        }
    }
}

fn steps() -> Vec<Button> {
    vec![Button::round(Press::Previous, lucide::ARROW_LEFT, "Previous (⇧⏎)"), Button::round(Press::Next, lucide::ARROW_RIGHT, "Next (⏎)")]
}

/// What was done on the island this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// What is typed changed.
    Typed,
    /// The choosable row at this index was chosen (a press, or ⏎ on the highlighted one).
    Pick(usize),
    /// Exact or Close was switched.
    Mode(Mode),
    /// Escape, or a press away, folded the panel.
    Closed,
    /// Back from a list to the entries: its head's arrow, Escape, or ⌫ with nothing typed.
    Back,
    /// The list goes to the Contents panel on the right, which stays open while you work.
    Side(List),
    /// The full list of the places bases were found opened (true), or folded back into the small
    /// search (false).
    Expand(bool),
    /// One of the line's buttons.
    Press(Press),
    /// ⏎ or ⇧⏎ while a match is being stepped through and nothing else has the keys.
    Step(i32),
    /// Escape while a match is being stepped through: the search ends.
    EndSearch,
}

/// The panel, while typing.
pub struct Panel<'a> {
    pub sections: &'a [Section],
    /// The query is bases: how many, for the head with Exact | Close.
    pub bases: Option<usize>,
    /// The list the panel is turned into and how many it holds, for the head with its back arrow.
    pub list: Option<(List, usize)>,
    /// Where the live search for bases stands, for the small search the island stays while they
    /// are typed.
    pub searching: Option<Searching<'a>>,
}

/// Where the live search for bases stands: the place gone to, which of how many it is, and the
/// feature it sits in.
#[derive(Clone, Debug)]
pub struct Searching<'a> {
    pub index: usize,
    pub count: usize,
    pub here: Option<&'a FindMatch>,
    pub within: Option<String>,
    /// The plasmid searched, for saying it is not there.
    pub plasmid: &'a str,
}

/// Where the island stood this frame: its rect, and the + Primer and + Feature pills, which the
/// sheet each opens points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub rect: Rect,
    pub primer: Option<Rect>,
    pub feature: Option<Rect>,
}

fn text_font() -> FontId {
    theme::sans(theme::TOKENS.island.text)
}

fn bold_font() -> FontId {
    theme::sans_weight(theme::TOKENS.island.text, Weight::Bold)
}

/// The words on a white pill.
fn pill_font() -> FontId {
    theme::sans_weight(theme::TOKENS.island.pill_text, Weight::Semibold)
}

/// A button's height: a white pill a size under a round button.
fn button_height(b: &Button) -> f32 {
    let t = theme::TOKENS.island;
    if b.solid && !b.label.is_empty() { t.pill_h } else { t.button_h }
}

fn small_font() -> FontId {
    theme::sans_weight(theme::TOKENS.island.small, Weight::Semibold)
}

/// Draws the island on the dock's line at the foot of `area` (the work column), centred in `lane`,
/// the stretch of the line between the dock's items and Undo (`dock::lane`): the panel when it is
/// open and `panel` is given, growing up from there, else `line`.
pub fn show(ui: &mut Ui, area: Rect, lane: egui::Rangef, island: &mut Island, line: &Line, panel: Option<&Panel<'_>>) -> (Option<Outcome>, Drawn) {
    let t = theme::TOKENS.island;
    let now = ui.input(|i| i.time);
    if let Some(left) = island.tick(now) {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("bios-island"));
    let mut ui = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(area));
    ui.set_clip_rect(area);
    let bottom = crate::dock::island_top(area) + t.height;
    let place = Place { area, lane };
    let panel = panel.filter(|_| island.open);
    match panel {
        Some(panel) if panel.bases.is_some() && panel.searching.is_some() && !island.expanded => {
            let w = t.panel_width.min(lane.span().max(t.width.min(area.width() - 2.0 * t.pad)));
            draw_search(&mut ui, place, bottom, w, island, panel)
        }
        Some(panel) => {
            let w = t.panel_width.min(lane.span().max(t.width.min(area.width() - 2.0 * t.pad)));
            let room = t.input_h + theme::TOKENS.space.md + t.title_h + t.panel_rows_min as f32 * t.row;
            let h = panel_height(panel).max(room).max(island.tallest).min(area.height() - t.pad);
            island.tallest = h;
            let (outcome, rect) = draw_panel(&mut ui, place, bottom, w, h, island, panel);
            (outcome, Drawn { rect, primer: None, feature: None })
        }
        None => {
            island.open = false;
            island.tallest = 0.0;
            // At rest in a lane too short for its words, it says only what it is.
            let short;
            let line = if line.rest && line_width(&ui, line) > lane.span() {
                short = Line::rest("Search");
                &short
            } else {
                line
            };
            let want = line_size(&ui, line, lane.span());
            draw_line(&mut ui, place, bottom, want, line, island)
        }
    }
}

/// Where the island stands: the work column it is drawn in, and the stretch of the dock's line it
/// centres in.
#[derive(Clone, Copy)]
struct Place {
    area: Rect,
    lane: egui::Rangef,
}

impl Place {
    /// The left edge of a shape `w` wide: centred in the lane, and kept inside the work column when
    /// it is wider than the lane (an open panel in a narrow window grows over the items).
    fn left(self, w: f32) -> f32 {
        let pad = theme::TOKENS.island.pad;
        let left = self.lane.center() - w / 2.0;
        let room = (self.area.left() + pad)..=(self.area.right() - pad - w).max(self.area.left() + pad);
        left.clamp(*room.start(), *room.end()).round()
    }
}

/// The size `id` is easing toward `want`, so a change of shape is brief and calm.
fn eased(ui: &Ui, id: &str, want: Pos2) -> Pos2 {
    let s = theme::TOKENS.island.morph_s;
    let x = ui.ctx().animate_value_with_time(Id::unique(("island-w", id)), want.x, s);
    let y = ui.ctx().animate_value_with_time(Id::unique(("island-h", id)), want.y, s);
    pos2(x, y)
}

/// The room an icon or a tick takes before the words.
fn lead_width(line: &Line) -> f32 {
    if line.icon.is_some() || line.tick.is_some() { 26.0 } else { 0.0 }
}

/// What the words themselves take: the icon or tick that leads them, the words, and the shortcut
/// at the end.
fn words_width(ui: &Ui, line: &Line) -> f32 {
    let words: f32 = line.words.iter().map(|w| text_width(ui, &w.text, if w.strong { bold_font() } else { text_font() })).sum();
    let key = line.key.map_or(0.0, |k| text_width(ui, k, small_font()) + theme::TOKENS.space.lg);
    lead_width(line) + words + key
}

/// The words as one block, bold and quiet runs in order, wrapped to `wrap` and faded as the pill
/// reaches its size. Only the stacked rows lay the words out this way; on one line they are
/// painted run by run, as they always have been.
fn laid_words(ui: &Ui, line: &Line, wrap: f32, fade: impl Fn(Color32) -> Color32) -> Arc<Galley> {
    let t = theme::TOKENS.island;
    let mut job = LayoutJob {
        wrap: TextWrapping { max_width: wrap.max(1.0), max_rows: MOST_WORD_ROWS, overflow_character: Some('…'), ..TextWrapping::default() },
        ..LayoutJob::default()
    };
    for word in &line.words {
        let font = if word.strong { bold_font() } else { text_font() };
        let color = if word.quiet { t.muted } else { t.ink };
        job.append(&word.text, 0.0, TextFormat { font_id: font, color: fade(color), ..TextFormat::default() });
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// What the buttons take, each with the gap before it.
fn buttons_width(ui: &Ui, line: &Line) -> f32 {
    line.buttons.iter().map(|b| button_width(ui, b) + theme::TOKENS.space.md).sum()
}

/// What a line takes on one row, before it is given the width every line keeps.
fn line_need(ui: &Ui, line: &Line) -> f32 {
    2.0 * theme::TOKENS.island.pad + words_width(ui, line) + buttons_width(ui, line)
}

/// The pill's width for a line on one row: the one width every line keeps, more only when its
/// words and buttons need it.
fn line_width(ui: &Ui, line: &Line) -> f32 {
    line_need(ui, line).max(theme::TOKENS.island.width).ceil()
}

/// How big the pill wants to be in the room the dock's line leaves it (`dock::lane`).
///
/// Where its words and its buttons will not fit side by side — a long selection in a window that
/// is not wide — the words move up onto a row of their own and the buttons stay down on the line,
/// the way they stood before. The island grows taller instead of cutting the words off at the
/// first button (Max, 2026-12-16: "just move it up ... like how the dynamic island also can
/// change"). A line with no buttons, or none with words, has nothing to lift and keeps one row.
fn line_size(ui: &Ui, line: &Line, room: f32) -> Vec2 {
    let t = theme::TOKENS.island;
    // What it needs side by side, not the width it is given: a line that fits in the room is left
    // alone even where that room is under the island's own width.
    let two = !line.buttons.is_empty() && line.words.iter().any(|w| !w.text.is_empty());
    if line_need(ui, line) <= room || !two {
        return vec2(line_width(ui, line).min(room), t.height);
    }
    let wide = (2.0 * t.pad + words_width(ui, line).max(buttons_width(ui, line))).max(t.width).ceil().min(room);
    vec2(wide, t.height + word_rows(ui, line, wide) as f32 * t.stack_row)
}

/// How many rows the words take once they are on their own: one where they fit, more where the
/// room is narrower still, so a window at its smallest grows the island instead of squeezing it.
fn word_rows(ui: &Ui, line: &Line, wide: f32) -> usize {
    let t = theme::TOKENS.island;
    laid_words(ui, line, wide - 2.0 * t.pad - lead_width(line), |c| c).rows.len().clamp(1, MOST_WORD_ROWS)
}

fn button_width(ui: &Ui, b: &Button) -> f32 {
    let h = theme::TOKENS.island.button_h;
    match (b.solid, b.label.is_empty()) {
        (_, true) => h + 8.0,
        (true, false) => text_width(ui, b.label, pill_font()) + 2.0 * theme::TOKENS.space.md + if b.icon.is_some() { 14.0 } else { 0.0 },
        (false, false) => text_width(ui, b.label, bold_font()) + 2.0 * theme::TOKENS.space.md,
    }
}

/// The pill with one line on it: words and buttons side by side, or — where they will not fit —
/// the words on a row of their own above them ([`line_size`]).
fn draw_line(ui: &mut Ui, place: Place, bottom: f32, want: Vec2, line: &Line, island: &mut Island) -> (Option<Outcome>, Drawn) {
    let t = theme::TOKENS.island;
    // Two rows: the words lifted above the buttons, which stay where they stood on the line.
    let stacked = want.y > t.height + 0.5;
    let size = eased(ui, "island", want.to_pos2());
    let rect = Rect::from_min_size(pos2(place.left(size.x), bottom - size.y), vec2(size.x, size.y));
    let id = Id::unique("bios-island-line");
    // At rest it answers the pointer: a touch wider and taller, standing on the same line, and a
    // shade lighter, so it reads as something to press (Max, 2026-12-14).
    let lit = crate::primitives::hover_amount(
        ui,
        id,
        line.rest && size.y <= t.height + 0.5 && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p)),
    );
    let rect = Rect::from_min_max(rect.min - vec2(t.hover_grow * lit, t.hover_grow / 2.0 * lit), rect.max + vec2(t.hover_grow * lit, 0.0));
    let size = rect.size();
    let ground = if line.danger { t.danger_ground } else { theme::mix(t.row_active, t.ground, lit) };
    let painter = ui.painter().clone();
    // While it shrinks back from the panel it keeps the panel's corners, so it closes like a panel
    // and becomes a pill only at a pill's height: a pill's round ends on a tall shape are an oval.
    let radius = if size.y <= t.height + 0.5 { size.y / 2.0 } else { t.panel_radius.min(size.y / 2.0) };
    crate::primitives::shadow(&painter, rect, radius, theme::TOKENS.shadow.glass);
    painter.rect_filled(rect, CornerRadius::from(radius), ground);
    if let Some(fraction) = line.progress {
        let done =
            Rect::from_min_max(rect.left_bottom() - vec2(0.0, 3.0), pos2(rect.left() + rect.width() * fraction.clamp(0.0, 1.0), rect.bottom()));
        painter.with_clip_rect(rect.shrink2(vec2(rect.height() / 2.0, 0.0))).rect_filled(done, 0.0, theme::alpha(t.ink, 0.55));
    }
    let mut drawn = Drawn { rect, primer: None, feature: None };
    let mut outcome = None;
    // Words and buttons fade in as the pill reaches its size, so nothing is drawn squeezed.
    let ready = (((size.x - (want.x - 40.0)) / 40.0).min((size.y - (want.y - 20.0)) / 20.0)).clamp(0.0, 1.0);
    let response = ui.interact(rect, id, Sense::click());
    if line.rest {
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if response.clicked() {
            island.focus();
        }
    }
    let words_mid = if stacked { rect.top() + t.stack_row / 2.0 } else { rect.center().y };
    let buttons_mid = if stacked { rect.bottom() - t.height / 2.0 } else { rect.center().y };
    let mut x = rect.left() + t.pad;
    let fade = |c: Color32| theme::alpha(c, ready * f32::from(c.a()) / 255.0);
    if let Some(glyph) = line.icon {
        icon::paint(&painter, pos2(x + 8.0, words_mid), 16.0, glyph, fade(t.muted));
        x += 26.0;
    } else if let Some(tick) = line.tick {
        painter.rect_filled(
            Rect::from_center_size(pos2(x + 2.0, words_mid), vec2(3.0, 18.0)),
            CornerRadius::from(theme::TOKENS.radius.hair),
            fade(tick),
        );
        x += 14.0;
    }
    // The buttons from the right end, or centred on their own row.
    let mut right = rect.right() - t.pad / 2.0;
    if let Some(key) = line.key {
        right -= t.pad / 2.0;
        let r = painter.text(pos2(right, words_mid), Align2::RIGHT_CENTER, key, small_font(), fade(t.muted));
        right = r.left() - theme::TOKENS.space.lg;
    }
    let gap = theme::TOKENS.space.md;
    let mut placed = Vec::new();
    if stacked {
        // On a row of their own they stand centred, so the shape is balanced however long the
        // words above them are.
        let wide: f32 = line.buttons.iter().map(|b| button_width(ui, b)).sum::<f32>() + gap * (line.buttons.len() as f32 - 1.0);
        let mut at = rect.center().x - wide / 2.0;
        for b in &line.buttons {
            let (bw, bh) = (button_width(ui, b), button_height(b));
            placed.push((b, Rect::from_min_size(pos2(at, buttons_mid - bh / 2.0), vec2(bw, bh))));
            at += bw + gap;
        }
        right = rect.right() - t.pad;
    } else {
        for b in line.buttons.iter().rev() {
            let (bw, bh) = (button_width(ui, b), button_height(b));
            let r = Rect::from_min_size(pos2(right - bw, buttons_mid - bh / 2.0), vec2(bw, bh));
            placed.push((b, r));
            right = r.left() - gap;
        }
    }
    let words_clip = Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom()));
    let words_painter = painter.with_clip_rect(words_clip.intersect(rect));
    if stacked {
        // On their own rows the words wrap, so a window too narrow for them grows the island
        // rather than cutting them off.
        let galley = laid_words(ui, line, right - x, fade);
        let rows = galley.rows.len().max(1) as f32 * t.stack_row;
        words_painter.galley(pos2(x, rect.top() + (rows - galley.size().y) / 2.0), galley, t.ink);
    } else {
        for word in &line.words {
            let font = if word.strong { bold_font() } else { text_font() };
            let color = if word.quiet { t.muted } else { t.ink };
            let r = words_painter.text(pos2(x, words_mid), Align2::LEFT_CENTER, &word.text, font, fade(color));
            x = r.right();
        }
    }
    for (b, r) in placed {
        let response = ui.interact(r, id.with(b.press as u8), Sense::click());
        let response = if b.tip.is_empty() { response } else { response.on_hover_text(b.tip) };
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let lit = crate::primitives::hover_amount(ui, response.id, response.hovered());
        draw_button(&painter, r, b, lit, ready);
        if response.clicked() {
            outcome = Some(Outcome::Press(b.press));
        }
        match b.press {
            Press::Primer => drawn.primer = Some(r),
            Press::Feature => drawn.feature = Some(r),
            _ => {}
        }
    }
    // ⏎ and ⇧⏎ step through the matches, and Escape ends them, while nothing else has the keys.
    let stepping = line.buttons.iter().any(|b| b.press == Press::Next);
    if stepping && ui.ctx().memory(|m| m.focused().is_none()) {
        let (enter, shift, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift, i.key_pressed(Key::Escape)));
        if enter {
            outcome = Some(Outcome::Step(if shift { -1 } else { 1 }));
        } else if escape {
            outcome = Some(Outcome::EndSearch);
        }
    }
    if ready < 1.0 {
        ui.ctx().request_repaint();
    }
    (outcome, drawn)
}

fn draw_button(painter: &egui::Painter, r: Rect, b: &Button, lit: f32, ready: f32) {
    let t = theme::TOKENS.island;
    let fade = |c: Color32| theme::alpha(c, ready * f32::from(c.a()) / 255.0);
    let radius = CornerRadius::from(theme::TOKENS.radius.pill);
    if b.label.is_empty() {
        let ground = theme::mix(theme::TOKENS.color.muted, t.row_active, 0.2 * lit);
        painter.circle_filled(r.center(), r.height() / 2.0 + 2.0, fade(ground));
        if let Some(glyph) = b.icon {
            icon::paint(painter, r.center(), 15.0, glyph, fade(t.ink));
        }
        return;
    }
    if b.solid {
        painter.rect_filled(r, radius, fade(theme::mix(theme::TOKENS.color.row_hover, t.ink, lit)));
        let ink = theme::TOKENS.color.ink;
        let mut x = r.left() + theme::TOKENS.space.md;
        if let Some(glyph) = b.icon {
            icon::paint(painter, pos2(x + 5.0, r.center().y), 11.0, glyph, fade(ink));
            x += 14.0;
        }
        painter.text(pos2(x, r.center().y), Align2::LEFT_CENTER, b.label, pill_font(), fade(ink));
    } else {
        painter.text(r.center(), Align2::CENTER_CENTER, b.label, bold_font(), fade(theme::mix(t.ink, t.muted, lit)));
    }
}

/// The panel's height for its sections: the head for bases, the titles, the rows (no more than
/// `rows_max`), and the input line.
fn panel_height(panel: &Panel<'_>) -> f32 {
    let t = theme::TOKENS.island;
    let mut h = t.input_h + theme::TOKENS.space.md;
    if panel.bases.is_some() || panel.list.is_some() {
        h += t.title_h + theme::TOKENS.space.lg;
    }
    let mut rows = 0;
    for s in panel.sections {
        if rows >= t.rows_max {
            break;
        }
        if !s.title.is_empty() {
            h += t.title_h;
        }
        let n = if entries(s) { 1 } else { s.items.len().min(t.rows_max - rows) };
        rows += n;
        h += n as f32 * t.row;
    }
    h
}

/// A section of entries to the open plasmid's lists, which stand side by side on one row.
fn entries(section: &Section) -> bool {
    !section.items.is_empty() && section.items.iter().all(|i| matches!(i, Item::List { .. }))
}

/// The panel: the head for bases with Exact | Close, the sections, and the input at the foot.
fn draw_panel(ui: &mut Ui, place: Place, bottom: f32, w: f32, h: f32, island: &mut Island, panel: &Panel<'_>) -> (Option<Outcome>, Rect) {
    let t = theme::TOKENS.island;
    let size = eased(ui, "island", pos2(w, h));
    let rect = Rect::from_min_size(pos2(place.left(size.x), bottom - size.y), vec2(size.x, size.y));
    let painter = ui.painter().clone();
    let radius = t.panel_radius.min(size.y / 2.0);
    crate::primitives::shadow(&painter, rect, radius, theme::TOKENS.shadow.glass);
    painter.rect_filled(rect, CornerRadius::from(radius), t.ground);
    let inner = painter.with_clip_rect(rect.shrink(2.0));
    let mut outcome = None;

    let items = choosable(panel.sections);
    island.highlight = island.highlight.min(items.len().saturating_sub(1));
    // The arrow keys move the highlight before the field sees them.
    let (down, up) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp)));
    if down && !items.is_empty() {
        island.highlight = (island.highlight + 1) % items.len();
    }
    if up && !items.is_empty() {
        island.highlight = (island.highlight + items.len() - 1) % items.len();
    }

    // The input line at the foot.
    let input = Rect::from_min_max(pos2(rect.left(), rect.bottom() - t.input_h), rect.max);
    inner.hline((input.left() + theme::TOKENS.space.md)..=(input.right() - theme::TOKENS.space.md), input.top(), Stroke::new(1.0, t.hairline));
    let mid = input.center().y;
    icon::paint(&inner, pos2(input.left() + t.pad + 8.0, mid), 16.0, lucide::SEARCH, t.muted);
    let hint = items.get(island.highlight).map_or("", |i| i.hint(island.highlight == 0));
    let hint_font = theme::mono(theme::TOKENS.island.small);
    let hint_w = text_width(ui, hint, hint_font.clone());
    inner.text(pos2(input.right() - t.pad - theme::TOKENS.space.md, mid), Align2::RIGHT_CENTER, hint, hint_font, t.muted);
    let field = Rect::from_min_max(
        pos2(input.left() + t.pad + 28.0, mid - 12.0),
        pos2(input.right() - t.pad - hint_w - 2.0 * theme::TOKENS.space.lg, mid + 12.0),
    );
    let font = if panel.bases.is_some() { theme::mono(t.text + 1.0) } else { theme::sans(t.text + 1.0) };
    let placeholder = panel.list.map_or("Search, or type what to do", |(list, _)| list.filter_hint());
    let id = Id::unique("bios-island-input");
    let was_empty = island.query.is_empty();
    let edit = egui::TextEdit::singleline(&mut island.query)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::ZERO))
        .font(font.clone())
        .text_color(t.ink)
        .hint_text(egui::RichText::new(placeholder).font(font).color(t.muted))
        .align(Align2::LEFT_CENTER);
    let typed = ui.put(field, edit);
    if island.focus {
        typed.request_focus();
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(island.query.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), id);
        island.focus = false;
    }
    if typed.changed() {
        island.highlight = 0;
        outcome = Some(Outcome::Typed);
    }
    if typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !items.is_empty() {
        outcome = Some(Outcome::Pick(island.highlight));
    }
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    // In a list, Escape and ⌫ with nothing typed go back to the entries; a press away still folds it.
    if panel.list.is_some() && (escaped || (was_empty && typed.has_focus() && ui.input(|i| i.key_pressed(Key::Backspace)))) {
        return (Some(Outcome::Back), rect);
    }
    let pressed_away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !rect.contains(at)));
    if escaped || pressed_away {
        island.close();
        return (Some(Outcome::Closed), rect);
    }

    // From the top: the head for bases, then the sections, cut to what fits.
    let mut y = rect.top() + theme::TOKENS.space.md;
    let left = rect.left() + theme::TOKENS.space.md;
    let width = rect.width() - 2.0 * theme::TOKENS.space.md;
    if let Some(bases) = panel.bases {
        let head = Rect::from_min_size(pos2(left, y + theme::TOKENS.space.xs), vec2(width, t.title_h + theme::TOKENS.space.md));
        inner.text(
            pos2(head.left() + t.pad - theme::TOKENS.space.md, head.center().y),
            Align2::LEFT_CENTER,
            format!("Sequence · {bases} bases · both strands"),
            theme::sans_weight(t.small + 1.0, Weight::Semibold),
            t.muted,
        );
        let fold = Rect::from_center_size(pos2(head.right() - t.button_h / 2.0, head.center().y), vec2(t.button_h, t.button_h));
        if round_button(ui, &inner, fold, lucide::CHEVRON_DOWN, "bios-island-fold", "Show less").clicked() {
            outcome = Some(Outcome::Expand(false));
        }
        let head = Rect::from_min_max(head.min, pos2(fold.left() - theme::TOKENS.space.md, head.bottom()));
        if let Some(mode) = switch(ui, &inner, head, island.mode) {
            island.mode = mode;
            outcome = Some(Outcome::Mode(mode));
        }
        y += t.title_h + theme::TOKENS.space.lg;
    }
    if let Some((list, count)) = panel.list {
        let head = Rect::from_min_size(pos2(left, y + theme::TOKENS.space.xs), vec2(width, t.title_h + theme::TOKENS.space.md));
        if let Some(asked) = list_head(ui, &inner, head, list, count) {
            outcome = Some(asked);
        }
        y += t.title_h + theme::TOKENS.space.lg;
    }
    let mut index = 0;
    let mut rows = 0;
    let hover = ui.input(|i| i.pointer.hover_pos());
    for section in panel.sections {
        if rows >= t.rows_max {
            break;
        }
        if !section.title.is_empty() {
            inner.text(
                pos2(left + t.pad - theme::TOKENS.space.md, y + t.title_h / 2.0 + 2.0),
                Align2::LEFT_CENTER,
                &section.title,
                small_font(),
                t.faint,
            );
            y += t.title_h;
        }
        if entries(section) {
            let row = Rect::from_min_size(pos2(left, y), vec2(width, t.row));
            y += t.row;
            rows += 1;
            let mut x = row.left() + t.pad - theme::TOKENS.space.md;
            for item in &section.items {
                let Item::List { list, count } = item else { continue };
                let (chip, response) = entry_chip(ui, &inner, pos2(x, row.center().y), *list, *count, index, index == island.highlight);
                if response.hovered() && hover.is_some() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    island.highlight = index;
                }
                if response.clicked() {
                    outcome = Some(Outcome::Pick(index));
                }
                x = chip.right() + theme::TOKENS.space.md;
                index += 1;
            }
            continue;
        }
        for item in section.items.iter().take(t.rows_max - rows) {
            let row = Rect::from_min_size(pos2(left, y), vec2(width, t.row));
            y += t.row;
            rows += 1;
            if !item.choosable() {
                draw_item(ui, &inner, row, item);
                continue;
            }
            let response = ui.interact(row, Id::unique(("bios-island-row", index)), Sense::click());
            if response.hovered() && hover.is_some() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                island.highlight = index;
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if index == island.highlight {
                inner.rect_filled(row, CornerRadius::from(t.row_radius), t.row_active);
            }
            draw_item(ui, &inner, row, item);
            if response.clicked() {
                outcome = Some(Outcome::Pick(index));
            }
            index += 1;
        }
    }
    (outcome, rect)
}

/// A list's head: a back arrow, its name in bold and how many it holds, and at its right end
/// "Open at side", which sends the list to the Contents panel.
fn list_head(ui: &Ui, painter: &egui::Painter, head: Rect, list: List, count: usize) -> Option<Outcome> {
    let t = theme::TOKENS.island;
    let x = head.left() + t.pad - theme::TOKENS.space.md;
    let mid = head.center().y;
    let name = painter.text(pos2(x + 22.0, mid), Align2::LEFT_CENTER, list.title(), bold_font(), t.ink);
    painter.text(pos2(name.right() + theme::TOKENS.space.md, mid), Align2::LEFT_CENTER, thousands(count), text_font(), t.muted);
    let back = Rect::from_min_max(pos2(head.left(), head.top()), pos2(name.right() + theme::TOKENS.space.sm, head.bottom()));
    let response = ui.interact(back, Id::unique("bios-island-back"), Sense::click()).on_hover_text("Back (Esc)");
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        painter.rect_filled(back, CornerRadius::from(t.row_radius), theme::alpha(t.row_active, 0.6));
        painter.text(pos2(x + 22.0, mid), Align2::LEFT_CENTER, list.title(), bold_font(), t.ink);
    }
    icon::paint(painter, pos2(x + 8.0, mid), 16.0, lucide::CHEVRON_LEFT, if response.hovered() { t.ink } else { t.muted });
    if response.clicked() {
        return Some(Outcome::Back);
    }

    const SIDE: &str = "Open at side";
    let pad = theme::TOKENS.space.lg;
    let w = pad + 15.0 + theme::TOKENS.space.md + text_width(ui, SIDE, small_font()) + pad;
    let h = head.height() - theme::TOKENS.space.xs;
    let side = Rect::from_min_size(pos2(head.right() - w, mid - h / 2.0), vec2(w, h));
    let response = ui.interact(side, Id::unique("bios-island-side"), Sense::click()).on_hover_text("Keep this list open on the right");
    let on = response.hovered();
    if on {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.rect_filled(side, CornerRadius::from(h / 2.0), if on { t.row_active } else { t.hairline });
    let ink = if on { t.ink } else { t.muted };
    icon::paint(painter, pos2(side.left() + pad + 7.5, mid), 15.0, lucide::PANEL_RIGHT_CLOSE, ink);
    painter.text(pos2(side.left() + pad + 15.0 + theme::TOKENS.space.md, mid), Align2::LEFT_CENTER, SIDE, small_font(), ink);
    response.clicked().then_some(Outcome::Side(list))
}

/// An entry to one of the open plasmid's lists, standing at `at` (its left end, centred): its name
/// in bold, how many it holds and an arrow, on a quiet ground that lights with the highlight.
fn entry_chip(ui: &Ui, painter: &egui::Painter, at: Pos2, list: List, count: usize, index: usize, lit: bool) -> (Rect, egui::Response) {
    let t = theme::TOKENS.island;
    let pad = theme::TOKENS.space.lg;
    let gap = theme::TOKENS.space.sm;
    let count = thousands(count);
    let name_w = text_width(ui, list.title(), bold_font());
    let count_w = text_width(ui, &count, text_font());
    let w = pad + name_w + gap + count_w + gap + 14.0 + pad * 0.6;
    let h = t.row - 2.0 * theme::TOKENS.space.sm;
    let chip = Rect::from_min_size(pos2(at.x, at.y - h / 2.0), vec2(w, h));
    let response = ui.interact(chip, Id::unique(("bios-island-row", index)), Sense::click());
    let on = lit || response.hovered();
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.rect_filled(chip, CornerRadius::from(h / 2.0), if on { t.row_active } else { t.hairline });
    let mut x = chip.left() + pad;
    painter.text(pos2(x, at.y), Align2::LEFT_CENTER, list.title(), bold_font(), t.ink);
    x += name_w + gap;
    painter.text(pos2(x, at.y), Align2::LEFT_CENTER, &count, text_font(), t.muted);
    x += count_w + gap;
    icon::paint(painter, pos2(x + 7.0, at.y), 14.0, lucide::CHEVRON_RIGHT, if on { t.ink } else { t.muted });
    (chip, response)
}

/// A round button on the island's black: a glyph on the quiet ground, lighter on hover.
fn round_button(ui: &Ui, painter: &egui::Painter, r: Rect, glyph: &[Node], id: &str, tip: &str) -> egui::Response {
    let t = theme::TOKENS.island;
    let response = ui.interact(r, Id::unique(id), Sense::click()).on_hover_text(tip);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.circle_filled(r.center(), r.width() / 2.0, if response.hovered() { t.row_active } else { t.hairline });
    icon::paint(painter, r.center(), 16.0, glyph, if response.hovered() { t.ink } else { t.muted });
    response
}

/// How wide Exact | Close stands.
fn switch_width(ui: &Ui) -> f32 {
    let t = theme::TOKENS.island;
    let font = theme::sans_weight(t.small + 1.0, Weight::Semibold);
    ["Exact", "Close"].iter().map(|l| text_width(ui, l, font.clone()) + 2.0 * theme::TOKENS.space.lg).sum::<f32>() + 2.0 * theme::TOKENS.space.xs
}

/// The island while bases are searched: small, so the places can be seen. The field on top, still
/// taking the keys (⏎ and ⇧⏎ step), with Exact | Close and ˄ for the full list; under it the place
/// gone to (its strand, where, how it fits, the feature it sits in), which of how many, ‹ ›, and
/// + Primer and + Feature for what is selected there.
fn draw_search(ui: &mut Ui, place: Place, bottom: f32, w: f32, island: &mut Island, panel: &Panel<'_>) -> (Option<Outcome>, Drawn) {
    let t = theme::TOKENS.island;
    let space = theme::TOKENS.space;
    let h = t.input_h + t.search_row;
    let size = eased(ui, "island", pos2(w, h));
    let rect = Rect::from_min_size(pos2(place.left(size.x), bottom - size.y), vec2(size.x, size.y));
    let painter = ui.painter().clone();
    let radius = t.panel_radius.min(size.y / 2.0);
    crate::primitives::shadow(&painter, rect, radius, theme::TOKENS.shadow.glass);
    painter.rect_filled(rect, CornerRadius::from(radius), t.ground);
    let inner = painter.with_clip_rect(rect.shrink(2.0));
    let mut drawn = Drawn { rect, primer: None, feature: None };
    let mut outcome = None;
    let Some(searching) = panel.searching.as_ref() else { return (None, drawn) };

    // The field's line: the bases, Exact | Close, and ˄.
    let input = Rect::from_min_size(rect.min, vec2(rect.width(), t.input_h));
    let mid = input.center().y;
    icon::paint(&inner, pos2(input.left() + t.pad + 8.0, mid), 16.0, lucide::SEARCH, t.muted);
    let open = Rect::from_center_size(pos2(input.right() - t.pad / 2.0 - t.button_h / 2.0, mid), vec2(t.button_h, t.button_h));
    if round_button(ui, &inner, open, lucide::CHEVRON_UP, "bios-island-open", "Show every place (↑)").clicked() {
        outcome = Some(Outcome::Expand(true));
    }
    let switch_w = switch_width(ui);
    let head = Rect::from_min_max(pos2(open.left() - space.md - switch_w, mid - 14.0), pos2(open.left() - space.md, mid + 14.0));
    if let Some(mode) = switch(ui, &inner, head, island.mode) {
        island.mode = mode;
        outcome = Some(Outcome::Mode(mode));
    }
    let field = Rect::from_min_max(pos2(input.left() + t.pad + 28.0, mid - 12.0), pos2(head.left() - space.lg, mid + 12.0));
    let font = theme::mono(t.text + 1.0);
    let id = Id::unique("bios-island-input");
    let edit = egui::TextEdit::singleline(&mut island.query)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::ZERO))
        .font(font.clone())
        .text_color(t.ink)
        .hint_text(egui::RichText::new("Bases, or a name").font(font).color(t.muted))
        .align(Align2::LEFT_CENTER);
    // ↑ opens every place, taken before the field, which would move its cursor with it.
    if ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
        outcome = Some(Outcome::Expand(true));
    }
    let typed = ui.put(field, edit);
    if island.focus {
        typed.request_focus();
        island.focus = false;
    }
    if typed.changed() {
        outcome = Some(Outcome::Typed);
    }
    // ⏎ steps to the next place and ⇧⏎ back, and the field keeps the keys for more bases.
    if typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        let back = ui.input(|i| i.modifiers.shift);
        typed.request_focus();
        if searching.count > 0 {
            outcome = Some(Outcome::Step(if back { -1 } else { 1 }));
        }
    }
    // Escape folds it and ends the search, leaving the place selected. A press away does not:
    // the rows are there to be looked at and clicked while it stays.
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        island.close();
        return (Some(Outcome::Closed), drawn);
    }
    inner.hline((input.left() + space.md)..=(input.right() - space.md), input.bottom(), Stroke::new(1.0, t.hairline));

    // The place's line.
    let row = Rect::from_min_max(pos2(rect.left(), input.bottom()), rect.max);
    let mid = row.center().y;
    let mut x = row.left() + t.pad;
    let Some(here) = searching.here.filter(|_| searching.count > 0) else {
        let said = match island.mode {
            Mode::Exact => format!("Not in {} exactly. Close finds it with differences.", searching.plasmid),
            Mode::Close => format!("Nothing in {} is close enough.", searching.plasmid),
        };
        inner.text(pos2(x, mid), Align2::LEFT_CENTER, said, text_font(), t.muted);
        return (outcome, drawn);
    };
    // From the right: + Feature, + Primer, ›, ‹, then which of how many.
    let mut right = row.right() - t.pad / 2.0;
    let pills = [
        Button::pill(Press::Feature, "Feature", Some(lucide::PLUS), "Make these bases a feature (⌘⇧F)"),
        Button::pill(Press::Primer, "Primer", Some(lucide::PLUS), "Make a primer here, keeping the searched bases (⌘⇧P)"),
    ];
    for b in &pills {
        let (bw, bh) = (button_width(ui, b), button_height(b));
        let r = Rect::from_min_size(pos2(right - bw, mid - bh / 2.0), vec2(bw, bh));
        let response = ui.interact(r, Id::unique(("bios-island-search", b.press as u8)), Sense::click()).on_hover_text(b.tip);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let lit = crate::primitives::hover_amount(ui, response.id, response.hovered());
        draw_button(&inner, r, b, lit, 1.0);
        if response.clicked() {
            outcome = Some(Outcome::Press(b.press));
        }
        match b.press {
            Press::Primer => drawn.primer = Some(r),
            Press::Feature => drawn.feature = Some(r),
            _ => {}
        }
        right = r.left() - space.md;
    }
    right -= space.md;
    for (glyph, by, tip, id) in
        [(lucide::ARROW_RIGHT, 1, "Next place (⏎)", "bios-island-next"), (lucide::ARROW_LEFT, -1, "Place before (⇧⏎)", "bios-island-prev")]
    {
        let r = Rect::from_min_size(pos2(right - t.button_h, mid - t.button_h / 2.0), vec2(t.button_h, t.button_h));
        if round_button(ui, &inner, r, glyph, id, tip).clicked() {
            outcome = Some(Outcome::Step(by));
        }
        right = r.left() - space.sm;
    }
    let count = format!("{} of {}", searching.index + 1, searching.count);
    let r = inner.text(pos2(right - space.md, mid), Align2::RIGHT_CENTER, count, bold_font(), t.ink);
    right = r.left() - space.lg;

    // From the left, cut off before what stands at the right: the strand, where, how it fits, and
    // the feature it sits in.
    let words = inner.with_clip_rect(Rect::from_min_max(pos2(x, row.top()), pos2(right, row.bottom())).intersect(rect));
    icon::paint(&words, pos2(x + 8.0, mid), 16.0, if here.forward { lucide::ARROW_RIGHT } else { lucide::ARROW_LEFT }, t.ink);
    x += 26.0;
    let r = words.text(pos2(x, mid), Align2::LEFT_CENTER, range(here.start, here.end), theme::mono_weight(t.text, Weight::Semibold), t.ink);
    x = r.right() + space.lg;
    let exact = here.differences == 0;
    let r = words.text(
        pos2(x, mid),
        Align2::LEFT_CENTER,
        fit_words(here.differences),
        theme::sans_weight(t.text, Weight::Semibold),
        if exact { t.exact } else { t.ink },
    );
    x = r.right();
    if let Some(within) = &searching.within {
        words.text(pos2(x, mid), Align2::LEFT_CENTER, format!(" · in {within}"), text_font(), t.muted);
    }
    (outcome, drawn)
}

/// Exact | Close at the head's right end: the chosen one a white chip.
fn switch(ui: &mut Ui, painter: &egui::Painter, head: Rect, mode: Mode) -> Option<Mode> {
    let t = theme::TOKENS.island;
    let font = theme::sans_weight(t.small + 1.0, Weight::Semibold);
    let labels = [("Exact", Mode::Exact), ("Close", Mode::Close)];
    let widths: Vec<f32> = labels.iter().map(|(l, _)| text_width(ui, l, font.clone()) + 2.0 * theme::TOKENS.space.lg).collect();
    let total: f32 = widths.iter().sum::<f32>() + 2.0 * theme::TOKENS.space.xs;
    let h = head.height() - theme::TOKENS.space.xs;
    let group = Rect::from_min_size(pos2(head.right() - total, head.center().y - h / 2.0), vec2(total, h));
    painter.rect_filled(group, CornerRadius::from(theme::TOKENS.radius.sm + 2.0), t.hairline);
    let mut x = group.left() + theme::TOKENS.space.xs;
    let mut chosen = None;
    for ((label, which), w) in labels.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, group.top() + theme::TOKENS.space.xs), vec2(w, h - 2.0 * theme::TOKENS.space.xs));
        let on = mode == *which;
        if on {
            painter.rect_filled(r, CornerRadius::from(theme::TOKENS.radius.sm), t.ink);
        }
        painter.text(r.center(), Align2::CENTER_CENTER, *label, font.clone(), if on { theme::TOKENS.color.ink } else { t.muted });
        let response = ui.interact(r, Id::unique(("bios-island-mode", *label)), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() && !on {
            chosen = Some(*which);
        }
        x += w;
    }
    chosen
}

/// One row: its glyph, its name in bold and what it is in the quieter ink; a place says where,
/// how it fits, the feature it sits in and a small line of the plasmid with it marked.
fn draw_item(ui: &Ui, painter: &egui::Painter, row: Rect, item: &Item) {
    let t = theme::TOKENS.island;
    let mid = row.center().y;
    let glyph_x = row.left() + t.pad - theme::TOKENS.space.md + 8.0;
    let words_x = row.left() + t.pad - theme::TOKENS.space.md + 28.0;
    let gap = theme::TOKENS.space.lg;
    let named = |glyph: &[Node], color: Color32, name: &str, detail: &str| {
        icon::paint(painter, pos2(glyph_x, mid), 15.0, glyph, color);
        let r = painter.text(pos2(words_x, mid), Align2::LEFT_CENTER, name, bold_font(), t.ink);
        painter.with_clip_rect(row.intersect(painter.clip_rect())).text(
            pos2(r.right() + gap, mid),
            Align2::LEFT_CENTER,
            detail,
            text_font(),
            t.muted,
        );
    };
    match item {
        Item::Feature { name, detail, .. } => named(lucide::TAGS, t.muted, name, detail),
        Item::Primer { name, forward, detail, mismatches, .. } => {
            named(if *forward { lucide::ARROW_RIGHT } else { lucide::ARROW_LEFT }, t.ink, name, detail);
            if *mismatches > 0 {
                let said = if *mismatches == 1 { "1 mismatch".to_string() } else { format!("{mismatches} mismatches") };
                painter.text(pos2(row.right() - t.pad + theme::TOKENS.space.md, mid), Align2::RIGHT_CENTER, said, text_font(), t.differs);
            }
        }
        Item::List { list, count } => named(lucide::CHEVRON_RIGHT, t.muted, list.title(), &thousands(*count)),
        Item::Enzyme { name, detail } => named(lucide::SCISSORS, t.enzyme, name, detail),
        Item::Do { title, detail, .. } => named(lucide::PLAY, t.muted, title, detail),
        Item::Other { name, detail, .. } => named(lucide::DNA, t.muted, name, detail),
        Item::Says(text) => {
            painter.text(pos2(row.left() + t.pad - theme::TOKENS.space.md, mid), Align2::LEFT_CENTER, text, text_font(), t.ink);
        }
        Item::Place { range, forward, fit, exact, within, at, .. } => {
            icon::paint(painter, pos2(glyph_x, mid), 15.0, if *forward { lucide::ARROW_RIGHT } else { lucide::ARROW_LEFT }, t.ink);
            painter.text(pos2(words_x, mid), Align2::LEFT_CENTER, range, theme::mono_weight(t.text, Weight::Semibold), t.ink);
            let fit_x = words_x + text_width(ui, "2,396–2,408", theme::mono_weight(t.text, Weight::Semibold)) + 2.0 * gap;
            painter.text(
                pos2(fit_x, mid),
                Align2::LEFT_CENTER,
                fit,
                theme::sans_weight(t.text, Weight::Semibold),
                if *exact { t.exact } else { t.muted },
            );
            let line = Rect::from_min_size(pos2(row.right() - t.pad + theme::TOKENS.space.md - t.line_w, mid - 6.0), vec2(t.line_w, 12.0));
            painter.hline(line.x_range(), mid, Stroke::new(1.0, theme::alpha(t.muted, 0.5)));
            let tick = line.left() + line.width() * at.clamp(0.0, 1.0);
            painter.vline(tick, line.y_range(), Stroke::new(2.0, theme::TOKENS.color.sana_blue));
            if let Some(within) = within {
                painter.text(pos2(line.left() - gap, mid), Align2::RIGHT_CENTER, format!("in {within}"), text_font(), t.muted);
            }
        }
    }
}

/// What was searched, laid over the plasmid's bases at a close match: the query's letters as they
/// read on the top strand, standing over the selected stretch, the ones that differ in red, and
/// "You searched" before them. `piece` is the selection's highlight across the strands in its
/// topmost row on screen and `first` the base it starts at; `start` is the match's first base and
/// `bases` the query read on the top strand, one letter a base from `start`.
pub fn searched_overlay(ui: &Ui, clip: Rect, (piece, first, last): (Rect, usize, usize), c: &Construct, start: usize, bases: &str) {
    let count = last.checked_sub(first).map_or(0, |d| d + 1);
    if count == 0 || bases.is_empty() || !clip.intersects(piece) {
        return;
    }
    let pitch = piece.width() / count as f32;
    let size = (pitch * 1.25).clamp(9.0, 14.0);
    let font = theme::mono_weight(size, Weight::Semibold);
    let layer = egui::LayerId::new(egui::Order::Middle, Id::unique("bios-island-searched"));
    let painter = ui.ctx().layer_painter(layer).with_clip_rect(clip);
    let y = piece.top() - size * 0.9;
    let n = c.len().max(1);
    let letters: Vec<char> = bases.chars().collect();
    let t = theme::TOKENS.island;
    let air = Rect::from_min_max(pos2(piece.left() - 2.0, y - size * 0.7), pos2(piece.right() + 2.0, y + size * 0.6));
    painter.rect_filled(air, CornerRadius::from(theme::TOKENS.radius.chip), theme::alpha(theme::TOKENS.color.cell, 0.92));
    for k in 0..count {
        let base = (first + k) % n;
        let Some(&letter) = letters.get((base + n - start) % n) else { continue };
        let theirs = c.sequence.as_bytes().get(base).map(|b| b.to_ascii_uppercase() as char);
        let color = if theirs == Some(letter) { theme::TOKENS.color.muted } else { t.differs };
        painter.text(pos2(piece.left() + pitch * (k as f32 + 0.5), y), Align2::CENTER_CENTER, letter.to_string(), font.clone(), color);
    }
    if first % n == start % n {
        // Clear of the number the rows tag the selection's first base with.
        painter.text(
            pos2(piece.left() - 4.0 * theme::TOKENS.space.md, y),
            Align2::RIGHT_CENTER,
            "You searched",
            theme::sans_weight(theme::TOKENS.text.small, Weight::Semibold),
            theme::TOKENS.color.muted,
        );
    }
}

/// The query as it reads on the plasmid's top strand at a match: itself on the forward strand,
/// its reverse complement on the reverse.
pub fn on_top_strand(query: &str, forward: bool) -> String {
    if forward { query.to_string() } else { revcomp(query) }
}

#[cfg(test)]
mod tests {
    use bios_core::{Construct, Feature};

    use super::{Ask, Contents, Doable, Island, Item, Line, List, Message, Other, as_bases, cuts_words, feature_around, fit_words, sections};
    use crate::contents_panel::{OnceRow, listed_features, listed_primers};
    use crate::find_bar::FindMatch;

    fn puc19() -> Construct {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../bios-core/tests/fixtures/pUC19.gb");
        let text = std::fs::read_to_string(path).unwrap();
        bios_core::genbank::read(&text).unwrap()
    }

    fn ask<'a>(query: &'a str, c: &'a Construct, places: &'a [FindMatch], doable: &'a [Doable], others: &'a [Other]) -> Ask<'a> {
        Ask {
            query,
            plasmid: Some(c),
            places,
            doable,
            others_title: "Other plasmids in Sample Lab",
            others,
            none_elsewhere: as_bases(query).map(|_| "None of the other plasmids has it exactly."),
            contents: None,
        }
    }

    /// pUC19 (which carries M13 fwd and M13 rev) with two more primers on it, as a person adds them: M13 fwd as the plasmid reads, and a
    /// reverse primer whose own bases (`/sequence`) differ from the plasmid at one of them.
    fn with_primers() -> Construct {
        let mut c = puc19();
        let primer = |name: &str, start: usize, end: usize, strand: bios_core::Strand, notes: Vec<(String, Vec<String>)>| Feature {
            name: name.into(),
            kind: "primer_bind".into(),
            start,
            end,
            strand,
            segments: vec![bios_core::Segment::new(start, end)],
            notes,
            start_fuzzy: None,
            end_fuzzy: None,
            location_operator: None,
            location_unsupported: None,
        };
        let fwd = c.sequence.find("GTAAAACGACGGCCAGT").unwrap();
        c.features.push(primer("M13 fwd", fwd, fwd + 16, bios_core::Strand::Forward, Vec::new()));
        // M13 rev reads CAGGAAACAGCTATGAC on the bottom strand; this one says CAGGAAACAGCTATCAC.
        let rev = c.sequence.find(&bios_core::seq::revcomp("CAGGAAACAGCTATGAC")).unwrap();
        let own = vec![("sequence".to_string(), vec!["CAGGAAACAGCTATCAC".to_string()])];
        c.features.push(primer("M13 rev*", rev, rev + 16, bios_core::Strand::Reverse, own));
        c
    }

    fn contents<'a>(list: Option<List>, features: &'a [usize], primers: &'a [usize], once: &'a [OnceRow], entries: bool) -> Contents<'a> {
        Contents { list, features, primers, once, entries }
    }

    #[test]
    fn opened_with_nothing_typed_it_offers_the_plasmids_lists_with_how_many_each_holds() {
        let c = with_primers();
        let (features, primers) = (listed_features(&c, false), listed_primers(&c));
        let once = [OnceRow { name: "EcoRI", start: 395, end: 400 }];
        let others = [Other { name: "pMINI".into(), detail: "Backbones".into() }];
        let at_rest = |entries: bool, query: &str| {
            let given = contents(None, &features, &primers, &once, entries);
            sections(&Ask { others_title: "Plasmids in Sample Lab", contents: Some(given), ..ask(query, &c, &[], &[], &others) })
        };
        let found = at_rest(true, "");
        assert_eq!(found[0].title, "In pUC19");
        assert_eq!(
            found[0].items,
            vec![
                Item::List { list: List::Primers, count: 4 },
                Item::List { list: List::Features, count: features.len() },
                Item::List { list: List::Enzymes, count: 1 },
            ]
        );
        assert_eq!(found[1].title, "Plasmids in Sample Lab", "the plasmids to open come after");
        assert_eq!(at_rest(false, "")[0].title, "Plasmids in Sample Lab", "not while the Contents panel lists them");
        assert!(at_rest(true, "lac").iter().all(|s| !s.items.iter().any(|i| matches!(i, Item::List { .. }))), "typing searches instead");
    }

    #[test]
    fn a_list_shows_only_itself_narrowed_by_what_is_typed_and_a_primer_says_where_it_does_not_pair() {
        let c = with_primers();
        let (features, primers) = (listed_features(&c, false), listed_primers(&c));
        let in_list = |list: List, query: &str| {
            let given = contents(Some(list), &features, &primers, &[], true);
            let others = [Other { name: "pMINI".into(), detail: "Backbones".into() }];
            sections(&Ask { contents: Some(given), ..ask(query, &c, &[], &[], &others) })
        };
        let found = in_list(List::Primers, "");
        assert_eq!(found.len(), 1, "nothing else is listed: {found:?}");
        let said: Vec<(String, bool, usize)> = found[0]
            .items
            .iter()
            .map(|i| match i {
                Item::Primer { name, forward, mismatches, .. } => (name.clone(), *forward, *mismatches),
                other => panic!("{other:?}"),
            })
            .collect();
        // pUC19's own M13 primers, then the two added, in the order they start.
        let want = [("M13 fwd", true, 0), ("M13 fwd", true, 0), ("M13 rev", false, 0), ("M13 rev*", false, 1)];
        assert_eq!(said, want.map(|(n, f, m)| (n.to_string(), f, m)));
        let Item::Primer { detail, .. } = &found[0].items[0] else { panic!("{found:?}") };
        assert!(detail.contains("17 bases") && detail.ends_with('°'), "{detail}");

        let narrowed = in_list(List::Primers, "rev");
        assert_eq!(narrowed[0].items.len(), 2, "M13 rev and M13 rev*");
        assert_eq!(in_list(List::Primers, "zzz")[0].items, vec![Item::Says("Nothing here is called \"zzz\".".into())]);
        assert_eq!(in_list(List::Enzymes, "")[0].items, vec![Item::Says("No enzyme in the set cuts it once.".into())]);
    }

    #[test]
    fn a_list_longer_than_the_panel_says_how_many_more_there_are() {
        let c = puc19();
        let once: Vec<OnceRow> = (0..20).map(|n| OnceRow { name: "EcoRI", start: n * 10, end: n * 10 + 5 }).collect();
        let given = contents(Some(List::Enzymes), &[], &[], &once, true);
        let found = sections(&Ask { contents: Some(given), ..ask("", &c, &[], &[], &[]) });
        let fits = crate::theme::TOKENS.island.rows_max;
        assert_eq!(found[0].items.len(), fits);
        assert_eq!(found[0].items[fits - 1], Item::Says(format!("{} more. Type to narrow them.", 20 - (fits - 1))));
    }

    #[test]
    fn a_list_closes_with_the_panel_and_back_returns_to_the_entries() {
        let mut island = Island::default();
        island.focus();
        island.browse(List::Primers);
        island.query = "rev".into();
        island.back();
        assert_eq!((island.list, island.query.as_str(), island.is_open()), (None, "", true));
        island.browse(List::Features);
        island.close();
        assert_eq!(island.list, None, "it opens on its entries the next time");
        assert!(island.query.is_empty());
    }

    #[test]
    fn bases_are_told_from_names() {
        assert_eq!(as_bases("CAGCTGGCGAAAG").as_deref(), Some("CAGCTGGCGAAAG"));
        assert_eq!(as_bases("cagc tggc\n12 gaaag").as_deref(), Some("CAGCTGGCGAAAG"), "a pasted sequence's spaces and numbers go");
        assert_eq!(as_bases("acgu ac").as_deref(), Some("ACGTAC"), "RNA reads as DNA");
        // The letters tell a sequence from a name, not the length (Max, 2026-12-15). These three
        // hold letters that are not bases, so they are names however long they are.
        assert_eq!(as_bases("eco"), None);
        assert_eq!(as_bases("EcoRI"), None);
        assert_eq!(as_bases("lac promoter"), None);
        // Short runs of bases were read as words until 2026-12-15, when the floor went from the
        // aligner's six to three: a site worth looking for is often shorter than six, and Bios
        // refusing to look for it was the annoyance. Under the aligner's floor they are found
        // exactly rather than fitted.
        assert_eq!(as_bases("GATC").as_deref(), Some("GATC"));
        assert_eq!(as_bases("CAT").as_deref(), Some("CAT"), "a word that is all bases is still a sequence; its names are listed beside it");
        assert_eq!(as_bases("AT"), None, "two bases are in everything many times over");
    }

    #[test]
    fn cuts_and_fits_are_said_in_words() {
        assert_eq!(cuts_words(&[]), "doesn't cut");
        assert_eq!(cuts_words(&[396]), "cuts once, at 396");
        assert_eq!(cuts_words(&[306, 628]), "cuts twice, at 306 and 628");
        assert_eq!(cuts_words(&[1, 2, 2400]), "cuts 3 times, at 1, 2 and 2,400");
        assert_eq!(cuts_words(&[1, 2, 3, 4]), "cuts 4 times");
        assert_eq!(fit_words(0), "exact");
        assert_eq!(fit_words(1), "1 difference");
        assert_eq!(fit_words(3), "3 differences");
    }

    #[test]
    fn a_name_lists_enzymes_and_features_then_what_to_do_then_elsewhere() {
        let c = puc19();
        let doable = [Doable {
            command: "digest_plasmid",
            title: "Digest pUC19".into(),
            description: "Cut a plasmid with enzymes and give the bands.",
            keywords: "Digest".into(),
        }];
        let others = [Other { name: "pMINI".into(), detail: "EcoRI at 88".into() }];
        let found = sections(&ask("eco", &c, &[], &doable, &others));
        let titles: Vec<&str> = found.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["In pUC19", "Other plasmids in Sample Lab"], "no command is named eco");
        let Item::Enzyme { name, detail } = &found[0].items[0] else { panic!("{:?}", found[0].items) };
        assert_eq!((*name, detail.as_str()), ("EcoRI", "cuts once, at 396"));
        let found = sections(&ask("digest", &c, &[], &doable, &[]));
        assert_eq!(found.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Do"], "nothing else is called digest");
        let found = sections(&ask("lacZ", &c, &[], &doable, &[]));
        assert!(matches!(&found[0].items[0], Item::Feature { name, .. } if name == "lacZ alpha"), "{found:?}");
    }

    #[test]
    fn bases_list_their_places_with_how_each_fits_and_where_it_sits() {
        let c = puc19();
        let m = |start: usize, end: usize, forward: bool, differences: usize| FindMatch { start, end, forward, label: String::new(), differences };
        let places = [m(305, 317, true, 0), m(298, 310, false, 2), m(920, 932, true, 3), m(2395, 2407, false, 3)];
        let found = sections(&ask("CAGCTGGCGAAAG", &c, &places, &[], &[]));
        assert_eq!(found[0].title, "In pUC19 · 4 places");
        let rows: Vec<(String, bool, String, Option<String>)> = found[0]
            .items
            .iter()
            .map(|i| match i {
                Item::Place { range, forward, fit, within, .. } => (range.clone(), *forward, fit.clone(), within.clone()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(rows[0], ("306–318".into(), true, "exact".into(), Some("lacZ alpha".into())));
        assert_eq!(rows[1], ("299–311".into(), false, "2 differences".into(), Some("lacZ alpha".into())));
        assert_eq!(rows[3].0, "2,396–2,408");
        // Nothing else has it: it is said, and there is no Do section for bases.
        assert_eq!(found[1].title, "Other plasmids in Sample Lab");
        assert_eq!(found[1].items, [Item::Says("None of the other plasmids has it exactly.".into())]);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn an_empty_query_lists_the_plasmids_to_open() {
        let c = puc19();
        let others = [Other { name: "pMINI".into(), detail: "Backbones".into() }];
        let found = sections(&Ask { others_title: "Plasmids in Sample Lab", ..ask("", &c, &[], &[], &others) });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Plasmids in Sample Lab");
    }

    #[test]
    fn the_feature_around_a_place_is_the_smallest_that_holds_it_and_through_the_origin() {
        let like = puc19().features[0].clone();
        let feature = |name: &str, start: usize, end: usize| Feature { name: name.into(), kind: "misc_feature".into(), start, end, ..like.clone() };
        let c = Construct {
            name: "t".into(),
            circular: true,
            sequence: "A".repeat(100),
            features: vec![feature("big", 0, 80), feature("small", 10, 30), feature("round", 90, 9)],
            ..Construct::default()
        };
        assert_eq!(feature_around(&c, 12, 20).as_deref(), Some("small"));
        assert_eq!(feature_around(&c, 25, 40).as_deref(), Some("big"));
        assert_eq!(feature_around(&c, 95, 3).as_deref(), Some("round"));
        assert_eq!(feature_around(&c, 85, 88), None);
    }

    #[test]
    fn what_the_island_says_goes_by_what_matters_now() {
        let mut island = Island::default();
        let rest = Line::rest("Search pUC19, or type what to do");
        let picked = |n: usize| ((n, n + 10), Line::rest(&format!("selection {n}")));
        assert_eq!(island.line(None, None, rest.clone()), rest);
        // An agent's change shows until a selection made after it.
        island.agent("inserted 24 bp at 401");
        assert_eq!(island.line(None, None, rest.clone()), Line::of(&Message::Agent("inserted 24 bp at 401".into())));
        assert_eq!(island.line(None, Some(picked(1)), rest.clone()), picked(1).1);
        // A change that comes while something is selected shows over it.
        island.agent("removed lac operator");
        assert_eq!(island.line(None, Some(picked(1)), rest.clone()), Line::of(&Message::Agent("removed lac operator".into())));
        // A notice stands over a match being stepped through; the match over the selection.
        let stepping = Line::rest("match");
        island.done();
        assert_eq!(island.line(Some(stepping.clone()), Some(picked(2)), rest.clone()), stepping);
        island.notice("Copied 13 bases");
        assert_eq!(island.line(Some(stepping.clone()), Some(picked(2)), rest.clone()), Line::of(&Message::Notice("Copied 13 bases".into())));
    }

    #[test]
    fn a_notice_goes_after_its_seconds_and_a_problem_stays() {
        let mut island = Island::default();
        island.notice("Copied");
        assert!(island.tick(10.0).is_some(), "its time starts when it is first drawn");
        assert!(island.tick(13.9).is_some());
        assert!(island.tick(14.1).is_none());
        assert!(island.message().is_none());
        island.problem("Not saved");
        assert!(island.tick(10.0).is_none());
        assert!(island.tick(1000.0).is_none());
        assert_eq!(island.message(), Some(&Message::Problem("Not saved".into())));
        island.progress("Building 1 of 6", Some(0.1));
        island.progress("Building 2 of 6", Some(0.3));
        assert_eq!(island.message(), Some(&Message::Progress { text: "Building 2 of 6".into(), fraction: Some(0.3) }));
    }
}
