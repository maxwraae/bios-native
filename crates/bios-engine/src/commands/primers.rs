//! Primers. A primer is a `primer_bind` feature: a footprint on the plasmid and a direction. The
//! oligo to order is the plasmid's own bases there, unless the primer carries bases of its own that
//! do not all pair: a mutagenic primer, one found by Find with a mismatch or two, or one that hangs
//! off the 5' end — a restriction site, a Gibson arm, a barcode. Those are kept in its `/sequence`
//! and are what it orders, what a PCR makes from it and what the rows draw, the changes standing
//! off the template and the tail off the end of it. [`bios_core::primer_oligo`] says how those
//! bases lie against the footprint; the footprint itself is always the stretch that anneals.

use bios_core::find_align::alignment_hits;
use bios_core::primer_oligo::{self, Laid};
use bios_core::search::{SearchOptions, find_binding_sites};
use bios_core::{Construct, Feature, Segment, Strand, seq};
use serde_json::{Map, Value, json};

use super::features::set_span;
use super::sequence::{bases, new_bios_id, slice, strand_of};
use super::{ANY_VERSION, PLASMID, VERSION, feature_summary};
use crate::{Applied, Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, fail, refs};

const PRIMER: Param = Param {
    name: "primer",
    kind: Kind::String,
    required: true,
    description: "The primer: its name, its #index from read_plasmid, or its bios id. Only primer_bind features count.",
};
const OLIGO: Param = Param {
    name: "sequence",
    kind: Kind::String,
    required: false,
    description: "The primer's sequence, 5' to 3'. Alone, it is placed where it binds, on either strand and through the origin: where it binds exactly, else where its 3' end fits best with mismatches; either way in one place only, with any 5' bases that anneal to nothing kept as a tail. With start/end it is kept on that footprint as it is, mismatches and all; it must be at least as long as the footprint, and anything beyond that hangs off the 5' end as a tail.",
};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "add_primer",
        description: "Add a primer (a primer_bind feature). Give start/end/strand, or just the primer's sequence and it is placed where it binds, or both to keep an oligo whose bases do not all match the plasmid on that footprint. A primer may disagree with the plasmid: a mutagenic primer, or one with a 5' tail that anneals to nothing (a restriction site, a Gibson arm, a barcode). Its bases are kept as given, and the changes and the tail are drawn and reported. Returns the oligo to order, its mismatches and its tail.",
        params: &[
            PLASMID,
            VERSION,
            Param { name: "name", kind: Kind::String, required: true, description: "The primer's name." },
            OLIGO,
            Param { name: "start", kind: Kind::Integer, required: false, description: "First base of the footprint." },
            Param { name: "end", kind: Kind::Integer, required: false, description: "Last base of the footprint." },
            Param { name: "strand", kind: Kind::String, required: false, description: "forward (default) or reverse." },
        ],
        effect: Effect::Write,
        run: Run::Edit(add_primer),
    },
    CommandSpec {
        name: "update_primer",
        description: "Edit a primer: rename it, give it a new sequence (it moves to where that oligo binds or fits best, mismatches kept; in one place only), or change its footprint (start..end) and/or strand. Only a rename needs no version.",
        params: &[
            PLASMID,
            ANY_VERSION,
            PRIMER,
            Param { name: "name", kind: Kind::String, required: false, description: "New name." },
            OLIGO,
            Param { name: "start", kind: Kind::Integer, required: false, description: "New first base of the footprint." },
            Param { name: "end", kind: Kind::Integer, required: false, description: "New last base of the footprint." },
            Param { name: "strand", kind: Kind::String, required: false, description: "forward or reverse." },
        ],
        effect: Effect::Write,
        run: Run::EditWhen(places, update_primer),
    },
    CommandSpec {
        name: "move_primer",
        description: "Move a primer, keeping its length and strand. Give `start` (the new first base of its footprint) or `shift` (+n = n bases to the right, -n = left). On a circular plasmid it may cross the origin; on a linear one it must stay inside. The oligo becomes the plasmid's bases at the new place (reported).",
        params: &[
            PLASMID,
            VERSION,
            PRIMER,
            Param { name: "start", kind: Kind::Integer, required: false, description: "New first base of the footprint." },
            Param { name: "shift", kind: Kind::Integer, required: false, description: "Move by this many bases (negative = left)." },
        ],
        effect: Effect::Write,
        run: Run::Edit(move_primer),
    },
    CommandSpec {
        name: "remove_primer",
        description: "Remove a primer. The bases stay. Refuses features that are not primers.",
        params: &[PLASMID, ANY_VERSION, PRIMER],
        effect: Effect::Write,
        run: Run::EditLatest(remove_primer),
    },
];

fn places(args: &Args) -> bool {
    ["sequence", "start", "end", "strand"].iter().any(|p| args.has(p))
}

