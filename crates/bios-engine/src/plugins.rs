//! Plugin folders: the loader that reads them at startup, and what `list_plugins`,
//! `plugin_add` and `plugin_remove` use.
//!
//! A plugin is a folder holding `bios-plugin.json` (the format is fixed in AGENTS.md and on the
//! contract page). Plugins live in `$BIOS_PLUGINS_DIR`, else `$BIOS_CONFIG_DIR/plugins`, else
//! the platform's settings folder for Bios followed by `plugins`. One folder per plugin.
//!
//! **Bios runs no plugin code.** At startup this module reads each folder's manifest and its
//! enzyme files, and hands valid enzyme entries to `bios-core`; the entries then behave like
//! the built-in table's. An MCP server declared in a manifest is never started by Bios: it is a
//! command written into each agent's own settings by `plugin_add`, so the agent starts it.
//!
//! Reads are bounded: at most [`MOST_MANIFEST`] bytes of manifest, [`MOST_ENZYME_FILE`] bytes per
//! enzyme file and [`MOST_PLUGINS`] plugin folders are read, and no path in a manifest may leave
//! the plugin's own folder. A folder that does not parse, or a file that does not, is skipped
//! and reported in the result — never a panic, never a failed startup.

use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use bios_core::plugins::{EnzymeSpec, install_enzyme_specs, parse_enzyme_file};
use serde::Serialize;
use serde_json::Value;

/// Largest manifest read.
pub const MOST_MANIFEST: u64 = 256 * 1024;
/// Largest single enzyme file read.
pub const MOST_ENZYME_FILE: u64 = 8 * 1024 * 1024;
/// Most plugin folders looked at.
pub const MOST_PLUGINS: usize = 512;
/// Most enzyme files one plugin may list.
pub const MOST_ENZYME_FILES: usize = 64;

/// The manifest of one plugin, validated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Enzyme files, relative to the plugin folder.
    pub enzymes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<Mcp>,
}

/// The MCP server a plugin declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mcp {
    pub command: String,
    pub args: Vec<String>,
    /// Kept in manifest order; written as an object.
    pub env: Vec<(String, String)>,
}

/// One plugin folder as `list_plugins` reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PluginInfo {
    /// The folder's path.
    pub folder: String,
    /// The folder's own name on disk.
    pub folder_name: String,
    /// True when the manifest was valid and the folder was read (even if some data file was
    /// skipped; `problems` then says which).
    pub loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// How many plugin enzyme entries are in force from this plugin.
    pub enzymes: usize,
    pub enzyme_names: Vec<String>,
    pub enzyme_files: Vec<String>,
    /// `bios-<name>` when the plugin declares an MCP server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_command: Option<String>,
    pub mcp_args: Vec<String>,
    /// Things that were skipped, one per line, with why.
    pub skipped: Vec<String>,
    /// Problems that did not stop the manifest from loading (for example one bad enzyme file).
    pub problems: Vec<String>,
}

/// What was found under the plugin root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Registry {
    /// The folder plugins are read from; `None` when the system gives Bios no settings folder.
    pub root: Option<String>,
    pub plugins: Vec<PluginInfo>,
}

impl Registry {
    pub fn find(&self, name: &str) -> Option<&PluginInfo> {
        self.plugins.iter().find(|p| p.name.as_deref() == Some(name))
    }
}

/// The folder plugins live in: `$BIOS_PLUGINS_DIR`, else `$BIOS_CONFIG_DIR/plugins`, else the
/// platform settings folder for Bios + `plugins` (`~/Library/Application Support/bios/plugins`
/// on a Mac).
pub fn plugins_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("BIOS_PLUGINS_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    bios_project::recents::settings_dir().map(|d| d.join("plugins"))
}

/// The server name a plugin's MCP tools are registered under.
pub fn server_name(plugin_name: &str) -> String {
    format!("bios-{plugin_name}")
}

/// Whether `name` is a valid plugin name: lowercase, `[a-z0-9][a-z0-9._-]*`, and not `bios`.
pub fn valid_plugin_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    let rest_ok = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    rest_ok && name != "bios" && name.len() <= 64
}

