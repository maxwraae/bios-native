use std::path::Path;
use std::time::Duration;

use craft_dialogs::Answer;

use bios_core::Construct;

use crate::{App, Then};

#[test]
fn choosing_a_search_hit_opens_the_plasmid_with_the_hit_selected_and_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures");
    app.answered(Then::Import, Answer::Paths(vec![fixtures.join("pUC19.gb"), fixtures.join("gfp.fasta")]));
    assert_eq!(app.opened.as_ref().unwrap().construct.name, "pGFP_demo");

    // Twenty bases from the middle of the other plasmid, searched for by typing them.
    let (id, wanted) = {
        let listed = app.listing.iter().find(|l| l.name == "pUC19").unwrap();
        let construct = app.session.as_ref().unwrap().project().read(&listed.id).unwrap().construct;
        (listed.id.clone(), construct.sequence[1300..1320].to_string())
    };
    app.query = wanted.to_lowercase();
    app.search();
    let hit = app.found.as_ref().unwrap().iter().find(|f| f.span == Some((1300, 1319))).cloned().expect("the bases were not found");
    assert_eq!(hit.id, id);
    app.go_to(&hit.id, hit.span);
    assert_eq!(app.opened.as_ref().unwrap().construct.name, "pUC19");
    assert_eq!((app.ed.cursor.selection, app.ed.cursor.reveal), (Some((1300, 1319)), Some(1320)));

    // A feature found by name is selected whole.
    app.query = "AmpR".into();
    app.search();
    let feature = app.found.as_ref().unwrap().iter().find(|f| f.title == "AmpR").cloned().unwrap();
    app.go_to(&feature.id, feature.span);
    let (start, end) = app.ed.cursor.selection.unwrap();
    let amp = app.opened.as_ref().unwrap().construct.features.iter().find(|f| f.name == "AmpR").unwrap().clone();
    assert_eq!((start, end), (amp.start, amp.end));
    assert_eq!((start, end), (1625, 2485), "AmpR is complement(1626..2486)");
}

fn project_with(files: &[&str]) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures");
    app.answered(Then::Import, Answer::Paths(files.iter().map(|f| fixtures.join(f)).collect()));
    (dir, app)
}

