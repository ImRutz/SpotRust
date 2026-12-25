#!/usr/bin/env python3
"""Generates src/patches_data.rs from data/patches.json.

data/patches.json is a snapshot of the patch definitions shipped by
SpotX-Official/SpotX (MIT License, Copyright (c) 2021-2026 amd64fox):
https://github.com/SpotX-Official/SpotX/blob/main/patches/patches.json

Run from the repository root:

    python tools/gen_patches.py
"""
from __future__ import annotations

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "data" / "patches.json"
TARGET = ROOT / "src" / "patches_data.rs"

# Patches copied verbatim from data/patches.json:
# (section, key, label, target entry, required, probe literals)
# A patch only runs when the entry contains at least one probe literal; this
# keeps optional regexes cheap on 8+ MB minified files and lets obsolete
# version-gated patches be skipped instantly.
JS_PATCHES = [
    ("free", "fullscreen", "free.fullscreen", "main", False, ['"premium"===']),
    ("free", "emptyblock", "free.emptyblock", "main", True, ["adsEnabled"]),
    # Sponsored-playlist placements live in the playlist route chunk and in the
    # playlist leavebehinds chunk (not in xpui.js), so the patch targets both.
    ("free", "playlistsponsor", "free.playlistsponsor", "playlist", False, ["allSponsorships"]),
    ("free", "playlistsponsor", "free.playlistsponsor.leavebehinds", "playlist-leavebehinds", False, ["allSponsorships"]),
    ("VariousJs", "banner_home", "VariousJs.banner_home", "main", False, ["ADS_PREMIUM,isPremium:", ".isPremium="]),
    ("VariousJs", "sentry", "VariousJs.sentry", "main", False, ["864e5"]),
    ("VariousJs", "disablelog", "VariousJs.disablelog", "main", False, ["sp://logging/v3/"]),
    ("VariousJs", "upgradeButton", "VariousJs.upgradeButton", "main", False, ["(min-width: 1024px)"]),
    ("VariousJs", "upgradeMenu", "VariousJs.upgradeMenu", "main", False, ["loggedin_upgrade_menu"]),
    ("VariousJs", "mock", "VariousJs.mock", "main", False, ["leavebehinds"]),
    ("VariousJs", "hideEmptyYourEpisodes", "VariousJs.hideEmptyYourEpisodes", "main", False, ["includeYourEpisodes"]),
    ("VariousJs", "GenreHubHashFix", "VariousJs.GenreHubHashFix", "main", False, ["sha256Hash"]),
    ("others", "collaboration", "others.collaboration", "playlist", False, ["canAdministratePermissions"]),
    ("others", "searchFixes", "others.searchFixes", "main", False, ["typeName]"]),
]

CSS_ADDS = [
    ("others", "block_subfeeds", "others.block_subfeeds"),
    ("others", "fix-scrollbar", "others.fix-scrollbar"),
]

# Raw-text regex patches applied to `Spotify.exe` (SpotX `others.binary`):
# block the auto-updater and the ad-slot / ad-telemetry services in the native
# binary. Each entry is (key in data["others"]["binary"], label).
BINARY_PATCHES = [
    ("block_update", "others.binary.block_update"),
    ("block_slots", "others.binary.block_slots"),
    ("block_slots_2", "others.binary.block_slots_2"),
    ("block_slots_3", "others.binary.block_slots_3"),
    ("block_gabo", "others.binary.block_gabo"),
]


def rust_raw(value: str) -> str:
    hashes = 1
    while ('"' + "#" * hashes) in value:
        hashes += 1
    return "r" + "#" * hashes + '"' + value + '"' + "#" * hashes


