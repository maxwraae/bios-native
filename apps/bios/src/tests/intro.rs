//! How a place works: its sheet opens by itself once, and on ⌘/ after that.

use std::time::Duration;

use bios_ui::intro::Welcomed;
use bios_ui::sidebar::Place;
use craft_dialogs::Answer;
use craft_settings::{Location, SettingsStore};

use crate::prefs::Prefs;
use crate::{App, Then, menus};

#[test]
fn a_places_sheet_opens_by_itself_the_first_time_only_and_on_the_key_after() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.command(menus::INTRO);
    assert_eq!(app.intro, None, "Edit has no sheet");
    app.command(menus::PLACE_BUILD);
    assert_eq!(app.intro, Some(Place::Build), "first visit");
    app.command(menus::INTRO);
    assert_eq!(app.intro, None, "the key shuts it");
    app.command(menus::PLACE_EDIT);
    app.command(menus::PLACE_BUILD);
    assert_eq!(app.intro, None, "seen once, it waits to be asked");
    app.command(menus::INTRO);
    assert_eq!(app.intro, Some(Place::Build));
    app.command(menus::PLACE_VERIFY);
    assert_eq!(app.intro, Some(Place::Verify), "Verify has its own first time");
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["build", "verify"]);
}

fn first_run() -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app
}

/// A first launch opens the first screen, the sign-up beside a welcome; the welcome sheet waits
/// under Help.
#[test]
fn the_welcome_sheet_waits_under_help_and_a_first_run_opens_the_first_screen_instead() {
    let mut app = first_run();
    app.signup_arrive();
    assert!(app.welcome.is_none(), "the four things to know no longer open by themselves");
    assert!(app.signups.is_open(), "the first screen does");
    app.signed_up(bios_ui::signup::SignedUp::Skip);
    app.command(menus::WELCOME);
    assert!(app.welcome.is_some(), "Help > How Bios Works");
    assert!(app.prefs.as_ref().unwrap().get().intro_seen.is_empty(), "opening alone does not mark it seen");
    app.welcomed(Welcomed::Close);
    assert!(app.welcome.is_none());
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["welcome"]);
    assert!(!app.signups.is_open(), "the sign-up was answered, so nothing follows");
}

#[test]
fn the_menu_and_the_key_on_the_projects_page_reopen_the_welcome_sheet() {
    let mut app = first_run();
    app.command(menus::WELCOME);
    assert!(app.welcome.is_some(), "Help > How Bios Works");
    app.command(menus::WELCOME);
    assert!(app.welcome.is_none());
    app.command(menus::INTRO);
    assert!(app.welcome.is_some(), "⌘/ on the projects page");
    app.command(menus::INTRO);
    assert!(app.welcome.is_none());
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["welcome"], "seen once is remembered once");
}

#[test]
fn the_welcome_sheet_copies_the_connect_line_and_its_tiles_close_it() {
    let mut app = first_run();
    app.welcome_open();
    app.welcomed(Welcomed::Copy);
    let line = app.to_clipboard.take().unwrap();
    assert!(line.starts_with("claude mcp add --scope user bios -- \"") && line.ends_with("\" mcp"), "{line}");
    assert!(line.contains(&bios_engine::connect::Os::here().program("bios-cli")), "{line}");
    assert_eq!(app.welcome.map(|w| w.copied), Some(true));
    app.welcomed(Welcomed::OpenFolder);
    assert!(app.welcome.is_none(), "Open folder shuts it and asks for a folder");
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["welcome"]);
}
