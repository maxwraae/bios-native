//! The window's main screens, set up with sample data so they can be drawn without a window.
//!
//! `examples/snapshot.rs` draws each one offscreen and saves it to `target/snapshots/`, so a change
//! to the interface can be looked at without opening Bios. A screen is a whole [`App`] drawn by
//! the window's own drawing ([`App::paint`]), so a snapshot shows what the window would.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bios_ui::settings::Section;
use bios_ui::sidebar::Place;
use craft_dialogs::Answer;

use crate::{App, Menus, Then, install_style, menus, rows};

/// One of the window's screens, ready to draw.
pub struct Screen {
    /// What the picture is called: `<name>.png`.
    pub name: &'static str,
    /// What the screen shows, in a line.
    pub about: &'static str,
    /// Where the pointer rests, in points, for a screen that shows a hover.
    pub pointer: Option<egui::Pos2>,
    pub(crate) app: App,
}

impl Screen {
    /// One frame of the screen, in a `ui` that covers the window. The first frame only sets
    /// Bios's fonts, as the window's does, so draw a few before taking a picture.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        if !self.app.styled {
            install_style(ui.ctx());
            self.app.styled = true;
            ui.ctx().request_discard("fonts installed");
            return;
        }
        self.app.paint(ui, None);
    }

    /// Something on the screen is still being read away from the window (the projects page's
    /// cards), so a picture taken now would be missing it.
    pub fn loading(&self) -> bool {
        self.app.session.is_none() && self.app.loose.is_none() && self.app.page.loading()
    }
}

/// How each screen is reached from a project that has just been opened, given the sample files.
struct Setup {
    name: &'static str,
    about: &'static str,
    set: fn(&mut App, &[PathBuf]),
}

const SETUPS: &[Setup] = &[
    Setup { name: "projects", about: "The first screen: the projects opened lately, as cards.", set: |app, _| app.leave_project() },
    Setup { name: "edit", about: "A plasmid open in Edit: the sidebar's list, the tabs, the map and the sequence rows.", set: |_, _| {} },
    Setup {
        name: "edit-feature",
        about: "A feature selected: its card, and its bases picked out on the map and in the rows.",
        set: |app, _| select_feature(app),
    },
    Setup { name: "changes", about: "Edit with the Changes column open beside it.", set: |app, _| app.command(menus::TOGGLE_CHANGES) },
    Setup { name: "build", about: "Build, with a new build started on the open plasmid.", set: build_on_front },
    Setup { name: "verify", about: "The Verify place, waiting for sequencing.", set: |app, _| app.go_to_place(Place::Verify) },
    Setup { name: "settings", about: "Settings, open at Appearance.", set: |app, _| app.open_settings(Section::Appearance) },
    // Last: it moves the sample plasmids into folders, and every screen shares the one project.
    Setup {
        name: "sidebar",
        about: "Edit's sidebar with folders: a long name in a long-named folder, an empty folder, and loose plasmids.",
        set: |app, _| into_folders(app),
    },
    Setup {
        name: "builds",
        about: "Build's list with builds in it: the open one making three children whose names differ only at the end, and one that makes nothing yet.",
        set: builds_listed,
    },
    Setup {
        name: "verifications",
        about: "Verify's list with verifications in it: a long-named one with two maps and two alignments, its board open, and an empty one.",
        set: verifications_listed,
    },
    // These three find the folders the sidebar screen made.
    Setup {
        name: "sidebar-shut",
        about: "Edit's sidebar with two of its folders shut, each saying how many plasmids it holds.",
        set: |app, _| app.nav.arrive(vec!["AAV GFP constructs for the second round of cloning".into(), "Backbones".into()]),
    },
    Setup { name: "deleted", about: "Recently deleted chosen in Edit's sidebar, with nothing deleted yet.", set: |app, _| app.nav.toggle_deleted() },
    Setup {
        name: "sidebar-away",
        about: "Edit with the sidebar put away: the places beside the toggle in the head band.",
        set: |app, _| app.command(menus::TOGGLE_PANEL),
    },
    Setup {
        name: "search",
        about: "The sidebar's Search: the palette in its Search mode, \"lac\" typed, plasmids then features found.",
        set: |app, _| search_for(app, "lac"),
    },
    Setup { name: "hover", about: "Edit's sidebar with the pointer resting on a plasmid's row.", set: |_, _| {} },
    Setup { name: "new-menu", about: "The sidebar's New pressed: its menu of a plasmid, a folder or files.", set: |app, _| new_menu(app) },
];

/// The folder the sample project is made in, inside `dir`.
const PROJECT: &str = "Sample Lab";

