//! A job folder's page, in the Build panel: what is going in, and what it would make.
//!
//! Native only (Max, 2026-11-27). The web app's Build is one backbone and a list of inserts pasted
//! into it; a job folder is a table — a parent, a place and an insert on every line, any of which
//! may stand for several — so what a reader needs first is not a map but an answer to "did it
//! understand me": these parents, these inserts, opened here, this many children.
//!
//! EVERYTHING HERE IS WHAT `read_job` SAID. The page holds no opinion of its own and works nothing
//! out: the counts, the openings as the person wrote them and the lines that would not read with
//! their reasons all come from the command, so an agent reading the same job sees what this does.
//!
//! Pressing a parent or an insert opens it in the editor beside this panel. That is the whole
//! point of the panel standing where it does: checking one costs you nothing, because the page you
//! were reading does not move.

use egui::{Align2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::primitives::{Button, Material, Tone, on_baseline};
use crate::theme::{self, Weight};
use crate::{build_stage, side_panel};

/// A parent or an insert, as a row.
pub struct Named {
    /// What it is called, and what a press on it opens.
    pub name: String,
    /// The path to open, as a listing shows it. Empty for bases written into the table itself,
    /// which are nothing to open.
    pub path: String,
    /// What it says on the right: a length, or how many children it makes.
    pub note: String,
}

/// A line that would not resolve, and why.
pub struct Unread {
    pub line: usize,
    pub name: String,
    pub why: String,
}

/// How far the job has got. Nothing is spent until the last of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing has been worked out.
    Proposed,
    /// Being worked out now.
    Running,
    /// Worked out, and the inputs have not moved since.
    Computed,
    /// Worked out, and then the table or a parent changed. The list no longer matches its inputs.
    Stale,
    /// Being written down now.
    Freezing,
    /// Written down: real plasmids with lineage, and an order you may spend money against.
    Built,
}

/// One thing to buy, as the order numbers it.
pub struct OrderRow {
    pub n: usize,
    /// The method's own word for it — "oligo", "fragment", "part with Type IIS tails".
    pub kind: String,
    pub name: String,
    pub bp: usize,
    /// What wants looking at before it is ordered, such as a fragment shorter than a supplier
    /// will make. Said here, where the money is about to be spent, and not only back in the plan.
    pub note: String,
    pub sequence: String,
}

/// What a whole job came to. These are the numbers that collapse: ten thousand children are
/// perhaps twenty things to buy, and that is what Run is for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub children: usize,
    pub checked: usize,
    pub need_you: usize,
    pub refused: usize,
    pub to_buy: usize,
}

/// One junction of a child: what a reader believes it by.
pub struct Seam {
    pub bp: usize,
    pub tm: Option<f64>,
    /// These bases land in one place only. An overlap that anneals twice puts the pieces together
    /// in the wrong order, and nothing on the order form would show it.
    ///
    /// `None` where the junction is too short for the question to mean anything — a four-base
    /// sticky end is found all over any plasmid — so the page says nothing rather than crying
    /// fault at arithmetic.
    pub unambiguous: Option<bool>,
    pub reads: String,
    /// Where it lands on the child, 1-based inclusive, `from > to` running through the origin.
    pub from: i64,
    pub to: i64,
}

/// One piece of an assembly, where it lands on what it makes.
pub struct Part {
    /// What the order form calls it: its number, or an `m` tag for a piece nobody buys.
    pub piece: String,
    pub name: String,
    /// What LANDS on the child, which is not always what is ordered: a Golden Gate part is bought
    /// with its sites on and arrives without them.
    pub lands: usize,
    pub from: i64,
    pub to: i64,
    pub bought: bool,
    /// How it is got, in the method's own words: "fragment", "cut from pUC19", "amplified off …".
    pub what: String,
}

/// The child being looked at.
pub struct Chosen {
    pub name: String,
    /// How long it comes out. `None` where the method refused it: it has no length because there
    /// is no plan for it.
    pub bp: Option<usize>,
    pub checked: bool,
    /// Why the method would not plan it, where it would not. A refusal is the whole of what there
    /// is to say about that child.
    pub refused: Vec<String>,
    /// It has been written down and is a plasmid of its own now, so there is something to open
    /// besides the plan for it.
    pub made: bool,
    pub seams: Vec<Seam>,
    /// What to make it from, as the order numbers it.
    pub pieces: Vec<String>,
    /// The ring, in the order the pieces go round it.
    pub parts: Vec<Part>,
}

/// An order this job has already been frozen into.
///
/// THE TWO-WEEK HOLE (Max, 2026-11-27): "the build folder has to still make sense cold, to
/// someone who has forgotten the details". While the DNA is in the post the window may be closed
/// and opened a dozen times, and a job that said only PROPOSED would be inviting you to order it
/// again. The order is on disk and the page says so whether or not anything has been run since.
pub struct Ordered {
    /// The folder, as `read_job` names it.
    pub folder: String,
    /// Its own last name, which is what the person called it: "27 Nov order 1".
    pub label: String,
    pub children: usize,
    /// A parent has been edited since this was frozen. The order stays true — it recorded what it
    /// was built from — so this says the LIVE job has diverged from it, not that it is wrong.
    pub stale: bool,
    /// The parents that changed, by name.
    pub changed: Vec<String>,
}

/// One thing going into one tube, and how much of it.
pub struct Add {
    /// Its label and name, as the two bench sheets agree on it: an order number for a thing
    /// bought, an m-tag for one you make.
    pub piece: String,
    pub bp: usize,
    pub ng: f64,
    /// `None` until somebody has written what it came back at into `arrived.csv`. The mass is
    /// known either way — only the volume waits on a measurement.
    pub ul: Option<f64>,
}

/// One tube at the bench: what it makes, what goes in it, and at what temperature.
pub struct Tube {
    pub name: String,
    pub makes: String,
    pub step: String,
    pub temperature: String,
    pub add: Vec<Add>,
}

/// What to do at the bench with one frozen order, once the DNA is on it.
pub struct Bench {
    pub order: String,
    pub tubes: Vec<Tube>,
    /// Tubes past the ones drawn. A thousand children is a plate map and not a list, which is a
    /// later question; the sheets in the folder always hold every one.
    pub more: usize,
    /// Pieces nobody has measured yet.
    pub waiting: usize,
}

/// A child that wants a person.
pub struct Trouble {
    pub name: String,
    pub says: String,
    /// It could not be planned at all, rather than planned with something to look at.
    pub stopped: bool,
}

