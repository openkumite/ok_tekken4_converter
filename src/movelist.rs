//! Fighter move lists ("small" entry 320 + 6s of each character slot).
//!
//! Keyed 4 KiB prefix like containers, then LZSS: a flag byte whose bits are read LSB first
//! (reloaded when only the sentinel 1 is left); bit 1 = literal byte, bit 0 = two bytes b0 b1 with
//! length b0 >> 3 (0 = 32) and distance ((b0 & 7) << 8) | b1 (0 = 2048), copied byte by byte.
//! Decompressed: 0xdc holds 22 x (u32 offset, u32 count) blocks relative to +0x1a0; block 8 is the
//! moves, 52 bytes each, u32 at +0 = motion id: 0x4000 | k = slot k of the fighter's own bank,
//! 0x8000 | n = slot n of the common bank (entry 19). Function 0x19fa08 resolves these ids.

pub fn decompress(d: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(d.len() * 3);
    let (mut p, mut flags) = (0usize, 1u32);
    while p < d.len() {
        if flags == 1 {
            flags = d[p] as u32; p += 1;
            if flags < 2 { break; }
            continue;
        }
        let bit = flags & 1; flags >>= 1;
        if bit == 1 { out.push(d[p]); p += 1; continue; }
        if p + 1 >= d.len() { break; }
        let (b0, b1) = (d[p] as usize, d[p + 1] as usize); p += 2;
        let len = match b0 >> 3 { 0 => 32, l => l };
        let dist = match ((b0 & 7) << 8) | b1 { 0 => 0x800, x => x };
        if dist > out.len() { break; }
        for _ in 0..len { let c = out[out.len() - dist]; out.push(c); }
    }
    out
}

/// `d` as a stream [`decompress`] gives back whole: literals only, 7 to a flag byte 0xFF (the soldiers' lists are
/// stored, not packed).
pub fn stored(d: &[u8]) -> Vec<u8> {
    d.chunks(7).flat_map(|c| std::iter::once(0xFF >> (7 - c.len())).chain(c.iter().copied())).collect()
}

/// Hand-pose event of a move: (frame, hand 0 both / 1 right / 2 left / 3 reset to L2 R1, pose, blend).
/// Moves point (u32 at +0x24) into block 7: 8-byte commands (u16 frame, u16 cmd | 0x8000, u16 param,
/// u16 0), list ends at frame 0; hand commands 0xad both, 0xae right, 0xaf left (param = pose << 8 |
/// blend frames), 0xb0 reset (executor 0x1c27e8, handlers via the jump table at 0x30ba80).
/// Frame flags: 0x4000 = from f on, 0x2000 = up to f (fires from the start), 0x8000 = move time.
pub type HandEvent = [u16; 4];

/// Every move's sound commands 0xb9..0xbc (block 7, as `rounds` reads them): (move, [frame, cmd, param] each).
pub fn move_sounds(unkeyed: &[u8]) -> Vec<(usize, Vec<[u32; 3]>)> {
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let blk = |i: usize| -> Option<(usize, usize)> { Some((u(0xdc + 8 * i)? as usize + 0x1a0, u(0xe0 + 8 * i)? as usize)) };
    let (Some((o8, n8)), Some((o7, n7))) = (blk(8), blk(7)) else { return vec![] };
    let h = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
    let mut all = Vec::new();
    for mi in 0..n8.min(4096) {
        let Some(li) = u(o8 + 52 * mi + 36).filter(|&l| l != u32::MAX) else { continue };
        let mut out = Vec::new();
        let mut j = li as usize;
        while j < n7 && out.len() < 64 {
            let o = o7 + 8 * j;
            let (f, cmd, prm) = (h(o), h(o + 2), h(o + 4));
            if f == 0 { break; }
            let c = cmd & 0x7fff;
            if cmd & 0x8000 != 0 && (0xb9..=0xbc).contains(&c) {
                let frame = if f & 0x8000 != 0 { f & 0x7fff } else if f & 0x4000 != 0 { f & 0xbfff } else if f & 0x2000 != 0 { 1 } else { f };
                out.push([frame as u32, c as u32, prm as u32]);
            }
            j += 1;
        }
        if !out.is_empty() { all.push((mi, out)); }
    }
    all
}