/// The island's sections made again until the aligner has answered for what is typed.
fn settle(app: &mut App) {
    let ctx = egui::Context::default();
    let started = std::time::Instant::now();
    loop {
        app.island_live(&ctx);
        let bases = bios_ui::island::as_bases(&app.isle.island.query).filter(|_| app.isle.island.mode == bios_ui::find_bar::Mode::Close);
        let answered = bases.as_deref().is_none_or(|b| app.ed.oligos.aligner.hits_for(app.revision, b).is_some());
        if answered && app.ed.find.as_ref().is_some_and(|(_, m, _)| !m.is_empty()) {
            app.island_live(&ctx);
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "the alignment never came back");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn command_f_opens_the_island_and_exact_bases_go_to_the_first_place() {
    let (_dir, mut app) = project_with(&["wrap_demo.gb"]);
    app.command(crate::menus::FIND);
    assert!(app.isle.island.is_open());
    app.isle.island.mode = bios_ui::find_bar::Mode::Exact;
    app.isle.island.query = "GACGTACGTAG".into();
    settle(&mut app);
    // The web's bar on the same plasmid and query in Exact: 80 places, each 11 bp.
    let (_, matches, _) = app.ed.find.clone().unwrap();
    assert_eq!((matches.len(), matches[0].label.as_str()), (80, "11 bp"));
    assert_eq!(app.island_sections()[0].title, "In wrap_demo · 80 places");
    // Choosing the first place goes there, and the island stays the small search over it.
    app.island_pick(0);
    assert!(app.isle.island.is_open() && app.island_searching());
    assert_eq!(app.ed.cursor.selection, Some((matches[0].start, matches[0].end)));
    assert_eq!(app.ed.find.as_ref().map(|(bar, ..)| bar.index), Some(0), "1 of 80");
    // ⏎ goes to the next; Escape folds the island and ends the search.
    app.island_did(bios_ui::island::Outcome::Step(1));
    assert_eq!(app.ed.cursor.selection, Some((matches[1].start, matches[1].end)));
    app.isle.island.close();
    app.island_did(bios_ui::island::Outcome::Closed);
    assert!(app.ed.find.is_none() && !app.isle.stepping);
}

#[test]
fn close_finds_the_four_places_of_the_redesign_and_steps_to_the_third() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    app.island_search("CAGCTGGCGAAAG");
    assert_eq!(app.isle.island.mode, bios_ui::find_bar::Mode::Close, "Close is the default");
    settle(&mut app);
    let places: Vec<(usize, usize, bool, usize)> =
        app.ed.find.as_ref().unwrap().1.iter().map(|m| (m.start + 1, m.end + 1, m.forward, m.differences)).collect();
    assert_eq!(places, [(306, 318, true, 0), (299, 311, false, 2), (921, 933, true, 3), (2396, 2408, false, 3)]);
    // Nothing else in the project has it.
    let sections = app.island_sections();
    assert_eq!(
        sections.last().map(|s| s.items.clone()),
        Some(vec![bios_ui::island::Item::Says("None of the other plasmids has it exactly.".into())])
    );
    app.island_pick(2);
    assert_eq!(app.ed.cursor.selection, Some((920, 932)));
    assert_eq!(app.ed.find.as_ref().map(|(bar, ..)| bar.index), Some(2), "3 of 4, and still searching");
    assert!(app.island_searching());
    // A primer made on it keeps the bases searched for, the three that differ included.
    let searched = app.searched_oligo(920, 932).unwrap();
    assert_eq!((searched.bases.as_str(), searched.forward), ("CAGCTGGCGAAAG", true));
}

#[test]
fn an_enzyme_chosen_in_the_island_steps_through_its_sites() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    app.island_search("pvuii");
    app.island_live(&egui::Context::default());
    let first = bios_ui::island::choosable(app.island_sections()).first().map(|i| (*i).clone());
    assert_eq!(first, Some(bios_ui::island::Item::Enzyme { name: "PvuII", detail: "cuts twice, at 306 and 628".into() }));
    app.island_pick(0);
    let words: String = app.island_line().words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(words, "PvuII cuts twice · site 1 of 2, at 306");
}

#[test]
fn a_change_made_here_says_what_it_did_with_undo_and_undo_takes_it_back() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    let id = app.opened.as_ref().unwrap().id.clone();
    app.run("update_feature", serde_json::json!({ "plasmid": id.as_str(), "feature": "lacZ alpha", "color": "#2a9d8f" }));
    let Some(bios_ui::island::Message::Undo(said)) = app.isle.island.message().cloned() else { panic!("{:?}", app.isle.island.message()) };
    assert!(said.contains("lacZ alpha"), "{said}");
    let coloured = |app: &App| app.opened.as_ref().unwrap().construct.features.iter().find(|f| f.name == "lacZ alpha").unwrap().chosen_colour();
    assert_eq!(coloured(&app), Some(0x2a9d8f));
    app.island_press(bios_ui::island::Press::Undo);
    assert_eq!(coloured(&app), None);
    assert!(app.isle.island.message().is_none_or(|m| !matches!(m, bios_ui::island::Message::Undo(_))));
}

