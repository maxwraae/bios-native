//! Bios's colours, type sizes, spacing and corner radii, from the web app's `design/tokens.css` and
//! `editor/features.ts`: every one of them is a field of [`TOKENS`]. DESIGN.md says which to reach
//! for; the snapshots (`cargo run -p bios --example snapshot`) show what they look like.

use std::sync::Arc;

use bios_core::Feature;
use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Every colour, text size, gap, corner radius and fixed size the interface is drawn with. There is
/// one of it, [`TOKENS`]: change a value there and everything drawn with it follows. A value that
/// is not here is a value to move here, not one to copy.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub color: Colors,
    pub text: TextSizes,
    pub space: Spacing,
    pub radius: Radii,
    pub size: Sizes,
    pub grip: Grip,
    pub sidebar: Sidebar,
    pub shadow: Shadows,
    pub ribbon: Ribbons,
    pub tint: Tints,
    pub first_run: FirstRun,
    pub island: IslandStyle,
    pub ring: RingSizes,
    pub page: Page,
    pub dock: Dock,
    pub contents: Contents,
    pub rows: Rows,
}

/// The interface's colours. Emphasis is weight, not colour: the accent is ink.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    // The palette (`--sana-*`).
    pub sana_amber: Color32,
    pub sana_orange: Color32,
    pub sana_green: Color32,
    /// The one blue (`--sana-blue`). On the map it is the selection, thinned over the ground.
    pub sana_blue: Color32,
    pub sana_indigo: Color32,
    pub sana_scarlet: Color32,
    pub sana_magenta: Color32,

    // Surfaces.
    pub canvas: Color32,
    pub cell: Color32,
    pub cell_hover: Color32,
    pub cell_active: Color32,
    /// A list row under the pointer, and the open one (`--row-hover`, `--row-active`): lighter than
    /// the cell steps, which make a selected row read as a solid grey slab (tokens.css §rows).
    pub row_hover: Color32,
    pub row_active: Color32,
    pub cell_sunken: Color32,
    /// A soft box with no outline: a drop area, an empty list, a field on a card or a page.
    pub soft: Color32,
    pub rail_ground: Color32,
    pub float: Color32,
    /// The ground of the navigator's band, under its features.
    pub track: Color32,

    // Ink and lines.
    pub ink: Color32,
    pub muted: Color32,
    /// Near-ink, for a glyph beside words in full ink: the sidebar's icons, the help button's "?".
    pub glyph: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    /// Emphasis is weight, not colour: the accent is ink (`--accent`).
    pub accent: Color32,
    pub accent_hover: Color32,
    /// What is drawn on the accent: a switch's knob, a check on an ink button.
    pub on_accent: Color32,
    pub dirty: Color32,
    pub focus: Color32,

    // What something says about itself.
    pub danger_bg: Color32,
    pub danger_border: Color32,
    pub danger_text: Color32,
    pub info_bg: Color32,
    pub info_border: Color32,
    pub info_text: Color32,
    /// `.sr-verdict.is-warn` and `.primer-card-tag.is-warn`.
    pub warn_text: Color32,
    /// The dot beside a warning verdict.
    pub warn_dot: Color32,

    /// Each place's colour, on its icon, its tab and its folders (`--place-*`).
    pub place_edit: Color32,
    pub place_build: Color32,
    pub place_verify: Color32,

    // Glass and what dims the window behind something.
    /// The glass ground (button.css `.oge-cell .oge-btn`): white at 62%.
    pub glass: Color32,
    /// The glass's ring, and the ground of a pill standing on glass.
    pub glass_edge: Color32,
    /// `inset 0 1px 0 rgb(255 255 255 / 60%)`: the highlight along the inside of the glass's top.
    pub glass_sheen: Color32,
    /// The navigator's window on the whole molecule.
    pub glass_window: Color32,
    /// Behind Settings.
    pub scrim: Color32,
    /// Behind the quick-open palette: lighter, because it is gone again in a moment.
    pub scrim_light: Color32,
    /// The ground of a small tag on a card ("you said this", "suggested").
    pub tag_ground: Color32,
    /// The welcome panel on the first screen: a soft step down from `canvas`, so the panel reads as
    /// a place of its own without a line around it.
    pub welcome: Color32,
    /// The app icon's tile: the warm paper the icon files were drawn on, kept when the interface
    /// went white so the icon stays what is in the Dock and on disk.
    pub icon_paper: Color32,

    // A feature's colour, by the role its key plays in the construct, and the darker twin its
    // name and leader line are written in.
    pub coding: Color32,
    pub coding_label: Color32,
    pub promoter: Color32,
    pub promoter_label: Color32,
    pub regulatory: Color32,
    pub regulatory_label: Color32,
    pub structural: Color32,
    pub structural_label: Color32,
    /// Gene structure that is not coding (an intron).
    pub sage: Color32,
    pub sage_label: Color32,
    /// The scaffolding a construct is built with (an eBlock, an overlap).
    pub scaffold: Color32,
    pub scaffold_label: Color32,
    /// A bare in-frame signal (a stop).
    pub signal: Color32,

    // The rows' own colours, from `tokens.css`.
    /// A restriction cut.
    pub cut_site: Color32,
    pub cut_site_wash: Color32,
    /// The primer ribbon's wash, fill, edge and letters, with the deeper shade (and its letters)
    /// of what does not anneal.
    pub primer_wash: Color32,
    pub primer_fill: Color32,
    pub primer_edge: Color32,
    pub primer_ink: Color32,
    pub primer_lift: Color32,
    pub primer_lift_ink: Color32,
    /// The primer's violet, spent only on its card's key dot and direction, and a handle under the
    /// pointer.
    pub primer_violet: Color32,
    /// The amino acids' ink (`.seq-aa { fill: #0d5334 }`): a calm extension of the CDS, not a
    /// rainbow.
    pub amino_ink: Color32,
    /// The bases' letters in the styles that colour them (`[data-base-style]` in Bios
    /// `styles.css`, lines 3317-3332). Calm and Black are the muted ink and the ink.
    pub bases_muted: BaseInk,
    pub bases_vivid: BaseInk,
    pub bases_gc_at: BaseInk,

    /// Build's two colours (`tokens.css`): new DNA going in, and the homology arms, which are
    /// backbone you already have and are drawn apart from the body for exactly that reason.
    pub insert: Color32,
    pub arm: Color32,
    /// The stretch a build takes out, on the letters. Grey and not red: those bases are not a
    /// fault, they are simply not going to be in what you make. Unmultiplied, so it DARKENS the
    /// row's own ground rather than lightening it — a premultiplied grey at this alpha washes the
    /// cells white and reads as a highlight, which is the opposite of what it means.
    /// Premultiplied by hand because the unmultiplied constructor is not const: a near-black at
    /// 11%, which is 0x06 once multiplied through.
    pub leaving: Color32,
    /// Struck through as well, in a thin red: grey alone read as one more grey among the row bands
    /// and the selection (Max, 2026-12-02), and you could not tell what goes from what you picked.
    pub leaving_hatch: Color32,

    // Verify's reads, in the alignment.
    /// A read's base that disagrees with the map, and its letter in the consensus.
    pub read_mismatch: Color32,
    pub read_mismatch_ink: Color32,
    /// A read that runs forward, and one that runs in reverse.
    pub read_forward: Color32,
    pub read_reverse: Color32,
    /// A coverage bar where nothing is wrong.
    pub depth_bar: Color32,
}

