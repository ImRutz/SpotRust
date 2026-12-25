//! The `Spotify.dll` layer: semantic binary patches for modern Spotify builds.
//!
//! Mirrors SpotX's DLL patch family for x64 builds:
//!
//! * `reset_dll_sign` - turn the crash-reporter "Check failed:" handler into a
//!   plain `return true` (6 bytes).
//! * `block_slots` - force the ad-slot "disabled" branch of the
//!   `slot_is_disabled` playback-setting predicate (3 bytes).
//! * `crossfade_music_ads` - point the `MusicAdsInserter` "ad:" gate at the
//!   shared "not an ad" getter (8-byte pointer).
//! * `crossfade_setting` - make the crossfade playback setting read as enabled
//!   in every player (5-byte call stub).
//! * `crossfade_cutoff` - neutralise the crossfade cutoff store (7-byte NOP).
//!
//! Like the exe patches these are length-preserving. Because several of them
//! call a function at a time or touch interior bytes of an instruction, the
//! Authenticode signature of `Spotify.dll`, `Spotify.exe` and `chrome_elf.dll`
//! would no longer verify, so its directory entry is zeroed after patching
//! (the same thing SpotX's `Reset-Dll-Sign` / `Remove-Signature-FromFiles` do).
//! Originals are kept as `<file>.spotrust.bak` and `restore` reverses all of
//! it byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use fancy_regex::RegexBuilder;

use crate::error::{Result, SpotrustError};
use crate::paths::SpotifyPaths;
use crate::pe::{
    Arch, ExceptionTable, PeInfo, Section, find_bytes_in, find_function_range_x64,
    find_masked_bytes, find_rip_lea_refs, i32_at, match_bytes, match_masked, u32_at,
};

/// The native library this layer patches.
pub const DLL_FILE: &str = "Spotify.dll";

/// Files whose Authenticode signature is removed once the DLL layer runs.
const SIGN_TARGETS: [&str; 3] = ["Spotify.dll", "Spotify.exe", "chrome_elf.dll"];

pub const PATCH_NAMES: [&str; 5] = [
    "reset_dll_sign",
    "block_slots",
    "crossfade_music_ads",
    "crossfade_setting",
    "crossfade_cutoff",
];

/// A located, length-preserving patch.
#[derive(Debug, Clone)]
pub struct Located {
    pub name: &'static str,
    pub offset: usize,
    pub original: Vec<u8>,
    pub patched: Vec<u8>,
    pub already: bool,
}

/// Outcome of one `apply()` run on the DLL layer.
#[derive(Debug, Clone, Default)]
pub struct DllReport {
    pub found: bool,
    pub applied: Vec<String>,
    pub already: Vec<String>,
    pub skipped: Vec<(String, String)>,
    pub backup_created: bool,
    pub backup_present: bool,
    pub signatures_removed: Vec<String>,
    pub signatures_already: Vec<String>,
}

/// Read-only state of the DLL layer, used by `status` and `verify`.
#[derive(Debug, Clone, Default)]
pub struct DllStatus {
    pub found: bool,
    pub arch: String,
    pub patches_applied: usize,
    pub patches_total: usize,
    pub skipped: Vec<(String, String)>,
    pub backup_present: bool,
    /// Existing sign-target files that still carry an Authenticode signature.
    pub signature_files: Vec<String>,
    /// Existing sign-target files that were checked.
    pub checked_files: Vec<String>,
}

impl DllStatus {
    pub fn healthy(&self) -> bool {
        self.found && self.patches_applied == self.patches_total && self.signature_files.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

fn hexb(spec: &str) -> Vec<u8> {
    spec.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).expect("static hex constant"))
        .collect()
}

fn hex_upper(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02X}");
    }
    out
}

fn function_range(data: &[u8], pe: &PeInfo, rva: u64) -> Option<(u64, u64)> {
    let table: &ExceptionTable = pe.exception_table.as_ref()?;
    let text = pe.code_section()?;
    find_function_range_x64(
        data,
        table,
        rva,
        u64::from(text.virtual_address),
        u64::from(text.raw_size),
    )
}

/// Unique string anchor anywhere in the file (`Get-UniqueBinaryAnchor`).
/// Returns `(file_offset, rva)`.
fn unique_code_anchor(
    data: &[u8],
    pe: &PeInfo,
    text: &str,
) -> std::result::Result<(usize, u64), String> {
    let needle = text.as_bytes();
    let first = find_bytes_in(data, needle, 0, data.len())
        .ok_or_else(|| format!("anchor was not found: {text}"))?;
    if find_bytes_in(data, needle, first + 1, data.len() - first - 1).is_some() {
        return Err(format!("anchor is not unique: {text}"));
    }
    let rva = pe
        .rva_from_offset(first as u64)
        .ok_or_else(|| format!("anchor RVA was not found: {text}"))?;
    Ok((first, rva))
}

// ---------------------------------------------------------------------------
// reset_dll_sign
// ---------------------------------------------------------------------------

/// Locates the "Check failed:" crash-report handler: unique string anchor,
/// unique rip-relative reference, and its single `.pdata` runtime function.
fn locate_reset_dll_sign(data: &[u8], pe: &PeInfo) -> std::result::Result<Located, String> {
    let text = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    if pe.exception_table.is_none() {
        return Err("PE exception directory (.pdata) not found".into());
    }
    let (anchor_offset, anchor_rva) =
        unique_code_anchor(data, pe, "Check failed: sep_pos != std::wstring::npos.")?;
    if pe.rva_from_offset(anchor_offset as u64) != Some(anchor_rva) {
        return Err("anchor RVA mismatch".into());
    }
    let mut refs = find_rip_lea_refs(
        data,
        text.raw_ptr as usize,
        text.raw_size as usize,
        anchor_rva,
        &pe.sections,
    );
    refs.sort_unstable();
    refs.dedup();
    if refs.is_empty() {
        return Err("no rip-relative reference to the crash-report anchor".into());
    }
    let mut functions: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for r in &refs {
        let rva = pe
            .rva_from_offset(*r as u64)
            .ok_or_else(|| "reference offset outside sections".to_string())?;
        let range = function_range(data, pe, rva).ok_or_else(|| {
            "crash-report handler runtime function not found in .pdata".to_string()
        })?;
        functions.insert(range.0, range);
    }
    if functions.len() != 1 {
        return Err(format!(
            "expected one crash-report handler runtime function, found {}",
            functions.len()
        ));
    }
    let (start_rva, end_rva) = functions.into_values().next().unwrap();
    let patched = hexb("B8 01 00 00 00 C3");
    if end_rva - start_rva < patched.len() as u64 {
        return Err("crash-report handler runtime function is too small".into());
    }
    let offset = pe
        .offset_from_rva(start_rva)
        .ok_or_else(|| "crash-report handler start is not file-backed".to_string())?
        as usize;
    if offset + patched.len() > data.len() {
        return Err("crash-report handler is outside the file".into());
    }
    let already = match_bytes(data, offset, &patched);
    let first = data[offset];
    if !already
        && !(first == 0x48 || first == 0x40 || first == 0x55 || (0x53..=0x57).contains(&first))
    {
        return Err(format!(
            "unexpected crash-report handler prologue at 0x{offset:X}"
        ));
    }
    Ok(Located {
        name: "reset_dll_sign",
        offset,
        original: data[offset..offset + patched.len()].to_vec(),
        patched,
        already,
    })
}

// ---------------------------------------------------------------------------
// block_slots
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cond {
    Je,
    Jne,
    Jmp,
}