/// What the page is drawn from. Every field is a `read_job` answer.
pub struct Model<'a> {
    /// The folder, as `list_jobs` names it; "." is the project's own root.
    pub job: &'a str,
    /// The method's own title, from its `about()`. Its sentence is on the stage beside the panel,
    /// where the build lands, and is not said here as well.
    pub title: &'a str,
    /// Where the method came from, as `read_job` says it ("the table's method column").
    pub method_from: &'a str,
    pub parents: &'a [Named],
    pub inserts: &'a [Named],
    /// The distinct `where` cells, as written, and how many children each stands on. Not lines:
    /// one line naming a list of inserts opens the same place for every one of them.
    pub openings: &'a [(String, usize)],
    /// OTHER WAYS THIS PARENT COULD BE OPENED, one at a time (Max: "it is cutting here with this
    /// enzyme, you shift through, see that"). Every pair of enzymes that leaves a usable
    /// backbone, each with what it would cost the parent's own annotation. Empty until a parent
    /// is open, since they are a question about one plasmid.
    pub other: Option<Other<'a>>,
    /// What the build itself opens and where, off the folder's own record: what a line added
    /// from now on will use. `None` for a table somebody wrote by hand, which says it per line.
    pub opens: Option<&'a str>,
    pub opens_at: Option<&'a str>,
    /// Where the caret or the selection is in the plasmid in front, written as a table writes
    /// it, when that plasmid is this build's parent. The offer to move the opening, and the only
    /// way the page has of knowing a place somebody has actually pointed at.
    pub caret_at: Option<&'a str>,
    /// Lines in the table, and children those lines make.
    pub lines: usize,
    pub makes: usize,
    pub unread: &'a [Unread],
    pub state: State,
    /// What Run worked out, once it has.
    pub tally: Option<Tally>,
    /// The children that want a person, worst first. Empty before Run.
    pub trouble: &'a [Trouble],
    /// The child being looked at, with its junctions. The list itself is Build's own column.
    pub chosen: Option<&'a Chosen>,
    /// What to buy across the whole job, each distinct thing once. Empty before Run.
    pub order: &'a [OrderRow],
    /// Where the last order was written down, once one has been.
    pub frozen: Option<&'a str>,
    /// Every order this job has already been frozen into, newest last. Read from the folders on
    /// disk, so it survives the window being closed.
    pub orders: &'a [Ordered],
    /// The order whose bench sheet is open, if one is.
    pub bench: Option<&'a Bench>,
}

/// One of the other ways the open parent could be cut, and where in the list it sits.
pub struct Other<'a> {
    pub said: &'a str,
    pub at: usize,
    pub of: usize,
    /// What this way of opening would take out of the parent, already shortened.
    pub costs: &'a str,
}

/// What the page asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open this plasmid beside the panel.
    Open(String),
    /// Show this insert, by name. Bases written into a cell have no file to open, and they are
    /// exactly the ones worth looking at — there is nowhere else to read them.
    ShowInsert(String),
    /// Step to another way of cutting the open parent: -1 back, 1 on.
    StepOpening(i32),
    /// Open this parent beside the panel, with what the build does to it drawn on it. By name,
    /// not by path: what the build knows a parent by is the name its table uses.
    OpenParent(String),
    /// Work out every child of this job.
    Run,
    /// Open the plasmid a child was written down as, rather than the plan for it.
    OpenMade(String),
    /// Write the job down: real plasmids with lineage, and the order to place. The one step here
    /// that is not arithmetic.
    Freeze,
    /// Put everything of this kind on the clipboard, a name and its bases to a line.
    CopyKind(String),
    /// Close the loop: make a verification whose maps are the plasmids this order made, and go
    /// to it. By the order's folder, because a job may have been frozen more than once and only
    /// the one you pressed is the one whose tubes came back.
    Verify(String),
    /// Show what to do at the bench with this order, or put it away when it is already open.
    Bench(String),
    /// Ask which plasmid to put into the opening this build already has. The window answers with
    /// the project's own plasmids, because that is where the answer is.
    PutIn,
    /// Move where this build opens to the place the caret is pointing at. What is already in the
    /// table does not move with it; this is what the next thing put in will use.
    OpenAt(String),
}

/// The head: the job's name and how far it has got. As tall as the stage's beside it, so the two
/// stand as one row with one hairline under both.
const HEAD_H: f32 = theme::TOKENS.size.stage_head;
/// The foot the button stands in.
const FOOT_H: f32 = 56.0;
/// The air down each side of the page's own text.
const PAD: f32 = theme::TOKENS.space.job_page_x;
/// Where what a section holds starts: under its header's label, as its list rows do. The head,
/// the method's sentence and the foot belong to the page and keep to `PAD`.
const BODY: f32 = side_panel::LABEL_X;
/// The room the place's ? takes in this corner (`intro::button`: 32 wide, 16 of air), plus air.
const HELP_W: f32 = 16.0 + 32.0 + 8.0;

/// Draws the page in `rect`. Says what was pressed.
pub fn show(ui: &mut Ui, rect: Rect, model: &Model<'_>) -> Option<Action> {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    let mut action = head(ui, Rect::from_min_size(rect.min, vec2(rect.width(), HEAD_H)), model);

    // The body scrolls between the head and the foot, and only there: given the whole panel it
    // starts at the top and draws its first line over the job's name.
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + HEAD_H), pos2(rect.right(), rect.bottom() - FOOT_H));
    let scrolled = ui
        .scope_builder(egui::UiBuilder::new().id_salt("job-body").max_rect(body), |ui| {
            ui.set_clip_rect(body);
            egui::ScrollArea::vertical().id_salt(("job-page", model.job)).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(body.width());
                sections(ui, model)
            })
        })
        .inner;
    // The head's foot is a hairline, the stage's own carried on across the panel: the body goes
    // up under it rather than crowding the method's name, and the two heads read as one row.
    ui.painter().hline(body.left()..=body.right(), body.top(), Stroke::new(1.0, theme::TOKENS.color.hairline));
    action = action.or(scrolled.inner);

    foot(ui, Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOT_H), rect.max), model).or(action)
}

fn head(ui: &mut Ui, rect: Rect, model: &Model<'_>) -> Option<Action> {
    let painter = ui.painter().with_clip_rect(rect);
    let name = if model.job == "." { "This project" } else { model.job };
    // On the baseline the stage's heading stands on beside it, so the window's heads are one line.
    let baseline = build_stage::heading_baseline(&painter, rect.top());
    on_baseline(
        &painter,
        rect.left() + PAD,
        baseline,
        false,
        name,
        theme::sans_weight(theme::TOKENS.text.lead, Weight::Semibold),
        theme::TOKENS.color.ink,
    );
    // How far it has got, clear of the ? in the same corner (32 wide with 16 of air outside it),
    // on the name's baseline: smaller words beside larger ones share their baseline, not their top.
    let (state, ink) = match model.state {
        // Nothing worked out in this window, but the job has been ordered before: saying
        // PROPOSED to someone coming back to it cold would be the page's one outright lie.
        State::Proposed if !model.orders.is_empty() => ("ORDERED", theme::TOKENS.color.place_build),
        State::Proposed => ("PROPOSED", theme::TOKENS.color.muted),
        State::Running => ("WORKING", theme::TOKENS.color.muted),
        State::Computed => ("COMPUTED", theme::TOKENS.color.muted),
        State::Stale => ("EDITED SINCE YOU RAN THIS", theme::TOKENS.color.danger_text),
        State::Freezing => ("WRITING", theme::TOKENS.color.muted),
        State::Built => ("BUILT", theme::TOKENS.color.place_build),
    };
    on_baseline(&painter, rect.right() - HELP_W, baseline, true, state, theme::mono(theme::TOKENS.text.tiny), ink);
    // The method under the name, as the line under the stage's heading beside it: the same words
    // in the same place, so the two heads are one row down to their second line.
    let title = if model.title.is_empty() { "No method" } else { model.title };
    painter.text(
        pos2(rect.left() + PAD, rect.top() + theme::TOKENS.size.stage_says_y),
        Align2::LEFT_TOP,
        title,
        theme::sans(theme::TOKENS.text.ui),
        theme::TOKENS.color.muted,
    );
    None
}

