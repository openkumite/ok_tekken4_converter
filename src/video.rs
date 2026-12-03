//! FMV conversion: DATA.BIN video entries are MPEG-2 video (640x448, 29.97 fps)
//! interleaved with PS-ADPCM stereo audio: every 0x14800 bytes, 0x13800 bytes of video
//! are followed by a 0x1000-byte audio block (verified on all entries: every audio slot
//! decodes as ADPCM frames). Fed whole to a decoder, the audio blocks corrupted hundreds of
//! frames per video (green blocks). `demux` splits them; ffmpeg transcodes to MP4 / WebM
//! with the audio muxed in.
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

pub fn ffmpeg_available() -> bool {
    Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn run(args: &[&str]) -> Result<()> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .context("running ffmpeg")?;
    if !out.status.success() {
        bail!("ffmpeg failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(())
}

const CHUNK: usize = 0x14800;
const VIDEO_PART: usize = 0x13800;
const AUDIO_PART: usize = 0x1000;

fn looks_adpcm(b: &[u8]) -> bool {
    let n = b.len() / 16;
    n > 0 && b.chunks_exact(16).filter(|f| f[0] >> 4 <= 4 && f[0] & 15 <= 12 && matches!(f[1], 0 | 2 | 3 | 6 | 7)).count() * 100 >= n * 95
}

/// Split an interleaved FMV into (video elementary stream, audio ADPCM). Streams without
/// the interleave come back unchanged with no audio.
pub fn demux(d: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let slots: Vec<usize> = (0..).map(|i| VIDEO_PART + i * CHUNK).take_while(|&o| o + AUDIO_PART <= d.len()).collect();
    if slots.is_empty() || !slots.iter().take(8).all(|&o| looks_adpcm(&d[o..o + AUDIO_PART])) { return (d.to_vec(), Vec::new()); }
    let (mut v, mut a) = (Vec::with_capacity(d.len()), Vec::with_capacity(slots.len() * AUDIO_PART));
    let mut p = 0;
    for &o in &slots { v.extend_from_slice(&d[p..o]); a.extend_from_slice(&d[o..o + AUDIO_PART]); p = o + AUDIO_PART; }
    v.extend_from_slice(&d[p..]);
    (v, a)
}

fn inputs<'a>(src: &'a str, audio: Option<&'a str>) -> Vec<&'a str> {
    let mut v = vec!["-r", "30000/1001", "-f", "mpegvideo", "-i", src];
    if let Some(a) = audio { v.extend_from_slice(&["-i", a, "-map", "0:v", "-map", "1:a", "-shortest"]); }
    v
}

pub fn to_mp4(src: &Path, audio: Option<&Path>, dst: &Path) -> Result<()> {
    let (s, a) = (src.to_string_lossy(), audio.map(|a| a.to_string_lossy()));
    let mut args = inputs(&s, a.as_deref());
    args.extend_from_slice(&["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"]);
    let d = dst.to_string_lossy();
    args.push(&d);
    run(&args)
}

pub fn to_webm(src: &Path, audio: Option<&Path>, dst: &Path) -> Result<()> {
    let (s, a) = (src.to_string_lossy(), audio.map(|a| a.to_string_lossy()));
    let mut args = inputs(&s, a.as_deref());
    args.extend_from_slice(&["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-row-mt", "1", "-deadline", "good", "-cpu-used", "4", "-c:a", "libopus", "-b:a", "128k"]);
    let d = dst.to_string_lossy();
    args.push(&d);
    run(&args)
}

/// Poster frame at 3 s (output seeking: decodes from the start, so no half-decoded GOP).
pub fn poster(src: &Path, dst: &Path) -> Result<()> {
    run(&["-r", "30000/1001", "-f", "mpegvideo", "-i", &src.to_string_lossy(), "-ss", "3", "-frames:v", "1", &dst.to_string_lossy()])
}

/// Number of coded pictures (picture start code 00 00 01 00).
pub fn picture_count(d: &[u8]) -> usize {
    d.windows(4).filter(|w| w == &[0, 0, 1, 0]).count()
}

pub fn duration(path: &Path) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Some FMVs contain damaged GOPs that make ffmpeg abort mid-stream. Split at
/// sequence headers, decode-test each GOP, and keep only the ones that decode.
/// Returns the cleaned stream and the number of GOPs dropped.
pub fn sanitize(d: &[u8], scratch: &Path) -> Result<(Vec<u8>, usize)> {
    let mut starts: Vec<usize> =
        d.windows(4).enumerate().filter(|(_, w)| w == &[0, 0, 1, 0xb3]).map(|(i, _)| i).collect();
    starts.push(d.len());
    let mut out = Vec::with_capacity(d.len());
    let mut dropped = 0;
    for w in starts.windows(2) {
        let gop = &d[w[0]..w[1]];
        std::fs::write(scratch, gop)?;
        let ok = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "quiet", "-r", "30000/1001", "-f", "mpegvideo", "-i"])
            .arg(scratch)
            .args(["-f", "null", "-"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok { out.extend_from_slice(gop) } else { dropped += 1 }
    }
    std::fs::remove_file(scratch).ok();
    Ok((out, dropped))
}