/// Reads a relative branch at `offset` and returns `(next_instruction_offset,
/// target_offset)`. A far jump (`E9`) is only accepted for `Jmp`.
fn read_x64_relative_branch(
    data: &[u8],
    offset: usize,
    cond: Cond,
    limit: usize,
) -> Option<(usize, usize)> {
    let b0 = *data.get(offset)?;
    let short_op = match cond {
        Cond::Je => Some(0x74u8),
        Cond::Jne => Some(0x75u8),
        Cond::Jmp => Some(0xEBu8),
    };
    if Some(b0) == short_op {
        if offset + 2 > limit {
            return None;
        }
        let disp = data[offset + 1] as i8 as isize;
        return Some((offset + 2, (offset as isize + 2 + disp) as usize));
    }
    let near_ops: Option<(u8, u8)> = match cond {
        Cond::Je => Some((0x0F, 0x84)),
        Cond::Jne => Some((0x0F, 0x85)),
        Cond::Jmp => Some((0x0F, 0x8B)),
    };
    if let Some((p0, p1)) = near_ops
        && b0 == p0
        && data.get(offset + 1) == Some(&p1)
    {
        if offset + 6 > limit {
            return None;
        }
        let disp = i32_at(data, offset + 2) as isize;
        return Some((offset + 6, (offset as isize + 6 + disp) as usize));
    }
    if cond == Cond::Jmp && b0 == 0xE9 {
        if offset + 5 > limit {
            return None;
        }
        let disp = i32_at(data, offset + 1) as isize;
        return Some((offset + 5, (offset as isize + 5 + disp) as usize));
    }
    None
}

#[derive(Debug, Clone, Copy)]
enum BrField {
    CmpRcxBl,
    MovAlRcx,
    CmpRdiBl,
}

/// Reads an inline stack/register field access: `[reg+disp8]` or `[reg+disp32]`.
fn read_x64_block_slots_field(data: &[u8], offset: usize, field: BrField) -> Option<(i64, usize)> {
    let limit = data.len();
    match field {
        BrField::CmpRcxBl => {
            if match_bytes(data, offset, &[0x38, 0x59]) && offset + 3 <= limit {
                return Some((data[offset + 2] as i16 as i64, offset + 3));
            }
            if match_bytes(data, offset, &[0x38, 0x99]) && offset + 6 <= limit {
                return Some((i32_at(data, offset + 2) as i64, offset + 6));
            }
        }
        BrField::MovAlRcx => {
            if match_bytes(data, offset, &[0x8A, 0x41]) && offset + 3 <= limit {
                return Some((data[offset + 2] as i16 as i64, offset + 3));
            }
            if match_bytes(data, offset, &[0x8A, 0x81]) && offset + 6 <= limit {
                return Some((i32_at(data, offset + 2) as i64, offset + 6));
            }
        }
        BrField::CmpRdiBl => {
            if match_bytes(data, offset, &[0x38, 0x5F]) && offset + 3 <= limit {
                return Some((data[offset + 2] as i16 as i64, offset + 3));
            }
            if match_bytes(data, offset, &[0x38, 0x9F]) && offset + 6 <= limit {
                return Some((i32_at(data, offset + 2) as i64, offset + 6));
            }
        }
    }
    None
}

/// `Get-SettingKeyReferences` on x64: rip-relative `lea` references to the
/// NUL-terminated key.
fn x64_setting_key_references(
    data: &[u8],
    pe: &PeInfo,
    key: &str,
) -> std::result::Result<Vec<usize>, String> {
    let code = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    let mut needle = key.as_bytes().to_vec();
    needle.push(0);
    let first = find_bytes_in(data, &needle, 0, data.len())
        .ok_or_else(|| format!("{key} key was not found"))?;
    if find_bytes_in(data, &needle, first + 1, data.len() - first - 1).is_some() {
        return Err(format!("{key} key is not unique"));
    }
    let rva = pe
        .rva_from_offset(first as u64)
        .ok_or_else(|| format!("{key} key RVA was not found"))?;
    let start = code.raw_ptr as usize;
    let size = code.raw_size as usize;
    Ok(find_rip_lea_refs(data, start, size, rva, &pe.sections))
}

fn minus_128(v: u8) -> i16 {
    i16::from(v) ^ 0x80
}

/// `Find-X64BlockSlotsPredicateInfo`: parses the validator function's prologue,
/// branch sequence and tail. Returns `(patch_offset, original_bytes, patched_bytes, already)`.
fn x64_block_slots_predicate_info(
    data: &[u8],
    pe: &PeInfo,
    text: &Section,
    code_offset: usize,
    function_end: usize,
) -> Option<(usize, Vec<u8>, Vec<u8>, bool)> {
    let text_end = (text.raw_ptr + text.raw_size) as usize;
    if function_end > text_end || function_end > data.len() || function_end <= code_offset {
        return None;
    }

    // Compact shape: `mov rbx, rcx; sub rsp, 20h; ...` (opcode 5B instead of
    // the 57/5F push/pop pair). The field offsets are fixed in this form.
    // The compact form is matched against the function's own hex string, so
    // build the pattern from the hex text directly (no spaces).
    let compact_pattern = concat!(
        r"^4053 4883EC20 80B9D900000000 (488BD9|EB2390) 7408 8A81D8000000 EB1A 80797800 7412 ",
        r"E8.{8} 84C0 7505 384370 7404 B001 EB02 32C0 4883C420 5BC3$"
    )
    .replace(' ', "");
    let function_hex = hex_upper(&data[code_offset..function_end]);
    if function_end - code_offset == 0x3A
        && let Ok(re) = RegexBuilder::new(&compact_pattern).build()
        && let Ok(Some(caps)) = re.captures(&function_hex)
        && let Some(g) = caps.get(1)
    {
        let helper = code_offset as isize + 0x25 + i32_at(data, code_offset + 0x21) as isize;
        if helper >= text.raw_ptr as isize && helper < text_end as isize {
            let at_original =
                g.start() / 2 == 0x0D && &function_hex[g.start()..g.end()] == "488BD9";
            return Some((
                code_offset + 0x0D,
                hexb("48 8B D9"),
                hexb("EB 23 90"),
                !at_original,
            ));
        }
    }

    // General shape.
    let prologue = hexb("48 89 5C 24 00 57 48 83 EC 00 32 DB");
    let prologue_mask = hexb("FF FF FF FF 00 FF FF FF FF 00 FF FF");
    if !match_masked(data, code_offset, &prologue, &prologue_mask) {
        return None;
    }
    let save_disp = data[code_offset + 4];
    let stack_frame = data[code_offset + 9];
    if stack_frame == 0 {
        return None;
    }
    let patch_offset = code_offset + prologue.len();
    let original_patch = hexb("48 8B F9");
    let state_patched = if match_bytes(data, patch_offset, &original_patch) {
        false
    } else if patch_offset + 3 <= function_end
        && data[patch_offset] == 0xEB
        && data[patch_offset + 2] == 0x90
    {
        true
    } else {
        return None;
    };

    let mut cursor = patch_offset + 3;
    let (flag_value, next) = read_x64_block_slots_field(data, cursor, BrField::CmpRcxBl)?;
    if !(0..=0xFF).contains(&flag_value) {
        return None;
    }
    cursor = next;
    let (gate_next, gate_target) = read_x64_relative_branch(data, cursor, Cond::Je, function_end)?;
    if gate_target != cursor {
        return None;
    }
    cursor = gate_next;
    let (value_field, next) = read_x64_block_slots_field(data, cursor, BrField::MovAlRcx)?;
    cursor = next;
    let (to_epilogue_next, to_epilogue_target) =
        read_x64_relative_branch(data, cursor, Cond::Jmp, function_end)?;
    if to_epilogue_target != cursor {
        return None;
    }
    cursor = to_epilogue_next;
    let (gate_field, next) = read_x64_block_slots_field(data, cursor, BrField::CmpRcxBl)?;
    cursor = next;
    let (gate_to_false_next, gate_to_false_target) =
        read_x64_relative_branch(data, cursor, Cond::Je, function_end)?;
    if gate_to_false_target != cursor {
        return None;
    }
    cursor = gate_to_false_next;
    if cursor + 5 > function_end || data[cursor] != 0xE8 {
        return None;
    }
    let call_rva = pe.rva_from_offset(cursor as u64)?;
    let helper_target = (call_rva as i64 + 5 + i32_at(data, cursor + 1) as i64) as u64;
    if helper_target < u64::from(text.virtual_address)
        || helper_target >= u64::from(text.virtual_address) + u64::from(text.raw_size)
    {
        return None;
    }
    cursor += 5;
    if !match_bytes(data, cursor, &[0x84, 0xC0]) {
        return None;
    }
    cursor += 2;
    let (helper_to_true_next, helper_to_true_target) =
        read_x64_relative_branch(data, cursor, Cond::Jne, function_end)?;
    if helper_to_true_target != cursor {
        return None;
    }
    cursor = helper_to_true_next;
    let (fallback_field, next) = read_x64_block_slots_field(data, cursor, BrField::CmpRdiBl)?;
    cursor = next;
    let (fallback_to_false_next, fallback_to_false_target) =
        read_x64_relative_branch(data, cursor, Cond::Je, function_end)?;
    if fallback_to_false_target != cursor {
        return None;
    }
    cursor = fallback_to_false_next;
    let set_true_offset = cursor;
    if helper_to_true_target != set_true_offset || !match_bytes(data, cursor, &[0xB3, 0x01]) {
        return None;
    }
    cursor += 2;
    let return_false_offset = cursor;
    if gate_to_false_target != return_false_offset
        || fallback_to_false_target != return_false_offset
        || !match_bytes(data, cursor, &[0x8A, 0xC3])
    {
        return None;
    }
    cursor += 2;
    let epilogue_offset = cursor;
    if to_epilogue_target != epilogue_offset {
        return None;
    }
    let epilogue = hexb("48 8B 5C 24 00 48 83 C4 00 5F C3");
    let epilogue_mask = hexb("FF FF FF FF 00 FF FF FF 00 FF FF");
    if epilogue_offset + epilogue.len() > function_end
        || !match_masked(data, epilogue_offset, &epilogue, &epilogue_mask)
    {
        return None;
    }
    let restore_disp = data[epilogue_offset + 4];
    let restore_frame = data[epilogue_offset + 8];
    if restore_frame != stack_frame
        || i16::from(restore_disp) != i16::from(save_disp) + i16::from(stack_frame) + 8
    {
        return None;
    }
    cursor = epilogue_offset + epilogue.len();
    let tail_length = function_end - cursor;
    if tail_length > 16
        || !data[cursor..function_end]
            .iter()
            .all(|&b| b == 0x90 || b == 0xCC)
    {
        return None;
    }
    let _ = (flag_value, value_field, gate_field, fallback_field);
    let jump_disp = return_false_offset as i64 - (patch_offset as i64 + 2);
    if !(0..=0x7F).contains(&jump_disp) {
        return None;
    }
    let patched = vec![0xEB, jump_disp as u8, 0x90];
    if state_patched && !match_bytes(data, patch_offset, &patched) {
        return None;
    }
    Some((patch_offset, original_patch, patched, state_patched))
}

