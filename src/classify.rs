//! Content sniffing for DATA.BIN entries.
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// MPEG-1/2 elementary video stream (FMV).
    Video,
    /// Headerless Sony PS-ADPCM (VAG body), possibly interleaved stereo.
    Adpcm,
    /// Not identified yet (models, animations, stages, textures, code...).
    Unknown,
}

/// Length without trailing padding frames (16-byte frames filled with one
/// repeated byte, e.g. ASCII '0' = 0x30 that some sound banks end with).
pub fn trim_padding(d: &[u8]) -> usize {
    let mut n = d.len() - d.len() % 16;
    while n >= 16 {
        let f = &d[n - 16..n];
        if f.iter().all(|&b| b == f[0]) && f[0] != 0 { n -= 16; } else { break; }
    }
    n
}

pub fn is_adpcm(d: &[u8]) -> bool {
    if d.len() % 16 != 0 {
        return false;
    }
    let d = &d[..trim_padding(d)];
    if d.len() < 256 {
        return false;
    }
    let frames = d.len() / 16;
    // check up to 4096 evenly spread frames
    let step = (frames / 4096).max(1);
    let mut silent = 0;
    let mut checked = 0;
    for f in (0..frames).step_by(step) {
        let b = &d[f * 16..f * 16 + 16];
        if (b[0] >> 4) > 4 || (b[0] & 15) > 12 || b[1] > 7 {
            return false;
        }
        if b[2..].iter().all(|&x| x == 0) {
            silent += 1;
        }
        checked += 1;
    }
    // reject zero-filled or degenerate blocks
    silent * 10 < checked * 9
}

pub fn classify(head: &[u8], body: impl FnOnce() -> Vec<u8>) -> Kind {
    if head.len() >= 4 && head[..3] == [0, 0, 1] && matches!(head[3], 0xb3 | 0xba) {
        return Kind::Video;
    }
    if is_adpcm(&body()) {
        return Kind::Adpcm;
    }
    Kind::Unknown
}
