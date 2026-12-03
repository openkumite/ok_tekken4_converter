//! The IPU movies (the title's lightning, file 235 / 236; the select's sky, 246): a 16-byte header, then u16 width / 16,
//! u16 height / 16, u16 frames and at +0x14 a table of (u32 offset from +0x10, u32 size); each frame what the PS2's IPU
//! decodes with one IDEC: a flags byte (0x80 MPEG-1 blocks, 0x40 the non-linear quantiser, 0x20 intra VLC table one,
//! 0x10 the alternate scan, 4 a DCT type bit per macroblock, 3 the DC precision) and the macroblocks in raster order with
//! no slices (the DC predictors run on across rows; every macroblock but the first has its address increment "1"),
//! then 00 00 01 B0. Decoded here as MPEG-2 intra macroblocks with the default intra matrix, as ffmpeg's ipu decoder.
//! The code tables are ITU-T H.262's B.12-B.15 (as filmcraft-mpeg2v writes them, MIT / Apache-2.0).

use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The frames of IPU movie file `d`: its size and each frame's bytes.
pub fn frames(d: &[u8]) -> Option<(usize, usize, Vec<&[u8]>)> {
    let c = d.get(16..)?;
    let u16_ = |o: usize| c.get(o..o + 2).and_then(|b| b.try_into().ok()).map(|b| u16::from_le_bytes(b) as usize);
    let u32_ = |o: usize| c.get(o..o + 4).and_then(|b| b.try_into().ok()).map(|b| u32::from_le_bytes(b) as usize);
    let (w, h, n) = (u16_(0)? * 16, u16_(2)? * 16, u16_(4)?);
    if w == 0 || h == 0 || n == 0 || n > 4096 {
        return None;
    }
    let f = (0..n)
        .map(|i| c.get(0x10 + u32_(0x14 + 8 * i)?..0x10 + u32_(0x14 + 8 * i)? + u32_(0x18 + 8 * i)?))
        .collect::<Option<Vec<_>>>()?;
    Some((w, h, f))
}

struct Bits<'a> {
    d: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<u32> {
        let b = self.d.get(self.at / 8).context("the frame ends early")?;
        self.at += 1;
        Ok(u32::from(b >> (7 - (self.at - 1) % 8) & 1))
    }
    fn read(&mut self, n: u32) -> Result<u32> {
        (0..n).try_fold(0, |v, _| Ok(v << 1 | self.bit()?))
    }
    /// A code of table `t` (its value: `run | level << 6`, or EOB / ESCAPE).
    fn code(&mut self, t: &HashMap<(u32, u32), i16>) -> Result<i16> {
        let mut v = 0;
        for n in 1..=17 {
            v = v << 1 | self.bit()?;
            if let Some(&x) = t.get(&(n, v)) {
                return Ok(x);
            }
        }
        bail!("a bad code")
    }
}

const EOB: i16 = -1;
const ESCAPE: i16 = -2;
const fn rl(run: i16, level: i16) -> i16 {
    run | level << 6
}

fn table(codes: &[&[(&str, i16)]]) -> HashMap<(u32, u32), i16> {
    codes
        .iter()
        .flat_map(|t| t.iter())
        .map(|(s, v)| {
            let bits: Vec<u32> = s.chars().filter_map(|c| c.to_digit(2)).collect();
            ((bits.len() as u32, bits.iter().fold(0, |a, b| a << 1 | b)), *v)
        })
        .collect()
}

