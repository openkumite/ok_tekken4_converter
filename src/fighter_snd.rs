//! Sounds of the fighters' round moves (intro, win, lose): move commands in block 7 of the move list.
//! - 0xbc p: IOP voice, bank p >> 8, record p & 0xff. A slot's IOP voice bank is n + 2 (EE table 0x31b560),
//!   n = slot table 0x30e100[s] + 0x0c; its records are in the zsiopdrv image table 0x9810 ((ptr, bank) pairs;
//!   16-byte records: u32 sector, u32 size) and point into DATA.BIN entry 325 + 6s; mono, 22043 Hz.
//! - 0xba p (self) / 0xbb p (opponent): nibble p >> 12 = 2..4 picks line p & 0xfff from the character's list
//!   0x31cc00[n], stride 0x28 (counts at +2/+4/+6, pointers at +8/+0xc/+0x10); the line is an SE id of the EE voice bank,
//!   descriptor 31 + n of the SE table 0x31b190 = entry 324 + 6s. Nibble 5 plays nothing; other nibbles play
//!   global SE p & 0xfff (descriptor 0 = entry 3), except 0x18 / 0x281 / 0x282 (floor-material steps; skipped).
use crate::adpcm;
#[cfg(feature = "cli")]
use serde_json::{Value, json};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn u32_(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn u16_(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }

/// Native random command lists (0x226904 / 0x226a04), following the sample lists.
#[derive(Default, Clone, serde::Serialize)]
pub struct VoiceChoices {
    pub cooldown: u16,
    pub attack: Vec<u16>,
    pub hurt_light: Vec<u16>,
    pub hurt_heavy: Vec<u16>,
}

#[derive(Default, Clone)]
pub struct Info {
    /// SE descriptors: (first id, records (offset, pitch, volume))
    desc: Vec<(u16, Vec<(u32, u16, u8)>)>,
    /// per voice index n: line lists (nibble 2, 3, 4) of SE ids
    lines: Vec<[Vec<u16>; 3]>,
    /// per slot: voice index n
    slot_voice: Vec<i32>,
    choices: Vec<VoiceChoices>,
    /// IOP bank -> records (byte offset, size)
    iop: std::collections::BTreeMap<u32, Vec<(u32, u32)>>,
}

impl Info {
    /// IOP voice bank records (byte offset in the bank's DATA.BIN entry, size).
    pub fn iop_records(&self, bank: u32) -> &[(u32, u32)] { self.iop.get(&bank).map(|v| v.as_slice()).unwrap_or(&[]) }
    /// Global SE (descriptor 0, DATA.BIN entry 3): (byte offset, rate, volume 0..1).
    /// Descriptor `d`'s record of SE `id`: (byte offset, rate, volume 0..1).
    pub fn se(&self, d: usize, id: u16) -> Option<(u32, u32, f32)> {
        let (first, recs) = self.desc.get(d)?;
        let &(off, pitch, vol) = recs.get(id.checked_sub(*first)? as usize)?;
        Some((off, (pitch as u32 * 48000 / 4096).max(4000), (vol as f32 / 64.0).min(1.0)))
    }
    /// Slot `s`'s voice index n (its EE lines' descriptor 31 + n, its IOP bank n + 2), and n's line lists.
    pub fn voice(&self, s: usize) -> Option<usize> { usize::try_from(*self.slot_voice.get(s)?).ok() }
    pub fn lines(&self, n: usize) -> Option<&[Vec<u16>; 3]> { self.lines.get(n) }
    pub fn choices(&self, n: usize) -> Option<&VoiceChoices> { self.choices.get(n) }
    pub fn global_se(&self, id: u16) -> Option<(u32, u32, f32)> {
        let (first, recs) = self.desc.first()?;
        let &(off, pitch, vol) = recs.get(id.checked_sub(*first)? as usize)?;
        Some((off, (pitch as u32 * 48000 / 4096).max(4000), (vol as f32 / 64.0).min(1.0)))
    }
}

pub fn info(elf: &[u8], rel: crate::index::Release) -> Info {
    let mut out = Info::default();
    for d in 0..64 {
        let rec = at(elf, rel.va(0x31b190) + 16 * d, 16).and_then(|r| {
            let (recs, count, first) = (u32_(r, 0) as usize, u32_(r, 12) as usize, u16_(r, 10));
            if count == 0 || count > 1024 { return None; }
            (0..count).map(|k| at(elf, recs + 8 * k, 8).map(|x| (u32_(x, 0), u16_(x, 4), x[6]))).collect::<Option<Vec<_>>>().map(|v| (first, v))
        });
        out.desc.push(rec.unwrap_or_default());
    }
    for n in 0..32 {
        let Some(r) = at(elf, rel.va(0x31cc00) + 0x28 * n, 0x28) else { break };
        let list = |c: usize, p: usize| -> Vec<u16> {
            let (cnt, ptr) = (u16_(r, c) as usize, u32_(r, p) as usize);
            if cnt > 256 { return vec![]; }
            (0..cnt).filter_map(|i| at(elf, ptr + 2 * i, 2).map(|b| u16_(b, 0))).collect()
        };
        out.lines.push([list(2, 8), list(4, 0xc), list(6, 0x10)]);
        out.choices.push(VoiceChoices { cooldown: u16_(r, 0x14), attack: list(0x16, 0x1c), hurt_light: list(0x18, 0x20), hurt_heavy: list(0x1a, 0x24) });
    }
    out.slot_voice = (0..112).map_while(|s| at(elf, rel.va(0x30e100) + 28 * s + 0x0c, 4).map(|b| u32_(b, 0) as i32)).collect();
    if let Some(img) = crate::bgm::driver_image(elf, rel) {
        let pairs: Vec<(usize, u32)> = (0..64).filter_map(|k| img.get(rel.driver(0x9810) + 8 * k..rel.driver(0x9818) + 8 * k).map(|b| (u32_(b, 0) as usize, u32_(b, 4)))).collect();
        let mut ptrs: Vec<usize> = pairs.iter().map(|p| p.0).filter(|&p| p > 0).collect();
        ptrs.sort_unstable();
        for &(ptr, bank) in &pairs {
            if ptr == 0 || ptr >= img.len() { continue; }
            // records run up to the next table
            let end = ptrs.iter().copied().find(|&q| q > ptr).unwrap_or(ptr + 16 * 64).min(ptr + 16 * 256);
            let recs = (0..(end - ptr) / 16).filter_map(|k| img.get(ptr + 16 * k..ptr + 16 * k + 8).map(|b| ((u32_(b, 0) & 0x0fff_ffff) * 2048, u32_(b, 4)))).collect();
            out.iop.insert(bank, recs);
        }
    }
    out
}

/// One mono clip from a raw ADPCM bank, up to the end flag (or `size` bytes).
pub fn clip(bank: &[u8], off: usize, size: Option<usize>) -> Option<Vec<i16>> {
    let end = match size {
        Some(s) => (off + s).min(bank.len()),
        None => {
            let mut f = off / 16;
            loop {
                if 16 * f + 16 > bank.len() { break bank.len(); }
                if bank[16 * f + 1] & 1 != 0 && f > off / 16 { break 16 * (f + 1); }
                f += 1;
            }
        }
    };
    (end > off).then(|| { let mut pcm = Vec::new(); adpcm::decode_mono(&bank[off..end], &mut pcm, &mut (0, 0)); pcm })
}

#[cfg(feature = "cli")]
pub struct Banks<'a> { pub se: &'a [u8], pub ee_voice: &'a [u8], pub iop_voice: &'a [u8] }

