//! The first screen: the sign-up for news in a column on the left, and on the right a calm panel
//! with the mark, "Welcome to Bios" and one line on what Bios is (Max, 2026-12-07). A narrow
//! window keeps the form and leaves the panel out.
//!
//! The column holds one thing at a time: the form, the wait for Google sign-in in the browser, or
//! what came of it. Everything in it starts at one edge and is one width, with one rhythm of gaps
//! (`theme::TOKENS.first_run`). Not Now is always there and as easy as signing up.

use std::sync::{Arc, OnceLock};

use bios_core::genbank;
use bios_engine::join;
use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Align2, CursorIcon, Galley, Id, Key, Rect, Sense, Stroke, StrokeKind, TextEdit, pos2, vec2};

use crate::feature_card::input_frame;
use crate::intro::r;
use crate::theme::{self, Weight};
use crate::{map, mark};

pub const WELCOME: &str = "Welcome to Bios";
pub const ABOUT: &str = "An open gene editor that works with your AI agent.";
pub const TITLE: &str = "Sign up";
pub const LEDE: &str = "Get updates on new versions of Bios and future features.";
pub const GOOGLE: &str = "Continue with Google";
pub const SIGN_UP: &str = "Sign Up";
pub const SENDING: &str = "Signing Up\u{2026}";
pub const NOT_NOW: &str = "Not Now";
pub const CONSENT: &str = "We'll email you about Bios: new versions and the occasional note. Unsubscribe from any email.";
pub const PRIVACY: &str = "Privacy";
pub const BROWSER_TITLE: &str = "Finish in your browser";
pub const BROWSER: &str = "We opened Google sign-in in your browser. Come back here when it says you're signed up.";
pub const CANCEL: &str = "Cancel";
pub const CONTINUE: &str = "Continue";

/// Where the column stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Writing,
    /// A sign-up by email on its way: Sign Up waits and says so, and the fields hold still.
    Sending,
    /// Google sign-in is open in the browser, and the window waits for the site to say it is done.
    Browser,
    /// What came of it.
    Done(Done),
}

/// What came of a sign-up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// A link was mailed to this address; clicking it finishes the sign-up and signs this
    /// computer in.
    CheckEmail(String),
    /// The address was on the list already; a sign-in link was mailed to it, to prove it is theirs.
    SignInLink(String),
    /// The address was signed up and confirmed before (a site that sends no link).
    Already,
    /// Signed up there and then (a site that asks for no confirmation).
    SignedUp,
    /// Signed up, and this computer signed in, as this first name: with Google, or the emailed
    /// link clicked while the screen waited.
    SignedIn(String),
}

impl Done {
    /// The heading and the line under it.
    pub fn says(&self) -> (String, String) {
        let later = "We'll write when there's something new.".to_string();
        match self {
            Done::CheckEmail(email) => (
                "Check your email".into(),
                format!("We sent a link to {email}. Click it to finish signing up. If it isn't there in a minute, look in spam."),
            ),
            Done::SignInLink(email) => (
                "Check your email".into(),
                format!("You're already signed up. We sent a sign-in link to {email} \u{2014} click it to sign in this computer."),
            ),
            Done::Already => ("You're already signed up.".into(), later),
            Done::SignedUp => ("Thank you".into(), format!("You're signed up. {later}")),
            Done::SignedIn(first) if first.is_empty() => ("You're signed up.".into(), later),
            Done::SignedIn(first) => (format!("You're signed up, {first}."), later),
        }
    }
}

/// The column while the screen is up: what has been typed, and how far it got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignUpSheet {
    pub name: String,
    pub email: String,
    /// What stopped the last try, said plainly.
    pub problem: Option<String>,
    pub stage: Stage,
    /// Sign Up can be pressed: there is a name, and an address that looks like one. The window
    /// decides, since the check is the engine's.
    pub ready: bool,
    focused: bool,
}

/// What was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignedUp {
    /// Sign Up, or return in a field.
    Submit,
    /// Continue with Google.
    Google,
    /// Not Now, or esc.
    Skip,
    /// Cancel while the browser is open, or esc: back to the form.
    Cancel,
    /// Continue once it is done, or return or esc.
    Continue,
}

