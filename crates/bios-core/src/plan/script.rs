//! Running a cloning method, which is code.
//!
//! A method is a script with one entry point, `pub fn plan(job)`, which is handed the parent, the
//! opening and the inserts, and returns the ring of pieces to make. That is the whole contract.
//! Gibson is the code right there; a method nobody anticipated is a new file and no change to
//! Bios.
//!
//! **Why this is safe.** The script PROPOSES and Bios VERIFIES, and the script cannot reach the
//! verification. `plan::simulate` rebuilds the product from only the strings a supplier would be
//! sent, finding each join by searching for it, and runs the designed oligos through a second
//! engine with its own coordinate model. A method that is wrong about its chemistry produces a
//! plan that does not rebuild, and it has no way to say otherwise. That is a stronger guarantee
//! than the schema this replaced, which let a file *claim* a rule and be answered with silence.
//!
//! **What a method cannot do.** The context is built with `with_config(false)`, so there is no
//! `print` and no stdio, and nothing is installed but [`crate::plan::skills`]. It therefore has no
//! file, no network, no clock and no way into the rest of Bios. It runs inside an instruction
//! budget and an allocation limit, so a method with a runaway loop cannot hang Bios or exhaust it.

use std::sync::Arc;

use rune::runtime::{Object, Value};
use rune::{Context, Diagnostics, Source, Sources, Unit, Vm};

use crate::plan::skills::{At, InsertRef, Job, Parent};

use crate::plan::kernel::{Carry, End, Phosphate, Piece, Seam, Settled, Side, Source as PieceSource};
use crate::plan::{Insert, Oligo, Refusal, Where};
use crate::primer_design::DesignedPrimer;

/// How much a method may do before Bios stops it. Generous for a solver that walks a temperature
/// over a few hundred bases at each of a dozen junctions, and far short of a hang.
const BUDGET: usize = 50_000_000;
/// How much a method may allocate. A method handles sequence, not libraries of it.
const MEMORY: usize = 64 * 1024 * 1024;

/// A method: its source, compiled.
#[derive(Clone)]
pub struct Method {
    pub name: String,
    pub source: String,
    unit: Arc<Unit>,
    runtime: Arc<rune::runtime::RuntimeContext>,
}

