//! Minimal PE (Portable Executable) reader plus the byte-scanner primitives the
//! modern `Spotify.dll` locators need.
//!
//! The layout rules mirror SpotX's `BinaryScanner` / `Get-PEFileInfo` helpers:
//! the DLL layer works on the raw file bytes, translating between file offsets
//! and RVAs through the section table, and resolves runtime functions through
//! the `.pdata` exception directory.

/// Machine type of a PE image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
    X86,
    Unknown,
}

impl Arch {
    pub fn label(self) -> &'static str {
        match self {
            Arch::X64 => "x64",
            Arch::Arm64 => "ARM64",
            Arch::X86 => "x86",
            Arch::Unknown => "unknown",
        }
    }
}

/// One section header of a PE image.
#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_ptr: u32,
    pub characteristics: u32,
}

impl Section {
    /// `max(VirtualSize, RawSize)` — the span used for RVA containment checks.
    pub fn span(&self) -> u64 {
        u64::from(self.virtual_size.max(self.raw_size))
    }
}

/// `.pdata` runtime-function table location (raw file coordinates).
#[derive(Debug, Clone, Copy)]
pub struct ExceptionTable {
    pub raw_ptr: usize,
    pub raw_size: usize,
}

/// Parsed parts of a PE image that the patch locators use.
#[derive(Debug, Clone)]
pub struct PeInfo {
    pub machine: u16,
    pub arch: Arch,
    /// Offset (in the optional header) of the data-directory table.
    pub data_directory_offset: Option<u32>,
    pub optional_header_offset: usize,
    pub image_base: u64,
    pub sections: Vec<Section>,
    /// Index into `sections` of the executable code section.
    pub code_section: Option<usize>,
    pub exception_table: Option<ExceptionTable>,
}

