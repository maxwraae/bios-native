//! The commands, grouped the way they are listed.

mod analysis;
mod assembly;
mod batch;
mod browse;
mod build;
mod compare;
mod connect;
mod copy;
mod design;
mod digest;
mod features;
mod files;
mod gibson;
mod golden_gate;
mod history;
mod job;
mod join;
mod notes;
mod oligos;
mod pcr;
mod picture;
mod plan;
mod primers;
mod quantities;
mod read;
mod report;
mod sequence;
mod share;
mod show;
mod structure;
mod update;
mod verify;
mod window;

use bios_core::{Construct, Feature, Strand, genbank_write};
use serde_json::{Value, json};

use crate::{CommandSpec, Failure, Kind, Param, refs};

pub static ALL: &[&[CommandSpec]] = &[
    window::COMMANDS,
    show::COMMANDS,
    browse::COMMANDS,
    files::COMMANDS,
    notes::COMMANDS,
    read::COMMANDS,
    picture::COMMANDS,
    analysis::COMMANDS,
    compare::COMMANDS,
    quantities::COMMANDS,
    oligos::COMMANDS,
    sequence::COMMANDS,
    structure::COMMANDS,
    features::COMMANDS,
    primers::COMMANDS,
    design::COMMANDS,
    assembly::COMMANDS,
    pcr::COMMANDS,
    gibson::COMMANDS,
    digest::COMMANDS,
    golden_gate::COMMANDS,
    build::COMMANDS,
    plan::COMMANDS,
    job::COMMANDS,
    copy::COMMANDS,
    batch::COMMANDS,
    history::COMMANDS,
    share::COMMANDS,
    verify::COMMANDS,
    update::COMMANDS,
    report::COMMANDS,
    join::COMMANDS,
    connect::COMMANDS,
];

pub(crate) const PLASMID: Param = Param {
    name: "plasmid",
    kind: Kind::String,
    required: true,
    description: "The plasmid: its path as list_plasmids shows it (\"backbones/pUC19\"), its name if only one plasmid has it, or its id.",
};

pub(crate) const VERSION: Param = Param {
    name: "version",
    kind: Kind::String,
    required: true,
    description: "The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since.",
};

/// For edits that do not depend on positions.
pub(crate) const ANY_VERSION: Param = Param {
    name: "version",
    kind: Kind::String,
    required: false,
    description: "Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now.",
};

pub(crate) const FEATURE: Param = Param {
    name: "feature",
    kind: Kind::String,
    required: true,
    description: "The feature: its name, its #index from read_plasmid, or its bios id.",
};

/// One feature as a person reads it: 1-based, inclusive.
/// `0xRRGGBB` as a person writes it, `#rrggbb`.
pub(crate) fn colour_text(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

/// A colour as given to a command: `#rrggbb` or `#rgb`, written back as `#rrggbb`, or empty to
/// clear it. Anything else is refused, so a typo never lands as a colour nothing can draw.
pub(crate) fn chosen_colour_arg(given: &str) -> Result<String, Failure> {
    let given = given.trim();
    if given.is_empty() {
        return Ok(String::new());
    }
    bios_core::model::hex_colour(given)
        .map(colour_text)
        .ok_or_else(|| Failure(format!("\"{given}\" is not a colour; give it as #rrggbb, such as \"#2f6fe4\"")))
}

pub(crate) fn feature_summary(construct: &Construct, index: usize, f: &Feature) -> Value {
    let mut out = json!({
        "index": index + 1,
        "name": f.name,
        "type": f.kind,
        "start": f.start + 1,
        "end": f.end + 1,
        "length": f.span(construct.len()),
        "strand": if f.strand == Strand::Reverse { "reverse" } else { "forward" },
        "location": genbank_write::location_of(f, construct.circular, construct.len()),
    });
    if let (Some(id), Some(map)) = (refs::bios_note(f, "id"), out.as_object_mut()) {
        map.insert("bios_id".into(), json!(id));
    }
    // What it acts on (set_feature_actions), its targets by name.
    let acts = bios_core::acts::actions_of(f);
    if let (false, Some(map)) = (acts.is_empty(), out.as_object_mut()) {
        let name_of = |t: &str| match t {
            bios_core::acts::FOR_CONSTRUCT => "this construct".to_string(),
            id => construct
                .features
                .iter()
                .find(|g| bios_core::acts::feature_id(g) == Some(id))
                .map_or_else(|| "something removed".to_string(), |g| g.name.clone()),
        };
        let shown: Vec<Value> =
            acts.iter().map(|a| json!({ "verb": a.verb, "targets": a.targets.iter().map(|t| name_of(t)).collect::<Vec<_>>() })).collect();
        map.insert("acts_on".into(), json!(shown));
    }
    // WHAT BIOS WAS TOLD THIS FEATURE IS, read back as its own fields.
    //
    // The private notes are kept out of `qualifiers` below, where they would read as raw GenBank,
    // and until now that was the only place they appeared: an agent could set a category or a
    // description with `update_feature` and then had no way to read either one back. A join the
    // plan annotates says what kind of end it is, which enzyme left it and which two pieces it
    // holds together, and all of it was in a note nothing reported.
    for (field, key) in [("category", "category"), ("description", "description"), ("why", "use")] {
        if let (Some(said), Some(map)) = (refs::bios_note(f, key), out.as_object_mut()) {
            map.insert(field.into(), json!(said));
        }
    }
    if let (Some(rgb), Some(map)) = (f.chosen_colour(), out.as_object_mut()) {
        map.insert("color".into(), json!(colour_text(rgb)));
    }
    let qualifiers: Vec<String> = f
        .notes
        .iter()
        .flat_map(|(key, values)| values.iter().filter(move |v| !(key == "note" && v.starts_with("bios-"))).map(move |v| format!("/{key}={v}")))
        .collect();
    if let (false, Some(map)) = (qualifiers.is_empty(), out.as_object_mut()) {
        map.insert("qualifiers".into(), json!(qualifiers));
    }
    out
}

/// Whether the command acts on Bios itself rather than on a project.
pub(crate) fn is_app_wide(name: &str) -> bool {
    update::COMMANDS.iter().chain(window::COMMANDS).chain(report::COMMANDS).chain(join::COMMANDS).chain(connect::COMMANDS).any(|c| c.name == name)
}

/// Whether MCP offers the command to agents. `connect_agents` is the person's alone: it exists for
/// someone with no agent connected yet, so an agent that could call it is already connected, and
/// for that agent it would only rewrite other programs' settings and re-point the very server it
/// is talking through at whichever copy of Bios answered. The window and `bios-cli connect` run it.
/// The sign-in ones are the person's too: `sign_up_with_google` waits for them at a browser, and
/// `check_sign_in` and `sign_out` sign this computer in and out, which is theirs to do.
pub(crate) fn is_for_agents(name: &str) -> bool {
    !connect::COMMANDS.iter().any(|c| c.name == name) && !join::PERSONS.contains(&name)
}
