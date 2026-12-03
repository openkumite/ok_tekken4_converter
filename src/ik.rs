//! Tekken 4's body on its arena's floor (0x187808, run by the pose 0x1833D0 after the motion's matrices): the floor
//! under a point (0x189D18, 0x18AC68 on the UNDNEW groups), an attack's limb aimed at the opponent's height (0x187808's
//! start: the limbs' +0x50 offsets, 0x1CE9400 + 0x70 p), the body dropped onto the floor under its lowest points with
//! gravity (the ground record 0x1CE93D0 + 0x14 p), each foot and hand kept on / above the floor (0x1873B8) by its
//! two-bone limb (0x186D78), the toes bent up a slope (0x188FE4).
//!
//! The matrices are the game's (VU0): rows x, y, z axes and the place; a point is row 0 x + row 1 y + row 2 z + row 3.
//!
//! shortcut: the body's tilt on a slope while down (s1 +8 / +0xC), the chest and head kept off the floor (limbs 4, 5),
//! the floor groups of flag 0x400 (0x18A228), +0x18F / +0x14C / move flag 0x8000000's floors and the pause are left
//! out; upgrade with the knockdowns.

/// A quadword (x, y, z, w).
pub type Q = [f32; 4];
/// The game's matrix: rows x, y, z, place.
pub type M = [Q; 4];

