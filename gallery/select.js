// Character select screen (scene 6), rebuilt from the game code.
// Geometry, draw order, timings and sounds follow the EE routines named below (SLUS-203.28):
//   projection 0x1d5ee0, object matrices 0x1d5a20 (Rz,Ry,Rx) / 0x1d5bf0.. (Rx,Ry,Rz), sincos 0x1d4c60,
//   per-frame draw 0x1f7288 with queue flush order 0x1f76d0, update 0x1e4a68, navigation 0x1e3928.
import { FOC, ASP, screen, Textures, Screen, runLoop } from './ps2draw.js';

const HALF_PI = 1.5707963705062866;
const CO = [2.601886990305502e-06, -0.00019807413627859205, 0.008333025500178337, -0.16666656732559204];
const DEG = Math.PI / 180;

// 0x1d4c60: the sine sign is wrong for |a| > pi; the 2P portrait relies on it (acts as a mirror of 1P).
function sincos(a) {
  const neg = a < 0, t = neg ? a + HALF_PI : HALF_PI - a, t2 = t * t;
  const c = t * (1 + t2 * (CO[3] + t2 * (CO[2] + t2 * (CO[1] + t2 * CO[0]))));
  const s = Math.sqrt(Math.max(0, 1 - c * c));
  return [neg ? -s : s, c];
}
// row-vector 4x4 matrices (v' = v M), stored row-major
const eye = () => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
function mul(A, B) {
  const C = new Array(16).fill(0);
  for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) for (let k = 0; k < 4; k++) C[i * 4 + j] += A[i * 4 + k] * B[k * 4 + j];
  return C;
}
const Rx = a => { const [s, c] = sincos(a), M = eye(); M[5] = c; M[6] = s; M[9] = -s; M[10] = c; return M; };
const Ry = a => { const [s, c] = sincos(a), M = eye(); M[0] = c; M[2] = -s; M[8] = s; M[10] = c; return M; };
const Rz = a => { const [s, c] = sincos(a), M = eye(); M[0] = c; M[1] = s; M[4] = -s; M[5] = c; return M; };
const T = (x, y, z) => { const M = eye(); M[12] = x; M[13] = y; M[14] = z; return M; };
const objZYX = (r, p) => mul(mul(mul(Rz(r[2]), Ry(r[1])), Rx(r[0])), T(...p));
const objXYZ = (r, p) => mul(mul(mul(Rx(r[0]), Ry(r[1])), Rz(r[2])), T(...p));
const xf = (M, v) => [0, 1, 2].map(j => v[0] * M[j] + v[1] * M[4 + j] + v[2] * M[8 + j] + M[12 + j]);
// 0x1f22c8: a w x h quad (TL, TR, BL, BR); at Z = FOC it is exactly w x h pixels
const quad = (w, h) => { const hw = w / 2, hh = h / ASP / 2; return [[-hw, -hh, 0], [hw, -hh, 0], [-hw, hh, 0], [hw, hh, 0]]; };
const project = v => [320 + FOC * v[0] / v[2], 224 + FOC * ASP * v[1] / v[2]];
const ease = (k, n) => (1 - Math.cos(Math.PI * Math.min(Math.max(k, 0), n) / n)) / 2;

// ---- tables (0x30f078 cells, 0x30e100 slots, 0x329f30 image index, 0x32a0c0 tint) ----
const GRID = objZYX([-0.327239990234375, 0, 0], [0, -13, 742]);
const CELL_BLOCK = [11, 6, 4, 10, 15, 7, 17, 2, 21, 14, 0, 9, 5, 16, 8, 12, 13, 3, 1, 18];
const NB = [[16, 4, 3, 1], [17, 5, 0, 2], [18, 6, 1, 3], [19, 7, 2, 0], [0, 8, 7, 5], [1, 9, 4, 6], [2, 10, 5, 7], [3, 11, 6, 4], [4, 12, 11, 9], [5, 13, 8, 10],
  [6, 14, 9, 11], [7, 15, 10, 8], [8, 16, 15, 13], [9, 17, 12, 14], [10, 18, 13, 15], [11, 19, 14, 12], [12, 0, 19, 17], [13, 1, 16, 18], [14, 2, 17, 19], [15, 3, 18, 16]];
