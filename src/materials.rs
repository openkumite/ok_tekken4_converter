//! Exact texture materials from GS VRAM uploads.
//!
//! A draw batch samples a TW x TH texture window that starts at TBP inside a
//! base image (an upload with a real VRAM address), using the palette at CBP.
//! The GS CLAMP_1 register then restricts sampling:
//!   REGION_CLAMP  (2): texels clamped to [MINU..MAXU] x [MINV..MAXV]
//!   REGION_REPEAT (3): u' = (u & UMSK) | UFIX, v' = (v & VMSK) | VFIX
//!   REPEAT/CLAMP (0/1): the whole window, wrapped or clamped
//! Each distinct (image, palette, region) becomes one cropped PNG and one
//! glTF material; batch UVs are remapped into the crop:
//!   u_gltf = u * su + ou, v_gltf = v * sv + ov
use crate::{gltf::{self, Builder}, gs, tim2, vram::Vram};
use std::collections::HashMap;

/// A resolved texture as written into the glTF (also exported as a PNG file).
pub struct Png { pub png: Vec<u8>, pub width: u32, pub height: u32, pub bpp: u8 }

/// `alpha`: mean texel alpha of the sampled region (1.0 = GS 0x80), i.e. what the
/// GS writes to frame-buffer alpha for an opaque draw (read by ALPHA_1 C=Ad blends).
/// `uniform`: every sampled texel has the same colour (a solid-colour patch).
pub struct Mapping { pub material: usize, pub su: f32, pub sv: f32, pub ou: f32, pub ov: f32, pub alpha: f32, pub uniform: bool }

/// GS CLAMP_1 register.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Clamp { pub wms: u8, pub wmt: u8, pub minu: u16, pub maxu: u16, pub minv: u16, pub maxv: u16 }

pub fn clamp(v: u64) -> Clamp {
    Clamp {
        wms: (v & 3) as u8,
        wmt: ((v >> 2) & 3) as u8,
        minu: ((v >> 4) & 0x3ff) as u16,
        maxu: ((v >> 14) & 0x3ff) as u16,
        minv: ((v >> 24) & 0x3ff) as u16,
        maxv: ((v >> 34) & 0x3ff) as u16,
    }
}

/// Sub-rectangle (x0, y0, w, h) of the TEX0 window that is actually sampled,
/// and whether the sampler clamps.
fn region(t: gs::Tex0, c: Clamp) -> (u32, u32, u32, u32, (bool, bool)) {
    let axis = |mode: u8, a: u16, b: u16, size: u32| -> (u32, u32, bool) {
        match mode {
            2 => { let lo = (a as u32).min(size - 1); let hi = (b as u32).clamp(lo, size - 1); (lo, hi - lo + 1, true) }
            3 => {
                // mask must be 2^n - 1 to form a tile; otherwise fall back to the full axis
                let m = a as u32;
                if m & (m + 1) == 0 { ((b as u32) & !m, (m + 1).min(size), false) } else { (0, size, false) }
            }
            1 => (0, size, true),
            _ => (0, size, false),
        }
    };
    let (x0, w, cu) = axis(c.wms, c.minu, c.maxu, t.tw as u32);
    let (y0, h, cv) = axis(c.wmt, c.minv, c.maxv, t.th as u32);
    (x0, y0, w, h, (cu, cv))
}

/// Apply a material's alpha mode to its texels (MASK: binary at `cut`, OPAQUE: alpha 255).
fn finish(rgba: &mut [u8], alpha: &str, cut: u8) {
    match alpha {
        "MASK" => for px in rgba.chunks_exact_mut(4) { px[3] = if px[3] >= cut { 255 } else { 0 }; },
        "OPAQUE" => for px in rgba.chunks_exact_mut(4) { px[3] = 255; },
        _ => {}
    }
}

type Key = ((u16, u8, u8, u16, u8), (u32, u32, u32, u32), ((bool, bool), bool, u64), usize);

