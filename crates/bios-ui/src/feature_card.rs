//! The one panel for a feature, opened at the point it was clicked.
//!
//! Ported from the web app: `editor/FeatureCard.tsx` (the panel and its placement, lines 66-294),
//! `editor/categories.ts` (`CATEGORIES`, `categoryFromType`), `editor/feature/ActsOn.tsx` (the
//! read-only `Acts on` and `ActedOnBy`, lines 89-262) and their rules in `styles.css` (`.feature-card`
//! 8465-8530, `.panel-*` 8826-8901, `.acts*` 8947-9145).
//!
//! There is no Save button: a field lands when it is left, a choice the moment it is made, and
//! the panel stays open on the record that was just written. Escape, ✕ and a press anywhere off
//! it close it.

use bios_core::acts::Action;
use bios_core::{Construct, Feature, Strand};
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::acts_on::ActsOn;
use crate::icon;
use crate::lucide;
use crate::theme::{self, Weight};

/// `.feature-card { width: 340px }`.
pub const WIDTH: f32 = 340.0;
/// `padding: 12px 13px 11px`.
const PAD: Margin = Margin {
    left: theme::TOKENS.space.feature_card_x as i8,
    right: theme::TOKENS.space.feature_card_x as i8,
    top: theme::TOKENS.space.lg as i8,
    bottom: theme::TOKENS.space.feature_card_bottom as i8,
};
/// The panel's own offset from the point it describes (`translate(-50%, calc(-100% - 10px))`).
const CLEAR: f32 = 10.0;
/// How close to the window's edges it may come (`FeatureCard.tsx` `margin`).
const EDGE: f32 = theme::TOKENS.space.lg;

/// The closed vocabulary for what a feature is (`categories.ts`), key and label.
pub const CATEGORIES: [(&str, &str); 11] = [
    ("promoter", "Promoter"),
    ("cds", "CDS"),
    ("terminator", "Terminator"),
    ("origin", "Origin"),
    ("tag", "Tag"),
    ("marker", "Marker"),
    ("linker", "Linker"),
    ("scaffold", "Scaffold"),
    ("insulator", "Insulator"),
    ("primer", "Primer"),
    ("misc", "Misc"),
];

/// The record the panel writes, its span 1-based as a person reads it (`FeatureEdit`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureEdit {
    pub name: String,
    /// One of [`CATEGORIES`]' keys, or empty when nothing has been said.
    pub category: String,
    pub forward: bool,
    pub start: usize,
    pub end: usize,
    /// Why it is here (`bios-use`).
    pub purpose: String,
    /// What it does (`bios-description`).
    pub description: String,
    /// The colour chosen for it as `#rrggbb` (`bios-color`), or empty: the colour of what it is.
    pub color: String,
}

/// The panel while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureCard {
    /// Which of the construct's features this is.
    pub feature: usize,
    /// The point it was opened at, on screen. Taken from the pointer on the first frame.
    pub anchor: Option<Pos2>,
    /// The record as the construct has it.
    pub was: FeatureEdit,
    /// The record as the person has it so far.
    pub edit: FeatureEdit,
    /// What the empty choice of the kind says: the GenBank type, or "unspecified".
    pub type_word: String,
    /// Who said what is written here (`bios-use-source`): `human` or anything else.
    pub source: Option<String>,
    /// What it acts on, and what acts on it.
    pub acts: ActsOn,
    start_text: String,
    end_text: String,
    /// The list of kinds is open.
    picking: bool,
    /// The colour it has when none is chosen, for the Auto chip.
    pub auto_color: Color32,
    /// The picker for a colour of one's own is open.
    mixing: bool,
    /// What the picker's hex field holds.
    hex_text: String,
    /// The picker's colour as hue, saturation and value, each 0 to 1, kept while it is open so
    /// that dragging through grey does not lose the hue.
    hsv: [f32; 3],
    /// How tall it was last frame, to place it above or below.
    height: f32,
    /// It has been on screen a frame: the press that opened it is over, and a press off it now
    /// means leave it.
    shown: bool,
}

/// What the person did this frame. A field left and ✕ pressed at once is both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Write [`FeatureCard::edit`].
    pub commit: bool,
    pub close: bool,
    /// Write these as everything the feature acts on (`set_feature_actions`).
    pub actions: Option<Vec<Action>>,
}

/// The value of a `bios-<key>: value` note.
fn note<'a>(f: &'a Feature, key: &str) -> Option<&'a str> {
    let prefix = format!("bios-{key}:");
    f.note("note")?.iter().find_map(|n| n.strip_prefix(&prefix)).map(str::trim)
}