fn x64_block_slots_predicate(
    data: &[u8],
    pe: &PeInfo,
    text: &Section,
    target_rva: u64,
) -> Option<(usize, Vec<u8>, Vec<u8>, bool)> {
    let (begin, end) = function_range(data, pe, target_rva)?;
    if begin != target_rva || end <= begin {
        return None;
    }
    let function_size = end - begin;
    if !(0x20..=0x100).contains(&function_size) {
        return None;
    }
    let raw = pe.offset_from_rva(begin)? as usize;
    let function_end = raw + function_size as usize;
    if function_end > data.len() {
        return None;
    }
    // Newer MSVC builds start the function with `endbr64`.
    let mut code_offset = raw;
    if match_bytes(data, code_offset, &[0xF3, 0x0F, 0x1E, 0xFA]) {
        code_offset += 4;
    }
    x64_block_slots_predicate_info(data, pe, text, code_offset, function_end)
}

/// `Find-X64BlockSlotsSemanticFunction`: walks every `mov edx, <enum>; call
/// <predicate>` preceded by a validated `cmp/enum` branch and returns the one
/// real usage site.
#[allow(clippy::too_many_arguments)]
fn locate_block_slots(data: &[u8], pe: &PeInfo) -> std::result::Result<Located, String> {
    let text = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    if pe.exception_table.is_none() {
        return Err("PE exception directory (.pdata) not found".into());
    }
    let text_start = text.raw_ptr as usize;
    let text_end = text_start + text.raw_size as usize;
    if text_end > data.len() {
        return Err("code section exceeds the file".into());
    }

    let mut anchor_refs = x64_setting_key_references(data, pe, "slot_is_disabled")?;
    anchor_refs.sort_unstable();
    anchor_refs.dedup();
    if anchor_refs.is_empty() {
        return Err("slot_is_disabled code reference was not found".into());
    }

    let mut mapper_functions: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for r in &anchor_refs {
        let rva = pe
            .rva_from_offset(*r as u64)
            .ok_or_else(|| "slot_is_disabled reference RVA was not found".to_string())?;
        let range = function_range(data, pe, rva)
            .ok_or_else(|| "slot_is_disabled mapper function was not found".to_string())?;
        let size = range.1 - range.0;
        if !(0x100..=0x4000).contains(&size) {
            return Err("Unexpected slot_is_disabled mapper function size".into());
        }
        mapper_functions.insert(range.0, range);
    }
    if mapper_functions.len() != 1 {
        return Err(format!(
            "Expected one slot_is_disabled mapper function, found {}",
            mapper_functions.len()
        ));
    }
    let (mapper_start, mapper_end) = mapper_functions.into_values().next().unwrap();
    let mapper_offset = pe
        .offset_from_rva(mapper_start)
        .ok_or_else(|| "slot_is_disabled mapper offset was not found".to_string())?
        as usize;
    let enum_value = x64_mapper_enum(
        data,
        pe,
        mapper_offset,
        mapper_end - mapper_start,
        &anchor_refs,
    )?;
    let enum_bytes = enum_value.to_le_bytes();

    struct Pattern {
        bytes: &'static [u8],
        mask: &'static [u8],
        branch_offset: usize,
        enum_offset: usize,
    }
    // `call predicate; test al, al; jne rel8/rel32; mov edx, <enum>`.
    const PATTERNS: [Pattern; 2] = [
        Pattern {
            bytes: &[0xE8, 0, 0, 0, 0, 0x84, 0xC0, 0x75, 0, 0xBA, 0, 0, 0, 0],
            mask: &[0xFF, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0xFF, 0, 0, 0, 0],
            branch_offset: 7,
            enum_offset: 10,
        },
        Pattern {
            bytes: &[
                0xE8, 0, 0, 0, 0, 0x84, 0xC0, 0x0F, 0x85, 0, 0, 0, 0, 0xBA, 0, 0, 0, 0,
            ],
            mask: &[
                0xFF, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0xFF, 0, 0, 0, 0,
            ],
            branch_offset: 7,
            enum_offset: 14,
        },
    ];

    let mut validated: BTreeMap<u64, (usize, Vec<u8>, Vec<u8>, bool)> = BTreeMap::new();
    for pat in &PATTERNS {
        let mut search = text_start;
        while let Some(call_offset) =
            find_masked_bytes(data, pat.bytes, pat.mask, search, text_end - search)
        {
            search = call_offset + 1;
            if call_offset + pat.enum_offset + 4 > text_end {
                continue;
            }
            if !match_bytes(data, call_offset + pat.enum_offset, &enum_bytes) {
                continue;
            }
            let Some(caller_rva) = pe.rva_from_offset(call_offset as u64) else {
                continue;
            };
            let Some(caller_range) = function_range(data, pe, caller_rva) else {
                continue;
            };
            let branch_offset = call_offset + pat.branch_offset;
            let Some((_, target_offset)) =
                read_x64_relative_branch(data, branch_offset, Cond::Jne, text_end)
            else {
                continue;
            };
            let Some(target_rva) = pe.rva_from_offset(target_offset as u64) else {
                continue;
            };
            if target_rva < caller_range.0 || target_rva >= caller_range.1 {
                continue;
            }
            let Some(call_next_rva) = pe.rva_from_offset((call_offset + 5) as u64) else {
                continue;
            };
            let target = (call_next_rva as i64 + i64::from(i32_at(data, call_offset + 1))) as u64;
            let Some(predicate) = x64_block_slots_predicate(data, pe, text, target) else {
                continue;
            };
            validated.entry(target).or_insert(predicate);
        }
    }
    if validated.is_empty() {
        return Err("block_slots semantic function was not found".into());
    }
    if validated.len() != 1 {
        return Err(format!(
            "Expected one block_slots semantic function, found {}",
            validated.len()
        ));
    }
    let (offset, original, patched, already) = validated.into_values().next().unwrap();
    Ok(Located {
        name: "block_slots",
        offset,
        original,
        patched,
        already,
    })
}

