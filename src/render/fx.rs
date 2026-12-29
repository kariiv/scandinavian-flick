//! Dust, spray, stones, tyre marks, weather and flames.
use crate::stage::soil::{blend, pure, Mix};
use super::tex::{self, Img};
use crate::stage::{pools::FILM, Stage};
use crate::vehicle::{Event, EventKind, Vehicle};
use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

const PUFFS: usize = 2600;
const STREAKS: usize = 1800;
const BITS: usize = 700;
/// Tyre mark segments kept per wheel, and points across one.
pub const ROWS: usize = 1100;
const ACROSS: usize = 7;
pub const SEGMENT: usize = ACROSS * 2;
const FLAMES: usize = 16;
const SPLASH: u8 = 6;
pub(super) const STEAM: u8 = 7;

/// What a wheel throws up on each surface: dust, stones, mud, snow.
const THROWN: [[f32; 4]; 8] = [
    [1.0, 0.4, 0.05, 0.0],
    [1.2, 1.0, 0.1, 0.0],
    [0.16, 0.12, 0.9, 0.0],
    [0.0, 0.02, 0.0, 0.75],
    [0.0, 0.0, 0.0, 0.12],
    [0.0, 0.0, 0.0, 1.7],
    [0.0, 0.05, 0.0, 0.0],
    [0.0, 0.0, 0.4, 0.0],
];
/// The same for sand, mud, clay, turf and stones, and the colour of their dust.
const MIXED: [([f32; 4], Vec3); 5] = [
    ([1.35, 0.3, 0.05, 0.0], Vec3::new(0.56, 0.45, 0.3)),
    ([0.0, 0.1, 1.5, 0.0], Vec3::new(0.13, 0.095, 0.065)),
    ([0.15, 0.08, 0.9, 0.0], Vec3::new(0.32, 0.2, 0.13)),
    ([0.16, 0.12, 0.9, 0.0], Vec3::new(0.16, 0.125, 0.07)),
    ([0.7, 1.1, 0.05, 0.0], Vec3::new(0.4, 0.36, 0.3)),
];
/// What a wheel throws up from mixed ground, and its colour.
fn thrown(snow: bool, surf: usize, mix: &Mix) -> ([f32; 4], Vec3) {
    let (t, c) = (THROWN[surf], dust(snow, surf));
    if pure(mix) {
        return (t, c);
    }
    let v = |base: f32, of: &dyn Fn(usize) -> f32| blend(mix, base as f64, |k| of(k) as f64) as f32;
    let out = std::array::from_fn(|i| v(t[i], &|k| MIXED[k].0[i]));
    // Little of the colour comes from what hardly flies.
    let w = |t: &[f32; 4]| t[0] + t[1] * 0.3 + t[2] * 0.3 + 0.02;
    let all = v(w(&t), &|k| w(&MIXED[k].0));
    (out, Vec3::from_array(std::array::from_fn(|i| v(c[i] * w(&t), &|k| MIXED[k].1[i] * w(&MIXED[k].0)) / all)))
}
pub(super) const SNOW: Vec3 = Vec3::new(0.9, 0.93, 0.98);
const WATER: Vec3 = Vec3::new(0.66, 0.74, 0.84);
const DROPS: Vec3 = Vec3::new(0.62, 0.7, 0.8);
const SMOKE: Vec3 = Vec3::new(0.55, 0.55, 0.56);
const BREATH: Vec3 = Vec3::new(0.86, 0.87, 0.88);
const SPARK: Vec3 = Vec3::new(1.0, 0.52, 0.16);