pub(crate) fn find_primer(c: &Construct, reference: &str) -> Result<usize, Failure> {
    let wanted = reference.trim();
    let is_primer = |f: &Feature| f.kind == "primer_bind";
    // By number or by id the caller means one exact feature; by name only primers are looked at,
    // so a primer may share its name with the gene it amplifies.
    let exact = wanted.trim_start_matches('#').parse::<usize>().is_ok() || c.features.iter().any(|f| refs::bios_note(f, "id") == Some(wanted));
    let index = if exact {
        refs::feature(c, wanted)?
    } else {
        let named = |test: &dyn Fn(&str) -> bool| -> Vec<usize> {
            c.features.iter().enumerate().filter(|(_, f)| is_primer(f) && test(&f.name)).map(|(i, _)| i).collect()
        };
        let mut hits = named(&|n| n == wanted);
        if hits.is_empty() {
            hits = named(&|n| n.eq_ignore_ascii_case(wanted));
        }
        match hits.as_slice() {
            [one] => *one,
            [] => {
                if let Some(other) = c.features.iter().find(|f| f.name.eq_ignore_ascii_case(wanted)) {
                    return fail(format!("\"{wanted}\" is a {} feature, not a primer; use update_feature or remove_feature for it", other.kind));
                }
                let all: Vec<String> =
                    c.features.iter().enumerate().filter(|(_, f)| is_primer(f)).map(|(i, f)| format!("#{} {}", i + 1, f.name)).collect();
                return fail(format!("no primer called \"{wanted}\". Primers: {}", if all.is_empty() { "none".into() } else { all.join(", ") }));
            }
            many => return fail(format!("\"{wanted}\" matches {} primers. Use the #index or the bios id", many.len())),
        }
    };
    match c.features.get(index) {
        Some(f) if !is_primer(f) => {
            fail(format!("\"{}\" is a {} feature, not a primer; use update_feature or remove_feature for it", f.name, f.kind))
        }
        Some(f) if f.locations().is_some() => fail("that primer has a location in several pieces; change it with edit_plasmid"),
        Some(_) => Ok(index),
        None => fail("that primer is gone"),
    }
}

/// The plasmid's bases under a primer's footprint, read 5' to 3' on its strand.
fn footprint(c: &Construct, f: &Feature) -> String {
    let top = slice(c, f.start as i64 + 1, f.end as i64 + 1);
    if f.strand == Strand::Reverse { seq::revcomp(&top) } else { top }
}

/// How a primer's oligo lies against the plasmid: its own bases when it carries them, else the
/// plasmid's, which pair all along. [`bios_core::primer_oligo`] says what its own bases may say —
/// a change on a column, and a 5' tail over no column at all.
pub(crate) fn laid(c: &Construct, f: &Feature) -> Laid {
    let under = footprint(c, f);
    let own = primer_oligo::own_bases(f, c.len()).unwrap_or_else(|| under.clone());
    primer_oligo::lay(&under, &own)
}

/// The oligo to order for a primer: its own bases if it carries them, else the plasmid's.
pub(crate) fn oligo(c: &Construct, f: &Feature) -> String {
    laid(c, f).oligo
}

/// Gives a primer `bases` of its own, or none when they are the plasmid's anyway: a primer that
/// pairs all along and hangs off neither end carries nothing, so it can never disagree with the
/// bases it sits on.
fn keep_bases(c: &Construct, f: &mut Feature, bases: Option<&str>) {
    f.notes.retain(|(key, _)| key != "sequence");
    if let Some(bases) = bases.filter(|b| !b.eq_ignore_ascii_case(&footprint(c, f))) {
        f.notes.push(("sequence".into(), vec![primer_oligo::clean(bases)]));
    }
}

/// How a primer departs from the plasmid, said plainly, for the notes an agent reads back.
fn departures(name: &str, laid: &Laid) -> Vec<String> {
    let mut said = Vec::new();
    if laid.tail > 0 {
        said.push(format!(
            "\"{name}\" has a {}-base 5' tail that anneals to nothing; it anneals over its other {}",
            laid.tail,
            laid.annealed().len()
        ));
    }
    if !laid.changes.is_empty() {
        said.push(format!("\"{name}\" does not pair with the plasmid at {} of its bases", laid.changes.len()));
    }
    said
}

