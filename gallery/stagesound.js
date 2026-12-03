// Stage music and ambient sound (stage_snd.rs): the stage's song plus the loops and one-shots its fight-start
// code starts (0x221e08), with the game's camera-relative pan law (0x221778) for positional sounds.
import * as THREE from 'three';

export class StageSound {
  constructor() {
    this.ctx = null; this.voices = []; this.periodic = []; this.cheers = {}; this.lastHit = -1e9; this.t = 0;
  }
  async start(doc, music, objectsOf) {
    this.stop();
    if (!doc) return;
    const ctx = this.ctx ||= new AudioContext();
    if (ctx.state === 'suspended') await ctx.resume();
    this.master = ctx.createGain(); this.master.gain.value = this.volume ?? 0.8; this.master.connect(ctx.destination);
    const token = this.token = {};
    const load = async url => { try { return await ctx.decodeAudioData(await (await fetch(url)).arrayBuffer()); } catch { return null; } };
    // music: the stage's song from its first sample, looping from the song's loop point
    if (music?.file) {
      const buf = await load(music.file);
      if (token !== this.token) return;
      if (buf) {
        const g = ctx.createGain(); g.gain.value = 0.6; g.connect(this.master);
        this.music = { buf, out: g, loopStart: music.loop_start || 0, loopEnd: music.loop_end || buf.duration };
        this.musicPlay(0);
      }
    }
    this.objectsOf = objectsOf;
    for (const s of doc.sounds || []) {
      const buf = await load(s.file);
      if (token !== this.token || !buf) continue;
      const r = s.role, vol = s.volume ?? 1;
      if (r.kind === 'ko_cheer' || r.kind === 'hit_cheer') { this.cheers[r.kind] = { buf, vol, cooldown: r.cooldown_s || 0 }; continue; }
      if (r.kind === 'periodic') { this.periodic.push({ buf, vol: vol * (r.gain ?? 1), next: r.first_s, period: r.period_s }); continue; }
      const src = ctx.createBufferSource(); src.buffer = buf; src.loop = s.loop_start_s != null;
      if (src.loop) { src.loopStart = s.loop_start_s; src.loopEnd = buf.duration; }
      // two gains into a stereo merger so the pan law can set left and right independently
      const gl = ctx.createGain(), gr = ctx.createGain(), merge = ctx.createChannelMerger(2);
      src.connect(gl).connect(merge, 0, 0); src.connect(gr).connect(merge, 0, 1); merge.connect(this.master);
      const v = { src, gl, gr, vol, role: r };
      if (r.kind === 'centre') this.setLR(v, r.gain ?? 1, r.gain ?? 1);
      else if (r.kind === 'left') this.setLR(v, r.gain ?? 1, 0);
      else if (r.kind === 'right') this.setLR(v, 0, r.gain ?? 1);
      else this.setLR(v, 0, 0);
      src.start(0, src.loop ? Math.random() * buf.duration : 0);
      this.voices.push(v);
    }
  }
  musicPlay(at) {
    const m = this.music; if (!m || !this.ctx) return;
    try { m.src?.stop(); } catch {}
    const src = this.ctx.createBufferSource(); src.buffer = m.buf; src.loop = true; src.loopStart = m.loopStart; src.loopEnd = m.loopEnd;
    src.connect(m.out); src.start(0, at); m.src = src; m.t0 = this.ctx.currentTime - at; m.ending = false;
  }
  /** KO (0x222fe8): songs with an ending segment finish the current loop pass and play their ending. */
  musicEnding() {
    const m = this.music; if (!m?.src || m.loopEnd >= m.buf.duration - 0.05) return;
    m.src.loop = false; m.ending = true;
  }
  /** Next round's "Fight!": the queued ending is cancelled and the loop goes on (restarted at the loop if it already ended). */
  musicResume() {
    const m = this.music; if (!m?.ending) return;
    const pos = this.ctx.currentTime - m.t0;
    if (pos >= m.loopEnd) this.musicPlay(m.loopStart); else { m.src.loop = true; m.ending = false; }
  }
  /** Pause (IOP 0x70): the music volume ramps to 0x20/0x80 over 60 frames, and back on close. */
  musicDuck(on) {
    const m = this.music; if (!m?.out || !this.ctx) return;
    const t = this.ctx.currentTime, g = m.out.gain;
    g.cancelScheduledValues(t); g.setValueAtTime(g.value, t); g.linearRampToValueAtTime(0.6 * (on ? 0.25 : 1), t + 1);
  }
  /** Replaces the stage song (CONTINUE? loops, GAME OVER plays once); null stops it. */
  async musicSwitch(url, loop) {
    const m = this.music; if (!this.ctx || !this.master) return;
    try { m?.src?.stop(); } catch {}
    if (!url) return;
    this.bufs ||= new Map();
    if (!this.bufs.has(url)) this.bufs.set(url, fetch(url).then(r => r.arrayBuffer()).then(a => this.ctx.decodeAudioData(a)).catch(() => null));
    const buf = await this.bufs.get(url); if (!buf) return;
    const out = m?.out || (() => { const g = this.ctx.createGain(); g.gain.value = 0.6; g.connect(this.master); return g; })();
    this.music = { buf, out, loopStart: 0, loopEnd: buf.duration };
    const src = this.ctx.createBufferSource(); src.buffer = buf; src.loop = loop; src.connect(out); src.start();
    this.music.src = src; this.music.t0 = this.ctx.currentTime;
  }
  setLR(v, l, r) { v.gl.gain.value = l * v.vol; v.gr.gain.value = r * v.vol; }
  // 0x221778: listener = camera; g = 1 within near, linear to 0 at far; behind the camera z x 1.6;
  // a = 1 - |dir.z|; the side the sound is on gets g(1+a)/2, the other g(1-a)/2
  pan(v, pos, camera) {
    const p = pos.clone().applyMatrix4(camera.matrixWorldInverse);
    const x = p.x, z = -p.z;   // camera space: +x right, +z forward
    const d = Math.hypot(p.x, p.y, p.z);
    const { near, far } = v.role;
    const g = d <= near ? 1 : Math.max(0, (far - d) / (far - near));
    const zz = z < 0 ? z * 1.6 : z, l = Math.hypot(x, zz) || 1, a = 1 - Math.abs(zz / l);
    if (x < 0) this.setLR(v, g * (1 + a) / 2, g * (1 - a) / 2); else this.setLR(v, g * (1 - a) / 2, g * (1 + a) / 2);
  }
  update(dt, camera) {
    if (!this.master) return;
    this.t += dt;
    camera.updateMatrixWorld();
    const objs = this.objectsOf ? this.objectsOf() : [];
    for (const v of this.voices) {
      if (!v.role) continue;
      if (v.role.kind === 'point' && v.role.position) this.pan(v, new THREE.Vector3(...v.role.position), camera);
      if (v.role.kind === 'follow_object') { const o = objs[v.role.object]; if (o) this.pan(v, o, camera); else this.setLR(v, 0, 0); }
      // BEACH (0x221938): 3D distance from the camera (mm) to the line through p1, p2 (used as stored)
      if (v.role.shoreline) {
        const L = v.role.shoreline, c = camera.position.clone().multiplyScalar(1000);
        const p1 = new THREE.Vector3(...L.p1), u = new THREE.Vector3(...L.p2).sub(p1).normalize(), w = c.sub(p1);
        const d = w.sub(u.multiplyScalar(w.dot(u))).length();
        const g = Math.max(0, Math.min(1, (L.far - d) / (L.far - L.near)));
        if (v.role.kind === 'left') this.setLR(v, g, 0); else this.setLR(v, 0, g);
      }
    }
    // 0x221a58: AIRPORT plane fly-by, first after 8 s then every 40 s
    for (const p of this.periodic) if (this.t >= p.next) { p.next += p.period; this.oneShot(p.buf, p.vol); }
  }
  oneShot(buf, vol, delayR = 0) {
    if (!this.ctx || !this.master) return;
    // 0x221650 with a delay: left now, right `delayR` seconds later
    for (const [ch, at] of [[0, 0], [1, delayR]]) {
      const src = this.ctx.createBufferSource(); src.buffer = buf;
      const g = this.ctx.createGain(); g.gain.value = vol; const m = this.ctx.createChannelMerger(2);
      src.connect(g).connect(m, 0, ch); m.connect(this.master); src.start(this.ctx.currentTime + at);
    }
  }
  /** A fighter's move sound (voice line or effect), centred. */
  async playFile(url, vol = 1) {
    if (!this.ctx || !this.master || !url) return;
    this.bufs ||= new Map();
    if (!this.bufs.has(url)) this.bufs.set(url, fetch(url).then(r => r.arrayBuffer()).then(a => this.ctx.decodeAudioData(a)).catch(() => null));
    const buf = await this.bufs.get(url);
    if (!buf || !this.master) return;
    const src = this.ctx.createBufferSource(); src.buffer = buf;
    const g = this.ctx.createGain(); g.gain.value = vol; src.connect(g).connect(this.master); src.start();
  }
  /** The announcer: one voice at a time, a new line cuts the previous one (global SE 1 before each IOP line). */
  async playVoice(url, vol = 1) {
    if (!this.ctx || !this.master || !url) return;
    const tok = this.voiceTok = {};
    this.bufs ||= new Map();
    if (!this.bufs.has(url)) this.bufs.set(url, fetch(url).then(r => r.arrayBuffer()).then(a => this.ctx.decodeAudioData(a)).catch(() => null));
    const buf = await this.bufs.get(url);
    if (!buf || !this.master || tok !== this.voiceTok) return;
    try { this.voice?.stop(); } catch { }
    const src = this.ctx.createBufferSource(); src.buffer = buf;
    const g = this.ctx.createGain(); g.gain.value = vol; src.connect(g).connect(this.master); src.start();
    this.voice = src;
  }
  /** Big-hit crowd reaction (0x221b58, 30-frame cooldown). */
  hitCheer() { const c = this.cheers.hit_cheer; if (!c || this.t - this.lastHit < c.cooldown) return; this.lastHit = this.t; this.oneShot(c.buf, c.vol, 5 / 60); }
  /** KO cheer (0x221c70), once per round. */
  koCheer() { const c = this.cheers.ko_cheer; if (c) this.oneShot(c.buf, c.vol, 5 / 60); }
  /** Match end: the KO cheer and the song's ending. */
  matchEnd() { this.koCheer(); this.musicEnding(); }
  setVolume(v) { this.volume = v; if (this.master) this.master.gain.value = v; }
  stop() {
    this.token = null;
    for (const v of this.voices) { try { v.src.stop(); } catch {} }
    try { this.music?.src?.stop(); } catch {} this.music = null;
    this.voices = []; this.periodic = []; this.cheers = {}; this.t = 0;
    if (this.master) { this.master.disconnect(); this.master = null; }
  }
}
