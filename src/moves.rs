//! A fighter's moves as the pause menu's COMMAND LIST names them (t4core/FORMATS.md, fight data): each row's practice
//! demonstration (blocks 12-14 of the move list: pad frames) played frame by frame through the move system as the
//! PS2 runs it: the pad encoded (0x19DBE0) into the 256-frame history (0x19DA70), the current move's cancel list
//! walked (0x1A0658: windows, the input test 0x19DEA0, the requirement codes 0x1B5300, the effects 0x1C15A8), a taken
//! entry waiting for its frame (+0x12), moves ending at their motion's length into the next one (0x1A1D90). The
//! opponent is the practice dummy, a copy of the fighter: both are posed each frame (scaled tracks, `fight::push_out`),
//! the attack volumes (move +0x2C bones) tested against the dummy's hurt spheres (`fight::hits`), a hit's reaction and
//! its pushback (`fight::reaction`, `fight::pushback`) taken by the dummy's move step; the move steps alternate by the
//! frame's parity (0x19ABE0).
//!
//! Checked in PCSX2 against every row of Steve, Paul, Christie and Jin (t4core/RE.md: the moves entered frame by frame,
//! the hits, the dummy's reactions and the distance).
//!
//! shortcut: side throws, sidesteps and the turns to the opponent differ; upgrade with the T4 rule set
//! in kumite_sim (phase 3).

use crate::movelist::decompress;
use crate::u32le;

/// One move a row plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    /// Index in block 8.
    pub index: u32,
    /// Damage of the first hit record whose requirements pass; `None`: the move does not hit. 0x4000 = a throw's grab.
    pub damage: Option<u32>,
    /// Hit level and properties (+0x08): low byte 0x12 / 0x17 / 0x0F with byte 1 = 4 high, 2 mid, 1 low [H].
    pub level: u32,
    /// First and last active frame (+0x30, +0x31).
    pub active: (u8, u8),
}

/// A COMMAND LIST row: its English name and command (button glyphs as text), and what its demonstration plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub command: String,
    pub moves: Vec<Move>,
    /// Its demonstration: the pad (PS2 bits, P1's side) each frame.
    pub demo: Vec<u16>,
    /// Its +0x34, how PRACTICE's DEFENCE plays it (0x1AE1D8): 0 never, 2 and 4 its second play, 3 and 4 until it ends.
    pub pick: u16,
    /// `demo`'s plays ([`List::plays`]).
    pub plays: Vec<[u16; 8]>,
    /// The first play's frames its command's inputs are done at ([`List::inputs`]).
    pub inputs: Vec<u16>,
    /// The moves whose attack touched the dummy (0x1A5C08), in order, with the damage dealt (0x1A4A18).
    pub hits: Vec<(u32, u32, u16)>,
    /// Per frame: my move, the dummy's move, the distance +0x20C (mm).
    pub frames: Vec<(u32, u32, f32)>,
}

/// A fighter's body as the fight needs it: the skeleton, its percent (the chr's +0x6C) and move `m`'s motion.
struct Shape<'a> {
    skel: &'a [crate::chr::Bone],
    scale: f32,
    motion: &'a dyn Fn(u32) -> Option<&'a [u8]>,
}

/// The rows of the move list `unkeyed` (keyed prefix undone, still LZSS-packed) of character `character` (the move
/// list's own number for itself, requirement 0x77: slot / 4) with its `model`, its motions taken from the fighter's own
/// bank `own` and the common bank `common`; row `i` starts in the stance at frame `start(i).0`, `start(i).1` mm (hips
/// to hips) from the practice dummy, a copy of the same fighter.
pub fn command_rows(
    unkeyed: &[u8],
    character: u16,
    own: &[u8],
    common: &[u8],
    model: &crate::chr::Model,
    start: &dyn Fn(usize) -> (u32, i32),
) -> Vec<Row> {
    let l = List(decompress(unkeyed));
    let motion = |m: u32| {
        let id = l.mv(m, 0)?;
        let bank = if id & 0x8000 != 0 { common } else { own };
        bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
    };
    let shape = Shape { skel: &model.bones, scale: model.scale, motion: &motion };
    let (Some(off), Some(n)) = (l.u(0x154), l.u(0x158)) else { return Vec::new() };
    (0..n.min(2048) as usize)
        .map_while(|i| {
            let r = 0x1A0 + off as usize + 0x38 * i;
            l.0.get(r..r + 0x38)?;
            let demo = l.demo(l.h(r + 0x28)?, l.h(r + 0x2A)?);
            let (name, command) = (l.text(l.u(r + 4)?), glyphs(&l.text(l.u(r + 0x10)?)));
            let row = Fight::new(&l, character, [&shape; 2], start(i)).play(&demo, 0, name, command);
            Some(Row {
                pick: l.h(r + 0x34)?,
                plays: l.plays(l.h(r + 0x28)?, l.h(r + 0x2A)?),
                inputs: l.inputs(l.h(r + 0x28)?),
                ..row
            })
        })
        .collect()
}

/// The move list `unkeyed` (keyed prefix undone, still LZSS-packed) as the tables OpenKumite's Tekken 4 rules read
/// (`kumite_sim::t4`): the 33 shortcuts (header +0x14), the moves (block 8: 13 words), the cancel entries (block 5)
/// and group lists (block 6: 5 words), the requirement lists (block 1: code, parameter), the hit records (block 2: 3
/// words), the motion inputs (block 10: frames, steps, first step) and their steps (block 11), the reaction records
/// (block 0: 80 bytes each), the pushbacks (block 3: frames, speed, values, first value) and their values (block 4),
/// the moves' sound lists (block 9: u16 kind << 12 | id, each list from move +0x20 up to 0xFFFF; 0x226318), the
/// timed commands (block 7: u16 frame, code, parameter; from move +0x24), the sides' bounds (header +0x98) and the
/// move numbers of the parries' lists (header +0x13C from 0x1A0: u16, as far as requirements 0xF1 / 0xF8 and the
/// names' pairs and groups read), and practice's move names' matcher (`names`, 0x1B26B0: the first group number +0xDA,
/// each COMMAND LIST row's pair index +0x2E, pair count +0x30 and type +0x32, the pairs +0x164 and the groups +0x15C).
/// None: not a move list.
pub fn tables(unkeyed: &[u8]) -> Option<serde_json::Value> {
    let l = &List(decompress(unkeyed));
    let block = |b: usize, size: usize, read: &dyn Fn(usize) -> Option<serde_json::Value>| -> Vec<serde_json::Value> {
        (0..).map_while(|i| l.rec(b, i, size)).map_while(read).collect()
    };
    let words = |n: usize| {
        move |o: usize| -> Option<serde_json::Value> {
            (0..n).map(|k| l.u(o + 4 * k)).collect::<Option<Vec<u32>>>().map(Into::into)
        }
    };
    let half = |o: usize| Some(serde_json::json!([l.h(o)?, l.h(o + 2)?]));
    let input = |o: usize| Some(serde_json::json!([l.h(o)?, l.h(o + 2)?, l.u(o + 4)?]));
    l.u(0x154)?;
    // (0x1B5138) the move numbers requirements 0xF1 / 0xF8 (0xFF / 0x106) read from their p up to a 0: up to the last
    // list one names
    let at = |k: usize| l.h(0x1A0 + l.u(0x13C)? as usize + 2 * k);
    // (practice's move names, 0x1B26B0: each COMMAND LIST row's +0x2E / +0x30 pick pairs of the list at +0x164 (u16
    // steps, u16 first number), whose numbers run newest first up to a 0: a move's +0x14, 0xFFFF any moves up to the
    // next, from +0xDA on a group of +0x15C (u16 first number, u16 1 = not in it) whose numbers run up to a 0)
    let base = l.h(0xDA)?;
    // (each row's pair index, count and type +0x32)
    let rows: Vec<[i16; 3]> = (0..l.u(0x158)?.min(2048) as usize)
        .map_while(|i| {
            let r = 0x1A0 + l.u(0x154)? as usize + 0x38 * i;
            Some([l.h(r + 0x2E)? as i16, l.h(r + 0x30)? as i16, l.h(r + 0x32)? as i16])
        })
        .collect();
    let pairs_n = rows.iter().filter(|r| r[0] >= 0).map(|r| r[0] as usize + r[1].max(0) as usize).max().unwrap_or(0);
    let pair =
        |k: usize| Some([l.h(0x1A0 + l.u(0x164)? as usize + 4 * k)?, l.h(0x1A0 + l.u(0x164)? as usize + 4 * k + 2)?]);
    let pairs: Vec<[u16; 2]> = (0..pairs_n).map_while(pair).collect();
    let run = |s: usize| (s..s + 256).map_while(at).take_while(|&n| n != 0).collect::<Vec<u16>>();
    let groups_n = pairs
        .iter()
        .flat_map(|p| run(p[1] as usize))
        .filter(|&n| n >= base && n != 0xFFFF)
        .map(|n| (n - base) as usize + 1)
        .max()
        .unwrap_or(0);
    let group =
        |g: usize| Some([l.h(0x1A0 + l.u(0x15C)? as usize + 4 * g)?, l.h(0x1A0 + l.u(0x15C)? as usize + 4 * g + 2)?]);
    let groups: Vec<[u16; 2]> = (0..groups_n).map_while(group).collect();
    // (the move numbers requirements 0xF1 / 0xF8 / 0xFF / 0x106 read from their p, the pairs' and the groups' up to a 0)
    let firsts = block(1, 4, &half)
        .iter()
        .filter_map(|r| Some((r.get(0)?.as_u64()?, r.get(1)?.as_u64()? as usize)))
        .filter(|r| matches!(r.0, 0xF1 | 0xF8 | 0xFF | 0x106))
        .map(|r| r.1)
        .chain(pairs.iter().chain(&groups).map(|p| p[1] as usize))
        .collect::<Vec<_>>();
    let numbers: Vec<u16> = firsts
        .iter()
        .max()
        .map(|&last| {
            let end = (last..last + 256).find(|&k| at(k).is_none_or(|n| n == 0)).unwrap_or(last + 256);
            (0..end).map_while(at).collect()
        })
        .unwrap_or_default();
    Some(serde_json::json!({
        "aliases": (0..33).map(|k| l.alias(k)).collect::<Vec<u32>>(),
        "moves": block(8, 52, &words(13)),
        "cancels": block(5, 20, &words(5)),
        "groups": block(6, 20, &words(5)),
        "requirements": block(1, 4, &half),
        "hits": block(2, 12, &words(3)),
        "inputs": block(10, 8, &input),
        "steps": block(11, 4, &words(1)).into_iter().filter_map(|v| v.get(0).cloned()).collect::<Vec<_>>(),
        "reactions": block(0, 80, &|o| l.0.get(o..o + 80).map(|b| b.to_vec().into())),
        "pushbacks": block(3, 12, &|o| Some(serde_json::json!([l.h(o)?, l.h(o + 2)? as i16, l.h(o + 4)?, l.u(o + 8)?]))),
        "pushback_values": block(4, 2, &|o| Some((l.h(o)? as i16).into())),
        "sound_lists": block(9, 2, &|o| Some(l.h(o)?.into())),
        "commands": block(7, 8, &|o| Some(serde_json::json!([l.h(o)?, l.h(o + 2)?, l.h(o + 4)?]))),
        "bounds": (0..4).map(|k| l.h(0x98 + 2 * k)).collect::<Option<Vec<u16>>>(),
        "numbers": numbers,
        "names": {"base": base, "rows": rows, "pairs": pairs, "groups": groups},
    }))
}

/// Motion bank file `id` (a fighter's own: section 0 of its container; the common bank: a keyed whole file).
pub fn motion_bank(a: &mut crate::archive::Archive, id: u16) -> anyhow::Result<Vec<u8>> {
    let mut body = a.read(id)?;
    if crate::motion::parse_bank(&body).is_some() {
        return Ok(body);
    }
    // (parse reads the keyed header: key a copy again)
    let mut keyed = body.clone();
    crate::container::unkey(&mut keyed, id);
    if let Some(sec) = crate::container::parse(&keyed, id).as_ref().and_then(|s| s.first()) {
        let r = sec.offset as usize..(sec.offset as usize).saturating_add(sec.size as usize);
        if let Some(b) = body.get(r).filter(|b| crate::motion::parse_bank(b).is_some()) {
            return Ok(b.to_vec());
        }
    }
    crate::container::unkey(&mut body, id);
    anyhow::ensure!(crate::motion::parse_bank(&body).is_some(), "file {id}: not a motion bank");
    Ok(body)
}

/// The fighter model of file `id` (the slot's entry 322: the CHR section of its container).
pub fn model(a: &mut crate::archive::Archive, id: u16) -> anyhow::Result<crate::chr::Model> {
    let body = a.read(id)?;
    let mut keyed = body.clone();
    crate::container::unkey(&mut keyed, id);
    crate::container::parse(&keyed, id)
        .into_iter()
        .flatten()
        .filter_map(|s| body.get(s.offset as usize..(s.offset as usize).saturating_add(s.size as usize)))
        .find(|b| crate::chr::is_chr(b))
        .and_then(crate::chr::parse)
        .ok_or_else(|| anyhow::anyhow!("file {id}: no model"))
}

struct List(Vec<u8>);

impl List {
    fn u(&self, o: usize) -> Option<u32> {
        u32le(&self.0, o)
    }
    fn h(&self, o: usize) -> Option<u16> {
        Some(u16::from_le_bytes(*self.0.get(o..)?.first_chunk()?))
    }
    /// Record `i` of block `b` (`size` bytes each): its offset, when inside the block and the data.
    fn rec(&self, b: usize, i: usize, size: usize) -> Option<usize> {
        let (o, n) = (self.u(0xDC + 8 * b)? as usize + 0x1A0, self.u(0xE0 + 8 * b)? as usize);
        let at = o.checked_add(i.checked_mul(size)?)?;
        (i < n && at + size <= self.0.len()).then_some(at)
    }
    fn text(&self, o: u32) -> String {
        let b = self.0.get(0x1A0 + o as usize..).unwrap_or_default();
        b.iter().take_while(|&&c| c != 0).take(512).map(|&c| c as char).collect()
    }
    /// Shortcut `k` (move-list header +0x14: 33 move indices; 1 is the stance).
    fn alias(&self, k: u32) -> u32 {
        self.u(0x14 + 4 * k as usize).unwrap_or(0)
    }
    fn dest(&self, t: u32) -> u32 {
        if t & 0x8000 != 0 { self.alias(t & 0x7FFF) } else { t & 0xFFFF }
    }
    /// Word `k` of move `m` (block 8, 52 bytes).
    fn mv(&self, m: u32, k: usize) -> Option<u32> {
        self.u(self.rec(8, m as usize, 52)? + 4 * k)
    }
    /// Requirement list `j` (block 1: u16 code, u16 parameter) up to its 0x107.
    fn reqs(&self, mut j: usize) -> Vec<(u16, u16)> {
        let mut out = Vec::new();
        while let Some(o) = self.rec(1, j, 4) {
            match (self.h(o), self.h(o + 2)) {
                (Some(0x107) | None, _) => break,
                (Some(c), p) => out.push((c, p.unwrap_or(0))),
            }
            if out.len() > 32 {
                break;
            }
            j += 1;
        }
        out
    }
    /// The hit record of move `m` that lands (0x1A4458): the first of its chain (block 2 from move +0x18: u32
    /// requirements, damage, reaction in block 0) whose requirements `pass`; whether its list tests the counter hit
    /// (0xE9, kept in the defender's +0x32C).
    fn hit_record(&self, m: u32, pass: impl Fn(u16, u16) -> bool) -> Option<(u32, u32, bool)> {
        let first = self.mv(m, 6).filter(|&h| h != 0)? as usize;
        (first..first + 16).map_while(|h| self.rec(2, h, 12)).find_map(|o| {
            let r = self.reqs(self.u(o)? as usize);
            r.iter()
                .all(|&(c, p)| c & 0x8000 != 0 || pass(c, p))
                .then(|| Some((self.u(o + 4)?, self.u(o + 8)?, r.iter().any(|r| r.0 == 0xE9))))?
        })
    }
    /// Move `m`'s cancel entries (block 5, 20 bytes: command, requirements, destination, option, window bytes) in
    /// walk order, each 0x8003 entry replaced by its group list (block 6 from +0x08, up to 0x8004); the 0x8000 end last.
    fn cancels(&self, m: u32) -> Vec<[u32; 5]> {
        let mut out = Vec::new();
        let read = |b, j| -> Option<[u32; 5]> {
            let o = self.rec(b, j, 20)?;
            Some([self.u(o)?, self.u(o + 4)?, self.u(o + 8)?, self.u(o + 12)?, self.u(o + 16)?])
        };
        let Some(mut j) = self.mv(m, 3).map(|j| j as usize) else { return out };
        while let Some(e) = read(5, j) {
            if out.len() > 4000 {
                break;
            }
            if e[0] == 0x8003 {
                let mut g = e[2] as usize;
                while let Some(c) = read(6, g).filter(|c| c[0] != 0x8004 && out.len() < 4000) {
                    out.push(c);
                    g += 1;
                }
            } else {
                out.push(e);
            }
            if e[0] == 0x8000 {
                break;
            }
            j += 1;
        }
        out
    }
    /// The demonstration of a row: `count` demos from block 12 at `first` (indices into block 13: +0x0E steps,
    /// +0x10 first step in block 14; a step is u16 pad bits, u8 frames, u8 flags), as pad states one per frame.
    fn demo(&self, first: u16, count: u16) -> Vec<u16> {
        self.demos(first, count).flat_map(|o| self.steps(o)).collect()
    }

    /// Each of a row's demos' block 13 record (0x1AA600: +0x00 the other fighter's behaviour, +0x02 how far apart they
    /// start in mm, +0x04 .. +0x0C) and its frames in `demo`.
    fn plays(&self, first: u16, count: u16) -> Vec<[u16; 8]> {
        let play = |o: usize| {
            std::array::from_fn(|k| if k == 7 { self.steps(o).count() as u16 } else { self.h(o + 2 * k).unwrap_or(0) })
        };
        self.demos(first, count).map(play).collect()
    }

    /// The frames of a row's first demo its command's inputs are done at, one an input: a step begun adds its flags to the
    /// count the COMMAND LIST's demonstration marks (0x19C2B8, +0x273), but for the first step's.
    fn inputs(&self, first: u16) -> Vec<u16> {
        let (mut at, mut out) = (0, vec![]);
        for (k, x) in self.demos(first, 1).flat_map(|o| self.raw_steps(o)).enumerate() {
            if k > 0 {
                out.extend(std::iter::repeat_n(at, (x >> 24) as usize));
            }
            at += (x >> 16) as u16 & 0xFF;
        }
        out
    }

    /// A row's demos' block 13 records.
    fn demos(&self, first: u16, count: u16) -> impl Iterator<Item = usize> + '_ {
        let count = if first == 0xFFFF { 0 } else { usize::from(count) };
        (0..count).map_while(move |k| {
            let d = self.rec(12, usize::from(first) + k, 2).and_then(|o| self.h(o))?;
            self.rec(13, usize::from(d), 20)
        })
    }

    /// A demo's pad each frame.
    fn steps(&self, o: usize) -> impl Iterator<Item = u16> + '_ {
        self.raw_steps(o).flat_map(|x| std::iter::repeat_n(x as u16, ((x >> 16) & 0xFF) as usize))
    }

    /// A demo's steps as block 14 has them: u16 pad bits, u8 frames, u8 inputs done.
    fn raw_steps(&self, o: usize) -> impl Iterator<Item = u32> + '_ {
        let (n, s) = (usize::from(self.h(o + 0x0E).unwrap_or(0)), self.u(o + 0x10).unwrap_or(0) as usize);
        (s..s + n.min(1000)).map_while(|q| self.rec(14, q, 4).and_then(|o| self.u(o)))
    }
}

/// One frame of input as the fighter keeps it (+0x6CA buttons: new 1/2/4/8, held 0x10.., up 0x100..; +0x6CC the
/// held direction 1 << numpad; +0x6CE the direction entered this frame, 1 = none).
#[derive(Clone, Copy)]
struct Input {
    buttons: u32,
    held: u32,
    new: u32,
}

/// Bones of the 14 hurt spheres +0x39C (table 0x2B0A08); 0x1B47B0 lifts the head's 120 and the hips' 60.
const HURT_BONES: [usize; 14] = [20, 16, 12, 8, 19, 15, 11, 7, 3, 10, 6, 0, 18, 14];
/// Bones of the 8 push-out spheres +0x4B4 (table 0x2B0990).
const PUSH_BONES: [usize; 8] = [3, 11, 7, 0, 19, 15, 20, 16];

/// The look-at's globals of player p (0x18B5E8; 0x18B410 clears them).
#[derive(Clone, Copy, Default)]
struct Look {
    /// The body's turn (gp-0x5000, radians from +0x7E), its target (gp-0x4FF8) and side (gp-0x4FF0).
    body: (f32, f32, u8),
    /// The neck's (game bone 3) and the head's (4) yaw, pitch and side (gp-0x5028 / -0x5020 / -0x5018, gp-0x5040 /
    /// -0x5038 / -0x5030).
    head: [(f32, f32, u8); 2],
    /// How far the head looks, 0-6 (gp-0x5048).
    weight: i32,
    /// Game bone 2's y row: its yaw less +0x7E's integer (gp-0x4FE0: the PS2 subtracts it unconverted) and its pitch
    /// (gp-0x4FD0), and their steps from the frame before (gp-0x4FE8 / -0x4FD8).
    own: [f32; 2],
    step: [f32; 2],
}

/// What a parry's or reversal's requirements read of the attacker (0x1B70EC..0x1B7540's s2): its hit level +0x154,
/// +0x189 (effect 0x4F: not to be parried), its bearing +0x80, its move's limb bytes +0x2C and number +0x14, its +0x152.
#[derive(Clone, Copy)]
struct Att {
    level: u16,
    no_parry: bool,
    off: i16,
    limbs: u32,
    id: u32,
    dmg: u32,
}

/// A fighter in practice: P1 plays a demonstration, P2 (the dummy) stands and reacts.
struct Fighter<'a> {
    l: &'a List,
    shape: &'a Shape<'a>,
    character: u16,
    /// The distance to the opponent (+0x20C: hips to hips in x / z, mm).
    dist: f32,
    mv: u32,
    frame: u32,
    /// The taken entry waiting for its frame (+0x328 / +0x334): destination, option, frame; and whether a move's early
    /// end took it under a class 0x800 end entry (its class 0x400 / 0x800 becomes 0x800: 0x1A2200).
    pend: Option<(u32, u32, u32)>,
    pend_end: Option<u32>,
    /// The pending entry is a move's end (+0x178: 3 early, 4 the end entry at the motion's end; only these set +0x199).
    by_end: u8,
    /// The variables +0x2D6, +0x2D8, +0x2DA, +0x2DC, +0x2DE, +0x16A, +0x2E0 the effects set.
    var: [u16; 7],
    /// My attack hit this frame (+0x258), and this move already hit (0x1A4E50: +0x104).
    hit: bool,
    done: bool,
    ring: Vec<Input>,
    /// Root (x, z: +0, +8), facing +0x0E (65536 a turn), the hips +0xE00, their copy before the pose +0x538, where the
    /// pose put track 0 (+0x14: x, z).
    root: [f32; 2],
    facing: u16,
    hips: [f32; 3],
    before: [f32; 3],
    anchor: [f32; 2],
    /// +0x181: 1 by a launch's entry (class 0x2000, 0x1A3174), 2 by homing's move (0x1AF564), 0 by every switch
    /// (0x1A29DC): the pose (0x183840) leaves +0x14 and the root's matrix on the root, track 0 and the pelvis' x / z
    /// not added (1: its y neither)
    rooted: u8,
    /// The pose's places by game bone (0 the hips, g the file's g - 1), turned to the facing and moved to the root.
    bones: Vec<[f32; 3]>,
    spheres: [[f32; 4]; 8],
    hurt: [[i32; 3]; 14],
    /// The attack volumes +0x33C (a segment each: start x, y, z, end x, y, z) and how many are live (+0x26B).
    attack: [[i32; 6]; 2],
    live: usize,
    /// A move whose first volume end is 0x73 (Yoshimitsu's Poison Breath) hits with its mist instead (0x1C1318): the
    /// particles' segments of this frame (0x1CE1E38 + 0x188 x player, up to 16).
    mist: Vec<Mist>,
    mist_segs: Vec<[i32; 6]>,
    /// Inside my move's counter-hit window +0x1D..+0x1E (+0x261).
    counter: bool,
    /// The reaction the hit chose (0x1A5F68 -> 0x1A2368: move, class +0x324) for each side +0x88, taken by my move step
    /// in the walk by the side 0x1A5660 gives there (after the push-out) as a pending entry, and the hit's reaction
    /// record (+0x338, block 0).
    react: Option<[Option<(u32, u32)>; 4]>,
    /// The destination as the pending entry wrote it (+0x328: a move or 0x8000 | shortcut) and the one the move was
    /// entered by (+0x15C).
    code: u32,
    /// The move effect 0x69 gives the opponent (0x1A1D28) and the effects on its variables (0x29-0x2B, 0x3E-0x45), handed
    /// over by the fight.
    gives: Option<u16>,
    gives_var: Vec<(u16, u16)>,
    /// Frames I cannot guard (+0x2C8: effect 0x49; 0x1B0D10 counts it down with +0x156's guard bits cleared, both
    /// fighters' unguarded hits end it); a hit then takes the reaction's strong side (+0x2C -> +0x25A).
    nog: u16,
    /// Frames an attacker's turn follows me (+0x2C6: effect 0x4A, counted down by the update 0x1B0860; Xiaoyu's Rain
    /// Dance 525 / 526 give 9), and the opponent's as my update reads it.
    evade: u16,
    opp_evade: u16,
    /// I was hit on the strong side this frame (+0x25A), and the opponent was, out of its counter window (requirement
    /// 0x59) as my walk sees it.
    strong: bool,
    opp_strong: bool,
    /// My screen side (+0x19E: on the right), set by the fight's camera.
    screen: bool,
    /// My hit level +0x154: the move's +0x08 at a switch (0x1A2B60), effect 0x54 (Jin's 440 held: 0x607).
    level: u16,
    came: u32,
    /// A throw's damage this frame (effects 0x22-0x24: kind +0x26C, amount +0x28A) and whether I am a throw's partner
    /// (+0x14C < 0: a class 0x1C00 entry).
    throw_dmg: (u8, u16),
    thrown: bool,
    /// The push-out moved me this frame (+0x6B0 not 0), and none this frame (+0x25E: the timed effect 0x56 with 0).
    pushed: bool,
    no_push: bool,
    rec: usize,
    /// Where the opponent is (+0x7C: from my hips to its hips, 65536 a turn) and my body's turn off it then (+0x80).
    to: u16,
    off: i16,
    /// My body's turn +0x20 (radians: +0x7E plus the yaw of the motion's root after the hand-off, 0x183500), which
    /// +0x80 measures from.
    turn20: f32,
    /// The pushback left (per frame, last first: +0x2AE frames of +0x2E8 plus +0x2B0 values of block 4) and its
    /// direction +0x2B2.
    pushback: Vec<f32>,
    /// The block 4 values of it left (+0x2B0), and repeated side reactions (0x1A0B48): their count +0x2CC, the frames
    /// they last +0x2CE and the last one's option +0x31E.
    push_values: usize,
    /// My move's damage +0x152: its hit record's at a switch (0x1A2AE0, 0 for a grab), the record's that hit at a hit
    /// (0x1A4538).
    /// shortcut: +0x288 (0x1A1AE0) in its place at a switch is left out
    dmg: u32,
    sides: (u16, i16, u16),
    push_dir: u16,
    /// The end entry's window while its move's list is walked early (gp-0x6AA4 / gp-0x6AA0, requirements 0x6B-0x6D).
    early: Option<(u32, u32)>,
    /// The block 3 record of the last pushback (+0x314) effect 0x7A hands to the opponent.
    push_rec: Option<u32>,
    /// The direction the last hit or launch pushed me (+0x2B4: the walls' contact reads it; effect 0x74 turns only +0x2B2).
    pushed_to: u16,
    /// Homing (+0x172: 1 armed by an entry of class 7, 2 moving) and its velocity +0xD0 / +0xD4.
    homing: u8,
    vel: [i32; 2],
    /// I was hit (+0x173: until a move switch on a frame without a hit), and hit this frame (+0x257 / +0x254: cleared
    /// by 0x1A6DD8 in the next frame's sim, after its first pose).
    struck: bool,
    struck_now: bool,
    /// The option word of the entry my move was entered by (+0x324; bit 14 = +0x330, bit 17 = +0x333 / +0x31C).
    opt: u32,
    blend: Blend,
    /// The move to blend into (effect 0x70: +0xC4 = move p, +0x17C my frame then), its frame + 1 (+0x17A, effect 0x6F)
    /// and the blend's frames (+0x17B, 0x71); a switch clears +0xC4 and sets both to 1 (0x1A2A74..0x1A2A8C): Christie's
    /// ginga.
    other: (Option<(u32, u32)>, u16, u16),
    /// The body's turn +0x7E (the bones turn by it; track 0 and the root by the facing +0x0E), the turn mode +0x182 the
    /// entry's class set, the turn so far +0x8C, +0x2BE frames of +0x2C0, and where the opponent was last seen beyond
    /// 512 mm (+0x8A).
    yaw: u16,
    /// Moves entered by a class 0x2000 entry since the last switch without a hit (+0x15A: 0x1A315C; 40 % damage).
    juggle: u16,
    turn: u8,
    turned: i16,
    turn_left: i16,
    turn_step: i16,
    seen: u16,
    /// The opponent's hips at the frame's start, and (+0xE0 / +0xE4, whole mm) where they were at my last switch (0x1A29EC).
    opp_hips: [f32; 3],
    mark: [i32; 2],
    /// The look-at's state (0x18B5E8) and the opponent's game bone 3 it turns to.
    look: Look,
    opp_head: [f32; 3],
    /// The arena's floor and the body on it (0x187808), the opponent's drop onto it (its ground record +0).
    floor: Option<&'a crate::ik::Floor>,
    ik: crate::ik::State,
    opp_drop: f32,
    /// The levels I guard (+0x156): the practice dummy's STAND GUARD sets 0x10 (highs and mids, PCSX2).
    guard: u16,
    /// Played by a pad (+0x1A1: P1): neutral states guard too.
    pad: bool,
    /// The state an effect 0x53 or the update set (+0xC8) until the next switch.
    state: Option<u32>,
    /// +0x17F: 0 at every switch (0x1A2A0C), 1 by a class 0x1400 entry (0x1A30F8), effect 0x47 p: while not 0 the update
    /// takes my state from the held direction (0x1B0AD4).
    stance: u8,
    /// The root's height (+4) and the juggle (0x1B17C8): airborne +0x26F, a float +0x270 (its height +0x304), the speed
    /// up +0x2F0 and the fall so far +0x2EC (6 more a frame).
    y: f32,
    air: bool,
    float: bool,
    vy: f32,
    fall: f32,
    float_y: f32,
    /// The launch's speed up (+0x2F4) and away (+0x2F8) the timed effects 0x80 / 0x81 start from.
    launched: (f32, f32),
    /// The last frame whose timed commands ran (+0x98: the frame before the move step).
    timed: u32,
    /// The move's time (+0x9C: 1 at a switch, a frame more each step, held frames too) and its value before (+0x9E).
    time: (u32, u32),
    /// The frames since the switch (+0xA2: 1 at a switch, one more each step, whatever the speed: 0x1A2860).
    ticks: u32,
    /// The motion speed +0xCC (4096 a frame a step; 0x1000 at a switch, effects 0x6A / 0x6B) and what it sums: the frame
    /// +0xAC, the time +0xB4 and the motion's frame +0xB0 (0x1A281C, 0x1A28F0: the frame, time and +0x9A their whole part;
    /// +0x9A is 1 at a switch to another motion, else the frame: 0x1A42C8).
    speed: i32,
    clock: [i32; 3],
    /// The way the motion plays (+0x14A): 1, or -1 backward from a class 0xC00 / 0x1000 switch (0x1A3054 / 0x1A3074).
    dir: i32,
    /// This frame's move step switched to another motion (+0x25F, 0x1A2CE0; cleared by each step 0x1A2878).
    /// shortcut: +0x178 = 1 / 3 (which also set it) is left out with the blend's other motion
    new_motion: bool,
    /// What a launch reads: my hips' rise this frame (+0x644, 0x1B0FE0; +0x630 the hips' height then), the rise of the
    /// attack volume that hit me (+0x690, 0x1B0FC0), the hit's damage (+0x286, 0x1A4D90), the side shortcut last taken
    /// (+0x158, 0x1B1C30) and whether the hit's record was the chain's counter-hit one (+0x32C).
    shortcut: u16,
    rise: f32,
    was_y: f32,
    swing: i32,
    struck_by: i16,
    /// The stun +0x2C2 and the recovery +0x2C4 (requirements 0x51 / 0x52: both 0 / not): set by the reactions' and
    /// the launch's switch (0x1A0DC0) and a throw partner's (0x1A0E20), counted down by the update (0x1B0A18).
    stun: i16,
    recover: i16,
    counter_rec: bool,
    /// Where the opponent is (+0x88 by 0x1A5660: 0 in front, 1, 2 behind, 3) and where I am for it.
    side: u16,
    opp_side: u16,
    /// The opponent's posture +0xC8.
    opp_state: u32,
    /// The opponent's move's first and last active frames (+0x30 / +0x31) and its frame +0x94.
    opp_act: [u32; 3],
    /// Not to be parried (+0x189: effect 0x4F, cleared by a switch 0x1A2A40); the attacker while my list is walked for a
    /// parry (0x1A1AE0); a reversal's damage +0x288 (the attacker's +0x152 / 2 + 25), my +0x152 at the next switch.
    no_parry: bool,
    att: Option<Att>,
    reversal: u16,
    /// The opponent's entry class (+0x324 & 0x3C00, requirement 0x21), hit level (+0x154), move id (its +0x14) and
    /// +0x16A.
    opp_class: u32,
    opp_level: u16,
    opp_id: u32,
    opp_16a: u16,
    opp_char: u16,
    /// The opponent's +0x170 (its move's +0x08 bits 8-15 at the switch, 0x1A2B54).
    opp_kind: u32,
    /// My hit was guarded (the opponent's +0x256, set with +0x258).
    blocked: bool,
    /// The start frame +0x326 of a class 0x800 entry (effects 0x5D-0x62).
    start: u16,
    /// Frames a launch holds my move at its +0x1F (+0x148: 0x1A2888).
    hold: u16,
    /// The last pose's track 0 (x, z) and its tracks 0 + 1 (+0x6C / +0x74); the turn modes' re-root (+0x198).
    track0: [f32; 2],
    local: [f32; 2],
    reroot: bool,
    /// The break presses (0x19DBE0): 1 (+0x268), 2 (+0x269), 1 + 2 (+0x26A), kept while +0x179 (a list tested them,
    /// until the next switch) and one is set.
    breaks: [bool; 3],
    latch: bool,
    /// The pose's game bone matrices (for the points the requirement codes 0xD7 / 0xD8 test).
    mats: Vec<crate::ik::M>,
    /// The arena's walls, the six body points' places last frame (+0x5B0), their contact bits this frame (+0x280..,
    /// requirements 0x6F-0x75) and the touched wall's angle (+0x290).
    walls: &'a [crate::fight::Wall],
    wall_last: Vec<[f32; 3]>,
    contact: [u8; 6],
    wall: u16,
    /// What the walls moved the hips' point in the last pose (+0x650: 0x1B8F00 moves the root and the hips by it).
    wall_off: [f32; 2],
    /// The walls move me with my throw's partner (+0x188: set by each switch 0x1A2A2C, effect 0x4D), or with the
    /// opponent whatever the throw (+0x193: cleared by each switch 0x1A2A9C, effect 0x4E).
    with_pair: (bool, bool),
    /// This frame's move step switched moves (+0x260: set by 0x1A2CEC, cleared by each step 0x1A287C).
    switched: bool,
    /// The camera's mode +0x168 (effect 0xBD; a switch clears it, 0x1A2A48): its weights 0x31A1F0.
    view: u16,
    /// The move whose motion mine plays (effect 0x6E, 0x1C2534: move p's record takes a copy of my move's but its motion
    /// and becomes my move, +0xBC / +0xC0), to the next switch.
    motion: Option<u32>,
    /// A throw's count +0x14C (class 0x1800 entries up from 1, 0x1C00 down from -1, others 0: 0x1A41D4), the opponent's
    /// root, anchor +0x14 and facing at my move step, and the drift a thrower's switch leaves (+0x2BC frames of +0x30C /
    /// +0x310 on the root and the hips: 0x1A1320, 0x1AF820).
    pair: i16,
    opp_place: ([f32; 2], [f32; 2], u16, i16, u16, [u8; 2]),
    drift: (u16, [f32; 2]),
    /// Down by the update (0x1AF308: +0xC8 |= 4 in a move of kind 14, +0x171 = state bits 11-15, from its +0x1D on; the
    /// switch's state has it not).
    down: bool,
}

type M3 = [[f32; 3]; 3];

/// The motion blend (0x253F30 -> 0x254390, used by the pose 0x1833D0 / 0x183170): mode +0xE74 (1 out of the last pose
/// after a switch, 2 toward a pending entry's move, 3 toward the end's move), weight +0xE98 of +0xE90 (4096 a frame),
/// the pelvis offset +0xE7C and the bones' differences (model +0x1AC); the last pose's local turns (+0x1A8) and pelvis
/// (+0xE60), and the move it showed (+0xE78); the root's height a switch out of a move of +0x28 bit 27 dropped.
/// A mist particle (0x241160, updated by 0x240FD0): a segment from `start` (+0x20) to `tip` (+0x50), both moving by
/// `vel` (+0x40); `age` +0x84, `dur` +0x86; `live` its flag 0x10 (hits).
struct Mist {
    start: [f32; 3],
    tip: [f32; 3],
    vel: [f32; 3],
    age: i16,
    dur: i16,
    live: bool,
}

#[derive(Default)]
struct Blend {
    mode: u8,
    w: i32,
    of: i32,
    pelvis: [f32; 3],
    delta: Vec<M3>,
    shown: Vec<M3>,
    shown_pelvis: [f32; 3],
    was: u32,
    dropped: f32,
}

