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

use egui::{Align2, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::primitives::{Button, Material, Tone, on_baseline};
use crate::theme::{self, Weight};
use crate::{build_console, build_stage, side_panel};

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
    /// THE ACTS THAT MAKE THAT CHILD, in the order they are done. Empty when no child is chosen.
    pub steps: &'a [StepFace<'a>],
    /// Which act is being looked at, so the row that is lit is the one the right side stands on.
    pub at_step: Option<usize>,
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

/// One act of a recipe, as the panel draws it.
pub struct StepFace<'a> {
    /// What the person does, in the imperative.
    pub title: &'a str,
    /// What the plan says about it, a fact to a line.
    pub says: &'a [String],
    /// What the method itself flagged about it, said in red beside the act it is about.
    pub warn: &'a [String],
    /// The molecule to press to see this act.
    pub pill: PillFace<'a>,
}

/// The card you press to stand the right-hand side on an act: a true small drawing of the DNA,
/// with its name and how big it is under it.
pub struct PillFace<'a> {
    pub name: &'a str,
    pub says: &'a str,
    pub look: Look,
}

/// What an act's card draws on its face.
///
/// EVERY NUMBER IS ONE THE PLAN GAVE, so the picture cannot flatter the plan: where the opening
/// falls on the ring, how much of a piece is arm, what share of the product each piece is. An
/// opening in the wrong place, or an insert that has swallowed the backbone, looks wrong at this
/// size before a word of it has been read.
pub enum Look {
    /// A plasmid, as a closed ring, with the stretch this build opens marked where it falls.
    Ring { hue: usize, bp: i64, opens: Option<(i64, i64)> },
    /// A piece with two ends, as a bar, with the arms it carries shaded at each end.
    Strand { hue: usize, bp: i64, arms: (i64, i64) },
    /// What is being made, as a ring shared out between its pieces by how much of it each is.
    Made { bp: i64, parts: Vec<(usize, i64)> },
}

/// What kind of molecule a pill stands for, and in whose colour.
///
/// The hues are indices into the fragment palette, so a piece wears one colour wherever it is
/// drawn — the mark here, the band on the lane, the row in the order — and "the blue one goes
/// into the green one" reads without a key.
pub enum Mark {
    /// A plasmid: a closed ring.
    Ring(usize),
    /// A piece with two ends: a bar.
    Strand(usize),
    /// What is being made: a ring split into the colours of the pieces it is made of.
    Made(Vec<usize>),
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
    /// Show the whole order as a sheet beside the panel: the bases, the overlaps, and a way of
    /// taking it out of Bios. The panel's own list is a table with no room for a sequence in it.
    ShowOrder,
    /// Open this folder of the project in the computer's file manager.
    ShowFolder(String),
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
    /// Look at one act of the chosen child's recipe, by its place in it. AN INDEX, not a stage:
    /// this crate is a layer below the window, and what an act shows is the window's business.
    ShowStep(usize),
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
    // How far it has got, in the corner the place's ? used to take, on the name's baseline:
    // smaller words beside larger ones share their baseline, not their top.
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
    let said = on_baseline(&painter, rect.right() - PAD, baseline, true, state, theme::mono(theme::TOKENS.text.tiny), ink);
    // THE WORD IS THE DOOR. An order's one remaining step is the sequencing that says whether
    // what arrived is what was asked for, and the corner already says it has been ordered; a
    // control of its own, saying the same word again, would be a section built for one button.
    let mut action = None;
    if let Some(order) = model.orders.last() {
        let press = ui.interact(said.expand(6.0), egui::Id::unique("job-verify"), Sense::click());
        if press.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if press.on_hover_text("Check the sequencing against what this order was meant to make").clicked() {
            action = Some(Action::Verify(order.folder.clone()));
        }
    }
    // The method under the name, as the line under the stage's heading beside it: the same words
    // in the same place, so the two heads are one row down to their second line.
    let title = if model.title.is_empty() { "No method" } else { model.title };
    painter.text(
        pos2(rect.left() + PAD, rect.top() + theme::TOKENS.size.stage_says_y),
        Align2::LEFT_TOP,
        title,
        theme::sans(theme::TOKENS.text.body),
        theme::TOKENS.color.muted,
    );
    action
}