/// Per motion slot ("own:k" / "common:n"), the hand timeline: the most common non-empty list of the
/// moves using that motion (ties: lowest move index).
pub fn hand_timelines(unkeyed: &[u8]) -> std::collections::BTreeMap<String, Vec<HandEvent>> {
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let h = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
    let blk = |i: usize| (u(0xdc + 8 * i).unwrap_or(0) as usize + 0x1a0, u(0xdc + 8 * i + 4).unwrap_or(0) as usize);
    let ((mo, mn), (fo, fnn)) = (blk(8), blk(7));
    let mut per: std::collections::BTreeMap<String, Vec<Vec<HandEvent>>> = Default::default();
    for i in 0..mn.min(10_000) {
        let (Some(id), Some(li)) = (u(mo + 52 * i), u(mo + 52 * i + 0x24)) else { break };
        let key = if id & 0x8000 != 0 { format!("common:{}", id & 0x3fff) } else if id & 0x4000 != 0 { format!("own:{}", id & 0x3fff) } else { continue };
        let mut ev = Vec::new();
        if li != u32::MAX {
            let mut j = li as usize;
            while j < fnn {
                let o = fo + 8 * j;
                let (f, cmd, prm) = (h(o), h(o + 2), h(o + 4));
                if f == 0 { break; }
                let c = cmd & 0x7fff;
                if cmd & 0x8000 != 0 && (0xad..=0xb0).contains(&c) {
                    let frame = if f & 0x8000 != 0 { f & 0x7fff } else if f & 0x4000 != 0 { f & 0xbfff } else if f & 0x2000 != 0 { 1 } else { f };
                    let hand = match c { 0xad => 0, 0xae => 1, 0xaf => 2, _ => 3 };
                    ev.push([frame, hand, if c == 0xb0 { 0 } else { prm >> 8 }, prm & 0xff]);
                }
                j += 1;
            }
        }
        per.entry(key).or_default().push(ev);
    }
    per.into_iter().filter_map(|(k, lists)| {
        let mut best: Option<(usize, &Vec<HandEvent>)> = None;
        for l in lists.iter().filter(|l| !l.is_empty()) {
            let n = lists.iter().filter(|x| *x == l).count();
            if best.is_none_or(|b| n > b.0) { best = Some((n, l)); }
        }
        best.map(|b| (k, b.1.clone()))
    }).collect()
}

/// Motion ids of the moves: (own bank slots, common bank slots), each sorted and unique.
pub fn motion_slots(unkeyed: &[u8]) -> Option<(Vec<u16>, Vec<u16>)> {
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let (off, n) = (u(0xdc + 8 * 8)? as usize + 0x1a0, u(0xdc + 8 * 8 + 4)? as usize);
    if n == 0 || n > 10_000 || off + 52 * n > d.len() { return None; }
    let (mut own, mut common) = (Vec::new(), Vec::new());
    for k in 0..n {
        let id = u(off + 52 * k)?;
        if id & 0x8000 != 0 { common.push((id & 0x3fff) as u16); } else if id & 0x4000 != 0 { own.push((id & 0x3fff) as u16); }
    }
    for v in [&mut own, &mut common] { v.sort_unstable(); v.dedup(); }
    Some((own, common))
}

