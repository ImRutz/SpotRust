<p align="center">
  <img src="./assets/banner.svg" alt="Spotrust — a Rust-powered Spotify desktop patcher" width="900">
</p>

<p align="center">
  <b>English</b> &nbsp;|&nbsp; <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# Spotrust

**SpotX-style ad-block patcher for the Spotify desktop client — written in Rust.**

Spotrust patches Spotify's `xpui.spa` bundle, `Spotify.exe` and `Spotify.dll` directly on disk: it adds
ad-block and premium-behaviour patches to the minified JavaScript/CSS, applies in-place binary patches
and SpotX-style semantic DLL patches that stop the ad-slot requests, injects a tiny runtime helper, and
keeps a backup of the originals so you can undo everything with one command. It handles both generations
of the client: the classic single-bundle builds (such as 1.2.63.394) and the modern split-layout builds
(1.2.64+ up to 1.3.14.3042).

It is also built to live alongside **SpotX**: on a SpotX-patched client it rebuilds
from SpotX's clean `Apps\xpui.bak` (falling back to patching on top without
duplicating anything), and Windows users can patch or restore with SpotX-style
one-click `.bat` launchers — `Spotrust.bat`, `Spotrust_Auto.bat`, `Uninstall.bat` —
that always fetch and replace the newest release binary and, on a PC without Spotify, install the known-good Spotify build first.

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.x-fb923c?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows--macOS--Linux-7dd3fc" alt="Platforms">
  <img src="https://img.shields.io/badge/dependencies-zero-2dd4bf" alt="Zero dependencies">
  <img src="https://img.shields.io/badge/license-MIT-7dd3fc" alt="MIT">
  <img src="https://img.shields.io/badge/SpotX-compatible-2dd4bf" alt="SpotX compatible">
  <a href="https://github.com/ImRutz/Spotrust/releases/latest"><img src="https://img.shields.io/github/v/release/ImRutz/Spotrust?color=fb923c&label=release" alt="Latest release"></a>
  <a href="https://github.com/ImRutz/Spotrust/pkgs/container/spotrust"><img src="https://img.shields.io/badge/ghcr.io-imrutz%2Fspotrust-2496ed?logo=github&logoColor=white" alt="GitHub Packages"></a>
</p>

<p align="center">
  <a href="#features">Features</a> &nbsp;•&nbsp;
  <a href="#how-it-works">How it works</a> &nbsp;•&nbsp;
  <a href="#patches">Patches</a> &nbsp;•&nbsp;
  <a href="#requirements">Requirements</a> &nbsp;•&nbsp;
  <a href="#install--build">Install</a> &nbsp;•&nbsp;
  <a href="#usage">Usage</a> &nbsp;•&nbsp;
  <a href="#safety">Safety</a> &nbsp;•&nbsp;
  <a href="#development">Development</a> &nbsp;•&nbsp;
  <a href="#license">License</a>
</p>

---

## Features