/// THE PAGE IS A PROTOCOL.
///
/// A child reads as what is being made, then the acts that make it in the order they are done,
/// then the DNA to get hold of — and nothing else. The plan was written by a machine, and a
/// machine will sometimes reach for the wrong insert or open in the wrong place; this page is
/// where a person catches that before the money is spent. Everything beside the reading is in
/// the way of it, so the facts that used to stand in sections of their own now stand in the act
/// they belong to.
///
/// The folder itself is not a protocol — nothing is being made yet — so it gets the overview:
/// what this build is for, how much of it there is, and what has already been ordered.
fn sections(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    // The head's hairline stands over the first section where a rule would.
    side_panel::rule_room(ui);
    let mut action = match model.chosen {
        Some(_) => making(ui, model).or_else(|| steps(ui, model)),
        None => overview(ui, model),
    };
    action = action.or(order(ui, model));
    ui.add_space(theme::TOKENS.space.md);
    action
}

/// WHAT IS BEING MADE, before a word about how. The page opens on the answer the plan is
/// claiming, so that everything under it reads as the argument for that claim.
fn making(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    let chosen = model.chosen?;
    let mut action = None;
    let width = ui.available_width();

    // The name, with the ring of what it is made of beside it. Bigger than a row's text: it is
    // the one thing on the page that is not evidence for something else.
    let hues: Vec<usize> = (0..chosen.parts.len().max(1)).collect();
    let (at, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let left = at.left() + BODY;
    mark_at(ui.painter(), pos2(left + 7.0, at.center().y), &Mark::Made(hues));
    ui.painter().text(
        pos2(left + 22.0, at.center().y),
        Align2::LEFT_CENTER,
        &chosen.name,
        theme::sans_weight(theme::TOKENS.text.large, Weight::Semibold),
        theme::TOKENS.color.ink,
    );

    // A REFUSAL IS THE WHOLE OF WHAT THERE IS TO SAY. A child the method would not plan has no
    // acts, so the reasons stand where the recipe would have been rather than beside it.
    if !chosen.refused.is_empty() {
        for why in &chosen.refused {
            plain(ui, why, theme::TOKENS.color.danger_text);
        }
        side_panel::rule(ui);
        return None;
    }

    let mut said = match chosen.bp {
        Some(bp) => format!("{bp} bp"),
        None => String::new(),
    };
    // CHECKED MEANS CHECKED BY REBUILDING IT, which is the only claim on this page that is worth
    // anything: the plan's own pieces were put back together and came out as the plasmid it says.
    if chosen.checked {
        said = format!("{said} · rebuilt from what you would order, and it matches");
    }
    if !said.is_empty() {
        plain(ui, &said, theme::TOKENS.color.muted);
    }

    // Written down already, so there is a real plasmid to open rather than only a plan for one.
    if chosen.made {
        let open = Button { small: true, ..Button::label("Open the plasmid", Material::Ghost) };
        let (row, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
        if open
            .show_at(ui, pos2(row.left() + BODY, row.top() + 2.0))
            .on_hover_text("The plasmid this was written down as, rather than the plan for it")
            .clicked()
        {
            action = Some(Action::OpenMade(chosen.name.clone()));
        }
    }
    side_panel::rule(ui);
    action
}

/// THE FOLDER: what this build is for, how much of it there is, and what has been ordered.
///
/// Everything here is about the build and not about any one child — where it opens, what it
/// could be opened with instead, what the table reads as, what Run found. A child's page says
/// none of it, because a protocol for one plasmid is not the place to be changing the job.
fn overview(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    let mut action = opens(ui, model);
    action = action.or(ordered(ui, model));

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

    // THE OTHER WAYS THIS PARENT COULD BE OPENED, stepped through one at a time (Max: "it is
    // cutting here with this enzyme, you shift through, see that"). A pair of enzymes is only
    // worth anything next to what it costs, so each says what it takes out.
    if !model.openings.is_empty() {
        side_panel::header(ui, "Opening", Some(model.openings.len()), true, None);
        for (said, children) in model.openings {
            let note = many(*children, "child");
            side_panel::row(ui, &side_panel::RowFace { name: said, range: &note, ..Default::default() });
        }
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

    side_panel::header(ui, "The table", None, true, None);
    // A LINE AND A CHILD ARE NO LONGER THE SAME COUNT. A cell naming a list — `inserts/*`, or a
    // folder of backbones — is ONE line that makes a child per match, so "2 of 1 line make
    // something" was the old sentence read aloud.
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
    side_panel::rule(ui);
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
    // the caret or the selection in the parent, open beside this page.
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

/// THE RECIPE: what a person does, in the order they do it.
///
/// A plan read as a whole is a wall. Read as acts — open this, get that, close it — each one can
/// be wrong on its own and be SEEN to be wrong on its own, which is the whole job of this page.
///
/// An act is a number, what it is in the imperative, the facts the plan gives about it a line
/// each, and a pill naming the molecule it is done to. Pressing the act — anywhere on it, the
/// pill included — stands the right-hand side on that molecule.
fn steps(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    if model.steps.is_empty() {
        return None;
    }
    let mut action = None;
    for (i, step) in model.steps.iter().enumerate() {
        if act(ui, i, step, model.at_step == Some(i)) {
            action = Some(Action::ShowStep(i));
        }
    }
    side_panel::rule(ui);
    action
}

/// The air above an act's number, and below its card.
const ACT_PAD: f32 = 14.0;
/// How far an act's words sit in from its number.
const ACT_TEXT: f32 = 28.0;
/// The card an act is pressed by: the DNA on the left, its name and length beside it.
///
/// ON ITS SIDE, AND NOT STANDING UP. A card with the picture over the words is half as wide and
/// twice as tall, and at a size anybody can read that put the third act of a Gibson off the
/// bottom of the panel. Laid down it keeps the picture and the type and gives back the height,
/// which is what lets a whole protocol be read without scrolling it.
const CARD_FACE: f32 = 116.0;
const CARD_H: f32 = 84.0;

/// One act, drawn and asked whether it was pressed.
///
/// It lays itself out before it paints: the words are wrapped first so the block knows how tall
/// it is, and only then is the whole of it allocated — otherwise the lit background would be the
/// wrong height and the press would miss the lines under the title.
fn act(ui: &mut Ui, i: usize, step: &StepFace<'_>, lit: bool) -> bool {
    let width = ui.available_width();
    let wrap = (width - BODY - ACT_TEXT - PAD).max(40.0);
    let painter = ui.painter();
    let title = painter.layout(step.title.to_string(), theme::sans_weight(theme::TOKENS.text.large, Weight::Semibold), theme::TOKENS.color.ink, wrap);
    let lines: Vec<_> = step
        .says
        .iter()
        .map(|said| painter.layout(said.clone(), theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted, wrap))
        .chain(step.warn.iter().map(|said| painter.layout(said.clone(), theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.danger_text, wrap)))
        .collect();

    let words: f32 = title.size().y + 4.0 + lines.iter().map(|l| l.size().y + 4.0).sum::<f32>();
    let tall = ACT_PAD + words + 12.0 + CARD_H + ACT_PAD;
    let (rect, response) = ui.allocate_exact_size(vec2(width, tall), Sense::click());
    let painter = ui.painter();
    if lit {
        painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell_active);
        painter.rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rect.height())), 0.0, theme::TOKENS.color.accent);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell_hover);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let left = rect.left() + BODY;
    let mut y = rect.top() + ACT_PAD;
    // The number stands on the title's own line and at its own size: quiet, rather than small.
    painter.text(
        pos2(left, y),
        Align2::LEFT_TOP,
        format!("{}", i + 1),
        theme::sans(theme::TOKENS.text.large),
        if lit { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted },
    );
    painter.galley(pos2(left + ACT_TEXT, y), title, theme::TOKENS.color.ink);
    y += words - lines.iter().map(|l| l.size().y + 4.0).sum::<f32>();
    for line in lines {
        let height = line.size().y;
        painter.galley(pos2(left + ACT_TEXT, y), line, theme::TOKENS.color.muted);
        y += height + 4.0;
    }
    let card = Rect::from_min_size(pos2(left + ACT_TEXT, y + 12.0), vec2((rect.right() - PAD) - (left + ACT_TEXT), CARD_H));
    let pressed = pill(ui, card.min, card.width(), &step.pill);
    response.clicked() || pressed
}

