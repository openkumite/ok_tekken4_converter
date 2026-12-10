//! Stage sound: the stage's music song and its ambient sounds.
//!
//! - Sound bank: DATA.BIN entry 992 + 4v, raw SPU2 PS-ADPCM (mono, no header). Its clips are described by the
//!   EE SE descriptor table 0x31b190 (16 bytes: u32 records, u32 bank size, u16 type, u16 first SE id, u32
//!   count); stage v uses descriptor v + 1 (loaded into SE slot 2 by 0x224e28). Record k (8 bytes): u32 byte
//!   offset, u16 pitch (rate = pitch * 48000 / 4096), u8 volume (0x40 = full), u8 voice group. A clip ends at
//!   the first ADPCM frame with flag bit 0; bit 1 also set = it loops back to the last frame flagged bit 2.
//! - Ambient play rules: the per-stage switch 0x221e08 (jump table 0x31a540) run once at fight start; the
//!   roles below transcribe it (centred / left / right gains, POS points with near/far falloff, the AIRPORT
//!   plane fly-by timer 0x221a58, BUILDING rotor loops following the helicopters, the crowd cheers 0x221b58
//!   (big hit, also the stage crowd's cheer requirement 0x83) and 0x221c70 (KO)).
//! - Music: table 0x31abf0 (one i32 per stage: the BGM index; STATUE = random from the pool 0x31ac58).
use crate::adpcm;
use serde_json::{Value, json};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

/// Per stage: (first SE id, records (offset, pitch, volume, group)), and the stage music value.
#[derive(Clone, Default)]
pub struct Info { pub banks: Vec<(u16, Vec<(u32, u16, u8, u8)>)>, pub music: Vec<i32>, pub pool: Vec<i32> }

pub fn info(elf: &[u8], rel: crate::index::Release) -> Info {
    let mut out = Info::default();
    for v in 0..17 {
        let d = at(elf, rel.va(0x31b190) + 16 * (v + 1), 16);
        let bank = d.and_then(|d| {
            let (recs, count, first) = (u32_(d, 0) as usize, u32_(d, 12) as usize, u16::from_le_bytes([d[10], d[11]]));
            if count == 0 || count > 64 { return None; }
            let r: Option<Vec<_>> = (0..count).map(|k| at(elf, recs + 8 * k, 8).map(|r| (u32_(r, 0), u16::from_le_bytes([r[4], r[5]]), r[6], r[7]))).collect();
            r.map(|r| (first, r))
        });
        out.banks.push(bank.unwrap_or_default());
        out.music.push(at(elf, rel.va(0x31abf0) + 4 * v, 4).map(|b| u32_(b, 0) as i32).unwrap_or(-1));
    }
    out.pool = (0..19).filter_map(|k| at(elf, rel.va(0x31ac58) + 4 * k, 4).map(|b| u32_(b, 0) as i32)).collect();
    out
}

/// How the stage code plays each sound id (0x221e08 per stage index).
fn role(stage: usize, id: u16) -> Option<Value> {
    Some(match (stage, id) {
        (0, 214) => json!({"kind": "centre", "gain": 0.5}),
        (0, 215) => json!({"kind": "point", "point": 100, "near": 5.0, "far": 60.0}),
        (0, 216) => json!({"kind": "point", "point": 101, "near": 1.0, "far": 30.0}),
        (0, 217) => json!({"kind": "periodic", "first_s": 8.0, "period_s": 40.0, "gain": 1.0}),
        (1, 218..=220) => json!({"kind": "centre", "gain": 1.0}),
        (1, 221..=223) => json!({"kind": "follow_object", "object": id - 221, "near": 3.0, "far": 60.0}),
        (2, 225) | (4, 228) | (4, 230) | (6, 234) => json!({"kind": "left", "gain": 1.0}),
        (2, 226) | (4, 229) | (4, 231) | (6, 235) => json!({"kind": "right", "gain": 1.0}),
        // BEACH (0x2224e8 / 0x221938): gain from the 3D distance of the camera (mm) to the line through p1, p2
        // (.data 0x31a520 / 0x31a530, stored in metres but used as-is against the camera in mm): g = 1 within
        // 6000, linear to 0 at 30000
        (5, 232) => json!({"kind": "left", "gain": 1.0, "shoreline": {"p1": [9.573, 0.4, -36.988], "p2": [-11.239, 0.4, 39.573], "near": 6000.0, "far": 30000.0}}),
        (5, 233) => json!({"kind": "right", "gain": 1.0, "shoreline": {"p1": [9.573, 0.4, -36.988], "p2": [-11.239, 0.4, 39.573], "near": 6000.0, "far": 30000.0}}),
        (3, 227) | (8, 236) | (9, 263) => json!({"kind": "centre", "gain": 1.0}),
        (8, 238) | (9, 265) => json!({"kind": "ko_cheer"}),
        (8, 239) | (9, 266) => json!({"kind": "hit_cheer", "cooldown_s": 0.5}),
        _ => return None,
    })
}

