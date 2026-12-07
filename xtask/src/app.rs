//! `cargo xtask app`: Bios ready to run, built for the machine it runs on.
//!
//! On a Mac that is an application to double-click, `dist/Bios.app`: optimised binaries in a
//! bundle, signed only with an ad-hoc signature. `cargo xtask release` puts the bundle in the
//! disk image published on GitHub; it reaches other Macs through `install.sh` and the updater,
//! whose downloads are not quarantined, so Gatekeeper lets it open.
//!
//! On Windows there is no bundle: `dist/bios/` holds the two programs side by side, which
//! `cargo xtask release` zips. The folder is named `bios` and not `Bios` on purpose — it is
//! `craft_update::APP.id`, and craft-update's portable installer owns a folder only under that
//! name, so a copy installed today can be updated in place later without being moved.

use std::path::{Path, PathBuf};

use craft_xtask::runner;

pub const NAME: &str = "Bios";
/// The same id the window gives the system (`APP_ID` in `apps/bios`).
pub const BUNDLE_ID: &str = "com.wraae.bios.native";

/// The bundle's icon, `Contents/Resources/AppIcon.icns`, named in `Info.plist` without `.icns`.
#[cfg(any(target_os = "macos", test))]
pub const ICON: &str = "AppIcon";
/// Where the icon is kept at each size, drawn from the Bios mark (`bios_ui::mark::icon`).
#[cfg(any(target_os = "macos", test))]
pub const ICON_DIR: &str = "crates/bios-ui/assets/icon";

/// The files of a macOS `.iconset` and the size of picture each one is: every point size at one
/// and at two pixels per point.
#[cfg(any(target_os = "macos", test))]
pub fn iconset() -> Vec<(String, usize)> {
    [16, 32, 128, 256, 512].into_iter().flat_map(|pt| [(format!("icon_{pt}x{pt}.png"), pt), (format!("icon_{pt}x{pt}@2x.png"), pt * 2)]).collect()
}

/// The bundle's `Info.plist` for a version such as `0.1.0`. There is no bundle off macOS, so the
/// function is not compiled there; its test still is.
#[cfg(any(target_os = "macos", test))]
pub fn info_plist(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>{NAME}</string>
  <key>CFBundleName</key>
  <string>{NAME}</string>
  <key>CFBundleExecutable</key>
  <string>bios</string>
  <key>CFBundleIconFile</key>
  <string>{ICON}</string>
  <key>CFBundleIdentifier</key>
  <string>{BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>{version}</string>
  <key>CFBundleVersion</key>
  <string>{version}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>NSHumanReadableCopyright</key>
  <string>Copyright © The Bios contributors. MIT OR Apache-2.0.</string>
</dict>
</plist>
"#
    )
}

/// The workspace's version, from the `[workspace.package]` table of the root manifest.
pub fn workspace_version(manifest: &str) -> Option<String> {
    let table = manifest.split("[workspace.package]").nth(1)?;
    let table = table.split("\n[").next()?;
    let line = table.lines().find(|line| line.trim_start().starts_with("version"))?;
    Some(line.split('"').nth(1)?.to_string())
}

fn io(what: &str, path: &Path, e: std::io::Error) -> String {
    format!("{what} {}: {e}", path.display())
}

/// The folder `cargo xtask app` writes Bios into, and the two programs inside it. On a Mac that
/// is the bundle; on Windows the plain folder the release zips.
pub struct Built {
    pub dir: PathBuf,
    pub version: String,
}

pub fn run(root: &Path) -> Result<(), String> {
    let built = build(root)?;
    println!("app: {} (version {})", built.dir.display(), built.version);
    Ok(())
}

/// Builds both programs for this machine and puts them where this system wants them.
pub fn build(root: &Path) -> Result<Built, String> {
    let version = version(root)?;
    cargo_build(root, &[])?;
    let dir = place(root, &target_dir(root).join("release"), &version)?;
    Ok(Built { dir, version })
}

/// The two kinds of Mac a release serves, Apple silicon and Intel.
#[cfg(target_os = "macos")]
pub const MAC_TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];

/// Where [`build_universal`] leaves the joined programs, inside the target folder.
#[cfg(target_os = "macos")]
pub const UNIVERSAL_DIR: &str = "universal-apple-darwin/release";

