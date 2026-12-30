//! The pack: the disc's twelve versus arenas as t4conv exports them for its gallery, placed for Tekken Tag, with
//! their walls, fighter light, ambient sounds, music and stage select pictures ([`convert`]).
//!
//! ```text
//! manifest.json                  {"pack": "t4", "format": FORMAT, "source": {"image", "disc", "release"}, "stages": [...],
//!                                "skipped": what `skip` left out ([`OPTIONAL`])}
//! assets/t4/stage_NN.glb         arena NN as t4conv's gallery draws it (`arena::export`: unlit, extras.ps2_* the GS's
//!                                passes), under a root node that puts the start the PS2's versus fight takes where
//!                                Tekken Tag's is (the fighters' midpoint at the origin on the floor, P1 towards -x);
//!                                scene extras: `t4`, `walls` / `camera_walls` (walls.rs), `t4_floor`, `t4_walls`,
//!                                `t4_quads` (the walls' quads for Tekken 4's rules), `fighter_light`, `ps2_mist`
//!                                (Laboratory's floor mist: effects.rs `mist`), `ps2_fog` (stage_light.rs `fog`)
//! assets/t4/flyby_NN.json       its fly-through (flyby.rs: section 12, the records screen's background), keys in
//!                                Tekken Tag's place; the manifest entry's `flyby`
//! assets/t4/sound/stage_NN_ID.flac  its ambient sounds (stage_snd.rs; their roles in the manifest)
//! assets/t4/music/stage_NN.flac  its song (bgm.rs: intro and loop body; the loop's start in the manifest)
//! assets/pictures/t4/select_NN_K.png  the VS stage select's pictures of arena NN (file 113, PAL 242), K its areas
//! assets/pictures/t4/name_NN.png the stage select's name of arena NN
//! assets/pictures/t4/select_panel_KK.png  the stage panel's own pictures of file 113 (K: 0 glow, 35-37 area letters,
//!                                38 / 39 arrows)
//! assets/t4/walls.glb            Tekken 4's wall reactions (FORMATS.md 10): the common bank's wall motions as clips
//!                                `t4wall_M` (M its motion) on a fighter's skeleton (Paul's first 21 bones, mm) ([`walls`])
//! assets/t4/fighters/NN.*       the fighters (fighters.rs), for Tekken 4 as the main game; the manifest's `fighters`
//! assets/t4/effects/effects.png, effects.json  the fight's particle effects: their pictures (file 58) and kinds (table
//!                                0x322A80) (effects.rs)
//! assets/t4/front/front.json    the front end (Europe's discs): MODE SELECT, the selects, the VS screen, the title, the 3D
//!                                select's pictures, PRACTICE's and the fight's pause menus, the records ([`front`]);
//!                                t4/front/video/NNN.avi its IPU movies (ipu.rs: the title's 235, the select's sky 246)
//! assets/t4/cpu.json            the CPU's data (cpu.rs, Europe's discs): the difficulty's parameters, the bodies' reach,
//!                                the characters' own inputs
//! assets/t4/camera.json         the event cameras' table by camera code, the scripted cameras' share tracks and the
//!                                round result camera's tables (cpu.rs, Europe's discs)
//! assets/t4/video/NN.avi, NN.flac  the movies (movie.rs; NN its number: 01 the opening), `movies.json` ([`movies`])
//! assets/stages/stage_SSS_pK.glb, stage_SSS_motions_K.glb  arena SSS's people (SSS = 200 + NN, OpenKumite's id) as
//!                                Tekken Tag's background characters ([`people`]), the manifest's `people` their scripts
//! ```
//!
//! A stage's manifest entry: `id` (the arena's number), `name`, `file`, `name_picture`, `pictures`, `starts`, `start`,
//! `music`, `loop_start` and `seconds`, `parts` (where its segments start, s), `rounds` (each round goes on at its own),
//! `ending` (`{file, seconds}`, a K.O.'s), `flyby`, `sounds` (stage_snd.rs's roles, positions in Tekken Tag's place, metres).
use crate::archive::Archive;
use crate::walls::{self, Place};
use crate::{adpcm, arena, bgm, container, index, stage_light, stage_obj, stage_snd, tim2};
use anyhow::{Context, Result, anyhow, ensure};
use ok_converter_common::io::{Ctx, DiscFile};
use ok_converter_common::psx;
use serde_json::{Value, json};

pub const FORMAT: i64 = 40;

/// What a conversion can leave out of `assets/` (`skip`; the manifest's "skipped") and about how many bytes each is:
/// the arenas play without it (no music: Tekken Tag's own stage track).
pub const OPTIONAL: [(&str, u64); 2] = [("music", 380_000_000), ("movies", 2_000_000_000)];

/// The part of [`OPTIONAL`] a file of `assets/` is in (the arenas' songs, the movies); None: one the game needs.
pub fn optional(path: &str) -> Option<&'static str> {
    if path.starts_with("t4/video/") {
        return Some("movies");
    }
    path.starts_with("t4/music/").then_some("music")
}
pub const KIND: &str = "t4";
/// NTSC-U entry of arena 0's container (arena v: + 4v; `index::Release::entry` gives this release's).
const ARENA_FILE: u16 = 995;
/// The VS stage select's pictures: 0 the glow, 1-22 the areas' previews, 23-34 the names.
const SELECT_FILE: u16 = 113;
/// The versus arenas: number, name, the select's pictures of their areas (file 113's parts), the area a versus
/// fight takes (PCSX2), and whether Tekken Tag's camera sees it from P2's side (Jungle: from P1's it faces a grey
/// haze card the PS2's camera has behind it).
const ARENAS: [(u16, &str, std::ops::RangeInclusive<usize>, usize, bool); 13] = [
    (0, "Airport", 1..=3, 0, false),
    (1, "Building", 4..=6, 1, false),
    (2, "Mall", 7..=9, 2, false),
    (3, "Jungle", 10..=10, 3, true),
    (4, "Shinjuku", 11..=13, 0, false),
    (5, "Beach", 14..=15, 0, false),
    (6, "Laboratory", 16..=16, 0, false),
    (7, "Parking Area", 17..=17, 3, false),
    (8, "Underground", 18..=18, 0, false),
    (9, "Arena", 19..=19, 0, false),
    (10, "Statue", 20..=21, 0, false),
    (16, "Hon-Maru", 22..=22, 0, false),
    (FINAL, "Final Stage", 0..=0, 0, false),
];
/// ARCADE's last (0x1E7240: against the boss), in no select: no pictures of its own.
const FINAL: u16 = 11;
/// The music streams' rate (t4conv's: the gallery's).
const MUSIC_RATE: u32 = 44100;

/// The parts of a pack (`u32 count`, then `(u32 offset, u32 size)` each).
pub(crate) fn parts(d: &[u8]) -> Option<Vec<&[u8]>> {
    let n = crate::u32le(d, 0)? as usize;
    (n <= 4096).then_some(())?;
    (0..n)
        .map(|k| {
            let (o, s) = (crate::u32le(d, 4 + 8 * k)? as usize, crate::u32le(d, 8 + 8 * k)? as usize);
            d.get(o..o.checked_add(s)?)
        })
        .collect()
}

/// t4conv's code indexes the disc's data directly: a panic in it is this conversion's error, never a crash.
pub(crate) fn guarded<T>(what: &str, f: impl FnOnce() -> T) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .map_err(|_| anyhow!("{what}: the data is not as t4conv reads it"))
}

/// The fight HUD's pictures (fight_ui: entry 1097's 19, drawn whole by 0x1F1628; entry 1098's name plates; entry
/// 1101's TEKKEN FORCE HUD: its bars, frame, lives, digits, SCORE and CHAIN) as `t4/ui/hud_NN.png` / `plate_NN.png` /
/// `force_NN.png`, and `t4/ui/hud.json`: {"atlas": [{"file", "size"} or null], "plates" and "force": the same,
/// "plate_of_roster": a roster index's plate (0x329F30)}.
fn hud(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>) -> Result<()> {
    let rel = a.release;
    let mut entry = |n: u16| -> Result<Vec<u8>> {
        let id = rel.entry(n);
        let mut d = a.read(id)?;
        if crate::container::parse(&d, id).is_some() || crate::container::looks_keyed(&d, id) {
            crate::container::unkey(&mut d, id);
        }
        Ok(d)
    };
    let (atlas, plates, force) = (entry(1097)?, entry(1098)?, entry(1101)?);
    let mut doc = serde_json::Map::new();
    for (name, bank) in [("hud", &atlas), ("plate", &plates), ("force", &force)] {
        let pics = guarded("the HUD's pictures", || crate::fight_ui::pictures(bank))?;
        let mut list = vec![];
        for (k, (w, h, it, img, clut)) in pics.into_iter().enumerate() {
            let Some(mut px) = guarded("a HUD picture", || crate::fight_ui::rgba(w, h, it, &img, &clut))? else {
                list.push(Value::Null);
                continue;
            };
            // (TEKKEN FORCE's pictures: the GS's alpha, 0x80 = opaque)
            if name == "force" {
                px.iter_mut().skip(3).step_by(4).for_each(|a| *a = a.saturating_mul(2));
            }
            let file = format!("t4/ui/{name}_{k:02}.png");
            let mut png = Vec::new();
            let mut enc = png::Encoder::new(&mut png, w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&px)?;
            out(&file, &png)?;
            list.push(json!({"file": file, "size": [w, h]}));
        }
        doc.insert(
            match name {
                "hud" => "atlas",
                "plate" => "plates",
                _ => "force",
            }
            .into(),
            list.into(),
        );
    }
    // (0x24F0C0: plate = 0x329F30[16 * roster], NTSC; the executable's file offset is its address - 0x17F000)
    let table = rel.va(0x329F30).checked_sub(0x17F000);
    let plate =
        |r: usize| table.and_then(|t| crate::u32le(&a.elf, t + 16 * r)).filter(|&p| p < 64).map_or(-1, |p| p as i32);
    doc.insert("plate_of_roster".into(), (0..25).map(plate).collect::<Vec<_>>().into());
    doc.insert("banners".into(), banners(a, &mut *out)?);
    out("t4/ui/hud.json", &serde_json::to_vec(&doc)?)
}

