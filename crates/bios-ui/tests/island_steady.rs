//! The island keeps still (Max, 2026-12-11: "moving left right is not good"): every line it says
//! stands at one width, the panel it opens into is only a little wider, and an open panel grows to
//! fit what it lists but does not shrink back while it stays open.

use bios_ui::island::{self, Drawn, Island, Item, Line, Message, Panel, Section};
use bios_ui::primitives::text_width;
use bios_ui::selection_readout::Selected;
use bios_ui::theme;
use egui::{Pos2, RawInput, Rect, vec2};

const SIZE: egui::Vec2 = vec2(1440.0, 900.0);

/// The dock's line in a wide window: centred, clear of the items and Undo.
const LANE: egui::Rangef = egui::Rangef { min: 420.0, max: 1020.0 };

/// Draws the island for long enough that any change of shape has eased all the way.
fn settled(ctx: &egui::Context, clock: &mut f64, island: &mut Island, line: &Line, panel: Option<&Panel<'_>>) -> Drawn {
    settled_in(ctx, clock, island, line, panel, LANE)
}

/// The same, in a dock line of a given length: a window that is not wide leaves the island less.
fn settled_in(ctx: &egui::Context, clock: &mut f64, island: &mut Island, line: &Line, panel: Option<&Panel<'_>>, lane: egui::Rangef) -> Drawn {
    let mut drawn = None;
    for _ in 0..40 {
        *clock += 0.05;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(*clock), ..RawInput::default() };
        let area = Rect::from_min_size(Pos2::ZERO, SIZE);
        ctx.run_ui(input, |ui| drawn = Some(island::show(ui, area, lane, island, line, panel).1)).drop_without_applying_deltas();
    }
    drawn.expect("drawn")
}

fn rows(n: usize) -> Vec<Section> {
    let items = (0..n).map(|i| Item::Says(format!("line {i}"))).collect();
    vec![Section { title: "Plasmids in Sample Lab".into(), items }]
}

#[test]
fn every_line_stands_at_one_width_and_the_panel_is_only_a_little_wider() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let t = theme::TOKENS.island;
    let (mut clock, mut island) = (0.0, Island::default());
    let widths: Vec<f32> = [Line::rest("Search pUC19, or type what to do"), Line::of(&Message::Notice("Saved".into()))]
        .iter()
        .map(|line| settled(&ctx, &mut clock, &mut island, line, None).rect.width())
        .collect();
    assert!(widths.iter().all(|w| (w - t.width).abs() < 1.0), "a short notice is as wide as the rest: {widths:?}");

    island.focus();
    let sections = rows(2);
    let panel = Panel { sections: &sections, bases: None, list: None, searching: None };
    let open = settled(&ctx, &mut clock, &mut island, &Line::rest("Search"), Some(&panel)).rect.width();
    // Smaller at rest since it stands centred on the dock's line (2026-12-14); it opens up and a
    // little out, never more than 100 points wider.
    assert!((open - t.panel_width).abs() < 1.0 && open - t.width <= 100.0, "opening widens it {} points", open - t.width);
}

#[test]
fn an_open_panel_grows_to_fit_and_does_not_shrink_back_until_it_closes() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let (mut clock, mut island) = (0.0, Island::default());
    let rest = Line::rest("Search");
    island.focus();
    let (few, many) = (rows(1), rows(9));
    let height = |island: &mut Island, clock: &mut f64, sections: &[Section]| {
        let panel = Panel { sections, bases: None, list: None, searching: None };
        settled(&ctx, clock, island, &rest, Some(&panel)).rect.height()
    };
    let short = height(&mut island, &mut clock, &few);
    let tall = height(&mut island, &mut clock, &many);
    assert!(tall > short, "it grew to fit nine rows: {short} → {tall}");
    let after = height(&mut island, &mut clock, &few);
    assert!((after - tall).abs() < 1.0, "typing down to one answer leaves it as tall: {after} vs {tall}");

    island.close();
    settled(&ctx, &mut clock, &mut island, &rest, None);
    island.focus();
    let reopened = height(&mut island, &mut clock, &few);
    assert!((reopened - short).abs() < 1.0, "opened again, it starts from its own height: {reopened} vs {short}");
}

