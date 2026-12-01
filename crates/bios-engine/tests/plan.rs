//! Planning a cloning job as an agent does it: through the command registry.
//!
//! A method is code, so these tests go the way an agent would: ask what methods there are, read
//! one back as source, plan with it, and write one of your own and have Bios check it.

use std::path::Path;

use bios_engine::Session;
use bios_project::{Actor, Project, Who};
use serde_json::{Value, json};

fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../bios-core/tests/fixtures").join(name).display().to_string()
}

fn session() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Lab"), "Lab").unwrap();
    let session = Session::new(project, Who { actor: Actor::Agent, source: "test".into(), session: None });
    session.execute("import_plasmid", &json!({ "file": fixture("pUC19.gb") })).unwrap();
    (dir, session)
}

fn plan(s: &Session, params: Value) -> Value {
    s.execute("plan_cloning", &params).unwrap()
}

#[test]
fn every_shipped_method_is_listed_and_can_be_read_back_as_code() {
    let (_dir, s) = session();
    let out = s.execute("list_methods", &json!({})).unwrap();
    let names: Vec<&str> = out["methods"].as_array().unwrap().iter().filter_map(|m| m["method"].as_str()).collect();
    assert_eq!(names, vec!["gibson", "q5", "golden-gate", "restriction", "user", "gateway", "lcr"]);

    // The CODE itself comes back, which is how an agent learns to write one: there is no format to
    // learn, only a function to write.
    let one = s.execute("list_methods", &json!({ "method": "q5" })).unwrap();
    let code = one["code"].as_str().expect("the method's own source");
    assert!(code.contains("pub fn plan(job)"), "a method is a function");
    assert!(code.contains("TAIL_CAP"), "and its numbers are its own");
    assert!(one["reads_as"]["lines_of_code"].as_u64().unwrap_or(0) > 20);
}

#[test]
fn a_whole_plasmid_change_is_two_oligos_and_nothing_to_synthesise() {
    let (_dir, s) = session();
    let out = plan(
        &s,
        json!({
            "plasmid": "pUC19", "method": "q5", "insert_after": 1200,
            "inserts": [{ "name": "E328Q", "sequence": "GAGCTGTAC" }],
        }),
    );
    assert_eq!(out["planned"], true, "{out:#}");
    let order = out["to_order"].as_array().unwrap();
    assert_eq!(order.len(), 2, "two primers and nothing else: {out:#}");
    assert!(order.iter().all(|o| o["kind"] == "primer"));
    // A ring of one: the piece is amplified, so there is nothing in `to_order` to synthesise.
    assert_eq!(out["to_make"].as_array().unwrap().len(), 1);
    assert_eq!(out["checked"]["every_piece_is_in_the_product"], true);
}

#[test]
fn opening_by_pcr_puts_the_two_backbone_primers_on_the_order() {
    let (_dir, s) = session();
    let out = plan(
        &s,
        json!({
            "plasmid": "pUC19", "method": "gibson", "insert_after": 1200,
            "inserts": [{ "name": "cassette", "sequence": "ACGT".repeat(60) }],
        }),
    );
    assert_eq!(out["planned"], true, "{out:#}");
    let order = out["to_order"].as_array().unwrap();
    assert_eq!(order.len(), 3, "two primers and one fragment: {out:#}");
    let primers: Vec<&Value> = order.iter().filter(|o| o["kind"] == "primer").collect();
    assert_eq!(primers.len(), 2, "THE opening the old Build place could not express");
    let fragment = order.iter().find(|o| o["kind"] == "fragment").expect("one fragment");
    assert!(fragment["left_arm"].as_u64().unwrap_or(0) >= 18, "it carries real homology: {fragment:#}");
    assert_eq!(out["checked"]["rebuilds_into_the_plasmid_it_claims"], true);
}

#[test]
fn opening_with_two_enzymes_costs_no_oligo_at_all() {
    let (_dir, s) = session();
    let out = plan(
        &s,
        json!({
            "plasmid": "pUC19", "method": "gibson", "enzymes": ["EcoRI", "HindIII"],
            "inserts": [{ "name": "cassette", "sequence": "ACGT".repeat(60) }],
        }),
    );
    assert_eq!(out["planned"], true, "{out:#}");
    let order = out["to_order"].as_array().unwrap();
    assert!(order.iter().all(|o| o["kind"] != "primer"), "a cut parent needs no primer: {out:#}");
    assert_eq!(out["checked"]["rebuilds_into_the_plasmid_it_claims"], true);
}