pub const UNIT: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn add(a: Q, b: Q) -> Q {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
fn add3(a: Q, b: Q) -> Q {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3]]
}
fn sub(a: Q, b: Q) -> Q {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}
pub fn sub3(a: Q, b: Q) -> Q {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3]]
}
fn scale(a: Q, s: f32) -> Q {
    a.map(|v| v * s)
}
fn scale3(a: Q, s: f32) -> Q {
    [a[0] * s, a[1] * s, a[2] * s, a[3]]
}
pub fn dot(a: Q, b: Q) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// 0x1D52E0: a x b (w kept from a).
pub fn cross(a: Q, b: Q) -> Q {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], a[3]]
}
/// 0x1D5218: x, y, z by 1 / sqrt (rsqrt), w = 0.
pub fn normalize(a: Q) -> Q {
    let k = 1.0 / dot(a, a).sqrt();
    [a[0] * k, a[1] * k, a[2] * k, 0.0]
}
/// 0x1D5AD8: m applied to (x, y, z, w).
pub fn apply(m: &M, v: Q) -> Q {
    let [a, b, c, d] = m;
    let [x, y, z, w] = v;
    [
        a[0] * x + b[0] * y + c[0] * z + d[0] * w,
        a[1] * x + b[1] * y + c[1] * z + d[1] * w,
        a[2] * x + b[2] * y + c[2] * z + d[2] * w,
        a[3] * x + b[3] * y + c[3] * z + d[3] * w,
    ]
}
/// 0x1D5B48: a then b (a's rows apply b's).
pub fn mul(a: &M, b: &M) -> M {
    b.map(|r| apply(a, r))
}
/// 0x1D5C78: the inverse of a turn and a place.
fn inverse(m: &M) -> M {
    let [a, b, c, t] = m;
    [
        [a[0], b[0], c[0], 0.0],
        [a[1], b[1], c[1], 0.0],
        [a[2], b[2], c[2], 0.0],
        [-dot(*a, *t), -dot(*b, *t), -dot(*c, *t), t[3]],
    ]
}
/// 0x18DE08: rows 0-2 of `b` turned by `a`'s rows 0-2 (no place); row 3 kept from `out`.
fn turn_rows(out: &mut M, a: &M, b: &M) {
    for (o, r) in out.iter_mut().zip(b).take(3) {
        *o = apply(a, [r[0], r[1], r[2], 0.0]);
    }
}
/// 0x18DCC0: a turn about z (rows (c, s), (-s, c)).
fn turn_z(a: f32) -> M {
    let (s, c) = a.sin_cos();
    [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}
/// 0x253678 + 0x253718: the turn of quaternion (axis sin a / 2, cos a / 2) about `axis` (not made unit).
pub fn axis_turn(axis: Q, a: f32) -> M {
    let (s, w) = (a * 0.5).sin_cos();
    quat_turn([axis[0] * s, axis[1] * s, axis[2] * s, w])
}
/// 0x253718: quaternion `q` (x, y, z, w) as a turn.
fn quat_turn(q: Q) -> M {
    let [x, y, z, _] = q;
    let (xx, xy, xz, xw) = (q[0] * x, q[1] * x, q[2] * x, q[3] * x);
    let (yy, yz, yw) = (q[1] * y, q[2] * y, q[3] * y);
    let (zz, zw) = (q[2] * z, q[3] * z);
    [
        [1.0 - (yy + zz) - (yy + zz), (xy - zw) + (xy - zw), (xz + yw) + (xz + yw), 0.0],
        [(xy + zw) + (xy + zw), 1.0 - (xx + zz) - (xx + zz), (yz - xw) + (yz - xw), 0.0],
        [(xz - yw) + (xz - yw), (yz + xw) + (yz + xw), 1.0 - (xx + yy) - (xx + yy), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
/// 0x253AD0 -> 0x253828 -> 0x253718: the turn of `a` moved toward turn `b` by `t` along the shortest arc (the
/// quaternions' slerp); `a`'s place kept.
pub fn slerp_turn(a: &M, b: &M, t: f32) -> M {
    let q = |[a, b, c, _]: &M| crate::gltf::quat([a, b, c].map(|r| [r[0], r[1], r[2]]));
    let (p, mut r) = (q(a), q(b));
    let mut c: f32 = p.iter().zip(&r).map(|(x, y)| x * y).sum();
    if c < 0.0 {
        (c, r) = (-c, r.map(|v| -v));
    }
    let th = c.min(1.0).acos();
    let (u, v) = if th.sin().abs() < 1e-5 {
        (1.0 - t, t)
    } else {
        (((1.0 - t) * th).sin() / th.sin(), (t * th).sin() / th.sin())
    };
    let mut q = p.map(|x| x * u);
    q.iter_mut().zip(r).for_each(|(x, y)| *x += y * v);
    let mut m = quat_turn(q);
    m[3] = a[3];
    m
}

/// An arena's floor: its UNDNEW groups (`walls::floors`: group flags, normal, corners; arena space, mm, y up).
pub struct Floor(pub Vec<(u32, [f32; 3], Vec<[f32; 3]>)>);

impl Floor {
    /// The floor's height under `p`: the highest polygon of the groups of flag 1 (0x189D18's list 0x1B3FE90 built by
    /// 0x2148D8; 0x18AC68 with mask 1) whose x / z outline holds p; f32::MIN where none is.
    pub fn under(&self, p: Q) -> f32 {
        let mut best = f32::MIN;
        for (flags, n, c) in &self.0 {
            let (Some(first), Some(last)) = (c.first(), c.last()) else { continue };
            if flags & 1 == 0 || c.len() < 3 || n[1] == 0.0 {
                continue;
            }
            // (the outline's area as a fan from the last corner against the triangles p makes with each edge)
            let fan: f32 = c
                .iter()
                .zip(c.iter().skip(1))
                .take(c.len() - 2)
                .map(|(a, b)| ((b[0] - a[0]) * (last[2] - a[2]) - (b[2] - a[2]) * (last[0] - a[0])).abs())
                .sum();
            let round: f32 = c
                .iter()
                .zip(c.iter().cycle().skip(1))
                .map(|(a, b)| ((b[0] - a[0]) * (p[2] - a[2]) - (b[2] - a[2]) * (p[0] - a[0])).abs())
                .sum();
            if (fan - round).abs() > (fan * 0.001).abs() {
                continue;
            }
            let d = n[0] * first[0] + n[1] * first[1] + n[2] * first[2];
            let y = (d - n[0] * p[0] - n[2] * p[2]) * (1.0 / n[1]);
            if best < y {
                best = y;
            }
        }
        best
    }
}

/// A limb's record (0x1CE8DB0 + 0x310 p + 0x70 k): the spring offset +0x00 and its step +0x10, where the target was
/// last (+0x40 x / z, +0x44 its floor), the toe's floor +0x4C, the attack aim's offset +0x50.
#[derive(Clone, Copy, Default)]
struct Limb {
    off: Q,
    vel: Q,
    last: Q,
    toe: f32,
    aim: Q,
}

/// A fighter's state of 0x187808 that lasts from frame to frame.
#[derive(Clone, Default)]
pub struct State {
    limbs: [Limb; 7],
    /// The ground record (0x1CE93D0 + 0x14 p): the body's drop onto the floor +0, its speed +4, the tilts +8 / +0xC.
    pub ground: [f32; 4],
    /// The attack aim (0x1CE9400 + 0x70 p): per volume the offset +0x00, the tip +0x20, the aimed tip +0x40, on +0x64
    /// and its limb +0x66; the frame it was taken +0x60.
    aim: [(Q, Q, Q, bool, usize); 2],
    aim_start: f32,
    /// The contact bits 0x1CE94E0 + 16 p (1 << limb under 28 mm over its floor, 0x40 the body held up).
    pub contact: u32,
    /// gp-0x5738: the first frame sets the drop at once.
    started: bool,
}

/// What 0x187808 reads of its fighter this frame.
pub struct Fighter<'a> {
    pub floor: &'a Floor,
    /// The hips' copy +0xE40 (x, y, z) and where the pose put track 0 (+0x14 / +0x1C).
    pub hips: [f32; 3],
    pub anchor: [f32; 2],
    /// The move: its flags +0x28, first and last active frames +0x30 / +0x31, its hit level (+0x154), the class of
    /// the entry it was entered by (+0x15E & 0x3C00), its frame +0xA4 and whether it is the move's first (+0x9C < 2).
    pub first: u8,
    pub last: u8,
    pub level: u32,
    pub class: u32,
    /// In a move of +0x28 bit 27 (in the air).
    pub air: bool,
    /// The end bones of the move's two attack volumes (+0x2C, +0x2E).
    pub volumes: [u8; 2],
    pub frame: f32,
    pub starting: bool,
    /// In my counter window (+0x261): the drop takes the floor under the root.
    pub counter: bool,
    /// The opponent's drop (its ground record +0).
    pub opp_drop: f32,
    /// The bones' places at my move's last active frame - 1 (0x254918 / 0x254A28), when `starting`.
    pub aim_pose: Option<Vec<M>>,
    /// The thigh and shin (b15, b16 local x), upper and lower arm (b7, b8) lengths (0x2D8FE0 + 0x14 p).
    pub lengths: [f32; 4],
}

/// Game bones of the 0x90 records (model +0x18C): their local and world matrices and parents (`None`: the base).
pub struct Bones {
    pub local: Vec<M>,
    pub world: Vec<M>,
    pub parent: Vec<Option<usize>>,
    pub base: M,
}

impl Bones {
    pub fn update(&mut self, k: usize) {
        let p = self.parent.get(k).copied().flatten().and_then(|p| self.world.get(p)).copied().unwrap_or(self.base);
        if let (Some(w), Some(l)) = (self.world.get_mut(k), self.local.get(k)) {
            *w = mul(&p, l);
        }
    }
    fn place(&self, k: usize) -> Q {
        self.world.get(k).map_or([0.0, 0.0, 0.0, 1.0], |m| m[3])
    }
    fn set_place(&mut self, k: usize, p: Q) {
        if let Some(m) = self.world.get_mut(k) {
            m[3] = p;
        }
    }
    fn set_local(&mut self, k: usize, m: M) {
        if let Some(l) = self.local.get_mut(k) {
            *l = m;
        }
    }
    fn set_world(&mut self, k: usize, m: M) {
        if let Some(w) = self.world.get_mut(k) {
            *w = m;
        }
    }
    fn world(&self, k: usize) -> M {
        self.world.get(k).copied().unwrap_or(UNIT)
    }
    fn local(&self, k: usize) -> M {
        self.local.get(k).copied().unwrap_or(UNIT)
    }
}

/// The look-at's body turn (0x18B5E8 from 0x18BE60): game bone 0 turned by `a` (radians, as the facing turns), the
/// bones under it with it, and the legs bent again (0x186D78, thigh / shin `l1` / `l2`) so each foot keeps its place
/// and turn.
pub fn turn_body(bones: &mut Bones, a: f32, l1: f32, l2: f32) {
    let (s, c) = a.sin_cos();
    let r = [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let feet = [bones.world(16), bones.world(20)];
    bones.set_local(0, mul(&bones.local(0), &r));
    for k in 0..bones.world.len() {
        bones.update(k);
    }
    for ((top, foot), old) in [(14, 16), (18, 20)].into_iter().zip(feet) {
        let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
        two_bone(&bones.world(13), &mut a, &mut b, old[3], true, l1, l2);
        bones.set_local(top, a);
        bones.set_local(top + 1, b);
        bones.update(top);
        bones.update(top + 1);
        let mut l = bones.local(foot);
        turn_rows(&mut l, &inverse(&bones.world(top + 1)), &old);
        bones.set_local(foot, l);
    }
    for k in 0..bones.world.len() {
        bones.update(k);
    }
}

/// 0x186D78: the two-bone limb under `parent` (its upper `a` and lower `b` local matrices, lengths `l1`, `l2` along
/// their x) bent so its end reaches `target` (world); `bend` the knee's side (1 the legs).
fn two_bone(parent: &M, a: &mut M, b: &mut M, target: Q, bend: bool, l1: f32, l2: f32) {
    // (0x186CB8) the target in the parent's frame
    let d = sub(target, parent[3]);
    let t = [dot(d, parent[0]), dot(d, parent[1]), dot(d, parent[2]), 1.0];
    let phi = (-b[0][1]).atan2(b[0][0]);
    let k = l1 * l1 - l2 * l2;
    // (the end where the limb now puts it, from the upper bone's rows)
    let w = sub(scale(a[0], l2 * phi.cos() + l1), scale3(a[1], l2 * phi.sin()));
    let mut frame = UNIT;
    if dot(w, w) < 1e-5 {
        if bend {
            frame[0] = scale(a[0], -1.0);
            frame[1] = a[1];
        } else {
            frame[0] = a[0];
            frame[1] = scale(a[1], -1.0);
        }
        frame[2] = a[2];
    } else {
        let r0 = scale3(w, 1.0 / dot(w, w).sqrt());
        frame[0] = [r0[0], r0[1], r0[2], frame[0][3]];
        let q2 = a[2];
        frame[1] =
            [q2[1] * r0[2] - q2[2] * r0[1], q2[2] * r0[0] - q2[0] * r0[2], q2[0] * r0[1] - q2[1] * r0[0], frame[1][3]];
        frame[2] = a[2];
    }
    let mut v = sub3(t, a[3]);
    let dd = dot(v, v);
    let dist;
    if dd < 1e-5 {
        (a[0], a[1], a[2]) = (frame[0], frame[1], frame[2]);
        (b[0], b[1], b[2]) = (frame[0], frame[1], frame[2]);
        dist = 0.0;
    } else {
        dist = dd.sqrt();
        v = scale(v, 1.0 / dist);
        let r = frame[0];
        let u = [r[1] * v[2] - r[2] * v[1], r[2] * v[0] - r[0] * v[2], r[0] * v[1] - r[1] * v[0], 0.0];
        let uu = dot(u, u);
        if uu < 1e-5 {
            (a[0], a[1], a[2]) = (frame[0], frame[1], frame[2]);
        } else {
            let s = uu.sqrt();
            let c = dot(frame[0], v);
            let u = scale(u, 1.0 / s);
            let k1 = scale(u, 1.0 - c);
            let rot = [
                [u[0] * k1[0] + c, u[0] * k1[1] + u[2] * s, u[2] * k1[0] - u[1] * s, 0.0],
                [u[0] * k1[1] - u[2] * s, u[1] * k1[1] + c, u[1] * k1[2] + u[0] * s, 0.0],
                [u[2] * k1[0] + u[1] * s, u[1] * k1[2] - u[0] * s, u[2] * k1[2] + c, 0.0],
                a[3],
            ];
            *a = mul(&rot, &frame);
        }
        (b[0], b[1], b[2]) = ([1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
    }
    if l1 + l2 <= dist {
        return;
    }
    if dist <= (l1 - l2).abs() {
        b[0] = scale(b[0], -1.0);
        b[1] = scale(b[1], -1.0);
        return;
    }
    let cs = |c: f32| -> (f32, f32) {
        if 1.0 < c {
            (1.0, 0.0)
        } else if c < -1.0 {
            (-1.0, 0.0)
        } else {
            (c, (1.0 - c * c).sqrt())
        }
    };
    let (ca, mut sa) = cs((dd + k) / (2.0 * dist * l1));
    if bend {
        sa = -sa;
    }
    let m1 = [[ca, sa, 0.0, 0.0], [-sa, ca, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    *a = mul(a, &m1);
    let (cb, mut sb) = cs((dd - k) / (2.0 * dist * l2));
    if bend {
        sb = -sb;
    }
    let (s, c) = (sa * cb + ca * sb, ca * cb - sa * sb);
    let m2 = [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    *b = mul(b, &m2);
}

impl State {
    /// Limb `k`'s attack aim offset (+0x50).
    pub fn limb_aim(&self, k: usize) -> Option<Q> {
        self.limbs.get(k).map(|l| l.aim)
    }
    /// 0x1873B8: limb `k`'s end `p` (and its toe / heel points `a`, `b`) moved by the limb's aim and spring offsets and
    /// kept `clear` mm over the floor; whether the end moved 1 mm or more (then `p` holds its new place).
    fn target(&mut self, k: usize, p: &mut Q, a: Q, b: Option<Q>, clear: f32, floor: &Floor) -> bool {
        let Some(limb) = self.limbs.get_mut(k) else { return false };
        let t = *p;
        let save = add3(t, limb.aim);
        let mut q = add(save, limb.off);
        let a = add(a, limb.off);
        let mut b = b.map(|b| add(b, limb.off));
        limb.vel = scale(limb.off, -0.3);
        limb.off = add(limb.off, limb.vel);
        let mut h = floor.under(a) + clear;
        let d = sub(q, limb.last);
        // (0x50(sp): the end stayed within 10 mm and its floor moved more than 10 mm, so the last floor is kept)
        let held = d[0] * d[0] + d[2] * d[2] < 100.0 && 10.0 < (h - limb.last[1]).abs();
        if held {
            h = limb.last[1];
        } else {
            (limb.last[0], limb.last[2], limb.last[1]) = (q[0], q[2], h);
        }
        if a[1] < h + 28.0 {
            self.contact |= 1 << k;
        }
        if a[1] < h {
            let dd = h - a[1];
            q[1] += dd;
            // (0x1875B4: the heel's point rises with it)
            if let Some(b) = &mut b {
                b[1] += dd;
            }
            limb.vel[1] = 0.0;
            limb.off = scale(sub(q, save), 0.4);
        }
        if let Some(b) = b {
            let mut h2 = floor.under(b) + clear;
            if held && 10.0 < (h2 - limb.last[1]).abs() {
                h2 = limb.toe;
            } else {
                limb.toe = h2;
            }
            if b[1] < h2 + 28.0 {
                self.contact |= 1 << k;
            }
            if b[1] < h2 {
                let dd = h2 - b[1];
                limb.vel[1] = 0.0;
                q[1] += dd;
                limb.off = scale(sub(q, save), 0.4);
            }
        }
        let d = sub(t, q);
        if dot(d, d) < 1.0 {
            return false;
        }
        *p = q;
        true
    }

    /// 0x187808 on the bones the motion posed (`bones`, the world matrices up to date), `f` the fighter.
    pub fn run(&mut self, bones: &mut Bones, f: &Fighter) {
        let floor = f.floor;
        // the attack aim: the limbs' offsets fade (0.9), a move's first frame aims its volumes' limbs (bones 8 12 16
        // 20 from 6 10 14 18) up or down at the opponent's height (atan2 over 1200 mm, 30 degrees at most)
        for l in &mut self.limbs {
            l.aim = scale(l.aim, 0.9);
        }
        if f.first == 0 {
            self.aim[0].3 = false;
            self.aim[1].3 = false;
        } else {
            let mut go = true;
            if f.starting {
                if let Some(pose) = &f.aim_pose {
                    let place = |k: usize| pose.get(k).map_or([0.0, 0.0, 0.0, 1.0], |m| m[3]);
                    let drop = floor.under(place(0));
                    for (aim, &end) in self.aim.iter_mut().zip(&f.volumes) {
                        aim.3 = true;
                        let (from, limb) = match end {
                            12 => (10, 3),
                            8 => (6, 2),
                            16 => (14, 0),
                            20 => (18, 1),
                            _ => {
                                aim.3 = false;
                                continue;
                            }
                        };
                        if !matches!(f.level, 0x706 | 0x412 | 0x800) {
                            aim.3 = false;
                            continue;
                        }
                        self.aim_start = f.frame;
                        let (mut tip, mut root) = (place(end as usize), place(from));
                        tip[1] += drop;
                        root[1] += drop;
                        aim.1 = tip;
                        let v = sub(tip, root);
                        let len = dot(v, v).sqrt();
                        let v = normalize(v);
                        // shortcut: gp-0x5068 (the chr's percent x 1150 + b2 + b3 local x) is the same for both: a
                        // mirror match; upgrade with two fighters
                        let six = std::f32::consts::FRAC_PI_6;
                        let a = (drop - f.opp_drop).atan2(1200.0).clamp(-six, six);
                        let m = axis_turn(cross(v, [0.0, 1.0, 0.0, 0.0]), a);
                        let v = scale(apply(&m, v), len);
                        aim.2 = add(root, v);
                        aim.0 = sub(aim.2, aim.1);
                        aim.4 = limb;
                    }
                }
                go = f.class == 0x400;
            }
            if go {
                for &(off, _, _, on, k) in &self.aim {
                    let Some(l) = on.then_some(()).and_then(|_| self.limbs.get_mut(k)) else { continue };
                    let (first, last) = (f32::from(f.first), f32::from(f.last));
                    if f.frame < first {
                        let lerp = |a: Q, b: Q, t: f32| add(scale(a, t), scale(b, 1.0 - t));
                        if f.class == 0x400 {
                            l.aim = lerp(off, [0.0; 4], f.frame / first);
                        } else if 1e-5 < first - self.aim_start {
                            l.aim = lerp(off, l.aim, (f.frame - self.aim_start) / (first - self.aim_start));
                        } else {
                            l.aim = off;
                        }
                    } else if f.frame < last {
                        l.aim = off;
                    } else if 1.0 < dot(l.aim, l.aim) {
                        l.aim = sub(l.aim, normalize(l.aim));
                    } else {
                        l.aim = [0.0; 4];
                    }
                }
            }
        }
        // the drop: in a move of +0x28 bit 27 (in the air, 0x188408) only the floor under the anchor (0x18AC68) is kept
        // and the body is not moved; else as below
        let drop = if f.air {
            self.ground[0] = floor.under([f.anchor[0], 0.0, f.anchor[1], 1.0]);
            0.0
        } else {
            // the drop: the floor under the lowest of the feet, hands and chest (those within 150 mm of it), or under the
            // root in the counter window (practice, game mode 0x10: no lift for a foot pointing down)
            let mut h = if f.counter {
                floor.under([f.anchor[0], 0.0, f.anchor[1], 1.0])
            } else {
                let mut pts: Vec<Q> = [16, 20, 8, 12, 3].iter().map(|&k| bones.place(k)).collect();
                pts.sort_by(|a, b| a[1].total_cmp(&b[1]));
                let low = pts.first().copied().unwrap_or([0.0; 4]);
                let mut h = floor.under(low);
                for p in pts.iter().skip(1).take(3) {
                    if p[1] - low[1] < 150.0 {
                        h = h.min(floor.under(*p));
                    }
                }
                h
            };
            if h < 0.0 {
                h = floor.under(bones.place(16));
                if h < 0.0 {
                    h = floor.under(bones.place(20)).max(0.0);
                }
            }
            let g = &mut self.ground;
            if !self.started {
                g[0] = h;
                self.started = true;
            } else if h < g[0] {
                g[1] += -6.5333333;
                if g[0] + g[1] < h {
                    g[1] = h - g[0];
                }
                g[0] += g[1];
            } else {
                g[0] = g[0] * 0.2 + h * 0.8;
                g[1] = 0.0;
            }
            // (held 140 mm over the floor under the hips)
            let fh = floor.under([f.hips[0], f.hips[1], f.hips[2], 1.0]);
            let need = fh - f.hips[1] + 140.0;
            if 0.0 < need && g[0] < need {
                g[0] = need;
                g[1] = -6.5333333;
                self.contact |= 0x40;
            } else {
                g[2] *= 0.8;
                g[3] *= 0.8;
            }
            g[0]
        };
        bones.base[3][1] += drop;
        for k in 0..bones.world.len() {
            bones.update(k);
        }
        // the legs: each foot (b16 / b20, toe b24 / b26, heel b23 / b25) on the floor by thigh and shin
        let [l1, l2, a1, a2] = f.lengths;
        for (limb, (top, foot, toe, heel, next)) in [(14, 16, 24, 23, 17), (18, 20, 26, 25, 21)].into_iter().enumerate()
        {
            let old = bones.place(foot);
            let mut p = old;
            if self.target(limb, &mut p, bones.place(toe), Some(bones.place(heel)), 0.0, floor) {
                bones.set_place(foot, p);
                let parent = bones.world(13);
                let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
                two_bone(&parent, &mut a, &mut b, p, true, l1, l2);
                bones.set_local(top, a);
                bones.set_local(top + 1, b);
                bones.update(top);
                bones.update(top + 1);
                let inv = inverse(&bones.world(top + 1));
                let (w, mut l) = (bones.world(foot), bones.local(foot));
                turn_rows(&mut l, &inv, &w);
                bones.set_local(foot, l);
                for k in [next, toe] {
                    let q = add3(sub3(bones.place(k), old), p);
                    bones.set_place(k, [q[0], q[1], q[2], bones.place(k)[3]]);
                }
            }
            // the toe bent up where its point (120, 0, +-60 in the toe's frame) would go under the floor
            let side = if limb == 0 { 60.0 } else { -60.0 };
            let mut tw = bones.world(toe);
            tw[3][1] += bones.place(foot)[1] - old[1];
            bones.set_world(toe, tw);
            let mut q = apply(&tw, [120.0, 0.0, side, 1.0]);
            let h = floor.under(q);
            if q[1] < h {
                self.contact |= 1 << limb;
                q[1] = h;
                let l = apply(&inverse(&tw), q);
                let a = (l[1] / -bones.world(foot)[0][1]).atan2((l[0] * l[0] + l[2] * l[2]).sqrt());
                let r = turn_z(a);
                let mut n = bones.local(next);
                let m = n;
                turn_rows(&mut n, &m, &r);
                bones.set_local(next, n);
            }
        }
        // the arms: each hand (b8 / b12) kept over the floor (|its x row's y| x 100 + 50 mm) and moved by its aim
        for k in 1..13 {
            bones.update(k);
        }
        for (limb, top, hand) in [(3, 10, 12), (2, 6, 8)] {
            let clear = bones.world(hand)[0][1].abs() * 100.0 + 50.0;
            let (mut p, at) = (bones.place(hand), bones.place(hand));
            if self.target(limb, &mut p, at, None, clear, floor) {
                bones.set_place(hand, p);
                let parent = bones.world(top - 1);
                let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
                two_bone(&parent, &mut a, &mut b, p, false, a1, a2);
                bones.set_local(top, a);
                bones.set_local(top + 1, b);
                bones.update(top);
                bones.update(top + 1);
                let inv = inverse(&bones.world(top + 1));
                let (w, mut l) = (bones.world(hand), bones.local(hand));
                turn_rows(&mut l, &inv, &w);
                bones.set_local(hand, l);
            }
        }
    }
}