impl std::fmt::Debug for Method {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Method").field("name", &self.name).finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodError {
    /// The line in the method's own source, when the language could point at one.
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for MethodError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for MethodError {}

fn bad<T>(message: impl Into<String>) -> Result<T, MethodError> {
    Err(MethodError { line: None, message: message.into() })
}

/// The language a method is written in, with only Bios's skills in it.
fn context() -> Result<Context, MethodError> {
    // `false` leaves out `print`, `println` and `dbg`: a method has nowhere to write.
    let mut context = match Context::with_config(false) {
        Ok(c) => c,
        Err(e) => return bad(format!("the method language would not start: {e}")),
    };
    match crate::plan::skills::module() {
        Ok(module) => {
            if let Err(e) = context.install(module) {
                return bad(format!("Bios's own skills would not install: {e}"));
            }
        }
        Err(e) => return bad(format!("Bios's own skills would not build: {e}")),
    }
    Ok(context)
}

/// Compile a method. Every mistake in it is found here rather than halfway through a job.
pub fn compile(name: &str, source: &str) -> Result<Method, MethodError> {
    let context = context()?;
    let runtime = match context.runtime() {
        Ok(r) => Arc::new(r),
        Err(e) => return bad(format!("the method language would not start: {e}")),
    };

    let mut sources = Sources::new();
    let file = match Source::new(name, source) {
        Ok(s) => s,
        Err(e) => return bad(format!("the method's text could not be read: {e}")),
    };
    if sources.insert(file).is_err() {
        return bad("the method's text could not be read");
    }

    let mut diagnostics = Diagnostics::new();
    let built = rune::prepare(&mut sources).with_context(&context).with_diagnostics(&mut diagnostics).build();

    let unit = match built {
        Ok(unit) => unit,
        Err(_) => {
            // The first real complaint, with the line it is on, in the method's own file.
            let (line, message) = first_complaint(&diagnostics, &sources);
            return Err(MethodError { line, message });
        }
    };
    Ok(Method { name: name.to_string(), source: source.to_string(), unit: Arc::new(unit), runtime })
}

/// What the compiler objected to, in its own words, with the line and the source quoted.
///
/// Rune's own diagnostics are better than anything reworded: they point at the span and show the
/// line. A method is code, so its mistakes should read like a compiler's, which is what a person
/// writing one expects.
fn first_complaint(diagnostics: &Diagnostics, sources: &Sources) -> (Option<usize>, String) {
    let mut buffer = rune::termcolor::Buffer::no_color();
    if diagnostics.emit(&mut buffer, sources).is_err() {
        return (None, "the method would not compile".to_string());
    }
    let text = String::from_utf8_lossy(buffer.as_slice()).trim_end().to_string();
    // "method.rn:12:5: error: ..." — pull the line number out for the caller that wants one.
    let line = text.split(':').nth(1).and_then(|n| n.trim().parse::<usize>().ok());
    if text.is_empty() { (None, "the method would not compile".to_string()) } else { (line, text) }
}

// ── WHAT THE METHOD IS HANDED ────────────────────────────────────────────────────────────────

/// The job, as a method sees it. Typed rather than a bag of fields, so a method that reaches for
/// something that is not there is a compile error in the method rather than a silent `()`.
fn job_value(parent: &crate::model::Construct, at: &Where, inserts: &[Insert]) -> Job {
    let shown = match at {
        Where::After(n) => At { kind: "point".into(), after: *n, from: 0, to: 0, enzymes: Vec::new(), arc: String::new() },
        Where::Span { from, to } => At { kind: "span".into(), after: 0, from: *from, to: *to, enzymes: Vec::new(), arc: String::new() },
        Where::Whole => At { kind: "whole".into(), after: 0, from: 0, to: 0, enzymes: Vec::new(), arc: String::new() },
        Where::Enzymes { names, arc, .. } => At {
            kind: "enzymes".into(),
            after: 0,
            from: 0,
            to: 0,
            enzymes: names.to_vec(),
            arc: match arc {
                Some(crate::gibson::OpeningArc::Between) => "between".into(),
                Some(crate::gibson::OpeningArc::Origin) => "origin".into(),
                None => String::new(),
            },
        },
    };
    Job {
        parent: Parent { name: parent.name.clone(), bases: parent.sequence.clone(), circular: parent.circular, length: parent.sequence.len() as i64 },
        at: shown,
        inserts: inserts.iter().map(|i| InsertRef { name: i.name.clone(), bases: i.bases.clone(), length: i.bases.len() as i64 }).collect(),
    }
}

// ── WHAT THE METHOD RETURNS ──────────────────────────────────────────────────────────────────

/// A method's answer, before Bios works out the seams, the child and whether it is true.
#[derive(Clone, Debug, Default)]
pub struct Proposal {
    pub pieces: Vec<Piece>,
    pub oligos: Vec<Oligo>,
    pub steps: Vec<StepProposal>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct StepProposal {
    pub name: String,
    pub enzymes: Vec<String>,
    pub kinase: bool,
    pub all_pieces: bool,
    /// The one temperature this tube runs at, when the method works to one.
    ///
    /// Only the method can say this, because only the method knows whether its junctions were
    /// sized to a shared temperature at all: Gibson's walk settles on one and every arm is cut to
    /// it, while a ligation has nothing of the kind. `None` means "this method does not work to a
    /// temperature", which is not the same as "nobody worked it out".
    pub one_temperature: Option<Settled>,
}

/// Run a method on one job.
pub fn run(method: &Method, parent: &crate::model::Construct, at: &Where, inserts: &[Insert]) -> Result<Proposal, Refusal> {
    let refusal = |message: String| Refusal { limit: String::new(), measured: 0, allowed: 0, says: message, instead: Vec::new() };

    let mut vm = Vm::new(Arc::clone(&method.runtime), Arc::clone(&method.unit));
    let job = job_value(parent, at, inserts);

    // A method that will not stop is stopped. The budget is counted per VM instruction, which is
    // why every skill it can call is linear in its input: a native function that spun for a long
    // time would not be seen by this.
    let called = rune::runtime::budget::with(BUDGET, rune::alloc::limit::with(MEMORY, || vm.call(["plan"], (job,)))).call();

    let returned = match called {
        Ok(value) => value,
        Err(e) => {
            let said = format!("{e}");
            // Rune calls budget exhaustion `limited`.
            if said.contains("budget") || said.contains("Budget") || said.contains("limited") {
                return Err(refusal(format!(
                    "the method \"{}\" did not finish: it ran past the work Bios allows one plan, which usually means a loop with no way out",
                    method.name
                )));
            }
            return Err(refusal(format!("the method \"{}\" stopped: {said}", method.name)));
        }
    };

    read_proposal(&returned, method).map_err(refusal)
}

fn read_proposal(value: &Value, method: &Method) -> Result<Proposal, String> {
    let object = match value.borrow_ref::<Object>() {
        Ok(o) => o,
        Err(_) => {
            return Err(format!(
                "the method \"{}\" returned {}, and a method returns either a refusal or a ring of pieces",
                method.name,
                crate::plan::skills::short(value)
            ));
        }
    };

    // A refusal is the method's own sentence, and goes in front of a person unchanged.
    if let Some(says) = string_at(&object, "refused") {
        return Err(says);
    }

    let mut out = Proposal::default();
    for note in strings_at(&object, "warnings") {
        out.warnings.push(note);
    }
    for (i, item) in list_at(&object, "oligos").iter().enumerate() {
        out.oligos.push(read_oligo(item, i)?);
    }
    let pieces = list_at(&object, "pieces");
    if pieces.is_empty() {
        return Err(format!("the method \"{}\" returned no pieces and no refusal, so there is nothing to make", method.name));
    }
    for (i, item) in pieces.iter().enumerate() {
        out.pieces.push(read_piece(item, i, out.oligos.len())?);
    }
    for item in list_at(&object, "steps").iter() {
        out.steps.push(read_step(item)?);
    }
    if out.steps.is_empty() {
        out.steps.push(StepProposal { name: "assemble".to_string(), enzymes: Vec::new(), kinase: false, all_pieces: true, one_temperature: None });
    }
    Ok(out)
}

// ── READING THE PIECES BACK ──────────────────────────────────────────────────────────────────

fn field(object: &Object, key: &str) -> Option<Value> {
    object.get(key).cloned()
}

fn string_at(object: &Object, key: &str) -> Option<String> {
    let value = field(object, key)?;
    value.borrow_string_ref().ok().map(|s| s.to_string())
}

fn int_at(object: &Object, key: &str) -> Option<i64> {
    field(object, key)?.as_integer::<i64>().ok()
}

fn float_at(object: &Object, key: &str) -> Option<f64> {
    let value = field(object, key)?;
    match value.as_float() {
        Ok(f) => Some(f),
        Err(_) => value.as_integer::<i64>().ok().map(|n| n as f64),
    }
}

fn bool_at(object: &Object, key: &str) -> Option<bool> {
    field(object, key)?.as_bool().ok()
}

fn list_at(object: &Object, key: &str) -> Vec<Value> {
    match field(object, key) {
        Some(value) => match value.borrow_ref::<rune::runtime::Vec>() {
            Ok(items) => items.iter().cloned().collect(),
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    }
}

fn strings_at(object: &Object, key: &str) -> Vec<String> {
    list_at(object, key).iter().filter_map(|v| v.borrow_string_ref().ok().map(|s| s.to_string())).collect()
}

fn object_of(value: &Value, what: &str) -> Result<Object, String> {
    match value.borrow_ref::<Object>() {
        Ok(o) => rune::alloc::clone::TryClone::try_clone(&*o).map_err(|_| format!("{what} was too large to read")),
        Err(_) => Err(format!("{what} should be an object, and is {}", crate::plan::skills::short(value))),
    }
}

fn read_oligo(value: &Value, i: usize) -> Result<Oligo, String> {
    let o = object_of(value, &format!("oligo {}", i + 1))?;
    let name = string_at(&o, "name").unwrap_or_else(|| format!("oligo {}", i + 1));
    let Some(sequence) = string_at(&o, "sequence") else {
        return Err(format!("oligo \"{name}\" has no `sequence`"));
    };
    let tail = string_at(&o, "tail").unwrap_or_default();
    if !sequence.ends_with(tail.as_str()) && !sequence.starts_with(tail.as_str()) && !tail.is_empty() {
        return Err(format!("oligo \"{name}\" has a `tail` that is not part of its own `sequence`"));
    }
    let anneal = sequence.get(tail.len()..).unwrap_or("").to_string();
    let primer = DesignedPrimer {
        sequence: sequence.clone(),
        tail,
        anneal: anneal.clone(),
        start: int_at(&o, "anneal_from").unwrap_or(0).max(0) as usize,
        end: int_at(&o, "anneal_to").unwrap_or(0).max(0) as usize,
        forward: bool_at(&o, "forward").unwrap_or(true),
        tm: float_at(&o, "tm").or_else(|| crate::primer_design::anneal_tm(&anneal)),
        gc: crate::plan::skills::gc_of(&anneal),
        length: sequence.len(),
        // The method says the bases; Bios says what is wrong with them. An oligo's liabilities are
        // not a method's business and must not be something a method can understate.
        flags: crate::primer_quality::primer_flags(&sequence),
        hairpin: crate::primer_quality::hairpins(&sequence),
    };
    Ok(Oligo { name, primer, what: string_at(&o, "what").unwrap_or_else(|| "primer".to_string()) })
}

fn read_piece(value: &Value, i: usize, oligos: usize) -> Result<Piece, String> {
    let o = object_of(value, &format!("piece {}", i + 1))?;
    let name = string_at(&o, "name").unwrap_or_else(|| format!("piece {}", i + 1));
    let middle = string_at(&o, "middle").unwrap_or_default().to_uppercase();

    let left = read_end(&o, "left", &name, oligos)?;
    let right = read_end(&o, "right", &name, oligos)?;
    let source = read_source(&o, &name, &middle, &left, &right, oligos)?;

    Ok(Piece {
        name,
        source,
        middle,
        left,
        right,
        flippable: bool_at(&o, "flippable").unwrap_or(false),
        pooled: bool_at(&o, "pooled").unwrap_or(false),
        notes: strings_at(&o, "notes"),
    })
}

fn read_source(o: &Object, name: &str, middle: &str, left: &End, right: &End, oligos: usize) -> Result<PieceSource, String> {
    let bp = (left.carry_bases.len() + middle.len() + right.carry_bases.len()) as i64;
    let kind = string_at(o, "source").unwrap_or_else(|| "order".to_string());
    match kind.as_str() {
        "order" => Ok(PieceSource::Order { what: string_at(o, "what").unwrap_or_else(|| "fragment".to_string()), bp }),
        "have" => Ok(PieceSource::Have { construct: string_at(o, "template").unwrap_or_else(|| name.to_string()) }),
        "cut" => {
            let (from, to) = (int_at(o, "kept_from"), int_at(o, "kept_to"));
            match (from, to) {
                (Some(from), Some(to)) => {
                    Ok(PieceSource::Cut { construct: string_at(o, "template").unwrap_or_else(|| name.to_string()), kept: (from, to) })
                }
                _ => Err(format!("piece \"{name}\" is cut, so it needs `kept_from` and `kept_to`: where on the template it came from")),
            }
        }
        "amplify" => {
            let (f, r) = (int_at(o, "forward"), int_at(o, "reverse"));
            let (Some(f), Some(r)) = (f, r) else {
                return Err(format!("piece \"{name}\" is amplified, so it needs `forward` and `reverse`: which of the oligos made it"));
            };
            for (which, index) in [("forward", f), ("reverse", r)] {
                if index < 0 || index as usize >= oligos {
                    return Err(format!(
                        "piece \"{name}\" names oligo {index} as its {which} primer, and the method returned {oligos} oligos (they are numbered from 0)"
                    ));
                }
            }
            Ok(PieceSource::Amplify {
                template: string_at(o, "template").unwrap_or_else(|| name.to_string()),
                oligos: (f as usize, r as usize),
                product_bp: bp,
            })
        }
        other => {
            Err(format!("piece \"{name}\" says it comes from \"{other}\". A piece is \"order\" (bought), \"amplify\" (PCR), \"cut\" or \"have\""))
        }
    }
}

fn read_end(piece: &Object, side: &str, name: &str, oligos: usize) -> Result<End, String> {
    let Some(value) = field(piece, side) else {
        return Err(format!("piece \"{name}\" has no `{side}` end. Every piece has two, and a method says what each one is"));
    };
    let o = object_of(&value, &format!("the {side} end of piece \"{name}\""))?;
    let what = format!("the {side} end of piece \"{name}\"");

    let bases = string_at(&o, "bases").unwrap_or_default().to_uppercase();
    let kind = string_at(&o, "carry").unwrap_or_else(|| if bases.is_empty() { "native".to_string() } else { "neighbour".to_string() });

    // How many of the carry's bases reach the PRODUCT. All of them, unless an enzyme in the tube
    // takes the rest off — which is what a Type IIS tail is, and the one thing the schema this
    // replaced could not say at all. The bases that survive are always the ones next to `middle`.
    let keep = match int_at(&o, "keep") {
        None => bases.len() as i64,
        Some(n) if n < 0 => return Err(format!("{what} keeps {n} bases, which is not a number of bases")),
        Some(n) if n > bases.len() as i64 => {
            return Err(format!("{what} keeps {n} of its {} carried bases, which is more than it carries", bases.len()));
        }
        Some(n) => n,
    };

    let carry = match kind.as_str() {
        "native" => Carry::Native,
        "as_cut" => Carry::AsCut,
        "neighbour" => Carry::Neighbour { bp: bases.len() as i64 },
        "seam" => Carry::Seam { bp: bases.len() as i64 },
        "tail" => Carry::Tail { enzyme: string_at(&o, "enzyme").unwrap_or_default(), overhang: survives(&bases, keep, side) },
        other => {
            return Err(format!(
                "{what} is carried by \"{other}\". An end is \"neighbour\" (a copy of what it meets), \"seam\" (new bases on an oligo tail), \"tail\" (a tail an enzyme cuts back), \"as_cut\" or \"native\""
            ));
        }
    };

    let built_by = match int_at(&o, "built_by") {
        None => None,
        Some(n) if n < 0 || n as usize >= oligos => {
            return Err(format!("{what} says oligo {n} built it, and the method returned {oligos} oligos (they are numbered from 0)"));
        }
        Some(n) => Some(n as usize),
    };

    Ok(End {
        carry,
        carry_bases: bases,
        cut: None,
        phosphate: match string_at(&o, "phosphate").unwrap_or_default().as_str() {
            "present" | "kinased" | "from_cut" => Phosphate::Present,
            "absent" | "none" => Phosphate::Absent,
            _ => Phosphate::NotApplicable,
        },
        parent_anneal: match (int_at(&o, "parent_from"), int_at(&o, "parent_to")) {
            (Some(from), Some(to)) => Some((from, to)),
            _ => None,
        },
        tm: float_at(&o, "tm").or_else(|| crate::gibson::gibson_tm(&string_at(&o, "bases").unwrap_or_default())),
        built_by,
        // The same field a tail names its enzyme in, read for every carry: a cut end says what
        // cut it the same way.
        made_by: string_at(&o, "enzyme").filter(|named| !named.trim().is_empty()),
    })
}

/// The part of a carry that reaches the product: the bases next to `middle`.
///
/// A left end's carry runs up to the middle, so what survives is its last `keep`; a right end's
/// runs away from it, so what survives is its first `keep`. Stating it once here is what keeps a
/// method from having to know which way round its own tails are.
pub(crate) fn survives(bases: &str, keep: i64, side: &str) -> String {
    let keep = keep.clamp(0, bases.len() as i64) as usize;
    if side == "left" { bases.get(bases.len() - keep..).unwrap_or("").to_string() } else { bases.get(..keep).unwrap_or("").to_string() }
}

fn read_step(value: &Value) -> Result<StepProposal, String> {
    let o = object_of(value, "a step")?;
    Ok(StepProposal {
        name: string_at(&o, "name").unwrap_or_else(|| "assemble".to_string()),
        enzymes: strings_at(&o, "enzymes"),
        kinase: bool_at(&o, "kinase").unwrap_or(false),
        all_pieces: bool_at(&o, "all_pieces").unwrap_or(true),
        one_temperature: read_temperature(&o),
    })
}

/// `one_temperature: #{ asked_for: 65.0, settled_at: 64.2 }` on a step, if it says so.
///
/// A step that gives only `settled_at` asked for what it got, which is the honest reading: a
/// method that names one temperature was not compromising towards another.
fn read_temperature(o: &Object) -> Option<Settled> {
    let value = field(o, "one_temperature")?;
    let inner = value.borrow_ref::<Object>().ok()?;
    let settled_at = float_at(&inner, "settled_at")?;
    Some(Settled { asked_for: float_at(&inner, "asked_for").unwrap_or(settled_at), settled_at })
}

// ── FROM A RING OF PIECES TO THE MOLECULE IT MAKES ───────────────────────────────────────────
//
// This is the one rule that replaced a whole section of the schema. A method used to have to
// declare what its junctions read — `shared_once`, `both_in_order`, `overhang_once` — and those
// were three code paths. They are not three rules. They are one:
//
//     IF THE BASES ONE END BRINGS TO A JUNCTION ARE ALREADY THERE ON THE OTHER SIDE, THE PRODUCT
//     READS THEM ONCE. OTHERWISE IT READS BOTH, IN ORDER.
//
// Gibson's arm is a copy of what the piece before it already ends with, so once — and note the
// backbone does not have to declare anything for that to be true, which is why its primers carry
// no tail. A sticky end's overhang is reported by `digest.rs` as the same plus-strand bases on
// both fragments, so once; Golden Gate's four surviving bases are the same thing. Q5's two primer
// tails are different new bases, and LCR's blunt ends carry none, so both in order — which for
// empty carries is simply abutted.
//
// A method therefore says nothing at all about its junctions. It says what each end carries and
// how much of that survives the tube, and what the product reads follows from the bases.

/// How many of an end's carried bases reach the product.
///
/// All of them, unless an enzyme in the tube takes the rest off. `Carry::Tail` names what is left
/// behind, so its length is the answer; every other carry survives whole. This is the one thing
/// the schema could not say, and the reason Golden Gate could not be a method file.
fn kept(end: &End) -> i64 {
    match &end.carry {
        Carry::Tail { overhang, .. } => overhang.len() as i64,
        _ => end.carry_bases.len() as i64,
    }
}

fn left_of(piece: &Piece) -> String {
    survives(&piece.left.carry_bases, kept(&piece.left), "left")
}

fn right_of(piece: &Piece) -> String {
    survives(&piece.right.carry_bases, kept(&piece.right), "right")
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// Whether the bases this end brings CAN be the stretch it shares with its neighbour.
///
/// `Carry::Seam` is new DNA "in neither neighbour" by its own definition — the two 5' tails of a
/// divergent primer pair, each carrying its own half of a change — so two such ends ABUT. They
/// never spell one stretch between them, however alike they read.
///
/// WHY THIS IS ASKED OF THE CARRY AND NOT OF THE STRING. Sharing used to be inferred from what
/// had been written: an end whose bases were already at the tail of the product was taken for a
/// copy of them. For a whole-plasmid mutagenesis that is a coincidence, not a copy — the change
/// is split in half across the two tails, and a half that happened to begin with the same base
/// as the other was trimmed away as a duplicate. The product came out short by half the change,
/// with the right length for no change at all and the wrong sequence. The second engine caught
/// the length and said so, which is why no such plasmid was ever reported as checked; what it
/// could not do was make the plan right.
fn may_share(end: &End) -> bool {
    !matches!(end.carry, Carry::Seam { .. })
}

/// What a ring of pieces makes: the molecule, every bond the reaction has to form, and where each
/// piece landed on it.
///
/// All three come off ONE walk, so a junction's position on the product is where it actually
/// landed rather than something counted a second time and hoped to agree.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembled {
    pub sequence: String,
    /// One per piece, in ring order: `seams[i]` is the junction AFTER piece `i`.
    pub seams: Vec<Seam>,
    /// One per piece, in ring order: the stretch of the child that piece occupies, 0-based
    /// inclusive, `from > to` running through the origin.
    ///
    /// NEIGHBOURS OVERLAP wherever their join is a stretch they share. That is not slack in the
    /// arithmetic to be tidied away; it is what makes the pieces join, and on a picture of the
    /// assembly it is the one thing worth seeing.
    pub places: Vec<(i64, i64)>,
}

/// The molecule a ring of pieces makes, and every bond the reaction has to form.
///
/// Walked once, so a junction's position on the product is where it actually landed rather than
/// something counted a second time and hoped to agree.
pub fn assemble(pieces: &[Piece]) -> Result<Assembled, String> {
    if pieces.is_empty() {
        return Err("there are no pieces".to_string());
    }
    let n = pieces.len();
    let mut out = String::new();
    // Where each piece's own content began, so a junction can be placed afterwards.
    let mut joins: Vec<(usize, String)> = Vec::with_capacity(n);
    // Where each piece sits on what is being written, 0-based and inclusive.
    let mut places: Vec<(i64, i64)> = Vec::with_capacity(n);

    for (i, piece) in pieces.iter().enumerate() {
        let left = left_of(piece);
        // The bases this end brings may already be written: that IS the shared junction — but
        // only where both ends are the kind that CAN share one (`may_share`).
        let shares = may_share(&piece.left) && i > 0 && pieces.get(i - 1).is_some_and(|p| may_share(&p.right));
        let already = shares && !left.is_empty() && out.len() >= left.len() && out.get(out.len() - left.len()..).is_some_and(|t| same(t, &left));
        if !already {
            out.push_str(&left);
        }
        // This piece begins at the first base it contributes, which is the start of its left
        // carry whether that carry was just written or was already there as the shared junction.
        let start = out.len().saturating_sub(left.len());
        if i > 0 {
            // The junction before this piece reads either the stretch they share, or both ends.
            let reads = if already { left.clone() } else { format!("{}{}", right_of(&pieces[i - 1]), left) };
            let at = out.len().saturating_sub(reads.len());
            joins.push((at, reads));
        }
        out.push_str(&piece.middle);
        out.push_str(&right_of(piece));
        places.push((start as i64, out.len().saturating_sub(1) as i64));
    }

    // Closing the ring is the same join, between the last piece's right end and the first's left.
    let (last, first) = (right_of(&pieces[n - 1]), left_of(&pieces[0]));
    // ON A RING OF ONE THESE ARE THE TWO ENDS OF THE SAME PIECE, which is exactly where a carry
    // of new DNA must not be mistaken for a shared stretch.
    let could = may_share(&pieces[n - 1].right) && may_share(&pieces[0].left);
    let closing = if !could {
        String::new()
    } else if same(&last, &first) {
        last.clone()
    } else if !last.is_empty() && out.starts_with(last.as_str()) && out.ends_with(last.as_str()) {
        // The far arm was a copy of what the ring already begins with.
        last.clone()
    } else {
        String::new()
    };
    if !closing.is_empty() {
        let keep = out.len().saturating_sub(closing.len());
        out = out.get(..keep).unwrap_or("").to_string();
    }
    if out.is_empty() {
        return Err("the pieces make nothing".to_string());
    }
    // WHERE THE CLOSING JUNCTION IS, which is not the end of what was written. When the two ends
    // share a stretch, the copy at the end has just been trimmed off and the one that remains is
    // the one the ring BEGINS with. When they share nothing, the junction straddles the origin:
    // the last piece's end, then the first piece's start.
    let at = if closing.is_empty() { out.len().saturating_sub(last.len()) } else { 0 };
    joins.push((at, if closing.is_empty() { format!("{last}{first}") } else { closing }));

    let len = out.len() as i64;
    let mut seams = Vec::with_capacity(n);
    for (i, (at, reads)) in joins.into_iter().enumerate() {
        let from = if i + 1 == n { n - 1 } else { i };
        // A junction with no bases of its own — two blunt ends — is a point, not a stretch running
        // backwards round the whole molecule.
        let end = if reads.is_empty() { at as i64 } else { (at + reads.len() - 1) as i64 };
        seams.push(Seam {
            from: (from, Side::Right),
            to: ((from + 1) % n, Side::Left),
            // The nearest-neighbour model answers for any string, and its answer for a
            // four-base overhang is tens of degrees below zero: a number, and not a melting
            // temperature. A junction that short carries none (`EVIDENCE_MIN`).
            tm: (reads.chars().count() >= crate::plan::kernel::EVIDENCE_MIN).then(|| crate::gibson::gibson_tm(&reads)).flatten(),
            unique: crate::gibson::check_uniqueness(&out, &reads, true),
            palindromic: !reads.is_empty() && reads.eq_ignore_ascii_case(&crate::seq::revcomp(&reads)),
            child_start: (at as i64).rem_euclid(len),
            child_end: end.rem_euclid(len),
            reads,
        });
    }
    // The closing junction's bases live at the ring's START, so the last piece's far end runs past
    // the end of the sequence and back onto them. Wrapping it is what makes the span honest.
    let places = places.iter().map(|(from, to)| (from.rem_euclid(len), to.rem_euclid(len))).collect();
    Ok(Assembled { sequence: out, seams, places })
}

// ── WHAT A METHOD SAYS ABOUT ITSELF ──────────────────────────────────────────────────────────

/// A method's own description of itself, from its optional `about()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub title: String,
    pub about: String,
    pub also_known_as: Vec<String>,
}

/// Ask a method what it is. Absent or broken, it is simply not described: a method that plans is
/// a method whatever it says about itself, so this must never be a reason to refuse one.
pub fn about(method: &Method) -> About {
    let mut vm = Vm::new(Arc::clone(&method.runtime), Arc::clone(&method.unit));
    let called = rune::runtime::budget::with(1_000_000, rune::alloc::limit::with(MEMORY, || vm.call(["about"], ()))).call();
    let Ok(value) = called else { return About::default() };
    let Ok(object) = value.borrow_ref::<Object>() else { return About::default() };
    About {
        title: string_at(&object, "title").unwrap_or_default(),
        about: string_at(&object, "about").unwrap_or_default(),
        also_known_as: strings_at(&object, "also_known_as"),
    }
}
