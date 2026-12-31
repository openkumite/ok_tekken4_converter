//! One arena's render model as t4conv exports it: its MAPTK4 section placed by its nodes (`stage`), the start camera
//! (POS arena table, or measured from PCSX2 GS dumps), and the glb (`export_stage`) with the per-stage estimates below.
use crate::{container, export_stage, stage, stage_obj};
use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct StageCamera { pub eye: [f32; 3], pub target: [f32; 3], pub source: &'static str,
    /// fighters' round-start spots (metres, on the floor): POS arena area 0, P1 at +0x30, P2 at +0x90
    /// (placement 0x1a74c0); they face each other
    #[serde(skip_serializing_if = "Option::is_none")] pub fighters: Option<[[f32; 3]; 2]>,
    /// the spots of every fight area (POS record k = area k, chosen on the VS stage panel; gp-0x5390)
    #[serde(skip_serializing_if = "Vec::is_empty")] pub areas: Vec<[[f32; 3]; 2]> }

/// Stage textures whose UVs the game computes at runtime (not an affine transform of
/// the stored UVs), measured per stage from PCSX2 captures. Exported as flat colour.
pub const DYNAMIC_UV_TEXTURES: &[(&str, &[u16])] = &[("AIRPORT", &[])];

/// Textures the game streams pictures into per stage (writer not traced; [V PCSX2 ARENA practice, job t4arenalife]): the
/// texture (file TBP, CBP) and the picture it shows at the fight's frame 0. Each takes the next picture of the bank's
/// sub-bank of its size every two frames (section 11: 100 crowd rows 128x64, 129 flame pictures 64x64), into two
/// buffers per sequence; the flames at x 64 of theirs (TRXPOS, PCSX2 GS dump t4fx22), beside the floor's reflection.
/// The start differs between loads (state 43: 38 / 19 / 74 / 69 over the fight counter 0x35871C / 2; a fresh load
/// 18 / 93 / 69 / 85): state 43's.
pub const STREAMS: &[(&str, &[(u16, u16, usize)])] = &[("ARENA", &[(64, 394, 38), (96, 398, 19), (320, 695, 74), (352, 699, 69)])];

/// Round-start cameras solved from PCSX2 GS dumps (stage coordinates, metres):
/// stage strips matched to drawn GS strips by UV, then camera centre and forward
/// axis from the projection (median reprojection error ~0.02 px on AIRPORT).
pub fn measured_camera(name: Option<&str>) -> Option<StageCamera> {
    let (eye, f): ([f32; 3], [f32; 3]) = match name {
        Some("AIRPORT") => ([7.830, 5.362, -8.265], [-0.74795, 0.00575, 0.66373]),
        Some("ARENA") => ([4.012, 1.175, -0.070], [-0.99982, 0.0114, 0.01543]),
        _ => return None,
    };
    let target = [eye[0] + f[0] * 5.0, eye[1] + f[1] * 5.0, eye[2] + f[2] * 5.0];
    Some(StageCamera { eye, target, source: "measured (PCSX2 GS dump)", fighters: None, areas: Vec::new() })
}

/// Start camera from the stage's arena table: the last POS section lists the fight
/// areas as 208-byte records holding both fighters' start placements (P1 position at
/// +48, P2 at +144). The camera stands perpendicular to the P1->P2 axis, 4.0 m from
/// their midpoint, 1.0 m above the floor under it, looking level at the midpoint.
/// On AIRPORT this reproduces the camera solved from a GS dump (same side and
/// direction to 0.1 degrees, distance 4.0 m, height 1.0 m).
pub fn arena_camera(body: &[u8], sections: &[container::Section], batches: &[stage::Batch]) -> Option<StageCamera> {
    let pos = sections.iter().rev().find_map(|s| {
        let b = body.get(s.offset as usize..s.offset as usize + s.size as usize)?;
        if !b.starts_with(b"POS") || b.len() < 0x48 { return None; }
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let (n0, o0, n1, o1) = (u(0x30), u(0x34), u(0x38), u(0x3c));
        (n0 > 0 && n1 > 0 && o1 > o0 && (o1 - o0) == 208 * n0 && o0 + 160 <= b.len()).then(|| {
            let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
            (0..n0.min(16)).filter(|k| o0 + 208 * k + 160 <= b.len()).map(|k| { let r = o0 + 208 * k;
                ([f(r + 48), f(r + 52), f(r + 56)], [f(r + 144), f(r + 148), f(r + 152)]) }).collect::<Vec<_>>()
        })
    })?;
    let floor_at = |c: [f32; 3]| -> f32 {
        let (mut floor, mut floor_any): (Option<f32>, Option<f32>) = (None, None);
        for b in batches.iter().filter(|b| !b.underlay) {
            for t in 0..b.pos.len().saturating_sub(2) {
                let (p, q, r) = (b.pos[t], b.pos[t + 1], b.pos[t + 2]);
                let (ux, uz, vx, vz) = (q[0] - p[0], q[2] - p[2], r[0] - p[0], r[2] - p[2]);
                let den = ux * vz - vx * uz;
                if den.abs() < 1.0 { continue; }
                let (wx, wz) = (c[0] - p[0], c[2] - p[2]);
                let s1 = (wx * vz - vx * wz) / den; let s2 = (ux * wz - wx * uz) / den;
                if s1 < 0.0 || s2 < 0.0 || s1 + s2 > 1.0 { continue; }
                let a = [q[0] - p[0], q[1] - p[1], q[2] - p[2]]; let bb = [r[0] - p[0], r[1] - p[1], r[2] - p[2]];
                let n = [a[1] * bb[2] - a[2] * bb[1], a[2] * bb[0] - a[0] * bb[2], a[0] * bb[1] - a[1] * bb[0]];
                if (n[1] / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6)).abs() < 0.9 { continue; }
                let y = p[1] + s1 * (q[1] - p[1]) + s2 * (r[1] - p[1]);
                if y > c[1] - 300.0 && y < c[1] + 2000.0 {
                    if !b.blend && floor.map_or(true, |f| y > f) { floor = Some(y); }
                    if floor_any.map_or(true, |f| y > f) { floor_any = Some(y); }
                }
            }
        }
        floor.or(floor_any).unwrap_or(c[1]) / 1000.0
    };
    let areas: Vec<[[f32; 3]; 2]> = pos.iter().filter(|(a, b)| a.iter().chain(b.iter()).all(|x| x.is_finite())).map(|(a, b)| {
        let fy = floor_at([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]);
        [[a[0] / 1000.0, fy, a[2] / 1000.0], [b[0] / 1000.0, fy, b[2] / 1000.0]]
    }).collect();
    let (p1, p2) = *pos.first()?;
    if !p1.iter().chain(p2.iter()).all(|x| x.is_finite()) { return None; }
    let c = [(p1[0] + p2[0]) / 2.0, (p1[1] + p2[1]) / 2.0, (p1[2] + p2[2]) / 2.0];
    let (ax, az) = (p2[0] - p1[0], p2[2] - p1[2]);
    let l = (ax * ax + az * az).sqrt();
    if l < 1.0 { return None; }
    // floor: highest up-facing surface under the midpoint from 0.3 m below to 2 m above (unblended preferred)
    let fy = floor_at(c) + 1.0;
    let (cx, cz) = (c[0] / 1000.0, c[2] / 1000.0);
    let n = [-az / l, ax / l];
    let floor_y = fy - 1.0;
    let fighters = Some([[p1[0] / 1000.0, floor_y, p1[2] / 1000.0], [p2[0] / 1000.0, floor_y, p2[2] / 1000.0]]);
    Some(StageCamera { eye: [cx + n[0] * 4.0, fy, cz + n[1] * 4.0], target: [cx, fy, cz], source: "arena table (POS) + floor", fighters, areas })
}

