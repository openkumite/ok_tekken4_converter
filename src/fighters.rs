//! The fighters, for Tekken 4 as OpenKumite's main game (`kumite_sim::t4`): each character's first costume (slot
//! 4 c, the game's slot table: FORMATS.md 1) as one glb, its model with every motion its move list plays, and its move
//! list's tables ([`crate::moves::tables`]) with its COMMAND LIST rows.
//!
//! ```text
//! assets/t4/fighters/NN.glb   character NN's model (t4conv's `export_chr`, its pictures in one atlas as Tekken Tag's
//!                             fighters take one) and a clip per motion its moves name (`export_motion::clip`: the
//!                             first 21 bones; the clip's name the move's motion word, 0x4000 | k its own bank's k,
//!                             0x8000 | n the common bank's n)
//! assets/t4/fighters/NN.json  {"name", "roster" (its roster index: the HUD's name plate), "character", "slot", "scale" (the model's percent), "moves": the tables,
//!                             "motions": {word: {"frames", "root": per frame track 0's x, z (mm, the glb's axes:
//!                             the game's, +z forward), "pelvis": track 1's x, z the same way, "y": tracks 0 and 1's
//!                             heights, "turn": track 3's three words (the global root's turn), "at": its first frame
//!                             in NN.channels}},
//!                             "rows": [{"name", "command", "icons": the command as drawn (0xF0 xx its pictures),
//!                             "type" (+0x32: 0 a move, 5 a follow-up, 6 a header; others hidden), "demo": pads,
//!                             "pick" (+0x34: how DEFENCE plays it, 0 never), "plays": its demos' records and frames,
//!                             "inputs": the first demo's frames an input of its command is done at,
//!                             "moves": the move indices it enters}],
//!                             "rounds": the round chains (movelist.rs `rounds`: intro, win, ... with their odds),
//!                             "training": TRAINING's drills and the rows' move patterns (movelist.rs `training`),
//!                             "sounds": {move: [[frame, "file", path, volume] or [frame, "line", nibble, index,
//!                             "self" / "opp"]]} (commands 0xb9-0xbc, fighter_snd.rs), "lines": {"2" / "3" / "4":
//!                             [[path, volume] or null]} (its EE voice bank's lines), "cameras": its intro /
//!                             win-pose cameras (flyby.rs `decode_bank`; null without), "costumes": the select
//!                             screen's (index::costumes): [{"slot", "roster", "state": open / unlock / never, "show": THEATER's EMBU's glb, "file": its glb
//!                             (the first the fighter's own; null for never), "scale"}]}
//! assets/t4/fighters/NN.channels  every motion's frames, each its 69 channels (i16 LE), as `motion::sample` gives
//!                             them (the rules' own pose: `export_motion::locals`)
//! assets/t4/fighters/dummy.*  the dummy's moves in a COMMAND LIST demonstration (json and channels, no model)
//! assets/t4/fighters/NN_K.glb costume K's model alone (its clips are NN.glb's)
//! assets/t4/sound/se.json             the global SE by id: {id: [path, volume]}
//! assets/t4/sound/select_K.flac      the announcer as the character select opens (SE 0x118 + K)
//! assets/t4/sound/fx/EEEE_OOOOOO.flac   a sound of DATA.BIN entry EEEE at byte OOOOOO (the global SE, entry 3;
//!                             the fighters' EE / IOP voice banks, entries 324 / 325 + 6 s)
//! ```
use crate::archive::Archive;
use crate::{container, export_chr, export_motion, index, motion, moves};
use anyhow::{Context, Result};
use serde_json::{Value, json};

/// The characters (slot 4 c, its first costume: the slot table's ids 0-18 at slots 0-72, PAL; 18 Combot).
pub(crate) const CHARACTERS: u16 = 19;
/// A move list's file and its fighter's own motion bank and model, of slot s: + 6 s (NTSC; `Release::entry`).
const LIST_FILE: u16 = 320;
pub(crate) const COMMON_BANK: u16 = 19;
/// The dummy's move list, its motion bank after it (PAL 66 / 67; the common bank's resource 0x39, theirs 0x3A / 0x3B).
const DUMMY_LIST: u16 = 21;
/// The mannequin the dummy is drawn as (PAL 1163, 0x20DEF0) and the floor tile of the room the demonstrations play in
/// (PAL 1385, 0x20E0A0).
const DUMMY_MODEL: u16 = 874;
const ROOM_FLOOR: u16 = 1096;
/// The slot THEATER's EMBU draws Jin in (PAL 0x1E7570: game mode 10, against slot 93's model of nothing, in Hon-Maru).
const EMBU_SLOT: u16 = 38;

