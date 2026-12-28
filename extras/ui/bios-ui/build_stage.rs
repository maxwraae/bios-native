//! Build's own drawing surface: one stage at a time, drawn as linear DNA.
//!
//! The Build place used to put a plasmid editor on this side of the window, which meant a build
//! was looked at through a view that knows nothing about builds: a ring with a four-pixel band on
//! it, and letters twelve hundred bases from the thing you pressed. The questions a person
//! actually has here — where does this open, what am I replacing, what am I buying, does it join
//! — are questions about PIECES, and pieces want a stage of their own.
//!
//! One stage shows one thing. Its head is one row with the build panel's beside it, which names
//! the build and its method, so a stage's head says only what this stage is: each thing is said
//! once across the window.
//!
//! The geometry is [`bios_layout::overview::stage`]: a shared ruler in bases that no molecule
//! owns, so a base is the same width on the backbone as it is on the fragment lying over it.

use bios_core::Construct;
use bios_layout::overview::labels::{RowItem, pack_rows};
use bios_layout::overview::stage::{self, Lane, Place};
use egui::{Align2, Color32, Rect, Sense, Ui, pos2, vec2};

use crate::primitives::{Button, Material, baseline_of, on_baseline};
use crate::{map, theme};

/// One piece standing on the stage.
pub struct Piece<'a> {
    /// The molecule itself, so the real map draws its features, ticks and cut marks. A fragment
    /// nobody has saved is an in-memory `Construct` like any other.
    pub dna: &'a Construct,
    /// Where its first base sits on the shared ruler. Negative where it reaches back over a
    /// neighbour, which is what a homology arm does.
    pub at: i64,
    /// Which tier, or `None` to let the stage pack it clear of what it overlaps.
    pub tier: Option<usize>,
    /// What leaves this piece, washed: half-open `[up, down)`.
    pub dim: Option<(i64, i64)>,
    /// Its own colour, which says WHICH piece it is.
    pub ink: Color32,
    pub label: &'a str,
    /// What it is, in a few words: "5,709 bp · amplified off pdf1058".
    pub note: &'a str,
    /// Oligos lying on it, where the plan says they anneal.
    pub primers: &'a [Mark<'a>],
    /// How far this piece has yet to travel to close the gap: at `t` of 0 it stands this many
    /// bases further along the ruler than it ends up. 0 for a piece that does not move.
    pub closes: i64,
    /// Draw the coordinate numbers under it. Off on a stage whose ruler is not this piece's own
    /// numbering, where they would say 1 under one piece and 400 under its neighbour and mean
    /// two different things by it.
    pub ruler: bool,
}

/// Something lying on a piece at a place of its own: an oligo on the plasmid it primes.
pub struct Mark<'a> {
    pub name: &'a str,
    /// 0-based inclusive on the piece's own bases.
    pub from: i64,
    pub to: i64,
    pub forward: bool,
    pub note: &'a str,
}

/// What the stage is drawn from.
pub struct Model<'a> {
    /// The method's sentence.
    pub about: &'a str,
    /// What THIS stage is, and the line under it.
    pub heading: &'a str,
    pub says: &'a str,
    /// Which molecule this is — "pdf1058 · 6018 bp · circular" — written once above the
    /// drawing. Empty on a stage of several pieces, where each one is named on its own lane.
    pub caption: &'a str,
    pub pieces: &'a [Piece<'a>],
    /// What this costs that a list of pieces does not show: features the opening destroys. Said
    /// in red under the head, because it is the one thing here that might stop somebody.
    pub costs: &'a str,
    /// How many ways there are to step through here. 1 or 0 means there is nothing to step to,
    /// and the arrows are neither drawn nor listened for.
    pub steps: usize,
    /// The junctions, on the shared ruler. Empty on a stage that is not an assembly.
    pub seams: &'a [Seam<'a>],
    /// The window onto the shared ruler.
    pub window: stage::Window,
    /// HOW FAR THROUGH THE MOTION THAT EXPLAINS THE METHOD: 0 is the parent as it stands, with
    /// the stretch that leaves still in place; 1 is that stretch gone and the pieces closed over
    /// the gap. Anything between is the step from one to the other, which teaches a Gibson
    /// better than the paragraph at the top of the page does.
    ///
    /// It costs nothing extra because the stage works in bases: a piece's place and its length
    /// are two numbers, and easing them is arithmetic the layout was going to do anyway.
    pub t: f32,
}

/// One junction where two pieces are joined, on the shared ruler.
pub struct Seam<'a> {
    pub at: i64,
    pub bp: i64,
    pub tm: Option<f64>,
    /// The bases the two pieces share. Written out once the junction is wide enough on screen to
    /// hold them, which is the whole reason for being able to zoom in on one: a number tells you
    /// there is an overlap, the letters are what let you check it.
    pub reads: &'a str,
}

/// One row of a list stage: a thing to buy, or a thing going in.
pub struct Row<'a> {
    /// Pressing it means something. A thing to buy is just a thing to buy; a thing that has been
    /// MADE has an assembly behind it, and that is worth going to.
    pub press: bool,
    pub n: i64,
    pub kind: &'a str,
    pub name: &'a str,
    pub bp: i64,
    /// What there is to say under the row: a recipe, or something that wants looking at.
    pub note: &'a str,
    /// The bases at each end that are a copy of a neighbour — the overlaps, in columns of their
    /// own so a design can be checked in a spreadsheet rather than by counting letters. Empty
    /// where the thing has none, such as an oligo.
    pub left: &'a str,
    pub right: &'a str,
    /// The note is a WARNING rather than a remark. Red is for the things that might stop you —
    /// a fragment under a supplier's floor, a parent that has moved since the order — and a
    /// recipe printed in the same colour teaches a person to stop reading the red.
    pub warn: bool,
    pub sequence: &'a str,
}

