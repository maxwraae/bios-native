//! The projects page: one list, Pinned then All, each project a row with the ring of the plasmid
//! opened in it last, its name, how many plasmids it holds and where its folder is, and when it
//! last changed. A black "New project" pill and a round "•••" (Open folder…, the sort) stand at
//! the top right. Rows are dragged to pin a project or to put the list in an order of one's own;
//! a row's own "⋯" holds Open, Pin, Rename, Remove from list and Move to Trash.
//!
//! A project is a folder anywhere on the computer, so the page lists the folders opened lately (as
//! a code editor's start page does), not everything on a server. The page has no sidebar; the band
//! at its foot is left to the dock and the island.

use bios_layout::projects::{self, Band, Filter};
use egui::{Align2, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2};

use crate::rail_menu::{self, Item, Menu};
use crate::ring::Ring;
use crate::theme::{self, Weight};
use crate::{icon, lucide, page, primitives};

/// One project, as its row shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// What a pin or the order remembers it by: the folder's path.
    pub id: String,
    pub name: String,
    /// The grey line under the name: "6 plasmids · Documents".
    pub meta: String,
    /// When anything in it last changed: "today", "Dec 6".
    pub when: String,
    /// The ring of the plasmid opened in it last, or its first; `None` for a project with nothing
    /// in it yet, which shows a plain ring.
    pub ring: Option<Ring>,
}

/// What the page shows.
pub struct Model<'a> {
    /// Every project, in the order the page keeps: by hand once arranged, else the latest first.
    pub cards: &'a [Card],
    /// Pinned project ids, in the order they are drawn.
    pub pinned: &'a [String],
    /// The order was made by hand, so the sort offers the way back.
    pub arranged: bool,
    pub filter: Filter,
}

/// What was asked for on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Open(String),
    Rename {
        id: String,
        name: String,
    },
    /// The row asked first, in place: this is the person's yes to moving the folder to the Trash.
    Delete(String),
    /// Take it off the list; the folder stays where it is.
    Remove(String),
    /// The pinned ids, in their new order.
    Pins(Vec<String>),
    /// Every project id, in the order arranged by hand.
    Order(Vec<String>),
    /// "Sort by recent": forget the order made by hand.
    SortByRecent,
    /// The New project pill: ask where to make it and what to call it.
    NewProject,
    /// "Open folder…" in the "•••".
    OpenFolder,
    /// The empty page's box, pressed rather than dropped onto.
    PickFiles,
}

/// What a row's menu or the page's "•••" picked.
#[derive(Clone, Debug, PartialEq)]
enum Picked {
    Open(String),
    Pin(String),
    Unpin(String),
    Rename(String),
    Remove(String),
    Trash(String),
    OpenFolder,
    SortByRecent,
}

/// A press on a row that may become a drag, and the drag once it has.
struct Drag {
    id: String,
    from: Pos2,
    /// The two bands as the drag has rearranged them, once it is a drag.
    live: Option<(Vec<String>, Vec<String>)>,
}

/// The page's own state: the search, a row being renamed or asked about, a menu.
#[derive(Default)]
pub struct ProjectsHome {
    /// What the projects are filtered by (the island searches every project).
    pub query: String,
    renaming: Option<(String, String, bool)>,
    confirming: Option<String>,
    drag: Option<Drag>,
    menu: Option<Menu<Picked>>,
    /// The "•••" is the menu that is open.
    more_open: bool,
    /// Where each row was drawn last frame, for the drag to land on.
    drawn: Vec<(Band, String, Rect)>,
    bands: Vec<(Band, Rect)>,
}

fn r(v: f32) -> CornerRadius {
    CornerRadius::same(v.round().clamp(0.0, 255.0) as u8)
}