/// Writes every fighter (`out(path, bytes)`, paths in `assets/`) and gives the manifest's list: `{"id", "name",
/// "file", "moves"}` each.
pub fn export(
    a: &mut Archive,
    out: &mut dyn FnMut(&str, &[u8]) -> Result<()>,
    log: &dyn Fn(&str),
) -> Result<Vec<Value>> {
    let rel = a.release;
    let (names, slots) = (index::character_names(&a.elf), index::character_slots(&a.elf));
    let common = moves::motion_bank(a, rel.entry(COMMON_BANK))?;
    let (info, se) = (crate::fighter_snd::info(&a.elf, rel), a.read(rel.entry(SE_FILE))?);
    let ids = index::character_ids(&a.elf);
    let costumes = index::costumes(&a.elf, rel);
    let mut written = std::collections::BTreeSet::new();
    let mut list = vec![];
    for c in 0..CHARACTERS {
        let s = 4 * c;
        let roster = slots.get(usize::from(s)).map_or(-1, |r| r.0);
        let Some(name) = usize::try_from(roster).ok().and_then(|r| names.get(r)).cloned() else {
            continue;
        };
        if name == "Force" {
            continue;
        }
        let (file, data, channels) = fighter(a, s, &common).with_context(|| format!("{name} (slot {s})"))?;
        out(&format!("t4/fighters/{c:02}.channels"), &channels)?;
        let mut data = data;
        let faces = crate::face::export(a, s)?;
        let keyed = a.read_keyed(rel.entry(LIST_FILE + 6 * s))?;
        // (a slot without a voice bank stays silent)
        let mut bank = |k: u16| a.read(rel.entry(LIST_FILE + k + 6 * s)).unwrap_or_default();
        let (ee, iop) = (bank(4), bank(5));
        let banks =
            [(3, &se[..]), (rel.entry(LIST_FILE + 4 + 6 * s), &ee[..]), (rel.entry(LIST_FILE + 5 + 6 * s), &iop[..])];
        let (moves, lines) = sounds(&keyed, &info, usize::from(s), banks, &mut written, out)?;
        let rounds = crate::movelist::rounds(&keyed, 0, ids.get(usize::from(s)).copied().unwrap_or(0));
        if let Some(d) = data.as_object_mut() {
            d.insert("faces".into(), faces);
            d.insert("name".into(), json!(name));
            d.insert("roster".into(), json!(roster));
            d.insert("sounds".into(), moves);
            d.insert("lines".into(), lines);
            d.insert("random_lines".into(), json!(info.voice(usize::from(s)).and_then(|n| info.choices(n))));
            d.insert("rounds".into(), rounds.unwrap_or_default());
            d.insert("training".into(), crate::movelist::training(&keyed).unwrap_or_default());
            d.insert("cameras".into(), cameras(a, rel.entry(LIST_FILE + 1 + 6 * s)).unwrap_or_default());
            d.insert("hands".into(), hands(a, rel.entry(LIST_FILE + 1 + 6 * s)).unwrap_or_default());
        }
        out(&format!("t4/fighters/{c:02}.glb"), &file)?;
        // the select screen's other costumes (0x1E4038), each its model alone
        let mut outfits = vec![];
        let mut show = None;
        for (k, &(slot, state)) in costumes.get(usize::from(c)).into_iter().flatten().enumerate() {
            let (file, scale, physics) = match (k, state) {
                (0, _) => (Some(format!("t4/fighters/{c:02}.glb")), data.get("scale").cloned(), None),
                // (THEATER's EMBU's: in no select, so no costume's "file" but its "show")
                (_, "never") if slot == EMBU_SLOT => {
                    let f = format!("t4/fighters/{c:02}_{k}.glb");
                    let (glb, scale, physics) =
                        costume_glb(a, slot).with_context(|| format!("{name}'s EMBU costume (slot {slot})"))?;
                    out(&f, &glb)?;
                    show = Some(f);
                    (None, Some(json!(scale)), Some(physics))
                }
                (_, "never") => (None, None, None),
                _ => {
                    let f = format!("t4/fighters/{c:02}_{k}.glb");
                    let (glb, scale, physics) =
                        costume_glb(a, slot).with_context(|| format!("{name}'s costume {k} (slot {slot})"))?;
                    out(&f, &glb)?;
                    (Some(f), Some(json!(scale)), Some(physics))
                }
            };
            // (its roster index: the name plate of a costume that is another character, Miharu, Eddy, Panda, Lee)
            let roster = slots.get(usize::from(slot)).map(|r| r.0);
            outfits.push(json!({"slot": slot, "roster": roster, "state": state, "file": file, "scale": scale, "physics": physics, "show": show.take()}));
        }
        if let Some(d) = data.as_object_mut() {
            d.insert("costumes".into(), outfits.into());
        }
        out(&format!("t4/fighters/{c:02}.json"), &serde_json::to_vec(&data)?)?;
        log(&format!(
            "[t4] fighter {c} {name}: {} moves, {} motions, {} KB",
            data.pointer("/moves/moves").and_then(Value::as_array).map_or(0, Vec::len),
            data.get("motions").and_then(Value::as_object).map_or(0, |m| m.len()),
            file.len() / 1024
        ));
        list.push(json!({"id": c, "name": name, "file": format!("t4/fighters/{c:02}.glb"), "moves": format!("t4/fighters/{c:02}.json")}));
    }
    // (the NTSC-U numbers are by the common bank's: without the files the demonstrations are the fighter's own dummy's)
    match dummy(a, &common) {
        Ok((model, data, channels)) => {
            out("t4/fighters/dummy.glb", &model)?;
            out("t4/fighters/dummy.json", &serde_json::to_vec(&data)?)?;
            out("t4/fighters/dummy.channels", &channels)?;
        }
        Err(e) => log(&format!("[t4] the dummy's moves: {e:#}")),
    }
    match room_floor(a) {
        Ok(floor) => out("t4/room_floor.png", &floor)?,
        Err(e) => log(&format!("[t4] the demonstrations' room: {e:#}")),
    }
    // the global SE by id (the moves' sound lists, 0x226318, play them by id)
    let mut table = serde_json::Map::new();
    for id in 0..0x2AB {
        let Some((off, rate, vol)) = info.se(0, id) else { continue };
        let file = format!("t4/sound/fx/{SE_FILE:04}_{off:06x}.flac");
        if !written.contains(&file) {
            let pcm = crate::pack::guarded("a sound", || crate::fighter_snd::clip(&se, off as usize, None))?;
            let Some(pcm) = pcm.filter(|p| !p.is_empty()) else { continue };
            out(
                &file,
                &ok_converter_common::psx::flac(&ok_converter_common::psx::Pcm { rate, channels: 1, samples: pcm })?,
            )?;
            written.insert(file.clone());
        }
        table.insert(id.to_string(), json!([file, vol]));
    }
    // (the announcer as the character select opens, 0x225D60: SE 0x1118, 0x1119 in PRACTICE and TRAINING, 0x111A in
    // TEKKEN FORCE, descriptors 27-29, a file each)
    for k in 0..3u16 {
        let id = 0x118 + k;
        let (Some((off, rate, vol)), Ok(bank)) =
            (info.se(27 + usize::from(k), id), a.read(rel.entry(SELECT_VOICES + k)))
        else {
            continue;
        };
        let pcm = crate::pack::guarded("a sound", || crate::fighter_snd::clip(&bank, off as usize, None))?;
        let Some(pcm) = pcm.filter(|p| !p.is_empty()) else { continue };
        let file = format!("t4/sound/select_{k}.flac");
        out(
            &file,
            &ok_converter_common::psx::flac(&ok_converter_common::psx::Pcm { rate, channels: 1, samples: pcm })?,
        )?;
        table.insert(id.to_string(), json!([file, vol]));
    }
    out("t4/sound/se.json", &serde_json::to_vec(&table)?)?;
    Ok(list)
}

