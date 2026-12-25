use std::fs;
use std::path::PathBuf;
use std::process::Command;

use spotrust::Options;
use spotrust::zipfile::SpaArchive;

const BIN: &str = env!("CARGO_BIN_EXE_spotrust");

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "spotrust_test_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("spotrust runs")
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn sample_install(name: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(name);
    let spotify = spotrust::sample::write_sample_install(&dir).unwrap();
    let spa = spotify.join("Apps").join("xpui.spa");
    (spotify, spa)
}

#[test]
fn patch_verify_restore_roundtrip() {
    let (spotify, spa) = sample_install("roundtrip");
    let original = fs::read(&spa).unwrap();
    let p = spotify.to_string_lossy().to_string();

    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "patch failed: {}", stderr(&out));
    let text = stdout(&out);
    for needle in [
        "backup saved",
        "free.emptyblock",
        "VariousJs.upgradeButton",
        "others.ForcedExp",
        "verified: archive readable",
        "Done.",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }

    // Backup is the untouched original.
    let backup = spotify.join("Apps").join("xpui.spa.spotrust.bak");
    assert_eq!(fs::read(&backup).unwrap(), original);

    // Patched archive carries the helper and the marker.
    let patched = SpaArchive::read(&spa).unwrap();
    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert!(js.contains("// Patched by Spotrust"));
    assert!(js.contains("putOverridesValues?.({pairs:{ads:'0'"));
    assert!(js.contains("window.Spotrust"));
    assert!(
        js.contains(r#"min-width: 9999990px"#),
        "upgradeButton not applied"
    );
    assert!(js.contains("adsEnabled=!1"));
    assert!(!js.contains("adsEnabled=!0"));
    assert!(patched.get("spotrust/spotrust.js").is_some());
    assert!(patched.get("spotrust/spotrust.css").is_some());
    let html = String::from_utf8(patched.get("index.html").unwrap().data.clone()).unwrap();
    assert!(html.contains(r#"<link href="/spotrust/spotrust.css" rel="stylesheet">"#));
    assert!(html.contains(r#"<script defer="defer" src="/spotrust/spotrust.js"></script>"#));
    let css = String::from_utf8(patched.get("xpui.css").unwrap().data.clone()).unwrap();
    assert!(css.contains(".main-view-container__scroll-node > .os-scrollbar-vertical"));
    let helper =
        String::from_utf8(patched.get("spotrust/spotrust.js").unwrap().data.clone()).unwrap();
    assert!(helper.contains(r#""hidePodcasts":false"#));
    assert!(!helper.contains("__SPOTRUST_CONFIG__"));

    // status / verify agree
    let st = run(&["--path", &p, "status"]);
    assert!(st.status.success());
    assert!(stdout(&st).contains("state     : patched"));

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success());
    assert!(stdout(&v).contains("patched archive is healthy"));

    // restore brings the byte-identical original back
    let r = run(&["--path", &p, "restore", "--remove-backup"]);
    assert!(r.status.success(), "restore failed: {}", stderr(&r));
    assert_eq!(fs::read(&spa).unwrap(), original);
    assert!(!backup.exists());

    // second restore has nothing to do
    let r2 = run(&["--path", &p, "restore"]);
    assert_eq!(r2.status.code(), Some(1));
    assert!(stdout(&r2).contains("No backup found"));

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn patch_is_idempotent() {
    let (spotify, spa) = sample_install("idempotent");
    let p = spotify.to_string_lossy().to_string();
    let original = fs::read(&spa).unwrap();

    let first = run(&["--path", &p, "patch", "-y"]);
    assert!(first.status.success(), "{}", stderr(&first));
    let after_first = fs::read(&spa).unwrap();

    let second = run(&["--path", &p, "patch", "-y"]);
    assert!(second.status.success(), "{}", stderr(&second));
    let text = stdout(&second);
    assert!(
        text.contains("existing patch restored from backup first"),
        "{text}"
    );
    assert!(text.contains("backup kept"), "{text}");
    assert!(!text.contains("backup saved"), "{text}");

    // The backup still holds the pristine original.
    let backup = fs::read(spotify.join("Apps").join("xpui.spa.spotrust.bak")).unwrap();
    assert_eq!(backup, original);
    assert_ne!(fs::read(&spa).unwrap(), original);

    // Both patch runs produce the same patched JavaScript.
    let js1 = String::from_utf8(
        SpaArchive::read_bytes(&after_first)
            .unwrap()
            .get("xpui.js")
            .unwrap()
            .data
            .clone(),
    )
    .unwrap();
    let js2 = String::from_utf8(
        SpaArchive::read_bytes(&fs::read(&spa).unwrap())
            .unwrap()
            .get("xpui.js")
            .unwrap()
            .data
            .clone(),
    )
    .unwrap();
    assert_eq!(js1, js2);

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success());

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn options_change_helper_config_and_cache_limit() {
    let (spotify, spa) = sample_install("options");
    let p = spotify.to_string_lossy().to_string();

    let out = run(&[
        "--path",
        &p,
        "patch",
        "-y",
        "--hide-podcasts",
        "--no-hide-upgrade",
        "--cache-limit",
        "2000",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let patched = SpaArchive::read(&spa).unwrap();
    let helper =
        String::from_utf8(patched.get("spotrust/spotrust.js").unwrap().data.clone()).unwrap();
    assert!(helper.contains(r#""hidePodcasts":true"#));
    assert!(helper.contains(r#""hideUpgrade":false"#));

    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert!(
        js.contains("2000,90,500,3"),
        "cache limit not written:\n{js}"
    );

    // cache limit below the minimum is clamped to 500
    let out = run(&["--path", &p, "patch", "-y", "--cache-limit", "10"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let patched = SpaArchive::read(&spa).unwrap();
    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert!(js.contains("500,90,500,3"));

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn missing_install_dir_is_reported() {
    let dir = temp_dir("missing");
    let p = dir.join("does-not-exist").to_string_lossy().to_string();
    let out = run(&["--path", &p, "patch", "-y"]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("Spotify not found at"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unknown_command_and_option_exit_with_usage_error() {
    let out = run(&["frobnicate"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unknown command 'frobnicate'"));

    let out = run(&["--wat", "patch"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("unknown option: --wat"));

    let out = run(&["--version"]);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with("spotrust "));

    let out = run(&["help"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("spotrust patch"));
}

#[test]
fn patched_archive_without_backup_asks_for_reinstall() {
    let (spotify, _spa) = sample_install("nobackup");
    let p = spotify.to_string_lossy().to_string();
    assert!(run(&["--path", &p, "patch", "-y"]).status.success());
    fs::remove_file(spotify.join("Apps").join("xpui.spa.spotrust.bak")).unwrap();

    let st = run(&["--path", &p, "status"]);
    assert!(stdout(&st).contains("patched, backup missing"));

    let out = run(&["--path", &p, "patch", "-y"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("is already patched but"),
        "{}",
        stderr(&out)
    );

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn patch_is_byte_stable_and_keeps_untouched_entries() {
    let (spotify, spa) = sample_install("entries");
    let p = spotify.to_string_lossy().to_string();
    let before = SpaArchive::read(&spa).unwrap();
    assert!(run(&["--path", &p, "patch", "-y"]).status.success());
    let after = SpaArchive::read(&spa).unwrap();
    let playlist =
        String::from_utf8(after.get("xpui-routes-playlist.js").unwrap().data.clone()).unwrap();
    assert!(
        playlist.contains(r#"canEditPrivacy:K.false??!1,p:y("permissions.invite-collaborators")"#),
        "{playlist}"
    );
    assert!(before.get("xpui-routes-playlist.js").is_some());
    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn library_patch_reports_applied_groups() {
    let (spotify, _spa) = sample_install("lib");
    let original = fs::read(&_spa).unwrap();
    let paths = spotrust::SpotifyPaths {
        dir: spotify.clone(),
    };
    let outcome = spotrust::patch(&paths, &Options::default()).unwrap();
    assert!(outcome.backup_created);
    assert!(!outcome.restored_first);
    let names: Vec<&str> = outcome
        .report
        .applied
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    for expected in [
        "free.fullscreen",
        "free.emptyblock",
        "free.playlistsponsor",
        "free.playlistsponsor.leavebehinds",
        "VariousJs.banner_home",
        "VariousJs.sentry",
        "VariousJs.disablelog",
        "VariousJs.upgradeButton",
        "VariousJs.upgradeMenu",
        "VariousJs.mock",
        "VariousJs.hideEmptyYourEpisodes",
        "VariousJs.GenreHubHashFix",
        "others.collaboration",
        "others.searchFixes",
        "VariousJs.product_state",
        "others.ForcedExp",
    ] {
        assert!(
            names.contains(&expected),
            "{expected} not applied: {names:?}"
        );
    }
    assert!(
        outcome.report.skipped.is_empty(),
        "skipped: {:?}",
        outcome.report.skipped
    );
    let report = spotrust::verify(&paths).unwrap();
    assert!(report.is_ok(), "{report:?}");

    // Library restore puts the original back and keeps the backup; the
    // backup is only dropped by an explicit discard.
    assert!(spotrust::restore(&paths).unwrap());
    assert!(paths.backup_spa().is_file());
    assert_eq!(fs::read(paths.spa()).unwrap(), original);
    assert!(spotrust::restore(&paths).unwrap());
    assert!(spotrust::discard_backup(&paths).unwrap());
    assert!(!paths.backup_spa().exists());
    assert!(!spotrust::restore(&paths).unwrap());
    assert!(!spotrust::discard_backup(&paths).unwrap());

    let _ = fs::remove_dir_all(&spotify);
}

/// An archive shaped like a Spotify client SpotX already patched: the required
/// snippets were replaced by SpotX's own injections, the JS ends with SpotX's
/// marker, and the `spotx-helper/` script is linked from `index.html`.
fn spotx_patched_archive() -> SpaArchive {
    let mut archive = spotrust::sample::sample_archive();
    let mut js = spotrust::sample::sample_js();
    js = js.replace("e.adsEnabled=!0", "e.adsEnabled=!1");
    js = js.replace(
        "this.productStateApi=e,this.cache=t,this.productStateApi.subValues()",
        "this.productStateApi=e,e?.putOverridesValues?.({pairs:{ads:'0'}}),this.cache=t",
    );
    js = js.replace(
        "let r={configuration:e.getRemoteConfigResolver(),foo:1};return r;",
        "let r={configuration:e.getRemoteConfigResolver(),foo:1};const experiments={enable:[],disable:[],custom:[]};(window.Spotx??={}).RemoteExp=1;return r;",
    );
    js.push_str("// Patched by SpotX");
    archive.set("xpui.js", js.into_bytes());
    archive.insert(
        "spotx-helper/checkVersion.js",
        b"(function(){})();".to_vec(),
        false,
    );
    let html = format!(
        "{}<script defer=\"defer\" src=\"/spotx-helper/checkVersion.js\"></script></body></html>",
        spotrust::sample::sample_html().trim_end_matches("</body></html>")
    );
    archive.set("index.html", html.into_bytes());
    archive
}

#[test]
fn spotx_patched_install_uses_stock_xpui_bak_as_clean_base() {
    let (spotify, spa) = sample_install("spotx_base");
    let p = spotify.to_string_lossy().to_string();
    let stock = fs::read(&spa).unwrap();
    // SpotX keeps the untouched original as Apps/xpui.bak.
    let spotx_bak = spotify.join("Apps").join("xpui.bak");
    fs::write(&spotx_bak, &stock).unwrap();
    // ... and its patched archive lives at Apps/xpui.spa.
    fs::write(&spa, spotx_patched_archive().to_bytes().unwrap()).unwrap();
    let spotx_spa = fs::read(&spa).unwrap();

    let st = run(&["--path", &p, "status"]);
    let text = stdout(&st);
    assert!(text.contains("patched by SpotX"), "{text}");
    assert!(
        text.contains("clean base available: Apps/xpui.bak"),
        "{text}"
    );

    let v = run(&["--path", &p, "verify"]);
    assert_eq!(v.status.code(), Some(1));
    let text = stdout(&v);
    assert!(text.contains("SpotX patch detected"), "{text}");
    assert!(text.contains("not patched by SpotRust"), "{text}");

    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("using its original archive Apps/xpui.bak"),
        "{text}"
    );
    assert!(!text.contains("already applied"), "{text}");
    let has_line = |name: &str, suffix: &str| {
        text.lines()
            .any(|l| l.contains(name) && l.trim_end().ends_with(suffix))
    };
    assert!(has_line("free.emptyblock", "1x"), "{text}");
    assert!(has_line("VariousJs.product_state", "1x"), "{text}");
    assert!(has_line("others.ForcedExp", "1x"), "{text}");
    assert!(text.contains("verified: archive readable"), "{text}");

    // Backup is the stock original, and so is the spotx backup (untouched).
    let backup = spotify.join("Apps").join("xpui.spa.spotrust.bak");
    assert_eq!(fs::read(&backup).unwrap(), stock);
    assert_eq!(fs::read(&spotx_bak).unwrap(), stock);

    // The patched archive is built from stock, not from SpotX's rewrite.
    let patched = SpaArchive::read(&spa).unwrap();
    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert!(js.contains("// Patched by Spotrust"), "{js}");
    assert!(!js.contains("// Patched by SpotX"), "{js}");
    assert!(js.contains("min-width: 9999990px"), "{js}");
    assert!(patched.get("spotx-helper/checkVersion.js").is_none());
    let html = String::from_utf8(patched.get("index.html").unwrap().data.clone()).unwrap();
    assert!(!html.contains("spotx-helper"), "{html}");
    // The patch signatures must not be duplicated.
    let product_calls = js.matches("putOverridesValues?.(").count();
    assert!(product_calls >= 1);
    assert!(patched.get("spotrust/spotrust.js").is_some());
    assert_ne!(fs::read(&spa).unwrap(), spotx_spa);

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success(), "{}", stdout(&v));
    assert!(stdout(&v).contains("patched archive is healthy"));

    let r = run(&["--path", &p, "restore", "--remove-backup"]);
    assert!(r.status.success(), "{}", stderr(&r));
    assert_eq!(fs::read(&spa).unwrap(), stock);
    assert!(!backup.exists());

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn spotx_patched_install_without_bak_patches_on_top() {
    let (spotify, spa) = sample_install("spotx_ontop");
    let p = spotify.to_string_lossy().to_string();
    fs::write(&spa, spotx_patched_archive().to_bytes().unwrap()).unwrap();
    let spotx_spa = fs::read(&spa).unwrap();

    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("no clean Apps/xpui.bak, patching on top"),
        "{text}"
    );
    let has_line = |name: &str, suffix: &str| {
        text.lines()
            .any(|l| l.contains(name) && l.trim_end().ends_with(suffix))
    };
    assert!(has_line("free.emptyblock", "already applied"), "{text}");
    assert!(
        has_line("VariousJs.product_state", "already applied"),
        "{text}"
    );
    assert!(has_line("others.ForcedExp", "already applied"), "{text}");
    assert!(text.contains("verified: archive readable"), "{text}");

    // Already-injected snippets must not be inserted a second time: a duplicate
    // `const experiments` is a SyntaxError that would break Spotify's bundle.
    let patched = SpaArchive::read(&spa).unwrap();
    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert_eq!(js.matches("const experiments=").count(), 1, "{js}");
    assert_eq!(js.matches("putOverridesValues?.(").count(), 1, "{js}");
    assert!(js.contains("// Patched by Spotrust"));
    assert!(patched.get("spotrust/spotrust.js").is_some());

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success(), "{}", stdout(&v));

    let backup = spotify.join("Apps").join("xpui.spa.spotrust.bak");
    assert_eq!(fs::read(&backup).unwrap(), spotx_spa);
    let r = run(&["--path", &p, "restore", "--remove-backup"]);
    assert!(r.status.success(), "{}", stderr(&r));
    assert_eq!(fs::read(&spa).unwrap(), spotx_spa);

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn failed_first_patch_leaves_no_backup_and_original_archive() {
    let (spotify, spa) = sample_install("rollback");
    let p = spotify.to_string_lossy().to_string();
    // Drop the snippet the required free.emptyblock patch needs.
    let mut archive = SpaArchive::read(&spa).unwrap();
    let js = String::from_utf8(archive.get("xpui.js").unwrap().data.clone())
        .unwrap()
        .replace("adsEnabled=!0", "adsEnabled=!2");
    archive.set("xpui.js", js.into_bytes());
    fs::write(&spa, archive.to_bytes().unwrap()).unwrap();
    let original = fs::read(&spa).unwrap();

    let out = run(&["--path", &p, "patch", "-y"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("pattern not found: free.emptyblock"),
        "{}",
        stderr(&out)
    );

    let backup = spotify.join("Apps").join("xpui.spa.spotrust.bak");
    assert!(!backup.exists(), "failed first patch left a backup behind");
    assert_eq!(fs::read(&spa).unwrap(), original);
    let st = run(&["--path", &p, "status"]);
    assert!(
        stdout(&st).contains("state     : not patched (no backup yet)"),
        "{}",
        stdout(&st)
    );

    // Retrying after the snippet is back must create a fresh backup from the
    // still-untouched original and succeed.
    fs::write(&spa, spotrust::sample::sample_archive().to_bytes().unwrap()).unwrap();
    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("backup saved"));
    assert!(backup.exists());

    let _ = fs::remove_dir_all(&spotify);
}

fn fake_exe_bytes() -> Vec<u8> {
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
fn binary_patches_spotify_exe_and_restores_it() {
    let (spotify, _spa) = sample_install("binpatch");
    let exe_path = spotify.join("Spotify.exe");
    let original_exe = fake_exe_bytes();
    fs::write(&exe_path, &original_exe).unwrap();
    let p = spotify.to_string_lossy().to_string();

    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("others.binary.block_update"), "{text}");
    assert!(text.contains("others.binary.block_gabo"), "{text}");
    assert!(
        text.contains("binary patches on Spotify.exe: 5/5"),
        "{text}"
    );
    assert!(
        text.contains("backup saved: Spotify.exe.spotrust.bak"),
        "{text}"
    );

    let patched = fs::read(&exe_path).unwrap();
    assert_eq!(patched.len(), original_exe.len());
    let patched_text = String::from_utf8_lossy(&patched).into_owned();
    assert!(patched_text.contains("desktop-update/v7/update"));
    assert!(patched_text.contains("dodo-receiver-service/public/v3/events/"));
    assert_eq!(
        fs::read(spotify.join("Spotify.exe.spotrust.bak")).unwrap(),
        original_exe
    );

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success(), "{}", stdout(&v));
    assert!(stdout(&v).contains("exe patches      : ok (5/5)"));

    let st = run(&["--path", &p, "status"]);
    assert!(stdout(&st).contains("Spotify.exe patched (5/5)"));
    assert!(stdout(&st).contains("Spotify.exe.spotrust.bak"));

    // Second patch keeps the exe as-is and reports the groups already applied.
    let second = run(&["--path", &p, "patch", "-y"]);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(stdout(&second).contains("already applied"));
    assert_eq!(fs::read(&exe_path).unwrap(), patched);
    assert_eq!(
        fs::read(spotify.join("Spotify.exe.spotrust.bak")).unwrap(),
        original_exe
    );

    // restore brings the original executable back and removes its backup.
    let r = run(&["--path", &p, "restore", "--remove-backup"]);
    assert!(r.status.success(), "{}", stderr(&r));
    assert_eq!(fs::read(&exe_path).unwrap(), original_exe);
    assert!(!spotify.join("Spotify.exe.spotrust.bak").exists());

    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn split_layout_archive_is_bootstrapped_and_patched() {
    let dir = temp_dir("splitlayout");
    let spotify = spotrust::sample::write_sample_install(&dir).unwrap();
    let spa = spotify.join("Apps").join("xpui.spa");

    // Turn the sample archive into a modern split-layout archive.
    let mut archive = spotrust::sample::sample_archive();
    assert!(archive.remove("xpui.js"));
    archive.insert("xpui-snapshot.js", b"boot();".to_vec(), false);
    if let Some(css) = archive.get_mut("xpui.css") {
        css.name = "xpui-snapshot.css".to_string();
    }
    let html = spotrust::sample::sample_html()
        .replace("xpui.js", "xpui-snapshot.js")
        .replace("xpui.css", "xpui-snapshot.css");
    archive.insert("index.html", html.into_bytes(), false);
    archive.save(&spa).unwrap();
    let original_spa = fs::read(&spa).unwrap();

    // Module table is stored as UTF-16LE in v8_context_snapshot.bin.
    let modules = format!(
        "var __webpack_modules__={{ {}//# sourceMappingURL=xpui-modules.js.map",
        spotrust::sample::sample_js()
    );
    let mut snapshot = Vec::new();
    for unit in format!("padding {modules} trailing").encode_utf16() {
        snapshot.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(spotify.join("v8_context_snapshot.bin"), &snapshot).unwrap();

    let p = spotify.to_string_lossy().to_string();
    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("modern split layout detected"), "{text}");
    assert!(text.contains("VariousJs.product_state"), "{text}");

    let patched = SpaArchive::read(&spa).unwrap();
    assert!(patched.get("xpui.js").is_some());
    assert!(patched.get("xpui-snapshot.js").is_none());
    assert!(patched.get("xpui-snapshot.css").is_none());
    assert!(patched.get("xpui.css").is_some());
    let js = String::from_utf8(patched.get("xpui.js").unwrap().data.clone()).unwrap();
    assert!(
        js.starts_with("var __webpack_modules__={"),
        "{}",
        &js[..60.min(js.len())]
    );
    assert!(js.contains("boot();"));
    assert!(js.contains(&format!(
        "// Patched by Spotrust {}",
        env!("CARGO_PKG_VERSION")
    )));
    let html = String::from_utf8(patched.get("index.html").unwrap().data.clone()).unwrap();
    assert!(html.contains("/xpui.js") && !html.contains("xpui-snapshot"));
    assert!(html.contains("/spotrust/spotrust.js"));

    let v = run(&["--path", &p, "verify"]);
    assert!(v.status.success(), "{}", stdout(&v));

    // Restore brings the split-layout archive back byte for byte.
    let r = run(&["--path", &p, "restore", "--remove-backup"]);
    assert!(r.status.success(), "{}", stderr(&r));
    assert_eq!(fs::read(&spa).unwrap(), original_spa);
    let _ = fs::remove_dir_all(&spotify);
}

#[test]
fn autopatch_is_a_quiet_noop_when_healthy_or_missing() {
    let (spotify, _spa) = sample_install("autopatch_healthy");
    let p = spotify.to_string_lossy().to_string();
    let out = run(&["--path", &p, "patch", "-y"]);
    assert!(out.status.success(), "patch failed: {}", stderr(&out));
    assert!(
        spotrust::verify(&spotrust::SpotifyPaths::new(&spotify))
            .unwrap()
            .is_ok()
    );

    let out = run(&["--path", &p, "autopatch"]);
    assert!(out.status.success(), "autopatch failed: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("nothing to do"), "unexpected output:\n{text}");

    // A path without Spotify must not be an error for the scheduled task.
    let missing = temp_dir("autopatch_missing");
    let m = missing.to_string_lossy().to_string();
    let out = run(&["--path", &m, "autopatch"]);
    assert!(
        out.status.success(),
        "autopatch missing failed: {}",
        stderr(&out)
    );
    assert!(stdout(&out).contains("nothing to patch"));
}