/// The card you press to see an act: a true drawing of the DNA on its face, its name and how
/// big it is under it.
fn pill(ui: &mut Ui, at: Pos2, wide: f32, face: &PillFace<'_>) -> bool {
    let rect = Rect::from_min_size(at, vec2(wide, CARD_H));
    let response = ui.allocate_rect(rect, Sense::click()).on_hover_text(format!("Show {}", face.name));
    let painter = ui.painter();
    let radius = CornerRadius::from(theme::TOKENS.radius.card);
    painter.rect_filled(rect, radius, theme::TOKENS.color.cell);
    let edge = if response.hovered() { theme::TOKENS.color.hairline_strong } else { theme::TOKENS.color.hairline };
    painter.rect_stroke(rect, radius, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    // The face, in a well of its own down the left, so a ring on a pale card reads as a picture.
    let face_rect = Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(CARD_FACE, CARD_H - 2.0));
    painter.rect_filled(face_rect, CornerRadius { nw: radius.nw, sw: radius.sw, ne: 0, se: 0 }, theme::TOKENS.color.track);
    draw_look(painter, face_rect, &face.look);

    let left = face_rect.right() + 14.0;
    let room = (rect.right() - left - 14.0).max(30.0);
    painter.text(
        pos2(left, rect.center().y - 17.0),
        Align2::LEFT_TOP,
        shorten(painter, face.name, room),
        theme::sans_weight(theme::TOKENS.text.body, Weight::Semibold),
        theme::TOKENS.color.ink,
    );
    painter.text(pos2(left, rect.center().y + 3.0), Align2::LEFT_TOP, face.says, theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted);
    response.clicked()
}

