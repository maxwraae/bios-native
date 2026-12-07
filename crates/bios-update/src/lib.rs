//! Bios updating itself from its GitHub releases, with ArtCraft's `craft-update`.
//!
//! This is the [`bios_engine::update::Updater`] the window and `bios-cli` hand the engine at start
//! ([`set_up`]), so that `check_for_update` and `update_bios` work the same from every surface.
//!
//! A release carries one disk image per Mac, `bios-<version>-macos-<arch>.dmg` (`cargo xtask
//! release` makes it), holding `Bios.app`. An update reads the release list, picks the image for
//! this Mac, downloads it only from this repository's own release links, checks it against the
//! SHA-256 GitHub publishes for it, and swaps the new `Bios.app` in where the running one is
//! (`/Applications`, `~/Applications`, anywhere), never somewhere else.
//!
//! The release list comes from GitHub's API, which allows 60 requests an hour from one address: a
//! lab behind one router, or a shared CI runner, uses that up. Then, or when the API cannot be
//! reached at all, the release is read from github.com's own pages as `install.sh` reads it
//! ([`newest_from_pages`]), which costs none of that allowance.
//!
//! On Windows the release carries `bios-<version>-windows-x64-portable.zip`, and the copy it
//! replaces is the folder `install.ps1` made, holding `bios.exe` and `bios-cli.exe`. Those may be
//! running, which Windows lets a program be renamed but not overwritten for, so the new files are
//! swapped in by renames ([`portable`]).
//!
//! One check differs from craft-update's own self-update: that one insists on ArtCraft's Apple
//! Developer ID, and on Windows on an Authenticode signature like the running program's. Bios is
//! signed ad hoc on a Mac (`cargo xtask app`) and not at all on Windows, so it would refuse every
//! Bios. Here the bundle must be Bios (its bundle id) at the release's version, and the image or
//! zip must match the published checksum, fetched over HTTPS from the pinned repository; an
//! ad-hoc signature says nothing about who made a build, so checking it would add nothing.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use bios_engine::update::{Check, Installed, Updater};
use craft_update::http::Fetched;
use craft_update::{App, Asset, Http, PackageKind, Paths, Platform, Release, Stop};

pub mod portable;

/// The repository Bios is published from. Releases are only ever downloaded from it.
pub const REPO: &str = "maxwraae/bios-native";

/// The app's bundle id, as `cargo xtask app` writes it into `Info.plist`.
pub const BUNDLE_ID: &str = "com.wraae.bios.native";

/// This build's version, the workspace's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Bios as craft-update knows it: release assets named `bios-…`, the bundle `Bios.app`.
pub static APP: App =
    App { bundle_id_override: Some(BUNDLE_ID), developer: "the Bios contributors", ..App::new("bios", "Bios", "Designing DNA", REPO) };

/// What an installation does about the window that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// This process is the window: it closes ([`relaunch_pending`]) and opens again
    /// ([`relaunch_after_exit`]).
    ThisWindow,
    /// This process is the command line or an agent's connection: on a Mac a Bios window that is
    /// open is asked to quit and is opened again; on Windows it is left open, and the answer says
    /// to open Bios again.
    RunningWindow,
}

/// Sets up the updater every session of this process uses. Call once, at start.
pub fn set_up(after: After) {
    bios_engine::update::set_updater(Arc::new(GithubUpdater { after }));
    // On Windows an update sets the replaced programs aside, and they can only be removed once
    // nothing runs them: by the next start, the program that did the update has usually ended.
    if cfg!(windows)
        && let Ok(folder) = installed_copy()
    {
        portable::clean_up(&folder);
    }
}

/// Bios's releases on GitHub.
pub struct GithubUpdater {
    pub after: After,
}

impl Updater for GithubUpdater {
    fn check(&self) -> Result<Check, String> {
        let http = http()?;
        let release = latest(&http)?;
        Ok(summarize(release.as_ref(), &running_version(), installed_copy(), Platform::current()))
    }

    fn install(&self) -> Result<Installed, String> {
        let http = http()?;
        let release = latest(&http)?.ok_or("no release of Bios has been published yet")?;
        let running = running_version();
        let check = summarize(Some(&release), &running, installed_copy(), Platform::current());
        if !check.newer {
            return Err(format!("Bios {running} is already the newest version"));
        }
        if let Some(why) = check.cannot_install {
            return Err(why);
        }
        let installed = installed_copy()?;
        let asset = Platform::current().and_then(|p| pick(&release, p)).ok_or("the release has no file for this machine")?;
        let placed = install_release(&release, asset, &installed, &http, &Paths::for_app(&APP)?)?;
        let relaunch = match self.after {
            After::ThisWindow => {
                *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = Some(placed.clone());
                "This Bios window closes and opens again on the new version.".to_string()
            }
            After::RunningWindow => reopen_running_window(&placed),
        };
        Ok(Installed { from: running, to: release.version_label(), location: placed.display().to_string(), relaunch })
    }
}

