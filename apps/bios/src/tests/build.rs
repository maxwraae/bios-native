//! Build's column and page: pressing one of the things a build makes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::sidebar::Place;
use craft_dialogs::Answer;
use serde_json::json;

use crate::{App, Then, build};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

/// A build on pUC19 with two things to put into it, and nothing run.
fn started() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb")]));

    let session = app.session.as_ref().expect("a project");
    let gfp = "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATCCTGGTCGAGCTGGACGGCGACGTAAACGGCCACAAGTTCAGCGTG";
    session.execute("create_plasmid", &json!({ "name": "gfp", "sequence": gfp, "folder": "inserts" })).unwrap();
    session.execute("create_build", &json!({ "folder": "pUC19 builds", "parent": "pUC19", "where": "1200|1201" })).unwrap();
    session
        .execute(
            "add_build_lines",
            &json!({ "job": "pUC19 builds", "lines": [
                { "insert": "inserts/gfp" },
                { "insert": "inserts/gfp", "name": "the second one" },
            ]}),
        )
        .unwrap();
    app.refresh();
    app.go_to_place(Place::Build);
    (dir, app)
}

/// A CHILD ANSWERS THE PRESS BEFORE RUN (Max, 2026-11-29: "i click and they are computed right
/// there and i can see them, see do i agree").
///
/// Build's column lists what a build makes from the table's own first column, so the names stand
/// there before anything has been worked out — and a press on one used to do nothing whatsoever,
/// which left the question a person has at that moment answerable only by running the whole job
/// and waiting for it. Planning ONE row is one method call, which is exactly what pressing a
/// PARENT has cost since it was written.
#[test]
fn pressing_a_child_before_run_works_that_one_out_and_stands_it_on_its_parent() {
    let (_dir, mut app) = started();
    assert!(!app.build.planned(), "nothing has been run");
    assert_eq!(app.build.chosen_child(), None);

    app.chose_child("pUC19 builds", "gfp-into-pUC19");

    // The row is lit, and the parent is open beside the page with what this child does to it:
    // that picture is `open_child`, which can only find the parent through a plan.
    assert_eq!(app.build.chosen_child(), Some("gfp-into-pUC19"));
    assert_eq!(app.opened.as_ref().map(|o| o.construct.name.clone()), Some("pUC19".to_string()));

    // AND THE PICTURE IS BUILT, not merely the row lit: one band of pieces standing over the
    // opening on the parent's own map. This is the whole of what the press is for.
    let (leaves, bands) = app.build.drawn_on_parent();
    assert_eq!(bands, 1, "the child's pieces stand over its parent");
    assert_eq!(leaves, None, "a point opening takes nothing out, so nothing is washed");

    // AND THE JOB IS STILL NOT RUN. One child worked out is not five hundred worked out, so the
    // page keeps saying so and nothing can be frozen from it.
    assert!(!app.build.planned(), "one child pressed is not the job computed");

    // Pressing it again stops looking at it, as it always did.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert_eq!(app.build.chosen_child(), None);

    // And the other one answers the same way, on its own.
    app.chose_child("pUC19 builds", "the second one");
    assert_eq!(app.build.chosen_child(), Some("the second one"));
    assert!(!app.build.planned());
}

/// A BACKBONE AMPLIFIED ACROSS A SPAN STILL WASHES WHAT IT TAKES OUT.
///
/// The commonest build there is — Gibson, opened at a stretch rather than between two enzymes —
/// drew no opening at all. Only a piece CUT out of a parent reported where it had sat, and a span
/// opening amplifies instead of cutting, so the plan held nothing to read: the window asked what
/// was removed, was told nothing, and washed nothing. The insert's band appeared over a parent
/// with no mark on it, which is a picture of a bar stuck onto an untouched plasmid.
///
/// What is removed is now read from the opening itself, which every opening has, however the
/// method goes about it.
#[test]
fn a_span_opening_washes_the_stretch_it_takes_out() {
    let (_dir, mut app) = started();
    let session = app.session.as_ref().expect("a project");
    session.execute("create_build", &json!({ "folder": "a span", "parent": "pUC19", "where": "1201..1509" })).unwrap();
    session.execute("add_build_lines", &json!({ "job": "a span", "lines": [{ "insert": "inserts/gfp" }] })).unwrap();
    app.refresh();

    app.chose_child("a span", "gfp-into-pUC19");

    let (leaves, bands) = app.build.drawn_on_parent();
    assert_eq!(bands, 1, "the insert stands over the opening");
    // 1201..1509 as a person writes it is the half-open [1200, 1509) the wash is drawn from.
    assert_eq!(leaves, Some((1200, 1509)), "the 309 bases that leave are washed");
}

/// ONE PLAN PER PRESS, NOT ONE PER FRAME.
///
/// Working a child out is a melting-temperature walk, a uniqueness scan over the whole child and
/// a rebuild to check it against: tens of milliseconds, which is nothing on a press and ruinous
/// sixty times a second. The assembly stage draws every frame and the motion that opens it makes
/// it draw as fast as it can, so the one it is drawing has to be the one it already has.
///
/// The invariant has no screen of its own, so a test is the only thing that can ask.
#[test]
fn the_assembly_is_worked_out_once_and_kept() {
    let (_dir, mut app) = started();
    let session = app.session.as_ref().expect("a project");
    session.execute("create_build", &json!({ "folder": "held", "parent": "pUC19", "where": "1201..1509" })).unwrap();
    session
        .execute("add_build_lines", &json!({ "job": "held", "lines": [{ "insert": "inserts/gfp" }, { "insert": "inserts/gfp", "name": "another" }] }))
        .unwrap();
    app.refresh();
    app.show_build("held");

    let session = app.session.as_ref().expect("a project");
    assert_eq!(app.build.assembly_of("gfp-into-pUC19"), None, "nothing worked out before it is asked for");

    app.build.hold_assembly(session, "gfp-into-pUC19");
    assert!(app.build.assembly_of("gfp-into-pUC19").is_some(), "worked out when asked");
    // Asking again is free: the one in hand is of this child, so nothing is planned.
    app.build.hold_assembly(session, "gfp-into-pUC19");
    assert!(app.build.assembly_of("gfp-into-pUC19").is_some());

    // IT IS KEYED BY THE CHILD. Drawing a different one must not draw the last one's pieces.
    assert_eq!(app.build.assembly_of("another"), None, "the one in hand is not another child's");

    // AND THROWN AWAY WHEN THE PROJECT MOVES UNDER IT. A plan of a parent that has since been
    // edited is a picture of something that is no longer true.
    app.build.project_changed();
    assert_eq!(app.build.assembly_of("gfp-into-pUC19"), None, "a changed project is a stale plan");
}

