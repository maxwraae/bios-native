#!/usr/bin/env python3
"""A minimal Bios plugin MCP server: one tool, standard library only, stdio JSON-RPC 2.0.

Copy this folder, rename it, and change the pieces marked CHANGE.
"""

import json
import sys

# CHANGE: write the tool(s) your plugin adds.
COMPLEMENT = str.maketrans("ACGTUacgtu", "TGCAAtgcaa")


def reverse_complement(sequence):
    sequence = (sequence or "").strip()
    if not sequence:
        raise ValueError("sequence is required")
    return sequence.translate(COMPLEMENT)[::-1]


TOOLS = [
    {
        # CHANGE: tool name and description. Names are lowercase with underscores.
        "name": "reverse_complement",
        "description": "Return the reverse complement of a DNA sequence (A/C/G/T, case kept).",
        "inputSchema": {
            "type": "object",
            "properties": {"sequence": {"type": "string", "description": "DNA sequence, 5' to 3'"}},
            "required": ["sequence"],
        },
    },
]


def call_tool(name, arguments):
    arguments = arguments or {}
    if name == "reverse_complement":
        return reverse_complement(arguments.get("sequence", ""))
    raise ValueError("unknown tool: %s" % name)


def handle(request):
    method = request.get("method")
    params = request.get("params") or {}
    if method == "initialize":
        return {
            "protocolVersion": params.get("protocolVersion") or "2024-11-05",
            "capabilities": {"tools": {}},
            # CHANGE: server name and version.
            "serverInfo": {"name": "my-plugin", "version": "0.1.0"},
        }
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": TOOLS}
    if method == "tools/call":
        try:
            text = call_tool(params.get("name"), params.get("arguments"))
            return {"content": [{"type": "text", "text": text}], "isError": False}
        except Exception as exc:
            return {"content": [{"type": "text", "text": "tool failed: %s" % exc}], "isError": True}
    raise KeyError(method)


def main():
    for raw in sys.stdin.buffer:
        line = raw.strip()
        if not line:
            continue
        request = json.loads(line.decode("utf-8"))
        if not isinstance(request, dict) or request.get("id") is None:
            continue  # notifications get no reply
        try:
            reply = {"jsonrpc": "2.0", "id": request["id"], "result": handle(request)}
        except KeyError as exc:
            reply = {"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32601, "message": "method not found: %s" % exc}}
        except Exception as exc:
            reply = {"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32603, "message": str(exc)}}
        sys.stdout.write(json.dumps(reply) + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
