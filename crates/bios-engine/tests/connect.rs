//! Connecting the agents on a computer to Bios, on a made-up computer: a home folder, a PATH and
//! settings folders in a temporary folder, and pretend command lines that write down what they
//! were asked. No real agent's settings are read or written.

use std::path::{Path, PathBuf};

use bios_engine::Session;
use bios_engine::connect::{self, Connection, Os, Places, Put, Status};
use bios_project::{Actor, Who};
use serde_json::{Value, json};

fn person() -> Who {
    Who { actor: Actor::Human, source: "window".into(), session: None }
}

/// A computer of `os` whose home is `home`, pointing agents at a `bios-cli` in `home/app`.
fn computer(os: Os, home: &Path) -> Places {
    let app = home.join("app");
    std::fs::create_dir_all(&app).unwrap();
    let cli = app.join(os.program("bios-cli"));
    std::fs::write(&cli, "").unwrap();
    Places {
        home: Some(home.to_path_buf()),
        app_data: Some(home.join("AppData").join("Roaming")),
        local_app_data: Some(home.join("AppData").join("Local")),
        cli: Some(cli),
        ..Places::empty(os)
    }
}

/// A program file at `path`, marked executable, that does nothing.
fn program(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    executable(path);
    path.to_path_buf()
}

#[cfg(unix)]
fn executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn executable(_: &Path) {}

fn run(places: Places, dry_run: bool) -> Connection {
    let answer = Session::for_app(person()).unwrap().with_places(places).execute("connect_agents", &json!({ "dry_run": dry_run })).unwrap();
    serde_json::from_value(answer).unwrap()
}

fn status(connection: &Connection, agent: &str) -> Status {
    connection.agents.iter().find(|a| a.agent == agent).unwrap_or_else(|| panic!("no {agent} in {connection:?}")).status
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

// --- The settings file of an app (the Claude app, Cursor) ---

#[test]
fn putting_bios_in_keeps_every_other_key_and_server_in_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("claude_desktop_config.json");
    let before = r#"{
  "globalShortcut": "Alt+Space",
  "mcpServers": {
    "zeta": { "command": "npx", "args": ["-y", "@z/server"], "env": { "KEY": "k" } },
    "alpha": { "command": "/usr/bin/alpha" }
  },
  "preferences": { "sidebarMode": "chat", "quickEntry": true, "width": 1.5 }
}
"#;
    std::fs::write(&file, before).unwrap();
    assert_eq!(connect::put_server(&file, Path::new("/Apps/Bios.app/Contents/MacOS/bios-cli"), connect::MCP_SERVERS).unwrap(), Put::Written);
    let after = std::fs::read_to_string(&file).unwrap();
    let want = r#"{
  "globalShortcut": "Alt+Space",
  "mcpServers": {
    "zeta": {
      "command": "npx",
      "args": [
        "-y",
        "@z/server"
      ],
      "env": {
        "KEY": "k"
      }
    },
    "alpha": {
      "command": "/usr/bin/alpha"
    },
    "bios": {
      "command": "/Apps/Bios.app/Contents/MacOS/bios-cli",
      "args": [
        "mcp"
      ]
    }
  },
  "preferences": {
    "sidebarMode": "chat",
    "quickEntry": true,
    "width": 1.5
  }
}
"#;
    assert_eq!(after, want);
    assert_eq!(std::fs::read_to_string(dir.path().join("claude_desktop_config.json.before-bios")).unwrap(), before, "the file as it was is kept");
}

#[test]
fn an_earlier_bios_is_replaced_where_it_stood_and_the_same_one_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mcp.json");
    std::fs::write(&file, r#"{"mcpServers":{"bios":{"command":"/old/bios-cli","args":["mcp","/old/project"]},"web":{"command":"w"}}}"#).unwrap();
    assert_eq!(connect::put_server(&file, Path::new("/new/bios-cli"), connect::MCP_SERVERS).unwrap(), Put::Written);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.find("\"bios\"").unwrap() < written.find("\"web\"").unwrap(), "bios stays where it was: {written}");
    assert_eq!(read(&file)["mcpServers"], json!({ "bios": { "command": "/new/bios-cli", "args": ["mcp"] }, "web": { "command": "w" } }));

    // Pointing it at the same copy again writes nothing, not even the copy of the file before.
    std::fs::remove_file(dir.path().join("mcp.json.before-bios")).unwrap();
    assert_eq!(connect::put_server(&file, Path::new("/new/bios-cli"), connect::MCP_SERVERS).unwrap(), Put::Unchanged);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    assert!(!dir.path().join("mcp.json.before-bios").exists());
}

