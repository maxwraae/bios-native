//! A plasmid's own small picture: a ring of its real features in their map colours, or a short bar
//! of them when it is linear. It stands beside a plasmid wherever one is named in a list (the
//! sidebar's rows, the tabs, the projects page), so two plasmids tell themselves apart at a glance.
//!
//! A ring is worked out once from a construct ([`of`]) and kept by whoever lists the construct,
//! next to the version it was made from; painting one ([`paint`]) reads nothing.

use std::collections::HashMap;

use bios_core::Construct;
use bios_layout::projects::{self, CardMap, Mark};
use bios_project::{ConstructId, Listed};
use egui::epaint::PathShape;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::{map, theme};

/// The features to draw, worked out once from a construct.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    map: CardMap,
    /// Each feature's colour, by the index `map` names it by.
    colors: Vec<Color32>,
}

impl Ring {
    pub fn circular(&self) -> bool {
        self.map.circular
    }
}

/// The ring for `c`: its features as the map families them, in the colours the map gives them.
pub fn of(c: &Construct) -> Ring {
    let scene = map::scene_of(c);
    let spans: Vec<(i64, i64)> = scene.features.iter().map(|f| (f.start, f.end)).collect();
    let colors = scene.features.iter().map(|f| theme::map_feature_colors(f).0).collect();
    Ring { map: projects::card_map(scene.length, scene.circular, &spans), colors }
}

/// The rings of a project's plasmids, each kept with the version of the file it was drawn from,
/// so reading the project again works out only the rings of what changed.
#[derive(Default)]
pub struct Rings {
    by_id: HashMap<ConstructId, (String, Ring)>,
}

impl Rings {
    pub fn get(&self, id: &ConstructId) -> Option<&Ring> {
        self.by_id.get(id).map(|(_, ring)| ring)
    }

    /// Brings the rings in line with a fresh listing: a ring for each plasmid new or changed since,
    /// none for one gone.
    pub fn update(&mut self, listing: &[(Listed, Construct)]) {
        self.by_id.retain(|id, _| listing.iter().any(|(l, _)| l.id == *id));
        for (listed, c) in listing {
            if self.by_id.get(&listed.id).is_none_or(|(sha, _)| *sha != listed.sha) {
                self.by_id.insert(listed.id.clone(), (listed.sha.clone(), of(c)));
            }
        }
    }

    pub fn clear(&mut self) {
        self.by_id.clear();
    }
}

/// Paints `ring` in a square `size` points wide centred on `center`; `None` is a plain ring, for a
/// plasmid not read yet or a project with none. The track is `TOKENS.ring.track` of the size, so
/// the colours still read at 16 points.
pub fn paint(painter: &Painter, center: Pos2, size: f32, ring: Option<&Ring>) {
    let t = theme::TOKENS.ring;
    let track = (size * t.track).max(1.0);
    let backbone = Stroke::new((size * t.backbone).max(0.75), theme::TOKENS.color.hairline_strong);
    let color_of = |ring: &Ring, i: usize| ring.colors.get(i).copied().unwrap_or(theme::TOKENS.color.hairline_strong);
    if let Some(ring) = ring.filter(|r| !r.map.circular) {
        // A short bar: the molecule's length as a line, the features as segments on it.
        let half = size * t.radius;
        let (left, right) = (center.x - half, center.x + half);
        painter.line_segment([pos2(left, center.y), pos2(right, center.y)], backbone);
        let m = &ring.map;
        let scale = (right - left) / m.line_w.max(1.0) as f32;
        for mark in &m.marks {
            if let Mark::Bar { feature, left: from, width } = mark {
                let x0 = left + (*from - m.line_x0) as f32 * scale;
                let w = (*width as f32 * scale).max(1.0);
                let bar = Rect::from_min_size(pos2(x0, center.y - track / 2.0), vec2(w, track));
                painter.rect_filled(bar, 0.0, color_of(ring, *feature));
            }
        }
        return;
    }
    let radius = size * t.radius;
    painter.circle_stroke(center, radius, backbone);
    let Some(ring) = ring else {
        return;
    };
    let on_ring = |frac: f64| {
        let theta = frac * std::f64::consts::TAU;
        center + vec2(radius * theta.sin() as f32, -radius * theta.cos() as f32)
    };
    for mark in &ring.map.marks {
        if let Mark::Arc { feature, from, to } = mark {
            let steps = (((to - from) * 96.0).ceil() as usize).clamp(2, 96);
            let points: Vec<Pos2> = (0..=steps).map(|s| on_ring(from + (to - from) * s as f64 / steps as f64)).collect();
            painter.add(Shape::Path(PathShape::line(points, Stroke::new(track, color_of(ring, *feature)))));
        }
    }
}

#[cfg(test)]
mod tests {
    use bios_core::{Construct, Feature, Segment, Strand};

    use super::of;

    fn feature(kind: &str, start: usize, end: usize) -> Feature {
        Feature {
            name: kind.into(),
            kind: kind.into(),
            start,
            end,
            strand: Strand::Forward,
            segments: vec![Segment::new(start, end)],
            notes: Vec::new(),
            start_fuzzy: None,
            end_fuzzy: None,
            location_operator: None,
            location_unsupported: None,
        }
    }

    fn construct(circular: bool) -> Construct {
        Construct {
            name: "p".into(),
            circular,
            sequence: "ACGT".repeat(250),
            features: vec![feature("CDS", 10, 400), feature("promoter", 500, 560)],
            ..Construct::default()
        }
    }

    #[test]
    fn a_ring_has_one_colour_for_each_feature_and_follows_the_topology() {
        let ring = of(&construct(true));
        assert!(ring.circular());
        assert_eq!(ring.colors.len(), 2);
        assert!(!of(&construct(false)).circular());
    }
}
