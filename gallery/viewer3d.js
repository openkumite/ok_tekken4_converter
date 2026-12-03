// three.js viewer for converted glTF (.glb) models and stages.
// Shows only files produced by the converter; with nothing loaded it renders
// an empty grid.
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { clone as cloneSkinned } from 'three/addons/utils/SkeletonUtils.js';

// PS2 environment-mapped layers (reflections): the VU1 program generates their UVs from
// the world-space reflection vector R = reflect(view, normal):
//   mode 7 (cylindrical): u = 0.75 - atan2(R.x, R.z) / 2pi,  v = -(R.y + 1) / 2
//   mode 1 (planar):      u = 0.5 + 0.5 R.x,                v = 0.5 + 0.5 R.z  (the view's height x 3 first, VU1 vf2.w)
// then maps them into the cropped texture with uv * scale + offset (extras.ps2_envmap).
// UVs are computed per vertex and interpolated, as on the PS2.
import { applyHelpers } from './ps2rig.js';
import { StageSound } from './stagesound.js';
import { FightUI } from './fightui.js';
export { applyHelpers };

export function applyPs2Env(m) {
  const e = m.userData?.ps2_envmap;
  if (!e || !m.map) return;
  const formula = m.userData.ps2_envmode === 1
    ? 'vec2(0.5 + 0.5 * r.x, 0.5 + 0.5 * r.z)'
    : 'vec2(0.75 - atan(r.x, r.z) / 6.28318530718, -0.5 * r.y - 0.5)';
  // per vertex, like the VU1 program; the GS then interpolates the UVs across the triangle
  m.onBeforeCompile = (sh) => {
    sh.uniforms.envXform = { value: new THREE.Vector4(...e) };
    sh.vertexShader = sh.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec2 vPs2Uv; uniform vec4 envXform;')
      .replace('#include <begin_vertex>', `#include <begin_vertex>
        { vec3 wp = (modelMatrix * vec4(position, 1.0)).xyz;
          vec3 r = reflect(normalize((wp - cameraPosition) * vec3(1.0, ${m.userData.ps2_envmode === 1 ? '3.0' : '1.0'}, 1.0)), normalize(mat3(modelMatrix) * normal));
          vPs2Uv = ${formula} * envXform.xy + envXform.zw; }`);
    sh.fragmentShader = sh.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying vec2 vPs2Uv;')
      .replace('#include <map_fragment>', `
        vec4 sampledDiffuseColor = texture2D(map, vPs2Uv);
        diffuseColor *= sampledDiffuseColor;`);
  };
  m.customProgramCacheKey = () => 'ps2env' + (m.userData.ps2_envmode || 7);
  m.needsUpdate = true;
}

// ---------------------------------------------------------------- fighter lighting (stage_light.rs)
// VU1, per vertex: colour = ambient + sum_i rgb_i max(0, n.d_i) (0..255, 128 = x1), texture * colour / 128 in gamma
// space; three directional lights and an ambient term, directions in world space toward the light.
const SHADOW_LAYER = 5;
function fighterLightUniforms() {
  return { fDir: { value: [new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 1, 0)] },
    fRgb: { value: [new THREE.Vector3(128, 128, 128), new THREE.Vector3(), new THREE.Vector3()] }, fAmb: { value: new THREE.Vector3(32, 32, 32) },
    fOn: { value: 0 } };
}
function gameLitMaterial(src, U, vcol) {
  const m = new THREE.MeshBasicMaterial({ map: src.map || null, color: src.color?.clone() || new THREE.Color(1, 1, 1), vertexColors: vcol,
    transparent: src.transparent, opacity: src.opacity, alphaTest: src.alphaTest, side: src.side, depthWrite: src.depthWrite, blending: src.blending });
  m.name = src.name; m.userData = { ...src.userData };
  // Per-batch options of the fighter models (chr.rs): ps2_spec = [strength, exponent] adds a Phong highlight from
  // light 1 to the vertex colour; ps2_sphere = [su, sv, ou, ov] takes the UVs from the camera-space normal (chrome).
  const spec = m.userData.ps2_spec, sphere = m.userData.ps2_sphere;
  const SU = { fSpec: { value: new THREE.Vector2(...(spec || [0, 1])) }, fSphere: { value: new THREE.Vector4(...(sphere || [1, 1, 0, 0])) } };
  m.onBeforeCompile = sh => {
    Object.assign(sh.uniforms, U, SU);
    if (spec) sh.defines = { ...sh.defines, PS2_SPEC: 1 };
    if (sphere && m.map) sh.defines = { ...sh.defines, PS2_SPHERE: 1 };
    sh.vertexShader = sh.vertexShader
      .replace('#include <common>', '#include <common>\nuniform vec3 fDir[3]; uniform vec3 fRgb[3]; uniform vec3 fAmb; uniform float fOn; uniform vec2 fSpec; uniform vec4 fSphere; varying vec3 vLit;')
      .replace('#include <begin_vertex>', `#include <begin_vertex>
        {
        #if defined( USE_ENVMAP ) || defined( USE_SKINNING )
          vec3 wn = normalize(inverseTransformDirection(transformedNormal, viewMatrix));
        #else
          vec3 wn = normalize(mat3(modelMatrix) * normal);
        #endif
          vec3 c = fAmb;
          for (int i = 0; i < 3; i++) c += fRgb[i] * max(0.0, dot(wn, fDir[i]));
        #ifdef PS2_SPEC
          vec3 wp = (modelMatrix * vec4(transformed, 1.0)).xyz;
          vec3 r = reflect(normalize(wp - cameraPosition), wn);
          c += fRgb[0] * fSpec.x * pow(max(0.0, dot(r, fDir[0])), fSpec.y);
        #endif
        #if defined( PS2_SPHERE ) && defined( USE_SKINNING )
          vec3 vn = normalize(transformedNormal);
          vMapUv = (mapTransform * vec3(vec2(0.5 + 0.5 * vn.x, 0.5 - 0.5 * vn.y) * fSphere.xy + fSphere.zw, 1.0)).xy;
        #endif
          vLit = fOn > 0.5 ? min(c / 128.0, vec3(2.0)) : vec3(1.0);
        }`);
    sh.fragmentShader = sh.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vLit;')
      .replace('#include <color_fragment>', '#include <color_fragment>\n  diffuseColor.rgb *= pow(vLit, vec3(2.2));');
  };
  m.customProgramCacheKey = () => 'ps2fighter' + (spec ? 's' : '') + (sphere && m.map ? 'c' : '');
  return m;
}