/// Draws the screen over `full`, the whole window, with `privacy` as where its Privacy link goes
/// and the welcome panel's ring turned to `turn`, a fraction of the molecule. `head` is handed the
/// window's head band in the screen's own layer, for the window to keep it its drag handle. Gives
/// back what was pressed.
pub fn show(
    ui: &mut egui::Ui,
    full: Rect,
    sheet: &mut SignUpSheet,
    (privacy, turn): (&str, f64),
    head: &mut dyn FnMut(&mut egui::Ui, Rect),
) -> Option<SignedUp> {
    let t = theme::TOKENS.first_run;
    let mut chosen = None;
    egui::Area::new(Id::unique("first-run")).order(egui::Order::Foreground).fixed_pos(full.min).fade_in(false).show(ui.ctx(), |ui| {
        // The screen takes every click meant for the window behind it.
        let _ = ui.interact(full, ui.scope_id().with("first-run-ground"), Sense::click());
        head(ui, Rect::from_min_size(full.min, vec2(full.width(), theme::TOKENS.size.head_h)));
        let painter = ui.painter().clone();
        painter.rect_filled(full, 0.0, theme::TOKENS.color.canvas);
        let split = full.width() >= t.split_min;
        let form_area = if split { Rect::from_min_max(full.min, pos2(full.center().x, full.bottom())) } else { full };
        if split {
            let panel = Rect::from_min_max(pos2(full.center().x, full.top()), full.max).shrink(t.panel_inset);
            welcome_panel(ui, &painter, panel, turn);
        }
        let column = Rect::from_center_size(form_area.center(), vec2(t.column.min(form_area.width() - 2.0 * t.group_gap), form_area.height()));
        chosen = match sheet.stage.clone() {
            Stage::Writing | Stage::Sending => form(ui, &painter, column, sheet),
            Stage::Browser => told(ui, &painter, column, (BROWSER_TITLE, BROWSER), (CANCEL, false), SignedUp::Cancel),
            Stage::Done(done) => {
                let (title, says) = done.says();
                told(ui, &painter, column, (&title, &says), (CONTINUE, true), SignedUp::Continue)
            }
        };
        // The footnote stands at the foot of the column's half, out of the way of the form.
        if matches!(sheet.stage, Stage::Writing | Stage::Sending) {
            let (consent, link) = consent(ui, column.width());
            let at = pos2(column.left(), form_area.bottom() - t.group_gap - consent.size().y);
            painter.galley(at, consent, theme::TOKENS.color.muted);
            let link = link.translate(at.to_vec2());
            let response = ui.interact(link, ui.scope_id().with("first-run-privacy"), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                painter.line_segment([link.left_bottom(), link.right_bottom()], Stroke::new(1.0, theme::TOKENS.color.ink));
            }
            if response.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(privacy));
            }
        }
    });
    chosen
}

/// The panel: the mark, the welcome and one line, together in its middle.
fn welcome_panel(ui: &egui::Ui, painter: &egui::Painter, panel: Rect, turn: f64) {
    let t = theme::TOKENS.first_run;
    painter.rect_filled(panel, r(theme::TOKENS.radius.card), theme::TOKENS.color.welcome);
    let width = (panel.width() - 2.0 * t.group_gap).max(0.0);
    let title = text(ui, WELCOME, theme::sans_weight(theme::TOKENS.text.display_lg, theme::Weight::Bold), theme::TOKENS.color.ink, width);
    let about = text(ui, ABOUT, theme::sans(theme::TOKENS.text.lede), theme::TOKENS.color.muted, width);
    let words = title.size().y + theme::TOKENS.space.md + about.size().y;
    // The map is the panel's middle: as large as the panel allows beside the words under it.
    let side = width.min(panel.height() - 2.0 * t.group_gap - t.group_gap - words).min(t.map).max(0.0);
    let height = side + t.group_gap + words;
    let mut y = panel.center().y - height / 2.0;
    match puc19() {
        Some(ring) => {
            ring.draw(&painter.with_clip_rect(panel), Rect::from_center_size(pos2(panel.center().x, y + side / 2.0), vec2(side, side)), turn)
        }
        None => mark::paint(painter, pos2(panel.center().x, y + side / 2.0), t.mark),
    }
    y += side + t.group_gap;
    let (title_h, about_w) = (title.size().y, about.size().x);
    painter.galley(pos2(panel.center().x - title.size().x / 2.0, y), title, theme::TOKENS.color.ink);
    y += title_h + theme::TOKENS.space.md;
    painter.galley(pos2(panel.center().x - about_w / 2.0, y), about, theme::TOKENS.color.muted);
}