/// WHAT THE LIST BESIDE THE TABLE SAYS AN INSERT IS. Bases typed into a cell are a real insert —
/// a point mutation cannot be written any other way — and the page has to say how long they are.
/// It counted the letters of the NAME, which is the bases themselves while they are short enough
/// to read, and a label once they are not: a 40 bp stretch listed as "40 bp" read as 5 bp.
#[test]
fn bases_typed_into_the_table_are_listed_at_the_length_they_are() {
    let (_dir, mut app) = started();
    let forty = "ACGTTGCAAGCTTGGCACTGGCCGTCGTTTTACAACGTCG";
    assert_eq!(forty.len(), 40, "forty bases");
    let session = app.session.as_ref().expect("a project");
    session
        .execute(
            "add_build_lines",
            &json!({ "job": "pUC19 builds", "lines": [
                { "insert": "ATG", "name": "a codon" },
                { "insert": forty, "name": "a longer stretch" },
            ]}),
        )
        .unwrap();
    app.refresh();
    app.show_build("pUC19 builds");

    let session = app.session.as_ref().expect("a project");
    let root = session.project().root().to_path_buf();
    app.build.read_page(session).expect("the job's page");
    let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &app.listing, folders: &app.folders, root: &root };
    let notes = app.build.insert_notes(&ctx);

    assert!(notes.contains(&("ATG".to_string(), "3 bp".to_string())), "{notes:?}");
    assert!(notes.contains(&("40 bp".to_string(), "40 bp".to_string())), "{notes:?}");
    // And a plasmid in the project is still measured by the plasmid, as it always was.
    assert!(notes.contains(&("gfp".to_string(), "90 bp".to_string())), "{notes:?}");
}

/// A NAME IN THE TABLE THAT WILL NOT READ IS NOT A CHILD. Nothing can be worked out for it, so
/// the press has nothing to draw and says so by not taking it — which is what it did for every
/// child before one could be worked out on the spot.
#[test]
fn pressing_a_child_whose_line_will_not_read_does_nothing() {
    let (_dir, mut app) = started();
    let session = app.session.as_ref().expect("a project");
    // A line naming an insert that is not there: written straight into the table, because
    // add_build_lines would refuse it.
    let table = session.project().input_file("pUC19 builds", "combinations.csv").unwrap().unwrap();
    session
        .project()
        .write_input_file("pUC19 builds", "combinations.csv", &format!("{table}\"nowhere\",pUC19,1200|1201,inserts/missing,gibson\n"))
        .unwrap();
    app.refresh();

    app.chose_child("pUC19 builds", "nowhere");
    assert_eq!(app.build.chosen_child(), None, "a line that will not read has no child to look at");
    assert!(!app.build.planned());
}

/// THE RIGHT SIDE SHOWS WHAT WAS PRESSED LAST ON THE LEFT (Max, 2026-12-02: "im clicking through
/// the builds and the right side does not update and show me it, that is a big mistake").
///
/// The parent opened in the editor, or a child chosen in another build, stayed on the right while
/// the column moved on: pressing another build only changed the column, pressing the open one did
/// nothing, and pressing the chosen child again while the editor stood there closed the child
/// instead of showing it.
#[test]
fn the_right_side_follows_the_press_whatever_was_standing_there() {
    let (_dir, mut app) = started();
    let session = app.session.as_ref().expect("a project");
    session.execute("create_build", &json!({ "folder": "other builds", "parent": "pUC19", "where": "300|301" })).unwrap();
    app.refresh();
    let gfp = build::Stage::Assembly { child: "gfp-into-pUC19".to_string() };

    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert_eq!(app.build.stage, gfp);

    // The parent opened in the editor (the panel's parent row), then the same child pressed
    // again: it is shown, not closed.
    app.build.editor_on = true;
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert!(!app.build.editor_on, "the child's assembly takes the right side back from the editor");
    assert_eq!(app.build.chosen_child(), Some("gfp-into-pUC19"));
    assert_eq!(app.build.stage, gfp);
    // Pressed once more with its assembly showing, it closes, as it always did.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert_eq!(app.build.chosen_child(), None);

    // Another build, pressed with the editor up: its own page, nothing of the last one on it.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.build.editor_on = true;
    app.show_build("other builds");
    assert!(!app.build.editor_on);
    assert_eq!(app.build.stage, build::Stage::Method);
    assert_eq!(app.build.chosen_child(), None);
    assert_eq!(app.build.drawn_on_parent(), (None, 0), "nothing of the other build is drawn on the parent");

    // And the build already open, pressed again, shows its page again.
    app.show_build("pUC19 builds");
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.build.editor_on = true;
    app.show_build("pUC19 builds");
    assert!(!app.build.editor_on);
    assert_eq!(app.build.stage, build::Stage::Method);
}
