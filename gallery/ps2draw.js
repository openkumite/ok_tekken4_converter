// Shared PS2 screen renderer for the UI demos (select screen, mode select).
// Quads are given in the game's view space (camera at the origin looking +Z, +Y down) and go straight
// to clip space through the projection of 0x1d5ee0: sx = 320 + 686.2423 X/Z, sy = 224 + 640.4928 Y/Z.
// Colours follow the GS modulate rule (vertex colour 128 = 1.0); blends are opaque, alpha
// ((Cs-Cd)*As+Cd) or additive (Cs*As+Cd). No depth test: draw order is emit order.
import * as THREE from 'three';

export const FOC = 686.2423095703125, ASP = 0.93333334;
// a screen-space rectangle (640x448 pixels) as view-space points on the plane Z = FOC (TL, TR, BL, BR)
export const screen = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(([x, y]) => [x - 320, (y - 224) / ASP, FOC]);

const VERT = `attribute vec4 vcol; varying vec2 vUv; varying vec4 vCol;
void main() { vUv = uv; vCol = vcol; gl_Position = projectionMatrix * vec4(position, 1.0); }`;
const FRAG = `uniform sampler2D map; uniform float useMap; uniform float texA; uniform vec4 tint; varying vec2 vUv; varying vec4 vCol;
void main() { vec4 t = useMap > 0.5 ? texture2D(map, vUv) : vec4(1.0); gl_FragColor = vec4(t.rgb * tint.rgb * vCol.rgb, mix(1.0, t.a, texA) * tint.a * vCol.a); }`;
// a screen pixel position as a view-space point on the plane Z = FOC
export const point = (x, y) => [x - 320, (y - 224) / ASP, FOC];

/** Texture cache: get(url) returns {tex, w, h}; tex stays null until loaded. */
export class Textures {
  constructor() { this.map = new Map(); }
  get(url) {
    if (this.map.has(url)) return this.map.get(url);
    const entry = { tex: null, w: 1, h: 1, failed: false };
    this.map.set(url, entry);
    if (!url) return entry;
    new THREE.TextureLoader().load(url, t => {
      t.flipY = false; t.colorSpace = THREE.NoColorSpace; t.generateMipmaps = false;
      t.minFilter = THREE.LinearFilter; t.magFilter = THREE.LinearFilter;
      t.wrapS = t.wrapT = THREE.ClampToEdgeWrapping; t.needsUpdate = true;
      Object.assign(entry, { tex: t, w: t.image.width, h: t.image.height });
    }, undefined, () => { entry.failed = true; });
    return entry;
  }
  fromCanvas(canvas) {
    const t = new THREE.CanvasTexture(canvas); t.flipY = false; t.colorSpace = THREE.NoColorSpace; t.generateMipmaps = false; t.minFilter = THREE.LinearFilter;
    return { tex: t, w: canvas.width, h: canvas.height };
  }
}