struct Tables {
    dc: [HashMap<(u32, u32), i16>; 2],
    dct: [HashMap<(u32, u32), i16>; 2],
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| Tables {
        dc: [table(&[DC_LUMA]), table(&[DC_CHROMA])],
        dct: [table(&[DCT_ZERO, DCT_ZERO_LONG, DCT_MID_SHARED, DCT_LONG]), table(&[DCT_ONE, DCT_MID_SHARED, DCT_LONG])],
    })
}

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];
const ALTERNATE: [usize; 64] = [
    0, 8, 16, 24, 1, 9, 2, 10, 17, 25, 32, 40, 48, 56, 57, 49, 41, 33, 26, 18, 3, 11, 4, 12, 19, 27, 34, 42, 50, 58,
    35, 43, 51, 59, 20, 28, 5, 13, 6, 14, 21, 29, 36, 44, 52, 60, 37, 45, 53, 61, 22, 30, 7, 15, 23, 31, 38, 46, 54,
    62, 39, 47, 55, 63,
];
const INTRA: [i32; 64] = [
    8, 16, 19, 22, 26, 27, 29, 34, 16, 16, 22, 24, 27, 29, 34, 37, 19, 22, 26, 27, 29, 34, 34, 38, 22, 22, 26, 27, 29,
    34, 37, 40, 22, 26, 27, 29, 32, 35, 40, 48, 26, 27, 29, 32, 35, 40, 48, 58, 26, 27, 29, 34, 38, 46, 56, 69, 27, 29,
    35, 38, 46, 56, 69, 83,
];
const NON_LINEAR_Q: [i32; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64, 72, 80, 88, 96, 104,
    112,
];

/// The 8 x 8 inverse DCT (the reference's separable float form), rounded to 0-255.
fn idct(b: &[i32; 64]) -> [u8; 64] {
    let c = |u: usize, x: usize| {
        let k = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        k * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos() / 2.0
    };
    let at = |a: &[f64; 64], i: usize| a.get(i).copied().unwrap_or(0.0);
    let b: [f64; 64] = std::array::from_fn(|i| f64::from(b.get(i).copied().unwrap_or(0)));
    let t: [f64; 64] = std::array::from_fn(|i| (0..8).map(|u| c(u, i % 8) * at(&b, i / 8 * 8 + u)).sum());
    std::array::from_fn(|i| {
        (0..8).map(|v| c(v, i / 8) * at(&t, v * 8 + i % 8)).sum::<f64>().round().clamp(0.0, 255.0) as u8
    })
}

/// Frame `f` of a `w` x `h` IPU movie as RGB (BT.601 limited range, as the IPU's colour conversion).
pub fn decode(f: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    let t = tables();
    let mut b = Bits { d: f, at: 0 };
    let flags = b.read(8)?;
    if flags & 0x80 != 0 {
        bail!("MPEG-1 blocks");
    }
    let (dcpr, scan) = (flags & 3, if flags & 0x10 != 0 { &ALTERNATE } else { &ZIGZAG });
    let dct = if flags & 0x20 != 0 { &t.dct[1] } else { &t.dct[0] };
    let (cw, ch) = (w / 2, h / 2);
    let (mut y, mut cb, mut cr) = (vec![0u8; w * h], vec![0u8; cw * ch], vec![0u8; cw * ch]);
    let mut last = [128i32 << dcpr; 3];
    let mut q = 2;
    for my in 0..h / 16 {
        for mx in 0..w / 16 {
            if (mx, my) != (0, 0) && b.bit()? != 1 {
                bail!("a macroblock address past the next");
            }
            let quant = match b.bit()? {
                1 => false,
                _ if b.bit()? == 1 => true,
                _ => bail!("a macroblock type not intra"),
            };
            let field = flags & 4 != 0 && b.bit()? == 1;
            if quant {
                let code = b.read(5)? as usize;
                q = if flags & 0x40 != 0 { NON_LINEAR_Q.get(code).copied().unwrap_or(0) } else { 2 * code as i32 };
            }
            for n in 0..6usize {
                let comp = n.saturating_sub(3);
                let size = b.code(if n >= 4 { &t.dc[1] } else { &t.dc[0] })? as u32;
                let diff = match size {
                    0 => 0,
                    s => {
                        let v = b.read(s)? as i32;
                        if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
                    }
                };
                let dc = last.get_mut(comp).context("a block past the chroma")?;
                *dc += diff;
                let mut blk = [0i32; 64];
                blk[0] = *dc << (3 - dcpr);
                let (mut i, mut sum) = (0usize, blk[0]);
                loop {
                    let v = b.code(dct)?;
                    let (run, level) = match v {
                        EOB => break,
                        ESCAPE => {
                            let run = b.read(6)? as usize;
                            let l = b.read(12)? as i32;
                            (run, if l >= 2048 { l - 4096 } else { l })
                        }
                        v => ((v & 63) as usize, if b.bit()? == 1 { -(i32::from(v >> 6)) } else { i32::from(v >> 6) }),
                    };
                    i += run + 1;
                    let j = *scan.get(i).context("a block past 64 coefficients")?;
                    let l = ((level.abs() * q * INTRA.get(j).copied().unwrap_or(16)) >> 4).min(2047) * level.signum();
                    if let Some(x) = blk.get_mut(j) {
                        *x = l;
                    }
                    sum += l;
                }
                if sum & 1 == 0 {
                    blk[63] ^= 1;
                }
                let px = idct(&blk);
                // (luma 0-3: left / right, top / bottom; a field DCT's lines alternate)
                let (plane, stride, x0, y0, step) = match n {
                    4 => (&mut cb, cw, mx * 8, my * 8, 1),
                    5 => (&mut cr, cw, mx * 8, my * 8, 1),
                    _ if field => (&mut y, w, mx * 16 + n % 2 * 8, my * 16 + n / 2, 2),
                    _ => (&mut y, w, mx * 16 + n % 2 * 8, my * 16 + n / 2 * 8, 1),
                };
                for r in 0..8 {
                    let o = (y0 + r * step) * stride + x0;
                    let row = px.get(r * 8..r * 8 + 8).context("a block's row")?;
                    plane.get_mut(o..o + 8).context("a block off the picture")?.copy_from_slice(row);
                }
            }
        }
    }
    let mut out = Vec::with_capacity(w * h * 3);
    for py in 0..h {
        for px in 0..w {
            let c = py / 2 * cw + px / 2;
            let at = |p: &[u8], i: usize, d: u8| i32::from(p.get(i).copied().unwrap_or(d));
            let (l, u, v) = (298 * (at(&y, py * w + px, 16) - 16), at(&cb, c, 128) - 128, at(&cr, c, 128) - 128);
            for k in [l + 409 * v, l - 100 * u - 208 * v, l + 516 * u] {
                out.push(((k + 128) >> 8).clamp(0, 255) as u8);
            }
        }
    }
    Ok(out)
}

