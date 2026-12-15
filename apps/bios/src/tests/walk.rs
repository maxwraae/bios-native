//! Walking through one of the plasmid's lists on the island (Max, 2026-12-11): a primer, feature
//! or enzyme chosen from a list is selected, and the island then says where it is in that list
//! with ‹ › to step to the next one, whether the list was opened on the island or in the Contents
//! panel. The island keeps offering the lists while that panel is open.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::island::{Item, List, Outcome, choosable};
use bios_ui::side_panel::Side;
use craft_dialogs::Answer;

use crate::{App, Then, menus};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

/// pUC19 open in a new project. It carries two primers, M13 fwd and M13 rev.
fn puc19(dir: &Path) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb")]));
    let id = app.listing.iter().find(|l| l.name.starts_with("pUC19")).map(|l| l.id.clone()).expect("pUC19 imported");
    app.open_construct(&id);
    app
}

fn span_of(app: &App, name: &str) -> Option<(usize, usize)> {
    app.opened.as_ref()?.construct.features.iter().find(|f| f.name == name).map(|f| (f.start, f.end))
}

fn said(app: &mut App) -> String {
    app.island_line().words.iter().map(|w| w.text.as_str()).collect()
}

#[test]
fn a_primer_chosen_from_the_list_is_walked_through_one_step_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = puc19(dir.path());
    let ctx = egui::Context::default();
    app.command(menus::QUICK_OPEN);
    app.island_live(&ctx);
    let entries: Vec<Item> = choosable(app.island_sections()).into_iter().cloned().collect();
    assert!(matches!(entries.first(), Some(Item::List { list: List::Primers, count: 2 })), "{entries:?}");
    app.island_pick(0);
    assert_eq!(app.isle.island.list, Some(List::Primers));

    app.island_live(&ctx);
    app.island_pick(0);
    assert!(!app.isle.island.is_open());
    assert_eq!(app.ed.cursor.selection, span_of(&app, "M13 fwd"));
    let line = said(&mut app);
    assert!(line.starts_with("M13 fwd") && line.contains("primer 1 of 2"), "{line}");

    app.island_did(Outcome::Step(1));
    assert_eq!(app.ed.cursor.selection, span_of(&app, "M13 rev"), "⏎ goes to the next primer");
    assert!(said(&mut app).contains("primer 2 of 2"));
    app.island_did(Outcome::Step(1));
    assert_eq!(app.ed.cursor.selection, span_of(&app, "M13 fwd"), "and round from the last to the first");

    app.island_did(Outcome::EndSearch);
    assert_eq!(app.isle.walk, None, "Escape ends the walk");
    assert_eq!(app.ed.cursor.selection, span_of(&app, "M13 fwd"), "and leaves the primer selected");
}

#[test]
fn selecting_something_else_ends_the_walk() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = puc19(dir.path());
    let (start, end) = span_of(&app, "M13 rev").expect("M13 rev");
    app.select_span(start, end);
    assert!(app.start_walk(List::Primers, start, end, None), "as a press in the Contents panel starts it");
    assert!(said(&mut app).contains("primer 2 of 2"));
    app.select_span(0, 9);
    let line = said(&mut app);
    assert_eq!(app.isle.walk, None, "{line}");
    assert!(!line.contains("of 2"), "{line}");
}

#[test]
fn the_lists_are_offered_on_the_island_while_the_contents_panel_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = puc19(dir.path());
    app.ed.pane.side = Some(Side::Contents);
    app.command(menus::QUICK_OPEN);
    app.island_live(&egui::Context::default());
    let entries: Vec<Item> = choosable(app.island_sections()).into_iter().cloned().collect();
    assert!(entries.iter().any(|i| matches!(i, Item::List { list: List::Enzymes, .. })), "{entries:?}");
}