/// The intro / win-pose cameras of the fighter's motion-bank file `id` (its container's section 4, flyby.rs
/// `decode_bank`: the round moves' "camera" k, command 0x80B3 0x4000 | k).
fn cameras(a: &mut Archive, id: u16) -> Option<Value> {
    let body = a.read(id).ok()?;
    let mut keyed = body.clone();
    container::unkey(&mut keyed, id);
    let sec = container::parse(&keyed, id)?.get(4).cloned()?;
    body.get(sec.offset as usize..(sec.offset as usize).checked_add(sec.size as usize)?)
        .and_then(crate::flyby::decode_bank)
}

/// The hand poses of the fighter's motion-bank file `id` (its container's section 1, `motion::hand_poses`): each the
/// local turns (glTF quaternions x, y, z, w) of the left hand's 15 finger bones (file bones 54-68), the right's
/// (69-83) mirrored from them (0x184028, `export_motion::export_hands`).
fn hands(a: &mut Archive, id: u16) -> Option<Value> {
    let body = a.read(id).ok()?;
    let mut keyed = body.clone();
    container::unkey(&mut keyed, id);
    let sec = container::parse(&keyed, id)?.get(1).cloned()?;
    let poses = body
        .get(sec.offset as usize..(sec.offset as usize).checked_add(sec.size as usize)?)
        .and_then(motion::hand_poses)?;
    let quats = |p: &Vec<i16>| -> Vec<[f32; 4]> {
        (0..15).map(|t| crate::gltf::quat(export_motion::rot_of(p.get(3 * t..3 * t + 3).unwrap_or(&[0; 3])))).collect()
    };
    Some(json!(poses.iter().map(quats).collect::<Vec<_>>()))
}

