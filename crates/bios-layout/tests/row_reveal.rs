//! Bringing a row into view: never under the tool row, never by more than it takes when the row is
//! at the edge, and always starting the view on a row's top.

use bios_layout::rows::{RowPlan, reveal_offset};

/// Twenty-five rows a hundred pixels tall each.
fn plan() -> RowPlan {
    let tops: Vec<f64> = (0..=25).map(|i| f64::from(i) * 100.0).collect();
    RowPlan { height: 2500.0, tops }
}

/// A view 600 tall whose bottom 120 the tool row covers, so 480 of it can be read.
const HEIGHT: f64 = 600.0;
const FOOT: f64 = 120.0;

#[test]
fn a_row_already_in_the_clear_does_not_move_the_page() {
    assert_eq!(reveal_offset(&plan(), 2, 0.0, HEIGHT, FOOT), None);
    assert_eq!(reveal_offset(&plan(), 3, 0.0, HEIGHT, FOOT), None, "it ends at 400, inside the clear 480");
}

#[test]
fn a_row_under_the_tool_row_scrolls_up_by_a_row_and_no_more() {
    // Row 4 runs 400..500 and the clear part ends at 480: one row up is enough.
    assert_eq!(reveal_offset(&plan(), 4, 0.0, HEIGHT, FOOT), Some(100.0));
    // Row 5 sits entirely under the tool row, still inside the view.
    assert_eq!(reveal_offset(&plan(), 5, 0.0, HEIGHT, FOOT), Some(200.0));
}

#[test]
fn a_row_just_above_the_view_comes_down_to_its_top() {
    assert_eq!(reveal_offset(&plan(), 9, 950.0, HEIGHT, FOOT), Some(900.0));
}

#[test]
fn a_row_far_away_lands_about_a_third_of_the_way_down_on_a_rows_top() {
    let want = reveal_offset(&plan(), 20, 0.0, HEIGHT, FOOT).expect("it moves");
    assert_eq!(want % 100.0, 0.0, "the view starts on a row's top: {want}");
    let down = 2000.0 - want;
    assert!((100.0..=200.0).contains(&down), "about a third of the clear 480 down: {down}");
    let back = reveal_offset(&plan(), 2, 1500.0, HEIGHT, FOOT).expect("it moves");
    assert_eq!(back, 0.0, "a third above row 2 is past the top of the sheet");
}

#[test]
fn a_row_taller_than_the_clear_part_shows_its_top() {
    let tops = vec![0.0, 100.0, 800.0, 900.0];
    let plan = RowPlan { height: 900.0, tops };
    assert_eq!(reveal_offset(&plan, 1, 0.0, HEIGHT, FOOT), Some(100.0));
}

#[test]
fn nothing_to_reveal_past_the_last_row() {
    assert_eq!(reveal_offset(&plan(), 25, 0.0, HEIGHT, FOOT), None);
}

#[test]
fn a_tall_row_far_away_lands_whole_in_the_clear_part() {
    // Rows 190 tall, as a plasmid's rows are with primers and a search's ribbons over them, and
    // only 200 of the view clear above the island searching.
    let tops: Vec<f64> = (0..=20).map(|i| f64::from(i) * 190.0).collect();
    let plan = RowPlan { height: 3800.0, tops };
    let (height, foot) = (390.0, 190.0);
    let want = reveal_offset(&plan, 3, 0.0, height, foot).expect("it moves");
    assert!(want <= 570.0 && 760.0 <= want + (height - foot), "row 3 (570..760) shows whole: the view starts at {want}");
    assert_eq!(want % 190.0, 0.0, "on a row's top: {want}");
}
