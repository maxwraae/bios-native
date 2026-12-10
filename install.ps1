# Installs Bios from its newest GitHub release:
#   irm https://raw.githubusercontent.com/maxwraae/bios-native/main/install.ps1 | iex
#
# Into %LOCALAPPDATA%\Programs\bios, or over a copy already installed somewhere else.
#
# Why this line and not the zip from a browser: Windows marks a browser download with the Mark of
# the Web, and SmartScreen stops a marked program that is not signed by a paid-for certificate.
# `Invoke-WebRequest` does not mark what it downloads, and `Expand-Archive` of an unmarked zip
# writes unmarked files, so Bios opens with nothing in the way. `Unblock-File` below removes the
# mark anyway, for the case where someone downloaded the zip by hand and ran this afterwards.

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = 'maxwraae/bios-native'
# `bios`, not `Bios`: craft-update's portable installer owns a folder only under this name, so a
# copy put here today can be replaced in place by a later version.
$leaf = 'bios'

# `$env:OS` and not `$IsWindows`: Windows PowerShell 5.1, which is what "PowerShell" opens to on
# a PC, has no `$IsWindows`, and `Set-StrictMode` turns reading a variable that does not exist
# into an error. So the obvious test would fail on the one version most people have.
if ($env:OS -ne 'Windows_NT') {
    throw 'install.ps1 installs Bios on Windows. On a Mac use install.sh.'
}

# One x64 build serves every PC: an Arm PC runs it too.
$pattern = '^bios-.*-windows-x64-portable\.zip$'

