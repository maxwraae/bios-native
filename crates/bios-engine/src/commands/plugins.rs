//! Plugins on this computer: `list_plugins`, `plugin_add` and `plugin_remove`.
//!
//! These act on Bios itself, not on a project, so they are app-wide and need no project
//! ([`Session::for_app`]). They read and (for add/remove) write the person's own plugin folder
//! and the settings of the agents on this computer, through the same writers `connect_agents`
//! uses. Bios never runs a plugin's code: `plugin_add` only writes the plugin's MCP server into
//! each agent's own settings, under the name `bios-<plugin>`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::plugins::{self, Manifest, Mcp};
use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, connect};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "list_plugins",
        description: "Lists the plugin folders Bios reads at startup: each folder under the plugin root ($BIOS_PLUGINS_DIR, else $BIOS_CONFIG_DIR/plugins, else ~/Library/Application Support/bios/plugins), whether it loaded, its name, version and description, the enzymes it added (count and names), its MCP server name, and anything that was skipped and why. A folder with no valid bios-plugin.json is listed as not loaded, never hidden and never fatal.",
        params: &[],
        effect: Effect::Read,
        run: Run::Call(list_plugins),
    },
    CommandSpec {
        name: "plugin_add",
        description: "Installs a plugin from a local folder or a git URL and wires its tools into the agents on this computer. A local folder is copied into the plugin root under its manifest name (a folder already there is used in place); a git URL is cloned into the plugin root. The manifest bios-plugin.json is validated first. If the manifest has \"mcp\", the server is written under the name bios-<name> into every agent Bios can find (Claude Code, the Claude app, Codex, the ChatGPT app, Gemini CLI, Grok Build, Cursor, Windsurf, Zed, Cline, opencode; Goose and Continue are given the lines), with relative file arguments resolved to absolute paths inside the plugin folder. Enzymes from a plugin added now are read at the next start of Bios. Reports per agent what happened. With dry_run, changes nothing and only says what would be done.",
        params: &[
            Param {
                name: "source",
                kind: Kind::String,
                required: true,
                description: "A plugin folder on this computer, or a git URL (https://, git@, ssh://, git://, or ending in .git).",
            },
            Param {
                name: "dry_run",
                kind: Kind::Boolean,
                required: false,
                description: "true: change nothing, only validate and say which agents are on this computer. Default false.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(plugin_add),
    },
    CommandSpec {
        name: "plugin_remove",
        description: "Takes a plugin's MCP server (bios-<name>) out of every agent on this computer that Bios can find. Keeps the plugin folder and its enzymes unless delete is true. Reports for each agent whether the server was removed, was not there, or could not be removed and why.",
        params: &[
            Param {
                name: "name",
                kind: Kind::String,
                required: true,
                description: "The plugin's name, as its bios-plugin.json states it (lowercase).",
            },
            Param {
                name: "delete",
                kind: Kind::Boolean,
                required: false,
                description: "true: also delete the plugin's folder from the plugin root. Default false; the folder is kept.",
            },
        ],
        effect: Effect::Write,
        run: Run::Call(plugin_remove),
    },
];

fn to_json(value: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|e| Failure(e.to_string()))
}

/// One agent's outcome as the plugin commands report it. `removal` picks the words: a removed
/// server reports `removed`, one that was already absent reports `absent`.
fn agents_json(agents: &[connect::Agent], removal: bool) -> Value {
    Value::Array(
        agents
            .iter()
            .map(|a| {
                let status = match (a.status, removal) {
                    (connect::Status::Connected, true) => "removed",
                    (connect::Status::Connected, false) => "connected",
                    (connect::Status::Found, true) => "absent",
                    (connect::Status::Found, false) => "found",
                    (connect::Status::NotFound, _) => "not_found",
                    (connect::Status::Manual, _) => "manual",
                    (connect::Status::Failed, _) => "failed",
                };
                let mut value = json!({
                    "agent": a.agent,
                    "status": status,
                    "said": a.said,
                    "manual": a.manual,
                    "files": a.files,
                });
                if let Some(next) = &a.next {
                    value["next"] = json!(next);
                }
                if let Some(why) = &a.why {
                    value["why"] = json!(why);
                }
                if let Some(add_to) = &a.add_to {
                    value["add_to"] = json!(add_to);
                }
                if let Some(under) = &a.under {
                    value["under"] = json!(under);
                }
                if let Some(program) = &a.program {
                    value["program"] = json!(program);
                }
                value
            })
            .collect(),
    )
}

fn list_plugins(_session: &Session, _args: &Args) -> Result<Value, Failure> {
    to_json(plugins::registry())
}

/// Whether a source names a git repository rather than a folder on this computer.
fn is_git_url(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("git://")
        || lower.starts_with("ssh://")
        || lower.starts_with("git@")
        || lower.ends_with(".git")
}