const DC_LUMA: &[(&str, i16)] = &[
    ("100", 0),
    ("00", 1),
    ("01", 2),
    ("101", 3),
    ("110", 4),
    ("1110", 5),
    ("11110", 6),
    ("111110", 7),
    ("1111110", 8),
    ("11111110", 9),
    ("111111110", 10),
    ("111111111", 11),
];
const DC_CHROMA: &[(&str, i16)] = &[
    ("00", 0),
    ("01", 1),
    ("10", 2),
    ("110", 3),
    ("1110", 4),
    ("11110", 5),
    ("111110", 6),
    ("1111110", 7),
    ("11111110", 8),
    ("111111110", 9),
    ("1111111110", 10),
    ("1111111111", 11),
];
/// Table zero's codes for levels 12-15 at run 0 (table one has shorter ones).
const DCT_ZERO_LONG: &[(&str, i16)] = &[
    ("0000 0000 1101 0", rl(0, 12)),
    ("0000 0000 1100 1", rl(0, 13)),
    ("0000 0000 1100 0", rl(0, 14)),
    ("0000 0000 1011 1", rl(0, 15)),
];

/// Codes from "0000 0000 1" on, common to tables zero and one (sign bit excluded).
const DCT_LONG: &[(&str, i16)] = &[
    ("0000 0000 1011 0", rl(1, 6)),
    ("0000 0000 1010 1", rl(1, 7)),
    ("0000 0000 1010 0", rl(2, 5)),
    ("0000 0000 1001 1", rl(3, 4)),
    ("0000 0000 1001 0", rl(5, 3)),
    ("0000 0000 1000 1", rl(9, 2)),
    ("0000 0000 1000 0", rl(10, 2)),
    ("0000 0000 1111 1", rl(22, 1)),
    ("0000 0000 1111 0", rl(23, 1)),
    ("0000 0000 1110 1", rl(24, 1)),
    ("0000 0000 1110 0", rl(25, 1)),
    ("0000 0000 1101 1", rl(26, 1)),
    ("0000 0000 0111 11", rl(0, 16)),
    ("0000 0000 0111 10", rl(0, 17)),
    ("0000 0000 0111 01", rl(0, 18)),
    ("0000 0000 0111 00", rl(0, 19)),
    ("0000 0000 0110 11", rl(0, 20)),
    ("0000 0000 0110 10", rl(0, 21)),
    ("0000 0000 0110 01", rl(0, 22)),
    ("0000 0000 0110 00", rl(0, 23)),
    ("0000 0000 0101 11", rl(0, 24)),
    ("0000 0000 0101 10", rl(0, 25)),
    ("0000 0000 0101 01", rl(0, 26)),
    ("0000 0000 0101 00", rl(0, 27)),
    ("0000 0000 0100 11", rl(0, 28)),
    ("0000 0000 0100 10", rl(0, 29)),
    ("0000 0000 0100 01", rl(0, 30)),
    ("0000 0000 0100 00", rl(0, 31)),
    ("0000 0000 0011 000", rl(0, 32)),
    ("0000 0000 0010 111", rl(0, 33)),
    ("0000 0000 0010 110", rl(0, 34)),
    ("0000 0000 0010 101", rl(0, 35)),
    ("0000 0000 0010 100", rl(0, 36)),
    ("0000 0000 0010 011", rl(0, 37)),
    ("0000 0000 0010 010", rl(0, 38)),
    ("0000 0000 0010 001", rl(0, 39)),
    ("0000 0000 0010 000", rl(0, 40)),
    ("0000 0000 0011 111", rl(1, 8)),
    ("0000 0000 0011 110", rl(1, 9)),
    ("0000 0000 0011 101", rl(1, 10)),
    ("0000 0000 0011 100", rl(1, 11)),
    ("0000 0000 0011 011", rl(1, 12)),
    ("0000 0000 0011 010", rl(1, 13)),
    ("0000 0000 0011 001", rl(1, 14)),
    ("0000 0000 0001 0011", rl(1, 15)),
    ("0000 0000 0001 0010", rl(1, 16)),
    ("0000 0000 0001 0001", rl(1, 17)),
    ("0000 0000 0001 0000", rl(1, 18)),
    ("0000 0000 0001 0100", rl(6, 3)),
    ("0000 0000 0001 1010", rl(11, 2)),
    ("0000 0000 0001 1001", rl(12, 2)),
    ("0000 0000 0001 1000", rl(13, 2)),
    ("0000 0000 0001 0111", rl(14, 2)),
    ("0000 0000 0001 0110", rl(15, 2)),
    ("0000 0000 0001 0101", rl(16, 2)),
    ("0000 0000 0001 1111", rl(27, 1)),
    ("0000 0000 0001 1110", rl(28, 1)),
    ("0000 0000 0001 1101", rl(29, 1)),
    ("0000 0000 0001 1100", rl(30, 1)),
    ("0000 0000 0001 1011", rl(31, 1)),
];

