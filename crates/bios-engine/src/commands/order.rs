//! The DNA to order: the table a supplier is given, made from a design or a list of pieces. One
//! command, three ways to read it — as TSV to paste, as an `.xlsx` to open, and as a few lines
//! short enough to read in a conversation. Nothing is typed by hand at any point.
//!
//! This is the kernel's job, not a workflow's: no supplier's own column names, no basket, no cart.
//! A plugin that talks to IDT or Twist formats this table; the table itself is here.

use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use bios_core::seq::{self, DNA_TM_DEFAULTS};
use bios_core::xlsx::{self, Cell};
use bios_core::{Construct, Strand};
use serde_json::{Map, Value, json};

use super::sequence::{slice, strand_of};
use crate::refs;
use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, fail};

/// What the table's columns are, in the order an order form reads them. The middle one is the
/// overhang or the tail: bases hanging off a piece that the plasmid does not hold.
const COLUMNS: [&str; 6] = ["name", "sequence", "length", "overhang/tail", "tm", "scale"];

/// The scale an oligo is ordered at when the caller says nothing, in nanomoles: the synthesis scale
/// an ordinary primer order is placed at. Stated in the output, and changeable per piece.
const DEFAULT_SCALE_NMOL: f64 = 25.0;

/// How many bases of a long sequence the chat text shows before the middle is left out.
const SHOWN_BASES: usize = 26;

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    name: "order_sheet",
    description: "The table of DNA to order, made from a design in a plasmid or from a list of pieces given by hand — name, sequence, length, overhang or tail, Tm and synthesis scale — as TSV, as an .xlsx file and as text short enough to read in a chat. Nothing is typed out by hand. Give `plasmid` with `start` and `end` (or `start` and `len`) for a design; give `pieces` for oligos that do not all come from one plasmid, each with its own `sequence`, or a `plasmid` and range, and any 5'/3' tails. Tm is the estimate the rest of Bios uses: nearest-neighbour, SantaLucia 1998, 250 nM total strands, 50 mM Na+, over the whole ordered sequence including its tails. A piece that is not DNA, an ambiguous base where a base is expected, and a range that is not on the plasmid are all refused rather than ordered. The workbook comes back in the answer as base64 as well; nothing is written to disk unless you give `path`, and the project is untouched without it.",
    params: &[
        Param {
            name: "pieces",
            kind: Kind::Objects,
            required: false,
            description: "The pieces to order, when they do not all come from one plasmid. Each: `name` what the tube is called; `sequence` the bases, 5' to 3'; or `plasmid` and `start` (with `end` or `len`, and `strand`) to take them out of a plasmid; `tail_5`/`tail_3` bases added outside what the plasmid holds; `overhang` what already hangs off the piece, when that is what it is; `tm` a Tm measured elsewhere; `scale` the synthesis scale in nmol.",
        },
        Param {
            name: "plasmid",
            kind: Kind::String,
            required: false,
            description: "The plasmid a design is taken out of. Leave it out when every piece carries its own bases.",
        },
        Param {
            name: "start",
            kind: Kind::Integer,
            required: false,
            description: "First base of the design in the plasmid (1-based, inclusive). A piece that gives no plasmid of its own comes from here too.",
        },
        Param {
            name: "end",
            kind: Kind::Integer,
            required: false,
            description: "Last base of it (inclusive). start > end runs through the origin of a circular plasmid. For a piece that is a primer over one end of a range rather than all of it, give `len` instead.",
        },
        Param {
            name: "len",
            kind: Kind::Integer,
            required: false,
            description: "Bases to take from `start` on the given strand, for a piece that is one primer over a range rather than the whole of it.",
        },
        Param {
            name: "strand",
            kind: Kind::String,
            required: false,
            description: "forward (default) or reverse. On `reverse` the sequence taken from the plasmid is the bottom strand read 5' to 3', which is what the tube holds.",
        },
        Param {
            name: "name",
            kind: Kind::String,
            required: false,
            description: "What to call the design, when one plasmid and one range are what is being ordered. Default: the plasmid's own name.",
        },
        Param {
            name: "tail_5",
            kind: Kind::String,
            required: false,
            description: "Bases added to the 5' end of the design (a restriction site, a Gibson arm). They are not on the plasmid; they are part of the tube.",
        },
        Param { name: "tail_3", kind: Kind::String, required: false, description: "The same for the 3' end." },
        Param {
            name: "scale",
            kind: Kind::Number,
            required: false,
            description: "Synthesis scale in nanomoles for every piece that does not give its own. Default 25.",
        },
        Param {
            name: "path",
            kind: Kind::String,
            required: false,
            description: "Where to write the .xlsx, when a file is wanted: a name puts it at the top of the project (order.xlsx), and a path with folders in it goes there (relative to the project, or absolute). Left out, nothing is written anywhere and the workbook comes back as base64. An existing file is never replaced.",
        },
    ],
    effect: Effect::Read,
    run: Run::Call(order_sheet),
}];