export class Viewer {
  constructor(el) {
    this.el = el;
    // alpha channel: GS passes read and write destination alpha (Cs*Ad+Cd masks); reset to 1 after each frame
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    el.appendChild(this.renderer.domElement);
    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(0x1b1e24);
    this.camera = new THREE.PerspectiveCamera(45, 1, 0.01, 20000);
    // false: render every object (default); true: hide nodes beyond the game's draw distance
    this.gameDrawDistance = false;
    this.camera.position.set(0, 1.5, 4);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.target.set(0, 1, 0);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x444455, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.4); sun.position.set(3, 6, 4); this.scene.add(sun);
    this.grid = new THREE.GridHelper(10, 20, 0x555b66, 0x30343c); this.scene.add(this.grid);
    this.clock = new THREE.Clock();
    this.mixer = null; this.action = null; this.root = null; this.helper = null;
    this.speed = 1; this.playing = false;
    // Fly mode (free camera): drag to look, WASD move, Q/E down/up, Shift fast, wheel = speed.
    this.fly = false; this.flySpeed = 5; this.yaw = 0; this.pitch = 0; this.keys = new Set();
    this.initFly();
    new ResizeObserver(() => this.resize()).observe(el);
    this.resize();
    this.renderer.setAnimationLoop(() => this.tick());
  }
  resize() {
    const w = this.el.clientWidth || 1, h = this.el.clientHeight || 1;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h; this.camera.updateProjectionMatrix();
  }
  clear() {
    this.sound?.stop();
    this.fightersOnStage = [];
    if (this.flyby) this.stopFlyby();
    this.crowd = []; this.crowdGroup = null;
    if (this.root) this.scene.remove(this.root);
    if (this.helper) this.scene.remove(this.helper);
    this.root = this.helper = this.mixer = this.action = this.stageMixer = null; this.clips = []; this.texAnims = []; this.scrolls = []; this.steam = null;
  }
  async load(url, { stage = false, camera = null } = {}) {
    this.clear();
    const gltf = await new GLTFLoader().loadAsync(url);
    this.root = gltf.scene; this.clips = gltf.animations || [];
    this.scene.add(this.root);
    this.originalMaterials = new Map();
    this.root.traverse(o => {
      if (!o.isMesh) return;
      if (o.geometry.attributes.color) [].concat(o.material).forEach(m => { m.vertexColors = true; m.needsUpdate = true; });
      // skinned bounds are the rest pose; motions move the body (e.g. the pelvis up 1 m), so do
      // not let frustum culling hide it
      if (o.isSkinnedMesh) o.frustumCulled = false;
      // PS2 overlay passes (lightmaps, glows, reflections): reproduce the GS blend equation
      for (const m of [].concat(o.material)) {
        applyPs2Env(m);
        const mode = m.userData?.ps2_blend;
        if (!mode) continue;
        m.transparent = true; m.depthWrite = false;
        m.polygonOffset = true; m.polygonOffsetFactor = 0; m.polygonOffsetUnits = -1; // minimal: the export lifts each pass above its own base and below later coplanar layers
        if (mode === 'additive') m.blending = THREE.AdditiveBlending;
        // masks before the passes that read them (effect nodes reorder theirs by node index later)
        if (m.userData.ps2_alpha_only) o.renderOrder = 98;
        if (m.userData.ps2_dst_alpha) o.renderOrder = 100000;   // outside effect nodes: after every mask
        if (m.userData.ps2_alpha_only) {
          // RGB 0 additive pass: colour unchanged, frame-buffer alpha = source alpha (mask for a later Cs*Ad+Cd pass)
          Object.assign(m, { blending: THREE.CustomBlending, blendEquation: THREE.AddEquation, blendSrc: THREE.ZeroFactor, blendDst: THREE.OneFactor,
            blendEquationAlpha: THREE.AddEquation, blendSrcAlpha: THREE.OneFactor, blendDstAlpha: THREE.ZeroFactor });
        } else if (m.userData.ps2_dst_alpha) {
          // Cs*Ad + Cd: weighted by the alpha the mask pass left in the frame buffer; alpha kept
          Object.assign(m, { blending: THREE.CustomBlending, blendEquation: THREE.AddEquation, blendSrc: THREE.DstAlphaFactor, blendDst: THREE.OneFactor,
            blendEquationAlpha: THREE.AddEquation, blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor });
        }
        else if (mode === 'multiply') {
          // GS Cd * As; keep the frame-buffer alpha (the canvas has an alpha channel)
          m.blending = THREE.CustomBlending; m.blendSrc = THREE.ZeroFactor; m.blendDst = THREE.SrcAlphaFactor; m.blendEquation = THREE.AddEquation;
          m.blendSrcAlpha = THREE.ZeroFactor; m.blendDstAlpha = THREE.OneFactor; m.blendEquationAlpha = THREE.AddEquation;
          if (m.userData.ps2_alpha_raw) {
            // GS alpha above 0x80 brightens (Cd * As, As up to ~2): texture alpha holds As / 2 (128 = 1.0).
            // Cd * f = Cd * max(f - 1, 0) [src colour x DstColor] + Cd * min(f, 1) [SrcAlpha]
            m.blendSrc = THREE.DstColorFactor;
            const prev = m.onBeforeCompile;
            m.onBeforeCompile = (sh, r) => {
              prev?.call(m, sh, r);
              sh.fragmentShader = sh.fragmentShader.replace('#include <dithering_fragment>', `#include <dithering_fragment>
                { float f = diffuseColor.a * (255.0 / 128.0); gl_FragColor = vec4(vec3(max(f - 1.0, 0.0)), min(f, 1.0)); }`);
            };
            m.customProgramCacheKey = () => 'ps2rawalpha' + (m.userData.ps2_envmode || 0);
          }
        }
        m.needsUpdate = true;
      }
      // PS2 underlay floors: drawn first without depth writes, so the detailed floor covers them
      if (o.parent?.userData?.ps2_underlay || o.userData?.ps2_underlay) {
        o.renderOrder = -10;
        for (const m of [].concat(o.material)) { m.depthWrite = false; m.needsUpdate = true; }
      }
      this.originalMaterials.set(o, o.material);
    });
    this.helper = new THREE.SkeletonHelper(this.root); this.helper.visible = false; this.scene.add(this.helper);
    this.mixer = new THREE.AnimationMixer(this.root);
    this._helpers = null; this._headFwd = null; this._chains = null; this._rigBones = null; this.hands = null; this._fingers = null;
    if (!stage) this.hangChains(true); // capture the chains' rest rotations now (bind pose)
    this.texAnims = []; this.stageMixer = stage ? new THREE.AnimationMixer(this.root) : null;
    const box = new THREE.Box3().setFromObject(this.root), size = box.getSize(new THREE.Vector3()).length() || 1;
    const c = box.getCenter(new THREE.Vector3());
    // Fog stages (GS FOGCOL): background and fog colour, applied to fogged materials only
    const fog = gltf.scene.userData?.ps2_fog;
    this.scene.background = new THREE.Color(0x1b1e24); this.scene.fog = null;
    if (stage && fog) {
      const c = new THREE.Color().setRGB(...fog.color, THREE.SRGBColorSpace);
      this.scene.background = c; this.scene.fog = new THREE.Fog(c, fog.near, fog.far);
    }
    this.root.traverse(o => { if (o.isMesh) for (const m of [].concat(o.material)) { m.fog = !!m.userData?.ps2_fog; m.needsUpdate = true; } });
    if (stage) {
      // Stages are in metres around the arena centre; sky domes make the bounds huge,
      // so start at standing eye height instead of framing everything.
      this.grid.visible = false;
      // Fight-start camera from the game (metres) when available.
      const cam = camera || { eye: [0, 1.7, 6], target: [0, 1, 0] };
      this.camera.fov = 38.5; // game's vertical field of view (VU1 projection constants)
      // backdrop layers follow the camera, as in the game
      this.locked = []; this.lods = []; this.billboards = [];
      this.root.traverse(o => {
        if (o.userData?.camera_locked) this.locked.push(o);
        // light glows: billboards that always face the camera
        if (o.userData?.ps2_billboard) this.billboards.push(o);
        // nodes the game only draws within a camera distance (props, fences, far LODs)
        if (o.userData?.draw_distance && !(o.userData.ps2_fx?.flags & 0x200)) this.lods.push({ o, c: new THREE.Vector3(...o.userData.centre), d: o.userData.draw_distance });
      });
      this.controls.target.set(...cam.target);
      this.fightFocus = new THREE.Vector3(...cam.target).add(new THREE.Vector3(0, 0.15, 0));
      this.startCam = cam;
      this.camera.position.set(...cam.eye);
      this.camera.lookAt(...cam.target);
      this.camera.near = 0.05; this.camera.far = Math.max(20000, size * 4);
      // Texture animations (torch flames): materials list their frame textures in
      // extras.ps2_frames; the game uploads one frame at a time over the texture.
      const anims = new Map();
      this.root.traverse(o => { if (o.isMesh) for (const m of [].concat(o.material)) {
        const f = m.userData?.ps2_frames; if (!f?.length) continue;
        const key = f.join(',');
        if (!anims.has(key)) anims.set(key, { ids: f, fps: m.userData.ps2_fps || 30, mats: new Set() });
        anims.get(key).mats.add(m);
      } });
      for (const a of anims.values()) {
        a.frames = await Promise.all(a.ids.map(i => gltf.parser.getDependency('texture', i)));
        a.k = -1; this.texAnims.push(a);
      }
      // Runtime node effects (stage.rs Fx, draw routine 0x181108): per-node UV scroll and the view-angle /
      // distance fades that scale vertex alpha. Each effect node gets its own material copies.
      this.scrolls = []; this.nodeFx = [];
      this.root.traverse(o => {
        const fx = o.userData?.ps2_fx; if (!fx) return;
        const mats = [];
        const order = +(/node(\d+)/.exec(o.name)?.[1] ?? 0);
        o.traverse(m => { if (!m.isMesh) return;
          m.material = Array.isArray(m.material) ? m.material.map(x => x.clone()) : m.material.clone();
          // destination-alpha masks and the passes that read them must draw in the game's node order
          if ([].concat(m.material).some(x => x.userData?.ps2_alpha_only || x.userData?.ps2_dst_alpha)) m.renderOrder = 100 + order;
          for (const mat of [].concat(m.material)) {
            mats.push({ mat, base: mat.opacity });
            const sc = mat.userData?.ps2_scroll, us = mat.userData?.ps2_uvscale;
            if (sc && mat.map && fx.flags & 0x400) {
              mat.map = mat.map.clone(); mat.map.needsUpdate = true; mat.userData._scroll = true;
              // du, dv: TEX0 page units per 60 Hz frame (added to the lookup coordinate)
              this.scrolls.push({ m: mat, sc: [fx.du * (us?.[0] ?? 1) * 60, fx.dv * (us?.[1] ?? 1) * 60] });
            }
          }
        });
        // effect layers (blended) always fade; on opaque geometry the fades are the game's culling
        // (draw distance, walls hidden from behind), applied only with "Game draw distance"
        this.nodeFx.push({ o, fx, mats, f: 1, effect: mats.length > 0 && mats.every(m => m.mat.transparent), axis: new THREE.Vector2(fx.axis[0], fx.axis[2]).normalize(), c: new THREE.Vector3(...(o.userData.centre || [0, 0, 0])) });
      });
      // UV-scrolled layers outside effect nodes (fallback estimate): own texture copy so the offset does not move other users
      this.root.traverse(o => { if (o.isMesh) for (const m of [].concat(o.material)) {
        const sc = m.userData?.ps2_scroll; if (!sc || !m.map || m.userData._scroll) continue;
        m.map = m.map.clone(); m.map.needsUpdate = true; m.userData._scroll = true; this.scrolls.push({ m, sc });
      } });
      // Steam vents (LABORATORY): placements from the stage's POS table; the game spawns the steam
      // at runtime, so the puffs here (speed, size, life) are an estimate using the stage's smoke texture.
      this.steam = null;
      const steam = gltf.scene.userData?.ps2_steam;
      if (steam?.vents?.length) {
        const src = await gltf.parser.getDependency('material', steam.material);
        const map = src.map?.clone(); if (map) { map.needsUpdate = true; map.offset.set(0, 0); map.repeat.set(1, 1); }
        const group = new THREE.Group(); group.name = 'steam';
        const puffs = [];
        // estimate tuned to the arcade screenshot: cold vapour that leaves the vent, sinks and pools on the floor
        const PER = 14, LIFE = 4.5;
        // soft round falloff: the smoke texture is tiled noise without an edge
        const cv = document.createElement('canvas'); cv.width = cv.height = 64; const cg = cv.getContext('2d');
        const gr = cg.createRadialGradient(32, 32, 0, 32, 32, 32); gr.addColorStop(0, '#fff'); gr.addColorStop(0.5, '#888'); gr.addColorStop(1, '#000');
        cg.fillStyle = gr; cg.fillRect(0, 0, 64, 64);
        const soft = new THREE.CanvasTexture(cv);
        for (const v of steam.vents) {
          const e = new THREE.Euler(v.r[0], v.r[1], v.r[2], 'YXZ');
          const dir = new THREE.Vector3(0, 0, 1).applyEuler(e).normalize();
          for (let i = 0; i < PER; i++) {
            const mat = new THREE.SpriteMaterial({ map, alphaMap: soft, color: new THREE.Color(0.55, 0.6, 0.75), transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, opacity: 0 });
            const sp = new THREE.Sprite(mat); group.add(sp);
            puffs.push({ sp, p: new THREE.Vector3(...v.p), dir, t0: (i / PER) * LIFE + Math.random() * 0.1, spin: Math.random() * 6.28 });
          }
        }
        this.root.add(group);
        this.steam = { puffs, LIFE };
      }
      // Scene animations (stage objects moved at runtime, e.g. BUILDING's helicopters): loop all clips
      for (const clip of this.clips) this.stageMixer.clipAction(clip).play();
      this.stageTime = 0;
    } else {
      this.grid.visible = true;
      this.camera.fov = 45; this.locked = []; this.lods = [];
      this.controls.target.copy(c);
      this.camera.position.copy(c).add(new THREE.Vector3(0, size * 0.2, size * 1.2));
      this.camera.near = Math.max(0.001, size / 5000); this.camera.far = size * 100;
    }
    this.camera.updateProjectionMatrix();
    if (this.fly) this.setFly(true);
    return this.clips.map(a => a.name);
  }
  // Load a second model (e.g. a fighter) into the same scene at the origin.
  async setGuest(url) {
    if (this.guest) { this.scene.remove(this.guest); this.guest = null; }
    if (!url) return;
    const gltf = await new GLTFLoader().loadAsync(url);
    this.guest = gltf.scene; this.scene.add(this.guest);
    // Character origins are at hip height; stand the fighter on the stage floor (y = 0).
    this.guest.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(this.guest);
    if (Number.isFinite(box.min.y)) this.guest.position.y -= box.min.y;
  }
  // Fighters on the stage: placed at the arena's round-start spots (POS area 0, 2 m apart), facing each
  // other, playing the round chains decoded from their move lists (movelist.rs rounds()).
  // stage music and ambient sound (stagesound.js); helicopters are the stage's rig objects in file order
  async startSound(doc, music) {
    this.sound ||= new StageSound();
    await this.sound.start(doc, music, () => {
      const out = [];
      this.root?.traverse(o => { if (/_obj\d+$/.test(o.name) && o.visible) { let m = null; o.traverse(x => { if (x.isMesh && !m) m = x; }); if (m) out.push(m.getWorldPosition(new THREE.Vector3())); } });
      return out;
    });
  }
  stopSound() { this.sound?.stop(); }
  async setFighters(specs, spots) {
    for (const f of this.fightersOnStage || []) f.root.removeFromParent();
    this.fightersOnStage = [];
    if (!this.root) return;
    const root = this.root, loader = new GLTFLoader(), gen = this._fighterGen = (this._fighterGen || 0) + 1;
    this._clipCache ||= new Map();
    const clipsOf = url => { if (!this._clipCache.has(url)) this._clipCache.set(url, loader.loadAsync(url).then(g => new Map(g.animations.map(a => [a.name, a])))); return this._clipCache.get(url); };
    // no arena records (Stage L, Stage P): the game's fallback puts 1P at x = -1 m and 2P at x = +1 m
    const c = this.fightFocus ? this.fightFocus.clone() : new THREE.Vector3();
    const pts = spots ? spots.map(p => new THREE.Vector3(...p)) : [new THREE.Vector3(c.x - 1, c.y - 1.15, c.z), new THREE.Vector3(c.x + 1, c.y - 1.15, c.z)];
    const made = await Promise.all(specs.map(async (spec, i) => {
      if (!spec) return null;
      const [g, own, common, cams] = await Promise.all([loader.loadAsync(spec.url), clipsOf(spec.banks.own.glb), clipsOf(spec.banks.common.glb),
        spec.cams ? fetch(spec.cams).then(r => r.json()).catch(() => null) : null]);
      const group = new THREE.Group(); group.name = `fighter_${i + 1}P`;
      group.add(g.scene);
      const lightU = fighterLightUniforms();
      g.scene.traverse(o => { if (o.isMesh) { o.frustumCulled = false; o.material = [].concat(o.material).map(m => gameLitMaterial(m, lightU, !!o.geometry.attributes.color)); if (o.material.length === 1) o.material = o.material[0]; o.layers.enable(SHADOW_LAYER); } });
      const me = pts[i], other = pts[1 - i];
      group.position.copy(me);
      // converted fighters face local -Z: yaw = atan2(-dx, -dz) towards the opponent
      group.rotation.y = Math.atan2(-(other.x - me.x), -(other.z - me.z));
      const bones = []; g.scene.traverse(o => { const m = /^bone_(\d+)$/.exec(o.name); if (m) bones[+m[1]] = o; });
      return { root: group, spec, bones, cams, lightU, spot: me.clone(), yaw: group.rotation.y, mixer: new THREE.AnimationMixer(g.scene), banks: { own, common }, acts: new Map(), list: [], k: 0, t: 0 };
    }));
    // a newer selection (or another stage) replaced this one while it loaded
    if (this.root !== root || gen !== this._fighterGen) return;
    for (const f of this.fightersOnStage || []) f.root.removeFromParent();
    this.fightersOnStage = made.filter(Boolean);
    for (const f of this.fightersOnStage) { root.add(f.root); this.playChain(f, f.spec.rounds.idle); }
    this.roundSeq = null; this.koSeq = null; this.winPose = false; this.stopFighterCam(); this.stopSceneCam();
    this.ensureUI(); this.ui?.reset(); this.resetHud();
  }
  playChain(f, chain) {
    const items = (chain || []).map(x => {
      if (!x.motion) return null;
      const [bank, slot] = x.motion, name = f.spec.banks[bank].clips.get(slot), clip = name && f.banks[bank].get(name);
      return clip ? { clip, loops: x.loops, camera: x.camera, sounds: x.sounds || [] } : null;
    }).filter(Boolean);
    if (!items.length) return;
    f.list = items.map(it => { if (!f.acts.has(it.clip)) { const a = f.mixer.clipAction(it.clip); a.play(); a.enabled = false; f.acts.set(it.clip, a); } return { act: f.acts.get(it.clip), loops: it.loops, camera: it.camera, sounds: it.sounds }; });
    f.k = 0; f.t = 0;
    this.itemStart(f);
  }
  // a move starts: its camera command (from frame 1) when this fighter is the active one, and a fresh sound pass
  itemStart(f) {
    const it = f.list[f.k]; it.fired = new Set();
    if (it.camera != null && f.active && f.cams?.cameras?.[it.camera]) this.startFighterCam(f, f.cams.cameras[it.camera]);
  }
  // move commands 0xb9..0xbc on their frame: files, or the self / opponent's voice line
  fireSounds(f, it) {
    if (!this.sound?.master || !f.root.visible) return;
    const frame = f.t * 60 + 1;
    it.sounds.forEach((e, i) => {
      if (it.fired.has(i) || e[0] > frame) return;
      it.fired.add(i);
      if (e[1] === 'file') this.sound.playFile(e[2], e[3]);
      else if (e[1] === 'line') {
        const who = e[4] === 'opp' ? this.fightersOnStage.find(x => x !== f) : f;
        this.sound.playFile(who?.spec.lines?.[e[2]]?.[e[3]], 1);
      }
    });
  }
  // fighter camera (flyby.rs decode_bank): keys local to the fighter, world = O + R_y(yaw + pi/2) * local; plays once
  startFighterCam(f, cam) {
    const O = f.root.position.clone();
    this.fcam = { keys: cam.keys, cuts: new Set(cam.cuts), O, rot: f.root.rotation.y + Math.PI / 2, t: 0 };
    this.controls.enabled = false;
  }
  stopFighterCam() { if (this.fcam) { this.fcam = null; this.controls.enabled = !this.flyby; } }
  updateFighterCam(dt) {
    const c = this.fcam; c.t += dt * 60;
    const n = c.keys.length, i = Math.min(n - 1, Math.floor(c.t)), j = Math.min(n - 1, i + 1), u = c.cuts.has(j) ? 0 : c.t - i;
    const k = c.keys[i].map((x, q) => x + (c.keys[j][q] - x) * Math.min(1, u));
    const cs = Math.cos(c.rot), sn = Math.sin(c.rot);
    const w = (x, y, z) => new THREE.Vector3(c.O.x + x * cs + z * sn, c.O.y + y, c.O.z - x * sn + z * cs);
    const eye = w(k[0], k[1], k[2]), tgt = w(k[3], k[4], k[5]);
    this.camera.up.set(0, 1, 0); this.camera.position.copy(eye); this.camera.lookAt(tgt);
    if (Math.abs(this.camera.fov - k[7]) > 1e-3) { this.camera.fov = k[7]; this.camera.updateProjectionMatrix(); }
    // after the last key the view holds (the camera controller goes idle)
  }
  // back to the stage's fight camera
  fightCamera() {
    this.stopFighterCam();
    const c = this.startCam; if (!c) return;
    this.camera.fov = 38.5; this.camera.updateProjectionMatrix();
    this.camera.position.set(...c.eye); this.controls.target.set(...c.target); this.camera.lookAt(...c.target); this.controls.update();
  }
  // ---------------------------------------------------------------- mode-7 scene camera (0x21f548 / 0x21f858)
  // A degree-9 Bezier eye path (mm, fighter-local), target = the anchor O; yaw latched from the anchor fighter on
  // frame 0 (game angle a = three rotation.y - pi); eye_xz = O - lx (cos a, -sin a) - lz (sin a, cos a).
  // Own smoothing 5 % new per frame after the first; submodes 0..2 blend over the fight camera with
  // w = 1 - sin(pi/2 c/60) and end at c = 60; the others hold the path's end and keep tracking O.
  pelvis(f) {
    const b = f.bones?.[0], p = new THREE.Vector3();
    if (b) b.getWorldPosition(p); else p.copy(f.root.position).add(new THREE.Vector3(0, 1, 0));
    return p;
  }
  startSceneCam(sub, opt = {}) {
    const S = this.uiDoc?.scene_cam; if (!S) return false;
    const fs = this.fightersOnStage;
    const paths = { 0: 'round_a', 1: 'round_top', 2: 'round_side', 3: 'intro', 4: 'intro', 6: 'intro', 5: opt.p1Won ? 'ko_p1_won' : 'ko_p2_won' };
    const pts = S.paths[paths[sub]]; if (!pts) return false;
    const anchor = opt.anchor || fs[fs.length - 1];
    this.stopFighterCam();
    this.scam = { sub, pts, anchor, L: opt.length || 60, c: 0, a: anchor.root.rotation.y - Math.PI, eye: null, tgt: null };
    this.controls.enabled = false;
    this.camera.fov = 38.5; this.camera.updateProjectionMatrix();
    return true;
  }
  stopSceneCam() { if (this.scam) { this.scam = null; this.controls.enabled = !this.flyby && !this.fcam; } }
  updateSceneCam(dt) {
    const c = this.scam, fs = this.fightersOnStage;
    c.c += dt * 60;
    if (c.sub <= 2 && c.c >= 60) { this.stopSceneCam(); this.fightCamera(); return; }
    const t = Math.min(1, c.c / c.L), n = c.pts.length - 1;
    // Bernstein form of the degree-9 Bezier
    const l = [0, 0, 0]; let bin = 1;
    for (let i = 0; i <= n; i++) {
      if (i > 0) bin = bin * (n - i + 1) / i;
      const w = bin * t ** i * (1 - t) ** (n - i);
      for (let q = 0; q < 3; q++) l[q] += w * c.pts[i][q];
    }
    let O, ey;
    if (c.sub <= 2) {
      // midpoint of both pelvis points (each at least floor + 968), eye height from P2's floor
      const ps = fs.map(f => { const p = this.pelvis(f).multiplyScalar(1000); p.y = Math.max(p.y, f.root.position.y * 1000 + 968); return p; });
      O = ps.reduce((a, p) => a.add(p), new THREE.Vector3()).multiplyScalar(1 / ps.length);
      ey = l[1] + 500 + c.anchor.root.position.y * 1000;
    } else if (c.sub === 5) {
      O = this.pelvis(c.anchor).multiplyScalar(1000);
      O.y = fs.reduce((a, f) => a + this.pelvis(f).y * 1000, 0) / fs.length;
      ey = l[1] + O.y;
    } else {
      O = this.pelvis(c.anchor).multiplyScalar(1000).add(new THREE.Vector3(0, 300, 0));
      ey = l[1] + O.y - 400;
    }
    const ca = Math.cos(c.a), sa = Math.sin(c.a);
    let eye = new THREE.Vector3(O.x - l[0] * ca - l[2] * sa, ey, O.z + l[0] * sa - l[2] * ca);
    if (c.sub !== 1) eye.y = Math.max(eye.y, c.anchor.root.position.y * 1000 + 200);
    eye.multiplyScalar(0.001); let tgt = O.clone().multiplyScalar(0.001);
    // own smoothing (0x21d9e0, distance preserving): 5 % of the new pose per frame
    if (c.eye) {
      const k = 1 - Math.pow(0.95, dt * 60);
      const d0 = c.eye.distanceTo(c.tgt), d1 = eye.distanceTo(tgt);
      tgt = c.tgt.clone().lerp(tgt, k);
      const dir = c.eye.clone().sub(c.tgt).normalize().lerp(eye.clone().sub(O.clone().multiplyScalar(0.001)).normalize(), k).normalize();
      eye = tgt.clone().addScaledVector(dir, d0 + (d1 - d0) * k);
    }
    c.eye = eye.clone(); c.tgt = tgt.clone();
    // round-start shots fade into the fight camera
    if (c.sub <= 2 && this.startCam) {
      const w = 1 - Math.sin(Math.PI / 2 * Math.min(1, c.c / 60));
      eye.lerp(new THREE.Vector3(...this.startCam.eye), 1 - w); tgt.lerp(new THREE.Vector3(...this.startCam.target), 1 - w);
    }
    this.camera.up.set(0, 1, 0); this.camera.position.copy(eye); this.camera.lookAt(tgt);
  }
  // the 2D layer (banners, announcer, HUD)
  ensureUI() {
    if (!this.ui && this.uiUrl) {
      this.ui = new FightUI(this.el); this.ui.load(this.uiUrl).then(ok => { if (ok) { this.uiDoc = this.ui.doc; this.resetHud(); } });
      this.ui.setMenu(this.menuDoc);
      this.ui.onPause = (k, v) => {
        if (k === 'duck') this.sound?.musicDuck(v);
        if (k === 'quit') { this.playRound('idle'); if (this.ui.hud) this.ui.hud.visible = false; }   // RETURN TO MODE SELECT
      };
      this.ui.onSong = (n, loop) => this.sound?.musicSwitch(n == null ? null : this.songUrl?.(n), loop);
      this.ui.onContinue = () => this.playRound('intro');
    }
    return this.ui;
  }
  // the HUD for the fighters on stage: full health, 60 s, no rounds won, their name plates; shown at once
  resetHud() {
    const h = this.ui?.hud, d = this.uiDoc; if (!h || !d) return;
    const fs = this.fightersOnStage || [];
    h.reset(); h.setFighters([0, 1].map(i => { const sl = fs[i]?.spec.slot; return sl == null ? -1 : d.slot_roster[sl]; }));
    h.visible = this.hudOn !== false && fs.length > 0;
  }
  setHud(on) { this.hudOn = on; if (this.ui?.hud) { this.ui.hud.visible = on && !!this.fightersOnStage?.length && !this.ui.hud.hiddenByWin; } }
  // ---------------------------------------------------------------- fighter lights and shadow
  setStageLight(doc) {
    this.stageLight = doc || null;
    if (!this.shadowRT) {
      this.shadowRT = [0, 1].map(() => new THREE.WebGLRenderTarget(256, 256));
      this.shadowCam = new THREE.OrthographicCamera(-1.6, 1.6, 1.6, -1.6, 0.01, 40);
      this.shadowCam.layers.set(SHADOW_LAYER);
      this.shadowBlack = new THREE.MeshBasicMaterial({ color: 0x000000 });
      // the receiver pass (0x2570b0): each fragment of a receiver floor looks up both silhouettes swept along the
      // shadow direction; empty texels are transparent, silhouette texels darken by the stage's alpha (Cd (1 - A))
      this.shadowMat = new THREE.ShaderMaterial({ transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -4, polygonOffsetUnits: -4,
        uniforms: { sil0: { value: this.shadowRT[0].texture }, sil1: { value: this.shadowRT[1].texture }, vp0: { value: new THREE.Matrix4() }, vp1: { value: new THREE.Matrix4() },
          alpha: { value: new THREE.Vector2() } },
        vertexShader: 'varying vec3 wp; void main() { vec4 w = modelMatrix * vec4(position, 1.0); wp = w.xyz; gl_Position = projectionMatrix * viewMatrix * w; }',
        fragmentShader: `uniform sampler2D sil0, sil1; uniform mat4 vp0, vp1; uniform vec2 alpha; varying vec3 wp;
          float look(sampler2D t, mat4 m, float k) { if (k <= 0.0) return 0.0; vec4 c = m * vec4(wp, 1.0); vec2 uv = c.xy * 0.5 + 0.5;
            if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || c.z > 1.0) return 0.0; return texture2D(t, uv).a * k; }
          void main() { float a = max(look(sil0, vp0, alpha.x), look(sil1, vp1, alpha.y)); if (a <= 0.0) discard; gl_FragColor = vec4(0.0, 0.0, 0.0, a); }`,
        blending: THREE.CustomBlending, blendSrc: THREE.ZeroFactor, blendDst: THREE.OneMinusSrcAlphaFactor, blendEquation: THREE.AddEquation });
    }
  }
  // 0x207b80: ambient and each light index 1..3 blended over the stage records with normalised 1/d weights at the hips
  blendLights(P) {
    const L = this.stageLight, out = { amb: new THREE.Vector3(), dirs: [], rgbs: [] };
    const w = recs => { const ws = recs.map(r => 1 / Math.max(1e-3, P.distanceTo(new THREE.Vector3(...r.pos)))); const t = ws.reduce((a, b) => a + b, 0) || 1; return ws.map(x => x / t); };
    const amb = L.ambient || [];
    w(amb).forEach((k, i) => out.amb.addScaledVector(new THREE.Vector3(...amb[i].rgb), k));
    for (let k = 1; k <= 3; k++) {
      const recs = (L.lights || []).filter(r => r.index === k);
      const d = new THREE.Vector3(), c = new THREE.Vector3();
      w(recs).forEach((q, i) => { d.addScaledVector(new THREE.Vector3(...recs[i].dir), q); c.addScaledVector(new THREE.Vector3(...recs[i].rgb), q); });
      out.dirs.push(d.lengthSq() ? d.normalize() : new THREE.Vector3(0, 1, 0)); out.rgbs.push(c);
    }
    return out;
  }
  // the intro / round-end / win rig (0x2c61c0): key 127.5 from the camera, fills 63.75 behind, ambient 19.2;
  // M = R(v) R(key)^T with R(u) = Rz(atan2(u.y, u.x)) Ry(atan2(-u.z, |u.xy|)) taking +X to u, v = eye - target
  rigLights() {
    const rig = this.stageLight.camera_rig;
    const R = u => new THREE.Matrix4().makeRotationZ(Math.atan2(u.y, u.x)).multiply(new THREE.Matrix4().makeRotationY(Math.atan2(-u.z, Math.hypot(u.x, u.y))));
    const tgt = this.scam?.tgt || this.controls.target;
    const v = this.camera.position.clone().sub(this._camTarget || tgt).normalize();
    const M = R(v).multiply(R(new THREE.Vector3(...rig.key.dir)).transpose());
    const ls = [rig.key, ...rig.fills];
    return { amb: new THREE.Vector3(rig.ambient, rig.ambient, rig.ambient), dirs: ls.map(l => new THREE.Vector3(...l.dir).applyMatrix4(M).normalize()), rgbs: ls.map(l => new THREE.Vector3(l.rgb, l.rgb, l.rgb)) };
  }
  updateFighterLights() {
    if (!this.stageLight) { for (const f of this.fightersOnStage) f.lightU.fOn.value = 0; return; }
    const rig = this.roundSeq || this.winPose;
    for (const f of this.fightersOnStage) {
      const P = f.root.position.clone().add(new THREE.Vector3(0, 1, 0));
      const l = rig ? this.rigLights() : this.blendLights(P), U = f.lightU;
      U.fAmb.value.copy(l.amb); l.dirs.forEach((d, i) => U.fDir.value[i].copy(d)); l.rgbs.forEach((c, i) => U.fRgb.value[i].copy(c)); U.fOn.value = 1;
    }
  }
  // 0x257a60: the fighter rendered into a 256 px texture (3.2 m square) with an orthographic view along the
  // stage's shadow direction, then swept along it onto the floor; alpha = the stage's darkness (0x2daf70)
  // receiver floors (stage node byte +0xa0 = 1, export_stage.rs ps2_shadow_recv): an overlay copy of each mesh
  // drawn with the shadow material; stages without receivers (LABORATORY, Stages M-P) show no shadow, as in the game
  attachShadowReceivers() {
    if (this._recvRoot === this.root) return;
    this._recvRoot = this.root; this.shadowRecv = [];
    this.root?.traverse(o => {
      if (!o.userData?.ps2_shadow_recv) return;
      o.traverse(x => { if (x.isMesh && !x.userData.shadowOverlay) { const m = new THREE.Mesh(x.geometry, this.shadowMat); m.userData.shadowOverlay = true; m.renderOrder = 50; m.frustumCulled = false; x.add(m); this.shadowRecv.push(m); } });
    });
  }
  // BEACH / JUNGLE: the shadow fades out across the shoreline (stage_light.rs water_fade)
  shoreFade(p) {
    const s = this.stageLight?.shore; if (!s) return 1;
    const P = s.points, ax = s.axis === 'x';
    const [u, w] = ax ? [p.z, p.x] : [p.x, p.z];          // along the line, across it
    const at = q => ax ? [q[1], q[0]] : [q[0], q[1]];
    let i = 0; while (i < P.length - 2 && u > at(P[i + 1])[0]) i++;
    const [u0, w0] = at(P[i]), [u1, w1] = at(P[i + 1]);
    const ws = w0 + (w1 - w0) * (u1 === u0 ? 0 : (u - u0) / (u1 - u0));
    return Math.min(1, Math.max(0, 1 - (w - ws) / s.fade));
  }
  // 0x257a60: each fighter rendered into a 256 px texture (3.2 m square) with an orthographic view along the
  // stage's shadow direction (0x257748), then projected onto the receivers; alpha = the stage's darkness (0x2daf70)
  renderShadows() {
    this.attachShadowReceivers();
    const L = this.stageLight, D = L?.shadow_dir ? new THREE.Vector3(...L.shadow_dir).normalize() : new THREE.Vector3(0, 1, 0);
    const fs = this.fightersOnStage || [], U = this.shadowMat.uniforms;
    const on = !!(L && this.shadowsOn !== false && L.shadow_alpha > 0 && this.shadowRecv?.length);
    for (const m of this.shadowRecv || []) m.visible = on;
    if (!on) return;
    [0, 1].forEach(i => {
      const f = fs[i];
      U.alpha.value.setComponent(i, f && f.root.visible ? L.shadow_alpha * this.shoreFade(f.root.position) : 0);
      if (!U.alpha.value.getComponent(i)) return;
      const c = f.root.position.clone().add(new THREE.Vector3(0, 0.9, 0));
      this.shadowCam.position.copy(c).addScaledVector(D, 20); this.shadowCam.up.set(0, 0, 1); if (Math.abs(D.z) > 0.9) this.shadowCam.up.set(1, 0, 0);
      this.shadowCam.lookAt(c); this.shadowCam.updateMatrixWorld(); this.shadowCam.updateProjectionMatrix();
      U['vp' + i].value.multiplyMatrices(this.shadowCam.projectionMatrix, this.shadowCam.matrixWorldInverse);
      for (const g of fs) g.root.traverse(o => { if (o.isMesh) o.layers[g === f ? 'enable' : 'disable'](SHADOW_LAYER); });
      const r = this.renderer, bg = this.scene.background, ov = this.scene.overrideMaterial;
      this.scene.background = null; this.scene.overrideMaterial = this.shadowBlack;
      r.setRenderTarget(this.shadowRT[i]); r.setClearColor(0x000000, 0); r.clear(); r.render(this.scene, this.shadowCam); r.setRenderTarget(null);
      this.scene.background = bg; this.scene.overrideMaterial = ov;
    });
  }
  setShadows(on) { this.shadowsOn = on; }
  place(f, p, visible, active) { f.root.position.copy(p); f.root.rotation.y = f.yaw; f.root.visible = visible; f.active = active; }
  // the dispatcher's outcomes for a situation, picked with the game's odds (random selector over 840 values)
  pickOutcome(list) {
    if (!list?.length) return null;
    let r = Math.random();
    for (const o of list) { r -= o.p; if (r <= 0) return o.chain; }
    return list[list.length - 1].chain;
  }
  // The game's round flow (research_fcam): each intro alone at the area's centre (P1 then P2, the other one
  // hidden), then both at their start spots for the fight; a match win shows the winner alone at the centre.
  /** START / buttons for the pause menu and the continue screen. Returns true when the key was used. */
  fightKey(e) {
    const ui = this.ui; if (!ui || !this.fightersOnStage?.length) return false;
    const map = { Escape: 'start', KeyP: 'start', ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'ok', Space: 'ok', KeyX: 'ok', KeyZ: 'ok' };
    const a = map[e.code]; if (!a) return false;
    if (ui.cont) return ui.continueInput(a);
    if (ui.paused) { ui.pause.input(a); return true; }
    if (a === 'start' && !this.fly && ui.pause && !this.winPose && ui.doc) return ui.pause.open(this.pauseVariant ?? 0, this.fightersOnStage.map(f => f.spec.slot));
    return false;
  }
  playRound(kind) {
    const fs = this.fightersOnStage || []; if (!fs.length) return;
    if (kind === 'cont') { this.playRound('p2'); this.contSeq = { t: 0, until: (120 + 300) / 60 }; return; }
    this.contSeq = null; if (this.ui) { if (this.ui.cont) this.ui.onSong?.(null); this.ui.cont = null; if (this.ui.paused) this.ui.pause.close(); }
    const centre = fs.length === 2 ? fs[0].spot.clone().add(fs[1].spot).multiplyScalar(0.5) : fs[0].spot.clone();
    const pick = (f, role) => role === 'idle' ? f.spec.rounds.idle
      : this.pickOutcome(role === 'win' && this.winButton ? f.spec.rounds.win_button?.[this.winButton - 1] : f.spec.rounds[role]);
    this.roundSeq = null; this.stopSceneCam(); this.ensureUI(); this.ui?.reset(); this.koSeq = null; this.winPose = false;
    if (this.ui) this.ui.sound = this.sound;
    const hud = this.ui?.hud; if (hud) hud.hiddenByWin = false;
    if (kind === 'intro') {
      this.resetHud();
      this.sound?.musicResume();
      this.roundSeq = { steps: fs.map((_, i) => i), at: -1, centre, pick };
      this.nextIntro();
      return;
    }
    if (kind === 'p1' || kind === 'p2') {
      // K.O. (0x1bbc70): the line and banner with both still at their spots; the replay is skipped, then after
      // 120 frames the winner's pose alone at the centre with the name voice and "<NAME> WINS" (0x1bb840)
      const w = kind === 'p1' ? 0 : Math.min(1, fs.length - 1);
      fs.forEach(f => { this.place(f, f.spot, true, false); this.playChain(f, pick(f, 'idle')); });
      if (!this.fcam) this.fightCamera();
      this.ui?.ko(0);
      if (hud) { hud.counting = false; hud.setHp(1 - w, 0); hud.winRound(w); }
      if (this.crowd?.length) for (const c of this.crowd) this.react(c, 'cheer');
      this.sound?.matchEnd();
      this.koSeq = { t: 0, until: (this.uiDoc?.timeline.replay ?? 120) / 60, run: () => {
        fs.forEach((f, i) => { if (i === w) { this.place(f, centre, true, true); this.playChain(f, pick(f, 'win')); } else { this.place(f, centre, false, false); this.playChain(f, pick(f, 'lose')); } });
        // the match-win scene camera (sub 6) unless the win move starts its own camera
        if (!this.fcam) { const me = fs[w], d = me.list[0]?.act.getClip().duration ?? 5; this.startSceneCam(6, { anchor: me, length: Math.trunc(d * 60 * 300 / 250) || 300 }); }
        this.winPose = true;
        if (fs[w]?.spec.slot != null) this.ui?.result(fs[w].spec.slot);
        // the HUD hides from the match-win pose (phase 9) on
        if (hud) { hud.visible = false; hud.hiddenByWin = true; }
      } };
      return;
    }
    fs.forEach(f => { this.place(f, f.spot, true, false); this.playChain(f, pick(f, 'idle')); });
    this.fightCamera(); this.sound?.musicResume();
    if (hud && this.hudOn !== false) hud.visible = true;
  }
  nextIntro() {
    const s = this.roundSeq, fs = this.fightersOnStage; s.at++;
    if (s.at >= s.steps.length) {
      // phase 4, round start: both at their spots in stance; a random round-start shot (0, 1 top-down, 2 side;
      // the stage mask swaps the top-down shot for the side shot) fading into the fight camera; the banners
      this.roundSeq = null;
      fs.forEach(f => { this.place(f, f.spot, true, false); this.playChain(f, f.spec.rounds.idle); });
      this.fightCamera();
      let sub = Math.floor(Math.random() * 3);
      if (sub === 1 && ((this.uiDoc?.scene_cam.no_top_mask[this.stageIndex] ?? 0) & 1)) sub = 2;
      if (fs.length === 2) this.startSceneCam(sub, { anchor: fs[1], length: 60 });
      this.ui?.roundStart(1, false);
      this.ui?.at(this.uiDoc?.timeline.control ?? 151, () => { if (this.ui.hud) this.ui.hud.counting = true; });
      return;
    }
    const me = fs[s.steps[s.at]];
    fs.forEach(f => this.place(f, s.centre, f === me, f === me));
    this.stopFighterCam(); this.stopSceneCam();
    this.playChain(me, s.pick(me, 'intro'));
    // the phase ends when the intro move reaches its last frame
    s.until = me.list[0]?.act.getClip().duration ?? 2;
    s.who = me; s.t = 0;
    // no camera command in the intro: the intro scene camera (sub 3 / 4), 5/3 of the move long
    if (!this.fcam && !this.startSceneCam(3 + s.at, { anchor: me, length: Math.trunc(s.until * 60 * 250 / 150) })) this.fightCamera();
  }
  updateFighters(dt) {
    for (const f of this.fightersOnStage) {
      if (!f.list.length) continue;
      f.t += dt;
      const cur = f.list[f.k], d = cur.act.getClip().duration;
      if (f.t >= d) {
        if (cur.loops) f.t %= Math.max(d, 1e-3);
        else if (f.k + 1 < f.list.length) { f.k++; f.t = 0; }
        else f.t = d;   // hold the last frame
      }
      if (f.list[f.k] !== cur) this.itemStart(f);
      else if (cur.loops && f.t < dt) cur.fired = new Set();
      this.fireSounds(f, f.list[f.k]);
      for (const x of f.list) x.act.enabled = false;
      const a = f.list[f.k].act; a.enabled = true; a.weight = 1; a.time = Math.min(f.t, a.getClip().duration);
      f.mixer.update(0);
      applyHelpers(THREE, f.bones);
    }
  }
  // 0x1814e4..0x181dcc: alpha factor of effect nodes. Angle fade (0x100): XZ cosine between the view
  // direction (eye - look-at) and the node's Z axis, eased 0.1 per frame; distance fade (0x200) only when the
  // angle factor is 1; below 1/255 the node is not drawn.
  updateNodeFx(dt) {
    const fwd = this.camera.getWorldDirection(new THREE.Vector3());
    const view = new THREE.Vector2(-fwd.x, -fwd.z).normalize();
    for (const n of this.nodeFx) {
      const { fx } = n;
      if (!n.effect && !this.gameDrawDistance) { n.o.visible = true; continue; }
      let f = 1;
      if (fx.flags & 0x100) {
        let d = view.dot(n.axis), a = fx.a, b = fx.b;
        if (a <= b) { d = -d; a = -a; b = -b; }
        const t = d - b <= a - b ? (d - b) / (a - b) : 1;
        const step = 6 * dt;   // 0.1 per 60 Hz frame
        n.f += Math.max(-step, Math.min(step, Math.max(0, Math.min(1, t)) - n.f));
        f = n.f;
      }
      if (fx.flags & 0x200 && f >= 1) {
        const dist = this.camera.position.distanceTo(n.c);
        f = fx.near < fx.far ? (dist <= fx.near ? 1 : (fx.far - dist) / (fx.far - fx.near)) : (dist >= fx.near ? 1 : (dist - fx.far) / (fx.near - fx.far));
      }
      f = Math.max(0, Math.min(1, f));
      if (f < 0.00392) f = 0;
      n.o.visible = f > 0 && n.o.userData.vfxHidden !== true;
      for (const { mat, base } of n.mats) if (mat.transparent) mat.opacity = base * f;
    }
  }
  // Animated stage objects (stage_obj.rs): people placed from the stage's POS records, each playing a start
  // chain of its move list (picked at random, like the game's per-object selector) from a random start frame,
  // then looping. Helicopters and other rigs are the stage's own animated nodes (*_obj<n>).
  async loadStageObjects(doc) {
    this.crowd = [];
    if (this.crowdGroup) { this.crowdGroup.removeFromParent(); this.crowdGroup = null; }
    if (!doc || !this.root) return 0;
    const root = this.root, loader = new GLTFLoader();
    const group = new THREE.Group(); group.name = 'stage_objects'; group.visible = this.objectsOn !== false;
    const clips = {};
    await Promise.all(Object.entries(doc.clips || {}).map(async ([set, c]) => {
      const g = await loader.loadAsync(c.file);
      clips[set] = Object.fromEntries(g.animations.map(a => [a.name, a]));
    }));
    const models = {};
    await Promise.all(Object.entries(doc.models || {}).map(async ([k, f]) => { models[k] = (await loader.loadAsync(f)).scene; }));
    if (this.root !== root) return 0;   // another stage was opened meanwhile
    for (const o of doc.crowd || []) {
      const src = models[o.model], set = clips[o.set]; if (!src || !set) continue;
      const obj = cloneSkinned(src);
      obj.position.set(...o.position); obj.quaternion.set(...o.rotation);
      obj.traverse(m => { if (m.isMesh) { m.frustumCulled = false; [].concat(m.material).forEach(x => { if (x.map) x.map.colorSpace = THREE.SRGBColorSpace; }); } });
      group.add(obj);
      const c = { obj, o, set, mixer: new THREE.AnimationMixer(obj), acts: new Map(), list: [], k: 0, t: 0, loop: 0 };
      c.head = obj.getObjectByName('cb_2'); c.headRest = c.head?.quaternion.clone();
      if (!this.pickChain(c)) continue;
      this.crowd.push(c);
    }
    root.add(group); this.crowdGroup = group;
    this.updateCrowd(0);
    return this.crowd.length;
  }
  // play a motion list; loop = index to restart from, or null to return to the start chain afterwards (move 1)
  playList(c, motions, loop, t = 0) {
    const clips = motions.map(mi => c.set['m' + mi]);
    if (!clips.length || clips.some(x => !x)) return false;
    c.list = clips.map(clip => { if (!c.acts.has(clip)) { const a = c.mixer.clipAction(clip); a.play(); a.enabled = false; c.acts.set(clip, a); } return c.acts.get(clip); });
    c.k = 0; c.t = Math.min(t, clips[0].duration); c.loop = loop;
    return true;
  }
  // move 1: the game picks a start chain per object (random selector) and a random start frame (command 0x8066)
  pickChain(c) {
    const ch = c.o.chains[Math.floor(Math.random() * c.o.chains.length)];
    c.reacting = false;
    return this.playList(c, ch.motions, ch.loop ?? ch.motions.length - 1, Math.floor(Math.random() * Math.max(1, ch.random_start)) / 60);
  }
  react(c, kind) {
    const alts = c.o[kind]; if (!alts?.length || c.reacting) return;
    if (this.playList(c, alts[Math.floor(Math.random() * alts.length)], null)) c.reacting = kind;
  }
  /** Requirement 0x83 (a global flag the game sets around a round's end): spectators that have a cheer move cheer. */
  crowdCheer() { for (const c of this.crowd || []) this.react(c, 'cheer'); this.sound?.hitCheer(); }
  /** Points that make nearby spectators flinch (requirement 0x1a/0x1b: a fighter within the move's distance). */
  flinchSources() {
    const out = (this.fightersOnStage || []).map(f => f.root.getWorldPosition(new THREE.Vector3()));
    if (this.fly) out.push(this.camera.position.clone());
    return out;
  }
  // spectators aim their head at the fight (0x1b9edc: look-at point 1.15 m up); the rest pose is the RAM pose
  lookTarget() {
    const f = this.fightersOnStage;
    if (f?.length) { const p = new THREE.Vector3(); f.forEach(x => p.add(x.root.getWorldPosition(new THREE.Vector3()))); return p.divideScalar(f.length).add(new THREE.Vector3(0, 1.15, 0)); }
    return this.fightFocus || null;
  }
  updateCrowd(dt) {
    const src = this.flinchSources(), target = this.lookTarget();
    const qa = new THREE.Quaternion(), qb = new THREE.Quaternion(), v = new THREE.Vector3(), lim = THREE.MathUtils.degToRad(60);
    for (const c of this.crowd) {
      if (src.length && c.o.flinch?.length && !c.reacting) {
        const p = c.obj.position;
        if (src.some(s => Math.hypot(s.x - p.x, s.z - p.z) < (c.o.flinch_m || 0.7))) this.react(c, 'flinch');
      }
      c.t += dt;
      for (let guard = 0; guard < 8; guard++) {
        const d = c.list[c.k].getClip().duration;
        if (c.t < d || d <= 0) break;
        c.t -= d;
        if (c.k + 1 < c.list.length) c.k++;
        else if (c.loop == null) { this.pickChain(c); c.t = 0; break; }
        else c.k = c.loop;
      }
      for (const a of c.acts.values()) a.enabled = false;
      const a = c.list[c.k]; a.enabled = true; a.time = c.t; a.weight = 1;
      c.mixer.update(0);
      if (c.head && target) {
        c.head.quaternion.copy(c.headRest);
        c.obj.updateMatrixWorld(true);
        const hq = c.head.getWorldQuaternion(qa);
        // the face's axis in head space: the object's forward (+Z faces the fight) at the rest pose
        if (!c.faceLocal) c.faceLocal = new THREE.Vector3(0, 0, 1).applyQuaternion(c.obj.quaternion).applyQuaternion(hq.clone().invert());
        const fwd = c.faceLocal.clone().applyQuaternion(hq);
        const want = v.copy(target).sub(c.head.getWorldPosition(new THREE.Vector3())).normalize();
        const ang = fwd.angleTo(want);
        if (ang > 1e-3) {
          const turn = qb.setFromUnitVectors(fwd, want);
          if (ang > lim) turn.slerp(new THREE.Quaternion(), 1 - lim / ang);
          const pw = c.head.parent.getWorldQuaternion(new THREE.Quaternion());
          c.head.quaternion.copy(pw.invert().multiply(turn.multiply(hq)));
        }
      }
    }
  }
  // Stage camera fly-through (section 12, flyby.rs): one smoothed key per 60 Hz frame, looping
  async playFlyby(url) {
    if (!url) return false;
    const data = await (await fetch(url)).json();
    this.flyby = { keys: data.keys, cuts: new Set(data.cuts), t: 0, fov: this.camera.fov };
    this.controls.enabled = false;
    return true;
  }
  stopFlyby() {
    if (!this.flyby) return;
    this.camera.fov = this.flyby.fov; this.camera.up.set(0, 1, 0); this.camera.updateProjectionMatrix();
    this.flyby = null; this.controls.enabled = true;
    // continue orbiting around where the shot looked
    const d = new THREE.Vector3(); this.camera.getWorldDirection(d);
    this.controls.target.copy(this.camera.position).addScaledVector(d, 5); this.controls.update();
  }
  updateFlyby(dt) {
    const f = this.flyby, n = f.keys.length;
    f.t = (f.t + dt * 60) % n;
    const i = Math.floor(f.t), j = (i + 1) % n, u = f.t - i;
    const a = f.keys[i], b = f.keys[j];
    // no blending across shot cuts or the loop point
    const w = f.cuts.has(j) || j === 0 ? 0 : u;
    const k = a.map((x, c) => x + (b[c] - x) * w);
    const eye = new THREE.Vector3(k[0], k[1], k[2]), tgt = new THREE.Vector3(k[3], k[4], k[5]);
    // roll about the view axis: up = cos(r) Y + sin(r) (cos h, 0, -sin h), h = heading of the view
    const h = Math.atan2(tgt.x - eye.x, tgt.z - eye.z), r = k[6];
    this.camera.up.set(Math.sin(r) * Math.cos(h), Math.cos(r), -Math.sin(r) * Math.sin(h));
    this.camera.position.copy(eye); this.camera.lookAt(tgt);
    if (Math.abs(this.camera.fov - k[7]) > 1e-3) { this.camera.fov = k[7]; this.camera.updateProjectionMatrix(); }
  }
  setObjects(on) {
    this.objectsOn = on;
    if (this.crowdGroup) this.crowdGroup.visible = on;
    // runtime rigs of the stage file (helicopters, panels)
    this.root?.traverse(o => { if (/_obj\d+$/.test(o.name)) o.visible = on; });
  }
  setVfx(on) { this.root?.traverse(o => { if (o.userData.vfx) o.visible = on; }); }
  setSkeleton(on) { if (this.helper) this.helper.visible = on; }
  setWireframe(on) { this.root?.traverse(o => { if (o.isMesh) [].concat(o.material).forEach(m => m.wireframe = on); }); }
  setUvChecker(on) {
    if (!this.root) return;
    if (!this.checker) {
      const c = document.createElement('canvas'); c.width = c.height = 256; const g = c.getContext('2d');
      for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) { g.fillStyle = (x + y) % 2 ? '#e5483e' : '#f2f2f2'; g.fillRect(x * 32, y * 32, 32, 32); }
      const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; t.flipY = false;
      this.checker = new THREE.MeshStandardMaterial({ map: t });
    }
    this.root.traverse(o => { if (o.isMesh) o.material = on ? this.checker : this.originalMaterials.get(o); });
  }
  // Load animation clips from another glTF and bind them to the current model by node name.
  // keep: optional Set of clip names to take; prefix renames them; append adds to the current list
  async loadClips(url, { keep = null, prefix = null, append = false } = {}) {
    const gltf = await new GLTFLoader().loadAsync(url);
    let clips = gltf.animations || [];
    if (keep) clips = clips.filter(c => keep.has(c.name));
    if (prefix) clips.forEach(c => { c.name = c.name.replace(/^motion_/, prefix); });
    clips = clips.map(c => this.withHelpers(c));
    this.clips = append ? (this.clips || []).concat(clips) : clips;
    this.mixer?.stopAllAction();
    return this.clips.map(a => a.name);
  }
  // Helper (twist) bones that duplicate a main joint (same parent, offset and rest rotation, e.g.
  // upper-arm and forearm twist bones) follow that joint; the game sets them in a procedural
  // solver (ELF 0x251e30) after the motion, and left at rest they stretch the forearms and hips.
  helperPairs() {
    if (this._helpers) return this._helpers;
    const bones = new Map();
    this.root?.traverse(o => { const m = /^bone_(\d+)$/.exec(o.name); if (m) bones.set(+m[1], o); });
    const pairs = [];
    for (const [h, hb] of bones) {
      if (h < 21) continue;
      for (const [k, kb] of bones) {
        if (k >= 21 || kb.parent !== hb.parent) continue;
        const len = Math.max(kb.position.length(), 1e-6);
        if (hb.position.distanceTo(kb.position) < 0.01 * len && hb.quaternion.angleTo(kb.quaternion) < 0.01) { pairs.push([h, k]); break; }
      }
    }
    return (this._helpers = pairs);
  }
  withHelpers(clip) {
    const name = i => `bone_${String(i).padStart(3, '0')}.quaternion`;
    const extra = [];
    for (const [h, k] of this.helperPairs()) {
      const t = clip.tracks.find(t => t.name === name(k));
      if (t && !clip.tracks.some(x => x.name === name(h))) { const c = t.clone(); c.name = name(h); extra.push(c); }
    }
    return extra.length ? new THREE.AnimationClip(clip.name, clip.duration, clip.tracks.concat(extra)) : clip;
  }
  // Attachment chains: belt tails (rooted at the hips), hair (Lei's ponytail) and other cloth the
  // game simulates. Here each chain is a damped hanging chain: its joints follow the animated body,
  // swing under gravity and are pulled back towards their rigidly attached position, then the bones
  // are turned to the simulated shape. Held items (slot 1000+) stay rigid.
  hangChains(init = false) {
    if (!this._chains) {
      this._chains = [];
      this.root?.updateMatrixWorld(true);
      this.root?.traverse(o => {
        const ud = o.userData;
        if (!ud?.ps2_attach || o.parent?.userData?.ps2_attach || (ud.ps2_slot ?? 0) >= 1000) return;
        const bones = [o];
        for (let c = o; ; ) { const n = c.children.find(k => k.userData?.ps2_attach); if (!n) break; bones.push(n); c = n; }
        if (bones.length < 2) return;
        // the last bone has no child: give it a tip one segment further along its own direction
        const tipLocal = bones[bones.length - 1].position.clone().length() > 1e-6 ? bones[bones.length - 1].position.clone() : new THREE.Vector3(1, 0, 0);
        this._chains.push({ bones, bind: bones.map(b => b.quaternion.clone()), tipLocal, p: null, q: null });
      });
    }
    if (init) return;
    const dt = Math.min(this._dt || 1 / 60, 1 / 30);
    const g = new THREE.Vector3(0, -9.8, 0);
    const wp = o => o.getWorldPosition(new THREE.Vector3());
    for (const ch of this._chains) {
      const { bones, bind } = ch;
      // rigid pose: attached bones at their bind local rotations
      bones.forEach((b, i) => b.quaternion.copy(bind[i]));
      bones[0].updateMatrixWorld(true);
      const last = bones[bones.length - 1];
      const rigid = bones.map(wp).concat([ch.tipLocal.clone().applyMatrix4(last.matrixWorld)]);
      const len = rigid.slice(1).map((v, i) => v.distanceTo(rigid[i]));
      if (!ch.p || ch.p[0].distanceTo(rigid[0]) > 1.0) { ch.p = rigid.map(v => v.clone()); ch.q = rigid.map(v => v.clone()); }
      const p = ch.p, q = ch.q;
      p[0].copy(rigid[0]); q[0].copy(rigid[0]);
      for (let i = 1; i < p.length; i++) {
        const v = p[i].clone().sub(q[i]).multiplyScalar(0.9);        // velocity, damped
        q[i].copy(p[i]);
        p[i].add(v).addScaledVector(g, dt * dt);
        // the files store these tails sticking out (the game lets them fall): pull each joint towards
        // a hanging pose, mostly down and a little outwards along the tail's rigid direction (keeps
        // belt tails off the legs and hair off the neck)
        const out = rigid[i].clone().sub(rigid[i - 1]); out.y = 0;
        const dir = out.lengthSq() > 1e-8 ? out.normalize().multiplyScalar(0.35) : out;
        dir.y -= 1;
        const hang = p[i - 1].clone().addScaledVector(dir.normalize(), len[i - 1]);
        p[i].lerp(hang, 0.15);
      }
      for (let it = 0; it < 2; it++) for (let i = 1; i < p.length; i++) {
        const d = p[i].clone().sub(p[i - 1]); const L = d.length() || 1e-6;
        p[i].copy(p[i - 1]).addScaledVector(d, len[i - 1] / L);      // keep segment lengths
      }
      // turn each bone so its segment points at the simulated joint
      for (let i = 0; i < bones.length; i++) {
        const b = bones[i];
        b.parent.updateMatrixWorld(true); b.updateMatrixWorld(true);
        const from = (i + 1 < bones.length ? wp(bones[i + 1]) : ch.tipLocal.clone().applyMatrix4(b.matrixWorld)).sub(wp(b)).normalize();
        const to = p[i + 1].clone().sub(p[i]).normalize();
        const turn = new THREE.Quaternion().setFromUnitVectors(from, to);
        const bw = b.getWorldQuaternion(new THREE.Quaternion());
        const pw = b.parent.getWorldQuaternion(new THREE.Quaternion());
        b.quaternion.copy(pw.invert().multiply(turn.multiply(bw)));
        b.updateMatrixWorld(true);
      }
    }
  }
  // Hand poses (the fighter's hand bank, 32 poses): left hand = pose `left`, right hand = pose
  // `right` mirrored per joint like the game (0x184028). Defaults: the game's reset poses.
  // manual: true when the Hands menu picked a fixed pose (overrides the moves' hand commands)
  setHands(data, left = data?.default?.left ?? 2, right = data?.default?.right ?? 1, manual = false) { this.hands = data; this.handPose = { left, right, manual }; }
  // timelines: clip name -> [[frame, hand (0 both, 1 right, 2 left, 3 reset), pose, blend], ...]
  setHandTimelines(map) { this.handTimelines = map || {}; }
  // Hand state at the current clip frame: replay the move's commands frame by frame like the game
  // (a command at frame f shows at (f - 1) / 60 s; blend b: out = slerp(out, target, 1 / b) per frame, b counting down).
  handState() {
    const h = this.hands, P = h.poses;
    const ev = !this.handPose.manual && this.action ? this.handTimelines?.[this.action.getClip().name] : null;
    if (!ev?.length) return [P[this.handPose.left] || P[0], P[this.handPose.right] || P[0]];
    const F = Math.floor(this.action.time * 60) + 1;
    const cur = [P[h.default.left].map(q => q.slice()), P[h.default.right].map(q => q.slice())];
    const tgt = [cur[0], cur[1]], cnt = [0, 0];
    const q = new THREE.Quaternion(), r = new THREE.Quaternion();
    for (let f = 1; f <= F; f++) {
      for (const [fr, hand, pose, blend] of ev) {
        if (fr !== f) continue;
        const sides = hand === 0 || hand === 3 ? [0, 1] : hand === 2 ? [0] : [1];
        for (const s of sides) { tgt[s] = P[hand === 3 ? (s === 0 ? h.default.left : h.default.right) : pose] || tgt[s]; cnt[s] = Math.max(1, blend); }
      }
      for (const s of [0, 1]) {
        if (cnt[s] <= 0) continue;
        const t = 1 / cnt[s]; cnt[s]--;
        cur[s] = cur[s].map((a, i) => { q.set(...a); r.set(...tgt[s][i]); q.slerp(r, t); return [q.x, q.y, q.z, q.w]; });
      }
    }
    return cur;
  }
  applyHands() {
    const h = this.hands; if (!h?.poses?.length) return;
    if (!this._fingers) { this._fingers = []; this.root.traverse(o => { const m = /^bone_(\d+)$/.exec(o.name); if (m) this._fingers[+m[1]] = o; }); }
    const [L, R] = this.handState();
    for (let i = 0; i < 15; i++) {
      const bl = this._fingers[h.bones_left + i], br = this._fingers[h.bones_right + i];
      if (bl) bl.quaternion.set(...L[i]);
      if (br) { const [x, y, z, w] = R[i]; if (i % 3 === 0) br.quaternion.set(-x, y, -z, w); else br.quaternion.set(x, -y, -z, w); }
    }
  }
  // Head tracking: after the motion, turn the head (60%) and neck (40%) towards the camera,
  // limited to 70 degrees from where the motion points the face.
  setHeadTracking(on) { this.headTracking = on; }
  trackHead() {
    const head = this.root?.getObjectByName('bone_003'), neck = this.root?.getObjectByName('bone_002');
    if (!head || !neck) return;
    if (!this._headFwd) {
      // the face points along +Z in the rest pose: remember that axis in the head's local frame
      this.root.updateMatrixWorld(true);
      this._headFwd = new THREE.Vector3(0, 0, 1).applyQuaternion(head.getWorldQuaternion(new THREE.Quaternion()).invert());
      this._headLook = 0;
    }
    this._headLook += ((this.headTracking ? 1 : 0) - this._headLook) * 0.15;
    if (this._headLook < 0.001) return;
    // start from the motion's pose (saved when the mixer last wrote it), not last frame's tracking
    if (!this._pose) this._pose = [neck.quaternion.clone(), head.quaternion.clone()];
    else { neck.quaternion.copy(this._pose[0]); head.quaternion.copy(this._pose[1]); }
    this.root.updateMatrixWorld(true);
    const p = head.getWorldPosition(new THREE.Vector3());
    const want = this.camera.position.clone().sub(p).normalize();
    for (const [bone, share] of [[neck, 0.4], [head, 1.0]]) {
      const q = head.getWorldQuaternion(new THREE.Quaternion());
      const fwd = this._headFwd.clone().applyQuaternion(q);
      let ang = fwd.angleTo(want);
      if (ang < 1e-4) continue;
      const lim = THREE.MathUtils.degToRad(70);
      const turn = new THREE.Quaternion().setFromUnitVectors(fwd, want);
      if (ang > lim) turn.slerp(new THREE.Quaternion(), 1 - lim / ang);
      const part = new THREE.Quaternion().slerp(turn, share * this._headLook);
      // world-space delta on this bone, expressed in its parent's frame
      const pw = bone.parent.getWorldQuaternion(new THREE.Quaternion());
      const bw = bone.getWorldQuaternion(new THREE.Quaternion());
      bone.quaternion.copy(pw.clone().invert().multiply(part.multiply(bw)));
      bone.updateMatrixWorld(true);
    }
  }
  play(name) {
    if (!this.mixer) return;
    this.mixer.stopAllAction();
    const clip = this.clips.find(c => c.name === name);
    this.action = clip ? this.mixer.clipAction(clip).play() : null;
    this._pose = null;
    this.playing = !!clip;
  }
  toggle() { this.playing = !this.playing; return this.playing; }
  scrub(t) { if (this.action) { this.action.time = t * this.action.getClip().duration; this.mixer.update(0); this._pose = null; } }
  initFly() {
    const dom = this.renderer.domElement;
    dom.tabIndex = 0; // focusable so it receives keys
    let drag = null;
    dom.addEventListener('pointerdown', e => {
      if (!this.fly) return;
      dom.focus(); drag = { x: e.clientX, y: e.clientY }; dom.setPointerCapture(e.pointerId);
    });
    dom.addEventListener('pointermove', e => {
      if (!this.fly || !drag) return;
      this.look(e.clientX - drag.x, e.clientY - drag.y); drag = { x: e.clientX, y: e.clientY };
    });
    const end = () => { drag = null; };
    dom.addEventListener('pointerup', end); dom.addEventListener('pointercancel', end);
    dom.addEventListener('wheel', e => {
      if (!this.fly) return;
      e.preventDefault();
      this.flySpeed = Math.min(500, Math.max(0.25, this.flySpeed * (e.deltaY > 0 ? 1 / 1.25 : 1.25)));
      this.onFlySpeed?.(this.flySpeed);
    }, { passive: false });
    const typing = () => /^(INPUT|SELECT|TEXTAREA)$/.test(document.activeElement?.tagName || '');
    addEventListener('keydown', e => {
      if (!typing() && this.el.offsetParent && this.fightKey(e)) { e.preventDefault(); return; }
      if (!this.fly || typing() || !this.el.offsetParent) return;
      const k = e.key.toLowerCase();
      if ('wasdqe'.includes(k) || e.key === 'Shift' || e.key.startsWith('Arrow')) { this.keys.add(k === 'shift' ? 'shift' : k); e.preventDefault(); }
    });
    addEventListener('keyup', e => { const k = e.key.toLowerCase(); this.keys.delete(k === 'shift' ? 'shift' : k); });
    addEventListener('blur', () => this.keys.clear());
  }
  look(dx, dy) {
    this.yaw -= dx * 0.0035;
    this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - dy * 0.0035));
    this.camera.quaternion.setFromEuler(new THREE.Euler(this.pitch, this.yaw, 0, 'YXZ'));
  }
  setFly(on) {
    this.fly = on; this.controls.enabled = !on; this.keys.clear();
    if (on) {
      const e = new THREE.Euler().setFromQuaternion(this.camera.quaternion, 'YXZ');
      this.yaw = e.y; this.pitch = e.x;
      this.renderer.domElement.focus();
    } else {
      const dir = new THREE.Vector3(); this.camera.getWorldDirection(dir);
      this.controls.target.copy(this.camera.position).addScaledVector(dir, 3);
    }
  }
  // Move the fly camera; dir is in camera space (x right, y up, z back). Used by keys and tests.
  flyStep(dir, dt) {
    const v = new THREE.Vector3(dir.x, 0, dir.z).applyQuaternion(this.camera.quaternion);
    v.y += dir.y;
    if (v.lengthSq() > 0) this.camera.position.addScaledVector(v.normalize(), this.flySpeed * dt);
  }
  tick() {
    const rdt = Math.min(this.clock.getDelta(), 0.1);
    // the pause menu freezes the game (0x1a8f70 gates the fight, HUD, timer and banners); the 3D view keeps drawing
    const dt = this.ui?.paused ? 0 : rdt; this._dt = dt;
    if (this.mixer && this.playing) { this.mixer.update(dt * this.speed); this._pose = null; }
    if (this.root && this.hands) this.applyHands();
    if (this.action) {
      // the game's helper-bone solver (0x251e30: collar, shoulder, twist, elbow, hip, knee helpers)
      if (!this._rigBones) { this._rigBones = []; this.root.traverse(o => { const m = /^bone_(\d+)$/.exec(o.name); if (m) this._rigBones[+m[1]] = o; }); }
      applyHelpers(THREE, this._rigBones);
      this.root.updateMatrixWorld(true); this.hangChains();
    }
    if (this.headTracking || this._headLook > 0.001) this.trackHead();
    if (this.stageMixer) this.stageMixer.update(dt);
    if (this.fightersOnStage?.length) this.updateFighters(dt);
    if (this.roundSeq && (this.roundSeq.t += dt) >= this.roundSeq.until) this.nextIntro();
    if (this.koSeq && (this.koSeq.t += dt) >= this.koSeq.until) { const k = this.koSeq; this.koSeq = null; k.run(); }
    if (this.fcam) { if (this.scam) this.stopSceneCam(); this.updateFighterCam(dt); }
    else if (this.scam) this.updateSceneCam(dt);
    if (this.contSeq && (this.contSeq.t += dt) >= this.contSeq.until) { this.contSeq = null; this.ui?.startContinue(); }
    if (this.ui) { this.ui.sound = this.hudOn === false ? null : this.sound; this.ui.layer.style.display = this.hudOn === false ? 'none' : 'flex'; this.ui.update(rdt); }
    if (this.sound) this.sound.update(dt, this.camera);
    if (this.crowd?.length && this.objectsOn !== false) this.updateCrowd(dt);
    this.stageTime = (this.stageTime || 0) + dt;
    if (this.steam) {
      const { puffs, LIFE } = this.steam;
      for (const q of puffs) {
        const a = ((this.stageTime + q.t0) % LIFE) / LIFE;  // 0..1 over the puff's life
        const out = 0.3 + 2.2 * (1 - (1 - a) * (1 - a));    // metres out of the vent, slowing down
        q.sp.position.copy(q.p).addScaledVector(q.dir, out);
        // sinks to the floor and spreads there (y about 0.35 m)
        q.sp.position.y = q.p.y + (0.35 - q.p.y) * Math.min(1, a * 1.6);
        const size = 0.5 + 4.0 * a;
        q.sp.scale.set(size, size * (0.6 + 0.4 * (1 - a)), 1);
        q.sp.material.rotation = q.spin + a;
        q.sp.material.opacity = Math.sin(Math.PI * Math.min(1, a * 1.15)) * 0.38;
      }
    }
    if (this.nodeFx?.length) this.updateNodeFx(dt);
    for (const { m, sc } of this.scrolls || []) m.map.offset.set((this.stageTime * sc[0]) % 1, (this.stageTime * sc[1]) % 1);
    for (const a of this.texAnims || []) {
      const k = Math.floor(this.stageTime * a.fps) % a.frames.length;
      if (k !== a.k) { a.k = k; for (const m of a.mats) m.map = a.frames[k]; }
    }
    if (this.fly && this.keys.size) {
      const k = this.keys, d = { x: 0, y: 0, z: 0 };
      if (k.has('w') || k.has('arrowup')) d.z -= 1;
      if (k.has('s') || k.has('arrowdown')) d.z += 1;
      if (k.has('a') || k.has('arrowleft')) d.x -= 1;
      if (k.has('d') || k.has('arrowright')) d.x += 1;
      if (k.has('e')) d.y += 1;
      if (k.has('q')) d.y -= 1;
      this.flyStep(d, dt * (k.has('shift') ? 4 : 1));
    }
    if (this.flyby) this.updateFlyby(dt);
    else if (!this.fly && !this.fcam && !this.scam) this.controls.update();
    for (const o of this.locked || []) o.position.copy(this.camera.position);
    for (const o of this.billboards || []) o.quaternion.copy(this.camera.quaternion);
    for (const l of this.lods || []) l.o.visible = !this.gameDrawDistance || this.camera.position.distanceTo(l.c) < l.d;
    if (this.fightersOnStage?.length) { this.updateFighterLights(); if (this.shadowRT) this.renderShadows(); }
    else if (this.shadowRecv) for (const m of this.shadowRecv) m.visible = false;
    this.renderer.render(this.scene, this.camera);
    // the page composites the canvas with its alpha: make it opaque again
    const gl = this.renderer.getContext();
    gl.colorMask(false, false, false, true); gl.clearColor(0, 0, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT); gl.colorMask(true, true, true, true);
    this.renderer.resetState();
  }
}