impl<'a> Fighter<'a> {
    /// In the stance at `frame`, at the place's origin facing `facing`.
    fn new(l: &'a List, character: u16, shape: &'a Shape<'a>, frame: u32, facing: u16) -> Self {
        let mut f = Fighter {
            l,
            shape,
            character,
            dist: 0.0,
            mv: l.alias(1),
            frame,
            pend: None,
            pend_end: None,
            by_end: 0,
            var: [0; 7],
            hit: false,
            done: false,
            ring: Vec::new(),
            root: [0.0; 2],
            facing,
            hips: [0.0; 3],
            before: [0.0; 3],
            anchor: [0.0; 2],
            rooted: 0,
            bones: Vec::new(),
            spheres: [[0.0; 4]; 8],
            hurt: [[0; 3]; 14],
            attack: [[0; 6]; 2],
            mist: Vec::new(),
            mist_segs: Vec::new(),
            live: 0,
            counter: false,
            react: None,
            code: 0,
            gives: None,
            gives_var: Vec::new(),
            nog: 0,
            evade: 0,
            opp_evade: 0,
            strong: false,
            opp_strong: false,
            screen: false,
            ticks: 1,
            level: 0,
            came: 0,
            throw_dmg: (0, 0),
            thrown: false,
            pushed: false,
            no_push: false,
            rec: 0,
            to: 0,
            off: 0,
            turn20: 0.0,
            pushback: Vec::new(),
            push_rec: None,
            early: None,
            push_values: 0,
            dmg: 0,
            sides: (0, 0, 0),
            push_dir: 0,
            pushed_to: 0,
            homing: 0,
            vel: [0; 2],
            struck: false,
            struck_now: false,
            opt: 0,
            blend: Blend::default(),
            other: (None, 1, 1),
            yaw: facing,
            juggle: 0,
            turn: 0,
            turned: 0,
            turn_left: 0,
            turn_step: 0,
            seen: 0,
            opp_hips: [0.0; 3],
            look: Look::default(),
            opp_head: [0.0; 3],
            mark: [0; 2],
            floor: None,
            ik: crate::ik::State::default(),
            opp_drop: 0.0,
            guard: 0,
            pad: false,
            state: None,
            stance: 0,
            y: 0.0,
            air: false,
            float: false,
            vy: 0.0,
            fall: 0.0,
            float_y: 0.0,
            launched: (0.0, 0.0),
            timed: 0,
            time: (0, 1),
            speed: 0x1000,
            clock: [frame as i32 * 0x1000, 0x1000, frame as i32 * 0x1000],
            dir: 1,
            new_motion: false,
            rise: 0.0,
            was_y: 0.0,
            swing: 0,
            struck_by: 0,
            stun: 0,
            recover: 0,
            side: 0,
            opp_side: 0,
            opp_state: 0,
            opp_act: [0; 3],
            opp_class: 0,
            opp_level: 0,
            opp_id: 0,
            no_parry: false,
            att: None,
            reversal: 0,
            opp_16a: 0,
            opp_char: 0,
            opp_kind: 0,
            blocked: false,
            shortcut: 0,
            counter_rec: false,
            start: 0,
            hold: 0,
            track0: [0.0; 2],
            local: [0.0; 2],
            reroot: false,
            breaks: [false; 3],
            latch: false,
            mats: Vec::new(),
            walls: &[],
            wall_last: Vec::new(),
            contact: [0; 6],
            wall: 0,
            wall_off: [0.0; 2],
            with_pair: (true, false),
            switched: false,
            down: false,
            pair: 0,
            view: 0,
            motion: None,
            opp_place: ([0.0; 2], [0.0; 2], 0, 0, 0, [0; 2]),
            drift: (0, [0.0; 2]),
        };
        f.pose();
        f.blend = Blend { was: f.mv, ..std::mem::take(&mut f.blend) };
        f
    }

    fn len(&self, m: u32) -> u32 {
        (self.shape.motion)(m).map_or(0, crate::motion::frames) as u32
    }

    /// Tracks 0..6 of move `m`'s motion at sample `k`.
    fn sample(&self, m: u32, k: u32) -> [i16; crate::motion::CHANNELS] {
        (self.shape.motion)(m).map_or([0; crate::motion::CHANNELS], |b| crate::motion::sample(b, k as usize))
    }

    /// Move `m`'s motion at the float frame `x` as a fight samples it (0x1847D0 / 0x184D30): under 1e-5 past sample
    /// k sample k, else k and k + 1 mixed: tracks 0, 1 and 6 (the places) by their share, the turns slerped.
    fn sample_at(&self, m: u32, x: f32) -> ([f32; 9], [[[f32; 3]; 3]; 23]) {
        let (k, w) = (x.trunc().max(0.0) as u32, x - x.trunc());
        let a = self.sample(m, k);
        let v = |f: &[i16; crate::motion::CHANNELS], c: usize| f.get(c).copied().map_or(0.0, f32::from);
        let places = |b: &[i16; crate::motion::CHANNELS], w: f32| {
            [0, 1, 2, 3, 4, 5, 18, 19, 20].map(|c| v(&a, c) * (1.0 - w) + v(b, c) * w)
        };
        if w < 1e-5 {
            return (places(&a, 0.0), crate::export_motion::turns(&a));
        }
        let b = self.sample(m, k + 1);
        (places(&b, w), crate::export_motion::turns_between(&a, &b, w))
    }

    /// The float frame +0xA8 (0x1A2960: +0xAC / 4096, at most the motion's length).
    fn frame_f(&self) -> f32 {
        (self.clock[0] as f32 * (1.0 / 4096.0)).min(self.len(self.mv) as f32)
    }

    fn bone(&self, g: usize) -> [f32; 3] {
        self.bones.get(g).copied().unwrap_or(self.hips)
    }

    /// The move whose motion I play: effect 0x6E's, else my move (the record +0xC0 points at).
    fn motion_move(&self) -> u32 {
        self.motion.unwrap_or(self.mv)
    }

    /// The pose (0x1833D0): the motion at +0xA8 - 1 with the blend (0x253F30) on the pelvis and the bones' turns
    /// (0x183170), the hips +0xE00 and +0x14 (the root plus track 0).
    fn pose(&mut self) {
        let (fr, turns) = self.sample_at(self.motion_move(), self.frame_f() - 1.0);
        let s = self.shape.scale / 100.0;
        let t1 = [fr[3], fr[4], fr[5]].map(|v| v * s);
        self.local = [fr[0] + fr[3], fr[2] + fr[5]];
        // (re-rooted on the hips when the turn modes turned me: 0x183514 with +0x198): the drawn move at the frame before
        // (+0xA8 less +0xCC / 4096 less 1, at least 0: played backward, the frame after), its tracks 0 + 1 and the blend's
        // pelvis offset as far as it is shown, by the facing
        if std::mem::take(&mut self.reroot) {
            let (was, _) =
                self.sample_at(self.motion_move(), (self.frame_f() - self.speed as f32 / 4096.0 - 1.0).max(0.0));
            let b = &self.blend;
            let w = if b.mode != 0 && b.of > 0 { b.w as f32 / b.of as f32 } else { 0.0 };
            let t = [(was[0] + was[3]) * s + b.pelvis[0] * w, (was[2] + was[5]) * s + b.pelvis[2] * w];
            let t = crate::fight::turn(t, self.facing);
            self.root = [self.hips[0] - t[0], self.hips[2] - t[1]];
        }
        // (0x1834E8) +0x20: +0x7E and track 2's yaw (0x1844D8)
        self.turn20 = wrap_pi(
            f32::from(self.yaw as i16) * std::f32::consts::TAU / 65536.0
                + self.track2_yaw(self.motion_move(), self.frame.saturating_sub(1)),
        );
        self.blend_step();
        self.blend.dropped = 0.0;
        let flags = self.l.mv(self.mv, 10).unwrap_or(0);
        let b = &mut self.blend;
        let on = b.mode != 0 && b.of > 0;
        // +0xE88: the share of the difference still shown (1 while a blend has no frames)
        let w = if on { b.w as f32 / b.of as f32 } else { 1.0 };
        if on && flags & 0x800_0000 != 0 {
            b.pelvis[1] = 0.0;
        } else if on && self.opt & 0x2_0000 != 0 {
            b.pelvis = [0.0; 3];
        }
        let mut pelvis = t1;
        if on {
            pelvis.iter_mut().zip(b.pelvis).for_each(|(p, o)| *p += o * w);
        }
        b.shown_pelvis = pelvis;
        let mut locals = crate::export_motion::locals_of(self.shape.skel, &turns, fr[6], flags & 0x8000_0000 != 0);
        if b.mode != 0 {
            for (l, d) in locals.iter_mut().zip(&b.delta).skip(1) {
                *l = crate::fight::blend_turn(*l, *d, w);
            }
        }
        // (0x183840) the root's matrix: the root, track 0 turned by the facing, the body by its turn +0x7E; its place
        // the root plus the pelvis and track 0 turned, summed in the PS2's order on its FPU (+0x14: the root and track 0)
        self.track0 = [fr[0], fr[2]].map(|v| v * s);
        let (p, t) = (crate::fight::ps2::add, self.track0);
        let (m, d) = (crate::fight::ps2::mul, crate::fight::ps2::sub);
        use crate::fight::ps2::{angle, cos, sin};
        let [ay, af] = [self.yaw, self.facing].map(angle);
        let ([cy, sy], [cf, sf]) = ([cos(ay), sin(ay)], [cos(af), sin(af)]);
        // (the game's z is ours negated)
        let (place, y, up) = if self.rooted != 0 {
            (self.root, self.y, if self.rooted == 1 { 0.0 } else { pelvis[1] })
        } else {
            let place = [
                p(self.root[0], p(p(p(m(pelvis[0], cy), m(t[0], cf)), m(-pelvis[2], sy)), m(-t[1], sf))),
                p(self.root[1], d(d(p(m(pelvis[0], sy), m(t[0], sf)), m(-pelvis[2], cy)), m(-t[1], cf))),
            ];
            (place, fr[1] * s + self.y, pelvis[1])
        };
        self.anchor = if self.rooted != 0 {
            self.root
        } else {
            [p(self.root[0], p(m(t[0], cf), m(-t[1], sf))), p(self.root[1], d(m(t[0], sf), m(-t[1], cf)))]
        };
        let mut bones = game_bones(self.shape.skel, &locals, [0.0, up, 0.0], base(place, y, self.yaw));
        b.shown = locals;
        self.look_body(&mut bones, flags);
        self.wall_off = self.hold_off(&bones);
        if let Some(floor) = self.floor {
            let f = self.ik_input(floor, &bones);
            self.ik.run(&mut bones, &f);
        }
        self.bones = bones.world.iter().take(22).map(|m| [m[3][0], m[3][1], m[3][2]]).collect();
        self.hips = self.bone(0);
        self.mats = bones.world;
    }

