//! What the ring had no room to name. A crowded ring sheds names in several places: a feature too
//! small to aim a leader at, a name too long for any column, the ceiling on how many labels are
//! drawn, and a column packed to the floor. Every one of them has to be written down, or the map
//! looks complete when it is not and nothing can say otherwise.
//!
//! No recorded drawing has these, so the tests check the rule: everything that wanted a name is
//! named once or listed as hidden once, never both and never neither.

use std::collections::HashSet;

use bios_layout::overview::display::{FileFeature, display_features};
use bios_layout::overview::ring_map::{Anchor, RingMap, layout_ring};
use bios_layout::overview::scene::{CUT_FONT, Frame, MapScene};

const L: i64 = 6000;

/// Every glyph 6px wide, as the cut tests measure.
fn measure(text: &str, _font: f64) -> f64 {
    text.chars().count() as f64 * 6.0
}

/// The names of the two dozen features [`crowded`] bunches on one side.
fn bunched() -> Vec<String> {
    (0..24).map(|k| format!("promoter {k}")).collect()
}

/// Thirty-nine features crowded onto one plasmid: three long ones that write their names along
/// their arcs, a dozen of a few bases that draw as ticks, and two dozen bunched on one side where
/// they need more column than the frame has; and thirteen single cutters, most of them bunched on
/// the same side.
fn crowded() -> MapScene {
    let ticks: Vec<String> = (0..12).map(|k| format!("site {k}")).collect();
    let bunched = bunched();
    let mut file = vec![feature("backbone", 3000, 4999), feature("selection", 5000, 5899), feature("origin", 2200, 2899)];
    for (k, name) in ticks.iter().enumerate() {
        let at = 100 + k as i64 * 80;
        file.push(feature(name, at, at + 3));
    }
    for (k, name) in bunched.iter().enumerate() {
        let at = 1100 + k as i64 * 40;
        file.push(feature(name, at, at + 34));
    }
    let cuts = ["EcoRI", "BamHI", "XhoI", "SalI", "PstI", "SphI", "HindIII", "KpnI", "SacI", "NotI", "XbaI", "SpeI", "NcoI"];
    let sites =
        cuts.iter().enumerate().map(|(k, name)| (if k < 10 { 1150 + k as i64 * 70 } else { 3500 + k as i64 * 100 }, (*name).to_owned())).collect();
    MapScene::new(&display_features(&file, false), L, true).with_cuts(sites)
}

fn feature(name: &str, start: i64, end: i64) -> FileFeature<'_> {
    FileFeature { name, kind: "CDS", start, end, forward: true, locations: None, location_unsupported: false }
}

fn ring(scene: &MapScene, frame: Frame) -> RingMap {
    layout_ring(scene, frame, measure)
}

/// A frame too small for the names of [`crowded`].
fn small() -> Frame {
    Frame::ring(720.0, 380.0)
}

/// Every named feature on the ring is named once, along its arc or on a flag, or listed as hidden
/// once.
fn assert_each_feature_named_or_hidden(scene: &MapScene, map: &RingMap) {
    let on_arcs: Vec<usize> = map.arc_labels.iter().map(|l| l.feature).collect();
    let flagged: Vec<usize> = map.flags.iter().map(|f| f.feature).collect();
    let mut seen = HashSet::new();
    for i in on_arcs.iter().chain(&flagged).chain(&map.hidden_features) {
        assert!(seen.insert(*i), "feature {i} ({}) is accounted for twice", scene.features[*i].name);
    }
    let wanted: HashSet<usize> = (0..scene.features.len()).filter(|&i| !scene.features[i].name.is_empty()).collect();
    assert_eq!(seen, wanted, "named along an arc, on a flag, or hidden: every feature exactly one");
}

/// Every cut position has its name in a column or among the hidden, once.
fn assert_each_cut_named_or_hidden(scene: &MapScene, map: &RingMap) {
    let positions: HashSet<i64> = scene.cuts.iter().map(|(at, _)| *at).collect();
    assert_eq!(map.cuts.len(), positions.len(), "every cut keeps its hash");
    let named: Vec<&str> = map.cuts.iter().filter_map(|c| c.label.as_ref()).map(|l| l.text.as_str()).collect();
    let mut all: Vec<&str> = named.iter().copied().chain(map.hidden_cuts.iter().map(String::as_str)).collect();
    all.sort_unstable();
    let mut want: Vec<&str> = scene.cuts.iter().map(|(_, name)| name.as_str()).collect();
    want.sort_unstable();
    assert_eq!(all, want, "named in a column or hidden: every enzyme exactly once");
}

