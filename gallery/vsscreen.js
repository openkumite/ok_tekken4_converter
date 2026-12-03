// VS / loading screen between the select screen and the fight (scene 4 substates 5..8: init 0x1df2b0, screen
// 0x1df620). Pictures from entries 243 / 244+ / 271 (vs_screen.rs). Timeline from the event frames 0, 1, 31, 61,
// 70, 81, 86 of counter gp-0x5248; 2D sprites through 0x24f450 (centre, scale, blend), the portraits through the
// select-screen projection (view space, +Y down). Leaves after >= 180 frames (START: after the animation, frame 106),
// then black over 16 frames and 15 more.
import { Screen, Textures, point } from './ps2draw.js';

const ease = (f, a, n) => f <= a ? 0 : f >= a + n ? 1 : (1 - Math.cos(Math.PI * (f - a) / n)) / 2;
const lin = (f, a, n) => Math.max(0, Math.min(1, (f - a) / n));

export class VsScreen {
  constructor(host, doc, glyphs) {
    this.doc = doc; this.glyphs = glyphs;
    this.layer = document.createElement('div');
    Object.assign(this.layer.style, { position: 'absolute', inset: '0', display: 'none', alignItems: 'center', justifyContent: 'center', background: '#000', zIndex: 5 });
    host.append(this.layer);
    this.scr = new Screen(this.layer);
    this.tex = new Textures();
    for (const p of doc.pictures) this.tex.get(p.file);
    this.on = false;
  }
  /** rosters: [p1, p2] roster indices; title: the mode text (VS BATTLE / STAGE n). */
  start(rosters, title, sound) {
    const D = this.doc;
    this.pics = rosters.map((r, i) => {
      const pic = D.pic_of_roster[r] ?? 0, alt = i === 1 ? D.p2_pic[String(pic)] : undefined;
      const file = D.portraits[alt ?? pic]?.file;
      return { pic, flip: alt != null, tex: file ? this.tex.get(file) : null, tint: D.tint[pic] || [128, 128, 128] };
    });
    this.glow = D.glow ? this.tex.get(D.glow.file) : null;
    this.title = title; this.f = 0; this.leave = -1; this.on = true; this.skip = false;
    this.layer.style.display = 'flex'; this.scr.resize();
    // 0x225068: SE 0xd4 hard left, 0xd5 hard right
    if (sound) sound(D.se);
  }
  input(act) { if (this.on && act === 'start') this.skip = true; }
  step() {
    if (!this.on) return;
    const D = this.doc;
    if (this.leave < 0 && this.f >= D.anim_frames && (this.f >= D.min_frames || this.skip)) this.leave = 0;
    if (this.leave >= 0 && ++this.leave > D.fade_out + D.hold) { this.on = false; this.layer.style.display = 'none'; this.onDone?.(); return; }
    this.f++;
  }
  sprite(k, x, y, o = {}) {
    const p = this.doc.pictures[k]; if (!p) return;
    const t = this.tex.get(p.file), [w, h] = p.size, sx = o.sx ?? 1, sy = o.sy ?? 1;
    this.scr.rect(t, x - w * sx / 2, y - h * sy / 2, x + w * sx / 2, y + h * sy / 2, [0, 0, w, h], o.blend || 'alpha', [128, 128, 128], o.a ?? 1, { flipV: o.flipV, flipU: o.flipU, fix: o.fix });
  }
  portrait(i, f) {
    const P = this.doc.portrait, pl = this.pics[i]; if (!pl?.tex) return;
    const s = i === 0 ? -1 : 1;
    // 31..61 slide in at Z 783 (hidden), 57..77 move to Z 683, turn and fade in
    const X = -s * P.x0 + s * (P.x0 + P.x) * ease(f, 31, 30), k2 = ease(f, 57, 20);   // P1 522 -> -178, P2 -522 -> 178
    const Z = P.z0 + (P.z - P.z0) * k2, yaw = -s * P.yaw * k2, a = lin(f, 57, 20);
    if (a <= 0) return;
    const c = Math.cos(yaw), sn = Math.sin(yaw), hw = P.w / 2, hh = P.h / 2;
    const v = [[-hw, -hh], [hw, -hh], [-hw, hh], [hw, hh]].map(([lx, ly]) => [X + lx * c, P.y + ly, Z + lx * sn]);
    const [w, h] = [248, 307];
    this.scr.emit(pl.tex, v, [0, 0, w, h], 'alpha', [128, 128, 128], a, { flipU: pl.flip });
    if (this.glow) this.scr.emit(this.glow, v, [0, 0, w, h], 'additive', pl.tint, a, { flipU: pl.flip });
  }
  text(str, palette, y) {
    const g = this.glyphs; if (!g) return;
    const t = g.types['2'], tex = this.tex.get(g.palettes[palette]), x0 = (640 - t.adv * str.length) >> 1;
    [...str].forEach((ch, k) => {
      const i = ch.toUpperCase().charCodeAt(0) - 0x20; if (i <= 0) return;
      const col = i % g.columns, row = Math.floor(i / g.columns), l = x0 + k * t.adv;
      this.scr.rect(tex, l, y, l + t.gw, y + t.gh, [col * g.cell[0], row * g.cell[1], (col + 1) * g.cell[0], (row + 1) * g.cell[1]], 'alpha', [128, 128, 128], 1);
    });
  }
  draw() {
    if (!this.on) { this.scr.hide(); return; }
    const f = this.f, S = this.scr;
    S.begin();
    // background 2D: clouds (0..40), flare (70.., then 0.75 + 0.25 cos with a 128-frame period)
    const kc = ease(f, 0, 40);
    this.sprite(1, 320, -80 + 160 * kc, { a: kc, fix: true });
    this.sprite(2, 320, 525 - 160 * kc, { a: kc, fix: true });
    if (f >= 70) this.sprite(11, 320, 247, { blend: 'additive', a: f < 86 ? lin(f, 70, 16) : 0.75 + 0.25 * Math.cos(2 * Math.PI * (f - 86) / 128) });
    // portraits (3D)
    this.portrait(0, f); this.portrait(1, f);
    // foreground 2D: bars and text strips (1..41), V / S and logo (61..86), lightning (86..106)
    const kb = ease(f, 1, 40);
    if (f >= 1) {
      this.sprite(0, -320 + 640 * kb, 26, { sx: 40, blend: 'additive', flipV: true });
      this.sprite(0, 960 - 640 * kb, 406, { sx: 40, blend: 'additive' });
      this.sprite(5, -256 + 576 * kb, 26);
      this.sprite(6, 852 - 620 * kb, 406);
    }
    const kv = lin(f, 61, 25);
    if (kv > 0) {
      this.sprite(9, 277, 224, { blend: 'additive', a: kv }); this.sprite(10, 277, 224, { a: kv });
      this.sprite(7, 380, 224, { blend: 'additive', a: kv }); this.sprite(8, 380, 224, { a: kv });
      this.sprite(4, 545, 406, { a: kv });
    }
    if (f >= 86) this.sprite(3, 320, 408, { blend: 'additive', a: 1 });
    if (this.title) this.text(this.title, this.doc.title.palette, this.doc.title.y);
    // white flash: up over 81..86, decaying over 86..106
    const white = f < 81 ? 0 : f < 86 ? lin(f, 81, 5) : 1 - lin(f, 86, 20);
    if (white > 0) S.rect(null, 0, 0, 640, 448, null, 'alpha', [255, 255, 255], white);
    if (this.leave >= 0) S.rect(null, 0, 0, 640, 448, null, 'alpha', [0, 0, 0], Math.min(1, this.leave / this.doc.fade_out));
    S.end();
  }
}
