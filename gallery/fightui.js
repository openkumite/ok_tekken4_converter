// In-fight 2D layer over the stage view (fight_ui.rs): round banners in the big glyph font, the announcer and
// their timelines. Steps at the game's 60 Hz; text objects follow 0x1efd20 / 0x1effa8 (in 8 frames, hold, out 8).
import { Screen, Textures, point } from './ps2draw.js';
import { PauseMenu } from './pause.js';

export class FightUI {
  constructor(host) {
    this.layer = document.createElement('div');
    this.layer.className = 'fight-ui';
    Object.assign(this.layer.style, { position: 'absolute', inset: '0', display: 'flex', alignItems: 'center', justifyContent: 'center', pointerEvents: 'none' });
    host.append(this.layer);
    this.screen = new Screen(this.layer, { overlay: true });
    Object.assign(this.screen.canvas.style, { pointerEvents: 'none' });
    this.tex = new Textures();
    this.objs = []; this.events = []; this.frame = 0; this.acc = 0;
    this.hud = new HUD();
    this.cont = null;
  }
  /** The pause menu needs the mode-select data (layouts, font 6, entry 9 help lines). */
  setMenu(menuDoc) {
    if (this.pause || !menuDoc?.layouts?.['1111']) return;
    this.pause = new PauseMenu(menuDoc, this.tex);
    this.pause.onEvent = (k, v) => { if (k === 'se') this.se(v); else this.onPause?.(k, v); };
  }
  get paused() { return !!this.pause?.on; }
  // ---------------------------------------------------------------- arcade CONTINUE? / GAME OVER (0x1e0220, 0x1e8878, 0x1e00d8)
  /** Counter 990, digit = counter / 110 + 1; the count words (SE 0x10c4 - q) from 8 down; a face button skips 110 once at or below 769. */
  startContinue() {
    const C = this.doc?.continue; if (!C) return;
    this.cont = { counter: C.counter, q: Math.floor((C.counter - 1) / C.step), over: -1 };
    this.voice(C.voice); this.onSong?.(C.song, true);
  }
  continueInput(act) {
    const c = this.cont, C = this.doc?.continue; if (!c || c.over >= 0) return false;
    if (act === 'start') { this.se(C.start_se); this.cont = null; this.onSong?.(null); this.onContinue?.(); return true; }
    if (act === 'ok' && c.counter <= C.skip_below) { c.counter -= C.step - 1; return true; }
    return false;
  }
  stepContinue() {
    const c = this.cont, C = this.doc.continue, G = this.doc.game_over;
    if (c.over >= 0) { if (++c.over > G.frames) { this.cont = null; this.onContinueEnd?.(); } return; }
    c.counter--;
    const q = Math.floor(c.counter / C.step);
    if (q !== c.q) { c.q = q; if (q < 8 && q >= 0) this.se((C.count_se - q) & 0xfff); }
    if (c.counter <= 0) { c.over = 0; this.onSong?.(G.song, false); this.voice(G.voice); }
  }
  /** printf 0x22baf8 with the big glyph font: each 60x61 glyph at the pen's top-left, pen + 52. */
  printf(str, x, y, palette, type) {
    const g = this.doc.glyphs, t = g.types[type], tex = this.tex.get(g.palettes[palette]);
    [...str].forEach((ch, k) => {
      let c = ch.charCodeAt(0); if (c >= 0x61 && c <= 0x7a) c -= 0x20;
      const i = c - 0x20; if (i <= 0) return;
      const col = i % g.columns, row = Math.floor(i / g.columns), l = x + k * t.adv;
      this.screen.rect(tex, l, y, l + t.gw, y + t.gh, [col * g.cell[0], row * g.cell[1], (col + 1) * g.cell[0], (row + 1) * g.cell[1]], 'alpha', [128, 128, 128], 1);
    });
  }
  async load(url) {
    if (this.doc || !url) return !!this.doc;
    try { this.doc = await (await fetch(url)).json(); } catch { this.doc = null; }
    this.hud.setDoc(this.doc);
    return !!this.doc;
  }
  /** Removes every banner and pending event. */
  reset() { this.objs = []; this.events = []; }
  /** A text object: x, y (pixels), palette, type 2 / 3, start scale, hold frames. */
  text(str, x, y, palette, type, s0, hold) { this.objs.push({ str, x, y, palette, type: String(type), s0, hold, f: 0 }); }
  centred(str, type = 3) { const t = this.doc.glyphs.types[type]; return (640 - t.adv * str.length) >> 1; }
  /** Runs fn after n game frames. */
  at(n, fn) { this.events.push({ f: this.frame + n, fn }); }
  // ---------------------------------------------------------------- announcer
  voice(rec) { const u = this.doc?.voices.iop[rec]; if (u) this.sound?.playVoice(u, 1); }
  se(id) { const s = this.doc?.voices.se['0x' + id.toString(16)]; if (s) this.sound?.playVoice(s.file, s.volume); }
  // ---------------------------------------------------------------- sequences (phase 4, K.O., win setup)
  /** Round start (0x1bc888): voice at frame 2, ROUND N / READY? at 8, FIGHT! at 112, "Fight!" at 120. */
  roundStart(round = 1, final = false) {
    if (!this.doc) return;
    const B = this.doc.banners, T = this.doc.timeline;
    this.at(T.round_voice, () => this.voice(final ? this.doc.voices.final_round : this.doc.voices.round_base + round - 1));
    this.at(T.round_banner, () => {
      const r = final ? B.final_round : B.round;
      this.text(r.text.replace('%d', round), r.x, r.y, r.palette, r.type, r.s0, r.hold);
      this.text(B.ready.text, B.ready.x, B.ready.y, B.ready.palette, B.ready.type, B.ready.s0, B.ready.hold);
    });
    this.at(T.fight_banner, () => this.text(B.fight.text, B.fight.x, B.fight.y, B.fight.palette, B.fight.type, B.fight.s0, B.fight.hold));
    this.at(T.fight_voice, () => this.se(0xca));
  }
  /** K.O. decision frame (0x1bbc70 / 0x1bb7b0): the line at once, the banner 2 frames later. sel: 0 K.O., 1 TIME UP, 2 DOUBLE K.O., 3 PERFECT, 4 GREAT */
  ko(sel = 0) {
    if (!this.doc) return;
    const k = this.doc.ko_table[sel] || this.doc.ko_table[0], B = this.doc.banners.ko;
    this.voice(k.voice);
    this.at(this.doc.timeline.ko_banner, () => this.text(k.text, this.centred(k.text, B.type), B.y, k.palette, B.type, B.s0, B.hold));
  }
  /** Win setup (0x1bb840), versus: the winner's name voice, "<NAME>" / "WINS" at +10, the "wins" line after the name's delay. */
  result(slot) {
    if (!this.doc) return;
    const r = this.doc.roster[this.doc.slot_roster[slot]], B = this.doc.banners.wins;
    if (!r?.short) return;
    if (r.voice != null) this.voice(r.voice);
    if (r.wins_delay) this.at(Math.max(1, r.wins_delay - 1), () => this.se(0xc8));
    this.at(this.doc.timeline.result_text, () => {
      this.text(r.short, this.centred(r.short, B.type), B.y[0], B.palette, B.type, B.s0, B.hold);
      this.text('WINS', this.centred('WINS', B.type), B.y[1], B.palette, B.type, B.s0, B.hold);
    });
  }
  // ---------------------------------------------------------------- per frame
  update(dt) {
    this.acc += Math.min(0.2, dt) * 60;
    let stepped = false;
    while (this.acc >= 1) {
      this.acc -= 1;
      if (this.paused) { this.pause.step(); stepped = true; this.draw(); continue; }
      this.frame++;
      if (this.cont) this.stepContinue();
      const due = this.events.filter(e => e.f <= this.frame); this.events = this.events.filter(e => e.f > this.frame);
      for (const e of due) e.fn();
      this.hud?.step?.();
      stepped = true;
      this.draw();
      for (const o of this.objs) o.f++;
      this.objs = this.objs.filter(o => o.f < 16 + o.hold);
    }
    if (!stepped && !this.objs.length && !this.hud?.visible && !this.cont && !this.paused) this.screen.hide();
  }
  draw() {
    const S = this.screen; S.begin();
    this.hud?.draw?.(S, this.tex);
    for (const o of this.objs) {
      const g = this.doc.glyphs, t = g.types[o.type];
      const tex = this.tex.get(g.palettes[o.palette]);
      // in: 8 frames s0 -> 1, a 0 -> 1; hold; out: 8 frames back (drawn before the step)
      let s = 1, a = 1;
      if (o.f < 8) { s = o.s0 + (1 - o.s0) * o.f / 8; a = o.f / 8; }
      else if (o.f >= 8 + o.hold) { const j = o.f - 8 - o.hold + 1; s = 1 + (o.s0 - 1) * j / 8; a = 1 - j / 8; }
      [...o.str].forEach((ch, k) => {
        let c = ch.charCodeAt(0); if (c >= 0x61 && c <= 0x7a) c -= 0x20;
        const i = c - 0x20; if (i <= 0) return;
        const col = i % g.columns, row = Math.floor(i / g.columns);
        const w = t.gw * s, h = t.gh * s;
        const l = o.x + k * t.adv + t.adv / 2 - w / 2, top = o.y + t.cell_h / 2 - h / 2;
        S.rect(tex, l, top, l + w, top + h, [col * g.cell[0], row * g.cell[1], (col + 1) * g.cell[0], (row + 1) * g.cell[1]], 'alpha', [128, 128, 128], a);
      });
    }
    const c = this.cont;
    if (c) {
      const C = this.doc.continue, G = this.doc.game_over;
      if (c.over >= 0) { if (c.over >= 1) this.printf(G.text, G.x, G.y, G.palette, String(G.type)); }
      else this.printf(C.text.replace('%d', Math.max(1, Math.floor(c.counter / C.step) + 1)), C.x, C.y, C.palette, String(C.type));
    }
    this.pause?.draw(S, this.doc?.pause);
    S.end();
  }
}

