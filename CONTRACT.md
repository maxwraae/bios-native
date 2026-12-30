# The Bios contract

Bios 1.3.0 · contract 1.0

> Bios is where DNA is a file: a viewer to look at a plasmid, and a command list any assistant can call to design and clone with it.

This page is generated from Bios's own command registry by `bios-cli contract`, and `cargo xtask ci`
fails when it no longer matches the code, so it cannot drift. It is written for two readers at once:
an assistant that has never seen Bios, and the person it is helping.

## What Bios is not

These are not missing features. They are boundaries, and they will not change:

- no sequencing verification
- no build folders or order workflows
- no sharing or sync
- no accounts
- no alignment display
- no second way to draw a plasmid
- no plugin code running inside the app

## A plasmid is a file

A project is any folder, wherever it is: Bios opens folders the way a code editor does. There is no
central folder of projects.

A plasmid is a plain file in that folder — GenBank (`.gb`), SnapGene (`.dna`), FASTA or EMBL —
readable by any other tool. Bios adds nothing that locks a plasmid to it:

- The file's own text is the truth. A construct's identity is a `bios_construct_id:` comment inside
  the file, so a folder can be moved or renamed and nothing breaks.
- The first time Bios changes a file it writes the id into it; a file that is not GenBank becomes
  `<name>.gb`, and the original is kept in `.bios/originals/`.
- `.bios/journal/<construct-id>.jsonl` is one line per change, only ever added to, and
  `.bios/objects/<sha256>.gb` holds the text of every version, so any of them can be restored. A
  change is recorded with who made it and can be undone.
- Qualifiers Bios does not understand are kept and written back unchanged.
- Positions in parameters and in results are **1-based and inclusive**, as a person counts them.
  Coordinates inside the file are 0-based and inclusive, and a feature whose end is before its start
  wraps through the origin of a circular construct.

## What a command promises

Everything Bios can do is a command, and every surface — the window, the command line (`bios-cli run
<project> <command> '<json>'`) and MCP — goes through the same registry. A feature that exists only
as a button, or only as an MCP tool, is a bug.

- A command's name is stable. Parameters are added, never renamed or removed, inside one contract
  version.
- `effect: read` changes nothing, ever. `effect: write` changes the project and is journaled, with a
  `version` that must match what the caller last read; an edit made against a stale version is
  refused rather than applied.
- A write returns the new `version`. Read it back to check your own work.
- A failure explains itself in words a caller can act on. Wrong parameters are refused before
  anything is written.
- Command names and parameters are the MCP tool names and parameters. An agent that knows one knows
  the other.

Every command follows, in the order Bios lists them. The same list, in the same order, is in
`commands.json` at the repository root:

```json
{
  "bios": "1.2.0",
  "commands": [
    {
      "description": "...",
      "effect": "read",
      "name": "read_plasmid",
      "offered_to_agents": true,
      "params": [
        {
          "description": "...",
          "name": "plasmid",
          "required": true,
          "type": "text"
        }
      ]
    }
  ],
  "contract": "1.0",
  "vision": "..."
}
```

### `what_is_open`

read

What the person has open in the Bios window right now: the project (its name and folder path), the
place (the editor or the projects page), the plasmid in front (id, path as list_plasmids shows it,
name, length, circular), the open tabs, and the selected bases (1-based, inclusive). With them come
the project's notes (`project_notes`, the newest part when they are long): what it is for and what
was decided, by whoever worked on it before you; read them before working there. Call this first,
before anything else, to learn which project and plasmid the person is looking at, and again
whenever they refer to what is on their screen: "this plasmid", "the open one" or "here" means its
`plasmid`, "this project" its `project`, and "the selection" or "these bases" its `selection`. Pass
the project's path as `project` and the plasmid's path as `plasmid` to the other tools. When no Bios
window is open it says so, and names the folder opened most recently as a hint. It changes nothing.

No parameters.

### `show_in_bios`

read

Show something to the person in the Bios window: opens the project there and, when `plasmid` is
given, opens that plasmid in front, with bases `start`..`end` selected when they are given. Starts
Bios when it is not running and brings it to the front. Use it when the person asks to see something
("show me", "open it"), or after making or changing a plasmid they will want to look at. It changes
nothing in the project.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | optional | The plasmid to open: its path as list_plasmids shows it, its name or its id. Leave it out to show the project alone. |
| `start` | whole number | optional | First base to select, 1-based. Needs `end` and `plasmid`. |
| `end` | whole number | optional | Last base to select, 1-based and inclusive; before `start` runs through the origin of a circular plasmid. |

### `list_plasmids`

read

List the plasmids in this project (with folders), by path. Use the path to address a plasmid in
every other command. Also lists what each plasmid was made from.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `folder` | text | optional | Only plasmids in this folder (and the folders inside it). |

### `find_plasmid`

read

Find plasmids by (part of) their name or path.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `query` | text | required | Part of a name, a path or an id. |

### `search_project`

read

Search the whole project at once: plasmid names, feature names and qualifiers, and, when the query
is eight or more bases, the sequences themselves on both strands. Use it to find what has already
been made before making it again.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `query` | text | required | Part of a name, or bases. |

### `import_plasmid`

write

Bring a GenBank or FASTA file from outside the project in as a copy. The file itself is only read,
never changed. Importing a file that is already here unchanged gives back the plasmid that is here,
so there is never a second copy. To work on files that already sit in a folder (iCloud, Google
Drive, OneDrive, Dropbox, anywhere), do not import them: open that folder with open_project, or pass
its path as `project`, and Bios works on them where they are.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `file` | text | required | Full path of the GenBank or FASTA file on this computer. |
| `folder` | text | optional | Folder inside the project to put it in (created if missing). Default: the top of the project. |
| `name` | text | optional | Name to give it here. Default: the name in the file. |

### `duplicate_plasmid`

write

Make a new plasmid from an existing one, in the same folder. The new plasmid remembers what it was
made from. Use this to start a variant; never copy files by hand.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `name` | text | required | Name of the new plasmid. |

### `create_plasmid`

write

