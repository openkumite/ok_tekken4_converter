//! The CPU's data (t4core/AI.md; OpenKumite's `kumite_sim::t4::cpu` plays it) as `t4/cpu.json`, from the executable:
//!
//! - `params`: the difficulty's parameters, 5 levels x 8 stages x 60 i16 (PAL 0x2B3398; the 4096ths the CPU's chances
//!   test, its waits), `demo` the attract demo's one record (0x2B5990); `force` TEKKEN FORCE's own, 5 x 8 x 60 i16
//!   (0x2B4658: its soldiers' by their level, 0x1D3CD0; its boss's by `force_levels`, 0x1C30E8), `force_levels` the
//!   boss's level and stage by difficulty and Force stage (0x30CEA0, 0x30CEF0: 2 x 5 x 4 u32);
//! - `reach`: each body's distance classes (0x2B5A08, 6 i16 by +0x42), `masks` the moves' reach bits by class for
//!   the CPU's own moves and the opponent's (0x2B5C00, 2 x 6 u32);
//! - `own`: the characters' own inputs (0x30CD50 + 16 c + 0xC: `[character, chances by level (5), the motion it
//!   leads to, steps]` in order), `chr`: each character's flag and two step inputs (+0 / +4 / +8: `[flag, steps,
//!   steps]`, null for none);
//! - `inputs`: the built-in step inputs (dash gp-0x69e0, back dash gp-0x69d8, step in gp-0x69d0, sidesteps
//!   0x30D4A0 / 0x30D4A8).
//!
//! A step is a motion input step (block 11's: low half the directions 1 << numpad, high half the buttons).
//! shortcut: Europe's addresses only (the NTSC executable's tables are not located); upgrade with SLUS-203.28's.
use serde_json::{Value, json};

/// The executable's load address of its file offset 0x1080 (bgm.rs).
const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
const GP: usize = 0x35_F270;

fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> {
    let o = va.checked_sub(VA)? + OFF;
    elf.get(o..o + n)
}
fn u16_(elf: &[u8], va: usize) -> Option<u16> {
    at(elf, va, 2)?.try_into().ok().map(u16::from_le_bytes)
}
fn i16_(elf: &[u8], va: usize) -> Option<i16> {
    u16_(elf, va).map(|v| v as i16)
}
fn u32_(elf: &[u8], va: usize) -> Option<u32> {
    at(elf, va, 4)?.try_into().ok().map(u32::from_le_bytes)
}

/// `t4/camera.json`: the event cameras' table (0x31A4C0, read by 0x21F6D0) by a fighter's camera code +0x168 (0..0xD6):
/// `events[code]` its entries `[flags, weight, id with P1's opponent on the left, on the right]` (an id under 30 a shot
/// of 0x219BB0, else motion id - 30 of the scripted cameras' bank); `scripts[k]` scripted camera k's tracks
/// ([`script_tracks`]) for each k the table names; `result` the round result camera's tables ([`result_camera`]).
pub fn cameras(elf: &[u8], bank: &[u8]) -> Option<Value> {
    let events = (0..0xD6)
        .map(|v| {
            let (p, n) = (u32_(elf, 0x31_A4C0 + 8 * v)? as usize, u32_(elf, 0x31_A4C4 + 8 * v)?);
            (0..n.min(64) as usize)
                .map(|k| (0..4).map(|i| u16_(elf, p + 8 * k + 2 * i)).collect::<Option<Vec<u16>>>())
                .collect()
        })
        .collect::<Option<Vec<Vec<Vec<u16>>>>>()?;
    let ids: std::collections::BTreeSet<u16> =
        events.iter().flatten().flat_map(|e| e.iter().skip(2).copied()).filter(|&id| id >= 30).collect();
    let scripts: serde_json::Map<String, Value> =
        ids.iter().filter_map(|&id| Some(((id - 30).to_string(), json!(script_tracks(bank, id - 30)?)))).collect();
    Some(json!({ "events": events, "scripts": scripts, "result": result_camera(elf)? }))
}