- **Ad-free Spotify** — banner ads, home ads and audio ad slots are patched out (JS/CSS rewrite, native binary patches and SpotX-style semantic `Spotify.dll` patches)
- **Native binary patches** — 5 in-place, length-preserving patches on classic `Spotify.exe` builds (2 on `Spotify.dll` for modern builds) disable the ad-slot descriptors, the ad telemetry endpoint and the auto-updater (backed up as `Spotify.exe.spotrust.bak` / `Spotify.dll.spotrust.bak`)
- **Spotify.dll layer (modern builds)** — the five semantic x64 patches from SpotX's newer layer: the signature check is reset, ad slots are blocked, and the music-ads inserter plus the crossfade setting/cutoff are patched; the Authenticode signatures are removed from `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`
- **Modern split-layout support** — on Spotify 1.2.64+ (`xpui-snapshot.js`) the webpack module table is folded out of `v8_context_snapshot.bin` back into `xpui.js` in memory before patching, so the classic patch set applies; the original split archive is restored byte for byte
- **Premium-like state** — product state overrides unlock premium catalogue behaviour
- **Upgrade UI hidden** — "Upgrade to Premium" buttons and menu entries disappear
- **No telemetry / logging** — Sentry reporting and logging endpoints are neutralised
- **Home clean-up (optional)** — `--hide-podcasts` hides podcast, episode and audiobook shelves on Home
- **Cache override** — `--cache-limit <MB>` raises Spotify's offline storage cache limit (500–20000 MB)
- **One-command backup & restore** — `xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`, `Spotify.dll.spotrust.bak` and `chrome_elf.dll.spotrust.bak` are byte-for-byte the original files
- **Verify & status** — checks archive integrity, marker, helper files, `index.html` links, the binary patches and the `Spotify.dll` layer (patches + signatures) after patching
- **Idempotent** — running `patch` again restores the backup first and re-applies cleanly
- **SpotX-friendly** — detects SpotX-patched clients, uses SpotX's clean `Apps\xpui.bak` as the base, and skips patches that are already applied instead of duplicating them
- **One-click `.bat` launchers** — `Spotrust.bat`, `Spotrust_Auto.bat` and `Uninstall.bat` (modelled on SpotX's launchers) fetch the latest `spotrust.exe` from the release, replace the local copy, make sure a patchable Spotify build is installed (the pinned 1.2.63.394 build when Spotify is missing or only an unsupported classic build is present; modern split-layout clients are kept as-is), and run it
- **Auto-patch after Spotify updates** — `spotrust autopatch` re-applies the patches whenever the client changed (and skips while Spotify is running); `spotrust autopatch --install` registers the Windows scheduled task `SpotrustAutoPatch` (every 15 min, plus a daily self-update check). The installer registers it automatically
- **Self-update** — `spotrust update` downloads the newest GitHub release and swaps `spotrust.exe` in place
- **Safe failure** — a failed first patch rolls back: the backup is removed and `xpui.spa` is left untouched

## How it works

Spotify ships its UI as a ZIP archive (`xpui.spa`) containing `xpui.js`, `xpui.css`,
`index.html` and hundreds of route chunks. Spotrust:

1. Locates the Spotify install (`%APPDATA%\Spotify` by default, or `--path <dir>`).
2. Reads `Apps\xpui.spa` and saves a backup as `Apps\xpui.spa.spotrust.bak` (only once, never overwritten by a patched file).
3. On modern split-layout builds, folds the webpack module table from `v8_context_snapshot.bin` (UTF-16LE) in front of `xpui-snapshot.js` to build an in-memory `xpui.js`, renames `xpui-snapshot.css` to `xpui.css` and rewrites the `index.html` references.
4. Applies regex patches to the decompressed `xpui.js` / `xpui.css` files (patterns are embedded from `data/patches.json` at build time).
5. Injects `spotrust/spotrust.js` and `spotrust/spotrust.css` into the archive and adds their `<link>`/`<script>` tags to `index.html`.
6. Writes the archive atomically (temporary file + rename).
7. Applies the `others.binary` patches in place: all five to classic `Spotify.exe` builds, or the version-valid subset (`block_update`, `block_gabo`) to `Spotify.dll` when the build ships one (the original is saved once as `<file>.spotrust.bak`).
8. On builds with an x64 `Spotify.dll`, applies the semantic DLL patches, zeroes the certificate-table entry of `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`, then verifies archive, binaries and DLL layer together.

The injected `spotrust/spotrust.js` helper is what runs at runtime: it hides ad slots
on `/`, removes premium upsell dialogs, and (with `--hide-podcasts`) hides podcast,
episode and audiobook shelves on the Home view.

## Patches

| Group | What it changes |
|-------|-----------------|
| `free.fullscreen` | Makes Spotify treat `"free"` accounts as `"premium"` in the account-type check |
| `free.emptyblock` | Stops the client from enabling the ad banner block (`adsEnabled`) |
| `free.playlistsponsor` | Removes sponsored-playlist placements (`allSponsorships`) in `xpui-routes-playlist.js` and `playlist-leavebehinds.js` |
| `VariousJs.banner_home` | Forces the premium state reducer to `true` (no home banner ad) |
| `VariousJs.sentry` | Disables Sentry error reporting |
| `VariousJs.disablelog` | Stops pending log messages from being sent |
| `VariousJs.upgradeButton` | Hides the upgrade button (min-width media query raised out of range) |
| `VariousJs.upgradeMenu` | Makes the upgrade menu component render nothing |
| `VariousJs.mock` | Redirects `/mock/list` endpoints to `/localhost/list` |
| `VariousJs.hideEmptyYourEpisodes` | Shows empty "Your Episodes" shelves |
| `VariousJs.GenreHubHashFix` | Makes genre-hub hash requests ignore the search query |
| `others.collaboration` | Hides the "Invite collaborators" permission |
| `others.searchFixes` | Fixes a crash when a search type has no result mapping |
| `VariousJs.product_state` | Overrides the product state to a premium configuration |
| `others.ForcedExp` | Forced experiment values (remote config overrides) |
| `xpui.css` additions | Hides subfeeds / carousel arrows and fixes the scrollbar offset |

### Binary patches on `Spotify.exe` / `Spotify.dll`

Audio ads are not only a UI concern: the client binaries carry the ad-slot
descriptors that request them. Spotrust rewrites these in place, keeping the file size
identical (only 13 bytes change on the classic 1.2.63.394 `Spotify.exe`) so the PE image
stays valid. Classic builds get all five in `Spotify.exe`; modern builds (Spotify 1.2.70+,
which ship `Spotify.dll`) get `block_update` and `block_gabo` in `Spotify.dll`, matching
SpotX's version ranges (the `slots`/`payload` rewrites were retired after 1.2.93 where the
semantic DLL patches below take over):