/// One tube to order, as it is being gathered.
struct Piece {
    name: String,
    sequence: String,
    tail_5: String,
    tail_3: String,
    overhang: String,
    scale: f64,
    tm: Option<f64>,
}

fn order_sheet(session: &Session, args: &Args) -> Result<Value, Failure> {
    let strands = args.strings("strand");
    let design_plasmid = args.opt_str("plasmid")?;
    let loaded = match design_plasmid.as_deref() {
        Some(_) => Some(session.load(args)?),
        None => None,
    };

    let mut pieces: Vec<Piece> = Vec::new();
    if let Some(loaded) = &loaded {
        let c = &loaded.construct;
        if c.sequence.is_empty() {
            return fail("this plasmid has no sequence to take a design out of");
        }
        let name = args.opt_str("name")?.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| refs::label(&loaded.path));
        let strand = strand_of(args)?.unwrap_or(Strand::Forward);
        let start = args.opt_int("start")?;
        let sequence = match (start, args.opt_int("end")?, args.opt_int("len")?) {
            (Some(start), Some(end), None) => {
                let bases = checked_range(c, start, end, &name)?;
                on_strand(&bases, strand)
            }
            (Some(start), None, Some(len)) => {
                let bases = span(c, start, len, &name)?;
                on_strand(&bases, strand)
            }
            (start, end, len) => {
                return fail(format!(
                    "the design needs its range in the plasmid: give `start` with `end` (or with `len`). {}",
                    what_was_given(start, end, len)
                ));
            }
        };
        pieces.push(Piece {
            name,
            sequence,
            tail_5: args.opt_str("tail_5")?.map(|t| tail(&t)).transpose()?.unwrap_or_default(),
            tail_3: args.opt_str("tail_3")?.map(|t| tail(&t)).transpose()?.unwrap_or_default(),
            overhang: String::new(),
            scale: args.opt_num("scale")?.unwrap_or(DEFAULT_SCALE_NMOL),
            tm: None,
        });
    }

    for (at, piece) in args.objects("pieces").iter().enumerate() {
        let nth = at + 1;
        let name = text(piece, "name")?.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("oligo {nth}"));
        let strand = piece_strand(piece, strands.get(at).map(String::as_str))?;
        let sequence = match text(piece, "sequence")? {
            Some(given) => dna(&given)?,
            None => {
                let plasmid = piece.get("plasmid").and_then(Value::as_str).map(str::to_string).or_else(|| design_plasmid.clone());
                let Some(plasmid) = plasmid else {
                    return fail(format!(
                        "piece {nth} (\"{name}\") gives no `sequence` and no `plasmid` to take one from; give the bases, or a plasmid with a range"
                    ));
                };
                let construct = match loaded.as_ref().filter(|_| Some(plasmid.as_str()) == design_plasmid.as_deref()) {
                    Some(loaded) => loaded.construct.clone(),
                    None => load(session, &plasmid)?.construct,
                };
                match (whole(piece, "start")?, whole(piece, "end")?, whole(piece, "len")?) {
                    (Some(start), Some(end), None) => on_strand(&checked_range(&construct, start, end, &name)?, strand),
                    (Some(start), None, Some(len)) => on_strand(&span(&construct, start, len, &name)?, strand),
                    (start, end, len) => {
                        return fail(format!(
                            "piece {nth} (\"{name}\") takes its sequence from {plasmid} but gives no range: {}. Give `start` with `end`, or `start` with `len`",
                            what_was_given(start, end, len)
                        ));
                    }
                }
            }
        };
        let scale = match piece_scale(piece)? {
            Some(given) => given,
            None => args.opt_num("scale")?.unwrap_or(DEFAULT_SCALE_NMOL),
        };
        pieces.push(Piece {
            name,
            sequence,
            tail_5: text(piece, "tail_5")?.map(|t| tail(&t)).transpose()?.unwrap_or_default(),
            tail_3: text(piece, "tail_3")?.map(|t| tail(&t)).transpose()?.unwrap_or_default(),
            overhang: piece.get("overhang").and_then(Value::as_str).map(str::trim).unwrap_or("").to_string(),
            scale,
            tm: number(piece, "tm")?,
        });
    }
    if pieces.is_empty() {
        return fail("nothing to order: give a plasmid with start and end (or start and len) for a design, or `pieces` for a list of oligos");
    }

    // Name, sequence, length, tail, Tm, scale: one row per tube, in that order, worked out once.
    let mut lines: Vec<String> = Vec::new();
    let mut table: Vec<(String, String, usize, String, Option<f64>, f64)> = Vec::new();
    for p in &pieces {
        let order = format!("{}{}{}", p.tail_5, p.sequence, p.tail_3);
        let tm = p.tm.or_else(|| seq::tm(&order, DNA_TM_DEFAULTS.concentration_nm, DNA_TM_DEFAULTS.sodium_mm).map(round1));
        let tail = describe(p);
        lines.push(format!(
            "  {name}  {length} bp  {tm}  {scale:.0} nmol{tail}",
            name = p.name,
            length = order.chars().count(),
            tm = tm.map_or("no Tm (too short)".to_string(), |t| format!("{t}°C")),
            scale = p.scale,
            tail = if tail.is_empty() { String::new() } else { format!("  tail {tail}") },
        ));
        table.push((p.name.clone(), order, 0, tail, tm, p.scale));
    }
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    let mut own: Vec<String> = Vec::new();
    for (name, order, _, tail, tm, scale) in &table {
        let length = order.chars().count();
        let mut row = Map::new();
        row.insert("name".into(), json!(name));
        row.insert("sequence".into(), json!(order));
        row.insert("length".into(), json!(length));
        row.insert("overhang/tail".into(), json!(tail));
        row.insert("tm".into(), tm.map_or(Value::Null, |t| json!(t)));
        row.insert("scale".into(), json!(scale));
        rows.push(row);
        own.push(shortened(order));
    }
    let saved = save(session, args, &rows)?;
    let text = chat_text(&lines, &own);
    Ok(json!({
        "columns": COLUMNS,
        "rows": rows,
        "tsv": tsv(&rows),
        "text": text,
        "xlsx": saved,
        "scale_nmol": one_scale(&pieces),
    }))
}

