//! Grass, ferns, stones and fallen wood around the camera, made in 16 m squares.
use super::{glb::Vertex, world::Sight};
use crate::jsmath::*;
use crate::stage::{noise::{gradient, Rng}, roads::Cover, Stage};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::collections::HashMap;

/// Model names; stones and wood come after the plants.
pub const KINDS: [&str; 33] = [
    "grass_green_a", "grass_green_b", "grass_dry_a", "grass_tall_a", "grass_tall_b", "fern_a", "fern_b",
    "bilberry_a", "bilberry_b", "heather_a", "heather_b", "juniper_a", "juniper_b", "fireweed_a", "daisy_a",
    "moss_a", "moss_b", "moss_c", "rock_b_LOD2", "rock_h_LOD1", "branch_a_LOD1", "branch_b_LOD1",
    "branch_c_LOD1", "log_a_LOD0", "log_b_LOD0", "stump_a_LOD0",
    // Made in `homes`.
    "bush_dry_a", "bush_dry_b", "agave",
    // More stones.
    "rock_f_LOD2", "rock_j_LOD2", "rock_c_LOD1", "rock_l_LOD1",
];
/// Those made of blades.
pub const GRASS: [&str; 5] = [KINDS[0], KINDS[1], KINDS[2], KINDS[3], KINDS[4]];
const GREEN_A: usize = 0;
const GREEN_B: usize = 1;
const DRY: usize = 2;
const TALL_A: usize = 3;
const TALL_B: usize = 4;
const FERN_A: usize = 5;
const FERN_B: usize = 6;
const BIL_A: usize = 7;
const BIL_B: usize = 8;
const HEA_A: usize = 9;
const HEA_B: usize = 10;
const JUN_A: usize = 11;
const JUN_B: usize = 12;
const FIRE: usize = 13;
const DAISY: usize = 14;
const MOSS_A: usize = 15;
const MOSS_B: usize = 16;
pub const STONE: usize = 18;
const STONE2: usize = 19;
const BRANCH: usize = 20;
const LOG_A: usize = 23;
const LOG_B: usize = 24;
const STUMP: usize = 25;
const BUSH: usize = 26;
const AGAVE: usize = 28;
const MORE: usize = 29;
/// How far undergrowth is seen with a normal lens.
pub const REACH: f64 = 230.0;
/// From here on their light models are drawn, metres.
pub const LIGHT: f64 = 24.0;
/// The same in half a window.
pub const SOON: f64 = 14.0;
/// How far a plant is seen: all of them close by, ever fewer farther away. `v`: 0 to 1, its own.
fn reach(k: usize, v: f64) -> f32 {
    let large = matches!(k, JUN_A | JUN_B | FIRE | LOG_A | LOG_B | STUMP | STONE2 | BUSH..=AGAVE) || k > MORE + 1;
    (44.0 * (v + 0.004).powf(-0.6) * if large { 1.6 } else { 1.0 }).min(REACH - 2.0) as f32
}
/// What throws a shadow of its own.
pub fn casts(k: usize) -> bool {
    k > STONE && !pebble(k)
}
/// Small stones, which cast no shadow of their own.
pub fn pebble(k: usize) -> bool {
    k == STONE || k == MORE || k == MORE + 1
}