    /// The look-at (0x18B5E8, in the pose before the walls; game modes 4-6, 8, 9, 0xE-0x10, 0x12-0x14, 0x18). The head
    /// looks while my move turns to the opponent (+0x28 bit 29, after its active frames and within 17 frames of +0x1C):
    /// at the opponent's game bone 3 turned 10 degrees up about my head's point (15 for characters 5, 7, 16), else ahead.
    /// The body (game bone 0) eases toward that point as seen from the pelvis (b13), relative to the pelvis' own turn
    /// (its y row, within 90 degrees of +0x7E), at 1/16 a frame while it looks too (b1's x row up within 45 degrees,
    /// within 7 frames of +0x1C), else back to +0x7E at 1/2; within +-30 degrees (0x1D44EE0); the side kept over +-160
    /// degrees; the legs keep the feet (`ik::turn_body`). Then the neck (game bone 3, under b2) and the head (4, under 3)
    /// turn toward their points by a yaw and pitch each (+-40 degrees, -32.5 to 15), eased 1/8 (twice that while game
    /// bone 2's own step runs against it), the pitch held within 5 degrees while the head looks, and blended in by the
    /// weight / 6 (0x18B260 / 0x18B320). Christie's ginga sways her pelvis 300 mm sideways: up to 22 degrees.
    /// shortcut: 0x1A9130 (a frozen frame keeps the turns), health +0x6BC > 0, gp-0x4FC8 and Tekken Force's lying
    /// opponent (hips + 400, 0x25CB18) are left out; upgrade with knock-outs.
    fn look_body(&mut self, bones: &mut crate::ik::Bones, flags: u32) {
        use crate::ik::{UNIT, apply, axis_turn, cross, dot, normalize, slerp_turn, sub3};
        use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};
        // (0x252430: fmod, then into -pi..pi)
        let wrap = |a: f32| {
            let w = a % TAU;
            if w > PI {
                w - TAU
            } else if w < -PI {
                w + TAU
            } else {
                w
            }
        };
        let w = |b: &crate::ik::Bones, k: usize| b.world.get(k).copied().unwrap_or(UNIT);
        let skel = self.shape.skel;
        let me = f32::from(self.yaw as i16) * TAU / 65536.0;
        // (+0x1C: the motion's frames, which the loader writes over the file's byte)
        let end = self.len(self.mv);
        let l = &mut self.look;
        // (0x18B7A0) game bone 2's own turn and its step
        let y2 = w(bones, 2)[1];
        let own = [wrap(y2[0].atan2(y2[2]) - f32::from(self.yaw as i16)), (-y2[1]).clamp(-1.0, 1.0).asin()];
        l.step = [wrap(own[0] - l.own[0]), wrap(own[1] - l.own[1])];
        l.own = own;
        let act = self.l.mv(self.mv, 12).unwrap_or(0);
        let (first, last) = (act & 0xFF, act >> 8 & 0xFF);
        let f = self.frame;
        let looks = |late: i32| flags & 0x2000_0000 != 0 && (first == 0 || f >= last && f as i32 >= end as i32 - late);
        let head = looks(17);
        let at = looks(7) && w(bones, 1)[0][1] >= FRAC_1_SQRT_2;
        // (0x18B734) my head's point: game bone 3 moved along b2's x by the head's length and helper 100's z, on b2 as
        // the frame before left it (the records' world matrices are refreshed only after, 0x182A28)
        let t3 = bones.local.get(3).map_or([0.0; 4], |m| m[3]);
        let ext = skel.get(3).map_or(0.0, |b| b.t[0]) + skel.get(99).map_or(0.0, |b| b.t[2]);
        let h = apply(&self.mats.get(2).copied().unwrap_or_else(|| w(bones, 2)), [t3[0] + ext, t3[1], t3[2], 1.0]);
        let ahead = |m: crate::ik::M, v: [f32; 4]| apply(&[m[0], m[1], m[2], h], v);
        let points = if head {
            // (0x18BA5C) the opponent's b3 turned about my head's point, up about (it - head) x y (0x18B410: gp-0x5010)
            let o = self.opp_head;
            let d = sub3([o[0], o[1], o[2], 0.0], [h[0], h[1], h[2], 0.0]);
            let a = if matches!(self.character, 5 | 7 | 16) { 15f32 } else { 10.0 }.to_radians();
            let d = apply(&axis_turn(normalize(cross(d, [0.0, 1.0, 0.0, 1.0])), a), [d[0], d[1], d[2], 0.0]);
            let p = [h[0] + d[0], h[1] + d[1], h[2] + d[2], 1.0];
            l.weight = (l.weight + 1).min(6);
            [p, p]
        } else {
            // (0x18B9D0) 1000 mm along b3's y and b4's x from the head's point
            l.weight = (l.weight - 2).max(0);
            [ahead(w(bones, 3), [0.0, 1000.0, 0.0, 1.0]), ahead(w(bones, 4), [1000.0, 0.0, 0.0, 1.0])]
        };
        // the body: the pelvis' own turn, the target from the pelvis (2000 mm ahead along +0x7E when not looking)
        let pelvis = w(bones, 13);
        let mut own = wrap((-pelvis[1][0]).atan2(-pelvis[1][2]) - me);
        if own.abs() > FRAC_PI_2 {
            own = 0.0;
        }
        let (to, ease) = if at {
            let o = points[1];
            ((o[0] - pelvis[3][0]).atan2(o[2] - pelvis[3][2]) - me, 1.0 / 16.0)
        } else {
            (0.0, 0.5)
        };
        let mut a = wrap(wrap(to) - own);
        let side = |a: f32| match a {
            a if a < -2.7925268 => 4,
            a if a > 2.7925268 => 3,
            a if a > 0.0 => 1,
            _ => 2,
        };
        let s = side(a);
        if matches!((s, l.body.2), (3, 4) | (4, 3)) {
            a = wrap(l.body.0 - own);
        }
        let lim = 30f32.to_radians();
        a = a.max(-lim - own).min(lim - own);
        l.body.1 = wrap(a + own);
        let was = wrap(l.body.0 - own);
        l.body.0 = wrap(was + (a - was) * ease + own);
        if s < 3 || l.body.2 < 3 {
            l.body.2 = s;
        }
        let len = |g: usize| skel.get(g - 1).map_or(0.0, |b| b.t[0]);
        crate::ik::turn_body(bones, l.body.0, len(15), len(16));
        // the neck and the head (0x18C0CC, 0x18C5FC), each in its parent's frame from the head's point
        let (aim, pitch_lim, dead) =
            (40f32.to_radians(), ((-32.5f32).to_radians(), 15f32.to_radians()), 5f32.to_radians());
        // (0x18C338) eased by 1/8, by 2/8 while b2's own step runs against the change and is the larger
        let eased = |new: f32, old: f32, step: f32| {
            let d = new - old;
            old + d * if step * d < 0.0 && d.abs() * 0.125 < step.abs() { 0.25 } else { 0.125 }
        };
        for (k, (g, p)) in [3, 4].into_iter().zip(points).enumerate() {
            let m = w(bones, g - 1);
            let d = sub3(p, h);
            let v = [dot(d, m[0]), dot(d, m[1]), dot(d, m[2])];
            let (old_yaw, old_pitch, old_side) = l.head.get(k).copied().unwrap_or_default();
            let mut yaw = v[2].atan2(v[1]);
            let pitch = (-v[0]).atan2((v[2] * v[2] + v[1] * v[1]).sqrt());
            let s = side(yaw);
            let turn = if l.weight <= 0 {
                (yaw, pitch)
            } else {
                if at && l.body.1 * yaw < 0.0 {
                    yaw += l.body.1 - l.body.0;
                }
                let (mut yaw, mut pitch) =
                    if matches!((s, old_side), (3, 4) | (4, 3)) { (old_yaw, old_pitch) } else { (yaw, pitch) };
                if s >= 3 {
                    pitch = 0.0;
                    if s == old_side {
                        yaw = if s == 3 { aim } else { -aim };
                    }
                }
                let yaw = eased(yaw.clamp(-aim, aim), old_yaw, l.step[0]);
                if !(head && ((yaw - old_yaw).abs() > dead || (pitch - old_pitch).abs() < dead)) {
                    pitch = eased(pitch.clamp(pitch_lim.0, pitch_lim.1), old_pitch, l.step[1]);
                } else {
                    pitch = old_pitch;
                }
                // (0x18B260 / 0x18B320) the bone's local turn toward rows (cp, sp cy, sp sy), (-sp, cp cy, cp sy),
                // (0, -sy, cy) by weight / 6; the head's rows in the order 1, 2, 0
                let ((sy, cy), (sp, cp)) = (yaw.sin_cos(), pitch.sin_cos());
                let r = [[cp, sp * cy, sp * sy, 0.0], [-sp, cp * cy, cp * sy, 0.0], [0.0, -sy, cy, 0.0], [0.0; 4]];
                let r = if g == 3 { r } else { [r[1], r[2], r[0], r[3]] };
                if let Some(b) = bones.local.get_mut(g) {
                    *b = slerp_turn(b, &r, l.weight as f32 / 6.0);
                }
                for b in 0..bones.world.len() {
                    bones.update(b);
                }
                (yaw, pitch)
            };
            if let Some(o) = l.head.get_mut(k) {
                *o = (turn.0, turn.1, if s < 3 || old_side < 3 { s } else { old_side });
            }
        }
    }

    /// The body held off the walls (0x1B8A10 in the pose, before the floor): the six points (`fight::WALL_POINTS`) of
    /// `bones` one by one against the walls (`fight::wall_point`), each one's correction moving all six, until none moves
    /// (100 passes at most); the contact bits by point, the wall, the places kept for the next frame and what the hips'
    /// point moved (x, z: 0x1B8F00 moves the root and the hips by it after the poses; the push-out sees the body moved with them). The heading is the body's turn while my move
    /// deals damage (+0x152, not a throw's partner: +0x14C), else the pushback's direction +0x2B4.
    /// shortcut: +0x170 = 10 (which also takes the pushback's direction) is left out; upgrade with throws at walls.
    // (k < 6: the six points' arrays)
    #[allow(clippy::indexing_slicing)]
    fn hold_off(&mut self, bones: &crate::ik::Bones) -> [f32; 2] {
        use crate::fight::{WALL_POINTS, WALL_RADII, wall_point};
        self.contact = [0; 6];
        if self.walls.is_empty() {
            return [0.0; 2];
        }
        let at = |g: usize| bones.world.get(g).map_or([0.0; 3], |m| [m[3][0], m[3][1], m[3][2]]);
        let start = WALL_POINTS.map(at);
        // (the first pose: no path to test yet)
        let Ok(last) = <[[f32; 3]; 6]>::try_from(self.wall_last.as_slice()) else {
            self.wall_last = start.to_vec();
            return [0.0; 2];
        };
        let damage = self.l.hit_record(self.mv, |c, p| self.test(c, p)).is_some_and(|h| h.0 & 0x3FFF != 0);
        let heading = if damage && !self.thrown { self.yaw } else { self.pushed_to };
        let (mut p, mut first) = (start, true);
        for _ in 0..100 {
            let mut moved = false;
            for k in 0..6 {
                let Some(h) = wall_point(self.walls, p[k], last[k], WALL_RADII[k], start[0], self.yaw, heading) else {
                    continue;
                };
                moved = true;
                self.contact[k] |= h.bits;
                if let Some(w) = h.wall.filter(|_| first) {
                    (self.wall, first) = (w, false);
                }
                let d = [h.point[0] - p[k][0], h.point[2] - p[k][2]];
                p.iter_mut().for_each(|q| (q[0], q[2]) = (q[0] + d[0], q[2] + d[1]));
            }
            if !moved {
                break;
            }
        }
        self.wall_last = p.to_vec();
        [p[0][0] - start[0][0], p[0][2] - start[0][2]]
    }

    /// What 0x187808 reads of me (`bones` the motion's, before it).
    fn ik_input(&self, floor: &'a crate::ik::Floor, bones: &crate::ik::Bones) -> crate::ik::Fighter<'a> {
        let w = |k: usize| self.l.mv(self.mv, k).unwrap_or(0);
        let (act, vol) = (w(12), w(11));
        let (first, last) = ((act & 0xFF) as u8, (act >> 8 & 0xFF) as u8);
        let starting = self.frame < 2 && first != 0;
        // (0x254918 / 0x254A28: the pose at the last active frame - 1, for the aim)
        let aim_pose = starting.then(|| {
            let fr = self.sample(self.mv, u32::from(last).saturating_sub(1));
            let s = self.shape.scale / 100.0;
            let pelvis = [fr[3], fr[4], fr[5]].map(|v| f32::from(v) * s);
            let locals = crate::export_motion::locals(self.shape.skel, &fr, w(10) & 0x8000_0000 != 0);
            let mut at = bones.base;
            (at[3][0], at[3][2]) = (self.anchor[0], self.anchor[1]);
            game_bones(self.shape.skel, &locals, pelvis, at).world
        });
        let len = |g: usize| self.shape.skel.get(g - 1).map_or(0.0, |b| b.t[0]);
        crate::ik::Fighter {
            floor,
            hips: bones.world.first().map_or([0.0; 3], |m| [m[3][0], m[3][1], m[3][2]]),
            anchor: self.anchor,
            first,
            last,
            level: w(2) & 0xFFFF,
            class: self.opt & 0x3C00,
            air: w(10) & 0x800_0000 != 0,
            volumes: [(vol & 0xFF) as u8, (vol >> 16 & 0xFF) as u8],
            frame: self.frame as f32,
            starting,
            counter: self.counter,
            opp_drop: self.opp_drop,
            aim_pose,
            lengths: [len(15), len(16), len(7), len(8)],
        }
    }

    /// The blend's step in the pose (0x253F30): end the running one (mode 1 when its weight is out or I am hit, 2 / 3
    /// when it is in or the move may not blend), start one (0x254140 at a switch, 0x254218 toward the pending entry,
    /// 0x254330 near the motion's end) and take its differences (0x254390), else move the weight a frame (0x254840).
    /// shortcut: +0x178 = 3, +0x25F, +0x257 and +0x15A (throws) are left out; upgrade with the throws.
    fn blend_step(&mut self) {
        let w = |m: u32, k: usize| self.l.mv(m, k).unwrap_or(0);
        let (flags, act) = (w(self.mv, 10), w(self.mv, 12));
        let (first, last, f) = ((act & 0xFF) as i32, (act >> 8 & 0xFF) as i32, self.frame as i32);
        let len = self.len(self.mv) as i32;
        // a1: no blend out of a switch; s1: no blend toward the next move
        let a1 = flags & 1 != 0 || self.struck || self.struck_now;
        let s1 = flags & 2 != 0
            || self.opt & 0x4000 != 0
            || first != 0 && f <= last
            || self.counter && self.struck
            || self.struck_now;
        let new_motion = self.new_motion;
        let b = &mut self.blend;
        match b.mode {
            1 if b.w <= 0 || a1 => b.mode = 0,
            // (0x25408C: toward the end's move, a new motion this frame ends it too)
            3 if new_motion => b.mode = 0,
            2 | 3 if b.w >= b.of || s1 => b.mode = 0,
            _ => {}
        }
        // 0x254140: N = the frames to the first active one (at most 16), or 4; at most the frames left
        let mut set = None;
        if !a1 && b.was != self.mv {
            let left = (len - f).max(0);
            let n = match (left, first) {
                (0, _) => 0,
                (_, 0) => 4,
                _ if f < first - 1 => (first - f - 1).min(16),
                _ => 0,
            };
            set = Some((1, n.min(left))).filter(|s| s.1 >= 2);
        }
        if set.is_none() && b.mode != 1 && !s1 && b.mode != 2 {
            if let Some((to, opt, pf)) = self.pend.filter(|p| f < p.2 as i32) {
                // 0x254218: over the frames to the pending one, none while my attack is live or when the next move
                // starts inside its own
                let pf = pf as i32;
                let (dfirst, dlast) = ((w(to, 12) & 0xFF) as i32, (w(to, 12) >> 8 & 0xFF) as i32);
                let st = start_frame(opt, pf) + 1;
                let n = if last >= f || dfirst != 0 && dfirst <= st && st <= dlast { 0 } else { pf - f + 1 };
                set = Some((2, n));
            } else if let (Some(_), _, n) = self.other {
                // 0x2542E8: toward the move of effect 0x70 over +0x17B frames
                set = Some((4, i32::from(n)));
            } else if b.mode == 0 && self.pend.is_none() && len - f < 16 && len - f + 1 >= 2 {
                // 0x254330: over the frames left
                set = Some((3, len - f + 1));
            }
        }
        match set {
            Some((mode, n)) => self.blend_from(mode, n),
            None => {
                let b = &mut self.blend;
                match b.mode {
                    0 => (b.w, b.of) = (0, 0),
                    1 => b.w = if b.w > 0 { b.w - 4096 } else { b.w.max(0) },
                    2 | 3 => b.w = if b.w < b.of { b.w + 4096 } else { b.of },
                    _ => {}
                }
            }
        }
        self.blend.was = self.mv;
    }

    /// 0x254390: blend `mode` over `n` frames — 1 from the last pose to this move (the difference shown less a frame
    /// at once), 2 / 3 from this move at the pending frame (the motion's end) to the next move's start (weight from 0).
    fn blend_from(&mut self, mode: u8, n: i32) {
        let s = self.shape.scale / 100.0;
        let (mv, motion) = (self.mv, self.motion_move());
        let at = |m: u32, k: i32| {
            let fr = self.sample(if m == mv { motion } else { m }, k.max(0) as u32);
            let keep = self.l.mv(m, 10).unwrap_or(0) & 0x8000_0000 != 0;
            (crate::export_motion::locals(self.shape.skel, &fr, keep), [fr[3], fr[4], fr[5]].map(|v| f32::from(v) * s))
        };
        let (old, new, w) = match (mode, self.pend) {
            (1, _) => {
                let new = at(self.mv, self.frame as i32 - 1);
                let b = &self.blend;
                let old = (b.shown.clone(), b.shown_pelvis);
                // the pelvis from the shown one in the frame of the shown root's turn
                let r = old.0.first().copied().unwrap_or_default();
                let p = crate::fight::root_turned(r, new.1);
                let mut pelvis = old.1;
                pelvis.iter_mut().zip(p).for_each(|(o, p)| *o -= p);
                // (out of a move of +0x28 bit 27 the root's height went to 0 at the switch: the hips ease down from it,
                // Christie's 1014 -> 1015 as PCSX2)
                pelvis[1] += self.blend.dropped;
                self.blend.pelvis = pelvis;
                (old, new, (n << 12) - 4096)
            }
            (2, Some((to, opt, pf))) => (at(self.mv, pf as i32), at(to, start_frame(opt, pf as i32)), 0),
            // (0x254498) from my frame at effect 0x70 + the blend's frames - 1 to that move's +0x17A - 1
            (4, _) => {
                let (Some((to, at_f)), to_f, _) = self.other else { return };
                (at(self.mv, (at_f as i32) + n - 1), at(to, i32::from(to_f) - 1), 0)
            }
            _ => {
                let end = self.l.dest(self.l.mv(self.mv, 4).unwrap_or(0x8001) & 0xFFFF);
                (at(self.mv, self.len(self.mv) as i32), at(end, 0), 0)
            }
        };
        let sub = |a: &M3, b: &M3| -> M3 {
            let mut r = *a;
            r.iter_mut().flatten().zip(b.iter().flatten()).for_each(|(r, b)| *r -= b);
            r
        };
        let b = &mut self.blend;
        if mode == 1 {
            b.delta = old.0.iter().zip(&new.0).map(|(o, n)| sub(o, n)).collect();
        } else {
            let p = crate::fight::root_turned(old.0.first().copied().unwrap_or_default(), new.1);
            b.pelvis = p;
            b.pelvis.iter_mut().zip(old.1).for_each(|(p, o)| *p -= o);
            b.delta = new.0.iter().zip(&old.0).map(|(n, o)| sub(n, o)).collect();
        }
        (b.mode, b.w, b.of) = (if mode == 4 { 2 } else { mode }, w, n << 12);
    }

    /// The move's attack volumes (+0x17D, 0x1A42A0: none without active frames +0x30, two with a second end bone
    /// +0x2E): (end bone, start bone or 0 = the end's place the frame before) from +0x2C.
    fn volumes(&self) -> Vec<(u8, u8)> {
        let [e0, s0, e1, s1] = self.l.mv(self.mv, 11).unwrap_or(0).to_le_bytes();
        match self.l.mv(self.mv, 12).unwrap_or(0) & 0xFF {
            0 => Vec::new(),
            _ if e1 != 0 => vec![(e0, s0), (e1, s1)],
            _ if e0 != 0 => vec![(e0, s0)],
            _ => Vec::new(),
        }
    }

    /// A bone's place as the volumes keep it (integers, toward zero); bones 3, 4, 8, 12, 16, 20 moved by their limb's
    /// attack aim (0x1B4488 -> 0x1866B0: +0x50's whole mm, x / z less it when its y > 0, else plus).
    /// `last`: the point read before (bone 0 first): 0x6F and 0x72 on leave the pointer where it was.
    fn point(&self, b: u8, last: [i32; 3]) -> [i32; 3] {
        let place = |p: [f32; 3]| p.map(|v| v as i32);
        match b {
            // (game bones past the posed ones: helper points by their parent, e.g. Marduk's 801 ends on 0x6E by the head)
            _ if b < 0x6F => {
                let mut p = self.at(u16::from(b)).unwrap_or(self.hips);
                let limb = [(3, 4), (4, 5), (8, 2), (12, 3), (16, 0), (20, 1)].into_iter().find(|l| l.0 == b);
                if let Some(a) = limb.and_then(|l| self.ik.limb_aim(l.1)) {
                    let s = if a[1] > 0.0 { -1.0 } else { 1.0 };
                    p[0] += s * (a[0] as i32 as f32);
                    p[2] += s * (a[2] as i32 as f32);
                }
                place(p)
            }
            // (0x1B47B0 with +0x40 = 4: +0x610 / +0x620 are Yoshimitsu's sword, (100, 0, 720) / (100, 0, 400) in game
            // bone 12's frame, tables 0x30C0B0 / 0x30C0C0; nobody else writes them)
            0x70 | 0x71 => self.mats.get(12).filter(|_| self.character == 4).map_or([0; 3], |m| {
                let p = crate::ik::apply(m, [100.0, 0.0, if b == 0x70 { 720.0 } else { 400.0 }, 1.0]);
                place([p[0], p[1], p[2]])
            }),
            _ => last,
        }
    }

    /// 0x1B45B8 (before the update): a one-bone volume starts where its bone was.
    fn start_points(&mut self) {
        let mut last = self.point(0, [0; 3]);
        for (k, (e, s)) in self.volumes().into_iter().enumerate() {
            if s == 0 {
                last = self.point(e, last);
                if let Some(a) = self.attack.get_mut(k) {
                    a[..3].copy_from_slice(&last);
                }
            }
        }
    }

    /// 0x1B47B0 (after the pose): the volumes' ends (and two-bone starts), the hurt spheres, the push-out spheres.
    fn end_points(&mut self) {
        let mut last = self.point(0, [0; 3]);
        for (k, (e, s)) in self.volumes().into_iter().enumerate() {
            let end = self.point(e, last);
            last = if s != 0 { self.point(s, end) } else { end };
            if let Some(a) = self.attack.get_mut(k) {
                a[3..].copy_from_slice(&end);
                if s != 0 {
                    a[..3].copy_from_slice(&last);
                }
            }
        }
        self.hurt = HURT_BONES.map(|g| {
            let p = self.bone(g).map(|v| v as i32);
            [
                p[0],
                p[1] + if g == 3 {
                    120
                } else if g == 0 {
                    60
                } else {
                    0
                },
                p[2],
            ]
        });
        let mut spheres = [[0.0; 4]; 8];
        for ((s, g), r) in spheres.iter_mut().zip(PUSH_BONES).zip(self.radii()) {
            let p = self.bone(g);
            *s = [p[0], p[1], p[2], r];
        }
        self.spheres = spheres;
    }

    /// The push-out radii by the move's +0x32 (0x1AE870; body type 0), then (0x1AEC74) a move with active frames leaves out
    /// the arms' spheres (1, 2), else I leave out the feet's (6, 7) while hit (+0x173) or in my counter window (+0x261)
    /// with the hips not falling (+0x644), and the knees' and feet's (4-7) in a move of +0x28 bit 4.
    fn radii(&self) -> [f32; 8] {
        let mut r = self.move_radii();
        let a = self.l.mv(self.mv, 12).unwrap_or(0);
        let out: &[usize] = if a & 0xFF != 0 {
            &[1, 2]
        } else if self.struck || self.counter && self.rise >= 0.0 {
            &[6, 7]
        } else if self.l.mv(self.mv, 10).unwrap_or(0) & 0x10 != 0 {
            &[4, 5, 6, 7]
        } else {
            &[]
        };
        for &k in out {
            if let Some(r) = r.get_mut(k) {
                *r = 0.0;
            }
        }
        r
    }

    fn move_radii(&self) -> [f32; 8] {
        let base = crate::fight::PUSH_RADII.get(crate::fight::body(self.character)).copied().unwrap_or_default();
        let a = self.l.mv(self.mv, 12).unwrap_or(0);
        let w = a >> 16;
        let some = |f: &dyn Fn(usize, f32) -> f32| {
            let mut r = base;
            r.iter_mut().enumerate().for_each(|(k, r)| *r = f(k, *r));
            r
        };
        match w & 0xF {
            0 => {
                let (first, last, f) = ((a & 0xFF) as i32, (a >> 8 & 0xFF) as i32, self.frame as i32);
                // bit 12: the spheres of bits 4-11 are left out only from 8 frames before the active ones to the last
                let gate = w & 0x1000 == 0 || first == 0 || first - 8 < f && f < last;
                some(&|k, r| if gate && w >> (k + 4) & 1 != 0 { 0.0 } else { r })
            }
            1 => some(&|k, r| if k == 0 || k == 3 { r } else { 1.0 }),
            2 => [1.0; 8],
            3 => base.map(|r| r * 0.5),
            4 => [0.0; 8],
            5 | 6 => some(&|k, r| if k == 0 || k == 3 { r * 0.5 } else { 1.0 }),
            7 => some(&|k, r| match k {
                0 => r + 60.0,
                4.. => 1.0,
                _ => r,
            }),
            8 => base.map(|r| r + 100.0),
            9 => some(&|k, r| if k == 0 { r + 60.0 } else { 0.0 }),
            _ => base,
        }
    }

    /// The update 0x1AF3E0 as far as the rows need it: the hit flag cleared, the live volumes (+0x26B) and the
    /// counter window (+0x261) of this frame, homing, the move's own movement and the pushback, then the hips' copy and
    /// the pose.
    /// shortcut: the velocity +0xFC (effects 0x82 / 0x83) is left out.
    fn update(&mut self, opp: [f32; 3]) {
        self.nog = self.nog.saturating_sub(1);
        // 0x1A5660 at the update's start: where the opponent is from the hips the frame began with
        let off = self.look(opp);
        let from = self.l.mv(self.mv, 7).unwrap_or(0) >> 8 & 0xFF;
        self.down |= self.state() >> 11 & 0x1F == 14 && from != 0 && self.frame >= from;
        let to = self.to;
        let a = self.l.mv(self.mv, 12).unwrap_or(0);
        let w = self.l.mv(self.mv, 7).unwrap_or(0);
        let f = self.frame;
        (self.hit, self.blocked) = (false, false);
        self.live = if a & 0xFF != 0 && (a & 0xFF..=a >> 8 & 0xFF).contains(&f) { self.volumes().len() } else { 0 };
        // (0x1B0AD4) with +0x17F my state by the held direction +0x6CC: back 0x4072, down-back 0x5029 / 0x4832 by the
        // opponent's +0x170, down / down-forward 0x5822, else the move's +0x04 as a signed half (3: 0x1052 / 0x2821 by the
        // opponent's +0x170); a state of bit 8 does not guard unless played by a pad
        // shortcut: without +0x17F the moves of +0x28 bit 3 take 0x1052 / 0x3029 by the held direction: left out (the dummy's
        // STAND GUARD is `guard`)
        if self.stance != 0 {
            let held = self.ring.last().map_or(0, |i| i.held);
            let st = if self.stance == 3 {
                if matches!(self.opp_kind, 2 | 3) { 0x1052 } else { 0x2821 }
            } else if held & 0x10 != 0 {
                0x4072
            } else if held & 2 != 0 {
                if self.opp_kind == 1 { 0x5029 } else { 0x4832 }
            } else if held & 0xC != 0 {
                0x5822
            } else {
                let st = (self.l.mv(self.mv, 1).unwrap_or(0) as i16) as u32;
                if st & 0x100 != 0 && !self.pad { st & !0x18 } else { st }
            };
            self.state = Some(st);
        }
        // (0x1B0A18) the recovery counts down (0 on a hit), then the stun while the recovery is under 31
        if self.recover != 0 {
            self.recover = if self.struck_now { 0 } else { (self.recover - 1).max(0) };
        }
        if self.recover < 31 && self.stun != 0 {
            self.stun = (self.stun - 1).max(0);
        }
        // (0x1B095C: +0x261 is set after the turn, 0x1AFBD0, which reads the frame before's; always with +0x15A)
        let counter = self.juggle != 0 || (w >> 8 & 0xFF..=w >> 16 & 0xFF).contains(&f);
        let (start, end) = (w >> 8 & 0xFF, w >> 16 & 0xFF);
        let rad = |a: u16| f32::from(a as i16) * std::f32::consts::TAU / 65536.0;
        // homing (0x1AF450): from +0x1D, (the distance up to 3072, less 500) over the frames left to +0x1E, toward the
        // opponent; at +0x1E the root goes to the hips
        if self.homing == 1 && f >= start {
            let left = end.wrapping_sub(f) as i32;
            let s = ((self.dist.min(3072.0) as i32) - 500).checked_div(if left == 0 { 1 } else { left }).unwrap_or(0);
            let (sn, cs) = rad(self.to).sin_cos();
            (self.homing, self.vel, self.rooted) = (2, [(s as f32 * sn) as i32, (s as f32 * cs) as i32], 2);
        } else if self.homing == 2 {
            self.root = [self.root[0] + self.vel[0] as f32, self.root[1] + self.vel[1] as f32];
            if f >= end {
                (self.root, self.homing, self.vel) = ([self.hips[0], self.hips[2]], 0, [0; 2]);
            }
        }
        // the move's own movement +0x16 (1/256 mm a frame, negative forward) from +0x1D - 1 to +0x1E
        let speed = (self.l.mv(self.mv, 5).unwrap_or(0) >> 16) as i16;
        if speed != 0 && start != 0 && (start - 1..=end).contains(&f) {
            let (sn, cs) = rad(self.facing).sin_cos();
            let v = f32::from(speed) / 256.0;
            self.root = [self.root[0] - sn * v, self.root[1] - cs * v];
        }
        // a thrower's drift (0x1AF820: +0x2BC frames, root and hips)
        if self.drift.0 > 0 {
            let v = self.drift.1;
            self.drift.0 -= 1;
            self.root = [self.root[0] + v[0], self.root[1] + v[1]];
            self.hips = [self.hips[0] + v[0], self.hips[1], self.hips[2] + v[1]];
        }
        // +0x2BE frames of +0x2C0 on the body's turn (0x1AF8D0)
        if self.turn_left != 0 {
            self.turn_left -= 1;
            self.yaw = self.yaw.wrapping_add(self.turn_step as u16);
            // (a thrower's first throw move: the facing with it)
            if self.pair == 1 {
                self.facing = self.yaw;
            }
        }
        // the pushback along +0x2B2 (0x1AF9E0), root and hips
        // (0x1AFA30: while block 4's values run, 40 n + 10 more after n repeated side reactions)
        let side = if self.push_values > 0 && self.sides.0 > 0 { 40.0 * f32::from(self.sides.0) + 10.0 } else { 0.0 };
        self.push_values = self.push_values.saturating_sub(1);
        if let Some(v) = self.pushback.pop().map(|v| v + side).filter(|&v| v != 0.0) {
            let (s, c) = (f32::from(self.push_dir as i16) * std::f32::consts::TAU / 65536.0).sin_cos();
            self.root = [self.root[0] + v * s, self.root[1] + v * c];
            self.hips = [self.hips[0] + v * s, self.hips[1], self.hips[2] + v * c];
        }
        // airborne (0x1AFB20): a float rises by its speed, 6 less each frame, from +0x304; else the root by the speed
        // less the fall, 6 more each frame; on the ground (height 0) both end
        if self.air {
            if self.float {
                self.vy -= 6.0;
                self.float_y = (self.float_y + self.vy).max(0.0);
                self.y = self.float_y;
            } else {
                self.fall += 6.0;
                self.y -= self.fall - self.vy;
            }
            if self.y <= 0.0 {
                (self.y, self.air, self.float) = (0.0, false, false);
            }
        }
        self.turn_body(to, off);
        self.evade = self.evade.saturating_sub(1);
        self.counter = counter;
        // (0x1B0D5C) repeated side reactions end with my counter window or their frames
        self.sides.1 = if counter { 0 } else { (self.sides.1 - 1).max(0) };
        if self.sides.1 == 0 {
            self.sides.0 = 0;
        }
        self.before = self.hips;
        self.pose();
    }

    /// The body's turn by its mode +0x182 (0x1AFBD0; `to` = +0x7C, `off` = +0x82): 0 keeps it on the facing; 1 turns
    /// both to where the opponent was seen, 2-6 the body to the opponent (5, 6 away), 4 to it, each by the frames to the
    /// first active one at most some degrees a frame and a total, then 7: every 5 frames of the active ones a turn to
    /// where it was seen over the next ones (0x1B014C); 9 (the stance's class 0xF) a share of the way to where it was seen;
    /// 10-25 below; 12 / 13 (reactions) only the pivot.
    /// shortcut: the CPU's mode 9 and the pivot on bone +0x160 (0x1B06E4: effect 0x55, in
    /// none of the four fighters' lists) are left out; upgrade with the CPU and the other fighters.
    fn turn_body(&mut self, to: u16, off: i16) {
        let a = self.l.mv(self.mv, 12).unwrap_or(0);
        let (first, last, f) = ((a & 0xFF) as i32, (a >> 8 & 0xFF) as i32, self.frame as i32);
        // (+0x9A: the frame in this motion, 0x1B00A8 / 0x1B02C0)
        let k = self.clock[2] / 0x1000;
        let deg = |d: i32| (d * 0xFFFF / 360) as i16;
        let n = |k: i32| if k > 0 { k } else { 1 };
        // 0x1AEF88: what is left of the total `max` when this frame's `s` would pass it
        let (yaw, turned) = (self.yaw, self.turned);
        let left = |s: i16, max: i32| {
            let (t, a) = (i32::from(turned).abs(), i32::from(s).abs());
            (t + a > max).then(|| if s >= 0 { (max - t) as i16 } else { (t - max) as i16 })
        };
        let toward =
            |target: u16, k: i32, cap: i16| ((i32::from(target.wrapping_sub(yaw) as i16) / k) as i16).clamp(-cap, cap);
        match self.turn {
            0 | 26.. => self.yaw = self.facing,
            // (0x1B0374) beyond 1200 mm the facing turns toward where the opponent's hips were at my switch (+0xE0 / +0xE4;
            // the other way when that is more than 90 degrees off) by frame / the motion's length of the way, 8 degrees at
            // most, the body with it; re-rooted on the hips
            10 if self.dist >= 1200.0 => {
                let (dx, dz) = (self.mark[0] - self.hips[0] as i32, self.mark[1] - self.hips[2] as i32);
                let mut t = ((dx as f32).atan2(dz as f32) * 10430.378) as i32 as i16;
                let off = self.facing.wrapping_sub(t as u16) as i16;
                if (if off < 0 { -i32::from(off) - 1 } else { i32::from(off) }) >= 0x4000 {
                    t = t.wrapping_sub(i16::MIN);
                }
                let d = i32::from(t.wrapping_sub(self.facing as i16)) * f / n(self.len(self.mv) as i32);
                self.facing = self.facing.wrapping_add((d as i16).clamp(-0x5B0, 0x5B0) as u16);
                (self.yaw, self.reroot) = (self.facing, true);
            }
            10 => {}
            // (0x1B0534..) both a 40th, 30th, 20th, 10th, 5th of the way (19, 25: 50000 / (distance + 5000)) to the
            // opponent (14-19) or 10 degrees off it to the side the motion goes (20-25, 0x1AEFE0); re-rooted on the hips
            // unless the step took another motion this frame (+0x25F)
            14..=25 => {
                let m = self.turn - 14;
                let k = match m % 6 {
                    5 => 50000 / (self.dist as i32 + 5000),
                    i => [40, 30, 20, 10, 5].get(usize::from(i)).copied().unwrap_or(5),
                };
                let side = (self.local[0].atan2(self.local[1]) * 10430.378) as i32 as i16;
                let target = if m < 6 { to } else { to.wrapping_sub(if side > -1 { 0x71C } else { 0xF8E4 }) };
                self.facing =
                    self.facing.wrapping_add((i32::from(target.wrapping_sub(self.facing) as i16) / k.max(1)) as u16);
                self.yaw = self.facing;
                self.reroot |= !self.new_motion;
            }
            // (0x1B0478, sidesteps) the facing 25 degrees x frame / length off where the opponent was seen, to the side
            // the motion goes (+0x6C / +0x74), the body a fifth of the way to it; re-rooted on the hips
            // shortcut: character +0x42 = 7's 10 degrees the other way at side 2 is left out
            11 if f <= self.len(self.mv) as i32 => {
                let side = (self.local[0].atan2(self.local[1]) * 10430.378) as i32 as i16;
                let t = if side < 0 { -0x11C7 } else { 0x11C7 };
                self.facing = self.seen.wrapping_sub((t * f / n(self.len(self.mv) as i32)) as u16);
                self.yaw = self.yaw.wrapping_add((i32::from(self.facing.wrapping_sub(yaw) as i16) / 5) as u16);
                self.reroot = true;
            }
            1 => {
                let mut s = toward(self.seen, n(first + 1 - f), 0x1555);
                if let Some(l) = left(s, 0x7FFF) {
                    (s, self.turn) = (l, 7);
                }
                self.turned = self.turned.wrapping_add(s);
                self.yaw = self.yaw.wrapping_add(s as u16);
                self.facing = self.yaw;
                if f >= first {
                    self.turn = 7;
                }
            }
            // (0x1AFCA0) an attack (+0x17D) before its motion's frame 9 against an opponent with +0x2C6: the body turns
            // to it over the frames to the first active one, 14 degrees a frame at most (+0x2BE / +0x2C0), mode 13
            2 | 3 | 5 | 6 if self.opp_evade != 0 && !self.volumes().is_empty() && k < 9 => {
                let target = if matches!(self.turn, 5 | 6) { to.wrapping_add(0x8000) } else { to };
                self.turn_left = (first - f).max(1) as i16;
                self.turn_step = (target.wrapping_sub(yaw) as i16 / self.turn_left).clamp(-0x9F4, 0x9F4);
                self.turn = 13;
            }
            // (0x1B0034) mode 4 does not turn then
            4 if self.opp_evade != 0 && !self.volumes().is_empty() => {}
            2..=6 if self.turn != 4 || self.turn_left == 0 => {
                let target = if matches!(self.turn, 5 | 6) { to.wrapping_add(0x8000) } else { to };
                let (mut s, max) = if self.turn == 4 {
                    let d = if self.counter {
                        1
                    } else if k < 8 {
                        2
                    } else {
                        3
                    };
                    (toward(target, n(first + 1 - f), deg(d)), 0xE38)
                } else {
                    let d = if self.counter {
                        1
                    } else if k < 8 {
                        3
                    } else {
                        14
                    };
                    let cap = if matches!(self.turn, 3 | 6) { deg(d) >> 1 } else { deg(d) };
                    (toward(target, n(first + 1 - f), cap), 0x5555)
                };
                if let Some(l) = left(s, max) {
                    (s, self.turn) = (l, 7);
                }
                self.turned = self.turned.wrapping_add(s);
                self.yaw = self.yaw.wrapping_add(s as u16);
                if f >= first {
                    self.turn = 7;
                }
            }
            9 => {
                // (0x1B028C, a human's) k / 8 of the way to where the opponent was seen, k the motion's frame +0x9A up to
                // 8 (Christie's 122 -> 335 at 74: 1), at most 10 degrees
                let s = (i32::from(self.seen.wrapping_sub(yaw) as i16) * k.clamp(0, 8) / 8).clamp(-0x71C, 0x71C);
                self.yaw = self.yaw.wrapping_add(s as u16);
            }
            8 => {
                // (0x1B023C) toward +0x8A by frame / the counter window's end (+0x1E, else the motion's +0x1C), 5
                // degrees at most, until then
                let w = self.l.mv(self.mv, 7).unwrap_or(0);
                // shortcut: the file's +0x1C here, not the motion's frames the loader writes (the look-at's): with those
                // Steve's guard row 45 picks 437 for 128; upgrade with a guard reaction traced per frame
                let end = match (w >> 16 & 0xFF, w & 0xFF) {
                    (0, l) => l as i32,
                    (e, _) => e as i32,
                };
                if f <= end {
                    let s = (i32::from(self.seen.wrapping_sub(yaw) as i16) * f / end.max(1)).clamp(-0x38E, 0x38E);
                    self.yaw = self.yaw.wrapping_add(s as u16);
                }
            }
            7 => {
                // an attack's turn stops after its active frames (outside its counter window)
                let w = self.l.mv(self.mv, 7).unwrap_or(0);
                if first != 0 && w >> 8 & 0xFF != 0 && !self.counter && f >= last {
                    (self.turn_left, self.turn_step) = (0, 0);
                } else if f > first && (f - first) % 5 == 0 && off < 0x5556 {
                    let len = self.len(self.mv) as i32;
                    self.turn_left = if len - f < 6 { 5 } else { (len - f) as i16 };
                    if self.turn_left < 0 {
                        self.turn_left = 0;
                    } else {
                        self.turn_step = toward(self.seen, i32::from(self.turn_left.max(1)), 0x222);
                    }
                }
            }
            _ => {}
        }
    }

    /// The yaw of move `m`'s track 2 at frame `f` - 1 (0x1A0ED8: 0x184A98 turns X by channel 6, Y by 7, then about the
    /// result's z row by 8; 0x1844D8 atan2(-m02, m00)).
    /// shortcut: +0x4C (1-5, 7: 0) is always 0 here; upgrade with +0x4C
    fn track2_yaw(&self, m: u32, f: u32) -> f32 {
        let fr = self.sample(m, f.max(1) - 1);
        let r = crate::export_motion::rot_of(&fr[6..9]);
        (-r[2][0]).atan2(r[0][0])
    }

    /// Where the opponent at `opp` (its hips) is (0x1A5660, run by the update and the walk: +0x7C from my hips, +0x8A
    /// beyond 512 mm, +0x88); +0x82 back.
    fn look(&mut self, opp: [f32; 3]) -> i16 {
        self.to = angle(self.hips, opp);
        // (0x1A568C) +0x80 = +0x20 in [0, 2 pi) as whole units less +0x7C
        let t = if self.turn20 < 0.0 { self.turn20 + std::f32::consts::TAU } else { self.turn20 };
        self.off = ((t * 10430.378) as i32 as u16).wrapping_sub(self.to) as i16;
        let off = if self.off < 0 { -self.off - 1 } else { self.off };
        if self.dist > 512.0 {
            self.seen = if off < 0x4000 { self.to } else { self.to.wrapping_add(0x8000) };
        }
        self.side = self.quadrant();
        off
    }

    /// The posture +0xC8 (the move's +0x04: 2 standing, 4 down, 0x200 airborne).
    /// My state +0xC8: the move's +4 at the switch, or what an effect 0x53 set, with the update's down bit (0x1AF308).
    fn state(&self) -> u32 {
        self.state.unwrap_or_else(|| self.l.mv(self.mv, 1).unwrap_or(0)) | if self.down { 4 } else { 0 }
    }

    /// The levels my state guards (+0x156 = +0xC8 & 0x18 at a switch and each update: 0x1A2B30, 0x1B0BE8): none in my
    /// counter window, turned more than 90 degrees from the opponent (+0x82), or in a state of bit 8 unless played by a
    /// pad (the practice dummy's stance does not guard; its get-ups do).
    /// shortcut: the update's state from the held direction without +0x17F (0x1B0B8C: moves of +0x28 bit 3) is left out;
    /// the dummy's STAND GUARD is `guard`
    fn guards(&self) -> u16 {
        let st = self.state();
        let away = (self.yaw.wrapping_sub(self.to) as i16).unsigned_abs() > 0x4000;
        if self.counter || away || self.nog > 0 || st & 0x100 != 0 && !self.pad { 0 } else { (st & 0x18) as u16 }
    }

    fn body(&self) -> crate::fight::Body {
        crate::fight::Body { spheres: self.spheres, before: self.before, root: self.root, facing: self.facing }
    }

    /// Enter move `to` at `frame` by an entry of option word `opt` (0x1A2740): the root by [`crate::fight::switch_root`].
    fn enter(&mut self, to: u32, opt: u32, frame: u32) {
        let (old, old_motion) = (self.mv, self.motion_move());
        self.motion = None;
        // (0x1A4288) a switch clears the pending entry +0x334, the motion's end's too: one waiting for a later frame of
        // the old move does not fire in the new one
        self.pend = None;
        // (0x1A2AB8: a reversal's +0x288 instead of the hit record's; 0x1A2A40 clears +0x189)
        self.dmg = if self.reversal != 0 {
            u32::from(self.reversal)
        } else {
            self.l.hit_record(to, |c, p| self.test(c, p)).map_or(0, |h| if h.0 >> 14 == 1 { 0 } else { h.0 & 0x3FFF })
        };
        self.no_parry = false;
        // (0x1A3054 / 0x1A3074) class 0xC00 plays the move backward from its end, 0x1000 from my frame - 1
        let (frame, dir) = match opt & 0x3C00 {
            0xC00 => (self.len(to).max(1), -1),
            0x1000 => (self.frame.saturating_sub(1).max(1), -1),
            _ => (frame, 1),
        };
        if std::env::var_os("ENTER").is_some() {
            eprintln!(
                "enter {old}@{} -> {to}@{frame} opt {opt:#x} code {:#x} start {:#x}",
                self.frame, self.code, self.start
            );
        }
        let fr = self.sample(to, frame.saturating_sub(2));
        let tracks = [fr[0], fr[2], fr[3], fr[5]].map(|v| f32::from(v) * self.shape.scale / 100.0);
        // the re-root at the pose (+0x198, 0x183514) takes the hips less the blend's pelvis offset
        let b = &self.blend;
        let off = if b.mode != 0 && b.of > 0 { b.pelvis.map(|v| v * b.w as f32 / b.of as f32) } else { [0.0; 3] };
        let off = if opt & 0x1_0000 == 0 && matches!(opt & 0x3C00, 0x400 | 0xC00 | 0x1000) {
            crate::fight::turn([off[0], off[2]], self.facing)
        } else {
            [0.0; 2]
        };
        let hips = [self.hips[0] - off[0], self.hips[2] - off[1]];
        // (0x1A2CE8) option bit 15 (+0x331) turns me round; leaving a move of +0x28 bit 30 by its end (+0x199: 0x1A2260 /
        // 0x1A2330) the body turns back by its +0x12 and the facing with it, unless into class 0x1C00
        // (+0x20 turned with them: 0x1A2D18 / 0x1A2E0C)
        if opt & 0x8000 != 0 {
            (self.yaw, self.facing) = (self.yaw.wrapping_sub(0x8000), self.facing.wrapping_sub(0x8000));
            self.turn20 = wrap_pi(self.turn20 + std::f32::consts::PI);
        }
        let by_end = std::mem::take(&mut self.by_end);
        let back = matches!(by_end, 3 | 4) && self.l.mv(old, 10).unwrap_or(0) & 0x4000_0000 != 0;
        if back && opt & 0x3C00 != 0x1C00 {
            let t = (self.l.mv(old, 4).unwrap_or(0) >> 16) as u16;
            self.yaw = self.yaw.wrapping_sub(t);
            self.facing = self.yaw;
            self.turn20 = wrap_pi(self.turn20 - wrap_pi(f32::from(t as i16) * std::f32::consts::TAU / 65535.0));
        }
        // (0x1A2E88) where the opponent is, again (0x1A5660) from the body those turned: +0x8A behind me after a turn round
        self.look(self.opp_hips);
        // (0x1A3238 -> 0x1A0ED8) the body turns by the old motion's track 2 yaw at the old frame - 1 less the new one's at
        // frame - 2, unless class 0x240 / 0x2C0, +0x199 or the new move's +0x28 & 0x200
        if !matches!(opt & 0x3C0, 0x240 | 0x2C0) && !back && self.l.mv(to, 10).unwrap_or(0) & 0x200 == 0 {
            // (wrapped into 0..2 pi, 65535 a turn)
            let tau = std::f32::consts::TAU;
            let d = (self.track2_yaw(old_motion, self.frame) - self.track2_yaw(to, frame.saturating_sub(1)))
                .rem_euclid(tau);
            self.yaw = self.yaw.wrapping_add((d * 65535.0 / tau) as i32 as u16);
        }
        // the facing by the option's bits 6-9 (0x1A3308), before the root
        // shortcut: classes 0x1C0 / 0x200 (+0x78) and 0x280 (+0x290) are left out; upgrade with reversals and walls
        let off = self.yaw.wrapping_sub(self.to) as i16;
        let (flags, o_facing, o_pair) = (self.l.mv(to, 10).unwrap_or(0), self.opp_place.2, self.opp_place.3);
        let off = if off < 0 { -off - 1 } else { off };
        match opt & 0x3C0 {
            0x40 => self.facing = self.yaw,
            0x80 => (self.facing, self.yaw) = (self.to, self.to),
            0xC0 => self.facing = self.to,
            0x100 => self.facing = if off < 0x4FA4 { self.to } else { self.seen },
            0x140 => (self.facing, self.yaw) = (self.seen, self.seen),
            0x180 => self.facing = self.seen,
            // a throw's (0x1A3508): the first turns to the opponent by its side, or both to the opponent's facing with
            // +0x28 bit 7; a partner and a later one of bit 6 take the opponent's facing
            0x240 if self.pair == 0 => {
                let side = [0, 0xC000, 0x8000, 0x4000].get(usize::from(self.opp_side)).copied().unwrap_or(0);
                self.yaw = self.to.wrapping_add(side);
                self.facing = if flags & 0x80 != 0 { o_facing } else { self.yaw };
                self.yaw = self.facing;
            }
            0x240 if self.pair < 0 || flags & 0x40 != 0 => (self.facing, self.yaw) = (o_facing, o_facing),
            // a throw's partner (0x1A35AC): turned round at the throw's start, or by the old move's +0x12 in a move of +0x28
            // bit 6
            0x2C0 if self.pair == 0 || o_pair == 0 || self.pair > 0 => {
                self.yaw = self.yaw.wrapping_sub(0x8000);
                self.facing = self.yaw;
            }
            0x2C0 if flags & 0x40 != 0 => {
                self.yaw = self.yaw.wrapping_sub((self.l.mv(old, 4).unwrap_or(0) >> 16) as u16);
                self.facing = self.yaw;
            }
            _ => {}
        }
        // (class 0x400 taken by a move's early end, +0x178 = 3, keeps track 0 as class 0 does: no re-root at the pose)
        let class0 = if opt & 0x3C00 == 0x400 && by_end == 3 { opt & !0x3C00 } else { opt };
        // (0x1A3994) a partner already (+0x14C < 0) of a throw still going (the opponent's +0x14C) keeps its root into
        // class 0x1C00 unless the new move has +0x28 bit 6 or the old one bit 8; the others clear +0x2BC
        let chain = opt & 0x3C00 == 0x1C00 && self.pair < 0 && o_pair != 0;
        if opt & 0x3C00 == 0x1C00 && !chain {
            self.drift.0 = 0;
        }
        if !chain || flags & 0x40 != 0 || self.l.mv(old, 10).unwrap_or(0) & 0x100 != 0 {
            self.root = crate::fight::switch_root(class0, self.root, self.anchor, hips, tracks, frame, self.facing);
        }
        // (0x1A3924) a throw's class 0x1800 entry, the first or one into a move of +0x28 bit 6: 0x1A1320 puts the root by
        // the opponent: on its anchor with the move's +0x28 bit 7, else track 0 of the move's first sample where the
        // opponent's facing turns it from my anchor, then 16 frames toward the opponent's root
        // shortcut: +0x4C taken as 0 (1-5: the opponent's hips); upgrade with throws of lying fighters
        if opt & 0x3C00 == 0x1800 && (self.pair <= 0 || flags & 0x40 != 0) {
            let (o_root, o_anchor, o_facing, ..) = self.opp_place;
            self.root = if flags & 0x80 != 0 {
                o_anchor
            } else {
                let t0 = self.sample(to, 0);
                let t = crate::fight::turn([t0[0], t0[2]].map(|v| f32::from(v) * self.shape.scale / 100.0), o_facing);
                let root = [self.anchor[0] - t[0], self.anchor[1] - t[1]];
                self.drift = (16, [(o_root[0] - root[0]) * 0.0625, (o_root[1] - root[1]) * 0.0625]);
                root
            };
        }
        (self.mv, self.frame, self.done, self.opt, self.hold, self.came) = (to, frame, false, opt, 0, self.code);
        self.level = self.l.mv(to, 2).unwrap_or(0) as u16;
        self.dir = dir;
        (self.timed, self.time, self.state, self.switched, self.down) = (frame - 1, (0, 1), None, true, false);
        self.ticks = 1;
        self.other = (None, 1, 1);
        self.view = 0;
        self.with_pair = (true, false);
        // (0x1A4360) +0xAC / +0xB4 from the frame and the time, +0xCC = +0x14A x 4096
        (self.speed, self.clock[0], self.clock[1]) = (dir * 0x1000, frame as i32 * 0x1000, 0x1000);
        self.mark = [self.opp_hips[0] as i32, self.opp_hips[2] as i32];
        // (0x1A2CB0) +0x25F: another motion, or taken by a reaction (+0x178 = 1) or an early end (3); kept from the last
        // switch when no frame step came between (0x1A2878 clears it)
        self.new_motion |= matches!(by_end, 1 | 3) || self.l.mv(old, 0) != self.l.mv(to, 0);
        self.clock[2] = if self.new_motion { 0x1000 } else { frame as i32 * 0x1000 };
        // (0x1A3880..0x1A390C) classes 0x400 (not taken by a move's early end: +0x178 = 3) / 0xC00 / 0x1000 without bit 16
        // re-root at the pose (+0x198)
        self.reroot |= opt & 0x1_0000 == 0
            && match opt & 0x3C00 {
                0x400 => by_end != 3,
                c => c == 0xC00 || c == 0x1000,
            };
        (self.latch, self.thrown) = (false, opt & 0x3C00 == 0x1C00);
        // +0x173 and +0x15A last until a switch on a frame without a hit (0x1A2BF0); class 0x2000 counts +0x15A
        if !self.struck_now {
            (self.struck, self.juggle) = (false, 0);
        }
        self.rooted = u8::from(opt & 0x3C00 == 0x2000);
        self.stance = u8::from(opt & 0x3C00 == 0x1400);
        if opt & 0x3C00 == 0x2000 {
            self.juggle = self.juggle.wrapping_add(1);
            self.stunned(old, to);
            self.launch(old);
        }
        // (0x1A37A4, after the launch) facing class 0x300: where the opponent was seen (+0x8A), less the reaction
        // record's direction (+0x338 +0x1C) when the old move has +0x28 bit 2; the body keeps its turn
        if opt & 0x3C0 == 0x300 {
            let dir = self.l.rec(0, self.rec, 80).and_then(|r| self.l.h(r + 0x1C)).unwrap_or(0);
            let down = self.l.mv(old, 10).unwrap_or(0) & 4 != 0;
            self.facing = self.seen.wrapping_sub(if down { dir } else { 0 });
        }
        // the root's height (0x1A3198): into a move of +0x28 bit 27 (in the air) it is the hips', out of one 0
        let air = |m: u32| self.l.mv(m, 10).unwrap_or(0) & 0x800_0000 != 0;
        if air(to) {
            self.y = self.hips[1];
        } else if air(old) {
            // shortcut: +0x4C (0: the floor's 0) taken as 0; with 1-5 the root goes onto the floor under the hips
            (self.blend.dropped, self.y) = (self.y, 0.0);
        }
        // the turn mode +0x182 by the class (0x1A3A40, table 0x30AF40): 1 none (12); 2-4 to the opponent (modes 4, 3, 2)
        // and 5-7 likewise by +0x86 (7 when it is more than 112 degrees off); 8-0xD modes 4, 3, 2, 1, 6, 5; 0xF 9; 0xE
        // homing (+0x172) with the body turned over the frames to the first active one; 0x10 / 0x11 11 (sidesteps), 0x12
        // 10, the guarded reaction 0x17 8, 0x20-0x2B 14-25 (PCSX2: +0x182 per frame)
        (self.turn, self.turned, self.homing) = (0, 0, 0);
        // (+0x2BE / +0x2C0 are left running by classes 0, 1, 0xF, 0x12, 0x20-0x2B, a throw's later 0x14 / 0x15 and 0x16:
        // Jin's 514 -> 515 / 516 turn on; the others end or set them)
        let c = opt & 0x3F;
        if !(matches!(c, 0 | 1 | 0xF | 0x12 | 0x16 | 0x20..=0x2B) || matches!(c, 0x14 | 0x15) && self.pair != 0) {
            (self.turn_left, self.turn_step) = (0, 0);
        }
        let first = (self.l.mv(to, 12).unwrap_or(0) & 0xFF) as i16;
        self.turn = match opt & 0x3F {
            1 => 12,
            2..=7 if off >= 0x4FA4 => 7,
            2 | 5 | 8 => 4,
            3 | 6 | 9 => 3,
            4 | 7 | 0xA => 2,
            0xB => 1,
            0xC => 6,
            0xD => 5,
            0xF => 9,
            0x10 | 0x11 => 11,
            0x12 => 10,
            // (0x1A3D88) the body to +0x8A over the frames to the first active one (else the old motion's, 16 at most)
            0x13 => {
                let n = if first != 0 { first - 1 } else { (self.len(old) as i16).min(16) };
                self.turn_left = n.max(1);
                self.seen = if off < 0x4000 { self.to } else { self.to.wrapping_sub(0x8000) };
                self.turn_step = (self.seen.wrapping_sub(self.yaw) as i16) / self.turn_left;
                12
            }
            // (0x1A3E28) a throw's first: the body to the partner's over 16 frames; later ones and 0x16 (0x1A3E60) only end
            // the pushback
            0x14 | 0x15 if self.pair == 0 => {
                (self.pushback, self.push_values) = (Vec::new(), 0);
                (self.turn_left, self.turn_step) = (16, (self.opp_place.4.wrapping_sub(self.yaw) as i16) / 16);
                0
            }
            0x14..=0x16 => {
                (self.pushback, self.push_values) = (Vec::new(), 0);
                0
            }
            // (0x1A40C8) the reactions: no turn of their own (+0x2BE / +0x2C0 = 0), the record's turned the facing and body
            0x18..=0x1E => {
                self.stunned(old, to);
                // (0x1A3FAC) class 0x19 then clears the stun
                if opt & 0x3F == 0x19 {
                    self.stun = 0;
                }
                self.side_reaction(opt, to);
                12
            }
            0x17 => 8,
            c @ 0x20..=0x2B => c as u8 - 0x12,
            0xE => {
                self.homing = 1;
                self.turn_left = (first - 1).max(1);
                self.turn_step = (self.to.wrapping_sub(self.yaw) as i16) / self.turn_left;
                12
            }
            _ => 0,
        };
        // (0x1A40FC) class 0x1F
        if opt & 0x3F == 0x1F {
            self.stunned(old, to);
        }
        // (0x1A4234) a throw partner's recovery (0x1A0E20): the thrower's taken move's +0x1F and my move's frames, or
        // its frames, at most 300; the stun kept within 0x22..0x42
        if opt & 0x3C00 == 0x1C00 {
            let [hold, n] = self.opp_place.5;
            let r = if hold != 0 { i16::from(hold) + i16::from(self.len(to) as u8) } else { i16::from(n) };
            (self.recover, self.stun) = (r.min(300), self.stun.clamp(0x22, 0x42));
        }
        // (0x1A41D4, after the turn) a throw's count
        self.pair = match opt & 0x3C00 {
            0x1800 => self.pair.max(0) + 1,
            0x1C00 => self.pair.min(0) - 1,
            _ => 0,
        };
        // the class's pushback and turn from the last hit's reaction record (0x1A2740 / 0x1A1568)
        let rec = self.l.rec(0, self.rec, 80).and_then(|r| self.l.0.get(r..r + 80)).unwrap_or_default();
        if let Some((b3, dir, turn)) = crate::fight::pushback(rec, opt) {
            self.push_from(b3, dir, turn);
        }
    }

    /// 0x1A0DC0 at a reaction's or a launch's switch: the stun +0x2C2 = half of it plus the hit's damage +0x286, 0x42 at
    /// most (0 when the old move has +0x28 bit 2), the recovery +0x2C4 = the new move's frame count (a byte).
    fn stunned(&mut self, old: u32, to: u32) {
        let down = self.l.mv(old, 10).unwrap_or(0) & 4 != 0;
        self.stun = if down { 0 } else { (self.stun / 2).wrapping_add(self.struck_by).min(0x42) };
        self.recover = i16::from(self.len(to) as u8);
    }

    /// The launch of a class 0x2000 entry (0x1B17C8, `old` the move before): the speed up +0x2F0 from my hips' and the
    /// attack's rise, the damage and the juggle's count +0x15A, cut so that I come down to the side's height (table
    /// 0x30B550 over the floor) in its frames (0x30B560) or later; airborne +0x26F; with the counter-hit record
    /// (+0x32C) the record's pushback and turn, else a float (+0x270) pushed straight away (table 0x30B540).
    fn launch(&mut self, old: u32) {
        const HEIGHT: [i32; 6] = [440, 550, 436, 436, 436, 436];
        const FRAMES: i32 = 37;
        let n = f32::from(self.juggle as i16) - 1.0;
        let dmg = f32::from(self.struck_by);
        let ahead = (dmg + 10.0 + n * 7.0).clamp(0.0, 100.0);
        let up = ((self.rise + self.swing as f32) * 0.125 + dmg * 4.0 + 40.0 - n * 7.0).clamp(-100.0, 100.0);
        let (v, hips) = (up as i32, self.hips[1] as i32);
        let low = HEIGHT.get(usize::from(self.shortcut)).copied().unwrap_or(436) + self.ground(self.hips) as i32;
        let drop = low - hips;
        // the frames to come down to it: v t - 3 t^2 = drop
        let root = ((v * v + drop.abs() * 12).abs() as f32).sqrt() as i32;
        let mut t = ((v + root) / 6).max(1);
        let mut f = (FRAMES - t + 1).max(1);
        if self.state() & 4 == 0 && f != 1 {
            t += f - 1;
            f = 1;
        }
        if n == 0.0 {
            t += 10;
            f = (FRAMES - t + 1).max(1);
        }
        // the same motion: from the frame (1) on
        if self.l.mv(old, 0) == self.l.mv(self.mv, 0) && (1 - f).abs() < 10 {
            t += f - 1;
            f = 1;
        }
        let a = t + 1;
        self.vy = up;
        if v * a - 3 * a * a + hips < low {
            self.vy = ((drop + 3 * a * a) / a) as f32;
        }
        let a = FRAMES - f + 4;
        if a < t {
            self.vy = ((3 * a * a + drop) / a) as f32;
        }
        (self.air, self.fall, self.hold, self.launched) = (true, 0.0, 0xFF, (self.vy, ahead));
        if self.counter_rec {
            self.float = false;
            let rec = self.l.rec(0, self.rec, 80).and_then(|r| self.l.0.get(r..r + 80)).unwrap_or_default();
            let u = |o: usize| rec.get(o..).and_then(|b| b.first_chunk()).map_or(0, |b| u16::from_le_bytes(*b));
            let b3 = rec.first_chunk().map_or(0, |b| u32::from_le_bytes(*b));
            self.push_from(b3, u(0x1C), u(0x28) as i16);
        } else {
            (self.float, self.float_y) = (true, self.hips[1]);
            self.float_push(ahead, 0);
            self.push_dir = self.to.wrapping_add(0x8000);
            self.pushed_to = self.push_dir;
        }
    }

    /// A float's pushback straight away (0x1AF9E0): `ahead` mm a frame for 255 frames (+0x2E8, +0x2AE) plus table
    /// 0x30B540 from its entry `k` on (+0x2B8, +0x2B0: its own count).
    fn float_push(&mut self, ahead: f32, k: usize) {
        const AWAY: [f32; 3] = [100.0, 50.0, 10.0];
        self.push_values = 0;
        self.pushback = (k..k + 255).rev().map(|i| ahead + AWAY.get(i).copied().unwrap_or(0.0)).collect();
    }

    /// The move's timed commands (block 7 from move +0x24: u16 frame, u16 0x8000 | code, u16 parameter, 0) of the
    /// frames the last move step went through (0x1C2E90 -> 0x1C2B70 at the frame's start, before the update): frame
    /// 0x4000 | f from f on, 0x2000 | f up to f, else f; then 0x8000 | t by the move's time +0x9C from +0x9E on (both
    /// loops from the frame before at a switch: +0x260); their effects.
    fn timed_effects(&mut self) {
        let (from, to) = (self.timed, self.frame);
        self.timed = to;
        let Some(first) = self.l.mv(self.mv, 9).filter(|&j| j != u32::MAX) else { return };
        for f in from + 1..=to {
            for j in first as usize.. {
                let Some(o) = self.l.rec(7, j, 8) else { break };
                let [w, c, p] = [0, 2, 4].map(|k| self.l.h(o + k).unwrap_or(0));
                let at = u32::from(w & 0x1FFF);
                let due = match w {
                    0 => break,
                    _ if w & 0x4000 != 0 => f >= u32::from(w & 0xBFFF),
                    _ if w & 0x2000 != 0 => f <= u32::from(w & 0xDFFF),
                    _ if w & 0x8000 != 0 => false,
                    _ => f == at,
                };
                if due && c & 0x8000 != 0 {
                    self.effect(c & 0x7FFF, p);
                }
            }
        }
        let (was, now) = self.time;
        for t in was + 1..=now {
            for j in first as usize.. {
                let Some(o) = self.l.rec(7, j, 8) else { break };
                let [w, c, p] = [0, 2, 4].map(|k| self.l.h(o + k).unwrap_or(0));
                if w == 0 {
                    break;
                }
                if w & 0x8000 != 0 && u32::from(w & 0x7FFF) == t && c & 0x8000 != 0 {
                    self.effect(c & 0x7FFF, p);
                }
            }
        }
    }

    /// Where the opponent is from my body (+0x88, 0x1A5660): my body's turn (+0x20, the +0x7E's: PCSX2's +0x82) less +0x7C
    /// against the move list's bounds (header +0x98: the front's half width, then the widths of sides 1, 2, 3; 1 and 3
    /// swapped after).
    /// shortcut: the bounds' set +0x18C taken as 0.
    fn quadrant(&self) -> u16 {
        let b = |k: usize| self.l.h(0x98 + 2 * k).unwrap_or(0);
        let a = (self.off as u16).wrapping_add(b(0));
        let (one, two) = (b(1).wrapping_add(b(2)), b(1).wrapping_add(b(2)).wrapping_add(b(3)));
        match a {
            _ if a <= b(1) => 0,
            _ if a <= one => 3,
            _ if a <= two => 2,
            _ => 1,
        }
    }

    /// The floor's height under `p` (0x189D18; 0 without an arena).
    fn ground(&self, p: [f32; 3]) -> f32 {
        self.floor.map(|f| f.under([p[0], p[1], p[2], 1.0])).filter(|&h| h > f32::MIN).unwrap_or(0.0)
    }

    /// The pushback of block 3 record `b3` along `dir` (0x8000 = straight away from the opponent) and both turns less
    /// `turn` (0x1A41B4).
    fn push_from(&mut self, b3: u32, dir: u16, turn: i16) {
        self.push_record(b3);
        self.push_dir = self.to.wrapping_sub(dir.wrapping_sub(0x8000));
        self.pushed_to = self.push_dir;
        self.facing = self.yaw.wrapping_sub(turn as u16);
        self.yaw = self.facing;
    }

    /// Repeated side reactions (0x1A0B48, options 0x5C-0x5E): one more when the last one's frames still run and it was
    /// the same, none when they ran out; then this one's option and the frames of its motion (move +0x1C) + 10.
    /// shortcut: the reaction path 0x1A40FC (hit record +0x338) calls it too; not met in the traced rows.
    fn side_reaction(&mut self, opt: u32, to: u32) {
        let o = opt as u16;
        if !(0x5C..=0x5E).contains(&o) {
            return;
        }
        if self.sides.1 == 0 {
            self.sides.0 = 0;
        } else if self.sides.2 == o {
            self.sides.0 += 1;
        }
        self.sides = (self.sides.0, (self.len(to) & 0xFF) as i16 + 10, o);
    }

    /// The pushback of block 3 record `b3` (+0x2AE frames of +0x2E8, then +0x2B0 values of block 4 from +0x2B8).
    fn push_record(&mut self, b3: u32) {
        if self.l.rec(3, b3 as usize, 12).is_none() {
            return;
        }
        self.push_rec = Some(b3);
        (self.pushback, self.push_values) = self.record(b3);
    }

    /// Block 3 record `b3`'s pushback per frame (last first) and its count of block 4 values.
    fn record(&self, b3: u32) -> (Vec<f32>, usize) {
        let Some(o) = self.l.rec(3, b3 as usize, 12) else { return (Vec::new(), 0) };
        let (n, speed, count, first) = (
            self.l.h(o).unwrap_or(0),
            self.l.h(o + 2).unwrap_or(0) as i16,
            self.l.h(o + 4).unwrap_or(0),
            self.l.u(o + 8).unwrap_or(0) as usize,
        );
        let value = |i: usize| self.l.rec(4, first + i, 2).and_then(|o| self.l.h(o)).map_or(0, |v| v as i16);
        let pushback = (0..usize::from(n.max(count)))
            .rev()
            .map(|i| {
                let s = if i < usize::from(n) { f32::from(speed) } else { 0.0 };
                s + if i < usize::from(count) { f32::from(value(i)) } else { 0.0 }
            })
            .collect();
        (pushback, usize::from(count))
    }

    /// The end of the frame (0x1A6508): the input, the reaction (0x1A2368) and the walk (0x1A1D90) leave the pending entry.
    fn step(&mut self, pad: u16, prev: u16) {
        self.ring.push(encode(pad, prev));
        // the break presses (0x19DBE0): 1 + 2 held with one of them new, else 1 new, else 2 new, else none
        let new = pad & !prev;
        if !(self.latch && self.breaks.contains(&true)) {
            match (pad & 0x90 == 0x90 && new & 0x90 != 0, new & 0x80 != 0, new & 0x10 != 0) {
                (true, ..) => self.breaks[2] = true,
                (_, true, _) => self.breaks[0] = true,
                (_, _, true) => self.breaks[1] = true,
                _ => self.breaks = [false; 3],
            }
        }
        // 0x1A2368 (the move step, before the walk): the reaction as the taken entry, due now
        if let Some((r, mut class)) = self.react.take().and_then(|r| r.get(usize::from(self.side)).copied().flatten()) {
            // (a launch's inputs: the side shortcut 0x801A + k sets +0x158 = k; 0x1B1C30: an airborne one, k 2 / 5, turns
            // me round (+0x331) before the juggle's count +0x15A)
            if let Some(k) = r.checked_sub(0x801A).filter(|&k| k < 6) {
                self.shortcut = k as u16;
                if matches!(k, 2 | 5) && self.juggle == 0 {
                    class |= 0x8000;
                }
            }
            self.code = r;
            // (0x1A65F4: +0x178 = 1)
            (self.pend, self.pend_end, self.by_end) = (Some((self.l.dest(r), class, self.frame)), None, 1);
        }
        if self.pend.is_none() {
            self.pend = self.walk(self.mv, self.frame);
        }
    }

    /// The move step at the next frame's start (0x1A6B50 -> 0x1A2740): the pending entry when its frame is due, else the
    /// next frame (held at +0x1F by a launch; at the motion's end the end entry).
    /// The move a class 0x1800 entry due at this step goes to: the pending entry's, or at the motion's end its end entry's
    /// (as [`Self::advance`] takes them).
    /// The taken entry's move +0x334 (a due throw's, the pending entry's, else my move): its +0x1F and its frame count
    /// +0x1C (a byte), for a throw partner's recovery (0x1A0E20).
    fn taken(&self, due: Option<u32>) -> [u8; 2] {
        let m = due.or(self.pend.map(|p| p.0)).unwrap_or(self.mv);
        [(self.l.mv(m, 7).unwrap_or(0) >> 24) as u8, self.len(m) as u8]
    }

    fn throw_due(&self) -> Option<u32> {
        if let Some((to, opt, at)) = self.pend {
            return (self.frame >= at && opt & 0x3C00 == 0x1800).then_some(to);
        }
        let n = self.len(self.mv);
        let end = if self.dir < 0 { self.frame <= 1 } else { n != 0 && self.frame >= n };
        if !end || self.hold > 0 && self.frame == self.l.mv(self.mv, 7).unwrap_or(0) >> 24 {
            return None;
        }
        let e = self.l.cancels(self.mv).into_iter().find(|e| e[0] == 0x8000)?;
        (e[3] & 0x3C00 == 0x1800).then(|| self.l.dest(e[2]))
    }

    /// `given`: a throw's move for its partner (0x1A19B8), waiting at frame 1 as an entry of class 0x1ED6.
    fn advance(&mut self, given: Option<u16>) {
        // +0x2E0 counts frames (PCSX2); the effects 0x8037.. set it; +0x2D6 counts up, +0x2D8 / +0x2DA down to 0
        // (0x1B0888)
        self.var[6] = self.var[6].wrapping_add(1);
        self.var[0] = self.var[0].saturating_add(1);
        self.var[1] = self.var[1].saturating_sub(1);
        self.var[2] = self.var[2].saturating_sub(1);
        self.clock[1] = self.clock[1].wrapping_add(self.speed);
        self.clock[2] = self.clock[2].wrapping_add(self.speed);
        // (0x1A279C) due at its frame, backward at or before it; the frame step alone clears +0x25F (0x1A2878)
        let given = given.map(|m| {
            (self.pend, self.pend_end, self.by_end, self.code) = (None, None, 0, u32::from(m));
            (self.l.dest(u32::from(m)), 0x1ED6, 1)
        });
        let due = given.or(self.pend.filter(|p| if self.dir < 0 { self.frame <= p.2 } else { self.frame >= p.2 }));
        (self.time, self.new_motion, self.switched) =
            ((self.time.1, (self.clock[1] >> 12).max(0) as u32), self.new_motion && due.is_some(), false);
        self.ticks += 1;
        match due {
            Some((to, opt, _)) if given.is_some() => self.enter(to, opt, 1),
            Some((to, opt, wait)) => self.take(to, opt, wait),
            None if self.hold > 0 && self.frame == self.l.mv(self.mv, 7).unwrap_or(0) >> 24 => self.hold -= 1,
            None => {
                // (0x1A28F0) the frame by the speed, within 1 ..= the motion's length; at the length the end comes next
                let n = self.len(self.mv);
                let end = if self.dir < 0 { self.frame <= 1 } else { n != 0 && self.frame >= n };
                self.clock[0] = self.clock[0].wrapping_add(self.speed);
                self.frame = ((self.clock[0] >> 12).max(1) as u32).min(if n != 0 { n } else { u32::MAX });
                if end {
                    // the end: the end entry's move and option taken as the pending move (0x1A2264; else the move's +0x10);
                    // its list is walked from the next frame (the same frame only within the end entry's window: the walk)
                    // (taken by 0x1A05E0 as any entry: its effects, a class 0x800 option's start frame from the last frame)
                    let end = self.l.cancels(self.mv).into_iter().find(|e| e[0] == 0x8000);
                    let (to, opt) = end.map_or((self.l.mv(self.mv, 4).unwrap_or(0x8001) & 0xFFFF, 0), |e| (e[2], e[3]));
                    let effects = end.filter(|e| e[1] != 0).map(|e| self.l.reqs(e[1] as usize)).unwrap_or_default();
                    for (c, p) in effects.into_iter().filter(|r| r.0 & 0x8000 != 0) {
                        self.effect(c & 0x7FFF, p);
                    }
                    self.code = to;
                    let to = self.l.dest(to);
                    let at = if opt & 0x3C00 == 0x800 { self.start_at(to, n) } else { 1 };
                    // (0x1A22CC: the end entry's bits 14-17 kept)
                    self.by_end = 4;
                    self.enter(to, self.option(to, opt, n), at);
                }
            }
        }
    }

    /// The pending entry due (0x1A2740): option 0x400 (0x800 on the same motion) goes on from this move's frame, class
    /// 0x800 at its start frame, else frame 1.
    fn take(&mut self, to: u32, opt: u32, wait: u32) {
        let same = self.l.mv(to, 0) == self.l.mv(self.mv, 0);
        let keep = opt & 0x400 != 0 || opt & 0x800 != 0 && same;
        let end = self.pend_end.take().is_some();
        self.pend = None;
        let at = if opt & 0x3C00 == 0x800 || end {
            self.start_at(to, self.frame)
        } else if opt & 0x3C00 == 0x400 {
            // (0x1A2F5C -> 0x1A0C68) on from my frame unless taken by a move's early end (+0x178 = 3, 0x1A2254) or into a
            // move whose active frames are over (its last before my frame, or its motion shorter than its first); at most
            // its motion's length (+0x1C)
            let act = self.l.mv(to, 12).unwrap_or(0);
            let (first, last, len) = (act & 0xFF, act >> 8 & 0xFF, self.len(to));
            let on = self.by_end != 3 && (first == 0 || len >= first && last >= self.frame);
            (if on { self.frame + 1 } else { 1 }).min(len.max(1))
        } else if keep {
            self.frame + 1
        } else {
            1
        };
        let o = self.option(to, opt, wait);
        self.enter(to, if end { o & !0x3FFF | o & 0x3FF | 0x800 } else { o }, at);
    }

    /// The option +0x324 a taken entry leaves (0x1A0D00; `wait` +0x322, the frame the entry waits for): a class 0x400
    /// entry turns by class 2 when the next move `to` has active frames still to come (0x1A0CC0: after `wait` + 1, within
    /// its motion) and its own class is not 2-4, else by 0x193 when its class is 2-4; other classes 2-4 and 0xB become
    /// 0x193 when `to` has no active frames.
    fn option(&self, to: u32, opt: u32, wait: u32) -> u32 {
        let act = self.l.mv(to, 12).unwrap_or(0);
        let (first, last) = (act & 0xFF, act >> 8 & 0xFF);
        let o = opt & 0x3FFF;
        let c = o & 0x3F;
        let o = if o & 0x3C00 == 0x400 {
            match (first != 0 && wait + 1 < last && last <= self.len(to), c) {
                (true, 2..=4) => o,
                (true, _) => o & !0x3F | 2,
                (false, 2..=4) => 0x193,
                (false, _) => o,
            }
        } else if matches!(c, 2..=4 | 0xB) && first == 0 {
            0x193
        } else {
            o
        };
        opt & !0x3FFF | o
    }

    /// Where a class 0x800 entry starts move `to` (0x1A2FC0) from my frame `f`: +0x326's low byte, my frame + or - it
    /// (0x1000 / 0x2000; with the held frames 0x4000 / 0x8000), within the motion.
    fn start_at(&self, to: u32, f: u32) -> u32 {
        let (v, n) = (self.start, u32::from(self.start & 0xFF));
        // (0x1A0BA8; 0x4000 / 0x8000 also add the held frames: the move's time +0x9C less its frame +0x94)
        let held = self.time.1.saturating_sub(self.frame);
        let at = match v {
            _ if v & 0x1000 != 0 => f + n,
            _ if v & 0x2000 != 0 => f.saturating_sub(n),
            _ if v & 0x4000 != 0 => f + held + n,
            _ if v & 0x8000 != 0 => (f + held).saturating_sub(n),
            _ => n,
        };
        let len = self.len(to);
        if len != 0 && at > len { at % len } else { at }
    }

    /// The first entry of `m`'s list taken at frame `f` (0x1A0658): destination, option, the frame it waits for.
    fn walk(&mut self, m: u32, f: u32) -> Option<(u32, u32, u32)> {
        self.walk_in(m, f, true)
    }

    /// As [`Self::walk`]; at the end entry, within its window (or 5 frames before it with a button pressed now) the move
    /// may end early (0x1A1D90, `early`): the end's move's list walked at frame 1, its entry taken at the window's start.
    /// shortcut: +0x14A taken as positive.
    fn walk_in(&mut self, m: u32, f: u32, early: bool) -> Option<(u32, u32, u32)> {
        self.walk_list(m, f, early, false)
    }

    /// The walk of move `m`'s list at frame `f`; `walls`: only the entries whose list has code 0x76 (0x1A09D8, the wall
    /// reactions).
    fn walk_list(&mut self, m: u32, f: u32, early: bool, walls: bool) -> Option<(u32, u32, u32)> {
        let mut to_end = false;
        for [cmd, rq, dst, opt, win] in self.l.cancels(m) {
            if to_end && cmd != 0x8000 {
                continue;
            }
            if cmd == 0x8000 {
                let (lo, hi) = (win & 0xFF, win >> 8 & 0xFF);
                let pressed = self.ring.last().is_some_and(|i| i.buttons & 0xF != 0);
                if early && (lo != 0 && (lo..=hi).contains(&f) || f + 5 >= lo && f < lo && pressed) {
                    // (0x1A2138) an entry found: its effects (in the walk), then the end entry's; due at the window's start
                    self.early = Some((lo, hi));
                    // (0x1A1F88..0x1A2118) walked with my body turned back by the move's +0x12 and round by the end
                    // entry's option bit 15 (+0x7E by 0x7FFF), 0x1A5660 before and after, then turned as it was
                    let (yaw, turn20) = (self.yaw, self.turn20);
                    let t = (self.l.mv(m, 4).unwrap_or(0) >> 16) as u16;
                    self.yaw = self.yaw.wrapping_sub(t);
                    self.turn20 = wrap_pi(self.turn20 - wrap_pi(f32::from(t as i16) * std::f32::consts::TAU / 65535.0));
                    if opt & 0x8000 != 0 {
                        self.yaw = self.yaw.wrapping_add(0x7FFF);
                        self.turn20 = wrap_pi(self.turn20 + std::f32::consts::PI);
                    }
                    self.look(self.opp_hips);
                    let found = self.walk_in(self.l.dest(dst), 1, false);
                    (self.yaw, self.turn20) = (yaw, turn20);
                    self.look(self.opp_hips);
                    self.early = None;
                    let found = found?;
                    let effects = if rq != 0 { self.l.reqs(rq as usize) } else { Vec::new() };
                    for (c, p) in effects.into_iter().filter(|r| r.0 & 0x8000 != 0) {
                        self.effect(c & 0x7FFF, p);
                    }
                    // (0x1A21B4) its option's bits 14, 16, 17 are the end entry's, bit 15 both's exclusive or
                    let flags = opt & 0x3_4000 | (opt ^ found.1) & 0x8000;
                    let o = found.1 & !0x3_C000 | flags;
                    self.pend_end = (opt & 0x3C00 == 0x800 && matches!(o & 0x3C00, 0x400 | 0x800)).then_some(o);
                    self.by_end = 3;
                    return Some((found.0, o, lo));
                }
                return None;
            }
            let r = if rq != 0 { self.l.reqs(rq as usize) } else { Vec::new() };
            if walls && !r.iter().any(|&(c, _)| c == 0x76) {
                continue;
            }
            if !(win & 0xFF..=(win >> 8) & 0xFF).contains(&f) || win >> 24 == 0 && !self.input(cmd) {
                continue;
            }
            // (testing the break presses 0x5A-0x5C keeps them: +0x179)
            self.latch |= r.iter().any(|&(c, _)| (0x5A..=0x5C).contains(&c));
            // 0x1B51B0: lists with a code 0xEB-0x7FFF are for the parry's walker (0x1A0888: `att`) only
            if r.iter().any(|&(c, _)| (0xEB..0x8000).contains(&c)) != self.att.is_some()
                || !r.iter().all(|&(c, p)| c & 0x8000 != 0 || self.test(c, p))
            {
                continue;
            }
            for &(c, p) in r.iter().filter(|r| r.0 & 0x8000 != 0) {
                self.effect(c & 0x7FFF, p);
            }
            // (0x1A07F4) an entry of option 0x3FFF takes nothing: the walk goes on at the list's end entry
            if opt == 0x3FFF {
                to_end = true;
            } else if opt & 0x3C00 != 0x2400 {
                self.code = dst & 0xFFFF;
                // (0x1B51F8) a parry's entry without a code 0xF9-0x7FFF is a reversal's
                if let Some(a) = self.att.filter(|_| !r.iter().any(|&(c, _)| (0xF9..0x8000).contains(&c))) {
                    self.reversal = (a.dmg / 2 + 25) as u16;
                }
                // (0x1A1E44: the frame it waits for, +0x11 backward)
                return Some((self.l.dest(dst), opt, (win >> if self.dir < 0 { 8 } else { 16 }) & 0xFF));
            }
        }
        None
    }

    /// The input test 0x19DEA0 of command `cmd` (low half directions, high half buttons; 0x8001 / 0x8002 dashes,
    /// from 0x8005 the motion inputs of block 10: u16 frames, u16 steps, u32 first step in block 11).
    fn input(&self, cmd: u32) -> bool {
        let Some(&now) = self.ring.last() else { return false };
        let lo = cmd & 0xFFFF;
        if lo & 0x8000 == 0 {
            return command(cmd, now);
        }
        let dirs = |k: usize| self.ring.iter().rev().nth(k).map_or(0, |i| i.held & 0x87FF);
        if let 0x8001 | 0x8002 = lo {
            // f (b) entered now after neutral, before that f (b): one count of 19 down through the neutral frames past
            // the first and the earlier f's frames past its last (0x19E124 / 0x19E264), so a long hold is no dash
            let d = if lo == 0x8001 { 0x40 } else { 0x10 };
            let gap = (1..300).take_while(|&k| dirs(k) == 0x20).count();
            let held = (gap + 1..300).take_while(|&k| dirs(k) == d).count();
            return now.new & 0x87FF == d && gap > 0 && held > 0 && gap - 1 + held <= 19;
        }
        let Some(o) = lo.checked_sub(0x8005).and_then(|k| self.l.rec(10, k as usize, 8)) else { return false };
        let (frames, n, first) = (self.l.h(o).unwrap_or(0), self.l.h(o + 2).unwrap_or(0), self.l.u(o + 4).unwrap_or(0));
        let steps: Vec<u32> =
            (first..first + u32::from(n)).filter_map(|k| self.l.u(self.l.rec(11, k as usize, 4)?)).collect();
        let mut want = steps.iter().rev();
        let Some(mut step) = want.next() else { return false };
        let mut ring = self.ring.iter().rev();
        // a last step with a button is this frame's input; the others are found back through the history
        if step >> 16 != 0 {
            if !command(*step, now) {
                return false;
            }
            let Some(s) = want.next() else { return true };
            step = s;
            ring.next();
        }
        for x in ring.take(usize::from(frames.saturating_sub(1))) {
            if command(*step, *x) {
                let Some(s) = want.next() else { return true };
                step = s;
            } else if x.buttons & 0xF != 0 {
                return false;
            }
        }
        false
    }

    /// Requirement code `c` with parameter `p` (0x1B5300, jump table 0x30C130; t4core/FORMATS.md 8) for P1 facing
    /// the standing dummy; codes for situations a demonstration does not reach are false.
    fn test(&self, c: u16, p: u16) -> bool {
        let v = |k: u16| self.var.get(usize::from(k)).copied().unwrap_or(0);
        match c {
            0 | 0x5D | 0x76 | 0xD2 | 0xBC..=0xC2 => true,
            0x51 => self.stun == 0 && self.recover == 0,
            0x52 => self.stun != 0 || self.recover != 0,
            // the early end's walk (0x1A20E0: gp-0x6AA4 = 1, gp-0x6AA0 = the end entry) or not; my frame from the end
            // entry's window start - p to its end, playing forward (0x1B7294; true outside that walk)
            0x6B => self.early.is_some(),
            0x6C => self.early.is_none(),
            0x6D => {
                self.early.is_none_or(|(lo, hi)| self.frame + u32::from(p) >= lo && self.frame <= hi && self.dir > 0)
            }
            // the motion speed +0xCC at least / at most / p (0x1B708C..): Jin's 440 slows while 2 is held
            0xB1 => self.speed >= i32::from(p as i16),
            0xB2 => self.speed <= i32::from(p as i16),
            0xB3 => self.speed == i32::from(p as i16),
            // my attack connected (+0x258) and the opponent's class ([`Self::class`]) within p (+0x1C4); 0x14-0x17 take
            // class 2 / 6 .. 5 / 9 (0x1B55D0)
            2..=0x13 => self.hit && self.class() == Some(c) && self.dist <= f32::from(p),
            0x14..=0x17 => {
                self.hit && self.class().is_some_and(|k| k == c - 0x12 || k == c - 0xE) && self.dist <= f32::from(p)
            }
            0x18 | 0x1A => self.dist <= f32::from(p),
            0x19 | 0x1C => self.dist >= f32::from(p),
            // my hit connected (+0x258) and was not guarded (+0x154 & the opponent's +0x156, 0x1B5F88), or was (the
            // opponent's +0x256, 0x1B5FA8)
            // shortcut: the guard at the hit stands for +0x156 now; upgrade with the dummy's guard by its state
            0x1E => self.hit && !self.blocked,
            // (0x1B6470) the opponent hit on the strong side (+0x25A) out of its counter window (+0x261)
            0x59 => self.opp_strong,
            0x1F => self.hit && self.blocked,
            // (0x1B5FB8) the opponent not entered by a class 0x1800 entry (a chain throw's next part)
            0x21 => self.opp_class != 0x1800,
            // (0x1B6194) the opponent's high (0x412) not past its last active frame, within 1792 mm
            0x40 => self.opp_level == 0x412 && self.opp_act[2] <= self.opp_act[1] && self.dist < 1792.0,
            // (0x1B7268) the opponent's move id; (0x1B7084) its +0x16A
            0x69 => self.opp_id == u32::from(p),
            0xB0 => self.opp_16a == p,
            // (0x1B6FDC) my own +0x16A
            0x9D => v(5) == p,
            // +0x88 (where the opponent is: 0 in front, 1, 3, 2) and the opponent's
            0x37..=0x3A => [0, 1, 3, 2].get(usize::from(c - 0x37)) == Some(&self.side),
            0x3B..=0x3E => [0, 1, 3, 2].get(usize::from(c - 0x3B)) == Some(&self.opp_side),
            // the move's time +0x9C, the frames since the switch +0xA2 (0x1B62C0..): at least, under, p
            0x4B..=0x50 => {
                let (n, k) = if c < 0x4E { (self.time.1, c - 0x4B) } else { (self.ticks, c - 0x4E) };
                [n >= u32::from(p), n < u32::from(p), n == u32::from(p)].get(usize::from(k)) == Some(&true)
            }
            0x49 => true,
            // the push-out moved me (+0x6B0)
            0x53 => self.pushed,
            // my body's turn off the opponent (0x1B6098..: +0x80 signed, +0x82 its size): my back to it, not, one side,
            // the other, at least / under p, the sides beyond 90 and 110 degrees
            0x2D..=0x36 => {
                let (o, size) = (self.off, if self.off < 0 { -self.off - 1 } else { self.off });
                match c {
                    0x2D => size > 0x4000,
                    0x2E => size <= 0x4000,
                    0x2F => o < 0,
                    0x30 => o >= 0,
                    0x31 => size >= p as i16,
                    0x32 => size < p as i16,
                    0x33 => o >= 0x3FFF,
                    0x34 => o < 0 && o as u16 <= 0xBFFF,
                    0x35 => o >= 0x4E38,
                    _ => o < 0 && o as u16 <= 0xB1C6,
                }
            }
            // my screen side +0x19E (0x1B64E0..): left / right, and with my back to the opponent (+0x82 > 0x4000) or not
            0x60..=0x65 => {
                let back = (if self.off < 0 { -self.off - 1 } else { self.off }) > 0x4000;
                self.screen == (c & 1 != 0) && (c < 0x62 || back == (c < 0x64))
            }
            // (0x1B65FC) my +0x40: p 7 also 0x12, p 0x13 also 8
            0x77 => self.character == p || p == 7 && self.character == 0x12 || p == 0x13 && self.character == 8,
            0x78 => self.character != p,
            // the opponent standing (+0xC8 & 0x407 == 2, 0x1B601C), down (& 4, 0x1B6400)
            0x26 => self.opp_state & 0x407 == 2,
            0x55 => self.opp_state & 4 != 0,
            // the opponent's frame against its move's first / last active frame (0x1B61CC..0x1B6264): to the first under /
            // at least / exactly p, to the last likewise; 0x47 not past the last by more than p (or no active frames)
            0x41..=0x46 => {
                let [first, last, f] = self.opp_act;
                let d = (if c < 0x44 { first } else { last }).wrapping_sub(f) as i16;
                [d < p as i16, d >= p as i16, d == p as i16].get(usize::from((c - 0x41) % 3)) == Some(&true)
            }
            0x47 => {
                let [first, last, f] = self.opp_act;
                f as i32 <= last as i32 + i32::from(p as i16) || first == 0
            }
            // (0x1B6658..) the opponent's +0x40 == / != p; my / the opponent's +0x42 == / != p (+0x42 taken as +0x40: they
            // differ for Miharu 0x12 / 7, Eddy 0x13 / 8 and Combot 0 / 0x12 only, none of them the lists' p 4 / 0xE)
            0x79 | 0x7D => self.opp_char == p,
            0x7A | 0x7E => self.opp_char != p,
            0x7B => self.character == p,
            0x7C => self.character != p,
            0x7F => p == 0,
            0xC6 | 0xC7 => p == 0,
            0x8A..=0x90 => v(c - 0x8A) >= p,
            0x91..=0x97 => v(c - 0x91) <= p,
            0x98..=0x9E => v(c - 0x98) == p,
            0xA6 => true,
            0xAD => p == 0,
            // the break presses: 1, 2, 1 + 2
            0x5A..=0x5C => self.breaks.get(usize::from(c - 0x5A)).copied().unwrap_or(false),
            // a point next frame on the floor or under it (0x1AF370 my rise then): game bone p; the hips within p of
            // the floor while they fall (+0x644)
            0xD7 => self.at(p).is_some_and(|b| b[1] + self.next_rise() <= self.ground(b)),
            0xD8 => self.hips[1] + self.next_rise() - self.ground(self.hips) <= f32::from(p) && self.rise < 0.0,
            // the walls' contact bits (0x1B6E54..): any point's, then point k's; 0x10 any bit
            0x6F => self.contact.iter().any(|&b| if p == 0x10 { b != 0 } else { u16::from(b) & p != 0 }),
            0x70..=0x75 => self
                .contact
                .get(usize::from(c - 0x70))
                .is_some_and(|&b| if p == 0x10 { b != 0 } else { u16::from(b) & p != 0 }),
            // the hips under / at least p over the floor (0x1B6DEC / 0x1B6E1C)
            // parries and reversals, read only by their walk (0x1A1AE0 with `att`, the attacker; 0x1B70EC..0x1B7540):
            // both facing (my +0x82 and the attacker's under 0x2AAA) or it turned away (its +0x82 at least 0x5556); 0xEB /
            // 0xF2 my hit this frame (+0x254: this walk's own); 0xEC-0xEF / 0xF3-0xF6 not +0x189, its hit level high,
            // mid, low, high or mid and its limbs (0x1B4ED8); 0xF0 / 0xF7 its move number p; 0xF1 / 0xF8 its move number
            // in my list from p (0x1B5138); 0xF9-0x106 as 0xEB-0xF8 (no +0x288)
            0xEB..=0x106 => self.att.is_some_and(|a| {
                let size = |o: i16| if o < 0 { -o - 1 } else { o };
                let c = if c >= 0xF9 { c - 0xE } else { c };
                let mine = size(self.off) < 0x2AAA;
                let at = if c >= 0xF2 { mine && size(a.off) >= 0x5556 } else { mine && size(a.off) < 0x2AAA };
                let level = |l: &[u16]| !a.no_parry && l.contains(&a.level) && limbs(a.limbs, p);
                at && match if c >= 0xF2 { c - 7 } else { c } {
                    0xEC => level(&[0x412]),
                    0xED => level(&[0x217]),
                    0xEE => level(&[0x10F]),
                    0xEF => level(&[0x412, 0x217]),
                    0xF0 => a.id == u32::from(p),
                    0xF1 => (usize::from(p)..usize::from(p) + 256)
                        .map_while(|k| {
                            let n = self.l.h(0x1A0 + self.l.u(0x13C)? as usize + 2 * k)?;
                            (n != 0).then_some(n)
                        })
                        .any(|n| u32::from(n) == a.id),
                    _ => true,
                }
            }),
            0xE5 => self.hips[1] - self.ground(self.hips) < f32::from(p),
            0xE6 => self.hips[1] - self.ground(self.hips) >= f32::from(p),
            _ => false,
        }
    }

    /// My move's first and last active frames (+0x30 / +0x31) and my frame +0x94.
    /// What the requirements read of the opponent `o` (0x1B5300's s2) besides its side, state and frames.
    fn see(&mut self, o: &Fighter) {
        (self.opp_class, self.opp_level, self.opp_id) =
            (o.opt & 0x3C00, o.level, o.l.mv(o.mv, 5).unwrap_or(0) & 0xFFFF);
        (self.opp_16a, self.opp_char, self.opp_kind) =
            (o.var[5], o.character, o.l.mv(o.mv, 2).unwrap_or(0) >> 8 & 0xFF);
    }

    fn act(&self) -> [u32; 3] {
        let a = self.l.mv(self.mv, 12).unwrap_or(0);
        [a & 0xFF, a >> 8 & 0xFF, self.frame]
    }

    /// The opponent's class for the throws (0x1B538C): in front of me (+0x82 < 0x2AAA) by its posture +0xC8 (0x80: 0xA,
    /// with 0x200 0xE; 0x40: 2; 0x20: 6), behind me (+0x82 >= 0x5556) and standing 0x12 (0x13 off its front); the base
    /// plus 0, 2, 3, 1 for its +0x88 = 0, 1, 3, 2.
    fn class(&self) -> Option<u16> {
        let off = self.facing.wrapping_sub(self.to) as i16;
        let off = if off < 0 { -off - 1 } else { off };
        let st = self.opp_state;
        let base = if off < 0x2AAA {
            match () {
                _ if st & 0x80 != 0 => {
                    if st & 0x200 != 0 {
                        0xE
                    } else {
                        0xA
                    }
                }
                _ if st & 0x40 != 0 => 2,
                _ if st & 0x20 != 0 => 6,
                _ => return None,
            }
        } else if off >= 0x5556 && st & 2 != 0 {
            return Some(if self.opp_side != 0 { 0x13 } else { 0x12 });
        } else {
            return None;
        };
        Some(base + [0, 2, 1, 3].get(usize::from(self.opp_side)).copied().unwrap_or(0))
    }

    /// My height's change next frame (0x1AF370): a float's from +0x304 (its speed a tenth, +0x300's 78 over it), else
    /// the speed less the fall.
    fn next_rise(&self) -> f32 {
        if self.float { self.float_y + (self.vy - 6.0) * 0.1 + 78.0 - self.y } else { self.vy - self.fall - 6.0 }
    }

    /// The place of game bone `g` (model +0x18C + 0x90 g, +0x70): a pose's bone, or a helper point by its parent.
    fn at(&self, g: u16) -> Option<[f32; 3]> {
        self.mat(usize::from(g)).map(|m| [m[3][0], m[3][1], m[3][2]])
    }

    /// Game bone `g`'s matrix: the pose's, or past the posed ones its parent's with the bone's rest turn and place.
    fn mat(&self, g: usize) -> Option<crate::ik::M> {
        if let Some(m) = self.mats.get(g) {
            return Some(*m);
        }
        let b = self.shape.skel.get(g.checked_sub(1)?)?;
        let p = usize::try_from(b.parent).ok().map(|p| p + 1).filter(|&p| p < g)?;
        Some(crate::ik::mul(&self.mat(p)?, &turn_place(&crate::gltf::euler_zyx(b.r), b.t)))
    }

    /// The mist of a move whose first volume end is 0x73: spawned at its first active frame +0x30 (0x2429C4 ->
    /// 0x241160: at game bone 90's (100, 0, 0), moving by its (148, 0, 0) less that a frame, for +0x31 - +0x30 frames);
    /// then the particles' frame (0x2340E8: the lists cleared 0x240EB0, each update 0x240FD0): a live one lists its
    /// segment and stays live while my move is one of 0x73 at or past +0x30 (0x240F90); the tip moves for 22 frames, the
    /// start too from `dur` on, gone at `dur` + 21.
    fn mist_step(&mut self) {
        let [e0, ..] = self.l.mv(self.mv, 11).unwrap_or(0).to_le_bytes();
        let [first, last, ..] = self.l.mv(self.mv, 12).unwrap_or(0).to_le_bytes();
        let ours = e0 == 0x73;
        if let Some(m) = self.mat(90).filter(|_| ours && self.frame == u32::from(first)) {
            let at = |x: f32| {
                let p = crate::ik::apply(&m, [x, 0.0, 0.0, 1.0]);
                [p[0], p[1], p[2]]
            };
            let (a, b) = (at(100.0), at(148.0));
            let vel = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            self.mist.push(Mist { start: a, tip: a, vel, age: 0, dur: i16::from(last) - i16::from(first), live: true });
        }
        self.mist_segs.clear();
        let keep = ours && self.frame >= u32::from(first);
        let add = |p: &mut [f32; 3], v: [f32; 3]| p.iter_mut().zip(v).for_each(|(p, v)| *p += v);
        for m in &mut self.mist {
            if m.live {
                if self.mist_segs.len() < 16 {
                    let i = |p: [f32; 3]| p.map(|v| v as i32);
                    let (a, b) = (i(m.start), i(m.tip));
                    self.mist_segs.push([a[0], a[1], a[2], b[0], b[1], b[2]]);
                }
                m.live = keep;
            }
            if m.age < 0x16 {
                add(&mut m.tip, m.vel);
            }
            m.age += 1;
            if m.age >= m.dur && m.age < m.dur + 0x15 {
                add(&mut m.start, m.vel);
            }
        }
        self.mist.retain(|m| m.age < m.dur + 0x15);
    }

    /// Effect `c` (a 0x8000 | c requirement, run by 0x1C15A8 when the entry is taken) on the variables.
    fn effect(&mut self, c: u16, p: u16) {
        let (f, t) = (self.frame as u16, self.time.1 as u16);
        let v = &mut self.var;
        match c {
            0x26..=0x28 => v.get_mut(usize::from(c - 0x26)).into_iter().for_each(|x| *x = p),
            0x2C => v[3] = p,
            0x2D => v[3] = v[3].wrapping_add(p),
            0x2E => v[3] = v[3].wrapping_sub(p),
            0x32 => v[4] = p,
            0x33 => v[4] = v[4].wrapping_add(p),
            0x34 => v[4] = v[4].wrapping_sub(p),
            0x35 => v[4] |= p,
            0x36 => v[4] &= p,
            0x2F => v[5] = p,
            0x30 => v[5] = v[5].wrapping_add(p),
            0x31 => v[5] = v[5].wrapping_sub(p),
            0x37 => v[6] = p,
            0x69 => self.gives = Some(p),
            // the camera's mode +0x168, kept at 1 through a throw (0x1C1E98)
            0xBD if self.pair == 0 || self.view != 1 => self.view = p,
            0x29..=0x2B | 0x3E..=0x45 | 0x79 => self.gives_var.push((c, p)),
            // the opponent's pushback: my last record (0x1C26E8, as it is now: a 0x73 after it changes mine only)
            0x7A => self.gives_var.extend(self.push_rec.and_then(|r| u16::try_from(r).ok()).map(|r| (c, r))),
            0x49 => self.nog = p,
            0x4A => self.evade = p,
            // (0x1C23C8) the walls' heading +0x2B4 = my body turn +0x20 (as 0x1A568C reads it) + p: King's 1070 (0x8000)
            // takes 1071 at the wall it is swung into
            0x5B => {
                let t = if self.turn20 < 0.0 { self.turn20 + std::f32::consts::TAU } else { self.turn20 };
                self.pushed_to = ((t * 10430.378) as i32 as u16).wrapping_add(p);
            }
            0x54 => self.level = p,
            0x38 => v[6] = v[6].wrapping_add(p),
            0x39 => v[6] = v[6].wrapping_sub(p),
            // (0x1C20E8..) p with the move's time +0x9C, then with its frame +0x94
            0x3A => v[6] = p.wrapping_add(t),
            0x3B => v[6] = p.wrapping_sub(t),
            0x3C => v[6] = p.wrapping_add(f),
            0x3D => v[6] = p.wrapping_sub(f),
            // a throw's damage: 1 the partner's, 2 my own, 3 healed (0x1C1FB8)
            0x22..=0x24 => self.throw_dmg = (c as u8 - 0x21, p),
            // the turn mode +0x182 (0x1C21F8); the state +0xC8 (0x1C21B0)
            0x51 => self.turn = p as u8,
            0x53 => self.state = Some(u32::from(p)),
            0x47 => self.stance = p as u8,
            // no push-out this frame (0x1C21C8: both fighters' +0x25E = p == 0)
            0x56 => self.no_push = p == 0,
            // the motion to blend into (0x1C25C0..0x1C25E8)
            0x6F => self.other.1 = p,
            0x70 => self.other.0 = Some((self.l.dest(u32::from(p)), self.frame)),
            0x6E => self.motion = Some(self.l.dest(u32::from(p))),
            0x71 => self.other.2 = p,
            // the motion speed +0xCC (0x1C25EC)
            0x6A => self.speed = i32::from(p as i16),
            0x6B => self.speed = self.speed.wrapping_add(i32::from(p as i16)),
            // the start frame +0x326 of a class 0x800 entry: p, my frame + p, - p, 0x1000 + p, 0x2000 + p, the move's
            // time +0x9C + p
            0x5D => self.start = p,
            0x5E => self.start = f.wrapping_add(p),
            0x5F => self.start = f.wrapping_sub(p),
            0x60 => self.start = 0x1000 + p,
            0x61 => self.start = 0x2000 + p,
            0x62 => self.start = p.wrapping_add(t),
            // the speed up +0x2F0 = p, or the launch's + p (0x1C278C / 0x1C279C); a float's speed away the launch's + p
            0x7E => self.vy = f32::from(p as i16),
            0x80 => self.vy = self.launched.0 + f32::from(p as i16),
            // the hold +0x148 (0x1C2190); a pushback by block 3 record p (0x1C2638), along the touched wall's angle + p
            // (0x1C267C: +0x2B2 only); airborne +0x26F = p with the juggle's speeds cleared (0x1C2770)
            0x4B => self.hold = p,
            0x4F => self.no_parry = p as u8 != 0,
            0x4D => self.with_pair.0 = p as u8 != 0,
            0x4E => self.with_pair.1 = p as u8 != 0,
            0x73 => self.push_record(u32::from(p)),
            0x74 => self.push_dir = self.wall.wrapping_add(p),
            0x76 => (self.air, self.float, self.vy, self.fall) = (p != 0, false, 0.0, 0.0),
            // the root p over the floor under the hips, the hips with it (0x1C280C)
            0x8A => {
                let y = self.ground(self.hips) + f32::from(p);
                (self.hips[1], self.y) = (self.hips[1] + y - self.y, y);
            }
            0x81 if self.float => {
                self.float_push(self.launched.1 + f32::from(p as i16), 255 - self.pushback.len().min(255))
            }
            _ => {}
        }
    }

    fn describe(&self, m: u32) -> Move {
        let w = |k| self.l.mv(m, k).unwrap_or(0);
        let damage = self.l.hit_record(m, |c, p| self.test(c, p)).map(|h| h.0);
        Move { index: m, damage, level: w(2), active: (w(12) as u8, (w(12) >> 8) as u8) }
    }
}

