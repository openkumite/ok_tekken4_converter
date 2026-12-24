//! Emulated GS local memory (4 MiB) with the hardware's swizzled layouts.
//! Layouts verified byte-for-byte against VRAM captured from the game in PCSX2
//! (PSMCT32 palettes, PSMT8 and PSMT4 images of the AIRPORT texture bank).
//! Textures are then sampled exactly as the GS does: TEX0 (TBP, TBW, PSM),
//! CLUT at CBP in CSM1 layout with CSA offset.
use crate::{gs, tim2};

const BT32: [[u32; 8]; 4] = [[0, 1, 4, 5, 16, 17, 20, 21], [2, 3, 6, 7, 18, 19, 22, 23], [8, 9, 12, 13, 24, 25, 28, 29], [10, 11, 14, 15, 26, 27, 30, 31]];
const CT32: [[u32; 8]; 8] = [
    [0, 1, 4, 5, 8, 9, 12, 13], [2, 3, 6, 7, 10, 11, 14, 15], [16, 17, 20, 21, 24, 25, 28, 29], [18, 19, 22, 23, 26, 27, 30, 31],
    [32, 33, 36, 37, 40, 41, 44, 45], [34, 35, 38, 39, 42, 43, 46, 47], [48, 49, 52, 53, 56, 57, 60, 61], [50, 51, 54, 55, 58, 59, 62, 63]];
const CT8: [[u32; 16]; 16] = [
    [0, 4, 16, 20, 32, 36, 48, 52, 2, 6, 18, 22, 34, 38, 50, 54], [8, 12, 24, 28, 40, 44, 56, 60, 10, 14, 26, 30, 42, 46, 58, 62],
    [33, 37, 49, 53, 1, 5, 17, 21, 35, 39, 51, 55, 3, 7, 19, 23], [41, 45, 57, 61, 9, 13, 25, 29, 43, 47, 59, 63, 11, 15, 27, 31],
    [96, 100, 112, 116, 64, 68, 80, 84, 98, 102, 114, 118, 66, 70, 82, 86], [104, 108, 120, 124, 72, 76, 88, 92, 106, 110, 122, 126, 74, 78, 90, 94],
    [65, 69, 81, 85, 97, 101, 113, 117, 67, 71, 83, 87, 99, 103, 115, 119], [73, 77, 89, 93, 105, 109, 121, 125, 75, 79, 91, 95, 107, 111, 123, 127],
    [128, 132, 144, 148, 160, 164, 176, 180, 130, 134, 146, 150, 162, 166, 178, 182], [136, 140, 152, 156, 168, 172, 184, 188, 138, 142, 154, 158, 170, 174, 186, 190],
    [161, 165, 177, 181, 129, 133, 145, 149, 163, 167, 179, 183, 131, 135, 147, 151], [169, 173, 185, 189, 137, 141, 153, 157, 171, 175, 187, 191, 139, 143, 155, 159],
    [224, 228, 240, 244, 192, 196, 208, 212, 226, 230, 242, 246, 194, 198, 210, 214], [232, 236, 248, 252, 200, 204, 216, 220, 234, 238, 250, 254, 202, 206, 218, 222],
    [193, 197, 209, 213, 225, 229, 241, 245, 195, 199, 211, 215, 227, 231, 243, 247], [201, 205, 217, 221, 233, 237, 249, 253, 203, 207, 219, 223, 235, 239, 251, 255]];
const BT4: [[u32; 4]; 8] = [[0, 2, 8, 10], [1, 3, 9, 11], [4, 6, 12, 14], [5, 7, 13, 15], [16, 18, 24, 26], [17, 19, 25, 27], [20, 22, 28, 30], [21, 23, 29, 31]];
const CT4H: [[u32; 32]; 8] = [
    [0, 8, 32, 40, 64, 72, 96, 104, 2, 10, 34, 42, 66, 74, 98, 106, 4, 12, 36, 44, 68, 76, 100, 108, 6, 14, 38, 46, 70, 78, 102, 110],
    [16, 24, 48, 56, 80, 88, 112, 120, 18, 26, 50, 58, 82, 90, 114, 122, 20, 28, 52, 60, 84, 92, 116, 124, 22, 30, 54, 62, 86, 94, 118, 126],
    [65, 73, 97, 105, 1, 9, 33, 41, 67, 75, 99, 107, 3, 11, 35, 43, 69, 77, 101, 109, 5, 13, 37, 45, 71, 79, 103, 111, 7, 15, 39, 47],
    [81, 89, 113, 121, 17, 25, 49, 57, 83, 91, 115, 123, 19, 27, 51, 59, 85, 93, 117, 125, 21, 29, 53, 61, 87, 95, 119, 127, 23, 31, 55, 63],
    [192, 200, 224, 232, 128, 136, 160, 168, 194, 202, 226, 234, 130, 138, 162, 170, 196, 204, 228, 236, 132, 140, 164, 172, 198, 206, 230, 238, 134, 142, 166, 174],
    [208, 216, 240, 248, 144, 152, 176, 184, 210, 218, 242, 250, 146, 154, 178, 186, 212, 220, 244, 252, 148, 156, 180, 188, 214, 222, 246, 254, 150, 158, 182, 190],
    [129, 137, 161, 169, 193, 201, 225, 233, 131, 139, 163, 171, 195, 203, 227, 235, 133, 141, 165, 173, 197, 205, 229, 237, 135, 143, 167, 175, 199, 207, 231, 239],
    [145, 153, 177, 185, 209, 217, 241, 249, 147, 155, 179, 187, 211, 219, 243, 251, 149, 157, 181, 189, 213, 221, 245, 253, 151, 159, 183, 191, 215, 223, 247, 255]];

