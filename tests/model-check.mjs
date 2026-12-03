// Headless model checks: loads every exported character/stage GLB through the
// gallery's own three.js stack (GLTFLoader + SkinnedMesh) in headless Chromium
// and verifies it numerically. No screenshots are taken.
//
//   node model-check.mjs [outDir] [--filter 0418] [--json report.json]
//
// Checks per model:
//   load      file parses, no console errors
//   restSkin  skinned rest pose equals the stored bind-pose positions
//             (max deviation in model units; catches bone/IBM/quaternion bugs)
//   textured  share of triangles whose material has a texture
//   uvRange   UVs are finite
//   bounds    finite, non-degenerate bounding box
//   boneFit   median distance (model units, mm) from rigidly weighted vertices
//             to their bone segment; wrong bone palettes push this far up
//   texNoise  mean RGB difference between the texel at each sampled triangle's
//             UV centroid and its 1-texel neighbours; a wrong palette or page
//             offset produces noise (high values), correct mapping stays low
import { chromium } from 'playwright';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';

const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const outDir = path.resolve(here, args.find(a => !a.startsWith('--') && !/^\d/.test(a)) || '../out');
const filter = args.includes('--filter') ? args[args.indexOf('--filter') + 1] : '';
const jsonOut = args.includes('--json') ? args[args.indexOf('--json') + 1] : '';
const port = 18000 + Math.floor(Math.random() * 1000);

const bin = path.resolve(here, '../target/release/t4conv');
const server = spawn(bin, ['serve', outDir, '--port', String(port)], { stdio: 'ignore' });
await new Promise(r => setTimeout(r, 500));

// Prefer Playwright's bundled headless shell; fall back to an installed Chrome.
const browser = await chromium.launch({ headless: true }).catch(() => chromium.launch({ headless: true, channel: 'chrome' }));
const page = await browser.newPage();
const errors = [];
page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
page.on('pageerror', e => errors.push(String(e)));

