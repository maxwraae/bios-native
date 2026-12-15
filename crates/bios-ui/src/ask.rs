//! The small sheet that turns a selection into a feature or a primer: a name, which way it
//! reads, for a primer whether it is unique and clean, and for a feature why it is here, what it
//! serves and what it is (Bios `editor/AskSheet.tsx`). Only the name has to be filled in; nothing
//! hides behind a click, so the chips are on screen at once. Enter lands it from the name field
//! and Escape lets go.
//!
//! Where native differs (Max, 2026-12-04): both verbs open this one sheet, a popover rising from
//! the verb that was pressed on the selection's pill, in the bar's white. The primer was a form
//! squeezed into the pill and the feature a sheet over the map, two looks in two places.

use egui::{Align, Align2, Color32, Key, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};

use crate::theme;

pub const WIDTH: f32 = 460.0;
/// The primer's sheet asks less, so it is narrower.
const PRIMER_WIDTH: f32 = 320.0;
/// The point under the sheet, aimed at the verb.
const ARROW: f32 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Feature,
    Primer,
}

/// What a feature made by hand can be: the word shown, the GenBank type that carries it to any
/// other editor, and the key Bios keeps on the feature itself. The web app's list, less the
/// primer, which has its own verb.
pub const KINDS: [(&str, &str, &str); 9] = [
    ("Promoter", "promoter", "promoter"),
    ("CDS", "CDS", "cds"),
    ("Terminator", "terminator", "terminator"),
    ("Origin", "rep_origin", "origin"),
    ("Tag", "misc_feature", "tag"),
    ("Marker", "CDS", "marker"),
    ("Linker", "misc_feature", "linker"),
    ("Insulator", "regulatory", "insulator"),
    ("Misc", "misc_feature", "misc"),
];

/// Which of [`KINDS`] a feature is: what Bios was told it is, or else the best reading of its
/// GenBank type, for a feature nobody has said anything about.
pub fn kind_of(category: Option<&str>, genbank_type: &str) -> Option<usize> {
    let key = category.map(str::to_lowercase).unwrap_or_else(|| {
        match genbank_type.to_lowercase().as_str() {
            "cds" | "gene" | "mrna" => "cds",
            "promoter" => "promoter",
            "terminator" => "terminator",
            "rep_origin" | "origin" => "origin",
            "regulatory" | "enhancer" => "insulator",
            _ => "misc",
        }
        .to_string()
    });
    KINDS.iter().position(|(_, _, own)| *own == key)
}

/// A pill that is filled when it is the one picked.
pub fn chip(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let text =
        RichText::new(label).font(theme::sans(theme::TOKENS.text.ui)).color(if on { theme::TOKENS.color.canvas } else { theme::TOKENS.color.ink });
    let button = egui::Button::new(text)
        .fill(if on { theme::TOKENS.color.ink } else { theme::TOKENS.color.cell })
        .stroke(Stroke::new(1.0, theme::TOKENS.color.hairline_strong))
        .corner_radius(theme::TOKENS.radius.tab);
    ui.add(button).clicked()
}

/// A feature on the map a new one could serve (`AskTarget`): one with a bios id, so it can be
/// pointed at whatever it is renamed to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Its bios id.
    pub id: String,
    pub name: String,
    pub start: usize,
    pub end: usize,
}

/// What a new feature serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Serves {
    Construct,
    /// A feature, by its bios id.
    Feature(String),
}

/// How many of the nearest targets are on screen before "+N more" (`NEAR`).
const NEAR: usize = 7;

/// The sheet while it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub what: What,
    pub name: String,
    pub forward: bool,
    /// Which of [`KINDS`] is picked. `None` is unsaid, which lands as `misc_feature`.
    pub kind: Option<usize>,
    /// Why it is here, in a sentence. Empty is unsaid.
    pub why: String,
    /// What it serves. `None` is unsaid.
    pub serves: Option<Serves>,
    /// What it could serve, the nearest to the selection first.
    pub targets: Vec<Target>,
    /// "+N more" was pressed: every target is on screen.
    all_targets: bool,
    /// The name field takes the keyboard on the first frame.
    focused: bool,
    /// The selection it was opened for (first and last base); another selection lets it go.
    pub span: Option<(usize, usize)>,
    /// A primer's oligo as it will be ordered, 5'→3'. It opens holding what the selection reads,
    /// and whatever is typed over it is kept: a 5' tail that anneals to nothing, a changed base in
    /// the middle. Empty with no selection, and then the oligo alone says where the primer goes.
    pub sequence: String,
    /// What `sequence` was filled with, so that turning the primer over turns untouched bases over
    /// with it and leaves edited ones exactly as they were typed.
    filled: String,
}