fn read_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let b = bytes.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let b = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_u64(bytes: &[u8], off: usize) -> Option<u64> {
    let b = bytes.get(off..off.checked_add(8)?)?;
    Some(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

/// Reads a little-endian `u32` at `off` (0 outside the buffer).
pub fn u32_at(bytes: &[u8], off: usize) -> u32 {
    read_u32(bytes, off).unwrap_or(0)
}

/// Reads a little-endian `i32` at `off` (0 outside the buffer).
pub fn i32_at(bytes: &[u8], off: usize) -> i32 {
    read_u32(bytes, off).map_or(0, |v| v as i32)
}

/// Reads a little-endian `u16` at `off` (0 outside the buffer).
pub fn u16_at(bytes: &[u8], off: usize) -> u16 {
    read_u16(bytes, off).unwrap_or(0)
}

/// Reads a little-endian `u64` at `off` (0 outside the buffer).
pub fn u64_at(bytes: &[u8], off: usize) -> u64 {
    read_u64(bytes, off).unwrap_or(0)
}

impl PeInfo {
    /// Parses the DOS/PE headers and section table of `bytes`.
    pub fn parse(bytes: &[u8]) -> Result<PeInfo, String> {
        let pe_header_offset = read_u32(bytes, 0x3C).ok_or("Invalid PE file")? as usize;
        if bytes.get(pe_header_offset..pe_header_offset + 2) != Some(b"PE".as_slice()) {
            return Err("Invalid PE file".into());
        }
        let file_header = pe_header_offset + 4;
        let optional = file_header + 20;
        let machine = read_u16(bytes, file_header).ok_or("Invalid PE file")?;
        let (arch, data_directory_offset) = match machine {
            0x8664 => (Arch::X64, Some(112u32)),
            0xAA64 => (Arch::Arm64, Some(112u32)),
            0x014C => (Arch::X86, Some(96u32)),
            _ => (Arch::Unknown, None),
        };
        let magic = read_u16(bytes, optional).ok_or("Unsupported optional header format")?;
        let image_base = match magic {
            0x20B => read_u64(bytes, optional + 24).ok_or("Unsupported optional header format")?,
            0x10B => u64::from(
                read_u32(bytes, optional + 28).ok_or("Unsupported optional header format")?,
            ),
            _ => return Err("Unsupported optional header format".into()),
        };
        let number_of_sections = read_u16(bytes, file_header + 2).unwrap_or(0) as usize;
        let optional_header_size = read_u16(bytes, file_header + 16).unwrap_or(0) as usize;
        let section_table_start = optional + optional_header_size;

        let mut exception_rva = 0u64;
        let mut exception_size = 0u64;
        if let Some(dd) = data_directory_offset
            && (dd as usize) + 32 <= optional_header_size
        {
            let dd_start = optional + dd as usize;
            exception_rva = u64::from(u32_at(bytes, dd_start + 24));
            exception_size = u64::from(u32_at(bytes, dd_start + 28));
        }

        let mut sections = Vec::with_capacity(number_of_sections);
        let mut code_section = None;
        for i in 0..number_of_sections {
            let off = section_table_start + i * 40;
            if off + 40 > bytes.len() {
                break;
            }
            let raw_name = &bytes[off..off + 8];
            let end = raw_name.iter().position(|&b| b == 0).unwrap_or(8);
            let name = String::from_utf8_lossy(&raw_name[..end]).into_owned();
            let section = Section {
                name,
                virtual_size: u32_at(bytes, off + 8),
                virtual_address: u32_at(bytes, off + 12),
                raw_size: u32_at(bytes, off + 16),
                raw_ptr: u32_at(bytes, off + 20),
                characteristics: u32_at(bytes, off + 36),
            };
            if section.characteristics & 0x20 != 0 && code_section.is_none() {
                code_section = Some(sections.len());
            }
            sections.push(section);
        }

        let mut exception_table = None;
        for section in &sections {
            let va = u64::from(section.virtual_address);
            let span = section.span();
            if exception_rva < va || exception_rva >= va + span {
                continue;
            }
            let relative = exception_rva - va;
            if relative + exception_size > u64::from(section.raw_size)
                || u64::from(section.raw_ptr) + relative + exception_size > bytes.len() as u64
            {
                break;
            }
            exception_table = Some(ExceptionTable {
                raw_ptr: (u64::from(section.raw_ptr) + relative) as usize,
                raw_size: exception_size as usize,
            });
            break;
        }

        Ok(PeInfo {
            machine,
            arch,
            data_directory_offset,
            optional_header_offset: optional,
            image_base,
            sections,
            code_section,
            exception_table,
        })
    }

    pub fn code_section(&self) -> Option<&Section> {
        self.code_section.and_then(|i| self.sections.get(i))
    }

    pub fn section_by_name(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// File offset of the code directory entry (`IMAGE_DIRECTORY_ENTRY_SECURITY`)
    /// in the optional header, when the data directories exist.
    pub fn certificate_table_entry_offset(&self) -> Option<usize> {
        let dd = self.data_directory_offset? as usize;
        let off = self.optional_header_offset + dd + 4 * 8;
        (off + 8 <= self.optional_header_offset + dd + 1024).then_some(off)
    }

    /// Translates a file offset to an RVA using the section raw ranges.
    pub fn rva_from_offset(&self, offset: u64) -> Option<u64> {
        for s in &self.sections {
            let rp = u64::from(s.raw_ptr);
            if offset >= rp && offset < rp + u64::from(s.raw_size) {
                return Some(u64::from(s.virtual_address) + (offset - rp));
            }
        }
        None
    }

    /// Translates an RVA to a file offset using the section virtual ranges.
    pub fn offset_from_rva(&self, rva: u64) -> Option<u64> {
        for s in &self.sections {
            let va = u64::from(s.virtual_address);
            if rva < va {
                continue;
            }
            let rel = rva - va;
            // Raw bytes back the mapping even when virtual_size is rounded
            // down below raw_size.
            if rel >= u64::from(s.raw_size) {
                continue;
            }
            return Some(u64::from(s.raw_ptr) + rel);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Byte scanners
// ---------------------------------------------------------------------------

/// First occurrence of `pattern` in `data[start..start+len]`.
pub fn find_bytes_in(data: &[u8], pattern: &[u8], start: usize, len: usize) -> Option<usize> {
    if pattern.is_empty() || len < pattern.len() || start >= data.len() {
        return None;
    }
    let end = (start.saturating_add(len)).min(data.len());
    let limit = end.checked_sub(pattern.len())?;
    (start..=limit).find(|&i| &data[i..i + pattern.len()] == pattern)
}

/// First occurrence of `pattern` in the whole buffer from `start`.
pub fn find_bytes(data: &[u8], pattern: &[u8], start: usize) -> Option<usize> {
    find_bytes_in(data, pattern, start, data.len().saturating_sub(start))
}

/// Exact byte comparison at `offset`.
pub fn match_bytes(data: &[u8], offset: usize, pattern: &[u8]) -> bool {
    !pattern.is_empty() && data.get(offset..offset + pattern.len()) == Some(pattern)
}

/// Masked byte comparison at `offset` (`mask` byte 0 = don't care).
pub fn match_masked(data: &[u8], offset: usize, pattern: &[u8], mask: &[u8]) -> bool {
    if pattern.is_empty() || pattern.len() != mask.len() {
        return false;
    }
    let Some(slice) = data.get(offset..offset + pattern.len()) else {
        return false;
    };
    slice
        .iter()
        .zip(pattern)
        .zip(mask)
        .all(|((&d, &p), &m)| m == 0 || d == p)
}

/// First masked match of `pattern` in `data[start..start+len]`.
pub fn find_masked_bytes(
    data: &[u8],
    pattern: &[u8],
    mask: &[u8],
    start: usize,
    len: usize,
) -> Option<usize> {
    if pattern.is_empty() || pattern.len() != mask.len() || start >= data.len() || len == 0 {
        return None;
    }
    let end = (start.saturating_add(len)).min(data.len());
    let limit = end.checked_sub(pattern.len())?;
    (start..=limit).find(|&i| match_masked(data, i, pattern, mask))
}

/// All `lea reg, [rip + disp32]` instructions in `data[start..start+len]` whose
/// target equals `target_rva`. Returns file offsets of the instruction starts.
pub fn find_rip_lea_refs(
    data: &[u8],
    start: usize,
    len: usize,
    target_rva: u64,
    sections: &[Section],
) -> Vec<usize> {
    let mut out = Vec::new();
    if start >= data.len() {
        return out;
    }
    let end = start.saturating_add(len).min(data.len());
    let mut p = start;
    while p + 7 <= end {
        if (data[p] & 0xF8) == 0x48 && data[p + 1] == 0x8D && (data[p + 2] & 0xC7) == 0x05 {
            let next = p + 7;
            let next_rva = sections.iter().find_map(|s| {
                let rp = s.raw_ptr as usize;
                if next >= rp && next < rp + s.raw_size as usize {
                    Some(u64::from(s.virtual_address) + (next - rp) as u64)
                } else {
                    None
                }
            });
            if let Some(next_rva) = next_rva {
                let disp = i32_at(data, p + 3) as i64;
                if (next_rva as i64).wrapping_add(disp) == target_rva as i64 {
                    out.push(p);
                }
            }
        }
        p += 1;
    }
    out
}

/// x64 runtime-function range `[begin, finish)` containing `rva`, from `.pdata`.
pub fn find_function_range_x64(
    data: &[u8],
    table: &ExceptionTable,
    rva: u64,
    code_rva: u64,
    code_size: u64,
) -> Option<(u64, u64)> {
    if table.raw_size == 0 || code_size == 0 {
        return None;
    }
    let end = (table.raw_ptr + table.raw_size).min(data.len());
    let code_end = code_rva + code_size;
    let mut best: Option<(u64, u64)> = None;
    let mut p = table.raw_ptr;
    while p + 12 <= end {
        let begin = u64::from(u32_at(data, p));
        let finish = u64::from(u32_at(data, p + 4));
        if begin < code_rva || finish <= begin || finish > code_end || rva < begin || rva >= finish
        {
            p += 12;
            continue;
        }
        let better = match best {
            None => true,
            Some((bb, bf)) => begin > bb || (begin == bb && finish < bf),
        };
        if better {
            best = Some((begin, finish));
        }
        p += 12;
    }
    best
}

/// ARM64 runtime-function range `[begin, finish)` containing `rva`.
pub fn find_function_range_arm64(
    data: &[u8],
    table: &ExceptionTable,
    rva: u64,
    code_rva: u64,
    code_size: u64,
    sections: &[Section],
) -> Option<(u64, u64)> {
    if table.raw_size == 0 || code_size == 0 {
        return None;
    }
    let end = (table.raw_ptr + table.raw_size).min(data.len());
    let code_end = code_rva + code_size;
    let mut best: Option<(u64, u64)> = None;
    let mut p = table.raw_ptr;
    while p + 8 <= end {
        let begin = u64::from(u32_at(data, p));
        let skip = begin < code_rva
            || begin > rva
            || rva - begin >= 0x3FFFF * 4
            || best.is_some_and(|(bb, _)| begin < bb);
        if skip {
            p += 8;
            continue;
        }
        let unwind = u32_at(data, p + 4);
        if unwind == 0 {
            p += 8;
            continue;
        }
        let flag = unwind & 3;
        let length = if flag == 1 || flag == 2 {
            u64::from((unwind >> 2) & 0x7FF) * 4
        } else if flag == 0 {
            let Some(off) = rva_to_offset(u64::from(unwind), sections) else {
                p += 8;
                continue;
            };
            if off + 4 > data.len() as u64 {
                p += 8;
                continue;
            }
            let header = u32_at(data, off as usize);
            if ((header >> 18) & 3) != 0 {
                p += 8;
                continue;
            }
            u64::from(header & 0x3FFFF) * 4
        } else {
            p += 8;
            continue;
        };
        let finish = begin + length;
        if finish > code_end || rva >= finish {
            p += 8;
            continue;
        }
        let better = match best {
            None => true,
            Some((bb, bf)) => begin > bb || (begin == bb && finish < bf),
        };
        if better {
            best = Some((begin, finish));
        }
        p += 8;
    }
    best
}

/// RVA → raw file offset, tolerating any relative position inside the section.
fn rva_to_offset(rva: u64, sections: &[Section]) -> Option<u64> {
    for s in sections {
        let va = u64::from(s.virtual_address);
        if rva < va || rva >= va + s.span() {
            continue;
        }
        let rel = rva - va;
        if rel >= u64::from(s.raw_size) {
            return None;
        }
        return Some(u64::from(s.raw_ptr) + rel);
    }
    None
}

/// Offset → RVA in `sections` (used by the ARM64 locators).
pub fn offset_to_rva(offset: usize, sections: &[Section]) -> Option<u64> {
    sections.iter().find_map(|s| {
        let rp = s.raw_ptr as usize;
        (offset >= rp && offset < rp + s.raw_size as usize)
            .then(|| u64::from(s.virtual_address) + (offset - rp) as u64)
    })
}

/// ARM64 ADRP/ADD xrefs to `string_rva` inside a code section.
pub fn find_xref_arm64(
    data: &[u8],
    string_rva: u64,
    section_rva: u64,
    section_raw_ptr: u32,
    section_size: u32,
    out: &mut Vec<usize>,
) {
    let start = section_raw_ptr as usize;
    if start >= data.len() {
        return;
    }
    let length = (section_size as usize).min(data.len() - start);
    if length < 8 {
        return;
    }
    let mut p = start;
    while p + 8 <= start + length {
        if (data[p + 3] & 0x9F) == 0x90 && data[p + 7] == 0x91 {
            let page_load = u32_at(data, p);
            let add = u32_at(data, p + 4);
            if (add & 0x00C0_0000) == 0 && ((add >> 5) & 31) == (page_load & 31) {
                let mut pages =
                    i64::from(((page_load >> 5) & 0x7FFFF) << 2 | ((page_load >> 29) & 3));
                if pages & 0x10_0000 != 0 {
                    pages -= 0x20_0000;
                }
                let pc_page = (section_rva + (p - start) as u64) & !0xFFF;
                let address =
                    (pc_page as i64 + (pages << 12) + i64::from((add >> 10) & 0xFFF)) as u64;
                if address == string_rva {
                    out.push(p);
                }
            }
        }
        p += 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a tiny PE with one `.text` section (rva 0x1000, raw ptr 0x200,
    /// size 0x10) and a `.pdata` table holding `[begin, finish]`.
    fn fake_pe(begin: u32, finish: u32) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        b[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        b[0x94..0x96].copy_from_slice(&240u16.to_le_bytes());
        let opt = 0x98;
        b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
        b[opt + 24..opt + 32].copy_from_slice(&0x1_4000_0000u64.to_le_bytes());
        // exception directory: rva 0x3000, size 12
        b[opt + 112 + 24..opt + 112 + 28].copy_from_slice(&0x3000u32.to_le_bytes());
        b[opt + 112 + 28..opt + 112 + 32].copy_from_slice(&12u32.to_le_bytes());
        let st = opt + 240;
        // section 0: .text
        b[st..st + 5].copy_from_slice(b".text");
        b[st + 8..st + 12].copy_from_slice(&0x10u32.to_le_bytes());
        b[st + 12..st + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        b[st + 16..st + 20].copy_from_slice(&0x10u32.to_le_bytes());
        b[st + 20..st + 24].copy_from_slice(&0x200u32.to_le_bytes());
        b[st + 36..st + 40].copy_from_slice(&0x6000_0020u32.to_le_bytes());
        // section 1: .pdata
        let s1 = st + 40;
        b[s1..s1 + 6].copy_from_slice(b".pdata");
        b[s1 + 8..s1 + 12].copy_from_slice(&0x100u32.to_le_bytes());
        b[s1 + 12..s1 + 16].copy_from_slice(&0x3000u32.to_le_bytes());
        b[s1 + 16..s1 + 20].copy_from_slice(&0x100u32.to_le_bytes());
        b[s1 + 20..s1 + 24].copy_from_slice(&0x300u32.to_le_bytes());
        b[s1 + 36..s1 + 40].copy_from_slice(&0x4000_0040u32.to_le_bytes());
        // .pdata entry
        b[0x300..0x304].copy_from_slice(&begin.to_le_bytes());
        b[0x304..0x308].copy_from_slice(&finish.to_le_bytes());
        b
    }

    #[test]
    fn parses_sections_directories_and_function_ranges() {
        let bytes = fake_pe(0x1000, 0x1020);
        let pe = PeInfo::parse(&bytes).unwrap();
        assert_eq!(pe.arch, Arch::X64);
        assert_eq!(pe.machine, 0x8664);
        assert_eq!(pe.image_base, 0x1_4000_0000);
        assert_eq!(pe.sections.len(), 2);
        assert_eq!(pe.code_section().unwrap().name, ".text");
        assert_eq!(pe.section_by_name(".pdata").unwrap().raw_ptr, 0x300);
        let table = pe.exception_table.unwrap();
        assert_eq!((table.raw_ptr, table.raw_size), (0x300, 12));
        assert_eq!(pe.offset_from_rva(0x1008), Some(0x208));
        assert_eq!(pe.rva_from_offset(0x208), Some(0x1008));
        assert_eq!(pe.certificate_table_entry_offset(), Some(0x98 + 112 + 32));
        assert_eq!(
            find_function_range_x64(&bytes, &table, 0x1010, 0x1000, 0x100),
            Some((0x1000, 0x1020))
        );
        assert_eq!(
            find_function_range_x64(&bytes, &table, 0x1090, 0x1000, 0x100),
            None
        );
    }

    #[test]
    fn scanners_find_patterns_and_rip_relative_refs() {
        let bytes = vec![0, 1, 2, 3, 2, 3, 9];
        assert_eq!(find_bytes(&bytes, &[2, 3], 0), Some(2));
        assert_eq!(find_bytes(&bytes, &[2, 3], 3), Some(4));
        assert_eq!(find_bytes_in(&bytes, &[2, 3], 0, 4), Some(2));
        assert!(match_masked(&bytes, 0, &[0, 0, 2], &[0, 0, 0xFF]));
        // Mask 0 = wildcard (same semantics as SpotX's FindMaskedBytes): the
        // leading masked bytes already match at offset 0.
        let masked = find_masked_bytes(&bytes, &[0, 0, 2, 3], &[0, 0, 0xFF, 0xFF], 0, 7);
        assert_eq!(masked, Some(0));
        assert_eq!(
            find_masked_bytes(&bytes, &[0, 9], &[0, 0xFF], 0, 7),
            Some(5)
        );

        // lea rax, [rip+disp32] at 0x200 targeting rva 0x1100 (next insn 0x207).
        let mut data = vec![0u8; 0x300];
        data[0x200..0x207].copy_from_slice(&[0x48, 0x8D, 0x05, 0xF9, 0x00, 0x00, 0x00]);
        let sections = vec![Section {
            name: ".text".into(),
            virtual_size: 0x100,
            virtual_address: 0x1000,
            raw_size: 0x100,
            raw_ptr: 0x200,
            characteristics: 0,
        }];
        assert_eq!(
            find_rip_lea_refs(&data, 0x200, 0x100, 0x1100, &sections),
            vec![0x200]
        );
        assert!(find_rip_lea_refs(&data, 0x200, 0x100, 0x1104, &sections).is_empty());
    }
}
