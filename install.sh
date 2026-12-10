#!/bin/sh
# Installs Bios from its newest GitHub release:
#   curl -fsSL https://raw.githubusercontent.com/maxwraae/bios-native/main/install.sh | sh
# Into /Applications, or ~/Applications when /Applications/Bios.app is another app or the folder
# is not writable. A file curl downloads is not quarantined, so macOS opens the ad-hoc-signed app.
#
# To install one particular version instead, to go back to it or to try updating from it:
#   curl -fsSL https://raw.githubusercontent.com/maxwraae/bios-native/main/install.sh | BIOS_VERSION=0.1.16 sh
set -eu

repo=maxwraae/bios-native
id=com.wraae.bios.native

[ "$(uname -s)" = Darwin ] || { echo "Bios runs on macOS only." >&2; exit 1; }
case "$(uname -m)" in
  arm64) arch=aarch64 ;;
  x86_64) arch=x86_64 ;;
  *) echo "Bios has no build for $(uname -m)." >&2; exit 1 ;;
esac

# The newest release is read from where github.com's own "latest" link leads, never from
# api.github.com. The API answers 60 requests an hour per internet address without a login, and a
# whole institute often shares one address; on the day 0.1.16 came out it refused this very check.
if [ -n "${BIOS_VERSION:-}" ]; then
  tag=v${BIOS_VERSION#v}
else
  latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") || latest=""
  case $latest in
    */releases/tag/v*) tag=${latest##*/} ;;
    *) echo "Could not find Bios's newest release at https://github.com/$repo/releases" >&2; exit 1 ;;
  esac
fi
base=https://github.com/$repo/releases/download/$tag

tmp=$(mktemp -d)
trap 'hdiutil detach -quiet "$tmp/mnt" 2>/dev/null || true; rm -rf "$tmp"' EXIT

# A release without checksums is not installed. Skipping the check quietly, as this once did,
# means installing whatever arrived and saying nothing about it.
curl -fsSL -o "$tmp/sums" "$base/SHA256SUMS.txt" ||
  { echo "Found no Bios $tag with a SHA256SUMS.txt at https://github.com/$repo/releases, so nothing was installed." >&2; exit 1; }

# The checksums name every file in the release, so they also say which one is for this Mac: the
# image that runs on every Mac when there is one, else the one for this kind of chip.
pick() { sed -n "s/^[0-9a-f]\{64\} \{1,2\}\*\{0,1\}\(bios-[^ ]*-macos-$1\.dmg\)\$/\1/p" "$tmp/sums" | head -n 1; }
name=$(pick universal)
[ -n "$name" ] || name=$(pick "$arch")
[ -n "$name" ] || { echo "Bios $tag has no file for this Mac ($arch)." >&2; exit 1; }

echo "Downloading $name"
curl -fL --progress-bar -o "$tmp/$name" "$base/$name"
want=$(grep " \*\{0,1\}$name\$" "$tmp/sums" | cut -d ' ' -f 1)
[ -n "$want" ] || { echo "SHA256SUMS.txt does not list $name; nothing was installed." >&2; exit 1; }
got=$(shasum -a 256 "$tmp/$name" | cut -d ' ' -f 1)
[ "$want" = "$got" ] || { echo "The download does not match the release's checksum; nothing was installed." >&2; exit 1; }

# Bios already installed is replaced where it is.
ours() { [ "$(defaults read "$1/Contents/Info" CFBundleIdentifier 2>/dev/null)" = "$id" ]; }
if ours /Applications/Bios.app; then dest=/Applications
elif ours "$HOME/Applications/Bios.app"; then dest=$HOME/Applications
elif [ ! -e /Applications/Bios.app ] && [ -w /Applications ]; then dest=/Applications
else dest=$HOME/Applications
fi
mkdir -p "$dest"
app=$dest/Bios.app

hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/mnt" "$tmp/$name"
rm -rf "$app.new"
ditto "$tmp/mnt/Bios.app" "$app.new"
if [ "$(osascript -e "application id \"$id\" is running" 2>/dev/null)" = true ]; then
  osascript -e "tell application id \"$id\" to quit" >/dev/null 2>&1 || true
fi
rm -rf "$app"
mv "$app.new" "$app"

echo "Installed Bios in $app"

# Proof, not an announcement: the installed program answers a question with a known answer, so a
# copy that unpacked but cannot run says so here instead of the first time someone needs it.
cli=$app/Contents/MacOS/bios-cli
said=$("$cli" run "${TMPDIR:-/tmp}" sequence_stats '{"sequence":"ATGGTGAGCAAGGGCGAGGAGCTG"}' 2>&1 || true)
case $said in
  *64.7*) echo "Checked: it reports a melting temperature of 64.7 C for a test sequence, which is right." ;;
  *) echo "Bios is installed in $app but did not answer correctly, so something is wrong:" >&2; echo "$said" >&2; exit 1 ;;
esac

echo

