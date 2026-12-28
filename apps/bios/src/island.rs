//! The island in the window: what it says on each screen, the search behind it, and what each of
//! its choices does, always through the engine's commands. What it looks like is `bios_ui::island`.
//!
//! It is search at rest (⌘K, ⌘F and ⌘P all open it): the open plasmid's features, enzymes and the
//! places its bases are, the things Bios can do, and the project's other plasmids. A choice made
//! there may leave a search live, whose places it steps through ("Match 3 of 4") and the map and
//! the navigator mark in blue. Otherwise it says the selection, with + Primer and + Feature, and
//! what happens: a notice, a problem, a change that can be undone, an agent's change, a run's
//! progress, an answer.

use std::path::PathBuf;

use bios_core::find_align::FIND_MIN_NT;
use bios_project::{Actor, ConstructId, Entry};
use bios_ui::find_bar::{self, FindBar, FindMatch, Mode, find_matches, is_enzyme};
use bios_ui::island::{self, Doable, Item, Line, Message, Other, Outcome, Panel, Press, Section, as_bases};
use bios_ui::selection_readout::Selected;
use bios_ui::side_panel::Side;
use bios_ui::sidebar::Place;
use egui::Rect;
use serde_json::{Value, json};

use crate::{App, menus};

/// What one of the island's buttons acts on, beside what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// Undo takes back the change that made this version of the plasmid, if nothing came after.
    Undo { plasmid: ConstructId, version: u64 },
    /// Undo brings a deleted plasmid back.
    Restore(ConstructId),
    /// An agent's change: Show goes to it, Undo takes it back.
    Agent { plasmid: ConstructId, version: u64, span: Option<(usize, usize)> },
}

/// Where somewhere else the island lists leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Elsewhere {
    Plasmid(ConstructId, Option<(usize, usize)>),
    Project(PathBuf),
    /// A plasmid in a project that is not open: the project's folder, and the plasmid's id in it.
    InProject(PathBuf, String),
}

/// What the panel's sections were made for: what is typed, Exact or Close, the plasmid's revision,
/// the project's stamp, the place, the aligner's answer, whether the search is live, the list the
/// panel is turned into and whether the Contents panel is open.
type MadeFor = (String, Mode, u64, u64, Place, u64, bool, Option<island::List>, bool);

/// How many plasmids from other projects the projects page's search offers at once: enough to
/// find one by name, few enough that the project rows above them are not pushed out of sight.
const MOST_ELSEWHERE: usize = 20;

/// The island's state in the window beside `bios_ui::island::Island`.
#[derive(Default)]
pub(crate) struct Isle {
    pub(crate) island: island::Island,
    /// What the message's buttons act on.
    pub(crate) act: Option<Act>,
    /// A choice in the panel left a search live, and the island steps through its places.
    pub(crate) stepping: bool,
    /// One of the plasmid's lists being walked through on the island, and where in it: started
    /// by choosing a primer, feature or enzyme from a list, on the island or in the Contents panel.
    pub(crate) walk: Option<(island::List, usize)>,
    /// The panel's sections, what they were made for, and where each of somewhere else leads.
    sections: Vec<Section>,
    made_for: Option<MadeFor>,
    /// How many the list the panel is turned into holds, before what is typed narrows it.
    list_count: Option<usize>,
    elsewhere: Vec<Elsewhere>,
    /// The problem last shown, to tell a new one from the one already said.
    problem_shown: Option<String>,
    /// The project whose plasmids were last read, so another's are not taken for an agent's work.
    pub(crate) root: Option<PathBuf>,
    /// Where the island stood last frame: the sheets + Primer and + Feature open point at it.
    pub(crate) drawn: Option<island::Drawn>,
}

/// Commands the island can run straight away on the open plasmid: they need nothing but it and
/// its version.
const RUN_ON_PLASMID: &[(&str, &str)] = &[("reverse_complement", "Reverse-complement"), ("undo_last_edit", "Undo the last change to")];

/// Commands the island does by opening the window's own sheet, dialog or place for them, with what
/// the row says.
const BY_SHEET: &[(&str, &str, &str)] = &[
    // (command, menu command, title; "{}" is the open plasmid's name)
    ("rename_plasmid", menus::RENAME, "Rename {}"),
    ("move_plasmid", menus::MOVE, "Move {} to a folder"),
    ("duplicate_plasmid", menus::DUPLICATE, "Duplicate {}"),
    ("delete_plasmid", menus::DELETE, "Delete {}"),
    ("export_plasmid", menus::EXPORT, "Export {}"),
    ("plasmid_history", menus::TOGGLE_CHANGES, "Show the history of {}"),
    ("add_primer", menus::NEW_PRIMER, "Make a primer from the selection"),
    ("add_feature", menus::NEW_FEATURE, "Make a feature from the selection"),
    ("create_folder", menus::NEW_FOLDER, "Make a folder"),
    ("import_plasmid", menus::IMPORT, "Import files"),
    ("create_project", menus::NEW_PROJECT, "Make a new project"),
    ("connect_agents", menus::CONNECT_AGENT, "Connect an agent"),
    ("check_for_update", menus::CHECK_UPDATES, "Check for updates"),
    ("report_problem", menus::REPORT_PROBLEM, "Report a problem"),
];

