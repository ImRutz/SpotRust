//! Binary patches for `Spotify.exe` (SpotX `others.binary`).
//!
//! `xpui.spa` patches alone only change the JavaScript UI. The native client
//! also has to be told to stop asking for ad slots, ad telemetry and updates;
//! SpotX does that with plain regex replacements over the executable image
//! (read as Windows-1251 text). Spotrust reproduces the same replacements:
//!
//! * `block_update`   - point the updater at a version path that never exists
//! * `block_slots`    - corrupt the `slots` protobuf field used for ad slots
//! * `block_slots_2`  - same for the second `slots` descriptor
//! * `block_slots_3`  - break the ad payload descriptor
//! * `block_gabo`     - disable the `gabo-receiver-service` ad telemetry endpoint
//!
//! All replacements keep the byte length unchanged, so the executable layout
//! (and its signature checksum) stays valid. The original executable is kept
//! as `Spotify.exe.spotrust.bak` so `restore` can bring it back.

use std::fs;

use crate::error::{Result, SpotrustError};
use crate::patches_data::{BINARY_PATCHES, BinaryPatch};
use crate::paths::SpotifyPaths;
use crate::rewriter;

/// What the binary patch step did, for the CLI to print.
#[derive(Debug, Clone, Default)]
pub struct BinaryReport {
    /// `Spotify.exe` exists and was inspected.
    pub exe_found: bool,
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

/// Number of binary patches whose `add` marker is already present in `bytes`.
pub fn applied_count(bytes: &[u8]) -> Result<usize> {
    let text = bytes_to_text(bytes);
    let mut count = 0usize;
    for patch in BINARY_PATCHES {
        if matches(&text, patch.add)? > 0 {
            count += 1;
        }
    }
    Ok(count)
}

/// Number of binary patches that are not applied yet but whose pattern is present.
fn pending_count(text: &str) -> Result<usize> {
    let mut count = 0usize;
    for patch in BINARY_PATCHES {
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
fn patch_bytes_inner(bytes: &[u8]) -> Result<BinaryEdit> {
    let mut text = bytes_to_text(bytes);
    let mut applied = Vec::new();
    let mut already = Vec::new();
    let mut skipped = Vec::new();
    let mut changed = false;

    for patch in BINARY_PATCHES {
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

/// Patches `Spotify.exe` in place, keeping the untouched original as
/// `Spotify.exe.spotrust.bak`.
///
/// Returns `Ok(None)` when the executable does not exist next to `Apps\`.
pub fn apply(paths: &SpotifyPaths) -> Result<Option<BinaryReport>> {
    let exe = paths.exe();
    if !exe.is_file() {
        return Ok(None);
    }
    let original = fs::read(&exe).map_err(|e| SpotrustError::io(&exe, e))?;
    let edit = patch_bytes_inner(&original)?;
    let patched = edit.bytes;
    let backup = paths.backup_exe();
    let mut report = BinaryReport {
        exe_found: true,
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
        return Err(SpotrustError::Pool(
            "Spotify.exe verification failed after binary patch; original restored".into(),
        ));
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
    let exe = paths.exe();
    if !exe.is_file() {
        return Ok((0, 0));
    }
    let bytes = fs::read(&exe).map_err(|e| SpotrustError::io(&exe, e))?;
    let text = bytes_to_text(&bytes);
    Ok((applied_count(&bytes)?, pending_count(&text)?))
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
        assert_eq!(applied_count(&original).unwrap(), 0);
        let edit = patch_bytes_inner(&original).unwrap();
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
        assert_eq!(applied_count(&patched).unwrap(), BINARY_PATCHES.len());

        // Second pass: nothing to replace, everything reported as already applied.
        let again_edit = patch_bytes_inner(&patched).unwrap();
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
        let edit = patch_bytes_inner(bytes).unwrap();
        let patched = edit.bytes;
        let applied = edit.applied;
        let already = edit.already_applied;
        let skipped = edit.skipped;
        assert_eq!(patched, bytes);
        assert!(applied.is_empty());
        assert!(already.is_empty());
        assert_eq!(skipped.len(), BINARY_PATCHES.len());
    }
}
