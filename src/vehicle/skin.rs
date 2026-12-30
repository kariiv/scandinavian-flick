//! The bodywork as a cloth of nodes: it follows the structure, dents against what it hits,
//! folds, tears and lets go of its fixings.
use super::frame::{fit_lump, kind as node, zone, Frame, Ob};
use super::plate::{Board, Far, Plate};
use super::wreck::{from_text, to_text};
use super::Vehicle;
use crate::data::{structure, PartDef};
use crate::jsmath::*;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const ITERS: usize = 3;
const STEP_MAX: f64 = 0.03;
const SUBS: f64 = 4.0;
const SETTLE: i32 = 30;
const INERTIA: f64 = 0.35;
const INPLANE: f64 = 0.12;
const JOLT: f64 = 1.6;
const PASSES: usize = 2;
const SQUASH: f64 = 0.2;
const REACH: f64 = 1.4;
const CLEAR: f64 = 0.004;
const RUBBER: f64 = 0.012;
const WHOLE: f64 = 2.2;
const BOSS: f32 = 1.8;
const FRAY: f64 = 3.0;
const SNAG: f64 = 1.0;
const DRAG: f64 = 0.5;
const LAG: f64 = 0.3;
const SOIL: f64 = 1.1;
const VEIL: f64 = 0.05;
const LOOSE: f64 = 0.12;
const SCRATCH: f64 = 1.1;
const GRIND: f64 = 0.35;
const SLIVER: f64 = 0.6;
const EVEN: f64 = 0.8;
const EY: f64 = 0.012;
const DENSE: f64 = 0.38;
const SHORT: f64 = 0.045;
const MOUNT_KN: f64 = 0.0022;
/// How much each kind of ground dirties the car.
const DIRTY: [f64; 8] = [0.8, 1.0, 0.9, 0.9, 0.15, 1.0, 0.0, 1.2];
/// Structure nodes each skin node follows.
const BINDS: usize = 8;
const OBS: usize = 32;
const CUTS: usize = 1024;
/// Bytes for a packed node.
const NODE: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Moves with the structure.
    Field,
    Sheet,
    Solid,
    Glass,
    Soft,
}
#[derive(Clone)]
pub struct Shape {
    pub push: f64,
    pub bend: f64,
    pub soft: f64,
    pub yields: f64,
    pub crumple: f64,
    pub hinge: f64,
}
const fn shape(push: f64, bend: f64, soft: f64, yields: f64, crumple: f64, hinge: f64) -> Shape {
    Shape { push, bend, soft, yields, crumple, hinge }
}
static STEEL: Shape = shape(0.34, 0.42, 1.6, 0.0016, 0.3, 1.0);
static ALU: Shape = shape(0.32, 0.46, 2.2, 0.0014, 0.26, 0.9);
static PLASTIC: Shape = shape(0.3, 0.34, 0.5, 0.009, 0.16, 0.5);
static CARBON: Shape = shape(0.46, 0.5, 3.0, 0.011, 0.05, 3.0);
static GLASS: Shape = shape(0.5, 0.5, 0.0, 0.004, 0.0, 3.0);

/// Skin nodes a point follows, with weights.
#[derive(Clone, Default)]
pub struct Near {
    pub i: Vec<usize>,
    pub w: Vec<f32>,
}
/// Where one part is fixed to another.
#[derive(Clone)]
pub struct Mount {
    pub part: usize,
    pub to: usize,
    pub kind: &'static str,
    /// In kN.
    pub strength: f64,
    pub p: [f64; 3],
    pub own: Near,
    pub on: Near,
    pub broken: bool,
    /// Taken over by a hanging part's joint.
    pub held: bool,
    pub over: u32,
    limit: f64,
    frail: f64,
}
#[derive(Clone)]
struct Guard {
    list: Vec<usize>,
    side: Vec<u8>,
}

#[derive(Clone)]
pub struct Panel {
    pub name: &'static str,
    pub spec: Option<&'static PartDef>,
    pub kind: Kind,
    /// Its nodes and links.
    pub a: usize,
    pub e: usize,
    pub l0: usize,
    pub l1: usize,
    pub active: i32,
    pub loose: bool,
    /// Counts down after something pressed on it.
    pub press: u32,
    pub version: u32,
    host: Option<usize>,
    pub mounts: Vec<usize>,
    pub tear: f64,
    pub centre: [f64; 3],
    rad: f64,
    pub crush: f64,
    moved: f64,
    /// Glass: how far it is bent out of shape.
    pub stress: f64,
    pub torn: u32,
    seen: u32,
    left: u32,
    sub: usize,
    pub heft: f64,
    pub half: f64,
    pub front: bool,
    pub rear: bool,
    pub far: Option<Far>,
    stiff: bool,
    ride: Vec<Near>,
    pub lump: bool,
    pub shift: Option<[f64; 3]>,
    guard: Vec<Guard>,
    pub out: f64,
    near: bool,
    by: u8,
    rub: bool,
    stir: bool,
    dirt: f64,
    pub shape: &'static Shape,
}
impl Panel {
    pub fn mass(&self) -> f64 {
        self.spec.map_or(0.0, |s| s.mass)
    }
}

/// A car's skin file.
#[derive(Clone)]
pub struct SkinData {
    pub nodes: usize,
    pub parts: Vec<(&'static str, String, usize, usize)>,
    /// Mesh, primitive, first entry in `own`, vertices.
    pub prims: Vec<[usize; 4]>,
    pub x: Vec<f32>,
    pub n: Vec<f32>,
    pub stiff: Vec<f32>,
    pub links: Vec<u16>,
    /// For every vertex of the model: the node it belongs to.
    pub own: Vec<u16>,
}
impl SkinData {
    pub fn get(id: &str) -> &'static SkinData {
        static ALL: OnceLock<Mutex<HashMap<String, &'static SkinData>>> = OnceLock::new();
        let mut all = ALL.get_or_init(Default::default).lock().unwrap();
        if let Some(d) = all.get(id) {
            return d;
        }
        let d = Box::leak(Box::new(Self::parse(&crate::data::kit(id).read("skin.bin"))));
        all.insert(id.to_string(), d);
        d
    }
    pub(crate) fn parse(b: &[u8]) -> SkinData {
        assert_eq!(&b[..4], b"SKN1");
        let len = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let j: serde_json::Value = serde_json::from_slice(&b[8..8 + len]).unwrap();
        let int = |v: &serde_json::Value| v.as_u64().unwrap() as usize;
        let raw = |name: &str, size: usize| {
            let a = &j["arrays"][name];
            let at = 8 + len + int(&a[1]);
            &b[at..at + int(&a[2]) * size]
        };
        let floats = |n: &str| -> Vec<f32> {
            raw(n, 4).chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
        };
        let shorts = |n: &str| -> Vec<u16> {
            raw(n, 2).chunks_exact(2).map(|c| u16::from_le_bytes(c.try_into().unwrap())).collect()
        };
        SkinData {
            nodes: int(&j["nodes"]),
            parts: j["parts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let name: &'static str = p["name"].as_str().unwrap().to_string().leak();
                    (name, p["kind"].as_str().unwrap().to_string(), int(&p["first"]), int(&p["count"]))
                })
                .collect(),
            prims: j["prims"].as_array().unwrap().iter().map(|p| std::array::from_fn(|k| int(&p[k]))).collect(),
            x: floats("x"),
            n: floats("n"),
            stiff: floats("stiff"),
            links: shorts("links"),
            own: shorts("own"),
        }
    }
}

#[derive(Clone)]
struct Core {
    solid: usize,
    part: Option<usize>,
    h: Vec<f64>,
    x: Vec<f64>,
    on: bool,
}

#[derive(Clone)]
pub struct Skin {
    pub n: usize,
    pub x0: Vec<f32>,
    pub n0: Vec<f32>,
    pub x: Vec<f32>,
    /// Where they were a step ago, and how far between the two they are drawn.
    px: Vec<f32>,
    pub part: f64,
    /// The last step moved them.
    pub moved: bool,
    pub nrm: Vec<f32>,
    /// Rotation of each node, for drawing.
    pub q: Vec<f32>,
    pub strain: Vec<f32>,
    pub scrape: Vec<f32>,
    pub lost: Vec<f32>,
    pub soil: Vec<f32>,
    veil: f64,
    c0: Vec<f32>,
    cr: Vec<f32>,
    sag: Vec<f32>,
    fold: Vec<f32>,
    /// Where the structure wants each node, now, a step ago, and in between.
    t: Vec<f32>,
    tp: Vec<f32>,
    pub ti: Vec<f32>,
    pull: Vec<f32>,
    pub gap: Vec<f32>,
    tl: Vec<f32>,
    off: Vec<f32>,
    root: Vec<usize>,
    pub la: Vec<usize>,
    pub lb: Vec<usize>,
    pub l0: Vec<f32>,
    pub ls: Vec<f32>,
    lr: Vec<f32>,
    /// The order to work on the links of each panel.
    order: Vec<u32>,
    pub lt: Vec<f32>,
    pub ldead: Vec<bool>,
    pub rip: Vec<u8>,
    rip0: Vec<u8>,
    pub hit: Vec<bool>,
    pub ra: Vec<usize>,
    pub rn: Vec<usize>,
    pub gap_at: Vec<bool>,
    ts: Vec<u32>,
    tq: Vec<u32>,
    bs: Vec<u32>,
    bq: Vec<u32>,
    bi: Vec<u16>,
    bw: Vec<f32>,
    /// Bounding sphere of each part.
    bounds: Vec<f32>,
    nr: Vec<f32>,
    pub panels: Vec<Panel>,
    pub mounts: Vec<Mount>,
    index: HashMap<&'static str, usize>,
    cores: Vec<Core>,
    /// Obstacles against the car, in car axes.
    pub no: usize,
    pub o: [f64; OBS * 11],
    ob_id: [Option<(bool, usize)>; OBS],
    /// When they were last looked at.
    ob_tick: u32,
    way: f64,
    tyre: [f64; 32],
    tyre0: [f64; 32],
    tr: f64,
    th: f64,
    rubs: u32,
    pub pl: Vec<f32>,
    pub pl_on: Vec<bool>,
    pub any_ground: bool,
    fv: Option<u32>,
    pub busy: bool,
    acc: [f32; 3],
    /// Acceleration of a crash, m/s², and a slower copy.
    pub g: f64,
    pub gm: f64,
    vl: [f32; 5],
    wl: [f32; 3],
    slide: f64,
    sub: f64,
    /// Fixings that have let go so far.
    pub broke: usize,
    pub version: u32,
    pub damaged: bool,
    cut: Vec<usize>,
}

