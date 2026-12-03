//! The disc: its boot executable (which release: `index::Release`), DATA.BIN's table in it (`index::locate`) and
//! DATA.BIN's files read one at a time, their keyed first 4 KiB undone (`container::unkey`, as t4conv reads them).
use crate::{container, index};
use anyhow::{Context, Result, bail, ensure};
use ok_converter_common::disc::Iso;
use ok_converter_common::io::DiscFile;

const BIN: &str = "TEKKEN/DATA.BIN";
/// No file is larger (the longest movie is 178 MB): a broken table cannot ask for more memory.
const MAX_SIZE: u32 = 256 << 20;

/// The disc, opened.
pub struct Archive {
    iso: Iso,
    /// DATA.BIN's first sector.
    bin: u32,
    pub elf: Vec<u8>,
    pub release: index::Release,
    pub index: index::Index,
}

impl Archive {
    /// `src`: the disc (its one track).
    pub fn open(src: &dyn DiscFile) -> Result<Archive> {
        let wrong = "not Tekken 4 (PlayStation 2: Europe SCES-50878 or USA SLUS-20328)";
        let mut iso = Iso::open(src)?;
        let (lba, size) = iso.find("SYSTEM.CNF").with_context(|| format!("{}: {wrong}: no SYSTEM.CNF", src.name()))?;
        let cnf = String::from_utf8_lossy(&iso.read_file(lba, size.min(4096))?).into_owned();
        let boot = cnf
            .lines()
            .find_map(|l| l.split_once("cdrom0:\\").map(|(_, r)| r.split(';').next().unwrap_or_default().to_string()))
            .with_context(|| format!("{}: {wrong}: no boot file in SYSTEM.CNF", src.name()))?;
        if !matches!(boot.as_str(), "SCES_508.78" | "SLUS_203.28") {
            bail!("{}: {wrong} (it boots {boot})", src.name());
        }
        let (lba, size) = iso.find(&boot).with_context(|| format!("{}: {wrong}: no {boot}", src.name()))?;
        ensure!(size <= 8 << 20, "{boot}: {size} bytes");
        let elf = iso.read_file(lba, size)?;
        let (bin, size) = iso.find(BIN).with_context(|| format!("{}: {wrong}: no {BIN} on the disc", src.name()))?;
        let index = index::locate(&elf, size as u64).with_context(|| format!("{}: {wrong}", src.name()))?;
        Ok(Archive { iso, bin, elf, release: index::Release::of(&boot), index })
    }

    /// File `id`, its keyed prefix undone when it has one.
    pub fn read(&mut self, id: u16) -> Result<Vec<u8>> {
        let (mut d, key) = self.raw(id)?;
        // (the key is the file's own number: an alias's data is keyed by the entry's)
        if container::parse(&d, key).is_some() || container::looks_keyed(&d, key) {
            container::unkey(&mut d, key);
        }
        Ok(d)
    }

    /// File `id`, its prefix unkeyed whatever it looks like (move lists: LZSS data that `read`'s test misses).
    pub fn read_keyed(&mut self, id: u16) -> Result<Vec<u8>> {
        let (mut d, key) = self.raw(id)?;
        container::unkey(&mut d, key);
        Ok(d)
    }

    /// File `id` as stored, and its key.
    fn raw(&mut self, id: u16) -> Result<(Vec<u8>, u16)> {
        let e = self.index.entries.iter().find(|e| e.id == id || e.aliases.contains(&id));
        let e = e.with_context(|| format!("no file {id} in {BIN}"))?;
        ensure!(e.size <= MAX_SIZE, "file {id} of {BIN}: {} bytes", e.size);
        let d = self
            .iso
            .read_file(self.bin.saturating_add(e.sector), e.size)
            .with_context(|| format!("file {id} of {BIN}"))?;
        ensure!(d.len() == e.size as usize, "file {id} of {BIN} is cut short: the image is incomplete");
        Ok((d, e.id))
    }
}