const BLOCK_ROSTER = { 11: 10, 6: 4, 4: 20, 10: 7, 15: 21, 7: 19, 17: 1, 2: 14, 14: 8, 0: 18, 9: 6, 5: 17, 16: 0, 8: 3, 12: 2, 13: 5, 3: 9, 1: 12, 18: 15 };
const ROSTER_IMG = [16, 17, 12, 8, 6, 13, 9, 10, 14, 3, 11, 19, 1, 15, 2, 18, 18, 5, 0, 7, 4, 20, 21, 22, 23];
const NAMES = ['Steve Fox', 'Craig Marduk', 'Bryan Fury', 'Christie Monteiro', 'Hwoarang', 'Heihachi Mishima', 'Jin Kazama', 'Julia Chang', 'Kazuya Mishima', 'King', 'Kuma', 'Panda', 'Marshall Law', 'Lee Chaolan', 'Lei Wulong', 'Combot', 'Combot', 'Nina Williams', 'Paul Phoenix', 'Ling Xiaoyu', 'Yoshimitsu', 'Violet', 'Eddy Gordo', 'Miharu Hirano', 'Force'];
const TINT = [[150, 20, 16], [154, 154, 0], [26, 103, 171], [10, 142, 101], [0, 112, 30], [130, 15, 129], [18, 10, 240], [200, 22, 130], [121, 91, 0], [164, 19, 26], [172, 54, 6], [146, 146, 21], [114, 145, 192], [128, 128, 128], [225, 30, 24], [90, 0, 220], [15, 30, 175], [39, 97, 13], [57, 120, 0], [146, 146, 21], [90, 0, 220], [121, 91, 0], [200, 22, 130], [128, 128, 128], [225, 30, 24], [57, 120, 0], [114, 145, 192], [128, 128, 128]];
// second costume by button (0x30ef50): Kuma -> Panda, Violet -> Lee, Xiaoyu -> Miharu, Christie -> Eddy
const ALT = { 10: 11, 21: 13, 19: 23, 3: 22 };
const RANDOM_CELL = 8;
const cellRoster = c => BLOCK_ROSTER[CELL_BLOCK[c]];
const cellPos = i => [(i % 4) * 55 - 82.5, Math.floor(i / 4) * 60 - 120, 0];
const ROULETTE = CELL_BLOCK.map((_, c) => cellRoster(c)).filter(r => r != null);
const RING_COL = [[192, 64, 64], [64, 64, 192]];
const BOX = [[-152, -15, 15], [152, -15, 15], [-152, -15, -15], [152, -15, -15], [-152, 15, 15], [152, 15, 15], [-152, 15, -15], [152, 15, -15]];
const FACES = [[0, 1, 4, 5], [4, 5, 6, 7], [0, 1, 2, 3], [0, 2, 4, 6], [3, 1, 7, 5], [2, 3, 6, 7]];
const PLATE = [[-92, -11.5, -15], [92, -11.5, -15], [-92, 11.5, -15], [92, 11.5, -15]];
const SHADOW = [[-228, 46, 22.5], [228, 46, 22.5], [-228, 46, -22.5], [228, 46, -22.5]];
const GLOSS = [[-152, 46, 22.5], [152, 46, 22.5], [-152, 46, -22.5], [152, 46, -22.5]];
const BAR_YAW = 0.3926900029182434;


// VS STAGE SELECT panel (scene 6, picker = the port in 0x357d64, the previous match's loser; P1 for the first match
// here). Pictures entry 113 (0 glow, 1..22 previews, 23..34 names, 35..37 area letters A..C, 38 left / right arrow,
// 39 up / down arrow). Table 0x310060 (0x14 bytes per stage): area letter x, name picture, preview per area.
// The list is 0..9, STATUE, HON-MARU, RANDOM (cursor starts on RANDOM, area 0).
const STAGE_TAB = { 0: [72, 23, [1, 2, 3]], 1: [80, 24, [4, 5, 6]], 2: [56, 25, [7, 8, 9]], 3: [0, 26, [10]], 4: [80, 27, [11, 12, 13]],
  5: [72, 28, [14, 15]], 6: [0, 29, [16]], 7: [0, 30, [17]], 8: [0, 31, [18]], 9: [0, 32, [19]], 10: [64, 33, [20, 21]], 16: [0, 34, [22]] };
const STAGE_LIST = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16, -1];
// screen quads (TL, TR, BL, BR) of the panel parts, projected from the 3D panel (rotation (-0.27, +-0.344, +-0.074) at
// (-+232, 155, 770)); the area letter is shown for AIRPORT's x = 72 and moved along the name's top edge for others
const PANEL = {
  1: { glow: [[39.3, 277.2], [229.1, 298.7], [2.7, 403.7], [198.9, 442.0]], preview: [[41.9, 280.0], [226.1, 301.2], [6.8, 401.7], [197.0, 438.5]],
    name: [[44.5, 384.4], [165.2, 405.9], [39.0, 404.1], [160.4, 427.3]], letter: [[146.7, 399.6], [172.4, 404.2], [140.4, 426.5], [166.3, 431.5]],
    left: [[14.3, 311.5], [46.2, 315.8], [-0.7, 362.4], [31.6, 367.9]], right: [[200.8, 336.9], [240.7, 342.4], [188.2, 394.4], [228.7, 401.3]],
    up: [[119.9, 278.8], [143.4, 281.4], [116.0, 294.1], [139.6, 296.8]], down: [[86.0, 410.9], [110.3, 415.4], [81.7, 427.7], [106.0, 432.6]] },
  2: { glow: [[410.9, 298.7], [600.7, 277.2], [441.1, 442.0], [637.3, 403.7]], preview: [[413.9, 301.2], [598.1, 280.0], [443.0, 438.5], [633.2, 401.7]],
    name: [[474.8, 405.9], [595.5, 384.4], [479.6, 427.3], [601.0, 404.1]], letter: [[577.8, 384.7], [600.4, 380.7], [584.6, 410.1], [607.3, 405.7]],
    left: [[399.3, 342.4], [439.2, 336.9], [411.3, 401.3], [451.8, 394.4]], right: [[593.8, 315.8], [625.7, 311.5], [608.4, 367.9], [640.7, 362.4]],
    up: [[496.6, 281.4], [520.1, 278.8], [500.4, 296.8], [524.0, 294.1]], down: [[529.7, 415.4], [554.0, 410.9], [534.0, 432.6], [558.3, 427.7]] },
};
const lerp2 = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
// part of a quad: u in [u0, u1] across, v in [v0, v1] down (bilinear)
const subQuad = (q, u0, u1, v0, v1) => [[u0, v0], [u1, v0], [u0, v1], [u1, v1]].map(([u, v]) => lerp2(lerp2(q[0], q[1], u), lerp2(q[2], q[3], u), v));
const toView = q => q.map(([x, y]) => [x - 320, (y - 224) / ASP, FOC]);

