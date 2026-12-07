//! Bios on Windows replacing itself in the folder it was installed in.
//!
//! `install.ps1` puts Bios in a folder of its own (`%LOCALAPPDATA%\Programs\bios`, or wherever a
//! copy already was) holding `bios.exe` and `bios-cli.exe`, and an update puts the release zip's
//! files in place of those. Windows will not overwrite or delete a program while it runs, and both
//! may be running (the window, and an agent's `bios-cli mcp`), but it will rename one. So the zip
//! is unpacked into a folder inside the install folder (the same drive, so every move is a rename
//! and never a copy), each file about to be replaced is renamed aside, and the new one is renamed
//! into its place. When a step fails, the steps done are undone in reverse and the folder is as it
//! was. What was set aside is removed the next time Bios starts, once nothing runs from it
//! ([`clean_up`]).
//!
//! ```text
//! <install folder>/
//!   bios.exe, bios-cli.exe      the programs
//!   .update/
//!     lock                      held while an update or a clean-up works here
//!     staged-<id>/              the release's files, unpacked, until they are moved in
//!     old-<id>/                 the files they replaced, until nothing runs from them
//! ```
//!
//! Only the unpacking is Windows's own ([`unpack`]); the swap is plain renames, tested on every
//! system.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

/// The programs every installed Bios for Windows holds, at the root of its folder and of the
/// release's zip.
pub const PROGRAMS: [&str; 2] = ["bios.exe", "bios-cli.exe"];

/// The folder inside an install folder that an update works in.
pub const WORK: &str = ".update";

/// What installs Bios on a PC, for a copy that cannot update itself.
pub const INSTALL_LINE: &str = "irm https://raw.githubusercontent.com/maxwraae/bios-native/main/install.ps1 | iex";

/// The lock file in [`WORK`].
const LOCK: &str = "lock";

/// Left in a folder of set-aside files when one of them could not be put back, so that no
/// clean-up removes the only copy of a program.
const RECOVER: &str = "RECOVER.txt";

/// The most files and folders an update moves. The zip's own bounds are craft-update's; this one
/// keeps the walk of the unpacked folder finite whatever is in it.
const MAX_ENTRIES: usize = 10_000;

/// The install folder `exe` runs from, or why it is not one.
pub fn install_folder_of(exe: &Path) -> Result<PathBuf, String> {
    let folder = exe.parent().filter(|f| !f.as_os_str().is_empty()).ok_or_else(|| format!("could not tell which folder {} is in", exe.display()))?;
    // `cargo build` puts the two programs side by side too, in a folder with cargo's lock in it.
    if folder.join(".cargo-lock").exists() {
        return Err(format!("this copy runs from {}, a folder cargo builds into, rather than from an installed Bios", folder.display()));
    }
    // A copy that went on running after an update replaced it runs from where it was set aside.
    // Installing "there" would put the new version where nothing opens it.
    if folder.parent().and_then(Path::file_name).is_some_and(|n| n == WORK) {
        return Err("this copy was already replaced by a newer Bios; close it and open Bios again (an agent: reconnect Bios's MCP server)".into());
    }
    if PROGRAMS.iter().all(|p| folder.join(p).is_file()) {
        Ok(folder.to_path_buf())
    } else {
        Err(format!(
            "this copy runs from {}, which is not an installed Bios (a folder holding bios.exe and bios-cli.exe, as install.ps1 makes it). \
             Install Bios by running this in PowerShell:\n\n    {INSTALL_LINE}",
            folder.display()
        ))
    }
}

/// One update of an install folder. It holds the folder's lock until it is dropped, so a second
/// update or a clean-up never works there at the same time.
pub struct Swap {
    folder: PathBuf,
    /// [`WORK`] and this update's name in it, for [`unpack`]'s scratch folder.
    #[cfg_attr(not(windows), allow(dead_code))]
    work: PathBuf,
    #[cfg_attr(not(windows), allow(dead_code))]
    id: String,
    staged: PathBuf,
    aside: PathBuf,
    _lock: File,
}

