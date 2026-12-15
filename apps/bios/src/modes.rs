//! Moving between Projects, Edit, Build and Verify: the dock at the foot of the work column, the
//! project's name opening the projects opened lately, and each project remembering where it was
//! left in every place (the v1 redesign, 2026-12-10).
//!
//! EACH PLACE REMEMBERS ITS OWN SPOT PER PROJECT. Edit is its tabs and the one in front, kept as
//! they always were (`session_restore.rs`); Build is the build open; Verify the run open. Coming
//! back to a project, from Projects or from its name's menu, puts every place back as it was, so
//! switching to Build and back to Edit finds Edit exactly as it was left.

use std::path::{Path, PathBuf};

use bios_ui::dock::{self, Item};
use bios_ui::sidebar::{self, Place};
use egui::Rect;

use crate::prefs::{self, Modes};
use crate::verify::Screen;
use crate::{App, menus};

fn place_name(place: Place) -> String {
    place.label().to_lowercase()
}

fn key_of(root: &Path) -> String {
    root.canonicalize().unwrap_or_else(|_| root.to_path_buf()).display().to_string()
}

impl App {
    /// Where the open project is now, in every place but Edit.
    fn modes_now(&self) -> Modes {
        let verify = match &self.verify.screen {
            Screen::Front => None,
            Screen::Board(folder) => Some(folder.clone()),
            Screen::Alignment { folder, name, .. } => Some(format!("{folder}::{name}")),
        };
        Modes { place: place_name(self.place), build: self.build.job_open().or_else(|| self.build.folder_open()).map(str::to_string), verify }
    }

    /// Remembers where the open project is in each place, when it changed.
    pub(crate) fn remember_modes(&mut self) {
        // The main window's places are the ones that come back, as its tabs are.
        if self.here != egui::ViewportId::ROOT {
            return;
        }
        let Some(root) = self.session.as_ref().map(|s| s.project().root().to_path_buf()) else {
            return;
        };
        let now = self.modes_now();
        // Asked every frame: only a change goes on.
        let seen = Some((root.clone(), now.clone()));
        if self.modes_seen == seen {
            return;
        }
        self.modes_seen = seen;
        let key = key_of(&root);
        if let Some(store) = &mut self.prefs
            && store.get().projects.modes.get(&key) != Some(&now)
        {
            store.update(|prefs| {
                prefs.projects.modes.insert(key, now);
            });
        }
    }

    /// Puts Build and Verify back where the project at `root` left them. A build or a run that
    /// is gone since is skipped in silence.
    pub(crate) fn restore_modes(&mut self, root: &Path) {
        let key = key_of(root);
        let Some(saved) = self.prefs.as_ref().and_then(|store| store.get().projects.modes.get(&key).cloned()) else {
            return;
        };
        if let Some(folder) = saved.build.filter(|f| self.folder_kinds.iter().any(|(k, kind)| k == f && (kind == "job" || kind == "build"))) {
            self.show_build(&folder);
        }
        if let Some(run) = saved.verify {
            // `verify_open` reads every verification first and goes back to the front door when
            // the one named is not among them.
            self.verify_open(&run);
            let folder = run.split_once("::").map_or(run.as_str(), |(f, _)| f);
            let here = matches!(&self.verify.screen, Screen::Board(f) | Screen::Alignment { folder: f, .. } if f == folder);
            if !here {
                self.verify.screen = Screen::Front;
            }
        }
    }

    /// Carries what was remembered of a project from its old folder to the one it was renamed or
    /// moved to.
    pub(crate) fn carry_memory(&mut self, from: &Path, to: &Path) {
        let (from, to) = (key_of(from), key_of(to));
        if let Some(store) = &mut self.prefs {
            store.update(|prefs| {
                let projects = &mut prefs.projects;
                if let Some(tabs) = projects.open_tabs.remove(&from) {
                    projects.open_tabs.insert(to.clone(), tabs);
                }
                if let Some(modes) = projects.modes.remove(&from) {
                    projects.modes.insert(to.clone(), modes);
                }
                if let Some(shut) = projects.shut_folders.remove(&from) {
                    projects.shut_folders.insert(to, shut);
                }
            });
        }
    }