#[test]
fn a_method_that_cannot_do_it_refuses_in_its_own_words_and_names_one_that_can() {
    let (_dir, s) = session();
    let out = plan(
        &s,
        json!({
            "plasmid": "pUC19", "method": "q5", "insert_after": 1200,
            "inserts": [{ "name": "too big for a tail", "sequence": "ACGT".repeat(60) }],
        }),
    );
    assert_eq!(out["planned"], false);
    let says = out["refused"][0]["says"].as_str().unwrap();
    assert!(says.contains("240 bp"), "it measures what was asked: {says}");
    assert!(says.contains("gibson"), "and names the way round it: {says}");
}

#[test]
fn a_method_nobody_has_seen_before_plans_and_says_so() {
    let (_dir, s) = session();
    // Written here, never shipped, and Bios is not changed to allow it.
    const MINE: &str = r#"
const ARM = 40;
pub fn about() { #{ name: "mine", title: "Flat forties" } }
pub fn plan(job) {
    let parent = job.parent();
    let at = job.at();
    let inserts = job.inserts();
    if at.kind != "point" { return #{ refused: "only a point" }; }
    let arc = bios::arc(parent.bases, at.after % parent.length, at.after - 1);
    #{
        pieces: [
            #{ name: parent.name, source: "amplify", template: parent.name, forward: 0, reverse: 1,
               middle: arc, left: #{ carry: "native", bases: "" }, right: #{ carry: "native", bases: "" } },
            #{ name: inserts[0].name, source: "order", what: "fragment", middle: inserts[0].bases,
               left: #{ carry: "neighbour", bases: arc[(arc.len() - ARM)..arc.len()] },
               right: #{ carry: "neighbour", bases: arc[0..ARM] } },
        ],
        oligos: [
            #{ name: "F", sequence: arc[0..22], forward: true, anneal_from: at.after % parent.length, anneal_to: (at.after % parent.length) + 21 },
            #{ name: "R", sequence: bios::revcomp(arc[(arc.len() - 22)..arc.len()]), forward: false, anneal_from: at.after - 22, anneal_to: at.after - 1 },
        ],
    }
}
"#;
    let out = s.execute("check_method", &json!({ "method_text": MINE })).unwrap();
    assert_eq!(out["compiles"], true, "{out:#}");
    assert_eq!(out["works"], true, "{out:#}");
    assert_eq!(out["reads_as"]["title"], "Flat forties");

    // And it plans a real job through the ordinary command, with 40 bp arms nothing in Bios chose.
    let planned = plan(
        &s,
        json!({
            "plasmid": "pUC19", "method_text": MINE, "insert_after": 1200,
            "inserts": [{ "name": "cassette", "sequence": "ACGT".repeat(60) }],
        }),
    );
    assert_eq!(planned["planned"], true, "{planned:#}");
    let fragment = planned["to_order"].as_array().unwrap().iter().find(|o| o["kind"] == "fragment").expect("a fragment");
    assert_eq!(fragment["left_arm"], 40, "its own number, not ours");
    assert_eq!(fragment["right_arm"], 40);
    assert_eq!(planned["checked"]["rebuilds_into_the_plasmid_it_claims"], true, "and it has to be TRUE: {planned:#}");
}

#[test]
fn a_method_that_will_not_compile_says_which_line() {
    let (_dir, s) = session();
    let out = s.execute("check_method", &json!({ "method_text": "pub fn plan(job) {\n    let x = ;\n}\n" })).unwrap();
    assert_eq!(out["compiles"], false);
    let problem = out["problem"].as_str().unwrap();
    assert!(problem.contains("error"), "the compiler's own words: {problem}");
    assert!(problem.contains("method.rn:2"), "pointing at the line: {problem}");
}

#[test]
fn a_method_that_runs_away_is_stopped_rather_than_hanging_bios() {
    let (_dir, s) = session();
    let out =
        s.execute("check_method", &json!({ "method_text": "pub fn plan(job) {\n    let i = 0;\n    while true { i += 1; }\n    #{}\n}" })).unwrap();
    assert_eq!(out["compiles"], true);
    assert_eq!(out["works"], false);
    let refused = out["attempts"][0]["refused"][0].as_str().unwrap_or_default();
    assert!(refused.contains("did not finish"), "{refused}");
}
