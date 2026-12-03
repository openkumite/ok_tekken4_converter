// MODE SELECT (scene 2, the main menu), rebuilt from the game code (SLUS-203.28).
// Layout comes from the game's 2DL files (entry 18 = shared menu frame, entry 1110 = this screen), parsed by
// the converter (menu.rs). The draw logic follows 0x24cc60 / 0x24cde8 (frame), 0x27d310 (list), 0x27d8b0
// (difficulty prompt), 0x27c550 (preview pictures); input follows substate 7 of the scene update 0x1e0aa0.
// The 2DL sprites are orthographic and 1:1: px = 320 + X, py = 224 - Y (0x235a50 divides only z).
import { Textures, Screen, runLoop } from './ps2draw.js';

// item table 0x30d4c8: name, game mode kind, needs 2 pads, help message (entry 7), separator / label / bullet / picture node ids
const ITEMS = [
  ['STORY BATTLE', 2, 0, 0, 100, 200, 400, 500],
  ['ARCADE', 0, 0, 1, 101, 201, 401, 501],
  ['VS BATTLE', 3, 1, 3, 102, 202, 402, 502],
  ['TEAM BATTLE', 4, 0, 4, 103, 203, 403, 503],
  ['SURVIVAL', 6, 0, 5, 104, 204, 404, 504],
  ['PRACTICE', 7, 0, 6, 105, 205, 405, 505],
  ['TRAINING', 8, 0, 7, 106, 206, 406, 506],
  ['TEKKEN FORCE', 9, 0, 8, 107, 207, 407, 507],
  ['OPTIONS', 11, 0, 9, 108, 208, 408, 508],
  ['THEATER', 12, 0, 10, 109, 209, 409, 509],   // only listed once save byte +0x75 is set (0x1e0968)
  ['TIME ATTACK', 5, 0, 2, -1, 211, -1, 511],     // reached with right on ARCADE
];
const SEL_COLOR = [0.784, 0.376, 0, 0.5];      // 0x32d8f0 (200,96,0)
const NORM_COLOR = [0.5, 0.5, 0.5, 0.5];        // 0x32d900
const DIM_BULLET = 0.6, TWO_PAD_DIM = 0.4;      // gp-0x6bfc, gp-0x6c00
const SMOKE = [0.359375, 0.359375, 0.4375, 0.5], BAR = [0.3125, 0.3125, 0.3125, 0.5];   // 0x329c70 set 0 (scene 2)
// difficulty rows 0x32d910: separator, 3 pips, label
const DIFF_ROWS = [[1010, 1020, 1021, 1022, 1001], [1011, 1023, 1024, 1025, 1002], [1012, 1026, 1027, 1028, 1003], [1013, 1029, 1030, 1031, 1004], [1014, 1032, 1033, 1034, 1005]];
const DIFF_NAMES = ['Easy', 'Medium', 'Hard', 'Very Hard', 'Ultra Hard'];
const PULSE_STEP = 0.07853981852531433;          // pi/40 per frame (gp-0x70ec)
const ease8 = k => (1 - Math.cos(Math.PI * k / 8)) / 2;

export class MenuScreen {
  constructor(host, manifest) {
    this.menu = manifest.menu;
    this.scr = new Screen(host);
    this.canvas = this.scr.canvas;
    this.textures = new Textures();
    this.opts = { theater: false, pads: 2, fresh: false, idle: true };
    this.volume = 0.8;
    this.active = false; this.started = false;
    this.ready = this.load();
    this.onKey = e => this.key(e);
    this.canvas.addEventListener('pointerdown', e => this.pointer(e));
    this.canvas.addEventListener('pointermove', e => this.hover(e));
    runLoop(this);
  }
  async load() {
    const get = async u => (await fetch(u)).json();
    const [l18, l1110, msgs] = await Promise.all([get(this.menu.layouts['18']), get(this.menu.layouts['1110']), get(this.menu.messages)]);
    this.n18 = new Map(l18.nodes.map(n => [n.id, n]));
    this.n1110 = new Map(l1110.nodes.map(n => [n.id, n]));
    this.messages = msgs;
    for (const n of l18.nodes) this.tex(18, n.image);
    for (const n of l1110.nodes) this.tex(1110, n.image);
    this.font = this.makeFont();
  }
  tex(entry, img) { return this.textures.get(`textures/${String(entry).padStart(4, '0')}_${String(img).padStart(3, '0')}.png`); }

