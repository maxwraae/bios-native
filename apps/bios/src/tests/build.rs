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
