use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::Command;

use spotrust::backup::BackupState;
use spotrust::error::{Result, SpotrustError};
use spotrust::patch::{DEFAULT_CACHE_LIMIT, MAX_CACHE_LIMIT, MIN_CACHE_LIMIT, Options};
use spotrust::{PatchOutcome, Status, VerifyReport, patch_with, restore, status, verify};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = r#"spotrust — SpotX-style ad-block patcher for the Spotify desktop client

USAGE:
    spotrust [--path <Spotify dir>] <command> [options]

COMMANDS:
    patch       Patch Spotify: backs up xpui.spa, Spotify.exe and Spotify.dll,
                applies the JS patches, the exe binary patches (ad slots, ad
                telemetry, auto-updater) and the Spotify.dll patches (ad-slot
                predicate, MusicAdsInserter, crossfade setting/cutoff) plus
                signature removal, injects the SpotRust helper, then verifies
    restore     Restore the original xpui.spa, Spotify.exe, Spotify.dll and
                chrome_elf.dll from the backups
    status      Show patch state, backup info and archive entries
    verify      Check that a patched archive is well-formed
    autopatch   Self-heal: patch only when the client is not healthy (for
                scheduled tasks). Skips while Spotify is running. Keeps the
                backups in sync when Spotify has auto-updated itself.
                --install [--interval N]  register the Windows scheduled task
                                          "SpotrustAutoPatch" (default 15 min)
                --uninstall               remove that scheduled task
                --update                  also self-update when a newer release
                                          exists (checked at most once a day)
                --force                   patch even while Spotify is running
    update      Download and install the newest SpotRust release (self-update)
    path        Print the Spotify directory that would be used
    help        Show this help
    version     Print the version

PATCH OPTIONS:
    -p, --path <dir>     Spotify install directory (default: %APPDATA%\Spotify)
    --hide-podcasts      Hide podcasts, episodes and audiobooks shelves on Home
    --no-hide-upgrade    Keep the "Upgrade to Premium" buttons visible
    --cache-limit <MB>   Storage cache override, 500-20000 (default: 500)
    --no-stop            Do not close a running Spotify.exe before patching
    -y, --yes            Do not ask for confirmation

RESTORE OPTIONS:
    -p, --path <dir>     Spotify install directory
    --remove-backup      Delete the backup after restoring
    --no-stop            Do not close a running Spotify.exe before restoring
    -y, --yes            Do not ask for confirmation

EXAMPLES:
    spotrust patch
    spotrust patch --hide-podcasts --cache-limit 2000
    spotrust --path "D:\Spotify" patch -y
    spotrust restore
"#;

#[derive(Debug, Default)]
struct Cli {
    command: Option<String>,
    path: Option<PathBuf>,
    hide_podcasts: bool,
    no_hide_upgrade: bool,
    cache_limit: Option<u32>,
    no_stop: bool,
    yes: bool,
    remove_backup: bool,
    install_task: bool,
    uninstall_task: bool,
    auto_update: bool,
    force: bool,
    interval: Option<u32>,
    help: bool,
    version: bool,
}

