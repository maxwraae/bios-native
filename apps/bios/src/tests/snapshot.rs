//! The screens `examples/snapshot.rs` takes pictures of: each one reaches the state it says it
//! shows, and draws without a window. The pictures themselves need a GPU; this does not.

use std::path::{Path, PathBuf};

use bios_layout::pane::Focus;
use bios_ui::sidebar::Place;

use crate::snapshot::{self, Screen};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

fn screens() -> (tempfile::TempDir, Vec<Screen>) {
    let dir = tempfile::tempdir().unwrap();
    let screens = snapshot::screens(dir.path(), &[fixture("pUC19.gb"), fixture("gfp.fasta")]).unwrap();
    (dir, screens)
}

#[test]
fn every_screen_is_in_the_state_it_says_it_shows() {
    let (_dir, screens) = screens();
    let names: Vec<&str> = screens.iter().map(|s| s.name).collect();
    assert_eq!(
        names,
        [
            "projects",
            "projects-empty",
            "edit",
            "edit-feature",
            "contents",
            "contents-enzymes",
            "dots-menu",
            "edit-map-only",
            "edit-rows-only",
            "changes",
            "build",
            "build-front",
            "verify",
            "settings",
            "sidebar",
            "builds",
            "verifications",
            "sidebar-shut",
            "deleted",
            "sidebar-away",
            "search",
            "hover",
            "new-menu",
            "dock-build",
            "dock-verify",
            "project-menu",
            "island-rest",
            "island-typing",
            "island-sequence",
            "island-match",
            "island-selection",
            "island-agent",
            "island-contents",
            "island-primers",
            "island-enzymes"
        ]
    );
    for screen in &screens {
        let app = &screen.app;
        let open = app.opened.as_ref().map(|o| o.construct.name.as_str());
        match screen.name {
            "projects" => assert!(app.session.is_none() && app.recents.folders().len() == 1, "the page, with the sample project on it"),
            "projects-empty" => assert!(app.session.is_none() && app.recents.folders().is_empty(), "the page, with nothing on it"),
            "build-front" => assert!(app.place == Place::Build && app.build.job_open().is_none(), "Build with no build open"),
            "edit" => assert_eq!((app.place, open, app.ed.card.is_some()), (Place::Edit, Some("pUC19"), false)),
            // pUC19's first coding feature.
            "edit-feature" => assert_eq!(app.ed.card.as_ref().map(|card| card.was.name.as_str()), Some("lacZ alpha")),
            "contents" | "contents-enzymes" | "dots-menu" | "edit-map-only" | "edit-rows-only" => editor_state(screen.name, app),
            "changes" => assert!(app.changes_shown),
            "build" => assert!(app.place == Place::Build && app.build.job_open().is_some(), "a build is open, not the empty place"),
            "verify" => assert_eq!(app.place, Place::Verify),
            "settings" => assert!(app.settings.is_some()),
            "sidebar" => assert!(
                app.place == Place::Edit && app.listing.iter().any(|l| l.path.starts_with("AAV GFP constructs for the second round of cloning")),
                "the sample plasmids sorted into folders"
            ),
            "builds" => {
                assert!(app.place == Place::Build && app.build.job_open().is_some() && app.listing.len() > 1, "a build open with lines in its table")
            }
            "verifications" => assert_eq!(app.place, Place::Verify),
            "sidebar-shut" => {
                assert!(
                    app.place == Place::Edit && app.listing.iter().any(|l| l.path.starts_with("AAV GFP constructs for the second round of cloning")),
                    "Edit, with folders to shut"
                )
            }
            "deleted" => assert!(app.place == Place::Edit && app.nav.showing_deleted()),
            "sidebar-away" => assert!(app.place == Place::Edit && app.panel_hidden),
            "search" => assert!(app.quick_open.as_ref().is_some_and(|p| p.query == "lac")),
            "new-menu" => assert_eq!(app.place, Place::Edit),
            "hover" => assert!(app.place == Place::Edit && screen.pointer.is_some()),
            "dock-build" => assert!(app.place == Place::Build && app.build.job_open().is_none(), "Build with nothing open"),
            "dock-verify" => assert_eq!(app.place, Place::Verify),
            "project-menu" => assert!(app.head.menu_open() && app.menu_projects().len() == 2, "the menu open, with two projects"),
            name if name.starts_with("island-") => island_state(name, app),
            other => panic!("{other} is not checked here"),
        }
    }
}