/// Every type size, in points. The interface is set in three of them (DESIGN.md): `small`, `ui` and
/// `body`, with `title` for a page's title. The rest are older sizes, each named for where it is
/// used; new work does not add to them. The sequence rows have sizes of their own, [`Rows`].
#[derive(Clone, Copy, Debug)]
pub struct TextSizes {
    /// 12: labels, captions, numbers.
    pub small: f32,
    /// 13: controls and secondary text.
    pub ui: f32,
    /// 15: names, lists, fields and body text.
    pub body: f32,

    // Off the scale.
    /// A primer's tag on its card.
    pub micro: f32,
    /// The rows' ruler numbers, a type IIS tag, the navigator's extent.
    pub ruler: f32,
    pub tiny: f32,
    pub caption: f32,
    /// A section's label in a card, code in the intro.
    pub label: f32,
    /// A name in a side panel's list.
    pub item: f32,
    /// A field you type into, a lede.
    pub lead: f32,
    /// A document's paragraphs, a step's name in the build panel.
    pub large: f32,
    /// A feature card's name.
    pub card_title: f32,
    /// A document's lede.
    pub lede: f32,

    // Titles, in the sans at Bold.
    /// Settings, over its list of sections.
    pub title_xs: f32,
    /// Changes, over its column.
    pub title_sm: f32,
    /// "Bios" at the top of the projects page and of a document; a document's subheading.
    pub title_md: f32,
    /// 30: a page's title: Projects, a plasmid's name, a build's folder, a settings section.
    pub title: f32,
    /// A document's section heading.
    pub display_sm: f32,
    /// Verify's front page, the intro.
    pub display: f32,
    /// A document's title.
    pub display_lg: f32,
    /// The flywheel's turns a minute, in the middle of the map.
    pub dial: f32,
}

/// Gaps, padding and insets, in points. The scale is what new work spaces things with (DESIGN.md).
#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    pub xxs: f32,
    pub xs: f32,
    /// `--gap`: between the window's cells.
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,

    // Off the scale, kept where it was measured against the web app.
    /// A button's padding either side of its label (`.oge-btn`); a small one's is `lg`.
    pub button_x: f32,
    /// A level's indent in the sidebar's lists (`--depth * 13px`): Edit's, Build's and Verify's.
    pub tree_indent: f32,
    /// A sidebar row's margin above and below it, inside its slot (`.rail-file`'s 1px).
    pub row_margin_y: f32,
    /// Between the groups of the editor's floating tool row.
    pub tool_group_gap: f32,
    /// Room under a side panel's list, so its last row scrolls clear of the tool row over its foot.
    pub panel_end: f32,
    /// Between the parts of the selection readout's pill.
    pub readout_gap: f32,
    /// Inside the readout's primer name field, either side of the name.
    pub readout_field_x: f32,
    /// Inside the readout's primer name field, above and below the name.
    pub readout_field_y: f32,
    /// The feature card's padding either side.
    pub feature_card_x: f32,
    /// The feature card's padding under its last line.
    pub feature_card_bottom: f32,
    /// Inside the feature card's name field, either side of the name.
    pub feature_name_x: f32,
    /// Inside the feature card's name field, above and below the name.
    pub feature_name_y: f32,
    /// Between the feature card's rows of controls: its kind and its span, the parts of Acts on's editor.
    pub feature_row: f32,
    /// Between the feature card's sections: its span and Acts on, Acts on and Acted on by.
    pub feature_section: f32,
    /// Above each of the feature card's labelled fields.
    pub feature_field: f32,
    /// Above the feature card's source.
    pub feature_source: f32,
    /// The feature card's closest air: under a label, above Acts on's add button, round its pick list and over that list's last row.
    pub feature_tight: f32,
    /// Between the verb of a line in Acts on and its chips.
    pub acts_chip_gap: f32,
    /// The primer card's padding either side.
    pub primer_card_x: f32,
    /// The primer card's padding above and below.
    pub primer_card_y: f32,
    /// The binder card's padding either side.
    pub binder_card_x: f32,
    /// Between the blocks of a primer's or a binder's card: under its bases, and either side of a rule.
    pub oligo_card_gap: f32,
    /// Down each side of a job folder's page in the Build panel.
    pub job_page_x: f32,
    /// Between the parts of a chip on Verify's board.
    pub chip_gap: f32,
    /// Room under Verify's board, so its last row scrolls clear of the foot's button.
    pub board_end: f32,
}

/// Corner radii, in points.
#[derive(Clone, Copy, Debug)]
pub struct Radii {
    /// A hairline mark: a primer's tick, a pointer's edge.
    pub hair: f32,
    /// A bar or a swatch: a feature in the rows, a fragment, a scrollbar thumb.
    pub bar: f32,
    /// A small tag or chip: a cut's name in the rows, a bar's track.
    pub tag: f32,
    /// A chip's fill, the navigator's window.
    pub chip: f32,
    pub chip_lg: f32,
    /// A row in a menu or list, under the pointer.
    pub row: f32,
    /// A segment of a segmented control, a small button.
    pub control: f32,
    /// `--radius-sm`: a button, a pill, a field.
    pub sm: f32,
    /// A switch's track, an input in a card.
    pub switch: f32,
    /// `--radius-tab`: a tab, and the sheets an ask opens in.
    pub tab: f32,
    /// A popover on Verify's board.
    pub popover: f32,
    /// A side panel's close button.
    pub close: f32,
    /// `--radius`: a cell, a card, a dialog.
    pub card: f32,
    /// The card a cut site shows when hovered.
    pub hover_card: f32,
    /// A floating glass pill: the selection readout, the build console's bar.
    pub glass: f32,
    /// The find bar.
    pub find: f32,
    /// `--radius-pill`: as round as the thing is tall.
    pub pill: f32,
}

/// The grip on the divider between the map and the sequence.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// How tall a band takes hold of it, centred on the line.
    pub hold: f32,
    /// The grip at rest, and while it is hovered or dragged.
    pub size: egui::Vec2,
    pub size_active: egui::Vec2,
}

/// Fixed sizes of the window's parts, in points (`--head-h`, …).
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// The head band: the title bar, the tabs.
    pub head_h: f32,
    /// The navigator under the rows.
    pub navigator_h: f32,
    /// A sheet's head band (Settings): its titles and its close button share the band's middle,
    /// and what the sheet holds starts under it.
    pub sheet_head: f32,
    /// The head Build's two sides wear, its stage's and its panel's alike, so they stand as one
    /// row across the window over one hairline.
    pub stage_head: f32,
    /// Where in that head the heading's line starts, and where the line under it starts.
    pub stage_heading_y: f32,
    pub stage_says_y: f32,
    /// The column a place's page with nothing open reads in: its title, its sentence, its button.
    pub empty_page: f32,
}

