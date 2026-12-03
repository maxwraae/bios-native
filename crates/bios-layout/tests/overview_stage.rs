//! The shared-scale, tiered stage: several pieces of linear DNA measured against one ruler.

use bios_layout::overview::stage::{Lane, Stage, Window, in_frame, layout_stage, overlaps, tier_lanes, whole, window_on, zoom};

/// The stage every test draws in unless it wants another: 1000 wide, no margin, so a base is a
/// round number of pixels and an assertion says what it means.
fn stage() -> Stage {
    Stage { w: 1000.0, h: 300.0, margin_x: 0.0, lane_h: 40.0, tier_gap: 10.0, up: true, min_lane_px: 0.0 }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// ONE SCALE, WHATEVER THE PIECES ARE. This is the whole claim of the module: a base is the same
/// width on the backbone as it is on the fragment, which is what makes "this much overlap" a
/// thing you can see rather than a number you have to read.
#[test]
fn unequal_pieces_are_drawn_at_one_scale() {
    let lanes = [Lane { length: 1000, at: 0, tier: None }, Lane { length: 100, at: 400, tier: None }];
    let out = layout_stage(&lanes, Window { at: 0.0, bp: 1000.0 }, stage());

    assert!(near(out.scale.px_per_bp, 1.0), "1000 bases across 1000 pixels: {}", out.scale.px_per_bp);
    let (big, small) = (out.places[0], out.places[1]);
    assert!(near(big.x1 - big.x0, 1000.0), "the whole backbone: {big:?}");
    assert!(near(small.x1 - small.x0, 100.0), "a tenth of it, a tenth as wide: {small:?}");
    assert!(near(small.x0, 400.0), "and it starts where it says it does: {small:?}");
}

/// A HOMOLOGY ARM BEGINS BEFORE ZERO. An arm reaches back over backbone that stays, so its piece
/// starts to the left of the ruler's origin — not an error to be clamped away, but the thing the
/// picture exists to show.
#[test]
fn a_piece_may_begin_before_the_rulers_zero() {
    let lanes = [Lane { length: 500, at: 0, tier: None }, Lane { length: 120, at: -38, tier: None }];
    let out = layout_stage(&lanes, Window { at: -50.0, bp: 600.0 }, stage());

    let arm = out.places[1];
    let zero = out.scale.x(0.0);
    assert!(arm.x0 < zero, "the arm starts left of the ruler's zero: {arm:?} vs {zero}");
    assert!(near(arm.x0, out.scale.x(-38.0)), "exactly 38 bases left of it: {arm:?}");
    assert!(arm.visible, "and it is on screen");
}

/// WHERE TWO PIECES SHARE BASES, to the base. The overlap is what makes them join, and a drawing
/// that is a base out is a drawing nobody can check a design by.
#[test]
fn the_shared_stretch_is_found_to_the_base() {
    // A backbone of 5709 and a 120 bp fragment carrying a 38 bp arm back over its right end.
    let lanes = [Lane { length: 5709, at: 0, tier: None }, Lane { length: 120, at: 5709 - 38, tier: None }];
    let found = overlaps(&lanes);

    assert_eq!(found.len(), 1, "one shared stretch: {found:?}");
    assert_eq!((found[0].a, found[0].b), (0, 1));
    assert_eq!(found[0].from, 5671, "it begins 38 bases before the backbone ends");
    assert_eq!(found[0].to, 5708, "and runs to the backbone's last base");
    assert_eq!(found[0].to - found[0].from + 1, 38, "which is 38 bases: {found:?}");
}

/// Pieces that merely touch do not overlap, and must not be drawn as though they did.
#[test]
fn pieces_that_abut_share_nothing() {
    let lanes = [Lane { length: 100, at: 0, tier: None }, Lane { length: 100, at: 100, tier: None }];
    assert_eq!(overlaps(&lanes), Vec::new());
}

/// TWO PIECES THAT OVERLAP NEVER SHARE A TIER, because on one tier they read as a smear and the
/// overlap is the one thing worth seeing.
#[test]
fn overlapping_pieces_are_packed_onto_their_own_tiers() {
    let lanes = [Lane { length: 500, at: 0, tier: None }, Lane { length: 200, at: 400, tier: None }, Lane { length: 200, at: 1000, tier: None }];
    let tiers = tier_lanes(&lanes);

    assert_ne!(tiers[0], tiers[1], "these two share bases: {tiers:?}");
    // The third shares with neither, so it may go back down beside the first.
    assert_eq!(tiers[0], tiers[2], "a piece that shares nothing needs no tier of its own: {tiers:?}");
}

/// A tier somebody asked for is theirs, and a packed piece steps over it rather than sitting in
/// it — the same contract `BandSegment::tier` already has.
#[test]
fn a_tier_that_was_asked_for_is_kept() {
    let lanes = [Lane { length: 500, at: 0, tier: Some(3) }, Lane { length: 500, at: 100, tier: None }];
    let tiers = tier_lanes(&lanes);

    assert_eq!(tiers[0], 3, "it asked for 3: {tiers:?}");
    assert_ne!(tiers[1], 3, "and the packed one went elsewhere: {tiers:?}");
}

/// Tiers stack upward from the ground, which is how an insert reads as standing over a parent.
#[test]
fn tiers_stack_upward_from_the_ground() {
    let lanes = [Lane { length: 500, at: 0, tier: Some(0) }, Lane { length: 500, at: 0, tier: Some(1) }];
    let out = layout_stage(&lanes, Window { at: 0.0, bp: 500.0 }, stage());

    assert!(out.places[1].top < out.places[0].top, "tier 1 is above tier 0: {:?}", out.places);
    assert!(near(out.places[0].bottom, 300.0), "the ground tier sits at the foot: {:?}", out.places[0]);
    assert!(near(out.places[0].top - out.places[1].top, 50.0), "one lane and one gap apart: {:?}", out.places);
    assert!(near(out.height, 90.0), "two lanes and the gap between them: {}", out.height);
}

/// A base of a piece and a pixel of the stage map to each other both ways, or a press on a
/// junction lands somewhere else.
#[test]
fn a_base_and_a_pixel_find_each_other() {
    let lanes = [Lane { length: 120, at: 1000, tier: None }];
    let out = layout_stage(&lanes, Window { at: 900.0, bp: 400.0 }, stage());
    let place = out.places[0];

    for base in [0i64, 1, 59, 119] {
        let x = place.x_of(base as f64, 120);
        assert_eq!(place.bp_at(x, 120), Some(base), "base {base} at x {x}");
    }
    assert_eq!(place.bp_at(place.x0 - 1.0, 120), None, "before it starts");
    assert_eq!(place.bp_at(place.x1 + 1.0, 120), None, "after it ends");
}

/// A PIECE TOO SHORT TO SEE IS STILL DRAWN. Three bases on a six-kilobase stage is a fifth of a
/// pixel; it is widened to the floor about its own centre, so it keeps its place on the ruler
/// even though it loses its scale.
#[test]
fn a_piece_thinner_than_the_floor_is_widened_about_its_centre() {
    let lanes = [Lane { length: 3, at: 3000, tier: None }];
    let stage = Stage { min_lane_px: 6.0, ..stage() };
    let out = layout_stage(&lanes, Window { at: 0.0, bp: 6000.0 }, stage);
    let place = out.places[0];

    assert!(near(place.x1 - place.x0, 6.0), "widened to the floor: {place:?}");
    let middle = out.scale.x(3001.5);
    assert!(near((place.x0 + place.x1) / 2.0, middle), "about its own centre, so it stays put: {place:?}");
    // AND IT SAYS SO. Drawn wider than it is, the stage's one promise — a base is a base
    // everywhere on it — is not kept for this lane, and whoever draws it has to admit that.
    assert!(place.floored, "a widened piece owns up to it: {place:?}");

    // A piece that fits makes no such claim.
    let roomy = layout_stage(&[Lane { length: 400, at: 0, tier: None }], Window { at: 0.0, bp: 1000.0 }, stage);
    assert!(!roomy.places[0].floored, "drawn at its own size: {:?}", roomy.places[0]);
}

/// Zooming holds the base under the pointer where it is, which is what makes a zoom feel like
/// moving closer rather than being thrown somewhere.
#[test]
fn zooming_holds_its_anchor() {
    let bounds = Window { at: 0.0, bp: 6000.0 };
    let before = Window { at: 1000.0, bp: 2000.0 };
    let after = zoom(before, 0.5, Some(1500.0), bounds, 10.0);

    assert!(near(after.bp, 1000.0), "half as wide: {after:?}");
    // 1500 was a quarter of the way across before, so it is a quarter of the way across after.
    let share = (1500.0 - after.at) / after.bp;
    assert!(near(share, 0.25), "the anchor keeps its place: {share} in {after:?}");
}

/// A window never leaves what there is to look at, and one wider than that is centred on it
/// rather than shoved against an end.
#[test]
fn a_window_stays_within_what_there_is() {
    let bounds = Window { at: 0.0, bp: 1000.0 };
    let past = zoom(Window { at: 900.0, bp: 200.0 }, 1.0, Some(1100.0), bounds, 10.0);
    assert!(past.at >= -0.001 && past.at + past.bp <= 1000.001, "held inside: {past:?}");

    let wider = zoom(Window { at: 0.0, bp: 1000.0 }, 4.0, None, bounds, 10.0);
    assert!(near(wider.at + wider.bp / 2.0, 500.0), "centred on what there is: {wider:?}");
}

/// The window a junction flies to holds the junction, with air round it, and never collapses to
/// nothing on a short one.
#[test]
fn flying_to_a_junction_frames_it() {
    let w = window_on(5671, 5708, 10.0, 10.0);
    assert!(w.at <= 5671.0 && w.at + w.bp >= 5709.0, "the whole junction is in it: {w:?}");

    let tiny = window_on(100, 100, 0.0, 40.0);
    assert!(near(tiny.bp, 40.0), "never under the floor: {tiny:?}");
    assert!(near(tiny.at + tiny.bp / 2.0, 100.5), "and the base stays in the middle: {tiny:?}");
}

/// The window that holds everything holds the arm that begins before zero too.
#[test]
fn the_whole_window_holds_every_piece() {
    let lanes = [Lane { length: 5709, at: 0, tier: None }, Lane { length: 120, at: -38, tier: None }];
    let w = whole(&lanes, 20.0);

    assert!(w.at <= -58.0, "air to the left of the arm: {w:?}");
    assert!(w.at + w.bp >= 5729.0, "and past the backbone's end: {w:?}");
}

/// A span of a piece is read on the shared ruler, which is how a seam reported against a child
/// gets drawn against its neighbours.
#[test]
fn a_span_of_a_piece_reads_on_the_shared_ruler() {
    let lane = Lane { length: 120, at: 5671, tier: None };
    assert_eq!(in_frame(lane, 0, 37), (5671, 5708));
}

/// A piece entirely off the side is reported as nothing to draw, so a stage of a thousand pieces
/// lays out only what is on screen.
#[test]
fn a_piece_off_the_side_is_not_visible() {
    let lanes = [Lane { length: 100, at: 0, tier: None }, Lane { length: 100, at: 9000, tier: None }];
    let out = layout_stage(&lanes, Window { at: 0.0, bp: 1000.0 }, stage());

    assert!(out.places[0].visible);
    assert!(!out.places[1].visible, "nine thousand bases away: {:?}", out.places[1]);
}
