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
fn pressing_a_child_before_run_works_that_one_out_and_stands_it_on_what_it_would_make() {
    let (_dir, mut app) = started();
    assert!(!app.build.planned(), "nothing has been run");
    assert_eq!(app.build.chosen_child(), None);

    app.chose_child("pUC19 builds", "gfp-into-pUC19");

    // PRESSING A CHILD ASKS WHAT IT WOULD MAKE (Max, 2026-12-08: "when i click left i see the
    // final plasmid assembled"), and the plan says what that is well before anything is frozen,
    // so the editor stands on the plasmid itself rather than on the parent it came from.
    assert_eq!(app.build.chosen_child(), Some("gfp-into-pUC19"));
    assert!(app.build.editor_on, "the editor takes the right side");
    let made = app.loose.as_ref().expect("the plasmid it would make");
    assert_eq!(made.name, "gfp-into-pUC19");
    assert!(made.circular, "a plasmid, and drawn as one");
    assert!(made.sequence.len() > 2_686, "longer than the parent, by what goes into it");

    // AND ITS JOINS CARRY WHAT THEY ARE, before anything is frozen. The product is drawn from a
    // report, and that report used to send names and positions only: the plasmid on screen said
    // less than the file it would freeze into, and a join a person pressed had nothing to read.
    let joins: Vec<&bios_core::Feature> =
        made.features.iter().filter(|f| f.note("note").is_some_and(|notes| notes.iter().any(|n| n.starts_with("bios-category: scaffold")))).collect();
    assert!(!joins.is_empty(), "the product's joins: {:?}", made.features.iter().map(|f| &f.name).collect::<Vec<_>>());
    for join in joins {
        let said = join.note("note").into_iter().flatten().find_map(|n| n.strip_prefix("bios-description: ")).unwrap_or_default();
        assert!(said.contains(" bp "), "a join says how much of it there is: {said:?}");
    }

    // AND NOTHING IS DRAWN ON THE PARENT. What this build does to pUC19 is the first act's
    // business; put on the opening screen it was a four-pixel band on a plasmid nobody asked
    // to see.
    assert_eq!(app.build.drawn_on_parent(), (None, 0));
    assert_eq!(app.build.step, None, "no act is lit until one is pressed");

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

    // What a build does to its parent is the FIRST ACT's business, and is drawn when that act
    // is pressed — not when the child is, where it was a band on a plasmid nobody asked to see.
    app.chose_child("a span", "gfp-into-pUC19");
    app.show_build_step(0);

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

    // A child press stands the editor on what it would make, and lights no act.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert!(app.build.editor_on);
    assert_eq!(app.build.step, None);

    // An act press moves the editor to that act's own molecule, and lights it.
    app.show_build_step(0);
    assert_eq!(app.build.step, Some(0));
    assert!(app.build.editor_on, "the first act is one plasmid, so it is the real editor");
    assert_eq!(app.opened.as_ref().map(|o| o.construct.name.clone()), Some("pUC19".to_string()));

    // The same child pressed again, with an act still lit: it is shown, not closed, because
    // closing is what pressing the thing you are AT does.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert_eq!(app.build.chosen_child(), Some("gfp-into-pUC19"));
    assert!(app.build.editor_on, "and it is what the child would make, as a first press always is");
    // Pressed once more, now that nothing but the child is being looked at, it closes.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    assert_eq!(app.build.chosen_child(), None);

    // Another build, pressed with the editor up: its own page, nothing of the last one on it.
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.show_build("other builds");
    assert!(!app.build.editor_on);
    assert_eq!(app.build.stage, build::Stage::Method);
    assert_eq!(app.build.chosen_child(), None);
    assert_eq!(app.build.drawn_on_parent(), (None, 0), "nothing of the other build is drawn on the parent");

    // And the build already open, pressed again, shows its page again.
    app.show_build("pUC19 builds");
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.show_build("pUC19 builds");
    assert!(!app.build.editor_on);
    assert_eq!(app.build.stage, build::Stage::Method);
}

