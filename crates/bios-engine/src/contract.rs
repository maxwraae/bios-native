//! The contract: what Bios is, what each command promises, what a plugin is, and what will not
//! change — written from the command registry itself, so it cannot drift from the code.
//!
//! `cargo xtask ci` fails when `CONTRACT.md` or `commands.json` at the repository root no longer
//! match what this file produces: `bios-cli contract [folder]` writes them back (the repository
//! root by default). Nothing here is hand-written except the fixed prose, and the prose
//! says plainly which parts are frozen.
//!
//! The audience is two people at once: a stranger's agent, which reads `commands.json` and the
//! command list, and a person, who reads the front page and the boundaries.

use crate::Effect;

/// The vision, in Max's words, fixed and not to be edited when the code moves.
pub const VISION: &str =
    "Bios is where DNA is a file: a viewer to look at a plasmid, and a command list any assistant can call to design and clone with it.";

/// What Bios is not, and will not be. Verbatim from the brief that fixed the kernel, 30 Dec 2026.
pub const NOT: &[&str] = &[
    "no sequencing verification",
    "no build folders or order workflows",
    "no sharing or sync",
    "no accounts",
    "no alignment display",
    "no second way to draw a plasmid",
    "no plugin code running inside the app",
];

/// Where the two generated files sit, relative to the repository root.
pub const MARKDOWN_PATH: &str = "CONTRACT.md";
pub const JSON_PATH: &str = "commands.json";

/// The version of the file format and the command list. A breaking change bumps this and is
/// announced; a change that only adds is not a break (see `the version promise` in the output).
pub const CONTRACT_VERSION: &str = "1.0";

/// One command, as an agent reads it.
fn command_json(c: &crate::CommandSpec) -> serde_json::Value {
    let params: Vec<serde_json::Value> = c
        .params
        .iter()
        .map(|p| {
            serde_json::json!({
                "name": p.name,
                "type": match p.kind {
                    crate::Kind::String => "text",
                    crate::Kind::Integer => "whole number",
                    crate::Kind::Number => "number",
                    crate::Kind::Boolean => "true/false",
                    crate::Kind::TextMap => "object",
                    crate::Kind::Objects | crate::Kind::Strings => "list",
                },
                "required": p.required,
                "description": p.description,
            })
        })
        .collect();
    serde_json::json!({
        "name": c.name,
        "effect": match c.effect {
            Effect::Read => "read",
            Effect::Write => "write",
        },
        "offered_to_agents": c.for_agents(),
        "description": c.description,
        "params": params,
    })
}

/// Every command, in registry order, as `commands.json`.
pub fn commands_json() -> String {
    let commands: Vec<serde_json::Value> = crate::registry().map(command_json).collect();
    let doc = serde_json::json!({
        "bios": env!("CARGO_PKG_VERSION"),
        "contract": CONTRACT_VERSION,
        "vision": VISION,
        "commands": commands,
    });
    let mut text = match serde_json::to_string_pretty(&doc) {
        Ok(text) => text,
        Err(_) => "{}".to_string(),
    };
    text.push('\n');
    text
}

/// The whole contract, as `CONTRACT.md`.
/// The whole contract, as `CONTRACT.md`, indented as written and rewrapped to `WIDTH`.
pub fn markdown() -> String {
    let raw = raw_markdown();
    let fixed = tidy(&raw);
    let mut out = format!("# The Bios contract\n\nBios {} · contract {}\n\n> {VISION}\n", env!("CARGO_PKG_VERSION"), CONTRACT_VERSION);
    out.push_str(&fixed);
    out
}

/// The width the prose is wrapped to, so the file reads in an editor and in a browser alike.
const WIDTH: usize = 100;

