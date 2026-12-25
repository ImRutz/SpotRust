//! Spotrust — a SpotX-style ad-block patcher for the Spotify desktop client.
//!
//! Spotrust patches `%APPDATA%\Spotify\Apps\xpui.spa` in place:
//!
//! * JavaScript patches that make the client believe it is Premium (product
//!   state overrides, remote-config experiments), disable ads, analytics and
//!   upgrade prompts, and block sponsored playlists;
//! * stylesheet additions that hide ad-like subfeeds and fix the scrollbar;
//! * a small helper script and stylesheet (`spotrust/spotrust.js` and
//!   `spotrust/spotrust.css`) linked from `index.html` that hides leftover ad
//!   slots, upgrade buttons and (optionally) podcast shelves at runtime.
//!
//! The original archive is kept as `Apps/xpui.spa.spotrust.bak` so `restore`
//! can bring Spotify back to stock.

pub mod backup;
pub mod error;
pub mod patch;
pub mod patches_data;
pub mod paths;
pub mod rewriter;
pub mod sample;
pub mod zipfile;

pub use error::{Result, SpotrustError};
pub use patch::{Options, PatchReport};
pub use paths::SpotifyPaths;

use backup::{BackupState, backup_state, create_backup, remove_backup, restore_backup};
use zipfile::SpaArchive;

/// Result of a successful `spotrust patch` run.
#[derive(Debug, Clone)]
pub struct PatchOutcome {
    /// An existing patched archive was restored from backup before patching.
    pub restored_first: bool,
    /// A fresh backup of the original archive was created in this run.
    pub backup_created: bool,
    pub report: PatchReport,
}

/// Snapshot of the install state, as shown by `spotrust status`.
#[derive(Debug, Clone)]
pub struct Status {
    pub paths: SpotifyPaths,
    pub state: BackupState,
    pub spa_size: u64,
    pub backup_size: u64,
    pub entries: usize,
    pub js_entry: Option<String>,
    pub has_helper: bool,
}

/// Integrity report from `spotrust verify`.
#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub spa_size: u64,
    pub entries: usize,
    pub marker_in_js: bool,
    pub helper_js: bool,
    pub helper_css: bool,
    pub index_links_helper: bool,
    pub css_has_rules: bool,
    pub js_bytes: usize,
    pub css_bytes: usize,
}

impl VerifyReport {
    pub fn is_ok(&self) -> bool {
        self.marker_in_js
            && self.helper_js
            && self.helper_css
            && self.index_links_helper
            && self.css_has_rules
    }
}

/// Patches Spotify's `xpui.spa` in place.
///
/// * First run: backs up the original archive, then patches.
/// * Already patched: restores the backup first (so the patch is re-applied to
///   a clean archive), then patches again.
/// * Patched but the backup vanished: returns an error asking for a reinstall.
pub fn patch(paths: &SpotifyPaths, opt: &Options) -> Result<PatchOutcome> {
    patch_with(paths, opt, |_| Ok(()))
}

/// Same as [`patch`], calling `before_write` right before the archive is
/// replaced (used by the CLI to stop a running Spotify.exe).
pub fn patch_with<F>(paths: &SpotifyPaths, opt: &Options, before_write: F) -> Result<PatchOutcome>
where
    F: FnOnce(&SpotifyPaths) -> Result<()>,
{
    let state = backup_state(paths)?;
    let mut restored_first = false;
    let mut backup_created = false;
    match state {
        BackupState::PatchedWithoutBackup => {
            return Err(SpotrustError::NotPatched(
                "xpui.spa is already patched but Apps/xpui.spa.spotrust.bak is missing — reinstall Spotify, then run spotrust patch again".into(),
            ));
        }
        BackupState::Patched => {
            restore_backup(paths)?;
            restored_first = true;
        }
        BackupState::Missing => {
            create_backup(paths)?;
            backup_created = true;
        }
        BackupState::Present => {}
    }

    let result = (|| -> Result<PatchReport> {
        let mut archive = SpaArchive::read(&paths.spa())?;
        let report = patch::patch_archive(&mut archive, opt)?;
        before_write(paths)?;
        archive.save(&paths.spa())?;
        Ok(report)
    })();

    match result {
        Ok(report) => Ok(PatchOutcome {
            restored_first,
            backup_created,
            report,
        }),
        Err(e) => {
            // Roll back a backup we created in this run so the install is not
            // left in a half-patched state.
            if backup_created {
                let _ = restore_backup(paths);
            }
            Err(e)
        }
    }
}

