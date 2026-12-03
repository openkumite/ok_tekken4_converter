//! GS (Graphics Synthesizer) helpers: host-to-local texture upload packets and
//! TEX0 register decoding.
//!
//! An upload is a GIF A+D packet setting BITBLTBUF (0x50), TRXPOS (0x51),
//! TRXREG (0x52) and TRXDIR (0x53), followed by an IMAGE-mode GIF tag and the
//! raw pixels in linear order. Character texture banks store each texture as
//! two uploads: the indexed image, then its 32-bit palette.
use crate::tim2;

#[derive(Debug, Clone)]
pub struct Upload {
    pub dbp: u16,
    pub dbw: u8,
    pub psm: u8,
    pub width: u32,
    pub height: u32,
    pub data: std::ops::Range<usize>,
}

fn q(d: &[u8], o: usize) -> u64 { u64::from_le_bytes(d[o..o + 8].try_into().unwrap()) }

/// Find every texture upload packet in `d`.
pub fn scan_uploads(d: &[u8]) -> Vec<Upload> {
    let mut out = Vec::new();
    let mut o = 0;
    while o + 0x70 <= d.len() {
        // GIF tag: NLOOP=1 (or 4), FLG=packed, NREG=1, REGS=0xE (A+D)
        if q(d, o + 8) == 0xeeee && d[o + 0x18] == 0x50 && d[o + 0x28] == 0x51 && d[o + 0x38] == 0x52 && d[o + 0x48] == 0x53 {
            let bb = q(d, o + 0x10);
            let psm = ((bb >> 56) & 0x3f) as u8;
            let reg = q(d, o + 0x30);
            let (w, h) = ((reg & 0xfff) as u32, ((reg >> 32) & 0xfff) as u32);
            let img = q(d, o + 0x50);
            let nloop = (img & 0x7fff) as usize;
            let start = o + 0x60;
            let end = start + nloop * 16;
            if w > 0 && h > 0 && end <= d.len() && (img >> 58) & 3 == 2 {
                let dbp = ((bb >> 32) & 0x3fff) as u16;
                let dbw = ((bb >> 48) & 0x3f) as u8;
                out.push(Upload { dbp, dbw, psm, width: w, height: h, data: start..end });
                o = end;
                continue;
            }
        }
        o += 16;
    }
    out
}

/// An indexed texture (image upload followed by its CLUT upload) decoded to RGBA.
#[derive(Debug, Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub bpp: u8,
    pub rgba: Vec<u8>,
}

/// Pair each indexed image upload with the CLUT upload that follows it.
pub fn textures(d: &[u8], ups: &[Upload]) -> Vec<Texture> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < ups.len() {
        let u = &ups[i];
        let bpp = match u.psm { 0x13 => 8, 0x14 => 4, _ => { i += 1; continue } };
        // Only uploads directly followed by their CLUT form a texture here; images
        // in VRAM-layout sets (palettes uploaded separately) are exported exactly
        // through the model/stage materials instead of guessed with a grey ramp.
        let Some(clut) = ups.get(i + 1).filter(|c| c.psm == 0) else { i += 1; continue };
        let clut = Some(clut);
        let colors = if bpp == 8 { 256 } else { 16 };
        let pal: Vec<[u8; 4]> = (0..colors)
            .map(|k| {
                let src = if bpp == 8 { tim2::unswizzle_clut(k) } else { k };
                match clut {
                    Some(c) if c.data.start + src * 4 + 4 <= c.data.end => {
                        let o = c.data.start + src * 4;
                        [d[o], d[o + 1], d[o + 2], tim2::ps2_alpha(d[o + 3])]
                    }
                    _ => { let g = (k * 255 / (colors - 1)) as u8; [g, g, g, 255] }
                }
            })
            .collect();
        let (w, h) = (u.width as usize, u.height as usize);
        let px = &d[u.data.clone()];
        let mut rgba = vec![0u8; w * h * 4];
        for p in 0..w * h {
            let idx = if bpp == 8 { px.get(p).copied().unwrap_or(0) as usize } else { (px.get(p / 2).copied().unwrap_or(0) >> ((p & 1) * 4)) as usize & 15 };
            rgba[p * 4..p * 4 + 4].copy_from_slice(&pal[idx]);
        }
        out.push(Texture { width: u.width, height: u.height, bpp, rgba });
        i += if clut.is_some() { 2 } else { 1 };
    }
    out
}

