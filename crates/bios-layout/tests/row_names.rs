//! A feature's name in the rows when it does not fit inside its bar: printed beside the bar, on the
//! bar's own lane, to the right of it or, against the row's right edge, to the left, and packed
//! with the bar so the next one never runs into it.

use bios_layout::row_features::{BESIDE_GAP, Beside, Kind, NAME_CHAR_PX, PACK_GAP, RowFeature, RowPieces, beside_text, pieces_for_row};
use bios_layout::rows::Row;

/// Sixty bases at ten pixels each: a row 600 wide.
const ROW: Row = Row { index: 0, start: 0, end: 59 };
const NEXT_ROW: Row = Row { index: 1, start: 60, end: 119 };
const CHAR_WIDTH: f64 = 10.0;
const LENGTH: i64 = 600;
const LONG: &str = "my really long feature name here";

fn feature(start: i64, end: i64, name: &str) -> RowFeature<'_> {
    RowFeature { start, end, forward: true, directional: true, name, locations: None, bases: None, runs: None }
}

fn laid_in(features: &[RowFeature], row: Row, kind: Kind) -> RowPieces {
    pieces_for_row(features, row, CHAR_WIDTH, LENGTH, kind, None, false)
}

fn laid(features: &[RowFeature]) -> RowPieces {
    laid_in(features, ROW, Kind::Feature)
}

/// The room a whole name is given, as the layout reckons it.
fn reckoned(name: &str) -> f64 {
    name.encode_utf16().count() as f64 * NAME_CHAR_PX
}

fn besides(pieces: &RowPieces) -> Vec<Beside> {
    pieces.pieces.iter().filter_map(|p| p.beside).collect()
}

#[test]
fn a_short_bar_with_a_long_name_prints_it_beside_the_bar_on_the_right() {
    // Five bases are 50 pixels; the name needs over 200.
    let got = laid(&[feature(10, 14, LONG)]);
    let whole = LONG.chars().count();
    assert_eq!(got.pieces.len(), 1);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 150.0 + BESIDE_GAP, right: true, width: reckoned(LONG), chars: whole }));
    assert_eq!(beside_text(LONG, &Beside { x: 0.0, right: true, width: reckoned(LONG), chars: whole }), LONG, "all of it prints");
    assert_eq!(got.lanes, 1);
}

#[test]
fn against_the_row_s_right_edge_the_name_flips_to_the_left() {
    // The bar ends at 550: to the right there are 50 pixels, to the left 500.
    let got = laid(&[feature(50, 54, LONG)]);
    assert_eq!(got.pieces[0].beside, Some(Beside { x: 500.0 - BESIDE_GAP, right: false, width: reckoned(LONG), chars: LONG.chars().count() }));
    // A bar cut by the row's right edge has no room at all on that side.
    let cut = laid(&[feature(55, 64, LONG)]);
    assert!(cut.pieces[0].cut_right);
    assert_eq!(cut.pieces[0].beside.map(|b| (b.x, b.right)), Some((550.0 - BESIDE_GAP, false)));
}

#[test]
fn packing_keeps_the_next_bar_clear_of_the_name() {
    let name_end = 150.0 + BESIDE_GAP + reckoned(LONG);
    // Bases 20..29 start at 200: clear of the bar (it ends at 150) but not of its name.
    let crowded = laid(&[feature(10, 14, LONG), feature(20, 29, "ori")]);
    let (long, next) = (&crowded.pieces[0], &crowded.pieces[1]);
    assert!(next.x_start < name_end);
    assert_ne!(long.lane, next.lane, "the next bar takes another lane rather than run into the name");
    assert_eq!(crowded.lanes, 2);
    // Past the name and the packing gap, it shares the lane.
    let clear = laid(&[feature(10, 14, LONG), feature(40, 49, "ori")]);
    assert!(clear.pieces[1].x_start >= name_end + PACK_GAP);
    assert_eq!((clear.pieces[0].lane, clear.pieces[1].lane, clear.lanes), (0, 0, 1));
    // A name flipped to the left is kept clear of the bar before it the same way.
    let before = laid(&[feature(30, 39, "ori"), feature(50, 54, LONG)]);
    assert_ne!(before.pieces[0].lane, before.pieces[1].lane);
}