#[test]
fn a_settings_file_that_is_not_valid_json_is_refused_and_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("claude_desktop_config.json");
    for broken in ["{ \"mcpServers\": { \"web\": { } ", "// my servers\n{}", "[1, 2]", "{\"mcpServers\": [\"web\"]}", "\"text\""] {
        std::fs::write(&file, broken).unwrap();
        let why = connect::put_server(&file, Path::new("/x/bios-cli"), connect::MCP_SERVERS).unwrap_err();
        assert!(why.contains("JSON"), "{broken:?}: {why}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken, "left exactly as it was");
        assert!(!dir.path().join("claude_desktop_config.json.before-bios").exists());
    }
}

#[test]
fn an_empty_file_a_byte_order_mark_and_no_file_at_all_are_all_a_start() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.json");
    std::fs::write(&empty, "  \n").unwrap();
    connect::put_server(&empty, Path::new("/x/bios-cli"), connect::MCP_SERVERS).unwrap();
    assert_eq!(read(&empty), json!({ "mcpServers": { "bios": { "command": "/x/bios-cli", "args": ["mcp"] } } }));

    // Windows PowerShell 5.1 writes a byte-order mark before the JSON.
    let marked = dir.path().join("marked.json");
    std::fs::write(&marked, "\u{feff}{\"theme\":\"dark\"}").unwrap();
    connect::put_server(&marked, Path::new("C:\\Users\\Jo Doe\\AppData\\Local\\Programs\\bios\\bios-cli.exe"), connect::MCP_SERVERS).unwrap();
    let text = std::fs::read_to_string(&marked).unwrap();
    assert!(!text.starts_with('\u{feff}'));
    assert_eq!(read(&marked)["mcpServers"]["bios"]["command"], "C:\\Users\\Jo Doe\\AppData\\Local\\Programs\\bios\\bios-cli.exe");
    assert_eq!(read(&marked)["theme"], "dark");

    let none = dir.path().join("none.json");
    assert_eq!(connect::put_server(&none, Path::new("/x/bios-cli"), connect::MCP_SERVERS).unwrap(), Put::Written);
    assert_eq!(read(&none)["mcpServers"]["bios"]["args"], json!(["mcp"]));
    assert!(!dir.path().join("none.json.before-bios").exists(), "nothing was there to keep");
}

#[cfg(unix)]
#[test]
fn a_settings_file_that_is_a_link_is_written_where_it_points_and_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("dotfiles").join("mcp.json");
    std::fs::create_dir_all(real.parent().unwrap()).unwrap();
    std::fs::write(&real, r#"{"mcpServers":{"web":{"command":"w","env":{"TOKEN":"secret"}}}}"#).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.path().join("mcp.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    connect::put_server(&link, Path::new("/x/bios-cli"), connect::MCP_SERVERS).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link stays a link");
    assert_eq!(read(&real)["mcpServers"]["bios"]["command"], "/x/bios-cli");
    assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
    let kept = real.with_file_name("mcp.json.before-bios");
    assert_eq!(std::fs::metadata(kept).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn the_claude_app_and_cursor_are_connected_when_their_folders_are_there_and_a_broken_file_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Mac, home);
    let claude = home.join("Library").join("Application Support").join("Claude");
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::write(home.join(".cursor").join("mcp.json"), "{ not json").unwrap();

    let connection = run(places.clone(), false);
    assert_eq!(status(&connection, "Claude app"), Status::Connected);
    let config = read(&claude.join("claude_desktop_config.json"));
    assert_eq!(config, json!({ "mcpServers": { "bios": { "command": connection.cli, "args": ["mcp"] } } }), "made, as the folder was there");
    let cursor = connection.agents.iter().find(|a| a.agent == "Cursor").unwrap();
    assert_eq!(cursor.status, Status::Failed);
    let why = cursor.why.as_deref().unwrap();
    assert!(why.starts_with("~/.cursor/mcp.json is not valid JSON") && why.ends_with("so it was left as it is"), "{why}");
    assert_eq!(cursor.manual, format!("\"bios\": {{\"command\":{},\"args\":[\"mcp\"]}}", json!(connection.cli)));
    assert_eq!(cursor.add_to.as_deref(), Some("~/.cursor/mcp.json"));
    assert_eq!(std::fs::read_to_string(home.join(".cursor").join("mcp.json")).unwrap(), "{ not json");
    assert_eq!(connection.next, ["Claude app: quit it (Cmd-Q) and open it again."]);
    assert!(connection.said.contains("Connected to the Claude app as \"bios\"."), "{}", connection.said);
    assert!(connection.said.contains("Connecting Cursor did not work"), "{}", connection.said);
}

