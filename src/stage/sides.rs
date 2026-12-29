//! Public roads that leave a stage at its crossings: how they lie in the land and where they are.
use super::roads::Side;
use super::{surf, Stage, Terrain};
use crate::jsmath::*;

/// The road of the stage.
pub struct Main<'a> {
    pub x: &'a [f32],
    pub z: &'a [f32],
    pub y: &'a [f32],
    pub tx: &'a [f32],
    pub tz: &'a [f32],
    pub bank: &'a [f32],
    pub hw: &'a [f32],
}

/// How far from the edge distances are kept, inside and outside.
pub const IN: f64 = 4.0;
pub const SPAN: f64 = 10.0;
const TRACK: u8 = 85;
const GRAVEL: u8 = 170;
const PAVED: u8 = 215;
/// Large roads: black, with painted lines.
const BLACK: u8 = 255;

/// Cuts the side roads into the land and marks where they are.
pub fn cut(t: &mut Terrain, m: &Main, sides: &[Side]) {
    if sides.is_empty() {
        return;
    }
    let size = t.n * t.nz;
    t.side = vec![[255, 0]; size];
    let land = t.h.clone();
    let mut best = vec![f32::MAX; size];
    let mut to = vec![0.0f32; size];
    // The larger ones first: the others join them at their height.
    let mut order: Vec<&Side> = sides.iter().collect();
    order.sort_by_key(|q| std::cmp::Reverse(q.rank));
    for q in order {
        // A point for each metre.
        let line: Vec<[f64; 2]> = q
            .line
            .windows(2)
            .flat_map(|w| (0..3).map(|k| [0, 1].map(|c| lerp(w[0][c], w[1][c], k as f64 / 3.0))))
            .chain(q.line.last().copied())
            .collect();
        let cell = |p: &[f64; 2]| {
            let i = clamp(round((p[0] - t.x0) / t.gs), 0.0, t.n as f64 - 1.0) as usize;
            let j = clamp(round((p[1] - t.z0) / t.gs), 0.0, t.nz as f64 - 1.0) as usize;
            j * t.n + i
        };
        // Level with the edge of the stage at first, then with the land, but never too steep.
        let mut y: Vec<f64> = line.iter().map(|p| land[cell(p)] as f64).collect();
        for _ in 0..2 {
            y = super::box_blur(&y, 7);
        }
        let mut free = 0;
        for (i, p) in line.iter().enumerate() {
            // The next metre of the stage around the crossing.
            let far = (i + 12).min(90);
            let near = (q.s.saturating_sub(far)..(q.s + far).min(m.x.len()))
                .min_by(|a, b| {
                    let d = |k: usize| hypot2(p[0] - m.x[k] as f64, p[1] - m.z[k] as f64);
                    d(*a).total_cmp(&d(*b))
                })
                .unwrap_or(q.s);
            let (a, b) = (p[0] - m.x[near] as f64, p[1] - m.z[near] as f64);
            let d = a * -m.tz[near] as f64 + b * m.tx[near] as f64;
            let w = m.hw[near] as f64;
            if hypot2(a, b) > w + 7.0 {
                break;
            }
            y[i] = m.y[near] as f64 - m.bank[near] as f64 * clamp(d, -w - 0.4, w + 0.4) - 0.0055 * w * w;
            free = i;
        }
        let meets: Vec<bool> = line.iter().enumerate().map(|(i, p)| i > free + 9 && best[cell(p)] < 2.5).collect();
        for i in free + 1..y.len() {
            if meets[i] {
                y[i] = clamp(to[cell(&line[i])] as f64, y[i - 1] - 0.3, y[i - 1] + 0.3);
                continue;
            }
            let steep = 0.02 + 0.11 * smooth(0.0, 14.0, (i - free) as f64);
            y[i] = clamp(y[i], y[i - 1] - steep, y[i - 1] + steep);
        }
        for i in (free + 1..y.len() - 1).rev() {
            if !meets[i] {
                y[i] = clamp(y[i], y[i + 1] - 0.16, y[i + 1] + 0.16);
            }
        }
        let end = y.len();
        for (i, p) in line.iter().enumerate() {
            // It goes over into the land where it ends.
            let own = land[cell(p)] as f64;
            if meets[i] {
                continue;
            }
            y[i] = lerp(y[i], own, smooth(35.0, 4.0, (end - i) as f64) * smooth(0.0, 20.0, i.saturating_sub(free) as f64));
        }

        let flat = q.hw + 1.9;
        let reach = flat + 14.0;
        let r = (reach / t.gs).ceil() as isize;
        let kind = if q.paved && q.rank == 5 { BLACK } else if q.paved { PAVED } else if q.rank == 1 { TRACK } else { GRAVEL };
        for (p, y) in line.iter().zip(&y) {
            let (ci, cj) = (round((p[0] - t.x0) / t.gs) as isize, round((p[1] - t.z0) / t.gs) as isize);
            for j in (cj - r).max(0)..=(cj + r).min(t.nz as isize - 1) {
                for i in (ci - r).max(0)..=(ci + r).min(t.n as isize - 1) {
                    let d = hypot2(t.x0 + i as f64 * t.gs - p[0], t.z0 + j as f64 * t.gs - p[1]);
                    if d > reach {
                        continue;
                    }
                    let k = j as usize * t.n + i as usize;
                    let edge = d - q.hw;
                    if edge < best[k] as f64 {
                        best[k] = edge as f32;
                        to[k] = *y as f32;
                        if edge < SPAN - IN {
                            t.side[k] = [(clamp01((edge + IN) / SPAN) * 255.0).round() as u8, kind];
                        }
                    }
                }
            }
        }
    }
    for k in 0..size {
        if best[k] == f32::MAX {
            continue;
        }
        let e = f64::max(0.0, best[k] as f64 - 1.9);
        let (y, h) = (to[k] as f64, t.h[k] as f64);
        let limit = |y: f64| clamp(h, y - 0.55 * e - 0.01 * e * e, y + 0.6 * e + 0.01 * e * e);
        // Nothing jumps where the reach ends.
        t.h[k] = lerp(limit(y), h, smooth(8.0, 14.0, e)) as f32;
    }
}

