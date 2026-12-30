//! The car's structure: masses joined by beams that bend, fold and break.
//!
//! The frame sleeps until something can touch the car, then runs beside the rigid body:
//! contacts push the masses, and the summed impulse moves the body.
use crate::data::{Bounds, Car, Structure};
use crate::jsmath::*;
use super::wreck::Metal;

/// Numbers per obstacle in the solver's table.
const STRIDE: usize = 9;
pub const MAX_OBS: usize = 32;
const NODE_PAIRS: usize = 1200;
const BEAM_PAIRS: usize = 1600;

pub mod kind {
    pub const FREE: u8 = 0;
    pub const FIXED: u8 = 1;
    pub const SOLID: u8 = 2;
    pub const WHEEL: u8 = 3;
}
pub mod zone {
    pub const FRONT: u8 = 0;
    pub const REAR: u8 = 1;
    pub const DOOR_L: u8 = 2;
    pub const DOOR_R: u8 = 3;
    pub const ROOF: u8 = 4;
    pub const WHEEL: u8 = 5;
    pub const SOLID: u8 = 6;
    pub const CELL: u8 = 7;
}
/// Kinds of beam.
mod beam {
    pub const PANEL: u8 = 0;
    pub const LINK: u8 = 1;
    pub const MOUNT: u8 = 2;
    pub const JOINT: u8 = 3;
    pub const SOFT: u8 = 4;
    pub const CAST: u8 = 5;
    pub const TYRE: u8 = 6;
}

const NODE_R: f64 = 0.11;
const NODE_STEP: f64 = 0.215;
const NODE_MASS: f64 = 3.2;
const NODE_SPAN: f64 = 0.07;
#[derive(Clone)]
struct Fine {
    rail: f64,
    rest: f64,
    tip: f64,
    mass: f64,
}
const FINE: Fine = Fine { rail: 1.0, rest: 0.68, tip: 0.8, mass: 0.75 };
#[derive(Clone)]
struct End {
    tip: f64,
    crash: f64,
    rail: f64,
    tower: f64,
    side: f64,
    top: f64,
}
const FRONT: End = End { tip: 3500.0, crash: 9e3, rail: 17e3, tower: 24e3, side: 5200.0, top: 3600.0 };
const REAR: End = End { tip: 3200.0, crash: 8e3, rail: 13500.0, tower: 2e4, side: 5600.0, top: 5200.0 };
const DOOR: f64 = 11e3;
const SILL: f64 = 3e4;
const SHOULDER: f64 = 21e3;
const ROOF: f64 = 42e3;
const PILLAR: f64 = 6e4;
pub const ELASTIC: f64 = 0.0055;
const SOFTEN: f64 = 0.45;
const DENSE: f64 = 0.34;
const DENSE_K: f64 = 9.0;
const TENSION: f64 = 1.5;
const TEAR: f64 = 0.55;
const SHEAR: f64 = 0.5;
/// How far each part of the cabin may be pushed in.
const CAP_ROOF: f64 = 0.06;
const CAP_SHOULDER: f64 = 0.045;
const CAP_SILL: f64 = 0.11;
const CAP_BELT: f64 = 0.13;
const CAP_DOOR: f64 = 0.2;
/// Ground stiffness and friction by surface.
const DIG: [f64; 8] = [42e3, 3e4, 24e3, 12e3, 6e4, 5e3, 9e4, 16e3];
const SLIDE: [f64; 8] = [0.62, 0.66, 0.6, 0.34, 0.12, 0.42, 0.6, 0.62];
const RISE: f64 = 0.5;
const BARK: f64 = 0.42;
const REBOUND: f64 = 0.1;
const ARM: f64 = 3e4;
const STRUT: f64 = 34e3;
const ROD: f64 = 15e3;
const HUB_K: f64 = 12e4;
const ARM_TEAR: f64 = 0.3;
const TYRE_YIELD: f64 = 12e3;
const TYRE_FLAT: f64 = 0.12;
const TYRE_GAP: f64 = 0.05;
const TYRE_REACH: f64 = 0.6;
const TYRE_AROUND: f64 = 0.75;
/// Total folding at which a beam of each kind breaks.
const SNAP: [f64; 4] = [1.7, 0.2, 0.55, 0.12];
const HOLD: f64 = 0.5;
const RIM: f64 = 3.5;
const MOUNT_ENGINE: f64 = 52e3;
const MOUNT_GEARBOX: f64 = 42e3;
const MOUNT_K: f64 = 1.5;
const LUMP_CAST: f64 = 3e6;
const LUMP_REST: f64 = 5e3;
const LUMP_SOFT: f64 = 0.25;
const LUMP_JOINT: f64 = 0.35;
const LUMP_SLIDE: f64 = 0.12;

/// Something the structure can hit: a fixed cylinder, or the remains of a toppled post.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ob {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    pub h: f64,
    pub mass: f64,
    pub vx: f64,
    pub vz: f64,
    /// The way a post falls.
    pub ux: f64,
    pub uz: f64,
    pub down: bool,
    /// Index into the stage's solids; a ghost has the solid it came from.
    pub solid: usize,
    /// Slot of a toppled post.
    pub ghost: Option<usize>,
    /// Barriers can't be driven over.
    pub wall: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Arm,
    Strut,
    Rod,
}
#[derive(Clone)]
pub struct WheelNodes {
    pub first: usize,
    pub links: Vec<(LinkKind, usize)>,
    pub x: f64,
    pub z: f64,
    pub d: [f64; 3],
    pub toe: f64,
    pub camber: f64,
    pub torn: f64,
    pub arm: f64,
    pub strut: f64,
    pub rod: f64,
    pub crush: f64,
    around: Vec<usize>,
}
/// Engine or gearbox: a block of masses that other metal can't pass through.
#[derive(Clone)]
pub struct Lump {
    pub gearbox: bool,
    pub node: usize,
    pub(super) first: usize,
    pub(super) n: usize,
    pub(super) nx: usize,
    pub(super) ny: usize,
    pub(super) nz: usize,
    pub(super) k0: usize,
    pub(super) k1: usize,
    /// Centre, three axes, half sizes, then the front and rear profile.
    pub(super) h: Vec<f64>,
    pub(super) x: Vec<f64>,
    pub(super) y: Vec<f64>,
    pub(super) z: Vec<f64>,
    stop: Vec<f64>,
    zc: f64,
    tun: Vec<f64>,
    beams: Vec<usize>,
    pub loose: bool,
    pub out: bool,
    list: Vec<usize>,
    side: Vec<u8>,
}
/// A piece of the structure that came off.
#[derive(Clone)]
pub struct Shed {
    pub nodes: Vec<usize>,
    pub v: [f64; 3],
    pub wheels: Vec<usize>,
    /// Whether the engine, gearbox is in it.
    pub lumps: [bool; 2],
}
/// How a point follows the nodes near it.
#[derive(Clone, Debug)]
pub struct Bind {
    pub i: Vec<usize>,
    pub w: Vec<f64>,
}

/// The rigid body as the structure sees and moves it.
pub struct Rigid<'a> {
    pub cg: &'a [f64; 3],
    pub q: &'a [f64; 4],
    pub v: &'a mut [f64; 3],
    pub w: &'a mut [f64; 3],
    pub inertia: &'a [f64; 3],
    pub mass: f64,
}

#[derive(Clone)]
struct Node {
    x: f64,
    y: f64,
    z: f64,
    kind: u8,
    zone: u8,
    s: f64,
    m: f64,
    r: f64,
    cap: f64,
}
#[derive(Clone)]
struct Beam {
    a: usize,
    b: usize,
    l: f64,
    fy: f64,
    kind: u8,
}
struct Core<'a> {
    gearbox: bool,
    a: [f64; 3],
    b: [f64; 3],
    block: [f64; 2],
    part: &'a crate::data::PartDef,
}

#[derive(Clone)]
pub struct Frame {
    /// Masses, beams, and beams that aren't tyre contacts.
    pub n: usize,
    pub nb: usize,
    nc: usize,
    pub wheel: Vec<WheelNodes>,
    pub solids: Vec<Lump>,
    pub rest: Vec<f64>,
    /// Rest position from the centre of gravity, position in the world, displacement in the car.
    pub p: Vec<f64>,
    pub x: Vec<f64>,
    xo: Vec<f64>,
    pub vn: Vec<f64>,
    pub u: Vec<f64>,
    pub im: Vec<f64>,
    m: Vec<f64>,
    rad: Vec<f64>,
    pub kind: Vec<u8>,
    pub zone: Vec<u8>,
    pub(super) cap: Vec<f64>,
    cap_f: Vec<f64>,
    home: Vec<f64>,
    jx: Vec<f64>,
    jn: Vec<f64>,
    pub(super) gh: Vec<f64>,
    pub(super) gs: Vec<u8>,
    pub(super) g_on: Vec<bool>,
    pub touch: Vec<u8>,
    pub hit: Vec<f64>,
    ba: Vec<usize>,
    bb: Vec<usize>,
    l0: Vec<f64>,
    l: Vec<f64>,
    fy: Vec<f64>,
    bk: Vec<u8>,
    fold: Vec<f64>,
    dead: Vec<bool>,
    rods: Vec<Rod>,
    order: Vec<u32>,
    pub gone: Vec<bool>,
    pub shed: Vec<Shed>,
    pub n_dead: u32,
    n_dead_seen: u32,
    n_dead_lump: u32,
    /// Sum of this step's contact points and normals, weighted by impulse.
    pub cp: [f64; 3],
    pub cq: [f64; 3],
    pub cn: [f64; 3],
    pub csum: f64,
    pub last_ob: Option<Ob>,
    cap_l: Vec<usize>,
    thick: Vec<f64>,
    span: Vec<usize>,
    pn: Vec<usize>,
    po: Vec<usize>,
    sn: Vec<usize>,
    so: Vec<usize>,
    o: [f64; MAX_OBS * STRIDE],
    ob_on: [bool; MAX_OBS],
    /// Wheels that are rolling over each obstacle, as bits.
    pub climb: [u8; MAX_OBS],
    /// Centre of gravity, velocity, spin, inertia.
    b: [f64; 12],
    pub r: [f64; 9],
    v0: f64,
    pub held: bool,
    sunk: Vec<f64>,
    pub awake: bool,
    pub damaged: bool,
    pub version: u32,
    pub ground_on: bool,
    pub zone_crush: [f64; 8],
    /// Height of the rim nodes over the hub.
    wheel_r: f64,
    adj: Vec<Vec<usize>>,
}

