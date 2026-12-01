//! A project's notes: `read_notes` and `add_note` through the engine, the file they keep
//! (`NOTES.md`, plain Markdown the person can edit), and the notes arriving with `what_is_open` so
//! an agent starts from where things stand without asking.

use bios_engine::Session;
use bios_project::recents;
use bios_project::window::{self, Front, ShownProject};
use bios_project::{Actor, Project, Who};
use serde_json::json;

fn agent() -> Who {
    Who { actor: Actor::Agent, source: "mcp".into(), session: None }
}

#[test]
fn a_note_is_added_under_when_and_who_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Lab"), "Lab").unwrap();
    let session = Session::open(project, agent());

    let none = session.execute("read_notes", &json!({})).unwrap();
    assert_eq!((none["has_notes"].clone(), none["notes"].clone()), (json!(false), json!("")));

    let added = session
        .execute("add_note", &json!({ "note": "Swapped exon 10 in by Q5. Used the 20-bp arm: the 15 had a hairpin.", "by": "Claude Code" }))
        .unwrap();
    assert_eq!(added["added"], true);
    let heading = added["heading"].as_str().unwrap();
    assert!(heading.ends_with(" · Claude Code via mcp"), "{heading}");
    session.execute("add_note", &json!({ "note": "Primers ordered." })).unwrap();

    let notes = session.execute("read_notes", &json!({})).unwrap()["notes"].as_str().unwrap().to_string();
    assert!(notes.starts_with("# Notes\n"), "{notes}");
    let first = notes.find("the 15 had a hairpin").unwrap();
    let second = notes.find("Primers ordered.").unwrap();
    assert!(first < second, "newest at the bottom");
    assert!(notes.contains(" · an agent via mcp\n\nPrimers ordered.\n"), "an agent that gives no name is still said to be one: {notes}");
    // It is a plain file at the top of the project, for the person as much as for agents.
    assert_eq!(std::fs::read_to_string(dir.path().join("Lab/NOTES.md")).unwrap(), notes);
}

#[test]
fn what_a_person_wrote_by_hand_is_kept_and_reading_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Plain folder");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("NOTES.md"), "My own words, no heading").unwrap();
    let session = Session::open(Project::open(&folder).unwrap(), agent());

    assert_eq!(session.execute("read_notes", &json!({})).unwrap()["notes"], "My own words, no heading");
    assert!(!folder.join("bios.json").exists() && !folder.join(".bios").exists(), "reading the notes made the folder nothing");

    session.execute("add_note", &json!({ "note": "Picked up where the person left off." })).unwrap();
    let notes = std::fs::read_to_string(folder.join("NOTES.md")).unwrap();
    assert!(notes.starts_with("My own words, no heading\n\n## "), "{notes}");
    assert!(notes.ends_with("Picked up where the person left off.\n"), "{notes}");
}

#[test]
fn an_empty_or_overlong_note_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::open(Project::create(&dir.path().join("Lab"), "Lab").unwrap(), agent());
    assert!(session.execute("add_note", &json!({ "note": "   " })).is_err());
    let long = session.execute("add_note", &json!({ "note": "x".repeat(4001) })).unwrap_err();
    assert!(long.0.contains("4000 characters"), "{long}");
    assert!(!dir.path().join("Lab/NOTES.md").exists());
}

#[test]
fn the_notes_of_the_project_on_screen_come_with_what_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let lab = dir.path().join("Lab");
    let session = Session::open(Project::create(&lab, "Lab").unwrap(), agent());
    session.execute("add_note", &json!({ "note": "Waiting on the R1 colony.", "by": "Claude Code" })).unwrap();

    let file = window::file_beside(&dir.path().join(recents::FILE));
    let front = Front { project: Some(ShownProject { path: lab.clone(), name: "Lab".into() }), place: "edit".into(), ..Front::default() };
    window::publish(&file, &front).unwrap();
    let open = Session::for_app(agent()).unwrap().with_window_file(file).execute("what_is_open", &json!({})).unwrap();
    assert!(open["project_notes"].as_str().unwrap_or_default().contains("Waiting on the R1 colony."), "{open}");
}