/// The sidebar, read at a glance as the Claude and Finder sidebars are (Max, 2026-11-23): the words
/// in full ink at 15, the glyphs at 16 in near-ink beside them, a 34-point slot.
#[derive(Clone, Copy, Debug)]
pub struct Sidebar {
    /// Its width when it opens, before it is dragged.
    pub width: f32,
    /// How narrow and how wide it may be dragged (`layout/railWidth.ts`, `RAIL`).
    pub min_width: f32,
    pub max_width: f32,
    /// One row's slot.
    pub row: f32,
    pub text: f32,
    pub icon: f32,
    /// Where a row's glyph starts, from the row's left edge at its depth.
    pub glyph_x: f32,
    /// Where a row's words start, from the row's left edge at its depth: past the glyph's 10-point
    /// inset, the glyph and 10 points of air. Anything that stands in for a row's name (an empty
    /// folder's note) starts here too.
    pub words_x: f32,
    /// The slot at a row's right end for a mark there (a made child's mark in Build), standing
    /// `glyph_x` in from that end as the glyph does from the other; also the slot the disclosure
    /// chevron is drawn in after a name.
    pub chevron: f32,
    /// The chevron that opens and shuts a folder, right after its name: an Edit section's
    /// header, a build, a verification, a map with alignments (`session_nav::chevron_after`).
    pub disclosure: f32,
    /// The project's name at the top of the sidebar, over its actions: the one title in the column.
    pub title: f32,
}

/// A CSS `box-shadow` layer: offset, blur, spread, colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color32,
}

/// The shadows things stand on. The layered ones are drawn by `primitives::shadow`; the rest are
/// the toolkit's own, for its menus and frames.
#[derive(Clone, Copy, Debug)]
pub struct Shadows {
    /// `--shadow-1`: `0 1px 2px rgba(30,35,40,.06)`.
    pub one: &'static [Shadow],
    /// `--shadow-2`: `0 2px 10px rgba(30,35,40,.08)`.
    pub two: &'static [Shadow],
    /// `--shadow-cell`: `0 1px 2px …/.05, 0 10px 26px -14px …/.22`.
    pub cell: &'static [Shadow],
    /// The glass's lift (button.css): `0 1px 2px …/8%, 0 6px 18px -10px …/25%`.
    pub glass: &'static [Shadow],
    /// The card a cut site shows when hovered.
    pub hover_card: &'static [Shadow],
    /// `--shadow-2`, for a menu.
    pub menu: egui::Shadow,
    /// A feature's card.
    pub card: egui::Shadow,
    /// A soft white card floating on the page, with no outline: the feature card.
    pub soft_card: egui::Shadow,
    /// A primer's card: tinted with the primer's violet.
    pub primer_card: egui::Shadow,
    /// A held binder's card.
    pub binder_card: egui::Shadow,
    /// The quick-open palette.
    pub palette: egui::Shadow,
}

/// The colours one ribbon in the primer lane is drawn in: its fill, edge and letters, and the
/// deeper shade (and its letters) of what does not anneal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RibbonInk {
    pub fill: Color32,
    pub edge: Color32,
    pub ink: Color32,
    pub lift: Color32,
    pub lift_ink: Color32,
}

/// The four bases' letters in one style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseInk {
    pub a: Color32,
    pub t: Color32,
    pub c: Color32,
    pub g: Color32,
}

#[derive(Clone, Copy, Debug)]
pub struct Ribbons {
    /// A primer, a held binder and an alignment from Find.
    pub primer: RibbonInk,
    /// What an Exact Find marked: drawn like a primer, so its strand and direction show, in the
    /// selection's blue so it reads as found rather than made (native only, PARITY.md).
    pub found: RibbonInk,
    /// A junction a build will make, where it lands on bases that stay: the arm's own orange, so
    /// the band standing over the opening and the overlap down on the letters read as one thing.
    pub join: RibbonInk,
}

/// The island: the one black pill at the foot of every screen, which is search at rest and grows
/// into what is going on (the selection, a match, a notice, an agent's change, a build's progress).
/// The one dark thing on the white page, so the eye always knows where to look.
#[derive(Clone, Copy, Debug)]
pub struct IslandStyle {
    /// Its ground, and the panel's it grows into.
    pub ground: Color32,
    /// The ground when what it says is a problem.
    pub danger_ground: Color32,
    /// Words on it, and the white pills' ground.
    pub ink: Color32,
    /// What is secondary on it: details, the hint, the shortcut.
    pub muted: Color32,
    /// A section's title in the panel.
    pub faint: Color32,
    /// The row the arrow keys are on, and a round button's ground.
    pub row_active: Color32,
    /// The line over the panel's input, and a switch's ground.
    pub hairline: Color32,
    /// A place that fits exactly.
    pub exact: Color32,
    /// An enzyme's glyph in the panel, and the tick on its line.
    pub enzyme: Color32,
    /// The letters of what was searched that differ from the plasmid's, over the rows.
    pub differs: Color32,
    /// How much wider either side, and half as much taller, it grows at rest under the pointer.
    pub hover_grow: f32,
    /// Its height at rest, and as any one line. It stands on the dock's line, between the items
    /// and Undo and Redo (`dock::lane`).
    pub height: f32,
    /// The row the words move up onto when they and the buttons will not fit side by side in the
    /// room the dock's line leaves: the island grows this much taller, the buttons stay down on
    /// the line, and nothing is cut off (Max, 2026-12-16).
    pub stack_row: f32,
    /// Its width as any one line: at rest, the selection, a notice. Every line keeps it unless its
    /// words need more, so the pill does not swing left and right as what it says changes (Max,
    /// 2026-12-11: "moving left right is not good").
    pub width: f32,
    /// The width of the panel it grows into while typing: a little more than a line, so opening
    /// grows it only slightly to either side.
    pub panel_width: f32,
    /// The fewest rows' room an open panel has, so a short answer does not make it a sliver.
    pub panel_rows_min: usize,
    /// The row under the field while bases are searched: where the place gone to is, how many
    /// there are, ‹ › and + Primer, + Feature.
    pub search_row: f32,
    /// A white pill's height on it (+ Primer, Undo) and its words: a size under the island's own,
    /// so the verbs do not shout over what the island says.
    pub pill_h: f32,
    pub pill_text: f32,
    /// The panel's corner radius.
    pub panel_radius: f32,
    /// Inside the pill and the panel, either side.
    pub pad: f32,
    /// One row of the panel.
    pub row: f32,
    /// A row's corner radius.
    pub row_radius: f32,
    /// A section's title band.
    pub title_h: f32,
    /// The panel's input line.
    pub input_h: f32,
    /// The most rows the panel shows.
    pub rows_max: usize,
    /// A white pill's height on it (+ Primer, Undo), and a round button's.
    pub button_h: f32,
    /// The words on it: names, the selection, a notice.
    pub text: f32,
    /// A section's title and the hint.
    pub small: f32,
    /// The position line at a place's end.
    pub line_w: f32,
    /// How long it takes to change size, in seconds.
    pub morph_s: f32,
    /// How long a notice stays, and a change that can be undone.
    pub notice_s: f64,
    pub undo_s: f64,
}

