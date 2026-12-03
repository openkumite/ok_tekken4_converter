//! Motion banks (e.g. section 0 of entries 417/423/...): bit-packed keyframe
//! curves, decoded exactly like the game's sampler (ELF function 0x184504).
//!
//! Bank: u16 version (1), u16 motion count, u16 tracks (23), u16 tracks,
//!       then count x u32 offsets (relative to the bank start; duplicates alias).
//! Motion: u16 frame count; 69 x i16 first-frame values (23 tracks x 3) at +2;
//!         69 x i16 last-frame values at +0x8C; u16 block offsets (in u16
//!         units from the motion start) at +0x116, one per 16-frame block.
//! A block holds, per channel, a u16 header (low 9 bits: channel length in
//! u16 units, high 7 bits: start of the bit stream) followed by a little-
//! endian bit stream of 4-bit codes. Code 0 keeps the value; 1..6 add a biased
//! 6/4/2/2/4/6-bit delta (-84.., -20.., -4.., +1.., +5.., +21..); 7 sets a 12-bit
//! signed absolute value; codes 8..15 are 0..7 plus a 4-bit repeat count.
//! Values are shifted left by 2 for tracks 0, 1 and 6 (translations) and by 4
//! otherwise. Rotations are 16-bit angles (65536 = 360 degrees).
//! Sampling frame f >= 1 starts from the first-frame values and applies the
//! block (f-1)/16 for ((f-1)%16)+1 steps.

pub const CHANNELS: usize = 69;

fn rd(m: &[u8], o: usize) -> u16 { m.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0) }

pub struct Bank { pub offsets: Vec<usize> }

pub fn parse_bank(s: &[u8]) -> Option<Bank> {
    if s.len() < 16 || rd(s, 0) != 1 || rd(s, 4) != 23 { return None; }
    let n = rd(s, 2) as usize;
    if n == 0 || 8 + 4 * n > s.len() { return None; }
    let offsets: Vec<usize> = (0..n).map(|k| u32::from_le_bytes(s[8 + 4 * k..12 + 4 * k].try_into().unwrap()) as usize).collect();
    offsets.iter().all(|&o| o >= 8 + 4 * n && o + 0x118 < s.len()).then_some(Bank { offsets })
}

pub fn frames(m: &[u8]) -> usize { rd(m, 0) as usize }

pub fn sample(m: &[u8], frame: usize) -> [i16; CHANNELS] {
    let count = rd(m, 0) as usize;
    let mut out = [0i16; CHANNELS];
    if frame + 1 >= count {
        for c in 0..CHANNELS { out[c] = rd(m, 0x8c + 2 * c) as i16; }
        return out;
    }
    for c in 0..CHANNELS { out[c] = rd(m, 2 + 2 * c) as i16; }
    if frame == 0 { return out; }
    let blk = (frame - 1) >> 4;
    let steps = ((frame - 1) & 15) + 1;
    let mut p = 2 * rd(m, 0x116 + 2 * blk) as usize;
    for (ch, slot) in out.iter_mut().enumerate() {
        let start = p;
        let h = rd(m, p) as u32;
        p += 2;
        let mut buf = h >> 9;
        let mut bits = 7u32;
        let next = start + 2 * (h & 0x1ff) as usize;
        let shift = if (0x00ff_ffbcu32 >> (ch / 3)) & 1 == 1 { 4 } else { 2 };
        let mut v = *slot as i32;
        let (mut rep, mut code) = (0u32, 0u32);
        for _ in 0..steps {
            if bits < 16 { buf += (rd(m, p) as u32) << bits; p += 2; bits += 16; }
            if rep > 0 { rep -= 1; } else {
                code = buf & 15; buf >>= 4; bits -= 4;
                if code >= 8 { rep = (buf & 15) + 1; buf >>= 4; bits -= 4; code -= 8; }
            }
            match code {
                0 => {}
                7 => {
                    if bits < 12 { buf += (rd(m, p) as u32) << bits; p += 2; bits += 16; }
                    let x = ((buf & 0xfff) as i32) << 20 >> 20;
                    buf >>= 12; bits -= 12;
                    v = ((x << shift) as i16) as i32;
                }
                c => {
                    let (bias, nb) = [(0, 0), (-84, 6), (-20, 4), (-4, 2), (1, 2), (5, 4), (21, 6)][c as usize];
                    let x = (buf & ((1 << nb) - 1)) as i32 + bias;
                    buf >>= nb; bits -= nb;
                    v = ((v + (x << shift)) as i16) as i32;
                }
            }
        }
        *slot = v as i16;
        p = next;
    }
    out
}