impl FeatureCard {
    /// The panel of the construct's `index`th feature.
    pub fn of(c: &Construct, index: usize) -> Option<FeatureCard> {
        let f = c.features.get(index)?;
        let was = FeatureEdit {
            name: f.name.clone(),
            category: note(f, "category").unwrap_or_default().to_string(),
            forward: f.strand != Strand::Reverse,
            start: f.start + 1,
            end: f.end + 1,
            purpose: note(f, "use").unwrap_or_default().to_string(),
            description: note(f, "description").unwrap_or_default().to_string(),
            color: f.chosen_colour().map(colour_text).unwrap_or_default(),
        };
        let kind = note(f, "category").map_or_else(|| f.kind.clone(), str::to_owned);
        let type_word = if kind.is_empty() { "unspecified".to_string() } else { kind.replace('_', " ") };
        Some(FeatureCard {
            feature: index,
            anchor: None,
            start_text: was.start.to_string(),
            end_text: was.end.to_string(),
            edit: was.clone(),
            was,
            type_word,
            source: note(f, "use-source").map(str::to_owned),
            acts: ActsOn::of(c, index),
            picking: false,
            auto_color: theme::automatic_color(f),
            mixing: false,
            hex_text: String::new(),
            hsv: [0.0, 0.0, 0.0],
            height: 0.0,
            shown: false,
        })
    }

    /// The panel re-pointed at the record just written, keeping where it is and what is typed.
    pub fn refreshed(&self, fresh: FeatureCard) -> FeatureCard {
        FeatureCard {
            anchor: self.anchor,
            edit: self.edit.clone(),
            start_text: self.start_text.clone(),
            end_text: self.end_text.clone(),
            height: self.height,
            acts: self.acts.refreshed(fresh.acts.clone()),
            // Another field landing while the picker is open must not close it under the pointer.
            mixing: self.mixing,
            hex_text: self.hex_text.clone(),
            hsv: self.hsv,
            shown: self.shown,
            ..fresh
        }
    }

    /// Whether what the person has differs from the record.
    pub fn changed(&self) -> bool {
        self.edit != self.was
    }
}

/// Where the panel's top-left goes for an anchor, a size and a window (`FeatureCard.tsx` `place`):
/// above the point when there is room, below it when there is not, kept inside the window.
pub fn placement(anchor: Pos2, size: egui::Vec2, screen: Rect) -> Pos2 {
    let below = anchor.y - screen.top() - size.y - EDGE < 0.0;
    let half = size.x / 2.0;
    let x = anchor.x.max(screen.left() + half + EDGE).min(screen.right() - half - EDGE);
    if below {
        let y = (screen.top() + EDGE - CLEAR).max(anchor.y.min(screen.bottom() - EDGE - size.y - CLEAR));
        pos2(x - half, y + CLEAR)
    } else {
        pos2(x - half, anchor.y - size.y - CLEAR)
    }
}

/// A field on the card: a soft grey shape with no outline, drawn under what is typed in it, and
/// a ring of ink while it has the keys.
pub(crate) fn soft_field(painter: &egui::Painter, rect: Rect, focused: bool) {
    let r = CornerRadius::same(theme::TOKENS.radius.close as u8);
    painter.rect_filled(rect, r, theme::TOKENS.color.soft);
    if focused {
        painter.rect_stroke(rect, r, Stroke::new(1.5, theme::TOKENS.color.accent), StrokeKind::Middle);
    }
}

/// The ring of ink round a soft field while it has the keys, drawn over it.
fn focus_edge(painter: &egui::Painter, rect: Rect) {
    let r = CornerRadius::same(theme::TOKENS.radius.close as u8);
    painter.rect_stroke(rect, r, Stroke::new(1.5, theme::TOKENS.color.accent), StrokeKind::Middle);
}

/// `.panel-input`: a hairline box at `--radius-sm`, 2px of ink round it while it has the keys.
pub(crate) fn input_frame(painter: &egui::Painter, rect: Rect, focused: bool) {
    let r = CornerRadius::same(theme::TOKENS.radius.sm as u8);
    if focused {
        painter.rect_stroke(rect, r, Stroke::new(2.0, theme::TOKENS.color.accent), StrokeKind::Middle);
    } else {
        painter.rect_stroke(rect, r, Stroke::new(1.0, theme::TOKENS.color.hairline), StrokeKind::Inside);
    }
}

fn hint(text: &str, font: &FontId) -> RichText {
    RichText::new(text).font(font.clone()).color(theme::TOKENS.color.muted)
}

/// `.panel-input` at 13px: 5px 7px of padding and a line of 1.45.
const INPUT_FONT: f32 = theme::TOKENS.text.body;
const INPUT_H: f32 = INPUT_FONT * 1.45 + 10.0 + 2.0;

/// A one-line `.panel-input` in `rect`. Gives the response of the text inside.
pub(crate) fn line_input(ui: &mut Ui, rect: Rect, text: &mut String, id: Id, placeholder: &str) -> egui::Response {
    let font = theme::sans(INPUT_FONT);
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(theme::TOKENS.space.md as i8, theme::TOKENS.space.sm as i8)))
        .font(font.clone())
        .text_color(theme::TOKENS.color.ink)
        .hint_text(hint(placeholder, &font))
        .align(Align2::LEFT_CENTER);
    soft_field(ui.painter(), rect, false);
    let response = ui.put(rect, edit);
    if response.has_focus() {
        focus_edge(ui.painter(), rect);
    }
    response
}

