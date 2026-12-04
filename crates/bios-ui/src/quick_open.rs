//! ⌘P: go to a plasmid of the project by typing part of its name. Ported from the web's
//! `explorer/FilePalette.tsx` and `explorer/matchTree.ts` (`flattenFiles`, `rankFiles`), with the
//! palette's look from `styles.css` (`.palette-overlay`, `.file-palette`, `.palette-item`).

use std::cmp::Ordering;

use egui::{Align2, CornerRadius, CursorIcon, Key, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::theme;
use crate::{icon, lucide};

/// `MAX_RESULTS`: how many the palette draws.
pub const MAX_RESULTS: usize = 100;

/// One plasmid as the palette lists it: its name and the folder it sits in ("" at the top).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dir: String,
    /// One of a build's orders made it: a child, listed after the rest when the palette asks what
    /// to build into.
    pub from_order: bool,
    /// Not a plasmid but a place in one the project-wide search found (a feature, some bases):
    /// `name` is what was found and `dir` where. Listed after the plasmids, in the search's order.
    pub found: bool,
}

/// `rankFiles`: case-insensitive substring, best first: the exact name, then a name that starts
/// with the query, then one that contains it, then a folder path that does. Ties go by name. An
/// empty query keeps everything in its order.
pub fn rank(entries: &[Entry], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..entries.len()).collect();
    }
    let mut scored: Vec<(usize, i32)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let name = e.name.to_lowercase();
            let path = format!("{}/{}", e.dir, e.name).to_lowercase();
            let score = if name == q {
                100
            } else if name.starts_with(&q) {
                80
            } else if name.contains(&q) {
                60
            } else if path.contains(&q) {
                40
            } else {
                return None;
            };
            Some((i, score))
        })
        .collect();
    scored.sort_by(|(a, sa), (b, sb)| sb.cmp(sa).then_with(|| compare(&entries[*a].name, &entries[*b].name)));
    scored.into_iter().map(|(i, _)| i).collect()
}

/// [`rank`] for what the palette is asking. Asked what to build into or put in, an empty query
/// lists the plasmids a build's orders made after everything else: once a project has run a build
/// they are most of the list, the same few children once per order, and they are seldom what a
/// build opens. A typed query ranks as it always does.
pub fn rank_for(purpose: Purpose, entries: &[Entry], query: &str) -> Vec<usize> {
    if purpose == Purpose::Search {
        // The plasmids whose names match, best first, then what was found inside them, which the
        // search has already matched and ordered.
        let plasmids: Vec<Entry> =
            entries.iter().map(|e| if e.found { Entry { name: String::new(), dir: String::new(), ..e.clone() } } else { e.clone() }).collect();
        let named = rank(&plasmids, query).into_iter().filter(|&i| !entries[i].found);
        let inside = entries.iter().enumerate().filter(|(_, e)| e.found).map(|(i, _)| i);
        return if query.trim().is_empty() { named.collect() } else { named.chain(inside).collect() };
    }
    let ranked = rank(entries, query);
    if purpose == Purpose::Open || !query.trim().is_empty() {
        return ranked;
    }
    let (first, later): (Vec<usize>, Vec<usize>) = ranked.into_iter().partition(|&i| entries.get(i).is_some_and(|e| !e.from_order));
    first.into_iter().chain(later).collect()
}

/// `localeCompare` for names: by letters ignoring case first, then as written.
fn compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// What the palette is being asked for. The list is the same either way — a project's plasmids,
/// ranked by what you type — and what differs is the sentence in the field and what the window
/// does with the one you pick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Purpose {
    /// ⌘P: go to a plasmid, in Edit.
    #[default]
    Open,
    /// Build's New build: the plasmid the build opens.
    BuildFrom,
    /// A build's page: another thing to put into the opening it already has.
    PutIn,
    /// The sidebar's Search: plasmids by name, then features and bases inside them.
    Search,
}

impl Purpose {
    /// What the field says before anything is typed. A palette that asks for something other
    /// than "where do I want to be" has to say so, or it is the same palette doing the wrong job.
    pub fn hint(self) -> &'static str {
        match self {
            Purpose::Open => "Go to plasmid\u{2026}",
            Purpose::BuildFrom => "Build into which plasmid\u{2026}",
            Purpose::PutIn => "Put which plasmid in\u{2026}",
            Purpose::Search => "Search plasmids, features and bases\u{2026}",
        }
    }
}

/// The palette while it is open.
#[derive(Default)]
pub struct QuickOpen {
    pub query: String,
    pub purpose: Purpose,
    active: usize,
    /// The first row in view, and the wheel's travel not yet turned into whole rows.
    first: usize,
    wheel: f32,
    focused: bool,
    /// The query `active` belongs to; a new one starts again at the top.
    ranked_for: Option<String>,
}

