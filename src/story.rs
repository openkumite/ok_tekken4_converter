//! STORY BATTLE (game mode 2) flow per story index (0x2b8e60, 0x38 bytes per record, 22 records).
//! Record words: [0] fight count, [1] script pointers (one byte script per fight: 0x19 next text page, 0x04 VS screen +
//! fight, 0x1d next movie, 0x18 end of the fight's script), then (count, pointer) pairs: [2,3] page sets (1 byte each),
//! [4,5] movies (1 byte), [6,7] player costume per fight (3 bytes: fight, ?, costume mask), [8,9] fixed opponents
//! (3 bytes: fight, block, costume mask), [10,11] fixed stages (3 bytes: fight, stage), [12,13] excluded blocks (1 byte).
//! Character blocks 0x2ba620 (21 x (pointer, count) of slots); story index of a slot = slot table 0x30e100 + 0x14.
//! Other fights draw a random unused opponent block and a random unused stage of the arcade ladder (vs_screen.rs).
use serde_json::{json, Value};

const VA: usize = 0x18_0080;
const OFF: usize = 0x1080;
fn at(elf: &[u8], va: usize, n: usize) -> Option<&[u8]> { elf.get(va.checked_sub(VA)? + OFF..va - VA + OFF + n) }
fn w(elf: &[u8], va: usize) -> Option<usize> { at(elf, va, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) }

pub fn tables(elf: &[u8]) -> Value {
    let blocks: Vec<Vec<usize>> = (0..21).map(|b| {
        let (p, c) = (w(elf, 0x2ba620 + 12 * b).unwrap_or(0), w(elf, 0x2ba624 + 12 * b).unwrap_or(0));
        (0..c.min(16)).filter_map(|i| w(elf, p + 4 * i)).collect()
    }).collect();
    let story_of_slot: Vec<i64> = (0..112).map_while(|s| at(elf, 0x30e100 + 28 * s + 0x14, 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()) as i64)).collect();
    let stories: Vec<Value> = (0..22).filter_map(|m| {
        let a = 0x2b8e60 + 0x38 * m;
        let r: Vec<usize> = (0..14).map(|i| w(elf, a + 4 * i)).collect::<Option<_>>()?;
        let n = r[0].min(16);
        let scripts: Vec<Vec<u8>> = (0..n).map(|k| {
            let mut p = w(elf, r[1] + 4 * k).unwrap_or(0);
            let mut bs = Vec::new();
            while let Some(&b) = at(elf, p, 1).map(|x| &x[0]) { if b == 0x18 || bs.len() > 16 { break; } bs.push(b); p += 1; }
            bs
        }).collect();
        let list = |k: usize, stride: usize| -> Vec<Vec<u8>> {
            (0..r[2 * k].min(64)).filter_map(|i| at(elf, r[2 * k + 1] + stride * i, stride).map(|b| b.to_vec())).collect()
        };
        Some(json!({
            "scripts": scripts, "pages": list(1, 1).iter().map(|x| x[0]).collect::<Vec<_>>(), "movies": list(2, 1).iter().map(|x| x[0]).collect::<Vec<_>>(),
            "player_costume": list(3, 3).iter().map(|x| [x[0], x[2]]).collect::<Vec<_>>(),
            "opponents": list(4, 3).iter().map(|x| [x[0], x[1], x[2]]).collect::<Vec<_>>(),
            "stages": list(5, 3).iter().map(|x| [x[0], x[1]]).collect::<Vec<_>>(),
            "excluded": list(6, 1).iter().map(|x| x[0]).collect::<Vec<_>>(),
        }))
    }).collect();
    json!({"stories": stories, "blocks": blocks, "story_of_slot": story_of_slot, "boss_block": 13, "final_stage": 11})
}
