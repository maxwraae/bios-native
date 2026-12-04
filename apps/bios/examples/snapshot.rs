//! Draws each of the window's main screens offscreen, with no window, and saves them as PNGs in
//! `target/snapshots/`. Run it after any change to the interface and look at the pictures.
//!
//! ```text
//! cargo run -p bios --example snapshot                 every screen
//! cargo run -p bios --example snapshot -- edit build   only the screens named
//! cargo run -p bios --example snapshot -- --scale 1    one pixel to the point (smaller files)
//! ```
//!
//! The screens are `bios::snapshot`'s, each on a sample project made in `target/snapshots/.project`
//! from the public test sequences in `crates/bios-core/tests/fixtures/`, and drawn with the window's own
//! drawing and the same renderer (wgpu), at 1440 × 900 points.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use bios::snapshot::{self, Screen};
use egui_kittest::Harness;

/// The window's size in points: a 15-inch laptop's screen, as the window opens on one.
const SIZE: egui::Vec2 = egui::vec2(1440.0, 900.0);
/// Pixels to the point unless `--scale` says otherwise: a Retina display.
const SCALE: f32 = 2.0;
/// Frames drawn before the picture, each a quarter of a second apart: enough for the first frame's
/// fonts to take and for every fade to finish.
const SETTLE_STEPS: usize = 12;
/// How long a screen may keep loading (the projects page reads its cards away from the window).
const LOAD_LIMIT: Duration = Duration::from_secs(20);
/// The sample project's plasmids: the first is the one open, the rest fill the sidebar.
const SAMPLES: [&str; 4] = ["pUC19.gb", "gfp.fasta", "pMINI_embl.embl", "wrap_demo.gb"];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("snapshot: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (wanted, scale) = arguments()?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = repo.canonicalize().unwrap_or(repo);
    let out = repo.join("target/snapshots");
    let fixtures = repo.join("crates/bios-core/tests/fixtures");
    let samples: Vec<PathBuf> = SAMPLES.iter().map(|name| fixtures.join(name)).collect();
    // The sample project is made afresh in a folder of its own beside the pictures. Always the same
    // folder, so the path the projects page prints is the same from one run to the next and two
    // runs of an unchanged interface give the same pixels.
    let project = out.join(".project");
    if project.exists() {
        std::fs::remove_dir_all(&project).map_err(|e| format!("couldn't clear {}: {e}", project.display()))?;
    }
    std::fs::create_dir_all(&project).map_err(|e| format!("couldn't make {}: {e}", project.display()))?;
    let screens = snapshot::screens(&project, &samples)?;
    if let Some(unknown) = wanted.iter().find(|w| !screens.iter().any(|s| s.name == w.as_str())) {
        let names: Vec<&str> = screens.iter().map(|s| s.name).collect();
        return Err(format!("no screen called {unknown:?}; the screens are {}", names.join(", ")));
    }
    for screen in screens.into_iter().filter(|s| wanted.is_empty() || wanted.iter().any(|w| w == s.name)) {
        let (name, about) = (screen.name, screen.about);
        let path = out.join(format!("{name}.png"));
        let (width, height, rgba) = picture(screen, scale)?;
        snapshot::write_png(&path, width, height, &rgba).map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
        println!("{}  {about}", path.display());
    }
    Ok(())
}

/// The screen names asked for, and the scale.
fn arguments() -> Result<(Vec<String>, f32), String> {
    let mut args = std::env::args().skip(1);
    let (mut wanted, mut scale) = (Vec::new(), SCALE);
    while let Some(arg) = args.next() {
        if arg == "--scale" {
            scale =
                args.next().and_then(|s| s.parse::<f32>().ok()).filter(|s| (0.5..=4.0).contains(s)).ok_or("--scale takes a number from 0.5 to 4")?;
        } else {
            wanted.push(arg);
        }
    }
    Ok((wanted, scale))
}

/// The screen drawn until it has settled, then rendered: its width and height in pixels and its
/// RGBA bytes. A renderer that cannot start (no GPU
/// adapter and no software one) panics inside the harness; that is reported, not passed on.
fn picture(screen: Screen, scale: f32) -> Result<(u32, u32, Vec<u8>), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let mut harness = Harness::builder()
            .with_size(SIZE)
            .with_pixels_per_point(scale)
            // A picture is for looking at; the accessibility of what it shows is tested elsewhere.
            .with_accessibility_check(false)
            .wgpu()
            .build_ui_state(|ui, screen: &mut Screen| screen.draw(ui), screen);
        if let Some(at) = harness.state().pointer {
            harness.hover_at(at);
        }
        for _ in 0..SETTLE_STEPS {
            harness.step();
        }
        let started = Instant::now();
        while harness.state().loading() {
            if started.elapsed() > LOAD_LIMIT {
                return Err(format!("{} was still loading after {} seconds", harness.state().name, LOAD_LIMIT.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
            harness.step();
        }
        // The frame after loading lays out what arrived; one more lets anything it started settle.
        harness.step();
        harness.step();
        let image = harness.render()?;
        Ok((image.width(), image.height(), image.into_raw()))
    }))
    .map_err(|panic| {
        let said = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()));
        format!("couldn't render: {}", said.unwrap_or_else(|| "the renderer stopped".into()))
    })?
}
