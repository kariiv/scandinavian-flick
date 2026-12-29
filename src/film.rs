//! Cameras for replays and pictures: beside the road, in the air, on another car, and one that
//! flies where it is told. Also the director, who chooses between them.
use crate::camera::{level, wrap, Camera, Mode, Spring, View};
use crate::jsmath::{clamp, hypot2, lerp, smooth};
use crate::render::{Lens, FILM};
use crate::stage::{FeatKind, Ground, SolidKind, Stage};
use crate::tape::{Tape, STEP};
use crate::vehicle::Vehicle;
use glam::Vec3;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eye {
    Director,
    Trackside,
    Helicopter,
    Drone,
    Lead,
    Chase,
    Cockpit,
    Bonnet,
    Wheel,
    Rear,
    /// Where the free camera was left.
    Mine,
}
impl Eye {
    pub const ALL: [Eye; 11] = [
        Eye::Director,
        Eye::Trackside,
        Eye::Helicopter,
        Eye::Drone,
        Eye::Lead,
        Eye::Chase,
        Eye::Cockpit,
        Eye::Bonnet,
        Eye::Wheel,
        Eye::Rear,
        Eye::Mine,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Eye::Director => "TV director",
            Eye::Trackside => "Trackside",
            Eye::Helicopter => "Helicopter",
            Eye::Drone => "Drone",
            Eye::Lead => "Camera car",
            Eye::Chase => "Chase",
            Eye::Cockpit => "On board",
            Eye::Bonnet => "Bonnet",
            Eye::Wheel => "Wheel",
            Eye::Rear => "Rear view",
            Eye::Mine => "My camera",
        }
    }
}

// ---- what stands in the way ----

/// Half width of a tree from the ground to its top.
const CROWNS: [(&str, [f64; 10]); 9] = [
    ("pine_a", [0.2, 0.2, 0.5, 0.7, 0.7, 2.9, 2.94, 2.99, 2.68, 1.05]),
    ("pine_b", [0.2, 0.4, 0.3, 0.5, 2.27, 2.66, 2.9, 2.6, 2.02, 0.85]),
    ("pine_c", [0.2, 0.2, 0.4, 0.5, 0.5, 0.7, 2.4, 2.88, 2.38, 1.06]),
    ("spruce_a", [2.29, 2.53, 2.3, 2.23, 2.16, 2.08, 1.73, 1.34, 0.92, 0.54]),
    ("spruce_b", [2.02, 2.06, 1.95, 1.96, 1.6, 1.53, 1.2, 1.0, 0.75, 0.41]),
    ("spruce_c", [0.6, 1.1, 2.04, 2.19, 2.17, 1.98, 1.97, 1.43, 1.03, 0.57]),
    ("birch_a", [0.2, 1.33, 2.47, 2.47, 2.61, 2.5, 2.55, 2.31, 2.2, 1.59]),
    ("birch_b", [0.2, 2.07, 2.47, 2.4, 2.6, 2.44, 2.32, 2.16, 1.99, 1.62]),
    ("birch_c", [0.2, 0.4, 1.85, 2.42, 2.73, 2.79, 2.66, 2.57, 2.35, 1.82]),
];
const CELL: f64 = 8.0;

#[derive(Clone, Copy)]
struct Crown {
    h: f64,
    r: f64,
    max: f64,
    w: [f64; 10],
}
impl Crown {
    fn wide(&self, t: f64) -> f64 {
        let e = t * 10.0 - 0.5;
        if e <= 0.0 {
            return self.w[0];
        }
        if e >= 9.0 {
            return self.w[9] * (1.0 - f64::min(1.0, (e - 9.0) * 1.6));
        }
        let n = e as usize;
        self.w[n] + (self.w[n + 1] - self.w[n]) * (e - n as f64)
    }
}

/// The trees over two metres, by place.
struct Wood {
    kinds: Vec<Crown>,
    nx: i64,
    nz: i64,
    x0: f64,
    z0: f64,
    start: Vec<u32>,
    list: Vec<u32>,
}
impl Wood {
    fn new(s: &Stage) -> Wood {
        let t = &s.trees;
        let kinds: Vec<Crown> = t
            .names
            .iter()
            .map(|n| {
                let d = &crate::data::TREES[*n];
                let base = n.replace("_snow", "");
                let w = CROWNS.iter().find(|c| c.0 == base).map_or_else(
                    || {
                        std::array::from_fn(|i| {
                            d.c * if n.contains("birch") { if i < 1 { 0.3 } else { 0.85 } } else { 1.0 - i as f64 * 0.085 }
                        })
                    },
                    |c| c.1,
                );
                Crown { h: d.h, r: d.r, max: w.iter().cloned().fold(0.0, f64::max), w }
            })
            .collect();
        let tall: Vec<usize> =
            (0..t.data.len()).filter(|i| kinds[t.kind[*i] as usize].h * t.data[*i][3] as f64 > 2.0).collect();
        let (mut x0, mut z0, mut x1, mut z1) = (0.0f64, 0.0f64, 1.0f64, 1.0f64);
        for i in &tall {
            let d = &t.data[*i];
            (x0, z0) = (x0.min(d[0] as f64), z0.min(d[2] as f64));
            (x1, z1) = (x1.max(d[0] as f64), z1.max(d[2] as f64));
        }
        let (nx, nz) = (((x1 - x0) / CELL) as i64 + 1, ((z1 - z0) / CELL) as i64 + 1);
        let cell = |i: usize| {
            let d = &t.data[i];
            ((d[2] as f64 - z0) / CELL) as usize * nx as usize + ((d[0] as f64 - x0) / CELL) as usize
        };
        let mut start = vec![0u32; (nx * nz) as usize + 1];
        tall.iter().for_each(|i| start[cell(*i) + 1] += 1);
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let (mut at, mut list) = (start.clone(), vec![0; tall.len()]);
        for i in tall {
            let c = &mut at[cell(i)];
            list[*c as usize] = i as u32;
            *c += 1;
        }
        Wood { kinds, nx, nz, x0, z0, start, list }
    }
    fn cell(&self, x: i64, z: i64) -> &[u32] {
        if x < 0 || z < 0 || x >= self.nx || z >= self.nz {
            return &[];
        }
        let k = (z * self.nx + x) as usize;
        &self.list[self.start[k] as usize..self.start[k + 1] as usize]
    }

