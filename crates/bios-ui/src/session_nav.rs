//! The sidebar's list in Edit and Build: a search once the list outgrows the eye, and the
//! project's folders as collapsible sections with their plasmids under them. The head above it
//! (the project's name, its quick actions, the places) is `sidebar`.
//!
//! A deliberate departure from the web (Max, 2026-11-22), modelled on the Claude desktop app's
//! grouped list: the web's explorer of folder rows with a chevron, a folder icon and a rule down
//! their contents became sections, a small muted header with the chevron on its right and the
//! plasmids listed under it, nested folders as sub-sections and plasmids in no folder under
//! "No folder" at the end. Sections are open until shut, and the shut ones are remembered.
//!
//! Ported from the web's `layout/SessionNav.tsx` 100-440 (`ConstructSearch`, `AddConstructs`,
//! `RailHead`, `RailTrail`, `NewFolderInput`) and 949-1624 (the menus, `renderFolder`,
//! `renderConstruct`, `ProjectConstructs`' body), `layout/RailMenu.tsx`, `layout/RailResizer.tsx`,
//! `layout/railWidth.ts`, `components/ConstructName.tsx` with `workspace/constructName.ts`
//! (`splitConstructName`), `layout/sessionConstructs.ts` 255-300 and 670-700 (the tree's order),
//! and the styles in `layout/explorer.css` and `styles.css` 1035-2085 and 10200-10265.
//!
//! Left out, because Bios on your own machine has no counterpart: the assistant's focus button on
//! a row, the share button in the head, and Build's and Verify's typed folders. The native
//! "Recently deleted" section, which the web has not got, closes the list, drawn as a folder row.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bios_project::{ConstructId, Deleted, Listed};
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::primitives::text_width;
use crate::theme::{self, Weight};
use crate::{icon, lucide, rail_menu};

/// Below this many plasmids a project is short enough to read, so there is no search field
/// (`SEARCH_AT`).
pub const SEARCH_AT: usize = 8;
/// A row's slot: 30 for `.rail-file`, and its 1px margin above and below.
const ROW: f32 = theme::TOKENS.sidebar.row;
/// `.rail-file-row`'s indent per level (`--depth * 13px`).
const INDENT: f32 = theme::TOKENS.space.tree_indent;
/// A section header's slot.
const HEADER: f32 = 28.0;
/// The space above every section but the first.
const SECTION_GAP: f32 = theme::TOKENS.space.sm;
/// The key "No folder" is remembered under; no folder can have an empty path.
const LOOSE: &str = "";
/// The key of the Recently deleted section, which is no folder and takes no drop.
const DELETED: &str = "\u{0}deleted";

/// One thing a search of the project's features and bases found (the native search, kept behind
/// the web's name filter).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: ConstructId,
    /// The bases the hit is on, first and last, 0-based; `None` for a hit on the plasmid itself.
    pub span: Option<(usize, usize)>,
    /// The construct's path, or the feature's name.
    pub title: String,
    /// What kind of hit it is and where: `feature in backbones/pUC19, 866..1454`.
    pub detail: String,
}

/// What the panel shows.
pub struct Model<'a> {
    pub folders: &'a [PathBuf],
    pub listing: &'a [Listed],
    pub open: Option<&'a ConstructId>,
    /// What the project-wide search found for the query, beyond names.
    pub found: Option<&'a [Found]>,
    /// Put the keyboard in the search box this frame (Edit > Find in Project).
    pub focus_search: bool,
    /// Plasmids that were deleted and can be brought back, most recent last.
    pub deleted: &'a [Deleted],
    /// Folders a feature made and what kind each is (`build`, `verification`), by path.
    ///
    /// A typed folder is not organisation: it was filled by one feature and its contents are only
    /// comparable to each other, so the rail says so at a glance — the feature's own icon in the
    /// feature's own colour. A kind this version does not know draws as an ordinary folder, which
    /// matters: a project opened in an older Bios must show a folder it does not understand as a
    /// folder holding real plasmids, rather than as a gap.
    pub folder_kinds: &'a [(String, String)],
    /// What "put this into the plasmid I am looking at" would do, spelled out: "Put into pUC19
    /// at 396..447". `None` when nothing is open, or the row IS what is open. The window works
    /// it out because it knows where the caret is; the column only has to offer it.
    pub build_into: Option<&'a str>,
    /// The window is in the Build place, which is what this column shows (Max, 2026-11-28:
    /// "we start edit so i make stuff … then i click build then it transforms and on the left i
    /// now see the thing i am building"). Edit lists the project and no build's folders; Build
    /// lists the builds and nothing else, and what a build makes — its order's plasmids — stays
    /// in Build, where it was made.
    pub building: bool,
    /// Each plasmid's ring of features, drawn before its name; `None` draws plain rings.
    pub rings: Option<&'a crate::ring::Rings>,
}

impl Model<'_> {
    /// A folder a build owns: a build or a job folder, or anything inside one — its parents, its
    /// inserts, an order it was frozen into and the plasmids that order made.
    fn of_a_build(&self, dir: &str) -> bool {
        self.folder_kinds
            .iter()
            .filter(|(_, kind)| kind == "build" || kind == "job")
            .any(|(folder, _)| dir == folder || dir.strip_prefix(folder.as_str()).is_some_and(|rest| rest.starts_with('/')))
    }

    /// Whether this folder belongs in the place being shown. The project's own top (`""`) is
    /// Edit's, so a build's column holds builds alone.
    fn shows(&self, dir: &str) -> bool {
        self.of_a_build(dir) == self.building
    }
}

/// What the person asked for in the panel. Each is one engine command, or a window action.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// Open a plasmid, at the bases a search hit named.
    Open {
        id: ConstructId,
        span: Option<(usize, usize)>,
    },
    /// Bring a deleted plasmid back.
    Restore(ConstructId),
    Import,
    NewPlasmid,
    /// A new plasmid in this folder (a section header's +).
    NewPlasmidIn(String),
    /// Make this folder (a path inside the project).
    NewFolder(String),
    RenameFolder {
        from: String,
        to: String,
    },
    Rename {
        id: ConstructId,
        name: String,
    },
    Duplicate(ConstructId),
    Download(ConstructId),
    /// Move a plasmid to a folder; `""` is the top of the project.
    MoveTo {
        id: ConstructId,
        folder: String,
    },
    Delete(ConstructId),
    /// The sidebar was dragged to this width (`sidebar::edge`); `done` once the drag ends and it is
    /// worth remembering.
    Width {
        width: f32,
        done: bool,
    },
    /// The sections the person has shut, to remember for this project.
    ShutFolders(Vec<String>),
    /// Build: leave whatever folder's page is open and start a build from the plasmid in front.
    NewBuild,
    /// Build: show this build folder's page. A typed folder is a thing with a page, not only a
    /// drawer, so pressing it opens the page as well as the rows under it.
    ShowFolder(String),
    /// Start a build that puts this plasmid into the one in front, where the caret or the
    /// selection says, and go and stand in front of it.
    BuildInto(ConstructId),
}

