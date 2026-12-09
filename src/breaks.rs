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
//!   that breaks with it (-1 none; 0x20B430).
//! - POS +0x60 count, +0x64 offset of the debris models (0x209B98): a 0x60-byte place, then `{u32 model, count, count x
//!   node id}`.
//!
//! [V PCSX2 Shinjuku / Parking Area practice RAM (job t4break): the scripts' waits, the nodes' +0xA6 and the walls'
//! +0x5C as these rules give them]

use crate::u32le;
use std::collections::BTreeSet;

/// A breakable object: its record's id, place (arena space, mm) and z axis (the way its effects go out: 0x20D9E0),
/// its script's keys (`[command, value]`), the indices of its quads in [`crate::walls::quads`].
pub struct Break {
    pub id: u32,
    pub place: [f32; 3],
    pub z: [f32; 3],
    pub keys: Vec<Vec<[u32; 2]>>,
    pub quads: Vec<usize>,
}

/// A POS section's scripts: id and keys.
fn scripts(p: &[u8]) -> Vec<(u32, Vec<Vec<[u32; 2]>>)> {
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
fn pos<'a>(body: &'a [u8], sections: &[crate::container::Section]) -> impl Iterator<Item = &'a [u8]> {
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
    let objects: Vec<(usize, usize, u32)> = (0..u(0x34).min(0x10000))
        .map(|k| u(0x38) + 0x60 * k)
        .filter(|&o| o + 0x60 <= mho.len() && u32le(mho, o + 0x58).is_some_and(|id| id != u32::MAX))
        .filter_map(|o| {
            let d = u(o + 0x44);
            let (first, count) = match u(o + 0x40) {
                3 => (d + 0x20, u(d + 0x10)),
                9 => (d + 0x10, u(d)),
                _ => return None,
            };
            Some((first, count, u32le(mho, o + 0x58)?))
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
                .flat_map(|&(first, count, _)| {
                    (0..count.min(64))
                        .filter_map(|q| at.iter().position(|&a| a == first + 0x50 * q))
                        .collect::<Vec<_>>()
                })
                .collect();
            if !quads.is_empty() {
                out.push(Break {
                    id,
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

/// The node ids an arena's scripts show or hide (commands 2 / 3) and its debris models list: the nodes the engine
/// shows and hides itself.
pub fn named(body: &[u8], sections: &[crate::container::Section]) -> BTreeSet<u16> {
    let mut ids = BTreeSet::new();
    for p in pos(body, sections) {
        let w = |o: usize| u32le(p, o).unwrap_or(0) as usize;
        for (id, keys) in scripts(p) {
            if !(100_000..200_000).contains(&id) {
                ids.extend(
                    keys.iter().flatten().filter(|c| matches!(c[0], 2 | 3)).filter_map(|c| u16::try_from(c[1]).ok()),
                );
            }
        }
        let mut o = w(0x64);
        for _ in 0..w(0x60).min(256) {
            let n = w(o + 0x64).min(1024);
            ids.extend((0..n).filter_map(|k| u16::try_from(w(o + 0x68 + 4 * k)).ok()));
            o += 0x68 + 4 * n;
        }
    }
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
