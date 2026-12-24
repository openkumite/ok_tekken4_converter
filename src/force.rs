//! TEKKEN FORCE (game mode 9, global 0x2A9878): its four stages (arenas 12-15) and their scripts.
//!
//! ```text
//! assets/t4/force/stage_NN.glb   arena NN (12-15) as t4conv draws it, in its own space (m; no Tekken Tag placing),
//!                                scene extras `t4`, `t4_floor`, `t4_walls`, `t4_quads` as the versus arenas'
//!                                (src/pack.rs), `fighter_light` at the player's start
//! assets/t4/force/stage_NN.json  {"arena", "file", "areas", "points", "start", "triggers", "objects"} (below; the
//!                                objects: [`objects`], their quads in `t4_quads` / `t4_walls` placed shut)
//! assets/t4/force/soldier_K.glb  soldier type K (0-4, the same in every stage's file; 5 stage 14's alone, the Kazuya
//!                                Fanatics'): the file's part 0's part K (its model: chr.rs `parse_force`), its
//!                                pictures part 1's part K, a clip per motion its moves play
//! assets/t4/force/soldier_K.json its move list's tables and motions as a fighter's (src/fighters.rs; no rows): the
//!                                list file's (arena file - 2) part 3 + K, the motions file's (- 1) part 3 + K's part 0
//!                                (type 5 has none of its own, its spawns name another's: type 0's here)
//! assets/t4/force/soldier_K.channels  its motions' channels (as a fighter's)
//! assets/t4/force/ending.json   the ending after ALL STAGE CLEAR: its credits, CAST lines and scene ([`ending`]; PAL)
//! ```
//!
//! The script (the arena file's part 14, relocated by 0x25CAC0, read by 0x25E1D0 / 0x25F7B0; offsets from the part's
//! start): header f32 version 1.0 (another skips the script), +0xC the start list, +0x10 the trigger list. A list node
//! `{next, -, subs, u16 area}`: the start list's run once at the stage's start (0x25E790), the trigger list's each
//! frame the player stands in the area (0x260DB0: the player's place less the area's centre, turned by its angle,
//! within its half sizes in x and z). A sub `{next, conds, events, u16 times}`: its events run when every condition
//! holds, `times` times (0: every frame). A condition `{next, u16 a, b, c, d, kind}` (0x25ECF8 .. 0x25F168), an event
//! 0x44 bytes `{next, -, u16 point, u16 x 10, name[32], u16 kind}` (0x25F7B0's switch).
//!
//! The areas and points (part 13, 0x25E1D0): u16 version 2, header size, area count, point count; the areas
//! (+0x10, 0x30 each: centre x, y, z, 1, half sizes x, y, z, angle (radians), u32 id) and the points (+0xC10, 0x10
//! each: x, y, z, u16 id, u16 facing (0x10000 a turn)), mm in the arena's space.
use crate::archive::Archive;
use crate::walls::Place;
use crate::{arena, container, stage_light, walls};
use anyhow::{Context, Result};
use ok_converter_common::psx;
use serde_json::{Value, json};

/// The Force stages' arena numbers.
pub const STAGES: [u16; 4] = [12, 13, 14, 15];
/// The soldier types with a move list (a spawn's list +0xE).
const LISTS: usize = 5;
/// The soldier types (a spawn's type +0xC), the last in [`FANATIC_STAGE`]'s file alone.
pub const SOLDIERS: usize = 6;
const FANATIC_STAGE: u16 = 14;
/// NTSC-U entry of arena 0's container (as src/pack.rs's).
const ARENA_FILE: u16 = 995;

fn u16le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*b.get(o..)?.first_chunk()?))
}