pub struct Materials {
    vram: Vram,
    /// Sub-bank VRAM images: textures loaded on demand into the same VRAM area
    /// (JUNGLE swaps three sub-banks at TBP 0). Each holds every upload in file order
    /// with its own sub-bank written last; `keys` = palette/texture addresses it uploads.
    alt: Vec<(Vram, std::collections::HashSet<u16>)>,
    /// group index (as passed to from_groups) -> alt index; `forced` selects a group
    group_alt: Vec<Option<usize>>,
    forced: Option<usize>,
    has_data: bool,
    cache: HashMap<Key, usize>,
    mean_alpha: HashMap<Key, f32>,
    uniform: HashMap<Key, bool>,
    fallback: Option<usize>,
    /// Every textured crop: (texture index, width, height, RGBA before alpha-mode
    /// processing, alpha mode, cut, TCC) for matching animation frames.
    crops: Vec<(usize, u32, u32, Vec<u8>, &'static str, u8, bool)>,
    /// Each crop's TEX0, its window's corner and its VRAM group (for [`Materials::stream`]).
    windows: Vec<(gs::Tex0, [u32; 2], usize)>,
    pub resolved: usize,
    pub unresolved: usize,
    pub pngs: Vec<Png>,
}

impl Materials {
    /// Builds emulated VRAM from the given uploads (in file order; later
    /// uploads overwrite earlier ones, as on the GS). For characters the set
    /// that resolves most batch TEX0 values is used; stages pass their
    /// resident texture banks.
    pub fn new(data: &[u8], sets: &[Vec<gs::Upload>], texs: &[gs::Tex0]) -> Self {
        let mut vram = Vram::new();
        let set = gs::best_set(data, sets, texs).map(|s| s.to_vec()).unwrap_or_else(|| sets.concat());
        for u in &set { vram.write(data, u); }
        Materials { vram, alt: Vec::new(), group_alt: Vec::new(), forced: None, has_data: !set.is_empty(), cache: HashMap::new(), mean_alpha: HashMap::new(), uniform: HashMap::new(), crops: Vec::new(), windows: Vec::new(), fallback: None, resolved: 0, unresolved: 0, pngs: Vec::new() }
    }

    /// Build from an explicit upload list (all written to VRAM in order).
    /// Build from upload groups (sub-banks). With more than one non-empty group,
    /// a batch samples the group that uploads its palette (CBP), or its texture (TBP).
    pub fn from_groups(data: &[u8], groups: &[Vec<gs::Upload>]) -> Self {
        let all: Vec<&gs::Upload> = groups.iter().flatten().collect();
        let mut vram = Vram::new();
        for u in &all { vram.write(data, u); }
        let nonempty = groups.iter().filter(|g| !g.is_empty()).count();
        let mut alt = Vec::new();
        let mut group_alt = vec![None; groups.len()];
        if nonempty > 1 {
            for (gi, g) in groups.iter().enumerate().filter(|(_, g)| !g.is_empty()) {
                let mut v = Vram::new();
                for u in &all { v.write(data, u); }
                for u in g.iter() { v.write(data, u); }
                group_alt[gi] = Some(alt.len());
                alt.push((v, g.iter().map(|u| u.dbp).collect()));
            }
        }
        Materials { vram, alt, group_alt, forced: None, has_data: !all.is_empty(), cache: HashMap::new(), mean_alpha: HashMap::new(), uniform: HashMap::new(), crops: Vec::new(), windows: Vec::new(), fallback: None, resolved: 0, unresolved: 0, pngs: Vec::new() }
    }

    /// Select the upload group the following batches sample (the texture sub-bank that
    /// belongs to their MAPTK4 sub-map); None falls back to the palette heuristic.
    pub fn set_group(&mut self, g: Option<usize>) { self.forced = g; }

    /// Sub-bank for a TEX0: the forced group, else the one uploading its palette, else its texture.
    fn pick(&self, t: gs::Tex0) -> usize {
        if let Some(a) = self.forced.and_then(|g| self.group_alt.get(g).copied().flatten()) { return a; }
        let clut = matches!(t.psm, 0x13 | 0x14);
        self.alt.iter().rposition(|(_, k)| clut && k.contains(&t.cbp))
            .or_else(|| self.alt.iter().rposition(|(_, k)| k.contains(&t.tbp)))
            .unwrap_or(usize::MAX)
    }