#[test]
fn on_windows_the_store_copy_of_the_claude_app_is_told_as_well() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Windows, home);
    let roaming = home.join("AppData").join("Roaming").join("Claude");
    let store = home.join("AppData").join("Local").join("Packages").join("Claude_pzs8sxrjxfjjc").join("LocalCache").join("Roaming").join("Claude");
    // A package of another app, and one of Claude's never opened, are left alone.
    let other = home.join("AppData").join("Local").join("Packages").join("Microsoft.WindowsCalculator_8wekyb3d8bbwe");
    let unopened = home.join("AppData").join("Local").join("Packages").join("Claude_unopened");
    for folder in [&roaming, &store, &other, &unopened] {
        std::fs::create_dir_all(folder).unwrap();
    }
    assert_eq!(places.claude_app_dirs(), [roaming.clone(), store.clone()]);
    let connection = run(places, false);
    let app = connection.agents.iter().find(|a| a.agent == "Claude app").unwrap();
    assert_eq!(app.status, Status::Connected);
    assert_eq!(app.files.len(), 2);
    for folder in [&roaming, &store] {
        let cli = read(&folder.join("claude_desktop_config.json"))["mcpServers"]["bios"]["command"].as_str().unwrap().to_string();
        assert!(cli.ends_with("bios-cli.exe"), "{cli}");
    }
    assert!(!unopened.join("LocalCache").exists());
    assert_eq!(connection.next, ["Claude app: quit it (right-click its icon by the clock, Quit) and open it again."]);
}

#[test]
fn one_broken_copy_of_the_claude_app_is_not_called_connected() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Windows, home);
    let roaming = home.join("AppData").join("Roaming").join("Claude");
    let store = home.join("AppData").join("Local").join("Packages").join("Claude_x").join("LocalCache").join("Roaming").join("Claude");
    std::fs::create_dir_all(&roaming).unwrap();
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("claude_desktop_config.json"), "{,}").unwrap();
    let connection = run(places, false);
    let app = connection.agents.iter().find(|a| a.agent == "Claude app").unwrap();
    assert_eq!(app.status, Status::Failed, "the Store copy reads its own file, which was not changed");
    let add_to = app.add_to.as_deref().unwrap();
    assert!(add_to.contains("Claude_x") && !add_to.contains(" and in "), "only the refused one: {add_to}");
    assert!(read(&roaming.join("claude_desktop_config.json"))["mcpServers"]["bios"].is_object(), "the other copy was still told");
}

// --- Each app's own shape ---

