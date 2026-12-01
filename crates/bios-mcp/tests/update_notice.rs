//! An agent is told, without asking, when a newer Bios is out: on connecting, and in the answers
//! it starts a conversation with. Asked to "update Bios", an agent went looking for something
//! else to update; told at the start, it says so to the person and offers `update_bios`.
//!
//! The releases here are a stand-in set for this test program, so nothing reaches GitHub.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bios_engine::update::{Check, Installed, Updater};
use bios_mcp::BiosTools;
use bios_project::Project;
use serde_json::{Value, json};

/// Whether the stand-in has a newer version out.
static NEWER: AtomicBool = AtomicBool::new(true);

struct Releases;

impl Updater for Releases {
    fn check(&self) -> Result<Check, String> {
        let newer = NEWER.load(Ordering::SeqCst);
        Ok(Check {
            current: "0.1.8".into(),
            latest: Some(if newer { "0.1.9" } else { "0.1.8" }.into()),
            newer,
            notes: "Faster rows.".into(),
            page: "https://github.com/maxwraae/bios-native/releases/tag/v0.1.9".into(),
            cannot_install: None,
        })
    }

    fn install(&self) -> Result<Installed, String> {
        Ok(Installed { from: "0.1.8".into(), to: "0.1.9".into(), location: "/Applications/Bios.app".into(), relaunch: "No window was open.".into() })
    }
}

/// One connection: `initialize`, then `calls` as tools/call,
/// giving back the instructions and each call's answer.
fn connect(tools: BiosTools, calls: &[(&str, Value)]) -> (String, Vec<Value>) {
    let mut lines = vec![
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ];
    for (i, (name, arguments)) in calls.iter().enumerate() {
        lines.push(json!({"jsonrpc": "2.0", "id": i + 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}}));
    }
    let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let mut output = Vec::new();
    bios_mcp::serve(tools, std::io::Cursor::new(input), &mut output).unwrap();
    let replies: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let instructions = replies[0]["result"]["instructions"].as_str().unwrap().to_string();
    let answers = replies[1..]
        .iter()
        .map(|r| {
            assert_ne!(r["result"]["isError"], json!(true), "{}", r["result"]["content"][0]["text"]);
            serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
        })
        .collect();
    (instructions, answers)
}

#[test]
fn an_agent_hears_of_a_newer_bios_on_connecting_and_when_it_starts_and_not_once_it_is_installed() {
    bios_engine::update::set_updater(Arc::new(Releases));
    let home = tempfile::tempdir().unwrap();
    Project::create(&home.path().join("Lab"), "Lab").unwrap();
    let checking = || BiosTools::for_agent_in_home(home.path()).checking_for_updates();

    // A newer version is out: the agent is told on connecting, and again in list_projects.
    NEWER.store(true, Ordering::SeqCst);
    let (instructions, answers) = connect(checking(), &[("list_projects", json!({}))]);
    assert!(instructions.contains("A newer Bios is out. Bios 0.1.9 is out; this is 0.1.8."), "{instructions}");
    assert!(instructions.contains("update_bios") && instructions.contains("once they agree"), "{instructions}");
    let told = answers[0]["bios_update"].as_str().unwrap_or_default();
    assert!(told.starts_with("Bios 0.1.9 is out; this is 0.1.8."), "{}", answers[0]);
    assert_eq!(answers[0]["projects"][0]["name"], "Lab", "the answer is still the answer");

    // Once update_bios has put it in place, this connection stops saying so.
    let (_, answers) = connect(checking(), &[("update_bios", json!({})), ("list_projects", json!({}))]);
    assert_eq!(answers[0]["updated"], true);
    assert!(answers[1].get("bios_update").is_none(), "{}", answers[1]);

    // Nothing newer: nothing is said, on connecting or after.
    NEWER.store(false, Ordering::SeqCst);
    let (instructions, answers) = connect(checking(), &[("list_projects", json!({}))]);
    assert!(!instructions.contains("A newer Bios is out"), "{instructions}");
    assert!(answers[0].get("bios_update").is_none(), "{}", answers[0]);

    // A connection that was not asked to check says nothing even when there is news.
    NEWER.store(true, Ordering::SeqCst);
    let (instructions, answers) = connect(BiosTools::for_agent_in_home(home.path()), &[("list_projects", json!({}))]);
    assert!(!instructions.contains("A newer Bios is out"), "{instructions}");
    assert!(answers[0].get("bios_update").is_none(), "{}", answers[0]);
}