/// One step of a swap, kept so that it can be undone.
enum Step {
    /// A folder the update made in the install folder.
    Made(PathBuf),
    /// An installed file renamed aside.
    SetAside(PathBuf),
    /// A new file renamed into its place.
    MovedIn(PathBuf),
}

impl Swap {
    /// Starts an update of the install folder `folder`. Refused while another is under way.
    pub fn begin(folder: &Path) -> Result<Swap, String> {
        let work = folder.join(WORK);
        fs::create_dir_all(&work).map_err(|e| format!("could not make {} ({e})", work.display()))?;
        let lock = lock(&work)?.ok_or("another update of Bios is already being installed here")?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let id = format!("{}-{stamp}", std::process::id());
        let staged = work.join(format!("staged-{id}"));
        fs::create_dir(&staged).map_err(|e| format!("could not make {} ({e})", staged.display()))?;
        Ok(Swap { folder: folder.to_path_buf(), aside: work.join(format!("old-{id}")), staged, work, id, _lock: lock })
    }

    /// Where the new files are unpacked, laid out as they go in the install folder.
    pub fn staged(&self) -> &Path {
        &self.staged
    }

    /// Moves every file in [`Self::staged`] into the install folder, in place of the file at the
    /// same path there, which is set aside. Files of the install folder the update does not hold
    /// are left alone. Either every file is in place or, when one cannot be, none is.
    pub fn put_in_place(&self) -> Result<(), String> {
        for program in PROGRAMS {
            if !self.staged.join(program).is_file() {
                return Err(format!("the update does not hold {program}, so nothing was replaced"));
            }
        }
        let files = files_under(&self.staged)?;
        // A folder where a file goes would stop the swap half way; it stops it before it starts.
        for relative in &files {
            // The update's own folder, lock and all, is never written over by what it installs.
            if relative.starts_with(WORK) {
                return Err(format!("the update holds {}, where updates do their work, so nothing was replaced", relative.display()));
            }
            let target = self.folder.join(relative);
            if fs::symlink_metadata(&target).is_ok_and(|m| !m.is_file()) {
                return Err(format!("{} is in the way of the update, so nothing was replaced", target.display()));
            }
        }
        let mut done = Vec::new();
        let Err(error) = files.iter().try_for_each(|relative| self.move_in(relative, &mut done)) else {
            return Ok(());
        };
        match self.undo(done) {
            Ok(()) => Err(format!("{error}; nothing was replaced")),
            Err(lost) => {
                let _ = fs::write(
                    self.aside.join(RECOVER),
                    "An update of Bios could not put these files back. Move them into the folder above .update.\n",
                );
                Err(format!("{error}; {lost} could not be put back, and the previous files are in {}", self.aside.display()))
            }
        }
    }

    fn move_in(&self, relative: &Path, done: &mut Vec<Step>) -> Result<(), String> {
        let target = self.folder.join(relative);
        if let Some(parent) = target.parent() {
            make_folders(parent, done)?;
        }
        if target.is_file() {
            let aside = self.aside.join(relative);
            if let Some(parent) = aside.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("could not make {} ({e})", parent.display()))?;
            }
            fs::rename(&target, &aside).map_err(|e| format!("could not move {} aside ({e})", target.display()))?;
            done.push(Step::SetAside(relative.to_path_buf()));
        }
        fs::rename(self.staged.join(relative), &target).map_err(|e| format!("could not put {} in place ({e})", target.display()))?;
        done.push(Step::MovedIn(relative.to_path_buf()));
        Ok(())
    }

    /// Undoes `done`, latest first. Says which file could not be put back, when one could not.
    fn undo(&self, done: Vec<Step>) -> Result<(), String> {
        let mut lost = None;
        for step in done.into_iter().rev() {
            match step {
                // Should this fail, putting the old file back below still replaces the new one.
                Step::MovedIn(relative) => {
                    let _ = fs::rename(self.folder.join(&relative), self.staged.join(&relative));
                }
                Step::SetAside(relative) => {
                    let target = self.folder.join(&relative);
                    if let Err(e) = fs::rename(self.aside.join(&relative), &target) {
                        lost.get_or_insert_with(|| format!("{} ({e})", target.display()));
                    }
                }
                Step::Made(folder) => {
                    let _ = fs::remove_dir(folder);
                }
            }
        }
        lost.map_or(Ok(()), Err)
    }
}