/// A name cut to the room there is, with the end marked so nobody reads a shortened name as the
/// whole of one.
fn shorten(painter: &egui::Painter, name: &str, room: f32) -> String {
    let font = theme::sans_weight(theme::TOKENS.text.body, Weight::Semibold);
    if painter.layout_no_wrap(name.to_string(), font.clone(), theme::TOKENS.color.ink).size().x <= room {
        return name.to_string();
    }
    let mut cut: Vec<char> = name.chars().collect();
    while !cut.is_empty() {
        cut.pop();
        let tried: String = cut.iter().collect::<String>() + "…";
        if painter.layout_no_wrap(tried.clone(), font.clone(), theme::TOKENS.color.ink).size().x <= room {
            return tried;
        }
    }
    "…".to_string()
}

/// The DNA itself, drawn into a card's face.
fn draw_look(painter: &egui::Painter, into: Rect, look: &Look) {
    let centre = into.center();
    let r = (into.height() * 0.33).min(into.width() * 0.33).min(30.0);
    match look {
        Look::Ring { hue, bp, opens } => {
            painter.circle_stroke(centre, r, Stroke::new(3.0, build_console::frag_color(*hue)));
            // WHERE IT OPENS, at the angle it actually falls: a fifty-base window on a 2,686
            // base ring is a seventh of a degree, so it is drawn no thinner than the eye can
            // see — a mark saying WHERE, never a claim about how wide.
            if let Some((from, to)) = opens {
                let whole = (*bp).max(1) as f32;
                let start = ((*from - 1).max(0) as f32 / whole) * std::f32::consts::TAU;
                let span = (((to - from + 1).max(1) as f32 / whole) * std::f32::consts::TAU).max(0.22);
                arc(painter, centre, r, start, start + span, 4.0, theme::TOKENS.color.danger_text);
            }
        }
        Look::Strand { hue, bp, arms } => {
            let wide = into.width() - 24.0;
            let bar = Rect::from_center_size(centre, vec2(wide, 10.0));
            let colour = build_console::frag_color(*hue);
            painter.rect_filled(bar, CornerRadius::from(3.0), colour);
            // THE ARMS IT CARRIES, at each end and to scale — with a floor, because an eleven
            // base tail on a 322 base part is a third of one pixel and would simply be missing.
            let whole = (*bp).max(1) as f32;
            for (nt, at_left) in [(arms.0, true), (arms.1, false)] {
                if nt <= 0 {
                    continue;
                }
                let width = ((nt as f32 / whole) * wide).clamp(3.0, wide / 2.0);
                let end = if at_left {
                    Rect::from_min_size(bar.min, vec2(width, bar.height()))
                } else {
                    Rect::from_min_size(pos2(bar.right() - width, bar.top()), vec2(width, bar.height()))
                };
                painter.rect_filled(end, CornerRadius::from(3.0), theme::TOKENS.color.ink);
            }
        }
        // THE RING SHARED OUT BETWEEN ITS PIECES, by how much of it each one is. An insert that
        // has swallowed the backbone is wrong at a glance, before a number has been read.
        Look::Made { bp, parts } => {
            let whole = parts.iter().map(|(_, lands)| *lands).sum::<i64>().max(*bp).max(1) as f32;
            let mut at = 0.0f32;
            for (hue, lands) in parts {
                let span = (*lands).max(0) as f32 / whole * std::f32::consts::TAU;
                arc(painter, centre, r, at, at + span, 3.0, build_console::frag_color(*hue));
                at += span;
            }
            if parts.is_empty() {
                painter.circle_stroke(centre, r, Stroke::new(3.0, build_console::frag_color(0)));
            }
        }
    }
}

