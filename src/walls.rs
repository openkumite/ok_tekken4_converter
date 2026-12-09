//! An arena's walls (its file's part 9, `"MHO"`) as OpenKumite's walk grid: the cells a fighter's root cannot enter.
//!
//! MHO: a 0x30-byte text header (`"MHO    "`, version, date), then `u32` counts and offsets; at 0x64 `u32 count,
//! offset` of the wall records: each `u32 n, -1, ?, ?` and `n` quads of `4 x {f32 x, y, z, 1}` and the normal
//! `{f32 x, y, z, 0}` (upright: y 0), arena space; at 0x5C those of the pillars, each the same after a `{f32 x, y, z,
//! 1}` [H: its centre]. The rest (the cell grid at 0x58 over them) is not read.
//!
//! shortcut: the walls stop the fighters as a plain boundary (the grid the engine already has for Counter-Strike's
//! levels), not as Tekken 4 does (wall hits, splats); upgrade in phase 3 with the game's own collision.
use crate::u32le;
use serde_json::{Value, json};

/// Where the fighters' start puts the arena: Tekken Tag's places are arena space less `base`, turned so P1 -> P2 is +x.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub base: [f32; 3],
    pub cos: f32,
    pub sin: f32,
}

impl Place {
    /// A point of arena space in Tekken Tag's.
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        self.dir([p[0] - self.base[0], p[1] - self.base[1], p[2] - self.base[2]])
    }

    /// A direction (a turn about y).
    pub fn dir(&self, v: [f32; 3]) -> [f32; 3] {
        [v[0] * self.cos + v[2] * self.sin, v[1], -v[0] * self.sin + v[2] * self.cos]
    }
}

/// An arena's floor (its file's part 10, `"UNDNEW"` v0.001), arena space (mm): each polygon's flags, normal and 3 or 4
/// corners. After a 0x30-byte text header `u32 count, offset` of the groups; a group `{f32 centre x, y, z, r²}{u32
/// flags, count, bytes (with this header), 0}`, then its polygons `{f32 centre x, y, z, r²}{f32 normal x, y, z, u32
/// corners}` and the corners `{f32 x, y, z, 1}` (checked: the groups' bytes end each file exactly). A record outside the
/// data ends the list.
pub fn floors(und: &[u8]) -> Vec<(u32, [f32; 3], Vec<[f32; 3]>)> {
    let f = |o: usize| crate::f32le(und, o);
    let mut out = vec![];
    let (Some(n), Some(mut o)) = (u32le(und, 0x30), u32le(und, 0x34).map(|o| o as usize)) else { return out };
    for _ in 0..n.min(0x10000) {
        let (Some(flags), Some(count), Some(bytes)) = (u32le(und, o + 16), u32le(und, o + 20), u32le(und, o + 24))
        else {
            break;
        };
        let mut p = o + 0x20;
        for _ in 0..count.min(0x10000) {
            let (Some(nx), Some(ny), Some(nz), Some(k)) = (f(p + 16), f(p + 20), f(p + 24), u32le(und, p + 28)) else {
                return out;
            };
            let k = k.min(16) as usize;
            let corners: Option<Vec<[f32; 3]>> =
                (0..k).map(|j| Some([f(p + 32 + 16 * j)?, f(p + 36 + 16 * j)?, f(p + 40 + 16 * j)?])).collect();
            let Some(corners) = corners else { return out };
            out.push((flags, [nx, ny, nz], corners));
            p += 0x20 + 0x10 * k;
        }
        o += (bytes as usize).max(0x20);
    }
    out
}

/// The walls' quads (arena space, mm) and their normals (upright, outward from the wall's face).
pub fn faces(mho: &[u8]) -> Vec<([[f32; 3]; 4], [f32; 3])> {
    let f = |o: usize| crate::f32le(mho, o);
    quads_at(mho)
        .into_iter()
        .map(|(q, o)| (q, [f(o + 0x40).unwrap_or(0.0), f(o + 0x44).unwrap_or(0.0), f(o + 0x48).unwrap_or(0.0)]))
        .collect()
}

/// A grid cell (m), how far a root keeps off a wall (m), and how far the grid reaches from the start at most (m).
const CELL: f32 = 0.25;
const KEEP: f32 = 0.4;
/// How far off the walls the start's floor is walked when they leave it open (m): an opening up to twice it closes.
const CLOSE: f32 = 2.5;
const REACH: f32 = 150.0;
/// How far a root keeps off a person of the crowd (m): [`KEEP`] and the person's own half width.
const POST: f32 = 0.75;

/// The walls' quads, arena space (mm). A record outside the data ends the list.
pub fn quads(mho: &[u8]) -> Vec<[[f32; 3]; 4]> {
    quads_at(mho).into_iter().map(|q| q.0).collect()
}

