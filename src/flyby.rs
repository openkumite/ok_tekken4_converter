//! Stage camera fly-through: stage container section 12 (absent or empty on Stage M..P and HON-MARU).
//! The game plays it only as the looping 3D background of scene 11 (records screen; 0x1fd8a0 loads it,
//! camera player 0x21b4b8 in mode 9), not as the round intro: fighter intro cameras come from section 4
//! of each fighter's motion-bank container.
//! Format: a motion bank with one motion of 5 tracks (types 15, 14, 16, 1, 1), every channel shifted by 2,
//! raw i16 values. Frames 0 and 1 hold per-channel divisors S (x100) and offsets O (/10); shown frame k uses
//! v = sample(k + 2): eye = v[0..3] / (S * 0.01) + O * 10, target = v[3..6] / ... (mm), horizontal FOV =
//! v[6] / 100 degrees, cut when 1 - v[9] / 2000 < 0.01, roll = trunc(v[12] / 10000 * 32768 / pi) (16-bit angle).
//! The player smooths every key except the first and cuts (0x21d9e0, w = 0.5): eye and target averaged with
//! the previous output, the eye-target distance averaged too, FOV averaged; roll not. Loops at the end.
use crate::motion;
use serde_json::{Value, json};

fn u16_(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]])).unwrap_or(0) }

pub fn decode(sec: &[u8]) -> Option<Value> {
    let (keys, cuts) = decode_motion(sec, 0, 2000.0)?;
    Some(json!({"fps": 60, "keys": keys, "cuts": cuts,
        "format": "per frame [eye x y z, target x y z (metres, stage frame), roll (radians), vertical fov (degrees)]; loops; plays behind the records screen (scene 11)"}))
}

/// Fighter intro / win-pose cameras: section 4 of a fighter's motion-bank container, one camera motion per
/// index k (move command 0x80b3 with param 0x4000 | k, from the move's first frame; 0x21b328 camera mode 8).
/// Same format and smoothing as the fly-through (the cut test divides by 8000; same cuts on this data). Keys
/// are fighter-local: the game places them at the fighter (x, z when the command fires; y = floor) rotated by
/// its facing: three.js world = O + R_y(yaw + pi / 2) * local, yaw = the fighter's three.js rotation.y.
pub fn decode_bank(sec: &[u8]) -> Option<Value> {
    if sec.len() < 16 || u16_(sec, 0) != 1 { return None; }
    let count = u16_(sec, 2) as usize;
    let cams: Vec<Value> = (0..count).map(|k| match decode_motion(sec, k, 8000.0) {
        Some((keys, cuts)) => json!({"keys": keys, "cuts": cuts}),
        None => Value::Null,
    }).collect();
    cams.iter().any(|c| !c.is_null()).then(|| json!({"fps": 60, "cameras": cams,
        "format": "per camera: per frame [eye x y z, target x y z (metres, fighter-local: +x = the fighter's forward), roll, vertical fov]; plays once from the move's first frame"}))
}

/// Keys of camera motion `index` of a camera bank: [eye, target (metres), roll (rad), vertical fov (deg)].
fn decode_motion(sec: &[u8], index: usize, cut_div: f32) -> Option<(Vec<Value>, Vec<usize>)> {
    if sec.len() < 16 || u16_(sec, 0) != 1 { return None; }
    let (count, nt) = (u16_(sec, 2) as usize, u16_(sec, 4) as usize);
    if index >= count || nt < 5 { return None; }
    let off = (u32::from_le_bytes(sec.get(8 + 4 * index..12 + 4 * index)?.try_into().ok()?) & !1) as usize;
    // per-track types after the offsets: rotation types 5..8 are shifted by 4, the rest by 2
    let types: Vec<u16> = (0..nt).map(|t| u16_(sec, 8 + 4 * count + 2 * t)).collect();
    let m = sec.get(off..)?;
    let n = u16_(m, 0) as usize;
    if n < 4 { return None; }
    let s = |f: usize| motion::sample_n(m, f, nt, |t| if (5..=8).contains(&types[t]) { 4 } else { 2 });
    let (f0, f1) = (s(0), s(1));
    let sc: Vec<f32> = (0..6).map(|c| f0[c] as f32 * 0.01).collect();
    if sc.iter().any(|x| x.abs() < 1e-6) { return None; }
    let of: Vec<f32> = (0..6).map(|c| f1[c] as f32 * 10.0).collect();
    let mut keys = Vec::new();
    let mut cuts = Vec::new();
    let mut prev: Option<([f32; 3], [f32; 3], f32)> = None;
    for k in 0..n - 2 {
        let v = s(k + 2);
        let mut e = [0, 1, 2].map(|c| v[c] as f32 / sc[c] + of[c]);
        let mut t = [0, 1, 2].map(|c| v[3 + c] as f32 / sc[3 + c] + of[3 + c]);
        let mut f = v[6] as f32 / 100.0;
        let cut = 1.0 - v[9] as f32 / cut_div < 0.01;
        if cut { cuts.push(k); }
        if let (Some((pe, pt, pf)), false) = (prev, cut) {
            let eo = [0, 1, 2].map(|c| 0.5 * (e[c] + pe[c]));
            let to = [0, 1, 2].map(|c| 0.5 * (t[c] + pt[c]));
            let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            let d = 0.5 * (dist(e, t) + dist(pe, pt));
            let dir = [0, 1, 2].map(|c| eo[c] - to[c]);
            let l = dist(eo, to).max(1e-6);
            e = [0, 1, 2].map(|c| to[c] + dir[c] / l * d);
            t = to;
            f = 0.5 * (f + pf);
        }
        prev = Some((e, t, f));
        let roll_units = ((v[12] as f32 / 10000.0) * 32768.0 / std::f32::consts::PI).trunc();
        let roll = roll_units * std::f32::consts::TAU / 65536.0;
        // 640x480 frame: focal = 320 / tan(hfov / 2); vertical FOV for the gallery
        let vfov = 2.0 * (0.75 * (f.to_radians() / 2.0).tan()).atan();
        let r = |x: f32| (x * 10000.0).round() / 10000.0;
        keys.push(json!([r(e[0] * 0.001), r(e[1] * 0.001), r(e[2] * 0.001), r(t[0] * 0.001), r(t[1] * 0.001), r(t[2] * 0.001), r(roll), r(vfov.to_degrees())]));
    }
    Some((keys, cuts))
}