/// The round's banners and announcer (fight_ui.rs, as t4conv's gallery draws them): the glyph font (entry 2: a 4-bit
/// sheet, its palettes in the pictures after it) as `t4/ui/glyph_pNN.png`, the announcer (IOP bank 1 of entry 5) and
/// the global SE lines (entry 3) as `t4/sound/announcer/*.flac`; the document: fight_ui's layout and timeline, the
/// glyph cells, the K.O. table, the roster's short names and name voices, the voices' files.
// serde_json values: a missing key reads null, and layout() is an object to write keys into
#[allow(clippy::indexing_slicing)]
fn banners(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>) -> Result<Value> {
    let rel = a.release;
    let (glyphs, se, announcer) = (a.read(rel.entry(2))?, a.read(rel.entry(3))?, a.read(rel.entry(5))?);
    let png = |w: usize, h: usize, px: &[u8]| -> Result<Vec<u8>> {
        let mut png = Vec::new();
        let mut enc = png::Encoder::new(&mut png, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(px)?;
        Ok(png)
    };
    let pics = guarded("the banners' font", || crate::fight_ui::pictures(&glyphs))?;
    let mut palettes = vec![];
    if let Some((w, h, 4, img, _)) = pics.first().cloned() {
        for (k, p) in pics.iter().skip(2).enumerate() {
            let Some(px) =
                guarded("a palette", || crate::fight_ui::rgba(w, h, 4, &img, &p.4))?.filter(|_| p.4.len() >= 16)
            else {
                continue;
            };
            let file = format!("t4/ui/glyph_p{k:02}.png");
            out(&file, &png(w, h, &px)?)?;
            palettes.push(file);
        }
    }
    let info = crate::fighter_snd::info(&a.elf, rel);
    let flac = |pcm: Vec<i16>, rate: u32| psx::flac(&psx::Pcm { rate, channels: 1, samples: pcm });
    let mut iop = vec![];
    for (r, &(off, size)) in info.iop_records(1).iter().enumerate() {
        let pcm =
            guarded("an announcer's line", || crate::fighter_snd::clip(&announcer, off as usize, Some(size as usize)))?;
        let Some(pcm) = pcm.filter(|p| !p.is_empty()) else {
            iop.push(Value::Null);
            continue;
        };
        let file = format!("t4/sound/announcer/iop_{r:02}.flac");
        out(&file, &flac(pcm, 22043)?)?;
        iop.push(json!(file));
    }
    let mut lines = serde_json::Map::new();
    for id in [0xC6u16, 0xC7, 0xC8, 0xCA, 0xD2, 0xBD, 0xBE, 0xBF, 0xC0, 0xC1, 0xC2, 0xC3, 0xC4, 8, 10, 11, 0xD4, 0xD5] {
        let Some((off, rate, vol)) = info.global_se(id) else { continue };
        let Some(pcm) =
            guarded("an SE", || crate::fighter_snd::clip(&se, off as usize, None))?.filter(|p| !p.is_empty())
        else {
            continue;
        };
        let file = format!("t4/sound/announcer/se_{id:02x}.flac");
        out(&file, &flac(pcm, rate)?)?;
        lines.insert(format!("{id:#x}"), json!({"file": file, "volume": vol}));
    }
    let tables = crate::fight_ui::tables(&a.elf, rel, &[]);
    let mut doc = crate::fight_ui::layout();
    doc["glyphs"] = json!({"palettes": palettes, "cell": [60, 61], "columns": 6,
        "types": {"2": {"adv": 27, "cell_h": 30, "gw": 30, "gh": 30}, "3": {"adv": 52, "cell_h": 60, "gw": 60, "gh": 61}}});
    doc["ko_table"] = tables["ko_table"].clone();
    doc["roster"] = tables["roster"].clone();
    doc["voices"] = json!({"iop": iop, "se": lines, "round_base": 2, "final_round": 12});
    Ok(doc)
}

/// A glb's JSON and its binary chunk.
fn split(glb: &[u8]) -> Option<(Value, Vec<u8>)> {
    let len = crate::u32le(glb, 12)? as usize;
    let doc = serde_json::from_slice(glb.get(20..20 + len)?).ok()?;
    let bin = glb.get(20 + len..).map(|b| b.get(8..).unwrap_or_default().to_vec()).unwrap_or_default();
    Some((doc, bin))
}

/// The glb of `doc` and its binary chunk `bin` (its buffer's length set).
fn join(mut doc: Value, mut bin: Vec<u8>) -> Option<Vec<u8>> {
    bin.resize(bin.len().next_multiple_of(4), 0);
    doc.as_object_mut()?.insert("buffers".into(), json!([{"byteLength": bin.len()}]));
    let mut text = serde_json::to_vec(&doc).ok()?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = Vec::with_capacity(28 + text.len() + bin.len());
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(28 + text.len() + bin.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).ok()?.to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&u32::try_from(bin.len()).ok()?.to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Some(out)
}

/// A float accessor's values (tightly packed, `n` a vertex).
fn floats(doc: &Value, bin: &[u8], acc: &Value, n: usize) -> Option<Vec<f32>> {
    let a = doc.pointer(&format!("/accessors/{}", acc.as_u64()?))?;
    let v = doc.pointer(&format!("/bufferViews/{}", a.get("bufferView")?.as_u64()?))?;
    let at = v.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + a.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let count = a.get("count")?.as_u64()? as usize * n;
    let b = bin.get(at..at.checked_add(count * 4)?)?;
    Some(b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect())
}

/// `bytes` appended to `bin` as a new buffer view of `doc`: its index.
fn view(doc: &mut Value, bin: &mut Vec<u8>, bytes: &[u8]) -> Option<usize> {
    bin.resize(bin.len().next_multiple_of(4), 0);
    let views = doc.get_mut("bufferViews")?.as_array_mut()?;
    views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
    bin.extend_from_slice(bytes);
    Some(views.len() - 1)
}

/// t4conv's crowd model (a picture per part, its texture coordinates past 1 tiling it) as OpenKumite's background
/// characters take one (`kumite_assets::Character`): its pictures in one atlas, each tiled as often as its part's
/// coordinates reach (at most 4 x 4), the coordinates moved into it, drawn `unlit` (TEXCOORD_1's y 1: the GS's decal, as
/// t4conv's gallery draws them) or lit (a fighter).
pub(crate) fn atlased(glb: &[u8], unlit: bool) -> Option<Vec<u8>> {
    let (mut doc, mut bin) = split(glb)?;
    let picture = |doc: &Value, bin: &[u8], mat: u64| -> Option<(u32, u32, Vec<u8>)> {
        let tex = doc.pointer(&format!("/materials/{mat}/pbrMetallicRoughness/baseColorTexture/index"))?.as_u64()?;
        let img = doc.pointer(&format!("/textures/{tex}/source"))?.as_u64()?;
        let v =
            doc.pointer(&format!("/bufferViews/{}", doc.pointer(&format!("/images/{img}/bufferView"))?.as_u64()?))?;
        let at = v.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let png = bin.get(at..at.checked_add(v.get("byteLength")?.as_u64()? as usize)?)?;
        let mut dec = png::Decoder::new(std::io::Cursor::new(png));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut r = dec.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()?];
        let info = r.next_frame(&mut buf).ok()?;
        (info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight).then_some(())?;
        Some((info.width, info.height, buf.get(..info.buffer_size())?.to_vec()))
    };
    // (each part: its uv, its picture tiled, where it goes in the atlas)
    let prims = doc.pointer("/meshes/0/primitives")?.as_array()?.clone();
    let mut parts = vec![];
    let (mut width, mut height) = (1u32, 0u32);
    for p in &prims {
        let n = doc.pointer(&format!("/accessors/{}/count", p.pointer("/attributes/POSITION")?.as_u64()?))?.as_u64()?
            as usize;
        let uv = floats(&doc, &bin, p.pointer("/attributes/TEXCOORD_0")?, 2)?;
        let (w, h, rgba) = p.get("material").and_then(Value::as_u64).and_then(|m| picture(&doc, &bin, m)).unwrap_or((
            1,
            1,
            vec![255; 4],
        ));
        let reach =
            |k: usize| uv.iter().skip(k).step_by(2).fold(1.0f32, |a, b| a.max(*b)).ceil().clamp(1.0, 4.0) as u32;
        let (tx, ty) = (reach(0), reach(1));
        let tiled: Vec<u8> = (0..h * ty)
            .flat_map(|y| (0..w * tx).map(move |x| ((y % h) * w + x % w) as usize * 4))
            .flat_map(|i| rgba.get(i..i + 4).unwrap_or(&[0; 4]).to_vec())
            .collect();
        parts.push((n, uv, w, h, tx, ty, height, tiled));
        width = width.max(w * tx);
        height += h * ty;
    }
    let mut atlas = vec![0u8; (width * height.max(1) * 4) as usize];
    for (_, _, w, h, tx, ty, y0, tiled) in &parts {
        for y in 0..h * ty {
            let row = ((w * tx) * 4) as usize;
            let (src, dst) = ((y * w * tx * 4) as usize, (((y0 + y) * width) * 4) as usize);
            atlas.get_mut(dst..dst + row)?.copy_from_slice(tiled.get(src..src + row)?);
        }
    }
    let png = crate::gltf::png_bytes(width, height.max(1), &atlas);
    let image = view(&mut doc, &mut bin, &png)?;
    for (k, (n, uv, w, h, tx, ty, y0, _)) in parts.iter().enumerate() {
        let moved: Vec<u8> = (uv.as_chunks::<2>().0.iter())
            .flat_map(|&[u, v]| {
                [
                    u.clamp(0.0, *tx as f32) * *w as f32 / width as f32,
                    (*y0 as f32 + v.clamp(0.0, *ty as f32) * *h as f32) / height.max(1) as f32,
                ]
            })
            .flat_map(f32::to_le_bytes)
            .collect();
        let unlit_uv: Vec<u8> = (0..*n).flat_map(|_| [0.0f32, 1.0]).flat_map(f32::to_le_bytes).collect();
        for (name, bytes) in
            [("TEXCOORD_0", moved), ("TEXCOORD_1", unlit_uv)].into_iter().take(if unlit { 2 } else { 1 })
        {
            let v = view(&mut doc, &mut bin, &bytes)?;
            let accs = doc.get_mut("accessors")?.as_array_mut()?;
            accs.push(json!({"bufferView": v, "componentType": 5126, "count": n, "type": "VEC2"}));
            let a = accs.len() - 1;
            doc.pointer_mut(&format!("/meshes/0/primitives/{k}/attributes"))?
                .as_object_mut()?
                .insert(name.into(), json!(a));
        }
        doc.pointer_mut(&format!("/meshes/0/primitives/{k}"))?.as_object_mut()?.insert("material".into(), json!(0));
    }
    let mut texture = json!({"source": 0});
    if let Some(s) = doc.pointer("/textures/0/sampler") {
        texture.as_object_mut()?.insert("sampler".into(), s.clone());
    }
    let d = doc.as_object_mut()?;
    d.insert("images".into(), json!([{"bufferView": image, "mimeType": "image/png"}]));
    d.insert("textures".into(), json!([texture]));
    d.insert("materials".into(), json!([{"name": "crowd", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.0}, "alphaMode": "MASK", "doubleSided": true}]));
    join(doc, bin)
}