fn parse_args(args: &[String]) -> std::result::Result<Cli, String> {
    let mut cli = Cli::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut take_value = |name: &str| -> std::result::Result<String, String> {
            if let Some((_, v)) = arg.split_once('=') {
                return Ok(v.to_string());
            }
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.split('=').next().unwrap_or(arg) {
            "-h" | "--help" => cli.help = true,
            "-V" | "--version" => cli.version = true,
            "-p" | "--path" => cli.path = Some(PathBuf::from(take_value("--path")?)),
            "--hide-podcasts" => cli.hide_podcasts = true,
            "--no-hide-upgrade" => cli.no_hide_upgrade = true,
            "--cache-limit" => {
                let raw = take_value("--cache-limit")?;
                let value: u32 = raw
                    .parse()
                    .map_err(|_| format!("--cache-limit expects a number of MB, got '{raw}'"))?;
                cli.cache_limit = Some(value);
            }
            "--no-stop" => cli.no_stop = true,
            "-y" | "--yes" => cli.yes = true,
            "--remove-backup" => cli.remove_backup = true,
            "--install" => cli.install_task = true,
            "--uninstall" => cli.uninstall_task = true,
            "--update" => cli.auto_update = true,
            "--force" => cli.force = true,
            "--interval" => {
                let raw = take_value("--interval")?;
                let value: u32 = raw
                    .parse()
                    .map_err(|_| format!("--interval expects a number of minutes, got '{raw}'"))?;
                cli.interval = Some(value);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}"));
            }
            other => {
                if cli.command.is_none() {
                    cli.command = Some(other.to_string());
                } else {
                    return Err(format!("unexpected argument: {other}"));
                }
            }
        }
        i += 1;
    }
    Ok(cli)
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn ok_line(msg: &str) {
    println!("  [ok] {msg}");
}

/// True when a process with image name `image` is running (Windows only).
fn process_running(image: &str) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let out = Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/NH"])
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .to_ascii_lowercase()
            .contains(&image.to_ascii_lowercase()),
        Err(_) => false,
    }
}