// Serve three.js from node_modules instead of the CDN.
const threeRoot = path.resolve(here, 'node_modules/three');
await page.route(/cdn\.jsdelivr\.net\/npm\/three@[^/]+\/(.*)$/, (route, req) => {
  const rel = req.url().replace(/^.*\/npm\/three@[^/]+\//, '');
  const file = path.join(threeRoot, rel);
  if (!file.startsWith(threeRoot) || !fs.existsSync(file)) return route.fulfill({ status: 404 });
  route.fulfill({ status: 200, contentType: 'text/javascript', body: fs.readFileSync(file) });
});

await page.goto(`http://127.0.0.1:${port}/`);
await page.waitForFunction(() => document.querySelector('#status')?.textContent.length > 0);

const manifest = JSON.parse(fs.readFileSync(path.join(outDir, 'manifest.json'), 'utf8'));
const files = manifest.items.flatMap(it => [...(it.models || []), ...(it.stages || [])].map(m => m.file))
  .filter(f => !filter || f.includes(filter));

const results = [];
for (const file of files) {
  const before = errors.length;
  const r = await page.evaluate(async (url) => {
    const THREE = await import('three');
    const { GLTFLoader } = await import('three/addons/loaders/GLTFLoader.js');
    const out = { file: url };
    let gltf;
    try { gltf = await new GLTFLoader().loadAsync(url); } catch (e) { out.load = String(e); return out; }
    out.load = 'ok';
    const root = gltf.scene;
    root.updateMatrixWorld(true);
    let maxDev = 0, verts = 0, tris = 0, texTris = 0, badUv = 0;
    const box = new THREE.Box3();
    const p = new THREE.Vector3(), q = new THREE.Vector3();
    const canvases = new Map();
    const texel = (tex) => {
      if (!canvases.has(tex)) {
        const img = tex.image; const c = document.createElement('canvas');
        c.width = img.width; c.height = img.height;
        const g = c.getContext('2d'); g.drawImage(img, 0, 0);
        canvases.set(tex, { w: c.width, h: c.height, px: g.getImageData(0, 0, c.width, c.height).data });
      }
      return canvases.get(tex);
    };
    let noiseSum = 0, noiseN = 0;
    const fits = [];
    root.traverse(o => {
      if (!o.isMesh) return;
      {
        const g = o.geometry, uv = g.attributes.uv, idx = g.index;
        const mat = [].concat(o.material)[0];
        if (mat?.map?.image && uv && idx) {
          const t = texel(mat.map);
          const step = Math.max(3, Math.floor(idx.count / 3 / 300) * 3);
          for (let k = 0; k + 2 < idx.count; k += step) {
            let u = 0, v = 0;
            for (let j = 0; j < 3; j++) { u += uv.getX(idx.getX(k + j)) / 3; v += uv.getY(idx.getX(k + j)) / 3; }
            const x = ((Math.floor(u * t.w) % t.w) + t.w) % t.w, y = ((Math.floor(v * t.h) % t.h) + t.h) % t.h;
            const at = (xx, yy) => { const i = (((yy + t.h) % t.h) * t.w + ((xx + t.w) % t.w)) * 4; return [t.px[i], t.px[i + 1], t.px[i + 2]]; };
            const c0 = at(x, y);
            for (const [dx, dy] of [[1, 0], [0, 1], [-1, 0], [0, -1]]) {
              const c1 = at(x + dx, y + dy);
              noiseSum += (Math.abs(c0[0] - c1[0]) + Math.abs(c0[1] - c1[1]) + Math.abs(c0[2] - c1[2])) / 3; noiseN++;
            }
          }
        }
      }
      const g = o.geometry, pos = g.attributes.position, uv = g.attributes.uv;
      const n = g.index ? g.index.count / 3 : pos.count / 3;
      tris += n;
      // textured, or an intended flat-colour layer (runtime-UV stage layers, material name flat_*)
      if ([].concat(o.material).some(m => m.map || m.name?.startsWith('flat_'))) texTris += n;
      if (uv) for (let i = 0; i < uv.count; i++) if (!Number.isFinite(uv.getX(i)) || !Number.isFinite(uv.getY(i))) badUv++;
      if (o.isSkinnedMesh) {
        o.skeleton.update();
        // bone fit: segment from each joint to its first child joint, in mesh-local space
        const inv = o.matrixWorld.clone().invert();
        const bones = o.skeleton.bones;
        const org = bones.map(b => b.getWorldPosition(new THREE.Vector3()).applyMatrix4(inv));
        const child = bones.map(b => bones.indexOf(b.children.find(c => bones.includes(c))));
        const si = g.attributes.skinIndex, sw = g.attributes.skinWeight;
        const seg = new THREE.Line3(), cp = new THREE.Vector3(), v = new THREE.Vector3();
        const stepF = Math.max(1, Math.floor(pos.count / 1500));
        for (let i = 0; i < pos.count; i += stepF) {
          // dominant influence (weights may be stored in any of the 4 slots)
          let k = 0; for (let c = 1; c < 4; c++) if (sw.getComponent(i, c) > sw.getComponent(i, k)) k = c;
          if (sw.getComponent(i, k) < 0.99) continue;
          const j = si.getComponent(i, k);
          v.fromBufferAttribute(pos, i);
          if (child[j] >= 0 && org[child[j]].distanceToSquared(org[j]) > 1e-6) {
            seg.set(org[j], org[child[j]]);
            seg.closestPointToPoint(v, true, cp);
            fits.push(cp.distanceTo(v));
          } else {
            fits.push(org[j].distanceTo(v)); // leaf bone or zero-length segment: distance to its origin
          }
        }
        const step = Math.max(1, Math.floor(pos.count / 2000));
        for (let i = 0; i < pos.count; i += step) {
          p.fromBufferAttribute(pos, i);
          o.getVertexPosition(i, q); // applies skinning
          maxDev = Math.max(maxDev, p.distanceTo(q));
          verts++;
        }
      }
      box.expandByObject(o);
    });
    const s = box.getSize(new THREE.Vector3());
    out.restSkin = verts ? +maxDev.toFixed(3) : null;
    out.textured = tris ? +(texTris / tris).toFixed(3) : 0;
    out.badUv = badUv;
    out.size = [s.x, s.y, s.z].map(v => +v.toFixed(3));
    out.tris = tris;
    fits.sort((a, b) => a - b);
    // too few rigid vertices (e.g. single-quad props) make the median meaningless
    out.rigidSamples = fits.length;
    out.boneFit = fits.length >= 20 ? +fits[fits.length >> 1].toFixed(1) : null;
    out.texNoise = noiseN ? +(noiseSum / noiseN).toFixed(1) : null;
    return out;
  }, file);
  r.consoleErrors = errors.slice(before);
  r.fail = [];
  if (r.load !== 'ok') r.fail.push('load');
  if (r.restSkin !== null && r.restSkin > 1.0) r.fail.push(`restSkin ${r.restSkin}`);
  if (r.badUv) r.fail.push('uv');
  if (!r.size || r.size.some(v => !Number.isFinite(v)) || Math.max(...r.size) === 0) r.fail.push('bounds');
  if (r.consoleErrors.length) r.fail.push('console');
  if (r.boneFit !== null && r.boneFit > 350) r.fail.push(`boneFit ${r.boneFit}`);
  if (r.texNoise !== null && r.texNoise > 40) r.fail.push(`texNoise ${r.texNoise}`);
  if (r.textured < 0.99) r.fail.push(`untextured ${(1 - r.textured).toFixed(2)}`);
  results.push(r);
}

await browser.close();
server.kill();

const failed = results.filter(r => r.fail.length);
for (const r of failed.slice(0, 40)) console.log('FAIL', r.file, r.fail.join(', '));
console.log(`${results.length} models checked, ${failed.length} failed`);
if (jsonOut) fs.writeFileSync(jsonOut, JSON.stringify(results, null, 1));
process.exit(failed.length ? 1 : 0);
