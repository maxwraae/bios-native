//! The whole update on a PC, for real, against a release served from 127.0.0.1: download,
//! checksum, unpack, and the swap over an installed copy while one of its programs runs, which is
//! the part Windows makes hard. It needs the two programs built for release, zipped here the way
//! `cargo xtask release` zips them, so it runs only when asked (CI's Windows job does):
//!
//! ```powershell
//! cargo build --release -p bios -p bios-cli
//! $env:BIOS_UPDATE_TEST_PROGRAMS = "$PWD\target\release"
//! cargo test -p bios-update --features local-mirror --test windows_release -- --ignored
//! ```
#![cfg(all(feature = "local-mirror", windows))]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use bios_update::portable::{self, PROGRAMS, WORK};
use craft_update::{Asset, Http, Paths, Release};
use sha2::{Digest, Sha256};

/// Serves `bytes` for every request, on a port of its own.
fn serve(bytes: Vec<u8>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let mut stream = stream;
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
            let _ = stream.write_all(&bytes);
        }
    });
    port
}

/// The release's zip, made from `programs` as `cargo xtask release` makes it: with Windows's own
/// `tar`, the two programs named at its root.
fn zip_of(programs: &Path, zip: &Path) {
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\tar.exe");
    let made = Command::new(tar).args(["-a", "-c", "-f"]).arg(zip).arg("-C").arg(programs).args(PROGRAMS).status().unwrap();
    assert!(made.success(), "tar made the zip");
}

/// An older copy, installed in a folder of its own: the same programs with bytes added at their
/// end, which Windows ignores when it runs them, and a file of the person's beside them.
fn old_copy(programs: &Path, dir: &Path) -> PathBuf {
    let folder = dir.join(r"Programs\bios");
    std::fs::create_dir_all(&folder).unwrap();
    for program in PROGRAMS {
        let mut bytes = std::fs::read(programs.join(program)).unwrap();
        bytes.extend_from_slice(b"an older copy");
        std::fs::write(folder.join(program), bytes).unwrap();
    }
    std::fs::write(folder.join("notes.txt"), "mine").unwrap();
    folder
}

fn release(name: &str, version: &str, port: u16, sha: String, size: u64) -> (Release, Asset) {
    let asset = Asset { name: name.to_string(), size, url: format!("http://127.0.0.1:{port}/{name}"), sha256: Some(sha) };
    let release = Release {
        tag: format!("v{version}"),
        version: craft_update::parse_version(version),
        assets: vec![asset.clone()],
        repo: bios_update::REPO.to_string(),
        ..Release::default()
    };
    (release, asset)
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    std::fs::read(a).unwrap() == std::fs::read(b).unwrap()
}

/// What is in a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
#[ignore = "needs the release programs: see the file's notes"]
fn a_release_served_locally_replaces_the_programs_while_one_of_them_runs() {
    let programs = PathBuf::from(std::env::var("BIOS_UPDATE_TEST_PROGRAMS").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let name = bios_update::windows_asset_name("9.9.9");
    let zip = dir.path().join(&name);
    zip_of(&programs, &zip);
    let bytes = std::fs::read(&zip).unwrap();
    let (size, sha) = (bytes.len() as u64, format!("{:x}", Sha256::digest(&bytes)));
    let port = serve(bytes);
    let http = Http::new("Bios-test/0").unwrap();
    let paths = Paths::under(&dir.path().join("updater"));
    let config = dir.path().join("config");
    let folder = old_copy(&programs, dir.path());

    // The old command line runs from the folder as an agent's connection does: an MCP server
    // waiting for its next message. Windows will not let it be written over now.
    let mut running = Command::new(folder.join("bios-cli.exe"))
        .arg("mcp")
        .env("BIOS_CONFIG_DIR", &config)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(running.try_wait().unwrap().is_none(), "the old program is running");
    let held = std::fs::OpenOptions::new().write(true).open(folder.join("bios-cli.exe"));
    assert!(held.is_err(), "a running program cannot be opened to be written over, which is why the update renames");

    // A download that is not the published file installs nothing.
    let (wrong, wrong_asset) = release(&name, "9.9.9", port, "0".repeat(64), size);
    assert!(bios_update::install_release(&wrong, &wrong_asset, &folder, &http, &paths).is_err());
    for program in PROGRAMS {
        assert!(!same_bytes(&folder.join(program), &programs.join(program)), "{program} is still the old one");
    }

    let (release, asset) = release(&name, "9.9.9", port, sha, size);
    let placed = bios_update::install_release(&release, &asset, &folder, &http, &paths).unwrap();
    assert_eq!(placed, folder, "the new copy goes where the old one was");
    for program in PROGRAMS {
        assert!(same_bytes(&folder.join(program), &programs.join(program)), "{program} is the release's");
    }
    assert_eq!(std::fs::read_to_string(folder.join("notes.txt")).unwrap(), "mine", "the person's file stays");
    assert!(running.try_wait().unwrap().is_none(), "the old program ran on through the update");

    // The new program answers, from where the old one was.
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let said = Command::new(folder.join("bios-cli.exe"))
        .arg("run")
        .arg(&project)
        .args(["sequence_stats", r#"{"sequence":"ATGGTGAGCAAGGGCGAGGAGCTG"}"#])
        .env("BIOS_CONFIG_DIR", &config)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&said.stdout);
    assert!(out.contains("64.7"), "the new bios-cli.exe gives the known melting temperature: {out}{}", String::from_utf8_lossy(&said.stderr));

    // Once the old program has ended, a start removes what was set aside, and nothing else is
    // left behind.
    drop(running.stdin.take());
    running.wait().unwrap();
    portable::clean_up(&folder);
    assert_eq!(names(&folder.join(WORK)), ["lock"]);
    assert_eq!(names(&folder), [WORK, "bios-cli.exe", "bios.exe", "notes.txt"]);
}
