//! SpotRust — a SpotX-style ad-block patcher for the Spotify desktop client.
//!
//! SpotRust patches `%APPDATA%\Spotify\Apps\xpui.spa` in place:
//!
//! * JavaScript patches that make the client believe it is Premium (product
//!   state overrides, remote-config experiments), disable ads, analytics and
//!   upgrade prompts, and block sponsored playlists;
//! * stylesheet additions that hide ad-like subfeeds and fix the scrollbar;
//! * a small helper script and stylesheet (`spotrust/spotrust.js` and
//!   `spotrust/spotrust.css`) linked from `index.html` that hides leftover ad
//!   slots, upgrade buttons and (optionally) podcast shelves at runtime;
//! * binary patches on `Spotify.exe` that disable the ad-slot descriptors, the
//!   ad telemetry endpoint and the auto-updater (the pieces that actually stop
//!   audio ads from being requested);
//! * semantic binary patches on `Spotify.dll` for modern (1.3.x) builds: the
//!   ad-slot predicate, the MusicAdsInserter "ad:" gate, the crossfade
//!   playback setting and the track-end cutoff, plus Authenticode signature
//!   removal on `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll` (see
//!   [`dllpatch`]).
//!
//! The original archive is kept as `Apps/xpui.spa.spotrust.bak` and the
//! original binary files as `<file>.spotrust.bak` so `restore` can bring
//! Spotify back to stock.

pub mod backup;
pub mod binpatch;
pub mod dllpatch;
pub mod error;
pub mod patch;
pub mod patches_data;
pub mod paths;
pub mod pe;
pub mod rewriter;
pub mod sample;
pub mod selfupdate;
pub mod split;
pub mod zipfile;

pub use error::{Result, SpotrustError};
pub use patch::{Options, PatchReport};
pub use paths::SpotifyPaths;

use backup::{BackupState, backup_state, create_backup, remove_backup, restore_backup};
use binpatch::BinaryReport;
use dllpatch::{DllReport, DllStatus};
use zipfile::SpaArchive;

/// Result of a successful `spotrust patch` run.
#[derive(Debug, Clone)]
pub struct PatchOutcome {
    /// An existing patched archive was restored from backup before patching.
    pub restored_first: bool,
    /// A fresh backup of the original archive was created in this run.
    pub backup_created: bool,
    /// SpotX was detected on `xpui.spa` and the original archive SpotX kept as
    /// `Apps/xpui.bak` was used as the clean base for SpotRust's patches.
    pub used_spotx_backup: bool,
    /// `xpui.spa` carried a SpotX patch when the run started.
    pub spotx_detected: bool,
    pub report: PatchReport,
    /// Result of the `Spotify.exe` binary patch step (`None` when the exe is
    /// missing next to `Apps\`).
    pub exe: Option<BinaryReport>,
    /// Result of the `Spotify.dll` layer (`found == false` when the build has
    /// no `Spotify.dll` next to `Apps\`).
    pub dll: DllReport,
    /// The source archive used the modern split layout and was folded into the
    /// classic single-bundle shape in memory before patching.
    pub split_layout: bool,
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
    pub js_bytes: usize,
    pub has_helper: bool,
    /// `xpui.spa` carries a SpotX patch.
    pub spotx_patched: bool,
    /// SpotX's original archive (`Apps/xpui.bak`) exists next to `xpui.spa`.
    pub spotx_backup: bool,
    /// `Spotify.exe` exists in the install directory.
    pub exe_found: bool,
    /// Binary patches already applied to `Spotify.exe`.
    pub exe_applied: usize,
    /// Binary patches that still match the stock executable (pending).
    pub exe_pending: usize,
    /// Total number of binary patch definitions.
    pub exe_total: usize,
    /// Size of `Spotify.exe.spotrust.bak`, or 0 when absent.
    pub exe_backup_size: u64,
    /// State of the `Spotify.dll` layer.
    pub dll: DllStatus,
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
    /// `xpui.spa` carries a SpotX patch.
    pub spotx_patched: bool,
    pub js_bytes: usize,
    pub css_bytes: usize,
    /// `Spotify.exe` exists in the install directory.
    pub exe_found: bool,
    /// Binary patches already applied to `Spotify.exe`.
    pub exe_applied: usize,
    /// Total number of binary patch definitions.
    pub exe_total: usize,
    /// State of the `Spotify.dll` layer.
    pub dll: DllStatus,
}