/// Copies a plugin folder into the plugin root, leaving `.git` behind.
fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fn walk(from: &Path, to: &Path, depth: usize, files: &mut usize) -> Result<(), String> {
        if depth > 32 {
            return Err("folder is nested too deeply".into());
        }
        std::fs::create_dir_all(to).map_err(|e| format!("{} could not be made ({e})", to.display()))?;
        let entries = std::fs::read_dir(from).map_err(|e| format!("{} could not be read ({e})", from.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == ".git" || name == ".DS_Store" {
                continue;
            }
            *files += 1;
            if *files > 20_000 {
                return Err("folder holds more than 20000 files".into());
            }
            let target = to.join(&name);
            let kind = entry.file_type().map_err(|e| format!("{} could not be read ({e})", entry.path().display()))?;
            if kind.is_dir() {
                walk(&entry.path(), &target, depth + 1, files)?;
            } else if kind.is_file() {
                std::fs::copy(entry.path(), &target).map_err(|e| format!("{} could not be copied ({e})", entry.path().display()))?;
            }
        }
        Ok(())
    }
    let mut files = 0;
    walk(from, to, 0, &mut files)
}

/// The command and arguments with paths inside the plugin folder made absolute, so the agent can
/// start the server from any working folder.
fn resolved_mcp(folder: &Path, mcp: &Mcp) -> connect::ServerSpec {
    let absolute = |text: &str| -> Option<String> {
        if text.is_empty() || text.starts_with('-') || text.starts_with('/') || text.starts_with('~') {
            return None;
        }
        plugins::relative_path(text).ok()?;
        let candidate = folder.join(text);
        candidate.is_file().then(|| std::fs::canonicalize(&candidate).unwrap_or(candidate).display().to_string())
    };
    let command = if mcp.command.contains('/') || mcp.command.contains('\\') || folder.join(&mcp.command).is_file() {
        let candidate = folder.join(&mcp.command);
        let candidate = std::fs::canonicalize(&candidate).unwrap_or(candidate);
        candidate.display().to_string()
    } else {
        mcp.command.clone()
    };
    let args = mcp.args.iter().map(|arg| absolute(arg).unwrap_or_else(|| arg.clone())).collect();
    connect::ServerSpec { name: String::new(), command, args, env: mcp.env.clone() }
}

fn plugin_add(session: &Session, args: &Args) -> Result<Value, Failure> {
    let source = args.str("source")?;
    let source = source.trim().to_string();
    if source.is_empty() {
        return Err(Failure("plugin_add needs a folder or a git URL in source".into()));
    }
    let dry_run = args.opt_bool("dry_run")?.unwrap_or(false);
    let root = plugins::plugins_dir().ok_or_else(|| Failure("Bios has no settings folder to keep plugins in".into()))?;
    let root_display = root.display().to_string();

    let folder: PathBuf;
    let manifest: Manifest;
    let mut placed = false;
    if is_git_url(&source) {
        if dry_run {
            return Ok(json!({
                "ok": true,
                "dry_run": true,
                "source": source,
                "would_clone_into": root_display,
                "said": format!("Would clone {source} into {root_display}, validate its bios-plugin.json, install it under its name, and wire its MCP server into the agents found on this computer. Nothing was changed."),
            }));
        }
        std::fs::create_dir_all(&root).map_err(|e| Failure(format!("{} could not be made ({e})", root.display())))?;
        let temp = root.join(format!(".clone-tmp-{}", std::process::id()));
        if temp.exists() {
            let _ = std::fs::remove_dir_all(&temp);
        }
        let output = std::process::Command::new("git")
            .args(["clone", "--depth", "1", "--quiet", &source])
            .arg(&temp)
            .output()
            .map_err(|e| Failure(format!("git could not be started ({e}); is git installed?")))?;
        if !output.status.success() {
            let _ = std::fs::remove_dir_all(&temp);
            let err = String::from_utf8_lossy(&output.stderr);
            let line = err.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("git clone failed");
            return Err(Failure(format!("could not clone {source}: {line}")));
        }
        let parsed = match plugins::read_manifest(&temp) {
            Ok(m) => m,
            Err(why) => {
                let _ = std::fs::remove_dir_all(&temp);
                return Err(Failure(format!("the cloned repository is not a plugin: {why}")));
            }
        };
        let target = root.join(&parsed.name);
        if target.exists() {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(Failure(format!(
                "a plugin named \"{}\" is already in {}. Take it out first with plugin_remove (delete: true) and add again.",
                parsed.name,
                target.display()
            )));
        }
        if let Err(e) = std::fs::rename(&temp, &target) {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(Failure(format!("the cloned plugin could not be moved to {} ({e})", target.display())));
        }
        folder = target;
        manifest = parsed;
        placed = true;
    } else {
        let given = PathBuf::from(&source);
        let given = if given.is_relative() {
            std::env::current_dir().map_err(|e| Failure(format!("current folder could not be read ({e})")))?.join(given)
        } else {
            given
        };
        if !given.is_dir() {
            return Err(Failure(format!("{source} is not a folder on this computer and not a git URL")));
        }
        let parsed = plugins::read_manifest(&given).map_err(|why| Failure(format!("not a valid plugin folder: {why}")))?;
        let target = root.join(&parsed.name);
        folder = target.clone();
        manifest = parsed;
        if dry_run {
            let mcp_spec = manifest.mcp.as_ref().map(|m| {
                let mut spec = resolved_mcp(&given, m);
                spec.name = plugins::server_name(&manifest.name);
                spec
            });
            let agents = match &mcp_spec {
                Some(spec) => connect::add_server(&session.places(), spec, true),
                None => Vec::new(),
            };
            return Ok(json!({
                "ok": true,
                "dry_run": true,
                "plugin": manifest,
                "source": given.display().to_string(),
                "would_install_at": folder.display().to_string(),
                "server_name": manifest.mcp.as_ref().map(|_| plugins::server_name(&manifest.name)),
                "agents": agents_json(&agents, false),
                "said": format!("Would install \"{}\" {} from {} into {} and write its MCP server into the agents found on this computer. Nothing was changed.", manifest.name, manifest.version, given.display(), folder.display()),
            }));
        }
        let same = std::fs::canonicalize(&given).ok().zip(std::fs::canonicalize(&target).ok()).is_some_and(|(a, b)| a == b);
        if !same {
            if target.exists() {
                return Err(Failure(format!(
                    "a plugin named \"{}\" is already in {}. Take it out first with plugin_remove (delete: true) and add again, or add that folder itself to re-wire its agents.",
                    manifest.name,
                    target.display()
                )));
            }
            std::fs::create_dir_all(&root).map_err(|e| Failure(format!("{} could not be made ({e})", root.display())))?;
            copy_dir(&given, &target).map_err(|e| Failure(format!("the plugin folder could not be copied into {}: {e}", target.display())))?;
            placed = true;
        }
    }
    let _ = placed;

    let mut output = json!({
        "ok": true,
        "dry_run": false,
        "plugin": manifest,
        "folder": folder.display().to_string(),
        "source": source,
        "server_name": Value::Null,
        "agents": Value::Array(Vec::new()),
    });
    let mut said = vec![format!(
        "Installed plugin \"{}\" {} in {}{}.",
        manifest.name,
        manifest.version,
        folder.display(),
        if manifest.enzymes.is_empty() {
            String::new()
        } else {
            format!(" ({} enzyme file(s); its enzymes are read when Bios next starts)", manifest.enzymes.len())
        }
    )];
    if let Some(mcp) = &manifest.mcp {
        let mut spec = resolved_mcp(&folder, mcp);
        spec.name = plugins::server_name(&manifest.name);
        let places = session.places();
        let agents = connect::add_server(&places, &spec, false);
        for agent in &agents {
            if !matches!(agent.status, connect::Status::NotFound) {
                said.push(agent.said.clone());
            }
        }
        output["server_name"] = json!(spec.name);
        output["server"] = json!({
            "command": spec.command,
            "args": spec.args,
            "env": spec.env.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect::<serde_json::Map<String, Value>>(),
        });
        output["agents"] = agents_json(&agents, false);
    }
    let registry = plugins::reload();
    output["registry_root"] = json!(registry.root);
    output["said"] = json!(said.join("\n"));
    Ok(output)
}

