//! Motion bank export:
//!  * `<bank>.t4mot` + `<bank>.json`: exact decoded channel values
//!    (i16 x 69 per frame, little endian), one record per distinct motion.
//!  * `<bank>.glb`: glTF clips on nodes named like the character bones (bone_000..),
//!    so a viewer can bind them to any exported character.
//!
//! How the game applies a frame (ELF 0x184d30 and 0x182d28):
//!  * tracks 0, 1, 6 are vectors (mm); every other track is a rotation stored as
//!    (ax, ay, angle) in 16-bit angles (65536 = 2 pi): the rotation axis is Z rotated by
//!    X(ax) then Y(ay) (VU0 RotMatrixX/Y, column 2), the quaternion is axis-angle (0x252b88).
//!  * track t (3..22) sets the local rotation of game bone TABLE[t] (halfwords at 0x2dba00);
//!    the rotation replaces the bone's local rotation. Game bone g is file bone g - 1 (the
//!    game adds a global root as bone 0, driven by track 3). Bones without a track (file 1:
//!    upper spine; 16 and 20: toes) keep their bind rotation, except the spine below.
//!  * spine (0x182e28..0x183138): the game rebuilds the lower spine (file 0) and upper spine
//!    (file 1) from points fixed in the pelvis frame (track 5) and the upper-body frame
//!    (track 4), so the twist is shared between waist and chest; see `spine`.
//!  * track 1 is the pelvis position, track 0 the forward root motion; the game negates
//!    their Z before use. Track 6 is a constant leg parameter for the game's foot IK.
//! Checked on stick figures: feet on the floor (median 28 mm) and a fighting guard.
use crate::{chr::Bone, gltf::{self, Builder}, motion};
use serde_json::json;
use std::io::Write;
use std::path::Path;

/// (track, file bone): the game's table at 0x2dba00 (game bone - 1).
const TRACK_BONE: [(usize, usize); 18] = [(4, 0), (5, 12), (7, 2), (8, 3), (9, 4), (10, 5), (11, 6), (12, 7), (13, 8), (14, 9), (15, 10), (16, 11), (17, 13), (18, 14), (19, 15), (20, 17), (21, 18), (22, 19)];

fn mul3(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut r = [[0.0f32; 3]; 3];
    for i in 0..3 { for j in 0..3 { r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum(); } }
    r
}

type V3 = [f32; 3];
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn unit(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-9); a.map(|x| x / l) }
fn apply(m: [[f32; 3]; 3], t: V3, p: V3) -> V3 { [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + t[i]) }
fn cols(x: V3, y: V3, z: V3) -> [[f32; 3]; 3] { [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]] }
fn transpose(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] { [0, 1, 2].map(|i| [m[0][i], m[1][i], m[2][i]]) }

/// The game's two-step frame build (libvu0 add/sub/normalize/inner/outer product): x from `a`,
/// y = `b` made orthogonal to x, z = x * y; then re-based on x2 = `c`: z2 = z orthogonal to x2,
/// y2 = z2 * x2. Columns (x2, y2, z2).
fn frame(a: V3, b: V3, c: V3) -> [[f32; 3]; 3] {
    let x = unit(a);
    let y = unit(sub(b, x.map(|v| v * dot(b, x))));
    let z = cross(x, y);
    let x2 = unit(c);
    let z2 = unit(sub(z, x2.map(|v| v * dot(z, x2))));
    cols(x2, cross(z2, x2), z2)
}

/// Spine as the game computes it after setting the tracks (ELF 0x182e28..0x183138):
/// pelvis M5 (file bone 12, track 5) and upper body M4 (file bone 0, track 4); constant points
/// at 0x32a520..0x32a550 (mm) and track 6's x (a point up the spine in the pelvis frame).
/// Returns (lower spine rotation replacing track 4, upper spine local rotation).
fn spine(x6: f32, [_, m4, m5]: [[[f32; 3]; 3]; 3], skel: &[Bone]) -> ([[f32; 3]; 3], [[f32; 3]; 3]) {
    let (t0, t12) = (skel[0].t, skel[12].t);
    let p0 = apply(m5, t12, [-130.0, 400.0, 0.0]);
    let p1 = apply(m5, t12, [x6, 0.0, 0.0]);
    let b = apply(m4, t0, [130.0, -400.0, 0.0]);
    let c = apply(m4, t0, [400.0, 0.0, 0.0]);
    let f1 = frame(add(b, p0), c, add(p1, c));
    let d = apply(f1, t0, [130.0, 0.0, 0.0]);
    let f2 = frame(sub(b, d), sub(c, d), sub(c, d));
    (f1, mul3(transpose(f1), f2))
}