/// P1 and the dummy, a frame as 0x19ABE0 runs it (t4core/RE.md, job t4core4).
struct Fight<'a> {
    p: [Fighter<'a>; 2],
    /// The game's frame count (gp-0x6B54): its parity orders the move steps.
    count: u32,
    hits: Vec<(u32, u32, u16)>,
    /// The dummy's pad (STAND GUARD holds back), or the pad P2 reads instead (PCSX2: +0x19D = 0, a human's).
    dummy: u16,
    p2_pad: Option<u16>,
    cam: Camera,
    /// The event cameras' table (`cpu::cameras`), the one running ([`EventCamera`]) and the game's rand() (0x2A3178) its
    /// picks draw from; `picks`: the entries PCSX2's draws took, in order (the traces do not hold its rand()).
    events: &'a CameraEvents,
    event: Option<EventCamera>,
    rand: Rand,
    picks: std::collections::VecDeque<usize>,
}

/// The fight camera (0x217C20, state 0x1CCC040): its place +0x00 and the point it looks at +0x10, its yaw +0x2C (65536 a
/// turn), its pitch +0x28, the rise +0x38, the floor under its eye +0x44 and its frames +0x48; and P1's screen side
/// (+0x19F: 1 on the right) its yaw target follows.
#[derive(Default)]
struct Camera {
    place: [f32; 3],
    at: [f32; 3],
    yaw: u16,
    pitch: i32,
    rise: f32,
    eye_floor: f32,
    /// The ease's weight +0x24.
    w: f32,
    frames: u32,
    side: bool,
    /// An event camera cut in or out (+0x3C, 0x2178E0): the next frame starts again (0x217C20's restart).
    cut: bool,
}