/// One row of the list.
const ROW_H: f32 = 33.0;

impl QuickOpen {
    /// A palette asking for something other than somewhere to go.
    pub fn asking(purpose: Purpose) -> QuickOpen {
        QuickOpen { purpose, ..QuickOpen::default() }
    }
}

/// What happened in the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The entry at this index of the list given was chosen.
    Pick(usize),
    Close,
}

impl QuickOpen {
    /// Draws the palette over `area` (the work column) and answers what was done in it.
    pub fn show(&mut self, ui: &mut egui::Ui, area: Rect, entries: &[Entry], project_open: bool) -> Option<Outcome> {
        let ranked: Vec<usize> = rank_for(self.purpose, entries, &self.query).into_iter().take(MAX_RESULTS).collect();
        if self.ranked_for.as_deref() != Some(self.query.as_str()) {
            self.active = 0;
            self.first = 0;
            self.ranked_for = Some(self.query.clone());
        }
        let mut outcome = None;
        egui::Area::new(egui::Id::unique("file-palette")).order(egui::Order::Foreground).fixed_pos(area.min).fade_in(false).show(ui.ctx(), |ui| {
            let dim = ui.interact(area, ui.scope_id().with("palette-overlay"), Sense::click());
            ui.painter().rect_filled(area, 0.0, theme::TOKENS.color.scrim_light);
            let width = if self.purpose == Purpose::Search { 560f32 } else { 460f32 }.min(area.width() * 0.84);
            // Whole rows only: the palette is as tall as the rows it shows, and the rest are
            // scrolled to rather than sliced by its bottom edge.
            let fit = (((area.height() * 0.62 - 48.0 - 12.0) / ROW_H).floor() as usize).max(1);
            let shown = ranked.len().clamp(1, fit);
            let height = 48.0 + 12.0 + shown as f32 * ROW_H;
            let palette = Rect::from_min_size(pos2(area.center().x - width / 2.0, area.top() + area.height() * 0.11), vec2(width, height));
            let inside = ui.interact(palette, ui.scope_id().with("file-palette"), Sense::click());
            if dim.clicked() && !inside.hovered() {
                outcome = Some(Outcome::Close);
            }
            let radius = CornerRadius::same(theme::TOKENS.radius.card as u8);
            ui.painter().add(theme::TOKENS.shadow.palette.as_shape(palette, radius));
            ui.painter().rect_filled(palette, radius, theme::TOKENS.color.float);
            ui.painter().rect_stroke(palette, radius, Stroke::new(1.0, theme::TOKENS.color.hairline), StrokeKind::Inside);
            let field = Rect::from_min_max(pos2(palette.left() + 16.0, palette.top() + 14.0), pos2(palette.right() - 16.0, palette.top() + 34.0));
            let edit = egui::TextEdit::singleline(&mut self.query)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(theme::sans(theme::TOKENS.text.large))
                .text_color(theme::TOKENS.color.ink)
                .hint_text(egui::RichText::new(self.purpose.hint()).color(theme::TOKENS.color.muted))
                .desired_width(field.width());
            let response = ui.put(field, edit);
            if !self.focused {
                response.request_focus();
                self.focused = true;
            }
            let rule = palette.top() + 48.0;
            ui.painter().line_segment([pos2(palette.left(), rule), pos2(palette.right(), rule)], Stroke::new(1.0, theme::TOKENS.color.hairline));
            let (down, up, enter, escape) =
                ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
            if down {
                self.active = (self.active + 1).min(ranked.len().saturating_sub(1));
            }
            if up {
                self.active = self.active.saturating_sub(1);
            }
            if enter && let Some(hit) = ranked.get(self.active) {
                outcome = Some(Outcome::Pick(*hit));
            }
            if escape {
                outcome = Some(Outcome::Close);
            }
            // The wheel moves the list under the palette; the arrows move the highlight, and the
            // list follows it. By the pointer's own position: the palette only paints and so never
            // claims the layer under it.
            if ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| palette.contains(p)) {
                self.wheel += ui.input(|i| i.smooth_scroll_delta.y);
                ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            }
            let last_first = ranked.len().saturating_sub(shown);
            let rows = (self.wheel / ROW_H).trunc();
            if rows != 0.0 {
                self.wheel -= rows * ROW_H;
                self.first = usize::try_from((self.first as i64 - rows as i64).clamp(0, last_first as i64)).unwrap_or(0);
            }
            if down || up {
                self.first = self.first.min(self.active).max((self.active + 1).saturating_sub(shown));
            }
            self.first = self.first.min(last_first);
            let list = Rect::from_min_max(pos2(palette.left() + 6.0, rule + 6.0), pos2(palette.right() - 6.0, palette.bottom() - 6.0));
            let painter = ui.painter().with_clip_rect(list);
            if ranked.is_empty() {
                let said = match (project_open, self.purpose) {
                    (false, _) => "No project open",
                    (true, Purpose::Search) => "Nothing in this project matches that",
                    (true, _) => "No matching plasmids",
                };
                painter.text(
                    pos2(list.left() + 10.0, list.top() + 18.0),
                    Align2::LEFT_CENTER,
                    said,
                    theme::sans(theme::TOKENS.text.body),
                    theme::TOKENS.color.muted,
                );
                return;
            }
            for (row, &i) in ranked.iter().enumerate().skip(self.first).take(shown) {
                let item = Rect::from_min_size(pos2(list.left(), list.top() + (row - self.first) as f32 * ROW_H), vec2(list.width(), ROW_H));
                let response = ui.interact(item.intersect(list), ui.scope_id().with(("palette-item", i)), Sense::click());
                if response.hovered() && ui.input(|inp| inp.pointer.delta() != egui::Vec2::ZERO) {
                    self.active = row;
                }
                if row == self.active {
                    painter.rect_filled(item, CornerRadius::from(theme::TOKENS.radius.pill), theme::TOKENS.color.cell_active);
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let entry = &entries[i];
                let glyph = if entry.found { lucide::SEARCH } else { lucide::FILE_TEXT };
                icon::paint(&painter, pos2(item.left() + 10.0 + 7.5, item.center().y), 15.0, glyph, theme::TOKENS.color.muted);
                let dir_w = if entry.dir.is_empty() {
                    0.0
                } else {
                    let share = if entry.found { 0.55 } else { 0.4 };
                    crate::primitives::text_width(ui, &entry.dir, theme::sans(theme::TOKENS.text.small)).min(item.width() * share)
                };
                let name_room = item.width() - 10.0 - 15.0 - 9.0 - 10.0 - dir_w - if dir_w > 0.0 { 12.0 } else { 0.0 };
                let name = crate::session_nav::clip(ui, &entry.name, &theme::sans(theme::TOKENS.text.body), name_room);
                painter.text(
                    pos2(item.left() + 34.0, item.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    theme::sans(theme::TOKENS.text.body),
                    theme::TOKENS.color.ink,
                );
                if dir_w > 0.0 {
                    // Cut from the front: the folders a long path ends in are the ones that tell
                    // one order's copy of a plasmid from another's.
                    // A found place says what it is first ("CDS in …") and keeps that, then is
                    // cut from the front of its path like a plasmid's, so the plasmid and the bases
                    // that tell two finds apart stay in view.
                    let dir = if entry.found {
                        found_where(ui, &entry.dir, &theme::sans(theme::TOKENS.text.small), dir_w)
                    } else {
                        crate::projects_home::clip_start(ui, &entry.dir, &theme::sans(theme::TOKENS.text.small), dir_w)
                    };
                    painter.text(
                        pos2(item.right() - 10.0, item.center().y),
                        Align2::RIGHT_CENTER,
                        dir,
                        theme::sans(theme::TOKENS.text.small),
                        theme::TOKENS.color.muted,
                    );
                }
                if response.clicked() {
                    outcome = Some(Outcome::Pick(i));
                }
            }
            // A thin thumb says there is more than the palette shows, and where in it you are.
            if ranked.len() > shown {
                let track = Rect::from_min_max(pos2(list.right() - 4.0, list.top() + 2.0), pos2(list.right() - 1.0, list.bottom() - 2.0));
                let thumb_h = (track.height() * shown as f32 / ranked.len() as f32).max(16.0);
                let top = track.top() + (track.height() - thumb_h) * self.first as f32 / last_first.max(1) as f32;
                let thumb = Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), thumb_h));
                painter.rect_filled(thumb, CornerRadius::from(theme::TOKENS.radius.bar), theme::alpha(theme::TOKENS.color.ink, 0.22));
            }
        });
        outcome
    }
}

