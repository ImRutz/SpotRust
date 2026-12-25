//! Self-update: replaces the running `spotrust.exe` with the newest GitHub
//! release. Networking is delegated to Windows PowerShell so the crate stays
//! dependency-free.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::error::{Result, SpotrustError};

pub const RELEASES_API: &str = "https://api.github.com/repos/ImRutz/Spotrust/releases/latest";
pub const RELEASE_EXE_URL: &str =
    "https://github.com/ImRutz/Spotrust/releases/latest/download/spotrust.exe";

/// Parses `v0.2.1` / `0.2.1` into `(0, 2, 1)`. Missing parts count as zero.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let trimmed = text.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch_part = parts.next().unwrap_or("0");
    // Tolerate suffixes such as `1-beta` on the patch component.
    let patch_digits: String = patch_part
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let patch = patch_digits.parse::<u32>().unwrap_or(0);
    Some((major, minor, patch))
}

/// `true` when `remote` is a strictly newer release than `current`.
pub fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_version(remote), parse_version(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

fn run_powershell(script: &str) -> Result<String> {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| SpotrustError::Pool(format!("could not start PowerShell for update: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let first = err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("unknown error");
        return Err(SpotrustError::Pool(format!(
            "update request failed: {}",
            first.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn latest_tag() -> Result<String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; \
         $r = Invoke-RestMethod -Uri '{RELEASES_API}' -UseBasicParsing -Headers @{{ 'User-Agent' = 'spotrust-update' }}; \
         Write-Output $r.tag_name"
    );
    let out = run_powershell(&script)?;
    let tag = out
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        return Err(SpotrustError::Pool(
            "could not read the latest release tag".into(),
        ));
    }
    Ok(tag)
}

fn download(url: &str, dest: &Path) -> Result<()> {
    let escaped = url.replace('\'', "''");
    let path = dest.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -UseBasicParsing -UserAgent 'Mozilla/5.0' -Uri '{escaped}' -OutFile '{path}'"
    );
    run_powershell(&script)?;
    Ok(())
}

/// Checks GitHub for the newest release and swaps `spotrust.exe` in place when
/// it is newer than the running version. Returns a human-readable status line.
pub fn self_update() -> Result<String> {
    let current = env!("CARGO_PKG_VERSION");
    let tag = latest_tag()?;
    if !is_newer(&tag, current) {
        return Ok(format!(
            "Spotrust {current} is up to date (latest release: {tag})"
        ));
    }
    let exe = std::env::current_exe()
        .map_err(|e| SpotrustError::Pool(format!("cannot locate current executable: {e}")))?;
    let tmp = std::env::temp_dir().join(format!(
        "spotrust-update-{}-{}.exe",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    download(RELEASE_EXE_URL, &tmp)?;

    // Make sure the download is a working Spotrust before touching the current exe.
    let probe = Command::new(&tmp).arg("version").output();
    let probe_ok = match &probe {
        Ok(out) => {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .to_lowercase()
                    .contains("spotrust")
        }
        Err(_) => false,
    };
    if !probe_ok {
        let _ = fs::remove_file(&tmp);
        return Err(SpotrustError::Pool(
            "downloaded update did not run as Spotrust".into(),
        ));
    }

    let old = exe.with_extension("exe.old");
    let _ = fs::remove_file(&old);
    // Windows cannot overwrite a running exe, but it can rename it.
    fs::rename(&exe, &old).map_err(|e| SpotrustError::io(&exe, e))?;
    if let Err(e) = fs::copy(&tmp, &exe) {
        let _ = fs::rename(&old, &exe);
        let _ = fs::remove_file(&tmp);
        return Err(SpotrustError::io(&exe, e));
    }
    let _ = fs::remove_file(&tmp);
    let _ = fs::remove_file(&old);
    Ok(format!(
        "Spotrust updated: v{current} -> {tag} ({})",
        exe.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare_handles_tags_and_suffixes() {
        assert_eq!(parse_version("v0.2.1"), Some((0, 2, 1)));
        assert_eq!(parse_version("0.10.0-beta"), Some((0, 10, 0)));
        assert!(is_newer("v0.3.0", "0.2.1"));
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(!is_newer("v0.2.1", "0.2.1"));
        assert!(!is_newer("0.2.0", "0.2.1"));
        assert!(!is_newer("garbage", "0.2.1"));
    }
}
