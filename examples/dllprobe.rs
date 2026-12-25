//! Developer probe: prints where the DLL-layer locators find their patch
//! sites in a given `Spotify.dll`.
//!
//! `cargo run --example dllprobe -- <path to Spotify.dll>`

use std::fs;

use spotrust::dllpatch;
use spotrust::pe::PeInfo;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: dllprobe <Spotify.dll | install dir> [apply]");
    let mode = args.next();
    if mode.as_deref() == Some("restore") {
        let paths = spotrust::paths::SpotifyPaths::new(&path);
        let restored = dllpatch::restore(&paths).expect("restore dll layer");
        println!("restored={restored}");
        return;
    }
    if mode.as_deref() == Some("inspect") {
        let paths = spotrust::paths::SpotifyPaths::new(&path);
        let st = dllpatch::inspect(&paths).expect("inspect dll layer");
        println!(
            "found={} arch={} patches={}/{} healthy={} backup_present={} signature_files={:?} checked={:?} skipped={:?}",
            st.found,
            st.arch,
            st.patches_applied,
            st.patches_total,
            st.healthy(),
            st.backup_present,
            st.signature_files,
            st.checked_files,
            st.skipped
        );
        return;
    }
    if mode.as_deref() == Some("apply") {
        let paths = spotrust::paths::SpotifyPaths::new(&path);
        let report = dllpatch::apply(&paths).expect("apply dll layer");
        println!(
            "found={} applied={:?} already={:?}",
            report.found, report.applied, report.already
        );
        for (name, reason) in &report.skipped {
            println!("  skipped {name}: {reason}");
        }
        println!(
            "backup_created={} backup_present={} signatures_removed={:?} signatures_already={:?}",
            report.backup_created,
            report.backup_present,
            report.signatures_removed,
            report.signatures_already
        );
        return;
    }
    let bytes = fs::read(&path).expect("read dll");
    let pe = PeInfo::parse(&bytes).expect("parse pe");
    println!(
        "arch={:?} image_base=0x{:X} sections={} exception_table={}",
        pe.arch,
        pe.image_base,
        pe.sections.len(),
        pe.exception_table.is_some()
    );
    for section in &pe.sections {
        println!(
            "  {:<10} va=0x{:08X} vsize=0x{:08X} raw=0x{:08X} rsize=0x{:08X}",
            section.name,
            section.virtual_address,
            section.virtual_size,
            section.raw_ptr,
            section.raw_size
        );
    }
    for (name, result) in dllpatch::locate_all(&bytes, &pe) {
        match result {
            Ok(list) => {
                for p in list {
                    println!(
                        "OK   {name:<20} offset=0x{:08X} original={} patched={} already={}",
                        p.offset,
                        hex(&p.original),
                        hex(&p.patched),
                        p.already
                    );
                }
            }
            Err(e) => println!("FAIL {name:<20} {e}"),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