/// `Get-X64BlockSlotsMapperEnumValue`: derives the enum value that stands for
/// "disabled" from the `slot_is_disabled` mapper function's string cases.
fn x64_mapper_enum(
    data: &[u8],
    _pe: &PeInfo,
    mapper_offset: usize,
    mapper_size: u64,
    anchor_refs: &[usize],
) -> std::result::Result<u32, String> {
    let mapper_end = mapper_offset + mapper_size as usize;
    if mapper_end <= mapper_offset || mapper_end > data.len() {
        return Err("slot_is_disabled mapper range is invalid".into());
    }

    struct StringCase {
        prefix_len: usize,
        pattern: Vec<u8>,
        mask: Vec<u8>,
        target_mode: bool,
    }
    let string_cases = [
        StringCase {
            prefix_len: 20,
            pattern: hexb(
                "0F 57 C0 0F 11 02 48 89 7A 10 48 89 7A 18 41 B8 10 00 00 00 48 8D 15 00 00 00 00",
            ),
            mask: hexb(
                "FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF 00 00 00 00",
            ),
            target_mode: true,
        },
        StringCase {
            prefix_len: 18,
            pattern: hexb(
                "0F 57 C0 0F 11 02 48 89 7A 10 48 89 7A 18 44 8D 41 0F 48 8D 15 00 00 00 00",
            ),
            mask: hexb(
                "FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF 00 00 00 00",
            ),
            target_mode: false,
        },
    ];
    let mov_ecx_r8d = [0x41u8, 0x8B, 0xC8];
    let cmp_r8d8 = [0x41u8, 0x83, 0xF8];
    let cmp_r8d32 = [0x41u8, 0x81, 0xF8];
    let mut values: BTreeSet<u32> = BTreeSet::new();

    for anchor in anchor_refs {
        if *anchor + 7 > mapper_end {
            continue;
        }
        for string_case in &string_cases {
            if *anchor < mapper_offset + string_case.prefix_len {
                continue;
            }
            let case_offset = anchor - string_case.prefix_len;
            if case_offset < mapper_offset
                || !match_masked(data, case_offset, &string_case.pattern, &string_case.mask)
            {
                continue;
            }

            let mut dispatches: Vec<(usize, bool, bool)> = Vec::new();
            if string_case.target_mode {
                for branch in mapper_offset..case_offset {
                    let op = data[branch];
                    let (on_equal, target) =
                        if (op == 0x74 || op == 0x75) && branch + 2 <= mapper_end {
                            (
                                op == 0x74,
                                (branch as i64 + 2 + i64::from(data[branch + 1] as i8)) as usize,
                            )
                        } else if op == 0x0F
                            && branch + 6 <= mapper_end
                            && (data[branch + 1] == 0x84 || data[branch + 1] == 0x85)
                        {
                            (
                                data[branch + 1] == 0x84,
                                (branch as i64 + 6 + i64::from(i32_at(data, branch + 2))) as usize,
                            )
                        } else {
                            continue;
                        };
                    if target == case_offset {
                        dispatches.push((branch, on_equal, true));
                    }
                }
            } else {
                let found = if case_offset >= mapper_offset + 6
                    && data[case_offset - 6] == 0x0F
                    && (data[case_offset - 5] == 0x84 || data[case_offset - 5] == 0x85)
                {
                    Some((
                        case_offset - 6,
                        data[case_offset - 5] == 0x84,
                        case_offset as i64 + i64::from(i32_at(data, case_offset - 4)),
                    ))
                } else if case_offset >= mapper_offset + 2
                    && (data[case_offset - 2] == 0x74 || data[case_offset - 2] == 0x75)
                {
                    Some((
                        case_offset - 2,
                        data[case_offset - 2] == 0x74,
                        case_offset as i64 + i64::from(data[case_offset - 1] as i8),
                    ))
                } else {
                    None
                };
                let Some((branch, on_equal, target)) = found else {
                    continue;
                };
                if target < mapper_offset as i64
                    || target >= mapper_end as i64
                    || target == case_offset as i64
                {
                    continue;
                }
                dispatches.push((branch, on_equal, false));
            }

            for (branch, branch_on_equal, match_taken) in dispatches {
                let selects_equality = branch_on_equal == match_taken;
                if selects_equality
                    && branch >= mapper_offset + 4
                    && match_bytes(data, branch - 4, &cmp_r8d8)
                {
                    let v = data[branch - 1] as i8 as i64;
                    if v > 0 && v <= 0x3FF {
                        values.insert(v as u32);
                    }
                }
                if selects_equality
                    && branch >= mapper_offset + 7
                    && match_bytes(data, branch - 7, &cmp_r8d32)
                {
                    let v = u32_at(data, branch - 4);
                    if v > 0 && v <= 0x3FF {
                        values.insert(v);
                    }
                }
                let sequence_start = mapper_offset.max(branch.saturating_sub(0x100));
                for candidate in sequence_start..branch {
                    if match_bytes(data, candidate, &mov_ecx_r8d) {
                        for v in x64_block_slots_sequence_enums(
                            data,
                            candidate + mov_ecx_r8d.len(),
                            branch,
                            match_taken,
                        ) {
                            values.insert(v);
                        }
                    }
                }
            }
        }
    }

    if values.len() != 1 {
        return Err(format!(
            "Expected one slot_is_disabled enum value, found {}",
            values.len()
        ));
    }
    Ok(*values.iter().next().unwrap())
}