/// Both programs for every Mac: built once for each of [`MAC_TARGETS`] and joined with `lipo`
/// into one file that holds both, then put in the bundle. This is what a release publishes, so a
/// single disk image installs and updates on Apple silicon and on Intel alike. `cargo xtask app`
/// keeps building for this machine only, which takes half the time.
#[cfg(target_os = "macos")]
pub fn build_universal(root: &Path) -> Result<Built, String> {
    use std::process::Command;

    let version = version(root)?;
    let targets: Vec<&str> = MAC_TARGETS.iter().flat_map(|t| ["--target", t]).collect();
    cargo_build(root, &targets)?;
    let target = target_dir(root);
    let joined = target.join(UNIVERSAL_DIR);
    std::fs::create_dir_all(&joined).map_err(|e| io("making", &joined, e))?;
    for name in ["bios", "bios-cli"] {
        let parts = MAC_TARGETS.map(|t| target.join(t).join("release").join(name));
        let status = Command::new("/usr/bin/lipo")
            .arg("-create")
            .arg("-output")
            .arg(joined.join(name))
            .args(parts)
            .status()
            .map_err(|e| format!("lipo could not start: {e}"))?;
        if !status.success() {
            return Err(format!("lipo could not join the two builds of {name}"));
        }
    }
    let dir = place(root, &joined, &version)?;
    Ok(Built { dir, version })
}

fn version(root: &Path) -> Result<String, String> {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).map_err(|e| io("reading", &root.join("Cargo.toml"), e))?;
    workspace_version(&manifest).ok_or_else(|| "the root Cargo.toml has no [workspace.package] version".to_string())
}

pub fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

/// `cargo build --release` of the window and the command line, with `extra` arguments (targets).
fn cargo_build(root: &Path, extra: &[&str]) -> Result<(), String> {
    let mut build = runner::cargo(root);
    // The command line ships beside the window so that one download is enough to connect an agent
    // (Help > Connect an Agent points at it). On Windows it is also where text output comes from,
    // since the window is a GUI program with no console of its own.
    build.args(["build", "--release", "--package", "bios", "--package", "bios-cli"]).args(extra);
    let status = build.status().map_err(|e| format!("cargo build could not start: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build --release --package bios --package bios-cli {} failed", extra.join(" ")));
    }
    Ok(())
}

/// The name a binary has on this system: `bios` on a Mac, `bios.exe` on Windows.
fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(target_os = "macos")]
fn place(root: &Path, release: &Path, version: &str) -> Result<PathBuf, String> {
    use std::process::Command;

    let bundle = root.join("dist").join(format!("{NAME}.app"));
    let contents = bundle.join("Contents");
    if bundle.exists() {
        std::fs::remove_dir_all(&bundle).map_err(|e| io("replacing", &bundle, e))?;
    }
    let macos = contents.join("MacOS");
    std::fs::create_dir_all(&macos).map_err(|e| io("making", &macos, e))?;
    for name in ["bios", "bios-cli"] {
        let from = release.join(program(name));
        std::fs::copy(&from, macos.join(program(name))).map_err(|e| io("copying", &from, e))?;
    }
    std::fs::write(contents.join("Info.plist"), info_plist(version)).map_err(|e| io("writing", &contents.join("Info.plist"), e))?;
    std::fs::write(contents.join("PkgInfo"), "APPL????").map_err(|e| io("writing", &contents.join("PkgInfo"), e))?;
    write_icns(root, &contents.join("Resources"))?;

    // An ad-hoc signature covers the bundle as a whole, which is what lets it run where it was
    // built. Without one the binary's own linker signature still does; so a failure is said, not fatal
    // (`cargo xtask release` checks the signature and refuses to publish without it).
    // `bios-cli` is signed first, on its own: a program joined by `lipo` keeps only its slices'
    // linker signatures, which codesign does not accept for a nested program, and signing the
    // bundle then fails with "code object is not signed at all".
    let cli = macos.join(program("bios-cli"));
    let signed = [cli.as_path(), bundle.as_path()]
        .iter()
        .all(|path| Command::new("codesign").args(["--force", "--sign", "-"]).arg(path).status().is_ok_and(|s| s.success()));
    if !signed {
        eprintln!("app: the bundle was not signed (codesign failed); it will still run on this machine");
    }
    Ok(bundle)
}