/// Rotation matrix of a rotation track: axis = Ry(ay) Rx(ax) (0, 0, 1), angle = -a
/// (the sign that matches the game's VU0 conventions in this frame).
fn track_rot(fr: &[i16; motion::CHANNELS], t: usize) -> [[f32; 3]; 3] { rot_of(&fr[3 * t..3 * t + 3]) }

/// Each track's turn in frame `fr`.
pub fn turns(fr: &[i16; motion::CHANNELS]) -> [[[f32; 3]; 3]; 23] { std::array::from_fn(|t| track_rot(fr, t)) }

/// The turns between frames `a` and `b` at `w` (0 < w < 1) as 0x184D30 samples a fractional frame: each track's
/// quaternion slerped (0x253828: the shorter way; under 1e-5 radians apart `a`'s).
pub fn turns_between(a: &[i16; motion::CHANNELS], b: &[i16; motion::CHANNELS], w: f32) -> [[[f32; 3]; 3]; 23] {
    let quat = |v: &[i16]| {
        let k = std::f32::consts::TAU / 65536.0;
        let (ax, ay, h) = (v[0] as f32 * k, v[1] as f32 * k, -(v[2] as f32) * k / 2.0);
        let (s, c) = h.sin_cos();
        [ax.cos() * ay.sin() * s, -ax.sin() * s, ax.cos() * ay.cos() * s, c]
    };
    std::array::from_fn(|t| {
        let (p, q) = (quat(&a[3 * t..3 * t + 3]), quat(&b[3 * t..3 * t + 3]));
        let d = (0..4).map(|i| p[i] * q[i]).sum::<f32>().clamp(-1.0, 1.0);
        let th = d.abs().acos();
        let r = if th < 1e-5 {
            p
        } else {
            let (k0, k1) = (((1.0 - w) * th).sin(), (w * th).sin() * d.signum());
            [0, 1, 2, 3].map(|i| (p[i] * k0 + q[i] * k1) / th.sin())
        };
        let [x, y, z, qw] = r;
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * qw), 2.0 * (x * z + y * qw)],
            [2.0 * (x * y + z * qw), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * qw)],
            [2.0 * (x * z - y * qw), 2.0 * (y * z + x * qw), 1.0 - 2.0 * (x * x + y * y)],
        ]
    })
}

/// The turns of tracks 3, 4, 5 (global root, upper body, pelvis) as 0x1852E0 leaves them (0x185168): unless the move
/// keeps them (`keep`: its +0x28 bit 31) or the root tilts more than 45 degrees (|m11| < gp-0x7020), the root keeps only
/// track 2's yaw (0x1844D8) and hands the rest of its turn to the upper body and the pelvis.
fn roots(r: &[[[f32; 3]; 3]; 23], keep: bool) -> [[[f32; 3]; 3]; 3] {
    let (m3, m4, m5) = (r[3], r[4], r[5]);
    if keep || m3[1][1].abs() < std::f32::consts::FRAC_1_SQRT_2 {
        return [m3, m4, m5];
    }
    let r2 = r[2];
    let (s, c) = (-r2[2][0]).atan2(r2[0][0]).sin_cos();
    let y = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    let q = mul3(transpose(y), m3);
    [y, mul3(q, m4), mul3(q, m5)]
}

pub fn rot_of(v: &[i16]) -> [[f32; 3]; 3] {
    let k = std::f32::consts::TAU / 65536.0;
    let (ax, ay, a) = (v[0] as f32 * k, v[1] as f32 * k, -(v[2] as f32) * k);
    let d = [ax.cos() * ay.sin(), -ax.sin(), ax.cos() * ay.cos()];
    let (s, c) = a.sin_cos();
    let v = 1.0 - c;
    [
        [c + d[0] * d[0] * v, d[0] * d[1] * v - d[2] * s, d[0] * d[2] * v + d[1] * s],
        [d[1] * d[0] * v + d[2] * s, c + d[1] * d[1] * v, d[1] * d[2] * v - d[0] * s],
        [d[2] * d[0] * v - d[1] * s, d[2] * d[1] * v + d[0] * s, c + d[2] * d[2] * v],
    ]
}