/// The global SE bank (descriptor 0).
const SE_FILE: u16 = 3;
/// The first of the character select's three spoken lines.
const SELECT_VOICES: u16 = 0xF3;

/// Slot `s`'s move sounds (commands 0xb9-0xbc of block 7, as fighter_snd.rs's `resolve` reads the round moves'): 0xbc
/// a voice of its IOP bank n + 2 (22043 Hz), 0xba / 0xbb nibble 2-4 a line of its (0xbb: the opponent's) list, nibble 5
/// none, other nibbles and 0xb9 a global SE (the floor's steps 0x18 / 0x281 / 0x282 left out); and its lines' files.
/// `banks`: (entry, bytes) of the global SE, its EE voices, its IOP voices; `written`: the files already out.
fn sounds(
    keyed: &[u8],
    info: &crate::fighter_snd::Info,
    s: usize,
    banks: [(u16, &[u8]); 3],
    written: &mut std::collections::BTreeSet<String>,
    out: &mut dyn FnMut(&str, &[u8]) -> Result<()>,
) -> Result<(Value, Value)> {
    let mut clip = |k: usize, off: u32, size: Option<u32>, rate: u32| -> Result<Option<String>> {
        let (entry, bank) = *banks.get(k).context("no such bank")?;
        let file = format!("t4/sound/fx/{entry:04}_{off:06x}.flac");
        if !written.contains(&file) {
            let pcm = crate::pack::guarded("a sound", || {
                crate::fighter_snd::clip(bank, off as usize, size.map(|n| n as usize))
            })?;
            let Some(pcm) = pcm.filter(|p| !p.is_empty()) else { return Ok(None) };
            out(
                &file,
                &ok_converter_common::psx::flac(&ok_converter_common::psx::Pcm { rate, channels: 1, samples: pcm })?,
            )?;
            written.insert(file.clone());
        }
        Ok(Some(file))
    };
    let n = info.voice(s);
    let mut lines = serde_json::Map::new();
    if let Some((n, l)) = n.and_then(|n| Some((n, info.lines(n)?))) {
        for (k, list) in l.iter().enumerate() {
            let mut files = vec![];
            for &id in list {
                files.push(match info.se(31 + n, id) {
                    Some((off, rate, vol)) => clip(1, off, None, rate)?.map_or(Value::Null, |f| json!([f, vol])),
                    None => Value::Null,
                });
            }
            lines.insert((k + 2).to_string(), files.into());
        }
    }
    let mut moves = serde_json::Map::new();
    for (m, cmds) in crate::movelist::move_sounds(keyed) {
        let mut ev = vec![];
        for [frame, cmd, p] in cmds {
            let id = (p & 0xFFF) as u16;
            match cmd {
                0xBC => {
                    let (bank, rec) = (p >> 8, (p & 0xFF) as usize);
                    let Some(&(off, size)) =
                        n.filter(|&n| bank == n as u32 + 2).and_then(|_| info.iop_records(bank).get(rec))
                    else {
                        continue;
                    };
                    if let Some(f) = clip(2, off, Some(size), 22043)? {
                        ev.push(json!([frame, "file", f, 1.0]));
                    }
                }
                0xBA | 0xBB if (2..=4).contains(&(p >> 12)) => {
                    ev.push(json!([frame, "line", p >> 12, id, if cmd == 0xBB { "opp" } else { "self" }]))
                }
                0xBA | 0xBB if p >> 12 == 5 || matches!(id, 0x18 | 0x281 | 0x282) => {}
                _ => {
                    let Some((off, rate, vol)) = info.se(0, id) else { continue };
                    if let Some(f) = clip(0, off, None, rate)? {
                        ev.push(json!([frame, "file", f, vol]));
                    }
                }
            }
        }
        if !ev.is_empty() {
            moves.insert(m.to_string(), ev.into());
        }
    }
    Ok((moves.into(), lines.into()))
}

