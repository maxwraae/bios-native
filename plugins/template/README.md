# Bios plugin template

A plugin is a folder with `bios-plugin.json` beside its files. This folder is a working one:
copy it, rename the copy to your plugin's name, and change the four things below. It has one
MCP tool and no data files; delete what you do not need.

```
my-plugin/
  bios-plugin.json   what the plugin is and what it provides
  server.py          its MCP server (delete if it only adds data)
  README.md          this file — say what it adds and where your data comes from
```

## What to change

1. **`bios-plugin.json`**
   - `name`: lowercase, matches `[a-z0-9][a-z0-9._-]*`, and is not `bios`. The folder is
     copied into the plugin root under this name, and the MCP server is registered as
     `bios-<name>`.
   - `version` and `description`: required; the description is one line.
   - `homepage`, `license`: optional.
   - `mcp`: `command`, `args`, `env`. Relative file arguments (like `server.py`) are turned
     into absolute paths inside the plugin folder when the plugin is added. Remove the whole
     `mcp` block for a data-only plugin.
   - `data.enzymes`: list of enzyme files relative to the folder (no absolute paths, no
     `..`). Remove it or leave the list empty if you have none. Three file shapes work:

     ```
     # 1. JSON array
     [{"name": "MyEnzI", "aliases": ["MyE"], "site": "ACGACGT", "top_cut": 2, "bottom_cut": 5, "type2s": false}]

     # 2. TSV or comma-separated, header row required (extra columns aliases, type2s are read)
     name	site	top_cut	bottom_cut
     MyEnzI	ACGACGT	2	6

     # 3. REBASE-style text, one enzyme per line
     MyEnzI ACGACGT cut: 2 5
     MyBluntI CCCGGG blunt
     MyCaretI G^AATTC
     MyRecOnlyI TTACGA
     ```

     `site` is an IUPAC sequence. `top_cut` and `bottom_cut` are gap offsets on the plus
     strand counted from the leftmost base of the recognition match (EcoRI G^AATTC is 1 and
     5). Leave both out for a recognition-only entry — it will never cut. An entry with the
     same name as a built-in enzyme replaces it.

2. **`server.py`** — replace the example `reverse_complement` tool with your own. Speak MCP
   over stdio as one JSON object per line: answer `initialize`, `tools/list` and
   `tools/call`, ignore notifications (no `id`). Standard library only is easiest to share;
   never print anything to stdout except protocol replies (use stderr for logs). Never put
   credentials in the file.

3. **`README.md`** — say what it adds and where any data came from (for enzymes, the
   supplier chart or paper you transcribed, and that you transcribed it).

4. **Test it before sharing**

   ```
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
     '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"reverse_complement","arguments":{"sequence":"GAATTC"}}}' \
     | python3 server.py
   bios-cli plugin add ./my-plugin --dry-run
   bios-cli plugin add ./my-plugin
   bios-cli plugin list
   ```

   `plugin add` copies the folder into the plugin root (`~/Library/Application Support/bios/plugins`,
   `$BIOS_CONFIG_DIR/plugins`, or `$BIOS_PLUGINS_DIR`) and writes `bios-my-plugin` into each
   agent it finds. Restart the agent (and Bios, for enzyme data) to see the tools and enzymes.
   Take it out with `bios-cli plugin remove my-plugin` (add `--delete` to remove the folder).
