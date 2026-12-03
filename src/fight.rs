//! Tekken 4's fighters against each other, as the PAL code does it each frame (t4core/RE.md, job t4core4): the
//! push-out that keeps their bodies apart (0x1A59A0 -> 0x1BF680) and the hit test of an attack against the other's
//! body (0x1A5C08 -> 0x1C1318 -> 0x1C0FA0), the root at a move switch (0x1A0F78 / 0x1833D0). Checked against PCSX2
//! traces (`tests/t4_fight_steve.json`, `tests/t4_switch_steve.json`).
//!
//! shortcut: host f32 and libm instead of the PS2's FPU (rounds toward zero) and newlib's sinf / cosf / atan2f
//! (`ps2`, used by the pose's root matrix only, where an ulp of the hips flips 0x1A5660's integer angle): within 0.05
//! mm of the PS2 on the traces; the engine's rule set takes them through `detmath`.

/// Push-out sphere radii by body type (+0x42, the character: 0x2B09B0): head, arms, hips, knees, feet (game bones 3, 11,
/// 7, 0, 19, 15, 20, 16: table 0x2B0990). Kuma (11) and Marduk (17) have their own; the others share the first.
pub const PUSH_RADII: [[f32; 8]; 3] = [
    [240.0, 96.0, 96.0, 300.0, 120.0, 120.0, 120.0, 120.0],
    [400.0, 96.0, 96.0, 375.0, 120.0, 120.0, 120.0, 120.0],
    [300.0, 96.0, 96.0, 375.0, 120.0, 120.0, 120.0, 120.0],
];

/// Hurt sphere radii (0x2B0A70[+0x42], Kuma's and Marduk's own) of the 14 spheres at +0x39C: game bones 20 16 12 8 19
/// 15 11 7, the head (3, 120 up), 10 6, the hips, 18 14.
pub const HURT_RADII: [[i32; 14]; 3] = [
    [200, 200, 120, 120, 300, 300, 100, 100, 250, 300, 300, 200, 400, 400],
    [200, 200, 150, 150, 300, 300, 150, 150, 350, 300, 300, 500, 400, 400],
    [200, 200, 150, 150, 300, 300, 100, 100, 250, 300, 300, 400, 400, 400],
];

/// Which of the radii tables character `c` (+0x42) takes.
pub fn body(c: u16) -> usize {
    match c {
        11 => 1,
        17 => 2,
        _ => 0,
    }
}

/// A fighter as the push-out sees it: its 8 spheres +0x4B4 (x, y, z, radius) from this frame's pose, the hips the
/// frame began with (+0x538, copied by 0x1BFE90 before the pose), its root (x, z) and facing +0x0E (65536 a turn).
pub struct Body {
    pub spheres: [[f32; 4]; 8],
    pub before: [f32; 3],
    pub root: [f32; 2],
    pub facing: u16,
}

