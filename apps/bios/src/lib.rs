//! The Bios window: the places strip and the project's plasmids on the left, the open one in the
//! middle, and, when it is asked for, everything that has happened to it on the right.
//!
//! The window changes nothing by itself. Every action goes through the engine's commands, the
//! same ones an agent uses over MCP, and the window notices changes made by anyone else (an
//! agent, the command line, another window) by asking the project twice a second whether
//! anything was written.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod build;
mod connecting;
mod drop;
mod editing;
mod editor;
mod floating;
mod intro_sheet;
mod island;
mod keys;
mod menus;
mod modes;
mod oligos;
mod palette;
mod prefs;
mod projects_page;
mod reports;
mod script;
mod session_restore;
mod settings_window;
mod side;
mod signup;
pub mod snapshot;
mod top_right;
mod updates;
mod verify;
mod windows;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bios_core::enzymes::CutSite;
use bios_core::{Construct, formats, genbank_write};
use bios_engine::Session;
use bios_engine::editor::edit::{Direction, MoveKey};
use bios_layout::overview::flywheel;
use bios_layout::overview::hit;
use bios_layout::overview::minimap::NavFeature;
use bios_layout::overview::navigate;
use bios_layout::overview::selection::{DragSelection, FinishedAt, drag_selection};
use bios_layout::overview::viewport::{set_center, set_width};
use bios_layout::pane::Focus;
use bios_project::recents::{self, Recents};
use bios_project::{Actor, ConstructId, Entry, Listed, Project, Who};
use bios_ui::ask::{self, Ask};
use bios_ui::changes::{self, Action, Lineage};
use bios_ui::feature_card::FeatureCard;
use bios_ui::session_nav::{self, Nav};
use bios_ui::sidebar::{self, Place};
use bios_ui::{app_layout, map, navigator, pane, plasmid_title, rows, theme};
use craft_dialogs::{Answer, Dialogs, FileDialog, Message, MessageButtons, MessageLevel, MessageResult};
use craft_menu::{Gate, LayoutOptions, MenuBarUi, NativeMenu, Target};
use craft_settings::{Location, SettingsStore};
use editing::Editing;
use editor::Editor;
use egui::{Align2, Rect, Stroke, UiBuilder, pos2, vec2};
use prefs::Prefs;
use serde_json::{Value, json};

const APP_ID: &str = "com.wraae.bios.native";
/// How often the project is asked whether anyone else changed it.
const POLL: Duration = Duration::from_millis(500);
const APP_NAME: &str = "Bios";
/// Height of the menu bar when it is drawn inside the window.
const MENU_BAR: f32 = 26.0;
/// How long after the last edit made by hand it is saved, as in the web app.
const AUTOSAVE: Duration = Duration::from_millis(2000);

/// What a dialog's answer is for.
enum Then {
    NewProject,
    OpenFolder,
    Import,
    Export(ConstructId),
    Delete(ConstructId),
    /// Quit although a change could not be saved.
    Quit,
    /// Files for Verify, or where to save one of an alignment's.
    Verify(verify::Pick),
    /// Where to write this job's order sheet as a workbook.
    OrderSheet(String),
    /// Files chosen for Build's list of inserts.
    BuildFiles,
    Nothing,
}

/// What a line of text that was asked for is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Rename(ConstructId),
    MoveTo(ConstructId),
    NewFolder,
    /// What the project is to be called on the server.
    ShareAs,
    /// Which project on the server to join.
    Join,
    /// The organism to codon-optimise these bases for, first and last, 0-based.
    Optimise(usize, usize),
}

/// Where the menus are.
enum Menus {
    /// In the system menu bar (macOS).
    System(NativeMenu),
    /// In a bar at the top of the window.
    Window,
    /// Not drawn by this window at all: a snapshot of it as macOS shows it, where the menus are
    /// in the system's bar (`snapshot`).
    Elsewhere,
}

/// The construct on screen, from the open project.
struct Opened {
    id: ConstructId,
    /// The version on screen, which an edit that depends on positions has to name.
    token: String,
    /// What is on screen: the working copy, which runs ahead of the project between saves.
    construct: Construct,
    history: Vec<Entry>,
    lineage: Lineage,
    editing: Editing,
}

struct App {
    session: Option<Session>,
    listing: Vec<Listed>,
    folders: Vec<PathBuf>,
    /// What was deleted from the project and can be brought back.
    deleted: Vec<bios_project::Deleted>,
    /// The server the project is shared on, when it is.
    shared_on: Option<String>,
    /// Plasmids that changed both here and on the server and wait for a decision.
    conflicts: Vec<ConstructId>,
    /// What is remembered between launches. `None` remembers nothing, as in a test.
    prefs: Option<SettingsStore<Prefs>>,
    /// The project's stamp when it was last read; a different one means someone wrote to it.
    stamp: u64,
    polled: Instant,
    /// The working copy of the plasmid in front of the editor being worked on (`ed`).
    opened: Option<Opened>,
    /// The working copies of the plasmids in front of every parked editor (editor.rs).
    copies: std::collections::HashMap<ConstructId, Opened>,
    /// The editor being worked on: the focused one, or, while it is drawn, another.
    ed: Editor,
    /// The editor beside `ed`, when the window is split.
    split: Option<editor::Split>,
    /// The editors of the places this window is not in (editor.rs): Edit and Build are different
    /// views of the project, each with its own tabs, and what one opens the other never shows.
    shelves: Vec<(Place, editor::Shelf)>,
    /// Numbers the next editor.
    editors_made: u64,
    /// The window whose state is in these fields (windows.rs), and the one being worked on: the
    /// same between frames, apart while another window is drawn.
    here: egui::ViewportId,
    active: egui::ViewportId,
    /// Every other window, and when each was made.
    windows: Vec<windows::Window>,
    /// `--draw-window <n>`: draw the nth window's state in the main window, for a picture.
    draw_window: Option<usize>,
    /// How many frames the main window has drawn.
    painted: u32,
    /// The window the system had in front last frame.
    focused_seen: Option<egui::ViewportId>,
    window_made: Vec<(egui::ViewportId, u64)>,
    /// A file opened on its own, outside any project. It can be looked at, not changed.
    loose: Option<Construct>,
    query: String,
    /// The query the results on screen belong to.
    searched: String,
    found: Option<Vec<session_nav::Found>>,
    /// Bumped whenever what is drawn changes, so cached layout knows to rebuild.
    revision: u64,
    problem: Option<String>,
    styled: bool,
    /// Where to save a picture of the first settled frame, then quit.
    shot: Option<PathBuf>,
    /// How long to wait before taking that picture, so that it can show something that happens
    /// after the window opens.
    shot_after: Duration,
    started: Instant,
    frames: u32,
    /// The picture has been asked for and not yet delivered.
    shooting: bool,
    /// When the last edit was made by hand. It is saved once this is `AUTOSAVE` old.
    edited: Option<Instant>,
    /// A save was refused. It is not tried again until the person edits or asks.
    save_refused: bool,
    /// Text a command put aside for the clipboard, handed over at the end of the frame.
    to_clipboard: Option<String>,
    /// The window's `movable` flag as last set, so AppKit is only told when it changes. A Mac
    /// only: `craft_window`'s `sync_movable` is macOS-only, and elsewhere the system moves its
    /// own window.
    #[cfg(target_os = "macos")]
    window_movable: Option<bool>,
    /// `--input` and `--record`: scripted input and pictures over time.
    script: Option<script::Script>,
    /// What was copied here last, with its features. A paste of exactly these bases brings them.
    copied: Option<bios_engine::editor::fragment::DnaFragment>,
    /// Something the person should know that is not a failure, shown where problems are.
    notice: Option<String>,
    /// Open that menu on the selection as soon as it is on screen (`--menu`, for a picture).
    menu_on_open: bool,
    /// A line of text being asked for (a new name, a folder), and what it is for.
    prompt: Option<(Asked, ask::Prompt)>,
    menus: Menus,
    /// Made on the first frame, when there is a window to wake.
    dialogs: Option<Dialogs<Then>>,
    focus_search: bool,
    /// Which place the window is in. Only Edit is built here; Build and Verify say so.
    place: Place,
    /// The sidebar is put away.
    panel_hidden: bool,
    /// The panel's width, dragged between 168 and 420.
    panel_width: f32,
    /// The Changes column is shown. Hidden unless asked for: the web has no such column.
    changes_shown: bool,
    /// ⌘B put the work column away (`workPanel.tsx`): the map and rows are not drawn, and stay as
    /// they were for when it comes back.
    work_hidden: bool,
    /// Draw the drop overlay as if files were held over the window (`--dropping`, for a picture).
    dropping: bool,
    /// The panel's own state: open folders, a name being typed, a menu.
    nav: Nav,
    head: sidebar::HeadState,
    /// The tabs last written down, with the project they were in, so they are written down only
    /// when they change.
    tabs_seen: Option<(PathBuf, prefs::OpenTabs)>,
    /// Where the project was in each place as last written down, the same way.
    modes_seen: Option<(PathBuf, prefs::Modes)>,
    /// What is in front as last written down for an agent (`what_is_open`).
    front_seen: Option<bios_project::window::Front>,
    /// The Build place: what is being built, and the folder's page once something has been.
    build: build::Build,
    /// Build's own column: the builds and what each makes (`build_nav`).
    build_nav: bios_ui::build_nav::BuildNav,
    /// The Verify place: its panel, the front door, a board, an alignment.
    verify: verify::Verify,
    /// What kind each typed folder is (`build`, `verification`), for the panel's rows.
    folder_kinds: Vec<(String, String)>,
    /// Checking for and installing a newer Bios.
    updates: updates::Updates,
    /// Help ▸ Report a Problem…: its sheet and the report on its way.
    reports: reports::Reports,
    /// The sign-up for news: its sheet and the sign-up on its way.
    signups: signup::SignUps,
    /// Help ▸ Connect an Agent…: its sheet and the connecting under way.
    connecting: connecting::Connecting,
    /// The projects page, shown when no project is open.
    page: projects_page::Page,
    /// Each listed plasmid's ring of features, for the sidebar's rows and the tabs.
    rings: bios_ui::ring::Rings,
    /// The folders opened lately: the projects page and File > Open Recent, shared with
    /// `bios-cli` and every agent. In memory in a test and for a picture.
    recents: Recents,
    /// Where New Project and a drop on the projects page make a project, when not the usual place
    /// (a test's own folder).
    new_place: Option<PathBuf>,
    /// The Settings window, while it is open.
    settings: Option<bios_ui::settings::Settings>,
    /// The palette, while it asks which plasmid a build opens or takes in (⌘P itself is the island's).
    quick_open: Option<bios_ui::quick_open::QuickOpen>,
    /// The island at the foot: search, the selection, what is going on (island.rs).
    isle: island::Isle,
    /// What the Search palette's query found inside plasmids, and the query it was for.
    palette_found: Vec<session_nav::Found>,
    palette_searched: String,
    /// The place whose "how it works" sheet is open.
    intro: Option<Place>,
    /// The welcome sheet, while it is open.
    welcome: Option<intro_sheet::Welcome>,
    /// The documentation, while it is open over the window.
    docs: Option<bios_ui::docs::Docs>,
    /// The person said to quit with a change unsaved; the next close goes through.
    quitting: bool,
}