/// `.panel-area`: two rows tall to start with, growing with what is written.
fn area_input(ui: &mut Ui, text: &mut String, id: Id, placeholder: &str) -> egui::Response {
    let font = theme::sans(INPUT_FONT);
    let width = ui.available_width();
    // `line-height: 1.45`, which egui's own line is shorter than.
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let format = egui::TextFormat {
            font_id: theme::sans(INPUT_FONT),
            color: theme::TOKENS.color.ink,
            line_height: Some(INPUT_FONT * 1.45),
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::single_section(text.as_str().to_owned(), format);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let edit = egui::TextEdit::multiline(text)
        .layouter(&mut layouter)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(theme::TOKENS.space.md as i8, theme::TOKENS.space.sm as i8)))
        .font(font.clone())
        .text_color(theme::TOKENS.color.ink)
        .hint_text(hint(placeholder, &font))
        .desired_rows(2)
        .min_size(vec2(0.0, 2.0 * INPUT_FONT * 1.45 + 12.0))
        .desired_width(width);
    // The soft ground goes under the words, though its size is known only once they are laid out.
    let ground = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(edit);
    let r = CornerRadius::same(theme::TOKENS.radius.close as u8);
    ui.painter().set(ground, egui::epaint::RectShape::filled(response.rect, r, theme::TOKENS.color.soft));
    if response.has_focus() {
        focus_edge(ui.painter(), response.rect);
    }
    response
}

/// `.panel-label` / `.acts-label`: 11.5px at 600, muted.
fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::sans_weight(theme::TOKENS.text.label, Weight::Semibold)).color(theme::TOKENS.color.muted));
}

/// Draws the panel and says what the person did. `fallback` is where it opens when it was not
/// opened by the pointer (the feature's place in the rows).
pub fn show(ctx: &egui::Context, card: &mut FeatureCard, fallback: Pos2) -> Outcome {
    let mut outcome = Outcome::default();
    let anchor = *card.anchor.get_or_insert(fallback);
    let screen = ctx.content_rect();
    let size = vec2(WIDTH, card.height.max(1.0));
    let corner = placement(anchor, size, screen);
    let base = Id::unique("feature-card");
    let frame = egui::Frame::new()
        .fill(theme::TOKENS.color.float)
        .corner_radius(theme::TOKENS.page.card_radius)
        .inner_margin(PAD)
        .shadow(theme::TOKENS.shadow.soft_card);
    let mut kind_rect = Rect::NOTHING;
    let mut mix_rect = Rect::NOTHING;
    // `animation: feature-card-in 0.12s ease-out both`: opacity only.
    let appearing = crate::primitives::entrance(ctx, base, 0.12);
    let shown = egui::Area::new(base).order(egui::Order::Tooltip).fixed_pos(corner).fade_in(false).show(ctx, |ui| {
        ui.set_opacity(appearing);
        frame.show(ui, |ui| {
            let inner = WIDTH - f32::from(PAD.left) - f32::from(PAD.right);
            ui.set_width(inner);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            head(ui, card, base, inner, &mut outcome);
            ui.add_space(theme::TOKENS.space.md);
            kind_rect = kind_row(ui, card, inner, &mut outcome);
            ui.add_space(theme::TOKENS.space.feature_row);
            mix_rect = colour_row(ui, card, base, inner, &mut outcome);
            ui.add_space(theme::TOKENS.space.feature_row);
            span_row(ui, card, base, inner, &mut outcome);
            ui.add_space(theme::TOKENS.space.feature_section);
            if let Some(actions) = crate::acts_on::show(ui, &mut card.acts, base, true) {
                outcome.actions = Some(actions);
            }
            for (title, text, id, placeholder) in [
                ("Why it\u{2019}s here", &mut card.edit.purpose, base.with("purpose"), "so it can be seen on a western"),
                (
                    "What it does",
                    &mut card.edit.description,
                    base.with("description"),
                    "an epitope tag; eight residues, recognised by anti-FLAG antibodies",
                ),
            ] {
                ui.add_space(theme::TOKENS.space.feature_field);
                label(ui, title);
                ui.add_space(theme::TOKENS.space.feature_tight);
                if area_input(ui, text, id, placeholder).lost_focus() {
                    outcome.commit = true;
                }
            }
            if let Some(source) = &card.source {
                ui.add_space(theme::TOKENS.space.feature_source);
                source_chip(ui, source);
            }
        });
    });
    let height = shown.response.rect.height();
    if (height - card.height).abs() > 0.5 {
        card.height = height;
        ctx.request_repaint();
    }
    if card.picking {
        pick_kind(ctx, card, kind_rect, &mut outcome);
    }
    if card.mixing {
        mix_colour(ctx, card, base, mix_rect, &mut outcome);
    }
    // Escape closes it when the keys are in it or nowhere (the web listens on the panel itself);
    // what was being typed and not yet left is let go. A field elsewhere keeps its own Escape.
    let [verb, filter] = crate::acts_on::field_ids(base);
    let ours = [
        base.with("name"),
        base.with("purpose"),
        base.with("description"),
        base.with(("span", 0)),
        base.with(("span", 1)),
        base.with("hex"),
        verb,
        filter,
    ];
    let elsewhere = ctx.memory(|m| m.focused()).is_some_and(|id| !ours.contains(&id));
    // A press off it, and off the lists it opens, leaves it as leaving a field would: what was
    // typed is written, and it closes. A press on another feature opens that one's instead.
    let layers = [base, Id::unique("feature-card-kinds"), base.with("mixer"), Id::unique("acts-verbs")];
    let away = ctx.input(|i| (i.pointer.primary_pressed() || i.pointer.secondary_pressed()).then(|| i.pointer.interact_pos()).flatten());
    let off = away.is_some_and(|at| ctx.layer_id_at(at).is_none_or(|layer| !layers.contains(&layer.id)));
    let first = !card.shown;
    card.shown = true;
    if off && !first {
        return Outcome { commit: card.changed(), close: true, actions: outcome.actions };
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) && !elsewhere {
        if card.picking {
            card.picking = false;
        } else if card.mixing {
            card.mixing = false;
            outcome.commit = true;
        } else {
            return Outcome { commit: false, close: true, actions: outcome.actions };
        }
    }
    outcome
}