/// `a` + (`b` - `a`) `t`.
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let mut o = a;
    o.iter_mut().zip(b).for_each(|(x, y)| *x += (y - *x) * t);
    o
}

/// The heights over the floor of a stance's camera point, by character +0x40 (0x31A3C8).
const STANCE_Y: [f32; 20] = [
    1007.5, 1074.5, 950.5, 1061.0, 1029.0, 951.5, 1052.5, 955.5, 1026.0, 1042.5, 924.0, 985.5, 1011.5, 951.5, 1039.0,
    1094.0, 1088.0, 1201.0, 955.5, 1026.0,
];

impl Camera {
    /// A player's point (0x21DE88 -> 0x2CB280 + 0x10 + 16 +0x3C, before the frame's steps): game bone 0, or in the stance
    /// (alias 1) the root at the floor's height + its character's (0x31A3C8); Christie (8), Steve (16) and Marduk (17) the
    /// anchor +0x14 (track 0) instead (Christie's at bone 0's height, theirs from the stance's). Then at least 970 over
    /// its floor (0x21E980).
    /// shortcut: the table 0x31A418 of characters +0x42 = 0x12 is left out (no PAL fighter has it)
    fn point(f: &Fighter) -> [f32; 3] {
        let b = f.bone(0);
        let floor = f.ground(f.hips);
        let stance = f.mv == f.l.alias(1);
        let tall = floor + STANCE_Y.get(usize::from(f.character)).copied().unwrap_or(1000.0);
        let p = match f.character {
            8 => [f.anchor[0], b[1], f.anchor[1]],
            16 | 17 => [f.anchor[0], if stance { tall } else { b[1] }, f.anchor[1]],
            _ if stance => [f.root[0], tall, f.root[1]],
            _ => b,
        };
        [p[0], p[1].max(floor + 970.0), p[2]]
    }

    /// One frame of 0x217C20 on the players' points (the path at 0x218518; `snap` the restart's at 0x2182E0): the yaw
    /// toward the line between them (0x21E2E0) turned by P1's screen side, the nearest of the two while the frames +0x48
    /// < 60, else kept within 25 degrees x (1 + 2.6 (1 - d / 800)) under 800 mm apart and held under 300 mm (+0x3C, x / z);
    /// the look-at between the points by their distances from the camera (0x21EAB0), the eye 4 m off it along the yaw,
    /// pitched toward 1 m over the floor under it (+0x28 by 0.05 a frame, at most 15 degrees down: 0x2186AC), risen
    /// 1.5 mm a unit the yaw is past 25 degrees off the line (+0x38: 15 up / 5 down a frame, not past 195; down while a
    /// throw pairs them, +0x14C) and both eased 0.06 a frame (0x21E320, the eye kept at the eased distance).
    /// shortcut: the far camera (0x21EC50's screen span past 4 m, the rises past 3750 mm and over the floors' bands
    /// +0x30 / +0x34), the throws' and moves' camera events (0x2CB280 +0xC8 / +0x1A8 / +0x288, 0x21F1D8), the weights of
    /// +0x168 (0x31A1F0) and its 0x13 / 0x16 rules are left out; upgrade from 0x217C20 when a
    /// row needs them
    fn step(&mut self, a: &Fighter, b: &Fighter, snap: bool, event: Option<[f32; 3]>) {
        const U: f32 = std::f32::consts::TAU / 65536.0;
        // (0x217C20's restart flag places the camera at once, 0x2182E0: a restart, a cut (+0x3C) or a scripted camera
        // running (the slots' modes 2, 0x217D58); the yaw's rules do not read it)
        let placed = snap || std::mem::take(&mut self.cut);
        let s16 = |v: u16| i32::from(v as i16);
        let (pa, pb) = (Self::point(a), Self::point(b));
        let (dx, dz) = (pb[0] - pa[0], pb[2] - pa[2]);
        let d = dx.hypot(dz);
        let mut line = 0u16.wrapping_sub((dz.atan2(dx) * 10430.378) as i32 as u16);
        let old = self.yaw;
        // (0x218060..0x21808C) the camera's view (place -> look-at, level) within 15 degrees of the points' line either way
        let (vx, vz) = (self.at[0] - self.place[0], self.at[2] - self.place[2]);
        let along = ((vx * dx + vz * dz) / (vx.hypot(vz) * d)).abs() > 0.261_799_4f32.cos();
        if snap || self.frames < 60 || along || a.view == 0x16 || b.view == 0x16 {
            if !snap && !(-0x3FFF..0x4000).contains(&s16(line.wrapping_sub(old))) {
                line = line.wrapping_add(0x8000);
            }
        } else if self.side {
            line = line.wrapping_add(0x8000);
        }
        let k = if d < 800.0 { (1.0 - d / 800.0) * 2.6 + 1.0 } else { 1.0 };
        let zone = if snap || self.frames < 60 { 0 } else { (k * 25.0 * 65536.0 / 360.0) as i32 };
        let off = s16(line.wrapping_sub(old));
        if let Some(eye) = event {
            self.yaw = Self::beside(pa, pb, eye, self.side);
        } else if snap || d >= 300.0 && a.view != 0x13 && b.view != 0x13 && off.abs() > zone {
            self.yaw = line.wrapping_sub((zone * off.signum()) as u16);
        }
        let dist =
            |p: [f32; 3], q: [f32; 3]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        let (da, db) = if placed { (1.0, 1.0) } else { (dist(pa, self.place), dist(pb, self.place)) };
        let t = da / (da + db);
        let at = mix(pa, pb, t);
        let f21 = 4000.0;
        let (s, c) = (f32::from(self.yaw) * U).sin_cos();
        // (the floor under the eye unless there is none: 0x218F10, +0x44)
        match a.floor.map(|f| f.under([at[0] + f21 * s, at[1], at[2] + f21 * c, 1.0])) {
            None => self.eye_floor = 0.0,
            Some(h) if h > f32::MIN => self.eye_floor = h,
            _ => {}
        }
        let want = (-s16(((self.eye_floor + 1000.0 - at[1]).atan2(f21) * 10430.378) as i32 as u16)).min(0xAAA);
        self.pitch = if placed { want } else { ((want - self.pitch) as f32 * 0.05 + self.pitch as f32) as i32 };
        let (ps, pc) = (-(self.pitch as f32) * U).sin_cos();
        let mut eye = [at[0] + f21 * pc * s, at[1] + f21 * ps, at[2] + f21 * pc * c];
        let past = (s16(line.wrapping_sub(old)).abs() - 0x11C7) as f32 * 1.5;
        let past = past.max(0.0);
        if a.pair != 0 || b.pair != 0 {
            self.rise = (self.rise - 5.0).max(0.0);
        } else if self.rise < past && self.rise < 195.0 {
            self.rise = past.min(self.rise + 15.0);
        } else if past < self.rise {
            self.rise = past.max(self.rise - 5.0);
        }
        eye[1] += self.rise;
        let n = dist(eye, at);
        eye = mix(at, eye, f21 / n);
        // the weight: 0.06 or the most of either's mode +0x168 (0x31A1F0; x 1.6 when both are 0x15; 0.06 in the first 60
        // frames), reached by 0.003 a frame up and 0.002 down (+0x24)
        let by = |v: u16| {
            [(0x15, 0.09), (0x16, 0.09), (0xE, 0.18), (0xF, 0.12), (0x10, 0.09), (0x11, 0.03), (0x12, 0.015)]
                .iter()
                .filter(|e| e.0 == v)
                .map(|e| e.1)
                .fold(0.0f32, f32::max)
        };
        let mut w = by(a.view).max(by(b.view)).max(0.06);
        if a.view == 0x15 && b.view == 0x15 {
            w *= 1.6;
        }
        if self.frames < 60 {
            w = 0.06;
        }
        if self.w < w {
            w = self.w + 0.003;
        } else if w < self.w {
            w = self.w - 0.002;
        }
        self.w = w;
        if placed {
            (self.place, self.at) = (eye, at);
        } else {
            let dd = f21 * w + dist(self.place, self.at) * (1.0 - w);
            let (place, look) = (mix(self.place, eye, w), mix(self.at, at, w));
            self.place = mix(look, place, dd / dist(place, look));
            self.at = look;
        }
        self.frames = (self.frames + 1).min(120);
    }

    /// The yaw while an event camera is shown (0x217D2C..0x217F70: a slot's +0x18, its share past 0.99): the points' line
    /// P1 -> P2 turned by where the shown camera's `eye` stands against P1 seen flat from between the points: 25 degrees
    /// (0x11C7) on P1's screen side `right` (+0x19F), or 90 degrees less that angle when it is 65 to 90 (0x4000 - a;
    /// on the right 0x8000 + those, and past 90 degrees the other way, 0x8000 - 0x11C7).
    fn beside(pa: [f32; 3], pb: [f32; 3], eye: [f32; 3], right: bool) -> u16 {
        let mid = mix(pa, pb, 0.5);
        let flat = |p: [f32; 3]| crate::ik::normalize([p[0] - mid[0], 0.0, p[2] - mid[2], 1.0]);
        let c = crate::ik::dot(flat(pa), flat(eye));
        let a = (c.clamp(-1.0, 1.0).acos() * 65536.0 * 0.5 / std::f32::consts::PI) as i32;
        let near = 1.134_464_f32.cos();
        let off = match (right, c > 0.0) {
            (false, true) if c <= near => 0x4000 - a,
            (false, _) => 0x11C7,
            (true, true) if c <= near => 0xC000 - a,
            (true, true) => 0x91C7,
            (true, false) => 0x6E39,
        };
        let line = 0u16.wrapping_sub(((pb[2] - pa[2]).atan2(pb[0] - pa[0]) * 10430.378) as i32 as u16);
        line.wrapping_add(off as u16)
    }

    /// P1's screen side (0x216E30: its pelvis b13's screen x +0xDA8 at least the opponent's, 0x182A80: the camera's
    /// matrix, the picture's, x / w), by which 0x19DBE0 reads the pad (table 0x30AF10 + 18: on the right, left is
    /// forward).
    fn right((place, at): ([f32; 3], [f32; 3]), a: [f32; 3], b: [f32; 3]) -> bool {
        let ([cx, cy, cz], [lx, ly, lz]) = (place, at);
        let (fx, fy, fz) = (lx - cx, ly - cy, lz - cz);
        let x = |[px, py, pz]: [f32; 3]| {
            let (qx, qy, qz) = (px - cx, py - cy, pz - cz);
            (qz * fx - qx * fz) / (qx * fx + qy * fy + qz * fz)
        };
        x(a) >= x(b)
    }
}

/// The game's rand() (0x2A3178): 0..0x7FFFFFFF.
#[derive(Default)]
struct Rand {
    seed: u32,
}

impl Rand {
    fn rand(&mut self) -> i32 {
        self.seed = self.seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        (self.seed & 0x7FFF_FFFF) as i32
    }
}

/// The event cameras' table ([`crate::cpu::cameras`]): by a fighter's camera code +0x168 its entries `[flags, weight,
/// id with P1's opponent on the left, on the right]`, and the scripted cameras' share tracks.
#[derive(Default, serde::Deserialize)]
struct CameraEvents {
    events: Vec<Vec<[u16; 4]>>,
    #[serde(default)]
    scripts: std::collections::BTreeMap<u16, Vec<[i16; 8]>>,
}

/// No event cameras (the rows of [`command_rows`] and the tests without the table).
static NO_EVENTS: CameraEvents = CameraEvents { events: Vec::new(), scripts: std::collections::BTreeMap::new() };

/// A throw's event camera (OpenKumite's `kumite_sim::t4::EventCamera`, the same rules): the camera manager's slot in
/// mode 3 (0x2CB280 + 0x270, a shot: 0x219B18 / 0x21A198) or 2 (a scripted camera: 0x2192B8 / 0x219398, `script`).
#[derive(Clone, Debug, Default)]
struct EventCamera {
    id: u16,
    flags: u16,
    thrower: usize,
    view: u16,
    pairs: [i16; 2],
    wait: u32,
    frames: u32,
    ending: u32,
    cut: bool,
    turn: i32,
    place: [f32; 3],
    at: [f32; 3],
    fov: f32,
    w: f32,
    /// A scripted camera's motion (id - 30) and its share +0x88 the frame before (+0xB8); its base +0x40 (the partner's
    /// root at its floor) its tracks turn about by `turn` (+0x50).
    script: Option<(u16, f32)>,
    base: [f32; 3],
    /// This frame cut in or out (0x2178E0): the fight camera starts again next frame.
    restart: bool,
}

/// The shots' kinds by id % 15 (0x31A268): the low nibble the eye's height rule, the next the side.
const SHOTS: [u8; 15] = [0, 1, 0x10, 0x20, 0x21, 2, 3, 0x12, 0x22, 0x23, 4, 5, 0x14, 0x24, 0x25];

/// The fight camera's field of view (degrees across).
const FIGHT_FOV: f32 = 50.0;

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// 0x21D5B0: `a` to `b` by `t` (0..1) on half a cosine.
fn ease(t: f32, a: f32, b: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    (b - a) * 0.5 * (1.0 - (t * PI + FRAC_PI_2).sin()) + a
}

/// 0x21E320 with its distance kept: `from` toward `to` by `k` (places, look-ats, fields of view), the place then put
/// at the eased distance from the eased look-at.
fn blend(from: ([f32; 3], [f32; 3], f32), to: ([f32; 3], [f32; 3], f32), k: f32) -> ([f32; 3], [f32; 3], f32) {
    let (p, a) = (mix(from.0, to.0, k), mix(from.1, to.1, k));
    let d = dist3(to.0, to.1) * k + dist3(from.0, from.1) * (1.0 - k);
    let n = crate::ik::normalize([p[0] - a[0], p[1] - a[1], p[2] - a[2], 0.0]);
    ([a[0] + n[0] * d, a[1] + n[1] * d, a[2] + n[2] * d], a, from.2 + (to.2 - from.2) * k)
}

/// 0x21EC50: the eye's distance that shows both points `a`, `b` (each 500 mm further out from `at`) seen from `eye`
/// toward `at`: their screen span (x 1/16) 270 units wide or 100 high in 4 m, within 4..100 m.
fn far(a: [f32; 3], b: [f32; 3], at: [f32; 3], eye: [f32; 3]) -> f32 {
    use crate::ik::{cross, dot, normalize};
    let out = |p: [f32; 3]| {
        let (dx, dz) = (p[0] - at[0], p[2] - at[2]);
        let n = (dx * dx + dz * dz).sqrt();
        if n > 0.0 { [p[0] + dx / n * 500.0, p[1], p[2] + dz / n * 500.0] } else { p }
    };
    let f = normalize([at[0] - eye[0], at[1] - eye[1], at[2] - eye[2], 0.0]);
    let x = normalize(cross([0.0, -1.0, 0.0, 0.0], f));
    let y = cross(f, x);
    let seen = |p: [f32; 3]| {
        let q = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2], 0.0];
        [(dot(x, q) * 0.0625) as i32, (dot(y, q) * 0.0625) as i32]
    };
    let (sa, sb) = (seen(out(a)), seen(out(b)));
    let w = ((sb[0] - sa[0]).abs() as f32 * 4000.0 / 270.0 + 1120.0).max((sb[1] - sa[1]).abs() as f32 * 4000.0 / 100.0);
    w.clamp(4000.0, 100000.0)
}

/// 0x1C3000: no throw damage of my move (its timed commands 0x8022-0x8025) still to come by its frame +0x94, the way
/// its motion plays (+0x14A); true out of a throw (+0x14C 0).
fn damage_done(f: &Fighter) -> bool {
    let Some(first) = f.l.mv(f.mv, 9).filter(|&j| j != u32::MAX) else { return true };
    f.pair == 0
        || !(first as usize..)
            .map_while(|j| f.l.rec(7, j, 8))
            .map(|o| [0, 2].map(|k| f.l.h(o + k).unwrap_or(0)))
            .take_while(|&[w, _]| w != 0)
            .any(|[w, c]| {
                (0x8022..=0x8025).contains(&c)
                    && if f.dir >= 0 { f.frame < u32::from(w) } else { u32::from(w) < f.frame }
            })
}

impl EventCamera {
    /// The director's throw rule (0x21F998 from 0x21FBA4, each frame no event camera runs or the one running ends): the
    /// thrower (+0x14C > 0) at a camera code of 1 or 4 and more (0x17 none), while either has a throw damage to come,
    /// picks an entry of its code's by weight (0x21F6D0, rand() 0x2A3178; none: id 0) and the id by its own screen
    /// side (0x21F924: the thrower's +0x19F; on the left flags 0x100 / 0x200 cleared); ids under 30 are this camera's shots (0x21F1D8
    /// type 3 -> 0x219B18: 15 frames to the shot with flag 4), the others scripted cameras (type 2 -> 0x2192B8).
    /// shortcut: the director's other events (types 4 and 5: codes 4-0xD, the near, far and wall cameras) and the
    /// entries' floor tests (flags 0x10 / 0x20, 0x18A228) are left out; upgrade with their banks and the floors.
    fn pick(f: &Fight, rand: &mut Rand, picks: &mut std::collections::VecDeque<usize>) -> Option<Self> {
        if f.p.iter().any(|p| (0xA..=0xD).contains(&p.view)) {
            return None;
        }
        let t = usize::from(f.side(1).0.pair > 0);
        let (s, o) = f.side(t);
        if s.pair <= 0 {
            return None;
        }
        if matches!(s.view, 0 | 2 | 3 | 0x17) || s.view >= 0xD6 || damage_done(o) && damage_done(s) {
            return None;
        }
        let entries = f.events.events.get(usize::from(s.view)).map_or(&[][..], Vec::as_slice);
        let e = if entries.is_empty() {
            [0; 4]
        } else if let Some(k) = picks.pop_front() {
            entries.get(k).copied()?
        } else {
            let r = rand.rand() as f32 * (1.0 / 2_147_483_648.0) * entries.iter().map(|e| f32::from(e[1])).sum::<f32>();
            let mut acc = 0.0;
            entries.iter().copied().find(|e| {
                acc += f32::from(e[1]);
                r < acc
            })?
        };
        let (flags, id) = if s.screen { (e[0], e[3]) } else { (e[0] & 0xFCFF, e[2]) };
        let script = (id >= 30).then_some((id - 30, 0.0));
        if script.is_some_and(|(k, _)| !f.events.scripts.contains_key(&k)) {
            return None;
        }
        let wait = if flags & 4 != 0 { 15 } else { 0 };
        // (0x2192B8: the partner's root at its floor, its facing turned)
        let base = [o.root[0], o.y + o.ground(o.hips), o.root[1]];
        let turn = i32::from(0x4000u16.wrapping_sub(o.facing));
        Some(Self {
            id,
            flags,
            thrower: t,
            view: s.view,
            pairs: [f.p[0].pair, f.p[1].pair],
            wait,
            script,
            base,
            turn,
            ..Self::default()
        })
    }

    /// The shot (0x219BB0) of thrower `s` with `o`: the look-at between their points (0x21EBC0), 3 m off it at the
    /// line's turn (0x21EF00) turned by the shot's side and a random 28-69 degrees (20-30 with flag 8), the eye's height
    /// by its kind, the field of view 41-44 (+5 with flag 8); a cut (id 15 on, +0x20) unless it looks within acos 0.705
    /// of the camera `shown` or the thrower's count is past 1.
    fn shot(&mut self, s: &Fighter, o: &Fighter, shown: ([f32; 3], [f32; 3]), rand: &mut Rand) {
        const R: f32 = 1.0 / 2_147_483_648.0;
        let (ps, po) = (Camera::point(s), Camera::point(o));
        self.turn = i32::from(0u16.wrapping_sub(((po[2] - ps[2]).atan2(po[0] - ps[0]) * 10430.378) as i32 as u16));
        self.cut = self.id >= 15;
        let kind = SHOTS.get(usize::from(self.id % 15)).copied().unwrap_or(0);
        self.fov = rand.rand() as f32 * R * -3.0 + 44.0 + if self.flags & 8 != 0 { 5.0 } else { 0.0 };
        self.at = mix(ps, po, 0.5);
        let (k, plus) = if self.flags & 8 != 0 { (10.0, 20.0) } else { (41.0, 28.0) };
        let a = rand.rand() as f32 * R * k + plus;
        let odd = (a as i32) & 1 != 0;
        let deg = match (s.screen, kind >> 4) {
            (false, 0) => Some(90.0 - a),
            (false, 1) => Some(if odd { a } else { -a }),
            (false, 2) => Some(270.0 + a),
            (true, 0) => Some(90.0 + a),
            (true, 1) => Some(180.0 + if odd { a } else { -a }),
            (true, 2) => Some(270.0 - a),
            _ => None,
        };
        if let Some(d) = deg {
            self.turn += (d * 65536.0 / 360.0) as i32;
        }
        let (sn, cs) = (f32::from(self.turn as u16 as i16) * std::f32::consts::TAU / 65536.0).sin_cos();
        self.place = [self.at[0] + sn * 3000.0, self.at[1], self.at[2] + cs * 3000.0];
        let mut r = || rand.rand() as f32 * R;
        self.place[1] += match kind & 0xF {
            0 => r() * 400.0 - 200.0,
            2 => -(r() * 1000.0 + 500.0),
            3 => -(r() * 300.0 + 200.0),
            4 => r() * 1800.0 + 1000.0,
            5 => r() * 800.0 + 200.0,
            _ => 0.0,
        };
        let dir = |p: [f32; 3], a: [f32; 3]| crate::ik::normalize([a[0] - p[0], a[1] - p[1], a[2] - p[2], 0.0]);
        if self.cut && (crate::ik::dot(dir(shown.0, shown.1), dir(self.place, self.at)) > 0.705 || s.pair >= 2) {
            self.cut = false;
        }
    }

    /// One frame of 0x21A198 (a shot) or 0x219398 (a scripted camera); false when it is over. A shot: 16 frames to the
    /// shot (at once when neither is in a throw, a camera code or a throw damage to come), then each frame its share
    /// eased in over 45 frames (at once with a cut, 0x2178E0 starting the fight camera again) and out over 50 once it
    /// ends; the look-at between the points by their distances from its place before (0x21EAB0; the shot's first frame
    /// halfway), the eye at the fight camera's distance (0x21EC50) along its view before seen flat, 200 over the floor
    /// (0x21E6E8), all eased 0.35 (0.7 drawing back) toward that (0x21E320). A scripted camera: its share 1 - track 3's
    /// x / 8000 at its frame +0x08 (one a frame, over at its motion's last), out over 60 once it ends; a share that
    /// jumps past 0.99 from under 0.01, or back, starts the fight camera again (0x21986C -> 0x2178E0). Either ends (+0x1C)
    /// when the thrower's throw or camera code is over and the points stand past 600 mm apart flat (shots), when the
    /// counts stepped on (0x218EC0) or the code changed; a shot at once when the throw turned round (0x218E58), a
    /// scripted camera then ends too (0x219A38), or after its end with neither in a throw.
    /// A scripted camera on its first frame with the thrower's count past 1 that looks the fight camera's way eases in
    /// over 60 frames (+0x20).
    /// shortcut: the floor is the fight camera's eye's, and a scripted camera's picture is left out; upgrade with tracks
    /// 0-2
    fn step(&mut self, f: &Fight, rand: &mut Rand) -> bool {
        let (a, b) = (&f.p[0], &f.p[1]);
        let s7 = if self.pairs[1] > 0 {
            Some(1)
        } else if self.pairs[0] > 0 {
            Some(0)
        } else {
            None
        };
        let turned = self.pairs[0] > 0 && a.pair < 0 && self.pairs[1] < 0 && b.pair > 0
            || self.pairs[0] < 0 && a.pair > 0 && self.pairs[1] > 0 && b.pair < 0;
        if let Some((k, before)) = self.script {
            let track = f.events.scripts.get(&k).map_or(&[][..], Vec::as_slice);
            let v = track.get(self.frames as usize).or(track.last()).copied().unwrap_or_default();
            // (0x219398: the partner's root and facing again while it is in the throw; tracks 0 / 1 x 2.5, x / z turned
            // over by flags 0x100 / 0x200, about the base by +0x50; flag 0x80 without 0x40 looks between the points by
            // their distances, the partner's code 1 halfway to there; the field of view track 2 x 0.95 / 100)
            let o = f.side(s7.unwrap_or(self.thrower)).1;
            if o.pair != 0 {
                (self.base[0], self.base[2], self.turn) =
                    (o.root[0], o.root[1], i32::from(0x4000u16.wrapping_sub(o.facing)));
            }
            let (sn, cs) = (f32::from(self.turn as u16 as i16) * std::f32::consts::TAU / 65536.0).sin_cos();
            let at_base = |t: &[i16]| {
                let g = |i: usize| f32::from(t.get(i).copied().unwrap_or(0)) * 2.5;
                let (x, z) = (
                    if self.flags & 0x100 != 0 { -g(0) } else { g(0) },
                    if self.flags & 0x200 != 0 { -g(2) } else { g(2) },
                );
                [self.base[0] + x * cs - z * sn, self.base[1] + g(1), self.base[2] + x * sn + z * cs]
            };
            self.place = at_base(&v[0..3]);
            let (pa, pb) = (Camera::point(a), Camera::point(b));
            let between = || {
                let (da, db) = (dist3(pa, self.place), dist3(pb, self.place));
                mix(pa, pb, da / (da + db))
            };
            self.at = if self.flags & 0x80 != 0 && self.flags & 0x40 == 0 {
                between()
            } else if o.view == 1 {
                mix(at_base(&v[3..6]), between(), 0.5)
            } else {
                at_base(&v[3..6])
            };
            self.fov = f32::from(v[6]) * 0.95 * 0.01;
            let mut share = 1.0 - f32::from(v[7]) * 0.000_125;
            // (0x219710: on its first frame with the thrower's count past 1, a camera looking the fight camera's way
            // (+0x20) eases in over 60 frames)
            if self.frames == 0 && s7.is_some_and(|t| f.side(t).0.pair >= 2) {
                let dir = |p: [f32; 3], a: [f32; 3]| crate::ik::normalize([a[0] - p[0], a[1] - p[1], a[2] - p[2], 0.0]);
                self.cut = crate::ik::dot(dir(self.place, self.at), dir(f.cam.place, f.cam.at)) > 0.0;
            }
            if self.cut && self.frames < 60 {
                share *= self.frames as f32 / 60.0;
            }
            if self.ending != 0 {
                share *= 1.0 - self.ending as f32 / 60.0;
            }
            self.restart = share > 0.99 && before < 0.01 || share < 0.01 && before > 0.99;
            (self.script, self.w) = (Some((k, share)), share);
            self.frames += 1;
            if self.ending != 0 {
                self.ending += 1;
                return self.ending < 0x3D;
            }
            let stepped = |d: i16| self.pairs[0] == a.pair + d && self.pairs[1] == b.pair - d;
            if turned
                || s7.is_some_and(|t| {
                    let code = f.side(t).0.view;
                    (stepped(-1) || stepped(1)) && code != 2 || code != self.view && code >= 4
                })
            {
                self.ending = 1;
            }
            return (self.frames as usize) < track.len();
        }
        if self.wait < 16 {
            self.wait += 1;
            if a.view == 0 && b.view == 0 && a.pair == 0 && b.pair == 0 && damage_done(a) && damage_done(b) {
                self.wait = 16;
            }
            if turned {
                return false;
            }
            if self.wait == 16 {
                let t = s7.unwrap_or(self.thrower);
                let (s, o) = f.side(t);
                self.shot(s, o, f.camera(), rand);
                self.restart = self.cut;
            }
            return true;
        }
        let t = self.frames as f32;
        let came = if self.cut || t >= 45.0 { 1.0 } else { ease(t / 45.0, 0.0, 1.0) };
        self.w = if self.ending == 0 {
            came
        } else {
            (if t >= 45.0 { 1.0 } else { came }) * ease(self.ending as f32 / 50.0, 1.0, 0.0)
        };
        if self.ending != 0 {
            self.ending += 1;
            if self.ending >= 50 {
                if a.pair == 0 && b.pair == 0 {
                    return false;
                }
                self.w = 0.0;
            }
        }
        let (pa, pb) = (Camera::point(a), Camera::point(b));
        let at = if self.frames != 0 {
            let (da, db) = (dist3(pa, self.place), dist3(pb, self.place));
            mix(pa, pb, da / (da + db))
        } else {
            mix(pa, pb, 0.5)
        };
        let d = far(pa, pb, at, self.place);
        let v = [self.place[0] - self.at[0], self.place[2] - self.at[2]];
        let n = (v[0] * v[0] + v[1] * v[1]).sqrt().max(f32::MIN_POSITIVE);
        let mut place = [at[0] + v[0] / n * d, at[1] + self.place[1] - self.at[1], at[2] + v[1] / n * d];
        place[1] = place[1].max(f.cam.eye_floor + 200.0);
        let to = (place, at, self.fov);
        let k = if dist3(self.place, self.at) < dist3(place, at) { 0.7 } else { 0.35 };
        (self.place, self.at, self.fov) =
            if self.frames != 0 { blend((self.place, self.at, self.fov), to, k) } else { to };
        self.frames += 1;
        if self.ending == 0 {
            let both = damage_done(a) && damage_done(b);
            let over = match s7 {
                Some(k) if f.side(k).0.pair == 0 => true,
                Some(k) => matches!(f.side(k).0.view, 0 | 3) || both && f.side(k).0.view != 0x4E,
                // (0x21A644 reads +0x168 of no fighter: taken as 0)
                None => true,
            };
            // (+0x3C: the points apart flat, 0x21E210)
            if over && (pa[0] - pb[0]).hypot(pa[2] - pb[2]) > 600.0 {
                self.ending = 1;
            }
            let stepped = |d: i16| self.pairs[0] == a.pair + d && self.pairs[1] == b.pair - d;
            let Some(k) = s7 else { return true };
            let code = f.side(k).0.view;
            if (stepped(-1) || stepped(1)) && code != 2 || code != self.view && code >= 4 {
                self.ending = 1;
            }
        }
        true
    }

    /// The picture over the fight camera's `under` (place, look-at, field of view): eased toward its own by its share.
    fn over(&self, under: ([f32; 3], [f32; 3], f32)) -> ([f32; 3], [f32; 3], f32) {
        if self.script.is_none() && (self.wait < 16 || self.frames == 0) {
            return under;
        }
        blend(under, (self.place, self.at, self.fov), self.w)
    }
}

impl<'a> Fight<'a> {
    /// Fighter `k` (0 P1, else P2) and the other.
    fn side(&self, k: usize) -> (&Fighter<'a>, &Fighter<'a>) {
        let [a, b] = &self.p;
        if k == 0 { (a, b) } else { (b, a) }
    }

    /// The camera's place and the point it looks at: the fight camera's under an event camera's share.
    fn camera(&self) -> ([f32; 3], [f32; 3]) {
        let fight = (self.cam.place, self.cam.at, FIGHT_FOV);
        let (place, at, _) = self.event.as_ref().map_or(fight, |e| e.over(fight));
        (place, at)
    }

    /// The camera manager's event slot a frame (0x21EFC0: the slot's mode, then the director 0x21F998 while none runs
    /// or it ends); a cut starts the fight camera again next frame.
    /// shortcut: one slot (the PS2 keeps three, the older fading out under the newer)
    fn events(&mut self) {
        let (mut rand, mut picks) = (std::mem::take(&mut self.rand), std::mem::take(&mut self.picks));
        let mut ev = self.event.take();
        if let Some(e) = ev.as_mut() {
            let on = e.step(self, &mut rand);
            self.cam.cut |= std::mem::take(&mut e.restart);
            if !on {
                ev = None;
            }
        }
        if ev.as_ref().is_none_or(|e| e.ending != 0)
            && let Some(n) = EventCamera::pick(self, &mut rand, &mut picks)
        {
            ev = Some(n);
        }
        // (a scripted camera running places the fight camera at once each frame, 0x217D58)
        self.cam.cut |= ev.as_ref().is_some_and(|e| e.script.is_some());
        (self.event, self.rand, self.picks) = (ev, rand, picks);
    }
}

impl<'a> Fight<'a> {
    /// P1 and the dummy in the stance at `frame` (practice restarts both), `dist` mm apart, face to face.
    fn new(l: &'a List, character: u16, shape: [&'a Shape<'a>; 2], start: (u32, i32)) -> Self {
        Self::on(l, character, shape, start, None)
    }

