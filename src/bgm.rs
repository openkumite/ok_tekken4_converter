//! Background-music song table.
//!
//! The music streams (DATA.BIN entries 277-279: stereo PS-ADPCM, 0x200 interleave) carry no
//! markers; songs are defined by Namco's IOP sound driver `zsiopdrv.irx` and the EE BGM table.
//! - The executable packs its IOP modules at VA 0x2e3b00..0x300170: LZSS (same codec as the move
//!   lists), then every word bit-inverted (boot code 0x214700). The last module is zsiopdrv; its
//!   PT_LOAD image holds the stream segment tables of banks 47 / 48 / 49 = entries 279 / 278 / 277
//!   at 0x73d0 / 0x7720 / 0x78a0: 16-byte records (u32 start sector, u32 size in bytes, u32 next
//!   segment: itself = loop, 0xfe = ending, 0xff = play once, u32 volume?).
//! - EE table 0x31aca8: 43 songs x 24 bytes (bank, first segment, has-ending, ending segment,
//!   round-sections flag, -). At a K.O. (0x1BBEE8 -> 0x223930; not a draw nor a time up) the song jumps to its ending
//!   segment, the driver keeping where it goes on (0x2364 of zsiopdrv): a round-sections song's first segment + round % 3,
//!   any other's segment after the one it left. It does as the ending is over, or at FIGHT! of the next round (0x1BCD08).
//!   Names from the sound-test table 0x313030 ({i32 song, char *name}),
//!   stage songs from 0x31abf0 (one i32 per stage), STATUE's random pool at 0x31ac58.
//!   Verified: segments run back to back on sector starts and end exactly at the file sizes.

pub struct Segment { pub start: usize, pub size: usize, pub next: u32 }

