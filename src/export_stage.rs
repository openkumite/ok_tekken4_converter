//! MAPTK4 stage geometry to a static glTF with vertex colours and textures.
//! Textures are resolved exactly from GS uploads with real VRAM addresses.
use crate::{gltf::Builder, gs, materials::{self, Materials}, stage::Batch};
use serde_json::json;
use std::collections::BTreeMap;

const RIG: u32 = 0x8000_0000;

fn qaxis(axis: [f32; 3], a: f32) -> [f32; 4] { let (s, c) = (a / 2.0).sin_cos(); [axis[0] * s, axis[1] * s, axis[2] * s, c] }
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1], a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
     a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3], a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2]]
}

/// Helicopter flight. The game moves these objects from code (no path in the stage
/// file), so the motion is authored here: the helicopter circles the fight area facing it,
/// pitched so its searchlight (slot 17, pointing forward and down in the rest pose) lands on
/// the fighters; rotors spin about their flat axis (main rotor Y, tail rotor its thinnest axis).
fn heli_animation(bld: &mut Builder, root: usize, main: usize, tail: Option<(usize, ([f32; 3], [f32; 3], [f32; 3]))>, beam: Option<([f32; 3], [f32; 3], [f32; 3])>, focus: [f32; 3], i: usize, name: &str) {
    use std::f32::consts::{PI, TAU};
    let radius = 42.0 + 22.0 * i as f32;
    let height = 17.0 + 9.0 * i as f32;
    let period = 32.0 + 14.0 * i as f32;
    let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
    // rest-pose beam elevation (negative = down), from the beam's far end
    let rest = beam.map(|b| (b.1[1].min(0.0)).atan2(b.2[2].max(1.0))).unwrap_or(-0.35);
    let n = (period * 8.0) as usize;
    let (mut ts, mut tr, mut rot) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..=n {
        let t = period * k as f32 / n as f32;
        let th = i as f32 * PI + dir * TAU * t / period;
        let bob = 0.6 * (TAU * t / 5.0).sin();
        let p = [focus[0] + radius * th.cos(), focus[1] + height + bob, focus[2] + radius * th.sin()];
        let yaw = (focus[0] - p[0]).atan2(focus[2] - p[2]);
        let want = -((p[1] - focus[1]).atan2(radius));
        let pitch = rest - want; // rotate about +X: positive tips the nose down
        let roll = -dir * 0.12;
        let q = qmul(qmul(qaxis([0.0, 1.0, 0.0], yaw), qaxis([1.0, 0.0, 0.0], pitch)), qaxis([0.0, 0.0, 1.0], roll));
        ts.push(t); tr.extend_from_slice(&p); rot.extend_from_slice(&q);
    }
    let mut channels = Vec::new();
    let mut samplers = Vec::new();
    let input = bld.floats(&ts, "SCALAR", true, None);
    let t_out = bld.floats(&tr, "VEC3", false, None);
    let r_out = bld.floats(&rot, "VEC4", false, None);
    samplers.push(json!({"input": input, "output": t_out, "interpolation": "LINEAR"}));
    channels.push(json!({"sampler": 0, "target": {"node": root, "path": "translation"}}));
    samplers.push(json!({"input": input, "output": r_out, "interpolation": "LINEAR"}));
    channels.push(json!({"sampler": 1, "target": {"node": root, "path": "rotation"}}));
    // rotors: whole revolutions per loop, keys every quarter turn (slerp-safe)
    let mut spin = |node: usize, axis: [f32; 3], rev_s: f32, bld: &mut Builder| {
        let revs = (rev_s * period).round().max(1.0);
        let keys = (revs * 4.0) as usize;
        let ts: Vec<f32> = (0..=keys).map(|k| period * k as f32 / keys as f32).collect();
        let qs: Vec<f32> = (0..=keys).flat_map(|k| qaxis(axis, -PI / 2.0 * k as f32)).collect();
        let a = bld.floats(&ts, "SCALAR", true, None);
        let b = bld.floats(&qs, "VEC4", false, None);
        samplers.push(json!({"input": a, "output": b, "interpolation": "LINEAR"}));
        channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": node, "path": "rotation"}}));
    };
    spin(main, [0.0, 1.0, 0.0], 4.0, bld);
    if let Some((node, r)) = tail {
        let e = [0, 1, 2].map(|k| r.2[k] - r.1[k]);
        let k = (0..3).min_by(|&a, &b| e[a].total_cmp(&e[b])).unwrap();
        let mut axis = [0.0; 3]; axis[k] = 1.0;
        spin(node, axis, 7.0, bld);
    }
    bld.animations.push(json!({"name": format!("{name}_flight"), "samplers": samplers, "channels": channels}));
}

/// A sliding tile's flow (stage::retile_water, retile_sand): `speed` mm a frame, wrapped over `start` .. `start` +
/// `span` (a loop of span / |speed| frames), shown only within its row's span `lo` .. `hi` (else 1 km down); keys (60 a
/// second) where a straight run starts or ends, offsets in metres from where it is placed.
fn flow_animation(bld: &mut Builder, node: usize, flow: [f32; 6], name: &str) {
    let (ts, tr) = flow_keys(flow);
    let input = bld.floats(&ts, "SCALAR", true, None);
    let output = bld.floats(&tr, "VEC3", false, None);
    bld.animations.push(json!({"name": format!("{name}_flow{node}"), "samplers": [{"input": input, "output": output, "interpolation": "LINEAR"}],
        "channels": [{"sampler": 0, "target": {"node": node, "path": "translation"}}]}));
}

/// [`flow_animation`]'s keys: times (s) and offsets (m, x y z each).
fn flow_keys([x0, lo, hi, start, span, speed]: [f32; 6]) -> (Vec<f32>, Vec<f32>) {
    let frames = (span / speed.abs()).round() as u32;
    let at = |f: u32| start + (x0 - start + speed * f as f32).rem_euclid(span);
    let shown = |f: u32| (lo..hi).contains(&at(f));
    let steady = |f: u32| f > 0 && f < frames && shown(f - 1) == shown(f) && shown(f) == shown(f + 1) && (!shown(f) || ((at(f) - at(f - 1)) * speed > 0.0 && (at(f + 1) - at(f)) * speed > 0.0));
    let (mut ts, mut tr) = (Vec::new(), Vec::new());
    for f in (0..=frames).filter(|&f| !steady(f)) {
        ts.push(f as f32 / 60.0);
        tr.extend_from_slice(&if shown(f) { [(at(f) - x0) * 0.001, 0.0, 0.0] } else { [0.0, -1000.0, 0.0] });
    }
    (ts, tr)
}