# Connecting the agent is the half of the install that is easy to forget, so it is done here for
# every agent on this machine rather than printing a line and hoping. Each is pointed at *this*
# copy, replacing an earlier `bios`: whoever runs this installer means this copy to be the one
# their agent talks to. Only per-user settings are touched, never a project's shared ones.
next=""
done_for() { next="$next  $1
"; }

if command -v claude >/dev/null 2>&1; then
  # `claude mcp add` refuses a name it already has and leaves the old path in place.
  claude mcp remove --scope user bios >/dev/null 2>&1 || true
  if claude mcp add --scope user bios -- "$cli" mcp >/dev/null 2>&1; then
    echo "Connected to Claude Code as \"bios\"."
    done_for "Claude Code: type /mcp and reconnect \"bios\"."
  else
    echo "Connecting Claude Code did not work. Run this yourself:"
    echo "  claude mcp add --scope user bios -- \"$cli\" mcp"
  fi
fi

if command -v codex >/dev/null 2>&1; then
  codex mcp remove bios >/dev/null 2>&1 || true
  if codex mcp add bios -- "$cli" mcp >/dev/null 2>&1; then
    echo "Connected to Codex as \"bios\"."
    done_for "Codex: start a new session, or restart the app."
  else
    echo "Connecting Codex did not work. Run this yourself:"
    echo "  codex mcp add bios -- \"$cli\" mcp"
  fi
fi

if command -v gemini >/dev/null 2>&1; then
  gemini mcp remove --scope user bios >/dev/null 2>&1 || true
  if gemini mcp add --scope user bios "$cli" mcp >/dev/null 2>&1; then
    echo "Connected to Gemini CLI as \"bios\"."
    done_for "Gemini CLI: start a new session."
  else
    echo "Connecting Gemini CLI did not work. Run this yourself:"
    echo "  gemini mcp add --scope user bios \"$cli\" mcp"
  fi
fi

# xAI's own command line, which keeps its servers in ~/.grok/config.toml and adds one itself.
if command -v grok >/dev/null 2>&1; then
  grok mcp remove bios >/dev/null 2>&1 || true
  if grok mcp add bios -- "$cli" mcp >/dev/null 2>&1; then
    echo "Connected to Grok Build as \"bios\"."
    done_for "Grok Build: start a new session."
  else
    echo "Connecting Grok Build did not work. Run this yourself:"
    echo "  grok mcp add bios -- \"$cli\" mcp"
  fi
fi

# Apps with no command line keep their servers in a settings file of their own: a JSON one under
# `mcpServers` (the Claude app, Cursor, Windsurf, Cline), under `context_servers` (Zed) or under
# `mcp.servers` (opencode), and a TOML one under `[mcp_servers]` (the ChatGPT app, which reads
# Codex's). A JSON file is edited with JavaScript, which every Mac has (osascript), so the rest of
# the file is kept exactly as data. A file that is not a JSON object, or whose servers are not
# one, is left as it is: it belongs to the app, and a guess could break it. The file as it was is
# kept beside it.
esc=$(printf '%s' "$cli" | sed 's/\\/\\\\/g; s/"/\\"/g')
entry=$(printf '{"command":"%s","args":["mcp"]}' "$esc")
local_entry=$(printf '{"type":"local","command":["%s","mcp"],"enabled":true}' "$esc")

# put_server <file> <keys, as a.b> <shape: command-args or local>
put_server() {
  [ -f "$1" ] && cp "$1" "$1.before-bios"
  osascript -l JavaScript - "$1" "$cli" "$2" "$3" >/dev/null 2>&1 <<'JS'
ObjC.import('Foundation')
function run(argv) {
  const [file, cli, keys, shape] = argv
  let config = {}
  if ($.NSFileManager.defaultManager.fileExistsAtPath(file)) {
    const text = $.NSString.stringWithContentsOfFileEncodingError(file, $.NSUTF8StringEncoding, null)
    if (text.isNil()) throw new Error('unreadable')
    const said = ObjC.unwrap(text)
    if (said.trim() !== '') config = JSON.parse(said)
  }
  const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v)
  if (!isObject(config)) throw new Error('not an object')
  let at = config
  for (const key of keys.split('.')) {
    if (at[key] === undefined) at[key] = {}
    if (!isObject(at[key])) throw new Error(key + ' is not an object')
    at = at[key]
  }
  at.bios = shape === 'local' ? { type: 'local', command: [cli, 'mcp'], enabled: true } : { command: cli, args: ['mcp'] }
  const out = $(JSON.stringify(config, null, 2) + '\n')
  if (!out.writeToFileAtomicallyEncodingError(file, true, $.NSUTF8StringEncoding, null)) throw new Error('unwritable')
}
JS
}

# connect_app <name> <folder> <file name> <keys> <shape> <step>. The folder says whether the app
# is on this computer: nothing is made for one that is not.
connect_app() {
  [ -d "$2" ] || return 0
  shape_entry=$entry
  [ "$5" = local ] && shape_entry=$local_entry
  if put_server "$2/$3" "$4" "$5"; then
    echo "Connected to $1 as \"bios\"."
    done_for "$1: $6"
  else
    echo "Connecting $1 did not work: $2/$3 could not be read. Add this under \"$4\" there:"
    echo "  \"bios\": $shape_entry"
  fi
}