/// Slot `s`'s glb and its data (no name yet).
fn fighter(a: &mut Archive, s: u16, common: &[u8]) -> Result<(Vec<u8>, Value, Vec<u8>)> {
    let rel = a.release;
    let keyed = a.read_keyed(rel.entry(LIST_FILE + 6 * s))?;
    let own = moves::motion_bank(a, rel.entry(LIST_FILE + 1 + 6 * s))?;
    let tables = moves::tables(&keyed).context("not a move list")?;
    let (body, model, n, secs_range) = model_of(a, s)?;
    let physics = physics(&body, &model, n, &secs_range);
    let (glb, motions, channels) =
        animated(&tables, &own, common, &model, &mut |more| model_glb(&body, &model, n, &secs_range, more))?;
    // (the COMMAND LIST page's: the command as the game draws it, 0xF0 xx its pictures, and the row's type +0x32: 0 a
    // move, 5 a stance's follow-up, 6 a section's header shown, others not)
    let raw = crate::pack::guarded("the command list", || crate::movelist::command_list(&keyed))?;
    let rows: Vec<Value> = moves::command_rows(&keyed, s / 4, &own, common, &model, &|_| (1, 900))
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let (icons, kind) = raw.get(i).map_or((String::new(), 0), |x| (x.1.clone(), x.2));
            json!({"name": r.name, "command": r.command, "icons": icons, "type": kind, "demo": r.demo, "pick": r.pick, "plays": r.plays, "inputs": r.inputs, "moves": r.moves.iter().map(|m| m.index).collect::<Vec<_>>()})
        })
        .collect();
    Ok((
        glb,
        json!({"character": s / 4, "slot": s, "scale": model.scale, "moves": tables, "motions": motions, "rows": rows, "physics": physics}),
        channels,
    ))
}

/// A TEKKEN FORCE soldier (src/force.rs): its move list `list` (stored, not packed), its motion bank `own`, its model
/// ([`crate::chr::parse_force`]) and its pictures' GS uploads `pictures`, as a fighter's glb, data (no rows) and
/// channels.
pub(crate) fn soldier(
    list: &[u8],
    own: &[u8],
    common: &[u8],
    model: &[u8],
    pictures: &[u8],
) -> Result<(Vec<u8>, Value, Vec<u8>)> {
    let tables = moves::tables(&crate::movelist::stored(list)).context("not a move list")?;
    let model =
        crate::pack::guarded("its model", || crate::chr::parse_force(model))?.context("not a soldier's model")?;
    let (glb, motions, channels) = animated(&tables, own, common, &model, &mut |more| {
        let (glb, _) = crate::pack::guarded("its model", || {
            export_chr::export(&model, pictures, "fighter", None, None, None, more)
        })?;
        crate::pack::atlased(&glb, false).context("its pictures")
    })?;
    // (its own number: the Force slots' (76-91) first, 76 / 4)
    Ok((
        glb,
        json!({"name": "SOLDIER", "character": 19, "scale": model.scale, "moves": tables, "motions": motions, "rows": []}),
        channels,
    ))
}

/// What a model's glb takes more: the clips (`export_chr::export`'s `more`).
type More<'a> = &'a mut dyn FnMut(&mut crate::gltf::Builder, usize);

/// The glb (`glb(clips)`: the model with the clips added) of every motion word the move `tables` name, from the own
/// bank `own` (0x4000 | k) or `common` (0x8000 | n), and the motions' data and channels.
fn animated(
    tables: &Value,
    own: &[u8],
    common: &[u8],
    model: &crate::chr::Model,
    glb: &mut dyn FnMut(More) -> Result<Vec<u8>>,
) -> Result<(Vec<u8>, Value, Vec<u8>)> {
    let (clips, motions, channels) = motions(tables, own, common);
    let bones = model.bones.clone();
    let glb = glb(&mut |b, base| {
        for (w, frames) in &clips {
            export_motion::clip(b, base, &bones, bones.len().min(21), frames, 60.0, &w.to_string());
        }
    })?;
    Ok((glb, motions, channels))
}

/// A motion word's frames as a clip takes them.
type Clip = (u32, Vec<[i16; motion::CHANNELS]>);