/// The version this copy counts as: its own, or `BIOS_PRETEND_VERSION` to try an update
/// against a real release (craft-update's `<APP>_PRETEND_VERSION`).
pub fn running_version() -> String {
    craft_update::self_update::current_version(&APP, VERSION).map_or_else(|| VERSION.to_string(), |v| v.to_string())
}

/// `BIOS_GITHUB_TOKEN`, when set, lifts GitHub's limit of 60 unauthenticated requests an hour,
/// which CI and a crowded shared address can reach; Bios works without it.
fn http() -> Result<Http, String> {
    // The product and its version, nothing about the person.
    Ok(Http::new(&format!("Bios/{VERSION}"))?.with_github_token(std::env::var("BIOS_GITHUB_TOKEN").ok()))
}

/// Where the release list is read from: GitHub, or with the `local-mirror` feature a loopback
/// server named by `BIOS_UPDATE_API`.
fn api_base() -> String {
    #[cfg(feature = "local-mirror")]
    if let Ok(base) = std::env::var("BIOS_UPDATE_API")
        && craft_update::http::is_loopback(&base)
    {
        return base.trim_end_matches('/').to_string();
    }
    "https://api.github.com".to_string()
}

/// The newest stable release, or `None` when nothing is published (or the repository is not
/// there yet).
fn latest(http: &Http) -> Result<Option<Release>, String> {
    let url = format!("{}/repos/{REPO}/releases?per_page=30", api_base());
    newest(http.get_api(&url, None), || newest_from_pages(http))
}

/// The newest release from the API's answer `api`, which carries the release notes, or from
/// `pages` when the API is out of requests for this address, could not be reached, or answered
/// with something that is not a release list.
fn newest(api: Result<Fetched, String>, pages: impl FnOnce() -> Result<Option<Release>, String>) -> Result<Option<Release>, String> {
    let why = match api {
        Ok(Fetched::Body { text, .. }) => match craft_update::parse_github_release_list(&text, REPO, false) {
            Ok(release) => return Ok(release),
            Err(e) => e,
        },
        Ok(Fetched::NotFound | Fetched::NotModified) => return Ok(None),
        Ok(Fetched::RateLimited { .. }) => "GitHub's limit on requests was reached".to_string(),
        Err(e) => e,
    };
    pages().map_err(|e| format!("{why}, and the release could not be read from github.com either ({e}); try again later"))
}

/// The newest stable release as github.com's pages give it, which uses none of the API's
/// allowance: the tag `releases/latest` redirects to, and the files and checksums that release's
/// `SHA256SUMS.txt` lists, the two things `install.sh` and `install.ps1` read. Nothing is
/// downloaded but the sums.
pub fn newest_from_pages(http: &Http) -> Result<Option<Release>, String> {
    let location = http.redirect_target(&format!("https://github.com/{REPO}/releases/latest"))?;
    let Some(tag) = tag_of_latest(location.as_deref())? else { return Ok(None) };
    let sums_url = craft_update::release::expected_download_url(REPO, &tag, "SHA256SUMS.txt")
        .ok_or_else(|| format!("the newest release's tag, {tag}, is not one Bios would download from"))?;
    let sums = http.get_text(&sums_url)?.ok_or_else(|| format!("release {tag} publishes no SHA256SUMS.txt, so its files are not known"))?;
    Ok(Some(release_from_sums(&tag, &sums)))
}

/// The tag github.com's `releases/latest` redirected to (`location`). `None` when nothing is
/// published: it then sends to the list of releases, or answers 404 when there is no repository.
/// Anywhere else is refused.
fn tag_of_latest(location: Option<&str>) -> Result<Option<String>, String> {
    let Some(location) = location else { return Ok(None) };
    if let Some(tag) = craft_update::release::tag_from_redirect(location, REPO) {
        return Ok(Some(tag));
    }
    if location == APP.releases_url() {
        return Ok(None);
    }
    Err("github.com's link to the newest release led somewhere that is not a release of Bios".into())
}