/// What is being renamed in place.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Plasmid(ConstructId),
    Folder(String),
}

/// A name being typed into a row.
struct Typing {
    text: String,
    focused: bool,
}

/// One entry of a row's right-click menu.
type Item = rail_menu::Item<Does>;

/// What a menu entry does.
#[derive(Clone, Debug)]
enum Does {
    Choose(Chosen),
    Rename(Target),
    ConfirmDelete(ConstructId),
    NewFolderIn(String),
    OpenFolder(String),
}

/// The panel's own state between frames: what is open, being named or being asked about.
#[derive(Default)]
pub struct Nav {
    /// The listing in name order, with what it was sorted from (see `by_name`).
    by_name: (u64, Vec<usize>),
    /// Sections shut on purpose, by folder path (`LOOSE` for "No folder"). Remembered per project.
    shut: BTreeSet<String>,
    renaming: Option<(Target, Typing)>,
    confirming: Option<ConstructId>,
    /// A new folder being named, under this parent (`""` at the top).
    naming: Option<(String, Typing)>,
    menu: Option<rail_menu::Menu<Does>>,
    /// Find in Project asked for the field while the list is short.
    search_open: bool,
    deleted_open: bool,
    last_open: Option<ConstructId>,
    dragging: Option<ConstructId>,
    /// Where the plasmid being dragged would land: a folder, or `""` for the top.
    drop_on: Option<String>,
}

/// A row of the tree.
enum Node<'a> {
    Folder { path: String, name: String, children: Vec<Node<'a>> },
    Plasmid(&'a Listed),
}

fn slash(path: &Path) -> String {
    path.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn parent_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

fn base_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |i| &path[i + 1..])
}

fn folder_of(listed: &Listed) -> String {
    listed.path.parent().map(slash).unwrap_or_default()
}

/// `localeCompare(…, { numeric: true })`: letters without regard to case, runs of digits by value.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (x, y) = (run(&mut a), run(&mut b));
                let (tx, ty) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let order = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The rows as a tree: folders first and by name, then the plasmids by name, numbers in order
/// (`railTree`, then `explorerTree`). A folder only a plasmid's path names is drawn anyway.
fn tree<'a>(model: &Model<'_>, listing: &'a [Listed], folders: &[PathBuf], by_name: &[usize]) -> Vec<Node<'a>> {
    let mut dirs: BTreeSet<String> = folders.iter().map(|f| slash(f)).filter(|f| !f.is_empty() && model.shows(f)).collect();
    for listed in listing {
        let mut dir = folder_of(listed);
        if !model.shows(&dir) {
            continue;
        }
        while !dir.is_empty() {
            let up = parent_of(&dir).to_string();
            dirs.insert(dir);
            dir = up;
        }
    }
    fn build<'a>(
        dir: &str,
        dirs: &BTreeSet<String>,
        listing: &'a [Listed],
        by_name: &[usize],
        depth: usize,
        keep: &dyn Fn(&str) -> bool,
    ) -> Vec<Node<'a>> {
        let mut sub: Vec<&String> = dirs.iter().filter(|d| parent_of(d) == dir).collect();
        sub.sort_by(|a, b| natural(base_of(a), base_of(b)));
        let mut out: Vec<Node<'a>> = Vec::new();
        for d in sub {
            // Folders inside folders are bounded by the project's own depth; this guards the walk.
            let children = if depth < 64 { build(d, dirs, listing, by_name, depth + 1, keep) } else { Vec::new() };
            out.push(Node::Folder { path: d.clone(), name: base_of(d).to_string(), children });
        }
        // Already in name order: `by_name` is the listing sorted once, not on every frame.
        out.extend(by_name.iter().filter_map(|&i| listing.get(i)).filter(|l| folder_of(l) == dir && keep(dir)).map(Node::Plasmid));
        out
    }
    build("", &dirs, listing, by_name, 0, &|dir: &str| model.shows(dir))
}

/// The listing's places in name order, numbers in order: what each folder's plasmids are drawn
/// in. Kept until a name changes, since sorting hundreds of names by hand-made order every frame
/// was a good part of what a frame cost.
fn by_name(kept: &mut (u64, Vec<usize>), listing: &[Listed]) -> Vec<usize> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for l in listing {
        l.name.hash(&mut hasher);
    }
    let key = hasher.finish();
    if kept.0 != key || kept.1.len() != listing.len() {
        let mut order: Vec<usize> = (0..listing.len()).collect();
        order.sort_by(|&a, &b| natural(&listing[a].name, &listing[b].name));
        *kept = (key, order);
    }
    kept.1.clone()
}