/// "0000 0001 xxxx" codes of both tables (table one replaces the six marked `*` with shorter ones).
const DCT_MID_SHARED: &[(&str, i16)] = &[
    ("0000 0001 1100", rl(3, 3)),
    ("0000 0001 0010", rl(4, 3)),
    ("0000 0001 1110", rl(6, 2)),
    ("0000 0001 0101", rl(7, 2)),
    ("0000 0001 0001", rl(8, 2)),
    ("0000 0001 1111", rl(17, 1)),
    ("0000 0001 1010", rl(18, 1)),
    ("0000 0001 1001", rl(19, 1)),
    ("0000 0001 0111", rl(20, 1)),
    ("0000 0001 0110", rl(21, 1)),
];

/// B.14: DCT coefficients table zero (the "1s" first-coefficient code is handled by the caller).
const DCT_ZERO: &[(&str, i16)] = &[
    ("10", EOB),
    ("11", rl(0, 1)),
    ("011", rl(1, 1)),
    ("0100", rl(0, 2)),
    ("0101", rl(2, 1)),
    ("0010 1", rl(0, 3)),
    ("0011 1", rl(3, 1)),
    ("0011 0", rl(4, 1)),
    ("0001 10", rl(1, 2)),
    ("0001 11", rl(5, 1)),
    ("0001 01", rl(6, 1)),
    ("0001 00", rl(7, 1)),
    ("0000 110", rl(0, 4)),
    ("0000 100", rl(2, 2)),
    ("0000 111", rl(8, 1)),
    ("0000 101", rl(9, 1)),
    ("0000 01", ESCAPE),
    ("0010 0110", rl(0, 5)),
    ("0010 0001", rl(0, 6)),
    ("0010 0101", rl(1, 3)),
    ("0010 0100", rl(3, 2)),
    ("0010 0111", rl(10, 1)),
    ("0010 0011", rl(11, 1)),
    ("0010 0010", rl(12, 1)),
    ("0010 0000", rl(13, 1)),
    ("0000 0010 10", rl(0, 7)),
    ("0000 0011 00", rl(1, 4)),
    ("0000 0010 11", rl(2, 3)),
    ("0000 0011 11", rl(4, 2)),
    ("0000 0010 01", rl(5, 2)),
    ("0000 0011 10", rl(14, 1)),
    ("0000 0011 01", rl(15, 1)),
    ("0000 0010 00", rl(16, 1)),
    ("0000 0001 1101", rl(0, 8)),
    ("0000 0001 1000", rl(0, 9)),
    ("0000 0001 0011", rl(0, 10)),
    ("0000 0001 0000", rl(0, 11)),
    ("0000 0001 1011", rl(1, 5)),
    ("0000 0001 0100", rl(2, 4)),
];