fn label(path: &Path) -> String {
    path.with_extension("").components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

impl App {
    fn new(shot: Option<PathBuf>, shot_after: Duration) -> Self {
        App {
            session: None,
            listing: Vec::new(),
            folders: Vec::new(),
            deleted: Vec::new(),
            shared_on: None,
            conflicts: Vec::new(),
            prefs: None,
            stamp: 0,
            polled: Instant::now(),
            opened: None,
            copies: std::collections::HashMap::new(),
            ed: Editor::new(0),
            split: None,
            shelves: Vec::new(),
            editors_made: 1,
            here: egui::ViewportId::ROOT,
            active: egui::ViewportId::ROOT,
            windows: Vec::new(),
            draw_window: None,
            painted: 0,
            focused_seen: None,
            window_made: Vec::new(),
            loose: None,
            query: String::new(),
            searched: String::new(),
            found: None,
            revision: 0,
            problem: None,
            styled: false,
            shot,
            shot_after,
            started: Instant::now(),
            frames: 0,
            shooting: false,
            edited: None,
            save_refused: false,
            to_clipboard: None,
            #[cfg(target_os = "macos")]
            window_movable: None,
            script: None,
            copied: None,
            notice: None,
            menu_on_open: false,
            prompt: None,
            menus: Menus::Window,
            dialogs: None,
            focus_search: false,
            place: Place::Edit,
            panel_hidden: false,
            panel_width: theme::TOKENS.sidebar.width,
            changes_shown: false,
            work_hidden: false,
            dropping: false,
            nav: Nav::default(),
            head: sidebar::HeadState::default(),
            tabs_seen: None,
            modes_seen: None,
            front_seen: None,
            build: build::Build::default(),
            build_nav: bios_ui::build_nav::BuildNav::default(),
            verify: verify::Verify::default(),
            folder_kinds: Vec::new(),
            updates: updates::Updates::default(),
            reports: reports::Reports::default(),
            signups: signup::SignUps::default(),
            connecting: connecting::Connecting::default(),
            page: projects_page::Page::default(),
            rings: bios_ui::ring::Rings::default(),
            recents: Recents::in_memory(),
            new_place: None,
            settings: None,
            quick_open: None,
            isle: island::Isle::default(),
            palette_found: Vec::new(),
            palette_searched: String::new(),
            intro: None,
            welcome: None,
            docs: None,
            quitting: false,
        }
    }

    /// The open tabs' names, in the strip's order.
    fn tab_names(&self) -> Vec<String> {
        self.ed.tabs.iter().map(|id| self.listing.iter().find(|l| l.id == *id).map(|l| l.name.clone()).unwrap_or_default()).collect()
    }

    /// Brings a tab to the front.
    fn select_tab(&mut self, which: usize) {
        if let Some(id) = self.ed.tabs.get(which).cloned() {
            self.open_construct(&id);
        }
    }

    /// Steps through the tabs, round from the last to the first (`construct.stepNext`).
    fn step_tab(&mut self, by: isize) {
        let count = self.ed.tabs.len() as isize;
        if count == 0 {
            return;
        }
        let at = self.opened.as_ref().and_then(|o| self.ed.tabs.iter().position(|t| *t == o.id)).map_or(0, |i| i as isize);
        self.select_tab((at + by).rem_euclid(count) as usize);
    }

    /// Closes a tab. When it was the one in front, the tab after it takes its place, or the one
    /// before (workspace/tabs.ts, `closeTabAt`); with none left, nothing is open.
    fn close_tab(&mut self, which: usize) {
        let Some(id) = self.ed.tabs.get(which).cloned() else {
            return;
        };
        let front = self.opened.as_ref().is_some_and(|o| o.id == id);
        // What was typed in it is saved before it goes.
        if front && !self.save() {
            return;
        }
        self.ed.tabs.remove(which);
        // The last tab of one side of a split closes that side: the other takes the window.
        if self.ed.tabs.is_empty() && self.split.is_some() {
            self.close_side();
            return;
        }
        if front {
            match self.ed.tabs.get(which).or_else(|| which.checked_sub(1).and_then(|i| self.ed.tabs.get(i))).cloned() {
                Some(next) => self.open_construct(&next),
                None => {
                    self.opened = None;
                    self.ed.ask = None;
                    self.ed.card = None;
                    self.revision += 1;
                }
            }
        }
    }

    /// Takes the window's arrangement from what was remembered.
    fn arrange_from_prefs(&mut self) {
        if let Some(layout) = self.prefs.as_ref().map(|store| store.get().layout.clone()) {
            self.panel_hidden = layout.panel_hidden;
            self.panel_width = app_layout::clamp_nav(layout.panel_width);
            self.changes_shown = layout.changes_shown;
        }
    }

    /// Remembers the window's arrangement for the next launch.
    fn remember_arrangement(&mut self) {
        let layout = prefs::Layout { panel_width: self.panel_width, panel_hidden: self.panel_hidden, changes_shown: self.changes_shown };
        if let Some(store) = &mut self.prefs
            && store.get().layout != layout
        {
            store.update(|prefs| prefs.layout = layout);
        }
    }

    /// Goes to a place. Going somewhere while the panel is away brings it back, because you went
    /// there to see it (layout/PlaceStrip.tsx, `onPick`).
    fn go_to_place(&mut self, place: Place) {
        if place == self.place {
            return;
        }
        // Each place has its own editors, so what the build opened stays in the build.
        self.shelve_editors(place);
        self.place = place;
        self.ed.ask = None;
        self.ed.card = None;
        self.intro_arrive(place);
        if self.panel_hidden {
            self.panel_hidden = false;
            self.remember_arrangement();
        }
    }

    /// Leaves the project for the first screen, as the web's mark and "All projects" leave it for
    /// the projects grid.
    /// Retypes the open project's name: its folder is renamed, the list of projects follows it,
    /// and the project opens again from where it is now.
    fn rename_open_project(&mut self, name: &str) {
        let Some(root) = self.session.as_ref().map(|s| s.project().root().to_path_buf()) else {
            return;
        };
        if !self.save() {
            return;
        }
        self.remember_tabs();
        self.remember_modes();
        let old_key = root.canonicalize().unwrap_or_else(|_| root.clone());
        match bios_project::home::rename_folder(&root, name) {
            Ok(now) => {
                if let Err(e) = self.recents.moved(&root, &now) {
                    self.notice = Some(format!("Bios could not update its list of projects: {e}"));
                }
                self.carry_memory(&old_key, &now);
                let place = self.place;
                self.open_project_in(&now, place);
            }
            Err(e) => self.problem = Some(e.to_string()),
        }
    }

    fn leave_project(&mut self) {
        if !self.save() {
            return;
        }
        // Where the project was in every place, for coming back to it.
        self.remember_tabs();
        self.remember_modes();
        self.one_window();
        if let (Some(session), Some(open)) = (&self.session, &self.opened) {
            let root = session.project().root();
            self.page.fronts.insert(root.canonicalize().unwrap_or_else(|_| root.to_path_buf()), open.id.as_str().to_string());
        }
        self.session = None;
        self.listing.clear();
        self.rings.clear();
        self.folders.clear();
        self.deleted.clear();
        self.shared_on = None;
        self.conflicts.clear();
        self.opened = None;
        self.loose = None;
        self.query.clear();
        self.searched.clear();
        self.found = None;
        self.problem = None;
        self.notice = None;
        self.ed.ask = None;
        self.ed.card = None;
        self.prompt = None;
        self.place = Place::Edit;
        self.ed.tabs.clear();
        // Another project, or none: a split, the places' own editors and the copies they shared
        // are of this one.
        self.split = None;
        self.shelves.clear();
        self.copies.clear();
        self.revision += 1;
        self.read_cards(true);
    }

    /// The folders opened lately, the latest first, as the menu names them.
    fn recent(&self) -> Vec<String> {
        let recent = self.recents.folders();
        recent
            .iter()
            .take(prefs::RECENT)
            .map(|root| root.file_name().map_or_else(|| root.display().to_string(), |name| name.to_string_lossy().into_owned()))
            .collect()
    }

    /// Where a new project is made unless the person chooses another place.
    fn new_projects_place(&self) -> Option<PathBuf> {
        // A test never makes anything in the person's own folders.
        if cfg!(test) {
            return self.new_place.clone();
        }
        self.new_place.clone().or_else(recents::default_location)
    }

    /// A file dialog that starts in the place new projects are made.
    fn in_new_projects_place(&self, dialog: FileDialog) -> FileDialog {
        match self.new_projects_place() {
            Some(folder) => dialog.directory(folder),
            None => dialog,
        }
    }

    pub(crate) fn menu_state(&self) -> menus::State {
        menus::State {
            project: self.session.is_some(),
            places: self.session.is_some() || self.last_project().is_some(),
            plasmid: self.opened.is_some(),
            undo: self.opened.as_ref().is_some_and(|o| o.editing.can_undo() || o.history.len() > 1),
            redo: self.opened.as_ref().is_some_and(|o| o.editing.can_redo()),
            unsaved: self.opened.as_ref().is_some_and(|o| o.editing.dirty_since().is_some()),
            selection: self.opened.is_some() && self.ed.cursor.selection.is_some(),
            server: self.session.as_ref().is_some_and(|s| s.server().is_some()),
            shared: self.shared_on.is_some(),
            conflict: self.opened.as_ref().is_some_and(|o| self.conflicts.contains(&o.id)),
            place: match self.place {
                Place::Edit => 0,
                Place::Build => 1,
                Place::Verify => 2,
            },
            panel_hidden: self.panel_hidden,
            changes: self.changes_shown,
            work_hidden: self.work_hidden,
            tabs: u8::try_from(self.ed.tabs.len()).unwrap_or(u8::MAX),
        }
    }

    /// What the menus may do now: nothing behind a modal, and no shortcut a text field takes.
    fn menu_gate(&self, ctx: &egui::Context) -> Gate {
        Gate {
            modal: self.dialogs.as_ref().is_some_and(Dialogs::is_open)
                || self.settings.is_some()
                || self.quick_open.is_some()
                || self.docs.is_some()
                || self.signups.is_open(),
            recording_shortcut: self.settings.as_ref().is_some_and(bios_ui::settings::Settings::recording),
            text_editing: ctx.egui_wants_keyboard_input(),
        }
    }

    /// The menus as they stand, and a number that changes whenever they would.
    fn menu_bar(&self) -> (craft_menu::MenuBar, u64) {
        let state = self.menu_state();
        let recent = self.recent();
        let tabs = self.tab_names();
        let keys = self.shortcuts();
        // The menus are laid out again when anything they show changes, the recent projects and
        // the open tabs included.
        let shown = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (state.key(), &recent, &tabs, keys.to_saved()).hash(&mut hasher);
            hasher.finish()
        };
        (menus::bar(state, &recent, &tabs, &keys), shown)
    }

    /// What was chosen from the system menu bar, for the window being worked on.
    fn system_menu(&mut self, ctx: &egui::Context) -> Vec<String> {
        if !matches!(self.menus, Menus::System(_)) {
            return Vec::new();
        }
        let gate = self.menu_gate(ctx);
        let (bar, shown) = self.menu_bar();
        let options = LayoutOptions::new(APP_NAME);
        let Menus::System(menu) = &mut self.menus else {
            return Vec::new();
        };
        menu.set_gate(gate);
        let chosen = menu.take_clicks(ctx).into_iter().map(|c| c.id).collect();
        menu.sync_with(shown, || craft_menu::mac_layout(&bar, &options));
        chosen
    }

    /// The menus drawn in this window, where the system has no menu bar, and the shortcuts pressed
    /// in it: the commands chosen. `full` loses its top strip when the menus are drawn here.
    fn menu_commands(&mut self, ui: &mut egui::Ui, full: &mut Rect) -> Vec<String> {
        let state = self.menu_state();
        let gate = self.menu_gate(ui.ctx());
        let keys = self.shortcuts();
        let mut chosen: Vec<String> = Vec::new();
        if let Menus::Window = self.menus {
            let (bar, _) = self.menu_bar();
            // The system layout would move About and Quit to an app menu the window has not got.
            let target = if cfg!(target_os = "macos") { Target::Linux } else { Target::current() };
            let laid_out = craft_menu::layout(&bar, target, &LayoutOptions::new(APP_NAME)).bar;
            let strip = Rect::from_min_size(full.min, vec2(full.width(), MENU_BAR));
            ui.painter().rect_filled(strip, 0.0, theme::TOKENS.color.canvas);
            ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, theme::TOKENS.color.hairline));
            ui.scope_builder(UiBuilder::new().max_rect(strip.shrink2(vec2(theme::TOKENS.space.md, theme::TOKENS.space.xxs))), |ui| {
                chosen.extend(MenuBarUi::new(&laid_out).gate(gate).show(ui).into_iter().map(|c| c.id));
            });
            full.min.y += MENU_BAR;
        }
        if !gate.modal {
            chosen.extend(menus::pressed(ui.ctx(), state, &keys));
        }
        chosen
    }

    fn ask(&mut self, dialog: FileDialog, then: Then) {
        if let Some(dialogs) = &mut self.dialogs {
            dialogs.ask(dialog, then);
        }
    }

    /// Runs one menu command.
    fn command(&mut self, command: &str) {
        if let Some(which) = command.strip_prefix(menus::SELECT_TAB).and_then(|n| n.parse::<usize>().ok()) {
            self.select_tab(which);
            return;
        }
        if let Some(which) = command.strip_prefix(menus::OPEN_RECENT).and_then(|n| n.parse::<usize>().ok()) {
            let root = self.recents.folders().get(which).cloned();
            if let Some(root) = root {
                self.open_project(&root);
            }
            return;
        }
        let open = self.opened.as_ref().map(|o| (o.id.clone(), o.construct.name.clone()));
        match (command, open) {
            // A project is a folder anywhere: a save panel asks where to make it and its name.
            (menus::NEW_PROJECT, _) => {
                let dialog = self.in_new_projects_place(FileDialog::save().title("New Project").file_name("My Project"));
                self.ask(dialog, Then::NewProject)
            }
            (menus::OPEN_FOLDER, _) => {
                let dialog = self.in_new_projects_place(FileDialog::folder().title("Open Folder"));
                self.ask(dialog, Then::OpenFolder)
            }
            (menus::IMPORT, _) => self.ask(FileDialog::open_many().title("Import Files"), Then::Import),
            // ⌘K, ⌘F and ⌘P are one place to type: the island.
            (menus::SEARCH | menus::FIND | menus::FIND_PROJECT | menus::QUICK_OPEN, _) => self.island_focus(),
            (menus::INTRO, _) => self.intro_toggle(),
            (menus::WELCOME, _) => self.welcome_toggle(),
            (menus::DOCS, _) => self.docs = Some(bios_ui::docs::Docs::open(None)),
            // A file for someone else. The name the person gives decides the format: .fasta or
            // .fa is FASTA, anything else GenBank.
            (menus::EXPORT, Some((id, name))) => self.ask(FileDialog::save().title("Export").file_name(format!("{name}.gb")), Then::Export(id)),
            (menus::SHARE, _) => {
                let name = self.session.as_ref().map(|s| s.project().name().to_string()).unwrap_or_default();
                self.prompt = Some((Asked::ShareAs, ask::Prompt::new("Share this project on the server as", name, "Share")));
            }
            (menus::JOIN, _) => self.prompt = Some((Asked::Join, ask::Prompt::new("Join the shared project called", "", "Join"))),
            (menus::SYNC, _) => self.sync(),
            (menus::KEEP_MINE | menus::TAKE_THEIRS, Some((id, _))) => {
                let keep = if command == menus::KEEP_MINE { "mine" } else { "theirs" };
                if let Some(result) = self.run("settle_conflict", json!({ "plasmid": id.as_str(), "keep": keep })) {
                    self.told(&result["report"]);
                }
            }
            (menus::NEW_FOLDER, _) => self.prompt = Some((Asked::NewFolder, ask::Prompt::new("New folder", "", "Make folder"))),
            (menus::RENAME, Some((id, name))) => {
                self.prompt = Some((Asked::Rename(id), ask::Prompt::new(format!("Rename {name}"), name, "Rename")));
            }
            (menus::MOVE, Some((id, name))) => {
                let folder = self.listing.iter().find(|l| l.id == id).and_then(|l| l.path.parent()).map(label).unwrap_or_default();
                self.prompt = Some((Asked::MoveTo(id), ask::Prompt::new(format!("Move {name} to folder"), folder, "Move")));
            }
            // The other strand of what is selected, read 5' to 3': what you order to prime against it.
            (menus::COPY_REVERSE, Some(_)) => self.copy(true),
            // The verbs on the selection's pill: each opens the sheet above it. Either reads the way
            // the selection was made: dragged leftwards, it reads in reverse.
            (menus::NEW_PRIMER, Some(_)) => {
                // The sheet opens holding the oligo, so the one box is where a primer's bases are
                // decided: the selection's by default, what Find searched for when the selection is
                // one of its close fits, and whatever is typed over either.
                self.ed.ask = Some(match self.ed.cursor.selection {
                    Some((start, end)) => {
                        let searched = self.searched_oligo(start, end);
                        let forward = searched.as_ref().map_or_else(|| self.ed.anchor.is_none_or(|anchor| anchor <= start), |s| s.forward);
                        let bases = searched.map(|s| s.bases).or_else(|| self.selection_oligo(forward)).unwrap_or_default();
                        Ask::new(ask::What::Primer, forward).over((start, end)).holding(bases)
                    }
                    // With nothing selected the oligo alone says where the primer goes.
                    None => Ask::new(ask::What::Primer, true),
                });
            }
            (menus::NEW_FEATURE, Some(_)) => {
                if let Some((start, _)) = self.ed.cursor.selection {
                    let forward = self.ed.anchor.is_none_or(|anchor| anchor <= start);
                    let span = self.ed.cursor.selection.unwrap_or((start, start));
                    self.ed.ask = Some(Ask::new(ask::What::Feature, forward).serving(self.ask_targets(), span));
                }
            }
            // The last thing done: a step of this sitting when there is one, else the last saved change.
            (menus::UNDO, Some((id, _))) => {
                if self.opened.as_ref().is_some_and(|o| o.editing.can_undo()) {
                    self.edit(|editing| Ok(editing.undo()));
                } else {
                    self.run("undo_last_edit", json!({ "plasmid": id.as_str() }));
                }
            }
            (menus::REDO, Some(_)) => self.edit(|editing| Ok(editing.redo())),
            (menus::SAVE, Some(_)) => {
                self.save_refused = false;
                self.save();
            }
            (menus::REVERT, Some((id, _))) => self.revert(&id),
            (menus::DUPLICATE, Some((id, _))) => self.duplicate(&id),
            (menus::DELETE, Some((id, name))) => {
                let message = Message {
                    level: MessageLevel::Warning,
                    title: format!("Delete {name}?"),
                    description: "It goes to the project's trash with its history, and can be brought back.".into(),
                    buttons: MessageButtons::OkCancel,
                };
                if let Some(dialogs) = &mut self.dialogs {
                    dialogs.ask_message(message, Then::Delete(id));
                }
            }
            // As the dock's places: from the projects page, into the project opened last.
            (menus::PLACE_EDIT, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Edit)),
            (menus::PLACE_BUILD, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Build)),
            (menus::PLACE_VERIFY, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Verify)),
            (menus::TOGGLE_PANEL, _) => {
                self.panel_hidden = !self.panel_hidden;
                self.remember_arrangement();
            }
            (menus::TOGGLE_WORK, _) => self.work_hidden = !self.work_hidden,
            (menus::TOGGLE_CHANGES, _) => {
                self.changes_shown = !self.changes_shown;
                self.remember_arrangement();
            }
            (menus::CLOSE_TAB, Some((id, _))) => {
                if let Some(which) = self.ed.tabs.iter().position(|t| *t == id) {
                    self.close_tab(which);
                }
            }
            (menus::TO_SIDE, Some((id, _))) => self.open_to_side(&id),
            (menus::NEW_WINDOW, open) => self.open_in_new_window(open.map(|(id, _)| id)),
            (menus::NEXT_TAB, _) => self.step_tab(1),
            (menus::PREVIOUS_TAB, _) => self.step_tab(-1),
            (menus::CONNECT_AGENT, _) => self.connecting.open(),
            // About is Settings' last section, as the web's account menu opens it.
            (menus::ABOUT, _) => self.open_settings(bios_ui::settings::Section::About),
            (menus::CHECK_UPDATES, _) => self.updates.check_now(),
            (menus::REPORT_PROBLEM, _) => self.reports.open(""),
            // A sheet already open stays as it is, with what was typed in it.
            (menus::SIGN_UP, _) if !self.signups.is_open() => self.signup_open(),
            (menus::SETTINGS, _) => self.open_settings(bios_ui::settings::Section::Appearance),
            _ => {}
        }
    }

    /// Acts on what the person chose in a dialog.
    fn answered(&mut self, then: Then, answer: Answer) {
        match (then, answer) {
            (_, Answer::Unavailable(why)) => self.problem = Some(format!("That dialog could not be shown: {why}")),
            (Then::NewProject, Answer::Paths(paths)) => {
                if let Some(root) = paths.first() {
                    let name = root.file_name().map_or_else(|| "Project".to_string(), |n| n.to_string_lossy().into_owned());
                    match Project::create(root, &name) {
                        Ok(_) => self.open_project(root),
                        Err(e) => self.problem = Some(e.to_string()),
                    }
                }
            }
            (Then::OpenFolder, Answer::Paths(paths)) => {
                if let Some(root) = paths.first() {
                    self.open_project(root);
                }
            }
            // Files chosen with no project open start one from them.
            (Then::Import, Answer::Paths(paths)) if self.session.is_none() => self.start_from_files(&paths),
            (Then::Verify(pick), Answer::Paths(paths)) => self.verify_picked(pick, paths),
            (Then::BuildFiles, Answer::Paths(paths)) => self.build.take_files(&paths),
            (Then::Import, Answer::Paths(paths)) => {
                for path in paths {
                    if let Some(result) = self.run("import_plasmid", json!({ "file": path.display().to_string() }))
                        && let Some(id) = result["id"].as_str().and_then(ConstructId::parse)
                    {
                        self.open_construct(&id);
                    }
                }
            }
            (Then::Export(id), Answer::Paths(paths)) => {
                if let Some(path) = paths.first() {
                    let fasta =
                        path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["fasta", "fa", "fna"].contains(&e.to_lowercase().as_str()));
                    // The save panel has already asked before replacing a file that is there.
                    let params = json!({ "plasmid": id.as_str(), "path": path.display().to_string(), "format": if fasta { "fasta" } else { "genbank" }, "overwrite": true });
                    self.run("export_plasmid", params);
                }
            }
            (Then::OrderSheet(job), Answer::Paths(paths)) => {
                if let Some(path) = paths.first() {
                    // The save panel has already asked before replacing a file that is there.
                    self.run("save_order_sheet", json!({ "job": job, "file": path.display().to_string(), "overwrite": true }));
                }
            }
            (Then::Quit, Answer::Message(MessageResult::Ok)) => {
                self.quitting = true;
            }
            (Then::Delete(id), Answer::Message(MessageResult::Ok)) => {
                self.run("delete_plasmid", json!({ "plasmid": id.as_str(), "confirm": true }));
            }
            _ => {}
        }
    }

    /// Opens whatever `path` is: a project folder, any other folder (as a project read from its
    /// files), a plasmid inside a project, or a loose file.
    fn open_path(&mut self, path: &Path) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if path.is_dir() && !path.ancestors().any(Project::is_project) {
            self.open_project(&path);
            return;
        }
        if let Some(root) = path.ancestors().find(|a| Project::is_project(a)) {
            self.open_project(root);
            let inside = path.strip_prefix(root).unwrap_or(Path::new(""));
            if let Some(id) = self.listing.iter().find(|l| l.path == inside).map(|l| l.id.clone()) {
                self.open_construct(&id);
            }
            return;
        }
        if self.session.is_some() && path.is_file() {
            // A file dropped on an open project joins it, as a copy.
            if let Some(result) = self.run("import_plasmid", json!({ "file": path.display().to_string() }))
                && let Some(id) = result["id"].as_str().and_then(ConstructId::parse)
            {
                self.open_construct(&id);
            }
            return;
        }
        let read = std::fs::read(&path)
            .map_err(|e| format!("{} could not be opened: {e}", path.display()))
            .and_then(|bytes| formats::read(&bytes, &path.to_string_lossy()));
        match read {
            Ok(opened) => {
                self.loose = Some(opened.construct);
                self.revision += 1;
                self.problem = None;
            }
            Err(why) => self.problem = Some(why),
        }
    }

    /// Opens the project at `root` in Edit, every place where it was left there.
    fn open_project(&mut self, root: &Path) {
        if !self.save() {
            return;
        }
        // The project being left is remembered as it is, as leaving it for Projects does.
        self.remember_tabs();
        self.remember_modes();
        self.one_window();
        match Project::open(root) {
            Ok(project) => {
                // Every place starts again from this project's own memory: the editors Build
                // and Verify kept, the build open and the run open were the last project's.
                self.place = Place::Edit;
                self.shelves.clear();
                self.build.backbone_changed();
                self.verify.screen = verify::Screen::Front;
                self.ed.ask = None;
                self.ed.card = None;
                self.session = Some(Session::open(project, Who { actor: Actor::Human, source: "window".into(), session: None }));
                let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
                let shut_folders = self.prefs.as_ref().map(|store| store.get().projects.shut_folders_of(&root)).unwrap_or_default();
                self.nav.arrive(shut_folders);
                self.ed.tabs.clear();
                // Another project, or none: a split and the copies it shared are of this one.
                self.split = None;
                self.copies.clear();
                if let Err(e) = self.recents.opened(&root) {
                    self.notice = Some(format!("Bios could not add this folder to its list of projects: {e}"));
                }
                self.loose = None;
                self.opened = None;
                self.problem = None;
                self.refresh();
                self.restore_tabs(&root);
                self.restore_modes(&root);
            }
            Err(e) => self.problem = Some(e.to_string()),
        }
    }

    /// Reads the project again: what is in it, and the open construct if it has moved on.
    fn refresh(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let project = session.project();
        self.stamp = project.stamp();
        // What each plasmid's version was, to tell what an agent changed since; nothing when this is
        // another project than the one last read.
        let root = Some(project.root().to_path_buf());
        let before: std::collections::HashMap<ConstructId, u64> =
            if self.isle.root == root { self.listing.iter().map(|l| (l.id.clone(), l.version)).collect() } else { Default::default() };
        self.isle.root = root;
        match (project.list_with_constructs(), project.folders()) {
            (Ok(listing), Ok(folders)) => {
                self.rings.update(&listing);
                self.listing = listing.into_iter().map(|(listed, _)| listed).collect();
                self.folders = folders;
                self.deleted = project.deleted().unwrap_or_default();
                self.folder_kinds =
                    project.folder_metas().unwrap_or_default().into_iter().map(|(path, meta)| (label(&path.with_extension("")), meta.kind)).collect();
                self.shared_on = bios_sync::connection(project).ok().flatten().map(|c| c.server);
                // A job's page is read from the files, so a change to any of them is a change to
                // it: read it again, and a plan worked out from what it said before says so.
                self.build.project_changed();
                // WHAT MAKES A FOLDER A JOB IS THE TABLE IN IT, not a record, so the command is
                // what knows. A build Bios started does also carry a record — the method it was
                // started with, which an empty table cannot hold — and that record must not list
                // the folder a second time.
                if let Ok(jobs) = session.execute("list_jobs", &json!({})) {
                    for job in jobs["jobs"].as_array().into_iter().flatten() {
                        if let Some(folder) = job["job"].as_str().filter(|f| *f != ".") {
                            if let Some(known) = self.folder_kinds.iter_mut().find(|(f, _)| f == folder) {
                                known.1 = "job".to_string();
                            } else {
                                self.folder_kinds.push((folder.to_string(), "job".to_string()));
                            }
                        }
                    }
                }
            }
            (Err(e), _) | (_, Err(e)) => self.problem = Some(e.to_string()),
        }
        let here: Vec<ConstructId> = self.listing.iter().map(|l| l.id.clone()).collect();
        self.ed.tabs.retain(|id| here.contains(id));
        for editor in self.parked_editors() {
            editor.tabs.retain(|id| here.contains(id));
            editor.front = editor.front.take().filter(|id| here.contains(id));
        }
        self.prune_copies();
        // Reading can itself record something (a change made by another program), so the stamp
        // is taken again after it.
        if let Some(id) = self.opened.as_ref().map(|o| o.id.clone()) {
            if self.listing.iter().any(|l| l.id == id) {
                self.open_construct(&id);
            } else {
                self.opened = None;
                self.revision += 1;
            }
        }
        // The copies other editors show are read again too, so they show what was saved.
        let mut copies = std::mem::take(&mut self.copies);
        for opened in copies.values_mut() {
            if let Err(e) = self.reread(opened) {
                self.problem = Some(e);
            }
        }
        self.copies = copies;
        self.verify_refresh();
        if let Some(session) = &self.session {
            self.stamp = session.project().stamp();
        }
        self.searched.clear();
        self.island_agent_changes(&before);
    }

    fn open_construct(&mut self, id: &ConstructId) {
        let same = self.opened.as_ref().is_some_and(|o| o.id == *id);
        // What was typed into the plasmid being left is saved before another takes its place.
        if !same && !self.save() {
            return;
        }
        if same {
            if let Some(mut opened) = self.opened.take() {
                if let Err(e) = self.reread(&mut opened) {
                    self.problem = Some(e);
                }
                self.opened = Some(opened);
            }
            self.show_editing(None, false);
            return;
        }
        // Another editor showing this plasmid lends its working copy, so both show one.
        let Some(opened) = self.copies.remove(id).or_else(|| self.load_copy(id)) else {
            return;
        };
        self.let_go_of_opened();
        self.ed.cursor = rows::Cursor::default();
        self.ed.anchor = None;
        self.ed.ask = None;
        self.ed.card = None;
        self.edited = None;
        self.save_refused = false;
        self.revision += 1;
        if !self.ed.tabs.contains(&opened.id) {
            self.ed.tabs.push(opened.id.clone());
        }
        self.opened = Some(opened);
        self.show_editing(None, false);
    }

    /// A plasmid's working copy, read from the project as it is now.
    fn load_copy(&mut self, id: &ConstructId) -> Option<Opened> {
        let project = self.session.as_ref()?.project();
        match (project.read(id), project.history(id)) {
            (Ok(loaded), Ok(history)) => {
                let token = format!("{}:{}", loaded.version, loaded.sha);
                let editing = Editing::open(loaded.construct.clone());
                Some(Opened { id: loaded.id, token, construct: loaded.construct, history, lineage: self.lineage(id), editing })
            }
            (Err(e), _) | (_, Err(e)) => {
                self.problem = Some(e.to_string());
                None
            }
        }
    }

    /// What a plasmid was made from and what was made from it, as the Changes column names them.
    fn lineage(&self, id: &ConstructId) -> Lineage {
        let parent = self.listing.iter().find(|l| &l.id == id).and_then(|l| l.derived_from.as_ref());
        Lineage {
            made_from: parent
                .map(|p| self.listing.iter().find(|l| &l.id == p).map_or_else(|| "a plasmid no longer here".to_string(), |l| label(&l.path))),
            made_into: self.listing.iter().filter(|l| l.derived_from.as_ref() == Some(id)).map(|l| label(&l.path)).collect(),
        }
    }

    /// Reads a working copy's plasmid again, for its history and for a version someone else saved.
    fn reread(&self, opened: &mut Opened) -> Result<(), String> {
        let Some(session) = &self.session else {
            return Ok(());
        };
        let project = session.project();
        let loaded = project.read(&opened.id).map_err(|e| e.to_string())?;
        opened.history = project.history(&opened.id).map_err(|e| e.to_string())?;
        opened.lineage = self.lineage(&opened.id);
        // The project moved on without this window. With nothing unsaved here its version is
        // taken. With something unsaved both are kept apart: the save names the version it was
        // made on, is refused, and says so.
        let token = format!("{}:{}", loaded.version, loaded.sha);
        if opened.token != token && opened.editing.dirty_since().is_none() {
            opened.editing.replaced(loaded.construct);
            opened.token = token;
        }
        Ok(())
    }

    /// Copies a plasmid under a free name ("… copy", "… copy 2"), and opens the copy.
    fn duplicate(&mut self, id: &ConstructId) {
        let Some(name) = self.listing.iter().find(|l| l.id == *id).map(|l| l.name.clone()) else {
            return;
        };
        let taken = |candidate: &str| self.listing.iter().any(|l| l.name.eq_ignore_ascii_case(candidate));
        let copy = std::iter::once(format!("{name} copy")).chain((2..100).map(|n| format!("{name} copy {n}"))).find(|c| !taken(c));
        if let Some(result) = self.run("duplicate_plasmid", json!({ "plasmid": id.as_str(), "name": copy }))
            && let Some(made) = result["id"].as_str().and_then(ConstructId::parse)
        {
            self.open_construct(&made);
        }
    }

    /// A new plasmid, as the web's New plasmid makes one: "Untitled construct" (or the next free
    /// "Untitled construct 2"), from the web's own starting bases with no features, opened.
    fn new_plasmid(&mut self, folder: &str) {
        const NAME: &str = "Untitled construct";
        let taken = |candidate: &str| self.listing.iter().any(|l| l.name.eq_ignore_ascii_case(candidate));
        let Some(name) = std::iter::once(NAME.to_string()).chain((2..1000).map(|n| format!("{NAME} {n}"))).find(|c| !taken(c)) else {
            return;
        };
        let params = json!({ "name": name, "sequence": include_str!("untitled.seq").trim(), "circular": true, "folder": folder });
        if let Some(result) = self.run("create_plasmid", params)
            && let Some(made) = result["id"].as_str().and_then(ConstructId::parse)
        {
            self.open_construct(&made);
        }
    }

    /// Does what was asked for in the sidebar's list, through the commands.
    /// What "put this into the plasmid in front" would do, said in full: the parent it would open
    /// and the place it would open at. `None` when nothing is in front, or when there is nowhere
    /// chosen in it — a build has to say where, and a guess here is a guess about money.
    fn build_into_says(&self) -> Option<String> {
        let opened = self.opened.as_ref()?;
        let name = &opened.construct.name;
        Some(format!("Put into {name} at {}", self.build_into_place()?))
    }

    /// Where the caret or the selection in the plasmid in front says to open it, written the way
    /// a build's table writes it: a selection is the stretch that leaves, a caret is a point
    /// between two bases. A caret before the first base is the point after the last, which is
    /// the same place on a ring and the only way to write it.
    fn build_into_place(&self) -> Option<String> {
        let opened = self.opened.as_ref()?;
        let len = opened.construct.sequence.len();
        if let Some((from, to)) = self.ed.cursor.selection {
            return Some(format!("{}..{}", from + 1, to + 1));
        }
        let caret = self.ed.cursor.caret?;
        Some(if caret == 0 { format!("{len}|1") } else { format!("{caret}|{}", caret + 1) })
    }

    /// Puts `id` into the plasmid in front, where the caret or the selection says: a build named
    /// after the parent, made if it is not there, with one line added to it. Then the window goes
    /// and stands in front of that build, which is the half of the hop a person can see.
    fn build_into(&mut self, id: &ConstructId) {
        let (Some(parent), Some(place)) = (self.opened.as_ref().map(|o| o.id.clone()), self.build_into_place()) else {
            self.problem = Some("Open the plasmid this goes into first, and put the caret where it belongs.".to_string());
            return;
        };
        let Some(parent_path) = self.listing.iter().find(|l| l.id == parent).map(|l| label(&l.path)) else {
            return;
        };
        let Some(insert_path) = self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)) else {
            return;
        };
        // One build per parent, so putting a second thing into the same plasmid joins the first
        // rather than starting a folder of its own: that table IS the panel of variants.
        // THE BUILD IS STARTED WITH WHAT THIS HOP ALREADY KNOWS: the plasmid in front and the
        // place in it. So a second thing into the same opening is one name, here and for an agent.
        let Some(folder) = self.build_for(&parent_path, Some(&place)) else {
            return;
        };
        let Some(added) = self.run("add_build_line", json!({ "job": folder, "parent": parent_path, "where": place, "insert": insert_path })) else {
            return;
        };
        self.go_to_place(Place::Build);
        self.build.show_job(&folder);
        // No notice: the page it lands on IS the answer - the build, its parent, its insert and
        // where it opens - and the bar that would say so is drawn across the foot, over the Run
        // button it would be telling them to press.
        let _ = &added;
    }

    /// The build that opens this parent, made if there is none, and what it is called.
    ///
    /// ONE BUILD PER PARENT. Putting a second thing into the same plasmid joins the first rather
    /// than starting a folder of its own, because that table IS the panel of variants — and a
    /// person who has to remember which of four folders holds which variant has lost the plot.
    fn build_for(&mut self, parent_path: &str, place: Option<&str>) -> Option<String> {
        let name = parent_path.rsplit('/').next().unwrap_or(parent_path);
        let folder = format!("{name} builds");
        if self.folder_kinds.iter().any(|(f, kind)| *f == folder && kind == "job") {
            return Some(folder);
        }
        let mut args = json!({ "folder": folder, "parent": parent_path });
        if let (Some(place), Some(map)) = (place, args.as_object_mut()) {
            map.insert("where".into(), json!(place));
        }
        self.run("create_build", args).map(|_| folder)
    }

    /// NEW BUILD ASKS WHAT IT OPENS. A build is one parent opened one way, so the first thing it
    /// needs is the parent — and the Build place lists builds, not plasmids, so there is nothing
    /// standing in front of you to assume. Where it opens comes afterwards, off the caret in the
    /// parent itself, because a guess there is a guess about money.
    fn start_build_on(&mut self, id: &ConstructId) {
        let Some(parent_path) = self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)) else {
            return;
        };
        let Some(folder) = self.build_for(&parent_path, None) else {
            return;
        };
        self.go_to_place(Place::Build);
        self.build.show_job(&folder);
        // The parent stands beside its own page, which is where the caret that says how it opens
        // has to go, and what the page draws the build upon.
        self.open_construct(id);
    }

    /// One more thing into the build whose page is open, at the opening the build already has.
    fn put_in_open_build(&mut self, id: &ConstructId) {
        let (Some(job), Some(insert_path)) =
            (self.build.job_open().map(str::to_string), self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)))
        else {
            return;
        };
        if self.run("add_build_line", json!({ "job": job, "insert": insert_path })).is_some() {
            self.build.show_job(&job);
        }
    }

    fn nav_chose(&mut self, chosen: session_nav::Chosen) {
        use session_nav::Chosen;
        match chosen {
            // A plasmid row always lands in Edit, wherever it lives (SessionNav.tsx, `land`).
            Chosen::Open { id, span } => {
                self.go_to_place(Place::Edit);
                self.go_to(&id, span);
            }
            Chosen::ShowFolder(folder) => {
                self.go_to_place(Place::Build);
                let job = self.folder_kinds.iter().any(|(f, kind)| *f == folder && kind == "job");
                if job {
                    self.build.show_job(&folder);
                } else {
                    self.build.show_folder(&folder);
                }
            }
            Chosen::BuildInto(id) => self.build_into(&id),
            // A BUILD STARTS BY SAYING WHAT IT OPENS. This used to land on the console, which
            // builds into "the plasmid in front" — and in a place whose column lists builds
            // there is no plasmid in front and no way to open one, so it told you to do
            // something you could not do from where you were standing.
            Chosen::NewBuild => {
                self.go_to_place(Place::Build);
                self.quick_open = Some(bios_ui::quick_open::QuickOpen::asking(bios_ui::quick_open::Purpose::BuildFrom));
            }
            Chosen::Restore(id) => self.bring_back(&id),
            Chosen::Import => self.command(menus::IMPORT),
            Chosen::NewPlasmid => self.new_plasmid(""),
            Chosen::NewPlasmidIn(folder) => self.new_plasmid(&folder),
            Chosen::NewFolder(folder) => {
                self.run("create_folder", json!({ "folder": folder }));
            }
            Chosen::RenameFolder { from, to } => {
                self.run("rename_folder", json!({ "from": from, "to": to }));
            }
            Chosen::Rename { id, name } => {
                self.run("rename_plasmid", json!({ "plasmid": id.as_str(), "new_name": name }));
            }
            Chosen::Duplicate(id) => self.duplicate(&id),
            Chosen::Download(id) => {
                let name = self.listing.iter().find(|l| l.id == id).map(|l| l.name.clone()).unwrap_or_default();
                self.ask(FileDialog::save().title("Export").file_name(format!("{name}.gb")), Then::Export(id));
            }
            Chosen::MoveTo { id, folder } => {
                let here = self.listing.iter().find(|l| l.id == id).and_then(|l| l.path.parent()).map(label).unwrap_or_default();
                if here != folder {
                    self.run("move_plasmid", json!({ "plasmid": id.as_str(), "folder": folder }));
                }
            }
            // The row asked first, in place: this is the person's yes.
            Chosen::Delete(id) => {
                self.run("delete_plasmid", json!({ "plasmid": id.as_str(), "confirm": true }));
            }
            Chosen::Width { width, done } => {
                self.panel_width = app_layout::clamp_nav(width);
                if done {
                    self.remember_arrangement();
                }
            }
            Chosen::ShutFolders(shut) => {
                let root = self.session.as_ref().map(|s| s.project().root().to_path_buf());
                if let (Some(store), Some(root)) = (&mut self.prefs, root) {
                    store.update(|prefs| prefs.projects.remember_shut_folders(&root, shut));
                }
            }
        }
    }

    /// The sidebar: its head (the toggle and the project's name), the place's own list, its foot
    /// (the place's own actions), then its divider and drag edge.
    fn sidebar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        sidebar::ground(ui, rect);
        let project = self.session.as_ref().map(|s| s.project().name().to_string()).unwrap_or_default();
        // Each place's own actions, at the sidebar's foot: Edit makes plasmids and folders, Build
        // makes builds, Verify makes runs. A new plasmid in the Build place would land in a list
        // that holds no plasmids of its own. The way out to all projects is the dock's, and
        // Search is the island's (the v1 redesign, 2026-12-10).
        use bios_ui::lucide;
        let act = |glyph, label| sidebar::Act { glyph, label, active: false };
        let foot: Vec<sidebar::Act<'_>> = match self.place {
            Place::Verify => vec![act(lucide::PLUS, "Verify a new run")],
            Place::Build => vec![act(lucide::PLUS, "New build")],
            Place::Edit => {
                vec![act(lucide::PLUS, "New"), sidebar::Act { glyph: lucide::TRASH_2, label: "Recently deleted", active: self.nav.showing_deleted() }]
            }
        };
        let projects = self.menu_projects();
        let recents: Vec<sidebar::Recent<'_>> = projects.iter().map(|(_, name, current)| sidebar::Recent { name, current: *current }).collect();
        let (body, pressed) = sidebar::head(ui, rect, &sidebar::Head { project: &project, recents: &recents, foot: &foot }, &mut self.head);
        let mut chosen = Vec::new();
        if self.place == Place::Verify {
            self.verify_panel(ui, body);
        } else if self.place == Place::Build {
            self.build_nav_panel(ui, body);
        } else if self.session.is_some() {
            let build_into = self.build_into_says();
            let model = session_nav::Model {
                folders: &self.folders,
                listing: &self.listing,
                open: self.opened.as_ref().map(|o| &o.id),
                found: self.found.as_deref(),
                focus_search: std::mem::take(&mut self.focus_search),
                deleted: &self.deleted,
                folder_kinds: &self.folder_kinds,
                build_into: build_into.as_deref(),
                building: self.place == Place::Build,
                rings: Some(&self.rings),
            };
            chosen = self.nav.show(ui, body, &model, &mut self.query);
        }
        if let Some((width, done)) = sidebar::edge(ui, rect) {
            chosen.push(session_nav::Chosen::Width { width, done });
        }
        for chosen in chosen {
            self.nav_chose(chosen);
        }
        match pressed {
            Some(sidebar::Pressed::TogglePanel) => self.command(menus::TOGGLE_PANEL),
            Some(sidebar::Pressed::Act(i, row)) => match (self.place, i) {
                (Place::Verify, _) => self.verify.screen = verify::Screen::Front,
                (Place::Build, _) => self.nav_chose(session_nav::Chosen::NewBuild),
                (Place::Edit, 0) => self.nav.open_new_menu(row),
                (Place::Edit, _) => self.nav.toggle_deleted(),
            },
            Some(pressed) => self.name_pressed(pressed, &projects),
            None => {}
        }
    }

    /// Brings a deleted plasmid back to where it was, and opens it.
    fn bring_back(&mut self, id: &ConstructId) {
        if self.run("restore_plasmid", json!({ "plasmid": id.as_str() })).is_some() {
            self.open_construct(id);
        }
    }

    /// Opens a plasmid and, when a place in it is named, selects those bases and brings them
    /// into view: what choosing a search hit does.
    fn go_to(&mut self, id: &ConstructId, span: Option<(usize, usize)>) {
        self.open_construct(id);
        if let (Some((start, end)), Some(opened)) = (span, self.opened.as_mut().filter(|o| o.id == *id)) {
            opened.editing.select(start, end);
            self.ed.anchor = None;
            self.show_editing(None, true);
        }
    }

    /// Makes what is drawn agree with the editing state: the working copy, and the place in it.
    /// `now` restarts the caret's blink; `reveal` brings the caret's row into view.
    fn show_editing(&mut self, now: Option<f64>, reveal: bool) {
        let Some(opened) = self.opened.as_mut() else {
            return;
        };
        if let Some(working) = opened.editing.construct().filter(|working| **working != opened.construct) {
            opened.construct = working.clone();
            self.revision += 1;
            // A card is about one feature. When that feature is gone or is another one now, the
            // card has nothing true to say.
            let still = |card: &FeatureCard| opened.construct.features.get(card.feature).is_some_and(|f| f.name == card.was.name);
            if !self.ed.card.as_ref().is_some_and(still) {
                self.ed.card = None;
            }
        }
        let (caret, selection) = (opened.editing.caret(), opened.editing.selection());
        if caret != self.ed.cursor.caret || selection != self.ed.cursor.selection {
            let last = opened.construct.len().saturating_sub(1);
            let reveal = reveal.then(|| opened.editing.cursor().min(last));
            self.ed.cursor = rows::Cursor { caret, selection, moved: now, reveal };
            // A note about the last copy has been read once the person has moved on.
            self.notice = None;
        }
    }

    /// Does something to the plasmid being edited, then shows it. An edit that changed the bases
    /// starts the wait for the save; one that was refused says why.
    fn edit(&mut self, change: impl FnOnce(&mut Editing) -> Result<bool, String>) {
        let Some(opened) = self.opened.as_mut() else {
            return;
        };
        match change(&mut opened.editing) {
            Ok(true) => {
                self.edited = Some(Instant::now());
                self.save_refused = false;
                self.problem = None;
                self.ed.card = None;
            }
            Ok(false) => {}
            Err(why) => self.problem = Some(why),
        }
        self.show_editing(Some(self.started.elapsed().as_secs_f64()), true);
    }

    /// Copies the selection, as it is or reverse-complemented: its bases go to the clipboard, and
    /// the features and primers on them are kept here for a paste of those same bases.
    fn copy(&mut self, reverse: bool) {
        let Some((fragment, notice)) = self.opened.as_ref().and_then(|o| o.editing.copy_fragment(reverse)) else {
            return;
        };
        self.to_clipboard = Some(fragment.sequence.clone());
        self.copied = Some(fragment);
        self.notice = notice;
    }

    /// Saves what was changed by hand, as one entry in the history. True when nothing is left
    /// unsaved, which is what anything that is about to read or change the project needs first.
    fn save(&mut self) -> bool {
        // The copy in front, and any other editor's or window's: typing can happen in a window
        // that is not the one in front.
        let mut opened = self.opened.take();
        let mut wrote = false;
        let mut done = opened.as_mut().is_none_or(|o| self.write_copy(o, &mut wrote));
        self.opened = opened;
        let dirty: Vec<ConstructId> = self.copies.iter().filter(|(_, o)| o.editing.dirty_since().is_some()).map(|(id, _)| id.clone()).collect();
        for id in dirty {
            if let Some(mut copy) = self.copies.remove(&id) {
                done &= self.write_copy(&mut copy, &mut wrote);
                self.copies.insert(id, copy);
            }
        }
        if done {
            self.edited = None;
        }
        if wrote {
            self.refresh();
        }
        done
    }

    /// Writes one working copy's unsaved changes, as one entry in its history. True when nothing
    /// of it is left unsaved; `wrote` is set when something was written.
    fn write_copy(&mut self, opened: &mut Opened, wrote: &mut bool) -> bool {
        let Some(session) = &self.session else {
            return true;
        };
        let (true, Some(working)) = (opened.editing.dirty_since().is_some(), opened.editing.construct()) else {
            return true;
        };
        let text = match genbank_write::write(working) {
            Ok(text) => text,
            Err(e) => {
                self.problem = Some(format!("Not saved: {e}"));
                self.save_refused = true;
                return false;
            }
        };
        let params = json!({ "plasmid": opened.id.as_str(), "version": opened.token, "genbank": text, "summary": opened.editing.summary() });
        let saved = session.execute("write_plasmid", &params).and_then(|_| Ok(session.project().read(&opened.id)?));
        match saved {
            Ok(loaded) => {
                opened.token = format!("{}:{}", loaded.version, loaded.sha);
                opened.editing.saved(loaded.construct);
                self.problem = None;
                *wrote = true;
                true
            }
            Err(failure) => {
                self.problem = Some(failure.0);
                self.save_refused = true;
                false
            }
        }
    }

    /// Lets go of what was changed by hand and not saved, and shows the plasmid as the project has it.
    fn revert(&mut self, id: &ConstructId) {
        let Some(loaded) = self.session.as_ref().and_then(|s| s.project().read(id).ok()) else {
            return;
        };
        if let Some(opened) = self.opened.as_mut().filter(|o| o.id == *id) {
            opened.token = format!("{}:{}", loaded.version, loaded.sha);
            opened.editing.replaced(loaded.construct);
        }
        self.edited = None;
        self.save_refused = false;
        self.problem = None;
        self.show_editing(None, false);
    }

    /// Saves once the person has stopped editing for a moment.
    fn autosave(&mut self, ctx: &egui::Context) {
        let Some(edited) = self.edited.filter(|_| !self.save_refused) else {
            return;
        };
        match AUTOSAVE.checked_sub(edited.elapsed()) {
            Some(wait) if !wait.is_zero() => ctx.request_repaint_after(wait),
            _ => {
                self.save();
            }
        }
    }

    /// What the keyboard did to the open plasmid this frame. A text field that has the keys
    /// keeps them.
    fn keys(&mut self, ctx: &egui::Context) {
        if self.opened.is_none()
            || self.place != Place::Edit
            || self.ed.ask.is_some()
            || self.prompt.is_some()
            || self.reports.is_open()
            || self.signups.is_open()
            || self.connecting.is_open()
            || self.settings.is_some()
            || self.quick_open.is_some()
            || self.docs.is_some()
            || ctx.egui_wants_keyboard_input()
            || self.dialogs.as_ref().is_some_and(Dialogs::is_open)
        {
            return;
        }
        let per_row = self.ed.plan.as_ref().map_or(0, rows::Plan::bps_per_row);
        for event in ctx.input(|i| i.events.clone()) {
            match event {
                egui::Event::Text(text) => self.edit(|editing| editing.type_text(&text)),
                egui::Event::Paste(text) => {
                    let copied = self.copied.take();
                    self.edit(|editing| editing.paste_with(&text, copied.as_ref()));
                    self.copied = copied;
                }
                egui::Event::Copy => self.copy(false),
                egui::Event::Cut => {
                    self.copy(false);
                    self.edit(|editing| Ok(editing.cut()?.is_some()));
                }
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    let moved = match key {
                        egui::Key::ArrowLeft => Some(MoveKey::ArrowLeft),
                        egui::Key::ArrowRight => Some(MoveKey::ArrowRight),
                        egui::Key::ArrowUp => Some(MoveKey::ArrowUp),
                        egui::Key::ArrowDown => Some(MoveKey::ArrowDown),
                        egui::Key::Home => Some(MoveKey::Home),
                        egui::Key::End => Some(MoveKey::End),
                        _ => None,
                    };
                    match (key, moved) {
                        (_, Some(step)) if !modifiers.command => self.edit(|editing| {
                            editing.step(step, modifiers.shift, per_row);
                            Ok(false)
                        }),
                        (egui::Key::Backspace, _) => self.edit(|editing| editing.delete(Direction::Back)),
                        (egui::Key::Delete, _) => self.edit(|editing| editing.delete(Direction::Forward)),
                        (egui::Key::A, _) if modifiers.command => self.edit(|editing| {
                            editing.select_all();
                            Ok(false)
                        }),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// The selection's bases, 5' to 3' the way a primer on `forward` would read them.
    fn selection_oligo(&self, forward: bool) -> Option<String> {
        self.opened.as_ref().and_then(|o| o.editing.copy_fragment(!forward)).map(|(fragment, _)| fragment.sequence)
    }

    /// Makes the feature or primer the sheet describes, on the selection it was opened for.
    fn land(&mut self, ask: &Ask) {
        // The command names the version it is made on, so what was typed is saved first.
        if !self.save() {
            return;
        }
        let Some(opened) = &self.opened else {
            return;
        };
        let (id, token) = (opened.id.clone(), opened.token.clone());
        let oligo = ask.oligo();
        let mut params = json!({ "plasmid": id.as_str(), "version": token, "name": ask.name() });
        let command = match ask.what {
            ask::What::Primer => "add_primer",
            ask::What::Feature => {
                params["type"] = json!(ask.genbank_type());
                side::said_about(ask, &mut params);
                "add_feature"
            }
        };
        // The selection is the footprint. A primer's oligo rides along with it, so bases that do
        // not pair are kept: a 5' tail beyond the footprint, a change on one of its columns.
        let landed = match (self.ed.cursor.selection, ask.what) {
            (Some((start, end)), _) => {
                params["start"] = json!(start + 1);
                params["end"] = json!(end + 1);
                params["strand"] = json!(if ask.forward { "forward" } else { "reverse" });
                if ask.what == ask::What::Primer && !oligo.is_empty() {
                    params["sequence"] = json!(oligo);
                }
                Some(end)
            }
            // A primer given its oligo and nothing else says where it goes itself.
            (None, ask::What::Primer) if !oligo.is_empty() => {
                params["sequence"] = json!(oligo);
                None
            }
            (None, _) => return,
        };
        if self.run(command, params).is_some() {
            // The selection gives way to a caret at the footprint's end, so the new annotation is
            // what is left on screen (`SelectionReadout.tsx` `finish`: `collapseSelectionTo(sel.end)`).
            if let Some(end) = landed {
                if let Some(opened) = self.opened.as_mut() {
                    opened.editing.put_caret(end);
                }
                self.ed.anchor = Some(end);
            }
            self.show_editing(None, false);
        }
    }

    /// What was searched for, when `start..=end` is one of the live search's close places: where it
    /// sits, which way it reads, and its bases 5' to 3' as typed, so a primer made there keeps
    /// them, the bases that differ included.
    fn searched_oligo(&self, start: usize, end: usize) -> Option<Searched> {
        let (bar, matches, _) = self.ed.find.as_ref()?;
        let bases = bios_ui::island::as_bases(&bar.query)?;
        let m = matches.iter().find(|m| (m.start, m.end) == (start, end) && m.differences > 0)?;
        let n = self.opened.as_ref()?.construct.len().max(1);
        (((end + n - start) % n) + 1 == bases.len()).then_some(Searched { forward: m.forward, bases })
    }

    /// Puts the caret in a gap, or selects the bases between two gaps.
    fn point(&mut self, anchor: usize, gap: usize, now: f64) {
        if let Some(opened) = self.opened.as_mut() {
            opened.editing.point(anchor, gap);
        }
        self.ed.anchor = Some(anchor);
        self.show_editing(Some(now), false);
    }

    /// Brings in what others saved on the server and sends what was saved here.
    fn sync(&mut self) {
        if let Some(result) = self.run("sync_project", json!({})) {
            self.told(&result);
        }
    }

    /// Shows what a sync said, and remembers which plasmids wait for a decision.
    fn told(&mut self, report: &Value) {
        let waiting: Vec<&str> = report["conflicts"].as_array().into_iter().flatten().filter_map(|c| c["plasmid"].as_str()).collect();
        self.conflicts = self.listing.iter().filter(|l| waiting.contains(&l.name.as_str())).map(|l| l.id.clone()).collect();
        let said: Vec<&str> = report["said"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let shown = match said.as_slice() {
            [] => None,
            [one] => Some((*one).to_string()),
            [first, rest @ ..] => Some(format!("{first} (and {} more)", rest.len())),
        };
        // A conflict is something to act on, so it is said the way a problem is.
        if self.conflicts.is_empty() {
            self.notice = shown;
        } else {
            self.problem = shown;
        }
    }

    /// Does what a line of text was asked for, through the commands.
    fn asked(&mut self, what: &Asked, text: &str) {
        match what {
            Asked::NewFolder => {
                self.run("create_folder", json!({ "folder": text }));
            }
            Asked::Rename(id) => {
                self.run("rename_plasmid", json!({ "plasmid": id.as_str(), "new_name": text }));
            }
            Asked::MoveTo(id) => {
                self.run("move_plasmid", json!({ "plasmid": id.as_str(), "folder": text }));
            }
            Asked::ShareAs => {
                if let Some(result) = self.run("share_project", json!({ "title": text })) {
                    self.told(&result["report"]);
                }
            }
            Asked::Join => {
                if let Some(result) = self.run("join_shared_project", json!({ "project": text })) {
                    self.told(&result["report"]);
                }
            }
            Asked::Optimise(start, end) => self.optimise(*start, *end, text),
        }
    }

    /// A press or a drag on the map. A drag round the ring keeps counting past the origin, so it
    /// selects through it; a shift-press extends the short way round.
    fn map_gesture(&mut self, gesture: map::MapGesture, now: f64) {
        // The feature panel stays open while the person works elsewhere, as in the web app; only
        // a press on another feature re-points it.
        self.ed.ask = None;
        let Some(opened) = self.opened.as_mut() else {
            return;
        };
        let length = i64::try_from(opened.construct.len()).unwrap_or(i64::MAX);
        let base = |position: i64| usize::try_from(position).unwrap_or(0);
        let apply = |editing: &mut Editing, picked: DragSelection| match picked {
            DragSelection::Caret(gap) => editing.put_caret(base(gap)),
            DragSelection::Range { start, end, finished_at } => editing.select_from(base(start), base(end), finished_at == FinishedAt::Start),
        };
        let mut clicked = None;
        match gesture {
            map::MapGesture::Press { gap, shift: false } => {
                self.ed.map_anchor = i64::try_from(gap).unwrap_or(0);
                self.ed.map_turn = 0;
                opened.editing.put_caret(gap);
            }
            map::MapGesture::Press { gap, shift: true } => {
                let gap = i64::try_from(gap).unwrap_or(0);
                let anchor = opened.editing.anchor().and_then(|a| i64::try_from(a).ok()).unwrap_or(gap);
                let to = if opened.construct.circular { hit::ring_extend_to(anchor, gap, length) } else { gap };
                self.ed.map_anchor = anchor;
                self.ed.map_turn = to - gap;
                apply(&mut opened.editing, drag_selection(anchor, to, length));
            }
            map::MapGesture::Drag { gap } => {
                apply(&mut opened.editing, drag_selection(self.ed.map_anchor, gap.saturating_add(self.ed.map_turn), length))
            }
            map::MapGesture::Feature { start, end } => {
                opened.editing.select(start, end);
                clicked = opened.construct.features.iter().position(|f| f.start == start && f.end == end);
            }
        }
        self.ed.anchor = None;
        self.show_editing(Some(now), true);
        if let Some(feature) = clicked {
            self.open_card(feature);
        }
    }

    fn gesture(&mut self, gesture: rows::Gesture, now: f64) {
        self.ed.ask = None;
        match gesture {
            // A shift-click extends from the end the last gesture did not finish on, as a text
            // editor does: the anchor stays put however many times you shift-click.
            rows::Gesture::Press { gap, shift: true } => {
                let anchor = self.opened.as_ref().and_then(|o| o.editing.anchor()).unwrap_or(gap);
                self.point(anchor, gap, now);
            }
            rows::Gesture::Press { gap, shift: false } => self.point(gap, gap, now),
            // A drag belongs to the press that began it; one that began on a bar selects nothing more.
            rows::Gesture::Drag { gap } => {
                if self.drag_primer(gap) {
                } else if let Some(anchor) = self.ed.anchor {
                    self.point(anchor, gap, now);
                }
            }
            rows::Gesture::PrimerEnd { feature, start } => self.begin_primer_drag(feature, start),
            rows::Gesture::Span { feature, start, end } => {
                if let Some(opened) = self.opened.as_mut() {
                    opened.editing.select(start, end);
                }
                self.ed.anchor = None;
                self.show_editing(Some(now), false);
                self.open_card(feature);
            }
            // The pane's: it hands the rows back to the map (`work`).
            rows::Gesture::ZoomedOut { .. } => {}
        }
    }

    /// Runs an engine command as the person at the window, then shows what it did.
    fn run(&mut self, command: &str, params: Value) -> Option<Value> {
        // A command works on what the project holds, so what was typed is saved before it runs.
        if !self.save() {
            return None;
        }
        let named =
            params["plasmid"].as_str().and_then(ConstructId::parse).and_then(|id| self.listing.iter().find(|l| l.id == id)).map(|l| l.name.clone());
        let result = self.session.as_ref()?.execute(command, &params);
        match result {
            Ok(value) => {
                self.problem = None;
                self.refresh();
                self.island_after(command, &params, named);
                Some(value)
            }
            Err(failure) => {
                self.problem = Some(failure.0);
                None
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if self.polled.elapsed() >= POLL {
            self.polled = Instant::now();
            self.take_show(ctx);
            if self.session.as_ref().is_some_and(|s| s.project().stamp() != self.stamp) {
                self.refresh();
            }
        }
        // Kept awake on every screen, so a request to show something is met within a moment.
        if self.session.is_some() || self.recents.file().is_some() {
            ctx.request_repaint_after(POLL);
        }
    }

    fn search(&mut self) {
        if self.query == self.searched {
            return;
        }
        self.searched = self.query.clone();
        self.found = self.found_for(&self.query.clone());
    }

    /// What the project-wide search finds for `query`: plasmids, features and bases, each with
    /// where it is. `None` for a query under two letters or no project.
    fn found_for(&self, query: &str) -> Option<Vec<session_nav::Found>> {
        let query = query.trim().to_string();
        if query.chars().count() < 2 {
            return None;
        }
        let Some(Ok(result)) = self.session.as_ref().map(|s| s.execute("search_project", &json!({ "query": query }))) else {
            return None;
        };
        let id_of = |path: &Value| self.listing.iter().find(|l| Some(label(&l.path).as_str()) == path.as_str()).map(|l| l.id.clone());
        let rows = |kind: &str| result[kind]["rows"].as_array().cloned().unwrap_or_default();
        // A hit's place, from the command's 1-based positions.
        let span = |row: &Value| {
            let at = |key: &str| row[key].as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
            Some((at("start")?, at("end")?))
        };
        let mut found = Vec::new();
        for row in rows("plasmids") {
            if let Some(id) = id_of(&row["path"]) {
                found.push(session_nav::Found {
                    id,
                    span: None,
                    title: row["name"].as_str().unwrap_or_default().to_string(),
                    detail: format!("plasmid · {}", row["path"].as_str().unwrap_or_default()),
                });
            }
        }
        for row in rows("features") {
            if let Some(id) = id_of(&row["plasmid"]) {
                let detail = format!(
                    "{} in {}, {}..{}",
                    row["type"].as_str().unwrap_or("feature"),
                    row["plasmid"].as_str().unwrap_or_default(),
                    row["start"],
                    row["end"]
                );
                found.push(session_nav::Found { id, span: span(&row), title: row["feature"].as_str().unwrap_or_default().to_string(), detail });
            }
        }
        for row in rows("sequence") {
            if let Some(id) = id_of(&row["plasmid"]) {
                let detail = format!("these bases, {}..{}, {} strand", row["start"], row["end"], row["strand"].as_str().unwrap_or_default());
                found.push(session_nav::Found { id, span: span(&row), title: row["plasmid"].as_str().unwrap_or_default().to_string(), detail });
            }
        }
        Some(found)
    }

    /// One editor's map and rows. `focused` is false for the other side of a split, which draws
    /// what it shows but leaves what floats over a plasmid (the pill, cards, menus, Find) to the
    /// side being worked on.
    pub(crate) fn work(&mut self, ui: &mut egui::Ui, rect: Rect, focused: bool) {
        ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
        let Some(c) = self.opened.as_ref().map(|o| &o.construct).or(self.loose.as_ref()) else {
            if self.session.is_some() {
                let hint = "Choose a plasmid on the left, or drop a sequence file here to add it";
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, hint, theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted);
                return;
            }
            self.projects_page(ui, rect);
            return;
        };
        // The map and the rows lay out in what the side panel and the Find bar leave them, instead
        // of running on under the one and the other: the panel covered the ends of the rows, cut
        // mid-base, and the bar the top of the map.
        let pane_rect = rect;
        let rect = content_rect(rect, self.ed.pane.side.is_some());
        // What the layers let the map and the rows draw of it.
        let drawn = pane::drawn(c, self.ed.pane.layers);
        let c = drawn.as_ref();
        // The editor pane's column: the map, the split handle, the rows, the navigator seam.
        let key = self.opened.as_ref().map_or_else(|| "loose".to_string(), |o| o.id.as_str().to_string());
        // Two editors on one plasmid scroll and zoom its rows apart.
        let rows_key = self.ed.rows_key(&key);
        let length = i64::try_from(c.len()).unwrap_or(i64::MAX);
        self.ed.pane.keep_strip();
        let mut layout = bios_layout::pane::pane_layout(f64::from(rect.height()), self.ed.pane.focus, self.ed.pane.map_frac, length > 0);
        // With the map alone, it and the navigator end above the island and the dock, not only
        // above the room the old tool row kept: the island stood over the navigator.
        if self.ed.pane.focus == bios_layout::pane::Focus::Map {
            let lift = (f64::from(island_clearance()) - bios_layout::pane::tools_shadow()).max(0.0);
            let lifted = bios_layout::pane::pane_layout(f64::from(rect.height()) - lift, self.ed.pane.focus, self.ed.pane.map_frac, length > 0);
            layout.map = lifted.map;
            layout.seam = lifted.seam;
            layout.handle = lifted.handle;
        }
        let sites = self.ed.pane.sites(self.revision, c).to_vec();
        let mut view = *self.ed.pane.view(&key, c);
        let map_band = layout.map.map(|b| pane::band_rect(rect, b));
        // A ring too short to read is drawn as a line until there is room for it again.
        if let Some(band) = map_band {
            view.fit_to(band.height());
        }
        // The corner label is placed from the map's top left, which is the pane's in every view.
        // With no map it has the band the rows leave clear over them, which used to stand empty.
        let title_band = layout.rows.map_or(0.0, |b| b.top) as f32;
        let map_rect = map_band.unwrap_or(Rect::from_min_size(rect.min, vec2(rect.width(), title_band)));
        let rows_rect = layout.rows.map(|b| pane::band_rect(rect, b)).unwrap_or(map_rect);

        let on_map = map::MapCursor { caret: self.ed.cursor.caret, selection: self.ed.cursor.selection };
        // A hand on the map: a wheel over it or a press on it (`onWheelCapture`, `onPointerDownCapture`).
        if let Some(band) = map_band
            && ui.input(|i| {
                i.pointer.hover_pos().is_some_and(|at| band.contains(at))
                    && (i.smooth_scroll_delta != egui::Vec2::ZERO || i.zoom_delta() != 1.0 || i.pointer.any_pressed())
            })
        {
            self.ed.pane.map_hand = ui.input(|i| i.time);
        }
        let revision = self.revision;
        // A picture is taken with the caret held steady, so that it is in it.
        let cursor = rows::Cursor { moved: self.ed.cursor.moved.filter(|_| self.shot.is_none() && !self.shooting), ..self.ed.cursor };
        // Brought into view once; after that the person scrolls where they like.
        self.ed.cursor.reveal = None;
        self.ed.oligos.refresh(self.opened.as_ref().map(|o| &o.id), c, revision);
        let lit = rows::lit_feature(ui.ctx());
        // The map's pane: the map, or past the letters in the split, the strip.
        // The island's live search is marked on the map and the navigator in the selection's blue,
        // and rides the primer lane as an oligo would (Max, 2026-12-11: "it used to show a primer
        // where it showed direction"): an arrow over each place with the searched bases 5'→3',
        // Close's fits with the bases that differ marked, Exact's places in the found colours.
        let (found, hits) = self.searched_ribbons(revision);
        // An enzyme's sites stepped through are its cuts, which the enzyme list lights itself.
        let marks: Vec<(usize, usize)> = self
            .ed
            .find
            .as_ref()
            .filter(|(bar, ..)| !bios_ui::find_bar::is_enzyme(&bar.query))
            .map(|(_, m, _)| m.iter().map(|m| (m.start, m.end)).collect())
            .unwrap_or_default();
        // A BUILD'S OVERLAY BELONGS TO THE BUILD PLACE. The same plasmid opened in Edit is just
        // itself: carrying the wash, the band and the junctions across would be telling someone
        // editing a plasmid that a stretch of it is leaving, which is true of a job they are not
        // looking at and may have opened a fortnight ago.
        let built_on = self.opened.as_ref().map(|o| &o.id).filter(|_| self.place == Place::Build);
        // The junctions a build will make on this plasmid, if it is a build's parent and open
        // beside the panel. They ride the primer lane, so they reach the strip and the rows
        // alike: the band on the map says a junction is there, and down on the letters these say
        // which bases it is and how hot it runs.
        let joins = self.build.joins_on(built_on);
        // The same opening the map washes, as the letters count it: half-open round the ring,
        // inclusive on the bases.
        let leaving = self
            .build
            .opening_on(built_on)
            .map(|(up, down)| (up.rem_euclid(c.len() as i64) as usize, (down - 1).rem_euclid(c.len() as i64) as usize));
        let mut strip = self.ed.pane.strip;
        let mut strip_out = rows::StripOut::default();
        let map_gesture = match (map_band, strip.as_mut()) {
            (Some(band), Some(strip)) => {
                let options = row_options(&self.ed.pane, &self.ed.oligos, (&key, &rows_key), &sites, (&found, &hits), joins, leaving, lit, None);
                strip_out = rows::show_strip(ui, band, c, revision, strip, &mut self.ed.strip_plan, &cursor, options);
                None
            }
            (band, _) => {
                // In Build, the plasmid beside the panel is drawn with what this build does to
                // it: the stretch the opening takes out, washed, the features leaving with it
                // drawn dim, and WHAT GOES IN standing over the opening as a band, one run per
                // piece, each junction carrying the temperature it was solved to. It is the same
                // overlay the Build console puts on its own map, from the job's plan instead of
                // the console's.
                let lit_cuts =
                    if self.ed.pane.side == Some(bios_ui::side_panel::Side::Enzymes) { self.ed.pane.enzymes_panel.lit_cuts() } else { Vec::new() };
                let overlay =
                    map::Overlay { bands: self.build.bands_on(built_on), dim: self.build.opening_on(built_on), lit_cuts: &lit_cuts, marks: &marks };
                band.and_then(|band| {
                    map::show_moving(ui, band, c, &on_map, &mut view.map, &mut self.ed.pane.motion, &sites, self.ed.pane.layers, overlay)
                })
            }
        };
        if let Some(handle) = layout.handle.map(|b| pane::band_rect(rect, b))
            && let Some((focus, frac)) = pane::split_handle(ui, handle, rect, layout.seam.map_or(0.0, |s| s.height() as f32), self.ed.pane.focus)
        {
            self.ed.pane.set_split(focus, frac);
        }
        // The seam, between the map and the rows, keeps their width. With no map over it (the
        // sequence alone), a hairline of its own says where the rows begin.
        if let Some(seam) = layout.seam.map(|b| pane::band_rect(rect, b)) {
            if layout.map.is_none() && layout.rows.is_some() {
                ui.painter().hline(seam.x_range(), seam.bottom() - 0.5, egui::Stroke::new(1.0, theme::TOKENS.color.hairline));
            }
            let scene = map::scene_with(c, self.ed.pane.layers.splice_scan);
            let features: Vec<navigator::Feature> = scene
                .features
                .iter()
                .enumerate()
                .map(|(i, f)| navigator::Feature {
                    nav: NavFeature { start: f.start, end: f.end, rank: scene.priorities.get(i).copied().unwrap_or(0.0) },
                    color: theme::map_feature_colors(f).0,
                })
                .collect();
            let cuts: Vec<i64> = sites.iter().map(|s| i64::try_from(s.top_cut).unwrap_or(0)).collect();
            // The rail marks the primers too (native only; see `navigator`), and the Binders layer
            // takes them off it as it does their lane in the rows.
            let primers = if self.ed.pane.layers.binders { navigator::primers_of(c) } else { Vec::new() };
            let rail = navigator::Rail { features: &features, primers: &primers, cuts: &cuts, found: &marks };
            // The seam draws the strip's window while the strip is up, and moves it (`seamWindow`).
            match strip.as_mut() {
                Some(strip) => {
                    navigator::show(ui, seam, length, rail, &mut strip.vp, false);
                    strip.vp = bios_layout::strip::apply(strip.vp, bios_layout::strip::min_width(f64::from(rect.width()), length));
                }
                None => navigator::show(ui, seam, length, rail, &mut view.map.vp, view.map.ring),
            }
        }
        *self.ed.pane.view(&key, c) = view;
        self.ed.pane.strip = strip;
        let now = ui.input(|i| i.time);
        // The strip reports its window as the map reports its own, so the rows below follow it.
        let pane_window = strip.map_or(view.map.vp, |s| s.vp);
        let center_on = map_band.and_then(|band| self.ed.pane.follow_map(pane_window, f64::from(band.width()), length, now, &cursor));
        if let Some(vp) = strip_out.handed_back {
            self.ed.pane.strip_handed_back(&key, vp, f64::from(rect.width()), length, now);
        }
        // The name, length and description in the corner. Something typed and not saved yet is
        // the dot on its tab.
        // A click on the name retypes it in place; the new name is given once the editor is done
        // drawing, through the same command the sidebar's Rename uses.
        let renamed = plasmid_title::show(ui, map_rect, c, self.opened.is_some());

        let searching = self.island_searching();
        let plan = &mut self.ed.plan;
        let mut options = row_options(&self.ed.pane, &self.ed.oligos, (&key, &rows_key), &sites, (&found, &hits), joins, leaving, lit, center_on);
        // The island searching bases stands taller than its one line: a place gone to is kept clear
        // above it, so the island never covers what was found.
        if searching {
            options.foot += theme::TOKENS.island.search_row;
        }
        let gesture = layout.rows.and_then(|_| {
            ui.scope_builder(UiBuilder::new().max_rect(rows_rect), |ui| {
                ui.set_clip_rect(rows_rect);
                rows::show_with(ui, c, revision, plan, &cursor, options)
            })
            .inner
        });
        // Zoomed out past the letters, the rows hand back to the map.
        if let Some(rows::Gesture::ZoomedOut { base }) = gesture {
            self.ed.pane.rows_handed_back(&key, base, f64::from(rect.width()), length, now);
        }
        // The rows and the strip are pointed at alike: a press places the caret, a bar opens its card.
        let opened = self.opened.is_some();
        for mut gesture in [gesture, strip_out.gesture].into_iter().flatten().filter(|_| opened) {
            if let rows::Gesture::Span { feature, .. } = &mut gesture
                && let Some(file) = self.opened.as_ref().and_then(|o| pane::feature_in_file(&o.construct, self.ed.pane.layers, *feature))
            {
                *feature = file;
            }
            self.gesture(gesture, now);
        }
        if let Some(gesture) = map_gesture.filter(|_| self.opened.is_some()) {
            let now = ui.input(|i| i.time);
            self.map_gesture(gesture, now);
        }
        self.side_panels(ui, pane_rect);
        // The selection's read-out, the feature panel, the menu and Find (floating.rs).
        if focused {
            self.floating(ui, pane_rect, rows_rect);
        }
        if let (Some(name), Some(id)) = (renamed, self.opened.as_ref().map(|o| o.id.clone())) {
            self.run("rename_plasmid", json!({ "plasmid": id.as_str(), "new_name": name }));
        }
    }

    fn take_shot(&mut self, ctx: &egui::Context) {
        if self.shooting {
            // The picture is asked for; frames have to keep coming until it has been delivered,
            // and a window with nothing to animate would otherwise sit still.
            ctx.request_repaint();
            return;
        }
        let Some(path) = self.shot.clone() else {
            return;
        };
        self.frames = self.frames.saturating_add(1);
        // A few frames let the layout settle; the wait lets the picture show what happens after
        // the window opens.
        // A picture of the projects page waits for its cards.
        let page_loading = self.session.is_none() && self.loose.is_none() && self.page.loading();
        if self.frames >= 4 && self.started.elapsed() >= self.shot_after && !page_loading {
            self.shot = None;
            self.shooting = true;
            let closer = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                if let Err(why) = save_png(&path, &image) {
                    eprintln!("could not save {}: {why}", path.display());
                }
                closer.send_viewport_cmd(egui::ViewportCommand::Close);
            })));
        }
        ctx.request_repaint();
    }
}

/// Bios's icon (`bios_ui::mark::icon`) for the system: the Dock, the taskbar and a window's
/// title bar. Every window is given it, since a viewport without one gets egui's own logo.
fn with_app_icon(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
    static ICON: OnceLock<Option<Arc<egui::IconData>>> = OnceLock::new();
    match ICON.get_or_init(|| decode_icon(bios_ui::mark::ICON_PNG)) {
        Some(icon) => builder.with_icon(Arc::clone(icon)),
        None => builder,
    }
}

/// An 8-bit RGBA PNG as the system's icon; `None` for any other picture.
fn decode_icon(bytes: &[u8]) -> Option<Arc<egui::IconData>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).ok()?;
    if (info.color_type, info.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return None;
    }
    rgba.truncate(info.buffer_size());
    Some(Arc::new(egui::IconData { rgba, width: info.width, height: info.height }))
}