#[test]
fn each_app_is_written_where_it_keeps_its_servers_and_no_folder_is_made_for_one_that_is_not_here() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Mac, home);
    let windsurf = home.join(".codeium").join("windsurf");
    let zed = home.join(".config").join("zed");
    let cline = home.join("Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev/settings");
    let opencode = home.join(".config").join("opencode");
    // A Goose folder with no settings file in it: nothing of Goose's is written either way.
    for folder in [&windsurf, &zed, &cline, &opencode, &home.join(".config").join("goose")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // Each with something of its own in it already, which must come back as it was.
    std::fs::write(zed.join("settings.json"), r#"{"theme":"One Dark","context_servers":{"web":{"command":"w"}}}"#).unwrap();
    std::fs::write(opencode.join("opencode.json"), r#"{"model":"a/b","mcp":{"servers":{"web":{"type":"local","command":["w"],"enabled":true}}}}"#)
        .unwrap();
    std::fs::write(cline.join("cline_mcp_settings.json"), r#"{"mcpServers":{"bios":{"command":"/old/bios-cli","args":["mcp","/old/project"]}}}"#)
        .unwrap();

    let connection = run(places, false);
    let cli = connection.cli.clone();
    for agent in ["Windsurf", "Zed", "Cline", "opencode"] {
        assert_eq!(status(&connection, agent), Status::Connected, "{agent}: {connection:?}");
    }
    // Windsurf's file was not there; its folder was, so the file was made.
    assert_eq!(read(&windsurf.join("mcp_config.json")), json!({ "mcpServers": { "bios": { "command": cli, "args": ["mcp"] } } }));
    let zed_json = read(&zed.join("settings.json"));
    assert_eq!(zed_json["theme"], "One Dark");
    assert_eq!(zed_json["context_servers"], json!({ "web": { "command": "w" }, "bios": { "command": cli, "args": ["mcp"] } }));
    assert!(zed_json["mcpServers"].is_null(), "Zed keeps its servers under context_servers and nowhere else");
    let open_json = read(&opencode.join("opencode.json"));
    assert_eq!(open_json["model"], "a/b");
    assert_eq!(
        open_json["mcp"]["servers"],
        json!({
            "web": { "type": "local", "command": ["w"], "enabled": true },
            "bios": { "type": "local", "command": [cli, "mcp"], "enabled": true },
        }),
        "one list for the command, no args"
    );
    assert_eq!(read(&cline.join("cline_mcp_settings.json"))["mcpServers"], json!({ "bios": { "command": cli, "args": ["mcp"] } }), "replaced");

    for agent in ["Cursor", "Goose", "Continue", "ChatGPT app"] {
        assert_eq!(status(&connection, agent), Status::NotFound, "{agent}");
    }
    for made in [home.join(".cursor"), home.join(".continue"), home.join(".codex"), home.join(".config").join("goose").join("config.yaml")] {
        assert!(!made.exists(), "{} was made for an app that is not on this computer", made.display());
    }
}

#[test]
fn windsurf_is_told_in_both_of_its_places_when_both_are_there() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let old = home.join(".codeium").join("windsurf");
    let new = home.join(".config").join("devin");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    let connection = run(computer(Os::Mac, home), false);
    let windsurf = connection.agents.iter().find(|a| a.agent == "Windsurf").unwrap();
    assert_eq!(windsurf.status, Status::Connected);
    assert_eq!(windsurf.files.len(), 2, "{windsurf:?}");
    for folder in [&old, &new] {
        assert_eq!(read(&folder.join("mcp_config.json"))["mcpServers"]["bios"]["command"], connection.cli);
    }
}

#[test]
fn settings_with_comments_in_them_are_not_rewritten_and_the_lines_to_add_are_given() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let zed = home.join(".config").join("zed");
    std::fs::create_dir_all(&zed).unwrap();
    // Zed's settings come with comments in them, which is not JSON and is not guessed at.
    let before = "// Zed settings\n{\n  \"theme\": \"One Dark\"\n}\n";
    std::fs::write(zed.join("settings.json"), before).unwrap();
    let connection = run(computer(Os::Mac, home), false);
    let agent = connection.agents.iter().find(|a| a.agent == "Zed").unwrap();
    assert_eq!(agent.status, Status::Failed);
    assert!(agent.why.as_deref().unwrap().contains("has comments in it"), "{:?}", agent.why);
    assert_eq!(std::fs::read_to_string(zed.join("settings.json")).unwrap(), before, "left exactly as it was");
    assert!(!zed.join("settings.json.before-bios").exists());
    assert_eq!(agent.manual, format!("\"bios\": {{\"command\":{},\"args\":[\"mcp\"]}}", json!(connection.cli)));
    assert_eq!(agent.under.as_deref(), Some("\"context_servers\""));
    assert_eq!(agent.add_to.as_deref(), Some("~/.config/zed/settings.json"));
}

#[test]
fn goose_and_continue_are_found_and_given_the_lines_to_add_in_their_own_yaml() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let goose = home.join(".config").join("goose").join("config.yaml");
    let continues = home.join(".continue").join("config.yaml");
    for (file, text) in [(&goose, "# mine\nGOOSE_PROVIDER: anthropic\n"), (&continues, "name: my assistant\n")] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let connection = run(computer(Os::Mac, home), false);
    let cli = &connection.cli;
    for file in [&goose, &continues] {
        assert!(!file.with_extension("yaml.before-bios").exists());
    }
    assert_eq!(std::fs::read_to_string(&goose).unwrap(), "# mine\nGOOSE_PROVIDER: anthropic\n", "Bios does not write YAML");
    assert_eq!(std::fs::read_to_string(&continues).unwrap(), "name: my assistant\n");

    let agent = |name: &str| connection.agents.iter().find(|a| a.agent == name).unwrap();
    assert_eq!(agent("Goose").status, Status::Manual);
    assert_eq!(
        agent("Goose").manual,
        format!("extensions:\n  bios:\n    type: stdio\n    cmd: {}\n    args: [\"mcp\"]\n    enabled: true", json!(cli))
    );
    assert_eq!(agent("Goose").add_to.as_deref(), Some("~/.config/goose/config.yaml"));
    assert_eq!(agent("Goose").under, None, "the lines name their own section");
    assert_eq!(agent("Goose").next.as_deref(), Some("Goose: add these lines to ~/.config/goose/config.yaml yourself, then start a new session."));
    assert_eq!(agent("Continue").status, Status::Manual);
    assert_eq!(
        agent("Continue").manual,
        format!("mcpServers:\n  - name: bios\n    command: {}\n    args: [\"mcp\"]", json!(cli)),
        "a list, not a map"
    );
    assert_eq!(agent("Continue").next.as_deref(), Some("Continue: add these lines to ~/.continue/config.yaml yourself, then reload your editor."));
    assert!(connection.said.contains("Goose is on this computer. Add these lines to ~/.config/goose/config.yaml yourself"), "{}", connection.said);
}

