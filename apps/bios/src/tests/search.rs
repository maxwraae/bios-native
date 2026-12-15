//! Searching bases on the island (Max, 2026-12-11): it stays small while bases are typed, so the
//! places can be seen; the place found is gone to as the bases are typed; ↑ opens every place and
//! a place chosen there folds it back, the field keeping the keys; Escape ends the search and
//! leaves the place selected. The rows draw what is searched as an oligo would, with its arrow.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::find_bar::Mode;
use bios_ui::island::{Item, Outcome, choosable};
use craft_dialogs::Answer;

use crate::{App, Then};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/bios-core/tests/fixtures").join(name)
}

fn puc19(dir: &Path) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.join("Lab")]));
    app.answered(Then::Import, Answer::Paths(vec![fixture("pUC19.gb")]));
    let id = app.listing.iter().find(|l| l.name.starts_with("pUC19")).map(|l| l.id.clone()).expect("pUC19 imported");
    app.open_construct(&id);
    app
}

/// One frame of the island over a window-sized work column, as the window draws it.
fn frame(app: &mut App, ctx: &egui::Context) {
    let work = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let input = egui::RawInput { screen_rect: Some(work), ..egui::RawInput::default() };
    ctx.run_ui(input, |ui| app.island_layer(ui, work)).drop_without_applying_deltas();
}

/// The first 13 bases of lacZ alpha's stretch the redesign searches for: once in pUC19, at 306.
const BASES: &str = "CAGCTGGCGAAAG";

#[test]
fn typed_bases_keep_the_island_small_and_go_to_the_place_with_an_arrow_in_the_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = puc19(dir.path());
    let ctx = egui::Context::default();
    let length = app.opened.as_ref().map(|o| o.construct.len());
    app.isle.island.mode = Mode::Exact;
    app.island_search(BASES);
    frame(&mut app, &ctx);
    assert!(!app.isle.island.takes_keys(), "the frame gave the field the keys");
    assert!(app.island_searching(), "the island stays small while bases are searched");
    assert_eq!(app.ed.cursor.selection, Some((305, 317)), "the place is gone to and selected with no ⏎");
    let (found, hits) = app.searched_ribbons(app.revision);
    assert_eq!(found.len(), 1, "the place rides the primer lane");
    assert!(found[0].forward && hits.is_empty());

    // ↑ opens every place; choosing one folds it back with the field still taking the keys, so a
    // ⌫ edits the bases searched and never the bases just selected in the plasmid.
    app.island_did(Outcome::Expand(true));
    assert!(!app.island_searching());
    frame(&mut app, &ctx);
    let at = choosable(app.island_sections()).iter().position(|i| matches!(i, Item::Place { .. })).expect("a place listed");
    app.island_pick(at);
    assert!(app.isle.island.is_open() && !app.isle.island.expanded, "folded back into the small search");
    assert!(app.isle.island.takes_keys(), "the field has the keys again");
    assert_eq!(app.opened.as_ref().map(|o| o.construct.len()), length);

    // Escape ends the search: the ribbons go, the place stays selected.
    app.isle.island.close();
    app.island_did(Outcome::Closed);
    app.island_live(&ctx);
    let (found, hits) = app.searched_ribbons(app.revision);
    assert!(found.is_empty() && hits.is_empty(), "nothing is drawn once the search is over");
    assert_eq!(app.ed.cursor.selection, Some((305, 317)));
}

#[test]
fn a_name_still_opens_the_full_panel() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = puc19(dir.path());
    app.island_search("lac");
    app.island_live(&egui::Context::default());
    assert!(app.isle.island.is_open() && !app.island_searching(), "only bases keep it small");
}