/// The generated document, written with the indentation of the code that writes it, made readable:
/// the common indentation comes off, paragraphs are wrapped, and a list item stays one item. A
/// heading, a table row, a fence and a blank line are left exactly as they are.
fn tidy(text: &str) -> String {
    // Inside a fence the lines are kept as written, indentation and all; outside it they are plain
    // prose, so the indentation of the code that writes them comes off.
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    let mut fenced = false;
    while at < lines.len() {
        let raw = lines[at];
        at += 1;
        if raw.trim_start().starts_with("```") {
            fenced = !fenced;
            out.push(raw.trim().to_string());
            continue;
        }
        if fenced {
            out.push(raw.trim_end().to_string());
            continue;
        }
        let line = raw.trim();
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        if line.starts_with('#') || line.starts_with('|') {
            out.push(line.to_string());
            continue;
        }
        // A list item is wrapped into itself, so its continuation lines stay part of the item.
        let (marker, rest) = marker_of(line);
        let mut words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        while at < lines.len() {
            let next = lines[at].trim();
            if next.is_empty() || next.starts_with('#') || next.starts_with('|') || next.starts_with("```") || !marker_of(next).0.is_empty() {
                break;
            }
            words.extend(next.split(' ').filter(|w| !w.is_empty()));
            at += 1;
        }
        let pad = " ".repeat(marker.len());
        let mut current = String::new();
        let mut first_line = true;
        for word in words {
            let lead: String = if first_line { marker.to_string() } else { pad.clone() };
            let lead_width = lead.chars().count();
            if !current.is_empty() && lead_width + current.chars().count() + 1 + word.chars().count() > WIDTH {
                out.push(format!("{lead}{current}"));
                first_line = false;
                current.clear();
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            let lead: String = if first_line { marker.to_string() } else { pad.clone() };
            out.push(format!("{lead}{current}"));
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The bullet or number a line begins with, and what follows it: `("- ", "the text")`,
/// `("3. ", "the text")`, or `("", "the text")` for ordinary prose.
fn marker_of(line: &str) -> (&str, &str) {
    if let Some(rest) = line.strip_prefix("- ") {
        return ("- ", rest);
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return (&line[..digits + 2], &line[digits + 2..]);
    }
    ("", line)
}

/// The contract's own prose, in the order it is read.
fn raw_markdown() -> String {
    let mut out = String::new();
    out.push_str(
        r#"
This page is generated from Bios's own command registry by `bios-cli contract`, and `cargo xtask ci`
fails when it no longer matches the code, so it cannot drift. It is written for two readers at once:
an assistant that has never seen Bios, and the person it is helping.

## What Bios is not

These are not missing features. They are boundaries, and they will not change:

"#,
    );
    for line in NOT {
        out.push_str(&format!("- {line}\n"));
    }
    out.push_str(
        r#"
## A plasmid is a file

A project is any folder, wherever it is: Bios opens folders the way a code editor does. There is no
central folder of projects.

A plasmid is a plain file in that folder — GenBank (`.gb`), SnapGene (`.dna`), FASTA or EMBL —
readable by any other tool. Bios adds nothing that locks a plasmid to it:

- The file's own text is the truth. A construct's identity is a `bios_construct_id:` comment inside
  the file, so a folder can be moved or renamed and nothing breaks.
- The first time Bios changes a file it writes the id into it; a file that is not GenBank becomes
  `<name>.gb`, and the original is kept in `.bios/originals/`.
- `.bios/journal/<construct-id>.jsonl` is one line per change, only ever added to, and
  `.bios/objects/<sha256>.gb` holds the text of every version, so any of them can be restored. A
  change is recorded with who made it and can be undone.
- Qualifiers Bios does not understand are kept and written back unchanged.
- Positions in parameters and in results are **1-based and inclusive**, as a person counts them.
  Coordinates inside the file are 0-based and inclusive, and a feature whose end is before its
  start wraps through the origin of a circular construct.

## What a command promises

Everything Bios can do is a command, and every surface — the window, the command line
(`bios-cli run <project> <command> '<json>'`) and MCP — goes through the same registry. A feature
that exists only as a button, or only as an MCP tool, is a bug.

- A command's name is stable. Parameters are added, never renamed or removed, inside one contract
  version.
- `effect: read` changes nothing, ever. `effect: write` changes the project and is journaled, with a
  `version` that must match what the caller last read; an edit made against a stale version is
  refused rather than applied.
- A write returns the new `version`. Read it back to check your own work.
- A failure explains itself in words a caller can act on. Wrong parameters are refused before
  anything is written.
- Command names and parameters are the MCP tool names and parameters. An agent that knows one knows
  the other.

Every command follows, in the order Bios lists them. The same list, in the same order, is in
`commands.json` at the repository root:

```json
{
  "bios": "1.2.0",
  "commands": [
    {
      "description": "...",
      "effect": "read",
      "name": "read_plasmid",
      "offered_to_agents": true,
      "params": [
        {
          "description": "...",
          "name": "plasmid",
          "required": true,
          "type": "text"
        }
      ]
    }
  ],
  "contract": "1.0",
  "vision": "..."
}
```

"#,
    );
    for c in crate::registry() {
        let effect = match c.effect {
            Effect::Read => "read",
            Effect::Write => "write",
        };
        let to_agents = if c.for_agents() { "" } else { " · **the person's alone, not offered over MCP**" };
        out.push_str(&format!("### `{}`\n\n{effect}{to_agents}\n\n{}\n\n", c.name, c.description));
        if c.params.is_empty() {
            out.push_str("No parameters.\n\n");
        } else {
            out.push_str("| Parameter | Type | | Meaning |\n|---|---|---|---|\n");
            for p in c.params {
                let kind = match p.kind {
                    crate::Kind::String => "text",
                    crate::Kind::Integer => "whole number",
                    crate::Kind::Number => "number",
                    crate::Kind::Boolean => "true/false",
                    crate::Kind::TextMap => "object",
                    crate::Kind::Objects | crate::Kind::Strings => "list",
                };
                let required = if p.required { "required" } else { "optional" };
                out.push_str(&format!("| `{}` | {kind} | {required} | {} |\n", p.name, p.description));
            }
            out.push('\n');
        }
    }
    out.push_str(
        r#"
## What a plugin is

A plugin is a folder with `bios-plugin.json` beside its files. **Bios runs no plugin code.** Data is
read as files; tools run in your agent's own runtime and reach Bios over MCP, so a plugin can never
crash the editor, and it can never read a project without being asked.

```json
{
  "name": "extras",
  "version": "1.0.0",
  "description": "What it adds, one line.",
  "homepage": "https://github.com/owner/repo",
  "license": "MIT",
  "data": { "enzymes": ["data/enzymes.tsv"] },
  "mcp": { "command": "python3", "args": ["server.py"], "env": {} }
}
```

- `name`, `version` and `description` are required. `name` is lowercase and matches
  `[a-z0-9][a-z0-9._-]*`, and is not `bios` — that name is Bios's own.
- Every path inside the manifest is relative to the plugin folder. No absolute paths, no `..`.
- `data.enzymes` lists files of restriction enzymes: a JSON array of
  `{"name","aliases","site","top_cut","bottom_cut","type2s"}` objects, a TSV with a
  `name,site,top_cut,bottom_cut` header, or a REBASE-style text block. Offsets are gap coordinates
  on the plus strand, counted from the leftmost base of the recognition match, exactly as
  `bios-core`'s own table uses them. An enzyme with no offsets is recognition-only and is never a
  blunt cut. A plugin entry replaces a table entry with the same name, which is how a wrong
  built-in is corrected.
- `mcp` is a command Bios writes into the agents on this computer under the server name
  `bios-<name>`, so the agent has the plugin's tools the next time it starts.
- Plugins live in `$BIOS_PLUGINS_DIR`, else `$BIOS_CONFIG_DIR/plugins`, else
  `~/Library/Application Support/bios/plugins`, one folder each. A folder that does not parse is
  skipped and reported; it never stops Bios.

### Adding an enzyme that Bios has no cut positions for

Some enzymes are in Bios by name and site but with no cut positions, and Bios refuses to guess:
`digest_plasmid` says it has no verified cut positions for that enzyme. That is the entry a plugin
should carry, and this is how to write it.

1. Find which enzymes are like that. `list_enzymes` reports each one with a `site` and a `leaves`:
   where the cut is known, `site` carries a `^` at the cut (`G^AATTC`) and `leaves` says what the
   cut leaves (`5′ AATT`, or `blunt`); where it is not, `site` has no `^` and `leaves` is empty.
   The empty pair is the entry to write. (Which group an enzyme is in — "Cuts once", "Doesn't
   cut" — is about the plasmid in front of you, not about the enzyme.)
2. Get the two offsets from a chart a supplier publishes (NEB, Takara, Thermo — each has one, and it
   is the thing to cite), or from REBASE. Both state the same two numbers; if a chart shows no cut
   position for the enzyme, do not invent one.
3. Write the numbers as gap coordinates from the leftmost base of the recognition site: for
   `GAT^ATC` the top and bottom offsets are both 3. Put them in the file, and say in your README
   which chart they came from.
4. Prove it changed something, with the plugin in place and again with the folder empty — the
   digest must differ, and no other enzyme's answer may move.

An entry with no offsets is allowed on purpose: it keeps an enzyme recognition-only, which is how
a wrong recognition site is corrected without claiming a cut.

Three commands do the work:

- `bios-cli plugin add <folder-or-git-url>` installs one, checking it first. `--dry-run` says what it
  would do and changes nothing.
- `bios-cli plugin list` says what loaded, what was skipped, and what each plugin provides.
- `bios-cli plugin remove <name>` takes its tools out of the agents on this computer.

Three worked plugins are in this repository, under `plugins/`: `template/` is the smallest thing that
works, `typeiis-extras/` adds enzymes, and `ncbi-tools/` adds tools that call an outside service.
Copy the one nearest what you are writing.

The list of known plugins is the GitHub topic
[`bios-plugin`](https://github.com/topics/bios-plugin), and the machine-readable copy is at
<https://usebios.bio/plugins.json>.

## The version promise

Frozen, and a change to any of them is a breaking change:

- the file format: GenBank in and out, `.bios/journal/` and `.bios/objects/`, the
  `bios_construct_id:` comment, and that a project is a folder and a plasmid a file;
- the command names and their parameter names, and that a `read` command changes nothing;
- the plugin manifest fields above: `name`, `version`, `description`, `homepage`, `license`,
  `data.enzymes`, `mcp`;
- the boundary list at the top of this page.

Not frozen: the drawing of the window, the text of messages, the contents of the built-in enzyme
table, and anything a command returns beyond what its description promises.

Adding a command, a parameter or a manifest field is not a breaking change. Removing or renaming one
is: it waits for a new contract version, and the old version keeps working for one release. A
breaking change is announced in the release notes, and the version at the top of this file changes.
"#,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::{JSON_PATH, MARKDOWN_PATH, commands_json, markdown};
    use std::path::Path;

    /// The repository root, from this crate's own folder.
    fn root() -> std::path::PathBuf {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        here.canonicalize().unwrap_or(here)
    }

    #[test]
    fn the_contract_is_generated_and_says_what_the_registry_says() {
        let text = markdown();
        assert!(text.contains(super::VISION));
        for c in crate::registry() {
            assert!(text.contains(&format!("### `{}`", c.name)), "the contract is missing {}", c.name);
        }
        assert!(serde_json::from_str::<serde_json::Value>(&commands_json()).is_ok());
    }

    /// The checked-in files are the generated ones. When this fails, run `bios-cli contract`
    /// (or `bios-cli contract`) rather than editing `CONTRACT.md` by hand.
    #[test]
    fn the_checked_in_contract_matches_the_code() {
        for (path, wanted) in [(MARKDOWN_PATH, markdown()), (JSON_PATH, commands_json())] {
            let file = root().join(path);
            let there = std::fs::read_to_string(&file).ok();
            assert!(there.as_deref() == Some(wanted.as_str()), "{} is not what the code produces; run `bios-cli contract`", file.display());
        }
    }
}
