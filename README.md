# ok_tekken4_converter

Converts your own Tekken 4 disc (PlayStation 2, Europe SCES-50878 or USA SLUS-20328) into a pack of its fighters,
arenas, motions, pictures and sounds for OpenKumite (an open-source 3D fighting game engine, a separate project), and
`t4conv`, a research tool that converts every asset of the disc into modern formats with a local HTML5/three.js
gallery to browse them. Tekken 4 in OpenKumite is a beta.

> **Unofficial.** ok_tekken4_converter is not affiliated with, endorsed or sponsored by Bandai Namco
> Entertainment. Tekken is a trademark of Bandai Namco Entertainment Inc. This repository contains no game data:
> you need your own legally obtained disc, which the converter reads on your computer. Do not ask for, or share,
> disc images or converted files.

## OpenKumite's pack (`t4_convert`)

This crate is also `ok_tekken4_converter`, the Tekken 4 converter OpenKumite embeds (as it embeds
ok_tekken_tag_converter): its Game data screen converts a Tekken 4 disc (Europe SCES-50878 or USA SLUS-20328) on the
desktop, Android and in the browser, and Tekken Tag's OPTIONS, GAME OPTIONS, TEKKEN 4 ARENAS adds its 12 versus
arenas. The same from the command line:

    cargo build --release --bin t4_convert
    ./target/release/t4_convert pack "Tekken 4.iso" pack/ [--skip=music]
    ./target/release/t4_convert list "Tekken 4.iso"

