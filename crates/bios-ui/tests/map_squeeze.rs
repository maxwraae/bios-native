//! A ring too short to read becomes a line, and the ring again once there is room (Max,
//! 2026-12-11): the line shows the whole plasmid, the ring comes back as it was, and a line chosen
//! in the menu stays a line.

use bios_core::Construct;
use bios_layout::overview::viewport::Projection;
use bios_layout::pane::MapStyle;
use bios_ui::pane::{FileView, RING_BACK_H, RING_MIN_H};

fn circular() -> Construct {
    Construct { name: "p".into(), sequence: "ACGT".repeat(700), circular: true, ..Construct::default() }
}

#[test]
fn a_short_band_draws_a_ring_as_the_whole_line_and_room_brings_the_ring_back_as_it_was() {
    let mut view = FileView::opening(&circular());
    view.map.vp.center = 0.3;
    let ring = view.map;
    view.fit_to(RING_BACK_H + 100.0);
    assert_eq!(view.map_style, MapStyle::Circular, "room enough: still a ring");

    view.fit_to(RING_MIN_H - 1.0);
    assert_eq!(view.map_style, MapStyle::Linear);
    assert!(!view.map.ring && view.map.vp.projection == Projection::Line);
    assert!((view.map.vp.width - 1.0).abs() < 1e-9, "the line shows the whole plasmid");

    view.fit_to((RING_MIN_H + RING_BACK_H) / 2.0);
    assert_eq!(view.map_style, MapStyle::Linear, "between the two heights it holds, so a drag does not flicker");

    view.fit_to(RING_BACK_H);
    assert_eq!(view.map_style, MapStyle::Circular);
    assert_eq!(view.map, ring, "the ring comes back turned and zoomed as it was");
}

#[test]
fn a_line_chosen_in_the_menu_stays_a_line() {
    let mut view = FileView::opening(&circular());
    view.fit_to(RING_MIN_H - 1.0);
    view.set_style(MapStyle::Linear);
    view.fit_to(RING_BACK_H + 400.0);
    assert_eq!(view.map_style, MapStyle::Linear);
}
