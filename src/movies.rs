//! FMV list: who owns each movie, how the game plays it and its subtitles.
//! - Movie m (0..27) is DATA.BIN entry 48 + m (0x215390). Player 0x228580; called at boot (movie 1), by the story
//!   flow's ending step (scene 0x1d, movie number from each fighter's story script at 0x2b8e60) and by the Theater
//!   (table 0x312ac0). Labels below follow those tables.
//! - Per-movie table 0x31d690 (16 bytes): u32 movie, i16 audio start frame, i16 cut frame (playback ends when the
//!   decoded picture number reaches it), u32 1, u32 keep-audio flag. Frames are picture numbers at 29.97 fps.
//! - Subtitles are drawn by the game over the video (0x229710): table 0x31d878 (8 bytes per movie: u32 cue list,
//!   u32 group g); group g's global line ids start at u32 0x31d958[g]. Cue records of 8 bytes: u16 flags, u16 start
//!   frame, u16 end frame, i16 line id (-1 ends). flags & 0xf = layout (0 bottom, 1 centre, 2/3 top, others draw two
//!   cues), 0x100 fade in, 0x200 fade out, 0x400 colour 0 instead of 7. Text: DATA.BIN entry 27 + g, u32 n, n x
//!   (u32 offset, u32 size), strings ended by 05 0d 0a, newline = line break.
use serde_json::{json, Value};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
const FPS: f64 = 30000.0 / 1001.0;

/// Gallery label of movie m (entry 48 + m), from the story scripts and the Theater table.
const LABELS: [&str; 28] = [
    "Opening (short, Theater)", "Opening (plays at boot)", "Paul", "Law", "Lei", "King", "Yoshimitsu", "Nina",
    "Hwoarang, part 1", "Hwoarang, part 2", "Xiaoyu (also Miharu)", "Christie (also Eddy)", "",
    "Jin, part 1", "Jin, part 2", "Jin, part 3", "Julia", "Kuma", "Panda", "Bryan", "Heihachi",
    "Kazuya, part 1", "Kazuya, part 2", "Lee and Violet, part 1", "Lee and Violet, part 2", "Steve", "Marduk", "Combot",
];

fn at(elf: &[u8], a: usize) -> Option<usize> { a.checked_sub(VA).map(|o| o + OFF).filter(|&o| o + 8 <= elf.len()) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn u16_(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }

pub struct Cue { pub flags: u16, pub start: u16, pub end: u16, pub line: usize }
pub struct Movie { pub entry: u16, pub label: &'static str, pub audio_start: i16, pub cut: i16, pub group: Option<usize>, pub cues: Vec<Cue> }

pub fn tables(elf: &[u8]) -> Vec<Movie> {
    (0..28).filter_map(|m| {
        let t = at(elf, 0x31d690 + 16 * m)?;
        let (audio_start, cut) = (u16_(elf, t + 4) as i16, u16_(elf, t + 6) as i16);
        let s = at(elf, 0x31d878 + 8 * m)?;
        let (list, g) = (u32_(elf, s) as usize, u32_(elf, s + 4) as usize);
        let base = at(elf, 0x31d958 + 4 * g).map(|o| u32_(elf, o) as usize);
        let mut cues = Vec::new();
        if let (Some(mut o), Some(base)) = (at(elf, list).filter(|_| list != 0), base) {
            while o + 8 <= elf.len() && cues.len() < 512 {
                let line = u16_(elf, o + 6) as i16;
                if line < 0 { break; }
                cues.push(Cue { flags: u16_(elf, o), start: u16_(elf, o + 2), end: u16_(elf, o + 4), line: (line as usize).saturating_sub(base) });
                o += 8;
            }
        }
        Some(Movie { entry: 48 + m as u16, label: LABELS[m], audio_start, cut, group: (list != 0 && g < 21).then_some(g), cues })
    }).collect()
}

/// Lines of a subtitle text entry (27 + g).
pub fn lines(d: &[u8]) -> Vec<String> {
    if d.len() < 4 { return Vec::new(); }
    let n = (u32_(d, 0) as usize).min(4096);
    (0..n).filter_map(|i| {
        let h = 4 + 8 * i;
        if h + 8 > d.len() { return None; }
        let (o, z) = (u32_(d, h) as usize, u32_(d, h + 4) as usize);
        let b = d.get(o..o.checked_add(z)?)?;
        let end = b.windows(3).position(|w| w == [5, 0x0d, 0x0a]).unwrap_or(b.len());
        Some(String::from_utf8_lossy(&b[..end]).replace("\r\n", "\n").replace('\r', "\n").trim_end().to_string())
    }).collect()
}

fn ts(frame: u16) -> String {
    let ms = (frame as f64 / FPS * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// WebVTT of a movie's cues. Vertical placement follows the layout style (y of the first line out of 448).
pub fn vtt(m: &Movie, text: &[String]) -> String {
    let mut s = String::from("WEBVTT\n\nSTYLE\n::cue(.c0) { color: #000; }\n\n");
    for (i, c) in m.cues.iter().enumerate() {
        let Some(t) = text.get(c.line).filter(|t| !t.is_empty()) else { continue };
        let lines = t.lines().count().max(1);
        let y = match (c.flags & 0xf, lines) { (1, 1) => 196, (1, _) => 182, (2 | 3, 1..=2) => 100, (2 | 3, _) => 90, (_, 1) => 366, (_, 2) => 352, _ => 342 };
        let pos = format!("line:{}% align:center position:50%", (y as f64 / 448.0 * 100.0).round());
        let body = if c.flags & 0x400 != 0 { format!("<c.c0>{}</c>", t) } else { t.clone() };
        s += &format!("{}\n{} --> {} {}\n{}\n\n", i + 1, ts(c.start), ts(c.end), pos, body);
    }
    s
}

pub fn doc(m: &Movie, vtt: Option<String>) -> Value {
    json!({"entry": m.entry, "label": m.label, "video": format!("video/{:04}", m.entry), "subtitles": vtt,
        "cut": (m.cut > 0 && m.cut < 10000).then(|| (m.cut as f64 / FPS * 1000.0).round() / 1000.0),
        "audio_delay": (m.audio_start > 0).then(|| (m.audio_start as f64 / FPS * 1000.0).round() / 1000.0)})
}