/// Texture animations: runs of (indexed image + CLUT) uploads to the same address and
/// size, e.g. HON-MARU's 32 torch-flame frames (32x64 4-bit, section 11). The game
/// uploads one frame at a time over a texture the stage samples.
pub fn frame_sequences(d: &[u8], ups: &[Upload]) -> Vec<Vec<Texture>> {
    let keys: Vec<(u16, u32, u32, u8)> = ups.iter().enumerate()
        .filter(|(i, u)| matches!(u.psm, 0x13 | 0x14) && ups.get(i + 1).is_some_and(|c| c.psm == 0))
        .map(|(_, u)| (u.dbp, u.width, u.height, u.psm)).collect();
    let texs = textures(d, ups);
    let mut out: Vec<Vec<Texture>> = Vec::new();
    let mut prev = None;
    for (k, t) in keys.into_iter().zip(texs) {
        if prev == Some(k) { out.last_mut().unwrap().push(t); } else { out.push(vec![t]); prev = Some(k); }
    }
    out.retain(|s| s.len() >= 4);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tex0 {
    pub tbp: u16,
    pub tbw: u8,
    pub csa: u8,
    pub psm: u8,
    pub tw: u16,
    pub th: u16,
    pub cbp: u16,
    /// TCC: 1 = RGBA (texture alpha used), 0 = RGB (alpha comes from the vertex colour).
    pub tcc: bool,
}

pub fn tex0(v: u64) -> Tex0 {
    Tex0 {
        tbp: (v & 0x3fff) as u16,
        tbw: ((v >> 14) & 0x3f) as u8,
        csa: ((v >> 56) & 0x1f) as u8,
        psm: ((v >> 20) & 0x3f) as u8,
        tw: 1 << ((v >> 26) & 15),
        th: 1 << ((v >> 30) & 15),
        cbp: ((v >> 37) & 0x3fff) as u16,
        tcc: (v >> 34) & 1 == 1,
    }
}

/// Page geometry (width, height in pixels) for a pixel storage mode.
fn page(psm: u8) -> (u32, u32) {
    match psm { 0x13 => (128, 64), 0x14 => (128, 128), _ => (64, 32) }
}

/// Group uploads into VRAM sets: a set is a run of uploads whose addresses do
/// not collide (a new set starts when an address is reused).
pub fn vram_sets(ups: &[Upload]) -> Vec<Vec<Upload>> {
    let mut sets: Vec<Vec<Upload>> = Vec::new();
    let mut cur: Vec<Upload> = Vec::new();
    for u in ups {
        if cur.iter().any(|c| c.dbp == u.dbp && (c.psm == 0) == (u.psm == 0)) {
            sets.push(std::mem::take(&mut cur));
        }
        cur.push(u.clone());
    }
    if !cur.is_empty() { sets.push(cur); }
    sets
}

/// Pick the VRAM set that resolves the most of the given TEX0 values.
pub fn best_set<'a>(d: &[u8], sets: &'a [Vec<Upload>], texs: &[Tex0]) -> Option<&'a [Upload]> {
    sets.iter()
        .map(|s| (texs.iter().filter(|t| resolve_ok(s, **t)).count(), s))
        .filter(|(n, _)| *n > 0)
        .max_by_key(|(n, _)| *n)
        .map(|(_, s)| { let _ = d; s.as_slice() })
}

fn resolve_ok(ups: &[Upload], t: Tex0) -> bool {
    let (pw, _) = page(t.psm);
    let img = ups.iter().any(|u| {
        if u.psm != t.psm || u.dbp > t.tbp { return false; }
        let ppb = ((u.dbw as u32 * 64) / pw).max(1);
        let rel = (t.tbp - u.dbp) as u32;
        rel % 32 == 0 && (rel / 32) % ppb == 0
    });
    img && ups.iter().any(|u| u.psm == 0 && u.dbp == t.cbp)
}

/// Registers set by a batch header: a GIF tag with an A+D / packed register
/// list followed by one qword per register.
#[derive(Default, Debug)]
pub struct HeaderRegs { pub tex0: Option<u64>, pub clamp: Option<u64>, pub test: Option<u64>, pub alpha: Option<u64> }

pub fn header_regs(d: &[u8], o: usize, max: usize) -> HeaderRegs {
    let mut r = HeaderRegs::default();
    if o + 16 > d.len() { return r; }
    let lo = u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    let hi = u64::from_le_bytes(d[o + 8..o + 16].try_into().unwrap());
    let nreg = (((lo >> 60) & 15) as usize).min(max);
    for k in 0..nreg {
        let q = o + 16 * (k + 1);
        if q + 16 > d.len() { break; }
        let a = u64::from_le_bytes(d[q..q + 8].try_into().unwrap());
        let b = u64::from_le_bytes(d[q + 8..q + 16].try_into().unwrap());
        match (hi >> (4 * k)) & 15 {
            0x6 => r.tex0 = Some(a),
            0x8 => r.clamp = Some(a),
            0xe => match b & 0xff { 0x06 => r.tex0 = Some(a), 0x08 => r.clamp = Some(a), 0x47 => r.test = Some(a), 0x42 => r.alpha = Some(a), _ => {} },
            _ => {}
        }
    }
    r
}