| Patch | What it changes |
|-------|-----------------|
| `others.binary.block_update` | Rewrites the updater endpoint `desktop-update/v2/update` to `desktop-update/v7/update`, so auto-update no longer pulls the split-layout build |
| `others.binary.block_slots` | Rewrites the ad-slot descriptor `slots` (before `override_url` / `queued_ads`) to `slot}`, so the ad slot is never requested |
| `others.binary.block_slots_2` | Same rewrite for the `slots...state` descriptor |
| `others.binary.block_slots_3` | Rewrites the ad-fetch descriptor `?payload=` to `}payload=` |
| `others.binary.block_gabo` | Redirects the ad telemetry endpoint `gabo-receiver-service` to `dodo-receiver-service` (all occurrences) |

Every binary patch is checked the same way as the JS ones: if the pattern is absent
in that executable it is reported as skipped, and if the target bytes are already
there it is reported as already applied. A binary patch that would change the file
size is rejected instead of writing a corrupt executable.

### Semantic patches on `Spotify.dll` (modern builds)

Spotify 1.2.64+ blocks audio ads in native code, so SpotX added a second binary layer that
edits x64 instructions inside `Spotify.dll`. Spotrust ports that layer: sites are located
by PE section scanning plus masked byte patterns and setting-string references (no
hard-coded file offsets), so the same five patches are found on every supported build, and
every edit is length-preserving.

| Patch | What it changes |
|-------|-----------------|
| `reset_dll_sign` | Zeroes the PE certificate-table entry of `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`, disabling the Authenticode signature check (SpotX `Reset-Dll-Sign` + `Remove-Signature-FromFiles`) |
| `block_slots` | Patches the block-slots mapper in `Spotify.dll` so ad slots stay blocked (SpotX `Set-BlockSlotsBinaryPatch`) |
| `crossfade_music_ads` | Patches the music-ads inserter call site (SpotX `Find-MusicAdsInserterPatchLocation`) |
| `crossfade_setting` | Patches the crossfade playback-setting accessor pair (SpotX `Set-CrossfadeEnabledBinaryPatch`) |
| `crossfade_cutoff` | Patches the crossfade cutoff setting check |

On Spotify 1.3.14.3042 the five sites locate at file offsets `0xE6FA8`, `0x11FC0A9`,
`0x197B200`, `0xAA32FF` and `0xC44376` — the same offsets SpotX's own locators report.
Backups are `Spotify.dll.spotrust.bak` and `chrome_elf.dll.spotrust.bak`; `Spotify.exe`
shares `Spotify.exe.spotrust.bak` with the exe layer. `status` and `verify` report
`dll patches` and `dll signatures`, and `verify` fails if any DLL patch or signature
removal is missing.

Patches are **version-gated by content, not by version number**: each patch looks for
a literal substring in the bundle first and is skipped (and reported as skipped) when
that build doesn't contain it, so newer/older Spotify versions keep working as long as
the code around the target still matches.

## Requirements

- Windows, macOS or Linux with the Spotify desktop client installed
- For building from source: Rust 1.85+ (edition 2024) and Cargo — no other toolchain needed

## Install / build

### Quick install (all-in-one, Windows)

Paste this into PowerShell — no Rust toolchain needed. It installs Spotrust, makes sure a patchable
Spotify desktop client is installed, patches it and verifies the result:

```powershell
irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex
```

What the script does:

1. downloads `spotrust.exe` from the [latest release](https://github.com/ImRutz/Spotrust/releases/latest) and checks that it runs,
2. installs it to `%LOCALAPPDATA%\Programs\Spotrust` and adds that folder to your user `PATH` (open a new terminal afterwards),
3. makes sure a patchable Spotify client is installed: missing → downloads and silently installs Spotify 1.2.63.394; a modern split-layout client (1.2.64+) → kept as-is; another classic build → moved aside to `%APPDATA%\Spotify.spotrust-old`, replaced with 1.2.63.394 and your `Users` + `prefs` copied back,
4. runs `spotrust patch -y` and verifies the archive, `Spotify.exe` and `Spotify.dll`.

Installer options when run as a file:

```powershell
.\install.ps1 -Version v0.3.0 -InstallDir "D:\Tools\Spotrust" -NoPath
.\install.ps1 -NoSpotify      # install the CLI only, do not touch Spotify
.\install.ps1 -NoPatch        # install/keep Spotify but do not patch it
```

**Manual download:** grab `spotrust.exe` (or the `.zip`) from the
[releases page](https://github.com/ImRutz/Spotrust/releases/latest) and put it anywhere on your `PATH`.

### One-click `.bat` launchers (Windows)

Prefer a double-click over typing commands? Grab a `.bat` from the repo root (or from the
[latest release](https://github.com/ImRutz/Spotrust/releases/latest)) and run it - nothing to compile, nothing to install:

| File | What it does |
|------|--------------|
| `Spotrust.bat` | Downloads the newest `spotrust.exe` into `%LOCALAPPDATA%\Programs\Spotrust` (replacing any older copy), makes sure a patchable Spotify client is installed (pinned 1.2.63.394 when missing or an unsupported classic build; modern split-layout clients kept), then runs `spotrust patch` (asks y/N). |
| `Spotrust_Auto.bat` | Same, unattended: ensures a patchable Spotify client is installed, then runs `spotrust patch -y`. |
| `Uninstall.bat` | Refreshes the binary the same way, then runs `spotrust restore --remove-backup` to bring the original `xpui.spa` and `Spotify.exe` back. |

Each launcher always fetches `releases/latest/download/spotrust.exe`, so the local exe is updated automatically
on every run. Flags live on the `set "PARAM=..."` line at the top of the file, for example
`set "PARAM=--hide-podcasts --cache-limit 4000"`. The window stays open (`pause`) so you can read the result.

`Spotrust.bat` and `Spotrust_Auto.bat` also keep the Spotify client on the pinned build:

- **Spotify missing** (`%APPDATA%\Spotify\Apps\xpui.spa` absent): they download and silently install **Spotify 1.2.63.394** - the newest
  single-bundle build (`xpui.js`) whose patterns are known to match every bundled patch - from the LoaderSpot/SpotX installer mirror
  (falling back to the official `SpotifySetup.exe`), wait for the client to appear, then continue with the patch.
- **A modern split-layout build is installed** (1.2.64+ with `xpui-snapshot.js`, for example 1.3.14.3042): the launcher keeps
  it untouched (the split archive, or its `xpui.spa.spotrust.bak` backup once Spotrust has folded it) and goes straight to patching.
- **A different classic build is installed** (an older single-bundle build other than 1.2.63.394): the
  launcher closes Spotify, moves `%APPDATA%\Spotify` aside to `%APPDATA%\Spotify.spotrust-old`, installs 1.2.63.394 and
  copies your `Users` folder and `prefs` back, so your login survives. Mixing files from two builds is what makes a
  patched Spotify crash, so the old folder is moved away instead of being overwritten in place.
- **Spotify 1.2.63.394 is already installed**: nothing is downloaded; the launcher goes straight to patching.

The switch is the `set "GETSPOTIFY=1"` line at the top of the file; set it to `0` to turn the auto-install off.
The PowerShell body shared by the three launchers lives in `scripts/launcher.ps1`; `tools/make_bats.py` embeds it in
each `.bat` as base64, so every launcher is still one standalone file.


### Container package (GitHub Packages)

The same release payload (`spotrust.exe`, `install.ps1`, the three `.bat` launchers, both READMEs, `LICENSE`) is also published as a public
OCI package on GitHub Container Registry:

```powershell
oras pull ghcr.io/imrutz/spotrust:0.3.0 -o spotrust
```

Tags: `0.3.0`, `0.2.1`, `0.2.0`, `0.1.5`, `0.1.4`, `0.1.3`, `0.1.2`, `0.1.1`, `0.1.0`, `v0.3.0`, `v0.2.1`, `v0.2.0`, `latest` — package page:
[ghcr.io/imrutz/spotrust](https://github.com/ImRutz/Spotrust/pkgs/container/spotrust).

### Build from source

```powershell
# build a release binary
cargo build --release

# the binary lands at target\release\spotrust.exe
# optionally copy it somewhere on your PATH, e.g.
copy target\release\spotrust.exe "$env:USERPROFILE\bin\spotrust.exe"
```

Run from source without installing:

```powershell
cargo run --release -- patch
```

## Usage

```text
spotrust [--path <Spotify dir>] <command> [options]

Commands:
  patch     Back up xpui.spa, apply patches, inject the helper, verify
  restore   Restore the original xpui.spa from the backup
  status    Show patch state, backup info and archive entries
  verify    Check that a patched archive is well-formed
  autopatch Self-heal: patch only when unhealthy; --install/--uninstall the scheduled task; --update
  update    Download and install the newest Spotrust release
  path      Print the Spotify directory that would be used
  help      Show help
  version   Print the version
```

### Patch

```powershell
# patch the default Spotify install (asks for confirmation)
spotrust patch

# skip the confirmation prompt
spotrust patch -y

# also hide podcast/episode/audiobook shelves on Home
spotrust patch --hide-podcasts

# raise the offline cache limit to 4 GB and keep the upgrade buttons
spotrust patch --cache-limit 4000 --no-hide-upgrade

# non-default install location
spotrust --path "D:\Spotify" patch -y

# make a new patched copy without restoring the backup while re-patching
# (always restores the pristine backup first, then applies the patches again)
spotrust patch -y
```

Options:

| Option | Description |
|--------|-------------|
| `-p, --path <dir>` | Spotify install directory (default: `%APPDATA%\Spotify`) |
| `--hide-podcasts` | Hide podcasts, episodes and audiobooks shelves on Home |
| `--no-hide-upgrade` | Keep the "Upgrade to Premium" buttons visible |
| `--cache-limit <MB>` | Storage cache override, 500–20000 (default: 500) |
| `--no-stop` | Do not close a running `Spotify.exe` before patching |
| `-y, --yes` | Do not ask for confirmation |

A running Spotify is closed before patching so the archive isn't locked; start it
again after the command finishes.

### Restore

```powershell
spotrust restore                 # put the original xpui.spa, Spotify.exe, Spotify.dll and chrome_elf.dll back (backups kept)
spotrust restore --remove-backup # also delete the backup afterwards
```

### Auto-patch and self-update

```powershell
spotrust autopatch              # patch only if the client is not healthy; skips while Spotify is running
spotrust autopatch --force      # same, but close Spotify and patch now
spotrust autopatch --install    # register scheduled task SpotrustAutoPatch (every 15 min)
spotrust autopatch --install --interval 30
spotrust autopatch --uninstall  # remove the scheduled task
spotrust update                 # self-update spotrust.exe from the latest GitHub release
```

The scheduled task runs `spotrust autopatch --update`: every 15 minutes it checks whether
Spotify is still patched and healthy, and does nothing when it is. When Spotify auto-updates
itself (replacing `xpui.spa`, `Spotify.exe` and `Spotify.dll`), the old `.spotrust.bak` files
belong to the previous build, so the next run refreshes them from the new stock files before
re-applying the patches. While Spotify is running the task waits for a later run instead of
closing it. `--update` checks GitHub for a newer Spotrust release at most once a day and
self-updates in place. `Uninstall.bat` / `spotrust restore` removes the task.

### Inspect

```powershell
spotrust status   # patched / not patched, backup sizes, helper state, exe patch state
spotrust verify   # archive readable, marker, helper files, index.html links, css rules, exe patches
spotrust path     # print the resolved Spotify directory
```

Exit codes: `0` success, `1` runtime error (Spotify not found, patch failed, nothing
to restore), `2` invalid CLI arguments.

## Safety

- The backup is created from the pristine `xpui.spa` (and `Spotify.exe`, `Spotify.dll`, `chrome_elf.dll`) and kept while that build is installed; `patch` always restores it before applying patches again. After a Spotify self-update replaces the client with new stock files, the next patch refreshes the backups to the new build instead of keeping the previous version's files.
- `restore` puts the exact original bytes back (verified by tests).
- If Spotify updates and replaces `xpui.spa`, `status` shows `not patched (backup ready)` — run `spotrust patch` again after updating, or let the `SpotrustAutoPatch` task do it automatically.
- Only `Apps\xpui.spa`, `Spotify.exe`, `Spotify.dll` and `chrome_elf.dll` are modified; their backups live right next to them (`Apps\xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`, `Spotify.dll.spotrust.bak`, `chrome_elf.dll.spotrust.bak`). Only `spotrust update` / `autopatch --update` contact GitHub (for self-update); the only background process is the optional `SpotrustAutoPatch` scheduled task.
- Already patched with [SpotX](https://github.com/SpotX-Official/SpotX)? SpotX keeps the untouched client as `Apps\xpui.bak`. When `spotrust status` sees a SpotX-patched `xpui.spa` next to a clean `xpui.bak`, `spotrust patch` uses that original archive as the base (and backs it up as `xpui.spa.spotrust.bak`) instead of layering on top of SpotX's edits, so the result is a clean Spotrust patch. Without a clean `xpui.bak`, Spotrust falls back to patching on top and reports patches already present instead of duplicating them.

## Development

```powershell
cargo test                               # 28 tests (14 unit + 14 CLI integration)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/
  main.rs          CLI: argument parsing, confirm prompt, commands
  lib.rs           high-level patch / restore / status / verify API
  patch.rs         patch engine, CSS/HTML injection, helper config
  split.rs         split-layout bootstrap: module table from v8_context_snapshot.bin -> xpui.js
  binpatch.rs      others.binary patches for Spotify.exe / Spotify.dll
  dllpatch.rs      semantic Spotify.dll patches + Authenticode signature removal
  pe.rs            minimal PE reader (sections, RVA mapping) + byte scanners
  rewriter.rs      regex replacement with $1/$&/$$ templates
  backup.rs        backup state detection, atomic write, restore
  paths.rs         Spotify directory resolution and validation
  zipfile.rs       minimal ZIP reader/writer (stored + deflate entries)
  patches_data.rs  generated: embedded patterns from data/patches.json + CSS additions
  sample.rs        synthetic xpui.spa fixture used by the tests
  helper/          helper runtime: spotrust.js, spotrust.css
data/patches.json  patch definitions (source of truth for patterns)
scripts/launcher.ps1  PowerShell body shared by the three .bat launchers
tools/gen_patches.py  regenerates src/patches_data.rs from data/patches.json
tools/make_bats.py    embeds scripts/launcher.ps1 into Spotrust.bat / Spotrust_Auto.bat / Uninstall.bat
tests/cli.rs       end-to-end tests against the installed binary and a synthetic archive
examples/dllprobe.rs  dev probe: locate/apply/inspect/restore the DLL layer on one folder
```

The JavaScript patterns in `data/patches.json` come from
[SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX) (MIT); Spotrust
re-implements the patcher itself in Rust and keeps the same patch semantics.
Not affiliated with Spotify or SpotX.

Tested against Spotify 1.2.63.394 on Windows (classic single-bundle build): 13 patch groups
applied (including both sponsored-playlist patches on `xpui-routes-playlist.js` and
`playlist-leavebehinds.js`), 3 version-gated groups skipped, 5/5 `others.binary` patches on
`Spotify.exe`, patched `xpui.js` and the two playlist chunks parse with `node --check`,
`verify` reports healthy, `restore` returns every file byte-identical.

Tested against Spotify 1.3.14.3042 on Windows (modern split-layout build): the module table
is folded out of `v8_context_snapshot.bin` into an 8.9 MB `xpui.js`, 9 JS groups are applied
(7 content-gated groups are absent on this build, e.g. `free.playlistsponsor` which SpotX
retired after 1.2.77), the combined `xpui.js` parses with `node --check`, `Spotify.dll`
gets 2/2 `others.binary` patches + 5/5 semantic DLL patches, signatures are removed from
`Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`, `verify` reports healthy, and `restore`
brings `xpui.spa`, `Spotify.exe`, `Spotify.dll` and `chrome_elf.dll` back byte-identical.

## License

MIT — see [LICENSE](LICENSE).
