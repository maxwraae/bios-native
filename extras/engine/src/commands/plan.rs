//! Planning a cloning job by a method that is a file.
//!
//! The one thing to understand before reading this: Bios knows no cloning methods. `gibson` and
//! `q5` are two files it ships, read by the same parser that reads one a person writes, and the
//! planner branches on the mechanism a file names — ends copied from a neighbour, ends carried on
//! an oligo tail — never on a method's name. `list_methods` is how an agent finds out what is
//! there, and `check_method` is how it finds out that a method it wrote works.

use bios_core::gibson::OpeningArc;
use bios_core::model::{Construct, Locus};
use bios_core::plan::kernel::{Piece, Source};
use bios_core::plan::{Insert, Method, Plan, Where, builtin_method, builtin_methods, compile, plan};
use serde_json::{Map, Value, json};

use super::PLASMID;
use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, fail, refs};

const METHOD: Param = Param {
    name: "method",
    kind: Kind::String,
    // Not required, because `method_text` takes its place: a method that has not been saved
    // anywhere is still a method.
    required: false,
    description: "Which method to plan by, as list_methods names it (\"gibson\", \"q5\", ...). Bios knows no methods of its own: each one is a file, and a new file is a new method.",
};
const METHOD_TEXT: Param = Param {
    name: "method_text",
    kind: Kind::String,
    required: false,
    description: "Or a method's own code, to plan by a method that has not been saved anywhere. Takes the place of `method`.",
};
const INSERTS: Param = Param {
    name: "inserts",
    kind: Kind::Objects,
    required: true,
    description: "What goes in, 5' to 3', as [{\"name\": \"tail\", \"sequence\": \"GAG...\"}]. An insert carries no arms, no sites and no position: the method decides all three, which is what lets the same insert be used by another method or in another parent.",
};
const ENZYMES: Param = Param {
    name: "enzymes",
    kind: Kind::Strings,
    required: false,
    description: "Open the parent between two different restriction enzymes, each of which cuts it once: [\"EcoRI\", \"BamHI\"].",
};
const ARC: Param = Param {
    name: "arc",
    kind: Kind::String,
    required: false,
    description: "With enzymes on a circular parent, which stretch leaves: \"between\" (the default) or \"origin\".",
};
const REPLACE_START: Param = Param {
    name: "replace_start",
    kind: Kind::Integer,
    required: false,
    description: "Or open at a stretch that leaves: its first base, counted from 1. With replace_end.",
};
const REPLACE_END: Param =
    Param { name: "replace_end", kind: Kind::Integer, required: false, description: "The last base of the stretch that leaves." };
const INSERT_AFTER: Param = Param {
    name: "insert_after",
    kind: Kind::Integer,
    required: false,
    description: "Or open without removing anything: the base the new DNA goes after (0 puts it before the first base).",
};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "list_methods",
        description: "Every cloning method Bios can plan by. A method is a file, not something built into Bios: it says how an end is built, when two ends fit, what the junction reads afterwards, what makes one tube ambiguous, and what it refuses. Returns each one's name, what it is also called, the shape it makes and whether it has anything synthesised. Pass a name for that method's whole file, which is also the way to learn the format well enough to write one.",
        params: &[Param { name: "method", kind: Kind::String, required: false, description: "One method's name, to get its file back in full." }],
        effect: Effect::Read,
        run: Run::Call(list_methods),
    },
    CommandSpec {
        name: "check_method",
        description: "Try a method file out on a made-up parent and report whether it works: whether it reads at all, what it plans, and whether the pieces it asks for put the intended plasmid back together. This is how to find out that a method you wrote is sound without spending anything, and without a person having to read it.",
        params: &[Param { name: "method_text", kind: Kind::String, required: true, description: "The text of the method file to try." }],
        effect: Effect::Read,
        run: Run::Call(check_method),
    },
    CommandSpec {
        name: "plan_cloning",
        description: "Plan how to make one plasmid from another: the pieces to make or buy with their ends, the oligos, what to combine with what, and the plasmid it comes to. Say where the parent opens (two enzymes, a stretch that leaves, or a place to insert) and what goes in. Nothing is saved. The plan is checked by building it two more ways, neither of which reads the planner's own arithmetic, and a method that will not do what was asked refuses in its own words and names one that will.",
        params: &[PLASMID, METHOD, METHOD_TEXT, INSERTS, ENZYMES, ARC, REPLACE_START, REPLACE_END, INSERT_AFTER],
        effect: Effect::Read,
        run: Run::Call(plan_cloning),
    },
];

// ── LISTING AND CHECKING METHODS ─────────────────────────────────────────────────────────────

