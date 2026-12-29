//! What a crash throws about: chips of paint, glass, wood and stone, marks on the ground, sparks,
//! and what leaks out of a damaged car.
use super::fx::{more, Fx, Rng, SNOW, STEAM};
use crate::data::{structure, Bounds, Car, TREES};
use crate::stage::{SolidKind, Stage};
use crate::vehicle::faults::{self, Dead, Fault};
use crate::vehicle::{Event, EventKind, Vehicle};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

pub const CHIPS: usize = 3600;
pub const SPOTS: usize = 1400;
/// Bytes of either on the graphics card.
pub const SIZE: usize = 80;

const PAINT: usize = 0;
const PLASTIC: usize = 1;
const CLEAR: usize = 2;
const METAL: usize = 3;
const GLASS: usize = 4;
const WOOD: usize = 5;
const BARK: usize = 6;
const STONE: usize = 7;
const EARTH: usize = 8;
const TURF: usize = 9;
const ICE: usize = 10;
const RUBBER: usize = 11;
const LEAF: usize = 12;
const TWIG: usize = 13;
/// Falling speed, bounce, friction, lumpiness of each. The look is in fx.wgsl.
const KINDS: [[f32; 4]; 14] = [
    [5.0, 0.28, 0.55, 0.0],
    [9.0, 0.34, 0.6, 0.0],
    [10.0, 0.34, 0.62, 0.0],
    [20.0, 0.4, 0.62, 0.55],
    [13.0, 0.32, 0.62, 1.0],
    [8.0, 0.28, 0.5, 0.3],
    [6.0, 0.12, 0.4, 0.25],
    [24.0, 0.42, 0.66, 1.0],
    [20.0, 0.1, 0.42, 1.0],
    [14.0, 0.08, 0.35, 0.8],
    [12.0, 0.06, 0.4, 1.0],
    [11.0, 0.42, 0.5, 0.1],
    [1.25, 0.0, 0.2, 0.0],
    [4.2, 0.05, 0.25, 0.2],
];

const fn c(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b)
}
const BLACK: Vec3 = c(0.018, 0.018, 0.019);
const GREY: Vec3 = c(0.1, 0.1, 0.105);
const LENS: Vec3 = c(0.42, 0.46, 0.47);
const TAIL: Vec3 = c(0.42, 0.012, 0.008);
const AMBER: Vec3 = c(0.55, 0.17, 0.012);
const BARE: Vec3 = c(0.42, 0.42, 0.43);
const RUST: Vec3 = c(0.16, 0.075, 0.035);
const SHARDS: Vec3 = c(0.56, 0.58, 0.52);
const TIMBER: Vec3 = c(0.56, 0.38, 0.21);
const INNER: Vec3 = c(0.42, 0.22, 0.1);
const SPRUCE: Vec3 = c(0.105, 0.075, 0.05);
const PINE: Vec3 = c(0.17, 0.085, 0.045);
const BIRCH: Vec3 = c(0.52, 0.5, 0.46);
const ROCK: Vec3 = c(0.27, 0.26, 0.25);
const CHALK: Vec3 = c(0.44, 0.42, 0.39);
const STRAW: Vec3 = c(0.52, 0.39, 0.16);
const GRASS: Vec3 = c(0.075, 0.095, 0.025);
const NEEDLE: Vec3 = c(0.035, 0.062, 0.02);
const DRY: Vec3 = c(0.12, 0.075, 0.03);
const GOLD: Vec3 = c(0.42, 0.27, 0.03);
const GREEN: Vec3 = c(0.16, 0.2, 0.03);
const STICK: Vec3 = c(0.1, 0.075, 0.055);
const STEAMY: Vec3 = c(0.88, 0.89, 0.9);
const BLUE_SMOKE: Vec3 = c(0.33, 0.41, 0.53);
const SOOT: Vec3 = c(0.055, 0.055, 0.06);
const TYRE_SMOKE: Vec3 = c(0.5, 0.5, 0.51);
const TREAD: Vec3 = c(0.016, 0.016, 0.017);
const SPARKS: Vec3 = c(1.0, 0.72, 0.36);
const OIL_SPOT: Vec3 = c(0.01, 0.008, 0.006);
const WET: Vec3 = c(0.045, 0.055, 0.028);
const WET_SNOW: Vec3 = c(0.18, 0.52, 0.16);
const DAMP: Vec3 = c(0.05, 0.045, 0.035);
const COOLANT: Vec3 = c(0.55, 0.66, 0.52);
const OIL: Vec3 = c(0.02, 0.015, 0.01);
const SAWDUST: Vec3 = c(0.3, 0.23, 0.16);
const SOIL: Vec3 = c(0.06, 0.043, 0.028);

/// How readily each surface gives sparks.
const SPARKY: [f32; 8] = [0.3, 0.22, 0.0, 0.0, 0.04, 0.0, 1.0, 0.0];

fn is_snow(surf: usize) -> bool {
    (3..=5).contains(&surf)
}
fn part(v: f64, a: f64, b: f64) -> f32 {
    ((v - a) / (b - a)).clamp(0.0, 1.0) as f32
}
fn f3(v: [f64; 3]) -> Vec3 {
    Vec3::from(v.map(|x| x as f32))
}
fn linear(hex: u32) -> Vec3 {
    let f = |s: u32| (((hex >> s & 255) as f32 / 255.0 + 0.055) / 1.055).powf(2.4);
    Vec3::new(f(16), f(8), f(0))
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Gone,
    Flying,
    Settling,
    Resting,
}
#[derive(Clone, Copy)]
struct Chip {
    state: State,
    kind: usize,
    p: Vec3,
    v: Vec3,
    w: Vec3,
    q: Quat,
    size: Vec3,
    curl: f32,
    c: Vec3,
    seed: f32,
    ground: f32,
    age: f32,
    born: f32,
}
/// A ring of things on the graphics card, with the part that changed.
pub struct Ring {
    pub data: Vec<[[f32; 4]; 5]>,
    pub top: usize,
    lo: usize,
    hi: usize,
}
impl Ring {
    fn new(n: usize) -> Ring {
        Ring { data: vec![[[0.0; 4]; 5]; n], top: 0, lo: n, hi: 0 }
    }
    fn put(&mut self, i: usize, d: [[f32; 4]; 5]) {
        self.data[i] = d;
        self.top = self.top.max(i + 1);
        (self.lo, self.hi) = (self.lo.min(i), self.hi.max(i + 1));
    }
    /// The changed part since the last call: where it starts, and the data.
    pub fn changed(&mut self) -> Option<(usize, &[[[f32; 4]; 5]])> {
        let (a, b) = (self.lo, self.hi);
        (self.lo, self.hi) = (self.data.len(), 0);
        (a < b).then(|| (a, &self.data[a..b]))
    }
}

/// Kinds of marks on the ground; as in fx.wgsl.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Drop = 0,
    Trail = 1,
    Furrow = 2,
    Scratch = 3,
    Dirt = 4,
    Glass = 5,
    Wet = 6,
}

#[derive(Clone, Copy)]
struct Tree {
    r: f32,
    h: f32,
    y: f32,
    crown: f32,
}
/// Where something happened, and to what.
#[derive(Clone, Copy)]
struct At {
    p: Vec3,
    n: Vec3,
    /// The same place in car axes; followed when `on`.
    local: Vec3,
    on: bool,
    /// How hard, m/s.
    s: f32,
    /// Front, rear, side, roof or floor.
    zone: u8,
    /// Radius of a thin thing the car wraps round.
    slim: f32,
    surf: usize,
    tree: Option<Tree>,
    pine: bool,
    birch: bool,
    col: Vec3,
    /// Height of the ground.
    gh: f32,
    bounds: Option<[Vec3; 2]>,
    /// Middle of the trunk.
    trunk: [f32; 2],
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stuff {
    Tree,
    Wood,
    Rock,
    Snow,
    Steel,
    Straw,
    Soft,
}
impl Stuff {
    fn of(name: &str) -> Stuff {
        let has = |w: &[&str]| w.iter().any(|w| name.contains(w));
        if name == "tree" {
            Stuff::Tree
        } else if has(&["snowbank"]) {
            Stuff::Snow
        } else if has(&["guardrail", "lattice", "van_", "tractor", "pickup", "camera", "wire", "steel", "car"]) {
            Stuff::Steel
        } else if has(&["rock", "stone", "wall", "parapet", "barrier", "boulder", "cliff", "bank"]) {
            Stuff::Rock
        } else if has(&["bale"]) {
            Stuff::Straw
        } else if has(&["cone", "tape", "flag", "ad_"]) {
            Stuff::Soft
        } else {
            Stuff::Wood
        }
    }
    fn make(self) -> Make {
        match self {
            Stuff::Tree | Stuff::Wood => Wreck::wood,
            Stuff::Rock => Wreck::stone,
            Stuff::Snow => Wreck::snow,
            Stuff::Steel => Wreck::steel,
            Stuff::Straw => Wreck::straw,
            Stuff::Soft => Wreck::soft,
        }
    }
    fn dust(self) -> Vec3 {
        match self {
            Stuff::Tree | Stuff::Wood | Stuff::Soft => SAWDUST,
            Stuff::Rock => CHALK,
            Stuff::Snow => SNOW,
            Stuff::Steel => RUST,
            Stuff::Straw => STRAW,
        }
    }
    fn hard(self) -> bool {
        matches!(self, Stuff::Rock | Stuff::Steel)
    }
}

/// Makes one piece.
type Make = fn(&mut Wreck, &mut Fx, &Stage, &At);
/// Pieces that come over a few pictures.
struct Job {
    make: Make,
    left: u32,
    rate: f32,
    want: f32,
    wait: f32,
    puff: bool,
    at: At,
}
#[derive(Clone, Copy, Default)]
struct Line {
    on: bool,
    x: f32,
    z: f32,
}
#[derive(Clone, Copy, PartialEq)]
enum Leak {
    Steam,
    OilSmoke,
    Smoke,
    TyreSmoke,
    Coolant,
    Fuel,
    Oil,
    BrakeFluid,
    Sparks,
}
struct Outlet {
    kind: Leak,
    k: f32,
    p: Vec3,
    r: f32,
    wheel: usize,
}
#[derive(Clone, Copy, Default)]
struct Puddle {
    i: Option<usize>,
    x: f32,
    z: f32,
    r: f32,
    seed: f32,
    t: f32,
}

pub struct Wreck {
    rng: Rng,
    snow: bool,
    night: bool,
    dusk: bool,
    lamp: f32,
    pub chips: Ring,
    pub spots: Ring,
    list: Vec<Chip>,
    head: usize,
    sweep: usize,
    live: usize,
    spot_head: usize,
    jobs: Vec<Job>,
    paint: [Vec3; 2],
    clock: f32,
    tick: usize,
    /// Lamp glass left to break: head left and right, tail left and right.
    lenses: [f32; 4],
    crunched: f32,
    scratch: Line,
    dragged: Line,
    drag: (&'static str, f32),
    rims: [Line; 4],
    puddles: [Puddle; 2],
    more: [f32; 40],
    /// The car.
    pos: Vec3,
    quat: Quat,
    still: Vec3,
    left: Vec3,
    fwd: Vec3,
    /// Speed of the spot on the car something happened to.
    m: Vec3,
    y: Vec3,
    b: Vec3,
}

impl Wreck {
    pub fn new(snow: bool, night: bool, mist: f32, exposure: f32, car: &str) -> Wreck {
        let gone = Chip {
            state: State::Gone,
            kind: 0,
            p: Vec3::ZERO,
            v: Vec3::ZERO,
            w: Vec3::ZERO,
            q: Quat::IDENTITY,
            size: Vec3::ZERO,
            curl: 0.0,
            c: Vec3::ZERO,
            seed: 0.0,
            ground: -1e9,
            age: 0.0,
            born: 0.0,
        };
        Wreck {
            rng: Rng(0x2545f4914f6cdd1d),
            snow,
            night,
            dusk: !snow && !night && mist <= 0.3,
            lamp: 1.0 / exposure.max(0.05),
            chips: Ring::new(CHIPS),
            spots: Ring::new(SPOTS),
            list: vec![gone; CHIPS],
            head: 0,
            sweep: 0,
            live: 0,
            spot_head: 0,
            jobs: vec![],
            paint: match car {
                "halden" => [0xc21d02, 0x092231],
                "vesper" => [0xf9b200, 0x1e1b60],
                _ => [0xc84c0b, 0xede1be],
            }
            .map(linear),
            clock: 0.0,
            tick: 0,
            lenses: [1.0; 4],
            crunched: 0.0,
            scratch: Line::default(),
            dragged: Line::default(),
            drag: ("", -9.0),
            rims: Default::default(),
            puddles: Default::default(),
            more: [0.0; 40],
            pos: Vec3::ZERO,
            quat: Quat::IDENTITY,
            still: Vec3::ZERO,
            left: Vec3::X,
            fwd: Vec3::Z,
            m: Vec3::ZERO,
            y: Vec3::ZERO,
            b: Vec3::ZERO,
        }
    }

