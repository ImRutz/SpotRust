<p align="center">
  <img src="./assets/banner.svg" alt="Spotrust — a Rust-powered Spotify desktop patcher" width="900">
</p>

<p align="center">
  <b>English</b> &nbsp;|&nbsp; <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# Spotrust

**SpotX-style ad-block patcher for the Spotify desktop client — written in Rust.**

Spotrust patches Spotify's `xpui.spa` bundle directly on disk: it adds ad-block and
premium-behaviour patches to the minified JavaScript/CSS, injects a tiny runtime
helper, and keeps a backup of the original so you can undo everything with one
command.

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

- **Ad-free Spotify** — banner ads, home ads and audio ad slots are patched out (JS/CSS rewrite plus native binary patches on `Spotify.exe`)
- **Native binary patches** — 5 in-place, length-preserving patches on `Spotify.exe` disable the ad-slot descriptors, the ad telemetry endpoint and the auto-updater (backed up as `Spotify.exe.spotrust.bak`)
- **Premium-like state** — product state overrides unlock premium catalogue behaviour
- **Upgrade UI hidden** — "Upgrade to Premium" buttons and menu entries disappear
- **No telemetry / logging** — Sentry reporting and logging endpoints are neutralised
- **Home clean-up (optional)** — `--hide-podcasts` hides podcast, episode and audiobook shelves on Home
- **Cache override** — `--cache-limit <MB>` raises Spotify's offline storage cache limit (500–20000 MB)
- **One-command backup & restore** — `xpui.spa.spotrust.bak` and `Spotify.exe.spotrust.bak` are byte-for-byte the original files
- **Verify & status** — checks archive integrity, marker, helper files, `index.html` links and the `Spotify.exe` binary patches after patching
- **Idempotent** — running `patch` again restores the backup first and re-applies cleanly
- **SpotX-friendly** — detects SpotX-patched clients, uses SpotX's clean `Apps\xpui.bak` as the base, and skips patches that are already applied instead of duplicating them
- **One-click `.bat` launchers** — `Spotrust.bat`, `Spotrust_Auto.bat` and `Uninstall.bat` (modelled on SpotX's launchers) fetch the latest `spotrust.exe` from the release, replace the local copy, install Spotify first if the client is missing, and run it
- **Safe failure** — a failed first patch rolls back: the backup is removed and `xpui.spa` is left untouched

## How it works

Spotify ships its UI as a ZIP archive (`xpui.spa`) containing `xpui.js`, `xpui.css`,
`index.html` and hundreds of route chunks. Spotrust:

1. Locates the Spotify install (`%APPDATA%\Spotify` by default, or `--path <dir>`).
2. Reads `Apps\xpui.spa` and saves a backup as `Apps\xpui.spa.spotrust.bak` (only once, never overwritten by a patched file).
3. Applies regex patches to the decompressed `xpui.js` / `xpui.css` files (patterns are embedded from `data/patches.json` at build time).
4. Injects `spotrust/spotrust.js` and `spotrust/spotrust.css` into the archive and adds their `<link>`/`<script>` tags to `index.html`.
5. Writes the archive atomically (temporary file + rename) and verifies the result.
6. Applies the length-preserving binary patches to `Spotify.exe` in place (the original is saved once as `Spotify.exe.spotrust.bak`), then verifies archive and executable together.
6. Applies the length-preserving binary patches to `Spotify.exe` in place (the original is saved once as `Spotify.exe.spotrust.bak`), then verifies archive and executable together.
6. Applies the length-preserving binary patches to `Spotify.exe` in place (the original is saved once as `Spotify.exe.spotrust.bak`), then verifies archive and executable together.
6. Applies the length-preserving binary patches to `Spotify.exe` in place (the original is saved once as `Spotify.exe.spotrust.bak`), then verifies archive and executable together.

The injected `spotrust/spotrust.js` helper is what runs at runtime: it hides ad slots
on `/`, removes premium upsell dialogs, and (with `--hide-podcasts`) hides podcast,
episode and audiobook shelves on the Home view.

## Patches

| Group | What it changes |
|-------|-----------------|
| `free.fullscreen` | Makes Spotify treat `"free"` accounts as `"premium"` in the account-type check |
| `free.emptyblock` | Stops the client from enabling the ad banner block (`adsEnabled`) |
| `free.playlistsponsor` | Disables playlist sponsorship payloads |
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

### Binary patches on `Spotify.exe`

Audio ads are not only a UI concern: the executable itself carries the ad-slot
descriptors that request them. Spotrust rewrites these in place, keeping the file size
identical (only 13 bytes change on the 1.2.63.394 build) so the PE image stays valid:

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

### Binary patches on `Spotify.exe`

Audio ads are not only a UI concern: the executable itself carries the ad-slot
descriptors that request them. Spotrust rewrites these in place, keeping the file size
identical (only 13 bytes change on the 1.2.63.394 build) so the PE image stays valid:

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

### Binary patches on `Spotify.exe`

Audio ads are not only a UI concern: the executable itself carries the ad-slot
descriptors that request them. Spotrust rewrites these in place, keeping the file size
identical (only 13 bytes change on the 1.2.63.394 build) so the PE image stays valid:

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

### Binary patches on `Spotify.exe`

Audio ads are not only a UI concern: the executable itself carries the ad-slot
descriptors that request them. Spotrust rewrites these in place, keeping the file size
identical (only 13 bytes change on the 1.2.63.394 build) so the PE image stays valid:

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

Patches are **version-gated by content, not by version number**: each patch looks for
a literal substring in the bundle first and is skipped (and reported as skipped) when
that build doesn't contain it, so newer/older Spotify versions keep working as long as
the code around the target still matches.

## Requirements

- Windows, macOS or Linux with the Spotify desktop client installed
- For building from source: Rust 1.85+ (edition 2024) and Cargo — no other toolchain needed

## Install / build

### Quick install (prebuilt binary, Windows)

Paste this into PowerShell — no Rust toolchain needed:

```powershell
irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex
```

The script downloads `spotrust.exe` from the [latest release](https://github.com/ImRutz/Spotrust/releases/latest),
checks that it runs, installs it to `%LOCALAPPDATA%\Programs\Spotrust`, and adds that folder to your
user `PATH` (open a new terminal afterwards). Installer options when run as a file:

```powershell
.\install.ps1 -Version v0.1.4 -InstallDir "D:\Tools\Spotrust" -NoPath
```

**Manual download:** grab `spotrust.exe` (or the `.zip`) from the
[releases page](https://github.com/ImRutz/Spotrust/releases/latest) and put it anywhere on your `PATH`.

### One-click `.bat` launchers (Windows)

Prefer a double-click over typing commands? Grab a `.bat` from the repo root (or from the
[latest release](https://github.com/ImRutz/Spotrust/releases/latest)) and run it - nothing to compile, nothing to install:

| File | What it does |
|------|--------------|
| `Spotrust.bat` | Downloads the newest `spotrust.exe` into `%LOCALAPPDATA%\Programs\Spotrust` (replacing any older copy), installs Spotify if it is missing, then runs `spotrust patch` (asks y/N). |
| `Spotrust_Auto.bat` | Same, unattended: installs Spotify if missing, then runs `spotrust patch -y`. |
| `Uninstall.bat` | Refreshes the binary the same way, then runs `spotrust restore --remove-backup` to bring the original `xpui.spa` back. |

Each launcher always fetches `releases/latest/download/spotrust.exe`, so the local exe is updated automatically
on every run. Flags live on the `set "PARAM=..."` line at the top of the file, for example
`set "PARAM=--hide-podcasts --cache-limit 4000"`. The window stays open (`pause`) so you can read the result.

`Spotrust.bat` and `Spotrust_Auto.bat` also cover a PC that does not have Spotify yet: when
`%APPDATA%\Spotify\Apps\xpui.spa` is missing they download and silently install **Spotify 1.2.63.394** - the newest
single-bundle build (`xpui.js`) the bundled patch definitions match - from the LoaderSpot/SpotX installer mirror
(falling back to the official `SpotifySetup.exe`), wait for the client to appear, then continue with the patch.
Nothing is downloaded when Spotify is already installed. The switch is the `set "GETSPOTIFY=1"` line at the top
of the file; set it to `0` to turn the auto-install off.


### Container package (GitHub Packages)

The same release payload (`spotrust.exe`, `install.ps1`, both READMEs, `LICENSE`) is also published as a public
OCI package on GitHub Container Registry:

```powershell
oras pull ghcr.io/imrutz/spotrust:0.1.4 -o spotrust
```

Tags: `0.1.4`, `0.1.3`, `0.1.2`, `0.1.1`, `0.1.0`, `v0.1.4`, `latest` — package page:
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
spotrust restore                 # put the original xpui.spa and Spotify.exe back (backups kept)
spotrust restore --remove-backup # also delete the backup afterwards
```

### Inspect

```powershell
spotrust status   # patched / not patched, backup sizes, helper state, exe patch state
spotrust verify   # archive readable, marker, helper files, index.html links, css rules, exe patches
spotrust path     # print the resolved Spotify directory
```

Exit codes: `0` success, `1` runtime error (Spotify not found, patch failed, nothing
to restore), `2` invalid CLI arguments.

## Safety

- The backup is created once, from the pristine `xpui.spa` (and `Spotify.exe`), and is never overwritten while it exists; `patch` always restores it before applying patches again.
- `restore` puts the exact original bytes back (verified by tests).
- If Spotify updates and replaces `xpui.spa`, `status` shows `not patched (backup ready)` — run `spotrust patch` again after updating.
- Only `Apps\xpui.spa` and `Spotify.exe` are modified; their backups live right next to them (`Apps\xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`). No settings, network calls or background processes.
- Already patched with [SpotX](https://github.com/SpotX-Official/SpotX)? SpotX keeps the untouched client as `Apps\xpui.bak`. When `spotrust status` sees a SpotX-patched `xpui.spa` next to a clean `xpui.bak`, `spotrust patch` uses that original archive as the base (and backs it up as `xpui.spa.spotrust.bak`) instead of layering on top of SpotX's edits, so the result is a clean Spotrust patch. Without a clean `xpui.bak`, Spotrust falls back to patching on top and reports patches already present instead of duplicating them.

## Development

```powershell
cargo test                               # 19 tests (7 unit + 12 CLI integration)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/
  main.rs          CLI: argument parsing, confirm prompt, commands
  lib.rs           high-level patch / restore / status / verify API
  patch.rs         patch engine, CSS/HTML injection, helper config
  rewriter.rs      regex replacement with $1/$&/$$ templates
  backup.rs        backup state detection, atomic write, restore
  paths.rs         Spotify directory resolution and validation
  zipfile.rs       minimal ZIP reader/writer (stored + deflate entries)
  patches_data.rs  generated: embedded patterns from data/patches.json + CSS additions
  sample.rs        synthetic xpui.spa fixture used by the tests
  helper/          helper runtime: spotrust.js, spotrust.css
data/patches.json  patch definitions (source of truth for patterns)
tools/gen_patches.py  regenerates src/patches_data.rs from data/patches.json
tests/cli.rs       end-to-end tests against the installed binary and a synthetic archive
```

The JavaScript patterns in `data/patches.json` come from
[SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX) (MIT); Spotrust
re-implements the patcher itself in Rust and keeps the same patch semantics.
Not affiliated with Spotify or SpotX.

Tested against Spotify 1.2.63.394 on Windows (classic single-bundle build): 12 patch groups
applied, 3 version-gated groups skipped, patched `xpui.js` parses with `node --check`,
`verify` reports healthy. Builds that split the UI into chunks (`xpui-snapshot.js`, e.g.
Spotify 1.2.64+/1.2.99/1.3.14) are not matched by the current patch definitions yet - which is
why the launchers install the known-good 1.2.63.394 build.

## License

MIT — see [LICENSE](LICENSE).
