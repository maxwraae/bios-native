//! What you are looking at: the open plasmid's name in the top-left corner of the work, and one
//! grey line under it, "2,686 bp · circular · Cloning vector pUC19": its length, its shape and the
//! file's own sentence about itself.
//!
//! The name is the page title, Bold at `title` (30), wrapping anywhere for up to two lines and
//! showing the rest under the pointer. The line under it is the sans at `body`, muted: one line
//! that unrolls under the pointer or on a click, which keeps it open.

use bios_core::Construct;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Color32, CornerRadius, FontId, Galley, Painter, Rect, Sense, Ui, pos2, vec2};
use std::sync::Arc;

use crate::theme;

/// `.plasmid-title`: `top: 8px; left: 16px; max-width: min(420px, 38%)`.
const TOP: f32 = theme::TOKENS.space.md;
const LEFT: f32 = theme::TOKENS.space.xl;
const MAX_W: f32 = 420.0;
/// The line under the name, open and shut: at most this wide and this share of the work, so a long
/// sentence stops short of the map's labels on its left, which come nearer as the work narrows.
const LINE_W: f32 = 320.0;
const LINE_SHARE: f32 = 0.24;

/// The sentence a file carries about itself: GenBank's DEFINITION, joined across its lines.
pub fn definition(construct: &Construct) -> String {
    let mut words: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in &construct.header {
        if let Some(rest) = line.strip_prefix("DEFINITION") {
            inside = true;
            words.push(rest.trim());
        } else if inside && line.starts_with(' ') {
            words.push(line.trim());
        } else if inside {
            break;
        }
    }
    words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `ownDescription`: the file's sentence, unless it is filler. "." is how an empty DEFINITION is
/// written and SnapGene stamps "synthetic circular DNA." into every export, so those, and a
/// sentence that only repeats the name, are no description at all.
pub fn own_description(construct: &Construct) -> String {
    let raw = definition(construct);
    let bare = raw.trim_end_matches('.').trim();
    if bare.is_empty() || filler(bare) || bare == construct.name {
        return String::new();
    }
    raw
}

/// `^(?:synthetic\s+)?(?:(?:circular|linear)\s+)?(?:dna|sequence)(?:\s+construct)?$`, ignoring case.
fn filler(text: &str) -> bool {
    let lower = text.to_lowercase();
    let mut words: Vec<&str> = lower.split_whitespace().collect();
    if words.first() == Some(&"synthetic") {
        words.remove(0);
    }
    if matches!(words.first(), Some(&"circular") | Some(&"linear")) {
        words.remove(0);
    }
    if words.last() == Some(&"construct") && words.len() > 1 {
        words.pop();
    }
    matches!(words.as_slice(), ["dna"] | ["sequence"])
}

/// `toLocaleString()` in English: 6093 → "6,093".
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// How one part of the title is set.
struct Face {
    font: FontId,
    line_height: f32,
    color: Color32,
    /// `word-break: break-all`: a plasmid name is one token, so it fills the line.
    anywhere: bool,
}

/// The name: Bold at `card_title`, in ink, the size a feature's name has on its card. Well under
/// the page titles elsewhere: the tab names it already, and the plasmid is what is looked at (Max,
/// 2026-12-11, and a size smaller again on 2026-12-14: "it is too big").
fn name_face() -> Face {
    Face {
        font: theme::sans_weight(theme::TOKENS.text.card_title, theme::Weight::Bold),
        line_height: theme::TOKENS.text.card_title * 1.15,
        color: theme::TOKENS.color.ink,
        anywhere: true,
    }
}

/// The line under the name: the sans at `ui`, muted.
fn line_face() -> Face {
    Face { font: theme::sans(theme::TOKENS.text.ui), line_height: theme::TOKENS.text.ui * 1.35, color: theme::TOKENS.color.muted, anywhere: false }
}

/// The line under the name: the length and shape, then the file's sentence when it has one.
pub fn subtitle(construct: &Construct) -> String {
    let mut parts = Vec::new();
    if !construct.is_empty() {
        parts.push(format!("{} bp", grouped(construct.len())));
        parts.push((if construct.circular { "circular" } else { "linear" }).to_string());
    }
    let description = own_description(construct);
    if !description.is_empty() {
        parts.push(description);
    }
    parts.join(" · ")
}

fn wrapped(ui: &Ui, text: &str, face: Face, width: f32, rows: usize) -> Arc<Galley> {
    let Face { font, line_height, color, anywhere } = face;
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat { font_id: font, color, line_height: Some(line_height), valign: Align::Center, ..TextFormat::default() },
    );
    job.wrap = TextWrapping { max_width: width, max_rows: rows, break_anywhere: anywhere, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The hover ground: the work's own ground behind the unrolled lines, padding cancelled by a
/// negative margin so the words do not move under the pointer.
fn ground(painter: &Painter, rect: Rect) {
    painter.rect_filled(
        rect.expand2(vec2(theme::TOKENS.space.sm, theme::TOKENS.space.xxs)),
        CornerRadius::same(theme::TOKENS.radius.sm as u8),
        theme::TOKENS.color.cell,
    );
}

/// The name being retyped in place, and whether its field has taken the keys yet.
#[derive(Clone, Debug, Default)]
struct Retyping {
    text: String,
    focused: bool,
}

/// Draws the title in the corner of `rect`, the work's cell. With `renamable`, a click on the name
/// retypes it in place, as the project's name is (Max, 2026-12-11): ⏎ or a press away gives the
/// new name back, Escape leaves it as it was.
pub fn show(ui: &mut Ui, rect: Rect, construct: &Construct, renamable: bool) -> Option<String> {
    if construct.name.is_empty() && construct.is_empty() {
        return None;
    }
    let mut renamed = None;
    let painter = ui.painter().with_clip_rect(rect);
    let width = MAX_W.min(rect.width() * 0.38).max(0.0);
    let left = rect.left() + LEFT;
    let mut y = rect.top() + TOP;
    let pinned_id = ui.scope_id().with("plasmid-title-pinned");

    let retyping_id = ui.scope_id().with("plasmid-title-retyping");
    let retyping = ui.data(|d| d.get_temp::<Retyping>(retyping_id)).filter(|_| renamable);
    if let Some(mut typing) = retyping {
        let face = name_face();
        let field = Rect::from_min_size(pos2(left, y), vec2(width, face.line_height));
        ground_field(&painter, field);
        let edit = egui::TextEdit::singleline(&mut typing.text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(face.font)
            .text_color(theme::TOKENS.color.ink)
            .desired_width(field.width());
        let response = ui.put(field, edit);
        if !typing.focused {
            response.request_focus();
            typing.focused = true;
        }
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && (response.has_focus() || response.lost_focus());
        if escaped || response.lost_focus() {
            ui.data_mut(|d| d.remove::<Retyping>(retyping_id));
            let typed = typing.text.trim().to_string();
            if !escaped && !typed.is_empty() && typed != construct.name {
                renamed = Some(typed);
            }
        } else {
            ui.data_mut(|d| d.insert_temp(retyping_id, typing));
        }
        y = field.bottom();
    } else if !construct.name.is_empty() {
        let shut = wrapped(ui, &construct.name, name_face(), width, 2);
        let shut_rect = Rect::from_min_size(pos2(left, y), shut.size());
        let sense = if renamable { Sense::click() } else { Sense::hover() };
        let tip = if renamable { format!("{} · click to rename", construct.name) } else { construct.name.clone() };
        let response = ui.interact(shut_rect, ui.scope_id().with("plasmid-title-name"), sense).on_hover_text(tip);
        if renamable && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if renamable && response.clicked() {
            ui.data_mut(|d| d.insert_temp(retyping_id, Retyping { text: construct.name.clone(), focused: false }));
        }
        let hovered = response.hovered();
        if hovered {
            let open = wrapped(ui, &construct.name, name_face(), width, 8);
            let open_rect = Rect::from_min_size(pos2(left, y), open.size());
            // Unrolled over what is below it, so it is drawn last, on its own layer.
            let top = ui.painter().clone().with_layer_id(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("plasmid-title-open")));
            ground(&top, open_rect);
            top.galley(open_rect.min, open, theme::TOKENS.color.ink);
        } else {
            painter.galley(shut_rect.min, shut.clone(), theme::TOKENS.color.ink);
        }
        y = shut_rect.bottom();
    }

    let line = subtitle(construct);
    if line.is_empty() {
        return renamed;
    }
    let line_w = LINE_W.min(rect.width() * LINE_SHARE).max(0.0);
    let at = pos2(left, y + theme::TOKENS.space.xxs);
    let shut = wrapped(ui, &line, line_face(), line_w, 1);
    let shut_rect = Rect::from_min_size(at, shut.size());
    let response = ui.interact(shut_rect, ui.scope_id().with("plasmid-title-desc"), Sense::click());
    let pinned = ui.data(|d| d.get_temp::<String>(pinned_id)).is_some_and(|p| p == line);
    if response.clicked() {
        ui.data_mut(|d| {
            if pinned {
                d.remove::<String>(pinned_id);
            } else {
                d.insert_temp(pinned_id, line.clone());
            }
        });
    }
    if response.hovered() || pinned {
        let open = wrapped(ui, &line, line_face(), line_w, 12);
        let open_rect = Rect::from_min_size(at, open.size());
        let top = ui.painter().clone().with_layer_id(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("plasmid-title-desc-open")));
        ground(&top, open_rect);
        top.galley(open_rect.min, open, theme::TOKENS.color.muted);
    } else {
        painter.galley(shut_rect.min, shut, theme::TOKENS.color.muted);
    }
    renamed
}

/// The field a name is retyped in: the cell's white with the strong hairline round it, as the
/// project's name is retyped in the sidebar.
fn ground_field(painter: &Painter, rect: Rect) {
    let r = rect.expand2(vec2(theme::TOKENS.space.sm, theme::TOKENS.space.xxs));
    let radius = CornerRadius::same(theme::TOKENS.radius.sm as u8);
    painter.rect_filled(r, radius, theme::TOKENS.color.cell);
    painter.rect_stroke(r, radius, egui::Stroke::new(1.0, theme::TOKENS.color.hairline_strong), egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use bios_core::Construct;

    use super::{grouped, own_description, subtitle};

    fn with(name: &str, header: &[&str]) -> Construct {
        Construct { name: name.into(), header: header.iter().map(|l| (*l).to_string()).collect(), ..Construct::default() }
    }

    #[test]
    fn the_description_is_the_definition_unless_it_is_filler() {
        let real = with(
            "wrap_demo",
            &["DEFINITION  Circular demo plasmid whose AmpR spans the origin", "            (join syntax).", "ACCESSION   wrap_demo"],
        );
        assert_eq!(own_description(&real), "Circular demo plasmid whose AmpR spans the origin (join syntax).");
        for filler in ["DEFINITION  .", "DEFINITION  synthetic circular DNA.", "DEFINITION  Linear sequence construct", "DEFINITION  pX."] {
            assert_eq!(own_description(&with("pX", &[filler])), "", "{filler}");
        }
        assert_eq!(own_description(&with("pX", &["ACCESSION   pX"])), "");
    }

    #[test]
    fn the_line_under_the_name_is_length_shape_and_sentence() {
        let mut c = with("pX", &["DEFINITION  Cloning vector pX."]);
        c.sequence = "ACGT".repeat(700);
        c.circular = true;
        assert_eq!(subtitle(&c), "2,800 bp · circular · Cloning vector pX.");
        c.circular = false;
        c.header.clear();
        assert_eq!(subtitle(&c), "2,800 bp · linear");
    }

    #[test]
    fn a_length_is_grouped_in_thousands() {
        assert_eq!(grouped(800), "800");
        assert_eq!(grouped(6093), "6,093");
        assert_eq!(grouped(1234567), "1,234,567");
    }
}
