//! Animated stage objects: spectators / passers-by ("crowd") and scripted rigs (helicopters, panels).
//!
//! Every stage object is a fighter-engine object (0xf20 struct, move list, motion bank, 18-bone skeleton).
//! - Files: stage v owns the 3 entries before its container (995 + 4v): 992+4v sounds, 993+4v move lists,
//!   994+4v motion banks; move set k = section k of both.
//! - Placement: container section 4 (POS) list 3, 0x70-byte records: rotation rows (3 x 16 bytes), position
//!   +0x30 (mm, stage frame), euler +0x40, id +0x60, a +0x64 (kind: selects move set k = 0 if a = 0, 1 if
//!   a < 10, 2 if a <= 29, else 3), b +0x68 (0 = crowd model, 1 = rig), c +0x6c (crowd model index).
//!   Init 0x1ba088 / 0x1ba508. Type-1 objects (move list type 1) stand on POS list-2 point 200 + i (seen
//!   in the AIRPORT RAM snapshot; the copying code is not traced).
//! - Crowd model (container section 0, item c; 0x25b148): +4 f32 scale in percent, +0xc mesh offset,
//!   +0x70 18 bone records of 32 bytes (u16 parent, f32 translation). Mesh: VIF stream; per batch a
//!   4-qword GS header (TEX0 at qword 3) then a GIF tag and 5-qword vertices
//!   (u, v, slotA, slotB), wA*nA, wB*nB, (wA*pA, wA), (wB*pB, wB); slot = 1 + 7 * (bone - 1); the position
//!   is given in each bone's frame (bind pose: bone rotations identity). Triangle strips.
//! - Crowd texture (section 1, item c): GIF upload of a 128x160 PSMT8 image and five CT32 CLUTs (CSM1
//!   order); each batch's TEX0 picks TBP0 (block 0/32/64 = rows 0/64/128) and CBP (CLUT base + 96 + 4k).
//!   TH is 1024, so v is normalised to 1024 texels.
//! - Motion: track -> bone map proven on the AIRPORT RAM snapshot (local rotation = rot_of(track)):
//!   1<-4, 3<-9 .. 10<-16, 11<-5, 12<-17 .. 17<-22; bone 0 (object root) <- track 3 plus the
//!   pelvis offset (track 1) and root motion (track 0); bone 2 (head) <- track 7 after 8 (0x25B628),
//!   which the moves with +0x28 bit 29 turn to the fight instead (0x258878). Behaviour: move 1's transitions pick a start chain per
//!   object (random selector), command 0x8066 a random start frame; moves whose next is themselves loop.
use crate::{gltf::{self, Builder}, motion};
use serde_json::{Value, json};

fn u32_(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0) }
fn f32_(b: &[u8], o: usize) -> f32 { f32::from_bits(u32_(b, o)) }

/// game bone -> track for the 18-bone object skeleton (bone 0 = object root, 2 = head)
const BONE_TRACK: [(usize, usize); 16] = [(1, 4), (3, 9), (4, 10), (5, 11), (6, 12), (7, 13), (8, 14), (9, 15), (10, 16), (11, 5), (12, 17), (13, 18), (14, 19), (15, 20), (16, 21), (17, 22)];
/// head local rotation (row-vector) read from the AIRPORT RAM snapshot (object 2)
const HEAD_REST: [[f32; 3]; 3] = [[0.023, 0.997, 0.075], [0.0, -0.075, 0.997], [1.0, -0.023, -0.002]];

pub struct Record { pub rot: [[f32; 3]; 3], pub pos: [f32; 3], pub id: u32, pub a: u32, pub b: u32, pub c: u32 }

/// POS lists (count at 0x30 + 8j, offset at 0x34 + 8j), 0x70-byte records.
pub fn pos_lists(s: &[u8]) -> Vec<Vec<Record>> {
    (0..4).map(|j| {
        let (n, off) = (u32_(s, 0x30 + 8 * j) as usize, u32_(s, 0x34 + 8 * j) as usize);
        (0..n.min(4096)).filter_map(|k| {
            let o = off + 0x70 * k;
            (o + 0x70 <= s.len()).then(|| Record {
                rot: [0, 1, 2].map(|r| [0, 1, 2].map(|c| f32_(s, o + 16 * r + 4 * c))),
                pos: [0, 1, 2].map(|c| f32_(s, o + 0x30 + 4 * c)),
                id: u32_(s, o + 0x60), a: u32_(s, o + 0x64), b: u32_(s, o + 0x68), c: u32_(s, o + 0x6c),
            })
        }).collect()
    }).collect()
}

/// Sub-items of a crowd section: u32 count, u32 first offset, then (size, end) pairs.
fn subitems(s: &[u8]) -> Vec<&[u8]> {
    let n = u32_(s, 0) as usize;
    let mut prev = u32_(s, 4) as usize;
    let mut out = Vec::new();
    for i in 0..n.saturating_sub(1).min(256) {
        let (sz, end) = (u32_(s, 8 + 8 * i) as usize, u32_(s, 12 + 8 * i) as usize);
        if sz > 0 { if let Some(b) = s.get(prev..prev + sz) { out.push(b); } }
        prev = end;
    }
    out
}

/// Sub-items of a motion-bank / move-list set section (first offset at +4, sizes at +8 + 8i, offsets at +12 + 8i).
fn set_parts(s: &[u8]) -> Vec<&[u8]> {
    let n = u32_(s, 0) as usize;
    if n == 0 || n > 64 { return Vec::new(); }
    (0..n).filter_map(|i| {
        let o = if i == 0 { u32_(s, 4) } else { u32_(s, 12 + 8 * (i - 1)) } as usize;
        s.get(o..o + u32_(s, 8 + 8 * i) as usize)
    }).collect()
}

