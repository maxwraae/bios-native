//! ⌘P: the palette lists the project's plasmids and opens the one picked, in Edit.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::quick_open::rank;
use bios_ui::sidebar::Place;
use craft_dialogs::Answer;

use crate::{App, Then, menus};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

/// NEW BUILD ASKS WHAT IT OPENS, and the answer is a plasmid of the project — which is not what
/// the Build place's own column lists. Before this, New build landed on the console against "the
/// plasmid in front", and in Build there is often none and no way to open one, so the only thing
/// the screen could say was "open a plasmid": advice you cannot take from where you are standing.
#[test]
fn new_build_asks_which_plasmid_it_opens_and_lands_on_that_build() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb")]));
    app.go_to_place(Place::Build);

    app.nav_chose(bios_ui::session_nav::Chosen::NewBuild);
    let palette = app.quick_open.as_ref().expect("New build asks which plasmid");
    assert_eq!(palette.purpose, bios_ui::quick_open::Purpose::BuildFrom);
    assert_eq!(palette.purpose.hint(), "Build into which plasmid\u{2026}");

    let entries = app.palette_entries();
    let hit = rank(&entries, "pUC19")[0];
    app.quick_open = None;
    app.palette_pick(bios_ui::quick_open::Purpose::BuildFrom, hit);

    // A build named after its parent, with that parent on its record, and the page standing in
    // front of it. The parent comes too: the caret that says where it opens has to go in it.
    assert_eq!(app.place, Place::Build);
    assert_eq!(app.build.job_open(), Some("pUC19 builds"));
    assert_eq!(app.opened.as_ref().map(|o| o.construct.name.clone()), Some("pUC19".to_string()));
    let session = app.session.as_ref().expect("a project");
    let page = session.execute("read_job", &serde_json::json!({ "job": "pUC19 builds" })).unwrap();
    assert_eq!(page["parent"], "pUC19");
    assert_eq!(page["lines"], 0);
    // AND NOWHERE TO OPEN IT YET, because a place is never guessed.
    assert!(page["where"].is_null(), "{page:#?}");
}

#[test]
fn go_to_plasmid_opens_the_one_typed_in_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    assert!(!app.menu_state().project || app.session.is_none());
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("wrap_demo.gb"), fixture("pUC19.gb")]));
    app.command(menus::PLACE_BUILD);
    // ⌘P is the island: the plasmids are listed to open, and typing narrows them.
    app.command(menus::QUICK_OPEN);
    assert!(app.isle.island.is_open() && app.quick_open.is_none());
    let ctx = egui::Context::default();
    app.island_live(&ctx);
    let listed = app.island_sections()[0].items.len();
    assert!(listed >= 1, "{:?}", app.island_sections());
    app.isle.island.query = "puc".into();
    app.island_live(&ctx);
    let items = bios_ui::island::choosable(app.island_sections()).into_iter().cloned().collect::<Vec<_>>();
    let at = items.iter().position(|i| matches!(i, bios_ui::island::Item::Other { name, .. } if name.starts_with("pUC"))).expect("pUC19 is listed");
    app.island_pick(at);
    assert_eq!(app.place, Place::Edit);
    assert!(app.opened.as_ref().is_some_and(|o| o.construct.name.starts_with("pUC")));
}

/// A project that has run a build lists the same few children once per order, and the build-into
/// palette showed those first and the plasmid anyone would build on below the fold. The children
/// an order made now come last when the palette asks what to build into.
#[test]
fn the_build_into_palette_lists_the_children_of_orders_last() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb"), fixture("gfp.fasta")]));
    let session = app.session.as_ref().expect("a project");
    session.execute("move_plasmid", &serde_json::json!({ "plasmid": "pGFP_demo", "folder": "A build/orders/1 Dec order 1/plasmids" })).unwrap();
    app.refresh();
    app.folder_kinds.push(("A build".into(), "job".into()));

    let entries = app.palette_entries();
    let child = entries.iter().position(|e| e.name == "pGFP_demo").unwrap();
    assert!(entries[child].from_order);
    assert!(!entries.iter().find(|e| e.name == "pUC19").unwrap().from_order);
    let listed = bios_ui::quick_open::rank_for(bios_ui::quick_open::Purpose::BuildFrom, &entries, "");
    assert_eq!(listed.last(), Some(&child), "the order's child comes last");
    // Going somewhere lists them as it always did.
    assert_eq!(bios_ui::quick_open::rank_for(bios_ui::quick_open::Purpose::Open, &entries, ""), rank(&entries, ""));
}
