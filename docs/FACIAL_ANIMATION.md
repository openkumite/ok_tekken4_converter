# Facial animation

Pack format 14 adds `faces` to each `t4/fighters/NN.json`. `common` is the
move list's decompressed block 21 (offset at +0x184, relative to +0x1A0).
`own` is section 2 of the character's motion-bank container. Each bank has
38 track types and motion clips sampled at 60 Hz. The 26 destination bones
are distinct from the 23 body-motion tracks; a body-only GLB cannot animate
speech, blinking, or facial reactions.

PAL SCES-50878 evidence:

- `0x183B88` resets game bones 85..110 to bind, selects common/own by bit
  0x4000 in fighter +0xEB8, samples frame +0xEB4, blends by +0xEBA, then
  applies the 38 tracks using mapping table `0x2DB250` (file index = game - 1).
- `0x1856B8` samples the typed bank. Rotation types 5..8 use the same
  axis/angle decode as body and hand tracks. Types 1..4 scale axes by
  raw/100; type 20 replaces local translation with raw/5 millimetres.
- Command `0xB7` (`0x1C1D18`) selects common motion 0, frame param >> 8,
  blend param & 255. Command `0xB8` (`0x1C1D38`) selects the supplied
  motion (0x4000 = own), frame 0, blend 2.
- `0x1B1138` advances nonzero motions, returns to common frame 1 at end,
  and blinks with common frame 2. `0x1B12C0`, called on move entry, selects
  common frame 3 for move flags +0x28 bit 0x20, frame 4 for class bit 4
  unless flag 0x20000000, otherwise frame 1.
- Hwoarang's entrance move 1029 starts face motion 0x4001; wins 1036 and
  1039 start 0x4003 and 0x4006. Move 1046 selects timed common expressions.

`examples/refresh_faces.rs DISC PACK/assets` refreshes just the facial banks
in an existing owned pack. Full conversion exports them automatically.