impl Drop for Swap {
    /// What is left of the staged folder is empty folders, or the release's files when the update
    /// was undone. The set-aside files go too, except a program still running, which stays for a
    /// later start, and files that could not be put back, which stay for the person.
    fn drop(&mut self) {
        remove_all(&self.staged);
        if !self.aside.join(RECOVER).exists() {
            remove_all(&self.aside);
        }
    }
}

/// Unpacks the release's zip into the update's staged folder, with craft-update's checks on every
/// entry: bounded count and size, no path that leaves the folder, no links. A zip whose files all
/// sit in one folder is unpacked from inside it.
#[cfg(windows)]
pub fn unpack(zip: &Path, swap: &Swap) -> Result<(), String> {
    let scratch = swap.work.join(format!("unpack-{}", swap.id));
    // Nothing is asked of each file: craft-update's own check is for a signature Bios does not
    // have (see the crate's notes), and the zip already matched the published checksum.
    craft_update::portable::unpack_over(zip, &scratch, &swap.staged, std::ffi::OsStr::new(PROGRAMS[0]), &|_| Ok(()))
}

/// Removes what earlier updates of the install folder `folder` set aside, now that nothing runs
/// from it, and whatever an update that was cut short left behind. A program still running stays
/// for a later start, and nothing is touched while an update is at work. It never fails: it is
/// tidying.
pub fn clean_up(folder: &Path) {
    let work = folder.join(WORK);
    if !work.is_dir() {
        return;
    }
    let Ok(Some(_lock)) = lock(&work) else { return };
    let Ok(entries) = fs::read_dir(&work) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() != LOCK && !path.join(RECOVER).exists() {
            remove_all(&path);
        }
    }
}

/// Takes the lock in the update folder `work`, or `None` when another process holds it. The
/// system lets it go when the process ends, however it ends.
fn lock(work: &Path) -> Result<Option<File>, String> {
    let path = work.join(LOCK);
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("could not open {} ({e})", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(format!("could not lock {} ({e})", path.display())),
    }
}

/// Makes `folder` and the folders above it that are missing, outermost first, and writes each
/// down in `done`.
fn make_folders(folder: &Path, done: &mut Vec<Step>) -> Result<(), String> {
    let missing: Vec<&Path> = folder.ancestors().take_while(|a| !a.exists()).collect();
    for folder in missing.into_iter().rev() {
        fs::create_dir(folder).map_err(|e| format!("could not make {} ({e})", folder.display()))?;
        done.push(Step::Made(folder.to_path_buf()));
    }
    Ok(())
}