/// A stage's people (t4conv's `export_crowd`: each spectator's model, its start chains, where it stands, its motion
/// sets) for Tekken Tag's arena `stage` (OpenKumite's id): `stages/stage_SSS_pK.glb` each model, `stages/stage_SSS_motions_K.glb`
/// each set (its clips `stage_SSS_mM`, M = set x 1000 + the set's motion), and the arena's `people` as Tekken Tag's
/// stages.json has them (kumite_game::crowd): a step a motion of its chain, the last going back to where the chain loops.
/// `spots`, of those who have them: where each stands by the fight's start area (null: where it stood), `at` area `start`'s.
/// shortcut: each plays one of its start chains (object k the chain k mod their count; the PS2 picks one at random each
/// time) and no cheer or flinch; upgrade: the walker picking among them
fn people(
    doc: &Value,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    stage: u16,
    start: usize,
    place: &Place,
    out: &mut dyn FnMut(&str, &[u8]) -> Result<()>,
) -> Result<Value> {
    let file =
        |f: Option<&Value>| f.and_then(Value::as_str).and_then(|f| f.rsplit('/').next()).and_then(|f| files.get(f));
    for (k, f) in doc.get("models").and_then(Value::as_object).into_iter().flatten() {
        if let Some(glb) = file(Some(f)).and_then(|g| atlased(g, true)) {
            out(&format!("assets/stages/stage_{stage:03}_p{k}.glb"), &glb)?;
        }
    }
    for (k, c) in doc.get("clips").and_then(Value::as_object).into_iter().flatten() {
        let set: u64 = k.parse().unwrap_or(0);
        let Some((mut d, bin)) = file(c.get("file")).and_then(|g| split(g)) else { continue };
        for a in
            d.get_mut("animations").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut)
        {
            let m: u64 = a
                .get("name")
                .and_then(Value::as_str)
                .and_then(|n| n.strip_prefix('m'))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            a.insert("name".into(), json!(format!("stage_{stage:03}_m{}", set * 1000 + m)));
        }
        if let Some(glb) = join(d, bin) {
            out(&format!("assets/stages/stage_{stage:03}_motions_{set}.glb"), &glb)?;
        }
    }
    let list = doc.get("crowd").and_then(Value::as_array).into_iter().flatten().enumerate().filter_map(|(k, o)| {
        let num = |path: &str| o.pointer(path).and_then(Value::as_f64);
        let set = o.get("set")?.as_u64()?;
        let chains = o.get("chains")?.as_array().filter(|c| !c.is_empty())?;
        let chain = chains.get(k % chains.len())?;
        let motions: Vec<u64> = chain.get("motions")?.as_array()?.iter().filter_map(Value::as_u64).map(|m| set * 1000 + m).collect();
        let last = motions.len().checked_sub(1)?;
        let back = last - (chain.get("loop").and_then(Value::as_u64).unwrap_or(last as u64) as usize).min(last);
        let script: Vec<Value> = (motions.iter().enumerate())
            .map(|(i, m)| json!({"motions": [m], "model": 0, "repeat": if i == last { -1 } else { 0 }, "back": if i == last { back } else { 0 }, "wait": -1, "start": -1, "frames": -1}))
            .collect();
        let p = [0, 1, 2].map(|i| num(&format!("/position/{i}")).unwrap_or(0.0) as f32);
        let yaw = 2.0 * num("/rotation/1").unwrap_or(0.0).atan2(num("/rotation/3").unwrap_or(1.0)) as f32 + place.sin.atan2(place.cos);
        let (mut at, mut heading) = (place.point(p), yaw.to_degrees());
        // (one with a spot by each start area faces the fight, 0x1A84E0: here the start's, whose middle is the origin)
        let spots: Vec<Option<[f32; 3]>> = (o.get("spots").and_then(Value::as_array).into_iter().flatten())
            .map(|s| serde_json::from_value(s.clone()).ok().map(|s| place.point(s)))
            .collect();
        if let Some(Some(s)) = spots.get(start) {
            (at, heading) = (*s, (-s[0]).atan2(-s[2]).to_degrees());
        }
        let mut person = json!({"model": o.get("model")?, "motions": motions, "script": script, "at": at, "heading": heading,
            "wait": [0, 0], "start": [0, chain.get("random_start").and_then(Value::as_u64).unwrap_or(0)]});
        if !spots.is_empty() {
            person.as_object_mut()?.insert("spots".into(), json!(spots));
        }
        // (the motions it gives way to a fighter with, 0x254AE0)
        if let Some(d) = o.get("dodge").filter(|d| d.is_object()) {
            let own = |k: &str| -> Vec<u64> {
                d.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|m| set * 1000 + m).collect()
            };
            person.as_object_mut()?.insert("dodge".into(), json!({"back": own("back"), "away": own("away"), "hold": d.get("hold")}));
        }
        Some(person)
    });
    Ok(Value::Array(list.collect()))
}

/// The glb with its scene's nodes under a root node of matrix `m` (column-major) and `extras` added to its scene's.
pub(crate) fn placed(glb: &[u8], m: [f32; 16], extras: &serde_json::Map<String, Value>) -> Option<Vec<u8>> {
    let len = crate::u32le(glb, 12)? as usize;
    let mut doc: Value = serde_json::from_slice(glb.get(20..20 + len)?).ok()?;
    let scene = doc.get_mut("scenes")?.get_mut(0)?.as_object_mut()?;
    let kids = scene.insert("nodes".into(), json!([]))?;
    let ex = scene.entry("extras").or_insert(json!({})).as_object_mut()?;
    ex.extend(extras.clone());
    let nodes = doc.get_mut("nodes")?.as_array_mut()?;
    nodes.push(json!({"name": "t4_place", "matrix": m, "children": kids}));
    let root = nodes.len() - 1;
    *doc.get_mut("scenes")?.get_mut(0)?.get_mut("nodes")? = json!([root]);
    let mut text = serde_json::to_vec(&doc).ok()?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let bin = glb.get(20 + len..)?;
    let mut out = Vec::with_capacity(20 + text.len() + bin.len());
    out.extend_from_slice(glb.get(..8)?);
    out.extend_from_slice(&u32::try_from(20 + text.len() + bin.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).ok()?.to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(bin);
    Some(out)
}

/// An arena's breakable objects (`t4_breaks`, breaks.rs): each record's id, its object's id and lock, place (`place_mm`), script keys and quads
/// (indices in `t4_quads`, and in `t4_walls` those `standing`), the nodes that start hidden (+0x60 & 0x800 of those the
/// scripts and debris name), the debris models and kinds; None without records or hidden nodes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn t4_breaks(
    name: &str,
    body: &[u8],
    secs: &[container::Section],
    elf: &[u8],
    rel: index::Release,
    v: usize,
    place_mm: &Place,
    place_m: &Place,
    standing: &[usize],
    main: Option<&Value>,
    posts: &[[f32; 2]],
) -> Result<Option<Value>> {
    let sec = |n: usize| {
        secs.get(n).and_then(|s| body.get(s.offset as usize..(s.offset as usize).checked_add(s.size as usize)?))
    };
    let brk = sec(9).map(|mho| crate::breaks::breaks(body, secs, mho)).unwrap_or_default();
    let named = crate::breaks::named(body, secs);
    let nodes = sec(8).map(|s| guarded(name, || crate::stage::nodes(s))).transpose()?.unwrap_or_default();
    let hidden: Vec<u16> = (nodes.iter())
        .filter(|n| n.flags & 0x800 != 0 && named.contains(&n.id))
        .map(|n| n.id)
        .collect::<std::collections::BTreeSet<u16>>()
        .into_iter()
        .collect();
    if brk.is_empty() && hidden.is_empty() {
        return Ok(None);
    }
    // (each one's walk-grid cells it alone blocks, within 3 m of it: those the grid made without its quads frees;
    // [column, row] of `walls`)
    let all = sec(9).map(walls::quads).unwrap_or_default();
    let records: Vec<Value> = (brk.iter())
        .map(|b| {
            let walls: Vec<usize> = b.quads.iter().filter_map(|q| standing.iter().position(|s| s == q)).collect();
            let at = place_m.point(b.place.map(|v| v / 1000.0));
            let rest: Vec<[[f32; 3]; 4]> = (all.iter().enumerate()).filter(|(k, _)| !b.quads.contains(k)).map(|q| *q.1).collect();
            let cells = match (main, walls::grid(&rest, place_mm.base[1], place_mm, posts)) {
                (Some(g), Some(without)) => walls::freed(g, &without, [at[0], at[2]], 3.0),
                _ => vec![],
            };
            json!({"id": b.id, "object": b.object, "locked": b.locked, "at": place_mm.point(b.place), "z": place_m.dir(b.z), "keys": b.keys, "quads": b.quads, "walls": walls, "cells": cells})
        })
        .collect();
    // (the debris models the scripts' effects 100 and over throw out: each one's id and nodes (id, place less
    // the model's origin and turn, arena space mm), the stage's kinds and the arena's placing: base mm, cos, sin)
    let debris: Vec<Value> = (crate::breaks::debris(body, secs).into_iter())
        .map(|d| {
            let nodes: Vec<Value> = (d.nodes.iter())
                .filter_map(|&id| nodes.iter().find(|n| n.id == id))
                .map(|n| {
                    let at = [n.t[0] - d.origin[0], n.t[1] - d.origin[1], n.t[2] - d.origin[2]];
                    json!([n.id, at, n.r.concat(), n.t])
                })
                .collect();
            json!({"id": d.id, "nodes": nodes})
        })
        .collect();
    let kinds: Vec<Value> = (0..30).map(|k| crate::breaks::kind(elf, rel, v, k).unwrap_or(Value::Null)).collect();
    let place = [place_mm.base[0], place_mm.base[1], place_mm.base[2], place_mm.cos, place_mm.sin];
    Ok(Some(json!({"records": records, "hidden": hidden, "debris": debris, "kinds": kinds, "place": place})))
}