/// pUC19 (GenBank L09137), drawn by the editor's own map: what Bios is for, on the welcome
/// panel. Read once, from the copy built into Bios; `None` only if that copy could not be read.
fn puc19() -> Option<&'static map::Turning> {
    static RING: OnceLock<Option<map::Turning>> = OnceLock::new();
    RING.get_or_init(|| genbank::read(include_str!("../../bios-core/tests/fixtures/pUC19.gb")).ok().map(|c| map::Turning::of(&c))).as_ref()
}

/// The form: the heading, Google, an "or", the two fields, Sign Up and Not Now.
fn form(ui: &mut egui::Ui, painter: &egui::Painter, column: Rect, sheet: &mut SignUpSheet) -> Option<SignedUp> {
    let t = theme::TOKENS.first_run;
    let (x, w) = (column.left(), column.width());
    let mut chosen = None;
    let title = text(ui, TITLE, theme::sans_weight(theme::TOKENS.text.display, theme::Weight::Bold), theme::TOKENS.color.ink, w);
    let lede = text(ui, LEDE, theme::sans(theme::TOKENS.text.lead), theme::TOKENS.color.muted, w);
    let problem = sheet.problem.as_deref().map(|p| text(ui, p, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.danger_text, w));
    let label_h = theme::TOKENS.text.ui + 2.0;
    let field_block = label_h + t.label_gap + t.control_h;
    let or_h = theme::TOKENS.text.small + 2.0;
    let height = title.size().y
        + theme::TOKENS.space.md
        + lede.size().y
        + t.group_gap
        + t.control_h
        + t.row_gap
        + or_h
        + t.row_gap
        + field_block
        + t.row_gap
        + field_block
        + problem.as_ref().map_or(0.0, |p| t.row_gap + p.size().y)
        + t.group_gap
        + t.control_h
        + t.label_gap
        + t.control_h;
    let mut y = column.center().y - height / 2.0;
    let title_h = title.size().y;
    painter.galley(pos2(x, y), title, theme::TOKENS.color.ink);
    y += title_h + theme::TOKENS.space.md;
    let lede_h = lede.size().y;
    painter.galley(pos2(x, y), lede, theme::TOKENS.color.muted);
    y += lede_h + t.group_gap;
    let writing = sheet.stage == Stage::Writing;
    if button(ui, painter, Rect::from_min_size(pos2(x, y), vec2(w, t.control_h)), GOOGLE, Look::Ghost, writing) {
        chosen = Some(SignedUp::Google);
    }
    y += t.control_h + t.row_gap;
    or(ui, painter, x, y + or_h / 2.0, w);
    y += or_h + t.row_gap;
    let name = field(ui, painter, (x, y, w), ("Name", join::NAME_LIMIT), &mut sheet.name, writing);
    y += field_block + t.row_gap;
    let email = field(ui, painter, (x, y, w), ("Email", join::EMAIL_LIMIT), &mut sheet.email, writing);
    y += field_block;
    if !sheet.focused {
        // The name has the keys from the start. Asked of the memory, not the response: a
        // response has focus only while the window has it too, and a window opened behind
        // another would ask forever.
        name.request_focus();
        sheet.focused = ui.memory(|m| m.has_focus(name.id) || m.has_focus(email.id));
    }
    let entered = ui.input(|i| i.key_pressed(Key::Enter));
    if entered && name.lost_focus() && sheet.email.trim().is_empty() {
        // Return in the name goes on to the address while there is none.
        email.request_focus();
    } else if entered && (name.lost_focus() || email.lost_focus()) && writing {
        chosen = Some(SignedUp::Submit);
    }
    if let Some(problem) = problem {
        y += t.row_gap;
        let h = problem.size().y;
        painter.galley(pos2(x, y), problem, theme::TOKENS.color.danger_text);
        y += h;
    }
    y += t.group_gap;
    let sign_up = if writing { SIGN_UP } else { SENDING };
    if button(ui, painter, Rect::from_min_size(pos2(x, y), vec2(w, t.control_h)), sign_up, Look::Solid, writing && sheet.ready) {
        chosen = Some(SignedUp::Submit);
    }
    y += t.control_h + t.label_gap;
    if button(ui, painter, Rect::from_min_size(pos2(x, y), vec2(w, t.control_h)), NOT_NOW, Look::Quiet, true) {
        chosen = Some(SignedUp::Skip);
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        chosen = Some(SignedUp::Skip);
    }
    chosen
}

