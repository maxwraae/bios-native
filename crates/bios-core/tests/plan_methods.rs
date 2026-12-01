//! Seven cloning methods, each of them code, each of them verified.
//!
//! This is the file that decides whether "a method is code" is true or a slogan. For every method
//! it asks the same two questions, and neither of them can be answered by the method itself:
//!
//!   1. Does it plan?
//!   2. **Do the pieces it asks for put the plasmid it claims back together?**
//!
//! The second is answered by `script::assemble`, which reads only what each end carries and how
//! much of that survives the tube. A method that is wrong about its chemistry fails it, and has no
//! way to say otherwise.

use bios_core::model::{Construct, Locus};
use bios_core::plan::kernel::Piece;
use bios_core::plan::script::{Proposal, assemble, compile, run};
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

/// A parent with no restriction site in it by accident, so each method meets only what it asked
/// for. `extra` is spliced in at known places for the methods that need a site.
fn parent_named(name: &str, bases: String) -> Construct {
    Construct {
        name: name.to_string(),
        circular: true,
        sequence: bases,
        features: Vec::new(),
        comments: Vec::new(),
        locus: Locus::default(),
        header: Vec::new(),
    }
}

fn scrub(mut seq: String, sites: &[&str]) -> String {
    loop {
        let mut hit = None;
        for site in sites {
            let rc = bios_core::seq::revcomp(site);
            for pattern in [site.to_string(), rc] {
                if let Some(i) = seq.find(&pattern) {
                    hit = Some(i);
                }
            }
        }
        let Some(i) = hit else { return seq };
        let swap = if seq.as_bytes().get(i) == Some(&b'A') { "C" } else { "A" };
        seq.replace_range(i..i + 1, swap);
    }
}

const SITES: [&str; 3] = ["GGTCTC", "GAATTC", "AAGCTT"];

fn clean_parent() -> Construct {
    parent_named("rolling-circle", scrub(dna(3000, 7), &SITES))
}

fn insert(name: &str, bp: usize, seed: u64) -> Insert {
    Insert { name: name.to_string(), bases: scrub(dna(bp, seed), &SITES) }
}

fn method(file: &str, source: &str) -> bios_core::plan::script::Method {
    compile(file, source).unwrap_or_else(|e| panic!("{file} does not compile:\n{e}"))
}

const GIBSON: &str = include_str!("../src/plan/methods/gibson.rn");
const Q5: &str = include_str!("../src/plan/methods/q5.rn");
const GOLDEN_GATE: &str = include_str!("../src/plan/methods/golden-gate.rn");
const RESTRICTION: &str = include_str!("../src/plan/methods/restriction.rn");
const USER: &str = include_str!("../src/plan/methods/user.rn");
const GATEWAY: &str = include_str!("../src/plan/methods/gateway.rn");
const LCR: &str = include_str!("../src/plan/methods/lcr.rn");

/// Every method's plan has to answer the one question that matters.
fn rebuilds(out: &Proposal, what: &str) -> String {
    let made = assemble(&out.pieces).unwrap_or_else(|e| panic!("{what}: the pieces make nothing — {e}"));
    assert_eq!(made.seams.len(), out.pieces.len(), "{what}: a ring of n pieces has n seams");
    places_cover_the_child(&made, &out.pieces, what);
    seams_are_where_they_say_they_are(&made, what);
    made.sequence
}

/// WHERE EACH JUNCTION LANDS, for every method Bios ships.
///
/// The test is the only one worth making: read the child at the place the seam gives, and it must
/// spell what the seam says it reads. A position that is merely plausible is worth nothing — it is
/// what a person points at to decide whether to believe the assembly, and what a sequencing primer
/// would be designed against.
fn seams_are_where_they_say_they_are(made: &bios_core::plan::Assembled, what: &str) {
    let len = made.sequence.len();
    let twice = format!("{}{}", made.sequence, made.sequence);
    for (i, seam) in made.seams.iter().enumerate() {
        if seam.reads.is_empty() {
            assert_eq!(seam.child_start, seam.child_end, "{what}: junction {i} has no bases, so it is a point");
            continue;
        }
        let from = seam.child_start as usize;
        let span = if seam.child_end >= seam.child_start {
            (seam.child_end - seam.child_start + 1) as usize
        } else {
            (len as i64 - seam.child_start + seam.child_end + 1) as usize
        };
        assert_eq!(span, seam.reads.len(), "{what}: junction {i} is placed {span} bp wide but reads {} bp", seam.reads.len());
        let on_child = twice.get(from..from + span).unwrap_or_default();
        assert!(
            on_child.eq_ignore_ascii_case(&seam.reads),
            "{what}: junction {i} is placed at {}..{} where the child reads {on_child}, but it says it reads {}",
            seam.child_start + 1,
            seam.child_end + 1,
            seam.reads
        );
    }
}