/// Tells the shader how wide blades and stalks of grass are, so that it can keep them from getting
/// thinner than a pixel: `col[3]` is the way across, a turn being 254, and `col[2]` half the width in
/// tenths of a millimetre, odd for a stalk. A blade is seven points: three pairs and the tip, which
/// becomes a pair too; a stalk is two pairs. `light`: one of the pairs in between goes, the one that matters less.
pub fn blades(v: &mut Vec<Vertex>, idx: &mut Vec<u32>, light: bool) {
    let mark = |v: &mut Vertex, way: Vec3, half: f32, stalk: bool| {
        v.col[3] = (way.z.atan2(way.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 254.0).round() as u8 % 254;
        v.col[2] = ((half * 1e4).round().min(254.0) as u8) & 254 | stalk as u8;
    };
    let at = |v: &Vertex| Vec3::from(v.pos);
    let mut more = vec![];
    let mut t = 0;
    while t < idx.len() {
        let a = idx[t..].iter().take(3).copied().min().unwrap();
        let made_of = |tris: usize, n: u32| idx.get(t..t + tris * 3).is_some_and(|q| q.iter().all(|i| (a..a + n).contains(i)));
        let b = a as usize;
        let (blade, stalk) = (made_of(5, 7), made_of(2, 4) && at(&v[b]).distance(at(&v[b + 1])) < 0.01);
        if !blade && !stalk {
            t += 3;
            continue;
        }
        // The same way for all of it: it is its own number too.
        let way = (at(&v[b + 1]) - at(&v[b])).normalize_or(Vec3::X);
        for k in [b, b + 2, b + 4].into_iter().take(if blade { 3 } else { 2 }) {
            let half = at(&v[k + 1]).distance(at(&v[k])) / 2.0;
            mark(&mut v[k], -way, half, stalk && !blade);
            mark(&mut v[k + 1], way, half, stalk && !blade);
        }
        if blade {
            let mut tip = v[b + 6];
            mark(&mut v[b + 6], -way, 0.0, false);
            mark(&mut tip, way, 0.0, false);
            let end = v.len() as u32;
            v.push(tip);
            if light {
                let mid = |k: usize| (at(&v[k]) + at(&v[k + 1])) / 2.0;
                let bow = |p: Vec3, a: Vec3, b: Vec3| (p - a).cross(b - a).length() / a.distance(b).max(1e-6);
                let [p, q, r, s] = [mid(b), mid(b + 2), mid(b + 4), at(&v[b + 6])];
                let m = if bow(q, p, r) < bow(r, q, s) { a + 4 } else { a + 2 };
                // The same way round as the first triangle of the file.
                let way = [m, a + 1, a, m, m + 1, a + 1, a + 6, m + 1, m, a + 6, end, m + 1];
                idx.splice(t..t + 15, way);
                t += 12;
                continue;
            }
            more.extend([a + 6, end, a + 5]);
        }
        t += if blade { 15 } else { 6 };
    }
    idx.extend(more);
}

/// The first plant that does not bend.
pub const STIFF: usize = MOSS_A;

pub const SIZE: f64 = 16.0;
type Rows = [[f32; 4]; 3];

struct Square {
    used: u64,
    /// The lowest and highest ground.
    y: [f32; 2],
    /// By kind, those seen farthest first, and how far that is.
    kinds: Vec<(usize, Vec<(f32, Rows)>)>,
}
/// How a square is seen: how near it comes, and whether it is in the picture.
pub struct Seen {
    pub at: (i32, i32),
    pub near: f64,
    pub shown: bool,
}

pub struct Plants {
    squares: HashMap<(i32, i32), Square>,
    meadows: Vec<[f64; 3]>,
    tick: u64,
}

pub fn rows(m: &Mat4) -> Rows {
    let t = m.transpose();
    [t.x_axis.to_array(), t.y_axis.to_array(), t.z_axis.to_array()]
}

/// First entry whose limit is above `v`.
fn pick(v: f64, t: &[(f64, usize)]) -> usize {
    t.iter().find(|(l, _)| v < *l).unwrap_or(t.last().unwrap()).1
}

impl Plants {
    pub fn new(s: &Stage) -> Plants {
        Plants { squares: HashMap::new(), meadows: super::land::meadows(s), tick: 0 }
    }

    /// Calls `f` with the plants of every square within `r` of a point that is in the picture or close
    /// by, as many of them as are seen from there. `k`: how much farther away things look than with a
    /// normal lens. Makes at most `budget` new squares, those in the picture first.
    pub fn around(
        &mut self,
        s: &Stage,
        eye: &Sight,
        r: f64,
        k: f64,
        budget: usize,
        mut f: impl FnMut(&Seen, usize, &[(f32, Rows)]),
    ) {
        self.tick += 1;
        let (x, z) = (eye.pos.x as f64, eye.pos.z as f64);
        let mut q = vec![];
        let cell = |v: f64| (v / SIZE).floor() as i32;
        let half = s.size.map(|v| v / 2.0 - SIZE);
        for b in cell(z - r)..=cell(z + r) {
            for a in cell(x - r)..=cell(x + r) {
                if (a as f64 * SIZE).abs() > half[0] || (b as f64 * SIZE).abs() > half[1] {
                    continue;
                }
                let e = |k: i32, v: f64| ((k as f64 + 0.5) * SIZE - v).abs();
                let (dx, dz) = (e(a, x), e(b, z));
                let near = hypot2(f64::max(dx - 8.0, 0.0), f64::max(dz - 8.0, 0.0));
                if near >= r {
                    continue;
                }
                let have = self.squares.get(&(a, b));
                let (x0, z0) = (a as f64 * SIZE, b as f64 * SIZE);
                let y = have.map_or_else(
                    || {
                        let h = s.terr(x0 + 8.0, z0 + 8.0) as f32;
                        [h - 12.0, h + 12.0]
                    },
                    |v| v.y,
                );
                let lo = Vec3::new(x0 as f32 - 1.0, y[0] - 1.0, z0 as f32 - 1.0);
                let hi = Vec3::new(x0 as f32 + SIZE as f32 + 1.0, y[1] + 3.0, z0 as f32 + SIZE as f32 + 1.0);
                // Nothing is made for what fog hides.
                if near > 40.0 && !eye.clear(lo, hi) {
                    continue;
                }
                q.push((have.is_some(), Seen { at: (a, b), near, shown: eye.shows(lo, hi) }));
            }
        }
        let late = |v: &Seen| v.near + if v.shown || v.near < 40.0 { 0.0 } else { 1000.0 };
        let mut new: Vec<&Seen> = q.iter().filter(|v| !v.0).map(|v| &v.1).collect();
        new.sort_by(|a, b| late(a).total_cmp(&late(b)));
        let new = &new[..budget.min(new.len())];
        let make = |l: &[&Seen]| -> Vec<_> { l.iter().map(|v| (v.at, self.make(s, v.at.0, v.at.1))).collect() };
        // All of them at once after a start or a jump: there every core helps.
        let made = if new.len() < 40 {
            make(new)
        } else {
            let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
            std::thread::scope(|sc| {
                // Every thread gets a part of the near ones, which hold the most.
                let l: Vec<_> = (0..cores)
                    .map(|c| {
                        let part: Vec<_> = new.iter().skip(c).step_by(cores).copied().collect();
                        sc.spawn(move || make(&part))
                    })
                    .collect();
                l.into_iter().flat_map(|t| t.join().unwrap()).collect()
            })
        };
        self.squares.extend(made);
        // The nearest first: they hide much of the others.
        q.sort_by(|a, b| a.1.near.total_cmp(&b.1.near));
        for (_, v) in &q {
            let Some(e) = self.squares.get_mut(&v.at) else { continue };
            e.used = self.tick;
            if v.shown || v.near < 40.0 {
                for (kind, l) in &e.kinds {
                    f(v, *kind, &l[..l.partition_point(|p| p.0 as f64 > v.near * k)]);
                }
            }
        }
        if self.squares.len() > 3000 {
            let old = self.tick.saturating_sub(120);
            self.squares.retain(|_, v| v.used > old);
        }
    }

    fn make(&self, t: &Stage, a: i32, b: i32) -> Square {
        let snow = t.is_snow();
        let desert = t.dry();
        let mut rng = Rng::new((a.wrapping_mul(92821) ^ b.wrapping_mul(68917)) as u32);
        let (j, z) = (a as f64 * SIZE, b as f64 * SIZE);
        let field = t.data().cover(j + 8.0, z + 8.0) == Cover::Open;
        let meadow = field
            || self.meadows.iter().any(|m| (m[0] - j - 8.0).powi(2) + (m[1] - z - 8.0).powi(2) < (m[2] + 2.0).powi(2));
        let g = &t.terrain;
        let near = {
            let q = |v: f64, o: f64, n: usize| clamp(round((v + 8.0 - o) / g.gs), 0.0, (n - 1) as f64) as usize;
            let k = q(z, g.z0, g.nz) * g.n + q(j, g.x0, g.n);
            if g.near[k] < 0 { 99.0 } else { g.dist[k] as f64 }
        };
        let gap = if near < 22.0 || meadow { 0.5 } else { 0.8 };
        let n = round(SIZE / gap) as usize;
        let mut out: Vec<Vec<(f32, Rows)>> = vec![vec![]; KINDS.len()];
        let mut y = [f32::MAX, f32::MIN];
        for row in 0..n {
            for col in 0..n {
                let x = j + (col as f64 + rng.next()) * gap;
                let w = z + (row as f64 + rng.next()) * gap;
                let (at, dt, ft) = (rng.next(), rng.next(), rng.next());
                let turn = rng.next() * 6.283;
                if at > 0.98 {
                    continue;
                }
                let s = t.ground(x, w);
                if s.h < t.water_at(x, w) + 0.05 || t.side(x, w).is_some_and(|q| q.0 < 0.15 + 0.5 * ft) {
                    continue;
                }
                let k = clamp(s.s.trunc(), 0.0, (t.n - 1) as f64) as usize;
                let edge = if s.d.abs() < 90.0 { s.d.abs() - t.hw[k] as f64 } else { 99.0 };
                let ot = gradient(x * 0.09, w * 0.09);
                let wt = gradient(x * 0.031 + 7.0, w * 0.031);
                let third = (ft * 3.0) as usize;
                let mut sink = 0.02;
                let mut size;
                let mut kind;
                let slope = (1.0 / (s.ny * s.ny).max(1e-3) - 1.0).max(0.0).sqrt();
                let rock = t.cliff(x, w, slope, edge);
                if rock > 0.3 {
                    // A tuft here and there, where earth lies in a crack.
                    if snow || at >= 0.004 + 0.07 * smooth(0.15, 0.6, ot) * (1.0 - 0.7 * rock) {
                        continue;
                    }
                    kind = pick(dt, &[(0.45, DRY), (0.75, GREEN_A), (0.9, if desert { DRY } else { HEA_A }), (2.0, if desert { DRY } else { FERN_B })]);
                    size = 0.3 + 0.8 * ft * ft;
                } else if desert {
                    // How many stand on a square metre.
                    let v = at / (gap * gap);
                    let thick = clamp(0.8 + 1.5 * ot, 0.15, 1.8);
                    let paved = t.tar[k] > 0.5;
                    if edge < 0.55 {
                        if edge < -0.75 && at >= 0.012 || edge <= -2.6 || at >= if paved { 0.05 } else { 0.3 } {
                            continue;
                        }
                        (kind, size, sink) = (STONE, 0.07 + 0.24 * ft * ft * ft, 0.012);
                    } else {
                        let stones = if edge < 3.0 { 0.5 } else { 0.16 };
                        let grow = v - stones;
                        kind = match () {
                            _ if grow < 0.0 => STONE,
                            _ if s.ny < 0.75 => continue,
                            _ if edge > 1.2 && grow < 0.085 * thick => BUSH + (dt > 0.5) as usize,
                            _ if grow < 0.24 * thick => DRY,
                            _ if edge > 5.0 && grow < 0.24 * thick + 0.02 => STONE2,
                            _ if edge > 5.0 && grow < 0.24 * thick + 0.0225 => AGAVE,
                            _ if edge > 4.0 && grow < 0.24 * thick + 0.0285 => BRANCH + third,
                            _ => continue,
                        };
                        size = match kind {
                            STONE => 0.12 + 0.55 * ft * ft,
                            STONE2 => 0.4 + 1.2 * ft * ft,
                            _ => 0.65 + 0.75 * ft,
                        };
                    }
                } else if s.ny < 0.7 {
                    // On a steep bank it grows in patches.
                    if snow || at >= 0.05 + 0.4 * smooth(-0.1, 0.6, ot) {
                        continue;
                    }
                    kind = pick(dt, &[(0.3, GREEN_A), (0.55, DRY), (0.72, GREEN_B), (0.82, HEA_A), (0.9, FERN_A), (0.96, FERN_B), (2.0, JUN_B)]);
                    size = 0.45 + 0.9 * ft;
                } else if snow {
                    if edge < 0.25 {
                        if edge <= -0.9 || at >= 0.1 {
                            continue;
                        }
                        (kind, size, sink) = (STONE, 0.1 + 0.22 * ft * ft, 0.01);
                    } else if edge < 12.0 {
                        if at >= 0.035 + 0.06 * smooth(0.1, 0.6, ot) {
                            continue;
                        }
                        kind = pick(dt, &[(0.55, DRY), (0.9, TALL_B), (2.0, STONE)]);
                        (size, sink) = (0.7 + 0.6 * ft, 0.12);
                    } else {
                        if at >= 0.012 + 0.05 * smooth(0.2, 0.7, ot) {
                            continue;
                        }
                        kind = pick(dt, &[(0.5, TALL_B), (0.8, DRY), (0.9, JUN_A), (2.0, STONE2)]);
                        (size, sink) = (0.7 + 0.7 * ft, 0.15);
                    }
                } else if edge < 0.55 {
                    if edge < -0.75 || t.tar[k] > 0.5 {
                        if at >= 0.012 || edge <= -2.6 {
                            continue;
                        }
                        (kind, size) = (STONE, 0.05 + 0.09 * ft);
                    } else if at < 0.34 {
                        (kind, size, sink) = (STONE, 0.08 + 0.26 * ft * ft * ft, 0.012);
                    } else if at < 0.42 && edge > 0.2 {
                        (kind, size) = (if dt < 0.6 { GREEN_A } else { DRY }, 0.5 + 0.4 * ft);
                    } else {
                        continue;
                    }
                } else if edge < 3.2 {
                    if at > 0.52 + 0.3 * ot {
                        if at <= 0.955 {
                            continue;
                        }
                        (kind, size) = (STONE, 0.15 + 0.4 * ft);
                    } else {
                        let tall = if edge <= 1.3 { GREEN_B } else if ft < 0.5 { TALL_A } else { TALL_B };
                        kind = pick(
                            dt,
                            &[(0.34, GREEN_A), (0.58, GREEN_B), (0.76, DRY), (0.9, tall), (0.945, DAISY), (0.975, FIRE), (2.0, MOSS_B)],
                        );
                        size = 0.75 + 0.65 * ft;
                    }
                } else if meadow {
                    if at > 0.62 {
                        continue;
                    }
                    kind = pick(dt, &[(0.3, TALL_A), (0.6, TALL_B), (0.8, GREEN_B), (0.95, DRY), (2.0, DAISY)]);
                    size = 0.8 + 0.6 * ft;
                } else if edge < 10.0 {
                    if at > 0.36 + 0.22 * ot {
                        continue;
                    }
                    let fire = if wt > 0.1 { 0.94 } else { 0.0 };
                    kind = pick(
                        dt,
                        &[
                            (0.2, TALL_A), (0.36, TALL_B), (0.5, GREEN_B), (0.6, FERN_A), (0.68, FERN_B), (0.76, HEA_A),
                            (0.86, BIL_B), (0.92, MOSS_A), (fire, FIRE), (0.955, JUN_B), (0.985, BRANCH + third), (2.0, STONE2),
                        ],
                    );
                    size = if kind == STONE2 { 0.3 + 0.5 * ft } else { 0.8 + 0.6 * ft };
                } else {
                    if at > 0.4 + 0.28 * ot {
                        continue;
                    }
                    kind = pick(
                        dt,
                        &[
                            (0.3, BIL_A), (0.52, BIL_B), (0.6, HEA_A), (0.66, HEA_B), (0.73, if wt > 0.0 { FERN_A } else { TALL_B }),
                            (0.78, FERN_B), (0.84, GREEN_B), (0.915, MOSS_A + third), (0.945, JUN_A), (0.986, BRANCH + third),
                            (0.9925, STONE2), (0.9955, LOG_A), (0.9978, LOG_B), (2.0, STUMP),
                        ],
                    );
                    size = if kind == STONE2 { 0.4 + 0.9 * ft * ft } else { 0.8 + 0.6 * ft };
                }
                if kind == LOG_A || kind == LOG_B {
                    (size, sink) = (0.8 + 0.4 * ft, 0.05);
                }
                let stone = kind == STONE || kind == STONE2;
                if stone {
                    // They are models of one metre; several shapes.
                    size *= if kind == STONE { 0.4 } else { 0.8 };
                    let which = (turn * 97.0) as usize % 3;
                    if which > 0 {
                        kind = MORE + which - 1 + if kind == STONE { 0 } else { 2 };
                    }
                } else if (MOSS_A..MOSS_A + 3).contains(&kind) {
                    size *= 0.35 + 1.1 * ft * ft;
                }
                let rot = if stone {
                    rng.next();
                    let tilt = (rng.next() - 0.5) * 0.9;
                    let lean = (rng.next() - 0.5) * 0.9;
                    Quat::from_euler(EulerRot::XZY, tilt as f32, lean as f32, turn as f32)
                } else {
                    let q = Quat::from_rotation_y(turn as f32);
                    if kind >= MOSS_A {
                        Quat::from_rotation_arc(Vec3::Y, Vec3::new(s.nx as f32, s.ny as f32, s.nz as f32)) * q
                    } else {
                        // On a bank they lean out of it a little.
                        let up = Vec3::new(s.nx as f32 * 0.4, s.ny as f32 + 0.6 * (1.0 - s.ny as f32), s.nz as f32 * 0.4).normalize();
                        if s.ny < 0.8 { Quat::from_rotation_arc(Vec3::Y, up) * q } else { q }
                    }
                };
                let y1 = s.h - sink * if stone { size } else { 1.0 };
                let m = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size as f32),
                    rot,
                    Vec3::new(x as f32, y1 as f32, w as f32),
                );
                y = [y[0].min(s.h as f32), y[1].max(s.h as f32)];
                // Its own number, from its place.
                out[kind].push((reach(kind, (turn * 1613.7).fract()), rows(&m)));
            }
        }
        out.iter_mut().for_each(|l| l.sort_by(|a, b| b.0.total_cmp(&a.0)));
        Square { used: 0, y, kinds: out.into_iter().enumerate().filter(|(_, l)| !l.is_empty()).collect() }
    }
}
