// THEATER (scene 0xd): update 0x213518, draw 0x213930, grid module 0x27f9a8 (grid 0x27e520, right panel 0x27e900,
// ring 0x27efc0), text pages 0x249b50..0x249a68. Layout entry 1113 (2DL) over the entry 18 frame; cells, buttons and
// page sets from theater.rs (ui/theater.json). Movies play through the existing FMV files and subtitles.
// Everything is shown unlocked. 640x448 screen space, 2DL sprites at px = 320 + X, py = 224 - Y.
import { Textures, Screen, runLoop } from './ps2draw.js';
import { MenuScreen } from './menu.js';

const SMOKE = [0.359375, 0.359375, 0.4375, 0.5], BAR = [0.3125, 0.3125, 0.3125, 0.5];   // colour set 0 (scene 13)
const SEL = [0.784, 0.376, 0, 0.5], SEL_DIM = [0.39, 0.1875, 0, 0.5], NORM = [0.5, 0.5, 0.5, 0.5], DIM = [0.25, 0.25, 0.25, 0.5];
const ROW_Y = [96, 120, 144, 168];
const PULSE = Math.PI / 40;
const KEYS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'b0', Space: 'b0', KeyZ: 'b0', KeyX: 'b1', KeyC: 'b2', KeyV: 'b3',
  Digit1: 'b0', Digit2: 'b1', Digit3: 'b2', Digit4: 'b3', Escape: 'back', Backspace: 'back', KeyP: 'start' };

export class TheaterScreen {
  constructor(host, manifest) {
    this.manifest = manifest; this.menu = manifest.menu;
    this.host = host;
    this.scr = new Screen(host); this.canvas = this.scr.canvas;
    this.textures = new Textures();
    this.active = false; this.started = false;
    this.ready = this.load();
    this.onKey = e => this.key(e);
    this.onKeyUp = e => { if (KEYS[e.code] === 'b0') this.held = false; };
    runLoop(this);
  }
  async load() {
    const get = async u => (await fetch(u)).json();
    const [l18, l1113, doc, movies] = await Promise.all([get(this.menu.layouts['18']), get(this.menu.layouts['1113']), get(this.menu.theater), this.menu.movies ? get(this.menu.movies).catch(() => []) : []]);
    this.n18 = new Map(l18.nodes.map(n => [n.id, n])); this.n = new Map(l1113.nodes.map(n => [n.id, n]));
    this.doc = doc; this.movies = new Map(movies.map(m => [m.entry, m]));
    for (const x of l18.nodes) this.tex(18, x.image);
    for (const x of l1113.nodes) this.tex(1113, x.image);
    this.font = this.makeFont();
    const f7 = doc.font7; this.font7 = f7 ? { ...f7, tex: this.textures.get(f7.image) } : null;
  }
  tex(entry, img) { return this.textures.get(`textures/${String(entry).padStart(4, '0')}_${String(img).padStart(3, '0')}.png`); }
  // ---------------------------------------------------------------- audio (SE 8 / 9 / 11, page music and narration)
  async audioInit() {
    if (this.ctx) return;
    this.ctx = new AudioContext(); this.gain = this.ctx.createGain(); this.gain.gain.value = 0.8; this.gain.connect(this.ctx.destination);
    this.se = {};
    const urls = { ...(this.menu.se || {}) };
    await Promise.all(Object.entries(urls).map(async ([id, u]) => { try { this.se[id] = await this.ctx.decodeAudioData(await (await fetch(u)).arrayBuffer()); } catch { } }));
  }
  play(id) { const b = this.se?.[id] ?? this.se?.[8]; if (!b) return; const s = this.ctx.createBufferSource(); s.buffer = b; s.connect(this.gain); s.start(); }
  async stream(url, loop) {
    if (!url) return null;
    try {
      const buf = await this.ctx.decodeAudioData(await (await fetch(url)).arrayBuffer());
      const s = this.ctx.createBufferSource(); s.buffer = buf; s.loop = loop; s.connect(this.gain); s.start(); return s;
    } catch { return null; }
  }
  songUrl(n) { return this.manifest.items.find(i => i.id === 277)?.clips?.find(c => c.file?.endsWith(`song_${String(n).padStart(2, '0')}.ogg`))?.file; }

