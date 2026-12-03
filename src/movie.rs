//! The movies (NTSC files 48-75, PAL 177-204; movie m is file 48 + m, 0x215390): MPEG-2 video (640 x 448, 29.97 a
//! second) with its PS-ADPCM sound between the pictures (every 0x14800 bytes, 0x13800 of video then 0x1000 of sound;
//! t4conv's video.rs), as OpenKumite plays Tekken Tag's: each picture a JPEG in a Motion-JPEG AVI, the sound a FLAC.
//! The player (0x228580) takes from the movie table (NTSC 0x31D690, PAL 0x31FDD0; 16 bytes a movie: u32 movie,
//! i16 the frame its sound starts at, i16 the frame it is cut at (10000: none), u32 1, u32 the sound kept after it).

use crate::adpcm;
use anyhow::{Result, bail};
use ok_converter_common::psx;

/// The JPEGs' quality (Tekken Tag's movies').
const QUALITY: u8 = 85;
const CHUNK: usize = 0x14800;
const VIDEO_PART: usize = 0x13800;
const AUDIO_PART: usize = 0x1000;

/// What the movie table says of a movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    pub audio_start: i16,
    pub cut: i16,
    pub keep_audio: bool,
}

/// Movie `m`'s entry of the movie table at file offset `t` of the executable.
pub fn play(elf: &[u8], t: usize, m: usize) -> Option<Play> {
    let &[m0, m1, m2, m3, a0, a1, c0, c1, _, _, _, _, k, ..] = elf.get(t + 16 * m..t + 16 * m + 16)? else {
        return None;
    };
    (u32::from_le_bytes([m0, m1, m2, m3]) as usize == m).then(|| Play {
        audio_start: i16::from_le_bytes([a0, a1]),
        cut: i16::from_le_bytes([c0, c1]),
        keep_audio: k != 0,
    })
}

/// A 0x1000-byte block of PS-ADPCM frames (filters 0-4, shifts 0-12, flags of a stream).
fn looks_adpcm(b: &[u8]) -> bool {
    let n = b.len() / 16;
    n > 0
        && b.as_chunks::<16>()
            .0
            .iter()
            .filter(|&&[h, flag, ..]| h >> 4 <= 4 && h & 15 <= 12 && matches!(flag, 0 | 2 | 3 | 6 | 7))
            .count()
            * 100
            >= n * 95
}

/// The movie's video elementary stream and its sound blocks (none when its first blocks are not sound).
pub fn demux(d: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let slot = |i: usize| d.get(VIDEO_PART + i * CHUNK..VIDEO_PART + i * CHUNK + AUDIO_PART);
    if !(0..8).all(|i| slot(i).is_some_and(looks_adpcm)) {
        return (d.to_vec(), Vec::new());
    }
    let (mut v, mut a) = (Vec::with_capacity(d.len()), Vec::new());
    for c in d.chunks(CHUNK) {
        v.extend_from_slice(c.get(..VIDEO_PART).unwrap_or(c));
        a.extend_from_slice(c.get(VIDEO_PART..).unwrap_or_default());
    }
    (v, a)
}

/// BT.601 limited-range YCbCr to RGB, as the PS2's IPU converts it, chroma 4:2:0 (Tekken Tag's movie.rs).
fn rgb(p: &filmcraft_mpeg2v::Picture) -> Vec<u8> {
    let (w, h, cw) = (p.width as usize, p.height as usize, p.chroma_width() as usize);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let c = y / 2 * cw + x / 2;
            let (l, cb, cr) = (
                298 * (i32::from(p.y.get(y * w + x).copied().unwrap_or(16)) - 16),
                i32::from(p.cb.get(c).copied().unwrap_or(128)) - 128,
                i32::from(p.cr.get(c).copied().unwrap_or(128)) - 128,
            );
            for v in [l + 409 * cr, l - 100 * cb - 208 * cr, l + 516 * cb] {
                out.push(((v + 128) >> 8).clamp(0, 255) as u8);
            }
        }
    }
    out
}

/// A converted movie: the AVI, its pictures, its rate, the decoder's errors (0 on a good copy of the disc) and its
/// sound as a FLAC (None: silent).
pub struct Converted {
    pub avi: Vec<u8>,
    pub frames: usize,
    pub fps: u32,
    pub errors: usize,
    pub flac: Option<Vec<u8>>,
}

