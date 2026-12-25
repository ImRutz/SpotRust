//! Binary patches for `Spotify.exe` (SpotX `others.binary`).
//!
//! `xpui.spa` patches alone only change the JavaScript UI. The native client
//! also has to be told to stop asking for ad slots, ad telemetry and updates;
//! SpotX does that with plain regex replacements over the executable image
//! (read as Windows-1251 text). SpotRust reproduces the same replacements:
//!
//! * `block_update`   - point the updater at a version path that never exists
//! * `block_slots`    - corrupt the `slots` protobuf field used for ad slots
//! * `block_slots_2`  - same for the second `slots` descriptor
//! * `block_slots_3`  - break the ad payload descriptor
//! * `block_gabo`     - disable the `gabo-receiver-service` ad telemetry endpoint
//!
//! All replacements keep the byte length unchanged, so the executable layout
//! (and its signature checksum) stays valid. The original binary is kept as
//! `<file>.spotrust.bak` so `restore` can bring it back.
//!
//! Target selection follows SpotX: modern builds (Spotify >= 1.2.70.253, which
//! ship `Spotify.dll` next to `Spotify.exe`) get these patches in `Spotify.dll`
//! and only the version-range-valid subset (`block_update` and the gabo
//! telemetry endpoint; the `slots`/`payload` rewrites were retired after
//! 1.2.93 where the DLL semantic patches take over). Classic builds get all
//! five in `Spotify.exe`.

use std::fs;
use std::path::PathBuf;

use crate::error::{Result, SpotrustError};
use crate::patches_data::{BINARY_PATCHES, BinaryPatch};
use crate::paths::SpotifyPaths;
use crate::rewriter;

/// The `others.binary` patches applicable to classic `Spotify.exe` builds.
pub const EXE_PATCH_NAMES: &[&str] = &[
    "others.binary.block_update",
    "others.binary.block_slots",
    "others.binary.block_slots_2",
    "others.binary.block_slots_3",
    "others.binary.block_gabo",
];

/// The `others.binary` patches SpotX still applies to `Spotify.dll` on modern
/// builds (version ranges open-ended or >= 1.2.74, without the slot rewrites).
pub const DLL_PATCH_NAMES: &[&str] = &["others.binary.block_update", "others.binary.block_gabo"];

/// Picks the binary that receives the `others.binary` patches: `Spotify.dll`
/// on modern builds, otherwise `Spotify.exe`.
fn target(paths: &SpotifyPaths) -> Option<(PathBuf, &'static str, &'static [&'static str])> {
    let dll = paths.dll();
    if dll.is_file() {
        return Some((dll, "Spotify.dll", DLL_PATCH_NAMES));
    }
    let exe = paths.exe();
    if exe.is_file() {
        return Some((exe, "Spotify.exe", EXE_PATCH_NAMES));
    }
    None
}

/// Number of `others.binary` patches expected for this installation (5 for
/// classic builds, 2 for modern `Spotify.dll` builds, 0 when neither exists).
pub fn total(paths: &SpotifyPaths) -> usize {
    target(paths).map(|(_, _, names)| names.len()).unwrap_or(0)
}

/// What the binary patch step did, for the CLI to print.
#[derive(Debug, Clone, Default)]
pub struct BinaryReport {
    /// `Spotify.exe` exists and was inspected.
    pub exe_found: bool,
    /// File that was patched: `Spotify.exe` or `Spotify.dll`.
    pub target: &'static str,
    /// Number of patches applicable to this build.
    pub total: usize,
    /// Patches that matched, with the number of replacements.
    pub applied: Vec<(String, usize)>,
    /// Patches already present in `Spotify.exe` before this run.
    pub already_applied: Vec<String>,
    /// Patches whose pattern was absent in this executable.
    pub skipped: Vec<String>,
    /// A fresh `Spotify.exe.spotrust.bak` was written in this run.
    pub backup_created: bool,
}

impl BinaryReport {
    pub fn applied_total(&self) -> usize {
        self.applied.len() + self.already_applied.len()
    }
}

/// Decodes bytes as Windows-1251 / latin-1 (byte value == code point), the same
/// way SpotX reads `Spotify.exe` as ANSI text.
fn bytes_to_text(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// Encodes text produced by [`bytes_to_text`] back to bytes.
fn text_to_bytes(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|c| {
            u8::try_from(c as u32).map_err(|_| {
                SpotrustError::Pool(format!(
                    "binary patch produced a non-ANSI character U+{:04X}",
                    c as u32
                ))
            })
        })
        .collect()
}

fn ci(pattern: &str) -> String {
    format!("(?i){pattern}")
}

fn matches(text: &str, pattern: &str) -> Result<usize> {
    let pattern = ci(pattern);
    rewriter::count_matches(text, &pattern).map_err(SpotrustError::InvalidRegex)
}

fn selected(names: &[&str]) -> Vec<&'static BinaryPatch> {
    BINARY_PATCHES
        .iter()
        .filter(|patch| names.contains(&patch.name))
        .collect()
}

