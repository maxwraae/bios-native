//! A project's notes (`NOTES.md`, [`bios_project::notes`]): what the project is for, what was
//! decided and why, and what is under way, so that an agent arriving at a project, or coming
//! back to it tomorrow, starts from where things stand. An agent sees them without asking, with
//! `what_is_open` and with `open_project` over MCP, and adds to them as it works.

use std::path::Path;

use bios_project::notes::{NOTES_FILE, SHOWN, latest};
use bios_project::{Actor, Project};
use serde_json::{Value, json};

use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session};

/// The longest note, in characters: a few sentences, not a report.
const NOTE: usize = 4000;
/// The longest name an agent may give itself.
const BY: usize = 100;

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "read_notes",
        description: "The project's notes, kept in NOTES.md at the top of its folder by the people and agents who work on it: what the project is for, what was decided and why, and what is under way, newest at the bottom. Read them before working in a project you do not know, so you start from where things stand. Empty when the project has none yet. It changes nothing.",
        params: &[],
        effect: Effect::Read,
        run: Run::Call(read_notes),
    },
    CommandSpec {
        name: "add_note",
        description: "Add a note to the end of the project's notes (NOTES.md), under the date and time and who wrote it. Add one when you finish something or decide something: what you did and why, in a sentence or a few, so whoever comes next (another agent, you tomorrow, the person) knows where things stand. Write what is not in the plasmids themselves: the reason for a choice, what was tried and did not work, what is still to do. Nothing already in the notes is changed.",
        params: &[
            Param {
                name: "note",
                kind: Kind::String,
                required: true,
                description: "The note: what was done or decided, and why. Plain text or Markdown, up to 4,000 characters.",
            },
            Param {
                name: "by",
                kind: Kind::String,
                required: false,
                description: "Who is writing it, such as \"Claude Code\". Bios adds how it came (over MCP, from the window, the command line).",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(add_note),
    },
];

fn read_notes(session: &Session, _: &Args) -> Result<Value, Failure> {
    let project = session.project();
    let notes = project.notes()?;
    Ok(json!({
        "has_notes": notes.is_some(),
        "notes": notes.unwrap_or_default(),
        "file": project.root().join(NOTES_FILE).display().to_string(),
    }))
}

fn add_note(session: &Session, args: &Args) -> Result<Value, Failure> {
    let note = args.str("note")?;
    if note.trim().chars().count() > NOTE {
        return Err(Failure(format!("the note is longer than {NOTE} characters; say what matters in fewer words")));
    }
    let by = args.opt_str("by")?.map(|b| b.trim().chars().take(BY).collect::<String>()).filter(|b| !b.is_empty());
    let when = chrono::Local::now().format("%Y-%m-%d %H:%M");
    let heading = format!("{when} · {}", written_by(session, by));
    let notes = session.project().add_note(&heading, &note)?;
    Ok(json!({
        "added": true,
        "heading": heading,
        "file": session.project().root().join(NOTES_FILE).display().to_string(),
        "notes": latest(&notes, SHOWN),
    }))
}

/// Who a note is by, as its heading says it: the name an agent gave, or what it was, and how it
/// came.
fn written_by(session: &Session, by: Option<String>) -> String {
    let who = session.who();
    let name = match (who.actor, by) {
        (_, Some(by)) => by,
        (Actor::Agent, None) => "an agent".to_string(),
        (_, None) => "a person".to_string(),
    };
    format!("{name} via {}", who.source)
}

/// The newest of the notes of the project at `root`, to ride along with another answer; `None`
/// when it has none or they cannot be read.
pub(crate) fn shown(root: &Path) -> Option<String> {
    let notes = Project::open(root).ok()?.notes().ok()??;
    Some(latest(&notes, SHOWN).to_string())
}