/// The first screen: the sign-up in a column on the left, the welcome on a panel on the right
/// (Max, 2026-12-07). One focus, one column width, one rhythm of gaps.
#[derive(Clone, Copy, Debug)]
pub struct FirstRun {
    /// The form's column: everything in it starts at one edge and is this wide.
    pub column: f32,
    /// A field's height, and a button's: generous, as a first screen can afford.
    pub control_h: f32,
    /// From a field's label down to the field.
    pub label_gap: f32,
    /// From one field, or button, to the next.
    pub row_gap: f32,
    /// Between the column's groups: the heading, Google, the fields, Sign Up.
    pub group_gap: f32,
    /// The welcome panel's distance from the window's edges.
    pub panel_inset: f32,
    /// The mark, on the welcome panel when there is no map to show.
    pub mark: f32,
    /// The largest the welcome panel's map is drawn: pUC19, turning slowly.
    pub map: f32,
    /// Narrower than this, the window keeps the form and leaves the welcome panel out.
    pub split_min: f32,
}

/// A plasmid's small ring of its features (`ring::paint`), drawn beside its name in a list.
#[derive(Clone, Copy, Debug)]
pub struct RingSizes {
    /// The coloured track's width, as a share of the ring's size: wide enough that the colours
    /// still read at 16 points.
    pub track: f32,
    /// The ring's radius to the middle of its track, and a bar's half length, as a share of its size.
    pub radius: f32,
    /// The faint backbone circle under the features, as a share of the size.
    pub backbone: f32,
    /// In a sidebar row, in a tab, and in a row of the projects page.
    pub row: f32,
    pub tab: f32,
    pub project: f32,
}

/// A page of its own (Projects, Build's and Verify's front pages): a big bold title, a sentence
/// under it, soft boxes and one black pill to press.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    /// The page's title, Bold.
    pub title: f32,
    /// The sentence under the title.
    pub lead: f32,
    /// A section's grey label ("Pinned", "All").
    pub section: f32,
    /// The projects list: its column's width, a row's slot and the row inside it, a name and the
    /// grey line under it, when it changed at the right.
    pub column: f32,
    pub row_slot: f32,
    pub row_h: f32,
    pub row_name: f32,
    pub row_meta: f32,
    pub row_when: f32,
    /// The black pill (New project, Choose files) and the round button beside it.
    pub pill_h: f32,
    pub pill_text: f32,
    pub pill_x: f32,
    /// The band at the page's foot kept clear for the dock and the island.
    pub foot: f32,
    /// A soft box (a drop area, an empty list), and a field on a card or a page.
    pub soft_radius: f32,
    pub field_radius: f32,
    /// The feature card's corners.
    pub card_radius: f32,
    /// The glyph over a drop box's title, and the box's height.
    pub drop_glyph: f32,
    pub drop_h: f32,
}

/// The editor's top right (Contents and "•••"), the Contents panel on the right and its enzyme
/// view, and the "•••" menu (the v1 redesign, Max 2026-12-10): white, soft and round.
#[derive(Clone, Copy, Debug)]
pub struct Contents {
    /// The panel's width, and its distance from the editor's edges.
    pub width: f32,
    pub inset: f32,
    /// The panel's corners, and the "•••" menu's.
    pub radius: f32,
    pub menu_radius: f32,
    /// The soft shadow the panel and the menu float on.
    pub shadow: &'static [Shadow],
    /// The panel's side padding, which the titles, sections and rows' words share.
    pub pad: f32,
    /// The head: the title's band, the back link's line above it in the enzyme view.
    pub head_h: f32,
    pub back_h: f32,
    /// The round close button.
    pub close: f32,
    /// A section's heading line, and the air above it.
    pub section_h: f32,
    pub section_gap: f32,
    /// A row: its height, its inset in the panel, its rounded ground.
    pub row_h: f32,
    pub row_inset: f32,
    pub row_radius: f32,
    /// An enzyme's row in the enzyme view: two lines, the name over its site.
    pub enzyme_row_h: f32,
    /// The words: titles, names, figures, and the small mono under an enzyme's name.
    pub title: f32,
    pub name: f32,
    pub figure: f32,
    pub heading: f32,
    pub site: f32,
    /// A feature's colour square.
    pub swatch: f32,
    /// The mini plasmid line in an enzyme's row, and how tall its cut ticks stand.
    pub mini_w: f32,
    pub mini_tick: f32,
    /// The dot that says an enzyme is on the map.
    pub dot: f32,
    /// The search field and the segmented control: their height.
    pub field_h: f32,
    /// A chip (Common, All, Type IIS, Blunt).
    pub chip_h: f32,
    /// How many of the enzymes that cut once Contents lists before "N more", and how many rows a
    /// group in the enzyme view shows before its own "N more".
    pub once_rows: usize,
    pub group_rows: usize,
    /// The top right: the Contents pill and the round "•••", their height, and the gap between.
    pub button_h: f32,
    pub button_gap: f32,
    pub button_text: f32,
    /// The "•••" menu: width, an item's height, its words.
    pub menu_w: f32,
    pub menu_item_h: f32,
    pub menu_text: f32,
    /// A cut the pointer is on in the enzyme view, drawn on the map dark and thicker.
    pub lit_cut: f32,
}

/// The dock at the foot of the work column: Projects, Edit, Build and Verify (`dock.rs`).
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    /// An item's height, and the pill's.
    pub h: f32,
    /// From the dock's foot to the window's.
    pub bottom: f32,
    /// The slot an item that shows only its icon takes.
    pub item: f32,
    /// Between one item and the next.
    pub gap: f32,
    /// The pill's padding either side of its icon and name.
    pub pill_x: f32,
    /// From the pill's icon to its name.
    pub label_gap: f32,
    pub icon: f32,
    pub text: f32,
    /// The ground fading in over what scrolls under the dock, above its band.
    pub fade: f32,
}

/// The sequence rows' own type and inks (`rows.rs`). The rows are kept exactly as they were drawn
/// before the interface grew and whitened (Max, 2026-12-10: "today's sequence, untouched"), so they
/// read from here and never from the interface's scale: `text` and `color.ink` may move without a
/// letter in the rows moving. Only the ground under them is the interface's (`color.cell`).
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    /// The bases' letters, and the ink of the rules, ticks and stripes between them.
    pub ink: Color32,
    /// Ruler numbers, a cut's name at rest.
    pub muted: Color32,
    /// Calm letters, the default: a dark grey between `muted`, which was hard to read, and `ink`,
    /// which read too black (2026-12-14).
    pub calm: Color32,
    /// What a feature's colour is thinned towards for its bar (`tint.row_bar`): the old cell, so
    /// a bar is the same colour on the white ground as it was before.
    pub bar_ground: Color32,
    /// A base's letter.
    pub bases: f32,
    /// An amino acid, a primer's letters, a cut's name.
    pub small: f32,
    /// A feature's name on its bar.
    pub label: f32,
    /// An arrow's verb between two features.
    pub caption: f32,
    /// The ruler's numbers, a type IIS tag.
    pub ruler: f32,
}