/// The effects a stage starts at once (Laboratory's 12 steam vents, kind 49): a POS section's records (+0x50 count, +0x54
/// offset, 0x70 bytes: place +0x30, YXZ angles +0x40, script id +0x64) and scripts (+0x5C the first: `{id, keys, next,
/// key...}`, a key `{n, next, n x {command, value}}`). 0x20D7A0 runs a record's script on the stage's frames: command 0
/// waits `value` frames, 1 starts effect kind `value` (under 100: 0x23CAF8 at the place along its z) [V PCSX2 Laboratory
/// RAM: 0x1B37030's 12 kind-49 entries, the records with script 100001; scripts 1-13 stand still].
/// shortcut: the first key's kinds at once (Laboratory's wait 1 frame); later keys, waits, the scripts started by
/// events and the other commands (2 / 3 show or hide an object, 4) are left out; upgrade when such an arena is traced.
pub fn emitters(body: &[u8], sections: &[container::Section]) -> Vec<([f32; 3], [f32; 3], u32)> {
    let mut out = Vec::new();
    for sec in sections {
        let Some(p) = body.get(sec.offset as usize..sec.offset as usize + sec.size as usize) else { continue };
        if !p.starts_with(b"POS") { continue; }
        let u = |o: usize| p.get(o..o + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) as usize;
        let f = |o: usize| f32::from_bits(u(o) as u32);
        let (count, records, scripts) = (u(0x50), u(0x54), u(0x5C));
        // (the scripts that run from the start, ids 100000-199999 (0x20D508 gives them 100000 frames; the others wait to
        // be started): their first key's kinds)
        let mut now: Vec<(usize, Vec<u32>)> = Vec::new();
        let mut s = scripts;
        while s != 0 && s + 0x14 <= p.len() && now.len() < 1024 {
            let key = s + 0xC;
            let kinds = (0..u(key).min(64)).map(|k| key + 8 + 8 * k).filter(|&c| u(c) == 1 && u(c + 4) < 100).map(|c| u(c + 4) as u32);
            if (100_000..200_000).contains(&u(s)) {
                now.push((u(s), kinds.collect()));
            }
            s = u(s + 8);
        }
        for r in (0..count.min(4096)).map(|k| records + 0x70 * k).filter(|&r| r + 0x70 <= p.len()) {
            for &kind in now.iter().filter(|(id, _)| *id == u(r + 0x64)).flat_map(|(_, k)| k) {
                out.push(([f(r + 0x30), f(r + 0x34), f(r + 0x38)], [f(r + 0x40), f(r + 0x44), f(r + 0x48)], kind));
            }
        }
    }
    out
}