/// The fighters' light at `at` (metres, arena space) as the game blends it each frame at a fighter's hips (0x207b80):
/// the ambient and each light index 1..3 over the stage's records by normalised 1/distance weights. Directions turned
/// by `place`. shortcut: once, at the start's midpoint (the game: per fighter, every frame); upgrade: the engine
/// blends the records itself.
pub(crate) fn fighter_light(doc: &Value, at: [f32; 3], place: &Place) -> Value {
    let pos =
        |v: &Value| [0, 1, 2].map(|k| v.pointer(&format!("/pos/{k}")).and_then(Value::as_f64).unwrap_or(0.0) as f32);
    let vec3 =
        |v: Option<&Value>| [0, 1, 2].map(|k| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32);
    let blend = |recs: Vec<&Value>, key: &str| -> Option<[f32; 3]> {
        let w: Vec<f32> = recs
            .iter()
            .map(|r| 1.0 / pos(r).iter().zip(&at).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt().max(0.01))
            .collect();
        let sum: f32 = w.iter().sum();
        (sum > 0.0).then(|| {
            recs.iter().zip(&w).fold([0.0; 3], |a, (r, w)| {
                let v = vec3(r.get(key));
                [a[0] + v[0] * w / sum, a[1] + v[1] * w / sum, a[2] + v[2] * w / sum]
            })
        })
    };
    let list = |k: &str| doc[k].as_array().map(|a| a.iter().collect::<Vec<_>>()).unwrap_or_default();
    let ambient = blend(list("ambient"), "rgb").unwrap_or([32.0; 3]);
    let lights: Vec<Value> = (1..=3)
        .filter_map(|i| {
            let recs: Vec<&Value> = list("lights").into_iter().filter(|l| l["index"].as_u64() == Some(i)).collect();
            let (dir, rgb) = (blend(recs.clone(), "dir")?, blend(recs, "rgb")?);
            let n = dir.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            Some(json!({"dir": place.dir(dir.map(|v| v / n)), "rgb": rgb}))
        })
        .collect();
    json!({"ambient": ambient, "lights": lights, "shadow_dir": doc["shadow_dir"].as_array().map(|d| place.dir([0, 1, 2].map(|k| d.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32))), "shadow_alpha": doc["shadow_alpha"]})
}

/// The crowd's light (LIGHT's group 3), its directions turned by `place`; None where an arena has none.
fn crowd_light(doc: &Value, place: &Place) -> Option<Value> {
    let lights: Vec<Value> = (doc.pointer("/crowd/lights")?.as_array()?.iter())
        .map(|l| {
            let dir =
                ["/dir/0", "/dir/1", "/dir/2"].map(|k| l.pointer(k).and_then(Value::as_f64).unwrap_or(0.0) as f32);
            json!({"dir": place.dir(dir), "rgb": l.get("rgb")})
        })
        .collect();
    Some(json!({"ambient": doc.pointer("/crowd/ambient")?, "lights": lights}))
}