/// Every motion word the move `tables` name (from `own` or `common`, as [`animated`]): its clip's frames, the motions'
/// data and channels.
fn motions(tables: &Value, own: &[u8], common: &[u8]) -> (Vec<Clip>, Value, Vec<u8>) {
    let words: std::collections::BTreeSet<u32> = (tables.get("moves").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|m| m.get(0)?.as_u64())
        .map(|w| w as u32 & 0xFFFF)
        .collect();
    let bank_of = |w: u32| -> Option<&[u8]> {
        let bank: &[u8] = if w & 0x8000 != 0 { common } else { own };
        bank.get(*motion::parse_bank(bank)?.offsets.get((w & 0x3FFF) as usize)?..)
    };
    let mut motions = serde_json::Map::new();
    let (mut clips, mut channels) = (vec![], vec![]);
    for &w in &words {
        let Some(m) = bank_of(w) else { continue };
        // (z as the game places the root, `export_motion::pose` checked against PCSX2: forward is +z, the model's front;
        // `clip` negates tracks 0 and 1's z for t4conv's gallery, so they go in negated)
        let frames: Vec<[i16; motion::CHANNELS]> = (0..motion::frames(m).max(1))
            .map(|k| {
                let mut f = motion::sample(m, k);
                (f[2], f[5]) = (f[2].saturating_neg(), f[5].saturating_neg());
                f
            })
            .collect();
        let root: Vec<[i32; 2]> = frames.iter().map(|f| [i32::from(f[0]), -i32::from(f[2])]).collect();
        let pelvis: Vec<[i32; 2]> = frames.iter().map(|f| [i32::from(f[3]), -i32::from(f[5])]).collect();
        // (tracks 0 and 1's heights, and track 3: the global root's turn the glb's file roots carry, for the blend)
        let y: Vec<[i32; 2]> = frames.iter().map(|f| [i32::from(f[1]), i32::from(f[4])]).collect();
        let turn: Vec<[i16; 3]> = frames.iter().map(|f| [f[9], f[10], f[11]]).collect();
        // (every channel as the motion has it, for the rules' own pose: `export_motion::locals`)
        let at = channels.len() / (2 * motion::CHANNELS);
        for k in 0..motion::frames(m).max(1) {
            channels.extend(motion::sample(m, k).iter().flat_map(|v| v.to_le_bytes()));
        }
        motions.insert(
            w.to_string(),
            json!({"frames": motion::frames(m), "root": root, "pelvis": pelvis, "y": y, "turn": turn, "at": at}),
        );
        clips.push((w, frames));
    }
    (clips, motions.into(), channels)
}

/// The dummy's own list (0x206648, 51 moves on the common bank and its own) and the mannequin it is drawn as: what a
/// COMMAND LIST row's demonstration has in place of the dummy's fighter. Its glb, data and channels.
fn dummy(a: &mut Archive, common: &[u8]) -> Result<(Vec<u8>, Value, Vec<u8>)> {
    let rel = a.release;
    let list = a.read(rel.entry(DUMMY_LIST))?;
    let tables = moves::tables(&crate::movelist::stored(&list)).context("not a move list")?;
    // (a container padded past its last section, which `container::parse` turns down: the first of its (offset, size)s)
    let file = a.read_keyed(rel.entry(DUMMY_LIST + 1))?;
    let word = |o: usize| Some(u32::from_le_bytes(file.get(o..o + 4)?.try_into().ok()?) as usize);
    let own = word(4).zip(word(8)).and_then(|(at, n)| file.get(at..at.checked_add(n)?));
    let own = own.filter(|b| motion::parse_bank(b).is_some()).context("not a motion bank")?;
    let (body, model, n, secs) = model_in(a, rel.entry(DUMMY_MODEL))?;
    let (glb, motions, channels) =
        animated(&tables, own, common, &model, &mut |more| model_glb(&body, &model, n, &secs, more))?;
    Ok((
        glb,
        json!({"name": "DUMMY", "character": 19, "scale": model.scale, "moves": tables, "motions": motions, "rows": []}),
        channels,
    ))
}

/// The floor tile's png of the room a COMMAND LIST row's demonstration plays in.
fn room_floor(a: &mut Archive) -> Result<Vec<u8>> {
    let tile = a.read_keyed(a.release.entry(ROOM_FLOOR))?;
    let tile = crate::tim2::scan(&tile).into_iter().next().context("no floor tile")?;
    Ok(crate::gltf::png_bytes(tile.width, tile.height, &tile.rgba))
}

/// Slot `s`'s model file, its model, the model's section and the file's sections' ranges.
pub(crate) type Sections = Vec<std::ops::Range<usize>>;
pub(crate) fn model_of(a: &mut Archive, s: u16) -> Result<(Vec<u8>, crate::chr::Model, usize, Sections)> {
    let id = a.release.entry(LIST_FILE + 2 + 6 * s);
    model_in(a, id)
}

/// File `id`'s model, as [`model_of`].
fn model_in(a: &mut Archive, id: u16) -> Result<(Vec<u8>, crate::chr::Model, usize, Sections)> {
    let body = a.read(id)?;
    // (parse reads the keyed header: key a copy again)
    let mut k = body.clone();
    container::unkey(&mut k, id);
    let secs = container::parse(&k, id).with_context(|| format!("file {id}: not a fighter's file"))?;
    let ranges: Sections =
        secs.iter().map(|s| s.offset as usize..(s.offset as usize).saturating_add(s.size as usize)).collect();
    let (n, model) = (0..ranges.len())
        .find_map(|n| {
            Some((n, body.get(ranges.get(n)?.clone()).filter(|b| crate::chr::is_chr(b)).and_then(crate::chr::parse)?))
        })
        .with_context(|| format!("file {id}: no model"))?;
    Ok((body, model, n, ranges))
}

