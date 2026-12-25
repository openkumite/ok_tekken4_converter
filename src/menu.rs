//! Mode select screen (scene 2, the main menu) data.
//!
//! The menu is drawn by the 2DL sprite engine (0x236018 / 0x235a50) from layout files inside the
//! DATA.BIN containers: entry 18 is the shared menu frame, entry 1110 the MODE SELECT screen.
//! Container: u32 count, (u32 offset, u32 size) x count; section 0 holds the TIM2 pictures (the
//! converter's image index is the TIM2 order) and the last section is the 2DL file:
//! "2DL    \0  0.010\0" + date; +0x28 u32 node count, +0x2c u32 offset of the texture-slot table,
//! +0x30 u32 node offsets. A node is 0x100 bytes: +0x10 4x4 float matrix (row vectors, translation in
//! row 3), +0x54 id, +0x70 texture slot, +0x74 TIM2 index, vertex records at +0x80 and +0xc0
//! (+0x10 x,y,z,w floats, +0x20 rgba floats x256 -> GS, +0x30 u,v ints in 1/16 texel).
//! Slot records (32 bytes after a 16-byte header): +0 blend enable, +4 blend type (0 alpha, 1 additive).
//! Help texts: entry 7, u32 count, (offset, size) pairs; 0x05 ends a message (kept as Latin-1).

use serde_json::{Value, json};

fn u32_(b: &[u8], o: usize) -> Option<u32> { b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())) }
fn f32_(b: &[u8], o: usize) -> f32 { u32_(b, o).map(f32::from_bits).unwrap_or(0.0) }

/// Parse the 2DL layout of a container entry into JSON nodes.
pub fn layout(d: &[u8]) -> Option<Value> {
    let n = u32_(d, 0)? as usize;
    if n == 0 || n > 4096 { return None; }
    let (off, size) = (u32_(d, 4 + 8 * (n - 1))? as usize, u32_(d, 8 + 8 * (n - 1))? as usize);
    let l = d.get(off..off + size)?;
    if !l.starts_with(b"2DL") { return None; }
    let (cnt, toff) = (u32_(l, 0x28)? as usize, u32_(l, 0x2c)? as usize);
    let nslot = u32_(l, toff)? as usize;
    let slot = |k: usize| -> Option<(u32, u32)> { Some((u32_(l, toff + 16 + 32 * k)?, u32_(l, toff + 20 + 32 * k)?)) };
    let mut nodes = Vec::new();
    for k in 0..cnt.min(4096) {
        let o = u32_(l, 0x30 + 4 * k)? as usize;
        let r = l.get(o..o + 0x100)?;
        let m: Vec<Vec<f32>> = (0..4).map(|i| (0..4).map(|j| f32_(r, 0x10 + 16 * i + 4 * j)).collect()).collect();
        let verts: Vec<Value> = (0..2).map(|j| {
            let b = 0x80 + 0x40 * j;
            json!({ "x": f32_(r, b + 0x10), "y": f32_(r, b + 0x14), "z": f32_(r, b + 0x18),
                    "rgba": (0..4).map(|i| f32_(r, b + 0x20 + 4 * i)).collect::<Vec<_>>(),
                    "u": u32_(r, b + 0x30).unwrap_or(0) as i32 as f32 / 16.0, "v": u32_(r, b + 0x34).unwrap_or(0) as i32 as f32 / 16.0 })
        }).collect();
        let s = u32_(r, 0x70)? as usize;
        let blend = match (s < nslot).then(|| slot(s)).flatten() { Some((0, _)) => "opaque", Some((_, 1)) => "additive", Some((_, 0)) => "alpha", _ => "alpha" };
        nodes.push(json!({ "id": u32_(r, 0x54)? as i32, "m": m, "verts": verts, "image": u32_(r, 0x74)? as i32, "blend": blend }));
    }
    Some(json!({ "nodes": nodes }))
}

/// Help / notice messages of entry 7 as Latin-1 strings (button icons stay as 0xF0 + letter).
pub fn messages(d: &[u8]) -> Vec<String> {
    let Some(n) = u32_(d, 0) else { return Vec::new() };
    (0..n.min(1000) as usize).filter_map(|i| {
        let (o, s) = (u32_(d, 4 + 8 * i)? as usize, u32_(d, 8 + 8 * i)? as usize);
        let m = d.get(o..o + s)?;
        let m = &m[..m.iter().position(|&b| b == 5).unwrap_or(m.len())];
        Some(m.iter().map(|&b| b as char).collect())
    }).collect()
}

/// Text font 6 (help boxes), embedded in the ELF.
/// Descriptor 0x2bd100 (picked by 0x1ec750): u32 words, [6] row stride / 2, [7] rows, [8] glyph size,
/// [9] glyph bitmaps (PSMT4, low nibble = left pixel), [10] 16-colour CLUT (RGBA32, alpha 0x80 = 1.0),
/// [11] u16 char -> glyph table (ASCII: index c - 0x20). Advance widths 0x2cebe8[c] (i8), y offsets
/// 0x2cebe8 + 0x100 + c. Colour table 0x30fa50 (17 x 8 bytes RGBAQ). Icon codes 0xF0 xx are drawn from the
/// TIM2 pictures of entry 6 with the size tables 0x30ceb0..0x30cef0 (6 x i16: advance, height, u width,
/// v height, u offset, v offset in 1/16). Returns the 16-column glyph sheet (RGBA) and the metrics.
/// Text font 7 (the prologue / epilogue pages, 0x235008): descriptor 0x2bd130, 24x24 glyphs, advances 0x2cede8.
pub fn font7(elf: &[u8]) -> Option<(u32, u32, Vec<u8>, Value)> {
    font7_at(elf, [0x2bd130, 0x2cede8])
}