export class SelectScreen {
  constructor(host, manifest) {
    this.host = host;
    this.sel = manifest.select || null;
    const song = manifest.items.flatMap(it => it.clips || []).find(c => c.song === (this.sel?.music?.song ?? 0));
    this.music = song ? { file: song.file, loop: song.loop_start || 0 } : null;
    this.scr = new Screen(host);
    this.textures = new Textures();
    this.timerOn = true; this.volume = 0.8;
    this.keys = { p1: { up: 'KeyW', down: 'KeyS', left: 'KeyA', right: 'KeyD', ok: 'KeyF', alt: 'KeyG', back: 'KeyR' },
                  p2: { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', ok: 'Enter', alt: 'ShiftRight', back: 'Backspace' } };
    // timer digits: system font sheet, DATA.BIN entry 2 sub-file 0 (6 columns of 60x61 cells, index c - 0x20; 0x1ef7f0)
    this.digits = this.textures.get('textures/0002_000.png');
    // preload everything the screen can show (the random roulette swaps portraits every 3 frames)
    for (let n = 0; n < 15; n++) this.image(`110:${n}`);
    for (let n = 0; n < 28; n++) this.image(`118:${n}`);
    for (let n = 0; n < 27; n++) this.image(`112:${n}`);
    for (let n = 0; n < 24; n++) this.image(`111:${n}`);
    this.image('bg');
    this.reset(true);
    this.onKey = e => this.key(e);
    this.active = false; this.started = false;
    runLoop(this);
    this.canvas = this.scr.canvas;
    this.canvas.addEventListener('pointerdown', e => this.pointer(e));
    this.canvas.addEventListener('contextmenu', e => e.preventDefault());
  }

  // ---------- assets ----------
  image(key) {
    const [e, n] = key.split(':');
    return this.textures.get(key === 'bg' ? this.sel?.background?.file : `textures/${e.padStart(4, '0')}_${n.padStart(3, '0')}.png`);
  }
  async audioInit() {
    if (this.ctx) return;
    const ctx = this.ctx = new AudioContext();
    this.master = ctx.createGain(); this.master.gain.value = this.volume; this.master.connect(ctx.destination);
    this.sfxGain = ctx.createGain(); this.sfxGain.connect(this.master);
    this.musicGain = ctx.createGain(); this.musicGain.gain.value = 0.7; this.musicGain.connect(this.master);
    const load = async url => { try { return await ctx.decodeAudioData(await (await fetch(url)).arrayBuffer()); } catch { return null; } };
    this.buf = {};
    const s = this.sel || {};
    [this.buf.move, this.buf.confirm] = await Promise.all([load(s.se?.move), load(s.se?.confirm)]);
    this.voiceBuf = new Map();
    (s.voices || []).forEach((v, r) => v && load(v).then(b => b && this.voiceBuf.set(r, b)));
    if (this.music) this.musicBuf = await load(this.music.file);
  }
  play(buf, gain = 1) {
    if (!buf || !this.ctx) return;
    const src = this.ctx.createBufferSource(); src.buffer = buf;
    const g = this.ctx.createGain(); g.gain.value = gain; src.connect(g).connect(this.sfxGain); src.start();
  }
  startMusic() {
    if (!this.musicBuf || this.musicSrc) return;
    const src = this.musicSrc = this.ctx.createBufferSource();
    src.buffer = this.musicBuf; src.loop = true; src.loopStart = this.music.loop; src.loopEnd = this.musicBuf.duration;
    src.connect(this.musicGain); src.start();
  }
  stopMusic() { try { this.musicSrc?.stop(); } catch {} this.musicSrc = null; }
  setVolume(v) { this.volume = v; if (this.master) this.master.gain.value = v; }
  setMusic(on) { this.musicOn = on; if (!on) this.stopMusic(); else if (this.started && this.active) this.startMusic(); }

  // ---------- state ----------
  reset(first) {
    this.f = 0; this.exit = -1; this.black = 0; this.bothSince = -1;
    this.panel = null;   // VS stage panel state while the picker chooses
    for (let k = 0; k < 40; k++) this.image(`113:${k}`);
    this.timer = 1800;
    const prev = this.p;
    this.p = [0, 1].map(i => ({
      i, cell: prev ? prev[i].cell : [9, 10][i], confirmed: false, chosen: null, flash: -1,
      ringRot: i ? 60 * DEG : 0, ringPhase: 0, roulette: 0,
      portrait: null, portraitOld: null, pk: 12,      // shown image index, previous one, crossfade frame
      bar: null, barOld: null, bk: 12, barStarted: false,
    }));
    if (first) this.f = 0;
  }
  shownRoster(pl) {
    if (pl.confirmed) return pl.chosen;
    if (pl.cell === RANDOM_CELL) return ROULETTE[pl.roulette % ROULETTE.length];
    return cellRoster(pl.cell);
  }
  setPortrait(pl, img, instant) {
    if (pl.portrait === img) return;
    if (instant) { pl.portrait = img; pl.portraitOld = null; pl.pk = 12; return; }
    pl.portraitOld = pl.portrait; pl.portrait = img; pl.pk = 0;
  }
  setBar(pl, idx, instant) {
    if (pl.bar === idx) return;
    if (instant) { pl.bar = idx; pl.barOld = null; pl.bk = 12; return; }
    pl.barOld = pl.bar; pl.bar = idx; pl.bk = 0;
  }
  move(pl, dir) {
    if (pl.confirmed || this.f < 36 || this.exit >= 0) return;
    pl.cell = NB[pl.cell][dir];
    this.play(this.buf?.move);
    if (pl.cell === RANDOM_CELL) { this.setPortrait(pl, ROSTER_IMG[ROULETTE[pl.roulette % ROULETTE.length]], true); this.setBar(pl, null, false); }
    else { const img = ROSTER_IMG[cellRoster(pl.cell)]; this.setPortrait(pl, img, false); this.setBar(pl, img, false); }
  }
  confirm(pl, alt) {
    if (pl.confirmed || this.f < 36 || this.exit >= 0) return;
    let r = this.shownRoster(pl);
    if (alt && ALT[r] != null) r = ALT[r];
    pl.confirmed = true; pl.chosen = r; pl.flash = 0;
    this.play(this.buf?.confirm);
    this.play(this.voiceBuf?.get(r), 1);
    this.setPortrait(pl, ROSTER_IMG[r], pl.cell === RANDOM_CELL);
    this.setBar(pl, ROSTER_IMG[r], true);
    this.onChange?.();
  }
  cancel(pl) {
    if (!pl.confirmed || this.exit >= 0 || this.bothSince >= 0) return;
    pl.confirmed = false; pl.chosen = null; pl.flash = -1;
    this.play(this.buf?.confirm);
    const r = this.shownRoster(pl);
    this.setPortrait(pl, ROSTER_IMG[r], pl.cell === RANDOM_CELL);
    this.setBar(pl, pl.cell === RANDOM_CELL ? null : ROSTER_IMG[r], true);
    this.onChange?.();
  }
  key(e) {
    if (!this.active) return;
    if (e.target.closest?.('input[type=search], input[type=text], input[type=range], select, textarea')) return;
    if (!this.started) { if (e.code === 'Enter' || e.code === 'Space') { this.start(); e.preventDefault(); } return; }
    for (const [n, pl] of [[0, this.p[0]], [1, this.p[1]]]) {
      const k = this.keys[n ? 'p2' : 'p1'];
      if (this.stageSelect && n === this.picker && pl.confirmed && this.exit < 0 && this.panelKey(e.code, k)) { e.preventDefault(); return; }
      const dir = [k.up, k.down, k.left, k.right].indexOf(e.code);
      if (dir >= 0) { this.move(pl, dir); e.preventDefault(); return; }
      if (e.code === k.ok) { this.confirm(pl, n === 1 && e.shiftKey); e.preventDefault(); return; }
      if (e.code === k.alt) { this.confirm(pl, true); e.preventDefault(); return; }
      if (e.code === k.back) { this.cancel(pl); e.preventDefault(); return; }
    }
  }
  // ---------- VS stage panel (input: left / right stage with wrap, up / down area without wrap, SE 8; confirm SE 9) ----------
  get picker() { return 0; }
  panelKey(code, k) {
    const P = this.panel;
    if (!P) { if (code === k.ok) { this.panel = { i: STAGE_LIST.length - 1, area: 0, done: false, wipe: null, roul: 0, T: 0 }; this.play(this.buf?.confirm); return true; } return false; }
    if (P.done) return code === k.ok || code === k.back;
    if (code === k.back) { this.panel = null; this.play(this.buf?.confirm); return true; }
    const id = STAGE_LIST[P.i], tab = STAGE_TAB[id];
    const dir = [k.up, k.down, k.left, k.right].indexOf(code);
    if (dir === 2 || dir === 3) {
      const from = this.panelPreview();
      P.i = (P.i + (dir === 3 ? 1 : STAGE_LIST.length - 1)) % STAGE_LIST.length; P.area = 0;
      if (from != null && STAGE_LIST[P.i] >= 0) P.wipe = { from, k: 0, dir: dir === 3 ? 'left' : 'right' }; else P.wipe = null;
      this.play(this.buf?.move); return true;
    }
    if ((dir === 0 || dir === 1) && id >= 0 && tab[2].length > 1) {
      const a = P.area + (dir === 1 ? 1 : -1);
      if (a < 0 || a >= tab[2].length) return true;
      const from = this.panelPreview(); P.area = a; P.wipe = { from, k: 0, dir: dir === 1 ? 'up' : 'down' };
      this.play(this.buf?.move); return true;
    }
    if (code === k.ok) {
      // RANDOM: whatever the roulette shows on this frame, area random 0..n-1
      if (id < 0) { const real = STAGE_LIST.slice(0, -1), s = real[P.roul % real.length]; P.i = STAGE_LIST.indexOf(s); P.area = Math.floor(Math.random() * STAGE_TAB[s][2].length); P.random = true; }
      P.done = true; P.wipe = null; this.play(this.buf?.confirm); this.onChange?.(); return true;
    }
    return false;
  }
  panelStage() { const P = this.panel; if (!P) return null; const id = STAGE_LIST[P.i]; return id < 0 ? null : { id, area: P.area }; }
  panelPreview() {
    const P = this.panel; if (!P) return null;
    let id = STAGE_LIST[P.i];
    if (id < 0) { const real = STAGE_LIST.slice(0, -1); id = real[P.roul % real.length]; return STAGE_TAB[id][2][0]; }
    return STAGE_TAB[id][2][P.area] ?? STAGE_TAB[id][2][0];
  }
  stepPanel() {
    const P = this.panel; if (!P) return;
    P.tick = (P.tick || 0) + 1;
    if (!P.done) { P.T++; if (P.tick % 3 === 0) P.roul++; }   // the RANDOM roulette steps every 3 frames
    if (P.wipe && ++P.wipe.k >= 12) P.wipe = null;
  }
  drawPanel(alpha) {
    const P = this.panel; if (!P) return;
    const Q = PANEL[this.picker + 1], id = STAGE_LIST[P.i], real = STAGE_LIST.slice(0, -1);
    const shown = id < 0 ? real[P.roul % real.length] : id, tab = STAGE_TAB[shown];
    const pic = k => `113:${k}`;
    this.emit(pic(0), toView(Q.glow), [0, 0, 256, 150], 'additive', [128, 128, 128], alpha);
    const prev = this.panelPreview();
    this.emit(pic(prev), toView(Q.preview), [0, 0, 250, 144], 'alpha', [128, 128, 128], alpha);
    // 12-frame wipe: the old preview slides off over the new one (cosine ease), cropped with its UVs
    if (P.wipe) {
      const t = (1 - Math.cos(Math.PI * P.wipe.k / 12)) / 2, d = P.wipe.dir;
      let u0 = 0, u1 = 1, v0 = 0, v1 = 1;
      if (d === 'left') u1 = 1 - t; else if (d === 'right') u0 = t; else if (d === 'up') v1 = 1 - t; else v0 = t;
      const sq = d === 'left' ? subQuad(Q.preview, 0, 1 - t, 0, 1) : d === 'right' ? subQuad(Q.preview, t, 1, 0, 1) : d === 'up' ? subQuad(Q.preview, 0, 1, 0, 1 - t) : subQuad(Q.preview, 0, 1, t, 1);
      const uv = d === 'left' ? [250 * t, 0, 250, 144] : d === 'right' ? [0, 0, 250 * (1 - t), 144] : d === 'up' ? [0, 144 * t, 250, 144] : [0, 0, 250, 144 * (1 - t)];
      this.emit(pic(P.wipe.from), toView(sq), uv, 'alpha', [128, 128, 128], alpha);
    }
    if (!P.wipe) {
      this.emit(pic(tab[1]), toView(Q.name), [0, 0, 160, 22], 'alpha', [128, 128, 128], alpha);
      if (id >= 0 && tab[2].length > 1) {
        const n = Q.name, dx = [(n[1][0] - n[0][0]) / 160, (n[1][1] - n[0][1]) / 160], s = tab[0] - 72;
        this.emit(pic(35 + P.area), toView(Q.letter.map(([x, y]) => [x + dx[0] * s, y + dx[1] * s])), [0, 0, 32, 28], 'alpha', [128, 128, 128], alpha);
      }
    }
    // arrows pulse 1 + sin(T) over 32 frames (up / down in opposite phase); frozen once confirmed
    const T = 2 * Math.PI * P.T / 32, a1 = Math.min(1, (1 + Math.sin(T)) / 2 + 0.25) * alpha, a2 = Math.min(1, (1 - Math.sin(T)) / 2 + 0.25) * alpha;
    this.emit(pic(38), toView(Q.left), [0, 0, 48, 61], 'additive', [128, 128, 128], a1);
    this.emit(pic(38), toView(Q.right), [0, 0, 48, 61], 'additive', [128, 128, 128], a1, { flipU: true });
    if (id >= 0 && tab[2].length > 1) {
      this.emit(pic(39), toView(Q.up), [0, 0, 32, 18], 'additive', [128, 128, 128], a2, { flipV: true });
      this.emit(pic(39), toView(Q.down), [0, 0, 32, 18], 'additive', [128, 128, 128], a2);
    }
  }
  pointer(e) {
    if (!this.started) { this.start(); return; }
    const r = this.canvas.getBoundingClientRect();
    const sx = (e.clientX - r.left) / r.width * 640, sy = (e.clientY - r.top) / r.height * 448;
    const pl = this.p[e.button === 2 ? 1 : 0];
    for (let c = 0; c < 20; c++) {
      const q = this.tileQuad(c, 54, 56, 1).map(project);
      const [x0, x1] = [Math.min(q[0][0], q[2][0]), Math.max(q[1][0], q[3][0])], [y0, y1] = [q[0][1], q[2][1]];
      if (sx < x0 || sx > x1 || sy < y0 || sy > y1) continue;
      if (pl.confirmed) { this.cancel(pl); return; }
      if (pl.cell === c) { this.confirm(pl, e.shiftKey); return; }
      // a click jumps straight to the tile (the game only steps with the d-pad)
      if (this.f < 36 || this.exit >= 0) return;
      pl.cell = c; this.play(this.buf?.move);
      if (c === RANDOM_CELL) { this.setPortrait(pl, ROSTER_IMG[ROULETTE[pl.roulette % ROULETTE.length]], true); this.setBar(pl, null, false); }
      else { const img = ROSTER_IMG[cellRoster(c)]; this.setPortrait(pl, img, false); this.setBar(pl, img, false); }
      return;
    }
  }
  async start() {
    this.started = true;
    this.overlay?.remove();
    await this.audioInit();
    if (this.ctx.state === 'suspended') await this.ctx.resume();
    this.reset(false);
    if (this.musicOn !== false) { this.stopMusic(); this.startMusic(); }
  }
  restart() { if (!this.started) return this.start(); this.reset(false); this.stopMusic(); if (this.musicOn !== false) this.startMusic(); }
  setActive(on) {
    this.active = on;
    if (on) { window.addEventListener('keydown', this.onKey); this.resize(); if (this.started && this.musicOn !== false) this.startMusic(); }
    else { window.removeEventListener('keydown', this.onKey); this.stopMusic(); }
  }
  resize() { this.scr.resize(); }

  // ---------- 60 Hz update (0x1e4a68 run state) ----------
  step() {
    if (!this.started) return;
    const f = this.f;
    for (const pl of this.p) {
      pl.ringRot += 5.625 * DEG; if (pl.ringRot > Math.PI) pl.ringRot -= 2 * Math.PI;
      pl.ringPhase += 7.5 * DEG;
      if (pl.flash >= 0 && ++pl.flash > 60) pl.flash = -1;
      if (pl.pk < 12) pl.pk++;
      if (pl.bk < 12) pl.bk++;
      // random cell: roulette steps every 3 frames (0x1e36b8), no crossfade
      if (!pl.confirmed && pl.cell === RANDOM_CELL && (f + pl.i) % 3 === 0) { pl.roulette++; this.setPortrait(pl, ROSTER_IMG[ROULETTE[pl.roulette % ROULETTE.length]], true); }
    }
    if (f === 30) for (const pl of this.p) { pl.portrait = null; this.setPortrait(pl, ROSTER_IMG[this.shownRoster(pl)], false); }
    if (f === 24) for (const pl of this.p) { if (pl.cell !== RANDOM_CELL) this.setBar(pl, ROSTER_IMG[this.shownRoster(pl)], false); }
    if (f >= 36 && this.exit < 0 && this.timerOn) {
      if (this.p.some(pl => !pl.confirmed)) this.timer = Math.max(0, this.timer - 1);
      if (this.timer < 60) for (const pl of this.p) if (!pl.confirmed) this.confirm(pl, false);
    }
    this.stepPanel();
    if (this.exit < 0 && this.p.every(pl => pl.confirmed) && (!this.stageSelect || this.panel?.done)) {
      if (this.bothSince < 0) this.bothSince = f;
      if (f - this.bothSince >= 60) this.exit = 0;
    }
    if (this.exit >= 0) {
      this.exit++;
      // 47-frame fade to black (0x1f7288), then the fight scene takes over (VS screen, stage, round 1)
      if (this.exit === 47 && this.onDone) { this.onDone(this.p.map(pl => ({ roster: pl.chosen ?? this.shownRoster(pl), name: NAMES[pl.chosen ?? this.shownRoster(pl)] })), this.panelStage()); }
      if (this.exit > 47 + 40) { this.reset(false); }
    }
    this.f++;
  }

  // ---------- drawing ----------
  emit(img, verts, uv, blend, color, alpha, opt) {
    this.scr.emit(img ? (typeof img === 'string' ? this.image(img) : img) : null, verts, uv, blend, color, alpha, opt);
  }
  sprite(img, cx, cy, w, h, blend, alpha = 1, color, uv, opt) {
    this.emit(img, screen(cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2), uv, blend, color, alpha, opt);
  }
  tileQuad(c, w, h, s) { const M = mul(T(...cellPos(c)), GRID); return quad(w * s, h * s).map(v => xf(M, v)); }

  draw() {
    if (!this.started) { this.scr.hide(); return; }
    this.scr.begin();
    const f = this.f, ex = this.exit, exE = ex >= 0 ? ease(ex, 30) : 0, fadeOut = 1 - exE;
    const s = this.sel?.background;
    // background movie (0x1fea70): 240x176 scaled 2.664 about (320,224); brightness fades in; zooms in on exit
    if (s) {
      const bg = this.image('bg');
      if (bg.tex) {
        const n = Math.floor(f / (60 / s.fps)) % s.frames, cx = n % s.cols, cy = Math.floor(n / s.cols);
        const b = 128 * ease(f, 30);
        const scale = ex >= 0 ? 2.664 + 0.125 * ex : 2.664;
        this.sprite(bg, 320, 224, s.width * scale, s.height * scale, 'opaque', 1, [b, b, b], [cx * s.width + 0.5, cy * s.height + 0.5, (cx + 1) * s.width - 0.5, (cy + 1) * s.height - 0.5]);
      }
    }
    const drop = 160 * exE;
    // 0: gradient strip, transparent top to black, 640x64 at y 295
    this.emit(null, screen(0, 263 + drop, 640, 327 + drop), null, 'alpha', [128, 128, 128], 1, { vrgba: [[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 255], [0, 0, 0, 255]] });
    // 1: floor band 110:5
    this.sprite('110:5', 320, 371 + drop, 640, 154, 'opaque', 1, undefined, [0, 0, 640, 154]);
    // 2: portraits
    for (const pl of this.p) {
      const side = pl.i ? 1 : -1;
      let x = 207 * side, z = 750, frameA = 1;
      if (f < 30) { const e = ease(f, 30); x = 207 * side * e; z = 1250 - 500 * e; frameA = ease(f + 1, 30); }
      if (ex >= 0) x = side * (207 + 320 * exE);
      const M = objZYX([0, pl.i ? -3.534282684326172 : -BAR_YAW, 0], [x, -43, z]);
      const verts = quad(244, 306).map(v => xf(M, v));
      const drawP = (img, a) => {
        if (img == null || a <= 0) return;
        let key = img, flipU = false;
        if (pl.i === 1 && { 14: 24, 18: 25, 12: 26 }[img] != null) { key = { 14: 24, 18: 25, 12: 26 }[img]; flipU = true; }
        this.emit(`118:${key}`, verts, [0.5, 0.5, 244, 306], 'alpha', [128, 128, 128], a, { flipU });
      };
      if (f >= 30) {
        const k = pl.pk;
        drawP(pl.portraitOld, (Math.cos(15 * DEG * k) + 1) / 2);
        drawP(pl.portrait, k >= 12 ? 1 : (Math.cos(15 * DEG * k + Math.PI) + 1) / 2);
      }
      const tint = f >= 30 && pl.portrait != null ? TINT[pl.portrait] : [128, 128, 128];
      this.emit('118:27', verts, [0.5, 0.5, 244, 306], 'additive', tint, frameA);
    }
    // 3: tiles (frame 112:26 additive, fighter alpha); intro scale 2 -> 1 from frame 20
    const tk = f - 20, tScale = tk < 0 ? 2 : 2 - ease(tk, 16), tAlpha = (tk < 0 ? 0 : ease(tk, 16)) * fadeOut;
    if (tk >= 0) for (let c = 0; c < 20; c++) {
      this.emit('112:26', this.tileQuad(c, 54, 56, tScale), [0.5, 0.5, 54, 56], 'additive', [128, 128, 128], tAlpha);
      const r = cellRoster(c), img = r == null ? 25 : ROSTER_IMG[r];
      let col = this.p.some(pl => pl.cell === c && !pl.confirmed) ? 168 : 128;
      for (const pl of this.p) if (pl.cell === c && pl.flash >= 0) col = Math.min(255, 128 + 128 * (Math.cos(3 * DEG * pl.flash) + 1) / 2);
      this.emit(`112:${img}`, this.tileQuad(c, 48, 50, tScale), [0.5, 0.5, 48, 50], 'alpha', [col, col, col], tAlpha);
    }
    // 4: cursor rings, then name bars
    const ringsOn = f >= 36 && ex < 0;
    if (ringsOn) for (const pl of this.p) {
      if (pl.confirmed) continue;
      const size = 72 + 4 * (Math.sin(pl.ringPhase) - 1);
      const M = mul(objZYX([0, 0, pl.ringRot], cellPos(pl.cell)), GRID);
      this.emit('110:0', quad(size, size).map(v => xf(M, v)), [0.5, 0.5, 72, 72], 'additive', RING_COL[pl.i], 1);
    }
    const plates = [];
    if (f >= 24) for (const pl of this.p) {
      const side = pl.i ? -1 : 1;
      const bars = [];
      const e = ease(pl.bk, 12);
      if (pl.barOld != null && pl.bk < 12) bars.push([pl.barOld, BAR_YAW + 30 * DEG * e, 1 - e]);
      if (pl.bar != null) bars.push([pl.bar, pl.bk < 12 ? BAR_YAW - 30 * DEG * (1 - e) : BAR_YAW, pl.bk < 12 ? e : 1]);
      for (const [idx, yaw, a0] of bars) {
        const a = a0 * fadeOut, tint = TINT[idx];
        const M = mul(T(228 * side, 0, 0), objXYZ([0.04908699914813042, yaw * side, 0], [-432 * side, 172, 800]));
        FACES.forEach((fc, n) => this.emit(n === 0 || n === 5 ? '110:10' : '110:11', fc.map(k => xf(M, BOX[k])), [0.5, 0.5, 303, 38], 'alpha', tint, a));
        this.emit('110:12', GLOSS.map(v => xf(M, v)), [0.5, 0.5, 303, 38], 'alpha', tint, 0.3 * a);
        this.emit('110:13', SHADOW.map(v => xf(M, v)), [0.5, 0.5, 166, 44], 'alpha', [128, 128, 128], 0.75 * a);
        plates.push([idx, M, a]);
      }
    }
    // 5: name plates 111:n
    for (const [idx, M, a] of plates) this.emit(`111:${idx}`, PLATE.map(v => xf(M, v)), [0.5, 0.5, 183, 22], 'alpha', [128, 128, 128], a);
    // 7: HUD (2D sprites)
    if (ringsOn) for (const pl of this.p) {
      if (pl.confirmed) continue;
      const c = project(xf(mul(T(...cellPos(pl.cell)), GRID), [0, 0, 0]));
      this.sprite(`110:${8 + pl.i}`, c[0], c[1] + (pl.i ? 22 : -22), 40, 19, 'alpha', 1, undefined, [0, 0, 40, 19]);
    }
    const hud = f >= 14 ? ease(f - 14, 30) * fadeOut : 0;
    if (hud > 0) {
      this.sprite('110:4', 320, 75, 640, 151, 'additive', 0.7 * hud, undefined, [0, 0, 640, 151]);
      this.sprite('110:7', 320, 28, 408, 55, 'additive', hud, undefined, [0, 0, 408, 55]);
      this.sprite('110:6', 320, 28, 640, 56, 'additive', hud, undefined, [0, 0, 16, 56]);
    }
    if (this.timerOn) {
      const ps = ease(f, 30);
      if (ps > 0) this.sprite('110:13', 320, 416, 168 * ps, 45 * ps, 'alpha', fadeOut, undefined, [0, 0, 168, 45]);
      if (f >= 30) {
        const v = Math.min(99, Math.floor(this.timer / 60)), ds = [Math.floor(v / 10), v % 10];
        ds.forEach((d, k) => {
          const x = 268 + 52 * k, i = 0x30 + d - 0x20, cu = (i % 6) * 60, cv = Math.floor(i / 6) * 61, uv = [cu, cv, cu + 60, cv + 61];
          this.emit(this.digits, screen(x, 356, x + 60, 417), uv, 'alpha', [128, 128, 128], fadeOut);
          this.emit(this.digits, screen(x, 416, x + 60, 477), uv, 'alpha', [128, 128, 128], 0.35 * fadeOut, { flipV: true });
        });
      }
    }
    if (this.stageSelect) this.drawPanel(ex >= 0 ? Math.max(0, 1 - ex / 30) : 1);
    // exit: fade to black over 47 frames (0x250c78)
    if (ex >= 0) this.emit(null, screen(0, 0, 640, 448), null, 'alpha', [0, 0, 0], Math.min(1, ex / 47));
    this.scr.end();
  }
  status() {
    return this.p.map(pl => {
      const r = this.shownRoster(pl);
      return { player: pl.i + 1, cell: pl.cell, fighter: pl.cell === RANDOM_CELL && !pl.confirmed ? 'Random' : NAMES[r], confirmed: pl.confirmed };
    });
  }
}