/// `Find-X64BlockSlotsSequenceEnums`: enumerates `sub enum / cmp / conditional
/// jump` comparisons that feed a dispatch branch.
fn x64_block_slots_sequence_enums(
    data: &[u8],
    mut offset: usize,
    branch_offset: usize,
    match_taken: bool,
) -> Vec<u32> {
    let mut candidates: Vec<u32> = (1..=0x3FF).collect();
    let mut subtracted: i64 = 0;
    let mut zero_for_value: Option<i64> = None;
    while offset <= branch_offset && offset + 6 <= data.len() {
        let opcode = data[offset];
        let operand = data[offset + 1];
        if (opcode == 0x83 || opcode == 0x81) && (operand == 0xE9 || operand == 0xF9) {
            let immediate = if opcode == 0x83 {
                i64::from(data[offset + 2] as i8)
            } else {
                i64::from(i32_at(data, offset + 2))
            };
            zero_for_value = Some(subtracted + immediate);
            if operand == 0xE9 {
                subtracted = zero_for_value.unwrap();
            }
            offset += if opcode == 0x83 { 3 } else { 6 };
            continue;
        }
        let (jump_on_equal, length) = if opcode == 0x74 || opcode == 0x75 {
            (opcode == 0x74, 2usize)
        } else if opcode == 0x0F && (operand == 0x84 || operand == 0x85) && offset + 6 <= data.len()
        {
            (operand == 0x84, 6usize)
        } else {
            break;
        };
        let Some(zero) = zero_for_value else { break };
        let must_equal = jump_on_equal == (offset == branch_offset && match_taken);
        candidates.retain(|v| (i64::from(*v) == zero) == must_equal);
        if offset == branch_offset || candidates.is_empty() {
            return candidates;
        }
        offset += length;
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// crossfade_music_ads
// ---------------------------------------------------------------------------

/// `Find-MusicAdsInserterPatchLocation` (x64): the `ad:` gate slot of the
/// `MusicAdsInserter` vtable is pointed at the shared "not an ad" getter.
fn locate_music_ads(data: &[u8], pe: &PeInfo) -> std::result::Result<Located, String> {
    if pe.arch != Arch::X64 {
        return Err("MusicAdsInserter locator currently supports x64 builds only".into());
    }
    let text = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    // The MusicAdsInserter vtables live in `.rdata`.
    let data_sec = pe
        .section_by_name(".rdata")
        .ok_or_else(|| "crossfade data section was not found".to_string())?;
    let reloc = pe
        .section_by_name(".reloc")
        .ok_or_else(|| "base relocation section was not found".to_string())?;
    if pe.section_by_name(".sxcfade").is_some() {
        return Err("Unexpected .sxcfade section in x64 DLL".into());
    }
    let text_start = text.raw_ptr as usize;
    let text_end = text_start + text.raw_size as usize;
    let data_start = data_sec.raw_ptr as usize;
    if (data_sec.raw_ptr % 8) != 0 || text_end > data.len() || text_end > data_start {
        return Err("Invalid x64 crossfade data section".into());
    }
    let data_end = data_start + data_sec.raw_size as usize;
    if data_end > data.len() {
        return Err("Invalid x64 crossfade data section".into());
    }
    let reloc_start = reloc.raw_ptr as usize;
    let reloc_end = reloc_start + reloc.raw_size as usize;
    if reloc_end > data.len() {
        return Err("Invalid x64 base relocation section".into());
    }
    let stage = hexb("B8 0A 00 00 00 C3");
    let getter = hexb("8A 41 10 C3");
    let code = (pe.image_base + u64::from(text.virtual_address)) as i64;
    let limit = code + i64::from(text.raw_size);

    let mut gate: Option<usize> = None;
    let mut cursor = data_start;
    while let Some(anchor) = find_bytes_in(data, b"ad:\0", cursor, data_end - cursor) {
        cursor = anchor + 4;
        let start = ((anchor & !7usize).saturating_sub(0x400)).max(data_start);
        let stop = (anchor + 0x400).min(data_end);
        let mut slot = start + 40;
        if !slot.is_multiple_of(8) {
            return Err("Unaligned MusicAdsInserter candidate".into());
        }
        while slot + 8 <= stop {
            let id = i64::from_le_bytes(data[slot - 8..slot].try_into().unwrap());
            if id < code || id + 3 > limit {
                slot += 8;
                continue;
            }
            let Some(id_bytes) = (id - code)
                .checked_sub(0)
                .and_then(|o| usize::try_from(o).ok())
            else {
                slot += 8;
                continue;
            };
            if !match_bytes(data, text_start + id_bytes, &stage) {
                slot += 8;
                continue;
            }
            let peer = find_bytes_in(data, &id.to_le_bytes(), start, slot - start - 32);
            if peer.is_none_or(|p| p % 8 != 0) {
                slot += 8;
                continue;
            }
            if gate.is_some_and(|g| g != slot) {
                return Err("Ambiguous MusicAdsInserter gate".into());
            }
            gate = Some(slot);
            slot += 8;
        }
    }
    let Some(gate_offset) = gate else {
        return Err("MusicAdsInserter gate was not found".into());
    };

    let zero_fn = hexb("32 C0 C3");
    let false_getter: Option<i64> = 'outer: {
        let mut i = data_start;
        while i + 8 <= data_end {
            let candidate = i64::from_le_bytes(data[i..i + 8].try_into().unwrap());
            i += 8;
            if candidate < code || candidate + 3 > limit {
                continue;
            }
            let Ok(off) = usize::try_from(candidate - code) else {
                continue;
            };
            if !match_bytes(data, text_start + off, &zero_fn) {
                continue;
            }
            let pointer = candidate.to_le_bytes();
            if let Some(r) = find_bytes_in(data, &pointer, i, data_end - i)
                && r % 8 == 0
            {
                break 'outer Some(candidate);
            }
        }
        None
    };
    let Some(false_va) = false_getter else {
        return Err("Shared false getter was not found".into());
    };

    let current = i64::from_le_bytes(data[gate_offset..gate_offset + 8].try_into().unwrap());
    if current != false_va {
        let Ok(off) = usize::try_from(current - code) else {
            return Err("Unknown MusicAdsInserter getter".into());
        };
        if current < code || current + 3 > limit || !match_bytes(data, text_start + off, &getter) {
            return Err("Unknown MusicAdsInserter getter".into());
        }
    }

    let rva = u64::from(data_sec.virtual_address) + (gate_offset - data_start) as u64;
    let page = ((rva & !0xFFF) as u32).to_le_bytes();
    let block = find_bytes_in(data, &page, reloc_start, reloc_end - reloc_start)
        .ok_or_else(|| "Missing MusicAdsInserter relocation block".to_string())?;
    if block % 4 != 0 {
        return Err("Missing MusicAdsInserter relocation block".into());
    }
    let size = u32_at(data, block + 4) as usize;
    let entry = (0xA000u16 | (rva & 0xFFF) as u16).to_le_bytes();
    let hits = if size >= 10 && block + size <= reloc_end {
        find_bytes_in(data, &entry, block + 8, size - 8)
    } else {
        None
    };
    let reloc_ok = hits.is_some_and(|h| (h - (block + 8)) % 2 == 0);
    if !reloc_ok {
        return Err("Missing MusicAdsInserter DIR64 relocation".into());
    }
    let _ = (text_end, text_start);
    let patched = false_va.to_le_bytes().to_vec();
    Ok(Located {
        name: "crossfade_music_ads",
        offset: gate_offset,
        original: current.to_le_bytes().to_vec(),
        patched,
        already: current == false_va,
    })
}

// ---------------------------------------------------------------------------
// crossfade_setting
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct FoundCall {
    #[allow(dead_code)]
    range: (u64, u64),
    offset: usize,
    target_rva: Option<u64>,
    patched: bool,
}

/// `Get-InlineSettingStringRva` (x64): resolves a `lea reg, [rip+disp32]`
/// site and accepts it only when it points at `core-playback-setup\0`.
fn get_inline_setting_string_rva(data: &[u8], offset: usize, bias: i64) -> Option<u64> {
    let rva = offset as i64 + bias;
    if offset + 7 > data.len() {
        return None;
    }
    let disp = i32_at(data, offset + 3);
    Some((rva + 7 + i64::from(disp)) as u64)
}

/// `Get-InlineSettingCallTarget` (x64): target of a relative `call rel32`.
fn get_inline_setting_call_target(data: &[u8], offset: usize, bias: i64) -> Option<u64> {
    if data.get(offset) != Some(&0xE8) {
        return None;
    }
    let rva = offset as i64 + bias;
    let disp = i32_at(data, offset + 1);
    Some((rva + 5 + i64::from(disp)) as u64)
}

/// `Test-InlineSettingAccessor` (x64): the target must be a whole runtime
/// function shaped like an optional setting accessor.
fn test_inline_setting_accessor(
    data: &[u8],
    pe: &PeInfo,
    target_rva: u64,
) -> std::result::Result<bool, String> {
    let Some((start, end)) = function_range(data, pe, target_rva) else {
        return Ok(false);
    };
    if start != target_rva || end <= start {
        return Ok(false);
    }
    let Some(offset) = pe.offset_from_rva(target_rva) else {
        return Ok(false);
    };
    let length = (end - start) as usize;
    let offset = offset as usize;
    if offset + length > data.len() {
        return Ok(false);
    }
    let hex = hex_upper(&data[offset..offset + length]);
    let re = RegexBuilder::new(r"^(?:..)*?FFD[3567]807801007403448A[23][08]")
        .build()
        .map_err(|e| format!("accessor regex failed to compile: {e}"))?;
    let found = re
        .find(&hex)
        .map_err(|e| format!("accessor regex failed: {e} ({length} bytes)"))?;
    Ok(found.is_some())
}

/// `Get-PlaybackSettingPatterns` for x64, spaces stripped for compilation.
/// One regex per stack frame: the two frame variants reuse capture-group
/// names, which fancy-regex's named backreferences require to be unique.
fn playback_setting_patterns(path: &str) -> Vec<String> {
    if path == "Legacy" {
        return vec![
            "^488D2D .{8} 488BCD (?<KeyLen>E8 .{8}) (?<Owner>488D35 .{8}) 48(?:8BD8|89C3) 488BCE (?<OwnerLen>E8 .{8}) 41B101 48896C2420 4C8D442420 48895C2428 488D542430 4889742430 488BCF 4889442438 (?=.{10}488B5C2450)"
                .replace(' ', ""),
        ];
    }
    let default = if path == "Equalizer" {
        "45 (?:31|33) C9"
    } else {
        "41B101"
    };
    let default = if path == "ListPlayer" {
        "(?:(?:(?:4[04])?88[4-7][4C]24..){1,3} 41B101|41B101 (?:(?:4[04])?88[4-7][4C]24..){1,3})"
            .to_string()
    } else {
        default.to_string()
    };
    let resolver =
        "4[89]8B (?: C[8-F] | 0[89ABEF] | 0C24 | (?:4[89ABDEF]|4C24).. | (?:8[89ABDEF]|8C24).{8} )";
    let mut patterns = Vec::new();
    for (ax, cx, dx, bx) in [("45", "4D", "55", "5D"), ("4424", "4C24", "5424", "5C24")] {
        let views = format!(
            "(?:4C8D{ax} \\k<KeySlot> 488D{dx} \\k<OwnerSlot>|488D{dx} \\k<OwnerSlot> 4C8D{ax} \\k<KeySlot>)"
        );
        patterns.push(format!(
            "^488D0D .{{8}} (?<KeyLen>E8 .{{8}}) 48(?:8BD8|89C3) (?<Owner>488D0D .{{8}}) (?<OwnerLen>E8 .{{8}}) (?<Reload>488D0D .{{8}}) 4889{cx} (?<KeySlot>..) 4889{bx} (?<KeySize>..) (?<ReloadOwner>488D0D .{{8}}) 4889{cx} (?<OwnerSlot>..) 4889{ax} (?<OwnerSize>..) {default} {views} {resolver}"
        ));
    }
    patterns.into_iter().map(|p| p.replace(' ', "")).collect()
}

fn find_playback_setting_call(
    data: &[u8],
    pe: &PeInfo,
    path: &str,
    loads: &[usize],
    eq: Option<&FoundCall>,
) -> std::result::Result<FoundCall, String> {
    let text = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    let text_end = text.raw_ptr as usize + text.raw_size as usize;
    let text_rva_start = u64::from(text.virtual_address);
    let text_rva_end = text_rva_start + u64::from(text.raw_size);
    let bias = i64::from(text.virtual_address) - i64::from(text.raw_ptr);

    let mut regexes = Vec::new();
    for pattern in playback_setting_patterns(path) {
        regexes.push(
            RegexBuilder::new(&pattern)
                .build()
                .map_err(|e| format!("playback setting regex failed to compile: {e}"))?,
        );
    }

    let mut found: Option<FoundCall> = None;
    for &reference in loads {
        let rva = (reference as i64 + bias) as u64;
        // Only the ContextPlayer reads Crossfade in the equalizer setup function.
        if let Some(eq) = eq
            && ((rva >= eq.range.0 && rva < eq.range.1) != (path == "ContextPlayer"))
        {
            continue;
        }
        let Some(range) = function_range(data, pe, rva) else {
            continue;
        };
        let length = 104usize.min((range.1 - rva) as usize);
        if reference + length > text_end || reference + length > data.len() {
            continue;
        }
        let hex = hex_upper(&data[reference..reference + length]);
        let Some(caps) = regexes
            .iter()
            .find_map(|re| re.captures(&hex).ok().flatten())
        else {
            continue;
        };
        let Some(whole) = caps.get(0) else { continue };
        let call_offset = reference + whole.end() / 2;
        let group = |name: &str| caps.name(name).map(|m| reference + m.start() / 2);
        let Some(owner_site) = group("Owner") else {
            continue;
        };
        let Some(key_len_site) = group("KeyLen") else {
            continue;
        };
        let Some(owner_len_site) = group("OwnerLen") else {
            continue;
        };
        let reload = group("Reload");
        if let Some(r) = reload
            && !loads.contains(&r)
        {
            continue;
        }
        if call_offset as i64 + bias + 5 > range.1 as i64 {
            continue;
        }
        let Some(owner_rva) = get_inline_setting_string_rva(data, owner_site, bias) else {
            continue;
        };
        if let Some(ro) = group("ReloadOwner") {
            let other = get_inline_setting_string_rva(data, ro, bias);
            if other != Some(owner_rva) {
                continue;
            }
        }
        let Some(owner_offset) = pe.offset_from_rva(owner_rva) else {
            continue;
        };
        if !match_bytes(data, owner_offset as usize, b"core-playback-setup\0") {
            continue;
        }
        if let (Some(ks), Some(os), Some(ksz), Some(osz)) = (
            group("KeySlot"),
            group("OwnerSlot"),
            group("KeySize"),
            group("OwnerSize"),
        ) {
            // Bias signed disp8 values before comparing the two pointer-length pairs.
            let key_slot = minus_128(data[ks]);
            let owner_slot = minus_128(data[os]);
            if minus_128(data[ksz]) != key_slot + 8
                || minus_128(data[osz]) != owner_slot + 8
                || (key_slot - owner_slot).abs() < 16
            {
                continue;
            }
        }
        let Some(strlen) = get_inline_setting_call_target(data, key_len_site, bias) else {
            continue;
        };
        if strlen < text_rva_start
            || strlen >= text_rva_end
            || Some(strlen) != get_inline_setting_call_target(data, owner_len_site, bias)
        {
            continue;
        }
        let target = get_inline_setting_call_target(data, call_offset, bias);
        let patched = match_bytes(data, call_offset, &[0xB0, 0x01, 0x90, 0x90, 0x90]);
        if !patched {
            let Some(target) = target else { continue };
            if target < text_rva_start || target >= text_rva_end {
                continue;
            }
            if let Some(eq) = eq
                && Some(target) != eq.target_rva
            {
                continue;
            }
            if path == "Equalizer" && !test_inline_setting_accessor(data, pe, target)? {
                continue;
            }
        }
        if found.is_some() {
            return Err(format!("Ambiguous x64 playback setting for {path}"));
        }
        found = Some(FoundCall {
            range,
            offset: call_offset,
            target_rva: target,
            patched,
        });
    }
    found.ok_or_else(|| format!("Unrecognized x64 playback setting for {path}"))
}

/// `Find-CrossfadeSettingPatchLocations`: finds the crossfade-enabled call
/// sites. Modern builds place them in `ListPlayer` (1.3.14+) or in
/// `ContextPlayer` + `ListPlayer` (1.3.11+); older builds use the `Legacy`
/// single-getter shape. Returns one or two patch sites.
fn locate_crossfade_setting(data: &[u8], pe: &PeInfo) -> std::result::Result<Vec<Located>, String> {
    if pe.arch != Arch::X64 {
        return Err("crossfade playback setting locator currently supports x64 builds only".into());
    }
    let refs = x64_setting_key_references(data, pe, "crossfade_enabled")?;
    if refs.is_empty() {
        return Err("crossfade_enabled key has no reference".into());
    }
    let eq_refs = x64_setting_key_references(data, pe, "use_playback_settings_equalizer")?;
    let eq = if eq_refs.is_empty() {
        None
    } else {
        find_playback_setting_call(data, pe, "Equalizer", &eq_refs, None).ok()
    };
    let candidates: Vec<(Vec<&str>, Option<FoundCall>)> = if eq.is_some() {
        vec![
            (vec!["ListPlayer"], eq),
            (vec!["ContextPlayer", "ListPlayer"], eq),
            (vec!["Legacy"], None),
        ]
    } else {
        vec![(vec!["Legacy"], None)]
    };
    let patched = hexb("B0 01 90 90 90");
    for (paths, eq_ctx) in candidates {
        let mut calls = Vec::new();
        let mut all_ok = true;
        for path in &paths {
            match find_playback_setting_call(data, pe, path, &refs, eq_ctx.as_ref()) {
                Ok(call) => calls.push(call),
                Err(_) => {
                    all_ok = false;
                    break;
                }
            }
        }
        if !all_ok || calls.is_empty() {
            continue;
        }
        let mut located = Vec::new();
        for call in calls {
            if call.offset + patched.len() > data.len() {
                return Err("crossfade playback setting call is outside the file".into());
            }
            located.push(Located {
                name: "crossfade_setting",
                offset: call.offset,
                original: data[call.offset..call.offset + patched.len()].to_vec(),
                patched: patched.clone(),
                already: call.patched,
            });
        }
        return Ok(located);
    }
    Err("Unrecognized crossfade playback setting".into())
}

// ---------------------------------------------------------------------------
// crossfade_cutoff
// ---------------------------------------------------------------------------

fn locate_crossfade_cutoff(data: &[u8], pe: &PeInfo) -> std::result::Result<Located, String> {
    if pe.arch != Arch::X64 {
        return Err("crossfade cutoff locator currently supports x64 builds only".into());
    }
    let text = pe
        .code_section()
        .ok_or_else(|| "executable code section not found".to_string())?;
    let text_start = text.raw_ptr as usize;
    let text_size = text.raw_size as usize;
    let text_end = text_start + text_size;
    if text_end > data.len() {
        return Err("code section exceeds the file".into());
    }
    // `jmp +9; mov word ptr [rax], 0; add [rax], al; ...` marker.
    let prefix = hexb("EB 09 66 C7 00 00 00 00 00 02 01");
    let start = find_masked_bytes(data, &prefix, &prefix, text_start, text_size)
        .ok_or_else(|| "crossfade cutoff sequence was not found".to_string())?;
    let second = find_masked_bytes(data, &prefix, &prefix, start + 1, text_end - start - 1);
    if second.is_some() {
        return Err("Expected one crossfade cutoff sequence".into());
    }
    let mut at = start + 11;
    let state = i32_at(data, start + 5) - 1;
    if state < 0 || state % 8 != 0 {
        return Err("Invalid crossfade flags".into());
    }
    let field = state.to_le_bytes();
    let mut base = data[start + 4];
    let suffix: Vec<u8>;
    if base == 0x87 && match_bytes(data, at, &hexb("48 8B 06")) {
        at += 3;
        let mut s = hexb("EB 07 C6 87");
        s.extend_from_slice(&field);
        s.push(0x02);
        suffix = s;
    } else if base == 0x85 && match_bytes(data, at, &hexb("48 8B 07")) {
        at += 3;
        let mut s = hexb("EB 07 40 88 B5");
        s.extend_from_slice(&field);
        suffix = s;
    } else if base == 0x85 {
        base = 0x9D;
        if data.get(at + 8) == Some(&0x07) {
            let mut s = hexb("EB 07 C6 85");
            s.extend_from_slice(&field);
            s.push(0x02);
            suffix = s;
        } else {
            let mut s = hexb("EB 11 B8 02 00 00 00 88 85");
            s.extend_from_slice(&field);
            suffix = s;
        }
    } else {
        return Err("Invalid crossfade storage".into());
    }
    let mut store = vec![0x48, 0x89, base];
    store.extend_from_slice(&(state as u32 + 8).to_le_bytes());
    let nop = vec![0x90u8; 7];
    let rva = u64::from(text.virtual_address) + (start - text_start) as u64;
    let Some(range) = function_range(data, pe, rva) else {
        return Err("Invalid crossfade cutoff sequence".into());
    };
    // The end of the patched span in RVA terms must stay inside the function.
    let at_rva = rva + (at - start) as u64;
    let total_end = at_rva + store.len() as u64 + suffix.len() as u64;
    if range.1 < total_end || at_rva as usize + store.len() + suffix.len() > text_end {
        return Err("Invalid crossfade cutoff sequence".into());
    }
    if !match_bytes(data, at + store.len(), &suffix) {
        return Err("Invalid crossfade cutoff sequence".into());
    }
    let already = match_bytes(data, at, &nop);
    Ok(Located {
        name: "crossfade_cutoff",
        offset: at,
        original: store,
        patched: nop,
        already,
    })
}

/// Runs every locator against `data` without modifying anything. Each entry
/// is one named patch; a patch may occupy more than one site (the crossfade
/// setting call can live in two player functions on some builds).
pub fn locate_all(
    data: &[u8],
    pe: &PeInfo,
) -> Vec<(&'static str, std::result::Result<Vec<Located>, String>)> {
    if pe.arch != Arch::X64 {
        return PATCH_NAMES
            .iter()
            .map(|n| {
                (
                    *n,
                    Err(format!(
                        "{} locators are x64 only (found {})",
                        n,
                        pe.arch.label()
                    )),
                )
            })
            .collect();
    }
    let one = |r: std::result::Result<Located, String>| r.map(|p| vec![p]);
    vec![
        ("reset_dll_sign", one(locate_reset_dll_sign(data, pe))),
        ("block_slots", one(locate_block_slots(data, pe))),
        ("crossfade_music_ads", one(locate_music_ads(data, pe))),
        ("crossfade_setting", locate_crossfade_setting(data, pe)),
        ("crossfade_cutoff", one(locate_crossfade_cutoff(data, pe))),
    ]
}

// ---------------------------------------------------------------------------
// Authenticode signature removal
// ---------------------------------------------------------------------------

/// Zeroes the certificate-table directory entry (8 bytes) when a signature is
/// present. Returns true when something was changed.
pub fn strip_signature_entry(bytes: &mut [u8], pe: &PeInfo) -> bool {
    let Some(entry) = pe.certificate_table_entry_offset() else {
        return false;
    };
    if entry + 8 > bytes.len() {
        return false;
    }
    let rva = u32_at(bytes, entry);
    let size = u32_at(bytes, entry + 4);
    if rva == 0 && size == 0 {
        return false;
    }
    bytes[entry..entry + 8].fill(0);
    true
}

fn sign_target_paths(paths: &SpotifyPaths) -> Vec<(String, PathBuf)> {
    SIGN_TARGETS
        .iter()
        .map(|name| ((*name).to_string(), paths.dir.join(name)))
        .collect()
}

fn has_certificate(bytes: &[u8], pe: &PeInfo) -> bool {
    pe.certificate_table_entry_offset()
        .map(|entry| u32_at(bytes, entry) != 0 || u32_at(bytes, entry + 4) != 0)
        .unwrap_or(false)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("spotrust.tmp");
    fs::write(&tmp, bytes).map_err(|e| SpotrustError::io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| SpotrustError::io(path, e))
}

fn ensure_backup(original: &Path, backup: &Path) -> Result<bool> {
    if backup.exists() {
        return Ok(false);
    }
    fs::copy(original, backup).map_err(|e| SpotrustError::io(backup, e))?;
    Ok(true)
}

fn parse_dll(bytes: &[u8]) -> Result<PeInfo> {
    PeInfo::parse(bytes).map_err(SpotrustError::Dll)
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Applies the DLL layer, if a `Spotify.dll` is present next to the exe.
pub fn apply(paths: &SpotifyPaths) -> Result<DllReport> {
    let dll_path = paths.dir.join(DLL_FILE);
    let mut report = DllReport::default();
    if !dll_path.is_file() {
        return Ok(report);
    }
    report.found = true;
    let original_bytes = fs::read(&dll_path).map_err(|e| SpotrustError::io(&dll_path, e))?;
    let pe = parse_dll(&original_bytes)?;
    let located = locate_all(&original_bytes, &pe);
    let mut to_apply: Vec<Located> = Vec::new();
    let mut any_already = false;
    for (name, result) in located {
        match result {
            Err(e) => report.skipped.push((name.to_string(), e)),
            Ok(patches) => {
                let mut all_already = !patches.is_empty();
                let mut accepted = Vec::new();
                for p in patches {
                    let fits = p.original.len() == p.patched.len()
                        && p.offset + p.patched.len() <= original_bytes.len();
                    if !fits {
                        report
                            .skipped
                            .push((name.to_string(), "patch offset out of range".into()));
                        all_already = false;
                        accepted.clear();
                        break;
                    }
                    if p.already {
                        if !match_bytes(&original_bytes, p.offset, &p.patched) {
                            report.skipped.push((
                                name.to_string(),
                                "patched bytes not found at expected site".into(),
                            ));
                            all_already = false;
                            accepted.clear();
                            break;
                        }
                        any_already = true;
                        continue;
                    }
                    if !match_bytes(&original_bytes, p.offset, &p.original) {
                        report.skipped.push((
                            name.to_string(),
                            "bytes at the patch site are neither original nor patched".into(),
                        ));
                        all_already = false;
                        accepted.clear();
                        break;
                    }
                    all_already = false;
                    accepted.push(p);
                }
                if all_already {
                    report.already.push(name.to_string());
                } else if !accepted.is_empty() {
                    to_apply.extend(accepted);
                }
            }
        }
    }

    let backup = paths.backup_dll();
    if !to_apply.is_empty() {
        to_apply.sort_by_key(|p| p.offset);
        let mut updated = original_bytes.clone();
        for (i, p) in to_apply.iter().enumerate() {
            if i > 0 {
                let prev = &to_apply[i - 1];
                if prev.offset + prev.patched.len() > p.offset {
                    return Err(SpotrustError::Dll("overlapping DLL patch sites".into()));
                }
            }
            updated[p.offset..p.offset + p.patched.len()].copy_from_slice(&p.patched);
            if !report.applied.iter().any(|n| n == p.name) {
                report.applied.push(p.name.to_string());
            }
        }
        if updated.len() != original_bytes.len() {
            return Err(SpotrustError::Dll("DLL size changed while patching".into()));
        }
        if !any_already && backup.is_file() {
            // Fresh stock DLL after a Spotify update: refresh the stale backup.
            let stale = fs::read(&backup)
                .map(|b| b != original_bytes)
                .unwrap_or(true);
            if stale {
                fs::copy(&dll_path, &backup).map_err(|e| SpotrustError::io(&backup, e))?;
            }
        }
        if ensure_backup(&dll_path, &backup)? {
            report.backup_created = true;
        }
        write_atomic(&dll_path, &updated)?;
    }

    if pe.arch == Arch::X64 {
        for (name, path) in sign_target_paths(paths) {
            if !path.is_file() {
                continue;
            }
            let mut bytes = fs::read(&path).map_err(|e| SpotrustError::io(&path, e))?;
            let info = parse_dll(&bytes)?;
            if !has_certificate(&bytes, &info) {
                report.signatures_already.push(name);
                continue;
            }
            let sign_backup = if name == DLL_FILE {
                backup.clone()
            } else {
                paths.backup_of(&name)
            };
            // The backup keeps the bytes as they were before signature removal.
            // Spotify.exe and Spotify.dll backups are managed (and refreshed on
            // a Spotify update) by the binpatch / dllpatch layers above; only
            // chrome_elf.dll is backed up here for the first time.
            if name != "Spotify.exe" && name != DLL_FILE && sign_backup.is_file() {
                let stale = fs::read(&sign_backup).map(|b| b != bytes).unwrap_or(true);
                if stale {
                    fs::copy(&path, &sign_backup)
                        .map_err(|e| SpotrustError::io(&sign_backup, e))?;
                }
            }
            if ensure_backup(&path, &sign_backup)? && name == DLL_FILE {
                report.backup_created = true;
            }
            if strip_signature_entry(&mut bytes, &info) {
                write_atomic(&path, &bytes)?;
                report.signatures_removed.push(name);
            }
        }
    }
    report.backup_present = backup.is_file();
    Ok(report)
}

/// Restores `Spotify.dll` and `chrome_elf.dll` from their backups. `Spotify.exe`
/// shares its backup with the exe layer and is restored there. Returns `false`
/// when there was nothing to restore.
pub fn restore(paths: &SpotifyPaths) -> Result<bool> {
    let mut restored = false;
    for (name, path) in sign_target_paths(paths) {
        if name == "Spotify.exe" {
            continue;
        }
        let backup = if name == DLL_FILE {
            paths.backup_dll()
        } else {
            paths.backup_of(&name)
        };
        if backup.is_file() {
            fs::copy(&backup, &path).map_err(|e| SpotrustError::io(&path, e))?;
            restored = true;
        }
    }
    Ok(restored)
}

/// Removes the `Spotify.dll` / `chrome_elf.dll` backups (keeps the patched files).
pub fn discard_backup(paths: &SpotifyPaths) -> Result<bool> {
    let mut removed = false;
    for (name, _) in sign_target_paths(paths) {
        if name == "Spotify.exe" {
            continue;
        }
        let backup = if name == DLL_FILE {
            paths.backup_dll()
        } else {
            paths.backup_of(&name)
        };
        if backup.is_file() {
            fs::remove_file(&backup).map_err(|e| SpotrustError::io(&backup, e))?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Read-only inspection used by `status` and `verify`; never writes anything.
pub fn inspect(paths: &SpotifyPaths) -> Result<DllStatus> {
    let dll_path = paths.dir.join(DLL_FILE);
    let mut status = DllStatus::default();
    if !dll_path.is_file() {
        return Ok(status);
    }
    status.found = true;
    status.backup_present = paths.backup_dll().is_file();
    let bytes = fs::read(&dll_path).map_err(|e| SpotrustError::io(&dll_path, e))?;
    let pe = parse_dll(&bytes)?;
    status.arch = pe.arch.label().to_string();
    status.patches_total = PATCH_NAMES.len();
    for (name, result) in locate_all(&bytes, &pe) {
        match result {
            Ok(patches)
                if !patches.is_empty()
                    && patches
                        .iter()
                        .all(|p| p.already && match_bytes(&bytes, p.offset, &p.patched)) =>
            {
                status.patches_applied += 1;
            }
            Ok(_) => {}
            Err(e) => status.skipped.push((name.to_string(), e)),
        }
    }
    for (name, path) in sign_target_paths(paths) {
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| SpotrustError::io(&path, e))?;
        let info = parse_dll(&bytes)?;
        status.checked_files.push(name.clone());
        if has_certificate(&bytes, &info) {
            status.signature_files.push(name);
        }
    }
    Ok(status)
}