/// WHERE THE PIECES LAND, for every method Bios ships.
///
/// A picture of an assembly is only worth looking at if every base of the child belongs to a piece
/// somebody can obtain. Two things are checked, and neither is equality with the piece's own
/// length: what LANDS is not what you ORDER — a method whose tails an enzyme takes off in the tube
/// orders more bases than arrive on the product.
fn places_cover_the_child(made: &bios_core::plan::Assembled, pieces: &[Piece], what: &str) {
    let len = made.sequence.len() as i64;
    assert_eq!(made.places.len(), pieces.len(), "{what}: every piece lands somewhere");
    let mut covered = vec![false; made.sequence.len()];
    for (i, ((from, to), piece)) in made.places.iter().zip(pieces).enumerate() {
        assert!((0..len).contains(from) && (0..len).contains(to), "{what}: piece {i} lands off the child at {from}..{to}");
        let span = if from <= to { to - from + 1 } else { len - from + to + 1 };
        assert!(span <= piece.length() as i64, "{what}: piece {i} lands {span} bp but is only {} bp long", piece.length());
        for n in 0..span {
            if let Some(slot) = covered.get_mut(((from + n).rem_euclid(len)) as usize) {
                *slot = true;
            }
        }
    }
    assert!(covered.iter().all(|c| *c), "{what}: {} bases of the child belong to no piece", covered.iter().filter(|c| !**c).count());
}

/// Is `needle` somewhere on this circle, read through the origin?
fn on_circle(circle: &str, needle: &str) -> bool {
    !needle.is_empty() && format!("{circle}{circle}").contains(needle)
}

// ── THE SEVEN ────────────────────────────────────────────────────────────────────────────────

#[test]
fn gibson_plans_and_rebuilds() {
    let parent = clean_parent();
    let ins = insert("V3", 96, 11);
    let out = run(&method("gibson.rn", GIBSON), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "gibson");

    assert_eq!(out.oligos.len(), 2, "a PCR opening costs two oligos");
    assert!(out.oligos.iter().all(|o| o.primer.tail.is_empty()), "the backbone primers carry no tail");
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len(), "parent plus insert, with no scar");
    assert!(on_circle(&product, &ins.bases), "the insert is in it");
    let fragment = out.pieces.iter().find(|p| p.bought()).expect("one piece is bought");
    for arm in [&fragment.left.carry_bases, &fragment.right.carry_bases] {
        assert!((18..=60).contains(&arm.len()), "arm {} bp outside the method's own 18-60", arm.len());
        assert!(on_circle(&parent.sequence, arm), "an arm is a copy of the parent");
    }
}

#[test]
fn q5_is_a_ring_of_one_and_rebuilds() {
    let parent = clean_parent();
    let ins = insert("E328Q", 9, 5);
    let out = run(&method("q5.rn", Q5), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "q5");

    assert_eq!(out.pieces.len(), 1, "ONE piece, whose two ends are each other's partner");
    assert_eq!(out.oligos.len(), 2);
    assert!(out.pieces.iter().all(|p| !p.bought()), "nothing is synthesised: it is a PCR");
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len());
    // The whole point of the second check: the two tails must rejoin in the RIGHT ORDER. A plan
    // that reassembles them backwards gives exactly the right length and the wrong plasmid.
    assert!(on_circle(&product, &ins.bases), "the change reads in the order it was given");
}

