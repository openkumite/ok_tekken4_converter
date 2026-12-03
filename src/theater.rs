//! THEATER (scene 0xd, update 0x213518, draw 0x213930) and its prologue / epilogue text pages (0x249b50..0x249a68).
//! - Screen: entry 1113 (81 TIM2 + 2DL, exported as menu/layout_1113.json) over the entry 18 frame.
//! - Cells: table 0x312ac0, 0x34 bytes per cell (u8 theater id, then 4 buttons of 12 bytes at +4: u8 picture / slot,
//!   u8 item type (0 prologue, 1 epilogue, 2 movie, 3 EMBU, 5 none, 6 exit), u32 command list, i32 ending flag);
//!   command lists are 4-byte (i16 type, i16 param): 0 / 1 text page set, 2 movie (entry 48 + param), 3 EMBU, 7 end.
//!   Navigation 0x312a30 (6 bytes: id, 0, up, down, left, right; 0xff = back to the left menu).
//! - Page sets p (0..20 prologues by story index, 21..39 epilogues): record 0x329708 (i32 sub-page count, voice id,
//!   BGM, subtitle entry); pictures 119 + 3p (one 640x448 picture per sub-page, then the bar icons), text 120 + 3p
//!   (string container + one CAPT block per sub-page), narration 121 + 3p (prologues; one clip per sub-page, records
//!   of IOP bank 0x1a + p in the zsiopdrv table, 22050 Hz assumed). Text and pictures are written to out/ only.
use crate::{adpcm, fighter_snd, tim2};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn i32_(b: &[u8], o: usize) -> i32 { u32_(b, o) as i32 }

pub fn tables(elf: &[u8]) -> Value {
    let cells: Vec<Value> = (0..24).filter_map(|c| {
        let r = at(elf, 0x312ac0 + 0x34 * c, 0x34)?;
        let nav = at(elf, 0x312a30 + 6 * c, 6)?;
        let buttons: Vec<Value> = (0..4).map(|k| {
            let e = 4 + 12 * k;
            let (pic, ty, list, flag) = (r[e], r[e + 1], u32_(r, e + 4) as usize, i32_(r, e + 8));
            let mut cmds = Vec::new();
            let mut q = list;
            while list != 0 && cmds.len() < 16 {
                let Some(b) = at(elf, q, 4) else { break };
                let (t, p) = (i16::from_le_bytes([b[0], b[1]]), i16::from_le_bytes([b[2], b[3]]));
                cmds.push(json!([t, p]));
                if t == 7 { break; }
                q += 4;
            }
            json!({"pic": pic, "type": ty, "flag": flag, "commands": cmds})
        }).collect();
        Some(json!({"id": r[0], "nav": [nav[2], nav[3], nav[4], nav[5]], "buttons": buttons}))
    }).collect();
    let pages: Vec<Value> = (0..40).filter_map(|p| {
        let r = at(elf, 0x329708 + 16 * p, 16)?;
        Some(json!({"count": i32_(r, 0), "voice": i32_(r, 4), "bgm": i32_(r, 8), "subtitles": i32_(r, 12)}))
    }).collect();
    json!({"cells": cells, "pages": pages})
}

/// Sub-page strings of a text entry (section 0 string container) and each sub-page's CAPT box (x, y, w, h, gap).
fn text(d: &[u8]) -> Option<(Vec<String>, Vec<[i32; 5]>)> {
    let n = u32_(d.get(..4)?, 0) as usize;
    if n == 0 || n > 64 { return None; }
    let sec = |i: usize| -> Option<(usize, usize)> { let h = d.get(4 + 8 * i..12 + 8 * i)?; Some((u32_(h, 0) as usize, u32_(h, 4) as usize)) };
    let (o0, _) = sec(0)?;
    let m = u32_(d.get(o0..o0 + 4)?, 0) as usize;
    let mut lines = Vec::new();
    for i in 0..m.min(16) {
        let h = d.get(o0 + 4 + 8 * i..o0 + 12 + 8 * i)?;
        let (o, z) = (o0 + u32_(h, 0) as usize, u32_(h, 4) as usize);
        let b = d.get(o..o + z)?;
        let b = &b[..b.iter().position(|&c| c == 5).unwrap_or(b.len())];
        lines.push(b.iter().map(|&c| c as char).collect::<String>().replace('\r', ""));
    }
    let capt = (1..n).filter_map(|i| {
        let (o, _) = sec(i)?;
        let c = d.get(o..o + 0x40)?;
        c.starts_with(b"CAPT").then(|| [i32_(c, 0x20), i32_(c, 0x24), i32_(c, 0x28), i32_(c, 0x2c), i32_(c, 0x38)])
    }).collect();
    Some((lines, capt))
}

pub fn export(t: &Value, fsnd: &fighter_snd::Info, read: &mut dyn FnMut(u16) -> Result<Vec<u8>>, out: &Path) -> Result<Value> {
    let dir = out.join("ui/theater");
    std::fs::create_dir_all(&dir)?;
    let mut pages = Vec::new();
    for (p, rec) in t["pages"].as_array().into_iter().flatten().enumerate() {
        let count = rec["count"].as_i64().unwrap_or(0).max(0) as usize;
        let pe = 119 + 3 * p as u16;
        let raw = read(pe)?;
        let mut pics = tim2::scan(&raw);
        if pics.is_empty() { pics = tim2::scan(&crate::vs_screen::unpack(&raw, pe)); }
        let mut files = Vec::new();
        for (k, pic) in pics.iter().enumerate() {
            let f = format!("ui/theater/p{p:02}_{k:02}.png");
            tim2::write_png(&out.join(&f), pic.width, pic.height, &pic.rgba)?;
            files.push(json!({"file": f, "size": [pic.width, pic.height]}));
        }
        let (lines, capt) = text(&read(pe + 1)?).unwrap_or_default();
        let text_file = format!("ui/theater/text_{p:02}.json");
        std::fs::write(out.join(&text_file), serde_json::to_vec(&json!({"pages": lines, "capt": capt}))?)?;
        let mut voice = Vec::new();
        if rec["voice"].as_i64().unwrap_or(-1) >= 0 {
            let snd = read(pe + 2)?;
            for (k, &(off, size)) in fsnd.iop_records(0x1a + p as u32).iter().take(count).enumerate() {
                let (off, size) = (off as usize, size as usize);
                if off >= snd.len() || size == 0 { voice.push(Value::Null); continue; }
                let f = format!("ui/theater/v{p:02}_{k}.ogg");
                let mut pcm = Vec::new();
                adpcm::decode_mono(&snd[off..(off + size).min(snd.len())], &mut pcm, &mut (0, 0));
                adpcm::write_ogg(&out.join(&f), &[pcm], 22050)?;
                voice.push(json!(f));
            }
        }
        pages.push(json!({"count": count, "voice_id": rec["voice"], "bgm": rec["bgm"], "pictures": files, "text": text_file, "voice": voice}));
    }
    Ok(json!({"cells": t["cells"], "pages": pages,
        // 0x249b50..: fade 90, line slot 150 (fade in 50), first blank after text +75, circle held x20, NEXT 20 frames,
        // advance 30 frames after the narration (300 without), text at y 32 + 30 per line centred on x 320
        "timing": {"fade": 90, "line": 150, "line_fade": 50, "blank": 75, "fast": 20, "next": 20, "after_voice": 30, "no_voice": 300},
        "text_layout": {"x": 320, "y": 32, "pitch": 30, "colour": 112},
        "se": {"move": 11, "confirm": 8, "start": 9}}))
}
