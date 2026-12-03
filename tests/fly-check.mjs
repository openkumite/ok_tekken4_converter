// Headless check of the stage viewer's fly mode. Numeric assertions only:
// opens the Stages tab, loads a stage, enables Fly mode, then verifies that
// holding W moves the camera forward, Q/E move it down/up, dragging changes
// the view direction, and the wheel changes the speed.
//
//   node fly-check.mjs [outDir]
import { chromium } from 'playwright';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';

const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.resolve(here, process.argv[2] || '../out');
const port = 19000 + Math.floor(Math.random() * 1000);
const server = spawn(path.resolve(here, '../target/release/t4conv'), ['serve', outDir, '--port', String(port)], { stdio: 'ignore' });
await new Promise(r => setTimeout(r, 500));

// Prefer Playwright's bundled headless shell; fall back to an installed Chrome.
const browser = await chromium.launch({ headless: true }).catch(() => chromium.launch({ headless: true, channel: 'chrome' }));
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const errors = [];
page.on('pageerror', e => errors.push(String(e)));
const threeRoot = path.resolve(here, 'node_modules/three');
await page.route(/cdn\.jsdelivr\.net\/npm\/three@[^/]+\/(.*)$/, (route, req) => {
  const file = path.join(threeRoot, req.url().replace(/^.*\/npm\/three@[^/]+\//, ''));
  if (!file.startsWith(threeRoot) || !fs.existsSync(file)) return route.fulfill({ status: 404 });
  route.fulfill({ status: 200, contentType: 'text/javascript', body: fs.readFileSync(file) });
});

const checks = [];
const check = (name, ok, detail) => { checks.push({ name, ok, detail }); };
try {
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.click('button[data-tab=stages]');
  await page.waitForSelector('#stage-list .row');
  await page.click('#stage-list .row');
  await page.waitForFunction(() => window.__stageViewer?.root, null, { timeout: 60000 });
  const cam = () => page.evaluate(() => {
    const c = window.__stageViewer.camera, d = c.getWorldDirection(new c.position.constructor());
    return { p: c.position.toArray(), d: d.toArray(), speed: window.__stageViewer.flySpeed, fly: window.__stageViewer.fly };
  });
  const start = await cam();
  // the first stage in the list starts from the game's fight camera recorded in the manifest
  const manifest = JSON.parse(fs.readFileSync(path.join(outDir, 'manifest.json'), 'utf8'));
  const firstStage = manifest.items.flatMap(i => i.stages || [])[0];
  const want = firstStage?.camera?.eye || [0, 1.7, 6];
  check('stage starts at the fight camera', start.p.every((v, i) => Math.abs(v - want[i]) < 0.01), { got: start.p, want });

  await page.check('[data-sopt=fly]');
  check('fly mode enabled', (await cam()).fly === true);
  check('fly hint visible', await page.isVisible('#fly-hint'));

  const canvas = page.locator('#stage-view canvas');
  await canvas.click();
  const a = await cam();
  await page.keyboard.down('w'); await page.waitForTimeout(600); await page.keyboard.up('w');
  const b = await cam();
  const moved = b.p.map((v, i) => v - a.p[i]);
  const along = moved[0] * a.d[0] + moved[1] * a.d[1] + moved[2] * a.d[2];
  check('W moves forward along view direction', along > 0.5, { moved, along });

  await page.keyboard.down('e'); await page.waitForTimeout(400); await page.keyboard.up('e');
  const c = await cam();
  check('E moves up', c.p[1] - b.p[1] > 0.3, c.p[1] - b.p[1]);
  await page.keyboard.down('q'); await page.waitForTimeout(400); await page.keyboard.up('q');
  const d = await cam();
  check('Q moves down', c.p[1] - d.p[1] > 0.3, c.p[1] - d.p[1]);

  await page.keyboard.down('Shift'); await page.keyboard.down('w'); await page.waitForTimeout(400);
  await page.keyboard.up('w'); await page.keyboard.up('Shift');
  const e = await cam();
  const fast = Math.hypot(...e.p.map((v, i) => v - d.p[i]));
  check('Shift speeds up movement', fast > 4, fast);

  const box = await canvas.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down(); await page.mouse.move(box.x + box.width / 2 + 200, box.y + box.height / 2 + 50, { steps: 5 }); await page.mouse.up();
  const f = await cam();
  const dot = f.d[0] * e.d[0] + f.d[1] * e.d[1] + f.d[2] * e.d[2];
  check('drag rotates the view', dot < 0.95, dot);

  await page.mouse.wheel(0, -300);
  const g = await cam();
  check('wheel changes fly speed', g.speed > f.speed, [f.speed, g.speed]);

  await page.uncheck('[data-sopt=fly]');
  check('fly mode disabled again', (await cam()).fly === false);
  check('no page errors', errors.length === 0, errors);
} finally {
  await browser.close();
  server.kill();
}
for (const c of checks) console.log(`${c.ok ? 'PASS' : 'FAIL'} ${c.name}${c.ok ? '' : ' ' + JSON.stringify(c.detail)}`);
const failed = checks.filter(c => !c.ok).length;
console.log(`${checks.length - failed}/${checks.length} fly-mode checks passed`);
process.exit(failed ? 1 : 0);