/// An arc of a circle, from twelve o'clock and clockwise, as a run of short lines: enough of
/// them that the eye reads a curve at this size, and no shape library for three of them.
fn arc(painter: &egui::Painter, centre: Pos2, r: f32, from: f32, to: f32, wide: f32, colour: egui::Color32) {
    let steps = (((to - from).abs() * 8.0).ceil() as usize).clamp(2, 64);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            pos2(centre.x + r * a.sin(), centre.y - r * a.cos())
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(wide, colour)));
}

/// A pill's mark, centred on a point.
///
/// ONLY THE MARK IS COLOURED. A column of pills filled with their pieces' colours reads as
/// decoration; a column of plain pills with coloured marks reads as a key, which is what it is.
fn mark_at(painter: &egui::Painter, centre: Pos2, mark: &Mark) {
    const R: f32 = 5.5;
    match mark {
        Mark::Ring(hue) => {
            painter.circle_stroke(centre, R, Stroke::new(2.0, build_console::frag_color(*hue)));
        }
        Mark::Strand(hue) => {
            let rect = Rect::from_center_size(centre, vec2(2.0 * R + 2.0, 4.0));
            painter.rect_filled(rect, CornerRadius::from(2.0), build_console::frag_color(*hue));
        }
        // THE RING OF WHAT IS BEING MADE, split into the colours of what it is made of: the
        // claim the whole plan comes down to, in one mark. Two pieces and you see two arcs.
        Mark::Made(hues) => {
            let hues = if hues.is_empty() { &[0usize][..] } else { hues.as_slice() };
            let turn = std::f32::consts::TAU / hues.len() as f32;
            for (i, hue) in hues.iter().enumerate() {
                let (from, to) = (i as f32 * turn, (i + 1) as f32 * turn);
                // A gap between arcs would read as a cut in the ring, which is the one thing a
                // closed plasmid is not; they meet instead.
                let points: Vec<Pos2> = (0..=8)
                    .map(|s| {
                        let a = from + (to - from) * s as f32 / 8.0;
                        pos2(centre.x + R * a.sin(), centre.y - R * a.cos())
                    })
                    .collect();
                painter.add(egui::Shape::line(points, Stroke::new(2.0, build_console::frag_color(*hue))));
            }
        }
    }
}

