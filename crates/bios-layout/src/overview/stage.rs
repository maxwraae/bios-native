//! Several pieces of linear DNA at ONE scale, on tiers.
//!
//! Every other map in Bios is a window onto ONE molecule: [`Viewport`](super::viewport::Viewport)
//! is a centre and a width in *fractions of that molecule*, and `line_x` divides by the molecule's
//! own length. That is exactly right for looking at a plasmid and exactly useless for looking at
//! an assembly, where the question is how several pieces of different lengths lie against each
//! other — "the backbone and this fragment at one base per pixel, the fragment starting thirty
//! eight bases before the backbone's right end".
//!
//! So the stage keeps a shared ruler in BASES that no molecule owns. Each piece says where its
//! first base sits on that ruler, and [`layout_stage`] answers with the rectangle each one fills.
//! A piece whose `at` is negative begins before the ruler's zero, which is not an error and is
//! rather the point: a homology arm reaches back over backbone that stays, and seeing it lie
//! there is what makes a Gibson make sense without a paragraph of explanation.
//!
//! Nothing here draws. A renderer takes a [`Place`], grows it by its own margin, and hands that
//! to [`layout_line`](super::line_map::layout_line) as an ordinary whole-molecule frame — so the
//! piece lays itself out with its features, its ticks and its cut marks, in register with its
//! neighbours, and the stage never has to know what a feature is.

use crate::pileup;

/// One piece on the stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    /// Bases in this piece.
    pub length: i64,
    /// Where its first base sits on the shared ruler, in bases. NEGATIVE IS ALLOWED, and is what
    /// a homology arm reaching back over surviving backbone looks like.
    pub at: i64,
    /// Which tier to draw it on. `None` lets [`tier_lanes`] decide, as `BandSegment::tier` does.
    pub tier: Option<usize>,
}

impl Lane {
    /// One past its last base, on the shared ruler.
    pub fn end(&self) -> i64 {
        self.at + self.length.max(0)
    }
}

/// The window onto the shared ruler, in BASES.
///
/// Deliberately not a fraction. The pieces have different lengths, and the whole claim of the
/// stage is that one base is one width everywhere on it; a fraction would have to be a fraction
/// of something, and there is no such thing here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// The ruler base at the left edge of the drawing.
    pub at: f64,
    /// How many bases the drawing spans.
    pub bp: f64,
}

/// The rectangle to draw in, and how its tiers are spaced. Pixels; no UI types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub w: f64,
    pub h: f64,
    /// Air at each end of the drawing.
    pub margin_x: f64,
    /// How tall one lane's own band is: room for its axis, its features and its numbers.
    pub lane_h: f64,
    /// Air between one tier and the next.
    pub tier_gap: f64,
    /// Tiers stack UPWARD, away from the ground tier, which is how an insert reads as standing
    /// over a parent. `false` stacks them down the page, for a list.
    pub up: bool,
    /// The least a WHOLE PIECE may be drawn. A 3 bp insert on a 6 kb stage is a fifth of a pixel
    /// and simply is not there; a piece you cannot see is worse than one drawn wider than it is,
    /// so it is widened about its own centre and its label says what it really is.
    pub min_lane_px: f64,
}

/// Ruler bases to pixels and back. Everything on the stage goes through this one mapping, so a
/// junction can never land off the boundary it names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// The ruler base at `left`.
    pub at: f64,
    pub px_per_bp: f64,
    /// Where that base sits, in stage pixels.
    pub left: f64,
}

impl Scale {
    /// The scale that fits `window` into `stage`, inside its margins.
    pub fn fit(window: Window, stage: Stage) -> Scale {
        let usable = (stage.w - 2.0 * stage.margin_x).max(1.0);
        let bp = if window.bp.is_finite() && window.bp > 0.0 { window.bp } else { 1.0 };
        Scale { at: window.at, px_per_bp: usable / bp, left: stage.margin_x }
    }

    /// Where ruler base `bp` sits. Fractional, so the gap BETWEEN two bases has a place of its
    /// own — which is what a cut, a junction and a piece's own end all need.
    pub fn x(&self, bp: f64) -> f64 {
        self.left + (bp - self.at) * self.px_per_bp
    }

    /// Which ruler base is under `x`.
    pub fn bp(&self, x: f64) -> f64 {
        if self.px_per_bp.abs() < f64::EPSILON { self.at } else { self.at + (x - self.left) / self.px_per_bp }
    }
}