/// Stops `image` (Windows only) and waits briefly for the file handles to go.
fn kill_process(image: &str) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let ok = Command::new("taskkill")
        .args(["/IM", image, "/F"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    ok
}

fn ask(prompt: &str) -> bool {
    print!("{prompt} [Y/n] ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    let answer = line.trim().to_ascii_lowercase();
    answer.is_empty() || answer == "y" || answer == "yes"
}

fn make_options(cli: &Cli) -> Options {
    Options {
        hide_podcasts: cli.hide_podcasts,
        hide_upgrade: !cli.no_hide_upgrade,
        cache_limit: cli.cache_limit.unwrap_or(DEFAULT_CACHE_LIMIT),
    }
    .sanitized()
}

fn print_outcome(outcome: &PatchOutcome, cli: &Cli) {
    let report = &outcome.report;
    println!();
    if outcome.restored_first {
        ok_line("existing patch restored from backup first");
    }
    if outcome.split_layout {
        ok_line("modern split layout detected - module table folded back into xpui.js");
    }
    if outcome.used_spotx_backup {
        ok_line(
            "SpotX patch detected - using its original archive Apps/xpui.bak as the clean base",
        );
    } else if outcome.spotx_detected {
        ok_line("SpotX patch detected - no clean Apps/xpui.bak, patching on top of it");
    }
    if outcome.backup_created {
        ok_line("backup saved: Apps/xpui.spa.spotrust.bak");
    } else if outcome.restored_first {
        ok_line("backup kept: Apps/xpui.spa.spotrust.bak");
    } else {
        ok_line("backup present: Apps/xpui.spa.spotrust.bak");
    }

    println!();
    println!(
        "  patched {} with {} patch groups:",
        report.js_entry,
        report.applied.len() + report.already_applied.len()
    );
    for (name, count) in &report.applied {
        println!("    + {name:<34} {count}x");
    }
    for name in &report.already_applied {
        println!("    + {name:<34} already applied");
    }
    if !report.skipped.is_empty() {
        println!("  skipped (pattern absent in this Spotify build):");
        for name in &report.skipped {
            println!("    - {name}");
        }
    }
    println!(
        "  stylesheet {}: +{} bytes",
        report.css_entry, report.css_bytes
    );
    for item in &report.injected {
        println!("  injected {item}");
    }
    if let Some(exe) = &outcome.exe {
        println!();
        println!(
            "  binary patches on {}: {}/{}:",
            exe.target,
            exe.applied_total(),
            exe.total
        );
        for (name, count) in &exe.applied {
            println!("    + {name:<34} {count}x");
        }
        for name in &exe.already_applied {
            println!("    + {name:<34} already applied");
        }
        for name in &exe.skipped {
            println!("    - {name:<34} pattern absent in this binary");
        }
        let backup_name = format!("{}.spotrust.bak", exe.target);
        if exe.backup_created {
            ok_line(&format!("backup saved: {backup_name}"));
        } else {
            ok_line(&format!("backup present: {backup_name}"));
        }
    } else {
        println!();
        println!("  binary patches on Spotify.exe: skipped (Spotify.exe not found)");
    }
    if outcome.dll.found {
        let dll = &outcome.dll;
        println!();
        println!(
            "  binary patches on Spotify.dll: {}/{}:",
            dll.applied.len() + dll.already.len(),
            spotrust::dllpatch::PATCH_NAMES.len()
        );
        for name in &dll.applied {
            println!("    + {name:<34} applied");
        }
        for name in &dll.already {
            println!("    + {name:<34} already applied");
        }
        for (name, reason) in &dll.skipped {
            println!("    - {name:<34} skipped ({reason})");
        }
        if dll.backup_created {
            ok_line("backup saved: Spotify.dll.spotrust.bak");
        } else if dll.backup_present {
            ok_line("backup present: Spotify.dll.spotrust.bak");
        }
        if !dll.signatures_removed.is_empty() {
            ok_line(&format!(
                "signature removed: {}",
                dll.signatures_removed.join(", ")
            ));
        }
        if !dll.signatures_already.is_empty() {
            ok_line(&format!(
                "signature already removed: {}",
                dll.signatures_already.join(", ")
            ));
        }
    } else {
        println!();
        println!("  binary patches on Spotify.dll: skipped (Spotify.dll not found)");
    }
    let opt = make_options(cli);
    println!(
        "  options: hide_podcasts={} hide_upgrade={} cache_limit={} MB",
        opt.hide_podcasts, opt.hide_upgrade, opt.cache_limit
    );
}

fn cmd_patch(cli: &Cli) -> Result<i32> {
    let paths = spotrust::paths::resolve_install_dir(cli.path.as_deref())?;
    let opt = make_options(cli);

    println!("SpotRust {VERSION}");
    println!("  spotify : {}", paths.dir.display());
    println!("  archive : {}", paths.spa().display());
    println!(
        "  options : hide_podcasts={}  hide_upgrade={}  cache_limit={} MB",
        opt.hide_podcasts, opt.hide_upgrade, opt.cache_limit
    );

    if !paths.exe().is_file() {
        println!("  warning : Spotify.exe not found next to Apps\\ — patching xpui.spa anyway");
    }

    let running = process_running("Spotify.exe");
    if running && cli.no_stop {
        println!(
            "  note    : Spotify.exe is running and --no-stop was given; restart it after patching"
        );
    } else if running {
        let stop = cli.yes || ask("Spotify is running. Close it now?");
        if stop {
            if kill_process("Spotify.exe") {
                ok_line("Spotify.exe closed");
            } else {
                println!("  warning : could not close Spotify.exe (close it manually)");
            }
        }
    }

    let outcome = patch_with(&paths, &opt, |_| Ok(()))?;
    print_outcome(&outcome, cli);

    let report = verify(&paths)?;
    println!();
    if report.is_ok() {
        ok_line(
            "verified: archive readable, marker, helper files, index.html links, Spotify.exe binary patches and Spotify.dll layer present",
        );
    } else {
        println!(
            "  [!!] verification found problems: js_marker={} helper_js={} helper_css={} index_links={} css_rules={} exe_patches={}/{} dll_patches={}/{} dll_signature_files={}",
            report.marker_in_js,
            report.helper_js,
            report.helper_css,
            report.index_links_helper,
            report.css_has_rules,
            report.exe_applied,
            report.exe_total,
            report.dll.patches_applied,
            report.dll.patches_total,
            report.dll.signature_files.len()
        );
    }
    println!();
    println!("Done. Start Spotify to use the patched client.");
    println!("Run `spotrust restore` at any time to bring the original client back.");
    Ok(if report.is_ok() { 0 } else { 1 })
}

fn cmd_restore(cli: &Cli) -> Result<i32> {
    let paths = spotrust::paths::resolve_install_dir(cli.path.as_deref())?;
    let running = process_running("Spotify.exe");
    if running && cli.no_stop {
        println!(
            "  note    : Spotify.exe is running and --no-stop was given; restart it after restoring"
        );
    } else if running {
        let stop = cli.yes || ask("Spotify is running. Close it now?");
        if stop {
            if kill_process("Spotify.exe") {
                ok_line("Spotify.exe closed");
            } else {
                println!("  warning : could not close Spotify.exe (close it manually)");
            }
        }
    }
    let restored = restore(&paths)?;
    if !restored {
        println!("No backup found at {}", paths.backup_spa().display());
        println!("Nothing to restore; reinstall Spotify for a clean client.");
        return Ok(1);
    }
    if cli.remove_backup {
        spotrust::discard_backup(&paths)?;
        println!("Backup removed.");
    }
    println!("Restored {}", paths.spa().display());
    for name in ["Spotify.exe", "Spotify.dll", "chrome_elf.dll"] {
        let path = paths.dir.join(name);
        if paths.backup_of(name).is_file() && path.is_file() {
            println!("Restored {}", path.display());
        }
    }
    println!("Start Spotify to use the original client.");
    Ok(0)
}

fn print_status(st: &Status) {
    let label = match st.state {
        BackupState::Missing if st.spotx_patched => "patched by SpotX (no SpotRust backup yet)",
        BackupState::Missing => "not patched (no backup yet)",
        BackupState::Present => "not patched (backup ready)",
        BackupState::Patched => "patched",
        BackupState::PatchedWithoutBackup => "patched, backup missing",
    };
    println!("SpotRust {VERSION} · status");
    println!("  spotify   : {}", st.paths.dir.display());
    println!("  state     : {label}");
    if st.spotx_patched {
        println!(
            "  spotx     : detected ({})",
            if st.spotx_backup {
                "clean base available: Apps/xpui.bak"
            } else {
                "no Apps/xpui.bak - next patch applies on top"
            }
        );
    }
    println!(
        "  xpui.spa  : {} ({} entries, {} {})",
        human_size(st.spa_size),
        st.entries,
        st.js_entry.as_deref().unwrap_or("no js entry"),
        if st.js_entry.is_some() {
            format!("· {}", human_size(st.js_bytes as u64))
        } else {
            String::new()
        }
    );
    println!(
        "  backup    : {}",
        if st.backup_size > 0 {
            format!(
                "{} ({})",
                human_size(st.backup_size),
                st.paths.backup_spa().display()
            )
        } else {
            "none".to_string()
        }
    );
    println!(
        "  helper    : {}",
        if st.has_helper {
            "injected"
        } else {
            "not injected"
        }
    );
    if st.exe_found {
        let exe_state = if st.exe_applied == st.exe_total {
            format!("patched ({}/{})", st.exe_applied, st.exe_total)
        } else if st.exe_applied > 0 {
            format!(
                "partially patched ({}/{}, {} pending)",
                st.exe_applied, st.exe_total, st.exe_pending
            )
        } else if st.exe_pending > 0 {
            format!(
                "not patched (0/{}, {} pending)",
                st.exe_total, st.exe_pending
            )
        } else {
            format!("not patched (0/{} - patterns absent)", st.exe_total)
        };
        if st.dll.found {
            println!("  binary    : Spotify.dll {exe_state}");
        } else {
            println!("  exe       : Spotify.exe {exe_state}");
        }
        println!(
            "  exe backup: {}",
            if st.exe_backup_size > 0 {
                format!(
                    "{} ({})",
                    human_size(st.exe_backup_size),
                    st.paths.backup_exe().display()
                )
            } else {
                "none".to_string()
            }
        );
    } else {
        println!("  exe       : Spotify.exe not found");
    }
    if st.dll.found {
        println!(
            "  dll       : Spotify.dll {} · {} patches ({}/{}) · signatures pending: {}",
            st.dll.arch,
            if st.dll.healthy() {
                "patched"
            } else {
                "not fully patched"
            },
            st.dll.patches_applied,
            st.dll.patches_total,
            if st.dll.signature_files.is_empty() {
                "none".to_string()
            } else {
                st.dll.signature_files.join(", ")
            }
        );
    } else {
        println!("  dll       : Spotify.dll not found");
    }
}

fn cmd_status(cli: &Cli) -> Result<i32> {
    let paths = spotrust::paths::resolve_install_dir(cli.path.as_deref())?;
    let st = status(&paths)?;
    print_status(&st);
    Ok(0)
}

fn print_verify(v: &VerifyReport) {
    let mark = |b: bool| if b { "ok" } else { "FAIL" };
    println!("SpotRust {VERSION} · verify");
    println!(
        "  archive          : {} · {} entries · {} js · {} css",
        human_size(v.spa_size),
        v.entries,
        human_size(v.js_bytes as u64),
        human_size(v.css_bytes as u64)
    );
    println!("  marker in js     : {}", mark(v.marker_in_js));
    println!("  helper script    : {}", mark(v.helper_js));
    println!("  helper css       : {}", mark(v.helper_css));
    println!("  index.html links : {}", mark(v.index_links_helper));
    println!("  css rules        : {}", mark(v.css_has_rules));
    if v.exe_found {
        let label = if v.dll.found {
            "binary patches"
        } else {
            "exe patches"
        };
        println!(
            "  {:<17}: {} ({}/{})",
            label,
            mark(v.exe_applied == v.exe_total),
            v.exe_applied,
            v.exe_total
        );
    } else {
        println!("  exe patches      : n/a (Spotify.exe not found)");
    }
    if v.dll.found {
        println!(
            "  dll patches      : {} ({}/{})",
            mark(v.dll.patches_applied == v.dll.patches_total),
            v.dll.patches_applied,
            v.dll.patches_total
        );
        println!(
            "  dll signatures   : {}",
            if v.dll.signature_files.is_empty() {
                "ok (removed from checked files)".to_string()
            } else {
                format!("FAIL (still signed: {})", v.dll.signature_files.join(", "))
            }
        );
    } else {
        println!("  dll patches      : n/a (Spotify.dll not found)");
    }
    if v.spotx_patched {
        println!("  spotx patch      : detected");
    }
    let healthy = v.is_ok();
    let not_spotrust = !v.marker_in_js && !v.helper_js && !v.helper_css && !v.index_links_helper;
    println!(
        "  result           : {}",
        if healthy {
            "patched archive is healthy"
        } else if not_spotrust && v.spotx_patched {
            "not patched by SpotRust (SpotX patch detected)"
        } else if not_spotrust {
            "not patched by SpotRust"
        } else {
            "problems found"
        }
    );
}

fn cmd_verify(cli: &Cli) -> Result<i32> {
    let paths = spotrust::paths::resolve_install_dir(cli.path.as_deref())?;
    let report = verify(&paths)?;
    print_verify(&report);
    Ok(if report.is_ok() { 0 } else { 1 })
}

fn cmd_path(cli: &Cli) -> Result<i32> {
    let paths = spotrust::paths::resolve_install_dir(cli.path.as_deref())?;
    println!("{}", paths.dir.display());
    Ok(0)
}

const AUTOPATCH_TASK: &str = "SpotrustAutoPatch";
const DEFAULT_INTERVAL_MINUTES: u32 = 15;

fn cmd_update() -> Result<i32> {
    println!("SpotRust {VERSION} · update");
    match spotrust::selfupdate::self_update() {
        Ok(msg) => {
            ok_line(&msg);
            Ok(0)
        }
        Err(e) => {
            println!("  update failed: {e}");
            Ok(1)
        }
    }
}

fn update_stamp_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Spotrust").join("update-check.stamp")
}

/// VBScript launcher the scheduled task runs through `wscript.exe` (a GUI
/// subsystem program) so the console-subsystem spotrust.exe starts with a
/// hidden console window instead of flashing a console every interval.
fn hidden_launcher_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Spotrust").join("autopatch-hidden.vbs")
}