pub struct Song {
    pub index: usize,
    pub name: String,
    pub entry: u16,
    /// segments played in order (intro then loop body)
    pub chain: Vec<usize>,
    /// index into `chain` where the loop restarts (None: plays once)
    pub loop_at: Option<usize>,
    pub ending: Option<usize>,
    /// each round after the first goes on at a segment of its own: the first + round % 3
    pub rounds: bool,
    pub segments: std::sync::Arc<Vec<Segment>>,
}

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { let o = va.checked_sub(VA)? + OFF; elf.get(o..o + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

pub fn driver_image(elf: &[u8], rel: crate::index::Release) -> Option<Vec<u8>> {
    let (a, e) = (rel.va(0x2e3b00), rel.va(0x300170));
    let mut d = crate::movelist::decompress(at(elf, a, e.checked_sub(a)?)?);
    for w in d.chunks_exact_mut(4) { let v = !u32::from_le_bytes(w.try_into().unwrap()); w.copy_from_slice(&v.to_le_bytes()); }
    let last = d.windows(4).rposition(|w| w == b"\x7fELF")?;
    let ph = last + u32_(&d, last + 0x1c) as usize;
    let n = u16::from_le_bytes([d[last + 0x2c], d[last + 0x2d]]) as usize;
    (0..n).map(|i| ph + 32 * i).find(|&p| u32_(&d, p) == 1).and_then(|p| {
        let (off, size) = (last + u32_(&d, p + 4) as usize, u32_(&d, p + 16) as usize);
        d.get(off..off + size).map(|s| s.to_vec())
    })
}

/// All songs, or an empty list if the tables do not look right.
pub fn songs(elf: &[u8], stage_names: &[String], rel: crate::index::Release) -> Vec<Song> {
    let Some(img) = driver_image(elf, rel) else { return Vec::new() };
    let mut banks: std::collections::HashMap<i32, (u16, std::sync::Arc<Vec<Segment>>)> = Default::default();
    for (bank, a, e, entry) in [(47, 0x73d0, 0x7720, 279u16), (48, 0x7720, 0x78a0, 278), (49, 0x78a0, 0x7930, 277)] {
        let Some(t) = img.get(rel.driver(a)..rel.driver(e)) else { return Vec::new() };
        let segs: Vec<Segment> = t.chunks_exact(16).map(|r| Segment { start: (u32_(r, 0) & 0xfff_ffff) as usize * 2048, size: u32_(r, 4) as usize, next: u32_(r, 8) & 0xff }).collect();
        // sanity: back to back in file order
        if segs.windows(2).any(|w| w[1].start < w[0].start + w[0].size) { return Vec::new(); }
        banks.insert(bank, (rel.entry(entry), std::sync::Arc::new(segs)));
    }
    let mut names: std::collections::HashMap<usize, String> = Default::default();
    for i in 0..21 {
        let Some(r) = at(elf, rel.va(0x313030) + 8 * i, 8) else { break };
        let (song, ptr) = (i32::from_le_bytes(r[0..4].try_into().unwrap()), u32_(r, 4) as usize);
        if song < 0 || ptr < VA { continue; }
        if let Some(s) = elf.get(ptr - VA + OFF..) { let e = s.iter().position(|&b| b == 0).unwrap_or(0); names.insert(song as usize, String::from_utf8_lossy(&s[..e]).into_owned()); }
    }
    let mut stage_of: std::collections::HashMap<usize, Vec<String>> = Default::default();
    for (k, n) in stage_names.iter().enumerate().take(17) {
        if let Some(r) = at(elf, rel.va(0x31abf0) + 4 * k, 4) { stage_of.entry(u32_(r, 0) as usize).or_default().push(n.clone()); }
    }
    let mut out = Vec::new();
    for i in 0..43 {
        let Some(r) = at(elf, rel.va(0x31aca8) + 24 * i, 24) else { break };
        let v = |k: usize| i32::from_le_bytes(r[4 * k..4 * k + 4].try_into().unwrap());
        let Some((entry, segs)) = banks.get(&v(0)) else { continue };
        let mut chain = Vec::new();
        let mut cur = v(1) as usize;
        let mut loop_at = None;
        while cur < segs.len() {
            if let Some(p) = chain.iter().position(|&c| c == cur) { loop_at = Some(p); break; }
            chain.push(cur);
            let nx = segs[cur].next;
            if nx >= 0xfe { break; }
            cur = nx as usize;
        }
        let ending = (v(2) != 0 && v(3) >= 0 && (v(3) as usize) < segs.len()).then_some(v(3) as usize);
        // STATUE plays a random song from the pool at 0x31ac58 (19 entries)
        let pool = (0..19).position(|k| at(elf, rel.va(0x31ac58) + 4 * k, 4).is_some_and(|r| u32_(r, 0) as usize == i));
        let name = names.get(&i).cloned()
            .or_else(|| stage_of.get(&i).map(|s| s.join(" / ")))
            .or_else(|| pool.map(|k| format!("STATUE random pick {}", k + 1)))
            .unwrap_or_else(|| format!("Song {i} (unnamed)"));
        out.push(Song { index: i, name, entry: *entry, chain, loop_at, ending, rounds: v(4) != 0, segments: segs.clone() });
    }
    out
}

impl Song {
    fn bytes<'a>(&self, file: &[u8], segments: impl Iterator<Item = &'a usize>) -> Vec<u8> {
        segments.filter_map(|&k| self.segments.get(k)).filter_map(|s| file.get(s.start..s.start + s.size)).flatten().copied().collect()
    }
    /// The song's ADPCM data (its segments joined; the 1 KiB pads after odd-sized segments are left out).
    pub fn data(&self, file: &[u8], with_ending: bool) -> Vec<u8> {
        self.bytes(file, self.chain.iter().chain(self.ending.iter().filter(|_| with_ending)))
    }
    /// Its ending's ADPCM data (empty: it has none).
    pub fn ending_data(&self, file: &[u8]) -> Vec<u8> { self.bytes(file, self.ending.iter()) }
    /// Sample offsets (per channel) where the segments of `chain` start.
    pub fn starts(&self) -> Vec<usize> {
        self.chain.iter().scan(0, |at, &k| { let start = *at; *at += self.segments[k].size / 1024 * 896; Some(start) }).collect()
    }
    /// Sample offset (per channel) where the loop restarts.
    pub fn loop_start_samples(&self) -> Option<usize> {
        self.loop_at.and_then(|p| self.starts().get(p).copied())
    }
}

/// THEATER's MUSIC list (PAL 0x314010: 22 rows of a song's index and its name, the last, -1, EXIT): (index, name).
pub fn theater(elf: &[u8]) -> Vec<(usize, String)> {
    let row = |k: usize| {
        let r = at(elf, 0x314010 + 8 * k, 8)?;
        let index = usize::try_from(i32::from_le_bytes(r[..4].try_into().ok()?)).ok()?;
        let name = at(elf, u32::from_le_bytes(r[4..].try_into().ok()?) as usize, 32)?;
        let name = name.split(|&b| b == 0).next().filter(|n| !n.is_empty() && n.is_ascii())?;
        Some((index, String::from_utf8_lossy(name).into_owned()))
    };
    (0..21).map_while(row).collect()
}

/// A row of a THEATER cell: its kind (0 prologue, 1 epilogue, 2 movie, 3 EMBU), the story whose ending opens it (-1:
/// always open) and what it shows in turn (0 / 1 a page set, 2 a movie, 3 an EMBU, each with its number).
pub type TheaterRow = (u8, i32, Vec<[i16; 2]>);

/// THEATER's 20 cells in the grid's order (PAL 0x313AA0, 0x34 bytes each; theater.rs has the NTSC one), each its rows by
/// button.
pub fn theater_cells(elf: &[u8]) -> Vec<Vec<TheaterRow>> {
    let row = |va: usize| {
        let r = at(elf, va, 12)?;
        let word = |o: usize| r.get(o..o + 4)?.try_into().ok().map(i32::from_le_bytes);
        let (kind, list, story) = (r[1], usize::try_from(word(4)?).ok()?, word(8)?);
        if kind > 3 {
            return None;
        }
        let shows = (0..8).map_while(|k| {
            let b = at(elf, list + 4 * k, 4)?;
            let show = [i16::from_le_bytes([b[0], b[1]]), i16::from_le_bytes([b[2], b[3]])];
            (0..=3).contains(&show[0]).then_some(show)
        });
        Some((kind, story, shows.collect()))
    };
    (0..20).map(|c| (0..4).map_while(|k| row(0x313AA0 + 0x34 * c + 4 + 12 * k)).collect()).collect()
}

#[cfg(test)]
mod tests {
    /// `T4_DISC=<Tekken 4 Europe image>`: the songs with a K.O. ending and those going on by the round, as table 0x31aca8
    /// has them, and Shinjuku's parts back to back.
    #[test]
    fn endings() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let a = crate::archive::Archive::open(disc.data()?)?;
        let songs = super::songs(&a.elf, &[], a.release);
        let having = |f: fn(&super::Song) -> bool| songs.iter().filter(|s| f(s)).map(|s| s.index).collect::<Vec<_>>();
        assert_eq!(having(|s| s.ending.is_some()), [4, 5, 7, 8, 9, 10, 11]);
        assert_eq!(having(|s| s.rounds), [6, 8, 10]);
        let Some(shinjuku) = songs.iter().find(|s| s.index == 7) else { anyhow::bail!("no song 7") };
        assert_eq!((shinjuku.chain.len(), shinjuku.ending, shinjuku.loop_at), (7, Some(25), Some(1)));
        assert_eq!(shinjuku.starts().get(..3), Some(&[0, 497_280, 994_560][..]));
        assert_eq!(shinjuku.loop_start_samples(), Some(497_280));
        let list = super::theater(&a.elf);
        assert_eq!((list.len(), list[0].clone()), (21, (0, "SELECT 1P".into())));
        assert_eq!((list[13].clone(), list[20].clone()), ((13, "HEIHACHI (DEMO)".into()), (42, "RESULTS".into())));
        let cells = super::theater_cells(&a.elf);
        let rows = cells.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(rows, [4, 2, 2, 2, 3, 2, 2, 2, 4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!(cells[4][2], (1, 16, vec![[2, 23], [1, 36], [2, 24]]));
        assert_eq!(cells[8][0], (2, -1, vec![[2, 1]]));
        Ok(())
    }
}