pub fn convert(ctx: &Ctx, src: &dyn DiscFile, skip: &[&str]) -> Result<Value> {
    let out = ctx.out;
    let mut a = Archive::open(src)?;
    let rel = a.release;
    out.remove_all("")?;
    let (names, snd) = (index::stage_names(&a.elf), stage_snd::info(&a.elf, rel));
    let songs = guarded("the song tables", || bgm::songs(&a.elf, &names, rel))?;
    let select = a.read(rel.entry(SELECT_FILE))?;
    let select = parts(&select).context("the stage select's file is not a pack")?;
    let picture = |k: usize| -> Result<Vec<u8>> {
        let p = tim2::scan(select.get(k).with_context(|| format!("the stage select has no part {k}"))?);
        let p = p.into_iter().next().with_context(|| format!("the stage select's part {k}: no picture"))?;
        Ok(crate::gltf::png_bytes(p.width, p.height, &p.rgba))
    };
    // (the stage panel's own: 0 its glow, 35-37 the area letters, 38 the left / right arrow, 39 the up / down one)
    for k in [0, 35, 36, 37, 38, 39] {
        out.write(&format!("assets/pictures/t4/select_panel_{k:02}.png"), &picture(k)?)?;
    }
    let mut stages = vec![];
    // (each song an arena's file holds, for the front end's songs that are one of them)
    let mut sung: std::collections::BTreeMap<usize, Value> = Default::default();
    for (k, (v, name, pictures, start, flip)) in ARENAS.iter().enumerate() {
        let id = rel.entry(ARENA_FILE + 4 * v);
        let body = a.read(id)?;
        // (parse reads the keyed header: key a copy again)
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).with_context(|| format!("file {id}: not an arena"))?;
        drop(keyed);
        let sec = |n: usize| {
            secs.get(n).and_then(|s| body.get(s.offset as usize..(s.offset as usize).checked_add(s.size as usize)?))
        };
        let (moves, banks) = (a.read(id - 2)?, a.read(id - 1)?);
        let game_name = names.get(*v as usize).cloned();
        let (glb, _, mut camera) = guarded(name, || {
            arena::export(
                &body,
                &secs,
                8,
                game_name.as_deref(),
                Some((&moves, &banks, *v as usize)),
                &format!("stage_{id:04}_08"),
            )
        })?
        .with_context(|| format!("file {id}: no arena model"))?;
        // (an arena without records: the game's own spots, a metre either side of its middle)
        if camera.areas.is_empty() {
            camera.areas.push([[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        }
        let pair =
            camera.areas.get(*start).or(camera.areas.first()).with_context(|| format!("file {id}: no start place"))?;
        let pair = if *flip { [pair[1], pair[0]] } else { *pair };
        // (metres: the midpoint on the floor, P1 -> P2 along +x)
        let base = [(pair[0][0] + pair[1][0]) / 2.0, pair[0][1], (pair[0][2] + pair[1][2]) / 2.0];
        let (dx, dz) = (pair[1][0] - pair[0][0], pair[1][2] - pair[0][2]);
        let len = (dx * dx + dz * dz).sqrt();
        ensure!(len > 0.1, "file {id}: its start's fighters stand together");
        let (cos, sin) = (dx / len, dz / len);
        let place_m = Place { base, cos, sin };
        let place_mm = Place { base: base.map(|b| b * 1000.0), cos, sin };
        let t = place_m.dir(base.map(|b| -b));
        let m = [cos, 0.0, -sin, 0.0, 0.0, 1.0, 0.0, 0.0, sin, 0.0, cos, 0.0, t[0], t[1], t[2], 1.0];
        let mut extras = serde_json::Map::new();
        extras.insert("t4".into(), json!(v));
        // its people: t4conv's crowd as Tekken Tag's background characters (its files kept in memory first)
        let mut crowd = std::collections::BTreeMap::new();
        let doc = guarded(name, || {
            stage_obj::export_crowd(
                &body,
                &secs,
                &moves,
                &banks,
                &mut |f, b| {
                    crowd.insert(f.to_string(), b);
                    Ok(())
                },
                "crowd",
            )
        })??;
        let people =
            doc.map(|doc| people(&doc, &crowd, 200 + v, *start, &place_m, &mut |f, b| out.write(f, b))).transpose()?;
        // (where they stand, m: the walls keep the fighters out of the crowd)
        let posts: Vec<[f32; 2]> = (people.iter().flat_map(|p| p.as_array().into_iter().flatten()))
            .filter_map(|p| Some([p.pointer("/at/0")?.as_f64()? as f32, p.pointer("/at/2")?.as_f64()? as f32]))
            .collect();
        let quads = sec(9).map(walls::quads).unwrap_or_default();
        if let Some(grid) = walls::grid(&quads, place_mm.base[1], &place_mm, &posts) {
            extras.insert("walls".into(), grid);
            // (the PS2's camera goes past the walls, its eye never lifted over the fight: free floor all round for it)
            extras.insert(
                "camera_walls".into(),
                json!({"origin": [-150, -150], "cell": 5, "size": [60, 60], "rows": vec!["0".repeat(16); 60]}),
            );
        }
        // Tekken 4's own collision for the fight (OpenKumite's phase 3), Tekken Tag's place, m: the floor's polygons
        // (`t4_floor`: flags, normal, corners) and the walls standing at the fighters' height (`t4_walls`: each quad's
        // foot as a segment x, z to x, z, its normal x, z)
        let floor: Vec<Value> = (sec(10).map(walls::floors).unwrap_or_default().into_iter())
            .map(|(fl, n, c)| {
                let c: Vec<[f32; 3]> = c.into_iter().map(|p| place_mm.point(p).map(|v| v / 1000.0)).collect();
                json!({"f": fl, "n": place_m.dir(n), "v": c})
            })
            .collect();
        if !floor.is_empty() {
            extras.insert("t4_floor".into(), json!(floor));
        }
        let y = place_mm.base[1];
        // (the quads standing at the fighters' height: `t4_walls`' segments)
        let standing: Vec<usize> = (quads.iter().enumerate())
            .filter(|(_, q)| {
                let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
                lo < y + 2000.0 && hi > y
            })
            .map(|(k, _)| k)
            .collect();
        let faces = sec(9).map(walls::faces).unwrap_or_default();
        let segments: Vec<Value> = (standing.iter().filter_map(|&k| Some((quads.get(k)?, faces.get(k)?))))
            .map(|(q, (_, n))| {
                // (the quad's two lowest corners)
                let mut c = q.map(|p| place_mm.point(p).map(|v| v / 1000.0));
                c.sort_by(|a, b| a[1].total_cmp(&b[1]));
                let ([ax, _, az], [bx, _, bz], [nx, _, nz]) = (c[0], c[1], place_m.dir(*n));
                json!([ax, az, bx, bz, nx, nz])
            })
            .collect();
        if !segments.is_empty() {
            extras.insert("t4_walls".into(), json!(segments));
        }
        // ... and every wall quad whole for Tekken 4's own rules (`t4_quads`, Tekken Tag's place, mm: the corners x, y, z
        // in order, then the outward normal x, y, z)
        let quads: Vec<Value> = (sec(9).map(walls::faces).unwrap_or_default().into_iter())
            .map(|(q, n)| json!(q.iter().flat_map(|&p| place_mm.point(p)).chain(place_m.dir(n)).collect::<Vec<f32>>()))
            .collect();
        if !quads.is_empty() {
            extras.insert("t4_quads".into(), json!(quads));
        }
        // its breakable objects (`t4_breaks`, breaks.rs; none without records: Jungle's and Beach's hidden debris nodes
        // are their sliding tiles, drawn by their own rules)
        let main = extras.get("walls").cloned();
        if let Some(b) = t4_breaks(
            name,
            &body,
            &secs,
            &a.elf,
            rel,
            *v as usize,
            &place_mm,
            &place_m,
            &standing,
            main.as_ref(),
            &posts,
        )?
        .filter(|b| b["records"].as_array().is_some_and(|r| !r.is_empty()))
        {
            extras.insert("t4_breaks".into(), b);
        }
        let doc = sec(2).and_then(|s| {
            stage_light::decode(
                s,
                stage_light::darkness(&a.elf, *v as usize, rel),
                stage_light::water_fade(&a.elf, *v as usize, rel),
            )
        });
        let light = doc.as_ref().map(|doc| fighter_light(doc, base, &place_m));
        if let Some(l) = &light {
            extras.insert("fighter_light".into(), l.clone());
        }
        if let Some(f) = stage_light::fog(&a.elf, *v as usize, rel) {
            extras.insert("ps2_fog".into(), f);
        }
        if let Some(m) = (a.release == index::Release::Pal).then(|| crate::effects::mist(&a.elf, *v)).flatten() {
            extras.insert("ps2_mist".into(), m);
        }
        let glb = placed(&glb, m, &extras).with_context(|| format!("file {id}: t4conv's glb"))?;
        let file = format!("t4/stage_{v:02}.glb");
        out.write(&format!("assets/{file}"), &glb)?;
        // ambient sounds: the stage's bank (the file 3 before its container), placed by its POS lists
        let points: Vec<stage_obj::Record> =
            sec(6).map(|s| stage_obj::pos_lists(s).into_iter().flatten().collect()).unwrap_or_default();
        let bank = a.read(id - 3).unwrap_or_default();
        let mut save = |f: &str, pcm: Vec<i16>, rate: u32| -> Result<String> {
            let file = format!("t4/sound/{f}.flac");
            out.write(&format!("assets/{file}"), &psx::flac(&psx::Pcm { rate, channels: 1, samples: pcm })?)?;
            Ok(file)
        };
        let mut sound = guarded(name, || {
            stage_snd::export(&snd, *v as usize, &bank, &points, &mut save, &format!("stage_{v:02}"))
        })??;
        for s in sound.get_mut("sounds").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(p) = s.pointer_mut("/role/position") {
                let at = [0, 1, 2].map(|k| p.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32);
                *p = json!(place_m.point(at));
            }
        }
        let mut files = vec![];
        for (area, p) in pictures.clone().enumerate().filter(|_| *v != FINAL) {
            let f = format!("pictures/t4/select_{v:02}_{area}.png");
            out.write(&format!("assets/{f}"), &picture(p)?)?;
            files.push(f);
        }
        let name_picture = (*v != FINAL).then(|| format!("pictures/t4/name_{v:02}.png"));
        if let Some(f) = &name_picture {
            out.write(&format!("assets/{f}"), &picture(23 + k)?)?;
        }
        let entry = json!({"id": v, "name": name, "file": file, "name_picture": name_picture, "pictures": files,
            "starts": camera.areas.len(), "start": start, "sounds": sound.get_mut("sounds").map(Value::take)});
        let mut entry = entry.as_object().cloned().unwrap_or_default();
        if *v == FINAL {
            entry.insert("select".into(), json!(false));
        }
        // every fight area's start spots (POS records, 0x1A7760: P1 +0x30, P2 +0x90), Tekken Tag's place, mm: P1 x, z,
        // P2 x, z
        let spot = |p: [f32; 3]| place_mm.point(p.map(|v| v * 1000.0));
        let areas: Vec<[f32; 4]> =
            camera.areas.iter().map(|[a, b]| (spot(*a), spot(*b))).map(|(a, b)| [a[0], a[2], b[0], b[2]]).collect();
        entry.insert("areas".into(), json!(areas));
        // its fly-through (section 12, flyby.rs): the records screen's background, its keys in Tekken Tag's place
        if let Some(mut fb) = sec(12).and_then(crate::flyby::decode) {
            for k in fb.get_mut("keys").and_then(Value::as_array_mut).into_iter().flatten() {
                let [ex, ey, ez, tx, ty, tz, roll, fov]: [f32; 8] =
                    std::array::from_fn(|i| k.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32);
                let ([ex, ey, ez], [tx, ty, tz]) = (place_m.point([ex, ey, ez]), place_m.point([tx, ty, tz]));
                *k = json!([ex, ey, ez, tx, ty, tz, roll, fov]);
            }
            let f = format!("t4/flyby_{v:02}.json");
            out.write(&format!("assets/{f}"), &serde_json::to_vec(&fb)?)?;
            entry.insert("flyby".into(), json!(f));
        }
        if let Some(p) = people {
            entry.insert("people".into(), p);
            if let Some(l) = doc.as_ref().and_then(|doc| crowd_light(doc, &place_m)) {
                entry.insert("crowd_light".into(), l);
            }
        }
        // its song: the stage table's, STATUE's the first of its random pool (the others: `front`'s statue_N)
        let song = match sound.pointer("/music/song").and_then(Value::as_u64) {
            Some(s) => Some(s as usize),
            None => sound.pointer("/music/random_pool/0").and_then(Value::as_u64).map(|s| s as usize),
        };
        if let Some(so) = song.and_then(|s| songs.iter().find(|x| x.index == s)).filter(|_| !skip.contains(&"music")) {
            let d = a.read(so.entry)?;
            let data = so.data(&d, false);
            let pcm = adpcm::decode(&data, adpcm::Layout { channels: 2, interleave: 0x200 });
            if let [l, r] = &pcm[..] {
                let samples: Vec<i16> = l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect();
                let f = format!("t4/music/stage_{v:02}.flac");
                out.write(&format!("assets/{f}"), &psx::flac(&psx::Pcm { rate: MUSIC_RATE, channels: 2, samples })?)?;
                let loop_start = json!(so.loop_start_samples().map(|n| n as f64 / MUSIC_RATE as f64));
                sung.insert(so.index, json!({"file": f, "loop_start": loop_start}));
                entry.insert("music".into(), json!(f));
                entry.insert("seconds".into(), json!((l.len() as f64 / MUSIC_RATE as f64 * 10.0).round() / 10.0));
                entry.insert("loop_start".into(), loop_start);
                // (what a K.O. does to it: `bgm`)
                let seconds = |n: usize| n as f64 / MUSIC_RATE as f64;
                entry.insert("parts".into(), json!(so.starts().into_iter().map(seconds).collect::<Vec<_>>()));
                entry.insert("rounds".into(), json!(so.rounds));
                let end = adpcm::decode(&so.ending_data(&d), adpcm::Layout { channels: 2, interleave: 0x200 });
                if let ([l, r], true) = (&end[..], so.ending.is_some()) {
                    let samples: Vec<i16> = l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect();
                    let f = format!("t4/music/stage_{v:02}_ko.flac");
                    out.write(
                        &format!("assets/{f}"),
                        &psx::flac(&psx::Pcm { rate: MUSIC_RATE, channels: 2, samples })?,
                    )?;
                    entry.insert("ending".into(), json!({"file": f, "seconds": seconds(l.len())}));
                }
            }
        }
        ctx.log(&format!(
            "[t4] arena {v} {name}: {} wall quads, {} sounds, song {song:?}",
            quads.len(),
            entry.get("sounds").and_then(Value::as_array).map_or(0, Vec::len)
        ));
        stages.push(Value::Object(entry));
    }
    out.write("assets/t4/walls.glb", &walls(&mut a)?)?;
    let fighters = crate::fighters::export(&mut a, &mut |f, b| out.write(&format!("assets/{f}"), b), &|m| ctx.log(m))?;
    let force = crate::force::export(&mut a, &mut |f, b| out.write(&format!("assets/{f}"), b), &|m| ctx.log(m))?;
    hud(&mut a, &mut |f, b| out.write(&format!("assets/{f}"), b))?;
    crate::effects::export(&mut a, &mut |f, b| out.write(&format!("assets/{f}"), b))?;
    if rel == index::Release::Pal {
        front(&mut a, &songs, &snd.music, &sung, skip, &mut |f, b| out.write(&format!("assets/{f}"), b))?;
        let cpu = crate::cpu::export(&a.elf).ok_or_else(|| anyhow!("the CPU's tables are out of the executable"))?;
        out.write("assets/t4/cpu.json", &serde_json::to_vec(&cpu)?)?;
        let bank = a.read(crate::cpu::CAMERA_BANK)?;
        let cameras = crate::cpu::cameras(&a.elf, &bank)
            .ok_or_else(|| anyhow!("the event cameras' table is out of the executable"))?;
        out.write("assets/t4/camera.json", &serde_json::to_vec(&cameras)?)?;
        crate::story_pack::export(&mut a, if skip.contains(&"music") { &[] } else { &songs }, &mut |f, b| {
            out.write(&format!("assets/{f}"), b)
        })?;
    }
    if !skip.contains(&"movies") {
        movies(&mut a, &mut |f, b| out.write(&format!("assets/{f}"), b), &|m| ctx.log(m))?;
    }
    let disc = if rel == index::Release::Pal { "SCES-50878" } else { "SLUS-20328" };
    let manifest = json!({"pack": KIND, "format": FORMAT, "source": {"image": src.name(), "disc": disc, "release": format!("{rel:?}")}, "stages": stages, "fighters": fighters, "force": force, "skipped": skip});
    out.write("manifest.json", &serde_json::to_vec_pretty(&manifest)?)?;
    Ok(manifest)
}

/// The front end's 2DL screens (menu.rs: the sprite engine 0x236018's layouts, their TIM2 pictures in order) by name
/// and PAL file (English): the shared frame (NTSC 18), MODE SELECT (NTSC 1110), the VS BATTLE select (its stage picker
/// in the same layout), the ARCADE / TIME ATTACK select (with their RESULTS) and the PRACTICE select (Europe's 21
/// screens are files 1389-1409, each its title's picture first: STORY BATTLE 1391 ... MEMORY CARD 1408).
/// shortcut: Europe's files only (the NTSC select layouts are not located); upgrade with SLUS-203.28's.
const FRONT_SCREENS: [(&str, u16); 19] = [
    ("frame", 59),
    ("mode_select", 1399),
    ("vs_select", 1393),
    ("arcade_select", 1392),
    ("practice_select", 1396),
    // (TEAM BATTLE's select and RESULTS, SURVIVAL's select and RESULTS: 0x26CD40 draws the latter's nodes 3005-4045, the
    // page 448 below the select's; TRAINING's menu)
    ("team_select", 1394),
    ("survival_select", 1395),
    ("training", 1397),
    ("freestyle", 1401),
    // (PRACTICE's fight HUD: the DAMAGE line and the rest of the layout 0x24E120 draws, gp-0x5084)
    ("practice_hud", 1389),
    // (THEATER, NTSC 1113: its 81 pictures, the title's an 8 x 8 first)
    ("theater", 1402),
    // (the fight's pause: PAUSE, its rows CANCEL .. RETURN TO MODE SELECT, the CONTROLLER SETUP page 448 below)
    ("pause", 1400),
    // (the records: CHARACTER USAGE, GREATEST SURVIVORS, TIME ATTACK, TRAINING, TEKKEN FORCE pages, the big letters)
    ("records", 1409),
    // (OPTIONS and its pages: GAME OPTIONS, SOUND OPTIONS, CONTROLLER SETUP, ADJUST DISPLAY, MEMORY CARD (PS2))
    ("options", 1403),
    ("game_options", 1404),
    ("sound_options", 1405),
    ("controller", 1406),
    ("display", 1407),
    ("memory_card", 1408),
];

/// The front end (`t4/front/front.json`): each of [`FRONT_SCREENS`] as `t4/front/NAME.json` (menu.rs's nodes and the
/// pictures `t4/front/NAME_KK.png`); the help font 6 (menu.rs, PAL tables 0x2BDE00 / 0x2CF938 / 0x3109D0 / 0x30DE30) as
/// `t4/front/font6.png`, the 24-pixel font 7 (0x2BDE30 / 0x2CFB38) as `font7.png`, THEATER's serif font 8 (0x2BDE60 / 0x2CFD38) as `font8.png`, its icons (file 7) `t4/front/icon_K.png`, the help texts (file 8, Latin-1, 0x05 ends one), the
/// title's pictures (file 1388) `t4/front/title_KK.png`, in their own colours `demo_KK.png`;
/// the VS screen (vs_screen.rs: file 532 = NTSC 243, the portraits and the glow file 247 = NTSC 244-271) with the
/// roster's portrait 0x329F30[16 r + 8] and glow tints 0x32A0C0, TEKKEN FORCE's stage cards `force_card_K.png`; the
/// select songs (bgm.rs: SELECT 1P / 2P) as `t4/music/select_*.flac`, TEKKEN FORCE's ending's (STAFF ROLL, 0x263E38's
/// song 0x12) as `t4/music/staff_roll.flac`, CONTINUE? and GAME OVER (0x1E05A8's song 0x10, 0x1E0460's 0x11), TEKKEN
/// FORCE's stages' (`force_K`: the stage table 0x31ABF0's 12 + K, 0x19A4D0) and its last boss's (`force_boss`: ARENA,
/// 0x261510's 0x223838(0xC)), THEATER's cells (`theater_cells`) and MUSIC list (`theater_songs`, `song_NN` those no other has); a song an arena's file holds (`sung`) is that file.
fn front(
    a: &mut Archive,
    songs: &[bgm::Song],
    stage_songs: &[i32],
    sung: &std::collections::BTreeMap<usize, Value>,
    skip: &[&str],
    out: &mut dyn FnMut(&str, &[u8]) -> Result<()>,
) -> Result<()> {
    let png = |p: &tim2::Picture| crate::gltf::png_bytes(p.width, p.height, &p.rgba);
    let mut doc = serde_json::Map::new();
    for (name, id) in FRONT_SCREENS {
        let d = a.read(id)?;
        let mut l = guarded("a 2DL layout", || crate::menu::layout(&d))?
            .with_context(|| format!("file {id}: no 2DL layout"))?;
        let mut files = vec![];
        for (k, p) in tim2::scan(&d).iter().enumerate() {
            let f = format!("t4/front/{name}_{k:02}.png");
            out(&f, &png(p))?;
            files.push(json!({"file": f, "size": [p.width, p.height]}));
        }
        l.as_object_mut().map(|o| o.insert("pictures".into(), files.into()));
        let f = format!("t4/front/{name}.json");
        out(&f, &serde_json::to_vec(&l)?)?;
        doc.insert(name.into(), f.into());
    }
    if let Some((w, h, rgba, mut meta)) =
        guarded("font 6", || crate::menu::font6_at(&a.elf, [0x2BDE00, 0x2CF938, 0x3109D0, 0x30DE30]))?
    {
        out("t4/front/font6.png", &crate::gltf::png_bytes(w, h, &rgba))?;
        meta.as_object_mut().map(|o| o.insert("image".into(), "t4/front/font6.png".into()));
        let icons = tim2::scan(&a.read(7)?);
        let mut files = vec![];
        for (k, p) in icons.iter().enumerate() {
            let f = format!("t4/front/icon_{k}.png");
            out(&f, &png(p))?;
            files.push(json!({"file": f, "size": [p.width, p.height]}));
        }
        meta.as_object_mut().map(|o| o.insert("icons".into(), files.into()));
        doc.insert("font".into(), meta);
    }
    if let Some((w, h, rgba, mut meta)) = guarded("font 7", || crate::menu::font7_at(&a.elf, [0x2BDE30, 0x2CFB38]))? {
        out("t4/front/font7.png", &crate::gltf::png_bytes(w, h, &rgba))?;
        meta.as_object_mut().map(|o| o.insert("image".into(), "t4/front/font7.png".into()));
        doc.insert("font7".into(), meta);
    }
    if let Some((w, h, rgba, mut meta)) =
        guarded("font 8", || crate::menu::font6_at(&a.elf, [0x2BDE60, 0x2CFD38, 0x3109D0, 0x30DE30]))?
    {
        out("t4/front/font8.png", &crate::gltf::png_bytes(w, h, &rgba))?;
        meta.as_object_mut().map(|o| o.insert("image".into(), "t4/front/font8.png".into()));
        doc.insert("font8".into(), meta);
    }
    doc.insert(
        "messages".into(),
        guarded("the help texts", || crate::menu::messages(&a.read(8).unwrap_or_default()))?.into(),
    );
    // (PRACTICE's pause menu's help lines: file 11)
    doc.insert(
        "practice_messages".into(),
        guarded("the practice help texts", || crate::menu::messages(&a.read(11).unwrap_or_default()))?.into(),
    );
    // (the fight pause's help lines: file 10, CANCEL's first)
    doc.insert(
        "pause_messages".into(),
        guarded("the pause help texts", || crate::menu::messages(&a.read(10).unwrap_or_default()))?.into(),
    );
    // (OPTIONS' help lines: file 9, CONTROLLER SETUP's 37-42 and 128 the pause's)
    doc.insert(
        "options_messages".into(),
        guarded("the options' help texts", || crate::menu::messages(&a.read(9).unwrap_or_default()))?.into(),
    );
    // (the COMMAND LIST page's help lines: file 12, its 0 the Demo line)
    doc.insert(
        "command_messages".into(),
        guarded("the command list's help texts", || crate::menu::messages(&a.read(12).unwrap_or_default()))?.into(),
    );
    // (TEKKEN FORCE's HOW TO PLAY page: file 13, 0 beside its pad's picture, 1 under it)
    doc.insert(
        "force_messages".into(),
        guarded("TEKKEN FORCE's help page", || crate::menu::messages(&a.read(13).unwrap_or_default()))?.into(),
    );
    // the VS screen
    let mut vs = serde_json::Map::new();
    for (key, id) in [("pictures", 532u16), ("portraits", 247)] {
        let mut files = vec![];
        for (k, p) in tim2::scan(&a.read(id)?).iter().enumerate() {
            let f = format!("t4/front/{key}_{k:02}.png");
            out(&f, &png(p))?;
            files.push(json!({"file": f, "size": [p.width, p.height]}));
        }
        vs.insert(key.into(), files.into());
    }
    // (TEKKEN FORCE's: its stage's card and the frame over it, NTSC 272..276, keyed and LZSS; 0x1FA848's slot 0x5A picture
    // 0x1C + stage, 0x5B picture 0x20)
    let rel = a.release;
    let mut cards = vec![];
    for k in 0..5 {
        let d = crate::movelist::decompress(&a.read_keyed(rel.entry(272 + k))?);
        let p = tim2::scan(&d).into_iter().next().with_context(|| format!("TEKKEN FORCE's card {k}: no picture"))?;
        let f = format!("t4/front/force_card_{k}.png");
        out(&f, &png(&p))?;
        cards.push(json!({"file": f, "size": [p.width, p.height]}));
    }
    vs.insert("force".into(), cards.into());
    // (0x329F30 as the HUD's plates; the tints by 0x329F30's PAL offset too)
    let at = |va: usize| va.checked_sub(0x17F000);
    let pic = |r: usize| at(rel.va(0x329F30) + 16 * r + 8).and_then(|o| a.elf.get(o)).map_or(-1, |&b| i32::from(b));
    vs.insert("pic_of_roster".into(), (0..25).map(pic).collect::<Vec<_>>().into());
    let tint = |p: usize| {
        at(0x32A0C0 + 0x2980 + 3 * p).and_then(|o| a.elf.get(o..o + 3)).map_or(json!([128, 128, 128]), |b| json!(b))
    };
    vs.insert("tint".into(), (0..28).map(tint).collect::<Vec<_>>().into());
    doc.insert("vs".into(), vs.into());
    // the 3D select's pictures (select.rs: NTSC 110-113 = rings, bars, HUD and timer; name plates; tiles; the stage
    // panel) as t4/front/fNNN_KK.png
    for id in [239u16, 240, 241, 242] {
        for (k, p) in tim2::scan(&a.read(id)?).iter().enumerate() {
            out(&format!("t4/front/f{id}_{k:02}.png"), &png(p))?;
        }
    }
    // the records scene's 13 pictures (file 528, keyed and LZSS: 0x1FB9E8's buffer 0x8C, 0x24FD10's pack), its row
    // band 9 (0x1FB500's sprite kind 9) as t4/front/f528_09.png
    for (k, p) in tim2::scan(&crate::movelist::decompress(&a.read_keyed(528)?)).iter().enumerate() {
        out(&format!("t4/front/f528_{k:02}.png"), &png(p))?;
    }
    // ARCADE's YOU ARE THE CHAMPION! backdrop (file 531's first picture: 0x1FEAD0's buffer 0x92)
    if let Some(p) = tim2::scan(&a.read(531)?).first() {
        out("t4/front/f531_00.png", &png(p))?;
    }
    // the title's pictures (file 1388): the logo, namco, WARNING!, the arcade prologue's text, the copyright, as masks
    let (mut files, mut own) = (vec![], vec![]);
    // (4-bit greys the game tints: written as white with their grey, doubled as the GS's 128 is 1, for alpha)
    for (k, p) in tim2::scan(&a.read(1388)?).iter().enumerate() {
        let f = format!("t4/front/title_{k:02}.png");
        let mask: Vec<u8> = p
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [255, 255, 255, r.max(g).max(b).saturating_mul(2)])
            .collect();
        out(&f, &crate::gltf::png_bytes(p.width, p.height, &mask))?;
        files.push(json!({"file": f, "size": [p.width, p.height]}));
        // (the attract demo adds them to its fight as they are: 0x1FB078)
        let f = format!("t4/front/demo_{k:02}.png");
        out(&f, &png(p))?;
        own.push(json!({"file": f, "size": [p.width, p.height]}));
    }
    doc.insert("title".into(), files.into());
    doc.insert("demo".into(), own.into());
    // the IPU movies (ipu.rs): the title's lightning (235, 236) and the select's sky (246), each a Motion-JPEG AVI
    // shortcut: 30 frames a second (their rate not traced yet); upgrade from the IPU player's step
    for id in [235u16, 236, 246] {
        let d = a.read(id)?;
        let Some((w, h, frames)) = crate::ipu::frames(&d) else { continue };
        let mut jpegs = vec![];
        for f in frames {
            let rgb = crate::ipu::decode(f, w, h).with_context(|| format!("IPU movie {id}"))?;
            let mut j = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 90).encode(
                &rgb,
                w as u32,
                h as u32,
                image::ExtendedColorType::Rgb8,
            )?;
            jpegs.push(j);
        }
        out(&format!("t4/front/video/{id}.avi"), &psx::avi(&jpegs, w as u32, h as u32, 30))?;
    }
    if !skip.contains(&"music") {
        let mut music = serde_json::Map::new();
        let mut sung = sung.clone();
        let force =
            (0..4).filter_map(|k| Some((format!("force_{}", k + 1), usize::try_from(*stage_songs.get(12 + k)?).ok()?)));
        let named = [
            ("select_1p", 0),
            ("select_2p", 1),
            ("staff_roll", 18),
            ("continue", 16),
            ("game_over", 17),
            ("force_boss", 12),
            ("challenger", 2),
            ("results", 42),
            ("demo_1", 38),
            ("demo_2", 39),
        ];
        let statue = STATUE_SONGS.map(|i| (format!("statue_{i}"), i));
        // (THEATER's MUSIC list; its PROLOGUE is the story's file)
        let theater = bgm::theater(&a.elf);
        if let Some(so) = songs.iter().find(|s| s.index == 40) {
            let loop_start = so.loop_start_samples().map(|n| n as f64 / MUSIC_RATE as f64);
            sung.insert(40, json!({"file": "t4/music/story_40.flac", "loop_start": loop_start}));
        }
        let listed: Vec<_> = theater.iter().map(|(i, _)| (format!("song_{i:02}"), *i)).collect();
        let named = named.map(|(k, i)| (k.to_string(), i));
        for (key, index) in named.into_iter().chain(force).chain(statue).chain(listed) {
            if let Some(v) = sung.get(&index) {
                music.insert(key, v.clone());
                continue;
            }
            let Some(so) = songs.iter().find(|s| s.index == index) else { continue };
            let d = a.read(so.entry)?;
            let pcm = adpcm::decode(&so.data(&d, false), adpcm::Layout { channels: 2, interleave: 0x200 });
            if let [l, r] = &pcm[..] {
                let samples: Vec<i16> = l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect();
                let f = format!("t4/music/{key}.flac");
                out(&f, &psx::flac(&psx::Pcm { rate: MUSIC_RATE, channels: 2, samples })?)?;
                let song =
                    json!({"file": f, "loop_start": so.loop_start_samples().map(|n| n as f64 / MUSIC_RATE as f64)});
                sung.insert(index, song.clone());
                music.insert(key, song);
            }
        }
        // (each row's name and song, where the pack has it)
        let rows =
            theater.iter().filter_map(|(i, name)| Some(json!([name, music.get(&format!("song_{i:02}"))?.clone()])));
        doc.insert("theater_songs".into(), rows.collect());
        doc.insert("music".into(), music.into());
    }
    doc.insert("theater_cells".into(), json!(bgm::theater_cells(&a.elf)));
    out("t4/front/front.json", &serde_json::to_vec(&doc)?)
}