  // ---------------------------------------------------------------- state
  async start() {
    await this.ready; this.overlay?.remove();
    await this.audioInit(); if (this.ctx.state === 'suspended') await this.ctx.resume();
    this.focus = 'menu'; this.menuRow = 0; this.cell = 8; this.open = 6; this.phase = 0; this.ring = 0; this.breathe = 0;
    this.page = null; this.video = null; this.queue = []; this.started = true;
  }
  setActive(on) {
    this.active = on;
    if (on) { addEventListener('keydown', this.onKey); addEventListener('keyup', this.onKeyUp); this.scr.resize(); }
    else { removeEventListener('keydown', this.onKey); removeEventListener('keyup', this.onKeyUp); this.stopAll(); }
  }
  stopAll() { this.endPage(); this.video?.remove(); this.video = null; this.queue = []; }
  key(e) {
    if (!this.active || e.target.closest?.('input, select, textarea')) return;
    if (!this.started) { if (e.code === 'Enter' || e.code === 'Space') { this.start(); e.preventDefault(); } return; }
    const a = KEYS[e.code]; if (!a) return;
    e.preventDefault();
    if (a === 'b0') { if (this.held && e.repeat) return; this.held = true; }
    this.input(a);
  }
  input(a) {
    if (this.video) { if (a === 'start' || a === 'back' || a.startsWith('b')) this.endVideo(); return; }
    if (this.page) { this.pageInput(a); return; }
    if (this.focus === 'menu') {
      if (a === 'up' || a === 'down') { this.menuRow = (this.menuRow + (a === 'down' ? 1 : 3)) % 4; this.phase = 0; this.play(11); }
      else if ((a === 'b0' || a === 'right') && this.menuRow === 0) { this.focus = 'grid'; this.play(8); }
      else if (a.startsWith('b') || a === 'right') this.play(8);   // MUSIC / REPLAY pages are not modelled; EXIT stays here
      return;
    }
    const cells = this.doc.cells, c = cells[this.cell];
    const nav = { up: 0, down: 1, left: 2, right: 3 }[a];
    if (nav != null) {
      const to = c.nav[nav];
      if (to === 0xff || (a === 'left' && this.cell % 4 === 0 && this.cell < 20)) { this.focus = 'menu'; this.play(8); return; }
      if (to != null && to < cells.length && to !== this.cell) { this.cell = to; this.play(11); }
      return;
    }
    if (a === 'back') { this.focus = 'menu'; this.play(8); return; }
    const k = { b0: 0, b1: 1, b2: 2, b3: 3 }[a]; if (k == null) return;
    if (this.cell >= 20) { this.play(8); this.focus = 'menu'; return; }
    const b = c.buttons[k]; if (!b || b.type === 5) return;
    if (b.type === 3) { this.play(8); return; }        // EMBU: an in-engine demonstration fight (game mode 10), not modelled
    this.play(9);
    this.queue = b.commands.filter(x => x[0] !== 7).map(x => x.slice());
    this.next();
  }
  // command executor 0x210000: 0 / 1 text page set, 2 movie (entry 48 + param)
  /** Runs a command list ([type, param] pairs as in the Theater table) and resolves when it is finished. */
  run(cmds) {
    return new Promise(res => { this.onIdle = res; this.queue = cmds.map(c => c.slice()); this.next(); });
  }
  next() {
    const c = this.queue.shift();
    if (!c) { const f = this.onIdle; this.onIdle = null; f?.(); return; }
    if (c[0] === 0 || c[0] === 1) this.startPage(c[1]);
    else if (c[0] === 2) this.startVideo(48 + c[1]);
    else this.next();
  }
  startVideo(entry) {
    const item = this.manifest.items.find(i => i.id === entry), mv = this.movies.get(entry);
    const files = item?.files || [];
    const v = document.createElement('video');
    Object.assign(v, { autoplay: true, playsInline: true });
    Object.assign(v.style, { position: 'absolute', inset: '0', width: '100%', height: '100%', background: '#000', objectFit: 'contain', zIndex: 4 });
    for (const f of files.filter(f => /\.(mp4|webm)$/.test(f))) { const s = document.createElement('source'); s.src = f; s.type = f.endsWith('webm') ? 'video/webm' : 'video/mp4'; v.append(s); }
    if (mv?.subtitles) { const t = document.createElement('track'); Object.assign(t, { kind: 'subtitles', src: mv.subtitles, srclang: 'en', default: true }); v.append(t); }
    v.addEventListener('ended', () => this.endVideo());
    if (mv?.cut) v.addEventListener('timeupdate', () => { if (v.currentTime >= mv.cut) this.endVideo(); });
    this.host.append(v); this.video = v;
  }
  endVideo() { if (!this.video) return; this.video.pause(); this.video.remove(); this.video = null; this.next(); }

