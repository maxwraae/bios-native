//! The Build place in the window: the map that answers "where do we cut", the console that asks
//! "what goes in", and the folder's page once something has been built.
//!
//! Ported from the web app's `build/useBuild.tsx` (the state and everything derived from it),
//! `build/BuildConsole.tsx` and `build/FolderBuild.tsx`. The drawing is in `bios-ui`
//! (`build_console`, `build_folder`); this is what is being built and what happens when something
//! is pressed — and every one of those presses is an engine command, the same ones an agent calls.
//!
//! THE DESIGN IS COMPUTED WHEN YOU ASK, NOT ON EVERY KEYSTROKE, and not on the drawing thread. A
//! hundred inserts is a hundred designs, each a melting-temperature walk, a uniqueness scan over
//! the whole assembled plasmid and a split search; done between frames that is the window gone for
//! the duration. So `Compute` hands the work to a thread of its own, which opens its own session
//! on the same project and runs one `design_builds` per insert, and the rows fill in as each
//! lands.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use bios_core::Construct;
use bios_core::build::{EnzymeOption, common_enzyme_options, is_opening, is_sheet_file, parse_insert_text};
use bios_core::enzymes::find_cut_sites;
use bios_engine::Session;
use bios_layout::overview::bands::{BandSeam, BandSegment, OuterBand};
use bios_project::{Actor, ConstructId, Listed, Project, Who};
use bios_ui::build_console::{self as console, Action, Arc, CutMode, EnzymePick, Inputs, Phase, Row};
use bios_ui::build_folder::{self as folder_page, DesignRow, PieceRow};
use bios_ui::job_panel;
use bios_ui::rail_menu::{Item, Menu, Shown};
use bios_ui::{map, theme, view_tab};
use egui::{Rect, Ui, pos2, vec2};
use serde_json::{Value, json};

/// What the window must do after the place has drawn: everything that is not Build's own business.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// The project changed: read it again.
    Refresh,
    /// Open this plasmid, by the path a listing shows.
    Open(String),
    /// Put this on the clipboard.
    Copy(String),
    /// Say this where problems are said.
    Say(String),
    /// Ask for sequence files or sheets from this machine; they come back through [`Build::take_files`].
    AskForFiles,
    /// Go to this verification in the Verify place: the loop from Build closes here.
    GoVerify(String),
    /// Hold these oligos against the plasmid just opened, by name and bases, as binders.
    ///
    /// This is how a build's primers are shown on a parent. A plan reports its pieces as bases
    /// and never as positions — the whole verification rests on that — so where a primer sits is
    /// a question asked of the parent's own sequence, which is what a binder is. Nothing is
    /// written: a binder is window state, like the selection.
    Hold(Vec<(String, String)>),
    /// Open this plasmid AT the stretch the build takes out, with it selected.
    ///
    /// Opening a 6 kb parent at base 1 to show an opening twelve hundred bases away is the thing
    /// Max pressed and did not see (2026-12-01). Selecting it is the honest answer to "what am I
    /// replacing": it is highlighted, it can be copied, and find works from there.
    OpenAt(bios_project::ConstructId, usize, usize),
    /// Stand the editor on the plasmid a child would come out as.
    ///
    /// By name: the window looks for one already written down before falling back to the plan's
    /// own answer, so pressing the last act of a job that has been run opens the real thing.
    ShowMade(String),
    /// Draw these bases in the editor's own rows: something bought, which is on nobody's shelf.
    ///
    /// By name, because the window holds both the project and the listing and so is the one that
    /// can find them. A SECOND WAY OF DRAWING DNA IS A SECOND WAY OF BEING WRONG ABOUT IT, so a
    /// fragment goes through the same map, the same rows and the same annotation drawing as
    /// every other sequence in Bios.
    ShowBases(String),
    /// Start a new build: ask which plasmid it opens.
    NewBuild,
    /// Ask which plasmid to put into the build whose page is open. The window owns the palette,
    /// and the palette is the project's plasmids — which the Build place's own column is not.
    AskWhatGoesIn,
    /// Open this folder of the project in the computer's file manager.
    ShowFolder(String),
}

/// One way a parent could be cut open: the pair, the arc, and what it would cost.
#[derive(Clone, Debug, Default)]
pub struct Way {
    said: String,
    from: i64,
    to: i64,
    costs: String,
}

/// One thing to put in the opening. ONE PLASMID EACH: five inserts is five designs.
#[derive(Clone, Debug, Default)]
struct Insert {
    name: String,
    bases: String,
}

/// What a design came back saying, for the row that asked for it.
#[derive(Clone, Debug, Default)]
struct Designed {
    pieces: Vec<usize>,
    chip: String,
    warn: bool,
    order_line: String,
    /// Every piece as FASTA, for "Copy pieces".
    fasta: String,
    ok: bool,
    /// WHAT THE DESIGN LOOKS LIKE, for the band on the map: the arms the end pieces carry, each
    /// piece's span in the laid-out frame, and the junctions. Where the backbone opens is NOT
    /// kept here — the band follows the pickers live, so it reads that from the cut on screen.
    arms: (i64, i64),
    /// Name, start and end of each piece, in `left arm + insert + right arm` coordinates.
    spans: Vec<(String, i64, i64)>,
    /// Each junction's place along the insert and the temperature it melts at.
    seams: Vec<(i64, f64, String)>,
    /// How many bases go in: what the band's body is a picture of.
    insert_bp: i64,
}

/// A compute in flight.
struct Computing {
    results: Receiver<(usize, Designed)>,
    done: usize,
    total: usize,
}

/// A menu standing open, and what picking an entry means.
enum Picker {
    Enzyme {
        second: bool,
        menu: Menu<String>,
    },
    /// Inserts from the project: a construct, or every construct in a folder.
    Inserts {
        menu: Menu<String>,
    },
}

pub struct Build {
    pub inputs: Inputs,
    inserts: Vec<Insert>,
    designs: Vec<Option<Designed>>,
    phase: Phase,
    preview: usize,
    all_cutters: bool,
    /// The folder's page instead of the console, once a build has landed in one.
    open_folder: Option<String>,
    /// THE CONSOLE IS NOT WHERE THE BUILD PLACE LANDS. It used to be: with no job and no folder
    /// open, Build drew the console against whatever plasmid happened to be in front, so simply
    /// walking into the place put you in a half-filled design screen you had not asked for — and
    /// in a place whose column lists builds rather than plasmids, often with no plasmid in front
    /// at all, it could only say "open a plasmid", which is not a thing you can do from there.
    /// It is now a screen you have to arrive at, from a build folder's own "Build more".
    console: bool,
    /// What `read_build_folder` last said about it.
    page: Option<Value>,
    /// The plasmid each of its designs made, in the page's own order, for the map under each row.
    /// Read once with the page: they are ordinary constructs in the folder, not something rebuilt.
    page_products: Vec<Option<Construct>>,
    /// The design being asked about before its row is forgotten.
    confirming: Option<String>,
    note: Option<String>,
    busy: bool,
    computing: Option<Computing>,
    /// What the designs on screen were computed from; anything else means they are stale.
    computed_for: Option<String>,
    picker: Option<Picker>,
    options: Vec<EnzymeOption>,
    /// The plasmid the design makes, for the scrub's "after": which row it belongs to, and it.
    ///
    /// Fetched for ONE row, when it is asked for. A product is as big as a plasmid and a hundred
    /// inserts is a hundred of them; a window that shows one wants exactly one.
    product: Option<(usize, Construct)>,
    /// The backbone those options were worked out for.
    options_for: String,
    /// Where an order sheet is written: beside the project, so it can be found again.
    order_to: PathBuf,
    /// Compute as soon as there is a backbone to compute against (`--build-compute`, for a picture).
    compute_when_ready: bool,
    /// Where the divider between this panel and the plasmid beside it stands, as a share of the
    /// work column from the left. The panel is the left side and the narrower one: wide enough for
    /// its own rows, and the plasmid keeps the rest.
    pub divider: f32,
    /// The job folder whose page is open, instead of the console.
    job: Option<String>,
    /// What `read_job` last said about it. Read once when the job is opened, not every frame: it
    /// reads every parent the table names.
    job_page: Option<Value>,
    /// What `plan_job` last said: every child worked out, and one order across the job. None
    /// until Run has been pressed; nothing of it is saved.
    plan: Option<Value>,
    /// The page the plan was worked out from. The table or a parent changing makes the plan stale,
    /// and a list that no longer matches its inputs has to say so rather than be read as current.
    planned_for: Option<String>,
    /// A Run in flight, on a thread of its own.
    planning: Option<Receiver<Result<Value, String>>>,
    /// The child being looked at, by name.
    chosen: Option<String>,
    /// ONE CHILD, WORKED OUT BECAUSE IT WAS PRESSED, before Run has worked out any of them.
    ///
    /// A build's column lists what it makes from the table's own first column, so the names are
    /// there before anything has been computed — and a press on one used to do nothing at all,
    /// which left the question a person has at that moment ("is this what I meant?") answerable
    /// only by running the whole job and spending the wait. Planning ONE row is what pressing a
    /// PARENT has always cost, and this holds the answer to it: a `plan_job` about a single child.
    ///
    /// It is deliberately NOT the job's plan. Nothing is tallied from it, nothing can be frozen
    /// from it, and the page still says the job has not been run — because one row worked out is
    /// not five hundred worked out, and a state word that said otherwise would be a lie about
    /// what has been checked.
    peek: Option<Value>,
    /// A freeze in flight, and where the last one landed.
    freezing: Option<Receiver<Result<Value, String>>>,
    frozen: Option<String>,
    /// A hand-off to Verify in flight: it copies a map per child, which is a written file each.
    verifying: Option<Receiver<Result<Value, String>>>,
    /// The order whose bench sheet is open, and what `read_order` said about it. Kept so the two
    /// sheets are read once when it is opened and not on every frame.
    bench_on: Option<String>,
    bench: Option<(String, Value)>,
    /// What this build takes out of a parent, for the map of the plasmid beside the panel: whose
    /// it is, and the stretch that leaves, half-open as the map's wash wants it. None where
    /// nothing is removed — a backbone amplified outward from a point loses nothing.
    opening_on: Option<(ConstructId, Option<(i64, i64)>)>,
    /// What goes INTO that parent, standing over the opening: whose map it belongs on, and one
    /// band for the child the pressed row stands for. Empty for a row that plans nothing.
    band_on: Option<(ConstructId, Vec<OuterBand>)>,
    /// The same build's junctions, where they land on the parent's own bases, for the rows to
    /// draw once the map has handed over to them.
    joins_on: Option<(ConstructId, Vec<bios_ui::rows::Join>)>,
    /// WHAT BUILD'S OWN SURFACE IS SHOWING, on the side of the window a plasmid editor used to
    /// have. One stage at a time: the questions asked here are about pieces, and a view that
    /// knows only whole molecules cannot answer them.
    pub stage: Stage,
    /// WHERE THE MOTION HAS GOT TO, and the clock it was last stepped against. The assembly
    /// opens with the parent whole and the stretch that leaves still in place, then closes over
    /// it — which is the method, shown rather than written out.
    motion: Option<(f32, f64)>,
    /// Where the stage is looking, once somebody has panned or zoomed it. `None` is the view the
    /// stage chooses for itself, which is what every stage opens on.
    pub look: Option<bios_layout::overview::stage::Window>,
    /// EVERY OTHER WAY THE OPEN PARENT COULD BE CUT, in the order `find_openings` ranks them,
    /// with which one is being looked at. Max asked to "shift through" the cuts and see what
    /// each one loses; this is that list. Worked out once when a parent opens, because it is a
    /// question about one plasmid and not about the job.
    ways: Vec<Way>,
    way_at: usize,
    /// Whose ways those are, so another parent's are not shown against this one.
    ways_of: Option<String>,
    /// THE ASSEMBLY, WORKED OUT ONCE PER PRESS. Planning one child is a melting-temperature
    /// walk, a uniqueness scan over the whole child and a rebuild to check it against — tens of
    /// milliseconds, which is nothing on a press and ruinous sixty times a second. The stage
    /// draws every frame, so without this it asked the engine every frame, and the animation
    /// that opens it made that worst exactly when it was already busiest.
    ///
    /// Keyed by the child it is of, and thrown away when the project changes under it.
    made: Option<(String, Assembly)>,
    /// Narrow whatever the stage chose to this many bases, about its own middle. For a picture
    /// of the stage zoomed in, which is otherwise only reachable by hand.
    pub zoom_to: Option<f64>,
    /// A plasmid was asked for by name, so the editor stands on that side until it is shut. The
    /// stage is the place; an editor is somewhere you went from it.
    pub editor_on: bool,
    /// THE CHOSEN CHILD'S RECIPE, worked out once per child. The panel draws every frame, so
    /// deriving this in the draw would be worse than the stage ever was. Keyed by the child it
    /// is of, and dropped when the project changes under it, exactly as `made` is.
    recipe: Option<(String, Vec<Step>)>,
    /// WHICH ACT IS BEING LOOKED AT, by its place in that recipe. Not read off `stage`: after a
    /// step is pressed the right-hand side is usually the real editor and there is no stage being
    /// drawn at all, so a selection derived from the stage would have nowhere to live.
    pub(crate) step: Option<usize>,
}

/// One child drawn as what it is made of.
#[derive(Debug, PartialEq)]
pub struct Assembly {
    pub pieces: Vec<Shape>,
    pub seams: Vec<Seam>,
    pub says: String,
    /// The stretch of the ruler worth looking at first: everything going in, and its arms.
    pub focus: (i64, i64),
    /// How far the pieces travel while the gap closes. The view has to travel with them, or the
    /// motion carries what you are looking at off the side of the screen.
    pub closes: i64,
    /// What this opening costs the parent's own annotation, in words. Empty when it costs none.
    pub costs: String,
}

/// One piece of an assembly, placed on the shared ruler.
#[derive(Debug, PartialEq)]
pub struct Shape {
    pub label: String,
    pub note: String,
    pub bases: String,
    /// Where its first base sits on the ruler. Negative for the head of a piece whose tail ran
    /// off the other end: the same piece, seen on both sides of the cut.
    pub at: i64,
    /// Which hue it wears, so a piece is the same colour wherever it is drawn.
    pub hue: usize,
    /// How far along the ruler this piece starts before it closes over the gap: the bases the
    /// opening took out, for a piece on the far side of it, and nothing for one that stays put.
    pub closes: i64,
}

/// Three named and a count. A dozen names is a sentence nobody reads to the end of.
fn listed_few(names: &[String]) -> String {
    match names.len() {
        n if n <= 3 => names.join(", "),
        n => format!("{} and {} more", names[..3].join(", "), n - 3),
    }
}

/// "one line", "three lines": a count said the way a person says it.
fn many(n: usize, thing: &str) -> String {
    if n == 1 { format!("1 {thing}") } else { format!("{n} {thing}s") }
}

/// Another way the same parent could be opened.
struct Other {
    enzymes: Vec<String>,
    from: i64,
    to: i64,
    bp: i64,
    removes: Vec<String>,
}

/// An oligo on the plasmid it primes.
pub struct Primer {
    pub name: String,
    /// 1-based inclusive, as the plan reports it.
    pub from: i64,
    pub to: i64,
    pub forward: bool,
    pub tm: Option<f64>,
}

/// One row of a list of things: what to buy, or what is going in.
pub struct Buy {
    pub n: i64,
    /// The overlap bases at each end, where the thing has them.
    pub left: String,
    pub right: String,
    /// The note is a warning, not a remark.
    pub warn: bool,
    pub kind: String,
    pub name: String,
    pub bp: i64,
    pub note: String,
    pub sequence: String,
}

/// One junction, on the shared ruler.
#[derive(Debug, PartialEq)]
pub struct Seam {
    pub at: i64,
    pub bp: i64,
    pub tm: Option<f64>,
    pub reads: String,
}

/// One parent worked out for the stage: the molecule, what leaves it, and what to say about it.
pub struct Opened {
    pub dna: Construct,
    /// The oligos that open it, where the plan says they anneal.
    pub primers: Vec<Primer>,
    /// Half-open `[up, down)`, as the map's wash takes it.
    pub dim: Option<(i64, i64)>,
    pub says: String,
    /// Which molecule it is, in a line: its name, its length and its shape.
    pub caption: String,
    /// How many ways there are to step through, this build's own included.
    pub steps: usize,
}

/// ONE ACT OF A RECIPE: a thing a person does at the bench, and what to look at while they check
/// it.
///
/// Build draws a plan a machine wrote, so that somebody can see it is right before paying for it.
/// A plan read as a whole is a wall; read as "open this, then make that, then close it" it is a
/// recipe, and every line of a recipe can be wrong on its own and be seen to be wrong on its own.
///
/// The acts are DERIVED from the pieces, never declared by the method. A method's own `steps` are
/// TUBES — gibson, q5 and golden-gate each declare one, restriction declares two — and a tube is
/// not an act: a method that says nothing still has a parent to open and inserts to get hold of.
/// Deriving also means a method nobody has written yet gets a recipe for free, which is the whole
/// reason a method is a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// What this act is, in the imperative: what the person does.
    pub title: String,
    /// What the plan says about it, a fact to a line.
    ///
    /// EVERY LINE IS READ OFF THE PLAN. A line this panel composed would be the one mistake it
    /// could not catch, which is the whole reason the page exists; so where the plan is silent
    /// the line is left out rather than filled in with something plausible.
    pub says: Vec<String>,
    /// What the method itself flagged about this act — a fragment too short for a supplier, a
    /// piece it is unsure of. Said in red, beside the act it is about and not only in the order.
    pub warn: Vec<String>,
    /// The molecule to press to see this act.
    pub pill: Pill,
    pub shows: Shows,
}

/// The molecule an act is done to, drawn as a card you press to see it.
///
/// IT NAMES WHAT YOU WILL SEE, and not what the act is about in the abstract. Pressing the card
/// on "amplify the insert off GFP_cds_dom" opens GFP_cds_dom, so that is the name on it. A card
/// that said `GFP_cds` and opened a different molecule would be a label for something else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    pub name: String,
    /// How big it is, under the name: "2,686 bp".
    pub says: String,
    pub look: Look,
}

/// A true small drawing of the DNA an act is about, on the card's face.
///
/// DRAWN FROM THE PLAN, SO IT CANNOT FLATTER IT. Every number here is one the plan gave: where
/// the opening falls on the ring, how much of a piece is arm, what share of the product each
/// piece is. An opening in the wrong place, or an insert that is nine tenths of the plasmid,
/// looks wrong at this size before a word of it has been read.
///
/// ONE HUE PER PIECE, wherever it is drawn — here, on the lane, and in the order — so that "the
/// blue one goes into the green one" reads without a key. A hue is an index into the fragment
/// palette; the palette belongs to the drawing crate and this layer only counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// A plasmid, as a closed ring, with the stretch this build opens marked where it falls.
    Ring { hue: usize, bp: i64, opens: Option<(i64, i64)> },
    /// A piece with two ends, as a bar, with the arms it carries shaded at each end.
    Strand { hue: usize, bp: i64, arms: (i64, i64) },
    /// What is being made, as a ring split between its pieces by how much of it each one is.
    Made { bp: i64, parts: Vec<(usize, i64)> },
}

