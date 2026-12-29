//! Grass, ferns, stones and fallen wood around the camera, made in 16 m squares.
use crate::jsmath::*;
use crate::stage::{noise::{gradient, Rng}, roads::Cover, Stage};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::collections::HashMap;

/// Model names; stones and wood come after the plants.
pub const KINDS: [&str; 29] = [
    "grass_green_a", "grass_green_b", "grass_dry_a", "grass_tall_a", "grass_tall_b", "fern_a", "fern_b",
    "bilberry_a", "bilberry_b", "heather_a", "heather_b", "juniper_a", "juniper_b", "fireweed_a", "daisy_a",
    "moss_a", "moss_b", "moss_c", "boulder_f_LOD2", "boulder_e_LOD1", "branch_a_LOD1", "branch_b_LOD1",
    "branch_c_LOD1", "log_a_LOD0", "log_b_LOD0", "stump_a_LOD0",
    // Made in `homes`.
    "bush_dry_a", "bush_dry_b", "agave",
];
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

/// The first plant that does not bend.
pub const STIFF: usize = MOSS_A;

pub const SIZE: f64 = 16.0;
type Rows = [[f32; 4]; 3];

struct Square {
    used: u64,
    kinds: Vec<(usize, Vec<Rows>)>,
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

    /// Calls `f` with every filled square within `r` of a point, nearest first.
    /// Makes at most `budget` new squares.
    pub fn around(&mut self, s: &Stage, x: f64, z: f64, r: f64, budget: usize, mut f: impl FnMut((i32, i32), usize, &[Rows])) {
        self.tick += 1;
        let mut q = vec![];
        let cell = |v: f64| (v / SIZE).floor() as i32;
        let half = s.size.map(|v| v / 2.0 - SIZE);
        for b in cell(z - r)..=cell(z + r) {
            for a in cell(x - r)..=cell(x + r) {
                if (a as f64 * SIZE).abs() > half[0] || (b as f64 * SIZE).abs() > half[1] {
                    continue;
                }
                let e = |k: i32, v: f64| f64::max(((k as f64 + 0.5) * SIZE - v).abs() - 8.0, 0.0);
                let d = hypot2(e(a, x), e(b, z));
                if d < r {
                    q.push((d, a, b));
                }
            }
        }
        q.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut left = budget;
        for (_, a, b) in q {
            if !self.squares.contains_key(&(a, b)) {
                if left == 0 {
                    continue;
                }
                left -= 1;
                let v = self.make(s, a, b);
                self.squares.insert((a, b), v);
            }
            let v = self.squares.get_mut(&(a, b)).unwrap();
            v.used = self.tick;
            v.kinds.iter().for_each(|(k, l)| f((a, b), *k, l));
        }
        if self.squares.len() > 520 {
            let old = self.tick.saturating_sub(120);
            self.squares.retain(|_, v| v.used > old);
        }
    }

    fn make(&self, t: &Stage, a: i32, b: i32) -> Square {
        let snow = t.is_snow();
        let desert = t.desert();
        let mut rng = Rng::new((a.wrapping_mul(92821) ^ b.wrapping_mul(68917)) as u32);
        let (j, z) = (a as f64 * SIZE, b as f64 * SIZE);
        let field = t.real().is_some_and(|m| m.cover(j + 8.0, z + 8.0) == Cover::Open);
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
        let mut out: Vec<Vec<Rows>> = vec![vec![]; KINDS.len()];
        for row in 0..n {
            for col in 0..n {
                let x = j + (col as f64 + rng.next()) * gap;
                let y = z + (row as f64 + rng.next()) * gap;
                let (at, dt, ft) = (rng.next(), rng.next(), rng.next());
                let turn = rng.next() * 6.283;
                if at > 0.98 {
                    continue;
                }
                let s = t.ground(x, y);
                if s.h < t.water_at(x, y) + 0.05 || t.side(x, y).is_some_and(|q| q.0 < 0.15 + 0.5 * ft) {
                    continue;
                }
                let k = clamp(s.s.trunc(), 0.0, (t.n - 1) as f64) as usize;
                let edge = if s.d.abs() < 90.0 { s.d.abs() - t.hw[k] as f64 } else { 99.0 };
                let ot = gradient(x * 0.09, y * 0.09);
                let wt = gradient(x * 0.031 + 7.0, y * 0.031);
                let third = (ft * 3.0) as usize;
                let mut sink = 0.02;
                let mut size = 1.0;
                let kind;
                if desert {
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
                    if at >= 0.1 || snow {
                        continue;
                    }
                    kind = if dt < 0.5 { MOSS_A } else { FERN_B };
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
                let rot = if stone {
                    rng.next();
                    let tilt = (rng.next() - 0.5) * 0.9;
                    let lean = (rng.next() - 0.5) * 0.9;
                    Quat::from_euler(EulerRot::XZY, tilt as f32, lean as f32, turn as f32)
                } else {
                    let q = Quat::from_rotation_y(turn as f32);
                    if kind >= BRANCH {
                        Quat::from_rotation_arc(Vec3::Y, Vec3::new(s.nx as f32, s.ny as f32, s.nz as f32)) * q
                    } else {
                        q
                    }
                };
                let y1 = s.h - sink * if stone { size } else { 1.0 };
                let m = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size as f32),
                    rot,
                    Vec3::new(x as f32, y1 as f32, y as f32),
                );
                out[kind].push(rows(&m));
            }
        }
        Square { used: 0, kinds: out.into_iter().enumerate().filter(|(_, l)| !l.is_empty()).collect() }
    }
}