/// Round-start motions of a fighter, from the round dispatcher: the move-list header holds 33 shortcut
/// move indices at +0x14 (id 0x8000 | k = shortcut k); shortcut 0 is the dispatcher every fighter enters at
/// each round setup, shortcut 1 the neutral stance. The dispatcher's transitions are tried in order and the
/// first whose requirements hold wins (game state: scene, fight phase, round result, match over, costume,
/// buttons; random selectors 0xbc..0xc2 = (obj+0x2e2 + G) mod n). Each situation lists its outcomes with
/// probabilities and the move chain they play: [bank ("own"/"common"), bank slot, loops].
pub fn rounds(unkeyed: &[u8], costume: i32, char_id: i32) -> Option<serde_json::Value> {
    use serde_json::json;
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let blk = |i: usize| -> Option<(usize, usize)> { Some((u(0xdc + 8 * i)? as usize + 0x1a0, u(0xe0 + 8 * i)? as usize)) };
    let (o8, n8) = blk(8)?; let (o5, n5) = blk(5)?; let (o1, n1) = blk(1)?;
    if n8 == 0 || o8 + 52 * n8 > d.len() { return None; }
    let alias: Vec<u32> = (0..33).map(|k| u(0x14 + 4 * k).unwrap_or(0)).collect();
    let mv = |i: usize, k: usize| u(o8 + 52 * i + 4 * k).unwrap_or(0);
    let resolve = |m: u32| -> usize { if m & 0x8000 != 0 { alias.get((m & 0x7fff) as usize).copied().unwrap_or(0) as usize } else { m as usize } };
    let reqs = |mut i: usize| -> Vec<(u16, u16)> {
        let mut r = Vec::new();
        while i < n1 && r.len() < 32 {
            let o = o1 + 4 * i;
            let (c, p) = (u16::from_le_bytes([d[o], d[o + 1]]), u16::from_le_bytes([d[o + 2], d[o + 3]]));
            if c == 0x107 { break; }
            r.push((c, p)); i += 1;
        }
        r
    };
    let cancels = |mi: usize| -> Vec<(u32, Vec<(u16, u16)>, u32)> {
        let mut out = Vec::new();
        let mut j = mv(mi, 3) as usize;
        while j < n5 && out.len() < 256 {
            let w = |k: usize| u(o5 + 20 * j + 4 * k).unwrap_or(0);
            let (input, to) = (w(0), w(2));
            out.push((input, if input == 0x8000 { vec![] } else { reqs(w(1) as usize) }, to));
            if input == 0x8000 { break; }
            j += 1;
        }
        out
    };
    #[derive(Clone)]
    struct Ctx { phase: u16, wins_cmp: u16, round_result: u16, flags: u32, round_count: u16, match_over: bool, substate: u16, v: u32 }
    let costume = costume as u16;
    let ev = |c: u16, p: u16, x: &Ctx| -> bool {
        let rnd = |n: u32, mask: bool| if mask { (x.v & (n - 1)) == (p as u32 & (n - 1)) } else { x.v % n == p as u32 % n };
        match c {
            _ if c & 0x8000 != 0 => true,
            0 | 0xd2 => true,
            0xbc => rnd(2, true), 0xbd => rnd(3, false), 0xbe => rnd(4, true), 0xbf => rnd(5, false), 0xc0 => rnd(6, false), 0xc1 => rnd(7, false), 0xc2 => rnd(8, true),
            0xbb => true,
            0xc4 => p == 4, 0xc5 => x.phase == p, 0xc6 => x.wins_cmp == p, 0xc7 => x.round_result == p,
            0xc8 => p < 6 && (x.flags >> [0, 1, 5, 2, 3, 4][p as usize]) & 1 != 0,
            0xc9 => x.round_count == p, 0xca => x.match_over, 0xcb => x.substate == p, 0xcc => false, 0xcd => p == 0,
            0xce => p == 0, 0xcf => p != 0, 0xd0 => p == 0, 0xd1 => p != 0, 0xd4 | 0xd5 => false,
            0x7f => p == 0, 0x80 => p == 1, 0x81 => costume == p, 0x85 => p == 0,
            0x79 | 0x7d => false, 0x7a | 0x7e => true, 0x7b => char_id == p as i32, 0x7c => char_id != p as i32,
            _ => false,
        }
    };
    let dispatcher = alias[0] as usize;
    if dispatcher >= n8 { return None; }
    let disp = cancels(dispatcher);
    let pick = |x: &Ctx, buttons: u32| -> Option<u32> {
        for (input, r, to) in &disp {
            if *input == 0x8000 { return Some(*to); }
            if *input != 0 && *input & buttons == 0 { continue; }
            if r.iter().all(|&(c, p)| ev(c, p, x)) { return Some(*to); }
        }
        None
    };
    let motion_of = |mi: usize| -> serde_json::Value {
        let id = mv(mi, 0);
        if id & 0x8000 != 0 { json!(["common", id & 0x3fff]) } else if id & 0x4000 != 0 { json!(["own", id & 0x3fff]) } else { json!(null) }
    };
    // fighter camera of a move: command 0x80b3 with param 0x4000 | k (camera k of bank section 4) in the move's
    // command list (block 7, index at move +0x24; 8-byte records u16 frame, u16 cmd | 0x8000, u16 param)
    let (o7, n7) = blk(7)?;
    let camera_of = |mi: usize| -> Option<u16> {
        let li = mv(mi, 9);
        if li == u32::MAX { return None; }
        let h = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
        let mut j = li as usize;
        while j < n7 {
            let o = o7 + 8 * j;
            let (f, cmd, prm) = (h(o), h(o + 2), h(o + 4));
            if f == 0 { break; }
            if cmd == 0x80b3 && prm & 0x4000 != 0 { return Some(prm & 0x3fff); }
            j += 1;
        }
        None
    };
    // sound commands 0xb9..0xbc of a move: [frame, cmd, param] (frame flags as for the hand commands:
    // 0x8000 move time, 0x4000 from f on, 0x2000 up to f = fires at the start)
    let sounds_of = |mi: usize| -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        let li = mv(mi, 9);
        if li == u32::MAX { return out; }
        let h = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
        let mut j = li as usize;
        while j < n7 && out.len() < 64 {
            let o = o7 + 8 * j;
            let (f, cmd, prm) = (h(o), h(o + 2), h(o + 4));
            if f == 0 { break; }
            let c = cmd & 0x7fff;
            if cmd & 0x8000 != 0 && (0xb9..=0xbc).contains(&c) {
                let frame = if f & 0x8000 != 0 { f & 0x7fff } else if f & 0x4000 != 0 { f & 0xbfff } else if f & 0x2000 != 0 { 1 } else { f };
                out.push([frame as u32, c as u32, prm as u32]);
            }
            j += 1;
        }
        out
    };
    let chain = |start: u32| -> Vec<serde_json::Value> {
        let mut seq: Vec<usize> = Vec::new();
        let mut out = Vec::new();
        let mut mi = resolve(start);
        while out.len() < 6 && mi < n8 {
            let m = motion_of(mi);
            let nx = resolve(mv(mi, 4) & 0xffff);
            seq.push(mi);
            let loops = nx == mi;
            let mut item = json!({"move": mi, "motion": m, "loops": loops});
            if let Some(k) = camera_of(mi) { item["camera"] = json!(k); }
            let snd = sounds_of(mi);
            if !snd.is_empty() { item["sounds"] = json!(snd); }
            out.push(item);
            if loops || seq.contains(&nx) { break; }
            mi = nx;
        }
        out
    };
    let base = Ctx { phase: 1, wins_cmp: 2, round_result: 0, flags: 0, round_count: 0, match_over: false, substate: 2, v: 0 };
    let sit = |x: Ctx, buttons: u32| -> serde_json::Value {
        let mut count: std::collections::BTreeMap<u32, u32> = Default::default();
        for v in 0..840 { if let Some(t) = pick(&Ctx { v, ..x.clone() }, buttons) { *count.entry(t).or_default() += 1; } }
        let mut v: Vec<(u32, u32)> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        json!(v.into_iter().map(|(t, n)| json!({"p": (n as f32 / 840.0 * 10000.0).round() / 10000.0, "chain": chain(t)})).collect::<Vec<_>>())
    };
    let win = Ctx { phase: 9, match_over: true, wins_cmp: 0, round_result: 0, round_count: 2, ..base.clone() };
    let buttons: Vec<serde_json::Value> = [0x0010_0000u32, 0x0020_0000, 0x0040_0000, 0x0080_0000].iter().map(|&b| sit(win.clone(), b)).collect();
    Some(json!({
        "idle": chain(alias[1]),
        "intro": sit(base.clone(), 0),
        "win": sit(win.clone(), 0),
        "win_button": buttons,
        "round_win": sit(Ctx { phase: 9, round_result: 0, round_count: 1, ..base.clone() }, 0),
        "lose": sit(Ctx { phase: 9, match_over: true, round_result: 1, round_count: 2, wins_cmp: 1, ..base.clone() }, 0),
        "round_lose": sit(Ctx { phase: 9, round_result: 1, round_count: 1, wins_cmp: 1, ..base.clone() }, 0),
        "draw": sit(Ctx { phase: 9, round_result: 2, round_count: 1, ..base.clone() }, 0),
    }))
}