/// Quotes `text` as a VBScript string literal (`"` is doubled inside).
fn vbs_string(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn due_for_update_check() -> bool {
    let stamp = update_stamp_path();
    match std::fs::metadata(&stamp).and_then(|m| m.modified()) {
        Ok(modified) => modified
            .elapsed()
            .map(|age| age.as_secs() >= 24 * 60 * 60)
            .unwrap_or(true),
        Err(_) => true,
    }
}

fn mark_update_checked() {
    let stamp = update_stamp_path();
    if let Some(dir) = stamp.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&stamp, "checked\n");
}

fn schtasks(args: &[String]) -> std::result::Result<(), String> {
    let out = Command::new("schtasks")
        .args(args)
        .output()
        .map_err(|e| format!("could not run schtasks: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&out.stdout).to_string();
    }
    let msg = text
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("schtasks failed")
        .to_string();
    Err(msg)
}

fn register_autopatch(paths: &spotrust::SpotifyPaths, interval: u32) -> Result<i32> {
    let exe = std::env::current_exe()
        .map_err(|e| SpotrustError::Pool(format!("cannot locate current executable: {e}")))?;
    let interval = interval.clamp(1, 1440);
    let task_command = format!(
        "\"{}\" --path \"{}\" autopatch --update",
        exe.display(),
        paths.dir.display()
    );
    // Task Scheduler starts console programs with a visible console window for
    // interactive-token tasks. Run the check through a wscript.exe wrapper that
    // starts spotrust.exe with the window hidden (SW_HIDE, style 0).
    let launcher = hidden_launcher_path();
    if let Some(dir) = launcher.parent() {
        std::fs::create_dir_all(dir).map_err(|e| SpotrustError::io(dir, e))?;
    }
    let vbs = format!(
        "' Generated by SpotRust: run the autopatch check without a console window.\r\nSet sh = CreateObject(\"WScript.Shell\")\r\nsh.Run {}, 0, False\r\n",
        vbs_string(&task_command)
    );
    std::fs::write(&launcher, vbs).map_err(|e| SpotrustError::io(&launcher, e))?;
    let task_run = format!("wscript.exe //B //NoLogo \"{}\"", launcher.display());
    let args = vec![
        "/Create".into(),
        "/F".into(),
        "/SC".into(),
        "MINUTE".into(),
        "/MO".into(),
        interval.to_string(),
        "/TN".into(),
        AUTOPATCH_TASK.into(),
        "/TR".into(),
        task_run,
        "/RL".into(),
        "LIMITED".into(),
    ];
    match schtasks(&args) {
        Ok(()) => {
            ok_line(&format!(
                "autopatch task '{AUTOPATCH_TASK}' registered: every {interval} min -> {task_command} (hidden)"
            ));
            Ok(0)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&launcher);
            println!("  could not register the scheduled task: {e}");
            Ok(1)
        }
    }
}