/// Every main screen, each on its own copy of one sample project made in `dir` from the sequence
/// files `samples`. The first sample is the plasmid open in front; the rest fill the sidebar.
pub fn screens(dir: &Path, samples: &[PathBuf]) -> Result<Vec<Screen>, String> {
    let first = samples.first().ok_or("no sample sequence files were given")?;
    let root = dir.join(PROJECT);
    if root.exists() {
        return Err(format!("{} already exists; the sample project is made in an empty folder", root.display()));
    }
    let mut maker = App::new(None, Duration::ZERO);
    maker.answered(Then::NewProject, Answer::Paths(vec![root.clone()]));
    maker.answered(Then::Import, Answer::Paths(samples.to_vec()));
    checked(&maker, "making the sample project")?;
    let front = first.file_stem().and_then(|s| s.to_str()).ok_or_else(|| format!("{} has no name", first.display()))?;
    SETUPS
        .iter()
        .map(|setup| {
            let mut app = App::new(None, Duration::ZERO);
            // On a Mac the menus are in the system's bar, which a picture of the window leaves out.
            if cfg!(target_os = "macos") {
                app.menus = Menus::Elsewhere;
            }
            app.open_path(&root);
            let id = app.listing.iter().find(|l| l.name == front).map(|l| l.id.clone()).ok_or_else(|| format!("{front} was not imported"))?;
            app.open_construct(&id);
            (setup.set)(&mut app, samples);
            checked(&app, setup.name)?;
            Ok(Screen { name: setup.name, about: setup.about, pointer: pointer(setup.name), app })
        })
        .collect()
}

/// The app has nothing to complain about.
fn checked(app: &App, doing: &str) -> Result<(), String> {
    match &app.problem {
        Some(problem) => Err(format!("{doing}: {problem}")),
        None => Ok(()),
    }
}

/// The open plasmid's first coding feature selected, as clicking its bar would.
fn select_feature(app: &mut App) {
    let hit = app
        .opened
        .as_ref()
        .and_then(|o| o.construct.features.iter().enumerate().find(|(_, f)| f.kind.eq_ignore_ascii_case("cds")).map(|(i, f)| (i, f.start, f.end)));
    if let Some((feature, start, end)) = hit {
        app.gesture(rows::Gesture::Span { feature, start, end }, 0.0);
        app.ed.cursor.moved = None;
        app.ed.cursor.reveal = Some(start);
    }
}

/// The sample plasmids sorted into folders, so the sidebar shows its sections: one folder with a
/// name too long for the column holding a plasmid whose name is too long as well, one with a
/// plasmid in it, and one with nothing in it. The open plasmid stays loose.
fn into_folders(app: &mut App) {
    const LONG: &str = "AAV GFP constructs for the second round of cloning";
    for folder in [LONG, "Backbones", "Empty for now"] {
        app.run("create_folder", serde_json::json!({ "folder": folder }));
    }
    let named = |app: &App, name: &str| app.listing.iter().find(|l| l.name == name).map(|l| l.id.clone());
    if let Some(id) = named(app, "pGFP_demo") {
        app.run("move_plasmid", serde_json::json!({ "plasmid": id.as_str(), "folder": LONG }));
        app.run("rename_plasmid", serde_json::json!({ "plasmid": id.as_str(), "new_name": "pAAV-hSYN-GFP-TPI-CAG-mScarlet-WPRE-bGH" }));
    }
    if let Some(id) = named(app, "pMINI") {
        app.run("move_plasmid", serde_json::json!({ "plasmid": id.as_str(), "folder": "Backbones" }));
    }
}

/// Two builds in Build's list. The open one, on the open plasmid, has three lines in its table,
/// so it makes three children whose names are the same until their last few characters, one of
/// them too long for the column; the other, on a second plasmid, makes nothing yet.
fn builds_listed(app: &mut App, _: &[PathBuf]) {
    let front = app.opened.as_ref().map(|o| o.id.clone());
    if let Some(other) = app.listing.iter().find(|l| Some(&l.id) != front.as_ref()).map(|l| l.id.clone()) {
        app.start_build_on(&other);
    }
    build_on_front_of(app, front.as_ref());
    let Some(job) = app.build.job_open().map(str::to_string) else {
        return;
    };
    for (name, bases) in [
        ("GFP-e1-into-pUC19", "ATGGTAGCTGGGATGTTAGGGCTCAGG"),
        ("GFP-e2-into-pUC19", "GAGAGAGAAGAGAGAAAGAAGAGG"),
        ("GFP-e1-e2-fusion-codon-optimised-into-pUC19", "ATGGTGGCCGGCATGCTGGGCCTGCGG"),
    ] {
        app.run("add_build_line", serde_json::json!({ "job": job.as_str(), "where": "EcoRI..HindIII", "insert": bases, "name": name }));
    }
    app.build.show_job(&job);
}

