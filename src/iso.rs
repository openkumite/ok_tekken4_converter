//! Minimal read-only ISO9660 reader (2048-byte sectors, PVD at sector 16).
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const SECTOR: u64 = 2048;

#[derive(Debug, Clone)]
pub struct IsoEntry {
    pub name: String,
    pub lba: u32,
    pub size: u32,
}

pub struct Iso {
    file: File,
}

impl Iso {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut iso = Iso { file };
        let pvd = iso.read_sectors(16, 1)?;
        if &pvd[1..6] != b"CD001" {
            bail!("{} is not an ISO9660 image (no CD001 at sector 16)", path.display());
        }
        Ok(iso)
    }

    pub fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len];
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn read_sectors(&mut self, lba: u32, count: u32) -> Result<Vec<u8>> {
        self.read_at(lba as u64 * SECTOR, (count as u64 * SECTOR) as usize)
    }

    fn parse_dir(&mut self, lba: u32, size: u32) -> Result<Vec<IsoEntry>> {
        let buf = self.read_sectors(lba, size.div_ceil(SECTOR as u32))?;
        let mut out = Vec::new();
        let mut i = 0usize;
        while i < buf.len() {
            let len = buf[i] as usize;
            if len == 0 {
                i = (i / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            if i + 33 > buf.len() {
                break;
            }
            let lba = u32::from_le_bytes(buf[i + 2..i + 6].try_into()?);
            let size = u32::from_le_bytes(buf[i + 10..i + 14].try_into()?);
            let nl = buf[i + 32] as usize;
            let raw = &buf[i + 33..i + 33 + nl];
            if !(nl == 1 && raw[0] <= 1) {
                let name = String::from_utf8_lossy(raw);
                let name = name.split(';').next().unwrap_or("").to_string();
                out.push(IsoEntry { name, lba, size });
            }
            i += len;
        }
        Ok(out)
    }

    /// Resolve a path like "TEKKEN/DATA.BIN" (case-insensitive).
    pub fn find(&mut self, path: &str) -> Result<IsoEntry> {
        let pvd = self.read_sectors(16, 1)?;
        let root = &pvd[156..190];
        let mut lba = u32::from_le_bytes(root[2..6].try_into()?);
        let mut size = u32::from_le_bytes(root[10..14].try_into()?);
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        for (n, part) in parts.iter().enumerate() {
            let entries = self.parse_dir(lba, size)?;
            let e = entries
                .into_iter()
                .find(|e| e.name.eq_ignore_ascii_case(part))
                .with_context(|| format!("{path}: '{part}' not found in ISO"))?;
            if n + 1 == parts.len() {
                return Ok(e);
            }
            lba = e.lba;
            size = e.size;
        }
        bail!("empty path")
    }

    pub fn read_file(&mut self, e: &IsoEntry) -> Result<Vec<u8>> {
        self.read_at(e.lba as u64 * SECTOR, e.size as usize)
    }
}
