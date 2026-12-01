//! A cloning method is code.
//!
//! The claim here is stronger than the one the method files made: not "Bios names no methods" but
//! "a method nobody anticipated costs a file and no change to Bios". So these tests run Gibson as
//! a script, and then run a method invented in the test itself.

use bios_core::model::{Construct, Locus};
use bios_core::plan::script::{compile, run};
use bios_core::plan::{Insert, Where};

fn dna(n: usize, seed: u64) -> String {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    let mut out = String::with_capacity(n);
    for _ in 0..n {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        out.push(['A', 'C', 'G', 'T'][((state >> 33) % 4) as usize]);
    }
    out
}

fn parent() -> Construct {
    Construct {
        name: "rolling-circle".to_string(),
        circular: true,
        sequence: dna(3000, 7),
        features: Vec::new(),
        comments: Vec::new(),
        locus: Locus::default(),
        header: Vec::new(),
    }
}

const GIBSON: &str = include_str!("../src/plan/methods/gibson.rn");

fn insert(name: &str, bp: usize, seed: u64) -> Insert {
    Insert { name: name.to_string(), bases: dna(bp, seed) }
}

#[test]
fn gibson_as_code_plans_the_job_it_used_to_plan_as_a_schema() {
    let method = compile("gibson.rn", GIBSON).expect("Gibson compiles");
    let parent = parent();
    let out = run(&method, &parent, &Where::After(1200), &[insert("V3", 96, 11)]).expect("it plans");

    // A divergent pair, nothing cut: the opening that costs two oligos and the one the old Build
    // place could never express.
    assert_eq!(out.oligos.len(), 2, "a PCR opening costs two oligos");
    assert!(out.oligos[0].primer.tail.is_empty(), "the backbone primers carry no tail: the arms are on the piece");
    assert_eq!(out.pieces.len(), 2, "the amplified backbone, and the piece to buy");

    let bought: Vec<_> = out.pieces.iter().filter(|p| p.bought()).collect();
    assert_eq!(bought.len(), 1);
    let fragment = bought[0];
    assert_eq!(fragment.name, "V3");
    assert_eq!(fragment.middle, dna(96, 11), "the insert's own bases, untouched");

    // The arms are real homology, inside the range the METHOD named, and each reaches the
    // temperature the METHOD named. None of those three numbers is in Bios.
    let (left, right) = (&fragment.left.carry_bases, &fragment.right.carry_bases);
    for arm in [left, right] {
        assert!((18..=60).contains(&arm.len()), "arm of {} bp is outside the method's 18-60", arm.len());
        let tm = bios_core::gibson::gibson_tm(arm).expect("an arm of real bases has a temperature");
        assert!(tm >= 60.0, "{} bp arm reaches only {tm:.1} C", arm.len());
    }
    assert!(parent.sequence.contains(left.as_str()), "the left arm is a copy of the parent");
    assert!(parent.sequence.contains(right.as_str()), "the right arm is a copy of the parent");
}

#[test]
fn the_pieces_a_method_asks_for_put_the_plasmid_back_together() {
    let method = compile("gibson.rn", GIBSON).expect("compiles");
    let parent = parent();
    let insert = insert("V3", 96, 11);
    let out = run(&method, &parent, &Where::After(1200), std::slice::from_ref(&insert)).expect("plans");

    // Path A, by hand: join the strings a supplier would be sent by SEARCHING for what they
    // share. Nothing here reads a coordinate the method wrote.
    let strands: Vec<String> = out.pieces.iter().map(bios_core::plan::kernel::Piece::strand).collect();
    let (a, b) = (&strands[0], &strands[1]);
    let shared = bios_core::gibson::extract_junction_overlap(a, b, 18, 60);
    assert!(!shared.is_empty(), "the two pieces share a stretch to join on");
    let joined = format!("{a}{}", b.get(shared.len()..).unwrap_or(""));
    let closing = bios_core::gibson::extract_junction_overlap(&joined, &joined, 18, 60);
    assert!(!closing.is_empty(), "and the ring closes on itself");
    let circle = joined.get(..joined.len() - closing.len()).unwrap_or("").to_string();

    assert_eq!(circle.len(), parent.sequence.len() + insert.bases.len(), "the product is the parent plus the insert");
    let doubled = format!("{circle}{circle}");
    assert!(doubled.contains(&insert.bases), "the insert is in it");
    assert!(doubled.contains(parent.sequence.get(..200).unwrap_or("")), "and so is the parent");
}

#[test]
fn a_method_says_no_in_its_own_words() {
    let method = compile("gibson.rn", GIBSON).expect("compiles");
    let mut linear = parent();
    linear.circular = false;
    let refused = run(&method, &linear, &Where::After(1200), &[insert("V3", 96, 11)]).expect_err("refused");
    assert!(refused.says.contains("linear"), "{}", refused.says);
    assert!(refused.says.contains("rolling-circle"), "it names the parent: {}", refused.says);
}