/// The round result camera's tables (mode 7: picked by 0x21FE90, run a frame by 0x2201A0): `keys` its shots' 9 key
/// tables (0x31C688 + 0x40 k: 10 keys of int16 x, y, z mm each, the curve's control points), `offsets` the held shots'
/// place and look-at offsets (0x31C2E8 + 0x18 k: 6 floats), `wins` the win poses by character (0x31C400: 0xA2 words, a
/// move's +0x14 or -1; its index % 9 picks the shot) and `stages` each arena's word +4 of 0x31ABB0 (bit k: fight area k
/// shows a win pose's own shot) and `ready_stages` its word +6 (bit k: fight area k's round start shot 1 is shot 2, 0x21FE90 case 4).
fn result_camera(elf: &[u8]) -> Option<Value> {
    let keys = (0..9)
        .map(|t| (0..10).map(|k| (0..3).map(|i| i16_(elf, 0x31_C688 + 0x40 * t + 6 * k + 2 * i)).collect()).collect())
        .collect::<Option<Vec<Vec<Vec<i16>>>>>()?;
    let f32_ = |va: usize| u32_(elf, va).map(f32::from_bits);
    let offsets = (0..5)
        .map(|r| (0..6).map(|i| f32_(0x31_C2E8 + 0x18 * r + 4 * i)).collect())
        .collect::<Option<Vec<Vec<f32>>>>()?;
    let wins = (0..0xA2).map(|k| u32_(elf, 0x31_C400 + 4 * k)).collect::<Option<Vec<u32>>>()?;
    let stages = (0..20).map(|k| u16_(elf, 0x31_ABB0 + 8 * k + 4)).collect::<Option<Vec<u16>>>()?;
    let ready_stages = (0..20).map(|k| u16_(elf, 0x31_ABB0 + 8 * k + 6)).collect::<Option<Vec<u16>>>()?;
    Some(json!({ "keys": keys, "offsets": offsets, "wins": wins, "stages": stages, "ready_stages": ready_stages }))
}

/// The scripted cameras' bank (Europe's file 65, loaded to 0x5D2240 by 0x229984: u16 1, u16 count, u16 4 tracks, u16,
/// count x u32 offsets; motions as the fighters', 4 tracks: place, look-at, field of view, share).
pub const CAMERA_BANK: u16 = 65;

/// Scripted camera `k`'s tracks per frame as 0x219398 samples them at its frame +0x08 (0x1856B8): `[place x, y, z,
/// look-at x, y, z, field of view, share]` (track 0, track 1, track 2's x, track 3's x: its share of the picture is
/// 1 - x / 8000).
pub fn script_tracks(bank: &[u8], k: u16) -> Option<Vec<[i16; 8]>> {
    let u16_at = |b: &[u8], o: usize| b.get(o..o + 2).and_then(|v| v.try_into().ok()).map(u16::from_le_bytes);
    if bank.len() < 8 || u16_at(bank, 0)? != 1 || k >= u16_at(bank, 2)? {
        return None;
    }
    let o = bank.get(8 + 4 * usize::from(k)..12 + 4 * usize::from(k))?;
    let m = bank.get(u32::from_le_bytes(o.try_into().ok()?) as usize..)?;
    let frames = usize::from(u16_at(m, 0)?);
    (0..frames)
        .map(|f| {
            let t = crate::motion::sample_n(m, f, 4, |_| 2);
            Some([*t.first()?, *t.get(1)?, *t.get(2)?, *t.get(3)?, *t.get(4)?, *t.get(5)?, *t.get(6)?, *t.get(9)?])
        })
        .collect()
}

/// A step input record (`u16 ?, u16 steps, u32 first step`): its steps.
fn steps(elf: &[u8], rec: usize) -> Option<Vec<u32>> {
    let (n, first) = (u16_(elf, rec + 2)?, u32_(elf, rec + 4)? as usize);
    (0..usize::from(n)).map(|k| u32_(elf, first + 4 * k)).collect()
}

