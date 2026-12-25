use std::path::{Path, PathBuf};

use crate::error::{Result, SpotrustError};

/// Well-known files inside a Spotify installation directory.
#[derive(Debug, Clone)]
pub struct SpotifyPaths {
    pub dir: PathBuf,
}

impl SpotifyPaths {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        SpotifyPaths { dir: dir.into() }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join("Spotify.exe")
    }

    pub fn spa(&self) -> PathBuf {
        self.dir.join("Apps").join("xpui.spa")
    }

    pub fn backup_spa(&self) -> PathBuf {
        self.dir.join("Apps").join("xpui.spa.spotrust.bak")
    }

    /// Backup of the untouched `Spotify.exe` (binary patches live there).
    pub fn backup_exe(&self) -> PathBuf {
        self.dir.join("Spotify.exe.spotrust.bak")
    }

    /// Backup of `Spotify.dll` (the DLL-layer binary patches live there).
    pub fn backup_dll(&self) -> PathBuf {
        self.backup_of("Spotify.dll")
    }

    /// Backup path of any patched file: `<name>.spotrust.bak` next to it.
    pub fn backup_of(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.spotrust.bak"))
    }

    /// The native library carrying the playback/ad logic on modern clients.
    pub fn dll(&self) -> PathBuf {
        self.dir.join("Spotify.dll")
    }

    /// Original archive kept by SpotX (`Apps/xpui.bak`), if SpotX was ever run
    /// on this install.
    pub fn spotx_backup_spa(&self) -> PathBuf {
        self.dir.join("Apps").join("xpui.bak")
    }

    pub fn unzipped_xpui_dir(&self) -> PathBuf {
        self.dir.join("Apps").join("xpui")
    }

    pub fn is_valid(&self) -> bool {
        self.spa().is_file()
    }
}

/// Default Spotify install directory on Windows: `%APPDATA%\Spotify`.
pub fn default_install_dir() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
        SpotrustError::NotFound("APPDATA is not set; pass --path <Spotify dir>".into())
    })?;
    Ok(PathBuf::from(appdata).join("Spotify"))
}

/// Returns `path` when given, otherwise the default install dir. Verifies that
/// `Apps/xpui.spa` exists, because that is the file Spotrust patches.
pub fn resolve_install_dir(path: Option<&Path>) -> Result<SpotifyPaths> {
    let dir = match path {
        Some(p) => p.to_path_buf(),
        None => default_install_dir()?,
    };
    let paths = SpotifyPaths::new(dir);
    if !paths.spa().is_file() {
        return Err(SpotrustError::NotFound(format!(
            "Spotify not found at {} (Apps/xpui.spa missing). Pass --path <Spotify dir> if it is installed elsewhere.",
            paths.dir.display()
        )));
    }
    Ok(paths)
}