  // ---------------------------------------------------------------- text pages (0x249b50.., timing in frames)
  async startPage(p) {
    const P = this.doc.pages[p]; if (!P) { this.next(); return; }
    let text; try { text = await (await fetch(P.text)).json(); } catch { text = { pages: [] }; }
    for (const f of P.pictures) this.textures.get(f.file);
    this.music = await this.stream(this.songUrl(P.bgm), true);
    this.page = { p, P, text, sub: 0 };
    this.subStart();
  }
  subStart() {
    const g = this.page, T = this.doc.timing;
    const lines = (g.text.pages[g.sub] || '').split('\n');
    // reveal schedule: each non-blank line owns a 150-frame slot; the first blank after text adds 75
    let t = 0, seenText = false, blankDone = false; g.lines = [];
    for (const ln of lines) {
      if (ln.trim()) { g.lines.push({ s: ln, at: t }); t += T.line; seenText = true; blankDone = false; }
      else { g.lines.push({ s: '', at: t }); if (seenText && !blankDone) { t += T.blank; blankDone = true; } }
    }
    g.revealEnd = t; g.r = 0; g.fade = 'in'; g.fk = 0; g.done = -1; g.wait = 0;
    g.voiceOn = false;
    this.voice?.stop?.(); this.voice = null;
  }
  async startVoice() {
    const g = this.page, u = g.P.voice?.[g.sub];
    if (!u) return;
    const s = await this.stream(u, false); if (!s) return;
    this.voice = s; g.voiceOn = true; s.onended = () => { if (this.page === g) g.voiceOn = false; };
  }
  pageInput(a) {
    const g = this.page;
    if (a === 'start' || a === 'back') { this.endPage(); this.next(); return; }   // START skips the whole text set
    if (a === 'b0' && g.done >= 0 && g.fade === null) { g.fade = 'out'; g.fk = 0; }   // circle: next page once the text is out
  }
  endPage() {
    try { this.voice?.stop(); } catch { } try { this.music?.stop(); } catch { }
    this.voice = null; this.music = null; this.page = null;
  }
  stepPage() {
    const g = this.page, T = this.doc.timing;
    if (g.fade === 'in') { if (++g.fk >= T.fade) { g.fade = null; this.startVoice(); } return; }
    if (g.fade === 'out') {
      if (++g.fk >= T.fade) {
        if (g.sub + 1 < g.P.count) { g.sub++; this.subStart(); } else { this.endPage(); this.next(); }
      }
      return;
    }
    g.r += this.held ? T.fast : 1;   // circle held: x20
    if (g.done < 0 && g.r >= g.revealEnd) g.done = 0;
    if (g.done >= 0) {
      g.done++;
      if (!g.voiceOn && ++g.wait >= (g.P.voice?.length ? T.after_voice : T.no_voice)) { g.fade = 'out'; g.fk = 0; }
    }
  }
  text7(str, cx, y, alpha) {
    const F = this.font7; if (!F?.tex?.tex) return;
    let w = 0; for (const ch of str) w += F.advance[ch.charCodeAt(0)] || 0;
    let x = cx - w / 2;
    for (const ch of str) {
      const c = ch.charCodeAt(0);
      if (c !== 0x20 && c >= F.first && c < F.first + F.glyph.length) {
        const g = F.glyph[c - F.first], gx = (g % F.cols) * F.cell, gy = Math.floor(g / F.cols) * F.rows;
        this.scr.rect(F.tex, x, y + (F.yoff[c] || 0), x + F.cell, y + (F.yoff[c] || 0) + F.rows, [gx, gy, gx + F.cell, gy + F.rows], 'alpha', [112, 112, 112], alpha);
      }
      x += F.advance[c] || 0;
    }
  }
  drawPage() {
    const g = this.page, S = this.scr, T = this.doc.timing, L = this.doc.text_layout, pics = g.P.pictures;
    const pic = pics[g.sub];
    if (pic) S.rect(this.textures.get(pic.file), 0, 0, 640, 448, [0, 0, pic.size[0], pic.size[1]], 'alpha', [128, 128, 128], 1);
    if (g.fade !== 'in') g.lines.forEach((ln, i) => {
      if (!ln.s) return;
      const a = Math.max(0, Math.min(1, (g.r - ln.at) / T.line_fade)); if (a > 0) this.text7(ln.s, L.x, L.y + L.pitch * i, a);
    });
    // bottom bar: black 0.5, circle NEXT, START icon SKIP (pictures after the sub-page pictures: circle, NEXT, cross, SKIP)
    S.rect(null, 0, 400, 640, 432, null, 'alpha', [0, 0, 0], 0.5);
    const icon = (k, x, y, a = 1) => { const q = pics[g.P.count + k]; if (q) S.rect(this.textures.get(q.file), x, y, x + q.size[0], y + q.size[1], [0, 0, q.size[0], q.size[1]], 'alpha', [128, 128, 128], a); };
    const nextA = g.done < 0 ? 0.25 : Math.min(1, 0.25 + 0.0375 * g.done);
    icon(0, 403, 404, nextA); icon(1, 429, 404, nextA); icon(3, 557, 404);
    if (this.font) this.text('ðv', 513, 405);
    // fades from / to black over 90 frames
    const k = g.fade === 'in' ? 1 - g.fk / T.fade : g.fade === 'out' ? g.fk / T.fade : 0;
    if (k > 0) S.rect(null, 0, 0, 640, 448, null, 'alpha', [0, 0, 0], k);
  }

