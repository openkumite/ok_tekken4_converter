//! STORY BATTLE for the pack (`t4/story/`): t4conv's story.rs / theater.rs tables read at their Europe addresses and
//! files (PCSX2-free: the records found by their shapes, `Release::va`).
//!
//! ```text
//! assets/t4/story/story.json  {"stories": per story index (0x2B8E60, 0x38 bytes each: PAL 0x2B9B60) {"scripts": per
//!                             fight its bytes (0x19 the next page set, 0x04 the VS screen and the fight, 0x1D the next
//!                             movie), "pages", "movies", "player_costume" [fight, mask], "opponents" [fight, block,
//!                             mask], "stages" [fight, stage], "excluded" blocks}, "blocks": each block's slots (0x2BA620),
//!                             "story_of_slot" (0x30E100 + 0x14, 28 bytes a slot), "boss_block" 13, "final_stage" 11,
//!                             "pages": per page set p (0..20 prologues by story index, 21..39 epilogues; 0x329708, PAL
//!                             0x32C088) {"count", "bgm", "pictures": [file] one a sub-page, "text": [its lines] one
//!                             string a sub-page, "capt": its boxes [x, y, w, h, gap], "voice": [file or null]},
//!                             "music": {"40" / "41": file}, "timing" (0x249B50..)}
//! assets/t4/story/bar_KK.png  the pages' bar (its pictures after the sub-pages' in each set)
//! assets/t4/story/pPP_KK.png  page set PP's sub-page KK (Europe: file 248 + 7 p, its text 249 + 7 p in English,
//!                             250-253 the other four languages, the narration 254 + 7 p)
//! assets/t4/story/vPP_K.flac  its narration of sub-page K (IOP bank 0x1A + p, 22050 Hz)
//! assets/t4/music/story_NN.flac  the pages' songs (BGM 40 prologue, 41 epilogue)
//! ```
use crate::archive::Archive;
use crate::pack::guarded;
use crate::{adpcm, bgm, fighter_snd, index::Release, tim2};
use anyhow::Result;
use ok_converter_common::psx;
use serde_json::{Value, json};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;

fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> {
    elf.get(va.checked_sub(VA)? + OFF..(va - VA + OFF).checked_add(n)?)
}

fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*b.get(o..)?.first_chunk()?))
}

fn w(elf: &[u8], va: usize) -> Option<usize> {
    at(elf, va, 4).and_then(|b| u32le(b, 0)).map(|v| v as usize)
}

/// The stories, blocks and slots' story indices (t4conv's story.rs at this release's addresses).
fn tables(elf: &[u8], rel: Release) -> Value {
    let (records, blocks_at, slots_at) = (rel.va(0x2B8E60), rel.va(0x2BA620), rel.va(0x30E100));
    let blocks: Vec<Vec<usize>> = (0..21)
        .map(|b| {
            let (p, c) = (w(elf, blocks_at + 12 * b).unwrap_or(0), w(elf, blocks_at + 12 * b + 4).unwrap_or(0));
            (0..c.min(16)).filter_map(|i| w(elf, p + 4 * i)).collect()
        })
        .collect();
    let story_of_slot: Vec<i64> = (0..112)
        .map_while(|s| at(elf, slots_at + 28 * s + 0x14, 4).and_then(|b| u32le(b, 0)).map(|v| i64::from(v as i32)))
        .collect();
    let stories: Vec<Value> = (0..22)
        .filter_map(|m| {
            let a = records + 0x38 * m;
            let r: Vec<usize> = (0..14).map(|i| w(elf, a + 4 * i)).collect::<Option<_>>()?;
            let n = r.first()?.to_owned().min(16);
            let scripts: Vec<Vec<u8>> = (0..n)
                .map(|k| {
                    let mut p = w(elf, r.get(1).copied().unwrap_or(0) + 4 * k).unwrap_or(0);
                    let mut bs = Vec::new();
                    while let Some(&b) = at(elf, p, 1).and_then(|x| x.first()) {
                        if b == 0x18 || bs.len() > 16 {
                            break;
                        }
                        bs.push(b);
                        p += 1;
                    }
                    bs
                })
                .collect();
            let list = |k: usize, stride: usize| -> Vec<Vec<u8>> {
                let (c, p) = (r.get(2 * k).copied().unwrap_or(0), r.get(2 * k + 1).copied().unwrap_or(0));
                (0..c.min(64)).filter_map(|i| at(elf, p + stride * i, stride).map(<[u8]>::to_vec)).collect()
            };
            let pick = |k: usize, stride: usize, f: &dyn Fn(&[u8]) -> Value| -> Vec<Value> {
                list(k, stride).iter().map(|x| f(x)).collect()
            };
            let b = |x: &[u8], i: usize| x.get(i).copied().unwrap_or(0);
            Some(json!({
                "scripts": scripts,
                "pages": pick(1, 1, &|x| json!(b(x, 0))),
                "movies": pick(2, 1, &|x| json!(b(x, 0))),
                "player_costume": pick(3, 3, &|x| json!([b(x, 0), b(x, 2)])),
                "opponents": pick(4, 3, &|x| json!([b(x, 0), b(x, 1), b(x, 2)])),
                "stages": pick(5, 3, &|x| json!([b(x, 0), b(x, 1)])),
                "excluded": pick(6, 1, &|x| json!(b(x, 0))),
            }))
        })
        .collect();
    json!({"stories": stories, "blocks": blocks, "story_of_slot": story_of_slot, "boss_block": 13, "final_stage": 11})
}

