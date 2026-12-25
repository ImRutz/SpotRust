use std::fs;
use std::path::Path;

use crate::error::{Result, SpotrustError};
use crate::paths::SpotifyPaths;

/// State of the SpotRust backup next to `xpui.spa`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupState {
    /// First run: no backup yet.
    Missing,
    /// Backup exists and no marker in `xpui.spa`.
    Present,
    /// Backup exists and `xpui.spa` already carries the SpotRust marker.
    Patched,
    /// `xpui.spa` carries the marker, but the backup is gone.
    PatchedWithoutBackup,
}

/// Inspects `xpui.spa` and its backup to decide what `patch` should do.
///
/// The SpotRust marker lives inside the compressed JavaScript entry, so the
/// archive has to be opened and decompressed before searching for it.
pub fn backup_state(paths: &SpotifyPaths) -> Result<BackupState> {
    let archive = crate::zipfile::SpaArchive::read(&paths.spa())?;
    let marker = crate::patch::MARKER.as_bytes();
    let has_marker = crate::patch::main_js_entry(&archive)
        .and_then(|name| archive.get(name))
        .map(|entry| {
            entry
                .data
                .windows(marker.len())
                .any(|window| window == marker)
        })
        .unwrap_or(false);
    let has_backup = paths.backup_spa().is_file();
    Ok(match (has_marker, has_backup) {
        (false, false) => BackupState::Missing,
        (false, true) => BackupState::Present,
        (true, true) => BackupState::Patched,
        (true, false) => BackupState::PatchedWithoutBackup,
    })
}

/// Copies `xpui.spa` to the backup path, replacing an older backup.
pub fn create_backup(paths: &SpotifyPaths) -> Result<()> {
    let backup = paths.backup_spa();
    fs::copy(paths.spa(), &backup).map_err(|e| SpotrustError::io(&backup, e))?;
    Ok(())
}

/// Copies the backup back over `xpui.spa`.
pub fn restore_backup(paths: &SpotifyPaths) -> Result<()> {
    let backup = paths.backup_spa();
    if !backup.is_file() {
        return Err(SpotrustError::NotPatched(format!(
            "no backup found at {} — reinstall Spotify to get a clean client back",
            backup.display()
        )));
    }
    let spa = paths.spa();
    fs::copy(&backup, &spa).map_err(|e| SpotrustError::io(&spa, e))?;
    Ok(())
}

/// Deletes the backup file if it exists.
pub fn remove_backup(paths: &SpotifyPaths) -> Result<bool> {
    let backup = paths.backup_spa();
    if backup.is_file() {
        fs::remove_file(&backup).map_err(|e| SpotrustError::io(&backup, e))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Human-readable size for a path (uses the on-disk size).
pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}