# The newest release is read from where github.com's own "latest" link leads, never from
# api.github.com. The API answers 60 requests an hour per internet address without a login, and a
# whole institute often shares one address; on the day 0.1.16 came out it refused this very check.
# `$env:BIOS_VERSION` installs one particular version instead, to go back to it or to try updating
# from it.
if ($env:BIOS_VERSION) {
    $tag = 'v' + $env:BIOS_VERSION.TrimStart('v')
} else {
    Write-Host 'Looking for the newest Bios'
    $latest = Invoke-WebRequest -Uri "https://github.com/$repo/releases/latest" -Method Head -UseBasicParsing
    # Where the redirect ended, which each PowerShell keeps in a different place: Windows
    # PowerShell 5.1 on its response, PowerShell 7 on the request that was finally sent. Looked up
    # by name, because `Set-StrictMode` turns reading a property that is not there into an error.
    $landed = $null
    if ($latest.BaseResponse.PSObject.Properties['ResponseUri']) {
        $landed = $latest.BaseResponse.ResponseUri.AbsoluteUri
    } elseif ($latest.BaseResponse.PSObject.Properties['RequestMessage']) {
        $landed = $latest.BaseResponse.RequestMessage.RequestUri.AbsoluteUri
    }
    if (-not ($landed -match '/releases/tag/(v[^/]+)$')) {
        throw "Could not find Bios's newest release at https://github.com/$repo/releases"
    }
    $tag = $Matches[1]
}
$base = "https://github.com/$repo/releases/download/$tag"

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("bios-install-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    # The release publishes SHA256SUMS.txt beside the zip. A release without one is not installed:
    # saying nothing here would mean installing whatever arrived. Saved and read back as text:
    # GitHub serves it as application/octet-stream, for which Windows PowerShell 5.1 hands back
    # `.Content` as bytes, and no line of bytes matches below.
    $sumsFile = Join-Path $tmp 'SHA256SUMS.txt'
    try {
        Invoke-WebRequest -Uri "$base/SHA256SUMS.txt" -OutFile $sumsFile -UseBasicParsing
    } catch {
        throw "Found no Bios $tag with a SHA256SUMS.txt at https://github.com/$repo/releases, so nothing was installed."
    }
    $sums = Get-Content -Raw -Path $sumsFile

    # The checksums name every file in the release, so they also say which one is for Windows.
    $name = $null
    $want = $null
    foreach ($line in ($sums -split "`r?`n")) {
        # "<hex>  <name>", with an optional * before the name, as shasum writes it.
        # Each `-match` replaces `$Matches`, so both groups are taken before the name is tested.
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
            $hex = $Matches[1]
            $file = $Matches[2].Trim()
            if ($file -match $pattern) {
                $want = $hex
                $name = $file
            }
        }
    }
    if (-not $name) {
        throw "Bios $tag has no file for Windows."
    }

    $zip = Join-Path $tmp $name
    Write-Host "Downloading $name"
    Invoke-WebRequest -Uri "$base/$name" -OutFile $zip -UseBasicParsing
    $got = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash
    if ($got -ine $want) {
        throw "The download does not match the release's checksum; nothing was installed."
    }

    # Bios already installed is replaced where it is.
    $installed = Get-Command -Name 'bios-cli' -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty Source
    if ($installed) {
        $dest = Split-Path -Parent $installed
    } else {
        $dest = Join-Path $env:LOCALAPPDATA (Join-Path 'Programs' $leaf)
    }

    # Ask an open window to close before its program is replaced, and only insist if it will not.
    foreach ($p in @(Get-Process -Name 'bios' -ErrorAction SilentlyContinue)) {
        $null = $p.CloseMainWindow()
        if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    }

    # Unpacked beside the destination first, so a half-written copy never replaces a working one.
    $staged = Join-Path $tmp 'staged'
    Expand-Archive -Path $zip -DestinationPath $staged -Force
    Get-ChildItem -Path $staged -Recurse -File | Unblock-File
    foreach ($program in @('bios.exe', 'bios-cli.exe')) {
        if (-not (Test-Path (Join-Path $staged $program))) {
            throw "The release's zip does not hold $program; nothing was installed."
        }
    }

    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    Copy-Item -Path (Join-Path $staged '*') -Destination $dest -Recurse -Force

    Write-Host "Installed Bios in $dest"

    # Shown, not opened: this is a program list entry, not a window appearing by itself.
    $menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Bios.lnk'
    try {
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut($menu)
        $link.TargetPath = Join-Path $dest 'bios.exe'
        $link.WorkingDirectory = $dest
        $link.Description = 'Bios: designing DNA'
        # The icon inside bios.exe, named outright: an entry made by an earlier install, from a
        # bios.exe that had none, is rewritten here to point at it.
        $link.IconLocation = (Join-Path $dest 'bios.exe') + ',0'
        $link.Save()
    } catch {
        Write-Host 'Bios is installed; a Start Menu entry could not be made.'
    }

    # Proof, not an announcement: the installed program answers a question with a known answer.
    $cli = Join-Path $dest 'bios-cli.exe'
    # Windows PowerShell 5.1 strips the double quotes out of an argument on its way to a program
    # that is not PowerShell, so the JSON would arrive as {sequence:ATG...} and be refused.
    # Escaping them is what 5.1 needs and what 7 would pass through literally, so the two differ.
    $json = if ($PSVersionTable.PSVersion.Major -ge 7) {
        '{"sequence":"ATGGTGAGCAAGGGCGAGGAGCTG"}'
    } else {
        '{\"sequence\":\"ATGGTGAGCAAGGGCGAGGAGCTG\"}'
    }
    $said = & $cli run $env:TEMP sequence_stats $json 2>&1 | Out-String
    if ($said -notmatch '64\.7') {
        throw "Bios is installed in $dest but did not answer correctly, so something is wrong:`n$said"
    }
    Write-Host 'Checked: it reports a melting temperature of 64.7 C for a test sequence, which is right.'

    Write-Host ''

    # Connecting the agent is the half of the install that is easy to forget, so it is done here
    # for every agent on this machine rather than printing a line and hoping. Each is pointed at
    # *this* copy, replacing an earlier `bios`: whoever runs this installer means this copy to be
    # the one their agent talks to. Only per-user settings are touched, never a project's shared
    # ones. Everything here is guarded: Bios is installed and working by this point, and nothing
    # here is worth failing over, since the printed line is always the way out.
    $next = @()

    # Runs an agent's own command line. The exit code is read inside the guard: the command may be
    # a shim rather than a program, and under Set-StrictMode reading an exit code that was never
    # set is itself an error.
    function Invoke-Agent($exe, [string[]]$remove, [string[]]$add) {
        try {
            & $exe @remove *> $null
            & $exe @add *> $null
            return ($LASTEXITCODE -eq 0)
        } catch {
            return $false
        }
    }

    $agents = @(
        @{ Name = 'Claude Code'; Exe = 'claude'; Next = 'Claude Code: type /mcp and reconnect "bios".'
           Remove = @('mcp', 'remove', '--scope', 'user', 'bios'); Add = @('mcp', 'add', '--scope', 'user', 'bios', '--', $cli, 'mcp') },
        @{ Name = 'Codex'; Exe = 'codex'; Next = 'Codex: start a new session, or restart the app.'
           Remove = @('mcp', 'remove', 'bios'); Add = @('mcp', 'add', 'bios', '--', $cli, 'mcp') },
        @{ Name = 'Gemini CLI'; Exe = 'gemini'; Next = 'Gemini CLI: start a new session.'
           Remove = @('mcp', 'remove', '--scope', 'user', 'bios'); Add = @('mcp', 'add', '--scope', 'user', 'bios', $cli, 'mcp') },
        # xAI's own command line, which keeps its servers in ~/.grok/config.toml and adds one itself.
        @{ Name = 'Grok Build'; Exe = 'grok'; Next = 'Grok Build: start a new session.'
           Remove = @('mcp', 'remove', 'bios'); Add = @('mcp', 'add', 'bios', '--', $cli, 'mcp') }
    )
    foreach ($agent in $agents) {
        $found = Get-Command -Name $agent.Exe -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $found) { continue }
        if (Invoke-Agent $found.Source $agent.Remove $agent.Add) {
            Write-Host "Connected to $($agent.Name) as `"bios`"."
            $next += $agent.Next
        } else {
            Write-Host "Connecting $($agent.Name) did not work. Run this yourself:"
            $words = foreach ($word in $agent.Add) { if ($word -match ' ') { '"' + $word + '"' } else { $word } }
            Write-Host ('  ' + $agent.Exe + ' ' + ($words -join ' '))
        }
    }

    # Apps with no command line keep their servers in an `mcpServers` JSON file. A file that is not
    # a JSON object is left as it is: it belongs to the app, and a guess could break it. The file
    # as it was is kept beside it. Written as UTF-8 without a byte-order mark, which Windows
    # PowerShell 5.1's own Set-Content would add and a JSON reader may refuse.
    # Under `mcpServers` for most, `context_servers` for Zed, `mcp`.`servers` for opencode, whose
    # entry is of another shape again.
    $entry = [ordered]@{ command = $cli; args = @('mcp') }
    $localEntry = [ordered]@{ type = 'local'; command = @($cli, 'mcp'); enabled = $true }
    function Set-BiosServer($file, [string[]]$keys, $theEntry) {
        try {
            $config = $null
            if (Test-Path -LiteralPath $file) {
                Copy-Item -LiteralPath $file -Destination "$file.before-bios" -Force
                $text = [System.IO.File]::ReadAllText($file)
                if ($text.Trim()) { $config = ConvertFrom-Json -InputObject $text }
            } else {
                New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force | Out-Null
            }
            if ($null -eq $config) { $config = [pscustomobject]@{} }
            if ($config -isnot [System.Management.Automation.PSCustomObject]) { return $false }
            $at = $config
            foreach ($key in $keys) {
                # By name, not `.Properties.Name -contains`: on an object with no properties yet
                # that reads a member of nothing, which Set-StrictMode turns into an error.
                if ($null -eq $at.PSObject.Properties[$key]) {
                    $at | Add-Member -NotePropertyName $key -NotePropertyValue ([pscustomobject]@{})
                }
                if ($at.$key -isnot [System.Management.Automation.PSCustomObject]) { return $false }
                $at = $at.$key
            }
            $at | Add-Member -NotePropertyName bios -NotePropertyValue $theEntry -Force
            $json = ConvertTo-Json -InputObject $config -Depth 32
            [System.IO.File]::WriteAllText($file, $json, (New-Object System.Text.UTF8Encoding $false))
            return $true
        } catch {
            return $false
        }
    }
    $line = '  "bios": ' + (ConvertTo-Json -InputObject $entry -Compress)

    # One app that keeps its servers in a JSON file. The folder says whether it is on this
    # computer: nothing is made for one that is not.
    function Connect-App($name, $folder, $file, [string[]]$keys, $theEntry, $step) {
        if (-not (Test-Path -LiteralPath $folder)) { return $null }
        if (Set-BiosServer (Join-Path $folder $file) $keys $theEntry) {
            Write-Host "Connected to $name as `"bios`"."
            return "${name}: $step"
        }
        Write-Host "Connecting $name did not work: $(Join-Path $folder $file) could not be read. Add this under `"$($keys[-1])`" there:"
        Write-Host ('  "bios": ' + (ConvertTo-Json -InputObject $theEntry -Compress))
        return $null
    }

    # The Claude app keeps its settings in %APPDATA%\Claude, or, installed from the Store, in its
    # package's own copy of that folder. Each one that is there is told.
    $desktops = @(Join-Path $env:APPDATA 'Claude' | Where-Object { Test-Path -LiteralPath $_ })
    $packages = Join-Path $env:LOCALAPPDATA 'Packages'
    if (Test-Path -LiteralPath $packages) {
        $desktops += @(Get-ChildItem -Path $packages -Directory -Filter 'Claude_*' -ErrorAction SilentlyContinue |
            ForEach-Object { Join-Path $_.FullName 'LocalCache\Roaming\Claude' } | Where-Object { Test-Path -LiteralPath $_ })
    }
    $desktopDone = $false
    foreach ($folder in $desktops) {
        $file = Join-Path $folder 'claude_desktop_config.json'
        if (Set-BiosServer $file @('mcpServers') $entry) {
            $desktopDone = $true
        } else {
            Write-Host 'Connecting the Claude app did not work: its settings file could not be read. Add this'
            Write-Host "under `"mcpServers`" in ${file}:"
            Write-Host $line
        }
    }
    if ($desktopDone) {
        Write-Host 'Connected to the Claude app as "bios".'
        $next += 'Claude app: quit it (right-click its icon by the clock, Quit) and open it again.'
    }

    $home_ = $env:USERPROFILE
    $code = Join-Path $env:APPDATA 'Code\User\globalStorage\saoudrizwan.claude-dev\settings'
    $apps = @(
        @{ Name = 'Cursor'; Folder = (Join-Path $home_ '.cursor'); File = 'mcp.json'; Keys = @('mcpServers'); Entry = $entry; Step = 'restart it.' },
        # Windsurf's newer builds keep the same file under another name; whichever folder is there is told.
        @{ Name = 'Windsurf'; Folder = (Join-Path $home_ '.codeium\windsurf'); File = 'mcp_config.json'; Keys = @('mcpServers'); Entry = $entry; Step = 'restart it.' },
        @{ Name = 'Windsurf'; Folder = (Join-Path $home_ '.config\devin'); File = 'mcp_config.json'; Keys = @('mcpServers'); Entry = $entry; Step = 'restart it.' },
        @{ Name = 'Zed'; Folder = (Join-Path $env:APPDATA 'Zed'); File = 'settings.json'; Keys = @('context_servers'); Entry = $entry; Step = 'restart it.' },
        @{ Name = 'Cline'; Folder = $code; File = 'cline_mcp_settings.json'; Keys = @('mcpServers'); Entry = $entry; Step = 'reload VS Code.' },
        @{ Name = 'opencode'; Folder = (Join-Path $env:APPDATA 'opencode'); File = 'opencode.json'; Keys = @('mcp', 'servers'); Entry = $localEntry; Step = 'start a new session.' },
        @{ Name = 'opencode'; Folder = (Join-Path $home_ '.config\opencode'); File = 'opencode.json'; Keys = @('mcp', 'servers'); Entry = $localEntry; Step = 'start a new session.' }
    )
    foreach ($app in $apps) {
        $step = Connect-App $app.Name $app.Folder $app.File $app.Keys $app.Entry $app.Step
        if ($step) { $next += $step }
    }

    # The ChatGPT app reads Codex's own settings, %USERPROFILE%\.codex\config.toml, so a PC with
    # the app and no `codex` command line — which is most of them — is connected by writing that
    # file. TOML, and there is no TOML reader here, so only the two plain cases are written: a
    # file with no [mcp_servers.bios] has one added at its end, and one that has that block has it
    # replaced. Anything less plain (an `mcp_servers = { … }` on one line, a `bios = { … }` key) is
    # left alone with the lines to add printed, because appending to it would make two keys of one
    # name and Codex and the app would refuse the whole file.
    $tomlEntry = "[mcp_servers.bios]`ncommand = " + (ConvertTo-Json -InputObject $cli) + "`nargs = [`"mcp`"]"
    $chatgptHere = @(Join-Path $env:LOCALAPPDATA 'Programs\ChatGPT') +
        @(Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA 'Packages') -Directory -Filter 'OpenAI.ChatGPT*' -ErrorAction SilentlyContinue |
            ForEach-Object { $_.FullName }) | Where-Object { Test-Path -LiteralPath $_ }
    if ($chatgptHere) {
        $codexConfig = Join-Path $home_ '.codex\config.toml'
        $written = $false
        try {
            if (-not (Test-Path -LiteralPath $codexConfig)) {
                New-Item -ItemType Directory -Path (Split-Path -Parent $codexConfig) -Force | Out-Null
                [System.IO.File]::WriteAllText($codexConfig, $tomlEntry + "`n", (New-Object System.Text.UTF8Encoding $false))
                $written = $true
            } else {
                $lines = @([System.IO.File]::ReadAllLines($codexConfig))
                if (-not ($lines | Where-Object { $_ -match '^\s*(mcp_servers\s*=|bios\s*=|\[mcp_servers\.bios\.)' })) {
                    Copy-Item -LiteralPath $codexConfig -Destination "$codexConfig.before-bios" -Force
                    $kept = New-Object System.Collections.ArrayList
                    $ours = $false
                    foreach ($l in $lines) {
                        if ($l -match '^\s*\[') { $ours = ($l -match '^\s*\[mcp_servers\.bios\]\s*$') }
                        if (-not $ours) { $null = $kept.Add($l) }
                    }
                    $out = (($kept -join "`n") + "`n`n" + $tomlEntry + "`n")
                    [System.IO.File]::WriteAllText($codexConfig, $out, (New-Object System.Text.UTF8Encoding $false))
                    $written = $true
                }
            }
        } catch {
            $written = $false
        }
        # Read back before saying it is connected.
        if ($written -and (Select-String -LiteralPath $codexConfig -SimpleMatch -Pattern ('command = ' + (ConvertTo-Json -InputObject $cli)) -Quiet)) {
            Write-Host 'Connected to the ChatGPT app as "bios".'
            $next += 'ChatGPT app: quit it and open it again.'
        } else {
            Write-Host "Connecting the ChatGPT app did not work: $codexConfig is not plain enough to add to safely. Add this yourself:"
            foreach ($l in ($tomlEntry -split "`n")) { Write-Host "  $l" }
        }
    }

    # Goose and Continue keep their servers in YAML, which nothing here rewrites: a person's
    # comments and quoting are their own. The lines to add are printed instead.
    $yaml = @(
        @{ Name = 'Goose'; File = (Join-Path $env:APPDATA 'Block\goose\config\config.yaml'); Step = 'start a new session'
           Lines = @('extensions:', '  bios:', '    type: stdio', ('    cmd: ' + (ConvertTo-Json -InputObject $cli)), '    args: ["mcp"]', '    enabled: true') },
        @{ Name = 'Continue'; File = (Join-Path $home_ '.continue\config.yaml'); Step = 'reload your editor'
           Lines = @('mcpServers:', '  - name: bios', ('    command: ' + (ConvertTo-Json -InputObject $cli)), '    args: ["mcp"]') }
    )
    foreach ($one in $yaml) {
        if (-not (Test-Path -LiteralPath $one.File)) { continue }
        Write-Host "$($one.Name) is on this computer. Add these lines to $($one.File) yourself, then $($one.Step):"
        foreach ($l in $one.Lines) { Write-Host "  $l" }
    }

    Write-Host ''
    if ($next.Count -gt 0) {
        # Every agent loads a new server only when it is reconnected or restarted, and only the
        # person can do that. Until then Bios's tools do not appear, not even to an agent that ran this.
        Write-Host 'One thing left, for the tools to appear:'
        foreach ($step in $next) { Write-Host "  $step" }
    } else {
        Write-Host 'No agent found on this computer to connect. For Claude Code, run:'
        Write-Host "  claude mcp add --scope user bios -- `"$cli`" mcp"
        Write-Host 'Any other agent: add a stdio MCP server named "bios" whose command is'
        Write-Host "  $cli"
        Write-Host 'with the one argument: mcp'
    }
}
finally {
    Remove-Item -Path $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