const SIZE: usize = 4 << 20;

pub struct Vram { pub mem: Vec<u8> }

fn a32(bp: u32, bw: u32, x: u32, y: u32) -> usize {
    let page = (y / 32) * bw.max(1) + x / 64;
    ((bp * 64 + page * 2048 + BT32[((y % 32) / 8) as usize][((x % 64) / 8) as usize] * 64 + CT32[(y % 8) as usize][(x % 8) as usize]) as usize * 4) % SIZE
}
fn a8(bp: u32, bw: u32, x: u32, y: u32) -> usize {
    let page = (y / 64) * (bw / 2).max(1) + x / 128;
    ((bp * 256 + page * 8192 + BT32[((y % 64) / 16) as usize][((x % 128) / 16) as usize] * 256 + CT8[(y % 16) as usize][(x % 16) as usize]) as usize) % SIZE
}
/// nibble address
fn a4(bp: u32, bw: u32, x: u32, y: u32) -> usize {
    let page = (y / 128) * (bw / 2).max(1) + x / 128;
    let c = CT4H[(y % 8) as usize][(x % 32) as usize] + if y % 16 >= 8 { 256 } else { 0 };
    ((bp * 512 + page * 16384 + BT4[((y % 128) / 16) as usize][((x % 128) / 32) as usize] * 512 + c) as usize) % (SIZE * 2)
}

impl Vram {
    pub fn new() -> Self { Vram { mem: vec![0; SIZE] } }

    /// Host-to-local transfer of one upload at texel (0, 0).
    pub fn write(&mut self, d: &[u8], u: &gs::Upload) { self.write_at(d, u, 0, 0); }

    /// [`Self::write`] at texel (`x0`, `y0`) of the buffer (TRXPOS DSAX, DSAY)
    pub fn write_at(&mut self, d: &[u8], u: &gs::Upload, x0: u32, y0: u32) {
        let (bp, bw, w, h) = (u.dbp as u32, u.dbw as u32, u.width, u.height);
        let src = &d[u.data.clone()];
        match u.psm {
            0x00 => for y in 0..h { for x in 0..w {
                let s = ((y * w + x) * 4) as usize;
                if s + 4 > src.len() { return; }
                let a = a32(bp, bw, x0 + x, y0 + y);
                self.mem[a..a + 4].copy_from_slice(&src[s..s + 4]);
            } },
            0x13 => for y in 0..h { for x in 0..w {
                let s = (y * w + x) as usize;
                if s >= src.len() { return; }
                let a = a8(bp, bw, x0 + x, y0 + y);
                self.mem[a] = src[s];
            } },
            0x14 => for y in 0..h { for x in 0..w {
                let p = (y * w + x) as usize;
                if p / 2 >= src.len() { return; }
                let v = (src[p / 2] >> ((p & 1) * 4)) & 15;
                let n = a4(bp, bw, x0 + x, y0 + y);
                let (byte, sh) = (n / 2, (n & 1) * 4);
                self.mem[byte] = (self.mem[byte] & !(15 << sh)) | (v << sh);
            } },
            _ => {}
        }
    }

    fn px32(&self, bp: u32, bw: u32, x: u32, y: u32) -> [u8; 4] {
        let a = a32(bp, bw, x, y);
        [self.mem[a], self.mem[a + 1], self.mem[a + 2], self.mem[a + 3]]
    }

    /// Palette for a TEX0 (CSM1 layout, CSA offset for 4-bit).
    pub fn palette(&self, t: gs::Tex0) -> Vec<[u8; 4]> {
        let n = if t.psm == 0x14 { 16 } else { 256 };
        (0..n).map(|i| {
            let e = if t.psm == 0x14 { t.csa as usize * 16 + i } else { i };
            let p = tim2::unswizzle_clut(e); // CSM1: linear position inside the 16x16 CLUT
            let c = self.px32(t.cbp as u32, 1, (p % 16) as u32, (p / 16) as u32);
            [c[0], c[1], c[2], tim2::ps2_alpha(c[3])]
        }).collect()
    }

    /// Sample a w x h region of the TEX0 texture starting at texel (x0, y0).
    pub fn sample(&self, t: gs::Tex0, x0: u32, y0: u32, w: u32, h: u32) -> Vec<u8> { self.sample_alpha(t, x0, y0, w, h, false) }

    /// As `sample`; with `raw` the alpha byte is the GS value (0x80 = 1.0, up to ~2.0).
    pub fn sample_alpha(&self, t: gs::Tex0, x0: u32, y0: u32, w: u32, h: u32, raw: bool) -> Vec<u8> {
        let mut pal = if matches!(t.psm, 0x13 | 0x14) { self.palette(t) } else { vec![] };
        if raw && !pal.is_empty() {
            let n = pal.len();
            for (i, p) in pal.iter_mut().enumerate().take(n) {
                let e = if t.psm == 0x14 { t.csa as usize * 16 + i } else { i };
                let q = tim2::unswizzle_clut(e);
                p[3] = self.px32(t.cbp as u32, 1, (q % 16) as u32, (q / 16) as u32)[3];
            }
        }
        let (bp, bw) = (t.tbp as u32, t.tbw as u32);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let c = match t.psm {
                    0x13 => pal[self.mem[a8(bp, bw, x, y)] as usize],
                    0x14 => { let n = a4(bp, bw, x, y); pal[((self.mem[n / 2] >> ((n & 1) * 4)) & 15) as usize] }
                    _ => { let c = self.px32(bp, bw, x, y); [c[0], c[1], c[2], if raw { c[3] } else { tim2::ps2_alpha(c[3]) }] }
                };
                out.extend_from_slice(&c);
            }
        }
        out
    }
}