/// Resolves the sound commands of a fighter's round chains (`rounds` from movelist.rs, items carrying
/// "sounds": [[frame, cmd, param], ...]) into files under `out/audio/fx/`, and returns the fighter's line table
/// (for lines the opponent triggers with 0xbb). Events become [frame, "file", path, volume] or
/// [frame, "line", nibble, index, "self" | "opp"].
#[cfg(feature = "cli")]
pub fn resolve(info: &Info, slot: usize, rounds: &mut Value, b: &Banks, out: &std::path::Path) -> anyhow::Result<Value> {
    std::fs::create_dir_all(out.join("audio/fx"))?;
    let n = info.slot_voice.get(slot).copied().unwrap_or(-1);
    let write = |entry: usize, bank: &[u8], off: usize, size: Option<usize>, rate: u32| -> anyhow::Result<Option<String>> {
        let file = format!("audio/fx/{entry:04}_{off:06x}.ogg");
        if !out.join(&file).exists() {
            let Some(pcm) = clip(bank, off, size) else { return Ok(None) };
            adpcm::write_ogg(&out.join(&file), &[pcm], rate)?;
        }
        Ok(Some(file))
    };
    let rate_of = |pitch: u16| (pitch as u32 * 48000 / 4096).max(4000);
    // the character's lines (EE voice bank, descriptor 31 + n)
    let mut lines = json!({});
    if n >= 0 {
        if let (Some(l), Some((first, recs))) = (info.lines.get(n as usize), info.desc.get(31 + n as usize)) {
            for (k, list) in l.iter().enumerate() {
                let mut files = Vec::new();
                for &id in list {
                    let f = id.checked_sub(*first).and_then(|i| recs.get(i as usize)).map(|&(off, pitch, _)| write(324 + 6 * slot, b.ee_voice, off as usize, None, rate_of(pitch)));
                    files.push(match f { Some(Ok(Some(x))) => json!(x), _ => Value::Null });
                }
                lines[(k + 2).to_string()] = json!(files);
            }
        }
    }
    let groups = ["intro", "win", "win_button", "round_win", "lose", "draw"];
    for g in groups {
        let Some(v) = rounds.get_mut(g) else { continue };
        let outcomes: Vec<&mut Value> = if g == "win_button" { v.as_array_mut().into_iter().flatten().flat_map(|x| x.as_array_mut().into_iter().flatten()).collect() } else { v.as_array_mut().into_iter().flatten().collect() };
        for o in outcomes {
            for item in o["chain"].as_array_mut().into_iter().flatten() {
                let Some(raw) = item.get("sounds").and_then(|x| x.as_array()).cloned() else { continue };
                let mut ev = Vec::new();
                for e in raw {
                    let (frame, cmd, p) = (e[0].as_u64().unwrap_or(0), e[1].as_u64().unwrap_or(0) as u32, e[2].as_u64().unwrap_or(0) as u32);
                    match cmd {
                        0xbc => {
                            let (bank, rec) = (p >> 8, (p & 0xff) as usize);
                            if n < 0 || bank != n as u32 + 2 { continue; }   // a bank this fighter never loads stays silent
                            let Some(&(off, size)) = info.iop.get(&bank).and_then(|r| r.get(rec)) else { continue };
                            if let Ok(Some(f)) = write(325 + 6 * slot, b.iop_voice, off as usize, Some(size as usize), 22043) { ev.push(json!([frame, "file", f, 1.0])); }
                        }
                        0xba | 0xbb => {
                            let nib = p >> 12;
                            let target = if cmd == 0xbb { "opp" } else { "self" };
                            if (2..=4).contains(&nib) { ev.push(json!([frame, "line", nib, p & 0xfff, target])); continue; }
                            let id = p & 0xfff;
                            if nib == 5 || matches!(id, 0x18 | 0x281 | 0x282) { continue; }
                            let Some((first, recs)) = info.desc.first() else { continue };
                            let Some(&(off, pitch, vol)) = (id as u16).checked_sub(*first).and_then(|i| recs.get(i as usize)) else { continue };
                            if let Ok(Some(f)) = write(3, b.se, off as usize, None, rate_of(pitch)) { ev.push(json!([frame, "file", f, (vol as f32 / 64.0).min(1.0)])); }
                        }
                        0xb9 => {
                            let id = p & 0xfff;
                            let Some((first, recs)) = info.desc.first() else { continue };
                            let Some(&(off, pitch, vol)) = (id as u16).checked_sub(*first).and_then(|i| recs.get(i as usize)) else { continue };
                            if let Ok(Some(f)) = write(3, b.se, off as usize, None, rate_of(pitch)) { ev.push(json!([frame, "file", f, (vol as f32 / 64.0).min(1.0)])); }
                        }
                        _ => {}
                    }
                }
                item["sounds"] = json!(ev);
            }
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_rows_skip_the_following_random_voice_record() {
        let mut elf = vec![0u8; 0x220000];
        let offset = |va| va - VA + OFF;
        let table = 0x31cc00;
        let records = [(table, 0x330000, 0x11fu16), (table + 0x14, 0x330010, 0x2000), (table + 0x28, 0x330020, 0x12d)];
        for (row, ptr, id) in records {
            let o = offset(row);
            elf[o + 2..o + 4].copy_from_slice(&1u16.to_le_bytes());
            elf[o + 8..o + 12].copy_from_slice(&(ptr as u32).to_le_bytes());
            let p = offset(ptr);
            elf[p..p + 2].copy_from_slice(&id.to_le_bytes());
        }
        let data = info(&elf, crate::index::Release::NtscU);
        assert_eq!(data.lines(0).unwrap()[0], vec![0x11f]);
        assert_eq!(data.lines(1).unwrap()[0], vec![0x12d]);
        assert_eq!(data.choices(0).unwrap().attack, vec![0x2000]);
    }
}