/// How much of a feature's colour shows over the cell ground, by where it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Tints {
    pub ring: f32,
    pub row_bar: f32,
    /// A feature too small to draw at its true width, widened to a tick. Stronger than `ring`
    /// because a tick carries no name to be read off it, and at that size a 30% mix is
    /// indistinguishable from the backbone hairline.
    pub mark: f32,
}

const SHADOW_INK: u32 = 0x1e2328; // rgb(30 35 40)

const fn shadow_ink(a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const((SHADOW_INK >> 16) as u8, (SHADOW_INK >> 8) as u8, SHADOW_INK as u8, a)
}

const COLORS: Colors = Colors {
    sana_amber: hex(0xfdce0b),
    sana_orange: hex(0xf87628),
    sana_green: hex(0x23ac00),
    sana_blue: hex(0x045afa),
    sana_indigo: hex(0x7001e1),
    sana_scarlet: hex(0xda1f22),
    sana_magenta: hex(0xc8268c),

    canvas: hex(0xf8f8f7),
    cell: hex(0xffffff),
    cell_hover: hex(0xececea),
    cell_active: hex(0xe3e3e1),
    row_hover: hex(0xf0f0ee),
    row_active: hex(0xeaeae8),
    cell_sunken: hex(0xf4f4f2),
    soft: hex(0xf1f1ef),
    rail_ground: hex(0xf8f8f7),
    float: hex(0xffffff),
    track: Color32::from_rgba_unmultiplied_const(14, 14, 16, 18),

    ink: hex(0x2c2c2b),
    muted: hex(0x6b6a66),
    glyph: hex(0x41413f),
    hairline: hex(0xe9e9e7),
    hairline_strong: hex(0xdad9d6),
    accent: hex(0x2c2c2b),
    accent_hover: hex(0x464644),
    on_accent: hex(0xffffff),
    dirty: hex(0xf87628),
    focus: hex(0x2c2c2b),

    danger_bg: hex(0xfdecec),
    danger_border: hex(0xf3b7b9),
    danger_text: hex(0xa02329),
    info_bg: hex(0xeaf1fe),
    info_border: hex(0xbcd3fa),
    info_text: hex(0x1c4bb0),
    warn_text: hex(0xb7791f),
    warn_dot: hex(0xd79a2b),

    place_edit: hex(0xc8268c),
    place_build: hex(0x045afa),
    place_verify: hex(0x23ac00),

    glass: Color32::from_rgba_unmultiplied_const(255, 255, 255, 158),
    glass_edge: Color32::from_rgba_unmultiplied_const(255, 255, 255, 179),
    glass_sheen: Color32::from_rgba_unmultiplied_const(255, 255, 255, 153),
    glass_window: Color32::from_rgba_unmultiplied_const(255, 255, 255, 148),
    scrim: Color32::from_black_alpha(80),
    scrim_light: Color32::from_rgba_unmultiplied_const(20, 24, 28, 31),
    tag_ground: Color32::from_rgba_unmultiplied_const(0, 0, 0, 10),
    welcome: hex(0xf4f4f2),
    icon_paper: hex(0xf9f7f3),

    coding: hex(0x00a35b),
    coding_label: hex(0x00874c),
    promoter: hex(0x6c5cd4),
    promoter_label: hex(0x5a4ab8),
    regulatory: hex(0xe2624a),
    regulatory_label: hex(0xb5442e),
    structural: hex(0x8b8479),
    structural_label: hex(0x6f695f),
    sage: hex(0x6fae7f),
    sage_label: hex(0x4e8c63),
    scaffold: hex(0x5f7e9b),
    scaffold_label: hex(0x4a6580),
    signal: hex(0x565b66),

    cut_site: hex(0xb8791a),
    cut_site_wash: Color32::from_rgba_unmultiplied_const(184, 121, 26, 51),
    primer_wash: Color32::from_rgba_unmultiplied_const(181, 55, 154, 26),
    primer_fill: hex(0xf4cdea),
    primer_edge: hex(0xb5379a),
    primer_ink: hex(0x8a2374),
    primer_lift: hex(0xc874b4),
    primer_lift_ink: hex(0x3d0a34),
    primer_violet: hex(0x6d3bd1),
    amino_ink: hex(0x0d5334),
    bases_muted: BaseInk { a: hex(0xa9772f), t: hex(0xb0494b), c: hex(0x4a6fb0), g: hex(0x3f8158) },
    bases_vivid: BaseInk { a: hex(0xe07a00), t: hex(0xda1f22), c: hex(0x045afa), g: hex(0x00934e) },
    bases_gc_at: BaseInk { a: hex(0xb3a795), t: hex(0xb3a795), c: hex(0x0e7c86), g: hex(0x0e7c86) },

    insert: hex(0x23ac00),
    arm: hex(0xf87628),
    leaving: Color32::from_rgba_premultiplied(0x06, 0x06, 0x06, 0x1c),
    leaving_hatch: Color32::from_rgba_premultiplied(0x39, 0x08, 0x09, 0x42),

    read_mismatch: hex(0xd98c94),
    read_mismatch_ink: hex(0xbb3e4b),
    read_forward: hex(0xd0d7d9),
    read_reverse: hex(0xb5c0c4),
    depth_bar: hex(0xc7ccce),
};

