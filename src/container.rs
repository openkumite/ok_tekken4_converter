//! Generic section container used by most DATA.BIN entries.
//!
//! The first 1024 32-bit words (4 KiB) of these files are stored as
//! `key - value`, where `key = slot_id - 1` (the entry's first index slot);
//! the rest of the file is plain. `unkey` reverses this in place. Decoded layout:
//!   u32 count
//!   count x { u32 offset, u32 size }
//! The first offset is the header size; sections are contiguous and the last
//! one ends at the end of the file. Section payloads are stored as-is.
//! 388 of the 562 non-media entries use this layout.
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub offset: u32,
    pub size: u32,
}

fn word(d: &[u8], o: usize) -> u32 { u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }

pub fn parse(d: &[u8], slot_id: u16) -> Option<Vec<Section>> {
    if d.len() < 12 {
        return None;
    }
    let key = (slot_id as u32).wrapping_sub(1);
    let dec = |o: usize| key.wrapping_sub(word(d, o));
    let n = dec(0) as usize;
    if n == 0 || n > 4096 || 4 + 8 * n > d.len() {
        return None;
    }
    let secs: Vec<Section> = (0..n).map(|k| Section { offset: dec(4 + 8 * k), size: dec(8 + 8 * k) }).collect();
    let hdr = 4 + 8 * n as u32;
    if secs[0].offset < hdr || secs[0].offset > hdr + 0x80 {
        return None;
    }
    let chained = secs.windows(2).filter(|w| w[0].offset.wrapping_add(w[0].size) == w[1].offset).count();
    let ends_at_eof = secs.iter().any(|s| s.offset as u64 + s.size as u64 == d.len() as u64);
    let in_bounds = secs.iter().all(|s| s.offset as u64 + s.size as u64 <= d.len() as u64 || s.size == u32::MAX);
    (chained + 2 >= n && ends_at_eof && in_bounds).then_some(secs)
}

/// Number of leading 32-bit words that are keyed.
pub const KEYED_WORDS: usize = 1024;

/// Decode the keyed prefix in place.
pub fn unkey(d: &mut [u8], slot_id: u16) {
    let key = (slot_id as u32).wrapping_sub(1);
    let n = (d.len() / 4).min(KEYED_WORDS);
    for k in 0..n {
        let w = word(d, k * 4);
        d[k * 4..k * 4 + 4].copy_from_slice(&key.wrapping_sub(w).to_le_bytes());
    }
}

/// Heuristic for files outside the container layout that still use the keyed
/// prefix: in plain data the most common word is 0, which keyed storage turns
/// into `key` itself. Keyed if `key` appears more often than 0 (and at least 8 times).
pub fn looks_keyed(d: &[u8], slot_id: u16) -> bool {
    let key = (slot_id as u32).wrapping_sub(1);
    let n = (d.len() / 4).min(KEYED_WORDS);
    let (mut k, mut z) = (0, 0);
    for i in 0..n {
        match word(d, i * 4) { w if w == key => k += 1, 0 => z += 1, _ => {} }
    }
    k >= 8 && k > z
}
