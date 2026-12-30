//! Parts that come loose: panels swinging on their hinges, things dragged along or thrown off,
//! lost wheels and broken glass.
use super::frame::{Frame, Shed};
use super::skin::{at3, dist, drift, Kind, Mount, Near, Skin};
use super::damage::Effects;
use super::faults::Faults;
use super::{EventKind, Vehicle};
use crate::data::{structure, Structure};
use crate::jsmath::*;
use crate::stage::Stage;
use super::wreck::{mil, Mark};
use indexmap::IndexMap;

const G: f64 = 9.81;
const AIR: f64 = 1.2;
const MAX_BODIES: usize = 44;
const ITERS: usize = 6;
const FAR: f64 = 300.0;
const ROWS: usize = 48;
const COLS: usize = 12;
const COL_W: f64 = 0.16;
const COL_0: f64 = 0.96;
const FLOOR: f64 = 0.26;
const CONTACTS: usize = 24;
const NEAR: usize = 8;
const GRIP: [f64; 8] = [1.25, 1.35, 1.3, 0.8, 0.3, 1.4, 1.0, 1.3];
type V = [f64; 3];
const WHEELS: [&str; 4] = ["FL", "FR", "RL", "RR"];

#[inline(always)]
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline(always)]
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
#[inline(always)]
fn times(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
#[inline(always)]
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline(always)]
fn plus(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
/// Matrix (rows) times vector.
#[inline(always)]
fn mul(m: &[f64; 9], v: V) -> V {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}
#[inline(always)]
fn mul_t(m: &[f64; 9], v: V) -> V {
    [
        m[0] * v[0] + m[3] * v[1] + m[6] * v[2],
        m[1] * v[0] + m[4] * v[1] + m[7] * v[2],
        m[2] * v[0] + m[5] * v[1] + m[8] * v[2],
    ]
}
fn quat_mul([i, n, r, o]: [f64; 4], [a, l, h, c]: [f64; 4]) -> [f64; 4] {
    [
        o * a + i * c + n * h - r * l,
        o * l + n * c + r * a - i * h,
        o * h + r * c + i * l - n * a,
        o * c - i * a - n * l - r * h,
    ]
}
fn matrix([e, i, n, r]: [f64; 4]) -> [f64; 9] {
    [
        1.0 - 2.0 * (i * i + n * n),
        2.0 * (e * i - r * n),
        2.0 * (e * n + r * i),
        2.0 * (e * i + r * n),
        1.0 - 2.0 * (e * e + n * n),
        2.0 * (i * n - r * e),
        2.0 * (e * n - r * i),
        2.0 * (i * n + r * e),
        1.0 - 2.0 * (e * e + i * i),
    ]
}
fn mix(t: [f64; 4], e: [f64; 4], i: f64) -> [f64; 4] {
    let n: f64 = (0..4).map(|a| t[a] * e[a]).sum();
    let o = if n < 0.0 { -i } else { i };
    let s: [f64; 4] = std::array::from_fn(|a| t[a] * (1.0 - i) + e[a] * o);
    let r: f64 = s.iter().map(|s| s * s).sum();
    let r = 1.0 / if r != 0.0 { r } else { 1.0 }.sqrt();
    s.map(|s| s * r)
}

/// Suspension pieces go with their wheel, not on their own.
fn corner(name: &str) -> bool {
    name.split_once('_')
        .is_some_and(|(a, w)| matches!(a, "arm" | "strut" | "rod" | "shaft") && WHEELS.contains(&w))
}
fn fixed(name: &str) -> bool {
    ["quarter", "cell", "fuel_cell"].iter().any(|p| name.starts_with(p))
}

/// A fixing between a part and the rest: a real one of the skin, or made up for the exhaust
/// and suspension.
#[derive(Clone)]
struct Fix {
    part: usize,
    to: usize,
    hinge: bool,
    strength: f64,
    p: V,
    own: Near,
    mount: Option<usize>,
    ex: Option<usize>,
}
#[derive(Clone)]
struct Hold {
    fix: Fix,
    all: Vec<Fix>,
}
#[derive(Clone)]
struct Hanger {
    p: V,
    strength: f64,
    to: usize,
    flange: bool,
}
#[derive(Clone)]
struct Joint {
    to: usize,
    all: Vec<usize>,
    ex: Option<usize>,
    /// Anchor in the car, and from the part's centre.
    a: V,
    r: V,
    s: f64,
    j: V,
    k: [f64; 6],
    e: V,
    w: V,
    av: V,
    rw: V,
    over: u32,
}
#[derive(Clone)]
struct Hinge {
    ax: V,
    lo: f64,
    hi: f64,
    ang: f64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Hangs on by something.
    Hanging,
    Off,
}

#[derive(Clone)]
pub struct Body {
    id: u32,
    pub name: &'static str,
    list: Vec<usize>,
    pub wheel: Option<usize>,
    pub m: f64,
    c0: V,
    i: V,
    ii: V,
    pub x: V,
    q: [f64; 4],
    pub v: V,
    w: V,
    x0: V,
    q0: [f64; 4],
    pts: Vec<V>,
    out: Vec<bool>,
    pub rad: f64,
    joints: Vec<Joint>,
    hinge: Option<Hinge>,
    pub state: State,
    /// Panels: direction, area and size, for the wind.
    n: V,
    area: f64,
    len: f64,
    mu: f64,
    bounce: f64,
    sheet: &'static str,
    wear: f64,
    still: f64,
    asleep: bool,
    hidden: bool,
    clear: bool,
    on: bool,
    clank_t: f64,
    rattle_t: f64,
    hit: f64,
    hit_solid: Option<usize>,
    surf: u8,
    slip: f64,
    slam: f64,
    rattle: f64,
    r: f64,
    hw: f64,
}

#[derive(Clone, Copy, Default)]
struct Contact {
    r: V,
    n: V,
    depth: f64,
    v: V,
    bounce: f64,
    inv: f64,
    jn: f64,
    jt: V,
    mu: f64,
}
#[derive(Clone, Copy, PartialEq)]
enum With {
    Ground,
    Car,
    Solid(usize),
}
#[derive(Clone, Copy, Default)]
struct Post {
    id: usize,
    x: f64,
    y: f64,
    z: f64,
    r: f64,
    h: f64,
}

/// What the moving parts work with besides themselves.
struct Work<'a> {
    v: &'a mut Vehicle,
    stage: &'a Stage,
    skin: &'a mut Skin,
}

#[derive(Clone)]
pub struct Parts {
    spec: &'static Structure,
    pub bodies: Vec<Body>,
    next: u32,
    of: Vec<Option<u32>>,
    pub state: Vec<Option<State>>,
    /// For drawing: offset, visibility (over 1 for crazed glass) and rotation of every part.
    pub t: Vec<[f32; 8]>,
    pub wheel_t: [[f32; 8]; 4],
    wheel_of: [Option<u32>; 4],
    pub off: [bool; 4],
    om: [f64; 4],
    p: V,
    r: [f64; 9],
    q: [f64; 4],
    p0: V,
    r0: [f64; 9],
    q0: [f64; 4],
    /// Smoothed velocity, for parts that keep going when the car stops.
    va: V,
    cen: Vec<V>,
    cen_v: Vec<V>,
    cen_t: Vec<i64>,
    /// 1 crazed, 2 shattered.
    pub glass: Vec<u8>,
    /// Impact points on the windscreen, with size.
    pub crack: [[f32; 4]; 3],
    pub n_crack: usize,
    seen: usize,
    wait: bool,
    pub any: bool,
    drag_t: f64,
    dn: V,
    c: [Contact; CONTACTS],
    nc: usize,
    m: [f64; 9],
    j: [f64; 6],
    near: [Post; NEAR],
    nn: usize,
    ground: crate::stage::Ground,
    cage: Vec<[f64; 4]>,
    /// Height and width of the car's outside, along its length.
    top: Vec<f32>,
    wide: Vec<f32>,
    rows: (usize, usize),
    deck: Vec<usize>,
    deck_t: i32,
    deck_a: f64,
    deck_b: f64,
    kick: u32,
    panes: Vec<usize>,
    lumps: Vec<usize>,
    without: Vec<usize>,
    exhaust: Option<usize>,
    hangers: Vec<Hanger>,
    ex_off: Vec<bool>,
    base: f64,
    flaps: bool,
}

impl Parts {
    pub fn new(v: &Vehicle, skin: &Skin, without: &[&str]) -> Parts {
        let spec = structure(&v.car.id);
        let o = skin.panels.len();
        let mut t = [0.0; 8];
        t[3] = 1.0;
        t[7] = 1.0;
        let c = &spec.cell;
        let cage = if c.planes.is_empty() {
            (0..6)
                .map(|k| {
                    let mut p = [0.0; 4];
                    p[k / 2] = if k & 1 == 0 { 1.0 } else { -1.0 };
                    p[3] = if k & 1 == 0 { c.max[k / 2] } else { -c.min[k / 2] };
                    p
                })
                .collect()
        } else {
            c.planes.clone()
        };
        let pick = |f: &dyn Fn(usize) -> bool| (0..o).filter(|i| f(*i)).collect::<Vec<_>>();
        const DECK: [&str; 8] =
            ["bonnet", "boot", "fender", "quarter", "bumper", "door", "glass_rear", "glass_windscreen"];
        let exhaust = skin.find("exhaust");
        let mut s = Parts {
            spec,
            bodies: vec![],
            next: 0,
            of: vec![None; o],
            state: vec![None; o],
            t: vec![t; o],
            wheel_t: [[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]; 4],
            wheel_of: [None; 4],
            off: [false; 4],
            om: [0.0; 4],
            p: [0.0; 3],
            r: [0.0; 9],
            q: [0.0; 4],
            p0: [0.0; 3],
            r0: [0.0; 9],
            q0: [0.0; 4],
            va: [0.0; 3],
            cen: vec![[0.0; 3]; o],
            cen_v: vec![[0.0; 3]; o],
            cen_t: vec![-9; o],
            glass: vec![0; o],
            crack: [[0.0; 4]; 3],
            n_crack: 0,
            seen: 0,
            wait: false,
            any: false,
            drag_t: 0.0,
            dn: [0.0; 3],
            c: [Contact::default(); CONTACTS],
            nc: 0,
            m: [0.0; 9],
            j: [0.0; 6],
            near: [Post::default(); NEAR],
            nn: 0,
            ground: crate::stage::Ground { h: 0.0, nx: 0.0, ny: 1.0, nz: 0.0, surf: 0, s: 0.0, d: 0.0, mix: Default::default() },
            cage,
            top: vec![0.0; ROWS * COLS],
            wide: vec![0.0; ROWS * 2],
            rows: (0, 0),
            deck: pick(&|i| {
                let p = &skin.panels[i];
                matches!(p.kind, Kind::Sheet | Kind::Glass) && DECK.iter().any(|d| p.name.starts_with(d))
            }),
            deck_t: 0,
            deck_a: 9.0,
            deck_b: -9.0,
            kick: 0,
            panes: pick(&|i| skin.panels[i].kind == Kind::Glass),
            lumps: pick(&|i| {
                let p = &skin.panels[i];
                matches!(p.kind, Kind::Solid | Kind::Soft)
                    && !p.mounts.is_empty()
                    && !corner(p.name)
                    && !p.lump
                    && !fixed(p.name)
                    && !without.contains(&p.name)
            }),
            without: without.iter().filter_map(|n| skin.find(n)).collect(),
            exhaust,
            hangers: vec![],
            ex_off: vec![],
            base: 1.0,
            flaps: false,
        };
        if let Some(t) = exhaust {
            s.hangers = hangers(skin, t);
            s.ex_off = vec![false; s.hangers.len()];
        }
        s.pose(v);
        s.keep();
        s
    }