/// `.feature-card-head`: the name, typeable in place, and ✕.
fn head(ui: &mut Ui, card: &mut FeatureCard, base: Id, inner: f32, outcome: &mut Outcome) {
    let font = theme::sans_weight(theme::TOKENS.text.card_title, Weight::Semibold);
    let height = 15.5 * 1.25 + 2.0;
    let (row, _) = ui.allocate_exact_size(vec2(inner, height), Sense::hover());
    let close = Rect::from_center_size(pos2(row.right() - 11.0, row.center().y), vec2(22.0, 22.0));
    let name_rect = Rect::from_min_max(pos2(row.left() - 3.0, row.top()), pos2(close.left() - 7.0, row.bottom()));
    let id = base.with("name");
    let hovered = ui.rect_contains_pointer(name_rect);
    let focused = ui.memory(|m| m.has_focus(id));
    if hovered && !focused {
        ui.painter().rect_filled(name_rect, CornerRadius::same(theme::TOKENS.radius.sm as u8), theme::TOKENS.color.cell_hover);
    }
    let edit = egui::TextEdit::singleline(&mut card.edit.name)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(theme::TOKENS.space.feature_name_x as i8, theme::TOKENS.space.feature_name_y as i8)))
        .font(font)
        .text_color(theme::TOKENS.color.ink)
        .align(Align2::LEFT_CENTER);
    let name = ui.put(name_rect, edit);
    if name.has_focus() {
        crate::primitives::focus_ring(ui.painter(), name_rect, theme::TOKENS.radius.sm, 1.0);
    }
    if name.lost_focus() {
        outcome.commit = true;
    }
    let x = ui.interact(close, base.with("close"), Sense::click()).on_hover_text("Close");
    if x.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    // A small round button, soft until it is pointed at.
    ui.painter().circle_filled(
        close.center(),
        close.width() / 2.0,
        if x.hovered() { theme::TOKENS.color.cell_active } else { theme::TOKENS.color.soft },
    );
    icon::paint(ui.painter(), close.center(), 12.0, lucide::X, if x.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted });
    if x.clicked() {
        outcome.close = true;
    }
}

/// `.panel-row`: what it is, and which way it reads. Gives the box of the kind's choice.
fn kind_row(ui: &mut Ui, card: &mut FeatureCard, inner: f32, outcome: &mut Outcome) -> Rect {
    let (row, _) = ui.allocate_exact_size(vec2(inner, INPUT_H), Sense::hover());
    // `.panel-seg`: two buttons of 4px 9px round a 13px arrow, inside a hairline.
    let seg_w = 2.0 * (9.0 + 14.0 + 9.0) + 2.0;
    let seg = Rect::from_min_max(pos2(row.right() - seg_w, row.top() + 1.0), pos2(row.right(), row.bottom() - 1.0));
    let kind = Rect::from_min_max(row.min, pos2(seg.left() - 8.0, row.bottom()));
    let response = ui.interact(kind, Id::unique("feature-card").with("kind"), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.clicked() {
        card.picking = !card.picking;
    }
    let painter = ui.painter();
    soft_field(painter, kind, card.picking);
    let shown = CATEGORIES.iter().find(|(key, _)| *key == card.edit.category).map_or(card.type_word.as_str(), |(_, label)| *label);
    painter.with_clip_rect(kind.shrink(1.0)).text(
        pos2(kind.left() + 8.0, kind.center().y),
        Align2::LEFT_CENTER,
        shown,
        theme::sans(INPUT_FONT),
        theme::TOKENS.color.ink,
    );
    icon::paint(painter, pos2(kind.right() - 14.0, kind.center().y), 13.0, lucide::CHEVRON_DOWN, theme::TOKENS.color.ink);

    painter.rect_filled(seg, CornerRadius::same(theme::TOKENS.radius.close as u8), theme::TOKENS.color.soft);
    let half = (seg.width() - 2.0) / 2.0;
    for (i, (forward, arrow)) in [(true, lucide::ARROW_RIGHT), (false, lucide::ARROW_LEFT)].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(seg.left() + 1.0 + half * i as f32, seg.top() + 1.0), vec2(half, seg.height() - 2.0));
        let press = ui.interact(r, Id::unique("feature-card").with(("way", i)), Sense::click());
        let on = card.edit.forward == forward;
        let painter = ui.painter();
        if on {
            // The way it reads: a white chip on the soft ground, lifted.
            let chip = r.shrink(1.0);
            crate::primitives::shadow(painter, chip, theme::TOKENS.radius.switch, theme::TOKENS.shadow.one);
            painter.rect_filled(chip, CornerRadius::same(theme::TOKENS.radius.switch as u8), theme::TOKENS.color.float);
        }
        icon::paint(painter, r.center(), 14.0, arrow, if on { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted });
        if press.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if press.clicked() {
            card.edit.forward = forward;
            outcome.commit = true;
        }
    }
    kind
}