  // ---------- audio ----------
  async audioInit() {
    if (this.ctx) return;
    const ctx = this.ctx = new AudioContext();
    this.gain = ctx.createGain(); this.gain.gain.value = this.volume; this.gain.connect(ctx.destination);
    this.se = {};
    await Promise.all(Object.entries(this.menu.se || {}).map(async ([id, url]) => {
      try { this.se[id] = await ctx.decodeAudioData(await (await fetch(url)).arrayBuffer()); } catch {}
    }));
  }
  play(id) {
    const b = this.se?.[id]; if (!b || !this.ctx) return;
    const s = this.ctx.createBufferSource(); s.buffer = b; s.connect(this.gain); s.start();
  }
  setVolume(v) { this.volume = v; if (this.gain) this.gain.gain.value = v; }

  // ---------- state ----------
  items() { return ITEMS.filter(it => this.opts.theater || it[0] !== 'THEATER'); }
  enter(mode) {
    // 0x24cdd8: open counter 6; 0x27ce18: delay counters 2i; pulse reset; input ignored 15 frames
    this.mode = mode; this.open = 6; this.frame = 0; this.fresh = true; this.phase = 0; this.lock = 15; this.idle = 0; this.fade = -1; this.leave = -1;
  }
  reset() {
    this.cursor = 0; this.diff = 1;
    this.pics = new Map([[0, { st: 'shown' }]]);
    this.enter(this.opts.fresh ? 'difficulty' : 'list');
  }
  async start() {
    await this.ready;
    this.overlay?.remove();
    await this.audioInit();
    if (this.ctx.state === 'suspended') await this.ctx.resume();
    this.reset();
    this.started = true;
  }
  restart() { if (!this.started) return this.start(); this.reset(); }
  setOption(k, v) {
    this.opts[k] = v;
    if (k === 'theater' && this.started) { this.cursor = 0; this.pics = new Map([[0, { st: 'shown' }]]); this.enter('list'); }
    if (k === 'fresh' && this.started) this.reset();
  }
  setActive(on) {
    this.active = on;
    if (on) { window.addEventListener('keydown', this.onKey); this.scr.resize(); } else window.removeEventListener('keydown', this.onKey);
  }