/// Sample a motion with `n` tracks (body: 23; hand-pose banks: 15). First-frame values at +2,
/// last-frame values at +2 + 6n, block table at +2 + 12n (for n = 23: 0x8c and 0x116).
/// `shift(track)`: 2 for translation tracks, 4 for rotations.
pub fn sample_n(m: &[u8], frame: usize, n: usize, shift: impl Fn(usize) -> u32) -> Vec<i16> {
    let ch = 3 * n;
    let count = rd(m, 0) as usize;
    if frame + 1 >= count { return (0..ch).map(|c| rd(m, 2 + 6 * n + 2 * c) as i16).collect(); }
    let mut out: Vec<i16> = (0..ch).map(|c| rd(m, 2 + 2 * c) as i16).collect();
    if frame == 0 { return out; }
    let blk = (frame - 1) >> 4;
    let steps = ((frame - 1) & 15) + 1;
    let mut p = 2 * rd(m, 2 + 12 * n + 2 * blk) as usize;
    for (c, slot) in out.iter_mut().enumerate() {
        let start = p;
        let h = rd(m, p) as u32;
        p += 2;
        let (mut buf, mut bits) = (h >> 9, 7u32);
        let next = start + 2 * (h & 0x1ff) as usize;
        let sh = shift(c / 3);
        let mut v = *slot as i32;
        let (mut rep, mut code) = (0u32, 0u32);
        for _ in 0..steps {
            if bits < 16 { buf += (rd(m, p) as u32) << bits; p += 2; bits += 16; }
            if rep > 0 { rep -= 1; } else {
                code = buf & 15; buf >>= 4; bits -= 4;
                if code >= 8 { rep = (buf & 15) + 1; buf >>= 4; bits -= 4; code -= 8; }
            }
            match code {
                0 => {}
                7 => {
                    if bits < 12 { buf += (rd(m, p) as u32) << bits; p += 2; bits += 16; }
                    let x = ((buf & 0xfff) as i32) << 20 >> 20;
                    buf >>= 12; bits -= 12;
                    v = ((x << sh) as i16) as i32;
                }
                c => {
                    let (bias, nb) = [(0, 0), (-84, 6), (-20, 4), (-4, 2), (1, 2), (5, 4), (21, 6)][c as usize];
                    let x = (buf & ((1 << nb) - 1)) as i32 + bias;
                    buf >>= nb; bits -= nb;
                    v = ((v + (x << sh)) as i16) as i32;
                }
            }
        }
        *slot = v as i16;
        p = next;
    }
    out
}

/// Hand-pose bank (section 1 of a fighter's motion-bank entry; common: entry 22 section 1):
/// version 1, one motion, 15 tracks (thumb, index, middle, ring, pinky x 3 joints) with a u16
/// track-type table after the offsets; each of its frames is one hand pose (applied by 0x184028).
/// Returns per pose the 45 channel values (rotation tracks, decoded like body rotations).
pub fn hand_poses(s: &[u8]) -> Option<Vec<Vec<i16>>> {
    if s.len() < 16 || rd(s, 0) != 1 || rd(s, 2) != 1 || rd(s, 4) != 15 { return None; }
    let off = (u32::from_le_bytes(s[8..12].try_into().unwrap()) & !1) as usize;
    let types: Vec<u16> = (0..15).map(|i| rd(s, 12 + 2 * i)).collect();
    let m = s.get(off..)?;
    let frames = rd(m, 0) as usize;
    if frames == 0 || frames > 256 { return None; }
    Some((0..frames).map(|f| sample_n(m, f, 15, |t| if (5..=8).contains(&types[t]) { 4 } else { 2 })).collect())
}
