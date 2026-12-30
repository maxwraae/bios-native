# ncbi-tools

A tools plugin: a small MCP server, standard-library Python only, that calls NCBI's public
E-utilities. No API key, no credentials, nothing to install beyond `python3`.

## What it adds

Two read-only tools to every agent that has the plugin wired in:

| Tool | What it does |
|---|---|
| `ncbi_search_nucleotide` | `esearch` + `esummary` on NCBI Nucleotide (`nuccore`): top records with accession, length and title |
| `ncbi_fetch_genbank` | `efetch` of one nucleotide record as GenBank text (capped at 20,000 characters by default) |

The server speaks MCP over stdio as one JSON object per line: `initialize`, `tools/list`,
`tools/call`. It sends nothing to stdout except protocol replies.

## Install and use

```
bios-cli plugin add plugins/ncbi-tools
bios-cli plugin list
```

`plugin add` copies the folder into the plugin root and writes this server into every agent
it finds under the name `bios-ncbi-tools`, with `server.py` resolved to its absolute path
inside the plugin folder. Start a new session in the agent; the two tools appear there.
Bios itself never runs `server.py`.

Remove it with `bios-cli plugin remove ncbi-tools` (the folder stays unless `--delete`).

## Try the server by hand

```
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ncbi_search_nucleotide","arguments":{"query":"pUC19[title] AND 2686[SLEN]","retmax":3}}}' \
  | python3 server.py
```

NCBI asks heavy users to stay under 3 requests a second without a key; these two tools make
at most two requests per call and are meant for occasional lookups, not bulk downloads.
