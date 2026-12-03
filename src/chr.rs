//! CHRTK4 character models (sections inside 17-section character containers).
//!
//! Layout (offsets relative to the section start):
//!   0x00  "CHRTK4 ", version string, build date
//!   0x100 bone records, 32 bytes each: u32 parent+1 (0 = root), f32 tx,ty,tz,
//!         f32 rx,ry,rz (radians), i32 -1. Attachment-point records follow the
//!         bones (same layout, last field = attachment slot) and are exported as bones.
//!   0x68 attachment count, 0x70 end of bone+attachment records (attachments are exported as
//!   bones too: some are skinned to, e.g. Eddy's bracelets), 0x88/0x8C/0x90
//!   offsets of up to three mesh blocks (body, head, hair...): each has a header
//!   u32 packet count, u32 VIF stream size, stream at +0x10, then DMA lists.
//! The VIF stream alternates:
//!   * vertex pools uploaded with STCYCL 4/1: V3-32 position (model space,
//!     bind pose), V4-32 normal, V4-32 weights (up to 4), V4-16 bone indices
//!   * draw batches: a 5-qword header whose 4th qword is the GS TEX0 value,
//!     then GIF tags (NLOOP n, triangle strip) each followed by n qwords of
//!     (f32 u, f32 v, i32 pool index, flags)
use crate::{gs, vif::{self, Op}};

#[derive(Debug, Clone)]
pub struct Bone {
    /// Attachment slot (last field of the record; -1 for bones; 1000+ for held items).
    pub slot: i32,
    pub parent: i32,
    pub t: [f32; 3],
    pub r: [f32; 3],
}

#[derive(Debug, Default, Clone)]
pub struct Pool {
    /// Skeleton bone for each palette slot (vertex bone indices are 1-based slots).
    pub palette: Vec<u16>,
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub wgt: Vec<[f32; 4]>,
    pub idx: Vec<[u16; 4]>,
}

#[derive(Debug, Clone)]
pub struct Strip {
    pub pool: usize,
    pub tex0: gs::Tex0,
    /// GS CLAMP_1 value from the batch header (qword 2).
    pub clamp: u64,
    /// PRIM.ABE: alpha blending enabled.
    pub blend: bool,
    /// GS TEST_1 (alpha test) from the batch header.
    pub test: u64,
    /// Additive Phong specular from light 1 (batch type 4 in header qword 1 .w):
    /// (strength = qword 0 .w as f32 with its low byte cleared, exponent = that low byte).
    pub spec: Option<(f32, u8)>,
    /// Sphere-mapped chrome (header qword 2 .z = 2): UVs come from the camera-space normal.
    pub sphere: bool,
    /// (u, v, pool vertex index)
    pub verts: Vec<(f32, f32, u32)>,
}

#[derive(Debug, Clone)]
pub struct Model {
    /// Index of the first attachment record (bones from here on are attachments).
    pub first_attach: usize,
    /// Character scale in percent (header f32 at 0x6c, e.g. 98 for Lei, 105 for Eddy).
    pub scale: f32,
    pub bones: Vec<Bone>,
    pub pools: Vec<Pool>,
    pub strips: Vec<Strip>,
}

fn f(d: &[u8], o: usize) -> f32 { f32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }
fn u(d: &[u8], o: usize) -> u32 { u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }

pub fn is_chr(s: &[u8]) -> bool { s.len() > 0x1000 && s.starts_with(b"CHRTK4") }