/// The column with a heading, a line and one button: the wait for the browser, and what came of
/// a sign-up. `action` is the button's words and whether it is the solid one; return presses a
/// solid one, esc either.
fn told(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    column: Rect,
    (title, says): (&str, &str),
    action: (&str, bool),
    pressed: SignedUp,
) -> Option<SignedUp> {
    let t = theme::TOKENS.first_run;
    let (x, w) = (column.left(), column.width());
    let title = text(ui, title, theme::sans_weight(theme::TOKENS.text.display, theme::Weight::Bold), theme::TOKENS.color.ink, w);
    let says = text(ui, says, theme::sans(theme::TOKENS.text.lead), theme::TOKENS.color.muted, w);
    let height = title.size().y + theme::TOKENS.space.md + says.size().y + t.group_gap + t.control_h;
    let mut y = column.center().y - height / 2.0;
    let title_h = title.size().y;
    painter.galley(pos2(x, y), title, theme::TOKENS.color.ink);
    y += title_h + theme::TOKENS.space.md;
    let says_h = says.size().y;
    painter.galley(pos2(x, y), says, theme::TOKENS.color.muted);
    y += says_h + t.group_gap;
    let (words, solid) = action;
    let look = if solid { Look::Solid } else { Look::Ghost };
    let mut chosen = button(ui, painter, Rect::from_min_size(pos2(x, y), vec2(w, t.control_h)), words, look, true).then_some(pressed);
    if ui.input(|i| i.key_pressed(Key::Escape) || (solid && i.key_pressed(Key::Enter))) {
        chosen = Some(pressed);
    }
    chosen
}

fn text(ui: &egui::Ui, text: &str, font: egui::FontId, color: egui::Color32, width: f32) -> Arc<Galley> {
    ui.fonts_mut(|f| f.layout(text.to_string(), font, color, width))
}

/// A hairline either side of a small "or", across the column, centred on `y`.
fn or(ui: &egui::Ui, painter: &egui::Painter, x: f32, y: f32, width: f32) {
    let font = theme::sans(theme::TOKENS.text.small);
    let word = text(ui, "or", font, theme::TOKENS.color.muted, width);
    let gap = theme::TOKENS.space.lg;
    let middle = x + width / 2.0;
    let half = word.size().x / 2.0 + gap;
    let line = Stroke::new(1.0, theme::TOKENS.color.hairline);
    painter.line_segment([pos2(x, y), pos2(middle - half, y)], line);
    painter.line_segment([pos2(middle + half, y), pos2(x + width, y)], line);
    painter.galley(pos2(middle - word.size().x / 2.0, y - word.size().y / 2.0), word, theme::TOKENS.color.muted);
}