struct Vert { uv: [f32; 2], bone: [usize; 2], w: [f32; 2], p: [[f32; 3]; 2], n: [[f32; 3]; 2] }
struct Batch { tex0: u64, verts: Vec<Vert> }

fn mesh(m: &[u8]) -> Vec<Batch> {
    let off = u32_(m, 0xc) as usize;
    let mut out = Vec::new();
    let mut tex0 = 0u64;
    for op in crate::vif::walk(m, off, m.len()) {
        let crate::vif::Op::Unpack { kind: 0x6c, num, data, .. } = op else { continue };
        if num == 4 { tex0 = m.get(data + 48..data + 56).map(|b| u64::from_le_bytes(b.try_into().unwrap())).unwrap_or(0); continue; }
        if num <= 4 || (num - 1) % 5 != 0 { continue; }
        let mut verts = Vec::new();
        for v in 0..(num - 1) / 5 {
            let q = data + 16 + 80 * v;
            if q + 80 > m.len() { break; }
            let f = |o: usize| f32_(m, q + o);
            let v3 = |o: usize| [f(o), f(o + 4), f(o + 8)];
            let slot = |o: usize| { let s = u32_(m, q + o) as i32; if s > 0 { ((s - 1) / 7 + 1) as usize } else { usize::MAX } };
            // q0 (u, v, slotA, slotB), q1 wA*nA, q2 wB*nB, q3 (wA*pA, wA), q4 (wB*pB, wB)
            verts.push(Vert { uv: [f(0), f(4)], bone: [slot(8), slot(12)], n: [v3(16), v3(32)], p: [v3(48), v3(64)], w: [f(60), f(76)] });
        }
        out.push(Batch { tex0, verts });
    }
    out
}

/// GIF A+D / IMAGE packet walk of a crowd texture: (width, height, psm, pixel bytes, dbp) per IMAGE.
fn gif_images(t: &[u8]) -> Vec<(usize, usize, u8, &[u8], u32)> {
    let mut out = Vec::new();
    let mut regs = std::collections::HashMap::new();
    let mut o = 0;
    while o + 16 <= t.len() {
        let lo = u64::from_le_bytes(t[o..o + 8].try_into().unwrap());
        let hi = u64::from_le_bytes(t[o + 8..o + 16].try_into().unwrap());
        let _ = hi;
        let nloop = (lo & 0x7fff) as usize;
        let flg = (lo >> 58) & 3;
        let nreg = match ((lo >> 60) & 15) as usize { 0 => 16, n => n };
        o += 16;
        if flg == 0 {
            for _ in 0..nloop * nreg {
                if o + 16 > t.len() { return out; }
                let v = u64::from_le_bytes(t[o..o + 8].try_into().unwrap());
                regs.insert(t[o + 8], v);
                o += 16;
            }
            if nloop == 0 { break; }
        } else if flg == 2 {
            let (Some(&trx), Some(&bb)) = (regs.get(&0x52), regs.get(&0x50)) else { break };
            let (w, h) = ((trx & 0xfff) as usize, ((trx >> 32) & 0xfff) as usize);
            let end = (o + 16 * nloop).min(t.len());
            out.push((w, h, ((bb >> 56) & 0x3f) as u8, &t[o..end], ((bb >> 32) & 0x3fff) as u32));
            o += 16 * nloop;
        } else { break; }
    }
    out
}

/// Texture (RGBA, width, rows) for one (TBP0, CBP) pair of a crowd model, as the GS samples it.
fn crowd_texture(tex: &[u8], tbp: u32, cbp: u32) -> Option<(u32, u32, Vec<u8>)> {
    let imgs = gif_images(tex);
    let img = imgs.iter().find(|i| i.2 == 0x13)?;
    let base = img.4;
    let clut = imgs.iter().find(|i| i.2 == 0 && i.4.wrapping_sub(base) == cbp)?;
    let (w, h) = (img.0, img.1);
    let row0 = (tbp as usize * 2).min(h);
    let rows = h - row0;
    if rows == 0 || img.3.len() < w * h || clut.3.len() < 1024 { return None; }
    let mut rgba = Vec::with_capacity(w * rows * 4);
    for &ix in &img.3[row0 * w..h * w] {
        let i = ix as usize;
        let j = (i & 0xe7) | ((i & 8) << 1) | ((i & 16) >> 1);   // CSM1 CLUT order
        let c = &clut.3[4 * j..4 * j + 4];
        rgba.extend_from_slice(&[c[0], c[1], c[2], (c[3] as u32 * 2).min(255) as u8]);
    }
    Some((w as u32, rows as u32, rgba))
}