#[test]
fn a_name_that_fits_stays_inside_and_packs_as_before() {
    // "gene" needs about 34 pixels and the bar is 200; the next bar is 20 pixels after it.
    let got = laid(&[feature(10, 29, "gene"), feature(32, 41, "ori")]);
    assert!(besides(&got).is_empty());
    assert_eq!((got.pieces[0].lane, got.pieces[1].lane, got.lanes), (0, 0, 1));
    assert_eq!((got.pieces[0].x_start, got.pieces[0].width, got.pieces[1].x_start), (100.0, 200.0, 320.0));
    // Two features over the same bases still take two lanes, names or not.
    let stacked = laid(&[feature(10, 29, "gene"), feature(15, 24, "ori")]);
    assert!(besides(&stacked).is_empty());
    assert_eq!(stacked.lanes, 2);
}

#[test]
fn a_feature_in_several_pieces_is_named_once_a_row_and_not_beside_a_piece_that_holds_it() {
    // Two three-base pieces joined by a dash: one name, beside the last of them.
    let pieces = [(10, 12), (20, 22)];
    let joined = RowFeature { locations: Some(&pieces), ..feature(10, 22, LONG) };
    let got = laid(&[joined]);
    let named: Vec<_> = got.pieces.iter().filter(|p| p.beside.is_some()).collect();
    assert_eq!(named.len(), 1);
    assert_eq!((named[0].start, named[0].end, named[0].connector), (20, 22, false));
    assert_eq!(named[0].beside.map(|b| (b.x, b.right)), Some((230.0 + BESIDE_GAP, true)));
    // One piece wide enough to hold the name holds it, and nothing prints beside the short one.
    let wide = [(10, 12), (20, 49)];
    let holds = RowFeature { locations: Some(&wide), ..feature(10, 49, "promoter") };
    assert!(besides(&laid(&[holds])).is_empty());
    // A row holding only the dash between two pieces says nothing: the dash is not the feature.
    let apart = [(5, 8), (200, 205)];
    let far = RowFeature { locations: Some(&apart), ..feature(5, 205, LONG) };
    let between = laid_in(&[far], NEXT_ROW, Kind::Feature);
    assert!(between.pieces.iter().all(|p| p.connector));
    assert!(besides(&between).is_empty());
    // Across a row's end each row says it once: on the left before the edge, on the right after it.
    let across = feature(55, 64, LONG);
    assert_eq!(besides(&laid(&[across])).iter().map(|b| b.right).collect::<Vec<_>>(), [false]);
    assert_eq!(besides(&laid_in(&[across], NEXT_ROW, Kind::Feature)).iter().map(|b| b.right).collect::<Vec<_>>(), [true]);
}

#[test]
fn with_no_room_for_all_of_it_the_roomier_side_takes_as_much_as_fits() {
    let name = "abcdefghij".repeat(10);
    // Bases 20..29: 196 pixels to the left, 296 to the right, and the name wants 640.
    let got = laid(&[feature(20, 29, &name)]);
    let beside = got.pieces[0].beside.expect("a name beside the bar");
    assert!(beside.right);
    assert_eq!(beside.x, 300.0 + BESIDE_GAP);
    assert!(beside.x + beside.width <= 600.0, "inside the row");
    let shown = beside_text(&name, &beside);
    assert!(shown.ends_with('…'));
    assert_eq!(shown.chars().count(), beside.chars + 1);
    assert!(name.starts_with(shown.trim_end_matches('…')));
    // A bar across the whole row has no room either side, and says nothing more.
    assert!(besides(&laid(&[feature(0, 59, &name)])).is_empty());
}

#[test]
fn a_nameless_feature_prints_nothing_beside_and_a_primer_and_an_orf_do() {
    assert!(besides(&laid(&[feature(10, 14, "")])).is_empty());
    // A primer's name always stands beside it, by its 5' end when there is room (`primer_names.rs`).
    assert_eq!(besides(&laid_in(&[feature(10, 14, LONG)], ROW, Kind::Primer)).len(), 1);
    assert_eq!(besides(&laid_in(&[feature(10, 14, LONG)], ROW, Kind::Orf)).len(), 1);
    assert_eq!(besides(&laid_in(&[feature(10, 14, LONG)], ROW, Kind::Part)).len(), 1);
}
