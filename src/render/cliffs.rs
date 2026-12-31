//! Rock on the steep banks beside the road: a skin over the ground whose bumps come from the height
//! of the same picture that the ground has there. It goes under the ground where the rock ends.
use super::tex::Img;
use crate::jsmath::*;
use crate::stage::{noise::gradient, Stage};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Vec3};
use std::ops::Range;

/// Metres of rock in the picture.
pub const WIDE: f64 = 7.5;
/// Cells of the ground in a piece, and points along a side of a cell.
const CELLS: usize = 12;
const FINE: usize = 8;
const SIDE: usize = CELLS * FINE + 1;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub p: [f32; 3],
    pub n: [i8; 4],
    /// Which way the bank looks, how much of it is rock, and how free it lies.
    pub side: [i8; 4],
}
pub struct Piece {
    pub lo: Vec3,
    pub hi: Vec3,
    /// Its triangles: all, a quarter and a sixteenth of them.
    pub levels: [Range<u32>; 3],
    pub base: i32,
}
#[derive(Default)]
pub struct Cliffs {
    pub v: Vec<Vertex>,
    pub i: Vec<u16>,
    pub pieces: Vec<Piece>,
}

/// Heights in the blue of the picture, small enough for the triangles.
struct Relief {
    n: usize,
    h: Vec<f32>,
}
impl Relief {
    fn new(p: &Img) -> Relief {
        const N: usize = 128;
        let k = p.w as usize / N;
        let at = |x: usize, y: usize| {
            let sum: u32 = (0..k * k).map(|i| p.data[((y * k + i / k) * p.w as usize + x * k + i % k) * 4 + 2] as u32).sum();
            sum as f32 / (k * k) as f32 / 255.0
        };
        Relief { n: N, h: (0..N * N).map(|i| at(i % N, i / N)).collect() }
    }
    fn at(&self, u: f64, v: f64) -> f64 {
        let n = self.n as f64;
        let (x, y) = (u.rem_euclid(1.0) * n - 0.5, v.rem_euclid(1.0) * n - 0.5);
        let (a, b) = (x.floor(), y.floor());
        let (f, g) = (x - a, y - b);
        let q = |i: f64, j: f64| self.h[(j as i64).rem_euclid(self.n as i64) as usize * self.n + (i as i64).rem_euclid(self.n as i64) as usize] as f64;
        lerp(lerp(q(a, b), q(a + 1.0, b), f), lerp(q(a, b + 1.0), q(a + 1.0, b + 1.0), f), g)
    }
    /// Seen from the front and from the side, as in `rockAt` of the shader.
    fn on(&self, p: DVec3, side: DVec2, wide: f64) -> f64 {
        let (a, b) = (side.x.abs().powi(6), side.y.abs().powi(6));
        let v = -p.y / wide;
        let mut h = 0.0;
        if a > 0.01 * b {
            h += a / (a + b) * self.at(-p.z * side.x.signum() / wide, v);
        }
        if b > 0.01 * a {
            h += b / (a + b) * self.at(p.x * side.y.signum() / wide, v);
        }
        h
    }
}

impl Cliffs {
    pub fn new(s: &Stage, picture: &Img) -> Cliffs {
        let relief = Relief::new(picture);
        let t = &s.terrain;
        let (nx, nz) = (t.n.div_ceil(CELLS), t.nz.div_ceil(CELLS));
        // Only near the road, and only where some of it is steep.
        let close = |x: usize, z: usize| {
            (z * CELLS..((z + 1) * CELLS + 1).min(t.nz)).step_by(2).any(|b| {
                (x * CELLS..((x + 1) * CELLS + 1).min(t.n)).step_by(2).any(|a| t.near[b * t.n + a] >= 0 && t.dist[b * t.n + a] < 44.0)
            })
        };
        let list: Vec<(usize, usize)> = (0..nx * nz).map(|i| (i % nx, i / nx)).filter(|(x, z)| close(*x, *z)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |v| v.get());
        let mut made: Vec<(usize, Vec<Vertex>, [Vec<u16>; 3])> = std::thread::scope(|sc| {
            let work = || {
                let mut out = vec![];
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((x, z)) = list.get(k) else { return out };
                    if let Some((v, i)) = piece(s, &relief, x * CELLS, z * CELLS) {
                        out.push((k, v, i));
                    }
                }
            };
            let j: Vec<_> = (0..threads).map(|_| sc.spawn(work)).collect();
            j.into_iter().flat_map(|j| j.join().unwrap()).collect()
        });
        made.sort_by_key(|m| m.0);
        let mut out = Cliffs::default();
        for (_, v, i) in made {
            let base = out.v.len() as i32;
            let (lo, hi) = v.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), v| (a.min(v.p.into()), b.max(v.p.into())));
            let levels = i.map(|l| {
                let from = out.i.len() as u32;
                out.i.extend(l);
                from..out.i.len() as u32
            });
            out.v.extend(v);
            out.pieces.push(Piece { lo, hi, levels, base });
        }
        // Buffers are filled in steps of four bytes.
        if out.i.len() % 2 == 1 {
            out.i.push(0);
        }
        out
    }
}

