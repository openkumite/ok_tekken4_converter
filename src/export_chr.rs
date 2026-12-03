//! CHRTK4 model to skinned glTF.
//!
//! Positions are stored in model space (bind pose), so inverse bind matrices
//! computed from the decoded skeleton make the rest pose exact regardless of
//! the rotation convention.
//! Vertex bone indices are 1-based slots in the bone palette of the pool's
//! DMA group (see chr::parse_groups), mapped here to skeleton bone ids.
//! Textures: the container's section 0 holds the character's VRAM image (GS
//! uploads with real addresses: a 128xN 8-bit atlas, 4-bit and 8-bit extras,
//! and the CLUTs). Each batch's TEX0 is resolved against those uploads exactly
//! (see materials.rs / gs::resolve).
use crate::{chr, gltf::{self, Builder}, gs, materials::{self, Materials}};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
#[allow(unused_imports)]
use std::collections::HashSet as _HS;

pub struct Stats { pub bones: usize, pub verts: usize, pub tris: usize, pub materials: usize, pub unresolved: usize, pub textures: Vec<crate::materials::Png> }

/// `more` adds to the glb before it is written (OpenKumite's pack: the fighter's clips), given the first bone's node.
/// `tex`: the model's own texture section (model in section k uses texture section k - 3; entries
/// with two costumes hold two texture banks over the same VRAM area, and mixing them gave Xiaoyu
/// 503 a white face and Bryan 617 a torn one).
pub fn export(model: &chr::Model, container: &[u8], name: &str, cloth: Option<&crate::cloth::Cloth>, cloth_tex: Option<std::ops::Range<usize>>, tex: Option<std::ops::Range<usize>>, more: &mut dyn FnMut(&mut Builder, usize)) -> (Vec<u8>, Stats) {
    let all = gs::scan_uploads(container);
    let own: Vec<gs::Upload> = tex.as_ref().map(|r| all.iter().filter(|u| r.contains(&u.data.start)).cloned().collect()).unwrap_or_default();
    let ups = if own.is_empty() { all.clone() } else { own };
    let sets = gs::vram_sets(&ups);
    let texs: Vec<gs::Tex0> = model.strips.iter().map(|s| s.tex0).collect();
    let mut b = Builder::default();
    // Double-sided: some surfaces face inwards by their authored normals and were culled (Paul's
    // flat-top cap left an empty dark rim; open pieces like sleeves and hair caps show their inside).
    b.double_sided = true;
    let mut mats = Materials::new(container, &sets, &texs);
    let scale = 0.001f32; // game units are millimetres
    let root = b.node(json!({"name": name, "scale": [scale, scale, scale], "children": []}));
    b.scene_roots.push(root);

    // skeleton
    let nb = model.bones.len();
    let base = b.nodes.len();
    // world matrices in dependency order (attachments may name later attachments as parents)
    let mut world: Vec<Option<gltf::M4>> = vec![None; nb];
    for _ in 0..nb {
        let mut progress = false;
        for (i, bone) in model.bones.iter().enumerate() {
            if world[i].is_some() { continue; }
            let local = gltf::trs(bone.t, gltf::euler_zyx(bone.r));
            let w = if bone.parent < 0 { Some(local) } else { world[bone.parent as usize].map(|p| gltf::mul(&p, &local)) };
            if w.is_some() { world[i] = w; progress = true; }
        }
        if !progress { break; }
    }
    let world: Vec<gltf::M4> = world.into_iter().map(|w| w.unwrap_or(gltf::trs([0.0; 3], gltf::euler_zyx([0.0; 3])))).collect();
    for (i, bone) in model.bones.iter().enumerate() {
        let r = gltf::euler_zyx(bone.r);
        let mut node = json!({"name": format!("bone_{i:03}"), "translation": bone.t, "rotation": gltf::quat(r)});
        // attachment bones (bracelets, hair chains): the game simulates chains (Lei's ponytail)
        if i >= model.first_attach { node["extras"] = json!({"ps2_attach": true, "ps2_slot": bone.slot}); }
        b.node(node);
    }
    for (i, bone) in model.bones.iter().enumerate() {
        if bone.parent >= 0 {
            let p = base + bone.parent as usize;
            b.nodes[p].as_object_mut().unwrap().entry("children").or_insert(json!([])).as_array_mut().unwrap().push(json!(base + i));
        } else {
            b.nodes[root]["children"].as_array_mut().unwrap().push(json!(base + i));
        }
    }
    let ibm: Vec<f32> = world.iter().flat_map(|m| gltf::inv_rigid(m)).collect();
    let ibm_acc = b.floats(&ibm, "MAT4", false, None);
    let skeleton_root = model.bones.iter().position(|x| x.parent < 0).map(|i| base + i).unwrap_or(base);
    b.skins.push(json!({"joints": (base..base + nb).collect::<Vec<_>>(), "inverseBindMatrices": ibm_acc, "skeleton": skeleton_root}));

    // geometry, grouped by material
    #[derive(Default)]
    struct Group { pos: Vec<f32>, nrm: Vec<f32>, uv: Vec<f32>, jnt: Vec<u16>, wgt: Vec<f32>, idx: Vec<u32>, map: HashMap<(usize, u32, u32, u32), u32>, particles: Vec<u32> }
    let mut groups: BTreeMap<usize, Group> = BTreeMap::new();
    let mut tris = 0;
    // Overlay passes (blended decals, eyes, multi-pass details) redraw identical
    // triangles. Keep them, but lift each repeat slightly along the vertex normal
    // so it renders on top of the base pass instead of z-fighting with it.
    let mut seen: HashMap<[[i32; 3]; 3], u32> = HashMap::new();
    const LIFT_MM: f32 = 0.4;
    let mut shine: HashMap<(usize, Option<(u32, u8)>, bool), usize> = HashMap::new();
    for s in &model.strips {
        let mp = mats.get(&mut b, s.tex0, materials::clamp(s.clamp), s.blend, s.test);
        let (su, sv, ou, ov) = (mp.su, mp.sv, mp.ou, mp.ov);
        // shine (additive Phong from light 1) and chrome (sphere map) are per batch
        let key = (mp.material, s.spec.map(|(k, n)| (k.to_bits(), n)), s.sphere);
        let mat = match key {
            (m, None, false) => m,
            _ => *shine.entry(key).or_insert_with(|| {
                let m = match s.spec { Some((k, n)) => b.tagged_material(mp.material, "ps2_spec", json!([k, n])), None => mp.material };
                if s.sphere { b.tagged_material(m, "ps2_sphere", json!([su, sv, ou, ov])) } else { m }
            }),
        };
        let g = groups.entry(mat).or_default();
        let pool = &model.pools[s.pool];
        let ids: Vec<u32> = s.verts.iter().map(|&(u, v, i)| {
            let k = (s.pool, i, u.to_bits(), v.to_bits());
            if let Some(&x) = g.map.get(&k) { return x; }
            let n = (g.pos.len() / 3) as u32;
            let i = i as usize;
            g.pos.extend_from_slice(&pool.pos[i]);
            let nv = pool.nrm[i];
            let l = (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt();
            g.nrm.extend_from_slice(&if l > 1e-6 { nv.map(|x| x / l) } else { [0.0, 1.0, 0.0] });
            g.uv.extend_from_slice(&[u * su + ou, v * sv + ov]);
            let w = pool.wgt[i];
            let total: f32 = w.iter().map(|x| x.max(0.0)).sum::<f32>().max(1e-6);
            for k in 0..4 {
                let wk = w[k].max(0.0) / total;
                g.wgt.push(wk);
                g.jnt.push(if wk > 0.0 { pool.bone(pool.idx[i][k]).min(nb as u16 - 1) } else { 0 });
            }
            g.map.insert(k, n);
            n
        }).collect();
        for t in 0..ids.len().saturating_sub(2) {
            let (a, c2, c) = if t % 2 == 0 { (ids[t], ids[t + 1], ids[t + 2]) } else { (ids[t + 1], ids[t], ids[t + 2]) };
            if a != c2 && c2 != c && a != c {
                let pv = |g: &Group, i: u32| [g.pos[3 * i as usize], g.pos[3 * i as usize + 1], g.pos[3 * i as usize + 2]];
                let nv = |g: &Group, i: u32| [g.nrm[3 * i as usize], g.nrm[3 * i as usize + 1], g.nrm[3 * i as usize + 2]];
                let mut key = [pv(g, a), pv(g, c2), pv(g, c)].map(|p| p.map(|x| x.round() as i32));
                key.sort_unstable();
                let rep = { let e = seen.entry(key).or_insert(0); *e += 1; *e - 1 };
                let (mut a, mut c2, mut c) = (a, c2, c);
                if rep > 0 {
                    // copy the three vertices with an offset along their normals
                    let lift = LIFT_MM * rep as f32;
                    let dup = |g: &mut Group, i: u32| -> u32 {
                        let n = (g.pos.len() / 3) as u32;
                        let (p, nn) = (pv(g, i), nv(g, i));
                        g.pos.extend_from_slice(&[p[0] + nn[0] * lift, p[1] + nn[1] * lift, p[2] + nn[2] * lift]);
                        g.nrm.extend_from_slice(&nn);
                        let (iu, iw) = (2 * i as usize, 4 * i as usize);
                        let uv = [g.uv[iu], g.uv[iu + 1]];
                        g.uv.extend_from_slice(&uv);
                        let (j, w) = ([g.jnt[iw], g.jnt[iw + 1], g.jnt[iw + 2], g.jnt[iw + 3]], [g.wgt[iw], g.wgt[iw + 1], g.wgt[iw + 2], g.wgt[iw + 3]]);
                        g.jnt.extend_from_slice(&j);
                        g.wgt.extend_from_slice(&w);
                        n
                    };
                    a = dup(g, a); c2 = dup(g, c2); c = dup(g, c);
                }
                if gltf::faces_away([pv(g, a), pv(g, c2), pv(g, c)], [nv(g, a), nv(g, c2), nv(g, c)]) {
                    g.idx.extend_from_slice(&[c2, a, c]);
                } else {
                    g.idx.extend_from_slice(&[a, c2, c]);
                }
                tris += 1;
            }
        }
    }
    // Cloth (jacket / shirt tails): each vertex where its particle rests (the PS2 writes the particle there); skinned
    // rigidly to the bone carrying it, each vertex naming its particle (the primitive's `ps2_cloth`) for the
    // engine's step to move it (the PS2's 0x1939C0 writes each particle's place and normal into its vertices).
    if let Some(cl) = cloth.filter(|c| c.bone < nb) {
        let at: Vec<[f32; 3]> = cl.rest.iter().map(|r| { let m = &world[cl.bone]; [0, 1, 2].map(|i| m[i] * r[0] + m[4 + i] * r[1] + m[8 + i] * r[2] + m[12 + i]) }).collect();
        let mut double: HashMap<usize, usize> = HashMap::new();
        // The cloth samples its own bank (the section after the CLT: an image and its palette,
        // uploaded over the same VRAM area the body bank uses): the pair whose palette is the cloth's
        // CBP (Steve's second costume's shirt is the bank's third), else the first.
        let ctex: Vec<gs::Tex0> = cl.batches.iter().map(|c| c.tex0).collect();
        let bank: Vec<gs::Upload> = cloth_tex.map(|r| all.iter().filter(|u| r.contains(&u.data.start)).cloned().collect()).unwrap_or_default();
        let at_bank = ctex.first().and_then(|t| bank.iter().position(|u| u.dbp == t.cbp && u.psm == 0)).filter(|&i| i > 0).map_or(0, |i| i - 1);
        let cups: Vec<gs::Upload> = bank.into_iter().skip(at_bank).take(2).collect();
        let mut cmats = if cups.is_empty() { None } else { Some(Materials::new(container, &[cups], &ctex)) };
        let mut done = 0;
        for c in &cl.batches {
            let mp = match cmats.as_mut() { Some(cm) => cm.get(&mut b, c.tex0, materials::clamp(c.clamp), c.blend, c.test), None => mats.get(&mut b, c.tex0, materials::clamp(c.clamp), c.blend, c.test) };
            // the inside of a jacket is visible: double-sided copy of the material
            let mat = *double.entry(mp.material).or_insert_with(|| { let mut m = b.materials[mp.material].clone(); m["doubleSided"] = json!(true); b.materials.push(m); b.materials.len() - 1 });
            let g = groups.entry(mat).or_default();
            let first = (g.pos.len() / 3) as u32;
            for i in 0..c.pos.len() {
                let k = cl.verts.get(done + i).copied().unwrap_or(u32::MAX);
                g.particles.push(k);
                let p = at.get(k as usize).copied().unwrap_or(c.pos[i]);
                g.pos.extend_from_slice(&p);
                let n = c.nrm[i]; let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                g.nrm.extend_from_slice(&n.map(|x| x / l));
                g.uv.extend_from_slice(&[c.uv[i][0] * mp.su + mp.ou, c.uv[i][1] * mp.sv + mp.ov]);
                g.jnt.extend_from_slice(&[cl.bone as u16, 0, 0, 0]);
                g.wgt.extend_from_slice(&[1.0, 0.0, 0.0, 0.0]);
            }
            for t in 0..c.pos.len().saturating_sub(2) {
                let (a, c2, cc) = if t % 2 == 0 { (t, t + 1, t + 2) } else { (t + 1, t, t + 2) };
                if c.pos[a] == c.pos[c2] || c.pos[c2] == c.pos[cc] || c.pos[a] == c.pos[cc] { continue; }
                g.idx.extend_from_slice(&[first + a as u32, first + c2 as u32, first + cc as u32]);
                tris += 1;
            }
            done += c.pos.len();
        }
        if let Some(cm) = cmats { mats.pngs.extend(cm.pngs); }
    }
    let mut prims = Vec::new();
    let mut verts = 0;
    let mut nmats = 0;
    for (&mat, g) in &groups {
        if g.idx.is_empty() { continue; }
        nmats += 1;
        verts += g.pos.len() / 3;
        let p = b.floats(&g.pos, "VEC3", true, Some(34962));
        let n = b.floats(&g.nrm, "VEC3", false, Some(34962));
        let uv = b.floats(&g.uv, "VEC2", false, Some(34962));
        let j = b.ushorts(&g.jnt, "VEC4");
        let w = b.floats(&g.wgt, "VEC4", false, Some(34962));
        let ix = b.indices(&g.idx);
        let mut prim = json!({"attributes": {"POSITION": p, "NORMAL": n, "TEXCOORD_0": uv, "JOINTS_0": j, "WEIGHTS_0": w}, "indices": ix, "material": mat});
        if !g.particles.is_empty() && g.particles.len() * 3 == g.pos.len() { prim["extras"] = json!({"ps2_cloth": g.particles}); }
        prims.push(prim);
    }
    b.meshes.push(json!({"name": format!("{name}_mesh"), "primitives": prims}));
    let mesh_node = b.node(json!({"name": format!("{name}_mesh"), "mesh": 0, "skin": 0}));
    b.nodes[root]["children"].as_array_mut().unwrap().push(json!(mesh_node));
    more(&mut b, base);
    (b.to_glb("t4conv"), Stats { bones: nb, verts, tris, materials: nmats, unresolved: mats.unresolved, textures: std::mem::take(&mut mats.pngs) })
}