/// The release tagged `tag`, from the text of its `SHA256SUMS.txt`: one file per line, with the
/// line's checksum and the release's own download link for it, and the sums file itself. It has
/// no notes; its page is the release's.
pub fn release_from_sums(tag: &str, sums: &str) -> Release {
    craft_update::release::release_from_sums(REPO, tag, &craft_update::release::parse_sha256sums(sums))
}

/// What a check says, from the newest `release`, the version running, where this copy is
/// installed (or why it is not an installed app) and the machine.
pub fn summarize(release: Option<&Release>, running: &str, installed: Result<PathBuf, String>, platform: Option<Platform>) -> Check {
    let newer = release
        .and_then(|r| r.version.as_ref())
        .zip(craft_update::parse_version(running).as_ref())
        .is_some_and(|(latest, running)| craft_update::version::offers_update(latest, running));
    let cannot_install = match (installed, release) {
        (Err(why), _) => Some(why),
        (Ok(_), Some(release)) if platform.and_then(|p| pick(release, p)).is_none() => {
            Some(format!("the release has no file for this machine (it should carry {})", asset_name_here(&release.version_label())))
        }
        (Ok(_), _) => None,
    };
    Check {
        current: running.to_string(),
        latest: release.map(Release::version_label),
        newer,
        notes: release.map(|r| r.notes.clone()).unwrap_or_default(),
        page: release.map_or_else(|| APP.releases_url(), |r| r.html_url.clone()),
        cannot_install,
    }
}

/// The name of a release's disk image for one Mac architecture (`aarch64`, `x86_64` or
/// `universal`), as craft-update picks it.
pub fn mac_asset_name(version: &str, arch: &str) -> String {
    format!("bios-{version}-macos-{arch}.dmg")
}

/// The name of a release's Windows zip. Spelled exactly as craft-update's `parse_asset_name`
/// reads it: the suffix is `PackageKind::PortableZip`'s and the architecture token is `x64`. One
/// x64 build serves PCs on Arm too, which craft-update maps to the same token. `cargo xtask
/// release` writes the same name; a test in each place pins the string.
pub fn windows_asset_name(version: &str) -> String {
    format!("bios-{version}-windows-x64-portable.zip")
}

/// The file a release should carry for this machine, for saying what is missing when it does not.
fn asset_name_here(version: &str) -> String {
    if cfg!(windows) { windows_asset_name(version) } else { mac_asset_name(version, "<arch>") }
}

/// The release file for `platform`: the disk image on a Mac, the portable zip on Windows.
///
/// Both kinds are offered because one release holds both, and craft-update's `pick_asset` already
/// keeps to the kinds this platform can use. `Platform::current()`'s own `default_kinds` are not
/// used: on Windows they include `Msi`, which Bios does not publish, and asking for a kind that
/// is not there is indistinguishable from there being no new version.
pub fn pick(release: &Release, platform: Platform) -> Option<&Asset> {
    craft_update::pick_asset(release, &[APP.id], platform, &[PackageKind::Dmg, PackageKind::PortableZip]).map(|(asset, _)| asset)
}

/// The installed copy of Bios this program runs from: the `Bios.app` on a Mac, the folder
/// holding `bios.exe` and `bios-cli.exe` on Windows. Why there is none is said in a sentence an
/// agent reads as `cannot_install_because`, so it says what to do instead.
pub fn installed_copy() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("could not tell where this copy of Bios is ({e})"))?;
    if cfg!(windows) {
        // Not canonicalized: on Windows that makes a `\\?\C:\…` path, which is no use to show a
        // person and which `Start-Process` does not take when the window is opened again.
        portable::install_folder_of(&exe)
    } else {
        bundle_of(&exe.canonicalize().unwrap_or(exe))
    }
}

/// The `Bios.app` that holds `exe`, or why it is not one.
pub fn bundle_of(exe: &Path) -> Result<PathBuf, String> {
    let not_installed = || format!("this copy runs from {} rather than from an installed Bios.app", exe.display());
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or_else(not_installed)?;
    if is_bios(bundle) { Ok(bundle.to_path_buf()) } else { Err(format!("{} is not Bios (its bundle id is not {BUNDLE_ID})", bundle.display())) }
}

#[cfg(target_os = "macos")]
fn is_bios(bundle: &Path) -> bool {
    craft_update::detect::macos::read_bundle(&APP, bundle).is_some()
}

#[cfg(not(target_os = "macos"))]
fn is_bios(_bundle: &Path) -> bool {
    false
}