/// `t4/cpu.json` from Europe's executable; None when a table is out of it (not Europe's).
pub fn export(elf: &[u8]) -> Option<Value> {
    let row = |a: usize| (0..60).map(|i| i16_(elf, a + 2 * i)).collect::<Option<Vec<i16>>>();
    let params = |a: usize| {
        (0..5)
            .map(|d| (0..8).map(|s| row(a + 0x3C0 * d + 0x78 * s)).collect::<Option<Vec<_>>>())
            .collect::<Option<Vec<_>>>()
    };
    let levels = |t: usize| {
        (0..5)
            .map(|d| (0..4).map(|s| u32_(elf, t + 16 * d + 4 * s)).collect::<Option<Vec<u32>>>())
            .collect::<Option<Vec<_>>>()
    };
    let reach = (0..26)
        .map(|b| (0..6).map(|i| i16_(elf, 0x2B_5A08 + 12 * b + 2 * i)).collect::<Option<Vec<i16>>>())
        .collect::<Option<Vec<_>>>()?;
    let masks = (0..2)
        .map(|c| (0..6).map(|r| u32_(elf, 0x2B_5C00 + 0x18 * c + 4 * r)).collect::<Option<Vec<u32>>>())
        .collect::<Option<Vec<_>>>()?;
    let (mut own, mut chr) = (Vec::new(), Vec::new());
    for c in 0..24 {
        let base = 0x30_CD50 + 16 * c;
        let rec = |k: usize| u32_(elf, base + k).filter(|&p| p > 1).map(|p| steps(elf, p as usize));
        chr.push(json!([u32_(elf, base)?, rec(4).flatten(), rec(8).flatten()]));
        let mut p = u32_(elf, base + 0xC)? as usize;
        while p > 1 && i16_(elf, p)? >= 0 {
            let chances = (0..5).map(|i| i16_(elf, p + 2 * i)).collect::<Option<Vec<i16>>>()?;
            own.push(json!([c, chances, u16_(elf, p + 0xA)?, steps(elf, u32_(elf, p + 0xC)? as usize)?]));
            p += 16;
        }
    }
    let inputs = json!({
        "dash": steps(elf, GP - 0x69E0)?,
        "back_dash": steps(elf, GP - 0x69D8)?,
        "step_in": steps(elf, GP - 0x69D0)?,
        "sidesteps": [steps(elf, 0x30_D4A0)?, steps(elf, 0x30_D4A8)?],
    });
    Some(
        json!({"params": params(0x2B_3398)?, "demo": row(0x2B_5990)?, "force": params(0x2B_4658)?, "force_levels": [levels(0x30_CEA0)?, levels(0x30_CEF0)?], "reach": reach, "masks": masks, "own": own, "chr": chr, "inputs": inputs}),
    )
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    /// `T4_DISC=<Tekken 4 Europe image>`: the tables as the CPU's code reads them (t4core/AI.md): a passive first stage,
    /// Steve's and Kuma's reach, Heihachi's f, N, d, d/f + 2, the dash.
    #[test]
    fn the_cpu_tables_read() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let a = crate::archive::Archive::open(disc.data()?)?;
        let v = super::export(&a.elf).ok_or_else(|| anyhow::anyhow!("no tables"))?;
        assert_eq!(v["params"][0][0][5], 300);
        assert_eq!(v["params"][4][7][10], 2048);
        // (Force's first levels as passive as ARCADE's first fights, its level 3 at once: waits +0x33E 300 / 10)
        assert_eq!((v["force"][0][0][5].as_i64(), v["force"][1][3][5].as_i64()), (Some(300), Some(10)));
        assert_eq!(
            v["force_levels"],
            serde_json::json!([
                [[1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1], [2, 2, 2, 2], [3, 3, 4, 4]],
                [[2, 3, 3, 4], [2, 3, 4, 4], [4, 6, 7, 7], [6, 6, 7, 7], [6, 6, 7, 7]]
            ])
        );
        assert_eq!(v["reach"][16], serde_json::json!([1536, 1920, 2304, 3072, 1792, 0]));
        assert_eq!(v["reach"][11][0], 1920);
        let own = v["own"].as_array().map_or(0, Vec::len);
        assert_eq!(own, 28);
        assert!(
            v["own"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|o| o[0] == 13 && o[2] == 0x9CAA && o[3] == serde_json::json!([0x20, 0x40, 0x20, 0x4, 0x8_0008]))
        );
        assert_eq!(v["inputs"]["dash"], serde_json::json!([0x20, 0x40, 0x20, 0x40, 0x20, 0x20, 0x20]));
        // (Marduk's throw 77, code 0x1B: shot 20 or 25, as PCSX2's mode 3 id 20, t4eng17/ps/m8_marduk.json)
        let mut a = a;
        let bank = a.read(super::CAMERA_BANK)?;
        let c = super::cameras(&a.elf, &bank).ok_or_else(|| anyhow::anyhow!("no camera table"))?;
        assert_eq!(c["events"][0x1B], serde_json::json!([[1, 100, 20, 20], [1, 100, 25, 25]]));
        // (list 19's throw 907, code 199: scripted 0x11E-0x121; 258's share jumps to the camera's at its frame 17)
        assert_eq!(c["events"][199], serde_json::json!([[0x22, 47, 0x11E, 0x11F], [0x72, 47, 0x120, 0x121]]));
        // (the result camera: PCSX2 t4eng30 TEAM BATTLE's win, mode 7 id 6 on table 0x31C7C8's keys; Beach's areas)
        assert_eq!(c["result"]["keys"][5][2], serde_json::json!([2000, 0, -1500]));
        assert_eq!(c["result"]["offsets"][1], serde_json::json!([-7610.0, 0.0, -780.0, -40.0, -200.0, 890.0]));
        assert_eq!(c["result"]["wins"][0], 6247);
        assert_eq!(c["result"]["stages"][5], 253);
        assert_eq!(c["result"]["ready_stages"][0], 5);
        assert_eq!(
            c["scripts"]["258"].as_array().map(|s| (s.len(), s[16][7].clone(), s[17][7].clone())),
            Some((160, 8000.into(), 0.into()))
        );
        assert_eq!(c["scripts"]["258"][17], serde_json::json!([820, 2872, 1320, -94, 651, 18, 4000, 0]));
        assert_eq!(c["scripts"].as_object().map(serde_json::Map::len), Some(414));
        assert_eq!(
            c["events"].as_array().map(|e| e.iter().map(|v| v.as_array().map_or(0, Vec::len)).sum::<usize>()),
            Some(709)
        );
        Ok(())
    }
}
