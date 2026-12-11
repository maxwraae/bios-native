//! Moving between Projects, Edit, Build and Verify: each place keeps its own spot per project, and
//! the dock's places go from Projects into the project opened last.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::dock::Item;
use bios_ui::sidebar::Place;
use craft_dialogs::Answer;
use craft_settings::{Location, SettingsStore};
use serde_json::json;

use crate::prefs::Prefs;
use crate::verify::Screen;
use crate::{App, Then};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

/// A window that remembers, with a project at `root` holding pUC19 and wrap_demo, a build and a
/// verification.
fn lab(root: &Path) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.answered(Then::NewProject, Answer::Paths(vec![root.to_path_buf()]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb"), fixture("wrap_demo.gb")]));
    let session = app.session.as_ref().expect("a project");
    session.execute("create_build", &json!({ "folder": "pUC19 builds", "parent": "pUC19", "where": "1200|1201" })).unwrap();
    session.execute("create_verification", &json!({ "name": "Plate 1" })).unwrap();
    app.refresh();
    app
}

fn id_of(app: &App, name: &str) -> bios_project::ConstructId {
    app.listing.iter().find(|l| l.name == name).map(|l| l.id.clone()).expect(name)
}

fn front(app: &App) -> Option<String> {
    app.opened.as_ref().map(|o| o.construct.name.clone())
}

/// EACH PLACE REMEMBERS ITS OWN SPOT, while you move between them and when you come back to the
/// project from Projects: Edit its tabs and the one in front, Build the build open, Verify the run.
#[test]
fn every_place_comes_back_as_it_was_left_within_the_project_and_after_leaving_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lab");
    let mut app = lab(&root);
    let (puc, wrap) = (id_of(&app, "pUC19"), id_of(&app, "wrap_demo"));
    app.open_construct(&puc);
    app.open_construct(&wrap);
    let tabs = app.ed.tabs.clone();
    assert_eq!(tabs.len(), 2);

    app.dock_pressed(Item::Place(Place::Build));
    assert_eq!(app.place, Place::Build);
    app.show_build("pUC19 builds");
    app.dock_pressed(Item::Place(Place::Verify));
    app.verify_open("Plate 1");

    // Back in Edit: the tabs exactly as they were, the same one in front.
    app.dock_pressed(Item::Place(Place::Edit));
    assert_eq!((app.ed.tabs.clone(), front(&app)), (tabs.clone(), Some("wrap_demo".into())));
    // Build still on its build, Verify on its run.
    app.dock_pressed(Item::Place(Place::Build));
    assert_eq!(app.build.job_open(), Some("pUC19 builds"));
    app.dock_pressed(Item::Place(Place::Verify));
    assert_eq!(app.verify.screen, Screen::Board("Plate 1".into()));

    // Out to Projects from Verify, and back in by opening the project: Edit, as it was left.
    app.dock_pressed(Item::Projects);
    assert!(app.session.is_none());
    app.open_project(&root);
    assert_eq!(app.place, Place::Edit, "opening a project lands in Edit");
    assert_eq!((app.ed.tabs.clone(), front(&app)), (tabs, Some("wrap_demo".into())));
    app.dock_pressed(Item::Place(Place::Build));
    assert_eq!(app.build.job_open(), Some("pUC19 builds"), "Build's build came back");
    app.dock_pressed(Item::Place(Place::Verify));
    assert_eq!(app.verify.screen, Screen::Board("Plate 1".into()), "Verify's run came back");
    // Written down between launches, too.
    app.remember_modes();
    let modes = app.prefs.as_ref().unwrap().get().projects.modes.values().next().cloned().unwrap();
    assert_eq!((modes.place.as_str(), modes.build.as_deref(), modes.verify.as_deref()), ("verify", Some("pUC19 builds"), Some("Plate 1")));
}

/// FROM PROJECTS, A PLACE OPENS THE PROJECT OPENED LAST, in that place where it was left; with no
/// project opened yet, there is nothing to go into.
#[test]
fn from_projects_the_dock_s_places_open_the_last_project() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("First");
    let last = dir.path().join("Last");
    let mut app = lab(&first);
    app.answered(Then::NewProject, Answer::Paths(vec![last.clone()]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb")]));
    let puc = id_of(&app, "pUC19");
    app.open_construct(&puc);
    app.dock_pressed(Item::Projects);
    assert!(app.session.is_none());

    app.dock_pressed(Item::Place(Place::Edit));
    let open = app.session.as_ref().map(|s| s.project().root().canonicalize().unwrap());
    assert_eq!(open, Some(last.canonicalize().unwrap()), "the project opened last");
    assert_eq!((app.place, front(&app)), (Place::Edit, Some("pUC19".into())), "in Edit, on the plasmid left open there");

    // Build from Projects goes into the same project, in Build; so does its chord (⌥⌘2).
    app.dock_pressed(Item::Projects);
    app.dock_pressed(Item::Place(Place::Build));
    assert_eq!(app.place, Place::Build);
    app.dock_pressed(Item::Projects);
    assert!(app.menu_state().places, "the chords can run from Projects");
    app.command(crate::menus::PLACE_VERIFY);
    assert_eq!((app.session.is_some(), app.place), (true, Place::Verify));

    // A window that has never opened a project goes nowhere.
    let mut fresh = App::new(None, Duration::ZERO);
    assert!(fresh.last_project().is_none());
    fresh.dock_pressed(Item::Place(Place::Edit));
    assert!(fresh.session.is_none());
    assert!(!fresh.menu_state().places, "nor can the chords");
}

/// A PROJECT PICKED FROM THE NAME'S MENU opens in the place the window is in, where that place
/// was left in it; the menu checks the project open now.
#[test]
fn a_project_from_the_name_s_menu_opens_in_the_place_you_are_in() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("A");
    let b = dir.path().join("B");
    let mut app = lab(&b);
    app.dock_pressed(Item::Place(Place::Build));
    app.show_build("pUC19 builds");
    app.answered(Then::NewProject, Answer::Paths(vec![a.clone()]));
    assert_eq!(app.place, Place::Edit, "a new project opens in Edit");

    app.dock_pressed(Item::Place(Place::Build));
    let projects = app.menu_projects();
    assert_eq!(projects.iter().map(|(_, n, current)| (n.as_str(), *current)).collect::<Vec<_>>(), [("A", true), ("B", false)]);
    app.name_pressed(bios_ui::sidebar::Pressed::Open(1), &projects);
    let open = app.session.as_ref().map(|s| s.project().name().to_string());
    assert_eq!((open.as_deref(), app.place), (Some("B"), Place::Build));
    assert_eq!(app.build.job_open(), Some("pUC19 builds"), "B's Build, where it was left");
}
