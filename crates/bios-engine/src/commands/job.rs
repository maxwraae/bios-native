//! A job folder: the inputs to a cloning job, and nothing else.
//!
//! ```text
//! <job>/
//!   method.rn          the method as code, or a `method` column naming a shipped one
//!   combinations.csv   name, parent, where, insert
//!   parents/  *.gb     ordinary constructs; they know nothing about the job
//!   inserts/  *.gb     ordinary constructs; no arms, no sites, no position
//! ```
//!
//! **The folder is the inputs. The children are computed.** Nothing is stored, so adding a
//! variant is dropping a file in and changing a line, and a job of a thousand is a table rather
//! than a thousand files. What a row could not be resolved against is reported as a column of
//! reasons, never as a row that quietly vanished.

use std::collections::HashMap;

use bios_core::build::{DesignPieces, order_across, order_tsv};
use bios_core::model::Construct;
use bios_core::plan::kernel::Source;
use bios_core::plan::rows::{Place, Row, Table, read_place, read_table};
use bios_core::plan::{Insert, Method, Plan, Where, builtin_method, compile, plan};
use bios_project::{ConstructId, FolderMeta, Listed};
use serde_json::{Map, Value, json};

use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, fail, refs};

const COMBINATIONS: &str = "combinations.csv";
const METHOD_FILE: &str = "method.rn";

