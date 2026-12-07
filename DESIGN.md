# How Bios looks

Bios is a calm, light workspace: warm off-white grounds, ink text, hairlines instead of boxes, and
colour only where it means something. This file is the short version of its design for anyone,
person or agent, changing the interface. AGENTS.md has the rules for the code; this has the rules
for the look.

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
are `projects`, `edit`, `edit-feature`, `changes`, `build`, `verify`, `settings`, `sidebar`
(Edit's list with folders, an empty folder and long names), `builds`, `verifications`,
`sidebar-shut` (folders shut, with their counts), `deleted` (Recently deleted, empty) and
`sidebar-away` (the sidebar put away), `search` (the Search panel with finds), `hover` (the
pointer on a plasmid's row) and `new-menu` (New's menu open); what each shows
is in `apps/bios/src/snapshot.rs`. For a refactor that should change nothing, keep the pictures
from before and compare them with the ones after: they should match pixel for pixel (Changes prints
the time, so its clock differs).

## Spacing

Gaps, padding and insets come from one scale, in points (`TOKENS.space`):

| Token | Points | Where it is used now |
|---|---|---|
| `xxs` | 2 | the tightest air: the window menu bar's inset above and below, the plasmid title's field, the foot of the sidebar's list, a binder card's rows |
| `xs` | 4 | a sidebar row's inset in its column, a menu's inner margin, a chip's padding |
| `sm` | 6 | between the window's cells (`--gap`), the map's tool buttons, sidebar sections, a sheet's buttons |
| `md` | 8 | between a sheet's rows, a card's sides, the window menu bar's sides |
| `lg` | 12 | a sheet's padding, the top of a card, a small button's sides |
| `xl` | 16 | a page's or a panel's padding: a build folder, Verify's front page, the map's corner tools |
| `xxl` | 20 | the build stage's padding |

New work spaces things with these steps and nothing in between. The interface was measured against
the web app it was ported from, so some places keep a value off the scale: the sidebar's 13-point
indent a level (`tree_indent`), a button's 15-point sides (`button_x`), and the feature, primer and
binder cards' own paddings, among others. Each is a named field of `TOKENS.space`, below the scale,
saying where it applies. Do not reuse a named one for something new, and do not add another: pick
a step.

Spacing here means padding, margins, gaps and indents. Where something is placed by hand in drawing
code (an offset like `rect.left() + 10.0` that lines a glyph up in a row), the number still sits at
the call site; move it to the tokens when you touch it.

## Type

Instrument Sans for the interface, Instrument Serif for titles, SF Mono for sequence and numbers
that line up. The interface is set in three sizes (`TOKENS.text`):

| Token | Points | For |
|---|---|---|
| `small` | 11 | labels, captions, counts, numbers in mono |
| `ui` | 12 | controls, secondary text, menus |
| `body` | 13 | lists, fields, anything read as prose |

Emphasis is weight, not size or colour: Book (550) for a selected row or a button, Semibold (600)
for a name that heads something. Titles are the serif at `title` (20) for a page, smaller in a
column's head (Settings, Changes). The sidebar is the one deliberate exception: its rows are 14
(`TOKENS.sidebar.text`), read at a glance as Finder's and Claude's are. Words of two sizes on one
line (a label and its value, a heading and the note opposite it) share a baseline, not a top.

`TOKENS.text` holds other sizes as well (9 to 44): older values measured against the web app, each
named for where it is used. They are not part of the scale and new work does not use them.

## Colour

There is one accent, and it is ink: `TOKENS.color.accent`, #1d1d1f. A primary button is ink with
white text; selection, emphasis and focus are ink or weight. Everything else is neutral:

- Grounds: `canvas` (#f9f7f3) for the work area, `rail_ground` (#f4f1ea) for the sidebar, `cell`
  (#f4f3f0) for a cell or card, `float` (white) for what floats over them, `welcome` (#f0ede6)
  for the welcome panel on the first screen.
- Ink: `ink` for text, `muted` (#6e6e73) for what is secondary, `glyph` (#3a3a3c) for an icon beside
  words in full ink.
- Lines: `hairline` (#e3e3e6) and `hairline_strong` (#d2d2d7). Divide with a hairline, not a box.

Colour is kept for meaning, never decoration: a place's own colour (Edit magenta, Build blue, Verify
green) on its icon and tab; a feature's colour by its role (coding, promoter, regulatory, …); the
one blue, `sana_blue`, for the selection on the map and in the rows; `danger_*`, `info_*` and
`warn_*` for what something says about itself. Do not add a colour to make something stand out;
make it heavier, or give it room.

## The first screen

A first launch opens one screen before the app: the sign-up for news in a column on the left, and
on the right a panel in `welcome`, inset `first_run.panel_inset` and rounded `card`, holding
pUC19's map as the editor draws it (`map::Turning`, as large as `first_run.map` and the panel
allow), then "Welcome to Bios" in the serif at `display_lg` and one line in `muted`. Nothing else
is on the panel. The ring turns clockwise, once in 110 seconds, drawn again 20 times a second while
the screen shows it and not at all once it is closed; with the system's Reduce motion on it stands
still. Below `first_run.split_min` points wide the panel is left out and the form stands alone.

The column is `first_run.column` wide and everything in it shares its left edge and its width:
the heading in the serif at `display`, one line in `muted`, Continue with Google as a ghost
button, a hairline "or", the two fields with their labels above, Sign Up solid, and Not Now as
quiet words under it. Fields and buttons are `first_run.control_h` high; `label_gap` separates a
label from its field, `row_gap` one control from the next, `group_gap` the groups. The consent
line and its Privacy link sit at the foot of the left half in `small`. The wait for the browser
and what came of a sign-up replace the form in the same column: a heading, a line, one button.

## The sidebar

The sidebar is one column at the window's left edge, on `rail_ground`, with a hairline on its right.
It opens at `TOKENS.sidebar.width` (232) and can be dragged between `min_width` (212, the narrowest that still holds the places in the first row on a Mac) and
`max_width` (420); ⌘⇧\\ puts it away and brings it back. From the top:

1. **The head band** (`TOKENS.size.head_h`, 38): the window's traffic lights, the panel toggle,
   and at the band's right end the places, Edit, Build and Verify as one small segmented group of
   icons, the current one a white chip. A sidebar dragged too narrow to hold them there gets them on
   a 40-point line of their own under the band. The rest of the band moves the window.
2. **The project's name**, the column's one title: 17 Semibold (`sidebar.title`), in the rows'
   words' column (`glyph_x` into a row). Hovering washes it in `row_hover` with a text cursor;
   a click retypes it in place, and Enter or clicking away renames the project's folder.
3. **The actions**, one row each, glyph and words, the way out first, right under the name.
   Edit: All projects, Search (the ⌘P palette in its Search mode, 560 wide: plasmids by name, then
   the features and bases the project-wide search finds, each saying what and where it is; picking
   one opens it with those bases selected), New (a menu of New plasmid, New folder, Import
   files…), Recently deleted. Build: All projects, New build. Verify: All projects, Verify a new run. Recently deleted shows the deleted plasmids in place of the list
   and stays selected (`row_active`) while it does.
4. **The place's own list**, filling the rest: the project's folders as sections and their
   plasmids, indented 13 points a level; a search field from eight plasmids on or after Search.
   A list with nothing in it says so in one muted sentence in `body`, in the title's column,
   naming the action above that fills it ("No runs yet. Press Verify a new run to start one.");
   `session_nav::hint` draws it for every place.

Modelled on the Claude app's sidebar (Max, 2026-12-02). A section's header is its name in `body`
Medium, muted, starting where the plasmids' names do, with the 11-point disclosure chevron
(`sidebar.disclosure`) right after the name (a build's or a verification's folder puts its place's
16-point glyph at `glyph_x` and its name at `words_x`, as Build's and Verify's lists draw it); shut,
it shows how many plasmids it holds at the right end. A plasmid row in Edit is the
name alone at 14, `glyph_x` in, with no glyph: a linear sequence says "linear" in `small` muted at
the row's end, and hovering puts a "···" button there that opens the row's menu.

Every row is one anatomy: a 34-point slot (`TOKENS.sidebar.row`) holding a rounded row inset 4
points from each side (radius `sm`, 8); a 16-point glyph (`sidebar.icon`) 10 points in (`sidebar.glyph_x`); the words
at 14, 36 points in (`sidebar.words_x`). An open folder with nothing in it shows a muted "Empty" in
`ui` on a row of its own at `glyph_x`, where its plasmids' names would be. A build in Build's list is the same row, in Build's colour, its name at Book when it is the
open one; a build that makes something has the same chevron right after its name, and one that
makes nothing yet has none, as there is nothing to open. Anything in the sidebar that opens and
shuts (a section, a build, a verification, a map with alignments) has that one chevron after its
name, drawn by `session_nav::chevron_after`. A
build's children are rows of the same height one indent in, a dot where the glyph would be, on a
line that hangs from the middle of the build's glyph. Verify's list is the same rows again: a
verification in Verify's colour, with its chevron only when it holds maps; its maps one indent in,
drawn as Edit draws a plasmid; their alignments two indents in, a tone's dot in the glyph's place
and the note in `small` at the right end. When the sidebar is away the places move into the head band beside the toggle,
so you can always tell which of Bios you are in.

The projects page has its own sidebar, the wordmark over All projects and Pinned. Those two are the
same rows: a folder and a pin as glyphs, the words at 14, Book when chosen, the count in small
mono at the right end, `sidebar.glyph_x` in from it.

## Build's page

With a build open, the work column is the build's panel on the left and its stage on the right.
Their heads are one row, `TOKENS.size.stage_head` (72) tall, with one hairline under both. The
build's name (Semibold) stands on the stage heading's baseline (`stage_heading_y`), and the method
under it is on the stage's second line (`stage_says_y`), in the same `ui` muted. Beside the sidebar
the row stands in the head band, as a Mac window's columns carry their titles in the toolbar. With
the sidebar away it stands under the band, where the toggle and the places are.

Each thing is said once across the row. The panel names the build and its method. A stage's head
says only what that stage is and, under it, what it shows. The method's sentence is on the stage the
build lands on ("How it works"), not in the panel as well. The panel's first section stands under
the head's hairline as far as every later section stands under its rule (`side_panel::rule_room`).

## Hover and selected

State is shown by a quiet change of ground and ink, never by colour alone, and the change eases in
rather than snapping.

- **A list row.** At rest: no ground, glyph in `glyph`, words in `ink`. Hovered: `row_hover`
  (#f4f4f6) behind it, the glyph darkens to `ink`, the pointer becomes a hand. Selected (the open
  plasmid): `row_active` (#ebebee) behind it, the glyph in `ink` (a circular plasmid's filled
  in), the words at Book (550). A row being
  dragged fades to 40%.
- **A row in the sidebar's head** (an action): a wash of ink at 5% on hover, the glyph
  darkening to ink.
- **A menu item**: `row_hover` behind it, radius `sm` (8), inside a menu on `float` (white) that
  floats on `card` corners with a 4-point inset.
- **A segmented control** (the places, the map's view switch): the current segment is a white chip
  with the `shadow.one` lift and ink text; on a group that is itself white, the chip is
  `cell_active` instead. Other segments are `muted`, going to `ink` on hover.
- **Buttons.** Solid: ink, lightening to `accent_hover` on hover. Ghost: a `hairline_strong` ring,
  filling with `cell` on hover. Glass (over the map): white at 62% with a lift, the text going from
  `muted` to `ink` on hover.
- **Disabled** is `muted` at 40% and takes no hover. A solid button that cannot be pressed drops to
  ink at 35%, so it never reads as the one thing on the page to press.
- **Selected bases** on the map and in the rows are `sana_blue`, thinned over the ground.

## Shape

Corners are round but small (`TOKENS.radius`): `card` (14) for a cell, card or dialog; `sm` (8) for
a row, button or field; `tab` (10) for a tab; `pill` for anything as round as it is tall. Things
float on soft shadows (`TOKENS.shadow`), not borders: `cell` under a cell, `one` under a chip, `two`
under a menu.

A sheet (Settings) has a head band of its own, `TOKENS.size.sheet_head` (48): the sheet's name, the
section's title and the close button share the band's middle, and both columns start under it.