pub fn fallback_camera() -> StageCamera {
    // Fight-relative camera from an EE RAM save state (AIRPORT); a guess elsewhere.
    let eye = [-3.930f32, 1.222, 0.816];
    let f = [0.970f32, -0.234, 0.063];
    let target = [eye[0] + f[0] * 3.93, eye[1] + f[1] * 3.93, eye[2] + f[2] * 3.93];
    StageCamera { eye, target, source: "assumed (fight-relative)", fighters: None, areas: Vec::new() }
}

/// Section `n` of stage container `body` (its `sections`) as a glb, its stats and start camera; None when it is no
/// MAPTK4 model or draws nothing. `name`: the game's stage name (its estimates and measured camera). `rig`: the
/// stage's move lists, motion banks and stage index (its helicopters' and panels' motion). `prefix` names the glb's
/// nodes and materials. The stage index also identifies Force stages without a localized name.
pub fn export(body: &[u8], sections: &[container::Section], n: usize, name: Option<&str>, rig: Option<(&[u8], &[u8], usize)>, prefix: &str) -> Option<(Vec<u8>, export_stage::Stats, StageCamera)> {
    let sec = sections.get(n)?;
    let (a, b) = (sec.offset as usize, sec.offset as usize + sec.size as usize);
    if b > body.len() || !stage::is_stage(&body[a..b]) { return None; }
    let mut parsed = stage::parse(&body[a..b]);
    stage::tag_maps(&mut parsed, &body[a..b]);
    let batches = stage::place(parsed, &stage::nodes(&body[a..b]), &crate::breaks::named(body, sections));
    let mut camera = arena_camera(body, sections, &batches).unwrap_or_else(fallback_camera);
    if batches.is_empty() { return None; }
    if let Some(c) = measured_camera(name) { camera = StageCamera { fighters: camera.fighters, areas: std::mem::take(&mut camera.areas), ..c }; }
    let banks: Vec<std::ops::Range<usize>> = sections.iter()
        .filter(|x| x.size >= 16 && body.get(x.offset as usize..x.offset as usize + 4) == Some(&3u32.to_le_bytes()[..]))
        .map(|x| x.offset as usize..x.offset as usize + x.size as usize).collect();
    let dynamic: &[u16] = DYNAMIC_UV_TEXTURES.iter().find(|(n, _)| Some(*n) == name).map(|(_, t)| *t).unwrap_or(&[]);
    let streams: &[(u16, u16, usize)] = STREAMS.iter().find(|(n, _)| Some(*n) == name).map(|(_, s)| *s).unwrap_or(&[]);
    let vents = emitters(body, sections);
    let rig_motion = match rig {
        Some((mv, bk, v)) => stage_obj::rig_motions(body, sections, &stage::nodes(&body[a..b]), mv, bk, v),
        None => Default::default(),
    };
    // (the nodes of a set of type 3 (id 3xxxxxxxx in POS +0x60): 0x23E1D8 lays its one copy at the eye's x, z)
    let eye: std::collections::BTreeSet<u16> = crate::breaks::debris(body, sections).into_iter().filter(|d| d.id / 100_000_000 == 3).flat_map(|d| d.nodes).collect();
    let (glb, st) = export_stage::export(&batches, body, prefix, &banks, dynamic, streams, &vents, camera.target, &rig_motion, &eye);
    Some((glb, st, camera))
}

