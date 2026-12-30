# typeiis-extras

A data-only Bios plugin. It adds four Type IIS restriction enzymes to Bios's built-in
restriction-enzyme table: no code, no MCP server, only `bios-plugin.json` and
`data/enzymes.tsv`.

## What it adds

| Enzyme | Recognition and cut (NEB notation) | Top / bottom offset | In Bios's built-in table? |
|---|---|---|---|
| BtsIMutI | CAGTG(2/0) | 7 / 5 | no, not at all |
| BsmAI | GTCTC(1/5) | 6 / 10 | reachable only as an alias of BcoDI |
| BsrDI | GCAATG(2/0) | 8 / 6 | reachable only as an alias of BseMI |
| BspQI | GCTCTTC(1/4) | 8 / 11 | reachable only as an alias of SapI |

BtsIMutI (the engineered BtsI variant that recognizes the 5-base site CAGTG) is the enzyme
the built-in table does not resolve under any name. The other three are listed by NEB as
their own products; the built-in table knows them only as aliases of isoschizomers, so this
plugin gives each its own row, described by its own NEB name.

## Where the numbers come from

The recognition sequences and cut positions were transcribed by hand from New England
Biolabs' **Type IIS Restriction Enzymes** selection chart,
<https://www.neb.com/en/tools-and-resources/selection-charts/type-iis-restriction-enzymes>
(read 30 December 2026), against its notation `SITE(top/bottom)`. In that notation the
numbers are bases beyond the 3' end of the recognition site (a negative number reaches back
into the site), so Bios's offsets — counted from the leftmost base of the recognition match —
are `site length + number`: CAGTG(2/0) on a 5-base site becomes 7 and 5.

These are therefore a supplier's chart values, transcribed, not measured here and not
independently checked against REBASE or against a digest on a gel. If a cut looks wrong at
the bench, check it against NEB's own product page and fix this file: an entry with the same
name as a built-in replaces it.

## Install

```
bios-cli plugin add plugins/typeiis-extras
bios-cli plugin list
```

Or copy the `typeiis-extras` folder into the plugin root
(`~/Library/Application Support/bios/plugins`, or `$BIOS_PLUGINS_DIR`). The enzymes are read
when Bios starts. Then, for example:

```
bios-cli run <project> find_restriction_sites '{"plasmid":"pUC19","enzymes":["BtsIMutI","BsmAI"]}'
bios-cli run <project> digest_plasmid '{"plasmid":"pUC19","enzymes":["BtsIMutI"]}'
```

## Replace a built-in entry

An entry with the same name as a built-in replaces it (that is how a wrong built-in is
corrected). In the TSV, add a row with that name; in the JSON form, an object with that
`name`. Only entries you list change; everything else in the table stays exactly as it was.
