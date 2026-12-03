//! In-fight banners and announcer (round start, FIGHT!, K.O. and friends, win text).
//!
//! - Banners are text in the big glyph font: DATA.BIN entry 2, TIM2 #0 (360x671 PSMT4, 6 columns of 60x61 cells,
//!   glyph = c - 0x20 with a-z folded to A-Z). TIM2 #k+2 only carry CLUTs: palette k (TEX0 table 0x392600).
//!   Drawn with TCC=1 / MODULATE, vertex A = 64a and ALPHA 0x44, so the CLUT alpha byte acts as plain 8-bit alpha
//!   times the banner alpha a (not the 0x80 = 1.0 rule).
//! - Text objects (create 0x1efd20, step/draw 0x1effa8): in 8 frames s0 -> 1 and a 0 -> 1, hold, out 8 frames.
//!   Type 2: advance 27, cell height 30, glyph 30x30 * s; type 3: advance 52, cell height 60, glyph 60x61 * s;
//!   glyph k at left = x + k*adv + adv/2 - gw*s/2, top = y + cell_h/2 - gh*s/2.
//! - Announcer: IOP voice bank 1 (DATA.BIN entry 5, zsiopdrv record table, 22043 Hz) played as 0x100 | record;
//!   global SE (entry 3, descriptor 0) for "Fight!" 0xca, "You win" 0xc6, "You lose" 0xc7, "wins" 0xc8, "Draw" 0xd2.
//! - K.O. table 0x30b998 (12 bytes: text ptr, u32 SE, u32 IOP voice): TIME UP, DOUBLE K.O.,
//!   PERFECT (winner at full health), GREAT (winner under 5 %), else K.O.
//! - HUD (0x1f1628): atlas DATA.BIN 1097 (19 pictures), name plates 1098 (plate = 0x329f30[16 * roster]).
//! - Name voices: 0x30ed80 (8 bytes per roster index: u16 IOP voice id, u8 frames until the "wins" SE).
#[cfg(feature = "cli")]
use crate::adpcm;
use serde_json::{Value, json};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn u16_(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn cstr(elf: &[u8], va: usize) -> Option<String> {
    let s = elf.get(va.checked_sub(VA)? + OFF..)?;
    let e = s.iter().position(|&b| b == 0)?;
    (e < 64).then(|| String::from_utf8_lossy(&s[..e]).into_owned())
}

/// The banners' places, sizes and palettes, their fade and the round's timeline (frames from the round's start).
pub fn layout() -> Value {
    json!({
        "anim": {"in": 8, "out": 8},
        "banners": {
            "round": {"text": "ROUND %d", "x": 225, "y": 186, "type": 2, "palette": 10, "s0": 1.25, "hold": 30},
            "final_round": {"text": "FINAL ROUND", "x": 171, "y": 186, "type": 2, "palette": 10, "s0": 1.25, "hold": 30},
            "ready": {"text": "READY?", "x": 164, "y": 228, "type": 3, "palette": 10, "s0": 1.25, "hold": 30},
            "fight": {"text": "FIGHT!", "x": 164, "y": 194, "type": 3, "palette": 7, "s0": 2.0, "hold": 30},
            "ko": {"y": 194, "type": 3, "s0": 2.0, "hold": 60},
            "result": {"y": 194, "type": 3, "s0": 1.25, "hold": 120, "palette_win": 5, "palette_lose": 6, "palette_draw": 13},
            "wins": {"y": [164, 224], "type": 3, "palette": 5, "s0": 1.25, "hold": 120}
        },
        "timeline": {"round_voice": 2, "round_banner": 8, "fight_banner": 112, "fight_voice": 120, "control": 151,
            "ko_banner": 2, "replay": 120, "result_text": 10, "round_end": 255},
    })
}

/// TIM2 pictures as (width, height, image type, raw image bytes, raw 32-bit CLUT).
pub fn pictures(d: &[u8]) -> Vec<(usize, usize, u8, Vec<u8>, Vec<[u8; 4]>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(rel) = d[i..].windows(4).position(|w| w == b"TIM2") {
        let t = i + rel;
        let mut p = t + 16;
        for _ in 0..u16_(d, t + 6).min(256) {
            if p + 48 > d.len() { break; }
            let (total, cs, is, hs) = (u32_(d, p) as usize, u32_(d, p + 4) as usize, u32_(d, p + 8) as usize, u16_(d, p + 12) as usize);
            if hs < 48 || total != hs + cs + is || p + total > d.len() { break; }
            let (w, h, it) = (u16_(d, p + 20) as usize, u16_(d, p + 22) as usize, d[p + 19]);
            let clut = d[p + hs + is..p + hs + is + cs].chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
            out.push((w, h, it, d[p + hs..p + hs + is].to_vec(), clut));
            p += total;
        }
        i = t + 4;
    }
    out
}

/// RGBA of a picture with its CLUT, keeping the full 0..255 alpha byte (the HUD and the glyphs use it as
/// plain 8-bit alpha through MODULATE with vertex A = 64, not the 0x80 = 1.0 rule).
pub fn rgba(w: usize, h: usize, it: u8, img: &[u8], clut: &[[u8; 4]]) -> Option<Vec<u8>> {
    let pal = |i: usize| -> [u8; 4] {
        let j = if clut.len() == 256 { crate::tim2::unswizzle_clut(i) } else { i };
        clut.get(j).copied().unwrap_or_default()
    };
    let mut out = vec![0u8; w * h * 4];
    for i in 0..w * h {
        let c = match it {
            4 => pal(((img.get(i / 2)? >> ((i & 1) * 4)) & 15) as usize),
            5 => pal(*img.get(i)? as usize),
            3 => { let o = 4 * i; [*img.get(o)?, img[o + 1], img[o + 2], img[o + 3]] }
            _ => return None,
        };
        out[4 * i..4 * i + 4].copy_from_slice(&c);
    }
    Some(out)
}

pub struct Banks<'a> { pub glyphs: &'a [u8], pub se: &'a [u8], pub announcer: &'a [u8], pub hud: &'a [u8], pub plates: &'a [u8] }

