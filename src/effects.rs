//! The fight's particle effects (hits, guards, the moves' sparks and dust) as `t4/effects/effects.png` and
//! `t4/effects/effects.json`, and the arenas' wind as `t4/wind.json` ([`export`]).
//!
//! Pictures: PAL's file 58, loaded whole at 0x647A40 and relocated by 0x23AD60: `u32 n`, n x `{u32 offset, u32 size}`
//! slots (n = 33, slot table 0x1CDD720 + 16 x slot), each slot `u32 m`, m x `{offset, size}` (from the slot), its
//! pictures as GS uploads (an indexed image, then its palette): m - 1 frames (0x23AC60 -> 0x234660).
//! Kinds: table 0x322A80 (67 rows of 0x40 bytes, 0x23FF00), read by the spawn 0x23C3F0 and the particles' functions
//! (table 0x322488 by `type`: 2 0x238088 sparks, 3 0x2383C0 embers, 4 0x2386C8 the general one).

use crate::archive::Archive;
use crate::{gs, index};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

/// The atlas' cell (texels) and columns: every frame scaled (nearest) to a cell.
const CELL: usize = 128;
const COLUMNS: usize = 16;

fn u32le(d: &[u8], o: usize) -> Option<usize> {
    crate::u32le(d, o).map(|v| v as usize)
}

/// The pictures and the kinds; None when the release is not PAL.
/// shortcut: NTSC-U's file and table are not located (PAL only, the disc OpenKumite plays); upgrade with an NTSC image.
pub fn export(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>) -> Result<Option<Value>> {
    if a.release != index::Release::Pal {
        return Ok(None);
    }
    let d = a.read(58)?;
    let n = u32le(&d, 0).unwrap_or(0);
    ensure!((1..=64).contains(&n), "the effects' pictures (file 58): {n} slots");
    let mut cells: Vec<Vec<u8>> = Vec::new();
    let mut slots = Vec::new();
    for s in 0..n {
        let (Some(o), Some(size)) = (u32le(&d, 4 + 8 * s), u32le(&d, 8 + 8 * s)) else { break };
        let part = d.get(o..o.saturating_add(size)).unwrap_or_default();
        let texs = crate::pack::guarded("an effect picture", || gs::textures(part, &gs::scan_uploads(part)))?;
        slots.push(json!({"cell": cells.len(), "frames": texs.len()}));
        for t in texs {
            let (w, h) = (t.width as usize, t.height as usize);
            let mut c = vec![0u8; CELL * CELL * 4];
            // (bilinear, as the GS samples it; the edge clamped)
            let px = |x: isize, y: isize, k: usize| {
                let (x, y) = (x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize);
                f32::from(t.rgba.get(4 * (y * w + x) + k).copied().unwrap_or(0))
            };
            for y in 0..CELL {
                for x in 0..CELL {
                    let (fx, fy) = (
                        (x as f32 + 0.5) * w as f32 / CELL as f32 - 0.5,
                        (y as f32 + 0.5) * h as f32 / CELL as f32 - 0.5,
                    );
                    let (x0, y0) = (fx.floor() as isize, fy.floor() as isize);
                    let (ax, ay) = (fx - fx.floor(), fy - fy.floor());
                    for k in 0..4 {
                        let top = px(x0, y0, k) * (1.0 - ax) + px(x0 + 1, y0, k) * ax;
                        let bottom = px(x0, y0 + 1, k) * (1.0 - ax) + px(x0 + 1, y0 + 1, k) * ax;
                        if let Some(v) = c.get_mut(4 * (y * CELL + x) + k) {
                            *v = (top * (1.0 - ay) + bottom * ay).round() as u8;
                        }
                    }
                }
            }
            cells.push(c);
        }
    }
    let rows = cells.len().div_ceil(COLUMNS).max(1);
    let (aw, ah) = (COLUMNS * CELL, rows * CELL);
    let mut atlas = vec![0u8; aw * ah * 4];
    for (k, c) in cells.iter().enumerate() {
        let (cx, cy) = (k % COLUMNS * CELL, k / COLUMNS * CELL);
        for y in 0..CELL {
            let o = 4 * ((cy + y) * aw + cx);
            if let (Some(dst), Some(src)) = (atlas.get_mut(o..o + 4 * CELL), c.get(4 * y * CELL..4 * (y + 1) * CELL)) {
                dst.copy_from_slice(src);
            }
        }
    }
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, aw as u32, ah as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&atlas)?;
    out("t4/effects/effects.png", &png)?;
    let kinds: Vec<Value> = (0..67).map(|k| kind(&a.elf, 0x322A80 - 0x17F000 + 0x40 * k)).collect();
    let doc =
        json!({"picture": "t4/effects/effects.png", "columns": COLUMNS, "rows": rows, "slots": slots, "kinds": kinds});
    out("t4/effects/effects.json", &serde_json::to_vec(&doc)?)?;
    out("t4/wind.json", &serde_json::to_vec(&wind(&a.elf))?)?;
    Ok(Some(doc))
}