// --- The ChatGPT app and the TOML it shares with Codex ---

/// A path as TOML writes it: a literal string when it holds a backslash, as a Windows path does.
fn toml_str(path: &str) -> String {
    toml_edit::Value::from(path).to_string()
}

/// A Mac with the ChatGPT app installed in the person's own Applications folder.
fn with_chatgpt(home: &Path) -> Places {
    let apps = home.join("Applications");
    std::fs::create_dir_all(apps.join("ChatGPT.app")).unwrap();
    Places { apps: vec![apps], ..computer(Os::Mac, home) }
}

#[test]
fn the_chatgpt_app_is_told_through_codexs_own_toml_with_everything_else_left_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = with_chatgpt(home);
    let file = home.join(".codex").join("config.toml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let before = "# my settings\nmodel = \"gpt-5\"\n\n[mcp_servers.bios]\ncommand = \"/old/bios-cli\"\nargs = [\"mcp\", \"/old/project\"]\n\n[mcp_servers.web]\ncommand = \"npx\"\nargs = [\"-y\", \"web\"]\n";
    std::fs::write(&file, before).unwrap();

    let connection = run(places.clone(), false);
    assert_eq!(status(&connection, "ChatGPT app"), Status::Connected);
    assert_eq!(status(&connection, "Codex"), Status::NotFound, "the app is told whether or not the command line is here");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.starts_with("# my settings\nmodel = \"gpt-5\"\n"), "{after}");
    assert!(after.contains("[mcp_servers.web]\ncommand = \"npx\"\nargs = [\"-y\", \"web\"]"), "{after}");
    assert!(after.contains(&format!("[mcp_servers.bios]\ncommand = {}\nargs = [\"mcp\"]", toml_str(&connection.cli))), "{after}");
    assert!(!after.contains("/old/bios-cli"), "{after}");
    assert!(after.find("[mcp_servers.bios]").unwrap() < after.find("[mcp_servers.web]").unwrap(), "bios stays where it was: {after}");
    assert_eq!(std::fs::read_to_string(home.join(".codex").join("config.toml.before-bios")).unwrap(), before);
    assert!(connection.next.contains(&"ChatGPT app: quit it and open it again.".to_string()), "{:?}", connection.next);

    // Again writes nothing: `codex mcp add` leaves the very same entry.
    std::fs::remove_file(home.join(".codex").join("config.toml.before-bios")).unwrap();
    let again = run(places, false);
    assert_eq!(status(&again, "ChatGPT app"), Status::Connected);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), after);
    assert!(!home.join(".codex").join("config.toml.before-bios").exists());
}

#[test]
fn the_chatgpt_app_without_codex_has_its_config_toml_made() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let connection = run(with_chatgpt(home), false);
    assert_eq!(status(&connection, "ChatGPT app"), Status::Connected);
    let written = std::fs::read_to_string(home.join(".codex").join("config.toml")).unwrap();
    assert_eq!(written, format!("[mcp_servers.bios]\ncommand = {}\nargs = [\"mcp\"]\n", toml_str(&connection.cli)));
}

#[test]
fn a_settings_file_that_is_not_valid_toml_is_refused_and_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    for broken in ["[mcp_servers\ncommand = 1\n", "mcp_servers = 3\n", "= 1\n", "model = \"a\"\nmodel = \"b\"\n"] {
        std::fs::write(&file, broken).unwrap();
        let why = connect::put_toml_server(&file, Path::new("/x/bios-cli")).unwrap_err();
        assert!(why.contains("TOML"), "{broken:?}: {why}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken, "left exactly as it was");
        assert!(!dir.path().join("config.toml.before-bios").exists());
    }
}