/// The `<select>`'s list: "unspecified" (or the GenBank type) first, then the vocabulary.
fn pick_kind(ctx: &egui::Context, card: &mut FeatureCard, under: Rect, outcome: &mut Outcome) {
    let choices: Vec<(&str, String)> =
        std::iter::once(("", card.type_word.clone())).chain(CATEGORIES.iter().map(|(key, label)| (*key, (*label).to_string()))).collect();
    let item_h = 24.0;
    let shown = egui::Area::new(Id::unique("feature-card-kinds"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos2(under.left(), under.bottom() + 4.0))
        .fade_in(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::TOKENS.color.cell)
                .stroke(Stroke::new(1.0, theme::TOKENS.color.hairline))
                .corner_radius(theme::TOKENS.radius.sm)
                .inner_margin(theme::TOKENS.space.xs)
                .shadow(theme::TOKENS.shadow.menu)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    for (key, word) in &choices {
                        let (r, response) = ui.allocate_exact_size(vec2(under.width() - 8.0, item_h), Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(r, CornerRadius::from(theme::TOKENS.radius.row), theme::TOKENS.color.row_hover);
                        }
                        if *key == card.edit.category {
                            icon::paint(ui.painter(), pos2(r.left() + 10.0, r.center().y), 12.0, lucide::CHECK, theme::TOKENS.color.ink);
                        }
                        ui.painter().text(
                            pos2(r.left() + 24.0, r.center().y),
                            Align2::LEFT_CENTER,
                            word,
                            theme::sans(INPUT_FONT),
                            theme::TOKENS.color.ink,
                        );
                        if response.clicked() {
                            card.edit.category = (*key).to_string();
                            card.picking = false;
                            outcome.commit = true;
                        }
                    }
                });
        });
    let away = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten());
    if away.is_some_and(|at| !shown.response.rect.contains(at) && !under.contains(at)) {
        card.picking = false;
    }
}