/// A beam ready for work: its two masses, its length, and for being pulled (unless it only
/// pushes) and pushed the most it can do and how much it gives.
#[derive(Clone)]
struct Rod {
    a: u32,
    b: u32,
    l: f64,
    wa: f64,
    wb: f64,
    pull: Option<[f64; 2]>,
    push: [f64; 2],
}

/// An order for joints between pairs of `n` nodes in which neighbours rarely share a node, so
/// that the processor can work on several at a time. Joints that do share one keep their order,
/// so the result is exactly the same.
pub(super) fn spread(n: usize, pairs: impl Iterator<Item = (usize, usize)>) -> Vec<u32> {
    let mut round = vec![0u32; n];
    let mut list: Vec<(u32, u32)> = pairs
        .enumerate()
        .map(|(i, (a, b))| {
            let r = round[a].max(round[b]) + 1;
            (round[a], round[b]) = (r, r);
            (r, i as u32)
        })
        .collect();
    list.sort_unstable();
    list.into_iter().map(|(_, i)| i).collect()
}

/// The middle of four masses.
fn middle(t: &[f64], o: usize) -> [f64; 3] {
    std::array::from_fn(|k| (t[o + k] + t[o + 3 + k] + t[o + 6 + k] + t[o + 9 + k]) / 4.0)
}

fn dist(a: &Node, b: &Node) -> f64 {
    hypot(&[a.x - b.x, a.y - b.y, a.z - b.z])
}
/// The `n` nodes that pass a test and are nearest to a point.
fn nearest(d: impl Iterator<Item = (usize, f64)>, n: usize) -> Vec<(usize, f64)> {
    let mut v: Vec<_> = d.collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1));
    v.truncate(n);
    v
}

struct Builder<'a> {
    i: Vec<Node>,
    n: Vec<Beam>,
    cores: Vec<Core<'a>>,
    /// Half width and half wheelbase.
    h: f64,
    f: f64,
}
impl Builder<'_> {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, x: f64, y: f64, z: f64, kind: u8, zone: u8, s: f64, m: f64, r: f64) -> usize {
        self.i.push(Node { x, y, z, kind, zone, s, m, r, cap: 0.0 });
        self.i.len() - 1
    }
    fn mesh(&mut self, from: usize, to: usize, reach: f64) {
        for a in from..to {
            for b in a + 1..to {
                let (q, k) = (&self.i[a], &self.i[b]);
                if q.kind == kind::FIXED && k.kind == kind::FIXED {
                    continue;
                }
                let w = dist(q, k);
                let dx = (q.x - k.x).abs();
                if w > reach * if dx > 0.3 { 1.35 } else { 1.0 } {
                    continue;
                }
                let y = (q.z - k.z).abs() / w;
                let fy = (q.s + k.s) / 2.0 * (0.45 + 0.55 * y) * (1.0 - SHEAR * 2.0 * y * dx / w);
                self.n.push(Beam { a, b, l: w, fy, kind: beam::PANEL });
            }
        }
    }
    /// The front or rear end, from its tip to the cabin.
    fn end(&mut self, tip: f64, cabin: f64, zone: u8, s: &End, rows: &[[f64; 2]; 3], half: i32) {
        let n = i32::max(3, round((tip - cabin).abs() / NODE_STEP) as i32);
        let from = self.i.len();
        let axle = sign(tip - cabin) * self.f;
        for y in 0..=n {
            let j = y as f64 / n as f64;
            let z = tip + (cabin - tip) * j;
            let inset = 1.0 - f64::min(1.0, y as f64 / 2.0);
            let narrow = 1.0 - 0.16 * (inset * inset);
            for q in -half..=half {
                for (row, h) in rows.iter().enumerate() {
                    let x = q as f64 / half as f64 * (self.h - NODE_R) * narrow;
                    let e = half - q.abs();
                    let top = row == 2;
                    let mut py = h[0] + (h[1] - h[0]) * j;
                    let mut r = NODE_R;
                    let mut st = if e == 0 {
                        s.side * (1.0 + 0.5 * j)
                    } else if top {
                        s.top * (1.0 + j)
                    } else if e == 1 {
                        let t = if (z - axle).abs() < 0.24 { s.tower } else { s.rail };
                        lerp(s.crash, t, f64::min(1.0, j * 2.2))
                    } else {
                        s.crash * (0.55 + 0.8 * j)
                    };
                    if half > 2 {
                        st *= if e == 1 { FINE.rail } else { FINE.rest };
                    }
                    if y == 0 {
                        let k = if e == 1 { 1.6 } else { 1.0 };
                        st = f64::min(st, s.tip * k * if half > 2 { FINE.tip } else { 1.0 });
                    }
                    if e == 0 && row == 0 && (z - axle).abs() < 0.34 {
                        continue;
                    }
                    // Go round the engine and gearbox.
                    let core = self.cores.iter().find(|c| {
                        y < n && x > c.a[0] - 0.04 && x < c.b[0] + 0.04 && z > c.a[2] - 0.05 && z < c.b[2] + 0.05
                    });
                    if let Some(c) = core {
                        if top {
                            py = f64::max(py, c.b[1] + 0.06);
                        } else {
                            if row != 0 {
                                continue;
                            }
                            py = f64::min(py, c.a[1] - 0.05);
                            r = 0.07;
                        }
                    }
                    let (k, zn) = if y == n { (kind::FIXED, zone::CELL) } else { (kind::FREE, zone) };
                    self.add(x, py, z, k, zn, st, NODE_MASS * if half > 2 { FINE.mass } else { 1.0 }, r);
                }
            }
        }
        self.mesh(from, self.i.len(), NODE_STEP * 1.78);
    }
}

/// Fits a box to a lump: centre, axes, and the depth of its front and rear faces.
pub(super) fn fit_lump(s: &[f64], t: usize, size: [usize; 3], cast: [usize; 2], a: &mut [f64]) {
    let [e, i, nz] = size;
    let l = e * i;
    let (mut h, mut u, mut m) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for b in 0..2 {
        let side = b as f64 * 2.0 - 1.0;
        for y in 0..i {
            for w in 0..e {
                let at = (t + w + e * y + l * cast[b]) * 3;
                for k in 0..3 {
                    let v = s[at + k];
                    m[k] += v;
                    u[k] += v * side;
                    if w == 0 {
                        h[k] -= v;
                    } else if w == e - 1 {
                        h[k] += v;
                    }
                }
            }
        }
    }
    let d = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let x = 1.0 / (d(&h, &h) + 1e-12).sqrt();
    h = h.map(|v| v * x);
    let x = d(&h, &u);
    for k in 0..3 {
        u[k] -= h[k] * x;
    }
    let x = 1.0 / (d(&u, &u) + 1e-12).sqrt();
    u = u.map(|v| v * x);
    let x = 1.0 / (2 * l) as f64;
    m = m.map(|v| v * x);
    a[..3].copy_from_slice(&m);
    a[3..6].copy_from_slice(&h);
    a[6] = u[1] * h[2] - u[2] * h[1];
    a[7] = u[2] * h[0] - u[0] * h[2];
    a[8] = u[0] * h[1] - u[1] * h[0];
    a[9..12].copy_from_slice(&u);
    for b in 0..e {
        let (mut y, mut w) = (0.0, 0.0);
        for r in 0..i {
            let far = (t + b + e * r + l * (nz - 1)) * 3;
            let near = (t + b + e * r) * 3;
            y += (s[far] - m[0]) * u[0] + (s[far + 1] - m[1]) * u[1] + (s[far + 2] - m[2]) * u[2];
            w += (s[near] - m[0]) * u[0] + (s[near + 1] - m[1]) * u[1] + (s[near + 2] - m[2]) * u[2];
        }
        a[14 + b] = y / i as f64;
        a[14 + e + b] = w / i as f64;
    }
}