Make a new plasmid in this project. Give GenBank text, or bases/FASTA (+ circular), or a range of
another plasmid (from_plasmid, from_start, from_end): the features fully inside the range come along
and the new plasmid remembers what it was made from.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `name` | text | required | The new plasmid's name. |
| `folder` | text | optional | Folder inside the project (made if missing). Default: the top of the project. |
| `genbank` | text | optional | GenBank text (LOCUS ... ORIGIN ... //). |
| `sequence` | text | optional | Bases, or FASTA. |
| `circular` | true/false | optional | With sequence: circular (default) or linear. With a range: default linear. |
| `from_plasmid` | text | optional | Take a range of this plasmid. |
| `from_start` | whole number | optional | First base of the range. |
| `from_end` | whole number | optional | Last base of the range (start > end runs through the origin). |

### `move_plasmid`

write

Move a plasmid to another folder of the project ("" = the top). Its history goes with it.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `folder` | text | required | The folder to move it to (made if missing). |

### `delete_plasmid`

write

Delete a plasmid from the project. ALWAYS ask the person first and only call with confirm:true after
they say yes. A deleted plasmid is kept with its history and can be brought back with
restore_plasmid.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `confirm` | true/false | required | Must be true, after the person said yes. |

### `deleted_plasmids`

read

List the plasmids that were deleted and can be brought back.

No parameters.

### `restore_plasmid`

write

Bring a deleted plasmid back to where it was, with its history.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The deleted plasmid's name or id, as deleted_plasmids shows it. |

### `export_plasmid`

write

Write a plasmid to a file outside the project (only when the person asks for a file). GenBank or
FASTA. The plasmid in the project stays the one true copy.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `path` | text | required | Full path of the file to write (~ allowed). |
| `format` | text | optional | genbank (default) or fasta. |
| `overwrite` | true/false | optional | Replace the file if it exists. Default false: an existing file is never replaced. |

### `show_folder`

read

Open a folder of the project in the computer's own file manager (Finder, File Explorer), so the
files in it can be opened, copied or sent to somebody. A project is an ordinary folder of ordinary
files, and this is the door to it: an order's folder holds the sheets a freeze wrote and the
plasmids it made. Nothing is read or changed; a window opens on the person's screen.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `folder` | text | optional | The folder's path inside the project, such as "gg_job/orders/7 Dec order 1". The project itself by default. |

### `create_folder`

write

Make a folder in the project.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `folder` | text | required | The folder's path inside the project, such as "backbones/2026". |

### `rename_folder`

write

Rename or move a folder inside the project; its plasmids go with it.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `from` | text | required | The folder as it is now. |
| `to` | text | required | What it should become. |

### `edit_plasmid`

write

Edit the GenBank text by exact string replacement, like editing a file: old_string must appear
exactly once (or use replace_all). The result must still be valid GenBank. If it changes the
sequence you must set allow_sequence_change; prefer insert_sequence / delete_range / replace_range
for sequence edits, because they keep features on the right bases.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `old_string` | text | required | The exact text to replace, as read_plasmid shows it. |
| `new_string` | text | required | The text to put in its place. |
| `replace_all` | true/false | optional | Replace every occurrence. |
| `allow_sequence_change` | true/false | optional | Set true if the edit is meant to change bases. |

### `write_plasmid`

write

Replace the whole GenBank text of a plasmid, after bigger rework. It must be valid GenBank; the
plasmid keeps its name.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `genbank` | text | required | The new GenBank text. |
| `summary` | text | optional | One line for the history saying what changed, such as "Typed 12 bases after base 300". Without it the history only says the text was replaced. |

### `read_notes`

read

The project's notes, kept in NOTES.md at the top of its folder by the people and agents who work on
it: what the project is for, what was decided and why, and what is under way, newest at the bottom.
Read them before working in a project you do not know, so you start from where things stand. Empty
when the project has none yet. It changes nothing.

No parameters.

### `add_note`

write

Add a note to the end of the project's notes (NOTES.md), under the date and time and who wrote it.
Add one when you finish something or decide something: what you did and why, in a sentence or a few,
so whoever comes next (another agent, you tomorrow, the person) knows where things stand. Write what
is not in the plasmids themselves: the reason for a choice, what was tried and did not work, what is
still to do. Nothing already in the notes is changed.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `note` | text | required | The note: what was done or decided, and why. Plain text or Markdown, up to 4,000 characters. |
| `by` | text | optional | Who is writing it, such as "Claude Code". Bios adds how it came (over MCP, from the window, the command line). |

### `read_plasmid`

read

Read a plasmid: its version (needed to edit), a summary (length, topology, every feature with
1-based coordinates and strand), and by default the full GenBank text exactly as it is stored.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `genbank` | true/false | optional | Include the full GenBank text (default true). Set false for just the summary. |

### `get_sequence`

read

Get bases from a plasmid. 1-based inclusive; start > end wraps the origin of a circular plasmid.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `start` | whole number | optional | First base (default 1). |
| `end` | whole number | optional | Last base (default the end). |
| `strand` | text | optional | forward (default) or reverse; reverse gives the reverse complement. |

### `draw_plasmid`

read

Draw a picture of a plasmid to a file, so you can LOOK AT IT. The answer gives the file's full path;
open that file (a PNG is an image you can read directly) and you see the construct the way Bios
draws it on screen, instead of having to picture it from JSON. Show it to the person when they ask
what something looks like, or to check your own work after an edit. `view` picks one of the three
ways Bios shows a construct: `circular` is the ring map, `linear` the same map as a straight line,
`sequence` the rows of bases with their features, primers and cut sites. Features, their names and
the single-cutter restriction sites are drawn on all three. Without `path` the picture goes to a
scratch file outside the person's project and the answer says where; pass `path` only when the
person asked for a file they will keep. It changes nothing in the project.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `view` | text | required | circular (the ring map), linear (the map as a straight line), or sequence (the rows of bases with their features). |
| `start` | whole number | optional | First base to draw, 1-based (default 1). Give both start and end to draw one stretch. |
| `end` | whole number | optional | Last base to draw, 1-based and inclusive (default the last base). Before `start` it runs through the origin of a circular plasmid, which only the circular view can draw. |
| `format` | text | optional | png (default), which you can open and look at, or svg. |
| `path` | text | optional | Where to write the picture. Leave it out and it goes to a scratch file outside the project, which is what you want unless the person asked to keep the picture: nothing lands in their project folder unless they asked for it. A folder here puts the picture inside it under a name of its own; a missing or wrong extension is corrected to match `format`. |
| `width` | whole number | optional | Width in pixels, 200 to 4000 (default 1200). |
| `height` | whole number | optional | Height in pixels, 200 to 4000 (default 900). A map fills it; the sequence view uses only as much of it as its rows need, and says which bases those were. Make it taller to read more of the sequence at once. |

### `find_sequence`

read

Find a sequence in a plasmid on both strands, through the origin, allowing mismatches. Positions are
on the top strand whichever strand it binds. Letters other than A, C, G and T in the query count as
mismatches.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `query` | text | required | The bases to look for, 5' to 3'. |
| `max_mismatches` | whole number | optional | Default 0 (exact). At most 10. |

### `sequence_stats`

read

Length, GC% and melting temperature of a range of a plasmid or of bases you give. Tm is the
nearest-neighbour estimate (SantaLucia 1998, 250 nM strands, 50 mM Na+); it is null for a sequence
with letters other than A, C, G and T.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | optional | The plasmid to take the bases from (with start and end for a part of it). |
| `start` | whole number | optional | First base (default 1). |
| `end` | whole number | optional | Last base (default the end). start > end runs through the origin of a circular plasmid. |
| `sequence` | text | optional | Or give bases directly. |

### `translate`

read

Translate a range, or bases you give, in a reading frame. Frames 1 to 3 read the top strand from the
start; -1 to -3 read the bottom strand from the end. A stop is *. Any of the 27 NCBI genetic codes
can be used, not only the standard one: code 2 is vertebrate mitochondrial, 11 bacterial and plant
plastid, 4 mould and protozoan mitochondrial and mycoplasma. genetic_codes lists them all.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | optional | The plasmid to take the bases from (with start and end for a part of it). |
| `start` | whole number | optional | First base (default 1). |
| `end` | whole number | optional | Last base (default the end). start > end runs through the origin of a circular plasmid. |
| `sequence` | text | optional | Or give bases directly. |
| `frame` | whole number | optional | 1, 2, 3, -1, -2 or -3. Default 1. |
| `code` | whole number | optional | NCBI genetic code table number. Default 1, the standard code. genetic_codes lists all 27 Bios carries. |

### `genetic_codes`

read

Every NCBI genetic code Bios can translate with: its transl_table number, its name, and the codons
it begins and ends a protein at. Pass one of these numbers as code to translate, find_orfs or
protein_stats.

No parameters.

### `find_orfs`

read

Open reading frames (ATG to the first stop in its frame, both strands). Positions are on the top
strand and include the stop codon. The stop codons and the amino acids are those of the genetic code
asked for, so a mitochondrial gene reads correctly: in code 2, TGA is a tryptophan and AGA and AGG
are the stops.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `min_aa` | whole number | optional | Shortest protein to report, in amino acids. Default 30. |
| `code` | whole number | optional | NCBI genetic code table number. Default 1, the standard code. genetic_codes lists all 27 Bios carries. |
| `alternative_starts` | true/false | optional | Also begin an ORF at the code's other initiation codons (code 1: CTG, TTG; code 2: ATT, ATC, ATA, GTG), not only ATG. Default false, because an alternative start upstream of an ATG would otherwise take its place in the answer. |

### `codon_optimise`

write

Codon-optimise a coding range keeping the protein identical, using the most-used codon per amino
acid for the organism. Give a feature or start..end (whole codons; a reverse feature is read on its
own strand). Reports restriction sites it created. The number of bases does not change, so no
feature moves.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `feature` | text | optional | The feature: its name, its #index from read_plasmid, or its bios id. |
| `start` | whole number | optional | First base (if no feature). |
| `end` | whole number | optional | Last base (if no feature). |
| `organism` | text | required | human, mouse, ecoli or yeast. |

### `find_restriction_sites`

read

Where restriction enzymes cut a plasmid. Default: the common set (about 80 enzymes). With start/end:
only cuts inside that range. A cut is reported as the base it falls after on the top strand (0 =
before base 1) and on the bottom strand, with the overhang it leaves.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzymes` | list | optional | Enzyme names (default: the common set). |
| `max_cuts` | whole number | optional | Only enzymes that cut at most this many times (1 = single cutters). |
| `start` | whole number | optional | Only cuts from this base... |
| `end` | whole number | optional | ...to this base. |

### `list_enzymes`

read

Every restriction enzyme in the table against a plasmid, grouped by how often it cuts: once, twice,
3 or more, or not at all. Rests on the common set; a query (a name, an isoschizomer such as Eco31I,
or the recognition bases such as GAATTC) searches the whole table. Each enzyme says its site with ^
at the cut, the end it leaves, whether it is Type IIS, and where it lands (1-based).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `query` | text | optional | A name, alias or recognition sequence to look for. |
| `filter` | text | optional | common (default), all, type2s (cuts outside its site) or blunt (leaves no overhang). |

### `compare_plasmids`

read

Compare two whole plasmids and say what changed. This is the tool for "are these the same, and if
not what is different": a map against a corrected map, a clone against its parent, a vendor's
sequence against the one you designed. Do not align two plasmids yourself.

The two are aligned END TO END, not piece by piece. For two circular plasmids the turn (and, if
needed, the strand) that lines them up is found first and reported, so a plasmid whose origin was
moved reads as the same plasmid instead of a completely different one. The reply gives the identity,
the aligned length, and every difference — substitution, insertion, deletion — each with its 1-based
position on BOTH plasmids, the bases on each side, the feature it falls in, and, for a change in a
CDS, what it does to the protein (the codon, the residue, and whether it is silent). It also lists
the features one plasmid has and the other has not, since two maps of the same sequence often differ
only in their features. It says plainly when the two are identical, and when they are too different
to line up at all, instead of answering with noise.

Positions are 1-based on each plasmid's own bases; a difference with no bases of its own on one side
says which base it comes after there (0 = before base 1). If `to` had to be read on its reverse
strand to line up, its side of every difference says "strand": "reverse" and its bases are the ones
on that strand, which are the complement of what its file stores.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `to` | text | optional | The other plasmid, named the same way (a path, a name or an id). In the same project. |
| `sequence` | text | optional | Or the other sequence's bases directly (FASTA accepted), for comparing against something pasted in. Read as circular when `plasmid` is circular, so a moved origin is still found. |
| `max_differences` | whole number | optional | How many differences to list (default 100, at most 1000). The count and the tallies are always complete. |

### `dna_amount`

read

Nanograms, picomoles, molecules and molarity of a piece of DNA, both ways. Say what the DNA is (a
plasmid, a range of one, bases, or just a length in base pairs) and what you have of it (ng, pmol or
molecules), and every other number comes back with the formula it came from. Given bases, the
molecular weight is added up from the base composition; given only a length, from the conventional
average of 650 g/mol per base pair, and the answer says which was used. single_stranded treats it as
one strand, which is what an oligo is: with target_um it says what volume to resuspend in. Give an
insert as well and it says how much of each to put in a ligation at a molar ratio.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | optional | The plasmid this DNA is (with start and end for a part of it). Its bases give the exact molecular weight. |
| `start` | whole number | optional | First base of the part (default 1). |
| `end` | whole number | optional | Last base of the part (default the end of the plasmid). |
| `sequence` | text | optional | Or the bases themselves. |
| `length_bp` | whole number | optional | Or only a length, in base pairs (in bases, if single_stranded). |
| `single_stranded` | true/false | optional | true for one strand, such as an oligo or a primer. Default false: double-stranded. |
| `ng` | number | optional | How many nanograms you have. |
| `pmol` | number | optional | Or how many picomoles. |
| `molecules` | number | optional | Or how many molecules. |
| `volume_ul` | number | optional | The volume it is in, in microlitres, to get a concentration back. |
| `target_um` | number | optional | Resuspend to this concentration, in micromolar: the answer says the volume to add. |
| `insert_plasmid` | text | optional | For a ligation: the plasmid the insert is. |
| `insert_start` | whole number | optional | First base of the insert in that plasmid. |
| `insert_end` | whole number | optional | Last base of the insert in that plasmid. |
| `insert_sequence` | text | optional | Or the insert's bases. |
| `insert_length_bp` | whole number | optional | Or only the insert's length, in base pairs. |
| `molar_ratio` | number | optional | Moles of insert per mole of vector. Default 3, the usual 3:1. Needs an insert and an amount of vector. |

### `protein_stats`

read

What a protein weighs and absorbs: length in residues, molecular weight, amino-acid composition, and
the molar absorption coefficient at 280 nm, so an A280 reading turns into a concentration. Take the
protein from a feature (a CDS is translated on its own strand, with its own transl_table unless code
says otherwise), from a range of a plasmid in a reading frame, or give the residues directly.
Isoelectric point is not reported: the published methods disagree by several tenths of a pH unit and
Bios has no checked answer to give.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | optional | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `feature` | text | optional | The feature: its name, its #index from read_plasmid, or its bios id. |
| `start` | whole number | optional | First base of the part (default 1). |
| `end` | whole number | optional | Last base of the part (default the end of the plasmid). |
| `frame` | whole number | optional | 1, 2, 3, -1, -2 or -3 for a range or a whole plasmid. Default 1. |
| `protein` | text | optional | Or the amino acids themselves, one letter each. A trailing * is dropped. |
| `code` | whole number | optional | NCBI genetic code table number. Default 1, the standard code. genetic_codes lists all 27 Bios carries. |

### `reaction_mix`

read

How much of each piece to put in one assembly, equimolar: the same number of molecules of every
piece, so the mass of a piece follows its length and a long one weighs more than a short one in the
same tube. Give the pieces as [{"name": "backbone", "length_bp": 4200, "ng_per_ul": 68}] - or
"sequence" instead of a length, which weighs it from its own bases rather than the 650 g/mol average
- and how many picomoles of each the reaction wants. Each piece comes back with the nanograms it
must contribute and, where you have said what it arrived at, the microlitres to pipette. A piece you
have not measured yet still says its nanograms, so the sheet can be read before the tubes are
opened. With total_ul, what is left for the master mix is said too.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `pieces` | list | required | The pieces going in, as [{"name": ..., "length_bp": ... or "sequence": ..., "ng_per_ul": ...}]. ng_per_ul may be left out for a piece that has not arrived or been measured. |
| `pmol_each` | number | optional | Picomoles of every piece (default 0.05, which is the usual order of magnitude for a Gibson or a ligation; a supplier's protocol may say otherwise). |
| `total_ul` | number | optional | The whole reaction's volume, to say what is left for the master mix after the pieces. |

### `binder_sites`

read

Every place oligos would bind a plasmid as primers, without adding them to it (what the window calls
binders). A site is anchored at the oligo's 3' end; a 5' tail that does not anneal is allowed and
reported, and up to 3 mismatches inside the anneal. Each site says whether it is the oligo's one
full perfect landing (on_target), anneals by less than the oligo's best site (partial: a chance
landing), or is a second equally good landing (neither: the oligo is ambiguous). Positions are on
the top strand, 1-based; strand forward means the oligo reads along the top strand (so it anneals to
the bottom one).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `oligos` | list | required | The oligos, 5' to 3'. |
| `names` | list | optional | A name for each oligo, in the same order (default binder 1, binder 2, ...). |

### `align_sequence`

read

How a sequence fits a plasmid, mismatches, insertions, deletions and overhangs included (local
Smith-Waterman, both strands, through the origin): the best fits first, at most 24. Unlike
find_sequence it always reports a partial fit, with what does not fit counted as overhang. Each fit
has a one-line caption, and for an oligo whether it would prime and why not. Positions are on the
top strand, 1-based. The query is 6 to 50,000 bases, and no longer than the plasmid's size allows
(the error says the limit).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `query` | text | required | The bases, 5' to 3'. |

### `order_sheet`

read

The table of DNA to order, made from a design in a plasmid or from a list of pieces given by hand —
name, sequence, length, overhang or tail, Tm and synthesis scale — as TSV, as an .xlsx file and as
text short enough to read in a chat. Nothing is typed out by hand. Give `plasmid` with `start` and
`end` (or `start` and `len`) for a design; give `pieces` for oligos that do not all come from one
plasmid, each with its own `sequence`, or a `plasmid` and range, and any 5'/3' tails. Tm is the
estimate the rest of Bios uses: nearest-neighbour, SantaLucia 1998, 250 nM total strands, 50 mM Na+,
over the whole ordered sequence including its tails. A piece that is not DNA, an ambiguous base
where a base is expected, and a range that is not on the plasmid are all refused rather than
ordered. The workbook comes back in the answer as base64 as well; nothing is written to disk unless
you give `path`, and the project is untouched without it.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `pieces` | list | optional | The pieces to order, when they do not all come from one plasmid. Each: `name` what the tube is called; `sequence` the bases, 5' to 3'; or `plasmid` and `start` (with `end` or `len`, and `strand`) to take them out of a plasmid; `tail_5`/`tail_3` bases added outside what the plasmid holds; `overhang` what already hangs off the piece, when that is what it is; `tm` a Tm measured elsewhere; `scale` the synthesis scale in nmol. |
| `plasmid` | text | optional | The plasmid a design is taken out of. Leave it out when every piece carries its own bases. |
| `start` | whole number | optional | First base of the design in the plasmid (1-based, inclusive). A piece that gives no plasmid of its own comes from here too. |
| `end` | whole number | optional | Last base of it (inclusive). start > end runs through the origin of a circular plasmid. For a piece that is a primer over one end of a range rather than all of it, give `len` instead. |
| `len` | whole number | optional | Bases to take from `start` on the given strand, for a piece that is one primer over a range rather than the whole of it. |
| `strand` | text | optional | forward (default) or reverse. On `reverse` the sequence taken from the plasmid is the bottom strand read 5' to 3', which is what the tube holds. |
| `name` | text | optional | What to call the design, when one plasmid and one range are what is being ordered. Default: the plasmid's own name. |
| `tail_5` | text | optional | Bases added to the 5' end of the design (a restriction site, a Gibson arm). They are not on the plasmid; they are part of the tube. |
| `tail_3` | text | optional | The same for the 3' end. |
| `scale` | number | optional | Synthesis scale in nanomoles for every piece that does not give its own. Default 25. |
| `path` | text | optional | Where to write the .xlsx, when a file is wanted: a name puts it at the top of the project (order.xlsx), and a path with folders in it goes there (relative to the project, or absolute). Left out, nothing is written anywhere and the workbook comes back as base64. An existing file is never replaced. |

### `insert_sequence`

write

Insert bases. position = insert after this base; 0 = before base 1. Features after it shift; a
feature spanning the point grows to include the new bases (reported).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `position` | whole number | required | Insert after this base; 0 = before base 1. |
| `sequence` | text | required | Bases, or FASTA. IUPAC letters are allowed. |

### `delete_range`

write

Delete bases start..end (1-based inclusive; start > end wraps the origin). Features after it shift;
features inside are removed and features overlapping it are trimmed (all reported).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `start` | whole number | required | First base (1-based). |
| `end` | whole number | required | Last base (1-based, inclusive). start > end wraps the origin of a circular plasmid. |

### `replace_range`

write

Replace bases start..end with a new sequence. Same feature rules as delete then insert; replacing
with the same number of bases moves nothing.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `start` | whole number | required | First base (1-based). |
| `end` | whole number | required | Last base (1-based, inclusive). start > end wraps the origin of a circular plasmid. |
| `sequence` | text | required | Bases, or FASTA. IUPAC letters are allowed. |
| `expected_sequence` | text | optional | Optional: the exact bases you expect at this range, copied from get_sequence. The edit is refused if they differ, which catches a wrong coordinate before it does damage. |

### `add_feature`

write

Add a feature over start..end (1-based inclusive; start > end wraps the origin). It gets a bios id
so it can be addressed later whatever it is renamed to. Optionally say what it is (category), why it
is here (why) and what it serves (serves): another feature, or "construct". A why with nothing named
serves the construct.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `name` | text | required | The name shown on the map. |
| `start` | whole number | required | First base (1-based). |
| `end` | whole number | required | Last base (1-based, inclusive). start > end wraps the origin of a circular plasmid. |
| `strand` | text | optional | forward (default) or reverse. |
| `type` | text | optional | GenBank type (CDS, promoter, terminator, rep_origin, primer_bind, misc_feature, ...). Default misc_feature. |
| `qualifiers` | object | optional | Extra GenBank qualifiers, such as {"gene": "lacZ"}. |
| `category` | text | optional | What it is (promoter, cds, marker, terminator, origin, insulator, tag, linker, misc). |
| `why` | text | optional | Why it is here, in a sentence. |
| `color` | text | optional | The colour Bios draws it in, as #rrggbb (such as "#2f6fe4"). Without it, it takes the colour of what it is. |
| `serves` | text | optional | What it serves: a feature (#3, its bios id or its name), or "construct". |

### `set_topology`

write

Make the plasmid circular or linear.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `circular` | true/false | required | true = circular, false = linear. |

### `reverse_complement`

write

Reverse-complement the whole plasmid (features flip strand and move to their new positions), or just
start..end in place (features fully inside flip; ones crossing the edge are reported and left
alone).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `start` | whole number | optional | Optional: first base of the region. |
| `end` | whole number | optional | Optional: last base of the region. |

### `set_origin`

write

Move the origin of a circular plasmid: base `position` becomes base 1. Features keep their bases;
ones across the new origin run through it.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `position` | whole number | required | The base that becomes base 1. |

### `rename_plasmid`

write

Rename a plasmid. Its file is renamed with it and its history stays attached.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `new_name` | text | required | The new name. |

### `rename_feature`

write

Rename a feature (its /label, the name shown on the map).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `feature` | text | required | The feature: its name, its #index from read_plasmid, or its bios id. |
| `new_name` | text | required | The new name. |

### `update_feature`

write

Change a feature: its name, type, strand, start..end, or any GenBank qualifier, and Bios's own facts
about it (what it is, why it is here, what it does, its colour). Without start/end the change does
not depend on positions and needs no version; moving it does.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `feature` | text | required | The feature: its name, its #index from read_plasmid, or its bios id. |
| `name` | text | optional | New name. |
| `type` | text | optional | New GenBank type (CDS, promoter, ...). |
| `strand` | text | optional | forward or reverse. |
| `start` | whole number | optional | New first base. Needs version. |
| `end` | whole number | optional | New last base. Needs version. |
| `category` | text | optional | What it is (promoter, cds, marker, terminator, origin, primer, insulator, tag, linker, misc). Empty text clears it. |
| `why` | text | optional | Why it is here. Empty text clears it. |
| `description` | text | optional | What it does. Empty text clears it. |
| `color` | text | optional | The colour Bios draws it in on the map and in the rows, as #rrggbb (such as "#2f6fe4"). It wins over the colour of what it is. Empty text gives it back the colour of what it is. |
| `qualifiers` | object | optional | GenBank qualifiers to set, such as {"gene": "lacZ"}. An empty value removes the qualifier. |

### `set_feature_actions`

write

Say what a feature does, and to what: the construct described as a system. Each action is a verb in
your own words (transcribes, cuts, represses, binds, ...) and the things it acts on: other features,
or "construct" for the whole plasmid. One verb can have several targets; a different verb is a
different action. This replaces every action the feature had, so pass the ones to keep too; an empty
list removes them all. The other features read it back as what acts on them. Stored on the feature
as /note="bios-act: <verb> > <id>, <id>" lines naming the targets' Bios ids (a feature without one
is given one), and marked as said by a person.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `feature` | text | required | The feature: its name, its #index from read_plasmid, or its bios id. |
| `actions` | list | required | The feature's actions, each {"verb": "transcribes", "targets": ["T7 promoter", "construct"]}. A target is a feature ("#3", its bios id or its name) or "construct". An action with no verb or no targets is dropped. |

### `remove_feature`

write

Remove a feature. The bases under it are not touched.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `feature` | text | required | The feature: its name, its #index from read_plasmid, or its bios id. |

### `add_primer`

write

Add a primer (a primer_bind feature). Give start/end/strand, or just the primer's sequence and it is
placed where it binds, or both to keep an oligo whose bases do not all match the plasmid on that
footprint. A primer may disagree with the plasmid: a mutagenic primer, or one with a 5' tail that
anneals to nothing (a restriction site, a Gibson arm, a barcode). Its bases are kept as given, and
the changes and the tail are drawn and reported. Returns the oligo to order, its mismatches and its
tail.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `name` | text | required | The primer's name. |
| `sequence` | text | optional | The primer's sequence, 5' to 3'. Alone, it is placed where it binds, on either strand and through the origin: where it binds exactly, else where its 3' end fits best with mismatches; either way in one place only, with any 5' bases that anneal to nothing kept as a tail. With start/end it is kept on that footprint as it is, mismatches and all; it must be at least as long as the footprint, and anything beyond that hangs off the 5' end as a tail. |
| `start` | whole number | optional | First base of the footprint. |
| `end` | whole number | optional | Last base of the footprint. |
| `strand` | text | optional | forward (default) or reverse. |

### `update_primer`

write

Edit a primer: rename it, give it a new sequence (it moves to where that oligo binds or fits best,
mismatches kept; in one place only), or change its footprint (start..end) and/or strand. Only a
rename needs no version.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `primer` | text | required | The primer: its name, its #index from read_plasmid, or its bios id. Only primer_bind features count. |
| `name` | text | optional | New name. |
| `sequence` | text | optional | The primer's sequence, 5' to 3'. Alone, it is placed where it binds, on either strand and through the origin: where it binds exactly, else where its 3' end fits best with mismatches; either way in one place only, with any 5' bases that anneal to nothing kept as a tail. With start/end it is kept on that footprint as it is, mismatches and all; it must be at least as long as the footprint, and anything beyond that hangs off the 5' end as a tail. |
| `start` | whole number | optional | New first base of the footprint. |
| `end` | whole number | optional | New last base of the footprint. |
| `strand` | text | optional | forward or reverse. |

### `move_primer`

write

Move a primer, keeping its length and strand. Give `start` (the new first base of its footprint) or
`shift` (+n = n bases to the right, -n = left). On a circular plasmid it may cross the origin; on a
linear one it must stay inside. The oligo becomes the plasmid's bases at the new place (reported).

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `primer` | text | required | The primer: its name, its #index from read_plasmid, or its bios id. Only primer_bind features count. |
| `start` | whole number | optional | New first base of the footprint. |
| `shift` | whole number | optional | Move by this many bases (negative = left). |

### `remove_primer`

write

Remove a primer. The bases stay. Refuses features that are not primers.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Optional here: this edit does not depend on positions, so it is applied to the plasmid as it is now. |
| `primer` | text | required | The primer: its name, its #index from read_plasmid, or its bios id. Only primer_bind features count. |

### `design_primers`

read

Design PCR primers for a stretch of a plasmid: give a feature, or start and end, and Bios works out
the oligos to order. This is primer design — there is no need for any outside tool. Returns up to 5
candidate pairs, the best first: each primer's sequence, where it binds, its melting temperature,
GC%, length, any quality warnings (no 3' G/C clamp, a long single-base run, self-complementarity)
and its worst hairpin, plus one line saying why the pair ranks where it does. Every pair also
carries the cross-dimer check between its two oligos — the longest complementary stretch anywhere
and, separately, the longest that pairs a 3' end, which is the one a polymerase extends into
primer-dimer instead of product — and the pair's `warnings`, which is the list to read before
ordering. By default both primers' 5' ends are pinned to the ends of the stretch asked for, so every
pair makes the same product, reported once with its length and sequence; boundary_slack loosens
that. Each pair carries annealing_temperature_c, where to start a gradient: Rychlik, Spencer &
Rhoads 1990, Ta = 0.3 × Tm(cooler primer) + 0.7 × Tm(product) − 14.9, the product Tm from the
long-duplex %GC formula at 50 mM salt. It is a starting point for a gradient, not a guarantee, and
knows nothing of the polymerase or its buffer; a hot enzyme with its own recommended temperature
should be run at that one. A 5' tail can be added to either primer for a cloning site or an
overhang: it is part of the oligo and ends up in the product, and is left out of the melting
temperature. These are candidates ranked by well-known criteria (nearest-neighbour Tm, SantaLucia
1998, 250 nM strands, 50 mM Na+), not a promise that the reaction will amplify at the bench. To keep
a pair on the plasmid, call add_primer twice with the start, end and strand reported here.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `feature` | text | optional | The feature to amplify, named as in read_plasmid. Or give start and end. |
| `start` | whole number | optional | First base of the stretch to amplify (1-based, inclusive). |
| `end` | whole number | optional | Last base of it (inclusive). start > end runs through the origin of a circular plasmid. |
| `forward_tail` | text | optional | Bases to put on the 5' end of the forward primer (a restriction site, a Gibson overhang). They are not on the plasmid. |
| `reverse_tail` | text | optional | The same for the reverse primer. |
| `target_tm` | whole number | optional | Melting temperature each primer aims for, in °C, of the part that anneals. Default 60. |
| `max_tm_difference` | whole number | optional | Most the two primers' melting temperatures may differ, in °C. Default 3. It is also the distance from the target past which a primer's own temperature is named in its reason. |
| `min_length` | whole number | optional | Shortest primer to consider, in bases. Default 18. |
| `max_length` | whole number | optional | Longest primer to consider, in bases. Default 25. |
| `min_gc` | whole number | optional | Lowest wanted GC percentage. Default 40. |
| `max_gc` | whole number | optional | Highest wanted GC percentage. Default 60. |
| `gc_clamp` | true/false | optional | Prefer a primer whose last base is G or C, which anchors extension. Default true. It is a preference: a primer without one is still offered, and its reason says so. |
| `boundary_slack` | whole number | optional | How far each primer's 5' end may move OUTWARD from the end of the stretch asked for, in bases. Default 0, which pins both ends exactly. Raise it (20 to 40 is usual) where a boundary is GC-rich or AT-rich and no primer of any allowed length starting exactly there can reach the target Tm. Outward only, so the stretch asked for is always wholly inside the product; the product is longer by however far the ends moved, and each pair reports moved_forward and moved_reverse. Slack is taken only as far as it buys a better primer. |
| `max_pairs` | whole number | optional | Most pairs to return, 1 to 20. Default 5. |

### `design_sequencing_primers`

read

Design Sanger sequencing primers tiled across a whole plasmid, or a range of one, so that the reads
overlap and cover every base. Give the plasmid (and start/end for part of it) and Bios returns the
primers in the order they read: sequence, where each binds, strand, Tm, GC%, length, quality
warnings, the stretch it is expected to read, and how many bases it shares with the read before it.
A read is counted from the base after the primer's 3' end, for read_length bases, so read_length is
the length your sequencing provider quotes and overlap is what keeps the joins off the poor ends of
a trace. Each primer anneals fully and perfectly in exactly ONE place: a primer that binds twice
gives a trace of two sequences on top of each other, so Bios refuses it, names it under "rejected"
with where it would have bound, and tries the next candidate. Anything that could not be covered
comes back under "gaps", each with the reason — a repeat where every candidate binds twice, a tract
too AT-rich for any oligo to reach the target Tm, or, at the start of a linear plasmid, bases that
need a primer upstream because a read begins after its primer. Nothing is saved: keep a primer with
add_primer.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `start` | whole number | optional | First base to cover (1-based, inclusive). Leave start and end out for the whole plasmid. |
| `end` | whole number | optional | Last base to cover (inclusive). start > end runs through the origin of a circular plasmid. |
| `read_length` | whole number | optional | Bases one read is expected to resolve, counting from the base after the primer's 3' end. Default 800, which is what a good Sanger run gives. 50 to 2000. |
| `overlap` | whole number | optional | Bases each read shares with the one before it on the same strand. Default 100. It is a floor, not a wish: a primer is only ever taken at or behind its ideal position, so reads share at least this much. The one exception is where nothing acceptable sits there at all, and that read says what it actually shares. |
| `both_strands` | true/false | optional | Tile the bottom strand as well, so every base is read twice, once each way. Default false. Each strand is reported with its own reads, coverage and gaps. |
| `search_window` | whole number | optional | How far back from its ideal position a primer may be taken when nothing there is acceptable. Default 150 bases. Widen it over a difficult plasmid; it costs more reads, never coverage. |
| `target_tm` | whole number | optional | Melting temperature each primer aims for, in °C, of the part that anneals. Default 60. |
| `max_tm_difference` | whole number | optional | How far a primer's melting temperature may fall from the target, in °C. Default 3. A sequencing primer has no partner to match, so this is the gate: a candidate outside it is never offered, and a window holding nothing inside it comes back as a gap that says so. GC%, the 3' clamp and the quality flags then order the candidates that pass. |
| `min_length` | whole number | optional | Shortest primer to consider, in bases. Default 18. |
| `max_length` | whole number | optional | Longest primer to consider, in bases. Default 25. |
| `min_gc` | whole number | optional | Lowest wanted GC percentage. Default 40. |
| `max_gc` | whole number | optional | Highest wanted GC percentage. Default 60. |
| `gc_clamp` | true/false | optional | Prefer a primer whose last base is G or C, which anchors extension. Default true. It is a preference: a primer without one is still offered, and its reason says so. |

### `design_mutagenesis_primers`

read

Design primers that install a change in a plasmid: one base swapped for another, a few bases put in,
or a few taken out. Say where (start) and what (substitute, insert or delete). Bios returns a pair
of mutagenic oligos — the forward one and its reverse complement, as whole-plasmid site-directed
mutagenesis is primed — with the change in the middle and correct plasmid sequence on both sides,
grown until the oligo reaches the target melting temperature. For each primer: sequence, where it
sits, Tm, GC%, length and quality warnings; then what the edit does, the plasmid's bases before and
after it, and the length of the product. "binds" is the stretch of the plasmid the oligo covers,
which for an insertion or a deletion holds a different number of bases from the oligo itself.
Candidates by well-known criteria, not a promise the reaction will work. Nothing is saved: make the
change itself with replace_range, insert_sequence or delete_range.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `start` | whole number | required | Where the change is (1-based): the first base replaced or removed, or, for an insertion, the base the new DNA goes before. |
| `substitute` | text | optional | The bases that take the place of the same number of bases from start, such as "G" for one base. |
| `insert` | text | optional | Or the bases to put in before start, removing nothing. |
| `delete` | whole number | optional | Or how many bases to remove from start onwards. |
| `target_tm` | whole number | optional | Melting temperature each primer aims for, in °C, of the part that anneals. Default 60. |
| `max_tm_difference` | whole number | optional | Most the two primers' melting temperatures may differ, in °C. Default 3. It is also the distance from the target past which a primer's own temperature is named in its reason. |
| `min_gc` | whole number | optional | Lowest wanted GC percentage. Default 40. |
| `max_gc` | whole number | optional | Highest wanted GC percentage. Default 60. |
| `gc_clamp` | true/false | optional | Prefer a primer whose last base is G or C, which anchors extension. Default true. It is a preference: a primer without one is still offered, and its reason says so. |

### `check_primer`

read

Check an oligo you already have: its length, GC%, melting temperature (nearest-neighbour, SantaLucia
1998, over every base of it), the usual quality warnings — no 3' G/C clamp, a GC-rich 3' end, a run
of five or more of one base, self-complementarity — and its hairpins: the sturdiest stem anywhere in
it and, separately, any stem that pairs the 3'-terminal base, which is the one that stops the
polymerase extending. Name a plasmid as well and it also says where the oligo binds it: every site
with the Tm of the part that anneals there (anneal_tm_c, lower than the oligo's own Tm when a 5'
tail is left over), which site is its full perfect landing, and whether it binds in more than one
place, which is what makes a primer unusable. Give `against` as well — a second oligo, or the name
of a primer on the plasmid — and it checks the two for cross-dimer: the longest complementary
stretch anywhere between them and, separately, the longest that pairs a 3' end, which is the duplex
a polymerase extends into primer-dimer instead of product, drawn out so it can be looked at. That is
the check to run on a forward and reverse primer before ordering them.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `sequence` | text | required | The oligo, 5' to 3'. |
| `plasmid` | text | optional | The plasmid to look for it on. Leave out to check the oligo on its own. |
| `name` | text | optional | What to call it in the answer. Default "oligo". |
| `against` | text | optional | A second oligo to check this one against for cross-dimer, 5' to 3'. Or, with a plasmid named, the name, #index or bios id of a primer on it, and its oligo is used. Leave out to check the one oligo alone. |

### `design_assembly_oligos`

read

Design the short oligos that build a sequence from scratch, to assemble by PCR (polymerase cycling
assembly). The oligos alternate strands and are staggered so each overlaps both its neighbours; the
overlaps are what anneal, so they are sized by melting temperature rather than by length, and the
oligos come out at uneven lengths bounded by max_length. Returns the numbered list to order, each
junction's overlap and its temperature, the two primers that amplify the assembled product, and what
the whole order costs in bases. Two things always hold: the oligos put back together are exactly the
sequence given, and no oligo is longer than max_length. The temperature is not always reachable —
two overlaps share one oligo and cannot both be long — so the design settles on the highest
temperature every junction can meet, and anneal_tm says what that is. Check overlaps_elsewhere
before ordering: an overlap that anneals in more than one place can assemble the pieces in the wrong
order. Nothing is saved.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `sequence` | text | required | The DNA to build, 5' to 3' on the top strand. FASTA headers are ignored. |
| `max_length` | whole number | optional | Longest oligo that can be ordered, in bases. Default 60, which is what most suppliers make cheapest on a plate. It has to be at least 36: an oligo in the middle carries an overlap at each end. |
| `target_tm` | whole number | optional | Melting temperature every overlap aims for, in °C. Default 60. Nearest-neighbour, the same one Gibson overlaps are designed with. |
| `name` | text | optional | What to call the oligos. They come back as <name>_01 upward, with the two primers as <name>_F and <name>_R. Default "oligo". |

### `simulate_pcr`

read

Predict the product two primers make on a plasmid: its sequence and length, the stretch of the
plasmid it copies, and how each primer binds (tail, mismatches, Tm of the part that binds). Tails
and mismatches in the primers end up in the product. Through the origin of a circular plasmid is
fine. It also reports annealing_temperature_c, where to start a gradient: Rychlik, Spencer & Rhoads
1990, Ta = 0.3 × Tm(cooler primer) + 0.7 × Tm(product) − 14.9, the primer Tm nearest-neighbour over
the part that anneals and the product Tm from the long-duplex %GC formula at 50 mM salt. That is a
starting point for a gradient, not a guarantee: it accounts for no polymerase, buffer, magnesium or
additive, and a hot enzyme with its own recommended temperature should be run at that one. It is
null where a primer has no melting temperature (a mismatched or ambiguous binding) or the product is
under 50 bases, which is shorter than the rule applies to. Nothing is saved; use save_pcr_product to
keep the product. It predicts a sequence, not whether the reaction will work at the bench.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `forward` | text | required | One primer: the name, #index or bios id of a primer on the plasmid, or an oligo 5' to 3'. An oligo may carry a 5' tail that does not bind; it is found where its 3' end binds and must bind in one place. |
| `reverse` | text | required | The other primer, given the same way. It must read along the opposite strand. |
| `forward_tail` | whole number | optional | How many bases at the 5' end of the forward oligo are a tail that does not bind. Needed when it has one: a tail is never assumed. Leave out for a primer on the plasmid or an oligo that binds along its whole length. |
| `reverse_tail` | whole number | optional | The same for the reverse oligo. |

### `save_pcr_product`

write

Run simulate_pcr and keep the product as a new linear plasmid. It records which plasmid it was
amplified from, carries along every feature that lies whole inside the amplified stretch, and has
the two primers on its ends.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `forward` | text | required | One primer: the name, #index or bios id of a primer on the plasmid, or an oligo 5' to 3'. An oligo may carry a 5' tail that does not bind; it is found where its 3' end binds and must bind in one place. |
| `reverse` | text | required | The other primer, given the same way. It must read along the opposite strand. |
| `forward_tail` | whole number | optional | How many bases at the 5' end of the forward oligo are a tail that does not bind. Needed when it has one: a tail is never assumed. Leave out for a primer on the plasmid or an oligo that binds along its whole length. |
| `reverse_tail` | whole number | optional | The same for the reverse oligo. |
| `name` | text | required | Name of the new plasmid. |
| `folder` | text | optional | Folder for it. Default: the top of the project. |

### `design_gibson`

read

Design a Gibson assembly that puts new DNA into a plasmid. Say where the plasmid opens (two enzymes,
a stretch to replace, or a place to insert) and give the fragments. Returns the pieces to order with
their homology arms, each junction's overlap and Tm, what happens to the plasmid's features, whether
the enzyme sites survive, and warnings (pieces a supplier would refuse, overlaps that are not
unique). Nothing is saved; use save_gibson_design to keep the assembled plasmid.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `inserts` | list | required | The new DNA, in order 5' to 3', as [{"name": "GFP", "sequence": "ATG..."}]. One fragment or several; neighbours are joined to each other and the outer two to the plasmid. |
| `enzymes` | list | optional | Open the plasmid between two different restriction enzymes, each of which cuts it once: ["EcoRI", "BamHI"]. The stretch between them leaves and both sites are kept on the product. |
| `arc` | text | optional | With enzymes on a circular plasmid, which stretch leaves: "between" (from the lower cut to the higher, the default) or "origin" (the other way round, through the origin). |
| `replace_start` | whole number | optional | Or replace a stretch: its first base. With replace_end. start > end runs through the origin of a circular plasmid. |
| `replace_end` | whole number | optional | The last base of the stretch to replace. |
| `insert_after` | whole number | optional | Or insert without removing anything: the base the new DNA goes after (0 puts it before the first base). |
| `target_tm` | whole number | optional | Melting temperature the overlaps aim for, in °C. Default 65. |
| `max_piece_length` | whole number | optional | Longest piece that can be ordered, in bases. A longer insert is split into overlapping pieces. Default 3000. |

### `save_gibson_design`

write

Run design_gibson and keep the assembled product as a new plasmid. It records which plasmid it was
built from, carries that plasmid's features that survive the opening, and has a feature for each
inserted fragment.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `inserts` | list | required | The new DNA, in order 5' to 3', as [{"name": "GFP", "sequence": "ATG..."}]. One fragment or several; neighbours are joined to each other and the outer two to the plasmid. |
| `enzymes` | list | optional | Open the plasmid between two different restriction enzymes, each of which cuts it once: ["EcoRI", "BamHI"]. The stretch between them leaves and both sites are kept on the product. |
| `arc` | text | optional | With enzymes on a circular plasmid, which stretch leaves: "between" (from the lower cut to the higher, the default) or "origin" (the other way round, through the origin). |
| `replace_start` | whole number | optional | Or replace a stretch: its first base. With replace_end. start > end runs through the origin of a circular plasmid. |
| `replace_end` | whole number | optional | The last base of the stretch to replace. |
| `insert_after` | whole number | optional | Or insert without removing anything: the base the new DNA goes after (0 puts it before the first base). |
| `target_tm` | whole number | optional | Melting temperature the overlaps aim for, in °C. Default 65. |
| `max_piece_length` | whole number | optional | Longest piece that can be ordered, in bases. A longer insert is split into overlapping pieces. Default 3000. |
| `name` | text | required | Name of the new plasmid. |
| `folder` | text | optional | Folder for it. Default: the top of the project. |

### `find_openings`

read

Every way a plasmid can be opened with a pair of restriction enzymes, so a cloning site can be
chosen by reading rather than by trying one and looking. Each pair says where each of its two
enzymes cuts, and gives BOTH stretches that pair defines — because two cuts on a circle say nothing
about which side you meant to take out, and on most plasmids one of the two holds the origin and the
resistance marker. Each stretch says how long it is and which features it would remove outright or
cut through. Only enzymes that cut once are offered unless max_cuts says otherwise: an enzyme that
cuts eighty times is not an opening. Nothing is read from a plan and nothing is written.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzymes` | list | optional | Only consider these enzymes. The usual set by default. |
| `max_cuts` | whole number | optional | Allow enzymes that cut up to this many times. 1 by default, which is what makes a cut an opening. |
| `limit` | whole number | optional | At most this many openings. 40 by default; the answer says whether there were more. |

### `digest_plasmid`

read

Cut a plasmid with one or more restriction enzymes and report the fragments. This is the tool for a
diagnostic digest or a virtual gel: do not work fragment sizes out yourself. Fragments come back
longest first, as a gel runs them, with each one's length, where it lies on the plasmid (through the
origin where it does), what its two ends are (blunt, or a 5' or 3' overhang with its bases) and
which enzyme made each end, plus the features that lie whole inside it and the ones it is cut
through. A length is the fragment's top strand from one cut to the next, which is the size everyone
quotes; the lengths add up to the whole plasmid, and the total is reported so that can be seen. One
cut in a circular plasmid gives ONE linear fragment, not two. An enzyme that does not cut is named.
An enzyme that cuts outside its recognition site (BsaI and the other Type IIS enzymes) is handled
like any other.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzymes` | list | required | The enzymes in the reaction, as ["EcoRI", "PstI"]. All of them cut at once, as they do in one tube. A name Bios has no verified cut positions for is refused rather than guessed at. |
| `start` | whole number | optional | Optional: digest only this stretch of the plasmid, from this base, as if it had been cut out or amplified first. The stretch is treated as a linear piece, so its own two ends are not enzyme ends. |
| `end` | whole number | optional | The last base of that stretch. start greater than end runs through the origin of a circular plasmid. |

### `clone_by_restriction`

read

Open a vector with restriction enzymes, ligate an insert into it, and report the plasmid that comes
out. The insert is a fragment of another plasmid (from_plasmid with from_enzymes), a stretch of one
(from_plasmid with from_start and from_end), or bases you give (sequence). Reports the product's
sequence and length, each junction and whether the enzyme site is rebuilt there or destroyed, which
orientations the ends allow, the features that come along and where they land, and warnings: ends
that cannot be ligated, a vector that can close on itself without the insert, a blunt ligation that
cannot control orientation, and an insert the vector's own enzymes would cut. Nothing is saved; use
save_restriction_clone to keep the product.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzymes` | list | required | What opens the vector: one enzyme that cuts it once, or two that each cut it once. With two, the shorter of the two pieces leaves and the longer is kept as the backbone. |
| `from_plasmid` | text | optional | Take the insert from another plasmid in the project, with either from_enzymes or from_start and from_end. |
| `from_enzymes` | list | optional | Cut from_plasmid with these and use the fragment that is not its backbone. If more than one fragment could be meant, Bios lists the candidates and does nothing. |
| `from_start` | whole number | optional | Or take a stretch of from_plasmid: its first base. The stretch comes with blunt ends, so it needs a blunt-cut vector. |
| `from_end` | whole number | optional | The last base of that stretch. With from_start. |
| `sequence` | text | optional | Or give the insert's bases directly, 5' to 3'. With no sequence_ends they are taken as a blunt piece exactly as given. |
| `sequence_ends` | list | optional | The enzymes whose sites flank the bases you gave, as ["EcoRI", "HindIII"] (one name means the same enzyme both ends). Bios cuts the sequence with them and ligates the piece between the cuts, so give the sequence with its recognition sites on, the way it would be ordered. |

