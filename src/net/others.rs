//! The other players' cars as they are seen here, a moment late but smooth.
use super::wire::{Pedals, Pose};
use crate::render::body::Ghost;
use std::collections::{BTreeMap, VecDeque};

/// Seconds between two poses.
pub const EVERY: f64 = 1.0 / 30.0;

#[derive(Default)]
struct Track {
    list: VecDeque<Pose>,
    /// How much later than its own clock each of the last poses came.
    late: VecDeque<f64>,
    /// How late it is shown.
    shown: Option<f64>,
    heard: f64,
    spin: f64,
    was: Option<[f64; 3]>,
    hands: Pedals,
}
#[derive(Default)]
pub struct Others {
    cars: BTreeMap<u32, Track>,
}

fn gap(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
impl Others {
    pub fn add(&mut self, id: u32, p: Pose, now: f64) {
        let c = self.cars.entry(id).or_default();
        if let Some(l) = c.list.back() {
            if p.t <= l.t && l.t - p.t < 2.0 {
                return;
            }
            // Another drive.
            if p.t < l.t || p.t - l.t > 3.0 {
                *c = Track::default();
            }
        }
        c.list.push_back(p);
        c.late.push_back(now - p.t as f64);
        c.heard = now;
        if c.list.len() > 60 {
            c.list.pop_front();
        }
        if c.late.len() > 60 {
            c.late.pop_front();
        }
    }
    /// What its driver did where it was drawn last.
    pub fn hands(&self, id: u32) -> Pedals {
        self.cars.get(&id).map_or(Pedals::default(), |c| c.hands)
    }
    pub fn clear(&mut self) {
        self.cars.clear();
    }
    /// Where the car is to be drawn now; `dt` since it was asked last.
    pub fn at(&mut self, id: u32, now: f64, dt: f64, radius: f64) -> Option<Ghost> {
        let c = self.cars.get_mut(&id)?;
        if now - c.heard > 1.5 || c.list.len() < 2 {
            return None;
        }
        // So late that nearly every pose has come in time.
        let want = c.late.iter().copied().fold(f64::MIN, f64::max) + EVERY * 1.2;
        let late = match c.shown {
            // It drifts there; a jump would be seen.
            Some(s) if (s - want).abs() < 0.5 => s + (want - s).clamp(-0.05 * dt, 0.25 * dt),
            _ => want,
        };
        c.shown = Some(late);
        let t = now - late;
        let i = c.list.iter().rposition(|p| p.t as f64 <= t).unwrap_or(0).min(c.list.len() - 2);
        let p = |k: usize| c.list[k.min(c.list.len() - 1)];
        let v = |k: usize| p(k).pos.map(|x| x as f64);
        let (x, y) = (p(i), p(i + 1));
        let (b, d) = (v(i), v(i + 1));
        let long = (y.t - x.t) as f64;
        // Put back on the road: no line between the two places.
        let far = gap(&b, &d) > 8.0f64.max(long * 90.0);
        let r = if far { (t >= y.t as f64) as u8 as f64 } else { ((t - x.t as f64) / long).clamp(0.0, 1.0 + 0.12 / long) };
        // Speeds at both ends, from the poses around them.
        let speed = |k: usize| -> [f64; 3] {
            let (j, l) = (k.saturating_sub(1), (k + 1).min(c.list.len() - 1));
            let (a, b, t) = (v(j), v(l), (p(l).t - p(j).t) as f64);
            if gap(&a, &b) > 8.0f64.max(t * 90.0) { [0.0; 3] } else { std::array::from_fn(|q| (b[q] - a[q]) / t) }
        };
        let (m, n) = (speed(i), speed(i + 1));
        let pos: [f64; 3] = std::array::from_fn(|k| {
            if far {
                return if r > 0.0 { d[k] } else { b[k] };
            }
            if r > 1.0 {
                return d[k] + n[k] * (r - 1.0) * long;
            }
            let (r2, r3) = (r * r, r * r * r);
            (2.0 * r3 - 3.0 * r2 + 1.0) * b[k] + (r3 - 2.0 * r2 + r) * long * m[k] + (3.0 * r2 - 2.0 * r3) * d[k] + (r3 - r2) * long * n[k]
        });
        let r = r.min(1.0);
        let side = if x.quat.iter().zip(&y.quat).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        let q: [f64; 4] = std::array::from_fn(|k| x.quat[k] as f64 * (1.0 - r) + (y.quat[k] * side) as f64 * r);
        let len = q.iter().map(|q| q * q).sum::<f64>().sqrt().max(1e-9);
        let way = c.was.map_or(0.0, |w| gap(&w, &pos));
        if way < 8.0 {
            c.spin = (c.spin + way / radius) % std::f64::consts::TAU;
        }
        c.was = Some(pos);
        let near = if r < 0.5 { &x.hands } else { &y.hands };
        c.hands = Pedals { rpm: x.hands.rpm * (1.0 - r as f32) + y.hands.rpm * r as f32, ..*near };
        Some(Ghost {
            id: id + 1,
            pos,
            quat: q.map(|q| q / len),
            steer: x.steer as f64 * (1.0 - r) + y.steer as f64 * r,
            spin: c.spin,
            strength: 1.0,
            tint: crate::render::body::PALE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Poses come late, unevenly and not all of them; the car still moves evenly.
    #[test]
    fn smooth() {
        let (mut o, mut mail) = (Others::default(), vec![]);
        let bad = |i: usize, n: usize| (i * 7919 + 13) % n;
        for i in 0..300 {
            let t = i as f64 * EVERY;
            let p = Pose { t: t as f32, pos: [(30.0 * t) as f32, 0.0, (5.0 * (t * 0.8).sin()) as f32], quat: [0.0, 0.0, 0.0, 1.0], steer: 0.0, hands: Default::default() };
            if bad(i, 20) != 0 {
                mail.push((100.0 + t + 0.08 + bad(i, 40) as f64 * 1e-3, p));
            }
        }
        mail.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut k, mut was, mut late) = (0, None::<f64>, 0.0);
        for f in 0..540 {
            let now = 100.0 + f as f64 / 60.0;
            while k < mail.len() && mail[k].0 <= now {
                o.add(5, mail[k].1, mail[k].0);
                k += 1;
            }
            let Some(g) = o.at(5, now, 1.0 / 60.0, 0.3) else { continue };
            let t = g.pos[0] / 30.0;
            assert!((g.pos[2] - 5.0 * (t * 0.8).sin()).abs() < 0.02);
            if let Some(w) = was.filter(|_| f > 60) {
                let v = (g.pos[0] - w) * 60.0;
                assert!((21.0..32.0).contains(&v), "{f}: {v}");
            }
            late = now - 100.0 - t;
            was = Some(g.pos[0]);
        }
        assert!(late > 0.1 && late < 0.25, "{late}");
        assert!(o.at(5, 120.0, 0.0, 0.3).is_none() && o.at(6, 100.0, 0.0, 0.3).is_none());
    }
    #[test]
    fn jumps() {
        let mut o = Others::default();
        for i in 0..40 {
            let x = if i < 20 { i as f32 } else { 500.0 + i as f32 };
            o.add(1, Pose { t: i as f32 / 30.0, pos: [x, 0.0, 0.0], quat: [0.0, 0.0, 0.0, 1.0], steer: 0.0, hands: Default::default() }, i as f64 / 30.0);
            if let Some(g) = o.at(1, i as f64 / 30.0, 1.0 / 30.0, 0.3) {
                assert!(g.pos[0] < 21.5 || g.pos[0] > 518.0, "{}", g.pos[0]);
            }
        }
    }
}