/// What a person needs to know about a primer: where it is, the oligo, and how many places it binds.
fn card(c: &Construct, index: usize) -> Value {
    let Some(f) = c.features.get(index) else {
        return Value::Null;
    };
    let laid = laid(c, f);
    // Where it binds is asked of the stretch that anneals: a tail is over no template and would
    // make every primer that carries one look as if it bound nowhere.
    let sites = find_binding_sites(&c.sequence, laid.annealed(), SearchOptions { max_mismatches: 0, circular: c.circular }).len();
    let mut out = feature_summary(c, index, f);
    if let Some(map) = out.as_object_mut() {
        map.insert("bases".into(), json!(laid.oligo));
        map.insert("binding_sites".into(), json!(sites));
        if laid.tail > 0 {
            map.insert("tail".into(), json!(laid.tail));
            map.insert("anneals".into(), json!(laid.annealed()));
        }
        if !laid.changes.is_empty() {
            map.insert("mismatches".into(), json!(laid.changes));
        }
    }
    out
}

/// Where an oligo goes: the footprint it anneals on, 1-based and inclusive, and the strand it
/// reads. Any 5' bases that anneal to nothing are left out of the footprint, so the oligo itself
/// says how long its tail is.
struct Placed {
    start: i64,
    end: i64,
    strand: Strand,
}

/// Where `sequence` binds: where it binds exactly, which must be one place, else where it fits best
/// base for base with mismatches, which must be one place too.
fn binding(c: &Construct, sequence: &str) -> Result<Placed, Failure> {
    let sequence = bases(sequence)?;
    let sites = find_binding_sites(&c.sequence, &sequence, SearchOptions { max_mismatches: 0, circular: c.circular });
    match sites.as_slice() {
        [one] => {
            Ok(Placed { start: one.start as i64 + 1, end: one.end as i64 + 1, strand: if one.forward { Strand::Forward } else { Strand::Reverse } })
        }
        [] => best_fit(c, &sequence),
        many => {
            let places: Vec<String> =
                many.iter().map(|s| format!("{}..{} {}", s.start + 1, s.end + 1, if s.forward { "forward" } else { "reverse" })).collect();
            fail(format!("that sequence binds {} times ({}); give start/end/strand instead", many.len(), places.join(", ")))
        }
    }
}

/// Where an oligo that binds nowhere exactly fits best: Find's alignment, kept only when its best
/// fit has no gap and no other fit is as good. The footprint is the stretch that anneals, so a 5'
/// tail is left hanging off it rather than laid over the plasmid's own bases
/// ([`AlignHit::anchored_footprint`]).
fn best_fit(c: &Construct, sequence: &str) -> Result<Placed, Failure> {
    let hits = alignment_hits(&c.sequence, c.circular, sequence);
    let Some(best) = hits.first() else {
        return fail("that sequence does not bind anywhere on the plasmid, even with mismatches; give start/end");
    };
    if hits.get(1).is_some_and(|next| next.alignment.score >= best.alignment.score) {
        return fail("that sequence fits as well in more than one place on the plasmid; give start/end/strand instead");
    }
    let Some((start, end, _tail)) = best.anchored_footprint(c.len(), c.circular) else {
        return fail(
            "that sequence binds nowhere exactly, and its best fit has a gap or an insert, so it cannot sit base for base on a footprint; give start/end",
        );
    };
    Ok(Placed { start: start as i64 + 1, end: end as i64 + 1, strand: if best.alignment.forward { Strand::Forward } else { Strand::Reverse } })
}

/// The oligo given for a footprint: its bases, which must cover every column of it. More than that
/// and the extra bases hang off the 5' end as a tail, which is what a restriction site or a Gibson
/// arm on a primer is. Fewer, and nothing says which columns they are meant to stand on.
fn given_bases(c: &Construct, f: &Feature, sequence: &str) -> Result<String, Failure> {
    let oligo = bases(sequence)?;
    let span = f.span(c.len());
    if oligo.len() < span {
        return fail(format!(
            "the sequence is {} bases and the footprint {span}; a primer's bases must cover its footprint, and any beyond it hang off the 5' end as a tail",
            oligo.len()
        ));
    }
    Ok(oligo)
}

fn add_primer(_: &Session, args: &Args, c: &mut Construct) -> Result<Applied, Failure> {
    let name = args.str("name")?.trim().to_string();
    if name.is_empty() {
        return fail("name is empty");
    }
    let Placed { start, end, strand } = match (args.opt_str("sequence")?, args.opt_int("start")?, args.opt_int("end")?) {
        (Some(sequence), None, None) => binding(c, &sequence)?,
        (_, Some(start), Some(end)) => Placed { start, end, strand: strand_of(args)?.unwrap_or(Strand::Forward) },
        _ => return fail("give the primer's sequence, or both start and end"),
    };
    let mut f = Feature {
        name: name.clone(),
        kind: "primer_bind".into(),
        start: 0,
        end: 0,
        strand,
        segments: vec![Segment::new(0, 0)],
        notes: vec![("note".into(), vec![new_bios_id()])],
        start_fuzzy: None,
        end_fuzzy: None,
        location_operator: None,
        location_unsupported: None,
    };
    set_span(c, &mut f, start, end)?;
    let own = args.opt_str("sequence")?.map(|sequence| given_bases(c, &f, &sequence)).transpose()?;
    keep_bases(c, &mut f, own.as_deref());
    c.features.push(f);
    let index = c.features.len().saturating_sub(1);
    let notes = c.features.get(index).map(|f| laid(c, f)).map(|l| departures(&name, &l)).unwrap_or_default();
    let mut result = Map::new();
    result.insert("primer".into(), card(c, index));
    Ok(Applied { summary: format!("Added primer {name} at {start}..{end}"), notes, result })
}

