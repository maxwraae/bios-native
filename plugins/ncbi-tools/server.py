#!/usr/bin/env python3
"""A small MCP server (stdio, JSON-RPC 2.0, one JSON object per line) that calls NCBI
E-utilities. Standard library only; no credentials.

Tools:
  ncbi_search_nucleotide  esearch + esummary over the `nuccore` database
  ncbi_fetch_genbank      efetch one nucleotide record as GenBank text (truncated if huge)

Run by the agent that has this plugin wired in; Bios itself never runs this file.
"""

import json
import sys
import urllib.parse
import urllib.request

BASE = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/"
UA = "bios-ncbi-tools/1.0 (MCP stdio server for Bios plugin)"
MAX_GENBANK_CHARS = 20000


def get(path, params, timeout=25):
    params = dict(params, tool="bios-ncbi-tools")
    url = BASE + path + "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read().decode("utf-8", errors="replace")


def search_nucleotide(query, retmax=5):
    query = (query or "").strip()
    if not query:
        raise ValueError("query is required")
    try:
        retmax = max(1, min(20, int(retmax)))
    except (TypeError, ValueError):
        retmax = 5
    found = json.loads(get("esearch.fcgi", {"db": "nuccore", "term": query, "retmax": retmax, "retmode": "json"}))
    result = found.get("esearchresult", {})
    ids = result.get("idlist", [])
    lines = ["NCBI nucleotide (nuccore) search: %s" % query, "Total records: %s" % result.get("count", "0")]
    if not ids:
        return "\n".join(lines)
    summary = json.loads(get("esummary.fcgi", {"db": "nuccore", "id": ",".join(ids), "retmode": "json"}))
    docsums = summary.get("result", {})
    for uid in ids:
        d = docsums.get(uid, {})
        accession = d.get("accessionversion") or d.get("caption") or uid
        title = " ".join(str(d.get("title", "")).split())
        length = d.get("slen") or d.get("sllength") or "?"
        lines.append("- %s (%s bp): %s" % (accession, length, title))
    return "\n".join(lines)


def fetch_genbank(accession, max_chars=MAX_GENBANK_CHARS):
    accession = (accession or "").strip().split(".")[0]
    if not accession or not all(c.isalnum() or c == "_" for c in accession):
        raise ValueError("accession must be a nucleotide accession such as NM_000546")
    text = get("efetch.fcgi", {"db": "nuccore", "id": accession, "rettype": "gb", "retmode": "text"})
    text = text.strip()
    if not text or text.lower().startswith("error"):
        raise ValueError("NCBI returned no GenBank record for %s" % accession)
    try:
        max_chars = max(500, min(200000, int(max_chars)))
    except (TypeError, ValueError):
        max_chars = MAX_GENBANK_CHARS
    if len(text) > max_chars:
        text = text[:max_chars] + "\n... [truncated at %d characters by the plugin; the full record is longer]" % max_chars
    return text


TOOLS = [
    {
        "name": "ncbi_search_nucleotide",
        "description": "Search NCBI Nucleotide (nuccore) for sequences and return the top records with accession, length and title. Read-only HTTP to NCBI E-utilities esearch/esummary.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "NCBI query, e.g. 'pUC19[title] AND 2686[SLEN]' or 'human TP53 mRNA'"},
                "retmax": {"type": "integer", "description": "How many records to return (1-20, default 5)"},
            },
            "required": ["query"],
        },
    },
    {
        "name": "ncbi_fetch_genbank",
        "description": "Fetch one nucleotide record from NCBI as GenBank text (efetch), so features and sequence can be read. Output is truncated past 20000 characters unless a larger max_chars is given.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "accession": {"type": "string", "description": "Nucleotide accession such as NM_000546 or NC_000001; a version suffix is ignored."},
                "max_chars": {"type": "integer", "description": "Maximum characters of GenBank text to return (default 20000)"},
            },
            "required": ["accession"],
        },
    },
]


def call_tool(name, arguments):
    arguments = arguments or {}
    if name == "ncbi_search_nucleotide":
        return search_nucleotide(arguments.get("query", ""), arguments.get("retmax", 5))
    if name == "ncbi_fetch_genbank":
        return fetch_genbank(arguments.get("accession", ""), arguments.get("max_chars", MAX_GENBANK_CHARS))
    raise ValueError("unknown tool: %s" % name)


def handle(request):
    method = request.get("method")
    params = request.get("params") or {}
    if method == "initialize":
        return {
            "protocolVersion": params.get("protocolVersion") or "2024-11-05",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "bios-ncbi-tools", "version": "1.0.0"},
        }
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": TOOLS}
    if method == "tools/call":
        try:
            text = call_tool(params.get("name"), params.get("arguments"))
            return {"content": [{"type": "text", "text": text}], "isError": False}
        except Exception as exc:  # report the reason to the agent, never crash the server
            return {"content": [{"type": "text", "text": "NCBI tool failed: %s" % exc}], "isError": True}
    raise KeyError(method)


def main():
    stdin = sys.stdin.buffer
    stdout = sys.stdout.buffer
    for raw in stdin:
        line = raw.strip()
        if not line:
            continue
        try:
            request = json.loads(line.decode("utf-8"))
        except Exception as exc:
            reply = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "parse error: %s" % exc}}
            stdout.write((json.dumps(reply) + "\n").encode("utf-8"))
            stdout.flush()
            continue
        if not isinstance(request, dict):
            continue
        request_id = request.get("id")
        if request_id is None:
            continue  # a notification such as notifications/initialized: no reply
        try:
            result = handle(request)
            reply = {"jsonrpc": "2.0", "id": request_id, "result": result}
        except KeyError as exc:
            reply = {"jsonrpc": "2.0", "id": request_id, "error": {"code": -32601, "message": "method not found: %s" % exc}}
        except Exception as exc:
            reply = {"jsonrpc": "2.0", "id": request_id, "error": {"code": -32603, "message": "%s: %s" % (type(exc).__name__, exc)}}
        stdout.write((json.dumps(reply) + "\n").encode("utf-8"))
        stdout.flush()


if __name__ == "__main__":
    main()