/// A PLAN READ AS A RECIPE. Max opened Build on four jobs an agent had planned and said he had no
/// idea what he was looking at: the page showed pieces on a ruler, which answers how they line up,
/// and his question was what the reaction does to his DNA. Read as "open this, then make that,
/// then close it", every line can be wrong on its own and be seen to be wrong on its own.
///
/// The acts are derived from the pieces, so the shape falls out of the plan rather than out of a
/// list of methods somebody has to keep up to date.
/// A build with one child per chemistry, for the three tests below to read.
fn three_chemistries() -> (tempfile::TempDir, crate::App) {
    let (dir, mut app) = started();
    let session = app.session.as_ref().expect("a project");
    session
        .execute(
            "add_build_lines",
            &json!({ "job": "pUC19 builds", "lines": [
                // A ring of one: the change rides on the ends of the only piece there is.
                { "insert": "GATTACAAGGATGACGACGATAAG", "name": "tagged", "method": "q5" },
                { "insert": "inserts/gfp", "name": "cut and pasted", "method": "restriction", "where": "EcoRI..HindIII" },
            ]}),
        )
        .unwrap();
    app.refresh();
    (dir, app)
}

/// GIBSON, opened at a point: a backbone to amplify, a fragment to buy, a tube to close it in.
#[test]
fn a_child_reads_as_the_acts_that_make_it() {
    let (_dir, mut app) = three_chemistries();
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.build.hold_recipe("gfp-into-pUC19");
    let steps = app.build.recipe_of("gfp-into-pUC19").expect("a recipe").to_vec();
    let titles: Vec<&str> = steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles.len(), 3, "open, make, close: {titles:?}");
    assert_eq!(titles[0], "Open pUC19", "{titles:?}");
    assert_eq!(titles[1], "Get gfp", "{titles:?}");
    assert_eq!(titles[2], "Close it", "{titles:?}");
    // THE METHOD'S OWN SENTENCE IS THE FIRST LINE. Every method writes what it does to each
    // piece, and that sentence is the one line on the page nobody in the window composed.
    assert!(steps[0].says[0].starts_with("Amplified off pUC19 with "), "the method's own words: {:?}", steps[0].says);
    // And what the opening costs the parent, which is how a wrong opening is caught.
    assert!(
        steps[0].says.iter().any(|said| said.starts_with("Loses ") || said.contains("loses nothing")),
        "an act that opens says what it costs: {:?}",
        steps[0].says
    );
    for step in &steps {
        assert!(step.title.len() <= 28, "a title has to fit a row: {:?}", step.title);
        assert!(!step.says.is_empty(), "every act says something the plan gave it: {:?}", step.title);
        assert!(step.says.iter().all(|said| !said.is_empty()), "and no line of it is blank: {:?}", step.says);
    }

    // A PILL PROMISES WHAT PRESSING IT SHOWS. It names the molecule that will stand on the right
    // and nothing else; one that said "gfp" and opened a different plasmid would be a label for
    // something else.
    for step in &steps {
        match &step.shows {
            build::Shows::OnPlasmid { name, .. } | build::Shows::Bases { name } => {
                assert_eq!(&step.pill.name, name, "the pill names what it shows: {:?}", step.title);
            }
            // The last act shows the ring itself, which is the child.
            build::Shows::Made { child } => assert_eq!(&step.pill.name, child, "{:?}", step.title),
        }
    }
}

/// THE CARD DRAWS THE PLAN AND CANNOT FLATTER IT. Every number on an act's face is one the plan
/// gave: where the opening falls on the ring, how much of a piece is arm, what share of the
/// product each piece is. An insert that had swallowed the backbone would look wrong at this
/// size before a word of it had been read.
#[test]
fn an_acts_card_draws_the_plans_own_numbers() {
    let (_dir, mut app) = three_chemistries();
    app.chose_child("pUC19 builds", "gfp-into-pUC19");
    app.build.hold_recipe("gfp-into-pUC19");
    let steps = app.build.recipe_of("gfp-into-pUC19").expect("a recipe").to_vec();
    // The ring of what is being made, shared out between its pieces by how much of it each is.
    let build::Look::Made { parts, bp } = &steps[2].pill.look else { panic!("{:?}", steps[2].pill) };
    assert_eq!(parts.len(), 2, "two pieces, two arcs: {parts:?}");
    assert!(parts[0].1 > parts[1].1, "and the backbone is the larger of them: {parts:?}");
    assert_eq!(*bp, 2776, "the ring it would make: {:?}", steps[2].pill);
    // The parent's card is its whole ring with the stretch this build opens marked on it.
    let build::Look::Ring { bp, opens, .. } = &steps[0].pill.look else { panic!("{:?}", steps[0].pill) };
    assert_eq!(*bp, 2686, "the parent as it is now, not as it will be: {:?}", steps[0].pill);
    assert!(opens.is_some(), "with where it opens marked on it: {:?}", steps[0].pill);
    // The bar a bought fragment is, with the homology arms it carries at each end.
    let build::Look::Strand { arms, .. } = &steps[1].pill.look else { panic!("{:?}", steps[1].pill) };
    assert!(arms.0 > 0 && arms.1 > 0, "a Gibson fragment carries an arm at each end: {arms:?}");
    // TWO PIECES IS NOT A PICTURE THE EDITOR CANNOT DRAW, so the last act is not the lane: it
    // is the plasmid this would come out as, where the junction's own bases actually are.
    assert!(matches!(steps[2].shows, build::Shows::Made { .. }), "{:?}", steps[2].shows);
}