/// The editor's v1 states: Contents, its enzymes, the "•••" menu and the divider shut either way.
fn editor_state(name: &str, app: &crate::App) {
    match name {
        "contents" => {
            let lacz = app.opened.as_ref().and_then(|o| o.construct.features.iter().find(|f| f.name == "lacZ alpha")).map(|f| (f.start, f.end));
            assert_eq!(app.ed.pane.side, Some(bios_ui::side_panel::Side::Contents));
            assert_eq!(app.ed.cursor.selection, lacz, "lacZ alpha's bases chosen");
        }
        "contents-enzymes" => {
            assert_eq!(app.ed.pane.side, Some(bios_ui::side_panel::Side::Enzymes));
            assert_eq!(app.ed.pane.cut_view.limit, Some(2));
            assert_eq!(app.ed.pane.enzymes_panel.picked, Some(("PvuII", 0)));
            // PvuII's first site, CAGCTG at 306.
            assert_eq!(app.ed.cursor.selection, Some((305, 310)));
        }
        "dots-menu" => assert_eq!(app.ed.pane.panel, Some(bios_ui::editor_top::Popover::Menu)),
        "edit-map-only" => assert_eq!(app.ed.pane.focus, Focus::Map),
        "edit-rows-only" => assert_eq!(app.ed.pane.focus, Focus::Sequence),
        other => panic!("{other} is not an editor state"),
    }
}

#[test]
fn every_screen_draws_without_a_window() {
    let (_dir, mut screens) = screens();
    for screen in &mut screens {
        let ctx = egui::Context::default();
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        // The first frame sets the fonts; the ones after draw.
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen_rect), ..egui::RawInput::default() };
            ctx.run_ui(input, |ui| screen.draw(ui)).drop_without_applying_deltas();
        }
        assert!(screen.app.problem.is_none(), "{}: {:?}", screen.name, screen.app.problem);
    }
}

#[test]
fn the_sample_project_is_made_only_in_a_folder_that_does_not_have_one() {
    let (dir, _screens) = screens();
    let again = snapshot::screens(dir.path(), &[fixture("pUC19.gb")]).map(|_| ()).unwrap_err();
    assert!(again.contains("already exists"), "{again}");
}

/// What each of the island's screens shows.
fn island_state(name: &str, app: &crate::App) {
    match name {
        "island-rest" => assert!(!app.isle.island.is_open() && app.isle.island.message().is_none() && app.ed.cursor.selection.is_none()),
        "island-typing" => assert!(app.isle.island.is_open() && app.isle.island.query == "eco"),
        "island-sequence" => {
            assert!(app.isle.island.is_open() && app.isle.island.query == "CAGCTGGCGAAAG");
            assert!(app.island_searching(), "bases keep the island small");
        }
        "island-match" => {
            assert!(app.isle.stepping && app.ed.cursor.selection == Some((920, 932)), "the third place, 921–933, selected")
        }
        "island-selection" => assert_eq!(app.ed.cursor.selection, Some((145, 468))),
        "island-agent" => assert!(matches!(app.isle.island.message(), Some(bios_ui::island::Message::Agent(_)))),
        "island-contents" => assert!(app.isle.island.is_open() && app.isle.island.list.is_none() && app.isle.island.query.is_empty()),
        "island-primers" => {
            assert_eq!(app.isle.island.list, Some(bios_ui::island::List::Primers));
            let own = app.opened.as_ref().and_then(|o| o.construct.features.iter().find(|f| f.name == "M13 rev*"));
            assert!(own.is_some_and(|f| f.note("sequence").is_some()), "the primer with a changed base keeps its own bases");
        }
        "island-enzymes" => assert_eq!(app.isle.island.list, Some(bios_ui::island::List::Enzymes)),
        other => panic!("{other} is not checked here"),
    }
}