/// A WHOLE-PLASMID CHANGE IS NOT AN OVERLAP, so its two halves must never be merged into one.
///
/// Q5 splits the change across the two 5' tails of a divergent primer pair — `Carry::Seam`, which
/// is new DNA "in neither neighbour". Whether two ends shared a stretch used to be inferred from
/// the string that had been written instead of from what the ends declare, so a tail that merely
/// BEGAN with the same bases as the other was trimmed away as a copy of it: a change of six Gs
/// came back as three. The product was then exactly the length of the parent with no change in
/// it, and the wrong sequence — the mistake this method's own comments call the easiest to make
/// in whole-plasmid mutagenesis and the hardest to see.
///
/// It held for a random nine bases, which is why it went unseen, and failed for every homopolymer,
/// repeat and codon swap — which is most of what anybody actually orders.
#[test]
fn q5_keeps_both_halves_of_a_change_whose_two_tails_read_alike() {
    let parent = clean_parent();
    for bases in ["GG", "GGT", "GGGGGG", "GCTGCT", "AAAAAAAAAA", "ATATATATAT"] {
        let ins = Insert { name: "swap".to_string(), bases: bases.to_string() };
        let out = run(&method("q5.rn", Q5), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
        let product = rebuilds(&out, "q5");
        assert_eq!(product.len(), parent.sequence.len() + bases.len(), "{bases:?} came back short of its own change");
        assert!(on_circle(&product, bases), "{bases:?} reads on the product it was put into");
    }
}

#[test]
fn q5_refuses_a_change_too_big_for_a_primer_tail_and_names_the_way_round_it() {
    let out = run(&method("q5.rn", Q5), &clean_parent(), &Where::After(1200), &[insert("cassette", 400, 9)]).expect_err("refused");
    assert!(out.says.contains("400 bp"), "{}", out.says);
    assert!(out.says.contains("gibson"), "it names a method that can: {}", out.says);
}

#[test]
fn golden_gate_plans_and_rebuilds_with_only_four_of_eleven_bases_surviving() {
    let parent = clean_parent();
    let ins = insert("part", 300, 13);
    let out = run(&method("golden-gate.rn", GOLDEN_GATE), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "golden-gate");

    // THE THING THE SCHEMA COULD NOT SAY. Eleven bases are ordered on each end; four reach the
    // product. If `keep` were ignored the product would be 14 bp longer at every junction.
    let part = out.pieces.iter().find(|p| p.bought()).expect("the part is bought");
    assert_eq!(part.left.carry_bases.len(), 11, "site + spacer + overhang is ordered");
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len() + 8, "four surviving bases at each of two junctions");
    assert!(on_circle(&product, &ins.bases));

    // And no recognition site is left in the product, which is why the tube can be cycled.
    assert!(!on_circle(&product, "GGTCTC"), "the enzyme cannot cut what it made");
    assert!(!on_circle(&product, &bios_core::seq::revcomp("GGTCTC")));
}

#[test]
fn golden_gate_refuses_an_internal_site_because_the_enzyme_would_cut_it_too() {
    let parent = clean_parent();
    let mut bad = insert("undomesticated", 300, 13);
    bad.bases.replace_range(100..106, "GGTCTC");
    let e = run(&method("golden-gate.rn", GOLDEN_GATE), &parent, &Where::After(1200), &[bad]).expect_err("refused");
    assert!(e.says.contains("internal") && e.says.contains("GGTCTC"), "{}", e.says);
    assert!(e.says.contains("Domesticate"), "{}", e.says);
}

#[test]
fn restriction_ligation_plans_from_the_enzyme_table_and_rebuilds() {
    // A parent carrying EcoRI and HindIII exactly once each.
    let mut bases = scrub(dna(3000, 21), &SITES);
    bases.replace_range(600..606, "GAATTC");
    bases.replace_range(1400..1406, "AAGCTT");
    let parent = parent_named("pUC-ish", bases);
    let ins = insert("gene", 400, 17);

    let at = Where::Enzymes { names: ["EcoRI".into(), "HindIII".into()], arc: None, keep_sites: true };
    let out = run(&method("restriction.rn", RESTRICTION), &parent, &at, std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "restriction");

    // Every end's geometry came from the table. EcoRI leaves a 4-base 5' overhang; nobody typed 4.
    let vector = &out.pieces[0];
    assert_eq!(vector.left.carry_bases.len(), 4, "the overhang the enzyme actually leaves");
    assert_eq!(vector.right.carry_bases.len(), 4);
    assert!(on_circle(&product, &ins.bases), "the insert went in");
    // Both sites are reconstituted, which is what a sticky-end ligation does.
    assert!(on_circle(&product, "AATT") && on_circle(&product, "AGCT"));
    assert!(out.warnings.iter().any(|w| w.contains("Dephosphorylate")), "{:?}", out.warnings);
}