### `save_restriction_clone`

write

Run clone_by_restriction and keep the product as a new circular plasmid. It records which vector it
was built from, carries the vector's features that survive the opening and the insert's features at
their new positions, and marks the insert. When the ends allow both orientations it saves the insert
the way round it was given and says so.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzymes` | list | required | What opens the vector: one enzyme that cuts it once, or two that each cut it once. With two, the shorter of the two pieces leaves and the longer is kept as the backbone. |
| `from_plasmid` | text | optional | Take the insert from another plasmid in the project, with either from_enzymes or from_start and from_end. |
| `from_enzymes` | list | optional | Cut from_plasmid with these and use the fragment that is not its backbone. If more than one fragment could be meant, Bios lists the candidates and does nothing. |
| `from_start` | whole number | optional | Or take a stretch of from_plasmid: its first base. The stretch comes with blunt ends, so it needs a blunt-cut vector. |
| `from_end` | whole number | optional | The last base of that stretch. With from_start. |
| `sequence` | text | optional | Or give the insert's bases directly, 5' to 3'. With no sequence_ends they are taken as a blunt piece exactly as given. |
| `sequence_ends` | list | optional | The enzymes whose sites flank the bases you gave, as ["EcoRI", "HindIII"] (one name means the same enzyme both ends). Bios cuts the sequence with them and ligates the piece between the cuts, so give the sequence with its recognition sites on, the way it would be ordered. |
| `name` | text | required | Name of the new plasmid. |
| `folder` | text | optional | Folder for it. Default: the top of the project. |

### `design_golden_gate`

read

Design a Golden Gate / MoClo-style type IIS assembly: a destination vector, one type IIS enzyme
(BsaI by default) and the parts that go into it, all cut and ligated in one tube. This is the tool
for that whole job — do not work out overhangs or assembly order yourself. Bios reads the enzyme's
cut geometry from its own enzyme table, works out the overhang the digest leaves on the vector and
on each part, matches them up, and returns: the order the overhangs force, the product's sequence
and length, every junction with its overhang and where it lands, the vector's features at their new
positions, and each part with the type IIS tails it needs, ready to paste into an order form. The
warnings matter as much as the answer and each one names the part and the overhang: a site for the
enzyme inside a part or left on the product (which would cut the assembly apart again), two
junctions sharing an overhang (so the order is ambiguous), a palindromic overhang (so a part can go
in backwards), an overhang nothing matches, and parts that form no single circular product. Nothing
is saved; use save_golden_gate_product to keep the product.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzyme` | text | optional | The type IIS enzyme that opens the vector and releases the parts. Default BsaI. BsmBI (Esp3I), BbsI (BpiI), SapI (BspQI), AarI and BtgZI work too; the overhang comes from the enzyme, so SapI's is three bases and not four. |
| `parts` | list | required | The parts, each either bases — [{"name": "GFP", "sequence": "AATG...GCTT"}] — or a stretch of another plasmid — [{"name": "GFP", "plasmid": "parts/pGFP", "start": 101, "end": 820}], whose features inside the stretch come along. Each part runs from its first fusion base to its last and carries NO type IIS tails: its first and last bases ARE its two overhangs, and this command works out the tails. The order of the list does not matter; the overhangs decide the order. |