/// The one set of tokens. See [`Tokens`].
pub const TOKENS: Tokens = Tokens {
    color: COLORS,
    text: TextSizes {
        small: 12.0,
        ui: 13.0,
        body: 15.0,
        micro: 10.0,
        ruler: 9.5,
        tiny: 11.0,
        caption: 11.5,
        label: 12.5,
        item: 14.0,
        lead: 15.0,
        large: 16.0,
        card_title: 17.0,
        lede: 18.0,
        title_xs: 20.0,
        title_sm: 22.0,
        title_md: 22.0,
        title: 30.0,
        display_sm: 26.0,
        display: 34.0,
        display_lg: 40.0,
        dial: 44.0,
    },
    space: Spacing {
        xxs: 2.0,
        xs: 4.0,
        sm: 6.0,
        md: 8.0,
        lg: 12.0,
        xl: 16.0,
        xxl: 20.0,
        button_x: 15.0,
        tree_indent: 13.0,
        row_margin_y: 1.0,
        tool_group_gap: 14.0,
        panel_end: 34.0 + 16.0,
        readout_gap: 7.0,
        readout_field_x: 9.0,
        readout_field_y: 3.0,
        feature_card_x: 13.0,
        feature_card_bottom: 11.0,
        feature_name_x: 3.0,
        feature_name_y: 1.0,
        feature_row: 7.0,
        feature_section: 11.0,
        feature_field: 9.0,
        feature_source: 10.0,
        feature_tight: 3.0,
        acts_chip_gap: 7.0,
        primer_card_x: 14.0,
        primer_card_y: 9.0,
        binder_card_x: 10.0,
        oligo_card_gap: 5.0,
        job_page_x: 14.0,
        chip_gap: 5.0,
        board_end: 110.0,
    },
    radius: Radii {
        hair: 1.0,
        bar: 2.0,
        tag: 3.0,
        chip: 4.0,
        chip_lg: 5.0,
        row: 6.0,
        control: 7.0,
        sm: 8.0,
        switch: 9.0,
        tab: 10.0,
        popover: 11.0,
        close: 12.0,
        card: 14.0,
        hover_card: 15.0,
        glass: 17.0,
        find: 22.0,
        pill: 999.0,
    },
    grip: Grip { hold: 22.0, size: egui::Vec2 { x: 44.0, y: 5.0 }, size_active: egui::Vec2 { x: 56.0, y: 6.0 } },
    size: Sizes { head_h: 46.0, navigator_h: 68.0, sheet_head: 48.0, stage_head: 72.0, stage_heading_y: 14.0, stage_says_y: 36.0, empty_page: 520.0 },
    sidebar: Sidebar {
        width: 232.0,
        min_width: 212.0,
        max_width: 420.0,
        row: 34.0,
        text: 15.0,
        icon: 16.0,
        glyph_x: 10.0,
        words_x: 36.0,
        chevron: 12.0,
        disclosure: 11.0,
        title: 18.0,
    },
    shadow: Shadows {
        one: &[Shadow { y: 1.0, blur: 2.0, spread: 0.0, color: shadow_ink(15) }],
        two: &[Shadow { y: 2.0, blur: 10.0, spread: 0.0, color: shadow_ink(20) }],
        cell: &[
            Shadow { y: 1.0, blur: 2.0, spread: 0.0, color: shadow_ink(13) },
            Shadow { y: 10.0, blur: 26.0, spread: -14.0, color: shadow_ink(56) },
        ],
        glass: &[
            Shadow { y: 1.0, blur: 2.0, spread: 0.0, color: shadow_ink(20) },
            Shadow { y: 6.0, blur: 18.0, spread: -10.0, color: shadow_ink(64) },
        ],
        hover_card: &[Shadow { y: 12.0, blur: 28.0, spread: -10.0, color: shadow_ink(82) }],
        menu: egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: shadow_ink(20) },
        card: egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_rgba_unmultiplied_const(0, 0, 0, 36) },
        soft_card: egui::Shadow { offset: [0, 14], blur: 44, spread: 0, color: shadow_ink(30) },
        primer_card: egui::Shadow { offset: [0, 14], blur: 32, spread: 0, color: Color32::from_rgba_unmultiplied_const(45, 30, 80, 60) },
        binder_card: egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(41) },
        palette: egui::Shadow { offset: [0, 24], blur: 60, spread: 0, color: shadow_ink(70) },
    },
    ribbon: Ribbons {
        primer: RibbonInk {
            fill: COLORS.primer_fill,
            edge: COLORS.primer_edge,
            ink: COLORS.primer_ink,
            lift: COLORS.primer_lift,
            lift_ink: COLORS.primer_lift_ink,
        },
        found: RibbonInk { fill: hex(0xd9e6fd), edge: hex(0x2f6fe4), ink: hex(0x1a4fb0), lift: hex(0x86a9ef), lift_ink: hex(0x0c2a66) },
        join: RibbonInk { fill: hex(0xfde3d0), edge: COLORS.arm, ink: hex(0xa8490f), lift: hex(0xf0a977), lift_ink: hex(0x6b2c05) },
    },
    tint: Tints { ring: 0.30, row_bar: 0.45, mark: 0.65 },
    first_run: FirstRun {
        column: 360.0,
        control_h: 40.0,
        label_gap: 6.0,
        row_gap: 14.0,
        group_gap: 28.0,
        panel_inset: 12.0,
        mark: 112.0,
        map: 640.0,
        split_min: 1100.0,
    },
    island: IslandStyle {
        ground: hex(0x151514),
        danger_ground: hex(0x4a1a17),
        ink: hex(0xffffff),
        muted: hex(0xa3a39f),
        faint: hex(0x85857f),
        row_active: hex(0x2a2a28),
        hairline: hex(0x2e2e2c),
        exact: hex(0x6fcf9f),
        enzyme: hex(0xe8a33d),
        differs: hex(0xe5484d),
        hover_grow: 10.0,
        height: 44.0,
        stack_row: 32.0,
        width: 460.0,
        panel_width: 560.0,
        panel_radius: 30.0,
        pad: 20.0,
        row: 40.0,
        row_radius: 12.0,
        title_h: 26.0,
        input_h: 52.0,
        rows_max: 9,
        button_h: 34.0,
        text: 15.0,
        small: 12.0,
        line_w: 70.0,
        morph_s: 0.28,
        panel_rows_min: 5,
        search_row: 48.0,
        pill_h: 24.0,
        pill_text: 12.0,
        notice_s: 4.0,
        undo_s: 5.0,
    },
    ring: RingSizes { track: 0.16, radius: 0.40, backbone: 0.035, row: 17.0, tab: 17.0, project: 34.0 },
    page: Page {
        title: 30.0,
        lead: 17.0,
        section: 15.0,
        column: 704.0,
        row_slot: 62.0,
        row_h: 56.0,
        row_name: 17.0,
        row_meta: 14.0,
        row_when: 15.0,
        pill_h: 38.0,
        pill_text: 15.0,
        pill_x: 16.0,
        foot: 120.0,
        soft_radius: 24.0,
        field_radius: 14.0,
        card_radius: 22.0,
        drop_glyph: 24.0,
        drop_h: 250.0,
    },
    contents: Contents {
        width: 320.0,
        inset: 12.0,
        radius: 22.0,
        menu_radius: 16.0,
        shadow: &[
            Shadow { y: 1.0, blur: 3.0, spread: 0.0, color: shadow_ink(12) },
            Shadow { y: 12.0, blur: 36.0, spread: -8.0, color: shadow_ink(40) },
        ],
        pad: 18.0,
        head_h: 62.0,
        back_h: 22.0,
        close: 30.0,
        section_h: 30.0,
        section_gap: 8.0,
        row_h: 32.0,
        row_inset: 10.0,
        row_radius: 10.0,
        enzyme_row_h: 40.0,
        title: 19.0,
        name: 15.0,
        figure: 13.0,
        heading: 13.0,
        site: 9.5,
        swatch: 9.0,
        mini_w: 64.0,
        mini_tick: 9.0,
        dot: 9.0,
        field_h: 36.0,
        chip_h: 24.0,
        once_rows: 7,
        group_rows: 4,
        button_h: 36.0,
        button_gap: 12.0,
        button_text: 15.0,
        menu_w: 252.0,
        menu_item_h: 34.0,
        menu_text: 15.0,
        lit_cut: 2.5,
    },
    dock: Dock { h: 40.0, bottom: 10.0, item: 44.0, gap: 12.0, pill_x: 18.0, label_gap: 8.0, icon: 18.0, text: 15.0, fade: 16.0 },
    rows: Rows {
        ink: hex(0x1d1d1f),
        muted: hex(0x6e6e73),
        calm: hex(0x48484a),
        bar_ground: hex(0xf4f3f0),
        bases: 13.0,
        small: 11.0,
        label: 10.0,
        caption: 10.5,
        ruler: 9.5,
    },
};