#[test]
fn a_toml_file_keeps_its_comments_and_an_mcp_servers_written_on_one_line_stays_on_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    std::fs::write(&file, "# mine\nmcp_servers = { web = { command = \"w\" } }\n").unwrap();
    assert_eq!(connect::put_toml_server(&file, Path::new("/new/bios-cli")).unwrap(), Put::Written);
    let after = std::fs::read_to_string(&file).unwrap();
    assert_eq!(after, "# mine\nmcp_servers = { web = { command = \"w\" } , bios = { command = \"/new/bios-cli\", args = [\"mcp\"] } }\n");
    assert_eq!(connect::put_toml_server(&file, Path::new("/new/bios-cli")).unwrap(), Put::Unchanged);
}

// --- Finding the agents ---

#[test]
fn a_command_line_is_found_on_the_path_or_where_its_installer_put_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let mut places = computer(Os::Mac, home);
    places.path = vec![home.join("bin")];
    std::fs::create_dir_all(home.join("bin")).unwrap();
    assert_eq!(places.find("claude"), None);

    // Claude Code's own installer, which a window opened from the Finder has not on its PATH.
    let claude = program(&home.join(".local").join("bin").join("claude"));
    assert_eq!(places.find("claude"), Some(claude));
    // npm's global folder; nvm's newest node before an older one.
    let codex = program(&home.join(".npm-global").join("bin").join("codex"));
    assert_eq!(places.find("codex"), Some(codex));
    program(&home.join(".nvm").join("versions").join("node").join("v9.11.2").join("bin").join("gemini"));
    let newest = program(&home.join(".nvm").join("versions").join("node").join("v20.1.0").join("bin").join("gemini"));
    assert_eq!(places.find("gemini"), Some(newest));
    // The PATH comes first.
    let on_path = program(&home.join("bin").join("claude"));
    assert_eq!(places.find("claude"), Some(on_path));
    // The system's own folders last.
    let system = home.join("opt-homebrew-bin");
    places.system = vec![system.clone()];
    let cursor_cli = program(&system.join("cursor-agent"));
    assert_eq!(places.find("cursor-agent"), Some(cursor_cli));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_run_is_not_an_agent() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut places = computer(Os::Mac, dir.path());
    places.path = vec![dir.path().join("bin")];
    std::fs::create_dir_all(dir.path().join("bin").join("codex")).unwrap();
    std::fs::write(dir.path().join("bin").join("claude"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(dir.path().join("bin").join("claude"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(places.find("claude"), None, "not executable");
    assert_eq!(places.find("codex"), None, "a folder");
}

#[test]
fn on_windows_an_npm_agent_is_a_cmd_in_appdata_and_claude_code_an_exe_in_the_home_folder() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Windows, home);
    let claude = program(&home.join(".local").join("bin").join("claude.exe"));
    let npm = home.join("AppData").join("Roaming").join("npm");
    // npm writes a shell script, a .cmd and a .ps1; only the .cmd can be run from here.
    program(&npm.join("codex"));
    program(&npm.join("codex.ps1"));
    let codex = program(&npm.join("codex.cmd"));
    assert_eq!(places.find("claude"), Some(claude));
    assert_eq!(places.find("codex"), Some(codex));
    assert_eq!(places.find("gemini"), None);
}

#[test]
fn a_dry_run_says_what_is_there_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Mac, home);
    program(&home.join(".local").join("bin").join("claude"));
    let claude_app = home.join("Library").join("Application Support").join("Claude");
    std::fs::create_dir_all(&claude_app).unwrap();
    let connection = run(places, true);
    assert!(connection.dry_run);
    let found: Vec<(&str, Status)> = connection.agents.iter().map(|a| (a.agent.as_str(), a.status)).collect();
    assert_eq!(
        found,
        [
            ("Claude Code", Status::Found),
            ("Claude app", Status::Found),
            ("Codex", Status::NotFound),
            ("ChatGPT app", Status::NotFound),
            ("Gemini CLI", Status::NotFound),
            ("Grok Build", Status::NotFound),
            ("Cursor", Status::NotFound),
            ("Windsurf", Status::NotFound),
            ("Zed", Status::NotFound),
            ("Cline", Status::NotFound),
            ("opencode", Status::NotFound),
            ("Goose", Status::NotFound),
            ("Continue", Status::NotFound)
        ]
    );
    assert!(!claude_app.join("claude_desktop_config.json").exists());
    assert_eq!(connection.said, "On this computer: Claude Code and the Claude app. Connecting adds Bios to each, pointing it at this copy.");
    assert!(connection.next.is_empty());
}