/// Verify's list with verifications in it: one named too long for the column, holding two maps,
/// one with two alignments under it, its board open; and one with nothing in it yet.
fn verifications_listed(app: &mut App, _: &[PathBuf]) {
    const LONG: &str = "260416 Tn5 plate 3, GFP second round minipreps";
    let Some(root) = app.session.as_ref().map(|s| s.project().root().to_path_buf()) else {
        return;
    };
    // The reads are written beside the project, as they would come off a sequencer.
    let Some(reads) = root.parent().map(|p| p.join("reads")) else {
        return;
    };
    if std::fs::create_dir_all(&reads).is_err() {
        return;
    }
    // Read pairs taken from the open plasmid itself, so they map; the second sample's come from
    // a copy with one base changed, so it is found to differ.
    let Some(bases) = app.opened.as_ref().map(|o| o.construct.sequence.to_ascii_uppercase()) else {
        return;
    };
    let mut changed = bases.clone();
    if let Some(was) = changed.get(1200..1201).map(str::to_string) {
        changed.replace_range(1200..1201, if was == "A" { "G" } else { "A" });
    }
    let read = 150;
    let mut files = Vec::new();
    for (sample, from) in [("pUC19_P001_A1_S1", &bases), ("pUC19_P001_A2_S2", &changed)] {
        let len = from.len();
        let window = |at: usize| -> String { (0..read).filter_map(|i| from.as_bytes().get((at + i) % len).map(|&b| b as char)).collect() };
        let quality = "I".repeat(read);
        let mut pairs = [String::new(), String::new()];
        for (n, at) in (0..len).step_by(40).enumerate() {
            let two = bios_core::seq::revcomp(&window(at + 250));
            pairs[0] += &format!("@M1:1:FC:1:1101:{}:100 1:N:0:ACGT\n{}\n+\n{quality}\n", 1000 + n, window(at));
            pairs[1] += &format!("@M1:1:FC:1:1101:{}:100 2:N:0:ACGT\n{two}\n+\n{quality}\n", 1000 + n);
        }
        for (r, text) in pairs.iter().enumerate() {
            let path = reads.join(format!("{sample}_R{}_001.fastq", r + 1));
            if std::fs::write(&path, text).is_ok() {
                files.push(path.display().to_string());
            }
        }
    }
    app.run("create_verification", serde_json::json!({ "name": LONG }));
    for plasmid in ["pUC19", "pMINI"] {
        app.run("add_verification_map", serde_json::json!({ "folder": LONG, "plasmid": plasmid }));
    }
    app.run("add_reads", serde_json::json!({ "folder": LONG, "files": files }));
    app.run("run_verification", serde_json::json!({ "folder": LONG }));
    app.run("create_verification", serde_json::json!({ "name": "Plate 4" }));
    app.go_to_place(Place::Verify);
    app.verify_open(LONG);
}

/// A build started on the open plasmid, as New build does once it is answered.
fn build_on_front(app: &mut App, _: &[PathBuf]) {
    let front = app.opened.as_ref().map(|o| o.id.clone());
    build_on_front_of(app, front.as_ref());
}

fn build_on_front_of(app: &mut App, front: Option<&bios_project::ConstructId>) {
    app.go_to_place(Place::Build);
    if let Some(front) = front {
        app.start_build_on(front);
    }
}

/// A picture as an 8-bit RGBA PNG at `path`: `rgba` holds `width` × `height` pixels, row by row.
/// The window's own pictures (`--shot`, `--record`) are written by this too.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}

/// The sidebar's Search pressed and `query` typed, as the Search row and a person typing would.
fn search_for(app: &mut App, query: &str) {
    app.palette_searched = "\u{0}".into();
    let mut palette = bios_ui::quick_open::QuickOpen::asking(bios_ui::quick_open::Purpose::Search);
    palette.query = query.into();
    app.quick_open = Some(palette);
}

/// The sidebar's New pressed: its menu hangs under the New row, the first action under the
/// project's name.
fn new_menu(app: &mut App) {
    // New is the third action, under All projects and Search.
    let top = bios_ui::theme::TOKENS.size.head_h
        + 2.0 * bios_ui::theme::TOKENS.space.xs
        + bios_ui::sidebar::NAME_H
        + 2.0 * bios_ui::theme::TOKENS.sidebar.row;
    let left = bios_ui::theme::TOKENS.space.xs;
    let row = egui::Rect::from_min_size(
        egui::pos2(left, top),
        egui::vec2(bios_ui::theme::TOKENS.sidebar.width - 2.0 * left, bios_ui::theme::TOKENS.sidebar.row),
    );
    app.nav.open_new_menu(row);
}

/// Where the pointer rests on a screen that shows a hover: on `hover`, over pMINI's row.
fn pointer(name: &str) -> Option<egui::Pos2> {
    (name == "hover").then(|| egui::pos2(120.0, 271.0))
}
