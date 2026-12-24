//! An arena's breakable objects (Shinjuku's phone booths, Parking Area's columns, Building's, Mall's, Laboratory's and
//! Statue's): a POS record whose script waits to be started, its quads in the MHO walls.
//!
//! - POS (any of the arena's POS sections): +0x50 count, +0x54 offset of the 0x70-byte records (place +0x30, the
//!   script's id +0x64); +0x5C the first script `{u32 id, keys, next, key}`, a key `{u32 n, next, n x {command,
//!   value}}`, all offsets in the section. Scripts 100000-199999 run from the start (0x20D508); the others run only on
//!   the frames a wall hit gives them (0x20D6F8): command 0 waits `value` frames of that budget (written back: what is
//!   left), 1 starts effect `value` (under 100 the particles 0x23CAF8, else the debris model `value` - 100 and its
//!   sound, 0x23FA80) at the place, 2 / 3 show / hide the nodes of id `value` (+0xA6), 4 ends it (0x206D28 then takes
//!   its quads out of the walls).
//! - MHO: +0x34 count, +0x38 offset of the 0x60-byte objects: +0x40 type (3 a wall: its record at +0x44, the quads'
//!   count at +0x10 and the quads at +0x20; 9 a pillar: the count at +0, the quads at +0x10), +0x58 the POS record's id
//!   that breaks with it (-1 none; 0x20B430), +0x48 i16 id TEKKEN FORCE's events name it by (-1 none). +0x3C count,
//!   +0x40 offset of the 0x80-byte moving objects, the same fields: those with an id start locked, no hit breaking them
//!   till an event lets it (0x20B660 lists them with 1, 0x20B310 -> the script's +0x1D).
//! - POS +0x60 count, +0x64 offset of the debris models (0x209B98): a 0x60-byte place, then `{u32 model, count, count x
//!   node id}`.
//!
//! [V PCSX2 Shinjuku / Parking Area practice RAM (job t4break): the scripts' waits, the nodes' +0xA6 and the walls'
//! +0x5C as these rules give them]

use crate::u32le;
use std::collections::BTreeSet;

/// A breakable object: its record's id, place (arena space, mm) and z axis (the way its effects go out: 0x20D9E0),
/// its script's keys (`[command, value]`), the indices of its quads in [`crate::walls::quads`], the id TEKKEN FORCE's
/// events name its object by and whether it starts locked.
pub struct Break {
    pub id: u32,
    pub object: Option<i16>,
    pub locked: bool,
    pub place: [f32; 3],
    pub z: [f32; 3],
    pub keys: Vec<Vec<[u32; 2]>>,
    pub quads: Vec<usize>,
}

/// A POS section's scripts: id and keys.
pub(crate) fn scripts(p: &[u8]) -> Vec<(u32, Vec<Vec<[u32; 2]>>)> {
    let u = |o: usize| u32le(p, o).unwrap_or(0) as usize;
    let mut out = vec![];
    let mut s = u(0x5C);
    while s != 0 && s + 0x14 <= p.len() && out.len() < 1024 {
        let mut keys = vec![];
        let mut key = s + 0xC;
        for _ in 0..u(s + 4).min(64) {
            keys.push((0..u(key).min(64)).map(|c| [u(key + 8 + 8 * c) as u32, u(key + 12 + 8 * c) as u32]).collect());
            key = u(key + 4);
            if key == 0 || key + 8 > p.len() {
                break;
            }
        }
        out.push((u(s) as u32, keys));
        s = u(s + 8);
    }
    out
}

/// The arena's POS sections.
pub(crate) fn pos<'a>(body: &'a [u8], sections: &[crate::container::Section]) -> impl Iterator<Item = &'a [u8]> {
    sections
        .iter()
        .filter_map(|s| body.get(s.offset as usize..(s.offset as usize).checked_add(s.size as usize)?))
        .filter(|p| p.starts_with(b"POS"))
}