    fn pose(&mut self, t: &Vehicle) {
        self.q = t.quat;
        self.r = matrix(self.q);
        let e = &self.r;
        self.p = [
            t.cg[0] - e[1] * t.cgy - e[2] * t.cgz,
            t.cg[1] - e[4] * t.cgy - e[5] * t.cgz,
            t.cg[2] - e[7] * t.cgy - e[8] * t.cgz,
        ];
    }
    fn keep(&mut self) {
        (self.p0, self.r0, self.q0) = (self.p, self.r, self.q);
    }

    pub(super) fn update(
        &mut self, e: &mut Vehicle, stage: &Stage, skin: &mut Skin, frame: &Frame, faults: &mut Faults, t: f64,
    ) {
        self.pose(e);
        let d = sub(self.p, self.p0);
        if dot(d, d) > 9.0 {
            self.moved(e);
        }
        let a = f64::min(1.0, t / 0.025);
        for h in 0..3 {
            self.va[h] += (e.vel[h] - self.va[h]) * a;
        }
        let before = self.bodies.len() + self.n_crack;
        if e.effects.n_lost > 0 {
            for h in 0..4 {
                if e.effects.lost[h] && !self.off[h] {
                    self.corner(e, skin, frame, h);
                }
            }
        }
        if skin.busy || (frame.awake && frame.csum > 0.0) {
            self.centres(e, skin, t);
            self.solids(e, skin, frame);
            self.panes(e, skin);
        }
        if skin.broke != self.seen || self.wait {
            self.judge(e, skin, frame);
        }
        for h in 0..4 {
            if !e.effects.lost[h] {
                self.om[h] = e.om[h];
            }
        }
        let mut let_go = false;
        if !self.bodies.is_empty() {
            self.kick = 0;
            self.deck_t -= 1;
            if self.deck_t <= 0 {
                self.deck(skin);
            }
            let mut bodies = std::mem::take(&mut self.bodies);
            for h in &mut bodies {
                if !h.hidden {
                    let_go |= self.fly(h, &mut Work { v: e, stage, skin }, t);
                }
            }
            self.bodies = bodies;
            if let_go {
                self.wait = true;
            }
            self.sounds(e, skin, t);
        }
        if let_go || before != self.bodies.len() + self.n_crack {
            self.aero(&mut e.effects, skin, faults);
        } else if self.flaps {
            self.flap(&mut e.effects);
        }
        self.keep();
    }

    /// How fast each panel moves in the car, for when it flies off.
    fn centres(&mut self, v: &Vehicle, e: &Skin, t: f64) {
        let o = v.tick as i64;
        for (i, a) in e.panels.iter().enumerate() {
            if a.loose || a.kind != Kind::Sheet || a.active <= 0 || a.name == "cell" {
                continue;
            }
            let mut c = [0.0; 3];
            for p in a.a..a.e {
                c = plus(c, at3(&e.x, p * 3));
            }
            let c = c.map(|c| c / (a.e - a.a) as f64);
            for k in 0..3 {
                let n = &mut self.cen_v[i][k];
                if self.cen_t[i] == o - 1 {
                    *n = (*n + ((c[k] - self.cen[i][k]) / t - *n) * 0.5) as f32 as f64;
                } else {
                    *n = 0.0;
                }
                self.cen[i][k] = c[k] as f32 as f64;
            }
            self.cen_t[i] = o;
        }
    }

    /// Strain on the fixings of solid parts and the exhaust.
    fn solids(&mut self, v: &mut Vehicle, t: &mut Skin, e: &Frame) {
        let i = t.gm;
        let open = |lid: &str, zone: usize| t.find(lid).is_none_or(|n| t.panels[n].loose) || e.zone_crush[zone] > 0.45;
        let (r, back) = (open("bonnet", 0), open("boot", 1));
        for n in 0..self.lumps.len() {
            let id = self.lumps[n];
            let a = &t.panels[id];
            let covered = matches!(a.name, "battery" | "airbox" | "intercooler" | "fan" | "radiator");
            // With the engine behind the seats its filter is under the other lid.
            let r = if a.name == "airbox" && a.rear { back } else { r };
            if a.loose || (covered && !r) {
                continue;
            }
            let l = a.mounts.iter().filter(|m| !t.mounts[**m].broken).count() as f64;
            if l == 0.0 {
                continue;
            }
            let u = a.name.starts_with("mirror") || a.name.starts_with("lamp");
            let p = if u { self.struck(v, t, id, e.n) } else { 0.0 };
            let mut g = a.shift.map_or(0.0, |s| hypot(&s) / 0.14);
            if a.kind == Kind::Soft {
                let m: f64 = t.strain[a.a..a.e].iter().map(|s| *s as f64).sum();
                g = a.out / 0.14 + if u { m / (a.e - a.a) as f64 * 0.9 } else { 0.0 };
            }
            let (heft, count) = (a.heft, a.mounts.len());
            let (mut c, mut h) = (0.0, None);
            for k in 0..count {
                let id = t.panels[id].mounts[k];
                let m = &mut t.mounts[id];
                if m.broken {
                    continue;
                }
                if t.panels[m.to].loose {
                    if !m.held {
                        m.broken = true;
                        self.wait = true;
                    }
                    continue;
                }
                let sum = |s: &[f32]| m.on.i.iter().zip(&m.on.w).fold(0.0, |d, (i, w)| d + s[*i] as f64 * *w as f64);
                let (d, v) = (sum(&t.strain), sum(&t.lost));
                let x = heft * count as f64 / l * i / m.strength
                    + if u { f64::max(0.0, d - 0.25) * 1.1 } else { d * 0.35 }
                    + g
                    + v
                    + p;
                if x > c {
                    c = x;
                    h = Some(id);
                }
            }
            if let Some(h) = h.filter(|_| c > 1.0) {
                let h = &mut t.mounts[h];
                h.over += 1;
                if h.over > 1 {
                    h.broken = true;
                    self.wait = true;
                }
            }
        }
        let Some(o) = self.exhaust else { return };
        let part = &t.panels[o];
        if part.loose || part.kind != Kind::Field {
            return;
        }
        let heft = i * if part.mass() != 0.0 { part.mass() } else { 16.0 } / 4.0 / 1e3;
        let (mut l, mut h) = (0, false);
        for (c, f) in self.hangers.iter().enumerate() {
            if self.ex_off[c] {
                l += 1;
                continue;
            }
            let u = nearest(t, o, f.p);
            let p = hypot(&sub(at3(&t.x, u * 3), at3(&t.x0, u * 3)));
            if if f.flange { t.panels[f.to].loose || p > 0.45 } else { p / 0.1 + heft / f.strength > 1.0 } {
                self.ex_off[c] = true;
                l += 1;
                h = true;
            }
        }
        if l > 0 && h {
            self.pipe(v, t);
        }
    }

    /// Speed of a hit on a lamp or mirror.
    fn struck(&self, v: &Vehicle, e: &Skin, id: usize, nodes: usize) -> f64 {
        let t = &e.panels[id];
        let a = (hypot(&self.va) + 0.8 * hypot(&v.angvel)) / 3.6;
        if t.kind == Kind::Soft {
            return if t.press > 0 { a } else { 0.0 };
        }
        let r = if t.half != 0.0 { t.half } else { 0.06 };
        let x = at3(&e.x, t.a * 3);
        for h in e.o[..e.no * 11].chunks_exact(11) {
            let f = sub(x, [h[0], h[1], h[2]]);
            let g = dot(f, [h[6], h[7], h[8]]);
            if f64::max(0.0, dot(f, f) - g * g).sqrt() < h[9] + r && g < h[10] && g > -0.4 {
                return a;
            }
        }
        if e.any_ground {
            if let Some(l) = (0..nodes).find(|l| e.pl_on[*l]) {
                let h = &e.pl[l * 4..l * 4 + 4];
                if h[3] as f64 - x[0] * h[0] as f64 - x[1] * h[1] as f64 - x[2] * h[2] as f64 > -r * 0.6 {
                    return a;
                }
            }
        }
        0.0
    }

    /// The exhaust hangs by its last fixing, or falls.
    fn pipe(&mut self, v: &mut Vehicle, skin: &mut Skin) {
        let i = self.exhaust.unwrap();
        let left: Vec<usize> = (0..self.hangers.len()).filter(|o| !self.ex_off[*o]).collect();
        if left.len() > 1 {
            return;
        }
        let holds = left
            .iter()
            .map(|&ex| {
                let n = &self.hangers[ex];
                let fix = Fix {
                    part: i,
                    to: n.to,
                    hinge: false,
                    strength: n.strength,
                    p: n.p,
                    own: skin.near(i, n.p, 2),
                    mount: None,
                    ex: Some(ex),
                };
                Hold { all: vec![fix.clone()], fix }
            })
            .collect();
        self.release(v, skin, &[i], holds, None);
    }

