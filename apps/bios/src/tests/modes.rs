//! Moving between Projects and Edit: a project keeps its tabs, and the dock's Edit goes from
//! Projects into the project opened last. (Build and Verify, and the versions of these tests that
//! moved through them, are parked in extras/ui/app/tests/.)

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::dock::Item;
use bios_ui::sidebar::Place;
use craft_dialogs::Answer;
use craft_settings::{Location, SettingsStore};

use crate::prefs::Prefs;
use crate::{App, Then};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

/// A window that remembers, with a project at `root` holding pUC19 and wrap_demo.
fn lab(root: &Path) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.answered(Then::NewProject, Answer::Paths(vec![root.to_path_buf()]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb"), fixture("wrap_demo.gb")]));
    app.refresh();
    app
}

fn id_of(app: &App, name: &str) -> bios_project::ConstructId {
    app.listing.iter().find(|l| l.name == name).map(|l| l.id.clone()).expect(name)
}

fn front(app: &App) -> Option<String> {
    app.opened.as_ref().map(|o| o.construct.name.clone())
}

/// EDIT COMES BACK AS IT WAS LEFT when you come back to the project from Projects: its tabs and
/// the one in front.
#[test]
fn edit_comes_back_as_it_was_left_after_leaving_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lab");
    let mut app = lab(&root);
    let (puc, wrap) = (id_of(&app, "pUC19"), id_of(&app, "wrap_demo"));
    app.open_construct(&puc);
    app.open_construct(&wrap);
    let tabs = app.ed.tabs.clone();
    assert_eq!(tabs.len(), 2);

    app.dock_pressed(Item::Projects);
    assert!(app.session.is_none());
    app.open_project(&root);
    assert_eq!(app.place, Place::Edit, "opening a project lands in Edit");
    assert_eq!((app.ed.tabs.clone(), front(&app)), (tabs, Some("wrap_demo".into())));
    // Written down between launches, with no other place to remember.
    app.remember_modes();
    let modes = app.prefs.as_ref().unwrap().get().projects.modes.values().next().cloned().unwrap();
    assert_eq!((modes.place.as_str(), modes.build.as_deref(), modes.verify.as_deref()), ("edit", None, None));
}

/// FROM PROJECTS, EDIT OPENS THE PROJECT OPENED LAST, where it was left; with no project opened
/// yet, there is nothing to go into.
#[test]
fn from_projects_the_dock_s_edit_opens_the_last_project() {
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

    // A window that has never opened a project goes nowhere.
    let mut fresh = App::new(None, Duration::ZERO);
    assert!(fresh.last_project().is_none());
    fresh.dock_pressed(Item::Place(Place::Edit));
    assert!(fresh.session.is_none());
}

/// A PROJECT PICKED FROM THE NAME'S MENU opens in Edit; the menu checks the project open now.
#[test]
fn a_project_from_the_name_s_menu_opens_in_edit() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("A");
    let b = dir.path().join("B");
    let mut app = lab(&b);
    app.answered(Then::NewProject, Answer::Paths(vec![a.clone()]));
    assert_eq!(app.place, Place::Edit, "a new project opens in Edit");

    let projects = app.menu_projects();
    assert_eq!(projects.iter().map(|(_, n, current)| (n.as_str(), *current)).collect::<Vec<_>>(), [("A", true), ("B", false)]);
    app.name_pressed(bios_ui::sidebar::Pressed::Open(1), &projects);
    let open = app.session.as_ref().map(|s| s.project().name().to_string());
    assert_eq!((open.as_deref(), app.place), (Some("B"), Place::Edit));
}