/// Parse and validate `bios-plugin.json`. Every path it names must be relative to the plugin
/// folder: no absolute paths, no `..`.
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value: Value = serde_json::from_str(text).map_err(|e| format!("bios-plugin.json is not valid JSON ({e})"))?;
    let Some(obj) = value.as_object() else {
        return Err("bios-plugin.json is not a JSON object".into());
    };
    let name = required_text(obj, "name")?;
    if !valid_plugin_name(&name) {
        return Err(format!(
            "name {name:?} is not valid: it must be lowercase, start with a letter or digit, use only a-z 0-9 . _ -, and not be \"bios\""
        ));
    }
    let version = required_text(obj, "version")?;
    let description = required_text(obj, "description")?;
    let homepage = optional_text(obj, "homepage")?;
    let license = optional_text(obj, "license")?;
    let mut enzymes = Vec::new();
    if let Some(data) = obj.get("data").filter(|v| !v.is_null()) {
        let Some(data) = data.as_object() else {
            return Err("\"data\" is not a JSON object".into());
        };
        if let Some(list) = data.get("enzymes").filter(|v| !v.is_null()) {
            let Some(list) = list.as_array() else {
                return Err("\"data.enzymes\" is not a list of paths".into());
            };
            if list.len() > MOST_ENZYME_FILES {
                return Err(format!("\"data.enzymes\" lists more than {MOST_ENZYME_FILES} files"));
            }
            for item in list {
                let Some(path) = item.as_str() else {
                    return Err("\"data.enzymes\" holds something that is not a path string".into());
                };
                relative_path(path).map_err(|why| format!("data.enzymes path {path:?} {why}"))?;
                enzymes.push(path.to_string());
            }
        }
    }
    let mcp = match obj.get("mcp").filter(|v| !v.is_null()) {
        None => None,
        Some(mcp) => {
            let Some(mcp) = mcp.as_object() else {
                return Err("\"mcp\" is not a JSON object".into());
            };
            let command = required_text(mcp, "command").map_err(|why| format!("mcp: {why}"))?;
            let args = match mcp.get("args").filter(|v| !v.is_null()) {
                None => Vec::new(),
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|a| a.as_str().map(str::to_string).ok_or_else(|| "mcp.args holds something that is not a string".to_string()))
                    .collect::<Result<Vec<_>, _>>()?,
                Some(_) => return Err("mcp.args is not a list of strings".into()),
            };
            if args.len() > 256 || args.iter().any(|a| a.len() > 4096) {
                return Err("mcp.args is unreasonably long".into());
            }
            let env = match mcp.get("env").filter(|v| !v.is_null()) {
                None => Vec::new(),
                Some(Value::Object(map)) => map
                    .iter()
                    .map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())).ok_or_else(|| format!("mcp.env.{k} is not a string")))
                    .collect::<Result<Vec<_>, _>>()?,
                Some(_) => return Err("mcp.env is not a JSON object of strings".into()),
            };
            Some(Mcp { command, args, env })
        }
    };
    Ok(Manifest { name, version, description, homepage, license, enzymes, mcp })
}

fn required_text(obj: &serde_json::Map<String, Value>, key: &str) -> Result<String, String> {
    match obj.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_string()),
        Some(Value::String(_)) => Err(format!("\"{key}\" is empty")),
        Some(_) => Err(format!("\"{key}\" is not a string")),
        None => Err(format!("\"{key}\" is required")),
    }
}

fn optional_text(obj: &serde_json::Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match obj.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("\"{key}\" is not a string")),
    }
}