impl Ask {
    pub fn new(what: What, forward: bool) -> Ask {
        Ask {
            what,
            name: String::new(),
            forward,
            kind: None,
            why: String::new(),
            serves: None,
            targets: Vec::new(),
            all_targets: false,
            focused: false,
            span: None,
            sequence: String::new(),
            filled: String::new(),
        }
    }

    /// The same sheet, opened for the selection `span`.
    pub fn over(mut self, span: (usize, usize)) -> Ask {
        self.span = Some(span);
        self
    }

    /// The same sheet holding `bases`: what the selection reads, 5'→3' the way the primer reads.
    pub fn holding(mut self, bases: String) -> Ask {
        self.filled = bases.clone();
        self.sequence = bases;
        self
    }

    /// Turns the primer over. Bases still as they were filled turn over with it, because they are
    /// the selection read the other way; bases that were typed are the person's and are left alone.
    pub fn turn(&mut self, forward: bool) {
        if self.forward == forward {
            return;
        }
        self.forward = forward;
        if self.sequence == self.filled {
            self.filled = bios_core::seq::revcomp(&self.filled);
            self.sequence = self.filled.clone();
        }
    }

    /// The oligo as it will be saved: spacing and case cleaned off what was typed. Empty when
    /// nothing was typed, which for a primer means "the bases the footprint reads".
    pub fn oligo(&self) -> String {
        self.sequence.split_whitespace().collect::<String>().to_uppercase()
    }

    /// The same sheet offering `targets` to serve, the nearest to `span` (first and last base)
    /// first, so the likely answer is under the eye.
    pub fn serving(mut self, mut targets: Vec<Target>, span: (usize, usize)) -> Ask {
        let mid = |a: usize, b: usize| (a as f64 + b as f64) / 2.0;
        let here = mid(span.0, span.1);
        targets.sort_by(|a, b| (mid(a.start, a.end) - here).abs().total_cmp(&(mid(b.start, b.end) - here).abs()));
        self.targets = targets;
        self.span = Some(span);
        self
    }

    /// The targets on screen: the nearest seven, or all of them once asked or when only one more
    /// would be hidden.
    pub fn shown_targets(&self) -> &[Target] {
        if self.all_targets || self.targets.len() <= NEAR + 1 { &self.targets } else { self.targets.get(..NEAR).unwrap_or(&self.targets) }
    }

    /// The why as it will be saved: one line, no space at its ends.
    pub fn why(&self) -> String {
        self.why.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The category key Bios keeps on the feature, when one was picked.
    pub fn category(&self) -> Option<&'static str> {
        self.kind.and_then(|i| KINDS.get(i)).map(|(_, _, own)| *own)
    }

    /// The name as it will be saved.
    pub fn name(&self) -> String {
        let name = self.name.trim();
        if name.is_empty() { "unnamed".to_string() } else { name.to_string() }
    }