fn sections(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    // The head's hairline stands over the first section where a rule would.
    side_panel::rule_room(ui);
    let mut action = opens(ui, model);
    action = action.or(ordered(ui, model));
    // WHAT RUN FOUND COMES NEXT. The children that need a person are the whole point of having
    // run it; the rest of the job is a count, and the count is at the foot.
    if let Some(tally) = model.tally {
        side_panel::header(ui, "What it found", None, true, None);
        plain(ui, &format!("{} planned and checked", tally.checked), theme::TOKENS.color.ink);
        if tally.need_you > 0 {
            plain(ui, &format!("{} need{} you", tally.need_you, if tally.need_you == 1 { "s" } else { "" }), theme::TOKENS.color.danger_text);
        }
        if tally.refused > 0 {
            plain(ui, &format!("{} refused", tally.refused), theme::TOKENS.color.danger_text);
        }
        plain(ui, &format!("{} to buy", many(tally.to_buy, "thing")), theme::TOKENS.color.muted);
        // Colour says which kind of trouble it is, rather than a glyph: the interface fonts have
        // no ✕ or ⚠ and draw a box where one is asked for.
        for one in model.trouble {
            let ink = if one.stopped { theme::TOKENS.color.danger_text } else { theme::TOKENS.color.muted };
            plain(ui, &format!("{} — {}", one.name, one.says), ink);
        }
        side_panel::rule(ui);
    }
    // The one you pressed in the column, before the money: what you are looking at comes before
    // what the whole job comes to.
    action = action.or(chosen(ui, model));
    if model.tally.is_some() {
        action = action.or(order(ui, model));
    }
    action = action.or(list(ui, "Parents", model.parents, true));
    action = action.or(list(ui, "Inserts", model.inserts, false));

    // The openings, which the table says per line: one parent can be opened in two places, and
    // two parents opened the same way, so this is its own list rather than a field on a parent.
    if !model.openings.is_empty() {
        side_panel::header(ui, "Opening", Some(model.openings.len()), true, None);
        for (said, children) in model.openings {
            let note = many(*children, "child");
            side_panel::row(ui, &side_panel::RowFace { name: said, range: &note, ..Default::default() });
        }
        // AND THE OTHER WAYS IT COULD BE OPENED, stepped through one at a time. A pair of
        // enzymes is only worth anything next to what it costs, so each says what it takes out;
        // stepping redraws it on the parent, which is the whole point of looking.
        if let Some(other) = &model.other {
            ui.add_space(theme::TOKENS.space.xs);
            let line = format!("{} of {} · {}", other.at + 1, other.of, other.said);
            side_panel::row(ui, &side_panel::RowFace { name: &line, range: "", ..Default::default() });
            if !other.costs.is_empty() {
                side_panel::empty(ui, other.costs);
            }
            let top = ui.cursor().top() + 2.0;
            let left = ui.min_rect().left() + BODY;
            let back = Button { small: true, ..Button::label("‹", Material::Ghost) };
            let on = Button { small: true, ..Button::label("›", Material::Ghost) };
            let wide = back.width(ui) + 4.0;
            if back.show_at(ui, pos2(left, top)).on_hover_text("The way before this one").clicked() {
                action = Some(Action::StepOpening(-1));
            }
            if on.show_at(ui, pos2(left + wide, top)).on_hover_text("The next way of cutting it open").clicked() {
                action = Some(Action::StepOpening(1));
            }
            ui.add_space(30.0);
        }
        side_panel::rule(ui);
    }

    // What the table makes, and what it could not.
    side_panel::header(ui, "The table", None, true, None);
    // A LINE AND A CHILD ARE NO LONGER THE SAME COUNT. A cell naming a list — `inserts/*`, or a
    // folder of backbones — is ONE line that makes a child per match, so "2 of 1 line make
    // something" was the old sentence read aloud. The two numbers are said as the two things
    // they are; which lines would not read is the block directly below.
    let makes = if model.lines == 1 { "makes" } else { "make" };
    plain(ui, &format!("{} {makes} {}", many(model.lines, "line"), many(model.makes, "child")), theme::TOKENS.color.ink);
    if model.unread.is_empty() {
        plain(ui, "Every line reads", theme::TOKENS.color.muted);
    } else {
        plain(ui, &format!("{} could not be read", model.unread.len()), theme::TOKENS.color.danger_text);
        for unread in model.unread {
            plain(ui, &format!("line {} · {} — {}", unread.line, unread.name, unread.why), theme::TOKENS.color.muted);
        }
    }
    ui.add_space(theme::TOKENS.space.md);
    action
}