/// STATUE's songs, one of them at random each match (0x223038).
const STATUE_SONGS: std::ops::Range<usize> = 19..38;

/// The movies' names by number (t4conv's movies.rs: the story scripts' and the Theater's).
const MOVIES: [&str; 28] = [
    "Opening (short, Theater)",
    "Opening (plays at boot)",
    "Paul",
    "Law",
    "Lei",
    "King",
    "Yoshimitsu",
    "Nina",
    "Hwoarang, part 1",
    "Hwoarang, part 2",
    "Xiaoyu (also Miharu)",
    "Christie (also Eddy)",
    "",
    "Jin, part 1",
    "Jin, part 2",
    "Jin, part 3",
    "Julia",
    "Kuma",
    "Panda",
    "Bryan",
    "Heihachi",
    "Kazuya, part 1",
    "Kazuya, part 2",
    "Lee and Violet, part 1",
    "Lee and Violet, part 2",
    "Steve",
    "Marduk",
    "Combot",
];

/// The movies (movie.rs) as `t4/video/NN.avi` and `NN.flac` (NN the movie's number) and `t4/video/movies.json`: each
/// one's `movie`, `name`, `frames`, `fps`, `keep_audio` (its sound goes on after its pictures: the openings'),
/// `subtitles` (the game draws them, 0x229710: [{"flags": layout & 0xF, 0x100 / 0x200 fades, 0x400 black, "start", "end"
/// (pictures), "text"}] from the cue list 0x31D878 (PAL 0x320178) and the English lines, Europe's files 72 + group).
/// shortcut: Europe's English alone; upgrade with the language option (French 93, Spanish 114, German 135 + group)
fn movies(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>, log: &dyn Fn(&str)) -> Result<()> {
    let rel = a.release;
    let table = rel.va(0x31D690).checked_sub(0x17F000).context("no movie table")?;
    let mut doc = vec![];
    let elf = a.elf.clone();
    let word = |va: usize| {
        va.checked_sub(0x17F000)
            .and_then(|o| elf.get(o..))
            .and_then(|b| b.first_chunk())
            .map(|b| u32::from_le_bytes(*b) as usize)
    };
    let half = |va: usize| {
        va.checked_sub(0x17F000)
            .and_then(|o| elf.get(o..))
            .and_then(|b| b.first_chunk())
            .map(|b| u16::from_le_bytes(*b))
    };
    for (m, name) in MOVIES.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
        let Some(p) = crate::movie::play(&a.elf, table, m) else { continue };
        let d = a.read(rel.entry(48 + m as u16))?;
        let c = crate::movie::convert(&d, p).with_context(|| format!("movie {m}"))?;
        drop(d);
        if c.errors > 0 {
            log(&format!("[t4] movie {m}: {} damaged pictures (concealed): the image is not a good copy", c.errors));
        }
        out(&format!("t4/video/{m:02}.avi"), &c.avi)?;
        if let Some(f) = &c.flac {
            out(&format!("t4/video/{m:02}.flac"), f)?;
        }
        log(&format!("[t4] movie {m} {name}: {} pictures", c.frames));
        let mut subtitles = vec![];
        let (cues, group) = (rel.va(0x31D878) + 8 * m, rel.va(0x31D958));
        if let (Some(list), Some(g)) =
            (word(cues).filter(|&l| l != 0 && rel == index::Release::Pal), word(cues + 4).filter(|&g| g < 21))
        {
            let first = word(group + 4 * g).unwrap_or(0);
            let lines = subtitle_lines(&a.read(72 + g as u16)?);
            for k in 0..512 {
                let at = list + 8 * k;
                let (Some(flags), Some(start), Some(end), Some(line)) =
                    (half(at), half(at + 2), half(at + 4), half(at + 6))
                else {
                    break;
                };
                if line as i16 <= -1 {
                    break;
                }
                let text = lines.get(usize::from(line).saturating_sub(first)).cloned().unwrap_or_default();
                subtitles.push(json!({"flags": flags, "start": start, "end": end, "text": text}));
            }
        }
        doc.push(json!({"movie": m, "name": name, "frames": c.frames, "fps": c.fps, "keep_audio": p.keep_audio, "subtitles": subtitles}));
    }
    out("t4/video/movies.json", &serde_json::to_vec(&doc)?)
}