/// Writes `ui/glyph_pNN.png` (the sheet in each palette) and the announcer clips, and returns the banner document.
/// The executable's tables: K.O. table, short names and name voices per roster index, roster per slot.
pub fn tables(elf: &[u8], rel: crate::index::Release, slots: &[(i32, u16)]) -> Value {
    let ko: Vec<Value> = (0..5).filter_map(|i| {
        let r = at(elf, rel.va(0x30b998) + 12 * i, 12)?;
        // {char* text, u32 SE, u32 IOP voice}; 0x1bb7b0 draws index 1 (TIME UP) in palette 14, the rest in 7
        Some(json!({"text": cstr(elf, u32_(r, 0) as usize)?, "se": u32_(r, 4) & 0xfff, "voice": u32_(r, 8) & 0xff, "palette": if i == 1 { 14 } else { 7 }}))
    }).collect();
    let roster: Vec<Value> = (0..25).map(|i| {
        let short = at(elf, rel.va(0x31a5c8) + 4 * i, 4).and_then(|p| cstr(elf, u32_(p, 0) as usize));
        let v = at(elf, rel.va(0x30ed80) + 8 * i, 8);
        json!({"short": short, "voice": v.map(|v| u16_(v, 0) & 0xff), "wins_delay": v.map(|v| v[2])})
    }).collect();
    // mode-7 scene camera (arm 0x21f548, update 0x21f858): 10-point Bezier eye paths (i16 mm, stride 0x40)
    let path = |va: usize| -> Option<Vec<[i16; 3]>> {
        let b = at(elf, va, 60)?;
        Some((0..10).map(|k| [0, 1, 2].map(|c| i16::from_le_bytes([b[6 * k + 2 * c], b[6 * k + 2 * c + 1]]))).collect())
    };
    let paths = json!({"round_a": path(0x319f48), "round_top": path(0x319f88), "round_side": path(0x319fc8),
        "ko_p2_won": path(0x31a008), "ko_p1_won": path(0x31a048), "intro": path(0x31a088)});
    // standing pelvis height by character id (f32 mm) and the per-stage round-start mask (+6 of 0x318470 + 8v)
    let stand: Vec<f32> = (0..64).map_while(|i| at(elf, 0x317c88 + 4 * i, 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()))).take_while(|v| (500.0..2000.0).contains(v)).collect();
    let masks: Vec<u16> = (0..17).map(|v| at(elf, 0x318470 + 8 * v + 6, 2).map(|b| u16_(b, 0)).unwrap_or(0)).collect();
    // name plate per roster index (0x24f0c0: 0x329f30 + 16 * roster)
    let plate: Vec<i32> = (0..25).map(|r| at(elf, 0x329f30 + 16 * r, 4).map(|b| u32_(b, 0) as i32).unwrap_or(-1)).collect();
    json!({"ko_table": ko, "roster": roster, "plate_of_roster": plate, "slot_roster": slots.iter().map(|s| s.0).collect::<Vec<_>>(),
        "scene_cam": {"paths": paths, "stand_height": stand, "no_top_mask": masks, "hfov": 50.0, "smooth": 0.05}})
}

