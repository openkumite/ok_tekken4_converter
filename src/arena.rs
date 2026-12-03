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

/// Lamp-head textures (TBP, CBP) per stage: the game draws flares over these lamps at runtime (they are
/// not in the stage file); the export adds estimated glow billboards on each lamp (AIRPORT:
/// the uplight bowls on the tent pillars).
/// Each entry: stage, lamp (TBP, CBP) list, glow material name prefix (the stage's round glow
/// sprite, also used by the plane lights).
/// Steam vents per stage: the POS section whose 0x70-byte records place them (position at +0x30,
/// euler angles at +0x40, id at +0x60) and the record ids that are vents. The game spawns the
/// steam at runtime; the gallery emits estimated puffs with the stage's smoke texture.
pub const STEAM_VENTS: &[(&str, usize, std::ops::RangeInclusive<u32>)] = &[("LABORATORY", 5, 1..=16)];

pub const LAMP_TEXTURES: &[(&str, &[(u16, u16)], &str)] = &[("AIRPORT", &[(3968, 4782)], "tex_3392_4790_0_480_47_")];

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
/// nodes and materials.
pub fn export(body: &[u8], sections: &[container::Section], n: usize, name: Option<&str>, rig: Option<(&[u8], &[u8], usize)>, prefix: &str) -> Option<(Vec<u8>, export_stage::Stats, StageCamera)> {
    let sec = sections.get(n)?;
    let (a, b) = (sec.offset as usize, sec.offset as usize + sec.size as usize);
    if b > body.len() || !stage::is_stage(&body[a..b]) { return None; }
    let mut parsed = stage::parse(&body[a..b]);
    stage::tag_maps(&mut parsed, &body[a..b]);
    let batches = stage::place(parsed, &stage::nodes(&body[a..b]));
    let mut camera = arena_camera(body, sections, &batches).unwrap_or_else(fallback_camera);
    if batches.is_empty() { return None; }
    if let Some(c) = measured_camera(name) { camera = StageCamera { fighters: camera.fighters, areas: std::mem::take(&mut camera.areas), ..c }; }
    let banks: Vec<std::ops::Range<usize>> = sections.iter()
        .filter(|x| x.size >= 16 && body.get(x.offset as usize..x.offset as usize + 4) == Some(&3u32.to_le_bytes()[..]))
        .map(|x| x.offset as usize..x.offset as usize + x.size as usize).collect();
    let dynamic: &[u16] = DYNAMIC_UV_TEXTURES.iter().find(|(n, _)| Some(*n) == name).map(|(_, t)| *t).unwrap_or(&[]);
    let (lamps, glow): (&[(u16, u16)], &str) = LAMP_TEXTURES.iter().find(|(n, _, _)| Some(*n) == name).map(|(_, t, g)| (*t, *g)).unwrap_or((&[], ""));
    let vents: Vec<([f32; 3], [f32; 3], u32)> = STEAM_VENTS.iter().find(|(n, _, _)| Some(*n) == name).and_then(|(_, si, ids)| {
        let sec = sections.get(*si)?;
        let p = body.get(sec.offset as usize..sec.offset as usize + sec.size as usize)?;
        let u = |o: usize| p.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
        let f = |o: usize| f32::from_bits(u(o));
        let (cnt, stride) = (u(0x50) as usize, u(0x54) as usize);
        Some((0..cnt).map(|k| 0x70 + stride * k).filter(|&o| ids.contains(&u(o + 0x60)))
            .map(|o| ([f(o + 0x30), f(o + 0x34), f(o + 0x38)], [f(o + 0x40), f(o + 0x44), f(o + 0x48)], u(o + 0x60))).collect())
    }).unwrap_or_default();
    let rig_motion = match rig {
        Some((mv, bk, v)) => stage_obj::rig_motions(body, sections, &stage::nodes(&body[a..b]), mv, bk, v),
        None => Default::default(),
    };
    let (glb, st) = export_stage::export(&batches, body, prefix, &banks, dynamic, lamps, glow, &vents, camera.target, &rig_motion);
    Some((glb, st, camera))
}
