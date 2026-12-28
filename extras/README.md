# extras/ — parked features, not part of the editor

Bios is one plain editor: a project is a folder, a plasmid is a file, there is one editor view,
and the command registry (`bios-cli commands`, the MCP tools) is the extension surface. Four
features that each carried a data model of their own were taken out of the app and the command
line on the `kernel-cut` branch and parked here, whole, so they can come back as the first
optional plugin rather than be rewritten.

Nothing in this folder is built, tested or shipped. It is excluded from the workspace
(`exclude = ["extras"]` in the root `Cargo.toml`) and nothing in `crates/`, `apps/` or `xtask/`
refers to it. Every file was moved with `git mv`, so `git log --follow` shows its history.

## What is here

| Parked | Commands (53) | Where it lives now | Where it came from |
|---|---|---|---|
| **Verification** — reads mapped against maps, samples, calls | `map_reads`, `create_verification`, `verify_order`, `list_verifications`, `read_verification`, `rename_verification`, `delete_verification`, `add_verification_map`, `change_verification_map`, `add_reads`, `place_samples`, `match_samples`, `remove_sample`, `run_verification`, `rerun_alignment`, `read_alignment`, `call_sample`, `delete_alignment`, `copy_picks`, `export_alignment` (20) | `engine/src/commands/verify.rs`, `engine/src/{verify,mapping,no_mapping}.rs`, `crates/bios-mapper/` (the read mapper), `ui/bios-ui/verify_*.rs`, `ui/app/verify.rs` | `crates/bios-engine/…`, `crates/bios-mapper`, `crates/bios-ui/src/`, `apps/bios/src/` |
| **Build and jobs** — build folders, designs, order tables, cloning plans | `list_build_folders`, `read_build_folder`, `set_build_opening`, `design_builds`, `build_plasmids`, `list_designs`, `drop_design`, `build_order_table`, `list_methods`, `check_method`, `plan_cloning`, `list_jobs`, `read_job`, `freeze_job`, `save_order_sheet`, `read_order`, `create_build`, `add_build_line`, `add_build_lines`, `remove_build_line`, `change_build`, `plan_job` (22) | `engine/src/commands/{build,plan,job}.rs`, `ui/bios-ui/{build_console,build_folder,build_front,build_nav,build_stage,job_panel}.rs`, `ui/app/build.rs` | same pattern |
| **Sharing and sync** — a project kept in step with a Bios server | `sharing_status`, `server_projects`, `share_project`, `join_shared_project`, `sync_project`, `settle_conflict` (6) | `engine/src/commands/share.rs`, `crates/bios-sync/` | `crates/bios-engine/…`, `crates/bios-sync` |
| **Sign-up** — news sign-up, Google sign-in, the account on this computer | `sign_up_for_news`, `sign_up_with_google`, `check_sign_in`, `account_status`, `sign_out` (5) | `engine/src/commands/join.rs`, `engine/src/join.rs`, `ui/bios-ui/signup.rs`, `ui/app/signup.rs`, `project/account.rs` | `crates/bios-engine/…`, `crates/bios-project/src/account.rs`, the window |

Tests went with their features: `engine/tests/`, `ui/app/tests/`, and the crates' own `tests/`.
Tests that covered both a kept and a parked feature were split: the kept half stays in the
kernel, the parked half is in `ui/app/tests/*_parts.rs` and `*_with_*.rs`.

`ui/app/glue_from_app.rs` holds the wiring cut out of the window (`apps/bios/src/lib.rs`,
`editor.rs`, `modes.rs`, `snapshot.rs`, `oligos.rs`): the Build and Verify places, the sidebar's
build and verification lists, the Share menu, the sign-up sheet on first launch, the drop
handling for reads and inserts, the `--build-*`/`--verify-open`/`--place` picture flags. Each
block names the file it came from. It does not compile on its own; it is what a plugin has to
put back.

## What stayed in the kernel on purpose

These are hooks a plugin would use, kept because they cost nothing when unused:

- `bios_project::FolderMeta` (`folder.json`, typed folders). The kernel writes none and the
  sidebar shows every folder as a plain folder, including ones an older Bios typed as builds or
  verifications; the API is generic and is what Build and Verify stored their records in.
- `bios_ui::sidebar::Place` (one variant, `Edit`), the dock, the editor shelves per place, and
  the intro-sheet machinery: the shape for a plugin to add a place.