    /// Opens the project at `root` and goes to `place` in it, where that place was left.
    pub(crate) fn open_project_in(&mut self, root: &Path, place: Place) {
        self.open_project(root);
        if self.session.is_some() && place != Place::Edit {
            self.go_to_place(place);
        }
    }

    /// The project opened last that is still there: where the dock's places go from Projects.
    pub(crate) fn last_project(&self) -> Option<PathBuf> {
        self.recents.folders().into_iter().find(|root| root.is_dir())
    }

    /// The projects the name's menu offers: the ones opened lately that are still there, the
    /// latest first, each with whether it is the one open now.
    pub(crate) fn menu_projects(&self) -> Vec<(PathBuf, String, bool)> {
        let here = self.session.as_ref().map(|s| key_of(s.project().root()));
        self.recents
            .folders()
            .into_iter()
            .filter(|root| root.is_dir())
            .take(prefs::RECENT)
            .map(|root| {
                let name = root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
                let current = here.as_deref() == Some(key_of(&root).as_str());
                (root, name, current)
            })
            .collect()
    }

    /// A project picked from the name's menu opens in the place the window is in.
    pub(crate) fn switch_project(&mut self, root: &Path) {
        let place = self.place;
        self.open_project_in(root, place);
    }

    /// The dock item you are in, and whether Undo and Redo stand at the band's right end (while a
    /// plasmid is open in Edit).
    pub(crate) fn dock_shows(&self) -> (Item, bool) {
        let current = if self.session.is_some() { Item::Place(self.place) } else { Item::Projects };
        (current, self.place == Place::Edit && self.opened.is_some())
    }

    /// The dock at the foot of the work column `work`, and what pressing it does.
    pub(crate) fn dock(&mut self, ui: &mut egui::Ui, work: Rect) {
        let (current, history) = self.dock_shows();
        let places = self.session.is_some() || self.last_project().is_some();
        // Every page the dock stands on is white: the editor, Build and its stage, Verify and the
        // projects page.
        let ground = bios_ui::theme::TOKENS.color.cell;
        if let Some(item) = dock::show(ui, work, dock::Dock { current, places, ground }) {
            self.dock_pressed(item);
        }
        // Undo and Redo at the band's right end, left of a side panel when one is open.
        if history {
            let work = self.island_area(work);
            let state = self.menu_state();
            let keys = self.shortcuts();
            let platform = craft_keymap::egui::platform(ui.ctx());
            let said = |command: &str| keys.chord(command).map(|chord| chord.display(platform)).unwrap_or_default();
            let (undo, redo) = (said(menus::UNDO), said(menus::REDO));
            match dock::history(ui, work, state.undo, state.redo, &undo, &redo) {
                Some(dock::History::Undo) => self.command(menus::UNDO),
                Some(dock::History::Redo) => self.command(menus::REDO),
                None => {}
            }
        }
    }

    /// What pressing one of the dock's items does: Projects leaves the project; a place goes there
    /// in the project, or from Projects into the project opened last, where that place was left.
    pub(crate) fn dock_pressed(&mut self, item: Item) {
        match (item, self.session.is_some()) {
            (Item::Projects, true) => self.leave_project(),
            (Item::Projects, false) => {}
            (Item::Place(place), true) => self.go_to_place(place),
            (Item::Place(place), false) => {
                if let Some(root) = self.last_project() {
                    self.open_project_in(&root, place);
                }
            }
        }
    }

    /// The sidebar's name pressed something in its menu, or was retyped.
    pub(crate) fn name_pressed(&mut self, pressed: sidebar::Pressed, projects: &[(PathBuf, String, bool)]) {
        match pressed {
            sidebar::Pressed::Open(i) => {
                if let Some((root, _, _)) = projects.get(i) {
                    let root = root.clone();
                    self.switch_project(&root);
                }
            }
            sidebar::Pressed::AllProjects => self.leave_project(),
            sidebar::Pressed::Rename(name) => self.rename_open_project(&name),
            _ => {}
        }
    }
}