/// The glb of a model (section `n` of `body`) with `more` added, its pictures in one atlas: as t4conv's gallery, its
/// cloth (section n + 9), the cloth's pictures (n + 10), its own pictures (n - 3).
fn model_glb(
    body: &[u8],
    model: &crate::chr::Model,
    n: usize,
    secs: &Sections,
    more: &mut dyn FnMut(&mut crate::gltf::Builder, usize),
) -> Result<Vec<u8>> {
    let range = |k: usize| secs.get(k).cloned();
    let sec = |k: usize| range(k).and_then(|r| body.get(r)).unwrap_or_default();
    let cloth = crate::cloth::parse(sec(n + 9), sec(n + 12));
    let own_tex = n.checked_sub(3).and_then(range).filter(|r| !r.is_empty());
    let (glb, _) = crate::pack::guarded("its model", || {
        export_chr::export(model, body, "fighter", cloth.as_ref(), range(n + 10), own_tex.clone(), more)
    })?;
    crate::pack::atlased(&glb, false).context("its pictures")
}

/// Slot `s`'s model alone (another costume: the clips are its character's first costume's), as [`model_glb`], and
/// its percent.
fn costume_glb(a: &mut Archive, s: u16) -> Result<(Vec<u8>, f32, Value)> {
    let (body, model, n, secs) = model_of(a, s)?;
    Ok((model_glb(&body, &model, n, &secs, &mut |_, _| {})?, model.scale, physics(&body, &model, n, &secs)))
}