    fn panes(&mut self, v: &mut Vehicle, t: &Skin) {
        for k in 0..self.panes.len() {
            let i = self.panes[k];
            let e = &t.panels[i];
            let n = e.name == "glass_windscreen";
            if self.glass[i] > 1 {
                continue;
            }
            let r = e.stress + f64::max(0.0, t.g - if n { 220.0 } else { 500.0 }) * 5e-5;
            let o = if n { 0.011 } else { 0.02 * (0.8 + 0.6 * (i as f64 * 0.618 % 1.0)) };
            let a = pressed(t, i);
            if n {
                if r < o * (1.0 + self.n_crack as f64 * 1.6) && !(a.is_some() && self.n_crack < 1) {
                    continue;
                }
                if self.n_crack < 3 {
                    let l = worst(t, i, a);
                    let mut c = false;
                    for f in 0..self.n_crack {
                        let k = &mut self.crack[f];
                        if hypot(&[k[0] as f64 - l[0], k[1] as f64 - l[1], k[2] as f64 - l[2]]) < 0.3 {
                            c = true;
                            k[3] = f64::min(1.5, k[3] as f64 + 0.25) as f32;
                        }
                    }
                    let h = &mut self.crack[self.n_crack];
                    if !c || self.n_crack == 0 {
                        *h = [l[0] as f32, l[1] as f32, l[2] as f32, clamp(0.35 + r * 22.0, 0.4, 1.5) as f32];
                    } else {
                        h[3] = 0.0;
                    }
                    self.n_crack += 1;
                    self.glass[i] = 1;
                    self.pane(v, t, i, false);
                }
                let w = &mut self.t[i][3];
                *w = f64::max(*w as f64, 1.0 + clamp((r - o) / 0.05, 0.1, 1.0)) as f32;
            } else if r > o || a.is_some() {
                self.glass[i] = 2;
                self.t[i][3] = 0.0;
                self.pane(v, t, i, true);
            }
        }
    }
    fn pane(&mut self, v: &mut Vehicle, skin: &Skin, id: usize, shattered: bool) {
        self.any = true;
        let t = &skin.panels[id];
        let mut n = t.spec.map_or([0.8, 0.4, 0.0], |s| sub(s.bounds.max, s.bounds.min));
        n.sort_by(|o, a| a.total_cmp(o));
        let at = match self.of[id].and_then(|b| self.bodies.iter().find(|h| h.id == b)) {
            Some(b) => b.x,
            None => {
                let mut c = [0.0; 3];
                for k in t.a..t.e {
                    c = plus(c, at3(&skin.x, k * 3));
                }
                plus(self.p, mul(&self.r, c.map(|c| c / (t.e - t.a) as f64)))
            }
        };
        let kind =
            EventKind::Glass { name: t.name, shattered, area: round(n[0] * n[1] * 80.0) / 100.0 };
        v.emit(kind, clamp(n[0] * n[1] / 1.2, 0.2, 1.0), at, [0.0, 1.0, 0.0]);
    }

    /// Looks for parts whose fixings no longer hold them.
    fn judge(&mut self, v: &mut Vehicle, t: &mut Skin, frame: &Frame) {
        self.seen = t.broke;
        self.wait = false;
        let e = frame.awake && frame.csum > 0.0;
        for i in 0..t.panels.len() {
            let p = &t.panels[i];
            if p.loose
                || p.kind == Kind::Field
                || fixed(p.name)
                || corner(p.name)
                || p.lump
                || p.mounts.is_empty()
                || self.without.contains(&i)
                || !p.mounts.iter().any(|a| t.mounts[*a].broken || t.panels[t.mounts[*a].to].loose)
            {
                continue;
            }
            // Everything that hangs on this part alone comes with it.
            let mut n = vec![i];
            loop {
                let mut more = false;
                for (k, l) in t.panels.iter().enumerate() {
                    if l.loose || l.kind == Kind::Field || l.name == "cell" || n.contains(&k) || l.mounts.is_empty() {
                        continue;
                    }
                    let mut live = l.mounts.iter().map(|m| &t.mounts[*m]).filter(|m| !m.broken).peekable();
                    if live.peek().is_some() && live.all(|f| n.contains(&f.to)) {
                        n.push(k);
                        more = true;
                    }
                }
                if !more {
                    break;
                }
            }
            let mut r = vec![];
            for a in 0..t.panels.len() {
                let l = n.contains(&a);
                if t.panels[a].loose && !l {
                    continue;
                }
                for &m in &t.panels[a].mounts {
                    let h = &mut t.mounts[m];
                    if h.broken || l == n.contains(&h.to) {
                        continue;
                    }
                    if l && t.panels[h.to].loose {
                        if !h.held {
                            h.broken = true;
                        }
                        continue;
                    }
                    r.push(fix(h, m));
                }
            }
            if let Some(o) = holds(r) {
                if e && n.iter().any(|a| t.panels[*a].press > 0) {
                    self.wait = true;
                    continue;
                }
                self.release(v, t, &n, o, None);
            }
        }
    }

    /// Turns a group of parts into a body of its own, held by what is left.
    fn release(&mut self, a: &mut Vehicle, n: &mut Skin, t: &[usize], e: Vec<Hold>, thrown: Option<V>) {
        for r in t {
            n.bits(*r, e.is_empty());
        }
        const SMALL: crate::data::Bounds = crate::data::Bounds { min: [-0.05; 3], max: [0.05; 3] };
        let first = t[0];
        let c = &n.panels[first];
        let (mut f, mut u) = (0.0, [0.0; 3]);
        let mut m = vec![];
        for r in t {
            let r = &n.panels[*r];
            let i = f64::max(0.3, if r.mass() != 0.0 { r.mass() } else { 1.0 });
            let mut at = [0.0; 3];
            if r.e - r.a > 1 {
                let mut h = 0;
                for q in r.a..r.e {
                    if n.lost[q] as f64 <= 0.5 {
                        at = plus(at, at3(&n.x, q * 3));
                        h += 1;
                    }
                }
                at = at.map(|a| a / usize::max(1, h) as f64);
            } else {
                let c = r.spec.map_or(r.centre, |s| {
                    std::array::from_fn(|k| (s.bounds.min[k] + s.bounds.max[k]) / 2.0)
                });
                let (x, x0) = (at3(&n.x, r.a * 3), at3(&n.x0, r.a * 3));
                at = std::array::from_fn(|k| c[k] + x[k] - x0[k]);
            }
            m.push((i, at));
            f += i;
            u = plus(u, times(at, i));
        }
        let u = u.map(|u| u / f);
        let mut d = [0.0; 3];
        let mut b: Vec<V> = vec![];
        for (r, (c, at)) in t.iter().zip(&m) {
            let r = &n.panels[*r];
            if r.e - r.a > 1 {
                let h = c / (r.e - r.a) as f64;
                for q in r.a..r.e {
                    if n.lost[q] as f64 > 0.5 {
                        continue;
                    }
                    let k = sub(at3(&n.x, q * 3), u);
                    d[0] += h * (k[1] * k[1] + k[2] * k[2]);
                    d[1] += h * (k[0] * k[0] + k[2] * k[2]);
                    d[2] += h * (k[0] * k[0] + k[1] * k[1]);
                    b.push(k);
                }
            } else {
                let s = r.spec.map_or(SMALL, |s| s.bounds);
                let h = sub(s.max, s.min);
                let w = sub(*at, u);
                d[0] += c * ((h[1] * h[1] + h[2] * h[2]) / 12.0 + w[1] * w[1] + w[2] * w[2]);
                d[1] += c * ((h[0] * h[0] + h[2] * h[2]) / 12.0 + w[0] * w[0] + w[2] * w[2]);
                d[2] += c * ((h[0] * h[0] + h[1] * h[1]) / 12.0 + w[0] * w[0] + w[1] * w[1]);
                for z in 0..8 {
                    b.push(std::array::from_fn(|k| w[k] + if z >> k & 1 == 1 { 0.5 } else { -0.5 } * h[k]));
                }
            }
        }
        let flat = c.kind == Kind::Sheet;
        let y = outermost(b, if t.len() > 1 || flat { 20 } else { 8 });
        let mut s = self.body(f, u, d.map(|d| d + f * 6e-4), y);
        s.list = t.to_vec();
        s.name = c.name;
        s.sheet = c.spec.map_or("steel", |c| if c.sheet.is_empty() { "steel" } else { &c.sheet });
        (s.mu, s.bounce) = match s.sheet {
            "plastic" => (0.48, 0.34),
            "carbon" => (0.42, 0.3),
            "rubber" => (0.85, 0.5),
            "glass" => (0.4, 0.1),
            "cast" => (0.5, 0.12),
            "steel" => (0.5, 0.22),
            "alu" => (0.45, 0.24),
            _ => (0.5, 0.2),
        };
        s.state = if e.is_empty() { State::Off } else { State::Hanging };
        if flat || c.kind == Kind::Glass {
            let mut r = [0.0; 3];
            for h in c.a..c.e {
                r = plus(r, at3(&n.nrm, h * 3));
            }
            let o = hypot(&r);
            let o = if o != 0.0 { o } else { 1.0 };
            let area = c.spec.map_or(0.0, |c| {
                let h = sub(c.bounds.max, c.bounds.min);
                (r[0].abs() * h[1] * h[2] + r[1].abs() * h[0] * h[2] + r[2].abs() * h[0] * h[1]) / o
            });
            s.n = r.map(|r| r / o);
            s.area = area * clamp(0.25 + o / (c.e - c.a) as f64, 0.3, 1.0);
            s.len = area.sqrt();
        }
        let rel = sub(s.x, a.cg);
        if let Some(i) = thrown {
            s.v = i;
        } else {
            let own = matches!(c.kind, Kind::Solid | Kind::Soft) || c.lump;
            s.v = plus(if own { self.va } else { a.vel }, cross(a.angvel, rel));
            if self.cen_t[first] >= a.tick as i64 - 2 {
                let c = self.cen_v[first];
                let o = hypot(&c);
                s.v = plus(s.v, mul(&self.r, times(c, if o > 6.0 { 6.0 / o } else { 1.0 })));
            }
        }
        s.w = a.angvel;
        for r in &e {
            let i = drift(&n.x, &n.x0, &r.fix.own);
            let l = t.contains(&r.fix.part);
            let at = if l { plus(r.fix.p, i) } else { r.fix.p };
            s.joints.push(Joint {
                to: if l { r.fix.to } else { r.fix.part },
                all: r.all.iter().filter_map(|k| k.mount).collect(),
                ex: r.fix.ex,
                a: at,
                r: sub(at, u),
                s: r.all.iter().fold(0.0, |q, k| q + k.strength) * 1e3 * 0.7,
                j: [0.0; 3],
                k: [0.0; 6],
                e: [0.0; 3],
                w: [0.0; 3],
                av: [0.0; 3],
                rw: [0.0; 3],
                over: 0,
            });
        }
        let hinged = !e.is_empty() && e.iter().all(|r| r.all.iter().all(|i| i.hinge));
        if let Some(d) = c.spec.and_then(|c| c.hinge.as_ref()).filter(|_| hinged) {
            let r = if d.axis_sign != 0.0 { d.axis_sign } else { 1.0 };
            let i = sub(d.b, d.a);
            let c = hypot(&i) / r;
            let mut ax = i.map(|a| a / c);
            if s.joints.len() > 1 {
                let dir = sub(s.joints[1].a, s.joints[0].a);
                let l = hypot(&dir);
                let o = if dot(dir, ax) < 0.0 { -l } else { l };
                ax = dir.map(|n| n / o);
            }
            let open = if d.open[1] != 0.0 { d.open[1] } else { 80.0 };
            s.hinge = Some(Hinge { ax, lo: 0.0, hi: open * std::f64::consts::PI / 180.0, ang: 0.0 });
        }
        for r in t {
            n.panels[*r].loose = true;
            n.panels[*r].active = 0;
            self.of[*r] = Some(s.id);
            self.state[*r] = Some(s.state);
        }
        for (i, m) in n.mounts.iter_mut().enumerate() {
            if !m.broken && t.contains(&m.part) != t.contains(&m.to) && !s.joints.iter().any(|c| c.all.contains(&i)) {
                m.broken = true;
            }
        }
        for r in &s.joints {
            for i in &r.all {
                n.mounts[*i].held = true;
            }
        }
        if e.is_empty() {
            for m in n.mounts.iter_mut().filter(|m| t.contains(&m.part)) {
                if !t.contains(&m.to) {
                    m.broken = true;
                }
            }
        }
        self.deck(n);
        s.clear = !corner(s.name) || !self.is_inside(&s);
        tell(a, &s);
        self.bodies.push(s);
        self.any = true;
        self.wait = true;
        self.crowd();
    }