#[cfg(test)]
mod tests {
    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release arena_streams`: ARENA's front-row crowd plays section 11's
    /// 100 pictures and its flames their 129, each texture from its own start, as PCSX2 streams them.
    #[test]
    fn arena_streams() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let id = a.release.entry(995 + 4 * 9);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        crate::container::unkey(&mut keyed, id);
        let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("not an arena"))?;
        let (glb, _, _) = super::export(&body, &secs, 8, Some("ARENA"), None, "arena").ok_or_else(|| anyhow::anyhow!("no model"))?;
        let n = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n])?;
        let frames = |name: &str| -> Vec<u64> {
            let m = doc["materials"].as_array().into_iter().flatten().find(|m| m["name"].as_str().is_some_and(|s| s.starts_with(name)));
            m.and_then(|m| m["extras"]["ps2_frames"].as_array()).into_iter().flatten().filter_map(|f| f.as_u64()).collect()
        };
        let (b, a, d, c) = (frames("tex_64_394_"), frames("tex_96_398_"), frames("tex_320_695_"), frames("tex_352_699_"));
        assert_eq!((b.len(), a.len(), d.len(), c.len()), (100, 100, 129, 129));
        // (the lamps the metal floor reflects lie beside the flames: still)
        assert!(frames("tex_320_683_").is_empty() && frames("tex_352_711_").is_empty());
        // (the pictures in a row, each texture its own)
        assert!([&a, &b, &c, &d].iter().all(|f| f.windows(2).all(|w| w[1] == w[0] + 1)) && a[0] != b[0]);
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 image> cargo test --release parking_mirrors`: PARKING AREA's three round mirrors keep their
    /// grey disc, write it as a mask and show the reflection by that mask, in this order.
    #[test]
    fn parking_mirrors() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let id = a.release.entry(995 + 4 * 7);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        crate::container::unkey(&mut keyed, id);
        let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("not an arena"))?;
        let (glb, _, _) = super::export(&body, &secs, 8, Some("PARKING AREA"), None, "parking").ok_or_else(|| anyhow::anyhow!("no model"))?;
        let n = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n])?;
        let mut mirrors = 0;
        for mesh in doc["meshes"].as_array().into_iter().flatten() {
            // (its passes of the disc's picture and of the reflection: which, order)
            let (mut disc, mut mask, mut reflection) = (0, None, None);
            let mut by_mask = false;
            for p in mesh["primitives"].as_array().into_iter().flatten() {
                let m = &doc["materials"][p["material"].as_u64().unwrap_or(0) as usize];
                let (name, ex) = (m["name"].as_str().unwrap_or(""), &m["extras"]);
                let order = p["extras"]["ps2_order"].as_u64();
                if name.starts_with("tex_192_4084_") && ex["ps2_blend"] == "additive" {
                    if ex["ps2_alpha_only"] == true { mask = order } else { disc += 1 }
                } else if name.starts_with("tex_1376_") && ex["ps2_blend"] == "alpha" {
                    by_mask = ex["ps2_dst_alpha"] == true;
                    reflection = order;
                }
            }
            if disc > 0 {
                assert!(by_mask && mask.is_some() && mask < reflection, "{mask:?} {reflection:?}");
                mirrors += 1;
            }
        }
        assert_eq!(mirrors, 3);
        Ok(())
    }
}