fn unregister_autopatch() -> Result<i32> {
    let args = vec![
        "/Delete".into(),
        "/F".into(),
        "/TN".into(),
        AUTOPATCH_TASK.into(),
    ];
    match schtasks(&args) {
        Ok(()) => {
            let _ = std::fs::remove_file(hidden_launcher_path());
            ok_line(&format!("autopatch task '{AUTOPATCH_TASK}' removed"));
            Ok(0)
        }
        Err(e) => {
            println!("  no scheduled task '{AUTOPATCH_TASK}' to remove ({e})");
            Ok(0)
        }
    }
}

fn cmd_autopatch(cli: &Cli) -> Result<i32> {
    // Do not require Apps\xpui.spa here: the scheduled task must quietly do
    // nothing while Spotify is uninstalled or mid-update.
    let dir = match cli.path.as_deref() {
        Some(p) => p.to_path_buf(),
        None => spotrust::paths::default_install_dir()?,
    };
    let paths = spotrust::paths::SpotifyPaths::new(dir);
    if cli.uninstall_task {
        return unregister_autopatch();
    }
    if cli.install_task {
        let interval = cli.interval.unwrap_or(DEFAULT_INTERVAL_MINUTES);
        return register_autopatch(&paths, interval);
    }
    if cli.auto_update && due_for_update_check() {
        mark_update_checked();
        match spotrust::selfupdate::self_update() {
            Ok(msg) => println!("  {msg}"),
            Err(e) => println!("  update skipped: {e}"),
        }
    }
    if !paths.spa().is_file() {
        println!(
            "SpotRust {VERSION}: no Spotify client at {} — nothing to patch",
            paths.dir.display()
        );
        return Ok(0);
    }
    let before = verify(&paths)?;
    if before.is_ok() {
        println!("SpotRust {VERSION}: client is patched and healthy — nothing to do");
        return Ok(0);
    }
    let running = process_running("Spotify.exe");
    if running && !cli.force {
        println!(
            "SpotRust {VERSION}: patch pending but Spotify is running — retrying on the next run"
        );
        return Ok(0);
    }
    if running && cli.force {
        let _ = kill_process("Spotify.exe");
    }
    println!("SpotRust {VERSION}: client changed or not patched — applying patches");
    let opt = make_options(cli);
    let outcome = patch_with(&paths, &opt, |_| Ok(()))?;
    print_outcome(&outcome, cli);
    let after = verify(&paths)?;
    if after.is_ok() {
        ok_line("auto-patch verified: client is patched and healthy");
        Ok(0)
    } else {
        println!("  [!!] auto-patch verification failed — run `spotrust verify` for details");
        Ok(1)
    }
}