impl Frame {
    pub fn new(car: &Car, spec: &Structure) -> Frame {
        let body = &car.body;
        let (l, h, c, f) = (body.l / 2.0, body.w / 2.0, body.h, car.wheelbase / 2.0);
        let (u, p) = (spec.cell.max[2], spec.cell.min[2]);
        let parts = &spec.parts;
        let nose = parts.get("bumper_F").map_or(l, |b| b.bounds.max[2] - 0.03);
        let tail = parts.get("bumper_R").map_or(-l, |b| b.bounds.min[2] + 0.02);
        let cores: Vec<Core> = ["engine", "gearbox"]
            .iter()
            .filter_map(|name| {
                let part = parts.get(*name)?;
                let (a, b) = part.core.as_ref().map_or((part.bounds.min, part.bounds.max), |c| (c.min, c.max));
                let o = b[2] - a[2];
                let gearbox = *name == "gearbox";
                let block = part.core.as_ref().and_then(|c| c.block).unwrap_or(if gearbox {
                    [a[2], b[2]]
                } else {
                    [a[2] + o * 0.3, b[2] - o * 0.3]
                });
                Some(Core { gearbox, a, b, block, part })
            })
            .collect();
        let mut b = Builder { i: vec![], n: vec![], cores, h, f };
        b.end(nose - NODE_R, u, zone::FRONT, &FRONT, &[[0.3, 0.3], [0.52, 0.54], [0.68, 0.84]], 3);
        b.end(tail + NODE_R, p, zone::REAR, &REAR, &[[0.34, 0.32], [0.58, 0.58], [0.82, 0.9]], 2);
        // Sides.
        let w = i32::max(3, round((u - p) / 0.27) as i32);
        for side in [1.0, -1.0] {
            let from = b.i.len();
            for k in 0..=w {
                let belt = if k > 0 && k < w { CAP_BELT } else { CAP_SHOULDER };
                for (y, s, inset, cap) in
                    [(0.27, SILL, 0.0, CAP_SILL), (0.52, DOOR, 0.0, CAP_DOOR), (0.8, SHOULDER, 0.02, belt)]
                {
                    let z = p + (u - p) * k as f64 / w as f64;
                    let zn = if side > 0.0 { zone::DOOR_L } else { zone::DOOR_R };
                    let id = b.add(side * (h - NODE_R - inset), y, z, kind::FREE, zn, s, NODE_MASS, NODE_R);
                    b.i[id].cap = cap;
                }
            }
            b.mesh(from, b.i.len(), 0.42);
        }
        // Roof and pillars.
        {
            let from = b.i.len();
            let (z0, z1, top) = (p + 0.02, u - 0.62, c - NODE_R);
            for k in 0..=3 {
                for x in [-0.5, 0.0, 0.5] {
                    let y = top - if k == 3 { 0.03 } else { 0.0 } - if k == 0 { 0.05 } else { 0.0 };
                    let z = lerp(z0, z1, k as f64 / 3.0);
                    let id = b.add(x * (h / 0.9), y, z, kind::FREE, zone::ROOF, ROOF, NODE_MASS, NODE_R);
                    b.i[id].cap = CAP_ROOF;
                }
            }
            for side in [1.0, -1.0] {
                for z in [u - 0.28, p - 0.02] {
                    let y = c * 0.5 + 0.38;
                    let id = b.add(side * (h * 0.72), y, z, kind::FREE, zone::ROOF, PILLAR, NODE_MASS, NODE_R);
                    b.i[id].cap = CAP_SHOULDER;
                }
            }
            b.mesh(from, b.i.len(), 0.55);
        }
        // Wheels on their arms.
        let radius = car.wheel.radius;
        let mut wheel = vec![];
        for r in 0..4 {
            let front = r < 2;
            let side = if r & 1 == 1 { -1.0 } else { 1.0 };
            let x = side * (if front { car.track_f } else { car.track_r } / 2.0 + car.wheel.width * 0.28);
            let z = if front { f } else { -f };
            let m = if front { car.wheel.unsprung_f } else { car.wheel.unsprung_r } / 4.0;
            let n = radius - 0.1;
            let first = b.i.len();
            for (dy, dz) in [(0.0, n), (0.0, -n), (n, 0.0), (-n, 0.0)] {
                b.add(x, radius + dy, z + dz, kind::WHEEL, zone::WHEEL, HUB_K, m, 0.1);
            }
            for i in 0..4 {
                for k in i + 1..4 {
                    let l = hypot2(b.i[first + i].y - b.i[first + k].y, b.i[first + i].z - b.i[first + k].z);
                    b.n.push(Beam { a: first + i, b: first + k, l, fy: HUB_K, kind: beam::PANEL });
                }
            }
            let (k, w) = (side * 0.36, side * (x.abs() - 0.24));
            let y = spec.susp.get(["FL", "FR", "RL", "RR"][r]);
            let arm0 = y.map_or([k, 0.24, z + 0.2], |y| y.arm_in[0]);
            let arm1 = y.map_or([k, 0.24, z - 0.2], |y| y.arm_in[1]);
            let strut = y.map_or([w, 0.74, z], |y| y.strut_top);
            let rod = y.map_or([k, 0.32, z - 0.24], |y| y.rod_in);
            let mut links = vec![];
            for (what, at, to, fy) in [
                (LinkKind::Arm, 3, arm0, ARM),
                (LinkKind::Arm, 3, arm1, ARM),
                (LinkKind::Strut, 2, strut, STRUT),
                (LinkKind::Arm, 0, [k, 0.3, z + 0.22], ARM * 0.55),
                (LinkKind::Rod, if rod[2] < z { 1 } else { 0 }, rod, ROD),
                (LinkKind::Arm, 2, [k, 0.6, z], ARM * 0.4),
                (LinkKind::Rod, 0, [w, 0.56, z + 0.1], ROD),
                (LinkKind::Rod, 1, [w, 0.56, z - 0.1], ROD),
            ] {
                let near = nearest(
                    b.i[..first]
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.kind != kind::WHEEL && a.zone != zone::ROOF)
                        .map(|(k, a)| (k, hypot(&[a.x - to[0], a.y - to[1], a.z - to[2]]))),
                    2,
                );
                for (i, _) in near {
                    links.push((what, b.n.len()));
                    let l = dist(&b.i[first + at], &b.i[i]);
                    b.n.push(Beam { a: first + at, b: i, l, fy: fy * 0.5, kind: beam::LINK });
                }
            }
            wheel.push(WheelNodes {
                first, links, x, z, d: [0.0; 3], toe: 0.0, camber: 0.0, torn: 0.0, arm: 0.0, strut: 0.0, rod: 0.0,
                crush: 0.0, around: vec![],
            });
        }
        // Engine and gearbox.
        let mut solids: Vec<Lump> = vec![];
        for core in std::mem::take(&mut b.cores) {
            solids.push(Self::lump(&mut b, &core, car, u));
        }
        if let [r, i] = &solids[..] {
            let k = parts["gearbox"].mounts.iter().find(|m| m.to == "engine").map_or(60.0, |m| m.strength);
            let fy = k * 1e3 * LUMP_JOINT;
            for a in i.first..i.node {
                for (o, l) in nearest((r.first..r.node).map(|q| (q, dist(&b.i[q], &b.i[a]))), 2) {
                    b.n.push(Beam { a, b: o, l, fy, kind: beam::JOINT });
                }
            }
        }
        let nc = b.n.len();
        // Tyres against the metal around them.
        for r in &wheel {
            for k in 0..4 {
                let a = &b.i[r.first + k];
                for j in 0..wheel[0].first {
                    let q = &b.i[j];
                    let inner = (q.z - r.z) * sign(r.z) < 0.0;
                    let n = dist(a, q);
                    if q.zone == zone::ROOF
                        || q.x * r.x < 0.0
                        || n > TYRE_REACH
                        || n < 0.12
                        || (q.kind == kind::FIXED && q.x.abs() > body.w / 2.0 - NODE_R - 0.02)
                    {
                        continue;
                    }
                    let l = f64::min(n, f64::max(a.r + q.r, if inner { n - TYRE_GAP } else { 0.0 }));
                    b.n.push(Beam { a: r.first + k, b: j, l, fy: TYRE_YIELD, kind: beam::TYRE });
                }
            }
        }
        for r in &mut wheel {
            r.around = (0..b.i.len())
                .filter(|&k| {
                    let q = &b.i[k];
                    q.kind == kind::FREE
                        && q.zone != zone::ROOF
                        && q.x * r.x > 0.0
                        && hypot2(q.x - r.x, q.z - r.z) < TYRE_AROUND
                })
                .collect();
        }
        for r in &mut solids {
            const N: f64 = 0.02;
            // The end of the car it sits in.
            let end = if r.z[0] > 0.0 { zone::FRONT } else { zone::REAR };
            for (k, q) in b.i.iter().enumerate() {
                if q.kind != kind::FREE || q.zone != end {
                    continue;
                }
                let side = (q.z > r.z[r.z.len() - 1] + N) as u8
                    | ((q.z < r.z[0] - N) as u8) << 1
                    | ((q.x > r.x[r.x.len() - 1] + N) as u8) << 2
                    | ((q.x < r.x[0] - N) as u8) << 3
                    | ((q.y > r.y[1] + N) as u8) << 4
                    | ((q.y < r.y[0] - N) as u8) << 5;
                if side != 0 {
                    r.list.push(k);
                    r.side.push(side);
                }
            }
        }
        let Builder { i, n, .. } = b;
        let (t, e) = (i.len(), n.len());
        let mut thick = vec![0.0; e];
        let mut span = vec![];
        for (r, k) in n.iter().enumerate() {
            let (p, q) = (&i[k.a], &i[k.b]);
            let (dx, dz) = (p.x - q.x, p.z - q.z);
            if k.kind == beam::TYRE
                || (k.kind != beam::PANEL && k.kind < beam::SOFT)
                || (p.cap != 0.0 && q.cap != 0.0 && p.zone == zone::ROOF)
                || dx * dx + dz * dz < 0.0025
            {
                continue;
            }
            thick[r] = if k.kind != 0 { 0.02 } else { NODE_SPAN };
            span.push(r);
        }
        let p: Vec<f64> = i.iter().flat_map(|q| [q.x, q.y - car.cg.y, q.z - car.cg.z]).collect();
        let mut adj = vec![vec![]; t];
        for (k, q) in n[..nc].iter().enumerate() {
            adj[q.a].push(k);
            adj[q.b].push(k);
        }
        let z = |k: usize| vec![0.0; k];
        Frame {
            n: t,
            nb: e,
            nc,
            wheel,
            solids,
            rest: i.iter().flat_map(|q| [q.x, q.y, q.z]).collect(),
            home: p.clone(),
            p,
            x: z(t * 3),
            xo: z(t * 3),
            vn: z(t * 3),
            u: z(t * 3),
            im: i.iter().map(|q| if q.kind == kind::FIXED { 0.0 } else { 1.0 / q.m }).collect(),
            m: i.iter().map(|q| q.m).collect(),
            rad: i.iter().map(|q| q.r).collect(),
            kind: i.iter().map(|q| q.kind).collect(),
            zone: i.iter().map(|q| q.zone).collect(),
            cap: i.iter().map(|q| q.cap).collect(),
            cap_f: i.iter().map(|q| if q.cap != 0.0 { q.s } else { 0.0 }).collect(),
            jx: z(t * 3),
            jn: z(t * 3),
            gh: z(t * 4),
            gs: vec![0; t],
            g_on: vec![false; t],
            touch: vec![0; t],
            hit: z(t),
            ba: n.iter().map(|b| b.a).collect(),
            bb: n.iter().map(|b| b.b).collect(),
            l0: n.iter().map(|b| b.l).collect(),
            l: n.iter().map(|b| b.l).collect(),
            fy: n.iter().map(|b| b.fy).collect(),
            bk: n.iter().map(|b| b.kind).collect(),
            fold: z(e),
            dead: vec![false; e],
            rods: vec![],
            order: vec![],
            gone: vec![false; t],
            shed: vec![],
            n_dead: 0,
            n_dead_seen: 0,
            n_dead_lump: 0,
            cp: [0.0; 3],
            cq: [0.0; 3],
            cn: [0.0; 3],
            csum: 0.0,
            last_ob: None,
            cap_l: (0..t).filter(|&k| i[k].cap != 0.0).collect(),
            thick,
            span,
            pn: Vec::with_capacity(NODE_PAIRS),
            po: Vec::with_capacity(NODE_PAIRS),
            sn: Vec::with_capacity(BEAM_PAIRS),
            so: Vec::with_capacity(BEAM_PAIRS),
            o: [0.0; MAX_OBS * STRIDE],
            ob_on: [false; MAX_OBS],
            climb: [0; MAX_OBS],
            b: [0.0; 12],
            r: [0.0; 9],
            v0: 0.0,
            held: false,
            sunk: z(t),
            awake: false,
            damaged: false,
            version: 0,
            ground_on: false,
            zone_crush: [0.0; 8],
            wheel_r: radius - 0.1,
            adj,
        }
    }

    fn lump(b: &mut Builder, core: &Core, car: &Car, u: f64) -> Lump {
        let (c, a, l) = (core.a, core.b, core.block);
        let xs = if core.gearbox { vec![c[0], a[0]] } else { vec![c[0], (c[0] + a[0]) / 2.0, a[0]] };
        let ys = vec![c[1], a[1]];
        let mut zs = l.to_vec();
        if l[0] - c[2] > 0.05 {
            zs.insert(0, c[2]);
        }
        if a[2] - l[1] > 0.05 {
            zs.push(a[2]);
        }
        let (k, w, y) = (xs.len(), 2, zs.len());
        let at = |v: f64| zs.iter().position(|z| *z == v).unwrap();
        let (k0, k1) = (at(l[0]), at(l[1]));
        let mass = if core.part.mass != 0.0 { core.part.mass } else { 60.0 };
        let soft = (y - 2) * k * w;
        let hard = k * w * 2 + 1;
        let m_soft = if soft > 0 { mass * LUMP_SOFT / soft as f64 } else { 0.0 };
        let m_hard = (mass - m_soft * soft as f64) / hard as f64;
        let first = b.i.len();
        let cast = |p: usize| p == k0 || p == k1;
        for (p, z) in zs.iter().enumerate() {
            for y in &ys {
                for x in &xs {
                    let m = if cast(p) { m_hard } else { m_soft };
                    b.add(*x, *y, *z, kind::SOLID, zone::SOLID, 0.0, m, 0.03);
                }
            }
        }
        let node = b.add(
            (xs[0] + xs[k - 1]) / 2.0,
            (ys[0] + ys[1]) / 2.0,
            (l[0] + l[1]) / 2.0,
            kind::SOLID,
            zone::SOLID,
            0.0,
            m_hard,
            0.03,
        );
        let n = b.i.len() - first;
        let layer = |p: usize| (p - first) / (k * w);
        for p in first..node {
            if cast(layer(p)) {
                let l = dist(&b.i[p], &b.i[node]);
                b.n.push(Beam { a: p, b: node, l, fy: LUMP_CAST, kind: beam::CAST });
            }
            for f in p + 1..node {
                let (x, t) = (layer(p), layer(f));
                if t - x > 1 || ((p - first) % k).abs_diff((f - first) % k) > 1 {
                    continue;
                }
                let hard = cast(x) && cast(t);
                let l = dist(&b.i[p], &b.i[f]);
                let (fy, kind) = if hard { (LUMP_CAST, beam::CAST) } else { (LUMP_REST, beam::SOFT) };
                b.n.push(Beam { a: p, b: f, l, fy, kind });
            }
        }
        let mounts = &core.part.mounts;
        let ft = if mounts.is_empty() {
            (if core.gearbox { MOUNT_GEARBOX } else { MOUNT_ENGINE }) * 2.5
        } else {
            mounts.iter().fold(0.0, |p, m| p + f64::min(m.strength, 40.0)) * 1e3 * MOUNT_K
        };
        let mut from = vec![];
        for p in [k0, k1] {
            for f in [0, k - 1] {
                from.push(first + f + k * w * p);
                from.push(first + f + k + k * w * p);
            }
        }
        let mut beams = vec![];
        for p in &from {
            let near = nearest(
                (0..first)
                    .filter(|&q| {
                        b.i[q].kind < kind::SOLID && matches!(b.i[q].zone, zone::FRONT | zone::REAR | zone::CELL)
                    })
                    .map(|q| (q, dist(&b.i[q], &b.i[*p]))),
                2,
            );
            for (q, l) in near {
                beams.push(b.n.len());
                b.n.push(Beam { a: *p, b: q, l, fy: ft / (from.len() * 2) as f64, kind: beam::MOUNT });
            }
        }
        let mut h = vec![0.0; 14 + k * 2];
        h[12] = (a[0] - c[0]) / 2.0;
        h[13] = (a[1] - c[1]) / 2.0;
        let nodes = &b.i[first..first + n];
        Lump {
            gearbox: core.gearbox,
            node,
            first,
            n,
            nx: k,
            ny: w,
            nz: y,
            k0,
            k1,
            h,
            stop: nodes
                .iter()
                .map(|q| if q.z < u { q.z - LUMP_SLIDE } else { f64::min(u + 0.02, q.z) } - car.cg.z)
                .collect(),
            zc: u - car.cg.z,
            tun: nodes.iter().flat_map(|q| if q.z >= u { [99.0; 2] } else { [q.x, q.y - car.cg.y] }).collect(),
            x: xs,
            y: ys,
            z: zs,
            beams,
            loose: false,
            out: false,
            list: vec![],
            side: vec![],
        }
    }

    pub fn repair(&mut self) {
        self.l.copy_from_slice(&self.l0);
        self.fold.fill(0.0);
        self.dead.fill(false);
        self.u.fill(0.0);
        self.home.copy_from_slice(&self.p);
        self.hit.fill(0.0);
        for t in &mut self.solids {
            t.loose = false;
            t.out = false;
        }
        self.held = false;
        self.gone.fill(false);
        self.shed.clear();
        self.n_dead = 0;
        self.n_dead_seen = 0;
        self.n_dead_lump = 0;
        self.awake = false;
        self.damaged = false;
        self.version += 1;
        self.measure();
    }

    pub fn wake(&mut self, cg: &[f64; 3], q: &[f64; 4], v: &[f64; 3], w: &[f64; 3]) {
        if self.awake {
            return;
        }
        self.awake = true;
        self.ground_on = false;
        self.v0 = hypot(v);
        self.rotate(q);
        let o = self.r;
        for f in 0..self.n {
            let u = f * 3;
            let p: [f64; 3] = std::array::from_fn(|k| self.p[u + k] + self.u[u + k]);
            let d = o[0] * p[0] + o[1] * p[1] + o[2] * p[2];
            let y = o[3] * p[0] + o[4] * p[1] + o[5] * p[2];
            let x = o[6] * p[0] + o[7] * p[1] + o[8] * p[2];
            self.x[u] = cg[0] + d;
            self.x[u + 1] = cg[1] + y;
            self.x[u + 2] = cg[2] + x;
            self.vn[u] = v[0] + w[1] * x - w[2] * y;
            self.vn[u + 1] = v[1] + w[2] * d - w[0] * x;
            self.vn[u + 2] = v[2] + w[0] * y - w[1] * d;
        }
    }

    /// Moves a fallen post ahead until it no longer overlaps the car.
    pub fn clear(&self, t: &mut Ob) -> bool {
        let (f, u) = (t.ux, t.uz);
        if f == 0.0 && u == 0.0 {
            return false;
        }
        let e = &self.x;
        let mut g = 0.0;
        while g < 0.4 {
            let gap = |x: f64, y: f64, z: f64, v: f64| {
                let (a, b) = (t.x - x, t.z - z);
                let q = v * v - a * a - b * b;
                if q <= 0.0 || y < t.y - 0.3 || y > t.y + t.h + v - t.r {
                    return 0.0;
                }
                let w = a * f + b * u;
                (w * w + q).sqrt() - w
            };
            let mut m = 0.0;
            for d in 0..self.n {
                if self.im[d] > 0.0 && !self.gone[d] {
                    m = f64::max(m, gap(e[d * 3], e[d * 3 + 1], e[d * 3 + 2], t.r + self.rad[d]));
                }
            }
            for &v in &self.span {
                if self.dead[v] || self.gone[self.ba[v]] {
                    continue;
                }
                let (x, b) = (self.ba[v] * 3, self.bb[v] * 3);
                let (y, w) = (e[b] - e[x], e[b + 2] - e[x + 2]);
                let s = ((t.x - e[x]) * y + (t.z - e[x + 2]) * w) / (y * y + w * w + 1e-9);
                if s > 0.02 && s < 0.98 {
                    let h = e[x + 1] + (e[b + 1] - e[x + 1]) * s;
                    m = f64::max(m, gap(e[x] + y * s, h, e[x + 2] + w * s, t.r + self.thick[v]));
                }
            }
            if m < 1e-4 {
                return true;
            }
            m += 0.002;
            t.x += f * m;
            t.z += u * m;
            g += m;
        }
        false
    }

    pub fn shift(&mut self, d: [f64; 3]) {
        for p in self.x.chunks_exact_mut(3) {
            p[0] += d[0];
            p[1] += d[1];
            p[2] += d[2];
        }
    }

    fn rotate(&mut self, t: &[f64; 4]) {
        let [i, n, r, o] = *t;
        self.r = [
            1.0 - 2.0 * (n * n + r * r),
            2.0 * (i * n - o * r),
            2.0 * (i * r + o * n),
            2.0 * (i * n + o * r),
            1.0 - 2.0 * (i * i + r * r),
            2.0 * (n * r - o * i),
            2.0 * (i * r - o * n),
            2.0 * (n * r + o * i),
            1.0 - 2.0 * (i * i + n * n),
        ];
    }

    /// Finds the ground under the masses.
    pub fn ground(&mut self, stage: &crate::stage::Stage, up: f64, dt: f64) {
        let fresh = !self.ground_on;
        self.ground_on = true;
        for c in 0..self.n {
            let f = self.kind[c];
            let u = c * 3;
            let was = !fresh && self.g_on[c];
            self.g_on[c] = false;
            if f == kind::FIXED || (f == kind::WHEEL && up > 0.45) || f == kind::SOLID {
                continue;
            }
            let (x, y, z) = (self.x[u], self.x[u + 1], self.x[u + 2]);
            let e = stage.ground(x, z);
            let g = (y - e.h) * e.ny - self.rad[c];
            if g > 0.45 {
                continue;
            }
            self.g_on[c] = true;
            self.gs[c] = e.surf & 7;
            let m = 1.0 / hypot(&[e.nx, e.ny, e.nz]);
            self.sunk[c] = f64::max(0.0, if was { f64::min(self.sunk[c] - RISE * dt, -g) } else { -g });
            let l = &mut self.gh[c * 4..c * 4 + 4];
            l[0] = e.nx * m;
            l[1] = e.ny * m;
            l[2] = e.nz * m;
            l[3] = (x * e.nx + e.h * e.ny + z * e.nz) * m - self.sunk[c];
        }
    }

    /// One step of `t` seconds. Returns the change in speed the contacts gave the body.
    pub fn step(&mut self, t: f64, e: Rigid, obs: &mut [Ob], strength: f64) -> f64 {
        let a = t / 2.0;
        let inv = 1.0 / a;
        let a2 = a * a;
        self.rotate(e.q);
        for k in 0..3 {
            self.b[k] = e.cg[k];
            self.b[k + 3] = e.v[k];
            self.b[k + 6] = e.w[k];
            self.b[k + 9] = e.inertia[k];
        }
        self.jx.fill(0.0);
        self.jn.fill(0.0);
        let mut hit = false;
        let mut last = None;
        let n = obs.len().min(MAX_OBS);
        let mut ghosts = false;
        for (k, b) in obs[..n].iter().enumerate() {
            self.ob_on[k] = !b.down;
            let g = b.ghost.is_some();
            let q = [
                b.x,
                b.z,
                b.y,
                if b.h != 0.0 { b.h } else { 2.0 },
                b.r,
                b.mass,
                if g { b.vx } else { 0.0 },
                if g { b.vz } else { 0.0 },
                g as u8 as f64,
            ];
            self.o[k * STRIDE..(k + 1) * STRIDE].copy_from_slice(&q);
            ghosts |= g;
        }
        self.pn.clear();
        self.po.clear();
        self.sn.clear();
        self.so.clear();
        if n > 0 {
            self.near_nodes(n, t);
            if !self.pn.is_empty() {
                self.near_beams(n, t);
            }
        }
        for et in 0..2 {
            let back = (1 - et) as f64 * a;
            let at: [f64; 3] = std::array::from_fn(|k| self.b[k] - self.b[k + 3] * back);
            self.integrate(&at, -9.81 * a, a);
            self.stiffen(strength, a2);
            for pass in 0..3 {
                self.beams();
                self.caps(&at, strength, a2);
                if pass != 1 {
                    for k in 0..self.solids.len() {
                        if !self.solids[k].out {
                            self.lump_shape(k);
                            self.lump_contact(k, 0.05);
                            self.lump_stop(k, &at);
                        }
                    }
                }
                if !self.pn.is_empty() {
                    let mut o = self.hit_nodes(inv);
                    if !self.sn.is_empty() {
                        o = o.max(self.hit_beams(inv));
                    }
                    if o.is_some() {
                        last = o;
                        hit = true;
                    }
                }
                if self.ground_on && self.hit_ground(a2, inv) {
                    hit = true;
                }
            }
            for k in 0..self.n {
                if self.im[k] != 0.0 && !self.gone[k] {
                    for q in k * 3..k * 3 + 3 {
                        self.vn[q] = (self.x[q] - self.xo[q]) * inv;
                    }
                }
            }
            if let Some(broke) = self.yield_beams() {
                self.damaged = true;
                self.n_dead += broke;
            }
            if self.n_dead != self.n_dead_lump {
                self.n_dead_lump = self.n_dead;
                for k in 0..self.solids.len() {
                    if !self.solids[k].out {
                        self.last_mounts(k);
                    }
                }
            }
            if self.dent_cabin(&at) {
                self.damaged = true;
            }
            if ghosts {
                for q in self.o[..n * STRIDE].chunks_exact_mut(STRIDE) {
                    if q[8] > 0.0 {
                        q[0] += q[6] * a;
                        q[1] += q[7] * a;
                    }
                }
            }
        }
        if let Some(k) = last {
            self.last_ob = Some(obs[k]);
        }
        if ghosts {
            for (b, q) in obs.iter_mut().zip(self.o.chunks_exact(STRIDE)) {
                if b.ghost.is_some() {
                    (b.x, b.z, b.vx, b.vz) = (q[0], q[1], q[6], q[7]);
                }
            }
        }
        let speed = (self.b[3] * self.b[3] + self.b[4] * self.b[4] + self.b[5] * self.b[5]).sqrt();
        let most = 9.0 + 1.25 * speed + self.v0;
        for k in 0..self.n {
            if self.im[k] == 0.0 || self.gone[k] {
                continue;
            }
            let v = &mut self.vn[k * 3..k * 3 + 3];
            let a = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            if a > most * most {
                let l = most / a.sqrt();
                v.iter_mut().for_each(|x| *x *= l);
            }
        }
        let lt = 1.0 / e.mass;
        let mut sum = 0.0;
        if hit {
            sum = self.push_body(lt);
            for k in 0..3 {
                e.v[k] = self.b[k + 3];
                e.w[k] = self.b[k + 6];
            }
        }
        self.csum += sum;
        let r = self.r;
        for h in 0..self.n {
            if self.gone[h] {
                continue;
            }
            let c = h * 3;
            let (f, u, p) = (self.x[c] - self.b[0], self.x[c + 1] - self.b[1], self.x[c + 2] - self.b[2]);
            self.u[c] = r[0] * f + r[3] * u + r[6] * p - self.p[c];
            self.u[c + 1] = r[1] * f + r[4] * u + r[7] * p - self.p[c + 1];
            self.u[c + 2] = r[2] * f + r[5] * u + r[8] * p - self.p[c + 2];
        }
        self.version += 1;
        sum * lt
    }

    /// Whether a mass belongs to a wheel that is rolling over obstacle `ob`.
    #[inline]
    fn rolls(&self, node: usize, ob: usize) -> bool {
        let (d, p) = (self.climb[ob], self.wheel[0].first);
        d != 0 && node >= p && node < p + 16 && (d >> ((node - p) >> 2)) & 1 != 0
    }

    fn near_nodes(&mut self, n: usize, t: f64) {
        let (s, v) = (&self.x, &self.vn);
        for m in 0..n {
            if !self.ob_on[m] {
                continue;
            }
            let o = &self.o[m * STRIDE..];
            let (x, b, y) = (o[0], o[1], o[4] + 0.3);
            for w in 0..self.n {
                if self.pn.len() >= NODE_PAIRS {
                    break;
                }
                if self.im[w] == 0.0 || self.gone[w] || self.rolls(w, m) {
                    continue;
                }
                let (dx, dz) = (s[w * 3] - x, s[w * 3 + 2] - b);
                let r = y + self.rad[w] + v[w * 3].abs() * t + v[w * 3 + 2].abs() * t;
                if dx * dx + dz * dz < r * r {
                    self.pn.push(w);
                    self.po.push(m);
                }
            }
        }
    }

    fn near_beams(&mut self, n: usize, t: f64) {
        let (s, v) = (&self.x, &self.vn);
        for d in 0..n {
            let o = &self.o[d * STRIDE..];
            if !self.ob_on[d] || o[4] > 0.6 {
                continue;
            }
            let (x, b, y) = (o[0], o[1], o[4] + 0.22);
            for &k in &self.span {
                if self.sn.len() >= BEAM_PAIRS {
                    break;
                }
                let m = self.ba[k];
                if self.dead[k] || self.gone[m] || self.rolls(m, d) {
                    continue;
                }
                let (p, q) = (m * 3, self.bb[k] * 3);
                let (e, f) = (s[p] - x, s[p + 2] - b);
                let (z, w) = (s[q] - s[p], s[q + 2] - s[p + 2]);
                let r = clamp(-(e * z + f * w) / (z * z + w * w + 1e-9), 0.0, 1.0);
                let (i, c) = (e + z * r, f + w * r);
                let a = y + (v[p].abs() + v[p + 2].abs()) * t;
                if i * i + c * c < a * a {
                    self.sn.push(k);
                    self.so.push(d);
                }
            }
        }
    }

    fn integrate(&mut self, at: &[f64; 3], fall: f64, t: f64) {
        let o = self.r;
        for p in 0..self.n {
            if self.gone[p] {
                continue;
            }
            let g = p * 3;
            if self.im[p] == 0.0 {
                let (m, d, v) = (self.home[g], self.home[g + 1], self.home[g + 2]);
                self.x[g] = at[0] + o[0] * m + o[1] * d + o[2] * v;
                self.x[g + 1] = at[1] + o[3] * m + o[4] * d + o[5] * v;
                self.x[g + 2] = at[2] + o[6] * m + o[7] * d + o[8] * v;
                continue;
            }
            self.vn[g + 1] += fall;
            for k in g..g + 3 {
                self.xo[k] = self.x[k];
                self.x[k] += self.vn[k] * t;
            }
        }
    }

    /// Works out how firmly each beam holds; that only changes when metal gives way.
    fn stiffen(&mut self, strength: f64, a2: f64) {
        self.rods.clear();
        if self.order.is_empty() {
            self.order = spread(self.n, self.ba.iter().copied().zip(self.bb.iter().copied()));
        }
        for &x in &self.order {
            let x = x as usize;
            if self.dead[x] {
                continue;
            }
            let (a, b) = (self.ba[x], self.bb[x]);
            let (wa, wb) = (self.im[a], self.im[b]);
            let z = self.l[x] / self.l0[x];
            let d = self.fy[x] * strength * (1.0 - (1.0 - SOFTEN) * f64::min(1.0, self.fold[x] * 3.0));
            let push = if z < DENSE + 0.12 {
                self.fy[x] * strength * (1.0 + (DENSE_K - 1.0) * clamp((DENSE + 0.12 - z) / 0.12, 0.0, 1.5))
            } else {
                d
            };
            let hold = |d: f64| [d * a2, wa + wb + 1.0 / (d / ELASTIC * a2)];
            self.rods.push(Rod {
                a: a as u32,
                b: b as u32,
                l: self.l[x],
                wa,
                wb,
                pull: (x < self.nc).then(|| hold(d * TENSION)),
                push: hold(push),
            });
        }
    }

    fn beams(&mut self) {
        let s = self.x.as_chunks_mut::<3>().0;
        for r in &self.rods {
            let (ia, ib) = (r.a as usize, r.b as usize);
            let (a, b) = (s[ia], s[ib]);
            let m = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt() + 1e-9;
            let k = e - r.l;
            let [most, give] = if k > 0.0 {
                let Some(pull) = r.pull else { continue };
                pull
            } else {
                r.push
            };
            let c = (k / give).min(most).max(-most) / e;
            s[ia] = std::array::from_fn(|j| a[j] + m[j] * c * r.wa);
            s[ib] = std::array::from_fn(|j| b[j] - m[j] * c * r.wb);
        }
    }

    /// Holds the cabin's masses at their places.
    fn caps(&mut self, at: &[f64; 3], strength: f64, a2: f64) {
        let (s, e, i, a) = (&mut self.x, &self.home, &self.p, &self.r);
        for &m in &self.cap_l {
            let d = m * 3;
            let (v, x, b) = (e[d], e[d + 1], e[d + 2]);
            let y = at[0] + a[0] * v + a[1] * x + a[2] * b - s[d];
            let w = at[1] + a[3] * v + a[4] * x + a[5] * b - s[d + 1];
            let q = at[2] + a[6] * v + a[7] * x + a[8] * b - s[d + 2];
            let l = (y * y + w * w + q * q).sqrt();
            if l < 1e-6 {
                continue;
            }
            let (f, t, g) = (v - i[d], x - i[d + 1], b - i[d + 2]);
            let k = self.cap[m] - (f * f + t * t + g * g).sqrt();
            let z = self.cap_f[m] * strength * if k < 0.012 { 14.0 } else { 1.0 };
            let c = ELASTIC / (z * a2);
            let mut r = l / (self.im[m] + c);
            if r > z * a2 {
                r = z * a2;
            }
            r *= self.im[m] / l;
            s[d] += y * r;
            s[d + 1] += w * r;
            s[d + 2] += q * r;
        }
    }

    fn lump_shape(&mut self, which: usize) {
        let q = &mut self.solids[which];
        fit_lump(&self.x, q.first, [q.nx, q.ny, q.nz], [q.k0, q.k1], &mut q.h);
    }

    /// Keeps bodywork out of a lump.
    fn lump_contact(&mut self, which: usize, u: f64) {
        let s = &mut self.x;
        let l = &self.solids[which];
        let (r, o, a, f) = (l.first, l.nx, l.ny, &l.h);
        let (h, c) = (l.k0, l.k1);
        let p = o * a;
        let (g, m) = (f[12], f[13]);
        for (&v, &sides) in l.list.iter().zip(&l.side) {
            if self.gone[v] {
                continue;
            }
            let x = v * 3;
            let (b, y, w) = (s[x] - f[0], s[x + 1] - f[1], s[x + 2] - f[2]);
            let sx = b * f[3] + y * f[4] + w * f[5];
            if sx > g + u || sx < -g - u {
                continue;
            }
            let sy = b * f[6] + y * f[7] + w * f[8];
            if sy > m + u || sy < -m - u {
                continue;
            }
            let sz = b * f[9] + y * f[10] + w * f[11];
            let t = clamp((sx / g + 1.0) / 2.0, 0.0, 1.0) * (o - 1) as f64;
            let e = usize::min(o - 2, t.floor() as usize);
            let k = t - e as f64;
            let z = f[14 + e] * (1.0 - k) + f[15 + e] * k + u;
            let d = f[14 + o + e] * (1.0 - k) + f[15 + o + e] * k - u;
            if sz > z || sz < d {
                continue;
            }
            let (mut i, mut c_) = (9.0, 0);
            for (bit, depth) in [
                (1, z - sz),
                (2, sz - d),
                (4, g + u - sx),
                (8, sx + g + u),
                (16, m + u - sy),
                (32, sy + m + u),
            ] {
                if sides & bit != 0 && (bit == 1 || depth < i) {
                    i = depth;
                    c_ = bit;
                }
            }
            if c_ == 0 {
                continue;
            }
            if i > 0.08 {
                i = 0.08;
            }
            let ax = if c_ < 4 { 9 } else if c_ < 16 { 3 } else { 6 };
            let dir = if matches!(c_, 2 | 8 | 32) { -1.0 } else { 1.0 };
            let n: [f64; 3] = std::array::from_fn(|j| f[ax + j] * dir);
            let q = clamp((sy / m + 1.0) / 2.0, 0.0, 1.0);
            let kz = clamp(sz / f64::max(0.02, z - d) + 0.5, 0.0, 1.0);
            // The four corners of the face that share the push.
            let (corner, s1, s2);
            if c_ < 4 {
                let w = r + e + if c_ == 1 { p * (l.nz - 1) } else { 0 };
                corner = [w, w + 1, w + o * (a - 1), w + o * (a - 1) + 1];
                (s1, s2) = (k, q);
            } else if c_ < 16 {
                let w = r + if c_ == 4 { o - 1 } else { 0 } + p * h;
                let y = w + p * (c - h);
                corner = [w, y, w + o * (a - 1), y + o * (a - 1)];
                (s1, s2) = (kz, q);
            } else {
                let w = r + e + p * h + if c_ == 16 { o * (a - 1) } else { 0 };
                corner = [w, w + 1, w + p * (c - h), w + p * (c - h) + 1];
                (s1, s2) = (k, kz);
            }
            let share = [(1.0 - s1) * (1.0 - s2), s1 * (1.0 - s2), (1.0 - s1) * s2, s1 * s2];
            let im = &self.im;
            let mut sum = im[v];
            for j in 0..4 {
                sum += share[j] * share[j] * im[corner[j]];
            }
            let xt = i / sum;
            let y = xt * im[v];
            for j in 0..3 {
                s[x + j] += n[j] * y;
            }
            for (at, share) in corner.iter().zip(share) {
                let y = -xt * share * im[*at];
                for j in 0..3 {
                    s[at * 3 + j] += n[j] * y;
                }
            }
        }
    }

    /// Keeps a lump out of the cabin, except in the tunnel.
    fn lump_stop(&mut self, which: usize, at: &[f64; 3]) {
        let (s, o) = (&mut self.x, &self.r);
        let l = &self.solids[which];
        for c in 0..l.n {
            let f = (l.first + c) * 3;
            let (u, p, g) = (s[f] - at[0], s[f + 1] - at[1], s[f + 2] - at[2]);
            let m = o[2] * u + o[5] * p + o[8] * g;
            let d = l.stop[c] - m;
            if d > 0.0 {
                s[f] += o[2] * d;
                s[f + 1] += o[5] * d;
                s[f + 2] += o[8] * d;
            }
            if l.tun[c * 2] > 90.0 || m > l.zc {
                continue;
            }
            let v = o[0] * u + o[3] * p + o[6] * g - l.tun[c * 2];
            let x = o[1] * u + o[4] * p + o[7] * g - l.tun[c * 2 + 1];
            let v = if v > 0.05 { 0.05 - v } else if v < -0.05 { -0.05 - v } else { 0.0 };
            let x = if x > 0.04 { 0.04 - x } else { 0.0 };
            if v != 0.0 || x != 0.0 {
                s[f] += o[0] * v + o[1] * x;
                s[f + 1] += o[3] * v + o[4] * x;
                s[f + 2] += o[6] * v + o[7] * x;
            }
        }
    }

    /// Pushes a mass out along `n` by `depth`, with friction.
    #[inline]
    fn push_node(&mut self, node: usize, n: [f64; 3], depth: f64, rub: f64, inv: f64) {
        let p = node * 3;
        let mut g: [f64; 3] = std::array::from_fn(|k| self.x[p + k] - self.xo[p + k]);
        let v = g[0] * n[0] + g[1] * n[1] + g[2] * n[2];
        for k in 0..3 {
            g[k] -= v * n[k];
        }
        let x = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let b = if x > 1e-9 { f64::min(1.0, rub * depth / x) } else { 0.0 };
        let m = self.m[node] * inv;
        for k in 0..3 {
            let y = n[k] * depth - g[k] * b;
            let j = n[k] * depth * m;
            self.x[p + k] += y;
            self.jx[p + k] += y * m;
            self.jn[p + k] += j;
            self.cn[k] += j;
        }
    }

    fn hit_nodes(&mut self, inv: f64) -> Option<usize> {
        let mut last = None;
        for m in 0..self.pn.len() {
            let (d, ob) = (self.pn[m], self.po[m]);
            let v = ob * STRIDE;
            let x = d * 3;
            let b = self.rad[d];
            let l = &self.o;
            let y = l[v + 2];
            let (w, s) = (self.x[x] - l[v], self.x[x + 2] - l[v + 1]);
            let r = b + l[v + 4];
            let q = w * w + s * s;
            if q >= r * r {
                continue;
            }
            let t = y + l[v + 3] + b - self.x[x + 1];
            if t <= 0.0 || self.x[x + 1] < y - 0.3 {
                continue;
            }
            let e = q.sqrt() + 1e-9;
            let (mut n, mut depth) = ([w / e, 0.0, s / e], r - e);
            if t < depth && t < 0.25 {
                n = [0.0, 1.0, 0.0];
                depth = t;
            }
            if l[v + 8] > 0.0 {
                self.push_ghost(v, d, n, depth, inv);
            } else {
                self.push_node(d, n, depth, BARK, inv);
            }
            self.touch[d] = 1;
            last = Some(ob);
        }
        last
    }

    /// A mass against a loose post: both move.
    fn push_ghost(&mut self, v: usize, node: usize, n: [f64; 3], h: f64, inv: f64) {
        let u = node * 3;
        let (p, own) = (self.o[v + 5], self.m[node]);
        let g = h * p / (p + own);
        let mut m: [f64; 3] = std::array::from_fn(|k| self.x[u + k] - self.xo[u + k]);
        let x = m[0] * n[0] + m[1] * n[1] + m[2] * n[2];
        for k in 0..3 {
            m[k] -= x * n[k];
        }
        let b = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        let y = if b > 1e-9 { f64::min(1.0, BARK * g / b) } else { 0.0 };
        let w: [f64; 3] = std::array::from_fn(|k| n[k] * g - m[k] * y);
        for k in 0..3 {
            self.x[u + k] += w[k];
        }
        let (a, t) = (w[0] * own / p, w[2] * own / p);
        self.o[v] -= a;
        self.o[v + 1] -= t;
        self.o[v + 6] -= a * inv;
        self.o[v + 7] -= t * inv;
    }

    fn hit_beams(&mut self, inv: f64) -> Option<usize> {
        let mut last = None;
        for x in 0..self.sn.len() {
            let (b, ob) = (self.sn[x], self.so[x]);
            if self.dead[b] {
                continue;
            }
            let y = ob * STRIDE;
            let (w, s) = (self.ba[b], self.bb[b]);
            let (m, q) = (w * 3, s * 3);
            let p = &mut self.x;
            let f = &mut self.o;
            let (t, e) = (p[m] - f[y], p[m + 2] - f[y + 1]);
            let (k, z) = (p[q] - p[m], p[q + 2] - p[m + 2]);
            let d = k * k + z * z;
            if d < 1e-5 {
                continue;
            }
            let r = -(t * k + e * z) / d;
            if !(0.02..=0.98).contains(&r) {
                continue;
            }
            let (i, c) = (t + k * r, e + z * r);
            let a = self.thick[b];
            let l = f[y + 4] + a;
            let o = i * i + c * c;
            if o >= l * l {
                continue;
            }
            let n = p[m + 1] + (p[q + 1] - p[m + 1]) * r;
            let h = f[y + 2] + f[y + 3] + a - n;
            if h <= 0.0 || n < f[y + 2] - 0.3 {
                continue;
            }
            let g = o.sqrt() + 1e-9;
            let (mut nrm, mut j) = ([i / g, 0.0, c / g], l - g);
            if h < j && h < 0.25 {
                nrm = [0.0, 1.0, 0.0];
                j = h;
            }
            let zz = 1.0 - r;
            let (ma, mb) = (self.im[w], self.im[s]);
            let jj = if f[y + 8] > 0.0 { 1.0 / f[y + 5] } else { 0.0 };
            let lt = f64::max(zz * zz * ma + r * r * mb, 0.07 * (ma + mb)) + jj;
            let et = j / lt;
            let mut v: [f64; 3] = std::array::from_fn(|k| {
                (p[m + k] - self.xo[m + k]) * zz + (p[q + k] - self.xo[q + k]) * r
            });
            let it = v[0] * nrm[0] + v[1] * nrm[1] + v[2] * nrm[2];
            for k in 0..3 {
                v[k] -= it * nrm[k];
            }
            let at = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let dt = if at > 1e-9 { f64::min(BARK * et, at / lt) / at } else { 0.0 };
            let ft: [f64; 3] = std::array::from_fn(|k| nrm[k] * et - v[k] * dt);
            for k in 0..3 {
                p[m + k] += ft[k] * zz * ma;
                p[q + k] += ft[k] * r * mb;
            }
            self.touch[w] = 1;
            self.touch[s] = 1;
            last = Some(ob);
            if jj > 0.0 {
                f[y] -= ft[0] * jj;
                f[y + 1] -= ft[2] * jj;
                f[y + 6] -= ft[0] * jj * inv;
                f[y + 7] -= ft[2] * jj * inv;
                continue;
            }
            let (ga, gb, gf) = (zz * inv, r * inv, et * inv);
            for k in 0..3 {
                self.jx[m + k] += ft[k] * ga;
                self.jx[q + k] += ft[k] * gb;
                self.jn[m + k] += nrm[k] * et * ga;
                self.jn[q + k] += nrm[k] * et * gb;
                self.cn[k] += nrm[k] * gf;
            }
        }
        last
    }

    fn hit_ground(&mut self, a2: f64, inv: f64) -> bool {
        let mut hit = false;
        for y in 0..self.n {
            if !self.g_on[y] {
                continue;
            }
            let (w, s) = (y * 3, y * 4);
            let l = [self.gh[s], self.gh[s + 1], self.gh[s + 2]];
            let m = self.gh[s + 3] + self.rad[y]
                - (self.x[w] * l[0] + self.x[w + 1] * l[1] + self.x[w + 2] * l[2]);
            if m > 0.0 {
                let surf = self.gs[y] as usize;
                let hard = if self.kind[y] == kind::WHEEL { RIM } else { 1.0 };
                let t = DIG[surf] * hard * a2 * self.im[y] * (1.0 + m * 12.0);
                self.push_node(y, l, if m < t { m } else { t }, SLIDE[surf], inv);
                hit = true;
                self.touch[y] = 2;
            }
        }
        hit
    }

    /// Bends what is past its limit. `None` when nothing bent, else how many broke.
    fn yield_beams(&mut self) -> Option<u32> {
        const H: f64 = ELASTIC;
        let (mut broke, mut bent) = (0, false);
        let s = &self.x;
        for m in 0..self.nb {
            let kind = self.bk[m];
            if self.dead[m] || kind == beam::CAST {
                continue;
            }
            let (d, v) = (self.ba[m] * 3, self.bb[m] * 3);
            let (x, b, y) = (s[v] - s[d], s[v + 1] - s[d + 1], s[v + 2] - s[d + 2]);
            let w = (x * x + b * b + y * y).sqrt();
            let q = w - self.l[m];
            let r = self.l0[m];
            if kind == beam::TYRE {
                if q < -H {
                    self.l[m] = f64::max(w + H, r * TYRE_FLAT);
                    bent = true;
                }
                continue;
            }
            if kind == beam::SOFT {
                if !(-H..=H).contains(&q) {
                    self.l[m] = clamp(if q > 0.0 { w - H } else { w + H }, r * 0.2, r * 1.3);
                    bent = true;
                }
                continue;
            }
            if q > H {
                self.l[m] = w - H;
                bent = true;
                if self.l[m] > r * (1.0 + if kind == beam::LINK { ARM_TEAR } else { TEAR }) {
                    self.dead[m] = true;
                    broke += 1;
                }
                self.fold[m] += (q - H) / r;
            } else if q < -H {
                self.l[m] = f64::max(w + H, r * 0.12);
                self.fold[m] -= (q + H) / r;
                bent = true;
            } else {
                continue;
            }
            if !self.dead[m] && self.fold[m] > SNAP[kind as usize] {
                self.dead[m] = true;
                broke += 1;
            }
        }
        bent.then_some(broke)
    }

    /// Moves the places the cabin's masses are held at, within their limits.
    fn dent_cabin(&mut self, at: &[f64; 3]) -> bool {
        const H: f64 = ELASTIC;
        let mut c = false;
        let (s, e, i, r) = (&self.x, &mut self.home, &self.p, &self.r);
        for &u in &self.cap_l {
            let p = u * 3;
            let (g, m, d) = (s[p] - at[0], s[p + 1] - at[1], s[p + 2] - at[2]);
            let v = r[0] * g + r[3] * m + r[6] * d;
            let x = r[1] * g + r[4] * m + r[7] * d;
            let b = r[2] * g + r[5] * m + r[8] * d;
            let y = [v - e[p], x - e[p + 1], b - e[p + 2]];
            let m = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
            if m > H {
                let k = (m - H) / m;
                let mut t: [f64; 3] = std::array::from_fn(|j| e[p + j] + y[j] * k - i[p + j]);
                let z = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
                if z > self.cap[u] {
                    let d = self.cap[u] / z;
                    t = t.map(|v| v * d);
                }
                for j in 0..3 {
                    e[p + j] = i[p + j] + t[j];
                }
                c = true;
            }
        }
        c
    }

    /// Gives the body the impulses the masses received.
    fn push_body(&mut self, l: f64) -> f64 {
        let (r, e) = (&self.r, &self.x);
        let n = &mut self.b;
        let g = [n[0], n[1], n[2]];
        let ine = [n[9], n[10], n[11]];
        let mut u = 0.0;
        for y in 0..self.n {
            let w = y * 3;
            let mut s: [f64; 3] = std::array::from_fn(|k| self.jn[w + k]);
            let mut t = 1.0;
            let rest: [f64; 3] = std::array::from_fn(|k| self.jx[w + k] - s[k]);
            let [d, rr, i] = std::array::from_fn(|k| e[w + k] - g[k]);
            // The push first, then the friction it allows.
            for c in 0..2 {
                if c == 1 {
                    s = rest.map(|v| v * t);
                }
                let a = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                if a < 1e-6 {
                    if c == 0 {
                        break;
                    }
                    continue;
                }
                let (lx, o, z) = (s[0] / a, s[1] / a, s[2] / a);
                let h = (n[3] + n[7] * i - n[8] * rr) * lx
                    + (n[4] + n[8] * d - n[6] * i) * o
                    + (n[5] + n[6] * rr - n[7] * d) * z;
                let (q, k, w1) = (rr * z - i * o, i * lx - d * z, d * o - rr * lx);
                let y1 = q * r[0] + k * r[3] + w1 * r[6];
                let j = q * r[1] + k * r[4] + w1 * r[7];
                let zz = q * r[2] + k * r[5] + w1 * r[8];
                let inv = l + y1 * y1 / ine[0] + j * j / ine[1] + zz * zz / ine[2];
                let most = if c == 1 { -h } else { -h * (1.0 + if h < -2.0 { REBOUND } else { 0.0 }) + 0.1 };
                let most = f64::max(0.0, most / inv);
                let k = if a > most { most / a } else { 1.0 };
                s = s.map(|v| v * k);
                if c == 0 {
                    t = k;
                }
                if k == 0.0 {
                    if c == 0 {
                        break;
                    }
                    continue;
                }
                for k in 0..3 {
                    n[3 + k] += s[k] * l;
                }
                let (tx, ty, tz) = (rr * s[2] - i * s[1], i * s[0] - d * s[2], d * s[1] - rr * s[0]);
                let xt = (tx * r[0] + ty * r[3] + tz * r[6]) / ine[0];
                let yt = (tx * r[1] + ty * r[4] + tz * r[7]) / ine[1];
                let it = (tx * r[2] + ty * r[5] + tz * r[8]) / ine[2];
                n[6] += xt * r[0] + yt * r[1] + it * r[2];
                n[7] += xt * r[3] + yt * r[4] + it * r[5];
                n[8] += xt * r[6] + yt * r[7] + it * r[8];
                let at = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                self.hit[y] += at;
                u += at;
                for k in 0..3 {
                    self.cp[k] += e[w + k] * at;
                    self.cq[k] += s[k];
                }
            }
        }
        u
    }

    /// When half of a lump's mounts are gone, the rest go too.
    fn last_mounts(&mut self, k: usize) {
        let beams = &self.solids[k].beams;
        let e = beams.iter().filter(|b| self.dead[**b]).count();
        if e as f64 >= beams.len() as f64 * HOLD && e < beams.len() {
            for b in beams {
                if !self.dead[*b] {
                    self.dead[*b] = true;
                    self.n_dead += 1;
                }
            }
        }
    }

    /// Works out how far each corner and zone is pushed in.
    /// Where a wheel is now, from where it belongs.
    pub fn hub(&self, i: usize) -> [f64; 3] {
        middle(&self.u, self.wheel[i].first * 3)
    }
    pub fn measure(&mut self) {
        let t = &self.u;
        for r in &mut self.wheel {
            let o = r.first * 3;
            let a = 2.0 * self.wheel_r;
            r.d = middle(t, o);
            r.toe = atan2(t[o] - t[o + 3], a + t[o + 2] - t[o + 5]);
            r.camber = atan2(t[o + 6] - t[o + 9], a + t[o + 7] - t[o + 10]);
            let torn = |want: Option<LinkKind>| {
                let of = r.links.iter().filter(|(k, _)| want.is_none_or(|w| w == *k));
                let (n, dead) = of.fold((0, 0), |(n, d), (_, b)| (n + 1, d + self.dead[*b] as u32));
                dead as f64 / n as f64
            };
            let (all, arm, strut, rod) =
                (torn(None), torn(Some(LinkKind::Arm)), torn(Some(LinkKind::Strut)), torn(Some(LinkKind::Rod)));
            (r.torn, r.arm, r.strut, r.rod) = (all, arm, strut, rod);
            let mut top = [0.0; 3];
            for &s in &r.around {
                insert(&mut top, hypot(&t[s * 3..s * 3 + 3]));
            }
            r.crush = (top[0] + top[1] + top[2]) / 3.0;
        }
        self.zone_crush = [0.0; 8];
        for n in 0..self.n {
            if self.kind[n] == kind::FREE {
                let z = &mut self.zone_crush[self.zone[n] as usize];
                *z = f64::max(*z, hypot(&t[n * 3..n * 3 + 3]));
            }
        }
    }

    /// How much the metal inside a box is deformed.
    pub fn squeeze(&self, t: &Bounds) -> f64 {
        const E: f64 = 0.06;
        let r = &self.rest;
        let mut top = [0.0; 3];
        for h in 0..self.nb {
            if self.bk[h] != beam::PANEL {
                continue;
            }
            let (c, f) = (self.ba[h] * 3, self.bb[h] * 3);
            let inside = (0..3).all(|k| {
                let u = (r[c + k] + r[f + k]) / 2.0;
                !(u < t.min[k] - E || u > t.max[k] + E)
            });
            if inside {
                let m = if self.dead[h] { 1.0 } else { (self.l[h] - self.l0[h]).abs() / self.l0[h] };
                insert(&mut top, m);
            }
        }
        (top[0] + top[1] + top[2]) / 3.0
    }

    /// Everything joined to a mass by whole beams.
    fn reach(&self, from: usize, seen: &mut [bool]) -> Vec<usize> {
        let mut e = vec![from];
        seen[from] = true;
        let mut u = 0;
        while u < e.len() {
            let g = e[u];
            u += 1;
            for &d in &self.adj[g] {
                if self.dead[d] {
                    continue;
                }
                let v = if self.ba[d] == g { self.bb[d] } else { self.ba[d] };
                if !seen[v] && !self.gone[v] {
                    seen[v] = true;
                    e.push(v);
                }
            }
        }
        e
    }

    /// Finds pieces that nothing holds any more and drops them; see `shed`.
    pub fn detach(&mut self) {
        if self.n_dead == self.n_dead_seen && !self.held {
            return;
        }
        self.n_dead_seen = self.n_dead;
        self.held = false;
        let mut t = vec![false; self.n];
        for f in 0..self.n {
            if !t[f] && (self.im[f] == 0.0 || self.cap[f] > 0.0) && !self.gone[f] {
                self.reach(f, &mut t);
            }
        }
        for f in 0..self.n {
            if t[f] || self.gone[f] || self.im[f] == 0.0 {
                continue;
            }
            let p = self.reach(f, &mut t);
            if p.iter().all(|x| self.kind[*x] == kind::SOLID) {
                let mut shut = false;
                for k in 0..self.solids.len() {
                    if p.contains(&self.solids[k].node) {
                        self.solids[k].loose = true;
                        shut |= self.shut(k);
                    }
                }
                if shut {
                    self.held = true;
                    continue;
                }
            }
            let (mut g, mut m) = ([0.0; 3], 0.0);
            for &x in &p {
                self.gone[x] = true;
                m += self.m[x];
                for b in 0..3 {
                    g[b] += self.vn[x * 3 + b] * self.m[x];
                }
            }
            let v = g.map(|g| g / m);
            let wheels = (0..4).filter(|b| p.contains(&self.wheel[*b].first)).collect();
            let mut lumps = [false; 2];
            for x in &mut self.solids {
                if p.contains(&x.node) {
                    x.out = true;
                    lumps[x.gearbox as usize] = true;
                }
            }
            self.shed.push(Shed { nodes: p, v, wheels, lumps });
        }
    }

    /// Whether bodywork on both sides still keeps a loose lump in.
    fn shut(&self, k: usize) -> bool {
        let (e, i) = (&self.p, &self.u);
        let a = self.solids[k].node * 3;
        if i[a + 1] < -0.18 {
            return false;
        }
        let (l, h) = (e[a] + i[a], e[a + 2] + i[a + 2]);
        let (mut c, mut f) = (false, false);
        for u in 0..self.n {
            if self.gone[u]
                || matches!(self.kind[u], kind::WHEEL | kind::SOLID)
                || (e[u * 3 + 2] + i[u * 3 + 2] - h).abs() > 0.3
            {
                continue;
            }
            let p = e[u * 3] + i[u * 3] - l;
            c |= p > 0.1;
            f |= p < -0.1;
        }
        c && f
    }

    /// Ties a point of the car to the `e` nearest masses.
    pub fn bind(&self, t: [f64; 3], e: usize, skip: impl Fn(usize) -> bool) -> Bind {
        let n = nearest(
            (0..self.n).filter(|a| !matches!(self.kind[*a], kind::WHEEL | kind::SOLID) && !skip(*a)).map(|a| {
                (a, hypot(&[self.rest[a * 3] - t[0], self.rest[a * 3 + 1] - t[1], self.rest[a * 3 + 2] - t[2]]))
            }),
            e,
        );
        let o: Vec<f64> = n.iter().map(|(_, a)| 1.0 / (a * a + 4e-4)).collect();
        let r = o.iter().fold(0.0, |r, a| r + a);
        Bind { i: n.iter().map(|a| a.0).collect(), w: o.iter().map(|a| a / r).collect() }
    }

    /// How far a bound point has moved, or `None` when all its masses are gone.
    pub fn sample(&self, t: &Bind) -> Option<[f64; 3]> {
        let (mut d, mut o) = ([0.0; 3], 0.0);
        for (&h, &f) in t.i.iter().zip(&t.w) {
            if self.gone[h] {
                continue;
            }
            for k in 0..3 {
                d[k] += self.u[h * 3 + k] * f;
            }
            o += f;
        }
        (o > 0.0).then(|| d.map(|d| d / o))
    }

    /// Straightens some zones, wheels and lumps (the engine, the gearbox).
    pub(super) fn mend(&mut self, zones: &[u8], wheels: &[usize], lumps: [bool; 2]) {
        let mut fresh = vec![false; self.n];
        for d in 0..self.n {
            fresh[d] = self.kind[d] == kind::FREE && zones.contains(&self.zone[d]);
        }
        for w in wheels {
            let a = self.wheel[*w].first;
            fresh[a..a + 4].fill(true);
        }
        for d in &mut self.solids {
            if lumps[d.gearbox as usize] {
                fresh[d.first..d.first + d.n].fill(true);
                (d.loose, d.out) = (false, false);
            }
        }
        let mut bent = false;
        for d in 0..self.n {
            let r = d * 3..d * 3 + 3;
            if fresh[d] {
                self.u[r.clone()].fill(0.0);
                self.home[r.clone()].copy_from_slice(&self.p[r]);
                (self.gone[d], self.hit[d]) = (false, 0.0);
            } else {
                bent |= self.u[r].iter().map(|u| u.abs()).sum::<f64>() > 0.004;
            }
        }
        for d in 0..self.nb {
            let (v, x) = (self.ba[d], self.bb[d]);
            if !(fresh[v] || fresh[x]) || self.gone[v] || self.gone[x] {
                continue;
            }
            let at = |n: usize, k: usize| self.p[n * 3 + k] + self.u[n * 3 + k];
            let w = hypot(&[at(v, 0) - at(x, 0), at(v, 1) - at(x, 1), at(v, 2) - at(x, 2)]);
            let l0 = self.l0[d];
            self.l[d] = if d >= self.nc || (w / l0 - 1.0).abs() < 0.02 { l0 } else { w };
            (self.fold[d], self.dead[d]) = (0.0, false);
        }
        self.n_dead = self.dead.iter().filter(|d| **d).count() as u32;
        self.n_dead_seen = self.n_dead;
        self.damaged = bent || self.n_dead > 0;
        self.awake = false;
        self.version += 1;
        if self.damaged {
            self.measure();
        } else {
            self.repair();
        }
    }
    pub(super) fn save(&self) -> Metal {
        let on = |b: &[bool]| (0..b.len()).filter(|i| b[*i]).collect();
        Metal {
            u: self.u.iter().map(|u| round(u * 1e3) as i32).collect(),
            l: self.l.iter().zip(&self.l0).map(|(l, l0)| round(l / l0 * 250.0) as i32).collect(),
            dead: on(&self.dead),
            gone: on(&self.gone),
            home: self.home.iter().zip(&self.p).map(|(h, p)| round((h - p) * 1e3) as i32).collect(),
        }
    }
    /// Says whether it belongs to this car.
    pub(super) fn load(&mut self, t: &Metal) -> bool {
        let (n, nb) = (self.n, self.nb);
        if t.u.len() != n * 3 || t.home.len() != n * 3 || t.l.len() != nb {
            return false;
        }
        if t.dead.iter().any(|d| *d >= nb) || t.gone.iter().any(|d| *d >= n) {
            return false;
        }
        for e in 0..n * 3 {
            self.u[e] = t.u[e] as f64 / 1e3;
            self.home[e] = self.p[e] + t.home[e] as f64 / 1e3;
        }
        for e in 0..nb {
            self.l[e] = t.l[e] as f64 / 250.0 * self.l0[e];
            self.fold[e] = (1.0 - t.l[e] as f64 / 250.0).abs();
        }
        self.dead.fill(false);
        self.gone.fill(false);
        for e in &t.dead {
            self.dead[*e] = true;
        }
        for e in &t.gone {
            self.gone[*e] = true;
        }
        self.n_dead = t.dead.len() as u32;
        self.n_dead_seen = self.n_dead;
        for e in &mut self.solids {
            e.out = self.gone[e.node];
        }
        self.awake = false;
        self.damaged = true;
        self.version += 1;
        self.measure();
        true
    }
    pub fn sleep(&mut self) {
        self.awake = false;
        self.touch.fill(0);
        self.measure();
        self.version += 1;
    }
}

/// Keeps the three largest values, largest first.
fn insert(top: &mut [f64; 3], m: f64) {
    if m > top[0] {
        *top = [m, top[0], top[1]];
    } else if m > top[1] {
        *top = [top[0], m, top[1]];
    } else if m > top[2] {
        top[2] = m;
    }
}

#[cfg(test)]
mod tests {
    /// Joints that share a node must stay in order, or crashes end differently.
    #[test]
    fn spread() {
        let mut r = crate::vehicle::damage::FaultRng(7);
        let pairs: Vec<(usize, usize)> = (0..500)
            .map(|_| {
                let a = (r.next() * 60.0) as usize;
                (a, (a + 1 + (r.next() * 58.0) as usize) % 60)
            })
            .collect();
        let order = super::spread(60, pairs.iter().copied());
        let mut at = vec![usize::MAX; 500];
        for (k, i) in order.iter().enumerate() {
            at[*i as usize] = k;
        }
        assert!(at.iter().all(|k| *k < 500));
        for i in 0..500 {
            for j in i + 1..500 {
                let ((a, b), (c, d)) = (pairs[i], pairs[j]);
                assert!((a != c && a != d && b != c && b != d) || at[i] < at[j]);
            }
        }
    }
}