    /// As `new`, P1's root at `at` (x, z) on arena `floor`, the dummy's root `dist` ahead of it along `facing`, each
    /// facing that way (the dummy back) turned by `turn` (+0x0E: practice keeps the facings the stance drifted to, Lei's
    /// 119 1019 units apart). `shape` is each player's model: practice gives P1 the slot's second costume (slot + 1: its
    /// own heel / toe helpers 23-26).
    fn on(
        l: &'a List,
        character: u16,
        shape: [&'a Shape<'a>; 2],
        (frame, dist): (u32, i32),
        floor: Option<(&'a crate::ik::Floor, [f32; 2], u16, [u16; 2])>,
    ) -> Self {
        let (at, facing, turn) = floor.map_or(([0.0; 2], 0, [0; 2]), |f| (f.1, f.2, f.3));
        let mut a = Fighter::new(l, character, shape[0], frame, facing.wrapping_add(turn[0]));
        a.pad = true;
        let mut b = Fighter::new(l, character, shape[1], frame, facing.wrapping_add(0x8000).wrapping_add(turn[1]));
        if floor.is_some() {
            a.root = at;
            a.pose();
            a.blend.mode = 0;
        }
        let ahead = crate::fight::turn([0.0, dist as f32], facing);
        // on an arena the traces give P1's root and the roots' distance along its facing (re/trace4.py `place`); else
        // the hips' distance +0x20C straight ahead
        b.root = if floor.is_some() {
            [a.root[0] + ahead[0], a.root[1] + ahead[1]]
        } else {
            [a.hips[0] + ahead[0] - b.hips[0], a.hips[2] + ahead[1] - b.hips[2]]
        };
        b.pose();
        b.blend.mode = 0;
        // (posed again on the floor from the first frame on, so that the first frame's hips copy, which the push-out weighs
        // by, is on it too; over the stance's last 64 frames, as the look-at's body turn eases 1/16 a frame)
        (a.floor, b.floor) = (floor.map(|f| f.0), floor.map(|f| f.0));
        let at = |f: &Fighter, k: u32| {
            let n = f.len(f.mv).max(1);
            (f.frame + n * 64 - 1 - k) % n + 1
        };
        let settle = |f: &mut Fighter, k: u32, head: [f32; 3]| {
            let (fr, clock) = (f.frame, f.clock[0]);
            (f.frame, f.opp_head) = (at(f, k), head);
            f.clock[0] = f.frame as i32 * 0x1000;
            f.pose();
            (f.frame, f.clock[0], f.blend.mode) = (fr, clock, 0);
        };
        // (the camera from practice's restart, 62 frames before the row: +0x48)
        let mut cam = Camera { w: 0.06, ..Camera::default() };
        for k in (0..64).rev() {
            settle(&mut a, k, b.bone(3));
            settle(&mut b, k, a.bone(3));
            if k < 62 {
                cam.step(&a, &b, k == 61, None);
            }
        }
        Fight {
            p: [a, b],
            count: 0,
            hits: Vec::new(),
            dummy: 0,
            p2_pad: None,
            cam,
            events: &NO_EVENTS,
            event: None,
            rand: Rand::default(),
            picks: std::collections::VecDeque::new(),
        }
    }

    /// Row `name` / `command` as `pads` play, then `tail` frames without input: the moves P1 entered while `pads` play
    /// (the stance left out), the moves that hit, the frames.
    fn play(mut self, pads: &[u16], tail: usize, name: String, command: String) -> Row {
        let (mut out, mut frames) = (Vec::new(), Vec::new());
        let [first, _] = &self.p;
        let stance = first.l.alias(1);
        let mut prev = pads.first().copied().unwrap_or(0);
        self.walks(prev, 0);
        for k in 1..=pads.len() + tail {
            let pad = pads.get(k).copied().unwrap_or(0);
            let before = self.p[0].mv;
            self.frame(pad, prev);
            prev = pad;
            let [a, b] = &self.p;
            if a.mv != before && a.mv != stance && k <= pads.len() {
                out.push(a.describe(a.mv));
            }
            frames.push((a.mv, b.mv, a.dist));
            if std::env::var("T4_DBGF").is_ok_and(|n| n == name) {
                eprintln!(
                    "F {k} {:?} {}@{} {}@{} root {:.0} {:.0} / {:.0} {:.0} hips {:.0} {:.0} {:.0} / {:.0} {:.0} {:.0} y {:.0} {:.0}",
                    (a.off, a.yaw, a.to, a.screen),
                    a.mv,
                    a.frame,
                    b.mv,
                    b.frame,
                    a.root[0],
                    a.root[1],
                    b.root[0],
                    b.root[1],
                    a.hips[0],
                    a.hips[1],
                    a.hips[2],
                    b.hips[0],
                    b.hips[1],
                    b.hips[2],
                    a.y,
                    b.y
                );
            }
        }
        Row {
            name,
            command,
            moves: out,
            hits: self.hits,
            frames,
            demo: pads.to_vec(),
            pick: 0,
            plays: Vec::new(),
            inputs: Vec::new(),
        }
    }

    /// One game frame (0x19ABE0): the volumes' starts (0x1B4DB8), the move steps (0x1A6B50), the timed effects, the
    /// updates and poses, the sim, then the walks with `pad` (P1's) leave the entries the next frame takes.
    fn frame(&mut self, pad: u16, prev: u16) {
        self.count = self.count.wrapping_add(1);
        // a throw (0x1A6B50): a due class 0x1800 entry (a chain throw's: the motion's end entry) first gives the partner the
        // reaction move (+0x34) of the throw move's hit record, by an entry of class 0x1ED6 at frame 1 (0x1A19B8) that its
        // move step takes before its own (King 133's dummy: 1070, not its 1068's end entry first), and the partner's move
        // step runs before the thrower's
        let due = self.p.each_ref().map(Fighter::throw_due);
        let places =
            self.p.each_ref().map(|f| (f.hips, (f.root, f.anchor, f.facing, f.pair, f.yaw, f.taken(f.throw_due()))));
        let thrower = due.iter().position(Option::is_some);
        for i in if thrower == Some(0) { [1, 0] } else { [0, 1] } {
            let [a, b] = &mut self.p;
            let (f, o) = if i == 0 { (a, b) } else { (b, a) };
            (f.opp_hips, f.opp_place) = places.get(1 - i).copied().unwrap_or_default();
            // (the thrower sees its partner as the partner's step left it)
            if thrower == Some(i) {
                f.opp_place = (o.root, o.anchor, o.facing, o.pair, o.yaw, o.taken(None));
            }
            f.start_points();
            let to = due.get(1 - i).copied().flatten().unwrap_or(0);
            let throw = (thrower == Some(1 - i)).then(|| o.l.hit_record(to, |c, p| o.test(c, p))).flatten();
            f.advance(throw.and_then(|h| o.l.rec(0, h.1 as usize, 80)).and_then(|r| o.l.h(r + 0x34)));
        }
        // the updates (0x1B0E78: P1's, then the dummy's, which reads P1's hips as P1's update moved them); then each
        // pose (0x197FF0)
        let opp = self.p.each_ref().map(|f| (f.hips, f.ik.ground[0]));
        for i in 0..2 {
            let (head, evade) = self.p.get(1 - i).map_or(([0.0; 3], 0), |o| (o.bone(3), o.evade));
            let moved = self.p.first().map(|a| a.before).filter(|_| i == 1);
            let Some(f) = self.p.get_mut(i) else { continue };
            (f.opp_head, f.opp_evade) = (head, evade);
            let (hips, drop) = opp.get(1 - i).copied().unwrap_or_default();
            let hips = moved.unwrap_or(hips);
            f.opp_drop = drop;
            // (0x1A58E0 clears +0x25E before the timed effects)
            f.no_push = false;
            f.timed_effects();
            f.update(hips);
        }
        let [a, b] = &mut self.p;
        give(a, b);
        give(b, a);
        // (0x197FF0 -> 0x1A6430 after both poses) a fighter whose move step switched moves takes the new move's wall
        // entries at once (0x1A1C28 -> 0x1A09D8: the entries whose list has 0x76, by this pose's contacts): due at frame
        // 1, the move step, its timed effects, the update and the pose again; then the walls move the roots and the hips
        // (0x1B8F00)
        // shortcut: a walk that took only class 0x2400 entries poses again without a step (0x1A1C28 returns 2); left out
        let hips = self.p.each_ref().map(|f| f.hips);
        for (f, opp) in self.p.iter_mut().zip(hips.into_iter().rev()) {
            if !f.switched {
                continue;
            }
            if let Some((to, opt, _)) = f.walk_list(f.mv, f.frame, false, true) {
                f.frame = 1;
                f.take(to, opt, 1);
                f.timed_effects();
                f.update(opp);
            }
        }
        let [a, b] = &mut self.p;
        give(a, b);
        give(b, a);
        // (0x1B8F00) a pair, a throw's (+0x14C) with both +0x188 or either's +0x193, both move by the larger correction
        if (a.pair != 0 || b.pair != 0) && a.with_pair.0 && b.with_pair.0 || a.with_pair.1 || b.with_pair.1 {
            let len = |o: [f32; 2]| o[0] * o[0] + o[1] * o[1];
            let o = if len(b.wall_off) < len(a.wall_off) { a.wall_off } else { b.wall_off };
            (a.wall_off, b.wall_off) = (o, o);
        }
        for f in &mut self.p {
            let o = std::mem::take(&mut f.wall_off);
            f.root = [f.root[0] + o[0], f.root[1] + o[1]];
            f.hips = [f.hips[0] + o[0], f.hips[1], f.hips[2] + o[1]];
            // (the body with them: PCSX2's push-out spheres +0x4B4 are where the walls held the body)
            f.bones.iter_mut().for_each(|b| (b[0], b[2]) = (b[0] + o[0], b[2] + o[1]));
            f.mats.iter_mut().for_each(|m| (m[3][0], m[3][2]) = (m[3][0] + o[0], m[3][2] + o[1]));
        }
        // 0x1B0FE0: the hips' rise since the last frame (+0x644)
        for f in &mut self.p {
            (f.rise, f.was_y) = (f.hips[1] - f.was_y, f.hips[1]);
        }
        // 0x1A4FA0, 0x1B4E40, the push-out 0x1A59A0
        let [a, b] = &mut self.p;
        let d = ((a.hips[0] - b.hips[0]).powi(2) + (a.hips[2] - b.hips[2]).powi(2)).sqrt();
        (a.dist, b.dist) = (d, d);
        (a.opp_side, b.opp_side) = (b.side, a.side);
        (a.opp_state, b.opp_state) = (b.state(), a.state());
        (a.opp_act, b.opp_act) = (b.act(), a.act());
        a.see(b);
        b.see(a);
        a.end_points();
        b.end_points();
        let attacking = [&*a, &*b].iter().all(|f| f.l.mv(f.mv, 12).unwrap_or(0) & 0xFF != 0);
        // (none while either's +0x25E: the effect 0x56, or a throw's +0x14C)
        let push = if [&*a, &*b].iter().any(|f| f.no_push || f.thrown) {
            ([0.0; 2], [0.0; 2])
        } else {
            crate::fight::push_out(&a.body(), &b.body(), attacking)
        };
        for (f, p) in [(&mut *a, push.0), (&mut *b, push.1)] {
            f.pushed = p != [0.0; 2];
            f.root = [f.root[0] + p[0], f.root[1] + p[1]];
            f.hips = [f.hips[0] + p[0], f.hips[1], f.hips[2] + p[1]];
        }
        // (the particles' frame: before the hit test, as PCSX2's mist hits)
        self.p.iter_mut().for_each(Fighter::mist_step);
        // 0x1A6DD8 clears last frame's hit flags; the hit test per pair 0x1A6F80 -> 0x1A5C08, the hit record 0x1A4458
        // and the reaction 0x1A2368
        for f in &mut self.p {
            (f.struck_now, f.strong, f.reversal) = (false, false, 0);
        }
        let first = self.hits.len();
        for i in [0, 1] {
            let [a, b] = &mut self.p;
            let (s, o) = if i == 0 { (a, b) } else { (b, a) };
            if s.done || !touches(s, o) {
                continue;
            }
            (s.hit, s.done) = (true, true);
            let (counter, state) = (o.counter, o.state());
            let pass =
                |c: u16, p: u16| if matches!(c, 0xE8 | 0xE9) { counter || state & 0x400 != 0 } else { s.test(c, p) };
            let Some((damage, rx, counter_record)) = s.l.hit_record(s.mv, pass) else { continue };
            s.dmg = damage & 0x3FFF;
            // shortcut: a grab (0x4000) puts the partner in the throw's move (classes 2-0x17): left to the throws
            if damage == 0x4000 {
                continue;
            }
            // (0x1A63B8 -> 0x1A1AE0, after the hit tests, before the reactions and the damage) the defender's parry or
            // reversal: the first entry of its move with a code 0xEB-0x7FFF at its frame (0x1A0888) waits as its entry
            // and cancels the hit (+0x254 .. and my +0x258, 0x1A4DD8)
            // (each hit's defender walks at its hit, not both after all hit tests: the same, as no move parries while it
            // attacks, `no_parry_while_attacking`)
            o.att = Some(Att {
                level: s.level,
                no_parry: s.no_parry,
                off: s.off,
                limbs: s.l.mv(s.mv, 11).unwrap_or(0),
                id: s.l.mv(s.mv, 5).unwrap_or(0) & 0xFFFF,
                dmg: s.dmg,
            });
            let parry = o.walk_list(o.mv, o.frame, false, false);
            o.att = None;
            if parry.is_some() {
                (o.pend, o.pend_end, s.hit) = (parry, None, false);
                continue;
            }
            // the damage 0x1A4A18 (slot flags 0x1A48F8): guarded (+0x29) when the defender's +0x156 has a bit of my +0x154
            // and it faces me (+0x82 < 0x4000: the rows are face to face), chip (+0x2A: global 0x35A46C or my +0x2C8)
            // d / 10 + 2, else nothing; the defender inside its counter window (+0x261) or with +0xC8 & 0x400 takes 80 %
            // (+0x2E), 40 % after a class 0x2000 entry (+0x15A); the 1.5 of +0x2D is never set by 0x1A48F8
            // shortcut: chip (practice: 0) is left out
            let d = damage & 0x3FFF;
            let guarded = (o.guard | o.guards()) & s.level != 0;
            s.blocked = guarded;
            // (0x1A48F8 +0x2C -> +0x25A: the defender in its attack's start-up, or either one's +0x2C8; 0x1A4A18 then deals
            // d x 12 / 10 + 3 / 10 of the defender's own damage, that x 3 / 10 by its frame over its first active one (or
            // the frame past it) without a +0x2C8: DIV1 at 0x1A4B64)
            let act = o.l.mv(o.mv, 12).unwrap_or(0) & 0xFF;
            let own = o.dmg;
            let strong = !guarded && (own != 0 && o.frame < act || o.nog > 0 || s.nog > 0);
            let d = if strong {
                let fr = if act == 0 || act < o.frame { o.frame } else { act };
                let b = own * 3 / 10;
                d * 12 / 10 + if o.nog > 0 || s.nog > 0 { b } else { b * 3 / 10 * o.frame / fr.max(1) }
            } else {
                d
            };
            let k = if o.juggle != 0 { 40 } else { 80 };
            let dealt = if guarded {
                0
            } else if counter || state & 0x400 != 0 {
                d * k / 100
            } else {
                d
            };
            if i == 0 {
                self.hits.push((s.mv, dealt, s.level));
            }
            let rec = s.l.rec(0, rx as usize, 80).and_then(|r| s.l.0.get(r..r + 80)).unwrap_or_default();
            if !guarded && d != 0 {
                (s.nog, o.nog) = (0, 0);
            }
            o.strong = strong;
            let react = [0, 1, 2, 3].map(|side| {
                crate::fight::reaction(rec, guarded, strong, counter, state, side, counter_record)
                    .map(|(r, class)| (u32::from(r), u32::from(class)))
            });
            // (a launch's inputs: the slot's damage +0x286, the attack's rise +0x690)
            o.struck_by = dealt as i16;
            o.swing = s.attack[0][4] - s.attack[0][1];
            o.counter_rec = counter_record;
            o.react = Some(react);
            o.rec = rx as usize;
            (o.struck, o.struck_now) = (true, true);
        }
        // a throw's damage (0x1A5F68 -> 0x1A4880): my own (kind 2) less what heals me (3), as a partner the thrower's kind 1;
        // an amount of 0 is +0x152
        for i in [0, 1] {
            let [a, b] = &self.p;
            let (s, o) = if i == 0 { (a, b) } else { (b, a) };
            let amount = |f: &Fighter| if f.throw_dmg.1 != 0 { u32::from(f.throw_dmg.1) } else { f.dmg };
            let mut d = match s.throw_dmg.0 {
                2 => amount(s) as i32,
                3 => -(amount(s) as i32),
                _ => 0,
            };
            if s.thrown && o.throw_dmg.0 == 1 {
                d += amount(o) as i32;
            }
            // (the practice HUD counts P2's, with P1's hit level +0x154: a throw move's 0x800)
            if i == 1 && d > 0 {
                self.hits.push((a.mv, d as u32, a.level));
            }
        }
        // (the HUD's total +0x2AFF94 steps once a frame: a hit and a throw damage of one frame are one entry, Lee 83's
        // 273 dealing 8 as its dummy's 1007 takes its own 4 shows 12)
        if let Some(d) = self.hits.get(first + 1..).map(|h| h.iter().map(|h| h.1).sum::<u32>()) {
            self.hits.truncate(first + 1);
            if let Some(h) = self.hits.get_mut(first) {
                h.1 += d;
            }
        }
        self.walks(pad, prev);
    }

    /// The input (0x197F28: the dummy's pad) and the walks of the frame's end (0x1A6970) with P1's `pad`; before a
    /// row's first frame, the walks of the frame before it.
    fn walks(&mut self, pad: u16, prev: u16) {
        // the practice dummy's pad (0x19F704 -> 0x19E960): down (+0xC8 & 4) it holds up, which gets it up; by default
        // (behaviour 4) only in a move it entered by its own end destination (+0x15C = move +0x10: it lies there); on
        // STAND GUARD (behaviour 5) it holds back from the frame before my attack's first active one (two before for my
        // moves +0x14 0x250B, 0x2565, 0x61CC) to its last, when my hit level +0x154 has 0x10
        // shortcut: STAND GUARD is told by the dummy's +0x156 (0x10) left on for the whole row; upgrade with its guard
        // moves' +0xC8
        let [a, b] = &self.p;
        let act = a.l.mv(a.mv, 12).unwrap_or(0);
        let (first, last, f) = (act & 0xFF, act >> 8 & 0xFF, a.frame);
        let early = u32::from(matches!(a.l.mv(a.mv, 5).unwrap_or(0) & 0xFFFF, 0x250B | 0x2565 | 0x61CC));
        let back = first != 0 && f + 1 + early >= first && f <= last && a.level & 0x10 != 0;
        let down = b.state() & 4 != 0 && (b.guard != 0 || b.came == b.l.mv(b.mv, 4).unwrap_or(0) & 0xFFFF);
        let ai = if down {
            0x1000
        } else if back && b.guard != 0 {
            0x8000
        } else {
            0
        };
        // P1's screen side by the camera of the frame before, then this frame's camera (0x217268: the points before the
        // steps)
        let [a, b] = &self.p;
        let right = Camera::right(self.camera(), a.bone(13), b.bone(13));
        self.cam.side = right;
        let shown = self.event.as_ref().filter(|e| e.w > 0.99).map(|_| self.camera().0);
        self.cam.step(a, b, false, shown);
        (self.p[0].screen, self.p[1].screen) = (right, !right);
        self.events();
        let mirror = |p: u16| p & !0xA000 | (p & 0x2000) << 2 | (p & 0x8000) >> 2;
        // (a human P2's pad is the screen's, mirrored on the right as P1's)
        let dummy = self.p2_pad.map_or(ai, |p| if right { p } else { mirror(p) });
        let dummy_prev = std::mem::replace(&mut self.dummy, dummy);
        let (pad, prev) = if right { (mirror(pad), mirror(prev)) } else { (pad, prev) };
        // the walks 0x1A6970: P1 first on odd frames
        let order = if self.count & 1 == 1 { [0, 1] } else { [1, 0] };
        for i in order {
            let [a, b] = &mut self.p;
            let (s, o) = if i == 0 { (a, b) } else { (b, a) };
            // (0x1A6508: the throw damage's kind +0x26C cleared, so the walk's entries set next frame's; 0x1A5660 from
            // the hips after the push-out)
            s.throw_dmg = (0, 0);
            s.opp_hips = o.hips;
            s.look(o.hips);
            (s.opp_side, s.opp_state, s.opp_strong, s.opp_act) = (o.side, o.state(), o.strong && !o.counter, o.act());
            s.see(o);
            if i == 0 {
                s.step(pad, prev)
            } else {
                s.step(dummy, dummy_prev)
            }
            give(s, o);
        }
    }
}

/// Effects 0x29-0x2B (0x1C1FF0..) set the opponent's +0x2D6 / +0x2D8 / +0x2DA (Kazuya's 301 gives the attacker the
/// 62 frames his 384 picks its 305 by), 0x3E-0x40 its +0x2DC (= += -=), 0x41-0x45 its +0x2DE (= += -= |= &=); effect 0x69 (0x1A1D28): the opponent's pending entry is move p of my list,
/// class 0x40, due at once at frame 1 (Marduk's mount punches put the lying dummy in 862).
fn give(s: &mut Fighter, o: &mut Fighter) {
    for (c, p) in std::mem::take(&mut s.gives_var) {
        // its pushback's direction my +0x7C + p - 0x8000 (0x1C2758), and record p of my list (0x1C26E8): the wall
        // reactions' entry hands the pushback that put me against the wall to the attacker
        if c == 0x79 {
            o.push_dir = s.to.wrapping_add(p).wrapping_sub(0x8000);
            continue;
        }
        if c == 0x7A {
            (o.pushback, o.push_values) = s.record(u32::from(p));
            o.push_rec = Some(u32::from(p));
            continue;
        }
        let k = match c {
            0x29..=0x2B => usize::from(c - 0x29),
            0x3E..=0x40 => 3,
            _ => 4,
        };
        if let Some(v) = o.var.get_mut(k) {
            *v = match c {
                0x3F | 0x42 => v.wrapping_add(p),
                0x40 | 0x43 => v.wrapping_sub(p),
                0x44 => *v | p,
                0x45 => *v & p,
                _ => p,
            };
        }
    }
    if let Some(p) = s.gives.take() {
        (o.pend, o.pend_end, o.by_end, o.code, o.frame) =
            (Some((s.l.dest(u32::from(p)), 0x40, 1)), None, 0, u32::from(p), 1);
    }
}

/// `a` wrapped into -pi..pi (0x252430: fmod, then a turn off past either end).
/// Whether a move's limb bytes `limbs` (+0x2C..+0x2F) have one of kind `p` (0x1B4ED8, table 0x30C0D0; p 0: any).
fn limbs(limbs: u32, p: u16) -> bool {
    p == 0
        || limbs.to_le_bytes().into_iter().map(u16::from).any(|b| match p {
            1 => matches!(b, 1 | 2 | 0x1B..=0x22),
            3 => matches!(b, 3 | 4 | 0x16 | 0x55..=0x59 | 0x5C..=0x6E),
            7 => matches!(b, 7 | 0x28),
            8 => matches!(b, 8 | 0x37..=0x45),
            0xB => matches!(b, 7 | 0xB | 0x28 | 0x2E),
            0xC => matches!(b, 0xC | 0x46..=0x54),
            0xD => b == 0xD,
            0xE => matches!(b, 0xE | 0x31),
            0xF => matches!(b, 0xF | 0x32),
            0x10 => matches!(b, 0x10 | 0x11 | 0x17 | 0x18),
            0x12 => matches!(b, 0x12 | 0x35),
            0x13 => matches!(b, 0x13 | 0x36),
            0x14 => matches!(b, 0x14 | 0x15 | 0x19 | 0x1A),
            _ => b == p,
        })
}

fn wrap_pi(a: f32) -> f32 {
    let w = a % std::f32::consts::TAU;
    if w > std::f32::consts::PI {
        w - std::f32::consts::TAU
    } else if w < -std::f32::consts::PI {
        w + std::f32::consts::TAU
    } else {
        w
    }
}

/// The angle from `s` to `o` (0x1A5660: the x / z differences cut to integers, 65536 a turn).
fn angle(s: [f32; 3], o: [f32; 3]) -> u16 {
    let (x, z) = (((o[0] - s[0]) as i32) as f32, ((o[2] - s[2]) as i32) as f32);
    (x.atan2(z) * 65536.0 / std::f32::consts::TAU) as i32 as u16
}

/// Does any live attack volume of `s` touch a hurt sphere of `o` (0x1A5C08 -> 0x1C1318 -> 0x1C0FA0), my hit level
/// (+0x154) sharing a bit of 1-4 with the state the defender can be hit in (+0xC8: 2 up, 4 down)?
/// shortcut: +0x17F = 2 (+1 to my level), lows in a jump (+0x154 0x10F, +0x171 0x13) and the 4 invincible frames after a
/// hit (+0x2AC: every switch clears them, so the reaction does) are not tested.
fn touches(s: &Fighter, o: &Fighter) -> bool {
    // (a move of volume end 0x73 tests its mist's segments instead, 0x1C1318)
    let segs = if s.l.mv(s.mv, 11).unwrap_or(0) & 0xFF == 0x73 {
        &s.mist_segs[..]
    } else {
        s.attack.get(..s.live.min(2)).unwrap_or_default()
    };
    u32::from(s.level) & o.state() & 7 != 0
        && segs.iter().any(|&seg| {
            o.hurt
                .iter()
                .zip(crate::fight::HURT_RADII.get(crate::fight::body(o.character)).copied().unwrap_or_default())
                .any(|(&c, r)| crate::fight::hits(seg, c, r))
        })
}

/// The frame the pending entry's move starts at (0x1A0BA8 by its option `opt`, `pf` the frame it waits for): class
/// 0x400 the waiting frame, 0x800 that frame moved by the option's byte 2 (bits 28-31: +, -, + from +0x9C, - from
/// +0x9C) or the byte itself, others 0.
/// shortcut: +0x9C (the frame of the move before) is taken as the waiting frame's; upgrade when a row needs it.
fn start_frame(opt: u32, pf: i32) -> i32 {
    let (hi, n) = (opt >> 16, (opt >> 16 & 0xFF) as i32);
    match opt & 0x3C00 {
        0x400 => pf,
        0x800 if hi & 0x1000 != 0 => pf + n,
        0x800 if hi & 0x2000 != 0 => pf - n,
        0x800 if hi & 0x4000 != 0 => pf + n,
        0x800 if hi & 0x8000 != 0 => pf - n,
        0x800 => n,
        _ => 0,
    }
}

/// The pad (PS2 bits, P1's side: right = forward) as 0x19DBE0 encodes it, `prev` the frame before.
fn encode(p: u16, prev: u16) -> Input {
    let new = p & !prev;
    let mut buttons = 0;
    // square, triangle, cross, circle = buttons 1, 2, 3, 4
    for (k, v) in [(0x80, 1), (0x10, 2), (0x40, 4), (0x20, 8)] {
        buttons |= if p & k != 0 { v * 0x10 } else { v * 0x100 } | if new & k != 0 { v } else { 0 };
    }
    let numpad = |p: u16| match p & 0xF000 {
        0xC000 => 1,
        0x4000 => 2,
        0x6000 => 3,
        0x8000 => 4,
        0x2000 => 6,
        0x9000 => 7,
        0x1000 => 8,
        0x3000 => 9,
        _ => 5,
    };
    let held = 1 << numpad(p);
    Input { buttons, held, new: if p & 0xF000 != prev & 0xF000 { held } else { 1 } }
}

/// Does `cmd` (not a dash or motion input) take the frame `i`? Directions: any of the low half's (0x400: the one entered
/// now); high half: 0x4000-0x4003 none / not held / any new / any held, else bits 0-3 new, 4-7 held, 8-11 up, 0x1000
/// any of the new ones, 0x2000 together (one new, all held); shoulder bits 0x800-0x4000 of both halves.
fn command(cmd: u32, i: Input) -> bool {
    let (lo, hi) = (cmd & 0xFFFF, cmd >> 16);
    let d = lo & 0x87FF;
    if d != 0 && (d & 0x400 != 0 && d & i.new == 0 || d & i.held == 0) {
        return false;
    }
    let b = i.buttons;
    match hi {
        _ if b == 0x4004 => return hi == 0,
        0 => return true,
        0x4000 => return b & 0xF == 0,
        0x4001 => return b & 0xF0 == 0,
        0x4002 => return b & 0xF != 0,
        0x4003 => return b & 0xF0 != 0,
        _ => {}
    }
    let (mut new, mut hold, up) = (hi & 0xF, hi & 0xF0, hi & 0xF00);
    for (bit, n, h) in [(0x800, 0x1000, 0), (0x1000, 0x2000, 0), (0x2000, 0, 0x4000), (0x4000, 0, 0x8000)] {
        if lo & bit != 0 {
            (new, hold) = (new | n, hold | h);
        }
    }
    let b = (0..4).filter(|k| i.held & (0x800 << k) != 0).fold(b, |b, k| b | 0x1000 << k);
    if new != 0 {
        if hi & 0x1000 != 0 {
            if b & new == 0 {
                return false;
            }
        } else if hi & 0x2000 != 0 {
            hold |= (new & 0xF) << 4 | (new & 0x3000) << 2;
            if b & new == 0 {
                return false;
            }
        } else if b & new != new {
            return false;
        }
    }
    b & hold == hold && b & up == up
}

/// The command's 0xF0 xx glyphs as text: `@`-`G` taps d/b d d/f b f u/b u u/f, `H`-`O` the same held (capitals);
/// buttons as the demonstrations press them [H for `]` and the rest].
fn glyphs(t: &str) -> String {
    let mut out = String::new();
    let mut it = t.chars();
    while let Some(c) = it.next() {
        if c != '\u{F0}' {
            out.push(c);
            continue;
        }
        let g = it.next().unwrap_or(' ');
        let s = match g {
            '@'..='O' => {
                ["d/b", "d", "d/f", "b", "f", "u/b", "u", "u/f", "D/B", "D", "D/F", "B", "F", "U/B", "U", "U/F"]
                    .get(g as usize - '@' as usize)
                    .copied()
                    .unwrap_or("?")
            }
            'U' => "1",
            'V' => "2",
            'W' => "1+2",
            'X' => "3",
            'Y' => "1+3",
            '\\' => "4",
            '^' => "2+4",
            '`' => "3+4",
            _ => "?",
        };
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push_str(s);
    }
    out
}

#[cfg(test)]
impl Fight<'_> {
    /// The look-at's globals of each fighter at the frame before the row, from a fixture's "look" (`re/trace21.py`,
    /// `re/trace22.py`): practice's restart keeps the save state's, and the turn eases on from them (0x18B410 not called).
    fn look(&mut self, look: &serde_json::Value) {
        for (f, v) in self.p.iter_mut().zip(look.as_array().into_iter().flatten()) {
            let x = |k: usize| v.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
            let s = |k: usize| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0) as u8;
            f.look = Look {
                body: (x(0), x(1), s(2)),
                head: [(x(4), x(5), s(6)), (x(7), x(8), s(9))],
                weight: v.get(3).and_then(serde_json::Value::as_i64).unwrap_or(0) as i32,
                own: [x(10), x(11)],
                step: [0.0; 2],
            };
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn glyphs_read_as_buttons() {
        assert_eq!(glyphs("\u{F0}D\u{F0}L\u{F0}U"), "f F 1");
        assert_eq!(glyphs("While Ducking \u{F0}W"), "While Ducking 1+2");
    }

    #[test]
    fn commands_take_presses_holds_and_directions() {
        let i = encode(0x2080, 0x2000); // f held, square (1) pressed now
        assert!(command(0x0001_0040, i) && command(0x0001_0000, i) && !command(0x0002_0000, i));
        assert!(command(0x0010_0040, i) && !command(0x0001_0010, i)); // 1 held with f; not with b
        assert!(command(0x0200_0000, i) && !command(0x0100_0000, i)); // 2 up; 1 not up
        assert!(command(0x2003_0000, encode(0x0090, 0x0080))); // 1+2: 2 new, 1 held
        assert!(!command(0x2003_0000, encode(0x0010, 0))); // 1+2 without 1
    }

    /// `T4_DISC=<Tekken 4 Europe image>`: the inputs a row's first demo is done with are its command's pictures outside
    /// brackets; the others' are mostly stances' follow-ups, whose demos do the stance's own first.
    #[test]
    fn demos_do_their_commands_inputs() -> anyhow::Result<()> {
        use anyhow::Context;
        const CUT: &str = "the list is cut short";
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let (mut same, mut other) = (0, 0);
        for slot in [0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 76] {
            let l = List(decompress(&a.read_keyed(a.release.entry(320 + 6 * slot))?));
            let (off, n) = (l.u(0x154).context(CUT)? as usize, l.u(0x158).context(CUT)? as usize);
            for i in 0..n {
                let r = 0x1A0 + off + 0x38 * i;
                let (first, count) = (l.h(r + 0x28).context(CUT)?, l.h(r + 0x2A).context(CUT)?);
                if count == 0 || first == 0xFFFF || l.h(r + 0x32).context(CUT)? >= 6 {
                    continue;
                }
                let (mut deep, mut icons) = (0, 0);
                for c in l.text(l.u(r + 0x10).context(CUT)?).chars() {
                    match c {
                        '(' | '[' => deep += 1,
                        ')' | ']' => deep -= 1,
                        '\u{F0}' if deep == 0 => icons += 1,
                        _ => {}
                    }
                }
                let (inputs, frames) = (l.inputs(first), l.plays(first, 1)[0][7]);
                assert!(inputs.is_sorted() && inputs.iter().all(|&f| f < frames), "{slot} {i} {inputs:?} {frames}");
                if inputs.len() == icons {
                    same += 1;
                } else {
                    other += 1;
                }
            }
        }
        assert_eq!((same, other), (1397, 373));
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image>`: practice's move names as Heihachi's list has them in PCSX2's RAM (t4fx15,
    /// state 51): from 43009 a group; Left Right Combo (row 1) the pair (2, 1901): group 0 (the moves not in its list)
    /// then 40245; Jumping Powerbomb (row 43) the pair (1, 2057): 40844.
    #[test]
    fn heihachis_names_read_as_pcsx2s() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let entry = a.release.entry(320 + 6 * 52);
        let keyed = a.read_keyed(entry)?;
        let t = tables(&keyed).ok_or_else(|| anyhow::anyhow!("no tables"))?;
        let n = &t["names"];
        assert_eq!(n["base"], 43009);
        assert_eq!(
            (n["rows"][1].clone(), n["rows"][43].clone()),
            (serde_json::json!([0, 1, 0]), serde_json::json!([42, 1, 0]))
        );
        assert_eq!(
            (n["pairs"][0].clone(), n["pairs"][42].clone()),
            (serde_json::json!([2, 1901]), serde_json::json!([1, 2057]))
        );
        assert_eq!(n["groups"][0], serde_json::json!([1905, 1]));
        let num = |k: usize| t["numbers"][k].as_u64();
        assert_eq!(
            [num(1901), num(1902), num(1903), num(2057), num(2058)],
            [Some(43009), Some(40245), Some(0), Some(40844), Some(0)]
        );
        Ok(())
    }

    /// `T4_DISC=<Tekken 4 Europe image> cargo test --release moves -- --nocapture`: Steve's, Paul's, Christie's and
    /// Jin's COMMAND LISTs with what each row plays; the rows PCSX2 played the same are asserted (t4core/RE.md).
    #[test]
    fn command_lists_play_their_moves() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let common = motion_bank(&mut a, rel.entry(19))?;
        // the practice arenas the traces were made on (the Jungle, the Beach, the Underground, the Airport) and the players'
        // costumes
        let mut arenas =
            [3, 5, 8, 0, 1, 2, 9].map(|n| practice_arena(&mut a, n)).into_iter().collect::<anyhow::Result<Vec<_>>>()?;
        // (the Beach's floor as the juggles take it: flat, the traces' roots at 0 over its 400 mm)
        if let (Some(beach), [_, flat]) = (arenas.get_mut(1), practice_floors(&mut a)?) {
            beach.0 = flat;
        }
        let costumes: std::collections::BTreeMap<u16, [crate::chr::Model; 2]> =
            [64, 0, 32, 36, 56, 24, 28, 68, 4, 44, 8, 12, 16, 40, 20, 52, 48, 60, 76, 34, 31]
                .into_iter()
                .map(|s| Ok((s, practice_models(&mut a, s)?)))
                .collect::<anyhow::Result<_>>()?;
        let ids = crate::index::character_ids(&a.elf);
        let bank = a.read(crate::cpu::CAMERA_BANK)?;
        let events: CameraEvents = serde_json::from_value(
            crate::cpu::cameras(&a.elf, &bank).ok_or_else(|| anyhow::anyhow!("no camera table"))?,
        )?;
        let mut lists = |slot: u16| -> anyhow::Result<(Vec<u8>, Vec<u8>, crate::chr::Model)> {
            let list = a.read_keyed(rel.entry(320 + 6 * slot))?;
            Ok((list, motion_bank(&mut a, rel.entry(321 + 6 * slot))?, model(&mut a, rel.entry(322 + 6 * slot))?))
        };
        let (paul_list, paul_bank, _) = lists(0)?;
        // the motions' lengths are what the loader writes to RAM move +0x1C (PCSX2: Paul's 391 72, 146 60, 183 10)
        let l = List(decompress(&paul_list));
        let len = |m: u32| {
            let id = l.mv(m, 0).unwrap_or(0);
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &paul_bank };
            let o = crate::motion::parse_bank(bank).and_then(|b| b.offsets.get((id & 0x3FFF) as usize).copied());
            o.and_then(|o| bank.get(o..)).map_or(0, crate::motion::frames)
        };
        assert_eq!([len(391), len(146), len(183), len(129)], [72, 60, 10, 70]);
        // PCSX2 practice (t4core/RE.md): each row's demonstration replayed on the pad; per row the moves P1 entered
        // (+0xC0), the hits the HUD counted with P1's hit level (+0x154), the stance's frame and the distance (+0x20C)
        // it started at; `re/fixture.py`
        let Some(ps2) = crate::trace("t4_practice_rows.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        // a fighter's rows and its stance: each row from the places it started at in PCSX2 ("root": P1's and the dummy's
        // roots), on its practice arena with its walls, each player in its costume (practice: P1 the slot's second)
        let mut rows = |slot: u16, name: &str| -> anyhow::Result<(Vec<Row>, u32)> {
            let (list, own, _) = lists(slot)?;
            let models = costumes.get(&slot).ok_or_else(|| anyhow::anyhow!("slot {slot}"))?;
            let l = List(decompress(&list));
            let motion = |m: u32| {
                let id = l.mv(m, 0)?;
                let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
                bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
            };
            let shape = models.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
            let (Some(off), Some(n)) = (l.u(0x154), l.u(0x158)) else { return Ok((Vec::new(), 0)) };
            let mut out = Vec::new();
            for i in 0..n.min(2048) as usize {
                let r = 0x1A0 + off as usize + 0x38 * i;
                let (Some(name_at), Some(cmd_at), Some(first), Some(count)) =
                    (l.u(r + 4), l.u(r + 0x10), l.h(r + 0x28), l.h(r + 0x2A))
                else {
                    break;
                };
                let row = &ps2[name][i.to_string()];
                let f = |k: usize| row["root"][k].as_f64().unwrap_or(0.0) as f32;
                let (p1, p2) = ([f(0), f(1)], [f(2), f(3)]);
                let start = row["start"].as_u64().map_or(1, |f| f as u32);
                // (stage 1's roots are beyond x -20 m and z 0, stage 2's beyond x -20 m, the Airport's beyond z -20 m, the Beach's beyond -10 m, the Jungle's beyond -1 m, the
                // Underground's at 0)
                let (dist, (floor, walls)) = if row["root"].is_null() {
                    (row["dist"].as_f64().unwrap_or(900.0) as f32, (None, &[][..]))
                } else {
                    // (session 17's practice stages, RAM 0x35A45C: 1 for Law, Lei, King, ..., 2 for Julia and Kuma)
                    let k = if p1[0] < -20000.0 && p1[1] > 0.0 {
                        4
                    } else if p1[0] < -20000.0 {
                        5
                    } else if p1[1] < -20000.0 {
                        3
                    } else if p1[1] < -10000.0 {
                        1
                    } else if p1[1] < -1000.0 {
                        0
                    } else if p1[1] > 500.0 {
                        // (Eddy's practice stage 9 in state 43: P1's root 1000 mm on in z)
                        6
                    } else {
                        2
                    };
                    let (fl, w) = arenas.get(k).ok_or_else(|| anyhow::anyhow!("arena {k}"))?;
                    ((p2[0] - p1[0]).hypot(p2[1] - p1[1]), (Some(fl), &w[..]))
                };
                // (the facings +0x0E of the save state the row was played from, when its stance drifted them off the
                // roots' line: Lei's state 33)
                let dir = angle([p1[0], 0.0, p1[1]], [p2[0], 0.0, p2[1]]);
                let f = |k: usize| {
                    ps2[name]["facing"][k].as_u64().map_or(dir.wrapping_add(0x8000 * k as u16), |f| f as u16)
                };
                let turn = [f(0), f(1).wrapping_sub(0x8000)];
                // (+0x40 is the slot row's id: list 19 0xE, Miharu 0x12, Eddy 0x13, as practice states 42-44 hold)
                let mut fight = Fight::on(
                    &l,
                    ids.get(usize::from(slot)).map_or(slot / 4, |&c| c as u16),
                    shape.each_ref(),
                    (start, dist as i32),
                    floor.map(|fl| (fl, p1, dir, turn.map(|t| t.wrapping_sub(dir)))),
                );
                fight.p.iter_mut().for_each(|f| f.walls = walls);
                fight.events = &events;
                // (the event cameras' entries PCSX2 picked: its rand() is not traced)
                fight.picks = row["picks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|k| k.as_u64())
                    .map(|k| k as usize)
                    .collect();
                // (the dummy at its traced root: `dist` along the integer line put it a mm off, Lei 94's +0x7C 7 units)
                if floor.is_some() {
                    let b = &mut fight.p[1];
                    b.root = p2;
                    b.pose();
                    b.blend.mode = 0;
                }
                fight.look(&row["look"]);
                // (P1's move variables as the trace began: +0x2D6 counts up from practice's start, Lei 23's 0x8A 35)
                for (v, w) in fight.p[0].var.iter_mut().zip(row["var"].as_array().into_iter().flatten()) {
                    *v = w.as_u64().unwrap_or(0) as u16;
                }
                // (re/trace4.py records 90 frames after the demonstration: the HUD counts hits in them)
                out.push(fight.play(&l.demo(first, count), 90, l.text(name_at), glyphs(&l.text(cmd_at))));
            }
            Ok((out, l.alias(1)))
        };
        let show = |rows: &[Row]| {
            for (i, r) in rows.iter().enumerate() {
                let m: Vec<String> = r
                    .moves
                    .iter()
                    .map(|m| {
                        let dmg =
                            m.damage.map_or("-".into(), |d| if d == 0x4000 { "grab".into() } else { d.to_string() });
                        format!("{} {dmg} {:x}", m.index, m.level & 0xFFFF)
                    })
                    .collect();
                println!("{i:3} {:<40} {:<30} {}", r.name, r.command, m.join(", "));
            }
        };
        let mut check = |name: &str, slot: u16, at_least: usize| -> anyhow::Result<()> {
            let (rows, stance) = rows(slot, name)?;
            show(&rows);
            if let Some(d) =
                std::env::var("T4_DBG").ok().and_then(|d| d.strip_prefix(&format!("{name}:")).map(str::to_owned))
            {
                for (k, f) in rows[d.parse::<usize>()?].frames.iter().enumerate() {
                    println!("DBG {k} {} {} {:.1}", f.0, f.1, f.2);
                }
            }
            let (mut same, mut all, mut dealt, mut compared) = (0, 0, 0, 0);
            for (r, want) in ps2[name].as_object().into_iter().flatten() {
                let Some(row) = r.parse::<usize>().ok().and_then(|r| rows.get(r)) else { continue };
                // (the stance left out, a move entered again from it is one entry, as ours)
                let ids = |v: &serde_json::Value| -> Vec<u64> {
                    let mut m: Vec<u64> = v
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_u64())
                        .filter(|&m| m != u64::from(stance))
                        .collect();
                    m.dedup();
                    m
                };
                let mut mine: Vec<u64> = row.moves.iter().map(|m| u64::from(m.index)).collect();
                mine.dedup();
                // each hit: the move is played, with that hit level and damage (the data's, or a later hit's scaled down,
                // or as ours dealt it: Christie's 550 on the dummy's counter window deals 10 of its 7)
                // (a throw's damage, level 0x800, is in its timed effects, not its hit record: checked as dealt below)
                let hits = want["hits"].as_array().into_iter().flatten().enumerate().all(|(k, h)| {
                    let dealt = |i: u32, w: u64| row.hits.iter().any(|o| o.0 == i && u64::from(o.1) == w);
                    h[2] == 2048
                        || row.moves.iter().any(|m| {
                            Some(u64::from(m.index)) == h[0].as_u64()
                                && h[1].as_u64().is_some_and(|w| {
                                    m.damage.map(u64::from).is_some_and(|d| d == w || k > 0 && d > w)
                                        || dealt(m.index, w)
                                })
                                && h[2].as_u64().is_none_or(|l| {
                                    l == u64::from(m.level & 0xFFFF)
                                        || row.hits.iter().any(|o| o.0 == m.index && u64::from(o.2) == l)
                                })
                        })
                });
                // the hits: the moves the HUD counted (its move the frame before it changed: the hit or one after)
                let theirs: Vec<(u64, u64)> = want["hits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|h| Some((h[0].as_u64()?, h[1].as_u64()?)))
                    .collect();
                // (the HUD lists hits that dealt damage: Jin's 514 in 19 hits for 0, as PCSX2 on every frame of session 15)
                let ours: Vec<&(u32, u32, u16)> = row.hits.iter().filter(|h| h.1 != 0).collect();
                let landed = theirs.len() == ours.len();
                // each hit's damage as the HUD showed it
                for (t, o) in theirs.iter().zip(&ours) {
                    if t.1 == u64::from(o.1) {
                        dealt += 1;
                    } else {
                        println!("{name} {r}: {} dealt {}, PS2 {} {}", o.0, o.1, t.0, t.1);
                    }
                }
                compared += theirs.len().min(ours.len());
                all += 1;
                if mine == ids(&want["moves"]) && hits && landed {
                    same += 1;
                } else {
                    println!("{name} {r} {}: ours {mine:?} hits {:?}, PS2 {}", row.name, row.hits, want);
                }
            }
            println!("{name}: {same} of {all} rows as PCSX2 played them, {dealt} of {compared} hits' damage");
            anyhow::ensure!(same >= at_least, "{name}: {same} rows match, {at_least} did");
            Ok(())
        };
        // the rows matching now, each from its traced places on its arena (the old count from the hips' distance on no
        // floor: Steve 91, Paul 75, Christie 112, Jin 73): Christie's stances and Super Carnival land, Paul's 18 and Jin's
        // 52 too; Steve's 59 / 74 / 86, Paul's 38 / 43 / 53 and Jin's 19 now differ by a hit's place or damage
        check("steve", 64, 97)?;
        check("paul", 0, 80)?;
        check("christie", 32, 146)?;
        check("jin", 36, 78)?;
        check("kazuya", 56, 70)?;
        check("marduk", 68, 83)?;
        check("hwoarang", 24, 143)?;
        check("xiaoyu", 28, 127)?;
        check("law", 4, 96)?;
        check("kuma", 44, 72)?;
        check("lei", 8, 117)?;
        check("king", 12, 147)?;
        check("yoshimitsu", 16, 113)?;
        check("julia", 40, 91)?;
        check("nina", 20, 129)?;
        check("heihachi", 52, 67)?;
        check("bryan", 48, 89)?;
        check("lee", 60, 92)?;
        check("list19", 76, 67)?;
        // (Eddy and Miharu, session 32: their own lists, Eddy on practice stage 9; Eddy's 98 / 109 and Miharu's 23 / 94
        // traced again in session 33 by re/trace33.py, the PINE-timed rows' stance frames a frame off)
        check("eddy", 34, 144)?;
        check("miharu", 31, 125)?;
        // Steve's rows from 2.5 m: the same moves, the hits only where his steps took him into reach
        check("steve_far", 64, 16)?;
        let (steve, _) = rows(64, "steve")?;
        assert_eq!(steve[16].moves.iter().map(|m| m.index).collect::<Vec<_>>(), [186, 392]); // no stray 396
        // per frame (`tests/t4_frames_steve.json`: rows 1-16 of `t4core/steve2.json`, the record two after the frame): P1's move, the dummy's (its
        // reactions and their ends) and the distance +0x20C
        let Some(frames) = crate::trace("t4_frames_steve.json") else { return Ok(()) };
        let frames: serde_json::Value = serde_json::from_str(&frames)?;
        let (mut all, mut same, mut errs) = (0, 0, Vec::new());
        for (r, want) in frames.as_object().into_iter().flatten() {
            let Some(row) = r.parse::<usize>().ok().and_then(|r| steve.get(r)) else { continue };
            for (k, (got, w)) in row.frames.iter().zip(want.as_array().into_iter().flatten()).enumerate() {
                let n = |i: usize| w[i].as_u64().unwrap_or(0);
                all += 1;
                if u64::from(got.0) == n(0) && u64::from(got.1) == n(1) {
                    same += 1;
                    errs.push((got.2 - n(2) as f32).abs());
                } else if k < 3 || got.0 != row.frames[k.saturating_sub(1)].0 {
                    println!("steve {r} frame {k}: ours {} / {}, PS2 {} / {}", got.0, got.1, n(0), n(1));
                }
            }
        }
        errs.sort_by(f32::total_cmp);
        let median = errs.get(errs.len() / 2).copied().unwrap_or(f32::MAX);
        println!("steve's frames: {same} of {all} with both moves as PCSX2; distance off by {median:.1} mm (median)");
        anyhow::ensure!(same + 15 >= all && median < 45.0, "{same} of {all} frames, {median} mm");
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod pose_tests {
    use super::*;

    /// `T4_DISC=..`: Jin's stance (move 142) at its frame in PCSX2 (`tests/t4_pose_jin.json`: the game's bone
    /// matrices, +0x70 the place) against [`crate::export_motion::pose`] turned to the facing +0x0E (65536 a turn:
    /// forward = (sin, cos)) and moved to the root; the arena's floor is 400 up in the game's places.
    #[test]
    fn pose_matches_the_games_bones() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 36;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let own = motion_bank(&mut a, rel.entry(321 + 6 * slot))?;
        let model = model(&mut a, rel.entry(322 + 6 * slot))?;
        let Some(ps2) = crate::trace("t4_pose_jin.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let f = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let mid = l.mv(ps2["move"].as_u64().unwrap_or(0) as u32, 0).unwrap_or(0);
        let o = crate::motion::parse_bank(&own).and_then(|b| b.offsets.get((mid & 0x3FFF) as usize).copied());
        let m = &own[o.ok_or_else(|| anyhow::anyhow!("motion {mid:#x}"))?..];
        // the pose samples the motion at +0xA8 - 1 (0x1833D0: frame f is sample f - 1)
        let frame = crate::motion::sample(m, ps2["frame"].as_u64().unwrap_or(1).saturating_sub(1) as usize);
        let p = crate::export_motion::pose(&model.bones, &frame, model.scale);
        let th = f(&ps2["facing"]) * std::f32::consts::TAU / 65536.0;
        let root = &ps2["root"];
        for (fb, q) in p.iter().enumerate() {
            let w = [
                q[0] * th.cos() + q[2] * th.sin() + f(&root[0]),
                q[1] + 400.0,
                -q[0] * th.sin() + q[2] * th.cos() + f(&root[2]),
            ];
            let g = &ps2["bones"][fb + 1];
            let err = (0..3).map(|k| (w[k] - f(&g[k])).powi(2)).sum::<f32>().sqrt();
            // file bone 3 (the head) turns to the opponent [?: the look code is not read]; the arms are off by up
            // to 9 mm [?]
            assert!(fb == 3 || err < 10.0, "bone {fb}: {err} mm from the PS2's");
        }
        Ok(())
    }

    /// `T4_DISC=..`: Steve's push-out spheres in PCSX2 (`tests/t4_pose_steve.json`, `t4core/steve5.json` rows 1 and 13:
    /// game bones 3, 11, 7, 0, 19, 15, 20, 16 at the pose before the push-out) against [`crate::export_motion::pose`]
    /// with his model's 105 %.
    #[test]
    fn steves_pose_is_scaled() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 64;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, motion_bank(&mut a, rel.entry(19))?);
        let model = model(&mut a, rel.entry(322 + 6 * slot))?;
        let Some(ps2) = crate::trace("t4_pose_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let f = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let mut checked = 0;
        for r in ps2.as_array().map_or(&[][..], |v| v) {
            let mid = l.mv(r["move"].as_u64().unwrap_or(0) as u32, 0).unwrap_or(0);
            let bank = if mid & 0x8000 != 0 { &common } else { &own };
            let o = crate::motion::parse_bank(bank).and_then(|b| b.offsets.get((mid & 0x3FFF) as usize).copied());
            let m = &bank[o.ok_or_else(|| anyhow::anyhow!("motion {mid:#x}"))?..];
            let k = r["frame"].as_u64().unwrap_or(1).saturating_sub(1) as usize;
            let p = crate::export_motion::pose(&model.bones, &crate::motion::sample(m, k), model.scale);
            let th = f(&r["facing"]) * std::f32::consts::TAU / 65536.0;
            let root = [f(&r["root"][0]) - f(&r["push"][0]), f(&r["root"][1]) - f(&r["push"][1])];
            // the stance away from a switch (the blend 0x254390 lasts up to 16 frames) and from the practice's restart
            // (the trace's first records); the hips (game bone 0 = file bone 0)
            if r["move"] != 121 || k < 20 || r["k"].as_u64().unwrap_or(0) < 10 {
                continue;
            }
            let q = p[0];
            let w = [q[0] * th.cos() + q[2] * th.sin() + root[0], q[1], -q[0] * th.sin() + q[2] * th.cos() + root[1]];
            let v = &r["spheres"][3];
            // (in x / z: y is the floor's under the hips, 0x189D18, and the Jungle's floor is not flat)
            let err = (w[0] - f(&v[0])).hypot(w[2] - f(&v[2]));
            assert!(err < 0.5, "row {} k {}: the hips {err} mm off", r["row"], r["k"]);
            checked += 1;
        }
        assert!(checked > 20);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod switch_tests {
    use super::*;
    use crate::fight::{switch_root, turn};

    /// `T4_DISC=..`: Steve's move switches in PCSX2 (`tests/t4_switch_steve.json`, `t4core/re/switchfix.py`: rows 1, 3,
    /// 13, 15, 30 with the push-out) against [`switch_root`] with his motions' tracks 0 and 1 scaled by his model's 105 %.
    #[test]
    fn switches_keep_the_root_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 64;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, motion_bank(&mut a, rel.entry(19))?);
        let scale = model(&mut a, rel.entry(322 + 6 * slot))?.scale / 100.0;
        assert_eq!(scale, 1.05);
        // tracks 0 and 1 (x, z) of move m's motion at sample k, scaled as 0x182CC8 does
        let tracks = |m: u32, k: u32| -> [f32; 4] {
            let id = l.mv(m, 0).unwrap_or(0);
            let bank = if id & 0x8000 != 0 { &common } else { &own };
            let o = crate::motion::parse_bank(bank).and_then(|b| b.offsets.get((id & 0x3FFF) as usize).copied());
            let f = o.and_then(|o| bank.get(o..)).map(|m| crate::motion::sample(m, k as usize)).unwrap_or([0; 69]);
            [f[0], f[2], f[3], f[5]].map(|v| f32::from(v) * scale)
        };
        let Some(ps2) = crate::trace("t4_switch_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let v2 = |v: &serde_json::Value| [0, 1].map(|k| v[k].as_f64().unwrap_or(f64::NAN) as f32);
        let n = |v: &serde_json::Value| v.as_u64().unwrap_or(0) as u32;
        let switches = ps2.as_array().map_or(&[][..], |v| v);
        assert_eq!(switches.len(), 18);
        for s in switches {
            let (b, a) = (&s["before"], &s["after"]);
            let (from, to) = (n(&b["move"]), n(&a["move"]));
            // the entry taken (a move's end: class 0); the push-out of this frame comes after the anchor, in the hips
            let option =
                l.cancels(from).into_iter().find(|e| e[0] != 0x8000 && l.dest(e[2]) == to).map_or(0x40, |e| e[3]);
            let (root, push, facing) = (v2(&b["root"]), v2(&b["push"]), n(&b["facing"]) as u16);
            let t0 = turn(tracks(from, n(&b["frame"]).saturating_sub(1))[..2].try_into()?, facing);
            let anchor = [root[0] - push[0] + t0[0], root[1] - push[1] + t0[1]];
            let (frame, now) = (n(&a["frame"]), v2(&a["push"]));
            let hips = v2(&b["hips"]);
            let hips = [hips[0] + now[0], hips[1] + now[1]];
            let got = switch_root(
                option,
                root,
                anchor,
                hips,
                tracks(to, frame.saturating_sub(2)),
                frame,
                n(&a["facing"]) as u16,
            );
            let got = if option & 0x3C00 == 0 { [got[0] + now[0], got[1] + now[1]] } else { got };
            let want = v2(&a["root"]);
            let err = ((got[0] - want[0]).powi(2) + (got[1] - want[1]).powi(2)).sqrt();
            println!("row {} frame {}: {from} -> {to} option {option:#x}: {err:.2} mm", s["row"], s["frame"]);
            assert!(err < 0.1, "row {} frame {}: {err} mm", s["row"], s["frame"]);
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod reaction_tests {
    use super::*;

    /// `T4_DISC=..`: every reaction the practice dummy entered in PCSX2 (`tests/t4_reactions.json`, `t4core/re/
    /// reactfix.py`: Steve's, Paul's, Christie's and Jin's COMMAND LIST rows) against the hit record 0x1A4458 picks and
    /// [`crate::fight::reaction`]; grabs (damage 0x4000) put the dummy in the throw's own move instead.
    #[test]
    fn reactions_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let Some(ps2) = crate::trace("t4_reactions.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        // Christie's dummy hit in her ginga or after a juggle: another move than the record names [?]
        let known = [("christie", 28), ("christie", 78), ("christie", 88)];
        for (name, slot) in [("steve", 64u16), ("paul", 0), ("christie", 32), ("jin", 36)] {
            let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
            let (mut same, mut grabs) = (0, 0);
            let events = ps2[name].as_array().map_or(&[][..], |v| v);
            for e in events {
                let n = |k: usize| e[k].as_u64().unwrap_or(0) as u32;
                let (row, m, counter, state, side, dist, want) = (n(0), n(2), n(5) != 0, n(6), n(7) as u16, n(8), n(9));
                let pass = |c: u16, p: u16| match c {
                    0 | 0x107 => true,
                    0xE9 => counter || state & 0x400 != 0,
                    0x79 => p == slot / 4,
                    0x18 => dist <= u32::from(p),
                    0x80 => p == 0,
                    _ => false,
                };
                let Some((damage, rx, counter_record)) = l.hit_record(m, pass) else { continue };
                if damage == 0x4000 {
                    grabs += 1;
                    continue;
                }
                let rec = l.rec(0, rx as usize, 80).and_then(|o| l.0.get(o..o + 80)).unwrap_or_default();
                let got = crate::fight::reaction(rec, n(3) != 0, n(4) != 0, counter, state, side, counter_record)
                    .map(|r| l.dest(u32::from(r.0)));
                if got == Some(want) {
                    same += 1;
                } else {
                    println!("{name} row {row} frame {}: {m} -> {got:?}, PS2 {want}", n(1));
                    assert!(known.contains(&(name, row)), "{name} row {row}: {got:?}, PS2 {want}");
                }
            }
            println!("{name}: {same} of {} reactions as PCSX2 ({grabs} grabs)", events.len());
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod body_tests {
    use super::*;

    /// `T4_DISC=..`: both fighters' push-out spheres per frame in PCSX2 (`tests/t4_bodies_steve.json`: `t4core/steve5.json`
    /// rows 1, 3, 13, 15, 30; move, frame, facing, game bones 3 11 7 0 19 15 20 16) against the row player's, each body
    /// from its hips and turned back by its facing: the pose with the motion blend (0x254390) through switches and hits.
    /// The head and arms (spheres 0-2): the legs stand on the Jungle's uneven floor by the feet IK (0x1866D8, not ported).
    #[test]
    fn bodies_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 64;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, motion_bank(&mut a, rel.entry(19))?);
        let model = model(&mut a, rel.entry(322 + 6 * slot))?;
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = Shape { skel: &model.bones, scale: model.scale, motion: &motion };
        let Some(ps2) = crate::trace("t4_bodies_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        // the spheres from the hips, turned back by the facing
        let local = |s: &[[f32; 3]; 8], facing: u16| -> [[f32; 3]; 8] {
            s.map(|p| {
                let t = crate::fight::turn([p[0] - s[3][0], p[2] - s[3][2]], facing.wrapping_neg());
                [t[0], p[1] - s[3][1], t[1]]
            })
        };
        let mut errs = Vec::new();
        for (r, row) in ps2.as_object().into_iter().flatten() {
            let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
            let pads: Vec<u16> =
                row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
            let trace = row["trace"].as_array().map_or(&[][..], |v| v);
            let start = (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
            let mut fight = Fight::new(&l, 16, [&shape; 2], start);
            let mut prev = pads.first().copied().unwrap_or(0);
            fight.walks(prev, 0);
            let mut ours = Vec::new();
            for k in 0..trace.len() {
                let pad = pads.get(k + 1).copied().unwrap_or(0);
                fight.frame(pad, prev);
                prev = pad;
                ours.push(fight.p.each_ref().map(|f| (f.mv, local(&f.spheres.map(|s| [s[0], s[1], s[2]]), f.facing))));
            }
            let theirs: Vec<[(u32, [[f32; 3]; 8]); 2]> = trace
                .iter()
                .map(|rec| {
                    [0, 1].map(|i| {
                        let p = &rec[i];
                        let s: [[f32; 3]; 8] = std::array::from_fn(|k| std::array::from_fn(|c| n(&p[3 + 3 * k + c])));
                        (p[0].as_u64().unwrap_or(0) as u32, local(&s, p[2].as_u64().unwrap_or(0) as u16))
                    })
                })
                .collect();
            // the records lag the frames by one (the spheres are the update's pose): pair them by the best offset
            let err = |a: &[[f32; 3]; 8], b: &[[f32; 3]; 8]| {
                a.iter()
                    .zip(b)
                    .take(3)
                    .map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>().sqrt())
                    .fold(0.0, f32::max)
            };
            let (mut best, mut at) = (f32::MAX, 0);
            for d in 0..4 {
                let e: f32 = (0..ours.len().saturating_sub(d))
                    .filter_map(|k| Some(err(&ours[k][0].1, &theirs.get(k + d)?[0].1)))
                    .sum();
                if e < best {
                    (best, at) = (e, d);
                }
            }
            let mut row_errs = Vec::new();
            for (k, (o, t)) in ours.iter().zip(theirs.iter().skip(at)).enumerate() {
                for (i, (o, t)) in o.iter().zip(t).enumerate() {
                    if o.0 == t.0 {
                        row_errs.push((err(&o.1, &t.1), k, i, t.0));
                    }
                }
            }
            row_errs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let q = |f: f32| {
                row_errs.get(((row_errs.len() as f32 * f) as usize).min(row_errs.len().saturating_sub(1))).copied()
            };
            println!(
                "row {r} (offset {at}): {} frames, median {:?}, 90 % {:?}, max {:?}",
                row_errs.len(),
                q(0.5),
                q(0.9),
                q(1.0)
            );
            errs.extend(row_errs.iter().map(|e| e.0));
        }
        errs.sort_by(f32::total_cmp);
        let median = errs.get(errs.len() / 2).copied().unwrap_or(f32::MAX);
        let p90 = errs.get(errs.len() * 9 / 10).copied().unwrap_or(f32::MAX);
        println!("bodies: {} frames, worst sphere off by {median:.1} mm (median), {p90:.1} mm (90 %)", errs.len());
        // without the blend 15.3 / 91.5 mm, without the body's turn +0x7E 12.3 / 85.4, without the look-at's body turn
        // 8.3 / 65.1; what is left: the head's look-at (b3 / b4), the turn modes not ported
        anyhow::ensure!(median < 4.0 && p90 < 25.0, "{median} / {p90} mm");
        Ok(())
    }
}

/// P1's and P2's models in the PCSX2 practice states the traces were taken on (t4core/sstates 22-26: P1 Steve 65, Paul
/// 1, Christie 33, Jin 36; P2 64, 0, 32, 37): a fighter's two costumes differ in the heel / toe helpers 23-26.
#[cfg(test)]
fn practice_models(a: &mut crate::archive::Archive, slot: u16) -> anyhow::Result<[crate::chr::Model; 2]> {
    // (Miharu 31 and Eddy 34 have one costume: P1 takes the slot itself, re/mksel.py)
    let [p1, p2] = match slot {
        36 => [36, 37],
        31 | 34 => [slot, slot],
        _ => [slot + 1, slot],
    };
    Ok([model(a, a.release.entry(322 + 6 * p1))?, model(a, a.release.entry(322 + 6 * p2))?])
}

/// The practice arenas' floors: the Jungle's (arena 3, its container's section 10: Steve's traces) and a flat one at 0
/// (the others').
#[cfg(test)]
fn practice_floors(a: &mut crate::archive::Archive) -> anyhow::Result<[crate::ik::Floor; 2]> {
    let id = a.release.entry(995 + 4 * 3);
    let body = a.read(id)?;
    let mut keyed = body.clone();
    crate::container::unkey(&mut keyed, id);
    let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("file {id}: not an arena"))?;
    let und = secs.get(10).and_then(|s| body.get(s.offset as usize..(s.offset + s.size) as usize)).unwrap_or_default();
    let flat = vec![(1, [0.0, 1.0, 0.0], vec![[-1e5, 0.0, -1e5], [1e5, 0.0, -1e5], [1e5, 0.0, 1e5], [-1e5, 0.0, 1e5]])];
    Ok([crate::ik::Floor(crate::walls::floors(und)), crate::ik::Floor(flat)])
}

/// Arena `n`'s floor and walls (its container's sections 10 and 9: Christie's practice traces are on the Underground,
/// arena 8).
#[cfg(test)]
fn practice_arena(
    a: &mut crate::archive::Archive,
    n: u16,
) -> anyhow::Result<(crate::ik::Floor, Vec<crate::fight::Wall>)> {
    let id = a.release.entry(995 + 4 * n);
    let body = a.read(id)?;
    let mut keyed = body.clone();
    crate::container::unkey(&mut keyed, id);
    let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("file {id}: not an arena"))?;
    let part = |k: usize| secs.get(k).and_then(|s| body.get(s.offset as usize..(s.offset + s.size) as usize));
    Ok((
        crate::ik::Floor(crate::walls::floors(part(10).unwrap_or_default())),
        crate::walls::faces(part(9).unwrap_or_default()),
    ))
}

/// The root's matrix (0x183840) as the game's rows: turned by the body's turn `yaw`, at `anchor` (x, z) and track 0's y.
fn base(anchor: [f32; 2], y: f32, yaw: u16) -> crate::ik::M {
    let (s, c) = (f32::from(yaw) * std::f32::consts::TAU / 65536.0).sin_cos();
    [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [anchor[0], y, anchor[1], 1.0]]
}

/// The game bones' matrices (0x182D28's 0x90 records: game bone 0 the global root at the pelvis, g the file's g - 1 up
/// to the helper points 22-26 by their bind) from the motion's local turns `locals` (`export_motion::locals`, columns =
/// the game's rows), the pelvis and the root's matrix.
/// A bone's local matrix from its turn and place.
fn turn_place(m: &[[f32; 3]; 3], t: [f32; 3]) -> crate::ik::M {
    let [a, b, c] = m;
    [[a[0], b[0], c[0], 0.0], [a[1], b[1], c[1], 0.0], [a[2], b[2], c[2], 0.0], [t[0], t[1], t[2], 1.0]]
}

fn game_bones(
    skel: &[crate::chr::Bone],
    locals: &[[[f32; 3]; 3]],
    pelvis: [f32; 3],
    base: crate::ik::M,
) -> crate::ik::Bones {
    let n = skel.len().min(26);
    let mut local = vec![turn_place(locals.first().unwrap_or(&[[0.0; 3]; 3]), pelvis)];
    let mut parent = vec![None];
    for (i, bone) in skel.iter().enumerate().take(n) {
        let p = usize::try_from(bone.parent).ok().filter(|&p| p < i);
        let turn = locals.get(i + 1).copied().unwrap_or_else(|| crate::gltf::euler_zyx(bone.r));
        local.push(turn_place(&turn, if p.is_some() { bone.t } else { [0.0; 3] }));
        parent.push(Some(p.map_or(0, |p| p + 1)));
    }
    let mut bones = crate::ik::Bones { world: local.clone(), local, parent, base };
    for k in 0..bones.world.len() {
        bones.update(k);
    }
    bones
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod ik_tests {
    use super::*;

    /// `T4_DISC=..`: Steve's rows 1, 3, 13, 15, 30 on the Jungle (`tests/t4_ik_steve.json`, `t4core/ik_steve.json`:
    /// per frame both fighters' move, frame, facing, +0x7E, +0x182, the blend +0xE74 / +0xE90 / +0xE98, the ground
    /// record's drop and speed, the places of game bones 0 3 4 8 12 13-21 23-26, the root) against the row player on
    /// the arena's floor: the legs from the hips and the feet's heights, with the IK (0x187808) and without.
    /// Steve's move list, his own and the common motion bank, P1's and P2's models (slots 65 and 64) and the Jungle's
    /// floor (arena 3: its container's section 10), or `None` without `T4_DISC`.
    #[allow(clippy::type_complexity)]
    fn steve_on_the_jungle()
    -> anyhow::Result<Option<(List, Vec<u8>, Vec<u8>, [crate::chr::Model; 2], crate::ik::Floor)>> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(None) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 64;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, motion_bank(&mut a, rel.entry(19))?);
        let model = practice_models(&mut a, slot)?;
        let id = rel.entry(995 + 4 * 3);
        let body = a.read(id)?;
        let mut keyed = body.clone();
        crate::container::unkey(&mut keyed, id);
        let secs = crate::container::parse(&keyed, id).ok_or_else(|| anyhow::anyhow!("file {id}: not an arena"))?;
        let und =
            secs.get(10).and_then(|s| body.get(s.offset as usize..(s.offset + s.size) as usize)).unwrap_or_default();
        Ok(Some((l, own, common, model, crate::ik::Floor(crate::walls::floors(und)))))
    }

    /// `T4_DISC=..`: Steve's Sample Combos 1, 4 and 5 on the Jungle (`tests/t4_juggle_steve.json` from
    /// `t4core/ik_steve.json` by `t4core/re/juggle_fixture.py`): both fighters' moves and frames and the dummy's root
    /// (its height: the launches 0x1B17C8, the fall 0x1AFB20, the landing 0xD7) per frame as PCSX2's.
    #[test]
    fn juggles_as_pcsx2() -> anyhow::Result<()> {
        let Some((l, own, common, model, floor)) = steve_on_the_jungle()? else { return Ok(()) };
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
        let Some(ps2) = crate::trace("t4_juggle_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let (mut all, mut same, mut ys) = (0, 0, Vec::new());
        for (r, row) in ps2.as_object().into_iter().flatten() {
            let pads: Vec<u16> =
                row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
            let start =
                (row["start"][0].as_u64().unwrap_or(1) as u32 + 1, row["start"][1].as_i64().unwrap_or(900) as i32);
            let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
            let mut fight = Fight::on(&l, 16, shape.each_ref(), start, Some((&floor, at.0, at.1, [0; 2])));
            let mut prev = 0;
            // (the pad written over PINE reaches the walks a frame later; a record is taken at the frame's end)
            for (k, rec) in row["trace"].as_array().into_iter().flatten().skip(1).enumerate() {
                let pad = pads.get(k).copied().unwrap_or(0);
                fight.frame(pad, prev);
                prev = pad;
                if rec.is_null() {
                    continue;
                }
                let [a, b] = &fight.p;
                let (p1, p2) = (&rec[0], &rec[1]);
                let moves = [(a.mv, a.frame), (b.mv, b.frame)];
                let theirs = [p1, p2].map(|t| (t[0].as_u64().unwrap_or(0) as u32, t[1].as_u64().unwrap_or(0) as u32));
                let next = b.y;
                all += 1;
                if moves == theirs {
                    same += 1;
                    ys.push((next - n(&p2[3])).abs());
                }
                if std::env::var_os("JUGGLE").is_some() {
                    println!(
                        "{r} {k}: ours {moves:?} y {next:.0} vy {:.0} hips {:.0} drop {:.0} | PS2 {theirs:?} y {:.0}",
                        b.vy,
                        b.hips[1],
                        b.ik.ground[0],
                        n(&p2[3])
                    );
                }
            }
        }
        ys.sort_by(f32::total_cmp);
        let q = |p: f32| ys.get(((ys.len() as f32 * p) as usize).min(ys.len().saturating_sub(1))).copied();
        let (median, p90) = (q(0.5).unwrap_or(f32::MAX), q(0.9).unwrap_or(f32::MAX));
        println!(
            "juggles: {same} of {all} frames as PCSX2's, the dummy's height off by {median:.1} / {p90:.1} mm (median / 90 %)"
        );
        anyhow::ensure!(same >= 738 && median < 1.0 && p90 < 8.0, "{same} of {all} frames, {median} / {p90} mm");
        Ok(())
    }

    /// Per frame both fighters' facing +0x0E, body turn +0x7E, +0x7C, turn mode +0x182, hips +0xE00 and root against
    /// PCSX2's trace `fixture` (`t4core/re/turns_fixture.py`) where both moves and frames are PCSX2's: the frames
    /// compared, those with the same mode and +0xE0 / +0xE4, and the facing's, +0x7E's, +0x7C's, hips' and root's errors
    /// (median, 90 %).
    #[allow(clippy::type_complexity)]
    fn turns_against(fixture: &str, slot: u16) -> anyhow::Result<Option<(usize, usize, [usize; 2], [[f32; 2]; 7])>> {
        let Some((l, own, common, model, floor)) = steve_on_the_jungle()? else { return Ok(None) };
        // (another fighter on a flat arena, its floor at 0; Christie on the Underground with its walls, practice state 24)
        let (l, own, model, floor, walls) = if slot == 64 {
            (l, own, model, floor, Vec::new())
        } else {
            let Some(path) = std::env::var_os("T4_DISC") else { return Ok(None) };
            let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
            let mut a = crate::archive::Archive::open(disc.data()?)?;
            let rel = a.release;
            let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
            let (own, model) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, practice_models(&mut a, slot)?);
            let flat = vec![(
                1,
                [0.0, 1.0, 0.0],
                vec![[-1e5, 0.0, -1e5], [1e5, 0.0, -1e5], [1e5, 0.0, 1e5], [-1e5, 0.0, 1e5]],
            )];
            let (floor, walls) =
                if slot == 32 { practice_arena(&mut a, 8)? } else { (crate::ik::Floor(flat), Vec::new()) };
            (l, own, model, floor, walls)
        };
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
        let Some(ps2) = crate::trace(fixture) else { return Ok(None) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let d = |a: u16, b: &serde_json::Value| {
            f32::from((a.wrapping_sub(b.as_u64().unwrap_or(0) as u16) as i16).unsigned_abs())
        };
        let (mut all, mut same, mut modes, mut marks) = (0, 0, 0, 0);
        let mut errs: [Vec<f32>; 7] = Default::default();
        for (r, row) in ps2.as_object().into_iter().flatten() {
            let pads: Vec<u16> =
                row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
            let start =
                (row["start"][0].as_u64().unwrap_or(1) as u32 + 1, row["start"][1].as_i64().unwrap_or(900) as i32);
            let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
            let mut fight = Fight::on(&l, slot / 4, shape.each_ref(), start, Some((&floor, at.0, at.1, [0; 2])));
            fight.p.iter_mut().for_each(|f| f.walls = &walls);
            // (session 15's fixtures give the dummy's root and facing too: the practice placement leaves it off P1's line)
            if let Some(b) = row["root"].get(5).map(|f| f.as_u64().unwrap_or(0) as u16).and_then(|f| {
                let b = fight.p.get_mut(1)?;
                (b.root, b.facing, b.yaw) = ([n(&row["root"][3]), n(&row["root"][4])], f, f);
                Some(b)
            }) {
                b.pose();
                b.blend.mode = 0;
            }
            fight.look(&row["look"]);
            let mut prev = 0;
            let trace = row["trace"].as_array().map_or(&[][..], |v| v);
            for (k, rec) in trace.iter().skip(1).enumerate() {
                let pad = pads.get(k).copied().unwrap_or(0);
                fight.frame(pad, prev);
                prev = pad;
                // (PCSX2 ran two game frames into a record: both fighters two frames on in their moves, the next record the
                // same; it is not compared)
                let v = |r: &serde_json::Value, i: usize, c: usize| r[i][c].as_u64().unwrap_or(0);
                if let (Some(b), Some(n)) = (trace.get(k), trace.get(k + 2))
                    && (0..2).all(|i| {
                        v(rec, i, 0) == v(b, i, 0)
                            && v(rec, i, 1) == v(b, i, 1) + 2
                            && (0..2).all(|c| v(n, i, c) == v(rec, i, c))
                    })
                {
                    continue;
                }
                for (i, f) in fight.p.iter().enumerate() {
                    let t = &rec[i];
                    all += 1;
                    if t[0].as_u64() != Some(u64::from(f.mv)) || t[1].as_u64() != Some(u64::from(f.frame)) {
                        if std::env::var_os("TURNS").is_some() {
                            println!("{r} p{i} ours {}@{}, PS2 {}@{}", f.mv, f.frame, t[0], t[1]);
                        }
                        continue;
                    }
                    same += 1;
                    modes += usize::from(t[5].as_u64() == Some(u64::from(f.turn)));
                    // (within 10 mm: the opponent's own place is a few mm off now and then; none before my first switch)
                    let near = |k: usize, v: i32| t[k].as_i64().is_some_and(|w| (w - i64::from(v)).abs() <= 10);
                    marks += usize::from(f.mark == [0; 2] || near(10, f.mark[0]) && near(11, f.mark[1]));
                    let e = [
                        d(f.facing, &t[2]),
                        d(f.yaw, &t[3]),
                        d(f.to, &t[4]),
                        (f.hips[0] - n(&t[6])).hypot(f.hips[2] - n(&t[7])),
                        (f.root[0] - n(&t[8])).hypot(f.root[1] - n(&t[9])),
                    ];
                    if std::env::var_os("TURNS").is_some() && (e.iter().take(3).any(|&e| e > 30.0) || e[3] > 15.0) {
                        println!(
                            "{r} p{i} {}@{}: facing / yaw / to off {:?}, hips / root {:.0} / {:.0} mm; mode {} / {}",
                            f.mv,
                            f.frame,
                            &e[..3],
                            e[3],
                            e[4],
                            f.turn,
                            t[5]
                        );
                    }
                    // (SPH=1: my push-out spheres per frame, against session 15's)
                    if std::env::var_os("SPH").is_some() {
                        println!(
                            "ABS {r} p{i} {k} {} {} {} {:?}",
                            f.mv,
                            f.frame,
                            f.blend.mode,
                            f.spheres.map(|s| [s[0], s[1], s[2]])
                        );
                    }
                    errs.iter_mut().zip(e).for_each(|(v, e)| v.push(e));
                    // (session 21's fixtures: the look-at's body turn, and the worst of the neck's and head's yaw / pitch,
                    // against PCSX2's, 65536 a turn)
                    if let Some(p) = row["looks"].get(k + 1).and_then(|l| l.get(i)) {
                        let u = |a: f32, b: &serde_json::Value| (a - n(b)).abs() * 65536.0 / std::f32::consts::TAU;
                        let [(y3, p3, _), (y4, p4, _)] = f.look.head;
                        errs[5].push(u(f.look.body.0, &p[0]));
                        errs[6].push(u(y3, &p[1]).max(u(p3, &p[2])).max(u(y4, &p[3])).max(u(p4, &p[4])));
                    }
                }
            }
        }
        let q = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            let at = |p: f32| {
                v.get(((v.len() as f32 * p) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(f32::MAX)
            };
            [at(0.5), at(0.9)]
        };
        Ok(Some((all, same, [modes, marks], errs.each_mut().map(q))))
    }

    /// `T4_DISC=..`: Steve's rows 1, 3, 13, 15, 30 and Sample Combos 86-90 on the Jungle (`tests/t4_turns_steve.json`
    /// from `t4core/t11_steve.json`, PCSX2 session 11).
    #[test]
    fn turns_as_pcsx2() -> anyhow::Result<()> {
        let Some((all, same, [modes, marks], r)) = turns_against("t4_turns_steve.json", 64)? else {
            return Ok(());
        };
        println!(
            "turns: {same} of {all} frames with the move and frame as PCSX2's, mode on {modes}, +0xE0 on {marks}; off by facing {:?}, +0x7E {:?}, \
             +0x7C {:?} (65536 a turn), hips {:?}, root {:?} mm (median / 90 %)",
            r[0], r[1], r[2], r[3], r[4]
        );
        // what is left: the stance's push-out a few mm a frame before the lunges (PCSX2 pushes at 121@22 in row 3), the
        // reactions' turn mode 12; row 90 after Steve's 154 (its frames by the motion speed: 277 more frames compared,
        // their facing 60 units off, which moves the median from 14 / 17)
        anyhow::ensure!(
            same >= 4302 && modes >= 4302 && r[0][0] <= 18.0 && r[1][0] <= 22.0 && r[3][0] < 27.0,
            "{same} / {modes}: {r:?}"
        );
        Ok(())
    }

    /// `T4_DISC=..`: Christie's rows 13, 103, 109, 120, 121 on a flat arena (`tests/t4_turns_christie.json` from
    /// `t4core/t11_christie.json`, PCSX2 session 11: her stances, Role Throw and Garganta Throw from sidesteps).
    #[test]
    fn christies_turns_as_pcsx2() -> anyhow::Result<()> {
        let Some((all, same, [modes, marks], r)) = turns_against("t4_turns_christie.json", 32)? else {
            return Ok(());
        };
        println!(
            "christie's turns: {same} of {all} frames with the move and frame as PCSX2's, mode on {modes}, +0xE0 on {marks}; off by facing \
             {:?}, +0x7E {:?}, +0x7C {:?} (65536 a turn), hips {:?}, root {:?} mm (median / 90 %)",
            r[0], r[1], r[2], r[3], r[4]
        );
        // what is left: Super Carnival's hits, the dummy's 422 in 13; the stance's +0x7C is the trace's (a record now and
        // then read before the walk's 0x1A5660)
        anyhow::ensure!(same >= 3930 && modes >= 3930, "{same} / {modes}: {r:?}");
        Ok(())
    }

    /// `T4_DISC=..`: Christie against Christie on the Underground's practice copy (PCSX2 state 24, `tests/t4_wall_christie.json`
    /// from t4eng14's christie_ug: its pad script, both sides' move and frame per frame): the dummy kicked into the wall
    /// at frame 355 plays 687's wall reaction, whose effect 0x6E makes it move 1036 (0x1C2534).
    #[test]
    fn christies_wall_reaction_as_pcsx2() -> anyhow::Result<()> {
        let (Some(path), Some(ps2)) = (std::env::var_os("T4_DISC"), crate::trace("t4_wall_christie.json")) else {
            return Ok(());
        };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let Some((_, _, common, _, _)) = steve_on_the_jungle()? else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * 32))?));
        let (own, model) = (motion_bank(&mut a, rel.entry(321 + 6 * 32))?, practice_models(&mut a, 32)?);
        let (floor, walls) = practice_arena(&mut a, 8)?;
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let s = &ps2["start"];
        let (at, dist) = ([n(&s[0][0]), n(&s[0][1])], (n(&s[0][0]) - n(&s[1][0])).hypot(n(&s[0][1]) - n(&s[1][1])));
        let mut fight = Fight::on(
            &l,
            8,
            shape.each_ref(),
            (52, dist as i32),
            Some((&floor, at, s[0][2].as_u64().unwrap_or(0) as u16, [0; 2])),
        );
        fight.p.iter_mut().for_each(|f| f.walls = &walls);
        let pads: Vec<u16> =
            ps2["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
        let (mut off, mut prev, mut wall) = (Vec::new(), 0, 0);
        let rows = ps2["rows"].as_array().map_or(&[][..], |v| v);
        for (k, row) in rows.iter().enumerate().skip(1) {
            // (the trace writes a frame's pad once the PS2 read that frame's: it is read a frame later)
            let pad = pads.get(k - 1).copied().unwrap_or(0);
            fight.frame(pad, prev);
            prev = pad;
            // (PCSX2 ran two game frames into a record and repeated the next: the frames there are not compared)
            let frame = |r: Option<&serde_json::Value>| r.and_then(|r| r[1].as_u64());
            let (was, now, next) = (frame(rows.get(k - 1)), frame(Some(row)), frame(rows.get(k + 1)));
            let doubled = now == next || now == was.map(|f| f + 2);
            for (i, f) in fight.p.iter().enumerate() {
                let mv = row[4 * i].as_u64() != Some(u64::from(f.motion_move()));
                if mv || !doubled && row[4 * i + 1].as_u64() != Some(u64::from(f.frame)) {
                    off.push((k, i, f.motion_move(), row[4 * i].clone()));
                }
            }
            wall += usize::from(fight.p[1].motion_move() == 1036);
        }
        println!("christie's wall: {} frames off, 1036 on {wall}; first {:?}", off.len(), off.first());
        anyhow::ensure!(off.is_empty() && wall > 0, "{off:?}");
        Ok(())
    }

