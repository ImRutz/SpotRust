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