/// The consent line and its Privacy link, laid out to `width`; gives back the link's rect from
/// the line's top left.
fn consent(ui: &egui::Ui, width: f32) -> (Arc<Galley>, Rect) {
    let size = theme::TOKENS.text.small;
    let plain = TextFormat { font_id: theme::sans(size), color: theme::TOKENS.color.muted, line_height: Some(size * 1.45), ..Default::default() };
    let link = TextFormat { font_id: theme::sans_weight(size, Weight::Book), color: theme::TOKENS.color.ink, ..plain.clone() };
    let mut job = LayoutJob { wrap: egui::text::TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
    job.append(CONSENT, 0.0, plain.clone());
    job.append(" ", 0.0, plain);
    let from = job.text.chars().count();
    job.append(PRIVACY, 0.0, link);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let start = galley.pos_from_cursor(CCursor::new(from));
    let end = galley.pos_from_cursor(CCursor::new(from + PRIVACY.chars().count()));
    (galley, Rect::from_min_max(start.min, pos2(end.max.x, start.max.y)))
}

/// A field with its label above it, at `(x, y)` and `width` wide, taking at most `limit`
/// characters. Gives the response of the text.
fn field(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    (x, y, width): (f32, f32, f32),
    (label, limit): (&str, usize),
    value: &mut String,
    editable: bool,
) -> egui::Response {
    let t = theme::TOKENS.first_run;
    painter.text(pos2(x, y), Align2::LEFT_TOP, label, theme::sans_weight(theme::TOKENS.text.ui, Weight::Book), theme::TOKENS.color.ink);
    let at = Rect::from_min_size(pos2(x, y + theme::TOKENS.text.ui + 2.0 + t.label_gap), vec2(width, t.control_h));
    painter.rect_filled(at, r(theme::TOKENS.radius.sm), theme::TOKENS.color.float);
    let edit = TextEdit::singleline(value)
        .id(Id::unique(("first-run-field", label)))
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(theme::TOKENS.space.lg as i8, 0)))
        .font(theme::sans(theme::TOKENS.text.lead))
        .text_color(if editable { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted })
        .char_limit(limit)
        .interactive(editable)
        .align(Align2::LEFT_CENTER);
    let response = ui.put(at, edit);
    input_frame(painter, at, response.has_focus());
    response
}

/// How a button in the column is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Ink, lightening on hover: the one thing to press.
    Solid,
    /// A ring, filling on hover: the other way.
    Ghost,
    /// Words alone, darkening on hover: the way out.
    Quiet,
}

/// A button across the column, its words in its middle. One that cannot be pressed takes no
/// hover: a solid one drops to ink at 35%, any other to muted words. True when pressed.
fn button(ui: &egui::Ui, painter: &egui::Painter, at: Rect, words: &str, look: Look, enabled: bool) -> bool {
    let response = ui.interact(at, ui.scope_id().with(("first-run-button", words)), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && response.hovered();
    let radius = r(theme::TOKENS.radius.sm);
    let ink = match look {
        Look::Solid => {
            let fill = match (enabled, hovered) {
                (false, _) => theme::alpha(theme::TOKENS.color.accent, 0.35),
                (true, false) => theme::TOKENS.color.accent,
                (true, true) => theme::TOKENS.color.accent_hover,
            };
            painter.rect_filled(at, radius, fill);
            theme::TOKENS.color.on_accent
        }
        Look::Ghost => {
            painter.rect_filled(at, radius, if hovered { theme::TOKENS.color.row_hover } else { theme::TOKENS.color.float });
            painter.rect_stroke(at, radius, Stroke::new(1.0, theme::TOKENS.color.hairline_strong), StrokeKind::Inside);
            if enabled { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted }
        }
        Look::Quiet => {
            if hovered {
                theme::TOKENS.color.ink
            } else {
                theme::TOKENS.color.muted
            }
        }
    };
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.text(at.center(), Align2::CENTER_CENTER, words, theme::sans_weight(theme::TOKENS.text.body, Weight::Book), ink);
    enabled && response.clicked()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_welcome_panels_puc19_is_built_in_and_circular() {
        assert!(super::puc19().is_some(), "the copy built into Bios reads");
        let c = bios_core::genbank::read(include_str!("../../bios-core/tests/fixtures/pUC19.gb")).unwrap();
        assert!(c.circular && c.len() == 2686 && !c.features.is_empty(), "a ring, with something on it to turn");
    }
}
