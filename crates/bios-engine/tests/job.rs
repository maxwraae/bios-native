//! A job folder: inputs on disk, children worked out when asked.

use bios_engine::Session;
use bios_project::{Actor, Project, Who};
use serde_json::{Value, json};

fn dna(n: usize, seed: u64) -> String {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let mut out = String::with_capacity(n);
    for _ in 0..n {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        out.push(['A', 'C', 'G', 'T'][((state >> 33) % 4) as usize]);
    }
    out
}

/// A backbone with exactly one EcoRI and one HindIII site, so a restriction opening has somewhere
/// to cut. Random DNA carries a six-base site about once in four thousand, so any it came with are
/// broken before the two are put in at known places.
fn cuttable(bp: usize, seed: u64) -> String {
    let mut out = dna(bp, seed);
    for (site, instead) in [("GAATTC", "T"), ("AAGCTT", "G")] {
        while let Some(at) = out.find(site) {
            out.replace_range(at..at + 1, instead);
        }
    }
    out.replace_range(700..706, "GAATTC");
    out.replace_range(1500..1506, "AAGCTT");
    out
}

fn session() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Lab"), "Lab").unwrap();
    let s = Session::new(project, Who { actor: Actor::Agent, source: "test".into(), session: None });
    s.execute("create_plasmid", &json!({ "name": "backbone", "sequence": dna(5712, 1), "circular": true, "folder": "parents" })).unwrap();
    for (name, bp, seed) in [("short", 48u64, 2u64), ("middling", 96, 3), ("long", 228, 4)] {
        s.execute("create_plasmid", &json!({ "name": name, "sequence": dna(bp as usize, seed), "folder": "inserts" })).unwrap();
    }
    (dir, s)
}

fn write_table(s: &Session, text: &str) {
    s.project().write_input_file("", "combinations.csv", text).unwrap();
}

/// A job folder may carry its own method, and that method is code.
fn write_method(s: &Session, name: &str) {
    let code = bios_core::plan::builtin_method(name).expect("a shipped method");
    s.project().write_input_file("", "method.rn", code).unwrap();
}

fn plan_job(s: &Session) -> Value {
    s.execute("plan_job", &json!({ "job": "." })).unwrap()
}

