//! `bios-cli plugin add/list/remove` end to end, on a made-up computer: a scratch home, a
//! scratch plugin root, a scratch settings folder, and a PATH with no agent programs on it
//! (so no real agent's command line is run or settings file touched). Cursor and Zed are
//! pretended to be installed through their settings folders in the scratch home.

#![allow(clippy::cognitive_complexity)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

struct Scratch {
    _dir: tempfile::TempDir,
    home: PathBuf,
    plugins: PathBuf,
    config: PathBuf,
    tmp: PathBuf,
    bin: PathBuf,
}

impl Scratch {
    fn new() -> Scratch {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        let home = at.join("home");
        let plugins = at.join("plugins");
        let config = at.join("config");
        let tmp = at.join("tmp");
        let bin = at.join("bin");
        for d in [&home, &plugins, &config, &tmp, &bin] {
            std::fs::create_dir_all(d).unwrap();
        }
        let home = home.clone();
        let cursor = home.join(".cursor");
        std::fs::create_dir_all(&cursor).unwrap();
        std::fs::write(cursor.join("mcp.json"), r#"{"mcpServers":{"other":{"command":"other-cmd"}},"theme":"dark"}"#).unwrap();
        // Zed keeps its settings in a different place on each system, and Bios looks there, so the
        // made-up computer has to have the folder its own system uses (see `connect::Places`).
        let made_up = if cfg!(windows) { home.join("AppData/Roaming") } else { home.join(".config") };
        std::fs::create_dir_all(made_up.join("Zed")).unwrap();
        std::fs::write(made_up.join("Zed/settings.json"), "{}").unwrap();
        Scratch { _dir: dir, home, plugins, config, tmp, bin }
    }

    fn cli(&self, args: &[&str]) -> (bool, Value, String) {
        let exe = env!("CARGO_BIN_EXE_bios-cli");
        let output = Command::new(exe)
            .args(args)
            .env_clear()
            .env("HOME", &self.home)
            // On Windows the agents find their settings through these, so the scratch computer
            // sets them too, or the Windows half of the check would be looking at a real folder.
            .env("APPDATA", self.home.join("AppData/Roaming"))
            .env("LOCALAPPDATA", self.home.join("AppData/Local"))
            .env("USERPROFILE", &self.home)
            .env("TMPDIR", &self.tmp)
            .env("PATH", &self.bin)
            .env("BIOS_CONFIG_DIR", &self.config)
            .env("BIOS_PLUGINS_DIR", &self.plugins)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let value =
            serde_json::from_str::<Value>(stdout.trim()).unwrap_or_else(|e| panic!("stdout is not JSON ({e}):\nstdout: {stdout}\nstderr: {stderr}"));
        (output.status.success(), value, stderr)
    }
}

fn write_plugin(dir: &Path, name: &str, with_data: bool) {
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let data = if with_data { r#","data":{"enzymes":["data/enzymes.tsv"]}"# } else { "" };
    std::fs::write(
        dir.join("bios-plugin.json"),
        format!(r#"{{"name":"{name}","version":"0.2.0","description":"A demo plugin.","homepage":"https://example.org/demo","license":"MIT"{data},"mcp":{{"command":"python3","args":["server.py","--mode","x"],"env":{{"DEMO":"1"}}}}}}"#),
    )
    .unwrap();
    std::fs::write(dir.join("data/enzymes.tsv"), "name,site,top_cut,bottom_cut\nDemoEnzI,ACGTACGT,2,6\n").unwrap();
    std::fs::write(dir.join("server.py"), "print('x')\n").unwrap();
}

#[test]
fn plugin_add_list_remove_end_to_end() {
    let s = Scratch::new();
    let source = s._dir.path().join("source-plugin");
    write_plugin(&source, "demo-tools", true);
    let cursor_file = s.home.join(".cursor/mcp.json");
    let zed_file = if cfg!(windows) { s.home.join("AppData/Roaming/Zed/settings.json") } else { s.home.join(".config/zed/settings.json") };
    let before = std::fs::read_to_string(&cursor_file).unwrap();
    eprintln!("BEFORE cursor mcp.json:\n{before}");

    // dry run: nothing copied, nothing written
    let (ok, dry, stderr) = s.cli(&["plugin", "add", source.to_str().unwrap(), "--dry-run"]);
    assert!(ok, "{dry} {stderr}");
    assert_eq!(dry["dry_run"], true);
    assert!(!s.plugins.join("demo-tools").exists());
    assert_eq!(std::fs::read_to_string(&cursor_file).unwrap(), before);

    // add
    let (ok, added, stderr) = s.cli(&["plugin", "add", source.to_str().unwrap()]);
    assert!(ok, "{added} {stderr}");
    assert_eq!(added["ok"], true);
    assert_eq!(added["server_name"], "bios-demo-tools");
    let installed = s.plugins.join("demo-tools");
    assert!(installed.join("bios-plugin.json").is_file());
    let server_py = std::fs::canonicalize(installed.join("server.py")).unwrap();
    let cursor_agent = added["agents"].as_array().unwrap().iter().find(|a| a["agent"] == "Cursor").unwrap().clone();
    assert_eq!(cursor_agent["status"], "connected", "{cursor_agent}");
    let after = std::fs::read_to_string(&cursor_file).unwrap();
    eprintln!("AFTER add cursor mcp.json:\n{after}");
    let doc: Value = serde_json::from_str(&after).unwrap();
    assert_eq!(doc["theme"], "dark");
    assert_eq!(doc["mcpServers"]["other"]["command"], "other-cmd");
    assert_eq!(doc["mcpServers"]["bios-demo-tools"]["command"], "python3");
    assert_eq!(doc["mcpServers"]["bios-demo-tools"]["args"], json!([server_py.display().to_string(), "--mode", "x"]));
    assert_eq!(doc["mcpServers"]["bios-demo-tools"]["env"]["DEMO"], "1");
    let zed: Value = serde_json::from_str(&std::fs::read_to_string(&zed_file).unwrap()).unwrap();
    assert_eq!(zed["context_servers"]["bios-demo-tools"]["command"], "python3");
    eprintln!("AFTER add zed settings.json:\n{}", std::fs::read_to_string(&zed_file).unwrap());

    // list
    let (ok, listed, stderr) = s.cli(&["plugin", "list"]);
    assert!(ok, "{listed} {stderr}");
    eprintln!("LIST:\n{}", serde_json::to_string_pretty(&listed).unwrap());
    let plugin = listed["plugins"].as_array().unwrap().iter().find(|p| p["name"] == "demo-tools").unwrap().clone();
    assert_eq!(plugin["loaded"], true);
    assert_eq!(plugin["enzymes"], 1);
    assert_eq!(plugin["enzyme_names"], json!(["DemoEnzI"]));
    assert_eq!(plugin["mcp_server"], "bios-demo-tools");
    assert_eq!(plugin["description"], "A demo plugin.");

    // remove without delete: server gone, folder kept
    let (ok, removed, stderr) = s.cli(&["plugin", "remove", "demo-tools"]);
    assert!(ok, "{removed} {stderr}");
    assert_eq!(removed["deleted"], false);
    let c = removed["agents"].as_array().unwrap().iter().find(|a| a["agent"] == "Cursor").unwrap().clone();
    assert_eq!(c["status"], "removed", "{c}");
    let after_remove = std::fs::read_to_string(&cursor_file).unwrap();
    eprintln!("AFTER remove cursor mcp.json:\n{after_remove}");
    let doc: Value = serde_json::from_str(&after_remove).unwrap();
    assert!(doc["mcpServers"]["bios-demo-tools"].is_null());
    assert_eq!(doc["mcpServers"]["other"]["command"], "other-cmd");
    assert!(installed.is_dir(), "folder kept without delete");
    let zed: Value = serde_json::from_str(&std::fs::read_to_string(&zed_file).unwrap()).unwrap();
    assert!(zed["context_servers"]["bios-demo-tools"].is_null());

    // remove again: absent
    let (ok, again, _) = s.cli(&["plugin", "remove", "demo-tools"]);
    assert!(ok);
    let c = again["agents"].as_array().unwrap().iter().find(|a| a["agent"] == "Cursor").unwrap().clone();
    assert_eq!(c["status"], "absent", "{c}");

    // delete removes the folder too
    let (ok, deleted, stderr) = s.cli(&["plugin", "remove", "demo-tools", "--delete"]);
    assert!(ok, "{deleted} {stderr}");
    assert_eq!(deleted["deleted"], true);
    assert!(!installed.exists());

    // invalid plugin refused before anything is written
    let bad = s._dir.path().join("bad-plugin");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("bios-plugin.json"), r#"{"name":"Bad Name","version":"1","description":"x"}"#).unwrap();
    let exe = env!("CARGO_BIN_EXE_bios-cli");
    let out = Command::new(exe)
        .args(["plugin", "add", bad.to_str().unwrap()])
        .env_clear()
        .env("HOME", &s.home)
        .env("TMPDIR", &s.tmp)
        .env("PATH", &s.bin)
        .env("BIOS_CONFIG_DIR", &s.config)
        .env("BIOS_PLUGINS_DIR", &s.plugins)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not valid"), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_dir(&s.plugins).unwrap().count(), 0);
}

#[test]
fn an_enzyme_file_dropped_in_changes_the_answers_and_absence_changes_nothing() {
    // A scratch project with a plasmid that has a QxaI site (ACGACGT), which the built-in
    // table does not know. Run `digest_plasmid` and `find_restriction_sites` with the plugin
    // root empty and then with the plugin in it.
    let s = Scratch::new();
    let project = s._dir.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("test.gb"), "LOCUS       test                     20 bp    DNA     circular SYN 01-JAN-2020\nDEFINITION  test.\nACCESSION   .\nVERSION     .\nFEATURES             Location/Qualifiers\nORIGIN\n        1 aagaattctt tacgacgttt\n//\n").unwrap();
    let exe = env!("CARGO_BIN_EXE_bios-cli");
    let run = |command: &str, json: &str| -> Result<Value, String> {
        let out = Command::new(exe)
            .args(["run", project.to_str().unwrap(), command, json])
            .env_clear()
            .env("HOME", &s.home)
            .env("TMPDIR", &s.tmp)
            .env("PATH", &s.bin)
            .env("BIOS_CONFIG_DIR", &s.config)
            .env("BIOS_PLUGINS_DIR", &s.plugins)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        if out.status.success() { Ok(serde_json::from_str(&stdout).unwrap()) } else { Err(stderr.trim().to_string()) }
    };
    // Absent: QxaI is not an enzyme Bios knows, and the table's enzymes answer as always.
    let none_digest = run("digest_plasmid", r#"{"plasmid":"test","enzymes":["QxaI"]}"#);
    let none_sites = run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["QxaI"]}"#);
    eprintln!("ABSENT digest: {none_digest:?}");
    eprintln!("ABSENT sites: {none_sites:?}");
    assert!(none_digest.as_ref().err().is_some_and(|e| e.contains("QxaI") && e.contains("enzyme")), "{none_digest:?}");
    assert!(none_sites.as_ref().err().is_some_and(|e| e.contains("QxaI") && e.contains("enzyme")), "{none_sites:?}");
    let eco_none = run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["EcoRI","BsaI"]}"#).unwrap();
    let digest_none = run("digest_plasmid", r#"{"plasmid":"test","enzymes":["EcoRI"]}"#).unwrap();
    eprintln!("ABSENT eco_none: {}", serde_json::to_string(&eco_none).unwrap());

    // Drop the plugin folder in directly (as a user copying it would).
    let plugin = s.plugins.join("qxa-plugin");
    std::fs::create_dir_all(plugin.join("data")).unwrap();
    std::fs::write(
        plugin.join("bios-plugin.json"),
        r#"{"name":"qxa-plugin","version":"1.0.0","description":"Adds QxaI.","data":{"enzymes":["data/enzymes.json"]}}"#,
    )
    .unwrap();
    std::fs::write(
        plugin.join("data/enzymes.json"),
        r#"[{"name":"QxaI","aliases":["Qxa"],"site":"ACGACGT","top_cut":2,"bottom_cut":5,"type2s":false}]"#,
    )
    .unwrap();

    let some_digest = run("digest_plasmid", r#"{"plasmid":"test","enzymes":["QxaI"]}"#).unwrap();
    let some_sites = run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["QxaI"]}"#).unwrap();
    eprintln!("WITH PLUGIN digest: {}", serde_json::to_string(&some_digest).unwrap());
    eprintln!("WITH PLUGIN sites: {}", serde_json::to_string(&some_sites).unwrap());
    assert!(serde_json::to_string(&some_digest).unwrap().contains("QxaI"), "with plugin: {some_digest}");
    assert!(serde_json::to_string(&some_sites).unwrap().contains("QxaI"), "with plugin: {some_sites}");
    // The table's own enzymes answer exactly as before while the plugin is present.
    assert_eq!(eco_none, run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["EcoRI","BsaI"]}"#).unwrap());
    assert_eq!(digest_none, run("digest_plasmid", r#"{"plasmid":"test","enzymes":["EcoRI"]}"#).unwrap());
    // And removing the folder restores the earlier answers exactly.
    std::fs::remove_dir_all(&plugin).unwrap();
    assert_eq!(eco_none, run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["EcoRI","BsaI"]}"#).unwrap());
    assert_eq!(digest_none, run("digest_plasmid", r#"{"plasmid":"test","enzymes":["EcoRI"]}"#).unwrap());
    assert!(run("find_restriction_sites", r#"{"plasmid":"test","enzymes":["QxaI"]}"#).is_err());
}
