//! The land beyond the edge of a stage as it really is: heights and what grows there, from `hills.road`.
//! Stages without that file have the plain hills of `land::hills`.
use super::tex::{mips, Img};
use crate::asset::Asset;
use crate::stage::{noise, Stage};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use std::f64::consts::TAU;
use std::ops::Range;

/// Kinds of land in the file; any other number is land of which the map says nothing.
const FOREST: u8 = 0;
const OPEN: u8 = 1;
const SCRUB: u8 = 2;
const SEA: u8 = 3;
const ROCK: u8 = 4;
const TOWN: u8 = 5;

/// How much higher than the ground the tops of a wood are.
const TOPS: f32 = 9.0;
/// Metres of wood in one picture of it.
pub const CANOPY: f32 = 160.0;

/// Heights in rings around a stage, wider and wider.
pub struct Hills {
    /// Points in a ring, and rings.
    n: usize,
    rows: usize,
    /// Where the last ring is.
    wide: f64,
    half: [f64; 2],
    h: Vec<f32>,
    kind: Vec<u8>,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub p: [f32; 3],
    pub n: [i8; 4],
    /// Wood, rock, grass, water.
    pub kind: [u8; 4],
    /// Sun that gets here past other hills, open sky, houses, snow.
    pub light: [u8; 4],
}
/// A piece that is drawn or not: all of its triangles, and a quarter of them.
pub struct Piece {
    pub fine: Range<u32>,
    pub rough: Range<u32>,
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Hills {
    pub fn read(a: &Asset, size: [f64; 2]) -> Result<Option<Hills>, String> {
        if !a.has(crate::asset::HILLS) {
            return Ok(None);
        }
        Hills::parse(&a.read(crate::asset::HILLS)?, size).map(Some).ok_or(format!("{} is broken", crate::asset::HILLS))
    }
    fn parse(b: &[u8], size: [f64; 2]) -> Option<Hills> {
        let word = |i: usize| b.get(i..i + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()));
        if b.get(..8)? != b"HILL1\0\0\0" {
            return None;
        }
        let (n, rows, wide) = (word(8)? as usize, word(12)? as usize, f32::from_bits(word(16)?) as f64);
        let all = n.checked_mul(rows)?;
        let good = n % PARTS == 0 && (PARTS..=4096).contains(&n) && (8..=1024).contains(&rows) && wide > size[0].max(size[1]) && wide < 200e3;
        if !good || b.len() != 20 + all * 3 {
            return None;
        }
        // Each height is a step from the one before, those of a ring's first point from the ring before.
        let (low, rest) = b[20..].split_at(all);
        let (high, kind) = rest.split_at(all);
        let mut h = vec![0.0; all];
        let mut first = 0i16;
        for y in 0..rows {
            let mut v = first;
            for i in 0..n {
                let k = y * n + i;
                v = v.wrapping_add(i16::from_le_bytes([low[k], high[k]]));
                h[k] = v as f32 / 4.0;
                if i == 0 {
                    first = v;
                }
            }
        }
        Some(Hills { n, rows, wide, half: size.map(|v| v / 2.0 - 6.0), h, kind: kind.into() })
    }
    fn edge(&self, c: f64, s: f64) -> f64 {
        f64::min(self.half[0] / c.abs().max(1e-9), self.half[1] / s.abs().max(1e-9))
    }
    /// The place of a point, and how far it is from the edge.
    fn place(&self, i: usize, y: usize) -> ([f64; 2], f64) {
        let a = i as f64 / self.n as f64 * TAU;
        let (c, s) = (a.cos(), a.sin());
        let e = self.edge(c, s);
        let g = e * (self.wide / e).powf(y as f64 / (self.rows - 1) as f64);
        ([c * g, s * g], g - e)
    }
    /// Height between the points, from the heights `h`; nothing inside of the edge.
    fn at(&self, h: &[f32], x: f64, z: f64) -> Option<f32> {
        let g = (x * x + z * z).sqrt();
        let e = self.edge(x / g, z / g);
        if g < e {
            return None;
        }
        let v = ((g / e).ln() / (self.wide / e).ln() * (self.rows - 1) as f64).min(self.rows as f64 - 1.001);
        let u = z.atan2(x).rem_euclid(TAU) / TAU * self.n as f64;
        let (i, y) = (u as usize % self.n, v as usize);
        let (a, b) = (u.fract() as f32, v.fract() as f32);
        let q = |i: usize, y: usize| h[y * self.n + i % self.n];
        Some((q(i, y) * (1.0 - a) + q(i + 1, y) * a) * (1.0 - b) + (q(i, y + 1) * (1.0 - a) + q(i + 1, y + 1) * a) * b)
    }
}