pub fn parse(s: &[u8]) -> Option<Model> {
    if !is_chr(s) { return None; }
    // header at 0x64: [.., attach count, scale?, records end, .., mesh header offset @ +0x2c]
    let attach = u(s, 0x68) as usize;
    let rec_end = u(s, 0x70) as usize;
    // up to three mesh blocks (offsets at 0x88, 0x8C, 0x90; 0 = unused). Many
    // characters keep the head and hair in a separate block from the body.
    let mut mesh_hdrs: Vec<usize> = (0..3).map(|k| u(s, 0x88 + 4 * k) as usize).filter(|&o| o != 0 && o + 0x10 <= s.len()).collect();
    // Further blocks not referenced by the slots (e.g. a separately drawn blended
    // overlay pass with eyes and decals): u32 packet count, u32 size, then a VIF
    // stream starting with STCYCL 4/4 + FLUSH.
    let mut o = 0x100;
    while o + 0x18 <= s.len() {
        let (cnt, size) = (u(s, o) as usize, u(s, o + 4) as usize);
        if !mesh_hdrs.contains(&o) && cnt > 0 && cnt < 4096 && size > 0 && o + 0x10 + size <= s.len()
            && u(s, o + 0x10) == 0x0100_0404 && u(s, o + 0x14) == 0x1100_0000
            && !mesh_hdrs.iter().any(|&m| m < o && o < m + 0x10 + u(s, m + 4) as usize)
        {
            mesh_hdrs.push(o);
            o += 0x10 + size;
            continue;
        }
        o += 16;
    }
    mesh_hdrs.sort_unstable();
    if rec_end < 0x100 || mesh_hdrs.is_empty() { return None; }
    // Attachment records (after the bones) use the same layout and some are skinned to: Eddy's
    // bracelets hang from attachment bones on the forearms. Export them all as bones; without
    // them those vertices fell back to the last bone (a face bone) and floated beside the head.
    let nbones = (rec_end - 0x100) / 32;
    let first_attach = nbones.saturating_sub(attach);
    let mut bones = Vec::with_capacity(nbones);
    for k in 0..nbones {
        let o = 0x100 + k * 32;
        let p = u(s, o) as i32 - 1;
        // bones reference earlier bones; attachments may reference later attachments (544, 754)
        if p == k as i32 || p >= nbones as i32 || (k < first_attach && p >= k as i32) { return None; }
        bones.push(Bone { slot: u(s, o + 28) as i32, parent: p, t: [f(s, o + 4), f(s, o + 8), f(s, o + 12)], r: [f(s, o + 16), f(s, o + 20), f(s, o + 24)] });
    }
    let mut pools: Vec<Pool> = Vec::new();
    let mut strips = Vec::new();
    for &mesh_hdr in &mesh_hdrs {
    let first_pool = pools.len();
    let mut pool_offsets: Vec<usize> = Vec::new();
    let size = u(s, mesh_hdr + 4) as usize;
    if mesh_hdr + 0x10 + size > s.len() { continue; }
    let start = mesh_hdr + 0x10;
    let ops = vif::walk(s, start, start + size);
    let mut attrs = 0usize; // attributes received for the current pool
    let mut fresh = true; // a FLUSHE was seen; next V3-32 starts a pool
    let mut tex = gs::tex0(0);
    let mut clamp = 0u64;
    let mut test = 0u64;
    let mut spec = None;
    let mut sphere = false;
    let mut pending: Option<(usize, bool)> = None;
    for op in ops {
        match op {
            Op::Flushe => { fresh = true; }
            Op::Unpack { kind: 0x68, num, data, .. } if fresh => {
                pool_offsets.push(data);
                pools.push(Pool { pos: (0..num).map(|i| [f(s, data + i * 12), f(s, data + i * 12 + 4), f(s, data + i * 12 + 8)]).collect(), ..Default::default() });
                attrs = 1;
                fresh = false;
                pending = None;
            }
            Op::Unpack { kind: 0x6c, num, data, .. } if attrs == 1 && pools.last().is_some_and(|p| p.pos.len() == num) => {
                pools.last_mut().unwrap().nrm = (0..num).map(|i| [f(s, data + i * 16), f(s, data + i * 16 + 4), f(s, data + i * 16 + 8)]).collect();
                attrs = 2;
            }
            Op::Unpack { kind: 0x6c, num, data, .. } if attrs == 2 && pools.last().is_some_and(|p| p.pos.len() == num) => {
                pools.last_mut().unwrap().wgt = (0..num).map(|i| [0, 4, 8, 12].map(|k| f(s, data + i * 16 + k))).collect();
                attrs = 3;
            }
            Op::Unpack { kind: 0x6d, num, data, .. } if attrs == 3 && pools.last().is_some_and(|p| p.pos.len() == num) => {
                pools.last_mut().unwrap().idx = (0..num).map(|i| [0, 2, 4, 6].map(|k| u16::from_le_bytes([s[data + i * 8 + k], s[data + i * 8 + k + 1]]))).collect();
                attrs = 4;
            }
            Op::Unpack { kind: 0x6c, num: 5, data, .. } if u(s, data) & 0x7fff == 1 && (u(s, data + 4) >> 28) == 4 => {
                // GIF tag (A+D, CLAMP_1, TEX0_1, A+D) + 4 register qwords; read by register id
                let r = gs::header_regs(s, data, 4);
                if let Some(v) = r.tex0 { tex = gs::tex0(v); }
                if let Some(v) = r.clamp { clamp = v; }
                test = r.test.unwrap_or(0);
                let w0 = u(s, data + 12);
                spec = (u(s, data + 28) == 4).then(|| (f32::from_bits(w0 & !0xff), (w0 & 0xff) as u8)).filter(|x| x.0 > 0.0);
                sphere = u(s, data + 40) == 2;
                pending = None;
                fresh = false;
            }
            Op::Unpack { kind: 0x6c, num: 1, data, .. } => {
                let lo = u64::from_le_bytes(s[data..data + 8].try_into().unwrap());
                let prim = (lo >> 47) & 0x7ff;
                pending = ((lo >> 46) & 1 == 1 && prim & 7 == 4).then_some(((lo & 0x7fff) as usize, prim & 0x40 != 0));
            }
            Op::Unpack { kind: 0x6c, num, data, .. } if pending.is_some_and(|p| p.0 == num) && pools.len() > first_pool => {
                let blend = pending.unwrap().1;
                let pool = pools.len() - 1;
                let n = pools[pool].pos.len() as u32;
                let verts: Vec<_> = (0..num)
                    .map(|i| (f(s, data + i * 16), f(s, data + i * 16 + 4), u(s, data + i * 16 + 8)))
                    .filter(|v| v.2 < n)
                    .collect();
                if verts.len() == num { strips.push(Strip { pool, tex0: tex, clamp, blend, test, spec, sphere, verts }); }
                pending = None;
            }
            _ => {}
        }
    }
    // Bone palettes. After the VIF stream the game keeps DMA lists, one per
    // group: a header tag (REF 0, VIF FLUSHE + STCYCL 4/4), then REF tags that
    // upload one bone matrix each (second word = bone id, VIF UNPACK V4-32 x4),
    // then REF tags sending vertex-pool chunks (address relative to the mesh
    // header). Vertex bone indices are 1-based slots into their group's palette,
    // and palette entries are 1-based bone record numbers.
    let groups = parse_groups(s, mesh_hdr, start + size);
    for (pool, &off) in pools[first_pool..].iter_mut().zip(&pool_offsets) {
        if let Some(g) = groups.iter().find(|g| g.chunks.iter().any(|&(a, q)| a <= off && off < a + q * 16)) {
            pool.palette = g.bones.clone();
        }
    }
    }
    pools.iter_mut().for_each(|p| {
        let n = p.pos.len();
        p.nrm.resize(n, [0.0, 1.0, 0.0]);
        p.wgt.resize(n, [1.0, 0.0, 0.0, 0.0]);
        p.idx.resize(n, [0; 4]);
    });
    let scale = { let v = f32::from_le_bytes(s[0x6c..0x70].try_into().unwrap()); if v.is_finite() && v > 10.0 && v < 400.0 { v } else { 100.0 } };
    (!strips.is_empty()).then_some(Model { first_attach, scale, bones, pools, strips })
}