/// The breakable objects of an arena (`body`, its `sections`; `mho` its walls): the records whose script waits to be
/// started and that a wall breaks with.
pub fn breaks(body: &[u8], sections: &[crate::container::Section], mho: &[u8]) -> Vec<Break> {
    let u = |o: usize| u32le(mho, o).unwrap_or(0) as usize;
    // (the quads' places in the MHO: their indices; each object's first quad and count, and its record)
    let at: Vec<usize> = crate::walls::quads_at(mho).into_iter().map(|q| q.1).collect();
    let still = (0..u(0x34).min(0x10000)).map(|k| (u(0x38) + 0x60 * k, 0x60, false));
    let moving = (0..u(0x3C).min(256)).map(|k| (u(0x40) + 0x80 * k, 0x80, true));
    let objects: Vec<(usize, usize, u32, Option<i16>, bool)> = still
        .chain(moving)
        .filter(|&(o, size, _)| o + size <= mho.len())
        .filter_map(|(o, _, moving)| {
            let rec = u32le(mho, o + 0x58).filter(|&id| id != u32::MAX)?;
            let d = u(o + 0x44);
            let (first, count) = match u(o + 0x40) {
                3 => (d + 0x20, u(d + 0x10)),
                9 => (d + 0x10, u(d)),
                _ => return None,
            };
            let id = Some(u(o + 0x48) as u16 as i16).filter(|&id| id != -1);
            Some((first, count, rec, id, moving && id.is_some()))
        })
        .collect();
    let mut out = vec![];
    for p in pos(body, sections) {
        let w = |o: usize| u32le(p, o).unwrap_or(0);
        let f = |o: usize| f32::from_bits(w(o));
        let scripts = scripts(p);
        for r in (0..w(0x50).min(4096) as usize).map(|k| w(0x54) as usize + 0x70 * k).filter(|&r| r + 0x70 <= p.len()) {
            let (id, script) = (w(r + 0x60), w(r + 0x64));
            let Some((_, keys)) = scripts.iter().find(|s| s.0 == script && !(100_000..200_000).contains(&s.0)) else {
                continue;
            };
            let quads: Vec<usize> = (objects.iter().filter(|o| o.2 == id))
                .flat_map(|&(first, count, ..)| {
                    (0..count.min(64))
                        .filter_map(|q| at.iter().position(|&a| a == first + 0x50 * q))
                        .collect::<Vec<_>>()
                })
                .collect();
            if !quads.is_empty() {
                let of = objects.iter().find(|o| o.2 == id);
                out.push(Break {
                    id,
                    object: of.and_then(|o| o.3),
                    locked: of.is_some_and(|o| o.4),
                    place: [f(r + 0x30), f(r + 0x34), f(r + 0x38)],
                    z: [f(r + 0x20), f(r + 0x24), f(r + 0x28)],
                    keys: keys.clone(),
                    quads,
                });
            }
        }
    }
    out
}

/// A debris model (POS +0x60 list, 0x209B98): its id (+0x60; negative: its abs), origin (+0x30, arena space mm) and
/// the ids of its nodes (+0x68, +0x64 of them: each the first node of that id, 0x206FE0). Records of
/// `(0x68 + 4 n)` bytes rounded up to 16.
pub struct Debris {
    pub id: u32,
    pub origin: [f32; 3],
    pub nodes: Vec<u16>,
}

/// The arena's debris models.
pub fn debris(body: &[u8], sections: &[crate::container::Section]) -> Vec<Debris> {
    let mut out = vec![];
    for p in pos(body, sections) {
        let w = |o: usize| u32le(p, o).unwrap_or(0);
        let f = |o: usize| f32::from_bits(w(o));
        let mut o = w(0x64) as usize;
        for _ in 0..w(0x60).min(256) {
            let n = (w(o + 0x64) as usize).min(1024);
            if o + 0x68 + 4 * n > p.len() {
                break;
            }
            let nodes = (0..n).filter_map(|k| u16::try_from(w(o + 0x68 + 4 * k)).ok()).collect();
            out.push(Debris {
                id: (w(o + 0x60) as i32).unsigned_abs(),
                origin: [f(o + 0x30), f(o + 0x34), f(o + 0x38)],
                nodes,
            });
            o += (0x68 + 4 * n + 15) & !15;
        }
    }
    out
}