/// A length as a person reads it: 2,686 and not 2686.
fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// What the right-hand side stands on while a step is being checked.
///
/// ONE MOLECULE GOES TO THE REAL EDITOR. A question about one plasmid is answered by the map and
/// the rows the person already knows, where selection, Find and copy work as they always do; a
/// surface of Build's own for that would be a second, worse editor. Several molecules at one
/// scale is the one picture the editor cannot draw, and the only thing left with a stage.
#[derive(Clone, Debug, PartialEq)]
pub enum Shows {
    /// This plasmid, in the real editor: the stretch selected, these oligos held against its
    /// bases, these enzymes' sites marked.
    OnPlasmid {
        name: String,
        at: Option<(i64, i64)>,
        hold: Vec<(String, String)>,
        enzymes: Vec<String>,
        joins: bool,
        /// Whether this is the child's OWN parent, rather than a molecule an insert is made
        /// from. What the build does is drawn on the parent and nowhere else: washing a template
        /// that is only being looked at would say something untrue about it.
        on_parent: bool,
    },
    /// Bases with no file behind them — something bought, which is on nobody's shelf yet. Drawn
    /// by the editor's own rows over a construct that was never written down, because a second
    /// way of drawing DNA is a second way of being wrong about it.
    Bases { name: String },
    /// The plasmid this would come out as, drawn as itself.
    ///
    /// THE JUNCTION IS NOT ON ANY PARENT. A method that carries its change in on the primers —
    /// Q5 with a tag, Golden Gate with its fusion sites — makes bases that exist on no parent,
    /// so the act that closes the ring has nowhere else it could be looked at. Standing it on
    /// the parent instead showed the same picture twice and the new DNA not at all.
    Made { child: String },
}

/// The acts that make one child, read off its plan.
///
/// The shape of a recipe is the shape of the assembly: one act to open the parent, one for each
/// thing that goes in, and one to close it. A plan of ONE piece is a ring joined to itself —
/// nothing goes in, because the change rides on the ends of the only piece there is — so it has
/// two acts and not three. Nothing here knows the name of a method.
pub fn derive_recipe(one: &Value) -> Vec<Step> {
    let pieces = one["assembly"].as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(parent) = pieces.first() else { return Vec::new() };
    let inserts = &pieces[1.min(pieces.len())..];
    let parent_name = parent["off"].as_str().unwrap_or_else(|| one["parent"].as_str().unwrap_or_default());
    let enzymes = strings(&one["opening"]["enzymes"]);
    // WHERE THE EDITOR STANDS. A stretch that leaves is the obvious answer and the honest one:
    // it is what you are replacing, so it is selected and can be copied and searched from.
    //
    // A point opening removes nothing, and that is an answer rather than a gap — but landing a
    // 2,686 bp plasmid at base 1 to show something happening at 701 is the complaint that
    // started all of this. So it falls back to the first base the parent's own piece keeps,
    // which is exactly where the new DNA goes in. Read off the pieces, never off the `where`
    // cell, and never off the oligos: an oligo's footprint is on whatever it primes, and a
    // method that does not record one reports 1..1, which would land every act at base 1.
    let removes = one["opening"]["removes"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|r| Some((r["from"].as_i64()?, r["to"].as_i64()?)))
        .or_else(|| joined_at(one));

    let mut steps = vec![Step {
        // A ring of one piece is opened and changed in the same act: there is no second molecule
        // to get hold of, so saying "then put something in" would invent a step nobody does.
        title: if inserts.is_empty() { format!("Open and change {parent_name}") } else { format!("Open {parent_name}") },
        says: opening_says(one, parent, &enzymes),
        warn: strings(&parent["notes"]),
        pill: Pill {
            name: parent_name.to_string(),
            says: format!("{} bp", thousands(one["opening"]["parent_length"].as_i64().unwrap_or_default())),
            look: Look::Ring { hue: 0, bp: one["opening"]["parent_length"].as_i64().unwrap_or_default(), opens: removes },
        },
        shows: Shows::OnPlasmid { name: parent_name.to_string(), at: removes, hold: primers_of(parent, one), enzymes, joins: false, on_parent: true },
    }];

    for (i, piece) in inserts.iter().enumerate() {
        let hue = i + 1;
        let name = piece["name"].as_str().unwrap_or_default().to_string();
        // Something you make comes off a molecule and can be stood on; something you buy arrives
        // as bases and has no molecule to stand on at all. The pill says which, because the pill
        // is a promise about what pressing it does.
        let look = Look::Strand {
            hue,
            bp: piece["length"].as_i64().or_else(|| piece["lands"].as_i64()).unwrap_or_default(),
            arms: (piece["left_arm"].as_i64().unwrap_or_default(), piece["right_arm"].as_i64().unwrap_or_default()),
        };
        let says = format!("{} bp", thousands(piece["length"].as_i64().or_else(|| piece["lands"].as_i64()).unwrap_or_default()));
        let (shows, pill) = match piece["off"].as_str() {
            Some(off) => (
                Shows::OnPlasmid {
                    name: off.to_string(),
                    at: None,
                    hold: primers_of(piece, one),
                    enzymes: Vec::new(),
                    joins: false,
                    on_parent: false,
                },
                Pill { name: off.to_string(), says, look },
            ),
            None => (Shows::Bases { name: name.clone() }, Pill { name: name.clone(), says, look }),
        };
        // "Get hold of" and not "make": half of these are bought, and buying a fragment is not
        // making one.
        steps.push(Step { title: format!("Get {name}"), says: piece_says(piece), warn: strings(&piece["notes"]), pill, shows });
    }

    steps.push(Step {
        title: "Close it".to_string(),
        says: closing_says(one),
        warn: Vec::new(),
        pill: Pill {
            name: one["name"].as_str().unwrap_or_default().to_string(),
            says: format!("{} bp", thousands(one["length"].as_i64().unwrap_or_default())),
            // THE CLAIM THE WHOLE PLAN COMES DOWN TO, in one picture: the ring it would make,
            // shared out between the pieces by how much of it each one actually is. An insert
            // that has swallowed the backbone is wrong at a glance.
            look: Look::Made {
                bp: one["length"].as_i64().unwrap_or_default(),
                parts: pieces.iter().enumerate().map(|(i, p)| (i, p["lands"].as_i64().unwrap_or_default())).collect(),
            },
        },
        // EVERY JOIN IS ON THE PRODUCT AND SAYS WHAT IT IS, so there is nothing left for a
        // picture of the pieces before they join to add: the fusion sites, the enzyme that left
        // them and which two parts each holds together all read off the plasmid itself.
        shows: Shows::Made { child: one["name"].as_str().unwrap_or_default().to_string() },
    });
    steps
}

/// WHERE THE RING CLOSES, on the parent: the first base the parent's own piece keeps. One side
/// of a junction is always a base the parent still has, which is what makes it somewhere the
/// editor can stand. Not the stretch that leaves — on the act that closes, those bases are gone.
fn joined_at(one: &Value) -> Option<(i64, i64)> {
    one["from_parent"]["from"].as_i64().map(|at| (at, at))
}

/// The strings in a plan's list, which is empty where the plan said nothing.
fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect()
}

/// A phrase the plan wrote, started as a sentence. The plan writes "amplified off pUC19 with
/// pUC19-F and pUC19-R" to go in the middle of a line; here it begins one.
fn sentence(said: &str) -> String {
    let mut c = said.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// How the parent is opened: the method's own sentence for it, what that costs, and what the
/// ends carry away.
fn opening_says(one: &Value, parent: &Value, enzymes: &[String]) -> Vec<String> {
    // THE METHOD'S OWN WORDS FIRST. Every method writes what it does to each piece — "amplified
    // off pUC19 with pUC19-F and pUC19-R", "cut from pUC19" — and that sentence is the one line
    // on this page that nobody here composed. Which two enzymes, where the opening names a pair,
    // is the thing a person checks first and an agent most easily gets wrong.
    let mut how = sentence(parent["what"].as_str().unwrap_or_default());
    if !enzymes.is_empty() {
        how = format!("{how} with {}", enzymes.join(" + "));
    }
    let mut lines = vec![how];
    // WHAT IT COSTS THE PARENT. An opening in the wrong place is the commonest way for a plan to
    // be quietly wrong, and the span it takes out is how you see that it is.
    match one["opening"]["removes"].as_array().and_then(|a| a.first()) {
        Some(gone) => {
            if let (Some(from), Some(to), Some(bp)) = (gone["from"].as_i64(), gone["to"].as_i64(), gone["bp"].as_i64()) {
                lines.push(format!("Loses {from}..{to} · {bp} bp"));
            }
        }
        // Nothing lost is an answer, not a gap: a point opening is the whole trick of Q5 and of
        // a Golden Gate backbone, and saying so is what tells them apart from a cut.
        None => {
            if let Some(said) = one["opening"]["said"].as_str() {
                lines.push(format!("Opens at {said}, loses nothing"));
            }
        }
    }
    lines.extend(arms_line(parent));
    lines
}

/// What one thing going in is, how much of it, and what its ends carry.
fn piece_says(piece: &Value) -> Vec<String> {
    let mut lines = vec![sentence(piece["what"].as_str().unwrap_or_default())];
    lines.extend(size_line(piece));
    lines.extend(arms_line(piece));
    lines
}

/// How big it is — and, where those are two different numbers, both of them.
///
/// WHAT YOU PAY FOR IS NOT ALWAYS WHAT LANDS. A Golden Gate part is bought 322 bases long and
/// arrives in the plasmid 308 long, because the sites that placed it are cut back off. Saying
/// only one of those numbers makes the other one look like an error.
fn size_line(piece: &Value) -> Option<String> {
    let lands = piece["lands"].as_i64()?;
    match piece["length"].as_i64() {
        Some(whole) if whole != lands => {
            let got = if piece["bought"].as_bool().unwrap_or(false) { "ordered" } else { "made" };
            Some(format!("{whole} bp {got} · {lands} bp lands"))
        }
        _ => Some(format!("{lands} bp")),
    }
}

/// What a piece carries beyond the part of it that lands.
///
/// CALLED WHAT THE PLAN CALLS IT. An arm is a primer's 5' tail on one method, a sticky end on
/// the next, and on a Type IIS part an eleven-base site that is cut back to four — so naming the
/// mechanism here would be right twice and wrong twice. The number is the checkable fact; what
/// it is made of is in the editor, one press away.
fn arms_line(piece: &Value) -> Option<String> {
    let (left, right) = (piece["left_arm"].as_i64()?, piece["right_arm"].as_i64()?);
    match (left, right) {
        (0, 0) => None,
        (l, r) if l == r => Some(format!("{l} nt arms")),
        (l, r) => Some(format!("{l} and {r} nt arms")),
    }
}

/// The last act: every tube, in the order they are done, and then the bonds they make.
///
/// A method may declare several — restriction digests in one and ligates in the next — and all
/// of them are what closing means. Only one of them joins anything, but a recipe that skipped
/// the digest would not be a recipe you could follow.
fn closing_says(one: &Value) -> Vec<String> {
    let mut lines: Vec<String> = one["reactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|tube| {
            let mut said = sentence(tube["step"].as_str().unwrap_or_default());
            let enzymes = strings(&tube["enzymes"]);
            if !enzymes.is_empty() {
                said = format!("{said} with {}", enzymes.join(" + "));
            }
            if let Some(at) = tube["one_temperature"]["settled_at"].as_f64() {
                said = format!("{said} at {at:.0} °C");
            }
            said
        })
        .collect();
    lines.extend(seam_lines(one));
    lines
}