### `save_golden_gate_product`

write

Run design_golden_gate and keep the assembled product as a new plasmid. It records which destination
vector it was built from, carries that vector's features that survive the opening, and has a feature
for each part at its place in the product. Refused if the parts do not form one circular product.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `enzyme` | text | optional | The type IIS enzyme that opens the vector and releases the parts. Default BsaI. BsmBI (Esp3I), BbsI (BpiI), SapI (BspQI), AarI and BtgZI work too; the overhang comes from the enzyme, so SapI's is three bases and not four. |
| `parts` | list | required | The parts, each either bases — [{"name": "GFP", "sequence": "AATG...GCTT"}] — or a stretch of another plasmid — [{"name": "GFP", "plasmid": "parts/pGFP", "start": 101, "end": 820}], whose features inside the stretch come along. Each part runs from its first fusion base to its last and carries NO type IIS tails: its first and last bases ARE its two overhangs, and this command works out the tails. The order of the list does not matter; the overhangs decide the order. |
| `name` | text | required | Name of the new plasmid. |
| `folder` | text | optional | Folder for it. Default: the top of the project. |

### `paste_region`

write

Copy bases from_start..from_end of a plasmid and paste them into this plasmid after base `position`
(0 = before base 1), WITH the features that lie fully inside that range. reverse_complement pastes
the flipped region, its features flipping with it. Features of the target after the point shift; one
spanning the point grows (reported). Pasted features get new bios ids. The source may be the same
plasmid.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `position` | whole number | required | Paste after this base of the target; 0 = before base 1. |
| `from_plasmid` | text | required | The plasmid to copy from. |
| `from_start` | whole number | required | First base to copy. |
| `from_end` | whole number | required | Last base to copy (start > end runs through the origin). |
| `reverse_complement` | true/false | optional | Paste the reverse complement. |

