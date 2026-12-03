//! Sony PS-ADPCM (SPU2 / VAG body) decoding, layout detection, WAV + OGG output.
use anyhow::Result;
use std::io::Write;
#[cfg(feature = "cli")]
use std::num::{NonZeroU32, NonZeroU8};
use std::path::Path;

const F0: [i32; 5] = [0, 60, 115, 98, 122];
const F1: [i32; 5] = [0, 0, -52, -55, -60];

/// Decode a contiguous run of 16-byte frames for one channel.
pub fn decode_mono(data: &[u8], out: &mut Vec<i16>, hist: &mut (i32, i32)) {
    for frame in data.chunks_exact(16) {
        let shift = (frame[0] & 15) as i32;
        let filt = ((frame[0] >> 4) as usize).min(4);
        for &byte in &frame[2..] {
            for nib in [byte & 15, byte >> 4] {
                let s = ((nib as i16) << 12) as i32 >> shift.min(12);
                let v = s + ((hist.0 * F0[filt] + hist.1 * F1[filt]) >> 6);
                let v = v.clamp(-32768, 32767);
                hist.1 = hist.0;
                hist.0 = v;
                out.push(v as i16);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Layout {
    pub channels: u16,
    /// Bytes per channel block before switching channel (0 for mono).
    pub interleave: usize,
}

/// Split interleaved data into per-channel sample vectors.
pub fn decode(data: &[u8], layout: Layout) -> Vec<Vec<i16>> {
    let ch = layout.channels as usize;
    let mut out = vec![Vec::with_capacity(data.len() * 28 / 16 / ch); ch];
    let mut hist = vec![(0, 0); ch];
    if ch == 1 {
        decode_mono(data, &mut out[0], &mut hist[0]);
        return out;
    }
    let il = layout.interleave;
    for (n, block) in data.chunks(il).enumerate() {
        let c = n % ch;
        decode_mono(block, &mut out[c], &mut hist[c]);
    }
    let min = out.iter().map(Vec::len).min().unwrap_or(0);
    out.iter_mut().for_each(|v| v.truncate(min));
    out
}

/// Mean absolute first difference: smaller means a more plausible waveform.
fn roughness(s: &[i16]) -> f64 {
    if s.len() < 2 {
        return f64::MAX;
    }
    s.windows(2).map(|w| (w[1] as i32 - w[0] as i32).unsigned_abs() as f64).sum::<f64>() / s.len() as f64
}

/// Guess mono vs interleaved stereo by decoding a prefix under each layout and
/// keeping the smoothest result. Wrong layouts produce a discontinuity at every
/// block boundary, which shows up as extra roughness.
pub fn detect_layout(data: &[u8]) -> Layout {
    let probe = &data[..data.len().min(1 << 20)];
    let mut best = (Layout { channels: 1, interleave: 0 }, {
        let v = decode(probe, Layout { channels: 1, interleave: 0 });
        roughness(&v[0])
    });
    for il in [0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000] {
        if probe.len() < il * 4 {
            continue;
        }
        let l = Layout { channels: 2, interleave: il };
        let v = decode(probe, l);
        let r = (roughness(&v[0]) + roughness(&v[1])) / 2.0;
        // require a clear win over mono to avoid false stereo on short SFX
        if r < best.1 * 0.8 {
            best = (l, r);
        }
    }
    best.0
}

pub fn write_wav(path: &Path, chans: &[Vec<i16>], rate: u32) -> Result<()> {
    let ch = chans.len() as u16;
    let n = chans.first().map_or(0, Vec::len);
    let data_len = (n * ch as usize * 2) as u32;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data_len).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&ch.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&(rate * ch as u32 * 2).to_le_bytes())?;
    w.write_all(&(ch * 2).to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_len.to_le_bytes())?;
    for i in 0..n {
        for c in chans {
            w.write_all(&c[i].to_le_bytes())?;
        }
    }
    Ok(())
}

#[cfg(feature = "cli")]
pub fn write_ogg(path: &Path, chans: &[Vec<i16>], rate: u32) -> Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = vorbis_rs::VorbisEncoderBuilder::new(
        NonZeroU32::new(rate).unwrap(),
        NonZeroU8::new(chans.len() as u8).unwrap(),
        file,
    )?
    .build()?;
    let planar: Vec<Vec<f32>> =
        chans.iter().map(|c| c.iter().map(|&s| s as f32 / 32768.0).collect()).collect();
    let n = planar.first().map_or(0, Vec::len);
    let mut i = 0;
    while i < n {
        let end = (i + 4096).min(n);
        let block: Vec<&[f32]> = planar.iter().map(|c| &c[i..end]).collect();
        enc.encode_audio_block(&block)?;
        i = end;
    }
    enc.finish()?;
    Ok(())
}

/// Split a mono ADPCM stream into clips (frame ranges).
/// Banks that use SPU end flags (1 = end, 3 = end+repeat, 7 = loop end) are
/// split exactly at those frames. Streams without end flags are split at
/// runs of at least `min_gap` silent frames. Clips shorter than 8 frames are dropped.
pub fn split_clips(data: &[u8], min_gap: usize) -> Vec<std::ops::Range<usize>> {
    let frames = data.len() / 16;
    let flag = |f: usize| data[f * 16 + 1];
    let silent = |f: usize| data[f * 16 + 2..f * 16 + 16].iter().all(|&b| b == 0);
    let mut clips = Vec::new();
    if (0..frames).any(|f| matches!(flag(f), 1 | 3 | 7)) {
        let mut start = 0;
        for f in 0..frames {
            if matches!(flag(f), 1 | 3 | 7) {
                clips.push(start..f + 1);
                start = f + 1;
            }
        }
        if start < frames { clips.push(start..frames); }
    } else {
        let mut start: Option<usize> = None;
        let mut gap = 0;
        for f in 0..frames {
            if silent(f) {
                gap += 1;
                if gap == min_gap { if let Some(s) = start.take() { clips.push(s..f + 1 - gap); } }
            } else {
                if start.is_none() { start = Some(f); }
                gap = 0;
            }
        }
        if let Some(s) = start { clips.push(s..frames); }
    }
    clips.retain(|c| c.len() >= 8 && (c.start..c.end).any(|f| !silent(f)));
    clips.into_iter().map(|c| c.start * 16..c.end * 16).collect()
}

/// Stereo layout of interleaved music/FMV audio: the interleave whose two channels correlate
/// best (left and right of real stereo are similar; a wrong split pairs unrelated blocks).
/// FMVs: 0x200 (correlation ~0.34 vs <0.13 for the other splits on entry 75).
pub fn detect_stereo(data: &[u8]) -> Layout { stereo_score(data).0 }

/// The best stereo interleave and its left/right correlation (real stereo music: 0.56-0.86 on
/// entries 277-279; sound-effect banks: below 0.25).
pub fn stereo_score(data: &[u8]) -> (Layout, f64) {
    let probe = &data[..data.len().min(1 << 20)];
    let mut best = (Layout { channels: 2, interleave: 0x200 }, f64::MIN);
    for il in [0x100, 0x200, 0x400, 0x800, 0x1000] {
        if probe.len() < il * 4 { continue; }
        let l = Layout { channels: 2, interleave: il };
        let v = decode(probe, l);
        let n = v[0].len().min(v[1].len());
        if n < 2 { continue; }
        let (a, b) = (&v[0][..n], &v[1][..n]);
        let ma = a.iter().map(|&x| x as f64).sum::<f64>() / n as f64;
        let mb = b.iter().map(|&x| x as f64).sum::<f64>() / n as f64;
        let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
        for i in 0..n { let (x, y) = (a[i] as f64 - ma, b[i] as f64 - mb); sab += x * y; saa += x * x; sbb += y * y; }
        let c = sab / (saa * sbb).sqrt().max(1e-9);
        if c > best.1 { best = (l, c); }
    }
    best
}

/// Split an interleaved stereo stream into tracks: silence / end flags found on the left channel,
/// mapped back to whole interleave block pairs. Returns byte ranges of the interleaved data.
pub fn split_clips_stereo(data: &[u8], layout: Layout, min_gap: usize) -> Vec<std::ops::Range<usize>> {
    let il = layout.interleave.max(16);
    let left: Vec<u8> = data.chunks(2 * il).flat_map(|c| c[..c.len().min(il)].to_vec()).collect();
    split_clips(&left, min_gap).into_iter().map(|r| {
        let (a, b) = (r.start / il, r.end.div_ceil(il));
        (a * 2 * il)..(b * 2 * il).min(data.len())
    }).filter(|r| r.len() >= 2 * il).collect()
}
