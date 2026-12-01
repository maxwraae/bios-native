//! A project's notes: `NOTES.md` at the top of its folder. What the project is for, what was
//! decided and why, and what is under way, written by the people and agents who work on it, so
//! whoever comes next starts from where things stand rather than from nothing. It is plain
//! Markdown beside the plasmids, so the person reads and edits it in any editor and it travels
//! with the folder.
//!
//! Bios only ever adds an entry at the end, under a heading saying when and who, and never
//! rewrites what is there, so the file is its own history. A person may edit it by hand: Bios
//! reads whatever it finds.

use std::fs;
use std::io::ErrorKind;

use crate::project::{Error, Project, io};

/// The notes' file, at the project's root.
pub const NOTES_FILE: &str = "NOTES.md";

/// The most a notes file may hold. A note that would take it past this is refused, and a file
/// already larger is not read, rather than either growing or being read without bound.
pub const MOST_NOTES: usize = 1024 * 1024;

/// How much of the newest notes rides along with an answer about something else, such as the
/// project now open: enough for the last several entries, not so much that it buries the answer.
pub const SHOWN: usize = 6000;

/// How a notes file Bios starts begins.
const HEAD: &str = "# Notes\n\nWhat this project is for, what was decided and why, and what is under way, kept by the people and agents who work on it. Newest at the bottom.\n";

impl Project {
    /// The project's notes as they stand, or `None` when it has none. Reading writes nothing.
    pub fn notes(&self) -> Result<Option<String>, Error> {
        let path = self.root().join(NOTES_FILE);
        let _lock = self.read_lock()?;
        match fs::metadata(&path) {
            Ok(meta) if meta.len() > MOST_NOTES as u64 => {
                return Err(Error::Unreadable { path, reason: format!("it is larger than {} KB, the most notes Bios reads", MOST_NOTES / 1024) });
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(&path, e)),
        }
        fs::read_to_string(&path).map(Some).map_err(|e| io(&path, e))
    }

    /// Adds `text` at the end of the notes under `heading` (when, and who), starting the file
    /// when the project has none, and gives back the notes as they now stand. The rest of the
    /// file is left exactly as it was found.
    pub fn add_note(&self, heading: &str, text: &str) -> Result<String, Error> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Unwritable("a note needs something in it".into()));
        }
        // A heading is one line, or it would start an entry of its own.
        let heading = heading.split_whitespace().collect::<Vec<_>>().join(" ");
        let path = self.root().join(NOTES_FILE);
        let _lock = self.lock()?;
        let mut notes = match fs::read_to_string(&path) {
            Ok(found) => found,
            Err(e) if e.kind() == ErrorKind::NotFound => HEAD.to_string(),
            Err(e) => return Err(io(&path, e)),
        };
        if !notes.ends_with('\n') {
            notes.push('\n');
        }
        notes.push_str(&format!("\n## {heading}\n\n{text}\n"));
        if notes.len() > MOST_NOTES {
            return Err(Error::Unwritable(format!(
                "{NOTES_FILE} would pass {} KB with this note; nothing was added. Shorten what is there first",
                MOST_NOTES / 1024
            )));
        }
        craft_atomic::atomic_write(&path, notes.as_bytes()).map_err(|e| io(&path, e))?;
        Ok(notes)
    }
}

/// The end of `notes` that fits in `most` bytes, cut where an entry starts so that none is shown
/// in part, or all of it when it fits. When even the newest entry is longer, its end is given.
pub fn latest(notes: &str, most: usize) -> &str {
    if notes.len() <= most {
        return notes;
    }
    let mut from = notes.len() - most;
    while !notes.is_char_boundary(from) {
        from += 1;
    }
    match notes[from..].find("\n## ") {
        Some(at) => &notes[from + at + 1..],
        None => &notes[from..],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_entries_are_whole_ones() {
        let notes = "# Notes\n\n## one\n\nfirst\n\n## two\n\nsecond\n";
        assert_eq!(latest(notes, 1000), notes);
        assert_eq!(latest(notes, 20), "## two\n\nsecond\n");
        // A single entry longer than the room is cut, at a character, not inside one.
        let long = format!("## é\n\n{}", "é".repeat(50));
        assert!(latest(&long, 11).chars().all(|c| c == 'é'));
    }
}
