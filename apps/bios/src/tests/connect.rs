//! Help ▸ Connect an Agent… and Connect on the welcome sheet: the sheet looks for the agents, and
//! Connect runs the engine's `connect_agents`, here on a made-up computer in a temporary folder.

use std::path::Path;
use std::time::Duration;

use bios_engine::connect::{Os, Places, Status};
use bios_ui::connect_sheet;
use bios_ui::intro::Welcomed;
use craft_settings::{Location, SettingsStore};

use crate::prefs::Prefs;
use crate::{App, menus};

/// A Mac whose home is `home`, with the Claude app's folder and nothing else, and a `bios-cli`.
fn computer(home: &Path) -> Places {
    std::fs::create_dir_all(home.join("Library/Application Support/Claude")).unwrap();
    std::fs::create_dir_all(home.join("app")).unwrap();
    std::fs::write(home.join("app/bios-cli"), "").unwrap();
    Places { home: Some(home.to_path_buf()), cli: Some(home.join("app/bios-cli")), ..Places::empty(Os::Mac) }
}

fn config(home: &Path) -> std::path::PathBuf {
    home.join("Library/Application Support/Claude/claude_desktop_config.json")
}

#[test]
fn help_connect_an_agent_looks_first_and_connects_on_connect() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.connecting.places = Some(computer(dir.path()));
    app.command(menus::CONNECT_AGENT);
    assert!(app.connecting.sheet.as_ref().is_some_and(|s| s.busy), "it looks as it opens");
    app.connecting.wait();
    let sheet = app.connecting.sheet.as_ref().unwrap();
    let found = sheet.found.as_ref().expect("the look answered");
    assert!(found.dry_run);
    assert_eq!(found.agents.iter().find(|a| a.agent == "Claude app").unwrap().status, Status::Found);
    assert_eq!(connect_sheet::row_text(&found.agents[0]), "Not on this computer");
    assert!(!config(dir.path()).exists(), "looking changes nothing");

    app.connecting.run(false);
    app.connecting.wait();
    let found = app.connecting.sheet.as_ref().unwrap().found.as_ref().unwrap();
    assert!(!found.dry_run);
    let claude_app = found.agents.iter().find(|a| a.agent == "Claude app").unwrap();
    assert_eq!(claude_app.status, Status::Connected);
    assert_eq!(connect_sheet::row_text(claude_app), "Connected. Quit it (Cmd-Q) and open it again.");
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config(dir.path())).unwrap()).unwrap();
    assert_eq!(written["mcpServers"]["bios"]["args"], serde_json::json!(["mcp"]));
}

/// A first launch: settings to remember things in, nothing answered yet, and the computer's
/// agents made up in `home`.
fn first_run(home: &Path) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.connecting.places = Some(computer(home));
    app
}

#[test]
fn connect_on_the_welcome_sheet_shuts_it_and_connects() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    assert!(app.welcome.is_none(), "it makes way for the connect sheet");
    assert!(!app.signups.is_open(), "one sheet at a time: the sign-up waits for this one");
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["welcome"]);
    app.connecting.wait();
    let found = app.connecting.sheet.as_ref().unwrap().found.as_ref().unwrap();
    assert!(!found.dry_run, "no look first: Connect was pressed");
    assert!(config(dir.path()).is_file());
}

/// A sign-up never answered follows the welcome sheet: Connect on the welcome sheet puts its own
/// sheet in between, and the sign-up comes once that is closed.
#[test]
fn after_connect_from_the_welcome_sheet_done_brings_the_sign_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.connecting.is_open());
    assert!(app.signups.is_open(), "the sign-up follows, as it would have after the welcome sheet");

    // Cancel, before the connecting has answered, closes it the same way.
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    assert!(app.signups.is_open());
}

#[test]
fn help_connect_an_agent_never_brings_the_sign_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    assert_eq!(app.prefs.as_ref().unwrap().get().news, crate::prefs::News::Unanswered);
    app.command(menus::CONNECT_AGENT);
    app.connecting.wait();
    app.connecting.run(false);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.connecting.is_open());
    assert!(!app.signups.is_open(), "only the welcome sheet's Connect leads on to it");

    // Nor does it once the welcome sheet's own turn is over: Connect from the welcome sheet,
    // the sign-up skipped, then Help > Connect an Agent later.
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    app.signed_up(bios_ui::signup::SignedUp::Skip);
    app.command(menus::CONNECT_AGENT);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.signups.is_open());
}

#[test]
fn a_sign_up_already_answered_is_not_asked_again_after_connect() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    if let Some(store) = &mut app.prefs {
        store.update(|prefs| prefs.news = crate::prefs::News::Skipped);
    }
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    assert!(!app.signups.is_open());
}

#[test]
fn a_computer_with_no_bios_cli_says_why_in_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.connecting.places = Some(Places { cli: None, ..computer(dir.path()) });
    app.command(menus::CONNECT_AGENT);
    app.connecting.wait();
    let sheet = app.connecting.sheet.as_ref().unwrap();
    assert!(!sheet.busy);
    assert!(sheet.problem.as_deref().is_some_and(|p| p.contains("no bios-cli")), "{:?}", sheet.problem);
}