  // cursor change (substate 7, 0x1e0d64): old picture dims out, new one slides in (0x27c550)
  moveTo(c) {
    const items = this.items(), n = items.length, prev = this.cursor;
    if (c === prev) return;
    let dir;
    if (prev < c) dir = prev === 0 && c === n - 2 ? 'up' : prev === 1 && c === n - 1 ? 'right' : 'down';
    else dir = prev === n - 2 && c === 0 ? 'down' : prev === n - 1 && c === 1 ? 'left' : prev === n - 1 && c === 2 ? 'down' : 'up';
    this.pics.set(prev, { st: 'out', k: 0 });
    this.pics.set(c, { st: 'in', k: 0, dir });
    this.cursor = c; this.phase = 0; this.idle = 0;
    this.play(11);
    this.onChange?.();
  }
  input(act) {
    if (!this.started || this.lock > 0 || this.leave >= 0 || this.fade >= 0) return;
    this.idle = 0;
    if (this.mode === 'difficulty') {
      if (act === 'up' || act === 'down') { this.diff = (this.diff + (act === 'down' ? 1 : -1) + 5) % 5; this.phase = 0; this.play(11); this.onChange?.(); }
      if (act === 'ok') { this.play(8); this.cursor = 0; this.pics = new Map([[0, { st: 'shown' }]]); this.enter('list'); this.onChange?.(); }
      return;
    }
    const items = this.items(), n = items.length;
    if (act === 'up' || act === 'down') {
      let c = this.cursor === n - 1 ? 1 : this.cursor, d = act === 'down' ? 1 : -1;
      c = (c + d + (n - 1)) % (n - 1);
      if (items[c][2] && this.opts.pads < 2) c = (c + d + (n - 1)) % (n - 1);   // VS BATTLE needs 2 controllers
      this.moveTo(c);
    } else if (act === 'right' && this.cursor === 1) this.moveTo(n - 1);
    else if (act === 'left' && this.cursor === n - 1) this.moveTo(1);
    else if (act === 'ok') {
      const it = items[this.cursor];
      if (it[2] && this.opts.pads < 2) return;
      this.play(it[0] === 'OPTIONS' || it[0] === 'THEATER' ? 8 : 10);
      this.leave = 0;
    }
  }
  key(e) {
    if (!this.active || e.target.closest?.('input[type=search], input[type=text], input[type=range], select, textarea')) return;
    if (!this.started) { if (e.code === 'Enter' || e.code === 'Space') { this.start(); e.preventDefault(); } return; }
    const map = { ArrowUp: 'up', KeyW: 'up', ArrowDown: 'down', KeyS: 'down', ArrowLeft: 'left', KeyA: 'left', ArrowRight: 'right', KeyD: 'right',
      Enter: 'ok', Space: 'ok', KeyX: 'ok', KeyZ: 'ok', KeyC: 'ok', KeyV: 'ok' };
    const a = map[e.code]; if (!a) return;
    e.preventDefault(); this.input(a);
  }
  rowAt(e) {
    const [x, y] = this.scr.toScreen(e);
    if (this.mode === 'difficulty') { const r = Math.floor((y - 152) / 24); return x >= 168 && x < 472 && r >= 0 && r < 5 ? { diff: r } : null; }
    const items = this.items(), r = Math.floor((y - 80) / 24);
    if (x < 32 || x >= 608 || r < 0 || r > items.length - 2) return null;
    if (r === 1 && x >= 176 && x < 436) return { item: items.length - 1 };
    return { item: r };
  }
  pointer(e) {
    if (!this.started) { this.start(); return; }
    const h = this.rowAt(e); if (!h) return;
    if (h.diff != null) { if (h.diff === this.diff) this.input('ok'); else if (this.lock <= 0) { this.diff = h.diff; this.phase = 0; this.play(11); this.onChange?.(); } return; }
    if (h.item === this.cursor) this.input('ok');
    else if (this.lock <= 0 && this.leave < 0 && this.fade < 0 && !(this.items()[h.item][2] && this.opts.pads < 2)) this.moveTo(h.item);
  }
  hover(e) { this.canvas.style.cursor = this.started && this.rowAt(e) ? 'pointer' : 'default'; }

  // ---------- 60 Hz update ----------
  step() {
    if (!this.started) return;
    // per-draw counters of the game (0x24cf44 open counter, 0x27d6fc delay counters); the first frame after entering is drawn at 0
    if (this.fresh) this.fresh = false; else { if (this.open > 0) this.open--; this.frame++; }
    this.phase += PULSE_STEP; if (this.phase > Math.PI) this.phase -= 2 * Math.PI;
    if (this.lock > 0) this.lock--;
    for (const [i, p] of this.pics) {
      p.k++;
      if (p.st === 'out' && p.k > 8) this.pics.delete(i);
      if (p.st === 'in' && p.k >= (p.dir === 'left' || p.dir === 'right' ? 8 : 10)) this.pics.set(i, { st: 'shown' });
    }
    if (this.leave >= 0 && ++this.leave === 30) { const it = this.items()[this.cursor]; this.onConfirm?.(it[0], it[1]); this.leave = -1; this.enter(this.mode); }
    // 0x1e1044: 481 idle frames -> fade to black over 60 frames -> back to the title
    if (this.opts.idle && this.mode === 'list' && this.fade < 0 && ++this.idle > 480) this.fade = 0;
    if (this.fade >= 0 && ++this.fade > 60 + 30) { this.fade = -1; this.reset(); }
  }