/// `amount` of `a` over `b`, from 0 to 1.
pub fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    let ch = |x: u8, y: u8| (f32::from(x) * amount + f32::from(y) * (1.0 - amount)).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The colours a feature can be given in its card, in the order they are offered, each with the
/// name its swatch says on hover. The palette's own hues are among them, so a feature can be put
/// back in with its kind by hand; the rest are pitched at the same strength, so none shouts.
pub const FEATURE_SWATCHES: [(&str, Color32); 12] = [
    ("Green", COLORS.coding),
    ("Sage", COLORS.sage),
    ("Teal", hex(0x1a9a96)),
    ("Blue", hex(0x2f6fe4)),
    ("Slate", COLORS.scaffold),
    ("Violet", COLORS.promoter),
    ("Magenta", hex(0xc0479b)),
    ("Red", hex(0xd63a3a)),
    ("Coral", COLORS.regulatory),
    ("Orange", hex(0xe8892b)),
    ("Gold", hex(0xc9a227)),
    ("Grey", COLORS.structural),
];

/// The colour of a feature, by what role its GenBank key plays in the construct.
pub fn feature_color(kind: &str) -> Color32 {
    match kind.to_ascii_lowercase().as_str() {
        "cds" | "gene" | "ncrna" | "mrna" => TOKENS.color.coding,
        "promoter" | "rbs" => TOKENS.color.promoter,
        "enhancer" | "terminator" | "polya_signal" | "regulatory" => TOKENS.color.regulatory,
        "scaffold" => TOKENS.color.scaffold,
        _ => TOKENS.color.structural,
    }
}

/// Whether `text` holds one of `words` as a whole word, the way `\b(a|b)\b` reads it. `text` is
/// lowercase already; a word is letters, digits and underscores.
pub fn has_word(text: &str, words: &[&str]) -> bool {
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let starts_word = |i: usize| i.checked_sub(1).and_then(|before| bytes.get(before)).is_none_or(|&b| !is_word(b));
    (0..bytes.len()).filter(|&i| starts_word(i)).any(|i| {
        let rest = bytes.get(i..).unwrap_or_default();
        words.iter().any(|w| rest.starts_with(w.as_bytes()) && rest.get(w.len()).is_none_or(|&b| !is_word(b)))
    })
}

/// The colour of a feature's bar in the rows: its key's role first, and only a feature that
/// would otherwise be neutral is classified by its name, so a stray name never repaints genuine
/// biology. Scaffolding is matched first: "eblock for new intron" holds "intron" yet is scaffolding.
pub fn row_feature_color(kind: &str, name: &str) -> Color32 {
    let by_kind = feature_color(kind);
    if by_kind != TOKENS.color.structural {
        return by_kind;
    }
    let name = name.to_lowercase();
    if has_word(&name, &["eblock", "e-block", "gibson", "homolog", "homology", "homologous", "scaffold", "overlap", "anneal", "primer"]) {
        TOKENS.color.scaffold
    } else if has_word(&name, &["exon"]) {
        TOKENS.color.coding
    } else if has_word(&name, &["intron"]) {
        TOKENS.color.sage
    } else if has_word(&name, &["stop"]) {
        TOKENS.color.signal
    } else {
        by_kind
    }
}

/// What this feature was SAID to be (`bios-category`), where anything said: a person in the
/// feature card, or the plan that made it.
pub fn stated_category(f: &Feature) -> Option<&str> {
    let said = f.note("note")?.iter().find_map(|n| n.strip_prefix("bios-category:"))?.trim();
    Some(said).filter(|said| !said.is_empty())
}

/// The colour of a feature's bar: what it was SAID to be first, then its GenBank key's role, and
/// only then its name.
///
/// WHAT IT WAS SAID TO BE WINS, because a guess from the name cannot help being uneven. Four
/// Golden Gate fusion sites are named by their own bases and a Gibson homology arm by its length
/// and heat — the names a bar that size can hold — and nothing about the colour may follow from
/// that difference. The plan states `scaffold` on every join it makes, so they all draw alike.
///
/// A colour the person CHOSE wins over all of it: picking one is the one way to say "draw this
/// one differently" that no rule can guess.
pub fn feature_bar_color(f: &Feature) -> Color32 {
    f.chosen_colour().map_or_else(|| automatic_color(f), hex)
}

/// The colour a feature takes when none was chosen: what it was said to be, its key, its name.
pub fn automatic_color(f: &Feature) -> Color32 {
    row_feature_color(stated_category(f).unwrap_or(&f.kind), &f.name)
}

/// What the map is told about a feature's colour beyond its role ([`bios_layout::overview::display::MapFeature::color`]):
/// the colour chosen, else the colour of what it was said to be, so the map and the rows agree.
pub fn map_color_of(f: &Feature) -> Option<u32> {
    f.chosen_colour().or_else(|| stated_category(f).map(|said| rgb(row_feature_color(said, &f.name))))
}

/// A map feature's colour and the darker twin its name and leader are drawn in.
pub fn map_feature_colors(f: &bios_layout::overview::display::MapFeature) -> (Color32, Color32) {
    match f.color {
        Some(own) => (hex(own), label_color(hex(own))),
        None => (role_color(f.role), role_label_color(f.role)),
    }
}

/// A colour as `0xRRGGBB`.
pub fn rgb(c: Color32) -> u32 {
    (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b())
}

/// The darker twin of a feature colour, used for its label and leader line. A colour of the
/// palette has its own; any other, a colour somebody chose, is darkened until it reads on paper.
pub fn label_color(feature: Color32) -> Color32 {
    let c = &TOKENS.color;
    if feature == c.coding {
        c.coding_label
    } else if feature == c.promoter {
        c.promoter_label
    } else if feature == c.regulatory {
        c.regulatory_label
    } else if feature == c.sage {
        c.sage_label
    } else if feature == c.scaffold {
        c.scaffold_label
    } else if feature == c.signal {
        c.signal
    } else if feature == c.structural {
        c.structural_label
    } else {
        readable_twin(feature)
    }
}

/// How bright the darker twin of a chosen colour may be: dark enough to read as a name on paper,
/// about 4:1 against white.
const TWIN_LUMINANCE: f32 = 0.21;