#[test]
fn with_no_agent_it_says_how_to_connect_one_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let connection = run(computer(Os::Mac, dir.path()), false);
    assert!(connection.agents.iter().all(|a| a.status == Status::NotFound));
    let cli = &connection.cli;
    assert_eq!(connection.connect_line, format!("claude mcp add --scope user bios -- \"{cli}\" mcp"));
    assert!(connection.said.starts_with("No agent was found on this computer to connect."), "{}", connection.said);
    assert!(connection.said.contains(&connection.connect_line));
    let json: Value = serde_json::from_str(&connection.server_json).unwrap();
    assert_eq!(json, json!({ "mcpServers": { "bios": { "command": cli, "args": ["mcp"] } } }));
    let codex = connection.agents.iter().find(|a| a.agent == "Codex").unwrap();
    assert_eq!(codex.manual, format!("codex mcp add bios -- \"{cli}\" mcp"));
    let gemini = connection.agents.iter().find(|a| a.agent == "Gemini CLI").unwrap();
    assert_eq!(gemini.manual, format!("gemini mcp add --scope user bios \"{cli}\" mcp"));
    let grok = connection.agents.iter().find(|a| a.agent == "Grok Build").unwrap();
    assert_eq!(grok.manual, format!("grok mcp add bios -- \"{cli}\" mcp"));
    let opencode = connection.agents.iter().find(|a| a.agent == "opencode").unwrap();
    assert_eq!(opencode.manual, format!("\"bios\": {{\"type\":\"local\",\"command\":[{},\"mcp\"],\"enabled\":true}}", json!(cli)));
    assert_eq!(opencode.add_to.as_deref(), Some("~/.config/opencode/opencode.json"), "where it would be");
    let chatgpt = connection.agents.iter().find(|a| a.agent == "ChatGPT app").unwrap();
    assert_eq!(chatgpt.manual, format!("[mcp_servers.bios]\ncommand = {}\nargs = [\"mcp\"]", toml_str(cli)));
    assert_eq!(chatgpt.add_to.as_deref(), Some("~/.codex/config.toml"));
    let app = connection.agents.iter().find(|a| a.agent == "Claude app").unwrap();
    assert_eq!(app.add_to.as_deref(), Some("~/Library/Application Support/Claude/claude_desktop_config.json"), "where it would be");
    assert_eq!(app.manual, format!("\"bios\": {{\"command\":{},\"args\":[\"mcp\"]}}", json!(cli)));
}

#[test]
fn without_a_bios_cli_beside_it_there_is_nothing_to_connect_to() {
    let dir = tempfile::tempdir().unwrap();
    let places = Places { cli: None, ..computer(Os::Mac, dir.path()) };
    let why = Session::for_app(person()).unwrap().with_places(places).execute("connect_agents", &json!({})).unwrap_err();
    assert!(why.0.contains("no bios-cli beside this copy of Bios"), "{why}");

    let translocated = Places {
        cli: Some(PathBuf::from("/private/var/folders/x/T/AppTranslocation/1234/d/Bios.app/Contents/MacOS/bios-cli")),
        ..Places::empty(Os::Mac)
    };
    let why = Session::for_app(person()).unwrap().with_places(translocated).execute("connect_agents", &json!({})).unwrap_err();
    assert!(why.0.contains("Move Bios to Applications"), "{why}");
}

// --- The program's own name ---

#[test]
fn bios_cli_is_bios_cli_exe_on_windows() {
    assert_eq!(Os::Windows.program("bios-cli"), "bios-cli.exe");
    assert_eq!(Os::Mac.program("bios-cli"), "bios-cli");
    assert_eq!(Os::here().program("bios-cli"), format!("bios-cli{}", std::env::consts::EXE_SUFFIX));

    // The window finds the one that ships beside it, by the name it has on that system.
    let dir = tempfile::tempdir().unwrap();
    let window = program(&dir.path().join("bios.exe"));
    assert_eq!(connect::cli_beside(&window, Os::Windows), None, "not there yet");
    let cli = program(&dir.path().join("bios-cli.exe"));
    program(&dir.path().join("bios-cli"));
    assert_eq!(connect::cli_beside(&window, Os::Windows), Some(cli.clone()));
    // bios-cli is its own.
    assert_eq!(connect::cli_beside(&cli, Os::Windows), Some(cli));
    let mac_window = program(&dir.path().join("bios"));
    assert_eq!(connect::cli_beside(&mac_window, Os::Mac), Some(dir.path().join("bios-cli")));
}