    fn body(&mut self, m: f64, c0: V, i: V, pts: Vec<V>) -> Body {
        let x = plus(self.p, mul(&self.r, c0));
        self.next += 1;
        Body {
            id: self.next,
            name: "",
            list: vec![],
            wheel: None,
            m,
            c0,
            i,
            ii: i.map(|i| 1.0 / i),
            x,
            q: self.q,
            v: [0.0; 3],
            w: [0.0; 3],
            x0: x,
            q0: self.q,
            out: vec![false; pts.len()],
            rad: pts.iter().map(|p| hypot(p)).fold(0.0, f64::max),
            pts: pts.iter().map(|v| v.map(|v| v as f32 as f64)).collect(),
            joints: vec![],
            hinge: None,
            state: State::Off,
            n: [0.0; 3],
            area: 0.0,
            len: 0.3,
            mu: 0.5,
            bounce: 0.2,
            sheet: "steel",
            wear: 0.0,
            still: 0.0,
            asleep: false,
            hidden: false,
            clear: true,
            on: false,
            clank_t: 0.0,
            rattle_t: 0.0,
            hit: 0.0,
            hit_solid: None,
            surf: 0,
            slip: 0.0,
            slam: 0.0,
            rattle: 0.0,
            r: 0.0,
            hw: 0.0,
        }
    }

    /// Too many parts lying about: the lightest one at rest disappears.
    fn crowd(&mut self) {
        if self.bodies.len() <= MAX_BODIES {
            return;
        }
        let mut best = (1e9, None);
        for (n, i) in self.bodies.iter().enumerate() {
            let r = i.m + if i.asleep { 0.0 } else { 100.0 };
            if i.state == State::Off && r < best.0 {
                best = (r, Some(n));
            }
        }
        if let Some(t) = best.1 {
            let i = self.bodies.remove(t);
            for n in i.list {
                self.t[n][3] = 0.0;
                self.of[n] = None;
            }
            if let Some(w) = i.wheel {
                self.wheel_of[w] = None;
            }
        }
    }

    /// A wheel comes off, and its suspension with it.
    fn corner(&mut self, e: &mut Vehicle, n: &mut Skin, i: &Frame, t: usize) {
        let o = WHEELS[t];
        let a = e.car.wheel.radius;
        let l = if e.car.wheel.width != 0.0 { e.car.wheel.width } else { 0.22 } / 2.0;
        let c = &i.wheel[t];
        self.off[t] = true;
        let p = self.spec.parts.get(&format!("wheel_{o}")).map_or([c.x, a, c.z], |f| {
            std::array::from_fn(|k| (f.bounds.min[k] + f.bounds.max[k]) / 2.0)
        });
        let g = (0..12)
            .map(|k| {
                let r = k as f64 * 0.5236;
                [if k & 1 == 1 { l } else { -l }, cos(r) * a, sin(r) * a]
            })
            .collect();
        let m = 30.0;
        let mut d = self.body(m, p, [0.62 * m * a * a, 0.36 * m * a * a, 0.36 * m * a * a], g);
        let hub = e.ty[t].r;
        d.x = plus(e.cg, hub);
        d.x0 = d.x;
        d.wheel = Some(t);
        d.name = ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"][t];
        d.sheet = "rubber";
        d.mu = 0.75;
        d.bounce = 0.55;
        d.r = a;
        d.hw = l;
        let axle = [self.r[0], self.r[3], self.r[6]];
        let side = if t & 1 == 1 { -1.0 } else { 1.0 };
        let s = clamp(1.0 - c.d[0] * side * 4.0, 0.0, 1.0) * side;
        let spin = cross(e.angvel, hub);
        for k in 0..3 {
            d.v[k] = self.va[k] * 0.5 + e.vel[k] * 0.5 + spin[k] + axle[k] * s;
            d.w[k] = e.angvel[k] + axle[k] * self.om[t];
        }
        self.wheel_of[t] = Some(d.id);
        self.bodies.push(d);
        self.any = true;
        let list: Vec<(usize, f64)> = [("arm", c.arm), ("strut", c.strut), ("rod", c.rod), ("shaft", 0.55)]
            .iter()
            .filter_map(|(k, z)| Some((n.find(&format!("{k}_{o}"))?, *z)))
            .collect();
        let mut worst = (-1.0, None);
        for (p, z) in &list {
            if *z > worst.0 {
                worst = (*z, Some(*p));
            }
        }
        for (p, _) in list {
            if n.panels[p].loose {
                continue;
            }
            let k: Vec<Fix> = n.panels[p].spec.map_or(vec![], |s| {
                s.mounts
                    .iter()
                    .filter(|z| !z.to.starts_with("brake") && !z.to.starts_with("wheel"))
                    .map(|d| Fix {
                        part: p,
                        to: n.find(&d.to).or(n.find("cell")).unwrap(),
                        hinge: d.kind == "hinge",
                        strength: d.strength,
                        p: d.p,
                        own: Near { i: vec![n.panels[p].a], w: vec![1.0] },
                        mount: None,
                        ex: None,
                    })
                    .collect()
            });
            if Some(p) == worst.1 || k.is_empty() {
                self.release(e, n, &[p], vec![], None);
            } else {
                let one = Hold { fix: k[0].clone(), all: vec![k[0].clone()] };
                self.release(e, n, &[p], holds(k).unwrap_or(vec![one]), None);
            }
        }
    }

    /// The engine or gearbox left the car.
    pub(super) fn shed(&mut self, v: &mut Vehicle, skin: &mut Skin, t: &Shed) {
        let e: Vec<usize> = [("engine", t.lumps[0]), ("gearbox", t.lumps[1])]
            .iter()
            .filter(|l| l.1)
            .filter_map(|l| skin.find(l.0))
            .filter(|p| !skin.panels[*p].loose)
            .collect();
        for m in &mut skin.mounts {
            if e.contains(&m.part) && !e.contains(&m.to) {
                m.broken = true;
            }
        }
        for i in e {
            if skin.panels[i].loose {
                continue;
            }
            let mut n = vec![i];
            for (k, r) in skin.panels.iter().enumerate() {
                let mounts = || r.mounts.iter().map(|m| &skin.mounts[*m]);
                if !r.loose
                    && k != i
                    && matches!(r.kind, Kind::Solid | Kind::Soft)
                    && !r.mounts.is_empty()
                    && !corner(r.name)
                    && mounts().all(|o| o.broken || o.to == i)
                    && mounts().any(|o| !o.broken)
                {
                    n.push(k);
                }
            }
            self.release(v, skin, &n, vec![], Some(t.v));
        }
        self.wait = true;
    }

    /// One step of a loose part. Returns whether it just came off for good.
    fn fly(&mut self, t: &mut Body, at: &mut Work, e: f64) -> bool {
        let f = t.state == State::Hanging;
        let wheel = t.wheel.is_some();
        let i = &*at.v;
        let u = sub(i.cg, t.x);
        let m = dot(u, u);
        if !f && m > FAR * FAR {
            t.hidden = true;
            return false;
        }
        if t.asleep {
            let moving = i.speed > 0.15 || i.angvel[0].abs() + i.angvel[1].abs() + i.angvel[2].abs() > 0.1;
            let reach = 3.0 + t.rad;
            if if f { !moving } else { !(moving && m < reach * reach) } {
                t.x0 = t.x;
                t.q0 = t.q;
                return false;
            }
            t.asleep = false;
            t.still = 0.0;
        }
        t.x0 = t.x;
        t.q0 = t.q;
        t.slam = 0.0;
        t.hit = 0.0;
        t.hit_solid = None;
        t.slip = 0.0;
        t.on = false;
        t.rattle = 0.0;
        let d = dot(t.v, t.v).sqrt();
        let v = if f || wheel { 4 } else { 2 };
        let x = e / v as f64;
        self.ground = at.stage.ground(t.x[0], t.x[2]);
        let y = (t.x[1] - self.ground.h) * self.ground.ny < t.rad + 0.08 + d * e * 1.2;
        let reach = 4.0 + t.rad;
        let w = t.hinge.is_none() && m < reach * reach;
        self.nn = 0;
        if d > 0.5 {
            let (near, nn) = (&mut self.near, &mut self.nn);
            at.stage.solids_near(t.x[0], t.x[2], t.rad + d * e + 0.6, |id, a| {
                if a.mass <= 0.0 && !a.down.get() && *nn < NEAR {
                    near[*nn] = Post { id, x: a.x, y: a.y, z: a.z, r: a.r, h: if a.h != 0.0 { a.h } else { 2.0 } };
                    *nn += 1;
                }
            });
        }
        for k in &mut t.joints {
            k.w = plus(self.p0, mul(&self.r0, k.a));
            let to = plus(self.p, mul(&self.r, k.a));
            k.av = sub(to, k.w).map(|d| d / e);
            k.j = [0.0; 3];
        }
        for k in 1..=v {
            t.v[1] -= G * x;
            if t.area > 0.0 {
                self.air(t, x);
            }
            if wheel {
                gyro(t, x);
            }
            self.m = matrix(t.q);
            self.inertia(t);
            self.contacts(t, at.v, y, w);
            self.solve(t, at.v, x, k as f64, v as f64);
            self.advance(t, x);
        }
        let mut let_go = false;
        if f {
            let_go = self.strain(t, at, e);
        }
        let s = if wheel { 150.0 } else { 40.0 };
        let m = dot(t.w, t.w).sqrt();
        let speed = dot(t.v, t.v).sqrt();
        if m > s {
            t.w = times(t.w, s / m);
        }
        if speed > 80.0 {
            t.v = times(t.v, 80.0 / speed);
        }
        if !(speed < 1e6 && m < 1e6) {
            t.hidden = true;
            return let_go;
        }
        if t.on && !f {
            t.w = times(t.w, exp(-e * if wheel { 0.12 } else { 0.8 }));
        }
        let calm = if f { at.v.speed < 0.1 && speed < 0.12 && m < 0.25 } else { t.on && speed < 0.09 && m < 0.22 };
        if calm {
            t.still += e;
            if t.still > 0.35 {
                t.asleep = true;
                t.v = [0.0; 3];
                t.w = [0.0; 3];
            }
        } else {
            t.still = 0.0;
        }
        let_go
    }