/// Downloads `asset` of `release` and puts what it holds in place of the installed copy
/// `installed` (see [`installed_copy`]). Returns where the new copy is: `installed` itself.
pub fn install_release(release: &Release, asset: &Asset, installed: &Path, http: &Http, paths: &Paths) -> Result<PathBuf, String> {
    craft_update::install::check_download_link(&APP, release, asset)?;
    let sha = match &asset.sha256 {
        Some(sha) => sha.clone(),
        None => published_checksum(release, asset, http)?
            .ok_or_else(|| format!("the release publishes no checksum for {}, so it was not installed", asset.name))?,
    };
    let file = paths.downloads().join(&asset.name);
    http.download(&asset.url, &file, asset.size, &sha, &Stop::default(), &mut |_| {})?;
    let placed = place(&file, installed, release, paths);
    let _ = std::fs::remove_file(&file);
    placed
}

/// The asset's line in the release's `SHA256SUMS.txt`, for a release whose list did not carry
/// GitHub's own digest.
fn published_checksum(release: &Release, asset: &Asset, http: &Http) -> Result<Option<String>, String> {
    let Some(sums) = release.sums_asset() else { return Ok(None) };
    let text = http.get_text(&sums.url).map_err(|e| format!("could not fetch the release's checksums ({e})"))?;
    Ok(text.and_then(|text| craft_update::release::parse_sha256sums(&text).into_iter().find(|(_, name)| *name == asset.name).map(|(sha, _)| sha)))
}

#[cfg(target_os = "macos")]
fn place(dmg: &Path, bundle: &Path, release: &Release, paths: &Paths) -> Result<PathBuf, String> {
    use craft_update::install::macos::{CheckTurn, Expect, install_dmg};
    let existing = craft_update::detect::macos::read_bundle(&APP, bundle).ok_or_else(|| format!("{} is not Bios", bundle.display()))?;
    // No Developer ID to ask for (see the crate's notes); the version must be the release's, and
    // the running app is replaced on purpose.
    let expect = Expect { team: None, version: release.version.as_ref(), quit_first: false };
    let stop = Stop::default();
    install_dmg(&APP, dmg, Some(&existing), None, false, paths, &expect, CheckTurn { stop: &stop, phase: &mut |_| {} })
}