fn update_primer(_: &Session, args: &Args, c: &mut Construct) -> Result<Applied, Failure> {
    if args.has("sequence") && (args.has("start") || args.has("end") || args.has("strand")) {
        return fail("give either a new sequence or a new start/end/strand, not both");
    }
    let index = find_primer(c, &args.str("primer")?)?;
    let before = card(c, index);
    let Some(mut f) = c.features.get(index).cloned() else {
        return fail("that primer is gone");
    };
    if let Some(name) = args.opt_str("name")?.filter(|n| !n.trim().is_empty()) {
        f.name = name.trim().to_string();
    }
    if let Some(sequence) = args.opt_str("sequence")? {
        let placed = binding(c, &sequence)?;
        set_span(c, &mut f, placed.start, placed.end)?;
        f.strand = placed.strand;
        let own = given_bases(c, &f, &sequence)?;
        keep_bases(c, &mut f, Some(&own));
    } else if places(args) {
        let was = (f.span(c.len()), f.strand);
        let start = args.opt_int("start")?.unwrap_or(f.start as i64 + 1);
        let end = args.opt_int("end")?.unwrap_or(f.end as i64 + 1);
        set_span(c, &mut f, start, end)?;
        if let Some(strand) = strand_of(args)? {
            f.strand = strand;
        }
        // Bases of its own stand on the columns they were given for; a footprint that grew, shrank
        // or turned over has other columns, so it goes back to the plasmid's.
        if (f.span(c.len()), f.strand) != was {
            keep_bases(c, &mut f, None);
        }
    }
    let name = f.name.clone();
    if let Some(slot) = c.features.get_mut(index) {
        *slot = f;
    }
    let after = card(c, index);
    let notes = match after["binding_sites"].as_u64() {
        Some(n) if n > 1 => vec![format!("\"{name}\" binds {n} places on this plasmid")],
        _ => Vec::new(),
    };
    let mut result = Map::new();
    result.insert("before".into(), before);
    result.insert("after".into(), after);
    Ok(Applied { summary: format!("Changed primer {name}"), notes, result })
}

fn move_primer(_: &Session, args: &Args, c: &mut Construct) -> Result<Applied, Failure> {
    let (start, shift) = (args.opt_int("start")?, args.opt_int("shift")?);
    if start.is_some() == shift.is_some() {
        return fail("give either start or shift");
    }
    let index = find_primer(c, &args.str("primer")?)?;
    let before = card(c, index);
    let Some(mut f) = c.features.get(index).cloned() else {
        return fail("that primer is gone");
    };
    let length = c.len() as i64;
    let size = f.span(c.len()) as i64;
    // 0-based from here on, so that wrapping is plain modular arithmetic.
    let mut at = match (start, shift) {
        (Some(start), _) => start - 1,
        (_, Some(shift)) => f.start as i64 + shift,
        _ => 0,
    };
    if c.circular {
        at = at.rem_euclid(length);
    } else if at < 0 || at + size > length {
        return fail(format!("the primer ({size} bases) would run off the end of this linear plasmid (1..{length})"));
    }
    set_span(c, &mut f, at + 1, (at + size - 1).rem_euclid(length) + 1)?;
    let name = f.name.clone();
    if let Some(slot) = c.features.get_mut(index) {
        *slot = f;
    }
    let after = card(c, index);
    let note = format!(
        "\"{name}\" {} → {}; oligo {} → {}",
        text(&before["location"]),
        text(&after["location"]),
        text(&before["bases"]),
        text(&after["bases"])
    );
    let mut result = Map::new();
    result.insert("before".into(), before);
    result.insert("after".into(), after);
    Ok(Applied { summary: format!("Moved primer {name}"), notes: vec![note], result })
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn remove_primer(_: &Session, args: &Args, c: &mut Construct) -> Result<Applied, Failure> {
    let index = find_primer(c, &args.str("primer")?)?;
    let removed = card(c, index);
    let f = c.features.remove(index);
    let note = format!("removed primer \"{}\" ({}, {})", f.name, text(&removed["location"]), text(&removed["bases"]));
    let mut result = Map::new();
    result.insert("removed".into(), removed);
    Ok(Applied { summary: format!("Removed primer {}", f.name), notes: vec![note], result })
}
