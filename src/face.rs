//! Facial banks (PAL 0x183B88 / 0x1856B8): 38 tracks on game bones 85..110.
//! The move list's block 21 holds the common expression poses; section 2 of the
//! character motion container holds speech/entrance/win clips (command 0xB8).
use crate::{archive::Archive, container, export_motion, gltf, motion, movelist};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

/// Export common and character-local facial tracks. Missing banks remain null.
pub fn export(a: &mut Archive, slot: u16) -> Result<Value> {
    let id = a.release.entry(320 + 6 * slot);
    let list = movelist::decompress(&a.read_keyed(id)?);
    let common = crate::u32le(&list, 0x184).and_then(|o| list.get(o as usize + 0x1a0..)).and_then(decode);
    let id = a.release.entry(321 + 6 * slot);
    let body = a.read(id)?;
    let mut keyed = body.clone();
    container::unkey(&mut keyed, id);
    let own = container::parse(&keyed, id)
        .and_then(|p| p.get(2).cloned())
        .and_then(|s| body.get(s.offset as usize..s.offset as usize + s.size as usize))
        .and_then(decode);
    Ok(json!({"common": common, "own": own}))
}

/// The bank's raw curves as local quaternions, mm translations and unit scales.
pub fn decode(s: &[u8]) -> Option<Value> {
    let h = |o| s.get(o..o + 2).and_then(|b| b.first_chunk().map(|b| u16::from_le_bytes(*b) as usize));
    if h(0)? != 1 || h(4)? != 38 {
        return None;
    }
    let count = h(2)?;
    if !(1..=256).contains(&count) {
        return None;
    }
    let types: Vec<_> = (0..38).map(|t| h(8 + 4 * count + 2 * t)).collect::<Option<_>>()?;
    if types.iter().any(|t| !matches!(t, 1..=8 | 20)) {
        return None;
    }
    let mut clips = Vec::new();
    for k in 0..count {
        let off = (crate::u32le(s, 8 + 4 * k)? & !1) as usize;
        let m = s.get(off..)?;
        let frames = motion::frames(m);
        if !(1..=4096).contains(&frames) || m.len() < 2 + 12 * 38 {
            return None;
        }
        let mut keys = Vec::new();
        for f in 0..frames {
            let v =
                motion::sample_n(m, f, 38, |t| if types.get(t).is_some_and(|ty| (5..=8).contains(ty)) { 4 } else { 2 });
            let key: Vec<_> = types
                .iter()
                .zip(v.as_chunks::<3>().0)
                .map(|(&ty, v)| {
                    if (5..=8).contains(&ty) {
                        gltf::quat(export_motion::rot_of(v))
                    } else {
                        let s = if ty == 20 { 0.2 } else { 0.01 };
                        [v[0] as f32 * s, v[1] as f32 * s, v[2] as f32 * s, 1.0]
                    }
                })
                .collect();
            keys.push(key);
        }
        clips.push(keys);
    }
    Some(json!({"types": types, "clips": clips}))
}

/// Refresh facial data in an existing pack without reconverting its models or audio.
pub fn refresh(a: &mut Archive, root: &std::path::Path) -> Result<()> {
    for entry in std::fs::read_dir(root.join("t4/fighters"))? {
        let path = entry?.path();
        if !path.extension().is_some_and(|x| x == "json") {
            continue;
        }
        let mut doc: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        let slot = u16::try_from(doc.get("slot").and_then(Value::as_u64).context("fighter slot")?)?;
        let data = export(a, slot)?;
        ensure!(data.get("common").is_some_and(|v| !v.is_null()), "{}: missing common facial bank", path.display());
        doc.as_object_mut().context("fighter object")?.insert("faces".into(), data);
        std::fs::write(&path, serde_json::to_vec(&doc)?)?;
        println!("{}: facial banks refreshed", path.display());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::expect_used)] // fixtures: invalid data must fail the test
mod tests {
    use super::*;
    #[test]
    fn typed_static_bank_keeps_face_units() {
        let mut data = vec![0_u8; 8 + 4 + 38 * 4 + 2 + 38 * 12];
        let put = |d: &mut [u8], p: usize, v: u16| d[p..p + 2].copy_from_slice(&v.to_le_bytes());
        put(&mut data, 0, 1);
        put(&mut data, 2, 1);
        put(&mut data, 4, 38);
        put(&mut data, 6, 26);
        let offset = 8 + 4 + 38 * 4;
        data[8..12].copy_from_slice(&(offset as u32).to_le_bytes());
        for t in 0..38 {
            put(
                &mut data,
                12 + t * 2,
                if t == 0 {
                    8
                } else if t == 1 {
                    20
                } else {
                    4
                },
            );
        }
        put(&mut data, offset, 1);
        // A one-frame clip samples its last-frame values: rotation identity,
        // translation (25, 0, 100) mm, and unit scales.
        let end = offset + 2 + 38 * 6;
        put(&mut data, end + 6, 125);
        put(&mut data, end + 10, 500);
        for t in 2..38 {
            for c in 0..3 {
                put(&mut data, end + t * 6 + c * 2, 100);
            }
        }
        let bank = decode(&data).expect("valid bank");
        assert_eq!(bank["clips"][0][0][0], json!([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(bank["clips"][0][0][1], json!([25.0, 0.0, 100.0, 1.0]));
        assert_eq!(bank["clips"][0][0][2], json!([1.0, 1.0, 1.0, 1.0]));
        put(&mut data, 4, 37);
        assert!(decode(&data).is_none());
    }
}