/// How the ground lies at the points of a square, a little beyond it too.
fn piece(s: &Stage, relief: &Relief, cx: usize, cz: usize) -> Option<(Vec<Vertex>, [Vec<u16>; 3])> {
    let t = &s.terrain;
    let step = t.gs / FINE as f64;
    let (x0, z0) = (t.x0 + cx as f64 * t.gs, t.z0 + cz as f64 * t.gs);
    // Which cells are worth a closer look.
    let mut steep = [[false; CELLS + 2]; CELLS + 2];
    let mut any = false;
    for (b, row) in steep.iter_mut().enumerate() {
        for (a, v) in row.iter_mut().enumerate() {
            let (x, z) = (x0 + (a as f64 - 0.5) * t.gs, z0 + (b as f64 - 0.5) * t.gs);
            let h = |i: f64, j: f64| s.ground(x + i, z + j).h;
            let (p, q) = (h(1.2, 0.0) - h(-1.2, 0.0), h(0.0, 1.2) - h(0.0, -1.2));
            *v = p.hypot(q) / 2.4 > 0.6;
            any |= *v;
        }
    }
    if !any {
        return None;
    }
    let wanted = |a: i32, b: i32| {
        let (ca, cb) = ((a.div_euclid(FINE as i32) + 1) as usize, (b.div_euclid(FINE as i32) + 1) as usize);
        (cb.saturating_sub(1)..=(cb + 1).min(CELLS + 1)).any(|j| (ca.saturating_sub(1)..=(ca + 1).min(CELLS + 1)).any(|i| steep[j][i]))
    };
    // Heights on the points, with two more on each side.
    const M: usize = SIDE + 6;
    let mut g = vec![(f64::NAN, 99.0f64); M * M];
    for b in 0..M {
        for a in 0..M {
            if wanted(a as i32 - 3, b as i32 - 3) {
                let (x, z) = (x0 + (a as f64 - 3.0) * step, z0 + (b as f64 - 3.0) * step);
                let q = s.ground(x, z);
                let edge = if q.d.abs() < 90.0 { q.d.abs() - s.hw[(q.s.max(0.0) as usize).min(s.n - 1)] as f64 } else { 99.0 };
                g[b * M + a] = (q.h, edge);
            }
        }
    }
    // The points of the rock.
    const L: usize = SIDE + 2;
    let mut p = vec![(DVec3::NAN, DVec2::ZERO, 0.0f64, 0.0f64); L * L];
    let mut some = false;
    for b in 0..L {
        for a in 0..L {
            let c = (b + 2) * M + a + 2;
            let (h, edge) = g[c];
            let (gx, gz) = ((g[c + 2].0 - g[c - 2].0) / (4.0 * step), (g[c + 2 * M].0 - g[c - 2 * M].0) / (4.0 * step));
            let k = gx.hypot(gz);
            if !k.is_finite() || h.is_nan() {
                continue;
            }
            let at = DVec3::new(x0 + (a as f64 - 1.0) * step, h, z0 + (b as f64 - 1.0) * step);
            let much = s.cliff(at.x, at.z, k, edge);
            let side = if k > 1e-6 { DVec2::new(-gx, -gz) / k } else { DVec2::X };
            let bump = relief.on(at, side, WIDE);
            // Less where a car can lean on it.
            let free = lerp(0.25, 1.0, smooth(1.5, 4.5, edge));
            let wave = 0.22 * gradient(at.x * 0.13 + at.y * 0.21, at.z * 0.13 - at.y * 0.17);
            let out = lerp(-0.45, (0.95 * (bump - 0.42) + 0.10 + wave).max(-0.05) * free, much);
            let up = 1.0 / (1.0 + k * k).sqrt();
            let n = DVec3::new(side.x * k * up, up, side.y * k * up);
            p[b * L + a] = (at + n * out, side, much, bump);
            some |= much > 0.0;
        }
    }
    if !some {
        return None;
    }
    let mut v = vec![];
    let mut place = vec![u16::MAX; SIDE * SIDE];
    let mut lists: [Vec<u16>; 3] = Default::default();
    let mut vertex = |a: usize, b: usize| -> u16 {
        let i = &mut place[b * SIDE + a];
        if *i == u16::MAX {
            let c = (b + 1) * L + a + 1;
            let (q, side, much, bump) = p[c];
            let or = |i: usize| if p[i].0.is_nan() { q } else { p[i].0 };
            let n = (or(c + L) - or(c - L)).cross(or(c + 1) - or(c - 1)).normalize_or(DVec3::Y);
            let small = |v: f64| (v.clamp(-1.0, 1.0) * 127.0).round() as i8;
            *i = v.len() as u16;
            v.push(Vertex { p: q.as_vec3().to_array(), n: [small(n.x), small(n.y), small(n.z), 0], side: [small(side.x), small(side.y), small(much), small(bump)] });
        }
        *i
    };
    for (l, list) in lists.iter_mut().enumerate() {
        let k = 1 << l;
        for b in (0..SIDE - 1).step_by(k) {
            for a in (0..SIDE - 1).step_by(k) {
                let q = [(a, b), (a + k, b), (a, b + k), (a + k, b + k)];
                let r = q.map(|(a, b)| p[(b + 1) * L + a + 1]);
                if r.iter().any(|r| r.0.is_nan()) || r.iter().all(|r| r.2 <= 0.02) {
                    continue;
                }
                let i = q.map(|(a, b)| vertex(a, b));
                // Cut along the shorter way.
                list.extend(if r[0].0.distance_squared(r[3].0) < r[1].0.distance_squared(r[2].0) {
                    [i[0], i[2], i[3], i[0], i[3], i[1]]
                } else {
                    [i[0], i[2], i[1], i[1], i[2], i[3]]
                });
            }
        }
    }
    (!v.is_empty()).then_some((v, lists))
}