/// A BUILD CAN BE STARTED WITHOUT A TEXT EDITOR. Until these commands there was no way to make a
/// job, put a plasmid in one or add a line to it: every job in this repository was written by
/// hand, so neither the window nor an agent could begin a build - only read, run and finish one.
#[test]
fn a_build_is_started_and_filled_in_through_commands() {
    let (_dir, s) = session();

    let made = s.execute("create_build", &json!({ "folder": "backbone builds", "method": "gibson" })).unwrap();
    assert_eq!(made["lines"], 0);
    // AND IT OPENS WITH NO LINES IN IT. A method is a column of the table, so an empty table
    // names none; what it was started with is kept with the folder so the page still reads.
    let empty = s.execute("read_job", &json!({ "job": "backbone builds" })).unwrap();
    assert_eq!(empty["method"], "gibson");
    assert_eq!(empty["lines"], 0);

    let added = s
        .execute(
            "add_build_line",
            &json!({ "job": "backbone builds", "parent": "parents/backbone", "where": "1200|1201", "insert": "inserts/short" }),
        )
        .unwrap();
    assert_eq!(added["name"], "short-into-backbone", "a child is named after what goes into what");
    assert_eq!(added["makes"], 1);

    // A second thing into the same parent joins the same build: that table IS the panel.
    s.execute("add_build_line", &json!({ "job": "backbone builds", "parent": "parents/backbone", "where": "1200|1201", "insert": "inserts/long" }))
        .unwrap();

    let out = s.execute("plan_job", &json!({ "job": "backbone builds" })).unwrap();
    let children = out["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|c| c["checked"] == json!(true)), "{children:#?}");
    // Two children off one backbone buy its two primers once between them.
    assert_eq!(out["to_order"].as_array().unwrap().len(), 4);

    // NOTHING WAS COPIED. The table names the plasmids where they live, so the project still
    // holds one of each.
    let listed = s.project().list().unwrap();
    assert_eq!(listed.iter().filter(|l| l.name == "short").count(), 1);

    let gone = s.execute("remove_build_line", &json!({ "job": "backbone builds", "name": "short-into-backbone" })).unwrap();
    assert_eq!(gone["lines"], 1);
    let left = s.execute("read_job", &json!({ "job": "backbone builds" })).unwrap();
    assert_eq!(left["makes"].as_array().unwrap().len(), 1);
    assert_eq!(left["makes"][0]["name"], "long-into-backbone");
}

/// A LINE IS WRITTEN ONLY IF IT READS, because a table is what somebody then spends money from.
/// Each of these would have sat in the file and failed later.
#[test]
fn a_line_that_would_not_read_is_refused_before_it_is_written() {
    let (_dir, s) = session();
    s.execute("create_build", &json!({ "folder": "builds" })).unwrap();
    let add = |args: Value| s.execute("add_build_line", &args).map_err(|e| e.to_string());

    let no_parent = add(json!({ "job": "builds", "parent": "nope", "where": "1200|1201", "insert": "inserts/short" })).unwrap_err();
    assert!(no_parent.contains("no parent matches"), "{no_parent}");
    let no_feature =
        add(json!({ "job": "builds", "parent": "parents/backbone", "where": "feature:NOSUCH", "insert": "inserts/short", "name": "a" })).unwrap_err();
    assert!(no_feature.contains("no feature called"), "{no_feature}");
    let nowhere =
        add(json!({ "job": "builds", "parent": "parents/backbone", "where": "banana", "insert": "inserts/short", "name": "b" })).unwrap_err();
    assert!(nowhere.contains("does not say where"), "{nowhere}");

    // None of them left anything behind.
    let page = s.execute("read_job", &json!({ "job": "builds" })).unwrap();
    assert_eq!(page["lines"], 0, "the table is as empty as it was");

    // And one that reads is written, once: the same child cannot be added twice by accident.
    add(json!({ "job": "builds", "parent": "parents/backbone", "where": "1200|1201", "insert": "inserts/short" })).unwrap();
    let twice = add(json!({ "job": "builds", "parent": "parents/backbone", "where": "1200|1201", "insert": "inserts/short" })).unwrap_err();
    assert!(twice.contains("already makes something called"), "{twice}");
    assert_eq!(s.execute("read_job", &json!({ "job": "builds" })).unwrap()["lines"], 1);
}

/// A BUILD IS ONE PARENT OPENED ONE WAY, and the things going into it are a list. Started with
/// both, a build takes lines that say only what goes in - which is how a panel of variants is
/// actually written, and the only way an empty build can say what it is for before it has a line.
#[test]
fn a_build_started_with_its_parent_and_opening_takes_lines_that_only_say_what_goes_in() {
    let (_dir, s) = session();

    let made = s.execute("create_build", &json!({ "folder": "backbone builds", "parent": "parents/backbone", "where": "1200|1201" })).unwrap();
    assert_eq!(made["parent"], "parents/backbone");
    assert_eq!(made["where"], "1200|1201");

    // WITH NO LINES IT STILL SAYS WHAT IT IS FOR. A parent and a place are columns of the table,
    // so an empty table carries neither; what the build was started with is kept on the folder.
    let empty = s.execute("read_job", &json!({ "job": "backbone builds" })).unwrap();
    assert_eq!(empty["lines"], 0);
    assert_eq!(empty["parent"], "parents/backbone");
    assert_eq!(empty["where"], "1200|1201");

    for insert in ["inserts/short", "inserts/long"] {
        s.execute("add_build_line", &json!({ "job": "backbone builds", "insert": insert })).unwrap();
    }
    let page = s.execute("read_job", &json!({ "job": "backbone builds" })).unwrap();
    let makes = page["makes"].as_array().unwrap();
    assert_eq!(makes.len(), 2);
    assert!(makes.iter().all(|m| m["parent"] == "backbone" && m["where"] == "1200|1201"), "{makes:#?}");

    // A LINE THAT SAYS ITS OWN STILL WINS, exactly as it does for the method.
    s.execute("add_build_line", &json!({ "job": "backbone builds", "where": "2400|2401", "insert": "inserts/middling" })).unwrap();
    let page = s.execute("read_job", &json!({ "job": "backbone builds" })).unwrap();
    let elsewhere = page["makes"].as_array().unwrap().iter().find(|m| m["name"] == "middling-into-backbone").unwrap().clone();
    assert_eq!(elsewhere["where"], "2400|2401");

    let out = s.execute("plan_job", &json!({ "job": "backbone builds" })).unwrap();
    let children = out["children"].as_array().unwrap();
    assert_eq!(children.len(), 3);
    assert!(children.iter().all(|c| c["checked"] == json!(true)), "{children:#?}");
}

/// WHAT A BUILD IS STARTED WITH COSTS THE SAME MONEY AS A LINE, so it is read now, in the same
/// words, and a build that would open nowhere is never made at all.
#[test]
fn a_build_is_not_started_opening_a_plasmid_that_is_not_there_or_at_a_place_that_does_not_read() {
    let (_dir, s) = session();
    let start = |args: Value| s.execute("create_build", &args).map_err(|e| e.to_string());

    let no_parent = start(json!({ "folder": "a", "parent": "nope", "where": "1200|1201" })).unwrap_err();
    assert!(no_parent.contains("no parent matches"), "{no_parent}");
    let nowhere = start(json!({ "folder": "b", "parent": "parents/backbone", "where": "banana" })).unwrap_err();
    assert!(nowhere.contains("does not say where"), "{nowhere}");
    let no_feature = start(json!({ "folder": "c", "parent": "parents/backbone", "where": "feature:NOSUCH" })).unwrap_err();
    assert!(no_feature.contains("no feature called"), "{no_feature}");
    let unanchored = start(json!({ "folder": "d", "where": "1200|1201" })).unwrap_err();
    assert!(unanchored.contains("nothing says what to open"), "{unanchored}");

    // None of them left a folder behind for somebody to find later and wonder about.
    for folder in ["a", "b", "c", "d"] {
        assert!(s.execute("read_job", &json!({ "job": folder })).is_err(), "{folder} was made anyway");
    }
}

/// MOVING THE OPENING DOES NOT MOVE WHAT IS ALREADY IN THE TABLE. Every line was written out in
/// full when it was added, so a build whose cut you change keeps on making exactly what it was
/// making - which is the whole reason a line says its own parent and place rather than pointing
/// at the folder's.
#[test]
fn changing_what_a_build_opens_leaves_the_lines_already_in_it_alone() {
    let (_dir, s) = session();
    s.execute("create_build", &json!({ "folder": "builds", "parent": "parents/backbone", "where": "1200|1201" })).unwrap();
    s.execute("add_build_line", &json!({ "job": "builds", "insert": "inserts/short" })).unwrap();

    let moved = s.execute("change_build", &json!({ "job": "builds", "where": "3000|3001" })).unwrap();
    assert_eq!(moved["where"], "3000|3001");
    assert_eq!(moved["parent"], "parents/backbone", "the parent it already had is still the parent");

    s.execute("add_build_line", &json!({ "job": "builds", "insert": "inserts/long" })).unwrap();
    let page = s.execute("read_job", &json!({ "job": "builds" })).unwrap();
    let makes = page["makes"].as_array().unwrap();
    let at = |name: &str| makes.iter().find(|m| m["name"] == name).unwrap()["where"].as_str().unwrap().to_string();
    assert_eq!(at("short-into-backbone"), "1200|1201", "written before the change, and unmoved by it");
    assert_eq!(at("long-into-backbone"), "3000|3001");

    // A place that would not read is refused, and the build is left where it was.
    let bad = s.execute("change_build", &json!({ "job": "builds", "where": "feature:NOSUCH" })).unwrap_err().to_string();
    assert!(bad.contains("no feature called"), "{bad}");
    assert_eq!(s.execute("read_job", &json!({ "job": "builds" })).unwrap()["where"], "3000|3001");

    let nothing = s.execute("change_build", &json!({ "job": "builds" })).unwrap_err().to_string();
    assert!(nothing.contains("say what to change"), "{nothing}");
}

/// A build started with nothing is still a build; it just cannot be filled in one name at a time.
/// Saying so is better than opening the plasmid somewhere nobody chose.
#[test]
fn a_line_with_no_parent_and_no_build_to_borrow_one_from_is_refused() {
    let (_dir, s) = session();
    s.execute("create_build", &json!({ "folder": "builds" })).unwrap();

    let bare = s.execute("add_build_line", &json!({ "job": "builds", "insert": "inserts/short" })).unwrap_err().to_string();
    assert!(bare.contains("say which plasmid this opens"), "{bare}");
    let placeless =
        s.execute("add_build_line", &json!({ "job": "builds", "parent": "parents/backbone", "insert": "inserts/short" })).unwrap_err().to_string();
    assert!(placeless.contains("say where"), "{placeless}");
    assert_eq!(s.execute("read_job", &json!({ "job": "builds" })).unwrap()["lines"], 0);
}

/// A table somebody wrote by hand comes back as they left it: their columns, their rows, their
/// comments, with one line added at the end.
#[test]
fn a_line_added_to_a_table_somebody_wrote_keeps_that_table_as_it_was() {
    let (_dir, s) = session();
    write_table(
        &s,
        "# my panel\n\
         name,parent,where,insert,method,why\n\
         V2,parents/backbone,1200|1201,inserts/short,gibson,the first one\n",
    );
    s.execute("add_build_line", &json!({ "job": ".", "parent": "parents/backbone", "where": "1200|1201", "insert": "inserts/long", "name": "V3" }))
        .unwrap();

    let text = s.project().input_file("", "combinations.csv").unwrap().unwrap();
    assert!(text.starts_with("# my panel\n"), "the comment is still the first line: {text}");
    assert!(text.contains("V2,parents/backbone,1200|1201,inserts/short,gibson,the first one"), "{text}");
    // The new line has the table's own columns, and the one Bios knows nothing about is left
    // empty rather than filled with a guess.
    assert!(text.trim_end().ends_with("V3,parents/backbone,1200|1201,inserts/long,gibson,"), "{text}");
    let page = s.execute("read_job", &json!({ "job": "." })).unwrap();
    assert_eq!(page["lines"], 2);
    assert_eq!(page["skipped"].as_array().unwrap().len(), 0);
}

#[test]
fn one_opening_three_variants_and_the_oligos_are_bought_once() {
    let (_dir, s) = session();
    write_table(
        &s,
        "# three tails into one backbone\n\
         name,parent,where,insert,method\n\
         V2,parents/backbone,1200|1201,inserts/short,gibson\n\
         V3,parents/backbone,1200|1201,inserts/middling,gibson\n\
         V4,parents/backbone,1200|1201,inserts/long,gibson\n",
    );

    let found = s.execute("list_jobs", &json!({})).unwrap();
    assert_eq!(found["jobs"][0]["job"], ".");
    assert_eq!(found["jobs"][0]["lines"], 3);

    let out = plan_job(&s);
    let children = out["children"].as_array().unwrap();
    assert_eq!(children.len(), 3);
    for child in children {
        assert_eq!(child["planned"], true, "{child:#}");
        assert_eq!(child["checked"], true, "every child rebuilds into the plasmid it claims");
        assert_eq!(child["oligo_count"], 2);
        // And each one says where it sits on what it primes, which is what lets a drawing put
        // the primers on the parent rather than go looking for them in the bases.
        let oligos = child["oligos"].as_array().expect("the oligos themselves");
        assert_eq!(oligos.len(), 2, "{child:#}");
        assert!(oligos.iter().all(|o| o["from"].as_i64().is_some_and(|f| f >= 1)), "1-based, as every position Bios reports is: {child:#}");
        assert!(oligos.iter().any(|o| o["forward"] == true) && oligos.iter().any(|o| o["forward"] == false), "one each way: {child:#}");
        assert_eq!(child["pieces"], 1);
    }

    // THE COLLAPSE IS THE POINT. Three children, two oligos between them, three fragments: five
    // things to buy rather than nine, and the oligos are bought once.
    let order = out["to_order"].as_array().unwrap();
    assert_eq!(order.len(), 5, "{order:#?}");
    for recipe in out["recipes"].as_array().unwrap() {
        let pieces = recipe["pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), 3, "backbone forward, backbone reverse, and this child's own piece");
        assert_eq!(pieces[0], 1, "and the shared pieces keep their numbers across every child");
        assert_eq!(pieces[1], 2);
    }
}

#[test]
fn a_coordinate_against_many_parents_is_refused_with_its_reason() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "second", "sequence": dna(4000, 9), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         everything,parents/*,1200|1201,inserts/middling,gibson\n",
    );

    let out = s.execute("read_job", &json!({ "job": "." })).unwrap();
    assert!(out["makes"].as_array().unwrap().is_empty());
    let why = out["skipped"][0]["why"].as_str().unwrap();
    // Base 1200 is a different place in every plasmid, and saying so is better than planning two
    // different edits and calling them the same line.
    assert!(why.contains("2 parents"), "{why}");
    assert!(why.contains("somewhere different in each"), "{why}");
}

#[test]
fn one_insert_into_many_parents_travels_by_the_feature_it_names() {
    let (_dir, s) = session();
    // Two parents carry the landing site; a third does not, and a fourth has it twice.
    for (name, seed) in [("has one", 21u64), ("has one too", 22)] {
        s.execute("create_plasmid", &json!({ "name": name, "sequence": dna(4000, seed), "circular": true, "folder": "parents" })).unwrap();
        let plasmid = format!("parents/{name}");
        let read = s.execute("read_plasmid", &json!({ "plasmid": plasmid, "genbank": false })).unwrap();
        let version = read["version"].as_str().unwrap().to_string();
        s.execute("add_feature", &json!({ "plasmid": plasmid, "version": version, "name": "MCS", "start": 1000, "end": 1060 })).unwrap();
    }
    s.execute("create_plasmid", &json!({ "name": "has none", "sequence": dna(4000, 23), "circular": true, "folder": "parents" })).unwrap();

    write_table(
        &s,
        "name,parent,where,insert,method\n\
         *,parents/*,feature:MCS,inserts/long,gibson\n",
    );
    let out = s.execute("read_job", &json!({ "job": "." })).unwrap();

    let made: Vec<&str> = out["makes"].as_array().unwrap().iter().filter_map(|m| m["parent"].as_str()).collect();
    assert_eq!(made.len(), 2, "the two that carry the site: {made:?}");

    // The ones that do not are a reported column, not an error and not a silence.
    let skipped = out["skipped"].as_array().unwrap();
    assert!(skipped.len() >= 2, "{skipped:#?}");
    assert!(skipped.iter().any(|s| s["why"].as_str().unwrap_or("").contains("no feature called")), "{skipped:#?}");
}

#[test]
fn bases_written_into_the_table_need_no_file_of_their_own() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         E328Q,parents/backbone,1200|1201,GAGCTGTAC,q5\n",
    );
    let out = plan_job(&s);
    assert_eq!(out["children"][0]["planned"], true, "{out:#}");
    assert_eq!(out["children"][0]["oligo_count"], 2);
    assert_eq!(out["children"][0]["oligos"].as_array().map(Vec::len), Some(2), "{out:#}");
    assert_eq!(out["children"][0]["pieces"], 0, "a change this small is bought as two oligos and nothing else");
    assert_eq!(out["to_order"].as_array().unwrap().len(), 2);
}

#[test]
fn a_frozen_order_leaves_a_sheet_to_fill_in_and_reads_it_back() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         one,parents/backbone,1200|1201,inserts/middling,gibson\n",
    );
    let frozen = s.execute("freeze_job", &json!({ "job": ".", "label": "bench" })).unwrap();
    let order = frozen["order"].as_str().unwrap().to_string();

    // The sheet is written WITH the order, so the numbering is the order's own and the number on
    // it is the number on the tube. Its first column is `number`, not `#`, which the table reader
    // takes for a comment.
    let sheet = s.project().input_file(&order, "arrived.csv").unwrap().expect("a sheet to fill in");
    assert!(sheet.starts_with("piece,name,length,what,ng_per_ul"), "{sheet}");

    // Before anything is filled in it says so, and says what a piece must weigh all the same.
    let before = s.execute("read_order", &json!({ "job": ".", "order": order })).unwrap();
    assert!(before["says"].as_str().unwrap().contains("no concentration yet"), "{}", before["says"]);
    assert!(before["reactions"][0]["add"][0]["ng"].as_f64().unwrap() > 0.0);
    assert!(before["reactions"][0]["add"][0]["ul"].is_null());

    // Filled in the way somebody at the bench would, in a spreadsheet or any editor.
    let filled: String =
        sheet.lines().enumerate().map(|(i, line)| if i == 0 { line.to_string() } else { format!("{line}100") }).collect::<Vec<_>>().join("\n");
    s.project().write_input_file(&order, "arrived.csv", &filled).unwrap();

    let after = s.execute("read_order", &json!({ "job": ".", "order": order })).unwrap();
    assert_eq!(after["pieces_not_measured"], 0, "{}", after["says"]);
    let add = &after["reactions"][0]["add"][0];
    // 0.05 pmol of this piece, at 100 ng/ul.
    let (ng, ul) = (add["ng"].as_f64().unwrap(), add["ul"].as_f64().unwrap());
    assert!((ul - ng / 100.0).abs() < 0.002, "{ng} ng at 100 ng/ul is {ul} ul");
}

#[test]
fn a_child_says_what_it_keeps_of_its_parent() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         cut,parents/cuttable,EcoRI..HindIII,inserts/middling,restriction\n\
         pcr,parents/cuttable,1200|1201,inserts/middling,gibson\n",
    );
    let out = plan_job(&s);

    // A piece cut out of the parent knows the stretch it keeps, and saying so is what lets a
    // reader see the cut drawn on the parent rather than take the plan's word for it.
    let kept = &out["children"][0]["keeps"][0];
    let (from, to) = (kept["from"].as_i64().expect("a cut piece says where it came from"), kept["to"].as_i64().unwrap());
    assert_eq!(kept["of"], "cuttable");
    assert!(from >= 1 && to >= 1, "1-based, as every position Bios reports is: {kept}");
    // The opening runs through the two sites, so what is kept runs the other way, through the
    // origin: from is past to.
    assert!(from > to, "the kept stretch wraps: {kept}");

    // Nothing is cut when the backbone is amplified outward from a point, so nothing is kept
    // by cutting — and the parent's map has nothing to wash.
    assert_eq!(out["children"][1]["keeps"].as_array().unwrap().len(), 0, "{:#}", out["children"][1]);
}

/// WHERE THE PARENT'S OWN PIECE SITS ON THE PARENT, which is a different question from what the
/// child cuts out of it — and the one that lets the insert be drawn standing over the opening it
/// goes into. A backbone amplified outward from a point cuts nothing and must wash nothing, but
/// it still has a place, and its primers know it.
#[test]
fn a_child_says_where_its_parents_piece_sat_on_the_parent() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    // One method for the whole job, and Gibson can open a vector either way: by cutting it, or by
    // amplifying it outward from a point.
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         point,parents/cuttable,1200|1201,inserts/long,gibson\n\
         cut,parents/cuttable,EcoRI..HindIII,inserts/long,gibson\n",
    );
    let out = plan_job(&s);

    let amplified = &out["children"][0];
    assert_eq!(amplified["planned"], json!(true), "{amplified:#}");
    assert_eq!(amplified["keeps"].as_array().unwrap().len(), 0, "nothing is cut, so nothing is washed");
    let whole = &amplified["from_parent"];
    assert_eq!(whole["of"], "cuttable", "{whole}");
    let (from, to) = (whole["from"].as_i64().expect("an amplified piece says where it sat"), whole["to"].as_i64().unwrap());
    assert_eq!((from, to), (1201, 1200), "amplified outward from 1200|1201: the whole plasmid, wrapping");

    // For a piece cut out, where it sat and what it keeps are one fact, and must not disagree.
    let cut = &out["children"][1];
    assert_eq!(cut["from_parent"]["from"], cut["keeps"][0]["from"], "{cut:#}");
    assert_eq!(cut["from_parent"]["to"], cut["keeps"][0]["to"], "{cut:#}");
}

/// WHAT THE OPENING TAKES OUT, WHICHEVER WAY THE METHOD OPENS IT.
///
/// `keeps` answers only for a piece that was CUT, so a parent opened at a stretch and amplified
/// said nothing about its own opening — and a window asking what to wash was told nothing and
/// drew nothing. The opening is worked out from the pieces the method actually made, so it is
/// true of a cut, of an amplification, and of a method nobody has written yet.
#[test]
fn a_child_says_what_its_opening_takes_out_however_it_opens() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         span,parents/cuttable,1201..1509,inserts/long,gibson\n\
         point,parents/cuttable,1200|1201,inserts/long,gibson\n\
         cut,parents/cuttable,EcoRI..HindIII,inserts/middling,restriction\n",
    );
    let out = plan_job(&s);

    // A STRETCH THAT LEAVES, on a backbone nobody cut. This is the case that reported nothing.
    let span = &out["children"][0]["opening"];
    assert_eq!(span["said"], "1201..1509", "the cell as the person wrote it: {span:#}");
    assert_eq!(span["kind"], "span");
    assert_eq!(span["on"], "cuttable");
    assert_eq!(span["parent_length"], json!(5712));
    assert_eq!(span["removes"], json!([{ "from": 1201, "to": 1509, "bp": 309 }]), "{span:#}");
    assert_eq!(span["keeps"], json!([{ "from": 1510, "to": 1200, "bp": 5403 }]), "{span:#}");

    // A POINT TAKES NOTHING OUT, and that is an answer, not a gap: a backbone amplified outward
    // from a point loses nothing, so a map that washed anything for it would be lying.
    let point = &out["children"][1]["opening"];
    assert_eq!(point["kind"], "point");
    assert_eq!(point["removes"], json!([]), "a point removes nothing: {point:#}");
    assert_eq!(point["keeps"].as_array().unwrap().len(), 1, "{point:#}");

    // TWO ENZYMES, where the arc that leaves is the method's own decision — it picks by the order
    // of the recognition sites and insets both ends to keep them. So the opening is read from the
    // pieces, never from the cell, and it agrees with what the cut piece says it keeps.
    let cut = &out["children"][2];
    assert_eq!(cut["opening"]["said"], "EcoRI..HindIII");
    assert_eq!(cut["opening"]["kind"], "enzymes");
    assert_eq!(cut["opening"]["enzymes"], json!(["EcoRI", "HindIII"]), "{:#}", cut["opening"]);
    assert_eq!(cut["opening"]["keeps"][0]["from"], cut["keeps"][0]["from"], "{cut:#}");
    assert_eq!(cut["opening"]["keeps"][0]["to"], cut["keeps"][0]["to"], "{cut:#}");
    let gone = &cut["opening"]["removes"][0];
    assert_eq!(gone["from"].as_i64().unwrap(), cut["keeps"][0]["to"].as_i64().unwrap() + 1, "it starts where the kept stretch ends: {cut:#}");
    assert!(gone["bp"].as_i64().unwrap() > 0, "an enzyme opening takes something out: {cut:#}");
}

/// STATION 6, the believe line (Max, 2026-11-28): "they need to click and see the assembly to
/// believe the view". A list of melting temperatures is not a picture of an assembly, and nobody
/// trusts a button that computes something they cannot see.
///
/// What makes the drawing trustworthy is that it is checkable against itself: where two pieces
/// overlap IS the junction between them, and the junction says what it reads. If those two agree,
/// the picture is the plan; if they did not, the picture would be decoration.
#[test]
fn an_assembly_says_what_it_is_made_of_and_the_overlaps_are_the_junctions() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         gib,parents/backbone,1200|1201,inserts/middling,gibson\n",
    );
    let out = plan_job(&s);
    let child = &out["children"][0];
    let ring = child["assembly"].as_array().expect("a child says what it is made of");
    let seams = child["seams"].as_array().unwrap();
    let len = child["length"].as_i64().unwrap();
    assert_eq!(ring.len(), 2, "a backbone and the insert going into it: {child:#}");
    assert_eq!(seams.len(), ring.len(), "a ring of n pieces has n junctions");

    // EVERY BASE OF THE CHILD belongs to a piece somebody can obtain. A drawing with a gap in it
    // is a drawing of a plasmid that will not close.
    let span = |p: &Value| {
        let (from, to) = (p["from"].as_i64().unwrap(), p["to"].as_i64().unwrap());
        (from..from + if from <= to { to - from + 1 } else { len - from + to + 1 }).map(move |n| (n - 1).rem_euclid(len)).collect::<Vec<_>>()
    };
    let mut covered = vec![false; len as usize];
    for piece in ring {
        assert_eq!(span(piece).len() as i64, piece["lands"].as_i64().unwrap(), "a piece lands where it says it lands: {piece}");
        for base in span(piece) {
            covered[base as usize] = true;
        }
    }
    assert!(covered.iter().all(|c| *c), "{} bases of the child belong to no piece", covered.iter().filter(|c| !**c).count());

    // WHERE TWO PIECES OVERLAP IS THE JUNCTION BETWEEN THEM, to the base. This is the whole reason
    // the picture is worth looking at: the overlap is not decoration, it is what makes them join.
    let shared: Vec<i64> = span(&ring[0]).into_iter().filter(|b| span(&ring[1]).contains(b)).collect();
    let junctions: i64 = seams.iter().map(|s| s["bp"].as_i64().unwrap()).sum();
    assert_eq!(shared.len() as i64, junctions, "the pieces overlap by exactly their junctions: {child:#}");
    for seam in seams {
        let (from, to) = (seam["from"].as_i64().unwrap(), seam["to"].as_i64().unwrap());
        assert!(from >= 1 && to >= 1, "1-based, as every position Bios reports is: {seam}");
        assert!(shared.contains(&(from - 1)) && shared.contains(&(to - 1)), "a junction lies where the pieces overlap: {seam}");
    }

    // AND THE PIECES ARE NAMED AS THE ORDER FORM NAMES THEM. The number on the drawing is the
    // number on the tube is the number in the recipe; a piece nobody buys is tagged, not numbered.
    let bought: Vec<&Value> = ring.iter().filter(|p| p["bought"] == json!(true)).collect();
    assert_eq!(bought.len(), 1, "the insert is bought and the backbone is not: {ring:#?}");
    let n = out["to_order"].as_array().unwrap().iter().find(|p| p["length"] == bought[0]["length"]).expect("it is on the order form");
    assert_eq!(bought[0]["piece"], n["n"].to_string(), "named by its order number");
    let made: Vec<&Value> = ring.iter().filter(|p| p["bought"] == json!(false)).collect();
    assert_eq!(made[0]["piece"], "m1", "a piece nobody buys is tagged: {:#?}", made[0]);
    assert!(made[0]["what"].as_str().unwrap().contains("backbone"), "and says how it is got: {:#?}", made[0]);
}

#[test]
fn where_reads_back_as_it_was_written() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         cut,parents/backbone,EcoRI..HindIII,inserts/middling,restriction\n\
         point,parents/backbone,1200|1201,inserts/middling,gibson\n",
    );
    let out = s.execute("read_job", &json!({ "job": "." })).unwrap();
    let said: Vec<&str> = out["makes"].as_array().unwrap().iter().filter_map(|m| m["where"].as_str()).collect();
    // The cell, not the resolved place: an enzyme has a spelling and `Where` does not, so a
    // reader was being shown `enzymes("ecori", "hindiii")` for something they wrote correctly.
    assert_eq!(said, ["EcoRI..HindIII", "1200|1201"], "{out:#}");
}

#[test]
fn a_line_that_will_not_read_names_itself_rather_than_disappearing() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         good,parents/backbone,1200|1201,inserts/middling,gibson\n\
         bad,parents/backbone,somewhere,inserts/middling,gibson\n\
         missing,parents/nothing,1200|1201,inserts/middling,gibson\n",
    );
    let out = s.execute("read_job", &json!({ "job": "." })).unwrap();
    assert_eq!(out["makes"].as_array().unwrap().len(), 1);

    let skipped = out["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 2);
    assert_eq!(skipped[0]["name"], "bad");
    assert_eq!(skipped[0]["line"], 3, "the line it is on, so it can be found and fixed");
    assert!(skipped[0]["why"].as_str().unwrap().contains("does not say where"));
    assert!(skipped[1]["why"].as_str().unwrap().contains("no parent matches"));
}

#[test]
fn an_unclosed_quote_is_an_error_rather_than_a_row_that_vanishes() {
    let (_dir, s) = session();
    write_table(&s, "name,parent,where,insert\n\"unterminated,parents/backbone,1200|1201,inserts/short\n");
    let e = s.execute("read_job", &json!({ "job": "." })).unwrap_err();
    assert!(e.0.contains("line 2"), "{}", e.0);
    assert!(e.0.contains("quote"), "{}", e.0);
}

// ── FREEZING ─────────────────────────────────────────────────────────────────────────────────

fn three_tails(s: &Session) {
    write_table(
        s,
        "name,parent,where,insert,method\n\
         V2,parents/backbone,1200|1201,inserts/short,gibson\n\
         V3,parents/backbone,1200|1201,inserts/middling,gibson\n\
         V4,parents/backbone,1200|1201,inserts/long,gibson\n",
    );
}

#[test]
fn freezing_writes_the_sheets_and_makes_every_child_a_real_plasmid() {
    let (dir, s) = session();
    three_tails(&s);
    let out = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    let folder = out["order"].as_str().unwrap().to_string();
    assert_eq!(out["plasmids"].as_array().unwrap().len(), 3);
    assert_eq!(out["to_order"], 5);

    // The three sheets, where a person can open them.
    let root = dir.path().join("Lab").join(&folder);
    for sheet in ["order.csv", "pcr.csv", "assembly.csv"] {
        assert!(root.join(sheet).is_file(), "{sheet} is missing from {folder}");
    }
    let order = std::fs::read_to_string(root.join("order.csv")).unwrap();
    assert_eq!(order.lines().count(), 6, "a header and five things to buy");
    // The step people forget: a piece made by PCR is not a piece that arrives in the post.
    let pcr = std::fs::read_to_string(root.join("pcr.csv")).unwrap();
    assert!(pcr.contains("backbone-F"), "{pcr}");
    let assembly = std::fs::read_to_string(root.join("assembly.csv")).unwrap();
    // WHAT GOES IN THE TUBE, not what was bought for the child. Oligos 1 and 2 amplified the
    // backbone and are on the order; the thing that goes in the tube is the product they made,
    // which nobody bought and which is tagged m1. This line read "1 + 2 + 3" until the sheet was
    // fixed — two primers in an assembly tube, and the backbone missing from it.
    assert!(assembly.contains("m1 + 3"), "the tube holds the amplified backbone and the fragment: {assembly}");
    assert!(!assembly.contains("1 + 2 + 3"), "the primers are not in the assembly: {assembly}");

    // And the children are ordinary plasmids, each recorded as built from its parent.
    let listed = s.execute("list_plasmids", &json!({})).unwrap();
    let v3 = listed["plasmids"].as_array().unwrap().iter().find(|p| p["name"] == "V3").expect("V3 is in the project");
    assert_eq!(v3["length"], 5712 + 96);
    assert!(v3["made_from"].is_string(), "lineage: a frozen child knows what it came from");
}

#[test]
fn a_frozen_order_is_never_written_over() {
    let (_dir, s) = session();
    three_tails(&s);
    let first = s.execute("freeze_job", &json!({ "job": ".", "only": ["V2"] })).unwrap();
    let second = s.execute("freeze_job", &json!({ "job": ".", "only": ["V3"] })).unwrap();
    assert_ne!(first["order"], second["order"], "the second order is its own folder");

    let named = s.execute("freeze_job", &json!({ "job": ".", "only": ["V4"], "label": "for IDT" })).unwrap();
    assert!(named["order"].as_str().unwrap().ends_with("for IDT"));
    let again = s.execute("freeze_job", &json!({ "job": ".", "only": ["V4"], "label": "for IDT" })).unwrap_err();
    assert!(again.0.contains("never written over"), "{}", again.0);
}

// ── A JOB FOLDER CARRIES ITS OWN METHOD, AND THAT METHOD IS CODE ─────────────────────────────

#[test]
fn a_job_folder_can_hold_a_method_of_its_own() {
    let (_dir, s) = session();
    write_method(&s, "gibson");
    // No `method` column: the folder's own method.rn is what plans it.
    write_table(
        &s,
        "name,parent,where,insert\n\
         V3,parents/backbone,1200|1201,inserts/middling\n",
    );
    let found = s.execute("list_jobs", &json!({})).unwrap();
    assert_eq!(found["jobs"][0]["method_from"], "method.rn", "the folder's own file: {found:#}");

    let out = plan_job(&s);
    assert_eq!(out["children"][0]["planned"], true, "{out:#}");
    assert_eq!(out["children"][0]["checked"], true);
}

#[test]
fn a_method_written_into_the_job_folder_plans_it_with_no_change_to_bios() {
    let (_dir, s) = session();
    // A chemistry nobody shipped, written straight into the folder as the job's method.
    const MINE: &str = r#"
const ARM = 35;
const BARCODE = "TGATCA";
pub fn about() { #{ name: "barcoded-35", title: "Barcoded thirty-fives" } }
pub fn plan(job) {
    let parent = job.parent();
    let at = job.at();
    let inserts = job.inserts();
    if at.kind != "point" { return #{ refused: "only a point" }; }
    let first_after = at.after % parent.length;
    let arc = bios::arc(parent.bases, first_after, at.after - 1);
    #{
        pieces: [
            #{ name: parent.name, source: "amplify", template: parent.name, forward: 0, reverse: 1,
               middle: arc, left: #{ carry: "native", bases: "" }, right: #{ carry: "native", bases: "" } },
            #{ name: inserts[0].name, source: "order", what: "fragment",
               middle: `${BARCODE}${inserts[0].bases}`,
               left: #{ carry: "neighbour", bases: arc[(arc.len() - ARM)..arc.len()] },
               right: #{ carry: "neighbour", bases: arc[0..ARM] } },
        ],
        oligos: [
            #{ name: `${parent.name}-F`, sequence: arc[0..22], forward: true, anneal_from: first_after, anneal_to: first_after + 21 },
            #{ name: `${parent.name}-R`, sequence: bios::revcomp(arc[(arc.len() - 22)..arc.len()]), forward: false, anneal_from: at.after - 22, anneal_to: at.after - 1 },
        ],
    }
}
"#;
    s.project().write_input_file("", "method.rn", MINE).unwrap();
    write_table(&s, "name,parent,where,insert\nV3,parents/backbone,1200|1201,inserts/middling\n");

    let out = plan_job(&s);
    let child = &out["children"][0];
    assert_eq!(child["planned"], true, "{out:#}");
    assert_eq!(child["checked"], true, "and it has to be TRUE: {out:#}");
    // Its own barcode, in the plasmid it makes: 5712 + 96 + 6.
    assert_eq!(child["length"], 5712 + 96 + 6);
    let fragment = out["to_order"].as_array().unwrap().iter().find(|p| p["name"] == "middling").expect("the fragment");
    assert_eq!(fragment["length"], 35 + 6 + 96 + 35, "its own 35 bp arms and its own barcode");

    // And it freezes, which is the whole point: a method nobody shipped produced real plasmids.
    let frozen = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    assert_eq!(frozen["plasmids"].as_array().unwrap().len(), 1);
    assert_eq!(frozen["to_order"], 3);
}

// ── WHAT THE JOB REPORTS ─────────────────────────────────────────────────────────────────────
//
// The engine planned these correctly all along. What was wrong was in what it said about them,
// and a plan nobody can read the verdict of is not a plan anybody will trust.

/// A parent with no Type IIS site in it by chance, so the method's own refusal is not what is
/// under test here.
fn clean_parent(s: &Session) {
    let mut bases = dna(5712, 9);
    for site in ["GGTCTC", "GAGACC"] {
        while let Some(at) = bases.find(site) {
            // Whatever is there, put something else there: writing back the base already in the
            // site leaves the site intact and the loop never ends.
            let instead = if bases.as_bytes().get(at + 3) == Some(&b'A') { "T" } else { "A" };
            bases.replace_range(at + 3..at + 4, instead);
        }
    }
    s.execute("create_plasmid", &json!({ "name": "clean", "sequence": bases, "circular": true, "folder": "parents" })).unwrap();
}

#[test]
fn a_method_whose_tails_the_enzyme_removes_is_still_reported_as_checked() {
    let (_dir, s) = session();
    clean_parent(&s);
    write_table(&s, "name,parent,where,insert,method\nGG,parents/clean,1200|1201,inserts/middling,golden-gate\n");

    let child = &plan_job(&s)["children"][0];
    assert_eq!(child["planned"], true, "{child:#}");
    // The whole bug: rejoining the ordered strings is unreachable for a method whose tails an
    // enzyme takes off in the tube, so reading that one field called every correct Golden Gate
    // child broken.
    assert_eq!(child["rebuilds_into_the_plasmid_it_claims"], false, "it cannot, by construction");
    assert!(child["rebuild_note"].as_str().unwrap_or_default().contains("enzyme takes off"), "and it says why: {child:#}");
    assert_eq!(child["every_piece_is_in_the_product"], true, "the check that does apply, applies");
    assert_eq!(child["checked"], true, "so the child is checked: {child:#}");
}

/// A JOIN IS NAMED BY WHAT TELLS IT FROM THE NEXT ONE, in a name short enough to be drawn.
///
/// A Golden Gate ring carries four of these and the four overhangs ARE the design. Named
/// "overlap" they said there were four and nothing whatever about any of them (Max, 2026-12-08:
/// "can we somehow annotate it or show it more"). Named "overlap · GGAG" they said nothing
/// at all, because a bar only carries a name that fits inside it and four bases is a narrow bar.
/// So a short overhang is named by its own bases, which is both what fits and the whole of what
/// there is to know; a long homology arm, which has the room, wears the two numbers anybody
/// checks it on.
#[test]
fn a_short_overhang_is_named_by_its_own_bases_and_a_long_arm_by_its_length_and_heat() {
    let (_dir, s) = session();
    clean_parent(&s);
    write_table(&s, "name,parent,where,insert,method\nGG,parents/clean,1200|1201,inserts/middling,golden-gate\n");
    let made = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let names: Vec<String> =
        made["children"][0]["makes"]["features"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap_or_default().to_string()).collect();
    let sites: Vec<&String> = names.iter().filter(|n| n.len() == 4 && n.chars().all(|c| "ACGT".contains(c))).collect();
    assert_eq!(sites.len(), 2, "a ring of two carries two fusion sites, each named by its bases: {names:?}");
    // SHORT ENOUGH TO BE DRAWN. A four-base bar is about nine characters wide, and a name that
    // does not fit inside its bar is not drawn at all — which is how "overlap" became nothing.
    assert!(sites.iter().all(|n| n.len() <= 9), "and each fits the bar it is drawn in: {sites:?}");

    // A Gibson arm is long enough to have room, and twenty-six letters nobody would read.
    write_table(&s, "name,parent,where,insert,method\nGIB,parents/clean,1200|1201,inserts/middling,gibson\n");
    let made = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let arms: Vec<String> = made["children"][0]["makes"]["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["name"].as_str())
        .filter(|n| n.starts_with("overlap"))
        .map(str::to_string)
        .collect();
    assert_eq!(arms.len(), 2, "two pieces, two arms");
    for arm in &arms {
        assert!(arm.contains(" bp "), "it wears its length: {arm}");
        assert!(arm.contains("°C"), "and the heat it was solved to: {arm}");
    }
}

/// AND WHAT A BAR CANNOT CARRY, THE JOIN SAYS ANYWAY: the enzyme that left it, and which two
/// pieces it holds together.
///
/// `BsaI · GGAG` is eleven characters and a four-base bar holds about nine, so the enzyme can
/// never be in the name — and Max asked for it twice (2026-12-08: "also says you know the enzyme
/// or there's more information"). It goes in the feature's own description, which the feature card
/// shows on a click and GenBank carries out of Bios. An overhang's bases are no route to it: EcoRI
/// and MfeI both leave `AATT`, so the method says which enzyme it chose and this reads that.
#[test]
fn a_join_says_which_enzyme_left_it_and_which_two_pieces_it_holds_together() {
    let (_dir, s) = session();
    clean_parent(&s);
    let said = |child: &Value| {
        child["makes"]["features"]
            .as_array()
            .expect("the product's features")
            .iter()
            .filter_map(|f| f["notes"]["note"].as_array())
            .flatten()
            .filter_map(|n| n.as_str())
            .filter_map(|n| n.strip_prefix("bios-description: "))
            .map(str::to_string)
            .collect::<Vec<String>>()
    };

    // Type IIS: the enzyme in the tube takes the tail off, and the method names it.
    write_table(
        &s,
        "name,parent,where,insert,method
GG,parents/clean,1200|1201,inserts/middling,golden-gate
",
    );
    let made = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let joins = said(&made["children"][0]);
    assert_eq!(joins.len(), 2, "a ring of two has two joins: {joins:?}");
    for join in &joins {
        assert!(join.contains("fusion site"), "what kind of end it is: {join}");
        assert!(join.contains("left by BsaI"), "and what left it: {join}");
        assert!(join.contains(" runs into "), "and the two pieces it holds together: {join}");
    }

    // A plain digest: two different enzymes, and each join names its own. This method opens its
    // vector with the pair rather than at a point, so it needs the parent that has the two sites.
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method
RE,parents/cuttable,EcoRI..HindIII,inserts/middling,restriction
",
    );
    let made = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let joins = said(&made["children"][0]);
    assert_eq!(joins.len(), 2, "{joins:?}");
    assert!(joins.iter().all(|j| j.contains("sticky end")), "{joins:?}");
    let enzymes: Vec<&String> = joins.iter().filter(|j| j.contains("left by ")).collect();
    assert_eq!(enzymes.len(), 2, "each end of a digest knows what cut it: {joins:?}");
    assert_ne!(joins[0], joins[1], "and the two ends were cut by different enzymes: {joins:?}");

    // A ring of one has no second piece to name, and says nothing rather than naming it twice.
    // Q5 carries what goes in on its primer tails, so the bases are written in the cell itself.
    write_table(
        &s,
        "name,parent,where,insert,method
Q5,parents/clean,1200|1201,GATTACAAGGATGACGACGATAAG,q5
",
    );
    let made = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let joins = said(&made["children"][0]);
    assert_eq!(joins.len(), 1, "{joins:?}");
    assert!(!joins[0].contains(" runs into "), "one piece joins itself and naming it twice says less: {}", joins[0]);
}

#[test]
fn a_frozen_child_is_its_own_plasmid_and_not_a_copy_of_its_parents_header() {
    let (dir, s) = session();
    // A real parent with a real identity: pUC19 carries ACCESSION L09137, its own DEFINITION, and
    // ten features. Opening at 700 cuts through none of them.
    let puc = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bios-core/tests/fixtures/pUC19.gb");
    s.execute("import_plasmid", &json!({ "file": puc.display().to_string() })).unwrap();
    write_table(&s, "name,parent,where,insert,method\nV3,pUC19,700|701,inserts/middling,gibson\n");

    let out = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    let path = out["plasmids"][0]["plasmid"].as_str().unwrap();
    let text = std::fs::read_to_string(dir.path().join("Lab").join(path)).unwrap();

    // Not the parent's identity. A thousand children all claiming one accession number is a
    // thousand files another tool will believe.
    assert!(!text.contains("L09137"), "a child does not carry its parent's accession:\n{text}");
    assert!(!text.contains("Cloning vector pUC19"), "nor its parent's definition:\n{text}");
    assert!(text.contains("SYN"), "it is a synthetic construct of its own:\n{text}");
    // And it IS annotated, which it was not at all before: every child froze with no features.
    assert!(text.contains("AmpR"), "the parent's resistance marker came across:\n{text}");
    assert!(text.contains("ori"), "and its origin:\n{text}");
    assert!(text.contains("middling"), "and the DNA that was put in is marked:\n{text}");
}

#[test]
fn the_order_sheet_says_what_each_thing_to_buy_actually_is() {
    let (dir, s) = session();
    three_tails(&s);
    let out = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    let folder = out["order"].as_str().unwrap().to_string();
    let sheet = std::fs::read_to_string(dir.path().join("Lab").join(&folder).join("order.csv")).unwrap();

    let header = sheet.lines().next().unwrap();
    assert_eq!(header, "#,name,kind,what,length,sequence,notes");
    // An oligo and a synthetic fragment are bought in different places at different prices, and
    // the sheet had flattened both to "name, length, sequence".
    assert_eq!(sheet.lines().filter(|l| l.contains(",oligo,")).count(), 2, "{sheet}");
    assert_eq!(sheet.lines().filter(|l| l.contains(",fragment,")).count(), 3, "{sheet}");
    // The 48 bp insert cannot be synthesised, and that is said against ITS row.
    let short = sheet.lines().find(|l| l.starts_with("3,short")).expect("the short one");
    assert!(short.contains("125 bp"), "on the row it is about: {short}");
    let long = sheet.lines().find(|l| l.starts_with("5,long")).expect("the long one");
    assert!(!long.contains("125 bp"), "and not on the rows it is not: {long}");
}

#[test]
fn the_assembly_sheet_carries_the_one_temperature_the_tube_runs_at() {
    let (dir, s) = session();
    three_tails(&s);
    let out = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    let folder = out["order"].as_str().unwrap().to_string();
    let sheet = std::fs::read_to_string(dir.path().join("Lab").join(&folder).join("assembly.csv")).unwrap();

    // The method settled on one temperature and sized every arm to reach it. That number was
    // computed, returned, and then thrown away, leaving the column blank on every row.
    for line in sheet.lines().skip(1) {
        let temperature = line.split(',').nth(4).unwrap_or_default();
        assert!(temperature.ends_with(" C"), "every reaction says its temperature: {line}");
        let degrees: f64 = temperature.trim_end_matches(" C").parse().expect("a number");
        assert!((50.0..=72.0).contains(&degrees), "and it is a temperature somebody can set: {line}");
    }
}

#[test]
fn editing_a_parent_after_an_order_is_frozen_shows_up_as_a_difference() {
    let (_dir, s) = session();
    three_tails(&s);
    let frozen = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    let folder = frozen["order"].as_str().unwrap().to_string();

    let before = s.execute("read_job", &json!({ "job": "." })).unwrap();
    let order = before["frozen"].as_array().unwrap().iter().find(|o| o["order"] == folder.as_str()).expect("the order is listed");
    assert_eq!(order["children"], 3);
    assert_eq!(order["stale"], false, "nothing has changed yet: {order:#}");

    // Now change the parent the order was placed against.
    let read = s.execute("read_plasmid", &json!({ "plasmid": "backbone" })).unwrap();
    let version = read["version"].clone();
    s.execute("insert_sequence", &json!({ "plasmid": "backbone", "position": 30, "sequence": "ACGTACGTAC", "version": version })).unwrap();

    let after = s.execute("read_job", &json!({ "job": "." })).unwrap();
    let order = after["frozen"].as_array().unwrap().iter().find(|o| o["order"] == folder.as_str()).expect("still listed");
    assert_eq!(order["stale"], true, "the fingerprint was written for this and never read: {order:#}");
    assert_eq!(order["changed"].as_array().unwrap().len(), 3, "all three children were built from it");
    let why = order["changed"][0]["why"].as_str().unwrap();
    assert!(why.contains("edited since this was frozen"), "{why}");
}

/// STATION 11, the loop closing: what a build made becomes what a sequencing run is measured
/// against. The maps have to be the order's own plasmids — a verification started by hand would
/// be a person picking candidates out of the whole project, which is the guess this removes.
#[test]
fn a_frozen_order_hands_its_plasmids_to_a_verification() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         one,parents/backbone,1200|1201,inserts/middling,gibson\n\
         two,parents/backbone,1200|1201,inserts/short,gibson\n",
    );
    let frozen = s.execute("freeze_job", &json!({ "job": ".", "label": "bench" })).unwrap();
    let order = frozen["order"].as_str().unwrap().to_string();

    let out = s.execute("verify_order", &json!({ "order": order })).unwrap();
    // Named after the order itself and not after the path to it.
    assert_eq!(out["created"], "bench");
    let maps: Vec<&str> = out["maps"].as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
    assert_eq!(maps, vec!["one", "two"], "a map for each child the order made");

    // And it is a verification like any other, so Verify reads it back without knowing a build
    // made it.
    let read = s.execute("read_verification", &json!({ "folder": "bench" })).unwrap();
    let named: Vec<&str> = read["maps"].as_array().unwrap().iter().map(|m| m["map"].as_str().unwrap()).collect();
    assert_eq!(named, vec!["one", "two"]);

    // The copies are the verification's own, so editing one afterwards cannot move the plasmid
    // the order says it made.
    let listed = s.project().list().unwrap();
    assert_eq!(listed.iter().filter(|l| l.name == "one").count(), 2, "the order's plasmid and the map copied from it");
}

/// A folder of plasmids that was not frozen as an order is refused by name: the maps have to be
/// what was ordered, or the run is measured against something nobody bought.
#[test]
fn only_a_frozen_order_can_be_handed_to_verify() {
    let (_dir, s) = session();
    let why = s.execute("verify_order", &json!({ "order": "parents" })).unwrap_err().0;
    assert!(why.contains("not a frozen order"), "{why}");
}

/// STATION 10, and the bug that made the bench sheet worth distrusting: what goes in a tube is
/// `Reaction.pieces` — "one linear double-stranded thing that goes in a tube", in the kernel's
/// own words — and NOT the child's order. The two differ in both directions at once: a vector
/// you cut is in the tube though nobody bought it, and the two primers that made a PCR product
/// were bought though they never go in the assembly. The sheet used to carry the order, so it
/// omitted the thing most likely to be limiting and listed two things that do not belong.
#[test]
fn the_bench_sheet_says_what_goes_in_the_tube_and_not_what_was_bought() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         cut,parents/cuttable,EcoRI..HindIII,inserts/middling,gibson\n\
         pcr,parents/backbone,1200|1201,inserts/middling,gibson\n",
    );
    let frozen = s.execute("freeze_job", &json!({ "job": ".", "label": "bench" })).unwrap();
    let order = frozen["order"].as_str().unwrap().to_string();

    let out = s.execute("read_order", &json!({ "job": ".", "order": order })).unwrap();
    let reactions = out["reactions"].as_array().unwrap();

    // The cut child's tube holds the vector that was cut out of its parent, which is on no order
    // form anywhere: it is tagged m1 rather than numbered, and it is the biggest thing in there.
    let cut = reactions.iter().find(|r| r["makes"] == "cut").expect("a tube for the cut child");
    let adds: Vec<&str> = cut["add"].as_array().unwrap().iter().map(|a| a["piece"].as_str().unwrap()).collect();
    assert!(adds.iter().any(|p| p.starts_with("m1 ")), "the cut vector belongs in the tube: {adds:?}");

    // And the amplified child's tube holds the product, not the two oligos that made it.
    let pcr = reactions.iter().find(|r| r["makes"] == "pcr").expect("a tube for the amplified child");
    let adds: Vec<&str> = pcr["add"].as_array().unwrap().iter().map(|a| a["piece"].as_str().unwrap()).collect();
    assert!(!adds.iter().any(|p| p.contains("-F") || p.contains("-R")), "primers do not go in the assembly: {adds:?}");

    // The sheet says where each thing came from, so nobody has to guess which tubes to expect in
    // the post and which to make themselves.
    let sheet = s.project().input_file(&order, "arrived.csv").unwrap().unwrap();
    assert!(sheet.contains("cut from cuttable"), "{sheet}");
    assert!(sheet.contains("amplified off backbone with "), "{sheet}");
}

/// A PANEL OF HUNDREDS IS NOT WRITTEN ONE COMMAND AT A TIME. `add_build_line` rewrites the whole
/// table per call and leaves the plan stale per call, so five hundred swaps was five hundred round
/// trips and five hundred stale pages. The list goes in at once — and for the same reason one line
/// is read before it is written, all of it or none of it does.
#[test]
fn a_panel_of_lines_goes_in_at_once_or_not_at_all() {
    let (_dir, s) = session();
    s.execute("create_build", &json!({ "folder": "swaps", "parent": "parents/backbone", "where": "1200|1201" })).unwrap();

    let added = s
        .execute(
            "add_build_lines",
            &json!({ "job": "swaps", "lines": [
                { "insert": "inserts/short" },
                { "insert": "inserts/middling", "where": "2400|2401" },
                { "insert": "ACGTACGTACGTACGTACGT", "name": "twenty bases" },
            ]}),
        )
        .unwrap();
    assert_eq!(added["added"], 3);
    assert_eq!(added["makes"], 3);

    let page = s.execute("read_job", &json!({ "job": "swaps" })).unwrap();
    assert_eq!(page["lines"], 3);
    let makes = page["makes"].as_array().unwrap().clone();
    // Each line kept what it was given, and took the build's own opening where it said nothing.
    let at = |name: &str| makes.iter().find(|m| m["name"] == name).unwrap()["where"].as_str().unwrap().to_string();
    assert_eq!(at("short-into-backbone"), "1200|1201");
    assert_eq!(at("middling-into-backbone"), "2400|2401");
    assert_eq!(at("twenty bases"), "1200|1201");

    // ONE BAD LINE AMONG GOOD ONES WRITES NOTHING. Half a panel in the table is worse than none:
    // the names look complete, and the ones that are missing are the ones nobody notices.
    let refused = s
        .execute(
            "add_build_lines",
            &json!({ "job": "swaps", "lines": [
                { "insert": "inserts/long" },
                { "insert": "inserts/nope" },
            ]}),
        )
        .map_err(|e| e.to_string())
        .expect_err("a line that will not read refuses the lot");
    assert!(refused.contains("no insert called"), "{refused}");
    assert!(refused.contains("line 2 of 2"), "{refused}");
    assert_eq!(s.execute("read_job", &json!({ "job": "swaps" })).unwrap()["lines"], 3, "nothing was written");

    let out = s.execute("plan_job", &json!({ "job": "swaps" })).unwrap();
    assert_eq!(out["children"].as_array().unwrap().len(), 3);
}

/// AN INSERT CELL NAMING A LIST FANS THE LINE OUT, as a parent cell already did. A panel of
/// variants is then one line per PANEL rather than one line per variant, and a pattern on both
/// sides makes one line the whole cross product.
#[test]
fn an_insert_naming_a_folder_fans_the_line_out() {
    let (_dir, s) = session();
    s.execute("create_build", &json!({ "folder": "panel", "parent": "parents/backbone", "where": "1200|1201" })).unwrap();
    let added = s.execute("add_build_lines", &json!({ "job": "panel", "lines": [{ "insert": "inserts/*" }] })).unwrap();

    // One line, and a child per insert in that folder — each named after the one that went in.
    assert_eq!(added["added"], 1);
    assert_eq!(added["makes"], 3);
    let page = s.execute("read_job", &json!({ "job": "panel" })).unwrap();
    assert_eq!(page["lines"], 1);
    let mut names: Vec<&str> = page["makes"].as_array().unwrap().iter().filter_map(|m| m["name"].as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["backbone_inserts_long", "backbone_inserts_middling", "backbone_inserts_short"]);
    let out = s.execute("plan_job", &json!({ "job": "panel" })).unwrap();
    assert_eq!(out["children"].as_array().unwrap().len(), 3);
    assert!(out["children"].as_array().unwrap().iter().all(|c| c["checked"] == json!(true)), "{out:#?}");

    // TWO LISTS IN ONE CELL MEAN TWO THINGS — the cross product, or a zip of the two — so the
    // line is refused rather than made to pick one.
    write_table(&s, "name,parent,where,insert,method\n*,parents/backbone,1200|1201,inserts/*+inserts/*,gibson\n");
    let both = s.execute("read_job", &json!({ "job": "." })).unwrap();
    let why = both["skipped"][0]["why"].as_str().unwrap_or_default();
    assert!(why.contains("names 2 lists of inserts"), "{both:#?}");
}

/// A LINE'S OWN METHOD IS THE LINE'S, which is what `add_build_line` has always promised of its
/// `method` cell. Planning used the job's method for every row regardless, so a table mixing two
/// methods was planned entirely as whichever the FIRST row named, said nothing about it, and the
/// order that came out was for a reaction nobody asked for: a wrong order, silently.
#[test]
fn a_line_is_planned_by_the_method_its_own_cell_names() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "ring", "sequence": dna(4200, 41), "circular": true, "folder": "parents" })).unwrap();
    // One table, two methods: a Gibson that buys a fragment, and a Q5 that buys only primers.
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         by-gibson,parents/ring,1000|1001,inserts/long,gibson\n\
         by-q5,parents/ring,2000..2000,ACGT,q5\n",
    );

    let out = s.execute("plan_job", &json!({ "job": "." })).unwrap();
    let children = out["children"].as_array().unwrap();
    let of = |name: &str| children.iter().find(|c| c["name"] == name).unwrap().clone();
    assert_eq!(of("by-gibson")["method"], "gibson");
    assert_eq!(of("by-q5")["method"], "q5", "the second line is NOT planned as the first one's method");

    // And the difference is what you BUY: the Gibson has a fragment made for it, the Q5 carries
    // its change on the primers and has nothing synthesised at all. Both amplify, so the oligo
    // count alone would not have told them apart.
    assert_eq!(of("by-gibson")["pieces"], 1, "a fragment is made for the Gibson");
    assert_eq!(of("by-q5")["pieces"], 0, "nothing is made for the Q5");
    assert!(out["to_order"].as_array().unwrap().iter().any(|o| o["kind"] == "fragment"), "{out:#?}");
    assert!(children.iter().all(|c| c["checked"] == json!(true)), "{out:#?}");

    // AND FREEZING USES THE SAME METHOD PER ROW, which is the half that matters: it writes the
    // children to disk as real plasmids, so a row planned by the wrong method becomes a wrong
    // PLASMID sitting in the project under the right name. A Q5 ring of one has ONE junction, of
    // its own change; the Gibson this row would have been frozen as has two arms of about 30 bp.
    let frozen = s.execute("freeze_job", &json!({ "job": ".", "label": "mixed" })).unwrap();
    let made_q5 = frozen["plasmids"].as_array().unwrap().iter().find(|p| p["name"] == "by-q5").unwrap()["plasmid"].as_str().unwrap().to_string();
    let read = s.execute("read_plasmid", &json!({ "plasmid": made_q5, "genbank": false })).unwrap();
    // FOUND BY WHAT IT SAYS OF ITSELF, not by its name: a join is named by whatever tells it
    // from the next one, which for a short overhang is its own bases.
    let joins: Vec<&Value> = read["features"].as_array().unwrap().iter().filter(|f| f["category"] == "scaffold").collect();
    assert_eq!(joins.len(), 1, "a ring of one has one join, not a Gibson's two: {:#?}", read["features"]);
    let says = joins[0]["description"].as_str().unwrap_or_default();
    assert!(says.contains("of new DNA"), "its ends abut, they do not share a stretch: {says}");
    assert_eq!(read["length"], 4203, "one base left and four went in");

    // A cell naming a method that is not there is refused by name, not planned as something else.
    write_table(&s, "name,parent,where,insert,method\none,parents/ring,1000|1001,inserts/long,nosuch\n");
    let refused = s.execute("plan_job", &json!({ "job": "." })).map_err(|e| e.to_string()).expect_err("no such method");
    assert!(refused.contains("no such method"), "{refused}");
}

/// A SINGLE SWAP IS A LINE. One base to three is a point change or a codon, which is the
/// commonest thing anybody makes — and it could not be written down: a cell of fewer than four
/// bases was looked up as a plasmid and refused for not being one, so "these five hundred swaps"
/// was a library Bios had no way to say. Q5 is the method for it: the change rides on the
/// primers' tails and nothing is bought but two oligos.
#[test]
fn a_swap_of_a_few_bases_is_written_into_the_table_as_those_bases() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "ring", "sequence": dna(4200, 31), "circular": true, "folder": "parents" })).unwrap();
    s.execute("create_build", &json!({ "folder": "swaps", "method": "q5", "parent": "parents/ring", "where": "1000..1000" })).unwrap();

    // Three swaps at three places, each carrying its own bases: a one-base substitution, a codon,
    // and a two-base change. This is the shape a library of hundreds has.
    s.execute(
        "add_build_lines",
        &json!({ "job": "swaps", "lines": [
            { "insert": "A", "name": "1000A" },
            { "insert": "GGT", "where": "2000..2002", "name": "2000GGT" },
            { "insert": "CA", "where": "3000..3001", "name": "3000CA" },
        ]}),
    )
    .unwrap();

    let out = s.execute("plan_job", &json!({ "job": "swaps" })).unwrap();
    let children = out["children"].as_array().unwrap();
    assert_eq!(children.len(), 3);
    assert!(children.iter().all(|c| c["checked"] == json!(true)), "{out:#?}");
    // The one-base swap leaves the ring the length it was; the codon is one base longer than the
    // three it replaced is not — it replaces three with three.
    let bp = |name: &str| children.iter().find(|c| c["name"] == name).unwrap()["length"].as_u64().unwrap();
    assert_eq!(bp("1000A"), 4200);
    assert_eq!(bp("2000GGT"), 4200);
    assert_eq!(bp("3000CA"), 4200);

    // Nothing is bought but oligos, which is the whole reason to pick this method: two per swap.
    let kinds: Vec<&str> = out["to_order"].as_array().unwrap().iter().filter_map(|o| o["kind"].as_str()).collect();
    assert_eq!(kinds.len(), 6, "two primers for each of the three swaps: {kinds:?}");
    assert!(kinds.iter().all(|k| k.contains("oligo")), "{kinds:?}");

    // AND THE BASES ARE WHAT THE INSERT IS CALLED. A swap is read as `GGT` by the person who
    // typed it, on the list beside the table and on the order form; "3 bp" is a label that hides
    // the one thing about a point mutation worth seeing, and the length is on the row anyway.
    let page = s.execute("read_job", &json!({ "job": "swaps" })).unwrap();
    let insert = |name: &str| page["makes"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap()["inserts"][0].clone();
    // The bases ride along, because an insert written into a cell is the only copy of itself:
    // there is no plasmid in the project to go and read it from.
    assert_eq!(insert("1000A"), json!({ "name": "A", "length": 1, "bases": "A" }));
    assert_eq!(insert("2000GGT"), json!({ "name": "GGT", "length": 3, "bases": "GGT" }));
    assert_eq!(insert("3000CA"), json!({ "name": "CA", "length": 2, "bases": "CA" }));

    // AND A NAME THAT IS NOT DNA IS STILL A MISSING INSERT, not silently taken for bases.
    let refused = s
        .execute("add_build_lines", &json!({ "job": "swaps", "lines": [{ "insert": "nope", "name": "x" }] }))
        .map_err(|e| e.to_string())
        .expect_err("a name that is not DNA and not a plasmid");
    assert!(refused.contains("no insert called"), "{refused}");
}

/// THE OVERLAPS ARE PART OF THE PLASMID, not just part of the picture of it (Max, 2026-11-29:
/// "when we compute they are saved as actual final plasmids now showing the overlap"). The Build
/// place draws each junction from the plan, and the plan is gone by the time the DNA arrives — so
/// a child believable only on that screen could not be checked against anything afterwards.
#[test]
fn a_frozen_child_carries_the_overlaps_it_was_joined_by() {
    let (_dir, s) = session();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         one,parents/backbone,1200|1201,inserts/middling,gibson\n",
    );
    let frozen = s.execute("freeze_job", &json!({ "job": ".", "label": "overlaps" })).unwrap();
    let made = frozen["plasmids"][0]["plasmid"].as_str().unwrap().to_string();

    let read = s.execute("read_plasmid", &json!({ "plasmid": made })).unwrap();
    let named = |f: &Value| f["name"].as_str().unwrap_or_default().to_string();
    let joins: Vec<&Value> = read["features"].as_array().unwrap().iter().filter(|f| named(f).starts_with("overlap")).collect();
    // A Gibson of one insert into one opening is a ring of two pieces, so two joins.
    assert_eq!(joins.len(), 2, "{:#?}", read["features"]);
    for join in &joins {
        let shown = join["description"].as_str().unwrap_or_default().to_string();
        assert!(shown.contains("homology arm"), "{join}");
        assert!(shown.contains("Tm"), "a junction says how warm it melts: {join}");
        assert_eq!(join["category"], "scaffold", "and every join draws as scaffolding: {join}");
        // AND THE NAME ITSELF TELLS IT FROM THE NEXT ONE. A plasmid carrying four features all
        // called "overlap" says there are four and nothing whatever about any of them; a long
        // homology arm wears its length and the temperature it was solved to.
        assert!(named(join).contains("bp ·") && named(join).contains("°C"), "a long arm wears its length and Tm: {}", named(join));
    }

    // AND THEY GO OUT THROUGH GENBANK, so the next tool to open the file sees them too.
    assert!(read["genbank"].as_str().unwrap().contains("overlap"), "{}", read["genbank"]);
}

/// WHICH OF THE TWO ARCS LEAVES, SAID IN THE TABLE.
///
/// Two cuts on a circle define two stretches and the pair says nothing about which was meant.
/// Until now the method always took the one between the sites, and a table had no way to ask for
/// the other — so `find_openings`, which offers both, was offering a choice that could not be
/// taken, which is worse than offering none.
///
/// On this parent EcoRI cuts at 700 and HindIII at 1500: the stretch between them is about 800
/// bases and the way round through the origin is about 4900.
#[test]
fn a_where_cell_can_say_which_arc_leaves() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(
        &s,
        "name,parent,where,insert,method\n\
         between,parents/cuttable,EcoRI..HindIII,inserts/short,gibson\n\
         round,parents/cuttable,EcoRI..HindIII origin,inserts/short,gibson\n",
    );
    let out = plan_job(&s);

    for (i, name) in [(0, "between"), (1, "round")] {
        assert_eq!(out["children"][i]["planned"], json!(true), "{name} should plan: {:#}", out["children"][i]);
    }
    let removed = |i: usize| out["children"][i]["opening"]["removes"][0]["bp"].as_i64().unwrap_or(0);
    let (between, origin) = (removed(0), removed(1));
    assert!(between > 700 && between < 900, "the stretch between the sites: {between}");
    assert!(origin > 4800, "the long way round, through the origin: {origin}");
    // The two arcs are the whole plasmid between them, bar the sites both openings keep.
    assert!((between + origin - 5712).abs() < 30, "the two make up the plasmid: {between} + {origin}");

    // And the cell reads back as it was written, so the table still says what was asked for.
    assert_eq!(out["children"][1]["opening"]["said"], "EcoRI..HindIII origin");
    assert_eq!(out["children"][1]["opening"]["enzymes"], json!(["EcoRI", "HindIII"]));
}

/// A PIECE SAYS WHAT KIND OF THING IT IS, rather than being known by where it sits.
///
/// The ring begins at the piece holding the parent's origin, so every reader found the backbone
/// by taking the first one. That is true of every method written so far, which is exactly what
/// makes it dangerous: a method that ordered its ring differently would not break the readers,
/// it would quietly make them draw an insert as the backbone.
#[test]
fn every_piece_says_what_kind_of_thing_it_is() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(&s, "name,parent,where,insert,method\nonly,parents/cuttable,1201..1509,inserts/long,gibson\n");
    let out = plan_job(&s);

    let pieces = out["children"][0]["assembly"].as_array().expect("an assembly");
    let kinds: Vec<&str> = pieces.iter().filter_map(|p| p["kind"].as_str()).collect();
    assert_eq!(kinds.len(), pieces.len(), "every piece says: {:#}", out["children"][0]);
    assert_eq!(kinds.iter().filter(|k| **k == "parent").count(), 1, "exactly one is the parent's own: {kinds:?}");

    // And it agrees with what the piece is: the parent's own piece is not bought, and the thing
    // going in is.
    let parent = pieces.iter().find(|p| p["kind"] == "parent").expect("the parent's piece");
    assert_eq!(parent["bought"], json!(false), "a backbone you amplify is not bought: {parent}");
    assert!(pieces.iter().any(|p| p["kind"] == "bought"), "the insert is bought: {kinds:?}");
}

/// WHAT A RECIPE NEEDS, and what a child could not say until now. Build draws a plan a machine
/// wrote so a person can check it before paying for it, and three facts it had to guess at are
/// facts the planner has known all along.
///
/// The worst of the three was the oligos. A plan reports where each one sits, on whatever it
/// primes, and never said what that was — so a drawing that put the primers on the parent put an
/// insert's primers on the parent. Restriction is the case that shows it: both its oligos amplify
/// the INSERT, and both reported a footprint that a reader would have placed on the backbone.
#[test]
fn a_child_says_which_tube_makes_the_bonds_what_each_oligo_primes_and_the_bases_it_would_make() {
    let (_dir, s) = session();
    s.execute("create_plasmid", &json!({ "name": "cuttable", "sequence": cuttable(5712, 7), "circular": true, "folder": "parents" })).unwrap();
    write_table(&s, "name,parent,where,insert,method\ncut,parents/cuttable,EcoRI..HindIII,inserts/middling,restriction\n");
    let out = s.execute("plan_job", &json!({ "job": ".", "sequences": true })).unwrap();
    let child = &out["children"][0];

    // WHICH TUBE CLOSES THE RING. Restriction digests in one and ligates in the next, and the
    // flat list of seams cannot tell them apart: a reader given only that cannot say whether the
    // bonds are made before or after the enzymes go in.
    let tubes = child["reactions"].as_array().expect("the tubes");
    assert_eq!(tubes.len(), 2, "restriction digests, then ligates: {child:#}");
    assert_eq!(tubes[0]["step"], "digest");
    assert_eq!(tubes[0]["seams"], json!([]), "nothing is joined in the digest: {:#}", tubes[0]);
    assert_eq!(tubes[1]["step"], "ligate");
    assert_eq!(tubes[1]["seams"].as_array().unwrap().len(), 2, "both bonds are made here: {:#}", tubes[1]);

    // The flat list stays exactly as it was, because the panel and the assembly read it.
    assert_eq!(child["seams"].as_array().unwrap().len(), 2, "{child:#}");

    // WHAT EACH OLIGO PRIMES. Both of these amplify the insert, not the parent.
    let oligos = child["oligos"].as_array().expect("the oligos");
    assert_eq!(oligos.len(), 2, "{child:#}");
    for o in oligos {
        assert_eq!(o["on"], "middling", "a restriction insert is amplified, so its primers are on it: {o:#}");
    }

    // THE BASES IT WOULD MAKE, so the child can be looked at before the job is frozen. A piece's
    // own `bases` is the strand a supplier is sent, and for a method whose tails an enzyme takes
    // off that is not what lands — nobody could put the child back together from the pieces.
    let makes = &child["makes"];
    let bases = makes["sequence"].as_str().expect("the child's bases");
    assert_eq!(bases.len() as i64, child["length"].as_i64().unwrap(), "it is the length the child says it is: {makes:#}");
    assert_eq!(makes["circular"], json!(true));
    assert!(makes["features"].as_array().unwrap().len() > 1, "the parent's annotation came across: {makes:#}");

    // And without `sequences` it is not there at all: most readers want the length.
    let lean = plan_job(&s);
    assert_eq!(lean["children"][0]["makes"], Value::Null, "{:#}", lean["children"][0]);
}

/// A SAVED SHEET AND A FROZEN ONE ARE THE SAME ARITHMETIC.
///
/// Freezing writes four csv files into the order's folder; saving writes the same four as the
/// tabs of one workbook, outside the project, off a plan worked out there and then. They were
/// two copies of one calculation waiting to disagree, so they are one, and this says so by
/// saving before the freeze and reading both back.
#[test]
fn the_order_sheet_saves_as_the_same_four_sheets_a_freeze_writes() {
    let (dir, s) = session();
    three_tails(&s);
    let file = dir.path().join("away").join("order.xlsx");
    let out = s.execute("save_order_sheet", &json!({ "job": ".", "file": file.display().to_string() })).unwrap();
    assert_eq!(out["children"], 3);
    let tabs: Vec<&str> = out["tabs"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(tabs, ["order", "pcr", "assembly", "arrived"]);
    assert_eq!(out["tabs"][0]["rows"], 5, "five things to buy, as the freeze also finds");

    let book = std::fs::read(&file).unwrap();
    assert_eq!(&book[..4], b"PK\x03\x04", "a workbook is a zip");
    let text = String::from_utf8_lossy(&book);
    assert!(text.contains("backbone-F"), "the primers are in it: a sheet with no bases is no use");

    // Saving writes nothing into the project, so there is still nothing frozen.
    assert!(s.execute("read_job", &json!({ "job": "." })).unwrap()["frozen"].as_array().unwrap().is_empty());

    // And the freeze that follows says the same numbers.
    let frozen = s.execute("freeze_job", &json!({ "job": "." })).unwrap();
    assert_eq!(frozen["to_order"], 5);
    let folder = frozen["order"].as_str().unwrap();
    let csv = std::fs::read_to_string(dir.path().join("Lab").join(folder).join("order.csv")).unwrap();
    assert_eq!(csv.lines().count(), 6, "a header and the same five things");

    // It is a file outside the project, and it is not written over by accident.
    let again = s.execute("save_order_sheet", &json!({ "job": ".", "file": file.display().to_string() })).unwrap_err();
    assert!(format!("{again}").contains("already"), "{again}");
    let inside = dir.path().join("Lab").join("order.xlsx").display().to_string();
    let refused = s.execute("save_order_sheet", &json!({ "job": ".", "file": inside })).unwrap_err();
    assert!(format!("{refused}").contains("inside the project"), "{refused}");
}

/// The door to the folder a project really is. Only the refusal is checked: opening one for real
/// puts a Finder window on whoever is running the tests.
#[test]
fn showing_a_folder_that_is_not_there_says_so_rather_than_opening_something_else() {
    let (_dir, s) = session();
    let out = s.execute("show_folder", &json!({ "folder": "parents/nowhere" })).unwrap_err();
    assert!(format!("{out}").contains("no folder"), "{out}");
}
