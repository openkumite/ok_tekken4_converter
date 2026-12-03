// In-fight PAUSE menu (SLUS-203.28): open / close 0x1a9100, update 0x1a9b60, input 0x1a9450, intro 0x2729b0,
// steady update 0x2708a0, draw 0x2723c8. Everything is pictures from entry 1111 (2DL + 50 TIM2) and the shared
// menu frame of entry 18; the help line is font 6 with the entry 9 messages (ids 0x95..). 640x448 screen space,
// 2DL sprites at px = 320 + X, py = 224 - Y.
import { MenuScreen } from './menu.js';
import { CommandList } from './cmdlist.js';

const SEL = [0.784, 0.376, 0, 0.5], NORM = [0.5, 0.5, 0.5, 0.5];             // 0x2e15c0 / 0x2e15d0
const GREY3 = [0.3137, 0.3137, 0.3137, 0.3], GREY5 = [0.3137, 0.3137, 0.3137, 0.5]; // RETURN row bullet
const DIFF_MED = [0, 0.784, 0, 0.4], DIFF_OTH = [0.781, 0.25, 0, 0.8];       // 0x2e1640 / 0x2e1630
const ARROW = [0.785, 0.375, 0, 0.5];
const YN_SEL = [0.781, 0.376, 0, 0.5], YN_OFF = [0.3137, 0.3137, 0.3137, 0.3];
const DIFF_PIC = [501, 500, 502, 503, 504];                                      // EASY, MEDIUM, HARD, VERY HARD, ULTRA HARD
const PULSE_STEP = Math.PI / 40;
// variant 0 (one side CPU: arcade, story, team) and 2 (two humans, time attack, survival)
const VARIANTS = {
  0: { rows: ['cancel', 'commands', 'difficulty', 'controller', 'return'], bind: {} },
  2: { rows: ['cancel', 'commands', 'controller', 'return'], bind: { 202: 203, 203: 204 } },
};
const HELP = { cancel: 0, commands: 1, difficulty: 2, controller: 7, return: 8 };

export class PauseMenu {
  constructor(menuDoc, textures) {
    this.menu = menuDoc; this.textures = textures;
    this.on = false; this.variant = 0; this.cursor = 0; this.diff = 1;
    this.cmd = new CommandList(this);
    this.ready = this.load();
  }
  async load() {
    const get = async u => (await fetch(u)).json();
    try {
      const [l18, l1111, msgs] = await Promise.all([get(this.menu.layouts['18']), get(this.menu.layouts['1111']), get(this.menu.pause_messages)]);
      this.n18 = new Map(l18.nodes.map(n => [n.id, n]));
      this.n = new Map(l1111.nodes.map(n => [n.id, n]));
      this.messages = msgs;
      if (this.menu.cmdlist_messages) try { this.helpCmd = (await get(this.menu.cmdlist_messages))[3] ?? null; } catch { /* no help line */ }
      for (const n of l18.nodes) this.tex(18, n.image);
      for (const n of l1111.nodes) this.tex(1111, n.image);
      this.font = this.makeFont();
      return true;
    } catch { return false; }
  }
  tex(entry, img) { return this.textures.get(`textures/${String(entry).padStart(4, '0')}_${String(img).padStart(3, '0')}.png`); }
  rows() { return VARIANTS[this.variant].rows; }
  /** START: opens on the first frame (intro counter 0); the cursor is kept unless it was left on RETURN. */
  open(variant = 0, slots = []) {
    if (!this.n) return false;
    this.slots = slots; this.cmd.close();
    this.variant = variant in VARIANTS ? variant : 0;
    if (this.rows()[this.cursor] === 'return' || this.cursor >= this.rows().length) this.cursor = 0;
    this.on = true; this.f = 0; this.phase = 0; this.lock = 2; this.yesno = null;
    this.emit('se', 8); this.emit('duck', true);
    return true;
  }
  close() { if (!this.on) return; this.on = false; this.cmd.close(); this.emit('se', 8); this.emit('duck', false); }
  /** Back from the command list: the pause menu replays its intro (0x272990(1)). */
  reopen() { this.f = 0; }
  emit(k, v) { this.onEvent?.(k, v); }
  step() {
    if (!this.on) return;
    if (this.cmd.on) { this.cmd.step(); return; }
    if (this.f < 17) this.f++;
    if (this.lock > 0) this.lock--;
    this.phase += PULSE_STEP; if (this.phase > Math.PI) this.phase -= 2 * Math.PI;
  }
  input(act) {
    if (!this.on) return;
    if (act === 'start') { if (this.lock <= 0) this.close(); return; }
    if (this.cmd.on) { this.cmd.input(act); return; }
    if (this.f < 17) return;
    const rows = this.rows(), row = rows[this.cursor];
    if (this.yesno != null) {
      if (act === 'left' || act === 'right') { const v = act === 'left'; if (v !== this.yesno) { this.yesno = v; this.emit('se', 11); } }
      else if (act === 'ok') { if (this.yesno) { this.emit('se', 8); this.on = false; this.emit('duck', false); this.emit('quit'); } else { this.yesno = null; this.emit('se', 11); } }
      else if (act === 'up' || act === 'down') { this.yesno = null; this.move(act); }
      return;
    }
    if (act === 'up' || act === 'down') this.move(act);
    else if (row === 'difficulty' && (act === 'left' || act === 'right')) { this.diff = (this.diff + (act === 'right' ? 1 : -1) + 5) % 5; this.emit('se', 8); }
    else if (act === 'ok') {
      if (row === 'cancel') this.close();
      else if (row === 'return') { this.yesno = false; this.emit('se', 11); }
      else if (row === 'commands') { this.emit('se', 8); this.cmd.open(this.slots?.[0] ?? 0, 0); }
      else this.emit('se', 8);   // the CONTROLLER SETUP page is not modelled
    }
  }
  move(act) { const n = this.rows().length; this.cursor = (this.cursor + (act === 'down' ? 1 : n - 1)) % n; this.phase = 0; this.emit('se', 11); }

