//! The island keeps still (Max, 2026-12-11: "moving left right is not good"): every line it says
//! stands at one width, the panel it opens into is only a little wider, and an open panel grows to
//! fit what it lists but does not shrink back while it stays open.

use bios_ui::island::{self, Drawn, Island, Item, Line, Message, Panel, Section};
use bios_ui::theme;
use egui::{Pos2, RawInput, Rect, vec2};

const SIZE: egui::Vec2 = vec2(1440.0, 900.0);

/// Draws the island for long enough that any change of shape has eased all the way.
fn settled(ctx: &egui::Context, clock: &mut f64, island: &mut Island, line: &Line, panel: Option<&Panel<'_>>) -> Drawn {
    let mut drawn = None;
    for _ in 0..40 {
        *clock += 0.05;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(*clock), ..RawInput::default() };
        let area = Rect::from_min_size(Pos2::ZERO, SIZE);
        // The dock's line at 1440 wide: centred, clear of the items and Undo.
        let lane = egui::Rangef::new(420.0, 1020.0);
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