/// Checks a path named inside a manifest: relative, with no `..` or root, so joining it to the
/// plugin folder cannot leave the folder.
pub fn relative_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("is empty".into());
    }
    if path.len() > 2048 {
        return Err("is too long".into());
    }
    if path.starts_with('/') || path.starts_with('\\') || path.contains('\0') {
        return Err("must be relative to the plugin folder, not absolute".into());
    }
    if path.as_bytes().get(1) == Some(&b':') {
        return Err("must be relative to the plugin folder, not a drive path".into());
    }
    if path.split(['/', '\\']).any(|segment| segment == "..") {
        return Err("must not contain \"..\"".into());
    }
    let mut any_normal = false;
    for part in Path::new(path).components() {
        match part {
            Component::Normal(_) => any_normal = true,
            Component::CurDir => {}
            Component::ParentDir => return Err("must not contain \"..\"".into()),
            Component::RootDir | Component::Prefix(_) => return Err("must be relative to the plugin folder".into()),
        }
    }
    if !any_normal {
        return Err("does not name a file".into());
    }
    Ok(())
}

/// Reads at most `cap` bytes of a regular file, as UTF-8 text.
fn read_bounded(path: &Path, cap: u64, what: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{what} is missing"),
        _ => format!("{what} could not be read ({e})"),
    })?;
    if !meta.is_file() {
        return Err(format!("{what} is not a file"));
    }
    if meta.len() > cap {
        return Err(format!("{what} is larger than {} KB, so it was not read", cap / 1024));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{what} could not be read ({e})"))?;
    String::from_utf8(bytes).map_err(|_| format!("{what} is not UTF-8 text"))
}

struct Scanned {
    registry: Registry,
    /// Valid enzyme specs per plugin, ready to install.
    specs: Vec<(String, Vec<EnzymeSpec>)>,
}

fn scan(root: Option<&Path>) -> Scanned {
    let mut out = Registry { root: root.map(|r| r.display().to_string()), plugins: Vec::new() };
    let mut specs = Vec::new();
    let Some(root) = root else {
        return Scanned { registry: out, specs };
    };
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Scanned { registry: out, specs },
        Err(e) => {
            out.plugins.push(PluginInfo {
                folder: root.display().to_string(),
                folder_name: "(plugin folder)".into(),
                loaded: false,
                name: None,
                version: None,
                description: None,
                homepage: None,
                license: None,
                enzymes: 0,
                enzyme_names: Vec::new(),
                enzyme_files: Vec::new(),
                mcp_server: None,
                mcp_command: None,
                mcp_args: Vec::new(),
                skipped: vec![format!("{} could not be listed ({e})", root.display())],
                problems: Vec::new(),
            });
            return Scanned { registry: out, specs };
        }
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && entry.file_type().is_ok_and(|t| t.is_dir() || (t.is_symlink() && entry.path().is_dir()))
        })
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders.truncate(MOST_PLUGINS);
    for folder in folders {
        let folder_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut info = PluginInfo {
            folder: folder.display().to_string(),
            folder_name: folder_name.clone(),
            loaded: false,
            name: None,
            version: None,
            description: None,
            homepage: None,
            license: None,
            enzymes: 0,
            enzyme_names: Vec::new(),
            enzyme_files: Vec::new(),
            mcp_server: None,
            mcp_command: None,
            mcp_args: Vec::new(),
            skipped: Vec::new(),
            problems: Vec::new(),
        };
        let manifest_path = folder.join("bios-plugin.json");
        let manifest = match read_bounded(&manifest_path, MOST_MANIFEST, "bios-plugin.json") {
            Ok(text) => match parse_manifest(&text) {
                Ok(manifest) => manifest,
                Err(why) => {
                    info.skipped.push(why);
                    out.plugins.push(info);
                    continue;
                }
            },
            Err(why) => {
                if why == "bios-plugin.json is missing" {
                    info.skipped.push("no bios-plugin.json".into());
                } else {
                    info.skipped.push(why.clone());
                }
                out.plugins.push(info);
                continue;
            }
        };
        info.loaded = true;
        info.name = Some(manifest.name.clone());
        info.version = Some(manifest.version.clone());
        info.description = Some(manifest.description.clone());
        info.homepage = manifest.homepage.clone();
        info.license = manifest.license.clone();
        if let Some(mcp) = &manifest.mcp {
            info.mcp_server = Some(server_name(&manifest.name));
            info.mcp_command = Some(mcp.command.clone());
            info.mcp_args = mcp.args.clone();
        }
        let canonical_folder = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
        let mut plugin_specs: Vec<EnzymeSpec> = Vec::new();
        for rel in &manifest.enzymes {
            let label = rel.clone();
            let path = folder.join(rel);
            // A symlink inside the plugin folder may not point out of it.
            let resolved = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !resolved.starts_with(&canonical_folder) {
                let why = format!("{label}: resolves outside the plugin folder, so it was skipped");
                info.problems.push(why);
                continue;
            }
            match read_bounded(&path, MOST_ENZYME_FILE, &label).and_then(|text| parse_enzyme_file(&text)) {
                Ok(specs_in_file) => {
                    info.enzyme_files.push(label);
                    for spec in specs_in_file {
                        if let Some(at) = plugin_specs.iter().position(|s| s.name.eq_ignore_ascii_case(&spec.name)) {
                            info.problems.push(format!("{} appears again in a later file; the later entry is used", spec.name));
                            plugin_specs[at] = spec;
                        } else {
                            plugin_specs.push(spec);
                        }
                    }
                }
                Err(why) => info.problems.push(format!("{label} skipped: {why}")),
            }
        }
        info.enzymes = plugin_specs.len();
        info.enzyme_names = plugin_specs.iter().map(|s| s.name.clone()).collect();
        if info.enzymes > 0 {
            specs.push((manifest.name.clone(), plugin_specs));
        }
        out.plugins.push(info);
    }
    Scanned { registry: out, specs }
}