impl VerifyReport {
    pub fn is_ok(&self) -> bool {
        self.marker_in_js
            && self.helper_js
            && self.helper_css
            && self.index_links_helper
            && self.css_has_rules
            && (!self.exe_found || self.exe_applied == self.exe_total)
            && (!self.dll.found || self.dll.healthy())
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
    let current = SpaArchive::read(&paths.spa())?;
    let spotx_detected = patch::spotx_patched(&current);
    let mut restored_first = false;
    let mut backup_created = false;
    let mut used_spotx_backup = false;
    // Archive to patch: normally xpui.spa, or the stock original SpotX kept as
    // Apps/xpui.bak when the live archive was rewritten by SpotX.
    let mut base_archive: Option<std::path::PathBuf> = None;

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
        BackupState::Missing | BackupState::Present => {
            let stock_base = if spotx_detected {
                let bak = paths.spotx_backup_spa();
                match SpaArchive::read(&bak) {
                    Ok(archive) if patch::looks_unpatched_stock(&archive) => Some(bak),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(stock_path) = stock_base {
                // SpotX rewrote xpui.spa, so our patterns would miss snippets
                // SpotX already replaced. Patch from SpotX's untouched original
                // instead and keep it as the SpotRust backup.
                let backup = paths.backup_spa();
                std::fs::copy(&stock_path, &backup).map_err(|e| SpotrustError::io(&backup, e))?;
                if state == BackupState::Missing {
                    backup_created = true;
                }
                used_spotx_backup = true;
                base_archive = Some(stock_path);
            } else if state == BackupState::Missing {
                create_backup(paths)?;
                backup_created = true;
            } else if patch::looks_unpatched_stock(&current) {
                // Spotify updated itself and replaced xpui.spa with the stock
                // archive of the new build; the old backup belongs to the
                // previous version. Keep a backup of the build we patch now.
                create_backup(paths)?;
            }
        }
    }

    let source_path = base_archive.unwrap_or_else(|| paths.spa());
    let result = (|| -> Result<(PatchReport, Option<BinaryReport>, DllReport, bool)> {
        let mut archive = SpaArchive::read(&source_path)?;
        // Modern (1.2.64+) clients ship a split UI; fold the webpack module
        // table from v8_context_snapshot.bin back in front of xpui-snapshot.js
        // so the classic patch set applies unchanged.
        let split_layout = split::bootstrap(&mut archive, &paths.dir)?;
        let report = patch::patch_archive(&mut archive, opt)?;
        before_write(paths)?;
        archive.save(&paths.spa())?;
        // Native binary patches last: they need Spotify.exe closed too, and
        // the archive is already valid if this step fails. The exe layer runs
        // before the DLL layer because signature removal also touches
        // Spotify.exe and shares its backup.
        let exe = binpatch::apply(paths)?;
        let dll = dllpatch::apply(paths)?;
        Ok((report, exe, dll, split_layout))
    })();

    match result {
        Ok((report, exe, dll, split_layout)) => Ok(PatchOutcome {
            restored_first,
            backup_created,
            used_spotx_backup,
            spotx_detected,
            report,
            exe,
            dll,
            split_layout,
        }),
        Err(e) => {
            // Roll back a backup we created in this run so the install is not
            // left in a half-patched state.
            if backup_created {
                if !used_spotx_backup || !paths.spa().is_file() {
                    let _ = restore_backup(paths);
                }
                let _ = remove_backup(paths);
            }
            Err(e)
        }
    }
}

/// Restores `xpui.spa` and `Spotify.exe` from their backups. Returns `false`
/// when there was nothing to restore.
pub fn restore(paths: &SpotifyPaths) -> Result<bool> {
    let mut restored = false;
    if paths.backup_spa().is_file() {
        restore_backup(paths)?;
        restored = true;
    }
    if binpatch::restore(paths)? {
        restored = true;
    }
    if dllpatch::restore(paths)? {
        restored = true;
    }
    Ok(restored)
}

/// Removes both backup files (keeps the patched client).
pub fn discard_backup(paths: &SpotifyPaths) -> Result<bool> {
    let spa = remove_backup(paths)?;
    let mut exe = false;
    let backup_exe = paths.backup_exe();
    if backup_exe.is_file() {
        std::fs::remove_file(&backup_exe).map_err(|e| SpotrustError::io(&backup_exe, e))?;
        exe = true;
    }
    let dll = dllpatch::discard_backup(paths)?;
    Ok(spa || exe || dll)
}

/// Reads the current state of the installation.
pub fn status(paths: &SpotifyPaths) -> Result<Status> {
    let state = backup_state(paths)?;
    let archive = SpaArchive::read(&paths.spa())?;
    let helper = format!("{}/{}", patch::HELPER_DIR, patch::HELPER_JS_NAME);
    let js_entry = patch::main_js_entry(&archive).map(str::to_string);
    let js_bytes = js_entry
        .as_deref()
        .and_then(|name| archive.get(name))
        .map(|entry| entry.data.len())
        .unwrap_or(0);
    let (exe_applied, exe_pending) = binpatch::state(paths)?;
    Ok(Status {
        state,
        spa_size: backup::file_size(&paths.spa()),
        backup_size: backup::file_size(&paths.backup_spa()),
        entries: archive.entries.len(),
        spotx_patched: patch::spotx_patched(&archive),
        spotx_backup: paths.spotx_backup_spa().is_file(),
        has_helper: archive.get(&helper).is_some(),
        js_entry,
        js_bytes,
        paths: paths.clone(),
        exe_found: paths.exe().is_file(),
        exe_applied,
        exe_pending,
        exe_total: binpatch::total(paths),
        exe_backup_size: binpatch::backup_size(paths),
        dll: dllpatch::inspect(paths)?,
    })
}

/// Checks that a patched archive is well-formed and carries every SpotRust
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
    let (exe_applied, _) = binpatch::state(paths)?;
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
        spotx_patched: patch::spotx_patched(&archive),
        js_bytes: js.len(),
        css_bytes: css.len(),
        exe_found: paths.exe().is_file(),
        exe_applied,
        exe_total: binpatch::total(paths),
        dll: dllpatch::inspect(paths)?,
    })
}