/// A LIST STAGE: rows of things, with their bases.
///
/// Four columns and no more, because four is what an order form takes: the number on the tube,
/// what it is, how long, and the bases. The sequence is the column that cannot be got anywhere
/// else, so it gets the room that is left and ends in an ellipsis rather than being cut off
/// mid-letter — a sequence stopping in the middle of a base reads as a fault in the drawing.
pub fn rows(ui: &mut Ui, rect: Rect, heading: &str, says: &str, list: &[Row<'_>]) -> Option<usize> {
    table(ui, rect, heading, says, list, false).0
}

/// What the person asked of an order table.
pub enum Took {
    /// This text, on the clipboard.
    Copy(String),
    /// Write the whole job out as a workbook they pick the place for.
    Save,
}

/// THE SAME LIST AS A TABLE YOU CAN TAKE AWAY.
///
/// An order list is read in Bios and then bought somewhere else, so the thing it has to be good
/// at is leaving: four columns, tab-separated, straight into a spreadsheet. The columns are the
/// ones a person checks a design by — what it is called, the overlap at each end, and the bases
/// to paste into the supplier's form.
///
/// Copy and Save are not the same door. Copy is this list, for pasting into a supplier's box;
/// Save is the whole job — what to buy, what to make first, what goes in which tube and what to
/// weigh when it turns up — as one workbook, which is what you take to the bench.
pub fn order_table(ui: &mut Ui, rect: Rect, heading: &str, says: &str, list: &[Row<'_>]) -> Option<Took> {
    table(ui, rect, heading, says, list, true).1
}

/// What `order_table` puts on the clipboard: a header and a row per thing, tabs between.
pub fn as_tsv(list: &[Row<'_>]) -> String {
    let mut out = String::from("name\tleft\tright\tsequence\n");
    for row in list {
        out.push_str(&format!("{}\t{}\t{}\t{}\n", row.name, row.left, row.right, row.sequence));
    }
    out
}

fn table(ui: &mut Ui, rect: Rect, heading: &str, says: &str, list: &[Row<'_>], copy: bool) -> (Option<usize>, Option<Took>) {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    head_of(ui, Rect::from_min_size(rect.min, vec2(rect.width(), HEAD_H)), heading, says);
    let mut took = None;
    if copy && !list.is_empty() {
        let y = rect.top() + theme::TOKENS.size.stage_says_y;
        let button = Button { small: true, ..Button::label("Copy for a spreadsheet", Material::Ghost) };
        let at = pos2(rect.right() - PAD - button.width(ui), y);
        if button.show_at(ui, at).on_hover_text("Name, both overlaps and the bases, tab-separated: paste it straight into Excel.").clicked() {
            took = Some(Took::Copy(as_tsv(list)));
        }
        // THE WHOLE JOB AS A FILE. The clipboard holds what to buy and nothing about what to do
        // with it, and a plan that cannot leave Bios is one somebody retypes.
        let save = Button { small: true, ..Button::label("Save…", Material::Ghost) };
        let save_at = pos2(at.x - 6.0 - save.width(ui), y);
        let tip = "One spreadsheet with four tabs: what to buy, what to make first, what goes in which tube, and what to weigh when it arrives";
        if save.show_at(ui, save_at).on_hover_text(tip).clicked() {
            took = Some(Took::Save);
        }
    }
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + HEAD_H), rect.max);
    let painter = ui.painter().with_clip_rect(body);
    let (num, name_w, bp_w) = (40.0, 220.0, 70.0);
    let x = body.left() + PAD;
    // THE OVERLAP COLUMNS HOLD THEIR PLACE on every row once any row has one, as the copied
    // table's empty cells do: an oligo's bases starting where a fragment's overlaps start would
    // put two different things under one heading.
    let arms = list.iter().any(|row| !row.left.is_empty() || !row.right.is_empty());
    let arms_at = x + num + name_w + bp_w + 16.0;
    let bases_at = if arms { arms_at + 2.0 * ARM_W } else { arms_at };
    let mut y = body.top() + 14.0;
    if copy && !list.is_empty() {
        // The order is read as columns and pasted into a spreadsheet as columns, so its columns
        // are named, in the words the copied table's own header uses. Each overlap's name is in
        // that overlap's colour, which is the key to the colours below it.
        let font = theme::sans(theme::TOKENS.text.small);
        painter.text(pos2(x, y), Align2::LEFT_TOP, "#", font.clone(), theme::TOKENS.color.muted);
        painter.text(pos2(x + num, y), Align2::LEFT_TOP, "Name", font.clone(), theme::TOKENS.color.muted);
        painter.text(pos2(x + num + name_w + bp_w, y), Align2::RIGHT_TOP, "Length", font.clone(), theme::TOKENS.color.muted);
        if arms {
            let overlaps = [
                (
                    "Left",
                    theme::TOKENS.color.sana_orange,
                    "The bases at its left end that are a copy of the piece before it: the overlap it joins by",
                ),
                (
                    "Right",
                    theme::TOKENS.color.sana_indigo,
                    "The bases at its right end that are a copy of the piece after it: the overlap it joins by",
                ),
            ];
            for (k, (word, tint, tip)) in overlaps.into_iter().enumerate() {
                let said = painter.text(pos2(arms_at + k as f32 * ARM_W, y), Align2::LEFT_TOP, word, font.clone(), tint);
                ui.interact(said, ui.scope_id().with(("overlap", k)), Sense::hover()).on_hover_text(tip);
            }
        }
        painter.text(pos2(bases_at, y), Align2::LEFT_TOP, "Sequence", font, theme::TOKENS.color.muted);
        y += 22.0;
    }
    let mut last = "";
    let mut pressed = None;
    let letter = painter.layout_no_wrap("A".to_string(), theme::mono(theme::TOKENS.text.label), theme::TOKENS.color.ink).size().x;
    let dots = painter.layout_no_wrap("…".to_string(), theme::mono(theme::TOKENS.text.label), theme::TOKENS.color.ink).size().x;
    for (i, row) in list.iter().enumerate() {
        if y > body.bottom() - 20.0 {
            painter.text(pos2(body.left() + PAD, y), Align2::LEFT_TOP, "…", theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.muted);
            break;
        }
        // A heading per kind: an oligo and a synthetic fragment are different products on
        // different forms, and one list calling both "piece" is one somebody sorts by hand.
        if row.kind != last {
            last = row.kind;
            if !last.is_empty() {
                // A kind is pluralised ("oligo" → "oligos"); a name is not ("1 Dec order 1" is
                // not "1 Dec order 1s"). A name is one that already has a space in it.
                let says = if last.contains(' ') { last.to_string() } else { plural(last) };
                painter.text(pos2(body.left() + PAD, y), Align2::LEFT_TOP, says, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.ink);
                y += 22.0;
            }
        }
        // A ROW PRESSES WHERE IT IS DRAWN. What a listed thing is made of is the question
        // somebody has in front of a list of made things, and it is one press away.
        if row.press {
            let over = Rect::from_min_max(pos2(body.left(), y - 3.0), pos2(body.right(), y + 17.0));
            let hit = ui.interact(over, ui.scope_id().with(("row", i)), Sense::click());
            if hit.hovered() {
                painter.rect_filled(over, 0.0, theme::TOKENS.color.row_hover);
            }
            if hit.clicked() {
                pressed = Some(i);
            }
        }
        painter.text(pos2(x, y), Align2::LEFT_TOP, format!("{}", row.n), theme::mono(theme::TOKENS.text.small), theme::TOKENS.color.muted);
        let name = crate::session_nav::clip(ui, row.name, &theme::sans(theme::TOKENS.text.ui), name_w - 8.0);
        painter.text(pos2(x + num, y), Align2::LEFT_TOP, name, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.ink);
        painter.text(
            pos2(x + num + name_w + bp_w, y),
            Align2::RIGHT_TOP,
            format!("{} bp", row.bp),
            theme::mono(theme::TOKENS.text.small),
            theme::TOKENS.color.muted,
        );
        // THE TWO OVERLAPS, each in a column of its own. They are inside the sequence as well,
        // and that is the point: pulled out, a design is checked by reading down a column
        // instead of by counting letters along a line.
        if arms {
            for (k, (arm, tint)) in
                [(row.left, theme::TOKENS.color.sana_orange), (row.right, theme::TOKENS.color.sana_indigo)].into_iter().enumerate()
            {
                let galley = painter.layout_no_wrap(ends(arm), theme::mono(theme::TOKENS.text.small), tint);
                painter.galley(pos2(arms_at + k as f32 * ARM_W, y), galley, tint);
            }
        }
        let room = (body.right() - PAD - bases_at).max(40.0);
        let bases = elided(row.sequence, room, letter, dots);
        painter.text(pos2(bases_at, y), Align2::LEFT_TOP, bases, theme::mono(theme::TOKENS.text.label), theme::alpha(theme::TOKENS.color.ink, 0.72));
        y += 20.0;
        if !row.note.is_empty() {
            let ink = if row.warn { theme::TOKENS.color.danger_text } else { theme::TOKENS.color.muted };
            let galley = painter.layout(row.note.to_string(), theme::sans(theme::TOKENS.text.small), ink, (body.width() - 2.0 * PAD - num).max(60.0));
            let tall = galley.size().y;
            painter.galley(pos2(x + num, y), galley, ink);
            y += tall + 4.0;
        }
    }
    (pressed, took)
}

/// ONE PIECE OF DNA, DRAWN THE WAY BIOS DRAWS DNA.
///
/// The editor's own rows, over a construct that may never have been a file: an insert written
/// into a cell of the table is bases and nothing else, and this is the one place they can be
/// read. Letters, both strands, the numbering down the side — the renderer every other plasmid
/// in Bios gets, rather than a bar with a length beside it.
///
/// Gives back the bases when Copy was pressed.
pub fn letters_of(ui: &mut Ui, rect: Rect, heading: &str, says: &str, dna: Option<&Construct>) -> Option<String> {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    head_of(ui, Rect::from_min_size(rect.min, vec2(rect.width(), HEAD_H)), heading, says);
    let dna = dna.filter(|c| !c.sequence.is_empty())?;
    let mut took = None;
    let button = Button { small: true, ..Button::label("Copy the bases", Material::Ghost) };
    let at = pos2(rect.right() - PAD - button.width(ui), rect.top() + theme::TOKENS.size.stage_says_y);
    if button.show_at(ui, at).on_hover_text("The whole sequence, to paste wherever you need it").clicked() {
        took = Some(dna.sequence.clone());
    }
    let body = Rect::from_min_max(pos2(rect.left() + PAD, rect.top() + HEAD_H + 12.0), pos2(rect.right() - PAD, rect.bottom() - PAD));
    let last = dna.sequence.len() as i64 - 1;
    crate::rows::draw_rows(&ui.painter().with_clip_rect(body), body, dna, 0, last);
    took
}

/// WHERE BUILD LANDS: the method in its own words, and the few numbers that say what this
/// particular build is. Not a form of fields and not an empty canvas — the first thing a person
/// sees in a place should tell them what they are looking at.
///
/// Its head is a stage's like any other: what this one is, and under it `says`, what the build
/// makes. It does not name the build or its method: the panel beside it does, on the same line,
/// and the same words side by side read as a mistake rather than as a title. The sentence is said
/// here and not in the panel too, where it stood beside this one word for word.
pub fn method(ui: &mut Ui, rect: Rect, says: &str, about: &str, lines: &[(String, String)]) {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    head_of(ui, Rect::from_min_size(rect.min, vec2(rect.width(), HEAD_H)), "How it works", says);
    let painter = ui.painter().with_clip_rect(rect);
    let mut y = rect.top() + HEAD_H + 24.0;
    let x = rect.left() + PAD;
    if !about.is_empty() {
        let galley =
            painter.layout(about.to_string(), theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.ink, (rect.width() - 2.0 * PAD).min(560.0));
        let tall = galley.size().y;
        painter.galley(pos2(x, y), galley, theme::TOKENS.color.ink);
        y += tall + 26.0;
    }
    for (name, said) in lines {
        // The name is smaller than what it names, so it stands on the same baseline rather than
        // the same top, where it would ride above the line it labels.
        let value = theme::sans(theme::TOKENS.text.body);
        let baseline = baseline_of(&painter, said, &value, y);
        painter.text(pos2(x + 120.0, y), Align2::LEFT_TOP, said, value, theme::TOKENS.color.ink);
        on_baseline(&painter, x, baseline, false, name, theme::sans(theme::TOKENS.text.small), theme::TOKENS.color.muted);
        y += 26.0;
    }
}

fn plural(kind: &str) -> String {
    match kind {
        "" => String::new(),
        k if k.ends_with('s') => k.to_string(),
        k => format!("{k}s"),
    }
}

/// What the stage was asked to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Look somewhere else on the ruler.
    Look(stage::Window),
    /// A piece was pressed.
    Pressed(usize),
    /// Step to another of the ways this could be done: −1 back, +1 on.
    Step(i64),
}

/// The head, which every stage wears.
const HEAD_H: f32 = theme::TOKENS.size.stage_head;
/// How much taller the head stands when it has a cost to report.
const HEAD_COSTS: f32 = 22.0;
/// How tall one piece's own band is: its axis, its features and its numbers.
const LANE_H: f32 = 92.0;
/// Air between one tier and the next. Less than a whole lane, because a lane above the ground
/// draws no coordinate numbers and so needs no room for them.
const TIER_GAP: f32 = -34.0;
/// Air down each side.
const PAD: f32 = theme::TOKENS.space.xxl;
/// Air at each end of the ruler, in bases, so a piece never touches the edge.
const PAD_BP: f64 = 40.0;
/// How far above its lane the caption stands. The lane's own top is air the opening's words
/// rise into, so this is measured from there.
const CAPTION_CLEAR: f32 = 6.0;

/// Draws the stage in `rect`. Says what was pressed.
pub fn show(ui: &mut Ui, rect: Rect, model: &Model<'_>) -> Option<Action> {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    let head_h = if model.costs.is_empty() { HEAD_H } else { HEAD_H + HEAD_COSTS };
    head_with(ui, Rect::from_min_size(rect.min, vec2(rect.width(), head_h)), model.heading, model.says, model.costs);
    let floor = Rect::from_min_max(pos2(rect.left(), rect.top() + head_h), rect.max);
    if model.pieces.is_empty() {
        return None;
    }
    let lanes: Vec<Lane> = model.pieces.iter().map(|p| eased(p, model.t)).collect();
    let board = stage::Stage {
        w: f64::from(floor.width()),
        // THE STAGE IS AS TALL AS WHAT IT DRAWS, not as tall as the column it is in. Given the
        // whole column, the ground tier sits on the floor of the window and is clipped by it,
        // which is a drawing hard against the bottom edge of the screen.
        h: f64::from(content_h(&lanes)),
        margin_x: f64::from(PAD),
        lane_h: f64::from(LANE_H),
        tier_gap: f64::from(TIER_GAP),
        up: true,
        min_lane_px: 3.0,
    };
    let staged = stage::layout_stage(&lanes, model.window, board);
    // Standing in the middle of the room it has, so a one-lane stage does not read as a drawing
    // that fell off the bottom of the window.
    let lift = ((floor.height() - staged.height as f32) / 2.0).max(0.0);
    // ABOVE THE DRAWING, NOT ON IT. Written on the lane's own baselines the name lay on the line
    // the primers and the cut are drawn on, and the length went behind the features; they are the
    // two facts that say which molecule this is, so they stand clear of everything else.
    if !model.caption.is_empty()
        && let Some(top) = staged.places.iter().filter(|p| p.visible).map(|p| p.top).min_by(f64::total_cmp)
    {
        let y = (floor.top() + lift + top as f32 - CAPTION_CLEAR).max(floor.top() + 24.0);
        ui.painter().with_clip_rect(floor).text(
            pos2(floor.left() + PAD, y),
            Align2::LEFT_BOTTOM,
            model.caption,
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.ink,
        );
    }

    let mut action = None;
    for (piece, place) in model.pieces.iter().zip(&staged.places) {
        if !place.visible {
            continue;
        }
        let band = Rect::from_min_max(
            pos2(floor.left(), floor.top() + lift + place.top as f32),
            pos2(floor.right(), floor.top() + lift + place.bottom as f32),
        );
        lane(ui, floor, band, piece, place, &staged.scale);
        // A piece is pressable where it is drawn, not across the whole band: two pieces on one
        // tier are two different things to press.
        let hit = Rect::from_min_max(pos2(floor.left() + place.x0 as f32, band.top()), pos2(floor.left() + place.x1 as f32, band.bottom()));
        if ui.interact(hit.intersect(floor), ui.scope_id().with(("piece", place.lane)), Sense::click()).clicked() {
            action = Some(Action::Pressed(place.lane));
        }
    }
    joins(ui, floor, lift, &staged, model.seams, model.t);
    action.or_else(|| looked(ui, floor, &staged, model)).or_else(|| stepped(ui, rect, model.steps))
}

/// ZOOMING IN IS HOW YOU GET TO THE DNA. The wheel pans along the molecule and ⌘-wheel or a
/// pinch zooms about the pointer, which is how every other map in Bios is driven, so the hands
/// already know it. Far enough in and the lanes stop being bars and become their bases.
fn looked(ui: &Ui, floor: Rect, staged: &stage::Staged, model: &Model<'_>) -> Option<Action> {
    if !ui.rect_contains_pointer(floor) {
        return None;
    }
    let (scroll, pinch, command) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command || i.modifiers.ctrl));
    let bounds = whole(model.pieces);
    let anchor = ui.input(|i| i.pointer.latest_pos()).map(|at| staged.scale.bp(f64::from(at.x - floor.left())));
    // A pinch arrives as a factor; ⌘ with the wheel is the same gesture spelled differently.
    let factor = if (pinch - 1.0).abs() > f32::EPSILON {
        Some(1.0 / f64::from(pinch))
    } else if command && scroll.y.abs() > 0.5 {
        Some((f64::from(-scroll.y) * 0.004).exp())
    } else {
        None
    };
    if let Some(factor) = factor {
        return Some(Action::Look(stage::zoom(model.window, factor, anchor, bounds, MIN_BP)));
    }
    // Plain scrolling slides along the ruler, in bases, so the speed is the same at every zoom.
    let along = if scroll.x.abs() > scroll.y.abs() { -scroll.x } else { -scroll.y };
    if along.abs() > 0.5 {
        let by = f64::from(along) * model.window.bp / f64::from(floor.width().max(1.0));
        return Some(Action::Look(stage::pan(model.window, by, bounds)));
    }
    None
}