  // ---------- drawing ----------
  sprite(entry, node, o = {}) {
    if (!node) return;
    const M = o.M || node.m, vs = o.verts || node.verts, dy = o.camDy || 0;
    const p = vs.map(v => [320 + v.x * M[0][0] + v.y * M[1][0] + M[3][0], 224 - (v.x * M[0][1] + v.y * M[1][1] + M[3][1] + dy)]);
    const [x0, x1] = [Math.min(p[0][0], p[1][0]), Math.max(p[0][0], p[1][0])], [y0, y1] = [Math.min(p[0][1], p[1][1]), Math.max(p[0][1], p[1][1])];
    if (x1 <= x0 || y1 <= y0) return;
    const [u0, u1] = [Math.min(vs[0].u, vs[1].u), Math.max(vs[0].u, vs[1].u)], [v0, v1] = [Math.min(vs[0].v, vs[1].v), Math.max(vs[0].v, vs[1].v)];
    const c = o.color || vs[0].rgba;
    const col = c.slice(0, 3).map(x => Math.min(255, Math.trunc(x * 256)));
    const a = Math.max(0, Math.min(255, Math.trunc(c[3] * 256 * (o.alpha ?? 1)))) / 128;
    this.scr.rect(this.tex(entry, node.image), x0, y0, x1, y1, [u0, v0, u1, v1], node.blend, col, a);
  }
  withM(node, f) { const M = node.m.map(r => r.slice()); f(M); return M; }
  frameLayers() {
    // 0x24cc60 smoke, 0x24cde8 bars and logo; the open counter scales the bars and the help box vertically and slides the title in
    const f22 = this.open / 6, f21 = 1 - f22, n18 = this.n18, n = this.n1110;
    this.sprite(18, n18.get(0), { color: SMOKE });
    this.sprite(18, n18.get(1), { color: SMOKE });
    for (const id of [2, 3, 4, 6]) {
      const node = n18.get(id); if (!node) continue;
      if (id === 6) { if (this.open === 0) this.sprite(18, node); continue; }
      this.sprite(18, node, { M: this.withM(node, M => { M[1][1] *= f21; }), color: id === 3 ? BAR : undefined });
    }
    const box = n.get(7); if (box) this.sprite(1110, box, { M: this.withM(box, M => { M[1][1] *= f21; }) });
    const title = n.get(5); if (title) this.sprite(1110, title, { M: this.withM(title, M => { M[3][0] = M[3][0] * f21 - 204 * f22; }) });
  }
  pulse() { return (Math.cos(this.phase) + 1) / 2; }
  picture(it, p) {
    const node = this.n1110.get(it[7]); if (!node) return;
    let du = 0, dv = 0, alpha = 1;
    if (p.st === 'out') alpha = p.k <= 1 ? 1 : 1 - (p.k - 1) / 16;
    if (p.st === 'in') {
      const horiz = p.dir === 'left' || p.dir === 'right', full = horiz ? 216 : 142;
      let off = full;
      if (p.k === 0) return;
      if (p.k > 2) off = horiz ? (p.k >= 8 ? 0 : full * (1 - ease8(p.k - 2))) : full * (1 - ease8(Math.min(8, p.k - 2)));
      if (p.dir === 'down') dv = off; if (p.dir === 'up') dv = -off;
      if (p.dir === 'right') du = off; if (p.dir === 'left') du = -off;
    }
    // edges and UVs move together (0x27cb90..0x27cd00)
    const [a, b] = node.verts;
    let x0 = a.x, y0 = a.y, x1 = b.x, y1 = b.y, u0 = a.u, v0 = a.v, u1 = b.u, v1 = b.v;
    if (du > 0) { x0 += du; u1 -= du; } if (du < 0) { x1 += du; u0 -= du; }
    if (dv > 0) { y1 -= dv; v0 -= dv; } if (dv < 0) { y0 -= dv; v1 -= dv; }
    this.sprite(1110, node, { verts: [{ ...a, x: x0, y: y0, u: u0, v: v0 }, { ...b, x: x1, y: y1, u: u1, v: v1 }], alpha });
  }
  listLayers() {
    const items = this.items(), n = items.length, nm = this.n1110, fr = this.frame;
    const cnt = i => (i >= 0 && i < 11 ? 2 * i - fr : 1);
    const row = this.cursor === n - 1 ? 1 : this.cursor;
    const hl = nm.get(110);
    if (hl) this.sprite(1110, hl, { M: this.withM(hl, M => { M[3][1] = 124 - 24 * row; }), alpha: this.pulse() });
    items.forEach((it, i) => {
      const dim = it[2] && this.opts.pads < 2;
      if (it[4] >= 0 && cnt(n - (i + 2)) <= 0) this.sprite(1110, nm.get(it[4]));
      if (it[6] >= 0 && cnt(n - 2) <= 0) this.sprite(1110, nm.get(it[6]), { alpha: dim ? TWO_PAD_DIM : i === row ? 1 : DIM_BULLET });
      if (it[5] >= 0 && cnt(it[5] === 211 ? 1 : 0) <= 0) this.sprite(1110, nm.get(it[5]), { alpha: dim ? TWO_PAD_DIM : 1, color: i === this.cursor ? SEL_COLOR : NORM_COLOR });
      if (it[5] === 201 && cnt(1) <= 0) {
        this.sprite(1110, nm.get(210));
        this.sprite(1110, nm.get(410), { color: i === row ? SEL_COLOR : NORM_COLOR });
      }
      if (i === 0) {
        this.sprite(1110, nm.get(512));
        // outgoing pictures sit behind (z -200) the incoming one
        for (const [k, p] of this.pics) if (p.st === 'out' && items[k]) this.picture(items[k], p);
        for (const [k, p] of this.pics) if (p.st !== 'out' && items[k]) this.picture(items[k], p);
      }
    });
    this.sprite(1110, nm.get(510));
    if ([...Array(11).keys()].every(i => cnt(i) <= 0)) this.text(this.messages[items[this.cursor][3]] || '', 36, 338);
  }
  difficultyLayers() {
    const nm = this.n1110, fr = this.frame, cnt = i => 2 * i - fr, dy = 448;   // 0x27d9dc: view ty - 448
    const hl = nm.get(1015);
    if (hl) this.sprite(1110, hl, { M: this.withM(hl, M => { M[3][1] = -396 - 24 * this.diff; }), camDy: dy, alpha: this.pulse() });
    this.sprite(1110, nm.get(1000), { camDy: dy });
    DIFF_ROWS.forEach((r, i) => {
      if (cnt(4 - i) <= 0) this.sprite(1110, nm.get(r[0]), { camDy: dy });
      if (cnt(4) <= 0) for (let k = 0; k < 3; k++) this.sprite(1110, nm.get(r[1 + k]), { camDy: dy, alpha: i === this.diff ? 1 : 0.6 });
      if (cnt(i) <= 0) this.sprite(1110, nm.get(r[4]), { camDy: dy, color: i === this.diff ? SEL_COLOR : NORM_COLOR });
    });
    if ([...Array(11).keys()].every(i => cnt(i) <= 0)) this.text(this.messages[11 + this.diff] || '', 36, 338);
  }

