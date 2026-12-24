//! DATA.BIN table of contents.
//!
//! The index is not in DATA.BIN itself: it is a static array inside the game
//! executable (SLUS_203.28, at file offset 0x194380 in the USA release).
//! Each record is 16 bytes, little endian:
//!   u32 sector   start, in 2048-byte sectors relative to DATA.BIN
//!   u32 size     byte length (0 = alias/empty slot, 0xFFFFFFFF = sentinel)
//!   u32 key      per-entry 32-bit value (hash or checksum, purpose not yet known)
//!   u16 id       equals the record's position in the table
//!   u16 id2      equals id, or 0xFFFF for unused slots
//! Rather than hard-code the offset we scan the ELF for the longest run of
//! records whose id field counts 0,1,2,... which also handles other releases.
use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: u16,
    pub sector: u32,
    pub size: u32,
    pub key: u32,
    /// Ids of other table slots pointing at the same data.
    pub aliases: Vec<u16>,
}

/// The disc's release, from the boot ELF's name. The converter reads tables at their NTSC-U (SLUS_203.28)
/// addresses and entry ids; the Europe release (SCES_508.78, PAL, five languages) keeps the same data elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Release { NtscU, Pal }

impl Release {
    pub fn of(boot: &str) -> Release { if boot.starts_with("SCES_508.78") { Release::Pal } else { Release::NtscU } }
    /// The entry holding NTSC-U entry `ntsc`. PAL: TEKKEN FORCE's cards (272..276), the music streams (277..279) and
    /// everything after them up to the stages (992..1059) are 289 entries later (561..568, 1281..1348; the languages'
    /// text and pictures come first).
    /// The VS stage select's pictures (113) are PAL's 242, the common motion bank (19) PAL's 64.
    pub fn entry(self, ntsc: u16) -> u16 {
        match (self, ntsc) {
            (Release::Pal, 113) => 242,
            // (the banners' font, the global SE, the announcer: PAL's own file 5 comes between them)
            (Release::Pal, 2 | 3) => ntsc + 1,
            (Release::Pal, 5) => 6,
            // (the common motion bank: the languages' files come before it)
            (Release::Pal, 19 | 21 | 22) => ntsc + 45,
            // (the movies)
            (Release::Pal, 48..=75) => ntsc + 129,
            (Release::Pal, 272..=1059) => ntsc + 289,
            // (the demonstrations' floor, the fight HUD's pictures and name plates, TEKKEN FORCE's HUD: PAL's 1385 /
            // 1386 / 1387 / 1390)
            (Release::Pal, 1096 | 1097 | 1098 | 1101) => ntsc + 289,
            _ => ntsc,
        }
    }
    /// NTSC-U entry id of an entry of this release (the inverse of `entry`).
    pub fn ntsc_entry(self, id: u16) -> u16 { if self == Release::Pal && (561..=1348).contains(&id) { id - 289 } else { id } }
    /// Address of an NTSC-U table in this release's executable; 0 where it is not known.
    /// PAL: found by the code that reads each table (0x215cf8 the IOP modules, 0x257cb0 the shadow darkness) or by its
    /// contents (the song tables, the SE descriptors, the shorelines).
    pub fn va(self, ntsc: usize) -> usize {
        if self == Release::NtscU { return ntsc; }
        ntsc + match ntsc {
            0x2daf70 => 0xd70,
            0x2e3b00 => 0xe00,
            0x300170 => 0xe38,
            0x313030 => 0xfe0,
            // (the K.O. table, the slots' voices, the name voices: TIME UP's pointer, the slots' 0, 1, 2, ...)
            0x30b998 | 0x30e100 | 0x30ed80 => 0xf80,
            0x31a5c8 | 0x31d690 | 0x31abf0 | 0x31ac58 | 0x31aca8 | 0x31b190 | 0x31cc00 => 0x2740,
            0x329f30 | 0x32a2e0 | 0x32a320 | 0x329708 => 0x2980,
            // (the story records and blocks: found by their shapes, 22 records of 8 or 9 fights)
            0x2b8e60 | 0x2ba620 => 0xd00,
            // (the movies' subtitle cue lists and their groups' first line ids: found by their shapes)
            0x31d878 | 0x31d958 => 0x2900,
            _ => return 0,
        }
    }
    /// Offset of an NTSC-U zsiopdrv.irx table (the stream segment tables) in this release's driver image.
    pub fn driver(self, ntsc: usize) -> usize { ntsc + if self == Release::Pal { 0x30 } else { 0 } }
}