#[test]
fn a_method_warns_about_a_fragment_too_small_to_be_synthesised() {
    let method = compile("gibson.rn", GIBSON).expect("compiles");
    let out = run(&method, &parent(), &Where::After(1200), &[insert("tiny", 12, 3)]).expect("plans");
    // The note is on the PIECE, not on the plan. Said against the whole plan it reaches an order
    // sheet as a sentence about every row at once, so the row it is about is the one thing it
    // cannot point at.
    let tiny = out.pieces.iter().find(|p| p.name == "tiny").expect("the piece it is about");
    assert!(tiny.notes.iter().any(|n| n.contains("125 bp")), "{:?}", tiny.notes);
    assert!(out.warnings.is_empty(), "and not against the job as a whole: {:?}", out.warnings);
}

#[test]
fn a_method_says_the_one_temperature_its_tube_runs_at() {
    let method = compile("gibson.rn", GIBSON).expect("compiles");
    let out = run(&method, &parent(), &Where::After(1200), &[insert("V3", 96, 11)]).expect("plans");
    let step = out.steps.iter().find(|s| s.all_pieces).expect("the joining step");
    let settled = step.one_temperature.expect("gibson works to one temperature and says so");
    assert!(settled.settled_at > 50.0 && settled.settled_at <= settled.asked_for, "{settled:?}");
}

// ── A METHOD BIOS HAS NEVER SEEN ─────────────────────────────────────────────────────────────

/// Not a real chemistry — a made-up one, to prove the layer takes code it was not designed for.
/// It buys the insert with a fixed 30-base arm on each side and no temperature anywhere, which no
/// shipped method does and no schema of ours had a shape for.
const INVENTED: &str = r#"
const ARM = 30;

pub fn about() {
    #{ name: "blunt-30", title: "A method invented in a test" }
}

pub fn plan(job) {
    let parent = job.parent();
    let at = job.at();
    let inserts = job.inserts();
    if at.kind != "point" {
        return #{ refused: "this made-up method only opens at a point" };
    }
    let backbone = bios::arc(parent.bases, at.after % parent.length, at.after - 1);
    let head = backbone[0..ARM];
    let tail = backbone[(backbone.len() - ARM)..backbone.len()];
    #{
        pieces: [
            #{ name: parent.name, source: "amplify", template: parent.name, forward: 0, reverse: 1,
               middle: backbone, left: #{ carry: "native" }, right: #{ carry: "native" } },
            #{ name: inserts[0].name, source: "order", what: "fragment", middle: inserts[0].bases,
               left: #{ carry: "neighbour", bases: tail }, right: #{ carry: "neighbour", bases: head } },
        ],
        oligos: [
            #{ name: "F", sequence: backbone[0..22], forward: true },
            #{ name: "R", sequence: bios::revcomp(tail[8..30]), forward: false },
        ],
    }
}
"#;

#[test]
fn a_method_invented_outside_bios_plans_with_no_change_to_bios() {
    let method = compile("blunt-30.rn", INVENTED).expect("an invented method compiles");
    let out = run(&method, &parent(), &Where::After(1200), &[insert("cassette", 400, 31)]).expect("and plans");

    let bought: Vec<_> = out.pieces.iter().filter(|p| p.bought()).collect();
    assert_eq!(bought.len(), 1);
    assert_eq!(bought[0].left.carry_bases.len(), 30, "its own fixed arm, not ours");
    assert_eq!(bought[0].right.carry_bases.len(), 30);

    // And it still has to be true: the pieces must put a plasmid back together.
    let strands: Vec<String> = out.pieces.iter().map(bios_core::plan::kernel::Piece::strand).collect();
    let shared = bios_core::gibson::extract_junction_overlap(&strands[0], &strands[1], 18, 60);
    assert_eq!(shared.len(), 30, "the join is the arm it chose");
}

#[test]
fn a_method_that_will_not_compile_says_where() {
    let e = compile("broken.rn", "pub fn plan(job) {\n    let x = ;\n}\n").expect_err("refused");
    assert!(e.message.contains("error"), "the compiler's own words: {e}");
}

#[test]
fn a_method_that_returns_nonsense_is_refused_rather_than_believed() {
    let method = compile("nonsense.rn", "pub fn plan(job) { 42 }").expect("compiles");
    let e = run(&method, &parent(), &Where::After(1200), &[insert("x", 96, 1)]).expect_err("refused");
    assert!(e.says.contains("refusal or a ring of pieces"), "{}", e.says);
}

#[test]
fn a_method_that_never_finishes_is_stopped() {
    let method = compile("spin.rn", "pub fn plan(job) {\n    let i = 0;\n    while true { i += 1; }\n    #{}\n}").expect("compiles");
    let e = run(&method, &parent(), &Where::After(1200), &[insert("x", 96, 1)]).expect_err("stopped");
    assert!(e.says.contains("did not finish"), "{}", e.says);
}