#[test]
fn an_agents_change_is_said_with_show_and_undo() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    let (id, token) = app.opened.as_ref().map(|o| (o.id.clone(), o.token.clone())).unwrap();
    let project = bios_project::Project::open(app.session.as_ref().unwrap().project().root()).unwrap();
    let agent = bios_engine::Session::new(project, bios_project::Who { actor: bios_project::Actor::Agent, source: "mcp".into(), session: None });
    agent
        .execute("insert_sequence", &serde_json::json!({ "plasmid": id.as_str(), "version": token, "position": 401, "sequence": "GGATCCGAATTC" }))
        .unwrap();
    app.refresh();
    let Some(bios_ui::island::Message::Agent(said)) = app.isle.island.message().cloned() else { panic!("{:?}", app.isle.island.message()) };
    assert!(said.starts_with("inserted 12"), "{said}");
    assert_eq!(app.opened.as_ref().unwrap().construct.len(), 2698);
    app.island_press(bios_ui::island::Press::Show);
    assert_eq!(app.ed.cursor.selection, Some((400, 400)));
    app.island_press(bios_ui::island::Press::Undo);
    assert_eq!(app.opened.as_ref().unwrap().construct.len(), 2686, "the agent's insert is taken back");
    // The window's own undo is not taken for an agent's change.
    assert!(app.isle.island.message().is_none_or(|m| !matches!(m, bios_ui::island::Message::Agent(_))));
}

#[test]
fn a_notice_and_a_problem_are_said_by_the_island() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    app.notice = Some("Copied".into());
    app.problem = Some("Not saved".into());
    app.island_live(&egui::Context::default());
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..egui::RawInput::default() }, |ui| app.island_layer(ui, screen))
        .drop_without_applying_deltas();
    assert!(app.notice.is_none());
    assert_eq!(app.isle.island.message(), Some(&bios_ui::island::Message::Problem("Not saved".into())), "the problem was said last");
    app.island_press(bios_ui::island::Press::Dismiss);
    assert!(app.problem.is_none() && app.isle.island.message().is_none());
}

#[test]
fn switching_to_exact_takes_the_alignment_off_and_back() {
    let c: Construct = bios_core::genbank::read(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures/pUC19.gb")).unwrap(),
    )
    .unwrap();
    let query = "GAATTCAAACTAGAAGAACAGTATCCCTTGGTATATGCGCTCTGCTG";
    let mut aligner = crate::oligos::Aligner::default();
    let ctx = egui::Context::default();
    let started = std::time::Instant::now();
    while !aligner.want(&ctx, &c, 0, Some(query.into())) {
        assert!(started.elapsed() < Duration::from_secs(20), "the alignment never came back");
        std::thread::sleep(Duration::from_millis(5));
    }
    let drawn = aligner.changed;
    // The fit of a primer behind a cloning tail: Close keeps it for its long, alike core.
    let hits = aligner.hits_for(0, query).unwrap().to_vec();
    let close = bios_ui::find_bar::close_matches(&c, query, &hits);
    assert_eq!(close.len(), 1);
    assert_eq!((close[0].start, close[0].end), (1299, 1334));
    aligner.want(&ctx, &c, 0, None);
    assert_ne!(aligner.changed, drawn, "the rows redraw without the fit");
    aligner.want(&ctx, &c, 0, Some(query.into()));
    assert_eq!(aligner.hits_for(0, query).map(<[_]>::len), Some(1));
}

#[test]
fn an_enzyme_pressed_in_contents_is_stepped_through_on_the_island_and_its_row_follows() {
    let (_dir, mut app) = project_with(&["pUC19.gb"]);
    app.ed.pane.enzymes_panel.picked = Some(("PvuII", 0));
    app.island_steps_enzyme("PvuII", 0);
    let words: String = app.island_line().words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(words, "PvuII cuts twice · site 1 of 2, at 306");
    app.island_did(bios_ui::island::Outcome::Step(1));
    assert_eq!(app.ed.pane.enzymes_panel.picked, Some(("PvuII", 1)), "the row says the site the island went to");
    assert_eq!(app.ed.cursor.selection.map(|(s, _)| s + 1), Some(628));
    // An enzyme that cuts once has nothing to step through.
    app.island_did(bios_ui::island::Outcome::EndSearch);
    app.island_steps_enzyme("EcoRI", 0);
    assert!(!app.isle.stepping);
}
