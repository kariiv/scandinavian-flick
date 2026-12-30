//! The car: tyres, suspension, drivetrain, driver aids and contact, stepped at 120 Hz.
//!
//! World axes are x, y up, z. Car axes are x left, y up, z forward. Wheels are FL, FR, RL, RR.
mod contact;
pub mod damage;
pub mod faults;
pub mod frame;
pub mod parts;
mod plate;
pub mod pose;
pub mod skin;
mod tread;
pub mod wreck;

use crate::data::{Car, TyreSet, SURFACES as MODEL};
use crate::jsmath::*;
use crate::stage::{pools::FILM, soil, Stage, SURFACES};
use contact::box_cylinder;
use damage::{Damage, Effects, FaultRng};
use faults::Fault;

const G: f64 = 9.81;
const AIR: f64 = 1.2;
const RPM: f64 = 60.0 / (2.0 * std::f64::consts::PI);
const SUBSTEPS: f64 = 480.0;
const MAX_SOLIDS: usize = 64;
/// Body points below this index can touch the ground with the car upright.
const LOW: usize = 10;
const BODY: usize = 22;
/// Body points plus one stub per missing wheel.
const POINTS: usize = BODY + 4;

fn ease(s: f64) -> f64 {
    let s = clamp01(s);
    s * s * (3.0 - 2.0 * s)
}

/// How hard a surface feels to the bodywork.
fn hardness(surf: u8) -> f64 {
    let k = MODEL.model[surf as usize].bk;
    if k < 5e4 { 0.35 } else if k < 14e4 { 0.7 } else { 1.0 }
}