fn list_methods(_: &Session, args: &Args) -> Result<Value, Failure> {
    if let Some(name) = args.opt_str("method")? {
        let text = builtin_method(&name).ok_or_else(|| Failure(unknown(&name)))?;
        let method = read(&name, text)?;
        return Ok(json!({ "method": name, "code": text, "reads_as": summary(&method) }));
    }
    let mut out = Vec::new();
    for (name, text) in builtin_methods() {
        let method = read(name, text)?;
        let mut row = summary(&method);
        if let Some(map) = row.as_object_mut() {
            map.insert("method".into(), json!(name));
        }
        out.push(row);
    }
    Ok(json!({ "methods": out }))
}

fn unknown(name: &str) -> String {
    let known: Vec<&str> = builtin_methods().iter().map(|(n, _)| *n).collect();
    format!("no method called \"{name}\". Methods: {}", known.join(", "))
}

/// What a method says about itself. A method is code, so this is the method answering, not a
/// header Bios parsed: there is nothing here Bios could have checked or contradicted.
fn summary(m: &Method) -> Value {
    let about = bios_core::plan::script::about(m);
    json!({
        "title": about.title,
        "about": about.about.trim(),
        "also_known_as": about.also_known_as,
        "lines_of_code": m.source.lines().count(),
    })
}

fn read(name: &str, text: &str) -> Result<Method, Failure> {
    compile(name, text).map_err(|e| Failure(e.to_string()))
}

/// A made-up parent with nothing special about it, so a method is tried on bases rather than on
/// anything a particular plasmid happens to have — except for one EcoRI site and one HindIII site,
/// because a method that opens with enzymes cannot be tried at all on a parent with none.
fn rehearsal_parent() -> Construct {
    const ECORI: &str = "GAATTC";
    const HINDIII: &str = "AAGCTT";
    // Scrubbed of the common recognition sites, so that a method which rightly refuses an
    // undomesticated parent is not refused for an accident of the fixture.
    const SCRUB: [&str; 4] = ["GGTCTC", "CGTCTC", "GAATTC", "AAGCTT"];
    let mut state: u64 = 20_261_125;
    let mut sequence = String::with_capacity(3000);
    for _ in 0..3000 {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        sequence.push(match (state >> 33) % 4 {
            0 => 'A',
            1 => 'C',
            2 => 'G',
            _ => 'T',
        });
    }
    loop {
        let found = SCRUB.iter().filter_map(|site| sequence.find(site)).min();
        let Some(i) = found else { break };
        let swap = if sequence.as_bytes().get(i) == Some(&b'A') { "C" } else { "A" };
        sequence.replace_range(i..i + 1, swap);
    }
    // Each site exactly once. Replacing a base can spell a new copy, so this repeats until there
    // is none left to find; both sites are palindromes, so a forward search finds them all.
    sequence.replace_range(600..606, ECORI);
    sequence.replace_range(1400..1406, HINDIII);
    while let Some(extra) =
        [ECORI, HINDIII].iter().flat_map(|s| sequence.match_indices(s).map(|(i, _)| i).collect::<Vec<_>>()).find(|&i| i != 600 && i != 1400)
    {
        let swap = if sequence.as_bytes().get(extra) == Some(&b'A') { "C" } else { "A" };
        sequence.replace_range(extra..extra + 1, swap);
    }
    Construct {
        name: "rehearsal".to_string(),
        circular: true,
        sequence,
        features: Vec::new(),
        comments: Vec::new(),
        locus: Locus::default(),
        header: Vec::new(),
    }
}

/// Every way a parent can be opened, because a method no longer DECLARES which it accepts: it is
/// code, so it simply refuses an opening it cannot use, in its own words. Trying all four and
/// reporting which worked is both simpler and truer than reading a declaration that could be out
/// of step with the code beneath it.
fn rehearsal_openings() -> Vec<(&'static str, Where)> {
    vec![
        ("point", Where::After(1200)),
        ("span", Where::Span { from: 1200, to: 1260 }),
        ("whole", Where::Whole),
        ("enzymes", Where::Enzymes { names: ["EcoRI".into(), "HindIII".into()], arc: None, keep_sites: true }),
    ]
}