The pack (format 40, `src/pack.rs`): `manifest.json` (`pack` "t4", `format`, `source`, `stages`, `fighters`, `force`, `skipped`) and
`assets/`: each arena as t4conv's gallery draws it (`t4/stage_NN.glb`, placed for Tekken Tag, scene extras `t4`,
`walls`, `camera_walls`, `fighter_light`, and Tekken 4's own collision for the fight: `t4_floor`, the UNDNEW floor's
polygons, `t4_walls`, the MHO walls standing at the fighters' height as segments with normals, `t4_breaks`, the breakable objects:
each POS record's script, place and quads, the nodes that start hidden, the debris models (their nodes' places and turns), the
stage's debris kinds and the arena's placing; the nodes the scripts show and hide carry `ps2_brk`:
`src/breaks.rs`), its people and their light (`crowd_light`; `stages/stage_2NN_pK.glb`, `stage_2NN_motions_K.glb`, the
entry's `people`), Tekken 4's wall reactions (`t4/walls.glb`: the common bank's wall hit, splat and slide motions
as clips `t4wall_M` on Paul's skeleton, which OpenKumite turns onto Tekken Tag's fighters), ambient sounds, music (optional: `--skip=music`), stage select pictures, and the fighters for Tekken 4 as OpenKumite's main
game (`t4/fighters/NN.glb`: the model with a clip per motion its moves play; `NN.json`: the move list's tables, the
motions' lengths and root tracks, the COMMAND LIST rows with their demonstrations: `src/fighters.rs`). The pack's own code
reads the disc through `archive.rs`. The converter catches errors in the research modules and reports a failed conversion.

### Tekken Force

Format 40 exports all four stages in their own coordinates, the five soldier models, door sounds,
stage cards, music cues and breakable objects. The dojo floor lights stay flat. Only objects marked
by the game turn to face the camera. European discs also supply the fog table and ending scene
(`t4/force/ending.json`). The US ending and fog table are still unverified.

Reconvert your own disc in **Game data** to update an older pack. For converter development, set
`T4_DISC` to the path of a European disc image and run `cargo test --release --lib force::tests`.
The tests check the stage scripts, doors, light orientation, soldiers and ending.

`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (t4conv's modules skipped) and `cargo test` pass.

## Usage

    cargo build --release
    ./target/release/t4conv info    "Tekken 4 (USA).iso"
    ./target/release/t4conv convert "Tekken 4 (USA).iso" -o out [--only video,audio,raw] [--no-webm] [--rate 22050] [-j 4]
    ./target/release/t4conv serve out --port 8080      # open http://127.0.0.1:8080

Stages open from the game's round-start camera, solved from PCSX2 GS dumps in world coordinates (AIRPORT:
3451/3477 matched vertices within 3 px, median 0.02 px; ARENA from a smaller match). Other stages start from
their arena table: the last POS section lists the fight areas as 208-byte records with both fighters' start
placements (P1 at +48, P2 at +144). The camera stands perpendicular to the P1->P2 axis, 4.0 m from their
midpoint, 1.0 m above the floor, looking level; on AIRPORT this reproduces the measured camera.
In the Stages tab, enable **Fly mode** for a free camera: drag to look, W/A/S/D to move, Q/E down/up,
Shift to go faster, mouse wheel to change speed.

The **Select screen** tab replays the character select screen (scene 6) from the game code: exact projection,
object transforms and draw order, the intro timeline, cursor rings, portrait crossfades, name-bar swings, tile flash,
random roulette, second costumes, timer and exit fade, with the cursor/confirm sound effects, each fighter's confirm
voice and the SELECT 1P music. 1P: W/A/S/D, F select, G 2nd costume, R cancel. 2P: arrows, Enter, Right Shift,
Backspace. Mouse: left click 1P, right click 2P.

The **Main menu** tab replays the MODE SELECT screen (scene 2) from the game's own 2DL layout files: frame intro, row
delays, cursor pulse, picture slides (vertical and the ARCADE / TIME ATTACK side slide), help texts, the first-boot
SET GAME DIFFICULTY prompt, the 2-controller rule for VS BATTLE, the Theater save flag and the idle timeout, with the
game's move and confirm sounds (the game plays no music here). Fighting modes continue into the Select screen tab.

Headless tests (Playwright + three.js, numeric checks only, no screenshots):

    cd tests && pnpm install
    pnpm test                                                         # fly mode + every exported GLB
    node model-check.mjs ../out [--filter 0418] [--json report.json]   # subset / JSON report

Requires `ffmpeg` on PATH (with libx264 and libvpx) for video only. The gallery
loads three.js from cdn.jsdelivr.net. Re-running `convert` skips outputs that
already exist, so an interrupted run can be resumed. Partial runs (`--only ...`) merge into the existing
`manifest.json` instead of dropping the other categories.

## Status

| Phase | Assets | State |
|---|---|---|
| 1 | DATA.BIN index, FMV video, ADPCM audio, raw dump, gallery | done |
| 2 | Textures, containers, models, skeletons, motions (curves exact, glTF mapping experimental), audio clips | done |
| 3 | Stages (done), all GS textures incl. effect sprites (done), VFX particle definitions (not decoded) | partial |

## Format notes (reverse-engineered)

**Disc layout.** The disc holds `SYSTEM.CNF`, the boot ELF `SLUS_203.28`,
`IRX/IOPRP243.IMG` and a single 2.69 GB archive `TEKKEN/DATA.BIN` (starting at ISO sector 401).

**DATA.BIN index.** It lives in the ELF, not in the archive: 1122 records of 16
bytes at file offset `0x194380`. `src/index.rs` finds it by scanning for a run of
records whose id field counts 0, 1, 2, and so on.

| Offset | Type | Meaning |
|---|---|---|
| 0x0 | u32 | start sector (2048 bytes), relative to DATA.BIN |
| 0x4 | u32 | size in bytes (0 = empty slot, 0xFFFFFFFF = sentinel) |
| 0x8 | u32 | per-entry key (hash or checksum, not yet identified) |
| 0xC | u16, u16 | slot id, then the same id again (0xFFFF = unused) |

663 unique entries cover the archive exactly, with no gaps or overlaps.

**Video.** 27 entries (2.1 GB) are raw MPEG-2 elementary streams, 640x448
(`00 00 01 B3`). ffmpeg converts them to H.264 MP4 and VP9 WebM, plus a JPG poster frame.
Entry 54 contains a damaged GOP that makes ffmpeg abort. When an encode fails or comes out more
than 10% shorter than the stream's picture count, the converter decode-tests each GOP, drops the
ones that fail (one half-second GOP for entry 54), and re-encodes. The gallery card shows this as a note.
FMV soundtracks are not muxed into these streams; matching them to audio entries is open work.

**Audio.** 128 entries are headerless Sony PS-ADPCM (54 sound banks end with frames padded with ASCII '0'; trailing
fill frames are trimmed before detection and decoding) (16-byte frames with every
flag byte set to 2). They are decoded to 16-bit WAV and Ogg Vorbis. The real sample
rates are set in game code and are not known yet: the converter assumes 22050 Hz for mono and
44100 Hz for stereo. Override with `--rate`. Files are also split into clips (`out/audio/<id>/NNNN.ogg`, 1433 in total): banks that use
SPU end flags (1, 3, 7) are split exactly at them (entry 3: 204 SFX); streams without end flags are split at runs
of 64+ silent frames. Entries 277 to 279 have no end flags and weak stereo correlation at every interleave tested,
so they stay mono; their channel layout is still uncertain.

**Textures.** 1981 TIM2 pictures (menus, HUD text, portraits, 640x448 screens) (v4, 4-bit and 8-bit indexed, 32-bit CLUT) are embedded inside
other entries. `src/tim2.rs` finds and decodes them to PNG, undoing the CSM1 palette reordering and
scaling PS2 alpha (0..0x80) to 0..255. More raw (headerless) GS textures exist inside model containers.

**Section containers.** 388 entries share one container layout. The first 4 KiB (1024 words) of each is stored as
`key - value` with `key = slot id - 1`. Decoded: `u32 count`, then `count` pairs of `(u32 offset, u32 size)`.
The first offset is the header size, the sections are contiguous, and the last one ends at EOF.
16 non-container entries use the same keyed prefix; they are detected
when the key value outnumbers zero words in the first 4 KiB and decoded the same way.
Common section counts: 17 (111 entries, likely characters), 5 (95), 2 (79). Character data appears to come
in blocks of 6 slots (for example 416 to 421: small file, 3.4 MB file, two model-sized files, small file, voice ADPCM).
`src/container.rs` parses them, and the gallery's Raw view lists the sections.

**Character models (CHRTK4).** 158 models in 108 entries (sections starting with `CHRTK4`, version 0.003).
Header at 0x64: attachment count (0x68), end of bone/attachment records (0x70), and up to three mesh block
offsets (0x88, 0x8C, 0x90; 33 models use two or three, typically body + head + hair). Further blocks that
no slot references (a separately drawn, alpha-blended overlay pass) are found by scanning the section and decoded too.
Bones are 32-byte records from 0x100: `u32 parent+1, f32 t[3], f32 euler[3], i32 -1`; all characters share a
110-bone layout. Skinning goes through bone palettes: after the VIF stream, DMA lists define groups, each a palette of
up to 20 bones (REF tags uploading one matrix each; the tag's address word is the 1-based bone record number) followed
by REF tags sending that group's vertex-pool chunks (addresses relative to the mesh header). A vertex's bone index is a
1-based slot in its pool's palette. Checked against the mesh: rigidly weighted vertices lie a median 96 mm from their
bone (156 models), versus ~600 mm when indices were treated as bone numbers. The mesh is a VIF stream: vertex pools of up to 144 vertices uploaded with STCYCL 4/1 (V3-32 position in
model space, V4-32 normal, V4-32 weights, V4-16 bone indices), then draw batches (5-qword header holding GS TEX0, then
triangle-strip GIF tags whose vertices are `(f32 u, f32 v, i32 pool index, flags)`). Exported as skinned glTF with
inverse bind matrices from the skeleton, so the rest pose is exact. The rotation convention (Z*Y*X Euler) is assumed.
Textures are exact: section 0 of each character container holds GS uploads with real VRAM addresses (a 128xN 8-bit
atlas, extra 4-bit/8-bit images and the CLUTs), and each draw batch's TEX0 (TBP, TBW, PSM, TW/TH, CBP, CSA) is
resolved against them (`src/materials.rs`, `gs::resolve`). UVs are mapped into the base image with the page offset.
The batch header's qword 2 is the GS CLAMP_1 register: 90% of character batches use REGION_CLAMP (sample only a
sub-rectangle of the atlas) and the rest REGION_REPEAT (tile a 2^n sub-rectangle). Each (image, palette, region) is
exported as its own cropped texture with a clamp-to-edge or repeat sampler, so faces no longer bleed into neighbouring
atlas entries. Alpha mode follows PRIM.ABE and the batch's TEST_1 register: every character batch (and almost every stage batch)
uses ATE=1, AREF=0x80, AFAIL=FB_ONLY, so texels failing the alpha test are still drawn and surfaces never get holes;
only blended primitives with semi-transparent texels are exported as BLEND. Triangle strips have no
consistent start parity, so each triangle's winding is oriented by the authored vertex normals (100% agreement).

**Stages (MAPTK4).** 17 stage containers (entries 995 to 1059, 15 sections each) hold `LIGHT`, `MHO` (collision quads,
20x20 culling grid, object bounds), `POS`, `UNDNEW` and a `MAPTK4` section with the render geometry. MAPTK4 geometry
is a set of VIF streams (each starts with STCYCL 4/4 + FLUSH); every batch is one triangle strip with a 6-qword header
(qword 3 = TEX0, qword 5 = GIF tag with vertex count), RGBA vertex colours (V4-8) and per-vertex (u, v, q), normal and
position (3 x V3-32 under STCYCL 4/3). Exported as static glTF with vertex colours. Placement was checked against the game's own collision data (`MHO`):
every stage's render floor sits at the collision floor height (y = 0, or 3007 for one stage). Stage textures come only from the texture-bank sections (header word 3, e.g.
section 7). Verified on AIRPORT against a PCSX2 GS dump: the game loads the bank at a fixed VRAM offset (+9056
blocks) with every TEX0/CLAMP value unchanged, all section-7 palettes are resident and none from section 1 (an
alternative set). For all 2780 strips matched to the dump, the exported palette equals the VRAM palette byte for byte.
The PS2 renders stages in several passes that redraw identical triangles. Checked against a PCSX2 capture on AIRPORT
(per duplicated-geometry group, which copies the game draws): additive tiled passes (ALPHA_1 0x48 + REGION_REPEAT) are
reflection/glow layers with runtime-generated UVs and are never drawn with their stored UVs, so they are dropped; other
repeats are kept as overlay layers (`extras.ps2_blend` = additive / multiply / alpha, lifted 0.2 mm per pass above their base) that the gallery
blends like the GS (each pass 0.2 mm above its own base triangle, and coplanar later materials 1 mm per layer, so a later layer still covers an earlier layer's passes: BEACH's seabed caustics used to grey the beach sand in strips). This reproduces the game's choice exactly for 78% of groups (keep-all: 44%, keep-first: 36%).
Stage UVs measured on AIRPORT: 165/177 matched batches use stored UVs, 9 are per-batch affine animations (exported
at phase 0), 21 are runtime-generated (not affine; no simple view/normal/position formula fits). Textures with
runtime UVs (per stage; none listed now: with nodes placed, AIRPORT's stored UVs render closer to the game) are exported as a flat material in the
texture's average colour so they do not smear; other stages are unchanged until captured. Backdrop layers (beyond
150 m, camera-locked) always keep their stored UVs: the sky dome samples a gradient crop of the effects atlas (3392).
Batches blended additively or multiplicatively (lamp glows, flares, light shafts) use that blend even on their first
pass. Single-quad billboards centred on the origin (flare prototypes placed at runtime from the LIGHT table) are
skipped.
The last node of a map flagged 0x202 (+0x60) holding one flat quad is a runtime receiver (MALL: 1 m fighter shadow
blob template at the origin; HON-MARU: a floor-sized quad textured from stale VRAM, a calligraphy plaque) and is
skipped, unless it receives the shadow (HON-MARU's, its +0x90 byte 1, the arena's only receiver). Every receiver
(+0x90 byte 1) is exported with `ps2_shadow_only`, drawn only as the shadow: a PCSX2 GS dump of JUNGLE's frame has no
draw of its receivers' 8x8 grey picture, which showed as a grey ribbon through the floor's gaps.
Texture sub-bank k belongs to MAPTK4 sub-map k (each batch samples its map's sub-bank). Blends that read
destination alpha (ALPHA_1 C = Ad, e.g. 0x58 reflections) are weighted by the alpha the base pass wrote (texel x
vertex alpha). Horizontal faces filled from a solid-colour texture patch (SHINJUKU's road plane 1 cm above the
sidewalk paving) are drawn as underlays so detailed coplanar floors cover them, as in the game.
Texture banks are split into sub-banks (u32 count, then offset/size pairs). Sub-banks that upload to the same VRAM
area are swapped in at runtime (JUNGLE has three at TBP 0); each batch samples the sub-bank that uploads its palette,
else its texture.
Light glows (single additive quads up to 8 m, square glow textures: SHINJUKU's 6.7 m lamp halos, plane nav and landing lights, lamp halos) are authored flat,
facing the usual fight camera, and collapse to thin slivers from other angles; they are exported as
camera-facing billboards (`extras.ps2_billboard`, same centre, size, texture and colour). From the fight camera
they look as before (the PCSX2 captures draw the same glows with the same colours). AIRPORT's pillar lamps get
their flares from game code at runtime (not in the stage file; the fight-camera captures contain no runtime
flares): the export adds ESTIMATED flares using the stage's own glow sprite, one 0.3 m above each lamp bowl
(clusters of the lamp-head texture, `LAMP_TEXTURES` in main.rs).
Nodes of flag 0x2000 (+0x60) are turned about y to face the eye every frame by the game (0x180EF0; JUNGLE's foliage,
SHINJUKU's signs, TEKKEN FORCE stage 2's trees): their batches are written in the node's own frame, the glTF node at
its place marked `extras.ps2_billboard` (format 39); the glow estimate above skips them.
LABORATORY's centre floor (a 4 x 3 m quad centred on the origin) was dropped by the billboard-prototype rule
(single quads centred on the origin); horizontal quads are now kept, which closes the hole under the fighters.
Billboards are limited to square glow textures, so light strips (64x16) stay flat. UV-scrolled additive layers
(smoke and steam sheets) are drawn double-sided (approximation: no header flag distinguishes them; their
vertical sheets are seen from inside the shafts). LABORATORY's smoke layer fades out below ~1.5 m by its own
vertex alpha, so the smoke stays high up.
Effects a stage starts at once (LABORATORY's 12 steam vents, kind 49): the POS sections' records whose script starts
an effect kind in its first key (`arena::emitters`), as `extras.ps2_emitters` (`kind`, place `p` in m, YXZ angles
`r`); the engine runs them with the fight's particles (the gallery does not draw them). LABORATORY's floor mist (0x240AE8, drawn by VU1 code
0x4D5): its two layers' records from the executable as `extras.ps2_mist` (`effects::mist`; the gallery does not
draw it). The smoke
sheets use the stage's own fades (invisible within 6 m of the camera, full beyond 8 m, and an angle fade).
Overlay passes weight by the real texel alpha: when the base material is opaque or cut-out its shared texture has
the alpha replaced, so additive / alpha / multiply passes get a copy with the real alpha (BEACH's palm shadows,
Cd x As, did nothing and their additive partner drew white streaks).
Fog stages (PRIM.FGE set, e.g. JUNGLE): materials carry `extras.ps2_fog`; the pack's scene carries the stage's
`extras.ps2_fog` from the executable's fog table (`stage_light::fog`, PAL 0x2D9940: FOGCOL, near / far and the
coefficient at each). The gallery has no table: it draws no fog.
Stages are single-sided: the VU1 microcode culls back faces by the strip's winding, which its header's word 7 (qword
1's w) starts: 0 as it is, 0x20 the other way round (VU1 0x7A seeds vi14 with it, 0x9B turns its bit 0x20 at each
vertex, 0xA4 meets it with the sign of the edges' cross product on the screen). The authored normals disagree for 3 %
of the triangles (MALL's pool bed, its walls by the lifts).
Batches whose header word 7 is 1 are not culled (the flags never equal an odd value) and get a double-sided material copy: UNDERGROUND's crowd rows,
whose normals face out of the ring, as PCSX2 shows them.
**Sub-maps.** A stage section starts with a u32 count and (offset, size) pairs of up to three MAPTK4 sub-maps,
each with its own header and node table (offsets relative to its entry minus 0x20). AIRPORT uses one; SHINJUKU's
street and JUNGLE's scenery live in the second and third.
**Scene nodes.** Stage meshes are split into chunks placed by a node hierarchy (see `stage::nodes`): node k at
section offset 0xa0+0xa0*k holds a rotation, translation, parent (u16 at +0x9a) and draw distance (+0x70); the chunk
list (u32 at 0xa4, +0x20) maps nodes to chunks (a chunk is a 0x40-byte header plus the content size at +0x38;
streams after that, up to the next chunk, belong to no node: 546 of JUNGLE's 552), and several nodes may instance one chunk (landing gear, lamps,
crates). World = local * parent world. All 779 AIRPORT node matrices equal the game's runtime matrices in an EE RAM
snapshot. Nodes with a draw distance become separate glTF nodes (`extras.draw_distance`, `extras.centre`) that the
gallery can hide beyond that distance, as the game does (134/140 visible nodes agree), with the "Game draw
distance" toggle. By default every object is drawn and the far plane is 20 km.
Nodes with bit 0 of their first word set are underlays (huge base floors: AIRPORT's ground slab, MALL's brown floor
planes). The game draws them first without letting them hide later geometry; they are exported as separate glTF nodes
(`extras.ps2_underlay`) that the gallery renders first without depth writes.
Opaque layers that share a plane but are triangulated differently (marble inlays) are lifted 1 mm per later
material, so the GS rule "later draw wins at equal depth" survives the depth test (now 1 mm per material).

**Water and multiply passes.** JUNGLE's flat water is a ring with a 10 m hole at the origin; the stream in it is
drawn at runtime from 16 rippled 1 m tiles (flag 0xa00 nodes, parked in the file at x -12.5..-9.5 m). PCSX2 (the game's
RAM): a band of 8 rows (z -10..-3 m) of 24 columns, column k row j showing tile (k mod 4, j mod 4), flowing +x 15 mm a
frame (13 to 17) and wrapping over x -12.5..11.5 m; the rows at z -5, -4, -3 m only between x -7.9..11.27, -5.58..8.66,
-2.44..6.05 m. `stage::retile_water` lays that band and the export animates each tile (its glTF node's translation,
1600 frames a loop, a tile outside its row's span 1 km down). The tiles keep their stored normals: the VU1 program
(mode 1, micro address 0xF0) reflects the eye's way with its height scaled by VU1 vf2.w = 3 (as Tekken Tag's flag 8)
and maps R to ((R.x + 1) / 2, (R.z + 1) / 2) of the fisheye sky picture.
The sets in POS +0x60 with ids over 99999999 (type, node grid, columns, rows: 0x23DDD8 lays them, 0x23E1D8 moves them
a frame) are these runtime copies. BEACH's 202021012 is its wet sand: 2 x 2 3 m tiles (nodes 1-4, parked at x -12, -9 m,
z -31, -28 m) as 20 columns x 24 rows, column i row j showing tile (i mod 2, j mod 2), sliding -25 mm a frame over x
-12..48 m and drawn only where x > 6.8 m or right of the shore line at its z (PAL 0x3224F0): `stage::retile_sand`.
A set of type 3 (301010101 on BEACH and JUNGLE: the water's env ring, node 99) is one copy kept at the eye's x and z
(PCSX2 RAM, states of both); its node carries `ps2_eye` and OpenKumite moves it so.
Reflection maps (modes 1 and 7) are made by VU1 (0x780 / 0xA00) about the normal turned by its node's matrix and not
normalised (R = 2 (w.n) n - w): a scaled node bends R by its scale squared. Such a batch's material carries the node's
scale as `extras.ps2_envscale` (JUNGLE's water tiles 2/3: a PCSX2 GS dump's surface UVs within 0.001 of it, 0.018 with
unit normals).
GS multiply passes (Cd * As) brighten where texel alpha exceeds 0x80 (JUNGLE's sunlit ground patches and caustics:
palette alpha up to 0xff). Those layers carry the raw GS alpha (PNG 128 = 1.0) with `extras.ps2_alpha_raw`, and the
gallery blends Cd * f as Cd * max(f - 1, 0) + Cd * min(f, 1). AIRPORT against its capture: unchanged (mean diff
21.9, luma correlation 0.684 vs 0.683).

**Stage animation.** Texture animations: sections outside the resident banks hold runs of (indexed image +
CLUT) uploads to one address, e.g. HON-MARU's and Stage P's 32 torch-flame frames (32x64 4-bit, section 11). The
bank holds one of them (HON-MARU: frame 20), so every material whose texels equal a frame gets all frames as extra
glTF textures (`extras.ps2_frames`, `extras.ps2_fps` = 30, unmeasured) and the gallery flips them.
ARENA streams pictures into resident textures instead (`arena::STREAMS`, format 38): its bank's section 11 holds
100 crowd rows (128x64) and 129 flame pictures (64x64), all 8-bit at DBP 0; the game sends one to each of
two buffers per sequence every two frames (30 a second, measured on PCSX2), so those materials get the sequence
from the picture each shows at the fight's start. The flames go to x 64 of their buffers (TRXPOS in a GS dump):
x 0 holds the lamps that the metal floor reflects, which stay still.
Runtime objects: node table entries with an object id (u16 +0x9c) and slot (u16 +0x9e) form 18-slot rigs the game
moves from code (identity transforms in the file). BUILDING has two helicopters, Stage N one (slot 6 tail rotor,
10 main rotor, 14 body, 16/17 searchlight); they used to sit stacked at the stage origin under the skylight.
Each rig is exported as its own node tree with parts pivoted at their bounding-sphere centres. Helicopters get an
authored glTF clip (the game's path is not in the data): they circle the fight area facing it, pitched so the
searchlight lands on the fighters, with spinning rotors. Stage L's nine panel rigs stay at their rest pose.
Section 12 is the stage's camera fly-through (`flyby.rs`; empty on Stage M..P and HON-MARU, Stage L reuses
ARENA's). The game plays it only as the looping background of the records screen (scene 11, 0x1fd8a0), not as the
round intro; fighter intro cameras are in section 4 of each fighter's motion-bank container. It is a motion bank
with one 5-track motion, all channels shifted by 2: frames 0 and 1 hold per-channel divisors and offsets; shown
frame k uses sample(k + 2): eye and target (mm), horizontal FOV x100, a cut flag and roll. The player smooths each
key with the previous output (0x21d9e0, w = 0.5, distance-preserving) except cuts, and loops. Exported per stage as
`stages/<id>_flyby.json` (60 fps keys, estimate) and played by the Stages tab's "Fly-through" button.
**Node effects (scroll and fades).** The generic model draw routine 0x181108 changes two things per node and
frame, chosen by the node flags at +0x60 of the converter's node record (the game's record starts 0x10 later):
- 0x400 UV scroll (0x181170): U += du, V += dv per frame (TEX0 page units, wrapped), du/dv at +0xa4/+0xa8;
  VU1 adds the offset to the UVs of batches with header word 10 = 8.
- 0x100 view-angle fade: d = XZ cosine between the view direction and the node's Z axis, a/b at +0x64/+0x68
  (all negated when a <= b), f = (d - b) / (a - b), eased 0.1 per frame.
- 0x200 distance fade (only when the angle factor is 1): near/far at +0x6c/+0x70; near >= far fades in.
- 0x10 / 0x08 near fade (0x181A70 / 0x181C04, only when the factor is 1): with 0x08 (or 0x10 while the node's origin
  is behind the eye or within +0x80 of a fighter's hips on screen), a node whose origin's view depth less +0x78 is
  nearer than the farther fighter's hips fades to (that depth - +0x74) / (their depth - +0x74) x +0x7c, at least 0
  (ps2_fx `gone`, `shift`, `gain`, `radius`: Underground's crates vanish 2 m before the eye).
The factor scales vertex alpha (RGB is never written); below 1/255 the node is hidden. Effect nodes keep their own
glTF node with `extras.ps2_fx` and the gallery applies these per frame. On opaque geometry the same flags are the
game's culling (draw distance, walls hidden from behind), so the gallery applies them there only with "Game draw
distance". Scrolled batches outside effect nodes keep an estimated 0.15 tiles per second (`extras.ps2_scroll`).

**Animated stage objects.** Every moving stage object is a fighter-engine object with a move list, a motion bank
and an 18-bone skeleton. Stage v owns the 3 entries before its container (995 + 4v): 992+4v sounds, 993+4v move
lists, 994+4v motion banks (move set k = section k). POS section 4 list 3 holds one 0x70-byte record per object
(rotation rows, position +0x30 in mm, id +0x60, a +0x64 = kind and move set, b +0x68 = 0 crowd / 1 rig, c +0x6c =
crowd model). Crowd models (section 0) are skinned to 2 bones per vertex, each position given in its bone's frame;
their textures (section 1) are one 128x160 PSMT8 image with five CLUTs, one per body part. The track-to-bone map
(proven on the AIRPORT RAM snapshot) is 1<-4, 3..10<-9..16, 11<-5, 12..17<-17..22, bone 0 <- track 3 with the pelvis
offset and root motion; the head is aimed by code (rest rotation from RAM). Each object starts a chain picked at
random from move 1's transitions (the game's per-object selector) at a random frame (command 0x8066), then loops.
Rig objects are MAPTK4 node groups (+0x9c/+0x9e) whose slot is the bone: each node is the slot's bone rotation plus
its translation, chained through the node parents (0x20e218); the object follows POS + root motion (x 200/27 on
BUILDING and Stage L, Z as stored: the object keeps it negated and subtracts it) rotated by track 3 (both checked in
PCSX2 RAM on BUILDING: the helicopters' places and node matrices). Exported: people on AIRPORT (40), MALL (23), SHINJUKU (34), BEACH (20) and
UNDERGROUND (65) as `stages/<id>_crowd_m<model>.glb` + clip files, listed in `manifest.json` `stage_objects`; the
BUILDING helicopters (34 s loops), the Stage L panels and helicopter and the Stage N helicopter as animations in the
stage glTF. The gallery's "Animated objects" option shows or hides them. Estimated: the Z sign of the people's root motion
(fighter convention), 60 fps, which SHINJUKU lane its walkers use, and whether BEACH's people show during fights
(its crowd budget A is 0). Tekken Force enemies (Stage M..P) are gameplay opponents and are not added.
Reactions come from the move graph: UNDERGROUND's 23 reacting spectators have a transition needing 0x83 (a global
flag the game sets around a round's end; the gallery's "Crowd cheer" button) to one of two cheer motions, and one
needing a fighter within 700 mm (0x1a / 0x1b) to a flinch; both then return to move 1, which picks a new idle chain.
Heads aim at the fight (look-at point 1.15 m up, 0x1b9edc), limited to 60 degrees from the rest pose (estimate).

**Fighters on the stage.** Each fighter's move list starts with 33 shortcut move indices at +0x14; shortcut 0 is
the round dispatcher every fighter enters at round setup, shortcut 1 the neutral stance. The dispatcher's
transitions are tried in order and the first whose requirements hold wins (scene, fight phase, round result,
match over, costume, character id, buttons; random selectors 0xbc..0xc2 = (obj+0x2e2 + G) mod n). `movelist.rs`
`rounds()` evaluates it for the intro, the match win (random and buttons 1-4), round win, loss and draw, and
writes the outcomes with their odds and move chains to `manifest.json` (`moves.rounds` of entry 320 + 6s). Start
spots: POS arena area 0, P1 at +0x30, P2 at +0x90 (placement 0x1a74c0), 2 m apart, facing each other; stages
without records (Stage L, P) use the game's fallback x = -1 / +1 m. The Stages tab places a 1P and a 2P fighter
there and plays Intro, Stance, 1P wins and 2P wins (the crowd cheers on a match win); the win pose is the game's
random pick or the one of a held button 1-4. Round flow as in the game: each fighter does its intro alone at
the area's centre (P1, then P2; the other one hidden), then both stand at their spots in stance with the fight
camera; a match win shows the winner alone at the centre. Fighter cameras: section 4 of each fighter's bank
container (flyby.rs `decode_bank`, `motions/<bank>.cams.json`), started by move command 0x80b3 (param 0x4000 | k)
on the move's first frame, anchored at the fighter: world = O + R_y(yaw + pi/2) * local (camera +x = the fighter's
forward), smoothed like the fly-through, played once. Move sounds (`fighter_snd.rs`): commands 0xb9..0xbc in the
round moves: 0xbc = IOP voice (bank n + 2, records in the zsiopdrv table 0x9810, entry 325 + 6s, 22043 Hz),
0xba / 0xbb nibble 2..4 = a line of the character's list 0x31cc00[n] from its EE voice bank (descriptor 31 + n =
entry 324 + 6s; 0xbb = the opponent's line), other nibbles = global SE (entry 3); decoded clips in `audio/fx/`.
Estimated: the centre point (midpoint of the two spots; the game uses the area's own centre record), hiding the
idle fighter, the built-in scene camera for intros without a camera command (the fight camera is shown). Estimated: both fighters
play their intro together (the game shows them one after the other at the centre), and the fighter intro and win
cameras (section 4 of each fighter's bank container) are not decoded yet.

**Stage sound.** `stage_snd.rs`: each stage's sound bank (entry 992 + 4v) is raw PS-ADPCM whose clips are described by
the SE descriptor table 0x31b190 (stage v = descriptor v + 1: byte offset, pitch, volume, voice group; length and
loop from the ADPCM frame flags). The fight-start switch 0x221e08 decides how each plays: centred or one-channel
loops, loops at POS points with near/far falloff, the AIRPORT plane fly-by every 40 s, BUILDING's rotor loops that
follow the helicopters, and UNDERGROUND / ARENA crowd cheers on a big hit (0x221b58, which also sets the crowd's
cheer flag 0x83) and on KO (0x221c70). Positional sounds use the game's camera-relative pan law (0x221778). Music:
table 0x31abf0 gives each stage's song (STATUE picks from the pool 0x31ac58); it starts once per match. The Stages
tab's "Sound" option plays both. Song clips carry `loop_end` (end of the loop body; the ending segment follows in
the file): on a match win the gallery lets the song run past it into its ending (0x222fe8 queues the ending on KO)
and the next intro resumes the loop ("Fight!" cancels the queued ending). BEACH's sea pair follows the camera's 3D
distance to the line through .data 0x31a520 / 0x31a530 (6 m full, 30 m silent; 0x221938). Not reproduced: the
round-section switch of JUNGLE / BEACH / PARKING AREA songs.

**Destination-alpha masks.** An additive batch with RGB 0 adds no colour but still writes its alpha into the frame
buffer; a later Cs*Ad+Cd pass (ALPHA 0x58) over the same triangles uses it as a mask. BEACH's shallow water works
this way: wave shapes (tex 1792/1856/1920, RGB 0) gate the scrolling caustic sheets (tex 0_3712). The export tags
them `ps2_alpha_only` and `ps2_dst_alpha`; the gallery renders with an alpha channel, draws masks before readers
in node order, and resets the alpha to 1 after each frame. BEACH applies no global tint to the sand: its warm
vertex colour (146,146,127) is what the PS2 shows (the arcade screenshot is cooler).

**Batches at Z 0.** A batch whose header word 3 is 1 is drawn by the VU1 program with every vertex at Z 0: under the
GS's ZTST GEQUAL it shows only where nothing with depth was drawn yet, and anything drawn later covers it (PCSX2 GS
dumps: BEACH's sand and its scrolled shading, JUNGLE's 6 such textures; every other batch carries its depth). The
export tags their materials `ps2_z0`; BEACH's shore-water plane 7.5 cm under the sand shows through it this way.

**Double-sided characters.** Character materials are double-sided: some surfaces face inwards by their authored
normals and were culled (Paul's flat-top cap was missing, leaving a dark empty rim).

**Attachment bones.** The records after the bones (count at header 0x68) are attachments with the same layout
and are skinned to: Eddy's bracelets hang from attachment bones on the forearms, Lei's ponytail is a 4-link
attachment chain from the neck. They are exported as bones (`extras.ps2_attach`); before, their vertices fell
back to the last bone (a face bone) and Eddy's bracelets floated beside his head. The game simulates the chains
(belt tails, hair); the files store them sticking out (Kazuya's and Jin's belt tails point straight forward). In
the gallery each chain is a damped hanging chain: it follows the animated body, falls under gravity towards a
hanging pose (mostly down, slightly outwards along the tail) and swings; held items (slot 1000+) stay rigid. Skinned meshes are not frustum-culled in the viewer, since motions move them far from their rest
bounds.

**Cloth (CLT).** Characters with jackets, shirts or skirts that the game simulates (Lei, Xiaoyu, Eddy, Jin, Bryan
and 9 more) keep those parts in a `CLT` section 9 sections after the model: "CLT\0", a header with particle and
spring counts, then the mesh as VIF batches in the MAPTK4 stage format (floor-based millimetres), then the
simulation data. Its texture is its own bank in the section after that (256x256 image + palette at block 0, over
the body bank's VRAM area). Floor to model space: the hips stand 1150 mm x the character's scale (CHRTK4 header f32 at 0x6c, in percent,
e.g. Lei 98, Eddy 105) above the floor; with that the cloth's top ring meets the body's jacket edge within
0.01 mm on Lei, Xiaoyu, Eddy, Jin, Bryan and 0352/0712. The cloth is exported in its rest shape, double-sided, skinned to the pelvis and
blended towards the thigh on its side lower down; without it these characters' shirts and jackets ended at the
chest.

**Motions.** 21 distinct motion banks (5437 motions at 60 fps) are found in section 0 of containers
whose header reads `u16 1, u16 count, u16 23, u16 23`. The codec was taken from the game's sampler (ELF function
`0x184504`) and is documented in `src/motion.rs`: per-motion first and last frame values, 16-frame blocks of
per-channel bit streams with 4-bit codes (biased deltas, 12-bit absolute values, run-length repeats).
Exact decoded curves are written to `out/motions/<bank>.t4mot` (i16 x 69 channels per frame) with a JSON index.
`out/motions/<bank>.glb` holds glTF clips that bind by bone name to any exported character, built the way the
game applies a frame (ELF `0x184d30`, `0x182d28`): tracks 0, 1 and 6 are vectors, the rest rotations stored as
(ax, ay, angle) with the axis = Z rotated by X(ax) then Y(ay) and an axis-angle quaternion. Track t sets game bone
`table[t]` (halfwords at `0x2dba00`); game bone g is file bone g - 1 (the game adds a global root, track 3).
The rotation replaces the bone's local rotation; the toes have no track and keep their bind pose. The spine is
rebuilt like the game does after setting the tracks (`0x182e28`..`0x183138`): from points fixed in the pelvis frame
and the upper-body frame (constants at `0x32a520`, plus track 6's x up the spine) it builds two orthonormal frames,
which replace the lower spine's rotation and set the upper spine's, so the twist is shared between waist and
chest. (There is no head tracking in this code: the upper spine is not aimed at the opponent.) Track 1 is the pelvis position and track 0 the forward root
motion, both with Z negated like the game. Track 6 is a constant leg parameter for the game's foot IK.
Checked on Paul's bank: feet on the floor (median 28 mm over sampled frames) in guard, kick and crouch poses.
Helper bones (file 28-53: collar, shoulder/chest, upper-arm and forearm twist, elbow, hip and knee helpers) are set
each frame by the game's procedural solver (`0x251e30`), ported to `gallery/ps2rig.js` (aim constraints with
+-20 degree clavicle clamps, shortest-arc twist frames, half-bend elbow/knee rotations). The port matches a line
by line transcription of the game code to 1e-6 on test poses, and that transcription reproduces the authored
helper rotations of all 330 models' bind poses. Helpers 21-27 keep their bind pose.
Hand poses: section 1 of a fighter's motion-bank entry is a hand bank (1 motion, 15 tracks = thumb, index,
middle, ring, pinky x 3 joints, same codec with the 15-track offsets: first frame +2, last +2+6n, blocks
+2+12n). Each of its 32 frames is one pose; it replaces the left finger rotations, and the right hand mirrors it
per joint (base joints (-x, y, -z, w), others (x, -y, -z, w); exact on the bind pose). Exported as
`motions/<bank>.hands.json`; the gallery applies the game's reset poses (left 2, right 1: relaxed fists) and a
"Hands" menu picks any pose. Moves set the hands per frame: a move (block 8, +0x24) points into block 7, 8-byte commands (frame, cmd, param); 0xad both, 0xae right, 0xaf left (param = pose << 8 | blend), 0xb0 reset (executor 0x1c27e8). The converter writes per motion slot the most common non-empty timeline (`moves.hands`), and the viewer replays it with the game's blending (slerp by 1/blend per frame) from the default fists. Automatic runtime poses (e.g. while being hit) are not modelled.
The model viewer's "Head tracking" option turns the head and neck towards the camera (up to 70 degrees

**Who is who (character slots).** The executable's slot table (VA 0x30e100, 112 slots x 28 bytes: block, costume,
roster index, bank pair, ...) and the loader at 0x197100 give the files of every fighter: slot s owns DATA.BIN
entries 320 + 6s .. 325 + 6s = [small, motion bank, model A, model B, voice, voice], and its roster index names
it (full-name table at 0x31a760). Cross-checked three ways: PCSX2 captures (Paul, Kazuya), the 24 name plates in
entry 241 (same order as the blocks), and renders of all 55 model blocks (every block matches). Result: Paul 322,
Law 346, Lei 370, King 394, Yoshimitsu 418, Nina 442, Hwoarang 466, Xiaoyu 490/496/502, Miharu 508, Christie 514,
Eddy 526, Jin 538-556, Julia 562, Kuma 586, Panda 592, Bryan 610, Heihachi 634, Kazuya 658, Violet 682, Lee 694,
Steve 706, Marduk 730, Combot 754. Force's slots (778-857) hold byte-identical copies of Heihachi's and Kazuya's
models; slots 92/93 (874, 880) hold a placeholder mannequin and an empty model. Each fighter plays the motion bank of
its own slot (321 + 6s). Notes: Kazuya's and Combot's slot bank holds only 77 motions (the game likely adds another
bank), Eddy's bank shares 293 of 298 motions with Christie's, Miharu uses Xiaoyu's moves, Kuma and Panda share a bank.

**Move lists and the common bank.** Every fighter's moves come from two banks: its slot's own bank (entry 321 + 6s)
and the common bank, entry 19 (a whole-file bank, 1665 slots / 683 motions, keyed prefix with key 18). The slot's
small entry (320 + 6s) is the move list: keyed prefix, then LZSS (`src/movelist.rs`); block 8 holds the moves
(52 bytes, u32 motion id: 0x4000 | k = own slot k, 0x8000 | n = common slot n; resolved by 0x19fa08, the common
bank sits in the fixed buffer at 0x39b400). The manifest lists each move list's slots (`moves.own`,
`moves.common`), and the gallery loads the own bank plus the common motions that fighter uses (Kazuya: 77 + 553,
the "small bank" was only half of it). Combot's move list is byte-identical to Kazuya's.

**Gallery info cards.** The model viewer shows a card per fighter: name, roster index, slot and costume, model,
motion-bank and voice entries (all from the slot table, written to the manifest as `slot`, `roster`, `costume`,
`bank_entry`), plus notes: Force-slot copies (they play the moves of the fighter they copy), placeholders, small
move sets, and move sets shared with other fighters. The stage viewer shows a card listing what on that stage is
estimated rather than read from the game data (`extras.ps2_estimates`: fog, scroll speed, texture animation rate,
helicopter flight, lamp flares).
Character textures: each model samples only its own texture section (model in section k uses section k - 3);
entries with two costumes hold two texture banks for the same VRAM area, and mixing them gave Xiaoyu 503 a white
face and Bryan 617 a torn one.

**FMVs.** Video entries interleave MPEG-2 video (640x448, 29.97 fps) with PS-ADPCM stereo audio: every 0x14800
bytes, 0x13800 bytes of video are followed by a 0x1000-byte audio block (all 27 entries; every audio slot decodes
as ADPCM). Fed whole to the decoder, the audio blocks corrupted hundreds of frames per video (green blocks).
`video::demux` splits them; the audio (0x200-byte stereo interleave, chosen by the best left/right correlation;
44.1 kHz, matching the video length) is muxed into the MP4 (AAC) and WebM (Opus). Posters are taken with output
seeking (no half-decoded GOP). The Media tab shows poster thumbnails with durations; a click opens a player dialog
(previous / next with the arrow keys, Esc closes).

**Audio.** The music streams (277-279: 7, 21 and 30 minutes) are stereo PS-ADPCM with a 0x200 interleave,
detected by left/right correlation (0.56-0.86; sound banks stay below 0.25), decoded at 44.1 kHz; before they were
decoded as mono 22.05 kHz. They carry no end/loop flags and no silence between songs: the songs come from Namco's IOP
sound driver zsiopdrv.irx, packed (LZSS, then every word inverted) with the other IOP modules at VA
0x2e3b00..0x300170. Its stream tables (banks 47/48/49 = entries 279/278/277) list 16-byte segments (start sector,
size, next segment: itself = loop, 0xfe = ending, 0xff = once); the EE table 0x31aca8 defines 43 songs (bank,
first segment, ending segment), named by the sound-test table 0x313030, the stage table 0x31abf0 and STATUE's
random pool 0x31ac58 (`src/bgm.rs`). Segments run back to back and end exactly at the file sizes. Each song is
exported as its own clip (intro + loop body + ending) with its loop start in the manifest. The Audio tab groups entries: music, fighter voices (entries 324 + 6s and
325 + 6s of character slot s), stage sounds (the entry after a stage container) and other sound banks; playing one
sound or video pauses the others.

**Texture sampling (GS VRAM emulation).** `src/vram.rs` emulates GS local memory with the hardware's swizzled
layouts (PSMCT32, PSMT8, PSMT4), verified byte for byte against VRAM captured from the game in PCSX2. Uploads are
written into it like the GS does, and every batch's texture is sampled from TEX0 (TBP, TBW, PSM), the CLUT at CBP
(CSM1, CSA) and its CLAMP region. On AIRPORT all 150 exported stage textures equal the game's VRAM pixel for pixel.

**GS textures.** Besides TIM2, raw GS uploads that are directly followed by their CLUT are exported as
`textures/<entry>_gsNNN.png` (texture banks, effect sprites). Images whose palettes live elsewhere in VRAM are exported
exactly as used by models and stages: `textures/<entry>_<section>_matNNN.png` (one per image + palette pair).

**Not decoded yet.**
- 120 non-container entries. About 55 are compressed (entropy near 8 bits/byte), including entry 1 (39 MB)
  and entry 1121 (1.4 MB); the compression scheme is unknown. The rest form per-character and per-stage families of
  5 to 110 KB. VFX particle definitions, move tables and stage effect placement are most likely here.
- Character sections 0 (keyed prefix, ~160 KB), 6 (float tables) and `CHO`; stage `LIGHT`, `POS`, `UNDNEW`, `MHO` (collision).
- Exact track-to-bone mapping and rotation convention for motions (curves are exact; glTF poses are experimental).
- Real audio sample rates (headerless; 22050 Hz mono / 44100 Hz stereo assumed) and the layout of entries 277 to 279.
- FMV soundtracks are not muxed into the MP4/WebM files.

**Mode select (scene 2).** Update 0x1e0aa0 (main input in substate 7, 0x1e0d64); drawn by the menu module 0x27fde8
(list 0x27d310, difficulty prompt 0x27d8b0, pictures 0x27c550). Elements come from "2DL 0.010" layout files in the last
section of entries 18 (shared menu frame) and 1110 (this screen): 0x100-byte nodes with a row-vector matrix, id, texture
slot, TIM2 index and two sprite vertices (rgba x256, uv in 1/16 texel); slot records give the blend (0 alpha, 1 additive).
Sprites are orthographic and 1:1 (px = 320 + X, py = 224 - Y). Item table 0x30d4c8 (help message, separator / label /
bullet / picture node ids); help texts are entry 7 (u32 count, offset/size pairs, 0x05 ends a message). Intro: open
counter 6 scales the bars and slides the title; delay counters 2i reveal labels, separators bottom-up, bullets and the
text. The highlight pulses (cos phase + 1)/2 with phase += pi/40 per frame, reset on every move. Sounds: SE 11 move,
SE 10 game mode, SE 8 Options / Theater / difficulty (records 0x31b728, pitch 4096 = 48 kHz). No BGM call.
Help text uses font 6, which is embedded in the ELF: descriptor 0x2bd100, 198 glyphs of 20x20 PSMT4 at 0x3360f0, CLUT
0x3360b0, char-to-glyph table 0x32dcb0, advances 0x2cebe8, y offsets 0x2cebe8+0x100; colour 7 of table 0x30fa50
(112,112,112), modulated (128 = 1.0) and alpha blended; 20 px line pitch, space and 0x03 advance 8. Button icons
(0xF0 xx codes) come from the 5 TIM2 pictures of entry 6 with size tables 0x30ceb0..0x30cef0 (0x1dc7e8). The converter
writes the glyph sheet to `menu/font6.png`. Not traced: the Options and Theater sub-screens.

**Character select screen (scene 6).** Update 0x1e4a68, per-frame draw 0x1f7288, queues flushed by 0x1f76d0 in a
fixed order (gradient, band 110:5, portraits 118, tiles 112, rings and name bars 110, name plates 111, stage panel 113,
2D HUD 110). Projection 0x1d5ee0: sx = 320 + 686.2423 X/Z, sy = 224 + 640.4928 Y/Z (camera at the origin looking +Z,
+Y down). Objects use row-vector matrices Rz Ry Rx T (0x1d5a20); the name-bar parent uses Rx Ry Rz. The engine sincos
(0x1d4c60) has the wrong sine sign beyond pi, which turns the 2P portrait yaw -3.5343 into the mirror of 1P.
Grid cells 0x30f078 (block id + up/down/left/right neighbours), image index 0x329f30, tints 0x32a0c0.
The background is the IPU movie in entry 117 (240x176, 75 frames, frame table at +0x14 with offsets from +0x10),
decoded frame by frame with ffmpeg's ipu demuxer into `select/bg_atlas.jpg`; frames ffmpeg rejects (14 of 75) are
averaged from their neighbours, and the 30 fps rate is an estimate. Sound effects: SE records 0x31b728 (u32 SPU
offset, u16 pitch) into entry 3, move = SE 8, confirm and cancel = SE 9. Confirm voices: 0x30ed80[roster] (8-byte rows)
= bank 1 record, records at 0x7af0 in the zsiopdrv image (sector, size) into entry 5. Music: song 0 (SELECT 1P).
Timer digits come from the system font sheet in entry 2 (sub-file 0, 6 columns of 60x61 cells, index c - 0x20;
0x1ef7f0). Not traced: which fighters a fresh save has unlocked (the demo unlocks all) and the stage panel animation.

**In-fight banners, announcer and HUD.** Banners are text in the big glyph font (entry 2: TIM2 #0 is the 360x671
PSMT4 sheet, TIM2 #k+2 only carry CLUT k; the CLUT alpha byte is used as plain 8-bit alpha). Text objects (create
0x1efd20, step/draw 0x1effa8): 8 frames in (scale s0 to 1, alpha 0 to 1), hold, 8 frames out; type 2 advance 27 /
glyph 30x30, type 3 advance 52 / glyph 60x61, each glyph scaled about its cell centre. Round start (phase 4, 0x1bc888):
"Round N" voice at frame 2, ROUND N (or FINAL ROUND at round 2W-1) and READY? at 8, FIGHT! at 112, the "Fight!" SE
0xca at 120, control at 151. K.O. table 0x30b998 (text, SE, IOP voice): TIME UP, DOUBLE K.O., PERFECT, GREAT, else
K.O.; the line plays on the K.O. frame and the banner 2 frames later. Win setup (0x1bb840, versus): the winner's name
voice and "<SHORT NAME>" / "WINS" (0x30ed80 per roster: voice, frames until the "wins" SE 0xc8). The announcer is IOP
voice bank 1 (entry 5, records at zsiopdrv 0x7af0, 22043 Hz); each line cuts the previous one. HUD (0x1f1628, drawn
after the 3D world by 0x1f1ef0): atlas entry 1097 (19 pictures drawn whole), name plates entry 1098 (plate =
0x329f30[16 * roster]); bars shrink towards the timer with a 14 px slant and an 18 px stub until 0 hp; a drop leaves the
old fill as a ghost (15 frames, then fades over 30); round markers 23 px apart, lit 30 frames after the K.O. with a
sin-shaped flare; timer 60 s (3600 frames) counting only in the fight phase; no entrance animation, hidden from the
match-win pose. The converter writes `ui/glyph_pNN.png`, `ui/hud_NN.png`, `ui/plate_NN.png`, `ui/force_NN.png` (TEKKEN FORCE's HUD, entry 1101), `audio/announcer/` and
`ui/fight.json`.

**Scene camera (mode 7, arm 0x21f548, update 0x21f858).** Not keyframed: a degree-9 Bezier eye path of 10 control
points (i16 mm, tables 0x319f48.., stride 0x40) with t = frame / length, target = an anchor point, yaw latched from
the anchor fighter on frame 0, hfov 50, smoothing 5 % new pose per frame. Submodes: 0 / 1 / 2 round start (8 m behind
P2, 8.5 m overhead, 10 m to the side; picked at random each round, the per-stage mask 0x318470+8v+6 swaps the overhead
shot for the side shot), blended over the fight camera with w = 1 - sin(pi/2 c/60) and ended at frame 60; 3 / 4 the
intro of a fighter whose intro move has no camera of its own (pelvis + 300 mm, length 5/3 of the move); 5 round end;
6 match win (length 6/5 of the move) when the win move has no camera of its own.

**Fighter lighting and shadow.** Stage container section 2 ("LIGHT  0.002", init 0x206b50): light records (0x30
bytes: position, direction toward the light, rgb 0..1, group, index 1..3) and ambient records (0x20 bytes). Group 0
lights the fighters: each frame each fighter blends the ambient and each light index over the records with
normalised 1/distance weights at its hips (0x207b80). VU1 lights per vertex: colour = ambient + sum rgb_i max(0, n.d_i)
in 0..255 units, texture * colour / 128. Intros, round end and win poses use a camera rig instead (0x2c61c0: key 127.5
from the camera, two 63.75 fills behind, ambient 19.2). The shadow (0x257a60) is the fighter rendered into a 256 px
texture covering 3.2 m along the group-4 direction and projected onto the stage's receiver nodes (node byte +0xa0 =
1, i.e. the first byte of the next record; exported as `ps2_shadow_recv` on the glTF node; LABORATORY and Stages M-P
have none, so no shadow); darkness per stage from the s16 table 0x2daf70 / 128; no fade with height. BEACH and
JUNGLE fade it across a shoreline polyline (0x32a2d0 / 0x32a310, vec4 records after a sentinel: BEACH full at
x <= x_s(z) to none 7 m further, JUNGLE full at z >= z_s(x) to none 1 m below), written as `light.shore`. Fighters
are never fogged. The converter writes this as `light` in the stage objects document.

**Story mode.** STORY BATTLE (game mode 2) per story index (0x2b8e60, 0x38-byte records, `story.rs` -> `ui/story.json`):
a byte script per fight (0x19 the next text page set, 0x04 the VS screen and the fight, 0x1d the next movie, 0x18
end), the page and movie lists, fixed opponents (fight, block, costume mask), fixed stages, forced player costumes
and excluded blocks; character blocks 0x2ba620, story index of a slot at 0x30e100 + 0x14. Other fights draw a random
unused opponent block and a random unused ladder stage once at the start; the last fight is the boss block on
Stage L unless the record fixes it. The VS screen reads STAGE n, FINAL STAGE on the last fight. In the Theater tab,
**Play story** runs a fighter's story: text pages, then per fight the VS screen, the stage with both fighters, the
round-1 intro and a 1P win, then the epilogue and the ending movies. Not done: losing / continue, forced costumes,
the save / unlock screen after the last fight.

**Theater.** Scene 0xd (update 0x213518, draw 0x213930): entry 1113 (81 TIM2 + 2DL, `menu/layout_1113.json`) over
the entry 18 frame. Left menu MOVIE / MUSIC / REPLAY / EXIT with the usual pulse; a 4 x 5 grid of cells (table
0x312ac0, 0x34 bytes: id, 4 buttons of 12 bytes with picture, item type 0 prologue / 1 epilogue / 2 movie / 3 EMBU /
5 none / 6 exit, command list pointer, ending flag; navigation links 0x312a30), a rotating cursor ring, the right
panel with the cell's picture and up to 4 button rows (circle, cross, triangle, square). Command lists: 0 / 1 text
page set, 2 movie (entry 48 + param), 7 end. Page sets p (0..20 prologues, 21..39 epilogues): record 0x329708
(sub-pages, voice id, BGM 40 / 41, subtitle entry), pictures 119 + 3p (one 640x448 picture per sub-page plus the bar
icons), text 120 + 3p (string container plus a CAPT box per sub-page: 12 lines centred on x 320 from y 32, 30 px
apart, font 7 = descriptor 0x2bd130, 24 px glyphs, exported as `ui/font7.png`), narration 121 + 3p (one clip per
sub-page from IOP bank 0x1a + p). Timing: 90-frame fades, a 150-frame slot per line (fade in over 50), +75 after
the first blank line, circle held = x20, NEXT brightens over 20 frames, auto-advance 30 frames after the narration
(300 without), START skips the text set. `theater.rs` writes `ui/theater.json` and the pictures, text and
narration under `ui/theater/` (out/ only). The **Theater** tab replays it with everything unlocked; THEATER on the
Main menu tab opens it. Not done: the MUSIC and REPLAY pages, the EMBU demonstration fights, the cell name labels,
the locked look.

**Command list.** The pause menu's COMMAND LIST page (0x1ab240 / 0x24baa8 / 0x24c6f0) reads block 15 of the fighter's
move list (entry 320 + 6s; header +0x154 / +0x158): 0x38-byte records with string offsets from +0x1a0, +0x04 the
English name, +0x10 the English command (0xF0 xx button icons, Shift-JIS 0x8199 / 0x81A1 / 0x8160 = font-6 glyphs
149 / 151 / 147), +0x32 the row type (0 move, 5 stance follow-up, 6 section header; 1 / 2 costume rows; others
hidden). `movelist::command_list` writes them to `ui/cmdlist/slot_NN.json` (out/ only). Layout from entry 18 after
the init 0x249e78: 4 rows, pitch 78, tops 80 + 78k, clipped to y 80..391; P1 red / P2 blue left strip, name band,
command band (brighter on the cursor row), separator; name left at (196, y + 2), command right / bottom aligned
ending at (596, y + 75); index / count counter in entry 18 digit pictures; title 18:6 sliding in over 6 frames; the
help line is entry 11 message 3. The cursor rides rows 1-2 with one row of look-ahead, a row scrolls in 4 frames,
left / right jump 4 rows, a face button returns to the pause menu (which replays its intro). Not done: the face and
name plate (character-select layout 1102 + mode), the split two-player view, the L1 / R1 usage percentages.

**VS stage select.** In VS the picker (the port in 0x357d64, the previous match's loser; P1 here) presses select once
more after confirming and gets a panel over their name bar: entry 113 (0 glow, 1..22 previews, 23..34 names, 35..37
area letters, 38 / 39 arrows), table 0x310060 (0x14 bytes per stage: area letter x, name picture, one preview per
area). The list is 0..9, STATUE, HON-MARU, RANDOM (cursor on RANDOM); left / right changes the stage with wrap, up /
down the fight area without wrap (SE 8), select confirms (SE 9). Changes wipe the old preview off over 12 frames;
arrows pulse 1 + sin over 32 frames; RANDOM cycles the previews every 3 frames and takes the one shown plus a random
area. Area k is POS arena record k (gp-0x5390); the converter now writes every area's spots as `camera.areas`, and
the gallery places the fighters there. Estimated: the panel quads are the projected corners of the 3D panel (the
area letter moves along the name's edge).

**From select to fight.** After both players confirm, the select screen fades to black over 47 frames and the fight
scene runs its VS / loading screen (scene 4 substates 5..8, 0x1df2b0 / 0x1df620): entry 243 (12 TIM2: bars, clouds,
lightning, logo, text strips, V and S, flare), portraits 244 + pic (pic = byte 0x329f30[16 * roster + 8]; 268..270
are P2-only pictures drawn with U flipped) and the glow overlay 271 tinted by 0x32a0c0[pic]. These entries are keyed
+ LZSS (`vs_screen.rs`, exported to `ui/vs/` and `ui/vs.json`). Timeline: clouds 0..40, bars and strips 1..41,
portraits slide in 31..61 at Z 783 and turn / move to Z 683 / fade in 57..77 through the select-screen projection,
V, S and logo 61..86, flare from 70, white flash 81..106, lightning from 86, SE 0xd4 / 0xd5 hard left / right at
frame 0, the mode title in glyph font 2. It leaves after 180 frames (START after frame 106), black over 16 frames
plus 15. Arcade picks stages from a ladder (0x30f2d0: per match a random unused stage of a small list, Stage L
last; written as `ladder`); VS picks on the select screen with the cursor on RANDOM. With **Fight after select**
on (Select screen tab), the gallery plays the VS screen, then opens a random stage of 0..9 in the Stages tab with
both fighters and starts the round-1 intro. Not done: the VS stage picker, the match number under VS BATTLE (font
4), the arcade opponent ladder.

**Pause, continue and game over.** The in-fight pause (open / close 0x1a9100, update 0x1a9b60, draw 0x2723c8) is
all pictures: entry 1111 (50 TIM2 + a 2DL layout, exported as `menu/layout_1111.json`) over the shared frame of
entry 18, with the help line in font 6 from the entry 9 messages (`menu/messages_0009.json`, ids 0x95..). Black dim
at 76/128, 17-frame intro (title slide, bars and help box growing, rows revealed bottom-up), highlight pulse
(cos + 1) / 2 at pi/40 per frame, label slots re-bound per variant (0: with DIFFICULTY LEVEL, 2: two humans),
YES / NO on RETURN TO MODE SELECT, SE 8 / 11, music ducked to 25 % over 60 frames, the fight frozen while open. In
the Stages tab: P or Esc = START, arrows, Enter = confirm. The arcade continue (0x1e0220 / 0x1e8878): counter 990,
digit = counter / 110 + 1, the count words SE 0x10c4 - q from 8 down, a face button skips a second once at or
below 769, START continues (SE 10); then GAME OVER for 180 frames. Both are printf texts (0x22baf8) in the glyph
font, pen top-left (palettes 18 / 20), with the announcer lines (IOP records 26 / 27) and songs 16 / 17. The
**Continue?** button plays a 2P win, then the continue screen. Not done: the COMMAND LIST, CONTROLLER SETUP and HOW
TO pages, the practice-mode pause, the side labels (PRESS START / FREE PLAY) and the win streak counter.

**Movies.** Movie m (0..27) is DATA.BIN entry 48 + m. The player (0x228580) is started only at boot (movie 1, the
full opening), by the story flow's ending step (scene 0x1d, the movie number in each fighter's story script at
0x2b8e60) and by the Theater (table 0x312ac0); `movies.rs` labels each entry from those tables (48 short opening,
49 opening, then one ending per fighter, with Hwoarang, Jin, Kazuya and Lee / Violet in several parts; 58 is shared
with Miharu, 59 with Eddy; slot 60 is empty). Per-movie table 0x31d690: audio start frame and cut frame (the
openings stop at 85.5 s and 121.5 s and start their sound 40 frames late). Subtitles are drawn by the game, not
burned in: cue lists from 0x31d878 (u16 flags, start, end frames, line id; layout style in flags & 0xf), text in
entries 27..47 (one per subtitle group). The converter writes `video/NNNN.vtt` (WebVTT, in out/ only) and
`ui/movies.json`; the Media tab labels the videos, shows the captions and stops at the game's cut point. Not
done: the fade flags (0x100 / 0x200), the game's own subtitle font, and the 40-frame audio delay of the openings
(not verified by ear whether the muxed files need it).

**Shine and chrome.** Each fighter batch header (5 qwords) carries its options: qword 1 .w = 4 adds a Phong
highlight from light 1 to the vertex colour, strength = qword 0 .w as f32 with its low byte cleared and exponent = that
low byte (0.4 / 8 is the common pair, 0.5 / 32 for small hard highlights); qword 2 .z = 2 makes the batch sphere-mapped
(UVs from the camera-space normal, VU1 0x70f). `chr.rs` reads both and the glTF materials carry `ps2_spec`
[strength, exponent] and `ps2_sphere` [su, sv, ou, ov]. Estimated: the exponent is the byte itself (not 2^n), the
per-vertex weight table (VU 670+k) is not applied.

## Code map

    src/iso.rs       ISO9660 reader
    src/index.rs     DATA.BIN index discovery in the ELF
    src/classify.rs  content sniffing
    src/adpcm.rs     PS-ADPCM decoder, layout detection, WAV/OGG writers
    src/video.rs     ffmpeg wrappers
    src/tim2.rs      TIM2 texture decoder, PNG writer
    src/container.rs section container parser
    src/gs.rs        GS texture upload packets, TEX0
    src/vram.rs      GS local memory emulation (swizzle, CLUT, sampling)
    src/vif.rs       VIF command stream walker
    src/chr.rs       CHRTK4 character model decoder
    src/gltf.rs      GLB writer and math helpers
    src/export_chr.rs skinned glTF export
    src/stage.rs     MAPTK4 stage geometry decoder
    src/export_stage.rs static stage glTF export
    src/stage_light.rs fighter lights and shadow of a stage (LIGHT section)
    src/movies.rs      FMV owners, cut points and subtitles (WebVTT)
    gallery/pause.js   in-fight pause menu (entry 1111)
    gallery/cmdlist.js COMMAND LIST page of the pause menu
    src/theater.rs     THEATER cells, page sets, narration
    src/story.rs       STORY BATTLE flow per story index
    gallery/theater.js THEATER screen and text pages
    src/vs_screen.rs   VS / loading screen pictures, stage ladder
    gallery/vsscreen.js VS screen between select and fight
    src/fight_ui.rs  in-fight banners, announcer, HUD atlas, scene camera tables
    src/motion.rs    motion bank codec (exact port of the game's sampler)
    src/export_motion.rs raw curves + experimental glTF clips
    src/fighter_snd.rs fighters' round-move voices and effects
    src/stage_snd.rs stage music and ambient sounds
    src/flyby.rs     stage camera fly-through (section 12)
    src/stage_obj.rs animated stage objects (crowd models, clips, rig motion)
    src/menu.rs      mode select 2DL layouts and help texts
    src/select.rs    character select screen media (IPU background atlas, sound effects, confirm voices)
    src/gallery.rs   embeds gallery/ and serves it (with HTTP Range for video seeking)
    gallery/         index.html, style.css, app.js, viewer3d.js, ps2draw.js (shared PS2 screen renderer), menu.js, select.js (three.js r170)

### Character voice table correction (format 13)

The EE voice table at `0x31cc00` uses 0x28-byte rows: the first 0x14 bytes
reference sample lists; the next 0x14 describe random voice commands. Reading
both halves as separate fighters produced missing or incorrect character lines.
Format 13 corrects this for both supported disc releases.

To refresh only the line tables and voice clips of an existing local pack:

```sh
cargo run --release --example refresh_voices -- /path/to/disc.iso /path/to/pack/assets
```

This preserves the other pack assets. A full conversion also applies the fix.