/// One crowd model as a skinned glTF (metres, bones named cb_0..cb_17 so the stage's clips bind by name).
pub fn crowd_glb(model: &[u8], tex: &[u8]) -> Option<Vec<u8>> {
    let scale = { let s = f32_(model, 4); if s.is_finite() && s > 1.0 { s / 100.0 } else { 1.0 } } * 0.001;
    let bones: Vec<(i32, [f32; 3])> = (0..18).map(|g| {
        let o = 0x70 + 32 * g;
        let p = u16::from_le_bytes([*model.get(o)?, *model.get(o + 1)?]);
        Some((if p == 0xffff { -1 } else { p as i32 }, [f32_(model, o + 4), f32_(model, o + 8), f32_(model, o + 12)]))
    }).collect::<Option<_>>()?;
    if bones.iter().enumerate().any(|(g, b)| b.0 >= g as i32) { return None; }
    // bind world translations (bind rotations are identity)
    let mut wt = vec![[0f32; 3]; 18];
    for g in 0..18 { let t = bones[g].1; wt[g] = if bones[g].0 >= 0 { let p = wt[bones[g].0 as usize]; [p[0] + t[0], p[1] + t[1], p[2] + t[2]] } else { t }; }
    let batches = mesh(model);
    if batches.is_empty() { return None; }
    let mut b = Builder { unlit: true, double_sided: true, ..Default::default() };
    let root = b.node(json!({"name": "crowd", "children": []}));
    let base = b.nodes.len();
    for (g, (_, t)) in bones.iter().enumerate() {
        let mut n = json!({"name": format!("cb_{g}"), "translation": t.map(|x| x * scale)});
        if g == 2 { n["rotation"] = json!(gltf::quat([0, 1, 2].map(|i| [HEAD_REST[0][i], HEAD_REST[1][i], HEAD_REST[2][i]]))); }
        b.node(n);
    }
    for (g, (p, _)) in bones.iter().enumerate() {
        let parent = if *p >= 0 { base + *p as usize } else { root };
        b.nodes[parent].as_object_mut().unwrap().entry("children").or_insert(json!([])).as_array_mut().unwrap().push(json!(base + g));
    }
    let ibm: Vec<f32> = wt.iter().flat_map(|t| { let mut m = [0f32; 16]; m[0] = 1.0; m[5] = 1.0; m[10] = 1.0; m[15] = 1.0; m[12] = -t[0] * scale; m[13] = -t[1] * scale; m[14] = -t[2] * scale; m }).collect();
    let ibm_acc = b.floats(&ibm, "MAT4", false, None);
    b.skins.push(json!({"joints": (base..base + 18).collect::<Vec<_>>(), "inverseBindMatrices": ibm_acc, "skeleton": base}));
    // geometry grouped by texture region (TBP0, CBP)
    let mut groups: std::collections::BTreeMap<(u32, u32), (Vec<f32>, Vec<f32>, Vec<f32>, Vec<u16>, Vec<f32>, Vec<u32>, f32)> = Default::default();
    for bt in &batches {
        let (tbp, cbp) = ((bt.tex0 & 0x3fff) as u32, ((bt.tex0 >> 37) & 0x3fff) as u32);
        let rows = 160u32.saturating_sub(tbp * 2).max(1) as f32;
        let g = groups.entry((tbp, cbp)).or_insert_with(|| (vec![], vec![], vec![], vec![], vec![], vec![], rows));
        let first = (g.0.len() / 3) as u32;
        for v in &bt.verts {
            let mut p = [0f32; 3];
            let mut n = [0f32; 3];
            for k in 0..2 {
                if v.bone[k] >= 18 { continue; }
                let t = wt[v.bone[k]];
                for i in 0..3 { p[i] += v.p[k][i] + v.w[k] * t[i]; n[i] += v.n[k][i]; }
            }
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            g.0.extend(p.map(|x| x * scale));
            g.1.extend(n.map(|x| x / l));
            g.2.extend([v.uv[0], v.uv[1] * 1024.0 / g.6]);
            g.3.extend([v.bone[0].min(17) as u16, v.bone[1].min(17) as u16, 0, 0]);
            let (wa, wb) = (if v.bone[0] < 18 { v.w[0] } else { 0.0 }, if v.bone[1] < 18 { v.w[1] } else { 0.0 });
            let s = (wa + wb).max(1e-6);
            g.4.extend([wa / s, wb / s, 0.0, 0.0]);
        }
        for i in 0..bt.verts.len().saturating_sub(2) as u32 {
            let (a, c, d) = (first + i, first + i + 1, first + i + 2);
            if i % 2 == 0 { g.5.extend([a, c, d]); } else { g.5.extend([c, a, d]); }
        }
    }
    let mut prims = Vec::new();
    for ((tbp, cbp), g) in &groups {
        if g.5.is_empty() { continue; }
        let mat = match crowd_texture(tex, *tbp, *cbp) {
            Some((w, h, rgba)) => {
                let alpha = if rgba.chunks_exact(4).any(|p| p[3] < 250) { "MASK" } else { "OPAQUE" };
                b.textured_material(&format!("crowd_{tbp}_{cbp}"), &gltf::png_bytes(w, h, &rgba), (false, false), alpha)
            }
            None => b.plain_material("crowd"),
        };
        let p = b.floats(&g.0, "VEC3", true, Some(34962));
        let n = b.floats(&g.1, "VEC3", false, Some(34962));
        let uv = b.floats(&g.2, "VEC2", false, Some(34962));
        let j = b.ushorts(&g.3, "VEC4");
        let w = b.floats(&g.4, "VEC4", false, Some(34962));
        let ix = b.indices(&g.5);
        prims.push(json!({"attributes": {"POSITION": p, "NORMAL": n, "TEXCOORD_0": uv, "JOINTS_0": j, "WEIGHTS_0": w}, "indices": ix, "material": mat}));
    }
    b.meshes.push(json!({"name": "crowd", "primitives": prims}));
    let mn = b.node(json!({"name": "crowd_mesh", "mesh": 0, "skin": 0}));
    b.nodes[root]["children"].as_array_mut().unwrap().push(json!(mn));
    b.scene_roots.push(root);
    Some(b.to_glb("t4conv"))
}