pub struct Group { pub bones: Vec<u16>, pub chunks: Vec<(usize, usize)> }

fn parse_groups(s: &[u8], mesh_hdr: usize, end: usize) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    // the first group tag is not always 16-byte aligned with the stream end
    let Some(mut o) = (end.saturating_sub(16)..end + 64).step_by(4)
        .find(|&o| o + 16 <= s.len() && u(s, o) == 0x3000_0000 && u(s, o + 12) == 0x0100_0404) else { return groups };
    while o + 16 <= s.len() {
        let (a, b, d) = (u(s, o), u(s, o + 4), u(s, o + 12));
        if a == 0x3000_0000 && d == 0x0100_0404 {
            groups.push(Group { bones: vec![], chunks: vec![] });
        } else if a >> 28 == 3 && !groups.is_empty() {
            let g = groups.last_mut().unwrap();
            if d == 0x6c04_4000 { g.bones.push(b as u16); } else { g.chunks.push((mesh_hdr + b as usize, (a & 0xffff) as usize)); }
        } else {
            break;
        }
        o += 16;
    }
    groups
}

impl Pool {
    /// Skeleton bone for a vertex bone slot. Both the slot and the palette's
    /// bone ids are 1-based (like the bone records' parent field); 0 or
    /// unknown maps to the root.
    pub fn bone(&self, slot: u16) -> u16 {
        if slot >= 1 { self.palette.get(slot as usize - 1).copied().unwrap_or(1).saturating_sub(1) } else { 0 }
    }
}