    fn vram_for(&self, g: usize) -> &Vram { if g == usize::MAX { &self.vram } else { &self.alt[g].0 } }

    /// `test` is the GS TEST_1 value: with ATE=1 and AFAIL = KEEP (0) or
    /// ZB_ONLY (2), texels below AREF are not drawn (cut-out); with FB_ONLY (1)
    /// or RGB_ONLY (3) they are still drawn, so the surface stays opaque.
    pub fn get(&mut self, b: &mut Builder, t: gs::Tex0, c: Clamp, blend: bool, test: u64) -> Mapping {
        let ate = test & 1 == 1;
        let afail = (test >> 12) & 3;
        let aref = ((test >> 4) & 0xff) as u8;
        let cutout = ate && (afail == 0 || afail == 2);
        let cut = tim2::ps2_alpha(aref.max(1));
        if !self.has_data || !matches!(t.psm, 0x00 | 0x01 | 0x13 | 0x14) {
            self.unresolved += 1;
            let m = *self.fallback.get_or_insert_with(|| b.plain_material("untextured"));
            return Mapping { material: m, su: 1.0, sv: 1.0, ou: 0.0, ov: 0.0, alpha: 1.0, uniform: false };
        }
        let (x0, y0, w, h, clamped) = region(t, c);
        let g = self.pick(t);
        let key: Key = ((t.tbp, t.tbw, t.psm, t.cbp, t.csa), (x0, y0, w, h), (clamped, blend, test & 0x3fff), g);
        if !self.cache.contains_key(&key) {
            let mut rgba = self.vram_for(g).sample(t, x0, y0, w, h);
            // TEX0.TCC = 0: the GS ignores texture alpha (it comes from the vertex colour),
            // e.g. SHINJUKU lamp poles reuse a lantern-frame texture whose inside is clear
            if !t.tcc { for px in rgba.chunks_exact_mut(4) { px[3] = 255; } }
            let n = (rgba.len() / 4).max(1) as f32;
            self.mean_alpha.insert(key, rgba.chunks_exact(4).map(|p| p[3] as f32).sum::<f32>() / n / 255.0);
            self.uniform.insert(key, rgba.chunks_exact(4).all(|p| p == &rgba[0..4]));
            let semi = rgba.chunks_exact(4).any(|p| p[3] > 8 && p[3] < 247);
            let clear = rgba.chunks_exact(4).any(|p| p[3] < 128);
            // Blended primitives make low-alpha texels invisible; non-blended ones follow the alpha test.
            let holes = if blend { clear } else { cutout && rgba.chunks_exact(4).any(|p| p[3] < cut) };
            let alpha: &'static str = if blend && semi { "BLEND" } else if holes { "MASK" } else { "OPAQUE" };
            let cut = if blend { 128 } else { cut };
            let raw = rgba.clone();
            finish(&mut rgba, alpha, cut);
            let png = gltf::png_bytes(w, h, &rgba);
            self.crops.push((b.textures.len(), w, h, raw, alpha, cut, t.tcc));
            self.windows.push((t, [x0, y0], g));
            let m = b.textured_material(&format!("tex_{}_{}_{}_{x0}_{y0}_{w}x{h}", t.tbp, t.cbp, t.csa), &png, clamped, alpha);
            self.pngs.push(Png { png, width: w, height: h, bpp: if t.psm == 0x14 { 4 } else { 8 } });
            self.cache.insert(key, m);
        }
        self.resolved += 1;
        Mapping {
            material: self.cache[&key],
            su: t.tw as f32 / w as f32,
            sv: t.th as f32 / h as f32,
            ou: -(x0 as f32) / w as f32,
            ov: -(y0 as f32) / h as f32,
            alpha: self.mean_alpha.get(&key).copied().unwrap_or(1.0),
            uniform: self.uniform.get(&key).copied().unwrap_or(false),
        }
    }