/// `.oge-project-card-yes` / `-no`: a small answer in a row.
fn answer(ui: &mut egui::Ui, rect: Rect, text: &str, danger: bool) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("row-answer", text)), Sense::click());
    let (fill, ink) = if danger {
        (theme::TOKENS.color.danger_bg, theme::TOKENS.color.danger_text)
    } else if response.hovered() {
        (theme::TOKENS.color.row_active, theme::TOKENS.color.ink)
    } else {
        (theme::TOKENS.color.soft, theme::TOKENS.color.ink)
    };
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(rect, r(theme::TOKENS.radius.pill), fill);
    if danger {
        ui.painter().rect_stroke(rect, r(theme::TOKENS.radius.pill), Stroke::new(1.0, theme::TOKENS.color.danger_border), StrokeKind::Inside);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::sans_weight(theme::TOKENS.text.body, Weight::Book), ink);
    response.clicked()
}

/// A single-line field with no frame of its own. `Some(true)` when Enter or a click away
/// commits it, `Some(false)` on Escape.
fn field(ui: &mut egui::Ui, rect: Rect, text: &mut String, focused: &mut bool, font: egui::FontId) -> Option<bool> {
    let edit = egui::TextEdit::singleline(text)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(font)
        .text_color(theme::TOKENS.color.ink)
        .desired_width(rect.width());
    let response = ui.put(rect, edit);
    if !*focused {
        response.request_focus();
        *focused = true;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) && (response.has_focus() || response.lost_focus()) {
        return Some(false);
    }
    response.lost_focus().then_some(true)
}

/// A row's menu, from its "⋯" or a right click.
fn row_menu(card: &Card, pinned: bool) -> Vec<Vec<Item<Picked>>> {
    let id = || card.id.clone();
    let pin = if pinned { Item::new("Unpin", Picked::Unpin(id())) } else { Item::new("Pin", Picked::Pin(id())) };
    vec![
        vec![Item::new("Open", Picked::Open(id())), pin],
        vec![Item::new("Rename\u{2026}", Picked::Rename(id())), Item::new("Remove from list", Picked::Remove(id()))],
        vec![Item::new("Move to Trash\u{2026}", Picked::Trash(id())).danger()],
    ]
}

/// `text` cut to `width` from the front, so the end of a path (the folder it is in) stays.
pub(crate) fn clip_start(ui: &egui::Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    if primitives::text_width(ui, text, font.clone()) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate = format!("…{}", chars.get(chars.len() - mid..).unwrap_or_default().iter().collect::<String>());
        if primitives::text_width(ui, &candidate, font.clone()) <= width { lo = mid } else { hi = mid - 1 }
    }
    format!("…{}", chars.get(chars.len() - lo..).unwrap_or_default().iter().collect::<String>())
}

impl ProjectsHome {
    /// Draws the page in `rect` and gives back what was asked for.
    pub fn show(&mut self, ui: &mut egui::Ui, rect: Rect, model: &Model<'_>) -> Vec<Chosen> {
        let mut out = Vec::new();
        let p = theme::TOKENS.page;
        let space = theme::TOKENS.space;
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, theme::TOKENS.color.cell);

        // The top right: the black pill, and the round "•••" beside it.
        let more = Rect::from_min_size(pos2(rect.right() - space.lg - p.pill_h, rect.top() + space.lg), vec2(p.pill_h, p.pill_h));
        let new_w = page::pill_width(ui, "New project", true);
        let new = Rect::from_min_size(pos2(more.left() - space.lg - new_w, more.top()), vec2(new_w, p.pill_h));
        if page::black_pill(ui, new, "New project", Some(lucide::PLUS), true).clicked() {
            out.push(Chosen::NewProject);
        }
        if page::round_more(ui, more, "More", self.more_open && self.menu.is_some()).clicked() {
            let sort = if model.arranged {
                Item::new("Sort by recent", Picked::SortByRecent)
            } else {
                Item::disabled("Sort by recent", "The list is in the order the projects were opened")
            };
            self.menu = Some(Menu::new(
                pos2(more.right() - 220.0, more.bottom() + space.sm),
                vec![vec![Item::new("Open folder\u{2026}", Picked::OpenFolder)], vec![sort]],
            ));
            self.more_open = true;
        }

