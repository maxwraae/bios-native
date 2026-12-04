//! The screens `examples/snapshot.rs` takes pictures of: each one reaches the state it says it
//! shows, and draws without a window. The pictures themselves need a GPU; this does not.

use std::path::{Path, PathBuf};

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
            "edit",
            "edit-feature",
            "changes",
            "build",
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
            "new-menu"
        ]
    );
    for screen in &screens {
        let app = &screen.app;
        let open = app.opened.as_ref().map(|o| o.construct.name.as_str());
        match screen.name {
            "projects" => assert!(app.session.is_none() && app.recents.folders().len() == 1, "the page, with the sample project on it"),
            "edit" => assert_eq!((app.place, open, app.ed.card.is_some()), (Place::Edit, Some("pUC19"), false)),
            // pUC19's first coding feature.
            "edit-feature" => assert_eq!(app.ed.card.as_ref().map(|card| card.was.name.as_str()), Some("lacZ alpha")),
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
            other => panic!("{other} is not checked here"),
        }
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