    /// The GenBank type the new annotation gets.
    pub fn genbank_type(&self) -> &'static str {
        match self.what {
            What::Primer => "primer_bind",
            What::Feature => self.kind.and_then(|i| KINDS.get(i)).map_or("misc_feature", |(_, kind, _)| kind),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Cancelled,
}

/// A choice in the sheet: the tool row's lit chip when picked, a hairline ring when not.
fn pick(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let text = RichText::new(label).font(theme::sans(theme::TOKENS.text.ui)).color(theme::TOKENS.color.ink);
    let button = egui::Button::new(text)
        .fill(if on { theme::TOKENS.color.cell_active } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(1.0, if on { theme::TOKENS.color.cell_active } else { theme::TOKENS.color.hairline_strong }))
        .corner_radius(theme::TOKENS.radius.pill);
    ui.add(button).clicked()
}

/// The sheet's one action: the selection's blue.
fn primary(ui: &mut egui::Ui, label: &str) -> bool {
    let text = RichText::new(label).font(theme::sans_weight(theme::TOKENS.text.ui, theme::Weight::Medium)).color(theme::TOKENS.color.on_accent);
    let button = egui::Button::new(text).fill(theme::TOKENS.color.sana_blue).stroke(Stroke::NONE).corner_radius(theme::TOKENS.radius.pill);
    ui.add(button).clicked()
}

/// A field's well: the row's hover grey, so it reads as a place to type on the white.
fn well() -> egui::Frame {
    egui::Frame::new().fill(theme::TOKENS.color.row_hover).corner_radius(theme::TOKENS.radius.sm).inner_margin(egui::Margin::symmetric(10, 7))
}

fn label(ui: &mut egui::Ui, words: &str) {
    ui.label(RichText::new(words).font(theme::sans(theme::TOKENS.text.small)).color(theme::TOKENS.color.muted));
}

/// Draws the sheet rising from `point`, the top middle of the verb that opened it, kept inside
/// `room`, and says whether it was settled. `verdict` is the primer's: where it anneals and whether
/// the design is clean ([`crate::selection_readout::verdict`]).
/// A press anywhere off the sheet lets go of it, as Escape does, except on `keep`: the verb it
/// rose from, which closes it itself when pressed again.
pub fn show(
    ui: &mut egui::Ui,
    point: Pos2,
    room: Rect,
    ask: &mut Ask,
    verdict: Option<&(String, bool, Vec<String>)>,
    keep: &[Rect],
) -> Option<Outcome> {
    let mut outcome = None;
    let width = match ask.what {
        What::Feature => WIDTH,
        What::Primer => PRIMER_WIDTH,
    };
    let radius = theme::TOKENS.radius.popover;
    // In a layer of its own above the sequence, so that a press on the sheet is the sheet's and
    // never a caret in the bases under it.
    let area = egui::Area::new(egui::Id::unique("ask"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(point.x, point.y - 4.0 - ARROW))
        .constrain_to(room)
        .fade_in(false);
    let shown = area.show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(theme::TOKENS.color.float)
            .stroke(Stroke::new(1.0, theme::TOKENS.color.glass_edge))
            .corner_radius(radius)
            .shadow(egui::Shadow { offset: [0, 10], blur: 32, spread: 0, color: Color32::from_black_alpha(46) })
            .inner_margin(theme::TOKENS.space.lg)
            .show(ui, |ui| {
                ui.set_width(width - 24.0);
                ui.spacing_mut().item_spacing = vec2(theme::TOKENS.space.sm, theme::TOKENS.space.md);
                let (title, hint) = match ask.what {
                    What::Feature => ("New feature", "Name this feature"),
                    What::Primer => ("New primer", "Name this primer"),
                };
                label(ui, title);
                let field = ui.add(
                    egui::TextEdit::singleline(&mut ask.name)
                        .hint_text(hint)
                        .frame(well())
                        .desired_width(f32::INFINITY)
                        .font(theme::sans(theme::TOKENS.text.lead)),
                );
                if !ask.focused {
                    field.request_focus();
                    ask.focused = true;
                }
                // Enter in a one-line field gives up the focus; that is the person saying "this one".
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    outcome = Some(Outcome::Done);
                }
                if ask.what == What::Feature {
                    ui.add(
                        egui::TextEdit::multiline(&mut ask.why)
                            .hint_text("Why it's here — e.g. so GFP can be seen on a western")
                            .frame(well())
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .font(theme::sans(theme::TOKENS.text.body)),
                    );
                }
                // The oligo itself, so a primer that does not match the plasmid can be typed here
                // and nowhere else: a 5' tail, a changed base, both. It wraps rather than scrolls,
                // because an oligo you cannot see all of is one you cannot check.
                if ask.what == What::Primer {
                    ui.add(
                        egui::TextEdit::multiline(&mut ask.sequence)
                            .hint_text("Paste the oligo, 5' to 3'")
                            .frame(well())
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .font(theme::mono(theme::TOKENS.text.body)),
                    );
                }
                ui.horizontal(|ui| {
                    if pick(ui, "top strand →", ask.forward) {
                        ask.turn(true);
                    }
                    if pick(ui, "← bottom strand", !ask.forward) {
                        ask.turn(false);
                    }
                });
                if let Some((words, warn, flags)) = verdict.filter(|_| ask.what == What::Primer) {
                    let (ink, dot) = if *warn {
                        (theme::TOKENS.color.warn_text, theme::TOKENS.color.warn_dot)
                    } else {
                        (theme::TOKENS.color.ink, theme::TOKENS.color.accent)
                    };
                    let font = theme::sans(theme::TOKENS.text.ui);
                    let galley = ui.painter().layout_no_wrap(words.clone(), font, ink);
                    let (r, response) = ui.allocate_exact_size(vec2(12.0 + galley.size().x, galley.size().y.max(16.0)), Sense::hover());
                    ui.painter().circle_filled(pos2(r.left() + 3.5, r.center().y), 3.5, dot);
                    ui.painter().galley(pos2(r.left() + 12.0, r.center().y - galley.size().y / 2.0), galley, ink);
                    if !flags.is_empty() {
                        response.on_hover_text(flags.join(" · "));
                    }
                }
                if ask.what == What::Feature {
                    label(ui, "What it serves");
                    ui.horizontal_wrapped(|ui| {
                        if pick(ui, "the construct", ask.serves == Some(Serves::Construct)) {
                            ask.serves = if ask.serves == Some(Serves::Construct) { None } else { Some(Serves::Construct) };
                        }
                        let mut picked = None;
                        for t in ask.shown_targets() {
                            let on = ask.serves == Some(Serves::Feature(t.id.clone()));
                            if pick(ui, &t.name, on) {
                                picked = Some(if on { None } else { Some(Serves::Feature(t.id.clone())) });
                            }
                        }
                        if let Some(serves) = picked {
                            ask.serves = serves;
                        }
                        let hidden = ask.targets.len() - ask.shown_targets().len();
                        if hidden > 0 && pick(ui, &format!("+{hidden} more"), false) {
                            ask.all_targets = true;
                        }
                    });
                    label(ui, "What it is");
                    ui.horizontal_wrapped(|ui| {
                        for (i, (name, _, _)) in KINDS.iter().enumerate() {
                            if pick(ui, name, ask.kind == Some(i)) {
                                ask.kind = if ask.kind == Some(i) { None } else { Some(i) };
                            }
                        }
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let go = match ask.what {
                        What::Feature => "Make feature",
                        What::Primer => "Add primer",
                    };
                    if primary(ui, go) {
                        outcome = Some(Outcome::Done);
                    }
                    if pick(ui, "Cancel", false) {
                        outcome = Some(Outcome::Cancelled);
                    }
                });
            });
    });
    // The point, aimed at the verb, in the sheet's white over its own edge.
    let sheet = shown.response.rect;
    let x = point.x.clamp(sheet.left() + radius + ARROW, sheet.right() - radius - ARROW);
    let base = sheet.bottom() - 1.0;
    let painter = ui.ctx().layer_painter(shown.response.layer_id);
    let edge = Stroke::new(1.0, theme::TOKENS.color.glass_edge);
    let (l, r, tip) = (pos2(x - ARROW - 1.0, base), pos2(x + ARROW + 1.0, base), pos2(x, base + ARROW));
    painter.add(Shape::convex_polygon(vec![l, r, tip], theme::TOKENS.color.float, Stroke::NONE));
    painter.line_segment([l, tip], edge);
    painter.line_segment([tip, r], edge);
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        outcome = Some(Outcome::Cancelled);
    }
    let away = ui.input(|i| (i.pointer.primary_pressed() || i.pointer.secondary_pressed()).then(|| i.pointer.interact_pos()).flatten());
    if outcome.is_none() && away.is_some_and(|at| !sheet.contains(at) && !keep.iter().any(|r| r.contains(at))) {
        outcome = Some(Outcome::Cancelled);
    }
    outcome
}