fn save_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    snapshot::write_png(path, image.width() as u32, image.height() as u32, image.as_raw())
}

impl App {
    /// What was dropped on the window this frame. Verify takes every file of a drop, a run being
    /// many files; on the projects page sequence files start a project; anywhere else each is opened.
    fn take_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if self.place == Place::Verify && self.session.is_some() {
            // Verify takes every file of a drop: a run is many files.
            self.verify_dropped(dropped);
        } else if self.place == Place::Build && self.session.is_some() && self.build.folder_open().is_none() && !dropped.is_empty() {
            // IN BUILD, A DROPPED FILE IS AN INSERT. Everywhere else it is a plasmid joining the
            // project: the same gesture, read by where it lands, which is what the web does too.
            self.build.take_files(&dropped);
        } else {
            // Sequence files dropped on the projects page start a project from them; anything else
            // dropped (a project folder, a file onto an open project) is opened.
            let on_page = self.session.is_none() && self.loose.is_none();
            if on_page && !dropped.is_empty() && dropped.iter().all(|p| p.is_file()) {
                self.start_from_files(&dropped);
            } else if !dropped.is_empty() {
                self.dropped(dropped);
            }
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Menus::System(menu) = &mut self.menus {
            menu.raw_input(raw_input);
        }
        if let Some(script) = self.script.as_mut() {
            script.feed(ctx, raw_input);
        }
        // `--hover x,y`: the pointer stands there, for a picture of what hovering shows. Moved
        // there only when it is elsewhere, so it stands still and a tooltip can come up.
        if let Some(at) = self.ed.oligos.hover_at.filter(|at| ctx.input(|i| i.pointer.latest_pos()) != Some(*at)) {
            raw_input.events.push(egui::Event::PointerMoved(at));
        }
    }