/// A FOUR-BASE STICKY END SAYS NOTHING, and must not pretend otherwise. Found by driving the
/// Build place through this method: its two junctions read "AATT" and "AGCT", and the page showed
/// each of them at a melting temperature of about minus sixty degrees and in red for annealing
/// somewhere else as well. Both are arithmetic on four bases, not facts about the plasmid: the
/// nearest-neighbour model has nothing to say at that length, and a four-base stretch is found
/// all over any sequence by chance. The crate has declined to judge a REBUILD on a join this
/// short since it was written; a junction now declines in the same way about itself.
#[test]
fn a_junction_too_short_to_be_evidence_says_nothing_about_itself() {
    let mut bases = scrub(dna(3000, 21), &SITES);
    bases.replace_range(600..606, "GAATTC");
    bases.replace_range(1400..1406, "AAGCTT");
    let parent = parent_named("pUC-ish", bases);
    let ins = insert("gene", 400, 17);

    let at = Where::Enzymes { names: ["EcoRI".into(), "HindIII".into()], arc: None, keep_sites: true };
    let out = run(&method("restriction.rn", RESTRICTION), &parent, &at, std::slice::from_ref(&ins)).expect("plans");
    let made = assemble(&out.pieces).expect("the pieces make a plasmid");
    assert_eq!(made.seams.len(), 2, "a vector and an insert make two joins");
    for seam in &made.seams {
        assert_eq!(seam.reads.len(), 4, "the overhang the enzyme leaves");
        assert_eq!(seam.tm, None, "no melting temperature for four bases: {:?}", seam.tm);
        assert_eq!(seam.unambiguous(), None, "neither sound nor a fault: it cannot be told");
    }

    // And a junction long enough to be evidence still answers both questions, so the rule costs
    // nothing where it does not apply.
    let gibson = run(&method("gibson.rn", GIBSON), &parent, &at, std::slice::from_ref(&ins)).expect("plans");
    let long = assemble(&gibson.pieces).expect("the pieces make a plasmid");
    assert!(long.seams.iter().all(|s| s.reads.len() >= 8));
    assert!(long.seams.iter().all(|s| s.tm.is_some()), "a Gibson arm has a melting temperature");
    assert!(long.seams.iter().all(|s| s.unambiguous() == Some(true)), "and lands in one place");
}

#[test]
fn restriction_ligation_refuses_an_internal_site_in_the_insert() {
    let mut bases = scrub(dna(3000, 21), &SITES);
    bases.replace_range(600..606, "GAATTC");
    bases.replace_range(1400..1406, "AAGCTT");
    let parent = parent_named("pUC-ish", bases);
    let mut bad = insert("gene", 400, 17);
    bad.bases.replace_range(200..206, "GAATTC");

    let at = Where::Enzymes { names: ["EcoRI".into(), "HindIII".into()], arc: None, keep_sites: true };
    let e = run(&method("restriction.rn", RESTRICTION), &parent, &at, &[bad]).expect_err("refused");
    assert!(e.says.contains("internal") && e.says.contains("EcoRI"), "{}", e.says);
}

#[test]
fn user_cloning_plans_and_puts_the_uracil_where_the_order_form_needs_it() {
    let parent = clean_parent();
    // The insert has to END ON A T, because the uracil replaces one. That is a constraint on the
    // IDENTITY of a base, which is exactly what the schema had no way to express.
    let mut ins = insert("gene", 400, 19);
    ins.bases.replace_range(399..400, "T");
    let out = run(&method("user.rn", USER), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "user");

    assert_eq!(out.oligos.len(), 4, "two dU primers per piece");
    // THE NUMBER THAT HAD NO FIELD. An oligo ordered as plain DNA is inert.
    for oligo in &out.oligos {
        assert!(oligo.what.contains("dU primer") && oligo.what.contains("U at base"), "{}", oligo.what);
    }
    // The overhang is 8-10 bases and ENDS IN A T, because the uracil replaces one.
    for piece in &out.pieces {
        for end in [&piece.left, &piece.right] {
            assert!((8..=10).contains(&end.carry_bases.len()), "{} bases", end.carry_bases.len());
            assert!(end.carry_bases.ends_with('T'), "an overhang with no T has no base for the uracil: {}", end.carry_bases);
        }
    }
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len());
    assert!(on_circle(&product, ins.bases.get(..100).unwrap_or("")));
}