/// One line of text asked for by name: a new name for a plasmid, a folder to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    /// What is being asked for, shown above the field: `Rename pUC19`.
    pub label: String,
    pub text: String,
    /// The word on the button that lands it: `Rename`.
    pub go: String,
    focused: bool,
}

impl Prompt {
    pub fn new(label: impl Into<String>, text: impl Into<String>, go: impl Into<String>) -> Prompt {
        Prompt { label: label.into(), text: text.into(), go: go.into(), focused: false }
    }

    /// What was typed, without space at its ends.
    pub fn value(&self) -> String {
        self.text.trim().to_string()
    }
}

/// Draws the prompt with its top left corner at `corner` and says whether it was settled.
/// Enter lands it, Escape lets go, and nothing lands while the field is empty.
pub fn prompt(ui: &mut egui::Ui, corner: egui::Pos2, prompt: &mut Prompt) -> Option<Outcome> {
    let mut outcome = None;
    let area = egui::Area::new(egui::Id::unique("prompt")).order(egui::Order::Foreground).pivot(Align2::LEFT_TOP).fixed_pos(corner).fade_in(false);
    area.show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(theme::TOKENS.color.canvas)
            .stroke(Stroke::new(1.0, theme::TOKENS.color.hairline_strong))
            .corner_radius(theme::TOKENS.radius.tab)
            .inner_margin(theme::TOKENS.space.lg)
            .show(ui, |ui| {
                ui.set_width(WIDTH - 120.0);
                ui.spacing_mut().item_spacing = vec2(theme::TOKENS.space.sm, theme::TOKENS.space.md);
                ui.label(RichText::new(&prompt.label).font(theme::sans(theme::TOKENS.text.small)).color(theme::TOKENS.color.muted));
                let field =
                    ui.add(egui::TextEdit::singleline(&mut prompt.text).desired_width(f32::INFINITY).font(theme::sans(theme::TOKENS.text.lead)));
                if !prompt.focused {
                    field.request_focus();
                    prompt.focused = true;
                }
                let filled = !prompt.value().is_empty();
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && filled {
                    outcome = Some(Outcome::Done);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if filled && chip(ui, &prompt.go, true) {
                        outcome = Some(Outcome::Done);
                    }
                    if chip(ui, "Cancel", false) {
                        outcome = Some(Outcome::Cancelled);
                    }
                });
            });
    });
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        outcome = Some(Outcome::Cancelled);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::{Ask, What};

    #[test]
    fn what_it_could_serve_comes_nearest_first_and_the_rest_wait_behind_more() {
        let target = |i: usize| super::Target { id: format!("id{i}"), name: format!("f{i}"), start: i * 100, end: i * 100 + 10 };
        let ask = Ask::new(What::Feature, true).serving((0..10).map(target).collect(), (505, 505));
        let names: Vec<&str> = ask.shown_targets().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["f5", "f4", "f6", "f3", "f7", "f2", "f8"]);
        // Eight fit without a "+1 more" that would only hide one.
        let eight = Ask::new(What::Feature, true).serving((0..8).map(target).collect(), (0, 0));
        assert_eq!(eight.shown_targets().len(), 8);
        let mut said = Ask::new(What::Feature, true);
        said.why = "  so GFP can be\n seen ".into();
        said.kind = Some(4);
        assert_eq!((said.why(), said.category()), ("so GFP can be seen".to_string(), Some("tag")));
    }

    #[test]
    fn only_the_name_has_to_be_filled_in_and_even_that_has_a_fallback() {
        let mut ask = Ask::new(What::Feature, true);
        assert_eq!((ask.name(), ask.genbank_type()), ("unnamed".to_string(), "misc_feature"));
        ask.name = "  GFP ".into();
        ask.kind = Some(1);
        assert_eq!((ask.name(), ask.genbank_type()), ("GFP".to_string(), "CDS"));
        ask.kind = Some(3);
        assert_eq!(ask.genbank_type(), "rep_origin");
        assert_eq!(Ask::new(What::Primer, false).genbank_type(), "primer_bind");
    }
}