fn what_was_given(start: Option<i64>, end: Option<i64>, len: Option<i64>) -> String {
    let mut given: Vec<String> = Vec::new();
    if let Some(start) = start {
        given.push(format!("start {start}"));
    }
    if let Some(end) = end {
        given.push(format!("end {end}"));
    }
    if let Some(len) = len {
        given.push(format!("len {len}"));
    }
    if given.is_empty() { "Nothing was given".to_string() } else { format!("It was given {}", given.join(", ")) }
}

/// The plasmid's bases from `start` to `end`, 1-based and inclusive, refused when they are not
/// there rather than returning bases the plasmid does not have.
fn checked_range(c: &Construct, start: i64, end: i64, name: &str) -> Result<String, Failure> {
    let length = c.len() as i64;
    if start < 1 || end < 1 || start > length || end > length {
        return fail(format!("{name}: {start}..{end} is not on this plasmid, which is {length} bases long; ranges are 1-based and inclusive"));
    }
    if !c.circular && end < start {
        return fail(format!("{name}: start after end runs through the origin, which only a circular plasmid has"));
    }
    Ok(slice(c, start, end))
}

/// `len` bases from `start`, on the top strand, wrapping if the plasmid is circular.
fn span(c: &Construct, start: i64, len: i64, name: &str) -> Result<String, Failure> {
    if len < 1 {
        return fail(format!("{name}: len must be at least 1 base"));
    }
    let length = c.len() as i64;
    if start < 1 || start > length {
        return fail(format!("{name}: start {start} is not on this plasmid, which is {length} bases long; ranges are 1-based and inclusive"));
    }
    if len > length {
        return fail(format!("{name}: {len} bases is longer than the plasmid, which is {length} bases long"));
    }
    let last = if c.circular { (start - 1 + len - 1).rem_euclid(length) + 1 } else { start + len - 1 };
    checked_range(c, start, last, name)
}

