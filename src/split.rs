//! Modern split-layout bootstrap.
//!
//! Spotify 1.2.64+ ships `xpui.spa` without a single `xpui.js` bundle: the
//! webpack modules live inside `v8_context_snapshot.bin` (UTF-16LE) and
//! `xpui-snapshot.js` only bootstraps them, with `xpui-snapshot.css` as the
//! stylesheet. SpotX folds the module table back in front of the bootstrap
//! script (`xpui.js = modules + "\n" + xpui-snapshot.js`), renames the
//! stylesheet to `xpui.css` and points `index.html` at the new names, so the
//! classic patch set applies unchanged.
//!
//! The same transformation is done in memory here before `patch_archive` runs.
//! Nothing is written to disk: the original `xpui.spa` stays the backup, and
//! `restore` brings the split layout back byte for byte.

use std::path::Path;

use crate::error::{Result, SpotrustError};
use crate::zipfile::SpaArchive;

const MODULES_START: &str = "var __webpack_modules__={";
const MODULES_END: &str = "//# sourceMappingURL=xpui-modules.js.map";

/// True when the archive looks like the modern split layout: no `xpui.js`,
/// but an `xpui-snapshot.js` bootstrap.
pub fn is_split_layout(archive: &SpaArchive) -> bool {
    archive.get("xpui.js").is_none() && archive.get("xpui-snapshot.js").is_some()
}

/// Extracts the webpack module table from a `v8_context_snapshot` image.
///
/// The snapshot stores the module source as UTF-16LE between
/// `var __webpack_modules__={` and `//# sourceMappingURL=xpui-modules.js.map`.
pub fn extract_webpack_modules(snapshot: &[u8]) -> Option<String> {
    let chars: Vec<u16> = snapshot
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    // Decoding the whole snapshot is the simplest faithful match for SpotX's
    // UTF-16LE read; the module table is an ASCII slice of it.
    let text = String::from_utf16_lossy(&chars);
    let start = text.find(MODULES_START)?;
    let rest = &text[start..];
    let end = rest.find(MODULES_END)?;
    Some(rest[..end].to_string())
}

/// The install-directory snapshot file names used by x64 and ARM64 builds.
fn snapshot_candidates(dir: &Path) -> [std::path::PathBuf; 2] {
    [
        dir.join("v8_context_snapshot.bin"),
        dir.join("v8_context_snapshot.arm64.bin"),
    ]
}

/// Rewrites `index.html` references from the split names to the classic ones.
pub fn rewrite_index_html(html: &str) -> String {
    html.replace("xpui-snapshot.js", "xpui.js")
        .replace("xpui-snapshot.css", "xpui.css")
}

/// Converts a split-layout archive in memory into the classic single-bundle
/// shape. Returns `Ok(true)` when the archive was converted, `Ok(false)` for
/// archives that already carry `xpui.js`.
pub fn bootstrap(archive: &mut SpaArchive, dir: &Path) -> Result<bool> {
    if !is_split_layout(archive) {
        return Ok(false);
    }
    let snapshot_path = snapshot_candidates(dir)
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| {
            SpotrustError::NotFound(format!(
                "split-layout Spotify detected (xpui-snapshot.js) but v8_context_snapshot.bin was not found in {}",
                dir.display()
            ))
        })?;
    let snapshot =
        std::fs::read(&snapshot_path).map_err(|e| SpotrustError::io(&snapshot_path, e))?;
    let modules = extract_webpack_modules(&snapshot).ok_or_else(|| {
        SpotrustError::Zip(format!(
            "webpack module table was not found in {}",
            snapshot_path.display()
        ))
    })?;

    let snapshot_entry = archive
        .get("xpui-snapshot.js")
        .ok_or_else(|| SpotrustError::Zip("xpui-snapshot.js missing from xpui.spa".into()))?;
    let body = String::from_utf8(snapshot_entry.data.clone())
        .map_err(|_| SpotrustError::Zip("entry xpui-snapshot.js is not valid UTF-8".into()))?;
    let stored = snapshot_entry.stored;

    let mut combined = String::with_capacity(modules.len() + 1 + body.len());
    combined.push_str(&modules);
    combined.push('\n');
    combined.push_str(&body);

    archive.insert("xpui.js", combined.into_bytes(), stored);
    archive.remove("xpui-snapshot.js");

    if archive.get("xpui.css").is_none()
        && let Some(entry) = archive.get_mut("xpui-snapshot.css")
    {
        entry.name = "xpui.css".to_string();
    }

    if let Some(entry) = archive.get_mut("index.html")
        && let Ok(html) = String::from_utf8(entry.data.clone())
    {
        let rewritten = rewrite_index_html(&html);
        if rewritten != html {
            entry.data = rewritten.into_bytes();
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zipfile::SpaEntry;

    fn entry(name: &str, data: &str) -> SpaEntry {
        SpaEntry {
            name: name.to_string(),
            data: data.as_bytes().to_vec(),
            stored: false,
        }
    }

    fn utf16le(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for unit in text.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out
    }

    #[test]
    fn extracts_modules_between_the_markers() {
        let snapshot = utf16le(
            "padding\u{0}var __webpack_modules__={1:function(){return 7}}//# sourceMappingURL=xpui-modules.js.map\u{0}trailing",
        );
        assert_eq!(
            extract_webpack_modules(&snapshot).as_deref(),
            Some("var __webpack_modules__={1:function(){return 7}}")
        );
        assert!(extract_webpack_modules(&utf16le("nothing here")).is_none());
        assert!(extract_webpack_modules(b"odd").is_none());
    }

    #[test]
    fn rewrites_split_references_in_index_html() {
        let html = r#"<link href="/xpui-snapshot.css" rel="stylesheet"><script defer="defer" src="/xpui-snapshot.js"></script>"#;
        let out = rewrite_index_html(html);
        assert!(out.contains(r#"href="/xpui.css""#));
        assert!(out.contains(r#"src="/xpui.js""#));
        assert!(!out.contains("xpui-snapshot"));
    }

    #[test]
    fn bootstraps_a_split_archive_from_a_snapshot_file() {
        let dir = std::env::temp_dir().join(format!("spotrust_split_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let snap = utf16le(
            "xx var __webpack_modules__={9:function(){}}//# sourceMappingURL=xpui-modules.js.map yy",
        );
        std::fs::write(dir.join("v8_context_snapshot.bin"), snap).unwrap();

        let mut archive = SpaArchive {
            entries: vec![
                entry(
                    "index.html",
                    r#"<link href="/xpui-snapshot.css"><script src="/xpui-snapshot.js"></script>"#,
                ),
                entry("xpui-snapshot.js", "boot();"),
                entry("xpui-snapshot.css", "body{}"),
            ],
        };
        assert!(is_split_layout(&archive));
        assert!(bootstrap(&mut archive, &dir).unwrap());
        assert!(!is_split_layout(&archive));
        assert_eq!(
            archive
                .get("xpui.js")
                .map(|e| String::from_utf8_lossy(&e.data).into_owned()),
            Some("var __webpack_modules__={9:function(){}}\nboot();".to_string())
        );
        assert!(archive.get("xpui-snapshot.js").is_none());
        assert_eq!(archive.get("xpui.css").unwrap().data, b"body{}");
        let html = String::from_utf8(archive.get("index.html").unwrap().data.clone()).unwrap();
        assert!(html.contains("/xpui.css") && html.contains("/xpui.js"));
        // A second run is a no-op.
        assert!(!bootstrap(&mut archive, &dir).unwrap());
        std::fs::remove_dir_all(&dir).ok();
    }
}