    fn on_exit(&mut self) {
        self.save();
        self.unpublish_front();
        if let Some(store) = &mut self.prefs {
            // Nothing can be shown any more; what could not be written is only not remembered.
            let _ = store.flush();
        }
        // An update installed while the window was open: the new version opens once this one ends.
        bios_update::relaunch_after_exit();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let started = Instant::now();
        self.frame_ui(ui, frame);
        // `BIOS_FRAME_LOG=1`: every frame that kept the window busy longer than one refresh is
        // named, with what it was showing, to find what makes the window slow.
        if *FRAME_LOG && started.elapsed() > SLOW_FRAME {
            let shown = if self.signups.is_open() {
                "first screen".to_string()
            } else {
                self.opened
                    .as_ref()
                    .map_or_else(|| if self.session.is_some() { "project" } else { "projects page" }.to_string(), |o| o.construct.name.clone())
            };
            eprintln!("slow frame: {:.1} ms ({shown})", started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// Bios's fonts and colours, set on a window's context once, before its first frame is drawn.
fn install_style(ctx: &egui::Context) {
    theme::install_fonts(ctx);
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = theme::TOKENS.color.canvas;
    ctx.set_visuals(visuals);
}

/// How long a frame may take before `BIOS_FRAME_LOG` names it: one refresh at 60 Hz.
const SLOW_FRAME: Duration = Duration::from_millis(16);
static FRAME_LOG: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("BIOS_FRAME_LOG").is_some_and(|v| v == "1"));

impl App {
    fn frame_ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if !self.styled {
            install_style(ui.ctx());
            self.styled = true;
            ui.ctx().request_discard("fonts installed");
            return;
        }
        if self.dialogs.is_none() {
            let wake = ui.ctx().clone();
            self.dialogs = Some(Dialogs::new(Arc::new(move || wake.request_repaint())));
        }
        let answers = self.dialogs.as_mut().map(Dialogs::take_answers).unwrap_or_default();
        for (then, answer) in answers {
            self.answered(then, answer);
        }
        // The window the system has in front is the one menus act in, from when it comes forward.
        let focused = Self::focused_window(ui.ctx());
        if focused != self.focused_seen {
            self.focused_seen = focused;
            if let Some(id) = focused {
                self.activate(id);
            }
        }
        for command in self.system_menu(ui.ctx()) {
            self.command(&command);
        }
        let active = self.active;
        // `--draw-window`: another window's state drawn here, for a picture the system cannot take
        // of that window itself.
        let drawn = self.script.as_ref().and_then(script::Script::window).or(self.draw_window);
        let main = drawn.and_then(|n| self.window_ids().get(n.saturating_sub(1)).copied()).unwrap_or(egui::ViewportId::ROOT);
        self.enter(main);
        self.paint(ui, Some(frame));
        self.enter(active);
        // A second window drawn before the main one has painted once finds the font texture not
        // made yet, and egui-wgpu panics; the frames after are safe.
        if self.painted >= 2 {
            self.other_windows(ui.ctx());
        }
        self.painted = self.painted.saturating_add(1);
        // After the menus and the keys of every window, any of which may have copied something.
        if let Some(text) = self.to_clipboard.take() {
            ui.ctx().copy_text(text);
        }
        self.autosave(ui.ctx());
        self.guard_quit(ui.ctx());
        self.remember_tabs();
        self.remember_modes();
        self.publish_front();
        if let Some(store) = &mut self.prefs {
            // Settings are written a moment after they change; an idle window has to be woken for it.
            if let Some(deadline) = store.tick(Instant::now()).next_deadline {
                ui.ctx().request_repaint_after(deadline.saturating_duration_since(Instant::now()));
            }
        }
        self.poll(ui.ctx());
        self.updates.frame(ui.ctx());
        #[cfg(target_os = "macos")]
        craft_window::title_bar::sync_movable(ui.ctx(), &mut self.window_movable);
        self.take_shot(ui.ctx());
        // A picture that was asked for holds the window open. A script run with `--shot --after`
        // past its last step used to close at the step and save nothing, and still say nothing
        // and exit 0 — so the one command for looking at what a press did produced no picture.
        let awaiting_shot = self.shot.is_some() || self.shooting;
        if let Some(script) = self.script.as_mut() {
            script.record(ui.ctx(), awaiting_shot);
        }
    }

    /// What the window draws in one frame: its places and panels, and whatever stands over them.
    /// The system's part of a frame (its menus, saving, updates, pictures) is `frame_ui`'s, so a
    /// snapshot draws exactly this without a window (`snapshot`).
    fn paint(&mut self, ui: &mut egui::Ui, frame: Option<&eframe::Frame>) {
        let (full, work_rect) = self.window_ui(ui, frame);
        // What stands over the whole window is the main window's.
        if let Some((what, mut prompt)) = self.prompt.take() {
            match ask::prompt(ui, work_rect.left_top() + vec2(16.0, 58.0), &mut prompt) {
                Some(ask::Outcome::Done) => self.asked(&what, &prompt.value()),
                Some(ask::Outcome::Cancelled) => {}
                None => self.prompt = Some((what, prompt)),
            }
        }
        if let Some(said) = self.reports.show(ui, work_rect.center_top() + vec2(0.0, 58.0)) {
            let message = Message { level: MessageLevel::Info, title: "Report Sent".into(), description: said, buttons: MessageButtons::Ok };
            if let Some(dialogs) = &mut self.dialogs {
                dialogs.ask_message(message, Then::Nothing);
            }
        }
        self.intro_layer(ui, work_rect);
        match self.connecting.show(ui, work_rect.center_top() + vec2(0.0, 58.0)) {
            Some(connecting::Asked::Copy(text)) => self.to_clipboard = Some(text),
            Some(connecting::Asked::Close) => self.close_connect(),
            None => {}
        }
        self.quick_open_palette(ui, work_rect);
        if let Some(docs) = self.docs.as_mut()
            && docs.show(ui, ui.ctx().content_rect()).is_some()
        {
            self.docs = None;
        }
        self.settings_window(ui);
        // The first screen stands in front of everything: on a first launch, before the app.
        self.signup_layer(ui, full);
        if let Some(dialogs) = &mut self.dialogs {
            dialogs.show_pending(frame);
        }
        self.drop_overlay(ui, full);
    }

    /// Every window but the main one, each in its own system window, drawn as the main one is.
    /// Closing one closes only it.
    fn other_windows(&mut self, ctx: &egui::Context) {
        for id in self.window_ids().into_iter().filter(|id| *id != egui::ViewportId::ROOT) {
            let builder = with_app_icon(
                egui::ViewportBuilder::default()
                    .with_title("Bios")
                    .with_fullsize_content_view(true)
                    .with_titlebar_shown(false)
                    .with_title_shown(false)
                    .with_inner_size([1200.0, 800.0])
                    .with_min_inner_size([900.0, 560.0])
                    .with_drag_and_drop(true)
                    .with_app_id(APP_ID),
            );
            let mut closed = false;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                let active = self.active;
                self.enter(id);
                if self.here != id {
                    return;
                }
                self.window_ui(ui, None);
                if ui.input(|i| i.viewport().close_requested()) {
                    // What was typed in it is saved before it goes; refused, it stays and says why.
                    if self.save() {
                        closed = true;
                    } else {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    }
                }
                self.enter(active);
            });
            if closed {
                self.close_window(id);
            }
        }
    }