    /// Texture animations: every textured crop whose pixels equal one frame of a sequence
    /// (the frame the bank holds, e.g. HON-MARU's flames hold frame 20 of 32) gets all
    /// frames as extra textures; materials sampling it (and their overlay / env copies)
    /// carry `extras.ps2_frames` (texture indices) and `extras.ps2_fps`. Returns the count.
    pub fn animate(&self, b: &mut Builder, seqs: &[Vec<gs::Texture>], fps: f32) -> usize {
        let mut n = 0;
        for (tex, w, h, raw, alpha, cut, tcc) in &self.crops {
            for seq in seqs.iter().filter(|s| s[0].width == *w && s[0].height == *h) {
                let diff = |f: &gs::Texture| raw.chunks_exact(4).zip(f.rgba.chunks_exact(4))
                    .map(|(a, b)| (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).sum::<i32>() as f64).sum::<f64>() / (3.0 * (*w * *h) as f64);
                if !seq.iter().any(|f| diff(f) < 4.0) { continue; }
                let frames: Vec<usize> = seq.iter().enumerate().map(|(i, f)| {
                    let mut px = f.rgba.clone();
                    if !tcc { for p in px.chunks_exact_mut(4) { p[3] = 255; } }
                    finish(&mut px, alpha, *cut);
                    b.frame_texture(&format!("frame_{tex}_{i}"), &gltf::png_bytes(*w, *h, &px), *tex)
                }).collect();
                for m in b.materials.iter_mut() {
                    if m["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64() == Some(*tex as u64) {
                        let mut ex = m.get("extras").cloned().unwrap_or(serde_json::json!({}));
                        ex["ps2_frames"] = serde_json::json!(frames);
                        ex["ps2_fps"] = serde_json::json!(fps);
                        m["extras"] = ex;
                    }
                }
                n += 1;
                break;
            }
        }
        n
    }