/// Number of binary patches whose `add` marker is already present in `bytes`.
pub fn applied_count(bytes: &[u8], names: &[&str]) -> Result<usize> {
    let text = bytes_to_text(bytes);
    let mut count = 0usize;
    for patch in selected(names) {
        if matches(&text, patch.add)? > 0 {
            count += 1;
        }
    }
    Ok(count)
}

/// Number of binary patches that are not applied yet but whose pattern is present.
fn pending_count(text: &str, names: &[&str]) -> Result<usize> {
    let mut count = 0usize;
    for patch in selected(names) {
        if matches(text, patch.add)? == 0 && matches(text, patch.pattern)? > 0 {
            count += 1;
        }
    }
    Ok(count)
}

/// In-memory result of applying the binary patches to one executable image.
struct BinaryEdit {
    bytes: Vec<u8>,
    applied: Vec<(String, usize)>,
    already_applied: Vec<String>,
    skipped: Vec<String>,
}

/// Applies every [`BinaryPatch`] to `bytes` in memory.
///
/// Each replacement must keep the byte length unchanged; anything else is
/// reported as an error instead of producing a corrupt executable.
fn patch_bytes_inner(bytes: &[u8], names: &[&str]) -> Result<BinaryEdit> {
    let mut text = bytes_to_text(bytes);
    let mut applied = Vec::new();
    let mut already = Vec::new();
    let mut skipped = Vec::new();
    let mut changed = false;

    for patch in selected(names) {
        apply_one(
            &mut text,
            patch,
            &mut applied,
            &mut already,
            &mut skipped,
            &mut changed,
        )?;
    }

    let out = if changed {
        text_to_bytes(&text)?
    } else {
        bytes.to_vec()
    };
    if out.len() != bytes.len() {
        return Err(SpotrustError::Pool(format!(
            "binary patch changed Spotify.exe size ({} -> {} bytes)",
            bytes.len(),
            out.len()
        )));
    }
    Ok(BinaryEdit {
        bytes: out,
        applied,
        already_applied: already,
        skipped,
    })
}

fn apply_one(
    text: &mut String,
    patch: &BinaryPatch,
    applied: &mut Vec<(String, usize)>,
    already: &mut Vec<String>,
    skipped: &mut Vec<String>,
    changed: &mut bool,
) -> Result<()> {
    if matches(text, patch.add)? > 0 {
        already.push(patch.name.to_string());
        return Ok(());
    }
    let pattern = ci(patch.pattern);
    let (edited, count) = rewriter::replace_all(text, &pattern, patch.replacement, 0)
        .map_err(SpotrustError::InvalidRegex)?;
    if count == 0 {
        skipped.push(patch.name.to_string());
        return Ok(());
    }
    if edited.len() != text.len() {
        return Err(SpotrustError::Pool(format!(
            "binary patch {} would change the executable size ({} -> {} chars)",
            patch.name,
            text.len(),
            edited.len()
        )));
    }
    *text = edited;
    *changed = true;
    applied.push((patch.name.to_string(), count));
    Ok(())
}

