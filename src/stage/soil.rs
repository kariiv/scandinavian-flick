//! What the ground is mixed from. Every spot has a base, as in the original game, and shares of
//! other kinds in it, as a colour is mixed from red, green and blue. Whatever depends on the ground
//! takes the same mixture: the grip, the picture, the dust and the sound.
//! The invented stages have no shares and drive as they always did.
use super::roads::{Cover, Road};
use super::*;
use crate::data::{TyreModel, TyreSet, SURFACES as MODEL};

/// The kinds that can be mixed in.
pub const SAND: usize = 0;
pub const MUD: usize = 1;
pub const CLAY: usize = 2;
pub const TURF: usize = 3;
pub const STONES: usize = 4;
pub const KINDS: usize = 5;

/// Shares of those kinds, together at most 1; the rest is the base.
pub type Mix = [f32; KINDS];

/// The old surface that tyres find each kind most like.
const LIKE: [usize; KINDS] = [surf::LOOSE as usize, surf::WATER as usize, surf::WATER as usize, surf::GRASS as usize, surf::LOOSE as usize];
const FEEL: [Surface; KINDS] = [
    sf(0.66, 1.0, 0.07, 0.006, 1.0),
    sf(0.5, 0.9, 0.075, 0.012, 0.0),
    sf(0.47, 0.3, 0.02, 0.004, 0.1),
    sf(0.52, 0.7, 0.05, 0.012, 0.2),
    sf(0.7, 1.0, 0.03, 0.012, 0.5),
];
/// How much of the soil lies on the road, and on the land beside it.
pub const ON_ROAD: f64 = 0.85;
pub const ON_LAND: f64 = 0.8;
/// Metres between the points of the map.
pub const CELL: f64 = 5.0;

/// Mixes one value: `base` with what each kind has.
#[inline]
pub fn blend(mix: &Mix, base: f64, of: impl Fn(usize) -> f64) -> f64 {
    let (mut v, mut rest) = (0.0, 1.0);
    for (k, w) in mix.iter().enumerate().filter(|m| *m.1 > 0.0) {
        v += *w as f64 * of(k);
        rest -= *w as f64;
    }
    v + base * rest
}
pub fn pure(mix: &Mix) -> bool {
    mix.iter().all(|w| *w == 0.0)
}

/// How a tyre feels a mixture.
#[derive(Clone, Copy)]
pub struct Feel {
    pub model: TyreModel,
    pub mu: f64,
    pub drag: f64,
    pub plough: f64,
}
/// `mu`, `drag` and `plough` are those of the base with this tyre.
pub fn feel(mix: &Mix, base: usize, grip: &[f64; 8], mu: f64, drag: f64, plough: f64) -> Feel {
    let b = &MODEL.model[base];
    let m = |f: fn(&TyreModel) -> f64| blend(mix, f(b), |k| f(&MODEL.model[LIKE[k]]));
    Feel {
        model: TyreModel {
            px: m(|t| t.px), py: m(|t| t.py), a: m(|t| t.a), p: m(|t| t.p), plough: m(|t| t.plough), ls: m(|t| t.ls),
            lx: m(|t| t.lx), ly: m(|t| t.ly), bk: m(|t| t.bk), bc: m(|t| t.bc), bm: m(|t| t.bm),
        },
        mu: blend(mix, mu, |k| FEEL[k].mu * grip[LIKE[k]]),
        drag: blend(mix, drag, |k| FEEL[k].drag),
        plough: blend(mix, plough, |k| MODEL.model[LIKE[k]].plough * (0.4 + FEEL[k].loose)),
    }
}
/// Grip of a mixture as the computer driver expects it; `base` is what it has without the shares.
pub fn grip(mix: &Mix, base: f64, tyre: Option<&TyreSet>) -> f64 {
    blend(mix, base, |k| FEEL[k].mu * tyre.map_or(1.0, |t| t.grip[LIKE[k]]))
}

/// The soil of a stage.
#[derive(Clone, Default)]
pub struct Soil {
    pub n: usize,
    pub nz: usize,
    pub x0: f64,
    pub z0: f64,
    /// Sand, mud, clay and stones; 255 is all of it.
    pub map: Vec<[u8; 4]>,
    /// For each metre of the road: turf in its middle, stones on its left (d < 0) and right.
    pub road: Vec<[u8; 3]>,
}
impl Soil {
    fn at(&self, x: f64, z: f64) -> [f64; 4] {
        // As the graphics card reads it.
        let f = clamp((x - self.x0) / CELL - 0.5, 0.0, self.n as f64 - 1.001);
        let g = clamp((z - self.z0) / CELL - 0.5, 0.0, self.nz as f64 - 1.001);
        let (i, j) = (f as usize, g as usize);
        let (u, v, k) = (f - i as f64, g - j as f64, j * self.n + i);
        let w = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
        let c = [&self.map[k], &self.map[k + 1], &self.map[k + self.n], &self.map[k + self.n + 1]];
        std::array::from_fn(|i| (0..4).map(|q| c[q][i] as f64 * w[q]).sum::<f64>() / 255.0)
    }
}