### `copy_features`

write

Copy features from one plasmid onto another wherever their bases occur (both strands, through the
origin; with mismatches if asked). Name, type and qualifiers come along; a feature matched on the
other strand flips. Reports features with no match or several matches (added at each). A feature
already at the same place under the same name is not added again.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `from` | text | required | The plasmid to copy features from. |
| `features` | list | required | Feature names, #index or bios ids in the source; ["all"] = every feature. |
| `max_mismatches` | whole number | optional | Default 0 (exact). At most 5. |

### `auto_annotate`

write

Detect known features in a plasmid: every feature of the source plasmids whose bases occur in this
plasmid (both strands, through the origin) is proposed with its name, type and where it came from.
dry_run (default true) only lists them; dry_run:false adds them (never duplicating a feature already
on the same bases) and needs version. Show the person the list before adding many.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | optional | Needed with dry_run:false. |
| `sources` | list | required | Where to take known features from: plasmid paths, folder names, or "all" for the whole project. |
| `min_length` | whole number | optional | Ignore source features shorter than this (default 15, at least 6). |
| `max_mismatches` | whole number | optional | Default 0 (exact). At most 5. |
| `include_primers` | true/false | optional | Also propose primers (default false). |
| `dry_run` | true/false | optional | Default true: only list. false: add them. |