/// Restores `xpui.spa` from the backup. Returns `false` when there was no
/// backup to restore from.
pub fn restore(paths: &SpotifyPaths) -> Result<bool> {
    if !paths.backup_spa().is_file() {
        return Ok(false);
    }
    restore_backup(paths)?;
    Ok(true)
}

/// Removes the backup file (keeps the patched `xpui.spa`).
pub fn discard_backup(paths: &SpotifyPaths) -> Result<bool> {
    remove_backup(paths)
}

/// Reads the current state of the installation.
pub fn status(paths: &SpotifyPaths) -> Result<Status> {
    let state = backup_state(paths)?;
    let archive = SpaArchive::read(&paths.spa())?;
    let helper = format!("{}/{}", patch::HELPER_DIR, patch::HELPER_JS_NAME);
    Ok(Status {
        state,
        spa_size: backup::file_size(&paths.spa()),
        backup_size: backup::file_size(&paths.backup_spa()),
        entries: archive.entries.len(),
        js_entry: patch::main_js_entry(&archive).map(str::to_string),
        has_helper: archive.get(&helper).is_some(),
        paths: paths.clone(),
    })
}

/// Checks that a patched archive is well-formed and carries every Spotrust
/// injection.
pub fn verify(paths: &SpotifyPaths) -> Result<VerifyReport> {
    let archive = SpaArchive::read(&paths.spa())?;
    let js_entry = patch::main_js_entry(&archive).ok_or_else(|| {
        SpotrustError::Zip("neither xpui.js nor xpui-snapshot.js found in xpui.spa".into())
    })?;
    let js = archive
        .get(js_entry)
        .map(|e| e.data.as_slice())
        .unwrap_or_default();
    let css_name = patch::main_css_entry(&archive).unwrap_or("");
    let css = archive
        .get(css_name)
        .map(|e| e.data.as_slice())
        .unwrap_or_default();
    let html = archive
        .get("index.html")
        .map(|e| e.data.as_slice())
        .unwrap_or_default();
    let html_text = String::from_utf8_lossy(html);
    let marker_in_js = js
        .windows(patch::MARKER.len())
        .any(|w| w == patch::MARKER.as_bytes());
    let css_text = String::from_utf8_lossy(css);
    let css_has_rules = !crate::patches_data::CSS_ADDS.is_empty()
        && crate::patches_data::CSS_ADDS
            .iter()
            .all(|add| css_text.contains(add.css.trim()));
    let helper = |name: &str| {
        archive
            .get(&format!("{}/{}", patch::HELPER_DIR, name))
            .is_some()
    };
    Ok(VerifyReport {
        spa_size: backup::file_size(&paths.spa()),
        entries: archive.entries.len(),
        marker_in_js,
        helper_js: helper(patch::HELPER_JS_NAME),
        helper_css: helper(patch::HELPER_CSS_NAME),
        index_links_helper: html_text.contains(&format!(
            "/{}/{}",
            patch::HELPER_DIR,
            patch::HELPER_JS_NAME
        )) && html_text.contains(&format!(
            "/{}/{}",
            patch::HELPER_DIR,
            patch::HELPER_CSS_NAME
        )),
        css_has_rules,
        js_bytes: js.len(),
        css_bytes: css.len(),
    })
}
