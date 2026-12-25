<p align="center">
  <img src="./assets/banner.svg" alt="SpotRust — a Rust-powered Spotify desktop patcher" width="900">
</p>

<p align="center">
  <b>English</b> &nbsp;|&nbsp; <a href="./README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.x-fb923c?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows--macOS--Linux-7dd3fc" alt="Platforms">
  <img src="https://img.shields.io/badge/dependencies-zero-2dd4bf" alt="Zero dependencies">
  <img src="https://img.shields.io/badge/license-MIT-7dd3fc" alt="MIT">
  <img src="https://img.shields.io/badge/SpotX-compatible-2dd4bf" alt="SpotX compatible">
  <a href="https://github.com/ImRutz/SpotRust/releases/latest"><img src="https://img.shields.io/github/v/release/ImRutz/SpotRust?color=fb923c&label=release" alt="Latest release"></a>
  <a href="https://github.com/ImRutz/SpotRust/pkgs/container/spotrust"><img src="https://img.shields.io/badge/ghcr.io-imrutz%2Fspotrust-2496ed?logo=github&logoColor=white" alt="GitHub Packages"></a>
</p>

# SpotRust

**SpotX-style ad-block patcher for the Spotify desktop client — written in Rust.**

SpotRust patches Spotify's `xpui.spa`, `Spotify.exe` and `Spotify.dll` directly on disk to
block ads and unlock premium behaviour, keeps byte-exact backups, and can undo everything
with one command. It works with both the classic single-bundle builds (1.2.63.394) and the
modern split-layout builds (1.2.64+ up to 1.3.14.3042), and can live alongside SpotX.

## Install

### One-liner (Windows, all-in-one)

Paste into PowerShell — installs SpotRust, makes sure a patchable Spotify client is present,
patches it, verifies, and registers the auto-patch task:

```powershell
irm https://github.com/ImRutz/SpotRust/releases/latest/download/install.ps1 | iex
```

Options when run as a file: `-Version <tag>`, `-InstallDir <dir>`, `-NoPath`, `-NoSpotify`,
`-NoPatch`, `-NoAutoPatch`.

### One-click `.bat` launchers (Windows)

| File | What it does |
|------|--------------|
| `Spotrust.bat` | Updates `spotrust.exe` from GHCR, ensures a patchable Spotify client, then runs `patch` (asks y/N) |
| `Spotrust_Auto.bat` | Same, unattended (`patch -y`) |
| `Uninstall.bat` | Restores the original files and removes the backup + auto-patch task |

Spotify setup logic: missing → silently installs pinned 1.2.63.394; modern split-layout →
kept as-is; other classic build → moved to `%APPDATA%\Spotify.spotrust-old`, replaced with
1.2.63.394 and your `Users` + `prefs` copied back. Flags go on the `set "PARAM=..."`
line at the top (`GETSPOTIFY=0` disables the Spotify install step).

### Container package (GHCR)

```powershell
oras pull ghcr.io/imrutz/spotrust:0.3.3 -o spotrust
```