/// The lines of a subtitle text file (u32 n, n x (offset, size); each ended by 05 0D 0A, CR LF a line break).
fn subtitle_lines(d: &[u8]) -> Vec<String> {
    let w = |o: usize| d.get(o..).and_then(|b| b.first_chunk()).map(|b| u32::from_le_bytes(*b) as usize);
    let n = w(0).unwrap_or(0).min(4096);
    (0..n)
        .filter_map(|i| {
            let (o, z) = (w(4 + 8 * i)?, w(8 + 8 * i)?);
            let b = d.get(o..o.checked_add(z)?)?;
            let end = b.windows(3).position(|x| x == [5, 0x0D, 0x0A]).unwrap_or(b.len());
            let t: String = b.get(..end)?.iter().map(|&c| char::from(c)).collect();
            Some(t.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_string())
        })
        .collect()
}

/// The common motion bank (its keyed whole file) and a fighter model's file (Paul's, model A of character slot 0).
const COMMON_BANK: u16 = 19;
const SKELETON_FILE: u16 = 322;

/// The common bank's motions every fighter's wall reactions play (FORMATS.md 10, the move lists' system moves): the
/// standing wall hits (40 frames: behind 666-671 and 248, the sides 672-677, in front 678 and 679), the splats (120:
/// behind 662, in front 663, the sides 664 and 665) and the late wall hits' slides (60: 653, 657, 659, 661).
pub const WALL_MOTIONS: [usize; 23] =
    [248, 653, 657, 659, 661, 662, 663, 664, 665, 666, 667, 668, 669, 670, 671, 672, 673, 674, 675, 676, 677, 678, 679];