/// Q5: ONE PIECE, SO TWO ACTS. Nothing goes in, because there is no second molecule — saying
/// "then put something in" would invent a step nobody does at the bench.
#[test]
fn a_ring_of_one_is_opened_and_changed_in_one_act() {
    let (_dir, mut app) = three_chemistries();
    app.chose_child("pUC19 builds", "tagged");
    app.build.hold_recipe("tagged");
    let q5: Vec<String> = app.build.recipe_of("tagged").expect("a recipe").iter().map(|s| s.title.clone()).collect();
    assert_eq!(q5.len(), 2, "a ring of one is opened and changed in one act: {q5:?}");
    assert_eq!(q5[0], "Open and change pUC19", "{q5:?}");
    assert_eq!(q5[1], "Close it", "{q5:?}");
    let tagged = app.build.recipe_of("tagged").expect("a recipe").to_vec();
    // A POINT OPENING REMOVES NOTHING, and that is an answer rather than a gap: it is the whole
    // trick of Q5, and saying so is what tells it apart from a cut.
    assert!(tagged[0].says.iter().any(|said| said.contains("loses nothing")), "{:?}", tagged[0].says);
    // The tails the primers carry in are the change itself, so their length is said in the act.
    assert!(tagged[0].says.iter().any(|said| said.ends_with(" nt arms")), "{:?}", tagged[0].says);
    let build::Look::Made { parts, .. } = &tagged[1].pill.look else { panic!("{:?}", tagged[1].pill) };
    assert_eq!(parts.len(), 1, "a ring of one piece is one whole arc: {parts:?}");
}

/// RESTRICTION: the enzymes are named in the act, because which two they are is the thing a
/// person checks first and the thing an agent most easily gets wrong.
#[test]
fn a_cut_names_its_enzymes_in_the_act_that_cuts() {
    let (_dir, mut app) = three_chemistries();
    app.chose_child("pUC19 builds", "cut and pasted");
    app.build.hold_recipe("cut and pasted");
    let cut = app.build.recipe_of("cut and pasted").expect("a recipe").to_vec();
    assert_eq!(cut.len(), 3, "{:?}", cut.iter().map(|s| &s.title).collect::<Vec<_>>());
    assert_eq!(cut[0].title, "Open pUC19", "{:?}", cut[0]);
    assert!(
        cut[0].says[0].contains("EcoRI + HindIII"),
        "which two enzymes is what a person checks first, and it is said in the act: {:?}",
        cut[0].says
    );
    // And the act stands on the stretch the cut takes out, so the editor opens where it happens.
    let build::Shows::OnPlasmid { at, enzymes, .. } = &cut[0].shows else { panic!("{:?}", cut[0].shows) };
    assert!(at.is_some(), "an enzyme opening takes something out: {:?}", cut[0].shows);
    assert_eq!(enzymes, &["EcoRI", "HindIII"], "{:?}", cut[0].shows);

    // The insert is amplified off the plasmid it comes from, so that act has somewhere to stand.
    let build::Shows::OnPlasmid { name, hold, .. } = &cut[1].shows else { panic!("{:?}", cut[1].shows) };
    assert_eq!(name, "gfp", "it stands on what it is made from: {:?}", cut[1].shows);
    assert_eq!(hold.len(), 2, "with the two primers that make it: {:?}", cut[1].shows);
}