/// The arenas' wind sources by stage (0x197B98's number), as 0x1B2258 makes them: table 0x30B5D0, per stage `{u32 count,
/// u32 records}`, 32-byte records `{i32 mode, f32 period (mm a sample), f32 strength, f32 0, f32 x, y, z, w (its way)}`
/// (0x1B1FE8 each; up to 3 kept); the table ends at the first entry that is not one.
fn wind(elf: &[u8]) -> Value {
    let at = |a: u32| (a as usize).checked_sub(0x17F000);
    let mut stages = Vec::new();
    for s in 0..64 {
        let o = 0x30B5D0 - 0x17F000 + 8 * s;
        let (Some(n), Some(p)) = (crate::u32le(elf, o), crate::u32le(elf, o + 4).and_then(at)) else { break };
        if !(1..=3).contains(&n) || p + 32 * n as usize > elf.len() {
            break;
        }
        let f = |k: usize| crate::f32le(elf, k).unwrap_or(0.0);
        let recs: Vec<Value> = (0..n as usize)
            .map(|k| {
                let r = p + 32 * k;
                json!({"mode": crate::u32le(elf, r).unwrap_or(0) as i32, "period": f(r + 4), "strength": f(r + 8),
                    "way": [f(r + 16), f(r + 20), f(r + 24), f(r + 28)]})
            })
            .collect();
        stages.push(Value::Array(recs));
    }
    Value::Array(stages)
}

/// A row of 0x322A80 (spawn 0x23C3F0): `type` the particles' function, `rgba` (128 = 1), `slot` the picture,
/// `blend` (0 alpha, 1 added, 2 taken off, 3 multiplied: 0x23B984), `flags` (+0xB: 2 the rest of the row is read, 4 the
/// start inside a sphere, 0x10, 0x20 / 0x40 / 0x80 the picture's ways, 0x40 a flat quad on the floor), `scale` (+0xC:
/// percent per axis), `alpha` (+0x12), `depth` (+0x14: the screen size's divisor), `size` (+0x16), `z` (+0x18: the
/// depth bias), `bounds` (+0x1A), `count` (+0x1C), `life` (+0x1E); with flag 2: `spread` (+0x20, percent of `scale`),
/// `gravity` (+0x23, / 50), `alpha_to` (+0x24), `size_to` (+0x26), `speed` (+0x28, / 10), `speed_var` (+0x2A, percent),
/// `tilt` / `turn` (+0x2B / +0x2C, percent of pi), `cone` (+0x2D, 2 pi / 100), `life_var` (+0x2E), `size_var` (+0x30,
/// percent / 2).
fn kind(elf: &[u8], o: usize) -> Value {
    let b = |k: usize| elf.get(o + k).copied().unwrap_or(0);
    let h = |k: usize| i16::from_le_bytes([b(k), b(k + 1)]);
    json!({
        "type": b(0), "rgba": [b(4), b(5), b(6), b(7)], "slot": h(8), "blend": b(0xA), "flags": b(0xB),
        "scale": [h(0xC), h(0xE), h(0x10)], "alpha": h(0x12), "depth": h(0x14), "size": h(0x16), "z": h(0x18),
        "bounds": h(0x1A), "count": h(0x1C), "life": h(0x1E),
        "spread": [b(0x20), b(0x21), b(0x22)], "gravity": b(0x23) as i8, "alpha_to": u16::from_le_bytes([b(0x24), b(0x25)]),
        "size_to": u16::from_le_bytes([b(0x26), b(0x27)]), "speed": h(0x28), "speed_var": b(0x2A), "tilt": b(0x2B) as i8,
        "turn": b(0x2C) as i8, "cone": b(0x2D), "life_var": b(0x2E), "size_var": b(0x30),
    })
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    /// `T4_DISC=<Tekken 4 Europe image> [T4_EFFECTS=<folder>] cargo test --release effects`: the 33 slots' frames (the
    /// hit's burst 20, its spark 1: PCSX2's slot table 0x1CDD720 in practice) and the hit's kinds as 0x1A46D0 spawns them.
    #[test]
    fn the_hit_effects_are_read() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let dir = std::env::var_os("T4_EFFECTS").map(std::path::PathBuf::from);
        let doc = super::export(&mut a, &mut |f, b| {
            if let Some(d) = &dir {
                let p = d.join(f);
                std::fs::create_dir_all(p.parent().unwrap_or(d))?;
                std::fs::write(p, b)?;
            }
            Ok(())
        })?
        .ok_or_else(|| anyhow::anyhow!("not PAL"))?;
        let frames: Vec<u64> =
            doc["slots"].as_array().into_iter().flatten().filter_map(|s| s["frames"].as_u64()).collect();
        assert_eq!(frames.len(), 33);
        assert_eq!(&frames[..8], &[20, 1, 15, 1, 8, 1, 2, 29]);
        assert_eq!(frames[19], 67);
        let k = |n: usize, f: &str| doc["kinds"][n][f].clone();
        // the arenas' wind: 26 stages of 3 sources, Beach's (5) first one 300 mm a sample, 1.925 strong
        let wind = super::wind(&a.elf);
        assert_eq!(wind.as_array().map(Vec::len), Some(26));
        assert_eq!(
            (wind[5][0]["period"].clone(), wind[5][0]["strength"].as_f64().map(|v| (v * 1000.0).round())),
            (300.0.into(), Some(1925.0))
        );
        // the hit: a burst (type 4, slot 0, 20 frames) and 20 sparks (type 2, slot 3), added
        assert_eq!(
            (k(0, "type"), k(0, "slot"), k(0, "blend"), k(0, "size")),
            (4.into(), 0.into(), 1.into(), 295.into())
        );
        assert_eq!(
            (k(1, "type"), k(1, "slot"), k(1, "count"), k(1, "rgba")),
            (2.into(), 3.into(), 20.into(), serde_json::json!([128, 8, 0, 0]))
        );
        Ok(())
    }
}