/// The attachments' physics of a model (section `n` of `body`; 0x244A10, 0x2444C8, 0x244220): `attach` the slot of
/// each attachment bone (file bones from `first` on), `chains` section n + 11's records (20 bytes: i16 slot, i16 drop,
/// u8 inertia, u8 pull, i16 length, i16 limits x4 (degrees), i8 x3 (stretch up / down, wind, percent), u8 flags; 0x244738),
/// `shapes` the CHO section's (n + 6) collision bodies (0x40 bytes: u32 type, u32 id, u32 game node (file bone + 1), 0,
/// f32 radii x4, euler x4, place x4) and `lists` its lists (u32 slot, u32 count, u32 shape each): the shapes each
/// attachment's slot collides with; `rest` each attachment bone's angles (x, y, z, radians: the file's own); `cloth`
/// its cloth ([`crate::cloth`]; null without).
fn physics(body: &[u8], model: &crate::chr::Model, n: usize, secs: &Sections) -> Value {
    let sec = |k: usize| secs.get(k).and_then(|r| body.get(r.clone())).unwrap_or_default();
    let (u32_at, i16_at) = (
        |d: &[u8], o: usize| d.get(o..o + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes),
        |d: &[u8], o: usize| d.get(o..o + 2).and_then(|b| b.try_into().ok()).map_or(0, i16::from_le_bytes),
    );
    let f32_at = |d: &[u8], o: usize| f32::from_bits(u32_at(d, o));
    let p = sec(n + 11);
    let chains: Vec<Value> = (0..(u32_at(p, 0) as usize).min(p.len() / 20))
        .map(|k| {
            let r = 4 + 20 * k;
            let b = |o: usize| p.get(r + o).copied().unwrap_or(0);
            json!([
                i16_at(p, r),
                i16_at(p, r + 2),
                b(4),
                b(5),
                i16_at(p, r + 6),
                i16_at(p, r + 8),
                i16_at(p, r + 10),
                i16_at(p, r + 12),
                i16_at(p, r + 14),
                b(16) as i8,
                b(17) as i8,
                b(18) as i8,
                b(19)
            ])
        })
        .collect();
    let c = sec(n + 6);
    let (mut shapes, mut lists) = (vec![], vec![]);
    if c.starts_with(b"CHO") {
        let (count, at) = (u32_at(c, 0x30) as usize, u32_at(c, 0x34) as usize);
        for k in 0..count.min(c.len() / 0x40) {
            let r = at + 0x40 * k;
            let v = |o: usize| [f32_at(c, r + o), f32_at(c, r + o + 4), f32_at(c, r + o + 8)];
            shapes.push(json!({"type": u32_at(c, r), "id": u32_at(c, r + 4), "node": u32_at(c, r + 8), "radii": v(0x10), "turn": v(0x20), "at": v(0x30)}));
        }
        let (count, mut at) = (u32_at(c, 0x38) as usize, u32_at(c, 0x3C) as usize);
        for _ in 0..count {
            let m = (u32_at(c, at + 4) as usize).min(c.len() / 4);
            lists.push(json!([u32_at(c, at) as i32, (0..m).map(|i| u32_at(c, at + 8 + 4 * i)).collect::<Vec<_>>()]));
            at += 8 + 4 * m;
        }
    }
    let attach: Vec<i32> = model.bones.iter().skip(model.first_attach).map(|b| b.slot).collect();
    // (each attachment's rest angles as the file holds them: 0x18E2E8's M0 is their euler turn, 0x18D9E0)
    let rest: Vec<[f32; 3]> = model.bones.iter().skip(model.first_attach).map(|b| b.r).collect();
    let cloth = crate::cloth::parse(sec(n + 9), sec(n + 12)).map(|c| c.json);
    json!({"first": model.first_attach, "attach": attach, "chains": chains, "shapes": shapes, "lists": lists, "rest": rest, "cloth": cloth})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `T4_DISC=... cargo test --release embus_jin`: THEATER's EMBU's Jin, his model finer than the select's.
    #[test]
    fn embus_jin() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let costumes = index::costumes(&a.elf, a.release);
        assert_eq!(costumes.get(9).and_then(|c| c.get(2)), Some(&(EMBU_SLOT, "never")));
        let (show, own) = (costume_glb(&mut a, EMBU_SLOT)?.0.len(), costume_glb(&mut a, 36)?.0.len());
        assert!(show > own, "{show} bytes, his first {own}");
        Ok(())
    }

    /// `T4_DISC=... cargo test --release dummys_moves`: the dummy's list as PCSX2 has it in PRACTICE (0x5CD800): 51 moves, its first the common bank's stance, 21 its own.
    #[test]
    fn dummys_moves() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let rel = a.release;
        let common = moves::motion_bank(&mut a, rel.entry(COMMON_BANK))?;
        let (glb, data, channels) = dummy(&mut a, &common)?;
        let moves = data.pointer("/moves/moves").and_then(Value::as_array).context("no moves")?;
        let word = |m: usize| moves.get(m)?.get(0)?.as_u64().map(|w| w & 0xC000);
        assert_eq!((moves.len(), word(0), word(21)), (51, Some(0x8000), Some(0x4000)));
        let motions = data.get("motions").and_then(Value::as_object).context("no motions")?;
        let named: std::collections::BTreeSet<_> =
            moves.iter().filter_map(|m| m.get(0)?.as_u64()).map(|w| w & 0xFFFF).collect();
        assert_eq!(motions.len(), named.len(), "a motion missing");
        assert!(!channels.is_empty());
        // (the mannequin carries a clip of each)
        let len = u32::from_le_bytes(glb.get(12..16).context("no glb")?.try_into()?) as usize;
        let doc: Value = serde_json::from_slice(glb.get(20..20 + len).context("no glb")?)?;
        assert_eq!(doc.get("animations").and_then(Value::as_array).map(Vec::len), Some(motions.len()));
        Ok(())
    }

    /// `T4_DISC=... cargo test --release demo_room`: the mannequin (a model of the fighters' bones, no more) and the
    /// floor's 64 x 64 tile.
    #[test]
    fn demo_room() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let id = a.release.entry(DUMMY_MODEL);
        let (_, model, ..) = model_in(&mut a, id)?;
        assert_eq!((model.bones.len(), model.first_attach, model.scale), (110, 110, 100.0));
        let png = room_floor(&mut a)?;
        // (a png's IHDR: its width and height)
        assert_eq!(png.get(16..24), Some(&[0, 0, 0, 64, 0, 0, 0, 64][..]));
        Ok(())
    }

    /// `T4_DISC=... cargo test --release select_voices`: the select's three lines are the files their descriptors size.
    #[test]
    fn select_voices() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let info = crate::fighter_snd::info(&a.elf, a.release);
        for (k, seconds) in [(0u16, 3.2), (1, 1.9), (2, 1.4)] {
            let (off, rate, _) = info.se(27 + usize::from(k), 0x118 + k).context("no line")?;
            let bank = a.read(a.release.entry(SELECT_VOICES + k))?;
            let pcm = crate::fighter_snd::clip(&bank, off as usize, None).context("no clip")?;
            let t = pcm.len() as f32 / rate as f32;
            assert!((t - seconds).abs() < 0.3 && pcm.iter().any(|s| s.unsigned_abs() > 4000), "line {k}: {t} s");
        }
        Ok(())
    }

    /// `T4_DISC=... cargo test --release force_page`: file 13 holds TEKKEN FORCE's HOW TO PLAY page's two texts.
    #[test]
    fn force_page() -> Result<()> {
        let Some(path) = std::env::var_os("T4_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut a = Archive::open(disc.data()?)?;
        let m = crate::menu::messages(&a.read(13)?);
        println!("{m:#?}");
        assert!(m.len() >= 2 && m.iter().take(2).all(|t| t.to_lowercase().contains("target")), "{m:?}");
        Ok(())
    }
}
