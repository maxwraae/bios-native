//! What the child is annotated with.
//!
//! A frozen child used to carry no features at all: `plan()` set the list to empty, so every
//! plasmid a job produced arrived unreadable, with its resistance marker, its origin and its
//! promoter all gone. These tests pin the two halves of getting that right — what travels, and
//! what must NOT travel because the opening cut it.

use bios_core::model::{Construct, Feature, Locus, Segment, Strand};
use bios_core::plan::{Insert, Where, builtin_method, compile, plan};

fn dna(n: usize, seed: u64) -> String {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    let mut out = String::with_capacity(n);
    for _ in 0..n {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        out.push(['A', 'C', 'G', 'T'][((state >> 33) % 4) as usize]);
    }
    out
}

fn feature(name: &str, start: usize, end: usize) -> Feature {
    Feature {
        name: name.to_string(),
        kind: "CDS".to_string(),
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

/// A parent with three features: one well before the opening, one well after, and one straddling
/// it. Opening at 1200 means the straddler is the one that cannot survive.
fn parent() -> Construct {
    Construct {
        name: "annotated".to_string(),
        circular: true,
        sequence: dna(3000, 7),
        features: vec![feature("ampR", 100, 400), feature("cut through", 1150, 1300), feature("ori", 2000, 2400)],
        comments: vec!["a comment of the parent's own".to_string()],
        locus: Locus { molecule: "DNA".into(), division: "BCT".into(), date: "01-JAN-2020".into() },
        header: vec!["ACCESSION   L09137".to_string()],
    }
}

fn gibson() -> bios_core::plan::Method {
    compile("gibson", builtin_method("gibson").expect("shipped")).expect("compiles")
}

#[test]
fn a_feature_the_opening_did_not_touch_sits_over_the_same_bases_it_did_before() {
    let parent = parent();
    let out = plan(&parent, &Where::After(1200), &[Insert { name: "V3".into(), bases: dna(300, 11) }], &gibson());
    let child = out.child.as_ref().expect("it plans");

    // Not a coordinate: the BASES. A child's origin is wherever its first piece begins — Gibson's
    // backbone starts just after the opening — so an absolute position is the one thing that does
    // NOT carry over, and checking one would only be checking this test's arithmetic against the
    // planner's. What has to hold is that each feature still covers the DNA it was describing.
    for (name, from, to) in [("ampR", 100, 400), ("ori", 2000, 2400)] {
        let f = child.features.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("{name} survives"));
        let was = parent.sequence.get(from..=to).expect("in range");
        let now = child.sequence.get(f.start..=f.end).expect("in range");
        assert_eq!(was, now, "{name} should be over the DNA it was over before");
    }
}

#[test]
fn a_feature_the_opening_cut_through_is_removed_rather_than_left_looking_whole() {
    let out = plan(&parent(), &Where::Span { from: 1100, to: 1400 }, &[Insert { name: "V3".into(), bases: dna(300, 11) }], &gibson());
    let child = out.child.as_ref().expect("it plans");

    assert!(
        child.features.iter().all(|f| f.name != "cut through"),
        "half a CDS annotated as a whole one reads as correct, which is worse than nothing"
    );
    assert!(child.delta.removed.iter().any(|f| f.name == "cut through"), "and it is reported, not silently dropped");
    assert!(child.features.iter().any(|f| f.name == "ampR"), "its neighbours are untouched");
}

#[test]
fn the_dna_that_was_put_in_is_marked_with_its_own_name() {
    let out = plan(&parent(), &Where::After(1200), &[Insert { name: "V3".into(), bases: dna(300, 11) }], &gibson());
    let child = out.child.as_ref().expect("it plans");

    let v3 = child.features.iter().find(|f| f.name == "V3").expect("the insert is annotated");
    assert_eq!(child.sequence.get(v3.start..=v3.end).map(str::len), Some(300), "over exactly the DNA that was added");
    assert_eq!(child.sequence.get(v3.start..=v3.end), Some(dna(300, 11).as_str()), "and it is that DNA");
}

#[test]
fn a_point_change_inside_a_gene_keeps_the_gene_and_says_it_grew() {
    let parent = parent();
    let q5 = compile("q5", builtin_method("q5").expect("shipped")).expect("compiles");
    // The change lands at 1200, which is inside "cut through" (1150-1300). Nothing is removed.
    let out = plan(&parent, &Where::After(1200), &[Insert { name: "E328Q".into(), bases: "GAGCTGTAC".into() }], &q5);
    let child = out.child.as_ref().expect("it plans");

    // A ring of one: nothing of the parent's annotation has any reason to be lost, and dropping
    // the very gene you were mutating is the worst version of getting this wrong.
    for name in ["ampR", "cut through", "ori"] {
        assert!(
            child.features.iter().any(|f| f.name == name),
            "{name} should still be there: {:?}",
            child.features.iter().map(|f| &f.name).collect::<Vec<_>>()
        );
    }

    // And it is 9 bases longer, because the 9 bases went inside it.
    let gene = child.features.iter().find(|f| f.name == "cut through").expect("it is there");
    assert_eq!(gene.span(child.sequence.len()), 151 + 9, "it grew by what was put in it");
    assert!(
        child.delta.truncated.iter().any(|t| t.after.name == "cut through" && t.bridged && t.lost_bases == 0),
        "and that is reported as a feature that grew, not one that was damaged"
    );
}