pub(super) struct Rng(pub u64);
impl Rng {
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / 16777216.0
    }
    pub(super) fn to(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

#[derive(Clone, Copy)]
struct Puff {
    p: Vec3,
    v: Vec3,
    r: f32,
    r0: f32,
    grow: f32,
    age: f32,
    life: f32,
    alpha: f32,
    rot: f32,
    turn: f32,
    kind: u8,
    c: Vec3,
    fall: f32,
    drag: f32,
    stretch: f32,
    ground: f32,
    sun: f32,
    swirl: f32,
    fade: f32,
}
/// The less usual properties of a puff.
pub(super) struct More {
    kind: Option<u8>,
    fall: f32,
    drag: f32,
    stretch: f32,
    swirl: f32,
    ground: f32,
    fade: f32,
}
pub(super) fn more(kind: Option<u8>, fall: f32, drag: f32, stretch: f32, swirl: f32, ground: f32, fade: f32) -> More {
    More { kind, fall, drag, stretch, swirl, ground, fade }
}

struct Bit {
    p: Vec3,
    v: Vec3,
    axis: Vec3,
    spin: f32,
    turn: f32,
    size: Vec3,
    c: Vec3,
    age: f32,
    life: f32,
    ground: f32,
    bounce: f32,
}

struct Streak {
    p: Vec3,
    v: Vec3,
    c: Vec3,
    alpha: f32,
    r: f32,
    shine: f32,
    glow: f32,
    drag: f32,
    fall: f32,
    age: f32,
    life: f32,
}

struct Flame {
    exhaust: usize,
    d: Vec3,
    size: f32,
    age: f32,
    life: f32,
}

#[derive(Clone, Copy, Default)]
struct Wheel {
    p: Vec3,
    prev: Vec3,
    v: Vec3,
    known: bool,
    dust: f32,
    streaks: f32,
    grit: f32,
    clods: f32,
    leaves: f32,
    water: f32,
    surf: usize,
    thrown: [f32; 4],
    col: Vec3,
    contact: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Mark {
    p: [f32; 3],
    /// Across, along, slide, surface * 8 + wheel.
    t: [f32; 4],
    d: [f32; 3],
}
#[derive(Clone, Copy, Default)]
struct Ribbon {
    seq: usize,
    on: bool,
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
    len: f32,
    slide: f32,
    last: [Mark; ACROSS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Weather {
    size: [f32; 4],
    off: [f32; 4],
    fall: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Uniform {
    camv: [f32; 4],
    res: [f32; 4],
    gnd: [f32; 4],
    heads: [f32; 4],
    flash: [f32; 4],
    flashc: [f32; 4],
    wx: [Weather; 2],
}

/// Snow, motes or leaves around the camera: a box that wraps.
struct Air {
    size: Vec3,
    r: f32,
    kind: f32,
    n: u32,
    off: Vec3,
    fall: Vec3,
    gain: f32,
    shown: u32,
}

pub struct Eye {
    pub pos: Vec3,
    pub dir: Vec3,
    pub k: f32,
    pub aspect: f32,
    pub near: f32,
    pub inside: bool,
    pub sun: Vec3,
}

#[derive(Default)]
pub struct Batch {
    pub puffs: Vec<[[f32; 4]; 4]>,
    pub streaks: Vec<[[f32; 4]; 3]>,
    pub flames: Vec<[[f32; 4]; 2]>,
    pub bits: Vec<[[f32; 4]; 5]>,
    /// Changed tyre mark segments: slot, points.
    pub marks: Vec<(usize, [Mark; SEGMENT])>,
}

const GX: usize = 44;
const GZ: usize = 36;

pub struct Fx {
    rng: Rng,
    snow: bool,
    night: bool,
    falling: bool,
    rain: bool,
    exposure: f32,
    gust: f32,
    mist: f32,
    puffs: Vec<Puff>,
    bits: Vec<Bit>,
    streaks: Vec<Streak>,
    head: usize,
    flames: Vec<Flame>,
    shed: Vec<(f32, Vec3, f32)>,
    wheels: [Wheel; 4],
    ribbons: [Ribbon; 4],
    air: Vec<Air>,
    grid: Vec<f32>,
    cut: f32,
    big: f32,
    time: f32,
    tick: usize,
    trail: f32,
    breath: f32,
    flash: f32,
    flash_at: Vec3,
    next_pop: f32,
    cam: Vec3,
    camv: Vec3,
    fresh: bool,
    pub batch: Batch,
}

pub(super) fn dust(snow: bool, surf: usize) -> Vec3 {
    match (snow, surf) {
        (true, 6) => Vec3::new(0.42, 0.42, 0.43),
        (true, _) => Vec3::new(0.83, 0.87, 0.93),
        (_, 2) => Vec3::new(0.16, 0.125, 0.07),
        (_, 7) => Vec3::new(0.11, 0.085, 0.055),
        (_, 6) => Vec3::new(0.3, 0.27, 0.23),
        _ => Vec3::new(0.43, 0.345, 0.25),
    }
}
fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}
fn f3(v: [f64; 3]) -> Vec3 {
    Vec3::from(v.map(|x| x as f32))
}

/// How a wheel throws things: the inputs of `Fx::throw`.
struct Throw {
    v: Vec3,
    slip: Vec3,
    roll: Vec3,
    turn: f32,
    left: Vec3,
    slide: f32,
    side: f32,
    speed: f32,
}

impl Fx {
    pub fn new(snow: bool, c: &super::light::Condition) -> Fx {
        let air = |kind: f32, n, size: [f32; 3], r| Air {
            size: size.into(),
            r,
            kind,
            n,
            off: Vec3::ZERO,
            fall: Vec3::ZERO,
            gain: 0.0,
            shown: 0,
        };
        let mut list = vec![];
        if c.rain {
            list.push(air(3.0, 9000, [15.0, 10.0, 15.0], 0.0011));
            list.push(air(3.0, 15000, [52.0, 22.0, 52.0], 0.0026));
        } else if snow {
            list.push(air(0.0, 11000, [18.0, 11.0, 18.0], 0.0044));
            list.push(air(0.0, 15000, [62.0, 26.0, 62.0], 0.0092));
        } else {
            list.push(air(1.0, 900, [15.0, 7.0, 15.0], 0.0024));
            if c.mist <= 0.3 {
                list.push(air(2.0, 26, [34.0, 12.0, 34.0], 0.022));
            }
        }
        Fx {
            rng: Rng(0x9e3779b97f4a7c15),
            snow,
            night: c.night,
            falling: c.falling,
            rain: c.rain,
            exposure: c.exposure,
            gust: c.wind,
            mist: c.mist,
            puffs: vec![],
            bits: vec![],
            streaks: vec![],
            head: 0,
            flames: vec![],
            shed: vec![],
            wheels: Default::default(),
            ribbons: Default::default(),
            air: list,
            grid: vec![0.0; GX * GX * GZ],
            cut: 0.004,
            big: 1.0,
            time: 0.0,
            tick: 0,
            trail: 0.0,
            breath: 0.0,
            flash: 0.0,
            flash_at: Vec3::ZERO,
            next_pop: 0.0,
            cam: Vec3::ZERO,
            camv: Vec3::ZERO,
            fresh: true,
            batch: Batch::default(),
        }
    }

    pub fn reset(&mut self) {
        self.puffs.clear();
        self.bits.clear();
        self.streaks.clear();
        self.flames.clear();
        self.shed.clear();
        self.wheels = Default::default();
        for (i, r) in self.ribbons.iter_mut().enumerate() {
            *r = Ribbon::default();
            self.batch.marks.extend((0..ROWS).map(|k| (i * ROWS + k, [Mark::default(); SEGMENT])));
        }
        self.fresh = true;
        self.flash = 0.0;
    }

    /// The car was put somewhere else: do not draw a line there.
    pub fn moved(&mut self) {
        self.wheels = Default::default();
        self.ribbons.iter_mut().for_each(|r| r.on = false);
        self.fresh = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn puff(&mut self, p: Vec3, v: Vec3, r: f32, grow: f32, life: f32, alpha: f32, c: Vec3, m: More) {
        if self.puffs.len() >= PUFFS {
            let (mut worst, mut old) = (0, -1.0);
            for _ in 0..12 {
                let i = (self.rng.next() * self.puffs.len() as f32) as usize;
                let q = &self.puffs[i];
                if q.age / q.life > old {
                    (worst, old) = (i, q.age / q.life);
                }
            }
            self.puffs.swap_remove(worst);
        }
        let g = &mut self.rng;
        self.puffs.push(Puff {
            p,
            v,
            r,
            r0: r,
            grow,
            age: 0.0,
            life,
            alpha,
            rot: g.next() * TAU,
            turn: (g.next() - 0.5) * 0.5,
            kind: m.kind.unwrap_or((g.next() * 6.0) as u8),
            c: c * (0.92 + 0.16 * g.next()),
            fall: m.fall,
            drag: m.drag,
            stretch: m.stretch,
            ground: m.ground,
            sun: 0.7,
            swirl: m.swirl,
            fade: m.fade,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn bit(&mut self, p: Vec3, v: Vec3, size: f32, c: Vec3, life: f32, flat: f32, long: f32, bounce: f32) {
        let g = &mut self.rng;
        let (d, y) = (g.next() * TAU, g.next() * 2.0 - 1.0);
        let x = (1.0 - y * y).sqrt();
        let b = Bit {
            p,
            v,
            axis: Vec3::new(d.cos() * x, y, d.sin() * x),
            spin: (g.next() - 0.5) * 60.0,
            turn: g.next() * 6.0,
            size: size * Vec3::new(0.7 + 0.6 * g.next(), flat * (0.6 + 0.5 * g.next()), long),
            c: c * (0.75 + 0.5 * g.next()),
            age: 0.0,
            life: life * (0.7 + 0.6 * g.next()),
            ground: -1e9,
            bounce,
        };
        if self.bits.len() < BITS {
            self.bits.push(b);
        } else {
            let i = (g.next() * BITS as f32) as usize % BITS;
            self.bits[i] = b;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn streak(&mut self, p: Vec3, v: Vec3, r: f32, c: Vec3, alpha: f32, life: f32, shine: f32, glow: f32, drag: f32) {
        let s = Streak { p, v, c, alpha, r, shine, glow, drag, fall: 9.81, age: 0.0, life };
        if self.streaks.len() < STREAKS {
            self.streaks.push(s);
        } else {
            self.head = (self.head + 1) % STREAKS;
            self.streaks[self.head] = s;
        }
    }

    fn throw(&mut self, t: &Throw) -> Vec3 {
        let g = &mut self.rng;
        let (a, k, l) = (g.next(), g.to(0.25, 0.85), g.to(0.1, 0.42));
        let roll = t.turn.abs() * g.to(0.02, 0.2);
        let out = g.to(-0.3, 1.0) * t.side * (0.4 + t.slide * 0.12);
        let mut v = t.slip * k + t.roll * roll * 0.6 + t.left * out + t.v * 0.08;
        v.y = 0.5 + a * a * (1.2 + t.slide * 0.45) + t.slip.length() * l * k + t.speed.min(40.0) * 0.05 * g.next();
        v
    }

    fn wheel(&mut self, s: &Stage, car: &Vehicle, i: usize, dt: f32, body: Vec3, q: Quat) {
        let w = &car.wheels[i];
        let spec = car.car;
        let side = if i & 1 == 1 { -1.0 } else { 1.0 };
        let rear = i > 1;
        let x = side * (if rear { spec.track_r } else { spec.track_f }) as f32 / 2.0;
        let z = (if rear { -1.0 } else { 1.0 }) * spec.wheelbase as f32 / 2.0;
        let p = body + q * Vec3::new(x, w.comp as f32 * 0.9, z);
        let g = s.ground(p.x as f64, p.z as f64);
        let (h, surf) = (g.h as f32, (g.surf & 7) as usize);
        let mut u = self.wheels[i];
        u.prev = if u.known { u.p } else { p };
        u.p = p;
        u.known = true;
        u.surf = surf;
        (u.thrown, u.col) = thrown(self.snow, surf, &g.mix);
        if self.rain {
            let t = u.thrown;
            u.thrown = [0.0, t[1] * 0.6, t[2] + 0.3 * t[0].min(1.0), 0.0];
            u.col *= 0.6;
        }
        u.contact = w.contact;
        if u.prev.distance_squared(p) > 25.0 {
            u.prev = p;
            self.ribbons[i].on = false;
        }
        if dt < 0.001 {
            self.wheels[i] = u;
            return;
        }
        u.v = (u.p - u.prev) / dt;
        if !u.contact {
            self.ribbons[i].on = false;
            self.wheels[i] = u;
            return;
        }
        let flood = if surf == 7 { 1.0 } else { ((w.pool - FILM) as f32 / 0.02).clamp(0.0, 1.2) };
        self.mark(s, i, p.x, p.z, w.slide as f32, if flood > 0.1 { 7 } else { surf }, spec.wheel.width as f32 / 2.0);
        let t = u.thrown;
        let (ahead, left) = (q * Vec3::Z, q * Vec3::X);
        let a = -w.steer as f32;
        let roll = ahead * a.cos() - left * a.sin();
        let turn = (w.omega * spec.wheel.radius) as f32;
        let speed = car.speed as f32;
        let slide = (w.slide as f32).max(0.0);
        let mut slip = flat(u.v - roll * turn).clamp_length_max(30.0);
        if slide < 0.5 {
            slip *= 0.3;
        }
        let load = (w.load as f32 / 3300.0).clamp(0.25, 2.2).sqrt();
        let go = speed.min(48.0);
        if speed < 0.6 && slide < 0.8 {
            self.wheels[i] = u;
            return;
        }
        let th = Throw { v: u.v, slip, roll, turn, left, slide, side, speed };
        let (dc, dirt) = (u.col, u.col * if (3..=5).contains(&surf) { 0.98 } else { 0.74 });
        let out = left * side;
        let k = load * dt;
        if t[0] > 0.0 {
            u.dust += (go * if rear { 1.15 } else { 0.4 } + slide * if rear { 9.0 } else { 6.5 }) * t[0] * k;
            let hard = ((slide - 1.6) / 7.0).clamp(0.0, 1.0);
            let thick = (0.055 + 0.0032 * go + 0.25 * hard) * (0.3 + t[0]).min(1.0);
            while u.dust > 1.0 {
                u.dust -= 1.0;
                let wave = (self.time * 2.1 + i as f32).sin() * (self.time * 5.3 + i as f32 * 2.0).sin();
                let g = &mut self.rng;
                let at = u.prev.lerp(u.p, g.next());
                let gain = 0.55 + 0.9 * (wave + g.next() * 0.9).max(0.0);
                let (a, b) = (g.to(0.1, 0.42) * (1.0 - 0.3 * hard), g.to(0.25, 0.75));
                let r = g.to(0.2, 0.34) + 0.16 * hard + go * 0.003;
                let mut p = at - ahead * 0.28 * g.next() + out * 0.06;
                p.y = h + r * 0.55;
                let mut v = u.v * a * 0.55 + slip * b * 0.55 + out * g.to(0.0, 0.9);
                v += Vec3::new(g.to(-0.6, 0.6), 0.0, g.to(-0.6, 0.6));
                v.y = g.to(0.25, 1.0) + hard * g.to(0.4, 2.6) + go * 0.018 * g.next();
                let grow = g.to(0.75, 1.5) + go * 0.018 + hard * g.to(0.7, 2.0);
                let life = g.to(4.5, 8.5) + hard * g.to(2.0, 6.0);
                let m = more(None, 0.05, g.to(1.3, 2.3), 0.0, 0.45 + 0.5 * hard, h, 0.07);
                self.puff(p, v, r, grow, life, thick * gain, dc, m);
            }
        }
        if t[3] > 0.0 {
            u.dust += (go * if rear { 1.2 } else { 0.45 } + slide * if rear { 9.0 } else { 6.0 }) * t[3] * k;
            let hard = ((slide - 1.2) / 7.0).clamp(0.0, 1.0);
            let deep = t[3] > 1.0;
            let thick = (0.05 + 0.0035 * go + 0.2 * hard) * if deep { 1.5 } else if t[3] < 0.3 { 0.7 } else { 1.0 };
            while u.dust > 1.0 {
                u.dust -= 1.0;
                let g = &mut self.rng;
                let at = u.prev.lerp(u.p, g.next());
                let (a, b, r) = (g.to(0.12, 0.5), g.to(0.3, 0.85), g.to(0.16, 0.3) + 0.14 * hard);
                let mut p = at - ahead * 0.3 * g.next();
                p.y = h + r * 0.5;
                let mut v = u.v * a * 0.6 + slip * b * 0.6 + out * g.to(0.0, 1.3);
                v += Vec3::new(g.to(-0.6, 0.6), 0.0, g.to(-0.6, 0.6));
                v.y = g.to(0.4, 1.6) + hard * g.to(0.5, 3.4) + if deep { g.to(0.5, 2.0) } else { 0.0 } + go * 0.03 * g.next();
                let grow = g.to(0.8, 1.6) + go * 0.015 + hard * g.to(0.5, 1.5);
                let life = g.to(2.2, 4.6) + hard * g.to(0.8, 2.2);
                let alpha = thick * g.to(0.5, 1.5);
                let m = more(None, -0.55, g.to(1.4, 2.4), 0.02, 0.6, h, 0.06);
                self.puff(p, v, r, grow, life, alpha, SNOW, m);
            }
            u.streaks += (go * 0.5 + slide * 16.0) * t[3] * k;
            while u.streaks > 1.0 {
                u.streaks -= 1.0;
                let v = self.throw(&th);
                let (r, l) = (self.rng.to(0.003, 0.01), self.rng.to(0.5, 1.3));
                self.streak(Vec3::new(u.p.x, h + 0.06, u.p.z), v, r, SNOW, 0.8, l, 0.45, 0.0, 1.1);
            }
            u.clods += ((slide - 1.5).max(0.0) * 3.2 + if deep { go * 0.8 } else { 0.0 }) * t[3].min(1.0) * k;
            while u.clods > 1.0 {
                u.clods -= 1.0;
                let v = self.throw(&th);
                let r = 0.01 + 0.038 * self.rng.next().powf(2.5);
                self.bit(Vec3::new(u.p.x, h + 0.08, u.p.z), v, r, SNOW, 1.8, 0.7, 1.0, 0.1);
            }
        }
        if t[1] > 0.0 {
            u.streaks += (go * 0.16 + slide * 6.0) * t[1] * k;
            while u.streaks > 1.0 {
                u.streaks -= 1.0;
                let v = self.throw(&th);
                let g = &mut self.rng;
                let p = Vec3::new(u.p.x + g.to(-0.08, 0.08), h + 0.05, u.p.z + g.to(-0.08, 0.08));
                let r = 0.006 + 0.022 * g.next().powi(3);
                let c = if g.next() < 0.4 { dc } else { dirt };
                self.bit(p, v, r, c, 2.6, 0.75, 1.1, 0.38);
            }
            u.grit += (go * 0.7 + slide * 20.0) * t[1] * k;
            while u.grit > 1.0 {
                u.grit -= 1.0;
                let v = self.throw(&th);
                let g = &mut self.rng;
                let p = Vec3::new(u.p.x + g.to(-0.09, 0.09), h + 0.04, u.p.z + g.to(-0.09, 0.09));
                let (r, l) = (g.to(0.0025, 0.0075), g.to(0.4, 1.1));
                self.streak(p, v, r, dirt, 0.9, l, 0.05, 0.0, 0.7);
            }
        }
        if t[2] > 0.0 {
            u.clods += (go * 0.1 + slide * 2.6) * t[2] * k;
            while u.clods > 1.0 {
                u.clods -= 1.0;
                let v = self.throw(&th);
                let r = 0.01 + 0.034 * self.rng.next().powi(2);
                self.bit(Vec3::new(u.p.x, h + 0.06, u.p.z), v, r, dirt, 2.2, 0.7, 1.2, 0.12);
            }
        }
        // Grass and leaves torn off by the front wheels.
        if surf == 2 && !rear && speed > 3.0 {
            u.leaves += (go * 0.55 + slide * 1.2) * dt;
            while u.leaves > 1.0 {
                u.leaves -= 1.0;
                let v = self.throw(&th) * 0.6 + u.v * 0.25;
                let g = &mut self.rng;
                let p = Vec3::new(u.p.x + g.to(-0.35, 0.35), h + g.to(0.05, 0.3), u.p.z + g.to(-0.35, 0.35));
                let c = Vec3::new(0.05, 0.085, 0.018).lerp(Vec3::new(0.17, 0.15, 0.05), g.next() * g.next());
                let (r, l) = (g.to(0.006, 0.02), g.to(1.2, 3.0));
                self.bit(p, v, r, c, 2.4, 0.12, l, 0.05);
            }
        }
        // Spray from the wet road.
        if self.rain && flood < 0.05 && speed > 3.0 {
            let hard = (speed / 28.0).min(1.4);
            let c = if surf == 6 { WATER * 0.8 } else { WATER.lerp(u.col * 1.6, 0.5) };
            u.water += ((8.0 + 50.0 * hard) * if rear { 1.3 } else { 0.6 } + slide * 5.0) * dt;
            while u.water > 1.0 {
                u.water -= 1.0;
                let v = self.throw(&th);
                let g = &mut self.rng;
                let at = u.prev.lerp(u.p, g.next());
                let (r, gr, l, a) = (g.to(0.12, 0.26), g.to(0.6, 1.3) + 0.5 * hard, g.to(0.7, 1.7), (0.03 + 0.055 * hard) * g.to(0.6, 1.4));
                let w = u.v * g.to(0.25, 0.6) + out * g.to(0.0, 1.2) + Vec3::Y * g.to(0.4, 1.6) * hard;
                let m = more(None, -0.9, 1.4, 0.008, 0.5, h, 0.08);
                self.puff(Vec3::new(at.x, h + r * 0.6, at.z), w, r, gr, l, a, c, m);
                for k in [0.7, 1.1] {
                    let g = &mut self.rng;
                    let (r, l, v) = (g.to(0.0015, 0.005), g.to(0.4, 0.9), v * k * g.to(0.8, 1.3));
                    self.streak(Vec3::new(at.x, h + 0.05, at.z), v, r, DROPS, 0.55, l, 1.0, 0.0, 0.5);
                }
            }
        }
        if flood > 0.05 && speed > 2.0 {
            // A puddle is over at once, so all of it comes at once.
            let (deep, much) = if surf == 7 { (1.0, 1.0) } else { (0.45 + 0.5 * flood, 1.2 + 1.2 * flood) };
            let hard = (speed / 16.0).min(1.3) * deep;
            u.water += (40.0 + 130.0 * hard) * much * dt;
            while u.water > 1.0 {
                u.water -= 1.0;
                let g = &mut self.rng;
                let at = u.prev.lerp(u.p, g.next());
                let way = if g.next() < 0.78 { side } else { -side };
                let up = g.next() * g.next();
                let wide = (1.4 + 5.8 * g.next()) * hard * way;
                let rise = (1.5 + 7.2 * up) * hard;
                let v = u.v * g.to(0.1, 0.55) + left * wide;
                let v = Vec3::new(v.x, rise, v.z);
                if g.next() < 0.3 {
                    let (r, gr, l, a) = (g.to(0.1, 0.2), g.to(0.4, 0.9), g.to(0.35, 0.7), g.to(0.14, 0.34));
                    let m = more(Some(SPLASH), -8.5, 0.45, 0.022, 0.15, h - 1.0, 0.04);
                    self.puff(Vec3::new(at.x, h + 0.12, at.z), v, r, gr, l, a, WATER, m);
                } else {
                    let (r, gr, l, a) = (g.to(0.12, 0.24), g.to(0.7, 1.6), g.to(0.7, 1.6), g.to(0.16, 0.4));
                    let m = more(None, -5.5, 1.3, 0.012, 0.5, h - 0.4, 0.05);
                    self.puff(Vec3::new(at.x, h + 0.2, at.z), v * Vec3::new(0.85, 0.8, 0.85), r, gr, l, a, WATER, m);
                }
                for _ in 0..9 {
                    let g = &mut self.rng;
                    let q = g.to(0.5, 1.5);
                    let w = Vec3::new(v.x * q + g.to(-0.8, 0.8), rise * g.to(0.6, 1.6), v.z * q + g.to(-0.8, 0.8));
                    let p = Vec3::new(at.x + g.to(-0.1, 0.1), h + 0.1, at.z + g.to(-0.1, 0.1));
                    let (r, l) = (g.to(0.002, 0.009), g.to(0.6, 1.4));
                    self.streak(p, w, r, DROPS, 0.6, l, 1.0, 0.0, 0.35);
                }
            }
        }
        if surf == 6 && slide > 3.5 {
            u.dust += (slide - 3.0) * 5.0 * dt;
            while u.dust > 1.0 {
                u.dust -= 1.0;
                let g = &mut self.rng;
                let v = Vec3::new(u.v.x * 0.25 + g.to(-0.4, 0.4), g.to(0.3, 0.9), u.v.z * 0.25 + g.to(-0.4, 0.4));
                let (gr, l) = (g.to(0.9, 1.6), g.to(1.8, 3.6));
                let m = more(None, 0.15, 1.8, 0.0, 0.5, h, 0.1);
                self.puff(Vec3::new(u.p.x, h + 0.12, u.p.z), v, 0.18, gr, l, 0.1, SMOKE, m);
            }
        }
        self.wheels[i] = u;
    }

    #[allow(clippy::too_many_arguments)]
    fn mark(&mut self, s: &Stage, i: usize, x: f32, z: f32, slide: f32, surf: usize, half: f32) {
        let r = &mut self.ribbons[i];
        let (dx, dz) = (x - r.x, z - r.z);
        let f = dx.hypot(dz);
        if r.on && f < 0.2 {
            return;
        }
        if f > 3.0 {
            r.on = false;
        }
        if f < 0.001 {
            return;
        }
        if surf == 7 {
            (r.on, r.x, r.z) = (false, x, z);
            return;
        }
        let (dx, dz) = (dx / f, dz / f);
        if !r.on {
            (r.dx, r.dz) = (dx, dz);
        }
        let (u, v) = (r.dx * 0.4 + dx * 0.6, r.dz * 0.4 + dz * 0.6);
        let g = u.hypot(v).max(1e-6);
        (r.dx, r.dz) = (u / g, v / g);
        r.len = if r.on { r.len + f } else { 0.0 };
        // Rubber stays on asphalt only where a tyre really slides, not where it rolls, turns or brakes with ABS.
        let (from, full) = if surf == 6 { (4.0, 9.0) } else { (1.2, 7.0) };
        r.slide += (((slide - from) / full).clamp(0.0, 1.0) - r.slide) * 0.5;
        let (m, d) = (-r.dz, r.dx);
        let row: [Mark; ACROSS] = std::array::from_fn(|k| {
            let a = (k as f32 / (ACROSS - 1) as f32 * 2.0 - 1.0) * half * 1.9;
            let (x, z) = (x + m * a, z + d * a);
            let g = s.ground(x as f64, z as f64);
            Mark {
                p: [x + g.nx as f32 * 0.012, g.h as f32 + 0.012, z + g.nz as f32 * 0.012],
                t: [a / half * 0.098, r.len, r.slide, (surf * 8 + i) as f32],
                d: [m, d, r.seq as f32],
            }
        });
        let mut seg = [Mark::default(); SEGMENT];
        if r.on {
            seg[..ACROSS].copy_from_slice(&r.last);
            seg[ACROSS..].copy_from_slice(&row);
        }
        self.batch.marks.push((i * ROWS + r.seq % ROWS, seg));
        r.last = row;
        (r.on, r.x, r.z) = (true, x, z);
        r.seq += 1;
    }

    /// Dust or snow thrown up all around, by a landing or a blow.
    fn burst(&mut self, at: Vec3, surf: usize, k: f32, out: Vec3, still: Vec3) {
        let t = if self.rain { [0.0; 4] } else { THROWN[surf] };
        let c = if t[3] > 0.0 { SNOW } else if surf == 7 || self.rain { WATER } else { dust(self.snow, surf) };
        let wet = (surf == 7 || self.rain) as u8 as f32;
        for _ in 0..((8.0 + 20.0 * k) * (t[0] + t[3] + wet + 0.2).min(1.0)) as usize {
            let g = &mut self.rng;
            let (a, e) = (g.next() * TAU, g.to(0.8, 4.2) * k + 0.4);
            let d = Vec3::new(a.cos(), 0.0, a.sin()) * e + out * 1.6 * k;
            let v = d + flat(still) * g.to(0.15, 0.5) + Vec3::Y * g.to(0.3, 1.8) * k;
            let (r, gr, l) = (g.to(0.2, 0.36), g.to(0.9, 2.0) * (0.6 + 0.5 * k), g.to(2.5, 6.0));
            let m = more(None, if t[3] > 0.0 { -0.5 } else { 0.0 }, 2.4, 0.0, 0.5, at.y, 0.05);
            self.puff(at + d * 0.05 + Vec3::Y * 0.15, v, r, gr, l, 0.1 + 0.16 * k, c, m);
        }
        let dirt = c * 0.74;
        for _ in 0..(26.0 * k) as usize {
            let g = &mut self.rng;
            let (a, e) = (g.next() * TAU, g.to(1.0, 5.0) * k);
            let v = Vec3::new(a.cos() * e, g.to(1.0, 4.0) * k, a.sin() * e) + flat(still) * 0.5;
            let (r, l) = (g.to(0.003, 0.009), g.to(0.4, 1.0));
            let c = if t[3] > 0.0 { SNOW } else if surf == 7 { DROPS } else { dirt };
            self.streak(at + Vec3::Y * 0.05, v, r, c, 0.9, l, 0.1 + 0.9 * wet, 0.0, 0.7);
        }
        if t[1] + t[3] > 0.3 {
            for _ in 0..(9.0 * k) as usize {
                let g = &mut self.rng;
                let (a, e) = (g.next() * TAU, g.to(1.0, 4.0) * k);
                let v = Vec3::new(a.cos() * e, g.to(1.0, 3.6) * k, a.sin() * e) + flat(still) * 0.4;
                let r = g.to(0.008, 0.026);
                self.bit(at + Vec3::Y * 0.06, v, r, if t[3] > 0.0 { SNOW } else { dirt }, 2.5, 0.8, 1.0, 0.25);
            }
        }
    }

    fn pop(&mut self, car: &Vehicle, exhausts: &[Vec3], k: f32) {
        let q = Quat::from_array(car.quat.map(|x| x as f32));
        let (body, still) = (f3(car.pos), f3(car.vel));
        let power = match car.car.id.as_str() {
            "halden" => 1.0,
            "vesper" => 0.85,
            _ => 0.5,
        };
        for (i, e) in exhausts.iter().enumerate() {
            let g = &mut self.rng;
            if e.z > -1.0 && g.next() < 0.35 {
                continue;
            }
            for _ in 0..1 + (g.next() * 2.5 * k) as usize {
                let size = (0.18 + 0.42 * k) * power * g.to(0.7, 1.2);
                let o = size * (0.7 + 0.7 * g.next());
                let side = if e.x.abs() > 0.8 { e.x.signum() } else { 0.0 };
                let d = Vec3::new(side * o * 0.8 + (g.next() - 0.5) * 0.1 * o, (g.next() - 0.3) * 0.12 * o, -o);
                let life = 0.055 + 0.06 * g.next();
                if self.flames.len() >= FLAMES {
                    self.flames.remove(0);
                }
                self.flames.push(Flame { exhaust: i, d, size: 0.05 + 0.1 * size, age: 0.0, life });
            }
            let (at, dir) = (body + q * *e, q * Vec3::NEG_Z);
            if g.next() < 0.5 {
                for _ in 0..(4.0 * k).ceil() as usize {
                    let g = &mut self.rng;
                    let v = still
                        + flat(dir) * g.to(3.0, 8.0)
                        + Vec3::new(g.to(-0.8, 0.8), g.to(-0.5, 1.0), g.to(-0.8, 0.8));
                    let l = g.to(0.1, 0.3);
                    self.streak(at, v, 0.0022, SPARK, 1.0, l, 0.0, 6.0 / self.exposure.max(0.05), 0.6);
                }
            }
            self.flash_at = at + flat(dir) * 0.3;
        }
        self.flash = self.flash.max(0.5 + 0.5 * k);
    }

    pub fn event(&mut self, s: &Stage, car: &Vehicle, e: &Event, exhausts: &[Vec3]) {
        let still = f3(car.vel);
        let k = (e.strength as f32).clamp(0.0, 1.0);
        match &e.kind {
            EventKind::Land { speed, .. } => {
                let k = (k + *speed as f32 * 0.06).clamp(0.15, 1.2);
                let left = Quat::from_array(car.quat.map(|x| x as f32)) * Vec3::X;
                for i in 0..4 {
                    let w = self.wheels[i];
                    let h = s.ground(w.p.x as f64, w.p.z as f64).h as f32;
                    let out = left * if i & 1 == 1 { -1.0 } else { 1.0 };
                    self.burst(Vec3::new(w.p.x, h, w.p.z), w.surf, k, out, still);
                }
            }
            EventKind::Pop => self.pop(car, exhausts, if k > 0.0 { k } else { 0.6 }.max(0.3)),
            _ => {}
        }
    }

    /// Snow falls out of a tree that was struck.
    pub(super) fn shake(&mut self, at: Vec3, k: f32) {
        for _ in 0..(130.0 * (0.25 + k)) as usize {
            let g = &mut self.rng;
            let h = g.to(2.2, 6.75);
            let (r, a) = ((0.4 + 1.5 * (1.0 - h / 13.0)) * g.next(), g.next() * TAU);
            let t = g.to(0.0, 0.4) + 1.1 * g.next().powi(2) + h * 0.06;
            self.shed.push((t, at + Vec3::new(a.cos() * r, h, a.sin() * r), at.y));
        }
    }

    pub fn update(&mut self, s: &Stage, car: &Vehicle, dt: f32, eye: &Eye, exhausts: &[Vec3]) {
        let dt = dt.min(0.05);
        self.time += dt;
        self.tick += 1;
        let q = Quat::from_array(car.quat.map(|x| x as f32));
        let (body, still, speed) = (f3(car.pos), f3(car.vel), car.speed as f32);
        let moved = eye.pos - self.cam;
        if dt > 0.001 {
            self.camv = if self.fresh || moved.length() > 6.0 {
                Vec3::ZERO
            } else {
                self.camv.lerp(moved / dt, 0.4)
            };
            self.cam = eye.pos;
            self.fresh = false;
        }
        for i in 0..4 {
            self.wheel(s, car, i, dt, body, q);
        }
        self.flash *= (-dt * 26.0).exp();
        if dt > 0.001 {
            let (a, b) = (self.wheels[2], self.wheels[3]);
            let (ta, tb) = (a.thrown, b.thrown);
            if a.contact || b.contact {
                self.trail += (ta[0] + tb[0] + ta[3] + tb[3]) * 0.5 * (speed - 7.0).max(0.0) * 0.85 * dt;
            }
            while self.trail > 1.0 {
                self.trail -= 1.0;
                let snow = ta[3] > 0.0;
                let g = &mut self.rng;
                let back = -car.car.body.l as f32 / 2.0 - g.to(0.1, 0.7);
                let p = body + q * Vec3::new(g.to(-0.75, 0.75), 0.0, back);
                let h = s.ground(p.x as f64, p.z as f64).h as f32;
                let along = g.to(0.35, 0.62);
                let v = flat(still) * along + Vec3::new(g.to(-0.7, 0.7), g.to(0.0, 0.8), g.to(-0.7, 0.7));
                let (up, r, gr) = (g.to(0.15, 0.8), g.to(0.32, 0.52), g.to(0.9, 1.9) + speed * 0.02);
                let life = if snow { g.to(2.2, 4.5) } else { g.to(5.0, 9.0) };
                let alpha = if snow { 0.055 } else { 0.05 } + 0.0018 * speed;
                let c = if snow { SNOW } else { a.col };
                let m = more(None, if snow { -0.35 } else { 0.03 }, 1.5, 0.0, 0.7, h, 0.2);
                self.puff(Vec3::new(p.x, h + up, p.z), v, r, gr, life, alpha, c, m);
            }
            self.next_pop -= dt;
            if car.engine.als && car.throttle < 0.4 && self.next_pop < 0.0 && speed > 3.0 {
                self.next_pop = self.rng.to(0.05, 0.22);
                let k = self.rng.to(0.3, 1.0);
                self.pop(car, exhausts, k);
            }
            if self.snow && speed < 9.0 && !exhausts.is_empty() {
                self.breath += 9.0 * dt;
                while self.breath > 1.0 {
                    self.breath -= 1.0;
                    let g = &mut self.rng;
                    let p = body + q * exhausts[0];
                    let v = flat(still) * 0.6
                        + flat(q * Vec3::NEG_Z) * g.to(0.8, 2.0)
                        + Vec3::new(g.to(-0.2, 0.2), g.to(0.1, 0.4), g.to(-0.2, 0.2));
                    let kind = (g.next() < 0.5).then_some(STEAM);
                    let (gr, l) = (g.to(0.45, 0.9), g.to(1.0, 2.2));
                    let m = more(kind, 0.35, 1.6, 0.0, 0.4, p.y - 0.5, 0.15);
                    self.puff(p, v, 0.07, gr, l, 0.11, BREATH, m);
                }
            }
            let mut k = 0;
            while k < self.shed.len() {
                self.shed[k].0 -= dt;
                if self.shed[k].0 > 0.0 {
                    k += 1;
                    continue;
                }
                let (_, p, h) = self.shed.swap_remove(k);
                let g = &mut self.rng;
                let v = Vec3::new(g.to(-0.5, 0.5), g.to(-3.0, -0.8), g.to(-0.5, 0.5));
                let (r, gr, l, a) = (g.to(0.22, 0.55), g.to(0.7, 1.5), g.to(2.2, 4.5), g.to(0.16, 0.46));
                self.puff(p, v, r, gr, l, a, SNOW, more(None, -1.5, 0.9, 0.03, 0.6, h, 0.15));
                if self.rng.next() < 0.5 {
                    for _ in 0..3 {
                        let g = &mut self.rng;
                        let o = Vec3::new(g.to(-0.4, 0.4), 0.0, g.to(-0.4, 0.4));
                        let v = Vec3::new(g.to(-0.6, 0.6), g.to(-2.0, 0.0), g.to(-0.6, 0.6));
                        let r = 0.006 + 0.03 * g.next().powi(2);
                        self.bit(p + o, v, r, SNOW, 3.0, 0.7, 1.2, 0.08);
                    }
                }
            }
        }

        let wind = Vec3::new(0.92, 0.0, 0.39);
        self.move_puffs(s, dt, wind);
        self.shade(eye.sun, body, dt);
        self.list_puffs(eye, body, q * Vec3::Z);
        self.move_streaks(s, dt);
        self.move_bits(s, dt);
        self.batch.flames.clear();
        self.flames.retain_mut(|f| {
            f.age += dt;
            f.age < f.life
        });
        for f in &self.flames {
            let p = body + q * exhausts[f.exhaust];
            self.batch.flames.push([p.extend(f.size).to_array(), (q * f.d).extend(f.age / f.life).to_array()]);
        }
        let falling = if self.falling { 0.85f32 } else { 0.0 };
        let t = self.time;
        for a in &mut self.air {
            let thin = 1.0 / (1.0 + self.camv.length() * 0.05);
            (a.fall, a.gain, a.shown) = match a.kind as u8 {
                0 => (
                    Vec3::new(wind.x * 0.8, -1.15 - 0.3 * (t * 0.3).sin(), wind.z * 0.8),
                    (0.35 + falling).min(1.0),
                    (a.n as f32 * (falling * 1.15).min(1.0)) as u32,
                ),
                1 => (
                    Vec3::new(wind.x * 0.35, -0.05, wind.z * 0.35),
                    if self.mist <= 0.3 { 0.9 } else { 0.5 } * thin,
                    a.n,
                ),
                3 => (Vec3::new(wind.x * 1.6, -8.8, wind.z * 1.6), 1.0, a.n),
                _ => (Vec3::new(wind.x * 0.5, -0.7, wind.z * 0.5), 1.0, a.n),
            };
            a.off = (a.off + a.fall * dt) % (a.size * 4.0);
        }
    }

    fn move_puffs(&mut self, s: &Stage, dt: f32, wind: Vec3) {
        let t = self.time;
        self.puffs.retain_mut(|p| {
            p.age += dt;
            p.age < p.life
        });
        for (i, p) in self.puffs.iter_mut().enumerate() {
            let up = (p.p.y - p.ground).max(0.0);
            let gust = 1.0 + self.gust * (t * 0.7 + p.p.x * 0.05 + p.p.z * 0.04).sin();
            let f = (0.35 + 0.65 * (up / 3.5).min(1.0)) * gust;
            let u = 1.0 - (-p.drag * dt).exp();
            let k = p.swirl * (p.age * 2.0).min(1.0) * dt;
            let Vec3 { x, y, z } = p.p;
            let sw = Vec3::new(
                ((y * 1.3 + z * 0.9 + t * 1.3).sin() + 0.6 * (z * 2.1 - t * 1.9 + y * 1.7).sin()) * 1.4,
                (x * 1.1 + z * 1.2 - t * 1.1).sin() * 0.7,
                ((x * 1.2 - y * 1.5 + t * 1.2).sin() + 0.6 * (x * 2.3 + t * 1.7).sin()) * 1.4,
            );
            p.v += (wind * f - p.v) * u + sw * k;
            p.v.y += p.fall * dt;
            p.p += p.v * dt;
            p.r = p.r0 + p.grow * (1.0 - (-p.age * 1.15).exp()) + p.grow * 0.14 * p.age;
            p.rot += p.turn * dt * (1.0 + p.v.x.hypot(p.v.z) * 0.3);
            if (i + self.tick) & 31 == 0 {
                p.ground = s.ground(p.p.x as f64, p.p.z as f64).h as f32;
            }
            let low = p.ground + p.r * 0.38;
            if p.p.y < low && p.fall > -4.0 {
                p.p.y += (low - p.p.y) * (dt * 5.0).min(1.0);
                if p.v.y < 0.0 {
                    p.v.y *= 0.8;
                }
            }
        }
    }

    /// How much sun reaches each puff through the others.
    fn shade(&mut self, sun: Vec3, car: Vec3, dt: f32) {
        if self.puffs.is_empty() {
            return;
        }
        let n = &mut self.grid;
        n.fill(0.0);
        let o = Vec3::new(sun.z, 0.0, -sun.x).normalize_or(Vec3::X);
        let l = sun.cross(o);
        let mid = self.puffs.iter().map(|p| p.p).sum::<Vec3>() / self.puffs.len() as f32;
        let c = Vec3::new(
            car.x + (mid.x - car.x).clamp(-26.0, 26.0),
            mid.y,
            car.z + (mid.z - car.z).clamp(-26.0, 26.0),
        );
        let x = 1.0 / 1.35;
        let half = GX as f32 / 2.0 - 0.5;
        let place = |p: Vec3, lift: f32| {
            let d = p - c;
            let v = Vec3::new(d.dot(o) * x + half, d.dot(l) * x + half, d.dot(sun) * x * 0.7 + GZ as f32 / 2.0 + lift);
            let ok = v.min_element() >= 0.0 && v.x < (GX - 1) as f32 && v.y < (GX - 1) as f32 && v.z < (GZ - 1) as f32;
            ok.then(|| {
                let f = v.floor();
                ((f.z as usize * GX + f.y as usize) * GX + f.x as usize, v - f)
            })
        };
        const Z: usize = GX * GX;
        const AT: [usize; 8] = [0, 1, GX, GX + 1, Z, Z + 1, Z + GX, Z + GX + 1];
        let weight = |k: usize, f: Vec3| {
            (if k & 1 == 1 { f.x } else { 1.0 - f.x })
                * (if k & 2 == 2 { f.y } else { 1.0 - f.y })
                * (if k & 4 == 4 { f.z } else { 1.0 - f.z })
        };
        for p in &self.puffs {
            if let Some((i, f)) = place(p.p, -0.5) {
                let m = p.alpha * (p.r0 / p.r + 0.2).min(1.0) * p.r * p.r * 1.35 * x * x;
                (0..8).for_each(|k| n[i + AT[k]] += m * weight(k, f));
            }
        }
        for z in (0..GZ - 1).rev() {
            for i in 0..Z {
                n[z * Z + i] += n[(z + 1) * Z + i];
            }
        }
        let y = 1.0 - (-dt * 9.0).exp();
        for p in &mut self.puffs {
            let i = place(p.p, 0.35).map_or(1.0, |(i, f)| {
                let k: f32 = (0..8).map(|k| n[i + AT[k]] * weight(k, f)).sum();
                0.8 * (-k * 0.85).exp() + 0.2 * (-k * 0.16).exp()
            });
            p.sun += (i - p.sun) * if p.age < 0.05 { 1.0 } else { y };
        }
    }

    /// Far to near, thinned out where they would cover the picture many times over.
    fn list_puffs(&mut self, e: &Eye, car: Vec3, ahead: Vec3) {
        let to = car + Vec3::Y * 0.5 - e.pos;
        let len = to.length_squared().max(0.01);
        // The dust between a camera behind the car and the car itself is kept thin.
        let chase = if e.inside {
            0.0
        } else {
            let d = e.pos.distance(car);
            ((15.0 - d) / 5.0).clamp(0.0, 1.0) * (((car - e.pos).dot(ahead) / d.max(0.1) - 0.35) / 0.35).clamp(0.0, 1.0)
        };
        let mut list: Vec<(f32, f32, usize)> = vec![];
        let mut layers = 0.0;
        for (i, p) in self.puffs.iter().enumerate() {
            let d = p.p - e.pos;
            let z = d.dot(e.dir);
            if z < -p.r {
                continue;
            }
            let near = ((d.length() - 0.9 - p.r * 0.22) / 1.9).clamp(0.0, 1.0);
            let mut a = p.alpha
                * (p.age / p.fade + 0.05).min(1.0)
                * (1.0 - p.age / p.life).powf(1.25)
                * (p.r0 / p.r).powf(0.62)
                * near
                * near
                * (3.0 - 2.0 * near);
            let h = d.dot(to) / len;
            if chase > 0.0 && h > 0.0 && h < 1.02 {
                let q = (d - to * h).length();
                a *= 1.0 - chase * 0.8 * (1.0 - ((q - 0.3 - p.r * 0.3) / 1.1).clamp(0.0, 1.0));
            }
            if a < self.cut {
                continue;
            }
            a *= ((a - self.cut) / self.cut).min(1.0);
            let cover = p.r * p.r * 0.55 * e.k * e.k / (z.max(0.5).powi(2) * e.aspect);
            if cover > self.big {
                a *= (1.0 - (cover - self.big) / (self.big * 1.2)).max(0.0);
            }
            if cover < 3e-7 || a < self.cut * 0.02 {
                continue;
            }
            layers += cover.min(1.0);
            list.push((z, a, i));
        }
        let full = layers > 12.0;
        self.cut = (self.cut * if full { 1.06 } else { 0.98 }).clamp(0.003, 0.05);
        self.big = (self.big * if full { 0.94 } else { 1.02 }).clamp(0.1, 1.2);
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.batch.puffs.clear();
        for (_, a, i) in list {
            let p = &self.puffs[i];
            self.batch.puffs.push([
                p.p.extend(p.r).to_array(),
                p.c.extend(a).to_array(),
                [p.rot, p.kind as f32, (p.age / p.life * 1.1).min(1.0), p.sun],
                (p.v * p.stretch).extend(0.0).to_array(),
            ]);
        }
    }

    fn move_streaks(&mut self, s: &Stage, dt: f32) {
        self.batch.streaks.clear();
        let tick = self.tick;
        let mut i = 0;
        self.streaks.retain_mut(|p| {
            i += 1;
            p.age += dt;
            if p.age >= p.life {
                return false;
            }
            p.v *= (-p.drag * dt).exp();
            p.v.y -= p.fall * dt;
            p.p += p.v * dt;
            if p.v.y < 0.0 && (i + tick) & 3 == 0 && p.p.y < s.ground(p.p.x as f64, p.p.z as f64).h as f32 {
                if p.glow > 0.0 && p.v.y < -1.0 {
                    p.v.y *= -0.4;
                    p.p.y += 0.02;
                } else {
                    return false;
                }
            }
            true
        });
        for p in &self.streaks {
            let m = 1.0 - p.age / p.life;
            let (c, a) = if p.glow > 0.0 {
                (p.c * Vec3::new(1.0, 0.3 + 0.7 * m, m * m), 1.0 + p.glow * m * m)
            } else {
                (p.c, (p.alpha * (m * 2.5).min(1.0)).min(1.0))
            };
            self.batch.streaks.push([
                p.p.extend(p.r).to_array(),
                p.v.extend(p.shine).to_array(),
                c.extend(a).to_array(),
            ]);
        }
    }

    fn move_bits(&mut self, s: &Stage, dt: f32) {
        self.batch.bits.clear();
        self.bits.retain_mut(|b| {
            b.age += dt;
            b.age <= b.life
        });
        let tick = self.tick;
        for (i, b) in self.bits.iter_mut().enumerate() {
            if b.spin != 0.0 && dt > 0.0 {
                b.v.y -= 9.81 * dt;
                let fast = b.v.abs().element_sum();
                b.v *= 1.0 - (0.012 * fast * dt).min(0.2);
                b.p += b.v * dt;
                b.turn += b.spin * dt;
                if b.ground < -1e8 || ((i + tick) & 3 == 0 && b.v.y < 2.0) {
                    b.ground = s.ground(b.p.x as f64, b.p.z as f64).h as f32;
                }
                let low = b.ground + b.size.y * 0.5;
                if b.p.y < low && b.v.y < 0.0 {
                    b.p.y = low;
                    if b.v.y > -0.7 {
                        b.v *= Vec3::new(0.55, 0.0, 0.55);
                        b.spin *= 0.5;
                        if b.v.x.abs() + b.v.z.abs() < 0.25 {
                            b.spin = 0.0;
                        }
                    } else {
                        let g = &mut self.rng;
                        b.v.y *= -b.bounce * (0.6 + 0.6 * g.next());
                        b.v.x = b.v.x * 0.62 + (g.next() - 0.5) * fast * 0.1;
                        b.v.z = b.v.z * 0.62 + (g.next() - 0.5) * fast * 0.1;
                        b.spin *= 0.7;
                        if b.bounce < 0.12 {
                            b.age = b.age.max(b.life - 0.5);
                        }
                    }
                }
            }
            let k = ((b.life - b.age) * 3.0).min(1.0);
            self.batch.bits.push([
                b.p.extend(0.0).to_array(),
                (b.size * k).extend(0.0).to_array(),
                Quat::from_axis_angle(b.axis, b.turn).to_array(),
                b.c.extend(0.0).to_array(),
                b.v.extend(0.0).to_array(),
            ]);
        }
    }

    /// Particles of each kind of weather to draw.
    pub fn weather(&self) -> impl Iterator<Item = u32> + '_ {
        self.air.iter().map(|a| if a.gain > 0.003 { a.shown } else { 0 })
    }

    pub fn uniform(&self, eye: &Eye, w: f32, h: f32) -> Uniform {
        let mut wx = [Weather { size: [1.0; 4], off: [0.0; 4], fall: [0.0; 4] }; 2];
        for (w, a) in wx.iter_mut().zip(&self.air) {
            w.size = a.size.extend(a.r).to_array();
            w.off = a.off.extend(a.gain).to_array();
            w.fall = a.fall.extend(a.kind).to_array();
        }
        let lamp = 1.0 / self.exposure.max(0.05);
        let k = self.flash * lamp * if self.night { 2.2 } else { 0.5 };
        let beam = if !self.night { 0.0 } else { (if self.mist < 0.2 { 0.0003 } else { 0.0009 }) + 0.002 * self.mist };
        let g = if self.snow { [0.72, 0.77, 0.84] } else { [0.3, 0.24, 0.16] };
        Uniform {
            camv: self.camv.extend(eye.near).to_array(),
            res: [w, h, eye.k, beam],
            gnd: [g[0], g[1], g[2], 9.0 * lamp],
            heads: std::array::from_fn(|i| self.ribbons[i].seq as f32),
            flash: self.flash_at.extend(1.0).to_array(),
            flashc: [k, k * 0.45, k * 0.13, 0.0],
            wx,
        }
    }
}

/// A rough pebble: positions and normals of an uneven icosphere.
pub fn pebble() -> Vec<[f32; 6]> {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let v = [
        [-1., t, 0.], [1., t, 0.], [-1., -t, 0.], [1., -t, 0.], [0., -1., t], [0., 1., t],
        [0., -1., -t], [0., 1., -t], [t, 0., -1.], [t, 0., 1.], [-t, 0., -1.], [-t, 0., 1.],
    ]
    .map(|v| Vec3::from(v).normalize());
    const F: [usize; 60] = [
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3,
        4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];
    let dent = |p: Vec3| {
        let r = |v: f32| (v * 9.0).round() as i32;
        p * (0.72 + 0.5 * hash(r(p.x), r(p.y) + 40, r(p.z) + 90)) * Vec3::new(1.0, 0.8, 1.0)
    };
    let mut out = vec![];
    for f in F.chunks(3) {
        let [a, b, c] = [v[f[0]], v[f[1]], v[f[2]]];
        let [d, e, g] = [(a + b).normalize(), (b + c).normalize(), (c + a).normalize()];
        for t in [[a, d, g], [d, b, e], [g, e, c], [d, e, g]] {
            let q = t.map(dent);
            let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(t[0]);
            for (p, s) in q.into_iter().zip(t) {
                let n = (n + s).normalize();
                out.push([p.x, p.y, p.z, n.x, n.y, n.z]);
            }
        }
    }
    out
}

fn hash(s: i32, t: i32, e: i32) -> f32 {
    let i = s.wrapping_mul(374761393) ^ t.wrapping_mul(668265263) ^ e.wrapping_mul(1274126177);
    let i = (i ^ ((i as u32) >> 13) as i32).wrapping_mul(1274126177);
    ((i ^ ((i as u32) >> 16) as i32) as u32 as f64 / 4294967296.0) as f32
}

const W: usize = 48;
/// Repeating three-dimensional noise, 0 to 1.
fn cloud(seed: i32) -> Vec<f32> {
    let mut t = vec![0.0f32; W * W * W];
    let (mut r, mut o) = (4usize, 1.0f32);
    for n in 0..4 {
        let a: Vec<f32> = (0..r * r * r).map(|c| hash(c as i32, n, seed)).collect();
        let ax: Vec<(usize, usize, f32)> = (0..W)
            .map(|c| {
                let f = c as f32 / W as f32 * r as f32;
                let (l, u) = (f as usize, f.fract());
                (l % r, (l + 1) % r, u * u * (3.0 - 2.0 * u))
            })
            .collect();
        for z in 0..W {
            for y in 0..W {
                for x in 0..W {
                    let (x0, x1, fx) = ax[x];
                    let (y0, y1, fy) = ax[y];
                    let (z0, z1, fz) = ax[z];
                    let g = |z: usize, y: usize| a[(z * r + y) * r + x0] * (1.0 - fx) + a[(z * r + y) * r + x1] * fx;
                    let p = |z: usize| g(z, y0) * (1.0 - fy) + g(z, y1) * fy;
                    t[(z * W + y) * W + x] += o * (p(z0) * (1.0 - fz) + p(z1) * fz);
                }
            }
        }
        r *= 2;
        o *= 0.55;
    }
    let (lo, hi) = t.iter().fold((9f32, -9f32), |(a, b), v| (a.min(*v), b.max(*v)));
    t.iter_mut().for_each(|v| *v = (*v - lo) / (hi - lo));
    t
}

/// Eight puffs of smoke lit from six sides, in two pictures of four by two.
pub fn sprites() -> [Vec<Img>; 2] {
    const S: usize = 88;
    const O: usize = S * 5 / 8;
    let t = cloud(5);
    let c = |u: f32, p: f32, g: f32| {
        let f = |v: f32| {
            let v = v.rem_euclid(W as f32).min(W as f32 - 0.001);
            (v as usize, (v as usize + 1) % W, v.fract())
        };
        let ((x0, x1, x), (y0, y1, y), (z0, z1, z)) = (f(u), f(p), f(g));
        let l = |z: usize, y: usize| t[(z * W + y) * W + x0] * (1.0 - x) + t[(z * W + y) * W + x1] * x;
        let p = |z: usize| l(z, y0) * (1.0 - y) + l(z, y1) * y;
        p(z0) * (1.0 - z) + p(z1) * z
    };
    let c = &c;
    let one = &|u: usize| {
        let (p, g, m) = (hash(u as i32, 1, 9) * 48.0, hash(u as i32, 2, 9) * 48.0, hash(u as i32, 3, 9) * 48.0);
        let (splash, steam) = (u == SPLASH as usize, u == STEAM as usize);
        let x = if splash { 20.0 } else if steam { 15.0 } else { 17.0 + 5.0 * hash(u as i32, 4, 9) };
        let b = 0.88 + 0.24 * hash(u as i32, 5, 9);
        let mut l = vec![0.0f32; S * S * O];
        for z in 0..O {
            for y in 0..S {
                for q in 0..S {
                    let e = (q as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                    let k = (y as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                    let w = ((z as f32 + 0.5) / O as f32 * 2.0 - 1.0) * 0.92;
                    let d = (e * e * b + k * k / b + w * w).sqrt();
                    if d > 0.99 {
                        continue;
                    }
                    let mut i = if splash {
                        let a = c(p + e * 7.0 + 3.0, g + k * 26.0, m + w * 6.0);
                        let r = 1.0 - (2.0 * c(p + e * 11.0, g + k * 40.0, m + w * 9.0) - 1.0).abs();
                        (0.62 - d * 0.85 + (a - 0.5) * 1.5 + (r - 0.6) * 0.9) * 3.0
                    } else {
                        let a = 1.0 - (2.0 * c(p + e * x, g + k * x, m + w * x) - 1.0).abs();
                        let r = c(p + 9.0 + e * x * 2.3, g + k * x * 2.3, m + w * x * 2.3);
                        let o = c(p + e * x * 0.5, g + 5.0 + k * x * 0.5, m + w * x * 0.5);
                        if steam {
                            (0.74 - d * 0.9 + (o - 0.5) * 1.6 + (r - 0.5) * 0.8 + (a - 0.5) * 0.3) * 1.5
                        } else {
                            (0.66 - d + (a - 0.5) * 0.62 + (r - 0.5) * 0.34 + (o - 0.5) * 0.55) * 2.9
                        }
                    };
                    i *= ((1.0 - d) / 0.12).min(1.0);
                    l[(z * S + y) * S + q] = i.clamp(0.0, 1.0);
                }
            }
        }
        let y = if splash { 5.0 } else { 8.5 } / S as f32;
        let w = y * S as f32 / O as f32 * 0.92;
        let pass = |m: f32| 0.74 * (-m).exp() + 0.26 * (-m * 0.22).exp();
        // Light left after crossing the puff along each axis, from either end.
        let mut h = vec![vec![0.0f32; S * S * O]; 6];
        for (axis, (n, step, len)) in [(S, 1, y), (S, S, y), (O, S * S, w)].into_iter().enumerate() {
            for i in 0..S * S * O {
                if (i / step) % n != 0 {
                    continue;
                }
                let (mut a, mut b) = (0.0, 0.0);
                for k in 0..n {
                    let f = i + (n - 1 - k) * step;
                    a += l[f] * len;
                    h[axis][f] = pass(a);
                    b += l[i + k * step] * len;
                    h[axis + 3][i + k * step] = pass(b);
                }
            }
        }
        let mut out = [vec![0u8; S * S * 4], vec![0u8; S * S * 4]];
        for at in 0..S * S {
            let (mut d, mut r, mut sum) = (1.0f32, [0.0f32; 6], 0.0f32);
            for z in (0..O).rev() {
                let i = at + z * S * S;
                if l[i] <= 0.0 {
                    continue;
                }
                let t = (-l[i] * w * 0.62).exp();
                let k = d * (1.0 - t);
                (0..6).for_each(|n| r[n] += k * h[n][i]);
                sum += k;
                d *= t;
            }
            let e = ((at % S) as f32 + 0.5) / S as f32 * 2.0 - 1.0;
            let k = ((at / S) as f32 + 0.5) / S as f32 * 2.0 - 1.0;
            for n in 0..6 {
                out[n / 3][at * 4 + n % 3] = if sum > 0.004 { (r[n] / sum * 255.0).min(255.0) as u8 } else { 150 };
            }
            out[0][at * 4 + 3] = ((1.0 - d) * 1.12 * 255.0).min(255.0) as u8;
            let f = 0.5 * c(p + e * 30.0, g + k * 30.0, 7.0) + 0.75 * (1.0 - e.hypot(k));
            out[1][at * 4 + 3] = (f.clamp(0.0, 1.0) * 255.0) as u8;
        }
        out
    };
    let all: Vec<_> = std::thread::scope(|s| {
        let j: Vec<_> = (0..8).map(|u| s.spawn(move || one(u))).collect();
        j.into_iter().map(|j| j.join().unwrap()).collect()
    });
    std::array::from_fn(|k| {
        let mut data = vec![0u8; S * 4 * S * 2 * 4];
        for (u, i) in all.iter().enumerate() {
            for y in 0..S {
                let to = ((u / 4 * S + y) * S * 4 + u % 4 * S) * 4;
                data[to..to + S * 4].copy_from_slice(&i[k][y * S * 4..(y + 1) * S * 4]);
            }
        }
        tex::mips(Img { w: S as u32 * 4, h: S as u32 * 2, data }, false)
    })
}