    /// One whole Bios window, the one whose state is in App's fields: its menus where they are
    /// drawn in the window, its keys and drops, sidebar, tabs, editors and Changes. `frame` is the
    /// main window's, which places the traffic lights. Says the window's rect and its work cell.
    fn window_ui(&mut self, ui: &mut egui::Ui, frame: Option<&eframe::Frame>) -> (Rect, Rect) {
        self.take_drop(ui.ctx());
        let mut full = ui.ctx().content_rect();
        for command in self.menu_commands(ui, &mut full) {
            self.command(&command);
        }
        self.keys(ui.ctx());
        self.search();

        let has_project = self.session.is_some();
        let on_page = !has_project && self.loose.is_none();
        // The projects page has no sidebar: it is one list down the middle of the window.
        let nav = (has_project && !self.panel_hidden).then_some(self.panel_width);
        let changes = (self.opened.is_some() && self.changes_shown).then_some(changes::WIDTH);
        // Build always keeps the band, open tabs or not: its panel stands under it, and a strip
        // appearing when the first plasmid opens would drop the panel 38 points under the pointer
        // — so the row you pressed is not the row you were looking at.
        let band = has_project && self.place != Place::Verify && (!self.ed.tabs.is_empty() || self.place == Place::Build);
        let columns = app_layout::columns(full, nav, band, changes);
        let work_rect = columns.cell;
        // The head band is the title bar (styles.css `.is-desktop .canvas-head`): its empty part
        // moves the window and double-clicking it zooms, as the system setting says. Laid down
        // before anything is drawn in the band, so the tabs and buttons there still take clicks.
        craft_window::title_bar::empty_area(ui, Rect::from_min_size(full.min, vec2(full.width(), theme::TOKENS.size.head_h)));
        // `trafficLightPosition: { x: 19, y: 12 }` (main.cjs): 14pt buttons, centred in the head.
        if let Some(frame) = frame {
            frame.set_traffic_lights_position(ui.ctx(), egui::Rangef::new(full.top(), full.top() + theme::TOKENS.size.head_h), 19.0);
        }
        // The tabs start clear of the window's own switches at the band's left end: the traffic
        // lights and the toggle. They only reach that far with the sidebar away, or dragged
        // narrower than the switches standing in its head. The places are the dock's now.
        let lead = columns.tabs.filter(|_| has_project).map_or(0.0, |t| (full.left() + sidebar::TOGGLE_END + 8.0 - t.left()).max(0.0));

        match (has_project, self.place) {
            (true, _) if self.work_hidden => {
                ui.painter().rect_filled(work_rect, 0.0, theme::TOKENS.color.canvas);
            }
            (true, Place::Build) => self.build_place(ui, work_rect, columns.tabs),
            (true, Place::Verify) => {
                let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
                self.verify_work(ui, work_rect, hovering);
            }
            (true, place) if place != Place::Edit => empty_place(ui, work_rect, place),
            (true, _) => self.editors(ui, work_rect, columns.tabs, lead),
            _ => {
                self.work(ui, work_rect, true);
                if self.loose.is_some() {
                    self.editor_top(ui, top_band(work_rect));
                }
            }
        }

        // Elsewhere than Edit the strip still shows the tabs of the editor being worked on. Build
        // draws its own, over its editor column alone: the air above its panel belongs to nothing.
        let strip_elsewhere = !self.work_hidden && !matches!(self.place, Place::Edit | Place::Build);
        if let Some(tabs_rect) = columns.tabs.filter(|_| strip_elsewhere) {
            self.tab_row(ui, tabs_rect, lead, true);
        }

        if let (true, Some(nav_rect)) = (has_project, columns.nav) {
            self.sidebar(ui, nav_rect);
        } else if has_project && self.panel_hidden && sidebar::toggle(ui, full.left(), full.top(), true) {
            // Put away, the sidebar's toggle stays where it was, at the tab strip's left end.
            self.command(menus::TOGGLE_PANEL);
        }
        self.changes_column(ui, columns.changes);

        // The dock at the foot of the work column, wherever you are: the editor, Build, Verify and
        // the projects page alike.
        let docked = has_project || on_page;
        if docked {
            self.dock(ui, work_rect);
        }
        // What used to be said along the foot is said by the island, in the room over the dock. Its
        // layer paints over every window-wide sheet, so it waits while one is up (Settings stood
        // under it).
        if !self.menu_gate(ui.ctx()).modal {
            self.island_layer(ui, work_rect);
        }
        (full, work_rect)
    }

