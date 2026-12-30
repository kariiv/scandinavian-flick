//! Vertex data for the ground, the road, water and distant hills, and the
//! light map of the forest canopy.
use super::tex::{half, mips, Img};
use crate::data::TREES;
use crate::jsmath::*;
use crate::stage::pools::DEEPEST;
use crate::stage::{noise, roads::Cover, FeatKind, Stage};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

pub const TILE: usize = 64;

/// Canopy openness, sun reaching the ground, sun past the hills, ground height.
pub fn canopy(s: &Stage, sun: Vec3) -> ([u32; 2], Vec<u16>) {
    let cell = 5.0;
    let [n, nz] = s.size.map(|v| (v / cell).floor() as usize);
    let [rx, rz] = s.size.map(|v| -v / 2.0);
    let at = |r: f64, i: usize| r + (i as f64 + 0.5) * cell;
    let mut h = vec![0.0f32; n * nz];
    for m in 0..nz {
        for k in 0..n {
            h[m * n + k] = s.terr(at(rx, k), at(rz, m)) as f32;
        }
    }
    let (mut top, mut dens) = (vec![0.0f32; n * nz], vec![0.0f32; n * nz]);
    let defs: Vec<_> = s.trees.names.iter().map(|t| &TREES[*t]).collect();
    for (t, kind) in s.trees.data.iter().zip(&s.trees.kind) {
        let d = defs[*kind as usize];
        let e = t[3] as f64;
        let (k, z) = ((t[0] as f64 - rx) / cell - 0.5, (t[2] as f64 - rz) / cell - 0.5);
        let (i, j) = (k.floor(), z.floor());
        if i < 0.0 || j < 0.0 || i >= (n - 1) as f64 || j >= (nz - 1) as f64 {
            continue;
        }
        let (u, v) = (k - i, z - j);
        let a = std::f64::consts::PI * (d.c * e).powi(2) / (cell * cell) * if d.sap { 0.5 } else { 1.0 };
        let o = j as usize * n + i as usize;
        for (q, w) in [(0, (1.0 - u) * (1.0 - v)), (1, u * (1.0 - v)), (n, (1.0 - u) * v), (n + 1, u * v)] {
            dens[o + q] += (a * w) as f32;
        }
        let q = o + (u > 0.5) as usize + if v > 0.5 { n } else { 0 };
        top[q] = top[q].max((d.h * e) as f32);
    }
    let len = (sun.x * sun.x + sun.z * sun.z).sqrt();
    let (px, pz, rise) = (sun.x / len, sun.z / len, sun.y / len * cell as f32);
    let high = h.iter().fold(-1e9f32, |a, b| a.max(*b));
    let mut out = vec![0u16; n * nz * 4];
    let row = |m: usize, out: &mut [u16]| {
        for k in 0..n {
            let t = m * n + k;
            let e = h[t] + 0.4;
            let (mut shade, mut open) = (0.0f32, 1.0f32);
            for i in 1..170 {
                let f = i as f32;
                let (l, o) = ((k as f32 + px * f).round(), (m as f32 + pz * f).round());
                let y = e + rise * f;
                if l < 0.0 || o < 0.0 || l >= n as f32 || o >= nz as f32 || y > high + 26.0 {
                    break;
                }
                let c = o as usize * n + l as usize;
                let q = y - h[c];
                if q < 0.0 {
                    open = open.min((1.0 + q / 5.0).max(0.0));
                    if open <= 0.0 {
                        break;
                    }
                } else if shade < 6.0 && q < top[c] {
                    shade += dens[c].min(1.2) * if q < top[c] * 0.25 { 0.16 } else { 0.34 };
                }
                if i > 60 && shade >= 6.0 && q > 60.0 {
                    break;
                }
            }
            let (mut sum, mut w) = (0.0, 0.0);
            for i in -2i32..=2 {
                for c in -2i32..=2 {
                    let a = (m as i32 + i).clamp(0, nz as i32 - 1) as usize * n
                        + (k as i32 + c).clamp(0, n as i32 - 1) as usize;
                    let l = 1.0 / (1 + c * c + i * i) as f32;
                    sum += dens[a].min(1.3) * l;
                    w += l;
                }
            }
            let v = [(-1.25 * sum / w).exp(), (-shade).exp() * open, open, h[t]];
            for c in 0..4 {
                out[k * 4 + c] = half(v[c]);
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, |v| v.get());
    let band = nz.div_ceil(threads);
    std::thread::scope(|sc| {
        for (b, part) in out.chunks_mut(band * n * 4).enumerate() {
            let row = &row;
            sc.spawn(move || part.chunks_mut(n * 4).enumerate().for_each(|(i, r)| row(b * band + i, r)));
        }
    });
    ([n as u32, nz as u32], out)
}

/// Four channels of tiling noise at growing frequency.
pub fn noise_tex() -> Vec<Img> {
    let hash = |r: f64, o: f64, a: f64| {
        let l = (r * 127.1 + o * 311.7 + a * 74.7).sin() * 43758.5453;
        l - l.floor()
    };
    let tile = |r: f64, o: f64, n: f64, l: f64| {
        let (h, c) = (r.floor(), o.floor());
        let (f, u) = (r - h, o - c);
        let (f, u) = (f * f * (3.0 - 2.0 * f), u * u * (3.0 - 2.0 * u));
        let (p, g, m, d) = (h % n, (h + 1.0) % n, c % n, (c + 1.0) % n);
        lerp(lerp(hash(p, m, l), hash(g, m, l), f), lerp(hash(p, d, l), hash(g, d, l), f), u)
    };
    let mut data = vec![0u8; 256 * 256 * 4];
    for r in 0..256 {
        for o in 0..256 {
            for (a, l) in [4.0, 9.0, 23.0, 61.0].into_iter().enumerate() {
                let (mut h, mut c, mut f) = (0.0, 0.5, l);
                for u in 0..3 {
                    h += c * tile(o as f64 / 256.0 * f, r as f64 / 256.0 * f, f, (a * 9 + u) as f64);
                    c *= 0.5;
                    f *= 2.0;
                }
                data[(r * 256 + o) * 4 + a] = (clamp01((h / 0.875 - 0.5) * 1.5 + 0.5) * 255.0) as u8;
            }
        }
    }
    mips(Img { w: 256, h: 256, data }, false)
}

/// Large clearings that are meadows.
pub fn meadows(s: &Stage) -> Vec<[f64; 3]> {
    s.clear.iter().copied().filter(|c| c[2] > 28.0).collect()
}

/// Ground slope, distance to the road and meadow cover for each terrain cell.
pub fn control(s: &Stage) -> Vec<Img> {
    let t = &s.terrain;
    let (c, cz) = (t.n, t.nz);
    let mut d = vec![0u8; c * cz * 4];
    for y in 0..cz {
        for x in 0..c {
            let z = y * c + x;
            let h = |y: usize, x: usize| t.h[y * c + x] as f64;
            let j = -(h(y, (x + 1).min(c - 1)) - h(y, x.saturating_sub(1))) / (2.0 * t.gs);
            let l = -(h((y + 1).min(cz - 1), x) - h(y.saturating_sub(1), x)) / (2.0 * t.gs);
            let e = 1.0 / (1.0 + j * j + l * l).sqrt();
            d[z * 4] = ((j * e * 0.5 + 0.5) * 254.0 + 0.5) as u8;
            d[z * 4 + 1] = ((l * e * 0.5 + 0.5) * 254.0 + 0.5) as u8;
            d[z * 4 + 2] = if t.near[z] < 0 {
                255
            } else {
                clamp((t.dist[z] as f64 - s.hw[t.near[z] as usize] as f64) * 5.0, 0.0, 255.0) as u8
            };
        }
    }
    for m in meadows(s) {
        let lo = |v: f64, o: f64| f64::max(0.0, ((v - m[2] - 8.0 - o) / t.gs).floor()) as usize;
        let hi = |v: f64, o: f64, c: usize| f64::min((c - 1) as f64, ((v + m[2] + 8.0 - o) / t.gs).ceil()) as usize;
        for y in lo(m[1], t.z0)..=hi(m[1], t.z0, cz) {
            for x in lo(m[0], t.x0)..=hi(m[0], t.x0, c) {
                let e = hypot2(t.x0 + x as f64 * t.gs - m[0], t.z0 + y as f64 * t.gs - m[1]);
                let v = &mut d[(y * c + x) * 4 + 3];
                *v = (*v).max((255.0 * (1.0 - smooth(m[2] - 6.0, m[2] + 6.0, e))) as u8);
            }
        }
    }
    let m = s.data();
    if !s.course.0.made {
        // Fields, with soft edges.
        for y in 0..cz {
            for x in 0..c {
                let (px, pz) = (t.x0 + x as f64 * t.gs, t.z0 + y as f64 * t.gs);
                let open = [[-3.0, -2.0], [3.0, -3.0], [-2.0, 3.0], [3.0, 2.0]];
                let n = open.iter().filter(|o| m.cover(px + o[0], pz + o[1]) == Cover::Open).count();
                d[(y * c + x) * 4 + 3] = (n * 255 / 4) as u8;
            }
        }
    }
    mips(Img { w: c as u32, h: cz as u32, data: d }, false)
}

/// Side roads: distance to their edge and what they are made of.
pub fn sides(s: &Stage) -> Vec<Img> {
    let t = &s.terrain;
    if t.side.is_empty() {
        return vec![Img { w: 1, h: 1, data: vec![255, 0, 0, 0] }];
    }
    vec![Img { w: t.n as u32, h: t.nz as u32, data: t.side.iter().flat_map(|c| [c[0], c[1], 0, 0]).collect() }]
}

/// Sand, mud, clay and stones.
pub fn soil(s: &Stage) -> Vec<Img> {
    let m = &s.soil;
    if m.map.is_empty() {
        return vec![Img { w: 1, h: 1, data: vec![0; 4] }];
    }
    mips(Img { w: m.n as u32, h: m.nz as u32, data: m.map.as_flattened().to_vec() }, false)
}

/// Terrain heights for one level of detail; coarse levels dip under the road.
pub fn heights(s: &Stage, step: usize) -> Vec<f32> {
    let t = &s.terrain;
    let mut z = t.hr.clone();
    if step > 1 {
        for (i, v) in z.iter_mut().enumerate() {
            if t.near[i] >= 0 {
                let k = t.near[i] as usize;
                if (t.dist[i] - s.hw[k]) as f64 - 2.6 < step as f64 * t.gs * 0.75 {
                    *v = v.min(s.y[k] - 0.55 - 0.5 * step as f32);
                }
            }
        }
    }
    z
}

/// A square of ground with a skirt around it.
pub fn tile(step: usize, gs: f64) -> (Vec<[f32; 3]>, Vec<u32>) {
    let e = TILE / step;
    let i = e + 3;
    let (mut v, mut ix) = (vec![], vec![]);
    for a in 0..i {
        for l in 0..i {
            let (h, c) = (l.saturating_sub(1).min(e), a.saturating_sub(1).min(e));
            let skirt = l == 0 || a == 0 || l == i - 1 || a == i - 1;
            v.push([
                (h * step) as f32 * gs as f32,
                if skirt { -1.2 * step as f32 } else { 0.0 },
                (c * step) as f32 * gs as f32,
            ]);
            if l > 0 && a > 0 {
                let u = (a * i + l) as u32;
                let i = i as u32;
                ix.extend(if (l + a) & 1 == 1 {
                    [u, u - i, u - 1, u - 1, u - i, u - i - 1]
                } else {
                    [u, u - i, u - i - 1, u, u - i - 1, u - 1]
                });
            }
        }
    }
    (v, ix)
}

/// Corner and height range of each ground tile.
pub fn tiles(s: &Stage) -> Vec<([f32; 2], Vec3, Vec3)> {
    let t = &s.terrain;
    let (c, cz) = (t.n, t.nz);
    let w = (TILE as f64 * t.gs) as f32;
    let mut out = vec![];
    for y in (0..cz - 1).step_by(TILE) {
        for x in (0..c - 1).step_by(TILE) {
            let (mut lo, mut hi) = (1e9f32, -1e9f32);
            for a in (y..=(y + TILE).min(cz - 1)).step_by(2) {
                for b in (x..=(x + TILE).min(c - 1)).step_by(2) {
                    let h = t.hr[a * c + b];
                    lo = lo.min(h);
                    hi = hi.max(h);
                }
            }
            let (q, j) = ((t.x0 + x as f64 * t.gs) as f32, (t.z0 + y as f64 * t.gs) as f32);
            out.push(([q, j], Vec3::new(q, lo - 8.0, j), Vec3::new(q + w, hi + 1.0, j + w)));
        }
    }
    out
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct RoadVertex {
    pub p: [f32; 3],
    pub n: [f32; 3],
    /// Station, offset and half width.
    pub road: [f32; 3],
    /// Asphalt, ice, the ford, and depth of a puddle.
    pub kind: [u8; 4],
    /// Turf in the middle, stones on the left and right; black asphalt, all of it with painted lines.
    pub soil: [u8; 4],
}

pub const NEAR: (&[f64], &[f64]) = (
    &[0.0, 0.26, 0.52, 0.66, 0.79, 0.92, 1.06, 1.32, 1.7, 2.15],
    &[-0.6, -0.35, -0.1, 0.15, 0.45, 0.8, 1.2, 1.7, 2.5, 3.6, 5.2, 6.5, 7.8],
);
pub const FAR: (&[f64], &[f64]) = (&[0.0, 0.79, 1.6], &[-0.4, 0.15, 0.8, 1.7, 3.2, 5.2, 7.8]);

/// A length of road between two stations.
pub fn road(t: &Stage, from: usize, to: usize, step: usize, rows: (&[f64], &[f64])) -> (Vec<RoadVertex>, Vec<u32>) {
    let j = rows.0.len() + rows.1.len();
    let lt = j * 2 - 1;
    let et = (to - from) / step + 1;
    let mut v: Vec<RoadVertex> = Vec::with_capacity(et * lt);
    let mut ix = vec![];
    let mut skirt = vec![];
    let height = |s: f64, d: f64, x: f64, z: f64| t.height(s, d, x, z);
    for it in 0..et {
        let g = (t.n - 1).min(from + it * step);
        let hw = t.hw[g] as f64;
        let p: Vec<f64> =
            rows.0.iter().map(|v| v.min(hw - 0.8)).chain(rows.1.iter().map(|v| hw + v)).collect();
        // Where another part of the road is nearer its own strip shows the ground: this one ends there, turned down.
        let ends = t.gap[g].map(|v| if v < 7.0 { hw + v as f64 + 0.5 } else { f64::MAX });
        // Its rows lie closer together there: the bank is steep.
        let shoulder = rows.0.len() + rows.1.iter().filter(|v| **v < 0.7).count();
        let row = |k: usize, end: f64| {
            if end == f64::MAX || k < shoulder {
                return p[k];
            }
            lerp(hw + 0.7, end, clamp01((k - shoulder) as f64 / (j - 2 - shoulder) as f64))
        };
        for f in 0..lt {
            let x = f as i32 - j as i32 + 1;
            let end = ends[(x > 0) as usize];
            let d = row(x.unsigned_abs() as usize, end) * x.signum() as f64;
            let down = x.unsigned_abs() as usize == j - 1;
            let (px, pz) = (t.x[g] as f64 - t.tz[g] as f64 * d, t.z[g] as f64 + t.tx[g] as f64 * d);
            // Past the middle of a tight bend it lies on the other side of it, under what is drawn from there.
            let past = t.k[g] as f64 * d;
            let own = if past > 0.8 {
                t.ground(px, pz).h - 0.4 * smooth(1.0, 1.25, past)
            } else if end < f64::MAX && d.abs() > end - 1.0 {
                // The same where the bank belongs to the next part of the road.
                t.ground(px, pz).h - 0.04 * smooth(end - 0.6, end, d.abs())
            } else {
                height(g as f64, d, px, pz)
            };
            let y = own - if !down { 0.0 } else if end < f64::MAX { 0.8 } else { 0.3 };
            skirt.push(down);
            // Asphalt of a road that is crossed reaches into this one.
            let (cross, black) = t.crossing(px, pz);
            let paint = f32::max(t.lines[g], if black { 0.6 * cross as f32 } else { 0.0 });
            v.push(RoadVertex {
                p: [px as f32, y as f32, pz as f32],
                n: [0.0, 1.0, 0.0],
                // The surface of a bridge reaches its rails.
                road: [g as f32, d as f32, (hw + if t.on_bridge(g as f64) { 0.6 } else { 0.0 }) as f32],
                kind: [(t.tar[g].max(cross as f32) * 255.0) as u8, (t.ice[g] * 255.0) as u8, (t.wet[g] * 255.0) as u8, (t.pool(g as f64, d) / DEEPEST * 255.0) as u8],
                soil: {
                    let r = t.soil.road.get(g).map_or([0; 3], |r| *r);
                    [r[0], r[1], r[2], (paint * 255.0) as u8]
                },
            });
            if it > 0 && f > 0 {
                let (p, l) = ((it * lt + f) as u32, lt as u32);
                ix.extend([p, p - 1, p - l, p - 1, p - l - 1, p - l]);
            }
        }
    }
    for it in 0..et {
        let p = (t.n - 1).min(from + it * step);
        for g in 0..lt {
            let f = it * lt + g;
            let near = |k: usize| if skirt[it * lt + k] { it * lt + g } else { it * lt + k };
            let a = v[near(g.saturating_sub(1).max(1))].p;
            let b = v[near((g + 1).min(lt - 2))].p;
            let len = hypot2((b[0] - a[0]) as f64, (b[2] - a[2]) as f64);
            let across = (b[1] - a[1]) as f64 / if len == 0.0 { 1.0 } else { len };
            let d = v[f].road[1] as f64;
            let (x, z) = (v[f].p[0] as f64, v[f].p[2] as f64);
            let (tx, tz) = (t.tx[p] as f64, t.tz[p] as f64);
            let m = f64::max(0.35, 1.0 - t.k[p] as f64 * d);
            let along = if g == 0 || g == lt - 1 {
                0.0
            } else {
                let s = p as f64;
                (height(s + 0.7 / m, d, x + tx * 0.7, z + tz * 0.7) - height(s - 0.7 / m, d, x - tx * 0.7, z - tz * 0.7))
                    / 1.4
            };
            let (nx, nz) = (along * tx - across * tz, along * tz + across * tx);
            let k = 1.0 / (1.0 + nx * nx + nz * nz).sqrt();
            v[f].n = [(-nx * k) as f32, k as f32, (-nz * k) as f32];
        }
    }
    (v, ix)
}

/// Lakes and the ford: position and depth.
pub fn water(t: &Stage) -> (Vec<[f32; 4]>, Vec<u32>) {
    let (mut v, mut ix) = (vec![], vec![]);
    if t.water > -900.0 {
        let half = t.size[0] / 2.0;
        let y = t.water;
        let mut q = -half;
        while q < half {
            let mut j = -half;
            while j < half {
                let wet = (0..=5).any(|b| (0..=5).any(|a| t.terr(j + a as f64 * 8.0, q + b as f64 * 8.0) < y + 0.1));
                if wet {
                    let e = v.len() as u32;
                    for (a, b) in [(0.0, 0.0), (40.0, 0.0), (0.0, 40.0), (40.0, 40.0)] {
                        v.push([(j + a) as f32, y as f32, (q + b) as f32, 1.0]);
                    }
                    ix.extend([e, e + 2, e + 1, e + 1, e + 2, e + 3]);
                }
                j += 40.0;
            }
            q += 40.0;
        }
    }
    if !t.is_snow() {
        for ([x, z], y) in t.data().lake_cells() {
            let e = v.len() as u32;
            for (a, b) in [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0), (10.0, 10.0)] {
                v.push([(x + a) as f32, y as f32, (z + b) as f32, 1.0]);
            }
            ix.extend([e, e + 2, e + 1, e + 1, e + 2, e + 3]);
        }
    }
    for b in &t.bridges {
        for l in -21..=21i32 {
            let q = l as f64 * 4.0;
            for (i, p) in [-1.0, -0.7, -0.35, 0.0, 0.35, 0.7, 1.0].iter().enumerate() {
                let p = p * b.half - b.bend(q);
                let (x, z) = (b.x + b.tx * p - b.tz * q, b.z + b.tz * p + b.tx * q);
                v.push([x as f32, b.water as f32, z as f32, (b.water - t.terr(x, z)) as f32]);
                if l > -21 && i > 0 {
                    let a = v.len() as u32 - 1;
                    ix.extend([a, a - 1, a - 7, a - 1, a - 8, a - 7]);
                }
            }
        }
    }
    const ROW: [f64; 18] = [
        -9.0, -7.0, -5.5, -4.5, -3.8, -3.2, -2.4, -1.4, -0.5, 0.5, 1.4, 2.4, 3.2, 3.8, 4.5, 5.5, 7.0, 9.0,
    ];
    for f in t.feats.iter().filter(|f| matches!(f.kind, FeatKind::Water)) {
        let q = t.y[f.i] as f64 + 0.1;
        for l in 0..=40usize {
            let g = f.i + l - 20;
            for (b, d) in ROW.iter().enumerate() {
                let x = t.x[g] as f64 - t.tz[g] as f64 * d;
                let z = t.z[g] as f64 + t.tx[g] as f64 * d;
                v.push([x as f32, q as f32, z as f32, (q - t.height(g as f64, *d, x, z)) as f32]);
                if l > 0 && b > 0 {
                    let (a, d) = (v.len() as u32 - 1, ROW.len() as u32);
                    ix.extend([a, a - 1, a - d, a - 1, a - d - 1, a - d]);
                }
            }
        }
    }
    (v, ix)
}

/// How many points the hills beyond the edge have: around, and outwards.
pub const RING: [usize; 2] = [288, 44];
/// The place of one of them, and how far it is from the edge.
pub fn ring(size: [f64; 2], wide: f64, i: usize, y: usize) -> ([f64; 2], f64) {
    let half = size.map(|v| v / 2.0 - 6.0);
    let a = i as f64 / RING[0] as f64 * std::f64::consts::TAU;
    let (c, s) = (a.cos(), a.sin());
    let edge = if half[0] == half[1] {
        half[0] / c.abs().max(s.abs())
    } else {
        f64::min(half[0] / c.abs().max(1e-9), half[1] / s.abs().max(1e-9))
    };
    let g = edge + wide * (y as f64 / (RING[1] - 1) as f64).powf(2.1);
    ([c * g, s * g], g - edge)
}
/// Hills beyond the edge of the terrain: position and normal.
pub fn hills(t: &Stage) -> (Vec<[f32; 6]>, Vec<u32>) {
    const N: usize = RING[0];
    const R: usize = RING[1];
    let data = t.data();
    let wide = data.around.as_ref().map_or(11e3, |a| a.0);
    let mut p = vec![];
    let mut ix: Vec<u32> = vec![];
    for y in 0..R {
        for i in 0..N {
            let ([x, z], _) = ring(t.size, wide, i, y);
            let h = match &data.around {
                Some((_, h)) => h[y * N + i] as f64,
                None if y == 0 => t.natural(x, z) - 2.0,
                None => t.natural(x, z) + (11.0 + 5.0 * noise::gradient(x * 0.021, z * 0.021) + 3.0 * noise::gradient(x * 0.06, z * 0.06)),
            };
            p.push(Vec3::new(x as f32, h as f32, z as f32));
            if y > 0 {
                let w = (i + 1) % N;
                let q = |r: usize, k: usize| (r * N + k) as u32;
                ix.extend([q(y - 1, i), q(y - 1, w), q(y, i), q(y - 1, w), q(y, w), q(y, i)]);
            }
        }
    }
    let mut n = vec![Vec3::ZERO; p.len()];
    for t in ix.chunks(3) {
        let (a, b, c) = (p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]);
        let f = (b - a).cross(c - a);
        let f = if f.y < 0.0 { -f } else { f };
        t.iter().for_each(|k| n[*k as usize] += f);
    }
    let v = p.iter().zip(n).map(|(p, n)| {
        let n = n.normalize_or(Vec3::Y);
        [p.x, p.y, p.z, n.x, n.y, n.z]
    });
    (v.collect(), ix)
}