fn plugin_remove(session: &Session, args: &Args) -> Result<Value, Failure> {
    let name = args.str("name")?;
    let name = name.trim().to_string();
    if !plugins::valid_plugin_name(&name) {
        return Err(Failure(format!("\"{name}\" is not a plugin name (lowercase letters, digits, . _ -; not \"bios\")")));
    }
    let delete = args.opt_bool("delete")?.unwrap_or(false);
    let server = plugins::server_name(&name);
    let places = session.places();
    let agents = connect::remove_server(&places, &server);
    let mut said = Vec::new();
    for agent in &agents {
        if !matches!(agent.status, connect::Status::NotFound) {
            said.push(agent.said.clone());
        }
    }
    let registry = plugins::registry();
    let found_folder = registry.find(&name).map(|p| PathBuf::from(&p.folder));
    let mut deleted = false;
    if delete {
        let folder = found_folder.clone().ok_or_else(|| {
            Failure(format!("no plugin named \"{name}\" is in {}", registry.root.clone().unwrap_or_else(|| "the plugin root".into())))
        })?;
        let root = plugins::plugins_dir().ok_or_else(|| Failure("Bios has no settings folder".into()))?;
        let canonical_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let canonical_folder = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
        if !canonical_folder.starts_with(&canonical_root) || canonical_folder == canonical_root {
            return Err(Failure(format!("{} is not inside the plugin root {}, so it was not deleted", folder.display(), root.display())));
        }
        std::fs::remove_dir_all(&canonical_folder).map_err(|e| Failure(format!("{} could not be deleted ({e})", folder.display())))?;
        deleted = true;
        said.push(format!("Deleted plugin folder {}.", folder.display()));
    } else if let Some(folder) = &found_folder {
        said.push(format!("Kept plugin folder {} (pass delete: true to remove it).", folder.display()));
    }
    plugins::reload();
    Ok(json!({
        "ok": true,
        "name": name,
        "server_name": server,
        "folder": found_folder.map(|f| f.display().to_string()),
        "deleted": deleted,
        "agents": agents_json(&agents, true),
        "said": said.join("\n"),
    }))
}