    /// The Changes column, when it is shown, and what was chosen in it.
    fn changes_column(&mut self, ui: &mut egui::Ui, rect: Option<Rect>) {
        let action = self
            .opened
            .as_ref()
            .zip(rect)
            .and_then(|(o, changes_rect)| changes::show(ui, changes_rect, &o.history, &o.lineage).map(|a| (o.id.clone(), a)));
        match action {
            Some((id, Action::Restore(version))) => {
                self.run("restore_version", json!({ "plasmid": id.as_str(), "to_version": version }));
            }
            Some((id, Action::Undo)) => {
                self.run("undo_last_edit", json!({ "plasmid": id.as_str() }));
            }
            Some((_, Action::Open(path))) => {
                if let Some(id) = self.listing.iter().find(|l| label(&l.path) == path).map(|l| l.id.clone()) {
                    self.open_construct(&id);
                }
            }
            None => {}
        }
    }
}

impl App {
    /// The Build place: the editor on the left, the build in a panel on its right, and the few
    /// things Build cannot do for itself — opening a plasmid, the clipboard, saying what went wrong.
    ///
    /// THE BUILD STAYS PUT (native only: Max asked for it, 2026-11-26). The build is a narrow panel
    /// on the left and the plasmid you are checking fills the rest, so the window reads sidebar,
    /// build, plasmid. What you press in the panel — a parent, an insert, a plasmid a design made —
    /// opens in the editor beside it, and the panel does not move: checking one never costs you the
    /// build you were reading. The column is cut by the same [`app_layout::sides`] the editor's own
    /// split uses.
    ///
    /// Only a job's page stands in the panel. The ported console is drawn for a whole column — its
    /// map answers "where do we cut" and wants the room — so it keeps one, and the web's Build is
    /// unchanged until a job is open.
    fn build_place(&mut self, ui: &mut egui::Ui, rect: Rect, tabs: Option<Rect>) {
        if self.session.is_none() {
            return;
        }
        if self.build_panel_rect(rect).is_none() {
            self.build_panel(ui, rect);
            if let Some(tabs) = tabs.filter(|_| !self.work_hidden) {
                self.tab_row(ui, tabs, 0.0, true);
            }
            return;
        }
        let column = tabs.map_or(rect, |t| t.union(rect));
        // THE PANEL STANDS ON THE LEFT, and the plasmid takes the rest (Max, asked and answered
        // 2026-11-28; he had said so in conversation before that). His written design for the
        // places says the panel goes on the RIGHT, so this looks like a mistake and is not:
        // do not swap it back without asking him again.
        //
        // Why this way round: Edit and Verify both put what you press on the left and what you
        // are looking at on the right, and the build panel is a thing you press — a parent, an
        // insert, a child — each of which opens beside it. The cost, which he took knowingly, is
        // that the plasmid shifts across when you come here from Edit.
        let (panel, work) = app_layout::sides(column, self.build.divider);
        let top = self.build_top(rect);
        // The page's white over both sides, as in Edit and Verify: what shows of it while the
        // sidebar is away and both stand under it reads as one page across the window.
        ui.painter().rect_filled(column, 0.0, theme::TOKENS.color.cell);
        // The tabs belong over the plasmid they open, so the strip starts where the panel ends. The
        // air above the panel is the head band: the traffic lights sit there when the sidebar is
        // away, which is why the editor's own lead is not wanted on this side.
        // BUILD'S OWN SURFACE STANDS HERE, not a plasmid editor. The questions asked in this
        // place are about pieces — where does this open, what am I replacing, what am I buying —
        // and a view that knows only whole molecules answers them with a four-pixel band on a
        // ring. An editor comes back only when a plasmid was asked for by name, the way Verify
        // puts its own board here rather than borrowing one.
        if self.build.editor_on {
            self.editors(ui, rect.intersect(work), tabs.map(|t| t.intersect(work)), 0.0);
        } else {
            // The stage has no tab strip, and starts where the panel does, so its head and the
            // panel's are one row.
            self.build_stage(ui, Rect::from_min_max(pos2(work.left(), top), work.max));
        }
        self.build_panel(ui, Rect::from_min_max(pos2(panel.left(), top), panel.max));
        if let Some((frac, _)) = app_layout::split_divider(ui, column, work) {
            self.build.divider = frac;
        }
    }

    /// BUILD'S OWN DRAWING SURFACE: one stage, drawn as linear DNA at one scale.
    ///
    /// Its own function because `build_place` is already at clippy's complexity limit, and
    /// because what a stage is made of is Build's business rather than the window's.
    fn build_stage(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = &self.session else {
            return;
        };
        let about = self.build.method_about(session);
        match self.build.stage.clone() {
            build::Stage::Method => {
                bios_ui::build_stage::method(ui, rect, &self.build.method_makes(), &about, &self.build.method_lines());
            }
            build::Stage::Parent { name, step } => {
                // AN EMPTY NAME MEANS "THE ONE THIS BUILD OPENS", worked out here and not when
                // the stage was chosen: a stage can be asked for before the job's page has been
                // read, and the page is where the parents are named.
                let name = if name.is_empty() { self.build.first_parent().unwrap_or_default() } else { name };
                let shown = self.build.parent_stage(session, &self.listing, &name, step);
                let caption = shown.as_ref().map(|s| s.caption.clone()).unwrap_or_default();
                // 1-based from the plan, 0-based on the piece as everything drawn is.
                let tips: Vec<String> =
                    shown.iter().flat_map(|s| &s.primers).map(|p| p.tm.map(|tm| format!("{:.1} °C", tm)).unwrap_or_default()).collect();
                let primers: Vec<bios_ui::build_stage::Mark<'_>> = shown
                    .iter()
                    .flat_map(|s| &s.primers)
                    .zip(&tips)
                    .map(|(p, tip)| bios_ui::build_stage::Mark { name: &p.name, from: p.from - 1, to: p.to - 1, forward: p.forward, note: tip })
                    .collect();
                let pieces: Vec<bios_ui::build_stage::Piece<'_>> = shown
                    .iter()
                    .map(|shown| bios_ui::build_stage::Piece {
                        dna: &shown.dna,
                        at: 0,
                        tier: Some(0),
                        dim: shown.dim,
                        ink: bios_ui::theme::TOKENS.color.ink,
                        // One molecule on the stage, so it is named by the stage's caption
                        // rather than on its own lane, where the primers and the cut are drawn.
                        label: "",
                        note: "",
                        primers: &primers,
                        // The parent stands still: it is what the motion is measured against.
                        closes: 0,
                        ruler: true,
                    })
                    .collect();
                // A stage that could not work its parent out still says so, rather than leaving
                // half the window empty and meaning nothing by it.
                let says = match &shown {
                    Some(shown) => shown.says.clone(),
                    None if name.is_empty() => "This build has no parent yet.".to_string(),
                    None => format!("\"{name}\" could not be read."),
                };
                let model = bios_ui::build_stage::Model {
                    about: &about,
                    heading: "How it opens",
                    says: &says,
                    caption: &caption,
                    pieces: &pieces,
                    seams: &[],
                    costs: "",
                    steps: shown.as_ref().map_or(1, |s| s.steps),
                    t: 1.0,
                    window: self.build.looking_at(bios_ui::build_stage::whole(&pieces)),
                };
                match bios_ui::build_stage::show(ui, rect, &model) {
                    // Stepping walks the other ways this parent could be opened.
                    Some(bios_ui::build_stage::Action::Step(by)) => {
                        let total = shown.as_ref().map_or(1, |s| s.steps) as i64;
                        let next = (step as i64 + by).rem_euclid(total.max(1)) as usize;
                        self.build.look = None;
                        self.build.stage = build::Stage::Parent { name, step: next };
                    }
                    Some(bios_ui::build_stage::Action::Look(at)) => self.build.look = Some(at),
                    _ => {}
                }
            }
            build::Stage::Assembly { child } => {
                let motion = self.build.motion_at(ui.input(|i| i.time));
                // While it is moving the window has to keep coming back for the next frame.
                if motion < 1.0 {
                    ui.ctx().request_repaint();
                }
                self.build.hold_assembly(session, &child);
                let made = self.build.assembly_of(&child);
                let dna: Vec<bios_core::Construct> = made
                    .iter()
                    .flat_map(|a| &a.pieces)
                    .map(|p| bios_core::Construct { sequence: p.bases.clone(), circular: false, ..Default::default() })
                    .collect();
                let pieces: Vec<bios_ui::build_stage::Piece<'_>> = made
                    .iter()
                    .flat_map(|a| &a.pieces)
                    .zip(&dna)
                    .map(|(piece, dna)| bios_ui::build_stage::Piece {
                        dna,
                        at: piece.at,
                        // Let the stage pack them: an arm lying over the backbone must not land
                        // on the same tier as the backbone, or the overlap reads as a smear.
                        tier: None,
                        dim: None,
                        ink: bios_ui::build_console::frag_color(piece.hue),
                        label: &piece.label,
                        note: &piece.note,
                        primers: &[],
                        closes: piece.closes,
                        // The ruler here is the child's, not any one piece's, so a piece drawing
                        // its own numbering would be answering a question nobody asked.
                        ruler: false,
                    })
                    .collect();
                let seams: Vec<bios_ui::build_stage::Seam> = made
                    .iter()
                    .flat_map(|a| &a.seams)
                    .map(|s| bios_ui::build_stage::Seam { at: s.at, bp: s.bp, tm: s.tm, reads: &s.reads })
                    .collect();
                let says = made.as_ref().map(|a| a.says.clone()).unwrap_or_else(|| format!("\"{child}\" could not be worked out."));
                let model = bios_ui::build_stage::Model {
                    about: &about,
                    heading: "What goes in the tube",
                    says: &says,
                    caption: "",
                    pieces: &pieces,
                    window: self.build.looking_at(match &made {
                        // Half the stretch again either side: enough backbone to see the arms
                        // lying over DNA that stays, without the rest of the plasmid shouting.
                        Some(made) => {
                            let at =
                                bios_layout::overview::stage::window_on(made.focus.0, made.focus.1, (made.focus.1 - made.focus.0) as f64 / 2.0, 60.0);
                            // The view travels with the pieces. Held still, the motion would
                            // carry the very thing being looked at off the side of the screen.
                            bios_layout::overview::stage::Window { at: at.at + f64::from(made.closes as f32) * f64::from(1.0 - motion), ..at }
                        }
                        None => bios_ui::build_stage::whole(&pieces),
                    }),
                    seams: &seams,
                    costs: made.as_ref().map_or("", |m| m.costs.as_str()),
                    steps: 1,
                    t: motion,
                };
                if let Some(bios_ui::build_stage::Action::Look(at)) = bios_ui::build_stage::show(ui, rect, &model) {
                    self.build.look = Some(at);
                }
            }
            build::Stage::Insert { name } => {
                // An empty name means "the first thing this build puts in", worked out here and
                // not when the stage was chosen: a stage can be asked for before the job's page
                // has been read, and the page is where the inserts are named.
                let name = if name.is_empty() { self.build.first_insert().unwrap_or_default() } else { name };
                // ONE INSERT, AS DNA. The panel beside this already lists them; a list on both
                // sides of the window answers the same question twice and the actual bases —
                // the thing with nowhere else to be read — appear on neither.
                let bases = self.build.insert_bases(session, &self.listing, &name);
                let says = match &bases {
                    Some(bases) => format!("{} going into this build", many(bases.len(), "base")),
                    None => format!("\"{name}\" could not be read."),
                };
                let dna = bases.map(|bases| bios_core::Construct { name: name.clone(), sequence: bases, circular: false, ..Default::default() });
                if let Some(copy) = bios_ui::build_stage::letters_of(ui, rect, &name, &says, dna.as_ref()) {
                    self.to_clipboard = Some(copy);
                }
            }
            build::Stage::Made => {
                let list = self.build.made_rows(session, &self.listing);
                let rows: Vec<bios_ui::build_stage::Row<'_>> = list
                    .iter()
                    .map(|r| bios_ui::build_stage::Row {
                        press: true,
                        warn: r.warn,
                        left: &r.left,
                        right: &r.right,
                        n: r.n,
                        kind: &r.kind,
                        name: &r.name,
                        bp: r.bp,
                        note: &r.note,
                        sequence: &r.sequence,
                    })
                    .collect();
                let says = match rows.len() {
                    0 => "Nothing has been built from this yet.".to_string(),
                    n => format!("{} on disk · press one to see what it was made of", many(n, "plasmid")),
                };
                // THE WALK BACK: from a plasmid that exists to the assembly that made it.
                let pressed = bios_ui::build_stage::rows(ui, rect, "What was built", &says, &rows);
                if let Some(child) = pressed.and_then(|i| list.get(i)).map(|r| r.name.clone()) {
                    self.build.restart_motion();
                    self.build.stage = build::Stage::Assembly { child };
                }
            }
            build::Stage::Order => {
                let list = self.build.order_rows(session);
                let rows: Vec<bios_ui::build_stage::Row<'_>> = list
                    .iter()
                    .map(|r| bios_ui::build_stage::Row {
                        press: false,
                        warn: r.warn,
                        left: &r.left,
                        right: &r.right,
                        n: r.n,
                        kind: &r.kind,
                        name: &r.name,
                        bp: r.bp,
                        note: &r.note,
                        sequence: &r.sequence,
                    })
                    .collect();
                let bp: i64 = list.iter().map(|r| r.bp).sum();
                let says = format!("{} to buy · {bp} bp in all", many(rows.len(), "thing"));
                // An order list is read here and bought somewhere else, so it has to leave well.
                match bios_ui::build_stage::order_table(ui, rect, "What to order", &says, &rows) {
                    Some(bios_ui::build_stage::Took::Copy(tsv)) => self.to_clipboard = Some(tsv),
                    Some(bios_ui::build_stage::Took::Save) => self.save_order_sheet(),
                    None => {}
                }
            }
        }
    }