/// One clip: (pcm, loop start sample) decoded the way the SPU plays it.
pub(crate) fn clip(bank: &[u8], off: usize) -> Option<(Vec<i16>, Option<usize>)> {
    let n = bank.len() / 16;
    let mut f = off / 16;
    let mut ls = f;
    let (end, looped) = loop {
        if f >= n { break (n.saturating_sub(1), false); }
        let fl = bank[16 * f + 1];
        if fl & 4 != 0 { ls = f; }
        if fl & 1 != 0 { break (f, fl & 2 != 0); }
        f += 1;
    };
    let e = (end + 1) * 16;
    if e <= off { return None; }
    let mut pcm = Vec::new();
    let mut h = (0, 0);
    adpcm::decode_mono(&bank[off..e], &mut pcm, &mut h);
    if !looped { return Some((pcm, None)); }
    // the loop body once more with the history carried over the wrap, so looping the buffer is seamless
    let l0 = (ls * 16 - off) / 16 * 28;
    let mut again = Vec::new();
    adpcm::decode_mono(&bank[ls * 16..e], &mut again, &mut h);
    pcm.truncate(l0);
    pcm.extend(again);
    Some((pcm, Some(l0)))
}

/// Writes the stage's ambient clips (`stages/<id>_snd_<se>.ogg`) and returns the stage sound document.
/// `save(file stem, samples, rate)` writes a clip and returns its file under the output (`stages/...`).
pub fn export(info: &Info, v: usize, bank: &[u8], points: &[crate::stage_obj::Record], save: &mut dyn FnMut(&str, Vec<i16>, u32) -> anyhow::Result<String>, name: &str) -> anyhow::Result<Value> {
    let mut sounds = Vec::new();
    if let Some((first, recs)) = info.banks.get(v) {
        for (k, &(off, pitch, vol, group)) in recs.iter().enumerate() {
            let id = first + k as u16;
            let Some(mut role) = role(v, id) else { continue };
            let Some((pcm, loop_at)) = clip(bank, off as usize) else { continue };
            let rate = (pitch as u32 * 48000 / 4096).max(1000);
            let file = save(&format!("{name}_snd_{id}"), pcm, rate)?;
            if let Some(p) = role.get("point").and_then(|p| p.as_u64()) {
                if let Some(r) = points.iter().find(|r| r.id as u64 == p) { role["position"] = json!(r.pos.map(|x| x * 0.001)); }
            }
            sounds.push(json!({"id": id, "file": file, "rate": rate, "loop_start_s": loop_at.map(|s| s as f32 / rate as f32),
                "volume": vol as f32 / 64.0, "group": group, "role": role}));
        }
    }
    let m = info.music.get(v).copied().unwrap_or(-1);
    let music = if (0..43).contains(&m) { json!({"song": m}) } else { json!({"random_pool": info.pool}) };
    Ok(json!({"music": music, "sounds": sounds,
        "pan_law": "camera-relative (0x221778): g = 1 within near, linear to 0 at far; behind the camera z x 1.6; a = 1 - |dir.z|; the side the source is on gets g(1+a)/2, the other g(1-a)/2"}))
}