/// A chosen colour darkened as the palette's twins are (about 0.83 of each channel), and further
/// until it is no brighter than [`TWIN_LUMINANCE`], so a pale yellow still names its feature.
fn readable_twin(color: Color32) -> Color32 {
    let scale = |c: Color32, by: f32| {
        let ch = |x: u8| (f32::from(x) * by).round().clamp(0.0, 255.0) as u8;
        Color32::from_rgb(ch(c.r()), ch(c.g()), ch(c.b()))
    };
    let luminance = |c: Color32| {
        let lin = |x: u8| {
            let v = f32::from(x) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    };
    let mut twin = scale(color, 0.83);
    for _ in 0..12 {
        if luminance(twin) <= TWIN_LUMINANCE {
            break;
        }
        twin = scale(twin, 0.88);
    }
    twin
}

/// The colour of a feature on the map, by the family the map's layout gave it. The three families
/// past the palette are for features told apart only by name: gene structure that is not coding,
/// the scaffolding a construct is built with, and a bare in-frame signal.
pub fn role_color(role: bios_layout::overview::display::FeatureRole) -> Color32 {
    use bios_layout::overview::display::FeatureRole;
    match role {
        FeatureRole::Coding => TOKENS.color.coding,
        FeatureRole::Promoter => TOKENS.color.promoter,
        FeatureRole::Regulatory => TOKENS.color.regulatory,
        FeatureRole::Structural => TOKENS.color.structural,
        FeatureRole::Sage => TOKENS.color.sage,
        FeatureRole::Scaffold => TOKENS.color.scaffold,
        FeatureRole::Signal => TOKENS.color.signal,
    }
}

/// The darker twin of [`role_color`], for a name and its leader line.
pub fn role_label_color(role: bios_layout::overview::display::FeatureRole) -> Color32 {
    use bios_layout::overview::display::FeatureRole;
    match role {
        FeatureRole::Sage => TOKENS.color.sage_label,
        FeatureRole::Scaffold => TOKENS.color.scaffold_label,
        FeatureRole::Signal => TOKENS.color.signal,
        _ => label_color(role_color(role)),
    }
}

/// Where the middle of the interface font's lowercase letters sits above the baseline, as a share
/// of the type size: half of Instrument Sans's x-height. Text the web app centres on a line
/// (`dominant-baseline: middle`) has its baseline this far below that line.
pub const SANS_MIDDLE: f32 = 0.255;

const SANS_FACE: &str = "sans";
const MONO_FACE: &str = "mono";

/// A weight of one of the two variable faces. The fork of egui that Bios draws with reads a
/// font's variation axes, so a weight is the same file registered again with its `wght` axis set,
/// under a family of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    /// 550, the web's button weight: the variable cut exists so the interface can use it.
    Book,
    Semibold,
    /// 650, the web's emphasised small labels.
    Heavy,
    Bold,
}

impl Weight {
    const ALL: [Weight; 6] = [Weight::Regular, Weight::Medium, Weight::Book, Weight::Semibold, Weight::Heavy, Weight::Bold];

    /// The weight as a style sheet states it.
    pub fn css(self) -> u16 {
        match self {
            Weight::Regular => 400,
            Weight::Medium => 500,
            Weight::Book => 550,
            Weight::Semibold => 600,
            Weight::Heavy => 650,
            Weight::Bold => 700,
        }
    }

    /// Where on a face's weight axis this weight is drawn.
    fn wght(self, face: &str) -> f32 {
        if self == Weight::Semibold && face == MONO_FACE { MONO_SEMIBOLD_WGHT } else { f32::from(self.css()) }
    }

    fn font_name(self, face: &str) -> String {
        format!("{face}-{}", self.css())
    }
}

/// The web app asks for the system mono at `font-weight: 600`, and a browser on macOS draws that
/// heavier than the font's own 600: it takes the Semibold instance and, because Semibold carries no
/// bold trait, emboldens it again. Measured on the reference pictures at 2x, a letter's stem is
/// 3.7px where the font at 600 gives 2.7px; this is where on the axis the font gives the same stem.
const MONO_SEMIBOLD_WGHT: f32 = 750.0;
/// SF Mono's second axis, the thickness of horizontal strokes. Its named instances from Regular to
/// Semibold all sit here, and the axis's own default is the Light's.
const MONO_YAXS: f32 = 325.0;

/// Instrument Sans at a stated weight.
pub fn sans_weight(size: f32, weight: Weight) -> FontId {
    FontId::new(size, FontFamily::Name(weight.font_name(SANS_FACE).into()))
}

/// The sequence face at a stated weight, as a browser draws it (see [`MONO_SEMIBOLD_WGHT`]). Where
/// SF Mono is not installed this is the toolkit's own monospace, which has one weight.
pub fn mono_weight(size: f32, weight: Weight) -> FontId {
    FontId::new(size, FontFamily::Name(weight.font_name(MONO_FACE).into()))
}

/// Registers `data` once per weight, each as a family that falls back to `fallback`'s fonts.
fn add_weights(fonts: &mut FontDefinitions, face: &str, data: Option<&FontData>, fallback: &FontFamily) {
    let rest = fonts.families.get(fallback).cloned().unwrap_or_default();
    for weight in Weight::ALL {
        let name = weight.font_name(face);
        let mut family = Vec::with_capacity(rest.len() + 1);
        if let Some(data) = data {
            // An axis a face does not have is ignored, so the sans takes only its weight.
            let coords = VariationCoords::new([(u32::from_be_bytes(*b"wght"), weight.wght(face)), (u32::from_be_bytes(*b"YAXS"), MONO_YAXS)]);
            fonts.font_data.insert(name.clone(), Arc::new(data.clone().tweak(FontTweak { coords, ..data.tweak.clone() })));
            family.push(name.clone());
        }
        family.extend(rest.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Instrument Sans for the interface, titles at Bold, and the system's SF Mono for sequence when it
/// is installed.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let sans = FontData::from_static(include_bytes!("../assets/fonts/InstrumentSans.ttf"));
    fonts.font_data.insert("InstrumentSans".into(), Arc::new(sans.clone()));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "InstrumentSans".into());
    let sf_mono = std::fs::read("/System/Library/Fonts/SFNSMono.ttf").ok().map(FontData::from_owned);
    if let Some(data) = &sf_mono {
        fonts.font_data.insert("SFMono".into(), Arc::new(data.clone()));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "SFMono".into());
        // The interface face has no ⌘ ⇧ ⌥ ⌃, which every shortcut in a tooltip is written with; a
        // browser takes such a glyph from a system face, and so does this.
        fonts.families.entry(FontFamily::Proportional).or_default().push("SFMono".into());
    }
    add_weights(&mut fonts, SANS_FACE, Some(&sans), &FontFamily::Proportional);
    add_weights(&mut fonts, MONO_FACE, sf_mono.as_ref(), &FontFamily::Monospace);
    ctx.set_fonts(fonts);
}