#[cfg(feature = "cli")]
pub fn export(tables: &Value, fsnd: &crate::fighter_snd::Info, b: &Banks, out: &std::path::Path) -> anyhow::Result<Value> {
    let dir = out.join("ui");
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(out.join("audio/announcer"))?;
    // glyph sheet in its 25 palettes
    let pics = pictures(b.glyphs);
    let mut palettes = Vec::new();
    if let Some((w, h, 4, img, _)) = pics.first().cloned() {
        for (k, p) in pics.iter().skip(2).enumerate() {
            let clut = &p.4;
            if clut.len() < 16 { continue; }
            let mut rgba = vec![0u8; w * h * 4];
            for i in 0..w * h {
                let c = clut[((img[i / 2] >> ((i & 1) * 4)) & 15) as usize];
                rgba[4 * i..4 * i + 4].copy_from_slice(&c);
            }
            let file = format!("ui/glyph_p{k:02}.png");
            crate::tim2::write_png(&out.join(&file), w as u32, h as u32, &rgba)?;
            palettes.push(file);
        }
    }
    // HUD atlas (entry 1097, 19 pictures, drawn whole) and the name plates (entry 1098, 128x18)
    let mut hud = Vec::new();
    for (k, (w, h, it, img, clut)) in pictures(b.hud).into_iter().enumerate() {
        let Some(px) = rgba(w, h, it, &img, &clut) else { hud.push(json!(null)); continue };
        let file = format!("ui/hud_{k:02}.png");
        crate::tim2::write_png(&out.join(&file), w as u32, h as u32, &px)?;
        hud.push(json!({"file": file, "size": [w, h]}));
    }
    let mut plates = Vec::new();
    for (k, (w, h, it, img, clut)) in pictures(b.plates).into_iter().enumerate() {
        let Some(px) = rgba(w, h, it, &img, &clut) else { plates.push(json!(null)); continue };
        let file = format!("ui/plate_{k:02}.png");
        crate::tim2::write_png(&out.join(&file), w as u32, h as u32, &px)?;
        plates.push(json!({"file": file, "size": [w, h]}));
    }
    // announcer: IOP bank 1 records and the global SE lines
    let mut iop = Vec::new();
    for (r, &(off, size)) in fsnd.iop_records(1).iter().enumerate() {
        let (off, size) = (off as usize, size as usize);
        if off >= b.announcer.len() || size == 0 { iop.push(Value::Null); continue; }
        let file = format!("audio/announcer/iop_{r:02}.ogg");
        let mut pcm = Vec::new();
        adpcm::decode_mono(&b.announcer[off..(off + size).min(b.announcer.len())], &mut pcm, &mut (0, 0));
        adpcm::write_ogg(&out.join(&file), &[pcm], 22043)?;
        iop.push(json!(file));
    }
    let mut se = json!({});
    for id in [0xc6u16, 0xc7, 0xc8, 0xca, 0xd2, 0xbd, 0xbe, 0xbf, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 8, 10, 11, 0xd4, 0xd5] {
        if let Some((off, rate, vol)) = fsnd.global_se(id) {
            let file = format!("audio/announcer/se_{id:02x}.ogg");
            let pcm = crate::select::sound(b.se, off as usize);
            adpcm::write_ogg(&out.join(&file), &[pcm], rate)?;
            se[format!("{id:#x}")] = json!({"file": file, "volume": vol});
        }
    }
    Ok(json!({
        "glyphs": {"palettes": palettes, "cell": [60, 61], "columns": 6,
            "types": {"2": {"adv": 27, "cell_h": 30, "gw": 30, "gh": 30}, "3": {"adv": 52, "cell_h": 60, "gw": 60, "gh": 61}}},
        "anim": layout()["anim"], "banners": layout()["banners"], "timeline": layout()["timeline"],
        "ko_table": tables["ko_table"], "roster": tables["roster"], "slot_roster": tables["slot_roster"],
        "scene_cam": tables["scene_cam"],
        "hud": {"atlas": hud, "plates": plates, "plate_of_roster": tables["plate_of_roster"], "timer_frames": 3600, "rounds_to_win": 2,
            "max_hp": 10813440},
        "voices": {"iop": iop, "se": se, "round_base": 2, "final_round": 12},
        // in-fight pause (0x1a9100 / 0x2723c8): entry 1111 pictures and 2DL, entry 18 frame, help lines from entry 9
        "pause": {"dim": 76.0 / 128.0, "intro": 17, "help_base": 0x95, "duck": 0.25, "duck_frames": 60,
            "mode_colour": [20, 60, 120], "bar_colour": [0, 80, 160], "se": {"open": 8, "move": 11, "confirm": 8}},
        // arcade continue (0x1e0220 / 0x1e8878) and game over (0x1e00d8 / 0x1e0128), printf 0x22baf8 (pen top-left)
        "continue": {"text": "CONTINUE? %d", "x": 34, "y": 194, "type": 3, "palette": 18, "counter": 990, "step": 110,
            "skip_below": 769, "voice": 26, "count_se": 0x10c4, "start_se": 10, "song": 16},
        "game_over": {"text": "GAME OVER", "x": 86, "y": 198, "type": 3, "palette": 20, "frames": 180, "voice": 27, "song": 17}
    }))
}