/// Debris kind `k` of stage `stage` (PAL 0x323B40 + stage x 0x780 + k x 0x40, 30 a stage; 0x23F3C0 reads it, 0x239EA0
/// moves each piece): what kind 0x23AA98 moves (+0 1) and the NTSC-U release (its table not found) give none.
/// +8 the debris model, +0xB & 4 the pieces thrown out round a sphere, +0xC.. the scale (%), +0x12 / +0x24 the alpha
/// and +0x16 / +0x26 the size (/128) at the start and the end, +0x1A frames bounced, +0x1C copies, +0x1E frames (+
/// rand % (+0x2E + 1)), +0x20.. the throw-out (mm x rand), +0x23 gravity (x 0.04 mm), +0x28 speed (x 0.1 mm) +- +0x2A
/// %/2, +0x2B / +0x2C the way out about x / y and +0x2D the spread (% of pi), +0x2F the spin (x 0.1 degree), +0x31 the
/// sound (0x2276E0: table 0x31F288's SE id), +0x33 the bounce (%).
// (a 0x40-byte row: every offset read is under 0x40)
#[allow(clippy::indexing_slicing)]
pub fn kind(elf: &[u8], rel: crate::index::Release, stage: usize, k: usize) -> Option<serde_json::Value> {
    use crate::index::Release;
    let (table, sounds) = match rel {
        Release::Pal => (0x323B40, 0x31F288),
        Release::NtscU => return None,
    };
    let at = |va: usize, n: usize| elf.get(va - 0x18_0080 + 0x1080..va - 0x18_0080 + 0x1080 + n);
    let d = at(table + stage * 0x780 + k * 0x40, 0x40).filter(|_| stage < 17 && k < 30)?;
    let h = |o: usize| i16::from_le_bytes([d[o], d[o + 1]]) as f32;
    let b = |o: usize| d[o] as f32;
    let c = |o: usize| d[o] as i8 as f32;
    if u32le(d, 0)? != 0 {
        return None;
    }
    let sound = at(sounds + 8 * d[0x31] as usize + 4, 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]) & 0xFFF)
        .filter(|&s| s != 0 && d[0x31] < 0x17);
    Some(serde_json::json!({
        "model": h(8), "sphere": d[0xB] & 4 != 0, "scale": [h(0xC) * 0.01, h(0xE) * 0.01, h(0x10) * 0.01],
        "alpha": [h(0x12) / 128.0, h(0x24) / 128.0], "size": [h(0x16) / 128.0, h(0x26) / 128.0],
        "bounces": u16::from_le_bytes([d[0x1A], d[0x1B]]), "copies": h(0x1C), "life": [u16::from_le_bytes([d[0x1E], d[0x1F]]), d[0x2E]],
        "off": [b(0x20), b(0x21), b(0x22)], "gravity": c(0x23) * 0.04, "speed": h(0x28) * 0.1, "speed_rand": b(0x2A) * 0.02 * h(0x28) * 0.1,
        "dir": [c(0x2B) * 0.01 * std::f32::consts::PI, c(0x2C) * 0.01 * std::f32::consts::PI], "spread": b(0x2D) * 0.02 * std::f32::consts::PI,
        "spin": b(0x2F) * 0.1 / 90.0 * std::f32::consts::PI, "rest": -b(0x33) * 0.01, "sound": sound,
    }))
}

/// The node ids an arena's scripts show or hide (commands 2 / 3) and its debris models list: the nodes the engine
/// shows and hides itself.
pub fn named(body: &[u8], sections: &[crate::container::Section]) -> BTreeSet<u16> {
    let mut ids = BTreeSet::new();
    for p in pos(body, sections) {
        for (id, keys) in scripts(p) {
            if !(100_000..200_000).contains(&id) {
                ids.extend(
                    keys.iter().flatten().filter(|c| matches!(c[0], 2 | 3)).filter_map(|c| u16::try_from(c[1]).ok()),
                );
            }
        }
    }
    ids.extend(debris(body, sections).into_iter().flat_map(|d| d.nodes));
    ids.remove(&0xffff);
    ids
}

#[cfg(test)]
mod tests {
    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release breakables`: Shinjuku's five phone booths (four quads each,
    /// their cracked glass hidden at the start: PCSX2's +0xA6 0 of id 204), Parking Area's columns among its 16, and the
    /// arenas without any.
    #[test]
    fn breakables() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let mut found = vec![];
        for v in [0u16, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16] {
            let id = a.release.entry(995 + 4 * v);
            let body = a.read(id)?;
            let mut keyed = body.clone();
            crate::container::unkey(&mut keyed, id);
            let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("not an arena"))?;
            let sec = |n: usize| secs.get(n).and_then(|s| body.get(s.offset as usize..(s.offset + s.size) as usize));
            let b = super::breaks(&body, &secs, sec(9).unwrap_or_default());
            if v == 4 {
                assert_eq!(
                    b.iter().map(|b| (b.id, b.quads.len())).collect::<Vec<_>>(),
                    [(1, 4), (2, 4), (4, 4), (5, 4), (7, 4)]
                );
                assert!(b.iter().all(|b| b.keys.len() == 4 && b.keys.first().is_some_and(|k| k == &[[0, 100]])));
                let named = super::named(&body, &secs);
                assert!(named.contains(&204) && named.contains(&1001), "{named:?}");
                let d = super::debris(&body, &secs);
                assert_eq!(
                    d.iter().map(|d| (d.id, d.nodes.len())).collect::<Vec<_>>(),
                    [(1, 56), (2, 24), (3, 56), (4, 48)]
                );
            }
            if v == 7 {
                assert_eq!(b.len(), 16);
                assert!(
                    b.iter()
                        .filter(|b| [1, 2, 3, 16].contains(&b.id))
                        .all(|b| b.keys.len() == 3 && b.keys.get(2).is_some_and(|k| k.contains(&[4, 0])))
                );
            }
            found.push((v, b.len()));
        }
        assert_eq!(
            found,
            [(0, 0), (1, 21), (2, 6), (3, 0), (4, 5), (5, 0), (6, 16), (7, 16), (8, 0), (9, 0), (10, 8), (16, 0)]
        );
        Ok(())
    }
}
