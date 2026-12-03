//! `bios`, the window. Everything it does is in the library beside this file, so that
//! `examples/snapshot.rs` can draw the same window without one.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
// On Windows a console-subsystem program opens a console window of its own, which would sit
// behind Bios for as long as it runs. The window is the only program here that takes this: text
// belongs to `bios-cli`, which ships beside it and stays a console program on purpose, so
// `--help` and `--shot`'s complaints are still read there. A parent that pipes our output (a
// test, a shell substitution, `cargo xtask smoke`) receives it either way.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> eframe::Result {
    bios::run()
}