  // ---------------------------------------------------------------- drawing (0x2723c8)
  sprite(entry, node, o = {}) {
    if (!node) return;
    const M = o.M || node.m, vs = o.verts || node.verts;
    const p = vs.map(v => [320 + v.x * M[0][0] + v.y * M[1][0] + M[3][0], 224 - (v.x * M[0][1] + v.y * M[1][1] + M[3][1])]);
    const [x0, x1] = [Math.min(p[0][0], p[1][0]), Math.max(p[0][0], p[1][0])], [y0, y1] = [Math.min(p[0][1], p[1][1]), Math.max(p[0][1], p[1][1])];
    if (x1 <= x0 || y1 <= y0) return;
    const [u0, u1] = [Math.min(vs[0].u, vs[1].u), Math.max(vs[0].u, vs[1].u)], [v0, v1] = [Math.min(vs[0].v, vs[1].v), Math.max(vs[0].v, vs[1].v)];
    const c = o.color || vs[0].rgba;
    const col = c.slice(0, 3).map(x => Math.min(255, Math.trunc(x * 256)));
    const a = Math.max(0, Math.min(255, Math.trunc(c[3] * 256 * (o.alpha ?? 1)))) / 128;
    this.scr.rect(this.tex(entry, o.image ?? node.image), x0, y0, x1, y1, [u0, v0, u1, v1], node.blend, col, a);
  }
  withM(node, f) { const M = node.m.map(r => r.slice()); f(M); return M; }
  /** A label slot showing another node's picture (0x236848): the slot's rectangle with the source's image and UVs. */
  /** COMMAND LIST frame (0x24cde8 with title 18:6 and box 18:7): dim, flare, mode-coloured bar, line, logo, help box. */
  drawCmdFrame(S, doc) {
    const n18 = this.n18, c = this.cmd.c, k = 1 - c / 6, bar = doc?.bar_colour || [0, 80, 160];
    S.rect(null, 0, 0, 640, 448, null, 'alpha', [0, 0, 0], doc?.dim ?? 0.594);
    for (const id of [2, 3, 4]) { const nd = n18.get(id); if (nd) this.sprite(18, nd, { M: this.withM(nd, M => { M[1][1] *= k; }), color: id === 3 ? [bar[0] / 256, bar[1] / 256, bar[2] / 256, 0.5] : undefined }); }
    if (c === 0) this.sprite(18, n18.get(6));
    const box = n18.get(7); if (box) this.sprite(18, box, { M: this.withM(box, M => { M[1][1] *= k; }) });
    const title = n18.get(5); if (title) this.sprite(18, title, { M: this.withM(title, M => { M[3][0] = -204 * (1 - k) - 72 * k; }) });
  }
  bound(slot) {
    const src = VARIANTS[this.variant].bind[slot], s = this.n.get(slot), b = src != null ? this.n.get(src) : null;
    if (!s || !b) return { node: s };
    return { node: s, image: b.image, verts: s.verts.map((v, i) => ({ ...v, u: b.verts[i].u, v: b.verts[i].v })) };
  }
  draw(S, doc) {
    if (!this.on || !this.n) return;
    this.scr = S;
    if (this.cmd.on) { this.drawCmdFrame(S, doc); this.cmd.draw(S); return; }
    const n = this.n, n18 = this.n18, f = this.f, k = Math.min(f, 6) / 6, rows = this.rows(), N = rows.length, steady = f >= 17;
    const col = (rgb, w) => [rgb[0] / 256, rgb[1] / 256, rgb[2] / 256, w];
    const mode = doc?.mode_colour || [20, 60, 120], bar = doc?.bar_colour || [0, 80, 160];
    // 1. dim (0x24cb90): black, alpha 76/128
    S.rect(null, 0, 0, 640, 448, null, 'alpha', [0, 0, 0], doc?.dim ?? 0.594);
    // 2. flare, header bar, header line (Y scale 0 -> 1 over frames 0..6); 3. logo after the intro
    for (const id of [2, 3, 4]) { const nd = n18.get(id); if (nd) this.sprite(18, nd, { M: this.withM(nd, M => { M[1][1] *= k; }), color: id === 3 ? col(bar, 0.5) : undefined }); }
    if (steady) this.sprite(18, n18.get(6));
    // title slides in (tx -204 -> -68); help box grows (Y scale 0 -> node)
    const title = n.get(5); if (title) this.sprite(1111, title, { M: this.withM(title, M => { M[3][0] = -204 + 136 * k; }) });
    const box = n.get(7); if (box) this.sprite(1111, box, { M: this.withM(box, M => { M[1][1] *= k; }) });
    // 4. rows revealed from frame 6 (row i = floor(N (f - 6) / 10)); separators bottom-up with them
    const shown = f < 6 ? -1 : Math.min(N - 1, Math.floor(N * (f - 6) / 10));
    const sep = i => n.get(100 + i);
    if (steady) {
      const s = sep(this.cursor), hl = n.get(110);
      if (s && hl) this.sprite(1111, hl, { M: this.withM(hl, M => { M[3][1] = s.m[3][1] + 5; }), color: col(mode, 0.3), alpha: (Math.cos(this.phase) + 1) / 2 });
    }
    for (let i = 0; i <= shown; i++) this.sprite(1111, sep(N - 1 - i));
    for (let i = 0; i <= shown; i++) {
      const b = this.bound(200 + i);
      this.sprite(1111, b.node, { image: b.image, verts: b.verts, color: !steady ? [0.5, 0.5, 0.5, 0.5] : i === this.cursor ? SEL : NORM });
    }
    if (steady) {
      // bullets: rows 0, 1 = 400, 401; variant 0 has none on DIFFICULTY (the arrow replaces it while selected);
      // variant 2 moves 403 to node 300's centre for row 2; rows 3, 4 = 402, 403; RETURN is grey
      const bullets = this.variant === 2 ? [[400, 0], [401, 1], [403, 2, n.get(300)], [402, 3]] : [[400, 0], [401, 1], [402, 3], [403, 4]];
      for (const [id, r, at] of bullets) {
        const nd = n.get(id); if (!nd) continue;
        const ret = rows[r] === 'return', sel = r === this.cursor;
        const M = at ? this.withM(nd, M => { M[3][0] = at.m[3][0]; M[3][1] = at.m[3][1]; }) : undefined;
        this.sprite(1111, nd, { M, color: ret ? (sel ? GREY5 : GREY3) : col(mode, sel ? 0.5 : 0.3) });
      }
      if (this.variant === 0) {
        if (rows[this.cursor] === 'difficulty') this.sprite(1111, n.get(300), { color: ARROW });
        const v = n.get(500), src = n.get(DIFF_PIC[this.diff]);
        if (v && src) this.sprite(1111, v, { image: src.image, verts: v.verts.map((q, i) => ({ ...q, u: src.verts[i].u, v: src.verts[i].v })), color: this.diff === 1 ? DIFF_MED : DIFF_OTH });
      }
      // 5. YES / NO on the RETURN row
      if (this.yesno != null) {
        const dy = this.variant === 2 ? -24 : 0;
        for (const [id, yes] of [[1510, true], [1511, false]]) {
          const nd = n.get(id); if (!nd) continue;
          this.sprite(1111, nd, { M: this.withM(nd, M => { M[3][1] += dy; }), color: this.yesno === yes ? YN_SEL : YN_OFF });
        }
      }
      // help line: font 6, colour 7, box (36, 361); shown whole
      const row = rows[this.cursor];
      const id = this.yesno != null ? (this.yesno ? 11 : 10) : row === 'difficulty' ? HELP.difficulty + this.diff : HELP[row];
      if (this.font && this.messages?.[id] != null) this.text(this.messages[id], 36, 361);
    }
  }
}
// the help text uses the mode-select font code (font 6, button icons from entry 6)
for (const k of ['makeFont', 'icon', 'text', 'glyph']) PauseMenu.prototype[k] = MenuScreen.prototype[k];