    /// `T4_DISC=..`: the rows of PCSX2 session 15 per frame (`tests/t4_turns15_*.json` from `t4core/t15_*.json`,
    /// `re/trace15.py`: each fighter's push-out spheres too): Christie's Role Throw, Garganta Throw and 13 on the
    /// Underground, Steve's 59 / 74 / 86 on the Jungle, Paul's 38 / 43 / 53, Jin's 19, and Sample Combos (Steve 89 / 90,
    /// Paul 69 / 71, Christie 133-136, Jin 67 / 69) on flat floors (no walls).
    #[test]
    fn session15_as_pcsx2() -> anyhow::Result<()> {
        for (name, fixture, slot) in [
            ("christie", "t4_turns15_christie.json", 32),
            ("steve", "t4_turns15_steve.json", 64),
            ("paul", "t4_turns15_paul.json", 0),
            ("jin", "t4_turns15_jin.json", 36),
            ("steve's juggles", "t4_turns15_steve_j.json", 64),
            ("paul's juggles", "t4_turns15_paul_j.json", 0),
            ("christie's juggles", "t4_turns15_christie_j.json", 32),
            ("jin's juggles", "t4_turns15_jin_j.json", 36),
        ] {
            let Some((all, same, [modes, _], r)) = turns_against(fixture, slot)? else { return Ok(()) };
            println!("{name}: {same} of {all} frames, mode on {modes}; hips {:?}, root {:?} mm", r[3], r[4]);
            // what differs: Christie's 383 / 582 in 13 (turn modes), the places after her throws (the dummy's get-up),
            // Paul's 53; the look-at's body turn (0x18B5E8) took the hips' median from 41 / 33 / 10 mm (Christie, Steve,
            // Paul) to these, the airborne body (0x188408) Paul's juggles' from 58 to 20 mm
            let (least, hips) = match name {
                "christie" => (2182, 11.0),
                "steve" => (1513, 1.0),
                "paul" => (1222, 3.5),
                "jin" => (312, 13.0),
                "steve's juggles" => (1292, 22.0),
                "paul's juggles" => (1276, 0.5),
                "christie's juggles" => (2738, 0.5),
                // (every frame: 1262 less row 67's record 135, a double frame not compared: P1 413@29 -> @31 -> @31,
                // the dummy 1@10 -> @12 -> @12, while P1's input index +0x6DC stepped one a record (the trace's missed
                // 0): the read straddled the frame's step, so 135 already holds 136's frame and frame 30 is not seen)
                _ => (1260, 0.5),
            };
            anyhow::ensure!(same >= least && r[3][0] < hips, "{name}: {same} frames, hips {:?}", r[3]);
        }
        Ok(())
    }

