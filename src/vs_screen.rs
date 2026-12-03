//! The VS / loading screen between the select screen and the fight (scene 4 substates 5..8, 0x1df2b0 / 0x1df620).
//! - Pictures: entry 243 (12 TIM2: bar, clouds top / bottom, lightning, TEKKEN 4 logo, two text strips, S and V in
//!   green and chrome, flare), portraits 244 + pic (248x307; 268..270 are P2-only pictures for pics 14, 18, 12) and
//!   the glow overlay 271. These entries are keyed + LZSS (first decoded bytes ff "TIM2").
//! - pic of a roster index = byte 0x329f30[16 * roster + 8]; glow tint = rgb bytes 0x32a0c0 + 3 * pic.
//! - Arcade stage ladder (0x1e7240): for match m < 7 a random unused stage from table 0x30f2d0[m] (u32 count,
//!   u32 pointer to u32 stage ids); the last match is stage 11. VS picks the stage on the select screen.
use crate::{container, movelist, tim2};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

/// Keyed prefix + LZSS -> the TIM2 stream (raw data is returned when it already holds TIM2 pictures).
pub fn unpack(raw: &[u8], id: u16) -> Vec<u8> {
    // read_entry may already have removed the key (container::looks_keyed)
    if raw.get(1..5) == Some(b"TIM2") { return movelist::decompress(raw); }
    let mut d = raw.to_vec();
    container::unkey(&mut d, id);
    if d.get(1..5) == Some(b"TIM2") { return movelist::decompress(&d); }
    if raw.windows(4).take(0x400).any(|w| w == b"TIM2") { return raw.to_vec(); }
    d
}

pub fn tables(elf: &[u8]) -> Value {
    let pic: Vec<i32> = (0..25).map(|r| at(elf, 0x329f30 + 16 * r + 8, 1).map(|b| b[0] as i32).unwrap_or(-1)).collect();
    let tint: Vec<[u8; 3]> = (0..28).map(|p| at(elf, 0x32a0c0 + 3 * p, 3).map(|b| [b[0], b[1], b[2]]).unwrap_or([128; 3])).collect();
    let ladder: Vec<Vec<u32>> = (0..7).map(|m| {
        at(elf, 0x30f2d0 + 8 * m, 8).map(|r| {
            let (n, p) = (u32_(r, 0) as usize, u32_(r, 4) as usize);
            (0..n.min(16)).filter_map(|k| at(elf, p + 4 * k, 4).map(|b| u32_(b, 0))).collect()
        }).unwrap_or_default()
    }).collect();
    json!({"pic_of_roster": pic, "tint": tint, "ladder": ladder, "final_stage": 11})
}

/// Writes ui/vs/*.png and returns the screen document (pictures, portraits, timeline constants).
pub fn export(t: &Value, read: &mut dyn FnMut(u16) -> Result<Vec<u8>>, out: &Path) -> Result<Value> {
    let dir = out.join("ui/vs");
    std::fs::create_dir_all(&dir)?;
    let save = |pic: &tim2::Picture, name: &str| -> Result<Value> {
        let file = format!("ui/vs/{name}.png");
        tim2::write_png(&out.join(&file), pic.width, pic.height, &pic.rgba)?;
        Ok(json!({"file": file, "size": [pic.width, pic.height]}))
    };
    let bg = tim2::scan(&unpack(&read(243)?, 243));
    let pics: Vec<Value> = bg.iter().enumerate().map(|(k, p)| save(p, &format!("bg_{k:02}"))).collect::<Result<_>>()?;
    let mut portraits = Vec::new();
    for id in 244u16..=270 {
        let p = tim2::scan(&unpack(&read(id)?, id));
        portraits.push(match p.first() { Some(p) => save(p, &format!("portrait_{id:04}"))?, None => Value::Null });
    }
    let glow = tim2::scan(&unpack(&read(271)?, 271)).first().map(|p| save(p, "glow")).transpose()?;
    Ok(json!({
        "pictures": pics, "portraits": portraits, "glow": glow,
        "pic_of_roster": t["pic_of_roster"], "tint": t["tint"], "ladder": t["ladder"], "final_stage": t["final_stage"],
        // P2-only pictures: pic 14 -> 268, 18 -> 269, 12 -> 270 (drawn with U flipped)
        "p2_pic": {"14": 24, "18": 25, "12": 26},
        "se": [0xd4, 0xd5], "min_frames": 180, "anim_frames": 106, "fade_out": 16, "hold": 15,
        "select_fade": 47, "fight_fade_in": 16,
        "title": {"arcade": "STAGE %d", "arcade_final": "FINAL STAGE", "vs": "VS BATTLE", "type": 2, "palette": 6, "y": 44},
        // portrait quad 244x306 world units, select-screen projection sx = 320 + 686.24 X / Z, sy = 224 + 640.49 Y / Z
        "portrait": {"w": 244, "h": 306, "fx": 686.24, "fy": 640.49, "x": 178, "y": -8, "z": 683, "z0": 783, "x0": 522, "yaw": 0.3927}
    }))
}
