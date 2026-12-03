//! A costume's cloth as the PS2 loads it (0x245A00): its CLT section (model section n + 9: "CLT\0", the mesh's VIF
//! batches, at +0x1C the simulation's record, relocated by 0x2459D8 / 0x2456C0) and its parameters (section n + 12's
//! record of key 0, made by 0x245B90), for OpenKumite's step of it (kumite_game::t4cloth, the PS2's 0x18FD30).
//!
//! The record (offsets from it): +8 the game node whose world matrix carries the cloth (file bone + 1), +0xC / +0x10
//! the pinned particles' count and rest places (vec4, that node's space), +0x14 their rest normals, +0x1C / +0x20 the
//! free particles' count and rest places; +0x18 / +0x24 the particles (0x60 bytes: +0x50 the anchor particle, +0x54
//! its reach), +0x28 / +0x2C the springs (`{i32 a, i32 b, f32 rest, f32}`), +0x30 the collision groups (`count`, then
//! offsets from there to `{u32 body (type << 16 | id), n, n x {i32 count, i32 first particle}}`), +0x38 the normals' strips
//! (`{i16 count, i8 flag, i8 last, count x i32 particle}`), +0x3C the weight the parameters share out. A particle is
//! one index over the pins, then the free ones (contiguous, 0x245DA8).

use crate::stage::Batch;
use serde_json::{Value, json};

pub struct Cloth {
    /// The mesh (mm, from the floor below the model's root).
    pub batches: Vec<Batch>,
    /// The file bone carrying it.
    pub bone: usize,
    /// Every particle's rest place (the bone's space): the pins, then the free ones.
    pub rest: Vec<[f32; 3]>,
    /// Each of the batches' vertices' particle (u32::MAX: none), in their order.
    pub verts: Vec<u32>,
    /// The pack's `cloth` (kumite_game::t4cloth::ClothData).
    pub json: Value,
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o.checked_add(4)?)?.try_into().ok()?))
}

fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    u32_at(d, o).map(f32::from_bits)
}

fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_le_bytes(d.get(o..o.checked_add(2)?)?.try_into().ok()?))
}

fn vec3(d: &[u8], o: usize) -> Option<[f32; 3]> {
    Some([f32_at(d, o)?, f32_at(d, o + 4)?, f32_at(d, o + 8)?])
}

/// The parameters 0x245B90 makes of record `r` (0x40 bytes: i16 at +0x28..+0x36 and +0x3C; 0x245A80's when the
/// section has none of key 0) and the record's weight `weight` over `count` particles: gravity, +4 the force's
/// share, +8 stiffness, +0xC the normals' damping, +0x10 the speed kept, +0x14 the anchors' pull, +0x18 friction,
/// +0x1C bounce, +0x38 the wind's share. f32 in the PS2's order.
fn params(r: Option<&[u8]>, weight: f32, count: usize) -> [f32; 9] {
    let h = |o: usize| f32::from(r.and_then(|r| i16_at(r, o)).unwrap_or(0));
    let raw: [f32; 9] = match r {
        Some(_) => [0x28, 0x2A, 0x2C, 0x2E, 0x30, 0x32, 0x34, 0x36, 0x3C].map(h),
        None => [50.0, 50.0, 20.0, 30.0, 5.0, 80.0, 10.0, 1.0, 50.0],
    };
    let w = weight / count as f32;
    [
        -raw[0] / 50.0 * 9800.0 / 3600.0,
        1.0 / (raw[1] / 5000.0 * w),
        raw[2] / 20000.0 * w,
        raw[3] / 100.0 * w,
        1.0 - raw[4] / 100.0,
        raw[5] / 100.0,
        (raw[6] as i32 * raw[6] as i32) as f32 / 1_000_000.0,
        -raw[7] / 100.0,
        raw[8] / 5.0,
    ]
}