impl Stage {
    /// Shares on the road, `d` metres from its middle and `off` from its edge.
    pub(super) fn road_mix(&self, i: usize, d: f64, x: f64, z: f64) -> Mix {
        let Some(r) = self.soil.road.get(i) else { return Mix::default() };
        let [turf, left, right] = r.map(|v| v as f64 / 255.0);
        let [tar, ice, wet] = [self.tar[i], self.ice[i], self.wet[i]].map(|v| v as f64);
        let tar = tar.max(self.crossing(x, z).0);
        let k = ON_ROAD * (1.0 - tar) * (1.0 - ice) * (1.0 - wet);
        let m = self.soil.at(x, z).map(|v| v * k);
        let c = d / 0.4;
        let edge = if d < 0.0 { left } else { right } * smooth(-1.9, -0.6, d.abs() - self.hw[i] as f64) * (1.0 - ice);
        whole([m[0], m[1], m[2], turf * (-c * c).exp() * k, m[3] + edge])
    }
    /// Shares beside the road.
    pub(super) fn land_mix(&self, x: f64, z: f64) -> Mix {
        if self.soil.map.is_empty() || self.is_snow() {
            return Mix::default();
        }
        let m = self.soil.at(x, z).map(|v| v * ON_LAND);
        whole([m[0], m[1], m[2], 0.0, 0.0])
    }
}
/// Never more than everything; next to nothing is nothing.
fn whole(m: [f64; KINDS]) -> Mix {
    let sum: f64 = m.iter().sum();
    let k = if sum > 1.0 { 1.0 / sum } else { 1.0 };
    m.map(|v| if v < 0.01 { 0.0 } else { (v * k) as f32 })
}