/// `0xRRGGBB` as the record holds it.
fn colour_text(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

/// The swatch's size, and the room a ring takes round the one that is on.
const SWATCH: f32 = 16.0;
const SWATCH_RING: f32 = 3.0;

/// One round swatch, ringed when it is the colour the feature has. Gives its press.
fn swatch(ui: &mut Ui, at: Pos2, color: Color32, on: bool, id: Id, tip: &str) -> egui::Response {
    let rect = Rect::from_center_size(at, vec2(SWATCH + 2.0 * SWATCH_RING, SWATCH + 2.0 * SWATCH_RING));
    let press = ui.interact(rect, id, Sense::click()).on_hover_text(tip);
    if press.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let grow = if press.hovered() && !on { 1.0 } else { 0.0 };
    ui.painter().circle_filled(at, SWATCH / 2.0 + grow, color);
    if on {
        ui.painter().circle_stroke(at, SWATCH / 2.0 + SWATCH_RING - 0.75, Stroke::new(1.5, theme::TOKENS.color.ink));
    }
    press
}

/// Auto: a dot of the colour it would have, and the word. Gives whether it was pressed.
fn auto_chip(ui: &mut Ui, row: Rect, base: Id, color: Color32, on: bool) -> (Rect, bool) {
    let font = theme::sans(theme::TOKENS.text.ui);
    let word_w = crate::primitives::text_width(ui, "Auto", font.clone());
    let chip = Rect::from_min_size(pos2(row.left(), row.top() + 1.0), vec2(8.0 + 6.0 + 5.0 + word_w + 8.0, row.height() - 2.0));
    let press = ui.interact(chip, base.with("auto"), Sense::click()).on_hover_text("The colour of what it is");
    if press.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let r = CornerRadius::from(theme::TOKENS.radius.pill);
    let painter = ui.painter();
    if on {
        painter.rect_filled(chip, r, theme::TOKENS.color.cell_active);
    } else {
        painter.rect_filled(chip, r, theme::TOKENS.color.soft);
    }
    painter.circle_filled(pos2(chip.left() + 8.0 + 3.0, chip.center().y), 4.0, color);
    painter.text(
        pos2(chip.left() + 8.0 + 6.0 + 5.0, chip.center().y),
        Align2::LEFT_CENTER,
        "Auto",
        font,
        if on { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted },
    );
    (chip, press.clicked())
}

/// The colour it is drawn in: Auto (the colour of what it is), the swatches, and one of its own.
/// A swatch lands the moment it is pressed. Gives the box of the last swatch, which the picker
/// opens under.
fn colour_row(ui: &mut Ui, card: &mut FeatureCard, base: Id, inner: f32, outcome: &mut Outcome) -> Rect {
    let height = SWATCH + 2.0 * SWATCH_RING;
    let (row, _) = ui.allocate_exact_size(vec2(inner, height), Sense::hover());
    let chosen = bios_core::model::hex_colour(&card.edit.color);

    let (auto, pressed) = auto_chip(ui, row, base, card.auto_color, chosen.is_none());
    if pressed && chosen.is_some() {
        card.edit.color.clear();
        card.mixing = false;
        outcome.commit = true;
    }

    // The swatches, spread over what is left, and the picker's own at the end.
    let count = theme::FEATURE_SWATCHES.len() + 1;
    let from = auto.right() + 8.0 + height / 2.0;
    let step = (row.right() - height / 2.0 - from) / (count - 1) as f32;
    let at = |i: usize| pos2(from + step * i as f32, row.center().y);
    let mut ours = chosen.is_some();
    for (i, (name, color)) in theme::FEATURE_SWATCHES.iter().enumerate() {
        let on = chosen == Some(theme::rgb(*color));
        ours &= !on;
        if swatch(ui, at(i), *color, on, base.with(("swatch", i)), name).clicked() && !on {
            card.edit.color = colour_text(theme::rgb(*color));
            card.mixing = false;
            outcome.commit = true;
        }
    }
    let last = at(count - 1);
    let own = chosen.filter(|_| ours).map(theme::hex);
    let mix = swatch(ui, last, own.unwrap_or(theme::TOKENS.color.cell), own.is_some(), base.with("mix"), "A colour of your own");
    if own.is_none() {
        ui.painter().circle_stroke(last, SWATCH / 2.0 - 0.5, Stroke::new(1.0, theme::TOKENS.color.hairline_strong));
        icon::paint(ui.painter(), last, 11.0, lucide::PLUS, theme::TOKENS.color.muted);
    }
    if mix.clicked() {
        card.mixing = !card.mixing;
        if card.mixing {
            let from = chosen.unwrap_or_else(|| theme::rgb(card.auto_color));
            card.hex_text = colour_text(from);
            card.hsv = hsv_of(from);
        } else {
            outcome.commit = true;
        }
    }
    mix.rect
}

/// The picker for a colour of one's own, under its swatch: a field of shades, a strip of hues and
/// the hex written out. The feature shows each colour as it is picked; it is written when the
/// picker closes, so dragging through a hundred colours is one change in the history.
fn mix_colour(ctx: &egui::Context, card: &mut FeatureCard, base: Id, under: Rect, outcome: &mut Outcome) {
    let width = 220.0;
    let inner = width - 2.0 * theme::TOKENS.space.md;
    let screen = ctx.content_rect();
    let left = (under.right() - width).max(screen.left() + EDGE);
    let shown =
        egui::Area::new(base.with("mixer")).order(egui::Order::Tooltip).fixed_pos(pos2(left, under.bottom() + 4.0)).fade_in(false).show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::TOKENS.color.cell)
                .stroke(Stroke::new(1.0, theme::TOKENS.color.hairline))
                .corner_radius(theme::TOKENS.radius.sm)
                .inner_margin(theme::TOKENS.space.md)
                .shadow(theme::TOKENS.shadow.menu)
                .show(ui, |ui| {
                    ui.set_width(inner);
                    ui.spacing_mut().item_spacing = vec2(0.0, theme::TOKENS.space.sm);
                    let [h, sat, val] = &mut card.hsv;
                    let mut moved = shade_field(ui, inner, *h, sat, val);
                    moved |= hue_strip(ui, inner, h);
                    if moved {
                        card.edit.color = colour_text(rgb_of(card.hsv));
                        card.hex_text = card.edit.color.clone();
                    }
                    let (field, _) = ui.allocate_exact_size(vec2(inner, INPUT_H), Sense::hover());
                    let typed = line_input(ui, field, &mut card.hex_text, base.with("hex"), "#2f6fe4");
                    if typed.lost_focus() {
                        match bios_core::model::hex_colour(&card.hex_text) {
                            Some(rgb) => {
                                card.edit.color = colour_text(rgb);
                                card.hsv = hsv_of(rgb);
                            }
                            None => card.hex_text = card.edit.color.clone(),
                        }
                        if ui.input(|i| i.key_pressed(Key::Enter)) {
                            card.mixing = false;
                            outcome.commit = true;
                        }
                    }
                });
        });
    let away = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten());
    if away.is_some_and(|at| !shown.response.rect.contains(at) && !under.contains(at)) {
        card.mixing = false;
        outcome.commit = true;
    }
}