        // What the filter and the search let through, in the two bands.
        let q = self.query.trim().to_lowercase();
        let matches =
            |card: &Card| (q.is_empty() || card.name.to_lowercase().contains(&q)) && projects::matches_filter(&card.id, model.filter, model.pinned);
        let by_id = |id: &str| model.cards.iter().find(|c| c.id == id);
        let rest_pinned: Vec<String> = model.pinned.iter().filter(|id| by_id(id).is_some_and(matches)).cloned().collect();
        let rest_recent: Vec<String> = model.cards.iter().filter(|c| !model.pinned.contains(&c.id) && matches(c)).map(|c| c.id.clone()).collect();
        let shown = rest_pinned.len() + rest_recent.len();
        let can_drag = q.is_empty() && model.filter == Filter::All && shown > 0;
        let dragging = self.drag.as_ref().and_then(|d| d.live.as_ref().map(|_| d.id.clone()));
        let (pinned_rows, recent_rows) = match self.drag.as_ref().and_then(|d| d.live.clone()) {
            Some(live) => live,
            None => (rest_pinned.clone(), rest_recent.clone()),
        };

        // The list's column, centred, its words inset by a row's padding from the rows' edges.
        let width = p.column.min(rect.width() - 2.0 * space.xl).max(1.0);
        let column = rect.center().x - width / 2.0;
        let words = column + space.lg;
        // The scrolled list stops short of the foot, where the dock and the island stand.
        let body = Rect::from_min_max(pos2(rect.left(), more.bottom() + space.lg), pos2(rect.right(), rect.bottom()));
        let mut drawn = Vec::new();
        let mut bands = Vec::new();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("projects-home").show(ui, |ui| {
                let top = ui.min_rect().top();
                let mut y = top + space.lg;
                let title = page::title(ui.painter(), pos2(words, y), "Projects");
                y = title.bottom() + space.xxl + space.md;
                if model.cards.is_empty() && model.filter == Filter::All {
                    y = self.empty(ui, Rect::from_min_size(pos2(column, y), vec2(width, 0.0)), &mut out);
                }
                let section = |ui: &egui::Ui, y: f32, text: &str| {
                    ui.painter().text(
                        pos2(words, y),
                        Align2::LEFT_TOP,
                        text,
                        theme::sans_weight(p.section, Weight::Medium),
                        theme::TOKENS.color.muted,
                    );
                    y + p.section + space.lg + space.xxs
                };
                let two_bands = !pinned_rows.is_empty() || dragging.is_some();
                if two_bands {
                    y = section(ui, y, "Pinned");
                    let count = pinned_rows.len();
                    let height = if count == 0 { p.row_slot } else { count as f32 * p.row_slot };
                    let zone = Rect::from_min_size(pos2(column, y), vec2(width, height));
                    bands.push((Band::Pinned, zone));
                    if count == 0 {
                        // A soft place to drop a row on, where the pins will go.
                        let spot = Rect::from_min_size(zone.min, vec2(width, p.row_h));
                        ui.painter().rect_filled(spot, r(theme::TOKENS.radius.card), theme::TOKENS.color.soft);
                        ui.painter().text(
                            pos2(words, spot.center().y),
                            Align2::LEFT_CENTER,
                            "Drop a project here to keep it at the top",
                            theme::sans(p.row_meta),
                            theme::TOKENS.color.muted,
                        );
                    }
                    for (i, id) in pinned_rows.iter().enumerate() {
                        let at = Rect::from_min_size(pos2(column, y + i as f32 * p.row_slot), vec2(width, p.row_h));
                        if let Some(card) = by_id(id) {
                            self.row(ui, at, card, true, dragging.as_deref() == Some(id.as_str()), &mut out);
                            drawn.push((Band::Pinned, id.clone(), at));
                        }
                    }
                    y += height + space.xxl - (p.row_slot - p.row_h);
                    y = section(ui, y, "All");
                }
                let zone_h = (recent_rows.len().max(1) as f32 * p.row_slot).max(p.row_slot);
                bands.push((Band::Recent, Rect::from_min_size(pos2(column, y), vec2(width, zone_h))));
                for (i, id) in recent_rows.iter().enumerate() {
                    let at = Rect::from_min_size(pos2(column, y + i as f32 * p.row_slot), vec2(width, p.row_h));
                    if let Some(card) = by_id(id) {
                        self.row(ui, at, card, false, dragging.as_deref() == Some(id.as_str()), &mut out);
                        drawn.push((Band::Recent, id.clone(), at));
                    }
                }
                y += zone_h;
                if (!model.cards.is_empty() || model.filter != Filter::All) && shown == 0 {
                    let said = if q.is_empty() {
                        "Nothing pinned yet. Pin a project from its \u{22ef} menu, or drag it to the top.".to_string()
                    } else {
                        format!("No project matches \u{201c}{}\u{201d}.", self.query.trim())
                    };
                    ui.painter().text(pos2(words, y), Align2::LEFT_TOP, said, theme::sans(p.row_meta), theme::TOKENS.color.muted);
                    y += p.row_slot;
                }
                // Room at the foot to scroll the last row clear of the dock and the island.
                ui.allocate_rect(Rect::from_min_max(pos2(body.left(), top), pos2(body.right(), y + p.foot)), Sense::hover());
            });
        });
        self.drawn = drawn;
        self.bands = bands;
        if let Some(menu) = self.menu.as_mut() {
            match menu.show(ui) {
                rail_menu::Shown::StillOpen => {}
                rail_menu::Shown::Closed => self.menu = None,
                rail_menu::Shown::Picked(picked) => {
                    self.menu = None;
                    self.picked(picked, model, &mut out);
                }
            }
        }
        if self.menu.is_none() {
            self.more_open = false;
        }
        self.track_drag(ui, can_drag, &rest_pinned, &rest_recent, model, &mut out);
        out
    }

    /// The empty page: a soft box saying what the page is for, with the black pill to start. Files
    /// dropped on it start a project from them. Gives where the list goes on from.
    fn empty(&mut self, ui: &mut egui::Ui, at: Rect, out: &mut Vec<Chosen>) -> f32 {
        let p = theme::TOKENS.page;
        let space = theme::TOKENS.space;
        let line = "No projects yet. A project is any folder of sequence files: make a new one, open a folder you have, or drop plasmid files here to start from them.";
        let galley = page::wrapped(ui, line, theme::sans(p.row_meta + 1.0), at.width() - 2.0 * space.xxl - space.xxl, true);
        let h = space.xxl + space.md + galley.size().y + space.xl + p.pill_h + space.xxl + space.md;
        let rect = Rect::from_min_size(at.min, vec2(at.width(), h));
        let response = ui.interact(rect, ui.scope_id().with("projects-empty"), Sense::click());
        let lit = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        page::soft_box(ui.painter(), rect, lit);
        let text_h = galley.size().y;
        ui.painter().galley(pos2(rect.center().x, rect.top() + space.xxl + space.md), galley, theme::TOKENS.color.muted);
        let w = page::pill_width(ui, "New project", true);
        let pill = Rect::from_min_size(pos2(rect.center().x - w / 2.0, rect.top() + space.xxl + space.md + text_h + space.xl), vec2(w, p.pill_h));
        let pressed = page::black_pill(ui, pill, "New project", Some(lucide::PLUS), true).clicked();
        if pressed {
            out.push(Chosen::NewProject);
        } else if response.clicked() {
            out.push(Chosen::PickFiles);
        }
        rect.bottom() + space.xxl
    }

    fn picked(&mut self, picked: Picked, model: &Model<'_>, out: &mut Vec<Chosen>) {
        match picked {
            Picked::Open(id) => out.push(Chosen::Open(id)),
            Picked::Pin(id) => out.push(Chosen::Pins(model.pinned.iter().cloned().chain(std::iter::once(id)).collect())),
            Picked::Unpin(id) => out.push(Chosen::Pins(model.pinned.iter().filter(|p| **p != id).cloned().collect())),
            Picked::Rename(id) => {
                let name = model.cards.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default();
                self.renaming = Some((id, name, false));
            }
            Picked::Remove(id) => out.push(Chosen::Remove(id)),
            Picked::Trash(id) => self.confirming = Some(id),
            Picked::OpenFolder => out.push(Chosen::OpenFolder),
            Picked::SortByRecent => out.push(Chosen::SortByRecent),
        }
    }

    /// The drag: a press on a row that moves 6px becomes one; the bands rearrange live under it,
    /// and letting go keeps the new pins, or else the new order.
    fn track_drag(
        &mut self,
        ui: &egui::Ui,
        can_drag: bool,
        rest_pinned: &[String],
        rest_recent: &[String],
        model: &Model<'_>,
        out: &mut Vec<Chosen>,
    ) {
        let (pos, pressed, down, released) =
            ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released()));
        if pressed && can_drag && self.renaming.is_none() && self.confirming.is_none() && self.menu.is_none() {
            // A press on a row's "⋯" is aimed at it, not at the row.
            let room = theme::TOKENS.page.pill_h;
            let on_row = pos.and_then(|p| self.drawn.iter().find(|(_, _, rect)| rect.contains(p) && p.x < rect.right() - room));
            self.drag = on_row.zip(pos).map(|((_, id, _), from)| Drag { id: id.clone(), from, live: None });
        }
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if down && let Some(p) = pos {
            if drag.live.is_none() && p.distance(drag.from) >= 6.0 {
                drag.live = Some((rest_pinned.to_vec(), rest_recent.to_vec()));
            }
            if let Some((pinned, recent)) = drag.live.as_mut() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if let Some((zone, _)) = self.bands.iter().find(|(_, rect)| rect.contains(p)) {
                    let over = self.drawn.iter().find(|(band, _, rect)| band == zone && rect.contains(p)).map(|(_, id, _)| id.as_str());
                    projects::drag_to(pinned, recent, &drag.id, *zone, over);
                }
                ui.ctx().request_repaint();
            }
            return;
        }
        if released || !down {
            let finished = self.drag.take();
            if let Some((pinned, recent)) = finished.and_then(|d| d.live) {
                if pinned != rest_pinned {
                    // Pins not shown under a search stay pinned, after the ones arranged here.
                    let hidden = model.pinned.iter().filter(|id| !rest_pinned.contains(id) && !pinned.contains(id) && !recent.contains(id)).cloned();
                    out.push(Chosen::Pins(pinned.iter().cloned().chain(hidden).collect()));
                } else {
                    out.push(Chosen::Order(pinned.into_iter().chain(recent).collect()));
                }
            }
        }
    }

    /// One project's row: its ring, its name over the grey line, when it changed at the right, and
    /// on hover the "⋯" that opens its menu. A click opens the project.
    fn row(&mut self, ui: &mut egui::Ui, at: Rect, card: &Card, pinned: bool, lifted: bool, out: &mut Vec<Chosen>) {
        let p = theme::TOKENS.page;
        let space = theme::TOKENS.space;
        let response = ui.interact(at, ui.scope_id().with(("project-row", &card.id)), Sense::click());
        let quiet = self.drag.as_ref().is_none_or(|d| d.live.is_none()) && self.menu.is_none();
        let hovered = ui.rect_contains_pointer(at) && quiet;
        let painter = ui.painter().clone();
        if lifted {
            primitives::shadow(&painter, at, theme::TOKENS.radius.card, theme::TOKENS.shadow.two);
            painter.rect_filled(at, r(theme::TOKENS.radius.card), theme::TOKENS.color.float);
        } else if hovered {
            painter.rect_filled(at, r(theme::TOKENS.radius.card), theme::TOKENS.color.row_hover);
        }
        let size = theme::TOKENS.ring.project;
        let ring_at = pos2(at.left() + space.lg + size / 2.0, at.center().y);
        crate::ring::paint(&painter, ring_at, size, card.ring.as_ref());
        let text_x = ring_at.x + size / 2.0 + space.xl;

        if self.confirming.as_deref() == Some(card.id.as_str()) {
            let name_font = theme::sans_weight(p.row_name, Weight::Book);
            painter.text(
                pos2(text_x, at.center().y),
                Align2::LEFT_CENTER,
                format!("Move {} to the Trash?", card.name),
                name_font,
                theme::TOKENS.color.ink,
            );
            let h = p.pill_h - space.md;
            let keep_w = primitives::text_width(ui, "Keep", theme::sans(theme::TOKENS.text.body)) + 2.0 * space.xl;
            let yes_w = primitives::text_width(ui, "Move to Trash", theme::sans(theme::TOKENS.text.body)) + 2.0 * space.xl;
            let keep = Rect::from_min_size(pos2(at.right() - space.lg - keep_w, at.center().y - h / 2.0), vec2(keep_w, h));
            let yes = Rect::from_min_size(pos2(keep.left() - space.sm - yes_w, keep.top()), vec2(yes_w, h));
            if answer(ui, yes, "Move to Trash", true) {
                self.confirming = None;
                out.push(Chosen::Delete(card.id.clone()));
            }
            if answer(ui, keep, "Keep", false) {
                self.confirming = None;
            }
            return;
        }

        let when_font = theme::sans(p.row_when);
        let more = Rect::from_center_size(pos2(at.right() - space.lg - space.lg, at.center().y), vec2(p.pill_h - space.sm, p.pill_h - space.sm));
        let when_w = primitives::text_width(ui, &card.when, when_font.clone());
        let tail = if hovered { more.left() - space.md } else { at.right() - space.lg - space.xs };
        let text_w = (tail - when_w - space.xl - text_x).max(0.0);
        let name_font = theme::sans_weight(p.row_name, Weight::Book);
        let meta_font = theme::sans(p.row_meta);
        let block = p.row_name + space.xxs + p.row_meta;
        let name_y = at.center().y - block / 2.0;
        let renaming = self.renaming.as_ref().is_some_and(|(id, _, _)| *id == card.id);
        if renaming {
            if let Some((id, draft, focused)) = self.renaming.as_mut() {
                let line = Rect::from_min_size(pos2(text_x, name_y), vec2(text_w, p.row_name + space.xxs));
                match field(ui, line, draft, focused, name_font.clone()) {
                    Some(true) => {
                        let next = draft.trim().to_string();
                        if !next.is_empty() && next != card.name {
                            out.push(Chosen::Rename { id: id.clone(), name: next });
                        }
                        self.renaming = None;
                    }
                    Some(false) => self.renaming = None,
                    None => {}
                }
            }
        } else {
            let name = crate::session_nav::clip(ui, &card.name, &name_font, text_w);
            painter.text(pos2(text_x, name_y), Align2::LEFT_TOP, name, name_font, theme::TOKENS.color.ink);
        }
        let meta = crate::session_nav::clip(ui, &card.meta, &meta_font, text_w);
        painter.text(pos2(text_x, name_y + p.row_name + space.xxs), Align2::LEFT_TOP, meta, meta_font, theme::TOKENS.color.muted);
        painter.text(pos2(tail, at.center().y), Align2::RIGHT_CENTER, &card.when, when_font, theme::TOKENS.color.muted);

        let mut acted = false;
        if hovered && !renaming {
            let button = ui.interact(more, ui.scope_id().with(("project-more", &card.id)), Sense::click());
            if button.hovered() {
                painter.rect_filled(more, r(theme::TOKENS.radius.sm), theme::TOKENS.color.row_active);
            }
            icon::paint(&painter, more.center(), theme::TOKENS.sidebar.icon, lucide::MORE_HORIZONTAL, theme::TOKENS.color.glyph);
            if button.on_hover_text("More").clicked() {
                acted = true;
                self.menu = Some(Menu::new(pos2(more.left(), more.bottom() + space.xs), row_menu(card, pinned)));
                self.more_open = false;
            }
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let was_drag = self.drag.as_ref().is_some_and(|d| d.live.is_some());
        if hovered && !acted {
            response.clone().on_hover_text(&card.id);
        }
        if response.secondary_clicked()
            && quiet
            && let Some(at) = ui.ctx().pointer_interact_pos()
        {
            self.menu = Some(Menu::new(at, row_menu(card, pinned)));
        }
        if response.clicked() && !acted && !renaming && !was_drag {
            out.push(Chosen::Open(card.id.clone()));
        }
    }
}