pub fn export(bank_bytes: &[u8], bank: &motion::Bank, skel: &[Bone], dir: &Path, name: &str, fps: f32) -> anyhow::Result<(usize, usize)> {
    // distinct motions in table order, keeping alias slot lists
    let mut order: Vec<usize> = Vec::new();
    let mut aliases: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (slot, &o) in bank.offsets.iter().enumerate() {
        aliases.entry(o).or_insert_with(|| { order.push(o); vec![] }).push(slot);
    }
    let mut raw = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}.t4mot")))?);
    raw.write_all(b"T4MOT1\0\0")?;
    raw.write_all(&(order.len() as u32).to_le_bytes())?;
    raw.write_all(&(motion::CHANNELS as u32).to_le_bytes())?;
    let mut index = Vec::new();
    let mut pos = 16u64;
    let mut b = Builder::default();
    let nb = skel.len().min(21);
    let base = b.nodes.len();
    for i in 0..skel.len() {
        b.node(json!({"name": format!("bone_{i:03}")}));
    }
    for (i, bone) in skel.iter().enumerate() {
        if bone.parent >= 0 {
            let p = base + bone.parent as usize;
            b.nodes[p].as_object_mut().unwrap().entry("children").or_insert(json!([])).as_array_mut().unwrap().push(json!(base + i));
        } else {
            b.scene_roots.push(base + i);
        }
    }
    let mut total_frames = 0;
    for (n, &o) in order.iter().enumerate() {
        let m = &bank_bytes[o..];
        let f = motion::frames(m).max(1);
        total_frames += f;
        let frames: Vec<[i16; motion::CHANNELS]> = (0..f).map(|k| motion::sample(m, k)).collect();
        for fr in &frames { for v in fr { raw.write_all(&v.to_le_bytes())?; } }
        index.push(json!({"index": n, "slots": aliases[&o], "frames": f, "offset": pos}));
        pos += (f * motion::CHANNELS * 2) as u64;

        clip(&mut b, base, skel, nb, &frames, fps, &format!("motion_{n:04}"));
    }
    raw.flush()?;
    std::fs::write(dir.join(format!("{name}.json")), serde_json::to_vec(&json!({
        "format": "T4MOT1: 8-byte magic, u32 motion count, u32 channels, then per motion frames x channels i16",
        "fps": fps, "tracks": 23, "channels": motion::CHANNELS, "motions": index
    }))?)?;
    std::fs::write(dir.join(format!("{name}.glb")), b.to_glb("t4conv"))?;
    Ok((order.len(), total_frames))
}

/// Some motions of a bank as one glb (OpenKumite's pack: Tekken 4's wall reactions): the skeleton's first 21 bones
/// with their bind places and turns (mm), and each pick `(name, motion)` a clip, `motion` counted as [`export`]
/// numbers them (the bank's distinct motions in table order). None if a pick is not in the bank.
pub fn clips_glb(bank_bytes: &[u8], bank: &motion::Bank, skel: &[Bone], picks: &[(String, usize)]) -> Option<Vec<u8>> {
    let mut order: Vec<usize> = Vec::new();
    for &o in &bank.offsets {
        if !order.contains(&o) {
            order.push(o);
        }
    }
    let nb = skel.len().min(21);
    let mut b = Builder::default();
    for (i, bone) in skel.iter().enumerate().take(nb) {
        let r = gltf::quat(gltf::euler_zyx(bone.r));
        b.node(json!({"name": format!("bone_{i:03}"), "translation": bone.t, "rotation": r}));
    }
    for (i, bone) in skel.iter().enumerate().take(nb) {
        match usize::try_from(bone.parent).ok().filter(|&p| p < nb) {
            Some(p) => b.nodes[p].as_object_mut()?.entry("children").or_insert(json!([])).as_array_mut()?.push(json!(i)),
            None => b.scene_roots.push(i),
        }
    }
    for (name, n) in picks {
        let m = bank_bytes.get(*order.get(*n)?..)?;
        let frames: Vec<[i16; motion::CHANNELS]> = (0..motion::frames(m).max(1)).map(|k| motion::sample(m, k)).collect();
        clip(&mut b, 0, skel, nb, &frames, 60.0, name);
    }
    Some(b.to_glb("ok_tekken4_converter"))
}