/// The bases as the tube holds them: on the bottom strand, the reverse complement, 5' to 3'.
fn on_strand(bases: &str, strand: Strand) -> String {
    match strand {
        Strand::Forward => bases.to_string(),
        Strand::Reverse => seq::revcomp(bases),
    }
}

fn load(session: &Session, plasmid: &str) -> Result<bios_project::Loaded, Failure> {
    let spec = crate::command("order_sheet").ok_or_else(|| Failure("order_sheet is not registered".to_string()))?;
    let args = Args::check(spec, &json!({ "plasmid": plasmid }))?;
    session.load(&args)
}

fn piece_scale(piece: &Map<String, Value>) -> Result<Option<f64>, Failure> {
    number(piece, "scale")
}

/// A number from a piece's own map: a decimal where a decimal was given, and never a string read
/// as one.
fn number(piece: &Map<String, Value>, key: &str) -> Result<Option<f64>, Failure> {
    match piece.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_f64().map(Some).ok_or_else(|| Failure(format!("{key} must be a number"))),
        Some(_) => fail(format!("{key} must be a number")),
    }
}

/// What hangs off this piece: the tails that were given, and its overhang where that is what it is.
fn describe(p: &Piece) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !p.tail_5.is_empty() {
        parts.push(format!("5' {}", p.tail_5));
    }
    if !p.tail_3.is_empty() {
        parts.push(format!("3' {}", p.tail_3));
    }
    if !p.overhang.is_empty() {
        parts.push(format!("overhang {}", p.overhang));
    }
    parts.join(" / ")
}

/// The one synthesis scale when every piece is ordered at the same one, and null when they differ.
fn one_scale(pieces: &[Piece]) -> Value {
    let mut scales: Vec<f64> = pieces.iter().map(|p| p.scale).collect();
    scales.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    scales.dedup();
    match scales.as_slice() {
        [one] => json!(one),
        _ => Value::Null,
    }
}

/// The table as TSV: the thing a person pastes into a spreadsheet, a header row first.
fn tsv(rows: &[Map<String, Value>]) -> String {
    let mut out = COLUMNS.join("\t");
    for row in rows {
        out.push('\n');
        let cells: Vec<String> = COLUMNS
            .iter()
            .map(|column| match row.get(*column) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => number_text(n.as_f64().unwrap_or_default()),
                _ => String::new(),
            })
            .collect();
        out.push_str(&cells.join("\t"));
    }
    out
}

/// The whole thing as a few lines: what is being ordered, then the shape of each tube. A person
/// reading a conversation sees the order at a glance; the sequence itself is in the table.
fn chat_text(lines: &[String], shown: &[String]) -> String {
    let mut out = format!("{} to order:\n", lines.len());
    for (line, bases) in lines.iter().zip(shown) {
        out.push_str(line);
        out.push('\n');
        out.push_str(&format!("    {bases}\n"));
    }
    out
}

/// A long sequence with its middle left out, so a line does not wrap across a screen.
fn shortened(order: &str) -> String {
    let length = order.chars().count();
    if length <= SHOWN_BASES {
        return order.to_string();
    }
    let half = SHOWN_BASES / 2;
    let head: String = order.chars().take(half).collect();
    let tail: String = order.chars().skip(length - half).collect();
    format!("{head}…{tail} ({length} bases)")
}

/// Bases added to a piece that the plasmid does not hold. An ambiguous letter is not one of them:
/// a tube cannot be ordered with an N in it, and guessing which base was meant is how the wrong
/// thing arrives.
fn tail(given: &str) -> Result<String, Failure> {
    let cleaned: String = given.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_uppercase).collect();
    if let Some(bad) = cleaned.chars().find(|c| !matches!(c, 'A' | 'C' | 'G' | 'T')) {
        return fail(format!("the tail \"{given}\" holds \"{bad}\", which is not a DNA base; give only A, C, G and T, whitespace allowed"));
    }
    Ok(cleaned)
}

fn piece_strand(piece: &Map<String, Value>, words: Option<&str>) -> Result<Strand, Failure> {
    match piece.get("strand").and_then(Value::as_str).or(words) {
        None | Some("forward") => Ok(Strand::Forward),
        Some("reverse") => Ok(Strand::Reverse),
        Some(other) => fail(format!("strand must be forward or reverse, not {other}")),
    }
}