/// B.15: DCT coefficients table one (intra blocks with intra_vlc_format = 1).
const DCT_ONE: &[(&str, i16)] = &[
    ("0110", EOB),
    ("10", rl(0, 1)),
    ("010", rl(1, 1)),
    ("110", rl(0, 2)),
    ("0010 1", rl(2, 1)),
    ("0111", rl(0, 3)),
    ("0011 1", rl(3, 1)),
    ("0001 10", rl(4, 1)),
    ("0011 0", rl(1, 2)),
    ("0001 11", rl(5, 1)),
    ("0000 110", rl(6, 1)),
    ("0000 100", rl(7, 1)),
    ("1110 0", rl(0, 4)),
    ("0000 111", rl(2, 2)),
    ("0000 101", rl(8, 1)),
    ("1111 000", rl(9, 1)),
    ("0000 01", ESCAPE),
    ("1110 1", rl(0, 5)),
    ("0001 01", rl(0, 6)),
    ("1111 001", rl(1, 3)),
    ("0010 0110", rl(3, 2)),
    ("1111 010", rl(10, 1)),
    ("0010 0001", rl(11, 1)),
    ("0010 0101", rl(12, 1)),
    ("0010 0100", rl(13, 1)),
    ("0001 00", rl(0, 7)),
    ("0010 0111", rl(1, 4)),
    ("1111 1100", rl(2, 3)),
    ("1111 1101", rl(4, 2)),
    ("0000 0010 0", rl(5, 2)),
    ("0000 0010 1", rl(14, 1)),
    ("0000 0011 1", rl(15, 1)),
    ("0000 0011 01", rl(16, 1)),
    ("1111 011", rl(0, 8)),
    ("1111 100", rl(0, 9)),
    ("0010 0011", rl(0, 10)),
    ("0010 0010", rl(0, 11)),
    ("0010 0000", rl(1, 5)),
    ("0000 0011 00", rl(2, 4)),
    ("1111 1010", rl(0, 12)),
    ("1111 1011", rl(0, 13)),
    ("1111 1110", rl(0, 14)),
    ("1111 1111", rl(0, 15)),
];

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_macroblock_decodes_grey() {
        // flags 0, intra "1", four luma blocks (DC size 0 "100", EOB "10"), two chroma ("00", "10"); 29 bits
        let bits = "0000000011001010010100101001010001000100000";
        let d: Vec<u8> =
            bits.as_bytes().chunks(8).map(|c| c.iter().fold(0, |a, b| a << 1 | (b - b'0')) << (8 - c.len())).collect();
        let rgb = decode(&d, 16, 16).unwrap();
        // (grey 130 but for the mismatch control's odd last coefficient)
        assert!(rgb.len() == 16 * 16 * 3 && rgb.iter().all(|&v| v.abs_diff(130) <= 6), "{:?}", &rgb[..6]);
        assert!(decode(&[0x80], 16, 16).is_err());
    }
}