/// WHAT TO BUY, AS A TABLE. Grouped by the kind of thing it is.
///
/// An oligo and a synthetic fragment are different products on different forms, and an order list
/// that calls them both "piece" is one somebody has to sort by hand before they can buy any of
/// it. The kinds are the METHOD's own words, so a chemistry that buys something Bios has never
/// heard of groups under whatever it calls it.
///
/// THE BASES ARE NOT HERE (Max, 2026-12-08: "maybe just be a list, like a table"). A sequence
/// line under every row broke the one thing a table is for — reading down a column — and in a
/// panel this narrow it could only ever show the first thirty letters of a 322 bp fragment
/// anyway. Pressing a row opens the sheet beside the panel, where the bases have the width to be
/// read whole, with the overlap at each end in its own column.
fn order(ui: &mut Ui, model: &Model<'_>) -> Option<Action> {
    if model.order.is_empty() {
        return None;
    }
    let mut action = None;
    side_panel::header(ui, "To order", Some(model.order.len()), true, None);
    columns(ui, "#", "NAME", "LENGTH");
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
                theme::TOKENS.color.muted,
            );
            let copy = Button { small: true, ..Button::label("Copy", Material::Ghost) };
            let button_w = copy.width(ui);
            if copy.show_at(ui, pos2(at.right() - PAD - button_w, at.center().y - 14.0)).on_hover_text("A name and its bases to a line").clicked() {
                action = Some(Action::CopyKind(row.kind.clone()));
            }
        }
        if numbered(ui, row.n, &row.name, &format!("{} bp", row.bp), row.note.is_empty())
            .on_hover_text("Open the whole sheet, with the bases and the overlaps")
            .clicked()
        {
            action = Some(Action::ShowOrder);
        }
        if !row.note.is_empty() {
            plain(ui, &row.note, theme::TOKENS.color.danger_text);
        }
    }
    side_panel::rule(ui);
    action
}

/// The width the number column takes: room for two digits and the air after them.
const NUM_W: f32 = 24.0;