/// Saturation across and value up, at one hue: white top left, the hue top right, black below.
/// Gives whether the pointer moved the colour.
fn shade_field(ui: &mut Ui, width: f32, hue: f32, sat: &mut f32, val: &mut f32) -> bool {
    // A grid of quads, so the two triangles of each stay close to the true blend.
    const STEPS: u32 = 12;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 132.0), Sense::click_and_drag());
    let mut mesh = egui::Mesh::default();
    for j in 0..=STEPS {
        for i in 0..=STEPS {
            let (s, t) = (i as f32 / STEPS as f32, j as f32 / STEPS as f32);
            let [r, g, b] = rgb_bytes(rgb_of([hue, s, 1.0 - t]));
            mesh.colored_vertex(pos2(rect.left() + s * rect.width(), rect.top() + t * rect.height()), Color32::from_rgb(r, g, b));
        }
    }
    let row = STEPS + 1;
    for j in 0..STEPS {
        for i in 0..STEPS {
            let k = j * row + i;
            mesh.add_triangle(k, k + 1, k + row);
            mesh.add_triangle(k + 1, k + row + 1, k + row);
        }
    }
    ui.painter().add(mesh);
    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, theme::TOKENS.color.hairline), StrokeKind::Inside);
    let mut moved = false;
    if let Some(p) = response.interact_pointer_pos() {
        *sat = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        *val = 1.0 - ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        moved = true;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    let mark = pos2(rect.left() + *sat * rect.width(), rect.top() + (1.0 - *val) * rect.height());
    ui.painter().circle_stroke(mark, 5.0, Stroke::new(2.0, theme::TOKENS.color.cell));
    ui.painter().circle_stroke(mark, 6.5, Stroke::new(1.0, theme::TOKENS.color.ink));
    moved
}