#[cfg(test)]
mod flow_tests {
    /// a full row's tile slides 15 mm a frame and wraps once a loop; a short row's hides outside its span
    #[test]
    fn flow_keys_loop() {
        let (ts, tr) = super::flow_keys([-500.0, -12500.0, 11500.0, -12500.0, 24000.0, 15.0]);
        assert_eq!((ts.len(), ts[0], ts[ts.len() - 1]), (4, 0.0, 1600.0 / 60.0));
        assert_eq!(&tr[..3], &tr[tr.len() - 3..]);
        assert!((tr[3] - 0.015 * (ts[1] * 60.0).round()).abs() < 1e-4);
        let (_, tr) = super::flow_keys([-12500.0, -2440.0, 6050.0, -12500.0, 24000.0, 15.0]);
        assert!(tr.chunks(3).any(|k| k[1] == -1000.0) && tr.chunks(3).all(|k| k[1] == -1000.0 || k[1] == 0.0));
        // (Beach's wet sand: -25 mm a frame over 60 m, hidden below its row's shore line)
        let (ts, tr) = super::flow_keys([0.0, -4754.0, f32::INFINITY, -12000.0, 60000.0, -25.0]);
        assert_eq!(ts[ts.len() - 1], 2400.0 / 60.0);
        assert!(tr.chunks(3).any(|k| k[1] == -1000.0) && tr.chunks(3).any(|k| k[0] < -0.02 && k[1] == 0.0));
    }
}

pub struct Stats { pub batches: usize, pub verts: usize, pub tris: usize, pub materials: usize, pub unresolved: usize, pub textures: Vec<crate::materials::Png>, pub overlay_dropped: usize }