    /// Streamed pictures (ARENA's front-row crowd and its flames, `arena::STREAMS`): the game uploads one
    /// picture of a sequence a frame (its section 11 sub-banks, the pictures' DBP 0 a placeholder it writes) over the
    /// texture at `tbp` sampled with the palette at `cbp`, from picture `phase` on. Each crop of that TEX0 gets the
    /// sequence of its size as GS-sampled frames; its materials carry `ps2_frames` / `ps2_fps` as [`Self::animate`]'s.
    pub fn stream(&self, b: &mut Builder, data: &[u8], seqs: &[Vec<gs::Upload>], targets: &[(u16, u16, usize)], fps: f32) -> usize {
        let mut n = 0;
        for ((tex, w, h, _, alpha, cut, tcc), (t, [x0, y0], g)) in self.crops.iter().zip(&self.windows) {
            let Some(&(_, _, phase)) = targets.iter().find(|s| (s.0, s.1) == (t.tbp, t.cbp)) else { continue };
            let Some(seq) = seqs.iter().find(|s| (s[0].width, s[0].height) == (*w, *h)) else { continue };
            let mut vram = Vram { mem: self.vram_for(*g).mem.clone() };
            let frames: Vec<usize> = (0..seq.len()).map(|i| {
                let u = &seq[(i + phase) % seq.len()];
                vram.write_at(data, &gs::Upload { dbp: t.tbp, dbw: t.tbw, ..u.clone() }, *x0, *y0);
                let mut px = vram.sample(*t, *x0, *y0, *w, *h);
                if !tcc { for p in px.chunks_exact_mut(4) { p[3] = 255; } }
                finish(&mut px, alpha, *cut);
                b.frame_texture(&format!("stream_{tex}_{i}"), &gltf::png_bytes(*w, *h, &px), *tex)
            }).collect();
            for m in b.materials.iter_mut().filter(|m| m["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64() == Some(*tex as u64)) {
                let mut ex = m.get("extras").cloned().unwrap_or(serde_json::json!({}));
                ex["ps2_frames"] = serde_json::json!(frames);
                ex["ps2_fps"] = serde_json::json!(fps);
                m["extras"] = ex;
            }
            n += 1;
        }
        n
    }

    /// Material for a GS multiply pass (Cd * As): a copy of `overlay` whose texture keeps the
    /// raw GS alpha (PNG alpha 128 = 1.0, up to 255 = ~2.0), since As above 0x80 brightens
    /// (JUNGLE's water caustics: palette alpha up to 0xff). Tagged `extras.ps2_alpha_raw`.
    pub fn raw_alpha(&mut self, b: &mut Builder, t: gs::Tex0, c: Clamp, overlay: usize) -> usize {
        if !self.has_data || !matches!(t.psm, 0x00 | 0x01 | 0x13 | 0x14) { return overlay; }
        let (x0, y0, w, h, _) = region(t, c);
        let mut rgba = self.vram_for(self.pick(t)).sample_alpha(t, x0, y0, w, h, true);
        if !t.tcc { for px in rgba.chunks_exact_mut(4) { px[3] = 128; } }
        let like = b.materials[overlay]["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64().unwrap_or(0) as usize;
        // the shared texture already carries the real alpha only when its base material blends;
        // opaque / cut-out bases had it replaced (BEACH's palm shadows: Cd * As did nothing)
        let kept = self.crops.iter().find(|c| c.0 == like).is_some_and(|c| c.4 == "BLEND");
        if kept && rgba.chunks_exact(4).all(|p| p[3] <= 128) { return overlay; }
        let tex = b.frame_texture(&format!("rawalpha_{}_{}", t.tbp, t.cbp), &gltf::png_bytes(w, h, &rgba), like);
        // modified in place: primitives are ordered by material index, which keeps the GS pass order
        let m = &mut b.materials[overlay];
        m["pbrMetallicRoughness"]["baseColorTexture"]["index"] = serde_json::json!(tex);
        let mut ex = m.get("extras").cloned().unwrap_or(serde_json::json!({}));
        ex["ps2_alpha_raw"] = serde_json::json!(true);
        m["extras"] = ex;
        m["name"] = serde_json::json!(format!("{}_rawalpha", m["name"].as_str().unwrap_or("")));
        overlay
    }

    /// Additive / alpha overlay passes weight by the texel alpha (Cs * As). When the base material
    /// is opaque or cut-out its shared texture had the alpha replaced, so give the overlay a copy
    /// with the real alpha (modified in place, keeping the pass order).
    pub fn overlay_alpha(&mut self, b: &mut Builder, t: gs::Tex0, c: Clamp, overlay: usize) -> usize {
        if !self.has_data || !t.tcc || !matches!(t.psm, 0x00 | 0x01 | 0x13 | 0x14) { return overlay; }
        let like = b.materials[overlay]["pbrMetallicRoughness"]["baseColorTexture"]["index"].as_u64().unwrap_or(0) as usize;
        let Some(crop) = self.crops.iter().find(|c| c.0 == like) else { return overlay };
        if crop.4 == "BLEND" || crop.3.chunks_exact(4).all(|p| p[3] >= 250) { return overlay; }
        let (w, h, rgba) = (crop.1, crop.2, crop.3.clone());
        let tex = b.frame_texture(&format!("alpha_{}_{}", t.tbp, t.cbp), &gltf::png_bytes(w, h, &rgba), like);
        let m = &mut b.materials[overlay];
        m["pbrMetallicRoughness"]["baseColorTexture"]["index"] = serde_json::json!(tex);
        let _ = c;
        overlay
    }

    /// Flat material with the average colour of the texture region (used for layers
    /// whose UVs the game generates at runtime; their stored UVs would smear).
    pub fn flat(&mut self, b: &mut Builder, t: gs::Tex0, c: Clamp) -> Mapping {
        let (x0, y0, w, h, _) = region(t, c);
        let px = self.vram_for(self.pick(t)).sample(t, x0, y0, w.min(256), h.min(256));
        let n = (px.len() / 4).max(1) as f32;
        let avg = [0, 1, 2].map(|k| px.chunks_exact(4).map(|p| p[k] as f32).sum::<f32>() / n / 255.0);
        let key: Key = ((t.tbp, t.tbw, t.psm, t.cbp, t.csa), (u32::MAX, 0, 0, 0), ((false, false), false, 0), 0);
        let m = *self.cache.entry(key).or_insert_with(|| b.color_material(&format!("flat_{}_{}", t.tbp, t.cbp), avg));
        self.resolved += 1;
        Mapping { material: m, su: 1.0, sv: 1.0, ou: 0.0, ov: 0.0, alpha: 1.0, uniform: false }
    }
}
