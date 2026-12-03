// Tekken 4 procedural helper-bone solver (ELF 0x251e30), ported from the transcription in the
// research notes. Matrices are 4x4 row arrays in the game's memory layout: row i (i < 3) = local
// axis i in the parent frame, row 3 = local origin (row-vector math p_parent = p_local @ M). This
// layout equals three.js Matrix4.elements, so M[i][j] = elements[4i + j].
// L[g] = local matrix of GAME bone g (= file bone g - 1). Verified against the Python reference
// (bind pose of all 330 models within 0.01 degrees, except authored aim points of 28/31 and 30/33).

const D = Math.PI / 180;
const v4 = (a) => [a[0], a[1], a[2], a[3] ?? 0];
const unit = (v) => { const n = Math.hypot(v[0], v[1], v[2]) || 1e-12; return [v[0] / n, v[1] / n, v[2] / n, 0]; };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], 0];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sub = (a, b) => a.map((x, i) => x - b[i]);
const add = (a, b) => a.map((x, i) => x + b[i]);
const scale = (a, k) => a.map((x) => x * k);
const eye = () => [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]];
const clamp1 = (x) => Math.max(-1, Math.min(1, x));
// v @ M
const apply = (M, v) => [0, 1, 2, 3].map((j) => v[0] * M[0][j] + v[1] * M[1][j] + v[2] * M[2][j] + v[3] * M[3][j]);
// MulMatrix(A, B) = B @ A
const mul = (A, B) => B.map((row) => [0, 1, 2, 3].map((j) => row[0] * A[0][j] + row[1] * A[1][j] + row[2] * A[2][j] + row[3] * A[3][j]));
function aim(M, target, up) {
  const x = unit(sub(target, M[3])); const z = unit(sub(up, scale(x, dot(up, x))));
  M[0] = x; M[2] = z; M[1] = cross(z, x);
}
function frame(M, x, up) {
  M[0] = v4(x); const z = unit(sub(up, scale(x, dot(up, x)))); M[2] = z; M[1] = cross(z, M[0]);
}
const qmul = (p, q) => { const v = cross(p, q); return [v[0] + p[3] * q[0] + q[3] * p[0], v[1] + p[3] * q[1] + q[3] * p[1], v[2] + p[3] * q[2] + q[3] * p[2], p[3] * q[3] - dot(p, q)]; };
const axang = (a, t) => [a[0] * Math.sin(t / 2), a[1] * Math.sin(t / 2), a[2] * Math.sin(t / 2), Math.cos(t / 2)];
function q2m([x, y, z, w]) {
  return [[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
    [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
    [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]];
}
function setq(M, q) { const R = q2m(q); for (let i = 0; i < 3; i++) M[i] = [R[i][0], R[i][1], R[i][2], 0]; M[3][3] = 1; }
function m2q(M) {
  const m = M; const tr = m[0][0] + m[1][1] + m[2][2]; const w = Math.sqrt(Math.max(0, 1 + tr)) / 2;
  if (w > 1e-4) return [(m[2][1] - m[1][2]) / (4 * w), (m[0][2] - m[2][0]) / (4 * w), (m[1][0] - m[0][1]) / (4 * w), w];
  const x = Math.sqrt(Math.max(0, 1 + m[0][0] - m[1][1] - m[2][2])) / 2, y = Math.sqrt(Math.max(0, 1 - m[0][0] + m[1][1] - m[2][2])) / 2, z = Math.sqrt(Math.max(0, 1 - m[0][0] - m[1][1] + m[2][2])) / 2;
  if (x >= y && x >= z) return [x, (m[0][1] + m[1][0]) / (4 * x), (m[0][2] + m[2][0]) / (4 * x), (m[2][1] - m[1][2]) / (4 * x)];
  if (y >= z) return [(m[0][1] + m[1][0]) / (4 * y), y, (m[1][2] + m[2][1]) / (4 * y), (m[0][2] - m[2][0]) / (4 * y)];
  return [(m[0][2] + m[2][0]) / (4 * z), (m[1][2] + m[2][1]) / (4 * z), z, (m[1][0] - m[0][1]) / (4 * z)];
}
function slerp(a, b, t) {
  const c = clamp1(dot(a, b) + a[3] * b[3]);
  let th, k0, k1;
  if (c > 0) { th = Math.acos(c); k0 = Math.sin((1 - t) * th); k1 = Math.sin(t * th); }
  else { th = Math.acos(-c); k0 = Math.sin((1 - t) * th); k1 = -Math.sin(t * th); }
  if (Math.abs(th) < 1e-5) return a.slice();
  return a.map((x, i) => (x * k0 + b[i] * k1) / Math.sin(th));
}
function seteuler(M, r) {
  const [sx, cx, sy, cy, sz, cz] = [Math.sin(r[0]), Math.cos(r[0]), Math.sin(r[1]), Math.cos(r[1]), Math.sin(r[2]), Math.cos(r[2])];
  const R = [[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx], [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx], [-sy, cy * sx, cy * cx]];
  for (let i = 0; i < 3; i++) M[i] = [R[0][i], R[1][i], R[2][i], 0]; // memory rows = R^T
  M[3] = [0, 0, 0, 1];
}
function rotz(M, a) { M[0] = [Math.cos(a), Math.sin(a), 0, 0]; M[1] = [-Math.sin(a), Math.cos(a), 0, 0]; M[2] = [0, 0, 1, 0]; }
function inverse(M) {
  const o = eye();
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) o[i][j] = M[j][i];
  for (let j = 0; j < 3; j++) o[3][j] = -(M[3][0] * o[0][j] + M[3][1] * o[1][j] + M[3][2] * o[2][j]);
  return o;
}
function clampDir(v, lim, upper, negz) {
  v = v.slice(); const z = negz ? -v[2] : v[2]; const a = Math.atan2(v[1], z);
  if (upper ? a > lim : a < lim) { const r = Math.hypot(v[1], v[2]); v[1] = Math.sin(lim) * r; const c = Math.cos(lim) * r; v[2] = negz ? -c : c; }
  return v;
}
const CX = [1, 0, 0, 1], CY = [0, 1, 0, 1], CNX = [-1, 0, 0, 1];

function upperTwist(L, gu, ez, sign) {
  const fp = eye(); seteuler(fp, [-90 * D, 0, ez * D]);
  const s5 = m2q(fp); const d = dot(fp[0], L[gu][0]); const ax = unit(cross(L[gu][0], fp[0]));
  let s3 = qmul(s5, axang(ax, Math.acos(clamp1(d))));
  if (d < 0) {
    let s6 = qmul(s5, axang(ax, -Math.acos(clamp1(-d))));
    s6 = qmul([0, 0, 1, 0], s6);
    const t = Math.min(1.88491 * (1 + sign * dot(L[gu][0], fp[2])), 1);
    s3 = slerp(s6, s3, t);
  }
  return s3;
}
function handTwist(L, gh, gf) {
  let fp = eye(); seteuler(fp, [90 * D, 0, 0]);
  let s5 = m2q(fp); const d = dot(fp[0], L[gh][0]); const ax = unit(cross(L[gh][0], fp[0]));
  s5 = qmul(s5, axang(ax, Math.acos(clamp1(d))));
  fp = eye(); setq(fp, s5); fp = inverse(fp); fp = mul(fp, L[gh]); fp[3] = [0, 0, 0, fp[3][3]];
  return mul(L[gf], fp);
}
function leg(L, gt, gs, ga, gb, gc, gd) {
  const s3 = [1, 0, 0, 0]; const v = unit(cross(L[gt][0], s3)); const a = Math.acos(clamp1(dot(s3, L[gt][0])));
  setq(L[ga], axang(v, a)); setq(L[gc], axang(v, 0.5 * a));
  frame(L[gb], L[gt][0], add(L[gt][2], L[ga][2]));
  rotz(L[gd], -0.5 * Math.atan2(L[gs][0][1], L[gs][0][0]));
}
function armPoint(L, gc, gu, gf, lim, upper, negz) {
  const v = clampDir(L[gc][0], lim, upper, negz); const s4 = eye(); frame(s4, v, L[gc][2]); s4[3] = L[gc][3].slice();
  const fp = mul(s4, L[gu]); return [fp, add(fp[3], scale(fp[0], L[gf][3][0] * 0.8 / 3))];
}

/** Solve helpers in place. L: array indexed by game bone of 4x4 row arrays. */
export function solveHelpers(L) {
  let fp, q;
  aim(L[35], apply(L[5], L[6][3]), CY);                                           // file 34
  [fp, q] = armPoint(L, 5, 6, 7, 20 * D, true, true); aim(L[30], fp[3].slice(), CX); aim(L[31], q, CNX); // 29, 30
  [fp, q] = armPoint(L, 5, 6, 7, -20 * D, false, true); aim(L[29], q, CY);         // 28
  setq(L[36], upperTwist(L, 6, 70, -1));                                          // 35
  frame(L[37], L[6][0], add(L[6][2], L[36][2]));                                  // 36
  rotz(L[40], -0.5 * Math.atan2(L[7][0][1], L[7][0][0]));                         // 39
  L[39] = handTwist(L, 8, 7);                                                     // 38
  frame(L[38], L[7][0], add(L[39][2], L[7][2]));                                  // 37
  aim(L[41], apply(L[9], L[10][3]), CY);                                          // file 40
  [fp, q] = armPoint(L, 9, 10, 11, 20 * D, true, false); aim(L[33], fp[3].slice(), CNX); aim(L[34], q, CX); // 32, 33
  [fp, q] = armPoint(L, 9, 10, 11, -20 * D, false, false); aim(L[32], q, CY);      // 31
  setq(L[42], upperTwist(L, 10, -70, 1));                                         // 41
  frame(L[43], L[10][0], add(L[10][2], L[42][2]));                                // 42
  rotz(L[46], -0.5 * Math.atan2(L[11][0][1], L[11][0][0]));                       // 45
  L[45] = handTwist(L, 12, 11);                                                   // 44
  frame(L[44], L[11][0], add(L[45][2], L[11][2]));                                // 43
  leg(L, 14, 15, 47, 48, 49, 50);                                                 // 46..49
  leg(L, 18, 19, 51, 52, 53, 54);                                                 // 50..53
}

// three.js glue: bones = array of Object3D by file index. Reads local matrices of file bones
// 0..53, solves, writes helpers 28..53 back (rotation and position).
export function applyHelpers(THREE, bones) {
  if (bones.length < 54 || bones.slice(0, 54).some((b) => !b)) return false;
  const L = [];
  for (let f = 0; f < 54; f++) {
    const b = bones[f]; b.updateMatrix(); const e = b.matrix.elements;
    L[f + 1] = [0, 1, 2, 3].map((i) => [e[4 * i], e[4 * i + 1], e[4 * i + 2], e[4 * i + 3]]);
  }
  solveHelpers(L);
  const m = new THREE.Matrix4(), s = new THREE.Vector3();
  for (let f = 28; f < 54; f++) {
    const M = L[f + 1];
    m.set(M[0][0], M[1][0], M[2][0], M[3][0], M[0][1], M[1][1], M[2][1], M[3][1], M[0][2], M[1][2], M[2][2], M[3][2], 0, 0, 0, 1);
    m.decompose(bones[f].position, bones[f].quaternion, s);
  }
  return true;
}