desktop="$HOME/Library/Application Support/Claude"
if [ -d "$desktop" ]; then
  if put_server "$desktop/claude_desktop_config.json" mcpServers command-args; then
    echo "Connected to the Claude app as \"bios\"."
    done_for "Claude app: quit it (Cmd-Q) and open it again."
  else
    echo "Connecting the Claude app did not work: its settings file could not be read. Add this"
    echo "under \"mcpServers\" in $desktop/claude_desktop_config.json:"
    echo "  \"bios\": $entry"
  fi
fi

connect_app Cursor "$HOME/.cursor" mcp.json mcpServers command-args "restart it."
# Windsurf's newer builds keep the same file under another name; whichever folder is there is told.
connect_app Windsurf "$HOME/.codeium/windsurf" mcp_config.json mcpServers command-args "restart it."
connect_app Windsurf "$HOME/.config/devin" mcp_config.json mcpServers command-args "restart it."
connect_app Zed "$HOME/.config/zed" settings.json context_servers command-args "restart it."
connect_app Cline "$HOME/Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev/settings" \
  cline_mcp_settings.json mcpServers command-args "reload VS Code."
connect_app opencode "$HOME/.config/opencode" opencode.json mcp.servers local "start a new session."

# The ChatGPT app reads Codex's own settings, ~/.codex/config.toml, so a Mac with the app and no
# `codex` command line — which is most of them — is connected by writing that file. TOML, and
# there is no TOML reader here, so only the two plain cases are written: a file with no
# `[mcp_servers.bios]` has one added at its end, and one that has that block has it replaced.
# Anything less plain (an `mcp_servers = { … }` on one line, a `bios = { … }` key) is left alone
# with the lines to add printed, because appending to it would make two keys of one name and
# Codex and the app would refuse the whole file.
toml_entry="[mcp_servers.bios]
command = \"$esc\"
args = [\"mcp\"]"
if [ -d /Applications/ChatGPT.app ] || [ -d "$HOME/Applications/ChatGPT.app" ]; then
  codex_config=$HOME/.codex/config.toml
  if [ ! -f "$codex_config" ]; then
    mkdir -p "$HOME/.codex"
    printf '%s\n' "$toml_entry" > "$codex_config"
    chatgpt=yes
  elif grep -Eq '^[[:space:]]*(mcp_servers[[:space:]]*=|bios[[:space:]]*=|\[mcp_servers\.bios\.)' "$codex_config"; then
    chatgpt=no
  else
    cp "$codex_config" "$codex_config.before-bios"
    # Every line but the old [mcp_servers.bios] block, which runs to the next [header] or the end.
    awk '/^[[:space:]]*\[/ { ours = ($0 ~ /^[[:space:]]*\[mcp_servers\.bios\][[:space:]]*$/) }
         !ours { print }' "$codex_config.before-bios" > "$codex_config.bios-new"
    printf '\n%s\n' "$toml_entry" >> "$codex_config.bios-new"
    mv "$codex_config.bios-new" "$codex_config"
    chatgpt=yes
  fi
  # Read back before saying it is connected.
  if [ "$chatgpt" = yes ] && grep -q "^command = \"$esc\"\$" "$codex_config"; then
    echo "Connected to the ChatGPT app as \"bios\"."
    done_for "ChatGPT app: quit it and open it again."
  else
    echo "Connecting the ChatGPT app did not work: $codex_config is not plain enough to add to"
    echo "safely. Add this yourself:"
    printf '%s\n' "$toml_entry" | sed 's/^/  /'
  fi
fi

# Goose and Continue keep their servers in YAML, which nothing here rewrites: a person's comments
# and quoting are their own. The lines to add are printed instead.
if [ -f "$HOME/.config/goose/config.yaml" ]; then
  echo "Goose is on this computer. Add these lines to ~/.config/goose/config.yaml yourself, then"
  echo "start a new session:"
  echo "  extensions:"
  echo "    bios:"
  echo "      type: stdio"
  echo "      cmd: \"$esc\""
  echo "      args: [\"mcp\"]"
  echo "      enabled: true"
fi

if [ -f "$HOME/.continue/config.yaml" ]; then
  echo "Continue is on this computer. Add these lines to ~/.continue/config.yaml yourself, then"
  echo "reload your editor:"
  echo "  mcpServers:"
  echo "    - name: bios"
  echo "      command: \"$esc\""
  echo "      args: [\"mcp\"]"
fi

echo
if [ -n "$next" ]; then
  # Every agent loads a new server only when it is reconnected or restarted, and only the person
  # can do that. Until then Bios's tools do not appear, not even to an agent that ran this.
  echo "One thing left, for the tools to appear:"
  printf '%s' "$next"
else
  echo "No agent found on this computer to connect. For Claude Code, run:"
  echo "  claude mcp add --scope user bios -- \"$cli\" mcp"
  echo "Any other agent: add a stdio MCP server named \"bios\" whose command is"
  echo "  $cli"
  echo "with the one argument: mcp"
fi