- `bios_ui::map::Overlay` bands/dim and `rows::Join`: the editor passes empty ones; Build drew a
  planned assembly over the parent with them.
- The island's `Press::Stop` / `Press::Open` buttons and progress line (Build's designs and
  Verify's runs used them).
- `bios_core::build`, `bios_core::verify`, `bios_core::plan` and `bios_core::reads`: pure DNA
  maths. `digest.rs` (`find_openings`) uses `bios_core::build`'s enzyme options and
  `compare_plasmids` uses `bios_core::verify::grouped`, so the core crate was left whole.
- The theme's `place_build` / `place_verify` colours and `intro::BUILD` / `intro::VERIFY`
  sheet texts are not shown anywhere now.

## Does this code still compile?

Two parts, answered separately:

- **The crates** (`bios-mapper`, `bios-sync`): yes, whole, against the kernel as it now stands.
  Checked with a throwaway workspace (`members = ["crates/bios-sync", "crates/bios-mapper"]`, one
  line of path dependencies changed) outside this repository: `cargo check --workspace` finishes
  clean. Nothing in them was touched by the cut.
- **The engine command files and the window modules**: no, not on their own. They name things on
  `Session` (`mapper`, `control`, `execute_with`, `Server`, `joiner`, `browser`, `account_file`)
  and modules in `commands/mod.rs` that no longer exist, because that wiring is the part that was
  cut *out of the kernel*. `ui/app/glue_from_app.rs` is the same: reference material, one block
  per place it came from.

That is the parked state the brief asked for, and the two crates being checkable is the part that
could have rotted. Nothing here is compiled by `cargo xtask ci`.

## Bringing one back

The plugin design is not decided. The smallest path back for any one feature:

1. Move its crate(s) back under `crates/` (or depend on them by path) and add them to
   `xtask/src/layers.rs` (`bios-mapper` was layer 1, `bios-sync` layer 3).
2. Put its `engine/src/commands/<x>.rs` back under `crates/bios-engine/src/commands/`, add
   `mod <x>;` and `<x>::COMMANDS` to `commands/mod.rs`, and restore what it needs on `Session`
   (Verify: `mapper`, `control`, `execute_with`; sharing: `Server`, `server_from`, `with_server`;
   sign-up: `joiner`, `browser`, `account_file`, and `join::PERSONS` in `is_for_agents`). The
   removed lines are in the `kernel-cut` commit's diff of `crates/bios-engine/src/lib.rs`.
3. Its tests from `engine/tests/` go back under `crates/bios-engine/tests/`.
4. For the window: its `ui/` modules, then the matching blocks from `glue_from_app.rs`.

A real plugin boundary would replace steps 2–4 with registering a group of `CommandSpec`s and a
place from outside the kernel; `commands::ALL` being a static slice is the first thing that would
have to change.

## The AGENTS.md section on typed folders, as it stood before the cut

## A folder that means something

Most folders are organisation and know nothing about themselves. A folder a feature made is not:
a build folder is one backbone opened one way, a verification folder is one submission measured
against its maps. Such a folder carries a record and a drawer of its own, inside the folder it
describes, so that renaming or moving it carries them along at no cost:

```text
<folder>/.bios/folder.json        its type, when it was made, and what that type remembers
<folder>/.bios/<dir>/<name>.json  one item of that type, too big to ride on the record
```

`FolderMeta` is `{ v, kind, created_at, data }`, written flat into `folder.json` so the file reads
the way the Bios web app writes it (`{"v":1,"type":"build","createdAt":...,...}`). The kind is a
string and `data` is free JSON: `bios-project` knows a folder has a type, never what a build or a
verification is. A new kind of folder is new commands in `bios-engine` and nothing in this crate.

```rust
project.write_folder_meta(folder, &FolderMeta::new("verification", data))?;
let meta = project.folder_meta(folder)?;      // None for an ordinary folder, and for a damaged record
let typed = project.folder_metas()?;          // every folder that has one
project.write_folder_file(folder, &item_file_name("runs", name, "run"), &json)?;
project.folder_file(folder, name)?;           // None when it was never written
project.folder_files(folder, "runs")?;        // the names in one drawer directory, sorted
project.remove_folder_file(folder, name)?;
```

A drawer name is minted, never typed: one directory deep at most, and `item_file_name` turns an
item's own name into one — a slug kept honest by a digest of the original, so two names that clean
up alike cannot overwrite each other and writing the same item again replaces its own file.