#[test]
fn user_cloning_refuses_when_there_is_no_t_for_the_uracil_to_replace() {
    let parent = clean_parent();
    let mut ins = insert("gene", 400, 19);
    ins.bases.replace_range(399..400, "G");
    let e = run(&method("user.rn", USER), &parent, &Where::After(1200), &[ins]).expect_err("refused");
    assert!(e.says.contains("does not end in a T"), "{}", e.says);
    assert!(e.says.contains("uracil"), "{}", e.says);
    // And it names a method that needs no modified base, because a refusal that leaves you
    // nowhere to go is only half an answer.
    assert!(e.says.contains("gibson"), "{}", e.says);
}

#[test]
fn gateway_junctions_read_a_sequence_neither_parent_spelled() {
    const ATTB1: &str = "ACAAGTTTGTACAAAAAAGCAGGCT";
    let parent = clean_parent();
    let ins = insert("GOI", 600, 23);
    let at = Where::Span { from: 1000, to: 1500 };
    let out = run(&method("gateway.rn", GATEWAY), &parent, &at, std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "gateway");

    assert!(out.oligos.is_empty(), "nothing is amplified and nothing is bought: you have both plasmids");
    assert!(out.pieces.iter().all(|p| !p.bought()));
    // The whole reason Gateway could not be a schema: the junction is a CONSTANT, and no field
    // anywhere could hold bases.
    assert!(on_circle(&product, ATTB1), "the product carries attB1, which is in neither parent");
    assert!(!on_circle(&parent.sequence, ATTB1), "and the parent did not");
    assert!(!on_circle(&ins.bases, ATTB1), "nor did the insert");
    assert!(on_circle(&product, &ins.bases));
}

#[test]
fn lcr_orders_a_bridge_that_is_not_in_the_product() {
    let parent = clean_parent();
    let ins = insert("gene", 400, 29);
    let out = run(&method("lcr.rn", LCR), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "lcr");

    // THE SHAPE NOTHING ELSE HAS: a molecule you buy that is absent from what you make.
    let bridges: Vec<_> = out.oligos.iter().filter(|o| o.what.contains("bridging")).collect();
    assert_eq!(bridges.len(), 2, "one bridge per junction");
    for bridge in &bridges {
        assert_eq!(bridge.primer.sequence.len(), 44, "22 bases either side of the nick");
        assert!(!on_circle(&product, &bridge.primer.sequence), "a bridge is a scaffold: it falls away");
    }
    // The junction reads nothing at all — the two blunt ends are simply abutted.
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len(), "no scar, nothing shared");
    assert!(on_circle(&product, &ins.bases));
}

// ── AND THE CLAIM ITSELF ─────────────────────────────────────────────────────────────────────

#[test]
fn every_shipped_method_compiles_and_says_what_it_is() {
    let all = [
        ("gibson.rn", GIBSON),
        ("q5.rn", Q5),
        ("golden-gate.rn", GOLDEN_GATE),
        ("restriction.rn", RESTRICTION),
        ("user.rn", USER),
        ("gateway.rn", GATEWAY),
        ("lcr.rn", LCR),
    ];
    assert_eq!(all.len(), 7);
    for (file, source) in all {
        let m = method(file, source);
        assert!(!m.source.is_empty(), "{file}");
    }
}