/// Movie file `d` played as the table's `p` says: its pictures up to the cut, its sound from `audio_start` (silence
/// before it).
pub fn convert(d: &[u8], p: Play) -> Result<Converted> {
    let (es, sound) = demux(d);
    let cut = usize::try_from(p.cut).ok().filter(|&c| c > 0).unwrap_or(usize::MAX);
    let mut dec = filmcraft_mpeg2v::Decoder::new();
    let (mut jpegs, mut size, mut fps) = (Vec::new(), (0, 0), 30);
    let mut encode = |pictures: Vec<filmcraft_mpeg2v::Picture>, jpegs: &mut Vec<Vec<u8>>| -> Result<()> {
        for p in pictures {
            if jpegs.len() >= cut {
                break;
            }
            if p.chroma != filmcraft_mpeg2v::ChromaFormat::Yuv420 {
                bail!("a movie picture is not 4:2:0");
            }
            size = (p.width, p.height);
            fps = p.info.frame_rate.map_or(30, |(n, d)| (n + d / 2) / d.max(1)).max(1);
            let mut j = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, QUALITY).encode(
                &rgb(&p),
                p.width,
                p.height,
                image::ExtendedColorType::Rgb8,
            )?;
            jpegs.push(j);
        }
        Ok(())
    };
    for (k, au) in filmcraft_mpeg2v::access_units(&es).into_iter().enumerate() {
        if jpegs.len() >= cut {
            break;
        }
        encode(dec.decode(es.get(au).unwrap_or_default(), k as i64).unwrap_or_default(), &mut jpegs)?;
    }
    encode(dec.flush(), &mut jpegs)?;
    if jpegs.is_empty() {
        bail!("the movie has no pictures");
    }
    let flac = if sound.is_empty() {
        None
    } else {
        let pcm = adpcm::decode(&sound, adpcm::detect_stereo(&sound));
        let [l, r] = &pcm[..] else { bail!("the movie's sound is not stereo") };
        // its rate: the one that makes the sound as long as the whole movie's pictures (44.1 kHz on every movie)
        let secs = es.windows(4).filter(|w| w == &[0, 0, 1, 0]).count() as f64 * 1001.0 / 30000.0;
        let rate = [22050u32, 32000, 44100, 48000]
            .into_iter()
            .min_by(|a, b| {
                (l.len() as f64 / *a as f64 - secs).abs().total_cmp(&(l.len() as f64 / *b as f64 - secs).abs())
            })
            .unwrap_or(44100);
        // (its start: that many 29.97 Hz frames of silence first)
        let lead = usize::try_from(p.audio_start).unwrap_or(0) * rate as usize * 1001 / 30000;
        let mut samples = vec![0i16; 2 * lead];
        samples.extend(l.iter().zip(r).flat_map(|(a, b)| [*a, *b]));
        Some(psx::flac(&psx::Pcm { rate, channels: 2, samples })?)
    };
    Ok(Converted { frames: jpegs.len(), avi: psx::avi(&jpegs, size.0, size.1, fps), fps, errors: dec.errors(), flac })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_comes_out_between_the_pictures() {
        // 8 chunks + a short one: video bytes 1, sound frames (filter 0, shift 2, flag 2)
        let mut d = vec![];
        for _ in 0..8 {
            d.extend(vec![1u8; VIDEO_PART]);
            d.extend([[2u8, 2].as_slice(), &[0; 14]].concat().repeat(AUDIO_PART / 16));
        }
        d.extend([1, 1, 1]);
        let (v, a) = demux(&d);
        assert_eq!((v.len(), a.len()), (8 * VIDEO_PART + 3, 8 * AUDIO_PART));
        assert!(v.iter().all(|&b| b == 1));
        // no sound: as it is
        assert_eq!(demux(&[1; 100]).0.len(), 100);
        assert!(convert(&[1; 100], Play { audio_start: 0, cut: 10000, keep_audio: false }).is_err());
        // the table's entry
        let mut elf = vec![0u8; 32];
        elf[0] = 5; // (not movie 0's)
        elf[16..32].copy_from_slice(&[1, 0, 0, 0, 40, 0, 0x3a, 0x0e, 1, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(play(&elf, 0, 1), Some(Play { audio_start: 40, cut: 3642, keep_audio: true }));
        assert_eq!(play(&elf, 0, 0), None);
    }
}