    /// Whether no tree is in the way; `wide` makes them thicker, `spread` more so towards `b`.
    fn open(&self, s: &Stage, a: [f64; 3], b: [f64; 3], wide: f64, spread: f64) -> bool {
        let (h, c, f) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let u = (h * h + f * f).max(1e-6);
        let p = u.sqrt();
        let d = (p / CELL).ceil() as usize + 1;
        let mut last = (i64::MIN, 0);
        for k in 0..=d {
            let t = 1.0 - k as f64 / d as f64;
            let y = a[1] + c * t;
            if y > b[1].max(a[1]) + 1.0 && c < 0.0 || c < 0.0 && y > b[1] + 30.0 {
                break;
            }
            let at = (((a[0] + h * t - self.x0) / CELL).floor() as i64, ((a[2] + f * t - self.z0) / CELL).floor() as i64);
            if at == last {
                continue;
            }
            last = at;
            for z in at.1 - 1..=at.1 + 1 {
                for x in at.0 - 1..=at.0 + 1 {
                    for i in self.cell(x, z) {
                        let r = s.trees.data[*i as usize].map(|v| v as f64);
                        let (i0, c0) = (r[0] - a[0], r[2] - a[2]);
                        let g = (i0 * h + c0 * f) / u;
                        if !(0.0..=0.985).contains(&g) {
                            continue;
                        }
                        let l = &self.kinds[s.trees.kind[*i as usize] as usize];
                        let n = (i0 * f - c0 * h).abs() / p;
                        if n > l.max * r[3] * wide + spread * g {
                            continue;
                        }
                        let q = (a[1] + c * g - r[1]) / (l.h * r[3]);
                        if (0.0..=1.0).contains(&q) && n < f64::max(l.r * r[3], l.wide(q) * r[3] * wide + spread * g) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// Whether the ground is lower than the line.
fn clear(s: &Stage, a: [f64; 3], b: [f64; 3], n: usize, over: f64) -> bool {
    (1..n).all(|k| {
        let t = k as f64 / n as f64;
        s.terr(lerp(a[0], b[0], t), lerp(a[2], b[2], t)) <= lerp(a[1], b[1], t) + over
    })
}

// ---- cameras beside the road ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Jump,
    Water,
    Hairpin,
    Corner,
    Straight,
}
/// A camera beside the road and the part of the road it is for.
#[derive(Clone, Debug)]
pub struct Post {
    pub at: [f64; 3],
    pub from: f64,
    pub to: f64,
    pub sees: [f64; 2],
    kind: Place,
    /// Metres the picture is wide at the car.
    frame: f64,
    hand: f64,
    zoom: bool,
    seed: f64,
}

/// Something near the road.
struct Thing {
    x: f64,
    z: f64,
    lo: f64,
    hi: f64,
    r: f64,
    scale: f64,
    /// Kind of tree.
    tree: Option<usize>,
    person: bool,
}
struct Scout<'a> {
    s: &'a Stage,
    w: &'a Wood,
    things: Vec<Thing>,
}
impl Scout<'_> {
    fn at(&self, i: f64) -> usize {
        clamp(i.round(), 0.0, self.s.n as f64 - 1.0) as usize
    }
    /// Looks at what is along this part of the road.
    fn around(&mut self, from: f64, to: f64) {
        const R: f64 = 26.0;
        let s = self.s;
        self.things.clear();
        let mut seen = HashSet::new();
        let mut a = from;
        while a <= to {
            let l = self.at(a);
            s.solids_near(s.x[l] as f64, s.z[l] as f64, R, |id, o| {
                if !matches!(o.kind, SolidKind::Tree(_)) && o.h > 0.9 && seen.insert(id) {
                    self.things.push(Thing {
                        x: o.x, z: o.z, lo: o.y - 1.0, hi: o.y + o.h, r: o.r, scale: 1.0, tree: None, person: false,
                    });
                }
            });
            a += 14.0;
        }
        let mut cells = HashSet::new();
        let mut a = from;
        while a <= to {
            let l = self.at(a);
            let h = (R / CELL).ceil() as i64;
            let c = ((s.x[l] as f64 - self.w.x0) / CELL).floor() as i64;
            let f = ((s.z[l] as f64 - self.w.z0) / CELL).floor() as i64;
            for z in f - h..=f + h {
                for x in c - h..=c + h {
                    if !cells.insert((x, z)) {
                        continue;
                    }
                    for i in self.w.cell(x, z) {
                        let d = s.trees.data[*i as usize].map(|v| v as f64);
                        let k = s.trees.kind[*i as usize] as usize;
                        let b = &self.w.kinds[k];
                        self.things.push(Thing {
                            x: d[0], z: d[2], lo: d[1] - 0.3, hi: d[1] + b.h * d[3], r: b.max * d[3], scale: d[3],
                            tree: Some(k), person: false,
                        });
                    }
                }
            }
            a += CELL * 0.7;
        }
        for p in &s.people {
            let mut a = from;
            while a <= to {
                let l = self.at(a);
                if (p.x - s.x[l] as f64).powi(2) + (p.z - s.z[l] as f64).powi(2) < 900.0 {
                    self.things.push(Thing {
                        x: p.x, z: p.z, lo: p.y - 0.5, hi: p.y + 1.85, r: 0.34, scale: 0.34, tree: None, person: true,
                    });
                    break;
                }
                a += 12.0;
            }
        }
    }
    /// Room for a camera.
    fn free(&self, p: [f64; 3], n: f64) -> bool {
        self.things.iter().all(|t| {
            if p[1] > t.hi + 0.35 || p[1] < t.lo - 0.4 {
                return true;
            }
            let f = clamp((p[1] - t.lo) / (t.hi - t.lo), 0.0, 1.0);
            let u = match t.tree {
                Some(k) => {
                    let k = &self.w.kinds[k];
                    f64::max(k.wide(f) * t.scale + 0.35, k.r * t.scale + n)
                }
                None => t.r + if t.person { 0.85 } else { n },
            };
            (t.x - p[0]).powi(2) + (t.z - p[2]).powi(2) >= u * u
        })
    }
    /// How much of the picture something close by takes up.
    fn in_lens(&self, p: [f64; 3], from: f64, to: f64) -> f64 {
        let s = self.s;
        let mut most = 0.0;
        for t in self.things.iter().filter(|t| p[1] <= t.hi && p[1] >= t.lo) {
            let (u, w) = (t.x - p[0], t.z - p[2]);
            let g = hypot2(u, w);
            if !(0.1..=9.0).contains(&g) {
                continue;
            }
            let v = t.tree.map_or(t.r, |k| self.w.kinds[k].r * t.scale) / g;
            let mut x = from;
            while v > most && x <= to {
                let b = self.at(x);
                let (y, z) = (s.x[b] as f64 - p[0], s.z[b] as f64 - p[2]);
                let d = hypot2(y, z);
                if d > g && u * y + w * z > 0.0 && (u * z - w * y).abs() / (d * g) < v + 0.02 {
                    most = v;
                }
                x += 3.0;
            }
        }
        most
    }
    fn sees(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        let (h, c, f) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let m = (h * h + f * f).max(1e-9);
        let u = m.sqrt();
        if !clear(self.s, a, b, f64::max(3.0, (u / 3.0).ceil()) as usize, 0.02) {
            return false;
        }
        self.things.iter().all(|t| {
            let (x, z) = (t.x - a[0], t.z - a[2]);
            let y = (x * h + z * f) / m;
            if !(0.01..=0.985).contains(&y) {
                return true;
            }
            let w = (x * f - z * h).abs() / u;
            let p = a[1] + c * y;
            if w > t.r || p > t.hi || p < t.lo {
                return true;
            }
            t.tree.is_some_and(|k| {
                let k = &self.w.kinds[k];
                w >= f64::max(k.r, k.wide((p - t.lo) / (t.hi - t.lo))) * t.scale
            })
        })
    }
}

fn dice(mut s: i32) -> impl FnMut() -> f64 {
    move || {
        s = s.wrapping_add(1831565813);
        let u = s as u32;
        let mut t = (u ^ (u >> 15)).wrapping_mul(1 | u);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4294967296.0
    }
}

struct Candidate {
    i: usize,
    side: f64,
    /// Distance from the edge of the road, and height above the ground.
    e: f64,
    up: f64,
    p: [f64; 3],
    rough: f64,
}

/// Finds places for cameras along the whole stage.
fn posts(s: &Stage, w: &Wood) -> Vec<Post> {
    let mut e = dice(9 + if s.reverse { 5 } else { 0 } + s.name.chars().count() as i32);
    let mut i = Scout { s, w, things: vec![] };
    let mut n: Vec<Post> = vec![];
    let u = s.n;
    let end = f64::min(u as f64 - 6.0, s.finish_s as f64 + 130.0);
    let feats = |k: FeatKind| s.feats.iter().filter(|f| f.kind == k).map(|f| f.i as f64).collect::<Vec<_>>();
    let (jumps, waters) = (feats(FeatKind::Jump), feats(FeatKind::Water));
    let mut crowd = vec![0.0f64; u];
    for p in &s.people {
        let c = s.project(p.x, p.z, None).0.round() as i64;
        for t in c - 14..=c + 14 {
            if (0..u as i64).contains(&t) {
                crowd[t as usize] += 1.0 / 12.0;
            }
        }
    }
    let road = |k: usize| [s.x[k] as f64, s.y[k] as f64, s.z[k] as f64];
    let mut b = f64::max(4.0, s.start_s as f64 - 30.0);
    let (mut side, mut up, mut edge) = (1.0, 0.0, 0.0);
    while b < end - 12.0 {
        i.around(b - 60.0, b + 210.0);
        let mut m: Vec<Candidate> = vec![];
        let len = 72.0 + 78.0 * e();
        let ahead = jumps.iter().chain(&waters).cloned().find(|n| n - 34.0 > b + 30.0 && n - 34.0 < b + len);
        let jump = jumps.iter().cloned().find(|n| n + 26.0 > b + 10.0 && n + 26.0 < b + 110.0);
        let water = waters.iter().cloned().find(|n| *n > b + 8.0 && *n < b + 100.0);
        let mut offs = vec![14.0, 26.0, 38.0, 50.0, 64.0, 78.0, 92.0];
        offs.extend(jump.iter().flat_map(|j| [j + 22.0 - b, j + 32.0 - b]));
        offs.extend(water.iter().flat_map(|j| [j + 9.0 - b, j + 14.0 - b]));
        for o in offs {
            let h = (b + o).round();
            if o < 6.0 || h > u as f64 - 4.0 {
                continue;
            }
            let h = h as usize;
            let c = road(h);
            for sd in [-1.0, 1.0] {
                for w in [2.0, 2.9, 4.0, 6.0, 9.0, 13.0] {
                    if w < 2.5 && s.k[h].abs() < 1.0 / 70.0 && !jump.is_some_and(|j| h as f64 > j) {
                        continue;
                    }
                    let y = sd * (s.hw[h] as f64 + w + e() * 0.5);
                    let (x, z) = (c[0] - s.tz[h] as f64 * y, c[2] + s.tx[h] as f64 * y);
                    let g: Ground = s.ground(x, z);
                    let (gs, gd) = s.project(x, z, Some(h as f64));
                    let hw = s.hw[i.at(gs)] as f64;
                    // Another piece of road runs here.
                    let other = (gd.abs() - y.abs()).abs() > 1.6 && gd.abs() < 90.0 && gd.abs() - hw < 1.6;
                    if other || g.ny < 0.55 || g.h < s.water + 0.25 {
                        continue;
                    }
                    for q in [1.05, 1.7, 2.7, 4.2, 5.8] {
                        let p = [x, g.h + q, z];
                        if p[1] < c[1] + 0.5 || p[1] > c[1] + 13.0 || !i.free(p, 0.55) {
                            continue;
                        }
                        let good = (-48..=108).step_by(12).filter(|t| {
                            let r = road(i.at(h as f64 + *t as f64));
                            let far = hypot2(r[0] - x, r[2] - z);
                            clear(s, p, [r[0], r[1] + 0.8, r[2]], f64::max(3.0, (far / 7.0).ceil()) as usize, 0.0)
                        });
                        let good = good.count() as f64;
                        if good > 4.0 {
                            m.push(Candidate { i: h, side: sd, e: w, up: q, p, rough: good + e() * 1.5 - w * 0.12 });
                        }
                    }
                }
            }
        }
        m.sort_by(|a, b| b.rough.total_cmp(&a.rough));
        let mut best: Option<(f64, usize, [f64; 2])> = None;
        for (at, n) in m.iter().take(90).enumerate() {
            let seen = |k: usize| {
                let c = road(k);
                let x = ((k >> 2) % 3) as f64 * 1.25 - 1.25;
                i.sees(n.p, [c[0] - s.tz[k] as f64 * x, c[1] + 0.85, c[2] + s.tx[k] as f64 * x])
            };
            let (mut q, mut k, mut gap, mut count) = (n.i, n.i, 0, 0.0);
            for c in (n.i..(u - 1).min(n.i + 130)).step_by(4) {
                if seen(c) {
                    (k, gap, count) = (c, 0, count + 1.0);
                } else {
                    gap += 1;
                    if gap > 2 {
                        break;
                    }
                }
            }
            gap = 0;
            let mut c = n.i;
            while c > n.i.saturating_sub(120) {
                if seen(c) {
                    (q, gap, count) = (c, 0, count + 1.0);
                } else {
                    gap += 1;
                    if gap > 2 {
                        break;
                    }
                }
                c = c.saturating_sub(4);
            }
            let (q, k) = (q as f64, k as f64);
            let holes = 1.0 - count / ((k - q) / 4.0 + 2.0);
            let len = f64::min(k - b, len);
            if len < 24.0 {
                continue;
            }
            let bend = s.k[n.i] as f64;
            let mut v = len * 0.75 + f64::min(50.0, n.i as f64 - q.max(b)) * 0.35 - f64::max(0.0, q - b) * 2.4 - holes * 110.0;
            if bend.abs() > 1.0 / 160.0 {
                v += if n.side == if bend > 0.0 { -1.0 } else { 1.0 } { 12.0 } else { 5.0 };
            }
            v += if n.side != side { 9.0 } else { 0.0 };
            v += if (n.up - up).abs() > 1.4 { 9.0 } else { 0.0 };
            v += if (n.e - edge).abs() > 1.4 { 5.0 } else { 0.0 };
            v += 9.0 * crowd[n.i].min(1.4);
            v -= if n.e > 7.0 { 6.0 } else { 0.0 };
            v += if n.up >= 1.4 { 0.0 } else if n.e < 2.5 { 3.0 } else { -9.0 };
            if jump.is_some_and(|j| (14.0..40.0).contains(&(n.i as f64 - j))) && n.up < 2.0 && n.e < 5.0 {
                v += 45.0;
            }
            if water.is_some_and(|j| (3.0..18.0).contains(&(n.i as f64 - j))) && n.up < 2.0 {
                v += 34.0;
            }
            v += if bend.abs() > 1.0 / 24.0 {
                if n.up > 3.5 { 26.0 } else { 0.0 }
            } else if n.up > 2.0 {
                -(n.up - 1.7) * 3.2
            } else {
                0.0
            };
            v += e() * 9.0;
            if best.is_none_or(|b| v > b.0) {
                let near = i.in_lens(n.p, q.max(b), k.min(b + len));
                if near > 0.035 {
                    v -= f64::min(150.0, (near - 0.035) * 1300.0);
                }
            }
            if best.is_none_or(|b| v > b.0) {
                best = Some((v, at, [q, k]));
            }
        }
        let Some((_, at, sees)) = best else {
            b += 24.0;
            if let Some(l) = n.last_mut() {
                l.to = b;
            }
            continue;
        };
        let c = &m[at];
        let ci = c.i as f64;
        let bend = s.k[c.i].abs() as f64;
        let kind = if jump.is_some_and(|j| ci > j && ci < j + 40.0) {
            Place::Jump
        } else if water.is_some_and(|j| (ci - j).abs() < 18.0) {
            Place::Water
        } else if bend > 1.0 / 24.0 {
            Place::Hairpin
        } else if bend > 1.0 / 110.0 {
            Place::Corner
        } else {
            Place::Straight
        };
        let to = sees[1].min(b + len).min(end).min(ahead.map_or(1e9, |t| t - 34.0));
        n.push(Post {
            at: c.p,
            from: b,
            to: f64::max(to, b + 20.0),
            sees,
            kind,
            frame: match kind {
                Place::Jump => 7.5,
                Place::Hairpin => 9.5,
                _ => (if c.e < 3.5 { 7.5 } else { 5.6 }) + e() * 3.2,
            },
            hand: if c.up > 4.0 { 0.35 } else { 0.6 + e() * 0.7 },
            zoom: e() >= 0.24,
            seed: e() * 100.0,
        });
        (side, up, edge) = (c.side, c.up, c.e);
        b = n.last().unwrap().to;
    }
    if let Some(l) = n.last_mut() {
        l.to = u as f64;
    }
    n
}

// ---- the director ----

#[derive(Clone, Debug)]
pub struct Cut {
    /// Seconds from the beginning.
    pub from: f64,
    pub to: f64,
    pub eye: Eye,
    post: Option<usize>,
    /// Direction for the helicopter.
    view: usize,
}

/// Chooses the camera for every moment of a drive.
fn direct(set: &Set, s: &Stage, tape: &Tape) -> Vec<Cut> {
    const C: f64 = 0.2;
    const LEAST: f64 = 2.4;
    let first = (tape.from() as f64 * STEP / C).ceil() as usize;
    let path = &tape.path[first.min(tape.path.len())..];
    let f = path.len();
    let end = tape.seconds();
    let posts = &set.posts;
    if f < 10 || posts.is_empty() {
        return vec![];
    }
    let when = |step: usize| (step as f64 - tape.from() as f64) * STEP;
    let bumps: Vec<(f64, bool)> = tape.bumps.iter().map(|b| (when(b.0), b.1)).collect();
    // Not a moment to cut.
    let calm = |k: f64| !bumps.iter().any(|z| k > z.0 - 1.3 && k < z.0 + if z.1 { 2.2 } else { 0.9 });
    let spot = |k: f64| &path[(k / C).round().clamp(0.0, f as f64 - 1.0) as usize];
    let mut r: Vec<Cut> = vec![];
    let mut k = 0;
    while k < f {
        let c = set.post(path[k].s);
        let mut d = k;
        while d < f && (set.post(path[d].s) == c || ((d - k) as f64) * C < 0.4) {
            d += 1;
        }
        r.push(Cut { from: k as f64 * C, to: end.min(d as f64 * C), eye: Eye::Trackside, post: Some(c), view: 0 });
        k = d;
    }
    r.last_mut().unwrap().to = end;
    let sees = |c: &Cut, t: f64| {
        let l = posts[c.post.unwrap()].sees;
        (l[0] - 6.0..=l[1] + 6.0).contains(&spot(t).s)
    };
    let mut k = 0;
    while k < r.len() {
        let z = r[k].clone();
        if z.to - z.from < LEAST && r.len() > 1 {
            if k > 0 && (k + 1 == r.len() || sees(&r[k - 1], z.to)) {
                r[k - 1].to = z.to;
                r.remove(k);
                continue;
            } else if k + 1 < r.len() && (sees(&r[k + 1], z.from) || z.to - z.from < 1.2) {
                r[k + 1].from = z.from;
                r.remove(k);
                continue;
            }
        }
        k += 1;
    }
    for k in 1..r.len() {
        let mut z = r[k].from;
        for _ in 0..20 {
            if calm(z) || z >= r[k].to - 1.2 {
                break;
            }
            z += 0.2;
        }
        if calm(z) {
            (r[k - 1].to, r[k].from) = (z, z);
        }
    }
    use Eye::*;
    const TURNS: [Eye; 10] = [Cockpit, Helicopter, Drone, Wheel, Lead, Helicopter, Rear, Cockpit, Drone, Bonnet];
    let (mut turn, mut since) = (0, 1);
    let quiet = |c: &Cut| {
        let mut z = c.from + 0.2;
        while z < c.to {
            if bumps.iter().any(|d| d.1 && (d.0 - z).abs() < 1.5) || spot(z).speed < 9.0 {
                return false;
            }
            z += 0.4;
        }
        true
    };
    let mut k = 1;
    while k + 1 < r.len() {
        let i = k;
        k += 1;
        since += 1;
        let kind = posts[r[i].post.unwrap()].kind;
        if since < 4 || [Place::Jump, Place::Water, Place::Hairpin].contains(&kind) || !quiet(&r[i]) {
            continue;
        }
        if TURNS[turn % 10] == Helicopter {
            let (open, view) = set.aloft(s, spot(r[i].from).s, spot(r[i].to.max(r[i].from + 6.5)).s);
            if open < 0.93 {
                if since < 9 {
                    continue;
                }
                turn += 1;
            }
            r[i].view = view;
        }
        r[i].eye = TURNS[turn % 10];
        turn += 1;
        since = 0;
        let long = match r[i].eye {
            Helicopter => 5.5,
            Wheel | Rear => 2.8,
            _ => 4.0,
        };
        if r[i].to - r[i].from < long && i + 2 < r.len() && quiet(&r[i + 1]) {
            let a = r[i + 1].to.min(r[i].from + long + 1.0);
            if r[i + 1].to - a < LEAST {
                r[i].to = r[i + 1].to;
                r.remove(i + 1);
            } else {
                (r[i].to, r[i + 1].from) = (a, a);
            }
        }
        r[i].post = None;
    }
    // Trees hide the car for too long.
    for c in r.iter_mut().filter(|c| c.eye == Trackside && c.to - c.from > 1.5) {
        let p = &posts[c.post.unwrap()];
        let n = ((c.to - c.from) / C) as usize;
        let open = (0..n).filter(|k| {
            let q = spot(c.from + *k as f64 * C).p;
            set.wood.open(s, p.at, [q[0], q[1] + 0.9, q[2]], 1.0, 0.0)
        });
        if (open.count() as f64) < 0.72 * n as f64 {
            (c.eye, c.post) = (Drone, None);
        }
    }
    r
}

/// Directions for the helicopter: heights, and turns from behind the car.
const STEEP: [f64; 6] = [0.64, 0.82, 1.0, 1.18, 1.34, 1.47];
const SIDE: [f64; 3] = [0.0, -0.55, 0.55];
const ALOFT: f64 = 54.0;

/// What cameras need to know of a stage.
pub struct Set {
    wood: Wood,
    pub posts: Vec<Post>,
    /// A smooth line along the road, and its direction.
    line: [Vec<f64>; 4],
}
impl Set {
    pub fn new(s: &Stage) -> Set {
        let blur = |v: &[f64], w: i64| -> Vec<f64> {
            let n = v.len() as i64;
            let at = |i: i64| v[i.clamp(0, n - 1) as usize];
            let mut sum: f64 = (-w..=w).map(at).sum();
            (0..n)
                .map(|i| {
                    let o = sum / (2 * w + 1) as f64;
                    sum += at(i + w + 1) - at(i - w);
                    o
                })
                .collect()
        };
        let twice = |v: Vec<f64>, w: i64| blur(&blur(&v, w), w);
        let own = |v: &[f32]| v.iter().map(|x| *x as f64).collect::<Vec<_>>();
        let mut dir: Vec<f64> = s.tx.iter().zip(&s.tz).map(|(x, z)| (*x as f64).atan2(*z as f64)).collect();
        for i in 1..dir.len() {
            dir[i] = dir[i - 1] + wrap(dir[i] - dir[i - 1]);
        }
        let line = [twice(own(&s.x), 5), twice(own(&s.y), 9), twice(own(&s.z), 5), twice(dir, 16)];
        let wood = Wood::new(s);
        let posts = posts(s, &wood);
        Set { wood, posts, line }
    }
    pub fn direct(&self, s: &Stage, t: &Tape) -> Vec<Cut> {
        direct(self, s, t)
    }
    /// The camera for this part of the road.
    fn post(&self, s: f64) -> usize {
        self.posts.partition_point(|p| p.from <= s).max(1) - 1
    }
    fn along(&self, k: usize, s: f64) -> f64 {
        let v = &self.line[k];
        let s = clamp(s, 0.0, v.len() as f64 - 1.001);
        let i = s as usize;
        lerp(v[i], v[i + 1], s - i as f64)
    }
    /// Whether a helicopter in this direction sees this place on the road.
    fn from_above(&self, st: &Stage, s: f64, steep: f64, turn: f64, wide: bool) -> bool {
        let at = |v: &[f32]| {
            let c = clamp(s, 0.0, v.len() as f64 - 1.001);
            lerp(v[c as usize] as f64, v[c as usize + 1] as f64, c.fract())
        };
        let to = [at(&st.x), at(&st.y) + 0.9, at(&st.z)];
        let a = self.along(3, s + 10.0) + turn;
        let far = steep.cos() * ALOFT;
        let (x, z) = (to[0] - a.sin() * far, to[2] - a.cos() * far);
        let from = [x, f64::max(to[1] + ALOFT * steep.sin(), st.terr(x, z) + 33.0), z];
        clear(st, from, to, 12, 0.0)
            && self.wood.open(st, from, to, if wide { 1.15 } else { 1.0 }, if wide { 1.7 } else { 0.3 })
    }
    /// The best direction for a piece of road, and how much of it is seen.
    fn aloft(&self, st: &Stage, from: f64, to: f64) -> (f64, usize) {
        let mut best = (0.0, 0);
        for i in 0..18 {
            let (mut n, mut seen, mut s) = (0.0, 0.0, from);
            while s <= to {
                n += 1.0;
                seen += self.from_above(st, s, STEEP[i % 6], SIDE[i / 6], true) as u8 as f64;
                s += 7.0;
            }
            let v = seen / f64::max(n, 1.0) - i as f64 * 0.002;
            if v > best.0 {
                best = (v, i);
            }
        }
        best
    }
}

fn sway(s: f64, t: f64) -> f64 {
    0.5 * (s * 0.83 + t * 1.7).sin()
        + 0.3 * (s * 1.93 + t * 3.1 + 1.0).sin()
        + 0.16 * (s * 4.1 + t * 5.3 + 2.0).sin()
        + 0.08 * (s * 8.7 + t * 7.9 + 4.0).sin()
}

/// What the hands do to a flying camera; each from −1 to 1, looks in radians.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fly {
    pub ahead: f64,
    pub right: f64,
    pub up: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    /// Metres a second.
    pub speed: f64,
}
/// The flying camera.
#[derive(Clone, Copy, Debug, Default)]
pub struct Free {
    pub p: [f64; 3],
    v: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub fov: f64,
}
impl Free {
    pub fn at(v: &View) -> Free {
        let f = v.axes.z_axis;
        Free {
            p: v.pos.to_array().map(|x| x as f64),
            yaw: (f.x as f64).atan2(f.z as f64),
            pitch: (f.y as f64).clamp(-1.0, 1.0).asin(),
            fov: (v.fov as f64).to_degrees(),
            ..Free::default()
        }
    }
    pub fn view(&self) -> View {
        level(self.p.into(), self.yaw, self.pitch, self.roll, self.fov, 0.1)
    }
    pub fn fly(&mut self, st: &Stage, h: &Fly, dt: f64) {
        self.yaw = wrap(self.yaw + h.yaw);
        self.pitch = clamp(self.pitch + h.pitch, -1.5, 1.5);
        self.fov = clamp(self.fov * (h.zoom).exp(), 6.0, 80.0);
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        let k = 1.0 - (-9.0 * dt).exp();
        let want = [sy * cp * h.ahead - cy * h.right, sp * h.ahead + h.up, cy * cp * h.ahead + sy * h.right];
        for i in 0..3 {
            self.v[i] += (want[i] * h.speed - self.v[i]) * k;
            self.p[i] += self.v[i] * dt;
        }
        let low = land(st, self.p[0], self.p[2]) + 0.28;
        if self.p[1] < low {
            self.p[1] = low;
            self.v[1] = self.v[1].max(0.0);
        }
        [self.p[0], self.p[2]] = beside(st, self.p, 0.3);
    }
}
fn land(s: &Stage, x: f64, z: f64) -> f64 {
    s.ground(x, z).h.max(s.water)
}
/// The same place, moved out of a tree or post it is in.
fn beside(s: &Stage, p: [f64; 3], room: f64) -> [f64; 2] {
    let mut hit = None;
    let mut least = room;
    s.solids_near(p[0], p[2], room, |_, o| {
        let d = hypot2(o.x - p[0], o.z - p[2]) - o.r;
        if o.y + o.h >= p[1] - 0.35 && o.y <= p[1] + 0.6 && d < least {
            least = d;
            hit = Some((o.x, o.z, o.r));
        }
    });
    let Some((x, z, r)) = hit else { return [p[0], p[2]] };
    let (a, b) = (p[0] - x, p[2] - z);
    let k = (r + room) / hypot2(a, b).max(1e-6);
    [x + a * k, z + b * k]
}

/// The cameraman: follows the car with whatever camera is asked for.
pub struct Film {
    pub set: Set,
    pub cuts: Vec<Cut>,
    cam: Camera,
    eye: Eye,
    cut: Option<usize>,
    post: Option<usize>,
    fresh: bool,
    side: f64,
    time: f64,
    yaw: Spring,
    pitch: Spring,
    zoom: Spring,
    focus: Spring,
    s: Spring,
    d: Spring,
    f_yaw: Spring,
    f_pitch: Spring,
    roll: Spring,
    lift: Spring,
    x: Spring,
    y: Spring,
    z: Spring,
    dir: Spring,
    steep: Spring,
    fov: Spring,
    /// Of the helicopter: the direction it is going to, and the search for a better one.
    want: f64,
    off: f64,
    look: usize,
    best: (f64, usize),
}

struct Car {
    p: [f64; 3],
    v: [f64; 3],
    vh: f64,
    s: f64,
    d: f64,
}

impl Film {
    pub fn new(set: Set) -> Film {
        let k = Spring::new;
        Film {
            set,
            cuts: vec![],
            cam: Camera::new(Mode::Chase),
            eye: Eye::Director,
            cut: None,
            post: None,
            fresh: true,
            side: 1.0,
            time: 0.0,
            yaw: k(8.0, 0.68),
            pitch: k(8.0, 0.75),
            zoom: k(3.0, 1.0),
            focus: k(5.0, 1.0),
            s: k(2.2, 1.0),
            d: k(1.6, 1.0),
            f_yaw: k(5.5, 0.9),
            f_pitch: k(5.0, 0.9),
            roll: k(2.4, 1.0),
            lift: k(6.0, 1.0),
            x: k(1.1, 1.0),
            y: k(1.2, 1.0),
            z: k(1.1, 1.0),
            dir: k(0.9, 1.0),
            steep: k(1.1, 1.0),
            fov: k(1.5, 1.0),
            want: 0.75,
            off: 0.0,
            look: 0,
            best: (9.0, 0),
        }
    }
    /// The next picture is not a continuation of the last.
    pub fn cut(&mut self) {
        self.fresh = true;
        self.cut = None;
        self.post = None;
    }
    /// What kind of place the sound is heard from.
    pub fn ear(&self) -> Mode {
        match self.eye {
            Eye::Cockpit => Mode::Cockpit,
            Eye::Bonnet => Mode::Bonnet,
            _ => Mode::Chase,
        }
    }

    /// The picture at `at` seconds into the drive, `dt` after the last.
    pub fn view(&mut self, st: &Stage, v: &Vehicle, s: f64, eye: Eye, at: f64, dt: f64) -> (View, Option<Lens>) {
        let (_, d) = st.project(v.pos[0], v.pos[2], Some(s));
        let l = Car { p: v.pos, v: v.vel, vh: hypot2(v.vel[0], v.vel[2]), s, d };
        self.time += dt;
        let mut now = if eye == Eye::Mine { Eye::Chase } else { eye };
        let mut post = None;
        let mut hold = None;
        if eye == Eye::Director {
            now = Eye::Trackside;
            if !self.cuts.is_empty() {
                let i = self.cuts.partition_point(|c| c.from <= at).max(1) - 1;
                let c = &self.cuts[i];
                (now, post) = (c.eye, c.post);
                hold = (now == Eye::Helicopter).then_some(c.view);
                if self.cut != Some(i) {
                    self.cut = Some(i);
                    self.side = if i % 2 == 1 { 1.0 } else { -1.0 };
                    self.fresh = true;
                }
            }
        }
        if now != self.eye {
            self.eye = now;
            self.fresh = true;
            self.post = None;
        }
        if self.fresh {
            self.cam.cut();
        }
        let out = match now {
            Eye::Trackside if !self.set.posts.is_empty() => self.trackside(&l, post, dt),
            Eye::Helicopter => self.helicopter(st, &l, hold, dt),
            Eye::Drone => (self.beside_road(st, &l, false, dt), None),
            Eye::Lead => (self.beside_road(st, &l, l.s < self.set.line[0].len() as f64 - 26.0, dt), None),
            _ => {
                self.cam.mode = match now {
                    Eye::Cockpit => Mode::Cockpit,
                    Eye::Bonnet => Mode::Bonnet,
                    Eye::Wheel => if self.side > 0.0 { Mode::WheelLeft } else { Mode::WheelRight },
                    Eye::Rear => Mode::Rear,
                    _ => Mode::Chase,
                };
                (self.cam.update(st, v, dt), None)
            }
        };
        self.fresh = false;
        out
    }

    fn trackside(&mut self, l: &Car, post: Option<usize>, dt: f64) -> (View, Option<Lens>) {
        let i = post.unwrap_or_else(|| match self.post {
            Some(i) if l.s >= self.set.posts[i].from - 4.0 && l.s < self.set.posts[i].to => i,
            _ => self.set.post(l.s),
        });
        let c = &self.set.posts[i];
        if self.post != Some(i) {
            self.post = Some(i);
            self.fresh = true;
        }
        let w = l.v;
        let k = f64::min(0.11, c.frame * 0.17 / l.vh.max(1.0));
        let (x, y, z) = (l.p[0] + w[0] * k - c.at[0], l.p[1] + 0.62 - c.at[1], l.p[2] + w[2] * k - c.at[2]);
        let sq = x * x + z * z;
        let flat = sq.sqrt();
        let far = (sq + y * y).sqrt();
        let (yaw, pitch) = (x.atan2(z), y.atan2(flat));
        // How fast the car goes through the picture.
        let ty = (z * w[0] - x * w[2]) / sq.max(4.0);
        let tp = (w[1] * flat - y * (x * w[0] + z * w[2]) / flat.max(1.0)) / (far * far).max(4.0);
        let near = (1..5).fold(far, |m, i| {
            let t = i as f64 * 0.08;
            let (a, b) = (x + w[0] * t, z + w[2] * t);
            m.min((a * a + b * b + y * y).sqrt())
        });
        let reach = if c.zoom { near } else { f64::max(3.0, f64::min(near * 2.4, near.sqrt() * 26f64.sqrt())) };
        let fov = clamp((2.0 * (c.frame / 2.0 / reach).atan()).to_degrees(), 6.0, 45.0).ln();
        if self.fresh {
            self.yaw.start(yaw - ty * 0.03, ty * 0.9);
            self.pitch.start(pitch, tp * 0.9);
            self.zoom.set(fov);
            self.focus.set(far.ln());
        }
        let pe = self.zoom.x.exp().to_radians();
        self.yaw.w = lerp(6.0, 13.0, smooth(0.1, 2.0, ty.abs()));
        self.yaw.chase(self.yaw.x + wrap(yaw - self.yaw.x), dt, ty * 0.93);
        self.pitch.chase(pitch, dt, tp * 0.93);
        self.zoom.w = if fov > self.zoom.x { 6.5 } else { 1.7 };
        self.zoom.to(fov, dt);
        // Never lose the car.
        let hold = |s: &mut Spring, off: f64, most: f64, rate: f64| {
            if off.abs() > most {
                s.x += off.signum() * most - off;
                if (s.v - rate).signum() == off.signum() {
                    s.v = rate;
                }
            }
        };
        let off = wrap(self.yaw.x - yaw);
        hold(&mut self.yaw, off, pe * 0.34, ty);
        let off = self.pitch.x - pitch;
        hold(&mut self.pitch, off, pe * 0.22, tp);
        self.focus.to(far.ln(), dt);
        let (t, q, hand) = (self.time, c.seed, c.hand);
        let me = hand * pe;
        let rumble = (1.0 - smooth(5.0, 16.0, far)) * smooth(8.0, 30.0, l.vh) * 0.0016;
        let view = level(
            [c.at[0] + sway(t * 0.7, q) * 0.012 * hand, c.at[1] + sway(t * 0.8, q + 3.0) * 0.01 * hand, c.at[2]].into(),
            self.yaw.x + sway(t * 1.1, q + 7.0) * 0.016 * me + rumble * (t * 71.0 + q).sin(),
            self.pitch.x + pe * 0.03 + sway(t * 1.25, q + 11.0) * 0.014 * me + rumble * (t * 83.0 + q).sin(),
            sway(t * 0.5, q + 5.0) * 0.01 * hand,
            self.zoom.x.exp(),
            0.3,
        );
        (view, Some(Lens { focus: self.focus.x.exp() as f32, fstop: 4.0, fine: false }))
    }

    /// A drone behind the car, or a camera car in front of it.
    fn beside_road(&mut self, st: &Stage, l: &Car, lead: bool, dt: f64) -> View {
        let t = self.time;
        let dir = self.set.along(3, l.s);
        let way = if l.vh > 1.0 && l.v[0] * dir.sin() + l.v[2] * dir.cos() < 0.0 { -1.0 } else { 1.0 };
        let back = if lead { -(8.5 + 1.8 * (t * 0.31).sin()) } else { 8.2 + 2.0 * (t * 0.27 + 1.0).sin() };
        let (want, speed) = (l.s - back, l.vh * way);
        if self.fresh || (self.s.x - want).abs() > 60.0 {
            self.s.start(want, speed);
            self.d.set(l.d * 0.5);
            self.lift.set(0.0);
            self.roll.set(0.0);
        }
        self.s.chase(want, dt, speed);
        self.d.to(clamp(l.d * 0.55, -2.2, 2.2), dt);
        let s = self.s.x;
        let a = self.set.along(3, s);
        let mut x = self.set.along(0, s) - a.cos() * self.d.x;
        let mut z = self.set.along(2, s) + a.sin() * self.d.x;
        let mut y = self.set.along(1, s) + if lead { 1.7 } else { 2.9 } + 0.7 * (t * 0.37).sin();
        let mut need = f64::max(0.0, land(st, x, z) + 1.1 - y);
        for k in 1..4 {
            let k = k as f64 / 4.0;
            let g = land(st, lerp(x, l.p[0], k), lerp(z, l.p[2], k)) + 0.5;
            need = need.max((g - lerp(y, l.p[1] + 1.0, k)) / (1.0 - k));
        }
        self.lift.w = 6.0;
        y += self.lift.to(need, dt).max(0.0);
        y = y.max(land(st, x, z) + 0.7);
        let (a, b, h) = (l.p[0] - x, l.p[2] - z, l.p[1] + 0.8 - y);
        let (yaw, pitch) = (a.atan2(b), h.atan2(hypot2(a, b).max(1.0)));
        if self.fresh {
            self.f_yaw.set(yaw);
            self.f_pitch.set(pitch);
        }
        self.f_yaw.turn(yaw, dt);
        self.f_pitch.to(pitch, dt);
        let bend = st.k[clamp((s + 6.0).round(), 0.0, st.n as f64 - 1.0) as usize] as f64;
        let roll = clamp(-bend * l.vh * l.vh * 0.035, -0.26, 0.26) * if lead { -0.5 } else { 1.0 };
        self.roll.to(roll, dt);
        let off = wrap(self.f_yaw.x - yaw);
        if off.abs() > 0.24 {
            self.f_yaw.x = yaw + off.signum() * 0.24;
        }
        [x, z] = beside(st, [x, y, z], 0.5);
        level([x, y, z].into(), self.f_yaw.x, self.f_pitch.x + 0.05, self.roll.x, if lead { 40.0 } else { 52.0 }, 0.2)
    }

    /// Tries one of the directions for the helicopter.
    fn rate(&mut self, st: &Stage, l: &Car, i: usize) {
        let (a, b) = (STEEP[i % 6], SIDE[i / 6]);
        let mut c = b.abs() * 0.1 + a * 0.12;
        if !self.fresh {
            c += (a - self.want).abs() * 0.9 + (b - self.off).abs() * 0.35;
        }
        let drift = self.drift();
        for w in 0..5 {
            let s = l.s + l.vh * w as f64 * 0.9;
            if !self.set.from_above(st, s, a, b + drift, true) {
                c += if self.set.from_above(st, s, a, b + drift, false) { 0.4 } else { 0.5 };
            }
        }
        if c < self.best.0 {
            self.best = (c, i);
        }
    }
    fn drift(&self) -> f64 {
        0.12 * (self.time * 0.11 + self.side).sin()
    }

    fn helicopter(&mut self, st: &Stage, l: &Car, hold: Option<usize>, dt: f64) -> (View, Option<Lens>) {
        let dir = self.set.along(3, l.s + 10.0) + self.drift();
        if self.fresh {
            self.best = (9.0, hold.unwrap_or(0));
            self.off = 0.0;
            if hold.is_none() {
                (0..18).for_each(|i| self.rate(st, l, i));
            }
            (self.want, self.off) = (STEEP[self.best.1 % 6], SIDE[self.best.1 / 6]);
            (self.look, self.best.0) = (0, 9.0);
            self.x.start(l.p[0], l.v[0]);
            self.y.start(l.p[1], l.v[1]);
            self.z.start(l.p[2], l.v[2]);
            self.dir.set(dir + self.off);
            self.steep.set(self.want);
            self.fov.set(17.0);
        }
        self.x.chase(l.p[0], dt, l.v[0]);
        self.y.chase(l.p[1], dt, l.v[1]);
        self.z.chase(l.p[2], dt, l.v[2]);
        self.dir.turn(dir + self.off, dt);
        if dt > 0.0 && hold.is_none() {
            self.rate(st, l, self.look);
            self.look += 1;
            if self.look == 18 {
                (self.want, self.off) = (STEEP[self.best.1 % 6], SIDE[self.best.1 / 6]);
                (self.look, self.best.0) = (0, 9.0);
            }
        }
        let t = self.time;
        let up = self.steep.to(self.want, dt);
        let flat = up.cos() * ALOFT;
        let (x, z) = (self.x.x - self.dir.x.sin() * flat, self.z.x - self.dir.x.cos() * flat);
        let mut y = self.y.x + ALOFT * up.sin() + sway(t * 0.4, 3.0) * 0.5;
        let g = land(st, x, z);
        let high = [1.2, 2.4].iter().fold(g, |m, k| m.max(land(st, x + l.v[0] * k, z + l.v[2] * k)));
        let need = f64::max(0.0, high + 33.0 - y);
        if self.fresh {
            self.lift.set(need);
        }
        self.lift.w = 1.6;
        y = (y + self.lift.to(need, dt)).max(g + 29.0);
        let (a, h, b) = (l.p[0] - x, l.p[1] + 0.5 - y, l.p[2] - z);
        let view = level(
            [x, y, z].into(),
            a.atan2(b) + sway(t * 0.9, 2.0) * 0.006,
            h.atan2(hypot2(a, b)) + sway(t, 6.0) * 0.005 + 0.012,
            sway(t * 0.3, 8.0) * 0.03,
            self.fov.to(17.0 + 4.0 * (t * 0.2).sin(), dt),
            1.0,
        );
        (view, Some(Lens { focus: ALOFT as f32, fstop: 8.0, fine: false }))
    }
}

// ---- photographs ----

/// A row of the photo page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
    Lens,
    Focus,
    Aperture,
    Exposure,
    Tilt,
}
const STOPS: [f64; 8] = [1.4, 2.0, 2.8, 4.0, 5.6, 8.0, 11.0, 16.0];
/// How the camera is set for a photograph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Photo {
    /// Millimetres.
    pub lens: f64,
    /// None: on the car. 100 metres and more is as far as can be.
    pub focus: Option<f64>,
    pub stop: f64,
    pub exposure: f64,
    /// Degrees.
    pub tilt: f64,
}
impl Default for Photo {
    fn default() -> Photo {
        Photo { lens: 50.0, focus: None, stop: 5.6, exposure: 0.0, tilt: 0.0 }
    }
}
impl Photo {
    /// With the view a camera has now.
    pub fn with(fov: f64) -> Photo {
        let lens = FILM as f64 * 500.0 / (fov.to_radians() / 2.0).tan();
        Photo { lens: lens.round().clamp(14.0, 200.0), ..Photo::default() }
    }
    pub fn fov(&self) -> f64 {
        (2.0 * (FILM as f64 * 500.0 / self.lens).atan()).to_degrees()
    }
    pub fn turn(&mut self, d: Dial, by: i32, auto: f64) {
        let to = |v: f64, step: f64, lo: f64, hi: f64| (((v + by as f64 * step) * 100.0).round() / 100.0).clamp(lo, hi);
        // The smaller step below a limit counts when going down from it.
        let less = |v: f64| if by < 0 { v - 0.001 } else { v };
        match d {
            Dial::Lens => {
                let l = less(self.lens);
                self.lens = to(self.lens, if l < 35.0 { 2.0 } else if l < 85.0 { 5.0 } else { 15.0 }, 14.0, 200.0);
            }
            Dial::Focus => {
                let v = self.focus.unwrap_or((auto * 2.0).round() / 2.0).min(100.0);
                let l = less(v);
                let step = if l < 3.0 { 0.25 } else if l < 10.0 { 0.5 } else if l < 30.0 { 2.0 } else { 10.0 };
                self.focus = Some(to(v, step, 0.5, 100.0));
            }
            Dial::Aperture => {
                let i = STOPS.iter().position(|s| *s >= self.stop).unwrap_or(4) as i32;
                self.stop = STOPS[(i + by).clamp(0, 7) as usize];
            }
            Dial::Exposure => self.exposure = to(self.exposure, 0.5, -3.0, 3.0),
            Dial::Tilt => self.tilt = to(self.tilt, 1.0, -30.0, 30.0),
        }
    }
    pub fn show(&self, d: Dial) -> String {
        let sign = |v: f64| if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" };
        match d {
            Dial::Lens => format!("{:.0} mm", self.lens),
            Dial::Focus => match self.focus {
                None => "On the car".into(),
                Some(f) if f >= 100.0 => "Far".into(),
                Some(f) => format!("{f} m"),
            },
            Dial::Aperture => format!("f/{}", self.stop),
            Dial::Exposure => format!("{}{:.1}", sign(self.exposure), self.exposure.abs()),
            Dial::Tilt => format!("{}{:.0}°", sign(self.tilt), self.tilt.abs()),
        }
    }
    /// The lens for this view of the car.
    pub fn lens(&self, view: &View, car: [f64; 3], fine: bool) -> Lens {
        let focus = self.focus.unwrap_or_else(|| auto(view, car));
        Lens { focus: if focus >= 100.0 { 1e4 } else { focus as f32 }, fstop: self.stop as f32, fine }
    }
}
/// Distance to the side of the car that is nearest.
pub fn auto(view: &View, car: [f64; 3]) -> f64 {
    let to = Vec3::from(car.map(|x| x as f32)) + Vec3::Y * 0.6 - view.pos;
    let d = view.axes.z_axis.dot(to) as f64;
    if d > 0.6 { f64::max(0.6, d - 0.75 * smooth(1.0, 6.0, d)) } else { 12.0 }
}
