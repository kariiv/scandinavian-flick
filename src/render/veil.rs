//! What stands behind hills is not drawn. For every picture this looks from the eye over the land in
//! many directions, and keeps how high the ground reaches up to each distance.
use crate::stage::Stage;
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// Size of the squares of the height map, metres.
const CELL: f32 = 8.0;
/// Distances looked at: the first, how much farther each next one is, how many.
const FIRST: f32 = 10.0;
const NEXT: f32 = 1.07;
const RINGS: usize = 88;
/// Angle between directions.
const STEP: f32 = 0.005;

#[derive(Default)]
pub struct Veil {
    n: [usize; 2],
    corner: Vec2,
    /// The lowest ground in each square and those around it: far away the land is drawn with fewer points,
    /// and must never hide more here than it does in the picture.
    low: Vec<f32>,
    eye: Vec3,
    /// The first direction, and how many.
    from: f32,
    dirs: usize,
    /// For each direction and distance the steepest way up to any ground so far.
    rise: Vec<f32>,
}

impl Veil {
    pub fn new(s: &Stage) -> Veil {
        let t = &s.terrain;
        let k = (CELL as f64 / t.gs).round().max(1.0) as usize;
        let n = [t.n / k, t.nz / k];
        let mut low = vec![f32::MAX; n[0] * n[1]];
        for z in 0..n[1] * k {
            for x in 0..n[0] * k {
                let q = z * t.n + x;
                let to = &mut low[z / k * n[0] + x / k];
                *to = to.min(t.h[q]).min(t.hr.get(q).copied().unwrap_or(f32::MAX));
            }
        }
        // Along and then across.
        for [wide, high, a, b] in [[n[0], n[1], 1, n[0]], [n[1], n[0], n[0], 1]] {
            let was = low.clone();
            for v in 0..high {
                for u in 0..wide {
                    let at = |u: usize| was[u * a + v * b];
                    low[u * a + v * b] = at(u).min(at(u.saturating_sub(1))).min(at((u + 1).min(wide - 1)));
                }
            }
        }
        Veil { n, corner: Vec2::new(t.x0 as f32, t.z0 as f32), low, ..Veil::default() }
    }

    /// Looks around from `eye` along `dir`, `wide` to both sides (an angle).
    pub fn look(&mut self, s: &Stage, eye: Vec3, dir: Vec3, wide: f32) {
        self.eye = eye;
        // Looking steeply up or down, everything around may be in the picture.
        let wide = if dir.y.abs() > 0.4 { PI } else { (wide + 0.05).min(PI) };
        self.dirs = (2.0 * wide / STEP).ceil() as usize;
        self.from = dir.z.atan2(dir.x) - wide;
        self.rise.clear();
        self.rise.resize(self.dirs * RINGS, f32::MIN);
        let cell = (CELL as f64 / s.terrain.gs).round().max(1.0) as f32 * s.terrain.gs as f32;
        let start = (Vec2::new(eye.x, eye.z) - self.corner) / cell;
        for (d, out) in self.rise.chunks_exact_mut(RINGS).enumerate() {
            let way = Vec2::from_angle(self.from + (d as f32 + 0.5) * STEP);
            let (mut r, mut top) = (FIRST, f32::MIN);
            for o in out {
                let p = start + way * (r / cell);
                if p.x >= 0.0 && p.y >= 0.0 {
                    let (x, z) = (p.x as usize, p.y as usize);
                    if x < self.n[0] && z < self.n[1] {
                        top = top.max((self.low[z * self.n[0] + x] - eye.y) / r);
                    }
                }
                *o = top;
                r *= NEXT;
            }
        }
    }

    /// Whether hills hide all of a box.
    pub fn hides(&self, lo: Vec3, hi: Vec3) -> bool {
        let e = Vec2::new(self.eye.x, self.eye.z);
        let (a, b) = (Vec2::new(lo.x, lo.z) - e, Vec2::new(hi.x, hi.z) - e);
        let near = Vec2::ZERO.clamp(a, b).length();
        if self.rise.is_empty() || near < FIRST * 2.0 {
            return false;
        }
        let up = hi.y + 0.5 - self.eye.y;
        let rise = up / if up > 0.0 { near } else { a.abs().max(b.abs()).length() } + 0.002;
        let ring = (((near - CELL * 0.5) / FIRST).ln() / NEXT.ln()) as usize;
        let mid = ((a + b) / 2.0).to_angle();
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for c in [a, b, Vec2::new(a.x, b.y), Vec2::new(b.x, a.y)] {
            let d = (c.to_angle() - mid + PI).rem_euclid(TAU) - PI;
            (l, r) = (l.min(d), r.max(d));
        }
        // Directions beside the picture do not count.
        let m = (mid - self.from).rem_euclid(TAU);
        let covers = |m: f32| {
            let first = ((m + l) / STEP).floor().max(0.0) as usize;
            let last = ((m + r) / STEP).floor().min(self.dirs as f32 - 1.0);
            last < first as f32 || (first..=last as usize).all(|d| self.rise[d * RINGS + ring.min(RINGS - 1)] > rise)
        };
        covers(m) && covers(m - TAU)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Course;

    /// What it hides cannot be seen: no straight line from the eye to the top of a hidden box stays above the ground.
    #[test]
    fn hides_only_the_hidden() {
        for id in ["turini", "ouninpohja"] {
            let s = Stage::build(Course::named(id).unwrap(), false, true);
            let mut v = Veil::new(&s);
            let (mut hidden, mut all) = (0, 0);
            for k in (s.start_s..s.finish_s).step_by(701) {
                let eye = Vec3::new(s.x[k], s.y[k] + 2.2, s.z[k]);
                v.look(&s, eye, Vec3::new(s.tx[k], 0.0, s.tz[k]), 0.8);
                for t in s.trees.data.iter().step_by(97) {
                    let p = Vec3::new(t[0], t[1], t[2]);
                    let to = Vec2::new(p.x - eye.x, p.z - eye.z);
                    if to.length() > 3000.0 || to.normalize().dot(Vec2::new(s.tx[k], s.tz[k])) < 0.75 {
                        continue;
                    }
                    all += 1;
                    let (lo, hi) = (p - Vec3::new(4.0, 1.0, 4.0), p + Vec3::new(4.0, 20.0, 4.0));
                    if !v.hides(lo, hi) {
                        continue;
                    }
                    hidden += 1;
                    let top = Vec3::new(p.x, hi.y, p.z);
                    let steps = (to.length() / 2.0) as usize;
                    let covered = (1..steps).any(|i| {
                        let q = eye.lerp(top, i as f32 / steps as f32);
                        s.terr(q.x as f64, q.z as f64) as f32 > q.y
                    });
                    assert!(covered, "{id} at {k}: tree at {p} is seen");
                }
            }
            println!("{id}: {hidden} of {all} hidden");
            assert!(hidden * 4 > all, "{id}: only {hidden} of {all}");
        }
    }
}
