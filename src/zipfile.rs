use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use zip::read::ZipArchive;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::{Result, SpotrustError};

/// An entry of `xpui.spa` held in memory: name, uncompressed bytes, whether
/// the archive stored it uncompressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaEntry {
    pub name: String,
    pub data: Vec<u8>,
    pub stored: bool,
}

/// An `xpui.spa` archive loaded into memory, entries in their original order.
#[derive(Debug, Clone, Default)]
pub struct SpaArchive {
    pub entries: Vec<SpaEntry>,
}

impl SpaArchive {
    /// Reads and decompresses every entry of an `xpui.spa` file.
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).map_err(|e| SpotrustError::io(path, e))?;
        Self::read_bytes(&bytes)
    }

    pub fn read_bytes(bytes: &[u8]) -> Result<Self> {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| SpotrustError::Zip(format!("cannot open archive: {e}")))?;
        let mut entries = Vec::with_capacity(archive.len());
        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| SpotrustError::Zip(format!("cannot read entry {i}: {e}")))?;
            if file.is_dir() {
                continue;
            }
            let name = file
                .name()
                .map_err(|e| SpotrustError::Zip(format!("cannot read entry name {i}: {e}")))?
                .into_owned();
            let mut data = Vec::with_capacity(file.size() as usize);
            file.read_to_end(&mut data)
                .map_err(|e| SpotrustError::Zip(format!("cannot decompress {name}: {e}")))?;
            let stored = file.compression() == CompressionMethod::Stored;
            entries.push(SpaEntry { name, data, stored });
        }
        Ok(SpaArchive { entries })
    }

    pub fn get(&self, name: &str) -> Option<&SpaEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut SpaEntry> {
        self.entries.iter_mut().find(|e| e.name == name)
    }

    /// Replaces the entry's bytes. Returns `false` when the entry is absent.
    pub fn set(&mut self, name: &str, data: Vec<u8>) -> bool {
        match self.get_mut(name) {
            Some(entry) => {
                entry.data = data;
                true
            }
            None => false,
        }
    }

    pub fn insert(&mut self, name: &str, data: Vec<u8>, stored: bool) {
        match self.get_mut(name) {
            Some(entry) => entry.data = data,
            None => self.entries.push(SpaEntry {
                name: name.to_string(),
                data,
                stored,
            }),
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.name != name);
        self.entries.len() != before
    }

    /// Writes the archive back out as a zip in stored order.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut out);
            for entry in &self.entries {
                let method = if entry.stored {
                    CompressionMethod::Stored
                } else {
                    CompressionMethod::Deflated
                };
                let options = SimpleFileOptions::default()
                    .compression_method(method)
                    .unix_permissions(0o644);
                writer
                    .start_file(entry.name.clone(), options)
                    .map_err(|e| SpotrustError::Zip(format!("cannot write {}: {e}", entry.name)))?;
                writer
                    .write_all(&entry.data)
                    .map_err(|e| SpotrustError::Zip(format!("cannot write {}: {e}", entry.name)))?;
            }
            writer
                .finish()
                .map_err(|e| SpotrustError::Zip(format!("cannot finish archive: {e}")))?;
        }
        Ok(out.into_inner())
    }

    /// Atomically replaces `path` with the serialized archive (write to a
    /// temporary sibling, then rename over the original).
    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        let tmp = path.with_extension("spa.spotrust.tmp");
        fs::write(&tmp, &bytes).map_err(|e| SpotrustError::io(&tmp, e))?;
        // Windows rename fails when the destination exists; remove it first.
        if path.exists() {
            fs::remove_file(path).map_err(|e| SpotrustError::io(path, e))?;
        }
        fs::rename(&tmp, path).map_err(|e| SpotrustError::io(path, e))?;
        Ok(())
    }
}

/// Convenience: is the archive a valid zip with a readable central directory?
pub fn is_valid_zip(path: &Path) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut reader = std::io::BufReader::new(file);
    if reader.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    ZipArchive::new(reader).is_ok()
}
