# Start here

Bios is a native Rust workspace: a window, a command line, and an MCP server over one command
registry. If you have just cloned this repository and want to make a change, this is the whole of
what you need before the longer house rules in [AGENTS.md](AGENTS.md).

## Build, test, run

```sh
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"   # cargo/rustc are not on PATH by default on this Mac

cargo xtask ci         # THE GATE: fmt --check, clippy -D warnings, every test, the xtask tests, assets, layers
cargo xtask app        # builds dist/Bios.app; it does not install it
cargo xtask smoke      # the built programs answer for themselves: CLI, a real MCP conversation, Tm, the window drawing
cargo xtask export-public <empty-dir>   # the public tree, checked, as a new repository with one commit
cargo run -p bios --example snapshot    # draws every screen offscreen to target/snapshots/ — look at them
```

Three things that cost people an afternoon if they are not said out loud:

- **`cargo test` does not rebuild `target/debug/bios-cli`.** Run `cargo build -p bios-cli` before
  running evidence against it, or the binary is the one from before your change.
- **Never run Bios on a person's own settings.** `BIOS_CONFIG_DIR` moves the window's `config.toml`
  *and* `recents.json`; without it, `bios-cli mcp` with no folder serves the projects the person
  actually has open. Set `BIOS_CONFIG_DIR`, `HOME` and `TMPDIR` to scratch folders, copy the project
  you need into one, and check afterwards that the real folder was not written.
- **Never write over `/Applications/Bios.app`.** That is the installed copy a person is working in.

## Where things are

| You want to | Go to |
|---|---|
| See or add a command | `crates/bios-engine/src/commands/` — one file per group, one `COMMANDS` list each; the groups are listed in `commands/mod.rs` |
| Change the sequence model, file formats or DNA maths | `crates/bios-core/src/` |
| Change where bases, lanes and labels sit | `crates/bios-layout/src/` |
| Change a project on disk, identity or history | `crates/bios-project/src/` |
| Change the MCP server or its instructions | `crates/bios-mcp/src/` |
| Draw something | `crates/bios-ui/src/` (the only crate that may use egui) |
| Change the window or the command line | `apps/bios/`, `apps/bios-cli/` |
| Change a check | `xtask/src/` |
| See what a command promises, or what a plugin is | `CONTRACT.md` — generated, never hand-edited |

## The one rule of the design

**Everything Bios can do is a command.** The window, the command line, MCP and the change log all go
through one command registry in `bios-engine`. A feature that exists only as a button, or only as an
MCP tool, is a bug.

## The frozen interface

`CONTRACT.md` is the contract with everyone outside this repository: the file format, the command
names and parameters, the plugin manifest, the boundary list, and the version promise. It is
generated from the registry by `bios-cli contract [folder]`, with `commands.json` beside it, and
`cargo xtask ci` fails when the checked-in copies no longer match the code. Treat it as frozen:
adding a command, a parameter or a manifest field is fine; removing or renaming one is not, and
neither is changing what a `read` command does. Those wait for a new contract version, are announced
in the release notes, and the old one keeps working for a release.

## Add a command

1. Write the change as a function over a `Construct` in `crates/bios-engine/src/commands/<group>.rs`,
   and add a `CommandSpec` to that file's `COMMANDS`: its name, a description written for an agent
   that has never seen Bios, and its parameters.
2. If it edits a construct, go through `Session::edit` — that checks the version, saves and
   journals. A command that writes any other way is a bug.
3. Add a test in `crates/bios-engine/tests/` that calls it through `Session::execute`.
4. Add a command whose group is new to `commands/mod.rs::ALL`, and give it a layer in
   `xtask/src/layers.rs` if it needs a new crate.
5. Run `bios-cli contract .`, then `cargo xtask ci`.

## Add to Bios without changing it

A plugin is a folder with `bios-plugin.json` beside its files: enzyme data, or an MCP server whose
tools appear in the person's own agent. **Bios runs no plugin code.** The manifest, where plugins
live, and how they are installed are in `CONTRACT.md`; `bios-cli plugin add/list/remove` does the
work. The command registry is the only extension surface inside the program, and plugins are the way
not to need it.

## Correctness comes from recorded answers

A wrong melting temperature or a missed cut site costs someone weeks at the bench, so DNA maths and
file reading are pinned to recorded answers under each crate's `tests/fixtures/`. Ported code keeps
the original's numbers. Do not change a recorded answer to make a test pass: if an answer is wrong,
say so and show why.