/// [`quads`] and where each starts.
pub(crate) fn quads_at(mho: &[u8]) -> Vec<([[f32; 3]; 4], usize)> {
    let f = |o: usize| crate::f32le(mho, o);
    let mut out = vec![];
    // (the pillars', then the walls')
    for (at, skip) in [(0x5c, 0x10), (0x64, 0)] {
        let (Some(n), Some(mut o)) = (u32le(mho, at), u32le(mho, at + 4).map(|o| o as usize)) else { continue };
        for _ in 0..n.min(0x10000) {
            o += skip;
            let Some(quads) = u32le(mho, o) else { break };
            o += 0x10;
            for _ in 0..quads.min(0x10000) {
                let v = |k: usize| Some([f(o + 16 * k)?, f(o + 16 * k + 4)?, f(o + 16 * k + 8)?]);
                let (Some(a), Some(b), Some(c), Some(d)) = (v(0), v(1), v(2), v(3)) else { return out };
                out.push(([a, b, c, d], o));
                o += 0x50;
            }
        }
    }
    out
}

/// The walk grid (scene extras `walls`: `origin` and `cell` in m, `size` in cells, `rows` hex, bit set = blocked) of
/// the walls standing at the fighters' height (arena space `y` to 2 m over it), in Tekken Tag's place `at`: the cells
/// within [`KEEP`] of a wall are blocked, and every cell the start (the origin) cannot walk to. Walls with an opening
/// (a door to the airfield, a ramp out of the car park: arenas 0, 7) are closed: the floor is what the start reaches
/// with [`CLOSE`] kept off the walls, and [`KEEP`] from there; and the cells within [`POST`] of a person of the
/// arena's crowd (`posts`, m), who stand at the walls' foot. None: no wall there.
// (the quads' corners, and the cells of the n x n grid: indexed within them)
#[allow(clippy::indexing_slicing)]
pub fn grid(quads: &[[[f32; 3]; 4]], y: f32, at: &Place, posts: &[[f32; 2]]) -> Option<Value> {
    let mut segments = vec![];
    for q in quads.iter().filter(|q| {
        let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        lo < y + 2000.0 && hi > y
    }) {
        let p = q.map(|p| at.point(p)).map(|p| [p[0] / 1000.0, p[2] / 1000.0]);
        for k in 0..4 {
            let (a, b) = (p[k], p[(k + 1) % 4]);
            if a.iter().chain(&b).all(|v| v.abs() < REACH) {
                segments.push((a, b));
            }
        }
    }
    if segments.is_empty() {
        return None;
    }
    let n = (2.0 * REACH / CELL) as usize;
    let cell = |v: f32| ((v + REACH) / CELL).floor().clamp(0.0, (n - 1) as f32) as usize;
    let near = |keep: f32| {
        let mut blocked = vec![false; n * n];
        for (a, b) in &segments {
            let (x0, x1) = (cell(a[0].min(b[0]) - keep), cell(a[0].max(b[0]) + keep));
            let (z0, z1) = (cell(a[1].min(b[1]) - keep), cell(a[1].max(b[1]) + keep));
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let c = [(x as f32 + 0.5) * CELL - REACH, (z as f32 + 0.5) * CELL - REACH];
                    if distance(c, *a, *b) <= keep {
                        blocked[z * n + x] = true;
                    }
                }
            }
        }
        blocked
    };
    // the cells walked to from `from` (each `steps` at most), not blocked
    let walk = |blocked: &[bool], from: Vec<usize>, steps: usize| {
        let mut free = vec![false; n * n];
        from.iter().for_each(|&i| free[i] = true);
        let mut todo: std::collections::VecDeque<(usize, usize)> = from.into_iter().map(|i| (i, 0)).collect();
        while let Some((i, k)) = todo.pop_front() {
            let (x, z) = (i % n, i / n);
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < n).then(|| i + 1),
                (z > 0).then(|| i - n),
                (z + 1 < n).then(|| i + n),
            ];
            for j in next.into_iter().flatten() {
                if k < steps && !free[j] && !blocked[j] {
                    free[j] = true;
                    todo.push_back((j, k + 1));
                }
            }
        }
        free
    };
    let start = cell(0.0) * n + cell(0.0);
    let mut blocked = near(KEEP);
    for p in posts {
        let (x0, x1, z0, z1) = (cell(p[0] - POST), cell(p[0] + POST), cell(p[1] - POST), cell(p[1] + POST));
        for z in z0..=z1 {
            for x in x0..=x1 {
                let c = [(x as f32 + 0.5) * CELL - REACH, (z as f32 + 0.5) * CELL - REACH];
                blocked[z * n + x] |= distance(c, *p, *p) <= POST;
            }
        }
    }
    let mut free = walk(&blocked, vec![start], usize::MAX);
    let edge = |i: usize| i.is_multiple_of(n) || i % n == n - 1 || i / n == 0 || i / n == n - 1;
    if free.iter().enumerate().any(|(i, f)| *f && edge(i)) {
        let inner = walk(&near(CLOSE), vec![start], usize::MAX);
        let from = inner.iter().enumerate().filter(|f| *f.1).map(|f| f.0).collect();
        free = walk(&blocked, from, ((CLOSE - KEEP) / CELL).ceil() as usize + 1);
    }
    let (mut lo, mut hi) = ([n, n], [0, 0]);
    for (i, _) in free.iter().enumerate().filter(|f| *f.1) {
        let (x, z) = (i % n, i / n);
        (lo, hi) = ([lo[0].min(x), lo[1].min(z)], [hi[0].max(x), hi[1].max(z)]);
    }
    // (a cell of wall round it: off the grid is blocked anyway)
    let (lo, hi) = (lo.map(|v| v.saturating_sub(1)), hi.map(|v| (v + 1).min(n - 1)));
    let rows: Vec<String> = (lo[1]..=hi[1])
        .map(|z| {
            let bits: Vec<bool> = (lo[0]..=hi[0]).map(|x| !free[z * n + x]).collect();
            bits.chunks(8).map(|b| format!("{:02x}", b.iter().rev().fold(0u8, |v, &s| v << 1 | u8::from(s)))).collect()
        })
        .collect();
    let origin = [lo[0] as f32 * CELL - REACH, lo[1] as f32 * CELL - REACH];
    Some(json!({"origin": origin, "cell": CELL, "size": [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1], "rows": rows}))
}