/// The cloth of CLT section `c` with parameters section `p` (None when `c` is no CLT or its record does not read).
pub fn parse(c: &[u8], p: &[u8]) -> Option<Cloth> {
    if c.len() <= 0x40 || !c.starts_with(b"CLT\0") {
        return None;
    }
    let end = (u32_at(c, 0x34)? as usize).checked_add(0x20)?.min(c.len());
    let batches = if end > 0x40 { crate::stage::parse(c.get(..end)?) } else { vec![] };
    let s = u32_at(c, 0x1C)? as usize;
    let at = |k: usize| -> Option<usize> { s.checked_add(u32_at(c, s + k)? as usize) };
    let count = |k: usize| -> Option<usize> { Some((u32_at(c, s + k)? as usize).min(c.len() / 16)) };
    let (np, nf) = (count(0xC)?, count(0x1C)?);
    let total = np + nf;
    let index = |o: usize| -> Option<u32> { u32_at(c, o).filter(|&i| (i as usize) < total) };
    let pins: Vec<[f32; 3]> = (0..np).map(|i| vec3(c, at(0x10)? + 16 * i)).collect::<Option<_>>()?;
    let normals: Vec<[f32; 3]> = (0..np).map(|i| vec3(c, at(0x14)? + 16 * i)).collect::<Option<_>>()?;
    let free: Vec<[f32; 3]> = (0..nf).map(|i| vec3(c, at(0x20)? + 16 * i)).collect::<Option<_>>()?;
    let anchors: Vec<(u32, f32)> = (0..nf)
        .map(|i| Some((index(at(0x24)? + 0x60 * i + 0x50)?, f32_at(c, at(0x24)? + 0x60 * i + 0x54)?)))
        .collect::<Option<_>>()?;
    let springs: Vec<(u32, u32, f32)> = (0..count(0x28)?)
        .map(|i| {
            let o = at(0x2C)? + 16 * i;
            Some((index(o)?, index(o + 4)?, f32_at(c, o + 8)?))
        })
        .collect::<Option<_>>()?;
    let g = at(0x30)?;
    let groups: Vec<Value> = (0..(u32_at(c, g)? as usize).min(c.len() / 4))
        .map(|k| {
            let o = g.checked_add(u32_at(c, g + 4 + 4 * k)? as usize)?;
            let body = u32_at(c, o)?;
            let parts: Vec<u32> = (0..(u32_at(c, o + 4)? as usize).min(c.len() / 8))
                .map(|e| {
                    let (n, first) = (u32_at(c, o + 8 + 8 * e)?, index(o + 12 + 8 * e)?);
                    Some((first..first.saturating_add(n)).filter(|&i| (i as usize) < total).collect::<Vec<_>>())
                })
                .collect::<Option<Vec<_>>>()?
                .concat();
            Some(json!([body >> 16, body & 0xFFFF, parts]))
        })
        .collect::<Option<_>>()?;
    let mut strips = vec![];
    let mut o = at(0x38)?;
    loop {
        let n = usize::try_from(i16_at(c, o)?).ok()?;
        let (flag, last) = (*c.get(o + 2)?, *c.get(o + 3)?);
        let list: Vec<u32> = (0..n).map(|i| index(o + 4 + 4 * i)).collect::<Option<_>>()?;
        strips.push(json!([flag != 0, list]));
        o += 4 + 4 * n;
        if last != 0 {
            break;
        }
    }
    // (0x245B20: the record of key 0, +0x20, among the section's `count` 0x40-byte ones from +4)
    let rec = (0..(u32_at(p, 0).unwrap_or(0) as usize).min(p.len() / 0x40))
        .map(|k| 4 + 0x40 * k)
        .find(|&r| u32_at(p, r + 0x20) == Some(0))
        .and_then(|r| p.get(r..r + 0x40));
    let params = params(rec, f32_at(c, s + 0x3C)?, total.max(1));
    let bone = (u32_at(c, s + 8)? as usize).checked_sub(1)?;
    let rest = [pins.clone(), free.clone()].concat();
    // the vertex -> particle map (the CLT's +0x14: `{i16 sim, i16 particle, i32 offset}` up to a negative one, 0x1939C0:
    // the particle's normal and place written at `offset` into the mesh): each vertex by the place it holds there
    let mut map = vec![];
    let mut o = u32_at(c, 0x14)? as usize;
    while let (Some(0..), Some(k @ 0..), Some(at)) =
        (i16_at(c, o), i16_at(c, o + 2), u32_at(c, o + 4).and_then(|a| i32::try_from(a).ok()))
    {
        map.push((vec3(c, at as usize + 12)?, k as u32));
        o += 8;
    }
    let verts =
        batches.iter().flat_map(|b| &b.pos).map(|p| map.iter().find(|m| m.0 == *p).map_or(u32::MAX, |m| m.1)).collect();
    let json = json!({"bone": bone, "pins": pins, "normals": normals, "free": free, "anchors": anchors,
        "springs": springs, "groups": groups, "strips": strips, "params": params});
    Some(Cloth { batches, bone, rest, verts, json })
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    /// Lei's first costume's parameters (slot 8) as 0x245B90 makes them: those its section stores (the tool's).
    #[test]
    fn the_parameters_are_the_pss() {
        let mut r = vec![0u8; 0x40];
        for (o, v) in [
            (0x28, 60i16),
            (0x2A, 80),
            (0x2C, 50),
            (0x2E, 100),
            (0x30, 10),
            (0x32, 50),
            (0x34, 0),
            (0x36, 13),
            (0x3C, 20),
        ] {
            r[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
        let p = super::params(Some(&r), 848875.44, 68);
        let want = [-3.2666664, 0.005006625, 31.208652, 12483.461, 0.90000004, 0.5, 0.0, -0.13, 4.0];
        for (a, b) in p.iter().zip(want) {
            assert!((a - b).abs() <= b.abs() * 1e-5, "{p:?}");
        }
    }
}