#[inline(always)]
pub fn at3(s: &[f32], i: usize) -> [f64; 3] {
    s[i..].first_chunk::<3>().unwrap().map(f64::from)
}
#[inline(always)]
pub fn add3(s: &mut [f32], i: usize, d: [f64; 3]) {
    let s = &mut s[i..i + 3];
    for k in 0..3 {
        s[k] = (s[k] as f64 + d[k]) as f32;
    }
}
#[inline(always)]
fn set3(s: &mut [f32], i: usize, d: [f64; 3]) {
    let s = &mut s[i..i + 3];
    for k in 0..3 {
        s[k] = d[k] as f32;
    }
}
#[inline(always)]
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline(always)]
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline(always)]
fn times(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dist(t: &[f32], e: usize, i: usize) -> f64 {
    let d = sub(at3(t, e * 3), at3(t, i * 3));
    dot(d, d).sqrt()
}

/// Displacement of a weighted group of nodes.
pub fn drift(x: &[f32], x0: &[f32], b: &Near) -> [f64; 3] {
    let mut d = [0.0; 3];
    for (&i, &w) in b.i.iter().zip(&b.w) {
        let (p, q) = (at3(x, i * 3), at3(x0, i * 3));
        for k in 0..3 {
            d[k] += (p[k] - q[k]) * w as f64;
        }
    }
    d
}

fn starts(name: &str, with: &[&str]) -> bool {
    with.iter().any(|w| name.starts_with(w))
}

impl Skin {
    pub fn new(id: &str, frame: &Frame) -> Skin {
        let data = SkinData::get(id);
        let spec = structure(id);
        let n = data.nodes;
        let nl = data.links.len() / 2;
        let mut panels: Vec<Panel> = data
            .parts
            .iter()
            .map(|(name, kind, first, count)| {
                let c = spec.parts.get(*name);
                Panel {
                    name,
                    spec: c,
                    kind: if c.is_some_and(|c| c.kind == "glass") {
                        Kind::Glass
                    } else {
                        match kind.as_str() {
                            "sheet" => Kind::Sheet,
                            "field" => Kind::Field,
                            "soft" => Kind::Soft,
                            _ => Kind::Solid,
                        }
                    },
                    a: *first,
                    e: first + count,
                    l0: nl,
                    l1: 0,
                    active: 0,
                    loose: false,
                    press: 0,
                    version: 0,
                    host: None,
                    mounts: vec![],
                    tear: c.map(|c| c.tear).filter(|t| *t != 0.0).unwrap_or(0.28),
                    centre: [0.0; 3],
                    rad: 1.0,
                    crush: 0.0,
                    moved: 0.0,
                    stress: 0.0,
                    torn: 0,
                    seen: 0,
                    left: 0,
                    sub: 1,
                    heft: 0.0,
                    half: 0.0,
                    front: false,
                    rear: false,
                    far: None,
                    stiff: false,
                    ride: vec![],
                    lump: false,
                    shift: None,
                    guard: vec![],
                    out: 0.0,
                    near: false,
                    by: 0,
                    rub: false,
                    stir: false,
                    dirt: 0.0,
                    shape: match c.map_or("steel", |c| c.sheet.as_str()) {
                        "alu" => &ALU,
                        "plastic" => &PLASTIC,
                        "carbon" => &CARBON,
                        "glass" => &GLASS,
                        _ => &STEEL,
                    },
                }
            })
            .collect();
        let x0 = data.x.clone();
        let la: Vec<usize> = data.links.iter().step_by(2).map(|l| *l as usize).collect();
        let lb: Vec<usize> = data.links.iter().skip(1).step_by(2).map(|l| *l as usize).collect();
        let mut part_of = vec![0; n];
        for (i, p) in panels.iter().enumerate() {
            part_of[p.a..p.e].fill(i);
        }
        for (l, a) in la.iter().enumerate() {
            let p = &mut panels[part_of[*a]];
            p.l0 = p.l0.min(l);
            p.l1 = p.l1.max(l + 1);
        }
        for p in &mut panels {
            // A part without links.
            p.l0 = p.l0.min(p.l1);
        }
        let l0: Vec<f32> = (0..nl).map(|l| dist(&x0, la[l], lb[l]) as f32).collect();
        let mut q = vec![0.0; n * 4];
        for i in 0..n {
            q[i * 4 + 3] = 1.0;
        }
        let f = |k: usize| vec![0.0f32; k];
        let mut s = Skin {
            n,
            x: x0.clone(),
            px: x0.clone(),
            part: 1.0,
            moved: false,
            tl: x0.clone(),
            n0: data.n.clone(),
            nrm: data.n.clone(),
            x0,
            q,
            strain: f(n),
            scrape: f(n),
            lost: f(n),
            soil: f(n),
            veil: 0.0,
            c0: f(n),
            cr: f(n),
            sag: f(n),
            fold: f(n),
            t: f(n * 3),
            tp: f(n * 3),
            ti: f(n * 3),
            pull: f(n),
            gap: f(n),
            off: f(n * 3),
            root: vec![0; n * 2],
            la,
            lb,
            ls: l0.iter().map(|l| f64::max(*l as f64, SHORT) as f32).collect(),
            lr: l0.clone(),
            order: vec![0; nl],
            l0,
            lt: vec![1.0; nl],
            ldead: vec![false; nl],
            rip: vec![0; n],
            rip0: vec![],
            hit: vec![false; n],
            ra: vec![],
            rn: vec![],
            gap_at: vec![false; nl * 2],
            ts: vec![],
            tq: vec![],
            bs: vec![],
            bq: vec![],
            bi: vec![0; n * BINDS],
            bw: f(n * BINDS),
            bounds: f(panels.len() * 4),
            nr: vec![],
            index: panels.iter().enumerate().map(|(i, p)| (p.name, i)).collect(),
            panels,
            mounts: vec![],
            cores: vec![],
            no: 0,
            o: [0.0; OBS * 11],
            ob_id: [None; OBS],
            ob_tick: 0,
            way: 0.0,
            tyre: [0.0; 32],
            tyre0: [0.0; 32],
            tr: 0.0,
            th: 0.0,
            rubs: 5,
            pl: f(frame.n * 4),
            pl_on: vec![false; frame.n],
            any_ground: false,
            fv: None,
            busy: false,
            acc: [0.0; 3],
            g: 0.0,
            gm: 0.0,
            vl: [0.0; 5],
            wl: [0.0; 3],
            slide: 0.0,
            sub: 1.0,
            broke: 0,
            version: 0,
            damaged: false,
            cut: Vec::with_capacity(CUTS),
        };
        s.rings();
        s.binds(frame, &data.stiff);
        s.room();
        s.fixings(frame);
        s.edges();
        for i in 0..s.panels.len() {
            let p = &s.panels[i];
            if p.kind == Kind::Sheet && p.name != "cell" && p.e - p.a > 40 {
                let stiff = p.spec.is_some_and(|c| c.sheet == "carbon");
                let far = if stiff { Far::Board(Board::new(&s, p)) } else { Far::Plate(Plate::new(&s, p)) };
                s.panels[i].stiff = stiff;
                s.panels[i].far = Some(far);
            }
        }
        for p in &s.panels {
            let l = p.l0..p.l1;
            let pairs = s.la[l.clone()].iter().copied().zip(s.lb[l].iter().copied());
            s.order[p.l0..p.l1].copy_from_slice(&super::frame::spread(n, pairs));
        }
        normals(&s.x, &mut s.nrm, &s.ts, &s.tq, 0, n);
        s.nr = s.nrm.clone();
        for l in 0..n {
            s.c0[l] = bend(&s.x, &s.nrm, &s.bs, &s.bq, l) as f32;
            s.cr[l] = s.c0[l];
        }
        s
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// Neighbours of every node, in order around it.
    fn rings(&mut self) {
        let t = self.n;
        let nl = self.la.len();
        let mut e = vec![0usize; t + 1];
        for p in 0..nl {
            e[self.la[p] + 1] += 1;
            e[self.lb[p] + 1] += 1;
        }
        for p in 0..t {
            e[p + 1] += e[p];
        }
        let mut a = e.clone();
        let mut l = vec![0; nl * 2];
        for p in 0..nl {
            let (i, n) = (self.la[p], self.lb[p]);
            l[a[i]] = n;
            a[i] += 1;
            l[a[n]] = i;
            a[n] += 1;
        }
        let mut br = vec![false; nl * 2];
        let (mut ts, mut bs, mut tq, mut bq) = (vec![0u32], vec![0u32], vec![], vec![]);
        for p in 0..t {
            let [g, m, d] = at3(&self.n0, p * 3);
            let mut v = [1.0 - g * g, -g * m, -g * d];
            if g.abs() > 0.9 {
                v = [-m * g, 1.0 - m * m, -m * d];
            }
            let y = hypot(&v);
            let v = v.map(|v| v / y);
            let w = [m * v[2] - d * v[1], d * v[0] - g * v[2], g * v[1] - m * v[0]];
            let own = at3(&self.x0, p * 3);
            let mut ring: Vec<(usize, f64)> = l[e[p]..e[p + 1]]
                .iter()
                .map(|&t| {
                    let k = sub(at3(&self.x0, t * 3), own);
                    (t, atan2(dot(k, w), dot(k, v)))
                })
                .collect();
            ring.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (k, (t, at)) in ring.iter().enumerate() {
                l[e[p] + k] = *t;
                let next = if k + 1 < ring.len() { ring[k + 1].1 } else { ring[0].1 + 6.28319 };
                if next - at > 2.5 {
                    self.gap_at[e[p] + k] = true;
                }
            }
            let smooth = self.ring_of(p, e[p], e[p + 1], &l, &mut br);
            for d in e[p]..e[p + 1] {
                if !self.gap_at[d] {
                    tq.push(l[d] as u32 * 3);
                    tq.push(l[if d + 1 < e[p + 1] { d + 1 } else { e[p] }] as u32 * 3);
                }
                if smooth && br[d] {
                    bq.push(l[d] as u32 * 3);
                }
            }
            ts.push(tq.len() as u32);
            bs.push(bq.len() as u32);
        }
        self.ra = e;
        self.rn = l;
        (self.ts, self.tq, self.bs, self.bq) = (ts, tq, bs, bq);
    }

    /// Which neighbours say how bent the panel is at a node.
    fn ring_of(&self, t: usize, e: usize, i: usize, n: &[usize], o: &mut [bool]) -> bool {
        let r = &self.gap_at;
        let (mut c, mut f) = (0, 0);
        for b in e..i {
            if r[b] {
                c += 1;
                f = b;
            }
        }
        if i - e < 2 || c > 1 {
            return false;
        }
        if c > 0 {
            o[f] = true;
            o[if f + 1 < i { f + 1 } else { e }] = true;
        } else {
            o[e..i].fill(true);
        }
        let own = at3(&self.x0, t * 3);
        let (mut u, mut m, mut d) = ([0.0; 3], 0.0, 0.0);
        for b in e..i {
            if o[b] {
                let s = sub(at3(&self.x0, n[b] * 3), own);
                for k in 0..3 {
                    u[k] += s[k];
                }
                d += hypot(&s);
                m += 1.0;
            }
        }
        if m < 2.0 {
            o[e..i].fill(false);
            return false;
        }
        let u = u.map(|u| u / m);
        d /= m;
        let l = at3(&self.n0, t * 3);
        let x = dot(u, l);
        if hypot(&[u[0] - x * l[0], u[1] - x * l[1], u[2] - x * l[2]]) > 0.3 * d {
            o[e..i].fill(false);
            return false;
        }
        let mut u = [0.0; 3];
        for b in e..i {
            if r[b] {
                continue;
            }
            let s = sub(at3(&self.x0, n[b] * 3), own);
            let t = sub(at3(&self.x0, n[if b + 1 < i { b + 1 } else { e }] * 3), own);
            u[0] += s[1] * t[2] - s[2] * t[1];
            u[1] += s[2] * t[0] - s[0] * t[2];
            u[2] += s[0] * t[1] - s[1] * t[0];
        }
        if hypot(&u) < SLIVER * d * d {
            o[e..i].fill(false);
            return false;
        }
        true
    }

    /// Open edges tear more easily, the metal around fixings less.
    fn edges(&mut self) {
        for l in 0..self.n {
            if self.gap_at[self.ra[l]..self.ra[l + 1]].iter().any(|g| *g) {
                self.rip[l] = 1;
            }
        }
        self.rip0 = self.rip.clone();
        let mut a = vec![false; self.n];
        for m in &self.mounts {
            if self.panels[m.part].kind == Kind::Sheet {
                for c in &m.own.i {
                    a[*c] = true;
                }
            }
        }
        for l in 0..self.la.len() {
            if a[self.la[l]] || a[self.lb[l]] {
                self.lt[l] = BOSS;
            }
        }
    }

    /// Ties every node to the structure around it.
    fn binds(&mut self, t: &Frame, stiff: &[f32]) {
        let mut i = vec![0.0; t.n];
        for part in 0..self.panels.len() {
            let r = self.panels[part].name;
            let o = starts(
                r,
                &[
                    "bonnet", "fender", "bumper_F", "splitter", "front_struct", "radiator", "fan", "intercooler",
                    "airbox", "lamp_H", "engine", "gearbox",
                ],
            );
            let a = starts(
                r,
                &[
                    "boot", "bumper_R", "rear_struct", "quarter", "lamp_T", "wing_R", "fuel_cell", "diff_R", "exhaust",
                    "glass_rear", "battery",
                ],
            );
            // With the engine behind the seats, what belongs to it is at the back and the tank in front.
            let (o, a) = if ["engine", "gearbox", "airbox", "fuel_cell"].contains(&r) {
                let front = at3(&self.x0, self.panels[part].a * 3)[2] > 0.0;
                (front, !front)
            } else {
                (o, a)
            };
            let l = r.starts_with("door") || r.contains("quarter");
            let h = !o && !a && !l;
            let n = &mut self.panels[part];
            n.front = o;
            n.rear = a;
            for m in n.a..n.e {
                let v = at3(&self.x0, m * 3);
                for e in 0..t.n {
                    let k = t.zone[e];
                    let skip = t.kind[e] > node::FIXED
                        || (k == zone::FRONT && !o)
                        || (k == zone::REAR && !a)
                        || ((k == zone::DOOR_L || k == zone::DOOR_R) && !(l || (h && t.cap[e] < 0.15)))
                        || (k == zone::ROOF && !(h || l || r == "glass_rear" || r == "boot"));
                    i[e] = if skip {
                        9.0
                    } else {
                        hypot(&[t.rest[e * 3] - v[0], t.rest[e * 3 + 1] - v[1], t.rest[e * 3 + 2] - v[2]])
                    };
                }
                let mut w: Vec<usize> = (0..t.n).filter(|e| i[*e] < 9.0).collect();
                w.sort_by(|a, b| i[*a].total_cmp(&i[*b]));
                w.truncate(6);
                let s = f64::max(i[w[2]] * 1.15, f64::min(0.42, i[w[w.len() - 1]] * 1.001));
                let mut sum = 0.0;
                for e in 0..BINDS {
                    let k = w.get(e).map_or(0.0, |w| {
                        let near = f64::max(0.0, 1.0 - i[*w] / s);
                        near * near / (i[*w] * i[*w] + 0.003)
                    });
                    self.bi[m * BINDS + e] = *w.get(e).unwrap_or(&w[0]) as u16;
                    self.bw[m * BINDS + e] = k as f32;
                    sum += k;
                }
                for w in &mut self.bw[m * BINDS..(m + 1) * BINDS] {
                    *w = (*w as f64 / if sum != 0.0 { sum } else { 1.0 }) as f32;
                }
                if let Some(e) = t.solids.iter().find(|e| lump_name(e.gearbox) == r) {
                    inside(e, &mut self.bi[m * BINDS..][..BINDS], &mut self.bw[m * BINDS..][..BINDS], v);
                }
                let k = stiff[m] as f64;
                self.pull[m] = if n.kind == Kind::Field {
                    1.0
                } else if r == "cell" {
                    clamp(0.12 + k * 1.4, 0.12, 1.0)
                } else if r.starts_with("quarter") {
                    0.02 + k * 0.3
                } else if r.starts_with("door") {
                    0.03
                } else {
                    0.008
                } as f32;
                self.gap[m] = if r == "cell" {
                    0.02
                } else {
                    match r.split('_').next().unwrap() {
                        "bonnet" => 0.045,
                        "fender" => 0.09,
                        "door" => 0.05,
                        "quarter" => 0.07,
                        "boot" => 0.06,
                        "bumper" => 0.05,
                        "splitter" => 0.1,
                        "wing" => 1.0,
                        _ => 0.08,
                    }
                };
            }
            let mut c = [0.0; 3];
            for m in n.a..n.e {
                let x = at3(&self.x0, m * 3);
                for k in 0..3 {
                    c[k] += x[k];
                }
            }
            n.centre = c.map(|c| c / (n.e - n.a) as f64);
            n.rad = 0.0;
            for m in n.a..n.e {
                n.rad = f64::max(n.rad, hypot(&sub(at3(&self.x0, m * 3), n.centre)));
            }
            set3(&mut self.bounds, part * 4, n.centre);
            self.bounds[part * 4 + 3] = n.rad as f32;
        }
    }

    /// The nodes of a part nearest to a point.
    pub fn near(&self, part: usize, e: [f64; 3], i: usize) -> Near {
        let p = &self.panels[part];
        let mut n: Vec<(usize, f64)> = (p.a..p.e).map(|a| (a, hypot(&sub(at3(&self.x0, a * 3), e)))).collect();
        n.sort_by(|a, l| a.1.total_cmp(&l.1));
        n.truncate(i);
        let o: Vec<f64> = n.iter().map(|a| 1.0 / (a.1 * a.1 + 4e-4)).collect();
        let r: f64 = o.iter().sum();
        Near { i: n.iter().map(|a| a.0).collect(), w: o.iter().map(|a| (a / r) as f32).collect() }
    }

    /// How far each panel is from the structure right behind it.
    fn room(&mut self) {
        let o: Vec<(usize, usize)> = self
            .panels
            .iter()
            .filter(|a| a.kind == Kind::Field && a.name.ends_with("_struct"))
            .map(|a| (a.a, a.e))
            .collect();
        for a in &self.panels {
            if a.kind != Kind::Sheet || a.name == "cell" {
                continue;
            }
            for l in a.a..a.e {
                let c = at3(&self.n0, l * 3);
                let own = at3(&self.x0, l * 3);
                let (mut p, mut g) = (0.16, None);
                for (from, to) in &o {
                    for d in *from..*to {
                        let v = sub(own, at3(&self.x0, d * 3));
                        let y = dot(v, c);
                        if y < p && y > -0.03 && dot(v, v) - y * y < 0.0036 {
                            p = y;
                            g = Some(d);
                        }
                    }
                }
                if let Some(g) = g {
                    self.gap[l] = clamp(p - 0.008, 0.003, self.gap[l] as f64) as f32;
                    self.bi.copy_within(g * BINDS..(g + 1) * BINDS, l * BINDS);
                    self.bw.copy_within(g * BINDS..(g + 1) * BINDS, l * BINDS);
                }
            }
        }
    }

    fn fixings(&mut self, frame: &Frame) {
        let cell = self.find("cell").unwrap();
        for t in 0..self.panels.len() {
            let p = &self.panels[t];
            let Some(e) = p.spec else { continue };
            let (kind, name, first, count, centre) = (p.kind, p.name, p.a, p.e - p.a, p.centre);
            let i = e.parent.as_deref().and_then(|p| self.find(p)).unwrap_or(cell);
            if kind == Kind::Field || name == "cell" {
                continue;
            }
            if kind != Kind::Sheet && i != t {
                self.panels[t].host = Some(i);
                if kind == Kind::Glass || (kind == Kind::Soft && name.starts_with("lamp")) {
                    self.panels[t].ride =
                        (0..count).map(|r| self.near(i, at3(&self.x0, (first + r) * 3), 4)).collect();
                } else if name.starts_with("mirror") {
                    self.panels[t].ride = vec![self.near(i, centre, 5)];
                }
            }
            for n in &e.mounts {
                let r = self.find(&n.to).unwrap_or(i);
                if r == t {
                    continue;
                }
                let own = self.near(t, n.p, if kind == Kind::Sheet { 6 } else { 3 });
                let on = self.near(r, n.p, 4);
                let h = sin(t as f64 * 12.9898 + (self.panels[t].mounts.len() + 1) as f64 * 78.233) * 43758.5453;
                let c = 0.82 + 0.36 * (h - h.floor());
                let brittle = e.sheet.contains("plastic") || e.sheet.contains("carbon");
                let (give, frail) = match n.kind.as_str() {
                    "bolt" => (0.012, 0.55),
                    "clip" => (0.008, 0.9),
                    "hinge" => (0.022, 0.3),
                    "weld" => (0.05, 0.1),
                    "pin" => (0.016, 0.7),
                    _ => (0.02, 0.0),
                };
                self.panels[t].mounts.push(self.mounts.len());
                self.mounts.push(Mount {
                    part: t,
                    to: r,
                    kind: &n.kind,
                    strength: n.strength * c,
                    p: n.p,
                    own,
                    on,
                    broken: false,
                    held: false,
                    over: 0,
                    limit: (give + n.strength * MOUNT_KN) * c,
                    frail: frail * if brittle { 1.4 } else { 1.0 } / c,
                });
            }
        }
        for (solid, t) in frame.solids.iter().enumerate() {
            let part = self.find(lump_name(t.gearbox));
            if let Some(p) = part {
                self.panels[p].lump = true;
            }
            let mut h = vec![0.0; 14 + t.nx * 2];
            h[12] = t.h[12];
            h[13] = t.h[13];
            self.cores.push(Core { solid, part, h, x: vec![0.0; t.n * 3], on: false });
        }
        for t in &mut self.panels {
            if t.front && !t.lump && matches!(t.kind, Kind::Field | Kind::Sheet | Kind::Soft) {
                let e: Vec<Guard> = frame.solids.iter().map(|i| sides(&self.x0, t.a, t.e, i)).collect();
                if e.iter().any(|i| !i.list.is_empty()) {
                    t.guard = e;
                }
            }
            if let (Kind::Solid, Some(s)) = (t.kind, t.spec) {
                let e = &s.bounds;
                t.shift = Some([0.0; 3]);
                t.half = (0..3).map(|k| e.max[k] - e.min[k]).fold(f64::INFINITY, f64::min) / 2.0;
            }
            let mass = if t.mass() != 0.0 { t.mass() } else { 1.0 };
            t.heft = mass / 1e3 / usize::max(1, t.mounts.len()) as f64 * JOLT;
        }
    }

    /// One step of the whole skin. `v0` is the car's velocity before the crash step.
    pub fn step(&mut self, t: &Vehicle, n: &Frame, obs: &[Ob], v0: &[f64; 3]) {
        if std::mem::take(&mut self.moved) {
            self.px.copy_from_slice(&self.x);
        }
        let look = self.damaged && t.tick & 3 == 0;
        if n.awake {
            self.rubs = 5;
        } else if !self.busy && !look {
            return;
        }
        self.tyres(t, n);
        if !n.awake && !self.busy && !self.rub() {
            return;
        }
        self.moved = true;
        let mut o = 0.0;
        self.busy = false;
        if self.fv != Some(n.version) {
            self.fv = Some(n.version);
            o = self.targets(n);
            self.shape_cores(n);
        } else {
            self.tp.copy_from_slice(&self.t);
            for f in &mut self.panels {
                f.moved = 0.0;
            }
        }
        self.local(t, n, obs);
        self.jolt(t, n, v0);
        self.slide = t.speed / 120.0 * GRIND;
        let mut a = 0.0;
        for i in 0..self.panels.len() {
            let near = !self.panels[i].loose && self.no > 0 && self.is_near(i);
            let by = if self.panels[i].loose || self.panels[i].lump { 0 } else { self.tyres_by(i) };
            let f = &mut self.panels[i];
            f.press = f.press.saturating_sub(1);
            f.near = near;
            f.by = by;
            if near {
                a = self.way;
            }
        }
        let touching = n.awake && n.csum > 0.0;
        let subs = clamp((f64::max(o, a * 0.5) / STEP_MAX).ceil(), 1.0, SUBS);
        self.sub = subs;
        let h = subs as usize;
        let count = self.panels.len();
        for i in 0..count {
            let f = &self.panels[i];
            if f.loose || f.kind != Kind::Sheet {
                continue;
            }
            if f.moved > 4e-4 || (touching && (self.any_ground || self.is_near(i))) {
                self.panels[i].active = SETTLE;
            }
            let active = self.panels[i].active;
            if active > 0 {
                for k in 0..self.panels[i].mounts.len() {
                    let u = &self.mounts[self.panels[i].mounts[k]];
                    let to = &mut self.panels[u.to];
                    if !u.broken && to.kind == Kind::Sheet && to.name != "cell" && !to.loose {
                        to.active = to.active.max(i32::min(SETTLE / 2, active - 1));
                    }
                }
            }
        }
        for f in &mut self.panels {
            f.sub = if f.kind != Kind::Sheet || f.loose || f.active < 1 {
                1
            } else if f.near {
                h
            } else {
                h.min(usize::max(if f.press > 0 { 2 } else { 1 }, (f.moved / STEP_MAX).ceil() as usize))
            };
        }
        if h > 1 {
            for i in 0..count {
                let f = &self.panels[i];
                if f.kind != Kind::Sheet || f.active <= 0 || f.loose {
                    continue;
                }
                for k in 0..self.panels[i].mounts.len() {
                    let u = &self.mounts[self.panels[i].mounts[k]];
                    let to = &self.panels[u.to];
                    if !u.broken && to.kind == Kind::Sheet && to.active > 0 {
                        let (p, g, to) = (self.panels[i].sub, to.sub, u.to);
                        if p * 2 < g {
                            self.panels[i].sub = g.div_ceil(2);
                        } else if g * 2 < p {
                            self.panels[to].sub = p.div_ceil(2);
                        }
                    }
                }
            }
        }
        let c = o > 0.0 || self.no > 0 || self.panels.iter().any(|f| f.active > 0);
        for f in 1..=h {
            let (last, part) = (f == h, f as f64 / subs);
            for i in 0..count {
                let u = &self.panels[i];
                if u.loose {
                    continue;
                }
                if u.kind == Kind::Field || (u.kind == Kind::Soft && u.ride.is_empty()) {
                    if u.moved > 0.0 || u.near || u.rub {
                        self.sub = subs;
                        if last {
                            self.panels[i].rub = false;
                        }
                        self.follow(i, part, last);
                    }
                    continue;
                }
                if u.kind != Kind::Sheet || u.active < 1 {
                    continue;
                }
                let p = u.sub;
                let (g, m) = (f * p / h, (f - 1) * p / h);
                if g > m {
                    self.sub = p as f64;
                    self.sheet(i, g as f64 / p as f64, m == 0, g == p);
                }
            }
            if c {
                self.sub = subs;
                for i in 0..count {
                    let u = &self.panels[i];
                    if u.kind == Kind::Soft
                        && !u.ride.is_empty()
                        && !u.loose
                        && !u.host.is_some_and(|h| self.panels[h].loose)
                    {
                        self.follow(i, part, last);
                    }
                }
            }
        }
        for i in 0..count {
            let f = &mut self.panels[i];
            if f.loose {
                continue;
            }
            if f.kind == Kind::Sheet && f.active > 0 {
                f.active -= 1;
                let check = f.torn != f.seen && f.active % 10 == 0;
                f.version += 1;
                self.busy = true;
                if check {
                    self.bits(i, false);
                }
            } else if f.stir {
                f.stir = false;
                f.version += 1;
                o = f64::max(o, 1e-6);
            } else {
                continue;
            }
            self.bound(i);
        }
        if self.any_ground {
            self.dirty(&n.gs);
        }
        for i in 0..count {
            let f = &self.panels[i];
            if !f.loose && matches!(f.kind, Kind::Glass | Kind::Solid) && (o > 0.0 || self.busy) {
                self.ride(i);
            }
        }
        if self.busy || o > 0.0 {
            self.version += 1;
            self.damaged = true;
        }
    }

    fn bound(&mut self, i: usize) {
        let p = &self.panels[i];
        let mut c = [0.0; 3];
        for k in p.a..p.e {
            let x = at3(&self.x, k * 3);
            for j in 0..3 {
                c[j] += x[j];
            }
        }
        let c = c.map(|c| c / (p.e - p.a) as f64);
        let mut l = 0.0;
        for k in p.a..p.e {
            let d = sub(at3(&self.x, k * 3), c);
            l = f64::max(l, dot(d, d));
        }
        set3(&mut self.bounds, i * 4, c);
        self.bounds[i * 4 + 3] = l.sqrt() as f32;
    }

    /// Hides scraps that hang on nothing.
    pub fn bits(&mut self, id: usize, all: bool) {
        let t = &mut self.panels[id];
        if t.kind != Kind::Sheet || t.name == "cell" || t.torn == 0 || (!all && t.torn == t.seen) {
            return;
        }
        t.seen = t.torn;
        let t = &self.panels[id];
        let l = t.e - t.a;
        let a = &mut self.root;
        fn c(a: &mut [usize], mut u: usize) -> usize {
            while a[u] != u {
                a[u] = a[a[u]];
                u = a[u];
            }
            u
        }
        let h = clamp(l as f64 * 0.15, 5.0, 16.0);
        for u in 0..l {
            a[u] = u;
            a[l + u] = 0;
        }
        for u in t.l0..t.l1 {
            if !self.ldead[u] {
                let from = c(a, self.la[u] - t.a);
                a[from] = c(a, self.lb[u] - t.a);
            }
        }
        let mut f = 0;
        for u in 0..l {
            let r = c(a, u);
            a[l + r] += 1;
            if a[l + r] > a[l + f] {
                f = r;
            }
        }
        a[l + f] = 1_000_000;
        if !all {
            for m in &t.mounts {
                let m = &self.mounts[*m];
                if !m.broken {
                    for (i, w) in m.own.i.iter().zip(&m.own.w) {
                        if *w > 0.0 {
                            let r = c(a, i - t.a);
                            a[l + r] = 1_000_000;
                        }
                    }
                }
            }
        }
        for u in t.l0..t.l1 {
            if !self.ldead[u] {
                continue;
            }
            for g in [self.la[u], self.lb[u]] {
                let v = c(a, g - t.a);
                if a[l + v] as f64 <= h && self.lost[g] == 0.0 {
                    for d in 0..l {
                        if c(a, d) == v {
                            self.lost[t.a + d] = 1.0;
                        }
                    }
                }
            }
        }
    }

    /// Dirt on a loose part that slides over the ground.
    pub fn smear(&mut self, id: usize, e: f64, surf: u8) {
        let t = &mut self.panels[id];
        t.dirt += e * SOIL * LOOSE * DIRTY[surf as usize];
        if t.dirt < 0.05 {
            return;
        }
        for r in t.a..t.e {
            let n = self.soil[r] as f64;
            if n < 0.8 {
                let h = (r as u64 * 2654435761) as u32 as f64 / 4294967296.0;
                self.soil[r] = f64::min(0.8, n + t.dirt * (0.2 + 1.6 * h)) as f32;
            }
        }
        t.dirt = 0.0;
        t.version += 1;
    }

    /// Mud and snow picked up where the body digs in.
    fn dirty(&mut self, surf: &[u8]) {
        let (o, a) = (self.vl.map(|v| v as f64), self.wl.map(|v| v as f64));
        let mut most = 0.0;
        for n in &mut self.panels {
            if n.loose {
                continue;
            }
            let mut u = 0.0;
            for p in n.a..n.e {
                if self.soil[p] >= 1.0 {
                    continue;
                }
                let g = self.bi[p * BINDS] as usize;
                if !self.pl_on[g] {
                    continue;
                }
                let m = DIRTY[surf[g] as usize];
                if m == 0.0 {
                    continue;
                }
                let s = at3(&self.x, p * 3);
                let r = &self.pl[g * 4..g * 4 + 4];
                let x = r[3] as f64 - s[0] * r[0] as f64 - s[1] * r[1] as f64 - s[2] * r[2] as f64 + 0.16;
                if x <= 0.0 {
                    continue;
                }
                let (b, y, w) = (s[0], s[1] - o[3], s[2] - o[4]);
                let v = [o[0] + a[1] * w - a[2] * y, o[1] + a[2] * b - a[0] * w, o[2] + a[0] * y - a[1] * b];
                let t = if x < 0.16 { x / 0.16 } else { 1.0 };
                let e = t * t * m * (SOIL / 120.0) * dot(v, v).sqrt();
                self.soil[p] = f64::min(1.0, self.soil[p] as f64 + e) as f32;
                u = f64::max(u, e);
            }
            if u > 0.002 {
                n.version += 1;
            }
            most = f64::max(most, u);
        }
        if most > 0.002 {
            self.veil += most * VEIL;
        }
        if self.veil < 0.02 {
            return;
        }
        for n in &mut self.panels {
            if n.loose {
                continue;
            }
            let mut r = false;
            for o in &mut self.soil[n.a..n.e] {
                if (*o as f64) < 0.34 {
                    *o = (*o as f64 + self.veil) as f32;
                    r = true;
                }
            }
            if r {
                n.version += 1;
            }
        }
        self.veil = 0.0;
    }

    /// Where the structure has gone.
    fn targets(&mut self, frame: &Frame) -> f64 {
        self.tp.copy_from_slice(&self.t);
        let mut most = 0.0;
        for o in &mut self.panels {
            let hide = o.kind == Kind::Field && !o.lump;
            let mut c = 0.0;
            for f in o.a..o.e {
                let (mut u, mut m) = ([0.0; 3], 0.0);
                for x in f * BINDS..(f + 1) * BINDS {
                    let (y, w) = (self.bi[x] as usize, self.bw[x] as f64);
                    if w == 0.0 || frame.gone[y] {
                        continue;
                    }
                    for k in 0..3 {
                        u[k] += frame.u[y * 3 + k] * w;
                    }
                    m += w;
                }
                if m > 0.02 {
                    set3(&mut self.t, f * 3, u.map(|u| u / m));
                }
                if hide && m < 0.45 {
                    self.lost[f] = 1.0;
                }
                let (s, t) = (at3(&self.t, f * 3), at3(&self.tp, f * 3));
                let v = (s[0] - t[0]).abs() + (s[1] - t[1]).abs() + (s[2] - t[2]).abs();
                if v > c {
                    c = v;
                }
            }
            o.moved = c;
            most = f64::max(most, c);
        }
        most
    }

    fn shape_cores(&mut self, t: &Frame) {
        for e in &mut self.cores {
            let i = &t.solids[e.solid];
            e.on = !i.out && !e.part.is_some_and(|p| self.panels[p].loose);
            if e.on {
                let from = i.first * 3;
                for (r, n) in e.x.iter_mut().enumerate() {
                    *n = t.rest[from + r] + t.u[from + r];
                }
                fit_lump(&e.x, 0, [i.nx, i.ny, i.nz], [i.k0, i.k1], &mut e.h);
            }
        }
    }

    /// Keeps panels outside the engine and gearbox.
    fn clear(&mut self, t: usize) -> bool {
        let mut hit = false;
        for (n, r) in self.cores.iter().zip(&self.panels[t].guard) {
            if n.on && !r.list.is_empty() && keep_out(&mut self.x, r, &n.h, CLEAR) {
                hit = true;
            }
        }
        hit
    }

    fn tyres(&mut self, t: &Vehicle, frame: &Frame) {
        let n = t.car.wheel.radius;
        let r = &t.effects.drop;
        self.tr = n + RUBBER;
        self.th = t.car.wheel.width / 2.0 + RUBBER;
        for o in 0..4 {
            let l = -0.5 * (0.02 + t.comp[o] * 0.22 + t.camb[o]);
            let h = t.steer_w[o];
            let c = cos(l);
            let f = &frame.wheel[o].d;
            self.tyre[o * 8..o * 8 + 8].copy_from_slice(&[
                t.wx[o],
                n + f64::min(t.comp[o], 0.1 + if r[o] > 0.0 { r[o] } else { 0.0 }),
                t.wz[o],
                c * cos(h),
                sin(l),
                -c * sin(h),
                if t.effects.lost[o] { 0.0 } else { 1.0 },
                if f[0] * f[0] + f[2] * f[2] > 4e-4 { 1.0 } else { 0.0 },
            ]);
        }
    }
    /// Wheels that may touch a part, as bits.
    fn tyres_by(&self, t: usize) -> u8 {
        let c = at3(&self.bounds, t * 4);
        let f = self.bounds[t * 4 + 3] as f64 + 0.45;
        let mut r = 0;
        for o in 0..4 {
            let i = &self.tyre[o * 8..o * 8 + 8];
            let d = sub(c, [i[0], i[1], i[2]]);
            if i[6] != 0.0 && dot(d, d) < f * f {
                r |= 1 << o;
            }
        }
        r
    }
    fn tyre(&mut self, t: usize, push: bool) -> f64 {
        let t = &self.panels[t];
        let mut n = 0.0;
        for r in 0..4 {
            if t.by >> r & 1 == 1 {
                let i = &self.tyre[r * 8..r * 8 + 8];
                n = f64::max(n, tyre_touch(&mut self.x, &self.x0, t.a, t.e, i, self.tr, self.th, push));
            }
        }
        n
    }
    /// Whether a moving wheel rubs on bent bodywork while nothing else happens.
    fn rub(&mut self) -> bool {
        if (0..32).any(|n| (self.tyre[n] - self.tyre0[n]).abs() > if n & 7 < 3 { 0.006 } else { 0.03 }) {
            self.tyre0 = self.tyre;
            self.rubs = 5;
        }
        if self.rubs < 1 {
            return false;
        }
        self.rubs -= 1;
        let mut i = false;
        for n in 0..self.panels.len() {
            let p = &self.panels[n];
            if p.loose || p.lump || !matches!(p.kind, Kind::Sheet | Kind::Field | Kind::Soft) {
                continue;
            }
            let by = self.tyres_by(n);
            self.panels[n].by = by;
            if by != 0 && self.tyre(n, false) > RUBBER + 0.006 {
                i = true;
                let p = &mut self.panels[n];
                if p.kind == Kind::Sheet {
                    p.active = p.active.max(6);
                } else {
                    p.rub = true;
                }
            }
        }
        i
    }

    fn jolt(&mut self, t: &Vehicle, e: &Frame, v0: &[f64; 3]) {
        let n = &mut self.acc;
        if !e.awake || e.csum <= 0.0 {
            for n in n.iter_mut() {
                *n = (*n as f64 * 0.4) as f32;
            }
        } else {
            let i = &e.r;
            let [o, a, l] = std::array::from_fn(|k| (t.vel[k] - v0[k]) * 120.0);
            for (k, n) in n.iter_mut().enumerate() {
                *n = (*n as f64 + (i[k] * o + i[k + 3] * a + i[k + 6] * l - *n as f64) * 0.55) as f32;
            }
        }
        self.g = hypot(&n.map(|n| n as f64));
        self.gm += (self.g - self.gm) * LAG;
    }

    /// Obstacles and ground in the car's axes.
    fn local(&mut self, t: &Vehicle, n: &Frame, obs: &[Ob]) {
        // Forget what went away: when it, or another post in its place, comes back,
        // the bodywork must not be swept along from where it was then.
        let kept = if t.tick == self.ob_tick.wrapping_add(1) { self.no } else { 0 };
        self.ob_id[kept..].fill(None);
        self.ob_tick = t.tick;
        self.no = 0;
        self.way = 0.0;
        if !n.awake {
            self.any_ground = false;
            return;
        }
        let r = &n.r;
        let o = t.cg;
        let (a, l) = (t.car.cg.y, t.car.cg.z);
        for f in obs.iter().take(OBS) {
            let u = self.no;
            self.no += 1;
            let h = &mut self.o[u * 11..u * 11 + 11];
            let [g, m, d] = [f.x - o[0], f.y - o[1], f.z - o[2]];
            let id = Some((f.ghost.is_some(), f.solid));
            let same = self.ob_id[u] == id;
            self.ob_id[u] = id;
            let x = [
                r[0] * g + r[3] * m + r[6] * d,
                r[1] * g + r[4] * m + r[7] * d + a,
                r[2] * g + r[5] * m + r[8] * d + l,
            ];
            for k in 0..3 {
                h[3 + k] = if same { h[k] } else { x[k] };
                h[k] = x[k];
                h[6 + k] = r[3 + k];
            }
            h[9] = f.r;
            h[10] = if f.h != 0.0 { f.h } else { 2.0 };
            self.way = f64::max(self.way, hypot2(x[0] - h[3], x[2] - h[5]));
        }
        for g in 0..3 {
            self.vl[g] = (r[g] * t.vel[0] + r[g + 3] * t.vel[1] + r[g + 6] * t.vel[2]) as f32;
            self.wl[g] = (r[g] * t.angvel[0] + r[g + 3] * t.angvel[1] + r[g + 6] * t.angvel[2]) as f32;
        }
        self.vl[3] = a as f32;
        self.vl[4] = l as f32;
        self.any_ground = false;
        if !n.ground_on {
            return;
        }
        for u in 0..n.n {
            self.pl_on[u] = n.g_on[u];
            if !n.g_on[u] {
                continue;
            }
            let p = u * 4;
            let [g, m, d] = [n.gh[p], n.gh[p + 1], n.gh[p + 2]];
            let s = &mut self.pl[p..p + 4];
            s[0] = (r[0] * g + r[3] * m + r[6] * d) as f32;
            s[1] = (r[1] * g + r[4] * m + r[7] * d) as f32;
            s[2] = (r[2] * g + r[5] * m + r[8] * d) as f32;
            s[3] = (n.gh[p + 3] - (g * o[0] + m * o[1] + d * o[2]) + s[1] as f64 * a + s[2] as f64 * l) as f32;
            self.any_ground = true;
        }
    }
    fn is_near(&self, t: usize) -> bool {
        let c = at3(&self.bounds, t * 4);
        let rad = self.bounds[t * 4 + 3] as f64;
        self.o[..self.no * 11].chunks_exact(11).any(|i| {
            let d = sub(c, [i[0], i[1], i[2]]);
            let c = dot(d, [i[6], i[7], i[8]]);
            let f = rad + i[9] + 0.15;
            dot(d, d) - c * c < f * f
        })
    }

    /// Parts that go where the structure goes.
    fn follow(&mut self, t: usize, e: f64, last: bool) {
        self.aim(t, e);
        let p = &self.panels[t];
        let (l, h) = (p.a * 3, p.e * 3);
        let guard = last && !p.guard.is_empty();
        let (near, by) = (p.near, p.by != 0);
        if follow(&mut self.x, &self.ti, &mut self.tl, &self.off, l, h) > 1e-5 {
            self.panels[t].stir = true;
        }
        if near || guard || by {
            let mut f = false;
            for u in 0..PASSES {
                let p = u == PASSES - 1;
                let mut g = guard && self.clear(t);
                if by && self.tyre(t, true) > 0.0 {
                    g = true;
                }
                if near && self.touch(t, e, p && last, if u > 0 { 0.0 } else { DRAG }) {
                    g = true;
                }
                if !g {
                    break;
                }
                f = true;
                if !p {
                    let p = &self.panels[t];
                    limit(&mut self.x, &self.la, &self.lb, &self.l0, p.l0, p.l1);
                }
            }
            if f {
                let mut u = 0.0;
                for p in (l..h).step_by(3) {
                    set3(&mut self.off, p, sub(at3(&self.x, p), at3(&self.ti, p)));
                    let d = sub(at3(&self.x, p), at3(&self.ti, p));
                    u += dot(d, d).sqrt();
                }
                let p = &mut self.panels[t];
                p.out = u / (p.e - p.a) as f64;
                p.stir = true;
            }
        }
        if last && self.panels[t].stir {
            let p = &mut self.panels[t];
            for l in p.l0..p.l1 {
                let (h, c) = (self.la[l], self.lb[l]);
                let d = f64::min(1.0, (dist(&self.x, h, c) - self.l0[l] as f64).abs() / self.ls[l] as f64);
                for h in [h, c] {
                    if d > self.strain[h] as f64 {
                        self.strain[h] = d as f32;
                    }
                }
            }
            p.crush = furthest(&self.x, &self.x0, l, h);
        }
    }
    fn aim(&mut self, t: usize, e: f64) {
        let t = &self.panels[t];
        if t.ride.is_empty() {
            blend(&mut self.ti, &self.x0, &self.tp, &self.t, e, t.a * 3, t.e * 3);
            return;
        }
        for (o, a) in (t.a..t.e).zip(&t.ride) {
            let mut f = at3(&self.x0, o * 3);
            for (&m, &d) in a.i.iter().zip(&a.w) {
                let (x, x0) = (at3(&self.x, m * 3), at3(&self.x0, m * 3));
                for k in 0..3 {
                    f[k] += (x[k] - x0[k]) * d as f64;
                }
            }
            set3(&mut self.ti, o * 3, f);
        }
    }
    fn settle(&mut self, t: usize) {
        self.aim(t, 1.0);
        for o in self.panels[t].a * 3..self.panels[t].e * 3 {
            self.tl[o] = self.ti[o];
            let d = self.x[o] as f64 - self.ti[o] as f64;
            self.off[o] = if d.abs() < 5e-4 { 0.0 } else { d as f32 };
        }
    }

    /// Sheet metal: springs, folds, contacts, then what stays bent.
    fn sheet(&mut self, id: usize, e: f64, first: bool, last: bool) {
        let t = &self.panels[id];
        let (x, b, l0, l1, y) = (t.a, t.e, t.l0, t.l1, t.shape);
        let (cell, stiff, guard, by, tear) =
            (t.name == "cell", t.stiff, !t.guard.is_empty(), t.by != 0, t.tear);
        let touch = self.no > 0 || self.any_ground;
        blend(&mut self.ti, &self.x0, &self.tp, &self.t, e, x * 3, b * 3);
        if first {
            normals(&self.x, &mut self.nrm, &self.ts, &self.tq, x, b);
        }
        if !cell && self.g > 60.0 {
            let k = INERTIA / 14400.0 / self.sub;
            let d = self.acc.map(|a| -(a as f64) * k);
            for l in (x * 3..b * 3).step_by(3) {
                let t = at3(&self.nrm, l);
                let h = dot(d, t) * (1.0 - INPLANE);
                add3(&mut self.x, l, std::array::from_fn(|k| d[k] * INPLANE + t[k] * h));
            }
        }
        // Taken out while it works on the rest of the skin.
        let mut far = self.panels[id].far.take();
        if let Some(far) = &mut far {
            self.hit[x..b].fill(false);
            if touch {
                self.touch(id, e, false, 0.0);
            }
            match far {
                Far::Plate(p) => p.step(self, id),
                Far::Board(p) => p.step(self, id),
            }
        }
        self.panels[id].left = self.panels[id].mounts.iter().filter(|m| !self.mounts[**m].broken).count() as u32;
        for pass in 0..ITERS {
            let end = pass == ITERS - 1;
            links(&mut self.x, &self.order[l0..l1], &self.la, &self.lb, &self.lr, &self.ldead, l0, y.push);
            bending(&mut self.x, &self.nrm, &self.bs, &self.bq, &self.c0, &self.fold, x, b, y.bend, y.soft);
            pulled(&mut self.x, &self.ti, &self.n0, &self.pull, &self.gap, x, b);
            if let (true, Some(Far::Board(p))) = (stiff, &mut far) {
                p.pull(self, id, last && end);
            }
            if !cell {
                for k in 0..self.panels[id].mounts.len() {
                    let m = self.panels[id].mounts[k];
                    if !self.mounts[m].broken {
                        self.hold(m, last && end);
                    }
                }
            }
            if guard && last && end {
                self.clear(id);
            }
            if by && end {
                self.tyre(id, true);
            }
            if touch {
                self.touch(id, e, end, if pass > 0 { 0.0 } else { DRAG });
            }
        }
        self.yields(l0, l1, y.crumple, tear);
        self.panels[id].torn += self.cut.len() as u32;
        if let Some(Far::Plate(p)) = &mut far {
            for c in &self.cut {
                p.tear(c - l0);
            }
        }
        self.panels[id].far = far;
        normals(&self.x, &mut self.nrm, &self.ts, &self.tq, x, b);
        self.folds(x, b, y.yields);
        if last {
            self.panels[id].crush = furthest(&self.x, &self.x0, x * 3, b * 3);
        }
    }

    /// Links stretched or squeezed for good, and torn ones.
    fn yields(&mut self, from: usize, to: usize, crumple: f64, tear: f64) {
        self.cut.clear();
        for y in from..to {
            if self.ldead[y] {
                continue;
            }
            let (w, s) = (self.la[y], self.lb[y]);
            let (z, d, own) = (self.l0[y] as f64, self.ls[y] as f64, self.lr[y] as f64);
            let r = dist(&self.x, w, s) - own;
            let i = EY * d;
            let c;
            if r < -i {
                let k = (r + i) * crumple;
                c = if own + k < DENSE * z { DENSE * z - own } else { k };
            } else if r > i {
                c = (r - i) * 0.7;
                let (a, b) = (self.rip[w], self.rip[s]);
                let k = if a as u32 + b as u32 == 0 {
                    WHOLE
                } else if a > 2 || b > 2 {
                    FRAY
                } else {
                    1.0
                };
                if own + c > z + d * tear * self.lt[y] as f64 * k {
                    self.ldead[y] = true;
                    self.rip[w] = self.rip[w].wrapping_add(1);
                    self.rip[s] = self.rip[s].wrapping_add(1);
                    self.strain[w] = 1.0;
                    self.strain[s] = 1.0;
                    if self.cut.len() < CUTS {
                        self.cut.push(y);
                    }
                    continue;
                }
            } else {
                continue;
            }
            self.lr[y] = (own + c) as f32;
            let a = f64::min(1.0, (self.lr[y] as f64 - z).abs() / d * 1.5);
            for h in [w, s] {
                if a > self.strain[h] as f64 {
                    self.strain[h] = a as f32;
                }
            }
        }
    }

    /// Bends that stay.
    fn folds(&mut self, from: usize, to: usize, yields: f64) {
        let mut any = false;
        for g in from..to {
            let m = bend(&self.x, &self.nrm, &self.bs, &self.bq, g) - self.c0[g] as f64;
            let d = yields / (1.0 + self.fold[g] as f64 * 2.0);
            self.sag[g] = if m > d {
                (m - d) * 0.8
            } else if m < -d {
                (m + d) * 0.8
            } else {
                0.0
            } as f32;
            any |= self.sag[g] != 0.0;
        }
        if !any {
            return;
        }
        for g in from..to {
            let m = self.sag[g] as f64;
            if m == 0.0 {
                continue;
            }
            let ring = &self.bq[self.bs[g] as usize..self.bs[g + 1] as usize];
            let x: f64 = ring.iter().map(|s| self.sag[*s as usize / 3] as f64).sum();
            let mut b = if ring.is_empty() { m } else { m * (1.0 - EVEN) + x / ring.len() as f64 * EVEN };
            if b * m <= 0.0 {
                continue;
            }
            if b * m > m * m {
                b = m;
            }
            self.c0[g] = (self.c0[g] as f64 + b) as f32;
            let y = (self.c0[g] as f64 - self.cr[g] as f64).abs();
            self.fold[g] = f64::min(4.0, f64::max(self.fold[g] as f64, y * 110.0)) as f32;
            let w = f64::min(0.9, y * 40.0);
            if w > self.strain[g] as f64 {
                self.strain[g] = w as f32;
            }
        }
    }

    /// A fixing pulls its panel into place, or lets go.
    fn hold(&mut self, id: usize, judge: bool) {
        let t = &mut self.mounts[id];
        if self.panels[t.to].loose {
            if !t.held {
                t.broken = true;
                self.broke += 1;
            }
            return;
        }
        let d = sub(drift(&self.x, &self.x0, &t.on), drift(&self.x, &self.x0, &t.own));
        if judge {
            let bent = |n: &Near| n.i.iter().zip(&n.w).fold(0.0, |d, (i, w)| d + self.strain[*i] as f64 * *w as f64);
            let m = &mut self.panels[t.part];
            let load = dot(d, d).sqrt() / t.limit
                + m.heft * m.mounts.len() as f64 / m.left as f64 * self.gm / t.strength
                + t.frail * (f64::max(0.0, bent(&t.own) - 0.12) + f64::max(0.0, bent(&t.on) - 0.2));
            if load > 1.0 {
                t.over += 1;
                if t.over > 1 || load > 2.5 {
                    t.broken = true;
                    m.left -= 1;
                    self.broke += 1;
                    return;
                }
            } else {
                t.over = 0;
            }
        }
        for (&i, &w) in t.own.i.iter().zip(&t.own.w) {
            add3(&mut self.x, i * 3, times(d, w as f64 / t.own.w[0] as f64 * 0.95));
        }
    }

    /// Pushes a part out of obstacles and the ground.
    fn touch(&mut self, id: usize, e: f64, mark: bool, drag: f64) -> bool {
        let t = &mut self.panels[id];
        let mut g = self.any_ground;
        let c = at3(&self.bounds, id * 4);
        let rad = self.bounds[id * 4 + 3] as f64;
        for o in self.o[..self.no * 11].chunks_exact(11) {
            let v = [o[0] - o[3], o[1] - o[4], o[2] - o[5]];
            let p = [o[3] + v[0] * e, o[4] + v[1] * e, o[5] + v[2] * e];
            let up = [o[6], o[7], o[8]];
            let r = o[9] + 0.004;
            let d = sub(c, p);
            let along = dot(d, up);
            let i = rad * 1.4 + r + 0.1;
            if dot(d, d) - along * along > i * i {
                continue;
            }
            let post = Post { p, up, r, h: o[10], v };
            if post_touch(
                &mut self.x, &mut self.hit, &mut self.scrape, t.a, t.e, &post, drag, 1.0 / self.sub,
                if mark { SCRATCH } else { 0.0 },
            ) {
                t.press = 3;
                g = true;
            }
        }
        if self.any_ground {
            let most = 1.0 / 120.0 / self.sub;
            let snag = if drag != 0.0 { SNAG } else { 0.0 };
            let wear = if mark { self.slide } else { 0.0 };
            let (o, a) = (self.vl.map(|v| v as f64), self.wl.map(|v| v as f64));
            for p in t.a..t.e {
                let g = self.bi[p * BINDS] as usize;
                if !self.pl_on[g] {
                    continue;
                }
                let r = &self.pl[g * 4..g * 4 + 4];
                let n = [r[0] as f64, r[1] as f64, r[2] as f64];
                let s = at3(&self.x, p * 3);
                let y = r[3] as f64 - s[0] * n[0] - s[1] * n[1] - s[2] * n[2];
                if y <= -0.006 {
                    continue;
                }
                if y > 0.0 {
                    self.hit[p] = true;
                    let w = if y < 0.25 { y } else { 0.25 };
                    add3(&mut self.x, p * 3, times(n, w));
                    if snag > 0.0 {
                        let s = at3(&self.x, p * 3);
                        let (m, q) = (s[1] - o[3], s[2] - o[4]);
                        let v = [o[0] + a[1] * q - a[2] * m, o[1] + a[2] * s[0] - a[0] * q, o[2] + a[0] * m - a[1] * s[0]];
                        let z = dot(v, n);
                        let v = sub(v, times(n, z));
                        let d = f64::min(most, snag * w / (dot(v, v).sqrt() + 1e-6));
                        add3(&mut self.x, p * 3, times(v, -d));
                    }
                }
                if wear > 0.0 {
                    self.scrape[p] = f64::min(1.0, self.scrape[p] as f64 + wear) as f32;
                }
            }
        }
        g
    }

    /// Small solid parts are pushed aside whole.
    fn shove(&mut self, id: usize) {
        let t = &mut self.panels[id];
        let Some(i) = &mut t.shift else { return };
        let a = at3(&self.t, t.a * 3);
        for o in self.o[..self.no * 11].chunks_exact(11) {
            let u = [o[6], o[7], o[8]];
            let m: [f64; 3] = std::array::from_fn(|k| t.centre[k] + a[k] + i[k] - o[k]);
            let x = dot(m, u);
            let b = sub(m, times(u, x));
            let s = dot(b, b).sqrt() + 1e-6;
            let r = o[9] + t.half * 1.1;
            if s < r && x < o[10] && x > -0.4 {
                t.press = 3;
                let k = (r - s) / s;
                for j in 0..3 {
                    i[j] += b[j] * k;
                }
            }
        }
    }
    /// Glass and solid parts go along with what carries them.
    fn ride(&mut self, id: usize) {
        let t = &self.panels[id];
        if t.host.is_none() && t.moved == 0.0 {
            return;
        }
        if t.shift.is_some() && t.ride.is_empty() && self.no > 0 {
            self.shove(id);
        }
        let t = &mut self.panels[id];
        let a = t.shift.unwrap_or_default();
        let mut most = 0.0;
        for c in t.a..t.e {
            let f = c * 3;
            let u = if t.ride.is_empty() {
                let u = at3(&self.t, f);
                [u[0] + a[0], u[1] + a[1], u[2] + a[2]]
            } else {
                drift(&self.x, &self.x0, &t.ride[c - t.a])
            };
            let (x0, x) = (at3(&self.x0, f), at3(&self.x, f));
            let to = [x0[0] + u[0], x0[1] + u[1], x0[2] + u[2]];
            most = f64::max(most, (to[0] - x[0]).abs() + (to[1] - x[1]).abs() + (to[2] - x[2]).abs());
            set3(&mut self.x, f, to);
        }
        if most > 1e-5 {
            t.version += 1;
            t.crush = f64::max(t.crush, most);
            if t.kind == Kind::Glass {
                t.stress = warp(&self.x, &self.x0, t);
            }
        }
    }

    /// Works out how far each node of a part has turned, for drawing.
    pub fn turn(&mut self, id: usize) {
        let t = &self.panels[id];
        if t.kind == Kind::Solid {
            if let Some(r) = t.ride.first() {
                let from = r.i[0] * 4;
                self.q.copy_within(from..from + 4, t.a * 4);
            }
            return;
        }
        let flat = matches!(t.kind, Kind::Sheet | Kind::Glass);
        if flat {
            normals(&self.x, &mut self.nrm, &self.ts, &self.tq, t.a, t.e);
        }
        for c in t.a..t.e {
            let (p, g) = (self.ra[c], self.ra[c + 1]);
            if g - p < 2 {
                continue;
            }
            let (s, t) = (at3(&self.x, c * 3), at3(&self.x0, c * 3));
            // Covariance: rows are the straight shape, columns the bent one.
            let (mut m, mut size) = ([[0.0; 3]; 3], 0.0);
            for &r in &self.rn[p..g] {
                let i = sub(at3(&self.x, r * 3), s);
                let l = sub(at3(&self.x0, r * 3), t);
                for a in 0..3 {
                    for b in 0..3 {
                        m[a][b] += i[b] * l[a];
                    }
                }
                size += dot(l, l);
            }
            if flat {
                let d = size * 0.7;
                let (r, a) = (at3(&self.nr, c * 3), at3(&self.nrm, c * 3));
                for i in 0..3 {
                    for b in 0..3 {
                        m[i][b] += a[b] * r[i] * d;
                    }
                }
            }
            let q = &mut self.q[c * 4..c * 4 + 4];
            let [mut t, mut e, mut k, mut z] = [q[0] as f64, q[1] as f64, q[2] as f64, q[3] as f64];
            for _ in 0..6 {
                let r = [
                    [1.0 - 2.0 * (e * e + k * k), 2.0 * (t * e + z * k), 2.0 * (t * k - z * e)],
                    [2.0 * (t * e - z * k), 1.0 - 2.0 * (t * t + k * k), 2.0 * (e * k + z * t)],
                    [2.0 * (t * k + z * e), 2.0 * (e * k - z * t), 1.0 - 2.0 * (t * t + e * e)],
                ];
                let (mut w, mut sum) = ([0.0; 3], 0.0);
                for a in 0..3 {
                    let (r, m) = (r[a], m[a]);
                    w[0] += r[1] * m[2] - r[2] * m[1];
                    w[1] += r[2] * m[0] - r[0] * m[2];
                    w[2] += r[0] * m[1] - r[1] * m[0];
                    sum += dot(r, m);
                }
                let w = w.map(|w| w / (sum.abs() + 1e-9));
                let len = dot(w, w).sqrt();
                if len < 0.001 {
                    break;
                }
                let half = f64::min(len, 1.5) / 2.0;
                let (l, j) = (times(w, sin(half) / len), cos(half));
                let xt = j * t + l[0] * z + l[1] * k - l[2] * e;
                let yt = j * e + l[1] * z + l[2] * t - l[0] * k;
                let it = j * k + l[2] * z + l[0] * e - l[1] * t;
                let at = j * z - l[0] * t - l[1] * e - l[2] * k;
                let d = 1.0 / (xt * xt + yt * yt + it * it + at * at).sqrt();
                (t, e, k, z) = (xt * d, yt * d, it * d, at * d);
            }
            q.copy_from_slice(&[t as f32, e as f32, k as f32, z as f32]);
        }
    }

    pub(super) fn reset(&mut self, id: usize) {
        let t = &mut self.panels[id];
        let (a, e) = (t.a, t.e);
        self.x[a * 3..e * 3].copy_from_slice(&self.x0[a * 3..e * 3]);
        self.off[a * 3..e * 3].fill(0.0);
        for q in self.q[a * 4..e * 4].chunks_exact_mut(4) {
            q.copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
        }
        for s in [&mut self.strain, &mut self.scrape, &mut self.lost, &mut self.soil, &mut self.fold] {
            s[a..e].fill(0.0);
        }
        self.c0[a..e].copy_from_slice(&self.cr[a..e]);
        self.lr[t.l0..t.l1].copy_from_slice(&self.l0[t.l0..t.l1]);
        self.ldead[t.l0..t.l1].fill(false);
        self.rip[a..e].copy_from_slice(&self.rip0[a..e]);
        for m in &t.mounts {
            let m = &mut self.mounts[*m];
            m.broken = false;
            m.held = false;
            m.over = 0;
        }
        if let Some(s) = &mut t.shift {
            *s = [0.0; 3];
        }
        t.active = 0;
        t.loose = false;
        t.crush = 0.0;
        t.out = 0.0;
        t.torn = 0;
        t.seen = 0;
        t.stress = 0.0;
        t.version += 1;
        let links = t.l0..t.l1;
        match &mut t.far {
            Some(Far::Plate(p)) => p.reset(),
            Some(Far::Board(p)) => p.reset(&mut self.lt[links]),
            None => {}
        }
        self.bound(id);
    }

    /// Puts right everything, or the panels in some zones of the car.
    pub fn repair(&mut self, frame: &Frame, some: Option<(&[u8], &[String])>) {
        for i in 0..self.panels.len() {
            let (p, n) = (&self.panels[i], self.panels[i].name);
            let side = |l: &str, r: &str| {
                starts(n, &["door", "mirror", "glass_door"]) && (n.ends_with(l) || n.ends_with(r))
            };
            if some.is_none_or(|(z, jobs)| {
                p.front && z.contains(&zone::FRONT)
                    || p.rear && z.contains(&zone::REAR)
                    || side("_L", "_RL") && z.contains(&zone::DOOR_L)
                    || side("_R", "_RR") && z.contains(&zone::DOOR_R)
                    || n == "cell" && z.contains(&zone::ROOF)
                    || p.kind == Kind::Glass && jobs.iter().any(|j| j == "glass")
            }) {
                self.reset(i);
            }
        }
        self.fv = None;
        self.targets(frame);
        self.tp.copy_from_slice(&self.t);
        self.shape_cores(frame);
        self.soft(|s, i| s.settle(i));
        self.broke = 0;
        self.busy = false;
        self.version += 1;
        self.damaged = self.panels.iter().any(|p| p.crush > 0.002);
        self.still();
    }
    /// Parts that only follow, those that ride on others last.
    fn soft(&mut self, mut f: impl FnMut(&mut Skin, usize)) {
        for riding in [false, true] {
            for i in 0..self.panels.len() {
                let p = &self.panels[i];
                if matches!(p.kind, Kind::Field | Kind::Soft) && !p.loose && p.ride.is_empty() != riding {
                    f(self, i);
                }
            }
        }
    }

    fn pack(&self, t: &Panel) -> Vec<u8> {
        let mut i = Vec::with_capacity((t.e - t.a) * NODE);
        for o in t.a..t.e {
            for l in o * 3..o * 3 + 3 {
                let d = round((self.x[l] as f64 - self.x0[l] as f64) * 4e3);
                i.extend((clamp(d, -32767.0, 32767.0) as i16).to_le_bytes());
            }
            for s in [&self.strain, &self.scrape, &self.lost, &self.soil] {
                // The original lets this wrap around as well.
                i.push(round(s[o] as f64 * 255.0) as i64 as u8);
            }
        }
        i
    }
    fn unpack(&mut self, id: usize, b: &[u8]) {
        let t = &mut self.panels[id];
        if b.len() != (t.e - t.a) * NODE {
            return;
        }
        for (o, b) in (t.a..t.e).zip(b.chunks_exact(NODE)) {
            for l in 0..3 {
                let d = i16::from_le_bytes([b[l * 2], b[l * 2 + 1]]) as f64;
                self.x[o * 3 + l] = (self.x0[o * 3 + l] as f64 + d / 4e3) as f32;
            }
            let part = |k: usize| (b[k] as f64 / 255.0) as f32;
            (self.strain[o], self.scrape[o]) = (part(6), part(7));
            (self.lost[o], self.soil[o]) = (part(8), part(9));
        }
        t.version += 1;
        self.version += 1;
    }
    pub(super) fn save(&self) -> IndexMap<String, (String, u64, i64)> {
        let broken = |t: &Panel| t.mounts.iter().map(|m| self.mounts[*m].broken).collect::<Vec<_>>();
        self.panels
            .iter()
            .filter(|t| t.crush > 0.002 || broken(t).contains(&true))
            .map(|t| {
                let bits = broken(t).iter().enumerate().fold(0, |b, (i, m)| b | (*m as u64) << i);
                (t.name.to_string(), (to_text(&self.pack(t)), bits, round(t.stress * 1e3) as i64))
            })
            .collect()
    }
    pub(super) fn load(&mut self, frame: &Frame, t: &IndexMap<String, (String, u64, i64)>) {
        self.repair(frame, None);
        self.soft(|s, i| {
            s.aim(i, 1.0);
            let r = s.panels[i].a * 3..s.panels[i].e * 3;
            s.x[r.clone()].copy_from_slice(&s.ti[r]);
        });
        for (name, (nodes, bits, stress)) in t {
            let Some(id) = self.find(name) else { continue };
            self.unpack(id, &from_text(nodes));
            let i = &mut self.panels[id];
            i.stress = *stress as f64 / 1e3;
            i.crush = 0.01;
            for (r, m) in i.mounts.iter().enumerate() {
                self.mounts[*m].broken = bits >> r & 1 == 1;
            }
            let (a, e, links, tear) = (i.a, i.e, i.l0..i.l1, i.tear);
            let mut far = i.far.take();
            for n in links.clone() {
                let (la, lb) = (self.la[n], self.lb[n]);
                let r = dist(&self.x, la, lb);
                if r > (self.l0[n] as f64 + self.ls[n] as f64 * tear * self.lt[n] as f64) * 1.05 {
                    self.ldead[n] = true;
                    if let Some(Far::Plate(p)) = &mut far {
                        p.tear(n - links.start);
                    }
                    (self.rip[la], self.rip[lb]) = (1, 1);
                } else {
                    self.lr[n] = r as f32;
                }
            }
            match &mut far {
                Some(Far::Plate(p)) => p.settle(&self.x),
                Some(Far::Board(p)) => p.settle(self, links, a),
                None => {}
            }
            self.panels[id].far = far;
            normals(&self.x, &mut self.nrm, &self.ts, &self.tq, a, e);
            for n in a..e {
                self.c0[n] = bend(&self.x, &self.nrm, &self.bs, &self.bq, n) as f32;
                self.fold[n] = self.strain[n] * 2.0;
            }
        }
        self.soft(|s, i| s.settle(i));
        for i in 0..self.panels.len() {
            self.bound(i);
        }
        self.damaged = true;
        self.version += 1;
        self.still();
    }

    /// Where a node is drawn, between the last two steps like the car itself.
    pub fn shown(&self, node: usize) -> [f32; 3] {
        let t = if self.moved { self.part as f32 } else { 1.0 };
        std::array::from_fn(|k| {
            let (a, b) = (self.px[node * 3 + k], self.x[node * 3 + k]);
            if t == 1.0 { b } else { a + (b - a) * t }
        })
    }
    /// The metal was put into shape, not bent there: nothing to draw in between.
    fn still(&mut self) {
        self.moved = false;
        self.px.copy_from_slice(&self.x);
    }

    /// Nodes of a part.
    pub fn nodes(&self, id: usize) -> std::ops::Range<usize> {
        self.panels[id].a..self.panels[id].e
    }
}

pub fn lump_name(gearbox: bool) -> &'static str {
    if gearbox { "gearbox" } else { "engine" }
}

/// Ties a point of the engine or gearbox to its own nodes, trilinearly.
fn inside(t: &super::frame::Lump, o: &mut [u16], a: &mut [f32], at: [f64; 3]) {
    let mut h: Vec<(usize, f64)> =
        o.iter().zip(a.iter()).map(|(o, a)| (*o as usize, *a as f64)).filter(|w| w.1 > 0.0).collect();
    h.sort_by(|w, s| s.1.total_cmp(&w.1));
    let c = |w: &[f64], s: f64| {
        let mut m = 0;
        while m < w.len() - 2 && s > w[m + 1] {
            m += 1;
        }
        (m, clamp((s - w[m]) / (w[m + 1] - w[m]), 0.0, 1.0))
    };
    let ((f, u), (p, g), (m, d)) = (c(&t.x, at[0]), c(&t.y, at[1]), c(&t.z, at[2]));
    let over = |s: &[f64], v: f64, last: usize| f64::max(0.0, f64::max(s[0] - v, v - s[last]));
    let v = hypot(&[over(&t.x, at[0], t.nx - 1), over(&t.y, at[1], 1), over(&t.z, at[2], t.nz - 1)]);
    let x = clamp((v - 0.06) / 0.22, 0.0, 1.0);
    let mut b = vec![];
    for w in 0..8 {
        let s = if w & 1 != 0 { u } else { 1.0 - u }
            * if w & 2 != 0 { g } else { 1.0 - g }
            * if w & 4 != 0 { d } else { 1.0 - d }
            * (1.0 - x);
        if s > 0.0 {
            b.push((t.first + f + (w & 1) + t.nx * (p + (w >> 1 & 1) + t.ny * (m + (w >> 2))), s));
        }
    }
    for w in h {
        if x > 0.0 && b.len() < BINDS {
            b.push((w.0, w.1 * x));
        }
    }
    let y: f64 = b.iter().map(|w| w.1).sum();
    for w in 0..BINDS {
        o[w] = b.get(w).unwrap_or(&b[0]).0 as u16;
        a[w] = b.get(w).map_or(0.0, |b| (b.1 / y) as f32);
    }
}

/// Which side of a lump each node starts on.
fn sides(x: &[f32], from: usize, to: usize, e: &super::frame::Lump) -> Guard {
    let mut g = Guard { list: vec![], side: vec![] };
    for o in from..to {
        let [a, l, h] = at3(x, o * 3);
        let tests =
            [h > e.z[e.nz - 1], h < e.z[0], a > e.x[e.nx - 1], a < e.x[0], l > e.y[1], l < e.y[0]];
        let c = tests.iter().enumerate().fold(0u8, |c, (k, t)| c | (*t as u8) << k);
        if c != 0 {
            g.list.push(o);
            g.side.push(c);
        }
    }
    g
}

fn normals(s: &[f32], t: &mut [f32], e: &[u32], i: &[u32], n: usize, r: usize) {
    for o in n..r {
        let l = at3(s, o * 3);
        let mut u = [0.0; 3];
        for d in i[e[o] as usize..e[o + 1] as usize].chunks_exact(2) {
            let b = sub(at3(s, d[0] as usize), l);
            let c = sub(at3(s, d[1] as usize), l);
            u[0] += b[1] * c[2] - b[2] * c[1];
            u[1] += b[2] * c[0] - b[0] * c[2];
            u[2] += b[0] * c[1] - b[1] * c[0];
        }
        let m = dot(u, u).sqrt();
        if m > 1e-7 {
            set3(t, o * 3, u.map(|u| u / m));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn links(s: &mut [f32], order: &[u32], t: &[usize], e: &[usize], i: &[f32], n: &[bool], from: usize, a: f64) {
    let s = s.as_chunks_mut::<3>().0;
    for &l in order {
        let l = from + l as usize;
        if n[l] {
            continue;
        }
        let (h, c) = (t[l], e[l]);
        let (p, q) = (s[h].map(f64::from), s[c].map(f64::from));
        let f = sub(q, p);
        let g = dot(f, f).sqrt() + 1e-9;
        let m = g - i[l] as f64;
        let v = times(f, if m > 0.0 { 0.5 } else { a } * m / g);
        s[h] = std::array::from_fn(|k| (p[k] + v[k]) as f32);
        s[c] = std::array::from_fn(|k| (q[k] - v[k]) as f32);
    }
}

/// Distance of a node from the middle of its ring, along the normal.
fn bend(s: &[f32], t: &[f32], e: &[u32], i: &[u32], n: usize) -> f64 {
    let ring = &i[e[n] as usize..e[n + 1] as usize];
    if ring.is_empty() {
        return 0.0;
    }
    let l = ring.len() as f64;
    let mut h = [0.0; 3];
    for p in ring {
        let x = at3(s, *p as usize);
        for k in 0..3 {
            h[k] += x[k];
        }
    }
    dot(sub(at3(s, n * 3), h.map(|h| h / l)), at3(t, n * 3))
}

#[allow(clippy::too_many_arguments)]
fn bending(
    s: &mut [f32], t: &[f32], e: &[u32], i: &[u32], n: &[f32], r: &[f32], o: usize, a: usize, l: f64, h: f64,
) {
    for c in o..a {
        let ring = &i[e[c] as usize..e[c + 1] as usize];
        if ring.is_empty() {
            continue;
        }
        let w = (bend(s, t, e, i, c) - n[c] as f64) * l / (1.0 + r[c] as f64 * h);
        let x = at3(t, c * 3);
        add3(s, c * 3, times(x, w).map(|v| -v));
        let m = times(x, w / ring.len() as f64);
        for k in ring {
            add3(s, *k as usize, m);
        }
    }
}

/// Pulls panels to the structure, and hard when it comes through them.
fn pulled(s: &mut [f32], t: &[f32], e: &[f32], i: &[f32], n: &[f32], r: usize, o: usize) {
    for a in r..o {
        let h = i[a] as f64;
        let c = sub(at3(t, a * 3), at3(s, a * 3));
        let p = at3(e, a * 3);
        let d = dot(c, p) - n[a] as f64;
        let v = if d > 0.0 { d } else { 0.0 };
        add3(s, a * 3, std::array::from_fn(|k| c[k] * h + p[k] * v));
    }
}

fn furthest(s: &[f32], t: &[f32], e: usize, i: usize) -> f64 {
    let mut n = 0.0;
    for r in (e..i).step_by(3) {
        let d = sub(at3(s, r), at3(t, r));
        n = f64::max(n, d[0].abs() + d[1].abs() + d[2].abs());
    }
    n
}
fn blend(s: &mut [f32], t: &[f32], e: &[f32], i: &[f32], n: f64, r: usize, o: usize) {
    for a in r..o {
        s[a] = (t[a] as f64 + e[a] as f64 + (i[a] as f64 - e[a] as f64) * n) as f32;
    }
}

/// Moves nodes with their targets, keeping their own dents until the structure catches up.
fn follow(s: &mut [f32], t: &[f32], e: &mut [f32], i: &[f32], n: usize, r: usize) -> f64 {
    let mut o = 0.0;
    for a in (n..r).step_by(3) {
        let mut l = at3(i, a);
        let to = at3(t, a);
        let f = dot(l, l);
        if f > 0.0 {
            let p = dot(sub(to, at3(e, a)), l);
            if p > 0.0 {
                l = times(l, if p < f { 1.0 - p / f } else { 0.0 });
            }
        }
        e[a..a + 3].copy_from_slice(&t[a..a + 3]);
        let l = [l[0] + to[0], l[1] + to[1], l[2] + to[2]];
        let d = sub(l, at3(s, a));
        let u = d[0].abs() + d[1].abs() + d[2].abs();
        if u > o {
            o = u;
        }
        set3(s, a, l);
    }
    o
}

/// Keeps links between a fifth and 1.4 times their length.
fn limit(s: &mut [f32], t: &[usize], e: &[usize], i: &[f32], n: usize, r: usize) {
    for l in n..r {
        let (h, c) = (t[l] * 3, e[l] * 3);
        let f = sub(at3(s, c), at3(s, h));
        let g = dot(f, f).sqrt() + 1e-9;
        let m = i[l] as f64;
        let d = if g < m * SQUASH {
            (g - m * SQUASH) * 0.5 / g
        } else if g > m * REACH {
            (g - m * REACH) * 0.5 / g
        } else {
            continue;
        };
        let v = times(f, d);
        add3(s, h, v);
        add3(s, c, times(v, -1.0));
    }
}

fn keep_out(s: &mut [f32], guard: &Guard, i: &[f64], r: f64) -> bool {
    let n = (i.len() - 14) / 2;
    let mut o = false;
    let (a, l) = (i[12] + r, i[13] + r);
    let axis = |k: usize| [i[k], i[k + 1], i[k + 2]];
    for (t, &side) in guard.list.iter().zip(&guard.side) {
        let f = sub(at3(s, t * 3), axis(0));
        let g = dot(f, axis(3));
        if g > a || g < -a {
            continue;
        }
        let m = dot(f, axis(6));
        if m > l || m < -l {
            continue;
        }
        let d = dot(f, axis(9));
        let v = clamp((g / i[12] + 1.0) / 2.0, 0.0, 1.0) * (n - 1) as f64;
        let x = usize::min(n - 2, v.floor() as usize);
        let b = v - x as f64;
        let y = i[14 + x] * (1.0 - b) + i[15 + x] * b + r;
        let w = i[14 + n + x] * (1.0 - b) + i[15 + n + x] * b - r;
        if d > y || d < w {
            continue;
        }
        let (mut best, mut to) = (9.0, None);
        for (bit, depth, ax, sign) in [
            (1, y - d, 9, 1.0),
            (2, d - w, 9, -1.0),
            (4, a - g, 3, 1.0),
            (8, g + a, 3, -1.0),
            (16, l - m, 6, 1.0),
            (32, m + l, 6, -1.0),
        ] {
            if side & bit != 0 && (bit == 1 || depth < best) {
                best = depth;
                to = Some((ax, sign));
            }
        }
        if let Some((ax, sign)) = to {
            add3(s, t * 3, times(axis(ax), best * sign));
            o = true;
        }
    }
    o
}

#[allow(clippy::too_many_arguments)]
fn tyre_touch(s: &mut [f32], t: &[f32], e: usize, i: usize, w: &[f64], c: f64, f: f64, push: bool) -> f64 {
    let hub = [w[0], w[1], w[2]];
    let a = [w[3], w[4], w[5]];
    let moved = w[7] > 0.0;
    let mut g = 0.0;
    let m = c * c + f * f;
    for d in (e * 3..i * 3).step_by(3) {
        let v = sub(at3(s, d), hub);
        let y = dot(v, v);
        if y >= m {
            continue;
        }
        let w = dot(v, a);
        let side = f - w.abs();
        if side <= 0.0 {
            continue;
        }
        let r = f64::max(0.0, y - w * w).sqrt();
        let deep = c - r;
        if deep <= 0.0 {
            continue;
        }
        if !moved {
            let q = sub(at3(s, d), at3(t, d));
            if dot(q, q) < 1e-4 {
                continue;
            }
        }
        if side < deep {
            g = f64::max(g, side);
            if push {
                add3(s, d, times(a, if w < 0.0 { -side } else { side }));
            }
        } else {
            if deep > g {
                g = deep;
            }
            if push {
                add3(s, d, times(sub(v, times(a, w)), deep / (r + 1e-6)));
            }
        }
    }
    g
}

#[derive(Clone)]
struct Post {
    p: [f64; 3],
    up: [f64; 3],
    r: f64,
    h: f64,
    /// How far it moved in this step.
    v: [f64; 3],
}
#[allow(clippy::too_many_arguments)]
fn post_touch(
    s: &mut [f32], hit: &mut [bool], scrape: &mut [f32], from: usize, to: usize, o: &Post, drag: f64, part: f64,
    wear: f64,
) -> bool {
    let mut b = false;
    let f = o.r;
    for w in from..to {
        let m = sub(at3(s, w * 3), o.p);
        let e = dot(m, o.up);
        let k = sub(m, times(o.up, e));
        let r = dot(k, k);
        if r > f * f || e > o.h || e < -0.4 {
            continue;
        }
        b = true;
        hit[w] = true;
        let i = r.sqrt() + 1e-6;
        let a = o.h - e;
        let top = a < f - i && a < 0.2;
        add3(s, w * 3, if top { times(o.up, a) } else { times(k, (f - i) / i) });
        let along = dot(o.v, k) / (i * i);
        let n = sub(o.v, times(k, along));
        let len = dot(n, n).sqrt();
        if drag > 0.0 && !top {
            add3(s, w * 3, times(n, f64::min(part, drag * (f - i) / (len + 1e-6))));
        }
        if wear > 0.0 {
            scrape[w] = f64::min(1.0, scrape[w] as f64 + len * part * wear + 0.004) as f32;
        }
    }
    b
}

/// How far glass is bent, once its overall movement and turning are taken out.
fn warp(e: &[f32], i: &[f32], t: &Panel) -> f64 {
    let r = t.centre;
    let nodes = || (t.a * 3..t.e * 3).step_by(3);
    let mut o = [0.0; 3];
    for k in nodes() {
        let d = sub(at3(e, k), at3(i, k));
        for j in 0..3 {
            o[j] += d[j];
        }
    }
    let o = o.map(|o| o / (t.e - t.a) as f64);
    let (mut h, mut c, mut f) = (0.0, 0.0, 0.0);
    let (mut u, mut p, mut g) = (1e-6, 1e-6, 1e-6);
    let (mut m, mut d, mut v) = (0.0, 0.0, 0.0);
    for q in nodes() {
        let [k, z, y] = sub(at3(i, q), r);
        let [a, b, l] = sub(sub(at3(e, q), at3(i, q)), o);
        h += z * l - y * b;
        c += y * a - k * l;
        f += k * b - z * a;
        u += z * z + y * y;
        p += k * k + y * y;
        g += k * k + z * z;
        m -= k * z;
        d -= k * y;
        v -= z * y;
    }
    let (x, b, y) = (p * g - v * v, d * v - m * g, m * v - d * p);
    let w = 1.0 / (u * x + m * b + d * y);
    let s = (x * h + b * c + y * f) * w;
    let mm = (b * h + (u * g - d * d) * c + (m * d - u * v) * f) * w;
    let n = (y * h + (m * d - u * v) * c + (u * p - m * m) * f) * w;
    let mut most = 0.0;
    for q in nodes() {
        let [k, z, y] = sub(at3(i, q), r);
        let [a, b, l] = sub(sub(at3(e, q), at3(i, q)), o);
        let d = [a - mm * y + n * z, b - n * k + s * y, l - s * z + mm * k];
        most = f64::max(most, dot(d, d));
    }
    most.sqrt() / t.rad
}