/// Whether a point (m) of grid `g` is blocked, as OpenKumite reads it (kumite_sim::Walls::blocked): off the grid too.
// (serde_json's index: Null when missing, never a panic)
#[allow(clippy::indexing_slicing)]
pub fn blocked(g: &Value, x: f32, z: f32) -> bool {
    let f = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let cell = f(&g["cell"]).max(1e-3);
    let (cx, cz) = (((x - f(&g["origin"][0])) / cell).floor(), ((z - f(&g["origin"][1])) / cell).floor());
    let size = [g["size"][0].as_u64().unwrap_or(0) as f32, g["size"][1].as_u64().unwrap_or(0) as f32];
    if cx < 0.0 || cz < 0.0 || cx >= size[0] || cz >= size[1] {
        return true;
    }
    let (cx, cz) = (cx as usize, cz as usize);
    let row = g["rows"][cz].as_str().unwrap_or_default();
    let byte = row.get(2 * (cx / 8)..2 * (cx / 8) + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).unwrap_or(0xff);
    byte >> (cx % 8) & 1 != 0
}

/// The cells `[column, row]` of grid `g` blocked there but not in `without`, their centres within `reach` m of `at`
/// (x, z): what a breakable object alone blocks.
// (serde_json's index: Null when missing, never a panic)
#[allow(clippy::indexing_slicing)]
pub fn freed(g: &Value, without: &Value, at: [f32; 2], reach: f32) -> Vec<[usize; 2]> {
    let f = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let (cell, size) = (f(&g["cell"]), [0, 1].map(|k| g["size"][k].as_u64().unwrap_or(0) as usize));
    let centre = |x: usize, z: usize| {
        [f(&g["origin"][0]) + (x as f32 + 0.5) * cell, f(&g["origin"][1]) + (z as f32 + 0.5) * cell]
    };
    (0..size[1])
        .flat_map(|z| (0..size[0]).map(move |x| [x, z]))
        .filter(|&[x, z]| {
            let c = centre(x, z);
            (c[0] - at[0]).hypot(c[1] - at[1]) < reach && blocked(g, c[0], c[1]) && !blocked(without, c[0], c[1])
        })
        .collect()
}

/// The distance from `c` to the segment `a`-`b`.
fn distance(c: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let len = d[0] * d[0] + d[1] * d[1];
    let t = if len > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / len).clamp(0.0, 1.0) } else { 0.0 };
    let (x, z) = (e[0] - t * d[0], e[1] - t * d[1]);
    (x * x + z * z).sqrt()
}