/// The claim, in one test: a chemistry nobody anticipated, written here, planning and rebuilding
/// with no change to Bios at all.
#[test]
fn a_method_nobody_anticipated_costs_a_file_and_nothing_else() {
    // Made up on the spot: a 15-base overhang that must be GC-rich, and a scar of "TTT" welded in
    // at one junction. No shipped method does any of this and no schema of ours had a shape for it.
    const INVENTED: &str = r#"
const OVH = 15;
pub fn about() { #{ name: "invented", title: "A chemistry that does not exist" } }
pub fn plan(job) {
    let parent = job.parent();
    let at = job.at();
    let inserts = job.inserts();
    if at.kind != "point" { return #{ refused: "only a point" }; }
    let arc = bios::arc(parent.bases, at.after % parent.length, at.after - 1);
    let ovh = arc[(arc.len() - OVH)..arc.len()];
    if bios::gc(ovh) < 20.0 {
        return #{ refused: `the overhang ${ovh} is only ${bios::gc(ovh)}% GC and this method wants 20%` };
    }
    #{
        pieces: [
            #{ name: parent.name, source: "have", template: parent.name, middle: arc,
               left: #{ carry: "native", bases: "" }, right: #{ carry: "native", bases: "" } },
            #{ name: inserts[0].name, source: "order", what: "oddity", middle: inserts[0].bases,
               left: #{ carry: "neighbour", bases: ovh }, right: #{ carry: "seam", bases: "TTT" } },
        ],
        oligos: [],
    }
}
"#;
    let parent = clean_parent();
    let ins = insert("thing", 200, 41);
    let out = run(&method("invented.rn", INVENTED), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let product = rebuilds(&out, "invented");

    let bought = out.pieces.iter().find(|p| p.bought()).expect("bought");
    assert_eq!(bought.left.carry_bases.len(), 15, "its own overhang, a length no shipped method uses");
    // Its 15-base overhang is shared with the parent, so read once; its "TTT" is new, so welded in.
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len() + 3, "parent + insert + its own scar");
    assert!(on_circle(&product, &format!("{}TTT", ins.bases)), "the scar is where the method put it");
}

#[test]
fn a_method_that_lies_about_its_chemistry_fails_the_rebuild() {
    // Claims a 30-base arm copied from its neighbour, and supplies bases that are copied from
    // nothing. Nothing in the method says so, and nothing in the method can hide it.
    const LIAR: &str = r#"
pub fn about() { #{ name: "liar" } }
pub fn plan(job) {
    let parent = job.parent();
    let inserts = job.inserts();
    let arc = bios::arc(parent.bases, 1200, 1199);
    #{
        pieces: [
            #{ name: parent.name, source: "have", template: parent.name, middle: arc,
               left: #{ carry: "native", bases: "" }, right: #{ carry: "native", bases: "" } },
            #{ name: inserts[0].name, source: "order", what: "fragment", middle: inserts[0].bases,
               left: #{ carry: "neighbour", bases: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA" },
               right: #{ carry: "native", bases: "" } },
        ],
        oligos: [],
    }
}
"#;
    let parent = clean_parent();
    let ins = insert("thing", 200, 43);
    let out = run(&method("liar.rn", LIAR), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("it plans");
    let product = assemble(&out.pieces).expect("and it assembles into something").sequence;

    // The arm it claimed is homology is not a copy of anything, so the product carries 30 bases
    // of A that belong to no parent, and is 30 bp longer than the plasmid it claims to make.
    assert_eq!(product.len(), parent.sequence.len() + ins.bases.len() + 30);
    assert!(!on_circle(&parent.sequence, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"), "copied from nothing");
    assert_ne!(product.len(), parent.sequence.len() + ins.bases.len(), "and THAT is the discrepancy a method cannot talk its way out of");
}

#[test]
fn the_pieces_are_what_a_supplier_is_sent() {
    // `strand()` is the ordered string, tails and all; the product is what survives the tube. For
    // Golden Gate those two differ by 14 bases a junction, and both have to be right.
    let parent = clean_parent();
    let ins = insert("part", 300, 13);
    let out = run(&method("golden-gate.rn", GOLDEN_GATE), &parent, &Where::After(1200), std::slice::from_ref(&ins)).expect("plans");
    let part = out.pieces.iter().find(|p| p.bought()).expect("bought");
    assert_eq!(Piece::strand(part).len(), 11 + ins.bases.len() + 11, "what is ordered");
    assert!(Piece::strand(part).starts_with("GGTCTCA"), "with the site on it, which the enzyme will remove");
}