pub struct Index {
    pub elf_offset: usize,
    pub slots: usize,
    pub entries: Vec<Entry>,
}

fn rec(elf: &[u8], off: usize) -> (u32, u32, u32, u16, u16) {
    let w = |o: usize| u32::from_le_bytes(elf[off + o..off + o + 4].try_into().unwrap());
    let id = w(12);
    (w(0), w(4), w(8), id as u16, (id >> 16) as u16)
}

pub fn locate(elf: &[u8], data_size: u64) -> Result<Index> {
    let max_sector = (data_size / 2048) as u32;
    let mut best = (0usize, 0usize);
    let mut off = 0;
    while off + 16 <= elf.len() {
        let (_, _, _, id, id2) = rec(elf, off);
        if id == 0 && (id2 == 0 || id2 == 0xffff) {
            let mut n = 0usize;
            while off + (n + 1) * 16 <= elf.len() {
                let (s, _, _, id, id2) = rec(elf, off + n * 16);
                if id as usize != n || !(id2 == id || id2 == 0xffff) || s > max_sector {
                    break;
                }
                n += 1;
            }
            if n > best.1 {
                best = (off, n);
            }
        }
        off += 4;
    }
    let (elf_offset, slots) = best;
    if slots < 64 {
        bail!("could not find DATA.BIN index in executable (best run {slots})");
    }
    let mut by_loc: std::collections::BTreeMap<(u32, u32), Entry> = Default::default();
    for n in 0..slots {
        let (sector, size, key, id, _) = rec(elf, elf_offset + n * 16);
        if size == 0 || size == u32::MAX {
            continue;
        }
        if sector as u64 * 2048 + size as u64 > data_size {
            continue;
        }
        by_loc
            .entry((sector, size))
            .and_modify(|e| e.aliases.push(id))
            .or_insert(Entry { id, sector, size, key, aliases: vec![] });
    }
    Ok(Index { elf_offset, slots, entries: by_loc.into_values().collect() })
}

/// Read the game's stage name table from the executable: an array of pointers
/// to strings starting with "AIRPORT" (slots A..Z; unused slots read "err(X)").
/// ELF file offset -> virtual address: va = off - 0x1080 + 0x180080 (SLUS_203.28).
pub fn stage_names(elf: &[u8]) -> Vec<String> {
    let va_of = |off: usize| (off as u32).wrapping_sub(0x1080).wrapping_add(0x18_0080);
    let off_of = |va: u32| (va.wrapping_sub(0x18_0080).wrapping_add(0x1080)) as usize;
    let cstr = |va: u32| -> Option<String> {
        let o = off_of(va);
        if o >= elf.len() { return None; }
        let end = elf[o..].iter().position(|&b| b == 0)? + o;
        let s = &elf[o..end];
        (!s.is_empty() && s.len() < 40 && s.iter().all(|&b| (32..127).contains(&b))).then(|| String::from_utf8_lossy(s).into_owned())
    };
    let Some(pos) = elf.windows(8).position(|w| w == b"AIRPORT\0") else { return vec![] };
    let target = va_of(pos).to_le_bytes();
    let mut o = 0;
    while o + 4 <= elf.len() {
        if elf[o..o + 4] == target {
            let names: Vec<String> = (0..26).map_while(|k| {
                let q = o + 4 * k;
                (q + 4 <= elf.len()).then(|| u32::from_le_bytes(elf[q..q + 4].try_into().unwrap())).and_then(cstr)
            }).collect();
            if names.len() >= 17 && names.iter().any(|n| n.starts_with("err(")) {
                return names.into_iter().enumerate().map(|(k, n)| {
                    if n.starts_with("err(") { format!("Stage {}", (b'A' + k as u8) as char) } else { n }
                }).collect();
            }
        }
        o += 4;
    }
    vec![]
}