/// How many plasmids a folder holds, in it and in the folders inside it.
fn plasmids_in(children: &[Node<'_>]) -> usize {
    children
        .iter()
        .map(|node| match node {
            Node::Plasmid(_) => 1,
            Node::Folder { children, .. } => plasmids_in(children),
        })
        .sum()
}

/// Every folder in the tree, for Move to.
fn folders_in(nodes: &[Node<'_>], out: &mut Vec<String>) {
    for node in nodes {
        if let Node::Folder { path, children, .. } = node {
            out.push(path.clone());
            folders_in(children, out);
        }
    }
}

/// `splitConstructName`: the part of a name that may be clipped, and the end that must survive.
pub fn split_name(name: &str) -> (&str, &str) {
    const SHORT_ENOUGH: usize = 18;
    const MAX_TAIL: usize = 14;
    let chars: Vec<(usize, char)> = name.char_indices().collect();
    let n = chars.len();
    if n <= SHORT_ENOUGH {
        return (name, "");
    }
    let from = 1.max(n - MAX_TAIL);
    let mut cut = (from..n).rev().find(|&i| chars.get(i).is_some_and(|(_, c)| matches!(c, '_' | '-' | '.' | ' ' | '(' | '['))).unwrap_or(0);
    if cut == 0 {
        cut = n - 8;
    }
    let at = chars.get(cut).map_or(name.len(), |(i, _)| *i);
    (&name[..at], &name[at..])
}

/// A name fitted into `width`, with the ellipsis spent in the middle so its end survives
/// (`ConstructName`): the head clips, the tail does not.
pub fn fit_name(ui: &Ui, name: &str, font: &FontId, width: f32) -> String {
    if text_width(ui, name, font.clone()) <= width {
        return name.to_string();
    }
    let (head, tail) = split_name(name);
    let room = width - text_width(ui, tail, font.clone());
    format!("{}{tail}", clip(ui, head, font, room))
}

/// `text-overflow: ellipsis`: as much of `text` as fits in `width`, then "…".
pub fn clip(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    if text_width(ui, text, font.clone()) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars.iter().take(mid).collect::<String>() + "…";
        if text_width(ui, &candidate, font.clone()) <= width { lo = mid } else { hi = mid - 1 }
    }
    chars.iter().take(lo).collect::<String>() + "…"
}

/// `color-mix(in srgb, var(--ink) <amount>, transparent)`.
fn ink_wash(amount: f32) -> Color32 {
    theme::alpha(theme::TOKENS.color.ink, amount)
}

fn radius() -> CornerRadius {
    CornerRadius::same(theme::TOKENS.radius.sm as u8)
}

/// A name box, as `.rail-file-rename` draws one: no frame, 13px, in the row it names.
fn name_box(ui: &mut Ui, rect: Rect, typing: &mut Typing, hint: &str) -> Option<bool> {
    let edit = egui::TextEdit::singleline(&mut typing.text)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(theme::sans(theme::TOKENS.text.body))
        .text_color(theme::TOKENS.color.ink)
        .hint_text(egui::RichText::new(hint).color(theme::TOKENS.color.muted))
        .desired_width(rect.width());
    let response = ui.put(rect, edit);
    if !typing.focused {
        response.request_focus();
        // A box opened off screen looks like a button that did nothing.
        response.scroll_to_me(None);
        typing.focused = true;
    }
    // Enter commits, and so does clicking away: a name you just typed means you meant it.
    // Escape lets it go.
    if ui.input(|i| i.key_pressed(Key::Escape)) && (response.has_focus() || response.lost_focus()) {
        return Some(false);
    }
    response.lost_focus().then_some(true)
}

impl Nav {
    /// Starts on a project: nothing being named or asked, its remembered shut sections shut.
    pub fn arrive(&mut self, shut_folders: Vec<String>) {
        *self = Nav { shut: shut_folders.into_iter().collect(), ..Nav::default() };
    }

    /// Starts naming a new folder at the top of the project.
    pub fn start_new_folder(&mut self) {
        self.naming = Some((String::new(), Typing { text: String::new(), focused: false }));
    }

    /// Opens the ways to add something over the New row `row` at the sidebar's foot: a plasmid, a
    /// folder, files from disk.
    pub fn open_new_menu(&mut self, row: Rect) {
        let foot = pos2(row.left() + theme::TOKENS.space.md, row.top() - theme::TOKENS.space.xxs);
        self.menu = Some(rail_menu::Menu::above(foot, Nav::blank_menu()));
    }

    /// Recently deleted, the head's action: the list shows what was deleted instead of the
    /// project, until it is pressed again or a plasmid is brought back.
    pub fn toggle_deleted(&mut self) {
        self.deleted_open = !self.deleted_open;
    }

    pub fn showing_deleted(&self) -> bool {
        self.deleted_open
    }

    /// The sections the plasmid in front sits in, which open when it comes to the front.
    fn holding(open: Option<&ConstructId>, listing: &[Listed]) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        if let Some(listed) = open.and_then(|id| listing.iter().find(|l| &l.id == id)) {
            let mut dir = folder_of(listed);
            if dir.is_empty() {
                out.insert(LOOSE.to_string());
            }
            while !dir.is_empty() {
                let up = parent_of(&dir).to_string();
                out.insert(dir);
                dir = up;
            }
        }
        out
    }

    fn set_open(&mut self, path: &str, open: bool, out: &mut Vec<Chosen>) {
        let changed = if open { self.shut.remove(path) } else { self.shut.insert(path.to_string()) };
        if changed {
            out.push(Chosen::ShutFolders(self.shut.iter().cloned().collect()));
        }
    }

    fn plasmid_menu(listed: &Listed, folders: &[String], build_into: Option<&str>) -> Vec<Vec<Item>> {
        let here = folder_of(listed);
        let mut targets = Vec::new();
        if !here.is_empty() {
            targets.push(Item::new("Top level", Does::Choose(Chosen::MoveTo { id: listed.id.clone(), folder: String::new() })));
        }
        for f in folders.iter().filter(|f| **f != here) {
            targets.push(Item::new(f.clone(), Does::Choose(Chosen::MoveTo { id: listed.id.clone(), folder: f.clone() })));
        }
        let mut edits = vec![
            Item::new("Rename", Does::Rename(Target::Plasmid(listed.id.clone()))),
            Item::new("Duplicate", Does::Choose(Chosen::Duplicate(listed.id.clone()))),
            Item::new("Download", Does::Choose(Chosen::Download(listed.id.clone()))),
        ];
        if !targets.is_empty() {
            edits.push(Item::submenu("Move to", targets));
        }
        let delete = Item::new("Delete…", Does::ConfirmDelete(listed.id.clone())).danger();
        let mut open = vec![Item::new("Open", Does::Choose(Chosen::Open { id: listed.id.clone(), span: None }))];
        // THE WAY FROM EDIT INTO BUILD. It names the parent and the place, because those are the
        // two things a guess would cost money on.
        if let Some(says) = build_into {
            open.push(Item::new(says.to_string(), Does::Choose(Chosen::BuildInto(listed.id.clone()))));
        }
        vec![open, edits, vec![delete]]
    }

    fn folder_menu(path: &str) -> Vec<Vec<Item>> {
        // The engine has no command that deletes a folder, so the window cannot either; the item
        // says why rather than going missing (the web's rule for a delete that cannot happen).
        let delete = Item::disabled("Delete…", "Bios cannot delete a folder yet");
        vec![
            vec![Item::new("Open", Does::OpenFolder(path.to_string()))],
            vec![
                Item::new("New folder inside", Does::NewFolderIn(path.to_string())),
                Item::new("Rename", Does::Rename(Target::Folder(path.to_string()))),
            ],
            vec![delete],
        ]
    }

    fn blank_menu() -> Vec<Vec<Item>> {
        vec![vec![
            Item::new("New plasmid", Does::Choose(Chosen::NewPlasmid)),
            Item::new("New folder", Does::NewFolderIn(String::new())),
            Item::new("Import files…", Does::Choose(Chosen::Import)),
        ]]
    }

    fn open_menu(&mut self, at: Option<Pos2>, groups: Vec<Vec<Item>>) {
        if let Some(at) = at {
            self.menu = Some(rail_menu::Menu::new(at, groups));
        }
    }

    /// Does what a menu entry says.
    fn act(&mut self, does: Does, out: &mut Vec<Chosen>) {
        match does {
            Does::Choose(chosen) => out.push(chosen),
            Does::Rename(target) => {
                let text = match &target {
                    Target::Plasmid(_) => String::new(),
                    Target::Folder(path) => base_of(path).to_string(),
                };
                self.renaming = Some((target, Typing { text, focused: false }));
            }
            Does::ConfirmDelete(id) => self.confirming = Some(id),
            Does::NewFolderIn(parent) => {
                if !parent.is_empty() {
                    self.set_open(&parent, true, out);
                }
                self.naming = Some((parent, Typing { text: String::new(), focused: false }));
            }
            Does::OpenFolder(path) => self.set_open(&path, true, out),
        }
    }

    /// Draws the list in `rect`, under the sidebar's head, and says what was asked for.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, model: &Model<'_>, query: &mut String) -> Vec<Chosen> {
        let mut out = Vec::new();
        let painter = ui.painter().with_clip_rect(rect);

        let order = by_name(&mut self.by_name, model.listing);
        let nodes = tree(model, model.listing, model.folders, &order);
        let mut folder_paths = Vec::new();
        folders_in(&nodes, &mut folder_paths);
        // The plasmid in front moved: the sections it sits in open.
        if model.open != self.last_open.as_ref() {
            for path in Nav::holding(model.open, model.listing) {
                self.set_open(&path, true, &mut out);
            }
            self.last_open = model.open.cloned();
        }
        let mut top = rect.top();

        // The search, once the list outgrows the eye, and for as long as it holds a query.
        let count = model.listing.len();
        if model.focus_search {
            self.search_open = true;
        }
        if count >= SEARCH_AT || !query.is_empty() || self.search_open {
            let field = Rect::from_min_size(pos2(rect.left() + 4.0, top), vec2(rect.width() - 8.0, 30.0));
            painter.rect_filled(field, radius(), theme::TOKENS.color.cell);
            icon::paint(&painter, pos2(field.left() + 9.0 + 7.0, field.center().y), 14.0, lucide::SEARCH, theme::TOKENS.color.muted);
            let input =
                Rect::from_min_max(pos2(field.left() + 9.0 + 14.0 + 7.0, field.center().y - 9.0), pos2(field.right() - 9.0, field.center().y + 9.0));
            let edit = egui::TextEdit::singleline(query)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(theme::sans(theme::TOKENS.text.body))
                .text_color(theme::TOKENS.color.ink)
                .hint_text(egui::RichText::new("Search this project").color(theme::TOKENS.color.muted))
                .desired_width(input.width());
            let response = ui.put(input, edit);
            if model.focus_search {
                response.request_focus();
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                query.clear();
                self.search_open = false;
            }
            if response.lost_focus() && query.is_empty() {
                self.search_open = false;
            }
            top = field.bottom() + 6.0;
        }

        // The list.
        let body = Rect::from_min_max(pos2(rect.left(), top), rect.max);
        let searching = !query.trim().is_empty();
        let mut folder_rows: Vec<(Rect, String)> = Vec::new();
        let mut row_menu: Option<Vec<Vec<Item>>> = None;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("session-nav").show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let mut ctx =
                    Rows { model, folders: &folder_paths, out: &mut out, folder_rows: &mut folder_rows, menu: &mut row_menu, started: false };
                if self.deleted_open && !searching {
                    self.deleted_rows(ui, model, &mut ctx);
                } else if searching {
                    self.hits(ui, model, query, ctx.out);
                } else if nodes.is_empty() && self.naming.is_none() {
                    hint(ui, if model.building { "No builds yet." } else { "No plasmids yet. Press New to make or import one." });
                } else {
                    self.sections(ui, &nodes, &mut ctx);
                }
                ui.add_space(theme::TOKENS.space.xxs);
                // The rest of the column: right-click here offers the ways to add something.
                let rest = ui.available_rect_before_wrap();
                let rest = Rect::from_min_max(rest.min, pos2(rest.max.x, rest.max.y.max(body.bottom())));
                let response = ui.interact(rest, ui.scope_id().with("rail-blank"), Sense::click());
                if response.secondary_clicked() {
                    *ctx.menu = Some(Nav::blank_menu());
                }
            });
        });
        if let Some(groups) = row_menu {
            self.open_menu(ui.ctx().pointer_interact_pos(), groups);
        }
        self.drag(ui, body, &folder_rows, &mut out);

        if let Some(menu) = self.menu.as_mut() {
            match menu.show(ui) {
                rail_menu::Shown::StillOpen => {}
                rail_menu::Shown::Closed => self.menu = None,
                rail_menu::Shown::Picked(does) => {
                    self.menu = None;
                    self.act(does, &mut out);
                }
            }
        }
        out
    }

    /// The top of the list: a new folder being named, a section for each folder, and the plasmids
    /// in no folder, under "No folder" when there are folders to tell them from.
    fn sections(&mut self, ui: &mut Ui, nodes: &[Node<'_>], ctx: &mut Rows<'_, '_>) {
        let loose: Vec<&Listed> = nodes.iter().filter_map(|n| if let Node::Plasmid(l) = n { Some(*l) } else { None }).collect();
        // First, under the New folder that asked for it: after every folder it was forty rows
        // down and off screen.
        if self.naming.as_ref().is_some_and(|(parent, _)| parent.is_empty()) {
            self.new_folder_row(ui, 0, ctx.out);
        }
        let mut any_folder = false;
        for node in nodes {
            if let Node::Folder { path, name, children } = node {
                any_folder = true;
                self.section(ui, path, name, children, 0, ctx);
            }
        }
        if loose.is_empty() {
            return;
        }
        if any_folder {
            let open = !self.shut.contains(LOOSE);
            let pressed = self.header(ui, LOOSE, "No folder", None, open, 0, false, loose.len(), ctx);
            if pressed.toggle {
                self.set_open(LOOSE, !open, ctx.out);
            }
            if pressed.menu {
                *ctx.menu = Some(Nav::blank_menu());
            }
            if !open {
                return;
            }
        }
        for listed in loose {
            self.plasmid_row(ui, listed, 0, ctx);
        }
    }

    /// One folder's section at `depth`: its header, and while open its plasmids, then its folders
    /// as sub-sections.
    fn section(&mut self, ui: &mut Ui, path: &str, name: &str, children: &[Node<'_>], depth: usize, ctx: &mut Rows<'_, '_>) {
        let open = !self.shut.contains(path);
        let glyph = match ctx.model.folder_kinds.iter().find(|(f, _)| f == path).map(|(_, kind)| kind.as_str()) {
            // Build borrows BUILD's own icon and colour, so the section and the place that filled
            // it read as one thing. Verification does the same with Verify's.
            Some("build") => Some((lucide::BLOCKS, theme::TOKENS.color.place_build)),
            // A job is a table of combinations, and its mark says so: rows, in Build's colour.
            Some("job") => Some((lucide::ROWS_2, theme::TOKENS.color.place_build)),
            Some("verification") => Some((lucide::CIRCLE_CHECK, theme::TOKENS.color.place_verify)),
            _ => None,
        };
        if let Some((Target::Folder(p), typing)) = self.renaming.as_mut().filter(|(t, _)| *t == Target::Folder(path.to_string())) {
            if ctx.started {
                ui.add_space(SECTION_GAP);
            }
            ctx.started = true;
            let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
            let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
            let left = row.left() + depth as f32 * INDENT;
            let field =
                Rect::from_min_max(pos2(left + theme::TOKENS.sidebar.glyph_x, row.center().y - 9.0), pos2(row.right() - 10.0, row.center().y + 9.0));
            let from = p.clone();
            if let Some(commit) = name_box(ui, field, typing, "") {
                let typed = typing.text.trim().to_string();
                self.renaming = None;
                let parent = parent_of(&from);
                let to = if parent.is_empty() { typed.clone() } else { format!("{parent}/{typed}") };
                if commit && !typed.is_empty() && to != from {
                    ctx.out.push(Chosen::RenameFolder { from, to });
                }
            }
        } else {
            let pressed = self.header(ui, path, name, glyph, open, depth, true, plasmids_in(children), ctx);
            if pressed.add {
                ctx.out.push(Chosen::NewPlasmidIn(path.to_string()));
            } else if pressed.toggle {
                if ctx.model.building && ctx.model.folder_kinds.iter().any(|(f, kind)| f == path && (kind == "build" || kind == "job")) {
                    ctx.out.push(Chosen::ShowFolder(path.to_string()));
                }
                self.set_open(path, !open, ctx.out);
            }
            if pressed.menu {
                *ctx.menu = Some(Nav::folder_menu(path));
            }
        }
        if !open {
            return;
        }
        let mut empty = true;
        // Right under the header it was asked from, not after everything the folder holds.
        if self.naming.as_ref().is_some_and(|(parent, _)| parent == path) {
            empty = false;
            self.new_folder_row(ui, depth + 1, ctx.out);
        }
        for node in children {
            if let Node::Plasmid(listed) = node {
                empty = false;
                self.plasmid_row(ui, listed, depth, ctx);
            }
        }
        for node in children {
            if let Node::Folder { path, name, children } = node {
                empty = false;
                // How deep folders go is bounded by the tree's own walk (`tree`).
                self.section(ui, path, name, children, depth + 1, ctx);
            }
        }
        if empty {
            // Where the folder's plasmids would be, so it reads as what the folder holds and not as
            // one more header.
            let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            let x = slot.left() + theme::TOKENS.space.xs + depth as f32 * INDENT + theme::TOKENS.sidebar.words_x;
            ui.painter().text(pos2(x, slot.center().y), Align2::LEFT_CENTER, "Empty", theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.muted);
        }
    }

    /// A section's header: its name small and muted, a chevron on the right, and on hover the +
    /// for a new plasmid in it when `add`. `key` is where a plasmid dropped on it goes.
    #[allow(clippy::too_many_arguments)]
    fn header(
        &mut self,
        ui: &mut Ui,
        key: &str,
        name: &str,
        glyph: Option<(&[icon::Node], Color32)>,
        open: bool,
        depth: usize,
        add: bool,
        count: usize,
        ctx: &mut Rows<'_, '_>,
    ) -> HeaderPress {
        if ctx.started {
            ui.add_space(SECTION_GAP);
        }
        ctx.started = true;
        let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::click());
        let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
        ctx.folder_rows.push((row, key.to_string()));
        if !ui.is_rect_visible(slot) {
            return HeaderPress { toggle: false, add: false, menu: false };
        }
        let left = row.left() + depth as f32 * INDENT;
        // Over the header or its +, which sits on top of it and takes the hover from it.
        let hovered = response.contains_pointer();
        let dropping = self.dragging.is_some() && self.drop_on.as_deref() == Some(key);
        if dropping {
            ui.painter().rect_filled(row, radius(), theme::TOKENS.color.row_hover);
            ui.painter().rect_stroke(row, radius(), Stroke::new(1.0, theme::TOKENS.color.accent), StrokeKind::Inside);
        }
        let p = ui.painter().with_clip_rect(row);
        let ink = if hovered { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted };
        // THE CLAUDE APP'S GROUPS (Max, 2026-12-02): the folder's name in the rows' words' column,
        // muted, with its chevron right after it; when shut, how many plasmids it holds at the
        // right end, so what is folded away is not forgotten.
        // A typed folder's mark is the sidebar's one glyph, and its name moves to the words'
        // column, as Build's and Verify's own lists draw the same folder.
        let side = theme::TOKENS.sidebar;
        let x = match glyph {
            Some((glyph, tint)) => {
                icon::paint(&p, pos2(left + side.glyph_x + side.icon / 2.0, row.center().y), side.icon, glyph, tint);
                left + side.words_x
            }
            None => left + side.glyph_x,
        };
        let plus = Rect::from_center_size(pos2(row.right() - 10.0 - 6.0, row.center().y), vec2(20.0, 20.0));
        let font = theme::sans_weight(theme::TOKENS.text.body, Weight::Medium);
        let count_text = (!open && count > 0).then(|| count.to_string());
        let count_w = count_text.as_ref().map_or(0.0, |c| text_width(ui, c, theme::sans(theme::TOKENS.text.ui)) + theme::TOKENS.space.md);
        let right =
            (if add && hovered { plus.left() - 4.0 } else { row.right() - 10.0 - count_w }) - theme::TOKENS.sidebar.chevron - theme::TOKENS.space.sm;
        let shown = fit_name(ui, name, &font, (right - x).max(0.0));
        let name_w = text_width(ui, &shown, font.clone());
        p.text(pos2(x, row.center().y), Align2::LEFT_CENTER, shown, font, ink);
        chevron_after(&p, x + name_w, row.center().y, open, ink);
        if let Some(c) = count_text.filter(|_| !(add && hovered)) {
            p.text(pos2(row.right() - 10.0, row.center().y), Align2::RIGHT_CENTER, c, theme::sans(theme::TOKENS.text.ui), theme::TOKENS.color.muted);
        }
        let mut added = false;
        if add && hovered {
            let r = ui.interact(plus, ui.scope_id().with(("section-add", key)), Sense::click());
            if r.hovered() {
                p.rect_filled(plus, radius(), ink_wash(0.06));
            }
            icon::paint(&p, plus.center(), 13.0, lucide::PLUS, if r.hovered() { theme::TOKENS.color.ink } else { theme::TOKENS.color.muted });
            added = r.on_hover_text(format!("New plasmid in {name}")).clicked();
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let menu = response.secondary_clicked();
        let tip = match key {
            LOOSE => "Plasmids in no folder",
            DELETED => "Click a plasmid to bring it back",
            folder => folder,
        };
        let toggle = response.on_hover_text(tip).clicked();
        HeaderPress { toggle: toggle && !added, add: added, menu }
    }

    fn plasmid_row(&mut self, ui: &mut Ui, listed: &Listed, depth: usize, ctx: &mut Rows<'_, '_>) {
        let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
        let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
        let left = row.left() + depth as f32 * INDENT;
        if let Some((_, typing)) = self.renaming.as_mut().filter(|(t, _)| *t == Target::Plasmid(listed.id.clone())) {
            if typing.text.is_empty() && !typing.focused {
                typing.text = listed.name.clone();
            }
            let field =
                Rect::from_min_max(pos2(left + theme::TOKENS.sidebar.glyph_x, row.center().y - 9.0), pos2(row.right() - 10.0, row.center().y + 9.0));
            if let Some(commit) = name_box(ui, field, typing, "") {
                let typed = typing.text.trim().to_string();
                self.renaming = None;
                if commit && !typed.is_empty() && typed != listed.name {
                    ctx.out.push(Chosen::Rename { id: listed.id.clone(), name: typed });
                }
            }
            return;
        }
        // Scrolled out of sight: the row keeps its place in the list and draws nothing. A long
        // project is hundreds of rows, and painting them all was most of what a frame cost.
        if !ui.is_rect_visible(slot) && self.confirming.as_ref() != Some(&listed.id) {
            return;
        }
        let open = ctx.model.open == Some(&listed.id);
        let hovered = response.hovered();
        let dragged = self.dragging.as_ref() == Some(&listed.id);
        if open {
            ui.painter().rect_filled(row, radius(), theme::TOKENS.color.row_active);
        } else if hovered {
            ui.painter().rect_filled(row, radius(), theme::TOKENS.color.row_hover);
        }
        // The row being dragged goes quiet rather than disappearing (`.is-dragging`, opacity .4).
        let fade = |c: Color32| if dragged { theme::alpha(c, 0.4) } else { c };
        let confirming = self.confirming.as_ref() == Some(&listed.id);
        let name_right = if confirming { row.center().x } else { row.right() - 10.0 };
        let p = ui.painter().with_clip_rect(row);
        // ITS OWN RING BEFORE THE NAME (the v1 redesign): the plasmid's features in their colours,
        // a short bar when it is linear, so plasmids tell themselves apart at a glance. A linear
        // sequence also says so at the row's end, in words; hovering puts the row's own menu there
        // instead.
        let more = Rect::from_center_size(pos2(row.right() - theme::TOKENS.space.xs - 12.0, row.center().y), vec2(24.0, 24.0));
        let tag_font = theme::sans(theme::TOKENS.text.small);
        let tail = if hovered && !confirming {
            more.left() - theme::TOKENS.space.xs
        } else if !listed.circular && !confirming {
            name_right - text_width(ui, "linear", tag_font.clone()) - theme::TOKENS.space.md
        } else {
            name_right
        };
        let font = theme::sans_weight(theme::TOKENS.sidebar.text, if open { Weight::Book } else { Weight::Regular });
        let size = theme::TOKENS.ring.row;
        let ring_at = pos2(left + theme::TOKENS.sidebar.glyph_x + size / 2.0, row.center().y);
        let faded;
        let ring_painter = if dragged {
            faded = {
                let mut q = p.clone();
                q.set_opacity(0.4);
                q
            };
            &faded
        } else {
            &p
        };
        crate::ring::paint(ring_painter, ring_at, size, ctx.model.rings.and_then(|r| r.get(&listed.id)));
        let x = left + theme::TOKENS.sidebar.words_x;
        let shown = fit_name(ui, &listed.name, &font, (tail - x).max(0.0));
        p.text(pos2(x, row.center().y), Align2::LEFT_CENTER, shown, font, fade(theme::TOKENS.color.ink));
        if !listed.circular && !hovered && !confirming {
            p.text(pos2(name_right, row.center().y), Align2::RIGHT_CENTER, "linear", tag_font, fade(theme::TOKENS.color.muted));
        }
        if confirming {
            // The confirm takes the row: the destructive word is the one that has to be read.
            let half = Rect::from_min_max(pos2(row.center().x + 6.0, row.top()), pos2(row.right() - 6.0, row.bottom()));
            let w = (half.width() - 4.0) / 2.0;
            let yes = Rect::from_center_size(pos2(half.left() + w / 2.0, row.center().y), vec2(w, 21.0));
            let no = Rect::from_center_size(pos2(half.right() - w / 2.0, row.center().y), vec2(w, 21.0));
            if confirm_button(ui, yes, "Delete", true) {
                self.confirming = None;
                ctx.out.push(Chosen::Delete(listed.id.clone()));
            }
            if confirm_button(ui, no, "Keep", false) {
                self.confirming = None;
            }
            return;
        }
        let mut more_clicked = false;
        if hovered && self.dragging.is_none() {
            let r = ui.interact(more, ui.scope_id().with(("row-more", listed.id.as_str())), Sense::click());
            if r.hovered() {
                p.rect_filled(more, radius(), ink_wash(0.06));
            }
            icon::paint(&p, more.center(), theme::TOKENS.sidebar.icon, lucide::MORE_HORIZONTAL, theme::TOKENS.color.glyph);
            more_clicked = r.on_hover_text("More").clicked();
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if more_clicked {
            *ctx.menu = Some(Nav::plasmid_menu(listed, ctx.folders, ctx.model.build_into.filter(|_| ctx.model.open != Some(&listed.id))));
        }
        if response.drag_started() && self.dragging.is_none() {
            self.dragging = Some(listed.id.clone());
        }
        if response.secondary_clicked() {
            *ctx.menu = Some(Nav::plasmid_menu(listed, ctx.folders, ctx.model.build_into.filter(|_| ctx.model.open != Some(&listed.id))));
        }
        if response.on_hover_text(&listed.name).clicked() {
            ctx.out.push(Chosen::Open { id: listed.id.clone(), span: None });
        }
    }

    fn new_folder_row(&mut self, ui: &mut Ui, depth: usize, out: &mut Vec<Chosen>) {
        let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
        let left = row.left() + depth as f32 * INDENT;
        let Some((parent, typing)) = self.naming.as_mut() else {
            return;
        };
        let field =
            Rect::from_min_max(pos2(left + theme::TOKENS.sidebar.glyph_x, row.center().y - 9.0), pos2(row.right() - 10.0, row.center().y + 9.0));
        if let Some(commit) = name_box(ui, field, typing, "Folder name") {
            let typed = typing.text.trim().to_string();
            let path = if parent.is_empty() { typed.clone() } else { format!("{parent}/{typed}") };
            self.naming = None;
            if commit && !typed.is_empty() {
                self.set_open(&path, true, out);
                out.push(Chosen::NewFolder(path));
            }
        }
    }

    /// Every plasmid whose name holds the query, flat, then what the project-wide search found in
    /// features and bases.
    fn hits(&mut self, ui: &mut Ui, model: &Model<'_>, query: &str, out: &mut Vec<Chosen>) {
        let wanted = query.trim().to_lowercase();
        let mut named: Vec<&Listed> =
            model.listing.iter().filter(|l| l.name.to_lowercase().contains(&wanted) && model.shows(&folder_of(l))).collect();
        named.sort_by(|a, b| natural(&a.name, &b.name));
        let deeper: Vec<&Found> = model.found.into_iter().flatten().filter(|f| f.span.is_some()).collect();
        if named.is_empty() && deeper.is_empty() {
            hint(ui, "Nothing matches that.");
            return;
        }
        let no_folders: Vec<String> = Vec::new();
        let mut rows: Vec<(Rect, String)> = Vec::new();
        let mut menu = None;
        let mut ctx = Rows { model, folders: &no_folders, out, folder_rows: &mut rows, menu: &mut menu, started: false };
        // Dragging out of a filtered list would move a row out of a list that is not the project.
        let dragging = self.dragging.take();
        for listed in named {
            self.plasmid_row(ui, listed, 0, &mut ctx);
        }
        self.dragging = dragging.filter(|_| false);
        if let Some(groups) = menu {
            self.open_menu(ui.ctx().pointer_interact_pos(), groups);
        }
        for hit in deeper {
            let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW + 12.0), Sense::click());
            let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
            if response.hovered() {
                ui.painter().rect_filled(row, radius(), theme::TOKENS.color.row_hover);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let p = ui.painter().with_clip_rect(row);
            let x = row.left() + 10.0 + 15.0 + 9.0;
            icon::paint(&p, pos2(row.left() + 10.0 + 7.5, row.top() + 15.0), 13.0, lucide::SEARCH, theme::TOKENS.color.muted);
            let width = row.right() - 10.0 - x;
            p.text(
                pos2(x, row.top() + 15.0),
                Align2::LEFT_CENTER,
                clip(ui, &hit.title, &theme::sans(theme::TOKENS.text.body), width),
                theme::sans(theme::TOKENS.text.body),
                theme::TOKENS.color.ink,
            );
            p.text(
                pos2(x, row.top() + 30.0),
                Align2::LEFT_CENTER,
                clip(ui, &hit.detail, &theme::sans(theme::TOKENS.text.small), width),
                theme::sans(theme::TOKENS.text.small),
                theme::TOKENS.color.muted,
            );
            if response.clicked() {
                out.push(Chosen::Open { id: hit.id.clone(), span: hit.span });
            }
        }
    }

    /// The native section with no web counterpart: what was deleted, within reach, so deleting is
    /// never the end of something. A section of its own at the end, shut until opened.
    fn deleted_rows(&mut self, ui: &mut Ui, model: &Model<'_>, ctx: &mut Rows<'_, '_>) {
        if model.deleted.is_empty() {
            hint(ui, "Nothing was deleted.");
            return;
        }
        let out = &mut *ctx.out;
        for gone in model.deleted.iter().rev() {
            let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let row = slot.shrink2(vec2(theme::TOKENS.space.xs, theme::TOKENS.space.row_margin_y));
            if response.hovered() {
                ui.painter().rect_filled(row, radius(), theme::TOKENS.color.row_hover);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let p = ui.painter().with_clip_rect(row);
            let x = row.left() + theme::TOKENS.sidebar.glyph_x;
            let font = theme::sans(theme::TOKENS.sidebar.text);
            p.text(
                pos2(x, row.center().y),
                Align2::LEFT_CENTER,
                fit_name(ui, &gone.name, &font, (row.right() - 10.0 - x).max(0.0)),
                font,
                theme::TOKENS.color.muted,
            );
            let folder = gone.path.parent().filter(|p| !p.as_os_str().is_empty()).map(slash);
            let tip = folder.map_or_else(|| "Click to bring it back".to_string(), |folder| format!("Click to bring it back to {folder}"));
            if response.on_hover_text(tip).clicked() {
                self.deleted_open = false;
                out.push(Chosen::Restore(gone.id.clone()));
            }
        }
    }

    /// A plasmid dragged onto a folder moves into it; let go over the list's own ground and it
    /// goes to the top; let go anywhere else and nothing happens.
    fn drag(&mut self, ui: &Ui, body: Rect, folders: &[(Rect, String)], out: &mut Vec<Chosen>) {
        let Some(id) = self.dragging.clone() else {
            return;
        };
        let pointer = ui.ctx().pointer_interact_pos();
        self.drop_on = pointer.and_then(|at| {
            folders.iter().find(|(r, _)| r.contains(at)).map(|(_, path)| path.clone()).or_else(|| body.contains(at).then(String::new))
        });
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(folder) = self.drop_on.take() {
                out.push(Chosen::MoveTo { id, folder });
            }
            self.dragging = None;
        }
    }
}

/// What the rows need from the frame that draws them.
struct Rows<'m, 'a> {
    model: &'m Model<'a>,
    folders: &'m [String],
    out: &'m mut Vec<Chosen>,
    folder_rows: &'m mut Vec<(Rect, String)>,
    menu: &'m mut Option<Vec<Vec<Item>>>,
    /// Something is drawn already, so the next section keeps its distance.
    started: bool,
}

/// What was pressed on a section's header.
struct HeaderPress {
    toggle: bool,
    add: bool,
    menu: bool,
}

/// The chevron that opens and shuts a folder, right after its name, wherever a folder is listed:
/// an Edit section's header, a build, a verification, a map with alignments under it.
/// `name_end` is where the name's last letter ends and `y` the row's middle. Says where it can be
/// pressed.
pub fn chevron_after(painter: &egui::Painter, name_end: f32, y: f32, open: bool, ink: Color32) -> Rect {
    let side = theme::TOKENS.sidebar;
    let at = pos2(name_end + theme::TOKENS.space.xs + side.chevron / 2.0, y + 0.5);
    icon::paint(painter, at, side.disclosure, if open { lucide::CHEVRON_DOWN } else { lucide::CHEVRON_RIGHT }, ink);
    Rect::from_center_size(at, vec2(side.icon + theme::TOKENS.space.xs, side.icon + theme::TOKENS.space.xs))
}

/// What a sidebar list says when it has nothing to show, in every place: one muted sentence in
/// `body`, starting in the column the project's name and the plasmids' names start in, wrapped
/// inside the sidebar, with `md` of air above and below.
pub fn hint(ui: &mut Ui, text: &str) {
    let inset = theme::TOKENS.space.xs + theme::TOKENS.sidebar.glyph_x;
    let pad = theme::TOKENS.space.md;
    let width = ui.available_width();
    let g =
        ui.fonts_mut(|f| f.layout(text.to_string(), theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted, (width - 2.0 * inset).max(0.0)));
    let (r, _) = ui.allocate_exact_size(vec2(width, g.size().y + 2.0 * pad), Sense::hover());
    ui.painter().galley(pos2(r.left() + inset, r.top() + pad), g, theme::TOKENS.color.muted);
}

/// `.rail-file-confirm-yes` / `-no`.
fn confirm_button(ui: &mut Ui, rect: Rect, text: &str, danger: bool) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("rail-confirm", text)), Sense::click());
    let (fill, edge, ink) = if danger {
        (theme::TOKENS.color.danger_bg, theme::TOKENS.color.danger_border, theme::TOKENS.color.danger_text)
    } else {
        (Color32::TRANSPARENT, theme::TOKENS.color.hairline_strong, theme::TOKENS.color.ink)
    };
    ui.painter().rect_filled(rect, radius(), fill);
    ui.painter().rect_stroke(rect, radius(), Stroke::new(1.0, edge), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::sans(theme::TOKENS.text.small), ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use bios_project::{ConstructId, Listed};

    use super::{Does, Model, Nav, Node, by_name, natural, split_name, tree};

    fn listed(name: &str, path: &str) -> Listed {
        Listed {
            id: ConstructId::parse(name).unwrap(),
            path: PathBuf::from(path),
            name: name.into(),
            length: 10,
            circular: true,
            features: 0,
            version: 1,
            sha: String::new(),
            derived_from: None,
        }
    }

    #[test]
    fn a_long_name_keeps_its_end_from_the_last_separator_within_reach() {
        assert_eq!(split_name("pDemo_backbone_v1"), ("pDemo_backbone_v1", ""));
        assert_eq!(split_name("pDemo01_LacI_GFP_reporter_v2"), ("pDemo01_LacI_GFP_reporter", "_v2"));
        // No separator near the end: a fixed tail of eight.
        assert_eq!(split_name("abcdefghijklmnopqrstuvwxyz"), ("abcdefghijklmnopqr", "stuvwxyz"));
    }

    #[test]
    fn names_sort_with_their_numbers_in_order() {
        let mut names = vec!["pDemo_10", "pDemo_9", "Alpha", "beta", "pDemo_8"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["Alpha", "beta", "pDemo_8", "pDemo_9", "pDemo_10"]);
    }

    /// A model showing `listing` and `folders`, in Build when `building`, with `kinds` the typed
    /// folders by path.
    fn model<'a>(listing: &'a [Listed], folders: &'a [PathBuf], kinds: &'a [(String, String)], building: bool) -> Model<'a> {
        Model {
            folders,
            listing,
            open: None,
            found: None,
            focus_search: false,
            deleted: &[],
            folder_kinds: kinds,
            build_into: None,
            building,
            rings: None,
        }
    }

    /// The names of the rows at the top of the tree, a folder's with a slash.
    fn top(nodes: &[Node<'_>]) -> Vec<String> {
        nodes
            .iter()
            .map(|n| match n {
                Node::Folder { name, .. } => format!("{name}/"),
                Node::Plasmid(l) => l.name.clone(),
            })
            .collect()
    }

    #[test]
    fn folders_come_first_and_a_folder_only_a_path_names_is_drawn() {
        let listing = vec![listed("zeta", "zeta.gb"), listed("alpha", "deep/inner/alpha.gb"), listed("beta", "beta.gb")];
        let folders = [PathBuf::from("empty")];
        let model = model(&listing, &folders, &[], false);
        let nodes = tree(&model, &listing, &folders, &by_name(&mut Default::default(), &listing));
        assert_eq!(top(&nodes), ["deep/", "empty/", "beta", "zeta"]);
        let Some(Node::Folder { children, .. }) = nodes.first() else { panic!("no folder") };
        assert!(matches!(children.first(), Some(Node::Folder { path, .. }) if path == "deep/inner"));
    }

    /// Edit lists the project and no build's folders; Build lists the builds and nothing else,
    /// down to the plasmids an order wrote inside one (Max, 2026-11-28).
    #[test]
    fn each_place_lists_its_own_and_a_build_s_plasmids_stay_in_build() {
        let listing = vec![
            listed("pUC19", "pUC19.gb"),
            listed("insert", "my work/insert.gb"),
            listed("parent", "a job/parents/pUC19.gb"),
            listed("child", "a job/orders/27 Nov order 1/child.gb"),
        ];
        let folders = [PathBuf::from("my work"), PathBuf::from("a job")];
        let kinds = [("a job".to_string(), "job".to_string())];
        let order = by_name(&mut Default::default(), &listing);

        let editing = model(&listing, &folders, &kinds, false);
        assert_eq!(top(&tree(&editing, &listing, &folders, &order)), ["my work/", "pUC19"]);

        let building = model(&listing, &folders, &kinds, true);
        let nodes = tree(&building, &listing, &folders, &order);
        assert_eq!(top(&nodes), ["a job/"]);
        let Some(Node::Folder { children, .. }) = nodes.first() else { panic!("no job") };
        assert_eq!(top(children), ["orders/", "parents/"]);
    }

    /// New folder put its name box after every folder of the project, forty rows down and off
    /// screen, and in a folder after everything the folder holds: the button looked dead.
    #[test]
    fn a_new_folder_s_name_box_opens_where_it_was_asked_for_and_in_view() {
        let listing: Vec<Listed> = (0..40).map(|i| listed(&format!("p{i:02}"), &format!("f{i:02}/p{i:02}.gb"))).collect();
        let folders: Vec<PathBuf> = (0..40).map(|i| PathBuf::from(format!("f{i:02}"))).collect();
        let model = model(&listing, &folders, &[], false);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(232.0, 600.0));
        let ctx = egui::Context::default();
        let mut nav = Nav::default();
        // A second apart, so the scroll that brings a box into view has finished. Says where the
        // empty box's "Folder name" was drawn last.
        let mut time = 0.0;
        let mut frames = |nav: &mut Nav| {
            let mut drawn = None;
            for _ in 0..3 {
                time += 1.0;
                let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), ..egui::RawInput::default() };
                let output = ctx.run_ui(input, |ui| drop(nav.show(ui, screen, &model, &mut String::new())));
                drawn = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == "Folder name" => Some(text.galley.rect.translate(text.pos.to_vec2())),
                    _ => None,
                });
                output.drop_without_applying_deltas();
            }
            drawn.unwrap_or(egui::Rect::NOTHING)
        };
        frames(&mut nav);
        nav.start_new_folder();
        let at_top = frames(&mut nav);
        assert!(screen.contains_rect(at_top) && at_top.top() < 100.0, "the project's new folder is named at the top: {at_top:?}");
        // Inside a folder far down the list: under that folder's header, brought into view.
        nav.naming = None;
        nav.act(Does::NewFolderIn("f30".into()), &mut Vec::new());
        let inside = frames(&mut nav);
        assert!(screen.contains_rect(inside), "a folder's new folder is brought into view: {inside:?}");
    }
}