/// A find's "<kind> in <folder>/<plasmid>, <from>..<to>" fitted into `width`: the kind kept, the
/// rest cut from its front.
fn found_where(ui: &egui::Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    match text.split_once(" in ") {
        Some((kind, place)) if crate::primitives::text_width(ui, text, font.clone()) > width => {
            let head = format!("{kind} in ");
            let room = width - crate::primitives::text_width(ui, &head, font.clone());
            format!("{head}{}", crate::projects_home::clip_start(ui, place, font, room))
        }
        _ => crate::session_nav::clip(ui, text, font, width),
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Purpose, rank, rank_for};

    fn entry(dir: &str, name: &str) -> Entry {
        Entry { name: name.into(), dir: dir.into(), from_order: false, found: false }
    }

    // matchTree.test.ts's quick-open tests, on its sample folder, in its order.
    fn flat() -> Vec<Entry> {
        vec![entry("subfolder", "mini.gb"), entry("", "gfp.fasta"), entry("", "pUC19.gb"), entry("", "pVector_demo.gb")]
    }

    fn names(entries: &[Entry], order: Vec<usize>) -> Vec<String> {
        order.into_iter().map(|i| entries[i].name.clone()).collect()
    }

    #[test]
    fn rank_files_empty_query_returns_everything_a_query_filters_to_name_or_path_matches() {
        let flat = flat();
        assert_eq!(rank(&flat, "").len(), 4);
        assert_eq!(names(&flat, rank(&flat, "gb")), ["mini.gb", "pUC19.gb", "pVector_demo.gb"]);
        assert!(rank(&flat, "zzz").is_empty());
    }

    #[test]
    fn rank_files_name_prefix_outranks_a_substring_and_a_dir_only_match_still_surfaces() {
        let flat = flat();
        assert_eq!(names(&flat, rank(&flat, "p")), ["pUC19.gb", "pVector_demo.gb", "gfp.fasta"]);
        assert_eq!(names(&flat, rank(&flat, "subfolder")), ["mini.gb"]);
    }

    #[test]
    fn the_exact_name_comes_first() {
        let flat = vec![entry("", "pUC19 copy"), entry("", "pUC19")];
        assert_eq!(names(&flat, rank(&flat, "puc19")), ["pUC19", "pUC19 copy"]);
    }

    /// A palette with more plasmids than fit shows whole rows and scrolls: the wheel moves the
    /// list, and the arrows move the highlight with the list following it.
    #[test]
    fn a_long_list_scrolls_whole_rows_under_the_wheel_and_follows_the_arrows() {
        let entries: Vec<Entry> = (0..40).map(|i| entry("", &format!("p{i:02}"))).collect();
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
        let mut palette = super::QuickOpen::asking(Purpose::BuildFrom);
        let mut time = 0.0;
        let mut frame = |palette: &mut super::QuickOpen, events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput { events, screen_rect: Some(screen), time: Some(time), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| {
                let _ = palette.show(ui, screen, &entries, true);
            })
            .drop_without_applying_deltas();
        };
        frame(&mut palette, vec![egui::Event::PointerMoved(egui::pos2(600.0, 400.0))]);
        assert_eq!(palette.first, 0);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -330.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        frame(&mut palette, vec![wheel]);
        for _ in 0..20 {
            frame(&mut palette, Vec::new());
        }
        assert_eq!(palette.first, 10, "ten rows down");
        assert_eq!(palette.active, 0, "the wheel leaves the highlight where it was");
        // The arrow brings the list back to the highlight.
        let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&mut palette, vec![down]);
        assert_eq!((palette.active, palette.first), (1, 1));
    }

    /// Search lists the plasmids whose names match, then what the project-wide search found
    /// inside plasmids, in the search's own order, whether or not its name holds the query.
    #[test]
    fn search_lists_named_plasmids_then_what_was_found_inside_them() {
        let hit = |name: &str, dir: &str| Entry { found: true, ..entry(dir, name) };
        let flat = vec![entry("", "pUC19"), hit("lacZ alpha", "feature in pUC19"), entry("parts", "lac-bits"), hit("pUC19", "these bases")];
        assert_eq!(names(&flat, rank_for(Purpose::Search, &flat, "lac")), ["lac-bits", "lacZ alpha", "pUC19"]);
        assert_eq!(names(&flat, rank_for(Purpose::Search, &flat, "")), ["pUC19", "lac-bits"], "nothing typed, nothing found");
    }

    /// Asked what to build into, the project's own plasmids come before the children every order
    /// made, which once a build has run are most of the list and seldom what a build opens. A
    /// typed query, and the palette that only goes somewhere, rank as they always did.
    #[test]
    fn asked_what_to_build_into_the_children_of_orders_come_last() {
        let child = |order: &str, name: &str| Entry { from_order: true, ..entry(&format!("Build/orders/{order}/plasmids"), name) };
        let flat = vec![child("1 Dec order 1", "V2"), child("1 Dec order 2", "V2"), entry("", "pdf1058"), entry("parents", "V2 parent")];
        assert_eq!(names(&flat, rank_for(Purpose::BuildFrom, &flat, "")), ["pdf1058", "V2 parent", "V2", "V2"]);
        assert_eq!(names(&flat, rank_for(Purpose::PutIn, &flat, "")), ["pdf1058", "V2 parent", "V2", "V2"]);
        assert_eq!(rank_for(Purpose::Open, &flat, ""), rank(&flat, ""));
        assert_eq!(rank_for(Purpose::BuildFrom, &flat, "v2"), rank(&flat, "v2"));
    }
}