/// A glb with `value` set as its scene's extras' `key` (None: not a glb this writer made).
pub fn with_extras(glb: &[u8], key: &str, value: Value) -> Option<Vec<u8>> {
    let len = u32le(glb, 12)? as usize;
    let mut doc: Value = serde_json::from_slice(glb.get(20..20 + len)?).ok()?;
    doc.get_mut("scenes")?.get_mut(0)?.get_mut("extras")?.as_object_mut()?.insert(key.into(), value);
    let mut text = serde_json::to_vec(&doc).ok()?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let bin = glb.get(20 + len..)?;
    let mut out = Vec::with_capacity(20 + text.len() + bin.len());
    out.extend_from_slice(glb.get(..8)?);
    out.extend_from_slice(&((20 + text.len() + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(bin);
    Some(out)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    /// A box of four walls round the start: inside free, the walls and outside blocked.
    #[test]
    fn a_box_of_walls_keeps_the_start_in() {
        let wall = |a: [f32; 2], b: [f32; 2]| {
            [[a[0], -1000.0, a[1]], [b[0], -1000.0, b[1]], [b[0], 5000.0, b[1]], [a[0], 5000.0, a[1]]]
        };
        let (lo, hi) = (-4000.0, 4000.0);
        let quads =
            [wall([lo, lo], [hi, lo]), wall([hi, lo], [hi, hi]), wall([hi, hi], [lo, hi]), wall([lo, hi], [lo, lo])];
        let g = grid(&quads, 0.0, &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 }, &[]).unwrap_or_default();
        let w = |x, z| blocked(&g, x, z);
        assert!(!w(0.0, 0.0) && !w(3.4, -3.4) && w(3.9, 0.0) && w(0.0, -4.0) && w(10.0, 0.0));
        // a person of the crowd at the wall's foot: the floor before them blocked too, the middle free
        let g = grid(&quads, 0.0, &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 }, &[[3.5, 0.0]]).unwrap_or_default();
        let w = |x, z| blocked(&g, x, z);
        assert!(w(2.9, 0.0) && !w(2.6, 0.0) && !w(2.9, 2.0) && !w(0.0, 0.0));
        // a wall far over the fighters' heads stops nobody
        assert!(
            grid(
                &quads.map(|q| q.map(|p| [p[0], p[1] + 9000.0, p[2]])),
                0.0,
                &Place { base: [0.0; 3], cos: 1.0, sin: 0.0 },
                &[]
            )
            .is_none()
        );
    }

    /// UNDNEW: two groups, a quad and a triangle; then one cut short (dropped).
    #[test]
    fn the_floor_reads_its_groups_polygons() {
        let mut d = vec![0u8; 0x40];
        d[0x30..0x34].copy_from_slice(&3u32.to_le_bytes());
        d[0x34..0x38].copy_from_slice(&0x40u32.to_le_bytes());
        let mut group = |flags: u32, polys: &[(f32, &[[f32; 3]])]| {
            let bytes: usize = 0x20 + polys.iter().map(|p| 0x20 + 0x10 * p.1.len()).sum::<usize>();
            d.extend([0.0f32; 4].iter().flat_map(|v| v.to_le_bytes()));
            d.extend([flags, polys.len() as u32, bytes as u32, 0].iter().flat_map(|v| v.to_le_bytes()));
            for (ny, c) in polys {
                d.extend([0.0f32; 4].iter().flat_map(|v| v.to_le_bytes()));
                d.extend([0.0, *ny, 0.0].iter().flat_map(|v: &f32| v.to_le_bytes()));
                d.extend((c.len() as u32).to_le_bytes());
                d.extend(c.iter().flat_map(|p| [p[0], p[1], p[2], 1.0]).flat_map(f32::to_le_bytes));
            }
        };
        group(1, &[(1.0, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]])]);
        group(0x2000, &[(-1.0, &[[0.0, 5.0, 0.0], [1.0, 5.0, 0.0], [1.0, 5.0, 1.0]])]);
        d.extend([0u8; 0x24]);
        let f = floors(&d);
        assert_eq!(f.len(), 2);
        assert_eq!(
            (f[0].0, f[0].2.len(), f[1].0, f[1].1, f[1].2[2]),
            (1, 4, 0x2000, [0.0, -1.0, 0.0], [1.0, 5.0, 1.0])
        );
    }

    #[test]
    fn extras_go_into_the_scene() {
        let doc = br#"{"scene":0,"scenes":[{"extras":{"drum":"model"}}]}"#;
        let mut glb = b"glTF\x02\0\0\0".to_vec();
        glb.extend_from_slice(&((20 + doc.len() + 8) as u32).to_le_bytes());
        glb.extend_from_slice(&(doc.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(doc);
        glb.extend_from_slice(b"\x00\0\0\0BIN\0");
        let out = with_extras(&glb, "walls", json!(1)).unwrap_or_default();
        let len = u32le(&out, 12).unwrap_or(0) as usize;
        let v: Value = serde_json::from_slice(&out[20..20 + len]).unwrap_or_default();
        assert_eq!(
            (v["scenes"][0]["extras"]["walls"].clone(), v["scenes"][0]["extras"]["drum"].clone()),
            (json!(1), json!("model"))
        );
        assert_eq!(
            (len % 4, &out[20 + len..], out.len() as u32),
            (0, &b"\x00\0\0\0BIN\0"[..], u32le(&out, 8).unwrap_or(0))
        );
    }
}
