//! Character select screen (scene 6) media.
//!
//! - Background: DATA.BIN entry 117 is an IPU movie (240x176, 75 frames). The container holds a
//!   16-byte header, then u16 w/16, u16 h/16, u16 frames, and a frame table of (u32 offset, u32 size)
//!   at +0x14 + 8i with offsets relative to +0x10. Each frame is decoded alone through ffmpeg's ipu
//!   demuxer (an 'ipum' header with one frame). Frames ffmpeg rejects are averaged from their neighbours.
//!   The frames are written as one JPEG atlas (10 columns) so the gallery can loop them exactly.
//! - Sound effects: SE records at EE 0x31b728 (8 bytes: u32 SPU offset, u16 pitch, u8, u8) index the
//!   bank in entry 3. Cursor move = SE 8, confirm and cancel = SE 9.
//! - Fighter voice on confirm: EE 0x30ed80[roster] (8-byte rows, low u16) = (bank 1 << 8) | record;
//!   bank 1 records sit at 0x7af0 in the zsiopdrv image (u32 sector, u32 size, ...) and point into entry 5.

use crate::adpcm;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va - VA + OFF..va - VA + OFF + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// (SPU offset in entry 3, sample rate) for SE 8 and SE 9
    pub se: Vec<(usize, u32)>,
    /// per roster index: byte range in entry 5
    pub voices: Vec<Option<(usize, usize)>>,
    /// mode select sounds: (SE id, SPU offset in entry 3, rate) for SE 8, 10, 11
    pub menu_se: Vec<(usize, usize, u32)>,
}

pub fn info(elf: &[u8]) -> Info {
    let mut out = Info::default();
    let se = |id: usize| at(elf, 0x31b728 + 8 * id, 8).map(|r| {
        // record: u32 SPU offset, u16 pitch (4096 = 48 kHz)
        let pitch = u16::from_le_bytes([r[4], r[5]]) as u32;
        (u32_(r, 0) as usize, if (0x200..0x4000).contains(&pitch) { pitch * 48000 / 4096 } else { 22050 })
    });
    out.se = [8, 9].into_iter().filter_map(se).collect();
    out.menu_se = [8, 10, 11].into_iter().filter_map(|id| se(id).map(|(o, r)| (id, o, r))).collect();
    let Some(img) = crate::bgm::driver_image(elf, crate::index::Release::NtscU) else { return out };
    let rec = |k: usize| img.get(0x7af0 + 16 * k..0x7af0 + 16 * k + 16).map(|r| ((u32_(r, 0) & 0xfff_ffff) as usize * 2048, u32_(r, 4) as usize));
    for roster in 0..25 {
        let v = at(elf, 0x30ed80 + 8 * roster, 4).map(|r| u32_(r, 0) & 0xffff).filter(|v| v >> 8 == 1 && (v & 0xff) < 61);
        out.voices.push(v.and_then(|v| rec((v & 0xff) as usize)));
    }
    out
}

/// One 16-byte-framed ADPCM sound starting at `off`, up to its end flag.
pub fn sound(d: &[u8], off: usize) -> Vec<i16> {
    let mut end = off;
    while end + 16 <= d.len() {
        end += 16;
        if d[end - 15] & 1 != 0 && end - off > 16 { break; }
    }
    let mut pcm = Vec::new();
    adpcm::decode_mono(&d[off.min(d.len())..end], &mut pcm, &mut (0, 0));
    pcm
}

fn ffmpeg(args: &[&str]) -> Result<bool> {
    Ok(Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "quiet", "-y"]).args(args).stderr(std::process::Stdio::null()).status()?.success())
}

pub const ATLAS_COLS: usize = 10;