fn run(cli: Cli) -> Result<i32> {
    if cli.help {
        print!("{HELP}");
        return Ok(0);
    }
    if cli.version {
        println!("spotrust {VERSION}");
        return Ok(0);
    }
    let Some(command) = cli.command.as_deref() else {
        print!("{HELP}");
        return Ok(2);
    };
    match command {
        "patch" | "install" => cmd_patch(&cli),
        "restore" | "uninstall" => cmd_restore(&cli),
        "status" => cmd_status(&cli),
        "verify" | "check" => cmd_verify(&cli),
        "autopatch" => cmd_autopatch(&cli),
        "update" => cmd_update(),
        "path" => cmd_path(&cli),
        "help" => {
            print!("{HELP}");
            Ok(0)
        }
        "version" => {
            println!("spotrust {VERSION}");
            Ok(0)
        }
        other => Err(SpotrustError::Usage(format!(
            "unknown command '{other}' — run `spotrust help`"
        ))),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(msg) => {
            eprintln!("error: {msg}");
            eprintln!("run `spotrust help` for usage");
            std::process::exit(2);
        }
    };
    if let Some(limit) = cli.cache_limit
        && !(MIN_CACHE_LIMIT..=MAX_CACHE_LIMIT).contains(&limit)
        && cli.command.as_deref() == Some("patch")
    {
        eprintln!(
            "note: --cache-limit clamped to {}-{} MB",
            MIN_CACHE_LIMIT, MAX_CACHE_LIMIT
        );
    }
    let show_usage = cli.help;
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            if show_usage {
                print!("{HELP}");
                std::process::exit(0);
            }
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
