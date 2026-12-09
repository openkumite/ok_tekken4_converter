//! The fight's particle effects (hits, guards, the moves' sparks and dust) as `t4/effects/effects.png` and
//! `t4/effects/effects.json`, and the arenas' wind as `t4/wind.json` ([`export`]).
//!
//! Pictures: PAL's file 58, loaded whole at 0x647A40 and relocated by 0x23AD60: `u32 n`, n x `{u32 offset, u32 size}`
//! slots (n = 33, slot table 0x1CDD720 + 16 x slot), each slot `u32 m`, m x `{offset, size}` (from the slot), its
//! pictures as GS uploads (an indexed image, then its palette): m - 1 frames (0x23AC60 -> 0x234660).
//! Kinds: table 0x322A80 (67 rows of 0x40 bytes, 0x23FF00), read by the spawn 0x23C3F0 and the particles' functions
//! (table 0x322488 by `type`: 0 / 1 0x237C28 / 0x237E58 an attacker's curves, 2 0x238088 sparks, 3 0x2383C0 embers,
//! 4 0x2386C8 the general one, 5 0x239420 an emitter of kind `next`, 7 0x238D28 type 4 faded near the camera). The
//! attackers' own effects (rows 0x322540, each fighter's pictures and curves): `t4/effects/attack_<k>.png` / `.json`
//! ([`attacks`]).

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
        cells.extend(texs.iter().map(cell));
    }
    let (png, rows) = atlas(&cells)?;
    out("t4/effects/effects.png", &png)?;
    let kinds: Vec<Value> = (0..67).map(|k| kind(&a.elf, 0x322A80 - 0x17F000 + 0x40 * k)).collect();
    let attackers: Vec<Value> = (0..0x15).map(|k| kind(&a.elf, 0x322540 - 0x17F000 + 0x40 * k)).collect();
    let fighters = attacks(a, out)?;
    let doc = json!({"picture": "t4/effects/effects.png", "columns": COLUMNS, "rows": rows, "slots": slots, "kinds": kinds,
        "attackers": attackers, "fighters": fighters});
    out("t4/effects/effects.json", &serde_json::to_vec(&doc)?)?;
    out("t4/wind.json", &serde_json::to_vec(&wind(&a.elf))?)?;
    Ok(Some(doc))
}