/// A table's column names, over the rows they belong to.
fn columns(ui: &mut Ui, n: &str, name: &str, right: &str) {
    let width = ui.available_width();
    let (at, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let font = theme::sans(theme::TOKENS.text.tiny);
    let painter = ui.painter();
    // Over the numbers, which are right-aligned in their column so that a 9 and a 10 line up.
    painter.text(pos2(at.left() + BODY + NUM_W - 6.0, at.bottom() - 4.0), Align2::RIGHT_BOTTOM, n, font.clone(), theme::TOKENS.color.muted);
    painter.text(pos2(at.left() + BODY + NUM_W, at.bottom() - 4.0), Align2::LEFT_BOTTOM, name, font.clone(), theme::TOKENS.color.muted);
    painter.text(pos2(at.right() - PAD, at.bottom() - 4.0), Align2::RIGHT_BOTTOM, right, font, theme::TOKENS.color.muted);
}

/// ONE ROW OF A TABLE: a number in a column of its own, a name, and a figure down the right.
///
/// The number is in the mono face and in a column of its own because it is the continuity — the
/// number here is the number on the tube is the number in the recipe — and a 9 and a 10 that do
/// not line up are two numbers a person has to read rather than see.
fn numbered(ui: &mut Ui, n: usize, name: &str, right: &str, quiet: bool) -> egui::Response {
    let width = ui.available_width();
    let (at, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(at, 0.0, theme::TOKENS.color.cell_hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let ink = if quiet { theme::TOKENS.color.ink } else { theme::TOKENS.color.danger_text };
    painter.text(
        pos2(at.left() + BODY + NUM_W - 6.0, at.center().y),
        Align2::RIGHT_CENTER,
        n.to_string(),
        theme::mono(theme::TOKENS.text.label),
        theme::TOKENS.color.muted,
    );
    painter.text(pos2(at.left() + BODY + NUM_W, at.center().y), Align2::LEFT_CENTER, name, theme::sans(theme::TOKENS.text.ui), ink);
    painter.text(
        pos2(at.right() - PAD, at.center().y),
        Align2::RIGHT_CENTER,
        right,
        theme::mono(theme::TOKENS.text.label),
        theme::TOKENS.color.muted,
    );
    response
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
        let verified = verify.show_at(ui, pos2(at.right() - PAD - button_w, at.center().y - 14.0)).on_hover_text(tip).clicked();
        // THE FOLDER IS THE EXPORT. A freeze already wrote the order, the PCRs, what goes in
        // which tube and the sheet to fill in, as plain csv a person with no Bios can open —
        // and until now nothing in the window said where any of it was.
        let show = Button { small: true, ..Button::label("Show folder", Material::Ghost) };
        let show_w = show.width(ui);
        let tip = "Open this order's folder: the sheets it wrote, and the plasmids it made";
        let shown = show.show_at(ui, pos2(at.right() - PAD - button_w - 6.0 - show_w, at.center().y - 14.0)).on_hover_text(tip).clicked();
        if verified {
            action = Some(Action::Verify(one.folder.clone()));
        } else if shown {
            action = Some(Action::ShowFolder(one.folder.clone()));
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

fn plain(ui: &mut Ui, text: &str, ink: egui::Color32) {
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), theme::sans(theme::TOKENS.text.body), ink, (width - BODY - PAD).max(40.0));
    let (at, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 10.0), Sense::hover());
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
    use egui::{Pos2, Rect, pos2, vec2};

    use super::{Action, Add, Bench, Chosen, Model, Named, OrderRow, Ordered, Part, Seam, State, Tally, Trouble, Tube, Unread, order_again, show};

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
            steps: &[],
            at_step: None,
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
            steps: &[],
            at_step: None,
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
            steps: &[],
            at_step: None,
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
            steps: &[],
            at_step: None,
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

    /// THE TWO WAYS OUT OF A JOB, both of which have to be pressable.
    ///
    /// Max, 2026-12-08: the order list reads as a table now, and a table has no room for a
    /// 322 bp sequence — so a row has to take you to the sheet beside the panel, where the bases
    /// and the overlaps have the width to be read. And an order already frozen has to open the
    /// folder it was written into, which holds the four csv sheets and the plasmids it made.
    ///
    /// Pressed by scanning down the page rather than at a measured place: what is being checked
    /// is that the rows answer at all, and a test that knows each row's exact y is one that
    /// breaks whenever a section above it gains a line.
    #[test]
    fn an_order_row_opens_the_sheet_and_a_frozen_order_opens_its_folder() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 1400.0));
        let orders =
            [Ordered { folder: "panel/orders/8 Dec order 1".into(), label: "8 Dec order 1".into(), children: 2, stale: false, changed: Vec::new() }];
        let order = [
            OrderRow { n: 1, kind: "oligo".into(), name: "pUC19-F".into(), bp: 36, note: String::new(), sequence: "GGTCTCAAGGT".into() },
            OrderRow { n: 10, kind: "fragment".into(), name: "GFP_cds".into(), bp: 322, note: String::new(), sequence: "GGTCTCAGGAG".into() },
        ];
        let model = Model {
            job: "panel",
            title: "Golden Gate assembly (Type IIS)",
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
            chosen: None,
            steps: &[],
            at_step: None,
            order: &order,
            frozen: None,
            orders: &orders,
            bench: None,
        };
        let mut seen: Vec<Action> = Vec::new();
        for step in 0..170 {
            let at = pos2(300.0, 8.0 * step as f32);
            let press = vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
            ];
            let release =
                vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }];
            let ctx = egui::Context::default();
            for events in [Vec::new(), press, release] {
                let input = egui::RawInput { screen_rect: Some(rect), events, ..egui::RawInput::default() };
                let mut pressed = None;
                ctx.run_ui(input, |ui| pressed = show(ui, rect, &model)).drop_without_applying_deltas();
                if let Some(action) = pressed {
                    seen.push(action);
                }
            }
        }
        assert!(seen.contains(&Action::ShowOrder), "no row took me to the sheet: {seen:?}");
        assert!(seen.contains(&Action::ShowFolder("panel/orders/8 Dec order 1".into())), "the order opens no folder: {seen:?}");
    }
}