    fn inertia(&mut self, t: &Body) {
        let e = &self.m;
        let [n, r, o] = t.ii;
        self.j = [
            e[0] * e[0] * n + e[1] * e[1] * r + e[2] * e[2] * o,
            e[3] * e[3] * n + e[4] * e[4] * r + e[5] * e[5] * o,
            e[6] * e[6] * n + e[7] * e[7] * r + e[8] * e[8] * o,
            e[0] * e[3] * n + e[1] * e[4] * r + e[2] * e[5] * o,
            e[0] * e[6] * n + e[1] * e[7] * r + e[2] * e[8] * o,
            e[3] * e[6] * n + e[4] * e[7] * r + e[5] * e[8] * o,
        ];
    }
    fn turn(&self, u: V) -> V {
        let l = &self.j;
        [
            l[0] * u[0] + l[3] * u[1] + l[4] * u[2],
            l[3] * u[0] + l[1] * u[1] + l[5] * u[2],
            l[4] * u[0] + l[5] * u[1] + l[2] * u[2],
        ]
    }
    fn push(&self, t: &mut Body, at: V, p: V) {
        let f = 1.0 / t.m;
        let w = self.turn(cross(at, p));
        for k in 0..3 {
            t.v[k] += p[k] * f;
            t.w[k] += w[k];
        }
    }
    fn mass(&self, t: &Body, at: V, n: V) -> f64 {
        let h = cross(at, n);
        1.0 / t.m + dot(h, self.turn(h))
    }

    fn air(&mut self, t: &mut Body, e: f64) {
        self.m = matrix(t.q);
        let a = mul(&self.m, t.n);
        let c = dot(t.v, t.v).sqrt();
        if c < 2.0 {
            return;
        }
        let f = dot(t.v, a);
        let mut u = -0.5 * AIR * 1.6 * t.area * c * f;
        if let Some(h) = t.hinge.as_ref().filter(|h| h.ang < 0.12) {
            let m = 1.0 - h.ang / 0.12;
            u = u * (1.0 - m) + if t.name == "bonnet" { 0.5 * AIR * 0.3 * t.area * c * c } else { 0.0 } * m;
        }
        let p = sub(t.v, times(a, f));
        let d = dot(p, p).sqrt() + 0.001;
        let x = times(p, 0.17 * t.len / d);
        self.inertia(t);
        self.push(t, x, times(a, u * e));
        let s = 0.3 + 0.035 * AIR * t.area * t.len * t.len * c * 3.0 / (t.i[0] + t.i[1] + t.i[2]);
        t.w = times(t.w, exp(-e * s));
    }

    #[allow(clippy::too_many_arguments)]
    fn touch(&mut self, t: &mut Body, at: V, n: V, depth: f64, v: V, bounce: f64, mu: f64, with: With) {
        if self.nc >= CONTACTS {
            return;
        }
        let own = plus(t.v, cross(t.w, at));
        let b = dot(sub(own, v), n);
        self.c[self.nc] = Contact {
            r: at,
            n,
            depth,
            v,
            bounce: if b < -0.8 { -b * bounce } else { 0.0 },
            inv: 1.0 / self.mass(t, at, n),
            jn: 0.0,
            jt: [0.0; 3],
            mu,
        };
        self.nc += 1;
        if with == With::Car {
            t.rattle = f64::max(t.rattle, -b);
            return;
        }
        if -b > t.hit {
            t.hit = -b;
            t.hit_solid = if let With::Solid(k) = with { Some(self.near[k].id) } else { None };
        }
        if with == With::Ground {
            t.on = true;
            t.slip = f64::max(t.slip, (own[0] * own[0] + own[2] * own[2]).sqrt());
        }
    }

    fn contacts(&mut self, t: &mut Body, m: &Vehicle, e: bool, car: bool) {
        self.nc = 0;
        let n = self.m;
        let a = self.ground;
        let up = [a.nx, a.ny, a.nz];
        t.surf = a.surf;
        let s = t.x[1] - a.h;
        if e && t.wheel.is_some() {
            let x = [n[0], n[3], n[6]];
            let w = dot(x, up);
            let h = s * a.ny;
            let q = times(sub(up, times(x, w)), -1.0);
            let k = dot(q, q).sqrt();
            if k > 0.12 {
                let q = times(q, t.r / k);
                for z in [-1.0, 1.0] {
                    let d = plus(times(x, t.hw * z), q);
                    let c = -(h + dot(d, up));
                    if c > -0.002 {
                        self.touch(t, d, up, c, [0.0; 3], t.bounce, t.mu, With::Ground);
                    }
                }
            } else {
                let z = if w > 0.0 { -t.hw } else { t.hw };
                for d in 0..3 {
                    let r = d as f64 * 2.094;
                    let c = mul(&n, [z, cos(r) * t.r, sin(r) * t.r]);
                    let o = -(h + dot(c, up));
                    if o > -0.002 {
                        self.touch(t, c, up, o, [0.0; 3], 0.2, 0.6, With::Ground);
                    }
                }
            }
        }
        if !e && self.nn == 0 && !car {
            return;
        }
        let d = e && t.wheel.is_none();
        let v = s * a.ny;
        for x in 0..t.pts.len() {
            let s = mul(&n, t.pts[x]);
            if d {
                let k = -(v + dot(s, up));
                if k > -0.002 {
                    self.touch(t, s, up, k, [0.0; 3], t.bounce, t.mu * GRIP[a.surf as usize], With::Ground);
                    continue;
                }
            }
            for k in 0..self.nn {
                let e = self.near[k];
                let (kx, kz, r) = (t.x[0] + s[0] - e.x, t.x[2] + s[2] - e.z, t.x[1] + s[1] - e.y);
                let d = kx * kx + kz * kz;
                if d > e.r * e.r || r > e.h || r < -0.3 {
                    continue;
                }
                let c = d.sqrt() + 1e-5;
                let (n, depth) =
                    if e.h - r < e.r - c { ([0.0, 1.0, 0.0], e.h - r) } else { ([kx / c, 0.0, kz / c], e.r - c) };
                self.touch(t, s, n, depth, [0.0; 3], t.bounce, t.mu, With::Solid(k));
            }
            if !car {
                continue;
            }
            // Against the car itself: outside the cabin, then outside the bodywork.
            let z = mul_t(&self.r, sub(plus(t.x, s), self.p));
            let (mut i, mut c) = (9.0, [0.0; 3]);
            for f in &self.cage {
                let w = f[3] - (f[0] * z[0] + f[1] * z[1] + f[2] * z[2]);
                if w < i {
                    i = w;
                    c = [f[0], f[1], f[2]];
                    if w <= 0.0 {
                        break;
                    }
                }
            }
            if i <= 0.0 {
                i = self.under(z);
                if i <= 0.0 {
                    t.out[x] = true;
                    continue;
                }
                if !t.clear || !t.out[x] {
                    continue;
                }
                c = self.dn;
            }
            let o = sub(plus(t.x, s), m.cg);
            let own = plus(m.vel, cross(m.angvel, o));
            self.touch(t, s, mul(&self.r, c), f64::min(i, 0.05), own, 0.15, 0.35, With::Car);
        }
    }

    /// Maps the outside of the car: heights over its length and width.
    fn deck(&mut self, i: &Skin) {
        self.deck_t = 24;
        let (t, e) = (&mut self.top, &mut self.wide);
        let (mut r, mut o) = (ROWS, -1i64);
        let (mut a, mut l) = (9.0, -9.0);
        t.fill(-1.0);
        e.fill(0.0);
        for h in &self.deck {
            let h = &i.panels[*h];
            if h.loose {
                continue;
            }
            for c in h.a..h.e {
                let [u, p, g] = at3(&i.x, c * 3);
                let m = ((g + 2.4) * 10.0).floor();
                if p < 0.3 || i.lost[c] as f64 > 0.5 || !(m >= 0.0 && m < ROWS as f64) {
                    continue;
                }
                let m = m as usize;
                if u > e[m * 2] as f64 {
                    e[m * 2] = u as f32;
                } else if -u > e[m * 2 + 1] as f64 {
                    e[m * 2 + 1] = -u as f32;
                }
                let d = m * COLS + clamp(((u + COL_0) / COL_W).floor(), 0.0, COLS as f64 - 1.0) as usize;
                if p > t[d] as f64 {
                    t[d] = p as f32;
                }
                r = r.min(m);
                o = o.max(m as i64);
                a = f64::min(a, g);
                l = f64::max(l, g);
            }
        }
        self.deck_a = a;
        self.deck_b = l;
        if o < 0 {
            // Nothing left: `under` finds the car empty through `deck_a`.
            self.rows = (0, 0);
            return;
        }
        let o = o as usize;
        self.rows = (r, o);
        for h in 0..COLS {
            let mut c: Option<usize> = None;
            for f in r..=o {
                let u = t[f * COLS + h];
                if u < 0.0 {
                    continue;
                }
                if let Some(c) = c.filter(|c| f - c > 1 && f - c < 4) {
                    let p = t[c * COLS + h] as f64;
                    for g in c + 1..f {
                        t[g * COLS + h] = (p + (u as f64 - p) * (g - c) as f64 / (f - c) as f64) as f32;
                    }
                }
                c = Some(f);
            }
        }
        for h in r..=o {
            let c = h * COLS;
            let Some(f) = (0..COLS).find(|f| t[c + f] >= 0.0) else {
                t.copy_within(c - COLS..c, c);
                e.copy_within(h * 2 - 2..h * 2, h * 2);
                continue;
            };
            let u = (0..COLS).rfind(|f| t[c + f] >= 0.0).unwrap();
            for p in 0..COLS {
                if p < f {
                    t[c + p] = t[c + f];
                } else if p > u {
                    t[c + p] = t[c + u];
                } else if t[c + p] < 0.0 {
                    t[c + p] = 0.72;
                }
            }
        }
    }

