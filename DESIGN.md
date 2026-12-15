# How Bios looks

Bios is a calm, white workspace like Notion: a white page on a soft grey ground, ink text,
hairlines instead of boxes, one bold sans, and colour only where it means something. This file is
the short version of its design for anyone, person or agent, changing the interface. AGENTS.md has
the rules for the code; this has the rules for the look.

Every value below lives in one place, `theme::TOKENS` in `crates/bios-ui/src/theme.rs`. Draw with
the tokens, never with a number or a colour written at the call site. A value the tokens do not
have yet is added there, with a line saying what it is for, and used from there.

After any change to the interface, run the snapshots and look at them:

```
cargo run -p bios --example snapshot            # every main screen
cargo run -p bios --example snapshot -- edit    # only the ones named
```

It draws each main screen offscreen with sample data (no window opens) and writes
`target/snapshots/<screen>.png`, at 1440 × 900 points and two pixels to the point. The screens
are `projects`, `projects-empty` (no project opened yet), `edit`, `edit-feature`, `contents` (the
Contents panel open, lacZ alpha chosen), `contents-enzymes` (Contents turned into the enzymes: up to
twice on the map, PvuII pressed), `dots-menu` (the editor's "•••" menu), `changes`, `build`,
`build-front` (Build with no build open), `verify`, `settings`, `sidebar`
(Edit's list with folders, an empty folder and long names), `builds`, `verifications`,
`sidebar-shut` (folders shut, with their counts), `deleted` (Recently deleted, empty) and
`sidebar-away` (the sidebar put away), `search` (the Search palette with finds), `hover` (the
pointer on a plasmid's row), `new-menu` (New's menu open), `dock-build` (Build with no build open,
the dock at the foot), `dock-verify` (Verify, the dock at the foot), `project-menu` (the
project's name pressed: its menu of recent projects), and the island's states: `island-rest`,
`island-typing` ("eco" typed), `island-sequence` (bases typed, Close), `island-match` ("Match 3
of 4" with the bases searched over the plasmid's), `island-selection` and `island-agent` (an
agent's change with Show and Undo); what each shows
is in `apps/bios/src/snapshot.rs`. For a refactor that should change nothing, keep the pictures
from before and compare them with the ones after: they should match pixel for pixel (Changes prints
the time, so its clock differs).
are `projects`, `edit`, `edit-feature`, `edit-map-only` and `edit-rows-only` (the divider dragged
to the floor and to the top), `changes`, `build`, `verify`, `settings`, `sidebar` (Edit's list
with folders, an empty folder and long names), `builds`, `verifications`, `sidebar-shut` (folders
shut, with their counts), `deleted` (Recently deleted, empty) and `sidebar-away` (the sidebar put
away), `search` (the Search panel with finds), `hover` (the pointer on a plasmid's row) and
`new-menu` (New's menu open); what each shows is in `apps/bios/src/snapshot.rs`. For a refactor
that should change nothing, keep the pictures from before and compare them with the ones after:
they should match pixel for pixel (Changes prints the time, so its clock differs).

## Spacing

Gaps, padding and insets come from one scale, in points (`TOKENS.space`):

| Token | Points | Where it is used now |
|---|---|---|
| `xxs` | 2 | the tightest air: the window menu bar's inset above and below, the plasmid title's line, the foot of the sidebar's list, a binder card's rows |
| `xs` | 4 | a sidebar row's inset in its column, a menu's inner margin, a chip's padding |
| `sm` | 6 | between the window's cells (`--gap`), the map's tool buttons, sidebar sections, a sheet's buttons |
| `md` | 8 | between a sheet's rows, a card's sides, the window menu bar's sides |
| `lg` | 12 | a sheet's padding, the top of a card, a small button's sides |
| `xl` | 16 | a page's or a panel's padding: a build folder, Verify's front page, the map's corner tools |
| `xxl` | 20 | the build stage's padding |

New work spaces things with these steps and nothing in between. Some places keep a value off the
scale, measured long ago: the sidebar's 13-point indent a level (`tree_indent`), a button's
15-point sides (`button_x`), and the feature, primer and binder cards' own paddings, among others.
Each is a named field of `TOKENS.space`, below the scale, saying where it applies. Do not reuse a
named one for something new, and do not add another: pick a step.

Spacing here means padding, margins, gaps and indents. Where something is placed by hand in drawing
code (an offset like `rect.left() + 10.0` that lines a glyph up in a row), the number still sits at
the call site; move it to the tokens when you touch it.

## Type

One face: Instrument Sans, set at Bold for every title; SF Mono for the sequence and for numbers
that line up. Nothing else. The interface is set in three sizes (`TOKENS.text`), with one title
size over them:

| Token | Points | For |
|---|---|---|
| `small` | 12 | labels, captions, counts, numbers in mono |
| `ui` | 13 | controls, secondary text, menus |
| `body` | 15 | names, lists, fields, anything read as prose |
| `title` | 30 | a page's title, Bold: Projects, a plasmid's name, a build's folder, a settings section |

Most of what you read is 13 to 15. Emphasis is weight, not size or colour: Book (550) for a
selected row or a button, Semibold (600) for a name that heads something, Bold (700) for a title.
A column's head is Bold at a smaller title (`title_xs` 20 over Settings' list, `title_sm` 22 over
Changes). The sidebar's rows are 15 (`TOKENS.sidebar.text`) and the project's name over them 22
Bold (`sidebar.title`). Words of two sizes on one line (a label and its value, a heading and the
note opposite it) share a baseline, not a top.

`TOKENS.text` holds other sizes as well (9.5 to 44), each named for where it is used. They are not
part of the scale and new work does not use them.

**The sequence rows keep their own sizes** (`TOKENS.rows`): a base's letter 13, amino acids,
primers and cut names 11, a feature's name on its bar 10, the ruler 9.5. The interface's scale can
move without a letter in the rows moving; never point the rows at `TOKENS.text`.

## Colour

White like Notion, with the contrast kept high. There is one accent, and it is ink:
`TOKENS.color.accent`, #2c2c2b. A primary button is ink with white text; selection, emphasis and
focus are ink or weight. Everything else is neutral:

| Token | Value | For |
|---|---|---|
| `cell` | #ffffff | the page: the editor, a card, a sheet |
| `canvas`, `rail_ground` | #f8f8f7 | the sidebar and the tab strip, the ground around the page |
| `float` | #ffffff | what floats over the page: a menu, a popover |
| `cell_sunken`, `welcome` | #f4f4f2 | a well inside a white page, the welcome panel |
| `row_hover` | #f0f0ee | a row under the pointer |
| `row_active` | #eaeae8 | the open row |
| `cell_hover`, `cell_active` | #ececea, #e3e3e1 | a control under the pointer, a chip chosen on a white group |
| `ink` | #2c2c2b | text |
| `glyph` | #41413f | an icon beside words in full ink |
| `muted` | #6b6a66 | what is secondary |
| `hairline` | #e9e9e7 | the line between two areas |
| `hairline_strong` | #dad9d6 | a ghost button's ring, the divider's grip at rest |

Divide with a hairline, not a box. Colour is kept for meaning, never decoration: a place's own
colour (Edit magenta, Build blue, Verify green) on its icon and tab; a feature's colour by its role
(coding, promoter, regulatory, …); the one blue, `sana_blue`, for the selection on the map and in
the rows; `danger_*`, `info_*` and `warn_*` for what something says about itself. Do not add a
colour to make something stand out; make it heavier, or give it room.

**The sequence rows keep their own inks** (`TOKENS.rows`: `ink` #1d1d1f, `muted` #6e6e73, and
`bar_ground` #f4f3f0, what a feature's bar is thinned towards). The rows are drawn exactly as they
always were; only the ground under them is the page's white. After any change to the tokens,
compare `edit` with the picture from before: the rows may differ in their ground and nothing else.

## The editor

The open plasmid's name stands in the page's top-left corner, Bold at `title`, and under it one
grey line in `body`: "2,686 bp · circular · Cloning vector pUC19", its length, its shape and the
file's own sentence. The line stops short of the map's labels and unrolls under the pointer. A click
on the name retypes it in place, in a white field with the strong hairline round it, as the
project's name is in the sidebar: ⏎ or a press away renames the plasmid (`rename_plasmid`), Escape
leaves it.

The map and the rows share the page, with the divider between them. Dragged, it moves the split
between 12% and 88% of the height they share (`MAP_FRAC_MIN`, `MAP_FRAC_MAX`); dragged on past
either end (`SNAP_FRAC`, 6%) it gives the whole page to the other side (`Focus::Map`,
`Focus::Sequence`) and waits at that edge as a small grip in `hairline_strong`, so it can be seen
and dragged back out. A double click puts the split back at half. The arithmetic is
`bios_layout::pane::drag_split`. Its grip (`grip.size`, a round bar) always stands on the line and
grows and darkens while hovered or dragged (`grip.size_active`); it takes hold `grip.hold` tall, more
than it is drawn, so it is easy to find. A circular plasmid's map squeezed under `RING_MIN_H` is
drawn as a line of the whole plasmid, and becomes the ring again, turned and zoomed as it was, at
`RING_BACK_H` (`FileView::fit_to`); a line chosen in "•••" stays a line.

## The first screen

A first launch opens one screen before the app: the sign-up for news in a column on the left, and
on the right a panel in `welcome`, inset `first_run.panel_inset` and rounded `card`, holding
pUC19's map as the editor draws it (`map::Turning`, as large as `first_run.map` and the panel
allow), then "Welcome to Bios" Bold at `display_lg` and one line in `muted`. Nothing else is on
the panel. The ring turns clockwise, once in 110 seconds, drawn again 20 times a second while the
screen shows it and not at all once it is closed; with the system's Reduce motion on it stands
still. Below `first_run.split_min` points wide the panel is left out and the form stands alone.

The column is `first_run.column` wide and everything in it shares its left edge and its width:
the heading Bold at `display`, one line in `muted`, Continue with Google as a ghost button, a
hairline "or", the two fields with their labels above, Sign Up solid, and Not Now as quiet words
under it. Fields and buttons are `first_run.control_h` high; `label_gap` separates a label from
its field, `row_gap` one control from the next, `group_gap` the groups. The consent line and its
Privacy link sit at the foot of the left half in `small`. The wait for the browser and what came
of a sign-up replace the form in the same column: a heading, a line, one button.

## The sidebar

The sidebar is one column at the window's left edge, on `rail_ground`, with a hairline on its right.
It opens at `TOKENS.sidebar.width` (232) and can be dragged between `min_width` (212) and
`max_width` (420); ⌘⇧\\ puts it away and brings it back. It is just the project you are in. From
the top:

1. **The head band** (`TOKENS.size.head_h`, 46): the window's traffic lights and the panel toggle.
   The rest of the band moves the window. With the sidebar away the toggle stays where it was.
2. **The project's name**, the column's one title: Bold at `sidebar.title`, in the rows' words'
   column (`glyph_x` into a row). Hovering washes it in `row_hover`; a click opens its menu: the
   projects opened lately (the open one checked), All projects…, a rule, and Rename, which retypes
   the name in place (Enter or clicking away renames the project's folder). A project picked there
   opens in the place the window is in.
3. **The place's own list**, filling what is between: the project's folders as sections and their
   plasmids, indented 13 points a level; a search field from eight plasmids on. A list with
   nothing in it says so in one muted sentence in `body`, in the title's column, naming the
   action that fills it ("No runs yet. Press Verify a new run to start one.");
   `session_nav::hint` draws it for every place.
4. **The actions at the foot**, one row each, glyph and words: Edit's New (a menu of New plasmid,
   New folder, Import files…, opening upwards) just above Recently deleted; Build's New build;
   Verify's Verify a new run. Recently deleted shows the deleted plasmids in place of the list and
   stays selected (`row_active`) while it does.

## The dock

Projects, Edit, Build and Verify sit at the foot of the work column, centred in it, like the tabs
at the foot of the Claude app (`dock.rs`, `TOKENS.dock`). The one you are in is a `row_active`
pill as round as it is tall, its icon and its name in Semibold at `dock.text`; the others are their
icons alone in `glyph`, naming themselves (and their chord) on hover. The dock lies on a band of
its column's own ground that fades in over what scrolls under it, and `dock.island_room` above the
band is kept for the island. It is drawn in the editor, on Build and Verify, and on the projects
page, where Projects is lit; there Edit, Build and Verify open the project opened last in that
place, and with no project opened yet they are dimmed (disabled) and say "Open a project first".

Each place remembers where it was left in each project: Edit its tabs and the one in front, Build
the build open, Verify the run open. Opening a project lands in Edit as it was left.

Modelled on the Claude app's sidebar (Max, 2026-12-02). A section's header is its name in `body`
Medium, muted, starting where the plasmids' names do, with the 11-point disclosure chevron
(`sidebar.disclosure`) right after the name (a build's or a verification's folder puts its place's
16-point glyph at `glyph_x` and its name at `words_x`, as Build's and Verify's lists draw it); shut,
it shows how many plasmids it holds at the right end. A plasmid row in Edit is its ring
(`ring.row`) at `glyph_x` and its name at `words_x`: a linear sequence says "linear" in `small` muted at
the row's end, and hovering puts a "···" button there that opens the row's menu.

Every row is one anatomy: a 34-point slot (`TOKENS.sidebar.row`) holding a rounded row inset 4
points from each side (radius `sm`, 8); a 16-point glyph (`sidebar.icon`) 10 points in (`sidebar.glyph_x`); the words
at 14, 36 points in (`sidebar.words_x`). An open folder with nothing in it shows a muted "Empty" in
`ui` on a row of its own at `words_x`, where its plasmids' names would be. A build in Build's list is the same row, in Build's colour, its name at Book when it is the
open one; a build that makes something has the same chevron right after its name, and one that
makes nothing yet has none, as there is nothing to open. Anything in the sidebar that opens and
shuts (a section, a build, a verification, a map with alignments) has that one chevron after its
name, drawn by `session_nav::chevron_after`. A
build's children are rows of the same height one indent in, a dot where the glyph would be, on a
line that hangs from the middle of the build's glyph. Verify's list is the same rows again: a
verification in Verify's colour, with its chevron only when it holds maps; its maps one indent in,
drawn as Edit draws a plasmid; their alignments two indents in, a tone's dot in the glyph's place
and the note in `small` at the right end.

## Rings

Each plasmid shows a tiny ring of its own features (`ring::paint`), in the map's feature colours,
solid, with a faint backbone circle under them; a linear one is a short bar with coloured segments.
The track is `TOKENS.ring.track` (16%) of the ring's size, so it still reads at 16 points. It stands
before the name in the sidebar's rows (`ring.row`), in each tab (`ring.tab`) and on the projects
page (`ring.project`, the plasmid last in front in that project). Rings are worked out when the
project is read (`ring::Rings`, kept by file version), never while drawing.

## Pages

The projects page, and Build's and Verify's pages with nothing open, are drawn with `page`: a title
in Bold at `page.title`, one sentence in `muted` at `page.lead`, soft boxes (`color.soft`, radius
`page.soft_radius`, no outline, never dashed) and one black pill (`accent`) to press, with a round
"•••" beside it where there is more. The projects page has no sidebar: one list down the middle,
`page.column` wide, Pinned then All under grey section labels, each row `page.row_h` high with the
ring, the name, "N plasmids · where" in grey and when it changed at the right; a row's "⋯" holds
Open, Pin, Rename, Remove from list and Move to Trash, and rows drag to pin or to order. The band of
`page.foot` at the foot is left clear for the dock and the island.

## Build's page

With a build open, the work column is the build's panel on the left and its stage on the right.
Their heads are one row, `TOKENS.size.stage_head` (72) tall, with one hairline under both. The
build's name (Semibold) stands on the stage heading's baseline (`stage_heading_y`), and the method
under it is on the stage's second line (`stage_says_y`), in the same `ui` muted. Beside the sidebar
the row stands in the head band, as a Mac window's columns carry their titles in the toolbar. With
the sidebar away it stands under the band, where the toggle is.
under it is on the stage's second line (`stage_says_y`), in the same `ui` muted.

Each thing is said once across the row. The panel names the build and its method. A stage's head
says only what that stage is and, under it, what it shows. The panel's first section stands under
the head's hairline as far as every later section stands under its rule (`side_panel::rule_room`).

## The island

One black pill (`TOKENS.island`, ground #151514) centred at the foot of the work column, at the top of
the room the dock keeps for it over its band (`dock.island_room`, `dock::island_top`). It is the one dark thing on the white
page, so anything that happens shows up in the same place. At rest it is search ("Search pUC19, or
type what to do", ⌘K); ⌘K, ⌘F and ⌘P all open it. Opened with nothing typed, it offers the open
plasmid's lists as three chips, "Primers 3 · Features 12 · Enzymes 18" (the enzymes that cut once),
over the project's plasmids. A chip turns the panel into that list, narrowed by what is typed: a
primer says which way it reads, where, its length, its Tm and, in `differs`, how many of its own
bases do not pair; a press goes there. The list's head has a back arrow (Esc and ⌫ go back too) and
"Open at side", which sends the list to the Contents panel and folds the island; the chips stay
on offer while that panel is open. A primer, feature or enzyme chosen from a list, on the island or
in the Contents panel, is selected and walked through on the island: "findprimer · primer 2 of 10 ·
45–66" with ‹ › (and ⏎ ⇧⏎), until Escape or another selection ends it. Typing grows it upward into a panel
(`panel_width`, radius `panel_radius`): "In <plasmid>" (features, enzymes with how they cut, and
for bases the places, each with its strand, where, how it fits, the feature it sits in and a small
line of the plasmid), "Do" (commands), and the project's other plasmids, the input at the foot.
Bases keep it small instead (Max, 2026-12-11: "I can't see anything but the dynamic island"): the
field stays on top, still taking the keys, with Exact | Close and ˄; under it the place gone to (its
strand's arrow, where, how it fits, the feature it sits in), "1 of 4", ‹ › (⏎ ⇧⏎) and + Primer,
+ Feature. The place is gone to and selected as the bases are typed, kept clear above the island,
and every place rides the rows' primer lane as a "searched" ribbon with its arrow, Close's with the
bases that differ raised. ˄ or ↑ opens every place (Exact | Close and ˅ at its head); choosing one
folds it back with the field keeping the keys. A press on the rows leaves it up; Escape ends the
search and leaves the place selected. It keeps still: every line stands at one width (`width`, wider
only when its words need it), the panel is only a little wider (`panel_width`), an open panel has
room for at least `panel_rows_min` rows and grows to fit but never shrinks while it is open, and
any change of shape eases slowly (`morph_s`). Otherwise it is one line: the match being stepped through with ‹ ›, the selection with white + Primer and
+ Feature pills, a notice (`notice_s`), a change with Undo (`undo_s`), an agent's change with Show
and Undo, a run's progress with Stop, an answer with one action, or a problem on `danger_ground`.
The places of a live search are marked on the map and the navigator in `sana_blue`.

## Hover and selected

State is shown by a quiet change of ground and ink, never by colour alone, and the change eases in
rather than snapping.

- **A list row.** At rest: no ground, glyph in `glyph`, words in `ink`. Hovered: `row_hover`
  (#f4f4f6) behind it, the glyph darkens to `ink`, the pointer becomes a hand. Selected (the open
  plasmid): `row_active` (#ebebee) behind it, the glyph in `ink` (a circular plasmid's filled
  in), the words at Book (550). A row being
  dragged fades to 40%.
- **A row at the sidebar's foot** (an action): a wash of ink at 5% on hover, the glyph
  darkening to ink.
- **A menu item**: `row_hover` behind it, radius `sm` (8), inside a menu on `float` (white) that
  floats on `card` corners with a 4-point inset.
- **A segmented control** (the map's view switch): the current segment is a white chip
  with the `shadow.one` lift and ink text; on a group that is itself white, the chip is
  `cell_active` instead. Other segments are `muted`, going to `ink` on hover.
  (#f0f0ee) behind it, the glyph darkens to `ink`, the pointer becomes a hand. Selected (the open
  plasmid): `row_active` (#eaeae8) behind it, the glyph in `ink`, the words at Book (550). A row
  being dragged fades to 40%.
- **A row in the sidebar's head** (an action): a wash of ink at 5% on hover, the glyph
  darkening to ink.
- **A menu item**: `row_hover` behind it, radius `sm` (8), inside a menu on `float` (white) that
  floats on `card` corners with a 4-point inset.
- **A segmented control**: the current segment is a white chip with the `shadow.one` lift and ink
  text; on a group that is itself white, the chip is `cell_active` instead. Other segments are
  `muted`, going to `ink` on hover.
- **Buttons.** Solid: ink, lightening to `accent_hover` on hover. Ghost: a `hairline_strong` ring,
  filling with `row_hover` on hover. Glass (over the map): white at 62% with a lift, the text going
  from `muted` to `ink` on hover.
- **Disabled** is `muted` at 40% and takes no hover. A solid button that cannot be pressed drops to
  ink at 35%, so it never reads as the one thing on the page to press.
- **Selected bases** on the map and in the rows are `sana_blue`, thinned over the ground.

## Shape

Soft and round: pills, big radii, cards on a soft shadow, no dashed outlines, no boxes round the
map's labels. Corners come from `TOKENS.radius`: `card` (14) for a cell, card or dialog; `sm` (8)
for a row, button or field; `tab` (10) for a tab; `pill` for anything as round as it is tall.
Things float on soft shadows (`TOKENS.shadow`), not borders: `cell` under a cell, `one` under a
chip, `two` under a menu.

A sheet (Settings) has a head band of its own, `TOKENS.size.sheet_head` (48): the sheet's name, the
section's title and the close button share the band's middle, and both columns start under it.

## Being built in parallel

The v1 redesign is being built in parallel, part by part. These sections say what each part is to
be; each grows into the full rule as it lands.

### The island

One black pill at the foot of every screen (#151514), the one black thing on a white page, so the
eye always knows where to look. At rest it is search ("Search pUC19, or type what to do", ⌘K);
⌘K, ⌘F and ⌘P all open it. It grows and changes with what is happening, then shrinks back: results
while typing, the selection (its length and GC, Primer, Feature), a match k of n, an agent's change
with Show and Undo, Build's progress with Stop, Verify's result with Open, and the undo notice
after a small change. It replaces the Find bar, the docked selection pill, the ⌘P palette and the
notices in the status strip.

### The dock

At the left end of the dock's band, while a plasmid is open in Edit: Undo and Redo, round glyphs
like the dock's own, dimmed when there is nothing to take back or bring back.

Under the island: Projects, Edit, Build and Verify. The current one is a grey pill with its icon
and name; the others are icons alone. It replaces the Edit, Build and Verify group in the
sidebar's head. Each mode remembers its place per project; with no project yet, the modes are
dimmed.

### Contents

The editor's top right holds only a round "•••". The Contents panel is opened from the island
("Open at side" on one of its lists) and stays open on the right until its × closes it: Features,
Primers, and the enzymes that cut once.
"Enzymes ›" drills into the full enzyme view: search; show on the map those that cut once, up to
two, up to three, any or none; Common, All, Type IIS, Blunt; grouped by how often they cut, each
with a small line of the plasmid and its cuts; hovering one lights its cuts on the map, a click
goes to its first site.

### Rings

Each plasmid shows a tiny ring of its own features (a bar when it is linear) wherever it is named:
the sidebar, the tabs and Projects.
