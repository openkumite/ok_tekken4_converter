//! TIM2 (Sony PS2 texture container) decoding to RGBA8.
//!
//! TIM2 blocks are embedded inside many DATA.BIN entries (menus, HUD, fonts,
//! portraits). Header: "TIM2", u8 version, u8 format, u16 picture count, 8 pad.
//! Each picture header (48+ bytes): u32 total, u32 clut size, u32 image size,
//! u16 header size, u16 clut colors, u8 pic format, u8 mipmaps, u8 clut type,
//! u8 image type, u16 width, u16 height, then GS register values.
//! Pixel data is stored linearly (not GS-swizzled). 256-color palettes in CSM1
//! layout need the usual 8-entry block swap. PS2 alpha is 0..0x80.
use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Picture {
    pub offset: usize,
    pub width: u32,
    pub height: u32,
    pub bpp: u8,
    #[serde(skip)]
    pub rgba: Vec<u8>,
}

fn u16le(d: &[u8], o: usize) -> u16 { u16::from_le_bytes([d[o], d[o + 1]]) }
fn u32le(d: &[u8], o: usize) -> u32 { u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }

pub fn ps2_alpha(a: u8) -> u8 { ((a as u32 * 255 + 64) / 128).min(255) as u8 }

fn color(d: &[u8], o: usize, kind: u8) -> [u8; 4] {
    match kind {
        1 => {
            let v = u16le(d, o);
            let e = |x: u16| ((x & 31) * 255 / 31) as u8;
            [e(v), e(v >> 5), e(v >> 10), if v & 0x8000 != 0 { 255 } else { 0 }]
        }
        2 => [d[o], d[o + 1], d[o + 2], 255],
        _ => [d[o], d[o + 1], d[o + 2], ps2_alpha(d[o + 3])],
    }
}

fn bytes_per_color(kind: u8) -> usize { match kind { 1 => 2, 2 => 3, _ => 4 } }

/// Undo the CSM1 palette layout: within each 32 entries, swap entries 8..16 and 16..24.
pub fn unswizzle_clut(i: usize) -> usize {
    match i & 0x18 { 0x08 => i + 8, 0x10 => i - 8, _ => i }
}

fn decode_picture(d: &[u8], p: usize) -> Result<(Picture, usize)> {
    if p + 48 > d.len() { bail!("truncated picture header") }
    let total = u32le(d, p) as usize;
    let clut_size = u32le(d, p + 4) as usize;
    let img_size = u32le(d, p + 8) as usize;
    let hs = u16le(d, p + 12) as usize;
    let colors = u16le(d, p + 14) as usize;
    let clut_type = d[p + 18];
    let img_type = d[p + 19];
    let (w, h) = (u16le(d, p + 20) as usize, u16le(d, p + 22) as usize);
    if hs < 48 || total != hs + clut_size + img_size || w == 0 || h == 0 || w > 4096 || h > 4096 || p + total > d.len() {
        bail!("bad picture header at {p:#x}");
    }
    let img = &d[p + hs..p + hs + img_size];
    let clut = &d[p + hs + img_size..p + hs + img_size + clut_size];
    let mut rgba = vec![0u8; w * h * 4];
    let ck = clut_type & 0x3f;
    let csm2 = clut_type & 0x80 != 0;
    let pal: Vec<[u8; 4]> = (0..colors)
        .map(|i| {
            let src = if colors == 256 && !csm2 { unswizzle_clut(i) } else { i };
            let o = src * bytes_per_color(ck);
            if o + bytes_per_color(ck) <= clut.len() { color(clut, o, ck) } else { [0, 0, 0, 0] }
        })
        .collect();
    let bpp = match img_type { 1 => 16, 2 => 24, 3 => 32, 4 => 4, 5 => 8, t => bail!("unsupported image type {t}") };
    if img.len() < (w * h * bpp as usize).div_ceil(8) { bail!("image data too short") }
    for i in 0..w * h {
        let c = match img_type {
            4 => pal.get(((img[i / 2] >> ((i & 1) * 4)) & 15) as usize).copied().unwrap_or_default(),
            5 => pal.get(img[i] as usize).copied().unwrap_or_default(),
            1 => color(img, i * 2, 1),
            2 => color(img, i * 3, 2),
            _ => color(img, i * 4, 3),
        };
        rgba[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    Ok((Picture { offset: p, width: w as u32, height: h as u32, bpp, rgba }, total))
}

/// Find and decode every TIM2 picture embedded anywhere in `d`.
pub fn scan(d: &[u8]) -> Vec<Picture> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(rel) = d[i..].windows(4).position(|w| w == b"TIM2") {
        let at = i + rel;
        if at + 16 <= d.len() && d[at + 4] >= 3 && d[at + 4] <= 4 {
            let count = u16le(d, at + 6) as usize;
            let mut p = at + 16;
            for _ in 0..count.min(256) {
                match decode_picture(d, p) {
                    Ok((pic, total)) => { out.push(pic); p += total; }
                    Err(_) => break,
                }
            }
        }
        i = at + 4;
    }
    out
}

pub fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<()> {
    let f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(rgba)?;
    Ok(())
}
