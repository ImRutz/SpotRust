#!/usr/bin/env python3
"""Generate the SpotRust .bat launchers (Spotrust.bat, Spotrust_Auto.bat, Uninstall.bat).

The PowerShell body lives in scripts/launcher.ps1. It is embedded at the end of
every .bat as base64 (UTF-8) after a marker line, and the .bat's PowerShell
loader reads the .bat back, decodes and runs it. Each launcher stays a single
standalone file (it still only downloads spotrust.exe from GHCR at run time).

Run from the repository root:  python tools/make_bats.py
"""
from __future__ import annotations

import base64
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PS1 = ROOT / "scripts" / "launcher.ps1"
MARKER = "#__SPOTRUST_PS1__"

LOADER = (
    "\"%SYSTEMROOT%\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" "
    "-NoProfile -ExecutionPolicy Bypass -Command "
    "\"$m='" + MARKER + "'; $t=Get-Content -LiteralPath '%~f0' -Raw; "
    "$i=$t.LastIndexOf($m); $b=$t.Substring($i+$m.Length) -replace '\\s',''; "
    "$s=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($b)); "
    "& ([ScriptBlock]::Create($s))\""
)

TEMPLATE = """@echo off
setlocal

:: SpotRust - a Rust-powered Spotify patcher (modelled after SpotX's .bat launchers).
:: {description}
::
:: Flags passed to "spotrust patch"; separate multiple flags with a space:
::   --hide-podcasts    hide podcast / episode / audiobook shelves on Home
::   --no-hide-upgrade  keep the "Upgrade to Premium" buttons
::   --cache-limit 4000 raise the offline cache limit in MB (500-20000)
::   --no-stop          do not close a running Spotify.exe before patching
::   -y                 skip the confirmation prompt
set "PARAM={param}"
set "CMD={cmd}"
:: 1 = make sure the known-good Spotify 1.2.63.394 client is installed first:
::     installs it when missing, and cleanly reinstalls it (keeping login data)
::     when a different Spotify build the patches do not match is installed.
set "GETSPOTIFY={getspotify}"

:: Always fetch the newest binary from GHCR and replace the installed copy.
:: REF = GHCR tag (latest / 0.3.3 / ...); URL is an optional direct-download override.
set "REF=latest"
set "URL="
set "DIR=%LOCALAPPDATA%\\Programs\\Spotrust"
set "EXE=%DIR%\\spotrust.exe"

echo.
echo   SpotRust - fetching the latest binary...
:: The PowerShell body is scripts/launcher.ps1, stored as base64 after the
:: "{marker}" line at the end of this file. Edit scripts/launcher.ps1 and run
:: "python tools/make_bats.py" to regenerate the .bat files.
{loader}
set "CODE=%ERRORLEVEL%"

if not "%CODE%"=="0" (
    echo.
    echo   SpotRust exited with code %CODE%. Read the messages above for the reason.
)
echo.
pause
exit /b %CODE%

{marker}
{payload}
"""

LAUNCHERS = [
    {
        "file": "Spotrust.bat",
        "description": "Double-click launcher: installs Spotify if missing, backs up xpui.spa, patches Spotify, verifies the result.",
        "param": "",
        "cmd": "patch",
        "getspotify": "1",
    },
    {
        "file": "Spotrust_Auto.bat",
        "description": "Unattended launcher: installs Spotify if missing, then patches without asking for confirmation.",
        "param": "-y",
        "cmd": "patch",
        "getspotify": "1",
    },
    {
        "file": "Uninstall.bat",
        "description": "Restores the original xpui.spa and Spotify.exe from the SpotRust backups and removes the backups.",
        "param": "--remove-backup",
        "cmd": "restore",
        "getspotify": "0",
    },
]


def main() -> None:
    script = PS1.read_text(encoding="utf-8").replace("\r\n", "\n")
    encoded = base64.b64encode(script.encode("utf-8")).decode("ascii")
    payload = "\r\n".join(textwrap.wrap(encoded, 100))
    for item in LAUNCHERS:
        bat = TEMPLATE.format(
            marker=MARKER, payload=payload, loader=LOADER, **item
        )
        bat = bat.replace("\r\n", "\n").replace("\n", "\r\n")
        out = ROOT / item["file"]
        out.write_bytes(bat.encode("ascii"))
        print(f"wrote {out.name} ({len(bat)} bytes, payload {len(encoded)} chars)")


if __name__ == "__main__":
    main()