/// WHAT THE BUILD ITSELF OPENS, which is not the same as what its lines open.
///
/// A build is one parent opened one way, and its lines are the things going into it. That pair
/// lives on the folder rather than on a line, so a build with no lines at all still says what it
/// is for — and the two things you can do to a build that is not finished belong here, beside
/// the sentence they change: put another thing in, and move where it opens.
///
/// A table somebody wrote by hand has no such pair, and gets no section: every one of its lines
/// says its own, and inventing a single answer for the folder would be the page's own opinion.
fn opens(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    let parent = model.opens?;
    let mut action = None;
    side_panel::header(ui, "This build", None, true, None);
    match model.opens_at {
        Some(at) => plain(ui, &format!("{parent} · opens at {at}"), theme::TOKENS.color.ink),
        // Not a fault, and not red: a build you have only just started is allowed to be half an
        // answer. It is simply the thing that has to happen before anything can go in.
        None => {
            plain(ui, parent, theme::TOKENS.color.ink);
            plain(ui, "nowhere chosen to open it yet", theme::TOKENS.color.muted);
        }
    }

    // THE PLACE IS NEVER GUESSED, so the only opening on offer is one somebody has pointed at:
    // the caret or the selection in the parent, open beside this page. A build whose opening is
    // already there says nothing, rather than offering to set it to where it is.
    let moving = model.caret_at.filter(|at| Some(*at) != model.opens_at);
    let put_in = Button {
        small: true,
        enabled: model.opens_at.is_some(),
        ..Button::label(if model.makes == 0 { "Put the first thing in" } else { "Put something else in" }, Material::Ghost)
    };
    let width = put_in.width(ui);
    let (at, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let tip = if model.opens_at.is_some() {
        "Choose a plasmid to go into this opening. It joins the table as one more line."
    } else {
        "Say where this build opens first: put the caret in the parent beside this page."
    };
    if put_in.show_at(ui, pos2(at.left() + BODY, at.top() + 2.0)).on_hover_text(tip).clicked() {
        action = Some(Action::PutIn);
    }
    if let Some(place) = moving {
        let says = format!("Open it at {place}");
        let move_to = Button { small: true, ..Button::label(&says, Material::Ghost) };
        let tip = "Open the parent here instead, for whatever goes in next. What the table already makes does not move.";
        if move_to.show_at(ui, pos2(at.left() + BODY + width + 8.0, at.top() + 2.0)).on_hover_text(tip).clicked() {
            action = Some(Action::OpenAt(place.to_string()));
        }
    }
    side_panel::rule(ui);
    action
}

/// The child being looked at: what a reader believes it by.
///
/// THE LIST ITSELF IS IN THE LEFT COLUMN (`build_nav`, Max 2026-11-28): the children are what a
/// build makes, so they are listed where a place lists its own things, and the page draws the one
/// that was pressed, where there is room for the ring and its junctions.
fn chosen(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    let chosen = model.chosen?;
    let mut action = None;
    side_panel::header(ui, "What it makes", None, true, None);
    // A REFUSAL IS NOT A CHILD WITH FAULTS. There is no length, no ring and no order: the method
    // read what it was given and would not plan it, so its reason is the whole of the section.
    if !chosen.refused.is_empty() {
        plain(ui, &chosen.name, theme::TOKENS.color.ink);
        for why in &chosen.refused {
            plain(ui, why, theme::TOKENS.color.danger_text);
        }
        side_panel::rule(ui);
        return None;
    }
    let says = if chosen.checked { "rebuilt from what you would order" } else { "not everything about it could be checked" };
    let ink = if chosen.checked { theme::TOKENS.color.muted } else { theme::TOKENS.color.danger_text };
    let bp = chosen.bp.map(|bp| format!(" · {bp} bp")).unwrap_or_default();
    plain(ui, &format!("{}{bp}", chosen.name), theme::TOKENS.color.ink);
    plain(ui, says, ink);
    // ONCE IT HAS BEEN WRITTEN DOWN there are two different things to look at, and the page
    // draws the one you cannot get anywhere else: how it is made. The plasmid itself is a
    // plasmid like any other, so it gets a button rather than the press.
    if chosen.made {
        let open = Button { small: true, ..Button::label("Open the plasmid", Material::Ghost) };
        let (at, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let tip = "Open the plasmid this was written down as";
        if open.show_at(ui, pos2(at.left() + BODY, at.top() + 2.0)).on_hover_text(tip).clicked() {
            action = Some(Action::OpenMade(chosen.name.clone()));
        }
    }
    assembly(ui, chosen);
    for (i, seam) in chosen.seams.iter().enumerate() {
        // A junction too short to carry a melting temperature is not missing one, so it says
        // nothing; one long enough to have had one, and without it, says that it has none.
        let tm = match (seam.tm, seam.unambiguous) {
            (Some(tm), _) => format!(" · Tm {tm:.1}"),
            (None, Some(_)) => " · no melting temperature".to_string(),
            (None, None) => String::new(),
        };
        let doubtful = seam.unambiguous == Some(false);
        let twice = if doubtful { " · ANNEALS ELSEWHERE TOO" } else { "" };
        // A BLUNT JOIN SHARES NO BASES AT ALL, which "0 bp" says badly and an empty line of
        // sequence under it says worse. LCR's ends are butted together by a bridging oligo that
        // is not in the product, so there is nothing of the product to print here.
        let what = if seam.bp == 0 { " · blunt, no bases shared".to_string() } else { format!(" · {} bp{tm}", seam.bp) };
        plain(ui, &format!("{}{what}{twice}", i + 1), if doubtful { theme::TOKENS.color.danger_text } else { theme::TOKENS.color.muted });
        if !seam.reads.is_empty() {
            mono(ui, &seam.reads);
        }
    }
    if !chosen.pieces.is_empty() {
        plain(ui, &format!("made of {}", chosen.pieces.join(", ")), theme::TOKENS.color.muted);
    }
    side_panel::rule(ui);
    action
}

/// What to buy, grouped by the kind of thing it is.
///
/// An oligo and a synthetic fragment are different products on different forms, and an order list
/// that calls them both "piece" is one somebody has to sort by hand before they can buy any of
/// it. The kinds are the METHOD's own words, so a chemistry that buys something Bios has never
/// heard of groups under whatever it calls it.
fn order(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    if model.order.is_empty() {
        return None;
    }
    let mut action = None;
    side_panel::header(ui, "To order", Some(model.order.len()), true, None);
    let mut last = "";
    for row in model.order {
        if row.kind != last {
            last = &row.kind;
            // A heading per kind, and the whole group on the clipboard beside it: a supplier's
            // bulk entry takes a name and its bases to a line, and that is what goes over.
            let width = ui.available_width();
            let (at, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
            ui.painter().text(
                pos2(at.left() + BODY, at.center().y),
                Align2::LEFT_CENTER,
                plural(&row.kind),
                theme::sans(theme::TOKENS.text.ui),
                theme::TOKENS.color.ink,
            );
            let copy = Button { small: true, ..Button::label("Copy", Material::Ghost) };
            let button_w = copy.width(ui);
            if copy.show_at(ui, pos2(at.right() - PAD - button_w, at.center().y - 14.0)).on_hover_text("A name and its bases to a line").clicked() {
                action = Some(Action::CopyKind(row.kind.clone()));
            }
        }
        let note = format!("{} bp", row.bp);
        side_panel::row(ui, &side_panel::RowFace { name: &format!("{}  {}", row.n, row.name), range: &note, ..Default::default() });
        if !row.note.is_empty() {
            plain(ui, &row.note, theme::TOKENS.color.danger_text);
        }
    }
    side_panel::rule(ui);
    action
}

/// The orders this job has already been frozen into, and the one step left for each: the
/// sequencing that says whether what arrived is what was asked for.
///
/// It stands above what Run found because of when it is read. Cold, two weeks on, this is the
/// first thing you need — the money is spent, the tubes exist, and the question is no longer
/// "what would this make" but "where did that one get to".
fn ordered(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    if model.orders.is_empty() {
        return None;
    }
    let mut action = None;
    side_panel::header(ui, "Ordered", Some(model.orders.len()), true, None);
    for one in model.orders {
        let open = model.bench.is_some_and(|b| b.order == one.folder);
        let width = ui.available_width();
        let (at, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
        let hit = ui.interact(at, ui.scope_id().with(("order", &one.folder)), Sense::click());
        if hit.hovered() || open {
            ui.painter().rect_filled(at, 0.0, theme::TOKENS.color.cell_hover);
        }
        let note = many(one.children, "plasmid");
        ui.painter().text(
            pos2(at.left() + BODY, at.center().y),
            Align2::LEFT_CENTER,
            format!("{}  ·  {note}", one.label),
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.ink,
        );
        let verify = Button { small: true, ..Button::label("Verify", Material::Ghost) };
        let button_w = verify.width(ui);
        let tip = "Make a verification whose maps are these plasmids, ready for the reads to come back";
        if verify.show_at(ui, pos2(at.right() - PAD - button_w, at.center().y - 14.0)).on_hover_text(tip).clicked() {
            action = Some(Action::Verify(one.folder.clone()));
        } else if hit.on_hover_text("What to do at the bench with it").clicked() {
            action = Some(Action::Bench(one.folder.clone()));
        }
        // The order recorded what each parent was when it was frozen, so this says the live job
        // has moved on — not that the order is wrong. Reading it the other way round would send
        // somebody to re-order DNA that is already correct and already paid for.
        if one.stale {
            let whose = if one.changed.is_empty() { "A parent has".to_string() } else { format!("{} has", one.changed.join(", ")) };
            plain(
                ui,
                &format!("{whose} changed since this was ordered. The order still says what it was built from."),
                theme::TOKENS.color.danger_text,
            );
        }
        if let Some(bench) = model.bench.filter(|b| b.order == one.folder) {
            at_the_bench(ui, bench);
        }
    }
    side_panel::rule(ui);
    action
}

/// STATION 10, what you are holding at the bench: which tubes go in which reaction, and how much
/// of each.
///
/// The numbers are the continuity — the number on the sheet is the number on the tube is the
/// number in the recipe — so a piece is named here exactly as `arrived.csv` and `assembly.csv`
/// name it. Equimolar means the mass of a piece follows its length, which is the arithmetic
/// nobody does in their head and the reason a backbone wants fifty times the nanograms of a
/// short insert.
fn at_the_bench(ui: &mut Ui, bench: &Bench) {
    if bench.tubes.is_empty() {
        plain(ui, "Nothing to assemble: this order has no reaction with a seam to make.", theme::TOKENS.color.muted);
        return;
    }
    // Said once at the top rather than against every volume it stops: the volumes below are
    // simply absent until this is done, and absent without a reason reads as a fault.
    if bench.waiting > 0 {
        let says = format!(
            "{} of the pieces have no concentration yet. Write what each came back at into arrived.csv in the order's folder, and the volumes work themselves out.",
            bench.waiting
        );
        plain(ui, &says, theme::TOKENS.color.muted);
    }
    for tube in &bench.tubes {
        let width = ui.available_width();
        let (at, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
        let heading = if tube.temperature.is_empty() {
            format!("{}  →  {}", tube.name, tube.makes)
        } else {
            format!("{}  →  {}   ·   {} at {}", tube.name, tube.makes, tube.step, tube.temperature)
        };
        ui.painter().text(
            pos2(at.left() + BODY, at.center().y),
            Align2::LEFT_CENTER,
            heading,
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.ink,
        );
        for add in &tube.add {
            // The mass is always known; the volume waits on a measurement. Both when both are.
            let amount = add.ul.map_or_else(|| format!("{:.1} ng", add.ng), |ul| format!("{:.1} ng · {ul:.2} µl", add.ng));
            let face = side_panel::RowFace { name: &format!("{}  {} bp", add.piece, add.bp), range: &amount, ..Default::default() };
            side_panel::row(ui, &face);
        }
    }
    if bench.more > 0 {
        plain(ui, &format!("and {} more, in assembly.csv", bench.more), theme::TOKENS.color.muted);
    }
}

/// STATION 6, THE BELIEVE LINE (Max, 2026-11-28): "they need to click and see the assembly to
/// believe the view … and they can see this before they compute or also after".
///
/// The child drawn as what it is made of, length-proportional, one tile per piece. Two things make
/// it worth the room it takes:
///
/// WHERE TWO PIECES OVERLAP, BOTH ARE DRAWN, on their own tiers. The overlap is not slack in the
/// drawing to be tidied away — it is the method itself, the reason the pieces join at all, and
/// seeing it once teaches Gibson better than a paragraph does. Each one carries the temperature it
/// was solved to, which is the number a person checks before believing an assembly.
///
/// IT IS THE SAME PICTURE BEFORE AND AFTER. Nothing here is saved or frozen: it is the plan, which
/// exists the moment the job has been run, so the drawing does not change when the plasmid becomes
/// real. A picture you could only see after committing would be no use for deciding whether to.
fn assembly(ui: &mut Ui, chosen: &Chosen) {
    const TRACK: f32 = 14.0;
    let Some(child_bp) = chosen.bp.filter(|bp| *bp > 0) else {
        return;
    };
    if chosen.parts.is_empty() {
        return;
    }
    let len = child_bp as f32;
    let width = ui.available_width();
    let (at, _) = ui.allocate_exact_size(vec2(width, 15.0 + TRACK + 7.0), Sense::hover());
    let painter = ui.painter();
    let bar = Rect::from_min_size(pos2(at.left() + BODY, at.top() + 15.0), vec2((width - BODY - PAD).max(40.0), TRACK));
    painter.rect_filled(bar, egui::CornerRadius::from(theme::TOKENS.radius.tag), theme::alpha(theme::TOKENS.color.muted, 0.14));
    // Base 1 is the bar's left edge and the child's origin. A span is drawn from the start of its
    // first base to the end of its last, so a one-base span has width and not none.
    let per_base = bar.width() / len;
    let x = |base: i64| bar.left() + per_base * (base - 1).clamp(0, child_bp as i64) as f32;
    // A span that runs through the origin is two runs on screen and one piece in the tube.
    let runs = |from: i64, to: i64| -> Vec<(i64, i64)> { if from <= to { vec![(from, to)] } else { vec![(from, child_bp as i64), (1, to)] } };
    let fill = |from: i64, to: i64, least: f32, color: egui::Color32| {
        for (from, to) in runs(from, to) {
            let right = (x(to) + per_base).min(bar.right());
            let left = x(from).min(right - least.min(right - bar.left()));
            painter.rect_filled(
                Rect::from_min_max(pos2(left, bar.top()), pos2(right, bar.bottom())),
                egui::CornerRadius::from(theme::TOKENS.radius.bar),
                color,
            );
        }
    };

    for (i, part) in chosen.parts.iter().enumerate() {
        fill(part.from, part.to, 1.0, crate::build_console::frag_color(i));
    }
    // THE OVERLAPS, OVER THE PIECES THAT SHARE THEM. Drawn rather than implied: a 30 bp junction on
    // a 2.8 kb ring is four pixels wide, so two pieces nudged onto their own rows would read as two
    // pieces that merely touch. They do not touch — they overlap, that overlap is what makes them
    // join, and it is the whole of what this picture has to teach. Never thinner than two pixels:
    // the junction's own length is written under the bar, so the mark is a place and not a measure.
    let mut labels = Vec::new();
    for seam in &chosen.seams {
        let doubtful = seam.unambiguous == Some(false);
        let ink = if doubtful { theme::TOKENS.color.danger_text } else { theme::TOKENS.color.ink };
        // A sound junction is a dark mark over the two pieces that share it. ONE THAT ANNEALS IN
        // MORE THAN ONE PLACE IS DRAWN SOLID, because at half opacity over a coloured piece red
        // and black are the same mark — and this is the only fault on the picture that an order
        // form could not show you.
        fill(seam.from, seam.to, 2.0, if doubtful { ink } else { theme::alpha(ink, 0.5) });
        let Some(tm) = seam.tm else { continue };
        // THE MIDDLE OF A JUNCTION THAT WRAPS IS THE ORIGIN, not the middle of the bar. Averaging
        // the two ends on screen puts the closing junction of every ring halfway along the
        // picture, pointing at bases it has nothing to do with — and on a ring of ONE piece, Q5's
        // shape, that is the only junction there is, so the whole drawing reads wrong.
        let bp = child_bp as i64;
        let span = if seam.from <= seam.to { seam.to - seam.from + 1 } else { bp - seam.from + 1 + seam.to };
        let mid_base = (seam.from - 1 + span / 2).rem_euclid(bp.max(1)) + 1;
        let mid = x(mid_base) + per_base / 2.0;
        let galley = painter.layout_no_wrap(format!("{tm:.1}"), theme::mono(theme::TOKENS.text.tiny), ink);
        // Held inside the bar at both ends: a junction at the origin would otherwise write its
        // temperature off the edge of the panel.
        let left = (mid - galley.size().x / 2.0).clamp(bar.left(), bar.right() - galley.size().x);
        labels.push((left, galley, ink));
    }
    // ACROSS THE BAR, not in the order the ring names them: the junction that closes a ring is the
    // last one the plan lists and the leftmost one on screen, and laying them out in ring order
    // would drop the label at the origin every time.
    labels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut written_to = bar.left() - 4.0;
    for (left, galley, ink) in labels {
        // TWO TEMPERATURES THAT WOULD SIT ON TOP OF EACH OTHER ARE WORSE THAN ONE: a ring of
        // twenty pieces has no room for twenty numbers, and a smear of digits says nothing. The
        // junctions are numbered in order under the bar and every one of them carries its
        // temperature there, so what is dropped here is a repeat and not a fact.
        if left <= written_to {
            continue;
        }
        written_to = left + galley.size().x + 4.0;
        painter.galley(pos2(left, bar.top() - 13.0), galley, ink);
    }

    // The legend, because a 244 bp tile on a 2.8 kb ring has no room to say its own name — and the
    // name is the number on the tube.
    for (i, part) in chosen.parts.iter().enumerate() {
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, 17.0), Sense::hover());
        let swatch = Rect::from_min_size(pos2(row.left() + BODY, row.center().y - 3.5), vec2(7.0, 7.0));
        ui.painter().rect_filled(swatch, egui::CornerRadius::from(theme::TOKENS.radius.bar), crate::build_console::frag_color(i));
        let says = format!("{} {} · {} bp · {}", part.piece, part.name, part.lands, part.what);
        // One line per piece, cut rather than wrapped: "amplified off X with Y and Z" is longer
        // than the panel, and a legend that reflows makes the colours stop lining up with the bar.
        let font = theme::sans(theme::TOKENS.text.label);
        let left = swatch.right() + 7.0;
        let says = crate::session_nav::clip(ui, &says, &font, (row.right() - PAD - left).max(40.0));
        ui.painter().text(pos2(left, row.center().y), Align2::LEFT_CENTER, says, font, theme::TOKENS.color.muted);
    }
}

/// `n` of something, counted: "1 child", "2 children", "1 thing", "12 things". A page that says
/// "1 things to buy" reads as a page nobody looked at.
fn many(n: usize, word: &str) -> String {
    if n == 1 {
        return format!("1 {word}");
    }
    match word {
        "child" => format!("{n} children"),
        other => format!("{n} {other}s"),
    }
}

/// A kind as a heading: the method's own word, said of more than one of them.
fn plural(kind: &str) -> String {
    let kind = if kind.is_empty() { "piece" } else { kind };
    if kind.ends_with('s') { kind.to_string() } else { format!("{kind}s") }
}

/// A line of bases, wrapped, in the sequence font.
fn mono(ui: &mut Ui, text: &str) {
    let width = ui.available_width();
    let galley =
        ui.painter().layout(text.to_string(), theme::mono(theme::TOKENS.text.caption), theme::TOKENS.color.ink, (width - BODY - PAD).max(40.0));
    let (at, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 6.0), Sense::hover());
    ui.painter().galley(pos2(at.left() + BODY, at.top() + 2.0), galley, theme::TOKENS.color.ink);
}

/// One list of things to open: a row each, and a press opens it beside the panel. `parents` says
/// these are opened with the build's own opening drawn on them.
fn list(ui: &mut Ui, label: &str, rows: &[Named], parents: bool) -> Option<Action> {
    let mut action = None;
    side_panel::header(ui, label, Some(rows.len()), true, None);
    if rows.is_empty() {
        side_panel::empty(ui, "None yet.");
    }
    for row in rows {
        let face = side_panel::RowFace { name: &row.name, range: &row.note, ..Default::default() };
        // EVERY ROW PRESSES. Bases written into the table used to be unpressable because there
        // was no file behind them to open — but pressing an insert no longer means opening a
        // file, it means "show me what this is", and bases in a cell are the ones with nowhere
        // else to be read.
        if side_panel::row(ui, &face).clicked() {
            action = Some(match (parents, row.path.is_empty()) {
                (true, _) => Action::OpenParent(row.name.clone()),
                (false, true) => Action::ShowInsert(row.name.clone()),
                (false, false) => Action::Open(row.path.clone()),
            });
        }
    }
    side_panel::rule(ui);
    action
}

/// A line of the page's own prose, wrapped to the panel.
fn plain(ui: &mut Ui, text: &str, ink: egui::Color32) {
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), theme::sans(theme::TOKENS.text.ui), ink, (width - BODY - PAD).max(40.0));
    let (at, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 8.0), Sense::hover());
    ui.painter().galley(pos2(at.left() + BODY, at.top() + 3.0), galley, ink);
}

