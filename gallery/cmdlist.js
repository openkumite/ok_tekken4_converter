// In-fight COMMAND LIST page (SLUS-203.28, 0x1ab240 input, 0x24baa8 update, 0x24c6f0 draw). Rows are the fighter's
// move list block 15 (movelist.rs command_list, written per slot to ui/cmdlist/slot_NN.json, types 0 / 5 / 6 shown).
// Layout: entry 18 after the init 0x249e78 (row pitch 78, row k top = 80 + 78k, 4 rows, list clipped to y 80..391),
// font 6 colour 7 for the texts, the left column counter from entry 18 digit pictures. 640x448 screen space.
import { screen } from './ps2draw.js';

const SHOWN = new Set([0, 5, 6]);
const ROWS = 4, PITCH = 78, TOP = 80, CLIP = [80, 392], STEP_FRAMES = 4;
const P1 = [129, 40, 40], P2 = [40, 40, 129];
const ORANGE = [0.785, 0.375, 0, 0.5];

export class CommandList {
  constructor(menu) { this.m = menu; this.on = false; this.memo = new Map(); }
  async open(slot, side = 0) {
    this.side = side; this.slot = slot;
    let rows = this.memo.get(slot);
    if (!rows) {
      try { rows = (await (await fetch(`ui/cmdlist/slot_${String(slot).padStart(2, '0')}.json`)).json()).filter(r => SHOWN.has(r[2])); } catch { rows = []; }
      this.memo.set(slot, rows);
    }
    this.rows = rows;
    if (this.lastSlot !== slot) { this.sel = 0; this.lastSlot = slot; }   // kept per side until the character changes
    this.top = this.target = Math.max(0, Math.min(this.sel - 1, rows.length - ROWS)); this.row = this.sel - this.top; this.t = 0;
    this.c = 6; this.frames = STEP_FRAMES; this.on = true;
  }
  close() { this.on = false; }
  // cursor row rule (0x24baa8): ends pin rows 0 / R-1; inside, the cursor rides rows 1..R-2 with one row of look-ahead
  select(sel) {
    const n = this.rows.length; if (!n) return false;
    sel = Math.max(0, Math.min(n - 1, sel)); if (sel === this.sel) return false;
    this.sel = sel;
    let row = sel === 0 ? 0 : sel === n - 1 ? ROWS - 1 : (sel > this.target && sel < this.target + ROWS - 1) ? sel - this.target : this.row;
    let top = sel - row;
    if (top < 0) { top = 0; } if (top > Math.max(0, n - ROWS)) top = Math.max(0, n - ROWS);
    this.row = sel - top;
    if (top !== this.target) { this.frames = Math.abs(top - this.target) >= 2 ? 1 : STEP_FRAMES; this.target = top; }
    return true;
  }
  input(act) {
    const busy = this.top !== this.target && Math.abs(this.top - this.target) > 1;
    if (act === 'up' && !busy) { if (this.select(this.sel - 1)) this.m.emit('se', 11); }
    else if (act === 'down' && !busy) { if (this.select(this.sel + 1)) this.m.emit('se', 11); }
    else if (act === 'left') { if (this.select(this.sel - ROWS)) this.m.emit('se', 11); }
    else if (act === 'right') { if (this.select(this.sel + ROWS)) this.m.emit('se', 11); }
    else if (act === 'ok') { this.m.emit('se', 8); this.close(); this.m.reopen(); }
  }
  step() {
    if (!this.on) return;
    if (this.c > 0) this.c--;
    // scroll: one row per STEP_FRAMES (a jump moves one row per frame); down: t 0 -> 1 then top + 1, up: top - 1 then t 1 -> 0
    if (this.top < this.target) { this.t += 1 / this.frames; if (this.t >= 1 - 1e-6) { this.t = 0; this.top++; } }
    else if (this.top > this.target) { if (this.t <= 1e-6) { this.top--; this.t = 1; } this.t -= 1 / this.frames; if (this.t <= 1e-6) this.t = 0; }
  }
  // ---------------------------------------------------------------- drawing
  band(S, x0, y0, x1, y1, rgb, aL, aR) {
    const c = [rgb[0] / 128 * 255, rgb[1] / 128 * 255, rgb[2] / 128 * 255].map(v => Math.min(255, v));
    S.emit(null, screen(x0, y0, x1, y1), null, 'alpha', [128, 128, 128], 1, { vrgba: [[...c, aL * 2], [...c, aR * 2], [...c, aL * 2], [...c, aR * 2]] });
  }
  width(str) {
    const F = this.m.font; let w = 0, best = 0;
    for (let i = 0; i < str.length; i++) {
      const c = str.charCodeAt(i);
      if (c === 0x0a) { best = Math.max(best, w); w = 0; continue; }
      if (c === 0xf0 && i + 1 < str.length) { const ic = this.m.icon(str.charCodeAt(++i)); w += ic ? ic.adv : 0; continue; }
      if (c === 0x03 || c === 0x20) { w += 8; continue; }
      if ((c >= 0x81 && c <= 0x9f) || (c >= 0xe0 && c <= 0xef)) { i++; w += 18; continue; }
      w += F.advance[c] || 0;
    }
    return Math.max(best, w);
  }
  draw(S) {
    const m = this.m, n18 = m.n18, steady = this.c === 0, n = this.rows.length;
    const scrolling = this.top !== this.target || this.t > 0;
    const col = this.side ? P2 : P1;
    // rows: drawn at lerp(P[k-1], P[k], t); one extra row while scrolling; clipped to the list area
    const count = ROWS + (scrolling ? 1 : 0);
    for (let r = 0; r < count; r++) {
      const idx = this.top + r; if (idx >= n && !scrolling) break;
      const y = TOP + PITCH * r - PITCH * this.t;
      if (y + 75 <= CLIP[0] || y >= CLIP[1]) continue;
      const row = this.rows[idx % Math.max(1, n)]; if (!row) continue;
      const sel = !scrolling && r === this.row;
      const clipT = Math.max(y, CLIP[0]), clipB = (yy) => Math.min(yy, CLIP[1]);
      this.band(S, 24, clipT, 176, clipB(y + 52), col, 38, 26);
      this.band(S, 176, clipT, 616, clipB(y + 49), [128, 128, 128], sel ? 51 : 26, sel ? 51 : 26);
      if (y + 23 < CLIP[1]) this.band(S, 176, Math.max(y + 23, CLIP[0]), 616, clipB(y + 52), [128, 128, 128], 26, sel ? 77 : 32);
      if (r < ROWS - 1 && y + 51 >= CLIP[0] && y + 53 <= CLIP[1]) this.band(S, 184, y + 51, 608, y + 53, [205, 255, 255], 51, 51);
      if (!m.font || y < CLIP[0] - 2 || y + 75 > CLIP[1] + 2) continue;
      const [name, cmd, type] = row;
      if (type === 6) { m.text(cmd, 196, y + 2); continue; }   // section header: the command field on line 1
      const wn = this.width(name);
      m.text(name, wn > 414 ? 610 - wn : 196, y + 2);
      // command: right / bottom aligned in (196, y + 27, 400 x 48): ends at x 596, bottom y + 75, 20 px lines
      const lines = cmd.split('\n');
      lines.forEach((ln, j) => { const w = this.width(ln); m.text(ln, 596 - w, y + 75 - 20 * (lines.length - j)); });
    }
    // left column: marker, index / count in 16x19 digit pictures (orange index), leading zeros
    m.sprite(18, n18.get(330), { color: ORANGE });
    const digits = (v, ids, color) => ids.forEach((id, j) => {
      const d = Math.floor(v / [1, 10, 100][j]) % 10, nd = n18.get(id), src = d ? n18.get(350 + d) : null;
      if (nd) m.sprite(18, nd, src ? { image: src.image, verts: nd.verts.map((q, i) => ({ ...q, u: src.verts[i].u, v: src.verts[i].v })), color } : { color });
    });
    digits(Math.min(999, this.sel + 1), [331, 332, 333], ORANGE);
    m.sprite(18, n18.get(337));
    digits(Math.min(999, n), [334, 335, 336]);
    // help line (entry 11 message 3), centred in (24, 400, 592, 24), once the frame intro is over
    if (steady && m.helpCmd != null) {
      const w = this.width(m.helpCmd);
      m.text(m.helpCmd, 24 + ((592 - w) >> 1), 402);
    }
  }
}