/// The edits the island offers to take back: those a version is named for, which are the changes
/// to a plasmid's bases and features that `undo_last_edit` undoes. A hand edit's save
/// (`write_plasmid`) is the editor's own undo's, and a rename moves a file.
fn undoable(command: &str) -> bool {
    bios_engine::command(command).is_some_and(|spec| {
        spec.effect == bios_engine::Effect::Write
            && spec.params.iter().any(|p| p.name == "version")
            && !matches!(command, "write_plasmid" | "rename_plasmid")
    })
}

/// A journal entry's summary as the rest of a sentence: "Inserted 24 bp" becomes "inserted 24 bp".
fn as_rest(summary: &str) -> String {
    let mut chars = summary.trim_end_matches('.').chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

/// Where a change was made, from its command's parameters (1-based, as an agent gives them).
fn span_of(params: &Value) -> Option<(usize, usize)> {
    let at = |key: &str| params[key].as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
    match (at("start"), at("end"), at("position")) {
        (Some(start), Some(end), _) => Some((start, end)),
        (_, _, Some(position)) => Some((position, position)),
        _ => None,
    }
}

impl App {
    /// The work column less the side panel, when one is open beside the plasmid: what the island
    /// centres in.
    pub(crate) fn island_area(&self, work: Rect) -> Rect {
        if self.place == Place::Edit && self.opened.is_some() { crate::content_rect(work, self.ed.pane.side.is_some()) } else { work }
    }

    /// ⌘K, ⌘F and ⌘P: the island opens, its field takes the keys.
    pub(crate) fn island_focus(&mut self) {
        self.isle.island.focus();
    }

    /// Opens the island with `query` typed: the row menu's Find, with the selected bases.
    pub(crate) fn island_search(&mut self, query: &str) {
        self.isle.stepping = false;
        self.isle.island.search(query);
    }

    /// Says something on the island: what the message's buttons act on goes with it.
    pub(crate) fn island_say(&mut self, message: Message, act: Option<Act>) {
        self.isle.island.say(message);
        self.isle.act = act;
    }

    /// The island, drawn over the work column `work`, and what was done on it.
    pub(crate) fn island_layer(&mut self, ui: &mut egui::Ui, work: Rect) {
        self.island_hears();
        self.island_live(ui.ctx());
        let line = self.island_line();
        let sections = self.isle.sections.clone();
        let bases = as_bases(&self.isle.island.query).map(|b| b.len());
        let list = self.isle.island.list.zip(self.isle.list_count);
        // Bases being searched: where the place gone to is, for the small search.
        let searched = bases.is_some() && self.place == Place::Edit;
        let found = self.ed.find.as_ref().filter(|_| searched).map(|(bar, m, _)| (bar.index, m.clone()));
        let plasmid = self.opened.as_ref().map(|o| o.construct.clone());
        let searching = match (&found, &plasmid) {
            (Some((index, matches)), Some(c)) => {
                let here = matches.get(*index);
                Some(island::Searching {
                    index: *index,
                    count: matches.len(),
                    here,
                    within: here.and_then(|m| island::feature_around(c, m.start, m.end)),
                    plasmid: &c.name,
                })
            }
            _ => None,
        };
        let panel = Panel { sections: &sections, bases, list, searching };
        let area = self.island_area(work);
        let (current, history) = self.dock_shows();
        // Centred in what is beside an open side panel, where Undo stands too.
        let lane = bios_ui::dock::lane(ui, area, current, history);
        let (outcome, drawn) = island::show(ui, area, lane, &mut self.isle.island, &line, Some(&panel));
        self.isle.drawn = Some(drawn);
        if let Some(outcome) = outcome {
            self.island_did(outcome);
        }
    }

    /// What the window has to say: a notice becomes a message for a few seconds, a problem one
    /// that stays, tinted, until dismissed; Verify's run and Build's designs say how far they are.
    fn island_hears(&mut self) {
        if let Some(notice) = self.notice.take() {
            self.island_say(Message::Notice(notice), None);
        }
        if self.problem != self.isle.problem_shown {
            match &self.problem {
                Some(problem) => {
                    let problem = problem.clone();
                    self.island_say(Message::Problem(problem), None);
                }
                None if matches!(self.isle.island.message(), Some(Message::Problem(_))) => self.isle.island.done(),
                None => {}
            }
            self.isle.problem_shown = self.problem.clone();
        }
    }

    /// Keeps the search behind the panel up to date with what is typed: the open plasmid's places
    /// for bases (Close from the aligner, off the window's thread), and the sections.
    pub(crate) fn island_live(&mut self, ctx: &egui::Context) {
        let query = self.isle.island.query.trim().to_string();
        let mode = self.isle.island.mode;
        // The search is live while the panel is up, and while its places are stepped through.
        let live = self.isle.island.is_open() || self.isle.stepping;
        let bases = as_bases(&query).filter(|_| live);
        // The bases go to the aligner while Close is asked for; its answer re-makes the sections.
        let mut arrived = false;
        if let Some(opened) = &self.opened {
            let close = bases.as_ref().filter(|b| mode == Mode::Close && b.len() >= FIND_MIN_NT);
            arrived = self.ed.oligos.aligner.want(ctx, &opened.construct, self.revision, close.cloned());
        }
        let stamp = self.stamp;
        let list = self.isle.island.list;
        let side = self.ed.pane.side.is_some();
        let key = (query.clone(), mode, self.revision, stamp, self.place, self.ed.oligos.aligner.changed, live, list, side);
        if self.isle.made_for.as_ref() == Some(&key) && !arrived {
            return;
        }
        self.isle.made_for = Some(key);
        // A live search for the bases typed; for anything else, none, unless one is being stepped through.
        if self.place == Place::Edit && self.opened.is_some() {
            match &bases {
                Some(bases) => {
                    let gone_to = |find: &Option<(FindBar, Vec<FindMatch>, u64)>| {
                        find.as_ref().and_then(|(bar, m, _)| m.get(bar.index)).map(|m| (m.start, m.end))
                    };
                    let before = gone_to(&self.ed.find);
                    let index = self.ed.find.as_ref().filter(|(bar, ..)| bar.query == *bases && bar.mode == mode).map_or(0, |(bar, ..)| bar.index);
                    let matches = self.island_matches(bases, mode);
                    let mut bar = FindBar::new(bases.clone(), mode);
                    bar.index = index.min(matches.len().saturating_sub(1));
                    self.ed.find = Some((bar, matches, self.revision));
                    // As the bases are typed, the place they are found is gone to and selected,
                    // with no ⏎ needed: the island stays small so it can be seen (Max, 2026-12-11).
                    // Close's answer comes back a moment later and its ribbons make the row taller,
                    // so it is brought into view again then.
                    let now = gone_to(&self.ed.find);
                    if now.is_some() && (now != before || arrived) && self.isle.island.is_open() {
                        self.go_to_match();
                    }
                }
                None if !self.isle.stepping => {
                    self.ed.find = None;
                    self.ed.oligos.aligner.clear();
                }
                None => {}
            }
        }
        let places: Vec<FindMatch> = self.ed.find.as_ref().filter(|_| bases.is_some()).map(|(_, m, _)| m.clone()).unwrap_or_default();
        let doable = self.doable();
        let (others_title, others, elsewhere) = self.island_elsewhere(&query);
        self.isle.elsewhere = elsewhere;
        let none = bases.as_ref().filter(|b| b.len() >= 8 && self.session.is_some()).map(|_| "None of the other plasmids has it exactly.");
        let plasmid = self.opened.as_ref().map(|o| &o.construct).filter(|_| self.place == Place::Edit);
        let (features, primers, once) = match plasmid {
            Some(c) => {
                let view = self.ed.pane.cut_view;
                let once = bios_ui::enzymes_panel::once_rows(self.ed.pane.enzymes_panel.rows(self.revision, c), view.set);
                (bios_ui::contents_panel::listed_features(c, self.ed.pane.layers.splice_scan), bios_ui::contents_panel::listed_primers(c), once)
            }
            None => Default::default(),
        };
        // The entries stay while the Contents panel is open: the island is where the lists are
        // walked through, whichever side they were opened from.
        let contents = island::Contents { list, features: &features, primers: &primers, once: &once, entries: true };
        self.isle.list_count = list.map(|l| contents.count(l));
        self.isle.sections = island::sections(&island::Ask {
            query: &query,
            plasmid,
            places: &places,
            doable: &doable,
            others_title: &others_title,
            others: &others,
            none_elsewhere: none,
            contents: plasmid.map(|_| contents),
        });
    }

    /// The island is the small search for bases, which stands taller than one line.
    pub(crate) fn island_searching(&self) -> bool {
        let island = &self.isle.island;
        self.place == Place::Edit && island.is_open() && !island.expanded && as_bases(&island.query).is_some()
    }

    /// What the rows draw of the live search for bases: Close's fits as the aligner found them
    /// (each with its runs, so the bases that differ show), or else the exact places. Nothing when
    /// no search for bases is live.
    pub(crate) fn searched_ribbons(&self, revision: u64) -> (Vec<bios_ui::rows::Found>, Vec<bios_core::find_align::AlignHit>) {
        let live = self.isle.island.is_open() || self.isle.stepping;
        let Some((bar, matches, _)) = self.ed.find.as_ref().filter(|_| live && self.place == Place::Edit) else {
            return (Vec::new(), Vec::new());
        };
        let Some(bases) = as_bases(&bar.query) else {
            return (Vec::new(), Vec::new());
        };
        let hits = if bar.mode == Mode::Close { self.ed.oligos.aligner.hits_for(revision, &bases).map(<[_]>::to_vec) } else { None };
        match hits {
            Some(hits) if !hits.is_empty() => (Vec::new(), hits),
            _ => {
                let exact = matches.iter().filter(|m| m.differences == 0);
                (exact.map(|m| bios_ui::rows::Found { start: m.start, end: m.end, forward: m.forward }).collect(), Vec::new())
            }
        }
    }

    /// The places `bases` are in the open plasmid as `mode` finds them: Close from the aligner's
    /// fits, or exactly when the aligner cannot take them. While the aligner is still at it, the
    /// places already found for the same bases stay, so the list does not flash empty.
    fn island_matches(&self, bases: &str, mode: Mode) -> Vec<FindMatch> {
        let Some(opened) = &self.opened else {
            return Vec::new();
        };
        let c = &opened.construct;
        if mode != Mode::Close || !crate::oligos::alignable(c, bases) {
            return find_matches(c, bases);
        }
        match self.ed.oligos.aligner.hits_for(self.revision, bases) {
            Some(hits) => find_bar::close_matches(c, bases, hits),
            None => self.ed.find.as_ref().filter(|(bar, ..)| bar.query == bases && bar.mode == mode).map(|(_, m, _)| m.clone()).unwrap_or_default(),
        }
    }

    /// The commands the island can do from here, each with what its row says.
    fn doable(&self) -> Vec<Doable> {
        let name = self.opened.as_ref().map(|o| o.construct.name.clone());
        let selection = self.ed.cursor.selection.is_some();
        let mut out = Vec::new();
        for spec in bios_engine::registry() {
            let title = if let Some((_, verb)) = RUN_ON_PLASMID.iter().find(|(c, _)| *c == spec.name) {
                name.as_ref().map(|n| (format!("{verb} {n}"), (*verb).to_string()))
            } else if let Some((_, _, says)) = BY_SHEET.iter().find(|(c, ..)| *c == spec.name) {
                let wants_plasmid = says.contains("{}") || matches!(spec.name, "add_primer" | "add_feature");
                let wants_selection = matches!(spec.name, "add_primer" | "add_feature");
                let wants_project = !matches!(spec.name, "create_project" | "connect_agents" | "check_for_update" | "report_problem");
                let fits = (!wants_plasmid || name.is_some()) && (!wants_selection || selection) && (!wants_project || self.session.is_some());
                fits.then(|| (says.replace("{}", name.as_deref().unwrap_or_default()), says.replace("{}", "")))
            } else {
                None
            };
            if let Some((title, keywords)) = title {
                out.push(Doable { command: spec.name, title, description: spec.description, keywords });
            }
        }
        out
    }

    /// Somewhere else, for the panel: with a project, its other plasmids (all of them for an empty
    /// query, as ⌘P listed them; else what the project-wide search finds outside the open one); on
    /// the projects page, the projects. The heading, the rows, and where each leads.
    fn island_elsewhere(&self, query: &str) -> (String, Vec<Other>, Vec<Elsewhere>) {
        let Some(session) = &self.session else {
            // On the projects page the search looks inside every project as well as at their
            // names: a plasmid is what a person is usually after, and they rarely remember which
            // project they put it in (Max, 2026-12-15). The names were read when the cards were,
            // so this costs no second look at the disk.
            let q = query.to_lowercase();
            let mut hits: Vec<(Other, Elsewhere)> = Vec::new();
            for root in self.recents.folders() {
                let Some(name) = root.file_name().map(|n| n.to_string_lossy().to_string()) else {
                    continue;
                };
                if name.to_lowercase().contains(&q) {
                    let detail = root.parent().map(|p| p.display().to_string()).unwrap_or_default();
                    hits.push((Other { name: name.clone(), detail }, Elsewhere::Project(root.clone())));
                }
            }
            // The projects themselves lead, then what is in them, so typing a project's name still
            // lands on the project.
            let projects = hits.len();
            if !q.is_empty() {
                for root in self.recents.folders() {
                    let Some(held) = self.page.held.get(&root) else {
                        continue;
                    };
                    let project = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    for (plasmid, id) in held.iter().filter(|(n, _)| n.to_lowercase().contains(&q)) {
                        if hits.len() - projects >= MOST_ELSEWHERE {
                            break;
                        }
                        hits.push((Other { name: plasmid.clone(), detail: project.clone() }, Elsewhere::InProject(root.clone(), id.clone())));
                    }
                }
            }
            let title = if hits.len() > projects { "Projects and plasmids" } else { "Projects" };
            let (others, elsewhere) = hits.into_iter().unzip();
            return (title.to_string(), others, elsewhere);
        };
        let project = session.project().name().to_string();
        let open = self.opened.as_ref().map(|o| o.id.clone()).filter(|_| self.place == Place::Edit);
        if query.is_empty() {
            let (others, elsewhere): (Vec<Other>, Vec<Elsewhere>) = self
                .listing
                .iter()
                .filter(|l| Some(&l.id) != open.as_ref())
                .map(|l| {
                    let folder = l.path.parent().map(crate::label).filter(|f| !f.is_empty()).unwrap_or_else(|| project.clone());
                    (Other { name: l.name.clone(), detail: folder }, Elsewhere::Plasmid(l.id.clone(), None))
                })
                .unzip();
            return (format!("Plasmids in {project}"), others, elsewhere);
        }
        let found = self.found_for(query).unwrap_or_default();
        let (others, elsewhere): (Vec<Other>, Vec<Elsewhere>) = found
            .into_iter()
            .filter(|f| Some(&f.id) != open.as_ref())
            .map(|f| {
                let detail = f.detail.replace("plasmid · ", "");
                (Other { name: f.title, detail }, Elsewhere::Plasmid(f.id, f.span))
            })
            .unzip();
        let title = if open.is_some() { format!("Other plasmids in {project}") } else { format!("In {project}") };
        (title, others, elsewhere)
    }

    /// The panel's sections as last made.
    #[cfg(test)]
    pub(crate) fn island_sections(&self) -> &[Section] {
        &self.isle.sections
    }

    /// The line the island shows with the panel down.
    pub(crate) fn island_line(&mut self) -> Line {
        let stepping = self.isle.stepping.then(|| self.stepping_line()).flatten();
        if self.isle.stepping && stepping.is_none() {
            self.isle.stepping = false;
        }
        let walking = if stepping.is_none() { self.walk_line() } else { None };
        if walking.is_none() {
            self.isle.walk = None;
        }
        let stepping = stepping.or(walking);
        let selection = match (&self.opened, self.ed.cursor.selection) {
            (Some(opened), Some((start, end))) if self.place == Place::Edit => {
                Some(((start, end), Line::selection(&Selected::of(&opened.construct, start, end))))
            }
            _ => None,
        };
        let rest = Line::rest(&self.island_placeholder());
        self.isle.island.line(stepping, selection, rest)
    }

    /// What the island says at rest, here.
    fn island_placeholder(&self) -> String {
        match (&self.session, self.place, &self.opened) {
            (None, ..) => "Search every project".to_string(),
            (Some(_), _, Some(opened)) => format!("Search {}, or type what to do", opened.construct.name),
            (Some(session), ..) => format!("Search {}, or type what to do", session.project().name()),
        }
    }

    /// "Match 3 of 4 · …" for the place the live search is on, or an enzyme's site.
    fn stepping_line(&self) -> Option<Line> {
        let (bar, matches, _) = self.ed.find.as_ref()?;
        let m = matches.get(bar.index)?;
        let c = &self.opened.as_ref()?.construct;
        if is_enzyme(&bar.query) {
            let at: Vec<usize> = matches.iter().map(|m| m.start + 1).collect();
            return Some(Line::sites(&m.label, bar.index, &at));
        }
        Some(Line::matching(bar.index, m, matches.len(), island::feature_around(c, m.start, m.end).as_deref()))
    }

    /// Does what was done on the island.
    pub(crate) fn island_did(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Typed => self.isle.stepping = false,
            Outcome::Mode(_) => {}
            Outcome::Back => self.isle.island.back(),
            Outcome::Expand(open) => self.isle.island.expanded = open,
            Outcome::Side(list) => {
                // The enzymes go to the panel's enzyme view, the others to Contents itself.
                self.ed.pane.side = Some(if list == island::List::Enzymes { Side::Enzymes } else { Side::Contents });
                self.isle.island.close();
            }
            Outcome::Closed => {
                if !self.isle.stepping {
                    self.ed.find = None;
                    self.ed.oligos.aligner.clear();
                }
            }
            Outcome::Pick(index) => self.island_pick(index),
            Outcome::Step(by) if self.isle.walk.is_some() => self.walk_step(by),
            Outcome::Step(by) => self.island_step(by),
            Outcome::EndSearch if self.isle.walk.is_some() => self.isle.walk = None,
            Outcome::EndSearch => self.island_end_search(),
            Outcome::Press(press) => self.island_press(press),
        }
    }

    /// The search ends: nothing is marked, and the island goes back to what else is going on.
    fn island_end_search(&mut self) {
        self.isle.stepping = false;
        self.ed.find = None;
        self.ed.oligos.aligner.clear();
    }

    /// The rows of one of the open plasmid's lists, as they are walked through: each one's name and
    /// its bases, 0-based inclusive, in the order the lists show them.
    fn walk_rows(&mut self, list: island::List) -> Vec<(String, usize, usize)> {
        let Some(c) = self.opened.as_ref().map(|o| o.construct.clone()) else {
            return Vec::new();
        };
        let feature =
            |i: &usize| c.features.get(*i).map(|f| (if f.name.is_empty() { "(unnamed)".to_string() } else { f.name.clone() }, f.start, f.end));
        match list {
            island::List::Primers => bios_ui::contents_panel::listed_primers(&c).iter().filter_map(feature).collect(),
            island::List::Features => {
                bios_ui::contents_panel::listed_features(&c, self.ed.pane.layers.splice_scan).iter().filter_map(feature).collect()
            }
            island::List::Enzymes => {
                let set = self.ed.pane.cut_view.set;
                let once = bios_ui::enzymes_panel::once_rows(self.ed.pane.enzymes_panel.rows(self.revision, &c), set);
                once.into_iter().map(|e| (e.name.to_string(), e.start, e.end)).collect()
            }
        }
    }

    /// The walk's line, while what it went to is still what is selected.
    fn walk_line(&mut self) -> Option<Line> {
        let (list, index) = self.isle.walk?;
        let rows = self.walk_rows(list);
        let (name, start, end) = rows.get(index)?.clone();
        (self.ed.cursor.selection == Some((start, end))).then(|| Line::walking(list, &name, index, rows.len(), start, end))
    }

    /// Starts walking through `list` at the row over `start`..=`end` (named `name`, when given, for
    /// two rows over the same bases). False when no row of it is there.
    pub(crate) fn start_walk(&mut self, list: island::List, start: usize, end: usize, name: Option<&str>) -> bool {
        let rows = self.walk_rows(list);
        let at = rows.iter().position(|(n, s, e)| (*s, *e) == (start, end) && name.is_none_or(|name| n == name));
        if let Some(at) = at {
            self.isle.stepping = false;
            self.isle.walk = Some((list, at));
        }
        at.is_some()
    }

    /// The next or the one before in the list being walked through, round from the end.
    fn walk_step(&mut self, by: i32) {
        let Some((list, index)) = self.isle.walk else { return };
        let rows = self.walk_rows(list);
        if rows.is_empty() {
            return;
        }
        let n = rows.len() as i64;
        let next = usize::try_from((index as i64 + i64::from(by)).rem_euclid(n)).unwrap_or(0);
        if let Some((_, start, end)) = rows.get(next).cloned() {
            self.select_span(start, end);
            self.isle.walk = Some((list, next));
        }
    }

    /// One of the panel's rows was chosen.
    pub(crate) fn island_pick(&mut self, index: usize) {
        let Some(item) = island::choosable(&self.isle.sections).get(index).map(|i| (*i).clone()) else {
            return;
        };
        if let Item::List { list, .. } = item {
            self.isle.island.browse(list);
            return;
        }
        // A place chosen from the full list is gone to, and the island folds back into the small
        // search, still searching.
        if let Item::Place { index, .. } = item {
            if let Some((bar, ..)) = self.ed.find.as_mut() {
                bar.index = index;
            }
            self.isle.island.expanded = false;
            // The field keeps the keys: a ⌫ meant for the bases typed must never reach the place
            // just selected in the plasmid.
            self.isle.island.focus();
            self.go_to_match();
            return;
        }
        let from = self.isle.island.list;
        self.isle.island.close();
        // Chosen from one of the lists: it is selected, and the list is walked through from there.
        if let Some(list) = from {
            let (start, end, name) = match &item {
                Item::Feature { index, .. } | Item::Primer { index, .. } => {
                    let Some(f) = self.opened.as_ref().and_then(|o| o.construct.features.get(*index)) else { return };
                    (f.start, f.end, f.name.clone())
                }
                Item::Enzyme { name, .. } => {
                    let Some((_, s, e)) = self.walk_rows(list).into_iter().find(|(n, ..)| n == name) else { return };
                    (s, e, (*name).to_string())
                }
                _ => return,
            };
            self.select_span(start, end);
            self.start_walk(list, start, end, Some(&name));
            return;
        }
        match item {
            Item::List { .. } => {}
            Item::Feature { index, .. } | Item::Primer { index, .. } => {
                let span = self.opened.as_ref().and_then(|o| o.construct.features.get(index)).map(|f| (f.start, f.end));
                if let (Some((start, end)), Some(opened)) = (span, self.opened.as_mut()) {
                    opened.editing.select(start, end);
                    self.ed.anchor = None;
                    self.show_editing(None, true);
                }
            }
            Item::Enzyme { name, .. } => {
                let Some(c) = self.opened.as_ref().map(|o| o.construct.clone()) else { return };
                let matches = find_matches(&c, name);
                if matches.is_empty() {
                    self.island_say(Message::Notice(format!("{name} doesn't cut {}", c.name)), None);
                    return;
                }
                self.ed.find = Some((FindBar::new(name, Mode::Exact), matches, self.revision));
                self.isle.stepping = true;
                self.go_to_match();
            }
            Item::Place { index, .. } => {
                if let Some((bar, ..)) = self.ed.find.as_mut() {
                    bar.index = index;
                }
                self.isle.stepping = true;
                self.go_to_match();
            }
            Item::Do { command, .. } => self.island_do(command),
            Item::Other { index, .. } => match self.isle.elsewhere.get(index).cloned() {
                Some(Elsewhere::Plasmid(id, span)) => {
                    self.island_end_search();
                    self.go_to_place(Place::Edit);
                    self.go_to(&id, span);
                }
                Some(Elsewhere::Project(root)) => self.open_project(&root),
                Some(Elsewhere::InProject(root, id)) => {
                    self.open_project(&root);
                    if let Some(id) = bios_project::ConstructId::parse(&id) {
                        self.go_to(&id, None);
                    }
                }
                None => {}
            },
            Item::Says(_) => {}
        }
    }

    /// A command chosen in the panel: run on the open plasmid, or its sheet opened.
    fn island_do(&mut self, command: &'static str) {
        if RUN_ON_PLASMID.iter().any(|(c, _)| *c == command) {
            if !self.save() {
                return;
            }
            let Some((id, token)) = self.opened.as_ref().map(|o| (o.id.clone(), o.token.clone())) else { return };
            let mut params = json!({ "plasmid": id.as_str() });
            if bios_engine::command(command).is_some_and(|spec| spec.params.iter().any(|p| p.name == "version")) {
                params["version"] = json!(token);
            }
            self.run(command, params);
            return;
        }
        if let Some((_, menu, _)) = BY_SHEET.iter().find(|(c, ..)| *c == command) {
            self.command(menu);
        }
    }

    /// Goes to the next (1) or the previous (-1) place of the live search. An enzyme pressed in
    /// Contents follows, so its row says the same site.
    fn island_step(&mut self, by: i32) {
        if let Some((bar, matches, _)) = &mut self.ed.find
            && !matches.is_empty()
        {
            let n = matches.len() as i64;
            bar.index = usize::try_from((bar.index as i64 + i64::from(by)).rem_euclid(n)).unwrap_or(0);
            let panel = &mut self.ed.pane.enzymes_panel;
            if let Some((name, at)) = panel.picked.as_mut()
                && name.eq_ignore_ascii_case(&bar.query)
            {
                *at = bar.index;
            }
        }
        self.go_to_match();
    }

    /// An enzyme pressed in Contents' enzymes, at its `at`th site: the island steps through its
    /// sites ("PvuII cuts twice · site 1 of 2, at 306") when it cuts more than once.
    pub(crate) fn island_steps_enzyme(&mut self, name: &'static str, at: usize) {
        let Some(c) = self.opened.as_ref().map(|o| &o.construct) else { return };
        let matches = find_matches(c, name);
        if matches.len() < 2 {
            return;
        }
        let mut bar = FindBar::new(name, Mode::Exact);
        bar.index = at.min(matches.len() - 1);
        self.ed.find = Some((bar, matches, self.revision));
        self.isle.island.close();
        self.isle.island.query.clear();
        self.isle.stepping = true;
    }

    /// Selects the live search's current place and brings it into view.
    pub(crate) fn go_to_match(&mut self) {
        let Some(m) = self.ed.find.as_ref().and_then(|(bar, matches, _)| matches.get(bar.index)).cloned() else {
            return;
        };
        if let Some(opened) = self.opened.as_mut() {
            opened.editing.select(m.start, m.end);
        }
        self.ed.anchor = None;
        self.show_editing(None, true);
        // Brought into view even when it was selected already: the search's ribbons may have made
        // its row taller since, and part of it gone under the island.
        self.ed.cursor.reveal = Some(m.start);
    }

    /// One of the line's buttons.
    pub(crate) fn island_press(&mut self, press: Press) {
        match press {
            Press::Previous if self.isle.walk.is_some() => self.walk_step(-1),
            Press::Next if self.isle.walk.is_some() => self.walk_step(1),
            Press::Previous => self.island_step(-1),
            Press::Next => self.island_step(1),
            Press::Primer | Press::Feature => {
                let what = if press == Press::Primer { bios_ui::ask::What::Primer } else { bios_ui::ask::What::Feature };
                if self.ed.ask.as_ref().is_some_and(|a| a.what == what) {
                    self.ed.ask = None;
                } else {
                    self.command(if what == bios_ui::ask::What::Primer { menus::NEW_PRIMER } else { menus::NEW_FEATURE });
                }
            }
            Press::Dismiss => {
                if matches!(self.isle.island.message(), Some(Message::Problem(_))) {
                    self.problem = None;
                    self.isle.problem_shown = None;
                }
                self.isle.island.done();
                self.isle.act = None;
            }
            Press::Undo => self.island_undo(),
            Press::Show => {
                if let Some(Act::Agent { plasmid, span, .. }) = self.isle.act.clone() {
                    self.go_to_place(Place::Edit);
                    self.go_to(&plasmid, span);
                }
            }
            // Stop and Open belong to long jobs and their results (Build, Verify), parked in extras/.
            Press::Stop | Press::Open => {}
        }
    }

    /// Undo on the island: the change it is about is taken back through the engine, if it is
    /// still the last one made to that plasmid.
    fn island_undo(&mut self) {
        let act = self.isle.act.take();
        self.isle.island.done();
        match act {
            Some(Act::Undo { plasmid, version } | Act::Agent { plasmid, version, .. }) => {
                let now = self.listing.iter().find(|l| l.id == plasmid).map(|l| l.version);
                if now != Some(version) {
                    self.problem = Some("That plasmid has changed since; open its Changes to go back to an earlier version.".to_string());
                    return;
                }
                self.run("undo_last_edit", json!({ "plasmid": plasmid.as_str() }));
            }
            Some(Act::Restore(id)) => self.bring_back(&id),
            _ => {}
        }
    }

    /// After a command run at the window wrote: a change that can be taken back says what it did
    /// with Undo for a few seconds; a deleted plasmid says so, and Undo brings it back.
    pub(crate) fn island_after(&mut self, command: &str, params: &Value, was_named: Option<String>) {
        let Some(id) = params["plasmid"].as_str().and_then(ConstructId::parse) else {
            return;
        };
        if command == "delete_plasmid" {
            let name = was_named.unwrap_or_else(|| "The plasmid".to_string());
            self.island_say(Message::Undo(format!("{name} is in Recently deleted")), Some(Act::Restore(id)));
            return;
        }
        if !undoable(command) {
            return;
        }
        let last = self.session.as_ref().and_then(|s| s.project().history(&id).ok()).and_then(|h| h.last().cloned());
        if let Some(entry) = last {
            self.island_say(Message::Undo(entry.summary.trim_end_matches('.').to_string()), Some(Act::Undo { plasmid: id, version: entry.version }));
        }
    }

    /// What an agent changed since the project was last read: the plasmids whose version moved on
    /// (or that are new), and the newest of their new entries an agent made. Said with Show and Undo.
    pub(crate) fn island_agent_changes(&mut self, before: &std::collections::HashMap<ConstructId, u64>) {
        if before.is_empty() {
            return;
        }
        let Some(session) = &self.session else { return };
        let mut newest: Option<(ConstructId, Entry, bool)> = None;
        for listed in &self.listing {
            let was = before.get(&listed.id).copied();
            if was.is_some_and(|v| v >= listed.version) {
                continue;
            }
            let Ok(history) = session.project().history(&listed.id) else { continue };
            let made = was.is_none();
            for entry in history.into_iter().filter(|e| e.actor == Actor::Agent && was.is_none_or(|v| e.version > v)) {
                if newest.as_ref().is_none_or(|(_, n, _)| entry.at >= n.at) {
                    newest = Some((listed.id.clone(), entry, made));
                }
            }
        }
        let Some((plasmid, entry, made)) = newest else { return };
        let name = self.listing.iter().find(|l| l.id == plasmid).map(|l| l.name.clone()).unwrap_or_default();
        let said = if made { format!("made {name}") } else { as_rest(&entry.summary) };
        let act = Act::Agent { plasmid, version: entry.version, span: span_of(&entry.params) };
        self.island_say(Message::Agent(said), Some(act));
    }
}

#[cfg(test)]
mod tests {
    use super::{as_rest, span_of, undoable};

    #[test]
    fn a_summary_reads_on_from_your_agent() {
        assert_eq!(as_rest("Inserted 24 bp at 401."), "inserted 24 bp at 401");
        assert_eq!(as_rest(""), "");
    }

    #[test]
    fn where_a_change_was_is_read_from_its_parameters() {
        assert_eq!(span_of(&serde_json::json!({ "start": 10, "end": 20 })), Some((9, 19)));
        assert_eq!(span_of(&serde_json::json!({ "position": 401 })), Some((400, 400)));
        assert_eq!(span_of(&serde_json::json!({ "name": "x" })), None);
    }

    #[test]
    fn the_edits_offered_back_are_those_undo_last_edit_takes_back() {
        assert!(undoable("update_feature"));
        assert!(undoable("insert_sequence"));
        assert!(undoable("remove_feature"));
        assert!(!undoable("write_plasmid"), "a hand edit has the editor's own undo");
        assert!(!undoable("rename_plasmid"));
        assert!(!undoable("read_plasmid"));
        assert!(!undoable("delete_plasmid"));
    }
}