/// `banks`: byte ranges of the container sections whose texture uploads are
/// resident in VRAM during a fight (texture banks, header word 3). Verified on
/// AIRPORT against a PCSX2 dump: all palettes from section 7 are in VRAM, none
/// from section 1 (an alternative set the fight does not load).
/// `dynamic`: texture addresses (file TBP) whose UVs the game generates at runtime
/// on this stage (measured from a PCSX2 capture); those layers get a flat colour.
/// `focus`: fight-area centre (metres), the point runtime objects (helicopters) circle and light.
/// `lamps`: lamp-head texture addresses that get estimated flare billboards (see main.rs).
pub fn export(batches: &[Batch], container: &[u8], name: &str, banks: &[std::ops::Range<usize>], dynamic: &[u16], lamps: &[(u16, u16)], glow_name: &str, vents: &[([f32; 3], [f32; 3], u32)], focus: [f32; 3], rig_motion: &BTreeMap<u32, crate::stage_obj::RigMotion>, eye: &std::collections::BTreeSet<u16>) -> (Vec<u8>, Stats) {
    let ups: Vec<gs::Upload> = gs::scan_uploads(container).into_iter()
        .filter(|u| banks.is_empty() || banks.iter().any(|r| r.contains(&u.data.start)))
        .collect();
    let sets = gs::vram_sets(&ups);
    let texs: Vec<gs::Tex0> = batches.iter().map(|b| b.tex0).collect();
    let mut bld = Builder::default();
    // PS2 stages are pre-lit: lighting is baked into vertex colours, no dynamic lights.
    bld.unlit = true;
    // Single-sided: VU1 culls back faces, and the facing is given by the authored
    // normals. Checked against a PCSX2 GS dump on AIRPORT: for every game triangle
    // matched to a batch (1515), "drawn" equals "front-facing when the strip triangle
    // is oriented by its vertex normals"; the raw strip winding disagrees 20% of the time.
    bld.double_sided = false;
    let _ = (&sets, &texs);
    // Texture banks are split into sub-banks (u32 count, then (offset, size) pairs);
    // sub-banks that reuse the same VRAM area are swapped in at runtime.
    let mut groups: Vec<Vec<gs::Upload>> = Vec::new();
    // sub-bank k of the texture bank belongs to MAPTK4 sub-map k (SHINJUKU: 2 and 2, JUNGLE: 3 and 3)
    let mut map_group: Vec<usize> = Vec::new();
    for r in banks {
        let w = |o: usize| container.get(r.start + o..r.start + o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
        let n = w(0).unwrap_or(0);
        let subs: Vec<std::ops::Range<usize>> = if (1..=16).contains(&n) {
            (0..n).filter_map(|k| { let (o, sz) = (w(4 + 8 * k)?, w(8 + 8 * k)?); (sz > 0 && o + sz <= r.len()).then(|| r.start + o..r.start + o + sz) }).collect()
        } else { vec![r.clone()] };
        let first = groups.len();
        let mut any = false;
        for sr in subs { let g: Vec<gs::Upload> = ups.iter().filter(|u| sr.contains(&u.data.start)).cloned().collect(); any |= !g.is_empty(); groups.push(g); }
        if any && map_group.is_empty() { map_group = (first..groups.len()).collect(); }
    }
    let rest: Vec<gs::Upload> = ups.iter().filter(|u| !groups.iter().flatten().any(|g| g.data.start == u.data.start)).cloned().collect();
    if !rest.is_empty() { groups.insert(0, rest); for g in &mut map_group { *g += 1; } }
    let mut mats = Materials::from_groups(container, &groups);

    #[derive(Default)]
    struct G { pos: Vec<f32>, nrm: Vec<f32>, uv: Vec<f32>, col: Vec<f32>, idx: Vec<u32>, first: Option<usize> }
    // Backdrop layers (sky domes, far scenery) are drawn by the game relative to the
    // camera; verified with PCSX2 captures (they only fit the frame after a shift
    // that tracks the camera). Batches reaching beyond 150 m go to a separate
    // camera-locked node; key = (material, is_backdrop).
    let mut groups: BTreeMap<(bool, u32, usize, bool, u32), G> = BTreeMap::new();
    let mut lods: BTreeMap<u32, (f32, [f32; 3])> = BTreeMap::new();
    let mut node_fx: BTreeMap<u32, (crate::stage::Fx, [f32; 3])> = BTreeMap::new();
    let mut recv_ids: std::collections::BTreeSet<u32> = Default::default();
    // (the nodes a script shows or hides: their ids, `ps2_brk`)
    let mut brks: BTreeMap<u32, u16> = BTreeMap::new();
    #[allow(clippy::type_complexity)]
    let mut billboards: Vec<([f32; 3], Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[u8; 4]>, usize, Option<(u32, f32, [f32; 3])>)> = Vec::new();
    // runtime object parts: lod id -> (pivot mm, bbox min, bbox max relative to the pivot)
    let mut rig_parts: BTreeMap<u32, ([f32; 3], [f32; 3], [f32; 3])> = BTreeMap::new();
    let mut overlay_mats: std::collections::HashMap<(usize, &'static str), usize> = Default::default();
    let mut env_scaled: std::collections::HashMap<(usize, u32), usize> = Default::default();
    let mut tris = 0;
    // Multi-pass rendering: the PS2 draws lightmap / reflection / glow passes as
    // extra batches over identical triangles (blended with ALPHA_1). Repeats become
    // overlay layers (material extras.ps2_blend) lifted along the normal.
    let mut seen: std::collections::HashMap<[[i32; 3]; 3], u32> = std::collections::HashMap::new();
    // frame-buffer alpha left by the first pass of each triangle (texel alpha x vertex alpha)
    let mut dest_alpha: std::collections::HashMap<[[i32; 3]; 3], f32> = std::collections::HashMap::new();
    let mut alpha_masks: std::collections::HashSet<[[i32; 3]; 3]> = Default::default();
    let mut planes: std::collections::HashMap<([i32; 3], i64), Vec<usize>> = std::collections::HashMap::new();
    let mut tri_rank: std::collections::HashMap<[[i32; 3]; 3], usize> = std::collections::HashMap::new();
    let mut dropped = 0usize;
    let mut sprites = 0usize;
    let mut backdrop = [0f32; 4];
    let any_fog = batches.iter().any(|b| b.fog);
    // the corners of the single additive quads (the light glows below), by how many quads hold each
    let corner = |p: [f32; 3]| p.map(|x| (x / 5.0).round() as i32);
    let mut quad_corners: std::collections::HashMap<[i32; 3], u32> = std::collections::HashMap::new();
    for b in batches.iter().filter(|b| b.blend && b.alpha & 0xCF == 0x48 && b.pos.len() == 4 && b.rig.is_none() && b.env == 0 && !b.scroll) {
        for p in &b.pos { *quad_corners.entry(corner(*p)).or_insert(0) += 1; }
    }
    for (bi, b) in batches.iter().enumerate() {
        // runtime quads (single flat quad on the map's last node, flag 0x202): not static, unless the shadow's
        // receiver (HON-MARU's floor-sized one: its +0x90 byte 1, the arena's only receiver)
        if b.runtime && !b.recv && b.pos.len() == 4 && b.pos.iter().all(|p| (p[1] - b.pos[0][1]).abs() < 50.0) { dropped += 1; continue; }
        mats.set_group(map_group.get(b.map).copied());
        // Billboard prototypes (lamp flares, light halos): a single quad centred on the
        // origin that the game scales and places at runtime from the LIGHT table. Left
        // in place they stack up as large squares at the stage origin.
        if b.pos.len() == 4 {
            let c = (0..3).map(|k| b.pos.iter().map(|p| p[k]).sum::<f32>() / 4.0).map(f32::abs).fold(0.0, f32::max);
            let r = b.pos.iter().map(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()).fold(0.0, f32::max);
            // a horizontal quad centred there is a floor panel, not a flare (LABORATORY's
            // centre floor, 4 x 3 m, was dropped by this rule)
            let flat = b.pos.iter().all(|p| (p[1] - b.pos[0][1]).abs() < 1.0);
            if c < 10.0 && r > 500.0 && !flat { sprites += 1; continue; }
        }
        // With scene nodes applied, backdrops (sky dome, horizon) are world-fixed and match
        // the game frame; no camera-locked layer is needed.
        let far = false;
        // backdrop (sky) layers keep their stored UVs: the game only scrolls them
        let mp = if dynamic.contains(&b.tex0.tbp) && !far {
            mats.flat(&mut bld, b.tex0, materials::clamp(b.clamp))
        } else {
            mats.get(&mut bld, b.tex0, materials::clamp(b.clamp), b.blend, b.test)
        };
        let (su, sv, ou, ov) = (mp.su, mp.sv, mp.ou, mp.ov);
        let mut mp = mp;
        if b.fog {
            let key = (mp.material, "fog");
            mp.material = *overlay_mats.entry(key).or_insert_with(|| bld.tagged_material(mp.material, "ps2_fog", json!(true)));
        }
        if !b.fog && !b.blend && b.env == 0 {
            // background estimate: unfogged opaque backdrop far from the arena
            let r = b.pos.iter().map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).fold(0f32, f32::max);
            if r > 40_000.0 {
                let a = mats.avg(b.tex0, materials::clamp(b.clamp));
                let vc = b.col.iter().fold([0f32; 3], |s, c| [s[0] + c[0] as f32, s[1] + c[1] as f32, s[2] + c[2] as f32]).map(|x| x / (128.0 * b.col.len().max(1) as f32));
                for k in 0..3 { backdrop[k] += a[k] * vc[k].min(2.0) * b.pos.len() as f32; }
                backdrop[3] += b.pos.len() as f32;
            }
        }
        // UV-scrolled layers (water): estimated speed, 0.15 repeat tiles per second along U
        if b.scroll && b.env == 0 {
            let key = (mp.material, "scroll");
            mp.material = *overlay_mats.entry(key).or_insert_with(|| {
                // fallback speed for scrolled batches outside an effect node; nodes with flag 0x400 carry
                // their own du, dv (page units per frame), converted with ps2_uvscale = (TW / w, TH / h)
                let m = bld.tagged_material(mp.material, "ps2_scroll", json!([0.15f32.copysign(su), 0.0]));
                bld.materials[m]["extras"]["ps2_uvscale"] = json!([su, sv]);
                m
            });
        }
        if b.env != 0 {
            let key = (mp.material, if b.env == 7 { "env7" } else { "env1" });
            mp.material = *overlay_mats.entry(key).or_insert_with(|| bld.env_material(mp.material, [su, sv, ou, ov], b.env));
            // (the VU1 program reflects about the node's turn x the normal, not normalised (0x780 / 0xA00: R = 2 (w.n) n - w),
            // so a scaled node bends R by its scale squared: Jungle's water tiles, 2/3, a PCSX2 GS dump's UVs)
            let scale = b.nrm.first().map_or(1.0, |n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt());
            if (scale - 1.0).abs() > 1e-3 {
                let s = (scale * 1e4).round() / 1e4;
                mp.material = *env_scaled.entry((mp.material, s.to_bits())).or_insert_with(|| bld.tagged_material(mp.material, "ps2_envscale", json!(s)));
            }
        }
        // PS2 blend equation of this batch (ALPHA_1: (A - B) * C + D)
        let (aa, bb, dd) = (b.alpha & 3, (b.alpha >> 2) & 3, (b.alpha >> 6) & 3);
        let mode: &'static str = if aa == 0 && bb == 2 && dd == 1 { "additive" } else if aa == 1 && bb == 2 && dd == 2 { "multiply" } else { "alpha" };
        // Light glows (plane nav and landing lights, lamp halos): single additive quads up to 8 m (SHINJUKU's lamp halos are 6.7 m)
        // with a square glow texture,
        // authored flat facing the usual fight camera; from any other angle they collapse to thin
        // slivers. Exported as camera-facing billboards (extras.ps2_billboard) with the same centre,
        // size, texture and colour.
        if b.blend && mode == "additive" && b.pos.len() == 4 && b.rig.is_none() && b.env == 0 && !b.scroll {
            let c = [0, 1, 2].map(|k| b.pos.iter().map(|p| p[k]).sum::<f32>() / 4.0);
            let ext = (0..3).map(|k| b.pos.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - b.pos.iter().map(|p| p[k]).fold(f32::MAX, f32::min)).fold(0.0, f32::max);
            // only round glow sprites (square texture crops, e.g. 32x32); light strips and shafts
            // (LABORATORY's 64x16) stay flat
            let square = bld.materials[mp.material]["name"].as_str().and_then(|n| n.rsplit('_').next())
                .and_then(|wh| wh.split_once('x')).and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                .is_some_and(|(w, h)| w == h);
            // a quad sharing an edge with another is a piece of a flat glow mesh (LABORATORY's wall glows: quads of
            // u 0-0.375 / 0.375-1 drawn flat in PCSX2), which as billboards showed their cut edges
            let piece = b.pos.iter().filter(|p| quad_corners.get(&corner(**p)).is_some_and(|&n| n > 1)).count() == 2;
            if square && ext > 1.0 && ext < 8000.0 && !piece {
                let material = *overlay_mats.entry((mp.material, mode)).or_insert_with(|| bld.overlay_material(mp.material, mode));
                billboards.push((c, b.pos.clone(), b.uv.iter().map(|uv| [uv[0] * su + ou, uv[1] * sv + ov]).collect::<Vec<_>>(), b.col.clone(), material, b.lod));
                continue;
            }
        }
        for t in 0..b.pos.len().saturating_sub(2) {
            let (a, c2, c) = if t % 2 == 0 { (t, t + 1, t + 2) } else { (t + 1, t, t + 2) };
            let (pa, pb, pc) = (b.pos[a], b.pos[c2], b.pos[c]);
            if pa == pb || pb == pc || pa == pc { continue; } // degenerate strip joints
            let q = |p: [f32; 3]| p.map(|x| (x / 5.0).round() as i32);
            let mut key = [q(pa), q(pb), q(pc)];
            key.sort_unstable();
            // Multi-pass rendering: later passes redraw the same triangle (lightmaps,
            // glows, reflections). Keep them as overlay layers with the PS2 blend mode,
            // lifted slightly along the normal so they draw on top of the base pass.
            let rep = { let e = seen.entry(key).or_insert(0); *e += 1; *e - 1 };
            let va = [a, c2, c].iter().map(|&i| (b.col[i][3] as f32 / 128.0).min(1.0)).sum::<f32>() / 3.0;
            let uses_ad = (b.alpha >> 4) & 3 == 1;
            if rep == 0 && !uses_ad { dest_alpha.insert(key, mp.alpha.min(1.0) * va); }
            // ALPHA_1 C = Ad (e.g. 0x58: Cs*Ad + Cd): weight by the alpha the base pass wrote over the same
            // triangle; a layer over other geometry (BEACH's caustic sheets above the sand) sees the opaque
            // ground's alpha, 1.0 (estimate: the destination alpha there is not captured)
            let ad = if uses_ad { dest_alpha.get(&key).copied().unwrap_or(1.0) } else { 1.0 };
            // All repeat passes are kept (the game draws them, e.g. runway light strips;
            // tiled additive layers scroll their UVs at runtime and are exported at phase 0).
            if rep > 0 { dropped += 1; }
            // Additive / multiplicative batches (lamp glows, flares, light shafts) blend even
            // on their first pass; their textures are opaque black-backed sprites.
            // Alpha-blended batches whose vertex alpha is below 1.0 (0x80) are translucent
            // layers in the game (e.g. the plane's city reflection over its silver base), so
            // they are blended too, using the vertex alpha.
            let translucent = b.blend && mode == "alpha" && b.col.iter().any(|c| c[3] < 0x7c);
            let blended_first = rep == 0 && b.blend && (mode != "alpha" || translucent);
            let material = if rep == 0 && !blended_first { mp.material } else {
                *overlay_mats.entry((mp.material, mode)).or_insert_with(|| {
                    let o = bld.overlay_material(mp.material, mode);
                    if mode == "multiply" { mats.raw_alpha(&mut bld, b.tex0, materials::clamp(b.clamp), o) } else { mats.overlay_alpha(&mut bld, b.tex0, materials::clamp(b.clamp), o) }
                })
            };
            // Alpha-only passes: an additive batch with RGB 0 adds no colour but still writes its alpha
            // (texture x vertex alpha) into the frame buffer. A later Cs*Ad+Cd pass over the same
            // triangles uses it as a mask: BEACH's wave shapes (tex 1792/1856/1920) gate its caustics.
            let zero_rgb = b.blend && mode == "additive" && b.col.iter().all(|c| c[0] == 0 && c[1] == 0 && c[2] == 0);
            let material = if zero_rgb {
                alpha_masks.insert(key);
                *overlay_mats.entry((material, "alpha_only")).or_insert_with(|| bld.tagged_material(material, "ps2_alpha_only", json!(true)))
            } else if uses_ad && b.blend && alpha_masks.contains(&key) {
                *overlay_mats.entry((material, "dst_alpha")).or_insert_with(|| bld.tagged_material(material, "ps2_dst_alpha", json!(true)))
            } else { material };
            let material = if b.z0 { *overlay_mats.entry((material, "z0")).or_insert_with(|| bld.tagged_material(material, "ps2_z0", json!(true))) } else { material };
            let material = if b.both {
                *overlay_mats.entry((material, "both")).or_insert_with(|| { let mut m = bld.materials[material].clone(); m["doubleSided"] = json!(true); bld.materials.push(m); bld.materials.len() - 1 })
            } else { material };
            let dst_masked = uses_ad && b.blend && alpha_masks.contains(&key);
            let lod_id = match (b.rig, b.lod) {
                (Some((g, slot, _)), _) => { let id = RIG | (g << 8) | slot as u32; if let Some(f) = b.fx { node_fx.insert(id, f); } id }
                (None, Some((id, dd, c))) => { lods.insert(id, (dd, c)); if let Some(b) = b.brk { brks.insert(id, b); } if let Some(f) = b.fx { node_fx.insert(id, f); } if b.recv { recv_ids.insert(id); } id }
                _ => u32::MAX,
            };
            let piv = b.rig.map(|r| r.2).unwrap_or([0.0; 3]);
            if let Some((_, _, p)) = b.rig {
                let e = rig_parts.entry(lod_id).or_insert((p, [f32::MAX; 3], [f32::MIN; 3]));
                for q in [pa, pb, pc] { for k in 0..3 { e.1[k] = e.1[k].min(q[k] - p[k]); e.2[k] = e.2[k].max(q[k] - p[k]); } }
            }
            // Horizontal faces filled from a solid-colour texture patch are base floor fills (the
            // SHINJUKU road plane 1 cm above the sidewalk paving, which the game shows as paving):
            // drawn as underlays so detailed coplanar floors cover them.
            let fill = rep == 0 && mp.uniform && {
                let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]]; let v = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                n[1].abs() > 0.95 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
            };
            let g = groups.entry((b.underlay || fill, lod_id, material, far, rep.min(1))).or_default();
            g.first.get_or_insert(bi);
            let base = (g.pos.len() / 3) as u32;
            // Coplanar opaque layers with different triangulation (marble inlays, floor
            // patterns): on the GS the later batch wins at equal depth. Lift each later
            // material on the same plane by 1 mm so the draw order survives the depth test.
            let fnrm = { let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]]; let v = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9); let n = n.map(|x| x / l);
                if n[1] < 0.0 || (n[1] == 0.0 && (n[0] < 0.0 || (n[0] == 0.0 && n[2] < 0.0))) { n.map(|x| -x) } else { n } };
            let pkey = (fnrm.map(|x| (x * 100.0).round() as i32), ((fnrm[0] * pa[0] + fnrm[1] * pa[1] + fnrm[2] * pa[2]) / 2.0).round() as i64);
            // Overlay passes (rep > 0) sit just above the plane's layers drawn so far (the top rank + 0.2 mm
            // per pass), so a later coplanar material still covers them and an earlier one does not
            // (BEACH's shallow water over its two sand layers, PCSX2: the fight area under water); a
            // pass on another plane stays there (BEACH's seabed caustics under the sand).
            let plane_rank = if rep == 0 && !blended_first {
                let list = planes.entry(pkey).or_insert_with(Vec::new);
                let r = match list.iter().position(|&m| m == mp.material) { Some(i) => i, None => { list.push(mp.material); list.len() - 1 } };
                tri_rank.insert(key, r);
                r
            } else { planes.get(&pkey).map_or(0, |l| l.len().saturating_sub(1)).max(tri_rank.get(&key).copied().unwrap_or(0)) };
            let lift = 0.2 * rep.min(4) as f32 + 1.0 * plane_rank as f32;
            for &i in &[a, c2, c] {
                let n = b.nrm[i];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let nn = if l > 1e-6 { n.map(|x| x / l) } else { [0.0, 1.0, 0.0] };
                let wp = [b.pos[i][0] + nn[0] * lift, b.pos[i][1] + nn[1] * lift, b.pos[i][2] + nn[2] * lift];
                match (b.rig, b.rig_rest) {
                    // animated rig node: back to the node's own frame (the game rebuilds its matrix every frame)
                    (Some((gid, _, _)), Some((r, t))) if rig_motion.contains_key(&gid) => {
                        let inv = inv3(r);
                        let d = [wp[0] - t[0], wp[1] - t[1], wp[2] - t[2]];
                        let row = |v: [f32; 3]| [0, 1, 2].map(|j| v[0] * inv[0][j] + v[1] * inv[1][j] + v[2] * inv[2][j]);
                        g.pos.extend_from_slice(&row(d));
                        let ln = row(nn); let l = (ln[0] * ln[0] + ln[1] * ln[1] + ln[2] * ln[2]).sqrt().max(1e-9);
                        g.nrm.extend_from_slice(&ln.map(|x| x / l));
                    }
                    _ => {
                        g.pos.extend_from_slice(&[wp[0] - piv[0], wp[1] - piv[1], wp[2] - piv[2]]);
                        g.nrm.extend_from_slice(&nn);
                    }
                }
                g.uv.extend_from_slice(&[b.uv[i][0] * su + ou, b.uv[i][1] * sv + ov]);
                // GS MODULATE: colour = texture * vc / 0x80 (0x80 = 1.0, up to ~2x), applied to
                // sRGB texels. glTF vertex colours are linear and get multiplied with linearised
                // texels, so store vc in linear space (power 2.2) to get texture * vc on screen.
                let c = b.col[i];
                let k = |v: u8| (v as f32 / 128.0).powf(2.2);
                // ALPHA C = Ad (0x58 Cs*Ad + Cd, BEACH's caustic sheets): the source alpha is not used at all
                let a = if dst_masked { 1.0 } else if (b.alpha >> 4) & 3 == 1 { ad } else { (c[3] as f32 / 128.0).min(1.0) * ad };
                g.col.extend_from_slice(&[k(c[0]), k(c[1]), k(c[2]), a]);
            }
            if crate::gltf::faces_away([pa, pb, pc], [b.nrm[a], b.nrm[c2], b.nrm[c]]) {
                g.idx.extend_from_slice(&[base + 1, base, base + 2]);
            } else {
                g.idx.extend_from_slice(&[base, base + 1, base + 2]);
            }
            tris += 1;
        }
    }

    // Texture animations (torch flames): frame sequences outside the resident banks
    let frames: Vec<gs::Upload> = gs::scan_uploads(container).into_iter()
        .filter(|u| !banks.iter().any(|r| r.contains(&u.data.start))).collect();
    let seqs = gs::frame_sequences(container, &frames);
    // 30 fps: the game advances these once per two 60 Hz fields (unmeasured)
    let animated = mats.animate(&mut bld, &seqs, 30.0);
    if animated > 0 { eprintln!("{name}: {animated} animated texture(s) from {} frame sequence(s)", seqs.len()); }

    // Fog stages: the game blends fogged batches to FOGCOL and clears to it. FOGCOL is set
    // by game code (not in the file), so it is estimated from the unfogged backdrop
    // (mean of texture x vertex colour of batches beyond 40 m); range is a guess.
    if any_fog && backdrop[3] > 0.0 {
        let c = [0, 1, 2].map(|k| (backdrop[k] / backdrop[3]).clamp(0.0, 1.0));
        bld.scene_extras = Some(json!({"ps2_fog": {"color": c, "near": 15.0, "far": 90.0, "source": "estimated from backdrop"}}));
    }
    let scale = 0.001f32;
    let (mut verts, mut nmats) = (0, 0);
    // key: (draw-distance node or u32::MAX, is_sky) -> primitives
    let mut prims: BTreeMap<(bool, u32, bool), Vec<serde_json::Value>> = BTreeMap::new();
    // Runtime objects are drawn from both sides: PCSX2 shows a helicopter's whole hull and its light beams where the
    // normals' facing culls a third of the hull and the beams' far sides (BUILDING)
    let mut both: BTreeMap<usize, usize> = BTreeMap::new();
    for (&(under, lod, mat, far, _pass), g) in &groups {
        if g.idx.is_empty() { continue; }
        let mat = if lod != u32::MAX && lod & RIG != 0 && !far {
            *both.entry(mat).or_insert_with(|| { let mut m = bld.materials[mat].clone(); m["doubleSided"] = json!(true); bld.materials.push(m); bld.materials.len() - 1 })
        } else { mat };
        nmats += 1;
        verts += g.pos.len() / 3;
        let p = bld.floats(&g.pos, "VEC3", true, Some(34962));
        let n = bld.floats(&g.nrm, "VEC3", false, Some(34962));
        let uv = bld.floats(&g.uv, "VEC2", false, Some(34962));
        let c = bld.floats(&g.col, "VEC4", false, Some(34962));
        let ix = bld.indices(&g.idx);
        let mut prim = json!({"attributes": {"POSITION": p, "NORMAL": n, "TEXCOORD_0": uv, "COLOR_0": c}, "indices": ix, "material": mat});
        // (a mask and the passes reading the frame's alpha it wrote: the GS draws them in the batches' order, Beach's sea
        // between its masks' two passes, PCSX2 GS dump t4fx16; the batches at Z 0 too: Underground's stands over its far
        // city, GS dump t4fx23)
        let ex = &bld.materials[mat]["extras"];
        if let (true, Some(first)) = (ex["ps2_alpha_only"] == true || ex["ps2_dst_alpha"] == true || ex["ps2_z0"] == true, g.first) {
            prim["extras"] = json!({"ps2_order": first});
        }
        prims.entry((under, if far { u32::MAX } else { lod }, far)).or_default().push(prim);
    }
    // Estimated lamp flares: one glow (the stage's round glow sprite) on top of each lamp-head
    // cluster, 0.3 m above its rim and about five times the lamp's size (the sprite's bright core is small), white.
    let mut flares = 0;
    let reference = if lamps.is_empty() || glow_name.is_empty() { None } else {
        billboards.iter().find(|bb| bld.materials[bb.4]["name"].as_str().is_some_and(|n| n.starts_with(glow_name))).cloned()
    };
    if let Some(r) = reference {
        let glow = r.4;
        let rext = (0..3).map(|k| r.1.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - r.1.iter().map(|p| p[k]).fold(f32::MAX, f32::min)).fold(1.0, f32::max);
        // lamp points per placed node instance (batch lod id + chunk offset), clustered within it
        let mut per: BTreeMap<(u32, usize), Vec<[f32; 3]>> = BTreeMap::new();
        for b in batches.iter().filter(|b| lamps.contains(&(b.tex0.tbp, b.tex0.cbp))) {
            per.entry((b.lod.map(|l| l.0).unwrap_or(u32::MAX), b.off)).or_default().extend(b.pos.iter().copied());
        }
        let mut seeds: Vec<[f32; 3]> = Vec::new();
        for (_, mut pts) in per { while let Some(seed) = pts.pop() {
            let mut cl = vec![seed];
            let mut i = 0;
            while i < cl.len() {
                let q = cl[i];
                let (near, far): (Vec<[f32; 3]>, Vec<[f32; 3]>) = pts.iter().partition(|p| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2) < 350.0 * 350.0);
                cl.extend(near); pts = far; i += 1;
            }
            if cl.len() < 6 { continue; }
            let lo = [0, 1, 2].map(|k| cl.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
            let hi = [0, 1, 2].map(|k| cl.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
            let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
            // bowl-sized and mounted high (AIRPORT's pillar lamps hang at ~9.4 m)
            // bowls are wide and shallow (the tall pillar fittings in between are not lamps)
            let wide = (hi[0] - lo[0]).max(hi[2] - lo[2]);
            if !(400.0..1500.0).contains(&size) || lo[1] < 6000.0 || wide < 1.2 * (hi[1] - lo[1]) { continue; }
            let c = [(lo[0] + hi[0]) / 2.0, hi[1] + 300.0, (lo[2] + hi[2]) / 2.0];
            if seeds.iter().any(|q| (q[0] - c[0]).abs() + (q[1] - c[1]).abs() + (q[2] - c[2]).abs() < 100.0) { continue; }
            seeds.push(c);
            let f = 5.0 * size / rext;
            let pos: Vec<[f32; 3]> = r.1.iter().map(|p| [c[0] + (p[0] - r.0[0]) * f, c[1] + (p[1] - r.0[1]) * f, c[2] + (p[2] - r.0[2]) * f]).collect();
            billboards.push((c, pos, r.2.clone(), vec![[0x80, 0x80, 0x80, 0x80]; 4], glow, None));
            flares += 1;
        } }
    }
    if flares > 0 { eprintln!("{name}: {flares} estimated lamp flares"); }
    // billboards: quad laid out in its own plane (edge 0-1 = x, 0-2 = y), centred on its node
    for (k, (c, pos, uv, col, material, lod)) in billboards.iter().enumerate() {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let unit = |a: [f32; 3]| { let l = dot(a, a).sqrt().max(1e-6); a.map(|x| x / l) };
        let ex = unit(sub(pos[1], pos[0]));
        let e2 = sub(pos[2], pos[0]);
        let ey = unit(sub(e2, ex.map(|x| x * dot(e2, ex))));
        // screen-up for the billboard: keep the quad's own "up" (the edge closer to world +Y)
        let flip = if ey[1] < 0.0 { -1.0 } else { 1.0 };
        let local: Vec<f32> = pos.iter().flat_map(|p| { let d = sub(*p, *c); [dot(d, ex), flip * dot(d, ey), 0.0] }).collect();
        let k22 = |v: u8| (v as f32 / 128.0).powf(2.2);
        let cols: Vec<f32> = col.iter().flat_map(|q| [k22(q[0]), k22(q[1]), k22(q[2]), (q[3] as f32 / 128.0).min(1.0)]).collect();
        let nrm: Vec<f32> = (0..4).flat_map(|_| [0.0, 0.0, 1.0]).collect();
        let uvs: Vec<f32> = uv.iter().flat_map(|t| *t).collect();
        let idx: Vec<u32> = if flip > 0.0 { vec![0, 1, 2, 1, 3, 2] } else { vec![0, 2, 1, 1, 2, 3] };
        let p = bld.floats(&local, "VEC3", true, Some(34962));
        let n = bld.floats(&nrm, "VEC3", false, Some(34962));
        let t = bld.floats(&uvs, "VEC2", false, Some(34962));
        let cc = bld.floats(&cols, "VEC4", false, Some(34962));
        let ix = bld.indices(&idx);
        bld.meshes.push(json!({"name": format!("{name}_glow{k}"), "primitives": [{"attributes": {"POSITION": p, "NORMAL": n, "TEXCOORD_0": t, "COLOR_0": cc}, "indices": ix, "material": material}]}));
        let mut node = json!({"name": format!("{name}_glow{k}"), "mesh": bld.meshes.len() - 1, "translation": [c[0] * scale, c[1] * scale, c[2] * scale], "scale": [scale, scale, scale], "extras": {"ps2_billboard": true}});
        if let Some((_, dd, cen)) = lod { node["extras"]["draw_distance"] = json!(dd * scale); node["extras"]["centre"] = json!([cen[0] * scale, cen[1] * scale, cen[2] * scale]); }
        let ni = bld.node(node);
        bld.scene_roots.push(ni);
    }
    let mut rigs: BTreeMap<u32, Vec<(u16, usize)>> = BTreeMap::new();
    for ((under, lod, far), list) in prims {
        if lod != u32::MAX && lod & RIG != 0 && !far {
            let (g, slot) = ((lod & !RIG) >> 8, (lod & 0xff) as u16);
            let p = rig_parts.get(&lod).map(|r| r.0).unwrap_or([0.0; 3]);
            bld.meshes.push(json!({"name": format!("{name}_obj{g}_slot{slot}"), "primitives": list}));
            let ni = if rig_motion.contains_key(&g) {
                // local to its slot node (mm); the rig's object node carries the metre scale
                let mut node = json!({"name": format!("{name}_obj{g}_slot{slot}_mesh"), "mesh": bld.meshes.len() - 1});
                // a slot of blended layers only fades as an effect node, by its own z (the searchlight's beams)
                let blended = list.iter().all(|p| p["material"].as_u64().is_some_and(|m| bld.materials[m as usize]["alphaMode"] == "BLEND"));
                if let (Some((f, _)), true) = (node_fx.get(&lod), blended) {
                    node["extras"] = json!({"ps2_fx": {"flags": f.flags, "a": f.a, "b": f.b, "near": f.near * scale, "far": f.far * scale, "du": f.du, "dv": f.dv, "axis": [0.0, 0.0, 1.0]}});
                }
                bld.node(node)
            } else {
                bld.node(json!({"name": format!("{name}_obj{g}_slot{slot}"), "mesh": bld.meshes.len() - 1,
                    "translation": [p[0] * scale, p[1] * scale, p[2] * scale], "scale": [scale, scale, scale]}))
            };
            rigs.entry(g).or_default().push((slot, ni));
            continue;
        }
        let label = if far { "sky".to_string() } else if lod == u32::MAX { "world".to_string() } else { format!("node{lod}") };
        let label = if under { format!("{label}_underlay") } else { label };
        bld.meshes.push(json!({"name": format!("{name}_{label}"), "primitives": list}));
        let mut node = json!({"name": format!("{name}_{label}"), "mesh": bld.meshes.len() - 1, "scale": [scale, scale, scale]});
        if far { node["extras"] = json!({"camera_locked": true}); }
        else if let Some(&(dd, c)) = lods.get(&lod) {
            // the game hides this node when the camera is farther than draw_distance (metres)
            node["extras"] = json!({"draw_distance": dd * scale, "centre": [c[0] * scale, c[1] * scale, c[2] * scale]});
            if dd <= 0.0 { node["extras"].as_object_mut().unwrap().remove("draw_distance"); }
            if let Some((f, axis)) = node_fx.get(&lod) {
                // runtime node effects (stage::Fx): scroll per frame in TEX0 page units, fades in metres
                node["extras"]["ps2_fx"] = json!({"flags": f.flags, "a": f.a, "b": f.b, "near": f.near * scale, "far": f.far * scale,
                    "du": f.du, "dv": f.dv, "axis": axis});
                if f.flags & 0x20 != 0 {
                    // (the ghost's span and floor, its x axis and origin: 0x1816EC)
                    let ex = &mut node["extras"]["ps2_fx"];
                    (ex["half"], ex["low"], ex["side"]) = (json!(f.half * scale), json!(f.low), json!(f.x));
                }
                if f.flags & 0x38 != 0 {
                    node["extras"]["ps2_fx"]["origin"] = json!([f.t[0] * scale, f.t[1] * scale, f.t[2] * scale]);
                }
                if f.flags & 0x18 != 0 {
                    // (the near fade's depths and screen radius: 0x181A70 / 0x181C04)
                    let ex = &mut node["extras"]["ps2_fx"];
                    (ex["gone"], ex["shift"], ex["gain"], ex["radius"]) = (json!(f.gone * scale), json!(f.shift * scale), json!(f.gain), json!(f.radius * scale));
                }
            }
        }
        if let (false, Some(id)) = (far, brks.get(&lod)) {
            node["extras"]["ps2_brk"] = json!(id);
            // (a set of type 3's node: kept under the eye in x and z, the engine moving it)
            if eye.contains(id) { node["extras"]["ps2_eye"] = json!(true); }
        }
        if recv_ids.contains(&lod) && !far {
            let mut ex = node.get("extras").cloned().unwrap_or(json!({}));
            ex["ps2_shadow_recv"] = json!(true);
            // (the game draws only the shadow on it: its picture never reaches the frame, PCSX2 t4eng31's Jungle GS dump
            // has no draw of its receivers' 8x8 grey, which showed as a ribbon through the floor's gaps)
            ex["ps2_shadow_only"] = json!(true);
            node["extras"] = ex;
        }
        if under {
            // drawn first without depth writes; everything else covers it
            let mut ex = node.get("extras").cloned().unwrap_or(json!({}));
            ex["ps2_underlay"] = json!(true);
            node["extras"] = ex;
        }
        let ni = bld.node(node);
        if let (false, Some((crate::stage::Fx { flow: Some(flow), .. }, _))) = (far, node_fx.get(&lod)) { flow_animation(&mut bld, ni, *flow, name); }
        bld.scene_roots.push(ni);
    }
    // The effects it starts at once (`arena::emitters`): kind, place (m), YXZ angles
    if !vents.is_empty() {
        let list: Vec<serde_json::Value> = vents.iter().map(|(p, r, kind)| json!({"kind": kind, "p": [p[0] * 0.001, p[1] * 0.001, p[2] * 0.001], "r": r})).collect();
        let mut ex = bld.scene_extras.take().unwrap_or(json!({}));
        ex["ps2_emitters"] = json!(list);
        bld.scene_extras = Some(ex);
    }
    // Smoke and steam sheets (UV-scrolled additive layers, e.g. LABORATORY's light-shaft smoke):
    // drawn from both sides. Their vertical sheets are seen from inside the shafts, and culling
    // their back faces left about half the smoke out (approximation: no header flag tells).
    for m in bld.materials.iter_mut() {
        let ex = m.get("extras").cloned().unwrap_or(json!({}));
        if ex.get("ps2_scroll").is_some() && ex.get("ps2_blend").and_then(|b| b.as_str()) == Some("additive") { m["doubleSided"] = json!(true); }
    }
    // Runtime objects: one root per object (the game moves it; the file holds its rest pose).
    let mut heli = 0;
    let mut rig_anim = 0;
    for (g, parts) in &rigs {
        if let Some(rm) = rig_motion.get(g) {
            // motion from the stage's motion bank (stage_obj::rig_motions)
            let root = crate::stage_obj::rig_nodes(&mut bld, rm, parts, &format!("{name}_obj{g}"), scale);
            bld.scene_roots.push(root);
            rig_anim += 1;
            continue;
        }
        let children: Vec<usize> = parts.iter().map(|p| p.1).collect();
        let root = bld.node(json!({"name": format!("{name}_obj{g}"), "children": children}));
        bld.scene_roots.push(root);
        let part = |slot: u16| parts.iter().find(|p| p.0 == slot).map(|p| (p.1, rig_parts[&(RIG | (g << 8) | slot as u32)]));
        // helicopter: slot 10 is a wide disc flat in Y (main rotor), slot 6 the tail rotor
        let flat_y = |r: &([f32; 3], [f32; 3], [f32; 3])| { let e = [0, 1, 2].map(|k| r.2[k] - r.1[k]); e[1] < 0.15 * e[0].min(e[2]) && e[0] > 6000.0 };
        let (Some(main), tail) = (part(10).filter(|(_, r)| flat_y(r)), part(6)) else { continue };
        heli_animation(&mut bld, root, main.0, tail.map(|t| (t.0, t.1)), part(17).map(|b| b.1), focus, heli, &format!("{name}_obj{g}"));
        heli += 1;
    }
    // What on this stage is estimated rather than read from the game data (shown in the gallery)
    let mut est: Vec<String> = Vec::new();
    let has = |k: &str, v: &str| bld.scene_extras.as_ref().and_then(|e| e.get(k)).is_some() && !v.is_empty();
    if has("ps2_fog", "x") { est.push("Fog colour and range (FOGCOL is set by game code)".into()); }
    if bld.materials.iter().any(|m| m["extras"].get("ps2_scroll").is_some()) { est.push("Scroll speed of scrolled layers outside effect nodes (0.15 tiles/s); effect nodes use the speeds stored in the stage".into()); }
    if animated > 0 { est.push("Texture animation rate (30 fps)".into()); }
    let _ = rig_anim;
    if heli > 0 { est.push(format!("Helicopter flight path ({heli} helicopter{})", if heli > 1 { "s" } else { "" })); }
    if flares > 0 { est.push(format!("Lamp flares ({flares}, runtime effect)")); }
    if !est.is_empty() {
        let mut ex = bld.scene_extras.take().unwrap_or(json!({}));
        ex["ps2_estimates"] = json!(est);
        bld.scene_extras = Some(ex);
    }
    (bld.to_glb("t4conv"), Stats { batches: batches.len(), verts, tris, materials: nmats, unresolved: mats.unresolved, textures: std::mem::take(&mut mats.pngs), overlay_dropped: dropped + sprites })
}

/// Inverse of a 3x3 matrix (rows), identity if singular.
fn inv3(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a][b] * m[c][d] - m[a][d] * m[c][b];
    let det = m[0][0] * c(1, 1, 2, 2) - m[0][1] * c(1, 0, 2, 2) + m[0][2] * c(1, 0, 2, 1);
    if det.abs() < 1e-12 { return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]; }
    let d = 1.0 / det;
    [
        [c(1, 1, 2, 2) * d, -c(0, 1, 2, 2) * d, c(0, 1, 1, 2) * d],
        [-c(1, 0, 2, 2) * d, c(0, 0, 2, 2) * d, -c(0, 0, 1, 2) * d],
        [c(1, 0, 2, 1) * d, -c(0, 0, 2, 1) * d, c(0, 0, 1, 1) * d],
    ]
}