struct State {
    registry: Registry,
    enzymes_installed: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn lock_state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reads the plugin folders once, at process start, and installs their enzymes into the enzyme
/// table. Called from every program's `main`; also called on first use if a test or library
/// caller reaches the registry without it.
pub fn load_at_startup() -> Registry {
    let mut held = lock_state();
    if let Some(state) = held.as_ref() {
        return state.registry.clone();
    }
    let root = plugins_dir();
    let scanned = scan(root.as_deref());
    let mut installed = false;
    for (plugin, specs) in &scanned.specs {
        // A failure here cannot happen for specs that parsed, but it is still only reported.
        match install_enzyme_specs(specs, &format!("plugin {plugin}")) {
            Ok(_) => installed = true,
            Err(why) => eprintln!("bios: plugin {plugin}: enzymes not loaded: {why}"),
        }
    }
    let _ = installed;
    let state = State { registry: scanned.registry.clone(), enzymes_installed: true };
    *held = Some(state);
    scanned.registry
}

/// The plugin folders as they are now. The first call reads them and installs their enzymes;
/// later calls return what was read unless [`reload`] was called.
pub fn registry() -> Registry {
    if let Some(state) = lock_state().as_ref() {
        return state.registry.clone();
    }
    load_at_startup()
}

/// Reads the plugin folders again (after `plugin_add` or `plugin_remove` changed them), without
/// re-installing enzymes: enzyme entries take effect at the next process start.
pub fn reload() -> Registry {
    let root = plugins_dir();
    let scanned = scan(root.as_deref());
    let mut held = lock_state();
    let enzymes_installed = held.as_ref().is_some_and(|state| state.enzymes_installed);
    *held = Some(State { registry: scanned.registry.clone(), enzymes_installed });
    scanned.registry
}

/// Reads the manifest of one plugin folder, for `plugin_add`.
pub fn read_manifest(folder: &Path) -> Result<Manifest, String> {
    let text = read_bounded(&folder.join("bios-plugin.json"), MOST_MANIFEST, "bios-plugin.json")
        .map_err(|why| format!("{}: {why}", folder.join("bios-plugin.json").display()))?;
    parse_manifest(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_names_follow_the_format() {
        for good in ["extras", "my-plugin", "a.b_c-1", "x", "9lives"] {
            assert!(valid_plugin_name(good), "{good}");
        }
        for bad in ["", "bios", "Extras", "-lead", ".dot", "has space", "ä", "a/b"] {
            assert!(!valid_plugin_name(bad), "{bad}");
        }
    }

    #[test]
    fn manifest_paths_cannot_leave_the_plugin_folder() {
        for bad in ["/etc/passwd", "../x.tsv", "data/../../x", "C:\\x", "", ".", "a\\..\\b"] {
            assert!(relative_path(bad).is_err(), "{bad}");
        }
        for good in ["enzymes.tsv", "data/enzymes.tsv", "./data/enzymes.json"] {
            assert!(relative_path(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn a_manifest_is_validated_as_the_format_fixes_it() {
        let ok = r#"{"name":"extras","version":"1.0.0","description":"Adds things.","homepage":"https://x","license":"MIT","data":{"enzymes":["data/e.tsv"]},"mcp":{"command":"python3","args":["server.py"],"env":{"A":"1"}},"extra":true}"#;
        let m = parse_manifest(ok).unwrap();
        assert_eq!(m.name, "extras");
        assert_eq!(m.enzymes, vec!["data/e.tsv"]);
        let mcp = m.mcp.unwrap();
        assert_eq!((mcp.command.as_str(), mcp.args, mcp.env), ("python3", vec!["server.py".to_string()], vec![("A".to_string(), "1".to_string())]));

        for (text, needle) in [
            (r#"{"name":"bios","version":"1","description":"x"}"#, "not valid"),
            (r#"{"name":"Extras","version":"1","description":"x"}"#, "not valid"),
            (r#"{"name":"extras","version":"1"}"#, "description"),
            (r#"{"name":"extras","version":"1","description":"x","data":{"enzymes":["/abs"]}}"#, "absolute"),
            (r#"{"name":"extras","version":"1","description":"x","data":{"enzymes":["../e.tsv"]}}"#, ".."),
            (r#"{"name":"extras","version":"1","description":"x","mcp":{"args":[]}}"#, "command"),
            (r#"{"name":"extras","version":"1","description":"x","mcp":{"command":"p","args":[1]}}"#, "not a string"),
            ("not json", "not valid JSON"),
        ] {
            let err = parse_manifest(text).unwrap_err();
            assert!(err.contains(needle), "{text}: {err}");
        }
    }

    #[test]
    fn scanning_skips_bad_folders_and_keeps_good_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let good = root.join("good");
        std::fs::create_dir_all(good.join("data")).unwrap();
        std::fs::write(good.join("bios-plugin.json"), r#"{"name":"good","version":"1.0.0","description":"ok","data":{"enzymes":["data/e.tsv"]}}"#)
            .unwrap();
        std::fs::write(good.join("data/e.tsv"), "name,site,top_cut,bottom_cut\nTestPlugI,ACGTACGT,2,6\n").unwrap();
        let empty = root.join("nom");
        std::fs::create_dir_all(&empty).unwrap();
        let broken = root.join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("bios-plugin.json"), "{not json").unwrap();
        let baddata = root.join("baddata");
        std::fs::create_dir_all(&baddata).unwrap();
        std::fs::write(baddata.join("bios-plugin.json"), r#"{"name":"baddata","version":"1.0.0","description":"x","data":{"enzymes":["nope.tsv"]}}"#)
            .unwrap();

        let scanned = scan(Some(root));
        let names: Vec<&str> = scanned.registry.plugins.iter().map(|p| p.folder_name.as_str()).collect();
        assert_eq!(names, vec!["baddata", "broken", "good", "nom"]);
        let get = |n: &str| scanned.registry.plugins.iter().find(|p| p.folder_name == n).unwrap();
        assert!(get("good").loaded);
        assert_eq!(get("good").enzymes, 1);
        assert_eq!(get("good").enzyme_names, vec!["TestPlugI"]);
        assert!(!get("nom").loaded);
        assert_eq!(get("nom").skipped, vec!["no bios-plugin.json"]);
        assert!(!get("broken").loaded);
        assert!(get("broken").skipped[0].contains("not valid JSON"));
        assert!(get("baddata").loaded, "a valid manifest with a missing data file still loads and reports");
        assert!(get("baddata").problems.iter().any(|p| p.contains("nope.tsv")));
        assert_eq!(scanned.registry.root.as_deref(), Some(root.to_string_lossy().as_ref()));
    }
}