    /// Everything swept up, for a new start.
    pub fn reset(&mut self) {
        self.list.iter_mut().for_each(|c| c.state = State::Gone);
        for r in [&mut self.chips, &mut self.spots] {
            r.data.fill([[0.0; 4]; 5]);
            (r.top, r.lo, r.hi) = (0, r.data.len(), 0);
        }
        (self.head, self.spot_head, self.live) = (0, 0, 0);
        self.mended();
    }
    /// The car is whole again; what lies on the road stays.
    fn mended(&mut self) {
        self.jobs.clear();
        self.lenses = [1.0; 4];
        self.crunched = 0.0;
        self.puddles = Default::default();
        self.more = [0.0; 40];
        self.moved();
    }
    /// The car was put somewhere else.
    pub fn moved(&mut self) {
        (self.scratch.on, self.dragged.on) = (false, false);
        self.rims = Default::default();
    }

    fn to(&mut self, a: f32, b: f32) -> f32 {
        self.rng.to(a, b)
    }
    fn r(&mut self) -> f32 {
        self.rng.next()
    }
    fn world(&self, p: Vec3) -> Vec3 {
        self.pos + self.quat * p
    }
    fn dust(&self, surf: usize) -> Vec3 {
        super::fx::dust(self.snow, surf)
    }
    fn dirt(&self, surf: usize) -> Vec3 {
        self.dust(surf) * 0.74
    }
    fn ground_dust(&self, surf: usize) -> Vec3 {
        if is_snow(surf) { SNOW } else { self.dust(surf) }
    }

    // ---- chips ----

    fn chip(&mut self, kind: usize, size: Vec3, col: Vec3, curl: f32, spin: f32) {
        let i = self.head;
        self.head = (i + 1) % CHIPS;
        self.live += (self.list[i].state == State::Gone) as usize;
        let g = &mut self.rng;
        let mut half = || g.next() - 0.5;
        let q = Quat::from_xyzw(half(), half(), half(), half());
        let w = Vec3::new(half(), half(), half()) * 2.0 * spin;
        self.list[i] = Chip {
            state: State::Flying,
            kind,
            p: self.y,
            v: self.b,
            w,
            q: if q.length_squared() > 1e-6 { q.normalize() } else { Quat::IDENTITY },
            size,
            curl,
            c: col * g.to(0.82, 1.18),
            seed: g.next(),
            ground: -1e9,
            age: 0.0,
            born: self.clock,
        };
        self.send(i);
    }
    fn send(&mut self, i: usize) {
        let c = &self.list[i];
        let v = if c.state == State::Flying { c.v.extend(1.0) } else { glam::Vec4::ZERO };
        self.chips.put(
            i,
            [
                c.p.extend(c.seed).to_array(),
                c.size.extend(c.curl).to_array(),
                c.q.to_array(),
                c.c.extend(c.kind as f32).to_array(),
                v.to_array(),
            ],
        );
    }
    /// A flat piece between `lo` and `hi` long, mostly small.
    #[allow(clippy::too_many_arguments)]
    fn flake(&mut self, kind: usize, lo: f32, hi: f32, thick: f32, col: Vec3, curl: f32, pow: f32) {
        let k = lo + (hi - lo) * self.r().powf(pow);
        let size = Vec3::new(k * self.to(0.55, 1.0), thick, k * self.to(0.7, 1.6));
        self.chip(kind, size, col, curl, 16.0);
    }

    /// Turns a settling chip flat on the ground.
    fn lie(&mut self, s: &Stage, i: usize, e: f32) {
        let c = &mut self.list[i];
        let g = s.ground(c.p.x as f64, c.p.z as f64);
        let lump = KINDS[c.kind][3];
        if lump < 0.9 {
            let up = c.q * Vec3::Y;
            let n = Vec3::new(g.nx as f32, g.ny as f32, g.nz as f32);
            let n = if up.dot(n) < 0.0 { -n } else { n };
            let to = Quat::from_rotation_arc(up, n.normalize());
            c.q = (Quat::IDENTITY.slerp(to, e) * c.q).normalize();
        }
        let sink = match g.surf {
            5 => 0.5,
            2 | 3 => 0.8,
            _ => 1.0,
        };
        let high = if lump < 0.9 { c.size.y * 0.9 + 0.002 } else { c.size.element_sum() * 0.2 };
        c.p.y += (g.h as f32 + high * sink - c.p.y) * e;
    }

    fn move_chips(&mut self, s: &Stage, dt: f32) {
        self.tick += 1;
        self.clock += dt;
        for i in 0..self.chips.top {
            let ch = self.list[i];
            match ch.state {
                State::Gone | State::Resting => continue,
                State::Settling => {
                    self.lie(s, i, (dt * 16.0).min(1.0));
                    let c = &mut self.list[i];
                    c.age += dt;
                    if c.age > 0.3 {
                        c.state = State::Resting;
                    }
                    self.send(i);
                    continue;
                }
                State::Flying => {}
            }
            let [fall, bounce, rub, _] = KINDS[ch.kind];
            let g = &mut self.rng;
            let c = &mut self.list[i];
            c.age += dt;
            let wind = Vec3::new(0.92, 0.0, 0.39) * if fall < 4.0 { 0.8 } else { 0.1 };
            let mut v = c.v - wind - Vec3::Y * 9.81 * dt;
            let fast = v.length();
            v /= 1.0 + 9.81 / (fall * fall) * fast * dt;
            if fall < 4.0 && fast < 6.0 {
                let a = c.age * (3.0 + 4.0 * c.seed) + c.seed * 40.0;
                v.x += a.sin() * 3.2 * dt;
                v.z += (a * 0.83).cos() * 3.2 * dt;
            }
            c.v = v + wind;
            c.p += c.v * dt;
            c.q = (Quat::from_scaled_axis(c.w * dt) * c.q).normalize();
            if c.ground < -1e8 || (i + self.tick) & 3 == 0 {
                c.ground = s.ground(c.p.x as f64, c.p.z as f64).h as f32;
            }
            let r = c.size.element_sum() * 0.28;
            if c.p.y <= c.ground + r {
                let at = s.ground(c.p.x as f64, c.p.z as f64);
                c.ground = at.h as f32;
                if c.p.y <= c.ground + r {
                    c.p.y = c.ground + r;
                    let n = Vec3::new(at.nx as f32, at.ny as f32, at.nz as f32);
                    let down = c.v.dot(n);
                    if down <= 0.0 {
                        let firm = match at.surf {
                            2 | 3 | 7 => 0.35,
                            5 => 0.05,
                            1 => 0.7,
                            _ => 1.0,
                        };
                        let up = if -down > 0.55 { bounce * firm * g.to(0.5, 1.5) } else { 0.0 };
                        let keep = if at.surf == 4 { 0.95 } else { rub * if firm < 0.5 { 0.7 } else { 1.0 } };
                        let along = c.v - down * n;
                        let b = along.length();
                        let any = if up > 0.0 { b * 0.12 } else { 0.0 };
                        c.v = along * keep - down * up * n
                            + Vec3::new(g.to(-0.5, 0.5), g.next() * 0.6, g.to(-0.5, 0.5)) * any;
                        if up > 0.0 {
                            let a = (6.0 + b * 4.0).min(30.0);
                            c.w = c.w * 0.4 + Vec3::new(g.to(-0.5, 0.5), g.to(-0.5, 0.5), g.to(-0.5, 0.5)) * a;
                        } else {
                            c.w *= 0.6;
                            if b < 0.5 {
                                (c.state, c.age) = (State::Settling, 0.0);
                            }
                        }
                    }
                }
            }
            self.send(i);
        }
        // Old and far ones go.
        for _ in 0..24.min(self.chips.top) {
            self.sweep = (self.sweep + 1) % self.chips.top;
            let c = &mut self.list[self.sweep];
            let far = (c.p.x - self.pos.x).abs() + (c.p.z - self.pos.z).abs() > 420.0;
            if c.state == State::Resting && (self.clock - c.born > 240.0 || far) {
                c.state = State::Gone;
                c.size = Vec3::ZERO;
                self.live -= 1;
                self.send(self.sweep);
            }
        }
    }

    // ---- marks on the ground ----