/// THE LANE IS OFFERED WHERE THERE IS SOMETHING TO LINE UP, and nowhere else.
///
/// EVERY ACT STANDS ON A MOLECULE, AND THE LAST ONE ON THE PRODUCT, whatever a plan is made of.
///
/// Pieces on a shared ruler used to be what a child press showed, and Max (2026-12-08) could not
/// read it — "this view when i click the plasmid makes no sense at all" — so it became a button
/// under the act that joins them. Then it went altogether, once every join on the product said
/// what it was, which enzyme left it and which two parts it holds together: "we dont need the
/// how peices line up, you can see it all there because we just put it in the map". So a plan of
/// four parts and a plan of two now read the same way, and nothing is offered beside an act.
#[test]
fn every_act_stands_on_a_molecule_and_the_last_one_on_the_product() {
    let ring_of_two = json!({
        "name": "two", "length": 3000, "parent": "p", "from_parent": { "from": 1 },
        "opening": { "parent_length": 2000, "removes": [], "said": "1|2", "enzymes": [] },
        "assembly": [
            { "name": "p", "off": "p", "what": "amplified off p", "lands": 2000, "length": 2000, "left_arm": 0, "right_arm": 0 },
            { "name": "a", "what": "fragment", "lands": 1000, "length": 1000, "left_arm": 20, "right_arm": 20 },
        ],
        "reactions": [{ "step": "assemble", "enzymes": [], "seams": [] }],
    });
    let two = build::derive_recipe(&ring_of_two);
    assert_eq!(two.len(), 3, "open, get, close");

    // The same plan with two more things going in: now it is a design, and worth drawing.
    let mut ring_of_four = ring_of_two.clone();
    let pieces = ring_of_four["assembly"].as_array_mut().expect("pieces");
    pieces.push(json!({ "name": "b", "what": "part", "lands": 500, "length": 500, "left_arm": 11, "right_arm": 11 }));
    pieces.push(json!({ "name": "c", "what": "part", "lands": 500, "length": 500, "left_arm": 11, "right_arm": 11 }));
    let four = build::derive_recipe(&ring_of_four);
    assert_eq!(four.len(), 5, "open, three gets, close");

    // The last act of either plan shows the plasmid it would make, so every fusion site is
    // somewhere a person can go, read and click.
    for last in [two.last().expect("the act that closes two"), four.last().expect("and four")] {
        assert!(matches!(last.shows, build::Shows::Made { .. }), "{:?}", last.shows);
    }
    // And every act of either names the molecule it stands on, so there is always something to
    // press.
    for step in two.iter().chain(four.iter()) {
        assert!(!step.pill.name.is_empty(), "an act with nothing to press: {:?}", step.title);
    }
}

/// THE WAY OUT OF BIOS (Max, 2026-12-08: "it is not clear how i actually get all the things for
/// the project, how i export that").
///
/// Freezing has always written the order, the PCRs, what goes in which tube and the sheet to
/// fill in as four csv files inside the order's folder, and nothing in the window said so — so
/// the only way a person got at them was by knowing they were there. Saving the sheet is the
/// same four, as one workbook, wherever they want it and before anything is frozen.
#[test]
fn the_order_sheet_saves_as_a_workbook_of_four_tabs_without_freezing_anything() {
    let (dir, mut app) = started();
    let file = dir.path().join("out").join("pUC19 builds order.xlsx");
    app.build.show_job("pUC19 builds");
    app.answered(Then::OrderSheet("pUC19 builds".into()), Answer::Paths(vec![file.clone()]));

    assert!(app.problem.is_none(), "{:?}", app.problem);
    let book = std::fs::read(&file).expect("the workbook was written");
    assert_eq!(&book[..4], b"PK\x03\x04", "it is a zip");
    let text = String::from_utf8_lossy(&book);
    for tab in ["order", "pcr", "assembly", "arrived"] {
        assert!(text.contains(&format!("name=\"{tab}\"")), "the {tab} tab is missing");
    }
    // Nothing was frozen: the job still has no order folder of its own.
    let orders = dir.path().join("Lab").join("pUC19 builds").join("orders");
    assert!(!orders.exists(), "saving a sheet must not write into the project");
}