#[test]
fn a_selection_too_long_for_the_line_moves_its_words_up_rather_than_losing_them() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let t = theme::TOKENS.island;
    let (mut clock, mut island) = (0.0, Island::default());
    // A 72 base selection far down a plasmid: where it is, how long, its Tm and its GC, beside
    // + Primer and + Feature.
    let bases = "GGTCTCTAAACATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATCCTGGTCGAGCTGGAC".to_string();
    let line = Line::selection(&Selected { start: 20_171, end: 20_171 + bases.len() - 1, bases, sites: None });
    let said: String = line.words.iter().map(|w| w.text.as_str()).collect();

    let wide = settled(&ctx, &mut clock, &mut island, &line, None);
    assert!((wide.rect.height() - t.height).abs() < 1.0, "with room it stays one line: {}", wide.rect.height());

    // Max's own window: the dock's items and Undo leave the island about 430 points.
    let narrow = egui::Rangef::new(505.0, 935.0);
    let drawn = settled_in(&ctx, &mut clock, &mut island, &line, None, narrow);
    assert!(drawn.rect.width() <= narrow.span() + 1.0, "it stays inside the line: {:?}", drawn.rect);
    assert!((drawn.rect.height() - (t.height + t.stack_row)).abs() < 1.0, "it grew a row: {}", drawn.rect.height());

    // The words now have the whole pill, and all of them fit in it.
    let mut room = 0.0;
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), ..RawInput::default() };
    ctx.run_ui(input, |ui| room = text_width(ui, &said, theme::sans(t.text))).drop_without_applying_deltas();
    assert!(room <= drawn.rect.width() - 2.0 * t.pad, "the words fit: {room} in {}", drawn.rect.width() - 2.0 * t.pad);

    // The two buttons stayed down on the dock's line, under the words, inside the pill.
    for (what, r) in [("+ Primer", drawn.primer), ("+ Feature", drawn.feature)] {
        let r = r.unwrap_or_else(|| panic!("{what} is drawn"));
        assert!(r.top() >= drawn.rect.top() + t.stack_row - 1.0, "{what} is under the words: {r:?} in {:?}", drawn.rect);
        assert!(drawn.rect.contains_rect(r), "{what} is inside the pill: {r:?} in {:?}", drawn.rect);
    }
}

#[test]
fn a_window_at_its_narrowest_grows_the_island_another_row_rather_than_squeezing_the_words() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let t = theme::TOKENS.island;
    let (mut clock, mut island) = (0.0, Island::default());
    let bases = "GGTCTCTAAACATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATCCTGGTCGAGCTGGAC".to_string();
    let line = Line::selection(&Selected { start: 20_171, end: 20_171 + bases.len() - 1, bases, sites: None });
    let said: String = line.words.iter().map(|w| w.text.as_str()).collect();

    // Bios at its smallest, 900 wide with the sidebar out: the dock's line leaves about 165.
    let pinched = egui::Rangef::new(368.0, 533.0);
    let drawn = settled_in(&ctx, &mut clock, &mut island, &line, None, pinched);
    let across = drawn.rect.width() - 2.0 * t.pad;
    let rows = ((drawn.rect.height() - t.height) / t.stack_row).round();
    assert!(rows >= 2.0, "it took more than one row for the words: {rows} rows, {:?}", drawn.rect);

    let mut wanted = 0.0;
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), ..RawInput::default() };
    ctx.run_ui(input, |ui| wanted = text_width(ui, &said, theme::sans(t.text))).drop_without_applying_deltas();
    assert!(wanted > across, "the words really are wider than one row here: {wanted} over {across}");
    assert!(rows * across >= wanted, "the rows hold all of them: {rows} x {across} under {wanted}");

    for (what, r) in [("+ Primer", drawn.primer), ("+ Feature", drawn.feature)] {
        let r = r.unwrap_or_else(|| panic!("{what} is drawn"));
        assert!(drawn.rect.contains_rect(r), "{what} is inside the pill: {r:?} in {:?}", drawn.rect);
    }
}