/// Every file under `root`, relative to it, sorted. Anything but files and folders is refused.
fn files_under(root: &Path) -> Result<Vec<PathBuf>, String> {
    let (mut files, mut pending, mut seen) = (Vec::new(), vec![PathBuf::new()], 0usize);
    while let Some(relative) = pending.pop() {
        let folder = root.join(&relative);
        let entries = fs::read_dir(&folder).map_err(|e| format!("could not read {} ({e})", folder.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("could not read {} ({e})", folder.display()))?;
            let kind = entry.file_type().map_err(|e| format!("could not read {} ({e})", entry.path().display()))?;
            let path = relative.join(entry.file_name());
            seen += 1;
            if seen > MAX_ENTRIES {
                return Err("the update holds too many files".into());
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                files.push(path);
            } else {
                return Err(format!("the update holds {}, which is not a file", path.display()));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Removes `path` and everything under it that can be removed. A file in use stays, with the
/// folders above it; everything else goes.
fn remove_all(path: &Path) {
    let (mut folders, mut pending) = (Vec::new(), vec![path.to_path_buf()]);
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            let _ = fs::remove_file(&folder);
            continue;
        };
        folders.push(folder);
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    for folder in folders.into_iter().rev() {
        let _ = fs::remove_dir(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An installed Bios: the two programs, each saying it is the old one, and a file of the
    /// person's beside them.
    fn installed(dir: &Path) -> PathBuf {
        let folder = dir.join("Programs").join("bios");
        fs::create_dir_all(&folder).unwrap();
        for program in PROGRAMS {
            fs::write(folder.join(program), format!("old {program}")).unwrap();
        }
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        folder
    }

    fn stage(swap: &Swap, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = swap.staged().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn text(folder: &Path, name: &str) -> String {
        fs::read_to_string(folder.join(name)).unwrap()
    }

    /// What is in a folder, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    fn untouched(folder: &Path) {
        for program in PROGRAMS {
            assert_eq!(text(folder, program), format!("old {program}"), "{program} is the old one still");
        }
        assert_eq!(text(folder, "notes.txt"), "mine");
    }

    #[test]
    fn an_installed_folder_is_found_from_its_program_and_a_build_folder_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        assert_eq!(install_folder_of(&folder.join("bios-cli.exe")).unwrap(), folder);

        fs::remove_file(folder.join("bios-cli.exe")).unwrap();
        let alone = install_folder_of(&folder.join("bios.exe")).unwrap_err();
        assert!(alone.contains("not an installed Bios") && alone.contains(INSTALL_LINE), "it says how to install Bios: {alone}");

        // `cargo build --release -p bios -p bios-cli` on a PC puts both programs side by side.
        let built = dir.path().join("target").join("release");
        fs::create_dir_all(&built).unwrap();
        for program in PROGRAMS {
            fs::write(built.join(program), "").unwrap();
        }
        fs::write(built.join(".cargo-lock"), "").unwrap();
        assert!(install_folder_of(&built.join("bios.exe")).unwrap_err().contains("a folder cargo builds into"));

        // A copy left running after an update runs from where it was set aside.
        let aside = dir.path().join("bios").join(WORK).join("old-1-1");
        fs::create_dir_all(&aside).unwrap();
        for program in PROGRAMS {
            fs::write(aside.join(program), "").unwrap();
        }
        assert!(install_folder_of(&aside.join("bios-cli.exe")).unwrap_err().contains("already replaced"));
    }

    #[test]
    fn the_new_files_take_the_old_ones_places_and_the_persons_files_stay() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        let swap = Swap::begin(&folder).unwrap();
        stage(&swap, &[("bios.exe", "new bios.exe"), ("bios-cli.exe", "new bios-cli.exe"), ("lib/extra.dll", "new extra")]);
        swap.put_in_place().unwrap();

        assert_eq!(text(&folder, "bios.exe"), "new bios.exe");
        assert_eq!(text(&folder, "bios-cli.exe"), "new bios-cli.exe");
        assert_eq!(text(&folder, "lib/extra.dll"), "new extra");
        assert_eq!(text(&folder, "notes.txt"), "mine", "a file the update does not hold is left alone");
        // Until the swap ends, the old programs are kept aside: on Windows, one still running.
        assert_eq!(text(&swap.aside, "bios.exe"), "old bios.exe");

        drop(swap);
        assert_eq!(names(&folder.join(WORK)), [LOCK], "nothing is left behind once nothing runs from it");
        assert_eq!(names(&folder), [WORK, "bios-cli.exe", "bios.exe", "lib", "notes.txt"]);
    }

    #[test]
    fn an_update_that_fails_half_way_leaves_the_folder_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        // A file where the update needs a folder: a new folder is made and both programs are
        // moved before it is reached.
        fs::write(folder.join("lib"), "a file").unwrap();
        let swap = Swap::begin(&folder).unwrap();
        stage(&swap, &[("a/new.dll", "new"), ("bios.exe", "new"), ("bios-cli.exe", "new"), ("lib/extra.dll", "new"), ("more/x.dll", "new")]);

        let said = swap.put_in_place().unwrap_err();
        assert!(said.contains("could not put") && said.contains("nothing was replaced"), "{said}");
        untouched(&folder);
        assert_eq!(text(&folder, "lib"), "a file");
        drop(swap);
        assert_eq!(names(&folder), [WORK, "bios-cli.exe", "bios.exe", "lib", "notes.txt"]);
        assert_eq!(names(&folder.join(WORK)), [LOCK]);
    }

    #[test]
    fn an_update_without_both_programs_or_with_a_folder_in_the_way_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());

        let swap = Swap::begin(&folder).unwrap();
        stage(&swap, &[("bios.exe", "new")]);
        assert!(swap.put_in_place().unwrap_err().contains("does not hold bios-cli.exe"));
        drop(swap);
        untouched(&folder);

        fs::create_dir(folder.join("data")).unwrap();
        let swap = Swap::begin(&folder).unwrap();
        stage(&swap, &[("bios.exe", "new"), ("bios-cli.exe", "new"), ("data", "a file where a folder is")]);
        assert!(swap.put_in_place().unwrap_err().contains("in the way"));
        drop(swap);
        untouched(&folder);

        let swap = Swap::begin(&folder).unwrap();
        stage(&swap, &[("bios.exe", "new"), ("bios-cli.exe", "new"), (".update/lock", "taken")]);
        assert!(swap.put_in_place().unwrap_err().contains("where updates do their work"));
        drop(swap);
        untouched(&folder);
        assert_eq!(text(&folder.join(WORK), LOCK), "", "the lock is the update's own");
    }

    #[test]
    fn one_update_at_a_time_and_no_clean_up_while_one_is_at_work() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        // An earlier update whose old program was still running when it finished.
        let earlier = folder.join(WORK).join("old-1-1");
        fs::create_dir_all(&earlier).unwrap();
        fs::write(earlier.join("bios-cli.exe"), "older").unwrap();

        let swap = Swap::begin(&folder).unwrap();
        assert!(Swap::begin(&folder).err().unwrap().contains("already being installed"));
        clean_up(&folder);
        assert!(swap.staged().is_dir() && earlier.is_dir(), "a clean-up waits for the update at work");

        drop(swap);
        clean_up(&folder);
        assert_eq!(names(&folder.join(WORK)), [LOCK]);
        assert!(Swap::begin(&folder).is_ok(), "the next update can start");
    }

    #[test]
    fn files_that_could_not_be_put_back_are_kept_for_the_person() {
        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        let kept = folder.join(WORK).join("old-1-1");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("bios.exe"), "the only copy").unwrap();
        fs::write(kept.join(RECOVER), "").unwrap();
        clean_up(&folder);
        assert_eq!(text(&kept, "bios.exe"), "the only copy");
    }

    /// A program still running cannot be removed on Windows. Here a folder that cannot be written
    /// stands in for it: the clean-up removes everything else and leaves it for a later start.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_removed_yet_stays_and_the_rest_goes() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let folder = installed(dir.path());
        let work = folder.join(WORK);
        let running = work.join("old-1-1").join("held");
        fs::create_dir_all(&running).unwrap();
        fs::write(running.join("bios-cli.exe"), "running").unwrap();
        fs::write(work.join("old-1-1").join("bios.exe"), "ended").unwrap();
        fs::create_dir_all(work.join("staged-2-2")).unwrap();
        fs::set_permissions(&running, fs::Permissions::from_mode(0o555)).unwrap();

        clean_up(&folder);
        assert_eq!(names(&work), [LOCK, "old-1-1"]);
        assert_eq!(names(&work.join("old-1-1")), ["held"]);

        fs::set_permissions(&running, fs::Permissions::from_mode(0o755)).unwrap();
        clean_up(&folder);
        assert_eq!(names(&work), [LOCK]);
    }
}