/// Pieces around, and outwards.
const PARTS: usize = 32;
const BANDS: usize = 4;

pub struct Land {
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
    pub pieces: Vec<Piece>,
    /// Trees whose tops stand out of the woods, where they can be seen from the road: x, y, z, scale, yaw.
    pub trees: Vec<[f32; 5]>,
}
/// All of it, ready to be drawn. `base`: height above the sea of what is 0.
pub fn land(k: &Hills, s: &Stage, sun: Vec3) -> Land {
    let (n, rows) = (k.n, k.rows);
    let all = n * rows;
    let places: Vec<([f64; 2], f64)> = (0..all).map(|q| k.place(q % n, q / n)).collect();
    // The stage has more exact heights than the file: the first hills go over from one to the other.
    let mut h = k.h.clone();
    for i in 0..n {
        let [x, z] = places[i].0;
        let d = s.natural(x, z) as f32 - h[i];
        for y in 0..rows {
            let q = y * n + i;
            let t = (places[q].1 / 500.0).min(1.0) as f32;
            h[q] += d * (1.0 - t * t * (3.0 - 2.0 * t));
        }
    }
    let point = |h: &[f32], q: usize| Vec3::new(places[q].0[0] as f32, h[q], places[q].0[1] as f32);
    let slope = |h: &[f32]| -> Vec<Vec3> {
        (0..all)
            .map(|q| {
                let (i, y) = (q % n, q / n);
                let a = point(h, y * n + (i + 1) % n) - point(h, y * n + (i + n - 1) % n);
                let b = point(h, (y + 1).min(rows - 1) * n + i) - point(h, y.saturating_sub(1) * n + i);
                let c = a.cross(b);
                (if c.y < 0.0 { -c } else { c }).normalize_or(Vec3::Y)
            })
            .collect()
    };
    let steep = slope(&h);
    let dry = s.dry();
    // What is there: wood, rock, grass, water, houses, snow.
    let mix: Vec<[f32; 6]> = (0..all)
        .map(|q| {
            let ([x, z], _) = places[q];
            let up = h[q] + s.base as f32;
            let patch = noise::fractal(x * 0.0011 + 7.0, z * 0.0011, 4) as f32;
            let step = |a: f32, b: f32, v: f32| {
                let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            let bare = step(0.80, 0.62, steep[q].y + patch * 0.08);
            let mut m = match k.kind[q] {
                FOREST => [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                OPEN => [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                SCRUB if dry => [0.0, 0.0, 0.35, 0.0, 0.0, 0.0],
                SCRUB => [0.25, 0.1, 0.35, 0.0, 0.0, 0.0],
                SEA => return [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ROCK => [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
                TOWN => [if dry { 0.0 } else { 0.25 }, 0.0, 0.3, 0.0, 1.0, 0.0],
                // Bare earth, with bushes here and there.
                _ if dry => [0.0, 0.0, 0.15 + 0.3 * patch.max(0.0), 0.0, 0.0, 0.0],
                _ => {
                    // Woods up to the tree line, then meadows, then rock.
                    let line = step(2050.0, 1750.0, up + patch * 300.0);
                    let wood = line * step(-0.35, 0.05, patch);
                    let high = step(2150.0, 2500.0, up + patch * 250.0);
                    [wood, high, (1.0 - wood) * (1.0 - high) * 0.8, 0.0, 0.0, 0.0]
                }
            };
            let rock = bare * match k.kind[q] {
                FOREST => 0.75,
                OPEN => 0.45,
                _ => 1.0,
            };
            m[0] *= 1.0 - rock;
            m[2] *= 1.0 - rock;
            m[1] = m[1].max(rock);
            m[5] = step(2350.0, 2750.0, up + patch * 200.0) * step(0.62, 0.82, steep[q].y);
            m
        })
        .collect();
    // Borders of a kind are softer than the points are apart.
    let soft = |q: usize| -> [f32; 6] {
        let (i, y) = (q % n, q / n);
        let mut to = [0.0; 6];
        for (a, b, w) in [(0, 0, 0.4), (1, 0, 0.15), (n - 1, 0, 0.15), (0, 1, 0.15), (0, -1, 0.15)] {
            let y = (y as isize + b).clamp(0, rows as isize - 1) as usize;
            let m = &mix[y * n + (i + a) % n];
            (0..6).for_each(|c| to[c] += m[c] * w);
        }
        to
    };
    let mix: Vec<[f32; 6]> = (0..all).map(soft).collect();
    let mut ground = h.clone();
    for q in 0..all {
        // Just under the edge of the stage; farther out the earth is round.
        let ([x, z], out) = places[q];
        let bump = 0.6 + 0.6 * noise::gradient(x * 0.031, z * 0.031) as f32;
        let lift = mix[q][0] * TOPS * bump * (out as f32 / 60.0).min(1.0);
        let round = ((x * x + z * z) / 1.47e7) as f32;
        ground[q] -= round;
        h[q] += if q < n { -2.0 } else { lift } - round;
    }
    let steep = slope(&h);
    let (near, frozen) = (s.data(), s.is_snow());
    // How much sun and sky each point gets past the others.
    let sun_flat = Vec2::new(sun.x, sun.z).normalize_or(Vec2::X);
    let climb = sun.y / Vec2::new(sun.x, sun.z).length().max(1e-3);
    let seen = |q: usize, d: Vec2| -> f32 {
        // The steepest way up from here in this direction.
        let p = point(&h, q);
        let (mut g, mut most) = (60.0f32, -1.0f32);
        while g < 9000.0 {
            let (x, z) = ((p.x + d.x * g) as f64, (p.z + d.y * g) as f64);
            if x.hypot(z) > k.wide * 0.99 {
                break;
            }
            let y = k.at(&h, x, z).unwrap_or_else(|| near.natural(x, z, frozen) as f32);
            most = most.max((y - p.y - 6.0) / g);
            g *= 1.22;
        }
        most
    };
    let light = |q: usize| -> [u8; 2] {
        let k = (climb - seen(q, sun_flat)) / 0.06 + 0.5;
        let open: f32 = (0..6)
            .map(|a| Vec2::from_angle(a as f32 / 6.0 * std::f32::consts::TAU + 0.3))
            .map(|d| 1.0 - seen(q, d).max(0.0).atan().sin())
            .sum::<f32>()
            / 6.0;
        [(k.clamp(0.0, 1.0) * 255.0) as u8, (open.clamp(0.0, 1.0) * 255.0) as u8]
    };
    // What grows by a road through a desert is no wood.
    let trees = if dry { vec![] } else { plant(k, s, &h, &ground, &mix) };
    let threads = std::thread::available_parallelism().map_or(4, |v| v.get()).min(16);
    let mut lit = vec![[0u8; 2]; all];
    std::thread::scope(|sc| {
        let size = all.div_ceil(threads);
        for (j, part) in lit.chunks_mut(size).enumerate() {
            let light = &light;
            sc.spawn(move || part.iter_mut().enumerate().for_each(|(i, v)| *v = light(j * size + i)));
        }
    });
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    let v: Vec<Vertex> = (0..all)
        .map(|q| Vertex {
            p: point(&h, q).into(),
            n: [steep[q].x, steep[q].y, steep[q].z, 0.0].map(|v| (v * 127.0) as i8),
            kind: std::array::from_fn(|c| byte(mix[q][c])),
            light: [lit[q][0], lit[q][1], byte(mix[q][4]), byte(mix[q][5])],
        })
        .collect();
    let (mut ix, mut pieces) = (vec![], vec![]);
    let deep = (rows - 1) / BANDS / 2 * 2;
    for b in 0..BANDS {
        let (from, to) = (b * deep, if b + 1 == BANDS { rows - 1 } else { (b + 1) * deep });
        for a in 0..PARTS {
            let each = n / PARTS;
            let mut fill = |step: usize| {
                let start = ix.len() as u32;
                for y in (from..to).step_by(step) {
                    let y2 = (y + step).min(to);
                    for i in (a * each..(a + 1) * each).step_by(step) {
                        let j = (i + step).min((a + 1) * each) % n;
                        let [p, q, r, t] = [y * n + i, y * n + j, y2 * n + i, y2 * n + j].map(|v| v as u32);
                        ix.extend([p, q, r, q, t, r]);
                    }
                }
                start..ix.len() as u32
            };
            let (fine, rough) = (fill(1), fill(2));
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for y in from..=to {
                for i in a * each..=(a + 1) * each {
                    let p = Vec3::from(v[y * n + i % n].p);
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
            }
            pieces.push(Piece { fine, rough, lo, hi });
        }
    }
    Land { v, i: ix, pieces, trees }
}

/// How far from the edge trees are planted.
const PLANTED: f64 = 6000.0;
/// Which points of the land can be seen from the road.
fn seen(k: &Hills, s: &Stage, h: &[f32]) -> Vec<bool> {
    const AROUND: usize = 1200;
    let (near, frozen) = (s.data(), s.is_snow());
    let from: Vec<Vec3> = (0..s.n).step_by(120).map(|i| Vec3::new(s.x[i], s.y[i] + 4.0, s.z[i])).collect();
    let threads = std::thread::available_parallelism().map_or(4, |v| v.get()).min(16);
    let look = |eye: &Vec3, to: &mut [bool]| {
        for a in 0..AROUND {
            let d = Vec2::from_angle(a as f32 / AROUND as f32 * std::f32::consts::TAU);
            let (mut g, mut most) = (25.0f32, -9.0f32);
            loop {
                let (x, z) = ((eye.x + d.x * g) as f64, (eye.z + d.y * g) as f64);
                let e = k.edge(x / x.hypot(z), z / x.hypot(z));
                if x.hypot(z) > e + PLANTED {
                    break;
                }
                let out = k.at(h, x, z);
                let up = (out.unwrap_or_else(|| near.natural(x, z, frozen) as f32) - eye.y) / g;
                // The tops of trees show a little earlier than the ground.
                if out.is_some() && up + 8.0 / g > most {
                    let y = ((x.hypot(z) / e).ln() / (k.wide / e).ln() * (k.rows - 1) as f64).round() as usize;
                    let i = (z.atan2(x).rem_euclid(TAU) / TAU * k.n as f64).round() as usize % k.n;
                    to[y * k.n + i] = true;
                }
                most = most.max(up);
                g += (g * 0.012).max(12.0);
            }
        }
    };
    let mut all = vec![false; h.len()];
    let parts: Vec<Vec<bool>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = from
            .chunks(from.len().div_ceil(threads))
            .map(|c| {
                let look = &look;
                sc.spawn(move || {
                    let mut to = vec![false; k.h.len()];
                    c.iter().for_each(|e| look(e, &mut to));
                    to
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    parts.iter().for_each(|p| all.iter_mut().zip(p).for_each(|(a, b)| *a |= *b));
    all
}
fn plant(k: &Hills, s: &Stage, h: &[f32], ground: &[f32], mix: &[[f32; 6]]) -> Vec<[f32; 5]> {
    let see = seen(k, s, h);
    let mut seed = 0x2545f491u32;
    let mut r = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1 << 24) as f32
    };
    let mut to = vec![];
    for y in 0..k.rows - 1 {
        for i in 0..k.n {
            let q = [y * k.n + i, y * k.n + (i + 1) % k.n, (y + 1) * k.n + i, (y + 1) * k.n + (i + 1) % k.n];
            let (a, out) = k.place(i, y);
            if out > PLANTED || !q.iter().any(|q| see[*q]) {
                continue;
            }
            let [b, c, d] = [(i + 1, y), (i, y + 1), (i + 1, y + 1)].map(|(i, y)| k.place(i, y).0);
            let corners = [a, b, c, d];
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() as f32;
            // Fewer of them where they are small.
            let far = (out / PLANTED) as f32;
            let mut n = area / (75.0 + 500.0 * far) + r();
            while n >= 1.0 {
                n -= 1.0;
                let (u, v) = (r(), r());
                let w = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
                let of = |f: &dyn Fn(usize) -> f32| (0..4).map(|c| w[c] * f(q[c])).sum::<f32>();
                let wood = of(&|q| mix[q][0]);
                // Whole woods, some trees in the scrub, none in meadows.
                if r() > if wood > 0.5 { 1.0 } else { wood * 0.5 } || of(&|q| mix[q][3]) > 0.1 {
                    continue;
                }
                let at = |c: usize| (0..4).map(|j| w[j] as f64 * corners[j][c]).sum::<f64>() as f32;
                to.push([at(0), of(&|q| ground[q]) - 0.3, at(1), (0.8 + 0.45 * r()) * (1.0 + 0.2 * far), r() * std::f32::consts::TAU]);
            }
        }
    }
    to
}

/// A wood seen from above: slope of the crowns to the east and south, light between them, and a number for each tree.
pub fn canopy() -> Vec<Img> {
    const N: usize = 512;
    const TREES: usize = 30;
    let hash = |a: usize, b: usize, c: usize| {
        let v = (a as f32 * 127.1 + b as f32 * 311.7 + c as f32 * 74.7).sin() * 43758.547;
        v - v.floor()
    };
    let (cell, dot) = (CANOPY / TREES as f32, CANOPY / N as f32);
    let (mut high, mut tint) = (vec![0.0f32; N * N], vec![0.5f32; N * N]);
    for a in 0..TREES {
        for b in 0..TREES {
            let r = cell * (0.48 + 0.34 * hash(a, b, 2));
            let (x, z) = ((a as f32 + 0.15 + 0.7 * hash(a, b, 0)) * cell, (b as f32 + 0.15 + 0.7 * hash(a, b, 1)) * cell);
            let top = 0.55 + 0.45 * hash(a, b, 3);
            let reach = (r / dot).ceil() as isize;
            let (ci, cj) = ((x / dot) as isize, (z / dot) as isize);
            for j in -reach..=reach {
                for i in -reach..=reach {
                    let (u, v) = ((ci + i) as f32 * dot - x, (cj + j) as f32 * dot - z);
                    // Branches make the crown ragged.
                    let w = v.atan2(u);
                    let ragged = 1.0 + 0.14 * (w * 5.0 + hash(a, b, 4) * 6.0).sin() + 0.09 * (w * 11.0 + hash(a, b, 5) * 6.0).sin();
                    let d = (u * u + v * v).sqrt() / (r * ragged);
                    if d < 1.0 {
                        let q = (cj + j).rem_euclid(N as isize) as usize * N + (ci + i).rem_euclid(N as isize) as usize;
                        let y = top * (1.0 - d.powf(1.5)) + 0.05 * (hash(i as usize & 63, j as usize & 63, a) - 0.5);
                        if y > high[q] {
                            (high[q], tint[q]) = (y, hash(a, b, 6));
                        }
                    }
                }
            }
        }
    }
    let at = |i: usize, j: usize| high[(j % N) * N + i % N];
    let mut data = vec![0u8; N * N * 4];
    for j in 0..N {
        for i in 0..N {
            let q = j * N + i;
            let g = [at(i + N - 1, j) - at(i + 1, j), at(i, j + N - 1) - at(i, j + 1)].map(|d| d * TOPS * 0.45 / (2.0 * dot));
            let l = (1.0 + g[0] * g[0] + g[1] * g[1]).sqrt();
            let v = [g[0] / l * 0.5 + 0.5, g[1] / l * 0.5 + 0.5, (high[q] * 1.25).sqrt().min(1.0), tint[q]];
            (0..4).for_each(|c| data[q * 4 + c] = (v[c].clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    mips(Img { w: N as u32, h: N as u32, data }, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The file of a road is read as a whole, and one that is cut or has odd numbers is refused.
    #[test]
    fn file() {
        let a = Asset::folder(std::path::Path::new("assets/roads/braus"));
        let b = a.read(crate::asset::HILLS).unwrap();
        let size = crate::rally::PLACES["braus"].road.data().size;
        let k = Hills::parse(&b, size).unwrap();
        // The highest of the Alps around is three kilometres high, the sea is at 0; the road begins at 519 m.
        let (lo, hi) = k.h.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
        assert!((-530.0..=-500.0).contains(&lo) && (1500.0..3500.0).contains(&hi), "{lo} {hi}");
        // At a point it has the height of that point.
        let ([x, z], _) = k.place(100, 50);
        assert!((k.at(&k.h, x * 1.000001, z * 1.000001).unwrap() - k.h[50 * k.n + 100]).abs() < 1.0);
        assert!(k.at(&k.h, 10.0, 10.0).is_none());
        for cut in [0, 7, 19, 20, b.len() - 1] {
            assert!(Hills::parse(&b[..cut], size).is_none());
        }
        // Around every road that has one it goes on where the land of the stage ends.
        for (id, p) in crate::rally::PLACES.iter() {
            if let Some(k) = p.road.beyond().unwrap() {
                let off: f64 = (0..k.n).map(|i| (k.h[i] as f64 - p.road.data().natural(k.place(i, 0).0[0], k.place(i, 0).0[1], false)).abs()).sum::<f64>() / k.n as f64;
                assert!(off < 12.0, "{id}: {off} m");
            }
        }
        for (at, v) in [(0, b'X'), (8, 1), (11, 255), (15, 255), (19, 0)] {
            let mut c = b.clone();
            c[at] = v;
            assert!(Hills::parse(&c, size).is_none(), "{at}");
        }
    }
}