/// A glTF clip of one motion's frames on the skeleton's nodes from `base`: both file roots take the pelvis place plus
/// the root motion (z negated like the game), the tracked bones their turns, the upper spine the game's rebuild.
pub fn clip(b: &mut Builder, base: usize, skel: &[Bone], nb: usize, frames: &[[i16; motion::CHANNELS]], fps: f32, name: &str) {
    let f = frames.len();
    let times: Vec<f32> = (0..f).map(|k| k as f32 / fps).collect();
    let t_acc = b.floats(&times, "SCALAR", true, None);
    let mut channels = Vec::new();
    let mut samplers = Vec::new();
    // pelvis position + root motion (Z negated like the game) on both file roots
    let tr: Vec<f32> = frames.iter().flat_map(|fr| [(fr[3] + fr[0]) as f32, (fr[4] + fr[1]) as f32, -((fr[5] as f32) + fr[2] as f32)]).collect();
    let tr_acc = b.floats(&tr, "VEC3", false, None);
    samplers.push(json!({"input": t_acc, "output": tr_acc, "interpolation": "LINEAR"}));
    for (i, bone) in skel.iter().enumerate().take(nb) {
        if bone.parent < 0 { channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": base + i, "path": "translation"}})); }
    }
    let turns: Vec<_> = frames.iter().map(|fr| roots(&turns(fr), false)).collect();
    let spines: Vec<_> = if nb > 12 { frames.iter().zip(&turns).map(|(fr, r)| spine(f32::from(fr[18]), *r, skel)).collect() } else { Vec::new() };
    if !spines.is_empty() {
        let q: Vec<f32> = spines.iter().flat_map(|s| gltf::quat(s.1)).collect();
        let q_acc = b.floats(&q, "VEC4", false, None);
        samplers.push(json!({"input": t_acc, "output": q_acc, "interpolation": "LINEAR"}));
        channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": base + 1, "path": "rotation"}}));
    }
    for &(t, fb) in TRACK_BONE.iter() {
        if fb >= nb { continue; }
        let q: Vec<f32> = frames.iter().enumerate().flat_map(|(k, fr)| {
            let r = if fb == 0 && !spines.is_empty() { spines[k].0 } else if t == 4 || t == 5 { turns[k][t - 3] } else { track_rot(fr, t) };
            // the global root (track 3) carries both file roots
            let r = if skel[fb].parent < 0 { mul3(turns[k][0], r) } else { r };
            gltf::quat(r)
        }).collect();
        let q_acc = b.floats(&q, "VEC4", false, None);
        samplers.push(json!({"input": t_acc, "output": q_acc, "interpolation": "LINEAR"}));
        channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": base + fb, "path": "rotation"}}));
    }
    b.animations.push(json!({"name": name, "channels": channels, "samplers": samplers}));
}

/// Hand poses as local finger rotations (glTF quaternions, x y z w) of the LEFT hand's 15 finger
/// bones (file bones 54..68: thumb, index, middle, ring, pinky x 3 joints); the right hand
/// (69..83) mirrors them per joint (0x184028): base joints (-x, y, -z, w), others (x, -y, -z, w).
/// Written as `<dir>/<name>.hands.json`.
pub fn export_hands(poses: &[Vec<i16>], dir: &Path, name: &str) -> anyhow::Result<()> {
    let list: Vec<Vec<[f32; 4]>> = poses.iter().map(|p| (0..15).map(|t| gltf::quat(rot_of(&p[3 * t..3 * t + 3]))).collect()).collect();
    std::fs::write(dir.join(format!("{name}.hands.json")), serde_json::to_vec(&json!({
        "bones_left": 54, "bones_right": 69, "default": {"left": 2, "right": 1},
        "mirror": "right = base joints (-x, y, -z, w), others (x, -y, -z, w)", "poses": list
    }))?)?;
    Ok(())
}

/// The places (mm, in the fighter's frame) of the skeleton's first 21 bones in frame `fr`, by the same tracks and
/// spine rebuild as [`clip`]'s; the game's matrices (fighter +0xF08 -> +0x18C, 0x90 each, +0x70 the place) hold them
/// turned to the facing and moved to the root, game bone g = file bone g - 1. Tracks 0 and 1 (root motion, pelvis) are
/// scaled by the character's percent `scale` / 100 (0x182CC8: +0xDB4 / +0xDB8 = the model's +0x6C, Steve 105).
pub fn pose(skel: &[Bone], fr: &[i16; motion::CHANNELS], scale: f32) -> Vec<V3> {
    let pelvis = [0, 1, 2].map(|k| (f32::from(fr[3 + k]) + f32::from(fr[k])) * scale / 100.0);
    places(skel, &locals(skel, fr, false), pelvis)
}

/// The local turns the FK 0x182D28 leaves in the bone matrices (+0x18C, the first 0x40 of each 0x90) for frame `fr`:
/// game bone 0 the global root (track 3), game bone g the file's g - 1 (its track, the spine's rebuild, or the bind);
/// `keep` the move's +0x28 bit 31 ([`roots`]).
pub fn locals(skel: &[Bone], fr: &[i16; motion::CHANNELS], keep: bool) -> Vec<[[f32; 3]; 3]> {
    locals_of(skel, &turns(fr), f32::from(fr[18]), keep)
}

/// [`locals`] of each track's turn `r` and track 6's x `x6`.
pub fn locals_of(skel: &[Bone], r: &[[[f32; 3]; 3]; 23], x6: f32, keep: bool) -> Vec<[[f32; 3]; 3]> {
    let nb = skel.len().min(21);
    let turns = roots(r, keep);
    let sp = (nb > 12).then(|| spine(x6, turns, skel));
    let own = skel.iter().enumerate().take(nb).map(|(i, bone)| {
        let tracked = TRACK_BONE.iter().find(|&&(_, fb)| fb == i).map(|&(t, _)| t);
        match (tracked, sp) {
            (Some(_), Some(s)) if i == 0 => s.0,
            (Some(t @ (4 | 5)), _) => turns[t - 3],
            (Some(t), _) => r[t],
            (None, Some(s)) if i == 1 => s.1,
            _ => gltf::euler_zyx(bone.r),
        }
    });
    std::iter::once(turns[0]).chain(own).collect()
}

/// The places of the file bones from the game bones' local turns ([`locals`]) and the pelvis place `pelvis` (tracks 0 +
/// 1): the file's roots sit on the pelvis under the global root's turn.
pub fn places(skel: &[Bone], locals: &[[[f32; 3]; 3]], pelvis: V3) -> Vec<V3> {
    let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let root = locals.first().copied().unwrap_or(id);
    let mut world: Vec<([[f32; 3]; 3], V3)> = Vec::with_capacity(locals.len());
    for (bone, &r) in skel.iter().zip(locals.iter().skip(1)) {
        let parent = usize::try_from(bone.parent).ok().and_then(|p| world.get(p).copied());
        world.push(match parent {
            Some((pr, pt)) => (mul3(pr, r), add(pt, apply(pr, [0.0; 3], bone.t))),
            // the pelvis (track 1) plus the root motion (track 0) as they are: PCSX2's matrices (Jin's stance)
            None => (mul3(root, r), pelvis),
        });
    }
    world.into_iter().map(|w| w.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_between_slerps_each_track() {
        let (mut a, mut b, mut half) = ([0i16; motion::CHANNELS], [0i16; motion::CHANNELS], [0i16; motion::CHANNELS]);
        // track 7: a tilted axis turned 0 -> 90 degrees; track 8: the same turn both ends
        (a[21..24].copy_from_slice(&[3000, -2000, 0]), b[21..24].copy_from_slice(&[3000, -2000, 16384]));
        half[21..24].copy_from_slice(&[3000, -2000, 8192]);
        for f in [&mut a, &mut b, &mut half] {
            f[24..27].copy_from_slice(&[-500, 7000, 12000]);
        }
        let (got, want) = (turns_between(&a, &b, 0.5), turns(&half));
        let off = got.iter().zip(&want).flat_map(|(g, w)| (0..9).map(move |i| (g[i / 3][i % 3] - w[i / 3][i % 3]).abs()));
        assert!(off.fold(0.0, f32::max) < 1e-5);
    }
}