    /// Where the build's own panel stands in the work column `rect`, when it has one of its own.
    /// `None` means the build has the whole column, which is how the ported console is drawn.
    pub(crate) fn build_panel_rect(&self, rect: Rect) -> Option<Rect> {
        if self.place != Place::Build || self.build.job_open().is_none() {
            return None;
        }
        let panel = app_layout::sides(rect, self.build.divider).0;
        Some(Rect::from_min_max(pos2(panel.left(), self.build_top(rect)), panel.max))
    }

    /// How high Build's panel and stage reach over the work cell `rect`, which Build always keeps
    /// under the head band (see `window_ui`).
    ///
    /// UP THROUGH THE BAND while the sidebar is shown: nothing else stands in it over the work
    /// column then — the traffic lights and the toggle are both in the sidebar's head —
    /// so the panel's head and the stage's are the band, one row across the window, as a Mac
    /// window's columns carry their titles in the toolbar. An empty strip over both, the panel's a
    /// shade apart from it, read as a gap between the window's top and its content.
    ///
    /// UNDER IT while the sidebar is away, when the traffic lights and the toggle stand at the
    /// band's left end, over the panel's name.
    fn build_top(&self, rect: Rect) -> f32 {
        if self.panel_hidden { rect.top() } else { rect.top() - theme::TOKENS.size.head_h }
    }

    /// The build itself: the map that answers "where do we cut", the console that asks "what goes
    /// in", and the folder's page once something has been built.
    fn build_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = &self.session else {
            return;
        };
        // On a folder's page the backbone in front is nobody's business: the page is about the
        // folder's own frozen copy.
        let construct = self.build.folder_open().is_none().then(|| self.opened.as_ref().map(|o| o.construct.clone())).flatten();
        let plasmid = self.opened.as_ref().and_then(|o| self.listing.iter().find(|l| l.id == o.id)).map(|l| label(&l.path));
        let root = session.project().root().to_path_buf();
        let at = self.build_into_place();
        let ctx = build::Ctx { backbone: construct.as_ref(), plasmid, at, listing: &self.listing, folders: &self.folders, root: &root };
        // Kept inside its own column: a chip or a floating row that runs past the panel's edge
        // stops there rather than standing over the plasmid beside it.
        let requests = ui
            .scope_builder(egui::UiBuilder::new().id_salt("build-panel").max_rect(rect), |ui| {
                ui.set_clip_rect(rect);
                self.build.show(ui, rect, session, &ctx)
            })
            .inner;
        self.build_requests(requests);
    }

    /// What the build asked the window for, from its page or from its own column.
    fn build_requests(&mut self, requests: Vec<build::Request>) {
        for request in requests {
            match request {
                build::Request::Refresh => self.refresh(),
                build::Request::OpenAt(id, from, to) => self.go_to(&id, Some((from, to))),
                build::Request::Open(path) => {
                    if let Some(id) = self.listing.iter().find(|l| label(&l.path) == path).map(|l| l.id.clone()) {
                        self.open_construct(&id);
                        if !self.ed.tabs.contains(&id) {
                            self.ed.tabs.push(id);
                        }
                    }
                }
                // After the Open above, so they are held against the plasmid now in front.
                build::Request::Hold(oligos) => self.hold_oligos(&oligos),
                build::Request::Copy(text) => self.to_clipboard = Some(text),
                // The loop closes: Build hands its plasmids to Verify as that run's maps, and the
                // window goes and stands in front of it rather than saying where it put it.
                build::Request::GoVerify(folder) => {
                    self.verify.screen = verify::Screen::Board(folder);
                    self.go_to_place(Place::Verify);
                }
                build::Request::Say(said) => self.problem = Some(said),
                build::Request::AskForFiles => self.ask(FileDialog::open_many().title("Sequences to put in"), Then::BuildFiles),
                // The palette, not Build's own column: what goes into a build is a
                // plasmid of the project, and the Build place lists builds.
                build::Request::NewBuild => self.nav_chose(session_nav::Chosen::NewBuild),
                build::Request::AskWhatGoesIn => {
                    self.quick_open = Some(bios_ui::quick_open::QuickOpen::asking(bios_ui::quick_open::Purpose::PutIn));
                }
                build::Request::ShowBases(name) => self.show_bases(&name),
                build::Request::ShowMade(child) => self.show_made(&child),
                build::Request::ShowFolder(folder) => {
                    self.run("show_folder", json!({ "folder": folder }));
                }
            }
        }
    }

    /// Asks where to write the open job's order sheet, and writes it there.
    ///
    /// A PLAN IS FOR BUYING AND DOING, somewhere that is not Bios. Max, 2026-12-08: "it is not
    /// clear how I actually get all the things for the project, how I export that." Freezing had
    /// been writing four csv files into the order's folder all along and nothing in the window
    /// said so; this is the same four, as one workbook, wherever he wants it, before or after.
    fn save_order_sheet(&mut self) {
        let Some(job) = self.build.job_open().map(str::to_string) else {
            return;
        };
        let last = job.rsplit('/').next().unwrap_or(&job);
        let named = if job == "." { "Order".to_string() } else { format!("{last} order") };
        self.ask(FileDialog::save().title("Save the order sheet").file_name(format!("{named}.xlsx")), Then::OrderSheet(job));
    }

    /// Build's own column: the project's builds, each with what it makes under it.
    fn build_nav_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let here = self.build.job_open().or_else(|| self.build.folder_open()).map(str::to_string);
        let children = self.build.nav_children(&ctx);
        let builds: Vec<bios_ui::build_nav::NavBuild> = self
            .folder_kinds
            .iter()
            .filter(|(_, kind)| kind == "job" || kind == "build")
            .map(|(folder, kind)| bios_ui::build_nav::NavBuild {
                name: folder.rsplit('/').next().unwrap_or(folder).to_string(),
                job: kind == "job",
                // Only the one whose page is open knows what it makes: reading a table and
                // resolving every line of it is the job's own work.
                children: if here.as_deref() == Some(folder.as_str()) { children.clone() } else { Vec::new() },
                folder: folder.clone(),
            })
            .collect();
        let open = match (&here, self.build.chosen_child()) {
            (Some(folder), Some(name)) => bios_ui::build_nav::NavOpen::Child { folder: folder.clone(), name: name.to_string() },
            (Some(folder), None) => bios_ui::build_nav::NavOpen::Build(folder.clone()),
            (None, _) => bios_ui::build_nav::NavOpen::Nothing,
        };
        let chosen = self.build_nav.show(ui, rect, &builds, &open);
        for choice in chosen {
            match choice {
                bios_ui::build_nav::NavChosen::Build(folder) => self.show_build(&folder),
                bios_ui::build_nav::NavChosen::Child { folder, name } => self.chose_child(&folder, &name),
            }
        }
    }

    /// Looks at one of the things a build makes: the row in the column and the picture on the
    /// page are the same press, and before Run it is the press that works that child out.
    fn chose_child(&mut self, folder: &str, name: &str) {
        // Into its build first when it belongs to another; within the same build the child's own
        // press decides what stands on the right.
        if self.build.job_open() != Some(folder) && self.build.folder_open() != Some(folder) {
            self.show_build(folder);
        }
        let Some(session) = self.session.as_ref() else { return };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let requests = self.build.choose_child(session, &ctx, name);
        self.build_requests(requests);
    }

    /// Stand the right-hand side on one act of the chosen child's recipe, by its place in it.
    pub(crate) fn show_build_step(&mut self, at: usize) {
        let Some(session) = self.session.as_ref() else { return };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let requests = self.build.show_step(session, &ctx, at);
        self.build_requests(requests);
    }

    /// Opens a build's page: a job's table, or one of the console's build folders. Pressing the
    /// one already open shows its page again on the right, whatever was standing there.
    fn show_build(&mut self, folder: &str) {
        if self.folder_kinds.iter().any(|(f, kind)| f == folder && kind == "job") {
            self.build.show_job(folder);
        } else {
            self.build.show_folder(folder);
        }
    }
}

/// "one thing", "three things": a count said the way a person says it.
fn many(n: usize, thing: &str) -> String {
    if n == 1 { format!("1 {thing}") } else { format!("{n} {thing}s") }
}

/// What the work column says in a place that is not built here yet: one sentence, rather than a
/// place that silently does nothing.
fn empty_place(ui: &egui::Ui, rect: Rect, place: Place) {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    let said = match place {
        Place::Edit => return,
        Place::Build => "Build is not in this version of Bios yet.",
        Place::Verify => "Verify is not in this version of Bios yet.",
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, said, theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted);
}

/// Where `bios-cli` is: beside the app's own executable, where it ships, by the name it has on
/// this system (`bios-cli.exe` on Windows); else whatever the PATH has.
fn cli_path() -> String {
    let os = bios_engine::connect::Os::here();
    std::env::current_exe()
        .ok()
        .and_then(|exe| bios_engine::connect::cli_beside(&exe, os))
        .map_or_else(|| os.program("bios-cli"), |cli| cli.display().to_string())
}

/// The line that connects Claude Code to this copy of Bios from a terminal, on the welcome sheet.
/// Help > Connect an Agent gives the engine's, which is the same line.
fn connect_line() -> String {
    format!("claude mcp add --scope user bios -- \"{}\" mcp", cli_path())
}

/// Puts the menus in the system menu bar, where the system has one and lets us.
#[cfg(target_os = "macos")]
fn system_menus(ctx: &egui::Context, state: menus::State, recent: &[String], keys: &keys::Keys) -> Option<NativeMenu> {
    craft_menu::mac::install(ctx, &craft_menu::mac_layout(&menus::bar(state, recent, &[], keys), &LayoutOptions::new(APP_NAME)).bar)
}

#[cfg(not(target_os = "macos"))]
fn system_menus(_: &egui::Context, _: menus::State, _: &[String], _: &keys::Keys) -> Option<NativeMenu> {
    None
}

const USAGE: &str = "\
bios [<project folder or sequence file>] [--open <plasmid>] [--select <from>..<to> [--ask feature|primer] [--menu] | --caret <after base>] [--feature <name> [--acts]] [--layer <label>] [--find <text>] [--search <text>]
     [--panel contents|enzymes|layers|menu [--enzyme-search <text>]] [--window-menu] [--hide-panel] [--zoom <width>[@<centre>]] [--flywheel <stage>[:<n>]] [--focus map|split|sequence]
     [--shot <file.png> [--after <seconds>]]

  --open     open this plasmid of the project (its path, name or id)
  --select   start with these bases of the open plasmid selected, counted from 1
  --caret    start with the caret after this base (0 is before the first)
  --ask      with --select, start with the sheet for a new feature or primer open
  --feature  start with this feature of the open plasmid selected and its card open
  --acts     with --feature, start with a new line of its Acts on open
  --layer    switch this row of the layers popover the other way (its label, as Interactions)
  --find     start with Find open in the open plasmid, this typed in it
  --binder   hold the oligo that anneals to <from>..<to> of the open plasmid as a binder
  --hover    keep the pointer at <x>,<y> in the window's points, for a picture
  --menu     with --select, start with the selection's menu open
  --search   start with this in the search box
  --place    start in this place: edit, build or verify
  --build-inserts  with --place build: take the sequences in this file as the inserts
  --build-file     with --place build: take this file as an insert, as dropping it does
  --build-compute  with --build-inserts: design them before the picture is taken
  --build-fill     with --place build: answer the cut and give the list the screen
  --build-after    with --build-compute: draw what the design makes, not the backbone
  --build-folder   with --place build: open this build folder's page
  --build-job      with --place build: open this job folder's page
  --build-stage    with --place build: stand on one of Build's own stages: method, parent, inserts, assembly, order, made
  --build-zoom     with --build-stage: how many bases the stage's window spans
  --build-child    with --build-job: press one of the things it makes, by name
  --settings start with Settings open at appearance, keyboard or about
  --go-to    start with the ⌘P palette open, this typed in it
  --docs     start with the documentation open at this page (what-bios-is, feature, …) or its contents
  --report   start with Help ▸ Report a Problem… open, this written in it
  --intro    start with a sheet open: build, verify or welcome (how things work), or signup (news)
  --connect  start with Help ▸ Connect an Agent… open: look (find the agents) or run (connect them,
             which changes their settings)
  --verify-open    with --place verify: open this verification's board, or folder::sample for an alignment (@N on its Nth change)
  --translate  with --select, float the selection's amino acids in this frame: +1, +2, +3, -1, -2 or -3
  --drop     drop these files on the window, comma-separated, as a drag from the Finder does
  --dropping draw the drop overlay, as while files are held over the window
  --panel    start with a panel open: contents, enzymes, layers or menu (with --enzyme-search, a query in it)
  --hide-panel   start with the sidebar put away
  --window-menu  draw the menus in the window, also where the system has a menu bar
  --zoom     start the map this wide, a fraction of the plasmid (0.45), or wide@centre (0.45@0.2), the rows following it
  --flywheel start with the ring caught as a flywheel: spin:<rpm>, leaving:<0..1>, gone or returning:<0..1>
  --focus    start with the map only, map and sequence, or the sequence only
  --shot     save a picture of the window to this file and quit
  --after    wait this many seconds before taking the picture
  --size     open the window this many points wide and high, as 960x700, for a picture
  --input    feed this script of pointer, button, wheel and pinch steps into the window (see script.rs)
  --record   save a picture every so often while the script runs, <dir>@<seconds>, then close
  --new-window   start with a second window open on the open plasmid, as Window > Open in New Window
  --draw-window  draw the nth window (2 is the second) in the main window, for a picture: the
                 system cannot take one of a second window itself";

/// `--size 960x700`: a window size in points, no smaller than the window may be made.
fn window_size(text: &str) -> Option<[f32; 2]> {
    let (w, h) = text.split_once('x')?;
    let (w, h) = (w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?);
    (w.is_finite() && h.is_finite()).then(|| [w.clamp(900.0, 4000.0), h.clamp(560.0, 3000.0)])
}

/// What the Build flags asked for, so `main` stays one sentence per thing it sets up.
#[derive(Default)]
struct BuildStart {
    inserts: Option<String>,
    file: Option<String>,
    compute: bool,
    fill: bool,
    after: bool,
    folder: Option<String>,
    job: Option<String>,
    child: Option<String>,
    /// Which of Build's own stages to stand on, for a picture of it.
    stage: Option<String>,
    /// Which act of the chosen child's recipe to stand on, counted from 1 as the page numbers
    /// them, for a picture of it.
    step: Option<usize>,
    /// How many bases the stage's window spans, for a picture of it zoomed in.
    zoom: Option<i64>,
}