/// Decode the IPU movie into `dst` (JPEG atlas). Returns (frames, width, height).
pub fn background(d: &[u8], scratch: &Path, dst: &Path) -> Result<(usize, usize, usize)> {
    let c = d.get(16..).context("short movie")?;
    if c.len() < 0x20 { bail!("short movie"); }
    let (w, h, n) = (u16::from_le_bytes([c[0], c[1]]) as usize * 16, u16::from_le_bytes([c[2], c[3]]) as usize * 16, u16::from_le_bytes([c[4], c[5]]) as usize);
    if n == 0 || n > 1000 || w == 0 || h == 0 { bail!("not an IPU movie"); }
    std::fs::create_dir_all(scratch)?;
    let png = |i: usize| scratch.join(format!("{i:03}.png"));
    let mut ok = vec![false; n];
    for i in 0..n {
        let (o, s) = (u32_(c, 0x14 + 8 * i) as usize, u32_(c, 0x18 + 8 * i) as usize);
        let Some(f) = c.get(0x10 + o..0x10 + o + s) else { continue };
        let mut b = Vec::with_capacity(s + 20);
        b.extend_from_slice(b"ipum");
        b.extend_from_slice(&((s + 20) as u32).to_le_bytes());
        b.extend_from_slice(&(w as u16).to_le_bytes());
        b.extend_from_slice(&(h as u16).to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(f);
        // the demuxer splits on a picture start code; one more after the frame closes it
        b.extend_from_slice(&[0, 0, 1, 0xb0]);
        let ipu = scratch.join("frame.ipu");
        std::fs::write(&ipu, &b)?;
        let p = png(i);
        let _ = std::fs::remove_file(&p);
        ok[i] = ffmpeg(&["-f", "ipu", "-i", ipu.to_str().unwrap(), "-frames:v", "1", p.to_str().unwrap()])? && p.exists();
    }
    if !ok.iter().any(|&k| k) { bail!("no IPU frame decoded"); }
    // fill rejected frames from the nearest decoded neighbours (the movie loops)
    for i in 0..n {
        if ok[i] { continue; }
        let prev = (1..n).map(|k| (i + n - k) % n).find(|&k| ok[k]).unwrap();
        let next = (1..n).map(|k| (i + k) % n).find(|&k| ok[k]).unwrap();
        let (a, b, o) = (png(prev), png(next), png(i));
        ffmpeg(&["-i", a.to_str().unwrap(), "-i", b.to_str().unwrap(), "-filter_complex", "blend=all_mode=average", "-frames:v", "1", o.to_str().unwrap()])?;
    }
    let rows = n.div_ceil(ATLAS_COLS);
    let pattern = scratch.join("%03d.png");
    if !ffmpeg(&["-i", pattern.to_str().unwrap(), "-vf", &format!("tile={ATLAS_COLS}x{rows}"), "-frames:v", "1", "-q:v", "2", dst.to_str().unwrap()])? {
        bail!("atlas failed");
    }
    Ok((n, w, h))
}

/// Write the select-screen sounds. Returns the voice file per roster index.
pub fn sounds(info: &Info, se_bank: &[u8], voice_bank: &[u8], dir: &Path) -> Result<(Vec<String>, Vec<Option<String>>)> {
    let mut se = Vec::new();
    for (k, &(off, rate)) in info.se.iter().enumerate() {
        let name = ["se_move.ogg", "se_confirm.ogg"][k.min(1)];
        adpcm::write_ogg(&dir.join(name), &[sound(se_bank, off)], rate)?;
        se.push(format!("select/{name}"));
    }
    let mut voices = Vec::new();
    for (r, v) in info.voices.iter().enumerate() {
        voices.push(match v.and_then(|(o, s)| voice_bank.get(o..o + s)) {
            Some(b) => {
                let mut pcm = Vec::new();
                adpcm::decode_mono(b, &mut pcm, &mut (0, 0));
                let name = format!("voice_{r:02}.ogg");
                adpcm::write_ogg(&dir.join(&name), &[pcm], 22050)?;
                Some(format!("select/{name}"))
            }
            None => None,
        });
    }
    Ok((se, voices))
}
