//! A synthetic `xpui.spa` that contains every pattern the patches look for.
//!
//! The snippets mirror the shape of Spotify's real minified `xpui.js` /
//! `xpui.css` / `index.html` closely enough for the patch pipeline, the backup
//! logic and the CLI to be tested without a Spotify installation.

use std::path::Path;

use crate::zipfile::SpaArchive;

/// Synthetic `xpui.js` containing one snippet per JavaScript patch.
pub fn sample_js() -> String {
    let lines = [
        // free.fullscreen
        r#"const a=e=>"free"===e?"x":"y",b=e=>"premium"===e;"#,
        // free.emptyblock
        r#"e=>{e.adsEnabled=!0},"#,
        // VariousJs.banner_home
        r#"setPremium:(e,t)=>{e.isPremium=t.payload},setHptoHidden:(e,t)=>{e.isHptoHidden=t.payload};"#,
        // VariousJs.sentry
        r#"x=new Date().getTime()/864e5<30;"#,
        // VariousJs.disablelog
        r#"const u="sp://logging/v3/send_pending_message";"#,
        // VariousJs.upgradeButton
        r#"m=(0,d7.U)("(min-width: 1024px)");"#,
        // VariousJs.upgradeMenu
        r#"let f=({divider:e})=>{let t=(0,lr.D)("loggedin_upgrade_menu"),{x:i}=y;return t};"#,
        // VariousJs.mock
        r#"const mk="leavebehinds",p=()=>d().withHost(o.Yt).withPath("/mock/list");"#,
        // VariousJs.hideEmptyYourEpisodes
        r#"z=x.includeYourEpisodes?{inclusionMode:y.INCLUDE_ALWAYS}:0;"#,
        // VariousJs.GenreHubHashFix
        r#"function q(){return{sha256Hash: await geo.k.hash(d.body)}}"#,
        // VariousJs.product_state
        r#"class yN{constructor(e,t){this.productStateApi=e,this.cache=t,this.productStateApi.subValues()}}"#,
        // others.searchFixes
        r#"let[a,o]=I[n.typeName];return o&&a;"#,
        // others.ForcedExp
        r#"let r={configuration:e.getRemoteConfigResolver(),foo:1};return r;"#,
    ];
    lines.join("\n")
}

/// Synthetic `xpui-routes-playlist.js` with the collaboration and
/// sponsored-playlist patch targets.
pub fn sample_playlist_js() -> &'static str {
    r#"K.isOwnedBySelf&&x,canEditPrivacy:K.permissions?.canAdministratePermissions??!1,p:y("permissions.invite-collaborators"),q:!0;const a=t=>t.ads.sponsoredPlaylist.sponsoredPlaylist.get("allSponsorships");"#
}

/// Synthetic `playlist-leavebehinds.js` with the sponsored-playlist patch target.
pub fn sample_leavebehinds_js() -> &'static str {
    r#"const v=e=>e.ads.sponsoredPlaylist.sponsoredPlaylist.get("allSponsorships");"#
}

/// Synthetic `xpui.css` stylesheet.
pub fn sample_css() -> &'static str {
    "body{color:#fff}\n.main-view-container__scroll-node{overflow:auto}\n"
}

/// Synthetic `index.html`.
pub fn sample_html() -> &'static str {
    r#"<!doctype html><html lang="en"><head><title>Spotify</title></head><body><div id="main"></div><script src="/xpui.js"></script></body></html>"#
}

/// Builds the sample archive in memory.
pub fn sample_archive() -> SpaArchive {
    let mut archive = SpaArchive::default();
    archive.insert("xpui.js", sample_js().into_bytes(), false);
    archive.insert(
        "xpui-routes-playlist.js",
        sample_playlist_js().as_bytes().to_vec(),
        false,
    );
    archive.insert(
        "playlist-leavebehinds.js",
        sample_leavebehinds_js().as_bytes().to_vec(),
        false,
    );
    archive.insert("xpui.css", sample_css().as_bytes().to_vec(), false);
    archive.insert("index.html", sample_html().as_bytes().to_vec(), false);
    archive
}

/// Writes a minimal Spotify-shaped directory (`Apps/xpui.spa`) under `dir`.
/// Returns `(spotify_dir, spa_path)`.
pub fn write_sample_install(dir: &Path) -> std::io::Result<std::path::PathBuf> {
    let apps = dir.join("Apps");
    std::fs::create_dir_all(&apps)?;
    let bytes = sample_archive()
        .to_bytes()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    std::fs::write(apps.join("xpui.spa"), bytes)?;
    Ok(dir.to_path_buf())
}