    /// Depth of a point under the bodywork; leaves the way out in `dn`.
    fn under(&mut self, [t, e, i]: V) -> f64 {
        let h = i - self.deck_a - 0.03;
        let c = self.deck_b - 0.03 - i;
        let f = e - FLOOR;
        if f <= 0.0 || h <= 0.0 || c <= 0.0 {
            return 0.0;
        }
        let (n, r) = (&self.top, &self.wide);
        let (a, l) = self.rows;
        let u = clamp((i + 2.4) * 10.0 - 0.5, a as f64, l as f64);
        let p = u as usize;
        let g = if p < l { p + 1 } else { p };
        let m = u - p as f64;
        let d = if t > 0.0 { 0 } else { 1 };
        let x = r[p * 2 + d] as f64 * (1.0 - m) + r[g * 2 + d] as f64 * m - 0.03 - t.abs();
        if x <= 0.0 {
            return 0.0;
        }
        let b = clamp((t + COL_0) / COL_W - 0.5, 0.0, COLS as f64 - 1.0);
        let y = b as usize;
        let w = if y < COLS - 1 { y + 1 } else { y };
        let s = b - y as f64;
        let at = |p: usize, y: usize| n[p * COLS + y] as f64;
        let (mm, q, tt, ee) = (at(p, y), at(p, w), at(g, y), at(g, w));
        let k = mm + (q - mm) * s;
        let z = tt + (ee - tt) * s;
        let dd = (z - k) * 10.0;
        let rr = ((q - mm) * (1.0 - m) + (ee - tt) * m) / COL_W;
        let ii = 1.0 / (1.0 + rr * rr + dd * dd).sqrt();
        let mut deep = (k + (z - k) * m - 0.03 - e) * ii;
        if deep <= 0.0 {
            return 0.0;
        }
        self.dn = [-rr * ii, ii, -dd * ii];
        for (other, n) in [
            (x, [if t > 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0]),
            (h, [0.0, 0.0, -1.0]),
            (c, [0.0, 0.0, 1.0]),
            (f, [0.0, -1.0, 0.0]),
        ] {
            if other < deep {
                deep = other;
                self.dn = n;
            }
        }
        deep
    }
    fn is_inside(&mut self, t: &Body) -> bool {
        let n = matrix(t.q);
        t.pts.iter().any(|p| {
            let [c, f, u] = mul_t(&self.r, plus(sub(t.x, self.p), mul(&n, *p)));
            (f > FLOOR && f < 1.36 && c < 0.62 && c > -0.62 && u > -1.05 && u < 0.55) || self.under([c, f, u]) > 0.0
        })
    }

    fn solve(&mut self, t: &mut Body, car: &Vehicle, e: f64, i: f64, n: f64) {
        let mut joints = std::mem::take(&mut t.joints);
        let c = self.nc;
        let share = i / n;
        for x in &mut joints {
            x.rw = mul(&self.m, x.r);
            let [y, w, s] = x.rw;
            let m = &self.j;
            let inv = 1.0 / t.m;
            for k in 0..3 {
                x.e[k] = clamp(
                    (x.w[k] + x.av[k] * (e * n) * share - (t.x[k] + x.rw[k]) - x.av[k] * e) * 0.3 / e,
                    -12.0,
                    12.0,
                );
            }
            let z = inv + s * (m[1] * s - m[5] * w) - w * (m[5] * s - m[2] * w);
            let d = inv + s * (m[0] * s - m[4] * y) - y * (m[4] * s - m[2] * y);
            let r = inv + w * (m[0] * w - m[3] * y) - y * (m[3] * w - m[1] * y);
            let i = -s * (m[3] * s - m[5] * y) + w * (m[4] * s - m[2] * y);
            let c = s * (m[3] * w - m[1] * y) - w * (m[4] * w - m[5] * y);
            let a = -s * (m[0] * w - m[3] * y) + y * (m[4] * w - m[5] * y);
            let l = d * r - a * a;
            let o = c * a - i * r;
            let nn = i * a - c * d;
            let h = 1.0 / (z * l + i * o + c * nn);
            x.k = [l * h, (z * r - c * c) * h, (z * d - i * i) * h, o * h, nn * h, (i * c - z * a) * h];
        }
        let mut axis = [0.0; 3];
        if let Some(f) = &mut t.hinge {
            axis = mul(&self.r, f.ax);
            let e = self.q;
            let mut y = quat_mul([-e[0], -e[1], -e[2], e[3]], t.q);
            if y[3] < 0.0 {
                y = y.map(|y| -y);
            }
            f.ang = 2.0 * atan2(y[0] * f.ax[0] + y[1] * f.ax[1] + y[2] * f.ax[2], y[3]);
            if f.ang < -std::f64::consts::PI {
                f.ang += 2.0 * std::f64::consts::PI;
            } else if f.ang > std::f64::consts::PI {
                f.ang -= 2.0 * std::f64::consts::PI;
            }
        }
        for x in 0..ITERS {
            if let Some(f) = &t.hinge {
                let y = dot(sub(t.w, car.angvel), axis);
                let mut m = 0.0;
                if x == 0 {
                    m = -y * f64::min(1.0, 1.6 * e);
                }
                if f.ang <= f.lo + 0.004 && y < 0.0 {
                    m = -y * if y < -1.2 && x == 0 { 1.25 } else { 1.0 };
                    if x == 0 {
                        t.rattle = f64::max(t.rattle, -y * t.len * 0.8);
                    }
                } else if f.ang >= f.hi && y > 0.0 {
                    m = -y * if x == 0 { 1.3 } else { 1.0 };
                    if x == 0 {
                        t.slam = f64::max(t.slam, y * t.len);
                    }
                }
                if m != 0.0 {
                    let d = times(axis, m);
                    t.w = plus(t.w, d);
                    t.v = sub(t.v, cross(d, joints[0].rw));
                }
            }
            for b in &mut joints {
                let own = plus(t.v, cross(t.w, b.rw));
                let [y, w, s] = sub(plus(b.av, b.e), own);
                let m = &b.k;
                let p = [
                    m[0] * y + m[3] * w + m[4] * s,
                    m[3] * y + m[1] * w + m[5] * s,
                    m[4] * y + m[5] * w + m[2] * s,
                ];
                self.push(t, b.rw, p);
                b.j = plus(b.j, p);
            }
            for b in 0..c {
                let r = self.c[b];
                let gap = |t: &Body| sub(plus(t.v, cross(t.w, r.r)), r.v);
                let rel = dot(gap(t), r.n);
                let jn = f64::max(0.0, r.jn + (r.bounce - rel) * r.inv);
                let a = jn - r.jn;
                if a != 0.0 {
                    self.push(t, r.r, times(r.n, a));
                }
                let mut k = gap(t);
                k = sub(k, times(r.n, dot(k, r.n)));
                self.c[b].jn = jn;
                let o = dot(k, k).sqrt();
                if o < 1e-5 {
                    continue;
                }
                let inv = 1.0 / self.mass(t, r.r, k.map(|k| k / o));
                let mut h = sub(r.jt, times(k, inv));
                let w = dot(h, h).sqrt();
                let most = r.mu * jn;
                if w > most {
                    h = times(h, most / w);
                }
                self.push(t, r.r, sub(h, r.jt));
                self.c[b].jt = h;
            }
        }
        t.joints = joints;
        let (mut d, mut v) = (None, 0.003);
        for x in &self.c[..c] {
            if x.depth > v {
                v = x.depth;
                d = Some(x.n);
            }
        }
        if let Some(n) = d {
            t.x = plus(t.x, times(n, f64::min((v - 0.003) * 0.4, 0.04)));
        }
    }