// The fight HUD (0x1f1628, drawn by 0x1f1ef0 after the 3D world): sprites (timer plate, bar frames, timer digits,
// bar backs, round markers), then the health strips (damage ghosts first), then the name plates.
// Positions are the game's constants in 1/16 px; the HUD has no entrance animation and hides from the match-win pose.
export class HUD {
  constructor() { this.visible = false; this.reset(); }
  setDoc(doc) { this.doc = doc?.hud || null; this.reset(); }
  reset(plates = this.plates || [-1, -1]) {
    const H = this.doc;
    this.max = H?.max_hp || 1; this.hp = [this.max, this.max]; this.ghosts = [[], []];
    this.timer = H?.timer_frames ?? 3600; this.counting = false; this.wins = [0, 0]; this.flash = null;
    this.rtw = H?.rounds_to_win ?? 2; this.plates = plates;
  }
  /** Name plates from the fighters' slots (roster -> plate 0x329f30). */
  setFighters(rosters) { this.plates = rosters.map(r => r == null || r < 0 ? -1 : (this.doc?.plate_of_roster[r] ?? -1)); }
  /** A fighter's health changes: the previous fill stays behind as a ghost (15 frames, then fades over 30). */
  setHp(p, hp) { if (hp < this.hp[p]) this.ghosts[p].push({ hp: this.hp[p], age: 0 }); this.hp[p] = Math.max(0, hp); }
  /** A round won: the marker lights with its flare 30 frames later. */
  winRound(p) { this.flash = { p, i: this.wins[p], f: -30 }; }
  step() {
    if (!this.visible) return;
    if (this.counting && this.timer > 0) this.timer--;
    for (const g of this.ghosts) { for (const x of g) x.age++; }
    this.ghosts = this.ghosts.map(g => g.filter(x => x.age < 45));
    if (this.flash) { if (++this.flash.f === 0) this.wins[this.flash.p]++; if (this.flash.f >= 30) this.flash = null; }
  }
  draw(S, T) {
    const H = this.doc; if (!this.visible || !H) return;
    const img = k => H.atlas[k] && { t: T.get(H.atlas[k].file), w: H.atlas[k].size[0], h: H.atlas[k].size[1] };
    const blendOf = f => (f & 3) === 2 ? 'additive' : 'alpha';
    // 0x24f450: the whole texture centred at (x, y) 1/16 px, half extent (w*16-8)/2 / 16; flags 8 flip U
    const sprite = (im, flags, x16, y16, alpha = 1) => {
      if (!im) return;
      const hx = (im.w * 16 - 8) / 32, hy = (im.h * 16 - 8) / 32, x = x16 / 16, y = y16 / 16;
      S.rect(im.t, x - hx, y - hy, x + hx, y + hy, [0, 0, im.w - 0.5, im.h - 0.5], blendOf(flags), [128, 128, 128], alpha, { flipU: !!(flags & 8), fix: !!(flags & 4) });
    };
    // 0x24fa88: cell idx of a cw x ch strip, centred
    const cell = (im, x16, y16, idx, cw, ch) => {
      if (!im) return;
      const x = x16 / 16, y = y16 / 16;
      S.rect(im.t, x - cw / 2, y - ch / 2, x + cw / 2, y + ch / 2, [idx * cw, 0, idx * cw + cw, ch], 'alpha');
    };
    // 0x250048: a 4-vertex strip (TL, TR, BL, BR), xy and uv in 1/16 units
    const strip = (im, verts, uvs, alpha = 1) => {
      if (!im) return;
      S.emit(im.t, verts.map(([x, y]) => point(x / 16, y / 16)), null, 'alpha', [128, 128, 128], alpha, { uvs: uvs.map(([u, v]) => [u / 16, v / 16]) });
    };
    const W = img(2)?.w || 256, BH = img(2)?.h || 21;
    const fillWidth = hp => { const full = W * 16; if (hp >= this.max) return full; if (hp <= 0) return 0; return Math.min(full, Math.trunc(hp * 3808 / this.max) - 3808 + full); };
    const barQuad = (side, a3) => {
      const W16 = W * 16, H16 = BH * 16, top = (0x24 - (BH >> 1)) * 16, bot = top + H16 - 8;
      if (side === 0) {
        const R = ((W >> 1) + 0x9b) * 16, L = R - a3, BLx = Math.min(L + 0xe0, R), BLu = Math.min(W16 - a3 + 0xe0, W16);
        return [[[L, top], [R, top], [BLx, bot], [R, bot]], [[W16 - a3, 0], [W16, 0], [BLu, H16], [W16, H16]]];
      }
      const L = (0x1e2 - (W >> 1)) * 16 - 8, R = L + a3, BRx = Math.max(R - 0xe0, L), BRu = Math.min(W16 - a3 + 0xe0, W16);
      return [[[L, top], [R, top], [L, bot], [BRx, bot]], [[W16, 0], [W16 - a3, 0], [W16, H16], [BRu, H16]]];
    };
    sprite(img(5), 1, 0x1420, 0x220);
    sprite(img(1), 2, 0xab0, 0x230);
    sprite(img(1), 0xa, 0x1d20, 0x230);
    const v = Math.max(0, Math.min(99, Math.floor(this.timer / 60)));
    cell(img(0), 0x1300, 0x220, Math.floor(v / 10), 30, 32);
    cell(img(0), 0x1300 + 0x1d0, 0x220, v % 10, 30, 32);
    sprite(img(2), 1, 0x9b0, 0x240);
    sprite(img(2), 9, 0x1e20, 0x240);
    // round markers (0x1f0b50): P1 from x 255 leftwards, P2 from 382 rightwards, 1 px higher each
    for (let p = 0; p < 2; p++) {
      let x = [0xff, 0x17e][p], y = 0x3b;
      const [lit, add] = p === 0 ? [9, 0xa] : [1, 2];
      for (let i = 0; i < this.rtw; i++) {
        if (i < this.wins[p]) { sprite(img(7), lit, x * 16, y * 16); sprite(img(9), add, x * 16, y * 16); }
        else sprite(img(6), add, x * 16, y * 16);
        x += [-23, 23][p]; y -= 1;
      }
    }
    // the flare on a newly won marker: additive, FIX alpha sin(phase), phase pi/4 -> pi over 30 frames
    const fl = this.flash;
    if (fl && fl.f >= 0) {
      const x = [0xff, 0x17e][fl.p] + [-23, 23][fl.p] * fl.i + (fl.p === 0 ? 3 : -3);
      sprite(img(8), 6, x * 16, (60 - (fl.i + 1)) * 16, Math.sin(Math.PI / 4 + (Math.PI * 3 / 4) * fl.f / 30));
    }
    for (let p = 0; p < 2; p++) for (const g of this.ghosts[p]) {
      const a = g.age < 15 ? 1 : 1 - (g.age - 15) / 30;
      const [vv, uu] = barQuad(p, fillWidth(g.hp)); strip(img(3), vv, uu, a);
    }
    for (let p = 0; p < 2; p++) { const [vv, uu] = barQuad(p, fillWidth(this.hp[p])); if (fillWidth(this.hp[p]) > 0) strip(img(4), vv, uu); }
    const pl = k => { const q = H.plates[k]; return q && { t: T.get(q.file), w: q.size[0], h: q.size[1] }; };
    if (this.plates[0] >= 0) sprite(pl(this.plates[0]), 1, 0x560, 0x390);
    if (this.plates[1] >= 0) sprite(pl(this.plates[1]), 1, 0x22d0, 0x390);
  }
}
