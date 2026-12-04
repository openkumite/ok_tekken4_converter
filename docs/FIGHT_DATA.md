# Tekken 4 (PS2, Europe SCES-50878, PAL) — fight data: the move list

Jobs t4core1, t4core2, 2026-12-02. Disc: Tekken 4 Europe (SCES-50878). Memory address = ELF file offset + 0x17F000.
**[V]** verified (PCSX2 or code), **[C]** read in code, **[H]** hypothesis from the data, **[?]** open.
Scripts: `t4core/re/` (t4ml.py blocks, sim4.py the frame model, trace4.py PCSX2 traces, hd.py / ed.py code handlers, reqcount.py / ctx.py code use, fn.sh call graph).
Converter: `t4core_conv` (branch `core` of ok_tekken4_converter): `src/moves.rs` (`command_rows`), test
`moves::tests::command_lists_play_their_moves` (T4_DISC; expectations `tests/t4_practice_rows.json`).

Arenas, walls, floors, people, music: `t4/FORMATS.md` (jobs t4conv .. t4walls6). Characters' models and motions:
README.md (chr.rs / motion.rs / export_*).

## 1. Where a fighter's data is [V]

Character slot s (0..93; 24 fighters, Force copies, costumes): NTSC entries 320 + 6 s .. 325 + 6 s, PAL = NTSC + 289
(`index::Release::entry`). 320 + 6 s = **the move list**, 321 = the slot's own motion bank, 322 the model, 325 the
voice bank. The common motion bank is NTSC 19 / PAL 64. Slots (t4conv's model table): 0 Paul, 4 Law, 8 Lei, 12 King,
16 Yoshimitsu, 20 Nina, 24 Hwoarang, 28-30 Xiaoyu, 31 Miharu, 32 Christie, 34 Eddy, 36-39 Jin, 40 Julia, 44 Kuma,
45 Panda, 48 Bryan, 52 Heihachi, 56 Kazuya, 60 Violet, 62 Lee, **64 Steve**, 68 Marduk, 72 Combot (move list PAL
609 + 6 s); slot s + 1 is the second costume
(byte-identical list).

The move list file: the first 4 KiB keyed (`container::unkey` with the entry's number; `archive::read`'s test misses
it: `Archive::read_keyed`), then LZSS (`movelist::decompress`, t4conv). Decompressed (Steve 273 756 bytes):

| Offset | Content |
|---|---|
| +0x14 | 33 u32 **shortcuts** (move indices): 0 the round dispatcher, 1 the stance (Paul 0x81, Steve 0x81), ... [V t4conv] |
| +0xDC | 22 x `{u32 offset from +0x1A0, u32 count}`: the blocks (in RAM the offsets become pointers; header in RAM = fighter +0x58) [V] |
| +0x154/+0x158 | = block 15 (the COMMAND LIST) |
| +0x1A0 | the blocks' data; strings of block 15 are offsets from +0x1A0 |

## 2. The blocks (record sizes from the offsets; Paul / Steve counts)

| Block | Size | Paul / Steve | What | Level |
|---|---|---|---|---|
| 0 | 80 | 208 | **reactions**: 6 x u32 pushback/reaction kinds, ..., then u32 move ids per hit situation (+0x34..: 7 ids `0x00110009`-type = (u16 move, u16 ?)) | [H] |
| 1 | 4 | 979 | **requirements**: `u16 code, u16 param`, lists end with code 0x107; code 0 = none | [V] |
| 2 | 12 | 436 | **hit records**: `u32 requirement list, u32 damage, u32 reaction (block 0)`; a move's chain runs from move +0x18 to the first record whose list is empty (335 in both lists = only 0x107) | [V PCSX2] |
| 3 | 12 | 124 | pushback curves `{u16, u16, u16 count, u16 ?, u32 first of block 4}` (TTT-like) | [H] |
| 4 | 2 | 990 | pushback curve values | [H] |
| 5 | 20 | 5221 | **cancels** (per move from +0x0C) | [C] |
| 6 | 20 | 1190 | **group cancels** (lists shared by many moves, jumped into by 0x8003) | [C] |
| 7 | 8 | 2275 | **timed commands** of a move (+0x24): `u16 frame, u16 cmd 0x8000|c, u16 param, 0`, list ends at frame 0 (hands 0xAD-0xB0, sounds 0xB9-0xBC, camera 0x80B3, ...) | [V t4conv] |
| 8 | 52 | 1049 / 1071 | **moves** | [C/H] |
| 9 | 2 | 810 | ? (u16 bit sets: 0x4000, 0x2000 ...) | [?] |
| 10 | 8 | 121 / 120 | **motion inputs**: `u16 frames, u16 steps, u32 first step of block 11` | [C] |
| 11 | 4 | 665 / 661 | motion input steps: commands as block 5's, oldest first | [C] |
| 12 | 2 | 2269 | u16 lists: the COMMAND LIST demonstrations' indices into block 13 (from row +0x28, count +0x2A); before them the CPU's move lists (0x0C01+ markers, move indices) | [V rows / H CPU] |
| 13 | 20 | 77 / ... | **demonstrations**: `u32 ?, 0, 0, u16 ?, u16 steps, u32 first step of block 14` | [V] |
| 14 | 4 | 754 | demonstration steps: `u16 pad, u8 frames, u8 flags` (pad = PS2 bits as read: square 0x80 = 1, triangle 0x10 = 2, cross 0x40 = 3, circle 0x20 = 4, up 0x1000, right 0x2000, down 0x4000, left 0x8000; P1 side) | [V by walking them] |
| 15 | 56 | 81 / 98 | **COMMAND LIST** rows (t4conv `command_list`) | [V] |
| 16, 17, 18 | 4 | 24, 81, 3 | u16 pairs into block 12 (combo / sample lists of the practice menus) | [H] |
| 19-21 | - | 0 | empty | |

## 3. The move record (block 8, 52 bytes)

| Offset | Field | Evidence |
|---|---|---|
| +0x00 u32 | motion: 0x4000 \| k = own bank slot k, 0x8000 \| n = common bank n (0x19FA08) | [V t4conv] |
| +0x04 u32 | posture / state bits: 0x842 standing, 0x1052 crouching, 0x7402 airborne, 0x6084 / 0x6A84 down; 0x10000 / 0x20000 / 0x80000 extra | [H] |
| +0x08 u32 | **hit level and properties**: low byte 0x12 high / 0x17 mid / 0x0F low / 0x1F special mid? / 0x07 unblockable?, byte 1 = 4 high, 2 mid, 1 low, 3 ?, 6 ?; 0x00800000 on jabs, 0x00400000 on throws, 0x00200000, 0x001C0000 | [H, Steve: 1 = 0x00800412, d/b+2 = 0x10F, d/f+2 = 0x217] |
| +0x0C u32 | first cancel entry (block 5) | [C 0x1A0658] |
| +0x10 u32 | low half: the move after this one ends (0x8000 \| k = shortcut k: 0x8001 back to the stance) | [V t4conv] |
| +0x14 u32 | low half the record's number + 1 (Steve 0xC000 \| n + 1), high half ? (0x2B7A, 0xC64D) | [H] |
| +0x18 u32 | **first hit record** (block 2), 0 = none | [V data] |
| +0x1C u32 | 0, or bytes (0x00, 0x09, 0x26, 0x23) on reactions [?] | |
| +0x20 u32 | voice / sound list (0xFFFFFFFF none) [H] | |
| +0x24 u32 | timed command list (block 7), 0xFFFFFFFF none | [V t4conv] |
| +0x28 u32 | flags; bits 28-31: 0x3, 0xB (throws, stances), 0x1, 0x9 [?] | |
| +0x2C u32 | **hit bones** [H]: bytes (end0, start0, end1, start1), e.g. 0x08 / 0x0C / 0x0B / 0x13-0x14 (TTT's +0x28 layout) | |
| +0x30 u8, +0x31 u8 | **first and last active frame** [H]: Steve 1 = 8-8, 2 = 10-10, d/f+2 = 14-16, Hellfire 66-69, Gatling Gun's ten hits 16, 23, 28 .. 68 | |
| +0x32 u16 | ? (0, 1, 5) | |

Recovery = the motion's frame count (the bank's motion length) after the last active frame [?: whether a move's
length is its motion's, as in Tekken 3 / Tag, is not traced].

## 4. Cancels (blocks 5 and 6, 20 bytes) [C 0x1A0658, 0x19DEA0]

```
+0x00 u32 command | +0x04 u32 requirement list (block 1) | +0x08 u32 destination (move, or 0x8000 | shortcut)
+0x0C u32 option (0x40, 0x102, 0x104, 0x18F, 0x193, 0x8104 ...; & 0x3C00 == 0x2400 stops the walk; & 0x3F == 0x10 ...)
+0x10 u8 window first frame | +0x11 u8 window last frame (0xFF open) | +0x12 u8 ? (1, 0x17, 0x0F, 8, 3: starting frame?) | +0x13 u8 (non-zero: the input test passes at once)
```

The walker 0x1A0658 (fighter's current frame in s3): an entry is tried when first <= frame <= last; then the input
test 0x19DEA0, the requirement test 0x1B51B0, 0x1A4620, then 0x1A05E0 takes it. Special commands (u16 at +0):
0x8000 end, **0x8003 = go into group list +0x08 of block 6** (block 6 header +0x10C), 0x8004 = come back from it,
0x8001 forward dash (f, N, f in the history), 0x8002 back dash, **>= 0x8005 a motion input**: block 10 record
`cmd - 0x8005` (header +0x12C), its steps matched from the last one backwards through the input history.

Command word: **low half = directions**, numpad bits `1 << n` relative to the facing (0x2 d/b, 0x4 d, 0x8 d/f, 0x10 b,
0x20 neutral, 0x40 f, 0x80 u/b, 0x100 u, 0x200 u/f), any of them passes; 0x400 = must also be the newly entered
direction; 0x800-0x4000 the shoulder buttons. **High half = buttons**: bits 0-3 buttons 1-4 newly pressed, 4-7 held,
8-11 released; 0x1000 any of, 0x2000 all of them pressed now (each also held); 0x4000-0x4004 special (no press, no
hold, ...). High half 0 = no button: held directions (walks, crouch) and automatic entries (command 0, taken as soon
as the window and requirements allow: e.g. Steve's ducking 308 -> 309 at frame 4).

## 5. Input as the fighter keeps it [C 0x19DBE0, 0x19DA70]

Per frame 0x19DBE0 (side, pad held, pad new): +0x6CA buttons (new 1/2/4/8, held 0x10-0x80, released 0x100-0x800;
square 1, triangle 2, cross 3, circle 4), +0x6CC the held direction `1 << numpad` (by the table at 0x30AF10 + 18 x
side: the pad turned to the facing), +0x6CE the direction newly entered, the shoulder bits; +0x6D4 the pad.
0x19DA70 logs: a 256-entry ring (+0x6EA buttons, +0x8EA directions, +0xAEA new directions; index +0x6DC) and a
25-entry change log (+0xCEA, +0xD1C, +0xD4E; index +0x6E0). Motion inputs and dashes read the ring.

## 6. COMMAND LIST rows (block 15, 56 bytes) [V]

`+0x00..+0x24` string offsets (+0x04 English name, +0x10 English command; others the other languages), `+0x28 u16`
first demonstration in block 12, `+0x2A u16` how many (a row needing a stance first has 2: the stance's, then its),
`+0x2C u16` the follow-up's demonstration or 0xFFFF, `+0x2E u16` row - 1, `+0x30 u16` 1, `+0x32 u16` type (0 move, 5
stance follow-up, 6 header, 1/2 costume rows, 7 / 8 / 4 hidden: duplicates, samples, DUMMY), `+0x34 u16` 0-3,
`+0x36 u16` row number.

Command glyphs (0xF0 xx; font 6): `@`-`G` d/b d d/f b f u/b u u/f tapped, `H`-`O` the same held; `U` 1, `V` 2, `W`
1+2, `X` 3, `\` 4, `` ` `` 3+4, `^` 2+4, `Y` 1+3 [V by the demonstrations' pads: Steve's clinch = 2+4, position change
= 1+3, quick spin = 3+4]; `]` and the rest [?].

## 7. Hit records and damage [V PCSX2, 16 rows: RE.md]

A move's chain from +0x18: records `{requirements, damage, reaction}`; the first whose requirements pass is the hit.
Gates seen: 0xE9 (same damage, another reaction: counter hit? [H]), 0x79 k (opponent is character k? [H]), 0x18 d
(distance < d mm: close reaction [H]). Damage 0x4000 = a throw's grab (the throw's damage is in its throw moves).
Steve (walked from his COMMAND LIST demonstrations, PCSX2's HUD agrees): 1, 2 = 5, 12; 1, 1 = 5, 3; 2, 2 = 12, 12; d/f+2 = 13; d/f+1 = 8; d+1 = 20;
d/b+2 = 17; Hellfire 70; f,F+2 = 25.

## 8. The fighter struct as the move code sees it [V PCSX2, job t4core2]
P1 = **0x2AA260** (a0 of the fighter step 0x199FA0), P2 = +0xF20 (t4/FORMATS.md 10 counts from +0x60). Root x, z +0x00,
+0x08 (floats, copies +0x14, +0x1C). +0x40 character (Paul 0, Christie 8, Steve 16 = slot / 4), +0x58 move-list
header, +0x60 the opponent, +0x88 where the opponent is (0 in front, 1, 2 behind, 3: quadrant of the angle +0x8A;
PCSX2: 1/3/2 after Paul's sidestep throws), +0x80 / +0x82 the opponent's bearing (signed / absolute, 0x4000 = 90 deg),
+0x94 the move's frame, +0x9C / +0xA2 frame counters, +0xC0 the current move (pointer into block 8), +0xC8 state
flags, +0x154 the current move's hit level (move +0x08 low half), +0x156 guard bits, +0x16A / +0x2D6 / +0x2D8 /
+0x2DA / +0x2DC / +0x2DE / +0x2E0 the move script's variables, +0x19D the CPU plays it, +0x19E the CPU's input byte
(0 for a human), +0x1C4 / +0x20C the distance to the opponent (mm), +0x254 got hit, +0x257 hit / reaction started,
+0x258 my attack connected this frame (read by the next frame's walk), +0x25F a move started, +0x322 the frame a
taken entry waits for, +0x328 / +0x334 the taken entry's move, +0x6CA.. input (5), +0x6DC history index (one a frame).
Move +0x1C low byte in RAM = the motion's frame count (the loader fills it; 0 in the file). Practice HUD: 0x2AFF80 the
last hit's damage, 0x2AFF94 the combo's.
Positions [V PCSX2, job t4core3]: the root +0x00 / +0x08 holds still during a move and jumps by the move's root motion
(motion track 0, z forward, mm) when it ends or switches to another motion (Steve's 259 / 260 -> 276: +496 mm); the
body in between is root + the motion's track 0 at the frame. +0x20C (the distance codes 0x18-0x1C and the hit records
test) follows the bodies (Steve's jab: 1025 -> 876 mm), and the fighters' push-out keeps them apart (Steve's 259 holds
at ~880 mm while its motion goes 500 mm forward); a hit moves the opponent's root back every frame (276: 900 -> 1760).
Select screen (versus / practice): a record per side at 0x36EA40 / 0x36EAA8: cursor column, row, character, then four
words of the picked slot (character * 4 + costume) and +0x40 the same; written before the stage select, they pick the
fighters loaded (how Jin, locked in the save, was traced: 9 / slot 36).

## 9. The frame of the move system [V PCSX2: 291 rows of Steve, Paul, Christie]
Per frame (0x1A1890 -> 0x1A1D90): the pad (seen 2 frames after PINE writes it) -> 0x19DBE0 / 0x19DA70; **if no entry
is waiting**, the current move's list is walked at the move's current frame f (0x1A0658): an entry is tried when
+0x10 <= f <= +0x11; +0x13 != 0 skips the input test; a list holding a code 0xEB-0x7FFF is skipped (another walker's,
0x1B51B0); the requirements are ANDed (0x1A4620) — a code with 0x8000 is an **effect** (true here, run by 0x1C15A8
when the entry is taken); option `& 0x3C00 == 0x2400` = run the effects and walk on, else the entry is taken and
**waits until f >= +0x12** (input buffering: Steve's d/f+1, 1 pressed at frame 11 starts 403 at frame 16). Then the
move switches (option & 0x400: the new move goes on from f + 1 — same motion, Steve 259 -> 260 at 7; else frame 1),
or f advances; past the motion's length the move ends into +0x10 (0x8000 | k = shortcut k) and that move's list is
walked at frame 1 in the same frame (Paul's 390 -> 146 -> 183 shows 183 at once). The hit test comes after: a hit
sets +0x258 for the next frame's walk (Steve's 352 -> 353 on hit, code 0x1E). The 0x8000 end entry's +0x10 is not
the move's length (276: 31, the motion 40 frames; PCSX2 ends it at 40) [?: a press from +0x10 - 5 ends early].

## 10. Requirement codes (block 1; 0x1B5300, jump table 0x30C130) and effects (0x1C15A8, table 0x30CA50)
Uses over the 23 cast lists: 19 427 (`re/reqcount.py`), by context `re/ctx.py`. Handlers read for codes holding
**99.3 %** of the uses (`re/hd.py`, `re/ed.py` dump them); s = me, o = the opponent, p = the parameter.
[V] = needed and confirmed by the PCSX2 rows (section 9), [C] read in code.

| Code | Test | |
|---|---|---|
| 0, 0x5D, 0x76, 0xD2 | true; 0x3F, 0x6E, 0xDF-0xE4 false | [C] |
| 2-0x13 | s+0x258 (my grab connected), o's class == code and s+0x1C4 <= p. Class (0x1B538C, cached per frame in s+0x1A2[o+0x3E]): s+0x82 < 0x2AAA (o in front): o+0xC8 & 0x80 -> 0xA (& 0x200: 0xE), & 0x40 -> 2, & 0x20 -> 6; s+0x82 >= 0x5556 and o+0xC8 & 2 -> 0x12 (o+0x88 != 0: 0x13); between: none. To the base o+0x88 adds 0 / 2 / 3 / 1 for 0 / 1 / 3 / 2 (Steve's 553 -> 476 class 2; Paul's 427 -> 795 / 799 / 805 classes 4 / 5 / 3) | [V 2-5] |
| 0x14-0x17 | the same, class 2 or 6 / 3 or 7 / 4 or 8 / 5 or 9 (0x1B55D0, 0x1B582C, 0x1B5A88, 0x1B5CE4: Paul's 308 -> 861 tackle, 0x14 within 1408) | [V 0x14] |
| 0x18 / 0x1A, 0x19 / 0x1C | s+0x20C <= p / >= p (mm) | [C] |
| 0x1E | s+0x258 (my hit connected) and s+0x154 & o+0x156 == 0 (not guarded) | [V] |
| 0x1F, 0x20 | o+0x256, s+0x259 | [C] |
| 0x26 | o+0xC8 & 0x407 == 2 | [C] |
| 0x2D | s+0x82 > 0x4000: my back to the opponent | [C] |
| 0x33, 0x34 | s+0x80 >= 0x3FFF / in [-0x8000, -0x4001]: the opponent at my side / other side | [C] |
| 0x37-0x3A, 0x3B-0x3E | s+0x88 == 0, 1, 3, 2; o+0x88 the same | [V 0x3A: Steve's d = 191 only when 2] |
| 0x40 | o+0x154 == 0x412, o in its active frames, s+0x20C < 1792 | [C] |
| 0x41-0x47 | o's frame (+0x94) against its move's active frames +0x30 / +0x31 with p | [C] |
| 0x48-0x4A, 0x4B-0x4D, 0x4E-0x50 | o+0x94, s+0x9C, s+0xA2: >= / < / == p | [C] |
| 0x51-0x53 | s+0x2C0 bits; s+0x6B0.. floats zero | [C] |
| 0x55, 0x57, 0x59 | o+0xC8 & 4 (and distance / bearing); o+0x25A and not o+0x261 (Steve's 260 -> 277 not 276) | [V 0x59] |
| 0x5A-0x5C | s+0x268 / +0x269 / +0x26A (1+2 pressed together; sets s+0x179) | [C] |
| 0x5E | s+0x6BC == 0 | [C] |
| 0x60 / 0x61 | s+0x19E == 0 / != 0: **a human's entry / the CPU's** (pairs: 1545 + 1545 uses) | [V] |
| 0x62-0x65 | 0x60 / 0x61 and back turned (0x62, 0x63) / not (0x64, 0x65) | [V 0x64: Steve's d -> 1008] |
| 0x69, 0x6A | o's move number (+0x14) == p; 0x1B5138 | [C] |
| 0x6B, 0x6C, 0x6D | global gp-0x6AA4 == 1 / != 1; the global window (gp-0x6AA0 +0x10/+0x11) against s+0x94 (true when unset) | [V 0x6D] |
| 0x6F-0x75 | wall contact s+0x280.. (t4/FORMATS.md 10) | [V t4walls] |
| 0x77 | s+0x40 == p (7 also 0x12, 0x13): group lists shared by characters | [V] |
| 0x78, 0x79, 0x7B | s+0x40 != p, o+0x40 == p, s+0x42 == p | [C] |
| 0x7F, 0x80 | s+0x19D == p (p 0: also the practice dummy's settings 0x1AC498); o+0x19D | [C] |
| 0x8A-0x90, 0x91-0x97, 0x98-0x9E | s's variables +0x2D6, +0x2D8, +0x2DA, +0x2DC, +0x2DE, +0x16A, +0x2E0 >= / <= / == p | [V] |
| 0x9F-0xB0 | o's variables likewise | [C] |
| 0xB1-0xB3 | s+0xCC >= / <= / == p | [C] |
| 0xBC-0xC2 | random: (s+0x2E2 + gp-0x6B54) mod 2, 4, 3 (0xBD), 5, 6, 7, 8 == p | [C] |
| 0xC4-0xCB, 0xCE, 0xD0 | round / match state (0x1979A0, 0x1BB808, 0x197C98, 0x197B28, 0x1A7430: t4conv `rounds`) | [C] |
| 0xD7, 0xD8, 0xDE, 0xE5 | bone p (or 0 / 0xC / 8 / 0x14 / 0x10 / 3) height (+0x70 of the 0x90 matrices) against the floor (0x1AF370) | [C] |
| 0xE8, 0xE9 | o+0x261 != 0 (inside its move's counter window) or o+0xC8 & 0x400: the hit records' counter-hit gate (0x1A4458 keeps "the list had 0xE9" in o+0x32C, 0x18 in o+0x32E) | [V reactions] |
| 0xEA | s+0x6D0 == p | [C] |
| 0xEC-0xFF | another walker's (0x1B51B0 skips them): both facing (+0x82 < 0x2AAA) and o's move number / hit level (0x412 high, 0x217 mid: 0x1B4ED8): reversals, parries | [C] |

Effects (0x8000 | c, both passes: 0xC-0x21 when a2 = 1, the rest when a2 = 0):

| Code | Effect |
|---|---|
| 0x05 | 0x216EB0 (sound) |
| 0x0A | turn to the touched wall (0x242628 with s+0x290) |
| 0x23, 0x24 | s+0x28A = p, s+0x26C = 2 / 3 |
| 0x26-0x28, 0x29-0x2B | s / o +0x2D6, +0x2D8, +0x2DA = p |
| 0x2C-0x2E, 0x3E.. | s+0x2DC = p / += p / -= p (o's from 0x3E) |
| 0x2F-0x31 | s+0x16A = / += / -= p |
| 0x32-0x36 | s+0x2DE = / += / -= / \|= / &= p (o's: further codes) |
| 0x37-0x3D | s+0x2E0 = p, += p, -= p, p + s+0x9C, p - s+0x9C, p + s+0x94, p - s+0x94 |
| 0x47 | s+0x17F = p |
| 0x5A | s+0x190 = p (splats) |
| 0x5D, 0x5E, 0x60-0x62 | s+0x326 = p, from +0x94, 0x1000 + p, 0x2000 + p, p + s+0x9C |
| 0x69 | 0x1A1D28(s, o, p) |
| 0x6A, 0x6B | s+0xCC = / += the parameter (signed) |
| 0x6E | play move p (through 0x8001) |
| 0x73 | pushback: s+0x314 = block 3 record p (s+0x2B8, +0x2AE, +0x2E8, +0x2B0 from it) |
| 0x74 | s+0x2B2 = s+0x290 (wall angle) + p |
| 0x76 | s+0x26F = p, its pushback cleared |
| 0x79, 0x7A | o+0x2B2 = s+0x7C + p - 0x8000; o's pushback = mine |
| 0x82 | s+0xFC = p (float) |
| 0x83 | s+0x162 = p |
| 0x8A | root height += p |
| 0xA4 | 0x1B26B0 with move p |
| 0xAC-0xB8 | hands (t4conv) |
| 0xB9-0xBD | sounds (t4conv) |

## 11. Not decoded yet
Hit and hurt volumes (+0x2C bones; the test after the walk), guard and counter-hit rules (the hit records' gates 0xE9,
0x79, 0x18 are read, the state +0xC8 / +0x261 they test is not traced), reactions (block 0) and pushback curves (3/4),
juggles (gravity, bounce, ground hits), knockdowns / wake-ups, throw breaks (o's 1 / 2 press windows), the 0x8000 end
entry's +0x10, reversed playback (Steve's 190 counts frames down after 192), 8-way movement (sidesteps, the code
steering them, the positions that pick +0x88), block 9, the CPU's lists in block 12.

---

# Tekken 4 PAL (SCES_508.78) — fight code map and evidence (job t4core1)

Job t4core2 (2026-12-02) corrections first: the fighter struct the code uses is **0x2AA260** (FORMATS.md 8), the
walker does not stop at `& 0x3C00 == 0x2400` (it runs the effects and walks on), codes with 0x8000 are effects
(0x1C15A8), a taken entry waits for its +0x12 frame. Data formats now: FORMATS.md 8-11.

Disassembly `t4/re/code.asm` (memory addresses; file offset = address - 0x17F000). `t4core/re/fn.sh ADDR` names the
function holding an address and its callers. Data formats: `t4core/FORMATS.md`. Earlier maps: `t4/FORMATS.md` 8-10
(fighter struct P1 0x2AA2C0 / P2 + 0xF20, walls 0x1B8A28, camera 0x217C20).

## Frame structure [C, partial]
- Scene step 0x198F68 calls the fighter step **0x199FA0** for each fighter (call sites 0x199424 .. 0x1994D0).
- Fighter step 0x199FA0, in order: 0x1A4E90, 0x1B10F0, 0x1A73E8, 0x1A7340, 0x1B2480, 0x1B1400 (x2), 0x1B25F0,
  0x19B270, 0x19E898, **0x19F398 input** (→ 0x19DBE0 encode, 0x19DA70 history), then per side 0x1AA290 +
  **0x1A1890 moves** (→ 0x1A1D90 → cancel walker 0x1A0658), 0x19E898, 0x1A8118, 0x199F20, 0x1989D8.
  Not yet named: physics, hit test, reactions, walls (0x1B8A28 is reached through a pointer: no direct call).

## Input [C]
- **0x19DBE0** (fighter, side, pad held a2, pad new a3): buttons → +0x6CA (new: square 1, triangle 2, cross 4, circle
  8; held 0x10/0x20/0x40/0x80; released 0x100-0x800), direction → +0x6CC = 1 << numpad (pad looked up in the 9-entry
  table 0x30AF10 + 18 x side, i.e. turned to the side the fighter faces), newly entered direction → +0x6CE,
  L1/R1/L2/R2 → bits 0x800/0x1000/0x2000/0x4000 of both; +0x6D4 = the pad.
- **0x19DA70** history: 256-entry ring +0x6EA / +0x8EA / +0xAEA (buttons, directions, new directions), index +0x6DC;
  change log of 25 at +0xCEA / +0xD1C / +0xD4E, index +0x6E0. Cleared by 0x19D9D0.

## Cancels [C]
- **0x1A0658** (entry list a0, fighter a2, frame a1): per 20-byte entry: 0x8000 ends; **0x8003** jumps into group list
  `header+0x10C` (block 6) at entry +0x08 and 0x8004 returns; window bytes +0x10 <= frame <= +0x11; in one game mode
  (global 0x2A9878 == 7) entries without a command are tested for requirement codes 0x5A-0x5C first; **0x19DEA0**
  input; 0x1B51B0 (a list holding a code 0xEB-0x7FFF is skipped here); **0x1A4620** requirements; 0x1A05E0 takes the
  entry. Option word +0x0C: `& 0x3C00 == 0x2400` stops the walk; `& 0x3F == 0x10` with +0x2D0 set restarts the list.
  Siblings: 0x1A0888 (no window test, from 0x1A1AE0), 0x1A09D8 (only entries whose list has code 0x76: the wall
  reactions of t4walls).
- **0x19DEA0** input test: entry +0x13 non-zero = passes. Command low half: `& 0x87FF` directions (any of; 0x400 =
  also newly entered), shoulder bits 0x7800; high half: 0x4000-0x4004 special, else bits 0-3 new presses, 4-7 held,
  8-11 released, 0x1000 any-of, 0x2000 pressed-together. 0x8001 dash (f, N, f in the ring), 0x8002 back dash,
  >= 0x8005 motion input: `header+0x12C + (cmd - 0x8005) * 8` (block 10), steps from the last backwards through the
  ring within its frame count.
- **0x1A4620** requirement list: every `{code, param}` until 0x107 through **0x1B5300** (jump table **0x30C130**, 263
  codes 0-0x106, 220 handlers; 18 codes share the default 0x1B538C). Read so far: 0x18 p = fighter +0x20C <= p (a
  distance, float), 0x2D = +0x82 > 0x4000 (the opponent's back to me), 0x33 = +0x80 >= 0x3FFF, 0x34 = +0x80 in
  [0x8000, 0xBFFF] (the opponent at my side), 0x6F-0x75 walls (t4walls), 0x76 always, 0x77 p = state +0x40 vs p
  (7, 0x12, 0x13 special), 0x6D p = a global frame window (gp-0x6AA4/0x6AA0 +0x10/+0x11) against +0x94, 0xE9 =
  +0x261 == 0 and +0xC8 & 0x400 (counter-hit? [H]), 0xBC-0xD5 round state (t4conv `rounds`).

## The walker (`t4core_conv/src/moves.rs`, `t4core/re/walk.py`)
Each COMMAND LIST row's demonstration (the pad frames the practice menu plays) is replayed through the cancel lists
from shortcut 1 (the stance): a new button press, or a direction newly entered, looks for the first entry whose
command takes it (motion inputs against the directions so far), in the current move, then in the moves it goes on to
by itself (input-less entries, then its end move). Requirements are not evaluated: entries without any win, then
those not testing the opponent's side / back. A press early in a move goes to a copy of it with
the same motion (Steve's jab 259 -> 260 on 2, cancel option 0x401), whose input-less entry plays the next move when
its window opens (260 -> 276 at frame 8): the walker follows such copies. Throw follow-ups (which need the grab to
connect) and rows starting "While rising" are not reproduced.

## PCSX2 session (2026-12-02, 20:47-20:58, LOCK t4core1)
PAL, pad cheat (t4/FORMATS.md 8), t4walls' state 17 loaded as slot 21 (practice, Jungle, Steve vs Steve), P2 put
0.9 m before P1; `re/verify.py 21 900 ROWS` replays each row's demonstration frame by frame on port 0 and records
P1's move (+0x400 - block 8) per change; shots `t4core/ps/rowNN.png` (HUD: DAMAGE = last hit, "N HIT COMBO / D
DAMAGE"). The stance in RAM is move 121 = shortcut 1.

| Row | PS2 moves (frame: move) | PS2 damage | Walker |
|---|---|---|---|
| 1 Left Right | 4:259 9:260 17:276 | 2 hits, 17 (12 last) | 259 (5), 276 (12) |
| 3 Double Jab | 4:259 16:268 | 2 hits, 8 (3) | 259 (5), 268 (3) |
| 13 Straight Body Combo | 4:291 18:292 | 2 hits, 24 (12) | 291 (12), 292 (12) |
| 15 Right Uppercut | 4:186 7:405 | 13 | 405 (13) |
| 16 Left Uppercut | 4:186 6:392 | 8 | 392 (8) + a stray 396? (no hit) |
| 6 Quick Edge Combo 1 | 291 280 289 | 19 | 291, 280, 289 (19) |
| 11 British Edge Combo | 259 260 276 280 289 | 19 | 259, 276, 280, 289 (19) |
| 19 Uppercut Psyche-out Hook | 392 397 403 | 22 | 392, 397, 403 (22) |
| 23 Quick Hook | 1008 378 | 20 | 378 (20) |
| 28 Knee Clipper | 187 388 | 17 | 388 (17) |
| 30 Rocket Launcher | 122 123 125 502 | 21 | 125, 502 (21) |
| 32 Beat Down | 122 123 125 469 | 25 | 125, 469 (25) |
| 41 Right Shoulder Rush | 308 309 311 | 13 | 308, 311 (13) |
| 53 Fox Hunt | 122 336 337 509 | 23 | 336, 509 (23) |
| 62 Cyclone Punch | 453 454 456 | 22 | 453, 456 (22) |
| 67 Hellfire | 186 1008 192 190 188 121 122 503 | 70 | 503 (70) |

So: block 8 indices, the hit record chain's damage (block 2 +4), the demonstrations, the input encoding and the
cancel walk are right for these rows. Moves the PS2 passes through on direction holds (122/123 walk, 186/187
crouch, 1008, 337, 454) are not listed by the walker (it lists what presses and taps reach).

## PCSX2 session 2 (2026-12-02, 21:07-21:47, LOCK t4core2): every COMMAND LIST row of Steve, Paul, Christie
Pad cheat at 0x221AA8 (t4/FORMATS.md 8, as a temporary pnach), practice states (Jungle Steve vs Steve from t4walls
17, Paul vs Paul, Christie vs Christie; kept in `t4core/sstates` as slots 22-24), P2 put 0.9 m before P1.
`re/trace4.py SLOT CHAR 900 OUT all` plays each row's demonstration frame-synced on P1's history index (+0x6DC) and
logs per frame both fighters' move / frame / pending move, the hit bytes +0x250..+0x267, P1's variables, +0x88,
+0x9C, +0xA0, +0x154 and the practice HUD (0x2AFF80 / 0x2AFF94, found by `re/hdiff.py`). Traces: `steve.json`,
`paul.json`, `christie.json`; motion lengths from RAM `lenSLOT.json` (`re/lens.py`). Jin is not unlocked in the
save (select grid: Hwoarang, Yoshimitsu, Xiaoyu, Marduk, Kazuya, Paul, Steve, Christie, King, Law): not traced.

Model `re/sim4.py SLOT` (the frame of FORMATS.md 9, the codes of 10) against them, rows whose moves (repeats and the
stance left out) match inside the demonstration: Steve 83 / 97, Paul 60 / 80, Christie 112 / 146. The converter
(`moves.rs`, test `command_lists_play_their_moves` on `tests/t4_practice_rows.json` = `re/fixture.py`) also checks
each hit's damage and hit level (+0x154: 0x412 high, 0x217 mid, 0x10F low; first hit exact, later ones scaled down
on the PS2): Steve 82, Paul 62, Christie 114 rows. What the rest needs:
- positions: the throw a grab picks by the opponent's side (+0x88; Paul's sidestep throws 795/799/805, Steve's 870 /
  876 after crouch dashes), whiffs (Foot Stomp), Paul's 861 tackle class 0x14-0x17;
- juggles: follow-ups while the opponent is airborne (every Sample Combo), damage scaling in combos and throws' hit
  chains (884: 12 + 13);
- motion speed: frames advance by +0xAC >> 12 (0x1A28F0): Christie's 404 / 459 jump 6 frames a step, Steve's 190
  plays backwards; which option keeps the frame on a switch is guessed (0x400, or 0x800 on the same motion);
- the stance's frame when a row starts (Christie's ginga: windows depend on it; the converter starts at 1);
- Christie's idle (122 / 996 / 999 / 336 cycle) and the 0x8000 end entry's +0x10 (an early-end window?).

## PCSX2 session 3 (2026-12-02, 21:50-22:14 and 22:18-22:42, LOCK t4core3): Jin, positions
- **Jin** (locked in the save) without touching the memory card: from the practice select (state 25 in
  `t4core/sstates`), both picks confirmed, then the select records (FORMATS.md 8: 0x36EA40 / 0x36EAA8, character 9,
  slots 36 / 37) written before the stage is confirmed: Jin vs Jin on the Beach, saved as slot 26. `re/trace4.py 26
  36 900 ../jin.json all`: 78 rows; the converter plays 64 as the PS2 did.
- `re/trace4.py` now reads a frame's record in one PINE message (single reads missed frames while other jobs compiled:
  rows with misses are flagged `missed` and kept out of the fixture) and adds the roots of both, P1's +0x20C, +0xC8
  and +0x80 of both (fields 25-35); P2's placement is retried until the roots stay put (the practice reset undid it:
  Steve's and Paul's old traces started 1.44 m apart, not 0.9). New traces: `steve2.json`, `jin2.json` (60 / 59 rows
  with the start distance in the fixture; the rest to trace again: `steve_redo.txt`, `jin_redo.txt`), partial
  `steve_pos.json`, `paul_pos.json` (mismatching rows), `christie_pos.json` (missed frames: to redo).
- Classes 2-0x17 (FORMATS.md 10) read in full: they need the grab connected (+0x258); 0x14-0x17 take two classes:
  Paul's tackles 308 -> 861 (rows 59-63) play.
- Positions (FORMATS.md 8): roots jump by the motion's track 0 at a move switch; +0x20C follows the bodies, clamped by
  the push-out; hits push the dummy. A model of +0x20C from root motion alone was tried and is worse (Steve's jab
  reaches 553 mm in it, 876 on the PS2): the push-out and the reactions' pushback come first.
- What the remaining rows need (Steve 15, Paul 13, Christie 32, Jin 14): the hit test (Jin's 475 whiffs after 474
  knocks the dummy away, so its 0x1E follow-up 477 is not taken; every Sample Combo), the reactions and juggles,
  throws by side, Christie's handstand directions (579: 581 / 590 / 592 by the held direction: the side switch of
  the direction table 0x30AF10 + 18 x side?), the demonstrations' last frames (Paul's 22 / 27 / 28 repeats).

## Job t4core4 (2026-12-02): the frame, positions, the hit test [C, read in code; V where marked]
**Correction**: 0x199FA0 is the fighter's (re)start (sets the opponent, clears the variables; called from 0x198F68 at
a round's start), not the step; 0x1A1890 starts the first move. The game frame is **0x19ABE0**: 0x19A580, **0x19A5F8**
(per fighter: 0x1A6B50, 0x1C2E90 effects, 0x1A4EA8, **0x1B0E78 -> 0x1AF3E0 the fighter update**, **0x1BFE90 hips
copy** +0x538 = +0xE00, **0x197FF0 the pose** (0x1833D0 -> 0x183170 -> FK 0x182D28)), 0x19A928, **0x19A948 the sim**:
0x1B9330, **0x1A4FA0 distance**, 0x1C2E90, 0x1B0FE0, 0x1B4E40 reversals (0x1B47B0), 0x1AEEC8 -> 0x1AE870 push-out
radii, **0x1A59A0 push-out**, 0x1A6D50, **0x1A6F80 -> 0x1A5C08 hit test per pair**, 0x1B1068, 0x1A63B8 (0x1A1AE0),
0x1A6E60 -> 0x1A5F68 reactions, **0x197F28 input** (0x197EE0: 0x19E898, 0x19F398), **0x1A6970 moves** (0x1A6508 per
fighter: 0x1A1D90, then the pose again 0x1A64C8). The two fighters' move steps alternate order by the frame count's
parity (gp-0x6B54 & 1: P1 first when odd). gp = 0x35F270 (entry 0x1800DC). Fighters' pointers at 0x2AA0D0 / 0x2AA0D4.
- **Bones**: (fighter +0xF08) +0x18C = 0x90-byte matrices, +0x70 the place (game bone g = file bone g - 1).
  `export_motion::pose` (tracks + spine rebuild, pelvis track 1 + root track 0 **not** negated) matches Jin's stance in
  PCSX2 within 9 mm except the head (turned to the opponent) [V: test `pose_matches_the_games_bones`]; the arena's
  floor is +400 in the game's y; forward of facing +0x0E (65536 a turn) = (sin, cos) in (x, z).
- **Distance** 0x1A4FA0: +0x20C = |hips(A) - hips(B)| in x/z (hips = +0xE00 = game bone 0), +0x1C4 = +0x20C - 40 per
  fighter whose +0x42 is 0xB (>= 0); in modes 4-6, 0xE-0x10 both are kept within 3712 of a centre (0x35A790).
- **Push-out** 0x1A59A0 (when +0x20C <= 3000, neither +0x25E): 0x1BF680 -> +0x6B0 (x, y, z) added to the root and
  +0xE00. Each fighter's 8 spheres +0x4B4 (x, y, z, r) = game bones 3, 11, 7, 0, 19, 15, 20, 16 (table 0x2B0990),
  radii 0x2B09B0[+0x42] (240 96 96 300 120 120 120 120; 400 .. 375 for type 11) scaled by the move's +0x32 nibble
  (0x1AE870: 1, 0.5, 0, ...; 300 / 400 all in mode 6). depth = max over sphere pairs (box test first) of r1 + r2 -
  |c1 - c2|; if both moves have active frames (+0x30) and either depth > 0 or the hips are within 300 in y: points
  200 ahead of each hip; if those are within 500 in x and z and have crossed: depth = max(depth, 400), applied whole.
  Each pushes along its facing (turned 180 when the opponent is more than 90 degrees off it): A' = A + dirB * mB -
  dirA * depth * mA / (mA + mB) (m = how far the hips moved since the copy; both 0: halves), B' likewise; +0x6B0 = (A'
  - A) / 2 (or by the +0x14C timer gp-0x5324: 16 frames of (m + 0.2 s) / s).
- **Hit test** 0x1A5C08 (attacker, defender): a free hit slot of the defender (+0x544, 2 x 0x30); skip if 0x1A4E50
  (this move already hit it: the attacker's +0x104, 3 fighters, cleared by 0x1A4DD8 at a move's start, 0x1A4E08 adds), a low (0x10F) against a defender in state +0x171 = 0x13 inside its move's +0x1D..+0x1E-5
  unless +0x261; the level (+0x154, | 1 when the defender's +0x17F = 2) & the defender's +0xC8 & 7 (the levels it can
  be hit at) must be non-zero; then **0x1C1318**: the attacker's +0x26B (0-4; 0x1AF3E0 sets 1, or 2 with move +0x2E,
  while +0x30 <= frame <= +0x31) attack volumes +0x33C (0x18 each: integer segment ends x, y, z, x, y, z) against
  the defender's 14 hurt spheres +0x39C (0x14 each: integer x, y, z, r^2, r; game bones 20 16 12 8 19 15 11 7, 3 +
  120 up, 10 6, hips + 59 up?, 18 14; radii 0x2B0A70[+0x42]: 200 200 120 120 300 300 100 100 250 300 300 200 400
  400) by 0x1C0FA0 (integer segment / sphere); none if the defender's +0x2AC (invincible frames) is set. A hit sets
  the attacker's +0x258, +0x174 and the defender's +0x254, +0x173, the slot; a whiff on the last active frame +0x31
  sets +0x259. +0x261 = frame inside the move's +0x1D..+0x1E (the counter-hit window, gate 0xE9).
- 0x1AF3E0 (1700 lines, not read in full): turns around bone +0x160 when the facing changes (root += the turn of
  (bone - hips)), timers +0x2D0 / +0x2C6 / +0x2AC down, +0x2D6 / +0x2E0 up, +0x2D8 / +0x2DA down, +0x26B, +0x261.
- **Checked in PCSX2 (session 4, 23:00-23:30, LOCK t4core4)**: `re/trace5.py` (positions: spheres, hips, +0x6B0 per
  frame, one PINE message) and `re/trace6.py` (attack volumes, hurt spheres, hit flags) on Steve's rows 1, 3, 13, 15,
  30 (`steve5.json`, `steve6.json`). `re/pushsim.py`: the push-out above gives PCSX2's +0x6B0 to 0.05 mm on every
  frame (the hips it uses are sphere 3 = the pose before the push; +0xE00 at the frame's end = sphere 3 + the push)
  except the frames a hit lands (the reaction moves the hips first; +0x25E skips it: 0 on the PS2). `re/hitsim.py`:
  the hit test above with the defender's hurt spheres of the frame before gives every hit PCSX2 counted (9) and no hit
  on a move's later active frames (0x1A4E50). Converter `fight.rs` (`push_out`, `hits`), test on
  `tests/t4_fight_steve.json`.
- Movement in 0x1AF3E0 (per frame, before the pose): move +0x16 (s16) during frames +0x1D-1..+0x1E: root -= facing *
  +0x16 / 256 (negative = forward); +0x172 homing (state 1 -> 2 at +0x1D: velocity +0xD0 / +0xD4 = (distance capped
  at 3072 - 500) / frames left along +0x7C; root += it; at +0x1E root = hips); +0xFC (effect 0x82) velocity along
  +0x0E + +0x162 (effect 0x83; absolute when +0x18D): root and hips -= dir * +0xFC / 256; +0x2BC frames of root and
  hips += (+0x30C, +0x310) (block 3's pushback, effect 0x73); +0x14C: root moves half way to the opponent's (throws).
  At a move switch the root jumps forward by ~505-520 mm on Steve's jab ends (local z, `re/trace5` rows 1/3/13), the
  facing turning to the opponent. The pose 0x1833D0 samples the move's motion at +0xA8 - 1 (the float frame; +0xBC
  the move drawn) and, when 0x1AF3E0 flagged a new move (+0x198), re-roots: the old motion sampled at +0xA8 - +0xCC /
  4096 - 1 (>= 0), root = hips +0xE00 - (tracks 0 + 1 in x / z turned by the facing) (0x183514..0x183634), so the hips
  stay put and the new motion goes on from them; +0xE74 / +0xE90 / +0xE98 blend offsets [?]. `re/rootchk.py` on
  Steve's switches: leaving the stance (121 -> 259 / 291 / 186 / 122) the rule gives the root within 2-4 mm (old
  facing, sample frame - 1, z as is); between attacks (260 -> 276, 259 -> 268, 125 -> 502, ends -> 121) it is off by
  40-500 mm: the frame sampled there is not the old move's last one (+0xCC, the blend +0xE74 not read) [?].
- Reactions 0x1A5F68 (defender): hit slots (+0x544) -> 0x1A48F8, 0x1A4D90; damage per slot **0x1A4A18**: the
  attacker's +0x152; guarded (+0x29): chip d / 10 + 2 when +0x2A, else 0; counter hit (+0x2D): d + d / 2; +0x2C:
  combo scaling with the defender's +0x152 (|v| * 3 / 10) and +0x2C8; +0x2E: * 80 / 100 (or 40); health +0x6BC
  (16.16, max +0x6C0), combo counters +0x298 / +0x29A / +0x164; 0x1A4C68 picks the slot that wins (+0x5A4); 0x1A46D0
  the hit's spark and sound (0x23CAF8). The reaction move itself: not found yet (0x1A4D90 copies the slot's flags to
  +0x256 / +0x257 / +0x25A / +0x25B, +0x286 the damage; the cancel lists' hit codes 0x1F / 0x20 / 0x55.. take it?).
- **Where the opponent is** 0x1A5660(me, opponent), run by the move step and 0x1AF3E0: +0x7C = atan2 of the integer x /
  z from my hips to its hips (65536 a turn), +0x80 = my body's turn (+0x20, radians, wrapped to [0, 2 pi)) - +0x7C, +0x84
  = +0x7E - +0x7C, +0x82 / +0x86 their absolute values (negative v: -v - 1); **+0x88** = the quadrant of +0x80 against
  four u16 bounds of the move list (header +0xB8 + 0x98 + 8 * +0x18C): 0 in front, 1, 2 behind, 3 (1 and 3 swapped at
  the end); beyond 512 mm +0x8A = +0x7C (or - 0x8000 when +0x82 >= 0x4000). This picks the throw (classes 2-0x13 add
  +0x88) and Paul's 427 -> 799 / 805 (row 53: 805 from 0.9 m, 799 from 1.44 m in PCSX2).
- **The reaction move** 0x1A2368 (from the move step 0x1A6508): the hit record's reaction (block 2 +8 -> block 0
  record, kept in the defender's +0x338 by 0x1A5F68) holds u16 moves at +0x34..+0x4E: guarded (+0x256) +0x48 (+0xC8
  & 2) / +0x4A; counter hit (+0x261, or +0xC8 & 0x400) by the side +0x88 (0: +0x34 / +0x36 with +0xC8 & 0x200, 1:
  +0x3C / +0x3E, 2: +0x44 / +0x46, 3: +0x40); +0xC8 & 0x200 / & 4: +0x4E / +0x4C (airborne / down [?]); +0x25A: by
  side +0x38 / +0x3A, +0x3C / +0x3E, +0x44 / +0x46, +0x40 (+0xC8 & 2); else by side again; each also sets +0x324 by
  0x1A0D00 (0x17, 0x19, 0x1A, 0x5B-0x5E, 0x2318). Not traced yet.
- Height: the move step puts the root's y on the floor (0x189D18 at the hips; 0 in mode 6) and moves the hips by the
  same: no vertical speed was found in 0x1A2740 / 0x1AF3E0, so a juggle is likely the air reaction moves' motions (the
  reaction record's airborne entries, +0xC8 & 0x200) and their cancel lists [H: to trace].

## Job t4core5 (2026-12-03): the root at a switch, reactions, damage [C, V where marked]
- **Tracks are scaled** by the character (0x182CC8): tracks 0 / 1 x, z times +0x100 + +0xDB4, y times +0xDB8; +0xDB0 =
  model (+0xF08) +0x1E4 * 0.01 = the chr header's percent (+0x6C: Steve 105, Paul / Christie / Jin 100). The 40-500 mm
  of t4core4 were this 5 % plus the anchor below.
- **The root at a switch** 0x1A2740: the taken entry's option word (+0x0C) -> +0x324 (0x1A0D00), bit 15 +0x331,
  bit 14 +0x330, bit 16 +0x332 (skip the root), bit 17 +0x333 (hips anchor). By `& 0x3C00` (0x1A37EC): 0 / 0x400 /
  0x800 / 0xC00 / 0x1000 / 0x2000 -> **0x1A0F78** (new motion, F = new frame - 1): track 0 stays where the last pose put
  it: root = +0x14 - R(facing) t0(F - 1) (nothing when F = 0); with +0x333: root = +0xE00 - R t01(F - 1). +0x14 = root
  + R t0 (0x183840, the pose, before the frame's push-out). 0x400 (unless +0x178 = 3) / 0xC00 / 0x1000 also set +0x198:
  the next pose re-roots on the hips: root = +0xE00 - R t01(+0xA8 - +0xCC / 4096 - 1). 0x1800 -> 0x1A1320 (a throw's
  partner: root put against the thrower's track 0, +0x2BC = 16 frames of (opp - me) / 16 in +0x30C / +0x310), 0x1C00 ->
  0x1A14E8 (root = +0x14). 0x1AF3E0 also sets +0x198 when it turns the fighter. [V: converter `fight::switch_root`,
  test `switches_keep_the_root_as_pcsx2`: Steve's 18 traced switches of rows 1, 3, 13, 15, 30 within 0.01 mm.]
- **The hit record** 0x1A4458 (at the hit, attacker s, defender o): the first of the chain whose list passes; o+0x32C =
  the list had 0xE9, o+0x32E = it had 0x18; the attacker's +0x152 = its damage & 0x3FFF. 0xE9 = o+0x261 or o+0xC8 & 0x400.
- **The reaction** 0x1A2368 (FORMATS.md 10 corrected): guarded +0x48 / +0x4A; counter (+0x261 or +0xC8 & 0x400): when
  +0x32C is 0 the shortcuts 26-31 by side (0x1B1C30: table 0x30B570 = 0x801A..0x801F; standing side 0/2 -> 26, 1 -> 30,
  3 -> 29; airborne 1/2 -> 31, 0/3 -> 28), else by side +0x34/+0x3C/+0x44/+0x40 (second of the pair when +0xC8 & 0x200);
  +0xC8 & 0x200 +0x4E; & 4 +0x4C; else by side (+0x25A: +0x38 at the front), the pair's first when +0xC8 & 2. [V: test
  `reactions_as_pcsx2`: 499 of 502 non-grab reactions of Steve, Paul, Christie, Jin (3 of Christie's: her dummy in the
  ginga / after a juggle)]. Grabs (damage 0x4000) put the partner in the throw's move (classes 2-0x17, not this).
- **Damage** 0x1A4A18 (defender, attacker, slot): d = attacker +0x152; guarded (slot +0x29): chip d / 10 + 2 when +0x2A
  else 0; counter (+0x2D): d + d / 2; +0x2C: d * 12 / 10 + |defender +0x152| * 3 / 10 (scaled by the defender's frame /
  10 when neither has +0x2C8); +0x2E: d * 80 / 100 (40 when +0x15A or a CPU's practice) — the HUD of the traced rows
  shows unscaled sums (5 + 12 = 17, 12 + 15 = 27, + 19 = 46): which hit sets +0x2C / +0x2E is in the hit test 0x1A5C08 [?].
  Health +0x6BC -= (s4 + sum) << 16.
- **PCSX2 session 5** (2026-12-03 00:08-00:25, LOCK t4core5, `re/session5.sh`): Christie's rows 65-145 with positions and
  no missed frames (`christie3.json`; merged with `christie2.json` as `christie4.json` for `re/fixture.py`: 113 of 146
  rows play as on the PS2); whiffs: 16 of Steve's rows from 2.5 m (`steve_far.json`: rows 1, 3, 6, 11, 13, 15, 16, 19,
  23, 28, 30, 32, 41, 53, 62, 67 enter the same moves as when they hit; not yet a test: the row player has no hit test).
- `re/rootsim.py`, `re/react.py`, `re/reactfix.py`, `re/switchfix.py`, `re/dmg.py`: the checks above in Python.

## Job t4core6 (2026-12-03): both fighters in the row player [C, V where marked]
- **Scale** [V]: 0x182CC8 multiplies tracks 0 and 1 (x, y, z) by +0xDB4 / +0xDB8 (= +0xDB0 = the chr's percent / 100;
  +0x100 is 0 outside throws, where +0xDB8 blends with the partner's, 0x1828C0): `export_motion::pose(.., scale)`;
  Steve's stance hips match PCSX2 to 0.5 mm in x / z (test `steves_pose_is_scaled`; y is the floor's under the hips,
  0x189D18: the Jungle is not flat).
- **Attack volumes** 0x1B45B8 / 0x1B47B0 (called by 0x1B4DB8 at the frame's start and 0x1B4E40 after the pose):
  +0x17D = 0 without active frames, 2 when move byte +0x2E, else 1 when +0x2C (0x1A42A0); volume k = bytes
  +0x2C + 2k (end bone, start bone): the end is the bone's place now; the start the second bone's now, or with 0 the end
  bone's place at the frame's start (the last pose); bones >= 0x6F: 0x70 = +0x610, 0x71 = +0x620; 0x1B4488 moves bones
  3, 4, 8, 12, 16, 20 by the feet IK's offset (0x1866B0: 0x1CE8DB0 + 0x310 player + 0x70 limb + 0x50; not ported).
  Hurt spheres: bones 0x2B0A08 (20 16 12 8 19 15 11 7 3 10 6 0 18 14), the head + 120, the hips + 60.
- **Push-out radii** 0x1AE870 by move +0x32 & 0xF: 0 base (bit 12: bits 4-11 drop spheres from +0x30 - 8 to +0x31),
  1 head / hips base others 1, 2 all 1, 3 half, 4 none, 5 / 6 head / hips half others 1, 7 head + 60 legs 1, 8 + 100,
  9 head + 60 others 0.
- **The reaction is a pending entry** [V]: 0x1A2368 writes +0x328 / +0x334 / +0x322 = +0x94, so the dummy's move step
  takes it at once at frame 1 without advancing (PCSX2: 262 f1 the frame after the hit's).
- **Classes of 0x1A2368** (+0x324 by 0x1A0D00): guarded 0x17, counter 0x2318, airborne / down 0x19, strong front 0x1A,
  front 0x5B, side 1 0x5D, side 2 0x5C, side 3 0x5E. 0x1A2740's switch on +0x324 & 0x3F (table 0x30AF40): 0x17 / 0x19 /
  0x1A / 0x1F and 0x1B-0x1E (0x1A1568) set the **pushback** from the reaction record (+0x338): block 3 record at +0x18 /
  +0x14 / +0x10 / +0x00 (0x1B..0x1E: +0x00 / +0x04 / +0x08 / +0x0C), direction +0x1C (0x19: +0x26; 0x1C-0x1E: +0x1E /
  +0x20 / +0x22), facing turn +0x28 (0x19 +0x32, 0x1A +0x30, 0x1C-0x1E +0x2A / +0x2C / +0x2E, not with +0x4C 1, 4, 5);
  +0x2B2 = +0x7C (or +0x8A for 0x1B) - (dir - 0x8000). Block 3 = u16 frames, s16 speed, u16 count, u16, u32 first of
  block 4 (s16 values). 0x1AF9E0 each frame: v = speed while frames last + the next value while count lasts (+ 40 n + 10
  with +0x2CC); root and hips += v (sin, cos)(+0x2B2) [V: Steve's jab reaction 150 150 75 75 37 30 15 15 per frame =
  PCSX2's root steps]. Class 7 arms homing (+0x172, below); classes 1-6 set turns to the opponent (+0x182, +0x2BE
  frames of +0x2C0).
- **Movement** in 0x1AF3E0: homing (state 1 -> 2 at move +0x1D: +0xD0 / +0xD4 = int((min(distance gp-0x6B10, 3072) -
  500) / (+0x1E - frame) x (sin, cos)(+0x7C)); root += them; at +0x1E root = hips); move +0x16 (s16, 1/256 mm) from
  +0x1D - 1 to +0x1E: root -= (sin, cos)(+0x0E) x it.
- **The motion blend** (not ported: the next item): 0x259198 -> 0x253F.. picks +0xE74 = 1 at a move switch (0x254140:
  N = the old move's +0x1C - frame, at most 16 / up to the new move's first active frame), 2 for a pending entry
  (0x254218), 3 near a motion's end (0x254330); 0x254390 samples the old motion (+0xE9C at +0xEA4) and the new one,
  keeps the pelvis offset +0xE7C.. and the bone matrices (+0x1AC) and 0x1833D0 / 0x183228 blend them out over +0xE90
  frames (+0xE98 / +0xE90). Poses are off by up to 60 mm in the first frames of a move without it; it is why the
  distances below drift by ~50 mm after a hit.
- Row player (`moves::Fight`): per frame both fighters' volume starts, update (homing, +0x16, pushback, live volumes,
  counter window), pose, distance and +0x7C, volume ends / hurt / push spheres, push-out, hit test both ways, hit record +
  reaction + class, then the move steps in parity order (P1 first on odd frames), the pose again after a switch. Rows as
  PCSX2 played them (moves, hits by the hit test, throws' damage left out): Steve 74 / 97, Paul 56 / 80, Christie 64 /
  146, Jin 54 / 78; Steve from 2.5 m 15 / 16 (the whiffs and the hits his steps reach); Steve's rows 1-16 per frame
  (`tests/t4_frames_steve.json`): both fighters' moves as PCSX2 on 1376 of 1463 frames, distance off 56 mm (median).
  Fewer rows than t4core5's count, which let every attack hit on its first active frame: the rest need the blend (hits
  in combos land or miss by tens of mm), throws, juggles, sidesteps (Paul's / Christie's stance moves).
- **Damage flags** 0x1A48F8 (defender, attacker, slot) [C; V on the HUD]: attacker +0x152 = 0 -> +0x2F; defender +0x156 &
  attacker +0x154 with the defender facing it (+0x82 < 0x4000) -> guarded +0x29 (chip +0x2A by 0x197C38 or attacker
  +0x2C8); else +0x2B, and **+0x2C** when the defender is in its attack's start-up (+0x152 set, frame < +0x30) or either
  +0x2C8, or the defender's health is 0, or 0x1AC4B8 (mode 7); **+0x2E** when the defender is in its counter window
  (+0x261) or +0xC8 & 0x400. +0x2D (1.5) is not set here; 0x1A46C0 (the non-+0x2D path) returns d unchanged. So the
  practice dummy takes d, or d * 80 / 100 inside its reaction's +0x1D..+0x1E window (40 % with +0x15A): the row player
  gives the HUD's damage on 382 of 411 compared hits (Steve 112 / 120, Paul 81 / 86, Christie 106 / 117, Jin 83 / 88);
  the rest are hits on other moves (an earlier whiff) and Paul's 400 (6 of 12) / Jin's 299 / 300 (8 / 4 of 10): juggle or
  ground hits [?].

## Job t4core7 (2026-12-03): the motion blend, the body's turn, +0x15A [C, V where marked]
- **The motion blend** (0x253F30, run by every pose 0x1833D0 while gp-0x6AF4 is set; gp-0x6AE8 = 20 frames of reset at a
  round's start): mode +0xE74, frames +0xE8C, weight +0xE98 of +0xE90 (4096 a frame), pelvis offset +0xE7C, bone
  differences model +0x1AC (0x40 a bone); the last pose's local turns model +0x1A8 (copied from +0x18C after the blend),
  its pelvis +0xE60, its move +0xE78 (0x253DB8). Per pose: a1 (no blend out of a switch) = move +0x28 & 1, +0x173, +0x257;
  s1 (none toward the next) = +0x28 & 2, +0x330, frame <= the last active one, +0x15A, +0x261 with +0x173, +0x257. A
  running mode 1 ends when its weight is out or a1, 2 / 3 when the weight is in or s1. Then **0x254140** (a1 clear, +0xE78
  != the move): N = the frames to the first active one (at most 16; 4 without active frames when +0x14C >= 0), at most the
  frames left; N >= 2 -> mode 1: weight (N - 1) / N, differences = the last pose's turns - the new motion's at frame - 1,
  pelvis = +0xE60 - the new track 1 (x / z by the last root turn's rows 0 and 2). Else (s1 clear, no mode 1 / 2)
  **0x254218**: a pending entry (+0x334) before its frame +0x322 -> mode 2 over +0x322 - frame + 1 (0 while my move is
  within its active frames, or the next move's start 0x1A0BA8 + 1 is within its own), from this move at +0x322 to the next
  at its start; else **0x254330** within 16 frames of the end -> mode 3 over the frames left + 1, from this move at its
  length to the end's move at 0; weight from 0 up. 0x254840 moves the weight a frame. **0x183170** blends game bones 1-21:
  rows (our columns) + w x difference, row 0 normalized, row 1 squared to it and normalized, row 2 = 0 x 1 (+0xE88 = w, 1
  while a mode has no frames); the pelvis = track 1 + w x offset (offset y 0 with move +0x28 & 0x8000000; none with
  +0x31C = the entry's bit 17). The re-root at the pose (+0x198) takes the hips less the offset. [V: below]
- **The body's turn** [C; V below]: the root's matrix (0x183840) = root + R(+0x0E) track 0 + R(+0x7E)(pelvis, bones): the
  bones turn by +0x7E, root motion by the facing. At a switch (0x1A3308, option & 0x3C0): 0x40 facing = +0x7E; 0x80 both =
  +0x7C (to the opponent's hips); 0xC0 facing = +0x7C; 0x100 facing = +0x7C (or +0x8A when +0x82 >= 0x4FA4); 0x140 both =
  +0x8A; 0x180 facing = +0x8A (before the root of 0x1A0F78). The class (& 0x3F, table 0x30AF40) sets the mode +0x182: 1 ->
  12 (none), 2-4 / 5-7 -> 4, 3, 2 (7 when +0x82 / +0x86 >= 0x4FA4), 8-0xD -> 4, 3, 2, 1, 6, 5, **0xE -> the homing**
  (+0x172 = 1, +0x2BE = first active - 1 frames of (+0x7C - +0x7E) / them; t4core6's "class 7" was this entry), 0xF -> 9.
  Per frame (0x1AF3E0): +0x2BE frames of +0x7E += +0x2C0 (0x1AF8D0); modes (0x1AFBD0, table 0x30B480): 0 +0x7E = facing;
  1 both toward +0x8A (30 degrees a frame, total 0x7FFF); 2-6 (5, 6 away) +0x7E toward +0x7C over the frames to the first
  active one, 3 / 14 degrees a frame before / after frame 8 (half for 3, 6; 1 in the counter window), total 0x5555; 4
  likewise with 2 / 3 degrees, total 0xE38, only while +0x2BE is 0; each then 7 from the first active frame or at the
  total; 7: every 5 frames of the active ones (+0x82 < 0x5556) +0x2BE = 5 (or the frames left) of the way to +0x8A, 3
  degrees a frame at most (an attack's stops after its active frames outside +0x261); 9: (+0x8A - +0x7E) x min(frame, 8) /
  8, 10 degrees at most. +0x8A = +0x7C (- 0x8000 with +0x82 >= 0x4000) beyond 512 mm (0x1A5660). Not ported: modes 8,
  10, 11, 13+ (classes 0x10-0x13, 0x15, 0x24, 0x2A), the opponent's +0x2C6 cases, the CPU's mode 9, the +0x7E change of
  0x1A0ED8 (the motions' track 3 yaw) and the pivot on bone +0x160 (0x1B06E4).
- **+0x15A** [C; V Paul's 400]: a class 0x2000 entry (& 0x3C00) adds 1 (0x1A315C); a switch on a frame without a hit
  (+0x254) clears it with +0x173 (0x1A2BF4); 0x1A4A18's +0x2E is 40 % with it. 0x1A46C0 is the identity: no juggle or
  ground scaling in 0x1A4A18 itself (+0x2C: d x 12 / 10 + |defender +0x152| x 3 / 10, the latter x 3 / 10 x frame / first
  active again when neither has +0x2C8).
- **Feet IK on the attack points** (not ported): 0x1B4488 moves bones 3, 4, 8, 12, 16, 20 by limb data 0x1CE8DB0 + 0x310
  player + 0x70 limb + 0x50 (x / z subtracted when y > 0, else added), written by the foot IK 0x1866D8-0x189708 from the
  floor under the feet. On the Jungle the knee / foot spheres (game bones 19, 20, 15) are 40-120 mm off PCSX2's without
  it: the IK and the floor (UNDNEW) under each foot are needed first.
- Checked [V]: `moves::body_tests::bodies_as_pcsx2` (`tests/t4_bodies_steve.json`, `t4core/steve5.json` rows 1, 3, 13, 15,
  30: both fighters' head and arm spheres from their hips, turned back by +0x0E): worst sphere 15.3 mm median / 91.5 mm
  90 % with neither, 12.3 / 85.4 with the blend, 8.3 / 65.1 with the turn too. Rows as PCSX2 played them: Steve 80 / 97,
  Paul 63 / 80, Christie 93 / 146, Jin 63 / 78 (were 74, 56, 64, 54); Steve's rows 1-16 per frame: both moves on 1450 of
  1463 frames, distance off 42 mm median (56); hits' damage Steve 126 / 134, Paul 102 / 103, Christie 178 / 196, Jin 92 / 98.

## Job t4core8 (2026-12-03): the body on the floor (0x187808), the turn modes by class [C, V where marked]
- **The floor** (0x189D18 = 0x18AC68 with mask 1): the highest polygon of the UNDNEW groups of flag 1 (the list
  0x1B3FE90 that 0x2148D8 builds) whose x / z outline holds the point (areas: the fan from the last corner against the
  triangles with p, within 0.001); height (n . v0 - nx px - nz pz) / ny. Other groups (the Jungle's canopy, flag 0x8000 at
  8 m) are not floor. [V: Steve's drop on the Jungle, below]
- **0x187808** (from the pose 0x1833D0 after the FK, before the hit volumes): (1) the attack aim: all 7 limbs' +0x50
  fade x 0.9; at a move's frame < 2 (+0x9C) with active frames, per volume (+0x2C / +0x2E end bone 8 / 12 / 16 / 20 ->
  limb 2 / 3 / 0 / 1, root 6 / 10 / 14 / 18) and hit level +0x154 in 0x412 / 0x706 / 0x800: the limb at the last active
  frame - 1 (0x254918 / 0x254A28) on the floor under its hips turned about (v x up) by atan2(my height - the opponent's
  (gp-0x5068 + its drop), 1200) within 30 degrees; the offset eased in to the first active frame, held to the last, then
  1 mm a frame out (0x1CE9400 + 0x70 p). (2) The drop (0x1CE93D0 + 0x14 p +0): the lowest floor under the feet, hands
  and chest within 150 mm of the lowest (under the root in the counter window +0x261 or +0x18E; the opponent's with
  +0x18F); falling at 6.5333 a frame, rising 0.2 / 0.8 (0.5 / 0.5 with 0x25CB18); held 140 mm over the floor under the
  hips (+0xE44); added to +0xE04 / +0xE44 (the body). Game mode 0x10 (practice) adds no lift for a foot pointing down.
  (3) The feet: 0x1873B8 (limb record 0x1CE8DB0 + 0x310 p + 0x70 k: spring +0 x 0.7 a frame, last place +0x40,
  10 mm hysteresis) puts the ankle (b16 / b20) up by what its toe tip (b24 / b26) and heel (b23 / b25) go under the
  floor (+28 mm sets the contact bit 0x1CE94E0); 0x186D78 bends thigh / shin (lengths 0x2D8FE0 = b15 / b16 local x)
  to it, the foot keeps its world turn; the toe (b17 / b21) bends up by atan2 where (120, 0, +-60) of b24 / b26 would go
  under. (4) The hands (b8 / b12, limbs 2 / 3): kept |x row's y| x 100 + 50 mm over the floor and moved by the aim,
  upper / lower arm (b7 / b8 lengths). Not ported: the tilt on slopes while down (+8 / +0xC, 0x188B4C), the chest and
  head off the floor (limbs 4, 5), group flag 0x400 (0x18A228). The head look-at is 0x18B5E8 (before 0x187808: b3 / b4
  turned to the opponent's b3), not ported.
- **Turn modes by class** (0x1A3A40, all of table 0x30AF40): 0x10 / 0x11 -> 11 (sidesteps, per frame 0x1B0478 from +0x6C
  / +0x74), 0x12 -> 10, 0x13 / 0x18-0x1E -> 12 (reactions; the body turned by the record's +0x2BE / +0x2C0), 0x17 -> 8
  (guarded: toward +0x8A by frame / +0x1E, 5 degrees at most: ported), 0x20-0x2B -> 14-25, 0x2C-0x3B others.
- **PCSX2 session 8** (2026-12-03 02:01-02:13, LOCK t4core8, `re/session8.sh`, `re/trace7.py`): all 97 of Steve's rows
  (`t4core/ik_steve.json`: +0xE74 / +0xE90 / +0xE98, +0x182, +0x7E, the ground record, 18 bones' places, the aim and
  limb offsets); P2's pad (0xFFF14) does not drive the practice dummy.
- Checked [V] (`moves::ik_tests::feet_as_pcsx2`, `tests/t4_ik_steve.json` rows 1, 3, 13, 15, 30): legs from the hips
  41.2 -> 26.6 mm median, the feet's height 99.2 -> 26.5 mm, the drop 7.7 mm; the blend's mode / frames / weight as
  PCSX2's on 74.7 % of frames (ours one frame ahead, two at a switch: the second pose after a switch steps it again);
  +0x182 on 82.9 % (99.5 % with the reactions' 12, which costs Christie 2 rows until their body turn is ported). Left:
  the feet's FK (PCSX2's toe tip b24 lower in the stance: the ankle 30 mm higher).
- **Guard** (0x1A48F8, read; the dummy's STAND GUARD traced): guarded (+0x29) when the defender's +0x156 & the attacker's
  +0x154 and +0x82 < 0x4000; chip (+0x2A) only with global 0x35A46C or the attacker's +0x2C8 (both 0 in practice: the HUD
  shows 0); the guarded reaction +0x48 / +0x4A (class 0x17 -> turn mode 8). PCSX2 session 8b (02:35-02:48, state 27 =
  state 22 with TRAINING DUMMY: STAND GUARD, `t4core/sstates`, `t4core/steve_guard.json`, all 97 rows): the dummy enters
  its guard 127 for highs and mids (+0x156 0x10) during the attack, not for lows. Row player: the dummy holds back (pad
  4) while P1's move is a guardable attack up to its last active frame (`moves::guard_tests`: 56 of 96 rows, both
  fighters' moves and the damage, as PCSX2; the rest: 127 again between two hits, throws, lows, juggles). Not done: the
  start-up bonus +0x2C (needs COUNTER ATTACK ON traces and the dummy's attack choice), the practice dummy's code.

## Job t4core9 (2026-12-03): juggles, throws and breaks, sidesteps [C, V where marked]
- **Juggles** [V]: a class 0x2000 entry (the counter path's 0x2318: a hit on a dummy in its counter window or with +0xC8 &
  0x400) runs **0x1B17C8** after +0x15A += 1 and frame 1: up = clamp((+0x644 hips' rise + +0x690 attack's rise) / 8 +
  4 dmg + 40 - 7 (n - 1), +-100), ahead = clamp(dmg + 10 + 7 (n - 1), 0, 100) (dmg = the slot's dealt damage +0x286, n =
  +0x15A; [V +0x2F8 in the traces]); the frames t to come down to the side's height (0x30B550: 440, 550, 436 x 4, + the
  floor 0x189D18 under the hips) from v t - 3 t^2 (sqrt), at least the side's frames (0x30B560: 37) when not down, + 10 on
  the first juggle hit; v cut so it lands there ((drop + 3 a^2) / a, a = 40 in practice). +0x26F = 1, +0x2EC = 0,
  +0x148 = 255 (the move holds at its +0x1F: 0x1A2888); without the counter record (+0x32C) a float (+0x270, +0x304 =
  hips) pushed straight away (0x30B540: 100, 50, 10 + ahead, 255 frames), else the record's block 3 (+0x00, dir +0x1C,
  turn +0x28). Per frame (0x1AFB20, after the pushback): a float vy -= 6, +0x304 += vy; else +0x2EC += 6, y += vy -
  +0x2EC; y <= 0 ends both. The root's height (0x1A3198): into a move of +0x28 bit 27 y = the hips', out of one 0 (+0x4C
  0). Landing: the air move's list (move 1) has 0xD7 p (game bone p, 49 = a helper of b13: (120, 0.1, -50) + y + the next
  frame's rise 0x1AF370 <= the floor) -> move 2 at +0x326 (effect 0x5D 0x30); 0xD8 p: the hips within p of the floor
  next frame while +0x644 < 0. In the air the body is not put on the floor (PCSX2: hips = root y; 0x188408 not ported).
  PCSX2 session 9 (03:15-03:29, LOCK t4core9, `re/session9.sh`, `re/trace8.py`): the Sample Combos of all four
  (`t4core/juggle_*.json`); test `juggle_tests::juggles_of_all_four`: 2840 of 6217 frames, the speed up within 1 mm a
  frame (median, 90 %); `ik_tests::juggles_as_pcsx2` (Steve on the Jungle, session 8's trace). Left: a first launch is 1
  mm a frame under PCSX2's (its hips off the ground reaction ~40 mm), so later hits land a frame apart.
- **The early end** (0x1A1D90) [V rows]: the walker returns the 0x8000 end entry; within its window (+0x10..+0x11, or
  from +0x10 - 5 with a button new) the end entry's move list is walked at frame 1 and its entry taken at +0x10; at the
  motion's end the end entry's move **and option** (+0x0C: e.g. 1021's 0x6A keeps turn mode 24 into 1022).
- **Class 0x800 start** (0x1A2FC0) [V]: +0x326 (effects 0x5D p, 0x5E frame + p, 0x5F +0x9C - p, 0x60 0x1000 + p, 0x61
  0x2000 + p, 0x62 +0x9C + p; every 0x800 entry carries one): 0x1000 frame + n, 0x2000 frame - n, 0x4000 / 0x8000 from
  +0x9C, else the value; wrapped by the length.
- **+0x88** (0x1A5660) [V guard / breaks]: (my turn - +0x7C + b0) against the list's bounds (header +0x98 + 8 +0x18C:
  10012, 20024, 15473, 14563): 0 front, then 3, 2, 1 (1 and 3 swapped). Codes 0x37-0x3E test it.
- **Throws** [V]: classes 2-0x17 (0x1B538C: base by o+0xC8 0x80 0xA / 0xE, 0x40 2, 0x20 6, behind 0x12 / 0x13; + 0, 2,
  1, 3 for o+0x88 0, 1, 2, 3); a taken class 0x1800 entry: 0x1A6BD8 -> **0x1A19B8**: the partner plays the thrower's list,
  its move = the reaction record +0x34 of the throw's hit record (class 0x1ED6, frame 1), both at once (pairs m / m + 1).
- **Breaks** [V]: 0x19DBE0 sets +0x268 (1 new), +0x269 (2 new), +0x26A (1 + 2 held, one new), else clears them, unless
  +0x179 (set by testing codes 0x5A-0x5C, cleared at a switch) and one is set. The thrown move's list: 0x5A / 0x5B / 0x5C
  within its window (Steve 885 1 + 2 frames 1-17, 557 2 frames 1-10) -> the break move by class 0x1800 (the partner
  follows). PCSX2: the practice dummy ignores port 2; +0x19D = 0 (human) and +0x3E = 0 (port 1) make it read P1's pad
  (`re/trace9.py`: the demonstration until the grab, then only the break press): 33 traces of Steve, Paul, Christie, Jin
  (`t4core/break_*.json`, test `break_tests::breaks_as_pcsx2`: 30 frame-exact; Christie's Role Throw grab misses).
- **Sidesteps / sidewalks** [V breaks, rows]: turn mode 11 (0x1B0478, classes 0x10 / 0x11): facing = +0x8A - 25 deg x
  frame / length by the side the motion goes (atan2 of the pose's tracks 0 + 1, +0x6C / +0x74), +0x7E a fifth of the way;
  modes 14-18 / 19 to +0x7C by 1 / 40, 30, 20, 10, 5 (50000 / (distance + 5000)), 20-25 the same to +0x7C -+ 10 deg
  (0x1AEFE0); each re-roots on the hips (+0x198). +0x182 is 0 at every switch (0x1A29E4). Not ported: mode 10 (0x1B0374,
  toward +0xE0 / +0xE4 beyond 1200 mm), the pivot on bone +0x160 (0x1B06E4), character 7's -10 deg.
- Rows as PCSX2 (moves, hits, damage): Steve 84 / 97, Paul 74 / 80, Christie 107 / 146, Jin 66 / 78 (were 80, 63, 93,
  63); STAND GUARD 71 / 96 (56); legs from the hips on the Jungle 41 -> 23 mm (median).

## Job t4core10 (2026-12-03): the launch's speed, timed effects, the motion's end [C, V where marked]
- **Timed commands run their effects** [V]: 0x1C2E90 -> 0x1C2B70 (per fighter, at the frame's start after the move step
  0x1A6B50 -> 0x1A2740, before the update): the move's block 7 list (move +0x24: u16 frame, u16 0x8000 | code, u16 p, 0)
  for the frames (+0x98, +0x94] the step went through (+0x98 = the frame before it, 0x1A28AC); frame 0x4000 | f from f
  on, 0x2000 | f up to f, 0x8000 | f by the move's time (second loop over +0x9C..+0x9E), else f; skipped while +0x4C != 0
  or +0x19B == 0. The effect table 0x30CA50 is indexed by code - 1: **0x7E** speed up +0x2F0 = +0x300 = p, **0x80**
  +0x2F0 = +0x300 = the launch's +0x2F4 + p, **0x81** a float's speed away +0x2E8 = the launch's +0x2F8 + p with
  +0x2AE = 255 (the table 0x30B540 keeps its own count +0x2B0), 0x76 airborne.
  Every air move 1 carries 0x8080 p = 1 (and 0x8081 p = 12): **the "1 mm a frame slow" launch was this +1** (the launch
  0x1B17C8 itself was ported right; its hips +0xE04 are the frame before's). Move 19 (a counter launch's air move) has
  0x807E 80. Checked: the juggles' speed up off by 0.0 / 0.0 mm a frame (median / 90 %, was 1.0 / 1.0).
- **Timers** (0x1B0888, the update): +0x2D6 and +0x2E0 count up (to 0xFFFF), +0x2D8 / +0x2DA down to 0 (Paul's 984 sets
  +0x2D8 = 22 by 0x8027 at frame 1: his 984 -> 173 walk depends on it).
- **The motion's end** (0x1A1D90 when the walk returns the 0x8000 end entry, window lo = +0x10, hi = +0x11): with +0x14A
  (the playback direction, 1) > 0 the early path (the end's move's list walked at frame 1 the same frame) runs only
  within [lo, hi] or from lo - 5 with a button new; else, when frame + +0x14A passes the motion's length (0x1A2264), the
  end entry is taken by 0x1A05E0 as any entry: its effects, its option (class 0x800: the start +0x326 from the last
  frame), and the end's move's list is walked from the next frame. [V: Steve's 2 -> 26 shows 26 a frame before 31 as
  PCSX2; Christie's Role Throw sidestep 1008 -> 1009 at frame 27 as PCSX2, was 1]
- **The dummy's place** [V]: `re/trace4.py place` puts P2's root `dist` along the roots' line (P1's facing), not the hips'
  (+0x7C differs from the facing by 2-12 degrees at the start). The row player on an arena (`Fight::on`) now does so;
  `tests/t4_ik_steve.json` / `t4_juggle_steve.json` carry the roots' 900 mm. IK on the Jungle: legs 22.5 -> 18.3 mm,
  feet's height 25.7 -> 17.6 mm, drop 7.7 -> 2.7 mm; juggles' heights off 0.0 / 14.5 mm (was 0.0 / 159.7).
- The floor under the trace roots: Paul's / Jin's practice arena is the Beach (floor 400 at P1's root), Christie's is
  flat at 0 (`juggles_of_all_four` lifts a flat floor at 0 onto the traced hips: same drops).
- **0x1A3238 -> 0x1A0ED8** (read, not ported): at a switch (not classes 0x240 / 0x2C0, +0x199 = 0, the new move's +0x28
  & 0x200 = 0) +0x7E += wrap(yaw(+0xC0's motion at +0x318 - 1) - yaw(+0x334's at +0x94 - 2)) x 65535 / 2 pi, yaw =
  atan2(-m02, m00) of 0x184A98's rotation (0x184508's 9 channels, the rotation from its channels 6-8: Rx, Ry, then the
  quaternion 0x253678). Our sampled channels 6-11 are 0 in Steve's moves (the rotation is in 12-14): the 0x184508 layout
  is not ours; candidates tried did not match +0x7E in `t4_ik_steve.json` (PCSX2: Steve's 260 -> 276 drops +0x7E by
  ~1000 more than ours). Left with the facing errors below.
- **What is left on the rows and juggles (one shared cause)**: the bodies' places a few cm / 0.5 degree off — P1's +0x7C
  at a switch 100 units off PCSX2's (our hips 10 mm sideways in the stance: the pose / blend), +0x7E at switches (the
  above), the root 40-100 mm off after homing / +0x16 movement at switches (PCSX2 holds the root a frame at 247 -> 402;
  homing reads +0xBC's window, not +0xC0's). With the juggles' heights now exact these decide the hits on a juggled
  dummy (Paul 19, 68, 71, 72; Steve 89 / 90; Christie 133; Jin 68) and the throws' sides (Christie 120 0x80: grab whiffs
  by side 1; 121: pair 886 / 887 for PCSX2's 882 / 883).
- **The dummy's wake-up** (second shared cause in the juggles): on landing PCSX2's dummy leaves its down move at once into a
  get-up (Steve 564, Paul 435, Jin 581 at frame 1, one frame after the down move 30 / 35 / 38 starts); ours stays down
  (Steve 86-88, Paul 70 / 71, Jin 65). Not read: the practice dummy's own input (block 12 / +0x19E, TRAINING DUMMY
  settings) — the same code as the dummy's guard.
- Rows as PCSX2: Steve 84 / 97, Paul 71 / 80 (74 with the old launch: hits that landed only because the dummy fell 1 mm a
  frame faster), Christie 109 / 146, Jin 66 / 78; breaks 30 / 33; juggle frames 2768 / 6217 (2840 before, same reason).

## Job t4core11 (2026-12-03): the option transform, +0x7C, the practice dummy, throw damage, 8-way
- **0x1A0ED8** (ported): +0x7E += yaw(old motion's track 2 at +0x318 - 1) - yaw(new at +0x94 - 2); track 2 = channels
  6-8 (0x184508 decodes the first 9 channels exactly as ours; 0x184A98: Rx(ch6), Ry(ch7), quaternion about the result's z
  row by ch8; 0x1844D8 atan2(-m02, m00)). Steve's track 2 is 0 in every traced move: no effect there. The +0x7E errors
  were elsewhere:
- **0x1A0D00** (every take of an entry, 20 call sites, +0x324): class 0x400: when 0x1A0CC0 (the next move has active
  frames, +0x322 + 1 < last, last <= length) and the turn class is not 2-4 -> class 2; without, a turn class 2-4 -> 0x193.
  Other classes: turn class 2-4 / 0xB and the next move without active frames -> 0x193. [V Steve's 259 -> 260 (0x401)
  turns by mode 4, 186 -> 405 (0x102 -> 0x193) by 12 as PCSX2]. +0x322 = entry byte +0x12 (0xFF: the motion's length),
  the end path the frame.
- **Class 0x13** (0x1A3D88): +0x2BE = first active - 1 (none: the old move's length, 16 at most), +0x8A = +0x7C (- 0x8000
  with +0x82 >= 0x4000), +0x2C0 = (+0x8A - +0x7E) / +0x2BE, mode 12. Effect 0x51 = own +0x182, 0x52 the opponent's.
  Mode 12/13 (0x1B06E4) = the pivot on bone +0x160 (-1 at every switch: none seen set).
- **+0x7C** [V session 11]: 0x1A5660 is called at the update's start, in the move step before the walk (0x1A6508), in
  the switch (0x1A2E88) and by the requirement test (0x1B5300); PCSX2's records match the angle of the current +0xE00
  (after the push-out; +0xE00 = bone 0 + this frame's push) within 10 units except at switches. Recomputing ours at those
  points was tried: mixed (bodies better, Steve 89 / juggle heights worse) because our hips are themselves 5-10 mm
  sideways in the stance and the push-out differs by a frame; reverted, left for the pose.
- **The practice dummy's input** (0x19F398 by +0x19D; 0x19F704 -> 0x1AC4A8 = 0x2AFF48 the TRAINING DUMMY setting ->
  table 0x30AED0 -> 0x19E960 behaviour (table 0x30AE10)): default (4, 0x19EADC): +0x196 1/2/3 -> back / up / d-b;
  down (+0xC8 & 4) with +0x15C (= +0x328, the raw destination the move was entered by) == move +0x10 -> up (gets up).
  STAND GUARD (5, 0x19EBC4): down -> up; back from the attacker's first active frame - 1 (- 2 for +0x14 0x250B / 0x2565
  / 0x61CC) to its last when its +0x154 & 0x10. [V ported: juggles 2768 -> 3428 frames, guard 71 -> 74]
- **Throw damage** (0x1A5F68 -> 0x1A4880): effects 0x22 / 0x23 / 0x24 set +0x28A = p, +0x26C = 1 / 2 / 3 (cleared at the
  frame's start 0x19A2F0); damage = own kind 2 (+0x28A, 0: +0x152 the hit record's), - kind 3, + the thrower's kind 1
  when I am a partner (+0x14C < 0: class 0x1C00 entries count it down, 0x1800 up, others 0). [V Jin 922 5/8/17, 928,
  937 50, 947, 965 35 = PCSX2's level 0x800 HUD hits]
- **Requirement 0x51 / 0x52**: +0x2C2 / +0x2C4 both 0 / not; **0x53**: +0x6B0 not 0 (the push-out moved me) [V: the run
  159 stops on the bump].
- **PCSX2 session 11** (04:29-04:41, LOCK t4core11, `re/session11.sh`, `re/trace11.py`, state 22 Jungle): Steve's rows
  1, 3, 13, 15, 30, 86-90, 92 (`t4core/t11_steve.json`: +0x7C, +0x82, +0x8A, +0x182, +0x324, +0x2BE/+0x2C0, root,
  +0xE00, bone 0, +0x6B0, +0xE0/+0xE4, +0x6C/+0x74, input +0x6C8/+0x6CC, +0x19C); 8-way walks from 2.5 m
  (`t11_walks.json`); Christie 13, 103, 109, 120, 121 on state 24 (`t11_christie.json`, not used yet). Fixtures by
  `re/turns_fixture.py`: tests `turns_as_pcsx2`, `walks_as_pcsx2`.
- Rows: Steve 88 / 97, Paul 73 / 80, Christie 109 / 146, Jin 71 / 78; breaks 30 / 33; juggles 3428 / 6217 frames (5 of
  20 Sample Combos whole); guard 74 / 96; walks 2346 / 2348 frames.

## Job t4core12 (2026-12-03): the game frame's order, +0x7C in the walk, the anchor, +0x25E [C, V where marked]
- **The frame's order** [C 0x19A7D4..0x19A80C, 0x1A6B50, 0x1A6970, 0x1A6508; V]: 0x1B4DB8 (the volumes' starts, from
  the last pose), **0x1A6B50 the move steps** (per fighter 0x1A2740: the pending entry +0x334 when +0x94 >= +0x322,
  else +0x94 + 1; a due class 0x1800 entry first runs 0x1A19B8 and both fighters' 0x1A2740), 0x1A58E0 (+0x25C-+0x25E
  cleared; +0x25E set for both while +0x14C), 0x1C2E90 the timed effects, 0x1A4EA8, 0x1B0E78 the updates (all), 0x1BFE90
  the hips' copies, 0x197FF0 the poses; then the sim (distance, push-out, hit test, reactions), the input 0x197F28 and
  **0x1A6970 the walks** (0x1A6508 by the frame's parity: 0x1A5660 from the hips after the push-out, the reaction
  0x1A2368, 0x1A1D90 — they only leave the pending entry). There is no second pose at a switch (0x1A64C8 is in
  0x1A6430, not on this path). The row player had the move step at the frame's end with a pose after a switch: its
  poses ran a frame behind the move shown (the "stance hips 5-10 mm sideways" and "+0x7C 100 units off" were this), the
  blend stepped twice at a switch (the "blend's frame lead") and the push-out saw no movement on a move's first frame
  (the "push-out a frame late on lunges"). A PCSX2 record is the frame's end: move / frame after the step, the pose of
  that frame. [V: Steve's stance hips within 1-2 mm; the blend's mode / frames / weight as PCSX2's on 100 % of session
  8's frames (74 %); legs from the hips 18.1 -> 11.6 mm; walks' +0x7C 44 -> 2 units, hips 8.4 -> 0.5 mm]
- **+0x7C** [V]: 0x1A5660 runs in the update (the hips the frame began with) and in the walk (after the push-out); the sim
  keeps the update's. PCSX2's records: +0x7C = the angle of the recorded (post-push) hips within 4 units (Christie),
  except records now and then read before the walk (the old value).
- **The re-root** (0x183514, +0x198) [C]: the drawn move (+0xBC) sampled at +0xA8 - +0xCC / 4096 - 1 (at least 0),
  tracks 0 + 1 in x / z plus the blend's pelvis offset +0xE7C / +0xE84 x +0xE98 / +0xE90 (while +0xE74), turned by
  -+0x0E; root = +0xE00 - it.
- **+0x14** (the anchor a class 0 switch puts the root on) is the pose's root + track 0, before the frame's push-out [V:
  Steve's 121 -> 262 reaction root as PCSX2's, was 50 mm further].
- **Effect 0x56** (0x1C21C8): both fighters' +0x25E = (p == 0): no push-out this frame; +0x14C (a throw) sets it too.
- **Session 8's pads** (`tests/t4_ik_steve.json`) lead their records by a frame more than session 11's: the feet test
  now pairs them by move and frame (all 1326 frames).
- **Christie** (`t11_christie.json` -> `tests/t4_turns_christie.json`, test `christies_turns_as_pcsx2`): 2997 / 3938
  frames with both moves and frames; Role Throw (120): her sidestep 995 is pushed out at 995@3 where PCSX2 is not (none
  until 995@4, 22 mm): +0x7C then drifts 30 -> 400 units through 1008 / 1009 and the grab (484@13) misses. Super
  Carnival (109) hits nothing in ours; 13's dummy goes to 670 for PCSX2's 422.
- **The knees and feet** (session 8, Steve on the Jungle): PCSX2's ankles 30 mm higher and its feet pitched toe-down
  (heel 36 mm over the toe tip, ours 13), its toe tip b24 exactly on the floor; our knees 35-45 mm off: they decide the
  push-out's depth on lunges (knee 19 against knee 19: PCSX2 28 mm at 259@2 in session 4, ours 4 mm).
- Rows: Steve 89 / 97, Paul 74 / 80, Christie 111 / 146, Jin 71 / 78; breaks 27 / 33 (Jin's 52 x 2 now take the other
  side: his circling sidewalks 1117 / 1118 end ~400 mm elsewhere; no places traced for them); juggles 3502 / 6217
  frames (5 of 20 rows; Steve's 90 and Paul's 72 launch 1 mm a frame fast); guard 77 / 96; walks 2346 / 2348.

## Job t4core13 (2026-12-03): costumes, push-out radii, the move's time, +0x25F, turn modes 10 / 12, facing 0x300, guard [C, V where marked]
- **PCSX2 session 13** (05:33-05:41, LOCK t4core13, `re/session13.sh`; `re/trace13.py`: the legs' 0x90 records, local
  and world, and limb records 0 / 1 -> `t4core/feet13.json`; `re/trace11.py`: Jin 52, 50 on state 26 -> `t13_jin.json`,
  Paul 54, 52 on state 23 -> `t13_paul.json`; `re/feetchk.py`). The practice states' fighters (select records
  0x36EA40 / 0x36EAA8 +12): P1 Steve 65, Paul 1, Christie 33, Jin 36; P2 64, 0, 32, 37.
- **The feet** [V]: 0x187808 / 0x1873B8 were ported right; every record is its parent's world x its local. P1 plays
  the slot's second costume, whose heel / toe helpers 23-26 are longer (Steve 147 / 63, the dummy 115.5 / 31.5): the
  "ankle 30 mm higher, toe pitched down" was P1's longer toe point (63 mm under b17) reaching the floor. Move lists
  and banks are the same for both costumes. Legs from the hips 11.6 -> 4.9 mm, feet 16.5 -> 3.1 mm, drop 1.5 -> 0.3.
- **Push-out radii, second pass** 0x1AEC74 (after every +0x32 case): a move with active frames drops spheres 1, 2
  (arms); else +0x173 (hit) or the counter window with +0x644 >= 0 drops 6, 7 (feet); else move +0x28 bit 4 drops 4-7.
  With +0x4C != 0 (lying) all radii are 300 (+0x4C 6) or 400 (0x1AED2C: not ported). [V: the juggle launch frame no
  longer pushes the dummy back into P1's kick: Steve 90's "1 mm a frame fast" launch was its place on the sloped floor]
- **The move's time** +0x9C / +0x9E (0x1A2850): +0xB4 += +0xCC, +0x9C = ceil(+0xB4 / 4096), +0x9E the old one; 1 / 1
  at a switch (0x1A42EC). 0x1C2B70's second loop runs block 7 entries 0x8000 | t for t in (+0x9E, +0x9C] (both loops
  from the frame before when +0x260, set at every switch). Effects 0x3A / 0x3B (+0x2E0 = p +- +0x9C), 0x62 (+0x326 =
  +0x9C + p); 0x1A0BA8's start: 0x1000 / 0x2000 +- low byte, 0x4000 / 0x8000 the same plus +0x9C - +0x94, else the
  low byte. [V: air move 3's 0x8001 entries 0x8080 / 0x8081: juggles 3986 -> 4176 frames]
- **+0x25F** (0x1A2CE0): set at a switch when the new move's motion differs from the old one's (or +0x178 = 1 / 3),
  cleared by each step (0x1A2878). Turn modes 14-25 set +0x198 (re-root on the hips) only without it (0x1B0664); modes
  10 / 11 always; classes 0x400 / 0xC00 / 0x1000 without bit 16 set +0x198 at the switch (0x1A3880..0x1A390C; 0x400
  not with +0x178 = 3); 0x25408C ends a blend of mode 3 on it; the pivot (0x1B06F4) skips on it. [V: Jin's 52 sidewalk 1117 ->
  1118 keeps the anchor: his places within 2-4 mm to the grab, 932 as PCSX2; walks' hips 12.3 -> 0.7 mm at 90 %]
- **+0xE0 / +0xE4** (0x1A29EC): at every switch the opponent's hips +0xE00 / +0xE08 as integers. **Turn mode 10**
  (0x1B0374, class 0x12): beyond 1200 mm (gp-0x6B10) the facing turns toward them, +0x8000 when more than 90 degrees
  off, by (target - facing) x +0x94 / move +0x1C, clamped to 0x5B0 (0x1AEF50), the body with it, +0x198 set; nearer
  nothing. [V +0xE0: within 10 mm of PCSX2's on 2304 of 2346 walk frames; no traced row takes class 0x12]
- **Reactions' turn mode 12** (0x1A40C8): classes 0x18-0x1E set +0x182 = 12, +0x2BE = +0x2C0 = 0 (0x1A0DC0: +0x2C2 =
  min(+0x2C2 / 2 + damage, 0x42), +0x2C4 = the motion's length; 0x1A0B48: repeated side reactions +0x2CC / +0x2CE).
  Modes 12 / 13 only pivot on bone +0x160 (0x1B06E4; set by effect 0x55, cleared at a switch): in none of the four
  fighters' lists. [V: Steve's turn modes as PCSX2 on all compared frames]
- **Facing class 0x300** (0x1A37A4, after the launch 0x1B17C8 and the yaw of 0x1A3238): facing = +0x8A, less the
  reaction record's +0x1C when the old move (+0xC0 is updated later, 0x1A4280) has +0x28 bit 2; +0x7E kept. Class 0x280
  sets both to +0x290; 0x1C0 / 0x200 / 0x240 / 0x2C0 (+0x78, throws): not ported. [V: the launched dummy's +0x0E 1612
  -> 119 units off]
- **+0x80 / +0x88** come from the float body turn +0x20, which follows +0x7E: PCSX2's +0x82 = |+0x7E - +0x7C| on every
  frame where +0x0E and +0x7E differ. [V]
- **Guard** +0x156 = +0xC8 & 0x18 at a switch (0x1A2B30; 0 and +0xC8 &= ~0x18 when +0xC8 bit 8 and not +0x1A1) and in
  the update (0x1B0BE8: 0 in the counter window or with +0x82 >= 0x4000). +0x1A1 (a pad: neutral and back both give
  0x1052 in 0x1B0B9C) is P1's; the practice dummy's stance (0x1952, bit 8) does not guard, its get-ups (0x1052) do.
  The update's state from the held direction (0x1B0AD4: +0x17F, +0x6CC, the opponent's +0x170 -> 0x1052 / 0x3029 /
  0x2821 / 0x4072 / 0x4832 / 0x5029 / 0x5822) is not ported. [V: Steve's 88: 130 on the dummy in 565 guarded, 134]
- **+0xC8** also: effect 0x53 (+0xC8 = p) [V Paul's 69: the lying dummy airborne for the launch, side shortcut 2 ->
  move 7]; 0x1AF308 by +0x171 (bits 11-15 at the switch): kind 14 |= 4 from move +0x1D on (ported, then left out: the
  practice dummy's get-ups go wrong with it until its wake-up code is ported).
- **Walls**: Christie's air move 1 lists 1014 / 1018 / 1020 / 1022 under requirements 0x6F / 0x70 (wall contact):
  her Sample Combos 3 and 5 go to 1014 in PCSX2 (no walls in the row player).
- Super Carnival (Christie 109): its hits land in the positioned trace (session 11: the dummy's 689 on the frame
  PCSX2's does); the rows test misses them (the old fixture's hips placement without the floor).
- Rows: Steve 91 / 97, Paul 76 / 80, Christie 113 / 146, Jin 72 / 78; breaks 31 / 33; juggles 4261 / 6217 frames (8 of
  20 rows); guard 76 / 96; Steve's turns 3934 / 4488 frames, hips 26 mm median; walks 2346 / 2348, hips 0.7 mm at 90 %.

## Job t4core14 (2026-12-03): walls in the row player [C, V where marked]
- Tool: `t4core/re/eedis4.py` (`t4core/re/d.sh START END`): the PAL code with the EE's own ops decoded (lq / sq, COP2 macro ops:
  code.asm shows them as MSA / `.word`); `t4core/re/full_ee.asm` its whole fight code.
- **The body against the walls** 0x1B8A10 (called in the pose 0x183170 after the head look-at 0x18B5E8, before the floor
  0x187808; 0x1B8C40 is the lying fighter's, +0x4C 6): clears +0x280..+0x285, +0x292, +0x208 (0x1B96F0); the six points
  = game bones 0, 20, 16, 12, 8, 3 (0x2B0A40; +0x70 of the 0x90 records), radii 150 x 5, 225 (0x2B0A58); per point
  0x1B86C8 and each correction (x, z) added to all six, again while any moved (100 passes); +0x5B0 + 16 k = the points
  (next frame's "last"), **+0x650** = what point 0 moved. 0x1B8F00 (in 0x197FF0 after 0x1A6430) adds +0x650 to the root
  and +0xE00 (x, z; a throw's pair both by the larger one). [V Christie's juggles]
- 0x1B86C8: the point against every quad (objects at 0x2C6340, picked by 0x1952B0 round the path's middle; types by
  table 0x30C550: MHO's pillar and wall records, 0x50-byte quads), again while any moved; at the end +0x290 = +0x294
  (the first wall this frame: +0x292 never stays 2).
- 0x1B7E28 (a quad): y of the point and last place set to **100**; n = -normal (horizontal, unit); the quad moved out by
  r; the point must be on / past it and last frame's on / before it (d_now <= 0, d_now x d_last <= 0); the path's
  crossing (0x1B78F0; along it, else 0x1B7748 the projection) inside the quad widened by r in x / z from its box's middle
  (0x1B7770: turned by atan2(n.z, n.x) - pi/2, every edge's cross >= 0 in x / y); the point goes to its projection on the
  moved plane + 1 mm out. The contact (0x1B8228..): side = (-+0x20's units - units(atan2(N.z, N.x)) - 0x2000) mod 65535,
  wall = units(atan2(-N.z, N.x)) + 0x4000 (the normal's angle, 65536 a turn from +z toward +x); counted when the hips
  moved by the same are inside the widened quad and |heading - 0x8000 - wall| < 0x2390, heading = the body turn
  (+0x20) when +0x152 (my move's damage) and not +0x14C and +0x170 != 10, else **+0x2B4** (the direction the last hit
  / launch pushed: written with +0x2B2, which effect 0x74 alone turns): +0x280 + k |= 1 (side in [-5, 95] deg), 2
  ([85, 185]), 4 ([175, 275]), 8 ([265, 365]).
- **The switched move's wall entries at once** 0x1A6430 (in 0x197FF0 after the poses) -> 0x1A1C28 per fighter with
  +0x260 (set at every switch 0x1A2CEC, cleared by each step 0x1A287C): 0x1A09D8 walks the new move's list at its frame,
  only entries whose requirement list has 0x76; one taken: due at frame 1 (+0x94 = +0x322 = 1, +0x178 = 2), the move step
  0x1A2740, the timed effects 0x1C2FA0, the update 0x1B0F08 (0x1AF3E0) and the pose again. [V Christie's Sample Combo 5:
  the re-hit at the wall 464@20 -> 1014@1 the next frame as PCSX2, not via move 1]
- Requirements 0xE5 / 0xE6: hips - floor (0x189D18) < / >= p. Effects 0x4B +0x148 = p; **0x73** pushback = block 3
  record p (no direction: [V] PCSX2 ends a float's pushback at the landing move 2's 0x8073 113 (n = 0), and 1014's
  0x8073 1 is one frame of -450 mm along +0x2B2 = the wall's angle (0x8074 0): the 427 mm jump into the wall the hold-off
  puts back); 0x76 airborne = p, the juggle speeds cleared; 0x8A root = floor under the hips + p, hips with it.
- Checked: Christie's Sample Combos 3 / 5 on the Underground (arena 8: practice state 24): 1014 on PCSX2's frame where
  our dummy's place matches (combo 5: 186, root -2551 both; the splat's root within 1 mm for 6 frames), a frame late in
  combo 3 (our dummy 100 mm short of the wall since P1's 431 pushed it less at frames 20-24: item 5); juggle frames 4261 ->
  4593, 9 of 20 rows (Jin 66 whole). Rows: Paul 76 -> 75 (22: 0x8073 ends the float's pushback, so 370 reaches the
  dummy; PCSX2's juggles confirm the rule, the old rows fixture has no places), Jin 72 -> 73.
- **The update's down bit** 0x1AF308 (in the update after the state, 0x1B0C14): kind +0x171 (state bits 11-15 at the
  switch) 14 -> +0xC8 |= 4 from move +0x1D on, kept to the next switch (the switch writes the move's +4 without it): a
  launch entering an air move reads it clear [V: PCSX2's sliding dummy 0x7406; t4core13's "breaks get-ups" was the bit
  read at the switch]. The practice dummy's input (0x19E960, behaviour 4 0x19EADC) read in full: +0x196 1/2/3/4, down with
  +0x15C = move +0x10 -> up; the a1 checks (0xA-0xD, 8: distance 2 / 4 m, +0x82) belong to the other behaviours. Nothing
  else to port for the default dummy.
- **Requirements 0x2D-0x36** (0x1B6098..): +0x80 = units(+0x20) - +0x7C (signed), +0x82 its size (0x1A5660): 0x2D
  +0x82 > 0x4000, 0x2E <=, 0x2F +0x80 < 0, 0x30 >= 0, 0x31 +0x82 >= p, 0x32 < p, 0x33 +0x80 >= 0x3FFF, 0x34 in [-0x8000,
  -0x4001], 0x35 >= 0x4E38, 0x36 <= -0x4E3A. [V STAND GUARD 76 -> 81]
- **A move's early end** 0x1A1D90 (0x1A1F6C..0x1A2260): the end's move list walked at frame 1 with the body turned by the
  move's +0x12 (and round with the end entry's bit 15; restored after: not ported); an entry found: its effects, then the
  end entry's (0x1A05E0 both), due at the end entry's +0x10; +0x324 = 0x1A0D00(found's option), bits 14 / 16 / 17 the end
  entry's, 15 both's xor (0x1A21B4); **found class 0x400 / 0x800 under a class 0x800 end entry -> class 0x800** (0x1A2200:
  started from the end's +0x326) [V Christie's 306 -> 335 at 27, Sample Combo 1 whole]; +0x199 = the move's +0x28 bit 30.
  The motion's end path (0x1A2264..) keeps the end entry's bits 14-17 too and sets +0x199.
- **At every switch** (0x1A2CE8): +0x331 (option bit 15) turns +0x7E, +0x0E and +0x20 round; +0x199 (set only by the two
  end paths, cleared at 0x1A4304) turns +0x7E / +0x20 back by the old move's +0x12 and +0x0E = +0x7E, not into class
  0x1C00; 0x1A0ED8 is skipped with +0x199.
- **Throws** [V Paul's / Jin's throw traces]: 0x1A6B50 runs a due class 0x1800 entry's 0x1A19B8 (the partner's move =
  +0x34 of the throw move's hit record, class 0x1ED6, frame 1), then the **partner's** 0x1A2740, then the thrower's.
  Facing class 0x240 (0x1A3508): +0x14C 0 -> +0x7E = +0x7C (+ the partner's +0x88: 1 -0x4000, 2 -0x8000, 3 +0x4000),
  +0x0E = it, or both the partner's +0x0E with move +0x28 bit 7; +0x14C < 0 or bit 6 -> both the partner's. 0x2C0
  (0x1A35AC): either +0x14C 0, or mine > 0 -> turned round; else with bit 6 back by the old move's +0x12. Root class
  0x1800 (0x1A3924: +0x14C <= 0, or bit 6) -> 0x1A1320: bit 7 -> the partner's +0x14 / +0x1C, else my +0x14 - R(the
  partner's +0x0E) track 0 at the move's first sample, then +0x2BC = 16 frames of (partner root - mine) / 16 on root and
  hips (0x1AF820). Turn classes 0x14 / 0x15 (0x1A3E28): +0x14C 0 -> +0x2BE = 16, +0x2C0 = (partner +0x7E - mine) / 16,
  and +0x0E follows while +0x14C = 1 (0x1AF8D0); always the pushback ended; 0x16 (0x1A3E60) only that. +0x14C (0x1A41D4,
  after the turn class): 0x1800 up from 1, 0x1C00 down from -1. Paul's throws: facing 20128 -> 6 units, hips 602 -> 2 mm
  (median); Jin's 20855 -> 3, 1400 -> 36 mm; STAND GUARD 81 -> 85.
- **The rows test from places**: the positioned traces' roots at the row's start (fixture "root", `re/rowroots.py`), the
  practice arenas (Jungle, Beach flat, Underground) with walls, costumes: Steve 89, Paul 73, Christie 120, Jin 73 (were
  91 / 75 / 112 / 73 from the hips' distance on no floor; Paul's 18 and Jin's 52 land now).
- Juggles 10 of 20 rows, 4598 / 6217 frames; breaks 31 / 33; walks 2346 / 2348; Steve's turns 3934 / 4488; Christie's
  session-11 2982 / 3938 (row 13: P1's 383 turn mode 0 for PCSX2's 4 / 7 after the dummy's 422; 121: the Role Throw).

## Job t4core15 (2026-12-03): the motion speed, backward playback, session 15 [C, V where marked]
- **The motion speed** +0xCC (0x1A281C / 0x1A28F0): each step not taking an entry adds it to +0xAC (the frame) and +0xB4
  (the time, before the hold +0x148 is tested); +0x94 = +0xAC >> 12 within 1 ..= the motion's length (+0xA4 / +0xA8 the
  float), +0x9C = +0xB4 >> 12; at a switch +0xAC = +0x94 << 12, +0xB4 = +0x9C << 12, +0xCC = +0x14A x 4096 (0x1A4360,
  gp-0x6AD4); effects 0x6A / 0x6B +0xCC = / += p (signed), 0x6C / 0x6D the opponent's. [V Steve's 154 (-115 a frame to
  frame 10), Christie's 404 / 459 (0x1333), 440 (0x1266): juggles 4598 -> 5168 frames]
- **Backward playback** +0x14A (0x1A2EBC..0x1A30AC: the start frame by class): 0 frame 1; 0x400 my frame + 1 when
  0x1A0C68, else 1; 0x800 +0x326; **0xC00 the motion's length, +0x14A = -1; 0x1000 my frame - 1 (at least 1), -1**; 0x1400
  my frame + 1. Backward a pending entry is due at or before its frame (0x1A279C), which is the entry's +0x11 (0x1A1E44,
  forward +0x12); the end comes at frame 1 (0x1A2270: frame + dir <= 0). [V Jin's 179@10 -> 180@9 (class 0x1000), Steve's
  190: juggles 5168 -> 5404 frames, rows Steve 92 -> 94, Jin 74 -> 76, Steve from 2.5 m 16 / 16, guard 85 -> 86]
- **The blend toward +0xC4** (0x2542E8 / 0x254498): effect 0x70 +0xC4 = move p, +0x17C = my frame; 0x6F +0x17A, 0x71
  +0x17B (a switch clears +0xC4, sets both to 1: 0x1A2A74..0x1A2A8C); with no pending entry due later 0x254218 blends mode 2
  from my motion at +0x17C + +0x17B - 1 to +0xC4's at +0x17A - 1 over +0x17B frames (Christie's ginga 999 / 1002 / 1008
  at 29: 0x7A = 122 at 27 over 16). [C; no traced frame decides it]
- The blend step's s1 (0x253F30) also has +0x15A (the juggle count) and +0x257; a1 +0x257: not ported.
- **PCSX2 session 15** (07:30-07:37, LOCK t4core15, `re/session15.sh`, `re/trace15.py` = trace11's record + both fighters'
  push-out spheres +0x4B4; fixtures by `re/turns_fixture.py` with the dummy's root and facing): Christie 120 / 121 / 13
  (state 24), Steve 59 / 74 / 86 (22), Paul 38 / 43 / 53 (23), Jin 19 (26) at 900 mm; the Sample Combos Steve 89 / 90,
  Paul 69 / 71, Christie 133-136, Jin 67 / 69 at 1000 mm -> `t4core/t15_*.json`, test `ik_tests::session15_as_pcsx2`.
  (osascript did not quit PCSX2: SIGTERM to its pid does, `session15.sh` now so.)
- **The rows the placed test lost** (Steve 59 / 74 / 86, Paul 38 / 43 / 53, Jin 19): our first frame's hips copy (+0x6B0's
  weight: how far the hips moved since it) was off the floor (the row's first pose had no floor yet: 531 mm low), so a
  sphere touch on the first frame pushed the other fighter 266 mm (Paul 38's knees). Now posed on the floor once more
  before the first frame. Jin's 19: his 514 hits the dummy for 0, which the practice HUD does not list (every frame of
  session 15 as PCSX2's): the rows test counts hits that dealt damage. Rows Steve 89 -> 92, Paul 73 -> 77, Christie
  122 -> 124, Jin 73 -> 74.
- **Christie's ginga** (open): in 122 / 995 / 1008 / 1009 / 1002 her arm, chest and knee spheres (bones 11, 7, 3, 19, 15)
  are 50-140 mm off PCSX2's relative to the hips (hips and feet exact; 420 / 421 within 15 mm); not a frame offset (best
  at 0), not the blend (steady 122 frames too), not track 2 (0 in 122). Her stance 122 -> 335 switch turns +0x7E 1536 units
  off at once (row 134), which puts 431 384 units off and the wall splat a frame late. Her sidestep 995's early push in
  Role Throw (120: PCSX2 pushes first at 995@4 by 34 mm of arm sphere 1 against the dummy's chest) follows from it.
- **The airborne body** 0x188408 (open): in a move of +0x28 bit 27 the pose takes the floor under the anchor (0x18AC68)
  and goes on at 0x188B4C; ours skips the body on the floor in the air. Paul's 71: the re-launched dummy's knees 140 mm
  off at 1@1, so PCSX2's push-out at 286@11 (58 mm) is missed, P1 stays 60 mm off and his 381@16 hits the falling dummy
  (PCSX2: no hit).
- Juggle records read across the move step (the next record repeats them; Steve 89 @119) are not compared.
- Now: rows Steve 94 / 97, Paul 78 / 80, Christie 124 / 146, Jin 76 / 78, Steve from 2.5 m 16 / 16; juggles 5404 / 6214
  frames, 13 of 20 rows (Steve 86-90, Paul 68 / 70 / 72, Jin 65 / 66 / 67 / 68, Christie 132 whole); breaks 31 / 33
  (Christie 120 x 2); guard 86 / 96; walks 2346 / 2348; Steve's turns 4211 / 4488; session 15 Steve 1513 / 1636, Paul
  1169 / 1222, Jin 312 / 312, Christie 1753 / 2182, Sample Combos Steve 1292 / 1292, Paul 1095 / 1276, Christie 2203 /
  2892, Jin 1202 / 1262.

## Job t4core16 (2026-12-03): the look-at's body turn, the root hand-off, the airborne body, option 0x3FFF, the running turn [C, V where marked]
- **PCSX2 session 16** (08:06-08:22, LOCK t4core16, `re/session16.sh`; `re/trace16.py`: P1's game bones 0-26, local matrix
  and world place, per frame in Christie's stance -> `t4core/t16/ginga.json`): in her ginga 122 every tracked bone's local
  turn is the FK's within 0.1 degree (bones 3 / 4: the head's look-at; 14-21: the legs' IK) except **game bone 0**, a pure
  yaw swinging +-22 degrees with the sway while track 3 is 0. [V]
- **The look-at's body part** (0x18B5E8 from 0x18BB6C, in the pose after the FK, before the walls): per player p (+0x3C)
  gp-0x5000 the turn, -0x4FF8 its target, -0x4FF0 the side, -0x5008 a count. The target (0x17C): in game modes 4-6, 8, 9,
  0xE-0x10, 0x12-0x14, 0x18 (0x1BB808; practice 0x10), a move of +0x28 bit 29, b1's x row up (y >= gp-0x6F04 0.7071),
  health +0x6BC > 0 and (+0x30 = 0, or frame +0x94 >= +0x31 and >= +0x1C - 7): the opponent's game bone 3 (+0x220 of its
  0x90 records; Tekken Force 0x2A9878 = 9 with the opponent lying: its hips + 400) at my pelvis' height, eased 1/16 a frame;
  else 2000 mm ahead along +0x7E (0x32CB40), eased 1/2. `own` = atan2(-x, -z) of the pelvis' (b13) y row - +0x7E, 0 beyond
  90 degrees (gp-0x6EF8); the target's angle from the pelvis' place less +0x7E less `own` (side 1 > 0, 2, 4 < -160, 3 > 160
  degrees: going from 3 to 4 or back keeps the old turn), clamped so the turn is within the table 0x1D44EE0 + 8 p (+-30
  degrees); the turn eased toward it; skipped while 0x1A9130 (a frozen frame). Bone 0's local *= the turn about -Y
  (0x253678 / 0x253A18), the bones under it again, the legs bent back to the feet's places (0x186D78: b14 / b15 to b16's,
  b18 / b19 to b20's) and the feet's turns kept (0x18DE08). Converter `Fighter::look_body`, `ik::turn_body`. [V: the
  dummy's 122 push-out spheres 162 -> 1.4 mm, session 15's hips Christie 41 -> 10, Steve 33 -> 0.8, Paul 10 -> 3 mm;
  Steve's frames' distance 42 -> 4.7 mm; breaks 31 -> 33] The row player poses both fighters over the stance's last 64
  frames before a row (the turn eases over frames; PCSX2's traces start from a stance held for long: Steve's first
  frames' spheres 3-5 mm with 64, 30 with none).
- **The root hand-off** 0x185168 (0x1852E0 after the sampler 0x184D30: every pose, blend and aim sample): unless the
  move's +0x28 bit 31 or |track 3's m11| < gp-0x7020 (0.7071), track 3 becomes the yaw (about -Y) of track 2 (0x1844D8)
  and the rest of its turn moves into tracks 4 and 5 (the spine's rebuild then differs). [C; juggles 5404 -> 5542]
- **The airborne body** 0x188408 (0x187808 with move +0x28 bit 27): the ground record +0 = the floor under the anchor
  (0x18AC68), the body is not dropped (+0xE04 / +0xE44 kept), then 0x188B4C: the limbs on the floor as on the ground. [V:
  Paul's juggles 1095 -> 1246 frames, hips 58 -> 20 mm]
- **Option 0x3FFF** (the walker 0x1A0658 at 0x1A07F4): an entry whose option word is 0x3FFF runs its effects and takes
  nothing: the walk goes on at the list's end entry (0x8000). [V: Christie's held moves 303 / 583 / 273 / 586 / 380 hit
  once as on the PS2; rows Christie 127 -> 138]
- **The running turn** +0x2BE / +0x2C0 (0x1A3A40's handlers, table 0x30AF40): classes 0, 1, 0xF, 0x12, 0x16, 0x20-0x2B
  and a throw's later 0x14 / 0x15 leave it running across a switch; the others end it (0x1A3D60 / 0x1A3D78 / ...) or set
  it (0xE, 0x13, a first 0x14 / 0x15). [V PCSX2 +0x2BE: Jin's 179 -> 180 keeps 5 frames of -3, 514 -> 515 / 516 its 34]
- The rows test takes a hit's damage as ours dealt it too (Christie's 550 deals 10 of its 7 in the dummy's counter window).
- New fighters (practice states 28-31, `re/mksel.py`: the practice select state 25, both picks by X, the select records
  rewritten before the stage select, the practice's stage): Kazuya 56 (28, Airport), Hwoarang 24 (29, Beach), Xiaoyu 28 (30,
  Airport), Marduk 68 (31, Airport); P1 the slot's second costume. `re/fixture16.py` adds them to the rows fixture.
- PCSX2 sessions 16b (08:29-08:57: the states, Kazuya and Marduk with `re/trace4.py` at 900 / 1000 mm) and 16c (08:58-09:17:
  Hwoarang; 09:19-09:21: Xiaoyu at 1000 mm stopped: another job's ffmpeg at 780 % CPU made every row miss frames).
  Rows as the PS2 plays them: **Kazuya 68 / 70** (60: a 10-hit string's later hits scaled 0.4-0.8 on the PS2; 61 / 62:
  juggle hits), **Hwoarang 140 / 143** (the PS2's move list is one entry per move entered again from the stance, as ours:
  the test's), **Marduk 62 / 85** (his tackle 801 takes the mount 814 on the PS2 by requirement 0x14 (hit, class 2 / 6,
  within 1408 mm) at 801@20; ours misses at the 1.35 m his push-out keeps and falls to 802: 9 mount rows; Sample Combos 2 /
  4 / 5's hits), **Xiaoyu** not traced (state 30 kept in `t4core/sstates`).

## Job t4core17 (2026-12-03): helper points, opponent effects, levels, the screen side, class 0x400's frame, body radii [C, V where marked]
- **Attack volume bones past the posed ones** (0x1B47B0: +0x18C + 0x90 g for g < 0x6F): game bone g = file bone g - 1 of the
  whole skeleton (helper / face bones too: Marduk's 801 ends on 0x6E, file 109 under the head; 320 on 0x28, 367 on 0x63);
  ours took the hips past game bone 21. [V: Marduk's tackle hits at 801@20 -> mount 814 as PCSX2]
- **Effects on the opponent** (0x1C15A8 handlers writing s2): 0x29-0x2B its +0x2D6 / +0x2D8 / +0x2DA [V Kazuya's 301 gives
  the attacker 62 frames: 384's hit record 251 -> 305], 0x3E-0x40 its +0x2DC (= / += / -=), 0x41-0x45 its +0x2DE (= += -= |=
  &=), 0x52 its +0x182, 0x56 its +0x25E, 0x6C / 0x6D its +0xCC, 0x77-0x7B its pushback (+0x314 / +0x2B8 / +0x2AE / +0x2E8 /
  +0x2B0 / +0x2B2), 0x86 its +0x7E / +0x0E, 0x90 its +0x19B; **0x69** (0x1A1D28): the opponent's pending entry = move p of my
  list (its +0xB8 = mine), class 0x40, +0x322 = +0x94 = 1, +0x178 = 2 [V: Marduk's mount punches -> the dummy's 862].
  Ported: 0x29-0x2B, 0x69 (handed over after the walks / the updates); the rest not met in a traced row.
- **Requirements**: 0x4B-0x4D +0x9C (the move's time), 0x4E-0x50 **+0xA2** (frames since the switch: 1 at a switch, one more
  each step whatever the speed, 0x1A2860), 0xB0 the opponent's +0x16A == p, 0xB1-0xB3 my +0xCC >= / <= / == p, 0x1E hit and
  not guarded (+0x154 & o+0x156), 0x1F o+0x256 (guarded), **0x60-0x65 +0x19E** (the screen side: 0 / 1, 0x62 / 0x63 with
  the back turned (+0x82 > 0x4000), 0x64 / 0x65 not) — FORMATS.md 10 had 0x60 / 0x61 as "human / CPU". Effect 0x54: +0x154 =
  p (the hit level; the move's +0x08 at a switch, 0x1A2B60). [V: Jin's 440 slows while 2 is held (0xB1 700, 0x806B -172) and
  hits at 0x607; Paul's 370 on the dummy getting up is guarded: 0x1E false, no 371]
- **The hit gate** 0x1A5C08: skip when already hit (0x1A4E50), when my +0x154 (| 1 with the defender's +0x17F = 2) & its
  +0xC8 & 7 is 0 (2 up, 4 down), the 0x10F-against-+0x171 0x13 rule (lows in a jump); a hit sets +0x174 / +0x258 mine,
  +0x173 / +0x254 its, and its +0x2AC = 4 when my +0x152 != 0 or its counter window (every switch clears +0x2AC, 0x1A2ADC).
- **+0x4C is not "lying"**: 0 for fighters (8 for some objects, 0x1B43B0); 0x1AED2C's 300 / 400 radii are for those.
- **Body radii by +0x42 = the character** (0x2B09B0 / 0x2B0A70, 24 entries): Kuma (11) head 400 hips 375, hurt 150 / 150 /
  350 / 500; Marduk (17) head 300 hips 375, hurt 150 / 150 / 400; the rest the common ones. [V: Marduk's session-17
  frames 3061 -> 3372, hips 47 -> 8 mm; rows 79 -> 83]
- **The screen side** +0x19E / +0x19F (0x216E30, called by the input 0x19F398 for every path): 1 when my +0xDA8 (pelvis
  b13's screen x, 0x182A80: the camera matrix times its world matrix, x / w) >= the opponent's; 0x19DBE0 reads the pad by
  table 0x30AF10 + 18 side (side 1 mirrors left / right). The camera 0x217C20 (state 0x1CCC040; +0x2C yaw, +0x3C the two
  points' x / z distance, +0x48 frames): the yaw target is the line between its two points (0x21E0B0, 0x21E2E0) + 0x8000
  when P1's +0x19F (after 60 frames; before them, or near walls by two dot products, or +0x168 0x16: the perpendicular
  nearest the last yaw); kept within 25 degrees x (1 + 2.6 (1 - d / 800)) under 800 mm of it (moved to the zone's edge),
  held under 300 mm or with +0x168 0x13. Ported in the row player with the hips as the points and the screen x along the
  yaw (no perspective). [V: Hwoarang's 270 passes under the juggled dummy, his d/b+4 is 413 (d/f) as PCSX2's; Marduk's
  780 leaves him on the right: b, b is his dash]
- **Class 0x400's start frame** (0x1A2F5C -> 0x1A0C68): my frame + 1 unless +0x178 = 3 (taken by a move's early end,
  0x1A2254; 2 by a walk 0x1A1CE8, 4 by the motion's end 0x1A2324) or the new move's active frames are over (+0x31 < my
  frame, or its length +0x1C < +0x30); then at most its length (+0x1C = the motion's frames, written by the loader).
  [V: Christie's handstand 333 ends into 140 at frame 1; her turns 3429 -> 3591 frames]
- **PCSX2 session 17** (10:09-, LOCK t4core17 taken stale from t4eng9; `re/session17.sh`, `re/session17_a.sh`): states 32-42
  by `re/mksel.py` (Law 32, Lei 33, King 34, Yoshimitsu 35, Nina 36, Julia 37, Kuma 38, Bryan 39, Heihachi 40, Lee 41, id 19
  42; on the practice's own stages, roots beyond x -20 m: the Mall for Julia / Kuma, another for the rest; `re/stageid.py` found
  no stage number in the select records' area or the globals, so the rows test takes them flat without walls), trace15 of
  the rows left (Marduk 31 39 75 77 78 80 81, Christie 2 13 40 98 101 133 135, Steve 50 86 89, Hwoarang 60 104 ->
  `t17_*15.json`, test `session17_as_pcsx2`), Xiaoyu's rows (`t17_xiaoyu.json`). Turn mode 10 (re/trace17.py: P1 on port
  1, the dummy a human on port 0): P2's d/f+2 did not knock P1 down (538), its 1+3 throw (55 -> 69 / 68) left both standing.
- Move lists 18 and 23 are Kazuya's (same bytes), 19 is Heihachi's variant; 20-22 hold no COMMAND LIST.
- **PCSX2 session 17b** (10:43-11:12): Law (state 32), Kuma (38, at 1400 mm: at 1000 the placement fails, his radii keep
  them 1.5 m apart) and Lei (33; 116 of 118 rows without missed frames) by `re/trace4.py` -> `t17_law.json`,
  `t17_kuma.json`, `t17_lei.json`; rows Law 94 / 96, Kuma 72 / 72, Lei 79 / 116. Turn mode 10 again: Paul's Phoenix
  Smasher as the dummy (re/trace17.py) hit P1 into 528, not down.
## Job t4core18 (2026-12-03): the practice stage, the facings practice keeps, turn mode 10 [C, V where marked]
- **The stage number** is the word at **0x35A45C** (also 0x39CFD4, 0x1CCC430 and the 0x54-byte records from 0x2C1E94): the
  save states' RAM (`.p2s` zips, zstd: `ttt_re/venv` python's zipfile reads them; `t4core/ee/<state>.bin`,
  `t4core/t18/groups.py`) holds 3 (Jungle) / 5 (Beach) / 0 (Airport) / 8 (Underground) for the known states and **1** for
  states 32-36 / 39-42 (Law, Lei, King, Yoshimitsu, Nina, Bryan, Heihachi, Lee, list 19), **2** for 37 / 38 (Julia, Kuma).
  stageid.py missed it (its areas held none). The rows test takes stage 1 / 2's floors and walls (`practice_arena(1 / 2)`).
  [V: Law 94 -> 95]
- **The facings practice keeps**: a row starts from the save state's +0x0E of both (trace4 moves only P2's root along the
  roots' line); a stance whose motion drifts the facing (Lei's 119, Xiaoyu's 124, King's state 34, Lee's 41) leaves them off
  the roots' line and not opposite: Lei 10239 / 44027 (the roots' line 12216), Xiaoyu 40428 / 7568. The traces' +0x80 of
  both differ by exactly that on every row (Lei -1019 on 118 rows, Xiaoyu 91), and a grid search of both facings against
  PCSX2's +0x20C and +0x80 at Lei's row 2 frame 104 (our stance's hips) gives 10240 / 44032. The fixture carries them per
  fighter (`"facing"`, `re/fixture16.py NAME=TRACE:SLOT:F1:F2`). [V: Lei's rows start at PCSX2's hips distance (1622 ->
  1733.8 for 1733.6 mm; the "60-110 mm nearer" was this), rows Lei 79 -> 97]
- **Port 1 has no pad in PCSX2**: 0x221A58 (the pad read, the cheat's 0x221AA8..) skips a port whose scePadRead 0x2943B0
  fails, so 0xFFF14 drives nothing (session 17's turn-mode-10 runs). trace17.py now makes P1 the practice dummy (+0x19D = 1,
  +0x3E = 1) and P2 the human on port 0 until P1 lies 1.5 m off, then swaps back; a standing human with the pad untouched
  guards (session 17's 528 was a guard).
- **Turn mode 10** (0x1B0374, class 0x12) [V]: session 18 (`t18_down.json`, state 23, Paul both): P2's Phoenix Smasher
  354 -> P1 356 (lying, 5.2 m), 52; then 1 + d -> **56 with +0x182 = 10**, u -> 445 and d + 4 -> 473 (both mode 12 / 2). 56's
  facing per frame is moves.rs' rule exactly (`re/mode10chk.py`: 35 of 35 frames, 0 units off): toward +0xE0 / +0xE4 from
  the hips of the frame before, x +0x94 / 40 (56's length), clamped 0x5B0.
- **The switch finds the opponent again** (0x1A2E88 -> 0x1A5660, after the turn round of option bit 15 / +0x331 at 0x1A2CE8
  and the +0x199 turn back, before the track-2 yaw 0x1A3238 and the facing classes 0x1A3308): +0x7C / +0x80 / +0x88 / +0x8A
  from the body those turned, so class 0x180's facing +0x8A is behind a body turned round. [V: Hwoarang's 350 -> 351 / 352
  -> 353 (option 0x8193) face as PCSX2 (32760 units off before); Xiaoyu's 525 -> 526 (bit 30 end) moves toward the dummy:
  rows Hwoarang 141 -> 142, Xiaoyu 116 -> 121]
- **+0x9A, the motion's frame** (0x1A42C8: 1 at a switch to another motion (+0x25F), else the new frame; then +0xB0 by the
  speed like +0xAC / +0xB4, 0x1A281C): turn mode 9 (0x1B02C0) goes k = min(+0x9A, 8) / 8 of the way (10 degrees at most for
  a human, 5 else: 0x1B3060), modes 2-6's 3 / 14 and 4's 2 / 3 degrees switch at +0x9A 8 (0x1B00A8). [V: Christie's 122 ->
  335 at frame 74 turns 1 / 8 (-457 units as PCSX2; ours took 74: the "1363 units"), rows Christie 141 -> 142, session 17's
  hips 28 -> 20 mm]
- **The camera's target yaw** (0x2180A4..0x2182CC): the line between its two points, the perpendicular nearest the last yaw
  (+0x8000 when over 90 degrees off) while the camera's frames +0x48 < 60, or either fighter's +0x168 is 0x16, or the view
  (+0x10 - +0x00 of 0x1CCC040) is within a cosine of the two points' directions (0x218060..0x21808C: the walls' case); else
  + 0x8000 with P1's +0x19F; the dead zone is 0 while +0x48 < 60, else 25 x (1 + k (1 - d / 800)) degrees; held under 300 mm
  and with +0x168 0x13. The row player has only the dead zone: on PCSX2's own hips it keeps Christie 98 on the left where
  PCSX2 turns to the right at 433@12 (770 mm apart; perspective with the camera 2.5-4 m back changes nothing): rows'
  side +0x19E as PCSX2's on Steve / Hwoarang all, Christie 2439 / 2642 (98, 135), Marduk 1866 / 1945 (77, 78) of session 17's
  frames. **PCSX2 session 18c** (`re/trace18.py`: trace15's record + the camera 0x1CCC040 place / look-at / +0x2C / +0x48
  and the players' points 0x2CB280 +0x10 / +0x20 / +0x3C; `t18_{lei,xiaoyu,king,christie,marduk}18.json`, the rows left):
  +0x48 counts from the practice's restart (62 at a row's first frame, capped 120: the 60-frame rule is over before the
  row's inputs); the players' points are the root in the stance (Lei's 119, King's 120, Xiaoyu's 124, Marduk's 125) and the
  hips of the frame before in most moves, neither on many frames (Christie's ginga 122, her 1005 / 1015; `t18/campoints.py`)
  - their writer is not found yet (0x21FD88 / 0x218DA0 store the camera's own record); the side +0x19E follows the lateral
  order along the camera's actual view (place -> look-at, 4 m) a frame late: on Christie 98 the camera, held 45 degrees
  behind the line (the dead zone at 557 mm), puts P1 right of P2 at 39 and +0x19E turns at 40 (`t18/persp.py`-style check
  on PCSX2's own camera). So the row player needs the camera's points and its place / look-at easing (0x217C20's rest, the
  engine's T4 fight camera on t4-arenas has the place law) before the side can match; the dead zone alone keeps P1 left.
- **Yoshimitsu** (state 35, 1.2 m: rows 89 / 112): his flea 390 lands its 0x217 hit on ours (P2 into 2037, then 390 -> 391 by
  requirement 0x1E), not on PCSX2's (6 rows); self-damage moves (Harakiri 1699-1704, levels 0x607 / 0x706) and Soul Siphon's
  2172 drains count on the PS2 HUD, not in ours (only P2's damage is listed). **King** (state 34: 139 / 147): his chain throws'
  last part (902 -> 904, 886 -> 892, 1158 -> 1171 / 1175) deal their damage on the PS2, not in ours (the partner leaves the
  pair by effect 0x69's class 0: +0x14C 0; 904's distance 2396 vs PCSX2's 1198), Straight Arrow 356 hits ours at 760 mm.
- **PCSX2 sessions 18 / 18b-e** (11:26-13:16 in five sessions under 30 min, LOCK t4core18; `re/session18.sh`,
  `re/session18_{a..e}.sh`): turn mode 10 (`t18_down.json`), the cast's COMMAND LIST rows by `re/trace4.py` on their
  practice states (`re/mksel.py`): King 34 and Yoshimitsu 35 at 1.2 m (at 1 m their push-out keeps 1.27-1.28 m and the
  placement never settles), Nina 36, Julia 37, Bryan 39, Heihachi 40, Lee 41, list 19 42 at 1 m; the rows that missed frames
  (a busy Mac: load 9) traced again; the camera records (`re/trace18.py`) of the rows left. Fixture facings from the
  states' +0x0E (`re/fixture16.py NAME=TRACE:SLOT:F1:F2`). Rows as the PS2 plays them: King 139 / 147, Yoshimitsu 89 / 112,
  Julia 91 / 91, Nina 127 / 129, Heihachi 64 / 67 (10-hit strings' scaling), Bryan 88 / 89, Lee 89 / 92, list 19 61 / 67
  (Heihachi's 10-hit strings, Headbutt Carnival 926's 0x607 hit, Heaven's Wrath 907's throw damage). Lists 18 / 23 are
  Kazuya's, 20-22 hold no COMMAND LIST: every PAL fighter with rows is in the test.
## Job t4core19 (2026-12-03): the fight camera and the screen side [C, V where marked]
- **The players' points** 0x2CB280 + 0x10 + 16 +0x3C are written by **0x21DE88** (driver 0x217268, each frame before the
  camera 0x217C20): game bone 0's place (0x21DE68: +0xF08 -> +0x18C + 0x70, the pose of the frame before); in the stance
  (0x1A03E8 alias 1) the root +0x00 / +0x08 at the floor's height (+0x30, 0x21E0C8) + 0x31A3C8[+0x40] (0x31A418 when +0x42
  = 0x12); characters 8 / 16 / 17 (Christie, Steve, Marduk) take the anchor +0x14 / +0x1C instead (8 keeps bone 0's height
  in the stance, 16 / 17 the table's). The earlier "writer not found" was a mis-decoded `sq` (0x21E0BC lq / 0x21E0C4 sq).
  [V: `re/points19.py` on t18_*18.json: every frame of the five traces is one of these]
- **The camera step** (0x217C20 path 0x218518; 0x2182E0 snaps at a restart, mode 2): points raised to the floor + 970
  (0x21E980); yaw +0x2C as t4core18 (0x21E2E0 = 0x10000 - atan2(dz, dx)); look-at target = A + (B - A) dA / (dA + dB), d
  the points' 3D distances from the camera's place (0x21EAB0); f21 = 4000 (0x21EC50: the points pushed 500 mm out and
  projected; the span past 4 m not ported); the eye = target + f21 (cos p sin yaw, sin p, cos p cos yaw), p = the pitch +0x28
  eased 0.05 toward atan2(floor under the eye (0x218F10, else +0x44) + 1000 - y, f21), at most 0xAAA down; the rise +0x38
  (1.5 mm a unit past 0x11C7 off the line, +15 / -5 a frame, under 195; -5 while +0x14C) on the eye's y, put back at f21
  (0x218B8C); both eased by w (0x21E320, the eye at the eased distance): w = 0.06 or the most of either fighter's camera
  mode +0x168 in 0x31A1F0 (0x15 / 0x16 / 0x10 0.09, 0xE 0.18, 0xF 0.12; x 1.6 both 0x15), stepped +0.003 / -0.002 a frame
  (+0x24). **+0x168 = effect 0xBD p** (0x1C1E98, table 0x30CA30; kept at 1 through a throw), cleared at a switch (0x1A2A48);
  0x16 takes the nearest perpendicular, 0x13 holds the yaw. [V: `re/cam19.py` from PCSX2's camera at a row's first frame:
  the look-at within 1 mm, the yaw exact on 9 of 12 rows (Marduk 77 / 78: a throw's camera event)]
- **The side** +0x19E = P1's b13 screen x >= the opponent's with the camera of the frame before (perspective: place ->
  look-at); the camera then steps with this side (no extra frame late). [V: Christie 98 356 / 357, 135, Xiaoyu 47 / 52,
  King 25 / 76, Lei 10 / 13 / 43 / 45 all frames]
- **Camera events** (0x2CB280 +0xC8 / +0x1A8 / +0x288, set by 0x21F1D8 from effects 0x1C1D84 / 0x1C1DB4): the yaw from the
  event camera's place against the line (0x217D2C..0x217F70); not ported (Marduk 77 / 78 at 780).
- Rows: Christie 144 / 146, Xiaoyu 122 / 127, Lei 98 / 116, King 140 / 147; Hwoarang 141 / 143 (74: the Torpedo Kick's
  crossing flips the side two frames early in the second repeat; row 39 the same move keeps it with +0x168 0x10's 0.09:
  its camera trace is the next check). Xiaoyu 47 / 49 / 52 / 54: the side matches PCSX2 on every frame; 187 lasts 23 frames
  in ours, 15 on the PS2 (its end at frame 15 into 155 with d/b held), the cause is in 187's end, not the camera.
## Job t4core20 (2026-12-03): +0x7C's integers, the heel's rise, the stance's look-at [C, V where marked]
- **+0x7C** (0x1A5660 at 0x1A574C): sub.s of the hips' x / z, then cvt.w.s of each difference, atan2 (not each coordinate cut
  first). [V: PCSX2's own hips give its +0x7C on 4756 of 5514 frames of session 17's Christie (1590 the old way), likewise
  on every fixture; row 98's 331 (class 0x13, 0x1A3D88: +0x8A = +0x7C) turns 289 units a frame as the PS2 (287 before, 84
  units off by 433, 0.1 mm of sphere overlap at 434@15 pushed both, the dummy's 738 drifted 77 mm): Christie session 17
  hips 22.2 -> 14.6 mm; `t4core/t20_cmp.py` compares two HIPS logs row by row]
- **The foot's target** (0x1873B8): after the toe's push (0x1875B4) the heel's point rises by the same dd before its own
  test (and the toe's point), so a foot whose toe and heel are both under the floor rises once, not twice; the heel's floor
  is held (0x4C) only when the toe's was (0x50(sp): within 10 mm and its floor more than 10 mm off), not whenever near.
  Constants: -0.3 / 0.4 / 0.4 / 100 / 10 (gp-0x6FEC..0x5734); the spring's decay is skipped on a frozen frame (t1 =
  0x1A9130). [V: feet test 1.9 / 35.8 -> 0.3 / 1.4 mm, Steve's knee sphere at row 74 frame 3 within 2 mm (10 before)]
- **The stance's body turn** [open]: in session 15's row 74 (and session 17's Steve rows) every non-foot sphere of both
  fighters sits 60-80 units (0.35-0.45 degrees) turned about bone 0 against PCSX2 (`t20` fit: residuals under 1 mm), the
  push-out depth 1.6 vs PCSX2's 5.3 mm at frame 3. The look-at (0x18B5E8 .. 0x18C5xx -> 0x18B260) eases both a yaw and a
  pitch (f21: atan2 of the target's height, 0 on sides 3 / 4, clamped gp-0x6EC4 / -0x6EC0), keeps the pelvis' own yaw /
  pitch deltas (gp-0x4FE8 / -0x4FD8, set at 0x18B7E0 / 0x18B814) and eases by 2 x the weight when that delta runs against
  the step and is larger (0x18C338 / 0x18C454); stores the result in gp-0x5028 / -0x5020; ours has the yaw only. A guess at
  the delta rule alone (ease 2x) made every test worse: port the function whole. This is what leaves session 15's Steve
  at 1.44 mm (bound 1.0) and the walks' +0x7C median at 3 (bound 2) failing since a37940c.

## Job t4core21 (2026-12-03): the look-at whole [C, V where marked]
- **The look-at 0x18B5E8** [V PCSX2 session 21, test `looks_as_pcsx2`]: the head's point is game bone 3 moved along b2's x
  by b4's local x and helper 100's local z, on b2 as the frame before left it (0x182A28 refreshes the records only after);
  while the head looks (+0x28 bit 29, within 17 frames of +0x1C) the target is the opponent's b3 turned 10 degrees up
  about that point (15 for +0x40 = 5, 7, 16: gp-0x5010), which the body's turn (1/16, +-30 degrees) and the neck (b3) /
  head (b4) yaw and pitch ease to (+-40 degrees, -32.5..15, 1/8 or 2/8 against b2's own step, the pitch held within 5
  degrees, slerped in by the weight / 6, 0x18B260 / 0x18B320); b2's own yaw subtracts +0x7E's integer unconverted.
  Checked against PCSX2's globals per frame: the body's turn within 0.3 units (65536 a turn) median, the neck / head 4.4.
- **+0x20 = +0x7E + track 2's yaw** (0x1834E8) and +0x80 = its whole units - +0x7C (0x1A568C) [V per frame in Xiaoyu's
  187]; not in the row player yet (it costs rows whose +0x7C is off: Xiaoyu 526's spin).
- The tests' older fixtures lack the look state (the practice restart does not clear it): a few rows' places sit
  0.005-0.08 rad of body turn off; with the traced state they play as PCSX2.

## Job t4core23 (2026-12-03): the wall reaction's pushback to the attacker, the walls' place in the push-out, the dropped root height, chain throws, Yoshimitsu's sword [C, V where marked]
- **Effects 0x75 / 0x77-0x7B** (0x1C268C..0x1C2758; table 0x30CA50 index c - 1): 0x75 my +0x2B2 = +0x7C + p - 0x8000;
  0x77 the opponent's pushback = block 3 record p of my list (+0x314 too); 0x78 its +0x2B2 = my wall angle +0x290 + p;
  0x79 its +0x2B2 = my +0x7C + p - 0x8000; 0x7A it takes my +0x314 record afresh (if any); 0x7B it takes my pushback as it
  runs (+0x2B8 / +0x2AE / +0x2E8 / +0x2B0). Only 0x79 0x8000 + 0x7A 0 are used: every fighter's shared wall list 405
  (0x6F 4, 0x9D 0 = +0x16A == 0, then 0x8079 0x8000, 0x807A 0, 0x8073 0, 0x802F 1; option 0x2400, frames 1-2 of the wall
  reactions). Every pushback start writes +0x314 (0x1A1608, 0x1A3E88.., 0x1B1B9C, 0x1C264C), floats do not. Ported
  (0x79 / 0x7A, handed over after the wall walk too). [V session 17 row 98: Christie's 598 at the wall pushes P1 200 /
  200 / 100 / 30 / 20 mm from frame 149 as PCSX2]
- **The push-out sees the body where the walls held it** [V]: PCSX2's spheres +0x4B4 at 598@2 (row 98 frame 148) are
  246 mm off ours, exactly the walls' correction (+0x650) of that pose; ours now moves the posed bones with the root and
  hips (0x1B8F00 itself writes only root and hips: where the spheres take it is not read). Christie's row 136 (rows
  fixture, Underground) per frame as PCSX2 through frame 44 (+0x20C exact), was 54 mm off from frame 22.
- **The root's height dropped at a switch out of a move of +0x28 bit 27** (0x1A3198: y = 0) stays in the blend's pelvis
  offset (mode 1): the hips ease down from the old height [V Christie's 1014 -> 1015: hips 1112 / 1052 / 980 / 908 as
  PCSX2's 1111.7 / 1051.8 / 979.9 / 908.1 (juggles fixture row 134), 263 / 486 / 697 before].
- **Chain throws** [V rows]: a class 0x1800 end entry (King's 902 -> 904, 888 -> 892, 1158 -> 1169 / 1173) is due at the
  motion's end like a pending one: the thrower's step gives the partner its move by 0x1ED6 first, so the partner's
  +0x14C stays < 0 (0x1A41D4: classes 0x1400 / 0x1800 / 0x1C00 and 0x2400 on keep it; 0, 0x400, 0x800, 0xC00, 0x1000,
  0x2000 clear it, 0x1A2F58..0x1A316C) and 0x1A4880 adds the thrower's kind 1 (0x22 p, 0: +0x152 = the throw move's first
  hit record's damage). King 140 -> 144 of 147.
- **0x1A1AE0** (+0x288): a fighter hit this frame (+0x254) whose list walked by 0x1A0888 finds an entry that 0x1B51F8
  passes gets +0x288 = the attacker's +0x152 / 2 + 25 (reversals); not ported (no traced row).
- **Attack points past 0x6F** (0x1B45B8 / 0x1B47B0): 0x70 / 0x71 = +0x610 / +0x620, written only for +0x40 = 4
  (Yoshimitsu): (100, 0, 720) / (100, 0, 400) (tables 0x30C0B0 / 0x30C0C0) through game bone 12's matrix: the sword's
  tip and middle. Other codes >= 0x6F leave the pointer on the last point read (bone 0 first). [V rows: Yoshimitsu 91 ->
  103 of 112: the flea rows, Harakiri, Suicide, Cyclone Lift, 10 Hit Combo 6]
- **Requirements 0x6B-0x6D** read the early end's walk (0x1A1ED8: from +0x10 - 5 with a button new, or within [+0x10,
  +0x11], playing forward): 0x1A20E0 sets gp-0x6AA4 = 1 and gp-0x6AA0 = the end entry around the end move's walk at
  frame 1 (0x1B4EC8), nothing else does. 0x6B: in that walk; 0x6C: not; 0x6D p: true outside it, else my frame +0x94 within
  [+0x10 - p, +0x11] and +0x14A > 0 (0x1B7294). [V Steve 50: the stance's f+1 -> 345 entry has 0x6D 2, a press at 347's
  frame 27 ends nothing early and the stance at 1 sees no new press: 122 for 20 frames as PCSX2; Steve 97 / 97]
- PCSX2 (sessions 23a-, LOCK t4core23): re/session22.py's retrace of the remaining fighters; re/session23.py then traces
  the Sample Combos' juggles with the look state (re/trace23.py), session 15's Jin 67 / 69 (re/trace21.py) and
  Hwoarang 74 with the camera (re/trace18.py).

## Job t4fx1 (2026-12-03): attachments (hair, tails), cloth, hit effects [C, V where marked]
- **Attachments** (file bones from the model's first attachment record on, slot < 1000; Lei 110-114): after each pose
  0x182B08 -> 0x2440A8 (the CHO bodies' matrices) -> **0x18E1E0** (each attachment in file order, state 0x60 bytes at
  obj+0x1C8, node 0x90 bytes: L +0, W +0x40, parent +0x80). Parameters 0x244738 from section n + 11 (20-byte records
  `i16 slot, i16 drop, i8 inertia, i8 pull, i16 length, i16 y hi, y lo, z hi, z lo (deg), i8 up, down, wind, u8
  flags`; no record: 0x244680's 40 / 80 / 30 / 100 / wind 30): +0x20 drop / 2, +0x24 1 - 1 / (inertia + 1), +0x28
  1 / (101 - pull), +0x2C length; flag 1 an ellipse limit, 0x20 / 0x40 box limits on y / z, 0x80 stretch, 8 no floor.
  A frame: lever = W_prev's point 1000 mm along x; target = lever + (lever - last lever) * +0x24, y - +0x20, pulled
  +0x28 toward the rest pose's lever; the bone aimed at it (0x18DE68: ry = atan2(-z, |xy|), rz = atan2(y, x) in the
  rest frame M0 x parent, limits, L = R(0, ry, rz) M0) ; the tip under the floor (0x186C68 +0x4C) put on it; then the
  CHO lists' bodies (type 0 ellipsoid, 3 its y >= 0 half, 1 a vertical cylinder kept inside; unit space, swept
  pivot-tip triangle, bounce -0.6 with friction 0.4) move the tip, the bone re-aimed at it. Wind (fighter +0x660 =
  0x1B2390's sources x +0x670) mixes in by the record's percent: not ported. Reset (gp-0x50A8) at a round's start.
  Ported: `kumite_game::t4swing`; data `physics` in the pack's move list json (ok_tekken4_converter `fighters::physics`).
  [V PCSX2 session t4fx1 18:46: `t4fx_re/tchain.py` traced P1 of practice state 33 (Lei, second costume) 700 frames
  (jab, kick, jumps, sidesteps, dashes; nodes' W, levers, floor): stepped from PCSX2's own bodies, every wind-free
  attachment lands within 0.04 mm (100 mm along it) of the PS2's; slot 5 (wind 10 %) 0.3-1.9 mm off: the wind.]
- **Cloth** (CLT, section n + 9, 14 costumes: Lei, Xiaoyu, Eddy, Jin, Bryan...): params section n + 12 (0x40-byte
  records, 0x245A80 defaults), runtime obj+0x1BC; step **0x18FD30** (3764 instructions) from 0x193800 (after the pose:
  its pinned particles copied from bones by the list at +0x14 `{i16 node, i16 particle, i32 offset}`), 0x2456C0 /
  0x244E88 the setup. NOT ported: the converter skins the cloth to the pelvis and the thigh on its x side (t4conv's
  guess), which splits it down the back when the legs part: Lei's "torn" jacket. PCSX2 (review/t4fx1/ps/hit_kick_016)
  shows Lei's blue jacket closed over the chest, its tail to mid-thigh; ours shows the chest bare and no tail at all
  although 02.glb holds the cloth (its last primitive, 130 vertices, y -224..253 around the hips, opaque): why it does
  not show is not found yet.
- **Hit effects**: 0x1A46D0 (the hit) -> 0x23CAF8(kind, hit point {i32 x, y, z, i16 dir x, y, z}): kinds 0 + 1 a hit,
  + 2 (0x23C978 the attacker's) at damage >= 21, 5 + 6 guarded, 7 + 8 with +0x2F. Descriptors 0x322A80 (67 x 0x40:
  +0 particle type, +4 RGBA, +8 picture slot (0x1CDD720 + 16 n), +0xA, +0xB flags, +0xC..+0x10 size, +0x16 / +0x18 /
  +0x1A frames, +0x1C count, +0x20.. spread / speed). Spawn 0x23C3F0 (one object a particle, pool 0x1CDA3A0, from
  0x233FA0); types' functions table 0x322488 (0 0x237C28, 1 0x237E58, 2 0x238088, 3 0x2383C0, 4 0x2386C8, 5
  0x239420, 6 0x239690, 7 0x238D28): first call (+0x1C = 0) sets it up (random cone directions, 0x1D48A8 rand), later
  ones move it and draw (0x23B038). NOT ported yet.
- **Class 0x400 taken by a move's early end** (+0x178 = 3, 0x1A2254) sets no +0x198 (0x1A3880): track 0 stays where it
  was as with class 0 (root = +0x14 at frame 1), no re-root on the hips at the pose. +0x178 is 3 only when the early walk
  found an entry; 4 at the motion's end (0x1A2324), 2 by a wall walk / effect 0x69. [V Christie 48's 593 -> 140: root =
  593@30's anchor as PCSX2, 120 mm off before; sessions 15 / 17 Christie hips 53 -> 0.9 / 11 -> 0.65 mm]
- **+0x1C** is the motion's frames (the loader's, not the file's byte): the look-at's "within 17 / 7 frames of +0x1C" with
  it [V Christie's 582 / 383 look ahead until frame len - 17 as PCSX2 (body turn and neck pitch 0.0); Steve's neck / head
  1.36 -> 0.43 units median]. Turn mode 8 (0x1B023C) still reads the file's byte (with the loader's, Steve's guard row 45
  picks 437 for 128: open, needs a guard reaction traced per frame).
- Open: Christie's class 0x100 facing at 122 -> 420 (row 13 of `t4_turns21_christie.json`) is 52098 on PCSX2, ours 52105 =
  the angle of the traced hips (52104.1): 7 units, the 0.6 mm hips drift of rows 120 / 13 that holds looks_as_pcsx2's
  Christie hips median at 0.56 mm (bound 0.5) now that the dummy's 253 frames of row 13 play as PCSX2.
- **Requirements** [V rows]: 0xE8 is 0xE9's gate (0x1B7300: the opponent in its counter window or +0xC8 & 0x400; Lee's
  264 / 262 take their 5-damage record); 0x41-0x46 the opponent's frame +0x94 against its move's +0x30 / +0x31 (to the
  first / last active frame under p, at least p, exactly p; 16-bit), 0x47 not past its last active frame by more than p
  or a move without active frames (0x1B6268); 0x26 its +0xC8 & 0x407 == 2, 0x55 its +0xC8 & 4, 0x78 my character not p
  (Lei 104 -> 107, Yoshimitsu 105 -> 109). Still false in the row player: 0xC4-0xCB / 0xCE / 0xD0 (round state), 0x57,
  0x40, 0x5E, 0xEA, 0x69 / 0x6A (the opponent's move), 0x6E, 0x81, 0xDE.
- **The rows' tail**: re/trace4.py records 90 frames after a demonstration and the fixture's hits come from all of them;
  the row player now plays them too (moves compared over the demonstration only, as fixture16.py's): list 19's Heaven's
  Wrath (907's damage at its frame 90), Lei 108, Nina 128.
- The 7 units of Christie's 122 -> 420 facing: the angle 0x1A5660 cuts the x / z differences to integers, and PCSX2's
  hips put the z difference at 291.99 (291) where ours are 292.00 (292): a float-order difference of 0.01 mm, not a rule.
- Lei 94 (10 Hit Combo 1): the dummy's +0x80 at 580's hit is -9837 on PCSX2, ours -10064, so its side +0x88 is 1 (879)
  where PCSX2's is the front (920); then our 583 / 591 land on a launched dummy (80 % / 40 %): the dummy's stance turn.
- Resume (job t4core24): re/session22.py (retrace of King .. list 19, Lei's 2 / Xiaoyu's 4 rows) and re/session23.py
  (juggles with the look state, session 15's Jin 67 / 69, Hwoarang 74 with the camera) run in the background (LOCK
  t4core23; the chain waits for session22.py to end, then 20 min); then `sh re/fixture23.sh` and the converter tests.

## Job t4core24 (2026-12-03): the PS2's FPU in the pose, the reaction's side in the walk, the early end's turned walk, dashes, 0x21, 0x1B4488 [C, V where marked]
- **The pose's root matrix** (0x183840): its place = the root + (((pelvis x cos y + t0 x cos f) + pelvis z' sin y) + t0 z'
  sin f) (z: ((pelvis x sin y + t0 x sin f) - pelvis z' cos y) - t0 z' cos f), z' = -z (the game's), the angles
  -(s16) turn x 2 pi / 65536, newlib's sinf / cosf (0x298770 / 0x2985C8: __kernel_sinf / cosf 0x29AB30 / 0x29A088,
  __ieee754_rem_pio2f 0x299B70), every operation rounded toward zero (PCSX2's EE FPU: plain round-to-nearest misses
  by 1-3 ulps; PCSX2 2.8.2 is not the Ps2Float adder model either). +0x14 = the root + (t0 x cos f + t0 z' sin f).
  `fight::ps2`. [V: PCSX2's hips to the ulp at row 13's 122@52-59 (x), Christie's 122 -> 420 facing 52098 (the z
  difference 291.99 cut to 291), looks_as_pcsx2 Christie hips 0.56 -> 0.40 mm, session 15 Christie 0.11 -> 0.05 mm,
  session 17 Christie 0.82 -> 0.20 mm]
- **The reaction's side** [V Lei 94]: 0x1A6508 (the walk) runs 0x1A5660 from the hips after the push-out, then the
  reaction 0x1A2368 (+0x254 set): the side +0x88 is that one, not the update's (Lei 94's dummy: -10051 at the update,
  side 1 / 879; -9840 at the walk, the front / 920 as PCSX2). The updates (0x1B0E78) run P1's, then P2's: P2's 0x1A5660
  sees P1's hips as P1's update left them. The rows place the dummy at its traced root (the integer line was 1 mm off).
- **The early end's walk** (0x1A1F88..0x1A2118) [V Lei 12-14, Xiaoyu 68]: +0x7E less the move's +0x12, +0x20 less it in
  radians (2 x s16 x pi / 65535, wrapped), then the end entry's option bit 15 turns both round (+0x7E + 0x7FFF, +0x20 +
  pi), 0x1A5660, the end move's list at frame 1, +0x7E / +0x20 back, 0x1A5660 again: Play Dead's 0x33 / 0x34 (684 /
  686 or 688 / 690) see the turned body.
- **Dashes** (0x19E124 / 0x19E264) [V Lei 110]: f (b) new now, neutral the frame before, then one count from 19 down
  through the further neutral frames and the earlier f (b)'s frames past its last: zero fails, so a long hold before the
  neutral is no dash.
- **Requirement 0x21** (0x1B5FB8) [V King 96]: the opponent's +0x324 & 0x3C00 != 0x1800. 0xB0 (0x1B7084), 0x40, 0x5E,
  0x69 / 0x6A, 0xEA: handlers known (table 0x30C130), not ported.
- **0x1B4488** (attack points 3, 4, 8, 12, 16, 20 by limbs 4, 5, 2, 3, 0, 1's +0x50: x / z less its whole mm when its y >
  0, else plus): ported, no row changed.
- **P1's move variables** at the row's start (+0x2D6 counts up from practice's start: Lei 23's 0x8A 35): the rows
  fixture carries them (`re/fixture16.py` "var").
- Open: King 25 (356 hits the standing dummy at 764 mm in ours; PCSX2 pushes 20 mm and whiffs), Christie 135 (459 -> 460,
  class 0x400 re-root: PCSX2's root moves 10 mm, ours 0; needs the hips traced), Yoshimitsu 14 / 105 (440's volume end
  0x73 = bone 0 by the code, yet PCSX2 hits at 1274 mm: another hit path), 96 (Soul Siphon's HUD 2 / 4 per tick from
  0x8023 / 0x8024 1 / 3 / 4: not 0x1A4880), the camera events (0x21F1D8: a state machine of event cameras, 0x2192B8 /
  0x219B18; no row needs them).
- **Every switch clears the pending entry** (0x1A4288 `sw zero, 0x334`), the motion's end's too [V Bryan 2: 401's entry
  waiting for frame 21 fired again inside 402]. Requirements 0x77 (p 7 also +0x40 0x12; p 0x13 also 8), 0x79 / 0x7A (the
  opponent's +0x40 == / != p) by their handlers 0x1B65FC.. [C].
- **Retraces done** (re/session22.py: every rows fighter with its look state and P1's move variables; re/session23.py:
  the juggles of Paul / Christie / Jin with the look state, session 15's Jin 67 / 69, Hwoarang 74 with the camera; Steve
  90 missed a frame, a later pass retraces it). `re/fixture23.sh` folded them in (0b218df). The drivers now wait while
  `ps2/QUEUE` lists another job (session22.py `queued()`).
- Rows now: Steve 97/97, Paul 80/80, Christie 145/146 (135), Jin 78/78, Kazuya 70/70, Marduk 85/85, Hwoarang 142/143 (74),
  Xiaoyu 127/127, Law 96/96, Kuma 72/72, Lei 117/117, King 146/147 (25), Yoshimitsu 110/113 (14, 96, 105), Julia 91/91,
  Nina 128/129 (57), Heihachi 67/67, Bryan 89/89, Lee 90/92 (82, 83), list 19 65/67 (49, 60); guard 92/96.
- Still failing (bounds kept): session 15 Jin's juggles (1260 / 1262 frames, hips 26.8 mm vs 20: P1's facing at 180 ->
  418 (class 0x100) is 62 units off PCSX2's 46593, the dummy's fall then drifts 16 -> 33 mm; row 69's 440@6 hips 72 mm
  with the root exact), juggles of all four (5608 / 6213 vs 5766: Paul 69, Christie 134-136).
- Hwoarang 74's camera trace (t23/h74.json): t19/cam2.py's model is 800 mm off on its stage (the far rules / walls of
  0x217C20 not ported), so its side flip is not checked yet.
- List 19 49: 171 -> 549 needs 0x79 with the dummy's +0x40 in {0, 2, 9, 0xB-0xE}: practice's dummy is not list 19
  itself? re/peek40.py reads both +0x40 / +0x42 (queued in session24).
- Marduk's throw camera: effect -> 0x21F1D8 type 8 (event camera id +0xEF0, 0x2192B8 / 0x219B18): a scripted camera,
  presentation only (no row depends on it); not ported.
- **Resume**: re/session23.py (pid 45330, its chain 69111) retraces Steve 90; then the chain 17815 runs re/session24.py
  (Nina 57 / King 25 / Yoshimitsu 14 hit volumes by trace6.py, list 19's +0x40, King 25 and Christie 135 places by
  trace21.py) into t4core/t24/. Then: `sh re/fixture23.sh` again for Steve 90, and the open rows above with those traces.

## Job t4core25 (2026-12-04): the re-root backward, the airborne shortcut's turn round, +0x25F across switches [C, V where marked]
- **The pose's re-root** (0x183514, +0x198) samples the move at +0xA8 less +0xCC / 4096 less 1: forward two frames
  back, played backward (classes 0xC00 / 0x1000, +0xCC = -4096) the frame after [V Jin 67's 179 -> 180@9 (class 0x1040):
  hips 6.8 -> 0.2 mm, then 418's class 0x100 facing 62 -> 2 units; session 15 Jin juggles 26.8 -> 4.0 mm].
- **The side shortcut 0x1B1C30** (counter hits outside the counter-hit record): standing k 0 (sides 0 / 2), 4 (1), 3
  (3); airborne (+0xC8 & 0x200) k 2 (sides 0 / 3) or 5 (1 / 2), and **turned round (+0x331 = 1) while +0x15A is 0**; +0x328
  = shortcut k [V Paul 69: the dummy launched by 386 faces 48088 as PCSX2, its 38 takes 437 by 0x33; session 15 Paul
  juggles 17 -> 0.15 mm].
- **+0x25F** (a new motion) is cleared only by the frame step (0x1A2878: the path without a due entry) and set at a
  switch (0x1A2CB0) by +0x178 = 1 (a reaction taken, 0x1A65F4) / 3 (early end) or another motion; back-to-back switches
  keep it, so +0x9A (= 1 with it, else +0x94) restarts each time [V Christie's 335 -> 335 re-entries: turn mode 9 eases
  an eighth a frame as PCSX2 (1557 units off before); session 15 Christie juggles 8.1 -> 1.2 mm, juggles 5638 -> 5860].
  +0x178: 2 a walk's entry (0x1A1EC4), 2 a wall entry (0x1A1D64), 3 an early end, 4 the motion's end, 1 a reaction.
- turns_against skips a record PCSX2 ran two frames into (both fighters +2 frames, the next record the same): Jin 67's
  135 of the retrace, Steve's sidewalk_d 65, Christie's 103 / 120, Christie 135 / 136 of session 15's juggles.
- **Rules complete** by the tests' bounds: all 29 converter tests pass (rows, session 15 / 17, juggles of all four 5860 /
  6213, looks, walks, throws, breaks, guard). Open rows (the rows test passes with them): Christie 135 (459 -> 460 class
  0x400 re-root), Hwoarang 74 (camera far rules), King 25, Yoshimitsu 14 / 96 / 105, Nina 57, Lee 82 / 83, list 19 49 / 60;
  juggles Christie 135 (687 vs 694 at 114) and 136 (P1's 464 -> 408 re-root 20 mm off at frame 218 by the wall, then the
  dummy's 1015 against the wall: 743 for 1 at 234).
- Resume: re/session23.py (Steve 90's retrace, pid 45330) and the chain 17815 (re/session24.py: hit volumes of King 25 /
  Yoshimitsu 14 / Nina 57, list 19's +0x40, King 25 / Christie 135 places) still run; when they end: `sh
  re/fixture23.sh` and the open rows above with t4core/t24's traces.
## Job t4core26 (2026-12-04): the HUD's one entry a frame, list 19's character, +0x181 [C, V where marked]
- **The practice HUD's total** (+0x2AFF94, the rows fixture's hits) steps once a frame: a hit and a throw damage of one
  frame are one entry [V Lee 83: 273 deals 8 (80 %, the dummy's 1007 has 0x400) while the dummy's 1007 takes its own 4
  (0x8023) in the same frame: PCSX2 shows 12; Lee 91 / 92].
- **List 19 plays as character 0xE** (+0x40 / +0x42 of both fighters in practice state 42, read from the save state's
  eeMemory.bin; no PCSX2 run needed) [V list 19 49: 171 -> 549 by 0x79; 66 / 67].
- **+0x181** (0x1A29DC: 0 at every switch; 0x1A3174: 1 for class 0x2000; 0x1AF564: 2 when homing moves): the pose
  (0x183840 `bnez +0x181`) skips the root matrix's track 0 and pelvis x / z (1: their y too, 2 adds the pelvis y) and
  leaves +0x14 = the root [V session 15 Christie 133: the launched dummy's hips == root in x / z on PCSX2 (11, 15, 5);
  Lee 82: 9 -> 13@7 class 0x800 re-roots from +0x14 = the root, 371 hits; session 15 Christie juggles hips 90 % 166 ->
  35 mm]. Not on core yet: branch `core-rooted-wip` (juggles of all four 5860 -> 5730: Christie 133 frame 168, the
  retrace's P1 pushed one frame longer at 404@36; P1's 404 pose is 30-100 mm off PCSX2's (it skips frames by its speed:
  the pose's sample at +0xA8 not ported), which decides that push-out).
- Session 15 Jin juggles' 1262 -> 1260: row 67's record 135 only (P1 413@29 -> 31 -> 31, the dummy 1@10 -> 12 -> 12,
  the trace's missed 0: a read across the frame's step).
- Open rows: Christie 135, Hwoarang 74, King 25, Yoshimitsu 14 / 96 / 105 (96: 2172 / 2173's drain, HUD +2 / +4 every
  3 frames from 2172@22: not the throw damage 0x1A4880), Nina 57, list 19 60 (after 907's throw), and the juggles'
  Christie 135 / 136. PCSX2 drivers: session23.py (Steve 90) and the chain into session24.py still wait behind the VF4
  jobs in ps2/QUEUE (session24's list 19 peek dropped: the save state answered it).
## Job t4core27 (2026-12-04): the pose at the float frame, +0x181 on core, the update's state by +0x17F [C, V where marked]
- **The pose samples the motion at +0xA8 - 1, a float** (0x1833D0 -> 0x1847D0 tracks 0 / 1 / 6, 0x1852E0 -> 0x184D30 the
  turns; +0xA8 = +0xA4 = +0xAC / 4096 at most the motion's length, 0x1A2960 / 0x1A43BC): in a fight (the task list
  0x2E0928's current node +0x8C / +0xCC; the save states, taken outside it, show +0x4 = 0x2E0930) under 1e-5 past
  sample k it is sample k, else k and k + 1 mixed: the places by their share, each track's quaternion slerped
  (0x253828: the shorter way, under 1e-5 radians apart the first's). The re-root's sample (+0xA8 - +0xCC / 4096 - 1)
  too. Only moves of speed +0xCC other than 0x1000 differ (Christie's 404 / 459 at 0x1333: P1's hips 30-109 mm off
  before) [V session 15 Christie 133 P1 404 hips 0-12 mm; Christie juggles hips 1.2 / 35 -> 0.34 / 21 mm, Jin's 4.0 / 40
  -> 0.28 / 9.4 mm, Steve's turns 13.9 / 63 -> 1.2 / 44 mm]. +0x20's track 2 yaw from the same sample was tried: Marduk
  84 / 85 rows, left as it was.
- **+0x181 on core** (job t4core26's branch merged with the above): juggles of all four 5860 -> 5890, Lee 92 / 92,
  King 147 / 147 (row 25).
- **+0x17F** (0 at every switch 0x1A2A0C, 1 by a class 0x1400 entry 0x1A30F8, effect 0x47 = p): while set the update
  (0x1B0AD4) takes the state +0xC8 from the held direction +0x6CC: back 0x4072, down-back 0x5029 / 0x4832 (the
  opponent's +0x170 1 / else), down or down-forward 0x5822, else the move's +0x04 as a signed half (bit 8 without a pad
  clears 0x18); +0x17F = 3: 0x1052 (the opponent's +0x170 2 / 3) or 0x2821. The lying dummy's 1015 (effect 0x47 1 at
  frame 16) keeps 0x7402 over its timed 0x53 0x6A84 at frame 40, so a hit takes the counter record (0xE9: +0x261 or
  +0xC8 & 0x400) and its reaction 9 [V Christie rows 146 / 146 (135), juggles of all four 6061 / 6213 frames, 19 / 20
  rows; session 17's Christie 5514 / 5514 frames; session 15's Christie juggles 2738]. Without +0x17F the moves of
  +0x28 bit 3 take 0x1052 / 0x3029 by the held direction (0x1B0B8C): not ported (the dummy's STAND GUARD).
- **List 19 as character 0xE** in the engine: the pack exports characters 0-17 only (slots 0-68), so no engine fighter
  plays list 19; one that does must take character 0xE (+0x40 / +0x42), not slot / 4.
- Open rows: Hwoarang 74 and list 19 60 (the screen side: PCSX2 mirrors the pad after 907's throw, P1 on the right, so
  the demonstration's f is b: 167 -> 173 (b b), ours 169; the camera's far rules / the throw's event camera 0x21F1D8 not
  ported), Yoshimitsu 14 / 105 (440's hit at 1274 mm: another hit path), 96 (Soul Siphon's drain), Nina 57; the
  juggles' Christie 135 frame 260 (the wall entry 1014 a frame late: the head's contact one frame after PCSX2's; session
  9's places not traced). session23.py (Steve 90) runs since 03:26 (LOCK), then the chain into session24.py; when they
  end: `sh re/fixture23.sh`.

## Job t4core28 (2026-12-04): the mist, helper chains, the walk's throw damage, the camera's view rule [C, V where marked]
- **The mist** (a move whose first volume end is 0x73: Yoshimitsu's Poison Breath 440): 0x1C1318 tests the particles'
  segments (0x1CE1E38 + 0x188 x player: count, 16 x {start, end}) instead of the volumes. 0x2429C4 spawns one at the move's
  first active frame +0x30 (0x241160): start = tip = game bone 90's (100, 0, 0), speed its (148, 0, 0) less that, for
  +0x31 - +0x30 frames; each particle frame (0x2340E8: lists cleared 0x240EB0, update 0x240FD0) lists the live one's
  segment, keeps it live while the move is one of 0x73 at or past +0x30 (0x240F90), moves the tip for 22 frames and the
  start from that length on, gone at length + 21. Run before the hit test [V Yoshimitsu 14 / 105: the dummy's 2082 at
  975 mm on PCSX2's frame].
- **Attack points past the posed bones** take their whole helper chain (parent matrix x rest turn and place, recursively)
  [V Nina 57: 378's ends 0x54, the dummy's 788 at 929.2 mm as traced].
- **+0x26C** (the throw damage's kind) is cleared by each walk (0x1A6508, which keeps it in +0x26D); 0x19A2F0 is the
  fighter's reset, not a frame step. A walk's class 0x2400 entries (effects 0x22-0x24) deal next frame. Requirement 0x9D:
  my +0x16A == p (0x1B6FDC) [V Soul Siphon 96: the dummy's 2173 ticks 2 x 5, 4 x 3 = PCSX2's HUD, a frame before it as
  every hit].
- **The camera's view rule** (0x218060..0x21808C, cosf(gp-0x75AC = 15 degrees)): the view (place -> look-at, level) within
  15 degrees of the points' line either way takes the nearest perpendicular, as the engine's t4eng17-camrule [V Hwoarang 74:
  the yaw within 10 units of t23/h74.json through 470 / 471's turn, the side R on the same frames].
- Rows: all fighters' rows as PCSX2 except list 19 60 (907's throw: the PS2 reads the pad mirrored after it; its camera
  trace queued: `re/session25.py` -> t4core/t25s/l19_60.json, chained after session24.py); juggles Christie 135 (the wall
  entry a frame late; session24's c135 trace pending). King 133 deals 27 of PCSX2's 31 (row as PCSX2).

## Job t4core29 (2026-12-04): King 133's damage, the walls' pair move, Eddy and Miharu [C, V where marked]
- **King 133 (Giant Swing) deals 31 on the PS2, 27 in ours: not a scaling.** The last throw 1069 puts the dummy in 1070,
  whose entries (frames 1-14) go to 1071 on wall contact (requirements 0x70 4 / 0x6F 4, 2, 8); 1071 deals its own 31
  (time effect 0x8001: 0x23 31), 1070 its 27 at frame 22 (0x23 27). PCSX2's dummy takes 1071 at its frame 4 [V
  t22/r_king.json row 133 frame 862]; ours never touches a wall: from the chain's second throw on (1052 / 1053) ours
  puts the partner's root on its anchor (class 0x1C00 -> 0x1A14E8: root = +0x14 when +0x4C is 0 or 6, +0xE00 for 1-5,
  7) 1-8 m from the thrower's, while PCSX2's two roots stay equal through 1053 / 1055 / 1059 / 1068, and the pair moves
  1.27 m along x in 1067 (frames 71-84, 122-124, 163-164: the walls). Next: `re/session26.py` (re/trace29.py: both
  fighters' +0x14, +0xE00, +0x4C, +0x324, +0x650, +0x14C, +0x188, +0x193) -> t4core/t29/k133.json.
- **0x1B8F00** (after the poses): a pair, a throw (either +0x14C != 0) with both +0x188 set, or either's +0x193, both
  move root and hips by the longer of the two walls' corrections +0x650 (x, z); else each by its own. +0x188 = 1 at
  each switch (0x1A2A2C), effect 0x4D p; +0x193 = 0 at each switch (0x1A2A9C), effect 0x4E p (table 0x30CA50). Ported
  and tried (t4core/t29/pair_wall.patch): no row or damage changes, but with the partner's root as above it carries
  King 2.8 m off PCSX2's root in 1054: held until the partner's root is fixed. A third fighter (0x25CB18) not read.
- **0x1A1AE0** (+0x288) needs an entry with a requirement code in 0xEB-0xF8 (0x1B51B0 / 0x1B51F8); 1067 -> 1069 is a
  plain one, so it is not this.
- **Rows audit**: every list's rows with a demonstration are in the rows fixture except **Eddy (slot 34) and Miharu
  (31)**: their lists are their own (blocks 1, 5, 7, 8, 15 differ from Christie's / Xiaoyu's; same rows and demos).
  Lists of one bytes: Panda = Kuma, Violet = Lee, Combot (72) = Kazuya, costumes s + 1. `re/session27.py` (after
  session26): practice states 43 / 44 by `re/mksel.py` (P1SLOT), then `re/trace22.py` of every row -> t4core/t22/r_eddy /
  r_miharu.json; then fixture16.py `eddy=t22/r_eddy:34 miharu=t22/r_miharu:31` and their checks in the rows test.
- Still open: list 19 60 (`re/session25.py`), Christie 135 juggles (session24's c135); both queued behind other jobs.

## Job t4core30 (2026-12-04): chain throws' roots, the partner's given move, parries read [C, V where marked]
- **Into class 0x1C00** (0x1A3994): a partner already (+0x14C < 0) of a throw still going (the opponent's +0x14C != 0)
  keeps its root unless the new move has +0x28 bit 6 or the old one (+0xC0) bit 8; else 0x1A14E8 (+0x14 for +0x4C 0 / 6,
  +0xE00 for 1-5, 7) and +0x2BC = 0. [V King 133: both roots equal through 1052-1068 as PCSX2's, were 1-8 m apart]
- **A throw's given move** (0x1A6B50): 0x1A19B8 makes the hit record's +0x34 the partner's waiting entry (+0x334, class
  0x1ED6, due at frame 1, +0x94 = 1) before the partner's step 0x1A2740, so the step takes it instead of the old move's
  end entry (King 133's dummy: 1068's end entry 1070 by class 0 had cleared +0x14C, and 0x1ED6 then turned it round).
  [V King 133: 1069's roots as PCSX2's from frame 1 (-26186, 1534 -> -26090, 1609)]
- **0x1B8F00 ported** (t29/pair_wall.patch): the 1067 pair move along x matches PCSX2's (71-84, 122, 163). King 133's
  31 still open: PCSX2's dummy takes 1071 at 1070's frame 4 by wall contact (0x70 4 / 0x6F 4, 2, 8), ours has no contact
  there (roots equal to PCSX2's to frame 3); session26's trace29 (+0x650, contact) decides it. Rows: no change.
- **Parries / reversals** (ported, `moves::Att`; checked only by `steves_296_parries_a_punch`, not PCSX2's): 0x1A63B8 after the hit tests (0x1A6F80, 0x1B1068) and before the reactions
  and damage (0x1A6E60 -> 0x1A5F68), both fighters (P1 first on odd gp-0x6B54), not with a third fighter (0x25CB18):
  0x1A1AE0 clears +0x288; a fighter hit this frame (+0x254) walks its current move's list at its frame (0x1A0888: the
  window, the command 0x19DEA0, only entries with a requirement code 0xEB-0x7FFF (0x1B51B0), all requirements 0x1A4620,
  effects 0x1A05E0; a class 0x2400 entry is passed over); the first makes the waiting entry (+0x328 / +0x334 / +0x322
  = its frame +0x12 / +0x324 by 0x1A0D00) and cancels the hit: +0x254, +0x256, +0x257, +0x2AC, +0x173 and the
  attacker's +0x258 / +0x174 cleared (0x1A4DD8). Without a code 0xF9-0x7FFF in it (a reversal) +0x288 = the attacker's
  +0x152 / 2 + 25, which the switch (0x1A2AB8) makes my +0x152 instead of the hit record's.
  Codes (0x1B5300, table 0x30C130; s me, o the attacker; "facing" = s+0x82 < 0x2AAA and o+0x82 < 0x2AAA, "behind" =
  s+0x82 < 0x2AAA and o+0x82 >= 0x5556): 0xEB s+0x254 and facing; 0xEC / 0xED / 0xEE o+0x189 == 0, facing, o+0x154
  0x412 (high) / 0x217 (mid) / 0x10F (low) and 0x1B4ED8(o's move +0x2C bytes, p); 0xEF high or mid; 0xF0 o's move
  number (+0xC0 +0x14) == p and facing; 0xF1 facing and o's move number in my list at header +0x13C from index p (0x1B5138,
  up to 0); 0xF2 s+0x254 and behind; 0xF3-0xF8 as 0xEC-0xF1 with behind (0xF3-0xF6 also o+0x189 == 0). 0xF9-0x106 as
  0xEB-0xF8 (parries: no +0x288). 0x1B4ED8 (table 0x30C0D0, p 0-0x14; p 0 true): any of the move's 4 limb bytes +0x2C
  in p's set (`moves::limbs`: p 8 8, 0x37-0x45; p 0xC 0xC, 0x46-0x54; ...; others b == p). +0x189 is effect 0x4F's.
  Lists: every fighter's 0xF1 entries in moves ~150 / ~165 (lists from index 307 / 561 / 597), Steve 296 / Bryan 624-625
  0xEF, Marduk 522 0xFA (high parry), 362 0xFF, Heihachi 473 0xF8. Rows: PCSX2 practice cannot make the dummy attack
  (no pad on port 1, t4fx9 notes); a driver needs the dummy's action recording or a cheat giving port 1 the pad.
- PCSX2 drivers dry-run checked: session26 (trace29 args, state 34 / slot 12), session27 (mksel 8 / 34 -> 43, 7 / 31 ->
  44 from state 25; trace22 'all': 146 / 127 demonstrated rows as its counts), all compile. session24 done 04:53
  (t24/c135, k25, k25_hit, y14_hit, n57_hit, no missed frames); 25 -> 26 -> 27 wait on the LOCK / QUEUE.

## Job t4core31 (2026-12-04): the stun and recovery, parries and reversals on PCSX2 [C, V where marked]
- **P2 on port 2 in PCSX2**: the pad accessor 0x221E88 (the only reader, 0x197928, of both ports' buttons) patched to
  read 0xFFF00 + 0x14 port (cheat lines 20221E8C 3C020010, 20221E94 2442FEF0, `re/session31.py`); P2 made human
  (+0x19D = 0) keeps +0x3E = 1 and plays the pad at 0xFFF14. A human P2's pad is mirrored on the right as P1's [V: d/f+1
  from 0xC000 / 0xC080 enters each fighter's d/f + 1].
- **Stun +0x2C2 / recovery +0x2C4** [C, V]: 0x1A0DC0 at the switch of classes 0x18-0x1F (0x1A3F20..0x1A40FC; 0x19 then
  clears the stun) and 0x2000 (0x1A3174): stun = min(stun / 2 + the hit's damage +0x286, 0x42) (0 when the old move has
  +0x28 bit 2), recovery = the new move's frame count byte; a throw partner's class 0x1C00 (0x1A4234 -> 0x1A0E20):
  recovery = the thrower's taken move's +0x1F + my move's frames, or its frames, at most 300, the stun within 0x22..0x42.
  The update (0x1B0A18) counts the recovery down (0 on a hit +0x257), then the stun while the recovery is under 31.
  Requirement 0x51 = both 0, 0x52 = not. [V: Paul's reversal throw: the thrown 34 holds 3 frames before 39 as PCSX2's;
  Jin's / Paul's throws all 1238 / 1194 frames, Christie's turns 3930 / 3934, session 15 Christie / Paul all frames]
- **Parries / reversals** [V PCSX2 session 31, trace `t4_parries.json`, `re/trace31.py`]: P1 plays Steve 80, Law 79, Jin
  55, Paul 55, Bryan 73, Xiaoyu 110 / 112, Nina 83; P2 attacks high (1), mid (d/f+1) or low (d+4) at delays 0-36:
  174 of 178 traces frame-exact in both fighters' moves (28 parried or reversed); reversal damage = the attacker's / 2 +
  25 (Paul 27 / 30). Both jabbing at once on odd and even frames: both hit as ours. Open: Xiaoyu's 4 at a window's edge
  (the hit a frame from 765 -> 766 / 525 -> 526); a parry against a parry-capable attacker on the same frame not traced.

## Job t4core32 (2026-12-04): parries of every fighter, the opponent's +0x2C6, King's wall heading [C, V where marked]
- **PCSX2 session 32** (`re/session32.py`, `re/trace32.py`: trace31 plus attacks d+1 / d+2 / d+3, row p = P1 taps d/f at
  frame 20, and with T32_SPHERES / T32_TURN / T32_HEAD both fighters' spheres, turn state or walls' heading;
  `re/parry_fixture.py` -> `t4_parries.json`): Lei 24 / 61 / 50, King 67, Heihachi 50, Marduk 16 / 47 / 48 against
  high / mid / low; every fighter's low parry (the 16 entries of moves ~150-203: 0xF1 lists from 307 / 561 / 597 and
  0xEE) against d+4 and the low its lists hold (d+3; Marduk d+1, Miharu d+2); Xiaoyu 110 / 112 again (rows S / T).
  550 of 555 traces as PCSX2 (73 parried or reversed). Violet = Lee and Combot = Kazuya (the same list bytes).
- **Records between frames** [V]: a record read while the game was between frames shows gp-0x6B54 two on, the next
  none (`steps` in the fixture), with fields of either frame; such a record is compared at its record or its count.
- **The opponent's +0x2C6** [C, V Xiaoyu 112 T rows: P2's +0x182 13, +0x2BE 7, +0x2C0 44 at 271 frame 1]: effect 0x4A
  sets it (Xiaoyu's Rain Dance 525 / 526: 9 at time 1), the update counts it down (0x1B0860, after the turn). Turn modes
  2, 3, 5, 6 (0x1AFC9C) of an attack (+0x17D) before its motion's frame 9 (+0x9A) against it: +0x2BE = first active -
  frame (at least 1), +0x2C0 = (+0x7C [- 0x8000 for 5, 6] - +0x7E) / +0x2BE within 14 degrees (0x9F4), mode 13 (no
  handler: 0x1AF8D0 steps +0x2BE frames); mode 4 (0x1B0028) does not turn then. A jab against her stance tracks her:
  her 112 high:8 whiffs as on the PS2 (was hit).
- **No parry while attacking** [C over all 47 lists, 2658 entries]: no parry / reversal entry's window meets its move's
  active frames, so the order of the two parry walks after the hit tests cannot change a trade.
- **The walls' heading** (0x1B83BC) [C, V King 133]: my damage +0x152 = 0, or a throw's pair (+0x14C), or +0x170 = 10
  -> +0x2B4, else the body turn +0x20. Effect 0x5B (0x1C23C8): +0x2B4 = the body turn (+0x20 in whole units) + p;
  King's 1070 (0x8000 from frame 1): its 1070 frame 3 contacts point 4 (bits 4, as PCSX2's +0x284) and 1071 deals
  31 (was 27). King's rows 302 of 302 hits' damage.
- Open: Xiaoyu 112 mid:4 (526's side 21 units off the quadrant's edge: the push-out a frame early by a 5 mm arm sphere;
  PCSX2 itself gave 848, 848, 847 in three runs); Lei 50 against a jab (his airborne 1 drifts 2 mm a frame from the
  hit); Marduk's low parry at delay 18 (the pad met a doubled frame). List 19 60: PCSX2's screen side flips to the right
  at 907 frame 112 as the throw's camera turns (yaw 64980 -> 88644 -> 23107, `t4core/t25s/l19_60.json`), ours keeps the
  fight camera: the throws' event camera is not ported.
- **Eddy (34) and Miharu (31) in the rows test** [V PCSX2 session 32: practice states 43 / 44 by `re/mksel.py`, every
  COMMAND LIST row by `re/trace22.py`, `re/fixture16.py`]: Eddy 133 of 144 rows, Miharu 123 of 125 (2 rows each missed
  frames). What differs: Eddy's rows ending back in 122 where ours stays in 336 (28, 78, 98, 109, 115, 116, 132-136,
  with an extra late hit), Miharu's 23 (759 ends in 124, ours a hit) and 94 (277 -> 124 -> 1163, ours 1162).

## Job t4core33 (2026-12-04): deterministic traces, the throws' event cameras, the strong hit, Eddy and Miharu [C, V where marked]
- **Deterministic PCSX2 traces** (`re/trace33.py`, `re/session33.py`): the PINE loop of trace4 / trace31 wrote the pads when
  it saw a new frame, so a pad could land a frame late, and read each record while the game ran its frame (fields of
  two frames); the practice restart and the placement also started each run at another stance frame (Xiaoyu's 112
  mid:4 at frames 80 / 93 / 101: 847 / 848 / 848). Now a cheat makes the pad accessor 0x221E88 jump to a routine at
  0xEF000 (a page of its own: PINE writing to a page the recompiler holds as code killed PCSX2, SIGBUS in its PINE
  thread): pad = u16 0xF0000 + 0x8000 port + 2 k for k = gp-0x6B54 - u32 0xFFF80 below u32 0xFFF84, and for port 0 it
  stores the count at 0xFFF90 and waits until 0xFFF94 holds it, so each record is read while the game stands at its
  frame's start (the main loop reads the pads, 0x197900, before the fight frame counts, 0x19A6A4: record j holds the
  frames of pads 0..j-1). Runs start from placed save states (slots 45-50). Three runs of a trace are the same record
  for record, the rand() seed (0x3056E8 +0x58) too [V Xiaoyu 112 mid:4 x 3: 848; list 19 60, Marduk p:low:18, Lei 50
  high:4 x 2]. `re/parry_fixture.py` takes them as D rows in place of the PINE-timed rows of the same ROW:ATTACK:DELAY;
  `re/fixture33.py` makes rows fixture rows from them (T33_LOOK: the look-at globals and P1's variables at record 0).
- **The strong hit's frame term** (0x1A4A18, +0x2C): d x 12 / 10 + (the defender's +0x152 x 3 / 10) x 3 / 10 x its
  frame / (its move's first active frame +0x30, or the frame when past it): DIV1 at 0x1A4B64 (was x frame / 10) [V Lei
  50 against a jab in 222's start-up: 7 x 0.8 = 5 dealt (+0x286), his launch's pushback 27 a frame as PCSX2's +0x2E8].
- **Requirements 0x7B-0x7E** (0x1B6668..0x1B6688): my +0x42 == / != p, the opponent's +0x42 == / != p. +0x40 is the slot
  row's id (+8 of 0x30F080's 28-byte rows), +0x42 its +0 (Miharu 0x12 / 7, Eddy 0x13 / 8, Combot 0 / 0x12, list 19 0xE).
- **The throws' event cameras** (0x21F998 -> 0x21F6D0 -> 0x21F1D8) [C, V list 19 60, `t4core/t33/list19.json` with
  T33_CAM]: the entry's id by the thrower's own screen side (0x21F924: +0x19F of the thrower, was read as the
  opponent's); ids from 30 are scripted cameras (type 2, 0x2192B8 / 0x219398): the bank Europe's file 65 (RAM 0x5D2240,
  4 tracks: place, look-at, field of view, share), the base the partner's root and floor turned by 0x4000 - its facing
  (+0x40 / +0x50, again each frame of the throw), tracks 0 / 1 x 2.5 turned over by flags 0x100 / 0x200, field of view
  track 2 x 0.95 / 100, share 1 - track 3's x / 8000 (eased out over 60 once it ends; its frame +0x08 one a frame, mode 0
  at the motion's end). A share that jumps past 0.99 from under 0.01 (or back) sets the fight camera's restart (+0x3C,
  0x2178E0), a shot's cut too (0x21A2C8); while a scripted camera runs (the slots' modes OR to 2, 0x217D58) the fight
  camera is placed at once each frame. A slot whose share is past 0.99 (+0x18) gives the fight camera's yaw
  (0x217D2C..0x217F70): the points' line turned by where the shown camera stands against P1 seen from between the
  points, 25 degrees (0x11C7) on P1's side, 0x4000 - the angle between 65 and 90 degrees, on the right 0x8000 more (past
  90 degrees 0x6E39). P1's screen side (0x216E30) is from the shown camera (0x182A80: the picture's matrix). [V list 19
  60: slot mode 2 id 0x102 (258 = 0x120 - 30, entry 1 of code 199 by rand() 1227676395 from the traced seed) from 907
  frame 2, its share 1 at frame 20 with +0x3C, the fight camera's yaw line + 0x11C7 from frame 21, P1's +0x19F right
  from frame 97 as the scripted camera passes round; the row's moves as PCSX2's with its pick]. The rows fixture holds
  the entries PCSX2 picked (`picks`) where a row's throw has a choice. Left out: the scripted cameras' ease-in (+0x20,
  a thrower's count past 1) and the entries' floor tests (0x18A228, flags 0x10 / 0x20).
- Rows: all of every list as PCSX2 played them, Eddy and Miharu's included [V Eddy 98 / 109 and Miharu 23 / 94 traced
  again deterministically: ours plays them as PCSX2 from their stance frames; the PINE-timed rows' start frames were a
  frame off]. Parries: 571 of 571.