/// The zip is the release's, by its checksum; what is in it replaces the programs in `folder`.
#[cfg(windows)]
fn place(zip: &Path, folder: &Path, _release: &Release, _paths: &Paths) -> Result<PathBuf, String> {
    let swap = portable::Swap::begin(folder)?;
    portable::unpack(zip, &swap)?;
    swap.put_in_place()?;
    Ok(folder.to_path_buf())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn place(_file: &Path, _installed: &Path, _release: &Release, _paths: &Paths) -> Result<PathBuf, String> {
    Err("Bios updates itself only on macOS and Windows".into())
}

/// The new copy waiting for this window to exit.
static PENDING: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Whether an update was installed in this process and the window should close so it can open
/// again on the new version.
pub fn relaunch_pending() -> bool {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// Called as the window exits: when an update is waiting, starts a small helper that waits for
/// this process to end and opens the new copy.
pub fn relaunch_after_exit() {
    let Some(placed) = PENDING.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    if let Err(e) = reopen_after(std::process::id(), &placed) {
        eprintln!("bios: could not reopen {} after the update ({e}); open it again by hand", placed.display());
    }
}

/// Starts a helper that waits for the process `pid` to end and then opens the app `bundle`.
#[cfg(not(windows))]
fn reopen_after(pid: u32, bundle: &Path) -> Result<(), String> {
    std::process::Command::new("/bin/sh")
        .args(["-c", "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; exec /usr/bin/open \"$2\"", "sh"])
        .arg(pid.to_string())
        .arg(bundle)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// Starts a helper that waits for the process `pid` to end and then starts the window program in
/// the install folder `folder`.
#[cfg(windows)]
fn reopen_after(pid: u32, folder: &Path) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot").filter(|r| !r.is_empty()).ok_or("Windows did not say where its system folder is")?;
    craft_update::process::spawn_detached(reopen_command(Path::new(&root), pid, folder))
}

/// Waits for the old window's process to end, however long that takes, then starts the new one.
/// `Process.Start` and not `Start-Process`, which would read `[` and `]` in the path as wildcards.
const REOPEN_SCRIPT: &str =
    "Wait-Process -Id $env:BIOS_REOPEN_PID -ErrorAction SilentlyContinue; [void][System.Diagnostics.Process]::Start($env:BIOS_REOPEN_PROGRAM)";

/// The helper Windows starts after an update: Windows PowerShell, which every PC has, run with no
/// window of its own (craft-update's `process::command`). The process id and the program reach the
/// script through its environment, so no path is ever quoted into it. A pretend version lasts one
/// run, so the new window does not take it on.
#[cfg_attr(not(windows), allow(dead_code))]
fn reopen_command(system_root: &Path, pid: u32, folder: &Path) -> std::process::Command {
    let mut cmd = craft_update::process::command(system_root.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe"));
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", REOPEN_SCRIPT])
        .env("BIOS_REOPEN_PID", pid.to_string())
        .env("BIOS_REOPEN_PROGRAM", folder.join(portable::PROGRAMS[0]))
        .env_remove("BIOS_PRETEND_VERSION")
        .env_remove(craft_update::self_update::PRETEND_VAR)
        .current_dir(folder);
    cmd
}

/// Asks AppleScript about the Bios window. `None` when it cannot answer.
#[cfg(not(windows))]
fn osascript(script: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", script]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(not(windows))]
fn window_running() -> bool {
    osascript(&format!("application id \"{BUNDLE_ID}\" is running")).as_deref() == Some("true")
}

/// On Windows a window that is open is left as it is: it is the person's, and they are told to
/// open Bios again. The record the window keeps for agents says whether one is open.
#[cfg(windows)]
fn reopen_running_window(_folder: &Path) -> String {
    let open = bios_project::window::standard_file().and_then(|file| bios_project::window::live(&file)).is_some();
    if open {
        "A Bios window is open and still runs the old version; close it and open Bios again to use the new one.".into()
    } else {
        "No Bios window was open; the next one opens on the new version.".into()
    }
}

/// Quits an open Bios window and opens the new copy at `bundle` in its place. Says what happened.
#[cfg(not(windows))]
fn reopen_running_window(bundle: &Path) -> String {
    if !window_running() {
        return "No Bios window was open; the next one opens on the new version.".into();
    }
    let _ = osascript(&format!("tell application id \"{BUNDLE_ID}\" to quit"));
    for _ in 0..80 {
        if !window_running() {
            return match std::process::Command::new("/usr/bin/open").arg(bundle).status() {
                Ok(status) if status.success() => "The open Bios window closed and opened again on the new version.".into(),
                _ => "The open Bios window closed; open Bios again to use the new version.".into(),
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    "The open Bios window did not quit; quit it and open it again to use the new version.".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_update::{Arch, Os};

    const ARM: Platform = Platform { os: Os::MacOs, arch: Arch::Arm64 };
    const INTEL: Platform = Platform { os: Os::MacOs, arch: Arch::X64 };
    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// GitHub's release list as the API writes it, with the assets `cargo xtask release` makes.
    fn list(tag: &str, assets: &[&str]) -> String {
        let assets: Vec<String> = assets
            .iter()
            .map(|name| {
                format!(r#"{{"name":"{name}","size":10,"browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/{name}","digest":"sha256:{HASH}"}}"#)
            })
            .collect();
        format!(
            r#"[{{"tag_name":"{tag}","name":"Bios {tag}","draft":false,"prerelease":false,"body":"Faster rows.","html_url":"https://github.com/{REPO}/releases/tag/{tag}","assets":[{}]}},
               {{"tag_name":"v0.0.9","draft":false,"prerelease":false,"assets":[]}},
               {{"tag_name":"v9.0.0","draft":true,"prerelease":false,"assets":[]}}]"#,
            assets.join(",")
        )
    }

    fn release(tag: &str, assets: &[&str]) -> Release {
        craft_update::parse_github_release_list(&list(tag, assets), REPO, false).unwrap().unwrap()
    }

    const ASSETS: &[&str] = &["bios-0.2.0-macos-aarch64.dmg", "SHA256SUMS.txt"];

    #[test]
    fn the_newest_published_release_is_read_with_its_notes_and_checksums() {
        let r = release("v0.2.0", ASSETS);
        assert_eq!(r.version_label(), "0.2.0", "a draft is never offered");
        assert_eq!(r.notes, "Faster rows.");
        assert_eq!(r.assets[0].sha256.as_deref(), Some(HASH));
    }

    #[test]
    fn the_image_xtask_release_names_is_the_one_picked_for_this_mac() {
        let r = release("v0.2.0", &[&mac_asset_name("0.2.0", "aarch64"), "bios-cli-0.2.0-macos-aarch64.zip", "SHA256SUMS.txt"]);
        assert_eq!(pick(&r, ARM).map(|a| a.name.as_str()), Some("bios-0.2.0-macos-aarch64.dmg"));
        assert!(pick(&r, INTEL).is_none(), "an Intel Mac cannot run an Apple silicon build");
        let universal = release("v0.2.0", &[&mac_asset_name("0.2.0", "universal")]);
        assert!(pick(&universal, INTEL).is_some() && pick(&universal, ARM).is_some());
    }

    /// The Windows zip is picked for a PC, and the exact name is pinned because getting it wrong
    /// is silent: `pick_asset` would simply find nothing and the person would be told there is no
    /// version for their machine. `cargo xtask release` writes this same string.
    #[test]
    fn the_zip_xtask_release_names_is_the_one_picked_for_a_pc() {
        const PC: Platform = Platform { os: Os::Windows, arch: Arch::X64 };
        const PC_ARM: Platform = Platform { os: Os::Windows, arch: Arch::Arm64 };

        assert_eq!(windows_asset_name("0.2.0"), "bios-0.2.0-windows-x64-portable.zip");
        let r = release("v0.2.0", &[&mac_asset_name("0.2.0", "aarch64"), &windows_asset_name("0.2.0"), "SHA256SUMS.txt"]);
        assert_eq!(pick(&r, PC).map(|a| a.name.as_str()), Some("bios-0.2.0-windows-x64-portable.zip"));
        assert_eq!(pick(&r, PC_ARM).map(|a| a.name.as_str()), Some("bios-0.2.0-windows-x64-portable.zip"), "a PC on Arm runs the x64 build");
        assert_eq!(pick(&r, ARM).map(|a| a.name.as_str()), Some("bios-0.2.0-macos-aarch64.dmg"), "a Mac still gets the disk image");
        // A name craft-update cannot parse is not an error, which is exactly why it is pinned.
        let misnamed = release("v0.2.0", &["bios-0.2.0-windows-x86_64.zip"]);
        assert!(pick(&misnamed, PC).is_none(), "x86_64 and a bare .zip are not what PortableZip is");
    }

    #[test]
    fn a_newer_release_is_offered_and_an_equal_or_older_one_is_not() {
        let r = release("v0.2.0", ASSETS);
        let bundle = || Ok(PathBuf::from("/Applications/Bios.app"));
        let check = summarize(Some(&r), "0.1.0", bundle(), Some(ARM));
        assert!(check.newer);
        assert_eq!((check.current.as_str(), check.latest.as_deref()), ("0.1.0", Some("0.2.0")));
        assert_eq!(check.cannot_install, None);
        assert_eq!(check.page, format!("https://github.com/{REPO}/releases/tag/v0.2.0"));
        assert!(!summarize(Some(&r), "0.2.0", bundle(), Some(ARM)).newer);
        assert!(!summarize(Some(&r), "0.3.0", bundle(), Some(ARM)).newer);
        // A build from main past 0.2.0 already holds it.
        assert!(!summarize(Some(&r), "0.2.0-dev", bundle(), Some(ARM)).newer);
    }

    #[test]
    fn no_release_is_not_newer_and_points_at_the_releases_page() {
        let check = summarize(None, "0.1.0", Ok(PathBuf::from("/Applications/Bios.app")), Some(ARM));
        assert!(!check.newer && check.latest.is_none());
        assert_eq!(check.page, format!("https://github.com/{REPO}/releases"));
    }

    #[test]
    fn a_copy_that_is_not_an_installed_app_or_has_no_image_says_why_it_cannot_install() {
        let r = release("v0.2.0", ASSETS);
        let dev = summarize(Some(&r), "0.1.0", Err("this copy runs from target/release/bios".into()), Some(ARM));
        assert!(dev.newer);
        assert!(dev.cannot_install.unwrap().contains("target/release"));
        let intel = summarize(Some(&r), "0.1.0", Ok(PathBuf::from("/Applications/Bios.app")), Some(INTEL));
        let said = intel.cannot_install.unwrap_or_default();
        assert!(said.contains("no file for this machine"), "{said}");
        assert!(said.contains("bios-0.2.0-"), "it names the file that is missing: {said}");
    }

    /// On Windows an installed copy installs a new version itself. One that is not installed is
    /// told the command that installs Bios, which an agent reads as `cannot_install_because` and
    /// can repeat to the person.
    #[test]
    fn a_pc_installs_the_new_version_itself_and_a_copy_that_is_not_installed_says_how() {
        const PC: Platform = Platform { os: Os::Windows, arch: Arch::X64 };

        let r = release("v0.2.0", &[&windows_asset_name("0.2.0"), "SHA256SUMS.txt"]);
        let check = summarize(Some(&r), "0.1.0", Ok(PathBuf::from(r"C:\Users\me\AppData\Local\Programs\bios")), Some(PC));
        assert!(check.newer, "a new version is found on Windows like anywhere else");
        assert_eq!((check.latest.as_deref(), check.cannot_install), (Some("0.2.0"), None));

        let dir = tempfile::tempdir().unwrap();
        let loose = portable::install_folder_of(&dir.path().join("bios.exe"));
        let said = summarize(Some(&r), "0.1.0", loose, Some(PC)).cannot_install.unwrap_or_default();
        assert!(said.contains("install.ps1") && said.contains("irm "), "it names the command that installs Bios: {said}");
    }

    /// The helper that opens the window again on Windows: hidden PowerShell, told the process to
    /// wait for and the program to start through its environment, and without a pretend version.
    #[test]
    fn the_window_is_reopened_on_windows_by_a_helper_that_waits_for_it() {
        let folder = Path::new("C:/Users/me/AppData/Local/Programs/bios");
        let cmd = reopen_command(Path::new("C:/Windows"), 4242, folder);
        assert!(cmd.get_program().to_string_lossy().ends_with("powershell.exe"));
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args.last().map(String::as_str), Some(REOPEN_SCRIPT));
        assert!(REOPEN_SCRIPT.starts_with("Wait-Process") && REOPEN_SCRIPT.contains("Process]::Start("), "it waits, then starts");
        let env = |key: &str| cmd.get_envs().find(|(k, _)| *k == key).map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()));
        assert_eq!(env("BIOS_REOPEN_PID"), Some(Some("4242".into())));
        assert_eq!(env("BIOS_REOPEN_PROGRAM"), Some(Some(folder.join("bios.exe").to_string_lossy().into_owned())));
        assert_eq!(env("BIOS_PRETEND_VERSION"), Some(None), "a pretend version lasts one run");
        assert_eq!(cmd.get_current_dir(), Some(folder));
    }

    /// Bios 0.1.17's `SHA256SUMS.txt` as published, with a line that names no plain file.
    const SUMS: &str = "88560645450756fd6f98f65677ee8d55c9f6381e8c36a90d857fa05ae552f420  bios-0.1.17-macos-universal.dmg
a2aceb7df4fce33dcab21d9fac9c82100a0e2f451f92afcfd2e4cd7be745cf4a  bios-0.1.17-windows-x64-portable.zip
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  ../elsewhere.dmg
";

    #[test]
    fn a_release_is_known_from_its_tag_and_sha256sums_alone() {
        const PC: Platform = Platform { os: Os::Windows, arch: Arch::X64 };
        let r = release_from_sums("v0.1.17", SUMS);
        assert_eq!((r.tag.as_str(), r.version_label().as_str(), r.repo.as_str()), ("v0.1.17", "0.1.17", REPO));
        assert_eq!(r.html_url, format!("https://github.com/{REPO}/releases/tag/v0.1.17"));
        let names: Vec<_> = r.assets.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            ["bios-0.1.17-macos-universal.dmg", "bios-0.1.17-windows-x64-portable.zip", "SHA256SUMS.txt"],
            "a line that is not a plain file is left out"
        );
        assert_eq!(
            r.sums_asset().map(|a| a.url.as_str()),
            Some(format!("https://github.com/{REPO}/releases/download/v0.1.17/SHA256SUMS.txt").as_str())
        );

        let dmg = pick(&r, ARM).unwrap();
        assert_eq!(dmg.url, format!("https://github.com/{REPO}/releases/download/v0.1.17/bios-0.1.17-macos-universal.dmg"));
        assert_eq!(dmg.sha256.as_deref(), Some("88560645450756fd6f98f65677ee8d55c9f6381e8c36a90d857fa05ae552f420"));
        assert_eq!(pick(&r, INTEL), Some(dmg), "the universal image serves both Macs");
        let zip = pick(&r, PC).unwrap();
        assert_eq!(zip.url, format!("https://github.com/{REPO}/releases/download/v0.1.17/bios-0.1.17-windows-x64-portable.zip"));
        assert_eq!(zip.sha256.as_deref(), Some("a2aceb7df4fce33dcab21d9fac9c82100a0e2f451f92afcfd2e4cd7be745cf4a"));
        for asset in [dmg, zip] {
            assert!(craft_update::install::check_download_link(&APP, &r, asset).is_ok(), "{} is downloaded like any release's file", asset.name);
        }

        let check = summarize(Some(&r), "0.1.16", Ok(PathBuf::from("/Applications/Bios.app")), Some(ARM));
        assert!(check.newer);
        assert_eq!((check.latest.as_deref(), check.cannot_install), (Some("0.1.17"), None));
        assert_eq!(check.page, r.html_url);
    }

    #[test]
    fn the_newest_tag_is_where_releases_latest_redirects_and_nowhere_else() {
        let page = |rest: &str| format!("https://github.com/{REPO}/releases{rest}");
        assert_eq!(tag_of_latest(Some(&page("/tag/v0.1.17"))), Ok(Some("v0.1.17".to_string())));
        assert_eq!(tag_of_latest(Some(&page(""))), Ok(None), "nothing published: the list of releases");
        assert_eq!(tag_of_latest(None), Ok(None), "no repository");
        for elsewhere in [
            "https://github.com/someone/else/releases/tag/v9.9.9".to_string(),
            format!("http://github.com/{REPO}/releases/tag/v0.1.17"),
            page("/tag/v0.1.17/../../../someone/else"),
            page("/tag/"),
            page("/tag/v0.1.17?x=1"),
            "https://github.com/login?return_to=%2Fmaxwraae%2Fbios-native".to_string(),
        ] {
            assert!(tag_of_latest(Some(&elsewhere)).is_err(), "{elsewhere} was taken for a release");
        }
    }

    /// The API is asked first, as it carries the notes. github.com's pages are read only when it
    /// is out of requests, out of reach or makes no sense: the cases that left an update stuck.
    #[test]
    fn the_release_pages_are_read_only_when_the_api_cannot_answer() {
        let asked = std::cell::Cell::new(0);
        let pages = || -> Result<Option<Release>, String> {
            asked.set(asked.get() + 1);
            Ok(Some(release_from_sums("v0.1.17", SUMS)))
        };
        let tag = |r: Result<Option<Release>, String>| r.map(|r| r.map(|r| r.tag));

        let api = newest(Ok(Fetched::Body { text: list("v0.2.0", ASSETS), etag: None }), pages).unwrap().unwrap();
        assert_eq!((api.tag.as_str(), api.notes.as_str()), ("v0.2.0", "Faster rows."));
        assert_eq!(newest(Ok(Fetched::NotFound), pages), Ok(None));
        assert_eq!(asked.get(), 0, "an API that answers is believed");

        let from_pages = Ok(Some("v0.1.17".to_string()));
        assert_eq!(tag(newest(Ok(Fetched::RateLimited { reset: Some(1_791_500_000) }), pages)), from_pages);
        assert_eq!(tag(newest(Ok(Fetched::RateLimited { reset: None }), pages)), from_pages);
        assert_eq!(tag(newest(Err("couldn't reach GitHub (dns failed)".into()), pages)), from_pages);
        assert_eq!(tag(newest(Err("GitHub answered HTTP 502".into()), pages)), from_pages);
        assert_eq!(tag(newest(Ok(Fetched::Body { text: "<html>sign in to the network</html>".into(), etag: None }), pages)), from_pages);
        assert_eq!(asked.get(), 5);

        let neither = newest(Ok(Fetched::RateLimited { reset: None }), || Err("couldn't reach github.com (offline)".into())).unwrap_err();
        assert!(neither.contains("limit on requests") && neither.contains("offline"), "it says why both failed: {neither}");
    }

    #[test]
    fn only_this_repositorys_own_release_links_are_downloaded() {
        let r = release("v0.2.0", ASSETS);
        let mut asset = r.assets[0].clone();
        assert!(craft_update::install::check_download_link(&APP, &r, &asset).is_ok());
        asset.url = "https://github.com/someone/else/releases/download/v0.2.0/bios-0.2.0-macos-aarch64.dmg".into();
        assert!(craft_update::install::check_download_link(&APP, &r, &asset).is_err());
    }

    #[test]
    fn a_bundle_is_found_from_the_program_inside_it_and_only_when_it_is_bios() {
        let dir = tempfile::tempdir().unwrap();
        let exe = |id: &str, name: &str| {
            let bundle = dir.path().join(name);
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleShortVersionString</key><string>0.1.0</string></dict></plist>"#
                ),
            )
            .unwrap();
            (bundle.clone(), bundle.join("Contents/MacOS/bios-cli"))
        };
        let (bundle, cli) = exe(BUNDLE_ID, "Bios.app");
        if cfg!(target_os = "macos") {
            assert_eq!(bundle_of(&cli).unwrap(), bundle);
        }
        let (_, other) = exe("com.example.bios", "BIOS.app");
        assert!(bundle_of(&other).unwrap_err().contains("is not Bios"));
        assert!(bundle_of(Path::new("/work/target/release/bios")).unwrap_err().contains("rather than from an installed Bios.app"));
    }
}