/// WHAT PRESSING THE ORDER BUTTON WOULD MEAN, once there has already been one.
///
/// Named, because "already ordered" invites the question "as what?" and the answer is in the
/// list above. The newest order is the one it would be a second copy OF; an order whose parent
/// has moved since is a different thing, and the button does not pretend otherwise.
fn order_again(orders: &[Ordered]) -> String {
    match orders.last() {
        Some(one) if !one.stale => format!("Already ordered as {} — order again?", one.label),
        Some(_) => "Order again".to_string(),
        None => "Order again".to_string(),
    }
}

/// The foot: what the job comes to, and the one button there is to press.
fn foot(ui: &mut Ui, rect: Rect, model: &Model<'_>) -> Option<Action> {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    painter.hline(rect.left()..=rect.right(), rect.top(), egui::Stroke::new(1.0, theme::TOKENS.color.hairline));
    let says = match (model.state, model.tally, model.frozen) {
        (State::Running, ..) => "working…".to_string(),
        (State::Freezing, ..) => "writing it down…".to_string(),
        // Its own name, not its path: "1 Dec order 5" is what the folder is called and what the
        // Ordered list above calls it, and the path ran off behind the button anyway.
        //
        // AND WHETHER PRESSING AGAIN WOULD MEAN ANYTHING. An order nothing has diverged from is
        // one a second press would simply duplicate, which is the mistake this foot exists to
        // stop; one whose parent has moved is a real second order of a different thing.
        // The button beside this now names the order, and it is a wide button; saying the name
        // again here only puts the two of them on top of each other. What is left is the thing
        // the button cannot say, which is whether a second order would be the same thing.
        (State::Built, ..) if model.orders.last().is_some_and(|o| o.stale) => "a parent has changed since".to_string(),
        (State::Built, ..) => "nothing has changed since".to_string(),
        (_, Some(tally), _) => format!("{} · {} to buy", many(tally.children, "child"), tally.to_buy),
        (_, None, _) => many(model.makes, "child"),
    };
    painter.text(pos2(rect.left() + PAD, rect.center().y), Align2::LEFT_CENTER, says, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.muted);

    // ONE BUTTON AT A TIME. Run costs nothing and is meant to be pressed again after every edit;
    // once there is something to build it gives way to the step that writes, which is named after
    // what it makes rather than after itself. A list that no longer matches its inputs offers Run
    // again, because building from it would build the wrong thing.
    let already = order_again(model.orders);
    let (label, act, tip) = match model.state {
        State::Running => ("Working…", Action::Run, "Working out every child."),
        State::Freezing => ("Writing…", Action::Freeze, "Writing the plasmids and the order down."),
        // A METHOD THAT BUYS NOTHING LEAVES NO ORDER TO PLACE. Gateway recombines two clones you
        // already have; naming the button after an order list would promise a sheet with nothing
        // on it.
        State::Computed => (
            if model.tally.is_some_and(|t| t.to_buy == 0) { "Make plasmids" } else { "Make plasmids & order list" },
            Action::Freeze,
            "Keep every child as a plasmid of its own, with what it was built from, and write down whatever has to be bought. This is the step that is not arithmetic.",
        ),
        // IT HAS ALREADY BEEN ORDERED. The button used to stay exactly as it was, solid and
        // armed, while the only sign anything had happened was a badge flicking over in nine
        // point grey and a folder path written behind the button itself — so a person who had
        // just spent money pressed it again, and again. Max did it four times in seven minutes
        // and has four identical orders on disk to show for it.
        //
        // Now it steps back: the order is named in the foot where the path used to hide, and
        // what is left is a quiet offer to do it a second time, which is a thing you can mean
        // but not a thing you do by accident.
        // THE BUTTON ITSELF ASKS. A tooltip is a thing you find after you have already decided;
        // the question belongs in the words you press.
        State::Built if model.orders.last().is_some_and(|o| !o.stale) => (
            already.as_str(),
            Action::Freeze,
            "Nothing has changed since the last order, so this would write a SECOND copy of it: the same plasmids again, and the same things to buy again.",
        ),
        State::Built => {
            ("Order again", Action::Freeze, "Write another order. A parent has changed since the last one, so this would not be the same thing.")
        }
        State::Proposed | State::Stale => ("Run", Action::Run, "Work out every child, and what to buy. Nothing is saved."),
    };
    let busy = matches!(model.state, State::Running | State::Freezing);
    // Solid is "this is the step to take". Once it is taken, nothing here is.
    let tone = if model.state == State::Built { Tone::Ghost } else { Tone::Solid };
    // NOTHING PLANNED IS NOTHING TO WRITE DOWN. A job whose every child the method refused would
    // otherwise offer to make plasmids and place an order, and freeze an order of nothing.
    let anything = model.tally.is_none_or(|t| t.children > t.refused);
    let button = Button { tone, enabled: model.makes > 0 && anything && !busy, ..Button::label(label, Material::Glass) };
    let width = button.width(ui);
    let at = pos2(rect.right() - PAD - width, rect.center().y - 17.0);
    if button.show_at(ui, at).on_hover_text(tip).clicked() { Some(act) } else { None }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::{Add, Bench, Chosen, Model, Named, OrderRow, Ordered, Part, Seam, State, Tally, Trouble, Tube, Unread, order_again, show};

    /// Draws a page with a line that would not read, to check it says so rather than dropping it.
    #[test]
    fn a_line_that_would_not_read_is_on_the_page() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 900.0));
        let parents = [Named { name: "pUC19".into(), path: "parents/pUC19".into(), note: "40 lines".into() }];
        let inserts = [Named { name: "tail".into(), path: "inserts/tail".into(), note: "180 bp".into() }];
        let openings = [("EcoRI..HindIII".to_string(), 40usize)];
        let unread = [Unread { line: 44, name: "bad".into(), why: "no feature called \"MCS\"".into() }];
        let model = Model {
            job: "tail panel",
            title: "Gibson assembly",
            method_from: "the table's method column",
            parents: &parents,
            inserts: &inserts,
            openings: &openings,
            other: None,
            opens: None,
            opens_at: None,
            caret_at: None,
            lines: 41,
            makes: 40,
            unread: &unread,
            state: State::Proposed,
            tally: None,
            trouble: &[],
            chosen: None,
            order: &[],
            frozen: None,
            orders: &[],
            bench: None,
        };
        let input = egui::RawInput { screen_rect: Some(rect), ..egui::RawInput::default() };
        let mut pressed = None;
        ctx.run_ui(input, |ui| pressed = show(ui, rect, &model)).drop_without_applying_deltas();
        // Nothing was pressed, and drawing it did not panic on any of its lists.
        assert_eq!(pressed, None);

        // And once it has been run, with a child that wants a person, one being looked at, and a
        // junction that anneals in more than one place — the thing an order form cannot show.
        let trouble = [Trouble { name: "V2".into(), says: "the fragment is 97 bp".into(), stopped: false }];
        let tally = Tally { children: 40, checked: 39, need_you: 1, refused: 0, to_buy: 12 };
        // THE RING RUNS THROUGH THE ORIGIN, which is the case worth drawing in a test: the second
        // piece begins near the end of the child and finishes past base 1, so it is two runs on
        // screen and one piece in the tube. The junction with no temperature and two places to
        // anneal is drawn too — the picture has to carry the fault as plainly as the fact.
        let chosen = Chosen {
            name: "V3".into(),
            made: true,
            bp: Some(5808),
            refused: Vec::new(),
            checked: true,
            seams: vec![
                Seam { bp: 30, tm: Some(64.9), unambiguous: Some(true), reads: "CTTCAAGGCACCCCAAAGTACCCAGGTTGA".into(), from: 5520, to: 5549 },
                Seam { bp: 27, tm: None, unambiguous: Some(false), reads: "TCGACCAATGCCAACCTGGTGGAGCTG".into(), from: 1, to: 27 },
            ],
            pieces: vec!["1 rolling circle-F".into(), "4 433-448_467-482".into()],
            parts: vec![
                Part {
                    piece: "m1".into(),
                    name: "rolling circle".into(),
                    lands: 5549,
                    from: 1,
                    to: 5549,
                    bought: false,
                    what: "amplified off rolling circle with 1 and 2".into(),
                },
                Part { piece: "4".into(), name: "433-448_467-482".into(), lands: 286, from: 5520, to: 27, bought: true, what: "fragment".into() },
            ],
        };
        // The order groups by kind, and a piece a supplier will not make says so where the money
        // is about to be spent.
        let order = [
            OrderRow {
                n: 1,
                kind: "oligo".into(),
                name: "rolling circle-F".into(),
                bp: 23,
                note: String::new(),
                sequence: "CTTCAAGGCACCCCAAAGTACCC".into(),
            },
            OrderRow {
                n: 3,
                kind: "fragment".into(),
                name: "467-482".into(),
                bp: 97,
                note: "shorter than a supplier will make".into(),
                sequence: "CTCCACCAGGTTGG".into(),
            },
        ];
        let ran = Model { state: State::Stale, tally: Some(tally), trouble: &trouble, chosen: Some(&chosen), order: &order, ..model };
        let input = egui::RawInput { screen_rect: Some(rect), ..egui::RawInput::default() };
        ctx.run_ui(input, |ui| pressed = show(ui, rect, &ran)).drop_without_applying_deltas();
        assert_eq!(pressed, None);
    }

    /// STATION 9, cold: the page is opened two weeks on, nothing has been run in this window, and
    /// a parent has been edited meanwhile. It has to say it has been ordered rather than
    /// PROPOSED, and say what diverged — a page that invited you to order it again would be the
    /// one place this design could quietly cost money.
    #[test]
    fn a_job_opened_cold_says_it_has_been_ordered_and_what_has_moved_since() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 900.0));
        let parents = [Named { name: "rolling circle".into(), path: "parents/rc".into(), note: "3 lines".into() }];
        let orders = [Ordered {
            folder: "panel/orders/27 Nov order 1".into(),
            label: "27 Nov order 1".into(),
            children: 9,
            stale: true,
            changed: vec!["rolling circle".into()],
        }];
        let model = Model {
            job: "panel",
            title: "Gibson assembly",
            method_from: "the table's method column",
            parents: &parents,
            inserts: &[],
            openings: &[],
            other: None,
            opens: None,
            opens_at: None,
            caret_at: None,
            lines: 10,
            makes: 9,
            unread: &[],
            // Nothing worked out in this window: this is what a cold open looks like.
            state: State::Proposed,
            tally: None,
            trouble: &[],
            chosen: None,
            order: &[],
            frozen: None,
            orders: &orders,
            bench: None,
        };
        let input = egui::RawInput { screen_rect: Some(rect), ..egui::RawInput::default() };
        let mut pressed = None;
        ctx.run_ui(input, |ui| pressed = show(ui, rect, &model)).drop_without_applying_deltas();
        assert_eq!(pressed, None);
    }
    /// THE BUTTON ASKS WHETHER YOU MEANT IT, and names what it would be a second copy of.
    ///
    /// Max pressed the order button four times in seven minutes and has four identical orders on
    /// disk, because nothing about it changed once it had been pressed. The words have to carry
    /// the question, and the question has to name the order — "already ordered" on its own
    /// invites "as what?".
    ///
    /// An order whose parent has moved since is NOT the same thing, so pressing again is a real
    /// second order and the words must not talk a person out of it.
    #[test]
    fn the_order_button_names_what_a_second_press_would_copy() {
        let order = |label: &str, stale: bool| Ordered {
            folder: format!("panel/orders/{label}"),
            label: label.to_string(),
            children: 3,
            stale,
            changed: Vec::new(),
        };

        // Nothing has moved: pressing again would simply duplicate, and it says which.
        let settled = [order("1 Dec order 1", false)];
        assert_eq!(order_again(&settled), "Already ordered as 1 Dec order 1 — order again?");

        // The NEWEST order is the one it would copy, not the first.
        let several = [order("1 Dec order 1", false), order("1 Dec order 2", false)];
        assert_eq!(order_again(&several), "Already ordered as 1 Dec order 2 — order again?");

        // A parent has moved since, so a second order is a different thing and is not questioned.
        let moved = [order("1 Dec order 1", true)];
        assert_eq!(order_again(&moved), "Order again");

        // And nothing ordered yet asks nothing.
        assert_eq!(order_again(&[]), "Order again");
    }

    /// STATION 10, what you hold at the bench: one tube, what goes in it, and how much. A piece
    /// nobody has weighed yet still says what it must weigh — the sheet has to read before the
    /// tubes are opened, or it is no use for planning the day.
    #[test]
    fn a_tube_says_what_goes_in_it_before_and_after_the_dna_is_weighed() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 900.0));
        let orders = [Ordered { folder: "panel/orders/bench".into(), label: "bench".into(), children: 9, stale: false, changed: Vec::new() }];
        // The cut vector was never bought, so it is tagged rather than numbered; the fragment
        // carries the number it has on the order form.
        let bench = Bench {
            order: "panel/orders/bench".into(),
            tubes: vec![Tube {
                name: "A1".into(),
                makes: "467-482-into-pUC19".into(),
                step: "assemble".into(),
                temperature: "65 C".into(),
                add: vec![
                    Add { piece: "m1 pUC19".into(), bp: 2643, ng: 85.898, ul: Some(1.639) },
                    Add { piece: "1 467-482".into(), bp: 244, ng: 7.93, ul: None },
                ],
            }],
            more: 8,
            waiting: 1,
        };
        let model = Model {
            job: "panel",
            title: "Gibson assembly",
            method_from: "the table's method column",
            parents: &[],
            inserts: &[],
            openings: &[],
            other: None,
            opens: None,
            opens_at: None,
            caret_at: None,
            lines: 10,
            makes: 9,
            unread: &[],
            state: State::Proposed,
            tally: None,
            trouble: &[],
            chosen: None,
            order: &[],
            frozen: None,
            orders: &orders,
            bench: Some(&bench),
        };
        let input = egui::RawInput { screen_rect: Some(rect), ..egui::RawInput::default() };
        let mut pressed = None;
        ctx.run_ui(input, |ui| pressed = show(ui, rect, &model)).drop_without_applying_deltas();
        assert_eq!(pressed, None);
    }
    /// STATION 6 at the other end of its range: eight pieces, which is more than the palette has
    /// colours, most of them too small to carry a label and several of their junctions too close
    /// together to write a temperature between. The picture has to degrade into something still
    /// true — fewer temperatures, never a smear of digits — rather than fall over.
    #[test]
    fn an_assembly_of_many_small_pieces_still_draws() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 900.0));
        // Seven small pieces round one big one, each overlapping the next by 20 bp, and the last
        // running through the origin as the piece that closes a ring always does.
        let mut parts = vec![Part {
            piece: "m1".into(),
            name: "backbone".into(),
            lands: 3020,
            from: 1,
            to: 3020,
            bought: false,
            what: "cut from backbone".into(),
        }];
        let mut seams = vec![];
        let mut at = 3001;
        for n in 1..=7 {
            let to = if n == 7 { 20 } else { at + 160 };
            parts.push(Part { piece: n.to_string(), name: format!("part {n}"), lands: 180, from: at, to, bought: true, what: "fragment".into() });
            seams.push(Seam {
                bp: 20,
                tm: Some(64.0 + f64::from(n) / 10.0),
                unambiguous: Some(n != 6),
                reads: "ACGTACGTACGTACGTACGT".into(),
                from: at,
                to: at + 19,
            });
            at = to - 19;
        }
        seams.push(Seam { bp: 20, tm: Some(65.0), unambiguous: Some(true), reads: "ACGTACGTACGTACGTACGT".into(), from: 1, to: 20 });
        let chosen = Chosen {
            name: "octet".into(),
            bp: Some(4000),
            refused: Vec::new(),
            checked: true,
            made: false,
            seams,
            pieces: (1..=7).map(|n| format!("{n} part {n}")).collect(),
            parts,
        };
        let model = Model {
            job: "octet",
            title: "Gibson assembly",
            method_from: "the table's method column",
            parents: &[],
            inserts: &[],
            openings: &[],
            other: None,
            opens: None,
            opens_at: None,
            caret_at: None,
            lines: 1,
            makes: 1,
            unread: &[],
            state: State::Computed,
            tally: None,
            trouble: &[],
            chosen: Some(&chosen),
            order: &[],
            frozen: None,
            orders: &[],
            bench: None,
        };
        let input = egui::RawInput { screen_rect: Some(rect), ..egui::RawInput::default() };
        let mut pressed = None;
        ctx.run_ui(input, |ui| pressed = show(ui, rect, &model)).drop_without_applying_deltas();
        assert_eq!(pressed, None);
    }
}