/// Part 13: the areas `{"id", "at": [x, y, z], "half": [x, y, z], "angle"}` and points `{"id", "at", "facing"}`.
pub fn places(p: &[u8]) -> Option<(Vec<Value>, Vec<Value>)> {
    let f = |o: usize| crate::f32le(p, o);
    let (areas, points) = (u16le(p, 4)? as usize, u16le(p, 6)? as usize);
    let v3 = |o: usize| Some([f(o)?, f(o + 4)?, f(o + 8)?]);
    let a = (0..areas)
        .map(|k| {
            let o = 0x10 + 0x30 * k;
            Some(json!({"id": crate::u32le(p, o + 0x20)?, "at": v3(o)?, "half": v3(o + 0x10)?, "angle": f(o + 0x1C)?}))
        })
        .collect::<Option<Vec<_>>>()?;
    let pts = (0..points)
        .map(|k| {
            let o = 0xC10 + 0x10 * k;
            Some(json!({"id": u16le(p, o + 0xC)?, "at": v3(o)?, "facing": u16le(p, o + 0xE)?}))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((a, pts))
}

/// Part 14's two lists: (start, triggers), each `[{"area", "subs": [{"times", "when": [[kind, a, b, c, d]],
/// "events": [{"kind", "point", "w": [u16 at +4, +6, +0xA .. +0x1C], "name"}]}]}]`; None when its version is not 1.
pub fn script(p: &[u8]) -> Option<(Value, Value)> {
    if crate::f32le(p, 0)? != 1.0 {
        return None;
    }
    let u = |o: usize| crate::u32le(p, o);
    let h = |o: usize| u16le(p, o);
    // (a chain of nodes linked by their first word; a loop or a node outside the part ends it)
    let chain = |first: u32| -> Option<Vec<usize>> {
        let mut out = vec![];
        let mut o = first as usize;
        while o != 0 {
            (out.len() < 4096 && o < p.len()).then_some(())?;
            out.push(o);
            o = u(o)? as usize;
        }
        Some(out)
    };
    let event = |o: usize| -> Option<Value> {
        let w: Option<Vec<u16>> = [4, 6].into_iter().chain((0xA..=0x1C).step_by(2)).map(|k| h(o + k)).collect();
        let name = p.get(o + 0x1E..o + 0x3E)?;
        let name = String::from_utf8_lossy(name.split(|&b| b == 0).next()?).into_owned();
        Some(json!({"kind": h(o + 0x40)?, "point": h(o + 8)?, "w": w?, "name": name}))
    };
    let cond = |o: usize| Some(json!([h(o + 0xC)?, h(o + 4)?, h(o + 6)?, h(o + 8)?, h(o + 0xA)?]));
    let list = |first: u32| -> Option<Value> {
        let nodes = chain(first)?;
        let out: Option<Vec<Value>> = (nodes.into_iter())
            .map(|t| {
                let subs: Option<Vec<Value>> = (chain(u(t + 8)?)?.into_iter())
                    .map(|s| {
                        let when: Option<Vec<Value>> = chain(u(s + 4)?)?.into_iter().map(cond).collect();
                        let events: Option<Vec<Value>> = chain(u(s + 8)?)?.into_iter().map(event).collect();
                        Some(json!({"times": h(s + 0xC)?, "when": when?, "events": events?}))
                    })
                    .collect();
                Some(json!({"area": h(t + 0xC)?, "subs": subs?}))
            })
            .collect();
        Some(json!(out?))
    };
    Some((list(u(0xC)?)?, list(u(0x10)?)?))
}

/// The stage's moving objects (its doors): the MHO's 0x80-byte objects (+0x3C count, +0x40 offset; 0x20B660 lists
/// those of an id), each `{"id", "at", "quads", "nodes", "open", "close", "pivot"}`; `faces` ([`walls::faces`]) get
/// their quads placed.
///
/// An object (0x20A730): its place (+0, a 4 x 4 of rows: v x M), +0x40 type 9 (its walls' record at +0x44: the quads'
/// count at +0, the quads at +0x10, in its own space: placed each frame from a copy), +0x48 i16 id (the script's events
/// 5 / 6 name it), +0x58 the POS record whose script's command 3 lists its nodes (0x20D1A8: they move with it; -1 none).
/// Its motions (0x201B88): stage v's list at PAL 0x2C1CF8 + 4v (0x30 bytes each to +0x10 -1: +0 the pivot, +0x10 the
/// id, +0x14 + 4 s the motion of state s: 0 opening, 1 closing); a motion (0x311AB0 + 0x20 k: +0 the move, +0xC the turn
/// (radians, x y z), +0x1C i16 frames; 0x201C30 takes a frame's share; 13-16 turn about the pivot, the others move in
/// its own axes, 0x201D50). All start shut (0x20B310: state 3), their walls on (+0x5C bit 0, 0x20A730).
fn objects(
    mho: &[u8],
    body: &[u8],
    sections: &[crate::container::Section],
    elf: &[u8],
    rel: crate::index::Release,
    stage: u16,
    faces: &mut [([[f32; 3]; 4], [f32; 3])],
) -> Vec<Value> {
    let u = |o: usize| crate::u32le(mho, o).unwrap_or(0) as usize;
    let at: Vec<usize> = walls::quads_at(mho).into_iter().map(|q| q.1).collect();
    // (the ELF's data: PAL addresses)
    let ef = |va: usize| crate::f32le(elf, va.checked_sub(0x17_F000)?);
    let ew = |va: usize| crate::u32le(elf, va.checked_sub(0x17_F000)?);
    let eb = |va: usize| elf.get(va.checked_sub(0x17_F000)?).copied();
    // (the motions: PAL's table; NTSC-U's not found)
    let list = match rel {
        crate::index::Release::Pal => ew(0x2C_1CF8 + 4 * usize::from(stage)).map(|w| w as usize),
        crate::index::Release::NtscU => None,
    };
    let motion = |k: u8| -> Value {
        let m = 0x31_1AB0 + 0x20 * usize::from(k);
        let f = |o: usize| ef(m + o);
        match (k, f(0), f(4), f(8), f(0xC), f(0x10), f(0x14), ew(m + 0x1C)) {
            (0 | 0x13, ..) => Value::Null,
            (_, Some(x), Some(y), Some(z), Some(a), Some(b), Some(c), Some(n)) => {
                json!({"move": [x, y, z], "turn": [a, b, c], "frames": n as u16 as i16})
            }
            _ => Value::Null,
        }
    };
    let pos: Vec<&[u8]> = crate::breaks::pos(body, sections).collect();
    let mut out = vec![];
    for o in (0..u(0x3C).min(256)).map(|k| u(0x40) + 0x80 * k).filter(|&o| o + 0x80 <= mho.len() && u(o + 0x40) == 9) {
        let m = |r: usize, c: usize| crate::f32le(mho, o + 16 * r + 4 * c).unwrap_or(0.0);
        let place = |p: [f32; 3], w: f32| -> [f32; 3] {
            [0, 1, 2].map(|j| p[0] * m(0, j) + p[1] * m(1, j) + p[2] * m(2, j) + w * m(3, j))
        };
        let id = u16le(mho, o + 0x48).unwrap_or(0) as i16;
        let d = u(o + 0x44);
        let quads: Vec<usize> =
            (0..u(d).min(64)).filter_map(|q| at.iter().position(|&a| a == d + 0x10 + 0x50 * q)).collect();
        for &q in &quads {
            if let Some((c, n)) = faces.get_mut(q) {
                *c = c.map(|p| place(p, 1.0));
                *n = place(*n, 0.0);
            }
        }
        // (its nodes: those its POS record's script hides, command 3)
        let rec = u32::try_from(u(o + 0x58)).unwrap_or(u32::MAX);
        let nodes: Vec<u32> = (pos.iter())
            .flat_map(|p| {
                let w = |o: usize| crate::u32le(p, o).unwrap_or(0);
                let script = (0..w(0x50).min(4096) as usize)
                    .map(|k| w(0x54) as usize + 0x70 * k)
                    .find(|&r| w(r + 0x60) == rec)
                    .map(|r| w(r + 0x64));
                crate::breaks::scripts(p)
                    .into_iter()
                    .filter(move |s| Some(s.0) == script)
                    .flat_map(|s| s.1)
                    .flatten()
                    .filter(|c| c[0] == 3)
                    .map(|c| c[1])
            })
            .collect();
        let ei = |va: usize| ew(va).map(|w| w as i32);
        let entry = list.filter(|&l| l != 0).and_then(|l| {
            (0..64)
                .map(|k| l + 0x30 * k)
                .take_while(|&e| ei(e + 0x10).is_some_and(|i| i != -1))
                .find(|&e| ei(e + 0x10) == Some(i32::from(id)))
        });
        let pivot = entry.map(|e| [0, 4, 8].map(|k| ef(e + k).unwrap_or(0.0))).unwrap_or_default();
        let state = |s: usize| entry.and_then(|e| eb(e + 0x14 + 4 * s)).map_or(Value::Null, motion);
        // (a move in its own axes: the world's way, its place turning it)
        let world = |mut v: Value| {
            if let Some(m) = v.get_mut("move")
                && let Ok(mv) = serde_json::from_value::<[f32; 3]>(m.clone())
            {
                *m = json!(place(mv, 0.0));
            }
            v
        };
        out.push(json!({"id": id, "at": place([0.0; 3], 1.0), "quads": quads, "nodes": nodes, "open": world(state(0)),
            "close": world(state(1)), "pivot": pivot}));
    }
    out
}

/// The four stages and the soldiers (`out(path, bytes)`, paths in `assets/`); the manifest's `force`: {"stages": [the
/// stage files], "soldiers": [the soldier files]}.
pub fn export(a: &mut Archive, out: &mut dyn FnMut(&str, &[u8]) -> Result<()>, log: &dyn Fn(&str)) -> Result<Value> {
    let rel = a.release;
    // (the doors' sound, events 5 / 6 (0x25F7B0 -> 0x225218): SE 0x110C on stage 12, 0x110D on 14 and 15, records 0
    // and 1 of Force's stage bank (SE descriptor 13 from 0x10C, the file 3 before stage 12's container))
    let snd = crate::stage_snd::info(&a.elf, rel);
    let bank = rel.entry(ARENA_FILE + 4 * STAGES[0]).checked_sub(3).and_then(|f| a.read(f).ok()).unwrap_or_default();
    // (the bank's sounds played on every stage, by id: an item of kind 2 / 1 thrown (0x25FE08 / 0x25FE14), 1P's turn to
    // another foe (0x1B3D10), BONUS taken (0x25DE1C))
    let mut se = serde_json::Map::new();
    for id in [0x110u16, 0x111, 0x112, 0x115] {
        let Some((first, recs)) = snd.banks.get(12) else { break };
        let Some(&(off, pitch, volume, _)) = id.checked_sub(*first).and_then(|k| recs.get(usize::from(k))) else {
            continue;
        };
        let Some((pcm, _)) = crate::stage_snd::clip(&bank, off as usize) else { continue };
        let file = format!("t4/force/se_{id:03x}.flac");
        let rate = (u32::from(pitch) * 48000 / 4096).max(1000);
        out(&file, &psx::flac(&psx::Pcm { rate, channels: 1, samples: pcm })?)?;
        se.insert(id.to_string(), json!([file, f32::from(volume) / 64.0]));
    }
    let mut stages = vec![];
    for v in STAGES {
        let id = rel.entry(ARENA_FILE + 4 * v);
        let door = match v {
            12 => Some(0),
            14 | 15 => Some(1),
            _ => None,
        };
        let door_sound = match door.and_then(|k| Some((k, *snd.banks.get(12)?.1.get(k)?))) {
            Some((k, (off, pitch, volume, _))) => match crate::stage_snd::clip(&bank, off as usize) {
                Some((pcm, _)) => {
                    let file = format!("t4/force/door_{k}.flac");
                    let rate = (u32::from(pitch) * 48000 / 4096).max(1000);
                    out(&file, &psx::flac(&psx::Pcm { rate, channels: 1, samples: pcm })?)?;
                    json!({"file": file, "volume": f32::from(volume) / 64.0})
                }
                None => Value::Null,
            },
            None => Value::Null,
        };
        let body = a.read(id)?;
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).with_context(|| format!("file {id}: not an arena"))?;
        drop(keyed);
        let sec = |n: usize| {
            secs.get(n).and_then(|s| body.get(s.offset as usize..(s.offset as usize).checked_add(s.size as usize)?))
        };
        let name = format!("Force stage {}", v - 11);
        // (its rigs' moves and motions, the two files before it: stage 2's helicopter hovers by them)
        let (moves, motions) = (a.read(id - 2)?, a.read(id - 1)?);
        let rig = Some((&*moves, &*motions, usize::from(v)));
        let (glb, _, _) = crate::pack::guarded(&name, || {
            arena::export(&body, &secs, 8, usize::from(v), None, rig, &format!("stage_{id:04}_08"))
        })?
        .with_context(|| format!("file {id}: no arena model"))?;
        let (areas, points) = sec(13).and_then(places).with_context(|| format!("file {id}: no Force places"))?;
        let (start, triggers) = sec(14).and_then(script).with_context(|| format!("file {id}: no Force script"))?;
        // (the arena's own space: m for the model, mm for the rules)
        let place = Place { base: [0.0; 3], cos: 1.0, sin: 0.0 };
        let mut extras = serde_json::Map::new();
        extras.insert("t4".into(), json!(v));
        let floor: Vec<Value> = (sec(10).map(walls::floors).unwrap_or_default().into_iter())
            .map(
                |(fl, n, c)| json!({"f": fl, "n": n, "v": c.iter().map(|p| p.map(|x| x / 1000.0)).collect::<Vec<_>>()}),
            )
            .collect();
        if !floor.is_empty() {
            extras.insert("t4_floor".into(), json!(floor));
        }
        let mut faces = sec(9).map(walls::faces).unwrap_or_default();
        let objects = sec(9).map(|mho| objects(mho, &body, &secs, &a.elf, rel, v, &mut faces)).unwrap_or_default();
        // (the walls standing at the floor's height (0) up to 2 m, as the versus arenas' `t4_walls`)
        let segments: Vec<Value> = (faces.iter())
            .filter(|(q, _)| {
                let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
                lo < 2000.0 && hi > 0.0
            })
            .map(|(q, n)| {
                let mut c = q.map(|p| p.map(|x| x / 1000.0));
                c.sort_by(|a, b| a[1].total_cmp(&b[1]));
                json!([c[0][0], c[0][2], c[1][0], c[1][2], n[0], n[2]])
            })
            .collect();
        if !segments.is_empty() {
            extras.insert("t4_walls".into(), json!(segments));
        }
        let quads: Vec<Value> =
            (faces.iter()).map(|(q, n)| json!(q.iter().flat_map(|&p| p).chain(*n).collect::<Vec<f32>>())).collect();
        if !quads.is_empty() {
            extras.insert("t4_quads".into(), json!(quads));
        }
        // its breakable objects (stage 4's eleven paper doors; every stage's debris models' nodes hidden at the start,
        // as the PS2's +0xA6: PCSX2 job t4force3, stage 4's B state)
        let standing: Vec<usize> = (faces.iter().enumerate())
            .filter(|(_, (q, _))| {
                let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
                lo < 2000.0 && hi > 0.0
            })
            .map(|(k, _)| k)
            .collect();
        if let Some(b) =
            crate::pack::t4_breaks(&name, &body, &secs, &a.elf, rel, v as usize, &place, &place, &standing, None, &[])?
        {
            extras.insert("t4_breaks".into(), b);
        }
        // (the fighters' light at the player's start: event 9's point of the start list, else the first point)
        let start_point = (start.as_array().into_iter().flatten())
            .flat_map(|t| t["subs"].as_array().into_iter().flatten())
            .flat_map(|s| s["events"].as_array().into_iter().flatten())
            .find(|e| e["kind"] == 9)
            .and_then(|e| points.iter().find(|p| p["id"] == e["point"]))
            .or(points.first())
            .map(|p| {
                [0, 1, 2].map(|k| p.pointer(&format!("/at/{k}")).and_then(Value::as_f64).unwrap_or(0.0) as f32 / 1000.0)
            })
            .unwrap_or_default();
        if let Some(doc) = sec(2).and_then(|s| {
            stage_light::decode(
                s,
                stage_light::darkness(&a.elf, v as usize, rel),
                stage_light::water_fade(&a.elf, v as usize, rel),
            )
        }) {
            extras.insert("fighter_light".into(), crate::pack::fighter_light(&doc, start_point, &place));
        }
        if let Some(f) = stage_light::fog(&a.elf, v as usize, rel) {
            extras.insert("ps2_fog".into(), f);
        }
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let glb = crate::pack::placed(&glb, identity, &extras).with_context(|| format!("file {id}: t4conv's glb"))?;
        let file = format!("t4/force/stage_{v:02}.glb");
        out(&file, &glb)?;
        let doc = json!({"arena": v, "file": file, "areas": areas, "points": points, "start": start, "triggers": triggers,
            "objects": objects, "door_sound": door_sound, "se": se});
        let json_file = format!("t4/force/stage_{v:02}.json");
        out(&json_file, &serde_json::to_vec(&doc)?)?;
        log(&format!(
            "[t4] Force stage {v}: {} areas, {} points, {} wall quads, {} objects",
            areas.len(),
            points.len(),
            quads.len(),
            objects.len()
        ));
        stages.push(json!(json_file));
    }
    // the soldiers: every stage's files hold the same five (stage 12's taken), stage 14's one model more
    let id = rel.entry(ARENA_FILE + 4 * STAGES[0]);
    let (body, lists, banks) = (a.read(id)?, a.read(id - 2)?, a.read(id - 1)?);
    let fanatic = a.read(rel.entry(ARENA_FILE + 4 * FANATIC_STAGE))?;
    let common = crate::moves::motion_bank(a, rel.entry(crate::fighters::COMMON_BANK))?;
    let part = |d: &[u8], k: usize| -> Result<Vec<u8>> {
        crate::pack::parts(d)
            .and_then(|p| p.get(k).map(|x| x.to_vec()))
            .with_context(|| format!("file {id}'s Force data: no part {k}"))
    };
    let mut soldiers = vec![];
    for k in 0..SOLDIERS {
        let (file, l) = if k < LISTS { (&body, k) } else { (&fanatic, 0) };
        let (models, pictures) = (part(file, 0)?, part(file, 1)?);
        let bank = part(&part(&banks, 3 + l)?, 0)?;
        let (glb, data, channels) =
            crate::fighters::soldier(&part(&lists, 3 + l)?, &bank, &common, &part(&models, k)?, &part(&pictures, k)?)
                .with_context(|| format!("soldier {k}"))?;
        out(&format!("t4/force/soldier_{k}.glb"), &glb)?;
        out(&format!("t4/force/soldier_{k}.channels"), &channels)?;
        out(&format!("t4/force/soldier_{k}.json"), &serde_json::to_vec(&data)?)?;
        soldiers.push(json!(format!("t4/force/soldier_{k}.json")));
    }
    let ending = match rel {
        crate::index::Release::Pal => {
            let doc = ending(&a.elf).context("missing Force ending in the European executable")?;
            out("t4/force/ending.json", &serde_json::to_vec(&doc)?)?;
            json!("t4/force/ending.json")
        }
        crate::index::Release::NtscU => Value::Null,
    };
    Ok(json!({"stages": stages, "soldiers": soldiers, "ending": ending}))
}

/// The ending after ALL STAGE CLEAR (0x263E38, 0x263F90 its frame; PAL addresses) as `t4/force/ending.json`:
/// `credits` the roll's table (0x32D4A0, 12 bytes a line: u16 kind, char *text, u16 colour, u16 gap; kind 0 x 48, 1 x 64,
/// 2 x 304, 3 right-aligned to 608, 4 centred, 5 the CAST's place, 6 the end), `dedication` its two lines (0x263E78: y
/// 190 and 210, centred), the CAST's `stages` (0x2DEA30), `not_fought` / `no_move` / `starring` (0x359C70, 0x359C6C,
/// 0x32D400), the scene's points (0x260970: `boss` 0x2DD190, standing in view, `player` 0x2DD1A0, out of it (PCSX2 job
/// t4force3: Heihachi at (40 000, -8 000), Kazuya at (34 700, -7 620) not drawn), the six `soldiers` from 0x2DD1B0: x,
/// y, z mm, u16 id, u16 facing) and the roll's `speed` (0x263DC8: 1.5 a frame at 60 Hz).
/// shortcut: NTSC-U's addresses are not known (no ending doc there); upgrade by finding the table by its "CAST" line.
fn ending(elf: &[u8]) -> Option<Value> {
    let off = |va: u32| (va as usize).checked_sub(0x17_F000);
    let u32_ = |va: u32| crate::u32le(elf, off(va)?);
    let u16_ = |va: u32| u16le(elf, off(va)?);
    let f32_ = |va: u32| crate::f32le(elf, off(va)?);
    let text = |va: u32| -> Option<String> {
        let s = elf.get(off(va)?..)?;
        let e = s.iter().take(64).position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(s.get(..e)?).into_owned())
    };
    let mut credits = vec![];
    for k in 0..64 {
        let at = 0x32_D4A0 + 12 * k;
        let kind = u16_(at)?;
        let p = u32_(at + 4)?;
        let line = if p == 0 { String::new() } else { text(p)? };
        if kind > 6 {
            return None;
        }
        credits.push(json!([kind, line, u16_(at + 8)?, u16_(at + 10)?]));
        if kind == 6 {
            break;
        }
    }
    if credits.last()?.get(0)?.as_u64()? != 6 {
        return None;
    }
    let point = |va: u32| -> Option<Value> {
        Some(json!({"at": [f32_(va)?, f32_(va + 4)?, f32_(va + 8)?], "id": u16_(va + 12)?, "facing": u16_(va + 14)?}))
    };
    let stages = (0..4).map(|k| text(u32_(0x2D_EA30 + 4 * k)?)).collect::<Option<Vec<_>>>()?;
    let soldiers = (0..6).map(|k| point(0x2D_D1B0 + 16 * k)).collect::<Option<Vec<_>>>()?;
    Some(json!({
        "credits": credits,
        "dedication": [text(0x32_D330)?, text(0x32_D398)?],
        "stages": stages,
        "not_fought": text(u32_(0x35_9C70)?)?,
        "no_move": text(u32_(0x35_9C6C)?)?,
        "starring": text(0x32_D400)?,
        "boss": point(0x2D_D190)?,
        "player": point(0x2D_D1A0)?,
        "soldiers": soldiers,
        "speed": 1.5,
    }))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn force_cards_keep_their_disc_numbers() {
        use crate::index::Release::{NtscU, Pal};
        for id in 272..=276 {
            assert_eq!(NtscU.entry(id), id);
            assert_eq!(Pal.entry(id), id + 289);
            assert_eq!(Pal.ntsc_entry(Pal.entry(id)), id);
        }
        assert_eq!(Pal.entry(271), 271);
        assert_eq!(Pal.ntsc_entry(560), 560);
    }

    #[test]
    fn reject_unterminated_credits() {
        assert!(ending(&[]).is_none());
        let mut data = vec![0; 0x32_D4A0 - 0x17_F000 + 64 * 12];
        // A bad table can fill all 64 rows without the end marker.
        assert!(ending(&data).is_none());
        data[0x32_D4A0 - 0x17_F000] = 7;
        assert!(ending(&data).is_none());
    }

    /// The ending's roll as PCSX2's RAM holds it (job t4force3): CAST, the CAST's place, TEKKEN FORCE / Produced by NAMCO /
    /// Thanks for playing, the end; Heihachi 3.3 m before the six soldiers.
    #[test]
    fn ending_roll() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let a = Archive::open(disc.data()?)?;
        if a.release != crate::index::Release::Pal {
            return Ok(());
        }
        let e = ending(&a.elf).context("no ending")?;
        let lines: Vec<(u64, &str, u64)> = e["credits"]
            .as_array()
            .context("no credits")?
            .iter()
            .map(|l| (l[0].as_u64().unwrap_or(9), l[1].as_str().unwrap_or("?"), l[3].as_u64().unwrap_or(0)))
            .collect();
        assert_eq!(
            lines,
            [
                (4, "CAST", 24),
                (3, "", 72),
                (5, "", 24),
                (3, "", 336),
                (4, "TEKKEN FORCE", 24),
                (4, "Produced by NAMCO", 24),
                (4, "Thanks for playing", 260),
                (6, "", 24)
            ]
        );
        assert_eq!(
            (e["stages"][3].as_str(), e["not_fought"].as_str(), e["no_move"].as_str()),
            (Some("STAGE 4"), Some("(You did not fight)"), Some("---"))
        );
        assert_eq!((e["boss"]["at"][0].as_f64(), e["soldiers"].as_array().map(Vec::len)), (Some(40000.0), Some(6)));
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release stage_one_script`: stage 1's script as PCSX2 runs it (RAM at its start, job t4force1): the start list places the player at point 0
    /// and three trainees, the first at point 100 (27 640, 0, 1 620) with 20 health and 60 points; area 300 lists 26
    /// look points.
    #[test]
    fn stage_one_script() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let id = a.release.entry(ARENA_FILE + 4 * 12);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).context("not an arena")?;
        let sec = |n: usize| -> Result<&[u8]> {
            let s = secs.get(n).context("no part")?;
            body.get(s.offset as usize..s.offset as usize + s.size as usize).context("outside")
        };
        let (areas, points) = places(sec(13)?).context("places")?;
        assert_eq!((areas.len(), points.len()), (26, 99));
        let p100 = points.iter().find(|p| p["id"] == 100).context("point 100")?;
        assert_eq!(p100["at"], json!([27640.0, 0.0, 1620.0]));
        let (start, triggers) = script(sec(14)?).context("script")?;
        let events = &start[0]["subs"][0]["events"];
        let kinds: Vec<u64> = events.as_array().context("events")?.iter().filter_map(|e| e["kind"].as_u64()).collect();
        assert_eq!(kinds, [10, 9, 22, 1, 2, 2, 2]);
        assert_eq!(events[4]["point"], 100);
        assert_eq!(events[4]["name"], "Force Trainee 00");
        // (w: +4, +6, +0xA .. +0x1C: type +0xC, health +0x10, points +0x12)
        assert_eq!((&events[4]["w"][3], &events[4]["w"][5], &events[4]["w"][6]), (&json!(0), &json!(20), &json!(60)));
        let area300 = triggers.as_array().context("triggers")?.iter().find(|t| t["area"] == 300).context("area 300")?;
        assert_eq!(area300["subs"][0]["events"].as_array().map(Vec::len), Some(26));
        Ok(())
    }

    /// `T4_DISC=… cargo test --release stage_four_paper_doors`: stage 4's eleven paper doors break (POS 1-11, their
    /// scripts hiding nodes 10-20 and 60-70) and its debris models' nodes start hidden, as the PS2's +0xA6 (PCSX2 job
    /// t4force3 #11: nodes 30-33, 40-43, 50-52 not shown).
    #[test]
    fn stage_four_paper_doors() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let id = a.release.entry(ARENA_FILE + 4 * 15);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        container::unkey(&mut keyed, id);
        let secs = container::parse(&keyed, id).context("not an arena")?;
        let place = Place { base: [0.0; 3], cos: 1.0, sin: 0.0 };
        // Floor lights lie flat. Only nodes explicitly flagged by the game should turn toward the camera.
        let (glb, ..) = arena::export(&body, &secs, 8, 15, Some("Dojo"), None, "dojo").context("no dojo model")?;
        let n = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: Value = serde_json::from_slice(&glb[20..20 + n])?;
        let mut count = 0;
        for node in doc["nodes"].as_array().context("missing dojo nodes")? {
            if node["extras"]["ps2_billboard"] == true {
                let flags = node["extras"]["ps2_fx"]["flags"].as_u64().context("unflagged camera-facing glow")?;
                assert_ne!(flags & 0x2000, 0);
                count += 1;
            }
        }
        assert!(count > 0);
        let b = crate::pack::t4_breaks("stage 4", &body, &secs, &a.elf, a.release, 15, &place, &place, &[], None, &[])?
            .context("no breaks")?;
        // (the moving doors with them, locked)
        let free = b["records"].as_array().context("no records")?.iter().filter(|r| r["locked"] == false).count();
        assert_eq!(free, 11);
        assert_eq!(b["hidden"], json!([1, 2, 3, 4, 5, 30, 31, 32, 33, 40, 41, 42, 43, 50, 51, 52]));
        Ok(())
    }

    /// `T4_DISC=… cargo test --release stage_doors`: stage 1's five doors and stage 3's two (PAL ELF tables, job
    /// t4force2): door 101 shut at (24 455, 0, 19 185) with its nodes 101 and 111, rising 6 m in 60 frames to open and
    /// its two quads placed there (they were left about the arena's origin); stage 3's door 100 turning a quarter about
    /// (1 700, 0, -50 000).
    #[test]
    fn stage_doors() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        type Faces = Vec<([[f32; 3]; 4], [f32; 3])>;
        let mut get = |v: u16| -> Result<(Vec<Value>, Faces)> {
            let id = a.release.entry(ARENA_FILE + 4 * v);
            let body = a.read(id)?;
            let mut keyed = body.clone();
            container::unkey(&mut keyed, id);
            let secs = container::parse(&keyed, id).context("not an arena")?;
            let s = secs.get(9).context("no MHO")?;
            let mho = body.get(s.offset as usize..s.offset as usize + s.size as usize).context("outside")?;
            let mut faces = walls::faces(mho);
            Ok((objects(mho, &body, &secs, &a.elf, a.release, v, &mut faces), faces))
        };
        let (doors, faces) = get(12)?;
        assert_eq!(doors.iter().map(|d| d["id"].as_i64().unwrap_or(0)).collect::<Vec<_>>(), [101, 102, 103, 104, 105]);
        let d = &doors[0];
        assert_eq!(
            (&d["nodes"], &d["open"]["move"], &d["open"]["frames"], &d["close"]["move"]),
            (&json!([101, 111]), &json!([0.0, 6000.0, 0.0]), &json!(60), &json!([0.0, -6000.0, 0.0]))
        );
        assert_eq!(d["quads"].as_array().map(Vec::len), Some(2));
        for q in d["quads"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            let c = faces[q as usize].0;
            assert!(c.iter().all(|p| (p[0] - 24_454.6).abs() < 200.0 && (p[2] - 19_184.6).abs() < 3000.0), "{c:?}");
        }
        let (doors, _) = get(14)?;
        assert_eq!(
            (&doors[0]["id"], &doors[0]["open"]["turn"][1], &doors[0]["pivot"]),
            (&json!(100), &json!(-std::f32::consts::FRAC_PI_2), &json!([1700.0, 0.0, -50000.0]))
        );
        // (the doors' SE 0x110C / 0x110D, records 0 and 1 of Force's bank, and the four every stage plays, heard)
        let snd = crate::stage_snd::info(&a.elf, a.release);
        let bank = a.read(a.release.entry(ARENA_FILE + 4 * 12) - 3)?;
        let recs = &snd.banks.get(12).context("no Force bank")?;
        assert_eq!(recs.0, 0x10C);
        for &(off, ..) in
            recs.1.iter().take(2).chain(recs.1.get(4..7).context("a short Force bank")?).chain(recs.1.get(9))
        {
            let (pcm, _) = crate::stage_snd::clip(&bank, off as usize).context("no clip")?;
            assert!(pcm.len() > 1000 && pcm.iter().any(|s| s.unsigned_abs() > 2000), "{} samples", pcm.len());
        }
        Ok(())
    }

    /// `T4_DISC=... cargo test --release barriers`: Force stage 2's twelve barriers break by a script of 100 frames and
    /// start locked, stage 4's paper doors 11-21 are named and start free, its moving doors locked (PCSX2 RAM of both).
    #[test]
    fn barriers() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let mut get = |v: u16| -> Result<Vec<crate::breaks::Break>> {
            let id = a.release.entry(ARENA_FILE + 4 * v);
            let mut body = a.read(id)?;
            container::unkey(&mut body, id);
            let secs = container::parse(&body, id).context("not an arena")?;
            let s = secs.get(9).context("no MHO")?;
            let mho = body.get(s.offset as usize..s.offset as usize + s.size as usize).context("outside")?;
            Ok(crate::breaks::breaks(&body, &secs, mho))
        };
        let b = get(13)?;
        assert_eq!(b.iter().filter_map(|b| b.object).collect::<Vec<_>>(), (100..112).collect::<Vec<i16>>());
        assert!(b.iter().all(|b| b.locked && b.keys[0][0] == [0, 100] && !b.quads.is_empty()));
        let b = get(15)?;
        let mut free: Vec<i16> = b.iter().filter(|b| !b.locked).filter_map(|b| b.object).collect();
        free.sort_unstable();
        assert_eq!(free, (11..22).collect::<Vec<i16>>());
        assert_eq!(b.iter().filter(|b| b.locked).count(), 16);
        Ok(())
    }

    /// The soldiers' stored lists read back whole through the packed lists' decompressor.
    #[test]
    fn stored_lists() {
        let d: Vec<u8> = (0..1000u32).map(|k| (k * 7 % 251) as u8).collect();
        for n in [0, 1, 6, 7, 8, 14, 1000] {
            assert_eq!(crate::movelist::decompress(&crate::movelist::stored(&d[..n])), &d[..n]);
        }
    }

    /// `T4_DISC=… cargo test --release soldier_models`: the six soldiers' models parse, every vertex on the
    /// fighters' bones with weights summing to 1, the first soldier's mesh 260 strips (its VIF stream's, its last tag an empty end).
    #[test]
    fn soldier_models() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let body = a.read(a.release.entry(ARENA_FILE + 4 * FANATIC_STAGE))?;
        let models = crate::pack::parts(&body).and_then(|p| crate::pack::parts(p.first()?)).context("part 0")?;
        assert!(models.get(SOLDIERS).is_some_and(|m| m.is_empty()));
        for (k, m) in models.iter().enumerate().take(SOLDIERS) {
            let model = crate::chr::parse_force(m).with_context(|| format!("soldier {k}"))?;
            assert_eq!(model.bones.len(), 21);
            for p in &model.pools {
                for (w, i) in p.wgt.iter().zip(&p.idx) {
                    assert!((w[0] + w[1] - 1.0).abs() < 0.01, "soldier {k}: weights {w:?}");
                    assert!(i[0] >= 1 && i[0] <= 21 && i[1] <= 21);
                }
            }
            if k == 0 {
                assert_eq!(model.strips.len(), 260);
            }
        }
        Ok(())
    }
}