### `batch_edit`

write

Apply several edits to ONE plasmid in order and save them once (one version check, one save, one
step in the history). All-or-nothing: if any operation fails, NOTHING is saved and the error names
the operation. Each operation is {"op": <an editing command's name>, ...that command's parameters
without plasmid and version}. COORDINATES: each operation sees the plasmid exactly as the previous
operations left it. After insert_sequence of 10 bases at position 100, everything after base 100 is
10 higher for the next operation. To use coordinates of the plasmid as you read it, order sequence
edits from the highest position to the lowest. Example:
[{"op":"delete_range","start":900,"end":950},{"op":"insert_sequence","position":120,"sequence":"GAATTC"},{"op":"add_feature","name":"EcoRI
site","start":121,"end":126}].

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `version` | text | required | The version you read (read_plasmid returns it). The edit is refused if the plasmid changed since. |
| `operations` | list | required | The edits, applied in this order. |

### `undo_last_edit`

write

Take back the last change to a plasmid's sequence or features, whoever made it. The plasmid goes
back to how it was just before; the undo is itself a step in the history, so it can be undone too.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |

### `plasmid_history`

read

Every change made to a plasmid, oldest first: who made it (a person or an agent), with what command,
and when. Use it to see what an agent did, or to pick a version to go back to.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |

### `restore_version`

write

Go back to an earlier version of a plasmid. The earlier version is saved again as the newest one, so
nothing in between is lost and the restore itself can be undone.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `plasmid` | text | required | The plasmid: its path as list_plasmids shows it ("backbones/pUC19"), its name if only one plasmid has it, or its id. |
| `to_version` | whole number | required | The version number to go back to, as plasmid_history shows it. |

### `check_for_update`

read

Is the Bios app up to date? Use this when the person asks to update Bios, to check for updates, or
which version they have. Whether a newer version of Bios has been published: the version running
now, the newest release, whether it is newer, and its release notes. It changes nothing. Install it
with update_bios once the person agrees.

No parameters.

### `update_bios`

write

Update the Bios app: download the newest release of Bios, check it and install it in place of this
copy, on a Mac or on Windows. On a Mac an open Bios window closes and opens again on the new
version; on Windows it stays open on the old version until the person opens Bios again. The result's
`window` says which happened: tell the person. Ask the person first. Afterwards this MCP connection
still runs the old version: tell the person to reconnect Bios's MCP server (in Claude Code: /mcp,
then reconnect bios) to get the new version's tools.

No parameters.

### `report_problem`

write

Tell the people who make Bios about something in Bios that does not work as it should (a tool that
failed, an answer that looks wrong, something missing or confusing), or pass on the person's
feedback about Bios. The report goes to usebios.bio, where it is kept and read. Before calling, show
the person the exact summary and details you will send, and call only after they say yes. Describe
what happened in words: never include a sequence, a file's contents, or the names of the person's
plasmids or projects unless they ask you to; a report holding a run of bases is refused. Bios adds
its own version and the operating system; nothing else about the person or their work is sent.
Returns the report's number.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `summary` | text | required | One line, at most 200 characters: what went wrong, or what the person would like. |
| `details` | text | optional | What was done, what was expected and what happened instead, at most 4,000 characters. |
| `command` | text | optional | The Bios command that went wrong, when one did, such as design_gibson. |
| `error` | text | optional | The error that command gave, word for word, at most 2,000 characters. |
| `agent` | text | optional | Which agent is sending this, such as Claude Code. Leave it out when the person is sending it themselves. |

### `connect_agents`

write · **the person's alone, not offered over MCP**

Connect the agents on this computer to this copy of Bios, as the installers do: Claude Code, Codex,
Gemini CLI and Grok Build through their own `mcp add`; the Claude app, Cursor, Windsurf, Zed, Cline
and opencode by adding "bios" where each keeps its servers in its settings file; and the ChatGPT app
through Codex's own `~/.codex/config.toml`, which it reads. Everything else in a settings file is
kept as it was, and an earlier "bios" is replaced, so each one points at this copy. A file that is
not valid JSON or TOML is left as it is. Goose and Continue keep their settings in YAML, which Bios
does not rewrite: for those it gives the lines to add. Says, for each agent, whether it was
connected, is not on this computer, is to be added by hand, or did not work and why; the one step
left for its tools to appear; and how to connect it by hand.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `dry_run` | true/false | optional | true: change nothing, only say which agents are on this computer. Default false. |

### `list_plugins`

read

Lists the plugin folders Bios reads at startup: each folder under the plugin root
($BIOS_PLUGINS_DIR, else $BIOS_CONFIG_DIR/plugins, else ~/Library/Application Support/bios/plugins),
whether it loaded, its name, version and description, the enzymes it added (count and names), its
MCP server name, and anything that was skipped and why. A folder with no valid bios-plugin.json is
listed as not loaded, never hidden and never fatal.

No parameters.

### `plugin_add`

write

Installs a plugin from a local folder or a git URL and wires its tools into the agents on this
computer. A local folder is copied into the plugin root under its manifest name (a folder already
there is used in place); a git URL is cloned into the plugin root. The manifest bios-plugin.json is
validated first. If the manifest has "mcp", the server is written under the name bios-<name> into
every agent Bios can find (Claude Code, the Claude app, Codex, the ChatGPT app, Gemini CLI, Grok
Build, Cursor, Windsurf, Zed, Cline, opencode; Goose and Continue are given the lines), with
relative file arguments resolved to absolute paths inside the plugin folder. Enzymes from a plugin
added now are read at the next start of Bios. Reports per agent what happened. With dry_run, changes
nothing and only says what would be done.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `source` | text | required | A plugin folder on this computer, or a git URL (https://, git@, ssh://, git://, or ending in .git). |
| `dry_run` | true/false | optional | true: change nothing, only validate and say which agents are on this computer. Default false. |

### `plugin_remove`

write

Takes a plugin's MCP server (bios-<name>) out of every agent on this computer that Bios can find.
Keeps the plugin folder and its enzymes unless delete is true. Reports for each agent whether the
server was removed, was not there, or could not be removed and why.

| Parameter | Type | | Meaning |
|---|---|---|---|
| `name` | text | required | The plugin's name, as its bios-plugin.json states it (lowercase). |
| `delete` | true/false | optional | true: also delete the plugin's folder from the plugin root. Default false; the folder is kept. |


## What a plugin is

A plugin is a folder with `bios-plugin.json` beside its files. **Bios runs no plugin code.** Data is
read as files; tools run in your agent's own runtime and reach Bios over MCP, so a plugin can never
crash the editor, and it can never read a project without being asked.

```json
{
  "name": "extras",
  "version": "1.0.0",
  "description": "What it adds, one line.",
  "homepage": "https://github.com/owner/repo",
  "license": "MIT",
  "data": { "enzymes": ["data/enzymes.tsv"] },
  "mcp": { "command": "python3", "args": ["server.py"], "env": {} }
}
```

- `name`, `version` and `description` are required. `name` is lowercase and matches
  `[a-z0-9][a-z0-9._-]*`, and is not `bios` — that name is Bios's own.
- Every path inside the manifest is relative to the plugin folder. No absolute paths, no `..`.
- `data.enzymes` lists files of restriction enzymes: a JSON array of
  `{"name","aliases","site","top_cut","bottom_cut","type2s"}` objects, a TSV with a
  `name,site,top_cut,bottom_cut` header, or a REBASE-style text block. Offsets are gap coordinates
  on the plus strand, counted from the leftmost base of the recognition match, exactly as
  `bios-core`'s own table uses them. An enzyme with no offsets is recognition-only and is never a
  blunt cut. A plugin entry replaces a table entry with the same name, which is how a wrong built-in
  is corrected.
- `mcp` is a command Bios writes into the agents on this computer under the server name
  `bios-<name>`, so the agent has the plugin's tools the next time it starts.
- Plugins live in `$BIOS_PLUGINS_DIR`, else `$BIOS_CONFIG_DIR/plugins`, else `~/Library/Application
  Support/bios/plugins`, one folder each. A folder that does not parse is skipped and reported; it
  never stops Bios.

### Adding an enzyme that Bios has no cut positions for

Some enzymes are in Bios by name and site but with no cut positions, and Bios refuses to guess:
`digest_plasmid` says it has no verified cut positions for that enzyme. That is the entry a plugin
should carry, and this is how to write it.

1. Find which enzymes are like that. `list_enzymes` reports each one with a `site` and a `leaves`:
   where the cut is known, `site` carries a `^` at the cut (`G^AATTC`) and `leaves` says what the
   cut leaves (`5′ AATT`, or `blunt`); where it is not, `site` has no `^` and `leaves` is empty. The
   empty pair is the entry to write. (Which group an enzyme is in — "Cuts once", "Doesn't cut" — is
   about the plasmid in front of you, not about the enzyme.)
2. Get the two offsets from a chart a supplier publishes (NEB, Takara, Thermo — each has one, and it
   is the thing to cite), or from REBASE. Both state the same two numbers; if a chart shows no cut
   position for the enzyme, do not invent one.
3. Write the numbers as gap coordinates from the leftmost base of the recognition site: for
   `GAT^ATC` the top and bottom offsets are both 3. Put them in the file, and say in your README
   which chart they came from.
4. Prove it changed something, with the plugin in place and again with the folder empty — the digest
   must differ, and no other enzyme's answer may move.

An entry with no offsets is allowed on purpose: it keeps an enzyme recognition-only, which is how a
wrong recognition site is corrected without claiming a cut.

Three commands do the work:

- `bios-cli plugin add <folder-or-git-url>` installs one, checking it first. `--dry-run` says what
  it would do and changes nothing.
- `bios-cli plugin list` says what loaded, what was skipped, and what each plugin provides.
- `bios-cli plugin remove <name>` takes its tools out of the agents on this computer.

Three worked plugins are in this repository, under `plugins/`: `template/` is the smallest thing
that works, `typeiis-extras/` adds enzymes, and `ncbi-tools/` adds tools that call an outside
service. Copy the one nearest what you are writing.

The list of known plugins is the GitHub topic
[`bios-plugin`](https://github.com/topics/bios-plugin), and the machine-readable copy is at
<https://usebios.bio/plugins.json>.

## The version promise

Frozen, and a change to any of them is a breaking change:

- the file format: GenBank in and out, `.bios/journal/` and `.bios/objects/`, the
  `bios_construct_id:` comment, and that a project is a folder and a plasmid a file;
- the command names and their parameter names, and that a `read` command changes nothing;
- the plugin manifest fields above: `name`, `version`, `description`, `homepage`, `license`,
  `data.enzymes`, `mcp`;
- the boundary list at the top of this page.

Not frozen: the drawing of the window, the text of messages, the contents of the built-in enzyme
table, and anything a command returns beyond what its description promises.

Adding a command, a parameter or a manifest field is not a breaking change. Removing or renaming one
is: it waits for a new contract version, and the old version keeps working for one release. A
breaking change is announced in the release notes, and the version at the top of this file changes.