/// Patches the selected binary in place, keeping the untouched original as
/// `<file>.spotrust.bak`.
///
/// Returns `Ok(None)` when neither `Spotify.dll` nor `Spotify.exe` exists next
/// to `Apps\`.
pub fn apply(paths: &SpotifyPaths) -> Result<Option<BinaryReport>> {
    let Some((file, target_name, names)) = target(paths) else {
        return Ok(None);
    };
    let exe = file;
    let original = fs::read(&exe).map_err(|e| SpotrustError::io(&exe, e))?;
    let edit = patch_bytes_inner(&original, names)?;
    let patched = edit.bytes;
    let backup = if target_name == "Spotify.dll" {
        paths.backup_dll()
    } else {
        paths.backup_exe()
    };
    let was_stock = edit.already_applied.is_empty();
    let mut report = BinaryReport {
        exe_found: true,
        target: target_name,
        total: names.len(),
        applied: edit.applied,
        already_applied: edit.already_applied,
        skipped: edit.skipped,
        backup_created: false,
    };

    if report.applied.is_empty() {
        // Nothing to write: every applicable patch is already in place.
        return Ok(Some(report));
    }

    if !backup.is_file() {
        fs::copy(&exe, &backup).map_err(|e| SpotrustError::io(&backup, e))?;
        report.backup_created = true;
    } else if was_stock {
        // Spotify auto-update replaced the patched binary with a fresh stock
        // one while the backup still holds the previous build. Re-back it up.
        let stale = fs::read(&backup).map(|b| b != original).unwrap_or(true);
        if stale {
            fs::copy(&exe, &backup).map_err(|e| SpotrustError::io(&backup, e))?;
        }
    }

    if let Err(e) = fs::write(&exe, &patched) {
        // Roll back our own partial write and a backup we just created.
        let _ = fs::write(&exe, &original);
        if report.backup_created {
            let _ = fs::remove_file(&backup);
        }
        return Err(SpotrustError::io(&exe, e));
    }
    let written = fs::read(&exe).map_err(|e| SpotrustError::io(&exe, e))?;
    if written != patched {
        let _ = fs::write(&exe, &original);
        if report.backup_created {
            let _ = fs::remove_file(&backup);
        }
        return Err(SpotrustError::Pool(format!(
            "{target_name} verification failed after binary patch; original restored"
        )));
    }
    Ok(Some(report))
}

/// Restores `Spotify.exe` from `Spotify.exe.spotrust.bak`. Returns `false` when
/// there is no backup.
pub fn restore(paths: &SpotifyPaths) -> Result<bool> {
    let backup = paths.backup_exe();
    if !backup.is_file() {
        return Ok(false);
    }
    let exe = paths.exe();
    fs::copy(&backup, &exe).map_err(|e| SpotrustError::io(&exe, e))?;
    Ok(true)
}

/// Size of the binary backup file, or 0 when absent.
pub fn backup_size(paths: &SpotifyPaths) -> u64 {
    crate::backup::file_size(&paths.backup_exe())
}