The binary lives in GHCR (`spotrust.exe` layer); the installer and launchers fetch it from
there automatically (no `oras`/Docker needed for them). Release pages only host the installer,
launchers and source archives.
Tags: `0.3.3`, `v0.3.3`, `latest` (older tags available) —
[package page](https://github.com/ImRutz/SpotRust/pkgs/container/spotrust).

### Build from source

Needs Rust 1.85+ (edition 2024). No other toolchain or crate dependencies.

```powershell
cargo build --release        # -> target\release\spotrust.exe
cargo run --release -- patch
```

## Usage

```text
spotrust [--path <Spotify dir>] <command> [options]

  patch      Back up originals, apply patches, inject the helper, verify
  restore    Put the original files back (--remove-backup also deletes backups)
  status     Show patch state and backup info
  verify     Check that the patched client is healthy
  autopatch  Re-patch only when needed; --install/--uninstall the scheduled task; --update
  update     Download and install the newest SpotRust release
  path       Print the resolved Spotify directory
  help       Show help
  version    Print the version
```

```powershell
spotrust patch                          # patch default Spotify install (asks y/N)
spotrust patch -y                       # no confirmation
spotrust patch --hide-podcasts          # also hide podcasts/episodes/audiobooks on Home
spotrust patch --cache-limit 4000 --no-hide-upgrade
spotrust --path "D:\Spotify" patch -y   # non-default install location
```

| Option | Description |
|--------|-------------|
| `-p, --path <dir>` | Spotify install directory (default: `%APPDATA%\Spotify`) |
| `--hide-podcasts` | Hide podcasts, episodes and audiobooks shelves on Home |
| `--no-hide-upgrade` | Keep the "Upgrade to Premium" buttons visible |
| `--cache-limit <MB>` | Storage cache override, 500–20000 (default: 500) |
| `--no-stop` | Do not close a running `Spotify.exe` before patching |
| `-y, --yes` | Do not ask for confirmation |

### Restore, auto-patch, self-update

```powershell
spotrust restore                  # put xpui.spa, Spotify.exe, Spotify.dll, chrome_elf.dll back
spotrust restore --remove-backup  # also delete the .spotrust.bak files

spotrust autopatch                # patch only if unhealthy; waits while Spotify is running
spotrust autopatch --force        # close Spotify and patch now
spotrust autopatch --install      # register scheduled task SpotrustAutoPatch (every 15 min)
spotrust autopatch --install --interval 30
spotrust autopatch --uninstall
spotrust update                   # self-update spotrust.exe from the latest release
```

The scheduled task runs `spotrust autopatch --update`: every 15 minutes it checks whether
Spotify is still healthy and does nothing when it is. It is started through a hidden
`wscript.exe` wrapper so no console window pops up. After a Spotify self-update the next
run refreshes the stale backups from the new stock files and re-applies the patches, then
checks GitHub for a newer SpotRust release at most once a day. Exit codes: `0` success,
`1` runtime error, `2` invalid arguments.

## What it patches

- **JS/CSS in `xpui.spa`** — premium-like product state, home banner and ad slots, sponsored
  playlists, upgrade buttons/menus, Sentry/logging, search/collaboration fixes, plus a small
  injected helper (`spotrust/spotrust.js`, `spotrust/spotrust.css`). Modern split builds have
  their webpack module table folded out of `v8_context_snapshot.bin` back into `xpui.js`
  in memory first, so the classic patch set applies.
- **`Spotify.exe`** (classic builds) — 5 in-place byte patches (`block_update`, `block_slots`,
  `block_slots_2`, `block_slots_3`, `block_gabo`) that disable the ad-slot descriptors, ad
  telemetry endpoint and auto-updater. Only 13 bytes change; file size stays the same.
- **`Spotify.dll`** (modern builds) — 2 `others.binary` patches (`block_update`, `block_gabo`)
  plus 5 semantic x64 patches ported from SpotX: `reset_dll_sign`, `block_slots`,
  `crossfade_music_ads`, `crossfade_setting`, `crossfade_cutoff`. The Authenticode
  certificate-table entry is zeroed on `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`.

Patches are **content-gated, not version-gated**: each one looks for its pattern and is
reported as skipped when the build doesn't contain it, so other Spotify versions keep
working as long as the code around the target still matches.

## Safety

- Originals are backed up beside each file as `<name>.spotrust.bak`; `restore` returns
  byte-identical files. If Spotify self-updates, the next patch refreshes the backups to
  the new build.
- Already SpotX-patched? `Apps\xpui.bak` is used as the clean base when present; otherwise
  SpotRust layers on top and skips already-applied patches.
- Only `Apps\xpui.spa`, `Spotify.exe`, `Spotify.dll` and `chrome_elf.dll` are modified.
  Only `spotrust update` / `autopatch --update` contact GitHub; the only background process
  is the optional `SpotrustAutoPatch` task.

## Development

```powershell
cargo test                               # 28 tests (14 unit + 14 CLI)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/                  Rust sources (patcher, CLI, PE/ZIP readers, DLL layer, self-update)
src/helper/           injected runtime helper (spotrust.js, spotrust.css)
data/patches.json     patch definitions (source of truth)
scripts/              install.ps1 + launcher.ps1 (shared .bat body)
tools/                gen_patches.py -> src/patches_data.rs, make_bats.py -> *.bat
tests/cli.rs          end-to-end tests on a synthetic archive
```

Tested on Spotify 1.2.63.394 (classic: 13 JS groups applied / 3 skipped, 5/5 `Spotify.exe`
patches) and Spotify 1.3.14.3042 (modern: 9 JS groups applied, 2/2 + 5/5 `Spotify.dll`
patches, signatures removed). In both cases `verify` is healthy and `restore` is
byte-identical. JS patterns come from [SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX)
(MIT). Not affiliated with Spotify or SpotX.

## License

MIT — see [LICENSE](LICENSE).