    /// Middle, half length along (x, z), half width, strength.
    #[allow(clippy::too_many_arguments)]
    fn spot(&mut self, s: &Stage, kind: Mark, x: f32, z: f32, a: [f32; 2], w: f32, k: f32, col: Vec3) -> usize {
        let i = self.spot_head;
        self.spot_head = (i + 1) % SPOTS;
        let seed = self.r();
        self.put_spot(s, i, kind, x, z, a, w, k, col, seed);
        i
    }
    #[allow(clippy::too_many_arguments)]
    fn put_spot(
        &mut self, s: &Stage, i: usize, kind: Mark, x: f32, z: f32, a: [f32; 2], w: f32, k: f32, col: Vec3, seed: f32,
    ) {
        let len = a[0].hypot(a[1]).max(1e-3);
        let b = [-a[1] / len * w, a[0] / len * w];
        let h = |x: f32, z: f32| s.ground(x as f64, z as f64).h as f32 + 0.006;
        let y = h(x, z);
        let corner = |i: f32, j: f32| h(x + i * a[0] + j * b[0], z + i * a[1] + j * b[1]) - y;
        self.spots.put(
            i,
            [
                [x, y, z, kind as u8 as f32],
                [a[0], a[1], b[0], b[1]],
                [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
                [seed, k.min(1.0), 0.0, 0.0],
                col.extend(0.0).to_array(),
            ],
        );
    }
    /// Draws on with a line in the ground.
    #[allow(clippy::too_many_arguments)]
    fn groove(&mut self, st: &Stage, mut l: Line, surf: usize, x: f32, z: f32, w: f32, k: f32) -> Line {
        let d = (x - l.x).hypot(z - l.z);
        if l.on && d < 0.22 {
            return l;
        }
        if l.on && d < 2.4 && surf != 7 {
            let hard = surf == 6 || surf == 4;
            let col = match surf {
                3..=5 => SNOW,
                6 => CHALK,
                2 => SOIL,
                _ => self.dirt(surf),
            };
            let a = [(x - l.x) / 2.0 * 1.06, (z - l.z) / 2.0 * 1.06];
            let (kind, w) = if hard { (Mark::Scratch, w) } else { (Mark::Furrow, w * 1.7) };
            self.spot(st, kind, (x + l.x) / 2.0, (z + l.z) / 2.0, a, w, k, col);
        }
        (l.on, l.x, l.z) = (true, x, z);
        l
    }

    // ---- single pieces ----

    #[allow(clippy::too_many_arguments)]
    fn sparks(&mut self, fx: &mut Fx, n: f32, p: Vec3, dir: Vec3, speed: f32, keep: f32) {
        let glow = if self.night { 24.0 } else if self.dusk { 17.0 } else { 7.0 } * self.lamp;
        for _ in 0..n as u32 {
            let g = &mut self.rng;
            let a = speed * g.to(0.1, 0.45);
            let k = keep * g.to(0.4, 1.25);
            let at = p + Vec3::new(g.to(-0.03, 0.03), g.to(0.0, 0.03), g.to(-0.03, 0.03));
            let v = Vec3::new(
                self.m.x * k + dir.x * a + g.to(-1.0, 1.0) * speed * 0.3,
                self.m.y * k * 0.5 + dir.y * a + speed * 0.34 * g.next().powi(2) + g.to(0.1, 0.7),
                self.m.z * k + dir.z * a + g.to(-1.0, 1.0) * speed * 0.3,
            );
            let (r, l, q) = (g.to(9e-4, 0.0022), g.to(0.1, 0.28) + 0.5 * g.next().powi(4), g.to(0.4, 1.4));
            fx.streak(at, v, r, SPARKS, 1.0, l, 0.0, glow * q, 1.2);
        }
    }
    fn sparks_at(&mut self, fx: &mut Fx, a: &At, n: f32, speed: f32, keep: f32) {
        let side = Vec3::new(a.n.x, 0.0, a.n.z);
        self.sparks(fx, n, a.p - side * 0.04, Vec3::Y * 0.2 - side * 0.3, speed, keep);
    }
    fn start(&mut self, a: &At) {
        self.y = if a.on { self.world(a.local) } else { a.p };
    }
    /// A direction away from what was hit.
    fn aim(&mut self, a: &At, k: f32) {
        let g = &mut self.rng;
        let (p, m) = (a.s, self.m);
        let side = if g.next() < 0.5 { -1.0 } else { 1.0 };
        let v = g.next() * g.next();
        let mut s = a.n.cross(Vec3::Y);
        if s.length_squared() < 0.05 {
            s = Vec3::new((v * 40.0).cos(), 0.0, (v * 40.0).sin());
        }
        let s = s.normalize();
        let keep = g.to(0.25, 0.95);
        if a.slim > 0.0 && g.next() < 0.8 {
            self.y += s * side * (a.slim + g.to(0.02, 0.35));
            self.b = m * keep + s * side * p * g.to(0.03, 0.32) * k;
            self.b.x -= a.n.x * p * 0.05;
            self.b.z -= a.n.z * p * 0.05;
            self.b.y += g.to(0.2, 1.6) + p * 0.22 * v;
        } else {
            self.b = (m - m.dot(a.n) * a.n) * keep + s * side * p * g.to(0.05, 0.5) * k;
            let out = p * g.to(0.04, 0.3) * k + 0.4;
            self.b.x += a.n.x * out;
            self.b.y += a.n.y.max(0.0) * out + g.to(0.2, 1.4) + p * 0.26 * v;
            self.b.z += a.n.z * out;
        }
        self.b.x += g.to(-0.7, 0.7);
        self.b.z += g.to(-0.7, 0.7);
    }
    fn near(&mut self, x: f32, lo: f32, hi: f32, z: f32) {
        self.y += Vec3::new(self.rng.to(-x, x), self.rng.to(lo, hi), self.rng.to(-z, z));
    }

    /// Bits of the car: paint, plastic, metal and old dirt.
    fn body(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.near(0.25, -0.22, 0.22, 0.25);
        self.aim(a, 1.0);
        let t = self.r();
        let col = self.paint[(self.r() >= 0.72) as usize];
        // Shares of: big plastic, big paint, small paint, other plastic, metal; the rest is dirt.
        let (share, big) = match a.zone {
            0 => ([0.32, 0.54, 0.74, 0.83, 0.91], 0.075),
            1 => ([0.32, 0.55, 0.77, 0.84, 0.92], 0.07),
            _ => ([0.0, 0.0, 0.62, 0.76, 0.82], 0.0),
        };
        match share.iter().position(|s| t < *s) {
            Some(0) => self.flake(PLASTIC, 0.005, big, 0.0016, BLACK, 0.6, 2.8),
            Some(1) => self.flake(PAINT, 0.006, big, 0.0018, col, 0.6, 2.8),
            Some(2) if a.zone < 2 => self.flake(PAINT, 0.003, 0.013, 3e-4, col, 0.9, 2.4),
            Some(2) => self.flake(PAINT, 0.0025, 0.014, 3e-4, col, 0.9, 2.4),
            Some(3) => match a.zone {
                0 => self.flake(PLASTIC, 0.006, 0.05, 0.0014, GREY, 0.6, 2.4),
                1 => self.flake(CLEAR, 0.003, 0.022, 0.0014, TAIL, 0.6, 2.4),
                _ => self.flake(PLASTIC, 0.004, 0.05, 0.0014, BLACK, 0.6, 2.4),
            },
            Some(_) => self.metal(),
            None => self.clod(),
        }
    }
    fn metal(&mut self) {
        let g = &mut self.rng;
        if g.next() < 0.6 {
            let size = Vec3::new(g.to(0.003, 0.008), g.to(0.002, 0.006), g.to(0.004, 0.014));
            let col = if g.next() < 0.25 { RUST } else { BARE };
            self.chip(METAL, size, col, 0.0, 40.0);
        } else {
            let size = Vec3::new(g.to(0.005, 0.014), 9e-4, g.to(0.015, 0.06));
            let col = if g.next() < 0.3 { RUST } else { BARE };
            self.chip(METAL, size, col, 0.9, 25.0);
        }
    }
    /// Dirt that sat under the car.
    fn clod(&mut self) {
        let snow = self.snow && self.r() < 0.75;
        let col = if snow { SNOW } else { self.dirt(0) };
        let g = &mut self.rng;
        let k = 0.003 + 0.022 * g.next().powi(3);
        let size = k * Vec3::new(g.to(0.7, 1.2), g.to(0.35, 0.8), g.to(0.8, 1.4));
        self.chip(if snow { ICE } else { EARTH }, size, col, 0.0, 14.0);
    }
    fn shaken(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        // For these `local` carries half the track and half the wheelbase.
        let g = &mut self.rng;
        let i = (g.next() * 4.0) as usize;
        let side = if i & 1 == 1 { -1.0 } else { 1.0 };
        let end = if i < 2 { 1.0 } else { -1.0 };
        let p = Vec3::new(
            side * (a.local.x + g.to(-0.35, 0.12)),
            g.to(0.12, 0.55),
            end * a.local.z + g.to(-0.4, 0.4),
        );
        let k = g.to(0.45, 0.95);
        let v = Vec3::new(
            self.m.x * k + g.to(-1.5, 1.5),
            self.m.y * 0.4 + g.to(-1.5, 1.2),
            self.m.z * k + g.to(-1.5, 1.5),
        );
        self.b = v + self.left * side * g.to(-0.3, 1.8);
        self.y = self.world(p);
        self.clod();
    }
    fn shaken_dust(&mut self, fx: &mut Fx, s: &Stage, a: &At) {
        let (m, left, snow) = (self.m, self.left, self.snow);
        let g = &mut self.rng;
        let wheel = g.next() < 0.75;
        let i = (g.next() * 4.0) as usize;
        let side = if i & 1 == 1 { -1.0 } else { 1.0 };
        let end = if i < 2 { 1.0 } else { -1.0 };
        let p = Vec3::new(
            if wheel { side * (a.local.x + g.to(-0.3, 0.15)) } else { g.to(-0.8, 0.8) },
            g.to(0.15, 0.45),
            if wheel { end * a.local.z + g.to(-0.35, 0.35) } else { g.to(-1.6, 1.6) },
        );
        let (k, out) = (g.to(0.25, 0.8), side * g.to(0.2, 2.4));
        let v = Vec3::new(
            m.x * k + left.x * out + g.to(-0.8, 0.8),
            g.to(-0.2, 0.9) + a.s * 0.03,
            m.z * k + left.z * out + g.to(-0.8, 0.8),
        );
        let (r, gr) = (g.to(0.14, 0.3), g.to(0.9, 1.9) + a.s * 0.03);
        let l = if snow { g.to(1.8, 3.6) } else { g.to(3.0, 7.0) };
        let al = if snow { 0.22 } else { 0.3 } * g.to(0.45, 1.15);
        let p = self.world(p);
        let h = s.ground(p.x as f64, p.z as f64).h as f32;
        let col = if snow { SNOW } else { self.dust(0) };
        fx.puff(p, v, r, gr, l, al, col, more(None, if snow { -0.6 } else { 0.02 }, 2.3, 0.0, 0.55, h, 0.05));
    }
    fn cloud(&mut self, fx: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.aim(a, 0.7);
        let snow = self.snow && a.col == SNOW;
        let (y, b) = (self.y, self.b);
        let g = &mut self.rng;
        let k = g.to(0.15, 0.5);
        let p = y + Vec3::new(g.to(-0.2, 0.2), g.to(-0.25, 0.25), g.to(-0.2, 0.2));
        let v = Vec3::new(b.x * k, g.to(0.1, 1.3) + a.s * if snow { 0.09 } else { 0.04 } * g.next(), b.z * k);
        let r = g.to(0.1, 0.22) * if snow { 1.5 } else { 1.0 };
        let gr = g.to(0.6, 1.4) + a.s * 0.035;
        let l = if snow { g.to(1.6, 3.4) } else { g.to(1.8, 4.6) };
        let al = g.to(0.12, 0.34) * if snow { 1.4 } else { 1.0 };
        fx.puff(p, v, r, gr, l, al, a.col, more(None, if snow { -0.9 } else { -0.1 }, 2.4, 0.0, 0.5, a.gh, 0.04));
    }
    fn wood(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.y.y += self.rng.to(-0.35, 0.55);
        self.aim(a, 1.0);
        if a.tree.is_some() {
            self.b *= 0.75;
        }
        let bark = if a.tree.is_none() { TIMBER } else { Wreck::bark(a) };
        let g = &mut self.rng;
        let t = g.next();
        if t < 0.42 {
            let k = 0.005 + 0.05 * g.next().powi(2);
            let size = Vec3::new(k * g.to(0.5, 1.0), g.to(0.002, 0.008), k * g.to(1.0, 2.4));
            self.chip(BARK, size, bark, 0.6, 14.0);
        } else if t < 0.82 {
            let k = 0.012 + 0.15 * g.next().powf(2.4);
            let size = Vec3::new(g.to(0.0012, 0.003) + k * 0.035, g.to(0.001, 0.0022) + k * 0.02, k);
            let col = if g.next() < 0.8 { TIMBER } else { bark };
            self.chip(WOOD, size, col, 0.15, 18.0);
        } else {
            let k = g.to(0.002, 0.006);
            self.chip(WOOD, k * Vec3::new(1.0, 0.4, 1.8), TIMBER, 0.0, 30.0);
        }
    }
    fn bark(a: &At) -> Vec3 {
        if a.birch { BIRCH } else if a.pine { PINE } else { SPRUCE }
    }
    /// Leaves, needles and twigs shaken out of a tree.
    fn leaves(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        let Some(t) = a.tree else { return };
        let g = &mut self.rng;
        let up = g.to(2.0, (t.h * 0.62).min(10.0));
        let r = t.crown * (1.1 - up / 16.0) * g.next().sqrt();
        let (d, k) = (g.next() * TAU, g.next());
        self.y = Vec3::new(a.p.x + d.cos() * r, t.y + up, a.p.z + d.sin() * r);
        self.b = Vec3::new(
            g.to(-0.8, 0.8) - a.n.x * g.to(0.0, 1.4),
            g.to(-1.5, 0.4),
            g.to(-0.8, 0.8) - a.n.z * g.to(0.0, 1.4),
        );
        if a.birch {
            if k < 0.86 {
                let b = g.to(0.012, 0.024);
                let col = if g.next() < 0.7 { GOLD } else { GREEN };
                self.chip(LEAF, Vec3::new(b * 0.7, 4e-4, b), col, 1.4, 9.0);
            } else {
                let b = 0.02 + 0.13 * g.next().powi(2);
                self.chip(TWIG, Vec3::new(b * 0.025 + 0.001, b * 0.025 + 0.001, b), STICK, 0.2, 8.0);
            }
        } else if k < 0.7 {
            let b = g.to(0.008, 0.016);
            let col = if g.next() < 0.55 { NEEDLE } else { DRY };
            self.chip(LEAF, Vec3::new(0.0011, 9e-4, b), col, 0.5, 14.0);
        } else if k < 0.92 {
            let b = 0.018 + 0.1 * g.next().powi(2);
            let col = if g.next() < 0.6 { NEEDLE } else { STICK };
            self.chip(TWIG, Vec3::new(b * 0.055 + 0.0015, b * 0.04 + 0.001, b), col, 0.5, 7.0);
        } else {
            let b = g.to(0.008, 0.02);
            let col = if g.next() < 0.5 { SPRUCE } else { PINE };
            self.chip(BARK, Vec3::new(b, 0.0015, b * 1.2), col, 0.6, 9.0);
        }
    }
    /// The wound in a trunk that was hit: bare wood under torn bark.
    fn wound(&mut self, a: &At, k: f32) {
        let Some(t) = a.tree else { return };
        let bark = Wreck::bark(a);
        let g = &mut self.rng;
        let wide = (0.42 + 0.5 * k) * g.to(0.85, 1.15);
        let high = 0.13 + 0.3 * k;
        let y = (a.gh + 0.16 + high * 0.7).max(a.p.y);
        let dir = a.n.x.atan2(a.n.z);
        let n = (16.0 + 24.0 * k) as usize;
        let ph = g.next() * 6.0;
        let step = t.r * wide / n as f32;
        let edge = |c: f32| (1.0 - c * c).max(0.0).sqrt() * (0.7 + 0.16 * (c * 9.0 + ph).sin() + 0.14 * (c * 23.0 + ph * 3.0).sin());
        let stick = |w: &mut Wreck, kind, turn: f32, up: f32, off: f32, size: Vec3, col: Vec3, curl: f32, lean: f32| {
            let h = y + up;
            let r = t.r / 1.05 * (1.0 + 0.36 * (-(h - t.y - 0.18) / 0.2).exp()) + off;
            let d = dir + turn;
            w.y = Vec3::new(a.trunk[0] + d.sin() * r, h, a.trunk[1] + d.cos() * r);
            w.b = Vec3::ZERO;
            let i = w.head;
            w.chip(kind, size, col, curl, 0.0);
            // Its flat side faces out, its length runs up the trunk.
            let c = &mut w.list[i];
            c.q = Quat::from_rotation_y(d) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_y(lean);
            c.state = State::Resting;
            w.send(i);
        };
        for i in 0..n {
            let c = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let col = if i % 3 > 0 { INNER } else { TIMBER };
            stick(self, WOOD, c * wide, 0.0, 0.001, Vec3::new(step * 2.6, 0.0012, high * edge(c)), col, 0.0, 0.0);
        }
        for _ in 0..(n as f32 * 2.6) as usize {
            let g = &mut self.rng;
            let c = g.to(-0.97, 0.97);
            let e = high * edge(c) * 1.12;
            let l = e * (0.12 + 0.6 * g.next().powf(1.6));
            let (up, off, w) = ((e - l) * g.to(-1.0, 1.0), g.to(0.002, 0.005), step * g.to(0.25, 0.9));
            let (col, lean) = (if g.next() < 0.3 { INNER } else { TIMBER }, g.to(-0.05, 0.05));
            stick(self, WOOD, c * wide, up, off, Vec3::new(w, 0.0012, l), col, 0.06, lean);
        }
        for _ in 0..(n as f32 * 1.1) as usize {
            let g = &mut self.rng;
            let c = (g.next() * TAU).cos();
            let up = if g.next() < 0.5 { -1.0 } else { 1.0 } * high * edge(c) * g.to(0.95, 1.1);
            let w = g.to(0.004, 0.013);
            let (at, off) = (c * wide * g.to(1.0, 1.06), g.to(0.002, 0.006));
            let size = Vec3::new(w, g.to(0.001, 0.0025), w * g.to(1.6, 4.0));
            let lean = g.to(-0.15, 0.15);
            stick(self, BARK, at, up, off, size, bark, 0.5, lean);
        }
        for _ in 0..(4.0 + 10.0 * k) as usize {
            let g = &mut self.rng;
            let (at, up, off) = (g.to(-0.8, 0.8) * wide, g.to(-0.7, 0.8) * high, g.to(0.005, 0.02));
            let (size, lean) = (Vec3::new(g.to(0.001, 0.003), 0.0011, g.to(0.03, 0.1)), g.to(-0.35, 0.35));
            stick(self, WOOD, at, up, off, size, TIMBER, 0.3, lean);
        }
    }
    fn stone(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.y.y += self.rng.to(-0.2, 0.3);
        self.aim(a, 1.2);
        let g = &mut self.rng;
        let k = 0.0022 + 0.02 * g.next().powf(3.5);
        let size = k * Vec3::new(g.to(0.7, 1.2), g.to(0.4, 0.9), g.to(0.8, 1.5));
        let col = if g.next() < 0.5 { ROCK } else { CHALK };
        self.chip(STONE, size, col, 0.0, 40.0);
    }
    /// The road itself.
    fn earth(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.y.y = (a.gh + 0.03).max(self.y.y - 0.1);
        self.aim(a, 1.1);
        self.b.y += self.r().powi(3) * (a.s * 0.4).min(4.0);
        if is_snow(a.surf) {
            return self.ice(0.028);
        }
        let dirt = self.dirt(a.surf);
        let g = &mut self.rng;
        let k = 0.004 + 0.038 * g.next().powi(3);
        if a.surf == 2 && g.next() < 0.4 {
            let size = k * Vec3::new(g.to(0.9, 1.5), 0.45, g.to(0.9, 1.5));
            self.chip(TURF, size, GRASS, 0.0, 12.0);
        } else if a.surf == 1 || a.surf == 0 && g.next() < 0.5 || a.surf == 6 {
            self.chip(STONE, k * Vec3::new(0.5, 0.35, 0.6), dirt, 0.0, 30.0);
        } else {
            self.chip(EARTH, k * Vec3::new(1.0, 0.7, 1.1), if a.surf == 2 { SOIL } else { dirt }, 0.0, 14.0);
        }
    }
    fn ice(&mut self, k: f32) {
        let g = &mut self.rng;
        let k = 0.003 + k * g.next().powf(3.2);
        let size = k * Vec3::new(1.0, g.to(0.7, 0.95), g.to(0.9, 1.15));
        self.chip(ICE, size, SNOW, 0.0, 8.0);
    }
    fn snow(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.aim(a, 1.2);
        self.ice(0.032);
    }
    fn straw(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.y.y += self.rng.to(-0.3, 0.4);
        self.aim(a, 1.0);
        let l = self.to(0.015, 0.1);
        self.chip(LEAF, Vec3::new(0.0016, 0.0012, l), STRAW, 0.4, 14.0);
    }
    fn steel(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.aim(a, 1.0);
        self.metal();
    }
    fn soft(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        self.aim(a, 1.0);
        let col = if self.r() < 0.5 { AMBER } else { SNOW };
        self.flake(PLASTIC, 0.004, 0.05, 0.0014, col, 0.6, 2.4);
    }
    fn glass(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        let g = &mut self.rng;
        if let Some([lo, hi]) = a.bounds {
            let t = g.next();
            let y = lo.y + (hi.y - lo.y) * t;
            let p = if hi.x - lo.x > 0.5 {
                // Windscreen and rear window lean inwards.
                let z = if a.zone == 1 { lo.z + (hi.z - lo.z) * t } else { hi.z + (lo.z - hi.z) * t };
                Vec3::new(g.to(lo.x, hi.x), y, z)
            } else {
                let x = if lo.x > 0.0 { hi.x + (lo.x - hi.x) * t } else { lo.x + (hi.x - lo.x) * t };
                Vec3::new(x, y, g.to(lo.z, hi.z))
            };
            self.y = self.pos + self.quat * p;
        } else {
            self.y = a.p + Vec3::new(g.to(-0.4, 0.4), g.to(-0.25, 0.25), g.to(-0.4, 0.4));
        }
        let (out, k) = (a.s * g.next().powf(2.4), g.to(0.62, 1.0));
        self.b = Vec3::new(
            self.m.x * k + a.n.x * out + g.to(-0.8, 0.8),
            self.m.y * 0.6 + a.n.y * out * 0.6 + g.to(-0.4, 1.5),
            self.m.z * k + a.n.z * out + g.to(-0.8, 0.8),
        );
        let d = if g.next() < 0.93 { g.to(0.0021, 0.0042) } else { g.to(0.006, 0.016) };
        let size = Vec3::new(d * g.to(0.7, 1.2), if d < 0.005 { d * 0.8 } else { 0.0026 }, d * g.to(0.8, 1.3));
        self.chip(GLASS, size, SHARDS, 0.0, 45.0);
    }
    fn glass_spot(&mut self, _: &mut Fx, s: &Stage, a: &At) {
        let m = self.m;
        let g = &mut self.rng;
        let (t, fast) = (g.to(0.3, 0.6) - 0.45, m.x.hypot(m.z));
        let len = g.to(0.35, 0.6) + fast * 0.05;
        let x = a.p.x + m.x * t + a.n.x * a.s * 0.12 + g.to(-0.35, 0.35);
        let z = a.p.z + m.z * t + a.n.z * a.s * 0.12 + g.to(-0.35, 0.35);
        let d = if fast > 1.0 { [m.x / fast * len, m.z / fast * len] } else { [len, 0.0] };
        let (w, k) = (g.to(0.3, 0.55), g.to(0.7, 1.0));
        let surf = s.ground(x as f64, z as f64).surf;
        if surf != 5 && surf != 7 {
            let k = k * if surf == 3 { 0.3 } else if surf == 2 { 0.6 } else { 1.0 };
            self.spot(s, Mark::Glass, x, z, d, w, k, SHARDS);
        }
    }
    fn lens(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        let g = &mut self.rng;
        self.y += self.left * g.to(-0.18, 0.18) + Vec3::Y * g.to(-0.08, 0.08);
        self.aim(a, 0.9);
        let g = &mut self.rng;
        let t = g.next();
        if t < 0.7 {
            let k = 0.003 + 0.022 * g.next().powf(2.5);
            let size = Vec3::new(k * g.to(0.5, 1.0), 0.0012, k * g.to(0.8, 1.7));
            self.chip(CLEAR, size, a.col, 0.8, 22.0);
        } else if t < 0.86 {
            self.flake(PLASTIC, 0.004, 0.04, 0.0014, BLACK, 0.6, 2.4);
        } else {
            let size = Vec3::new(g.to(0.005, 0.02), 8e-4, g.to(0.008, 0.03));
            self.chip(METAL, size, LENS, 1.0, 18.0);
        }
    }
    fn rubber(&mut self, _: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        let m = self.m;
        let g = &mut self.rng;
        let k = 0.01 + 0.11 * g.next().powi(2);
        self.y.y += g.to(-0.1, 0.2);
        self.b = Vec3::new(
            m.x * g.to(0.2, 1.1) + g.to(-3.0, 3.0),
            g.to(0.5, 5.5),
            m.z * g.to(0.2, 1.1) + g.to(-3.0, 3.0),
        );
        let size = Vec3::new(0.003 + k * 0.2, g.to(0.0015, 0.004), k);
        self.chip(RUBBER, size, TREAD, 1.6, 26.0);
    }
    /// A rag of tyre off a wheel that turns.
    fn rag(&mut self, p: Vec3, k: f32) {
        let m = self.m;
        let g = &mut self.rng;
        let l = (0.01 + 0.15 * g.next().powi(2)) * k;
        self.y = p + Vec3::new(g.to(-0.1, 0.1), 0.0, g.to(-0.1, 0.1));
        self.b = Vec3::new(
            m.x * g.to(0.1, 0.9) + g.to(-2.0, 2.0),
            g.to(0.8, 5.0),
            m.z * g.to(0.1, 0.9) + g.to(-2.0, 2.0),
        );
        let size = Vec3::new(0.003 + l * 0.2, g.to(0.002, 0.0045), l);
        self.chip(RUBBER, size, TREAD, 1.6, 26.0);
    }
    /// A splash of oil or water.
    fn fluid(&mut self, fx: &mut Fx, s: &Stage, a: &At) {
        self.start(a);
        let m = self.m;
        let g = &mut self.rng;
        let y = self.y + self.left * g.to(-0.3, 0.3);
        let k = g.to(0.3, 1.0);
        let v = Vec3::new(
            m.x * k + g.to(-2.0, 2.0) + a.n.x * 1.5,
            g.to(-0.5, 3.0),
            m.z * k + g.to(-2.0, 2.0) + a.n.z * 1.5,
        );
        let (r, l) = (g.to(0.0015, 0.005), g.to(0.4, 1.0));
        fx.streak(y, v, r, a.col, 0.75, l, 1.0, 0.0, 0.5);
        if g.next() < 0.1 {
            let (d, w) = (g.to(0.02, 0.07), g.to(0.7, 1.0));
            let (x, z) = (y.x + g.to(-0.8, 0.8), y.z + g.to(-0.8, 0.8));
            let col = if a.col == OIL { OIL_SPOT } else if self.snow { WET_SNOW } else { WET };
            self.spot(s, Mark::Drop, x, z, [d, 0.0], d * w, 0.85, col);
        }
    }
    fn steam(&mut self, fx: &mut Fx, _: &Stage, a: &At) {
        self.start(a);
        let m = self.m;
        let g = &mut self.rng;
        let y = self.y + self.left * g.to(-0.35, 0.35);
        let k = g.to(0.5, 0.9);
        let v = Vec3::new(m.x * k + g.to(-1.4, 1.4), g.to(0.6, 2.6), m.z * k + g.to(-1.4, 1.4));
        let (r, gr, l, al) = (g.to(0.12, 0.26), g.to(1.1, 2.4), g.to(1.6, 3.8), g.to(0.25, 0.5));
        let kind = (g.next() < 0.2).then_some(STEAM);
        fx.puff(y, v, r, gr, l, al, a.col, more(kind, 0.8, 1.6, 0.0, 0.7, y.y - 1.0, 0.05));
    }

    // ---- what happened ----

    fn later(&mut self, make: Make, n: f32, time: f32, wait: f32, at: &At, on: bool) {
        let n = (n + self.r()) as u32;
        if n < 1 {
            return;
        }
        let puff = [Wreck::shaken_dust as Make, Wreck::cloud, Wreck::steam].iter().any(|f| std::ptr::fn_addr_eq(*f, make));
        let job = Job { make, left: n, rate: n as f32 / time.max(0.001), want: 0.0, wait, puff, at: At { on, ..*at } };
        if self.jobs.len() < 72 {
            self.jobs.push(job);
        } else if let Some(j) = self.jobs.iter_mut().min_by_key(|j| j.left).filter(|j| j.left <= n) {
            *j = job;
        }
    }
    fn work(&mut self, fx: &mut Fx, s: &Stage, dt: f32) {
        let (mut chips, mut puffs) = (150u32, 44u32);
        let mut jobs = std::mem::take(&mut self.jobs);
        jobs.retain_mut(|j| {
            j.wait -= dt;
            if j.wait > 0.0 {
                return true;
            }
            j.want += j.rate * dt;
            let room = if j.puff { &mut puffs } else { &mut chips };
            let n = (j.want as u32).max((j.left == 1) as u32).min(j.left).min(*room);
            if n == 0 {
                return j.want <= j.left as f32 + 400.0;
            }
            *room -= n;
            j.want -= n as f32;
            j.left -= n;
            for _ in 0..n {
                (j.make)(self, fx, s, &j.at);
            }
            j.left > 0
        });
        self.jobs = jobs;
    }

    fn follow(&mut self, car: &Vehicle) {
        self.pos = f3(car.pos);
        self.quat = Quat::from_array(car.quat.map(|x| x as f32));
        self.still = f3(car.vel);
        (self.left, self.fwd) = (self.quat * Vec3::X, self.quat * Vec3::Z);
    }
    /// Shakes dirt and dust off the whole car.
    fn shake(&mut self, car: &Car, a: &At, k: f32, again: bool) {
        let a = At { local: Vec3::new(car.track_f as f32 / 2.0, 0.0, car.wheelbase as f32 / 2.0), ..*a };
        self.later(Wreck::shaken, if again { 26.0 * k } else { 14.0 + 80.0 * k }, 0.22, 0.01, &a, false);
        self.later(Wreck::shaken_dust, if again { 10.0 * k } else { 8.0 + 38.0 * k }, 0.18, 0.01, &a, false);
    }

    /// Returns whether this was something it knows.
    pub fn event(&mut self, fx: &mut Fx, s: &Stage, car: &Vehicle, e: &Event) -> bool {
        use EventKind as K;
        let (solid, surf, speed) = match e.kind {
            K::Hit { solid, speed, surf, .. } => (solid, surf, Some(speed)),
            K::Crunch { solid, speed, surf, .. } => (solid, surf, Some(speed)),
            K::Scrape { solid, speed, surf, .. } => (solid, surf, Some(speed)),
            K::Clank { solid, surf, .. } => (solid, surf, None),
            K::Drag { surf, .. } => (None, Some(surf), None),
            K::Glass { .. } | K::Fault { .. } | K::Part { .. } | K::Rattle { .. } | K::Puncture { .. } => (None, None, None),
            _ => return false,
        };
        self.follow(car);
        let g = s.ground(e.pos[0], e.pos[2]);
        let p = f3(e.pos);
        let spec = car.car;
        let (half, high) = (spec.body.l as f32 / 2.0, spec.body.h as f32);
        let w = self.quat.inverse() * (p - self.pos);
        self.m = self.still + f3(car.angvel).cross(p - self.pos);
        let mut u = At {
            p,
            n: f3(e.normal),
            local: w,
            on: false,
            s: speed.unwrap_or(e.strength * 16.0).min(38.0) as f32,
            zone: if w.z > half - 0.55 {
                0
            } else if w.z < 0.55 - half {
                1
            } else if w.y > high - 0.35 || w.y < 0.22 {
                3
            } else {
                2
            },
            slim: 0.0,
            surf: surf.filter(|_| solid.is_none()).unwrap_or(g.surf) as usize & 7,
            tree: None,
            pine: false,
            birch: false,
            col: SNOW,
            gh: g.h as f32,
            bounds: None,
            trunk: [0.0; 2],
        };
        let mut fixed = true;
        let stuff = solid.map(|i| {
            let o = &s.solids[i];
            fixed = o.mass == 0.0;
            let k = match o.kind {
                SolidKind::Prop(p) => Stuff::of(s.items[p].name),
                SolidKind::Rock => Stuff::Rock,
                SolidKind::Tree(_) => Stuff::Tree,
            };
            if let SolidKind::Tree(t) = o.kind {
                let name = s.trees.names[s.trees.kind[t] as usize];
                u.trunk = [o.x as f32, o.z as f32];
                u.slim = o.r as f32;
                (u.birch, u.pine) = (name.contains("birch"), name.contains("pine"));
                let crown = TREES.get(name).map_or(1.9, |d| d.c as f32 * s.trees.data[t][3]);
                u.tree = Some(Tree { r: o.r as f32, h: o.h as f32, y: o.y as f32, crown });
            } else if k == Stuff::Wood && o.r < 0.3 {
                u.slim = o.r as f32;
            }
            k
        });
        let k = e.strength.clamp(0.0, 1.0) as f32;
        let hard = stuff.is_some_and(Stuff::hard);
        match &e.kind {
            K::Hit { .. } => {
                let v = ((u.s - 1.0) / 20.0).clamp(0.0, 1.4);
                if u.s < 1.2 {
                    if let Some(t) = stuff {
                        self.later(t.make(), 3.0 * k, 0.02, 0.0, &u, false);
                    }
                    return true;
                }
                if let Some(t) = stuff {
                    self.later(Wreck::body, 3.0 + 95.0 * v, 0.07, 0.0, &u, true);
                    self.later(t.make(), if t == Stuff::Steel { 3.0 } else { 6.0 + 120.0 * v }, 0.08, 0.0, &u, false);
                    u.col = t.dust();
                    let dusty = if t == Stuff::Rock { 26.0 } else if t == Stuff::Snow || self.snow { 60.0 } else { 16.0 };
                    self.later(Wreck::cloud, 3.0 + dusty * v, 0.1, 0.0, &u, false);
                    if hard && !is_snow(u.surf) {
                        self.sparks_at(fx, &u, 10.0 + 70.0 * v, 4.0 + u.s * 0.5, 0.5);
                    }
                    if let Some(t) = u.tree {
                        if v > 0.15 && u.p.y < u.gh + 3.0 && fixed {
                            self.wound(&u, v.min(1.0));
                        }
                        if self.snow {
                            fx.shake(Vec3::new(u.trunk[0], t.y, u.trunk[1]), (v * 1.6).min(1.6));
                        } else {
                            self.later(Wreck::leaves, 16.0 + 330.0 * v, 1.1 + v, 0.05, &u, false);
                        }
                    }
                    if u.surf == 2 && v > 0.2 && t != Stuff::Snow {
                        let low = At { p: Vec3::new(u.p.x, u.gh + 0.05, u.p.z), ..u };
                        self.later(Wreck::earth, 40.0 * v, 0.1, 0.0, &low, false);
                    }
                } else {
                    self.later(Wreck::earth, 4.0 + 90.0 * v, 0.08, 0.0, &u, false);
                    u.col = self.ground_dust(u.surf);
                    self.later(Wreck::cloud, 3.0 + 26.0 * v * if u.surf == 6 { 0.3 } else { 1.0 }, 0.08, 0.0, &u, false);
                    self.sparks(fx, 30.0 * v * SPARKY[u.surf], u.p, Vec3::Y, 3.0 + u.s * 0.4, 0.8);
                    if v > 0.1 {
                        self.later(Wreck::body, 40.0 * v, 0.08, 0.0, &u, true);
                    }
                    if v > 0.15 && u.n.y > 0.5 {
                        let a = self.r() * TAU;
                        let (l, w) = (0.3 + 0.5 * v, self.to(0.7, 1.0));
                        let col = if is_snow(u.surf) { SNOW } else if u.surf == 2 { SOIL } else { self.dirt(u.surf) };
                        self.spot(s, Mark::Dirt, u.p.x, u.p.z, [a.cos() * l, a.sin() * l], l * w, 0.7, col);
                    }
                }
                if u.s > 2.6 {
                    self.shake(spec, &u, v, false);
                }
            }
            K::Crunch { dv, slide, .. } => {
                let v = dv.min(6.0) as f32;
                if v < 0.25 {
                    return true;
                }
                self.later(Wreck::body, 6.5 * v, 0.05, 0.0, &u, true);
                if let Some(t) = stuff {
                    self.later(t.make(), if t == Stuff::Steel { 0.4 } else { 4.5 } * v, 0.05, 0.0, &u, false);
                    u.col = t.dust();
                    self.later(Wreck::cloud, 1.2 * v, 0.05, 0.0, &u, false);
                    if u.tree.is_some() && !self.snow && v > 0.6 {
                        self.later(Wreck::leaves, 9.0 * v, 1.4, 0.1, &u, false);
                    }
                    if *slide > 3.0 && hard {
                        self.sparks_at(fx, &u, 4.0 + 3.0 * v, 3.5, 0.7);
                    }
                } else {
                    self.later(Wreck::earth, 4.0 * v, 0.05, 0.0, &u, false);
                }
                self.crunched += v;
                if self.crunched > 1.2 {
                    let k = (self.crunched / 7.0).min(1.0);
                    self.shake(spec, &u, k, true);
                    self.crunched = 0.0;
                }
            }
            K::Scrape { steel, .. } => self.scrape(fx, s, u, stuff, k, *steel, true),
            K::Drag { name, v, sheet, .. } => {
                u.s = v.min(30.0) as f32;
                let steel = !["plastic", "glass", "rubber", "carbon"].iter().any(|w| sheet.contains(w));
                self.scrape(fx, s, u, None, (*v as f32 / 18.0).clamp(0.1, 1.0), steel, false);
                if self.drag.0 != *name || self.clock - self.drag.1 > 0.3 {
                    self.dragged.on = false;
                }
                self.drag = (name, self.clock);
                self.dragged = self.groove(s, self.dragged, u.surf, u.p.x, u.p.z, 0.05, 0.7);
            }
            K::Glass { name, shattered, area } => self.window(fx, s, u, spec, name, *shattered, *area as f32, k),
            K::Fault { id, level } => self.fault(s, u, car, *id, *level),
            K::Part { hanging, size, .. } => {
                u.s = 2.0;
                let size = *size as f32;
                if !hanging || self.r() < 0.5 {
                    self.later(Wreck::body, if *hanging { 5.0 } else { 12.0 + 14.0 * size.min(1.0) }, 0.05, 0.0, &u, false);
                    let a = At { local: Vec3::new(spec.track_f as f32 / 2.0, 0.0, spec.wheelbase as f32 / 2.0), ..u };
                    self.later(Wreck::shaken, 4.0 + 6.0 * size, 0.08, 0.0, &a, false);
                }
            }
            K::Clank { v, mass, sheet, .. } => {
                let v = *v as f32;
                let k = (v / 9.0).min(1.0) * (0.3 + *mass as f32 / 14.0).min(1.5);
                u.s = v * 0.5;
                self.m *= 0.3;
                u.col = stuff.map_or(self.ground_dust(u.surf), Stuff::dust);
                if k > 0.1 {
                    self.later(Wreck::cloud, 10.0 * k, 0.04, 0.0, &u, false);
                    self.later(stuff.map_or(Wreck::earth as Make, Stuff::make), 14.0 * k, 0.04, 0.0, &u, false);
                    if !matches!(*sheet, "plastic" | "glass" | "rubber") && (hard || SPARKY[u.surf] > 0.5) {
                        let dir = Vec3::new(u.n.x, 1.0, u.n.z);
                        self.sparks(fx, 14.0 * k, u.p, dir, v * 0.4, 0.6);
                    }
                }
            }
            K::Rattle { .. } => {
                if self.r() < 0.3 {
                    u.s = 1.0;
                    self.later(Wreck::body, 1.2, 0.02, 0.0, &u, false);
                }
            }
            K::Puncture { .. } => {
                u.s = 3.0;
                self.later(Wreck::rubber, 16.0, 0.12, 0.0, &u, false);
                u.col = if self.snow { SNOW } else { self.dust(u.surf) };
                self.later(Wreck::cloud, 9.0, 0.05, 0.0, &u, false);
            }
            _ => {}
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn scrape(&mut self, fx: &mut Fx, s: &Stage, mut u: At, stuff: Option<Stuff>, k: f32, steel: bool, body: bool) {
        let v = self.m.x.hypot(self.m.z).min(40.0);
        if v < 1.0 {
            return;
        }
        u.s = (v * 0.22).max(1.5);
        let body = body as u8 as f32;
        if let Some(t) = stuff {
            if t.hard() && steel {
                self.sparks_at(fx, &u, (8.0 + 40.0 * k) * (v / 9.0).min(1.0), 2.0 + v * 0.16, 0.75);
            } else {
                self.later(t.make(), 2.0 + 10.0 * k, 0.06, 0.0, &u, false);
            }
            self.later(Wreck::body, (1.0 + 7.0 * k) * body, 0.06, 0.0, &u, true);
            if self.r() < 0.6 {
                u.col = t.dust();
                self.later(Wreck::cloud, 1.0 + 2.5 * k, 0.06, 0.0, &u, false);
            }
            return;
        }
        if steel {
            let n = (9.0 + 50.0 * k) * SPARKY[u.surf] * (v / 8.0).min(1.0);
            self.sparks(fx, n, Vec3::new(u.p.x, u.gh + 0.02, u.p.z), Vec3::Y * 0.3, 1.5 + v * 0.13, 0.8);
        }
        u.p.y = u.p.y.min(u.gh + 0.2).max(u.gh + 0.04);
        self.m *= 0.75;
        if u.surf != 6 {
            self.later(Wreck::earth, (2.0 + 16.0 * k) * (v / 7.0).min(1.0), 0.06, 0.0, &u, false);
            u.col = self.ground_dust(u.surf);
            self.later(Wreck::cloud, (1.2 + 5.0 * k) * if u.surf == 2 { 0.4 } else { 1.0 }, 0.06, 0.0, &u, false);
        } else if self.r() < 0.2 {
            u.col = TYRE_SMOKE;
            self.later(Wreck::cloud, 1.0, 0.03, 0.0, &u, false);
        }
        if body > 0.0 {
            if self.r() < 0.5 {
                self.later(Wreck::body, 3.0 * k + 0.5, 0.06, 0.0, &u, false);
            }
            if u.n.y > 0.5 {
                self.scratch = self.groove(s, self.scratch, u.surf, u.p.x, u.p.z, 0.05 + 0.1 * k, 0.45 + 0.4 * k);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn window(&mut self, fx: &mut Fx, _s: &Stage, mut u: At, car: &Car, name: &str, shattered: bool, area: f32, k: f32) {
        let side = if name.ends_with("_L") {
            1.0
        } else if name.contains("_door_") || name.ends_with("_R") {
            -1.0
        } else {
            0.0
        };
        let along = if name.contains("wind") { 1.0 } else if name.contains("rear") { -1.0 } else { 0.0 };
        u.zone = (along < 0.0) as u8;
        let out = self.left * side + self.fwd * along;
        u.n = Vec3::new(out.x, 0.3, out.z);
        if let Some(b) = structure(&car.id).parts.get(name).map(|p| [f3(p.bounds.min), f3(p.bounds.max)]) {
            u.bounds = Some(b);
            let mut c = (b[0] + b[1]) / 2.0;
            if side == 0.0 {
                c.x = 0.0;
            }
            u.p = self.world(c);
        }
        let m = self.m;
        if !shattered {
            u.s = 1.2;
            self.later(Wreck::glass, 26.0 + 30.0 * area, 0.06, 0.0, &u, false);
            for _ in 0..5 {
                let g = &mut self.rng;
                let p = u.p + self.left * g.to(-0.5, 0.5) + Vec3::Y * g.to(-0.15, 0.15);
                let v = Vec3::new(m.x * 0.9 + g.to(-0.6, 0.6), g.to(0.0, 0.6), m.z * 0.9 + g.to(-0.6, 0.6));
                let (gr, l) = (g.to(0.3, 0.7), g.to(0.5, 1.2));
                fx.puff(p, v, 0.07, gr, l, 0.1, STEAMY, more(None, -0.6, 2.0, 0.0, 0.4, u.gh, 0.03));
            }
            return;
        }
        u.s = 1.5 + 3.0 * k;
        self.later(Wreck::glass, 160.0 + 620.0 * area.min(1.1), 0.045, 0.0, &u, false);
        self.later(Wreck::glass_spot, 5.0 + 5.0 * area, 0.3, 0.4, &u, false);
        for _ in 0..6 {
            let g = &mut self.rng;
            let p = u.p + Vec3::new(g.to(-0.3, 0.3), g.to(-0.2, 0.2), g.to(-0.3, 0.3));
            let v = Vec3::new(m.x * 0.8 + g.to(-1.0, 1.0), g.to(-0.3, 0.6), m.z * 0.8 + g.to(-1.0, 1.0));
            let (gr, l) = (g.to(0.4, 0.9), g.to(0.5, 1.3));
            fx.puff(p, v, 0.1, gr, l, 0.09, STEAMY, more(None, -0.8, 2.2, 0.0, 0.4, u.gh, 0.03));
        }
    }

    fn fault(&mut self, _s: &Stage, mut u: At, car: &Vehicle, id: Fault, level: u8) {
        let name = match id {
            Fault::Part(i) => faults::name(i),
            _ => return,
        };
        u.n = Vec3::Y;
        u.s = (self.still.length() * 0.5).clamp(2.0, 14.0);
        let mut at_part = |w: &Wreck| {
            let Some(p) = structure(&car.car.id).parts.get(&name) else { return false };
            u.local = (f3(p.bounds.min) + f3(p.bounds.max)) / 2.0;
            u.p = w.world(u.local);
            true
        };
        let put = |w: &mut Wreck, make: Make, n, time, wait, u: &At| w.later(make, n, time, wait, u, true);
        if let Some(l) = name.strip_prefix("lamp_") {
            let Some(i) = ["HL", "HR", "TL", "TR"].iter().position(|x| *x == l) else { return };
            if self.lenses[i] <= 0.0 || !at_part(self) {
                return;
            }
            let k = self.lenses[i].min(if level >= 2 { 1.0 } else { 0.35 });
            self.lenses[i] -= k;
            let d = self.fwd * if i < 2 { 1.0 } else { -1.0 };
            u.n = Vec3::new(d.x, 0.1, d.z);
            u.zone = (i > 1) as u8;
            u.col = if i < 2 { LENS } else { TAIL };
            put(self, Wreck::lens, 62.0 * k, 0.05, 0.0, &u);
            if i > 1 {
                u.col = AMBER;
                put(self, Wreck::lens, 14.0 * k, 0.05, 0.0, &u);
            }
        } else if name == "radiator" && level >= 2 {
            if at_part(self) {
                (u.n.x, u.n.z) = (self.fwd.x, self.fwd.z);
                u.col = if self.snow { WET_SNOW } else { COOLANT };
                put(self, Wreck::fluid, 90.0, 0.3, 0.02, &u);
                u.col = STEAMY;
                put(self, Wreck::steam, 26.0, 0.5, 0.06, &u);
            }
        } else if (name == "engine" || name == "gearbox") && level >= 3 {
            if at_part(self) {
                u.col = OIL;
                put(self, Wreck::fluid, 70.0, 0.35, 0.02, &u);
                u.col = BLUE_SMOKE;
                put(self, Wreck::steam, 14.0, 0.6, 0.05, &u);
            }
        } else if name == "fuel_cell" && level >= 2 {
            if at_part(self) {
                u.col = COOLANT;
                put(self, Wreck::fluid, 40.0, 0.3, 0.0, &u);
            }
        } else if name.starts_with("tyre_") && level >= 3 {
            let w = ["FL", "FR", "RL", "RR"].iter().position(|x| name.ends_with(x)).unwrap_or(0);
            u.p = f3(car.wheels[w].pos) + Vec3::Y * 0.2;
            self.later(Wreck::rubber, 34.0, 0.3, 0.0, &u, false);
        } else if name == "exhaust" && level >= 2 && at_part(self) {
            u.col = RUST;
            put(self, Wreck::steel, 6.0, 0.05, 0.0, &u);
        }
    }

    // ---- leaks and smoke ----

    pub fn update(&mut self, fx: &mut Fx, s: &Stage, car: &Vehicle, dt: f32) {
        let dt = dt.min(0.05);
        if dt <= 0.001 {
            return;
        }
        self.follow(car);
        self.m = self.still;
        self.work(fx, s, dt);
        let d = car.damage();
        if d.clean(car) {
            // Mended: whatever dripped has stopped.
            if self.lenses != [1.0; 4] {
                self.mended();
            }
        } else {
            self.leaks(fx, s, car, dt);
        }
        self.move_chips(s, dt);
    }

    fn leaks(&mut self, fx: &mut Fx, s: &Stage, car: &Vehicle, dt: f32) {
        let list = outlets(car);
        let (c, left, fwd) = (self.still, self.left, self.fwd);
        let speed = car.speed as f32;
        let b = (speed / 24.0).min(1.0);
        for (i, o) in list.iter().enumerate().take(40) {
            let (at, k) = (self.world(o.p), o.k);
            match o.kind {
                Leak::Steam | Leak::OilSmoke | Leak::Smoke => {
                    let wide = o.r > 0.1;
                    self.more[i] += dt
                        * match o.kind {
                            Leak::Steam => (if wide { 14.0 + 50.0 * k } else { 10.0 * k }) * (1.0 + 1.2 * b),
                            Leak::OilSmoke => (10.0 + 52.0 * k) * (1.0 + 1.8 * b),
                            _ => 12.0 + 38.0 * k,
                        };
                    while self.more[i] > 1.0 {
                        self.more[i] -= 1.0;
                        let g = &mut self.rng;
                        let back = c * g.next() * dt;
                        let kind = |p: f32, g: &mut Rng| (g.next() < p).then_some(STEAM);
                        match o.kind {
                            Leak::Steam => {
                                let (x, z) = (g.to(-1.0, 1.0) * o.r, if wide { g.to(-0.05, 0.4) } else { 0.0 });
                                let w = g.to(0.76, 0.985);
                                let p = at + flat(left * x + fwd * z - back) + Vec3::Y * g.to(-0.1, 0.12);
                                let v = Vec3::new(
                                    c.x * w + g.to(-0.45, 0.45) + fwd.x * g.to(0.0, 0.8) * (1.0 - b),
                                    g.to(0.5, 1.5) + 1.3 * k * g.next() + 1.7 * b,
                                    c.z * w + g.to(-0.45, 0.45) + fwd.z * g.to(0.0, 0.8) * (1.0 - b),
                                );
                                let r = g.to(0.07, 0.15) * (1.0 + 0.9 * b);
                                let gr = g.to(0.75, 1.5) + 0.7 * k;
                                let l = g.to(1.5, 2.6) + 2.2 * k * (1.0 - 0.5 * b);
                                let al = (0.1 + 0.4 * k) * g.to(0.6, 1.2);
                                let (kd, drag) = (kind(0.22, g), 1.1 + 0.5 * g.next());
                                let m = more(kd, 0.95, drag, 0.0, 0.6, at.y - 1.2, 0.1 - 0.07 * b);
                                fx.puff(p, v, r, gr, l, al, STEAMY, m);
                            }
                            Leak::OilSmoke => {
                                let (x, w) = (g.to(-1.0, 1.0) * o.r, g.to(0.7, 0.95));
                                let p = at + flat(left * x - back) + Vec3::Y * g.to(0.0, 0.15);
                                let v = Vec3::new(
                                    c.x * w + g.to(-0.35, 0.35),
                                    g.to(0.4, 1.2) * (1.0 - 0.6 * b),
                                    c.z * w + g.to(-0.35, 0.35),
                                );
                                let (r, gr, l) = (g.to(0.08, 0.15) * (1.0 + b), g.to(0.7, 1.5), g.to(2.5, 5.5));
                                let al = (0.14 + 0.5 * k) * g.to(0.6, 1.2);
                                let m = more(kind(0.4, g), 0.55, 1.3, 0.0, 0.6, at.y - 1.2, 0.12 - 0.08 * b);
                                fx.puff(p, v, r, gr, l, al, BLUE_SMOKE, m);
                            }
                            _ => {
                                let (x, w) = (g.to(-1.2, 1.2) * o.r, g.to(0.7, 0.95));
                                let p = at + flat(left * x - back) + Vec3::Y * g.to(0.0, 0.15);
                                let v = Vec3::new(c.x * w + g.to(-0.3, 0.3), g.to(0.7, 1.7), c.z * w + g.to(-0.3, 0.3));
                                let (r, gr, l) = (g.to(0.09, 0.17), g.to(1.0, 2.1), g.to(3.5, 7.0));
                                let al = (0.16 + 0.44 * k) * g.to(0.6, 1.2);
                                let m = more(kind(0.25, g), 0.75, 1.2, 0.0, 0.6, at.y - 1.2, 0.1);
                                fx.puff(p, v, r, gr, l, al, SOOT, m);
                            }
                        }
                    }
                }
                Leak::TyreSmoke => {
                    let turn = (car.wheels[o.wheel].omega.abs() * 0.32) as f32;
                    if turn < 1.5 {
                        continue;
                    }
                    let t = (turn / 14.0).min(1.0);
                    self.more[i] += dt * (10.0 + 60.0 * k) * t;
                    while self.more[i] > 1.0 {
                        self.more[i] -= 1.0;
                        let g = &mut self.rng;
                        let w = g.to(0.55, 0.97);
                        let p = at + Vec3::new(g.to(-0.1, 0.1), g.to(-0.15, 0.1), g.to(-0.1, 0.1));
                        let v = Vec3::new(c.x * w + g.to(-0.4, 0.4), g.to(0.2, 1.2), c.z * w + g.to(-0.4, 0.4));
                        let (r, gr, l) = (g.to(0.09, 0.17) * (1.0 + 0.5 * b), g.to(0.6, 1.4), g.to(1.4, 3.2));
                        let al = (0.12 + 0.34 * k) * t * g.to(0.6, 1.2);
                        fx.puff(p, v, r, gr, l, al, TYRE_SMOKE, more(None, 0.3, 1.6, 0.0, 0.5, at.y - 0.8, 0.04));
                        if self.r() < 0.05 {
                            self.rag(at, 0.35);
                        }
                    }
                }
                Leak::Coolant | Leak::Fuel | Leak::Oil | Leak::BrakeFluid => {
                    let oil = o.kind == Leak::Oil;
                    let gh = s.ground(at.x as f64, at.z as f64).h as f32;
                    let col = match o.kind {
                        Leak::Oil => OIL_SPOT,
                        Leak::Coolant if self.snow => WET_SNOW,
                        Leak::Coolant => WET,
                        _ => DAMP,
                    };
                    let rate = if oil { 11.0 } else if o.kind == Leak::Coolant { 26.0 } else { 9.0 } * k;
                    if self.r() < dt * rate * 1.6 {
                        for _ in 0..2 {
                            let g = &mut self.rng;
                            let p = at + Vec3::new(g.to(-0.08, 0.08), -0.02, g.to(-0.08, 0.08));
                            let v = Vec3::new(c.x * 0.97, g.to(-1.2, 0.0), c.z * 0.97);
                            let r = g.to(0.0014, 0.0034);
                            fx.streak(p, v, r, if oil { OIL } else { COOLANT }, 0.8, 0.5, 1.0, 0.0, 0.1);
                        }
                    }
                    if at.y - gh < 0.9 {
                        self.drip(s, oil, at, dt, rate, col, speed, i);
                    }
                }
                Leak::Sparks => self.rim(fx, s, o, at, dt, speed, i),
            }
        }
        let f = &car.damage().faults;
        for i in 0..4 {
            let w = &car.wheels[i];
            let sh = f.shred[i] as f32;
            if !w.punctured || w.lost || sh <= 0.08 || sh >= 1.0 {
                continue;
            }
            let turn = (w.omega.abs() * 0.32) as f32;
            if turn > 4.0 && self.r() < dt * (12.0 + 50.0 * sh) * (turn / 15.0).min(1.0) {
                let p = f3(w.pos);
                if self.r() < 0.5 {
                    self.rag(p + Vec3::Y * 0.12, 1.0);
                }
                let g = &mut self.rng;
                let v = Vec3::new(
                    c.x * g.to(0.3, 0.8) + g.to(-0.5, 0.5),
                    g.to(0.2, 1.0),
                    c.z * g.to(0.3, 0.8) + g.to(-0.5, 0.5),
                );
                let (r, gr, l, al) = (g.to(0.12, 0.22), g.to(0.6, 1.3), g.to(1.2, 2.8), g.to(0.12, 0.3));
                fx.puff(p + Vec3::Y * 0.17, v, r, gr, l, al, TYRE_SMOKE, more(None, 0.25, 1.8, 0.0, 0.5, p.y - 0.3, 0.05));
            }
        }
    }

    /// Drops along the road, or a growing puddle under a standing car.
    #[allow(clippy::too_many_arguments)]
    fn drip(&mut self, s: &Stage, oil: bool, at: Vec3, dt: f32, rate: f32, col: Vec3, speed: f32, i: usize) {
        let size: f32 = if oil { 0.028 } else { 0.034 };
        let g = &mut self.rng;
        let (x, z) = (at.x + g.to(-0.02, 0.02), at.z);
        let mut u = self.puddles[oil as usize];
        if speed < 0.4 {
            let old = u.i.filter(|_| (u.x - x).hypot(u.z - z) <= 0.5);
            let i = match old {
                Some(i) => i,
                None => {
                    let i = self.spot(s, Mark::Drop, x, z, [0.03, 0.0], 0.03, 0.8, col);
                    u = Puddle { i: Some(i), x, z, r: 0.03, seed: self.r(), t: 0.0 };
                    i
                }
            };
            u.r = (size * 22.0).min(u.r + dt * rate * 0.0032 / (0.15 + u.r));
            u.t -= dt;
            if u.t < 0.0 {
                u.t = 0.12;
                self.put_spot(s, i, Mark::Wet, u.x, u.z, [u.r, 0.0], u.r * 0.8, 0.9, col, u.seed);
            }
            self.puddles[oil as usize] = u;
            return;
        }
        self.puddles[oil as usize].i = None;
        self.more[i] += dt * (rate * 1.4).min(6.0 + speed * 2.0);
        while self.more[i] > 1.0 {
            self.more[i] -= 1.0;
            let c = self.still;
            let g = &mut self.rng;
            let (back, r) = (g.next() * dt, size * g.to(0.45, 1.3));
            let long = (speed * 0.02).min(0.8) * g.to(0.4, 1.3);
            let off = 0.07 * (1.0 + speed * 0.04);
            let (x, z) = (x - c.x * back + g.to(-off, off), z - c.z * back + g.to(-off, off));
            if long > r * 1.5 {
                let d = flat(c).normalize_or(Vec3::X) * (r + long);
                let (kind, k) = (if g.next() < 0.5 { Mark::Trail } else { Mark::Drop }, g.to(0.6, 0.95));
                self.spot(s, kind, x, z, [d.x, d.z], r * 0.8, k, col);
            } else {
                let (w, k) = (r * g.to(0.7, 1.0), g.to(0.65, 0.95));
                self.spot(s, Mark::Drop, x, z, [r, 0.0], w, k, col);
            }
        }
    }

    /// A bare rim or hub ploughing the road.
    #[allow(clippy::too_many_arguments)]
    fn rim(&mut self, fx: &mut Fx, s: &Stage, o: &Outlet, at: Vec3, dt: f32, speed: f32, i: usize) {
        let g = s.ground(at.x as f64, at.z as f64);
        let (gh, surf) = (g.h as f32, g.surf as usize & 7);
        if speed < 0.8 || at.y - gh > 0.16 {
            self.rims[o.wheel].on = false;
            return;
        }
        let (k, fast) = (o.k, (speed / 14.0).min(1.0));
        self.rims[o.wheel] = self.groove(s, self.rims[o.wheel], surf, at.x, at.z, 0.05 + 0.04 * k, 0.9);
        if SPARKY[surf] > 0.0 {
            self.more[i] += dt * 260.0 * k * fast * SPARKY[surf];
            let n = self.more[i].floor();
            self.more[i] -= n;
            let dir = Vec3::new(-self.fwd.x * 0.3, 0.3, -self.fwd.z * 0.3);
            self.sparks(fx, n, Vec3::new(at.x, gh + 0.015, at.z), dir, 2.0 + speed * 0.2, 0.8);
        }
        if surf == 6 {
            return;
        }
        let n = dt * 200.0 * k * fast;
        let hard = (speed * 0.3).max(1.5);
        for _ in 0..(n + self.r()) as u32 {
            self.plough(fx, at, gh, surf, hard);
        }
    }
    fn plough(&mut self, fx: &mut Fx, at: Vec3, gh: f32, surf: usize, hard: f32) {
        let snow = is_snow(surf);
        let (dust, dirt, m) = (self.dust(surf), self.dirt(surf), self.m);
        let g = &mut self.rng;
        let y = Vec3::new(at.x + g.to(-0.06, 0.06), gh + 0.04, at.z + g.to(-0.06, 0.06));
        let k = g.to(0.15, 0.8);
        let b = Vec3::new(
            m.x * k + g.to(-2.0, 2.0),
            g.to(0.6, 1.8) + hard * 0.75 * g.next() * g.next(),
            m.z * k + g.to(-2.0, 2.0),
        );
        if g.next() < 0.45 {
            let v = Vec3::new(
                m.x * g.to(0.1, 0.6) + g.to(-1.1, 1.1),
                g.to(0.3, 1.9),
                m.z * g.to(0.1, 0.6) + g.to(-1.1, 1.1),
            );
            let (r, gr) = (g.to(0.18, 0.36), g.to(0.9, 2.2));
            let l = if snow { g.to(1.4, 3.0) } else { g.to(2.5, 5.0) };
            let al = g.to(0.26, 0.58) * if surf == 2 { 0.4 } else { 1.0 };
            let p = Vec3::new(at.x, gh + 0.1, at.z);
            let m = more(None, if snow { -0.6 } else { 0.0 }, 2.0, 0.0, 0.5, gh, 0.06);
            fx.puff(p, v, r, gr, l, al, if snow { SNOW } else { dust }, m);
        }
        (self.y, self.b) = (y, b);
        if g.next() < 0.6 {
            let v = b * Vec3::new(g.to(0.8, 1.4), g.to(0.8, 1.7), 1.0);
            let (r, l) = (g.to(0.002, 0.006), g.to(0.3, 0.8));
            fx.streak(y, v, r, if snow { SNOW } else { dirt }, 0.9, l, if snow { 0.4 } else { 0.05 }, 0.0, 0.8);
        } else if snow {
            self.ice(0.022);
        } else {
            let k = 0.003 + 0.016 * g.next().powi(3);
            let (kind, col) = if surf == 2 { (EARTH, SOIL) } else { (STONE, dirt) };
            self.chip(kind, k * Vec3::new(1.0, 0.7, 1.2), col, 0.0, 24.0);
        }
    }
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Everything that leaks, smokes or sparks now, in car axes.
fn outlets(car: &Vehicle) -> Vec<Outlet> {
    let d = car.damage();
    let (f, spec) = (&d.faults, car.car);
    let st = structure(&spec.id);
    let h = &f.h;
    let bounds = |n: &str| st.parts.get(n).map(|p| &p.bounds);
    let half = spec.body.l / 2.0;
    let nose = bounds("bumper_F").map_or(half, |b| b.max[2]);
    let tail = bounds("bumper_R").map_or(-half, |b| b.min[2]);
    let axle = spec.wheelbase / 2.0;
    let place = |n: &str, x: f64, y: f64, z: f64, r: f64| -> Bounds {
        bounds(n).map_or(Bounds { min: [x - r, y - 0.15, z - 0.15], max: [x + r, y + 0.15, z + 0.15] }, |b| Bounds {
            min: b.min,
            max: b.max,
        })
    };
    let mid = |b: &Bounds, i: usize| (b.min[i] + b.max[i]) / 2.0;
    let half_x = |b: &Bounds| (b.max[0] - b.min[0]) / 2.0;
    // Things move back as the ends of the car are crushed.
    let crush = d.frame.zone_crush;
    let p = f64::max(0.35, 1.0 - crush[0] / f64::max(0.6, nose - 0.9));
    let g = f64::max(0.35, 1.0 - crush[1] / f64::max(0.6, -tail - 0.9));
    let front = |z: f64| if z > 0.9 { 0.9 + (z - 0.9) * p } else { z };
    let rear = |z: f64| if z < -0.9 { -0.9 + (z + 0.9) * g } else { z };
    let mut out: Vec<Outlet> = vec![];
    let mut add = |kind, k: f32, x: f64, y: f64, z: f64, r: f64, wheel| {
        if k > 0.01 {
            out.push(Outlet { kind, k: k.min(1.0), p: f3([x, y, z]), r: r as f32, wheel });
        }
    };
    let runs = f.dead.is_none() && f.stall_t <= 0.0;
    let (t, c) = (f.temp, f.coolant as f32);
    let rad = h[faults::RADIATOR];
    let w = place("radiator", 0.0, 0.46, nose - 0.25, 0.4);
    let steam = if t > 60.0 {
        let a = part(rad, 0.05, 0.55) * (0.25 + 0.75 * part(t, 70.0, 108.0)) * (c * 2.6 + 0.04).min(1.0) * part(t, 60.0, 78.0);
        let b = 0.75 * part(t, 114.0, 132.0) * (c * 3.0).min(1.0);
        a.max(b).max(if c < 0.05 && t > 100.0 { 0.1 } else { 0.0 })
    } else {
        0.0
    };
    add(Leak::Steam, steam, mid(&w, 0), w.max[1] - 0.04, front(mid(&w, 2)) - 0.03, half_x(&w), 0);
    if steam > 0.01 {
        let b = place("bonnet", 0.0, 0.86, axle, 0.6);
        let z = front(b.min[2] + (b.max[2] - b.min[2]) * 0.4);
        add(Leak::Steam, steam.min(1.0) * 0.7, 0.0, b.max[1] - 0.03, z, half_x(&b) * 0.7, 0);
    }
    let ex = place("exhaust", -0.35, 0.33, tail + 0.1, 0.04);
    let (ex_x, ex_y, ex_z) = (mid(&ex, 0), mid(&ex, 1), rear(ex.min[2]));
    if f.gasket > 0.15 && runs {
        add(Leak::Steam, 0.5 * part(f.gasket, 0.1, 0.8) * (c * 4.0 + 0.1).min(1.0), ex_x, ex_y, ex_z, 0.04, 0);
    }
    if c > 0.0 {
        let k = ((rad * rad * 1.5) as f32 + part(rad, 0.05, 0.3) * 0.15).min(1.0) * (c * 3.0 + 0.1).min(1.0);
        add(Leak::Coolant, k, mid(&w, 0) + half_x(&w) * 0.3, w.min[1], front(mid(&w, 2)), half_x(&w) * 0.6, 0);
    }
    let e = place("engine", 0.0, 0.5, axle + 0.1, 0.28);
    let (eh, ez, er) = (h[faults::ENGINE], front(mid(&e, 2)), half_x(&e));
    if eh > 0.25 && f.oil > 0.0 {
        let k = ((eh - 0.15) * 1.25).min(1.0) * (f.oil * 4.0).min(1.0);
        add(Leak::Oil, k as f32, mid(&e, 0), e.min[1], ez, er * 0.6, 0);
    }
    let gh = h[faults::GEARBOX];
    if gh > 0.3 && f.gear_oil > 0.0 {
        let b = place("gearbox", 0.2, 0.4, axle, 0.2);
        let k = gh * 0.6 * (f.gear_oil * 4.0).min(1.0);
        add(Leak::Oil, k as f32, mid(&b, 0), b.min[1], front(mid(&b, 2)), 0.08, 0);
    }
    if h[faults::DIFF_R] > 0.5 {
        let b = place("diff_R", 0.0, 0.33, -axle, 0.15);
        add(Leak::Oil, 0.3 * h[faults::DIFF_R] as f32, mid(&b, 0), b.min[1], rear(mid(&b, 2)), 0.06, 0);
    }
    let warm = part(t, 60.0, 100.0);
    if f.dead.is_some_and(|d| d != Dead::Fuel) {
        add(Leak::Smoke, (0.35 + 0.65 * part(t, 80.0, 150.0)) * warm, mid(&e, 0), e.max[1], ez, er, 0);
        add(Leak::OilSmoke, 0.2 * warm, mid(&e, 0), e.max[1], ez + 0.1, er, 0);
    } else {
        let k = part(f.bearing, 0.15, 0.9).max(part(eh, 0.35, 0.9) * 0.8).max(part(t, 126.0, 150.0) * 0.6);
        add(Leak::OilSmoke, k * warm * if runs { 1.0 } else { 0.5 }, mid(&e, 0), e.max[1], ez, er, 0);
    }
    if runs && f.bearing > 0.3 {
        add(Leak::OilSmoke, f.bearing as f32, ex_x, ex_y, ex_z, 0.04, 0);
    }
    let tank = h[faults::FUEL_CELL];
    if tank > 0.3 && f.fuel > 0.0 {
        let b = place("fuel_cell", 0.0, 0.48, tail + 0.45, 0.36);
        let k = ((tank - 0.2) * 1.2).min(1.0) as f32;
        add(Leak::Fuel, k, mid(&b, 0), b.min[1], rear(mid(&b, 2)), half_x(&b) * 0.5, 0);
    }
    for i in 0..4 {
        let s = &st.susp[["FL", "FR", "RL", "RR"][i]];
        let r = spec.wheel.radius;
        let z = if i < 2 { front(s.hub[2]) } else { rear(s.hub[2]) };
        let side = if i & 1 == 1 { -1.0 } else { 1.0 };
        if h[faults::at(faults::BRAKE, i)] > 0.7 && car.effects.fluid > 0.47 {
            add(Leak::BrakeFluid, 0.5, s.ball[0], s.ball[1], z, 0.03, i);
        }
        let (lost, rub) = (car.effects.lost[i], car.effects.rub[i]);
        if !lost && rub > 0.02 {
            add(Leak::TyreSmoke, (rub * 1.3).min(1.0) as f32, s.hub[0] + side * 0.12, r * 1.75, z - r * 0.55, 0.08, i);
        }
        if lost {
            add(Leak::Sparks, 1.0, s.ball[0], 0.02, z, 0.05, i);
        } else if car.wheels[i].punctured && f.shred[i] > 0.55 {
            add(Leak::Sparks, part(f.shred[i], 0.5, 1.0), s.hub[0], 0.02, z, 0.08, i);
        }
    }
    out
}

/// A six-sided chip: position, and whether it is the back or a side with the number of its corner.
pub fn chip() -> Vec<[f32; 5]> {
    let mut out = vec![];
    let mut add = |g: i32, y: f32, back: f32| {
        let a = g as f32 * std::f32::consts::FRAC_PI_3;
        let (x, z) = if g < 0 { (0.0, 0.0) } else { (a.cos(), a.sin()) };
        out.push([x, y, z, back, if g < 0 { 6.0 } else { (g % 6) as f32 }]);
    };
    for g in 0..6 {
        for (g, y, b) in [
            (-1, 1.0, 0.0), (g + 1, 1.0, 0.0), (g, 1.0, 0.0), (-1, -1.0, 1.0), (g, -1.0, 1.0), (g + 1, -1.0, 1.0),
            (g, -1.0, 2.0), (g, 1.0, 2.0), (g + 1, 1.0, 2.0), (g, -1.0, 2.0), (g + 1, 1.0, 2.0), (g + 1, -1.0, 2.0),
        ] {
            add(g, y, b);
        }
    }
    out
}
