//! `cargo xtask licences`: Bios may be shipped on its own terms, and says whose work it carries.
//!
//! Two questions, both answered against the real dependency graph rather than against anyone's
//! memory of it:
//!
//! 1. **May Bios be distributed at all?** `deny.toml` holds the house licence allowlist and the
//!    named exceptions beyond it. A crate arriving under anything else fails here, on the day it
//!    arrives, instead of during a buyer's audit a year later. The same file pins the three git
//!    origins Bios is allowed to build from, so a dependency appearing from a fourth is a
//!    finding.
//! 2. **Does Bios credit what it is built from?** Apache-2.0 and the MIT licence both ask that
//!    their notices travel with what is distributed. `THIRD-PARTY.md` is generated from the
//!    graph, so the check is whether the file on disk still matches it. A stale file fails.
//!
//! Both need tools that are not part of the Rust toolchain, so this says how to get them rather
//! than failing with "command not found".

use std::path::Path;
use std::process::Command;

const TOOLS: &str = "brew install cargo-deny cargo-about  (or: cargo install cargo-deny cargo-about)";

/// The generated file of notices, at the root of the repository.
pub const NOTICES: &str = "THIRD-PARTY.md";

pub fn run(root: &Path) -> Result<(), String> {
    policy(root)?;
    notices(root)
}

/// Every dependency's licence is one Bios may ship, and every source is one it may build from.
fn policy(root: &Path) -> Result<(), String> {
    let out = tool("cargo-deny")?
        .current_dir(root)
        .args(["check", "licenses", "bans", "sources"])
        .output()
        .map_err(|e| format!("cargo-deny could not start: {e}"))?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "a dependency's licence or source is outside the policy in deny.toml:\n\n{}\n\
             Add a named exception there if it is one Bios may ship, or drop the dependency.",
            summarise(&text)
        ));
    }
    println!("licences: every dependency is within deny.toml");
    Ok(())
}

/// `THIRD-PARTY.md` still says what the dependency graph says.
fn notices(root: &Path) -> Result<(), String> {
    let out =
        tool("cargo-about")?.current_dir(root).args(["generate", "about.hbs"]).output().map_err(|e| format!("cargo-about could not start: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo-about failed:\n{}", String::from_utf8_lossy(&out.stderr)));
    }
    let fresh = String::from_utf8(out.stdout).map_err(|e| format!("cargo-about wrote text that is not UTF-8: {e}"))?;
    let path = root.join(NOTICES);
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
    if on_disk == fresh {
        println!("licences: {NOTICES} matches the dependency graph");
        return Ok(());
    }
    if std::env::var_os("BIOS_WRITE_NOTICES").is_some() {
        std::fs::write(&path, &fresh).map_err(|e| format!("writing {NOTICES}: {e}"))?;
        println!("licences: {NOTICES} rewritten");
        return Ok(());
    }
    Err(format!(
        "{NOTICES} no longer matches the dependencies. Rebuild it with:\n\n    \
         BIOS_WRITE_NOTICES=1 cargo xtask licences\n\n\
         and commit the result, so what Bios ships still credits what it is built from."
    ))
}

/// A cargo subcommand, or a message saying how to install it.
fn tool(name: &str) -> Result<Command, String> {
    let found = Command::new(name).arg("--version").output().is_ok_and(|o| o.status.success());
    if !found {
        return Err(format!("{name} is not installed. The licence checks need it:\n\n    {TOOLS}"));
    }
    let mut c = Command::new(name);
    // Both are cargo subcommands: invoked directly they still expect their own name first.
    c.arg(name.trim_start_matches("cargo-"));
    Ok(c)
}

/// The lines of a cargo-deny report that name what was rejected, without the dependency trees.
fn summarise(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("error[") || l.trim_start().starts_with("┌─")).take(40).collect();
    if lines.is_empty() { text.lines().take(20).collect::<Vec<_>>().join("\n") } else { lines.join("\n") }
}