    /// `T4_DISC=..`: PCSX2 session 17 (`re/trace15.py`, `re/turns_fixture.py`): the rows left by cause of Marduk (on the
    /// Airport, taken flat), Christie (the Underground), Steve (the Jungle) and Hwoarang (the Beach, taken flat), per frame.
    #[test]
    fn session17_as_pcsx2() -> anyhow::Result<()> {
        for (name, fixture, slot) in [
            ("marduk", "t4_turns17_marduk.json", 68),
            ("christie", "t4_turns17_christie.json", 32),
            ("steve", "t4_turns17_steve.json", 64),
            ("hwoarang", "t4_turns17_hwoarang.json", 24),
        ] {
            let Some((all, same, [modes, _], r)) = turns_against(fixture, slot)? else { return Ok(()) };
            println!("{name}: {same} of {all} frames, mode on {modes}; hips {:?}, root {:?} mm", r[3], r[4]);
            // (Marduk's body radii, 0x2B09B0[17]: 3061 frames, hips 47 mm before)
            let (least, hips) = match name {
                "marduk" => (3372, 9.0),
                // (the camera's side: rows 98 / 135 follow PCSX2 past the turn; +0x7C from the differences cut to integers:
                // row 98's 331 turns as the PS2, 22 -> 15 mm)
                "christie" => (5514, 0.5),
                "steve" => (1817, 23.0),
                _ => (2284, 0.5),
            };
            anyhow::ensure!(same >= least && r[3][0] < hips, "{name}: {same} frames, hips {:?}", r[3]);
        }
        Ok(())
    }

    /// `T4_DISC=..`: Jin's throws 52 (Pivoting Hip Throw: circling sidewalks, then the grab) and 50, Paul's 54 and 52 on a
    /// flat arena (`tests/t4_turns_jin.json`, `t4_turns_paul.json` from `t4core/t13_jin.json`, `t13_paul.json`, PCSX2
    /// session 13).
    #[test]
    fn jin_and_pauls_throws_as_pcsx2() -> anyhow::Result<()> {
        for (name, fixture, slot, least) in [
            // (every frame since the partner's recovery +0x2C4 holds its get-up, requirement 0x51)
            ("jin", "t4_turns_jin.json", 36, 1238),
            ("paul", "t4_turns_paul.json", 0, 1194),
        ] {
            let Some((all, same, [modes, marks], r)) = turns_against(fixture, slot)? else { return Ok(()) };
            println!(
                "{name}'s throws: {same} of {all} frames with the move and frame as PCSX2's, mode on {modes}, +0xE0 on {marks}; off by facing \
                 {:?}, +0x7E {:?}, +0x7C {:?} (65536 a turn), hips {:?}, root {:?} mm (median / 90 %)",
                r[0], r[1], r[2], r[3], r[4]
            );
            anyhow::ensure!(same >= least, "{name}: {same} frames");
        }
        Ok(())
    }

    /// `T4_DISC=..`: Steve's 8-way movement on the Jungle from 2.5 m, the dummy standing (`tests/t4_walks_steve.json` from
    /// `t4core/t11_walks.json`, PCSX2 session 11: sidesteps, sidewalks, run, back dash, crouch dash, walks, dash).
    #[test]
    fn walks_as_pcsx2() -> anyhow::Result<()> {
        let Some((all, same, [modes, marks], r)) = turns_against("t4_walks_steve.json", 64)? else {
            return Ok(());
        };
        println!(
            "walks: {same} of {all} frames with the move and frame as PCSX2's, mode on {modes}, +0xE0 on {marks}; off by facing {:?}, +0x7E {:?}, \
             +0x7C {:?} (65536 a turn), hips {:?}, root {:?} mm (median / 90 %)",
            r[0], r[1], r[2], r[3], r[4]
        );
        // the sidewalks re-root on the hips only on frames without a new motion (+0x25F), classes 0x400 / 0xC00 / 0x1000
        // at their switch
        anyhow::ensure!(
            same >= 2346
                && marks >= 2346
                && r[0][0] <= 1.0
                && r[0][1] <= 8.0
                && r[2][0] <= 2.0
                && r[3][1] < 2.5
                && r[4][1] < 2.5,
            "{same}: {r:?}"
        );
        Ok(())
    }

    /// `T4_DISC=..`: the look-at (0x18B5E8) against PCSX2 session 21 (`re/trace21.py`: the look-at's globals per frame,
    /// fixtures by `re/turns_fixture.py` with each fighter's at the frame before the row): Steve's 74 / 59 / 86 on the
    /// Jungle, his stance and 8-way movement from 2.5 m, Christie's ginga, Role Throw, 13 and Sample Combo 4 (135, session
    /// 24) on the Underground, King's Straight Arrow (25, session 24).
    #[test]
    fn looks_as_pcsx2() -> anyhow::Result<()> {
        for (name, fixture, slot) in [
            ("steve", "t4_turns21_steve.json", 64),
            ("steve's walks", "t4_walks21_steve.json", 64),
            ("christie", "t4_turns21_christie.json", 32),
            ("king", "t4_turns24_king.json", 12),
        ] {
            let Some((all, same, _, r)) = turns_against(fixture, slot)? else { return Ok(()) };
            println!(
                "{name}: {same} of {all} frames; the body's turn off by {:?}, the neck's and head's {:?} (65536 a turn), hips {:?} mm",
                r[5], r[6], r[3]
            );
            // (the medians: the body's turn within a unit; the head's 5-degree hold on its pitch flips on a few
            // hundredths of a degree, Christie's 90 % are her branch rows 120 / 13)
            let (least, head, hips) = match name {
                "steve" => (1636, 2.0, 0.1),
                "steve's walks" => (1468, 0.5, 0.1),
                "king" => (258, 1.0, 0.2),
                _ => (2566, 5.0, 0.5),
            };
            anyhow::ensure!(
                same >= least && r[5][0] < 1.0 && r[6][0] < head && r[3][0] < hips,
                "{name}: {same} frames, {r:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn feet_as_pcsx2() -> anyhow::Result<()> {
        let Some((l, own, common, model, floor)) = steve_on_the_jungle()? else { return Ok(()) };
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
        let Some(ps2) = crate::trace("t4_ik_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        const BONES: [usize; 14] = [0, 3, 4, 8, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21];
        let report = |ik: bool| {
            let (mut legs, mut feet, mut drops) = (Vec::new(), Vec::new(), Vec::new());
            let (mut blends, mut turns) = (Vec::new(), Vec::new());
            for (_, row) in ps2.as_object().into_iter().flatten() {
                let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
                let pads: Vec<u16> =
                    row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
                let trace = row["trace"].as_array().map_or(&[][..], |v| v);
                let start =
                    (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
                let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
                let mut fight = Fight::on(&l, 16, shape.each_ref(), start, Some((&floor, at.0, at.1, [0; 2])));
                if !ik {
                    fight.p.iter_mut().for_each(|f| f.floor = None);
                }
                let mut prev = 0;
                // (session 8's pads lead its records by a frame more than session 11's)
                for (k, rec) in trace.iter().enumerate() {
                    let pad = k.checked_sub(1).and_then(|k| pads.get(k)).copied().unwrap_or(0);
                    fight.frame(pad, prev);
                    prev = pad;
                    for (i, f) in fight.p.iter().enumerate() {
                        let t = &rec[i];
                        if t[0].as_u64() != Some(u64::from(f.mv)) || t[1].as_u64() != Some(u64::from(f.frame)) {
                            continue;
                        }
                        let theirs = |j: usize| [0, 1, 2].map(|c| n(&t[10 + 3 * j + c]));
                        let hip = theirs(0);
                        for (j, &g) in BONES.iter().enumerate().skip(6) {
                            let (o, p) = (f.bone(g), theirs(j));
                            let e = (0..3).map(|c| ((o[c] - f.hips[c]) - (p[c] - hip[c])).powi(2)).sum::<f32>().sqrt();
                            legs.push(e);
                            if matches!(g, 16 | 20) {
                                feet.push((o[1] - p[1]).abs());
                            }
                        }
                        drops.push((f.ik.ground[0] - n(&t[8])).abs());
                        // the blend (+0xE74 mode, +0xE90 frames, +0xE98 weight) and the turn mode +0x182 as PCSX2's
                        let theirs_blend = [5, 6, 7].map(|c| t[c].as_i64().unwrap_or(-1) as i32);
                        let b = &f.blend;
                        blends.push(
                            theirs_blend == [i32::from(b.mode), b.of, b.w] || theirs_blend[0] == 0 && b.mode == 0,
                        );
                        turns.push(t[4].as_u64() == Some(u64::from(f.turn)));
                        if ik && std::env::var_os("MISS").is_some() {
                            if theirs_blend != [i32::from(b.mode), b.of, b.w] && !(theirs_blend[0] == 0 && b.mode == 0)
                            {
                                println!(
                                    "BL p{i} mv {} fr {} theirs {theirs_blend:?} ours {:?}",
                                    f.mv,
                                    f.frame,
                                    [i32::from(b.mode), b.of, b.w]
                                );
                            }
                            if t[4].as_u64() != Some(u64::from(f.turn)) {
                                println!("TU p{i} mv {} fr {} theirs {} ours {}", f.mv, f.frame, t[4], f.turn);
                            }
                        }
                    }
                }
            }
            let q = |v: &mut Vec<f32>, p: f32| {
                v.sort_by(f32::total_cmp);
                v.get(((v.len() as f32 * p) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(f32::MAX)
            };
            let r = [
                q(&mut legs, 0.5),
                q(&mut legs, 0.9),
                q(&mut feet, 0.5),
                q(&mut feet, 0.9),
                q(&mut drops, 0.5),
                q(&mut drops, 0.9),
            ];
            let share = |v: &[bool]| v.iter().filter(|&&b| b).count() as f32 / v.len().max(1) as f32;
            println!(
                "ik {ik}: legs from the hips {:.1} / {:.1} mm, feet's y {:.1} / {:.1} mm, drop {:.1} / {:.1} (median / 90 %); \
                 blend {:.3}, turn mode {:.3} of {} frames",
                r[0],
                r[1],
                r[2],
                r[3],
                r[4],
                r[5],
                share(&blends),
                share(&turns),
                turns.len()
            );
            r
        };
        let without = report(false);
        let with = report(true);
        // without the IK 20.7 / 102.5 / 68.7 mm (each player's own costume: P1's heel / toe helpers are longer); the heel's
        // point raised with the toe's (0x1875B4) took the feet's y from 1.9 / 35.8 mm to these
        anyhow::ensure!(
            with[0] < 1.5 && with[1] < 20.0 && with[2] < 0.5 && with[3] < 2.0 && with[4] < 0.5,
            "{with:?} / {without:?}"
        );
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod guard_tests {
    use super::*;

    /// `T4_DISC=..`: Steve's rows against the practice dummy on STAND GUARD (`tests/t4_guard_steve.json` from
    /// `t4core/steve_guard.json`, `re/trace4.py` on state 27: per row the moves P1 and the dummy entered and the HUD's
    /// damage): the dummy guards highs and mids (+0x156 0x10) with the record's guarded reaction (+0x48, class 0x17),
    /// no chip in practice.
    #[test]
    fn guards_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let slot = 64;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * slot))?, motion_bank(&mut a, rel.entry(19))?);
        let model = model(&mut a, rel.entry(322 + 6 * slot))?;
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = Shape { skel: &model.bones, scale: model.scale, motion: &motion };
        let Some(ps2) = crate::trace("t4_guard_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let stance = l.alias(1);
        let (mut same, mut all) = (0, 0);
        for (r, row) in ps2.as_object().into_iter().flatten() {
            let pads: Vec<u16> =
                row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
            let seq = |k: &str| -> Vec<u32> {
                row[k].as_array().into_iter().flatten().map(|m| m.as_u64().unwrap_or(0) as u32).collect()
            };
            let start = (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
            let mut fight = Fight::new(&l, 16, [&shape; 2], start);
            fight.p[1].guard = 0x10;
            let mut prev = pads.first().copied().unwrap_or(0);
            fight.walks(prev, 0);
            let mut ours = [vec![], vec![]];
            for k in 0..row["frames"].as_u64().unwrap_or(0) as usize {
                let pad = pads.get(k + 1).copied().unwrap_or(0);
                fight.frame(pad, prev);
                prev = pad;
                for (o, f) in ours.iter_mut().zip(&fight.p) {
                    if f.mv != stance && o.last() != Some(&f.mv) {
                        o.push(f.mv);
                    }
                }
            }
            let dealt: u32 = fight.hits.iter().map(|h| h.1).sum();
            let ok =
                ours[0] == seq("p1") && ours[1] == seq("p2") && u64::from(dealt) == row["hud"].as_u64().unwrap_or(0);
            if !ok {
                println!("row {r}: ours {ours:?} {dealt}, PS2 {} {} {}", row["p1"], row["p2"], row["hud"]);
            }
            (same, all) = (same + usize::from(ok), all + 1);
        }
        println!("guard: {same} of {all} rows as PCSX2 played them (both fighters' moves, the damage)");
        // the rest: the dummy back in its guard (127) between two hits, throws, lows and juggles' reactions
        anyhow::ensure!(same >= 92, "{same} rows");
        Ok(())
    }

    /// `T4_DISC=..`: the parry walk (0x1A1AE0) by Steve's 296 (frames 1-12 -> 297 on a high or mid punch, requirement
    /// 0xEF 8: 0x1B4ED8 kind 8) against guard row 1's 276 (high, limbs 8): put in 296 three frames before the hit lands,
    /// the dummy takes 297 and no damage. Not PCSX2's: practice's dummy cannot be made to parry there.
    #[test]
    fn steves_296_parries_a_punch() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * 64))?));
        let (own, common) = (motion_bank(&mut a, rel.entry(321 + 6 * 64))?, motion_bank(&mut a, rel.entry(19))?);
        let model = model(&mut a, rel.entry(322 + 6 * 64))?;
        let motion = |m: u32| {
            let id = l.mv(m, 0)?;
            let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
            bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
        };
        let shape = Shape { skel: &model.bones, scale: model.scale, motion: &motion };
        let Some(ps2) = crate::trace("t4_guard_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let row = &ps2["1"];
        let pads: Vec<u16> =
            row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
        let start = (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
        // (the dummy put in 296 at frame `at`; the frame the first hit landed, the dummy's moves)
        let play = |at: Option<usize>| {
            let mut fight = Fight::new(&l, 16, [&shape; 2], start);
            let mut prev = pads.first().copied().unwrap_or(0);
            fight.walks(prev, 0);
            let (mut hit, mut moves) = (None, vec![]);
            for k in 0..row["frames"].as_u64().unwrap_or(0) as usize {
                if Some(k) == at {
                    fight.p[1].enter(296, 0, 1);
                }
                let pad = pads.get(k + 1).copied().unwrap_or(0);
                fight.frame(pad, prev);
                prev = pad;
                if hit.is_none() && !fight.hits.is_empty() {
                    hit = Some(k);
                }
                if moves.last() != Some(&fight.p[1].mv) {
                    moves.push(fight.p[1].mv);
                }
            }
            (hit, moves)
        };
        let (Some(k), _) = play(None) else { anyhow::bail!("row 1 lands no hit") };
        let (hit, moves) = play(Some(k - 3));
        println!("parry: the hit at frame {k}; with 296: hit {hit:?}, the dummy's moves {moves:?}");
        anyhow::ensure!(moves.contains(&297) && hit.is_none_or(|h| h > k), "{hit:?} {moves:?}");
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod break_tests {
    use super::*;

    /// `T4_DISC=..`: throws and their breaks as PCSX2 played them (`tests/t4_breaks.json` from `t4core/break_*.json`,
    /// `re/trace9.py` in session 9: a throw row's demonstration until the grab, then P2 made to read the pad and 1, 2 or
    /// 1 + 2 pressed at some delay): both fighters' moves from the grab on, frame by frame (the throw pair: the partner
    /// takes the throw's reaction move +0x34; the break: the thrown move's 0x5A-0x5C entry within its window).
    #[test]
    fn breaks_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let common = motion_bank(&mut a, rel.entry(19))?;
        let [jungle, flat] = practice_floors(&mut a)?;
        let Some(ps2) = crate::trace("t4_breaks.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let (mut same, mut all) = (0, 0);
        for (name, fighter) in ps2.as_object().into_iter().flatten() {
            let slot = fighter["slot"].as_u64().unwrap_or(0) as u16;
            let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
            let own = motion_bank(&mut a, rel.entry(321 + 6 * slot))?;
            let model = practice_models(&mut a, slot)?;
            let motion = |m: u32| {
                let id = l.mv(m, 0)?;
                let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
                bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
            };
            let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
            for (r, row) in fighter["rows"].as_object().into_iter().flatten() {
                let pads: Vec<u16> =
                    row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
                let grab = row["grab"].as_u64().unwrap_or(0) as usize;
                let start =
                    (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
                let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
                let floor = if name == "steve" { &jungle } else { &flat };
                let mut fight = Fight::on(&l, slot / 4, shape.each_ref(), start, Some((floor, at.0, at.1, [0; 2])));
                let (mut prev, mut ours, mut theirs) = (0, Vec::new(), Vec::new());
                // (the pad written at a record is read a frame later)
                for (k, rec) in row["trace"].as_array().into_iter().flatten().skip(1).enumerate() {
                    let pad = pads.get(k).copied().unwrap_or(0);
                    fight.p2_pad = (k + 1 > grab).then_some(pad);
                    fight.frame(pad, prev);
                    prev = pad;
                    if std::env::var("BRK").is_ok_and(|v| v == format!("{name} {r}")) {
                        let [a, b] = &fight.p;
                        println!(
                            "{k}: p1 {} {} root {:.0} {:.0} fac {} yaw {} turn {} | p2 {} {} root {:.0} {:.0} side {} fac {} | PS2 {}",
                            a.mv,
                            a.frame,
                            a.root[0],
                            a.root[1],
                            a.facing,
                            a.yaw,
                            a.turn,
                            b.mv,
                            b.frame,
                            b.root[0],
                            b.root[1],
                            b.side,
                            b.facing,
                            rec
                        );
                    }
                    if k + 1 >= grab && k < grab + 40 {
                        let [a, b] = &fight.p;
                        ours.push([a.mv, b.mv]);
                        theirs.push([0, 2].map(|i| rec[i].as_u64().unwrap_or(0) as u32));
                    }
                }
                all += 1;
                if ours == theirs {
                    same += 1;
                } else {
                    let first = ours.iter().zip(&theirs).position(|(o, t)| o != t).unwrap_or(0);
                    println!(
                        "{name} {r}: from frame {first} after the grab ours {:?}, PS2 {:?}",
                        ours[first], theirs[first]
                    );
                }
            }
        }
        println!("breaks: {same} of {all} throws as PCSX2 played them (both fighters' moves, 40 frames from the grab)");
        anyhow::ensure!(same >= 33, "{same} of {all}");
        Ok(())
    }

    /// `T4_DISC=..`: no move of any list has a parry or reversal entry (a requirement code 0xEB-0x106) whose window
    /// meets the move's active frames (+0x30 / +0x31): a fighter parrying is never hitting, so the order of the two
    /// parry walks after the hit tests (0x1A63B8, P1 first on odd frames) cannot change a trade.
    #[test]
    fn no_parry_while_attacking() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let (mut lists, mut entries) = (0, 0);
        for slot in 0..80 {
            let Ok(l) = a.read_keyed(rel.entry(320 + 6 * slot)).map(|b| List(decompress(&b))) else { continue };
            lists += 1;
            for m in (0..).take_while(|&m| l.rec(8, m as usize, 52).is_some()) {
                let act = l.mv(m, 12).unwrap_or(0);
                let (first, last) = (act & 0xFF, act >> 8 & 0xFF);
                for [_, rq, _, _, win] in l.cancels(m) {
                    if rq == 0 || !l.reqs(rq as usize).iter().any(|r| (0xEB..=0x106).contains(&r.0)) {
                        continue;
                    }
                    entries += 1;
                    let (lo, hi) = (win & 0xFF, win >> 8 & 0xFF);
                    anyhow::ensure!(
                        first == 0 || hi < first || last < lo,
                        "slot {slot} move {m}: {lo}-{hi} in {first}-{last}"
                    );
                }
            }
        }
        println!("no parry while attacking: {entries} parry entries in {lists} lists");
        anyhow::ensure!(lists >= 19 && entries > 1000, "{lists} lists, {entries} entries");
        Ok(())
    }

    /// `T4_DISC=..`: parries and reversals as PCSX2 played them (`tests/t4_parries.json` from `t4core/t31/*.json`,
    /// `re/trace31.py` in session 31: P1 plays a parry row's demonstration, P2 made to read port 2's pad presses a high
    /// (1), mid (d/f+1) or low (d+4) attack DELAY frames on; row j: both jab at once; session 32, `t4core/t32`,
    /// `re/trace32.py`: Lei, King, Heihachi, Marduk's parries, every fighter's low parry (row p: d/f at frame 20) against
    /// d+4 and the low of its 0xF1 lists, Xiaoyu again as S / T rows; session 33, `re/trace33.py`, D rows: the pads read
    /// from tables by the game's frame count and each record read while the game waits at its frame's start, the same
    /// every run, in place of the PINE-timed traces of Xiaoyu's 112, Lei's 50 and Marduk's low parry): both fighters'
    /// moves per frame and the damage P2 takes (the practice HUD: a reversal's +0x288 = the attacker's damage / 2 + 25).
    #[test]
    fn parries_as_pcsx2() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let common = motion_bank(&mut a, rel.entry(19))?;
        let [jungle, flat] = practice_floors(&mut a)?;
        let Some(ps2) = crate::trace("t4_parries.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let u = |v: &serde_json::Value| -> Vec<u32> {
            v.as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u32).collect()
        };
        let (mut same, mut all, mut parried) = (0, 0, 0);
        for (name, fighter) in ps2.as_object().into_iter().flatten() {
            let slot = fighter["slot"].as_u64().unwrap_or(0) as u16;
            let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
            let own = motion_bank(&mut a, rel.entry(321 + 6 * slot))?;
            let model = practice_models(&mut a, slot)?;
            let motion = |m: u32| {
                let id = l.mv(m, 0)?;
                let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
                bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
            };
            let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
            for (r, row) in fighter["rows"].as_object().into_iter().flatten() {
                let (pads, pads2) = (u(&row["pad"]), u(&row["pad2"]));
                let start =
                    (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
                let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
                let floor = if name == "steve" { &jungle } else { &flat };
                let mut fight = Fight::on(&l, slot / 4, shape.each_ref(), start, Some((floor, at.0, at.1, [0; 2])));
                // (P2's root and facing as traced: a stance's motion turns the fighters off the roots' line)
                if let Some(b) = fight.p.get_mut(1) {
                    (b.root, b.facing) =
                        ([n(&row["root"][3]), n(&row["root"][4])], row["root"][5].as_u64().unwrap_or(0) as u16);
                    b.yaw = b.facing;
                    b.pose();
                    b.blend.mode = 0;
                }
                let (mut prev, mut ours, mut theirs) = (0, Vec::new(), Vec::new());
                // (the pads written at a record are read a frame later)
                for (k, rec) in row["trace"].as_array().into_iter().flatten().skip(1).enumerate() {
                    let pad = pads.get(k).copied().unwrap_or(0) as u16;
                    fight.p2_pad = Some(pads2.get(k).copied().unwrap_or(0) as u16);
                    fight.frame(pad, prev);
                    prev = pad;
                    ours.push([fight.p[0].mv, fight.p[1].mv]);
                    theirs.push([0, 1].map(|i| rec[i].as_u64().unwrap_or(0) as u32));
                }
                // (a record read while the game was between frames counts 2 frames or none (gp-0x6B54, `steps`) and
                // holds fields of either: it may match ours at its record or at its count)
                let (steps, mut at) = (u(&row["steps"]), 0);
                let ours: Vec<[u32; 2]> = (0..theirs.len())
                    .map(|k| {
                        at += steps.get(k).copied().unwrap_or(1) as usize;
                        let by_count = ours.get(at.saturating_sub(1)).copied().unwrap_or_default();
                        let mine = ours.get(k).copied().unwrap_or_default();
                        if theirs.get(k) == Some(&by_count) { by_count } else { mine }
                    })
                    .collect();
                // (the HUD steps only by a damage: a parried hit's 0 shows nothing)
                let dmg: Vec<u32> = fight.hits.iter().map(|h| h.1).filter(|&d| d > 0).collect();
                let want = u(&row["hits"]);
                if std::env::var_os("PARRY").is_some() {
                    let mut seq = ours.clone();
                    seq.dedup();
                    println!("{name} {r}: ours {seq:?} damage {dmg:?}");
                }
                all += 1;
                parried += usize::from(row["parried"].as_bool() == Some(true));
                if ours == theirs && dmg == want {
                    same += 1;
                } else {
                    let first = ours.iter().zip(&theirs).position(|(o, t)| o != t).unwrap_or(0);
                    println!(
                        "{name} {r}: from frame {first} ours {:?}, PS2 {:?}; damage {dmg:?}, PS2 {want:?}",
                        ours.get(first),
                        theirs.get(first)
                    );
                }
            }
        }
        println!("parries: {same} of {all} traces as PCSX2 played them ({parried} parried or reversed there)");
        anyhow::ensure!(same == all, "{same} of {all}");
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod juggle_tests {
    use super::*;

    /// `T4_DISC=..`: the Sample Combos of Steve (on the Jungle), Paul, Christie and Jin (`tests/t4_juggles.json` from
    /// `t4core/juggle_*.json`, `re/trace8.py` in session 9) per frame: both fighters' moves and frames and the dummy's
    /// height in the air (the launches 0x1B17C8, the fall 0x1AFB20, the landing), the flat arenas' floor taken from the
    /// stance's hips.
    #[test]
    fn juggles_of_all_four() -> anyhow::Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = crate::archive::Archive::open(disc.data()?)?;
        let rel = a.release;
        let common = motion_bank(&mut a, rel.entry(19))?;
        let [jungle, flat] = practice_floors(&mut a)?;
        let (underground, walls) = practice_arena(&mut a, 8)?;
        let Some(ps2) = crate::trace("t4_juggles.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN) as f32;
        let (mut rows_same, mut rows_all, mut all, mut same, mut ys) = (0, 0, 0, 0, Vec::new());
        for (name, fighter) in ps2.as_object().into_iter().flatten() {
            let slot = fighter["slot"].as_u64().unwrap_or(0) as u16;
            let l = List(decompress(&a.read_keyed(rel.entry(320 + 6 * slot))?));
            let own = motion_bank(&mut a, rel.entry(321 + 6 * slot))?;
            let model = practice_models(&mut a, slot)?;
            let motion = |m: u32| {
                let id = l.mv(m, 0)?;
                let bank: &[u8] = if id & 0x8000 != 0 { &common } else { &own };
                bank.get(*crate::motion::parse_bank(bank)?.offsets.get((id & 0x3FFF) as usize)?..)
            };
            let shape = model.each_ref().map(|m| Shape { skel: &m.bones, scale: m.scale, motion: &motion });
            for (r, row) in fighter["rows"].as_object().into_iter().flatten() {
                let pads: Vec<u16> =
                    row["pad"].as_array().into_iter().flatten().map(|p| p.as_u64().unwrap_or(0) as u16).collect();
                let trace = row["trace"].as_array().map_or(&[][..], |v| v);
                let start =
                    (row["start"][0].as_u64().unwrap_or(1) as u32, row["start"][1].as_i64().unwrap_or(900) as i32);
                let at = ([n(&row["root"][0]), n(&row["root"][1])], row["root"][2].as_u64().unwrap_or(0) as u16);
                let mut fight = Fight::on(
                    &l,
                    slot / 4,
                    shape.each_ref(),
                    start,
                    Some((
                        match name.as_str() {
                            "steve" => &jungle,
                            "christie" => &underground,
                            _ => &flat,
                        },
                        at.0,
                        at.1,
                        [0; 2],
                    )),
                );
                if name == "christie" {
                    fight.p.iter_mut().for_each(|f| f.walls = &walls);
                }
                fight.look(&row["look"]);
                let lift = n(&trace[0][5]) - fight.p[1].hips[1];
                let (mut prev, mut ok) = (0, true);
                // (the pad written at a record is read a frame later; a record is taken at the frame's end)
                for (k, rec) in trace.iter().skip(1).enumerate() {
                    let pad = pads.get(k).copied().unwrap_or(0);
                    fight.frame(pad, prev);
                    prev = pad;
                    let [a, b] = &fight.p;
                    let moves = [a.mv, a.frame, b.mv, b.frame];
                    let theirs = [0, 1, 2, 3].map(|i| rec[i].as_u64().unwrap_or(0) as u32);
                    // (a record read across the frame's move step has the next frame's moves: the next record repeats
                    // them; it is not compared)
                    let torn = trace.get(k + 2).is_some_and(|n| (0..4).all(|i| n[i] == rec[i]));
                    let next = b.y;
                    if std::env::var("JUG").is_ok_and(|v| v == format!("{name}{r}")) {
                        println!(
                            "{k}: ours {moves:?} y {:.0} hips {:.0} vy {:.0} root {:.0?} wall {:?} {} dir {} yaw {} side {} facing {} to {} p1 {:.0?} | PS2 {theirs:?} y {} hips {}",
                            next + lift,
                            b.hips[1] + lift,
                            b.vy,
                            b.root,
                            b.contact,
                            b.wall,
                            b.push_dir,
                            b.yaw,
                            b.side,
                            b.facing,
                            b.to,
                            a.root,
                            rec[4],
                            rec[5]
                        );
                    }
                    if torn {
                        continue;
                    }
                    all += 1;
                    if moves == theirs {
                        same += 1;
                        // the speed up in the air (+0x2F0)
                        let v = rec[6].as_f64().map(|v| v as f32);
                        if let (true, Some(v)) = (b.air, v) {
                            ys.push((b.vy - v).abs());
                        }
                    } else if ok {
                        ok = false;
                        println!("{name} {r} frame {k}: ours {moves:?}, PS2 {theirs:?}");
                    }
                }
                (rows_same, rows_all) = (rows_same + usize::from(ok), rows_all + 1);
            }
        }
        ys.sort_by(f32::total_cmp);
        let q = |p: f32| ys.get(((ys.len() as f32 * p) as usize).min(ys.len().saturating_sub(1))).copied();
        let (median, p90) = (q(0.5).unwrap_or(f32::MAX), q(0.9).unwrap_or(f32::MAX));
        println!(
            "juggles of all four: {rows_same} of {rows_all} rows and {same} of {all} frames as PCSX2's, the dummy's speed \
             up in the air off by {median:.1} / {p90:.1} mm a frame (median / 90 %)"
        );
        // what differs: hits on the juggled dummy that miss or land by the roots' 40-100 mm and the facing's 0.5 degrees
        // off; Christie's handstand moves; the side shortcuts in the air
        anyhow::ensure!(same >= 6062 && median == 0.0 && p90 <= 1.0, "{same} of {all} frames, {median} / {p90}");
        Ok(())
    }
}
