# Parity with the Bios web app

The native app is meant to be the web Bios, 1:1, running on your own machine with no account.
This file tracks every piece of the web app's Edit view and how far its port has come. The
spec is the web app's own code; each piece names the files it comes from.

Status: **missing**, **partial** (exists but differs), **matches** (checked side by side against
the web).

Score: the share of drawn pixels that match the web reference within 2 points, for that region,
on a private lab construct at 1440×900, against the web app built without its assistant
(`VITE_AI=off`), which is the layout Bios native follows. Measured with the parity harness. The harness drives the web
app with JavaScript, so it lives outside this repository (in `bios-parity`, next to it).

Left out on purpose: sharing, accounts and the account menu, the assistant chat panel (your own
agent connects over MCP instead, so Build's "Ask Bios" is not here either), the old pickme
plate grid and BLAST in Verify, project avatars and invitations.

## On Windows

Bios is one source tree and differs only in how it is packaged, but a few things a Mac has are
deliberately not matched, and this is the list of them.

| Piece | On a Mac | On Windows | Why |
|---|---|---|---|
| The title bar | None: the window's content runs to the top edge and the traffic lights sit inside the 38pt head | The system's own title bar, above the head | Windows draws no traffic lights, and its close, maximise and Snap Layouts buttons are worth more than 32px and a seam. Drawing our own would mean a `WM_NCHITTEST` reply for Snap Layouts, which needs `unsafe`, which Rust rule 1 forbids. |
| Updating itself | Replaces itself where it is installed, and an update an agent runs closes an open window and opens it again | Replaces itself in its folder while it runs; an update an agent runs leaves an open window on the old version and says to open Bios again | Windows lets a running program be renamed but not overwritten, so the programs are renamed aside and the new ones renamed in (`bios-update`'s `portable`); craft-update's own Windows update insists on an Authenticode signature Bios does not have. Closing a person's window from another program is left to the person. |
| Bringing the window to the front | `open -a` raises it | Starts it when it is not running; does not raise it when it is | `show_in_bios` already spawns `bios.exe`; only activation is missing, and it already says "ask the person to bring Bios to the front". |
| The sequence font | The system's SF Mono, with its weight axis | The toolkit's own monospace, one weight | SF Mono is not on Windows. The bases still read; they are a little flatter. |
| Noticing a file changed by another program | One `stat`: the change time moves even when the length and modification time do not | Reads the file's bytes as well | Windows keeps no change time, so a rewrite to the same length with the modification time put back leaves nothing in the metadata that moved. Bios reads the bytes rather than hand back a stale plasmid; the parse, which is the expensive half, is still skipped. |

## Foundation

| Piece | Web source | Status |
|---|---|---|
| Colour, size, radius and shadow tokens | `design/tokens.css` | matches (`theme.rs`) |
| Font weights 400–700 incl. 550 and 650 | `design/fonts.css` | matches (`theme.rs`) |
| Ghost / solid button, segmented group, glass | `design/primitives/button.css` | ported (`primitives.rs`) |
| Lucide icons | `lucide-react` imports | ported (`icon.rs`, `lucide.rs`) |
| Focus ring, row hover/active | `styles.css` `:focus-visible`, tokens §rows | ported |

## Shell

| Piece | Web source | Status | Score |
|---|---|---|---|
| Head band, columns, gaps | `App.tsx`, `layout/AppLayout.tsx` | matches | |
| Places (Edit / Build / Verify) | `layout/PlaceStrip.tsx`, `placeStrip.css`, `mode.tsx` | **differs on purpose** (Max, 2026-11-22, changed again 2026-11-27 and 2026-11-28): no 60px strip and no Bios mark. The places were 30px rows in the sidebar, then words at the head band's right end; they are now one small group of icons at the head band's LEFT end, right of the panel toggle, modelled on the Claude app's switch between its chats and its code (Max, 2026-11-28: "the tabs should be up in the left with an icon like here in claude"). The glyphs are the web strip's own (`PEN_LINE`, `BLOCKS`, `CIRCLE_CHECK`), each saying its name and chord on hover, and the group stands at the same spot whether the sidebar is shown or away, because it switches the window and not the project. The sidebar is the project again: a row there says "a thing in this project", and which of Bios you are in is not one of those. Pressing the place you are in does nothing, as its row did. What shares the band — the tab strip — starts clear of them. The toggle in the head's first row (right of the traffic lights) puts the panel away and sits at the tab strip's left end while it is away |
| Project sidebar: header, rows, folders | `layout/SessionNav.tsx`, `explorer.css` | **differs on purpose** (Max, 2026-11-22): one column from the window's left edge; the project's name leads to all projects (no "‹ All projects" row); folders are collapsible sections (small muted header, chevron on the right, + for a new plasmid in it on hover), open until shut, the shut ones remembered per project; plasmids in no folder under "No folder" at the end; Verify's list sits under the same head | |
| Sidebar right-click menus, rename, delete confirm, drag | `layout/RailMenu.tsx`, `SessionNav.tsx` | partial (folder delete has no command; no keyboard tree navigation) | |
| Sidebar resize 168–420 | `layout/RailResizer.tsx`, `railWidth.ts` | matches | |
| Plasmid tabs | `layout/TabStrip.tsx`, `tabStrip.css` | matches (a tab dragged over its neighbours moves as it goes) | tabs 99% |
| Two plasmids at once: split view | none | native only (Max, 2026-11-25): Window > Open to the Side (⌘\) or a tab's "Open to the side" puts a second editor beside the first, side by side only, each with its own tabs, the divider dragged (each side at least 360 wide, double-click halves it). One plasmid on both sides is one working copy: an edit shows on both at once and is saved once. A press on a side makes it the one worked on: its tab in front carries the place's colour, the other's is grey, and menus and keys act on it; the pill, cards, menus and Find float only over that side. Closing a side's last tab closes the side. Held binders belong to one side | |
| Two plasmids at once: a second window | none | native only (Max, 2026-11-25): Window > Open in New Window (⌥⌘N, since ⌘⇧N is New Project) or a tab's "Open in new window" opens a whole Bios window on the same project in the same process: its own sidebar, place, tabs and editors, which can split too. The same plasmid in two windows is one working copy. The window in front is the one menus and keys act in; going to a window that shows another plasmid saves first. Closing a second window closes only it; switching project closes the others. Sheets that stand over the whole window (⌘P, Settings, prompts, dialogs, the documentation) open over the main window. Only the main window's tabs come back on the next launch. A tab cannot be dragged out to make a window. The second window's traffic lights sit where the system puts them | |
| Name, length, description over the map | `editor/PlasmidTitle.tsx` | matches | |
| All projects page | `projects/ProjectsHome.tsx`, `ProjectsRail.tsx`, `ProjectMap.tsx`, `projectFilter.ts`, `pinned.ts` | differs on purpose: it lists the folders opened lately (Bios opens folders anywhere, like a code editor), a card's foot has a third line saying where its folder is, an Open folder tile sits beside New project, and a card can be removed from the list; otherwise as checked side by side at 1440×900 (no Shared row, ask box, people or Share: local only) | |
| Settings: Appearance, Keyboard, About | `platform/SettingsModal.tsx`, `keys/KeyboardSettings.tsx`, `keymap.ts` | matches (checked side by side; no Account, update check or demo switch) | |
| ⌘P Go to plasmid | `explorer/FilePalette.tsx`, `matchTree.ts` | matches (looked at; lists the project's plasmids, not files) | |
| How Build / Verify work (sheet, ⌘/, ?) | `intro/*` | matches (looked at; the web has no Edit sheet) | |
| Welcome sheet (Help > How Bios Works, ⌘/ on the projects page) | none | native only (Max, 2026-11-23): opens by itself on the first launch until closed; folders, history, the agent connect line with Copy, updates; New project and Open folder | |
| Report a problem (Help > Report a Problem…, `report_problem`) | none in the window | native only (Max, 2026-11-30): a person or their agent tells the people who make Bios that something does not work, and usebios.bio keeps it as a report. One command, so the window, the command line and MCP send it the same way: a line and a few sentences, with Bios's version, the operating system and who sent it from where, posted to usebios.bio/api/report, the site's endpoint for Bios's reports. Everything is checked before it leaves, with the site's own limits, and a report holding a sequence is refused on this computer rather than sent. An agent is told to show the person what it will send and send only once they agree, and its client asks first because the command counts as a change. A report that did not go keeps what was written and says why | |
| Sign up for news: the first screen (Help > Sign Up for News…, `sign_up_for_news`, `sign_up_with_google`) | none | native only (Max, 2026-12-07): a first launch opens one screen before the app, the sign-up on the left and a calm welcome on the right (pUC19's map drawn by the editor's own renderer and turning slowly, "Welcome to Bios", one line); the four-things welcome sheet waits under Help. Continue with Google opens Google sign-in on usebios.bio in the browser and waits up to ten minutes for it (`sign_up_with_google`, not offered over MCP); or a name and an email address, both needed, posted to usebios.bio/api/join, which mails a link to finish the sign-up (double opt-in): the screen says to check the email. Not Now is always there; signed up or skipped it never opens by itself again, and Help is the only way back. A launch that ended while it was up shows it again. The name and address go with Bios's version and the operating system, nothing else. Every sign-up carries a session and signs this computer in, with no password (Max, 2026-12-07): when the site says the session is done (the link clicked, or Google finished) the account and its device token are kept in `account.json` beside the settings, readable by its owner alone; a sign-up still waiting for its link is asked about every 3 s while the screen says to check the email and once at each later launch, for 30 days. Settings > About says who is signed in and can sign this computer out; `account_status` says it to an agent, never the token. `BIOS_SITE_URL` points it at a stand-in and `BIOS_BROWSER=print` writes the page in place of opening it. Something that did not go keeps what was typed and says why, the site's own sentence as it is | |
| Project notes (`NOTES.md`, `read_notes`, `add_note`) | none | native only (Max, 2026-12-01): a project keeps notes in NOTES.md at the top of its folder, as a codebase keeps AGENTS.md: what it is for, what was decided and why, what is under way. Plain Markdown the person can read and edit; Bios only adds an entry at the end, under the date and who wrote it. An agent gets them without asking, with open_project, what_is_open and, connected to one project, on connecting, and is told to add a note when it finishes or decides something. Not yet shown in the window: a Notes page is the next round | |
| Documentation under Help | `docs/DocsPage.tsx`, `manifest.ts`, `public/docs/*.html` | matches (checked side by side; the text is the web's and still speaks of the browser and the assistant) | |
| Tabs come back when a project opens; quitting with an unsaved change asks | `workspace/tabs.ts`, `restoreTabs`, `platform/unsaved.ts` | ported (the quit question is not exercised by a test: it needs a real window close) | |

## Editor

| Piece | Web source | Status | Score |
|---|---|---|---|
| Map / rows split with handle | `editor/PlasmidEditor.tsx` | matches | |
| View modes: map, both, sequence | `editor/MapControls.tsx` | matches | |
| Map style: circular, linear, fold | `editor/MapControls.tsx` | partial (fold greyed: Bios cannot fold) | |
| Floating glass toolbar | `MapControls.tsx`, `HistoryControls.tsx` | matches (scrim blur not drawn). Differs on purpose (2026-12-05, Max): it stands in the top right corner of the sequence (on the map's top line in map only), always there; the foot is kept for Find and the selection, and Find no longer takes the view and Back with it. The rows start under it; the enzymes popover hangs below its button | toolbar+nav 100% |
| Navigator strip with range label | `editor/overview/MapMinimap.tsx` | matches, with one addition **on purpose** (Max, 2026-11-23): the rail marks the construct's primers, which the web's rail does not (neither app's map draws oligos; they have their own lane in the rows). Each is a tick in the primer colour inside the feature band, at least 3px wide so a 20-mer on a 6 kb plasmid is still findable, half the band tall on its top edge reading forward and its bottom reading reverse, as the rows hang their primer lanes off the duplex. Drawn over the features and over the window's scrim, so one outside the window is as easy to find as one inside; a primer over the origin is a tick at each end. The Binders layer takes them off the rail as it does their lane. A construct with no primers draws exactly as before | |
| Zoom and pan on the map | `overview/PlasmidOverview.tsx`, `viewport.ts`, `useViewport.ts` | matches (the zoom eases toward an accumulating target at `ZOOM_RATE` 22, frame-rate independent; a circular map unrolls into the line between widths 0.62 and 0.3, `renderMorph`: backbone, bands, heads and names along the band, no scale or cuts mid-unroll, as the web; clicks mid-unroll read off the ring or the line by the viewport's projection and catch no feature, as the web's `fracAt`) | widths 1 / 0.5 / 0.4 / 0.3 against the web: same drawing |
| The flywheel (wind a ring up, it spins, sparks, blurs, burns and rolls off; Go get it) | `overview/flywheel.ts`, `useFlywheel.ts`, `PlasmidOverview.tsx` (carriage, `Flames`, `RpmReadout`), `styles.css` `.overview-rolled` | matches (physics and its 22 tests ported exactly; the blur is five faint copies of the ring, egui having no blur filter; the glow is drawn where browsers draw it, inside the rim; the spark seed starts at 1, not the clock; never turned off for reduced motion) | each stage against the web, caught with `--flywheel` |
| Cut-site names on the map | `PlasmidOverview.tsx` `layoutLineAnnotations` | matches | map 100% |
| Where the viewing controls live | `editor/MapControls.tsx`, `editor/HistoryControls.tsx` | **differs on purpose** (Max, 2026-11-25): what changes what you SEE sits in the map's own top right corner (`bios_ui::map_tools`) — circular/linear/fold and the View popover of layer switches, opening downward. The floating row at the foot keeps what changes what you EDIT: Back/Forward, the view trio (map/split/sequence, which stays because it is how the map comes back), the enzymes to cut with, and Contents. The corner shows only while a map is on screen | |
| Map drawing (ring and line) | `editor/overview/` | matches, except: **differs on purpose** (Max, 2026-11-25) the line is centred on everything it draws, names and cut labels included, and kept clear of the title when there is room; the web centres the lanes and keeps 92 px under the axis, which left a short pane's map high with a gap beneath (`line_map.rs` `centring_shift`) | |
| Primers on the map | — (the web's map draws no oligos) | **differs on purpose** (Max, 2026-11-25): the construct's `primer_bind` features are drawn on the map, always, in a track of their own off the backbone — between the axis and the feature lanes on the line, a thin ring hugging the backbone on the ring, with the feature lanes nesting below it either way. Each oligo is a slim arrow with its head at the 3' end, so the shape says which way it reads, as the rows' ribbon does; overlapping primers stack into up to three lanes; the name is set beside the 5' end where it fits without crossing another oligo in that lane. Lighter than a feature everywhere: a band under half as thick, smaller type, the rows' own primer violet, and never a flag out in the margin, so a map with twenty-two primers still reads as a map of its features. The track starts clear of the cut hashes. The new Primers layer takes it off, and with it off the map is laid out exactly as it was before the track existed — which is what the parity harness turns off to compare against the web. Not drawn mid-unroll, as the cuts and the scale are not (the features step past the track there, so nothing jumps), and not hit-tested: a press on an oligo places a caret as the backbone does (`scene.rs` the primer track, `ring_map.rs` `ring_primers`, `line_map.rs` `line_primers`) | |
| Amino acids and ORFs in the rows | `rows/RowTranslations.tsx`, `translations.ts`, `SequenceRows` `findOrfs` | matches (a coding feature through the origin is not translated) | |
| The rows follow a zoom of the map | `editor/PlasmidEditor.tsx` 660-824 | matches (a zoom by hand scrolls the rows to the map's window, a pan does not, an echo of the rows' own click does not; the map alone at 9 px a base turns to the sequence behind a 500 ms door, and zooming the rows back out returns to the focus it came from) | |
| The strip | `editor/PlasmidEditor.tsx` 706-830, `rows/SequenceRows.tsx` (`strip`, `zoomLine`, 248-460, 764-832, 1153-1241, 1316-1335, 1566-1585) | partial (in the split the map pane becomes the rows' own row, unwrapped, at 9 px a base, opening on the map's window behind a 500 ms door: features, primers, parts, ORFs, cuts with their names, amino acids and the selection, the weld on the pane's middle, the last base in view at the right; plain scroll slides it, pinch or ⌘-wheel zooms about the base under the pointer to 48 px a base; the seam draws and drags its window; the rows below follow its zoom; a caret put outside it from elsewhere slides it; zoomed under 7 px a base it hands back and the map flies out to that stretch at 5 px a base; leaving the split or the construct puts the map back. Not yet: Find's captions, as on the web; a primer's end grip shows but does not drag, as on the web) | strip side by side by eye |
| Rows zoom, edge scroll, double-click a selection | `rows/SequenceRows.tsx` (`onWheel`, `edgeScroll`, `onPointerUp`) | matches (pinch or ⌘-wheel about the base under the pointer; under 7 px a base the rows hand back to the map at the base in their middle, the map zooming to a quarter of the construct or 5 px a base, and come back at 16 px a base; a drag held at an edge scrolls on; a double-click opens the selection's menu, a single click collapses after 280 ms) | |
| Sequence rows | `editor/rows/` | matches (native also draws joined features as segments and cut staircases across rows, from web work that was never shipped) | rows 100% |
| Layers, base colour, label density | `leftpanel/ViewTab.tsx`, `editor/layers.ts` | partial (Features, Enzyme names, Binders, ORFs, Amino acids, Reverse strand, Position ruler, Interactions, Parts, the counted Splice-map hits toggle, base colour and density honoured; the rest greyed), with one row of native's own: **Primers differs on purpose** (Max, 2026-11-25), under Features and on by default, for the primer track the web's map has nothing of (see "Primers on the map"). It is not Binders, which is the web's `layerVisibility.primers` and governs the oligo lane in the rows | |
| Interactions layer | `rows/RowInteractions.tsx`, `overview/chords.ts`, `interactions.ts` | matches (a lane of brackets and stubs per row, chords through the ring, brackets over the line, hover in either view greys back what is not wired; checked side by side on wrap_demo and the lab construct) | |
| Parts lane | `rows/RowFeatures.tsx` (`TRACK.parts`), `SequenceRows.tsx` | ported (`/pragma="Teselagen_Part"` features in their own lane, outermost; left off the map and the feature lists. Not compared side by side: the parity harness seeds the web through its server, which drops parts) | |
| Enzyme dial and Enzymes panel | `EnzymesMenu.tsx`, `EnzymesPanel.tsx`, `enzymeList.ts` | matches (the dial's names-off note and All enzymes door; the panel's search, Common / All / IIS / Blunt, groups, on-the-map toggle and sites; also the `list_enzymes` command. Enzymes put on the map by name are not drawn lit) | |
| Contents panel | `editor/Inspector.tsx`, `leftpanel/PropertiesTab.tsx`, `propParts.tsx` | matches (General, Interactions with the idle line, Features with show/hide, Parts from the parts lane and Binders from the held binders, one row per oligo with its strays and remove) | |

## Cards, menus, find

| Piece | Web source | Status |
|---|---|---|
| Feature card | `editor/FeatureCard.tsx`, `feature/ActsOn.tsx` | matches (Acts on is written with `set_feature_actions`: free verbs with the construct's own as suggestions, several targets, remove, lands on a tick or a 600 ms pause, turns Interactions on; checked side by side) |
| Primer hover card, cut hover card | `primer/PrimerCard.tsx`, `CutHoverCard.tsx` | matches for the primer card (checked side by side on the lab construct and wrap_demo, 2026-11-22: the whole drawn box with its name answers, the card sits by that box, stays up with the menu open and through an end drag, and comes in with `sr-in`); the cut card is not shown, the rows always print the names |
| Selection readout pill and its verbs | `editor/SelectionReadout.tsx` | matches (the numbers, the verbs easing into their hover, `sr-in`). Differs on purpose (2026-12-04/05, Max: "hidden … not always where you expect it"; "right there where I am making it"): one home, the foot of the pane, centred, or on the Find bar's line beside it (right, else left), giving up GC, then the range, then a Find note before it would leave the line; never hidden while there is a selection, not while dragging, over a primer or on a Find hit, which it describes (the hit's strand, or how the alignment fits); always `bp · Tm · GC`, a Tm it cannot give is `Tm —`. The verbs, + Primer and + Annotate (was + Feature), stand in a small pill by the number on the selection's last base, after its length and Tm, once the drag is let go of; only with that number off screen do they ride in the foot pill. Both open the one sheet, a popover above the foot pill |
| Right-click menu | `editor/rows/RowMenu.tsx` | partial (Binder and Remove binder ported; Translate this floats frames ±1–3 over the selection, held per open plasmid and never saved, and removes them; adds Remove feature, which the web did through its assistant) |
| Find in the plasmid (⌘F) | `editor/FindBar.tsx` | matches (Alignment the default and Exact; see Binders and Find below for the size limit). Differs on purpose (2026-12-04/05, Max): the bar stands at the foot, where only it and the selection pill stand, its field growing with the query so a pasted sequence is seen whole, and holds only the query, count, mode (two icons, ≈ Alignment and = Exact) and steps; the web's Keep is gone (2026-12-05: a binder is still made from the selection's menu); what the current hit is (`minus strand`, or `22/28 nt aligned · … · would prime`) is said by the selection pill beside it; the web's pill under the bar, which covered the map, is gone. Native only: each place Exact lands is drawn as a ribbon in the primer lane, in the selection's blue, with its strand and direction, for as long as the bar is open, so it stays seen while the person clicks elsewhere |
| Binders, binder hover card, Find's alignment drawn, primer end drag | `binders.ts`, `BinderCard.tsx`, `alignment.ts`, `find/useProbeHits.ts`, `rows/RowProbe.tsx`, `readoutYield.ts`, `primer/PrimerDrag.tsx` | ported (2026-11-22). Differences: every query is aligned by Smith-Waterman on its own thread, up to 60 M cells (about 2 s; a 5.3 kb query on a 6 kb circle), and the bar says the limit where the web hands larger queries to minimap2 up to 50 kb. On purpose (2026-11-25, Max): the rows no longer caption each alignment (`RowProbe.tsx`); the current hit's sentence is on the selection pill, each alignment is labelled only `probe` on the rows, and any hit says how it fits in a card when the pointer is on it |
| New-feature sheet: name, why it's here, direction, what it serves, what it is | `editor/AskSheet.tsx`, `feature/newFeature.ts` | partial (every field, through `add_feature`'s new category, why and serves). Differs (2026-12-04/05, Max): called Annotate; a white popover rising from the foot pill with a point aimed at it, off the bases it is made from, not over the map; + Primer opens the same sheet, narrower: name, strand and the verdict (`unique · clean`) |

## Last 10%

| Piece | Web source | Status |
|---|---|---|
| Hover, focus, cursors, tooltips on every control | `styles.css` | partial (the Edit place checked 2026-11-22: hovering a feature or primer washes it into its bases; the primer grip, the ask's toggle (pointer) and verdict (help) have the web's cursors; tooltips draw ⌘ ⇧ ⌥ ⌃; the grip says Drag to resize the primer. Tooltips come up after egui's 0.5 s, where a browser's `title` waits on the system) |
| Motion: 120 ms ease, reduced motion respected | `DESIGN-PHILOSOPHY.md` §6, `styles.css` | partial (buttons, segments and the pill's verbs ease into hover over 0.12 s with CSS's `ease`; the pill, primer card and feature card come in as `sr-in` / `feature-card-in`; the primer grip fades over 0.1 s. Not yet: other panels' entrances, reduced motion, which egui cannot read. The map's motion is its own piece above) |
| Keyboard: ⌘1–9, ⌘W, Ctrl-Tab, ⌘B, ⌘\ | `keys/commands.ts` | matches (every row of `COMMANDS` has its chord, checked 2026-11-22; ⌘\ opens the assistant, which is left out; the Windows-only ⌥⌘← → are not bound) |
| Empty states, drop overlay, floating banners | `PlasmidEditor.tsx`, `AppLayout.tsx`, `layout/fileDrop.ts` | partial (several files drop at once behind the overlay, with one sentence for what could not open; it says "project" where the web says "session") |

## Scores so far

| Date | Change | lab construct | wrap_demo |
|---|---|---|---|
| 2026-11-21 | Baseline before the port | 17.6% | 22.0% |
| 2026-11-21 | Shell, editor chrome, cards and rows ported | 99.6% | 91.7% (the web shot's ring keeps the turn of the plasmid opened before it) |

## Functions still to build (from the functional inventory, 2026-11-21)

Everything the web app does, except sharing, accounts, the assistant and ordering from vendors.
Size: S under an hour, M half a day, L several days.

### Edit

| Function | Web source | Size |
|---|---|---|
| Import SBOL | `packages/formats` | L |
| Fold (ViennaRNA): waiting on a licence decision | `fold/`, `packages/fold` | L |

### Build (the whole place)

Ported. A backbone opened with two enzymes or a region, inserts pasted or taken from the project,
one Gibson design and one plasmid each, kept in a build folder that is the backbone, with a table
of deduplicated pieces to order. Everything goes through the engine, so an agent can do all of it.

| Piece | Web source | Status |
|---|---|---|
| Typed folders on disk: `.bios/folder.json` and the drawer beside it | `shared/folders.ts`, `server/workspace/sidecar.ts` | matches (payloads are plain JSON, not gzipped, so a design can be read with `head`) |
| Naming a build folder, and reusing one holding these bases | `layout/folderNaming.ts`, `build/buildFolder.ts` | matches (its own tests, with the web's cases) |
| Which enzymes can open a backbone, ranked by cut count | `build/openings.ts` | matches |
| Pasted FASTA / sheet / lines into rows | `build/intake.ts` | matches |
| The order across a folder, TSV and .xlsx | `build/order.ts` | matches (the workbook is written by hand, no zip crate) |
| Commands: list/read a build folder, set its cut, design, build, list/drop designs, the order table | the folder routes in `server/http/app.ts` | matches (eight commands, each tested through `Session::execute`) |
| The cut bar on the map: pickers, the other arc, unique/all, how much leaves | `build/CutBar.tsx` | partial (the swap says "other arc": the web's ⇄ is not in the interface face) |
| Picking a cut site on the map | `useBuild.tsx` `chooseCut` | partial (a press near a site picks it; the ticks do not yet wear 1 and 2) |
| The design on the map: band, arms, one run per piece, seams and their temperatures | `PlasmidOverview.tsx` band layer, `useBuild.overlay` | matches (ring and line; the ring gives up margin for it) |
| The opening washed out, and the features leaving with it drawn dim | `PlasmidOverview.tsx` `dimSpan`, `bands.ts` `overlapFraction` | matches |
| Before/after scrub | `CutBar.tsx`, `useBuild.tsx` `stage` | matches (the product is read for the row on screen, when it is asked for) |
| The console: intake, rows with the pieces bar and warnings, problems first, the bottom overview | `build/BuildConsole.tsx` | matches |
| Files in: dropped anywhere, or picked; sheets through the intake parser, the rest read as sequences | `useBuild.tsx` `addFiles`, `layout/fileDrop.ts` | matches |
| The list windowed, with an overdraw either side | `BuildConsole.tsx` the window | matches (a thumb instead of the host's scrollbar) |
| Compute off the drawing thread, with progress | `useBuild.tsx` `compute` | matches (a thread with its own session, one design per insert) |
| The folder's page: backbone, cut, gel bar, clipped features, designs with recipes, linear map per design, to-order table | `build/FolderBuild.tsx` | matches (a stale design says so in words, not on a badge) |
| Build folders in the panel: BUILD's icon and colour, New build | `layout/folderTypes.ts`, `SessionNav.tsx` | matches |
| A job folder's page | none | **native only** (Max, 2026-11-27): the web's Build is one backbone and a list of inserts; a job folder is a table, so its page answers "did it understand me" instead — the method's own title and sentence from its `about()`, the parents with how many lines name each, the inserts with their lengths, the distinct openings **as the person wrote them** (`EcoRI..HindIII`, not a resolved place with no spelling), how many lines make something, and every line that would not read with its reason and line number. Pressing a parent or an insert opens it in the editor beside the panel. Everything on the page is a `read_job` answer; the page works nothing out, so an agent reading the same job sees what it does. **Run** works every child out on a thread of its own (`plan_job` reads every parent and runs the method once each; 10,000 rows is about five seconds, which between frames would be the window gone) and the page becomes what it found — planned and checked, how many need you, how many things to buy, and the children that want a person before anything else, because the rest is a count. Nothing is saved. **The page says when it is stale:** the plan remembers the table it was worked out from, and the table or a parent changing anywhere makes it say "edited since you ran this" rather than read as current. **Pressing a parent** opens it beside the panel with what this build does to it drawn on it: the stretch the opening removes is washed and the features leaving with it drawn dim, from the plan's own `keeps` rather than worked out again here, so the cut drawn is the cut that will be ordered. One row is planned on the spot to get it, before Run and after. A backbone amplified outward from a point loses nothing and is drawn plain. **The primers that open it are held against it as binders**, by the name and bases the order will carry: a plan reports its pieces as bases and never as positions — the verification rests on that — so where each one sits is asked of the parent's own sequence, which is the question a binder already answers. They draw with their footprints, their cards and their melting temperatures, nothing is written to the file, and pressing the same parent again shows what is there rather than a second copy. **Every child** Run worked out is listed, drawn by the rows on screen so a job of ten thousand lays out a screenful and not ten thousand; pressing one shows what a reader believes it by — each junction's length, the temperature it melts at, whether those bases land anywhere else, the bases themselves, the order numbers it is made of, the ring drawn flat, **and its fragments standing over its own parent on the right** (Max, 2026-11-28: "the original build showed the fragments and the parent … so you click and on the right side it shows it there, like we had"). Which parent is the plan's answer, not a guess from the name: one insert into three backbones makes three children named after both, and pressing each opens the backbone it is actually built on. Once the job has been written down the child is also a plasmid of its own, and that gets a button on the row rather than the press, because how a thing is made is the only picture you cannot get anywhere else — the plasmid is in the sidebar by then. **What to buy** is grouped by the kind of thing it is — an oligo and a fragment a supplier makes are different products on different forms, and the kinds are the method's own words — with a piece nobody will make flagged on its own row, where the money is about to be spent, and a Copy beside each kind that puts that group on the clipboard a name and its bases to a line, which is what a supplier's bulk entry takes. **One button at a time:** Run while there is nothing to build or the list is stale, and "Make plasmids & order list" once there is, which writes every child as a plasmid of its own inside the order folder, with the sheets beside them, on a thread of its own |
| Where the build stands in the window | `build/BuildConsole.tsx` fills the work column | **differs on purpose** (Max, 2026-11-26, asked again and answered the same way 2026-11-28 — his written design for the places says the panel goes on the RIGHT, so this looks like a mistake and is not): the build is a narrow panel on the left and the plasmid you are checking fills the rest, so the window reads sidebar, build, plasmid. What is pressed in the panel opens in the editor beside it and the panel does not move, which is what makes checking a parent cost nothing. The divider drags and double-clicks back to half; the tab strip stands over the plasmid's column alone, and the panel is clipped to its own. The ported console is not drawn for a column this narrow — its map overflows and its bottom row overlaps — and is replaced there by the job page rather than reflowed |
| What a job's page says cold | none | **native only** (Max, 2026-11-27): the orders a job has already been frozen into are read off the folders on disk and stand at the top of its page, above what Run found, each with how many plasmids it made. The DNA takes two weeks to arrive and the window will have been shut a dozen times by then, so a page that knew only what this session did would say PROPOSED to somebody whose money is already spent; it says ORDERED instead, and still offers Run, because running costs nothing and the plan is genuinely not worked out. **If a parent has been edited since**, the order says so in its own words — named once however many of its children were built on it — and says which way round it is: the order recorded what it was built from and stays true, so it is the live job that has diverged. Reading it the other way would send somebody to re-order DNA that is correct and already paid for |
| Build hands its plasmids to Verify | none | **native only** (Max, 2026-11-27): `verify_order` makes a verification whose maps are the plasmids one frozen order wrote, named after that order, and the window goes and stands in front of it. This is the loop closing: Verify's question is "which construct is in this well", and it is answered against the few things the build says it built rather than against everything in the project. By the order and not by the job, because a job frozen twice has two orders and only one of them is the tubes that came back. A folder that was not frozen as an order is refused by name, and the maps are copies kept in the verification, so editing one afterwards cannot move the plasmid the order says it made |
| What to do at the bench | none | **native only** (Max, 2026-11-28): pressing an order on a job's page opens what to do with it — every tube, what it makes, the one temperature it runs at, and what goes in it with the nanograms and the microlitres. Equimolar, so a piece's mass follows its length: the backbone of a Gibson wants fifty times the nanograms of a short insert, which is the arithmetic nobody does in their head and the reason this is worth drawing at all. A piece nobody has weighed yet still says what it must weigh, and one line at the top says how many are waiting and where to write what they came back at, so the sheet reads before the tubes are opened. The pieces are named exactly as `arrived.csv` and `assembly.csv` name them, because the number on the sheet is the number on the tube is the number in the recipe. Bounded at 60 tubes with a count of what is left: Max's own note is that ten thousand stops being a list and becomes a plate map, which is a later question, and the sheets in the folder always hold every one |
| What an assembly looks like | `PlasmidOverview.tsx` band layer, `useBuild.overlay` (one backbone, one opening) | **native only for a job** (Max, 2026-11-28): "they need to click and see the assembly to believe the view … and they can see this before they compute or also after". Pressing a child draws it as what it is made of — the ring laid out flat and to scale, one tile per piece in the order they go round it, each named as the order form names it, with how it is got. The web's band hangs off the backbone over its opening, which is a picture only Gibson fits: one opening, one insert. A job's method may be Golden Gate with six fragments and no opening at all, so what is drawn here is the CHILD, which every method makes. **The overlaps are drawn, not implied**: a 30 bp junction on a 2.8 kb ring is four pixels, so pieces nudged onto separate rows would read as pieces that merely touch — they do not touch, they overlap, and that overlap is the method itself. Each junction carries the temperature it was solved to, laid out across the bar and dropped where two would collide, since every one of them is listed under it. A piece that runs through the origin is two runs on screen and one piece in the tube. **The same picture before and after**: it is the plan, which exists the moment the job has been run, so pressing a child on a job already built shows what pressing it before building showed — a picture you could only see after committing would be no use for deciding whether to |
| What a build does to a parent, drawn on it | `PlasmidOverview.tsx` band layer, `useBuild.overlay` | **matches, and goes further** (Max, 2026-11-28): "the parent backbone and the inserts painted as bands above … you can see them, zoom in, see temperature or the overlap sequence highlighted". Pressing a parent on a job's page stands the insert off the ring over the opening it goes into — one run per piece, in the same colours the child's own legend uses, each junction carrying the temperature it was solved to — over the washed stretch that leaves. That much is the web app's picture, from the job's plan instead of the console's. **It survives the zoom**, which the web app's did not: past a magnification the map hands over to the strip, and a band four pixels of arc wide cannot say WHICH bases anyway. So the two junctions that land on backbone the child keeps ride the primer lane as ribbons, in the arm's own orange, carrying the parent's bases they will be copied onto and named "overlap · 65.2 °C". Only those two: a junction between two inserted pieces is in DNA this plasmid has never had. Not directional, because an overlap is double-stranded and belongs to both pieces, and an arrow would say something untrue about it |
| Starting a build | none (the web builds one backbone at a time, from the plasmid in front) | **native only**: `create_build`, `add_build_line` and `remove_build_line`, so a build can be begun at all. Before them a job could be read, run, frozen and verified, and nothing could make one: every job was a `combinations.csv` somebody wrote in a text editor, which no agent and no window could do. A line is resolved against the project BEFORE it is written - a parent that is not there, a feature no parent carries, a place that does not read - so a table nobody has run yet is still a table that reads. Nothing is copied into the build: the line names plasmids where they live, and the project keeps one of each. A build started this way keeps what it was started with - its method, the plasmid it opens and where - in the folder's own record, because each of those is a column of the table and an empty table has no line to carry one; a line that names its own still wins. So **a build is one parent opened one way, and what goes into it is a list**: `add_build_line` on such a build is `{"insert": "inserts/gfp"}` and nothing else, which is how a panel of variants is actually written. What the build is started with is read against the project at the moment it is started, in the same words a line is refused in, so a build that would open a plasmid that is not there, or at a place that does not read in it, is never made at all. **From Edit**, a plasmid's own menu offers "Put into &lt;the plasmid in front&gt; at &lt;the caret or the selection&gt;" - the parent is what you are looking at and the place is where you put the caret, so neither of the two things a wrong guess would cost money on is guessed. It lands in a build named after the parent, made if there is none, so a second thing put into the same plasmid joins the same table: that table is the panel of variants |
| The way into a build in Build, and the console retiring | the web app's Build is one backbone and a list of inserts pasted into it, reached by opening a plasmid first (`build/BuildConsole.tsx`, `build/CutBar.tsx`) | **native only** (Max, 2026-11-29): a build is started by saying what it opens. **New build** asks which plasmid with the project's own palette - not Build's column, which lists builds - makes the build named after it, and stands the parent beside its page, because the caret that says where it opens has to go in the parent. The page's **This build** section is the build itself rather than its lines: the parent, where it opens, and the two things you can do to a build that is not finished. Where it opens is never guessed and never typed - the only opening offered is the one the caret or the selection in that parent is already pointing at ("Open it at 52|53"), and only when the plasmid in front IS this build's parent, since a place read off another ring is a number from the wrong plasmid. Moving it moves nothing already in the table: every line carries the place it was written with, so a build you re-aim keeps on making exactly what it was making. **Put something in** asks the palette again and adds one line, so a panel of variants is one name per variant. The ported console is no longer where the Build place lands: with no job and no folder open it drew itself against whatever plasmid happened to be in front, so walking into Build put you in a half-filled design screen you had not asked for - and with nothing in front, all it could say was "open a plasmid to build from", which is not something you can do from a place whose column holds no plasmids. Build with nothing open now says so and names the two ways on; the console is a screen you arrive at, from a build folder's own "Build more" |
| Build's column: the builds and what they make | `layout/SessionNav.tsx` lists the project's files in every place | **native only** (Max, 2026-11-28: "the children are what we MAKE, they should be in the left"): Build's column is the project's builds, each opening out into the constructs it makes. The names come from the table's own first column, so a build says what it makes before anything has been worked out; Run fills in how long each one comes out and whether everything about it could be checked (a dot: Verify's green, or red where it wants a person, and quiet where it has not been run), and freezing marks the ones that are plasmids of their own. A name too long for the column loses its MIDDLE, not its end — one insert into three backbones gives three children that differ only after "into". Pressing one draws it on the page: the ring flat, its junctions and their temperatures, and its own parent on the right with the fragments over the opening. What goes IN — the parents, the inserts, where it opens — stays on the page, where there is room for lengths and line counts. Only the build whose page is open lists its children: reading a table and resolving every line of it is that job's own work, and no column is worth that for a build nobody pressed |
| Each place has its own column | `layout/SessionNav.tsx` shows the project in every place | **differs on purpose** (Max, 2026-11-28: "we start edit so i make stuff … then i click build then it transforms and on the left i now see the thing i am building … left is the menu for overview, and right is inspecting"): the left column is the place's own. Edit lists the project — its folders and plasmids — and no build's folders. Build lists the builds, each opening out into what it holds: its parents, its inserts, and the orders it has been frozen into with the plasmids each one made. Verify lists verifications, as it already did. **What a build makes stays in Build**: an order writes real plasmids into the job's folder, and they are listed where they were made rather than in the middle of the project. Pressing any row opens it on the right, which is the inspecting side. Each place's quick actions are its own too: Edit imports and makes plasmids and folders, Build makes builds, Verify makes runs |
| Each place has its own tabs | none | **native only** (Max, 2026-11-28: "I don't want in EDIT now we see the things to build as well, that is confusing … we keep it separate like we do in Claude"): Edit and Build are different views of the project, not one view with another panel beside it, so each keeps its own editors — its own tabs, its own plasmid in front, its own split. The parents, inserts and children a build opens to check them are the build's business, and coming back to Edit finds the plasmid you were editing, alone. The editors are swapped the way another window's are (`windows.rs`): the working copy waits in `App::copies`, so what was typed into a plasmid is still there, still unsaved, when you come back to it. The first time you go to a place it takes up the plasmid in front, so Build starts on what you were looking at and the ported console still has its backbone; after that each place keeps its own |
| Ask Bios | `BuildConsole.tsx` `askAI` | left out on purpose (no assistant) |

### Verify (the whole place)

Drop a run, place its samples on maps, align them on this machine with `bios-mapper` (the web's
mapper ported to Rust, byte-identical on A1, A7 and IUPAC), read the consensus differences, call
each file, copy the picks. Every action is an engine command (`create_verification` …
`export_alignment`, beside `map_reads`); the window drives them. Checked by looking on a real
paired, multi-member-gzip plate (8 wells, 2 maps) against the web's front door and board.

| Function | Web source | Status |
|---|---|---|
| FASTQ, plain and multi-member gzip | `reads/fastq.ts` | matches (`bios-core::reads::fastq`, the web's tests) |
| R1/R2 by name, then by the first record's cluster id | `reads/pairs.ts` | matches (`reads::pairs`, the web's tests) |
| Front door: name the run, drop reads and maps | `verify/LocalVerify.tsx`, `startVerification.ts` | matches |
| Verification folders side by side in the panel: folder → maps → runs with dots and notes | `SessionNav.tsx`, `sessionConstructs.ts` (`nestRuns`, `runNote`, `siblingLabels`) | matches (no right-click menu on a verification; delete is on the board's ⋯) |
| Maps copied into the folder, base fingerprints, staleness | `verificationFolder.ts`, `FolderVerify.tsx` | matches |
| The board: rows, chips (call colour + finding dot), drag between rows and to the tray, ×, clear with undo, add map from project or file, change map, rename in place, delete with confirm, open row with whole names and numbers, "every sample differs" sentence, tray hint | `verify/Board.tsx`, `boxOrder.ts`, `matchNames.ts` | matches (the web's tab for the folder is a static tab here; a row has no drop target of its own, a drop lands on the page) |
| Name matcher | `verify/matchNames.ts` | matches (the web's tests, on the real plate names) |
| Run per sample off the window's thread, progress, cancel | `useReads.tsx`, `ReadsDrop.tsx` | partial (cancel stops between samples; the mapper itself has no stop) |
| Results to differences and the three verdicts | `reads/mapperResult.ts`, `runView.ts` | matches (a circular run's overhang columns past the consensus are accepted, the web refused them) |
| Runs stored in the folder | `runCodec.ts`, server `saveRun` | partial (gzipped mapper JSON in the folder's drawer, not codec v5) |
| Alignment view: linear map with pins, pileup with zoom, pan, lane scroll and base hover, depth strip with navigator, ← → through changes, shift ← → file to file, Run again, Esc | `AlignmentView.tsx`, `MapperPileup.tsx`, `DepthTrack.tsx` | partial (no feature-click framing, no column mark, no "go to base" field; the map is drawn here, not by the editor's overview) |
| Calls 1/2/3 apart from the finding, advance to the next uncalled | `AlignmentView.tsx`, `callOrder.ts` | matches |
| Copy the picks | `Board.tsx` `copyWells` | matches |
| Downloads: consensus, SAM, coverage TSV, differences TSV, zip | `MapperFiles.tsx` | matches (zip written by Bios with the same nine files) |
| Help panel on an alignment | `AlignmentHelp.tsx` | matches (the intro sheet is the shared `intro.rs`) |
| Reads pane in Edit | `reads/ReadsPane.tsx`, `useReads.tsx` | missing |
| Free the reads | VERIFY.md | missing (not in the web either) |

### Everything else

Built since this list was made: the all-projects page, Settings with Keyboard, ⌘P, the Build and
Verify sheets, the documentation, tabs that come back and the quit question (see Shell above),
and GFF3, JBEI SEQ XML and Teselagen JSON import (`bios-core::interchange`). A project deleted
from its card goes to the system Trash after an inline confirm, and can be put back from there;
"remove from list" only forgets it. There is no `~/Bios`: any folder opens as a project, read from
its files, and becomes one (`bios.json`, `.bios/`) on its first change. The recent folders are the
registry the window, `bios-cli` and MCP share. One window only: eframe can draw more viewports, but
each would need its own copy of the window's whole state, which is not cheap today.

Native only (Max, 2026-11-23): primer **design**. The web app checks and draws a primer someone
has already chosen; it never works one out. `design_primers`, `design_mutagenesis_primers`,
`check_primer` and `design_sequencing_primers` do (`bios-core::primer_design`,
`bios-core::sequencing`), so an agent on MCP has no reason to reach for an outside primer tool.
Bios's own design from published thermodynamics — the nearest-neighbour Tm already in `seq::tm` and
the criteria a cloner applies by hand — not a port of any designer. A designed pair is kept with
`add_primer`, which is still the only way a primer reaches a file.

What the web app's primer checks do not have, and these do (`bios-core::primer_quality`,
`bios-core::annealing`): a **cross-dimer** check between two oligos, counted both as the longest
complementary stretch anywhere and as the longest that pairs a 3'-terminal base, which is the
duplex a polymerase extends into primer-dimer; a real **hairpin** search (stem, loop, where it
sits, and whether it folds the 3' end) in place of the ported self-complementarity proxy; and a
**recommended annealing temperature** on `design_primers` and `simulate_pcr`, by one named rule
(Rychlik, Spencer & Rhoads 1990) rather than a number from nowhere. `design_primers` also takes
`boundary_slack`, which lets each 5' end step outward where a boundary is too GC-rich or AT-rich
for any pinned primer to reach the target Tm. All of it counts base pairs, not thermodynamics:
there is no ΔG, no loop penalty and no fold, so each is a caution that can be ignored. The window
still draws only `primer_flags`; the new checks are agent-facing only.

Native only: **digests and restriction cloning**. The web app finds cut sites
(`packages/dna-core/src/enzymes.ts`) and designs Gibson assemblies, but a diagnostic gel and a
ligation are left to its assistant to work out in its head: `evals/cases/agent/cutting.ts` asks
for sticky ends in prose and no tool stands behind it. `digest_plasmid`,
`clone_by_restriction` and `save_restriction_clone` (`bios-core::digest`) do that arithmetic
instead — the fragments a digest leaves, in gel order, with their ends and the features in them,
and what ligating one of them into an opened vector gives, with the junctions, the orientations
the ends allow and the usual ways a cloning goes wrong. Built on the enzyme table that was
already there; the fragment sizes are recorded against the published pUC19 sequence
(`bios-core/tests/digest.rs`).

Native only (2026-11-23): the **27 genetic codes reach every command**, and the **quantity maths**.
The web app's coding settings already carry NCBI's tables (`transl_table` on a CDS), but its
translate and ORF tools only ever read the standard one; here `translate`, `find_orfs` and
`protein_stats` all take `code`, and `genetic_codes` lists the tables so an agent does not guess a
number. `find_orfs` ends an ORF at the chosen code's termination codons, and begins one at ATG
alone unless `alternative_starts` asks for the code's other initiation codons — the window's ORF
track is unchanged, still the web's ATG-to-standard-stop reading. `dna_amount` and `protein_stats`
are new: ng ↔ pmol ↔ molecules ↔ molarity for a piece of DNA (its real weight from the bases when
they are known, the 650 g/mol average when only a length is), an oligo's resuspension volume, the
two amounts a ligation at a molar ratio wants, and a protein's weight, composition and molar
absorption. **`reaction_mix` (2026-11-27)** is the same maths over a whole assembly: the same
number of molecules of every piece, so a piece's mass follows its length — the backbone of a
Gibson wants fifty times the nanograms of a short insert, which is a number nobody reads off a
gel. Give it the pieces and what each arrived at and it says the microlitres to pipette, and what
is left for the master mix; a piece nobody has measured yet still says what it must weigh, so the
sheet reads before the tubes are opened. It is the arithmetic behind the bench sheets a frozen order
leaves, and the maths is `bios-core::quantities::equimolar` beside the rest. **Those sheets say what goes in a tube
(2026-11-28)**, which is `Reaction.pieces` — the kernel's "one linear double-stranded thing that
goes in a tube" — and not the child's order: a vector you cut is in the tube though nobody
bought it, and the two primers that made a PCR product are not, though you did. `arrived.csv`
therefore lists every piece that goes in any tube, each weighed once however many reactions use
it, tagged by its order number where it was bought and m1, m2 … where you make it yourself, with
what it came from written beside it. They cited the order until this was fixed, which left the
cut backbone — usually the limiting piece — off the bench sheet and put two primers on it. The
protein side gives weight, composition and molar
absorption at 280 nm (Pace et al. 1995) so an A280 becomes a concentration. Each answer carries
the formula it came from. No isoelectric point: the published methods disagree by several tenths
of a pH unit and there is no checked answer to give.

Native only (2026-11-23): comparing two whole plasmids. The web app fits ONE sequence into a
construct (Find's Alignment mode, at most 24 local hits) and has nothing for "is this map the
corrected map". `compare_plasmids` does (`bios-core::compare`): the two are aligned end to end,
the turn and the strand that line two circular plasmids up are found first and reported, and every
difference comes back with its position on both plasmids, the feature it falls in and, in a CDS,
what it does to the protein. Bios's own, not a port: k-mer anchoring to find the register and to
break the pair into stretches, a global Needleman-Wunsch with affine gaps over each stretch, and a
stretch that turns out to resemble nothing reported as replaced instead of base by base.

Native only (2026-11-25): **a picture an agent can look at**. The web app draws its map and its
rows on a screen for the person and has no way to hand either to an agent; `draw_plasmid` writes
one to a file, as a PNG an agent opens and reads or as an SVG, in any of the three views (ring,
line, the sequence rows). It is not a second renderer: a frame of the real map or the real rows is
run without a window — the toolkit lays text out with Bios's own fonts and needs no screen for it
— and the shapes that frame produced are written out as SVG (`bios-ui::svg`), so the picture is
what the window draws and a change to either shows up in it by itself. The PNG is made by macOS's
own QuickLook, which costs no dependency; elsewhere the answer says so and the SVG stands. Without
a `path` the file goes to a scratch folder outside every project: a picture nobody asked to keep
never lands in the person's own folders.

Native only (Max, 2026-11-25): **building a sequence out of oligos**. The web app can split a long
insert into synthesis pieces to order as eBlocks (`splitEblock` in `packages/dna-core/src/gibson.ts`),
but it has nothing that makes a gene from short oligos. `design_assembly_oligos` takes a sequence
and two conditions — the longest oligo that can be ordered, 60 nt by default, and the temperature
every overlap should melt at, 60 °C by default — and returns the numbered list to order. The
oligos alternate strands and are staggered so each overlaps both its neighbours; the overlaps are
what anneal, so they are sized by temperature and not by length, and the oligos come out uneven
under the cap. PCR fills the gaps and the two primers it also returns amplify the result.

Two things always hold, and `bios-core::assembly`'s tests check both on every plan: the oligos put
back together are the sequence that was asked for, found by the stretch they share rather than by
the coordinates they were cut at, and no oligo is over the cap. The temperature is not always
reachable, because two overlaps sit on one oligo and cannot both be long, so the design comes down
a degree at a time until it finds one temperature every junction in some tiling can meet, and says
what that floor is (`anneal_tm`) — one temperature for the whole reaction beats a ragged spread
that happens to include the number asked for. It also counts the other places each overlap could
anneal, because an overlap that lands twice assembles the pieces in the wrong order, which is the
failure that costs a week and is invisible on the order form.

## Primers, side by side (2026-11-22)

lab construct and wrap_demo, the web at :5173 driven by Playwright, the native window by
`--select`, `--ask`, `--hover`, `--caret` and `--find`, with a forward primer (324..343, binds
twice), a reverse one (400..421) and one through the origin of wrap_demo (791..10).

| Step | Result |
|---|---|
| Select, the pill, + Primer: direction guessed from the drag, name, verdict | matches in substance (`21 bp · Tm 54°C · 52% GC`, `unique · 2 flags`; a right-to-left drag guesses the bottom strand), asked in the sheet above the verb rather than on the pill |
| The made primer in the rows: ribbon, chevrons, letters, name, both strands, through the origin | matches |
| Hovering it: the card | matches (`twice_F … 2 off-targets · 1 flag`, `ori_F … 79 off-targets`) |
| Dragging an end: grip, live Tm, limits | matches, with two differences below |
| Right-click, Remove primer, undo and redo; following an upstream delete | matches (the primer slides with its bases; undo puts it back) |
| A 5' tail drawn lifted | matches on Find's alignment; the web's made primers carry no oligo of their own, so a made primer with a tail exists only here |

Still different, on purpose or for later:

- A drag is one step in the history here (`update_primer` once, on release); the web writes
  every base the end passes through, so its ⌘Z walks the drag back one base at a time.
- The web lays its grips on the drawn box's outer edges, which take in the name beside the 5'
  end and the 3' chevron; here they sit on the first and last base. The web also puts grips on a
  primer through the origin, where a drag collapses it (`PrimerDrag.tsx` 69-73 clamps against an
  end that is smaller than the start); here such a primer has none.