const JOB: Param = Param { name: "job", kind: Kind::String, required: true, description: "The job folder, as list_jobs names it." };
const ONLY: Param = Param {
    name: "only",
    kind: Kind::Strings,
    required: false,
    description: "Plan only these rows, by the name in their `name` column. All of them by default.",
};
const SEQUENCES: Param = Param {
    name: "sequences",
    kind: Kind::Boolean,
    required: false,
    description: "Also give the bases of every piece, including the ones nobody buys, such as a backbone you amplify. Off by default: a job of a thousand children is megabytes of DNA, and what you order is already listed once each under `to_order`. Ask for it when you are drawing the pieces or checking a junction.",
};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "list_jobs",
        description: "Every job folder in the project. A job folder holds only inputs - a method, a table of combinations, and the parent and insert files it names - and the plasmids it describes are worked out when asked rather than stored. Returns each one's method, how many lines its table has, and whether they all read.",
        params: &[],
        effect: Effect::Read,
        run: Run::Call(list_jobs),
    },
    CommandSpec {
        name: "read_job",
        description: "One job folder in full: its method, the parent and place it was started with if it was given any, every line of its table as written, what each line resolved to, and - as its own list, with a reason each - every line that could not be resolved, because a parent is missing, or a named feature is absent from it, or is in it twice. Also every order already frozen from this job, and whether a parent has been edited since, which would mean the plasmid an order makes is no longer the one it describes.",
        params: &[JOB],
        effect: Effect::Read,
        run: Run::Call(read_job),
    },
    CommandSpec {
        name: "freeze_job",
        description: "Plan a job and write it down: a dated folder holding the order to place, the pieces to make yourself, what to combine with what, and every plasmid it will make as a real construct recorded as built from its parent. This is the moment a child stops being arithmetic and becomes a thing, and it is the only thing a job folder ever stores - because it is the moment money is about to be spent. The parents' fingerprints are kept with it, so that editing one afterwards shows up as a difference rather than quietly changing what was ordered.",
        params: &[
            JOB,
            ONLY,
            Param {
                name: "label",
                kind: Kind::String,
                required: false,
                description: "What to call this order. Defaults to today's date and the next number.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(freeze_job),
    },
    CommandSpec {
        name: "save_order_sheet",
        description: "Write what this job has to be ordered and done, as one .xlsx workbook outside the project: a tab for what to buy (numbered, with the bases), a tab for the pieces nobody sells you and the primers that make them, a tab for what goes in which tube, and a tab to fill in with what each piece came back at. It is the job as it stands now, planned fresh, so it can be saved before anything is frozen - the sheet you hand to a supplier or take to the bench. Freezing writes the same four sheets as csv files inside the order's own folder, which show_folder opens.",
        params: &[
            JOB,
            ONLY,
            Param {
                name: "file",
                kind: Kind::String,
                required: true,
                description: "Full path of the .xlsx to write, outside the project (~ allowed).",
            },
            Param { name: "overwrite", kind: Kind::Boolean, required: false, description: "Replace the file if it is already there. Default false." },
        ],
        effect: Effect::Read,
        run: Run::Call(save_order_sheet),
    },
    CommandSpec {
        name: "read_order",
        description: "What a frozen order says, and the amounts to work with at the bench: every reaction, the numbered pieces the child was ordered as, at what temperature, and - once arrived.csv in that folder says what each piece came back at in ng/ul - how many microlitres of each to pipette. The pieces are the contents of that one tube, which is not the same as the child's order: a vector you cut is in the tube though nobody bought it, and the primers that made a PCR product are not, though you did buy them. The amounts are equimolar, the same number of molecules of every piece, so a piece's mass follows its length; a piece nobody has measured yet still says what it must weigh. Fill arrived.csv in a spreadsheet or any editor: the numbering is the order's own, so the number on the sheet is the number on the tube.",
        params: &[
            JOB,
            Param { name: "order", kind: Kind::String, required: true, description: "The order folder, as read_job names it." },
            Param { name: "pmol_each", kind: Kind::Number, required: false, description: "Picomoles of every piece in a reaction (default 0.05)." },
        ],
        effect: Effect::Read,
        run: Run::Call(read_order),
    },
    CommandSpec {
        name: "create_build",
        description: "Start a build: a folder with an empty table of combinations in it. Nothing else is written, because a job folder holds only inputs - the table, and whatever method and files its lines name. What the build is started with - its method, and the plasmid it opens and where - is kept on the folder itself and used by every line that does not say otherwise, so adding what goes in is afterwards one name at a time. Add lines with add_build_line. A folder that already holds a table is left alone and said so.",
        params: &[
            Param {
                name: "folder",
                kind: Kind::String,
                required: true,
                description: "What to call it. A folder of this name is made in the project if there is none.",
            },
            Param {
                name: "method",
                kind: Kind::String,
                required: false,
                description: "The cloning method every line of this build uses unless its own line says otherwise (list_methods names them). Defaults to gibson.",
            },
            Param {
                name: "parent",
                kind: Kind::String,
                required: false,
                description: "The plasmid this build opens, for every line that does not name one of its own: its path, its name, or a pattern naming several (`backbones/*`). Checked now, so a parent that is not there is refused before the build exists.",
            },
            Param {
                name: "where",
                kind: Kind::String,
                required: false,
                description: "Where it opens, for every line that does not say: `EcoRI..HindIII` between two enzymes, `feature:MCS` at a feature, `1200|1201` at a point, `400..450` across a stretch that leaves. Needs parent, and is read in it now, so a place that does not read is refused before the build exists.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(create_build),
    },
    CommandSpec {
        name: "add_build_line",
        description: "Add one line to a build's table: a parent, where it opens, and what goes in. A build started with a parent and a place already has those, so a line into the same opening is only what goes in. The line is resolved against the project before anything is written, so a parent that is not there, a feature no parent carries, or a place that cannot be read is refused by name rather than written down to fail later. The plasmids are named where they live - nothing is copied into the build - and the child is named after what goes into what unless you say otherwise.",
        params: &[
            JOB,
            Param {
                name: "parent",
                kind: Kind::String,
                required: false,
                description: "The plasmid to open: its path, its name, or a pattern naming several (`backbones/*`). Defaults to the one the build was started with.",
            },
            Param {
                name: "where",
                kind: Kind::String,
                required: false,
                description: "Where it opens, as a person writes it: `EcoRI..HindIII` between two enzymes, `feature:MCS` at a feature, `1200|1201` at a point, `400..450` across a stretch that leaves. Defaults to where the build was started to open.",
            },
            Param {
                name: "insert",
                kind: Kind::String,
                required: true,
                description: "What goes in: a plasmid or sequence file, the bases themselves written out (`A`, `GGT`, `ACGTACGT` — which is how a point change or a codon swap is said), a pattern naming several (`inserts/*`), or any of those joined by `+` in the order they go round the ring.",
            },
            Param { name: "name", kind: Kind::String, required: false, description: "What to call the child. Defaults to `<insert>-into-<parent>`." },
            Param {
                name: "method",
                kind: Kind::String,
                required: false,
                description: "This line's method, where it differs from the rest of the build's.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(add_build_line),
    },
    CommandSpec {
        name: "add_build_lines",
        description: "Add many lines to a build's table at once: the same line add_build_line takes, a list of them, written in one go. EVERY LINE IS READ AGAINST THE PROJECT BEFORE ANY OF THEM IS WRITTEN, and if one will not read nothing is written at all, so a table somebody is about to spend money from never holds half of what was meant. Use this for changes that differ one by one - a swap at its own place carrying its own bases - which is what a library of hundreds is. A panel where the same thing goes into several plasmids, or several things into the same opening, needs no list at all: a `parent` or `insert` naming a folder and a star (`backbones/*`, `inserts/*`) is ONE line that makes a child per match, and both together make the whole cross product.",
        params: &[
            JOB,
            Param {
                name: "lines",
                kind: Kind::Objects,
                required: true,
                description: "The lines. Each is {\"insert\": …} and may also say \"parent\", \"where\", \"name\" or \"method\", exactly as add_build_line takes them; what the build was started with fills in whatever a line leaves out.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(add_build_lines),
    },
    CommandSpec {
        name: "remove_build_line",
        description: "Take one line out of a build's table, by the name of the child it makes. What a frozen order already wrote down is untouched: an order records what it was built from and stays true whatever the table does afterwards.",
        params: &[JOB, Param { name: "name", kind: Kind::String, required: true, description: "The child's name, as read_job lists it." }],
        effect: Effect::Write,
        run: Run::Call(remove_build_line),
    },
    CommandSpec {
        name: "change_build",
        description: "Change what a build opens, where it opens it, or the method it uses: the three things every line of it falls back on. The lines already in the table are left exactly as they are - each one says its own parent, place and method, so nothing already written moves under anybody - and what changes is what the lines added after this will use. A new parent or place is read against the project before it is kept, in the same words a line is refused in.",
        params: &[
            JOB,
            Param {
                name: "parent",
                kind: Kind::String,
                required: false,
                description: "The plasmid this build opens from now on: its path, its name, or a pattern naming several.",
            },
            Param { name: "where", kind: Kind::String, required: false, description: "Where it opens from now on, as a person writes it." },
            Param { name: "method", kind: Kind::String, required: false, description: "The method its later lines use (list_methods names them)." },
        ],
        effect: Effect::Write,
        run: Run::Call(change_build),
    },
    CommandSpec {
        name: "plan_job",
        description: "Plan every line of a job folder: each plasmid it would make, and one order across the whole job with each distinct oligo and piece listed once, numbered. Nothing is saved. A line that a method refuses keeps its place in the answer with the refusal against it, so a job of a hundred is not sunk by one. Each child also says what it is made of: its pieces in the order they go round it, each named as the order numbers it, with where it lands on the child and how much of it does — which is not always what you order, since some methods take the ends off in the tube. Its junctions say where they land too, so what two pieces share can be read off the plasmid they make.",
        params: &[JOB, ONLY, SEQUENCES],
        effect: Effect::Read,
        run: Run::Call(plan_job),
    },
];

// ── STARTING A BUILD ─────────────────────────────────────────────────────────────────────────

/// The columns a build's table is written with. A table a person wrote may have others and they
/// are kept; these are the ones Bios writes when it makes one.
const COLUMNS: [&str; 5] = ["name", "parent", "where", "insert", "method"];

fn create_build(session: &Session, args: &Args) -> Result<Value, Failure> {
    let folder = args.str("folder")?.trim().to_string();
    if folder.is_empty() {
        return fail("give the build a name".to_string());
    }
    let method = args.opt_str("method")?.unwrap_or_else(|| "gibson".to_string());
    if builtin_method(&method).is_none() && session.project().input_file(&folder, METHOD_FILE)?.is_none() {
        return fail(format!(
            "there is no method called {method:?}, and {folder}/{METHOD_FILE} does not exist. list_methods names the ones there are."
        ));
    }
    let parent = args.opt_str("parent")?.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    let place = args.opt_str("where")?.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    match (&parent, &place) {
        (None, Some(said)) => return fail(format!("{said:?} is where to open, but nothing says what to open. Give the build a parent too.")),
        (Some(parent), place) => check_started(session, &folder, parent, place.as_deref())?,
        (None, None) => {}
    }
    if session.project().input_file(&folder, COMBINATIONS)?.is_some() {
        return fail(format!("{folder} already holds a {COMBINATIONS}, so it is already a build"));
    }
    let project = session.project();
    project.create_folder(&folder)?;
    project.write_input_file(&folder, COMBINATIONS, &format!("{}\n", COLUMNS.join(",")))?;
    // What it was started with, for the lines it has not got yet. The table still wins.
    let mut data = Map::new();
    data.insert("method".to_string(), json!(method));
    if let Some(parent) = &parent {
        data.insert("parent".to_string(), json!(parent));
    }
    if let Some(place) = &place {
        data.insert("where".to_string(), json!(place));
    }
    project.write_folder_meta(&folder, &FolderMeta::new("job", data))?;
    Ok(json!({ "job": folder, "method": method, "parent": parent, "where": place, "lines": 0, "table": format!("{folder}/{COMBINATIONS}") }))
}

/// What a build is started with, read the way a line is read.
///
/// A parent that is not there, or a place that does not read in it, is the same mistake whether
/// it is written on a line or on the folder, and it costs the same money either way. So it is
/// refused here, in the words a line would be refused in, before the build exists at all — rather
/// than sitting on the folder until the first line picks it up and fails carrying it.
fn check_started(session: &Session, folder: &str, parent: &str, place: Option<&str>) -> Result<(), Failure> {
    let listed = session.project().list()?;
    let parents = within(folder, parent).iter().map(|c| match_listed(c, &listed)).find(|found| !found.is_empty()).unwrap_or_default();
    if parents.is_empty() {
        return fail(format!("no parent matches {parent:?}"));
    }
    let Some(said) = place else {
        return Ok(());
    };
    let read = read_place(said, 1).map_err(|e| Failure(e.message))?;
    // Base 1200 is a different place in every plasmid, so a build opening many may not use one.
    if parents.len() > 1 && !read.travels() {
        return fail(format!(
            "{parent:?} matches {} parents, and {said:?} is a position, which means somewhere different in each. Name a feature or an enzyme pair instead",
            parents.len()
        ));
    }
    for found in &parents {
        let construct = session.project().read(&found.id)?.construct;
        if let Err(why) = place_in(&read, &construct) {
            return fail(why);
        }
    }
    Ok(())
}

/// What one line was given, before the build's own record fills in whatever it leaves out.
struct Given {
    parent: Option<String>,
    place: Option<String>,
    insert: String,
    name: Option<String>,
    method: Option<String>,
}

impl Given {
    fn from_map(line: &Map<String, Value>) -> Result<Given, Failure> {
        let said = |key: &str| -> Option<String> { line.get(key).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) };
        let Some(insert) = said("insert") else {
            return fail("every line says what goes in: give it an \"insert\"".to_string());
        };
        Ok(Given { parent: said("parent"), place: said("where"), insert, name: said("name"), method: said("method") })
    }
}

/// A cell naming a list rather than one thing, on either side of a line.
fn fans_out(cell: &str) -> bool {
    cell.split('+').any(|part| part.trim().ends_with('*'))
}

/// The lines a build is about to get, turned into rows and read against the project before a
/// single one of them is written.
///
/// ALL OF THEM OR NONE, for the reason one line is resolved before it is written: a table is what
/// somebody then spends money from, and half a panel written down is worse than none at all —
/// the names look complete, and the ones that are missing are the ones nobody notices.
fn prepared(session: &Session, job: &Job, folder: &str, given: &[Given]) -> Result<Vec<Row>, Failure> {
    let mut rows: Vec<Row> = Vec::new();
    let mut taken: Vec<String> = job.table.rows.iter().filter_map(|r| job.table.cell(r, "name").map(str::to_string)).collect();
    let start = job.table.rows.last().map_or(2, |r| r.line + 1);
    for (nth, line) in given.iter().enumerate() {
        let at = |what: String| -> Failure { Failure(if given.len() == 1 { what } else { format!("line {} of {}: {what}", nth + 1, given.len()) }) };
        let Some(parent) = line.parent.clone().or_else(|| folder_started(session, folder, "parent")) else {
            return Err(at("say which plasmid this opens: the build was not started with one".to_string()));
        };
        let Some(place) = line.place.clone().or_else(|| folder_started(session, folder, "where")) else {
            return Err(at(format!("say where {parent:?} opens: the build was not started with a place")));
        };
        // EVERY LINE BIOS WRITES NAMES ITS OWN METHOD, as the tables people write do: this line's
        // own, else whatever the rest of the table uses, else what the build was started with.
        let method = line
            .method
            .clone()
            .or_else(|| job.table.rows.iter().find_map(|r| job.table.cell(r, "method").map(str::to_string)))
            .or_else(|| folder_method(session, folder))
            .unwrap_or_else(|| job.method.name.clone());
        // A LINE THAT FANS OUT IS LEFT UNNAMED, because its children are named one by one after
        // what goes into what. Naming it `*-into-pUC19` would be a name for a child that is never
        // made, and it is `resolve` that would then have to refuse the whole line.
        let spreads = fans_out(&line.insert) || fans_out(&parent);
        let name = match (&line.name, spreads) {
            (Some(name), _) => name.clone(),
            (None, true) => String::new(),
            (None, false) => format!("{}-into-{}", leaf(&line.insert), leaf(&parent)),
        };
        if !name.is_empty() {
            if taken.iter().any(|t| t == &name) {
                return Err(at(format!(
                    "this build already makes something called {name:?}. Give the line a name of its own, or remove that one first."
                )));
            }
            taken.push(name.clone());
        }
        rows.push(Row {
            line: start + nth,
            cells: COLUMNS
                .iter()
                .map(|column| match *column {
                    "name" => name.clone(),
                    "parent" => parent.clone(),
                    "where" => place.clone(),
                    "insert" => line.insert.clone(),
                    _ => method.clone(),
                })
                .collect(),
        });
    }
    Ok(rows)
}

/// A cell of a row Bios has just built. These are always in `COLUMNS` order, whatever order the
/// file's own columns are in, so they must not be read through the table's headers.
fn mine<'a>(row: &'a Row, column: &str) -> &'a str {
    COLUMNS.iter().position(|c| *c == column).and_then(|i| row.cells.get(i)).map(String::as_str).unwrap_or_default()
}

/// Every child the new rows would make, refusing as a whole if any one of them will not read.
fn reads(session: &Session, job: &Job, rows: &[Row]) -> Result<Vec<Resolved>, Failure> {
    let mut table = job.table.clone();
    table.headers = COLUMNS.iter().map(|c| (*c).to_string()).collect();
    table.rows = rows.to_vec();
    let held = Held::read(session)?;
    let trial = Job { folder: job.folder.clone(), method: job.method.clone(), method_from: job.method_from.clone(), table };
    let (made, skipped) = resolve_all(&trial, &held);
    if let Some(no) = skipped.first() {
        let which = if rows.len() == 1 { String::new() } else { format!(" (line {} of {})", no.line.saturating_sub(rows[0].line) + 1, rows.len()) };
        return fail(format!("that line would not read{which}: {}", no.why));
    }
    Ok(made)
}

/// The table with every new line appended, written the way the file is already written.
fn appended(text: &str, job: &Job, rows: &[Row]) -> String {
    let mut out = text.to_string();
    for row in rows {
        let said = mine(row, "method");
        let method = if said.is_empty() { job.method.name.clone() } else { said.to_string() };
        out = append_line(&out, &job.table, row, &method);
    }
    out
}

fn add_build_lines(session: &Session, args: &Args) -> Result<Value, Failure> {
    let given = args.str("job")?;
    let lines = args.objects("lines");
    if lines.is_empty() {
        return fail("give the build some lines to add".to_string());
    }
    let job = open_job(session, &given)?;
    let folder = folder_arg(&given).to_string();
    let rows = prepared(session, &job, &folder, &lines.iter().map(Given::from_map).collect::<Result<Vec<_>, _>>()?)?;
    let made = reads(session, &job, &rows)?;

    let text = session.project().input_file(&folder, COMBINATIONS)?.unwrap_or_default();
    session.project().write_input_file(&folder, COMBINATIONS, &appended(&text, &job, &rows))?;
    // A PANEL OF HUNDREDS IS NOT A LIST TO READ BACK. The count is the answer; read_job names
    // every child for anybody who wants them.
    const SHOWN: usize = 20;
    let names: Vec<String> = made.iter().take(SHOWN).map(|r| r.name.clone()).collect();
    Ok(json!({
        "job": job.folder,
        "added": rows.len(),
        "makes": made.len(),
        "names": names,
        "more": made.len().saturating_sub(names.len()),
    }))
}

fn add_build_line(session: &Session, args: &Args) -> Result<Value, Failure> {
    let given = args.str("job")?;
    let insert = args.str("insert")?.trim().to_string();
    let job = open_job(session, &given)?;
    let folder = folder_arg(&given).to_string();
    // A BUILD STARTED WITH A PARENT AND A PLACE ALREADY SAYS BOTH, so a second thing into the
    // same opening is only what goes in — which is how a panel of variants is actually written.
    // Neither is ever guessed: a build started with neither, on a line that gives neither, is
    // refused rather than opened somewhere nobody chose.
    let said_name = args.opt_str("name")?.map(|n| n.trim().to_string());
    if said_name.as_deref() == Some("") {
        return fail("a child needs a name".to_string());
    }
    let one = Given {
        parent: args.opt_str("parent")?.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
        place: args.opt_str("where")?.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
        insert: insert.clone(),
        name: said_name,
        method: args.opt_str("method")?,
    };
    // WRITTEN ONLY IF IT READS, which is `prepared` and `reads` — the same two steps a hundred
    // lines go through, so one line and a panel are refused in the same words.
    let rows = prepared(session, &job, &folder, std::slice::from_ref(&one))?;
    let made = reads(session, &job, &rows)?;

    let text = session.project().input_file(&folder, COMBINATIONS)?.unwrap_or_default();
    session.project().write_input_file(&folder, COMBINATIONS, &appended(&text, &job, &rows))?;
    let row = &rows[0];
    Ok(json!({
        "job": job.folder,
        "name": mine(row, "name"),
        "makes": made.len(),
        "parents": made.iter().map(|r| r.parent.name.clone()).collect::<Vec<_>>(),
        "where": mine(row, "where"),
        "insert": insert,
    }))
}

fn remove_build_line(session: &Session, args: &Args) -> Result<Value, Failure> {
    let given = args.str("job")?;
    let name = args.str("name")?.trim().to_string();
    let job = open_job(session, &given)?;
    let folder = folder_arg(&given).to_string();
    let Some(row) = job.table.rows.iter().find(|r| job.table.cell(r, "name") == Some(name.as_str())) else {
        let names: Vec<&str> = job.table.rows.iter().filter_map(|r| job.table.cell(r, "name")).collect();
        return fail(format!(
            "{} makes nothing called {name:?}. It makes: {}",
            job.folder,
            if names.is_empty() { "nothing".into() } else { names.join(", ") }
        ));
    };
    let gone = row.line;
    let text = session.project().input_file(&folder, COMBINATIONS)?.unwrap_or_default();
    let kept: Vec<&str> = text.split('\n').enumerate().filter(|(i, _)| i + 1 != gone).map(|(_, l)| l).collect();
    session.project().write_input_file(&folder, COMBINATIONS, &kept.join("\n"))?;
    Ok(json!({ "job": job.folder, "removed": name, "lines": job.table.rows.len() - 1 }))
}

/// What a build falls back on, changed after it was started.
///
/// AN OPENING IS NOT A DECISION MADE ONCE. You start a build from the plasmid in front, look at
/// the map, and move the cut. What is already in the table does not move with it: every line
/// carries its own parent, place and method, written out when it was added, so a change here
/// cannot quietly rewrite something already run, frozen or ordered. It is what the next line uses.
fn change_build(session: &Session, args: &Args) -> Result<Value, Failure> {
    let given = args.str("job")?;
    let job = open_job(session, &given)?;
    let folder = folder_arg(&given).to_string();
    let said = |key: &str| -> Result<Option<String>, Failure> { Ok(args.opt_str(key)?.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())) };
    let (parent, place, method) = (said("parent")?, said("where")?, said("method")?);
    if parent.is_none() && place.is_none() && method.is_none() {
        return fail("say what to change: a parent, a where, or a method".to_string());
    }
    if let Some(method) = &method
        && builtin_method(method).is_none()
        && session.project().input_file(&folder, METHOD_FILE)?.is_none()
    {
        return fail(format!(
            "there is no method called {method:?}, and {folder}/{METHOD_FILE} does not exist. list_methods names the ones there are."
        ));
    }
    // The pair as it will stand afterwards, read together: moving the place alone still has to
    // read in the parent the build already has.
    let next_parent = parent.clone().or_else(|| folder_started(session, &folder, "parent"));
    let next_place = place.clone().or_else(|| folder_started(session, &folder, "where"));
    if parent.is_some() || place.is_some() {
        match &next_parent {
            Some(parent) => check_started(session, &folder, parent, next_place.as_deref())?,
            None => return fail("say which plasmid this build opens: it has none for that place to be in".to_string()),
        }
    }
    let mut meta = match session.project().folder_meta(&folder)? {
        Some(meta) if meta.kind == "job" => meta,
        Some(meta) => return fail(format!("{} is a {} folder, not a build", job.folder, meta.kind)),
        // A table somebody wrote by hand has no record until something needs one.
        None => FolderMeta::new("job", Map::new()),
    };
    for (key, value) in [("parent", &next_parent), ("where", &next_place), ("method", &method)] {
        if let Some(value) = value {
            meta.set(key, json!(value));
        }
    }
    session.project().write_folder_meta(&folder, &meta)?;
    Ok(json!({
        "job": job.folder,
        "parent": next_parent,
        "where": next_place,
        "method": meta.get("method").as_str(),
        "lines": job.table.rows.len(),
    }))
}

/// The table with one line added, written the way the file is already written: its own columns
/// and its own delimiter, so a table somebody wrote by hand comes back as they left it.
fn append_line(text: &str, table: &Table, line: &Row, method: &str) -> String {
    let delimiter = if table.headers.len() > 1 && text.lines().next().is_some_and(|l| l.contains('\t') && !l.contains(',')) { '\t' } else { ',' };
    let by_name = |column: &str| -> String {
        let i = COLUMNS.iter().position(|c| c.eq_ignore_ascii_case(column));
        match i.and_then(|i| line.cells.get(i)) {
            Some(cell) => cell.clone(),
            // A column this table has and Bios does not write - somebody's own note - is left
            // empty rather than filled with a guess.
            None => String::new(),
        }
    };
    let mut out = text.to_string();
    if out.is_empty() {
        out = format!("{}\n", COLUMNS.join(&delimiter.to_string()));
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let cells: Vec<String> = table.headers.iter().map(|h| quoted(&by_name(h), delimiter)).collect();
    let cells = if cells.is_empty() {
        COLUMNS.iter().map(|c| quoted(&if *c == "method" { method.to_string() } else { by_name(c) }, delimiter)).collect::<Vec<_>>()
    } else {
        cells
    };
    out.push_str(&cells.join(&delimiter.to_string()));
    out.push('\n');
    out
}

/// A cell as the table reader will read it back: quoted when it holds the delimiter or a quote.
fn quoted(cell: &str, delimiter: char) -> String {
    if cell.contains(delimiter) || cell.contains('"') || cell.contains('\n') {
        return format!("\"{}\"", cell.replace('"', "\"\""));
    }
    cell.to_string()
}

/// The last part of a path, which is what a person calls a plasmid.
fn leaf(cell: &str) -> &str {
    // Several inserts joined by `+` are named after the first of them, and the name says how many.
    let first = cell.split('+').next().unwrap_or(cell);
    first.rsplit('/').next().unwrap_or(first)
}

// ── FINDING A JOB ────────────────────────────────────────────────────────────────────────────

/// A folder is a job when it holds a table of combinations. Nothing else marks it, and nothing
/// needs to: the table IS the job.
fn job_folders(session: &Session) -> Result<Vec<String>, Failure> {
    let project = session.project();
    let mut out = Vec::new();
    // The project's own root counts: the commonest job is a project that IS one job, with its
    // parents and inserts in two folders beside the table.
    if project.input_file("", COMBINATIONS)?.is_some() {
        out.push(ROOT.to_string());
    }
    for folder in project.folders()? {
        let name = refs::slashed(&folder);
        if project.input_file(&name, COMBINATIONS)?.is_some() {
            out.push(name);
        }
    }
    Ok(out)
}

/// What a person writes for "the project itself".
const ROOT: &str = ".";

/// What a build folder's own record says it was started with, if anything.
fn folder_method(session: &Session, folder: &str) -> Option<String> {
    folder_started(session, folder, "method")
}

/// What the build was started with, off the folder's own record: its method, the plasmid it
/// opens, or where it opens. These are the inputs an empty table has no line to carry, and a
/// line that names its own always wins over them.
fn folder_started(session: &Session, folder: &str, key: &str) -> Option<String> {
    let meta = session.project().folder_meta(folder).ok().flatten()?;
    (meta.kind == "job").then(|| meta.get(key).as_str().map(str::to_string)).flatten()
}

fn folder_arg(given: &str) -> &str {
    if given.trim() == ROOT { "" } else { given.trim() }
}

struct Job {
    folder: String,
    method: Method,
    method_from: String,
    table: Table,
}

fn open_job(session: &Session, given: &str) -> Result<Job, Failure> {
    let folder = folder_arg(given);
    let project = session.project();
    let Some(text) = project.input_file(folder, COMBINATIONS)? else {
        let known = job_folders(session)?;
        return fail(format!(
            "\"{folder}\" holds no {COMBINATIONS}, so it is not a job folder. Job folders: {}",
            if known.is_empty() { "none".into() } else { known.join(", ") }
        ));
    };
    let table = read_table(&text).map_err(|e| Failure(format!("{folder}/{COMBINATIONS}: {e}")))?;
    let (method, method_from) = job_method(session, folder, &table)?;
    Ok(Job { folder: if folder.is_empty() { ROOT.to_string() } else { folder.to_string() }, method, method_from, table })
}

/// The method is the folder's own file if it has one, then whatever its table names, and
/// failing both what the folder was made with.
///
/// THE LAST OF THOSE IS FOR A BUILD WITH NO LINES. A method is a column of the table, so an empty
/// table names none, and a build you have just started would be unopenable until its first line
/// existed. `create_build` writes the chosen method into the folder's own record, and a line that
/// names one still wins.
fn job_method(session: &Session, folder: &str, table: &Table) -> Result<(Method, String), Failure> {
    if let Some(text) = session.project().input_file(folder, METHOD_FILE)? {
        let method = compile(METHOD_FILE, &text).map_err(|e| Failure(format!("{folder}/{METHOD_FILE}: {e}")))?;
        return Ok((method, METHOD_FILE.to_string()));
    }
    let named = table
        .rows
        .iter()
        .find_map(|r| table.cell(r, "method").map(str::to_string))
        .or_else(|| folder_method(session, folder).filter(|_| table.rows.is_empty()));
    match named {
        Some(name) => {
            let text = builtin_method(&name)
                .ok_or_else(|| Failure(format!("{folder}/{COMBINATIONS} names a method called \"{name}\", and there is no such method")))?;
            let method = compile(&name, text).map_err(|e| Failure(e.to_string()))?;
            let from = if table.rows.is_empty() {
                format!("what this build was started with (\"{name}\"), until a line says otherwise")
            } else {
                format!("the table's method column (\"{name}\")")
            };
            Ok((method, from))
        }
        None => fail(format!("{folder} says nothing about a method: put a {METHOD_FILE} in it, or give its table a `method` column")),
    }
}

// ── RESOLVING ONE LINE ───────────────────────────────────────────────────────────────────────

/// Every construct in the project, read once.
///
/// A table resolves against the same handful of parents and inserts over and over, and
/// `Project::read` walks the whole project folder to find each one — so a three-line job cost
/// eight walks of the folder, and the count grew with the size of the PROJECT rather than with
/// the size of the job. Listing had already walked it once and held every construct in its hands,
/// then threw them away. This keeps them.
///
/// Held by value because a job plans against constructs it is not editing: nothing here is ever
/// written, and a stale copy is impossible because the whole thing is read at the top of one
/// command and dropped at the end of it.
struct Held {
    listed: Vec<Listed>,
    read: Vec<(ConstructId, Construct)>,
}

impl Held {
    fn read(session: &Session) -> Result<Held, bios_project::Error> {
        let all = session.project().list_with_constructs()?;
        let listed = all.iter().map(|(l, _)| l.clone()).collect();
        let read = all.into_iter().map(|(l, c)| (l.id, c)).collect();
        Ok(Held { listed, read })
    }

    /// What a construct the listing found holds. A linear scan, because the walk it replaces
    /// costs a syscall per file and this costs a pointer comparison per construct.
    fn get(&self, id: &ConstructId) -> Option<&Construct> {
        self.read.iter().find(|(held, _)| held == id).map(|(_, c)| c)
    }
}

/// One line of the table, worked out against the project — or the reason it could not be.
struct Resolved {
    line: usize,
    name: String,
    parent: Listed,
    at: Where,
    /// The `where` cell as the person wrote it (`EcoRI..HindIII`, `feature:MCS`, `1200|1201`).
    /// What a reader is shown, because the resolved [`Where`] has no spelling of its own and the
    /// cell is already the truth: it is what the table says and what they would edit.
    said: String,
    inserts: Vec<Insert>,
    /// This line's own `method` cell, where it has one. The build's method is used when it has
    /// none; a line that names one is planned BY that one.
    method: Option<String>,
}

struct Skipped {
    line: usize,
    name: String,
    why: String,
}

/// One line against the project. A line can fail as a whole, and — once it names more than one
/// parent — each parent can fail on its own. A parent that has not got the feature the line names
/// drops out WITH ITS REASON and leaves the rest of the line standing; losing the other nine
/// hundred because of it would be the wrong answer at any scale.
fn resolve(job: &Job, row: &Row, held: &Held) -> (Vec<Resolved>, Vec<Skipped>) {
    let name = job.table.cell(row, "name").unwrap_or("").to_string();
    let fail_row = |why: String| (Vec::new(), vec![Skipped { line: row.line, name: name.clone(), why }]);

    let (Some(parent_cell), Some(where_cell), Some(insert_cell)) =
        (job.table.cell(row, "parent"), job.table.cell(row, "where"), job.table.cell(row, "insert"))
    else {
        return fail_row("a line needs a parent, a where and an insert".into());
    };
    let place = match read_place(where_cell, row.line) {
        Ok(p) => p,
        Err(e) => return fail_row(e.message),
    };

    let parents = within(&job.folder, parent_cell).iter().map(|c| match_listed(c, &held.listed)).find(|found| !found.is_empty()).unwrap_or_default();
    if parents.is_empty() {
        return fail_row(format!("no parent matches {parent_cell:?}"));
    }
    // Base 1200 is a different place in every plasmid, so a line naming many may not use one.
    if parents.len() > 1 && !place.travels() {
        return fail_row(format!(
            "{parent_cell:?} matches {} parents, and {where_cell:?} is a position, which means somewhere different in each. Name a feature or an enzyme pair instead",
            parents.len()
        ));
    }
    let sets = match insert_sets(&job.folder, insert_cell, held) {
        Ok(sets) => sets,
        Err(why) => return fail_row(why),
    };
    // ONE NAME CANNOT NAME TWENTY CHILDREN. A line that fans out is named after what goes into
    // what, which is different for every child it makes; a `name` cell would hand all of them the
    // same name, and freezing would then write several plasmids each claiming to be that one.
    if parents.len() * sets.len() > 1 && !matches!(name.as_str(), "" | "*") {
        return fail_row(format!(
            "this line makes {} children and {name:?} names one of them. Leave the name empty and each is named after what goes into what.",
            parents.len() * sets.len()
        ));
    }

    let (mut made, mut skipped) = (Vec::new(), Vec::new());
    for parent in parents {
        let Some(construct) = held.get(&parent.id).cloned() else {
            let why = format!("\"{}\" is in the project's listing but could not be read", parent.name);
            skipped.push(Skipped { line: row.line, name: child_name(&name, &parent, insert_cell), why });
            continue;
        };
        // THE PLACE IS THE PARENT'S, NOT THE INSERT'S, so it is read once per parent however many
        // things the line puts there.
        let at = match place_in(&place, &construct) {
            Ok(at) => at,
            Err(why) => {
                skipped.push(Skipped { line: row.line, name: child_name(&name, &parent, insert_cell), why });
                continue;
            }
        };
        for (said, inserts) in &sets {
            made.push(Resolved {
                line: row.line,
                name: child_name(&name, &parent, said),
                parent: parent.clone(),
                at: at.clone(),
                said: where_cell.to_string(),
                inserts: inserts.clone(),
                method: job.table.cell(row, "method").map(str::trim).filter(|m| !m.is_empty()).map(str::to_string),
            });
        }
    }
    (made, skipped)
}

fn child_name(given: &str, parent: &Listed, insert: &str) -> String {
    match given {
        "" | "*" => format!("{}_{}", parent.name, insert.replace(['/', ' '], "_")),
        name => name.to_string(),
    }
}

/// A reference in a table is written as the person sees it: relative to the job's own folder.
///
/// A job at the project root made this invisible — `parents/backbone` happens to be the full path
/// there — so a job in a folder of its own could not find its own parents. The folder is tried
/// first and the project root second, because a name that means something inside the job should
/// never be captured by a like-named construct elsewhere in the project.
fn within(folder: &str, cell: &str) -> Vec<String> {
    if folder.is_empty() { vec![cell.to_string()] } else { vec![format!("{folder}/{cell}"), cell.to_string()] }
}

/// Every set of inserts one insert cell names.
///
/// A cell is ONE set — `gfp`, or `gfp+linker` in the order they go round the ring — unless one of
/// its parts is a pattern, and then the LINE FANS OUT: `inserts/*` is a child per insert in that
/// folder, which is how a panel of variants is written as a single line instead of one line per
/// variant. With a parent pattern beside it, `backbones/* · inserts/*` is the whole cross product
/// in one line.
///
/// ONLY ONE PART MAY BE A PATTERN. Two lists in one cell could mean the cross product or a zip of
/// the two, which are different numbers of children, and a table about to be spent from may not
/// mean two things at once.
fn insert_sets(folder: &str, cell: &str, held: &Held) -> Result<Vec<(String, Vec<Insert>)>, String> {
    let parts: Vec<&str> = cell.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err("the insert cell is empty".to_string());
    }
    let stars: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| p.ends_with('*')).map(|(i, _)| i).collect();
    if stars.len() > 1 {
        return Err(format!("{cell:?} names {} lists of inserts, and a line fans out over one. Give each list a line of its own.", stars.len()));
    }
    let Some(star) = stars.first().copied() else {
        return read_within(folder, cell, held).map(|set| vec![(cell.to_string(), set)]);
    };
    let found = within(folder, parts[star]).iter().map(|c| match_listed(c, &held.listed)).find(|m| !m.is_empty()).unwrap_or_default();
    if found.is_empty() {
        return Err(format!("no insert matches {:?}", parts[star]));
    }
    let mut out = Vec::new();
    for one in found {
        let mut named: Vec<String> = parts.iter().map(|p| (*p).to_string()).collect();
        // Written the way a person writes a reference, which is also the way a child gets named:
        // the full path carries `.gb`, and a child called `backbone_inserts_short.gb` is named
        // after a FILE rather than after what went into it.
        named[star] = refs::label(&one.path);
        let said = named.join("+");
        let set = read_within(folder, &said, held)?;
        out.push((said, set));
    }
    Ok(out)
}

/// An insert cell read the way a person wrote it: against the job's own folder first, the project
/// root second, exactly as a parent cell is found.
fn read_within(folder: &str, cell: &str, held: &Held) -> Result<Vec<Insert>, String> {
    within(folder, cell).iter().map(|c| read_inserts(c, held)).find(|r| r.is_ok()).unwrap_or_else(|| read_inserts(cell, held))
}

/// A plain name, or a folder and a star for every construct in it. Parents and inserts are found
/// the same way, because a pattern means the same thing on either side of a line.
fn match_listed(cell: &str, listed: &[Listed]) -> Vec<Listed> {
    if let Some(prefix) = cell.strip_suffix('*') {
        let prefix = prefix.trim_end_matches('/');
        return listed
            .iter()
            .filter(|l| {
                let path = refs::slashed(&l.path);
                prefix.is_empty() || path.starts_with(&format!("{prefix}/"))
            })
            .cloned()
            .collect();
    }
    refs::plasmid(listed, cell).ok().cloned().into_iter().collect()
}

/// An insert cell is a construct's name, or bases written out, or several of either joined by +.
fn read_inserts(cell: &str, held: &Held) -> Result<Vec<Insert>, String> {
    let mut out = Vec::new();
    for part in cell.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let dna = part.bytes().all(|b| b"ACGTUacgtu".contains(&b));
        // Four bases or more is DNA without asking, because no plasmid in a project is called
        // "ACGTACGT" and a lookup would only cost a refusal.
        if part.len() >= 4 && dna {
            out.push(written_out(part));
            continue;
        }
        match refs::plasmid(&held.listed, part) {
            Ok(row) => {
                let construct = held.get(&row.id).ok_or_else(|| format!("\"{}\" is in the project's listing but could not be read", row.name))?;
                out.push(Insert { name: row.name.clone(), bases: construct.sequence.clone() });
            }
            // A SHORT RUN OF BASES IS STILL DNA. One base to three is a point change or a codon —
            // the commonest change anybody makes — and a table could not say one at all: "A" was
            // looked up as a plasmid and refused for not being one, so five hundred single swaps
            // was a library Bios had no way to write down. The project's own names still win, so
            // a construct genuinely called "ATG" is that construct.
            Err(_) if dna => out.push(written_out(part)),
            Err(_) => return Err(format!("no insert called {part:?}")),
        }
    }
    if out.is_empty() { Err("the insert cell is empty".to_string()) } else { Ok(out) }
}

/// Bases written straight into a table, named after how many of them there are.
fn written_out(part: &str) -> Insert {
    let bases = part.to_uppercase();
    // UNDER A DOZEN BASES, THE BASES ARE THE NAME. A point mutation is read as `ATG` by the person
    // who typed it, on the list beside the table and on the order form; calling it "3 bp" hides
    // the one thing about it worth seeing. Longer than that it stops being a name and is a length.
    let name = if bases.chars().count() <= 12 { bases.clone() } else { format!("{} bp", bases.chars().count()) };
    Insert { name, bases }
}

/// A place, against one particular parent. This is where a feature becomes a span.
fn place_in(place: &Place, parent: &Construct) -> Result<Where, String> {
    if let Some(fixed) = place.fixed() {
        return Ok(fixed);
    }
    let Place::Feature(wanted) = place else { return Err("that place cannot be resolved".into()) };
    let hits: Vec<&bios_core::model::Feature> = parent.features.iter().filter(|f| f.name.eq_ignore_ascii_case(wanted)).collect();
    match hits.as_slice() {
        [one] => Ok(Where::Span { from: one.start as i64 + 1, to: one.end as i64 + 1 }),
        [] => Err(format!("{} has no feature called {wanted:?}", parent.name)),
        many => Err(format!("{} has {} features called {wanted:?}, so which one is not decided", parent.name, many.len())),
    }
}

// ── THE COMMANDS ─────────────────────────────────────────────────────────────────────────────

fn list_jobs(session: &Session, _: &Args) -> Result<Value, Failure> {
    let mut out = Vec::new();
    for folder in job_folders(session)? {
        let row = match open_job(session, &folder) {
            Ok(job) => json!({
                "job": folder,
                "method": job.method.name,
                "method_from": job.method_from,
                "parent": folder_started(session, folder_arg(&folder), "parent"),
                "where": folder_started(session, folder_arg(&folder), "where"),
                "lines": job.table.rows.len(),
            }),
            Err(e) => json!({ "job": folder, "problem": e.0 }),
        };
        out.push(row);
    }
    Ok(json!({ "jobs": out }))
}

fn read_job(session: &Session, args: &Args) -> Result<Value, Failure> {
    let given = args.str("job")?;
    let job = open_job(session, &given)?;
    let held = Held::read(session)?;
    let (made, skipped) = resolve_all(&job, &held);
    let folder = folder_arg(&given);

    Ok(json!({
        "job": job.folder,
        "method": job.method.name,
        "method_from": job.method_from,
        // What the build was started with, which is what a line that does not say uses, and the
        // only thing a build with no lines yet can tell you about itself.
        "parent": folder_started(session, folder, "parent"),
        "where": folder_started(session, folder, "where"),
        "columns": job.table.headers,
        "lines": job.table.rows.len(),
        "makes": made.iter().map(|r| json!({
            "line": r.line,
            "name": r.name,
            "parent": r.parent.name,
            "where": r.said,
            // BASES FOR AN INSERT NOBODY CAN LOOK UP. A cell naming a plasmid can be read from
            // the project, and a thousand rows naming the same 5 kb plasmid need not carry it a
            // thousand times. A cell holding the bases themselves — a point change, a tag, a
            // payload — is the only copy there is, and it is short by nature.
            "inserts": r.inserts.iter().map(|i| {
                let written = !listed_named(&held.listed, &i.name);
                json!({ "name": i.name, "length": i.bases.len(), "bases": if written { json!(i.bases) } else { Value::Null } })
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "skipped": skipped.iter().map(|s| json!({ "line": s.line, "name": s.name, "why": s.why })).collect::<Vec<_>>(),
        "frozen": frozen_orders(session, &job, &held.listed)?,
    }))
}

/// Every frozen order under this job, and whether what it recorded still holds.
///
/// `freeze_job` writes each parent's fingerprint beside the child it made, and until now nothing
/// ever read one back. This is what it was for: an order already placed has to keep reading the
/// way it read when the money was spent, so a parent edited afterwards is a difference somebody
/// can see rather than a quiet change to what was bought.
/// The bench sheet: every reaction of a frozen order, and what to pipette into it.
///
/// Both halves are read back off the folder rather than worked out again — `assembly.csv` says
/// which numbered pieces go in which reaction, `arrived.csv` says what each came back at, and
/// `order.csv` says how long each one is. So what this answers is what somebody is holding, and
/// a piece renumbered by a later freeze cannot be read into an older sheet.
fn read_order(session: &Session, args: &Args) -> Result<Value, Failure> {
    let job = open_job(session, &args.str("job")?)?;
    let order = order_named(session, &job, &args.str("order")?)?;
    let pmol_each = args.opt_num("pmol_each")?.unwrap_or(0.05);
    let project = session.project();
    let sheet = |name: &str| -> Result<Table, Failure> {
        let text = project.input_file(&order, name).map_err(|e| Failure(e.to_string()))?.ok_or_else(|| {
            Failure(format!("{order:?} has no {name}: it is not an order of {:?}, or it was written before this version of Bios", job.folder))
        })?;
        read_table(&text).map_err(|e| Failure(format!("{name} line {}: {}", e.line, e.message)))
    };

    // What each piece is and what it came back at, by its label: the order number for a thing
    // bought, an m-tag for a thing made.
    let arrived = sheet("arrived.csv")?;
    let mut pieces: Vec<(String, String, u64, Option<f64>)> = Vec::new();
    for row in &arrived.rows {
        let n = arrived.cell(row, "piece").unwrap_or_default().to_string();
        let name = arrived.cell(row, "name").unwrap_or_default().to_string();
        let length = arrived.cell(row, "length").and_then(|v| v.parse::<u64>().ok()).unwrap_or_default();
        let at = arrived.cell(row, "ng_per_ul").and_then(|v| v.trim().parse::<f64>().ok());
        pieces.push((n, name, length, at));
    }

    let assembly = sheet("assembly.csv")?;
    let mut reactions = Vec::new();
    for row in &assembly.rows {
        let numbers: Vec<String> =
            assembly.cell(row, "pieces").unwrap_or_default().split('+').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        let going: Vec<(String, u64, Option<f64>)> = numbers
            .iter()
            .filter_map(|n| pieces.iter().find(|(number, ..)| number == n))
            .map(|(n, name, length, at)| (format!("{n} {name}"), *length, *at))
            .collect();
        let portions = bios_core::quantities::equimolar(
            &going.iter().map(|(name, length, at)| (name.clone(), *length, None, *at)).collect::<Vec<_>>(),
            pmol_each,
        );
        reactions.push(json!({
            "reaction": assembly.cell(row, "reaction").unwrap_or_default(),
            "makes": assembly.cell(row, "makes").unwrap_or_default(),
            "step": assembly.cell(row, "step").unwrap_or_default(),
            "temperature": assembly.cell(row, "temperature").unwrap_or_default(),
            "add": portions.iter().map(|p| json!({
                "piece": p.name,
                "length": p.length,
                "ng": (p.ng * 1000.0).round() / 1000.0,
                "ul": p.ul.map(|v| (v * 1000.0).round() / 1000.0),
            })).collect::<Vec<_>>(),
        }));
    }
    let waiting = pieces.iter().filter(|(.., at)| at.is_none()).count();
    // WHAT THIS ORDER MADE, AND WHAT EACH ONE WAS MADE FROM — "to make this, use these", which
    // is the question somebody has in front of a finished order and which until now meant
    // joining two sheets by hand. Read off what was written down, never re-planned: these
    // plasmids exist, and what the table would make TODAY is a different question.
    let made: Vec<Value> = session
        .project()
        .folder_meta(&order)
        .ok()
        .flatten()
        .and_then(|meta| meta.data.get("children").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .map(|child| {
            let name = child["name"].as_str().unwrap_or_default();
            let from: Vec<&Value> = assembly
                .rows
                .iter()
                .filter(|row| assembly.cell(row, "makes") == Some(name))
                .filter_map(|row| assembly.cell(row, "pieces"))
                .map(|_| child)
                .collect();
            let pieces: Vec<String> = assembly
                .rows
                .iter()
                .filter(|row| assembly.cell(row, "makes") == Some(name))
                .flat_map(|row| assembly.cell(row, "pieces").unwrap_or_default().split('+').map(|n| n.trim().to_string()))
                .filter(|n| !n.is_empty())
                .collect();
            json!({
                "child": name,
                "parent": child["parent"],
                "length": child["length"],
                "plasmid": format!("{order}/plasmids/{name}"),
                "pieces": pieces,
                "reactions": from.len(),
            })
        })
        .collect();
    Ok(json!({
        "job": job.folder,
        "order": order,
        "made": made,
        "pmol_each": pmol_each,
        "reactions": reactions,
        "pieces_not_measured": waiting,
        "says": if waiting == 0 {
            "every piece has a concentration, so every volume is worked out".to_string()
        } else {
            format!("{waiting} of {} pieces have no concentration yet: fill ng_per_ul in arrived.csv", pieces.len())
        },
    }))
}

/// The order folder a name means: its path, or the LABEL it was frozen under.
///
/// `freeze_job` is given a label and hands one back, so the label is the name somebody has in
/// their hand — and passing it here used to look for a folder of that name at the top of the
/// project, miss, and report "has no arrived.csv: it was written before this version of Bios"
/// about an order written thirty seconds earlier. A name that is not an order of this job now
/// says so, and says which ones are.
fn order_named(session: &Session, job: &Job, given: &str) -> Result<String, Failure> {
    let given = given.trim().trim_end_matches('/');
    let base = if job.folder == ROOT { ORDERS.to_string() } else { format!("{}/{ORDERS}", job.folder) };
    let under = format!("{base}/{given}");
    for tried in [given.to_string(), under] {
        if session.project().input_file(&tried, "arrived.csv").map_err(|e| Failure(e.to_string()))?.is_some() {
            return Ok(tried);
        }
    }
    let known: Vec<String> = session
        .project()
        .folder_metas()
        .map_err(|e| Failure(e.to_string()))?
        .into_iter()
        .filter(|(path, meta)| meta.kind == "order" && refs::slashed(path).starts_with(&base))
        .map(|(path, _)| refs::slashed(&path))
        .collect();
    fail(format!(
        "{given:?} is not an order of {:?}. {}",
        job.folder,
        if known.is_empty() { "It has not been frozen into one yet.".to_string() } else { format!("Its orders: {}", known.join(", ")) }
    ))
}

fn frozen_orders(session: &Session, job: &Job, listed: &[Listed]) -> Result<Vec<Value>, Failure> {
    let base = if job.folder == ROOT { ORDERS.to_string() } else { format!("{}/{ORDERS}", job.folder) };
    let mut out = Vec::new();
    for (path, meta) in session.project().folder_metas()? {
        let name = refs::slashed(&path);
        if meta.kind != "order" || !name.starts_with(&base) {
            continue;
        }
        let children = meta.data.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
        let changed: Vec<Value> = children.iter().filter_map(|c| diverged(session, listed, c)).collect();
        out.push(json!({
            "order": name,
            "children": children.len(),
            "stale": !changed.is_empty(),
            "changed": changed,
        }));
    }
    Ok(out)
}

/// Has the parent this child was frozen against changed since?
fn diverged(session: &Session, listed: &[Listed], child: &Value) -> Option<Value> {
    let text = |key: &str| child.get(key).and_then(Value::as_str).map(str::to_string);
    let (name, parent, was) = (text("name")?, text("parent")?, text("parent_fingerprint")?);
    let say = |why: &str| Some(json!({ "child": name, "parent": parent, "why": why }));
    let Some(found) = listed.iter().find(|l| l.name == parent) else {
        return say("the parent is not in the project any more, so what this was built from cannot be checked");
    };
    match session.project().read(&found.id) {
        Ok(loaded) if fingerprint(&loaded.construct.sequence) != was => {
            say("the parent has been edited since this was frozen, so the plasmid this order makes is no longer the one it describes")
        }
        Err(_) => say("the parent could not be read, so what this was built from cannot be checked"),
        Ok(_) => None,
    }
}

/// Every method the table names, compiled once each.
///
/// A LINE'S OWN METHOD IS THE LINE'S. `add_build_line` has always written a `method` cell and has
/// always said that a line naming one wins over the build's — and both planning and freezing then
/// used the job's method for every row regardless. A table mixing Gibson and Golden Gate was
/// worked out entirely as whichever method the first row happened to name, said nothing about it,
/// and the order that came out was for a reaction nobody had asked for. Freezing was the worse
/// half: it writes the children to disk as real plasmids, so the wrong method became a wrong
/// PLASMID sitting in the project under the right name.
///
/// A folder carrying its own `method.rn` is still one method, because a method written into a
/// folder IS that folder's; a row may not name its way out of it.
fn methods_named(job: &Job, made: &[Resolved]) -> Result<HashMap<String, Method>, Failure> {
    let mut methods: HashMap<String, Method> = HashMap::new();
    if job.method_from == METHOD_FILE {
        return Ok(methods);
    }
    for row in made {
        let Some(name) = row.method.as_deref().filter(|n| *n != job.method.name) else { continue };
        if methods.contains_key(name) {
            continue;
        }
        let text = builtin_method(name)
            .ok_or_else(|| Failure(format!("line {}: there is no method called {name:?}. list_methods names the ones there are.", row.line)))?;
        methods.insert(name.to_string(), compile(name, text).map_err(|e| Failure(format!("{name}: {e}")))?);
    }
    Ok(methods)
}

/// The method one row is worked out by: the one its own cell names, else the build's.
fn method_for<'a>(row: &Resolved, methods: &'a HashMap<String, Method>, job: &'a Job) -> &'a Method {
    row.method.as_deref().and_then(|name| methods.get(name)).unwrap_or(&job.method)
}

fn resolve_all(job: &Job, held: &Held) -> (Vec<Resolved>, Vec<Skipped>) {
    let mut made = Vec::new();
    let mut skipped = Vec::new();
    for row in &job.table.rows {
        let (rows, missed) = resolve(job, row, held);
        made.extend(rows);
        skipped.extend(missed);
    }
    (made, skipped)
}

fn plan_job(session: &Session, args: &Args) -> Result<Value, Failure> {
    let job = open_job(session, &args.str("job")?)?;
    let held = Held::read(session)?;
    let (made, skipped) = resolve_all(&job, &held);
    let only = args.strings("only");
    let sequences = args.opt_bool("sequences")?.unwrap_or(false);

    let methods = methods_named(&job, &made)?;

    let mut planned: Vec<(&Resolved, Plan)> = Vec::new();
    let mut pieces_per_child: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for row in &made {
        if !only.is_empty() && !only.iter().any(|n| n == &row.name) {
            continue;
        }
        // The listing already read it; reading it again would walk the whole project to find a
        // construct that is in hand.
        let Some(parent) = held.get(&row.parent.id).cloned() else {
            return fail(format!("\"{}\" is in the project's listing but could not be read", row.parent.name));
        };
        let method = method_for(row, &methods, &job);
        let out = plan(&parent, &row.at, &row.inserts, method);
        pieces_per_child.push((row.name.clone(), buyable(&out)));
        planned.push((row, out));
    }

    // One order across the whole job: a piece two children share is bought once, and the numbers
    // never move under a sheet somebody is already holding.
    let designs: Vec<DesignPieces> = pieces_per_child.iter().map(|(name, pieces)| DesignPieces { design: name, pieces }).collect();
    let order = order_across(&designs);
    let plans: Vec<&Plan> = planned.iter().map(|(_, out)| out).collect();
    let things = things(&plans);
    // The pieces are named here and not inside a child, because a piece two children share is one
    // piece with one name: the children are reported after the order they will be bought under.
    let labels = Labels::across(&order, plans.iter().copied());
    let children: Vec<Value> = planned.iter().map(|(row, out)| child_row(row, out, &labels, sequences)).collect();

    Ok(json!({
        "job": job.folder,
        "method": job.method.name,
        "children": children,
        "skipped": skipped.iter().map(|s| json!({ "line": s.line, "name": s.name, "why": s.why })).collect::<Vec<_>>(),
        "to_order": order.pieces.iter().map(|p| {
            let (kind, what, notes) = order_row(p, &things);
            let (left, right) = order_arms(p, &things);
            json!({ "n": p.n, "name": p.name, "kind": kind, "what": what, "length": p.length, "sequence": p.order, "notes": notes, "left": left, "right": right })
        }).collect::<Vec<_>>(),
        "recipes": order.recipes.iter().map(|(name, ns)| json!({ "child": name, "pieces": ns })).collect::<Vec<_>>(),
        "tsv": order_tsv(&order.pieces),
    }))
}

/// Everything in one plan that someone has to buy: the oligos, then the pieces.
fn buyable(out: &Plan) -> Vec<(String, String)> {
    let mut pieces: Vec<(String, String)> = out.oligos.iter().map(|o| (o.name.clone(), o.primer.sequence.clone())).collect();
    pieces.extend(out.to_order().iter().map(|p| (p.name.clone(), p.strand())));
    pieces
}

/// What one row of the order sheet actually is.
struct Thing {
    /// `oligo` or `fragment`: the two things a supplier charges for in different ways.
    kind: &'static str,
    /// The method's own word for it — "primer", "bridging oligo (not in the product)".
    what: String,
    /// What the method had to say about this row in particular.
    notes: Vec<String>,
    /// THE BASES AT EACH END THAT ARE A COPY OF ITS NEIGHBOUR — the overlaps, which are what
    /// make the thing join once it arrives. Both empty for an oligo, and for a piece joined by
    /// some means other than shared ends. They are inside `sequence` as well; having them in
    /// columns of their own is what lets a person check a design in a spreadsheet instead of by
    /// counting letters.
    left: String,
    right: String,
}

/// What each thing to buy is, by the bases on it.
///
/// `order_across` dedupes by sequence and keeps a name, which is all the old Build folder needed.
/// An order sheet needs more than a name: an oligo and a synthetic fragment are bought from
/// different places at different prices, and a sheet that has flattened both to "name, length,
/// sequence" has destroyed the distinction before anybody reads it.
fn things(plans: &[&Plan]) -> Vec<(String, Thing)> {
    let mut out: Vec<(String, Thing)> = Vec::new();
    for plan in plans {
        for oligo in &plan.oligos {
            let thing = Thing { kind: "oligo", what: oligo.what.clone(), notes: Vec::new(), left: String::new(), right: String::new() };
            add_thing(&mut out, &oligo.primer.sequence, thing);
        }
        for piece in plan.to_order() {
            let what = match &piece.source {
                Source::Order { what, .. } => what.clone(),
                _ => "piece".to_string(),
            };
            let thing = Thing {
                kind: "fragment",
                what,
                notes: piece.notes.clone(),
                left: piece.left.carry_bases.clone(),
                right: piece.right.carry_bases.clone(),
            };
            add_thing(&mut out, &piece.strand(), thing);
        }
    }
    out
}

fn add_thing(out: &mut Vec<(String, Thing)>, sequence: &str, thing: Thing) {
    let key = bases_key(sequence);
    if !key.is_empty() && !out.iter().any(|(k, _)| *k == key) {
        out.push((key, thing));
    }
}

/// The same key `order_across` dedupes on, so a row can be looked up by its own bases.
fn bases_key(sequence: &str) -> String {
    sequence.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase()
}

/// Where a piece sits on the parent it came off: cut out of it, or amplified along it.
///
/// A piece that was bought, or that you simply have, is not part of any parent and says nothing.
fn from_parent(piece: &bios_core::plan::kernel::Piece, out: &Plan) -> Option<(String, i64, i64)> {
    use bios_core::plan::kernel::Source;
    match &piece.source {
        Source::Cut { construct, kept } => Some((construct.clone(), kept.0, kept.1)),
        // NOT `parent_anneal`, which is empty on both ends of an amplified backbone and rightly
        // so: in a Gibson those ends carry a copy of the INSERT, which is on no parent at all.
        // What sat on the parent is the pair of primers, and each knows its own footprint there.
        Source::Amplify { template, oligos, .. } => {
            let (a, b) = (out.oligos.get(oligos.0)?, out.oligos.get(oligos.1)?);
            let (f, r) = if a.primer.forward { (a, b) } else { (b, a) };
            Some((template.clone(), f.primer.start as i64, r.primer.end as i64))
        }
        Source::Have { .. } | Source::Order { .. } => None,
    }
}

/// WHAT THE OPENING DOES TO THE PARENT: the stretches that stay, and the stretches that go.
///
/// Worked out from the pieces the plan actually made, never from the `where` cell. The cell says
/// what was asked for; the METHOD decides the geometry, and the two are not the same thing —
/// Gibson picks which of an enzyme pair's two arcs leaves by the order of their recognition
/// sites, and insets both ends so the sites survive. Arithmetic on the cell would describe an
/// opening nobody made.
///
/// So: every piece that came off this parent says where it sat (`from_parent`), those stretches
/// are what the build KEEPS, and what it REMOVES is the rest of the molecule. True for a cut,
/// true for an amplification, and true for a method nobody has written yet.
///
/// Empty `removes` is a real answer and not a failure: a backbone amplified outward from a point
/// loses nothing, and washing nothing is exactly right for it.
fn opening_of(out: &Plan, parent: &str, length: i64, circular: bool) -> Opening {
    let mut keeps: Spans =
        out.pieces.iter().filter_map(|piece| from_parent(piece, out)).filter(|(of, ..)| of == parent).map(|(_, from, to)| (from, to)).collect();
    if length <= 0 || keeps.is_empty() {
        return Opening { keeps, removes: Vec::new() };
    }
    keeps.sort_by_key(|(from, _)| *from);
    let mut removes = Vec::new();
    // The gap between each kept stretch and the next. On a circle the last one's "next" is the
    // first, so the walk closes; on a line it does not, and the head before the first base kept
    // and the tail after the last are their own removals rather than one span running backwards
    // through an origin a linear molecule has not got.
    let last = keeps.len() - 1;
    for (i, (_, to)) in keeps.iter().enumerate() {
        if i == last && !circular {
            continue;
        }
        let (next_from, _) = keeps[(i + 1) % keeps.len()];
        // Two pieces that abut have nothing between them.
        if (to + 1).rem_euclid(length) != next_from.rem_euclid(length) {
            removes.push(((to + 1).rem_euclid(length), (next_from - 1).rem_euclid(length)));
        }
    }
    if let (false, Some((first, _)), Some((_, end))) = (circular, keeps.first(), keeps.last()) {
        if *first > 0 {
            removes.insert(0, (0, first - 1));
        }
        if *end < length - 1 {
            removes.push((end + 1, length - 1));
        }
    }
    Opening { keeps, removes }
}

/// Stretches of a molecule, 0-based inclusive, `from > to` running through the origin.
type Spans = Vec<(i64, i64)>;

/// What an opening leaves standing, and what it takes out.
struct Opening {
    keeps: Spans,
    removes: Spans,
}

/// Whether the project holds a construct of this name, which is what decides if an insert can be
/// looked up or has to carry its own bases.
fn listed_named(listed: &[Listed], name: &str) -> bool {
    listed.iter().any(|l| l.name == name)
}

/// How long a stretch is, 0-based inclusive and wrapping, on a molecule of `length`.
fn span_bp(from: i64, to: i64, length: i64) -> i64 {
    if from <= to { to - from + 1 } else { length - from + to + 1 }
}

/// One row of the order sheet, as JSON and as CSV read it.
fn order_row(p: &bios_core::build::OrderPiece, things: &[(String, Thing)]) -> (&'static str, String, String) {
    match things.iter().find(|(k, _)| *k == p.order) {
        Some((_, t)) => (t.kind, t.what.clone(), t.notes.join(" ")),
        None => ("", String::new(), String::new()),
    }
}

/// The overlaps a thing to buy carries at each end, by its bases.
fn order_arms(p: &bios_core::build::OrderPiece, things: &[(String, Thing)]) -> (String, String) {
    match things.iter().find(|(k, _)| *k == p.order) {
        Some((_, t)) => (t.left.clone(), t.right.clone()),
        None => (String::new(), String::new()),
    }
}

fn child_row(row: &Resolved, out: &Plan, labels: &Labels, sequences: bool) -> Value {
    // Everything a junction or a piece is placed against. A plan that was refused has no child,
    // and nothing can be placed on a molecule that does not exist.
    let len = out.child.as_ref().map_or(0, |c| c.sequence.len() as i64);
    let place = |x: i64| if len > 0 { x.rem_euclid(len) + 1 } else { 0 };
    let parent_len = row.parent.length as i64;
    let opening = opening_of(out, &row.parent.name, parent_len, row.parent.circular);
    // WHICH MOLECULE EACH OLIGO PRIMES. An oligo's `from`/`to` are a footprint on whatever it
    // anneals to, and until now the plan never said what that was — so a drawing that put the
    // primers on the parent put an insert's primers on the parent, at whatever coordinate the
    // insert happened to give. Only the piece that amplifies knows, and it has known all along.
    let primes: HashMap<usize, &str> = out
        .pieces
        .iter()
        .filter_map(|p| match &p.source {
            Source::Amplify { template, oligos, .. } => Some((template.as_str(), *oligos)),
            _ => None,
        })
        .flat_map(|(template, (f, r))| [(f, template), (r, template)])
        .collect();
    json!({
        "line": row.line,
        "name": row.name,
        "parent": row.parent.name,
        // Which method actually made this one. On a table that mixes them, the job's own method
        // is not the answer for every row.
        "method": out.method,
        "planned": out.planned(),
        "length": out.child.as_ref().map(|c| c.sequence.len()),
        "oligo_count": out.oligos.len(),
        // WHERE EACH PRIMER SITS ON WHAT IT PRIMES, which the plan has known all along and never
        // said. Without it a drawing has to go looking for the primer in the sequence, which is
        // an answer to a different question: where does this oligo anneal, rather than where did
        // the method put it.
        "oligos": out.oligos.iter().enumerate().map(|(i, o)| json!({
            "name": o.name,
            "what": o.what,
            "sequence": o.primer.sequence,
            "length": o.primer.length,
            "anneals": o.primer.anneal,
            "from": o.primer.start as i64 + 1,
            "to": o.primer.end as i64 + 1,
            // The molecule `from` and `to` are counted on. Null for an oligo that primes nothing
            // the plan amplifies — a bridging oligo is ordered and is in no product at all — and
            // a reader with no `on` must not place it on anything.
            "on": primes.get(&i).map(|t| json!(t)).unwrap_or(Value::Null),
            "forward": o.primer.forward,
            "tm": o.primer.tm,
            "gc": o.primer.gc,
        })).collect::<Vec<_>>(),
        "pieces": out.to_order().len(),
        // Everything that could be checked about this child passed. NOT `rebuilt_matches`:
        // rejoining the ordered strings is unreachable by construction for a method whose tails an
        // enzyme takes off in the tube, so reading that one field alone marked every correct
        // Golden Gate and restriction child as unchecked.
        "checked": out.check.sound(),
        "every_piece_is_in_the_product": out.check.pieces_present,
        "rebuilds_into_the_plasmid_it_claims": out.check.rebuilt_matches,
        "rebuild_note": out.check.rebuild_note,
        "second_engine": match &out.check.second_engine {
            None => Value::Null,
            Some(Ok(())) => json!("agreed"),
            Some(Err(why)) => json!(why),
        },
        "refused": out.refusals.iter().map(|r| &r.says).collect::<Vec<_>>(),
        "warnings": out.warnings,
        // THE JUNCTIONS, which are what a reader believes a child by: how long each one is, the
        // temperature it melts at, and whether those bases land anywhere else — an overlap that
        // anneals twice assembles the pieces in the wrong order, and nothing on the order form
        // would show it.
        // THE TUBES THIS IS MADE IN, and the one number the bench needs from each: the
        // temperature every seam in it was solved to. Gibson settles on a single temperature for
        // the whole reaction, works it out, and until now dropped it on the floor here — it
        // reached a sheet only after the job had been frozen.
        // Each tube's own seams sit under it as well as in the flat list below. Which tube makes
        // the bonds is the difference between a recipe and a guess: restriction digests in one
        // and ligates in the next, and a reader given only the flat list cannot tell which step
        // closes the ring. The flat list stays — it is what the panel and the assembly read.
        "reactions": out.reactions.iter().map(|r| json!({
            "step": r.step,
            "pieces": r.pieces.iter().filter_map(|i| out.pieces.get(*i)).map(|p| labels.label_of(p)).collect::<Vec<_>>(),
            "seams": r.seams.iter().map(|s| json!({
                "reads": s.reads,
                "bp": s.reads.len(),
                "tm": s.tm,
                "unambiguous": s.unambiguous(),
                "from": place(s.child_start),
                "to": place(s.child_end),
            })).collect::<Vec<_>>(),
            "one_temperature": r.one_temperature.map(|t| json!({ "asked_for": t.asked_for, "settled_at": t.settled_at })),
            "enzymes": r.enzymes,
            "kinase": r.kinase,
        })).collect::<Vec<_>>(),
        // WHAT THE OPENING DID TO THE PARENT'S OWN ANNOTATION. Worked out every time a child is
        // planned and, until now, thrown away — so "this opening destroys the CMV promoter" was
        // known and never said. Said once per child, where a person can still act on it.
        "delta": out.child.as_ref().map(|child| json!({
            "removed": child.delta.removed.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
            "truncated": child.delta.truncated.iter().map(|t| json!({ "name": t.after.name, "lost": t.lost_bases })).collect::<Vec<_>>(),
            "added": child.delta.added.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        })),
        "seams": out.reactions.iter().flat_map(|r| &r.seams).map(|seam| json!({
            "reads": seam.reads,
            "bp": seam.reads.len(),
            "tm": seam.tm,
            "unambiguous": seam.unambiguous(),
            // Where it lands on the child, so a junction can be looked at rather than only read:
            // this is the one thing a person checks by eye before trusting an assembly.
            "from": place(seam.child_start),
            "to": place(seam.child_end),
        })).collect::<Vec<_>>(),
        // WHERE THIS CHILD TAKES ITS PARENT FROM. A piece cut out of the parent knows the stretch
        // it keeps, and the planner has known it all along without saying so: everything else the
        // plan reports is bases, because bases are what a supplier is sent, but a reader looking
        // at the parent wants to see the cut on it. 1-based inclusive, as every position Bios
        // reports is, and `from > to` runs through the origin.
        // WHAT IT IS MADE OF, in the order the pieces go round it, each one named as the order
        // form names it and placed where it lands. This is the picture of an assembly: a person who
        // cannot see the pieces come together has no reason to believe the plasmid at the end of it.
        //
        // `length` is what you ORDER and `lands` is what arrives on the child. They differ wherever
        // the method takes something off in the tube — a Golden Gate part is ordered with its sites
        // on and lands without them — and a drawing that showed the ordered length would not close.
        "assembly": out.pieces.iter().zip(&out.places).enumerate().map(|(i, (piece, (from, to)))| json!({
            "piece": labels.label_of(piece),
            "name": piece.name,
            "length": piece.length(),
            "lands": if from <= to { to - from + 1 } else { len - from + to + 1 },
            "what": source_says(piece, out),
            "bought": piece.bought(),
            // WHAT KIND OF THING IT IS, said rather than inferred from where it sits. The ring
            // starts at the piece holding the parent's origin, so every reader so far has found
            // the backbone by taking the first one — a convention that is true until a method
            // orders its ring differently, and then quietly wrong rather than loudly broken.
            "kind": if i == 0 { "parent" } else if piece.bought() { "bought" } else { "made" },
            // What this piece in particular wants looking at. They reach the order sheet for
            // things that are bought; a piece nobody buys had nowhere to say anything.
            "notes": piece.notes,
            "from": place(*from),
            "to": place(*to),
            // THE BASES, when they were asked for. What you buy is already under `to_order`, once
            // each; this is for the pieces nobody buys — an amplified backbone, a fragment cut
            // out of something you have — which a drawing of the assembly cannot do without.
            "bases": if sequences { json!(piece.strand()) } else { Value::Null },
            // How much of each end is a copy of its neighbour. The overlap is what makes the
            // pieces join, so it is the one measurement a reader checks before believing one.
            "left_arm": piece.left.carry_bases.len(),
            "right_arm": piece.right.carry_bases.len(),
            // WHICH MOLECULE THIS PIECE COMES OFF, and the oligos that make it. `what` says both
            // in a sentence a person reads; these say them in a form a drawing can use without
            // taking that sentence apart. Null for a piece nobody makes from anything — a
            // fragment that arrives in the post comes off nothing.
            "off": match &piece.source {
                Source::Amplify { template, .. } => json!(template),
                Source::Cut { construct, .. } | Source::Have { construct } => json!(construct),
                Source::Order { .. } => Value::Null,
            },
            "oligos": match &piece.source {
                Source::Amplify { oligos: (f, r), .. } => [*f, *r]
                    .iter()
                    .filter_map(|i| out.oligos.get(*i).map(|o| json!(o.name)))
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            },
        })).collect::<Vec<_>>(),
        // THE OPENING, WHICH IS THE QUESTION A PERSON ASKS FIRST: where does my plasmid open,
        // and what am I replacing? `said` is the cell as they wrote it; `keeps` and `removes` are
        // what the method actually did with it, which is not always the same shape.
        //
        // `keeps` is a superset of what the old `keeps` field below reports: that one is only
        // ever about cutting, so a backbone amplified outward from a span said nothing at all and
        // the window could not draw the opening. Both are 1-based inclusive, `from > to` running
        // through the origin.
        "opening": {
            "said": row.said,
            // The same four words the `where` parameter is described in, so an agent reading an
            // answer and an agent writing a cell are speaking one language. A `feature:` cell
            // resolves to a stretch and says so, and `said` still shows what was written.
            "kind": match &row.at {
                Where::Enzymes { .. } => "enzymes",
                Where::Span { .. } => "span",
                Where::After(_) => "point",
                Where::Whole => "whole",
            },
            "enzymes": match &row.at {
                Where::Enzymes { names, .. } => names.to_vec(),
                _ => Vec::new(),
            },
            "on": row.parent.name,
            "parent_length": parent_len,
            "keeps": opening.keeps.iter().map(|(from, to)| json!({
                "from": from + 1, "to": to + 1, "bp": span_bp(*from, *to, parent_len),
            })).collect::<Vec<_>>(),
            "removes": opening.removes.iter().map(|(from, to)| json!({
                "from": from + 1, "to": to + 1, "bp": span_bp(*from, *to, parent_len),
            })).collect::<Vec<_>>(),
        },
        // WHERE THE PARENT'S OWN PIECE SITS ON THE PARENT, which is what lets the insert be drawn
        // standing over the opening it goes into. Distinct from `keeps`, which is only ever about
        // cutting: a backbone amplified outward from a point cuts nothing and must wash nothing,
        // but it still has a place on its parent, and its ends know it because they annealed
        // there. The ring starts at the piece that keeps the parent's origin, so that is the one
        // asked. 1-based inclusive, `from > to` running through the origin.
        "from_parent": out.pieces.first().and_then(|piece| from_parent(piece, out)).map(|(of, from, to)| json!({
            "of": of,
            "from": from + 1,
            "to": to + 1,
        })),
        "keeps": out.pieces.iter().filter_map(|piece| match &piece.source {
            Source::Cut { construct, kept } => Some(json!({
                "piece": piece.name,
                "of": construct,
                "from": kept.0 + 1,
                "to": kept.1 + 1,
            })),
            _ => None,
        }).collect::<Vec<_>>(),
        // THE CHILD'S OWN BASES, so it can be looked at before anyone pays for it. A piece's
        // `bases` is the strand a supplier is sent, which for a method whose tails an enzyme
        // takes off is not what lands: nobody could rebuild the child from the pieces, and until
        // now the only way to see one was to freeze the job. Only under `sequences`, because it
        // is the whole molecule and most readers want the length.
        "makes": match (&out.child, sequences) {
            (Some(child), true) => json!({
                "sequence": child.sequence,
                "circular": child.circular,
                "features": child.features.iter().map(super::build::wire_feature).collect::<Vec<_>>(),
            }),
            _ => Value::Null,
        },
    })
}

// ── FREEZING ─────────────────────────────────────────────────────────────────────────────────
//
// Everything above is worked out again each time it is asked for. This is the one thing a job
// folder keeps, and it keeps it because it is the moment the answer stops being a question: an
// order is about to be placed, and what was ordered must still read the same next month whatever
// anyone edits in the meantime.

const ORDERS: &str = "orders";

/// WHAT AN ORDER IS WRITTEN FROM, worked out once.
///
/// Freezing an order and saving its sheet are the same arithmetic over the same table, and the
/// one difference is where the answer goes: into the project, or into a file somebody picked.
/// They were one function with two callers waiting to happen, and two copies of a plan is how a
/// saved sheet comes to disagree with the order it is a copy of.
struct Worked {
    job: Job,
    /// Held because every plan below borrows the row it was planned from.
    made: Vec<Resolved>,
    skipped: Vec<Skipped>,
    methods: HashMap<String, Method>,
    held: Held,
}

impl Worked {
    fn read(session: &Session, given: &str) -> Result<Worked, Failure> {
        let job = open_job(session, given)?;
        let held = Held::read(session)?;
        let (made, skipped) = resolve_all(&job, &held);
        // THE SAME METHOD PER ROW AS `plan_job` USES. Freezing is where a wrong method stops
        // being a wrong answer on screen and becomes a wrong plasmid written to disk under the
        // right name.
        let methods = methods_named(&job, &made)?;
        Ok(Worked { job, made, skipped, methods, held })
    }

    /// The lines that planned, each with what it makes and the parent it stands on. `only` keeps
    /// the children it names and nothing else; empty keeps them all.
    fn plans(&self, only: &[String]) -> Result<Vec<(&Resolved, Plan, Construct)>, Failure> {
        let mut planned: Vec<(&Resolved, Plan, Construct)> = Vec::new();
        for row in &self.made {
            if !only.is_empty() && !only.iter().any(|n| n == &row.name) {
                continue;
            }
            // The listing already read it; reading it again would walk the whole project to find
            // a construct that is in hand.
            let Some(parent) = self.held.get(&row.parent.id).cloned() else {
                return fail(format!("\"{}\" is in the project's listing but could not be read", row.parent.name));
            };
            let out = plan(&parent, &row.at, &row.inserts, method_for(row, &self.methods, &self.job));
            if out.planned() {
                planned.push((row, out, parent));
            }
        }
        Ok(planned)
    }
}

fn freeze_job(session: &Session, args: &Args) -> Result<Value, Failure> {
    let worked = Worked::read(session, &args.str("job")?)?;
    let (job, skipped) = (&worked.job, &worked.skipped);
    let planned = worked.plans(&args.strings("only"))?;
    if planned.is_empty() {
        return fail("nothing to freeze: no line planned");
    }

    let folder = order_folder(session, job, args.opt_str("label")?)?;
    let project = session.project();
    let written_sheets = sheets(&planned);
    for sheet in &written_sheets {
        project.write_input_file(&folder, &format!("{}.csv", sheet.name), &csv(&sheet.rows))?;
    }
    let to_order = written_sheets.first().map_or(0, |s| s.rows.len().saturating_sub(1));

    let mut written = Vec::new();
    for (row, out, parent) in &planned {
        let Some(child) = &out.child else { continue };
        // A child is a new molecule and gets its own header. `..parent.clone()` carried the
        // parent's LOCUS line, DEFINITION, ACCESSION and comments onto every child, so a job of a
        // thousand wrote a thousand files each claiming to be the plasmid it was built from — and
        // an accession number is exactly the field another tool trusts.
        let made = Construct {
            name: row.name.clone(),
            circular: child.circular,
            sequence: child.sequence.clone(),
            features: child.features.clone(),
            locus: bios_core::model::Locus { molecule: "DNA".into(), division: "SYN".into(), date: String::new() },
            ..Construct::default()
        };
        let change = bios_project::Change {
            command: "freeze_job".into(),
            params: json!({ "job": job.folder, "order": folder, "method": job.method.name }),
            summary: format!("Frozen in {folder}, built from {} by {}", parent.name, job.method.name),
        };
        let kept = project.create_construct(made, &format!("{folder}/plasmids"), Some(&row.parent.id), session.who(), change)?;
        written.push(json!({ "name": row.name, "plasmid": refs::slashed(&kept.path), "length": child.sequence.len() }));
    }

    project.write_folder_meta(&folder, &record(job, &planned))?;

    Ok(json!({
        "job": job.folder,
        "order": folder,
        "method": job.method.name,
        "plasmids": written,
        "to_order": to_order,
        "sheets": written_sheets.iter().map(|s| format!("{}.csv", s.name)).collect::<Vec<_>>(),
        "skipped": skipped.iter().map(|s| json!({ "line": s.line, "name": s.name, "why": s.why })).collect::<Vec<_>>(),
    }))
}

/// The same four sheets a freeze writes into the order's folder, as one workbook somebody can
/// take away: the one thing a plan is FOR is being bought and done, and until now the only way
/// out of Bios was the folder a freeze had already written.
fn save_order_sheet(session: &Session, args: &Args) -> Result<Value, Failure> {
    let worked = Worked::read(session, &args.str("job")?)?;
    let planned = worked.plans(&args.strings("only"))?;
    if planned.is_empty() {
        return fail("nothing to save: no line planned");
    }
    let given = args.str("file")?;
    let path = match given.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(rest)).unwrap_or_else(|| given.clone().into()),
        None => std::path::PathBuf::from(&given),
    };
    if !path.is_absolute() {
        return fail(format!("{given} is not a full path; give the file's absolute path"));
    }
    if path.starts_with(session.project().root()) {
        return fail("that path is inside the project; a sheet saved out of Bios goes outside it, and a frozen order already keeps its own copy");
    }
    let sheets = sheets(&planned);
    let tabs: Vec<bios_core::build::Tab<'_>> =
        sheets.iter().map(|s| bios_core::build::Tab { name: s.name, rows: &s.rows, widths: s.widths }).collect();
    let bytes = bios_core::build::workbook(&tabs);
    bios_project::write_outside_bytes(&path, &bytes, args.opt_bool("overwrite")? == Some(true))?;
    Ok(json!({
        "job": worked.job.folder,
        "file": path.display().to_string(),
        "tabs": sheets.iter().map(|s| json!({ "name": s.name, "rows": s.rows.len().saturating_sub(1) })).collect::<Vec<_>>(),
        "children": planned.len(),
    }))
}

/// ONE SHEET AND THE SAME SHEET WHEREVER IT GOES. The csv written into an order's folder and the
/// tab in a workbook somebody saved are the same rows: a sheet is built once, here, and the
/// caller decides whether it becomes a file in the project or a page of a spreadsheet.
struct Sheet {
    /// Its file is `<name>.csv`, and its tab in a workbook carries the same word.
    name: &'static str,
    /// The header row first, then one row per thing.
    rows: Vec<Vec<String>>,
    /// How wide each column opens in a spreadsheet, in characters.
    widths: &'static [u32],
}

/// The four sheets an order is written as: what to buy, what to make before anything is
/// assembled, what goes in which tube, and what to weigh when it all turns up.
fn sheets(planned: &[(&Resolved, Plan, Construct)]) -> Vec<Sheet> {
    let pieces: Vec<(String, Vec<(String, String)>)> = planned.iter().map(|(row, out, _)| (row.name.clone(), buyable(out))).collect();
    let designs: Vec<DesignPieces> = pieces.iter().map(|(n, p)| DesignPieces { design: n, pieces: p }).collect();
    let order = order_across(&designs);
    let things = things(&planned.iter().map(|(_, out, _)| out).collect::<Vec<_>>());
    vec![
        Sheet { name: "order", rows: order_rows(&order, &things), widths: &[5, 24, 10, 26, 9, 80, 40] },
        Sheet { name: "pcr", rows: pcr_rows(planned), widths: &[24, 24, 22, 22, 9] },
        Sheet { name: "assembly", rows: assembly_rows(planned, &order), widths: &[10, 24, 26, 20, 13, 40] },
        Sheet { name: "arrived", rows: arrived_rows(&order, planned), widths: &[8, 24, 9, 40, 11] },
    ]
}

/// A new folder under `orders/`, never one that is already there: a frozen order is never
/// written over.
fn order_folder(session: &Session, job: &Job, label: Option<String>) -> Result<String, Failure> {
    let base = if job.folder == ROOT { ORDERS.to_string() } else { format!("{}/{ORDERS}", job.folder) };
    if let Some(label) = label {
        let folder = format!("{base}/{}", label.trim());
        return match session.project().folder_meta(&folder) {
            Ok(Some(_)) => fail(format!("{folder} is already there, and a frozen order is never written over")),
            _ => Ok(folder),
        };
    }
    let stamp = bios_project::folder_stamp();
    for n in 1..=99 {
        let folder = format!("{base}/{stamp} order {n}");
        if matches!(session.project().folder_meta(&folder), Ok(None) | Err(_)) {
            return Ok(folder);
        }
    }
    fail("there are already 99 orders under today's date")
}

/// What the folder remembers: the method as it was, and each parent's fingerprint, so that
/// editing a parent afterwards is a difference somebody can see rather than a quiet rewrite.
fn record(job: &Job, planned: &[(&Resolved, Plan, Construct)]) -> bios_project::FolderMeta {
    let mut data = serde_json::Map::new();
    data.insert("job".into(), json!(job.folder));
    data.insert("method".into(), json!(job.method.name));
    data.insert(
        "children".into(),
        json!(
            planned
                .iter()
                .map(|(row, out, parent)| json!({
                    "name": row.name,
                    "parent": parent.name,
                    "parent_fingerprint": fingerprint(&parent.sequence),
                    "length": out.child.as_ref().map(|c| c.sequence.len()),
                }))
                .collect::<Vec<_>>()
        ),
    );
    bios_project::FolderMeta::new("order", data)
}

fn fingerprint(bases: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bases.to_uppercase().as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

// ── THE THREE SHEETS ─────────────────────────────────────────────────────────────────────────

fn csv(rows: &[Vec<String>]) -> String {
    let cell = |c: &String| if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() };
    rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\n") + "\n"
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| (*c).to_string()).collect()
}

/// What arrives in the post. Each distinct thing once, numbered, and the numbers never move.
fn order_rows(order: &bios_core::build::FolderOrder, things: &[(String, Thing)]) -> Vec<Vec<String>> {
    let mut rows = vec![row(&["#", "name", "kind", "what", "length", "sequence", "notes"])];
    for p in &order.pieces {
        let (kind, what, notes) = order_row(p, things);
        rows.push(row(&[&p.n.to_string(), &p.name, kind, &what, &p.length.to_string(), &p.order, &notes]));
    }
    rows
}

/// Pieces nobody sells you. A piece made by PCR has to be made before anything is assembled, and
/// leaving this out is how a plan reads as finished when it is a step short.
fn pcr_rows(planned: &[(&Resolved, Plan, Construct)]) -> Vec<Vec<String>> {
    let mut rows = vec![row(&["piece", "template", "forward", "reverse", "length"])];
    let mut seen: Vec<String> = Vec::new();
    for (_, out, _) in planned {
        for piece in &out.pieces {
            let Source::Amplify { template, oligos, product_bp } = &piece.source else { continue };
            let (f, r) = (name_of(out, oligos.0), name_of(out, oligos.1));
            let key = format!("{template}|{f}|{r}");
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            rows.push(row(&[&piece.name, template, &f, &r, &product_bp.to_string()]));
        }
    }
    rows
}

fn name_of(out: &Plan, i: usize) -> String {
    out.oligos.get(i).map_or_else(String::new, |o| o.name.clone())
}

/// What to combine with what. One line per tube, with the pieces by the number they have on the
/// order sheet, and whatever the method's own rules had to say against it.
/// The sheet somebody fills in at the bench: one line per thing ordered, with the concentration
/// it came back at left empty.
///
/// It is written WITH the order rather than when the DNA arrives, so the numbering is the order's
/// own and the number on the sheet is the number on the tube. It is an ordinary csv beside the
/// others, which means it opens in a spreadsheet and can be filled in by somebody who does not
/// have Bios; `read_order` reads it back and says what to pipette.
/// Its first column is `number` and not `#`, which the table reader takes for a comment: a sheet
/// headed `#` loses its header line and reads its first piece as the column names.
/// What a piece is called on the two bench sheets, and how they are joined.
///
/// A bought piece goes by ITS ORDER NUMBER, because that is the number printed on the tube that
/// turns up — the continuity Max asked for and the reason the order's numbering may never shift.
/// A piece you make yourself was never on an order form and so has no such number; it goes by a
/// tag of its own. Both end up in `arrived.csv`, because both need weighing before they go in.
fn piece_label(bought: Option<usize>, made: usize) -> String {
    bought.map_or_else(|| format!("m{made}"), |n| n.to_string())
}

/// What every piece in a job is called: the number it is bought under, or an `m` tag counted
/// across the whole job in the order the pieces are first met.
///
/// ONE WALK FOR EVERY SURFACE. The order form, the sheets in the folder, the tubes at the bench
/// and the drawing of an assembly all ask this, so the number on the sheet is the number on the
/// tube is the number on the drawing. Two pieces with the same bases are one piece with one name,
/// which is the whole reason the order is taken across the job and not per child.
struct Labels {
    named: Vec<(String, String)>,
}

impl Labels {
    fn across<'a>(order: &bios_core::build::FolderOrder, plans: impl Iterator<Item = &'a Plan>) -> Labels {
        let mut named: Vec<(String, String)> = Vec::new();
        let mut made = 0;
        for plan in plans {
            for piece in &plan.pieces {
                let key = bases_key(&piece.strand());
                if named.iter().any(|(k, _)| *k == key) {
                    continue;
                }
                let bought = number_of(order, &piece.strand());
                if bought.is_none() {
                    made += 1;
                }
                named.push((key, piece_label(bought, made)));
            }
        }
        Labels { named }
    }

    fn label_of(&self, piece: &bios_core::plan::kernel::Piece) -> String {
        let key = bases_key(&piece.strand());
        self.named.iter().find(|(k, _)| *k == key).map_or_else(String::new, |(_, label)| label.clone())
    }
}

/// What `source` means in one phrase, for the bench sheet's `what` column.
fn source_says(piece: &bios_core::plan::kernel::Piece, out: &Plan) -> String {
    use bios_core::plan::kernel::Source;
    match &piece.source {
        Source::Order { what, .. } => what.clone(),
        Source::Have { construct } => format!("have {construct}"),
        Source::Cut { construct, .. } => format!("cut from {construct}"),
        Source::Amplify { template, oligos, .. } => {
            format!("amplified off {template} with {} and {}", name_of(out, oligos.0), name_of(out, oligos.1))
        }
    }
}

/// Every piece that goes in a tube, with the concentration it came back at left empty.
///
/// NOT the order: the order is what you BUY, and a tube also holds what you made — a vector you
/// cut, a backbone you amplified. Both have to be weighed to pipette equimolar, so both are
/// here. An earlier version of this sheet listed the order and nothing else, which left the cut
/// vector off the bench sheet entirely and put the two primers of a PCR on it instead.
fn arrived_rows(order: &bios_core::build::FolderOrder, planned: &[(&Resolved, Plan, Construct)]) -> Vec<Vec<String>> {
    let mut rows = vec![row(&["piece", "name", "length", "what", "ng_per_ul"])];
    for (label, piece, out) in tube_pieces(order, planned) {
        rows.push(row(&[&label, &piece.name, &piece.length().to_string(), &source_says(piece, out), ""]));
    }
    rows
}

/// Every distinct thing that goes in any tube of this order, labelled once and for all.
///
/// Distinct BY ITS BASES, as the order itself is: the same cut vector in nine reactions is one
/// thing to weigh, not nine. A bought piece keeps its order number; the rest are tagged m1, m2 …
/// in the order they first come up, so a tag never moves once the sheet is written.
fn tube_pieces<'a>(
    order: &bios_core::build::FolderOrder,
    planned: &'a [(&Resolved, Plan, Construct)],
) -> Vec<(String, &'a bios_core::plan::kernel::Piece, &'a Plan)> {
    let labels = Labels::across(order, planned.iter().map(|(_, plan, _)| plan));
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (_, plan, _) in planned {
        for piece in &plan.pieces {
            let key = bases_key(&piece.strand());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push((labels.label_of(piece), piece, plan));
        }
    }
    out
}

/// The order number of the thing with these bases, if it was bought.
fn number_of(order: &bios_core::build::FolderOrder, strand: &str) -> Option<usize> {
    let key = bases_key(strand);
    order.pieces.iter().find(|p| bases_key(&p.order) == key).map(|p| p.n)
}

fn assembly_rows(planned: &[(&Resolved, Plan, Construct)], order: &bios_core::build::FolderOrder) -> Vec<Vec<String>> {
    let mut rows = vec![row(&["reaction", "makes", "pieces", "step", "temperature", "notes"])];
    let labels = tube_pieces(order, planned);
    let mut n = 0;
    for (child, out, _) in planned {
        for reaction in &out.reactions {
            // WHAT GOES IN THIS TUBE, which is `Reaction.pieces` and nothing else. This column
            // used to carry the child's whole ORDER — every number bought for it — which is a
            // different set: it left out the vector you cut (nobody bought it) and put in the
            // two primers of a PCR (they made the piece; they do not go in the assembly).
            let numbers = reaction
                .pieces
                .iter()
                .filter_map(|i| out.pieces.get(*i))
                .map(|p| {
                    let key = bases_key(&p.strand());
                    labels.iter().find(|(_, piece, _)| bases_key(&piece.strand()) == key).map_or_else(|| p.name.clone(), |(l, ..)| l.clone())
                })
                .collect::<Vec<_>>()
                .join(" + ");
            if reaction.seams.is_empty() {
                continue;
            }
            n += 1;
            let temperature = reaction.one_temperature.map_or_else(String::new, |t| format!("{} C", t.settled_at));
            let mut notes: Vec<String> = Vec::new();
            notes.extend(out.warnings.iter().cloned());
            rows.push(row(&[&format!("A{n}"), &child.name, &numbers, &reaction.step, &temperature, &notes.join(" ")]));
        }
    }
    rows
}