fn rot_of(v: &[i16]) -> [[f32; 3]; 3] {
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

/// The head on the spine: its two tracks in turn.
fn head(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    [0, 1, 2].map(|i| [0, 1, 2].map(|c| (0..3).map(|q| a[i][q] * b[q][c]).sum()))
}

/// Clips of one motion bank for the object skeleton (cb_0..cb_17), named m<index>. `root_scale` scales
/// the root-motion track only (7.407 on BUILDING / Stage L), metres.
pub fn clips_glb(bank_bytes: &[u8], wanted: &[usize], fps: f32) -> Option<(Vec<u8>, Vec<(usize, usize)>)> {
    let bank = motion::parse_bank(bank_bytes)?;
    let mut b = Builder::default();
    let base = b.nodes.len();
    for g in 0..18 { b.node(json!({"name": format!("cb_{g}")})); }
    b.scene_roots.extend(base..base + 18);
    let mut frames_of = Vec::new();
    for &mi in wanted {
        let Some(&o) = bank.offsets.get(mi) else { continue };
        let m = &bank_bytes[o..];
        let f = motion::frames(m).max(1);
        frames_of.push((mi, f));
        // the game samples frame counter - 1 (frame k shows sample k)
        let frames: Vec<[i16; motion::CHANNELS]> = (0..f).map(|k| motion::sample(m, k)).collect();
        let times: Vec<f32> = (0..f).map(|k| k as f32 / fps).collect();
        let t_acc = b.floats(&times, "SCALAR", true, None);
        let mut channels = Vec::new();
        let mut samplers = Vec::new();
        // object root: pelvis offset (track 1) + root motion (track 0), Z negated as for fighters; rotation track 3
        let tr: Vec<f32> = frames.iter().flat_map(|fr| [(fr[3] + fr[0]) as f32 * 0.001, (fr[4] + fr[1]) as f32 * 0.001, -((fr[5] as f32) + fr[2] as f32) * 0.001]).collect();
        let tr_acc = b.floats(&tr, "VEC3", false, None);
        samplers.push(json!({"input": t_acc, "output": tr_acc, "interpolation": "LINEAR"}));
        channels.push(json!({"sampler": 0, "target": {"node": base, "path": "translation"}}));
        for (g, t) in std::iter::once((0usize, 3usize)).chain(BONE_TRACK.iter().copied()).chain([(2, 7)]) {
            let rot = |fr: &[i16; motion::CHANNELS], t: usize| rot_of(&fr[3 * t..3 * t + 3]);
            let q: Vec<f32> = frames.iter().flat_map(|fr| gltf::quat(if g == 2 { head(rot(fr, 7), rot(fr, 8)) } else { rot(fr, t) })).collect();
            let q_acc = b.floats(&q, "VEC4", false, None);
            samplers.push(json!({"input": t_acc, "output": q_acc, "interpolation": "LINEAR"}));
            channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": base + g, "path": "rotation"}}));
        }
        b.animations.push(json!({"name": format!("m{mi}"), "channels": channels, "samplers": samplers}));
    }
    (!frames_of.is_empty()).then(|| (b.to_glb("t4conv"), frames_of))
}

/// Move graph of an object move set: (motion of each move, next move, start options of move 1).
struct Graph { motion: Vec<Option<usize>>, next: Vec<u32>, starts: Vec<(Vec<u32>, Vec<(u32, u32)>, u32, Option<u32>)>,
    /// every move's transitions: (requirements (code, param), target move)
    cancels: Vec<Vec<(Vec<(u32, u32)>, u32)>>,
    /// every move's transitions by the stick alone (0x19DEA0): (its directions held: 0x40 back, 0x80 away), target move
    sticks: Vec<Vec<(u32, u32)>> }

fn graph(s: &[u8]) -> Option<Graph> {
    let blk = |i: usize| ((u32_(s, 0xdc + 8 * i) + 0x1a0) as usize, u32_(s, 0xe0 + 8 * i) as usize);
    let (o8, n8) = blk(8);
    let (o5, n5) = blk(5);
    let (o1, _) = blk(1);
    if n8 < 2 || n8 > 4096 || o8 + 52 * n8 > s.len() { return None; }
    let mv: Vec<[u32; 13]> = (0..n8).map(|i| [0; 13].map(|_| 0).iter().enumerate().map(|(k, _)| u32_(s, o8 + 52 * i + 4 * k)).collect::<Vec<_>>().try_into().unwrap()).collect();
    let motion = mv.iter().map(|m| (m[0] & 0x4000 != 0).then_some((m[0] & 0x3fff) as usize)).collect();
    let next = mv.iter().map(|m| m[4]).collect();
    // move 1's transitions: (kinds required by 0x82, (selector modulus, value), target, random start frame bound)
    let mut starts = Vec::new();
    let mut j = mv[1][3] as usize;
    while j < n5 && j < mv[1][3] as usize + 64 {
        let w: Vec<u32> = (0..5).map(|k| u32_(s, o5 + 20 * j + 4 * k)).collect();
        if w[0] == 0x8000 { starts.push((vec![], vec![], w[2], None)); break; }
        let (mut kinds, mut sel, mut rnd) = (vec![], vec![], None);
        for r in 0..16 {
            let o = o1 + 4 * (w[1] as usize + r);
            let (code, p) = (u16::from_le_bytes([s[o], s[o + 1]]) as u32, u16::from_le_bytes([s[o + 2], s[o + 3]]) as u32);
            if code == 0x107 && p == 0 { break; }
            match code { 0x82 => kinds.push(p), 0xbc..=0xc1 => sel.push((code - 0xbc + 2, p)), 0x8066 => rnd = Some(p), _ => {} }
        }
        let unconditional = sel.is_empty() && kinds.is_empty() && w[0] == 0;
        starts.push((kinds, sel, w[2], rnd));
        if unconditional { break; }
        j += 1;
    }
    let req = |w1: usize| -> Vec<(u32, u32)> {
        let mut r = Vec::new();
        for k in 0..16 {
            let o = o1 + 4 * (w1 + k);
            if o + 4 > s.len() { break; }
            let (code, p) = (u16::from_le_bytes([s[o], s[o + 1]]) as u32, u16::from_le_bytes([s[o + 2], s[o + 3]]) as u32);
            if code == 0x107 && p == 0 { break; }
            r.push((code, p));
        }
        r
    };
    let cancels = mv.iter().map(|m| {
        let mut out = Vec::new();
        let mut j = m[3] as usize;
        while j < n5 && out.len() < 64 {
            let (w0, w1, w2) = (u32_(s, o5 + 20 * j), u32_(s, o5 + 20 * j + 4), u32_(s, o5 + 20 * j + 8));
            if w0 == 0x8000 { break; }
            out.push((req(w1 as usize), w2));
            j += 1;
        }
        out
    }).collect();
    let sticks = mv.iter().map(|m| {
        let own = (0..64).map_while(|k| {
            let o = o5 + 20 * (m[3] as usize + k);
            (m[3] as usize + k < n5 && o + 20 <= s.len() && u32_(s, o) != 0x8000).then(|| (u32_(s, o) >> 16 & 0xf0, u32_(s, o + 8)))
        });
        own.filter(|t| t.0 != 0).collect()
    }).collect();
    Some(Graph { motion, next, starts, cancels, sticks })
}

/// How a spectator of the given moves gives way to the fight (types 1 and 2, whose stick 0x254AE0 holds back or away
/// as a fighter comes near): the motions of its step back, each held on to the next (the last again), and of its run
/// away in order, with the one of them that goes on while the stick is held. None for one who stays.
fn dodge(gr: &Graph, moves: &[u32]) -> Option<Value> {
    let to = |m: u32, stick: u32| gr.sticks.get(m as usize)?.iter().find(|t| t.0 == stick).map(|t| t.1);
    let motion = |m: &u32| gr.motion.get(*m as usize).copied().flatten();
    let first = |stick: u32| moves.iter().find_map(|&m| to(m, stick));
    let mut back = vec![first(0x40)?];
    while let Some(m) = to(*back.last()?, 0x40).filter(|m| !back.contains(m) && back.len() < 8) {
        back.push(m);
    }
    let away = chain_moves(gr, first(0x80)?);
    let hold = away.iter().position(|&m| to(m, 0x80) == Some(m));
    let motions = |v: &[u32]| v.iter().map(motion).collect::<Option<Vec<usize>>>();
    Some(json!({"back": motions(&back)?, "away": motions(&away)?, "hold": hold}))
}

/// Reaction chains reachable from the given moves: transitions requiring 0x83 (global cheer flag, set by the game
/// around round end; meaning not traced) and 0x1a / 0x1b (a fighter within p mm, with 0x68 = that fighter's move
/// flag): (cheer alternatives, flinch alternatives, flinch distance mm). An alternative is a motion list; the move
/// then returns to move 1 (next 0x8001), which picks a new start chain.
fn reactions(gr: &Graph, moves: &[u32]) -> (Vec<Vec<usize>>, Vec<Vec<usize>>, u32) {
    let follow = |start: u32| -> Vec<usize> {
        let (mut seq, mut m) = (Vec::<u32>::new(), start);
        while (m as usize) < gr.next.len() && !seq.contains(&m) && seq.len() < 16 {
            seq.push(m);
            let n = gr.next[m as usize];
            if n & 0x8000 != 0 { break; }
            m = n;
        }
        seq.iter().filter_map(|&x| gr.motion[x as usize]).collect()
    };
    let alts = |target: u32| -> Vec<Vec<usize>> {
        let Some(c) = gr.cancels.get(target as usize) else { return vec![] };
        // random branches (requirement 0xbb only) right after the reaction's first move
        let mut picks: Vec<u32> = c.iter().filter(|(r, _)| !r.is_empty() && r.iter().all(|x| x.0 == 0xbb)).map(|x| x.1).collect();
        picks.sort_unstable(); picks.dedup();
        let head: Vec<usize> = gr.motion.get(target as usize).copied().flatten().into_iter().collect();
        if picks.is_empty() { return vec![follow(target)].into_iter().filter(|v| !v.is_empty()).collect(); }
        picks.into_iter().map(|p| head.iter().copied().chain(follow(p)).collect::<Vec<_>>()).filter(|v| !v.is_empty()).collect()
    };
    let (mut cheer, mut flinch, mut dist) = (None, None, 0);
    for &m in moves {
        for (r, t) in gr.cancels.get(m as usize).into_iter().flatten() {
            if cheer.is_none() && r.iter().any(|x| x.0 == 0x83) { cheer = Some(*t); }
            if flinch.is_none() { if let Some(x) = r.iter().find(|x| x.0 == 0x1a || x.0 == 0x1b) { flinch = Some(*t); dist = x.1; } }
        }
    }
    (cheer.map(alts).unwrap_or_default(), flinch.map(alts).unwrap_or_default(), dist)
}

/// Moves of a start chain (same walk as `chains`).
fn chain_moves(gr: &Graph, to: u32) -> Vec<u32> {
    let (mut seq, mut m) = (Vec::<u32>::new(), to);
    while (m as usize) < gr.next.len() && !seq.contains(&m) && seq.len() < 64 {
        seq.push(m);
        let n = gr.next[m as usize];
        if n & 0x8000 != 0 { break; }
        m = n;
    }
    seq
}

/// Start chains for kind `a`: [(motions in order, index where the loop restarts, random start frame bound)].
fn chains(gr: &Graph, a: u32) -> Vec<(Vec<usize>, Option<usize>, u32)> {
    let mut out = Vec::new();
    for (kinds, sel, to, rnd) in &gr.starts {
        if !kinds.is_empty() && !kinds.contains(&a) { continue; }
        // the first transition without a random selector that applies is the last option the game can reach
        let last = sel.is_empty();
        let (mut seq, mut m) = (Vec::<u32>::new(), *to);
        let mut loop_at = None;
        while (m as usize) < gr.next.len() && seq.len() < 64 {
            if let Some(p) = seq.iter().position(|&x| x == m) { loop_at = Some(p); break; }
            seq.push(m);
            let n = gr.next[m as usize];
            if n & 0x8000 != 0 { break; }
            m = n;
        }
        let mots: Vec<usize> = seq.iter().filter_map(|&x| gr.motion[x as usize]).collect();
        if mots.is_empty() { if last { break; } continue; }
        // loop index in motion order (moves without a motion are skipped)
        let li = loop_at.map(|p| seq[..p].iter().filter(|&&x| gr.motion[x as usize].is_some()).count());
        out.push((mots, li, rnd.unwrap_or(0)));
        if last { break; }
    }
    out
}

/// Crowd objects of one stage: writes the model and clip GLBs into `dir` (file names prefixed by `name`)
/// and returns the placement list for the manifest.
/// `save(file, bytes)` writes a file of `stages/`.
pub fn export_crowd(container: &[u8], sections: &[crate::container::Section], moves: &[u8], banks: &[u8], save: &mut dyn FnMut(&str, Vec<u8>) -> anyhow::Result<()>, name: &str) -> anyhow::Result<Option<Value>> {
    let sec = |d: &'_ [u8], secs: &[crate::container::Section], k: usize| -> Option<Vec<u8>> { let s = secs.get(k)?; d.get(s.offset as usize..(s.offset + s.size) as usize).map(|x| x.to_vec()) };
    let (Some(s4), Some(s0), Some(s1)) = (sec(container, sections, 4), sec(container, sections, 0), sec(container, sections, 1)) else { return Ok(None) };
    let lists = pos_lists(&s4);
    let (Some(points), Some(objs)) = (lists.get(2), lists.get(3)) else { return Ok(None) };
    let models = subitems(&s0);
    let texs = subitems(&s1);
    let msecs = crate::container::parse(moves, 0).or_else(|| raw_sections(moves));
    let bsecs = crate::container::parse(banks, 0).or_else(|| raw_sections(banks));
    let (Some(msecs), Some(bsecs)) = (msecs, bsecs) else { return Ok(None) };
    let set_index = |a: u32| if a == 0 { 0 } else if a < 10 { 1 } else if a <= 29 { 2 } else { 3 };
    let mut out = Vec::new();
    let mut used_models = std::collections::BTreeSet::new();
    let mut wanted: std::collections::BTreeMap<usize, std::collections::BTreeSet<usize>> = Default::default();
    // (0x1A84E0: start area K's spots, POS list 2's 200 + 50 K .., given in order to the objects of types 1 and 2)
    let areas: Vec<Vec<&Record>> = (0..5).map(|k| points.iter().filter(|p| (200 + 50 * k..250 + 50 * k).contains(&p.id)).collect()).collect();
    let mut placed = 0;
    for r in objs.iter().filter(|r| r.b == 0) {
        let k = set_index(r.a);
        let Some(ms) = sec(moves, &msecs, k) else { continue };
        let mset = ms;   // the move list is the whole section (type u16 at +0, blocks at +0xdc)
        let typ = u16::from_le_bytes([mset[0], mset[1]]);
        if typ == 6 || !(1..=5).contains(&typ) { continue; }   // Tekken Force enemies are gameplay, not ambient
        let Some(gr) = graph(&mset) else { continue };
        let ch = chains(&gr, r.a);
        if ch.is_empty() || (r.c as usize) >= models.len() { continue; }
        let (mut pos, mut rot) = (r.pos, r.rot);
        let mut spots = Value::Null;
        if typ < 3 {
            let own: Vec<Option<&Record>> = areas.iter().map(|a| a.get(placed).copied()).collect();
            if let Some(p) = own[0] { pos = p.pos; rot = p.rot; }
            if own.iter().any(Option::is_some) {
                spots = own.iter().map(|p| p.map(|p| p.pos.map(|x| x * 0.001))).collect::<Vec<_>>().into();
            }
            placed += 1;
        }
        used_models.insert(r.c as usize);
        for c in &ch { wanted.entry(k).or_default().extend(c.0.iter().copied()); }
        // reactions reachable from any of this object's start chains
        let moves: Vec<u32> = gr.starts.iter().filter(|st| st.0.is_empty() || st.0.contains(&r.a)).flat_map(|st| chain_moves(&gr, st.2)).collect();
        let (cheer, flinch, dist) = reactions(&gr, &moves);
        for v in cheer.iter().chain(flinch.iter()) { wanted.entry(k).or_default().extend(v.iter().copied()); }
        let dodge = if typ < 3 { dodge(&gr, &moves) } else { None };
        for v in ["back", "away"].iter().filter_map(|k| dodge.as_ref()?.get(k)?.as_array()) { wanted.entry(k).or_default().extend(v.iter().filter_map(Value::as_u64).map(|m| m as usize)); }
        // row-vector rotation rows -> glTF (column) rotation = transpose
        let q = gltf::quat([0, 1, 2].map(|i| [rot[0][i], rot[1][i], rot[2][i]]));
        out.push(json!({"model": r.c, "set": k, "type": typ, "position": pos.map(|x| x * 0.001), "rotation": q, "spots": spots,
            "chains": ch.iter().map(|c| json!({"motions": c.0, "loop": c.1, "random_start": c.2})).collect::<Vec<_>>(),
            "dodge": dodge, "cheer": cheer, "flinch": flinch, "flinch_m": dist as f32 * 0.001}));
    }
    if out.is_empty() { return Ok(None); }
    let mut model_files = serde_json::Map::new();
    for &c in &used_models {
        let Some(glb) = crowd_glb(models[c], texs.get(c).copied().unwrap_or(&[])) else { continue };
        let file = format!("{name}_crowd_m{c}.glb");
        save(&file, glb)?;
        model_files.insert(c.to_string(), format!("stages/{file}").into());
    }
    let mut clip_files = serde_json::Map::new();
    for (k, mots) in &wanted {
        let Some(bs) = sec(banks, &bsecs, *k) else { continue };
        let Some(bank) = set_parts(&bs).first().map(|x| x.to_vec()) else { continue };
        let Some((glb, frames)) = clips_glb(&bank, &mots.iter().copied().collect::<Vec<_>>(), 60.0) else { continue };
        let file = format!("{name}_crowd_set{k}.glb");
        save(&file, glb)?;
        clip_files.insert(k.to_string(), json!({"file": format!("stages/{file}"), "frames": frames.into_iter().map(|(m, f)| (m.to_string(), Value::from(f))).collect::<serde_json::Map<_, _>>()}));
    }
    Ok(Some(json!({"crowd": out, "models": model_files, "clips": clip_files, "fps": 60,
        "source": "POS section 4 list 3 (b = 0), crowd models in sections 0/1, move lists and motion banks in the 2 entries before the stage; start chain and start frame are random per object as in the game"})))
}

/// Sections of an unkeyed container (u32 count, (offset, size) pairs).
fn raw_sections(d: &[u8]) -> Option<Vec<crate::container::Section>> {
    let n = u32_(d, 0) as usize;
    if n == 0 || n > 64 || 4 + 8 * n > d.len() { return None; }
    let v: Vec<_> = (0..n).map(|k| crate::container::Section { offset: u32_(d, 4 + 8 * k), size: u32_(d, 8 + 8 * k) }).collect();
    v.iter().all(|s| (s.offset + s.size) as usize <= d.len()).then_some(v)
}

/// A rig object (b = 1): POS placement, the motion frames it loops (the loop body of its start chain),
/// the root-motion scale and the rig nodes' slots: slot -> (parent slot, local translation mm).
pub struct RigMotion { pub pos: [f32; 3], pub rot: [[f32; 3]; 3], pub frames: Vec<[i16; motion::CHANNELS]>, pub scale: f32, pub slots: std::collections::BTreeMap<u16, (Option<u16>, [f32; 3])> }

/// Rig objects of a stage: rig k (k-th POS list-3 record with b = 1) is the k-th node group (ascending id).
/// The game builds each rig node as [rotation of bone `slot` | node translation if it has a parent] times
/// its parent node (or the object), 0x20e218; the object follows POS + scale x root motion (track 0, Z as
/// stored: the object keeps it negated at +0x2C and subtracts it, PCSX2 RAM on BUILDING) rotated by track 3; the root-motion scale is 200/27 on BUILDING and Stage L (gp-0x7b08).
pub fn rig_motions(container: &[u8], sections: &[crate::container::Section], nodes: &[crate::stage::Node], moves: &[u8], banks: &[u8], stage_index: usize) -> std::collections::BTreeMap<u32, RigMotion> {
    let mut out = std::collections::BTreeMap::new();
    let sec = |d: &[u8], secs: &[crate::container::Section], k: usize| -> Option<Vec<u8>> { let s = secs.get(k)?; d.get(s.offset as usize..(s.offset + s.size) as usize).map(|x| x.to_vec()) };
    let Some(s4) = sec(container, sections, 4) else { return out };
    let lists = pos_lists(&s4);
    let Some(objs) = lists.get(3) else { return out };
    let (Some(msecs), Some(bsecs)) = (raw_sections(moves), raw_sections(banks)) else { return out };
    let mut groups: Vec<u32> = nodes.iter().filter_map(|n| n.rig.map(|r| r.0)).collect();
    groups.sort_unstable(); groups.dedup();
    let set_index = |a: u32| if a == 0 { 0 } else if a < 10 { 1 } else if a <= 29 { 2 } else { 3 };
    for (k, r) in objs.iter().filter(|r| r.b == 1).enumerate() {
        let Some(&g) = groups.get(k) else { break };
        let si = set_index(r.a);
        let (Some(ms), Some(bs)) = (sec(moves, &msecs, si), sec(banks, &bsecs, si)) else { continue };
        let Some(gr) = graph(&ms) else { continue };
        let Some(ch) = chains(&gr, r.a).into_iter().next() else { continue };
        let Some(bank_bytes) = set_parts(&bs).first().map(|x| x.to_vec()) else { continue };
        let Some(bank) = motion::parse_bank(&bank_bytes) else { continue };
        let body = &ch.0[ch.1.unwrap_or(0)..];
        let mut frames = Vec::new();
        for &mi in body {
            let Some(&o) = bank.offsets.get(mi) else { continue };
            let m = &bank_bytes[o..];
            frames.extend((0..motion::frames(m).max(1)).map(|f| motion::sample(m, f)));
        }
        if frames.is_empty() { continue; }
        let mut slots = std::collections::BTreeMap::new();
        for n in nodes.iter().filter(|n| n.rig.is_some_and(|x| x.0 == g)) {
            let slot = n.rig.unwrap().1;
            let parent = n.parent.and_then(|p| nodes.get(p)).and_then(|p| p.rig.filter(|x| x.0 == g).map(|x| x.1));
            slots.insert(slot, (parent, if n.parent.is_some() { n.t_local } else { [0.0; 3] }));
        }
        let scale = if stage_index == 1 || stage_index == 11 { 200.0 / 27.0 } else { 1.0 };
        out.insert(g, RigMotion { pos: r.pos, rot: r.rot, frames, scale, slots });
    }
    out
}

/// glTF animation of a rig: object root at POS, motion root (root motion + track 3) and one node per slot
/// (bone rotation of the slot). Returns the object root node.
pub fn rig_nodes(b: &mut Builder, rm: &RigMotion, meshes: &[(u16, usize)], name: &str, scale: f32) -> usize {
    let q = gltf::quat([0, 1, 2].map(|i| [rm.rot[0][i], rm.rot[1][i], rm.rot[2][i]]));
    let obj = b.node(json!({"name": name, "translation": rm.pos.map(|x| x * scale), "rotation": q, "scale": [scale, scale, scale], "children": []}));
    let mroot = b.node(json!({"name": format!("{name}_root"), "children": []}));
    b.nodes[obj]["children"].as_array_mut().unwrap().push(json!(mroot));
    let mut slot_node = std::collections::BTreeMap::new();
    for (&slot, &(_, t)) in &rm.slots { slot_node.insert(slot, b.node(json!({"name": format!("{name}_slot{slot}"), "translation": t, "children": []}))); }
    for (&slot, &(parent, _)) in &rm.slots {
        let p = parent.and_then(|p| slot_node.get(&p).copied()).unwrap_or(mroot);
        let n = slot_node[&slot];
        b.nodes[p]["children"].as_array_mut().unwrap().push(json!(n));
    }
    for &(slot, mesh_node) in meshes {
        let p = slot_node.get(&slot).copied().unwrap_or(mroot);
        b.nodes[p]["children"].as_array_mut().unwrap().push(json!(mesh_node));
    }
    let n = rm.frames.len();
    let times: Vec<f32> = (0..n).map(|k| k as f32 / 60.0).collect();
    let t_acc = b.floats(&times, "SCALAR", true, None);
    let mut samplers = Vec::new();
    let mut channels = Vec::new();
    let s = rm.scale;
    let tr: Vec<f32> = rm.frames.iter().flat_map(|fr| [fr[0] as f32 * s, fr[1] as f32 * s, fr[2] as f32 * s]).collect();
    let tr_acc = b.floats(&tr, "VEC3", false, None);
    samplers.push(json!({"input": t_acc, "output": tr_acc, "interpolation": "LINEAR"}));
    channels.push(json!({"sampler": 0, "target": {"node": mroot, "path": "translation"}}));
    let rot = |b: &mut Builder, node: usize, t: usize, samplers: &mut Vec<Value>, channels: &mut Vec<Value>| {
        let q: Vec<f32> = rm.frames.iter().flat_map(|fr| gltf::quat(rot_of(&fr[3 * t..3 * t + 3]))).collect();
        let acc = b.floats(&q, "VEC4", false, None);
        samplers.push(json!({"input": t_acc, "output": acc, "interpolation": "LINEAR"}));
        channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": node, "path": "rotation"}}));
    };
    rot(b, mroot, 3, &mut samplers, &mut channels);
    for (&slot, &node) in &slot_node {
        if let Some(&(_, t)) = BONE_TRACK.iter().find(|(g, _)| *g == slot as usize) { rot(b, node, t, &mut samplers, &mut channels); }
    }
    b.animations.push(json!({"name": format!("{name}_motion"), "samplers": samplers, "channels": channels}));
    obj
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn the_heads_second_track_turns_first() {
        // (a quarter about x, then a quarter about y: z ends on -y by the first alone, y on x by both)
        let (a, b) = ([[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]], [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]]);
        assert_eq!(head(a, b).map(|r| r[1]), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_spectator_steps_back_and_runs_away_by_its_stick() {
        // (Airport's set 2 in small: move 1 idles; back to 2, held on to 3 and 3 again; away to 4, 5 held, 6)
        let gr = Graph {
            motion: vec![None, Some(11), Some(3), Some(4), Some(5), Some(7), Some(9)],
            next: vec![0, 1, 0x8001, 0x8001, 5, 6, 0x8001],
            starts: vec![],
            cancels: vec![],
            sticks: vec![vec![], vec![(0xf0, 1), (0x40, 2), (0x80, 4)], vec![(0x40, 3)], vec![(0x40, 3)], vec![], vec![(0x80, 5)], vec![]],
        };
        assert_eq!(dodge(&gr, &[1]), Some(json!({"back": [3, 4], "away": [5, 7, 9], "hold": 1})));
        // one no stick moves (Underground's crowd) stays
        assert_eq!(dodge(&gr, &[6]), None);
    }

    #[test]
    fn a_rigs_root_motion_keeps_its_z() {
        // (PCSX2 RAM on BUILDING: the helicopter stands at POS + scale x track 0, Z as stored)
        let mut fr = [0i16; motion::CHANNELS];
        (fr[0], fr[1], fr[2]) = (100, 200, 300);
        let rm = RigMotion { pos: [0.0; 3], rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], frames: vec![fr], scale: 2.0, slots: Default::default() };
        let mut b = Builder::default();
        rig_nodes(&mut b, &rm, &[], "h", 0.001);
        let acc = &b.accessors[b.animations[0]["samplers"][0]["output"].as_u64().unwrap_or(0) as usize];
        let off = b.views[acc["bufferView"].as_u64().unwrap_or(0) as usize]["byteOffset"].as_u64().unwrap_or(0) as usize;
        let t: Vec<f32> = b.bin[off..off + 12].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        assert_eq!(t, [200.0, 400.0, 600.0]);
    }
}