/// Every hue, left to right. Gives whether the pointer moved it.
fn hue_strip(ui: &mut Ui, width: f32, hue: &mut f32) -> bool {
    const STOPS: u32 = 12;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 12.0), Sense::click_and_drag());
    let mut mesh = egui::Mesh::default();
    for i in 0..=STOPS {
        let h = i as f32 / STOPS as f32;
        let [r, g, b] = rgb_bytes(rgb_of([h, 1.0, 1.0]));
        let x = rect.left() + h * rect.width();
        mesh.colored_vertex(pos2(x, rect.top()), Color32::from_rgb(r, g, b));
        mesh.colored_vertex(pos2(x, rect.bottom()), Color32::from_rgb(r, g, b));
        if i > 0 {
            let k = 2 * i;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    ui.painter().add(mesh);
    let mut moved = false;
    if let Some(p) = response.interact_pointer_pos() {
        *hue = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        moved = true;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let knob = Rect::from_center_size(pos2(rect.left() + *hue * rect.width(), rect.center().y), vec2(5.0, rect.height() + 4.0));
    ui.painter().rect(knob, CornerRadius::same(2), theme::TOKENS.color.cell, Stroke::new(1.0, theme::TOKENS.color.ink), StrokeKind::Middle);
    moved
}

fn rgb_bytes(rgb: u32) -> [u8; 3] {
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
}

/// Hue, saturation and value (each 0 to 1) as `0xRRGGBB`, the way colour pickers mean them.
fn rgb_of([h, s, v]: [f32; 3]) -> u32 {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((h6 % 2.0) - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let byte = |f: f32| u32::from(((f + m) * 255.0).round().clamp(0.0, 255.0) as u8);
    (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

/// `0xRRGGBB` as hue, saturation and value, each 0 to 1. Grey has hue 0.
fn hsv_of(rgb: u32) -> [f32; 3] {
    let [r, g, b] = rgb_bytes(rgb).map(|c| f32::from(c) / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if max <= f32::EPSILON { 0.0 } else { d / max }, max]
}

/// `.panel-span`: start and end, typeable, and the length.
fn span_row(ui: &mut Ui, card: &mut FeatureCard, base: Id, inner: f32, outcome: &mut Outcome) {
    let (row, _) = ui.allocate_exact_size(vec2(inner, INPUT_H), Sense::hover());
    let start = Rect::from_min_size(row.min, vec2(74.0, INPUT_H));
    let dots = theme::sans(INPUT_FONT);
    let dots_w = crate::primitives::text_width(ui, "..", dots.clone());
    let end = Rect::from_min_size(pos2(start.right() + 6.0 + dots_w + 6.0, row.top()), vec2(74.0, INPUT_H));
    let baseline_y = row.center().y;
    ui.painter().text(pos2(start.right() + 6.0, baseline_y), Align2::LEFT_CENTER, "..", dots, theme::TOKENS.color.muted);
    for (rect, which) in [(start, 0), (end, 1)] {
        let text = if which == 0 { &mut card.start_text } else { &mut card.end_text };
        text.retain(|c| c.is_ascii_digit());
        let response = line_input(ui, rect, text, base.with(("span", which)), "");
        if response.lost_focus() {
            let parsed = text.parse::<usize>().ok().filter(|n| *n >= 1);
            let slot = if which == 0 { &mut card.edit.start } else { &mut card.edit.end };
            match parsed {
                Some(n) => *slot = n,
                None => *text = slot.to_string(),
            }
            outcome.commit = true;
        }
    }
    let live = |text: &str, was: usize| text.parse::<usize>().unwrap_or(was);
    let length = (live(&card.end_text, card.edit.end) + 1).saturating_sub(live(&card.start_text, card.edit.start));
    ui.painter().text(
        pos2(row.right(), baseline_y),
        Align2::RIGHT_CENTER,
        format!("{} bp", thousands(length)),
        theme::sans(theme::TOKENS.text.ui),
        theme::TOKENS.color.muted,
    );
}

/// `.feature-card-source`: who said it. A claim someone made and one that was guessed never weigh
/// the same.
fn source_chip(ui: &mut Ui, source: &str) {
    let human = source == "human";
    let text = if human { "you said this" } else { "suggested" };
    let font = theme::sans_weight(theme::TOKENS.text.caption, Weight::Book);
    let width = crate::primitives::text_width(ui, text, font.clone()) + 12.0;
    let (r, _) = ui.allocate_exact_size(vec2(width, theme::TOKENS.text.caption * 1.25 + 4.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::from(theme::TOKENS.radius.pill), theme::TOKENS.color.tag_ground);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font, if human { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted });
}

pub(crate) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use bios_core::genbank;
    use egui::{Rect, pos2, vec2};

    use super::{FeatureCard, placement};

    const FILE: &str = "LOCUS       t                         40 bp    DNA     circular SYN 01-JAN-2026\n\
FEATURES             Location/Qualifiers\n     CDS             3..12\n                     /label=\"T7 pol\"\n                     \
/note=\"bios-id: a\"\n                     /note=\"bios-act: transcribes > b, construct\"\n                     /note=\"bios-use: drives it\"\n                     \
/note=\"bios-use-source: human\"\n     promoter        complement(20..30)\n                     /label=\"pT7\"\n                     /note=\"bios-id: b\"\n\
ORIGIN\n        1 acgtggatcc gatcaaaaac ccccgggggt tttttacgta\n//\n";

    #[test]
    fn the_panel_reads_the_record_and_both_ends_of_what_acts_on_what() {
        let c = genbank::read(FILE).unwrap();
        let pol = FeatureCard::of(&c, 0).unwrap();
        assert_eq!((pol.was.start, pol.was.end, pol.was.forward), (3, 12, true));
        assert_eq!(pol.was.purpose, "drives it");
        assert_eq!(pol.type_word, "CDS", "nothing said about what it is: the empty choice names the GenBank type");
        assert_eq!(pol.source.as_deref(), Some("human"));
        assert_eq!(pol.acts.statements.len(), 1);
        assert_eq!(pol.acts.statements[0].names, ["pT7", "this construct"]);
        let promoter = FeatureCard::of(&c, 1).unwrap();
        assert!(!promoter.was.forward);
        assert_eq!(promoter.acts.acted_on.iter().map(|(n, v, _)| (n.as_str(), v.as_str())).collect::<Vec<_>>(), [("T7 pol", "transcribes")]);
        assert!(FeatureCard::of(&c, 2).is_none());
    }

    #[test]
    fn a_colour_of_ones_own_goes_round_hue_saturation_and_value_and_back() {
        for rgb in [0x2f6fe4, 0xf5d000, 0x000000, 0xffffff, 0x8b8479, 0xc0479b, 0xff0000] {
            assert_eq!(super::rgb_of(super::hsv_of(rgb)), rgb, "{rgb:06x}");
        }
        assert_eq!(super::rgb_of([0.0, 1.0, 1.0]), 0xff0000);
        assert_eq!(super::rgb_of([1.0 / 3.0, 1.0, 1.0]), 0x00ff00);
        assert_eq!(super::rgb_of([0.5, 0.0, 1.0]), 0xffffff, "no saturation is grey whatever the hue");
    }

    #[test]
    fn it_sits_above_the_point_and_flips_below_when_there_is_no_room() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0));
        let size = vec2(340.0, 321.0);
        // The web, measured: GFP clicked at (1301, 684) put the card's top-left at (1088, 353).
        let above = placement(pos2(1301.0, 684.5), size, screen);
        assert_eq!((above.x, above.y.round()), (1088.0, 354.0));
        let below = placement(pos2(400.0, 100.0), size, screen);
        assert_eq!((below.x, below.y), (230.0, 110.0), "under the point, by its own offset");
    }
}
