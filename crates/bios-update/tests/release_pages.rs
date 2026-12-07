//! The route that uses none of GitHub's API allowance, for real: the newest release read from
//! github.com's pages, its disk image downloaded from the release, checked against its line in
//! `SHA256SUMS.txt` and installed over an older copy in a folder of its own. It needs the network
//! and downloads the release, so it runs only when asked:
//!
//! ```sh
//! cargo test -p bios-update --test release_pages -- --ignored
//! ```
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use craft_update::{Http, Paths, Platform};

fn version_of(bundle: &Path) -> String {
    let out = Command::new("/usr/bin/defaults").arg("read").arg(bundle.join("Contents/Info")).arg("CFBundleShortVersionString").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// An older Bios as an update sees one: a bundle with Bios's id at version 0.0.1.
fn old_copy(dir: &Path) -> PathBuf {
    let bundle = dir.join("Applications/Bios.app");
    std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    std::fs::write(
        bundle.join("Contents/Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{}</string><key>CFBundleShortVersionString</key><string>0.0.1</string></dict></plist>"#,
            bios_update::BUNDLE_ID
        ),
    )
    .unwrap();
    bundle
}

#[test]
#[ignore = "needs network access; downloads the newest release from github.com"]
fn the_newest_release_read_from_the_release_pages_installs_over_an_older_copy() {
    let http = Http::new("Bios-test/0").unwrap();
    let release = bios_update::newest_from_pages(&http).unwrap().expect("a release is published");
    let dir = tempfile::tempdir().unwrap();
    let bundle = old_copy(dir.path());
    let here = Platform::current().unwrap();
    let check = bios_update::summarize(Some(&release), "0.0.1", bios_update::bundle_of(&bundle.join("Contents/MacOS/bios-cli")), Some(here));
    assert!(check.newer && check.cannot_install.is_none(), "{check:?}");

    let asset = bios_update::pick(&release, here).unwrap();
    let paths = Paths::under(&dir.path().join("updater"));
    let placed = bios_update::install_release(&release, asset, &bundle, &http, &paths).unwrap();
    assert_eq!(placed, bundle, "the new copy goes where the old one was");
    assert_eq!(version_of(&bundle), release.version_label());
    assert!(bundle.join("Contents/MacOS/bios-cli").is_file());
}