/// Lays out the soil of a real road: sand on dry rises, mud in hollows and beside lakes, clay in the
/// fields, stones where cars and side roads bring them.
pub(super) fn lay(st: &Stage, r: &Road) -> Soil {
    let [sand, mud, clay, turf, stones] = r.soil;
    let (snow, data) = (st.is_snow(), r.data());
    let [n, nz] = st.size.map(|v| (v / CELL).ceil() as usize);
    let [x0, z0] = st.size.map(|v| -v / 2.0);
    let threads = std::thread::available_parallelism().map_or(4, |v| v.get());
    let band = nz.div_ceil(threads);
    let at = |i: usize, j: usize| (x0 + (i as f64 + 0.5) * CELL, z0 + (j as f64 + 0.5) * CELL);
    let mut h = vec![0.0f32; n * nz];
    let t = &st.terrain;
    let terr = |x: f64, z: f64| {
        let i = clamp(round((x - t.x0) / t.gs), 0.0, (t.n - 1) as f64) as usize;
        let j = clamp(round((z - t.z0) / t.gs), 0.0, (t.nz - 1) as f64) as usize;
        t.h[j * t.n + i]
    };
    for j in 0..nz {
        for i in 0..n {
            let (x, z) = at(i, j);
            h[j * n + i] = terr(x, z);
        }
    }
    // The height of the land around, over some 90 metres.
    let mean = blur(&blur(&h, n, nz, 9), n, nz, 9);
    let mut map = vec![[0u8; 4]; n * nz];
    let o = r.seed as f64 * 7.3;
    let cell = |i: usize, j: usize| {
        let (x, z) = at(i, j);
        let k = j * n + i;
        // Two sizes of patches; about -1 to 1.
        let f = |s: f64, q: f64| gradient(x * s + o + q, z * s - o + q * 3.1) * 1.5;
        let part = |amount: f64, v: f64| if amount > 0.0 { smooth(0.62 - 0.75 * amount, 1.0 - 0.75 * amount, v) * (0.45 + 0.55 * amount) } else { 0.0 };
        if snow {
            // Where the snow is worn or blown away.
            let v = f(0.019, 3.0) * 0.6 + f(0.061, 9.0) * 0.5;
            return [0.0, 0.0, 0.0, part(stones, v)];
        }
        let low = (mean[k] - h[k]) as f64;
        let lake = data.lake(x, z).map_or(0.0, |(y, p)| p.max(1.0 - smooth(0.4, 2.2, h[k] as f64 - y)));
        let wet = (smooth(0.4, 3.2, low) + lake).min(1.0);
        let open = (data.cover(x, z) == Cover::Open) as u8 as f64;
        let s = part(sand, f(0.0085, 1.0) * 0.7 + f(0.034, 5.0) * 0.45 + smooth(0.0, 3.0, -low) * 0.35 - wet * 0.9);
        let m = part(mud, f(0.012, 17.0) * 0.45 + f(0.047, 23.0) * 0.45 + wet * 0.95 + 0.06);
        let c = part(clay, f(0.0095, 31.0) * 0.65 + f(0.04, 37.0) * 0.4 + open * 0.4 - 0.22);
        let g = part(stones, f(0.022, 41.0) * 0.6 + f(0.07, 43.0) * 0.5);
        // What is wet or heavy covers what is not.
        let (m, c) = (m, c * (1.0 - m));
        [s * (1.0 - m) * (1.0 - c), m, c, g * (1.0 - m) * (1.0 - c) * (1.0 - s)]
    };
    std::thread::scope(|sc| {
        for (b, part) in map.chunks_mut(band * n).enumerate() {
            let cell = &cell;
            sc.spawn(move || {
                for (k, v) in part.iter_mut().enumerate() {
                    *v = cell(k % n, b * band + k / n).map(|v| (clamp01(v) * 255.0) as u8);
                }
            });
        }
    });

    // Along the road; noise by place, so that both directions have the same road.
    let mut edge = vec![[0.0f64; 2]; st.n];
    let paved = st.kind() == Kind::Tarmac;
    if paved {
        for i in 0..st.n {
            let k = st.k[i] as f64;
            let v = stones * smooth(0.005, 0.022, k.abs()) * (0.8 + 0.6 * gradient(st.x[i] as f64 * 0.05, st.z[i] as f64 * 0.05));
            edge[i][(k > 0.0) as usize] = v;
        }
        // Wheels bring gravel and earth from side roads.
        for q in st.sides.iter().filter(|q| !q.paved && q.s < st.n && q.line.len() > 2) {
            let p = q.line[2];
            let (a, b) = (p[0] - st.x[q.s] as f64, p[1] - st.z[q.s] as f64);
            let right = (a * -st.tz[q.s] as f64 + b * st.tx[q.s] as f64 > 0.0) as usize;
            for i in q.s.saturating_sub(16)..(q.s + 16).min(st.n) {
                let v = 0.75 * (1.0 - smooth(3.0, 15.0, i.abs_diff(q.s) as f64));
                edge[i][right] = edge[i][right].max(v);
                edge[i][1 - right] = edge[i][1 - right].max(v * 0.35);
            }
        }
        for s in 0..2 {
            let v: Vec<f64> = edge.iter().map(|e| e[s]).collect();
            box_blur(&box_blur(&v, 5), 5).iter().zip(&mut edge).for_each(|(v, e)| e[s] = *v);
        }
    }
    let road = (0..st.n).map(|i| {
        let (x, z) = (st.x[i] as f64, st.z[i] as f64);
        let g = if snow || paved { 0.0 } else { turf * smooth(0.25 - 0.6 * turf, 0.8 - 0.6 * turf, 1.5 * gradient(x * 0.011 + o, z * 0.011)) };
        [g, edge[i][0], edge[i][1]].map(|v| (clamp01(v) * 255.0) as u8)
    });
    Soil { n, nz, x0, z0, map, road: road.collect() }
}

/// Mean over a square of 2r + 1 points.
fn blur(v: &[f32], n: usize, nz: usize, r: usize) -> Vec<f32> {
    let pass = |v: &[f32], n: usize, nz: usize| {
        // Rows are averaged and written as columns.
        let mut out = vec![0.0f32; n * nz];
        for j in 0..nz {
            let row = &v[j * n..(j + 1) * n];
            let at = |i: isize| row[i.clamp(0, n as isize - 1) as usize] as f64;
            let mut sum: f64 = (-(r as isize)..=r as isize).map(at).sum();
            for i in 0..n {
                out[i * nz + j] = (sum / (2 * r + 1) as f64) as f32;
                sum += at((i + r + 1) as isize) - at(i as isize - r as isize);
            }
        }
        out
    };
    pass(&pass(v, n, nz), nz, n)
}
