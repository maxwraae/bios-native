//! A primer's name in the rows: beside its 5' end, as it always stood, until that side would run
//! off the row; then past its 3' end; and when neither side holds all of it, as much as fits on the
//! roomier side. Never off the row, where it cannot be seen.

use bios_layout::row_features::{BESIDE_GAP, Beside, CHEV, Kind, NAME_GAP, PRIMER_NAME_PX, RowFeature, RowPieces, beside_text, pieces_for_row};
use bios_layout::rows::Row;

/// Sixty bases at ten pixels each: a row 600 wide.
const ROW: Row = Row { index: 0, start: 0, end: 59 };
const CHAR_WIDTH: f64 = 10.0;
const LENGTH: i64 = 600;
/// 25 characters: 155 pixels as the layout reckons a primer's name.
const NAME: &str = "HBB_LCR_forward_primer_01";

fn primer(start: i64, end: i64, forward: bool, name: &str) -> RowFeature<'_> {
    RowFeature { start, end, forward, directional: true, name, locations: None, bases: None, runs: None }
}

fn laid(features: &[RowFeature]) -> RowPieces {
    pieces_for_row(features, ROW, CHAR_WIDTH, LENGTH, Kind::Primer, None, false)
}

fn whole(name: &str) -> f64 {
    name.encode_utf16().count() as f64 * PRIMER_NAME_PX
}

#[test]
fn with_room_the_name_stands_by_the_5_prime_end() {
    // Forward, from base 30: its 5' end is at 300, so the name ends just left of it.
    let got = laid(&[primer(30, 49, true, NAME)]);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 300.0 - NAME_GAP, right: false, width: whole(NAME), chars: 25 }));
    // Reverse, ending at base 20: its 5' end is the right edge of column 20, 210.
    let got = laid(&[primer(5, 20, false, NAME)]);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 210.0 + NAME_GAP, right: true, width: whole(NAME), chars: 25 }));
}

#[test]
fn a_5_prime_end_near_the_row_s_edge_puts_the_name_past_the_3_prime_end() {
    // Forward from base 2: 20 pixels to its left, far short of 155. Past its 3' point instead.
    let got = laid(&[primer(2, 21, true, NAME)]);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 220.0 + CHEV + BESIDE_GAP, right: true, width: whole(NAME), chars: 25 }));
    // Reverse ending at base 57: 20 pixels to its right. Before its 3' point instead.
    let got = laid(&[primer(40, 57, false, NAME)]);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 400.0 - CHEV - BESIDE_GAP, right: false, width: whole(NAME), chars: 25 }));
}

#[test]
fn with_room_on_neither_side_the_roomier_takes_what_fits_and_an_ellipsis() {
    // Bases 8 to 53: 80 - 9 = 71 pixels left of the 5' end, 600 - 540 - 4 - 4 = 52 past the 3' end.
    let got = laid(&[primer(8, 53, true, NAME)]);
    let beside = got.pieces[0].beside.expect("a name");
    assert_eq!((beside.x, beside.right), (80.0 - NAME_GAP, false));
    assert_eq!(beside.chars, ((80.0 - NAME_GAP) / PRIMER_NAME_PX).floor() as usize - 1);
    assert!(beside.width <= 80.0 - NAME_GAP);
    assert_eq!(beside_text(NAME, &beside), "HBB_LCR_fo…");
}

#[test]
fn a_name_off_the_row_is_never_printed_and_packing_keeps_it_clear() {
    for p in [primer(0, 19, true, NAME), primer(40, 59, false, NAME), primer(2, 21, true, NAME), primer(30, 49, true, NAME)] {
        let got = laid(&[p]);
        let b = got.pieces[0].beside.expect("a name");
        let (left, right) = if b.right { (b.x, b.x + b.width) } else { (b.x - b.width, b.x) };
        assert!(left >= 0.0 && right <= 600.0, "{p:?} put its name at {left}..{right}");
    }
    // The second primer starts just past the first one's 3' end, where the first one's name now
    // stands: it takes the next lane.
    let got = laid(&[primer(2, 21, true, NAME), primer(24, 40, true, "b")]);
    assert_eq!(got.lanes, 2);
}