/// A whole number from a piece's own map.
fn whole(piece: &Map<String, Value>, key: &str) -> Result<Option<i64>, Failure> {
    match piece.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_i64().map(Some).ok_or_else(|| Failure(format!("{key} must be a whole number"))),
        Some(_) => fail(format!("{key} must be a whole number")),
    }
}

fn text(piece: &Map<String, Value>, key: &str) -> Result<Option<String>, Failure> {
    match piece.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string())),
        Some(_) => fail(format!("{key} must be text")),
    }
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// A number as the table writes one: a whole number without a decimal point, so 25 nmol reads as
/// `25` and not `25.0`, and everything else with the one decimal an order reads.
fn number_text(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        return format!("{}", number as i64);
    }
    let mut text = format!("{number:.1}");
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    text
}

/// Bases that are DNA and nothing else. A protein, a gap or an ambiguous letter is refused by
/// name: a tube cannot be ordered with an `N` in it, and guessing which base was meant is how the
/// wrong thing arrives.
fn dna(given: &str) -> Result<String, Failure> {
    let cleaned: String = given.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_digit()).flat_map(char::to_uppercase).collect();
    if cleaned.is_empty() {
        return fail("that piece holds no bases");
    }
    if let Some(bad) = cleaned.chars().find(|c| !matches!(c, 'A' | 'C' | 'G' | 'T')) {
        return fail(format!("\"{given}\" is not DNA: it holds \"{bad}\", which is not a base. Give only A, C, G and T"));
    }
    Ok(cleaned)
}

/// The workbook: the same six columns as the TSV, typed, so lengths and Tm sort in the program.
///
/// It always comes back as base64, so a caller that has somewhere of its own to put it needs no
/// file at all. Only a caller that gives `path` has a file written, and only where it asked: the
/// project is not touched otherwise, which is what `effect: read` promises.
fn save(session: &Session, args: &Args, rows: &[Map<String, Value>]) -> Result<Value, Failure> {
    let cells: Vec<Vec<Cell<'_>>> = rows
        .iter()
        .map(|row| {
            COLUMNS
                .iter()
                .map(|column| match row.get(*column) {
                    Some(Value::String(s)) => Cell::Text(s),
                    Some(Value::Number(n)) => n.as_f64().map_or(Cell::Blank, Cell::Number),
                    _ => Cell::Blank,
                })
                .collect()
        })
        .collect();
    let sheet = xlsx::Sheet { name: "Order", header: &COLUMNS, rows: &cells, widths: &[26, 44, 8, 18, 8, 8] };
    let bytes = xlsx::sheet(&sheet).map_err(Failure)?;
    let Some(wanted) = args.opt_str("path")? else {
        return Ok(json!({ "bytes": bytes.len(), "base64": BASE64.encode(&bytes) }));
    };
    let wanted = wanted.trim();
    let path = if Path::new(wanted).is_absolute() { PathBuf::from(wanted) } else { session.project_root().join(wanted) };
    if wanted.is_empty() || path.file_name().is_none() {
        return fail(format!("\"{wanted}\" is not a file to write; give a name such as order.xlsx, or a path"));
    }
    if path.exists() {
        return fail(format!("{} is already there. Give another name, or read it first — nothing here is overwritten", path.display()));
    }
    if let Some(folder) = path.parent().filter(|folder| !folder.exists()) {
        std::fs::create_dir_all(folder).map_err(|e| Failure(format!("{}: {e}", folder.display())))?;
    }
    std::fs::write(&path, &bytes).map_err(|e| Failure(format!("{}: {e}", path.display())))?;
    // Read back what was written, so a write that did not land is not reported as one that did.
    let written = std::fs::read(&path).map_err(|e| Failure(format!("{}: {e}", path.display())))?;
    if written != bytes {
        return fail(format!("{} was written but does not read back the same; nothing is reported written until it is", path.display()));
    }
    let written_as = if path.starts_with(session.project_root()) {
        refs::slashed(path.strip_prefix(session.project_root()).unwrap_or(&path))
    } else {
        path.display().to_string()
    };
    Ok(json!({ "path": written_as, "bytes": bytes.len(), "base64": BASE64.encode(&bytes) }))
}
