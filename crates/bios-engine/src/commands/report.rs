//! Telling the people who make Bios that something does not work: the `report_problem` command.
//!
//! It acts on Bios itself, not on a project, so it runs in any session
//! ([`crate::Session::for_app`] when no project is open). Everything is checked here before
//! anything leaves the computer, with the same limits usebios.bio keeps, so a report the site
//! would refuse is refused without being sent, and a sequence never goes out at all.

use bios_project::Actor;
use serde_json::{Value, json};

use crate::report::Report;
use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session};

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    name: "report_problem",
    description: "Tell the people who make Bios about something in Bios that does not work as it should (a tool that failed, an answer that looks wrong, something missing or confusing), or pass on the person's feedback about Bios. The report goes to usebios.bio, where it is kept and read. Before calling, show the person the exact summary and details you will send, and call only after they say yes. Describe what happened in words: never include a sequence, a file's contents, or the names of the person's plasmids or projects unless they ask you to; a report holding a run of bases is refused. Bios adds its own version and the operating system; nothing else about the person or their work is sent. Returns the report's number.",
    params: &[
        Param {
            name: "summary",
            kind: Kind::String,
            required: true,
            description: "One line, at most 200 characters: what went wrong, or what the person would like.",
        },
        Param {
            name: "details",
            kind: Kind::String,
            required: false,
            description: "What was done, what was expected and what happened instead, at most 4,000 characters.",
        },
        Param {
            name: "command",
            kind: Kind::String,
            required: false,
            description: "The Bios command that went wrong, when one did, such as design_gibson.",
        },
        Param {
            name: "error",
            kind: Kind::String,
            required: false,
            description: "The error that command gave, word for word, at most 2,000 characters.",
        },
        Param {
            name: "agent",
            kind: Kind::String,
            required: false,
            description: "Which agent is sending this, such as Claude Code. Leave it out when the person is sending it themselves.",
        },
    ],
    effect: Effect::Write,
    run: Run::Call(report_problem),
}];

/// usebios.bio's own limits, in characters.
const SUMMARY: usize = 200;
const DETAILS: usize = 4000;
const COMMAND: usize = 100;
const ERROR: usize = 2000;
const AGENT: usize = 100;

/// A run of bases this long is a sequence, not a description of one (the site's own rule).
const BASES_RUN: usize = 25;

fn report_problem(session: &Session, args: &Args) -> Result<Value, Failure> {
    let summary = field(args, "summary", SUMMARY)?.ok_or_else(|| Failure("summary is required: one line saying what went wrong".into()))?;
    let report = Report {
        summary,
        details: field(args, "details", DETAILS)?,
        command: field(args, "command", COMMAND)?,
        error: field(args, "error", ERROR)?,
        agent: sender(session, field(args, "agent", AGENT)?),
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    };
    let reporter = session.reporter().ok_or_else(|| Failure("this copy of Bios was built without a way to send reports".into()))?;
    let number = reporter.send(&report).map_err(Failure)?;
    let sent = serde_json::to_value(&report).map_err(|e| Failure(format!("report {number} was sent, but could not be shown here ({e})")))?;
    Ok(json!({
        "sent": true,
        "report": number,
        "said": format!("Report {number} is with the people who make Bios. Thank you."),
        "what_was_sent": sent,
    }))
}

/// One of the report's texts: trimmed, left out when empty, refused when too long or when it
/// holds a sequence.
fn field(args: &Args, name: &str, limit: usize) -> Result<Option<String>, Failure> {
    let Some(text) = args.opt_str(name)?.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if text.chars().count() > limit {
        return Err(Failure(format!("{name} is longer than {limit} characters; say it more briefly")));
    }
    if holds_sequence(&text) {
        return Err(Failure(format!(
            "{name} looks like it holds a sequence or a sequence file, and designs never leave the person's computer. Describe the problem in words, without any sequence; nothing was sent"
        )));
    }
    Ok(Some(text))
}

/// A run of bases, or the first line of a GenBank or FASTA file: what usebios.bio turns away.
fn holds_sequence(text: &str) -> bool {
    let mut run = 0;
    for c in text.chars() {
        run = if "ACGTUNacgtun".contains(c) { run + 1 } else { 0 };
        if run >= BASES_RUN {
            return true;
        }
    }
    text.lines().map(str::trim_start).any(|line| {
        let word_ends = |rest: &str| rest.chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        line.starts_with('>')
            || line.strip_prefix("LOCUS").is_some_and(|rest| rest.starts_with(char::is_whitespace))
            || line.strip_prefix("ORIGIN").is_some_and(word_ends)
    })
}

/// Who is sending, from where: the agent's own name when it gave one.
fn sender(session: &Session, agent: Option<String>) -> String {
    let who = session.who();
    let name = match (who.actor, agent) {
        (_, Some(agent)) => agent,
        (Actor::Agent, None) => "an agent".to_string(),
        (_, None) => "a person".to_string(),
    };
    let said = format!("{name} via {}", who.source);
    said.chars().take(AGENT).collect()
}

#[cfg(test)]
mod tests {
    use super::holds_sequence;

    #[test]
    fn a_sequence_is_told_from_words_about_one() {
        assert!(holds_sequence("the insert ATGGTGAGCAAGGGCGAGGAGCTGTTCACC did not map"));
        assert!(holds_sequence("LOCUS       pUC19   2686 bp"));
        assert!(holds_sequence("it read\n  >gfp\nATG"));
        assert!(holds_sequence("ORIGIN\n        1 tcgcgcgttt"));
        assert!(!holds_sequence("map_reads said 0 of 70 pairs mapped on pUC19"));
        assert!(!holds_sequence("a run of 24 bases ACGTACGTACGTACGTACGTACGT is fine"));
        assert!(!holds_sequence("LOCUSES are not a file; ORIGINAL neither"));
        assert!(!holds_sequence("Locus and origin, said in a sentence"));
    }
}
