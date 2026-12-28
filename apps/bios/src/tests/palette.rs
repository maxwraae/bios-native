//! ⌘P: the palette lists the project's plasmids and opens the one picked, in Edit.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::sidebar::Place;
use craft_dialogs::Answer;

use crate::{App, Then, menus};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

#[test]
fn go_to_plasmid_opens_the_one_typed_in_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    assert!(!app.menu_state().project || app.session.is_none());
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("wrap_demo.gb"), fixture("pUC19.gb")]));
    // Another plasmid in front, so pUC19 is one of the others the island lists.
    let wrap = app.listing.iter().find(|l| l.name == "wrap_demo").map(|l| l.id.clone()).unwrap();
    app.open_construct(&wrap);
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