fn check_method(_: &Session, args: &Args) -> Result<Value, Failure> {
    let text = args.str("method_text")?;
    let method = match compile("method.rn", &text) {
        Ok(m) => m,
        Err(e) => return Ok(json!({ "compiles": false, "problem": e.to_string(), "line": e.line })),
    };
    let parent = rehearsal_parent();
    // Something small enough for a method that carries its change on a tail, and large enough to
    // be a real piece for one that synthesises it: tried both ways, and one should work.
    let tries: [(&str, usize); 2] = [("a short change", 9), ("a cassette", 400)];
    let mut attempts = Vec::new();
    let mut worked = Vec::new();
    for (opening, at) in rehearsal_openings() {
        for (what, bp) in tries {
            // An insert that ends in T, because a method may need a base of a given identity and
            // refusing for want of one would look like a method that does not work.
            // Reversed parent bases, so they are real DNA, with the recognition sites scrubbed
            // out and ending in T: a method may need a base of a given identity, and refusing for
            // want of one would look like a method that does not work.
            let mut bases: String = parent.sequence.chars().rev().take(bp).collect();
            loop {
                let found = ["GGTCTC", "CGTCTC", "GAATTC", "AAGCTT"].iter().filter_map(|s| bases.find(s)).min();
                let Some(i) = found else { break };
                let swap = if bases.as_bytes().get(i) == Some(&b'A') { "C" } else { "A" };
                bases.replace_range(i..i + 1, swap);
            }
            bases.replace_range(bp - 1..bp, "T");
            let out = plan(&parent, &at, &[Insert { name: what.to_string(), bases }], &method);
            let ok = out.planned() && out.check.sound();
            if ok {
                worked.push(format!("{opening}, {what}"));
            }
            attempts.push(json!({
                "opening": opening,
                "tried": what,
                "bases": bp,
                "planned": out.planned(),
                "makes": out.child.as_ref().map(|c| c.sequence.len()),
                "every_piece_is_in_the_product": out.check.pieces_present,
                "rebuilds_into_the_plasmid_it_claims": out.check.rebuilt_matches,
                "second_engine": match &out.check.second_engine {
                    None => Value::Null,
                    Some(Ok(())) => json!("agreed"),
                    Some(Err(why)) => json!(why),
                },
                "refused": out.refusals.iter().map(|r| &r.says).collect::<Vec<_>>(),
                "note": out.check.rebuild_note,
                "warnings": out.warnings,
            }));
        }
    }
    Ok(json!({
        "compiles": true,
        "method": method.name,
        "reads_as": summary(&method),
        "works": !worked.is_empty(),
        "works_for": worked,
        "attempts": attempts,
        // A method is code, so there is no longer any such thing as a clause Bios does not act on:
        // everything a method says, it does. That whole failure mode — a file stating a rule and
        // being answered with silence — went away with the schema.
        "verdict": if worked.is_empty() {
            "this method compiled but planned nothing that rebuilt; see each attempt's refusal".to_string()
        } else {
            format!("this method planned and rebuilt for: {}", worked.join("; "))
        },
    }))
}

// ── PLANNING ─────────────────────────────────────────────────────────────────────────────────

fn chosen_method(args: &Args) -> Result<Method, Failure> {
    match args.opt_str("method_text")? {
        Some(text) => read("method.rn", &text),
        None => match args.opt_str("method")? {
            Some(name) => read(&name, builtin_method(&name).ok_or_else(|| Failure(unknown(&name)))?),
            None => {
                let known: Vec<&str> = builtin_methods().iter().map(|(n, _)| *n).collect();
                fail(format!("say which method to plan by: `method` is one of {}, or `method_text` is a method file's own text", known.join(", ")))
            }
        },
    }
}

fn opening_from(args: &Args) -> Result<Where, Failure> {
    let enzymes = args.strings("enzymes");
    let (start, end, after) = (args.opt_int("replace_start")?, args.opt_int("replace_end")?, args.opt_int("insert_after")?);
    match (enzymes.len(), start, end, after) {
        (2, None, None, None) => {
            let arc = match args.opt_str("arc")?.as_deref() {
                None | Some("between") => Some(OpeningArc::Between),
                Some("origin") => Some(OpeningArc::Origin),
                Some(other) => return fail(format!("arc is \"between\" or \"origin\", not \"{other}\"")),
            };
            let names = [enzymes.first().cloned().unwrap_or_default(), enzymes.get(1).cloned().unwrap_or_default()];
            Ok(Where::Enzymes { names, arc, keep_sites: true })
        }
        (0, Some(from), Some(to), None) => Ok(Where::Span { from, to }),
        (0, None, None, Some(after)) => Ok(Where::After(after)),
        (n, ..) if n > 0 && n != 2 => fail("enzymes takes exactly two different enzymes, each cutting the parent once"),
        _ => fail("say where the parent opens: two enzymes, replace_start with replace_end, or insert_after"),
    }
}

fn inserts_from(args: &Args) -> Result<Vec<Insert>, Failure> {
    let rows = args.objects("inserts");
    if rows.is_empty() {
        return fail("inserts is empty: there is nothing to put in");
    }
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let bases = row.get("sequence").and_then(Value::as_str).unwrap_or_default();
        if bases.trim().is_empty() {
            return fail(format!("insert {} has no sequence", i + 1));
        }
        let name = row.get("name").and_then(Value::as_str).unwrap_or("").trim();
        out.push(Insert { name: if name.is_empty() { format!("insert {}", i + 1) } else { name.to_string() }, bases: bases.to_string() });
    }
    Ok(out)
}

