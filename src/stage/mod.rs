//! A rally stage: road, terrain, surfaces and everything placed along it.
pub mod homes;
pub mod noise;
pub mod notes;
pub mod pools;
pub mod roads;
pub mod scatter;
pub mod sides;
pub mod soil;

use crate::jsmath::*;
use noise::*;
use notes::Note;
use std::cell::Cell;
use std::collections::HashMap;

/// What the road is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Gravel,
    Snow,
    Tarmac,
}
impl Kind {
    /// The name under which tyres for it are kept.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Gravel => "forest",
            Kind::Snow => "snow",
            Kind::Tarmac => "tarmac",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Course {
    Forest,
    Snow,
    Real(&'static roads::Road),
}

impl Course {
    pub fn id(self) -> &'static str {
        match self {
            Course::Forest => "forest",
            Course::Snow => "snow",
            Course::Real(r) => r.id,
        }
    }
    pub fn named(id: &str) -> Option<Course> {
        match id {
            "forest" => Some(Course::Forest),
            "snow" => Some(Course::Snow),
            _ => crate::rally::find(id)?.road.as_ref().map(Course::Real),
        }
    }
    pub fn kind(self) -> Kind {
        match self {
            Course::Forest => Kind::Gravel,
            Course::Snow => Kind::Snow,
            Course::Real(r) => r.kind,
        }
    }
    /// Whether the road exists.
    pub fn is_real(self) -> bool {
        matches!(self, Course::Real(_))
    }
    fn def(self) -> CourseDef {
        match self {
            Course::Forest => FOREST,
            Course::Snow => SNOW,
            Course::Real(r) => CourseDef {
                name: r.name, size: r.data().size, gs: 2.5, hw: r.hw, water: -999.0, up: r.up, down: r.down,
                grade: r.grade, smooth: r.smooth,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeatKind {
    Jump,
    Water,
    Asphalt,
    Ice,
}

#[derive(Clone, Copy, Debug)]
pub struct Feat {
    pub i: usize,
    pub kind: FeatKind,
}

pub mod surf {
    pub const GRAVEL: u8 = 0;
    pub const LOOSE: u8 = 1;
    pub const GRASS: u8 = 2;
    pub const SNOW: u8 = 3;
    pub const ICE: u8 = 4;
    pub const DEEP_SNOW: u8 = 5;
    pub const ASPHALT: u8 = 6;
    pub const WATER: u8 = 7;
}

/// Grip and drag of each surface on the stages.
pub struct Surface {
    pub mu: f64,
    pub loose: f64,
    pub drag: f64,
    pub rough: f64,
    pub dust: f64,
}
const fn sf(mu: f64, loose: f64, drag: f64, rough: f64, dust: f64) -> Surface {
    Surface { mu, loose, drag, rough, dust }
}
pub const SURFACES: [Surface; 8] = [
    sf(0.84, 0.35, 0.01, 0.004, 1.0),
    sf(0.75, 0.9, 0.03, 0.01, 1.0),
    sf(0.52, 0.7, 0.06, 0.015, 0.2),
    sf(0.45, 0.3, 0.012, 0.003, 0.6),
    sf(0.26, 0.0, 0.002, 0.001, 0.1),
    sf(0.36, 1.0, 0.17, 0.01, 1.0),
    sf(0.96, 0.0, 0.0, 0.001, 0.05),
    sf(0.45, 0.8, 0.09, 0.008, 0.0),
];

struct CourseDef {
    name: &'static str,
    size: [f64; 2],
    gs: f64,
    hw: f64,
    water: f64,
    up: f64,
    down: f64,
    grade: f64,
    smooth: usize,
}
const FOREST: CourseDef = CourseDef {
    name: "Kaarnajoki", size: [3400.0; 2], gs: 2.5, hw: 3.35, water: -10.5, up: 0.75, down: 0.62, grade: 0.11, smooth: 10,
};
const SNOW: CourseDef = CourseDef {
    name: "Col de Sarvaz", size: [3400.0; 2], gs: 2.5, hw: 3.15, water: -999.0, up: 1.15, down: 1.05, grade: 0.125, smooth: 26,
};
const FOREST_SEED: u32 = 11;
#[rustfmt::skip]
const FOREST_GUIDE: [[f64; 2]; 31] = [
    [-1310., 1020.], [-1000., 1100.], [-560., 1130.], [-190., 1010.], [60., 1080.], [330., 860.],
    [120., 610.], [-210., 520.], [-520., 640.], [-820., 470.], [-1130., 380.], [-1190., 60.],
    [-960., -190.], [-1050., -480.], [-740., -640.], [-470., -430.], [-140., -470.], [120., -250.],
    [60., 60.], [330., 190.], [640., 60.], [860., 260.], [1130., 130.], [1190., -170.], [930., -330.],
    [980., -640.], [700., -830.], [360., -700.], [130., -900.], [-260., -930.], [-600., -1090.],
];
#[rustfmt::skip]
const SNOW_VERTS: [[f64; 3]; 55] = [
    [-1010., 1395., 0.], [-840., 1400., 160.], [-690., 1345., 90.], [-560., 1380., 60.], [-420., 1300., 42.],
    [-290., 1335., 55.], [-150., 1255., 60.], [0., 1290., 80.], [120., 1215., 36.], [235., 1240., 45.],
    [395., 1165., 12.], [250., 1085., 70.], [130., 1110., 50.], [10., 1035., 34.], [-110., 1060., 55.],
    [-290., 985., 11.5], [-150., 915., 60.], [-20., 945., 45.], [90., 870., 40.], [200., 885., 45.],
    [360., 795., 12.], [220., 735., 60.], [110., 755., 40.], [0., 680., 32.], [-130., 690., 60.],
    [-275., 610., 12.], [-120., 545., 80.], [20., 560., 60.], [150., 490., 45.], [270., 505., 40.],
    [395., 430., 28.], [420., 300., 70.], [360., 190., 45.], [430., 80., 38.], [395., -40., 60.],
    [290., -130., 45.], [240., -260., 90.], [310., -380., 32.], [250., -480., 40.], [130., -505., 50.],
    [60., -600., 17.], [180., -690., 40.], [330., -700., 55.], [470., -790., 13.], [330., -870., 60.],
    [190., -850., 45.], [70., -930., 34.], [-60., -920., 60.], [-190., -1010., 30.], [-170., -1120., 45.],
    [-290., -1210., 40.], [-430., -1190., 90.], [-560., -1260., 70.], [-720., -1240., 120.], [-900., -1290., 0.],
];

/// Terrain height before the road is cut into it.
fn natural(course: Course, s: f64, t: f64) -> f64 {
    match course {
        Course::Forest => {
            21.0 * fractal(s * 0.0021 + 3.1, t * 0.0021 + 8.4, 2)
                + 9.0 * gradient(s * 0.0062 + 40.0, t * 0.0062)
                + 3.4 * gradient(s * 0.0155, t * 0.0155 + 9.0)
                + 1.1 * fractal(s * 0.05, t * 0.05, 3)
        }
        Course::Snow => {
            let e = s + 110.0 * gradient(s * 0.0013 + 4.0, t * 0.0013 + 2.2);
            let i = t + 110.0 * gradient(s * 0.0013 + 41.0, t * 0.0013 + 17.0);
            let q = t / 1010.0;
            let n = 292.0 / (1.0 + q * q);
            let r = s + 46.0 * gradient(s * 0.0058, t * 0.0058 + 3.3) - 455.0;
            let o = smooth(0.0, 300.0, r)
                * (1.0
                    - smooth(
                        0.5,
                        1.25,
                        (t + 60.0 * gradient(s * 0.004 + 8.0, t * 0.004) - 150.0 - r * 0.1).abs()
                            / (215.0 + 0.45 * r.max(0.0)),
                    ));
            let a = ((e + 20.0).abs() - 380.0 - 0.75 * (t.abs() - 620.0).max(0.0)).max(0.0);
            let l = 330.0 * ((a * a) / (a * a + 560.0 * 560.0)) * (1.15 - 0.4 * clamp01(t.abs() / 1700.0));
            let h = ridged(e * 0.00155 + 9.0, i * 0.00155 + 2.0, 5) - 0.45;
            n + l + h * (34.0 + l * 0.75)
                + 7.0 * gradient(s * 0.009, t * 0.009)
                + 1.9 * fractal(s * 0.03, t * 0.03, 3)
                - o * (150.0 + l * 0.9 + 34.0 * gradient(s * 0.008, t * 0.008) + 60.0 * (h + 0.2))
        }
        Course::Real(r) => r.data().natural(s, t, r.kind == Kind::Snow),
    }
}

/// Element of a sampled road array: stored narrow, computed wide.
pub trait Sample: Copy {
    fn wide(self) -> f64;
    fn narrow(v: f64) -> Self;
}
impl Sample for f32 {
    fn wide(self) -> f64 {
        self as f64
    }
    fn narrow(v: f64) -> f32 {
        v as f32
    }
}
impl Sample for f64 {
    fn wide(self) -> f64 {
        self
    }
    fn narrow(v: f64) -> f64 {
        v
    }
}

/// Running mean over `2 * t + 1` samples, clamped at the ends.
pub fn box_blur<T: Sample>(s: &[T], t: usize) -> Vec<T> {
    let e = s.len();
    let mut n = 0.0;
    for r in -(t as isize)..=t as isize {
        n += s[r.clamp(0, e as isize - 1) as usize].wide();
    }
    let w = (2 * t + 1) as f64;
    (0..e)
        .map(|r| {
            let v = T::narrow(n / w);
            n += s[(e - 1).min(r + t + 1)].wide() - s[r.saturating_sub(t)].wide();
            v
        })
        .collect()
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Ground {
    pub h: f64,
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
    pub surf: u8,
    pub s: f64,
    pub d: f64,
    /// What else is in the ground.
    pub mix: soil::Mix,
}

/// An upright collision cylinder.
#[derive(Clone, Debug)]
pub struct Solid {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    pub h: f64,
    pub mass: f64,
    /// Work in joules that tears it out of the ground.
    pub hold: f64,
    pub kind: SolidKind,
    pub down: Cell<bool>,
}
impl Solid {
    /// How heavy it feels: a post in the ground is more than what it weighs.
    pub fn heft(&self) -> f64 {
        self.mass + self.hold / 250.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolidKind {
    /// Index into `Stage::items`.
    Prop(usize),
    Rock,
    /// Index into `Stage::trees`.
    Tree(usize),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub name: &'static str,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub scale: f64,
    pub stretch: Option<f64>,
    pub tilt: f64,
    pub down: Cell<bool>,
    pub solids: Vec<usize>,
}
#[derive(Clone, Debug)]
pub struct Person {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub variant: usize,
    pub phase: f64,
    pub scale: f64,
}
#[derive(Clone, Debug)]
pub struct Rock {
    pub name: &'static str,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub scale: f64,
}
#[derive(Clone, Default)]
pub struct Trees {
    /// x, y, z, scale, yaw.
    pub data: Vec<[f32; 5]>,
    pub kind: Vec<u8>,
    pub names: &'static [&'static str],
}

/// Where the road crosses water on a deck.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    /// Its middle: station and place, and the direction of the road there.
    pub at: usize,
    pub x: f64,
    pub z: f64,
    pub tx: f64,
    pub tz: f64,
    /// Half its length, and the height of the water.
    pub half: f64,
    pub water: f64,
}
impl Bridge {
    /// How far the stream goes on to both sides.
    pub const REACH: f64 = 84.0;
    /// Along the road from the middle of the stream, and along the stream.
    pub fn stream(&self, x: f64, z: f64) -> (f64, f64) {
        let (a, b) = (x - self.x, z - self.z);
        let q = -a * self.tz + b * self.tx;
        (a * self.tx + b * self.tz + self.bend(q), q)
    }
    /// It winds a little, but not under the road.
    pub fn bend(&self, q: f64) -> f64 {
        5.0 * sin(q * 0.06) * smooth(9.0, 34.0, q.abs())
    }
}

#[derive(Clone)]
pub struct Terrain {
    /// Points from west to east and from north to south.
    pub n: usize,
    pub nz: usize,
    pub gs: f64,
    pub x0: f64,
    pub z0: f64,
    pub h: Vec<f32>,
    /// Lowered under the road, for the visible mesh.
    pub hr: Vec<f32>,
    pub dist: Vec<f32>,
    pub near: Vec<i32>,
    /// Side roads: distance to their edge and what they are made of, see `sides`; empty where there are none.
    pub side: Vec<[u8; 2]>,
}

/// A copy has its own things knocked over.
#[derive(Clone)]
pub struct Stage {
    pub course: Course,
    pub name: &'static str,
    pub reverse: bool,
    /// Number of road stations, one per metre.
    pub n: usize,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub tx: Vec<f32>,
    pub tz: Vec<f32>,
    pub k: Vec<f32>,
    pub bank: Vec<f32>,
    pub hw: Vec<f32>,
    pub start_s: usize,
    pub finish_s: usize,
    pub splits: [usize; 3],
    pub notes: Vec<Note>,
    pub feats: Vec<Feat>,
    /// Public roads that leave at crossings.
    pub sides: Vec<roads::Side>,
    pub surf_c: Vec<u8>,
    pub wet: Vec<f32>,
    pub tar: Vec<f32>,
    /// Black asphalt with painted lines.
    pub lines: Vec<f32>,
    /// Whether it turns from road to road.
    pub joined: bool,
    pub ice: Vec<f32>,
    pub water: f64,
    /// West to east and north to south.
    pub size: [f64; 2],
    /// Height above the sea of what is 0 here.
    pub base: f64,
    pub terrain: Terrain,
    pub bridges: Vec<Bridge>,
    pub items: Vec<Item>,
    pub people: Vec<Person>,
    pub rocks: Vec<Rock>,
    pub trees: Trees,
    /// Circles kept free of trees: x, z, radius.
    pub clear: Vec<[f64; 3]>,
    pub solids: Vec<Solid>,
    pub soil: soil::Soil,
    pools: pools::Pools,
    rut: Vec<f32>,
    verge: Vec<[f32; 2]>,
    inner: f64,
    grid: HashMap<i32, Vec<u32>>,
}

const CELL: f64 = 8.0;
/// Beyond this distance from the road edge only the terrain grid counts.
pub const VERGE: f64 = 5.2;

fn cell_key(g: i64, p: i64) -> i32 {
    (g.wrapping_mul(73856093) as i32) ^ (p.wrapping_mul(19349663) as i32)
}

fn wander(s: &[[f64; 2]], seed: u32) -> Vec<[f64; 3]> {
    let mut e = Rng::new(seed);
    let mut i = vec![[s[0][0], s[0][1], 0.0]];
    let mut n = 1.0;
    for r in 0..s.len() - 1 {
        let (o, a) = (s[r], s[r + 1]);
        let l = hypot2(a[0] - o[0], a[1] - o[1]);
        let h = -(a[1] - o[1]) / l;
        let c = (a[0] - o[0]) / l;
        let mut f = 70.0 + e.next() * 60.0;
        if r == 0 {
            f = 190.0;
        }
        while f < l - 62.0 {
            let u = n * (8.0 + 34.0 * pow(e.next(), 1.25));
            n = if e.next() < 0.8 { -n } else { n };
            i.push([
                o[0] + (a[0] - o[0]) * f / l + h * u,
                o[1] + (a[1] - o[1]) * f / l + c * u,
                24.0 + 190.0 * pow(e.next(), 1.5),
            ]);
            f += 70.0 + e.next() * 105.0;
        }
        if r < s.len() - 2 {
            i.push([a[0], a[1], 17.0 + 80.0 * pow(e.next(), 1.35)]);
        }
    }
    let last = s[s.len() - 1];
    i.push([last[0], last[1], 0.0]);
    i
}

/// The line of a real road: its points already lie a metre apart.
fn follow(p: &[[f32; 2]]) -> Path {
    use std::f64::consts::PI;
    let last = p.len() - 1;
    let mut h: Vec<f64> = (0..p.len())
        .map(|i| {
            let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(last)]);
            atan2(b[0] as f64 - a[0] as f64, b[1] as f64 - a[1] as f64)
        })
        .collect();
    for i in 1..h.len() {
        while h[i] - h[i - 1] > PI {
            h[i] -= 2.0 * PI;
        }
        while h[i] - h[i - 1] < -PI {
            h[i] += 2.0 * PI;
        }
    }
    Path { x: p.iter().map(|v| v[0]).collect(), z: p.iter().map(|v| v[1]).collect(), h: box_blur(&box_blur(&h, 1), 1) }
}

struct Path {
    x: Vec<f32>,
    z: Vec<f32>,
    h: Vec<f64>,
}

/// Rounds the corners of a polyline and resamples it every metre.
fn trace(s: &[[f64; 3]]) -> Path {
    use std::f64::consts::PI;
    let mut e: Vec<f64> = Vec::new();
    let (mut i, mut n) = (s[0][0], s[0][1]);
    for u in 1..s.len() {
        let [p, g, m] = s[u];
        let d = hypot2(p - i, g - n);
        let v = atan2(p - i, g - n);
        let (mut x, mut b, mut y) = (0.0, 0.0, 0.0);
        if u < s.len() - 1 {
            let q = s[u + 1];
            let len = hypot2(q[0] - p, q[1] - g);
            let t = atan2(q[0] - p, q[1] - g);
            b = atan2(sin(t - v), cos(t - v));
            let tn = tan(f64::abs(b) / 2.0);
            let k = f64::min(d - 2.0, len * 0.52);
            x = f64::min(m * tn, k);
            y = if tn > 1e-4 { x / tn } else { 1e4 };
        }
        let mut q = 0.0;
        while q < d - x {
            e.push(v);
            q += 0.5;
        }
        let w = b.abs() * y;
        q = 0.0;
        while q < w {
            e.push(v + b * q / w);
            q += 0.5;
        }
        let t = v + b;
        i = p + sin(t) * x;
        n = g + cos(t) * x;
    }
    for u in 1..e.len() {
        while e[u] - e[u - 1] > PI {
            e[u] -= 2.0 * PI;
        }
    }
    for u in 1..e.len() {
        while e[u] - e[u - 1] < -PI {
            e[u] += 2.0 * PI;
        }
    }
    let mut r = e;
    for _ in 0..3 {
        r = box_blur(&r, 9);
    }
    let o = (r.len() - 1) / 2;
    let mut out = Path { x: vec![], z: vec![], h: vec![] };
    let (mut c, mut f) = (s[0][0], s[0][1]);
    for u in 0..o {
        out.x.push(c as f32);
        out.z.push(f as f32);
        out.h.push(r[2 * u]);
        for p in 0..2 {
            c += sin(r[2 * u + p]) * 0.5;
            f += cos(r[2 * u + p]) * 0.5;
        }
    }
    out
}

impl Stage {
    pub fn build(course: Course, reverse: bool, place: bool) -> Stage {
        let kind = course.kind();
        let snow = kind == Kind::Snow;
        let def = &course.def();
        let Path { mut x, mut z, mut h } = match course {
            Course::Forest => trace(&wander(&FOREST_GUIDE, FOREST_SEED)),
            Course::Snow => trace(&SNOW_VERTS),
            Course::Real(r) => follow(&r.data().line),
        };
        let o = x.len();
        let at = |i: isize| i.clamp(0, o as isize - 1) as usize;

        // Road height: follow the land, then limit the gradient.
        let mut c: Vec<f64> = (0..o).map(|g| natural(course, x[g] as f64, z[g] as f64)).collect();
        for _ in 0..3 {
            c = box_blur(&c, def.smooth);
        }
        if def.water > -900.0 {
            for v in &mut c {
                *v = v.max(def.water + 1.5);
            }
        }
        if let Course::Real(r) = course {
            for (i, v) in c.iter_mut().enumerate() {
                if let Some((y, _)) = r.data().lake(x[i] as f64, z[i] as f64) {
                    *v = v.max(y + 1.3);
                }
            }
        }
        {
            let (mut g, mut p) = (c.clone(), c.clone());
            for f in 1..o {
                g[f] = clamp(g[f], g[f - 1] - def.grade, g[f - 1] + def.grade);
            }
            for f in (0..o - 1).rev() {
                p[f] = clamp(p[f], p[f + 1] - def.grade, p[f + 1] + def.grade);
            }
            for f in 0..o {
                c[f] = (g[f] + p[f]) / 2.0;
            }
        }
        c = box_blur(&box_blur(&c, 7), 7);
        let mut f: Vec<f32> =
            (0..o as isize).map(|g| (-(h[at(g + 1)] - h[at(g - 1)]) / 2.0) as f32).collect();
        let abs: Vec<f32> = f.iter().map(|v| v.abs()).collect();
        let mut u = box_blur(&box_blur(&abs, 6), 6);

        // Jumps, ice, the ford and the village go where the road is straightest.
        let p = 60usize;
        let g = o - if snow { 190 } else { 170 };
        let mut v = vec![match kind { Kind::Gravel => surf::GRAVEL, Kind::Snow => surf::SNOW, Kind::Tarmac => surf::ASPHALT }; o];
        // Stages that turn from road to road: each part has its own width and surface.
        let mut wide = vec![def.hw; o];
        let mut lines = vec![matches!(course, Course::Real(r) if r.lines) as u8 as f32; o];
        let pieces: &[roads::Piece] = if let Course::Real(r) = course { &r.data().pieces } else { &[] };
        for (i, p) in pieces.iter().enumerate() {
            let part = p.s.min(o)..pieces.get(i + 1).map_or(o, |q| q.s.min(o));
            wide[part.clone()].fill(p.hw);
            lines[part.clone()].fill(p.lines as u8 as f32);
            v[part].fill(if p.paved { surf::ASPHALT } else { surf::GRAVEL });
        }
        if !pieces.is_empty() {
            wide = box_blur(&box_blur(&wide, 7), 7);
        }
        let mut feats: Vec<Feat> = Vec::new();
        let span = (g - p) as f64;
        let straight = |feats: &[Feat], frac: f64, before: usize, after: usize, apart: usize| -> usize {
            let want = p as f64 + span * frac;
            let (mut best, mut cost) = (0, 1e9);
            for s in (p + 160..g - 200).step_by(4) {
                if feats.iter().any(|n| n.i.abs_diff(s) < apart) {
                    continue;
                }
                let m = u[s.saturating_sub(before)..o.min(s + after)].iter().fold(0.0f64, |m, v| m.max(*v as f64));
                let k = m * 9e3 + (s as f64 - want).abs() * 0.22;
                if k < cost {
                    cost = k;
                    best = s;
                }
            }
            best
        };
        let ramp = |c: &mut [f64], f: usize, height: f64, run: isize, fall: f64| {
            for q in -run..=run {
                let i = f as isize + q;
                if i < 0 || i >= o as isize {
                    continue;
                }
                let r = run as f64;
                c[i as usize] += height
                    * if q <= 0 { pow((q as f64 + r) / r, 1.7) } else { 1.0 - smooth(0.0, fall, q as f64) };
            }
        };
        let slippery: &[f64] = match course {
            Course::Forest => &[],
            Course::Snow => &[0.1, 0.24, 0.38, 0.55, 0.66, 0.79, 0.91],
            Course::Real(r) => &r.ice,
        };
        if let Course::Real(r) = course {
            let (run, fall) = if snow { (40, 26.0) } else { (46, 30.0) };
            if let Some((i, height)) = r.crest {
                feats.push(Feat { i, kind: FeatKind::Jump });
                ramp(&mut c, i, height, run, fall);
            }
            for (at, height) in &r.jumps {
                let i = straight(&feats, *at, 80, 110, 240);
                feats.push(Feat { i, kind: FeatKind::Jump });
                ramp(&mut c, i, *height, run, fall);
            }
        }
        if snow || !slippery.is_empty() {
            for (at, height) in if course == Course::Snow { &[(0.18, 1.7), (0.45, 1.9), (0.86, 1.7)][..] } else { &[] } {
                let i = straight(&feats, *at, 44, 62, 170);
                feats.push(Feat { i, kind: FeatKind::Jump });
                ramp(&mut c, i, *height, 40, 26.0);
            }
            for at in slippery {
                let mut i = round(p as f64 + span * at);
                if kind == Kind::Tarmac {
                    // Not on a climb or in a hairpin: a car on summer tyres could not get up there.
                    let hard = |i: usize| {
                        let part = i - 45..(i + 45).min(o - 1);
                        let climb = part.clone().map(|q| (c[q + 1] - c[q]).abs()).fold(0.0, f64::max);
                        climb * 9.0 + part.map(|q| u[q] as f64).fold(0.0, f64::max) * 14.0
                    };
                    let near = (i as usize).saturating_sub(320).max(p + 60)..(i as usize + 320).min(g - 60);
                    let best = near.step_by(5).min_by(|a, b| hard(*a).total_cmp(&hard(*b)));
                    i = best.map_or(i, |b| b as f64);
                }
                let half = 22.0 + 14.0 * (value(at * 40.0, 3.0) + 1.0);
                feats.push(Feat { i: i as usize, kind: FeatKind::Ice });
                let mut q = -half;
                while q <= half {
                    if let Some(s) = v.get_mut(round(i + q) as usize) {
                        *s = 4;
                    }
                    q += 1.0;
                }
            }
        } else if course == Course::Forest {
            for (at, height) in [(0.2, 1.75), (0.47, 1.45), (0.71, 2.0), (0.9, 1.5)] {
                let i = straight(&feats, at, 90, 120, 170);
                feats.push(Feat { i, kind: FeatKind::Jump });
                ramp(&mut c, i, height, 46, 30.0);
            }
            let i = straight(&feats, 0.6, 40, 40, 170);
            feats.push(Feat { i, kind: FeatKind::Water });
            for q in -30isize..=30 {
                c[(i as isize + q) as usize] -= 0.75 * (1.0 - smooth(6.0, 30.0, q.abs() as f64));
            }
            let i = straight(&feats, 0.36, 60, 60, 260);
            feats.push(Feat { i, kind: FeatKind::Asphalt });
            for q in i - 95..=i + 95 {
                if q < o {
                    v[q] = 6;
                }
            }
        }
        c = box_blur(&c, 2);
        // The deck of a bridge is level.
        for (i, p) in pieces.iter().enumerate().filter(|p| p.1.bridge) {
            let to = pieces.get(i + 1).map_or(o, |q| q.s).min(o);
            let (mid, half) = ((p.s + to) as f64 / 2.0, ((to - p.s) as f64 / 2.0).max(7.0));
            let level = c[p.s..to].iter().sum::<f64>() / (to - p.s) as f64;
            for (i, v) in c.iter_mut().enumerate() {
                *v = lerp(level, *v, smooth(half + 1.0, half + 34.0, (i as f64 - mid).abs()));
            }
        }

        if reverse {
            x.reverse();
            z.reverse();
            c.reverse();
            f.reverse();
            f.iter_mut().for_each(|k| *k = -*k);
            h.reverse();
            h.iter_mut().for_each(|a| *a += std::f64::consts::PI);
            v.reverse();
            wide.reverse();
            lines.reverse();
            u.reverse();
            feats.iter_mut().for_each(|q| q.i = o - 1 - q.i);
        }
        feats.sort_by_key(|q| q.i);
        let start_s = if reverse { o - 1 - g } else { p };
        let finish_s = if reverse { o - 1 - 170 } else { g };

        let k: Vec<f32> = c.iter().map(|v| *v as f32).collect();
        let tx: Vec<f32> = h.iter().map(|a| sin(*a) as f32).collect();
        let tz: Vec<f32> = h.iter().map(|a| cos(*a) as f32).collect();
        let soft = box_blur(&box_blur(&f, 8), 8);
        let lean = if snow { 1.3 } else { 2.2 };
        let bank: Vec<f32> = soft.iter().map(|k| clamp(*k as f64 * lean, -0.055, 0.055) as f32).collect();
        let hw: Vec<f32> = (0..o)
            .map(|i| {
                (wide[i] + 0.35 * value(i as f64 * 0.012, 5.5) + clamp(u[i] as f64 * 26.0, 0.0, 1.15)) as f32
            })
            .collect();

        let mut sides = if let Course::Real(r) = course { r.data().sides.clone() } else { vec![] };
        if reverse {
            sides.iter_mut().for_each(|q| q.s = o - 1 - q.s);
            sides.reverse();
        }
        let main = sides::Main { x: &x, z: &z, y: &k, tx: &tx, tz: &tz, bank: &bank, hw: &hw };
        let mut bridges = vec![];
        for (i, p) in pieces.iter().enumerate().filter(|p| p.1.bridge) {
            let to = pieces.get(i + 1).map_or(o, |q| q.s);
            let mid = (p.s + to) / 2;
            if mid + 40 > o || mid < 40 {
                continue;
            }
            let at = if reverse { o - 1 - mid } else { mid };
            let half = ((to - p.s) as f64 / 2.0).max(7.0);
            let low = k[at - half as usize..=at + half as usize].iter().fold(f32::INFINITY, |m, v| m.min(*v));
            bridges.push(Bridge { at, x: x[at] as f64, z: z[at] as f64, tx: tx[at] as f64, tz: tz[at] as f64, half, water: low as f64 - 2.3 });
        }
        let terrain = cut_terrain(course, def, &main, &sides, &bridges);

        // Surface details along the road.
        let mut rut = vec![1.0f32; o];
        let mut wet = vec![0.0f32; o];
        for q in &feats {
            match q.kind {
                FeatKind::Water => {
                    for e in -14isize..=14 {
                        wet[(q.i as isize + e) as usize] = (1.0 - smooth(5.0, 13.0, e.abs() as f64)) as f32;
                    }
                }
                FeatKind::Jump => rut[q.i - 30..=q.i + 30].fill(0.35),
                _ => {}
            }
        }
        let mask = |s: u8, w: usize| {
            let m: Vec<f32> = v.iter().map(|x| if *x == s { 1.0 } else { 0.0 }).collect();
            box_blur(&box_blur(&m, w), w)
        };
        let tar = if kind == Kind::Tarmac { vec![1.0; o] } else { mask(6, if pieces.is_empty() { 2 } else { 1 }) };
        let ice = mask(4, 4);
        let verge = (0..o)
            .map(|i| {
                let s = if reverse { o - 1 - i } else { i } as f64;
                let a = (0.5 + 0.5 * value(s * 0.021, 11.3)) as f32;
                let b = (0.5 + 0.5 * value(s * 0.021, 57.9)) as f32;
                if reverse { [b, a] } else { [a, b] }
            })
            .collect();

        let len = (finish_s - start_s) as f64;
        let mut st = Stage {
            course,
            name: def.name,
            reverse,
            n: o,
            x,
            y: k,
            z,
            tx,
            tz,
            k: f,
            bank,
            hw,
            start_s,
            finish_s,
            splits: [0.27, 0.52, 0.77].map(|q| round(start_s as f64 + len * q) as usize),
            notes: vec![],
            feats,
            sides,
            surf_c: v,
            wet,
            tar,
            lines,
            joined: !pieces.is_empty(),
            bridges,
            ice,
            water: def.water,
            size: def.size,
            base: if let Course::Real(r) = course { r.data().base } else { 0.0 },
            terrain,
            items: vec![],
            people: vec![],
            rocks: vec![],
            trees: Trees::default(),
            clear: vec![],
            solids: vec![],
            soil: Default::default(),
            pools: Default::default(),
            rut,
            verge,
            inner: if snow { 1.7 } else { 2.1 },
            grid: HashMap::new(),
        };
        if let Course::Real(r) = course {
            st.soil = soil::lay(&st, r);
        }
        if kind != Kind::Snow {
            st.pools = pools::lay(&st);
        }
        st.notes = notes::build(&st);
        if place {
            scatter::place(&mut st);
        }
        st
    }

    pub fn length(&self) -> usize {
        self.finish_s - self.start_s
    }

    /// Height of the land without the road, defined beyond the terrain too.
    pub fn natural(&self, x: f64, z: f64) -> f64 {
        natural(self.course, x, z)
    }
    pub fn is_snow(&self) -> bool {
        self.course.kind() == Kind::Snow
    }
    pub fn kind(&self) -> Kind {
        self.course.kind()
    }
    /// Sand and dry bushes instead of moss and grass.
    pub fn dry(&self) -> bool {
        matches!(self.course, Course::Real(r) if r.dry)
    }
    /// Map data of a real road.
    pub fn real(&self) -> Option<&'static roads::Data> {
        if let Course::Real(r) = self.course { Some(r.data()) } else { None }
    }
    /// Height of open water near a point; far below everything where there is none.
    pub fn water_at(&self, x: f64, z: f64) -> f64 {
        match self.real() {
            Some(_) if self.is_snow() => -999.0,
            Some(d) => {
                let here = |b: &&Bridge| {
                    let (p, q) = b.stream(x, z);
                    p.abs() < b.half && q.abs() < Bridge::REACH
                };
                self.bridges.iter().find(here).map(|b| b.water).or_else(|| d.lake(x, z).map(|l| l.0)).unwrap_or(-999.0)
            }
            None => self.water,
        }
    }

    /// Height of the terrain grid, without the road.
    pub fn terr(&self, x: f64, z: f64) -> f64 {
        let t = &self.terrain;
        let f = clamp((x - t.x0) / t.gs, 0.0, t.n as f64 - 1.001);
        let g = clamp((z - t.z0) / t.gs, 0.0, t.nz as f64 - 1.001);
        let (i, j) = (f as usize, g as usize);
        let (u, v) = (f - i as f64, g - j as f64);
        let k = j * t.n + i;
        let h = |k: usize| t.h[k] as f64;
        (h(k) * (1.0 - u) + h(k + 1) * u) * (1.0 - v) + (h(k + t.n) * (1.0 - u) + h(k + t.n + 1) * u) * v
    }

    fn road_height(&self, s: f64, d: f64, x: f64, z: f64) -> f64 {
        let snow = self.is_snow();
        let o = self.n;
        let i = if s < 0.0 { 0 } else if s > (o - 2) as f64 { o - 2 } else { s as usize };
        let t = clamp01(s - i as f64);
        let mix = |a: &[f32]| a[i] as f64 + (a[i + 1] as f64 - a[i] as f64) * t;
        let w = mix(&self.hw);
        let ad = d.abs();
        let out = ad - w;
        let tar = self.tar[i] as f64;
        let rut = self.rut[i] as f64 * (1.0 - tar);
        let mut h = mix(&self.y) - mix(&self.bank) * clamp(d, -w - 0.4, w + 0.4);
        let g = ad.min(w);
        h -= 0.0055 * g * g;
        if out < 0.6 {
            let a = (d - 0.79) / 0.27;
            let b = (d + 0.79) / 0.27;
            let c = d / 0.3;
            let e = (ad - w + 0.35) / 0.3;
            h += rut * if snow { -0.022 } else { -0.034 } * (exp(-a * a) + exp(-b * b))
                + rut * if snow { 0.0 } else { 0.018 } * exp(-c * c)
                + rut * if snow { 0.02 } else { 0.035 } * exp(-e * e);
            h += if snow { 0.011 } else { 0.02 } * (0.35 + 0.65 * rut) * bump(x, z)
                + if snow { 0.018 } else { 0.026 } * (0.3 + 0.7 * rut) * bump(x * 0.23 + 9.0, z * 0.23);
        }
        // No ditch and no bank where a side road leaves.
        let bank = if out > 0.0 { self.side(x, z).map_or(1.0, |q| smooth(-0.4, 1.0, q.0)) } else { 0.0 };
        if out > 0.0 && bank > 0.0 {
            let before = h;
            let v = self.verge[i][(d > 0.0) as usize] as f64;
            if snow {
                h += (0.42 + 0.42 * v) * smooth(0.05, 1.25, out)
                    + 0.05 * bump(x * 0.5, z * 0.5) * smooth(0.1, 0.8, out);
            } else {
                let q = 0.05 + 0.17 * v;
                h += -q * smooth(0.1, 1.4, out)
                    + (q + 0.12) * smooth(1.4, 3.0, out)
                    + 0.05 * bump(x * 0.4 + 3.0, z * 0.4) * smooth(0.0, 0.8, out);
            }
            if bank < 1.0 {
                h = before + (h - before) * bank;
            }
        }
        h
    }

    /// Ground height at road coordinates, blending the road into the terrain.
    pub fn height(&self, s: f64, d: f64, x: f64, z: f64) -> f64 {
        let i = if s < 0.0 { 0 } else if s > (self.n - 1) as f64 { self.n - 1 } else { s as usize };
        let out = d.abs() - self.hw[i] as f64;
        if out < self.inner && (out <= 0.6 || self.bridges.is_empty() || !self.on_bridge(s)) {
            return self.road_height(s, d, x, z);
        }
        let t = self.terr(x, z);
        if out > VERGE {
            return t;
        }
        // Nothing beside the deck of a bridge.
        if !self.bridges.is_empty() && out > 0.6 && self.on_bridge(s) {
            return t;
        }
        lerp(self.road_height(s, d, x, z), t, smooth(self.inner, VERGE, out))
    }

    pub fn on_bridge(&self, s: f64) -> bool {
        self.bridges.iter().any(|b| (s - b.at as f64).abs() < b.half)
    }

    fn nearest(&self, x: f64, z: f64) -> Option<usize> {
        let t = &self.terrain;
        let i = round((x - t.x0) / t.gs);
        let j = round((z - t.z0) / t.gs);
        if !(i >= 0.0 && j >= 0.0 && i < t.n as f64 && j < t.nz as f64) {
            return None;
        }
        usize::try_from(t.near[j as usize * t.n + i as usize]).ok()
    }

    /// Refines a nearby station to exact road coordinates (s, d).
    fn refine(&self, x: f64, z: f64, mut f: usize) -> (f64, f64) {
        let o = self.n;
        let last = (o - 1) as f64;
        let (ax, az) = (|i: usize| self.x[i] as f64, |i: usize| self.z[i] as f64);
        let (tx, tz) = (|i: usize| self.tx[i] as f64, |i: usize| self.tz[i] as f64);
        let dist = |i: usize| {
            let (a, b) = (x - ax(i), z - az(i));
            a * a + b * b
        };
        for _ in 0..6 {
            let along = (x - ax(f)) * tx(f) + (z - az(f)) * tz(f);
            let q = 1.0 - self.k[f] as f64 * ((x - ax(f)) * -tz(f) + (z - az(f)) * tx(f));
            let step = round(along / q.max(0.35));
            if step == 0.0 || step.is_nan() {
                break;
            }
            let step = clamp(step, -3.0, 3.0);
            let to = clamp(f as f64 + step, 0.0, last) as usize;
            if to == f {
                break;
            }
            let here = dist(f);
            if dist(to) >= here {
                let one = clamp(f as f64 + sign(step), 0.0, last) as usize;
                if dist(one) < here {
                    f = one;
                    continue;
                }
                break;
            }
            f = to;
        }
        let (a, b) = (x - ax(f), z - az(f));
        let d = a * -tz(f) + b * tx(f);
        let along = a * tx(f) + b * tz(f);
        let s = clamp(f as f64 + along / (1.0 - self.k[f] as f64 * d).max(0.3), 0.0, last);
        let i = (o - 2).min(s as usize);
        let t = s - i as f64;
        let mx = tx(i) + (tx(i + 1) - tx(i)) * t;
        let mz = tz(i) + (tz(i + 1) - tz(i)) * t;
        let d = ((x - ax(i) - (ax(i + 1) - ax(i)) * t) * -mz + (z - az(i) - (az(i + 1) - az(i)) * t) * mx)
            / hypot2(mx, mz);
        (s, d)
    }

    /// Road coordinates of a point; `hint` is a station known to be close.
    pub fn project(&self, x: f64, z: f64, hint: Option<f64>) -> (f64, f64) {
        let start = self.nearest(x, z).unwrap_or_else(|| {
            let dist = |i: usize| {
                let (a, b) = (x - self.x[i] as f64, z - self.z[i] as f64);
                a * a + b * b
            };
            let (from, to, mut best) = match hint {
                Some(h) => {
                    let c = clamp(round(h), 0.0, (self.n - 1) as f64) as usize;
                    (c.saturating_sub(80), self.n.min(c + 80), c)
                }
                None => (0, self.n, 0),
            };
            let mut min = 1e12;
            for i in (from..to).step_by(2) {
                let d = dist(i);
                if d < min {
                    min = d;
                    best = i;
                }
            }
            best
        });
        self.refine(x, z, start)
    }

    /// Height, normal and surface under a point.
    pub fn ground(&self, x: f64, z: f64) -> Ground {
        let mut out = Ground { s: -1.0, d: 99.0, ..Ground::default() };
        let snow = self.is_snow();
        if let Some(near) = self.nearest(x, z) {
            let (s, d) = self.refine(x, z, near);
            let i = s as usize;
            let w = self.hw[i] as f64;
            let ad = d.abs();
            let off = ad - w;
            out.s = s;
            out.d = d;
            if off < VERGE {
                let (tx, tz) = (self.tx[i] as f64, self.tz[i] as f64);
                let h = self.height(s, d, x, z);
                let q = (1.0 - self.k[i] as f64 * d).max(0.3);
                let gs = (self.height(s + 0.12 / q, d, x + tx * 0.12, z + tz * 0.12) - h) / 0.12;
                let gd = (self.height(s, d + 0.12, x - tz * 0.12, z + tx * 0.12) - h) / 0.12;
                let gx = gs * tx - gd * tz;
                let gz = gs * tz + gd * tx;
                let l = 1.0 / (1.0 + gx * gx + gz * gz).sqrt();
                out.h = h;
                out.nx = -gx * l;
                out.ny = l;
                out.nz = -gz * l;
                let c = self.surf_c[i];
                out.surf = if off > 0.25 {
                    if let Some(s) = self.side_surface(x, z) { s } else if snow { surf::DEEP_SNOW } else { surf::GRASS }
                } else if self.wet[i] as f64 > 0.4 {
                    surf::WATER
                } else if c == surf::ICE {
                    if ad < w - 0.5 { surf::ICE } else if snow { surf::SNOW } else { surf::ASPHALT }
                } else if c == surf::GRAVEL && self.crossing(x, z).0 > 0.5 {
                    surf::ASPHALT
                } else if c == surf::GRAVEL && (off > -0.55 || ad < 0.3) {
                    surf::LOOSE
                } else {
                    c
                };
                if !self.soil.map.is_empty() {
                    if off <= 0.25 && !matches!(out.surf, surf::WATER | surf::ICE) {
                        out.mix = self.road_mix(i, d, x, z);
                    } else if out.surf == surf::GRASS {
                        out.mix = self.land_mix(x, z);
                    }
                }
                return out;
            }
        }
        let e = 1.2;
        let h = self.terr(x, z);
        let gx = (self.terr(x + e, z) - h) / e;
        let gz = (self.terr(x, z + e) - h) / e;
        let l = 1.0 / (1.0 + gx * gx + gz * gz).sqrt();
        out.h = h;
        out.nx = -gx * l;
        out.ny = l;
        out.nz = -gz * l;
        out.surf = if let Some(s) = self.side_surface(x, z) {
            s
        } else if snow {
            surf::DEEP_SNOW
        } else if h < self.water_at(x, z) - 0.15 {
            surf::WATER
        } else {
            surf::GRASS
        };
        if out.surf == surf::GRASS {
            out.mix = self.land_mix(x, z);
        }
        out
    }

    fn add_solid(&mut self, s: Solid) -> usize {
        let key = cell_key((s.x / CELL).floor() as i64, (s.z / CELL).floor() as i64);
        let id = self.solids.len();
        self.grid.entry(key).or_default().push(id as u32);
        self.solids.push(s);
        id
    }

    /// Lays down what was hit, with everything that belongs to it.
    pub fn knock(&self, e: &crate::vehicle::EventKind) {
        let crate::vehicle::EventKind::Hit { solid: Some(id), launch: Some(_), .. } = e else { return };
        self.solids[*id].down.set(true);
        if let SolidKind::Prop(i) = self.solids[*id].kind {
            self.items[i].down.set(true);
            self.items[i].solids.iter().for_each(|k| self.solids[*k].down.set(true));
        }
    }
    /// Puts everything back up.
    pub fn stand(&self) {
        self.solids.iter().for_each(|s| s.down.set(false));
        self.items.iter().for_each(|i| i.down.set(false));
    }

    /// Calls `f` with every standing solid within `r` of a point.
    /// What it is, in a word.
    pub fn solid_name(&self, id: usize) -> String {
        match self.solids[id].kind {
            SolidKind::Prop(p) => self.items[p].name.into(),
            SolidKind::Rock => "a rock".into(),
            SolidKind::Tree(_) => "a tree".into(),
        }
    }
    pub fn solids_near(&self, x: f64, z: f64, r: f64, mut f: impl FnMut(usize, &Solid)) {
        let lo = |v: f64| ((v - r - 3.0) / CELL).floor() as i64;
        let hi = |v: f64| ((v + r + 3.0) / CELL).floor() as i64;
        for i in lo(x)..=hi(x) {
            for j in lo(z)..=hi(z) {
                let Some(list) = self.grid.get(&cell_key(i, j)) else { continue };
                for &id in list {
                    let s = &self.solids[id as usize];
                    if s.down.get() || matches!(s.kind, SolidKind::Prop(p) if self.items[p].down.get()) {
                        continue;
                    }
                    let (a, b, c) = (s.x - x, s.z - z, r + s.r);
                    if a * a + b * b < c * c {
                        f(id as usize, s);
                    }
                }
            }
        }
    }
}

fn cut_terrain(course: Course, def: &CourseDef, main: &sides::Main, sides: &[roads::Side], bridges: &[Bridge]) -> Terrain {
    let sides::Main { x, z, y, hw, .. } = *main;
    let snow = course.kind() == Kind::Snow;
    let gs = def.gs;
    let [n, nz] = def.size.map(|v| round(v / gs) as usize + 1);
    let [x0, z0] = def.size.map(|v| -v / 2.0);

    // Coarse samples of the land, upsampled four times with a cubic.
    let (p, pz) = ((n - 1).div_ceil(4) + 4, (nz - 1).div_ceil(4) + 4);
    let mut coarse = vec![0.0f32; p * pz];
    for j in 0..pz {
        for i in 0..p {
            coarse[j * p + i] = natural(
                course,
                x0 + (i as f64 - 1.0) * gs * 4.0,
                z0 + (j as f64 - 1.0) * gs * 4.0,
            ) as f32;
        }
    }
    let w: [[f64; 4]; 4] = std::array::from_fn(|q| {
        let t = q as f64 / 4.0;
        let t2 = t * t;
        let t3 = t2 * t;
        [
            -0.5 * t + t2 - 0.5 * t3,
            1.0 - 2.5 * t2 + 1.5 * t3,
            0.5 * t + 2.0 * t2 - 1.5 * t3,
            -0.5 * t2 + 0.5 * t3,
        ]
    });
    let cubic = |a: &[f32], k: usize, step: usize, c: &[f64; 4]| {
        a[k] as f64 * c[0]
            + a[k + step] as f64 * c[1]
            + a[k + 2 * step] as f64 * c[2]
            + a[k + 3 * step] as f64 * c[3]
    };
    let mut rows = vec![0.0f32; pz * n];
    for j in 0..pz {
        for i in 0..n {
            rows[j * n + i] = cubic(&coarse, j * p + i / 4, 1, &w[i % 4]) as f32;
        }
    }
    let mut h = vec![0.0f32; n * nz];
    for j in 0..nz {
        for i in 0..n {
            h[j * n + i] = (cubic(&rows, (j / 4) * n + i, n, &w[j % 4])
                + 0.35 * value((x0 + i as f64 * gs) * 0.13, (z0 + j as f64 * gs) * 0.13))
                as f32;
        }
    }

    // Cuttings and embankments: keep the land within a slope of the road.
    let mut dist = vec![99.0f32; n * nz];
    let mut near = vec![-1i32; n * nz];
    let mut low = vec![-1e6f32; n * nz];
    let mut high = vec![1e6f32; n * nz];
    let reach = 56.0;
    let q = (reach / gs).ceil() as isize;
    let lift = if snow { 0.55 } else { 0.12 };
    for g in 0..x.len() {
        let (rx, rz) = (x[g] as f64, z[g] as f64);
        let ci = round((rx - x0) / gs) as isize;
        let cj = round((rz - z0) / gs) as isize;
        let flat = hw[g] as f64 + if snow { 2.4 } else { 2.6 };
        let base = y[g] as f64 + lift;
        for j in (cj - q).max(0)..=(cj + q).min(nz as isize - 1) {
            let b = z0 + j as f64 * gs - rz;
            for i in (ci - q).max(0)..=(ci + q).min(n as isize - 1) {
                let a = x0 + i as f64 * gs - rx;
                let d2 = a * a + b * b;
                if d2 > reach * reach {
                    continue;
                }
                let m = j as usize * n + i as usize;
                let d = d2.sqrt();
                if d < dist[m] as f64 {
                    dist[m] = d as f32;
                    near[m] = g as i32;
                }
                let e = if d > flat { d - flat } else { 0.0 };
                let lo = base - def.down * e - 0.004 * e * e;
                let hi = base + def.up * e + 0.004 * e * e;
                if lo > low[m] as f64 {
                    low[m] = lo as f32;
                }
                if hi < high[m] as f64 {
                    high[m] = hi as f32;
                }
            }
        }
    }
    for m in 0..n * nz {
        if near[m] < 0 {
            continue;
        }
        let (lo, hi, mut v) = (low[m] as f64, high[m] as f64, h[m] as f64);
        if lo > hi {
            v = (lo + hi) / 2.0;
        } else {
            let t = f64::min(3.0, (hi - lo) / 2.0 + 0.01);
            let (a, b) = (v - lo, hi - v);
            let ease = |a: f64| if a > -t { f64::max(0.0, (a + t) * (a + t) / (4.0 * t)) } else { 0.0 };
            if a < t {
                v = lo + ease(a);
            } else if b < t {
                v = hi - ease(b);
            }
        }
        h[m] = v as f32;
    }
    let mut t = Terrain { n, nz, gs, x0, z0, h, hr: vec![], dist, near, side: vec![] };
    sides::cut(&mut t, main, sides);
    let Terrain { mut h, dist, near, side, .. } = t;
    // Beds of the streams under bridges.
    for b in bridges {
        for m in 0..n * nz {
            let (px, pz) = (x0 + (m % n) as f64 * gs, z0 + (m / n) as f64 * gs);
            if (px - b.x).abs().max((pz - b.z).abs()) > Bridge::REACH + 20.0 {
                continue;
            }
            // Not through a side road or another part of the stage.
            let other = near[m] >= 0 && (near[m] as usize).abs_diff(b.at) > 60 && (dist[m] as f64) < 14.0;
            if other || side.get(m).is_some_and(|c| c[0] != 255) {
                continue;
            }
            let (p, q) = b.stream(px, pz);
            let bed = b.water - 0.9;
            let part = (1.0 - smooth(b.half * 0.4, b.half - 0.2, p.abs())) * (1.0 - smooth(56.0, Bridge::REACH, q.abs()));
            if part > 0.0 && h[m] as f64 > bed {
                h[m] = lerp(h[m] as f64, bed, part) as f32;
            }
        }
    }
    let mut hr = h.clone();
    for m in 0..n * nz {
        if near[m] >= 0 {
            let i = near[m] as usize;
            let e = dist[m] as f64 - hw[i] as f64;
            if e < 3.4 {
                hr[m] = (h[m] as f64).min(y[i] as f64 - 0.55 - 0.35 * smooth(3.4, 0.0, e)) as f32;
            }
        }
    }
    Terrain { n, nz, gs, x0, z0, h, hr, dist, near, side }
}