/** A WebGL canvas showing a 640x448 PS2 frame at the 4:3 TV aspect, drawn from a pool of quads. */
export class Screen {
  constructor(host, opt = {}) {
    this.host = host; this.overlay = !!opt.overlay;
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: this.overlay });
    this.renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.renderer.setClearColor(0x000000, this.overlay ? 0 : 1);
    host.append(this.renderer.domElement);
    this.canvas = this.renderer.domElement;
    this.scene = new THREE.Scene();
    this.camera = new THREE.Camera();
    this.camera.projectionMatrix.set(FOC / 320, 0, 0, 0, 0, -FOC * ASP / 224, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0);
    this.camera.projectionMatrixInverse.copy(this.camera.projectionMatrix).invert();
    this.pool = []; this.used = 0;
    this.ro = new ResizeObserver(() => this.resize()); this.ro.observe(host);
    this.resize();
  }
  resize() {
    const r = this.host.getBoundingClientRect();
    const w = Math.max(64, Math.min(r.width, r.height * 4 / 3)), h = w * 3 / 4;
    this.renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
    this.renderer.setSize(Math.floor(w), Math.floor(h));
  }
  /** Canvas pixel position of a pointer event in 640x448 screen units. */
  toScreen(e) {
    const r = this.canvas.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width * 640, (e.clientY - r.top) / r.height * 448];
  }
  begin() { this.used = 0; }
  /** tex: {tex,w,h} or null (untextured); verts: 4 view-space points TL, TR, BL, BR; uv: [u0,v0,u1,v1] in texels. */
  emit(tex, verts, uv, blend, color = [128, 128, 128], alpha = 1, opt = {}) {
    if (tex && !tex.tex) return;
    let m = this.pool[this.used];
    if (!m) {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(12), 3));
      g.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(8), 2));
      g.setAttribute('vcol', new THREE.BufferAttribute(new Float32Array(16).fill(1), 4));
      g.setIndex([0, 2, 1, 1, 2, 3]);
      const mat = new THREE.ShaderMaterial({ vertexShader: VERT, fragmentShader: FRAG, side: THREE.DoubleSide, depthTest: false, depthWrite: false, transparent: true,
        uniforms: { map: { value: null }, useMap: { value: 0 }, texA: { value: 1 }, tint: { value: new THREE.Vector4(1, 1, 1, 1) } } });
      m = new THREE.Mesh(g, mat); m.frustumCulled = false; this.scene.add(m); this.pool.push(m);
    }
    m.renderOrder = this.used++;
    m.visible = true;
    const g = m.geometry, P = g.attributes.position, U = g.attributes.uv, C = g.attributes.vcol;
    verts.forEach((v, k) => P.setXYZ(k, v[0], v[1], v[2])); P.needsUpdate = true;
    if (opt.uvs && tex) { opt.uvs.forEach(([u, v], k) => U.setXY(k, u / tex.w, v / tex.h)); U.needsUpdate = true; }
    else if (uv && tex) {
      const { w, h } = tex;
      let [u0, v0, u1, v1] = uv;
      if (opt.flipU) [u0, u1] = [u1, u0];
      if (opt.flipV) [v0, v1] = [v1, v0];
      U.setXY(0, u0 / w, v0 / h); U.setXY(1, u1 / w, v0 / h); U.setXY(2, u0 / w, v1 / h); U.setXY(3, u1 / w, v1 / h); U.needsUpdate = true;
    }
    for (let k = 0; k < 4; k++) { const c = opt.vrgba?.[k] || [255, 255, 255, 255]; C.setXYZW(k, c[0] / 255, c[1] / 255, c[2] / 255, c[3] / 255); }
    C.needsUpdate = true;
    const u = m.material.uniforms;
    u.map.value = tex ? tex.tex : null; u.useMap.value = tex ? 1 : 0; u.texA.value = opt.fix ? 0 : 1;
    u.tint.value.set(color[0] / 128, color[1] / 128, color[2] / 128, Math.max(0, Math.min(1, alpha)));
    const mat = m.material;
    if (blend === 'opaque') { mat.blending = THREE.NoBlending; mat.transparent = false; }
    else if (blend === 'additive') { mat.blending = THREE.CustomBlending; mat.blendSrc = THREE.SrcAlphaFactor; mat.blendDst = THREE.OneFactor; mat.blendEquation = THREE.AddEquation; mat.transparent = true; }
    else { mat.blending = THREE.NormalBlending; mat.transparent = true; }
  }
  /** Axis-aligned screen rectangle (pixels). */
  rect(tex, x0, y0, x1, y1, uv, blend, color, alpha, opt) { this.emit(tex, screen(x0, y0, x1, y1), uv, blend, color, alpha, opt); }
  end() {
    for (let k = this.used; k < this.pool.length; k++) this.pool[k].visible = false;
    this.renderer.render(this.scene, this.camera);
  }
  hide() { this.used = 0; this.end(); }
}

/** Fixed 60 Hz stepping driven by requestAnimationFrame. step() advances one game frame, draw() renders. */
export function runLoop(obj) {
  let last = 0, acc = 0;
  const loop = t => {
    obj.raf = requestAnimationFrame(loop);
    if (!obj.active) { last = t; return; }
    acc += Math.min(200, t - (last || t)); last = t;
    let n = 0;
    while (acc >= 1000 / 60 && n++ < 8) { obj.step(); acc -= 1000 / 60; }
    obj.draw();
    if (n) obj.onFrame?.();
  };
  obj.raf = requestAnimationFrame(loop);
}