#[test]
fn everything_a_crowded_ring_cannot_name_is_listed_as_hidden() {
    let scene = crowded();
    let map = ring(&scene, small());
    assert_each_feature_named_or_hidden(&scene, &map);
    assert_each_cut_named_or_hidden(&scene, &map);
    // Crowded enough that both kinds lose names, the features from both places they are shed.
    let hidden: Vec<&str> = map.hidden_features.iter().map(|&i| scene.features[i].name.as_str()).collect();
    assert!(hidden.contains(&"site 0"), "a feature a few bases long draws as a tick and names nothing: {hidden:?}");
    assert!(hidden.iter().any(|n| bunched().iter().any(|b| b == n)), "a column packed to the floor: {hidden:?}");
    assert!(!map.hidden_cuts.is_empty(), "and enzyme names shed from the same column");
    assert!(map.more.is_some(), "so the map says it left names out");
}

#[test]
fn hidden_features_are_listed_in_the_order_they_sit_round_the_ring() {
    let scene = crowded();
    let map = ring(&scene, small());
    let starts: Vec<i64> = map.hidden_features.iter().map(|&i| scene.features[i].start).collect();
    assert!(starts.windows(2).all(|w| w[0] <= w[1]), "{starts:?}");
}

#[test]
fn with_enzyme_names_off_a_bare_hash_is_not_a_hidden_name() {
    let scene = crowded();
    let map = ring(&scene, Frame { cut_names: false, ..small() });
    assert!(map.hidden_cuts.is_empty(), "the person asked for hashes alone: {:?}", map.hidden_cuts);
    assert!(map.cuts.iter().all(|c| c.label.is_none()));
    assert_each_feature_named_or_hidden(&scene, &map);
}

#[test]
fn a_ring_with_room_for_every_name_hides_nothing_and_says_nothing() {
    let file = [feature("pol", 100, 1999), feature("env", 3000, 4499)];
    let scene = MapScene::new(&display_features(&file, false), L, true).with_cuts(vec![(2500, "EcoRI".into())]);
    let map = ring(&scene, Frame::ring(1000.0, 600.0));
    assert!(map.hidden_features.is_empty() && map.hidden_cuts.is_empty());
    assert_eq!(map.more, None);
}

/// Turned so the bunch lands on either side, its column with room below it and without.
#[test]
fn the_chip_sits_at_the_foot_of_its_column_clear_of_its_labels_and_the_ring() {
    let scene = crowded();
    for center in [0.0, 0.3, 0.5, 0.8] {
        let frame = Frame { center, ..small() };
        let map = ring(&scene, frame);
        let more = map.more.expect("names were left out");
        // Wider than any "+N more" is set.
        let w = 80.0;
        let (x0, x1) = (more.left(w), more.left(w) + w);
        let (y0, y1) = (more.y - more.h / 2.0, more.y + more.h / 2.0);
        let clear = |bx0: f64, bx1: f64, by0: f64, by1: f64| bx1 <= x0 || bx0 >= x1 || by1 <= y0 || by0 >= y1;
        for f in &map.flags {
            assert!(clear(f.x, f.x + f.w, f.y - f.h / 2.0, f.y + f.h / 2.0), "turned {center}: the chip {:?} sits on {}", (x0, x1, y0, y1), f.text);
        }
        for label in map.cuts.iter().filter_map(|c| c.label.as_ref()) {
            let w = measure(&label.text, CUT_FONT);
            let (lx0, lx1) = match label.anchor {
                Anchor::Start => (label.x, label.x + w),
                Anchor::End => (label.x - w, label.x),
                Anchor::Middle => (label.x - w / 2.0, label.x + w / 2.0),
            };
            assert!(clear(lx0, lx1, label.y - CUT_FONT / 2.0, label.y + CUT_FONT / 2.0), "turned {center}: the chip sits on {}", label.text);
        }
        // Outside the ring: its nearest corner is further from the centre than the backbone.
        let near_x = if more.side > 0.0 { x0 } else { x1 };
        let near_y = if (y0 - map.geom.cyc).abs() < (y1 - map.geom.cyc).abs() { y0 } else { y1 };
        assert!((near_x - map.geom.cx).hypot(near_y - map.geom.cyc) > map.axis_r, "turned {center}: the chip is drawn over the ring");
        assert!(x0 >= 0.0 && x1 <= frame.w && y0 >= 0.0 && y1 <= frame.h, "turned {center}: out of the frame {:?}", (x0, x1, y0, y1));
    }
}