/// One lane placed, in stage pixels. `lane` indexes the input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub lane: usize,
    pub tier: usize,
    /// Its first base, and one past its last — whether or not either is on screen. `x1 - x0` is
    /// the whole piece at the stage's scale: grow it by a line map's own margin and the piece
    /// lays itself out in register with every other.
    pub x0: f64,
    pub x1: f64,
    /// The band it fills: `top` is the smaller y.
    pub top: f64,
    pub bottom: f64,
    /// No part of it lies within the stage, so nothing need be laid out for it at all.
    pub visible: bool,
    /// IT IS DRAWN WIDER THAN IT IS. Too short to see at this scale, it was widened to the floor
    /// — so it keeps its place on the ruler but loses its scale, and the one promise the stage
    /// makes, that a base is a base everywhere on it, is not kept for this lane. Whoever draws
    /// it has to say so; a piece silently drawn at the wrong size is a lie about its length.
    pub floored: bool,
}

impl Place {
    /// Where base `bp` of THIS PIECE sits, 0-based, in stage pixels.
    pub fn x_of(&self, bp: f64, length: i64) -> f64 {
        if length <= 0 {
            return self.x0;
        }
        self.x0 + (self.x1 - self.x0) * (bp / length as f64)
    }

    /// Which base of this piece is under `x`, 0-based. `None` past either end.
    pub fn bp_at(&self, x: f64, length: i64) -> Option<i64> {
        if length <= 0 || (self.x1 - self.x0).abs() < f64::EPSILON {
            return None;
        }
        let bp = (x - self.x0) / (self.x1 - self.x0) * length as f64;
        (bp >= 0.0 && bp < length as f64).then_some(bp as i64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub scale: Scale,
    pub places: Vec<Place>,
    pub tiers: usize,
    /// How tall the drawing came out, so a column too short for it can say so rather than clip in
    /// silence.
    pub height: f64,
}

/// Where every lane lands, at one scale.
pub fn layout_stage(lanes: &[Lane], window: Window, stage: Stage) -> Staged {
    let scale = Scale::fit(window, stage);
    let tiers = tier_lanes(lanes);
    let count = tiers.iter().copied().max().map_or(0, |t| t + 1);
    let step = stage.lane_h + stage.tier_gap;
    let places = lanes
        .iter()
        .zip(&tiers)
        .enumerate()
        .map(|(i, (lane, &tier))| {
            let (mut x0, mut x1) = (scale.x(lane.at as f64), scale.x(lane.end() as f64));
            // A whole piece thinner than the floor is widened about its own centre, so it keeps
            // its place on the ruler even though it loses its scale.
            let floored = x1 - x0 < stage.min_lane_px;
            if floored {
                let middle = (x0 + x1) / 2.0;
                x0 = middle - stage.min_lane_px / 2.0;
                x1 = middle + stage.min_lane_px / 2.0;
            }
            // The ground tier sits at the foot when tiers stack up, and at the head when down.
            let from_ground = tier as f64 * step;
            let (top, bottom) = if stage.up {
                let bottom = stage.h - from_ground;
                (bottom - stage.lane_h, bottom)
            } else {
                (from_ground, from_ground + stage.lane_h)
            };
            Place { lane: i, tier, x0, x1, top, bottom, visible: x1 > 0.0 && x0 < stage.w, floored }
        })
        .collect();
    let height = if count == 0 { 0.0 } else { count as f64 * stage.lane_h + (count - 1) as f64 * stage.tier_gap };
    Staged { scale, places, tiers: count, height }
}

/// The window that holds every lane, with `pad_bp` of air at each end.
pub fn whole(lanes: &[Lane], pad_bp: f64) -> Window {
    let Some(first) = lanes.first() else {
        return Window { at: 0.0, bp: 1.0 };
    };
    let mut at = first.at;
    let mut end = first.end();
    for lane in lanes {
        at = at.min(lane.at);
        end = end.max(lane.end());
    }
    Window { at: at as f64 - pad_bp, bp: ((end - at) as f64 + 2.0 * pad_bp).max(1.0) }
}

/// The window onto ruler bases `from`..`to` inclusive, with `pad_bp` either side, never narrower
/// than `min_bp`. What pressing a junction flies to.
pub fn window_on(from: i64, to: i64, pad_bp: f64, min_bp: f64) -> Window {
    let (lo, hi) = if from <= to { (from, to) } else { (to, from) };
    let span = (hi - lo + 1) as f64 + 2.0 * pad_bp;
    let bp = span.max(min_bp.max(1.0));
    // Widening to the floor keeps the stretch in the middle rather than against one edge.
    Window { at: lo as f64 - pad_bp - (bp - span) / 2.0, bp }
}

/// Multiplies the width by `factor` (under 1 zooms in) holding `anchor_bp` where it is, kept
/// inside `bounds` and never under `min_bp`.
pub fn zoom(window: Window, factor: f64, anchor_bp: Option<f64>, bounds: Window, min_bp: f64) -> Window {
    let want = (window.bp * factor.max(f64::EPSILON)).clamp(min_bp.max(1.0), bounds.bp.max(min_bp.max(1.0)));
    let anchor = anchor_bp.unwrap_or(window.at + window.bp / 2.0);
    // The anchor keeps the same place in the drawing, so the base under the pointer stays there.
    let share = if window.bp.abs() < f64::EPSILON { 0.5 } else { ((anchor - window.at) / window.bp).clamp(0.0, 1.0) };
    hold(Window { at: anchor - share * want, bp: want }, bounds)
}

/// Slides the window by `d_bp`, kept inside `bounds`.
pub fn pan(window: Window, d_bp: f64, bounds: Window) -> Window {
    hold(Window { at: window.at + d_bp, bp: window.bp }, bounds)
}

/// Keeps a window within what there is to look at. A window wider than the bounds is centred on
/// them rather than shoved against one end.
fn hold(window: Window, bounds: Window) -> Window {
    if window.bp >= bounds.bp {
        return Window { at: bounds.at + (bounds.bp - window.bp) / 2.0, bp: window.bp };
    }
    let at = window.at.clamp(bounds.at, bounds.at + bounds.bp - window.bp);
    Window { at, bp: window.bp }
}

/// One stretch of the ruler that two lanes share: what makes them join, and the thing worth
/// seeing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub a: usize,
    pub b: usize,
    /// On the shared ruler, inclusive.
    pub from: i64,
    pub to: i64,
}

/// Where the lanes overlap on the ruler, each pair once, in ruler order.
pub fn overlaps(lanes: &[Lane]) -> Vec<Overlap> {
    let mut out = Vec::new();
    for (a, one) in lanes.iter().enumerate() {
        for (b, two) in lanes.iter().enumerate().skip(a + 1) {
            let from = one.at.max(two.at);
            let to = one.end().min(two.end());
            if to > from {
                out.push(Overlap { a, b, from, to: to - 1 });
            }
        }
    }
    out.sort_by_key(|o| (o.from, o.to, o.a, o.b));
    out
}

/// A tier for every lane: one that asks for a tier keeps it, and the rest are packed so that no
/// two lanes sharing ruler bases land on the same tier.
///
/// Overlapping pieces on one tier read as a smear, and the overlap is the one thing the drawing
/// exists to show. The packer is [`pileup::pack`], which counts in `usize`, so the ruler is
/// shifted past its most negative base first.
pub fn tier_lanes(lanes: &[Lane]) -> Vec<usize> {
    let shift = lanes.iter().map(|l| l.at).min().unwrap_or(0).min(0);
    let free: Vec<usize> = (0..lanes.len()).filter(|i| lanes[*i].tier.is_none()).collect();
    let starts: Vec<usize> = free.iter().map(|&i| (lanes[i].at - shift).max(0) as usize).collect();
    let ends: Vec<usize> = free.iter().map(|&i| (lanes[i].end() - shift - 1).max(0) as usize).collect();
    let length = lanes.iter().map(|l| (l.end() - shift).max(0) as usize).max().unwrap_or(0);
    let pile = pileup::pack(&starts, &ends, length, 0);
    // A tier somebody asked for is theirs, so a packed lane steps over it rather than sharing it.
    let taken: Vec<usize> = lanes.iter().filter_map(|l| l.tier).collect();
    let mut out = vec![0usize; lanes.len()];
    for (slot, &i) in free.iter().enumerate() {
        let mut tier = pile.lane.get(slot).copied().unwrap_or(0);
        while taken.contains(&tier) {
            tier += 1;
        }
        out[i] = tier;
    }
    for (i, lane) in lanes.iter().enumerate() {
        if let Some(tier) = lane.tier {
            out[i] = tier;
        }
    }
    out
}

/// A span of one lane, as ruler bases. The span is 0-based on the piece, inclusive.
pub fn in_frame(lane: Lane, from: i64, to: i64) -> (i64, i64) {
    (lane.at + from, lane.at + to)
}