    fn advance(&mut self, t: &mut Body, e: f64) {
        let r = t.w;
        let a = dot(r, r).sqrt();
        t.x = plus(t.x, times(t.v, e));
        if a > 1e-6 {
            let l = a * e / 2.0;
            let [c, f, u] = times(r, sin(l) / a);
            let p = cos(l);
            let [g, m, d, v] = t.q;
            t.q = [
                p * g + c * v + f * d - u * m,
                p * m + f * v + u * g - c * d,
                p * d + u * v + c * m - f * g,
                p * v - c * g - f * m - u * d,
            ];
            let q = t.q;
            let x = 1.0 / (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            t.q = q.map(|q| q * x);
        }
        if !t.clear && !self.is_inside(t) {
            t.clear = true;
        }
    }

    /// Wears out what a hanging part still hangs on.
    fn strain(&mut self, t: &mut Body, at: &mut Work, e: f64) -> bool {
        let (mut i, mut n) = (None, 0.0);
        for (a, o) in t.joints.iter_mut().enumerate() {
            let l = hypot(&o.j) / e / o.s;
            o.over = if l > 1.0 { o.over + 1 } else { 0 };
            let c = if at.skin.panels[o.to].loose && !t.list.contains(&o.to) {
                9.0
            } else if l > 2.5 || o.over > 2 {
                l
            } else {
                0.0
            };
            t.wear += l * l * e * 0.8;
            if c > n {
                n = c;
                i = Some(a);
            }
        }
        if t.slam > 3.0 {
            t.wear += t.slam / 13.0 * (t.slam / 13.0);
        }
        if t.on {
            t.wear += t.slip * e
                / if Some(t.list[0]) == self.exhaust {
                    2500.0
                } else if t.hinge.is_some() {
                    1500.0
                } else {
                    600.0
                };
        }
        if self.nc > 0 && t.hit > 6.0 {
            t.wear += t.hit / 25.0 * (t.hit / 25.0);
        }
        if i.is_none() && t.wear > 1.0 {
            let mut k = 0;
            for (a, o) in t.joints.iter().enumerate() {
                if o.s < t.joints[k].s {
                    k = a;
                }
            }
            i = Some(k);
        }
        let Some(i) = i else { return false };
        let r = t.joints.remove(i);
        for o in r.all {
            at.skin.mounts[o].broken = true;
        }
        if let Some(x) = r.ex {
            self.ex_off[x] = true;
        }
        t.wear *= 0.4;
        if t.joints.len() < 2 {
            t.hinge = None;
        }
        if !t.joints.is_empty() {
            return false;
        }
        t.state = State::Off;
        for o in &t.list {
            self.state[*o] = Some(State::Off);
            at.skin.bits(*o, true);
        }
        tell(at.v, t);
        true
    }

    fn sounds(&mut self, e: &mut Vehicle, skin: &mut Skin, t: f64) {
        const UP: V = [0.0, 1.0, 0.0];
        self.drag_t -= t;
        let mut i: Option<usize> = None;
        for k in 0..self.bodies.len() {
            let n = &mut self.bodies[k];
            if n.asleep || n.hidden {
                continue;
            }
            n.clank_t -= t;
            n.rattle_t -= t;
            let wheel = n.wheel.is_some();
            if n.hit > if wheel { 1.2 } else { 0.9 } && n.clank_t <= 0.0 && self.kick < 4 {
                self.kick += 1;
                n.clank_t = 0.1;
                let kind = EventKind::Clank {
                    name: n.name,
                    v: n.hit,
                    mass: n.m,
                    size: n.rad * 2.0,
                    sheet: n.sheet,
                    surf: if n.hit_solid.is_some() { None } else { Some(n.surf) },
                    solid: n.hit_solid,
                };
                let at = [n.x[0], n.x[1] - f64::min(0.2, n.rad), n.x[2]];
                e.emit(kind, clamp(n.hit / 14.0 + n.m / 300.0, 0.05, 1.0), at, UP);
            }
            let r = f64::max(n.rattle, n.slam);
            if n.state == State::Hanging && r > 0.5 && n.rattle_t <= 0.0 && self.kick < 6 {
                self.kick += 1;
                n.rattle_t = 0.11;
                let kind = EventKind::Rattle { name: n.name, v: r, mass: n.m, sheet: n.sheet };
                e.emit(kind, clamp(r / 9.0, 0.05, 1.0), n.x, UP);
            }
            if n.on && n.slip > 0.4 && !wheel && n.state == State::Off {
                for r in &n.list {
                    skin.smear(*r, n.slip * t, n.surf);
                }
            }
            if n.on && n.slip > 1.2 && !wheel {
                let force = n.m * n.slip;
                if i.is_none_or(|i| force > self.bodies[i].m * self.bodies[i].slip) {
                    i = Some(k);
                }
            }
        }
        if let Some(i) = i.filter(|_| self.drag_t <= 0.0) {
            self.drag_t = 0.06;
            let i = &self.bodies[i];
            let kind = EventKind::Drag {
                name: i.name,
                v: i.slip,
                sheet: i.sheet,
                surf: i.surf,
                hanging: i.state == State::Hanging,
                mass: i.m,
                size: i.rad * 2.0,
            };
            let at = [i.x[0], i.x[1] - f64::min(0.3, i.rad * 0.5), i.x[2]];
            e.emit(kind, clamp(i.slip / 25.0, 0.05, 1.0), at, UP);
        }
    }

    /// What missing and open panels do to the air around the car.
    fn aero(&mut self, e: &mut Effects, skin: &Skin, faults: &mut Faults) {
        let n = |m: &str| skin.find(m).is_some_and(|m| self.state[m].is_some());
        let h = n("wing_R");
        let c = n("boot");
        faults.open = [
            "bonnet", "door_L", "door_R", "door_RL", "door_RR", "boot", "bumper_F", "bumper_R", "fender_FL", "fender_FR",
        ]
        .iter()
        .filter(|m| n(m))
        .count() as f64;
        faults.wing = if h { 1.0 } else { 0.0 };
        let (mut u, mut p, mut g) = (1.0, 1.0, 1.0);
        if n("bonnet") {
            u *= 1.07;
            p *= 0.9;
        }
        if n("bumper_F") {
            u *= 1.08;
            p *= 0.75;
        }
        if n("splitter") {
            p *= 0.6;
        }
        if h {
            g *= 0.12;
            u *= 0.95;
        }
        if c && !h {
            g *= 0.5;
        }
        if n("bumper_R") {
            u *= 1.03;
        }
        for m in ["door_L", "door_R", "door_RL", "door_RR", "fender_FL", "fender_FR"] {
            if n(m) {
                u *= 1.03;
            }
        }
        self.base = u;
        e.cd_a = u;
        e.cl_f = p;
        e.cl_r = g;
        if u != 1.0 || p != 1.0 || g != 1.0 {
            e.on = true;
        }
        self.flaps = self.bodies.iter().any(|m| m.state == State::Hanging && m.hinge.is_some());
        if self.flaps {
            self.flap(e);
        }
        self.any = !self.bodies.is_empty()
            || self.n_crack > 0
            || self.off.contains(&true)
            || self.state.iter().any(|m| m.is_some())
            || self.glass.iter().any(|m| *m > 0);
    }
    fn flap(&self, k: &mut Effects) {
        let mut e = self.base;
        for n in &self.bodies {
            if let (State::Hanging, Some(h)) = (n.state, &n.hinge) {
                let r = sin(clamp(h.ang, 0.0, 1.57));
                e += r * r * n.area * if n.name == "bonnet" { 1.1 } else { 0.6 };
            }
        }
        k.cd_a = e;
    }
    /// Whether the bonnet stands open in front of the windscreen.
    pub fn blind(&self) -> bool {
        self.bodies.iter().any(|n| {
            n.name == "bonnet" && n.state == State::Hanging && n.hinge.as_ref().is_some_and(|h| h.ang > 0.8)
        })
    }

    /// Places the parts for a picture `t` of the way through the last step, with the car drawn
    /// at `e`, `i`.
    pub fn place(&mut self, t: f64, e: V, i: [f64; 4]) {
        if self.bodies.is_empty() && !self.any {
            return;
        }
        let l = [-i[0], -i[1], -i[2], i[3]];
        let h = matrix(l);
        for c in 0..4 {
            if self.off[c] && self.wheel_of[c].is_none() {
                self.wheel_t[c][3] = 0.0;
            }
        }
        for c in &self.bodies {
            let a = quat_mul(l, mix(c.q0, c.q, t));
            let f = c.c0;
            let u: V = std::array::from_fn(|k| c.x0[k] + (c.x[k] - c.x0[k]) * t - e[k]);
            let [m, d, v, x] = a;
            let b = 2.0 * (d * f[2] - v * f[1]);
            let y = 2.0 * (v * f[0] - m * f[2]);
            let w = 2.0 * (m * f[1] - d * f[0]);
            let turned = [
                f[0] + x * b + d * w - v * y,
                f[1] + x * y + v * b - m * w,
                f[2] + x * w + m * y - d * b,
            ];
            let s = sub(mul(&h, u), turned);
            let set = |to: &mut [f32; 8]| {
                for k in 0..3 {
                    to[k] = s[k] as f32;
                }
                for k in 0..4 {
                    to[4 + k] = a[k] as f32;
                }
            };
            if let Some(w) = c.wheel {
                set(&mut self.wheel_t[w]);
                self.wheel_t[w][3] = if c.hidden { 0.0 } else { 1.0 };
            } else {
                for k in &c.list {
                    set(&mut self.t[*k]);
                    if c.hidden {
                        self.t[*k][3] = 0.0;
                    }
                }
            }
        }
    }

    /// The car was put somewhere else; what hangs on it comes along.
    pub(super) fn moved(&mut self, t: &Vehicle) {
        self.pose(t);
        let a = self.q0;
        let l = [-a[0], -a[1], -a[2], a[3]];
        for c in &mut self.bodies {
            if c.state != State::Hanging {
                continue;
            }
            let g = mul_t(&self.r0, sub(c.x, self.p0));
            c.x = plus(self.p, mul(&self.r, g));
            c.x0 = c.x;
            c.v = t.vel;
            c.w = t.angvel;
            c.q = quat_mul(self.q, quat_mul(l, c.q));
            c.q0 = c.q;
            c.asleep = false;
        }
        self.va = t.vel;
        self.keep();
    }

    /// A part is in its place again.
    fn back(&mut self, skin: &Skin, t: usize) {
        if let Some(e) = self.of[t].take() {
            if let Some(b) = self.bodies.iter().position(|b| b.id == e) {
                self.bodies[b].list.retain(|r| *r != t);
                if self.bodies[b].list.is_empty() {
                    self.bodies.remove(b);
                }
            }
        }
        self.state[t] = None;
        self.t[t] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        if skin.panels[t].kind == Kind::Glass {
            self.glass[t] = 0;
            if skin.panels[t].name == "glass_windscreen" {
                self.n_crack = 0;
                self.crack = [[0.0; 4]; 3];
            }
        }
        if Some(t) == self.exhaust {
            self.ex_off.fill(false);
        }
    }
    /// Puts back the parts that some jobs have made whole.
    fn mend(&mut self, e: &mut Effects, skin: &mut Skin, faults: &mut Faults, jobs: &[String]) {
        let done = |j: &str| jobs.iter().any(|k| k == j);
        for n in 0..skin.panels.len() {
            let name = skin.panels[n].name;
            if done(name)
                || corner(name) && done(&format!("corner_{}", name.split_once('_').unwrap().1))
                || name.starts_with("lamp") && done("lights")
                || matches!(name, "driveshaft" | "diff_R") && done("driveline")
                || name == "fan" && done("radiator")
            {
                skin.reset(n);
            }
        }
        for n in 0..skin.panels.len() {
            let p = &skin.panels[n];
            if !p.loose && (self.state[n].is_some() || self.glass[n] > 0 && p.stress <= 0.0) {
                self.back(skin, n);
            }
        }
        for n in 0..4 {
            if !e.lost[n] {
                if let Some(id) = self.wheel_of[n].take() {
                    self.bodies.retain(|b| b.id != id);
                }
                self.off[n] = false;
                self.wheel_t[n] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
            }
        }
        self.seen = skin.broke;
        self.wait = false;
        self.aero(e, skin, faults);
    }
    pub(super) fn save(&self, skin: &Skin) -> IndexMap<String, Mark> {
        let mut t = IndexMap::new();
        for (i, p) in skin.panels.iter().enumerate() {
            let s = match (self.state[i], self.glass[i]) {
                (Some(State::Hanging), _) => 1,
                (Some(State::Off), _) | (_, 2) => 2,
                (_, 0) => continue,
                _ => 3,
            };
            t.insert(p.name.to_string(), Mark::Is(s));
        }
        if self.n_crack > 0 {
            let c = self.crack.iter().flatten().map(|e| mil(*e as f64)).collect();
            t.insert("crack".into(), Mark::Crack(c));
        }
        t
    }
    pub(super) fn load(
        &mut self, v: &mut Vehicle, skin: &mut Skin, faults: &mut Faults, t: &IndexMap<String, Mark>,
    ) {
        self.pose(v);
        self.keep();
        self.off = v.effects.lost;
        if let Some(Mark::Crack(c)) = t.get("crack").filter(|c| matches!(c, Mark::Crack(c) if c.len() == 12)) {
            for (k, c) in c.iter().enumerate() {
                self.crack[k / 4][k % 4] = *c as f32;
            }
            self.n_crack = 1 + (self.crack[1][3] > 0.0) as usize + (self.crack[2][3] > 0.0) as usize;
        }
        let is = |n: &str| match t.get(n) {
            Some(Mark::Is(s)) => *s,
            _ => 0,
        };
        let list: Vec<(usize, u8)> = t.keys().filter_map(|n| Some((skin.find(n)?, is(n)))).collect();
        for &(o, s) in &list {
            if s == 3 {
                self.glass[o] = 1;
                self.t[o][3] = (1.0 + clamp((skin.panels[o].stress - 0.011) / 0.05, 0.1, 1.0)) as f32;
            } else if s == 2 {
                if skin.panels[o].kind == Kind::Glass && !skin.panels[o].loose {
                    self.glass[o] = 2;
                    self.t[o][3] = 0.0;
                } else {
                    self.gone(skin, o);
                }
            }
        }
        for &(o, s) in &list {
            if s != 1 || skin.panels[o].loose {
                continue;
            }
            let p = &skin.panels[o];
            let l: Vec<Fix> = if corner(p.name) {
                let m = p.spec.map_or(&[][..], |s| &s.mounts);
                m.iter()
                    .filter(|c| !c.to.starts_with("brake") && !c.to.starts_with("wheel"))
                    .take(2)
                    .map(|c| Fix {
                        part: o,
                        to: skin.find(&c.to).or(skin.find("cell")).unwrap(),
                        hinge: c.kind == "hinge",
                        strength: c.strength,
                        p: c.p,
                        own: Near { i: vec![p.a], w: vec![1.0] },
                        mount: None,
                        ex: None,
                    })
                    .collect()
            } else if Some(o) == self.exhaust {
                // It hangs on its flange.
                let last = self.hangers.len() - 1;
                self.ex_off[..last].fill(true);
                let f = &self.hangers[last];
                vec![Fix {
                    part: o,
                    to: f.to,
                    hinge: false,
                    strength: f.strength,
                    p: f.p,
                    own: skin.near(o, f.p, 2),
                    mount: None,
                    ex: Some(last),
                }]
            } else {
                let own = p.mounts.iter().filter(|c| {
                    let c = &skin.mounts[**c];
                    !c.broken && !skin.panels[c.to].loose
                });
                let others = skin.panels.iter().filter(|c| !c.loose && is(c.name) != 1);
                let on = others.flat_map(|c| &c.mounts).filter(|f| skin.mounts[**f].to == o && !skin.mounts[**f].broken);
                own.chain(on).map(|m| fix(&skin.mounts[*m], *m)).collect()
            };
            if l.is_empty() {
                if !p.mounts.iter().any(|c| is(skin.panels[skin.mounts[*c].to].name) == 1) {
                    self.gone(skin, o);
                }
                continue;
            }
            let mut h = vec![o];
            h.extend((0..skin.panels.len()).filter(|c| {
                let q = &skin.panels[*c];
                let on = |f: &usize| skin.mounts[*f].to == o && !skin.mounts[*f].broken;
                *c != o && !q.loose && is(q.name) == 1 && q.mounts.iter().any(on)
            }));
            let one = l.iter().take(2).map(|f| Hold { fix: f.clone(), all: vec![f.clone()] }).collect();
            self.release(v, skin, &h, holds(l).unwrap_or(one), None);
        }
        self.seen = skin.broke;
        self.wait = false;
        self.aero(&mut v.effects, skin, faults);
    }
    fn gone(&mut self, skin: &mut Skin, r: usize) {
        skin.panels[r].loose = true;
        self.state[r] = Some(State::Off);
        self.t[r][3] = 0.0;
        for m in &skin.panels[r].mounts {
            skin.mounts[*m].broken = true;
        }
    }

    pub(super) fn repair(&mut self, e: &mut Effects, skin: &mut Skin, faults: &mut Faults, jobs: Option<&[String]>) {
        if let Some(j) = jobs {
            return self.mend(e, skin, faults, j);
        }
        for n in &mut skin.panels {
            n.loose = false;
        }
        self.bodies.clear();
        self.of.fill(None);
        self.state.fill(None);
        self.glass.fill(0);
        self.t.fill([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        self.wheel_t = [[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]; 4];
        self.wheel_of = [None; 4];
        self.off = [false; 4];
        self.n_crack = 0;
        self.crack = [[0.0; 4]; 3];
        self.ex_off.fill(false);
        self.seen = skin.broke;
        self.wait = false;
        self.aero(e, skin, faults);
        self.any = false;
    }
}

fn fix(h: &Mount, id: usize) -> Fix {
    Fix {
        part: h.part,
        to: h.to,
        hinge: h.kind == "hinge",
        strength: h.strength,
        p: h.p,
        own: h.own.clone(),
        mount: Some(id),
        ex: None,
    }
}

/// Fixings that keep a part in place return `None`; those along one line let it swing.
fn holds(t: Vec<Fix>) -> Option<Vec<Hold>> {
    if t.is_empty() {
        return Some(vec![]);
    }
    let r = |o: &Fix, a: &Fix| hypot(&sub(o.p, a.p));
    let (mut e, mut i, mut n) = (0, 0, 0.0);
    for (o, x) in t.iter().enumerate() {
        for (a, y) in t.iter().enumerate() {
            let l = r(x, y);
            if l > n {
                (n, e, i) = (l, o, a);
            }
        }
    }
    if n < 0.12 {
        return Some(vec![Hold { fix: t[0].clone(), all: t }]);
    }
    let (e, i) = (t[e].clone(), t[i].clone());
    let a = sub(i.p, e.p).map(|a| a / n);
    for o in &t {
        let c = sub(o.p, e.p);
        if hypot(&sub(c, times(a, dot(c, a)))) > 0.08 {
            return None;
        }
    }
    let (one, two): (Vec<Fix>, Vec<Fix>) = t.into_iter().partition(|o| r(o, &e) <= r(o, &i));
    Some(vec![Hold { fix: e, all: one }, Hold { fix: i, all: two }])
}

fn nearest(skin: &Skin, part: usize, e: V) -> usize {
    let t = &skin.panels[part];
    let (mut n, mut r) = (t.a, 1e9);
    for o in t.a..t.e {
        let d = sub(at3(&skin.x0, o * 3), e);
        let a = dot(d, d);
        if a < r {
            r = a;
            n = o;
        }
    }
    n
}
/// Rubber hangers of the exhaust, and its flange at the engine.
fn hangers(e: &Skin, t: usize) -> Vec<Hanger> {
    let i = e.find("cell").unwrap();
    let p = &e.panels[t];
    let mut n = p.a;
    for o in p.a..p.e {
        if e.x0[o * 3 + 2] > e.x0[n * 3 + 2] {
            n = o;
        }
    }
    let mut r: Vec<Hanger> = p.spec.map_or(vec![], |s| {
        s.mounts.iter().map(|o| Hanger { p: o.p, strength: o.strength, to: i, flange: false }).collect()
    });
    r.push(Hanger { p: at3(&e.x0, n * 3), strength: 9.0, to: e.find("engine").unwrap_or(i), flange: true });
    r
}

/// A node of a pane that something solid presses on.
fn pressed(e: &Skin, id: usize) -> Option<usize> {
    let t = &e.panels[id];
    for n in e.o[..e.no * 11].chunks_exact(11) {
        let h = n[9] + 0.03;
        for c in t.a..t.e {
            let f = sub(at3(&e.x, c * 3), [n[0], n[1], n[2]]);
            let g = dot(f, [n[6], n[7], n[8]]);
            if g < n[10] && g > -0.4 && dot(f, f) - g * g < h * h {
                return Some(c);
            }
        }
    }
    None
}
/// Where a windscreen is bent the most.
fn worst(i: &Skin, id: usize, pressed: Option<usize>) -> V {
    let t = &i.panels[id];
    if let Some(e) = pressed {
        return at3(&i.x0, e * 3);
    }
    let (mut r, mut o) = (t.a, -1.0);
    for l in t.l0..t.l1 {
        let h = (dist(&i.x, i.la[l], i.lb[l]) - i.l0[l] as f64).abs() / i.ls[l] as f64;
        if h > o {
            o = h;
            r = i.la[l];
        }
    }
    at3(&i.x0, r * 3)
}

fn tell(v: &mut Vehicle, t: &Body) {
    if t.wheel.is_some() {
        return;
    }
    let kind = EventKind::Part {
        name: t.name,
        hanging: t.state == State::Hanging,
        mass: round(t.m * 10.0) / 10.0,
        size: round(t.rad * 200.0) / 100.0,
        sheet: t.sheet,
    };
    v.emit(kind, clamp(t.m / 20.0, 0.15, 1.0), t.x, [0.0, 1.0, 0.0]);
}

/// Keeps a spinning wheel turning about its axle.
fn gyro(t: &mut Body, e: f64) {
    let i = matrix(t.q);
    let [o, a, l] = mul_t(&i, t.w);
    let h = e * (t.i[0] - t.i[1]) / t.i[1] * o;
    let c = 1.0 / (1.0 + h * h);
    t.w = mul(&i, [o, (a - h * l) * c, (l + h * a) * c]);
}

/// Up to `t` points of a cloud, far apart, starting with the furthest out.
fn outermost(s: Vec<V>, t: usize) -> Vec<V> {
    if s.len() <= t {
        return s;
    }
    let mut i = vec![1e9; s.len()];
    let (mut n, mut r, mut o) = (vec![], 0, -1.0);
    for (a, p) in s.iter().enumerate() {
        let l = hypot(p);
        if l > o {
            o = l;
            r = a;
        }
    }
    while n.len() < t {
        let a = s[r];
        n.push(a);
        let (mut c, mut f) = (0, -1.0);
        for (u, p) in s.iter().enumerate() {
            let d = sub(*p, a);
            i[u] = f64::min(i[u], dot(d, d));
            if i[u] > f {
                f = i[u];
                c = u;
            }
        }
        r = c;
    }
    n
}