/// The Build place as a picture can reach it: what to put in, whether to design it, which half of
/// the screen the map has, and a folder's page.
fn start_build(app: &mut App, start: BuildStart) {
    if let Some(file) = start.inserts {
        match std::fs::read_to_string(&file) {
            Ok(text) => app.build.seed(&text, start.compute),
            Err(e) => app.problem = Some(format!("{file}: {e}")),
        }
    }
    if let Some(file) = start.file {
        // The same door a dropped file goes through.
        app.build.take_files(&[PathBuf::from(file)]);
    }
    if start.fill {
        app.build.fill();
    }
    if start.after {
        app.build.show_product();
    }
    if let Some(folder) = start.folder {
        app.build.show_folder(&folder);
    }
    if let Some(job) = start.job {
        app.build.show_job(&job);
        // Pressing one of the things it makes, which before Run is also what works that child
        // out. The job has to be open first, so this comes after it and not with the flags.
        if let Some(child) = start.child {
            app.chose_child(&job, &child);
        }
    }
    // An act of the recipe, which decides the right-hand side for itself — so it comes after the
    // child and before the stage, which a picture may still override.
    if let Some(step) = start.step {
        app.show_build_step(step.saturating_sub(1));
    }
    // Narrows whatever the stage chose, about its own middle, so a zoomed picture is of the
    // same thing and not of somewhere else.
    app.build.zoom_to = start.zoom.map(|bp| bp as f64);
    match start.stage.as_deref() {
        None => {}
        Some("method") => app.build.stage = build::Stage::Method,
        Some("inserts") => app.build.stage = build::Stage::Insert { name: app.build.first_insert().unwrap_or_default() },
        Some("made") => app.build.stage = build::Stage::Made,
        Some("order") => app.build.stage = build::Stage::Order,
        Some("assembly") => {
            let child = app.build.chosen_child().map(str::to_string).or_else(|| app.build.first_child()).unwrap_or_default();
            app.build.stage = build::Stage::Assembly { child };
        }
        Some("parent") => {
            // The parent the job opens, which is the one a picture of this stage wants.
            let parent = app.build.first_parent().unwrap_or_default();
            app.build.stage = build::Stage::Parent { name: parent, step: 0 };
        }
        Some(other) => app.problem = Some(format!("--build-stage is method, parent, inserts, assembly, order or made, not \"{other}\"")),
    }
}

/// How much of the work column's foot the dock, the island over it and the air over that take.
fn island_clearance() -> f32 {
    let foot = Rect::from_min_max(pos2(0.0, 0.0), pos2(0.0, 0.0));
    -bios_ui::dock::island_top(foot) + theme::TOKENS.space.lg
}

/// What the editor pane asks of the rows and of the strip beyond the construct itself.
#[allow(clippy::too_many_arguments)]
fn row_options<'a>(
    pane: &'a pane::Pane,
    oligos: &'a oligos::Oligos,
    (key, rows_key): (&'a str, &'a str),
    sites: &'a [CutSite],
    (found, hits): (&'a [rows::Found], &'a [bios_core::find_align::AlignHit]),
    joins: &'a [rows::Join],
    leaving: Option<(usize, usize)>,
    lit: Option<usize>,
    center_on: Option<usize>,
) -> rows::Options<'a> {
    rows::Options {
        key: rows_key,
        run_off: bios_layout::pane::rows_run_off() as f32,
        // The island stands over the rows' foot: a row brought into view (a match stepped to) is
        // kept clear above it, and the last rows can scroll up past it.
        foot: (bios_layout::pane::tools_shadow() as f32).max(island_clearance()),
        sites: Some(sites),
        layers: pane.layers,
        lit,
        binders: oligos.sites(),
        hits,
        found,
        joins,
        leaving,
        // What Exact found is laid out with the oligos, so it changes their key too — and so does
        // a build's junctions, which arrive and leave as a parent is opened and closed.
        oligo_key: joins.iter().fold(
            found
                .iter()
                .fold(oligos.key(), |k, f| k.wrapping_mul(1_000_003).wrapping_add(((f.start as u64) << 32) ^ (f.end as u64) ^ u64::from(f.forward))),
            |k, j| k.wrapping_mul(1_000_003).wrapping_add(((j.start as u64) << 32) ^ (j.end as u64)),
        ),
        translations: pane.translations_of(key),
        center_on,
    }
}

/// The map's motion as a picture can catch it: the window at a width (mid-unroll, say), and the ring
/// held at one moment of the flywheel.
fn start_motion(app: &mut App, zoom: Option<&str>, spin: Option<&str>, focus: Option<&str>) {
    let Some(opened) = app.opened.as_ref() else { return };
    let key = opened.id.as_str().to_string();
    let c = opened.construct.clone();
    if let Some(focus) = focus {
        // The construct is brought to the front first, which would otherwise put it back to split.
        app.ed.pane.view(&key, &c);
        match focus {
            "map" => app.ed.pane.focus = Focus::Map,
            "split" => app.ed.pane.focus = Focus::Split,
            "sequence" => app.ed.pane.focus = Focus::Sequence,
            other => app.problem = Some(format!("--focus takes map, split or sequence, not {other}")),
        }
    }
    if let Some(zoom) = zoom {
        let (width, center) = zoom.split_once('@').map_or((zoom, None), |(w, c)| (w, Some(c)));
        let width = width.trim().parse::<f64>().ok().filter(|w| *w > 0.0 && *w <= 1.0);
        let center = center.map(|c| c.trim().parse::<f64>().ok().filter(|c| c.is_finite()));
        match (width, center) {
            (Some(width), None | Some(Some(_))) => {
                let view = app.ed.pane.view(&key, &c);
                let vp = set_width(view.map.vp, width);
                let vp = center.flatten().map_or(vp, |c| set_center(vp, c));
                view.map.vp = navigate::normalize(vp, view.map.ring);
                // As if a hand had zoomed it there: the rows follow, as they do after a zoom.
                app.ed.pane.map_hand = f64::MAX;
            }
            _ => app.problem = Some(format!("--zoom takes a width from 0 to 1, as 0.45 or 0.45@0.2, not {zoom}")),
        }
    }
    if let Some(spin) = spin {
        let (stage, value) = spin.split_once(':').map_or((spin, "0"), |(s, v)| (s, v));
        let now = 10.0;
        match value.trim().parse::<f64>().ok().and_then(|v| flywheel::pose(stage.trim(), v, now)) {
            Some(fly) => {
                app.ed.pane.view(&key, &c);
                app.ed.pane.motion.fly = fly;
                app.ed.pane.motion.frozen = true;
                app.ed.pane.motion.now = now;
            }
            None => app.problem = Some(format!("--flywheel takes spin:<rpm under 1300>, leaving:<0..1>, gone or returning:<0..1>, not {spin}")),
        }
    }
}

/// `--connect look` and `--connect run`: Help ▸ Connect an Agent… open, having looked for the
/// agents on this computer or connected them.
fn start_connect(app: &mut App, how: Option<&str>) {
    match how {
        Some("look") => app.command(menus::CONNECT_AGENT),
        Some("run") => app.connecting.open_and_connect(),
        Some(other) => app.problem = Some(format!("--connect takes look or run, not {other}")),
        None => {}
    }
}

/// `--new-window` and `--draw-window`: a second window from the start, and which window the
/// main one draws for a picture.
fn start_windows(app: &mut App, new_window: bool, draw_window: Option<usize>) {
    if new_window {
        app.command(menus::NEW_WINDOW);
    }
    app.draw_window = draw_window;
}

/// The window, as `bios` runs it: the command line read, the settings and the recent projects
/// loaded, and the window open until it is closed.
pub fn run() -> eframe::Result {
    bios_update::set_up(bios_update::After::ThisWindow);
    bios_engine::report::set_up();
    bios_engine::join::set_up();
    bios_ui::picture::set_up();
    let mut args = std::env::args().skip(1);
    let (mut path, mut shot, mut open, mut search, mut after, mut window_menu) = (None, None, None, None, 0.0, false);
    let mut hide_panel = false;
    let (mut select, mut caret, mut asking, mut feature, mut find) = (None, None, None, None, None);
    let (mut app_menu, mut acts, mut layers) = (false, false, Vec::new());
    let (mut place, mut build_inserts, mut build_folder, mut build_compute) = (None, None, None, false);
    let mut build_job: Option<String> = None;
    let mut build_child: Option<String> = None;
    let mut build_stage: Option<String> = None;
    let mut build_step: Option<usize> = None;
    let mut build_zoom: Option<i64> = None;
    let (mut build_fill, mut build_after) = (false, false);
    let mut build_file = None;
    let (mut binder, mut hover) = (None, None);
    let (mut zoom, mut spin, mut focus) = (None, None, None);
    let mut settings = None;
    let mut go_to = None;
    let mut intro = None;
    let mut docs = None;
    let mut report_problem = None;
    let mut connect = None;
    let mut verify_open: Option<String> = None;
    let (mut panel, mut enzyme_search, mut translate) = (None, None, None);
    let (mut drop_files, mut dropping) = (None, false);
    let (mut input, mut record): (Option<String>, Option<String>) = (None, None);
    let (mut new_window, mut draw_window) = (false, None);
    let mut size = [1440.0, 900.0];
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--shot" => shot = args.next().map(PathBuf::from),
            "--open" => open = args.next(),
            "--search" => search = args.next(),
            "--window-menu" => window_menu = true,
            "--hide-panel" => hide_panel = true,
            "--input" => input = args.next(),
            "--new-window" => new_window = true,
            "--draw-window" => draw_window = args.next().and_then(|n| n.parse::<usize>().ok()),
            "--record" => record = args.next(),
            "--select" => select = args.next(),
            "--ask" => asking = args.next(),
            "--feature" => feature = args.next(),
            "--acts" => acts = true,
            "--layer" => layers.extend(args.next()),
            "--find" => find = args.next(),
            "--binder" => binder = args.next(),
            "--hover" => hover = args.next().and_then(|xy| oligos::point(&xy)),
            "--menu" => app_menu = true,
            "--settings" => settings = args.next(),
            "--go-to" => go_to = args.next(),
            "--intro" => intro = args.next(),
            "--docs" => docs = args.next(),
            "--report" => report_problem = args.next(),
            "--connect" => connect = args.next(),
            "--panel" => panel = args.next(),
            "--drop" => drop_files = args.next(),
            "--dropping" => dropping = true,
            "--translate" => translate = args.next(),
            "--enzyme-search" => enzyme_search = args.next(),
            "--caret" => caret = args.next().and_then(|n| n.parse::<usize>().ok()),
            "--place" => place = args.next(),
            "--verify-open" => verify_open = args.next(),
            "--zoom" => zoom = args.next(),
            "--flywheel" => spin = args.next(),
            "--focus" => focus = args.next(),
            "--build-inserts" => build_inserts = args.next(),
            "--build-folder" => build_folder = args.next(),
            "--build-job" => build_job = args.next(),
            "--build-child" => build_child = args.next(),
            "--build-stage" => build_stage = args.next(),
            "--build-step" => build_step = args.next().and_then(|n| n.parse().ok()),
            "--build-zoom" => build_zoom = args.next().and_then(|n| n.parse().ok()),
            "--build-compute" => build_compute = true,
            "--build-file" => build_file = args.next(),
            "--build-fill" => build_fill = true,
            "--build-after" => build_after = true,
            "--size" => size = args.next().and_then(|s| window_size(&s)).unwrap_or(size),
            "--after" => after = args.next().and_then(|s| s.parse::<f64>().ok()).filter(|s| s.is_finite() && *s >= 0.0).unwrap_or(0.0),
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => path = Some(PathBuf::from(arg)),
        }
    }
    // A picture is taken without touching what the person's own Bios remembers.
    let picture = shot.is_some();
    let remembered = if picture { Location::Memory } else { Location::Auto };
    let mut app = App::new(shot, Duration::from_secs_f64(after));
    match script::Script::new(input.as_deref(), record.as_deref()) {
        Ok(script) => app.script = script,
        Err(why) => {
            eprintln!("bios: {why}");
            return Ok(());
        }
    }
    app.ed.oligos.hover_at = hover;
    // A picture or a scripted run never asks the network.
    if !picture && app.script.is_none() {
        app.updates.enable();
    }
    let (store, report) = SettingsStore::<Prefs>::open(remembered);
    if report.has_problems() {
        eprintln!("Bios could not read all of its settings and is using defaults for the rest.");
    }
    // The folders opened lately, beside the settings. A picture works on a copy of the list and
    // opens only what it names, so the page it shows is the person's and nothing is changed.
    app.recents = if picture { Recents::standard_copy() } else { Recents::standard(&store.get().projects.recent) };
    let last = if picture { None } else { app.recents.folders().first().cloned() };
    app.prefs = Some(store);
    app.arrange_from_prefs();
    app.signup_arrive();
    app.signin_resume();
    // With nothing named, Bios opens where it was left.
    if let Some(path) = path.or(last) {
        app.open_path(&path);
    }
    if let Some(wanted) = open {
        let wanted = wanted.trim_end_matches(".gb").to_lowercase();
        let hit = app.listing.iter().find(|l| l.id.as_str() == wanted || label(&l.path).to_lowercase() == wanted || l.name.to_lowercase() == wanted);
        match hit.map(|l| l.id.clone()) {
            Some(id) => app.open_construct(&id),
            None => app.problem = Some(format!("no plasmid called \"{wanted}\" in this project")),
        }
    }
    if let Some(text) = search {
        app.query = text;
    }
    let length = app.opened.as_ref().map_or(0, |o| o.construct.len());
    if let Some(range) = select {
        let ends = range.split_once("..").and_then(|(from, to)| Some((from.trim().parse::<usize>().ok()?, to.trim().parse::<usize>().ok()?)));
        match ends {
            Some((from, to)) if (1..=length).contains(&from) && (1..=length).contains(&to) => {
                if let Some(opened) = app.opened.as_mut() {
                    opened.editing.select(from - 1, to - 1);
                }
                app.show_editing(None, true);
            }
            _ => app.problem = Some(format!("--select takes two bases of the open plasmid, as 120..180; it has {length}")),
        }
    } else if let Some(gap) = caret.filter(|gap| *gap <= length && app.opened.is_some()) {
        if let Some(opened) = app.opened.as_mut() {
            opened.editing.put_caret(gap);
        }
        app.ed.anchor = Some(gap);
        app.show_editing(None, true);
    }
    if let Some(name) = feature {
        let hit = app.opened.as_ref().and_then(|o| {
            o.construct.features.iter().enumerate().find(|(_, f)| f.name.eq_ignore_ascii_case(&name)).map(|(i, f)| (i, f.start, f.end))
        });
        match hit {
            Some((index, start, end)) => {
                app.gesture(rows::Gesture::Span { feature: index, start, end }, 0.0);
                app.ed.cursor.moved = None;
                app.ed.cursor.reveal = Some(start);
                if let Some(card) = app.ed.card.as_mut().filter(|_| acts) {
                    card.acts.open(None);
                }
            }
            None => app.problem = Some(format!("no feature called \"{name}\" in the open plasmid")),
        }
    }
    for label in layers {
        app.ed.pane.layers = app.ed.pane.layers.flipped(&label);
    }
    // The Build place, as a picture can reach it: the place itself, what to put in, whether to
    // design it, and a folder's page.
    match place.as_deref() {
        Some("build") => app.go_to_place(Place::Build),
        Some("verify") => app.go_to_place(Place::Verify),
        Some("edit") | None => {}
        Some(other) => app.problem = Some(format!("--place is edit, build or verify, not \"{other}\"")),
    }
    app.panel_hidden |= hide_panel;
    // Verify's board or an alignment, for a picture.
    verify_open.iter().for_each(|what| app.verify_open(what));
    start_build(
        &mut app,
        BuildStart {
            inserts: build_inserts,
            file: build_file,
            compute: build_compute,
            fill: build_fill,
            after: build_after,
            folder: build_folder,
            job: build_job,
            child: build_child,
            stage: build_stage,
            step: build_step,
            zoom: build_zoom,
        },
    );
    if let Some(range) = binder {
        app.flag_binder(&range);
    }
    start_motion(&mut app, zoom.as_deref(), spin.as_deref(), focus.as_deref());
    app.menu_on_open = app_menu;
    match intro.as_deref() {
        Some("build") => {
            app.go_to_place(Place::Build);
            app.intro_toggle();
        }
        Some("verify") => {
            app.go_to_place(Place::Verify);
            app.intro_toggle();
        }
        Some("welcome") => app.welcome_open(),
        Some("signup") => app.signup_open(),
        Some(other) => app.problem = Some(format!("--intro takes build, verify, welcome or signup, not {other}")),
        None => {}
    }
    if let Some(page) = docs {
        app.docs = Some(bios_ui::docs::Docs::open(Some(page.as_str())));
    }
    report_problem.iter().for_each(|summary| app.reports.open(summary));
    start_connect(&mut app, connect.as_deref());
    if let Some(query) = go_to {
        app.command(menus::QUICK_OPEN);
        if let Some(palette) = app.quick_open.as_mut() {
            palette.query = query;
        }
    }
    match settings.as_deref() {
        Some("appearance") => app.open_settings(bios_ui::settings::Section::Appearance),
        Some("keyboard") => app.open_settings(bios_ui::settings::Section::Keyboard),
        Some("about") => app.open_settings(bios_ui::settings::Section::About),
        Some(other) => app.problem = Some(format!("--settings takes appearance, keyboard or about, not {other}")),
        None => {}
    }
    app.flags(side::Flags { dropping, drop_files, panel, translate, enzyme_search });
    start_windows(&mut app, new_window, draw_window);
    if let Some(query) = find.filter(|_| app.opened.is_some()) {
        app.island_search(&query);
    }
    match asking.as_deref() {
        Some("feature") => app.command(menus::NEW_FEATURE),
        Some("primer") => app.command(menus::NEW_PRIMER),
        Some(other) => app.problem = Some(format!("--ask takes feature or primer, not {other}")),
        None => {}
    }
    let options = eframe::NativeOptions {
        viewport: with_app_icon(egui::ViewportBuilder::default())
            .with_title("Bios")
            // No native title bar (the web desktop build's `titleBarStyle: "hidden"`, main.cjs): the
            // window's content runs to its top edge, the traffic lights sit inside the 38pt head and
            // the head's empty part is the window's drag handle.
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_inner_size(size)
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true)
            .with_app_id(APP_ID),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            if !window_menu {
                app.menus = system_menus(&cc.egui_ctx, app.menu_state(), &app.recent(), &app.shortcuts()).map_or(Menus::Window, Menus::System);
            }
            Ok(Box::new(app))
        }),
    )
}

/// What the map and the rows of an editor pane lay out in: the pane less the side panel's strip
/// on the right when one is open. Find takes the tool row's place at the foot, so it takes nothing.
/// Where the editor's top right stands when there is no tab strip over it: a band as tall as the
/// strip along the top of `cell`.
pub(crate) fn top_band(cell: Rect) -> Rect {
    Rect::from_min_size(cell.min, vec2(cell.width(), theme::TOKENS.size.head_h + 2.0 * theme::TOKENS.contents.inset))
}

fn content_rect(pane: Rect, side: bool) -> Rect {
    let right = if side { pane.right() - bios_ui::side_panel::WIDTH - 24.0 } else { pane.right() };
    Rect::from_min_max(pane.min, pos2(right.max(pane.left()), pane.bottom()))
}

/// What Find searched for, as one of its fits lays it on the plasmid (`App::searched_oligo`).
struct Searched {
    forward: bool,
    bases: String,
}

#[cfg(test)]
mod tests;