def main() -> int:
    data = json.loads(SOURCE.read_text(encoding="utf-8"))
    lines = [
        "//! Patch definitions generated from `data/patches.json` by `tools/gen_patches.py`.",
        "//! Do not edit by hand — edit the JSON and regenerate.",
        "//!",
        "//! Patch patterns come from SpotX (https://github.com/SpotX-Official/SpotX),",
        "//! MIT License, Copyright (c) 2021-2026 amd64fox.",
        "",
        "/// A single regex match/replace patch applied to a JavaScript entry of `xpui.spa`.",
        "pub struct JsPatch {",
        "    pub name: &'static str,",
        '    /// `main` = xpui.js (or xpui-snapshot.js), `playlist` = xpui-routes-playlist.js, `playlist-leavebehinds` = playlist-leavebehinds.js',
        "    pub target: &'static str,",
        "    pub pattern: &'static str,",
        "    pub replacement: &'static str,",
        "    /// When true, a missing match is an error rather than a skipped patch.",
        "    pub required: bool,",
        "    /// Literal substrings: the patch only runs when at least one is present.",
        "    pub probe: &'static [&'static str],",
        "}",
        "",
        "/// A raw-text CSS append applied to the stylesheet entry of `xpui.spa`.",
        "pub struct CssAdd {",
        "    pub name: &'static str,",
        "    pub css: &'static str,",
        "}",
        "",
        "pub const JS_PATCHES: &[JsPatch] = &[",
    ]
    for section, key, label, target, required, probes in JS_PATCHES:
        item = data[section][key]
        pattern = item["match"]
        replacement = item["replace"]
        if isinstance(pattern, list) or isinstance(replacement, list):
            raise SystemExit(f"{label}: expected a single match/replace pair")
        lines.append("    JsPatch {")
        lines.append(f"        name: {rust_raw(label)},")
        lines.append(f"        target: {rust_raw(target)},")
        lines.append(f"        pattern: {rust_raw(pattern)},")
        lines.append(f"        replacement: {rust_raw(replacement)},")
        lines.append(f"        required: {'true' if required else 'false'},")
        lines.append("        probe: &[" + ", ".join(rust_raw(p) for p in probes) + "],")
        lines.append("    },")
    lines.append("];")
    lines.append("")
    lines.append("pub const CSS_ADDS: &[CssAdd] = &[")
    for section, key, label in CSS_ADDS:
        item = data[section][key]
        lines.append("    CssAdd {")
        lines.append(f"        name: {rust_raw(label)},")
        lines.append(f"        css: {rust_raw(item['add'])},")
        lines.append("    },")
    lines.append("];")
    lines.append("")
    lines.append("/// A single regex match/replace patch applied to the raw `Spotify.exe` bytes.")
    lines.append("pub struct BinaryPatch {")
    lines.append("    pub name: &'static str,")
    lines.append("    /// Regex that matches once the patch has been applied.")
    lines.append("    pub add: &'static str,")
    lines.append("    pub pattern: &'static str,")
    lines.append("    pub replacement: &'static str,")
    lines.append("}")
    lines.append("")
    lines.append("pub const BINARY_PATCHES: &[BinaryPatch] = &[")
    for key, label in BINARY_PATCHES:
        item = data["others"]["binary"][key]
        lines.append("    BinaryPatch {")
        lines.append(f"        name: {rust_raw(label)},")
        lines.append(f"        add: {rust_raw(item['add'])},")
        lines.append(f"        pattern: {rust_raw(item['match'])},")
        lines.append(f"        replacement: {rust_raw(item['replace'])},")
        lines.append("    },")
    lines.append("];")
    lines.append("")

    def names(section: str, key: str) -> list[str]:
        return [entry["name"] for entry in data[section][key].values()]

    lines.append("/// Experiment feature flags passed to `enable` in the ForcedExp patch.")
    lines.append("pub const ENABLE_EXPERIMENTS: &[&str] = &[")
    for name in names("others", "EnableExp"):
        lines.append(f"    {rust_raw(name)},")
    lines.append("];")
    lines.append("")
    lines.append("/// Experiment feature flags passed to `disable` in the ForcedExp patch.")
    lines.append("pub const DISABLE_EXPERIMENTS: &[&str] = &[")
    for name in names("others", "DisableExp"):
        lines.append(f"    {rust_raw(name)},")
    lines.append("];")
    lines.append("")
    lines.append("/// Experiment feature flags with an explicit value (`CONTROL`, `ENABLED`, ...).")
    lines.append("pub const CUSTOM_EXPERIMENTS: &[(&str, &str)] = &[")
    for entry in data["others"]["CustomExp"].values():
        lines.append(f"    ({rust_raw(entry['name'])}, {rust_raw(entry['value'])}),")
    lines.append("];")
    lines.append("")
    lines.append("/// `product_state` overrides injected into the Premium product state object.")
    lines.append(f"pub const PRODUCT_STATE_ADD: &str = {rust_raw(data['VariousJs']['product_state']['add'])};")
    lines.append("/// Storage size override template; `{{cache}}` is replaced with the cache limit.")
    lines.append(
        f"pub const PRODUCT_STATE_ADD2: &str = {rust_raw(data['VariousJs']['product_state']['add2'])};"
    )
    lines.append("")
    TARGET.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {TARGET.relative_to(ROOT)} ({len(JS_PATCHES)} js patches, {len(CSS_ADDS)} css adds, {len(BINARY_PATCHES)} exe patches)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