/// `Resources/AppIcon.icns`, made by the system's `iconutil` from the kept icon pictures. Without
/// it Finder and the Dock show a blank application until the window sets its own icon.
#[cfg(target_os = "macos")]
fn write_icns(root: &Path, resources: &Path) -> Result<(), String> {
    use std::process::Command;

    let set = root.join("dist").join(format!("{ICON}.iconset"));
    if set.exists() {
        std::fs::remove_dir_all(&set).map_err(|e| io("replacing", &set, e))?;
    }
    std::fs::create_dir_all(&set).map_err(|e| io("making", &set, e))?;
    std::fs::create_dir_all(resources).map_err(|e| io("making", resources, e))?;
    for (name, px) in iconset() {
        let from = root.join(ICON_DIR).join(format!("icon_{px}.png"));
        std::fs::copy(&from, set.join(name)).map_err(|e| io("copying", &from, e))?;
    }
    let icns = resources.join(format!("{ICON}.icns"));
    let status = Command::new("iconutil").args(["--convert", "icns", "--output"]).arg(&icns).arg(&set).status();
    let _ = std::fs::remove_dir_all(&set);
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("iconutil could not make {} ({status})", icns.display())),
        Err(e) => Err(format!("iconutil could not start: {e}")),
    }
}

/// `dist/bios/` with the two programs in it. See this file's note on why the name is `bios`.
#[cfg(windows)]
fn place(root: &Path, release: &Path, _version: &str) -> Result<PathBuf, String> {
    // `bios`, not `Bios`: it is `craft_update::APP.id`, and craft-update's portable installer
    // takes a folder as its own only under that name, so a copy installed from the zip today can
    // be replaced in place by a later version instead of being left behind beside it.
    let dir = root.join("dist").join("bios");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| io("replacing", &dir, e))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| io("making", &dir, e))?;
    // Flat, with both programs at the top: craft-update's portable installer accepts a zip whose
    // executable is at its root or inside exactly one folder, and nothing else.
    for name in ["bios", "bios-cli"] {
        let from = release.join(program(name));
        std::fs::copy(&from, dir.join(program(name))).map_err(|e| io("copying", &from, e))?;
    }
    Ok(dir)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn place(_root: &Path, _release: &Path, _version: &str) -> Result<PathBuf, String> {
    Err("cargo xtask app packages Bios for macOS or Windows; on this system run `cargo build --release -p bios`".to_string())
}

#[cfg(test)]
mod tests {
    use super::{ICON_DIR, iconset, info_plist, workspace_version};

    #[test]
    fn the_version_comes_from_the_workspace_table_and_no_other() {
        let manifest = "[package]\nversion = \"9.9.9\"\n\n[workspace.package]\nedition = \"2024\"\nversion = \"0.3.1\"\n\n[workspace.dependencies]\nserde = { version = \"1\" }\n";
        assert_eq!(workspace_version(manifest).as_deref(), Some("0.3.1"));
        assert_eq!(workspace_version("[package]\nversion = \"1.0.0\"\n"), None);
    }

    #[test]
    fn the_bundle_names_its_executable_and_carries_the_version() {
        let plist = info_plist("0.3.1");
        assert!(plist.contains("<key>CFBundleExecutable</key>\n  <string>bios</string>"));
        assert_eq!(plist.matches("<string>0.3.1</string>").count(), 2);
        assert!(plist.contains("<string>com.wraae.bios.native</string>"));
        assert!(plist.contains("<key>CFBundleIconFile</key>\n  <string>AppIcon</string>"));
    }

    #[test]
    fn every_picture_the_iconset_asks_for_is_kept() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let set = iconset();
        assert_eq!(set.len(), 10);
        assert!(set.contains(&("icon_512x512@2x.png".to_string(), 1024)));
        for (name, px) in set {
            assert!(root.join(ICON_DIR).join(format!("icon_{px}.png")).is_file(), "{name} needs icon_{px}.png");
        }
    }
}