  // ---------- help text: font 6 (ELF 0x2bd100), colour 7, box pen rules of 0x234ca8 / 0x2350e0 ----------
  makeFont() {
    const f = this.menu.font;
    if (!f) return null;
    for (let k = 0; k < 5; k++) this.tex(f.icons_entry, k);
    return { ...f, tex: this.textures.get(f.image), color: f.colours[7] };
  }
  // icon code (0xF0 xx) -> list of [picture, u, v, w, h] layers plus advance and draw offsets (0x1dc7e8)
  icon(code) {
    const S = this.font.icon_sizes;
    const t = code >= 0x54 && code <= 0x63 ? 0 : (code >= 0x40 && code <= 0x4f) || code === 0x74 || code === 0x75 ? 1 : code >= 0x64 && code <= 0x67 ? 2 : code === 0x76 ? 3 : code === 0x77 ? 4 : -1;
    if (t < 0) return null;
    const [adv, h, uw, vh, uo, vo] = S[t];
    const cut = (pic, sub) => [pic, uo ? uo / 16 : (sub & 3) * uw, vo ? vo / 16 : (sub >> 2) * vh, uw, vh];
    let layers;
    if (code <= 0x4f) layers = [cut(0, code - 0x40)];
    else if (code === 0x54) layers = [cut(1, 0)];
    else if (code <= 0x63) layers = [cut(1, 0), cut(2, code - 0x55)];   // button cluster with the lit buttons on top
    else if (code <= 0x67) layers = [cut(3, code - 0x64)];
    else layers = [cut(4, code - 0x74)];
    return { layers, adv, dx: 1 - ((uw - adv) >> 1), dy: -2 + ((vh - h) >> 1) };
  }
  text(msg, x0, y0) {
    const F = this.font; if (!F || !F.tex.tex) return;
    const col = F.color;
    let y = y0;
    for (const line of msg.split('\n')) {
      let x = x0, drew = false;
      for (let i = 0; i < line.length; i++) {
        const c = line.charCodeAt(i);
        if (c === 0xf0 && i + 1 < line.length) {
          const ic = this.icon(line.charCodeAt(++i));
          if (ic) {
            for (const [pic, u, v, w, h] of ic.layers) this.scr.rect(this.tex(F.icons_entry, pic), x + ic.dx, y + ic.dy, x + ic.dx + w, y + ic.dy + h, [u, v, u + w, v + h], 'alpha', [128, 128, 128], 1);
            x += ic.adv;
          }
          drew = true; continue;
        }
        if (c === 0x03 || c === 0x20) { x += 8; continue; }
        if ((c >= 0x81 && c <= 0x9f) || (c >= 0xe0 && c <= 0xef)) {   // Shift-JIS pair: advance 18 (only 0x81A1, a filled square, is used here)
          const lo = line.charCodeAt(++i);
          const sj = c === 0x81 ? { 0xa1: 151, 0x99: 149, 0x60: 147 }[lo] : undefined;   // 0x1ec9d4 via 0x30f9d0 / 0x32dcb0
          if (sj != null) this.glyph(sj, x, y, col);
          x += 18; drew = true; continue;
        }
        const g = c >= F.first && c < F.first + F.glyph.length ? F.glyph[c - F.first] : 0;
        this.glyph(g, x, y + (F.yoff[c] || 0), col);
        x += F.advance[c] || 0; drew = true;
      }
      if (drew) y += F.line_pitch;   // lines with no content do not move the pen
    }
  }
  glyph(g, x, y, col) {
    const F = this.font, gx = (g % F.cols) * F.cell, gy = Math.floor(g / F.cols) * F.cell;
    this.scr.rect(F.tex, x, y, x + F.cell, y + F.cell, [gx, gy, gx + F.cell, gy + F.cell], 'alpha', col, 1);
  }
  draw() {
    if (!this.started || !this.n1110) { this.scr.hide(); return; }
    this.scr.begin();
    this.frameLayers();
    if (this.mode === 'difficulty') this.difficultyLayers(); else this.listLayers();
    if (this.fade >= 0) this.scr.rect(null, 0, 0, 640, 448, null, 'alpha', [0, 0, 0], Math.min(1, this.fade / 60));
    this.scr.end();
  }
  status() {
    if (!this.started) return 'Not started';
    if (this.mode === 'difficulty') return `SET GAME DIFFICULTY: ${DIFF_NAMES[this.diff]}`;
    return this.items()[this.cursor][0];
  }
}