/// COMMAND LIST rows (pause menu page, 0x1ab240): block 15 of the move list, 0x38-byte records with string
/// offsets from +0x1a0: +0x04 English name, +0x10 English command (the draw uses only these), +0x32 row type.
/// Returned as (name, command, type) with the bytes kept as Latin-1 chars (0xF0 xx button icons, Shift-JIS pairs).
/// The page shows types 0, 5 and 6 (6 = section header, text in the command field); 1 / 2 are costume rows.
pub fn command_list(unkeyed: &[u8]) -> Vec<(String, String, u16)> {
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (Some(off), Some(n)) = (u(0x154), u(0x158)) else { return Vec::new() };
    let base = 0x1a0;
    let s = |p: Option<usize>| -> String {
        let Some(o) = p.and_then(|p| p.checked_add(base)).filter(|&o| o < d.len()) else { return String::new() };
        let b = &d[o..];
        b[..b.iter().position(|&c| c == 0).unwrap_or(b.len()).min(512)].iter().map(|&c| c as char).collect()
    };
    (0..n.min(2048)).filter_map(|i| {
        let r = base + off + 0x38 * i;
        if r + 0x38 > d.len() { return None; }
        let t = u16::from_le_bytes([d[r + 0x32], d[r + 0x33]]);
        Some((s(u(r + 4)), s(u(r + 0x10)), t))
    }).collect()
}