/// `(applied, pending)` counts for `status` / `verify` without changing anything.
pub fn state(paths: &SpotifyPaths) -> Result<(usize, usize)> {
    let Some((file, _, names)) = target(paths) else {
        return Ok((0, 0));
    };
    let bytes = fs::read(&file).map_err(|e| SpotrustError::io(&file, e))?;
    let text = bytes_to_text(&bytes);
    Ok((applied_count(&bytes, names)?, pending_count(&text, names)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_exe() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"MZ\x90\x00");
        v.extend_from_slice(b"https://spclient.wg.spotify.com/desktop-update/v2/update\0");
        v.extend_from_slice(b"header\0\0\0slots\0\0\0\0override_url\0");
        v.extend_from_slice(b"preview\0\0\0slots");
        v.extend_from_slice(&[b'.'; 30]);
        v.extend_from_slice(b"state\0");
        v.extend_from_slice(b"ad_fetch_error\0\0?payload=\0");
        v.extend_from_slice(b"gabo-receiver-service/public/v3/events/\0");
        v.push(0xFF);
        v.extend_from_slice(b"tail");
        v
    }

    #[test]
    fn patches_all_groups_and_is_idempotent() {
        let original = fake_exe();
        assert_eq!(applied_count(&original, EXE_PATCH_NAMES).unwrap(), 0);
        let edit = patch_bytes_inner(&original, EXE_PATCH_NAMES).unwrap();
        let patched = edit.bytes;
        let applied = edit.applied;
        let already = edit.already_applied;
        let skipped = edit.skipped;
        assert_eq!(patched.len(), original.len());
        assert_eq!(applied.len(), BINARY_PATCHES.len());
        assert!(already.is_empty());
        assert!(skipped.is_empty());
        let text = bytes_to_text(&patched);
        assert!(text.contains("desktop-update/v7/update"));
        assert!(text.contains("slot}\0\0\0\0override_url"));
        assert!(text.contains(&format!("slot}}{}state", ".".repeat(30))));
        assert!(text.contains("ad_fetch_error\0\0}payload="));
        assert!(text.contains("dodo-receiver-service/public/v3/events/"));
        assert_eq!(patched.last(), original.last());
        assert_eq!(
            applied_count(&patched, EXE_PATCH_NAMES).unwrap(),
            BINARY_PATCHES.len()
        );

        // Second pass: nothing to replace, everything reported as already applied.
        let again_edit = patch_bytes_inner(&patched, EXE_PATCH_NAMES).unwrap();
        let again = again_edit.bytes;
        let applied2 = again_edit.applied;
        let already2 = again_edit.already_applied;
        let skipped2 = again_edit.skipped;
        assert_eq!(again, patched);
        assert!(applied2.is_empty());
        assert_eq!(already2.len(), BINARY_PATCHES.len());
        assert!(skipped2.is_empty());
    }

    #[test]
    fn missing_patterns_are_skipped() {
        let bytes = b"MZ nothing here";
        let edit = patch_bytes_inner(bytes, EXE_PATCH_NAMES).unwrap();
        let patched = edit.bytes;
        let applied = edit.applied;
        let already = edit.already_applied;
        let skipped = edit.skipped;
        assert_eq!(patched, bytes);
        assert!(applied.is_empty());
        assert!(already.is_empty());
        assert_eq!(skipped.len(), BINARY_PATCHES.len());
    }

    #[test]
    fn dll_subset_skips_the_retired_slot_rewrites() {
        // A modern Spotify.dll carries the slots metadata strings but SpotX no
        // longer rewrites them there; only block_update and gabo apply.
        let mut fake = Vec::new();
        fake.extend_from_slice(b"MZ");
        fake.extend_from_slice(b"desktop-update/v2/update\0");
        fake.extend_from_slice(b"core-ad-fetcher\0\0\0\0\0\0\0\0slots");
        fake.extend_from_slice(&[0u8; 27]);
        fake.extend_from_slice(b"state\0");
        fake.extend_from_slice(b"gabo-receiver-service/public/v3/events/\0");
        let edit = patch_bytes_inner(&fake, DLL_PATCH_NAMES).unwrap();
        let applied: Vec<_> = edit.applied.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            applied,
            vec!["others.binary.block_update", "others.binary.block_gabo"]
        );
        let text = bytes_to_text(&edit.bytes);
        assert!(text.contains("desktop-update/v7/update"));
        assert!(text.contains("dodo-receiver-service/public/v3/events/"));
        assert!(text.contains("slots"), "slots metadata must stay intact");
        assert_eq!(edit.bytes.len(), fake.len());
    }
}