fn plan_cloning(session: &Session, args: &Args) -> Result<Value, Failure> {
    let method = chosen_method(args)?;
    let at = opening_from(args)?;
    let inserts = inserts_from(args)?;
    let listed = session.project().list()?;
    let row = refs::plasmid(&listed, &args.str("plasmid")?)?.clone();
    let parent = session.project().read(&row.id)?.construct;

    let out = plan(&parent, &at, &inserts, &method);
    Ok(report(&out, &parent.name))
}

fn report(out: &Plan, parent: &str) -> Value {
    let mut map = Map::new();
    map.insert("method".into(), json!(out.method));
    map.insert("parent".into(), json!(parent));
    map.insert("planned".into(), json!(out.planned()));
    if !out.refusals.is_empty() {
        map.insert(
            "refused".into(),
            json!(
                out.refusals
                    .iter()
                    .map(|r| json!({ "limit": r.limit, "measured": r.measured, "allowed": r.allowed, "says": r.says, "instead": r.instead }))
                    .collect::<Vec<_>>()
            ),
        );
    }
    if let Some(child) = &out.child {
        map.insert("makes".into(), json!({ "length": child.sequence.len(), "circular": child.circular, "features": child.features.len() }));
    }
    map.insert("to_order".into(), json!(order_rows(out)));
    map.insert("to_make".into(), json!(make_rows(out)));
    map.insert("to_combine".into(), json!(combine_rows(out)));
    map.insert("checked".into(), json!(check_row(out)));
    if !out.warnings.is_empty() {
        map.insert("warnings".into(), json!(out.warnings));
    }
    Value::Object(map)
}

/// What arrives in the post: the oligos, then the pieces a supplier makes.
fn order_rows(out: &Plan) -> Vec<Value> {
    let mut rows: Vec<Value> = out
        .oligos
        .iter()
        .map(|o| {
            json!({
                "kind": o.what,
                "name": o.name,
                "length": o.primer.length,
                "gc": o.primer.gc,
                "tm": o.primer.tm,
                "sequence": o.primer.sequence,
            })
        })
        .collect();
    rows.extend(out.to_order().iter().map(|p| {
        let strand = p.strand();
        json!({
            "kind": match &p.source { Source::Order { what, .. } => what.clone(), _ => String::new() },
            "name": p.name,
            "length": strand.len(),
            "left_arm": p.left.carry_bases.len(),
            "right_arm": p.right.carry_bases.len(),
            "sequence": strand,
        })
    }));
    rows
}

/// Pieces nobody sells you: the ones made by PCR before anything is assembled.
fn make_rows(out: &Plan) -> Vec<Value> {
    out.pieces
        .iter()
        .filter_map(|p| match &p.source {
            Source::Amplify { template, oligos, product_bp } => Some(json!({
                "piece": p.name,
                "by": "pcr",
                "template": template,
                "forward": out.oligos.get(oligos.0).map(|o| o.name.clone()),
                "reverse": out.oligos.get(oligos.1).map(|o| o.name.clone()),
                "length": product_bp,
            })),
            _ => None,
        })
        .collect()
}

/// What goes in which tube, and what the method's own rules had to say about it.
fn combine_rows(out: &Plan) -> Vec<Value> {
    out.reactions
        .iter()
        .map(|r| {
            json!({
                "step": r.step,
                "pieces": r.pieces.iter().filter_map(|i| out.pieces.get(*i)).map(|p: &Piece| p.name.clone()).collect::<Vec<_>>(),
                "seams": r.seams.iter().map(|s| json!({
                    "reads": s.reads,
                    "bp": s.reads.len(),
                    "tm": s.tm,
                    "unambiguous": s.unambiguous(),
                })).collect::<Vec<_>>(),
                "one_temperature": r.one_temperature.map(|t| json!({ "asked_for": t.asked_for, "settled_at": t.settled_at })),
                "enzymes": r.enzymes,
                "kinase": r.kinase,
            })
        })
        .collect()
}

fn check_row(out: &Plan) -> Value {
    json!({
        // The check that applies to every method there is, and the one to read first: a piece
        // whose own bases are not in the product was dropped or mangled, whatever the method says.
        "every_piece_is_in_the_product": out.check.pieces_present,
        "sound": out.check.sound(),
        "rebuilds_into_the_plasmid_it_claims": out.check.rebuilt_matches,
        "could_not_rebuild": out.check.rebuild_note,
        "second_engine": match &out.check.second_engine {
            None => Value::Null,
            Some(Ok(())) => json!("agreed"),
            Some(Err(why)) => json!(why),
        },
    })
}