/// Full character names from the executable's roster table (array of string
/// pointers starting with "Steve Fox"), in roster order.
pub fn character_names(elf: &[u8]) -> Vec<String> {
    let va_of = |off: usize| (off as u32).wrapping_sub(0x1080).wrapping_add(0x18_0080);
    let off_of = |va: u32| (va.wrapping_sub(0x18_0080).wrapping_add(0x1080)) as usize;
    let cstr = |va: u32| -> Option<String> {
        let o = off_of(va);
        if o >= elf.len() { return None; }
        let end = elf[o..].iter().position(|&b| b == 0)? + o;
        let s = &elf[o..end];
        (!s.is_empty() && s.len() < 40 && s.iter().all(|&b| (32..127).contains(&b))).then(|| String::from_utf8_lossy(s).into_owned())
    };
    let Some(pos) = elf.windows(10).position(|w| w == b"Steve Fox\0") else { return vec![] };
    let target = va_of(pos).to_le_bytes();
    let Some(o) = (0..elf.len().saturating_sub(4)).step_by(4).find(|&o| elf[o..o + 4] == target) else { return vec![] };
    (0..32).map_while(|k| {
        let q = o + 4 * k;
        (q + 4 <= elf.len()).then(|| u32::from_le_bytes(elf[q..q + 4].try_into().unwrap())).and_then(cstr)
    }).collect()
}

/// The game's character slot table (VA 0x30e100, 112 slots x 28 bytes): u16 block, u16 costume,
/// i32 roster index (into the full-name table), i32 bank-pair index, ... Slot s owns DATA.BIN
/// entries 320 + 6s .. 325 + 6s: [small, motion bank, model A, model B, voice, voice]
/// (entry ids computed by the loader at 0x197100). Returns (roster, costume) per slot, or an
/// empty list when the table does not look right (slot 0 must be Paul, roster 18).
/// Character id (+8 of the slot table rows; compared by move-list requirements 0x7b / 0x7c).
pub fn character_ids(elf: &[u8]) -> Vec<i32> {
    let off = slot_table(elf);
    (0..112).map_while(|k| elf.get(off + 28 * k + 8..off + 28 * k + 12).map(|b| i32::from_le_bytes(b.try_into().unwrap()))).collect()
}

/// The slot table's file offset: NTSC-U's VA 0x30e100, PAL's 0x30f080 (the one whose first row is Paul's, roster 18).
fn slot_table(elf: &[u8]) -> usize {
    let at = |va: usize| va - 0x18_0080 + 0x1080;
    [0x30e100, 0x30f080].into_iter().map(at).find(|&o| elf.get(o + 4..o + 8) == Some(&18i32.to_le_bytes()[..])).unwrap_or(at(0x30e100))
}

pub fn character_slots(elf: &[u8]) -> Vec<(i32, u16)> {
    let off = slot_table(elf);
    let rows: Vec<(i32, u16)> = (0..112).map_while(|k| {
        let o = off + 28 * k;
        let b = elf.get(o..o + 8)?;
        Some((i32::from_le_bytes(b[4..8].try_into().unwrap()), u16::from_le_bytes([b[2], b[3]])))
    }).collect();
    if rows.first().map(|r| r.0) != Some(18) || rows.iter().any(|r| !(0..32).contains(&r.0)) { return Vec::new(); }
    rows
}

/// Each character's costumes as the select screen offers them (PAL 0x1E4038): its row of the table at VA 0x2BB320 (12
/// bytes a character: +0 the slots' list, +4 how many), each slot with its slot row's +0x18 test: "open" (0x1E3018),
/// "never" (0x1E3010), "unlock" (0x1EC6E0: the character unlocked in the save). Empty for a release whose table is not
/// known.
pub fn costumes(elf: &[u8], rel: Release) -> Vec<Vec<(u16, &'static str)>> {
    if rel != Release::Pal { return Vec::new(); }
    let at = |va: usize| va.checked_sub(0x18_0080).map(|o| o + 0x1080);
    let word = |va: usize| at(va).and_then(|o| elf.get(o..o + 4)).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let slots = slot_table(elf);
    (0..19).map_while(|c| {
        let (list, n) = (word(0x2b_b320 + 12 * c)? as usize, word(0x2b_b324 + 12 * c)? & 0xFFFF);
        (2..=4).contains(&n).then_some(())?;
        (0..n as usize).map(|k| {
            let s = word(list + 4 * k)?;
            let test = elf.get(slots + 28 * s as usize + 0x18..slots + 28 * s as usize + 0x1C)?;
            Some((s as u16, match u32::from_le_bytes(test.try_into().unwrap()) {
                0x1E_3018 => "open",
                0x1E_3010 => "never",
                _ => "unlock",
            }))
        }).collect::<Option<Vec<_>>>()
    }).collect()
}