fn curve(c: &[[f64; 2]], rpm: f64) -> f64 {
    if rpm <= c[0][0] {
        return c[0][1] * f64::max(0.0, rpm / c[0][0]);
    }
    for w in c.windows(2) {
        if rpm < w[1][0] {
            return w[0][1] + (w[1][1] - w[0][1]) * (rpm - w[0][0]) / (w[1][0] - w[0][0]);
        }
    }
    c[c.len() - 1][1]
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub abs: f64,
    pub tc: f64,
    pub stability: f64,
    pub steer_assist: f64,
    pub auto_gear: bool,
    pub damage: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { abs: 1.0, tc: 0.5, stability: 0.5, steer_assist: 1.0, auto_gear: true, damage: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub steer: f64,
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    pub clutch: f64,
    pub gear_up: bool,
    pub gear_down: bool,
    /// Pedals and stick rather than keys.
    pub analog: bool,
    /// Steering goes straight to the wheels.
    pub raw: bool,
}

/// Garage choices, as offsets from the car's defaults.
#[derive(Clone, Copy, Debug)]
pub struct Setup {
    pub ride_height: f64,
    pub final_drive: f64,
    pub diff_lock: f64,
    pub brake_front: f64,
}

#[derive(Clone, Debug)]
pub enum EventKind {
    Shift { from: i32, to: i32 },
    /// Exhaust backfire.
    Pop,
    Land { air: f64, speed: f64 },
    Hit { solid: Option<usize>, dv: f64, speed: f64, surf: Option<u8>, launch: Option<[f64; 3]>, spin: [f64; 3], by: Blow },
    Scrape { solid: Option<usize>, speed: f64, surf: Option<u8>, steel: bool },
    Roll,
    Stall,
    /// Metal folding.
    Crunch { solid: Option<usize>, dv: f64, speed: f64, slide: f64, surf: Option<u8> },
    Puncture { wheel: usize },
    WheelOff { wheel: usize, omega: f64 },
    Fault { id: Fault, level: u8 },
    /// The starter after a stall.
    Start { fail: bool },
    /// The crew gets out to push.
    Push,
    /// A window breaks, or the windscreen crazes.
    Glass { name: &'static str, shattered: bool, area: f64 },
    /// A part comes loose or off.
    Part { name: &'static str, hanging: bool, mass: f64, size: f64, sheet: &'static str },
    /// A loose part hits something.
    Clank { name: &'static str, v: f64, mass: f64, size: f64, sheet: &'static str, surf: Option<u8>, solid: Option<usize> },
    /// A hanging part knocks against the car.
    Rattle { name: &'static str, v: f64, mass: f64, sheet: &'static str },
    /// A part slides over the ground.
    Drag { name: &'static str, v: f64, sheet: &'static str, surf: u8, hanging: bool, mass: f64, size: f64 },
}
/// What took a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Body,
    Frame,
    Tyre,
}
#[derive(Clone, Debug)]
pub struct Event {
    pub kind: EventKind,
    pub strength: f64,
    pub pos: [f64; 3],
    pub normal: [f64; 3],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Engine {
    pub rpm: f64,
    pub throttle: f64,
    pub load: f64,
    pub boost: f64,
    pub gear: i32,
    pub shifting: bool,
    pub limiter: bool,
    pub als: bool,
    pub torque: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    pub steer: f64,
    pub spin: f64,
    pub omega: f64,
    pub comp: f64,
    pub hub: [f64; 3],
    pub contact: bool,
    pub load: f64,
    pub slip_ratio: f64,
    pub slip_angle: f64,
    pub slide: f64,
    pub surf: u8,
    /// What else is in the ground there.
    pub mix: soil::Mix,
    /// Metres of water it runs through, in rain.
    pub pool: f64,
    pub pos: [f64; 3],
    pub normal: [f64; 3],
    pub punctured: bool,
    pub camber: f64,
    pub brake: f64,
    pub wear: f64,
    pub bent: f64,
    pub lost: bool,
}

/// What is left of a tyre's grip as it rides up on the water at speed. Stones reach through it.
fn afloat(pool: f64, speed: f64, surf: usize) -> f64 {
    if pool <= FILM {
        return 1.0;
    }
    let (most, from) = if surf == 6 { (0.5, 17.0) } else { (0.42, 13.0) };
    1.0 - most * smooth(FILM, 0.022, pool) * smooth(from, 32.0, speed)
}

/// Rotation matrix whose columns are the car's left, up and forward axes.
#[derive(Clone)]
struct Axes {
    l: [f64; 3],
    u: [f64; 3],
    f: [f64; 3],
}
impl Axes {
    #[inline]
    fn new(q: &[f64; 4]) -> Axes {
        let [x, y, z, w] = *q;
        Axes {
            l: [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
            u: [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
            f: [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
        }
    }
    #[inline]
    fn world(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        std::array::from_fn(|i| self.l[i] * x + self.u[i] * y + self.f[i] * z)
    }
}
#[inline]
fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Per-wheel working values of one substep.
#[derive(Clone, Copy, Default)]
struct Tyre {
    r: [f64; 3],
    c: [f64; 3],
    f: [f64; 3],
    s: [f64; 3],
    tvx: f64,
    tvy: f64,
    secx: f64,
    secy: f64,
    dx: f64,
    dy: f64,
    cl: f64,
    ply: f64,
    drag: f64,
    kn: f64,
    cn: f64,
    fu: f64,
    fs: f64,
    kk: f64,
    cc: f64,
    old: f64,
}

/// Last good state, restored if the simulation blows up.
#[derive(Clone, Copy, Default)]
struct Good {
    cg: [f64; 3],
    q: [f64; 4],
    comp: [f64; 4],
}

#[derive(Clone)]
pub struct Vehicle {
    pub car: &'static Car,
    pub settings: Settings,
    /// Origin of the model: on the ground, mid-wheelbase.
    pub pos: [f64; 3],
    pub quat: [f64; 4],
    pub vel: [f64; 3],
    pub angvel: [f64; 3],
    /// Smoothed acceleration in car axes.
    pub accel: [f64; 3],
    pub speed: f64,
    pub forward_speed: f64,
    pub beta: f64,
    pub yaw_rate: f64,
    pub path_rate: f64,
    pub time: f64,
    pub air_time: f64,
    pub grounded: u32,
    pub up_y: f64,
    /// Held on the start line.
    pub hold: bool,
    pub steer_wheel: f64,
    pub steer_angle: f64,
    pub front_dir: f64,
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    pub aligning: f64,
    pub events: Vec<Event>,
    pub engine: Engine,
    pub wheels: [Wheel; 4],
    pub cg: [f64; 3],
    pub gear: i32,
    pub turbo: f64,
    pub tc_f: f64,
    pub abs_f: [f64; 4],
    pub comp: [f64; 4],
    pub om: [f64; 4],
    pub effects: Effects,
    /// What the road has left on the car: dust, mud, snow.
    pub dirt: [f64; 3],
    /// The road is wet.
    pub rain: bool,
    fault_rng: FaultRng,
    /// `None` only while it is at work.
    dmg: Option<Box<Damage>>,

    cd: [f64; 4],
    ux: [f64; 4],
    uy: [f64; 4],
    spin: [f64; 4],
    gn: [[f64; 3]; 4],
    mu: [f64; 4],
    n: [f64; 4],
    nn: [f64; 4],
    surf_w: [u8; 4],
    steer_w: [f64; 4],
    pub toe: [f64; 4],
    camb: [f64; 4],
    kap: [f64; 4],
    alp: [f64; 4],
    sld: [f64; 4],
    rho_y: [f64; 4],
    mu_n: [f64; 4],
    fy1: [f64; 4],
    pen: [f64; 4],
    ie: [f64; 4],
    wf: [f64; 4],
    br_t: [f64; 4],
    lam_b: [f64; 4],
    stub: [f64; 4],
    punct: [bool; 4],
    ty: [Tyre; 4],
    lam_c: f64,
    lam_f: f64,
    lam_m: f64,
    lam_r: f64,
    we: f64,
    dwe: f64,
    m: f64,
    ms: f64,
    cgy: f64,
    cgz: f64,
    inertia: [f64; 3],
    wx: [f64; 4],
    wz: [f64; 4],
    mw: [f64; 4],
    fs0: [f64; 4],
    n0: [f64; 4],
    r0: [f64; 4],

    // Body points and the ground under them.
    b: [[f64; 3]; POINTS],
    bh: [f64; POINTS],
    bn: [[f64; 3]; POINTS],
    bg: [[f64; 2]; POINTS],
    bs: [u8; POINTS],
    bon: [bool; POINTS],
    active: Vec<usize>,
    box_lo: [f64; 3],
    box_hi: [f64; 3],
    steep: u32,

    k_steer: f64,
    k_thr: f64,
    k_brk: f64,
    delta: f64,
    thr_e: f64,
    te: f64,
    cl_cap: f64,
    shift_t: f64,
    since_shift: f64,
    last_up: bool,
    lift_t: f64,
    rev_t: f64,
    lim_t: f64,
    pop_t: f64,
    prev_up: bool,
    prev_dn: bool,
    reverse_mode: bool,
    assist_m: f64,
    hb_cut: bool,
    scrape_t: f64,
    hit_t: f64,
    rolled: bool,
    stalled: bool,
    rnd: i32,
    tick: u32,
    pv: [f64; 3],
    sol: Vec<usize>,
    good: Good,
    pub restored: u32,
    tyre_grip: [f64; 8],
    /// Tyres for asphalt: they give most at a small angle, so the steering keeps closer to it.
    slick: bool,
    wear_rate: f64,
    pub puncture_rate: f64,
    pub wear: [f64; 4],
    ax_f: f64,
    ax_r: f64,
    slide_t: f64,
    ride_h: f64,
    final_k: f64,
    diff_k: f64,
    bias: f64,
    s_mu: [f64; 8],
    /// What the wheels stand on, where the ground is mixed.
    mix_w: [soil::Mix; 4],
    pool_w: [f64; 4],
    feel: [Option<soil::Feel>; 4],
    s_drag: [f64; 8],
    s_pl: [f64; 8],
    vf: f64,
    vl: f64,
    wy: f64,
    /// Body points and box ends of a straight car.
    b0: [[f64; 3]; POINTS],
    box_z0: [f64; 2],
    /// Overall gear ratio, and its share to each front and rear wheel.
    ratio: f64,
    a_f: f64,
    a_r: f64,
}

fn body_points(car: &Car, wx: &[f64; 4], wz: &[f64; 4]) -> [[f64; 3]; POINTS] {
    let t = &car.body;
    let (e, i, n, r, o) = (t.w / 2.0, t.l / 2.0, t.h, t.clearance, car.wheelbase / 2.0);
    let base: [[f64; 3]; BODY] = [
        [e - 0.14, 0.26, i - 0.1],
        [-(e - 0.14), 0.26, i - 0.1],
        [0.0, r + 0.02, o + 0.12],
        [0.42, r, 0.35],
        [-0.42, r, 0.35],
        [0.0, r + 0.02, -o + 0.25],
        [e - 0.05, 0.22, 0.0],
        [-(e - 0.05), 0.22, 0.0],
        [e - 0.14, 0.32, -i + 0.08],
        [-(e - 0.14), 0.32, -i + 0.08],
        [e * 0.8, 0.86, i - 0.42],
        [-e * 0.8, 0.86, i - 0.42],
        [e * 0.66, n - 0.03, 0.3],
        [-e * 0.66, n - 0.03, 0.3],
        [e * 0.66, n - 0.02, -0.8],
        [-e * 0.66, n - 0.02, -0.8],
        [e - 0.02, 0.72, 0.1],
        [-(e - 0.02), 0.72, 0.1],
        [e * 0.8, 0.92, -i + 0.15],
        [-e * 0.8, 0.92, -i + 0.15],
        [e * 0.62, t.wing_y, t.wing_z],
        [-e * 0.62, t.wing_y, t.wing_z],
    ];
    std::array::from_fn(|k| {
        let p = if k < BODY {
            base[k]
        } else {
            let c = k - BODY;
            [wx[c] - sign(wx[c]) * 0.09, car.wheel.radius - 0.13, wz[c]]
        };
        [p[0], p[1] - car.cg.y, p[2] - car.cg.z]
    })
}

impl Vehicle {
    pub fn new(car: &'static Car, stage: &Stage, settings: Settings) -> Vehicle {
        let a = car.wheelbase;
        let m = car.mass + car.crew;
        let ms = m - (2.0 * car.wheel.unsprung_f + 2.0 * car.wheel.unsprung_r);
        let wx = [car.track_f / 2.0, -car.track_f / 2.0, car.track_r / 2.0, -car.track_r / 2.0];
        let wz = [a / 2.0, a / 2.0, -a / 2.0, -a / 2.0];
        let mw = [car.wheel.unsprung_f, car.wheel.unsprung_f, car.wheel.unsprung_r, car.wheel.unsprung_r];
        let h = ms * G * (a / 2.0 + car.cg.z) / a / 2.0;
        let c = ms * G * (a / 2.0 - car.cg.z) / a / 2.0;
        let fs0 = [h, h, c, c];
        let n0: [f64; 4] = std::array::from_fn(|i| fs0[i] + mw[i] * G);
        let (e, i) = (car.body.w / 2.0, car.body.l / 2.0);
        let z = [0.0; 4];
        let mut v = Vehicle {
            car,
            settings,
            pos: [0.0; 3],
            quat: [0.0, 0.0, 0.0, 1.0],
            vel: [0.0; 3],
            angvel: [0.0; 3],
            dirt: [0.0; 3],
            rain: false,
            accel: [0.0; 3],
            speed: 0.0,
            forward_speed: 0.0,
            beta: 0.0,
            yaw_rate: 0.0,
            path_rate: 0.0,
            time: 0.0,
            air_time: 0.0,
            grounded: 4,
            up_y: 1.0,
            hold: false,
            steer_wheel: 0.0,
            steer_angle: 0.0,
            front_dir: 0.0,
            throttle: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            aligning: 0.0,
            events: vec![],
            engine: Engine { rpm: car.engine.idle, gear: 1, ..Engine::default() },
            wheels: [Wheel { normal: [0.0, 1.0, 0.0], ..Wheel::default() }; 4],
            cg: [0.0; 3],
            gear: 1,
            turbo: 0.0,
            tc_f: 1.0,
            abs_f: z,
            comp: z,
            om: z,
            effects: Effects::default(),
            fault_rng: FaultRng(1364835083),
            dmg: Some(Box::new(Damage::new(car, wx, wz, e - 0.02))),
            wy: 0.0,
            b0: body_points(car, &wx, &wz),
            box_z0: [-i - car.cg.z, i - car.cg.z],
            cd: z,
            ux: z,
            uy: z,
            spin: z,
            gn: [[0.0; 3]; 4],
            mu: z,
            n: z,
            nn: z,
            surf_w: [0; 4],
            steer_w: z,
            toe: z,
            camb: z,
            kap: z,
            alp: z,
            sld: z,
            rho_y: z,
            mu_n: z,
            fy1: z,
            pen: z,
            ie: z,
            wf: z,
            br_t: z,
            lam_b: z,
            stub: z,
            punct: [false; 4],
            ty: [Tyre::default(); 4],
            lam_c: 0.0,
            lam_f: 0.0,
            lam_m: 0.0,
            lam_r: 0.0,
            we: car.engine.idle / RPM,
            dwe: 0.0,
            m,
            ms,
            cgy: car.cg.y,
            cgz: car.cg.z,
            inertia: [car.inertia.pitch, car.inertia.yaw, car.inertia.roll],
            wx,
            wz,
            mw,
            fs0,
            n0,
            r0: n0.map(|v| car.wheel.radius + v / car.tyre.kv),
            b: body_points(car, &wx, &wz),
            bh: [-1e9; POINTS],
            bn: [[0.0, 1.0, 0.0]; POINTS],
            bg: [[0.0; 2]; POINTS],
            bs: [0; POINTS],
            bon: [false; POINTS],
            active: Vec::with_capacity(POINTS),
            box_lo: [-(e - 0.02), 0.16 - car.cg.y, -i - car.cg.z],
            box_hi: [e - 0.02, car.body.h - car.cg.y, i - car.cg.z],
            steep: 0,
            k_steer: 0.0,
            k_thr: 0.0,
            k_brk: 0.0,
            delta: 0.0,
            thr_e: 0.0,
            te: 0.0,
            cl_cap: 0.0,
            shift_t: 0.0,
            since_shift: 9.0,
            last_up: false,
            lift_t: 0.0,
            rev_t: 0.0,
            lim_t: 0.0,
            pop_t: 0.0,
            prev_up: false,
            prev_dn: false,
            reverse_mode: false,
            assist_m: 0.0,
            hb_cut: false,
            scrape_t: 0.0,
            hit_t: 0.0,
            rolled: false,
            stalled: false,
            rnd: 1234567,
            tick: 0,
            pv: [0.0; 3],
            sol: Vec::with_capacity(MAX_SOLIDS),
            good: Good::default(),
            restored: 0,
            tyre_grip: [1.0; 8],
            slick: false,
            wear_rate: 1.0,
            puncture_rate: 1.0,
            wear: z,
            ax_f: 1.0,
            ax_r: 1.0,
            slide_t: 0.0,
            ride_h: 0.0,
            final_k: 1.0,
            diff_k: 1.0,
            bias: car.brakes.bias,
            s_mu: [0.0; 8],
            mix_w: Default::default(),
            pool_w: [0.0; 4],
            feel: [None; 4],
            s_drag: [0.0; 8],
            s_pl: [0.0; 8],
            vf: 0.0,
            vl: 0.0,
            ratio: 0.0,
            a_f: 0.0,
            a_r: 0.0,
        };
        v.set_surfaces();
        v.reset(stage, stage.start_s as f64, 0.0);
        v
    }

    fn set_surfaces(&mut self) {
        for e in 0..8 {
            let s = &SURFACES[e];
            let base = MODEL.base[e].loose;
            self.s_mu[e] = s.mu * self.tyre_grip[e];
            self.s_drag[e] = s.drag;
            self.s_pl[e] =
                MODEL.model[e].plough * if base > 0.0 { clamp(s.loose / base, 0.3, 1.6) } else { 1.0 };
        }
    }

    pub fn set_tyre(&mut self, t: &TyreSet) {
        self.tyre_grip = t.grip;
        self.slick = t.course == "tarmac";
        self.rain = t.wet;
        self.wear_rate = t.wear;
        self.puncture_rate = t.puncture;
        self.wear = [0.0; 4];
        self.set_surfaces();
    }

    pub fn apply_setup(&mut self, t: &Setup) {
        self.ride_h = clamp(t.ride_height, -0.03, 0.03);
        self.final_k = clamp(t.final_drive, 0.8, 1.25);
        self.diff_k = 0.35 + 1.3 * clamp01(t.diff_lock);
        self.bias = clamp(self.car.brakes.bias + (t.brake_front - 0.62), 0.35, 0.8);
    }

    /// Places the car on the road at station `s`, `d` metres to the side.
    pub fn reset(&mut self, stage: &Stage, s: f64, d: f64) {
        let a = clamp(s, 0.0, stage.n as f64 - 1.001);
        let l = a as usize;
        let h = a - l as f64;
        let c = |v: &[f32]| v[l] as f64 + (v[l + 1] as f64 - v[l] as f64) * h;
        let (mut f, mut u) = (c(&stage.tx), c(&stage.tz));
        let p = hypot2(f, u);
        f /= p;
        u /= p;
        let x = c(&stage.x) - u * d;
        let z = c(&stage.z) + f * d;
        self.reset_at(stage, x, z, atan2(f, u));
    }

    pub fn reset_at(&mut self, stage: &Stage, t: f64, e: f64, yaw: f64) {
        let (l, h) = (sin(yaw), cos(yaw));
        let (c, f) = (h, -l);
        let u: [f64; 4] = std::array::from_fn(|i| {
            stage.ground(t + l * self.wz[i] + c * self.wx[i], e + h * self.wz[i] + f * self.wx[i]).h
        });
        let p = (u[0] + u[1] + u[2] + u[3]) / 4.0;
        let (mut d, mut v, mut x) = (l, (u[0] + u[1] - u[2] - u[3]) / 2.0 / self.car.wheelbase, h);
        let b = hypot(&[d, v, x]);
        d /= b;
        v /= b;
        x /= b;
        let (mut y, mut w, mut s) = (c, (u[0] + u[2] - u[1] - u[3]) / 2.0 / self.car.track_f, f);
        let m = y * d + w * v + s * x;
        y -= m * d;
        w -= m * v;
        s -= m * x;
        let b = hypot(&[y, w, s]);
        y /= b;
        w /= b;
        s /= b;
        let up = [v * s - x * w, x * y - d * s, d * w - v * y];
        self.set_basis([y, w, s], up, [d, v, x]);
        self.cg = [
            t + up[0] * self.cgy + d * self.cgz,
            p + up[1] * self.cgy + v * self.cgz + self.ride_h,
            e + up[2] * self.cgy + x * self.cgz,
        ];
        self.vel = [0.0; 3];
        self.angvel = [0.0; 3];
        self.comp = [-self.ride_h; 4];
        self.cd = [0.0; 4];
        self.om = [0.0; 4];
        self.ux = [0.0; 4];
        self.uy = [0.0; 4];
        self.lam_b = [0.0; 4];
        self.gn = [[0.0, 1.0, 0.0]; 4];
        self.n = self.n0;
        self.abs_f = [1.0; 4];
        self.zero_clutches();
        self.we = self.car.engine.idle / RPM;
        self.turbo = 0.0;
        self.thr_e = 0.0;
        self.te = 0.0;
        self.cl_cap = 0.0;
        self.tc_f = 1.0;
        self.gear = 1;
        self.shift_t = 0.0;
        self.since_shift = 9.0;
        self.k_steer = 0.0;
        self.k_thr = 0.0;
        self.k_brk = 0.0;
        self.delta = 0.0;
        self.reverse_mode = false;
        self.rev_t = 0.0;
        self.air_time = 0.0;
        self.rolled = false;
        self.path_rate = 0.0;
        self.assist_m = 0.0;
        self.ax_f = 1.0;
        self.ax_r = 1.0;
        self.slide_t = 0.0;
        self.active.clear();
        self.sol.clear();
        self.hb_cut = false;
        self.bh = [-1e9; POINTS];
        self.bon = [false; POINTS];
        self.accel = [0.0; 3];
        self.with_damage(|d, v| d.moved(v));
        self.surf_w = [0; 4];
        self.mix_w = Default::default();
        self.pool_w = [0.0; 4];
        self.feel = [None; 4];
        self.mu = [0.0; 4];
        // Let it settle on its springs.
        let hold = self.hold;
        let events = self.events.len();
        self.hold = true;
        for _ in 0..90 {
            self.step(stage, 1.0 / 120.0, None);
        }
        self.hold = hold;
        self.events.truncate(events);
        self.vel = [0.0; 3];
        self.angvel = [0.0; 3];
        self.cd = [0.0; 4];
        self.save_good();
        self.outputs(0.0);
    }

    /// Before a step: puts the car where another one is that is driven elsewhere. The step then finds what its
    /// wheels do there.
    pub fn guide(&mut self, pos: [f64; 3], quat: [f64; 4], vel: [f64; 3], angvel: [f64; 3], gear: i32, rpm: f64) {
        let ax = Axes::new(&quat);
        self.quat = quat;
        self.cg = std::array::from_fn(|i| pos[i] + ax.u[i] * self.cgy + ax.f[i] * self.cgz);
        let r: [f64; 3] = std::array::from_fn(|i| self.cg[i] - pos[i]);
        let w = angvel;
        let more = [w[1] * r[2] - w[2] * r[1], w[2] * r[0] - w[0] * r[2], w[0] * r[1] - w[1] * r[0]];
        (self.vel, self.angvel) = (std::array::from_fn(|i| vel[i] + more[i]), angvel);
        (self.gear, self.shift_t, self.we) = (gear, 0.0, rpm / RPM);
    }

    /// Whether the engine can still move the car.
    pub fn drives(&self) -> bool {
        let (f, k) = (&self.damage().faults, &self.effects);
        let gone = |i: usize| k.lost[i] || f.h[faults::at(faults::SHAFT, i)] > 0.85;
        let rear = f.h[faults::DRIVESHAFT] > 0.8 || f.h[faults::DIFF_R] > 0.9 || gone(2) && gone(3);
        let front = self.car.diff.split != 0.0 && !(gone(0) && gone(1));
        let engine = f.dead.is_none() && f.h[faults::ENGINE] < 0.92 && !f.no_start;
        engine && f.h[faults::GEARBOX] < 0.97 && (front || !rear) && k.n_lost < 2
    }
    pub fn damage(&self) -> &Damage {
        self.dmg.as_ref().unwrap()
    }
    /// Gives the car bodywork that dents and comes off; without it only the structure bends.
    pub fn fit_skin(&mut self, without: &[&str]) {
        self.with_damage(|d, v| d.fit(v, without));
    }
    /// The parts of the body, for drawing.
    pub fn bodywork(&mut self) -> Option<(&mut skin::Skin, &mut parts::Parts)> {
        let d = self.dmg();
        Some((d.skin.as_deref_mut()?, d.parts.as_deref_mut()?))
    }
    /// Gets the bodywork ready for a picture `t` of the way through the last step; the car must
    /// already be where it is drawn.
    pub fn dress(&mut self, t: f64) {
        let (pos, quat) = (self.pos, self.quat);
        self.dmg().dress(t, pos, quat);
    }
    /// Rear and front ends of the car, from the centre of gravity.
    pub fn damage_box(&self) -> [f64; 2] {
        [self.box_lo[2], self.box_hi[2]]
    }
    fn dmg(&mut self) -> &mut Damage {
        self.dmg.as_mut().unwrap()
    }
    /// Lets the damage model work on the rest of the car.
    fn with_damage(&mut self, f: impl FnOnce(&mut Damage, &mut Vehicle)) {
        let mut d = self.dmg.take().unwrap();
        f(&mut d, self);
        self.dmg = Some(d);
    }
    /// Dust and snow settle over kilometres, mud at once; water washes them off.
    fn soil(&mut self, t: f64) {
        let way = self.speed * t;
        let (mut dust, mut snow, mut water, mut mire, mut slide) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let near = |x: &mut f64, to: f64, k: f64| *x += (to - *x) * (1.0 - (-k).exp());
        for w in self.wheels.iter().filter(|w| w.contact) {
            water += if w.pool > FILM { 0.12 } else { 0.0 };
            match w.surf {
                7 => water += 0.25,
                3 => snow += 0.25,
                4 => snow += 0.075,
                5 => snow += 0.5,
                2 => dust += 0.0875,
                6 => {}
                _ => dust += 0.25 * (1.0 - (w.mix[soil::MUD] + w.mix[soil::CLAY]) as f64),
            }
            // As water does, but what splashes up stays.
            mire += 0.25 * (w.mix[soil::MUD] + 0.4 * w.mix[soil::CLAY]) as f64;
            slide += w.slide;
        }
        if self.rain {
            // Dust turns to mud, and the rain takes some of it away again.
            mire += dust * 0.12;
            dust = 0.0;
            near(&mut self.dirt[0], 0.0, way / 1500.0 + t / 40.0);
            near(&mut self.dirt[1], 0.12, t / 90.0);
        }
        let more = way * (1.0 + slide.min(40.0) * 0.035);
        let [d, m, s] = &mut self.dirt;
        near(d, 0.93, more * dust / 2600.0);
        if snow > 0.0 {
            near(s, 0.92, more * snow / 2300.0);
            near(d, 0.0, way / 9000.0);
        }
        if mire > 0.0 && self.speed > 3.0 {
            near(m, 0.9, way * mire / 160.0);
        }
        if water > 0.0 && self.speed > 3.0 {
            near(m, 0.62, way * water / 26.0);
            near(d, 0.25, way * water / 90.0);
            near(s, 0.0, way / 60.0);
        }
    }
    pub fn repair(&mut self) {
        self.dirt = [0.0; 3];
        self.with_damage(|d, v| d.repair(v));
        self.punct = [false; 4];
        for w in &mut self.wheels {
            w.punctured = false;
            w.lost = false;
        }
    }
    /// What is wrong with the car, or `None` when nothing is.
    pub fn wreck(&mut self) -> Option<wreck::Wreck> {
        let mut w = None;
        self.with_damage(|d, v| w = d.save(v));
        w
    }
    /// How many doors have come off.
    pub fn doors_off(&self) -> usize {
        let Some(p) = self.damage().parts.as_deref() else { return 0 };
        let all = skin::SkinData::get(&self.car.id).parts.iter().zip(&p.state);
        all.filter(|(n, s)| n.0.starts_with("door_") && matches!(s, Some(parts::State::Off))).count()
    }
    /// Damages the car as it was, except for the jobs that have been done since.
    pub fn set_wreck(&mut self, w: Option<&wreck::Wreck>, fixed: &[String]) {
        self.repair();
        let Some(w) = w.filter(|w| w.v == 1) else { return };
        // Nothing of this happens now, so nobody has to hear of it.
        let before = self.events.len();
        self.with_damage(|d, v| {
            d.load(v, w);
            if !fixed.is_empty() {
                d.mend(v, fixed);
            }
        });
        self.events.truncate(before);
    }
    fn lost_wheel(&mut self, t: usize) {
        self.wheels[t].lost = true;
        self.wheels[t].contact = false;
        self.n[t] = 0.0;
        self.nn[t] = 0.0;
        self.punct[t] = false;
        let at = std::array::from_fn(|k| self.cg[k] + self.ty[t].r[k]);
        self.emit(EventKind::WheelOff { wheel: t, omega: self.om[t] }, 1.0, at, [0.0, 1.0, 0.0]);
        self.om[t] = 0.0;
    }

    fn zero_clutches(&mut self) {
        self.lam_c = 0.0;
        self.lam_f = 0.0;
        self.lam_m = 0.0;
        self.lam_r = 0.0;
    }

    fn set_basis(&mut self, [t, e, i]: [f64; 3], [n, r, o]: [f64; 3], [a, l, h]: [f64; 3]) {
        let f = t + r + h;
        self.quat = if f > 0.0 {
            let u = (f + 1.0).sqrt() * 2.0;
            [(o - l) / u, (a - i) / u, (e - n) / u, u / 4.0]
        } else if t > r && t > h {
            let u = (1.0 + t - r - h).sqrt() * 2.0;
            [u / 4.0, (n + e) / u, (a + i) / u, (o - l) / u]
        } else if r > h {
            let u = (1.0 + r - t - h).sqrt() * 2.0;
            [(n + e) / u, u / 4.0, (l + o) / u, (a - i) / u]
        } else {
            let u = (1.0 + h - t - r).sqrt() * 2.0;
            [(a + i) / u, (l + o) / u, u / 4.0, (e - n) / u]
        };
    }

    fn emit(&mut self, kind: EventKind, strength: f64, pos: [f64; 3], normal: [f64; 3]) {
        if self.events.len() <= 63 {
            let strength = if strength.is_finite() { clamp01(strength) } else { 0.0 };
            self.events.push(Event { kind, strength, pos, normal });
        }
    }

    fn rand(&mut self) -> f64 {
        self.rnd = self.rnd.wrapping_mul(1103515245).wrapping_add(12345) & 2147483647;
        self.rnd as f64 / 2147483647.0
    }
    /// Friction under each tyre.
    pub fn grip(&self) -> [f64; 4] {
        self.mu
    }

    pub fn step(&mut self, stage: &Stage, t: f64, input: Option<&Input>) {
        if t.is_nan() || t <= 0.0 {
            return;
        }
        let t = t.min(0.05);
        self.time += t;
        self.tick = self.tick.wrapping_add(1);
        self.controls(t, input);
        self.near_ground(stage, t);
        let mut sol = std::mem::take(&mut self.sol);
        sol.clear();
        stage.solids_near(self.cg[0], self.cg[2], 2.9 + self.speed * t * 1.5, |id, _| {
            if sol.len() < MAX_SOLIDS {
                sol.push(id);
            }
        });
        self.sol = sol;
        let r = f64::max(1.0, (t * SUBSTEPS - 1e-6).ceil());
        let o = t / r;
        self.with_damage(|d, v| d.begin(v, stage, t));
        let before = self.vel;
        for _ in 0..r as usize {
            self.substep(stage, o);
            if !self.sol.is_empty() {
                self.solids(stage);
            }
            self.with_damage(|d, v| d.sub(v, o));
        }
        if self.pen.iter().any(|p| *p > 0.4) {
            self.unbury(stage);
        }
        if !self.is_sane() {
            self.restore();
        } else if self.tick & 31 == 0 {
            self.save_good();
        }
        self.pv = before;
        self.outputs(t);
        self.with_damage(|d, v| {
            d.end(v, stage, t);
            d.follow_hubs();
        });
        self.soil(t);
    }

    /// Lifts a car that has sunk into the ground.
    fn unbury(&mut self, stage: &Stage) {
        let h = stage.ground(self.cg[0], self.cg[2]).h;
        let i = h + if self.up_y > 0.5 { self.cgy } else { 0.75 } - self.cg[1];
        if i > 0.25 {
            self.dmg().lifted();
            self.cg[1] += i;
            if self.vel[1] < 0.0 {
                self.vel[1] = 0.0;
            }
            self.vel[0] *= 0.7;
            self.vel[2] *= 0.7;
            for w in &mut self.angvel {
                *w *= 0.4;
            }
            self.bh = [-1e9; POINTS];
            self.active.clear();
        }
        self.pen = [0.0; 4];
    }

    fn is_sane(&self) -> bool {
        let sum: f64 = [&self.cg[..], &self.vel, &self.angvel, &self.quat, &self.om, &[self.we], &self.comp]
            .iter()
            .flat_map(|a| a.iter())
            .sum();
        sum.is_finite() && self.vel.iter().all(|v| v.abs() < 200.0) && self.angvel.iter().all(|w| w.abs() < 60.0)
    }
    fn save_good(&mut self) {
        self.good = Good { cg: self.cg, q: self.quat, comp: self.comp };
    }
    fn restore(&mut self) {
        self.cg = self.good.cg;
        self.quat = self.good.q;
        self.comp = self.good.comp.map(|c| if c.is_finite() { clamp(c, -0.1, 0.1) } else { 0.0 });
        self.vel = [0.0; 3];
        self.angvel = [0.0; 3];
        self.cd = [0.0; 4];
        self.om = [0.0; 4];
        self.ux = [0.0; 4];
        self.uy = [0.0; 4];
        self.lam_b = [0.0; 4];
        self.abs_f = [1.0; 4];
        self.mu = [0.0; 4];
        self.we = self.car.engine.idle / RPM;
        self.zero_clutches();
        self.te = 0.0;
        self.turbo = 0.0;
        self.delta = 0.0;
        self.path_rate = 0.0;
        self.assist_m = 0.0;
        self.accel = [0.0; 3];
        self.with_damage(|d, v| d.moved(v));
        self.restored += 1;
    }

    /// Gearbox input speed implied by the wheels.
    fn w_in(&self) -> f64 {
        self.ratio * (self.a_f * (self.om[0] + self.om[1]) + self.a_r * (self.om[2] + self.om[3]))
    }

    fn controls(&mut self, t: f64, input: Option<&Input>) {
        let car = self.car;
        let en = &car.engine;
        let set = self.settings;
        let fin = |v: f64, lo: f64, hi: f64| if v.is_finite() { clamp(v, lo, hi) } else { 0.0 };
        let e = input.copied().unwrap_or(Input { analog: true, ..Input::default() });
        let c = fin(e.steer, -1.0, 1.0);
        let mut f = fin(e.throttle, 0.0, 1.0);
        let mut u = fin(e.brake, 0.0, 1.0);
        let p = fin(e.handbrake, 0.0, 1.0);
        let g = fin(e.clutch, 0.0, 1.0);
        let analog = e.analog;
        let up = e.gear_up && !self.prev_up;
        let down = e.gear_down && !self.prev_dn;
        self.prev_up = e.gear_up;
        self.prev_dn = e.gear_down;

        let ax = Axes::new(&self.quat);
        let l = dot(&self.vel, &ax.l);
        let o = dot(&self.vel, &ax.f);
        let n = dot(&self.angvel, &ax.u);
        let h = hypot2(l, o);
        let q = o.abs();
        self.vf = o;
        self.vl = l;
        self.wy = n;

        let auto = set.auto_gear;
        if auto && !self.hold {
            if self.reverse_mode {
                self.rev_t = if f > 0.1 && o > -0.8 { self.rev_t + t } else { 0.0 };
                if self.rev_t > 0.05 {
                    self.reverse_mode = false;
                    self.rev_t = 0.0;
                    self.shift(1);
                }
            } else {
                self.rev_t = if h < 0.6 && u > 0.5 && f < 0.1 && p < 0.1 { self.rev_t + t } else { 0.0 };
                if self.rev_t > 0.35 && self.shift_t <= 0.0 {
                    self.reverse_mode = true;
                    self.rev_t = 0.0;
                    self.shift(-1);
                }
            }
        } else if !auto {
            self.reverse_mode = false;
        }
        if self.reverse_mode {
            let gas = f;
            f = u * clamp((9.5 + o) / 2.5, 0.0, 1.0);
            u = gas;
        }
        if analog {
            self.k_thr = f;
            self.k_brk = u;
        } else {
            self.k_thr += clamp(f - self.k_thr, -t / 0.07, t / 0.16);
            self.k_brk += clamp(u - self.k_brk, -t / 0.06, t / 0.18);
        }
        let mut w = self.k_thr;
        let y = if self.hold { 1.0 } else { self.k_brk };
        self.handbrake = if self.hold { 1.0 } else { p };
        self.brake = y;

        // Steering.
        let k = &self.effects;
        let j = car.steer.lock * k.lock;
        let z = l + n * (car.wheelbase / 2.0 - self.cgz);
        let dir = if o > 1.5 { atan2(-z, o) * ease((o - 1.5) / 4.0) } else { 0.0 };
        self.front_dir = dir;
        let mut rate = car.steer.rate;
        let mut target;
        if e.raw {
            self.k_steer = c;
            target = c * j;
            rate = 4.5;
        } else {
            let help = set.steer_assist;
            if analog {
                self.k_steer = c * (0.65 + 0.35 * c.abs());
            } else {
                let x = ease(q / 32.0);
                let turn = 4.4 - 2.5 * x;
                let back = 6.0 - 1.6 * x;
                let s = self.k_steer;
                let lim = if c == 0.0 { back } else if s * c < 0.0 { back + turn * 0.6 } else { turn };
                self.k_steer = s + clamp(c - s, -lim * t, lim * t);
            }
            let sf = self.surf_w[0] as usize;
            let mu = self.feel[0].map_or(self.s_mu[sf], |f| f.mu);
            let most = car.wheelbase * mu * G * if self.slick { 1.0 } else { 1.15 } / f64::max(o * o, 1.0)
                + atan(MODEL.model[sf].py) * if analog { 1.1 } else { 0.95 };
            let reach = j + (j.min(most) - j) * if self.slick { 0.94 + 0.06 * clamp01(help) } else { clamp01(0.35 + 0.65 * help) };
            let counter = car.steer.counter * if analog { 0.48 + 0.24 * help } else { 0.48 + 0.52 * help };
            let s = self.k_steer;
            if analog {
                let x = l - n * (car.wheelbase / 2.0 + self.cgz);
                let we = if o > 1.5 { atan2(-x, o) * ease((o - 1.5) / 4.0) } else { 0.0 };
                target = s * (reach + if s * we > 0.0 { we.abs() * (1.0 - counter) } else { 0.0 })
                    + we * counter
                    + (n - self.path_rate) * 0.0012 * help * o.max(0.0);
            } else {
                target = s * (0.55 + 0.45 * s.abs()) * reach + dir * counter;
            }
            if !analog || help > 0.0 {
                rate *= 1.0 + 0.4 * help;
            }
        }
        target = clamp(target, -j, j);
        if k.on {
            target += k.pull;
            if k.play > 0.0 && (target - self.delta).abs() < k.play {
                target = self.delta;
            }
        }
        rate *= k.rate;
        self.delta += clamp(target - self.delta, -rate * t, rate * t);
        let lt = self.delta;
        let et = car.steer.ackermann * lt * lt * car.track_f / (2.0 * car.wheelbase);
        self.steer_w = [-(lt - et) + self.toe[0], -(lt + et) + self.toe[1], self.toe[2], self.toe[3]];
        if k.on {
            for i in 0..2 {
                if k.rod[i] {
                    self.steer_w[i] = k.flop[i];
                }
            }
        }
        self.steer_angle = lt;
        self.steer_wheel = lt * car.steer.ratio;

        // Load transfer shifts grip between the axles.
        {
            let front = self.n0[0] + self.n0[1];
            let rear = self.n0[2] + self.n0[3];
            let nf = self.n[0] + self.n[1];
            let nr = self.n[2] + self.n[3];
            let a = f64::min(1.0, t / 0.09);
            let mut b = 0.0;
            if nf + nr > 0.35 * (front + rear) {
                b = clamp(nf / (nf + nr) * (front + rear) / front - 1.0, -0.6, 0.6);
            }
            let gain = if b > 0.0 { 0.4 } else { 0.1 } * (1.0 - 0.8 * clamp01((h - 16.0) / 16.0));
            self.ax_f += (clamp(1.0 + gain * b, 0.8, 1.25) - self.ax_f) * a;
            self.ax_r += (clamp(1.0 - gain * b * front / rear, 0.88, 1.2) - self.ax_r) * a;
        }
        let stab = set.stability;
        if stab > 0.0 && self.grounded >= 2 && h > 5.0 && o > 0.0 {
            let slip = atan2(l, o).abs();
            let x = if analog { (slip - 0.34 + 0.3 * stab) / 0.25 } else { slip / 0.1 };
            self.slide_t = f64::max(self.slide_t - t * if analog { 1.7 } else { 0.8 }, clamp01(x));
            let gain = stab
                * (1.5 + 1.9 * clamp01((slip - 0.22) / 0.45))
                * clamp01((h - 5.0) / 8.0)
                * self.slide_t.max(clamp01(1.5 * stab - 0.75));
            self.assist_m = clamp(-(n - self.path_rate) * gain, -3.2, 3.2) * self.inertia[1];
        } else {
            self.assist_m = 0.0;
        }

        // Gearbox.
        self.since_shift += t;
        if self.shift_t > 0.0 {
            self.shift_t -= t;
            if self.shift_t < 0.0 {
                self.shift_t = 0.0;
            }
        }
        let radius = car.wheel.radius;
        let fin_drive = car.gears.final_drive * self.final_k;
        if self.shift_t <= 0.0 && !self.hold {
            if auto {
                if !self.reverse_mode {
                    self.auto_shift(t, w, y, o);
                }
            } else if up && self.gear < 6 && !(self.gear == -1 && o < -3.0) {
                self.shift(self.gear + 1);
            } else if down && self.gear > -1 {
                let to = self.gear - 1;
                let rpm = if to > 0 { o.abs() / radius * car.gears.ratios[to as usize - 1] * fin_drive * RPM } else { 0.0 };
                if if to > 0 { rpm < en.redline * 1.06 } else { to == 0 || o < 2.0 } {
                    self.shift(to);
                }
            }
        }
        let ratio = match self.gear {
            g if g > 0 => car.gears.ratios[g as usize - 1] * fin_drive,
            g if g < 0 => -car.gears.reverse * fin_drive,
            _ => 0.0,
        };
        self.ratio = ratio;
        self.hb_cut = self.handbrake > 0.25;
        let rwd = car.diff.split == 0.0;
        let split = if rwd { 0.0 } else if self.hb_cut { 1.0 } else { car.diff.split };
        self.a_f = split * 0.5;
        self.a_r = if self.effects.prop { 0.0 } else { (1.0 - split) * 0.5 };

        // Traction control.
        let mut slip = 0.0;
        if self.gear != 0 {
            let base = q.max(6.0);
            for i in 0..4 {
                if (if i < 2 { self.a_f } else { self.a_r }) > 0.0 && self.n[i] > 0.0 {
                    let x = (self.om[i].abs() * radius - q) / base;
                    if x > slip {
                        slip = x;
                    }
                }
            }
        }
        let tc = clamp01(set.tc);
        if tc > 0.0 && !self.hold {
            let sf = self.surf_w[2] as usize;
            let x = if analog { tc } else { f64::min(1.0, tc * 1.4) };
            let launch = clamp01(1.3 - q / 7.0) * clamp01(1.4 - self.delta.abs() * 7.0) * clamp01(self.s_mu[sf] * 1.4);
            let lim = MODEL.model[sf].px * (1.1 + 3.2 * (1.0 - x)) + (1.0 - x) * 0.15 + launch * 0.7;
            let mut cut =
                1.0 - clamp((slip - lim) / (lim + 0.25), 0.0, 0.85 - 0.35 * launch) * f64::min(1.0, x * 1.6);
            let b = self.beta.abs();
            let growing = if self.beta * (n - self.path_rate) > 0.0 { 1.0 } else { 0.0 };
            if h > 3.0 && b > 0.5 {
                cut *= 1.0
                    - clamp01((b - 0.5) / 0.4)
                        * if rwd { 0.85 } else { 0.5 }
                        * f64::min(1.0, x * 1.4)
                        * (0.35 + 0.65 * growing);
            }
            self.tc_f += (cut - self.tc_f) * f64::min(1.0, t * if cut < self.tc_f { 28.0 } else { 12.0 });
        } else {
            self.tc_f = 1.0;
        }
        w *= self.tc_f;

        // Engine.
        let we = self.we;
        let rpm = we * RPM;
        let lag = 1.0 / (0.35 + rpm / 5e3);
        self.thr_e += (w - self.thr_e) * f64::min(1.0, t / 0.025);
        let mut thr = self.thr_e;
        self.lim_t = f64::max(0.0, self.lim_t - t);
        let limit = if self.hold || (self.handbrake > 0.5 && h < 1.0) { en.launch_rpm } else { en.limiter };
        if rpm > limit {
            self.lim_t = 0.045;
        }
        let limited = self.lim_t > 0.0;
        let spool = if en.na < 1.0 { ease((rpm - 1700.0) / 2300.0) } else { 0.0 };
        let mut want = thr;
        let mut als = false;
        if en.als > 0.0 && rpm > 2800.0 && thr < 0.35 && (h > 5.0 || self.hold) {
            als = true;
            want = want.max(en.als);
        }
        if en.na < 1.0 {
            let x = if want > self.turbo { en.turbo_lag * lag } else { en.turbo_lag * 0.55 };
            self.turbo += (want - self.turbo) * f64::min(1.0, t / x.max(0.02));
        }
        let boost = if en.na < 1.0 { self.turbo } else { 1.0 };
        let mut torque = curve(&en.curve, rpm) * (en.na + (1.0 - en.na) * boost) * self.effects.torque;
        if self.effects.misfire > 0.0 && self.fault_rng.next() < self.effects.misfire {
            torque *= 0.15;
        }
        let drag = en.friction[0] + en.friction[1] * rpm + en.friction[2] * rpm * rpm;
        let mut te;
        if self.shift_t > 0.0 {
            let x = f64::max(en.idle / RPM, self.w_in().abs());
            te = clamp((x - we) * en.inertia / 0.02, -drag * 2.5, torque * 1.2);
            thr = if te > 0.0 { te / torque.max(1.0) } else { 0.0 };
        } else {
            te = if limited { 0.0 } else { torque * thr } - drag * (1.0 - thr) * if als { 0.45 } else { 1.0 };
            let idle = en.idle * (1.0 + if als { 0.4 } else { 0.0 });
            if rpm < idle * 1.08 {
                te += clamp01((idle * 1.05 - rpm) / 250.0) * 85.0 * if en.na < 1.0 { 1.0 } else { 0.6 };
            }
        }
        if rpm > en.limiter * 1.12 {
            te = te.min(-drag);
        }
        let k = &self.effects;
        if k.on {
            if !k.run {
                te = -drag * 2.5 - 8.0 - if k.jam { 500.0 } else { 0.0 };
                thr = 0.0;
            } else if k.friction > 1.0 {
                te -= drag * (k.friction - 1.0);
            }
        }
        self.te = te;
        self.engine.boost = if en.na < 1.0 { spool * self.turbo } else { 0.0 };
        self.engine.throttle = thr;
        self.engine.load = clamp01(if te > 0.0 { te / curve(&en.curve, 5e3).max(1.0) } else { 0.0 });
        self.engine.limiter = limited;
        self.engine.als = als;
        self.engine.torque = te;
        self.pop_t -= t;
        if self.pop_t <= 0.0
            && ((als && h > 5.0) || (thr < 0.05 && rpm > en.redline * 0.62 && self.rand() < 0.1))
        {
            self.pop_t = 0.06 + 0.16 * self.rand();
            let back = -car.body.l / 2.0;
            let strength = 0.4 + 0.6 * self.rand();
            let at = std::array::from_fn(|i| self.pos[i] + ax.f[i] * back + ax.u[i] * 0.3);
            self.emit(EventKind::Pop, strength, at, ax.f.map(|v| -v));
        }

        // Clutch.
        let w_in = self.w_in().abs();
        let mut clutch = 0.0;
        if ratio != 0.0 && self.shift_t <= 0.0 && !self.hold && !(self.hb_cut && (rwd || h < 1.5)) {
            let idle = en.idle / RPM;
            let first = if self.gear.abs() == 1 { 1.0 } else { 0.25 };
            let bite = idle * 1.15 + self.thr_e * first * (en.launch_rpm / RPM - idle * 1.15);
            let x = clamp((we - idle * 1.02) / f64::max(bite - idle * 1.02, idle * 0.25), 0.0, 1.4);
            let lock = ease((w_in / bite - 0.62) / 0.33);
            clutch = en.clutch
                * f64::max(
                    if self.thr_e > 0.02 || w_in > idle * 0.7 { x * x * 0.9 } else { 0.0 },
                    lock * if we > idle * 0.55 { 1.0 } else { 0.0 },
                );
        }
        // Who brakes without gas presses the clutch before the idling engine pushes the car on.
        if auto && self.slick && self.thr_e < 0.02 {
            clutch *= 1.0 - clamp01(y * 3.0) * ease((en.idle * 1.9 / RPM - w_in) / (en.idle * 0.5 / RPM));
        }
        clutch *= 1.0 - g;
        let k = &self.effects;
        if k.on && (k.no_drive || (!k.run && (o.abs() < 3.0 || k.jam))) {
            clutch = 0.0;
        }
        self.cl_cap = clutch;

        // Brakes with ABS.
        let foot = car.brakes.max * y;
        let hand = car.brakes.hand * self.handbrake;
        let abs = clamp01(set.abs);
        for i in 0..4 {
            let mut b = foot * if i < 2 { self.bias } else { 1.0 - self.bias } * 0.5;
            if abs > 0.0 && b > 0.0 && q > 2.5 && !self.hold {
                let px = self.feel[i].map_or(MODEL.model[self.surf_w[i] as usize].px, |f| f.model.px);
                let r = self.rho_y[i];
                let side = f64::max(0.12, 1.0 - r * r * 0.85).sqrt();
                let most = self.mu_n[i] * radius * 0.96 * side + 25.0;
                let x = 1.0 - clamp((-self.kap[i] - px * 1.1) / (px * 1.6), 0.0, 0.92);
                self.abs_f[i] += (x - self.abs_f[i]) * f64::min(1.0, t * if x < self.abs_f[i] { 60.0 } else { 18.0 });
                b += (b.min(most * self.abs_f[i]) - b) * abs;
            } else {
                self.abs_f[i] = 1.0;
            }
            if i > 1 {
                b += hand * 0.5;
            }
            if k.on {
                b = b * k.brake[i] * k.fluid + k.rub[i] * k.rub[i] * 2600.0;
            }
            self.br_t[i] = b;
            self.wheels[i].brake = b;
        }
    }

    fn shift(&mut self, mut t: i32) {
        let from = self.gear;
        if t == from {
            return;
        }
        let n = &self.effects;
        if n.on {
            if n.stuck {
                return;
            }
            while t > 0 && t < 7 && !n.gear[t as usize] {
                t += if t > from { 1 } else { -1 };
            }
            if t > 6 || t == from || (t < 1 && from > 0 && !n.gear[1] && from != 1) {
                self.since_shift = 0.0;
                return;
            }
        }
        let slow = n.shift;
        self.gear = t;
        self.since_shift = 0.0;
        self.last_up = t > from;
        self.shift_t = if t > from { self.car.gears.shift_up } else { self.car.gears.shift_down } * slow;
        if slow > 2.2 && self.fault_rng.next() < (slow - 2.2) * 0.12 {
            self.shift_t += 0.35;
        }
        self.emit(EventKind::Shift { from, to: t }, 0.5, self.pos, [0.0, 1.0, 0.0]);
    }

    fn auto_shift(&mut self, t: f64, thr: f64, brk: f64, v: f64) {
        let car = self.car;
        let a = self.gear;
        if a < 1 {
            self.shift(1);
            return;
        }
        let radius = car.wheel.radius;
        let h = &car.gears.ratios;
        let f = car.engine.shift_rpm;
        let mut u = 0.0;
        if self.effects.on {
            let mut x = 0.0;
            for b in 0..4 {
                if !self.effects.lost[b] && !self.effects.shaft[b] {
                    let y = if b < 2 { self.a_f } else { self.a_r };
                    u += self.om[b].abs() * y;
                    x += y;
                }
            }
            u = if x > 0.0 { u / x } else { v.abs() / radius };
        } else {
            for x in 0..4 {
                u += self.om[x].abs() * if x < 2 { self.a_f } else { self.a_r };
            }
        }
        u *= radius;
        let i = a as usize;
        let p = f64::max(v.abs(), u.min(0.8 * u + 0.2 * v.abs()) * 0.85);
        let g = car.gears.final_drive * self.final_k * RPM / radius;
        let m = u * h[i - 1] * g;
        let d = p * h[i - 1] * g;
        let lift = thr < 0.25;
        self.lift_t = if lift { self.lift_t + t } else { 0.0 };
        if a < 6 && self.since_shift > 0.16 && self.air_time < 0.25 {
            let x = if thr > 0.6 { f } else { f * (0.6 + 0.65 * thr) };
            let moving = v.abs() * h[i - 1] * g > f * if a == 1 { 0.45 } else { 0.66 };
            if !lift && m > x && self.we * RPM > x * 0.94 && moving {
                self.shift(a + 1);
                return;
            }
            if lift && brk < 0.05 && (m > f * 1.03 || (self.lift_t > 1.6 && m > f * 0.62)) && moving {
                self.shift(a + 1);
                return;
            }
        }
        if a > 1 && self.since_shift > if brk > 0.2 { 0.14 } else if self.last_up { 1.1 } else { 0.4 } {
            let x = d * h[i - 2] / h[i - 1];
            let b = if brk > 0.2 { f * 0.8 } else { f * (0.36 + 0.4 * clamp01(thr)) };
            if x < b {
                self.shift(a - 1);
            }
        }
    }

    /// Finds the ground under body points that are close to it.
    fn near_ground(&mut self, stage: &Stage, t: f64) {
        let ax = Axes::new(&self.quat);
        let steep = self.gn.iter().fold(f64::INFINITY, |m, n| m.min(n[1])) < 0.8 || self.steep > 0;
        let all = ax.u[1] < 0.86 || steep;
        self.steep = self.steep.saturating_sub(1);
        self.active.clear();
        for i in 0..if all { BODY } else { LOW } {
            let r = ax.world(self.b[i][0], self.b[i][1], self.b[i][2]);
            let p = [self.cg[0] + r[0], self.cg[1] + r[1], self.cg[2] + r[2]];
            if (p[1] - self.bh[i]) * self.bn[i][1] < 0.25 || self.tick & 1 == 0 || self.bh[i] < -1e8 {
                let g = stage.ground(p[0], p[2]);
                self.set_point(i, p, &g);
                if g.ny < 0.8 {
                    self.steep = 12;
                }
                let gap = (p[1] - g.h) * g.ny;
                if gap < 0.14 + self.vel[1].abs() * 0.012 {
                    self.active.push(i);
                } else {
                    self.bon[i] = false;
                }
                if !self.bon[i] && gap < 0.25 {
                    let n = self.bn[i];
                    let (v, w) = (self.vel, self.angvel);
                    let q = -((v[0] + w[1] * r[2] - w[2] * r[1]) * n[0]
                        + (v[1] + w[2] * r[0] - w[0] * r[2]) * n[1]
                        + (v[2] + w[0] * r[1] - w[1] * r[0]) * n[2]);
                    if gap < q * t * 1.5 + 0.08 {
                        self.with_damage(|d, v| d.ground(v, i, q * hardness(g.surf), n));
                    }
                }
            } else {
                self.bon[i] = false;
            }
        }
        if !all {
            self.bon[LOW..BODY].fill(false);
        }
        if self.effects.n_lost > 0 {
            for w in 0..4 {
                let i = BODY + w;
                if !self.effects.lost[w] {
                    self.bon[i] = false;
                    continue;
                }
                let r = ax.world(self.b[i][0], self.b[i][1] + self.comp[w], self.b[i][2]);
                let p = [self.cg[0] + r[0], self.cg[1] + r[1], self.cg[2] + r[2]];
                let g = stage.ground(p[0], p[2]);
                self.set_point(i, p, &g);
                self.active.push(i);
            }
        }
    }
    fn set_point(&mut self, i: usize, p: [f64; 3], g: &crate::stage::Ground) {
        self.bh[i] = g.h;
        self.bn[i] = [g.nx, g.ny, g.nz];
        self.bg[i] = [p[0], p[2]];
        self.bs[i] = g.surf;
    }

    fn substep(&mut self, stage: &Stage, t: f64) {
        let car = self.car;
        let h = &car.susp;
        let c = &car.tyre;
        let Axes { l: ml, u: mu, f: mf } = Axes::new(&self.quat);
        let [vx, vy, vz] = self.vel;
        let [k, z, d] = self.angvel;
        let n = self.cg;
        let radius = car.wheel.radius;
        let half = car.wheel.width * 0.5;
        let drop = radius - self.cgy;
        let j = car.wheel.inertia;
        // Total force without the suspension, suspension force, torque.
        let (mut fx, mut fy, mut fz, mut lift) = (0.0, 0.0, 0.0, 0.0);
        let (mut tx, mut ty, mut tz) = (0.0, 0.0, 0.0);

        for u in 0..4 {
            let lost = self.effects.lost[u];
            let ie = drop + self.comp[u];
            let dz = self.wz[u] - self.cgz;
            let r: [f64; 3] = std::array::from_fn(|i| ml[i] * self.wx[u] + mu[i] * ie + mf[i] * dz);
            let hub = [n[0] + r[0], n[1] + r[1], n[2] + r[2]];
            let (sn, cs) = (sin(self.steer_w[u]), cos(self.steer_w[u]));
            let axle: [f64; 3] = std::array::from_fn(|i| ml[i] * cs - mf[i] * sn);
            let ahead: [f64; 3] = std::array::from_fn(|i| mf[i] * cs + ml[i] * sn);
            let rt = self.r0[u] - if self.punct[u] { 0.045 + self.effects.sink[u] } else { 0.0 };
            let px = hub[0] - self.gn[u][0] * rt;
            let pz = hub[2] - self.gn[u][2] * rt;
            let g = stage.ground(px, pz);
            let nm = [g.nx, g.ny, g.nz];
            let surf = g.surf as usize & 7;
            self.gn[u] = nm;
            let gap = (hub[0] - px) * nm[0] + (hub[1] - g.h) * nm[1] + (hub[2] - pz) * nm[2];
            let tilt = dot(&nm, &axle);
            let pen = rt * f64::max(0.0, 1.0 - tilt * tilt).sqrt() + half * tilt.abs() * 0.9 - gap;
            self.pen[u] = pen;
            let re = self.cd[u];
            let v = [
                vx + z * r[2] - d * r[1] + mu[0] * re,
                vy + d * r[0] - k * r[2] + mu[1] * re,
                vz + k * r[1] - z * r[0] + mu[2] * re,
            ];
            let (mut load, mut kn, mut cn) = (0.0, 0.0, 0.0);
            if pen > 0.0 && !lost {
                let vn = dot(&v, &nm);
                kn = c.kv;
                cn = c.cv;
                if self.punct[u] {
                    kn *= 0.8;
                }
                load = kn * pen - cn * vn;
                let rim = if self.punct[u] { 0.075 - self.effects.sink[u] } else { 0.075 };
                if pen > rim {
                    load += 7e5 * (pen - rim);
                    kn += 7e5;
                }
                if pen > 0.035 && vn > 0.0 {
                    load *= 1.0 - 0.65 * clamp01((pen - 0.035) / 0.04) * clamp01(vn * 2.0);
                }
                load = load.min(65e3);
                if pen > 0.16 && vn > 1.5 {
                    load *= clamp01((3.0 - vn) / 1.5);
                }
                if load < 0.0 {
                    load = 0.0;
                }
            }
            self.nn[u] = load;
            let pool = if self.rain && load > 0.0 { stage.pool(g.s, g.d) } else { 0.0 };
            self.pool_w[u] = pool;
            let q = &mut self.ty[u];
            q.r = r;
            if load > 0.0 {
                self.surf_w[u] = surf as u8;
                let (mut lt, mut s_mu, mut s_pl, mut s_drag) = (&MODEL.model[surf], self.s_mu[surf], self.s_pl[surf], self.s_drag[surf]);
                self.mix_w[u] = g.mix;
                self.feel[u] = (!soil::pure(&g.mix)).then(|| soil::feel(&g.mix, surf, &self.tyre_grip, s_mu, s_drag, s_pl));
                if let Some(f) = &self.feel[u] {
                    (lt, s_mu, s_pl, s_drag) = (&f.model, f.mu, f.plough, f.drag);
                }
                let arm = if gap > 0.12 { gap } else { 0.12 };
                let to = [-nm[0] * arm, -nm[1] * arm, -nm[2] * arm];
                q.c = [r[0] + to[0], r[1] + to[1], r[2] + to[2]];
                let ve = [
                    v[0] + z * to[2] - d * to[1],
                    v[1] + d * to[0] - k * to[2],
                    v[2] + k * to[1] - z * to[0],
                ];
                let me = dot(&ahead, &nm);
                let mut f: [f64; 3] = std::array::from_fn(|i| ahead[i] - nm[i] * me);
                let len = 1.0 / (f[0] * f[0] + f[1] * f[1] + f[2] * f[2] + 1e-12).sqrt();
                f = f.map(|x| x * len);
                let s = [nm[1] * f[2] - nm[2] * f[1], nm[2] * f[0] - nm[0] * f[2], nm[0] * f[1] - nm[1] * f[0]];
                q.f = f;
                q.s = s;
                let along = dot(&ve, &f);
                let side = dot(&ve, &s);
                q.tvx = along;
                q.tvy = side;
                let grip = s_mu
                    * if u < 2 { c.grip_f } else { c.grip_r }
                    * if self.punct[u] { 0.82 * self.effects.mu[u] } else { 1.0 }
                    * (1.0 - 0.1 * self.wear[u])
                    * afloat(pool, along.abs(), surf);
                let roll = along.abs();
                let total = roll + side.abs();
                let mut m = self.mu[u];
                m = if m == 0.0 { grip } else { m + (grip - m) * f64::min(1.0, t * (total * 3.0 + 5.0)) };
                self.mu[u] = m;
                let most = m
                    * load
                    * clamp(1.0 - lt.ls * c.load_sens * (load / self.n0[u] - 1.0), 0.72, 1.12)
                    * if u < 2 { self.ax_f } else { self.ax_r };
                self.mu_n[u] = most;
                let bi = 1.0 / (1.0 + t * roll / lt.lx);
                let di = 1.0 / (1.0 + t * roll / lt.ly);
                q.dx = bi;
                q.dy = di;
                let ir = bi * (self.ux[u] + t * (self.om[u] * radius - along)) / lt.lx;
                let ta = di * (self.uy[u] - t * side) / lt.ly;
                let lo = ir / lt.px;
                let ql = ta / lt.py;
                let x = (lo * lo + ql * ql).sqrt() + 1e-6;
                let y1 = (ir * ir + ta * ta).sqrt() + 1e-9;
                let a = if u < 2 { lt.a } else { f64::min(3.0, lt.a + c.rear_bite) };
                let shape = if x < 1.0 {
                    x * (a + x * (3.0 - 2.0 * a + x * (a - 2.0)))
                } else {
                    lt.p + (1.0 - lt.p) * 2.0 * x / (1.0 + x * x)
                };
                let sl = if x < 1.0 { 0.0 } else if x < 3.0 { (x - 1.0) * 0.5 } else { 1.0 };
                let w1 = most * shape;
                q.secx = w1 * ((1.0 - sl) / (x * lt.lx * lt.px) + sl / (y1 * lt.lx));
                q.secy = w1 * ((1.0 - sl) / (x * lt.ly * lt.py) + sl / (y1 * lt.ly));
                self.rho_y[u] = f64::min(1.0, ql.abs() / x.max(1.0));
                q.cl = if total < 3.0 { load * 0.9 * (1.0 - total / 3.0) } else { 0.0 };
                q.ply = s_pl * load / (side.abs() + 3.5);
                q.drag = s_drag;
                let s1 = q.secx * bi;
                let i1 = j + t * t * radius * radius * s1 + t * radius * radius * q.cl;
                self.ie[u] = 1.0 / i1;
                self.wf[u] =
                    (j * self.om[u] - t * radius * s1 * (self.ux[u] - t * along) + t * radius * q.cl * along) / i1;
            } else {
                self.ie[u] = 1.0 / j;
                self.wf[u] = self.om[u];
                q.secx = 0.0;
                q.secy = 0.0;
                q.cl = 0.0;
                q.drag = 0.0;
                q.tvx = 0.0;
                q.tvy = 0.0;
                self.mu_n[u] = 0.0;
                self.rho_y[u] = 0.0;
                self.ux[u] *= 0.9;
                self.uy[u] *= 0.9;
            }
            q.old = self.om[u];

            // Spring, bump stop and damper.
            let kt = self.comp[u];
            let front = u < 2;
            let te = if front { h.k_f } else { h.k_r };
            let mut force = self.fs0[u] + te * (kt + self.ride_h);
            let mut kk = te;
            if force < 0.0 {
                force = 0.0;
                kk = 0.0;
            }
            if kt > h.stop_at {
                let lt = kt - h.stop_at;
                let pt = if re >= 0.0 { 1.0 } else if re < -0.4 { 0.3 } else { 1.0 + re * 1.75 };
                force += h.stop_k * lt * lt * pt;
                kk += 2.0 * h.stop_k * lt * pt;
                if kt > h.bump {
                    force += 6e5 * (kt - h.bump) * pt;
                    kk += 6e5 * pt;
                }
            } else if kt < -h.droop {
                force += 9e4 * (kt + h.droop);
                kk += 9e4;
            }
            let mut cc;
            if re > 0.0 {
                cc = if front { h.bump_f } else { h.bump_r };
                force += if re < h.knee { cc * re } else { cc * (h.knee + (re - h.knee) * h.high) };
                if re > h.knee {
                    cc *= h.high;
                }
                if kt > h.stop_at {
                    let lt = h.stop_c * (kt - h.stop_at) / (h.bump - h.stop_at);
                    force += lt * re;
                    cc += lt;
                }
            } else {
                cc = if front { h.reb_f } else { h.reb_r };
                force += if re < -1.0 { cc * (-1.0 + (re + 1.0) * 0.8) } else { cc * re };
            }
            let e = &self.effects;
            if e.on {
                let spring = self.fs0[u] + te * (kt + self.ride_h);
                if spring > 0.0 {
                    force += (e.ks[u] - 1.0) * spring + -e.drop[u] * te;
                    kk *= e.ks[u];
                }
                if e.cs[u] < 1.0 {
                    let x = match (re > 0.0, front) {
                        (true, true) => h.bump_f,
                        (true, false) => h.bump_r,
                        (false, true) => h.reb_f,
                        (false, false) => h.reb_r,
                    };
                    force -= (1.0 - e.cs[u]) * (x * re);
                    cc *= e.cs[u];
                }
                if lost {
                    kk = 3e4;
                    cc = 1500.0;
                    force = 3e4 * (kt + 0.02) + cc * re;
                }
            }
            q.fs = force;
            q.kk = kk;
            q.cc = cc;
            q.kn = kn;
            q.cn = cn;
        }
        for (a, b, arb) in [(0, 1, h.arb_f), (2, 3, h.arb_r)] {
            let x = arb * (self.comp[a] - self.comp[b]) * 0.5;
            self.ty[a].fs += x;
            self.ty[b].fs -= x;
            self.ty[a].kk += arb * 0.5;
            self.ty[b].kk += arb * 0.5;
        }
        self.drivetrain(t);

        let width = self.car.wheel.width;
        let mut spun = 0.0;
        for u in 0..4 {
            let load = self.nn[u];
            let q = &mut self.ty[u];
            let mut along_up = 0.0;
            if load > 0.0 {
                let s = self.feel[u].as_ref().map_or(&MODEL.model[self.surf_w[u] as usize], |f| &f.model);
                let (a, b) = (q.tvx, q.tvy);
                let ve = self.om[u] * radius;
                let mut dx = q.dx * (self.ux[u] + t * (ve - a));
                let mut dy = q.dy * (self.uy[u] - t * b);
                let mut e1 = q.secx * dx + q.cl * (ve - a);
                let mut e2 = q.secy * dy - q.cl * b;
                let most = self.mu_n[u] * 1.02;
                let e = (e1 * e1 + e2 * e2).sqrt();
                if e > most {
                    e1 *= most / e;
                    e2 *= most / e;
                }
                let r1 = dx / (s.lx * s.px);
                let r2 = dy / (s.ly * s.py);
                let p = (r1 * r1 + r2 * r2).sqrt();
                let lim = 1.15 + a.abs() * 0.6;
                if p > lim {
                    dx *= lim / p;
                    dy *= lim / p;
                }
                self.ux[u] = dx;
                self.uy[u] = dy;
                let v = (a * a + b * b).sqrt();
                e2 -= q.ply * b;
                if v > 0.02 {
                    let x = q.drag * load * (0.7 + 0.05 * v) / (v + 0.6);
                    e1 -= x * a;
                    e2 -= x * b;
                }
                if self.pool_w[u] > FILM {
                    // The water it has to push aside: one wheel in a puddle pulls the car that way.
                    let x = 0.5 * 1000.0 * width * (self.pool_w[u] - FILM) * v * v * 0.8;
                    let x = x.min(0.9 * load) / v.max(1.0);
                    e1 -= x * a;
                    e2 -= x * b;
                }
                self.fy1[u] = e2;
                let f: [f64; 3] = std::array::from_fn(|i| load * self.gn[u][i] + e1 * q.f[i] + e2 * q.s[i]);
                along_up = dot(&f, &mu);
                let e: [f64; 3] = std::array::from_fn(|i| f[i] - along_up * mu[i]);
                fx += e[0];
                fy += e[1];
                fz += e[2];
                tx += q.c[1] * e[2] - q.c[2] * e[1];
                ty += q.c[2] * e[0] - q.c[0] * e[2];
                tz += q.c[0] * e[1] - q.c[1] * e[0];
                self.sld[u] = ((ve - a) * (ve - a) + b * b).sqrt();
                self.kap[u] = (ve - a) / a.abs().max(1.5);
                self.alp[u] = if v > 0.5 { atan2(-b, a.abs() + 0.01) } else { 0.0 };
            } else {
                self.sld[u] = 0.0;
                self.kap[u] = 0.0;
                self.alp[u] = 0.0;
                self.fy1[u] = 0.0;
            }
            q.fu = along_up;
            lift += q.fs;
            let (a, b, e) = (mu[0] * q.fs, mu[1] * q.fs, mu[2] * q.fs);
            tx += q.r[1] * e - q.r[2] * b;
            ty += q.r[2] * a - q.r[0] * e;
            tz += q.r[0] * b - q.r[1] * a;
            spun += self.om[u] - q.old;
            self.spin[u] += self.om[u] * t;
        }
        let mut twist = |x: &[f64; 3], a: f64| {
            tx += x[0] * a;
            ty += x[1] * a;
            tz += x[2] * a;
        };
        // Anti-dive, then the reaction to spinning up the wheels and engine.
        twist(&ml, -0.1 * (fx * mf[0] + fy * mf[1] + fz * mf[2]));
        twist(&ml, -j * spun / t);
        twist(if car.engine.axis == "x" { &ml } else { &mf }, -car.engine.inertia * self.dwe / t);

        // Air.
        let speed = (vx * vx + vy * vy + vz * vz).sqrt();
        if speed > 0.5 {
            let a = &car.aero;
            let e = &self.effects;
            let q = 0.5 * AIR * a.cd_a * e.cd_a * speed;
            let f = [-q * vx, -q * vy * 1.6, -q * vz];
            fx += f[0];
            fy += f[1];
            fz += f[2];
            let up = a.y - self.cgy;
            let r = mu.map(|v| v * up);
            twist(&[r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]], 1.0);
            let v = vx * mf[0] + vy * mf[1] + vz * mf[2];
            if v > 3.0 {
                let q = 0.5 * AIR * v * v;
                let front = -a.cl_f * q * e.cl_f;
                let rear = -a.cl_r * q * e.cl_r;
                let both = front + rear;
                fx += mu[0] * both;
                fy += mu[1] * both;
                fz += mu[2] * both;
                let arm = car.wheelbase * 0.5;
                twist(&ml, -(front * (arm - self.cgz) + rear * (-arm - self.cgz)));
            }
        }
        if self.grounded == 0 {
            let damp = 260.0 + 1300.0 * self.settings.stability * if mu[1] > 0.6 { 1.0 } else { 0.2 };
            let a = k * ml[0] + z * ml[1] + d * ml[2];
            let b = k * mf[0] + z * mf[1] + d * mf[2];
            twist(&std::array::from_fn(|i| ml[i] * a + mf[i] * b * 0.4), -damp);
        }
        twist(&mu, self.assist_m);

        // Bodywork on the ground.
        for a in 0..self.active.len() {
            let i = self.active[a];
            let p = self.b[i];
            let y = if i < BODY { p[1] } else { p[1] + self.comp[i - BODY] };
            let r: [f64; 3] = std::array::from_fn(|c| ml[c] * p[0] + mu[c] * y + mf[c] * p[2]);
            let nm = self.bn[i];
            let pen = -((n[0] + r[0] - self.bg[i][0]) * nm[0]
                + (n[1] + r[1] - self.bh[i]) * nm[1]
                + (n[2] + r[2] - self.bg[i][1]) * nm[2]);
            if pen <= 0.0 {
                self.bon[i] = false;
                continue;
            }
            let s = &MODEL.model[self.bs[i] as usize];
            let v = [vx + z * r[2] - d * r[1], vy + d * r[0] - k * r[2], vz + k * r[1] - z * r[0]];
            let vn = dot(&v, &nm);
            if !self.bon[i] {
                self.bon[i] = true;
                self.body_touch(i, -vn, r, nm);
            }
            let mut f = s.bk * pen.min(0.5) * if vn > 0.0 { 0.35 } else { 1.0 } - s.bc * vn.min(0.0);
            f = f.min(16e4);
            if pen > 0.25 && vn > 1.5 {
                f *= clamp01((3.0 - vn) / 1.5);
            }
            let w: [f64; 3] = std::array::from_fn(|c| v[c] - vn * nm[c]);
            let rub = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt() + 1e-6;
            let q = f64::min(s.bm * f, 5e3 * rub) / rub;
            let e: [f64; 3] = std::array::from_fn(|c| f * nm[c] - q * w[c]);
            fx += e[0];
            fy += e[1];
            fz += e[2];
            tx += r[1] * e[2] - r[2] * e[1];
            ty += r[2] * e[0] - r[0] * e[2];
            tz += r[0] * e[1] - r[1] * e[0];
            if rub > 1.5 && self.scrape_t <= 0.0 && f > 800.0 {
                self.scrape_t = 0.09;
                let kind = EventKind::Scrape { solid: None, speed: rub, surf: Some(self.bs[i]), steel: i >= BODY };
                self.emit(kind, rub / 25.0, [n[0] + r[0], n[1] + r[1], n[2] + r[2]], nm);
            }
        }

        // Integrate the body.
        let im = 1.0 / self.m;
        let is = 1.0 / self.ms;
        let it = (fx * mu[0] + fy * mu[1] + fz * mu[2]) * (is - im) + lift * is;
        let ax = fx * im + mu[0] * it;
        let ay = fy * im + mu[1] * it - G;
        let az = fz * im + mu[2] * it;
        self.vel = [vx + ax * t, vy + ay * t, vz + az * t];
        let i = self.inertia;
        let q = [tx, ty, tz];
        let w0 = [k, z, d];
        let (qa, qb, qc) = (dot(&q, &ml), dot(&q, &mu), dot(&q, &mf));
        let (mut wa, mut wb, mut wc) = (dot(&w0, &ml), dot(&w0, &mu), dot(&w0, &mf));
        let a = (qa - wb * wc * (i[2] - i[1])) / i[0];
        let b = (qb - wc * wa * (i[0] - i[2])) / i[1];
        let c2 = (qc - wa * wb * (i[1] - i[0])) / i[2];
        wa += a * t;
        wb += b * t;
        wc += c2 * t;
        let w: [f64; 3] = std::array::from_fn(|c| wa * ml[c] + wb * mu[c] + wc * mf[c]);
        let dw = [(w[0] - k) / t, (w[1] - z) / t, (w[2] - d) / t];
        self.angvel = w;

        // Integrate the wheels against their springs.
        let up = ax * mu[0] + ay * mu[1] + az * mu[2] + G * mu[1];
        for u in 0..4 {
            let q = &self.ty[u];
            let r = q.r;
            let e = [dw[1] * r[2] - dw[2] * r[1], dw[2] * r[0] - dw[0] * r[2], dw[0] * r[1] - dw[1] * r[0]];
            let wr = w[0] * r[0] + w[1] * r[1] + w[2] * r[2];
            let ww = w[0] * w[0] + w[1] * w[1] + w[2] * w[2];
            let acc = up
                + (e[0] + w[0] * wr - r[0] * ww) * mu[0]
                + (e[1] + w[1] * wr - r[1] * ww) * mu[1]
                + (e[2] + w[2] * wr - r[2] * ww) * mu[2];
            let m = self.mw[u];
            let fe = dot(&self.gn[u], &mu);
            let f2 = fe * fe;
            let k = q.kn * f2 + q.kk;
            let c = q.cn * f2 + q.cc;
            let mut v = (self.cd[u] * (m / t + c) + q.fu - q.fs - m * acc) / (m / t + c + k * t);
            v = clamp(v, -14.0, 14.0);
            let mut x = self.comp[u] + v * t;
            if x > h.bump + 0.045 {
                x = h.bump + 0.045;
                v = v.min(0.0);
            } else if x < -h.droop - 0.02 {
                x = -h.droop - 0.02;
                v = v.max(0.0);
            }
            self.comp[u] = x;
            self.cd[u] = v;
            self.n[u] = self.nn[u];
        }
        for i in 0..3 {
            self.cg[i] += self.vel[i] * t;
        }
        let [x, y, zz, ww] = self.quat;
        let ht = t * 0.5;
        let a = x + ht * (w[0] * ww + w[1] * zz - w[2] * y);
        let b = y + ht * (w[1] * ww + w[2] * x - w[0] * zz);
        let c = zz + ht * (w[2] * ww + w[0] * y - w[1] * x);
        let e = ww - ht * (w[0] * x + w[1] * y + w[2] * zz);
        let l = 1.0 / (a * a + b * b + c * c + e * e).sqrt();
        self.quat = [a * l, b * l, c * l, e * l];
    }

    fn drivetrain(&mut self, t: f64) {
        let e = &self.effects;
        if !(e.on && e.shaft.iter().any(|s| *s)) {
            self.drive(t);
            return;
        }
        // A broken shaft spins free on the differential side; the wheel only has its brake.
        let cut = e.shaft;
        let (wf, ie, br) = (self.wf, self.ie, self.br_t);
        for r in 0..4 {
            if cut[r] {
                self.wf[r] = self.stub[r];
                self.ie[r] = 6.0;
                self.br_t[r] = 1.5;
            }
        }
        self.drive(t);
        for r in 0..4 {
            if cut[r] {
                self.stub[r] = self.om[r];
                let flat = if self.punct[r] { 4.0 * self.effects.roll[r] } else { 1.0 };
                let o = (br[r] + 0.013 * self.car.wheel.radius * self.nn[r] * flat) * t * ie[r];
                let a = wf[r];
                self.om[r] = if a > o { a - o } else if a < -o { a + o } else { 0.0 };
                self.lam_b[r] = 0.0;
                self.br_t[r] = br[r];
            }
        }
    }

    /// Solves clutch, differentials and brakes together as limited impulses.
    fn drive(&mut self, t: f64) {
        let car = self.car;
        let a = &car.diff;
        let c = 1.0 / car.engine.inertia;
        let f = self.ratio;
        let (u, p) = (self.a_f, self.a_r);
        let [mut g, mut m, mut d, mut v] = self.wf;
        let [x, b, y, w] = self.ie;
        let mut s = self.we + t * self.te * if self.te > 0.0 { car.gears.eff } else { 1.0 } * c;
        let cap = self.cl_cap * t;
        let tq = self.lam_c / t * f;
        let power = self.lam_c * if f >= 0.0 { 1.0 } else { -1.0 } >= 0.0;
        let lock = |l: &crate::data::Lsd, share: f64| {
            (l.preload + if power { l.ramp } else { l.coast } * tq.abs() * share) * t * self.diff_k
        };
        let k = if u > 0.0 { lock(&a.front, u * 2.0) } else { 0.0 };
        let z = if self.hb_cut || a.split <= 0.0 { 0.0 } else { lock(&a.centre, 1.0) };
        let dd = if p > 0.0 { lock(&a.rear, p * 2.0) } else if a.split > 0.0 { a.rear.preload * t } else { 0.0 };
        let mut r = clamp(self.lam_c, -cap, cap);
        let mut i = clamp(self.lam_f, -k, k);
        let mut cc = clamp(self.lam_m, -z, z);
        let mut aa = clamp(self.lam_r, -dd, dd);
        let l = f * u;
        let o = f * p;
        let n = 1.0 / (c + l * l * (x + b) + o * o * (y + w));
        let h = 1.0 / (x + b);
        let q = 1.0 / (y + w);
        let kk = 4.0 / (x + b + y + w);
        let roll = 0.013 * car.wheel.radius * t;
        let br: [f64; 4] = std::array::from_fn(|i| {
            self.br_t[i] * t + roll * self.nn[i] * if self.punct[i] { 4.0 * self.effects.roll[i] } else { 1.0 }
        });
        let mut lb: [f64; 4] = std::array::from_fn(|i| clamp(self.lam_b[i], -br[i], br[i]));
        s -= r * c;
        g += (r * l - i - cc * 0.5 + lb[0]) * x;
        m += (r * l + i - cc * 0.5 + lb[1]) * b;
        d += (r * o - aa + cc * 0.5 + lb[2]) * y;
        v += (r * o + aa + cc * 0.5 + lb[3]) * w;
        for _ in 0..6 {
            if cap > 0.0 {
                let at = r;
                r = clamp(r + (s - l * (g + m) - o * (d + v)) * n, -cap, cap);
                let it = r - at;
                s -= it * c;
                g += it * l * x;
                m += it * l * b;
                d += it * o * y;
                v += it * o * w;
            }
            if k > 0.0 {
                let at = i;
                i = clamp(i + (g - m) * h, -k, k);
                let it = i - at;
                g -= it * x;
                m += it * b;
            }
            if dd > 0.0 {
                let at = aa;
                aa = clamp(aa + (d - v) * q, -dd, dd);
                let it = aa - at;
                d -= it * y;
                v += it * w;
            }
            if z > 0.0 {
                let at = cc;
                cc = clamp(cc + (g + m - d - v) * 0.5 * kk, -z, z);
                let it = (cc - at) * 0.5;
                g -= it * x;
                m -= it * b;
                d += it * y;
                v += it * w;
            }
            brake(&mut g, x, &mut lb[0], br[0]);
            brake(&mut m, b, &mut lb[1], br[1]);
            brake(&mut d, y, &mut lb[2], br[2]);
            brake(&mut v, w, &mut lb[3], br[3]);
        }
        s = s.max(0.0);
        self.dwe = s - self.we;
        self.we = s;
        self.om = [g, m, d, v];
        self.lam_c = r;
        self.lam_f = i;
        self.lam_m = cc;
        self.lam_r = aa;
        self.lam_b = lb;
    }

    /// Collides the body with trees, posts and rocks.
    fn solids(&mut self, stage: &Stage) {
        const ROUND: f64 = 0.22;
        let Axes { l, u, f } = Axes::new(&self.quat);
        let rows = [l[0], u[0], f[0], l[1], u[1], f[1], l[2], u[2], f[2]];
        let o = self.inertia;
        let turn = |q: [f64; 3]| {
            let a = dot(&q, &l) / o[0];
            let b = dot(&q, &u) / o[1];
            let c = dot(&q, &f) / o[2];
            let r: [f64; 3] = std::array::from_fn(|i| a * l[i] + b * u[i] + c * f[i]);
            r
        };
        let on = self.damage().on;
        for k in 0..self.sol.len() {
            let id = self.sol[k];
            let t = &stage.solids[id];
            if t.down.get() {
                continue;
            }
            let (kx, kz) = (t.x - self.cg[0], t.z - self.cg[2]);
            let reach = 2.75 + t.r;
            if kx * kx + kz * kz > reach * reach {
                continue;
            }
            let (y0, y1) = (t.y - self.cg[1], t.y + if t.h != 0.0 { t.h } else { 2.0 } - self.cg[1]);
            // The structure stops the car against fixed things; only the cabin is rigid then.
            let cabin = on && t.mass <= 0.0;
            let d = self.damage();
            let (lo, hi, cut) =
                if cabin { (&d.cell_lo, &d.cell_hi, &d.cell_cut[..]) } else { (&self.box_lo, &self.box_hi, &[][..]) };
            let Some(hit) = box_cylinder(&rows, lo, hi, cut, kx, kz, y0, y1, t.r, ROUND) else {
                continue;
            };
            let n = hit.normal;
            let back = dot(&l, &hit.point) * 0.18;
            let p: [f64; 3] = std::array::from_fn(|i| hit.point[i] - l[i] * back);
            let (v, w) = (self.vel, self.angvel);
            let at = [
                v[0] + w[1] * p[2] - w[2] * p[1],
                v[1] + w[2] * p[0] - w[0] * p[2],
                v[2] + w[0] * p[1] - w[1] * p[0],
            ];
            let z = dot(&at, &n);
            let topple = t.mass > 0.0 && -z > 0.7 + t.mass.min(400.0) * 0.006;
            if !topple {
                let push = hit.depth * 0.6;
                for i in 0..3 {
                    self.cg[i] += n[i] * push;
                }
                self.dmg().shift(n.map(|n| n * push));
            }
            if z >= 0.0 {
                continue;
            }
            let j = turn(cross(&p, &n));
            let inv = 1.0 / self.m
                + (j[1] * p[2] - j[2] * p[1]) * n[0]
                + (j[2] * p[0] - j[0] * p[2]) * n[1]
                + (j[0] * p[1] - j[1] * p[0]) * n[2];
            let bounce = if topple { 0.05 } else if !cabin && -z > 2.0 { 0.14 } else { 0.0 };
            let mut imp = -(1.0 + bounce) * z / (inv + if topple { 1.0 / t.mass } else { 0.0 });
            if topple {
                imp += t.mass.min(400.0) * 1.2;
                // A steel post in the ground takes its work out of the car's motion: much of a slow
                // car's speed and little of a fast one's.
                let v = f64::max(0.0, -z - imp * inv);
                imp += (v - f64::max(0.0, v * v - 2.0 * t.hold * inv).sqrt()) / inv;
                imp = imp.min(-z / inv);
            }
            let s: [f64; 3] = std::array::from_fn(|i| at[i] - z * n[i]);
            let slide = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt() + 1e-6;
            let rub = f64::min(0.32 * imp, slide * self.m * 0.3) / slide;
            let e = [imp * n[0] - rub * s[0], imp * n[1] - rub * s[1] * 0.5, imp * n[2] - rub * s[2]];
            let dw = turn(cross(&p, &e));
            for i in 0..3 {
                self.vel[i] += e[i] / self.m;
                self.angvel[i] += dw[i];
            }
            let dv = imp / self.m;
            let world = [self.cg[0] + p[0], self.cg[1] + p[1], self.cg[2] + p[2]];
            if topple {
                t.down.set(true);
                // Torn out it flies less far than one that only stood there.
                let free = 1.0 / (1.0 + t.hold / 5000.0);
                let keep = f64::min(1.15, 0.65 + 60.0 / (t.mass + 60.0)) * (0.3 + 0.7 * free);
                let hop = (1.2 + f64::min(-z, 25.0) * 0.12 * (0.6 + 0.8 * self.rand())) * free;
                let spin = [at[2] * 0.5, (self.rand() - 0.5) * 8.0 * free, -at[0] * 0.5];
                let kind = EventKind::Hit {
                    solid: Some(id), dv, speed: -z, surf: None, launch: Some([at[0] * keep, hop, at[2] * keep]), spin,
                    by: Blow::Body,
                };
                self.emit(kind, clamp(-z / 28.0 * f64::min(1.0, 0.35 + t.heft() / 120.0), 0.05, 1.0), world, n);
                let reach = hit.depth + 0.1;
                self.dmg().post(id, t, at[0] * reach / -z, at[2] * reach / -z);
            } else if dv > 0.5 {
                let kind =
                    EventKind::Hit { solid: Some(id), dv, speed: -z, surf: None, launch: None, spin: [0.0; 3], by: Blow::Body };
                self.emit(kind, dv / 16.0, world, n);
                if cabin {
                    self.dmg().cabin(dv);
                }
            } else if slide > 1.5 && self.scrape_t <= 0.0 {
                self.scrape_t = 0.09;
                let kind = EventKind::Scrape { solid: Some(id), speed: slide, surf: None, steel: false };
                self.emit(kind, slide / 25.0, world, n);
            }
        }
    }

    fn body_touch(&mut self, i: usize, speed: f64, r: [f64; 3], n: [f64; 3]) {
        let hard = speed * hardness(self.bs[i]);
        self.with_damage(|d, v| d.ground(v, i, hard, n));
        if speed < 1.2 || self.hit_t > 0.0 {
            return;
        }
        self.hit_t = 0.12;
        let c = hard;
        let kind =
            EventKind::Hit { solid: None, dv: c * 0.5, speed, surf: Some(self.bs[i]), launch: None, spin: [0.0; 3], by: Blow::Body };
        self.emit(kind, c / 14.0, [self.cg[0] + r[0], self.cg[1] + r[1], self.cg[2] + r[2]], n);
    }

    /// Publishes the state other systems read.
    fn outputs(&mut self, t: f64) {
        let Axes { l, u, f } = Axes::new(&self.quat);
        let v = self.vel;
        for i in 0..3 {
            self.pos[i] = self.cg[i] - u[i] * self.cgy - f[i] * self.cgz;
        }
        self.up_y = u[1];
        self.speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let along = dot(&v, &f);
        let left = dot(&v, &l);
        self.forward_speed = along;
        self.yaw_rate = dot(&self.angvel, &u);
        self.beta = if self.speed > 1.5 { atan2(-left, along) } else { 0.0 };
        let (mut on, mut side, mut most) = (0, 0.0, 0.0);
        let air = self.air_time;
        for i in 0..4 {
            let load = self.n[i];
            let n = &mut self.wheels[i];
            n.steer = self.steer_w[i];
            n.omega = self.om[i];
            n.spin = self.spin[i] % 6283.185307179586;
            n.comp = self.comp[i];
            n.hub = [self.wx[i], self.car.wheel.radius + self.comp[i], self.wz[i]];
            n.contact = load > 0.0;
            n.load = load;
            n.slip_ratio = self.kap[i];
            n.slip_angle = self.alp[i];
            n.slide = self.sld[i];
            n.surf = self.surf_w[i];
            n.mix = self.mix_w[i];
            n.pool = self.pool_w[i];
            n.camber = if self.wx[i] > 0.0 { 1.0 } else { -1.0 } * (-0.02 - self.comp[i] * 0.22 - self.camb[i]);
            n.normal = self.gn[i];
            if load > 0.0 {
                on += 1;
                n.pos = std::array::from_fn(|k| self.cg[k] + self.ty[i].c[k]);
                if i < 2 {
                    side += self.fy1[i];
                    most += self.mu_n[i];
                }
            }
            if t > 0.0 {
                self.wear[i] = f64::min(1.0, self.wear[i] + self.wear_rate * self.mu_n[i] * n.slide * t * 22e-8);
                n.wear = self.wear[i];
            }
        }
        self.grounded = on;
        self.aligning += (if most > 0.0 { clamp(side / most, -1.0, 1.0) } else { 0.0 } - self.aligning) * 0.3;
        self.engine.rpm = self.we * RPM;
        self.engine.gear = self.gear;
        self.engine.shifting = self.shift_t > 0.0;
        if t <= 0.0 {
            return;
        }
        self.scrape_t -= t;
        self.hit_t -= t;
        let k = self.pv;
        let a: [f64; 3] = std::array::from_fn(|i| (v[i] - k[i]) / t);
        let blend = f64::min(1.0, t * 45.0);
        for (i, x) in [&l, &u, &f].into_iter().enumerate() {
            self.accel[i] += (clamp(dot(&a, x), -200.0, 200.0) - self.accel[i]) * blend;
        }
        let s2 = v[0] * v[0] + v[2] * v[2];
        let path = if s2 > 16.0 { clamp((v[2] * a[0] - v[0] * a[2]) / s2, -3.0, 3.0) } else { self.yaw_rate };
        self.path_rate += (path - self.path_rate) * f64::min(1.0, t * 12.0);
        if on == 0 {
            self.air_time += t;
        } else {
            if air > 0.1 {
                let (mut speed, mut i) = (0.0, 0);
                for h in 0..4 {
                    if self.n[h] > 0.0 {
                        speed = f64::max(speed, -dot(&k, &self.gn[h]));
                        i = h;
                    }
                }
                self.emit(EventKind::Land { air, speed }, speed / 8.0, self.wheels[i].pos, self.gn[i]);
                self.with_damage(|d, v| d.land(v, speed));
            }
            self.air_time = 0.0;
        }
        const UP: [f64; 3] = [0.0, 1.0, 0.0];
        if !self.rolled && u[1] < 0.1 {
            self.rolled = true;
            self.emit(EventKind::Roll, 1.0, self.cg, UP);
        } else if self.rolled && u[1] > 0.8 {
            self.rolled = false;
        }
        if self.engine.rpm < 200.0 && !self.stalled {
            self.stalled = true;
            self.emit(EventKind::Stall, 1.0, self.cg, UP);
        } else if self.engine.rpm > 600.0 {
            self.stalled = false;
        }
    }
}

fn cross(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Pulls a wheel's speed towards zero within the brake's impulse limit.
#[inline]
fn brake(om: &mut f64, inv_inertia: f64, impulse: &mut f64, limit: f64) {
    let at = *impulse;
    *impulse = clamp(at + -*om / inv_inertia, -limit, limit);
    *om += (*impulse - at) * inv_inertia;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three kilometres on each kind of ground, then through water, then a clean start.
    #[test]
    fn dirt() {
        let st = Stage::build(crate::stage::Course::of("snow"), false, true);
        let mut v = Vehicle::new(crate::data::car("halden"), &st, Default::default());
        let go = |v: &mut Vehicle, surf: u8, metres: f64| {
            v.speed = 25.0;
            for w in &mut v.wheels {
                (w.contact, w.surf, w.slide) = (true, surf, 0.0);
            }
            (0..(metres / 25.0 * 120.0) as usize).for_each(|_| v.soil(1.0 / 120.0));
        };
        v.repair(); // it has already stood on snow
        go(&mut v, 6, 3000.0);
        assert_eq!(v.dirt, [0.0; 3], "tarmac is clean");
        go(&mut v, 0, 3000.0);
        assert!(v.dirt[0] > 0.55 && v.dirt[0] < 0.7, "dust {:?}", v.dirt);
        go(&mut v, 3, 3000.0);
        assert!(v.dirt[2] > 0.6 && v.dirt[0] < 0.55, "snow {:?}", v.dirt);
        go(&mut v, 7, 100.0);
        assert!(v.dirt[1] > 0.55 && v.dirt[2] < 0.2, "water {:?}", v.dirt);
        v.repair();
        assert_eq!(v.dirt, [0.0; 3]);
    }
}