/// ← and → walk the other ways of doing this. Keys rather than buttons: stepping is something
/// you do over and over while comparing, and a pair of arrows you have to aim at is a worse way
/// to compare two pictures than a key you can hold.
fn stepped(ui: &Ui, rect: Rect, steps: usize) -> Option<Action> {
    if steps <= 1 {
        return None;
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        pos2(rect.right() - PAD, rect.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        "← →",
        theme::sans(theme::TOKENS.text.ui),
        theme::TOKENS.color.muted,
    );
    let (back, on) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
    match (back, on) {
        (true, false) => Some(Action::Step(-1)),
        (false, true) => Some(Action::Step(1)),
        _ => None,
    }
}

/// THE JUNCTIONS, ruled down through every tier they pass.
///
/// A seam is not a thing on one piece; it is the place two pieces are held together, and the
/// bases both of them carry. Drawn as one line through the whole stack it says exactly that —
/// these ends meet HERE — and the temperature beside it is the number a person checks before
/// believing the assembly will close.
fn joins(ui: &Ui, floor: Rect, lift: f32, staged: &stage::Staged, seams: &[Seam<'_>], t: f32) {
    // A JUNCTION DOES NOT EXIST UNTIL THE PIECES MEET. Drawn at full strength while they are
    // still travelling, it marks a place nothing has reached yet; it arrives with them instead.
    let t = t.clamp(0.0, 1.0);
    if seams.is_empty() || t <= 0.01 {
        return;
    }
    let painter = ui.painter().with_clip_rect(floor);
    let (Some(top), Some(bottom)) =
        (staged.places.iter().map(|p| p.top).min_by(f64::total_cmp), staged.places.iter().map(|p| p.bottom).max_by(f64::total_cmp))
    else {
        return;
    };
    let (top, bottom) = (floor.top() + lift + top as f32, floor.top() + lift + bottom as f32);
    // Each junction's words are laid out before any is written: written one at a time, two
    // junctions a few bases apart put their temperatures through each other.
    let mut words = Vec::new();
    for (i, seam) in seams.iter().enumerate() {
        let x0 = floor.left() + staged.scale.x(seam.at as f64) as f32;
        let x1 = floor.left() + staged.scale.x((seam.at + seam.bp) as f64) as f32;
        if x1 < floor.left() || x0 > floor.right() {
            continue;
        }
        // The shared bases themselves, which is what the junction IS — never thinner than a
        // mark, because a 38 bp overlap on a 6 kb ruler is four pixels and still has to be seen.
        let wide = (x1 - x0).max(2.0);
        painter.rect_filled(Rect::from_min_max(pos2(x0, top), pos2(x0 + wide, bottom)), 0.0, theme::alpha(theme::TOKENS.color.ink, 0.10 * t));
        painter.vline(x0, top..=bottom, egui::Stroke::new(1.0, theme::alpha(theme::TOKENS.color.ink, 0.55 * t)));
        painter.vline(x0 + wide, top..=bottom, egui::Stroke::new(1.0, theme::alpha(theme::TOKENS.color.ink, 0.55 * t)));
        let says = match seam.tm {
            Some(tm) => format!("{} bp · {tm:.1} °C", seam.bp),
            None => format!("{} bp", seam.bp),
        };
        // HELD ON SCREEN. Written at the junction's middle, a label on a junction wider than the
        // window is written off the side of it — and zooming in on a junction is exactly when
        // its temperature is the number you came to read.
        let galley = painter.layout_no_wrap(says.clone(), theme::sans(theme::TOKENS.text.tiny), theme::alpha(theme::TOKENS.color.ink, t));
        let middle =
            (x0 + wide / 2.0 - galley.size().x / 2.0).clamp(floor.left() + 4.0, (floor.right() - galley.size().x - 4.0).max(floor.left() + 4.0));
        let seam_rect = Rect::from_min_max(pos2(x0 - 3.0, top), pos2(x0 + wide + 3.0, bottom + 4.0));
        words.push((i, middle, galley, says, seam_rect));
        // THE SHARED BASES THEMSELVES, once there is room for them. This is what a person zooms
        // in to see: the number says an overlap exists, the letters are what they check it by.
        if !seam.reads.is_empty() {
            let galley = painter.layout_no_wrap(seam.reads.to_string(), theme::mono(theme::TOKENS.text.tiny), theme::TOKENS.color.ink);
            if galley.size().x <= wide - 4.0 {
                painter.galley(
                    pos2(x0 + wide / 2.0 - galley.size().x / 2.0, top - galley.size().y - 3.0),
                    galley,
                    theme::alpha(theme::TOKENS.color.ink, t),
                );
            }
        }
    }
    let rows = seam_rows(&words.iter().map(|(_, middle, galley, ..)| (middle + galley.size().x / 2.0, galley.size().x)).collect::<Vec<_>>());
    for ((i, middle, galley, says, seam_rect), row) in words.into_iter().zip(rows) {
        match row {
            Some(row) => painter.galley(pos2(middle, bottom + 4.0 + row as f32 * SEAM_ROW_H), galley, theme::alpha(theme::TOKENS.color.ink, t)),
            // No row left for it: the junction is still ruled, and says its number to the
            // pointer rather than through its neighbour's.
            None => {
                ui.interact(seam_rect.intersect(floor), ui.scope_id().with(("seam", i)), Sense::hover()).on_hover_text(says);
            }
        }
    }
}

/// How many rows the junctions' words may stack into under the assembly before one is said on
/// hover instead, and how far apart those rows stand.
const SEAM_ROWS: usize = 2;
const SEAM_ROW_H: f32 = 13.0;

/// WHICH ROW EACH JUNCTION'S WORDS TAKE, given where each wants its middle and how wide it is:
/// `None` for one with no row left.
///
/// The temperature is the number a person checks before spending money on an assembly, so a
/// neighbour pushed to a second row costs less than two numbers printed through each other.
fn seam_rows(words: &[(f32, f32)]) -> Vec<Option<usize>> {
    let items: Vec<RowItem> =
        words.iter().enumerate().map(|(i, (x, w))| RowItem { id: i.to_string(), x: f64::from(*x), half: f64::from(*w) / 2.0, pri: 0.0 }).collect();
    let placed = pack_rows(&items, SEAM_ROWS, None);
    (0..words.len()).map(|i| placed.iter().find(|p| p.id == i.to_string()).map(|p| p.row)).collect()
}

/// One piece: its line, its name and what it is.
fn lane(ui: &Ui, floor: Rect, band: Rect, piece: &Piece<'_>, place: &Place, scale: &stage::Scale) {
    let painter = ui.painter();
    // The name sits above the piece's own left end, so it reads as that piece's label and not as
    // a heading for the row.
    // THE NAME SITS ON ITS OWN PIECE, not at the top of a band: tiers are packed close enough
    // to overlap, so a label measured from a band's edge lands on its neighbour's drawing.
    let x = (floor.left() + place.x0 as f32).max(floor.left() + PAD);
    let drawing = Rect::from_min_max(pos2(band.left(), band.top() + 34.0), band.max);
    let line = drawing.center().y;
    // Once the bases are showing they own the middle of the lane, so the writing stands clear of
    // them rather than across them.
    let clear = if scale.px_per_bp >= LETTERS_AT { 26.0 } else { 12.0 };
    if !piece.label.is_empty() {
        painter.text(pos2(x, line - clear), Align2::LEFT_BOTTOM, piece.label, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.ink);
    }
    let note = said_of(piece.note, place.floored);
    if !note.is_empty() {
        // One line, cut off at the edge rather than wrapped. A piece whose provenance is a
        // sentence, beginning near the right edge, otherwise spells itself down the screen one
        // letter at a time.
        let galley = painter.layout_no_wrap(note, theme::sans(theme::TOKENS.text.small), theme::TOKENS.color.muted);
        painter.with_clip_rect(floor).galley(pos2(x, line + clear), galley, theme::TOKENS.color.muted);
    }
    // THE PIECE ITSELF, as a body in its own colour — but only where there is nothing else to
    // see. A fragment nobody has saved carries no features, so the line map alone draws it as a
    // bare axis and a piece you cannot see is not a piece. A plasmid HAS features, and a slab
    // over them would hide the very thing it was opened to show.
    let bare = piece.dna.features.is_empty();
    let body = Rect::from_min_max(
        pos2((floor.left() + place.x0 as f32).max(floor.left()), drawing.center().y - 7.0),
        pos2((floor.left() + place.x1 as f32).min(floor.right()), drawing.center().y + 7.0),
    );
    // The bar gives way to the letters once they are legible: both at once is a smear.
    if bare && body.width() > 0.0 && scale.px_per_bp < LETTERS_AT {
        painter.rect_filled(body, egui::CornerRadius::from(theme::TOKENS.radius.bar), theme::alpha(piece.ink, 0.85));
    }
    let lane = map::LaneDraw {
        x0: place.x0 as f32,
        x1: place.x1 as f32,
        dim: piece.dim,
        tints: &[],
        // Only the ground tier writes coordinate numbers, and only where they mean the same
        // thing for every piece on the stage.
        ruler: piece.ruler && place.tier == 0,
        scene: None,
    };
    map::draw_lane(&painter.with_clip_rect(drawing), Rect::from_min_max(pos2(floor.left(), drawing.top()), drawing.max), piece.dna, lane);
    letters(ui, floor, drawing, piece, place, scale);
    if let Some((up, down)) = piece.dim {
        leaving(ui, floor, drawing, piece, place, (up, down));
    }
    marks(ui, floor, drawing, piece, place);
}

/// THE OLIGOS ON THE PLASMID THEY PRIME, pointing the way they read.
///
/// An opening made by amplifying is made by two primers, and "where do they sit" is how a person
/// checks it before spending anything on them. Drawn above the strand so they do not fight the
/// features, with an arrow head at the 3' end because which way a primer reads is half of what
/// it means.
fn marks(ui: &Ui, floor: Rect, band: Rect, piece: &Piece<'_>, place: &Place) {
    let length = piece.dna.sequence.len() as i64;
    if length <= 0 || piece.primers.is_empty() {
        return;
    }
    let painter = ui.painter().with_clip_rect(floor);
    let at = |bp: i64| floor.left() + place.x_of(bp as f64, length) as f32;
    let y = band.center().y - MARK_RISE;
    for mark in piece.primers {
        let (left, right) = (at(mark.from), at(mark.to + 1));
        // Never thinner than a mark: a 25 base oligo on six kilobases is three pixels, and an
        // oligo you cannot see is an oligo you cannot check.
        let wide = (right - left).max(3.0);
        let rect = Rect::from_min_max(pos2(left, y - 3.0), pos2(left + wide, y + 3.0));
        painter.rect_filled(rect, egui::CornerRadius::from(theme::TOKENS.radius.hair), theme::TOKENS.color.sana_indigo);
        // The head at the 3' end, which is the end that matters.
        let tip = if mark.forward { rect.right() + 5.0 } else { rect.left() - 5.0 };
        let base = if mark.forward { rect.right() } else { rect.left() };
        painter.add(egui::Shape::convex_polygon(
            vec![pos2(tip, y), pos2(base, y - 5.0), pos2(base, y + 5.0)],
            theme::TOKENS.color.sana_indigo,
            egui::Stroke::NONE,
        ));
    }
    for (rect, galley) in mark_words(&painter, floor, band, piece, place) {
        painter.galley(rect.min, galley, theme::TOKENS.color.sana_indigo);
    }
}

/// How far above the strand the oligos are drawn.
const MARK_RISE: f32 = 20.0;

/// Each oligo's words and the box they take, written over its own arrow and reading away from
/// its head. Worked out apart from the drawing because the opening's own words have to know where
/// these are, or the two are written on the same pixels.
fn mark_words(painter: &egui::Painter, floor: Rect, band: Rect, piece: &Piece<'_>, place: &Place) -> Vec<(Rect, std::sync::Arc<egui::Galley>)> {
    let length = piece.dna.sequence.len() as i64;
    if length <= 0 {
        return Vec::new();
    }
    let at = |bp: i64| floor.left() + place.x_of(bp as f64, length) as f32;
    let y = band.center().y - MARK_RISE;
    piece
        .primers
        .iter()
        .map(|mark| {
            let left = at(mark.from);
            let wide = (at(mark.to + 1) - left).max(3.0);
            // The plasmid's own name is written above the lane already; an oligo called
            // "pdf1058_HDAC1 cargo 4 (1)-F" says it again and writes the pair over each other.
            let short = mark.name.rsplit_once('-').map_or(mark.name, |(_, tail)| tail);
            let says = if mark.note.is_empty() { short.to_string() } else { format!("{short} · {}", mark.note) };
            let galley = painter.layout_no_wrap(says, theme::sans(theme::TOKENS.text.tiny), theme::TOKENS.color.sana_indigo);
            let size = galley.size();
            let x = if mark.forward { left } else { left + wide - size.x };
            (Rect::from_min_size(pos2(x, y - 7.0 - size.y), size), galley)
        })
        .collect()
}

/// WHAT IS BEING TAKEN OUT, said so you cannot miss it.
///
/// The map's own wash fades the stretch and the features in it, which is right and is also very
/// quiet: on a six-kilobase parent a three-hundred-base opening is a faint patch among coloured
/// bars, and the question a person came here with — what am I replacing? — goes unanswered. So
/// the stretch is also ruled at both ends and told in words, in its own place on the molecule.
fn leaving(ui: &Ui, floor: Rect, band: Rect, piece: &Piece<'_>, place: &Place, (up, down): (i64, i64)) {
    let length = piece.dna.sequence.len() as i64;
    if length <= 0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(floor);
    let at = |bp: i64| floor.left() + place.x_of(bp as f64, length) as f32;
    // Half-open `[up, down)`, and it may run through the origin — in which case it is two runs
    // on screen and one stretch on the molecule.
    let runs: Vec<(i64, i64)> = if up <= down { vec![(up, down)] } else { vec![(up, length), (0, down)] };
    let bp: i64 = runs.iter().map(|(a, b)| b - a).sum();
    for (from, to) in &runs {
        let rect = Rect::from_min_max(pos2(at(*from), band.top()), pos2(at(*to), band.bottom()));
        if rect.width() <= 0.0 {
            continue;
        }
        painter.rect_filled(rect, 0.0, theme::alpha(theme::TOKENS.color.danger_text, 0.07));
        for x in [rect.left(), rect.right()] {
            painter.vline(x, rect.top()..=rect.bottom(), egui::Stroke::new(1.0, theme::alpha(theme::TOKENS.color.danger_text, 0.45)));
        }
    }
    // Said once, over the widest run, so a stretch that wraps is not labelled twice.
    let Some((from, to)) = runs.iter().copied().max_by_key(|(a, b)| b - a) else {
        return;
    };
    let middle = (at(from) + at(to)) / 2.0;
    let galley = painter.layout_no_wrap(format!("{bp} bp out"), theme::sans(theme::TOKENS.text.small), theme::TOKENS.color.danger_text);
    let mut says = Rect::from_min_size(pos2(middle - galley.size().x / 2.0, band.top() - 4.0 - galley.size().y), galley.size());
    // The primers that make an opening write their names over the same stretch, just below where
    // this goes. Where it would land on one of them it rises over them instead.
    let under: Vec<Rect> = mark_words(&painter, floor, band, piece, place)
        .into_iter()
        .map(|(rect, _)| rect)
        .filter(|rect| rect.expand2(vec2(EDGE_GAP, 0.0)).intersects(says))
        .collect();
    if let Some(over) = under.iter().map(|rect| rect.top()).min_by(f32::total_cmp) {
        says = says.translate(vec2(0.0, over - 2.0 - says.bottom()));
    }
    painter.galley(says.min, galley, theme::TOKENS.color.danger_text);
    // The two edges, in the numbers a person counts in: the first base that goes and the last.
    let font = theme::mono(theme::TOKENS.text.tiny);
    let wide = |text: &str| painter.layout_no_wrap(text.to_string(), font.clone(), theme::TOKENS.color.muted).size().x;
    for (x, text) in edge_words(from, to, at(from), at(to), wide) {
        painter.text(pos2(x, band.bottom() + 3.0), Align2::CENTER_TOP, text, font.clone(), theme::TOKENS.color.muted);
    }
}

/// The least air between two numbers, or between a number and a name, that keeps them two things.
const EDGE_GAP: f32 = theme::TOKENS.space.xs;

/// THE NUMBERS AT THE TWO ENDS OF AN OPENING, each centred under its own edge — or, where the
/// opening is too narrow for both, said once as a stretch in its middle. Two numbers on the same
/// pixels read as one number that is neither: GibsonLab's 403 and 445 read as "40845".
///
/// `from` is 0-based and `to` one past the end, as the stretch is held; what is said is the first
/// base that goes and the last, counted from 1.
fn edge_words(from: i64, to: i64, left: f32, right: f32, wide: impl Fn(&str) -> f32) -> Vec<(f32, String)> {
    let (first, last) = (format!("{}", from + 1), format!("{to}"));
    if left + wide(&first) / 2.0 + EDGE_GAP <= right - wide(&last) / 2.0 {
        vec![(left, first), (right, last)]
    } else {
        vec![((left + right) / 2.0, format!("{first}..{last}"))]
    }
}

/// What this stage is, and the line under it: the same head on every one of them.
fn head_of(ui: &Ui, rect: Rect, heading: &str, says: &str) {
    head_with(ui, rect, heading, says, "");
}

/// The baseline a stage's heading stands on in a head whose top is `top`. The build panel's name
/// stands on it too, so the two heads read as one line across the window.
pub fn heading_baseline(painter: &egui::Painter, top: f32) -> f32 {
    baseline_of(painter, "H", &heading_font(), top + theme::TOKENS.size.stage_heading_y)
}

/// A stage's heading: Bold, as every page's title is now.
fn heading_font() -> egui::FontId {
    theme::sans_weight(theme::TOKENS.text.title_xs, theme::Weight::Bold)
}

fn head_with(ui: &Ui, rect: Rect, heading: &str, says: &str, costs: &str) {
    let painter = ui.painter();
    let size = theme::TOKENS.size;
    painter.text(pos2(rect.left() + PAD, rect.top() + size.stage_heading_y), Align2::LEFT_TOP, heading, heading_font(), theme::TOKENS.color.ink);
    painter.text(
        pos2(rect.left() + PAD, rect.top() + size.stage_says_y),
        Align2::LEFT_TOP,
        says,
        theme::sans(theme::TOKENS.text.ui),
        theme::TOKENS.color.muted,
    );
    if !costs.is_empty() {
        let galley = painter.layout(
            costs.to_string(),
            theme::sans(theme::TOKENS.text.ui),
            theme::TOKENS.color.danger_text,
            (rect.width() - 2.0 * PAD).max(60.0),
        );
        painter.galley(pos2(rect.left() + PAD, rect.top() + 52.0), galley, theme::TOKENS.color.danger_text);
    }
    painter.hline(rect.left()..=rect.right(), rect.bottom(), egui::Stroke::new(1.0, theme::TOKENS.color.hairline));
}

/// How much room one overlap column takes.
const ARM_W: f32 = 112.0;
/// How many bases of an overlap are shown before it is elided in the middle. Both ends matter —
/// they are what anneals — and the middle of a thirty-base arm tells a reader nothing.
const ARM_SHOWN: usize = 6;

/// Bases cut to `room` with an ellipsis, by the width of a letter in a fixed-width face rather
/// than by measuring every prefix: a sequence is thousands of letters and they are all as wide
/// as each other. The whole of it when it fits.
fn elided(bases: &str, room: f32, letter: f32, dots: f32) -> String {
    let n = bases.chars().count();
    if letter <= 0.0 || n as f32 * letter <= room {
        return bases.to_string();
    }
    let keep = ((room - dots) / letter).floor().max(0.0) as usize;
    format!("{}…", bases.chars().take(keep).collect::<String>())
}

/// An overlap, short enough for a column: its first and last bases with the count between them.
fn ends(arm: &str) -> String {
    let n = arm.chars().count();
    if n <= ARM_SHOWN * 2 + 3 {
        return arm.to_string();
    }
    let head: String = arm.chars().take(ARM_SHOWN).collect();
    let tail: String = arm.chars().skip(n - ARM_SHOWN).collect();
    format!("{head}…{tail}")
}

/// WHAT A PIECE SAYS ABOUT ITSELF under its own line.
///
/// A piece drawn wider than it is says so beside its own length, because the picture is no
/// longer to scale for it and the number is then the only true thing about its size. A piece
/// drawn at its own size says nothing extra: a drawing that apologises on every piece is one
/// nobody reads the apologies in.
fn said_of(note: &str, floored: bool) -> String {
    match (note.is_empty(), floored) {
        (_, false) => note.to_string(),
        (true, true) => "drawn wider than it is".to_string(),
        (false, true) => format!("{note} · drawn wider than it is"),
    }
}

/// Closer in than this and a lane is drawn as its bases. Twice a mono character's width at the
/// size they are set in, so the letters never touch.
const LETTERS_AT: f64 = 9.0;
/// The narrowest the ruler may be zoomed to: a dozen bases fills a window and there is nothing
/// finer to see.
const MIN_BP: f64 = 12.0;

/// THE DNA ITSELF, top strand and bottom, at the stage's own scale.
///
/// Drawn at the SHARED scale rather than wrapped to the panel, which is the whole reason for
/// doing it here instead of handing the piece to the editor's rows: a base of the fragment sits
/// directly above the base of the backbone it pairs with, so an overlap is not a number you read
/// but two lines of letters you can see agreeing.
fn letters(ui: &Ui, floor: Rect, band: Rect, piece: &Piece<'_>, place: &Place, scale: &stage::Scale) {
    let seq = piece.dna.sequence.as_bytes();
    let length = seq.len() as i64;
    if length <= 0 || scale.px_per_bp < LETTERS_AT {
        return;
    }
    // ONLY THE BASES ON SCREEN. A five thousand base backbone has five thousand letters and
    // thirty of them are in the window; laying out the rest sixty times a second is work nobody
    // sees. The piece's own base 0 sits at `x0`, so the window's left edge is that many bases in.
    let per = (place.x1 - place.x0) / length as f64;
    if per <= 0.0 {
        return;
    }
    let lead = (f64::from(floor.left()) - (f64::from(floor.left()) + place.x0)) / per;
    let first = lead.floor().max(0.0) as i64;
    let last = (lead + f64::from(floor.width()) / per).ceil().min(length as f64) as i64;
    let painter = ui.painter().with_clip_rect(floor);
    let font = theme::mono(theme::TOKENS.text.small);
    let (top, bottom) = (band.center().y - 8.0, band.center().y + 8.0);
    for base in first..last {
        let Some(&b) = seq.get(base as usize) else { continue };
        let x = floor.left() + place.x_of(base as f64 + 0.5, length) as f32;
        let up = (b as char).to_ascii_uppercase();
        let down = (bios_core::seq::complement(b) as char).to_ascii_uppercase();
        painter.text(pos2(x, top), Align2::CENTER_CENTER, up, font.clone(), theme::TOKENS.color.ink);
        painter.text(pos2(x, bottom), Align2::CENTER_CENTER, down, font.clone(), theme::TOKENS.color.muted);
    }
}

/// Where a piece stands part way through the motion.
///
/// A piece that is closing over a gap slides by the whole width of what leaves; one that is not
/// moving is left exactly where it is, because arithmetic that rounds a still piece by a
/// fraction of a base makes a drawing shiver for no reason.
fn eased(piece: &Piece<'_>, t: f32) -> Lane {
    let length = piece.dna.sequence.len() as i64;
    let slide = (f64::from(piece.closes.max(0) as f32) * f64::from(1.0 - t.clamp(0.0, 1.0))).round() as i64;
    Lane { length, at: piece.at + slide, tier: piece.tier }
}

/// How tall the drawing itself comes out, so the stage can stand in the middle of its room
/// rather than on the floor of the window.
fn content_h(lanes: &[Lane]) -> f32 {
    let tiers = stage::tier_lanes(lanes).into_iter().max().map_or(0, |t| t + 1);
    if tiers == 0 { 0.0 } else { tiers as f32 * LANE_H + (tiers - 1) as f32 * TIER_GAP }
}

/// The window that holds every piece, with air at each end.
pub fn whole(pieces: &[Piece<'_>]) -> stage::Window {
    // The window is the one the motion ENDS in, so the picture does not pan while the pieces
    // move: one thing moving reads as the method, two things moving reads as a mess.
    let lanes: Vec<Lane> = pieces.iter().map(|p| eased(p, 1.0)).collect();
    stage::whole(&lanes, PAD_BP)
}

#[cfg(test)]
mod tests {
    use super::{Row, SEAM_ROWS, as_tsv, edge_words, elided, ends, said_of, seam_rows};

    fn row<'a>(name: &'a str, left: &'a str, right: &'a str, sequence: &'a str) -> Row<'a> {
        Row { press: false, n: 1, kind: "fragment", name, bp: sequence.len() as i64, left, right, note: "", warn: false, sequence }
    }

    /// AN ORDER LIST IS READ HERE AND BOUGHT SOMEWHERE ELSE, so the thing it has to be good at
    /// is leaving. Tabs and newlines, a header, and the four columns a person checks a design by
    /// — paste it into a spreadsheet and the columns land in columns.
    #[test]
    fn the_order_list_leaves_as_a_spreadsheet_pastes() {
        let list = [row("51 bp", "TGACTAACC", "GAATTCTGC", "TGACTAACCGGGGAATTCTGC"), row("pdf1058-F", "", "", "GAATTCTGCAGATATCCATCACACT")];
        let tsv = as_tsv(&list);
        let lines: Vec<&str> = tsv.lines().collect();

        assert_eq!(lines[0], "name\tleft\tright\tsequence", "a header, so the columns are named");
        assert_eq!(lines[1], "51 bp\tTGACTAACC\tGAATTCTGC\tTGACTAACCGGGGAATTCTGC");
        // An oligo has no overlaps, and empty columns keep the rest in line rather than shifting
        // its sequence into the left-hand column.
        assert_eq!(lines[2], "pdf1058-F\t\t\tGAATTCTGCAGATATCCATCACACT");
        assert_eq!(lines.len(), 3, "one line per thing and no more: {tsv:?}");
        assert!(tsv.ends_with('\n'), "a trailing newline, so the last row pastes as a row");
        // THE WHOLE BASES, never the shortened form the column shows: what is pasted is what is
        // ordered, and an elided sequence would be a wrong order.
        assert!(tsv.contains("TGACTAACCGGGGAATTCTGC"), "{tsv:?}");
        assert!(!tsv.contains('…'), "nothing elided on the way out: {tsv:?}");
    }

    /// A SEQUENCE TOO LONG FOR ITS COLUMN SAYS SO. Cut at the window's edge it stopped part way
    /// through a letter, which reads as a fault in the drawing rather than as more bases.
    #[test]
    fn a_sequence_too_long_for_its_column_ends_in_an_ellipsis() {
        let bases = "TGACTAACCAGAACACGAATGAGTACCTGGAGAAGATC";
        let (letter, dots) = (7.0, 7.0);
        let shown = elided(bases, 100.0, letter, dots);
        assert!(shown.ends_with('…'), "{shown}");
        assert!(bases.starts_with(shown.trim_end_matches('…')), "it is the start of the bases: {shown}");
        assert!(shown.chars().count() as f32 * letter <= 100.0, "and it fits: {shown}");
        assert_eq!(shown.chars().count(), 14, "as many letters as fit beside the ellipsis: {shown}");
        assert_eq!(elided(bases, 1000.0, letter, dots), bases, "one that fits is shown whole");
        assert_eq!(elided(bases, 3.0, letter, dots), "…", "no room at all still says there is more");
    }

    /// An overlap shown in a column keeps both of its ends, because the ends are what anneals;
    /// the middle of a thirty-base arm tells a reader nothing.
    #[test]
    fn a_long_overlap_is_shown_by_its_two_ends() {
        assert_eq!(ends("ACGT"), "ACGT", "a short one is shown whole");
        let long = "TGACTAACCAGAACACGAATGAGTACCTGGAGAAGATC";
        let shown = ends(long);
        assert!(shown.starts_with("TGACTA") && shown.ends_with("AAGATC"), "both ends kept: {shown}");
        assert!(shown.chars().count() < long.chars().count(), "and it is shorter: {shown}");
    }

    /// A PIECE TOO SHORT TO DRAW OWNS UP TO IT, and one that fits keeps quiet.
    ///
    /// The second half is the one worth guarding. The stage promises that a base is a base
    /// everywhere on it, and the floor breaks that promise for one lane; saying so on every lane
    /// instead would teach a reader to skip the words, which costs more than it buys.
    #[test]
    fn only_a_piece_drawn_wider_than_it_is_says_so() {
        assert_eq!(said_of("3 · 71 bp · fragment", true), "3 · 71 bp · fragment · drawn wider than it is");
        assert_eq!(said_of("3 · 71 bp · fragment", false), "3 · 71 bp · fragment", "at its own size it says nothing extra");
        // A piece with nothing else to say still owns up.
        assert_eq!(said_of("", true), "drawn wider than it is");
        assert_eq!(said_of("", false), "");
    }

    /// JUNCTIONS A FEW BASES APART NEVER PRINT THROUGH EACH OTHER. The six-piece build had two
    /// pairs of seams a few pixels apart, and each pair's "28 bp · 65.1 °C" was written over the
    /// other's on one line: the number a person checks before ordering, and it could not be read.
    #[test]
    fn junction_labels_close_together_never_overlap() {
        // Where each label wants its middle, and how wide it is: three crowded together, as the
        // six-piece build has them, and one standing alone.
        let words = [(100.0, 70.0), (112.0, 70.0), (124.0, 70.0), (400.0, 70.0)];
        let rows = seam_rows(&words);
        assert_eq!(rows.len(), words.len(), "one answer per junction");
        for (i, (a, row_a)) in words.iter().zip(&rows).enumerate() {
            for (b, row_b) in words.iter().zip(&rows).skip(i + 1) {
                if let (Some(ra), Some(rb)) = (row_a, row_b)
                    && ra == rb
                {
                    let apart = (a.0 - b.0).abs() - (a.1 + b.1) / 2.0;
                    assert!(apart > 0.0, "two labels on row {ra} overlap by {}: {rows:?}", -apart);
                }
            }
        }
        assert!(rows.iter().flatten().all(|r| *r < SEAM_ROWS), "never deeper than the rows there are: {rows:?}");
        assert_eq!(rows[0], Some(0), "the first takes the first row");
        assert_eq!(rows[1], Some(1), "its neighbour steps down a row rather than lying on it");
        assert_eq!(rows[2], None, "with both rows taken there, the third is said on hover");
        assert_eq!(rows[3], Some(0), "a junction with room keeps the first row");
    }

    /// THE TWO ENDS OF A NARROW OPENING ARE SAID ONCE, not printed on top of each other.
    /// GibsonLab's pUC19 opens at 403..445, a few pixels on a 2.7 kb ruler, and the two numbers
    /// drawn under their own edges read as "40845": one number, and neither of them.
    #[test]
    fn a_narrow_opening_says_its_two_ends_once() {
        let wide = |text: &str| text.chars().count() as f32 * 6.0;
        // 0-based from and one past the end, as the stretch is held: bases 403 to 445.
        let narrow = edge_words(402, 445, 100.0, 104.0, wide);
        assert_eq!(narrow, vec![(102.0, "403..445".to_string())], "said once, as a stretch, in the middle");
        let roomy = edge_words(1200, 1509, 100.0, 160.0, wide);
        assert_eq!(roomy, vec![(100.0, "1201".to_string()), (160.0, "1509".to_string())], "with room, each under its own edge");
        // Just touching is still touching: the two need air between them to read as two.
        let touching = edge_words(402, 445, 100.0, 118.0, wide);
        assert_eq!(touching.len(), 1, "{touching:?}");
    }
}