  // ---------------------------------------------------------------- 60 Hz update and drawing
  step() {
    if (!this.started) return;
    if (this.page) { this.stepPage(); return; }
    if (this.open > 0) this.open--;
    this.phase += PULSE; if (this.phase > Math.PI) this.phase -= 2 * Math.PI;
    this.ring += Math.PI / 32; this.breathe += Math.PI / 24;
  }
  sprite(entry, node, o = {}) {
    if (!node) return;
    const M = o.M || node.m, vs = o.verts || node.verts, dy = o.dy || 0;
    const p = vs.map(v => [320 + v.x * M[0][0] + v.y * M[1][0] + M[3][0], 224 - (v.x * M[0][1] + v.y * M[1][1] + M[3][1]) + dy]);
    const [x0, x1] = [Math.min(p[0][0], p[1][0]), Math.max(p[0][0], p[1][0])], [y0, y1] = [Math.min(p[0][1], p[1][1]), Math.max(p[0][1], p[1][1])];
    if (x1 <= x0 || y1 <= y0) return;
    const [u0, u1] = [Math.min(vs[0].u, vs[1].u), Math.max(vs[0].u, vs[1].u)], [v0, v1] = [Math.min(vs[0].v, vs[1].v), Math.max(vs[0].v, vs[1].v)];
    const c = o.color || vs[0].rgba;
    const col = c.slice(0, 3).map(x => Math.min(255, Math.trunc(x * 256)));
    const a = Math.max(0, Math.min(255, Math.trunc(c[3] * 256 * (o.alpha ?? 1)))) / 128;
    this.scr.rect(this.tex(entry, o.image ?? node.image), x0, y0, x1, y1, [u0, v0, u1, v1], node.blend, col, a);
  }
  top(node) { const M = node.m, ys = node.verts.map(v => 224 - (v.x * M[0][1] + v.y * M[1][1] + M[3][1])); return Math.min(...ys); }
  withM(node, f) { const M = node.m.map(r => r.slice()); f(M); return M; }
  frame() {
    const n18 = this.n18, k = 1 - this.open / 6;
    this.sprite(18, n18.get(0), { color: SMOKE }); this.sprite(18, n18.get(1), { color: SMOKE });
    for (const id of [2, 3, 4]) { const nd = n18.get(id); if (nd) this.sprite(18, nd, { M: this.withM(nd, M => { M[1][1] *= k; }), color: id === 3 ? BAR : undefined }); }
    if (this.open === 0) this.sprite(18, n18.get(6));
    const t = this.n.get(5); if (t) this.sprite(1113, t, { M: this.withM(t, M => { M[3][0] = M[3][0] * k - 204 * (1 - k); }) });
  }
  leftMenu() {
    const n = this.n, focused = this.focus === 'menu', pulse = (Math.cos(this.phase) + 1) / 2;
    for (let r = 0; r < 4; r++) {
      this.sprite(1113, n.get(1010 + r));
      this.sprite(1113, n.get(1020 + r), { color: r === this.menuRow ? (focused ? SEL : SEL_DIM) : (focused ? NORM : DIM) });
    }
    if (focused) {
      const sep = n.get(1010 + this.menuRow), hl = n.get(1000), ar = n.get(1001);
      if (sep && hl) this.sprite(1113, hl, { M: this.withM(hl, M => { M[3][1] = sep.m[3][1] + 5; }), alpha: 0.3 + 0.7 * pulse });
      if (sep && ar && this.menuRow !== 3) this.sprite(1113, ar, { M: this.withM(ar, M => { M[3][1] = sep.m[3][1] + 10; }) });
    }
    this.sprite(1113, n.get(2051), { alpha: this.menuRow === 3 ? 2 : 1 });
  }
  grid() {
    const n = this.n, focused = this.focus === 'grid', cells = this.doc.cells;
    const dim = focused ? 1 : 0.5;
    for (let c = 0; c < 20; c++) {
      this.sprite(1113, n.get(100 + c), { alpha: dim });
      const col = !focused ? [0.25, 0.25, 0.25, 0.5] : c === this.cell && c !== 8 ? [0.656, 0.656, 0.656, 0.5] : NORM;
      this.sprite(1113, n.get(120 + c), { color: col });
    }
    this.sprite(1113, n.get(1060)); this.sprite(1113, n.get(1061), { color: this.cell >= 20 && focused ? SEL : NORM });
    // cursor ring: rotating 80x80 arcs, breathing 8 px (0x27efc0), only on fighter cells while the grid is focused
    if (focused && this.cell < 20) {
      const ring = n.get(160), cx = 236 + 56 * (this.cell % 4), cy = 118 + 57 * Math.floor(this.cell / 4), r = 40 + 4 * Math.sin(this.breathe);
      const cs = Math.cos(this.ring), sn = Math.sin(this.ring), pt = (x, y) => [cx + x * cs - y * sn, cy + x * sn + y * cs];
      const q = [pt(-r, -r), pt(r, -r), pt(-r, r), pt(r, r)].map(([x, y]) => [x - 320, (y - 224) / 0.93333334, 686.2423095703125]);
      if (ring) this.scr.emit(this.tex(1113, ring.image), q, [0, 0, 80, 80], 'additive', [128, 64, 64], 1);
    }
    // right panel: the cursor fighter's picture and the 4 button rows of the cell
    if (this.cell >= 20) return;
    const pic = n.get(120 + this.cell), panel = n.get(203);
    this.sprite(1113, n.get(202), { alpha: dim });
    if (pic && panel) this.sprite(1113, panel, { image: pic.image, verts: panel.verts.map((v, i) => ({ ...v, u: pic.verts[i].u, v: pic.verts[i].v })), alpha: dim });
    const cell = cells[this.cell], openings = this.cell === 8;
    let pro = 0, epi = 0;
    cell.buttons.forEach((b, r) => {
      if (b.type === 5) return;
      const y = ROW_Y[r], at = id => { const nd = n.get(id); if (nd) this.sprite(1113, nd, { dy: y - this.top(nd), alpha: dim }); };
      at(1030 + r);
      if (openings) { at(1040 + r); if (r >= 2) at(1050 + r); return; }
      if (b.type === 0) { at(pro ? 2034 : 2030); at(1054 + pro); pro++; }
      else if (b.type === 1) { at(epi ? 2035 : 2031); at(1056 + epi); epi++; }
    });
  }
  draw() {
    if (!this.started || !this.n) { this.scr.hide(); return; }
    this.scr.begin();
    if (this.page) this.drawPage();
    else if (!this.video) { this.frame(); this.leftMenu(); if (this.menuRow === 0) this.grid(); }
    this.scr.end();
  }
  status() {
    if (!this.started) return 'Not started';
    if (this.video) return 'Movie';
    if (this.page) return `Text page ${this.page.sub + 1} / ${this.page.P.count}`;
    return this.focus === 'menu' ? ['MOVIE', 'MUSIC', 'REPLAY', 'EXIT'][this.menuRow] : `Cell ${this.cell}`;
  }
}
for (const k of ['makeFont', 'icon', 'text', 'glyph']) TheaterScreen.prototype[k] = MenuScreen.prototype[k];