/// TRAINING's drills and the move-name matcher's patterns (0x1B26B0 / 0x1D4318), as `{"base": header +0xDA (an element
/// from it on names a group of block 16), "seq": block 12's u16s (the patterns' elements, 0 ending one; 0xFFFF skips
/// history; the drills' and the rows' chains' row lists), "groups": block 16's (start in seq, 1: any move but those),
/// "patterns": block 17's (steps allowed, start in seq), "drills": block 18's (start in seq, rows), "rows": each COMMAND
/// LIST row's (+0x2C chain start in seq or -1, +0x2E first pattern or -1, +0x30 patterns)}`.
pub fn training(unkeyed: &[u8]) -> Option<serde_json::Value> {
    let d = decompress(unkeyed);
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let h = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let blk = |i: usize| Some((u(0xdc + 8 * i)? + 0x1a0, u(0xe0 + 8 * i)?.min(1 << 16)));
    let halves = |i: usize, w: usize| -> Option<Vec<Vec<u16>>> {
        let (o, n) = blk(i)?;
        (0..n).map(|k| (0..w).map(|j| h(o + 2 * (w * k + j))).collect()).collect()
    };
    let seq: Vec<u16> = halves(12, 1)?.concat();
    let (ro, rn) = blk(15)?;
    let rows: Vec<[i16; 3]> = (0..rn).map(|i| Some([0x2c, 0x2e, 0x30].map(|k| h(ro + 0x38 * i + k).unwrap_or(0) as i16))).collect::<Option<_>>()?;
    Some(serde_json::json!({"base": h(0xda)?, "seq": seq, "groups": halves(16, 2)?, "patterns": halves(17, 2)?, "drills": halves(18, 2)?, "rows": rows}))
}

#[cfg(test)]
mod training_tests {
    /// `T4_DISC=..`: Kazuya's (slot 56) drills and drill 1's rows as PCSX2's RAM held them in TRAINING (t4eng28: header
    /// +0x16C 0x14088F, 0x908A5, 0x908AF; block 12 from 2191 the rows 3, 2, 20, ...).
    #[test]
    fn kazuyas_drills_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let t = super::training(&a.read_keyed(rel.entry(320 + 6 * 56))?).ok_or_else(|| anyhow::anyhow!("no training"))?;
        assert_eq!(t["drills"], serde_json::json!([[2191, 20], [2213, 9], [2223, 9]]));
        let seq: Vec<u64> = t["seq"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect();
        assert_eq!(seq.get(2191..2212), Some(&[3, 2, 20, 9, 14, 12, 39, 42, 64, 7, 6, 22, 19, 34, 15, 10, 33, 63, 11, 51, 0][..]));
        assert_eq!(t["rows"].as_array().map(Vec::len), Some(71));
        Ok(())
    }
}