/// A text file's sub-page strings (its section 0 string container; 0x05 ends one) and each sub-page's CAPT box (x, y,
/// w, h, gap): t4conv's theater.rs `text`.
fn text(d: &[u8]) -> Option<(Vec<String>, Vec<[i32; 5]>)> {
    let n = u32le(d, 0)? as usize;
    if n == 0 || n > 64 {
        return None;
    }
    let sec = |i: usize| u32le(d, 4 + 8 * i).map(|v| v as usize);
    let o0 = sec(0)?;
    let m = u32le(d, o0)? as usize;
    let mut lines = Vec::new();
    for i in 0..m.min(16) {
        let (o, z) = (o0 + u32le(d, o0 + 4 + 8 * i)? as usize, u32le(d, o0 + 8 + 8 * i)? as usize);
        let b = d.get(o..o.checked_add(z)?)?;
        lines.push(b.iter().take_while(|&&c| c != 5).map(|&c| char::from(c)).collect::<String>().replace('\r', ""));
    }
    let capt = (1..n)
        .filter_map(|i| {
            let c = d.get(sec(i)?..)?.get(..0x40)?;
            let v = |o: usize| u32le(c, o).map(|v| v as i32).unwrap_or(0);
            c.starts_with(b"CAPT").then(|| [v(0x20), v(0x24), v(0x28), v(0x2C), v(0x38)])
        })
        .collect();
    Some((lines, capt))
}

/// Writes `t4/story/` (module doc) and the pages' songs.
pub fn export(a: &mut Archive, songs: &[bgm::Song], out: &mut dyn FnMut(&str, &[u8]) -> Result<()>) -> Result<()> {
    let rel = a.release;
    let mut doc = tables(&a.elf, rel);
    let snd = guarded("the sound tables", || fighter_snd::info(&a.elf, rel))?;
    let records = rel.va(0x329708);
    let mut pages = Vec::new();
    for p in 0..40usize {
        let Some(r) = at(&a.elf, records + 16 * p, 16).map(<[u8]>::to_vec) else { break };
        let v = |o: usize| u32le(&r, o).map_or(-1, |v| i64::from(v as i32));
        let count = v(0).clamp(0, 16) as usize;
        // (Europe: per page set its pictures, its text in English then French, German, Spanish, Italian, its narration)
        let first = 248 + 7 * p as u16;
        let raw = a.read(first)?;
        let mut pics = guarded("its pictures", || tim2::scan(&raw))?;
        if pics.is_empty() {
            pics = guarded("its pictures", || tim2::scan(&crate::movelist::decompress(&raw)))?;
        }
        let mut files = Vec::new();
        // (a sub-page's picture each, then the bar's: the same in every set, written once)
        for (k, pic) in pics.iter().enumerate() {
            if k >= count && p > 0 {
                break;
            }
            let f = if k < count {
                format!("t4/story/p{p:02}_{k:02}.png")
            } else {
                format!("t4/story/bar_{:02}.png", k - count)
            };
            out(&f, &crate::gltf::png_bytes(pic.width, pic.height, &pic.rgba))?;
            if k < count {
                files.push(f);
            }
        }
        let (lines, capt) = text(&a.read(first + 1)?).unwrap_or_default();
        let mut voice = Vec::new();
        if v(4) >= 0 {
            let d = a.read(first + 6)?;
            for (k, &(off, size)) in snd.iop_records(0x1A + p as u32).iter().take(count).enumerate() {
                let Some(b) = d
                    .get(off as usize..(off as usize).saturating_add(size as usize).min(d.len()))
                    .filter(|b| !b.is_empty())
                else {
                    voice.push(Value::Null);
                    continue;
                };
                let pcm = guarded("its narration", || {
                    let mut pcm = Vec::new();
                    adpcm::decode_mono(b, &mut pcm, &mut (0, 0));
                    pcm
                })?;
                let f = format!("t4/story/v{p:02}_{k}.flac");
                out(&f, &psx::flac(&psx::Pcm { rate: 22050, channels: 1, samples: pcm })?)?;
                voice.push(json!(f));
            }
        }
        pages
            .push(json!({"count": count, "bgm": v(8), "pictures": files, "text": lines, "capt": capt, "voice": voice}));
    }
    let mut music = serde_json::Map::new();
    for index in [40, 41] {
        let Some(so) = songs.iter().find(|s| s.index == index) else { continue };
        let d = a.read(so.entry)?;
        let pcm =
            guarded("a song", || adpcm::decode(&so.data(&d, false), adpcm::Layout { channels: 2, interleave: 0x200 }))?;
        if let [l, r] = &pcm[..] {
            let samples: Vec<i16> = l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect();
            let f = format!("t4/music/story_{index}.flac");
            out(&f, &psx::flac(&psx::Pcm { rate: 44100, channels: 2, samples })?)?;
            music.insert(index.to_string(), json!(f));
        }
    }
    if let Some(o) = doc.as_object_mut() {
        o.insert("pages".into(), pages.into());
        o.insert("music".into(), music.into());
        // 0x249B50..: fades of 90 frames, a line's 150 (fading in over 50), +75 after the first blank line, circle held x20,
        // NEXT over 20, on 30 frames after the narration (300 without); 12 lines centred on x 320 from y 32, 30 apart
        o.insert(
            "timing".into(),
            json!({"fade": 90, "line": 150, "line_fade": 50, "blank": 75, "fast": 20, "next": 20, "after_voice": 30, "no_voice": 300, "x": 320, "y": 32, "pitch": 30}),
        );
    }
    out("t4/story/story.json", &serde_json::to_vec(&doc)?)
}