// --- The command lines, run ---

/// A pretend agent command line that writes each call's words to `<name>.calls`, one per line,
/// and fails `add` with a message when `fails` says so.
#[cfg(unix)]
fn pretend(dir: &Path, name: &str, fails: Option<&str>) -> PathBuf {
    let calls = dir.join(format!("{name}.calls"));
    let fail = fails.map_or_else(String::new, |why| format!("if [ \"$2\" = add ]; then echo 'Usage: …' ; echo '{why}' >&2; exit 1; fi\n"));
    let script = format!("#!/bin/sh\nprintf '%s|' \"$@\" >> '{}'\necho >> '{}'\n{fail}exit 0\n", calls.display(), calls.display());
    let path = dir.join("bin").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, script).unwrap();
    executable(&path);
    calls
}

#[cfg(unix)]
#[test]
fn each_command_line_is_told_to_forget_bios_and_add_this_copy() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let mut places = computer(Os::Mac, home);
    places.path = vec![home.join("bin")];
    let claude = pretend(home, "claude", None);
    let codex = pretend(home, "codex", None);
    let grok = pretend(home, "grok", None);
    let gemini = pretend(home, "gemini", Some("Error: settings.json is read-only"));
    let connection = run(places, false);
    let cli = &connection.cli;
    let calls = |file: &Path| std::fs::read_to_string(file).unwrap();
    assert_eq!(calls(&claude), format!("mcp|remove|--scope|user|bios|\nmcp|add|--scope|user|bios|--|{cli}|mcp|\n"));
    assert_eq!(calls(&codex), format!("mcp|remove|bios|\nmcp|add|bios|--|{cli}|mcp|\n"));
    assert_eq!(calls(&grok), format!("mcp|remove|bios|\nmcp|add|bios|--|{cli}|mcp|\n"));
    assert_eq!(calls(&gemini), format!("mcp|remove|--scope|user|bios|\nmcp|add|--scope|user|bios|{cli}|mcp|\n"));
    assert_eq!(status(&connection, "Claude Code"), Status::Connected);
    assert_eq!(status(&connection, "Codex"), Status::Connected);
    assert_eq!(status(&connection, "Grok Build"), Status::Connected);
    let failed = connection.agents.iter().find(|a| a.agent == "Gemini CLI").unwrap();
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(failed.why.as_deref(), Some("it said: Error: settings.json is read-only"));
    assert_eq!(
        connection.next,
        ["Claude Code: type /mcp and reconnect \"bios\".", "Codex: start a new session, or restart the app.", "Grok Build: start a new session."]
    );
    assert!(connection.said.starts_with("Connected to Claude Code, Codex and Grok Build as \"bios\"."), "{}", connection.said);
}

#[cfg(unix)]
#[test]
fn a_command_line_that_does_not_finish_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let mut places = computer(Os::Mac, home);
    places.path = vec![home.join("bin")];
    places.wait = std::time::Duration::from_millis(300);
    let path = home.join("bin").join("codex");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
    executable(&path);
    let started = std::time::Instant::now();
    let connection = run(places, false);
    assert!(started.elapsed() < std::time::Duration::from_secs(10), "it was stopped, twice over: {:?}", started.elapsed());
    let codex = connection.agents.iter().find(|a| a.agent == "Codex").unwrap();
    assert_eq!(codex.status, Status::Failed);
    assert!(codex.why.as_deref().unwrap().contains("did not finish"), "{:?}", codex.why);
}

#[cfg(unix)]
#[test]
fn a_command_line_is_run_with_what_sits_beside_it_on_its_path() {
    // npm's `claude` is `#!/usr/bin/env node`: it needs the node beside it, which a window opened
    // from the Finder does not have on its PATH.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = computer(Os::Mac, home);
    let bin = home.join(".npm-global").join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let marker = home.join("helper-ran");
    std::fs::write(bin.join("helper"), format!("#!/bin/sh\necho ran > '{}'\n", marker.display())).unwrap();
    executable(&bin.join("helper"));
    std::fs::write(bin.join("claude"), "#!/bin/sh\nhelper\n").unwrap();
    executable(&bin.join("claude"));
    let connection = run(places, false);
    assert_eq!(status(&connection, "Claude Code"), Status::Connected);
    assert!(marker.exists());
}