/// `assets/t4/walls.glb`: [`WALL_MOTIONS`] as clips `t4wall_M` on the skeleton of [`SKELETON_FILE`]'s model.
fn walls(a: &mut Archive) -> Result<Vec<u8>> {
    let rel = a.release;
    let id = rel.entry(COMMON_BANK);
    let mut bank_bytes = a.read(id)?;
    if crate::motion::parse_bank(&bank_bytes).is_none() {
        container::unkey(&mut bank_bytes, id);
    }
    let bank =
        crate::motion::parse_bank(&bank_bytes).with_context(|| format!("file {id}: not the common motion bank"))?;
    let id = rel.entry(SKELETON_FILE);
    let body = a.read(id)?;
    // (parse reads the keyed header: key a copy again)
    let mut keyed = body.clone();
    container::unkey(&mut keyed, id);
    let secs = container::parse(&keyed, id).with_context(|| format!("file {id}: not a fighter's file"))?;
    let model = secs
        .iter()
        .filter_map(|s| body.get(s.offset as usize..(s.offset as usize).checked_add(s.size as usize)?))
        .find(|b| crate::chr::is_chr(b))
        .and_then(crate::chr::parse)
        .with_context(|| format!("file {id}: no fighter model"))?;
    ensure!(model.bones.len() >= 21, "file {id}: its skeleton has {} bones", model.bones.len());
    let picks: Vec<(String, usize)> = WALL_MOTIONS.iter().map(|&m| (format!("t4wall_{m}"), m)).collect();
    guarded("the wall motions", || crate::export_motion::clips_glb(&bank_bytes, &bank, &model.bones, &picks))?
        .context("the common bank lacks a wall motion")
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    /// `T4_DISC=..`: the records scene's pictures (file 528) as PCSX2's RAM held them on its page (t4eng32: 13 TIM2s at
    /// 0x77E900, the band 9 640 x 32, its CLUT 0 black and 15 (51, 69, 70)).
    #[test]
    fn the_records_scene_pictures_are_read() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let pics = tim2::scan(&crate::movelist::decompress(&a.read_keyed(528)?));
        assert_eq!(pics.len(), 13);
        let band = &pics[9];
        assert_eq!((band.width, band.height), (640, 32));
        let colours: std::collections::BTreeSet<[u8; 3]> = band.rgba.chunks(4).map(|c| [c[0], c[1], c[2]]).collect();
        assert!(colours.contains(&[0, 0, 0]) && colours.contains(&[51, 69, 70]), "{colours:?}");
        Ok(())
    }

    #[test]
    fn a_placed_glb_keeps_its_nodes_under_the_root() {
        let doc = br#"{"scene":0,"scenes":[{"nodes":[0,1],"extras":{"a":1}}],"nodes":[{},{}]}"#;
        let mut glb = b"glTF\x02\0\0\0".to_vec();
        glb.extend_from_slice(&((20 + doc.len() + 8) as u32).to_le_bytes());
        glb.extend_from_slice(&(doc.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(doc);
        glb.extend_from_slice(b"\x00\0\0\0BIN\0");
        let mut ex = serde_json::Map::new();
        ex.insert("t4".into(), json!(3));
        let out = placed(&glb, [1.0; 16], &ex).unwrap_or_default();
        let len = crate::u32le(&out, 12).unwrap_or(0) as usize;
        let v: Value = serde_json::from_slice(&out[20..20 + len]).unwrap_or_default();
        assert_eq!(v["scenes"][0]["nodes"], json!([2]));
        assert_eq!(v["nodes"][2]["children"], json!([0, 1]));
        assert_eq!(
            (v["scenes"][0]["extras"]["a"].clone(), v["scenes"][0]["extras"]["t4"].clone()),
            (json!(1), json!(3))
        );
        assert_eq!(crate::u32le(&out, 8), Some(out.len() as u32));
    }

    #[test]
    fn a_spectators_chain_loops_back_to_its_loop() {
        let doc = json!({"crowd": [{"set": 2, "model": 0, "position": [1.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0],
            "chains": [{"motions": [11, 12, 13], "loop": 1, "random_start": 44}]}]});
        let list = people(
            &doc,
            &Default::default(),
            200,
            0,
            &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 },
            &mut |_, _| Ok(()),
        )
        .unwrap_or_default();
        let p = &list[0];
        assert_eq!(p["motions"], json!([2011, 2012, 2013]));
        // (the last step goes back one: to motion 12, where the chain loops; the others go on)
        assert_eq!(
            (p["script"][2]["repeat"].clone(), p["script"][2]["back"].clone(), p["script"][0]["repeat"].clone()),
            (json!(-1), json!(1), json!(0))
        );
        assert_eq!(p["start"], json!([0, 44]));
    }

    #[test]
    fn a_spectator_stands_by_the_start_area() {
        let doc = json!({"crowd": [{"set": 2, "model": 0, "position": [1.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0],
            "spots": [[1.0, 0.0, 0.0], [5.0, 0.0, 0.0], null], "chains": [{"motions": [11], "loop": 0}]}]});
        let place = Place { base: [2.0, 0.0, 0.0], cos: 1.0, sin: 0.0 };
        let list = people(&doc, &Default::default(), 200, 1, &place, &mut |_, _| Ok(())).unwrap_or_default();
        // (area 1's, facing the fight at the origin)
        assert_eq!((&list[0]["at"], &list[0]["heading"]), (&json!([3.0, 0.0, 0.0]), &json!(-90.0)));
        assert_eq!(list[0]["spots"], json!([[-1.0, 0.0, 0.0], [3.0, 0.0, 0.0], null]));
    }

    #[test]
    fn the_light_nearest_counts_most() {
        let doc = json!({"ambient": [{"pos": [0.0, 0.0, 0.0], "rgb": [100.0, 100.0, 100.0]}, {"pos": [10.0, 0.0, 0.0], "rgb": [0.0, 0.0, 0.0]}],
            "lights": [{"pos": [0.0, 0.0, 0.0], "dir": [0.0, 1.0, 0.0], "rgb": [200.0, 0.0, 0.0], "index": 1}]});
        let l = fighter_light(&doc, [1.0, 0.0, 0.0], &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 });
        let amb = l["ambient"][0].as_f64().unwrap_or(0.0);
        assert!((amb - 90.0).abs() < 0.1, "{amb}");
        assert_eq!(l["lights"].as_array().map(Vec::len), Some(1));
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release a_crowd_has`: LIGHT has a group 3 where the executable's table
    /// (0x2C6D80) lights the crowd by it, the five arenas with people.
    #[test]
    fn a_crowd_has_its_own_light() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        for v in [0, 2, 4, 5, 8] {
            let id = a.release.entry(ARENA_FILE + 4 * v);
            let body = a.read(id)?;
            let mut keyed = body.clone();
            container::unkey(&mut keyed, id);
            let secs = container::parse(&keyed, id).context("not an arena")?;
            let s = secs
                .get(2)
                .and_then(|s| body.get(s.offset as usize..(s.offset + s.size) as usize))
                .context("no LIGHT")?;
            let doc = stage_light::decode(s, None, None).context("not a LIGHT section")?;
            let l = crowd_light(&doc, &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 })
                .with_context(|| format!("arena {v}"))?;
            assert_eq!(l["lights"].as_array().map(Vec::len), Some(3), "arena {v}: {l}");
            if v == 0 {
                assert_eq!(l["ambient"][2].as_f64().map(f64::round), Some(58.0));
            }
        }
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release starts_effects`: Laboratory starts its 12 steam vents (kind
    /// 49, aimed into the room: PCSX2's 0x1B37030 list), Mall 5 of kind 50 near its floor, the other arenas nothing.
    #[test]
    fn laboratory_and_mall_start_effects() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        for (v, name, ..) in ARENAS {
            let id = a.release.entry(ARENA_FILE + 4 * v);
            let body = a.read(id)?;
            let mut keyed = body.clone();
            container::unkey(&mut keyed, id);
            let secs = container::parse(&keyed, id).context("not an arena")?;
            let e = arena::emitters(&body, &secs);
            if v == 6 {
                assert_eq!(e.len(), 12);
                assert!(
                    e.iter().all(|(p, r, k)| *k == 49
                        && (p[0].abs() - 4960.0).abs() < 20.0
                        && (r[1] + p[0].signum() * std::f32::consts::FRAC_PI_2).abs() < 1e-3),
                    "{e:?}"
                );
            } else if v == 2 {
                assert!(e.len() == 5 && e.iter().all(|(p, _, k)| *k == 50 && (p[1] - 200.6).abs() < 0.1), "{e:?}");
            } else {
                assert!(e.is_empty(), "{name}: {e:?}");
            }
        }
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release pool_bed`: every triangle of Mall's pool bed faces up (its
    /// strips' header says which way they start: `stage::Batch::turned`; by their normals one was a hole).
    #[test]
    fn malls_pool_bed_has_no_hole() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let id = a.release.entry(ARENA_FILE + 4 * 2);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).context("not an arena")?;
        let section = secs.iter().map(|s| &body[s.offset as usize..][..s.size as usize]);
        let batches: Vec<_> = section.filter(|s| crate::stage::is_stage(s)).flat_map(crate::stage::parse).collect();
        assert!(batches.iter().any(|b| b.turned) && batches.iter().any(|b| b.both));
        // (the bed: flat strips at -7 to 0 mm, 4 to 10 m out)
        let flat = |b: &&crate::stage::Batch| {
            !b.both
                && b.pos.iter().all(|p| (-8.0..=0.5).contains(&p[1]) && (4000.0..10000.0).contains(&p[0].hypot(p[2])))
        };
        let (mut up, mut down) = (0, 0);
        for b in batches.iter().filter(flat) {
            for (t, w) in b.pos.windows(3).enumerate() {
                let y = (w[1][2] - w[0][2]) * (w[2][0] - w[0][0]) - (w[1][0] - w[0][0]) * (w[2][2] - w[0][2]);
                if y != 0.0 {
                    *(if (y > 0.0) == ((t % 2 == 1) == b.turned) { &mut up } else { &mut down }) += 1;
                }
            }
        }
        assert!(up >= 20 && down == 0, "{up} up, {down} down");
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release glows_stay`: Laboratory's lights (its laser, lamps and wall
    /// glows, texture 1120) stay as they are stored, as PCSX2 draws them: none turned to the eye.
    #[test]
    fn laboratory_glows_stay_flat() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let id = a.release.entry(ARENA_FILE + 4 * 6);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).context("not an arena")?;
        let name = index::stage_names(&a.elf).get(6).cloned();
        let (glb, ..) = arena::export(&body, &secs, 8, name.as_deref(), None, "lab").context("no model")?;
        let n = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n])?;
        let some =
            |key: &str, f: &dyn Fn(&serde_json::Value) -> bool| doc[key].as_array().is_some_and(|v| v.iter().any(f));
        assert!(!some("nodes", &|n| n["extras"]["ps2_billboard"] == true));
        assert!(some("materials", &|m| m["name"].as_str().is_some_and(|n| n.starts_with("tex_1120_"))));
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release floor_mist`: Laboratory's mist is two layers (PCSX2's GS dump
    /// of its practice: 352 sprites of slot 13, (180, 210, 255) and (200, 200, 255)), 5 and 6 x 8
    /// particles of 4 sprites.
    #[test]
    fn laboratorys_floor_mist() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let a = crate::archive::Archive::open(disc.data()?)?;
        let m = crate::effects::mist(&a.elf, 6).context("no mist")?;
        assert_eq!(
            (&m["layers"][0]["rgb"], &m["layers"][1]["rgb"]),
            (&json!([180, 210, 255]), &json!([200, 200, 255]))
        );
        assert_eq!(
            (&m["layers"][0]["count"], &m["layers"][1]["count"], &m["step"]),
            (&json!(5), &json!(6), &json!(0.2f32))
        );
        assert_eq!(m["slot"], json!(13));
        assert!(crate::effects::mist(&a.elf, 5).is_none());
        Ok(())
    }
}