impl Body {
    fn hips(&self) -> [f32; 3] {
        let s = self.spheres[3];
        [s[0], s[1], s[2]]
    }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The push-out of `a` and `b` (0x1BF680) when both moves are attacks (`attacking`: both moves' +0x30 non-zero):
/// what is added to each one's root and hips (+0x6B0: x, z). The deepest overlap of any two spheres; two attacks whose
/// points 200 ahead of the hips crossed push 400 at least, at once; else half of it a frame, each fighter along its
/// facing (turned back when the other is more than 90 degrees off it), the one whose hips moved more this frame
/// pushed more, and each carried along by the other's movement.
pub fn push_out(a: &Body, b: &Body, attacking: bool) -> ([f32; 2], [f32; 2]) {
    let mut depth = 0.0f32;
    for s in &a.spheres {
        for t in &b.spheres {
            let r = s[3] + t[3];
            if s[3] == 0.0 || t[3] == 0.0 || t.iter().zip(s).take(3).any(|(t, s)| (t - s).abs() >= r) {
                continue;
            }
            depth = depth.max(r - dist([s[0], s[1], s[2]], [t[0], t[1], t[2]]));
        }
    }
    let (ha, hb) = (a.hips(), b.hips());
    // 0x1000 units: 0x400 - facing / 16 (signed, toward zero)
    let turn = |f: u16| 0x400 - i32::from(f as i16) / 16;
    let rad = |t: i32| t as f32 * std::f32::consts::TAU / 4096.0;
    let mut whole = false;
    if attacking && (depth > 0.0 || (ha[1] - hb[1]).abs() < 300.0) {
        let ahead = |h: [f32; 3], f: u16| [h[0] + rad(turn(f)).cos() * 200.0, h[2] + rad(turn(f)).sin() * 200.0];
        let (pa, pb) = (ahead(ha, a.facing), ahead(hb, b.facing));
        let d = [pb[0] - pa[0], pb[1] - pa[1]];
        let r = [b.root[0] - a.root[0], b.root[1] - a.root[1]];
        if d[0].abs() < 500.0 && d[1].abs() < 500.0 && r[0] * d[0] + r[1] * d[1] < 0.0 {
            depth = depth.max(400.0);
            whole = true;
        }
    }
    if depth <= 0.0 {
        return ([0.0; 2], [0.0; 2]);
    }
    let (ma, mb) = (dist(ha, a.before), dist(hb, b.before));
    let to = ((hb[0] - ha[0]).atan2(hb[2] - ha[2]) * (65536.0 / std::f32::consts::TAU)) as i32 & 0xFFFF;
    let to = 0x400 - (to >> 4);
    // each pushes along its facing, or its back when the other is more than 90 degrees off it
    let side = |t: i32, to: i32| {
        let d = (t - to) & 0xFFF;
        if d.min(0x1000 - d) > 0x400 { t + 0x800 } else { t }
    };
    let (sa, sb) = (rad(side(turn(a.facing), to)), rad(side(turn(b.facing), to + 0x800)));
    let (wa, wb) = if ma == 0.0 && mb == 0.0 { (1.0, 1.0) } else { (ma, mb) };
    let s = if wa + wb == 0.0 { 1.0 } else { wa + wb };
    let (fa, fb) = (depth * wa / s, depth * wb / s);
    let na = [sb.cos() * mb - sa.cos() * fa, sb.sin() * mb - sa.sin() * fa];
    let nb = [sa.cos() * ma - sb.cos() * fb, sa.sin() * ma - sb.sin() * fb];
    // shortcut: the 16-frame +0x14C weighting (gp-0x5324) of throws is left out
    let k = if whole { 1.0 } else { 0.5 };
    (na.map(|v| v * k), nb.map(|v| v * k))
}

/// `v` (x, z in the fighter's frame) turned to facing `f` (+0x0E, 65536 a turn) as the game turns motion tracks.
pub fn turn(v: [f32; 2], f: u16) -> [f32; 2] {
    let (s, c) = (f32::from(f) * std::f32::consts::TAU / 65536.0).sin_cos();
    [v[0] * c + v[1] * s, v[1] * c - v[0] * s]
}

/// The root (x, z) a move switch leaves, by the taken entry's option word (+0x0C; 0x1A2740 keeps it in +0x324, bit 16
/// in +0x332, bit 17 in +0x333): `anchor` is +0x14, where the last pose put track 0 (the root plus track 0 turned by
/// the facing, before the frame's push-out), `hips` +0xE00, `tracks` the new move's tracks 0 and 1 (x, z, by the
/// character's scale +0xDB4) at its `frame` - 2 (at least 0), `facing` the new facing. 0x1A0F78 keeps track 0 where
/// it was (bit 17: the hips) as the new motion goes on from its frame (from nothing at frame 1); classes 0x400 /
/// 0xC00 / 0x1000 then re-root on the hips at the pose (+0x198, 0x1833D0), 0x1C00 puts the root on the anchor
/// (0x1A14E8), bit 16 and the other classes leave it.
/// shortcut: class 0x1800 (0x1A1320: a throw's partner put against the thrower's track 0 over 16 frames) leaves it;
/// upgrade with the throws.
pub fn switch_root(
    option: u32,
    root: [f32; 2],
    anchor: [f32; 2],
    hips: [f32; 2],
    tracks: [f32; 4],
    frame: u32,
    facing: u16,
) -> [f32; 2] {
    let less = |a: [f32; 2], v: [f32; 2]| {
        let t = turn(v, facing);
        [a[0] - t[0], a[1] - t[1]]
    };
    let both = [tracks[0] + tracks[2], tracks[1] + tracks[3]];
    let from = |v: [f32; 2]| if frame > 1 { v } else { [0.0; 2] };
    match option & 0x3C00 {
        _ if option & 0x1_0000 != 0 => root,
        0x400 | 0xC00 | 0x1000 => less(hips, both),
        0 | 0x800 | 0x2000 if option & 0x2_0000 != 0 => less(hips, from(both)),
        0 | 0x800 | 0x2000 => less(anchor, from([tracks[0], tracks[1]])),
        0x1C00 => anchor,
        _ => root,
    }
}

/// The move the defender reacts with (0x1A2368; 0x8000 | k = shortcut k) and the class it is entered by (+0x324, set by
/// 0x1A0D00: which pushback and turn of the record 0x1A2740 takes, [`pushback`]) from the landing hit's reaction record
/// (block 0, 80 bytes: u16 moves +0x34..+0x4E): guarded (+0x256) +0x48 / +0x4A; a counter hit (`counter` +0x261, or
/// +0xC8 & 0x400) by the side +0x88 from +0x34 / +0x3C / +0x44 / +0x40 (the pair's second when airborne, +0xC8 & 0x200),
/// or shortcuts 26-31 (0x1B1C30) when the record was not the chain's counter-hit one (`counter_record`, +0x32C);
/// airborne +0x4E; down (+0xC8 & 4) +0x4C; else by the side again (+0x38 at the front with +0x25A `strong`), the pair's
/// first when standing (+0xC8 & 2).
pub fn reaction(
    rec: &[u8],
    guarded: bool,
    strong: bool,
    counter: bool,
    state: u32,
    side: u16,
    counter_record: bool,
) -> Option<(u16, u16)> {
    let u = |o: usize| Some(u16::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let (air, standing) = (state & 0x200 != 0, state & 2 != 0);
    let pair = |o: usize, second: bool| u(if second { o + 2 } else { o });
    // by side: the front's pair, then 1, 2, 3 (side 3's second is +0x42)
    let by_side = |front: usize, second: bool| match side {
        0 => pair(front, second),
        1 => pair(0x3C, second),
        2 => pair(0x44, second),
        3 => pair(0x40, second),
        _ => None,
    };
    let with = |class: u16| move |m: u16| (m, class);
    if guarded {
        pair(0x48, !standing).map(with(0x17))
    } else if counter || state & 0x400 != 0 {
        if !counter_record {
            let k = match (air, side) {
                (false, 1) => 4,
                (false, 3) => 3,
                (false, _) => 0,
                (true, 1 | 2) => 5,
                (true, _) => 2,
            };
            return Some((0x801A + k, 0x2318));
        }
        by_side(0x34, air).map(with(0x2318))
    } else if air {
        u(0x4E).map(with(0x19))
    } else if state & 4 != 0 {
        u(0x4C).map(with(0x19))
    } else if strong {
        by_side(0x38, !standing).map(with([0x1A, 0x5D, 0x5C, 0x5E].get(usize::from(side)).copied().unwrap_or(0)))
    } else {
        by_side(0x34, !standing).map(with([0x5B, 0x5D, 0x5C, 0x5E].get(usize::from(side)).copied().unwrap_or(0)))
    }
}

/// The pushback a move entered by class `class` (+0x324 & 0x3F; 0x1A2740 / 0x1A1568) takes from the last hit's reaction
/// record `rec` (+0x338): the block 3 record (its index at +0x00 / +0x04 / +0x08 / +0x0C / +0x10 / +0x14 / +0x18), the
/// direction (u16 at +0x1C..+0x26, 0x8000 = straight away from the opponent) and the turn of the facing (s16 at
/// +0x28..+0x32); `None` for the classes without one.
pub fn pushback(rec: &[u8], class: u32) -> Option<(u32, u16, i16)> {
    let u = |o: usize| Some(u16::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let w = |o: usize| Some(u32::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let (r, d, t) = match class & 0x3F {
        0x17 => (0x18, 0x1C, 0x28),
        0x19 => (0x14, 0x26, 0x32),
        0x1A => (0x10, 0x1C, 0x30),
        0x1B | 0x1F => (0x00, 0x1C, 0x28),
        0x1C => (0x04, 0x1E, 0x2A),
        0x1D => (0x08, 0x20, 0x2C),
        0x1E => (0x0C, 0x22, 0x2E),
        _ => return None,
    };
    Some((w(r)?, u(d)?, u(t)? as i16))
}

/// A bone's local turn `m` (columns = the game's matrix rows) with `w` of the blend's difference `d` added and made a
/// turn again (0x183170: row 0 normalized, row 1 made square to it and normalized, row 2 = row 0 x row 1).
pub fn blend_turn(m: [[f32; 3]; 3], d: [[f32; 3]; 3], w: f32) -> [[f32; 3]; 3] {
    let ([[a0, a1, _], [b0, b1, _], [c0, c1, _]], [[e0, e1, _], [f0, f1, _], [g0, g1, _]]) = (m, d);
    let unit = |v: [f32; 3]| {
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if l == 0.0 { v } else { v.map(|x| x / l) }
    };
    let x @ [x0, x1, x2] = unit([a0 + w * e0, b0 + w * f0, c0 + w * g0]);
    let b = [a1 + w * e1, b1 + w * f1, c1 + w * g1];
    let k: f32 = x.iter().zip(b).map(|(x, b)| x * b).sum();
    let [y0, y1, y2] = unit([b[0] - x0 * k, b[1] - x1 * k, b[2] - x2 * k]);
    let [z0, z1, z2] = [x1 * y2 - x2 * y1, x2 * y0 - x0 * y2, x0 * y1 - x1 * y0];
    [[x0, y0, z0], [x1, y1, z1], [x2, y2, z2]]
}

/// The pelvis place `t` (track 1, x and z) as 0x254390 takes it into the frame of the global root's turn `r` (the rows
/// 0 and 2 of the game's matrix against x / z).
pub fn root_turned(r: [[f32; 3]; 3], t: [f32; 3]) -> [f32; 3] {
    [r[0][0] * t[0] + r[2][0] * t[2], t[1], r[0][2] * t[0] + r[2][2] * t[2]]
}

/// Integer division as the R5900 does it (toward zero; 0 when dividing by 0).
fn div(a: i32, b: i32) -> i32 {
    a.checked_div(b).unwrap_or(0)
}

/// Does attack segment `seg` (+0x33C: last frame's point x, y, z, this frame's x, y, z) touch the hurt sphere at `c`
/// of radius `r` (0x1C0FA0)? A box test, the segment cut to the sphere's height, then the nearest point in x / z.
pub fn hits(seg: [i32; 6], c: [i32; 3], r: i32) -> bool {
    let [x0, y0, z0, x1, y1, z1] = seg;
    let (dx, dy, dz) = (x1.wrapping_sub(x0), y1.wrapping_sub(y0), z1.wrapping_sub(z0));
    let far = |c: i32, d: i32, sum: i32| div(d, 2).abs() + r < c.wrapping_sub(div(sum, 2)).abs();
    if far(c[0], dx, x0.wrapping_add(x1)) || far(c[2], dz, z0.wrapping_add(z1)) || far(c[1], dy, y0.wrapping_add(y1)) {
        return false;
    }
    // the point at height y (12-bit fixed point, shifts rounding toward zero)
    let at = |y: i32| {
        let f = div(y.wrapping_sub(y0) << 12, dy);
        (x0 + div(f.wrapping_mul(dx), 4096), z0 + div(f.wrapping_mul(dz), 4096))
    };
    let (mut a, mut b) = ((x0, z0), (x1, z1));
    if y0 != y1 {
        let (top, bottom) = (c[1] + r, c[1] - r);
        if y1 < y0 {
            if top < y0 {
                a = at(top);
            }
            if y1 < bottom {
                b = at(bottom);
            }
        } else {
            if top < y1 {
                b = at(top);
            }
            if y0 < bottom {
                a = at(bottom);
            }
        }
    }
    let (ax, az) = (a.0 - c[0], a.1 - c[2]);
    let (ux, uz) = (b.0 - a.0, b.1 - a.1);
    let t = ux.wrapping_mul(ax).wrapping_add(uz.wrapping_mul(az)).wrapping_neg();
    let len = ux.wrapping_mul(ux).wrapping_add(uz.wrapping_mul(uz));
    let sq = |x: i32, z: i32| x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z));
    let d2 = if len == 0 || t < 0 {
        sq(ax, az)
    } else if len < t {
        sq(b.0 - c[0], b.1 - c[2])
    } else {
        let (px, pz) = (ax + div(ux.wrapping_mul(t), len), az + div(uz.wrapping_mul(t), len));
        sq(px, pz)
    };
    d2 <= r * r
}

/// A wall quad of the arena (MHO, `walls::faces`: arena space = game space, mm): its corners and outward normal.
pub type Wall = ([[f32; 3]; 4], [f32; 3]);

/// The game bones the walls hold off (0x2B0A40: the hips' root, the toes, the pelvis, a shoulder, the head) and their
/// radii (0x2B0A58).
pub const WALL_POINTS: [usize; 6] = [0, 20, 16, 12, 8, 3];
pub const WALL_RADII: [f32; 6] = [150.0, 150.0, 150.0, 150.0, 150.0, 225.0];

/// What a body point's wall test (0x1B86C8) found: the point put back out of the walls, its contact bits (+0x280 + k)
/// and the first wall it registered (+0x294: its normal's angle, 65536 a turn from +z toward +x).
pub struct WallHit {
    pub point: [f32; 3],
    pub bits: u8,
    pub wall: Option<u16>,
}

/// Body point `p` (radius `r`, at `last` a frame ago: +0x5B0) against `walls` (0x1B86C8 -> 0x1B7E28 per quad, again
/// while any moved it, 100 passes at most): a point that crossed a quad moved out by `r` (in x / z, at the height 100
/// whatever its own) between last frame and now, within the quad widened by `r`, goes back onto it 1 mm out. A contact
/// counts (0x1B8534) when the hips moved by the same are within the widened quad and the fighter heads into the wall
/// (`heading` - 0x8000 within 50 degrees of the normal: the body's turn while attacking, else the pushback's +0x2B4):
/// bits 1, 2, 4, 8 by the wall's angle to the body turn `yaw` in quarters of [-5, 95], [85, 185], [175, 275], [265,
/// 365] degrees. None: no wall moved it.
/// shortcut: every quad is tested (the PS2 picks them by 0x1952B0 round the path first), moving walls (0x1B7AB0) and
/// the lying fighter's test (0x1B8C40, +0x4C 6) are left out; upgrade with arenas that have them.
pub fn wall_point(
    walls: &[Wall],
    p: [f32; 3],
    last: [f32; 3],
    r: f32,
    hips: [f32; 3],
    yaw: u16,
    heading: u16,
) -> Option<WallHit> {
    let units = |a: f32| (a.rem_euclid(std::f32::consts::TAU) * 65535.0 / std::f32::consts::TAU) as i32 as i16;
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (mut out, mut hit) = (WallHit { point: p, bits: 0, wall: None }, false);
    for _ in 0..100 {
        let mut moved = false;
        for (q, normal) in walls {
            let (now, was) = ([out.point[0], 100.0, out.point[2]], [last[0], 100.0, last[2]]);
            // (0x1B7E28) n into the wall; the quad moved out by r
            let len = (normal[0] * normal[0] + normal[2] * normal[2]).sqrt();
            if len == 0.0 {
                continue;
            }
            let n = [-normal[0] / len, 0.0, -normal[2] / len];
            let moved_q = q.map(|c| [c[0] - n[0] * r, c[1], c[2] - n[2] * r]);
            let plane = dot(n, moved_q[0]);
            let (d_now, d_was) = (plane - dot(n, now), plane - dot(n, was));
            if d_now * d_was > 0.0 || d_now > 0.0 {
                continue;
            }
            let path = [was[0] - now[0], 0.0, was[2] - now[2]];
            let pl = dot(path, path).sqrt();
            let onto = |v: [f32; 3]| {
                let t = plane - dot(n, v);
                [v[0] + n[0] * t, v[1], v[2] + n[2] * t]
            };
            let cross = if pl == 0.0 || dot(n, path) == 0.0 {
                onto(now)
            } else {
                let d = path.map(|v| v / pl);
                let t = (plane - dot(n, was)) / dot(n, d);
                [was[0] + d[0] * t, was[1], was[2] + d[2] * t]
            };
            // the quad widened by r from its box's middle in x / z
            let (lo, hi) = q.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), c| {
                ([lo[0].min(c[0]), lo[1].min(c[2])], [hi[0].max(c[0]), hi[1].max(c[2])])
            });
            let mid = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
            let mut wide = moved_q;
            for (w, c) in wide.iter_mut().zip(q) {
                let (dx, dz) = (c[0] - mid[0], c[2] - mid[1]);
                let l = (dx * dx + dz * dz).sqrt();
                if l > 0.0 {
                    (w[0], w[2]) = (w[0] + dx / l * r, w[2] + dz / l * r);
                }
            }
            if !in_quad(&wide, n, cross) {
                continue;
            }
            let x = onto(now);
            let x = [x[0] - n[0], x[1], x[2] - n[2]];
            let delta = [x[0] - now[0], 0.0, x[2] - now[2]];
            // the angles (0x1B8228..): the wall's to my body turn, the normal's, and my heading's off it
            let side = (-i32::from(yaw as i16) - i32::from(units(normal[2].atan2(normal[0]))) - 0x2000) % 65535;
            let side = if side < 0 { side + 65535 } else { side };
            let wall = units((-normal[2]).atan2(normal[0])).wrapping_add(0x4000);
            let off = (heading.wrapping_sub(0x8000) as i16).wrapping_sub(wall);
            let off = if off < 0 { !off } else { off };
            let inside = in_quad(&wide, n, [hips[0] + delta[0], hips[1], hips[2] + delta[2]]);
            if inside && (off as u16) < 0x2390 {
                let s = side as u32;
                let within = |lo: u32, w: u32| s.wrapping_sub(lo) < w;
                out.bits |= u8::from(!(0x4390..=0xFC6F).contains(&s))
                    | u8::from(within(0x3C71, 0x471F)) << 1
                    | u8::from(within(0x7C71, 0x471F)) << 2
                    | u8::from(!(0x390..=0xBC70).contains(&s)) << 3;
                out.wall.get_or_insert(wall as u16);
            }
            out.point = [x[0], out.point[1], x[2]];
            moved = true;
        }
        hit |= moved;
        if !moved {
            break;
        }
    }
    hit.then_some(out)
}

/// Is `p` within quad `q` seen from its face (0x1B7770: turned so `n` is +z, every edge's cross product >= 0 in x / y)?
fn in_quad(q: &[[f32; 3]; 4], n: [f32; 3], p: [f32; 3]) -> bool {
    let pi = std::f32::consts::PI;
    let a = n[2].atan2(n[0]) - pi / 2.0;
    let a = if a > pi {
        a - 2.0 * pi
    } else if a < -pi {
        a + 2.0 * pi
    } else {
        a
    };
    let (s, c) = a.sin_cos();
    let flat = |v: [f32; 3]| [v[0] * c + v[2] * s, v[1]];
    let (q, p) = (q.map(flat), flat(p));
    q.iter()
        .zip(q.iter().cycle().skip(1))
        .all(|(a, b)| (a[0] - b[0]) * (p[1] - b[1]) - (a[1] - b[1]) * (p[0] - b[0]) >= 0.0)
}

/// The PS2's FPU as PCSX2 runs it: each operation rounded toward zero.
pub mod ps2 {
    /// `x` (an exact result, or `s` with its error `e`) rounded toward zero to f32.
    fn chop(s: f64, e: f64) -> f32 {
        let y = s as f32;
        let over = if f64::from(y) == s { e != 0.0 && (e < 0.0) == (s > 0.0) } else { f64::from(y).abs() > s.abs() };
        if over { f32::from_bits(y.to_bits() - 1) } else { y }
    }
    pub fn mul(a: f32, b: f32) -> f32 {
        chop(f64::from(a) * f64::from(b), 0.0)
    }
    pub fn add(a: f32, b: f32) -> f32 {
        let (a, b) = (f64::from(a), f64::from(b));
        let s = a + b;
        let v = s - a;
        chop(s, (a - (s - v)) + (b - v))
    }
    pub fn sub(a: f32, b: f32) -> f32 {
        add(a, -b)
    }
    fn ksin(x: f32, y: f32, iy: bool) -> f32 {
        const S: [u32; 6] = [0xBE2A_AAAB, 0x3C08_8889, 0xB950_0D01, 0x3638_EF1B, 0xB2D7_2F34, 0x2F2E_C9D3];
        let s = S.map(f32::from_bits);
        if x.to_bits() & 0x7FFF_FFFF < 0x3200_0000 && x as i32 == 0 {
            return x;
        }
        let z = mul(x, x);
        let v = mul(z, x);
        let r = add(s[1], mul(z, add(s[2], mul(z, add(s[3], mul(z, add(s[4], mul(z, s[5]))))))));
        if !iy {
            return add(x, mul(v, add(s[0], mul(z, r))));
        }
        sub(x, sub(sub(mul(z, sub(mul(0.5, y), mul(v, r))), y), mul(v, s[0])))
    }
    fn kcos(x: f32, y: f32) -> f32 {
        const C: [u32; 6] = [0x3D2A_AAAB, 0xBAB6_0B61, 0x37D0_0D01, 0xB493_F27C, 0x310F_74F6, 0xAD47_D74E];
        let c = C.map(f32::from_bits);
        let ix = x.to_bits() & 0x7FFF_FFFF;
        if ix < 0x3200_0000 && x as i32 == 0 {
            return 1.0;
        }
        let z = mul(x, x);
        let r =
            mul(z, add(c[0], mul(z, add(c[1], mul(z, add(c[2], mul(z, add(c[3], mul(z, add(c[4], mul(z, c[5])))))))))));
        if ix < 0x3E99_999A {
            return sub(1.0, sub(mul(0.5, z), sub(mul(z, r), mul(x, y))));
        }
        let qx = if ix > 0x3F48_0000 { 0.28125 } else { f32::from_bits(ix - 0x0100_0000) };
        sub(sub(1.0, qx), sub(sub(mul(0.5, z), qx), sub(mul(z, r), mul(x, y))))
    }
    /// newlib's __ieee754_rem_pio2f for |x| up to 2^7 pi / 2 (the turns' angles): n and x - n pi / 2 as two floats.
    fn rem_pio2(x: f32) -> (i32, f32, f32) {
        let [p1, p1t, p2, p2t, p3, p3t] =
            [0x3FC9_0F80u32, 0x3735_4443, 0x3735_4400, 0x2E85_A308, 0x2E85_A300, 0x248D_3132].map(f32::from_bits);
        let ix = x.to_bits() & 0x7FFF_FFFF;
        let neg = x.is_sign_negative();
        if ix < 0x4016_CBE4 {
            let (z, t, n) = if neg { (add(x, p1), -1.0, -1) } else { (sub(x, p1), 1.0, 1) };
            let (z, c) = if ix & 0xFFFF_FFF0 != 0x3FC9_0FD0 { (z, p1t) } else { (sub(z, mul(t, p2)), p2t) };
            let y0 = sub(z, mul(t, c));
            return (n, y0, sub(sub(z, y0), mul(t, c)));
        }
        let t = x.abs();
        let n = add(mul(t, f32::from_bits(0x3F22_F984)), 0.5) as i32;
        let f = n as f32;
        let (mut r, mut w) = (sub(t, mul(f, p1)), mul(f, p1t));
        let mut y0 = sub(r, w);
        let high = [0x3FC9_0F00u32, 0x4049_0F00].get((n - 1) as usize).copied();
        if n >= 32 || high.is_none_or(|h| ix & 0xFFFF_FF00 == h) {
            let j = (ix >> 23) as i32;
            let e = |y: f32| j - (y.to_bits() >> 23 & 0xFF) as i32;
            if e(y0) > 8 {
                let t = r;
                (r, w) = (sub(t, mul(f, p2)), mul(f, p2));
                w = sub(mul(f, p2t), sub(sub(t, r), w));
                y0 = sub(r, w);
                if e(y0) > 25 {
                    let t = r;
                    w = mul(f, p3);
                    r = sub(t, w);
                    w = sub(mul(f, p3t), sub(sub(t, r), w));
                    y0 = sub(r, w);
                }
            }
        }
        let y1 = sub(sub(r, y0), w);
        if neg { (-n, -y0, -y1) } else { (n, y0, y1) }
    }
    /// newlib's sinf (0x298770) on the PS2's FPU.
    pub fn sin(x: f32) -> f32 {
        if x.to_bits() & 0x7FFF_FFFF <= 0x3F49_0FD8 {
            return ksin(x, 0.0, false);
        }
        let (n, y0, y1) = rem_pio2(x);
        match n & 3 {
            0 => ksin(y0, y1, true),
            1 => kcos(y0, y1),
            2 => -ksin(y0, y1, true),
            _ => -kcos(y0, y1),
        }
    }
    /// newlib's cosf (0x2985C8) on the PS2's FPU.
    pub fn cos(x: f32) -> f32 {
        if x.to_bits() & 0x7FFF_FFFF <= 0x3F49_0FD8 {
            return kcos(x, 0.0);
        }
        let (n, y0, y1) = rem_pio2(x);
        match n & 3 {
            0 => kcos(y0, y1),
            1 => -ksin(y0, y1, true),
            2 => -kcos(y0, y1),
            _ => ksin(y0, y1, true),
        }
    }
    /// A turn (65536 a turn) as the pose takes it (0x1837F0): its negative as an s16, times 2 pi / 65536.
    pub fn angle(t: u16) -> f32 {
        mul(f32::from(t.wrapping_neg() as i16), f32::from_bits(0x38C9_0FDB))
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    /// A wall along x = -1000 facing +x: a hips' point crossing it goes back 1 mm outside its radius, a contact behind the
    /// body (bit 4 here: the wall's angle to a body turned to +x) while pushed into it; inside or along it, nothing.
    /// Christie's stance turned 16383 (row 13 of `t4_turns21_christie.json`): sinf / cosf and their sums rounded toward
    /// zero as PCSX2's hips show them.
    #[test]
    fn the_ps2_fpu_rounds_toward_zero() {
        use super::ps2::{add, angle, cos, sin};
        let a = angle(16383);
        assert_eq!((sin(a), cos(a)), (-0.99999994, 9.5919764e-5));
        assert_eq!(add(1.0, -1.0 / 1073741824.0), 0.99999994);
        assert_eq!(add(-1.0, 1.0 / 1073741824.0), -0.99999994);
    }

    #[test]
    fn the_walls_hold_a_point_off() -> anyhow::Result<()> {
        let wall: Wall = (
            [
                [-1000.0, -500.0, -2000.0],
                [-1000.0, -500.0, 2000.0],
                [-1000.0, 3000.0, 2000.0],
                [-1000.0, 3000.0, -2000.0],
            ],
            [1.0, 0.0, 0.0],
        );
        let walls = [wall, (wall.0.map(|c| [c[0], c[1], -c[2]]), wall.1)];
        let hips = [-800.0, 900.0, 0.0];
        let into = 0xC000;
        let hit = walls.iter().find_map(|w| {
            wall_point(std::slice::from_ref(w), [-900.0, 900.0, 0.0], [-800.0, 900.0, 0.0], 150.0, hips, 0x4000, into)
        });
        let hit = hit.ok_or_else(|| anyhow::anyhow!("the point crossed the wall"))?;
        assert!((hit.point[0] + 849.0).abs() < 0.01 && hit.point[2].abs() < 0.01, "{:?}", hit.point);
        assert_eq!(hit.bits, 4);
        assert_eq!(hit.wall, Some(0x4000));
        // not heading into it: put back, no contact
        let hit = walls.iter().find_map(|w| {
            wall_point(std::slice::from_ref(w), [-900.0, 900.0, 0.0], [-800.0, 900.0, 0.0], 150.0, hips, 0x4000, 0x4000)
        });
        assert!(hit.is_some_and(|h| h.bits == 0 && h.wall.is_none()));
        // already past the wall's face last frame, or moving along it outside: left alone
        assert!(walls.iter().all(|w| {
            wall_point(std::slice::from_ref(w), [-900.0, 900.0, 0.0], [-880.0, 900.0, 0.0], 150.0, hips, 0x4000, into)
                .is_none()
        }));
        assert!(walls.iter().all(|w| {
            wall_point(std::slice::from_ref(w), [-800.0, 900.0, 100.0], [-800.0, 900.0, 0.0], 150.0, hips, 0x4000, into)
                .is_none()
        }));
        Ok(())
    }

    use super::*;

    fn f(v: &serde_json::Value) -> f32 {
        v.as_f64().unwrap_or(f64::NAN) as f32
    }
    fn i(v: &serde_json::Value) -> i32 {
        v.as_i64().unwrap_or(i64::MIN) as i32
    }

    #[test]
    fn push_out_and_hits_as_pcsx2() -> anyhow::Result<()> {
        let Some(ps2) = crate::trace("t4_fight_steve.json") else { return Ok(()) };
        let ps2: serde_json::Value = serde_json::from_str(&ps2)?;
        let body = |p: &serde_json::Value, k: usize| Body {
            spheres: std::array::from_fn(|s| {
                let v = &p["spheres"][k][s];
                [f(&v[0]), f(&v[1]), f(&v[2]), PUSH_RADII[0][s]]
            }),
            before: std::array::from_fn(|c| f(&p["before"][k][c])),
            root: [0.0; 2],
            facing: i(&p["facing"][k]) as u16,
        };
        let pushes = ps2["push"].as_array().map_or(&[][..], |v| v);
        assert!(pushes.len() > 10);
        for p in pushes {
            // (Steve's jab and straight are no attacks to each other: the dummy stands)
            let (a, b) = push_out(&body(p, 0), &body(p, 1), false);
            for (k, got) in [a, b].iter().enumerate() {
                for c in 0..2 {
                    let want = f(&p["push"][k][c]);
                    assert!(
                        (got[c] - want).abs() < 0.05,
                        "row {} frame {}: {got:?} vs {}",
                        p["row"],
                        p["frame"],
                        p["push"]
                    );
                }
            }
        }
        for h in ps2["hits"].as_array().map_or(&[][..], |v| v) {
            let segs = h["segments"].as_array().map_or(&[][..], |v| v);
            let got: Vec<usize> = segs
                .iter()
                .flat_map(|s| {
                    (0..14).filter(move |&k| {
                        let c = &h["spheres"][k];
                        hits(std::array::from_fn(|j| i(&s[j])), [i(&c[0]), i(&c[1]), i(&c[2])], HURT_RADII[0][k])
                    })
                })
                .collect();
            // a move hits once (0x1A4E50): the frames after its hit are not hits on the PS2
            if h["ps2"] == 1 {
                assert!(!got.is_empty(), "row {} frame {}: no hit", h["row"], h["frame"]);
            }
        }
        // a sweep beside a sphere, above it, through it
        assert!(!hits([0, 1000, 500, 0, 1000, -500], [300, 1000, 0], 250));
        assert!(!hits([0, 1600, 500, 0, 1600, -500], [0, 1000, 0], 250));
        assert!(hits([0, 1600, 500, 0, 800, -500], [0, 1000, 0], 250));
        Ok(())
    }
}