/// The bonds the last act makes, said in whichever way can be checked.
///
/// Four short overhangs read as four words and ARE the whole of a Golden Gate design. New DNA
/// that exists on no parent — the tag a Q5 primer carries in — is the one thing a reader cannot
/// go and look at anywhere else, so it is spelled out while it fits. A forty-base homology arm
/// is a wall of letters nobody reads, and its length and melting temperature are what anybody
/// actually checks.
fn seam_lines(one: &Value) -> Vec<String> {
    let seams: Vec<&Value> = one["seams"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    if seams.is_empty() {
        return Vec::new();
    }
    let reads: Vec<&str> = seams.iter().filter_map(|s| s["reads"].as_str()).collect();
    if reads.len() == seams.len() && reads.iter().all(|r| r.len() <= 6) {
        return vec![reads.join(" · ")];
    }
    seams
        .iter()
        .enumerate()
        .map(|(i, seam)| {
            let head = if seams.len() == 1 { "Join".to_string() } else { format!("Join {}", i + 1) };
            let reads = seam["reads"].as_str().unwrap_or_default();
            match (reads.len() <= 24, seam["bp"].as_i64(), seam["tm"].as_f64()) {
                (true, _, _) if !reads.is_empty() => format!("{head} · {reads}"),
                (_, Some(bp), Some(tm)) => format!("{head} · {bp} bp · {tm:.1} °C"),
                (_, Some(bp), None) => format!("{head} · {bp} bp"),
                _ => head,
            }
        })
        .collect()
}

/// The oligos that make this piece, with their bases, ready to be held against whatever they
/// prime. The piece names them and the child spells them out, so neither has to be guessed at.
fn primers_of(piece: &Value, one: &Value) -> Vec<(String, String)> {
    let named: Vec<&str> = piece["oligos"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    one["oligos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["name"].as_str().is_some_and(|n| named.contains(&n)))
        .filter_map(|o| Some((o["name"].as_str()?.to_string(), o["sequence"].as_str()?.to_string())))
        .collect()
}

/// What Build's own surface is showing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// The method, what it does, and what this build is for. Where Build lands.
    #[default]
    Method,
    /// One parent, opened: what is lost greyed out, and how it is opened drawn on it. `step` 0
    /// is the opening this build actually uses; stepping on walks the other ways it could be
    /// opened, so a choice is made by reading rather than by trying one and looking.
    Parent { name: String, step: usize },
    /// One child as the pieces that make it, on a shared ruler.
    Assembly { child: String },
    /// ONE thing going in, with its bases. Not the list: the list is what the panel already is.
    Insert { name: String },
    /// What to buy, as a table.
    Order,
    /// What has been built: every order this job has been frozen into, and the plasmids in it.
    Made,
}

impl Default for Build {
    fn default() -> Build {
        Build {
            // The two settings arrive with the numbers a design is made with, so the fields say
            // what is being used rather than standing empty and meaning the same thing.
            inputs: Inputs { target_tm: "65".into(), max_piece: "3000".into(), ..Inputs::default() },
            inserts: Vec::new(),
            designs: Vec::new(),
            phase: Phase::default(),
            preview: 0,
            all_cutters: false,
            console: false,
            open_folder: None,
            page: None,
            page_products: Vec::new(),
            confirming: None,
            note: None,
            busy: false,
            computing: None,
            computed_for: None,
            picker: None,
            options: Vec::new(),
            product: None,
            options_for: String::new(),
            order_to: PathBuf::new(),
            compute_when_ready: false,
            divider: DIVIDER,
            stage: Stage::default(),
            motion: None,
            look: None,
            zoom_to: None,
            made: None,
            ways: Vec::new(),
            way_at: 0,
            ways_of: None,
            editor_on: false,
            recipe: None,
            step: None,
            job: None,
            job_page: None,
            plan: None,
            planned_for: None,
            planning: None,
            chosen: None,
            peek: None,
            freezing: None,
            frozen: None,
            verifying: None,
            bench_on: None,
            bench: None,
            opening_on: None,
            band_on: None,
            joins_on: None,
        }
    }
}

/// Where the divider starts: the panel 400 wide in a 1200-wide work column, which is its rows at
/// their own width and no more. The plasmid beside it takes the rest.
const DIVIDER: f32 = 1.0 / 3.0;

/// How many of an order's tubes the panel draws. Max's own note on this: at ten thousand it stops
/// being a list and becomes a plate map, which is a later question — so the list is bounded and
/// says what it left, rather than laying out ten thousand tubes nobody can read.
const BENCH_TUBES: usize = 60;

/// What the place is drawn against: the plasmid in front, and the project around it.
pub struct Ctx<'a> {
    pub backbone: Option<&'a Construct>,
    /// The backbone's path, as a listing shows it.
    pub plasmid: Option<String>,
    /// Where the caret or the selection in that plasmid is, written the way a build's table
    /// writes a place. The one place in Build that somebody has actually pointed at.
    pub at: Option<String>,
    pub listing: &'a [Listed],
    pub folders: &'a [PathBuf],
    pub root: &'a Path,
}

impl Build {
    /// The inputs are held against ONE backbone: an enzyme name means a different position on the
    /// next plasmid, and a region means different bases. Carried over, every field would lie.
    pub fn backbone_changed(&mut self) {
        // OPENING A CONSTRUCT LEAVES THE FOLDER'S PAGE: asking for a plasmid is asking to see it.
        let settings = (self.tm_text(), self.piece_text(), std::mem::take(&mut self.order_to));
        *self = Build::default();
        self.order_to = settings.2;
        self.inputs.target_tm = settings.0;
        self.inputs.max_piece = settings.1;
    }

    fn tm_text(&self) -> String {
        if self.inputs.target_tm.is_empty() { "65".to_string() } else { self.inputs.target_tm.clone() }
    }

    /// 3000 is a supplier's eBlock ceiling. It is a vendor's number, not a law, which is why the
    /// console names it beside the field instead of making anyone remember which integer is theirs.
    fn piece_text(&self) -> String {
        if self.inputs.max_piece.is_empty() { "3000".to_string() } else { self.inputs.max_piece.clone() }
    }

    /// FILES IN, BY THE TWO ROADS THE WEB TAKES: a sheet (csv, tsv, txt) is text and goes through
    /// the intake parser; anything else is a sequence file and is read the way a dropped construct
    /// is — the format decided from the bytes, refusals as sentences.
    ///
    /// Dropped on the window or chosen from the dialog, it is the same door.
    pub fn take_files(&mut self, paths: &[PathBuf]) {
        let mut rows: Vec<(String, String)> = Vec::new();
        let mut refused: Vec<String> = Vec::new();
        for path in paths {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(bytes) = std::fs::read(path) else {
                refused.push(format!("{name} could not be read"));
                continue;
            };
            if is_sheet_file(&name) {
                match String::from_utf8(bytes) {
                    Ok(text) => rows.extend(parse_insert_text(&text).into_iter().map(|r| (r.name, r.seq))),
                    Err(_) => refused.push(format!("{name} is not text")),
                }
                continue;
            }
            match bios_core::formats::read(&bytes, &path.to_string_lossy()) {
                // A file's own name when the sequence inside it has none: it is what a person
                // called the thing, and a row with no name would be numbered instead.
                Ok(opened) => {
                    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let named = if opened.construct.name.trim().is_empty() { stem } else { opened.construct.name.clone() };
                    rows.push((named, opened.construct.sequence));
                }
                Err(why) => refused.push(why),
            }
        }
        let had = !rows.is_empty();
        if had {
            self.add_rows(rows);
        }
        if !refused.is_empty() {
            self.note = Some(refused.join(" "));
        } else if !had {
            self.note = Some("Nothing in that could be an insert.".into());
        }
    }

    /// Rows and the phase they put the screen in, from text — what a paste does, for a picture
    /// of the console taken from the command line.
    pub fn seed(&mut self, text: &str, compute: bool) {
        let rows = parse_insert_text(text).into_iter().map(|r| (r.name, r.seq)).collect();
        self.add_rows(rows);
        self.compute_when_ready = compute;
    }

    /// Answer the cut and give the list the screen, as pressing the bar's own button does.
    pub fn fill(&mut self) {
        self.phase = Phase::Fill;
    }

    /// Scrub to what the design makes, as pressing "after" does.
    pub fn show_product(&mut self) {
        self.inputs.stage = console::Stage::Product;
    }

    /// Show a folder's page rather than the console: the two ends of one object's life.
    pub fn show_folder(&mut self, folder: &str) {
        self.open_folder = Some(folder.to_string());
        self.console = false;
        self.job = None;
        self.page = None;
        self.page_products.clear();
        self.back_to_the_page();
    }

    /// The right side goes back to the build's own page, with nothing of another build or another
    /// child drawn on it. Max, 2026-12-02, clicking through his builds: "the right side does not
    /// update and show me it, that is a big mistake". A plasmid opened in the editor, or a child
    /// chosen in the last build, stayed there while the column said something else.
    fn back_to_the_page(&mut self) {
        self.editor_on = false;
        self.stage = Stage::Method;
        self.chosen = None;
        self.recipe = None;
        self.step = None;
        self.opening_on = None;
        self.band_on = None;
        self.joins_on = None;
        self.restart_motion();
    }

    /// Show a job folder's page: the table of combinations, what it makes, and what it could not.
    pub fn show_job(&mut self, folder: &str) {
        let same = self.job.as_deref() == Some(folder);
        self.job = Some(folder.to_string());
        self.console = false;
        self.open_folder = None;
        self.job_page = None;
        self.back_to_the_page();
        // Going to another job leaves its plan behind; coming back to the same one keeps it, so
        // checking a parent and returning does not throw away what Run worked out.
        if !same {
            self.plan = None;
            self.planned_for = None;
            self.peek = None;
            self.chosen = None;
        }
    }

    /// The job folder whose page is open, if one is.
    pub fn job_open(&self) -> Option<&str> {
        self.job.as_deref()
    }

    /// The project changed under us: read the job again, so the page says what the table says now
    /// and a plan worked out from the old one is marked stale rather than read as current.
    pub fn project_changed(&mut self) {
        self.made = None;
        self.recipe = None;
        self.job_page = None;
        // One child worked out from the table as it was is not what the table says now.
        self.peek = None;
    }

    /// What this build takes out of `plasmid`, for its map to wash: the stretch that leaves.
    /// `None` for any other plasmid, and for an opening that removes nothing.
    pub fn opening_on(&self, plasmid: Option<&ConstructId>) -> Option<(i64, i64)> {
        let (whose, dim) = self.opening_on.as_ref()?;
        (Some(whose) == plasmid).then_some(*dim).flatten()
    }

    /// What is going into `plasmid`, for its map to stand over the opening. Nothing for any other
    /// plasmid, and nothing before a row has been planned.
    pub fn bands_on(&self, plasmid: Option<&ConstructId>) -> &[OuterBand] {
        match &self.band_on {
            Some((whose, bands)) if Some(whose) == plasmid => bands,
            _ => &[],
        }
    }

    /// The junctions that build will make on bases `plasmid` keeps, for the rows and the strip.
    pub fn joins_on(&self, plasmid: Option<&ConstructId>) -> &[bios_ui::rows::Join] {
        match &self.joins_on {
            Some((whose, joins)) if Some(whose) == plasmid => joins,
            _ => &[],
        }
    }

    /// Works out what the build does to one parent, so its map can show it, and says which plasmid
    /// to open. One row is planned on the spot: it is one method call and it is what makes the
    /// view true — the opening drawn is the one that will be ordered, not one worked out again
    /// here from the cell.
    fn open_parent(&mut self, session: &Session, ctx: &Ctx, parent: &str) -> Vec<Request> {
        let Some(job) = self.job.clone() else {
            return Vec::new();
        };
        let Some(listed) = self.parent_named(ctx, &job, parent).cloned() else {
            return Vec::new();
        };
        self.opening_on = Some((listed.id.clone(), None));
        self.band_on = None;
        self.joins_on = None;
        self.find_ways(session, parent);
        // The first line of the table that opens this parent. A parent opened two ways has two,
        // and the first is the one its row stands for.
        let row = self
            .job_page
            .as_ref()
            .and_then(|page| page["makes"].as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .find(|m| m["parent"].as_str() == Some(parent))
            .and_then(|m| m["name"].as_str().map(str::to_string));
        let mut out = vec![Request::Open(crate::label(&listed.path))];
        if let Some(name) = row {
            out.extend(self.show_on_parent(session, &job, &listed, &name));
            // LAND ON THE OPENING, not at base 1. Pressing a parent works one line out if the
            // job has not been run, which is what pressing a child already costs — and without
            // it there is no opening to land on, because only the method knows where it is.
            if self.looking().is_none() {
                self.peek_child(session, &name);
            }
            if let Some((from, to)) = self.leaving_span(&name) {
                out.push(Request::OpenAt(listed.id.clone(), from, to));
            }
        }
        out
    }

    /// Stand the right-hand side on one act of the chosen child's recipe.
    ///
    /// ONE MOLECULE GOES TO THE REAL EDITOR, which is the whole point: a question about one
    /// plasmid is answered by the map and the rows the person already knows, where selection,
    /// Find and copy work as they always do. Only an act about several molecules at once gets a
    /// surface of Build's own, because that is the one picture the editor cannot draw.
    pub(crate) fn show_step(&mut self, session: &Session, ctx: &Ctx, at: usize) -> Vec<Request> {
        self.step = Some(at);
        let Some(job) = self.job.clone() else { return Vec::new() };
        let Some(child) = self.chosen.clone() else { return Vec::new() };
        self.hold_recipe(&child);
        let Some(shows) = self.recipe_of(&child).and_then(|steps| steps.get(at)).map(|step| step.shows.clone()) else {
            return Vec::new();
        };
        match shows {
            Shows::OnPlasmid { name, at: span, hold, enzymes: _, joins: _, on_parent } => {
                let Some(listed) = self.parent_named(ctx, &job, &name).cloned() else { return Vec::new() };
                self.editor_on = true;
                let mut out = vec![Request::Open(crate::label(&listed.path))];
                // What the build does to its parent is drawn on its parent and nowhere else: an
                // insert's own template has nothing of this build happening to it, so washing it
                // would say something untrue about a plasmid that is only being looked at.
                if on_parent {
                    out.extend(self.show_on_parent(session, &job, &listed, &child));
                } else {
                    self.opening_on = None;
                    self.band_on = None;
                    self.joins_on = None;
                }
                if !hold.is_empty() {
                    out.push(Request::Hold(hold));
                }
                // 1-based and inclusive on the page, 0-based for the selection.
                if let Some((from, to)) = span {
                    let (from, to) = ((from - 1).max(0) as usize, (to - 1).max(0) as usize);
                    out.push(Request::OpenAt(listed.id.clone(), from, to));
                }
                out
            }
            // Bases nobody has a file for, in the editor's own rows over a construct that was
            // never written down.
            Shows::Bases { name } => {
                self.editor_on = true;
                vec![Request::ShowBases(name)]
            }
            Shows::Made { child } => {
                self.editor_on = true;
                vec![Request::ShowMade(child)]
            }
        }
    }

    /// EVERY WAY THIS PARENT COULD BE CUT OPEN, asked once. A pair of enzymes is only worth
    /// anything beside what it costs, so each way carries the features it would take out.
    fn find_ways(&mut self, session: &Session, parent: &str) {
        if self.ways_of.as_deref() == Some(parent) {
            return;
        }
        self.ways_of = Some(parent.to_string());
        self.way_at = 0;
        self.ways = session
            .execute("find_openings", &json!({ "plasmid": parent }))
            .ok()
            .and_then(|out| out["openings"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .flat_map(|one| {
                let pair = one["enzymes"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("..");
                one["arcs"].as_array().cloned().unwrap_or_default().into_iter().map(move |arc| (pair.clone(), arc))
            })
            .filter_map(|(pair, arc)| {
                let (from, to, bp) = (arc["from"].as_i64()?, arc["to"].as_i64()?, arc["bp"].as_i64()?);
                let gone: Vec<String> = arc["removes"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                let which = if arc["arc"].as_str() == Some("origin") { " (the long way)" } else { "" };
                Some(Way {
                    said: format!("{pair}{which} · {bp} bp out"),
                    from,
                    to,
                    costs: match gone.len() {
                        0 => "takes out no features".to_string(),
                        _ => format!("takes out {}", listed_few(&gone)),
                    },
                })
            })
            .collect();
    }

    /// Step to another way of cutting the parent open and draw it on the parent.
    fn step_way(&mut self, by: i32) -> Vec<Request> {
        if self.ways.is_empty() {
            return Vec::new();
        }
        let n = self.ways.len() as i64;
        self.way_at = usize::try_from((self.way_at as i64 + by as i64).rem_euclid(n)).unwrap_or(0);
        let Some(way) = self.ways.get(self.way_at).cloned() else {
            return Vec::new();
        };
        let Some((id, _)) = self.opening_on.clone() else {
            return Vec::new();
        };
        // WHAT THIS WAY WOULD TAKE OUT, washed on the parent exactly as the job's own opening is.
        // Nothing is written: looking at a cut is not choosing it.
        self.opening_on = Some((id.clone(), Some((way.from, way.to))));
        let (from, to) = (usize::try_from(way.from - 1).unwrap_or(0), usize::try_from(way.to - 1).unwrap_or(0));
        if to >= from { vec![Request::OpenAt(id, from, to)] } else { vec![Request::OpenAt(id, from, from)] }
    }

    /// What the panel says about the way being looked at.
    pub fn way_now(&self) -> Option<(&str, usize, usize, &str)> {
        let way = self.ways.get(self.way_at)?;
        Some((way.said.as_str(), self.way_at, self.ways.len(), way.costs.as_str()))
    }

    /// The stretch a child's opening takes out of its parent, 0-based and inclusive, as the
    /// editor counts a selection. `None` when the opening leaves nothing out, as a cut at a
    /// point does.
    fn leaving_span(&self, child: &str) -> Option<(usize, usize)> {
        // From the PLAN, not the table's own page: the page says what the cell asked for, and
        // the method decides the geometry. For Gibson the two differ by the inset that keeps the
        // recognition sites alive.
        let plan = self.looking()?;
        let row = plan["children"].as_array()?.iter().find(|c| c["name"].as_str() == Some(child))?;
        let gone = row["opening"]["removes"].as_array()?.first()?;
        let (from, to) = (gone["from"].as_i64()?, gone["to"].as_i64()?);
        // A span that runs through the origin cannot be one selection; the editor would read it
        // backwards. Land on its start and let the map show the rest.
        let to = if to >= from { to } else { from };
        Some((usize::try_from(from - 1).ok()?, usize::try_from(to - 1).ok()?))
    }

    /// The plasmid a parent cell names. A parent is named, not pathed, and two plasmids in a
    /// project may share a name; the job's own folder wins, as it does when the engine resolves
    /// the same cell.
    /// Looks at a child, or stops looking at it when it is the one already chosen. The one way
    /// in, whichever side of the window it was pressed on: the left column lists what a build
    /// makes, and the page draws the one being looked at.
    ///
    /// THE FRAGMENTS AND THE PARENT, on the right (Max, 2026-11-28). The ring says what this
    /// child is made of; the parent beside it says where those pieces are going and what they
    /// lie over, which is the picture the web app's Build had and the one a person believes the
    /// plan by.
    pub(crate) fn choose_child(&mut self, session: &Session, ctx: &Ctx, name: &str) -> Vec<Request> {
        // Pressing the one already open closes it, and takes its drawing off the parent with it:
        // the list is what you step along. Asked first, so closing a child costs nothing. Only
        // when its assembly is what the right side shows: pressed while the editor or another
        // stage stands there, it is asking to see it again, not to put it away.
        let showing = self.chosen.as_deref() == Some(name) && self.step.is_none();
        if self.chosen.as_deref() == Some(name) && showing {
            self.chosen = None;
            self.opening_on = None;
            self.band_on = None;
            self.joins_on = None;
            self.stage = Stage::Method;
            return Vec::new();
        }
        // THE PRESS IS WHAT WORKS IT OUT (Max, 2026-11-29: "i click and they are computed right
        // there and i can see them, see do i agree"). A child whose job has not been run is a
        // name from the table and nothing else, and it used to answer the press with nothing at
        // all — so the one question worth asking before spending anything could only be answered
        // by running the whole job first. One row is one method call, which is exactly what
        // pressing a parent has always spent.
        if self.plan.is_none() && !self.peek_child(session, name) {
            // Nothing could be worked out for it: a line that will not read at all. A child
            // already written down is still a plasmid on disk, so the press opens that instead.
            self.chosen = None;
            let made = self.made(ctx, name);
            self.editor_on = made.is_some();
            return made.map(Request::Open).into_iter().collect();
        }
        self.chosen = Some(name.to_string());
        // PRESSING A CHILD IS ASKING WHAT IT WOULD MAKE (Max, 2026-12-08: "when i click left i
        // see the final plasmid assembled"). Not the pieces on a ruler: that answers how they
        // line up, which is a question about the LAST ACT and only where there are several of
        // them — so it is offered there, by name, and is nobody's idea of an opening screen.
        self.editor_on = true;
        self.opening_on = None;
        self.band_on = None;
        self.joins_on = None;
        // No act is lit, because none has been asked for: the recipe is there to be read down,
        // and the thing it argues for is what you are looking at while you read it.
        self.step = None;
        vec![Request::ShowMade(name.to_string())]
    }

    /// Works out the one child that was pressed, so there is something to draw before Run.
    ///
    /// `false` when the table's line for it would not read, which is the one case where there is
    /// nothing to show: the page says why under the build's own table, and the press falls back
    /// to whatever that name has already been written down as.
    fn peek_child(&mut self, session: &Session, name: &str) -> bool {
        let Some(job) = self.job.clone() else {
            return false;
        };
        self.peek = None;
        let Ok(planned) = session.execute("plan_job", &json!({ "job": job, "only": [name] })) else {
            return false;
        };
        let found = planned["children"].as_array().is_some_and(|all| all.iter().any(|c| c["name"].as_str() == Some(name)));
        if found {
            self.peek = Some(planned);
        }
        found
    }

    /// The plan a child's picture is drawn from: the job's own once Run has worked every child
    /// out, and before that whatever the press worked out for the one being looked at. The same
    /// picture either way, which is the point — a view you could only get after running the lot
    /// would be no use for deciding whether to.
    fn looking(&self) -> Option<&Value> {
        self.plan.as_ref().or(self.peek.as_ref())
    }

    /// The child being looked at, for the column to light its row.
    pub(crate) fn chosen_child(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// Whether RUN has worked this job out. One child worked out because it was pressed is not
    /// that, and nothing that counts, tallies or freezes may read it as though it were — which is
    /// an invariant with no screen of its own, so a test is the only thing that asks.
    #[cfg(test)]
    pub(crate) fn planned(&self) -> bool {
        self.plan.is_some()
    }

    /// What is drawn on the parent standing beside the page: the stretch the opening takes out,
    /// and how many bands of pieces stand over it. On screen this IS the picture; a test is the
    /// only other thing that can ask whether it was built.
    #[cfg(test)]
    pub(crate) fn drawn_on_parent(&self) -> (Option<(i64, i64)>, usize) {
        let leaves = self.opening_on.as_ref().and_then(|(_, leaves)| *leaves);
        (leaves, self.band_on.as_ref().map_or(0, |(_, bands)| bands.len()))
    }

    /// The open job's page, read once and kept. `read_job` reads every parent the table names,
    /// which on a job of a thousand lines is a thousand files, so it is not asked every frame. A
    /// job whose page will not read is no longer open: there is nothing to draw for it.
    pub(crate) fn read_page(&mut self, session: &Session) -> Result<(), String> {
        let Some(job) = self.job.clone() else { return Ok(()) };
        if self.job_page.is_some() {
            return Ok(());
        }
        match session.execute("read_job", &json!({ "job": job })) {
            Ok(page) => {
                self.job_page = Some(page);
                Ok(())
            }
            Err(e) => {
                self.job = None;
                Err(e.to_string())
            }
        }
    }

    /// The inserts named across the table, each one once, with how long it is. A method rather
    /// than a line inside the page, so that what the list says can be asked for without drawing.
    fn inserts_named(&self, ctx: &Ctx) -> Vec<job_panel::Named> {
        let rows = self.job_page.as_ref().and_then(|p| p["makes"].as_array().cloned()).unwrap_or_default();
        let first = |m: &Value| m["inserts"].as_array().and_then(|i| i.first()).and_then(|i| i["name"].as_str()).map(str::to_string);
        named(&rows, ctx, first, false)
    }

    /// What the page's Inserts list reads, name and note, for a test that cannot see a screen.
    #[cfg(test)]
    pub(crate) fn insert_notes(&self, ctx: &Ctx) -> Vec<(String, String)> {
        self.inserts_named(ctx).into_iter().map(|n| (n.name, n.note)).collect()
    }

    /// What the open job makes, for Build's own column: every child the table names, with how
    /// big it comes out and whether it could be checked once Run has said so.
    ///
    /// THE NAMES COME FROM THE TABLE, not from the plan, so a build says what it makes before
    /// anything has been worked out — a column that filled up only after Run would read as a
    /// build that makes nothing.
    pub(crate) fn nav_children(&self, ctx: &Ctx) -> Vec<bios_ui::build_nav::NavChild> {
        let Some(page) = self.job_page.as_ref() else {
            return Vec::new();
        };
        // A child worked out because it was pressed fills in its own row, and only its own: the
        // rest stay quiet, because nothing has been worked out about them.
        let planned = self.looking().map(|plan| children_of(plan, &|name: &str| self.made(ctx, name).is_some())).unwrap_or_default();
        page["makes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str())
            .map(|name| match planned.iter().find(|c| c.name == name) {
                Some(child) => {
                    bios_ui::build_nav::NavChild { name: child.name.clone(), bp: child.bp, ok: Some(child.ok && !child.refused), made: child.made }
                }
                None => bios_ui::build_nav::NavChild { name: name.to_string(), bp: None, ok: None, made: self.made(ctx, name).is_some() },
            })
            .collect()
    }

    fn parent_named<'a>(&self, ctx: &'a Ctx, job: &str, parent: &str) -> Option<&'a Listed> {
        let within = |l: &&Listed| l.name == parent && crate::label(&l.path).starts_with(&format!("{job}/"));
        ctx.listing.iter().find(within).or_else(|| ctx.listing.iter().find(|l| l.name == parent))
    }

    /// What one child does to its parent, drawn on the parent: the opening washed, the pieces
    /// standing over it, the junctions on the bases that stay, and the oligos held as binders.
    ///
    /// ONE ROW IS PLANNED ON THE SPOT. It is one method call, and it is what makes the view true:
    /// the opening drawn is the one that will be ordered, not one worked out again here.
    fn show_on_parent(&mut self, session: &Session, job: &str, listed: &Listed, child: &str) -> Vec<Request> {
        self.opening_on = Some((listed.id.clone(), None));
        self.band_on = None;
        self.joins_on = None;
        self.find_ways(session, &listed.name);
        let Ok(planned) = session.execute("plan_job", &json!({ "job": job, "only": [child] })) else {
            return Vec::new();
        };
        let length = listed.length as i64;
        self.opening_on = Some((listed.id.clone(), leaves(&planned["children"][0], length)));
        let band = band_of(&planned["children"][0], length);
        self.joins_on = Some((listed.id.clone(), band.as_ref().map(|b| joins_of(b, length)).unwrap_or_default()));
        self.band_on = Some((listed.id.clone(), band.into_iter().collect()));
        let oligos = oligos_of(&planned, child);
        if oligos.is_empty() { Vec::new() } else { vec![Request::Hold(oligos)] }
    }

    /// The method's own sentence, for the stage the build lands on, from its own `about()`.
    pub fn method_about(&mut self, session: &Session) -> String {
        let method = self.job_page.as_ref().and_then(|p| p["method"].as_str()).unwrap_or_default().to_string();
        if method.is_empty() {
            return String::new();
        }
        self.method_words(session, &method).1
    }

    /// ONE PARENT, OPENED: the molecule itself, the stretch this build takes out of it, and a
    /// line saying so in words.
    ///
    /// The opening is the plan's answer, not arithmetic on the `where` cell — the method decides
    /// the geometry and only it knows where the cuts really fell.
    pub fn parent_stage(&self, session: &Session, listing: &[Listed], parent: &str, step: usize) -> Option<Opened> {
        let job = self.job.clone()?;
        let listed = self.parent_named_in(listing, &job, parent)?;
        let dna = session.project().read(&listed.id).ok()?.construct;
        // One child of this parent is enough to say how the parent opens: every line that opens
        // it the same way opens it in the same place.
        let page = self.job_page.as_ref()?;
        let child = page["makes"].as_array()?.iter().find(|m| m["parent"].as_str() == Some(parent))?;
        let name = child["name"].as_str()?;
        let planned = session.execute("plan_job", &json!({ "job": job, "only": [name] })).ok()?;
        let one = planned["children"].as_array()?.first()?;
        let opening = &one["opening"];
        let length = dna.sequence.len() as i64;
        let dim = leaves(one, length);
        let said = opening["said"].as_str().unwrap_or("").to_string();
        let out: i64 = opening["removes"].as_array().map_or(0, |all| all.iter().filter_map(|r| r["bp"].as_i64()).sum());
        let says = match out {
            0 => format!("opens at {said} · nothing is taken out"),
            bp => format!("opens at {said} · {bp} bp out"),
        };
        let caption = format!("{parent} · {} bp · {}", dna.sequence.len(), if dna.circular { "circular" } else { "linear" });
        // THE PRIMERS, WHERE THE PLAN PUT THEM. An opening made by amplifying is an opening made
        // by two oligos, and where they sit is how you check it: the method says so, so the
        // drawing is told rather than going hunting for them in the bases.
        let primers = one["oligos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(Primer {
                    name: o["name"].as_str()?.to_string(),
                    from: o["from"].as_i64()?,
                    to: o["to"].as_i64()?,
                    forward: o["forward"].as_bool().unwrap_or(true),
                    tm: o["tm"].as_f64(),
                })
            })
            .collect();
        // STEPPING ON WALKS THE OTHER WAYS IT COULD BE OPENED. Step 0 is what this build does;
        // past that the enzyme pairs that would also work, each with what it would cost. A
        // choice between openings is a choice about what you lose, and that is readable.
        let others = self.openings_of(session, parent);
        let total = others.len() + 1;
        if step == 0 || others.is_empty() {
            let of = if total > 1 { format!(" · 1 of {total}, press → for the others") } else { String::new() };
            return Some(Opened { dna, dim, says: format!("{says}{of}"), caption, primers, steps: total });
        }
        let other = others.get((step - 1).min(others.len() - 1))?;
        let length = dna.sequence.len() as i64;
        let dim = Some(((other.from - 1).rem_euclid(length), other.to % length));
        // Three named and a count. An arc through the back of a plasmid loses a dozen things,
        // and a dozen names is a sentence nobody reads to the end of.
        let lost = match other.removes.len() {
            0 => String::new(),
            n if n <= 3 => format!(" · loses {}", other.removes.join(", ")),
            n => format!(" · loses {} and {} more", other.removes[..3].join(", "), n - 3),
        };
        let says = format!("{} · {}..{} · {} bp out{lost} · {} of {total}", other.enzymes.join(" + "), other.from, other.to, other.bp, step + 1);
        Some(Opened { dna, dim, says, caption, primers: Vec::new(), steps: total })
    }

    /// The other ways this parent could be opened with a pair of enzymes, worst-is-not-offered:
    /// only pairs that cut once each, because an enzyme that cuts eighty times is not an opening.
    fn openings_of(&self, session: &Session, parent: &str) -> Vec<Other> {
        let Ok(found) = session.execute("find_openings", &json!({ "plasmid": parent, "limit": 12 })) else {
            return Vec::new();
        };
        found["openings"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|o| {
                let enzymes: Vec<String> = o["enzymes"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_string)).collect();
                o["arcs"].as_array().into_iter().flatten().filter_map(move |a| {
                    Some(Other {
                        enzymes: enzymes.clone(),
                        from: a["from"].as_i64()?,
                        to: a["to"].as_i64()?,
                        bp: a["bp"].as_i64()?,
                        removes: a["removes"].as_array()?.iter().filter_map(|f| f.as_str().map(str::to_string)).collect(),
                    })
                })
            })
            .collect()
    }

    /// One frame of the motion, eased toward done. Restarted whenever the thing being looked at
    /// changes, so stepping from one child to the next plays it again rather than arriving with
    /// it already over.
    pub fn motion_at(&mut self, now: f64) -> f32 {
        let (t, last) = self.motion.unwrap_or((0.0, now));
        // The same shape the map's zoom eases with: a constant fraction of what is left per
        // second, which arrives quickly and settles rather than stopping dead.
        let dt = (now - last).clamp(0.0, 0.1) as f32;
        let t = (t + (1.0 - t) * (1.0 - (-9.0 * dt).exp())).min(1.0);
        self.motion = Some((t, now));
        t
    }

    /// Play it again, and look at the whole of it: something else is being looked at.
    pub fn restart_motion(&mut self) {
        self.motion = None;
        self.look = None;
    }

    /// The window to draw with: where somebody put it, else what the stage chose, narrowed to
    /// whatever a picture asked for.
    pub fn looking_at(&self, chose: bios_layout::overview::stage::Window) -> bios_layout::overview::stage::Window {
        let at = self.look.unwrap_or(chose);
        match self.zoom_to {
            Some(bp) if bp > 0.0 => bios_layout::overview::stage::Window { at: at.at + (at.bp - bp) / 2.0, bp },
            _ => at,
        }
    }

    /// ONE CHILD AS THE PIECES THAT MAKE IT, on a shared ruler.
    ///
    /// The ruler is the child itself, cut open just before the first thing going in — so the
    /// parent's own piece is drawn as its two ends, one running off each side, with the insert
    /// bridging the gap between them. That is what a Gibson IS, and the two overlaps are then
    /// both on screen at once: the arms lie over backbone that stays, at either end of the new
    /// DNA, and you can see how much of each.
    ///
    /// Drawn flat, a ring has to be cut somewhere. Cutting it at the insert is the one place
    /// that costs nothing, because the insert is what the picture is about.
    /// Work the assembly of `child` out, unless the one in hand is already of that child.
    /// Work out `child`'s recipe if the one in hand is not already it. Reads the plan already
    /// here — a recipe is a way of reading a plan, not a second question to ask the engine.
    pub fn hold_recipe(&mut self, child: &str) {
        if self.recipe.as_ref().is_none_or(|(whose, _)| whose != child) {
            let steps = self
                .looking()
                .and_then(|plan| plan["children"].as_array().cloned())
                .and_then(|children| children.iter().find(|c| c["name"].as_str() == Some(child)).map(derive_recipe))
                .unwrap_or_default();
            self.recipe = Some((child.to_string(), steps));
        }
    }

    /// The recipe in hand, if it is of `child`.
    pub fn recipe_of(&self, child: &str) -> Option<&[Step]> {
        self.recipe.as_ref().filter(|(whose, _)| whose == child).map(|(_, steps)| steps.as_slice())
    }

    pub fn hold_assembly(&mut self, session: &Session, child: &str) {
        if self.made.as_ref().is_none_or(|(whose, _)| whose != child) {
            self.made = self.assembly_stage(session, child).map(|made| (child.to_string(), made));
        }
    }

    /// The assembly in hand, if it is of `child`.
    pub fn assembly_of(&self, child: &str) -> Option<&Assembly> {
        self.made.as_ref().filter(|(whose, _)| whose == child).map(|(_, made)| made)
    }

    /// The plasmid a child would come out as, built from the plan's own answer for it.
    ///
    /// Not the parent with something drawn over it — the thing itself, with its features, drawn
    /// by the rows and the map that draw every other sequence in Bios.
    pub fn made_construct(&self, session: &Session, child: &str) -> Option<Construct> {
        let job = self.job.clone()?;
        let planned = session.execute("plan_job", &json!({ "job": job, "only": [child], "sequences": true })).ok()?;
        read_product(&planned["children"].as_array()?.first()?["makes"], child)
    }

    fn assembly_stage(&self, session: &Session, child: &str) -> Option<Assembly> {
        let job = self.job.clone()?;
        let planned = session.execute("plan_job", &json!({ "job": job, "only": [child], "sequences": true })).ok()?;
        let one = planned["children"].as_array()?.first()?;
        let length = one["length"].as_i64()?;
        if length <= 0 {
            return None;
        }
        let all = one["assembly"].as_array()?;
        // The parent's own piece says it is the parent, rather than being found by sitting
        // first in the ring — which was true of every method written so far and would go
        // quietly wrong, not loudly, for one that ordered its ring differently.
        let parent = all.iter().find(|p| p["kind"].as_str() == Some("parent")).or_else(|| all.first())?;
        let inserts: Vec<&Value> = all.iter().filter(|p| p["kind"].as_str() != Some("parent")).collect();
        let first_in = inserts.first().copied().unwrap_or(parent);
        // Cut the ring a little before the first thing going in, so its left arm has room to lie
        // over the backbone rather than starting hard against the edge.
        let lead = (length / 12).clamp(40, 400);
        let origin = (first_in["from"].as_i64()? - 1 - lead).rem_euclid(length);
        let on_ruler = |from_1: i64| (from_1 - 1 - origin).rem_euclid(length);

        let mut pieces: Vec<Shape> = Vec::new();
        for (i, piece) in all.iter().enumerate() {
            let (Some(from), Some(lands)) = (piece["from"].as_i64(), piece["lands"].as_i64()) else {
                continue;
            };
            let bases = piece["bases"].as_str().unwrap_or_default().to_string();
            // THE NAME OF THE THING, not the number on its tube. "3" is what the order form
            // calls it; "51 bp" is the insert and "pdf1058_HDAC1 cargo 4 (1)" is the parent,
            // and those are what a person is looking for when they look at a picture of them.
            let tag = piece["piece"].as_str().unwrap_or_default().to_string();
            let name = piece["name"].as_str().unwrap_or(&tag).to_string();
            let what = piece["what"].as_str().unwrap_or_default().to_string();
            let ordered = piece["length"].as_i64().unwrap_or(lands);
            let at = on_ruler(from);
            // THE SHORT OF IT. "amplified off X with X-F and X-R" names the primers twice over
            // and runs three lines deep across its neighbour; the primers are listed under what
            // to order, where a person goes to buy them.
            let short = what.split_once(" with ").map_or(what.as_str(), |(head, _)| head);
            let note = if tag.is_empty() { format!("{ordered} bp · {short}") } else { format!("{tag} · {ordered} bp · {short}") };
            // A piece running off the end of the ruler is the same piece seen twice: its tail
            // before the cut and its head after it. Drawn as two, labelled once.
            if at + lands > length {
                let tail = length - at;
                pieces.push(Shape { label: name.clone(), note, bases: bases.chars().take(tail as usize).collect(), at, hue: i, closes: 0 });
                // The part that ran off the end comes back at the start of the ruler, which is
                // where a circle puts it. Its own first base is the piece's base `tail`, so the
                // lane begins at nought and not at where the piece began.
                pieces.push(Shape {
                    label: String::new(),
                    note: String::new(),
                    bases: bases.chars().skip(tail as usize).collect(),
                    at: 0,
                    hue: i,
                    closes: 0,
                });
            } else {
                pieces.push(Shape { label: name, note, bases, at, hue: i, closes: 0 });
            }
        }
        let seams = one["seams"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some(Seam { at: on_ruler(s["from"].as_i64()?), bp: s["bp"].as_i64()?, tm: s["tm"].as_f64(), reads: s["reads"].as_str()?.to_string() })
            })
            .collect();
        // WHAT THE VIEW OPENS ON: the things going in, and their arms, with room either side.
        // The whole child is the wrong first look — a hundred and twenty bases on five thousand
        // seven hundred is sixteen pixels, which is the picture this stage exists to replace.
        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
        for piece in &inserts {
            if let (Some(from), Some(lands)) = (piece["from"].as_i64(), piece["lands"].as_i64()) {
                lo = lo.min(on_ruler(from));
                hi = hi.max(on_ruler(from) + lands);
            }
        }
        // WHAT THE MOTION IS OF. Before the build, the parent still holds the stretch that
        // leaves; after it, the pieces have closed over the gap. So every piece lying after the
        // opening starts that many bases further along and slides back.
        let out: i64 = one["opening"]["removes"].as_array().map_or(0, |all| all.iter().filter_map(|r| r["bp"].as_i64()).sum());
        if out > 0 {
            let start = inserts.first().and_then(|p| p["from"].as_i64()).map(on_ruler).unwrap_or(0);
            for piece in &mut pieces {
                if piece.at >= start {
                    piece.closes = out;
                }
            }
        }
        let focus = if lo <= hi { (lo, hi) } else { (0, length) };
        // WHAT THE TUBE RUNS AT, and WHAT THE OPENING DESTROYS. Both were worked out every time
        // a child was planned and neither was ever said: the temperature reached a sheet only
        // after the job had been frozen, and "this opening takes out the CMV promoter" was known
        // and thrown away. A person deciding whether to spend money on this wants both.
        let at = one["reactions"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|r| r["one_temperature"]["settled_at"].as_f64())
            .map(|t| format!(" · assemble at {t:.0} °C"))
            .unwrap_or_default();
        let gone: Vec<String> = one["delta"]["removed"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
        let cut: Vec<String> =
            one["delta"]["truncated"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
        let costs = match (gone.len(), cut.len()) {
            (0, 0) => String::new(),
            (_, 0) => format!("the opening takes out {}", listed_few(&gone)),
            (0, _) => format!("the opening cuts through {}", listed_few(&cut)),
            (..) => format!("the opening takes out {} and cuts through {}", listed_few(&gone), listed_few(&cut)),
        };
        let says = format!("{child} · {length} bp · {} pieces{at}", all.len());
        Some(Assembly { pieces, seams, says, focus, closes: out, costs })
    }

    /// WHAT TO BUY, as rows. Every distinct thing once, numbered across the whole job, in the
    /// order the sheet numbers them — so the number on this screen is the number on the tube.
    pub fn order_rows(&self, session: &Session) -> Vec<Buy> {
        let Some(job) = self.job.clone() else { return Vec::new() };
        let Ok(planned) = session.execute("plan_job", &json!({ "job": job })) else {
            return Vec::new();
        };
        planned["to_order"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                Some(Buy {
                    n: row["n"].as_i64()?,
                    left: row["left"].as_str().unwrap_or_default().to_string(),
                    right: row["right"].as_str().unwrap_or_default().to_string(),
                    // Every note the plan puts on a thing to buy is something wrong with that
                    // thing — a length under what a supplier will make, a stretch that will be
                    // hard to synthesise — so it is said in red. A recipe never reaches this list.
                    warn: true,
                    kind: row["kind"].as_str().unwrap_or_default().to_string(),
                    name: row["name"].as_str()?.to_string(),
                    bp: row["length"].as_i64().unwrap_or(0),
                    note: row["notes"].as_str().unwrap_or_default().to_string(),
                    sequence: row["sequence"].as_str().unwrap_or_default().to_string(),
                })
            })
            .collect()
    }

    /// The bases of one thing going in: read from the plasmid where the cell names one, and off
    /// the cell itself where somebody wrote the bases straight in.
    pub fn insert_bases(&self, session: &Session, listing: &[Listed], name: &str) -> Option<String> {
        if let Some(found) = listing.iter().find(|l| l.name == name) {
            return session.project().read(&found.id).ok().map(|loaded| loaded.construct.sequence);
        }
        let page = self.job_page.as_ref()?;
        page["makes"]
            .as_array()?
            .iter()
            .flat_map(|m| m["inserts"].as_array().into_iter().flatten())
            .find(|i| i["name"].as_str() == Some(name))
            .and_then(|i| i["bases"].as_str())
            .map(str::to_string)
    }

    /// The first thing the table puts in, for a picture that was not told which.
    pub fn first_insert(&self) -> Option<String> {
        let page = self.job_page.as_ref()?;
        page["makes"]
            .as_array()?
            .iter()
            .flat_map(|m| m["inserts"].as_array().into_iter().flatten())
            .find_map(|i| i["name"].as_str())
            .map(str::to_string)
    }

    /// WHAT THIS BUILD IS, in the few numbers worth standing on their own: what it opens, where,
    /// how many things go in, what it makes, and what has been ordered of it.
    pub fn method_lines(&self) -> Vec<(String, String)> {
        let Some(page) = self.job_page.as_ref() else { return Vec::new() };
        let count = |key: &str| page[key].as_array().map_or(0, Vec::len);
        let mut out = vec![
            ("Opens".into(), page["parent"].as_str().unwrap_or("—").to_string()),
            ("At".into(), page["where"].as_str().unwrap_or("—").to_string()),
        ];
        let frozen = count("frozen");
        if frozen > 0 {
            out.push(("Ordered".into(), many(frozen, "time")));
        }
        let unread = count("skipped");
        if unread > 0 {
            out.push(("Will not read".into(), many(unread, "line")));
        }
        out
    }

    /// What the build makes, in a line: the line under the landing stage's heading.
    pub fn method_makes(&self) -> String {
        let Some(page) = self.job_page.as_ref() else { return String::new() };
        let makes = page["makes"].as_array().map_or(0, Vec::len);
        format!("Makes {} from {}", many(makes, "plasmid"), many(page["lines"].as_u64().unwrap_or(0) as usize, "line"))
    }

    /// WHAT HAS BEEN BUILT, order by order, with the plasmids each one made.
    ///
    /// Read off the project rather than re-planned: these are real constructs on disk now, and
    /// what they are is settled. Re-planning them would answer a different question — what the
    /// table would make TODAY — which is the one thing a person looking at a finished order does
    /// not want to be told.
    pub fn made_rows(&self, session: &Session, listing: &[Listed]) -> Vec<Buy> {
        let (Some(page), Some(job)) = (self.job_page.as_ref(), self.job.as_ref()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for order in page["frozen"].as_array().into_iter().flatten() {
            let Some(folder) = order["order"].as_str() else { continue };
            let label = folder.rsplit('/').next().unwrap_or(folder);
            let under = format!("{folder}/plasmids/");
            let stale = order["stale"].as_bool().unwrap_or(false);
            // WHAT EACH ONE WAS MADE FROM, off the order's own record and the sheets beside it.
            // "To make this, use these" is the question somebody has in front of a finished
            // order, and the numbers in the answer are the numbers on the tubes.
            let recipe = session.execute("read_order", &json!({ "job": job, "order": folder })).ok();
            let made = recipe.as_ref().and_then(|r| r["made"].as_array().cloned()).unwrap_or_default();
            for listed in listing.iter().filter(|l| crate::label(&l.path).starts_with(&under)) {
                let from = made.iter().find(|m| m["child"].as_str() == Some(listed.name.as_str()));
                let pieces: Vec<String> =
                    from.and_then(|m| m["pieces"].as_array()).into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect();
                let parent = from.and_then(|m| m["parent"].as_str()).unwrap_or_default();
                let note = match (stale, pieces.is_empty()) {
                    // An order that has gone stale is not wrong: it recorded what it was built
                    // from, and the live table has moved since.
                    (true, _) => "a parent has changed since this was ordered — the order still says what it was built from".to_string(),
                    (false, true) => String::new(),
                    (false, false) => format!("from {parent} with {}", pieces.join(" + ")),
                };
                out.push(Buy {
                    left: String::new(),
                    right: String::new(),
                    // A recipe is a remark; a parent that has moved since the order is not.
                    warn: stale,
                    n: out.len() as i64 + 1,
                    kind: label.to_string(),
                    name: listed.name.clone(),
                    bp: listed.length as i64,
                    note,
                    sequence: String::new(),
                });
            }
        }
        out
    }

    /// The first child the open job makes, for a picture that was not told which.
    pub fn first_child(&self) -> Option<String> {
        let page = self.job_page.as_ref()?;
        page["makes"].as_array()?.iter().find_map(|m| m["name"].as_str()).map(str::to_string)
    }

    /// The first parent the open job names, which is the one to stand in front of when nobody
    /// has said which.
    pub fn first_parent(&self) -> Option<String> {
        let page = self.job_page.as_ref()?;
        page["makes"].as_array()?.iter().find_map(|m| m["parent"].as_str()).map(str::to_string)
    }

    /// The plasmid a parent cell names, in this job's folder first.
    fn parent_named_in<'a>(&self, listing: &'a [Listed], job: &str, parent: &str) -> Option<&'a Listed> {
        let within = |l: &&Listed| l.name == parent && crate::label(&l.path).starts_with(&format!("{job}/"));
        listing.iter().find(within).or_else(|| listing.iter().find(|l| l.name == parent))
    }

    pub fn folder_open(&self) -> Option<&str> {
        self.open_folder.as_deref()
    }

    /// Everything the designs were made from. A change to any of it makes them stale.
    fn signature(&self, backbone: &str) -> String {
        let cut = match self.inputs.cut_mode {
            CutMode::Enzymes => format!("{}|{}|{:?}", self.inputs.enzyme_a, self.inputs.enzyme_b, self.inputs.arc),
            CutMode::Region => format!("{}..{}", self.inputs.region_start, self.inputs.region_end),
        };
        let rows: String = self.inserts.iter().map(|i| format!("{}:{};", i.name, i.bases)).collect();
        format!("{backbone}|{cut}|{rows}|{}|{}", self.tm_text(), self.piece_text())
    }

    /// The parameters that say where the backbone opens, for every command that takes them.
    fn opening_params(&self) -> Option<Value> {
        match self.inputs.cut_mode {
            CutMode::Enzymes => {
                let (a, b) = (self.inputs.enzyme_a.trim(), self.inputs.enzyme_b.trim());
                if a.is_empty() || b.is_empty() || a == b {
                    return None;
                }
                Some(json!({ "enzymes": [a, b], "arc": if self.inputs.arc == Arc::Origin { "origin" } else { "between" } }))
            }
            CutMode::Region => {
                let start: i64 = self.inputs.region_start.parse().ok()?;
                let end: i64 = self.inputs.region_end.parse().ok()?;
                (start > 0 && end > 0).then(|| json!({ "replace_start": start, "replace_end": end }))
            }
        }
    }

    fn cut(&self, backbone: &Construct) -> Option<bios_core::gibson::GibsonCut> {
        match self.inputs.cut_mode {
            CutMode::Region => {
                let start: i64 = self.inputs.region_start.parse().ok()?;
                let end: i64 = self.inputs.region_end.parse().ok()?;
                Some(bios_core::gibson::GibsonCut::Region { start: start - 1, end: end - 1 })
            }
            CutMode::Enzymes => {
                let (a, b) = (self.inputs.enzyme_a.clone(), self.inputs.enzyme_b.clone());
                if a.is_empty() || b.is_empty() || a == b {
                    return None;
                }
                let found = find_cut_sites(&backbone.sequence, &[a.as_str(), b.as_str()], backbone.circular);
                for name in [&a, &b] {
                    if found.iter().filter(|s| s.enzyme.eq_ignore_ascii_case(name)).count() != 1 {
                        return None;
                    }
                }
                let sites = found
                    .iter()
                    .map(|s| bios_core::gibson::GibsonCutSite {
                        enzyme: s.enzyme.to_string(),
                        position: s.top_cut as i64,
                        recognition_start: Some(s.recognition_start as i64),
                    })
                    .collect();
                let arc = if self.inputs.arc == Arc::Origin { bios_core::gibson::OpeningArc::Origin } else { bios_core::gibson::OpeningArc::Between };
                Some(bios_core::gibson::GibsonCut::Enzymes { enzymes: [a, b], sites, arc: Some(arc), keep_sites: true })
            }
        }
    }

    /// Where the backbone opens, as the bar draws it: how much leaves, and what the other arc is.
    fn opening(&self, backbone: &Construct) -> Option<console::Opening> {
        let cut = self.cut(backbone)?;
        let mut warnings = Vec::new();
        let opened =
            bios_core::gibson::resolve_gibson_opening(backbone.len() as i64, backbone.circular, &cut, &mut warnings, bios_core::gibson::SITE_MARGIN)
                .ok()?;
        Some(console::Opening {
            removed: opened.removed_len.max(0) as usize,
            between: opened.arcs.between.max(0) as usize,
            origin: opened.arcs.origin.max(0) as usize,
        })
    }

    /// The enzymes that can open this backbone, worked out once per backbone rather than per frame.
    fn refresh_options(&mut self, backbone: &Construct, key: &str) {
        if self.options_for != key {
            self.options = common_enzyme_options(&backbone.sequence, backbone.circular);
            self.options_for = key.to_string();
            // Open on the first two enzymes that ARE openings, so the place arrives with something
            // on the map rather than an empty pair of pickers. Only ever fills blanks.
            if self.inputs.enzyme_a.is_empty() && self.inputs.enzyme_b.is_empty() {
                let unique: Vec<&EnzymeOption> = self.options.iter().filter(|o| is_opening(o)).collect();
                if let [a, b, ..] = unique.as_slice() {
                    self.inputs.enzyme_a = a.enzyme.clone();
                    self.inputs.enzyme_b = b.enzyme.clone();
                }
            }
        }
    }

    /// THE DESIGN ON SCREEN, DRAWN ON THE BACKBONE IT GOES INTO.
    ///
    /// One band, for the row that is open — never the whole list. The list is ALTERNATIVES: each
    /// row is its own plasmid, so summing them would scale the band's insert to the total of every
    /// row while its segments spanned only one. Nothing would throw; the map would simply lie, and
    /// it would lie the moment you did the thing this place is for.
    ///
    /// One segment per EBLOCK, not per insert: a single 4 kb insert is one fragment and several
    /// pieces, and drawing it as one solid band says nothing about what will be ordered. They are
    /// given spans rather than lengths, and alternate rows, because the pieces OVERLAP.
    fn band(&self, backbone: &Construct) -> Option<OuterBand> {
        let shown = self.designs.get(self.preview).and_then(Option::as_ref).filter(|d| d.ok);
        let insert = self.inserts.get(self.preview);
        let opening = self.cut(backbone).and_then(|cut| {
            let mut warnings = Vec::new();
            bios_core::gibson::resolve_gibson_opening(backbone.len() as i64, backbone.circular, &cut, &mut warnings, bios_core::gibson::SITE_MARGIN)
                .ok()
        })?;
        let (left_arm, right_arm) = shown.map_or((0, 0), |d| d.arms);
        let insert_bp = shown.map_or_else(|| insert.map_or(0, |i| i.bases.len() as i64), |d| d.insert_bp);
        if insert_bp == 0 && shown.is_none() {
            // Before anything is pasted there is a cut and nothing going into it. The wash says
            // what leaves; a band of nothing would be a picture of a design that does not exist.
            return None;
        }
        // EACH ROW OWNS A HUE, and its pieces are that hue onward — so the row in the list, the
        // bar on it and the fragments drawn here are the same colours for the same design.
        let segments = shown
            .map(|d| {
                d.spans
                    .iter()
                    .enumerate()
                    .map(|(i, (name, start, end))| BandSegment {
                        name: name.clone(),
                        from_bp: start - d.arms.0,
                        to_bp: end - d.arms.0,
                        color: hex_of(console::frag_color(self.preview + i)),
                        tier: Some(i % 2),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let seams =
            shown.map(|d| d.seams.iter().map(|(at, tm, label)| BandSeam { at_bp: *at, tm: *tm, label: label.clone() }).collect()).unwrap_or_default();
        Some(OuterBand {
            up: opening.up,
            down: opening.down,
            left_arm_bp: left_arm,
            right_arm_bp: right_arm,
            insert_bp,
            color: hex_of(theme::TOKENS.color.insert),
            arm_color: Some(hex_of(theme::TOKENS.color.arm)),
            label: insert.map(|i| i.name.clone()),
            segments,
            seams,
        })
    }

    /// Every site you could open at, not only the two chosen — you cannot choose from a list you
    /// cannot see. Unique cutters by default: an enzyme that cuts eighty times is not an opening,
    /// and drawing all eighty buries the eight that are.
    fn candidate_sites(&self, backbone: &Construct) -> Vec<bios_core::enzymes::CutSite> {
        let names: Vec<&str> = self
            .options
            .iter()
            .filter(|o| self.all_cutters || is_opening(o) || o.enzyme == self.inputs.enzyme_a || o.enzyme == self.inputs.enzyme_b)
            .map(|o| o.enzyme.as_str())
            .collect();
        find_cut_sites(&backbone.sequence, &names, backbone.circular)
    }

    /// Picking a site picks it, or unpicks it if it was already one of the two. Two slots; with
    /// both taken the older is pushed out. Which slot is which does not matter — the opening is
    /// resolved from the two positions and the arc, not from their order.
    fn choose_cut(&mut self, enzyme: &str) {
        if self.inputs.enzyme_a == enzyme {
            self.inputs.enzyme_a.clear();
        } else if self.inputs.enzyme_b == enzyme {
            self.inputs.enzyme_b.clear();
        } else if self.inputs.enzyme_a.is_empty() {
            self.inputs.enzyme_a = enzyme.to_string();
        } else if self.inputs.enzyme_b.is_empty() {
            self.inputs.enzyme_b = enzyme.to_string();
        } else {
            self.inputs.enzyme_b = std::mem::take(&mut self.inputs.enzyme_a);
            self.inputs.enzyme_a = enzyme.to_string();
        }
    }

    /// Rows in. Empty sequences are dropped here, so a row always has bases behind it.
    fn add_rows(&mut self, rows: Vec<(String, String)>) {
        let before = self.inserts.len();
        for (name, bases) in rows {
            let bases: String = bases.chars().filter(char::is_ascii_alphabetic).collect::<String>().to_uppercase();
            if !bases.is_empty() {
                self.inserts.push(Insert { name, bases });
            }
        }
        self.note = (self.inserts.len() == before).then(|| "Nothing in that reads as a sequence.".to_string());
        self.designs.clear();
        self.computed_for = None;
        self.product = None;
    }

    /// The plasmid the previewed design makes, read through the engine the one time it is needed.
    ///
    /// It is a design, not a saved construct: nothing has been built yet, so the only place it
    /// exists is in the answer to `design_builds`, which carries it when asked.
    fn fetch_product(&mut self, session: &Session, ctx: &Ctx) {
        if self.product.as_ref().is_some_and(|(row, _)| *row == self.preview) {
            return;
        }
        let (Some(plasmid), Some(opening), Some(insert)) = (ctx.plasmid.clone(), self.opening_params(), self.inserts.get(self.preview).cloned())
        else {
            return;
        };
        if !self.designs.get(self.preview).and_then(Option::as_ref).is_some_and(|d| d.ok) {
            return;
        }
        let mut params = opening;
        let Some(map) = params.as_object_mut() else { return };
        map.insert("plasmid".into(), json!(plasmid));
        map.insert("inserts".into(), json!([{ "name": insert.name, "sequence": insert.bases }]));
        map.insert("with_product".into(), json!(true));
        if let Ok(tm) = self.tm_text().parse::<i64>() {
            map.insert("target_tm".into(), json!(tm));
        }
        if let Ok(cap) = self.piece_text().parse::<i64>() {
            map.insert("max_piece_length".into(), json!(cap));
        }
        match session.execute("design_builds", &params) {
            Ok(out) => {
                let name = self.product_name();
                if let Some(product) = read_product(&out["designs"][0]["product"], &name) {
                    self.product = Some((self.preview, product));
                }
            }
            Err(why) => self.note = Some(why.0),
        }
    }

    /// What the previewed product is called: the insert's name on the backbone's.
    fn product_name(&self) -> String {
        let stem = self.options_for.rsplit('/').next().unwrap_or_default().to_string();
        let part = self.inserts.get(self.preview).map(|i| i.name.trim().replace(' ', "")).unwrap_or_default();
        if part.is_empty() { format!("{stem}_{}", self.preview + 1) } else { format!("{stem}_{part}") }
    }

    /// The rows as the console draws them.
    fn rows(&self) -> Vec<Row> {
        self.inserts
            .iter()
            .enumerate()
            .map(|(i, insert)| {
                let design = self.designs.get(i).and_then(Option::as_ref);
                Row {
                    name: insert.name.clone(),
                    bases: insert.bases.clone(),
                    chip: design.map(|d| d.chip.clone()).unwrap_or_default(),
                    warn: design.is_some_and(|d| d.warn),
                    pieces: design.map(|d| d.pieces.clone()).unwrap_or_default(),
                    arms: (0, 0),
                    order_line: design.map(|d| d.order_line.clone()).unwrap_or_default(),
                }
            })
            .collect()
    }

    /// The order the rows are drawn in. Once computed, the ones with a problem come first, so at a
    /// hundred rows nobody scrolls to find the three that need them. Stable inside each half.
    fn order(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.inserts.len()).collect();
        if self.designs.iter().flatten().count() == 0 {
            return idx;
        }
        idx.sort_by_key(|i| {
            let design = self.designs.get(*i).and_then(Option::as_ref);
            let bad = design.is_none_or(|d| !d.ok || d.warn);
            (!bad, *i)
        });
        idx
    }

    fn picks(&self) -> Vec<EnzymePick> {
        self.options.iter().map(|o| EnzymePick { enzyme: o.enzyme.clone(), count: o.count }).collect()
    }

    /// The overview along the bottom: what Compute made, summed, for reading before committing.
    fn summary(&self, key: &str) -> String {
        if self.inserts.is_empty() {
            return "Paste the sequences to put in, or take them from the project.".to_string();
        }
        if self.computed_for.as_deref() != Some(key) {
            let n = self.inserts.len();
            let changed = if self.designs.is_empty() { "" } else { " · inputs changed, recompute" };
            return format!("{n} insert{}{changed}", if n == 1 { "" } else { "s" });
        }
        let made: Vec<&Designed> = self.designs.iter().flatten().collect();
        let buildable = made.iter().filter(|d| d.ok).count();
        let pieces: usize = made.iter().filter(|d| d.ok).map(|d| d.pieces.len()).sum();
        let longest = made.iter().flat_map(|d| d.pieces.iter().copied()).max().unwrap_or(0);
        let warned = made.iter().filter(|d| d.ok && d.warn).count();
        let failed = made.len() - buildable;
        let mut said =
            format!("{buildable} {} · {pieces} {}", if buildable == 1 { "design" } else { "designs" }, if pieces == 1 { "piece" } else { "pieces" });
        if longest > 0 {
            said.push_str(&format!(" · longest {longest} bp"));
        }
        if warned > 0 {
            said.push_str(&format!(" · {warned} to check"));
        }
        if failed > 0 {
            said.push_str(&format!(" · {failed} could not be designed"));
        }
        said
    }

    // ── COMPUTE, OFF THE DRAWING THREAD ─────────────────────────────────────────────────────

    fn compute(&mut self, ctx: &Ctx) {
        let (Some(plasmid), Some(opening)) = (ctx.plasmid.clone(), self.opening_params()) else {
            self.note = Some("Pick two sites on the backbone first.".into());
            return;
        };
        if self.inserts.is_empty() || self.computing.is_some() {
            return;
        }
        self.note = None;
        self.preview = 0;
        self.designs = vec![None; self.inserts.len()];
        self.computed_for = Some(self.signature(&plasmid));
        self.product = None;
        let (send, results) = channel();
        let (root, inserts) = (ctx.root.to_path_buf(), self.inserts.clone());
        let (tm, cap) = (self.tm_text(), self.piece_text());
        self.computing = Some(Computing { results, done: 0, total: inserts.len() });
        // Its own session on the same project: a read command, so nothing is written and nothing
        // can be half-done if the window is closed while it runs.
        std::thread::spawn(move || {
            let Ok(project) = Project::open(&root) else {
                return;
            };
            let session = Session::new(project, Who { actor: Actor::Human, source: "window".into(), session: None });
            for (i, insert) in inserts.iter().enumerate() {
                let mut params = opening.clone();
                if let Some(map) = params.as_object_mut() {
                    map.insert("plasmid".into(), json!(plasmid));
                    map.insert("inserts".into(), json!([{ "name": insert.name, "sequence": insert.bases }]));
                    if let Ok(tm) = tm.parse::<i64>() {
                        map.insert("target_tm".into(), json!(tm));
                    }
                    if let Ok(cap) = cap.parse::<i64>() {
                        map.insert("max_piece_length".into(), json!(cap));
                    }
                }
                let designed = match session.execute("design_builds", &params) {
                    Ok(value) => read_design(&value["designs"][0]),
                    Err(why) => Designed { chip: why.0, warn: true, ..Designed::default() },
                };
                if send.send((i, designed)).is_err() {
                    return;
                }
            }
        });
    }

    /// How far the designs being worked out have got, done and in all, while they are: what the
    /// island says with Stop.
    pub(crate) fn progress(&self) -> Option<(usize, usize)> {
        self.computing.as_ref().map(|c| (c.done, c.total))
    }

    /// Stop on the island: the designs still to come are let go of, and the thread working them
    /// out stops at the next, finding no one to send it to.
    pub(crate) fn stop(&mut self) {
        self.computing = None;
    }

    /// The designs that have landed since the last frame.
    fn take_results(&mut self) {
        let Some(running) = &mut self.computing else {
            return;
        };
        let mut finished = false;
        loop {
            match running.results.try_recv() {
                Ok((i, designed)) => {
                    if let Some(slot) = self.designs.get_mut(i) {
                        *slot = Some(designed);
                    }
                    running.done += 1;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if finished || running.done >= running.total {
            self.computing = None;
        }
    }

    // ── WHAT A PRESS DOES ───────────────────────────────────────────────────────────────────

    fn act(&mut self, action: Action, session: &Session, ctx: &Ctx) -> Vec<Request> {
        match action {
            Action::PickEnzyme { second, enzyme } => {
                if second {
                    self.inputs.enzyme_b = enzyme;
                } else {
                    self.inputs.enzyme_a = enzyme;
                }
            }
            Action::OpenPicker { second, at } => {
                let items =
                    console::enzyme_items(&self.picks(), self.all_cutters, if second { &self.inputs.enzyme_b } else { &self.inputs.enzyme_a });
                self.picker = Some(Picker::Enzyme { second, menu: Menu::new(at, vec![items]) });
            }
            Action::SwapArc => self.inputs.arc = if self.inputs.arc == Arc::Between { Arc::Origin } else { Arc::Between },
            Action::SetStage(stage) => self.inputs.stage = stage,
            Action::AllCutters(all) => self.all_cutters = all,
            Action::SetPhase(phase) => self.phase = phase,
            Action::Take(text) => {
                let rows = parse_insert_text(&text).into_iter().map(|r| (r.name, r.seq)).collect();
                self.add_rows(rows);
            }
            Action::AddConstruct(at) => {
                let items: Vec<Item<String>> = ctx
                    .listing
                    .iter()
                    .map(|l| Item::new(format!("{} · {} bp", crate::label(&l.path), l.length), format!("plasmid:{}", l.id.as_str())))
                    .collect();
                self.picker = Some(Picker::Inserts { menu: Menu::new(at, vec![items]) });
            }
            Action::AddFolder(at) => {
                // A folder of forty-six promoters becomes forty-six rows in one gesture.
                let items: Vec<Item<String>> = ctx
                    .folders
                    .iter()
                    .map(|f| {
                        let name = crate::label(f);
                        let held = ctx.listing.iter().filter(|l| l.path.parent().is_some_and(|p| p == f.as_path())).count();
                        Item::new(format!("{name} · {held} construct{}", if held == 1 { "" } else { "s" }), format!("folder:{name}"))
                    })
                    .collect();
                self.picker = Some(Picker::Inserts { menu: Menu::new(at, vec![items]) });
            }
            Action::Upload => return vec![Request::AskForFiles],
            Action::ClearRows => {
                self.inserts.clear();
                self.designs.clear();
                self.computed_for = None;
            }
            Action::RemoveRow(i) => {
                if i < self.inserts.len() {
                    self.inserts.remove(i);
                    self.designs.clear();
                    self.computed_for = None;
                }
            }
            Action::OpenRow(i) => self.preview = i,
            Action::Compute => self.compute(ctx),
            Action::CopyPieces => {
                let fasta: Vec<String> = self.designs.iter().flatten().filter(|d| d.ok).map(|d| d.fasta.clone()).collect();
                return vec![Request::Copy(fasta.join("\n"))];
            }
            Action::Build => return self.build(session, ctx),
            Action::Edited => {}
        }
        Vec::new()
    }

    /// THE ONE ACT: every design becomes a plasmid, and they all land in one folder.
    fn build(&mut self, session: &Session, ctx: &Ctx) -> Vec<Request> {
        let (Some(plasmid), Some(opening)) = (ctx.plasmid.clone(), self.opening_params()) else {
            return vec![Request::Say("Pick two sites on the backbone first.".into())];
        };
        let mut params = opening;
        let Some(map) = params.as_object_mut() else {
            return Vec::new();
        };
        map.insert("plasmid".into(), json!(plasmid));
        map.insert("inserts".into(), json!(self.inserts.iter().map(|i| json!({ "name": i.name, "sequence": i.bases })).collect::<Vec<_>>()));
        if let Ok(tm) = self.tm_text().parse::<i64>() {
            map.insert("target_tm".into(), json!(tm));
        }
        if let Ok(cap) = self.piece_text().parse::<i64>() {
            map.insert("max_piece_length".into(), json!(cap));
        }
        // The name field only names something when there is one thing.
        if self.inserts.len() == 1 && !self.inputs.name.trim().is_empty() {
            map.insert("names".into(), json!([self.inputs.name.trim()]));
        }
        self.busy = true;
        let out = session.execute("build_plasmids", &params);
        self.busy = false;
        match out {
            // YOU LAND IN THE FOLDER. The map shows what you made and the console becomes the
            // folder's page.
            Ok(value) => {
                let folder = value["folder"].as_str().unwrap_or_default().to_string();
                self.show_folder(&folder);
                vec![Request::Refresh]
            }
            Err(why) => {
                self.note = Some(why.0.clone());
                vec![Request::Say(why.0)]
            }
        }
    }

    /// The menu standing open, and what was picked from it.
    fn picked(&mut self, ui: &mut Ui, ctx: &Ctx) -> Option<Action> {
        let picker = self.picker.as_mut()?;
        let (shown, second) = match picker {
            Picker::Enzyme { second, menu } => (menu.show(ui), Some(*second)),
            Picker::Inserts { menu } => (menu.show(ui), None),
        };
        match shown {
            Shown::StillOpen => None,
            Shown::Closed => {
                self.picker = None;
                None
            }
            Shown::Picked(what) => {
                self.picker = None;
                match second {
                    Some(second) => Some(Action::PickEnzyme { second, enzyme: what }),
                    None => {
                        self.take_from_project(&what, ctx);
                        None
                    }
                }
            }
        }
    }

    /// A construct, or every construct in a folder, as rows.
    fn take_from_project(&mut self, what: &str, ctx: &Ctx) {
        let bases_of = |listed: &Listed| -> Option<(String, String)> {
            let project = Project::open(ctx.root).ok()?;
            let loaded = project.read(&listed.id).ok()?;
            Some((loaded.construct.name.clone(), loaded.construct.sequence.clone()))
        };
        if let Some(id) = what.strip_prefix("plasmid:") {
            let rows = ctx.listing.iter().filter(|l| l.id.as_str() == id).filter_map(bases_of).collect();
            self.add_rows(rows);
        } else if let Some(folder) = what.strip_prefix("folder:") {
            let rows = ctx.listing.iter().filter(|l| l.path.parent().map(crate::label).as_deref() == Some(folder)).filter_map(bases_of).collect();
            self.add_rows(rows);
        }
    }

    // ── DRAWING ─────────────────────────────────────────────────────────────────────────────

    /// Draws the place and runs what was pressed. Everything it cannot do itself comes back as a
    /// [`Request`] for the window.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, session: &Session, ctx: &Ctx) -> Vec<Request> {
        self.take_results();
        if self.job.is_some() {
            return self.job_page(ui, rect, session, ctx);
        }
        if self.open_folder.is_some() {
            return self.folder(ui, rect, session);
        }
        // NOTHING OPEN IS NOTHING OPEN, and it says the two ways on from here. It no longer says
        // "open a plasmid to build from", which was advice you could not take: the Build place's
        // column lists builds, so there was no plasmid in it to open.
        let Some(backbone) = ctx.backbone.filter(|_| self.console) else {
            return nothing_open(ui, rect);
        };
        let key = ctx.plasmid.clone().unwrap_or_default();
        self.refresh_options(backbone, &key);
        if std::mem::take(&mut self.compute_when_ready) {
            self.compute(ctx);
        }

        // The map owns the pane while the cut is the question, and is a strip once it is answered.
        let tall = (rect.height() - 260.0).max(180.0);
        // The strip still has to hold the band, which floats above the axis: a strip that cuts
        // it off answers the question "what is going in?" with a picture of the ruler.
        let map_h = if self.phase == Phase::Cut { tall } else { 164.0 };
        let map_rect = Rect::from_min_size(rect.min, vec2(rect.width(), map_h));
        ui.painter().rect_filled(map_rect, 0.0, theme::TOKENS.color.canvas);
        if self.inputs.stage == console::Stage::Product {
            self.fetch_product(session, ctx);
        }
        // AFTER: the plasmid this makes, drawn as itself. No band and no wash — on the product
        // there is nothing going in and nothing leaving; it is already what it will be.
        let after = (self.inputs.stage == console::Stage::Product).then(|| self.product.as_ref().filter(|(row, _)| *row == self.preview)).flatten();
        let drawn = after.map_or(backbone, |(_, product)| product);
        let sites = if after.is_some() { Vec::new() } else { self.candidate_sites(backbone) };
        let mut view = map::MapView::whole(drawn);
        let bands: Vec<OuterBand> = if after.is_some() { Vec::new() } else { self.band(backbone).into_iter().collect() };
        let dim = after.is_none().then(|| self.opening(backbone)).flatten().and_then(|_| self.cut(backbone)).and_then(|cut| {
            let mut warnings = Vec::new();
            bios_core::gibson::resolve_gibson_opening(backbone.len() as i64, backbone.circular, &cut, &mut warnings, bios_core::gibson::SITE_MARGIN)
                .ok()
                .filter(|o| o.removed_len > 0)
                .map(|o| (o.up, o.down))
        });
        let overlay = map::Overlay { bands: &bands, dim, marks: &[], lit_cuts: &[] };
        let gesture = map::show_overlay(ui, map_rect, drawn, &map::MapCursor::default(), &mut view, &sites, view_tab::Layers::default(), overlay);
        // A press by a site on the map is that site being picked: the one screen for deciding
        // where to cut must let you point at it.
        if let Some(map::MapGesture::Press { gap, .. }) = gesture
            && self.inputs.cut_mode == CutMode::Enzymes
            && after.is_none()
        {
            let reach = (backbone.len() / 50).max(25);
            if let Some(site) = sites.iter().min_by_key(|s| s.top_cut.abs_diff(gap)).filter(|s| s.top_cut.abs_diff(gap) <= reach) {
                let enzyme = site.enzyme.to_string();
                self.choose_cut(&enzyme);
            }
        }

        let (rows, order, picks, note) = (self.rows(), self.order(), self.picks(), self.note.clone());
        let model = console::Model {
            rows: &rows,
            order: &order,
            options: &picks,
            opening: self.opening(backbone),
            phase: self.phase,
            all_cutters: self.all_cutters,
            progress: self.computing.as_ref().map(|c| (c.done, c.total)),
            stale: self.computed_for.as_deref() != Some(self.signature(&key).as_str()),
            preview: self.preview,
            designed: self.designs.get(self.preview).and_then(Option::as_ref).is_some_and(|d| d.ok),
            summary: self.summary(&self.signature(&key)),
            buildable: self.designs.iter().flatten().filter(|d| d.ok).count(),
            busy: self.busy,
            note: note.as_deref(),
        };
        let mut action = console::cut_bar(ui, map_rect, &model, &mut self.inputs);
        let console_rect = Rect::from_min_max(pos2(rect.left(), map_rect.bottom()), rect.max);
        if let Some(from_console) = console::console(ui, console_rect, &model, &mut self.inputs) {
            action = Some(from_console);
        }

        let mut requests = Vec::new();
        if let Some(picked) = self.picked(ui, ctx) {
            requests.extend(self.act(picked, session, ctx));
        }
        if let Some(action) = action {
            requests.extend(self.act(action, session, ctx));
        }
        requests
    }

    /// A job folder's page: the table as `read_job` reads it, and what pressing it does.
    ///
    /// The command is asked once, when the job is opened, and not again every frame: it reads
    /// every parent the table names, which on a job of a thousand is a thousand files.
    fn job_page(&mut self, ui: &mut Ui, rect: Rect, session: &Session, ctx: &Ctx) -> Vec<Request> {
        let Some(job) = self.job.clone() else {
            return Vec::new();
        };
        if let Err(say) = self.read_page(session) {
            return vec![Request::Say(say)];
        }
        let Some(page) = self.job_page.clone() else {
            return Vec::new();
        };

        let makes = page["makes"].as_array().cloned().unwrap_or_default();
        let parents = named(&makes, ctx, |m| m["parent"].as_str().map(str::to_string), true);
        let inserts = self.inserts_named(ctx);
        let openings = counted(&makes, |m| m["where"].as_str().map(str::to_string));
        let unread: Vec<job_panel::Unread> = page["skipped"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|s| job_panel::Unread {
                        line: s["line"].as_u64().unwrap_or_default() as usize,
                        name: s["name"].as_str().unwrap_or_default().to_string(),
                        why: s["why"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let method = page["method"].as_str().unwrap_or_default().to_string();
        let (title, _) = self.method_words(session, &method);

        self.take_plan();
        let mut out = self.take_frozen();
        out.extend(self.take_verified());
        let orders = orders_of(&page);
        let bench = self.bench_for(session, &job);
        let signature = job_signature(&page);
        let plan = self.plan.clone();
        let tally = plan.as_ref().map(tally_of);
        let trouble = plan.as_ref().map(trouble_in).unwrap_or_default();
        // Whether a child has been written down is asked once per name against the project's own
        // listing, not guessed from the job's state: an order frozen a fortnight ago is on disk
        // whatever this window has done since.
        let is_made = |name: &str| self.made(ctx, name).is_some();
        let looking = self.looking().cloned();
        let chosen = self.chosen.as_deref().and_then(|name| {
            looking.as_ref().and_then(|p| chosen_child(p, name)).map(|mut c| {
                c.made = is_made(&c.name);
                c
            })
        });
        let current = self.planned_for.as_deref() == Some(signature.as_str());
        let state = match (&self.planning, &self.freezing, &tally, current, &self.frozen) {
            (Some(_), ..) => job_panel::State::Running,
            (_, Some(_), ..) => job_panel::State::Freezing,
            (None, None, None, ..) => job_panel::State::Proposed,
            // Worked out, and then the table or a parent moved under it.
            (None, None, Some(_), false, _) => job_panel::State::Stale,
            (None, None, Some(_), true, Some(_)) => job_panel::State::Built,
            (None, None, Some(_), true, None) => job_panel::State::Computed,
        };
        // THE DNA TO GET HOLD OF IS PART OF THE PROTOCOL, not a reward for pressing Run. The
        // per-child plan behind the recipe already carries the same rows with the same numbers,
        // so a child read cold says what to buy for it; a whole job that has been run still
        // says what to buy for all of it, because that is the sheet you would order from.
        let order = self.looking().map(order_of).unwrap_or_default();

        // THE CARET ONLY OFFERS AN OPENING IN THIS BUILD'S OWN PARENT. A place read off some
        // other plasmid that happens to be open beside the page is a number from the wrong ring,
        // and the whole point of taking the place from the caret is that nothing is guessed.
        let caret_at = match (page["parent"].as_str(), ctx.plasmid.as_deref(), ctx.at.as_deref()) {
            (Some(parent), Some(front), Some(at)) if parent == front => Some(at),
            _ => None,
        };

        // The acts that make the chosen child, worked out once per child rather than per frame:
        // the panel draws every frame, so deriving here would cost more than any stage ever did.
        if let Some(child) = self.chosen.clone() {
            self.hold_recipe(&child);
        }
        let way = self.opening_on.is_some().then(|| self.way_now()).flatten();
        let recipe = self.chosen.as_deref().and_then(|child| self.recipe_of(child)).unwrap_or_default();
        let step_faces: Vec<job_panel::StepFace<'_>> = recipe
            .iter()
            .map(|step| job_panel::StepFace {
                title: &step.title,
                says: &step.says,
                warn: &step.warn,
                pill: job_panel::PillFace {
                    name: &step.pill.name,
                    says: &step.pill.says,
                    look: match &step.pill.look {
                        Look::Ring { hue, bp, opens } => job_panel::Look::Ring { hue: *hue, bp: *bp, opens: *opens },
                        Look::Strand { hue, bp, arms } => job_panel::Look::Strand { hue: *hue, bp: *bp, arms: *arms },
                        Look::Made { bp, parts } => job_panel::Look::Made { bp: *bp, parts: parts.clone() },
                    },
                },
            })
            .collect();
        let model = job_panel::Model {
            job: &job,
            title: &title,
            method_from: page["method_from"].as_str().unwrap_or_default(),
            parents: &parents,
            inserts: &inserts,
            openings: &openings,
            // Only beside an open parent: they are a question about one plasmid, and against no
            // plasmid in particular they are noise in a panel that is already long.
            other: way.as_ref().map(|(said, at, of, costs)| job_panel::Other { said, at: *at, of: *of, costs }),
            opens: page["parent"].as_str(),
            opens_at: page["where"].as_str(),
            caret_at,
            lines: page["lines"].as_u64().unwrap_or_default() as usize,
            makes: makes.len(),
            unread: &unread,
            state,
            tally,
            trouble: &trouble,
            chosen: chosen.as_ref(),
            steps: &step_faces,
            at_step: self.step,
            order: &order,
            frozen: self.frozen.as_deref(),
            orders: &orders,
            bench: bench.as_ref(),
        };
        out.extend(match job_panel::show(ui, rect, &model) {
            // A parent is opened with what this build does to it drawn on it; an insert is just
            // itself, and nothing is done to it.
            // PRESSING A THING GOES TO THE STAGE THAT ANSWERS FOR IT. A parent is a question
            // about how it opens, an insert is a question about what the bases are, and neither
            // is answered by a plasmid editor — which is what both used to open.
            // THE REAL EDITOR, with what this build does drawn on it (Max, 2026-12-01: "we NEED
            // TO USE THE RENDERER WE NORMALLY USE, because then I can even mark things,
            // highlight, search, all that works like it always does"). The wash, the band and
            // the junction ribbons already ride the ordinary map and rows; a surface of its own
            // for one whole plasmid threw away selection, find and copy to redraw what the
            // editor was already drawing.
            Some(job_panel::Action::OpenParent(name)) => {
                self.editor_on = true;
                self.open_parent(session, ctx, &name)
            }
            // An insert that is a plasmid is a plasmid: the editor opens it, and nothing of this
            // build is drawn on it because nothing of this build happens to it.
            Some(job_panel::Action::Open(path)) => {
                self.editor_on = true;
                self.opening_on = None;
                self.band_on = None;
                self.joins_on = None;
                vec![Request::Open(path)]
            }
            // Bases written into a cell are no plasmid, so there is nothing to open — but they
            // are still THAT insert, and showing the list of all of them was answering a
            // question nobody asked.
            Some(job_panel::Action::StepOpening(by)) => self.step_way(by),
            Some(job_panel::Action::ShowInsert(name)) => {
                self.editor_on = false;
                self.stage = Stage::Insert { name };
                self.opening_on = None;
                self.band_on = None;
                self.joins_on = None;
                Vec::new()
            }
            // What a run is FOR is the list of what to buy, so that is where it lands.
            Some(job_panel::Action::Run) => {
                self.editor_on = false;
                self.stage = Stage::Order;
                self.run_job(ctx, &job, &signature);
                Vec::new()
            }
            // Pressing the one already open closes it: the list is what you step along.
            //
            // Once the job has been written down a child is a plasmid like any other, so pressing
            // it opens the one it made and you are looking at the thing itself rather than at an
            // account of it. Before that there is nothing to open: it is still arithmetic.
            // The plasmid it was written down as, which is a plasmid like any other: no wash and
            // no band, because on the thing itself nothing is going in and nothing is leaving.
            // The plasmid itself is a plasmid like any other, so this is the one press that
            // wants a real editor, and the stage gives way to it until it is shut.
            Some(job_panel::Action::OpenMade(name)) => match self.made(ctx, &name) {
                Some(path) => {
                    self.editor_on = true;
                    self.opening_on = None;
                    self.band_on = None;
                    self.joins_on = None;
                    vec![Request::Open(path)]
                }
                None => Vec::new(),
            },
            Some(job_panel::Action::Freeze) => {
                self.freeze_job(ctx, &job);
                Vec::new()
            }
            Some(job_panel::Action::Verify(order)) => {
                self.start_verify(ctx, &order);
                Vec::new()
            }
            // Pressing the order again puts it away, as pressing a child does.
            // Pressing an order asks what came of it, which is the plasmids it made.
            Some(job_panel::Action::Bench(order)) => {
                self.editor_on = false;
                self.stage = Stage::Made;
                self.bench_on = (self.bench_on.as_deref() != Some(order.as_str())).then_some(order);
                Vec::new()
            }
            Some(job_panel::Action::PutIn) => vec![Request::AskWhatGoesIn],
            // MOVING THE OPENING MOVES NOTHING ALREADY IN THE TABLE: every line carries the place
            // it was written with, so what this build already makes keeps on making it.
            Some(job_panel::Action::ShowStep(at)) => self.show_step(session, ctx, at),
            Some(job_panel::Action::OpenAt(place)) => match session.execute("change_build", &json!({ "job": job, "where": place })) {
                Ok(_) => {
                    self.job_page = None;
                    vec![Request::Refresh]
                }
                Err(why) => vec![Request::Say(why.0)],
            },
            // A name and its bases to a line, which is what a supplier's bulk entry takes.
            Some(job_panel::Action::CopyKind(kind)) => {
                let lines: Vec<String> = order.iter().filter(|row| row.kind == kind).map(|row| format!("{}\t{}", row.name, row.sequence)).collect();
                vec![Request::Copy(lines.join("\n"))]
            }
            // The panel's list is a table and has no room for a sequence; the sheet beside it
            // has the width for the bases and the overlaps, and the ways out of Bios.
            Some(job_panel::Action::ShowOrder) => {
                self.editor_on = false;
                self.stage = Stage::Order;
                Vec::new()
            }
            Some(job_panel::Action::ShowFolder(folder)) => vec![Request::ShowFolder(folder)],
            None => Vec::new(),
        });
        out
    }

    /// Works out every child of the job, on a thread of its own.
    ///
    /// `plan_job` reads every parent and runs the method once per child, which on a job of ten
    /// thousand is seconds: done between frames that is the window gone for the duration. It
    /// writes nothing, so a window closed while it runs leaves nothing half-done.
    fn run_job(&mut self, ctx: &Ctx, job: &str, signature: &str) {
        if self.planning.is_some() {
            return;
        }
        let (send, result) = channel();
        let (root, job) = (ctx.root.to_path_buf(), job.to_string());
        self.planning = Some(result);
        self.planned_for = Some(signature.to_string());
        std::thread::spawn(move || {
            let Ok(project) = Project::open(&root) else {
                let _ = send.send(Err("the project could not be opened".to_string()));
                return;
            };
            let session = Session::new(project, Who { actor: Actor::Human, source: "window".into(), session: None });
            let _ = send.send(session.execute("plan_job", &json!({ "job": job })).map_err(|e| e.0));
        });
    }

    /// Writes the job down: every child as a plasmid of its own, with what it was built from, and
    /// the order to place beside them.
    ///
    /// THE ONE STEP HERE THAT IS NOT ARITHMETIC, and the slow one: a child is a file, a journal
    /// entry and a kept version, which is about thirty milliseconds each however fast the
    /// planning was. A thousand children is half a minute, so it goes to a thread like Run and
    /// the page says it is writing.
    fn freeze_job(&mut self, ctx: &Ctx, job: &str) {
        if self.freezing.is_some() || self.planning.is_some() {
            return;
        }
        let (send, result) = channel();
        let (root, job) = (ctx.root.to_path_buf(), job.to_string());
        self.freezing = Some(result);
        std::thread::spawn(move || {
            let Ok(project) = Project::open(&root) else {
                let _ = send.send(Err("the project could not be opened".to_string()));
                return;
            };
            let session = Session::new(project, Who { actor: Actor::Human, source: "window".into(), session: None });
            let _ = send.send(session.execute("freeze_job", &json!({ "job": job })).map_err(|e| e.0));
        });
    }

    /// What to do at the bench with the order that is open, if one is.
    ///
    /// `read_order` reads two sheets off the disk and does arithmetic over them, which is cheap
    /// and happens once per order opened rather than once a frame. A job frozen with ten
    /// thousand children would be ten thousand tubes, so only the first of them are drawn and
    /// the page says how many it left; the sheets in the folder always hold every one.
    fn bench_for(&mut self, session: &Session, job: &str) -> Option<job_panel::Bench> {
        let order = self.bench_on.clone()?;
        if self.bench.as_ref().is_none_or(|(which, _)| which != &order) {
            match session.execute("read_order", &json!({ "job": job, "order": order })) {
                Ok(out) => self.bench = Some((order.clone(), out)),
                Err(e) => {
                    // A frozen order from before the sheets existed has nothing to read: say so
                    // on the page rather than leaving the press looking broken.
                    self.bench = Some((order.clone(), json!({ "reactions": [], "note": e.to_string() })));
                }
            }
        }
        let (_, out) = self.bench.as_ref()?;
        let all = out["reactions"].as_array().cloned().unwrap_or_default();
        let tubes: Vec<job_panel::Tube> = all
            .iter()
            .take(BENCH_TUBES)
            .map(|r| job_panel::Tube {
                name: r["reaction"].as_str().unwrap_or_default().to_string(),
                makes: r["makes"].as_str().unwrap_or_default().to_string(),
                step: r["step"].as_str().unwrap_or_default().to_string(),
                temperature: r["temperature"].as_str().unwrap_or_default().to_string(),
                add: r["add"]
                    .as_array()
                    .map(|adds| {
                        adds.iter()
                            .map(|a| job_panel::Add {
                                piece: a["piece"].as_str().unwrap_or_default().to_string(),
                                bp: a["length"].as_u64().unwrap_or_default() as usize,
                                ng: a["ng"].as_f64().unwrap_or_default(),
                                ul: a["ul"].as_f64(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        Some(job_panel::Bench {
            order,
            more: all.len().saturating_sub(tubes.len()),
            tubes,
            waiting: out["pieces_not_measured"].as_u64().unwrap_or_default() as usize,
        })
    }

    /// Makes a verification whose maps are the plasmids an order wrote, on a thread of its own.
    ///
    /// A map is a copy kept in the verification's folder — a file, a journal entry and a kept
    /// version each, the same thirty milliseconds a child cost to freeze. Nine is nothing; the
    /// job that made ten thousand would be minutes, so it goes off the frame like the other two.
    fn start_verify(&mut self, ctx: &Ctx, order: &str) {
        if self.verifying.is_some() {
            return;
        }
        let (send, result) = channel();
        let (root, order) = (ctx.root.to_path_buf(), order.to_string());
        self.verifying = Some(result);
        std::thread::spawn(move || {
            let Ok(project) = Project::open(&root) else {
                let _ = send.send(Err("the project could not be opened".to_string()));
                return;
            };
            let session = Session::new(project, Who { actor: Actor::Human, source: "window".into(), session: None });
            let _ = send.send(session.execute("verify_order", &json!({ "order": order })).map_err(|e| e.0));
        });
    }

    /// Takes the verification when the thread has made it, and goes there.
    fn take_verified(&mut self) -> Vec<Request> {
        let Some(result) = &self.verifying else {
            return Vec::new();
        };
        match result.try_recv() {
            Ok(Ok(out)) => {
                self.verifying = None;
                let Some(folder) = out["created"].as_str() else {
                    return vec![Request::Say("the verification was made but did not say where".into())];
                };
                // The maps it copied are plasmids in the project now, so the listing is stale.
                vec![Request::Refresh, Request::GoVerify(folder.to_string())]
            }
            Ok(Err(why)) => {
                self.note = Some(why.clone());
                self.verifying = None;
                vec![Request::Say(why)]
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => Vec::new(),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.verifying = None;
                vec![Request::Say("the verification stopped without saying why".into())]
            }
        }
    }

    /// Takes the frozen order when the thread has written it.
    fn take_frozen(&mut self) -> Vec<Request> {
        let Some(result) = &self.freezing else {
            return Vec::new();
        };
        match result.try_recv() {
            Ok(Ok(out)) => {
                self.frozen = out["order"].as_str().map(str::to_string);
                self.freezing = None;
                // GO AND STAND IN FRONT OF WHAT WAS JUST WRITTEN. Freezing is the one step here
                // that spends money, and it used to leave you exactly where you were with the
                // button still armed — so the list of what to buy, which is the whole point of
                // having pressed it, was somewhere below the fold.
                self.editor_on = false;
                self.stage = Stage::Order;
                self.bench_on = self.frozen.clone();
                // The plasmids it wrote are in the project now.
                vec![Request::Refresh]
            }
            Ok(Err(why)) => {
                self.note = Some(why.clone());
                self.freezing = None;
                vec![Request::Say(why)]
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => Vec::new(),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.freezing = None;
                Vec::new()
            }
        }
    }

    /// Takes the plan when the thread has one.
    fn take_plan(&mut self) {
        let Some(result) = &self.planning else {
            return;
        };
        match result.try_recv() {
            Ok(Ok(plan)) => {
                self.plan = Some(plan);
                self.planning = None;
            }
            Ok(Err(why)) => {
                self.note = Some(why);
                self.planning = None;
                self.planned_for = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.planning = None;
                self.planned_for = None;
            }
        }
    }

    /// The plasmid a child became, once the job has been written down: the one of that name
    /// inside the order that was frozen, and not another of the same name elsewhere.
    fn made(&self, ctx: &Ctx, child: &str) -> Option<String> {
        // EVERY ORDER THIS JOB HAS, and not only one frozen in this window. The DNA takes a
        // fortnight to arrive and the window will have been shut a dozen times by then; asking
        // only what this session did would say a plasmid on disk had never been made.
        let mut orders: Vec<String> = self.job_page.as_ref().map(|page| orders_of(page).into_iter().map(|o| o.folder).collect()).unwrap_or_default();
        orders.extend(self.frozen.clone());
        orders.iter().find_map(|order| {
            let within = format!("{order}/plasmids/");
            ctx.listing.iter().map(|l| crate::label(&l.path)).find(|path| path.starts_with(&within) && path.rsplit('/').next() == Some(child))
        })
    }

    /// A method's own title and sentence, from its `about()`. Asked once and kept: it compiles the
    /// method to ask it.
    pub(crate) fn method_words(&mut self, session: &Session, method: &str) -> (String, String) {
        let Ok(said) = session.execute("list_methods", &json!({ "method": method })) else {
            return (method.to_string(), String::new());
        };
        let title = said["reads_as"]["title"].as_str().unwrap_or(method).to_string();
        let about = said["reads_as"]["about"].as_str().unwrap_or_default().to_string();
        (title, about)
    }

    /// The folder's page: what is on disk about this build, and the verbs on it.
    fn folder(&mut self, ui: &mut Ui, rect: Rect, session: &Session) -> Vec<Request> {
        let Some(folder) = self.open_folder.clone() else {
            return Vec::new();
        };
        if self.page.is_none() {
            match session.execute("read_build_folder", &json!({ "folder": folder })) {
                Ok(page) => {
                    self.page_products = page["designs"]
                        .as_array()
                        .map(|rows| {
                            rows.iter()
                                .map(|d| {
                                    let id = d["plasmid"].as_str().and_then(bios_project::ConstructId::parse)?;
                                    session.project().read(&id).ok().map(|loaded| loaded.construct)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.page = Some(page);
                }
                Err(why) => {
                    self.open_folder = None;
                    return vec![Request::Say(why.0)];
                }
            }
        }
        let Some(page) = self.page.clone() else {
            return Vec::new();
        };
        let designs: Vec<DesignRow> = page["designs"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .enumerate()
                    .map(|(i, d)| DesignRow {
                        product: self.page_products.get(i).and_then(Option::as_ref),
                        name: d["name"].as_str().unwrap_or_default().to_string(),
                        bp: d["length"].as_u64().unwrap_or_default() as usize,
                        recipe: d["recipe"]
                            .as_array()
                            .map(|ns| ns.iter().filter_map(|n| n.as_u64().map(|n| n as usize)).collect())
                            .unwrap_or_default(),
                        warnings: d["warnings"].as_array().map(Vec::len).unwrap_or_default(),
                        note: d["note"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pieces: Vec<PieceRow> = page["to_order"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|p| PieceRow {
                        n: p["n"].as_u64().unwrap_or_default() as usize,
                        name: p["name"].as_str().unwrap_or_default().to_string(),
                        length: p["length"].as_u64().unwrap_or_default() as usize,
                        sequence: p["sequence"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let clipped: Vec<String> =
            page["cut_clips"].as_array().map(|xs| xs.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let backbone = page["backbone"].as_str().map(|name| (name, page["backbone_length"].as_u64().unwrap_or_default() as usize));
        let digest = page["digest"].as_object().and_then(|d| Some((d.get("comes_out")?.as_u64()? as usize, d.get("stays")?.as_u64()? as usize)));
        let model = folder_page::Model {
            folder: &folder,
            backbone,
            opening: page["opening"].as_str().unwrap_or_default(),
            digest,
            clipped: &clipped,
            designs: &designs,
            pieces: &pieces,
            confirming: self.confirming.as_deref(),
            note: self.note.as_deref(),
        };
        let action = folder_page::show(ui, rect, &model);
        self.folder_act(action, session, &folder, &pieces)
    }

    fn folder_act(&mut self, action: Option<folder_page::Action>, session: &Session, folder: &str, pieces: &[PieceRow]) -> Vec<Request> {
        let Some(page) = self.page.clone() else {
            return Vec::new();
        };
        match action {
            Some(folder_page::Action::OpenBackbone) | Some(folder_page::Action::BuildMore) => {
                // BUILD MORE GOES INTO THE SAME BACKBONE, opened the same way: the folder's copy
                // is opened and the cut it uses comes back with it.
                let backbone = page["backbone"].as_str().unwrap_or_default().to_string();
                self.backbone_changed();
                self.console = true;
                vec![Request::Open(backbone)]
            }
            Some(folder_page::Action::OpenDesign(name)) => {
                self.open_folder = None;
                self.page = None;
                self.page_products.clear();
                vec![Request::Open(format!("{folder}/{name}"))]
            }
            Some(folder_page::Action::ConfirmDrop(name)) => {
                self.confirming = Some(name);
                Vec::new()
            }
            Some(folder_page::Action::KeepDesign) => {
                self.confirming = None;
                Vec::new()
            }
            Some(folder_page::Action::DropDesign(name)) => {
                self.confirming = None;
                match session.execute("drop_design", &json!({ "folder": folder, "name": name })) {
                    Ok(_) => {
                        self.page = None;
                        self.page_products.clear();
                        vec![Request::Refresh]
                    }
                    Err(why) => vec![Request::Say(why.0)],
                }
            }
            Some(folder_page::Action::CopyOrder) => match session.execute("build_order_table", &json!({ "folder": folder })) {
                Ok(out) => vec![Request::Copy(out["text"].as_str().unwrap_or_default().to_string())],
                Err(why) => vec![Request::Say(why.0)],
            },
            Some(folder_page::Action::SaveOrder) => {
                // Beside the project, under the folder's own name: an order sheet is something you
                // take somewhere, so it is written where it can be found again.
                let file = self.order_to.join(format!("{folder} order.xlsx"));
                let params = json!({ "folder": folder, "file": file.display().to_string(), "overwrite": true });
                match session.execute("build_order_table", &params) {
                    Ok(_) => vec![Request::Say(format!("{} pieces written to {}", pieces.len(), file.display()))],
                    Err(why) => vec![Request::Say(why.0)],
                }
            }
            None => Vec::new(),
        }
    }
}

/// What `design_builds` said about one insert, as a row.
/// What leaves the parent: the stretch the map washes and the rows grey.
///
/// READ FROM `opening.removes`, NOT from `keeps`. `keeps` only ever holds pieces that were CUT
/// out, so for a backbone amplified along its parent — which is every Gibson opened at a span or
/// a point, and the commonest build there is — it is empty, `leaves` answered `None`, and the
/// opening was never drawn at all. Nothing said so: the insert's band still appeared, over a
/// parent with no mark on it, which reads as a bar stuck on an untouched plasmid.
///
/// `removes` is 1-based inclusive and may run through the origin; the wash is 0-based half-open
/// `[up, down)`, which is the one base of difference at each end. An empty `removes` is a real
/// answer: a backbone amplified outward from a point loses nothing and must wash nothing.
fn leaves(child: &Value, length: i64) -> Option<(i64, i64)> {
    let gone = child["opening"]["removes"].as_array()?.first()?;
    let (from, to) = (gone["from"].as_i64()?, gone["to"].as_i64()?);
    let up = (from - 1).rem_euclid(length);
    let down = to % length;
    (up != down).then_some((up, down))
}

/// THE INSERT STANDING OVER THE OPENING IT GOES INTO, drawn on the parent (Max, 2026-11-28: "the
/// parent backbone and the inserts painted as bands above … you can see them, zoom in, see
/// temperature or the overlap sequence highlighted").
///
/// Two facts from the plan meet here. The ring says where each piece lands ON THE CHILD, and
/// `from_parent` says where the parent's own piece sat ON THE PARENT — which is the opening, read
/// from the other side. Between them the band's own coordinates follow: 0 is the first base after
/// the parent's piece ends, and a piece reaching back over backbone that STAYS has a negative
/// start. That is the homology arm, it is drawn lying over DNA that is not going anywhere, and it
/// is the whole of what makes the method make sense at a glance.
///
/// The ring begins at the parent's own piece, so the rest of it is what goes in. One band per
/// child, never per job: each child is its own plasmid, and summing them would scale the band to
/// the total of every row while its segments spanned one.
fn band_of(child: &Value, parent_len: i64) -> Option<OuterBand> {
    if parent_len <= 0 {
        return None;
    }
    let sat = &child["from_parent"];
    let (sat_from, sat_to) = (sat["from"].as_i64()?, sat["to"].as_i64()?);
    let ring = child["assembly"].as_array()?;
    let (kept, going_in) = ring.split_first()?;
    if going_in.is_empty() {
        return None;
    }
    let child_len = child["length"].as_i64().filter(|l| *l > 0)?;
    let insert_bp = child_len - kept["lands"].as_i64()?;
    let kept_end = kept["to"].as_i64()?;
    // Child coordinates to band coordinates. Past the insert's far end means it has wrapped back
    // onto backbone that stays, which the band reads as a negative offset.
    let along = |x: i64| {
        let d = (x - kept_end - 1).rem_euclid(child_len);
        if d > insert_bp { d - child_len } else { d }
    };
    let segments: Vec<BandSegment> = going_in
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let from_bp = along(piece["from"].as_i64().unwrap_or(1));
            BandSegment {
                name: format!("{} {}", piece["piece"].as_str().unwrap_or_default(), piece["name"].as_str().unwrap_or_default()),
                from_bp,
                to_bp: from_bp + piece["lands"].as_i64().unwrap_or_default(),
                // ONE COLOUR PER PIECE ACROSS BOTH PICTURES: the ring under the child list and the
                // band on the parent's map are the same pieces, and the eye should not have to be
                // told so. The parent's own piece holds the first hue, as it does in the legend.
                color: hex_of(console::frag_color(i + 1)),
                tier: Some(i % 2),
            }
        })
        .collect();
    let seams = child["seams"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, seam)| Some(BandSeam { at_bp: along(seam["from"].as_i64()?), tm: seam["tm"].as_f64()?, label: format!("{}", i + 1) }))
        .collect();
    Some(OuterBand {
        // The opening is what the parent's own piece is NOT: it starts where that piece ends and
        // runs to where it begins again. Equal when nothing is removed, which is a point.
        up: sat_to.rem_euclid(parent_len),
        down: (sat_from - 1).rem_euclid(parent_len),
        left_arm_bp: segments.first().map_or(0, |s| (-s.from_bp).max(0)),
        right_arm_bp: segments.last().map_or(0, |s| (s.to_bp - insert_bp).max(0)),
        insert_bp,
        color: hex_of(theme::TOKENS.color.insert),
        arm_color: Some(hex_of(theme::TOKENS.color.arm)),
        label: None,
        segments,
        seams,
    })
}

/// WHERE THE JUNCTIONS LAND ON THE PARENT, for the letters rather than the ring.
///
/// Only the two outer ones touch the parent at all: a junction between two inserted pieces is in
/// DNA this construct has never had, and drawing it here would put it on bases it has nothing to
/// do with. The two that do are the homology arms, lying over backbone that STAYS — which is why
/// the band draws them outside its own body, and why they can be shown on the sequence.
///
/// Nothing at all for a method that joins without sharing bases: a blunt ligation has a junction
/// and no overlap, and an empty ribbon would be a claim about bases that are not shared.
fn joins_of(band: &OuterBand, parent_len: i64) -> Vec<bios_ui::rows::Join> {
    if parent_len <= 0 {
        return Vec::new();
    }
    let at = |from: i64, to: i64, tm: Option<f64>| bios_ui::rows::Join {
        start: from.rem_euclid(parent_len) as usize,
        end: to.rem_euclid(parent_len) as usize,
        tm,
    };
    let mut out = Vec::new();
    // The ring starts at the parent's own piece, so the first seam is the one at the upstream cut
    // and the last is the one that closes back onto it.
    if band.left_arm_bp > 0 {
        out.push(at(band.up - band.left_arm_bp, band.up - 1, band.seams.first().map(|s| s.tm)));
    }
    if band.right_arm_bp > 0 {
        out.push(at(band.down, band.down + band.right_arm_bp - 1, band.seams.last().map(|s| s.tm)));
    }
    out
}

/// The orders this job has already been frozen into, as `read_job` reports them.
///
/// These come off the folders on disk and not out of this window's memory, which is the whole
/// point of them: the DNA takes two weeks to arrive and the window will have been shut a dozen
/// times by then.
fn orders_of(page: &Value) -> Vec<job_panel::Ordered> {
    page["frozen"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let folder = row["order"].as_str()?.to_string();
                    Some(job_panel::Ordered {
                        label: folder.rsplit('/').next().unwrap_or(&folder).to_string(),
                        children: row["children"].as_u64().unwrap_or_default() as usize,
                        stale: row["stale"].as_bool().unwrap_or_default(),
                        // One edited parent is one line to read, however many of the order's
                        // children were built on it: the answer names the parent once per child,
                        // and "rolling circle, rolling circle, rolling circle" says nothing more
                        // than "rolling circle".
                        changed: row["changed"]
                            .as_array()
                            .map(|c| {
                                let mut seen = std::collections::HashSet::new();
                                c.iter()
                                    .filter_map(|w| w["parent"].as_str().or_else(|| w.as_str()))
                                    .filter(|name| seen.insert(*name))
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        folder,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a plan was worked out from: the lines that make something, and what each one makes from.
/// Anything else having changed, a plan is a list that no longer matches its inputs.
fn job_signature(page: &Value) -> String {
    format!("{}|{}", page["lines"], page["makes"])
}

/// What the whole job came to: the numbers that collapse, which is what Run is for.
fn tally_of(plan: &Value) -> job_panel::Tally {
    let children = plan["children"].as_array().cloned().unwrap_or_default();
    let planned = children.iter().filter(|c| c["planned"] == json!(true)).count();
    let checked = children.iter().filter(|c| c["checked"] == json!(true)).count();
    let refused = children.iter().filter(|c| c["planned"] != json!(true)).count();
    job_panel::Tally {
        children: children.len(),
        checked,
        // Planned, but something about it wants a person: a warning, or a check that did not pass.
        need_you: planned - checked,
        refused,
        to_buy: plan["to_order"].as_array().map_or(0, Vec::len),
    }
}

/// The oligos one child is made with, by name and bases: what to hold against its parent so the
/// primers that open it can be seen sitting on it.
fn oligos_of(plan: &Value, child: &str) -> Vec<(String, String)> {
    let numbers: Vec<u64> = plan["recipes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["child"].as_str() == Some(child))
        .and_then(|r| r["pieces"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    plan["to_order"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["kind"].as_str() == Some("oligo"))
        .filter(|p| p["n"].as_u64().is_some_and(|n| numbers.contains(&n)))
        .filter_map(|p| Some((p["name"].as_str()?.to_string(), p["sequence"].as_str()?.to_string())))
        .collect()
}

/// What to buy, each distinct thing once, in the order's own numbering — grouped by kind, so the
/// oligos stand together and the pieces a supplier makes stand together.
fn order_of(plan: &Value) -> Vec<job_panel::OrderRow> {
    let mut rows: Vec<job_panel::OrderRow> = plan["to_order"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| job_panel::OrderRow {
            n: p["n"].as_u64().unwrap_or_default() as usize,
            kind: p["kind"].as_str().unwrap_or("piece").to_string(),
            name: p["name"].as_str().unwrap_or_default().to_string(),
            bp: p["length"].as_u64().unwrap_or_default() as usize,
            note: p["notes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" · "),
            sequence: p["sequence"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    // By kind, and by the order's own number within a kind: the number on the sheet is the number
    // on the tube, so it must never be sorted away.
    rows.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.n.cmp(&b.n)));
    rows
}

/// Every child the job would make, in the table's own order. `made` says which of them have been
/// written down already, so that those can offer the plasmid itself as well as the plan for it.
fn children_of(plan: &Value, made: &dyn Fn(&str) -> bool) -> Vec<Planned> {
    plan["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let name = c["name"].as_str().unwrap_or_default().to_string();
            // A child the method refused has no length: it was never planned, so `0 bp` beside
            // its name would be a measurement of something that does not exist.
            Planned {
                bp: c["length"].as_u64().map(|bp| bp as usize),
                ok: c["checked"] == json!(true),
                refused: !c["refused"].as_array().is_none_or(Vec::is_empty),
                made: made(&name),
                name,
            }
        })
        .collect()
}

/// One child as Run worked it out, for Build's own column.
struct Planned {
    name: String,
    /// How long it comes out; `None` where the method refused to plan it.
    bp: Option<usize>,
    /// Everything that could be checked about it passed.
    ok: bool,
    /// The method would not plan it at all, which is neither sound nor merely unchecked.
    refused: bool,
    /// It has been written down and is a plasmid of its own now.
    made: bool,
}

/// One child in full: its junctions, and what the order numbers it is made of.
fn chosen_child(plan: &Value, name: &str) -> Option<job_panel::Chosen> {
    let child = plan["children"].as_array()?.iter().find(|c| c["name"].as_str() == Some(name))?;
    let seams = child["seams"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| job_panel::Seam {
            bp: s["bp"].as_u64().unwrap_or_default() as usize,
            tm: s["tm"].as_f64(),
            unambiguous: s["unambiguous"].as_bool(),
            reads: s["reads"].as_str().unwrap_or_default().to_string(),
            from: s["from"].as_i64().unwrap_or_default(),
            to: s["to"].as_i64().unwrap_or_default(),
        })
        .collect();
    // THE RING, as the plan reports it. The picture works nothing out: the places, the lengths and
    // the names are the command's own answer, so what is drawn is what an agent reading the same
    // job is told.
    let parts = child["assembly"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| job_panel::Part {
            piece: p["piece"].as_str().unwrap_or_default().to_string(),
            name: p["name"].as_str().unwrap_or_default().to_string(),
            lands: p["lands"].as_u64().unwrap_or_default() as usize,
            from: p["from"].as_i64().unwrap_or_default(),
            to: p["to"].as_i64().unwrap_or_default(),
            bought: p["bought"] == json!(true),
            what: p["what"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    // The recipe is the order's own numbers, so what is read here is what is on the sheet.
    let pieces = plan["recipes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["child"].as_str() == Some(name))
        .and_then(|r| r["pieces"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|n| {
            let n = n.as_u64()?;
            let row = plan["to_order"].as_array()?.iter().find(|p| p["n"].as_u64() == Some(n))?;
            Some(format!("{n} {}", row["name"].as_str().unwrap_or_default()))
        })
        .collect();
    Some(job_panel::Chosen {
        name: name.to_string(),
        made: false,
        bp: child["length"].as_u64().map(|bp| bp as usize),
        checked: child["checked"] == json!(true),
        refused: child["refused"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).map(str::to_string).collect(),
        seams,
        pieces,
        parts,
    })
}

/// The children that need a person, worst first: refused before merely warned. These are what Run
/// lands you on, because the rest is a count.
fn trouble_in(plan: &Value) -> Vec<job_panel::Trouble> {
    let mut out = Vec::new();
    for child in plan["children"].as_array().into_iter().flatten() {
        let name = child["name"].as_str().unwrap_or_default().to_string();
        let refused: Vec<&str> = child["refused"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let warnings: Vec<&str> = child["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let stopped = child["planned"] != json!(true);
        let says = if !refused.is_empty() {
            refused.join(" · ")
        } else if !warnings.is_empty() {
            warnings.join(" · ")
        } else if child["checked"] != json!(true) {
            child["rebuild_note"].as_str().unwrap_or("something about it could not be checked").to_string()
        } else {
            continue;
        };
        out.push(job_panel::Trouble { name, says, stopped });
    }
    out.sort_by_key(|t| !t.stopped);
    out
}

/// The distinct things `pick` finds across the rows, each with how many rows named it, in the
/// order they first appear — which is the table's own order, so the page reads as the file does.
fn counted(rows: &[Value], pick: impl Fn(&Value) -> Option<String>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for found in rows.iter().filter_map(pick) {
        match out.iter_mut().find(|(name, _)| *name == found) {
            Some((_, n)) => *n += 1,
            None => out.push((found, 1)),
        }
    }
    out
}

/// The distinct parents or inserts across the rows, as rows to press. `by_lines` says what the
/// note on the right is: how many children this parent makes, or how long this insert is.
///
/// A name is matched back to a plasmid in the project so that pressing it opens that plasmid.
/// Bases written into the table itself match nothing, and are a row that does not open.
fn named(rows: &[Value], ctx: &Ctx, pick: impl Fn(&Value) -> Option<String>, by_lines: bool) -> Vec<job_panel::Named> {
    counted(rows, pick)
        .into_iter()
        .map(|(name, lines)| {
            let found = ctx.listing.iter().find(|l| l.name == name);
            let note = if by_lines {
                // CHILDREN, NOT LINES. These are counted off the resolved children, and one line
                // naming a list of inserts makes several of them.
                if lines == 1 { "1 child".to_string() } else { format!("{lines} children") }
            } else {
                // BASES TYPED INTO THE TABLE ARE MEASURED, NOT COUNTED AS A NAME. The planner
                // puts the length of every insert on the row; a long one is listed under a label
                // ("40 bp"), and counting the letters of that label called it 5 bp.
                let bp = found.map(|l| l.length).or_else(|| measured(rows, &name)).unwrap_or(name.len());
                format!("{bp} bp")
            };
            let path = found.map(|l| crate::label(&l.path)).unwrap_or_default();
            job_panel::Named { name, path, note }
        })
        .collect()
}

/// How long an insert is, as the row that names it says. `read_job` measures every insert it
/// resolved, which is the only place the length of bases written into the table is known.
fn measured(rows: &[Value], name: &str) -> Option<usize> {
    rows.iter()
        .filter_map(|r| r["inserts"].as_array())
        .flatten()
        .find(|i| i["name"].as_str() == Some(name))
        .and_then(|i| i["length"].as_u64())
        .map(|bp| bp as usize)
}

fn read_design(value: &Value) -> Designed {
    if let Some(why) = value["could_not_design"].as_str() {
        return Designed { chip: why.to_string(), warn: true, ..Designed::default() };
    }
    let order = value["order"].as_array().cloned().unwrap_or_default();
    let pieces: Vec<usize> = order.iter().map(|p| p["length"].as_u64().unwrap_or_default() as usize).collect();
    let warnings = value["warnings"].as_array().map(Vec::len).unwrap_or_default();
    let chip = {
        let n = pieces.len();
        let mut said = format!("{n} {}", if n == 1 { "piece" } else { "pieces" });
        if warnings > 0 {
            said.push_str(&format!(" · {warnings} warning{}", if warnings == 1 { "" } else { "s" }));
        }
        said
    };
    // WHAT A DESIGN COSTS TO ORDER, in one line: the pieces, and the temperatures their overlaps
    // melt at. These are the numbers a person checks before spending money.
    let tms: Vec<f64> = value["overlaps"].as_array().map(|xs| xs.iter().filter_map(|j| j["tm"].as_f64()).collect()).unwrap_or_default();
    let sizes: Vec<String> = pieces.iter().map(usize::to_string).collect();
    let mut order_line = format!("{} bp", sizes.join(" · "));
    if let (Some(lo), Some(hi)) = (tms.iter().cloned().reduce(f64::min), tms.iter().cloned().reduce(f64::max)) {
        order_line.push_str(&if hi - lo < 0.5 { format!(" · at {lo:.0} °C") } else { format!(" · at {lo:.0}–{hi:.0} °C") });
    }
    let fasta: Vec<String> =
        order.iter().map(|p| format!(">{}\n{}", p["name"].as_str().unwrap_or_default(), p["sequence"].as_str().unwrap_or_default())).collect();
    let arms = (value["arms"]["left"].as_i64().unwrap_or_default(), value["arms"]["right"].as_i64().unwrap_or_default());
    let spans: Vec<(String, i64, i64)> = order
        .iter()
        .map(|p| (p["name"].as_str().unwrap_or_default().to_string(), p["start"].as_i64().unwrap_or_default(), p["end"].as_i64().unwrap_or_default()))
        .collect();
    // The insert is what the pieces hold between the two arms.
    let laid = spans.iter().map(|(_, _, end)| *end).max().unwrap_or_default();
    let insert_bp = (laid - arms.0 - arms.1).max(0);
    // EVERY JUNCTION, PLACED BY DISTANCE ALONG THE INSERT — which puts the two outer homology arms
    // at 0 and at the end, with no special case. A piece split into several eBlocks adds its own
    // seams where each piece after the first begins.
    let mut seams: Vec<(i64, f64, String)> = Vec::new();
    for j in value["overlaps"].as_array().cloned().unwrap_or_default() {
        let tm = j["tm"].as_f64().unwrap_or_default();
        let at = match j["kind"].as_str() {
            Some("plasmid to insert") => 0,
            Some("insert to plasmid") => insert_bp,
            // An insert-to-insert junction begins where the piece after it begins.
            _ => spans.get(seams.len()).map_or(0, |(_, start, _)| start - arms.0),
        };
        seams.push((at, tm, j["between"].as_str().unwrap_or_default().to_string()));
    }
    for (i, (name, start, _)) in spans.iter().enumerate().skip(1) {
        let at = start - arms.0;
        if !seams.iter().any(|(there, _, _)| *there == at) {
            let tm = value["overlaps"][i]["tm"].as_f64().unwrap_or_default();
            seams.push((at, tm, format!("to {name}")));
        }
    }
    seams.sort_by_key(|(at, _, _)| *at);
    // A feature the CUT clips is one fact about the cut, said once on the folder's page; it is
    // not a problem on every row, which is how summing it read as nine problems in the web.
    Designed { pieces, chip, warn: warnings > 0, order_line, fasta: fasta.join("\n"), ok: true, arms, spans, seams, insert_bp }
}

/// A colour as the band records it. `bios-layout` is numbers only and knows no palette, so a band
/// carries its colours as text and the map turns them back.
fn hex_of(color: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// The product as the map draws it, from what `design_builds` reported.
fn read_product(value: &Value, name: &str) -> Option<Construct> {
    let sequence = value["sequence"].as_str()?.to_string();
    let features = value["features"]
        .as_array()?
        .iter()
        .filter_map(|f| {
            // 1-based and inclusive on the wire, as a person counts them; 0-based in the model.
            let start = usize::try_from(f["start"].as_i64()?.max(1) - 1).ok()?;
            let end = usize::try_from(f["end"].as_i64()?.max(1) - 1).ok()?;
            Some(bios_core::Feature {
                name: f["name"].as_str().unwrap_or_default().to_string(),
                kind: f["type"].as_str().unwrap_or("misc_feature").to_string(),
                start,
                end,
                strand: if f["strand"].as_str() == Some("reverse") { bios_core::Strand::Reverse } else { bios_core::Strand::Forward },
                segments: vec![bios_core::Segment::new(start, end)],
                // What a join is, which enzyme left it and which two pieces it holds together is
                // all in here. A product drawn without the notes draws grey bars with nothing to
                // read on them.
                notes: f["notes"]
                    .as_object()
                    .map(|keys| {
                        keys.iter()
                            .map(|(key, values)| {
                                let values = values.as_array().map(Vec::as_slice).unwrap_or_default();
                                (key.clone(), values.iter().filter_map(|v| v.as_str()).map(str::to_string).collect())
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                start_fuzzy: None,
                end_fuzzy: None,
                location_operator: None,
                location_unsupported: None,
            })
        })
        .collect();
    Some(Construct { name: name.to_string(), circular: value["circular"].as_bool().unwrap_or(true), sequence, features, ..Construct::default() })
}

/// Build's page with no build open, and the one a project with no builds lands on: what a build
/// is, in a sentence, and one button to start (the v1 redesign's "Build with nothing in it yet").
/// It used to be one muted line in the middle of an empty cell, which told you to press a button
/// somewhere else.
fn nothing_open(ui: &mut Ui, rect: Rect) -> Vec<Request> {
    if bios_ui::build_front::show(ui, rect) { vec![Request::NewBuild] } else { Vec::new() }
}