/// A picture as an atlas cell: scaled to CELL x CELL texels (bilinear, as the GS samples it; the edge clamped).
fn cell(t: &gs::Texture) -> Vec<u8> {
    let (w, h) = (t.width as usize, t.height as usize);
    let mut c = vec![0u8; CELL * CELL * 4];
    let px = |x: isize, y: isize, k: usize| {
        let (x, y) = (x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize);
        f32::from(t.rgba.get(4 * (y * w + x) + k).copied().unwrap_or(0))
    };
    for y in 0..CELL {
        for x in 0..CELL {
            let (fx, fy) =
                ((x as f32 + 0.5) * w as f32 / CELL as f32 - 0.5, (y as f32 + 0.5) * h as f32 / CELL as f32 - 0.5);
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
    c
}

/// The cells as one PNG, COLUMNS cells wide, and its rows.
fn atlas(cells: &[Vec<u8>]) -> Result<(Vec<u8>, usize)> {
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
    Ok((png, rows))
}

/// The attackers' own effects (0x23C978 at a hit of 21 or more, rows 0x322540 by 0x23FEB0): per fighter slot (0x1E31F0's
/// +0x48) its row (table 0x30F080 + 0x1C x slot, +0x10; 21 rows) and its model file's section n + 13 as 0x23AE80 loads it
/// into slots 0x21 + 3 side..: `u32 n` (1-3), n x `{u32 offset, u32 size}`, each slot `u32 m`, m x `{offset, size}` (from
/// the slot): entry 0 its curves, 1.. its pictures (GS uploads). Sections the same bytes are written once,
/// `t4/effects/attack_<k>.png` and `.json`: per slot `cell`, `frames` (pictures), `life`, `count` (particles) and
/// `table` (life x count x [x, y, z, size, clear], [`curves`]). None for a slot without either.
fn attacks(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>) -> Result<Vec<Value>> {
    let mut seen: Vec<Vec<u8>> = Vec::new();
    let mut fighters = Vec::new();
    for s in 0..4 * crate::fighters::CHARACTERS {
        let row = crate::u32le(&a.elf, 0x30F080 - 0x17F000 + 0x1C * usize::from(s) + 0x10).unwrap_or(u32::MAX);
        let Ok((body, _, n, secs)) = crate::fighters::model_of(a, s) else {
            fighters.push(Value::Null);
            continue;
        };
        let sec = secs.get(n + 13).and_then(|r| body.get(r.clone())).unwrap_or_default();
        let k = match seen.iter().position(|d| d == sec) {
            Some(k) => k,
            None => {
                let mut cells = Vec::new();
                let mut slots = Vec::new();
                for j in 0..u32le(sec, 0).unwrap_or(0).min(3) {
                    let (Some(o), Some(size)) = (u32le(sec, 4 + 8 * j), u32le(sec, 8 + 8 * j)) else { break };
                    let slot = sec.get(o..o.saturating_add(size)).unwrap_or_default();
                    let entry = |e: usize| {
                        let (o, size) = (u32le(slot, 4 + 8 * e)?, u32le(slot, 8 + 8 * e)?);
                        slot.get(o..o.checked_add(size)?)
                    };
                    let Some((life, count, table)) = entry(0).and_then(curves) else { continue };
                    let first = cells.len();
                    for e in 1..u32le(slot, 0).unwrap_or(0).min(256) {
                        let part = entry(e).unwrap_or_default();
                        let texs = crate::pack::guarded("an attack's picture", || {
                            gs::textures(part, &gs::scan_uploads(part))
                        })?;
                        cells.extend(texs.iter().map(cell));
                    }
                    slots.push(json!({"cell": first, "frames": cells.len() - first, "life": life, "count": count, "table": table}));
                }
                if slots.is_empty() {
                    fighters.push(Value::Null);
                    continue;
                }
                let k = seen.len();
                let (png, rows) = atlas(&cells)?;
                let picture = format!("t4/effects/attack_{k:02}.png");
                out(&picture, &png)?;
                let doc = json!({"picture": picture, "columns": COLUMNS, "rows": rows, "slots": slots});
                out(&format!("t4/effects/attack_{k:02}.json"), &serde_json::to_vec(&doc)?)?;
                seen.push(sec.to_vec());
                k
            }
        };
        fighters.push(if row < 0x15 {
            json!({"row": row, "attack": format!("t4/effects/attack_{k:02}.json")})
        } else {
            Value::Null
        });
    }
    Ok(fighters)
}

/// An attack slot's curves as the particles' function samples them a frame (0x237C28 / 0x237E58 at their batch index):
/// (life, particles, life x particles x [x, y, z, size, clear]). Its life is 0x185650's (the u16 at +8's offset), its
/// particles +6. Format 0 (the rows' flag 0x80: read as they are) holds at +8's offset + 4 frames of +6 records of +1
/// floats: x, y, z, size, clear; format 2 is 0x1861B0's: +4 channels (types at +0xC; 3 a particle: 0xC, 4, 0x15, none
/// a turn), at +8's offset `u16 frames`, then a frame's i16 x / y / z each channel: its x, y, z the first channel's,
/// size the second's y x 0.01, clear 1 - the third's x x 0.001 (gp-0x7330, gp-0x732C).
fn curves(m: &[u8]) -> Option<(usize, usize, Vec<f32>)> {
    let h = |o: usize| m.get(o..o + 2).and_then(|b| b.try_into().ok()).map(|b| u16::from_le_bytes(b) as usize);
    let at = u32le(m, 8)?;
    let (life, count) = (h(at & !1)?, h(6)?);
    let mut table = Vec::with_capacity(life * count * 5);
    match *m.first()? {
        0 => {
            let k = usize::from(*m.get(1)?);
            for f in 0..life * count {
                let o = at + 4 + 4 * k * f;
                table.extend((0..5).map(|i| crate::f32le(m, o + 4 * i).unwrap_or(0.0)));
            }
        }
        2 => {
            let channels = h(4)?;
            let types = 8 + 4 * h(2)?;
            if channels != 3 * count || (0..channels).any(|c| h(types + 2 * c).is_none_or(|t| (5..=8).contains(&t))) {
                return None;
            }
            for f in 0..life {
                for p in 0..count {
                    let v = |c: usize, i: usize| {
                        f32::from(h((at & !1) + 2 + 2 * (3 * channels * f + 3 * (3 * p + c) + i)).unwrap_or(0) as i16)
                    };
                    table.extend([v(0, 0), v(0, 1), v(0, 2), v(1, 1) * 0.01, 1.0 - v(2, 0) * 0.001]);
                }
            }
        }
        _ => return None,
    }
    Some((life, count, table))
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

/// An arena's floor mist (0x240AE8 at the fight's start: Laboratory's, stage 6, records 0x2D3F38; stage 11's 0x2D4018),
/// for the pack's scene extras `ps2_mist`: its picture `slot` (the atlas' 10), the drift's `step` (gp-0x71F4: the four sprites a
/// particle draws stand this share of the box's width / depth off it, 0x24055C) and its two layers, each a record of 0x70
/// bytes (the second +0x70): `count` x 8 particles, their `period` (frames), colour `rgb` and `alpha` (128 = 1),
/// `fade_in` / `fade_out` frames, `size` (x, y: the sprite's half side in 1/800 px at 1 mm deep), `speed` and its
/// spread `speed_var` (1/16 mm a frame), the box `x` / `y` / `z` (mm, the arena's), the wave's size `wave` (mm) and
/// `wave_period` (frames), the alpha gone `near` / `far` (mm deep). None elsewhere or off PAL.
pub fn mist(elf: &[u8], stage: u16) -> Option<Value> {
    let rec = match stage {
        6 => 0x2D3F38,
        11 => 0x2D4018,
        _ => return None,
    };
    let i = |va: usize| crate::u32le(elf, va - 0x17F000).map(|v| v as i32);
    let layer = |r: usize| -> Option<Value> {
        let v = |o: usize| i(r + o);
        Some(json!({"count": v(0)?, "period": v(4)?, "rgb": [v(8)?, v(0xC)?, v(0x10)?], "alpha": v(0x14)?,
            "fade_in": v(0x18)?, "fade_out": v(0x1C)?, "size": [v(0x20)?, v(0x24)?], "speed": [v(0x28)?, v(0x2C)?, v(0x30)?],
            "speed_var": [v(0x34)?, v(0x38)?, v(0x3C)?], "x": [v(0x40)?, v(0x44)?], "y": [v(0x48)?, v(0x4C)?],
            "z": [v(0x50)?, v(0x54)?], "wave": [v(0x58)?, v(0x5C)?, v(0x60)?], "wave_period": v(0x64)?, "near": v(0x68)?,
            "far": v(0x6C)?}))
    };
    let step = crate::f32le(elf, 0x35F270 - 0x71F4 - 0x17F000)?;
    // shortcut: 0x240AE8 picks slot 13 (gp-0x50D4), whose upload before the mist's draw in PCSX2 (GS dump of Laboratory)
    // is the picture of file 58's part 10 (the atlas' slot 10); upgrade when the slots' relocation (0x23AD60) is read
    Some(json!({"slot": 10, "step": step, "layers": [layer(rec)?, layer(rec + 0x70)?]}))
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
        "next": b(0x32),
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
        let mut files = std::collections::HashMap::new();
        let doc = super::export(&mut a, &mut |f, b| {
            files.insert(f.to_string(), b.to_vec());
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
        // Laboratory's steam (PCSX2 t4fx15 lab_mist): the vents' emitter 49 waits 360 + 0..255 frames between bursts of
        // 33, 80 emissions of kind 22 three frames apart
        assert_eq!(
            (k(49, "type"), k(49, "life"), k(49, "life_var"), k(49, "next")),
            (5.into(), 360.into(), 255.into(), 33.into())
        );
        assert_eq!(
            (k(33, "type"), k(33, "bounds"), k(33, "life"), k(33, "next")),
            (5.into(), 80.into(), 2.into(), 22.into())
        );
        assert_eq!(
            (k(22, "type"), k(22, "slot"), k(22, "alpha"), k(22, "alpha_to")),
            (7.into(), 10.into(), 180.into(), 20.into())
        );
        // the attackers': Jin's (slot 36) row 9 (type 1, added) and one slot of 30 pictures, its curves read as they are
        // (60 frames, PCSX2 t4fx7's dump); Steve's (64) row 17, two slots of 0x1861B0's curves (its first: size 4.00,
        // clear 1 - 0.899)
        let attack = |s: usize| -> serde_json::Value {
            let f = doc["fighters"][s]["attack"].as_str().and_then(|f| files.get(f)).cloned().unwrap_or_default();
            serde_json::from_slice(&f).unwrap_or_default()
        };
        assert_eq!((doc["fighters"][36]["row"].clone(), doc["attackers"][9]["type"].clone()), (9.into(), 1.into()));
        let jin = attack(36);
        assert_eq!(
            (jin["slots"][0]["frames"].clone(), jin["slots"][0]["life"].clone(), jin["slots"][0]["count"].clone()),
            (30.into(), 60.into(), 1.into())
        );
        let t: Vec<f64> =
            (0..5).filter_map(|i| jin["slots"][0]["table"][i].as_f64()).map(|v| (v * 1000.0).round()).collect();
        assert_eq!(t, [-1300.0, -700.0, 800.0, 5000.0, 582.0]);
        assert_eq!(doc["fighters"][64]["row"], 17);
        let steve = attack(64);
        assert_eq!(steve["slots"].as_array().map(Vec::len), Some(2));
        let t: Vec<f64> =
            (0..5).filter_map(|i| steve["slots"][0]["table"][i].as_f64()).map(|v| (v * 1000.0).round()).collect();
        assert_eq!(t, [0.0, 0.0, 0.0, 4000.0, 101.0]);
        Ok(())
    }
}