impl Stage {
    /// Distance to the edge of a side road, less than 0 on it, and what it is made of; None far from all of them.
    pub fn side(&self, x: f64, z: f64) -> Option<(f64, u8)> {
        let t = &self.terrain;
        if t.side.is_empty() {
            return None;
        }
        let (f, g) = ((x - t.x0) / t.gs, (z - t.z0) / t.gs);
        if !(f >= 0.0 && g >= 0.0 && f < (t.n - 1) as f64 && g < (t.nz - 1) as f64) {
            return None;
        }
        let (i, j) = (f as usize, g as usize);
        let (u, v, k) = (f - i as f64, g - j as f64, j * t.n + i);
        let c = [t.side[k], t.side[k + 1], t.side[k + t.n], t.side[k + t.n + 1]];
        if c.iter().all(|c| c[0] == 255) {
            return None;
        }
        let h = |i: usize| c[i][0] as f64;
        let d = (h(0) * (1.0 - u) + h(1) * u) * (1.0 - v) + (h(2) * (1.0 - u) + h(3) * u) * v;
        Some((d / 255.0 * SPAN - IN, c.iter().map(|c| c[1]).max().unwrap()))
    }
    /// What one drives on where a side road is.
    pub(super) fn side_surface(&self, x: f64, z: f64) -> Option<u8> {
        let (_, kind) = self.side(x, z).filter(|q| q.0 < 0.0)?;
        Some(match kind {
            _ if self.is_snow() => surf::SNOW,
            PAVED | BLACK => surf::ASPHALT,
            GRAVEL => surf::GRAVEL,
            _ => surf::LOOSE,
        })
    }
    /// Asphalt of another road that the stage crosses or turns off from: how much, and whether it is black.
    pub fn crossing(&self, x: f64, z: f64) -> (f64, bool) {
        if !self.joined {
            return (0.0, false);
        }
        self.side(x, z).filter(|q| q.1 >= PAVED).map_or((0.0, false), |q| (smooth(0.25, -0.25, q.0), q.1 == BLACK))
    }
    /// Whether this is on a side road or closer than `r` to one, and beside the stage.
    pub fn on_side(&self, x: f64, z: f64, r: f64) -> bool {
        self.side(x, z).is_some_and(|q| q.0 < r) && {
            let g = self.ground(x, z);
            g.s < 0.0 || g.d.abs() > self.hw[(g.s as usize).min(self.n - 1)] as f64 + 0.4
        }
    }
}
