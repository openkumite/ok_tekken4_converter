//! Fighter lighting and shadow of a stage: container section 2 ("LIGHT  0.002", init 0x206b50).
//! - +0x34: u32 13, u32 count, u32 offset: light records (0x30 bytes): f32 position xyz w (mm), f32 direction
//!   xyz 0 (unit, from the surface toward the light), f32 rgb (0..1), u8 0xff, 0xff, group (+0x2e), index (+0x2f).
//! - +0x40: u32 14, u32 count, u32 offset: ambient records (0x20 bytes): position xyz w, f32 rgb (0..255), group.
//! - Group 0 lights the fighters: every frame each fighter blends the ambient and each light index 1..3 over the
//!   records with normalised 1/distance weights at its hips (0x207b80); light colours are rgb * 255.
//!   Group 4 is the shadow projection direction (0x209110, negated when y < 0).
//! - Group 3 (its lights and its ambient) lights the crowd of the arenas that have one, unblended (0x209588, by the
//!   table at PAL 0x2C6D80: AIRPORT, MALL, SHINJUKU, BEACH, UNDERGROUND).
//! - Lighting (VU1, per vertex): colour = ambient + sum rgb_i max(0, n.d_i), texture * colour / 128.
//! - Shadow darkness per stage: s16 table 0x2daf70 (TEXA.TA1 of the shadow texture), alpha = value / 128.
use serde_json::{Value, json};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;

fn f32_(b: &[u8], o: usize) -> f32 { f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn r3(v: [f32; 3], k: f32) -> [f32; 3] { v.map(|x| (x * k * 10000.0).round() / 10000.0) }

/// Shadow water fade of BEACH (5) and JUNGLE (3): a shoreline polyline (vec4 records x, 0, z, 1 after a
/// sentinel record) and the fade across it. BEACH: full at x <= x_s(z), none at x_s + 7 m. JUNGLE: full at
/// z >= z_s(x), none at z_s - 1 m. The fighter's own position is the reference (gp-0x6b10 is 0 statically).
pub fn water_fade(elf: &[u8], v: usize, rel: crate::index::Release) -> Option<Value> {
    let (addr, axis, fade) = match v { 5 => (0x32a2e0, "x", 7.0), 3 => (0x32a320, "z", -1.0), _ => return None };
    let o = rel.va(addr).checked_sub(VA)? + OFF;
    elf.get(o..o + 48)?;
    let pts: Vec<[f32; 2]> = (0..3).map(|i| [f32_(elf, o + 16 * i) / 1000.0, f32_(elf, o + 16 * i + 8) / 1000.0]).collect();
    pts.iter().flatten().all(|x| x.is_finite() && x.abs() < 100.0).then(|| json!({"points": pts, "axis": axis, "fade": fade}))
}

/// Per-stage shadow darkness (alpha 0..1).
pub fn darkness(elf: &[u8], v: usize, rel: crate::index::Release) -> Option<f32> {
    let o = (rel.va(0x2daf70) + 2 * v).checked_sub(VA)? + OFF;
    elf.get(o..o + 2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 128.0)
}

/// A stage's fog (0x2534D0, per frame from 0x196940): record `v` of PAL 0x2D9940 (0x18 bytes): s16 FOGCOL r, g, b;
/// +8 near, +0x10 far (s32, cm); the fog coefficient 255 - s16 +0xC at near and 255 - s16 +0x14 at far, a line in
/// the depth (gp-0x571C slope, gp-0x5718 at 0) for the VU1's fogged batches; the GS clears to black, not FOGCOL
/// (GS dumps of Jungle and Underground). `color` 0..1, `near` / `far` m, `at_near` / `at_far` 0..255 (255 none).
/// shortcut: PAL only (no USA executable to find the table in), None elsewhere.
pub fn fog(elf: &[u8], v: usize, rel: crate::index::Release) -> Option<Value> {
    if rel != crate::index::Release::Pal { return None; }
    let r = elf.get(0x2D9940 - 0x17F000 + 0x18 * v..)?.get(..0x18)?;
    let h = |o: usize| i16::from_le_bytes([r[o], r[o + 1]]);
    let w = |o: usize| i32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]);
    Some(json!({"color": ([0, 2, 4].map(|o| f32::from(h(o)) / 255.0)), "near": w(8) as f32 / 100.0, "far": w(0x10) as f32 / 100.0,
        "at_near": 255 - h(0xC), "at_far": 255 - h(0x14)}))
}

pub fn decode(sec: &[u8], darkness: Option<f32>, shore: Option<Value>) -> Option<Value> {
    if sec.len() < 0x4c || u32_(sec, 0x34) != 13 || u32_(sec, 0x40) != 14 { return None; }
    let (n, off, na, offa) = (u32_(sec, 0x38) as usize, u32_(sec, 0x3c) as usize, u32_(sec, 0x44) as usize, u32_(sec, 0x48) as usize);
    let mut lights = Vec::new();
    let mut shadow = None;
    let (mut crowd, mut crowd_ambient) = (Vec::new(), None);
    for i in 0..n.min(4096) {
        let o = off + 0x30 * i;
        let Some(r) = sec.get(o..o + 0x30) else { break };
        let pos = [f32_(r, 0), f32_(r, 4), f32_(r, 8)];
        let dir = [f32_(r, 0x10), f32_(r, 0x14), f32_(r, 0x18)];
        let rgb = [f32_(r, 0x20), f32_(r, 0x24), f32_(r, 0x28)];
        let (group, index) = (r[0x2e], r[0x2f]);
        match group {
            0 if (1..=3).contains(&index) => lights.push(json!({"pos": r3(pos, 0.001), "dir": r3(dir, 1.0), "rgb": r3(rgb, 255.0), "index": index})),
            3 => crowd.push(json!({"dir": r3(dir, 1.0), "rgb": r3(rgb, 255.0)})),
            4 if shadow.is_none() => shadow = Some(if dir[1] < 0.0 { dir.map(|x| -x) } else { dir }),
            _ => {}
        }
    }
    let mut ambient = Vec::new();
    for i in 0..na.min(4096) {
        let o = offa + 0x20 * i;
        let Some(r) = sec.get(o..o + 0x20) else { break };
        if r[0x1e] == 3 && crowd_ambient.is_none() { crowd_ambient = Some(r3([f32_(r, 0x10), f32_(r, 0x14), f32_(r, 0x18)], 1.0)); }
        if r[0x1e] != 0 { continue; }
        ambient.push(json!({"pos": r3([f32_(r, 0), f32_(r, 4), f32_(r, 8)], 0.001), "rgb": r3([f32_(r, 0x10), f32_(r, 0x14), f32_(r, 0x18)], 1.0)}));
    }
    if lights.is_empty() && ambient.is_empty() { return None; }
    let crowd = crowd_ambient.map(|a| json!({"lights": crowd, "ambient": a}));
    Some(json!({"crowd": crowd, "lights": lights, "ambient": ambient, "shadow_dir": shadow.map(|d| r3(d, 1.0)), "shadow_alpha": darkness, "shore": shore,
        "camera_rig": {"key": {"dir": [0.0, 0.5, 0.866], "rgb": 127.5}, "fills": [{"dir": [0.8497, -0.1823, -0.4947], "rgb": 63.75}, {"dir": [-0.8529, -0.1736, -0.4924], "rgb": 63.75}], "ambient": 19.2}}))
}