/// [`font7`] with its tables at `[descriptor, advances]` (a release's own addresses).
pub fn font7_at(elf: &[u8], [desc, adv]: [usize; 2]) -> Option<(u32, u32, Vec<u8>, Value)> {
    const VA: usize = 0x18_0080;
    const OFF: usize = 0x1080;
    let at = |va: usize, n: usize| elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n);
    let w = |va: usize| at(va, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let f: Vec<usize> = (0..12).map(|i| w(desc + 4 * i)).collect::<Option<_>>()?;
    let (stride, rows, gsz, data, clut, tab) = (f[6] * 2, f[7], f[8], f[9], f[10], f[11]);
    if rows == 0 || rows > 64 || stride == 0 || gsz == 0 { return None; }
    let cw = stride * 2;
    let pal: Vec<[u8; 4]> = (0..16).map(|i| at(clut + 4 * i, 4).map(|b| [b[0], b[1], b[2], crate::tim2::ps2_alpha(b[3].min(128))])).collect::<Option<_>>()?;
    let glyphs: Vec<u16> = (0x20..0xe0).map(|c| at(tab + 2 * (c - 0x20), 2).map(|b| u16::from_le_bytes([b[0], b[1]]))).collect::<Option<_>>()?;
    let n = *glyphs.iter().max()? as usize + 1;
    let (sw, sh) = (16 * cw, n.div_ceil(16) * rows);
    let mut rgba = vec![0u8; sw * sh * 4];
    for g in 0..n {
        let (gx, gy) = (g % 16 * cw, g / 16 * rows);
        for y in 0..rows {
            let Some(row) = at(data + g * gsz + y * stride, cw.div_ceil(2)) else { continue };
            for x in 0..cw {
                let b = row[x >> 1];
                let c = pal[(if x & 1 == 1 { b >> 4 } else { b & 15 }) as usize];
                let o = ((gy + y) * sw + gx + x) * 4;
                rgba[o..o + 4].copy_from_slice(&c);
            }
        }
    }
    let i8s = |va: usize| at(va, 256).map(|b| b.iter().map(|&x| x as i8).collect::<Vec<_>>());
    Some((sw as u32, sh as u32, rgba, json!({"cell": cw, "rows": rows, "cols": 16, "first": 0x20, "line_pitch": 24,
        "advance": i8s(adv)?, "yoff": i8s(adv + 0x100)?, "glyph": glyphs})))
}

pub fn font6(elf: &[u8]) -> Option<(u32, u32, Vec<u8>, Value)> {
    font6_at(elf, [0x2bd100, 0x2cebe8, 0x30fa50, 0x30ceb0])
}

/// [`font6`] with its tables at `[descriptor, advances, colours, icon sizes]` (a release's own addresses).
pub fn font6_at(elf: &[u8], [desc, adv, colour, icon]: [usize; 4]) -> Option<(u32, u32, Vec<u8>, Value)> {
    const VA: usize = 0x18_0080;
    const OFF: usize = 0x1080;
    let at = |va: usize, n: usize| elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n);
    let w = |va: usize| at(va, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let f: Vec<usize> = (0..12).map(|i| w(desc + 4 * i)).collect::<Option<_>>()?;
    let (stride, rows, gsz, data, clut, tab) = (f[6] * 2, f[7], f[8], f[9], f[10], f[11]);
    if rows != 20 || stride < 10 || gsz == 0 { return None; }
    let pal: Vec<[u8; 4]> = (0..16).map(|i| at(clut + 4 * i, 4).map(|b| [b[0], b[1], b[2], crate::tim2::ps2_alpha(b[3].min(128))])).collect::<Option<_>>()?;
    const N: usize = 198;
    let (sw, sh) = (320usize, N.div_ceil(16) * 20);
    let mut rgba = vec![0u8; sw * sh * 4];
    for g in 0..N {
        let (gx, gy) = (g % 16 * 20, g / 16 * 20);
        for y in 0..20 {
            let row = at(data + g * gsz + y * stride, 10)?;
            for x in 0..20 {
                let b = row[x >> 1];
                let c = pal[(if x & 1 == 1 { b >> 4 } else { b & 15 }) as usize];
                let o = ((gy + y) * sw + gx + x) * 4;
                rgba[o..o + 4].copy_from_slice(&c);
            }
        }
    }
    let i8s = |va: usize| at(va, 256).map(|b| b.iter().map(|&x| x as i8).collect::<Vec<_>>());
    let glyphs: Vec<u16> = (0x20..0xe0).map(|c| at(tab + 2 * (c - 0x20), 2).map(|b| u16::from_le_bytes([b[0], b[1]]))).collect::<Option<_>>()?;
    let colours: Vec<[u8; 3]> = (0..17).map(|i| at(colour + 8 * i, 3).map(|b| [b[0], b[1], b[2]])).collect::<Option<_>>()?;
    let icon_sizes: Vec<Vec<i16>> = (0..5).map(|t| (0..6).map(|k| at(icon + 16 * t + 2 * k, 2).map(|b| i16::from_le_bytes([b[0], b[1]]))).collect::<Option<_>>()).collect::<Option<_>>()?;
    let meta = json!({
        "cell": 20, "cols": 16, "line_pitch": 20, "first": 0x20,
        "advance": i8s(adv)?, "yoff": i8s(adv + 0x100)?, "glyph": glyphs,
        "colours": colours, "icon_sizes": icon_sizes, "icons_entry": 6,
    });
    Some((sw as u32, sh as u32, rgba, meta))
}
