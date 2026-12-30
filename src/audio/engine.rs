//! The engine's sound: gas flow through valves, pipes, turbine and silencer,
//! computed sample by sample, with the gearbox and mechanical noise.
//!
//! A port of the original's synth. Names of the state follow it loosely; the
//! order of the random numbers is kept, so both can be compared directly.
use super::dsp::{both, one, Bank};
use libm::{cos, exp, pow, sin};
use serde::Deserialize;
use std::f64::consts::PI;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    /// Loudness of exhaust, engine bay and gearbox.
    pub mix: [f64; 3],
    vd: f64,
    cr: f64,
    order: [f64; 4],
    redline: f64,
    idle: f64,
    evo: f64,
    evc: f64,
    ivo: f64,
    ivc: f64,
    ex_a: f64,
    in_a: f64,
    runner: [f64; 4],
    run_d: f64,
    throat: f64,
    throat_d: f64,
    turbine: Option<Turbine>,
    pipe1: f64,
    #[serde(rename = "pipe1D")]
    pipe1_d: f64,
    r#box: f64,
    box_d: f64,
    box_loss: f64,
    #[serde(rename = "boxLP")]
    box_lp: f64,
    tail: f64,
    tail_d: f64,
    steep: f64,
    valve_noise: f64,
    jet: f64,
    cyl_spread: [f64; 4],
    cyc: f64,
    cyc_idle: f64,
    max_boost: f64,
    in_runner: f64,
    in_d: f64,
    in_mode: String,
    in_gain: f64,
    #[serde(rename = "inLP")]
    in_lp: f64,
    r#struct: Vec<[f64; 3]>,
    mech: f64,
    mech_tone: Option<f64>,
    turbo: Option<Turbo>,
    #[serde(default)]
    blower: Option<Blower>,
    als: f64,
    pops: f64,
    fuel_cut: f64,
    gears: Gears,
    r#ref: f64,
    g_ex: f64,
    g_bay: f64,
    g_gear: f64,
}
/// A compressor driven by the engine: how often its lobes pass in one turn, and how loud.
#[derive(Deserialize)]
struct Blower {
    lobes: f64,
    gain: f64,
}
#[derive(Deserialize)]
struct Turbine {
    r: f64,
    t: f64,
    lp: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Turbo {
    f: f64,
    whistle: f64,
    rush: f64,
    inertia: f64,
    blow: String,
    blow_gain: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Gears {
    r#in: [f64; 6],
    ratio: [f64; 6],
    pinion: f64,
    drop: f64,
    drop_ratio: f64,
    level: f64,
    prim: f64,
}
/// What the car is doing, sent many times a second. Flags are 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub rpm: f64,
    pub thr: f64,
    pub load: f64,
    pub boost: f64,
    pub gear: f64,
    pub shifting: f64,
    pub limiter: f64,
    pub als: f64,
    pub shaft: f64,
    pub on: f64,
    pub idle: f64,
    pub redline: f64,
    pub ratio: f64,
    /// Damage: misfire, knock, broken, exhaust open, louder exhaust, boost leak,
    /// airbox, gearbox, jammed gear, fan, detonation, differential.
    pub mis: f64,
    pub knk: f64,
    pub brk: f64,
    pub exh: f64,
    pub exl: f64,
    pub leak: f64,
    pub air: f64,
    pub gbx: f64,
    pub jam: f64,
    pub fan: f64,
    pub det: f64,
    pub dif: f64,
    pub crank: f64,
    pub lev: f64,
}
impl Default for State {
    fn default() -> State {
        State {
            rpm: 0.0, thr: 0.0, load: 0.0, boost: 0.0, gear: 0.0, shifting: 0.0, limiter: 0.0, als: 0.0,
            shaft: 0.0, on: 1.0, idle: 0.0, redline: 0.0, ratio: 0.0, mis: 0.0, knk: 0.0, brk: 0.0, exh: 0.0,
            exl: 0.0, leak: 0.0, air: 0.0, gbx: 0.0, jam: 0.0, fan: 0.0, det: 0.0, dif: 0.0, crank: 0.0, lev: 1.0,
        }
    }
}

/// Speed of sound in the exhaust and density of its gas.
const HOT: f64 = 590.0;
const RHO: f64 = 0.37163029525032093;
const FAN: [f64; 7] = [1.0, 0.16, 0.08, 0.62, 0.12, 0.05, 0.34];

/// A stretch of pipe.
#[derive(Default)]
struct Line {
    b: Vec<f32>,
    m: i64,
    w: i64,
}
impl Line {
    fn new(len: f64) -> Line {
        let mut t = 16;
        while (t as f64) < len + 8.0 {
            t <<= 1;
        }
        Line { b: vec![0.0; t], m: t as i64 - 1, w: 0 }
    }
    #[inline]
    fn read(&self, back: f64) -> f64 {
        let t = self.w as f64 - back;
        let n = t.floor();
        let u = t - n;
        let n = n as i64;
        self.b[(n & self.m) as usize] as f64 * (1.0 - u) + self.b[((n + 1) & self.m) as usize] as f64 * u
    }
    #[inline]
    fn push(&mut self, v: f64) {
        self.b[(self.w & self.m) as usize] = v as f32;
        self.w += 1;
    }
}

/// Whether the crank passed angle `t` going from `g` to `i`.
#[inline]
fn passed(g: f64, i: f64, t: f64) -> bool {
    if i > g { g < t && i >= t } else { i < g && (t >= g || t < i) }
}

pub struct Engine {
    v: &'static Spec,
    sr: f64,
    dt: f64,
    seed: i32,
    t: State,
    rpm: f64, rpm_from: f64, rpm_to: f64, ramp_n: f64, ramp_i: f64, since: f64, interval: f64,
    thr: f64, boost: f64, load: f64,
    red: f64, idl: f64,
    vt: Vec<f64>, et: Vec<f64>, it: Vec<f64>,
    zr: f64, yr: f64, y0: f64, y1: f64, yb: f64, yt: f64, tail_a: f64, zi: f64,
    r_d: [f64; 4], d0: f64, d1: f64, db: f64, dt2: f64, i_d: [f64; 4],
    rf: [Line; 4], rb: [Line; 4], fi: [Line; 4], ib: [Line; 4],
    p0f: Line, p0b: Line, p1f: Line, p1b: Line, bf: Line, bb: Line, tf: Line, tb: Line,
    p: [f64; 4], m: [f64; 4], v0: [f64; 4], ue: [f64; 4], ui: [f64; 4],
    bp: [f64; 4], bd: [f64; 4], bq: [f64; 4], bs: [f64; 4],
    ph: f64, p_th: [f64; 4], lr: [f64; 4], li: [f64; 4], lrb: [f64; 4],
    k_run: f64, k_pipe: f64, k_turb: f64, k_box: f64, k_mouth: f64, k_in: f64, k_in_rad: f64,
    l_t: f64, lb: f64, lbb: f64, lm: f64, lrad: f64, lp1: f64, lp1b: f64, lt: f64, ltb: f64, lin: f64, linr: f64,
    dcx: f64, dcy: f64, jet_e: f64, lj: f64, lj2: f64, n_in1: f64, n_in2: f64, in_env: f64,
    sb: Bank, mb: Bank, cb: Bank, kb: Bank, fb: Bank, d_pl: [f64; 4],
    mech_x: f64, fuel: f64, e1: f64, e2: f64, e3: f64, ke1: f64, ke2: f64, ke3: f64,
    lim_t: f64, cut_n: bool, cut_ph: f64, was_thr: f64, lift: f64, spool: f64, tph: f64, bph: f64, tfm: f64,
    fl: f64, fl_ph: f64, fl_b1: f64, fl_b2: f64, bov: f64, bv1: f64, bv2: f64, rush1: f64, rush2: f64,
    g1: f64, g2: f64, g3: f64, g_in: f64, g_out: f64, shaft: f64, g_load: f64, gj: f64, gl1: f64,
    gate: f64, wob: f64, wob2: f64, kx: f64, kl: f64, fx: f64, fz: f64, fan_p: f64, fan_v: f64, fan_a: f64,
    exo: f64, lb2: f64, lr2: f64, lk1: f64, lk2: f64, lk_p: f64, gr1: f64, gr2: f64, gr_e: f64,
    st_e: f64, st_p: f64, st_f: f64, lv: f64, exl_s: f64, was_t: f64, lvl: f64, lvb: f64, als_on: bool,
    bx: f64, by: f64, dc1: f64, dc2: f64,
}

impl Engine {
    pub fn new(sr: f64, car: &str) -> Engine {
        let t = &crate::data::kit(car).sound;
        let u = t.vd / (t.cr - 1.0);
        let l = 0.29;
        let lift = |x: usize, a: f64, z: f64| {
            let v = x as f64 * 0.5 % 720.0;
            if v <= a || v >= z {
                return 0.0;
            }
            let c = sin(PI * (v - a) / (z - a));
            f64::min(1.0, 1.25 * c * c)
        };
        let vt: Vec<f64> = (0..1442)
            .map(|x| {
                let s = x as f64 * 0.5 * PI / 180.0;
                let sn = sin(s);
                let o = 1.0 - cos(s) + (1.0 - (1.0 - l * l * (sn * sn)).sqrt()) / l;
                u + t.vd * o / 2.0
            })
            .collect();
        let et = (0..1442).map(|x| t.ex_a * lift(x, t.evo, t.evc)).collect();
        let it = (0..1442).map(|x| t.in_a * lift(x, t.ivo, t.ivc)).collect();
        let a = |x: f64| PI * x * x / 4.0;
        let p = RHO * HOT;
        let y = |x: f64, s: f64| x / s * sr;
        let zr = p / a(t.run_d);
        let r_d = t.runner.map(|x| y(x, HOT));
        let (d0, d1) = (f64::max(2.0, y(t.throat, HOT)), y(t.pipe1, HOT * 0.95));
        let (db, dt2) = (y(t.r#box, HOT * 0.88), y(t.tail, HOT * 0.85));
        let i_d = [1.0, 1.05, 0.975, 1.03].map(|x| x * t.in_runner / 343.0 * sr);
        let b = |x: f64| Line::new(x * 1.35 + 64.0);
        let k = |x: f64| 1.0 - exp(-2.0 * PI * x / sr);
        let v0 = u + t.vd / 2.0;
        let ph = 13.7;
        let d = t.mech_tone.unwrap_or(1.0);
        Engine {
            v: t,
            sr,
            dt: 1.0 / sr,
            seed: 123456789,
            t: State::default(),
            rpm: 0.0, rpm_from: 0.0, rpm_to: 0.0, ramp_n: 1.0, ramp_i: 1.0, since: 1e9, interval: sr / 60.0,
            thr: 0.0, boost: 0.0, load: 0.0,
            red: t.redline, idl: t.idle,
            vt, et, it,
            zr, yr: 1.0 / zr, y0: a(t.throat_d) / p, y1: a(t.pipe1_d) / p, yb: a(t.box_d) / p, yt: a(t.tail_d) / p,
            tail_a: a(t.tail_d), zi: 1.2 * 343.0 / a(t.in_d),
            r_d, d0, d1, db, dt2, i_d,
            rf: r_d.map(b), rb: r_d.map(b), fi: i_d.map(b), ib: i_d.map(b),
            p0f: b(d0), p0b: b(d0), p1f: b(d1), p1b: b(d1), bf: b(db), bb: b(db), tf: b(dt2), tb: b(dt2),
            p: [101325.0; 4], m: [101325.0 * v0 / (287.0 * 400.0); 4], v0: [v0; 4], ue: [0.0; 4], ui: [0.0; 4],
            bp: [-1.0; 4], bd: [60.0; 4], bq: [0.0; 4], bs: [690.0; 4],
            ph, p_th: t.order.map(|o| (ph + o) % 720.0), lr: [0.0; 4], li: [0.0; 4], lrb: [0.0; 4],
            k_run: k(7500.0), k_pipe: k(8500.0), k_turb: t.turbine.as_ref().map_or(1.0, |t| k(t.lp)),
            k_box: k(t.box_lp), k_mouth: k(HOT * 0.85 / (PI * t.tail_d) * 0.62),
            k_in: k(f64::min(9000.0, t.in_lp)), k_in_rad: k(343.0 / (PI * t.in_d) * 0.5),
            l_t: 0.0, lb: 0.0, lbb: 0.0, lm: 0.0, lrad: 0.0, lp1: 0.0, lp1b: 0.0, lt: 0.0, ltb: 0.0, lin: 0.0, linr: 0.0,
            dcx: 0.0, dcy: 0.0, jet_e: 0.0, lj: 0.0, lj2: 0.0, n_in1: 0.0, n_in2: 0.0, in_env: 0.0,
            sb: Bank::tuned(sr, &t.r#struct),
            mb: Bank::tuned(sr, &[[1850.0 * d, 8.0, 0.5], [2900.0 * d, 10.0, 0.8], [4300.0 * d, 11.0, 1.0], [6100.0 * d, 12.0, 0.8], [8300.0 * d, 12.0, 0.45]]),
            cb: Bank::tuned(sr, &[[310.0, 4.0, 0.5], [640.0, 5.0, 0.8], [1130.0, 6.0, 0.9], [1720.0, 6.0, 1.0], [2480.0, 7.0, 0.9], [3560.0, 7.0, 0.6], [5200.0, 7.0, 0.32]]),
            kb: Bank::tuned(sr, &[[168.0, 5.0, 0.5], [296.0, 6.0, 0.8], [515.0, 7.0, 1.0], [905.0, 8.0, 1.05], [1480.0, 8.0, 0.85], [2350.0, 9.0, 0.55]]),
            fb: Bank::tuned(sr, &[[640.0, 4.0, 0.7], [1150.0, 5.0, 1.0], [1900.0, 5.0, 0.9], [3100.0, 5.0, 0.6], [4700.0, 5.0, 0.35]]),
            d_pl: [0.0; 4],
            mech_x: 0.0, fuel: 0.0, e1: 0.0, e2: 0.0, e3: 0.0,
            ke1: exp(-1.0 / (sr * 12e-5)), ke2: exp(-1.0 / (sr * 0.0011)), ke3: exp(-1.0 / (sr * 0.007)),
            lim_t: 0.0, cut_n: false, cut_ph: 0.0, was_thr: 0.0, lift: 0.0, spool: 0.0, tph: 0.0, bph: 0.0, tfm: 0.0,
            fl: 0.0, fl_ph: 0.0, fl_b1: 0.0, fl_b2: 0.0, bov: 0.0, bv1: 0.0, bv2: 0.0, rush1: 0.0, rush2: 0.0,
            g1: 0.0, g2: 0.0, g3: 0.0, g_in: 0.0, g_out: 0.0, shaft: 0.0, g_load: 0.0, gj: 0.0, gl1: 0.0,
            gate: 0.0, wob: 0.0, wob2: 0.0, kx: 0.0, kl: 0.0, fx: 0.0, fz: 0.0, fan_p: 0.0, fan_v: 0.0, fan_a: 0.0,
            exo: 0.0, lb2: 0.0, lr2: 0.0, lk1: 0.0, lk2: 0.0, lk_p: 0.0, gr1: 0.0, gr2: 0.0, gr_e: 0.0,
            st_e: 0.0, st_p: 0.0, st_f: 0.0, lv: 1.0, exl_s: 0.0, was_t: 0.0, lvl: 0.05, lvb: 0.003, als_on: false,
            bx: 0.0, by: 0.0, dc1: 0.0, dc2: 0.0,
        }
    }

    pub fn set(&mut self, s: &State) {
        let c = |v: f64, lo: f64, hi: f64| v.max(lo).min(hi);
        let mut t = *s;
        t.rpm = c(s.rpm, 0.0, 13000.0);
        t.boost = c(s.boost, 0.0, 1.2);
        t.gear = c(s.gear, -1.0, 8.0);
        t.shaft = c(s.shaft, -9000.0, 9000.0);
        t.idle = c(s.idle, 0.0, 4000.0);
        t.redline = c(s.redline, 0.0, 13000.0);
        t.ratio = c(s.ratio, 0.0, 8.0);
        for v in [
            &mut t.thr, &mut t.load, &mut t.shifting, &mut t.limiter, &mut t.als, &mut t.on, &mut t.mis, &mut t.knk,
            &mut t.brk, &mut t.exh, &mut t.exl, &mut t.leak, &mut t.air, &mut t.gbx, &mut t.jam, &mut t.fan,
            &mut t.det, &mut t.dif, &mut t.crank, &mut t.lev,
        ] {
            *v = c(*v, 0.0, 1.0);
        }
        if t.redline > 2000.0 {
            self.red = t.redline;
        }
        if t.idle > 300.0 {
            self.idl = t.idle;
        }
        if t.crank > 0.02 {
            t.rpm = t.rpm.max(140.0 + 95.0 * t.crank);
        }
        let n = self.since;
        if n < self.sr * 0.2 && n > 0.0 {
            self.interval += (n - self.interval) * 0.15;
        }
        self.rpm_from = if self.rpm_to != 0.0 && n < self.sr * 0.5 { self.rpm_now() } else { t.rpm };
        self.rpm_to = t.rpm;
        self.ramp_n = f64::max(64.0, self.interval * 1.15);
        self.ramp_i = 0.0;
        self.since = 0.0;
        self.t = t;
    }

    fn rpm_now(&self) -> f64 {
        self.rpm_from + (self.rpm_to - self.rpm_from) * f64::min(1.0, self.ramp_i / self.ramp_n)
    }
    fn rand(&mut self) -> f64 {
        one(&mut self.seed)
    }
    fn gauss(&mut self) -> f64 {
        (self.rand() + self.rand() + self.rand() - 1.5) * 2.0
    }
    /// A bang in the exhaust.
    pub fn bang(&mut self, i: f64) {
        self.e1 -= i;
        self.e2 += i;
        self.e3 += i * 0.22;
    }

    /// Decides how cylinder `i` will burn next time.
    fn plan(&mut self, i: usize) {
        let (t, n) = (self.t, self.v);
        let (u, l) = (self.rpm / self.red, self.thr);
        let (mut a, mut late) = (1.0, false);
        let y = l < 0.06 && self.rpm > self.idl * 1.45;
        if t.on == 0.0 {
            a = 0.0;
        }
        if t.limiter != 0.0 || self.rpm > self.red * 1.07 {
            self.lim_t = self.lim_t.max(1.0);
        }
        if self.lim_t > 0.0 && self.cut_n {
            a = 0.0;
        }
        if t.shifting != 0.0 && l > 0.4 {
            a = 0.0;
        }
        let b = t.als != 0.0 && n.als > 0.0 && l < 0.35 && self.rpm > 2700.0;
        if y && !b {
            a = if n.fuel_cut != 0.0 {
                0.0
            } else if self.rand() < 0.3 {
                0.3 + 0.45 * self.rand()
            } else {
                0.0
            };
        }
        if b {
            late = true;
            a = if self.rand() < 0.82 { (0.55 + 0.5 * self.rand()) * n.als } else { 0.0 };
        }
        if t.mis > 0.0 && a > 0.3 && self.rand() < t.mis * if i == 2 { 1.25 } else { 0.38 } {
            a = if self.rand() < 0.3 { 0.35 } else { 0.0 };
            self.fuel = f64::min(1.5, self.fuel + 0.05 + 0.16 * l);
        }
        let m = f64::max(0.0, 1.0 - self.rpm / (self.idl * 2.1)) * (1.0 - l);
        let k = n.cyc * (1.0 - 0.4 * l) + n.cyc_idle * m + 0.22 * t.brk + 0.25 * t.mis * m;
        let mut f = n.cyl_spread[i] * (1.0 + k * self.gauss());
        if m > 0.2 && self.rand() < 0.035 {
            f *= 0.25;
        }
        if m > 0.4 && n.als > 0.5 && self.rand() < 0.05 {
            let r = self.rand();
            self.bang(2600.0 + 6400.0 * (r * r));
        }
        if a < 0.3 && t.on != 0.0 && (l > 0.3 || n.fuel_cut == 0.0 || t.limiter != 0.0 || t.shifting != 0.0) {
            self.fuel = f64::min(1.5, self.fuel + if y { 0.008 + 0.13 * self.lift } else { 0.08 + 0.22 * l });
        }
        self.bq[i] = f64::max(0.0, a * f);
        self.bs[i] =
            if late { 28.0 + 26.0 * self.rand() } else { 720.0 - (18.0 + 14.0 * u) + 3.0 * self.gauss() };
        self.bd[i] = if late { 95.0 } else { 48.0 + 14.0 * m * 2.0 + 5.0 * self.gauss() };
    }

    fn on_lift(&mut self) {
        let (i, n) = (self.v, self.boost);
        if self.rpm > self.red * 0.45 {
            self.fuel = f64::min(1.4, self.fuel + 0.5 * i.pops);
        }
        let Some(t) = &i.turbo else { return };
        if n < 0.22 {
            return;
        }
        if t.blow == "flutter" {
            self.fl = f64::min(1.0, 0.35 + n);
        } else {
            self.bov = f64::min(1.0, 0.3 + n);
            self.fl = f64::min(0.45, n * 0.4);
        }
        self.fl_ph = 0.0;
    }

    /// Fills exhaust, engine bay and gearbox with the next samples.
    pub fn process(&mut self, ex: &mut [f32], bay: &mut [f32], gear: &mut [f32]) {
        let (l, a) = (self.v, self.t);
        let (sr, y) = (self.sr, self.dt);
        let len = ex.len();
        let u = len as f64;
        let (zr, yr, y0, y1, yb, yt, zi) = (self.zr, self.yr, self.y0, self.y1, self.yb, self.yt, self.zi);
        let tau = |t: f64| 1.0 - exp(-u / (sr * t));
        let (nt, slow) = (tau(0.014), tau(0.05));
        self.since += u;
        let want = if a.limiter != 0.0 { a.thr.max(0.6) } else { a.thr };
        if a.thr < 0.4 && self.was_thr - a.thr > 0.42 {
            self.lift = 1.0;
            self.on_lift();
            self.was_thr = a.thr;
        }
        self.was_thr += (a.thr - self.was_thr) * tau(0.09);
        self.lift *= exp(-u / (sr * 1.1));
        self.thr += (want - self.thr) * nt;
        self.boost += (if l.max_boost != 0.0 { a.boost } else { 0.0 } - self.boost) * slow;
        self.load += (a.load - self.load) * nt;
        self.gate += (if a.on != 0.0 || self.rpm_to > 60.0 { 1.0 } else { 0.0 } - self.gate) * slow;
        if a.on == 0.0 {
            self.fuel = 0.0;
        }
        if self.lim_t > 0.0 {
            self.lim_t -= u / sr * 9.0;
            self.cut_ph += u / sr * 15.0;
            if self.cut_ph > 1.0 {
                self.cut_ph -= 1.0;
            }
            self.cut_n = self.cut_ph < 0.58;
        } else {
            self.cut_n = false;
            self.cut_ph = 0.0;
        }
        let st = f64::max(0.02, self.rpm / self.red);
        let rt = self.thr;
        let o = f64::min(1.0, 0.02 + pow(rt, 1.4));
        // Pressure and density in the inlet manifold.
        let x = 101325.0
            * (0.2
                + 0.8 * (1.0 - exp(-3.0 * o / (st + 0.05)))
                + if l.max_boost != 0.0 { self.boost * l.max_boost * (0.25 + 0.75 * rt) } else { 0.0 });
        let rho = x / (287.0 * 315.0);
        let als = a.als != 0.0 && l.als > 0.0 && rt < 0.35 && self.rpm > 2700.0;
        let c = 0.65 + (-0.92 - 0.65) * pow(o, 0.55);
        let w = pow(o, 0.7);
        let e = st * (0.25 + 0.75 * rt) + if als { 0.45 } else { 0.0 };
        if let Some(t) = &l.turbo {
            let g = f64::min(1.05, 0.12 + 0.72 * self.boost.max(e * 0.62) + 0.2 * e);
            let k = if g > self.spool { t.inertia * 1.5 } else { t.inertia * 3.6 };
            self.spool += (g - self.spool) * tau(k);
        }
        let gs = &l.gears;
        let r = f64::max(0.0, f64::min(5.0, if a.gear != 0.0 { a.gear } else { 1.0 } - 1.0)) as usize;
        let engaged = a.gear != 0.0 && a.shifting == 0.0;
        let gn = gs.r#in[r];
        let gr = if a.gear < 0.0 { 3.2 } else if a.ratio > 0.3 { a.ratio } else { gs.ratio[r] };
        let shaft =
            if engaged || a.shaft == 0.0 { if a.gear == 0.0 { a.shaft } else { self.rpm_now() / gr } } else { a.shaft };
        self.shaft += (shaft - self.shaft) * if engaged { nt } else { slow };
        let drive = if engaged {
            0.13 + 0.87
                * f64::min(1.0, a.load.abs() * (0.35 + 0.65 * rt) + if rt < 0.1 { 0.34 * st } else { 0.0 })
        } else {
            0.05
        };
        self.g_load += (drive - self.g_load) * nt;
        let pt = f64::min(1.0, self.shaft / 5200.0 + st * 0.35);
        let (steep, over) = (l.steep, 1.0 / (101325.0 * 0.35));
        self.lv += (a.lev - self.lv) * nt;
        self.exo += (a.exh - self.exo) * slow;
        self.exl_s += (a.exl - self.exl_s) * slow;
        let open = if self.exo > 0.004 { self.exo } else { 0.0 };
        let g_ex = l.g_ex * self.gate * self.lv * (1.0 + 1.5 * self.exl_s);
        let g_bay = l.g_bay * self.gate * self.lv;
        let g_gear =
            l.g_gear * self.lv * if a.crank > 0.02 { 1.0 } else { 1.0 + 3.6 * a.gbx + 3.2 * a.dif + 1.2 * a.jam };
        let mech = l.mech * (0.35 + 1.5 * st * st) * self.gate;
        let mut seed = self.seed;
        let mt = PI * 2.0 / sr;
        let q = l.turbo.as_ref();
        let whine = q.map_or(0.0, |q| q.f * (0.3 + 0.7 * self.spool));
        let whistle = q.map_or(0.0, |q| q.whistle * pow(self.spool, 2.4) * 0.06 * (1.0 - 0.6 * a.leak));
        let rush = q.map_or(0.0, |q| q.rush * self.spool * self.spool * (0.25 + 0.75 * rt) * 0.11);
        let knock = a.knk * (0.4 + 1.6 * st) * (0.45 + 0.55 * rt);
        let broken = a.brk * (0.35 + 1.1 * st);
        let ping = a.det * f64::max(0.0, rt - 0.25) * 2.5;
        let leak = a.leak * f64::min(1.1, self.boost) * (0.35 + 0.65 * rt) * 0.8;
        let airbox = 2.6 * a.air;
        let k_start = tau(if a.crank > 0.02 { 0.05 } else { 0.16 });
        let fan = a.fan > 0.01;
        self.st_e += (if a.crank > 0.02 { 0.5 + 0.5 * a.crank } else { 0.0 } - self.st_e) * k_start;
        let starter = if self.st_e > 0.004 { self.st_e * self.lv } else { 0.0 };
        if starter == 0.0 {
            self.st_e = 0.0;
        }
        self.fan_a += (a.fan * if a.on != 0.0 { 1.0 } else { 0.5 } - self.fan_a) * slow;
        self.fan_v += (if fan { 34.0 } else { 0.0 } - self.fan_v) * tau(1.1);
        let fan_l = if self.fan_a > 0.01 { self.fan_a * self.lv } else { 0.0 };
        if a.gbx > 0.12 && (a.shifting - self.was_t).abs() > 0.5 {
            self.gr_e = f64::min(1.0, 0.35 + a.gbx);
        }
        self.was_t = a.shifting;
        self.gr_e *= exp(-u / (sr * 0.11));
        let grind = if a.gbx > 0.12 {
            self.gr_e * a.gbx * 1.5 + f64::max(0.0, a.gbx - 0.45) * 0.42 * self.g_load * f64::min(1.0, st * 1.6)
        } else {
            0.0
        };
        let lev_ex = g_ex * 0.5 * f64::min(5.0, pow(self.lvl.max(1e-6) / (l.r#ref * l.r#ref), -0.22));
        let lev_bay = g_bay * 0.5 * f64::min(5.0, pow(self.lvb.max(1e-6) / 0.03, -0.22));
        let closed = 1.0
            - 0.66
                * f64::max(0.0, 1.0 - rt * 2.2)
                * f64::min(1.0, f64::max(0.0, (st - 0.24) * 4.0))
                * if als { 0.5 } else { 1.0 };
        let k_rush = if q.is_some() { 1.0 - exp(-mt * (800.0 + 1500.0 * self.spool)) } else { 0.0 };
        let flutter = 31.0 - 15.0 * (1.0 - f64::min(1.0, self.fl));
        let trumpets = l.in_mode == "trumpets";
        let wrap = |v: &mut f64| {
            let over = *v > 6.283185307;
            if over {
                *v -= 6.283185307;
            }
            over
        };

        for ct in 0..len {
            self.ramp_i += 1.0;
            let us = if self.ramp_i < self.ramp_n { self.ramp_i / self.ramp_n } else { 1.0 };
            self.rpm += (self.rpm_from + (self.rpm_to - self.rpm_from) * us - self.rpm) * 0.006;
            let z = both(&mut seed);
            let at = both(&mut seed);
            self.wob += (z - self.wob) * 25e-5;
            self.wob2 += (self.wob - self.wob2) * 4e-4;
            let ns = f64::max(0.0, self.rpm) * (1.0 + self.wob2 * if st < 0.3 { 5.0 } else { 1.1 });
            let step = ns * 6.0 * y;
            let mut et = self.ph + step;
            if et >= 720.0 {
                et -= 720.0;
            }
            self.ph = et;
            // Sums over the cylinders: exhaust, pressure jumps, inlet, flow; and clicks.
            let (mut ht, mut jumps, mut zt, mut flow, mut click) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for r in 0..4 {
                let mut k = et + l.order[r];
                if k >= 720.0 {
                    k -= 720.0;
                }
                let was = self.p_th[r];
                self.p_th[r] = k;
                let xt = k * 2.0;
                let wt = xt as usize;
                let f = xt - wt as f64;
                let pick = |v: &[f64]| v[wt] + (v[wt + 1] - v[wt]) * f;
                let (vol, a_ex, a_in) = (pick(&self.vt), pick(&self.et), pick(&self.it));
                let mut pr = self.p[r];
                let old = self.v0[r];
                self.v0[r] = vol;
                pr *= 1.0 + 1.33 * 2.0 * (old - vol) / (old + vol);
                if step > 0.0 {
                    let hit = |t: f64| passed(was, k, t);
                    if hit(l.ivc) {
                        self.seed = seed;
                        self.plan(r);
                        seed = self.seed;
                        click += (0.7 + 0.6 * z) * pow(l.cyl_spread[r], 6.0);
                    }
                    if hit(l.evc % 720.0) {
                        click += 0.6 + 0.5 * at;
                    }
                    if knock > 0.0 {
                        if hit(14.0) {
                            let s = if r == 1 { 1.0 } else if r == 2 { 0.7 * a.knk } else { 0.12 };
                            self.kx += knock * s * (0.75 + 0.5 * at * at);
                        } else if hit(372.0) {
                            self.kx += knock * if r == 1 { 0.42 } else { 0.1 } * (0.6 + 0.5 * z * z);
                        }
                    }
                    if broken > 0.0 && hit(l.ivo) {
                        let ft = z * z;
                        self.kx += broken * ft * 0.9;
                        click += broken * (0.5 + 5.0 * ft * at.abs());
                    }
                    if ping > 0.0 && hit(22.0) && at > -0.35 {
                        self.fx += ping * (0.3 + z * z);
                    }
                    if hit(self.bs[r] % 720.0) && self.bq[r] > 0.0 {
                        self.bp[r] = 0.0;
                    }
                    if hit(l.evo) && self.fuel > 0.02 {
                        let ft = self.fuel;
                        self.seed = seed;
                        if self.rand() < 0.03 + 0.22 * ft {
                            let g = ft * (0.35 + self.rand()) * l.pops;
                            self.bang(g * 95e3 * if a.mis > 0.0 { f64::min(1.0, 0.1 + 4.0 * st * st) } else { 1.0 });
                            self.fuel *= 0.3 + 0.3 * self.rand();
                        } else {
                            self.fuel *= 0.985;
                        }
                        seed = self.seed;
                    }
                    if als && hit(l.evo + 30.0) {
                        self.seed = seed;
                        let ft = self.rand();
                        if self.rand() < if self.als_on { 0.13 } else { 0.1 } {
                            self.als_on = !self.als_on;
                        }
                        if ft < if self.als_on { 0.22 } else { 0.025 } * (0.4 + 0.6 * l.als) {
                            let k = pow(self.rand(), 2.4);
                            self.bang((22e3 + 15e4 * k) * l.als * (0.45 + 0.55 * f64::min(1.0, st * 1.4)));
                        }
                        seed = self.seed;
                    }
                }
                let burn = self.bp[r];
                if burn >= 0.0 {
                    let ft = self.bd[r];
                    let q = burn / ft;
                    if q >= 1.0 {
                        self.bp[r] = -1.0;
                    } else {
                        let g = f64::min(self.m[r], 0.004);
                        pr += (1.33 - 1.0) * self.bq[r] * g * 155e4 * 6.0 * q * (1.0 - q) * step / ft / vol;
                        self.bp[r] = burn + step;
                    }
                }
                let temp = pr * vol / (self.m[r] * 287.0);
                let temp = if temp > 260.0 { if temp > 3200.0 { 3200.0 } else { temp } } else { 260.0 };
                self.lrb[r] += (self.rb[r].read(self.r_d[r]) - self.lrb[r]) * self.k_run;
                let back = self.lrb[r] * 0.985;
                // Speed-limited flow through a valve from pressure `hi` to `lo`.
                let choke = |ratio: f64| {
                    let f = if ratio < 0.54 { 0.0 } else { (ratio - 0.54) * 2.1739 };
                    f64::max(0.0, 1.0 - f * f).sqrt()
                };
                let sent;
                if a_ex > 0.0 {
                    let ft = f64::max(8e3, 101325.0 + 2.0 * back + zr * self.ue[r]);
                    let q = pr - ft;
                    let (hi, tt, ratio) = if q >= 0.0 { (pr, temp, ft / pr) } else { (ft, 950.0, pr / ft) };
                    let js = 0.67 * choke(ratio);
                    let g = 0.78 * a_ex * hi / (287.0 * tt).sqrt() * js / (RHO * (q.abs() + 600.0));
                    let ps = 1.33 * 287.0 * tt * RHO * y / vol;
                    let v = g * (pr - 101325.0 - 2.0 * back) / (1.0 + g * (zr + ps));
                    self.ue[r] = v;
                    pr -= ps * v;
                    self.m[r] -= v * RHO * y;
                    sent = back + zr * v + z * l.valve_noise * zr * v.abs() * if q > 0.0 { 1.0 } else { 0.4 };
                } else {
                    sent = back * 0.97;
                    self.ue[r] = 0.0;
                }
                let rf = &mut self.rf[r];
                rf.b[(rf.w & rf.m) as usize] = sent as f32;
                let rs = self.ib[r].read(self.i_d[r]);
                let into;
                if a_in > 0.0 {
                    let ft = f64::max(6e3, x + 2.0 * rs - zi * self.ui[r]);
                    let q = ft - pr;
                    let (hi, tt, ratio) = if q >= 0.0 { (ft, 315.0, pr / ft) } else { (pr, temp, ft / pr) };
                    let fs = 0.67 * choke(ratio);
                    let js = 0.74 * a_in * hi / (287.0 * tt).sqrt() * fs / (rho * (q.abs() + 600.0));
                    let ps = 1.33 * 287.0 * tt * rho * y / vol;
                    let v = js * (x + 2.0 * rs - pr) / (1.0 + js * (zi + ps));
                    self.ui[r] = v;
                    pr += ps * v;
                    self.m[r] += v * rho * y;
                    flow += v.abs();
                    into = rs - zi * v + at * 0.03 * zi * v.abs();
                } else {
                    into = rs * 0.96;
                    self.ui[r] = 0.0;
                }
                self.fi[r].push(into);
                let ji = self.fi[r].read(self.i_d[r]);
                self.li[r] += (ji - self.li[r]) * 0.55;
                let ii = self.li[r];
                self.ib[r].push(ii * c);
                zt += (ji - ii * c) * w;
                if self.m[r] < 2e-6 {
                    self.m[r] = 2e-6;
                }
                pr = if pr > 4e3 { if pr > 26e6 { 26e6 } else { pr } } else { 4e3 };
                let jump = pr - self.p[r];
                self.p[r] = pr;
                let hs = self.d_pl[r];
                self.d_pl[r] = hs + (jump - hs) * 0.35;
                jumps += jump - hs;
                self.rf[r].w += 1;
                let out = self.rf[r].read(self.r_d[r]);
                self.lr[r] += (out - self.lr[r]) * self.k_run;
                ht += self.lr[r] * 0.985;
            }
            self.e1 *= self.ke1;
            self.e2 *= self.ke2;
            self.e3 *= self.ke3;
            let bt = (self.e2 + self.e1) * (1.0 + 0.55 * at) + self.e3 * (0.5 + z);
            ht = ht * closed + bt * 0.5;
            // The four pipes meet, then turbine, pipe, silencer and tail pipe.
            let es = self.p0b.read(self.d0);
            let xs = 2.0 * (yr * ht + y0 * es) / (4.0 * yr + y0);
            for r in 0..4 {
                self.rb[r].push(xs - self.lr[r] * 0.985);
            }
            self.p0f.push(xs - es);
            let vt = self.p0f.read(self.d0);
            let rs = self.p1b.read(self.d1);
            self.lp1b += (rs - self.lp1b) * self.k_pipe;
            let nt = self.lp1b * 0.97;
            let (on, ret);
            if let Some(t) = &l.turbine {
                self.l_t += (vt - self.l_t) * self.k_turb;
                on = self.l_t * t.t - t.r * nt + bt * 0.3;
                ret = vt * t.r + nt * (1.0 - t.r) * 0.75;
            } else {
                let r = 2.0 * (y0 * vt + y1 * nt) / (y0 + y1);
                ret = r - vt;
                on = r - nt + bt * 0.25;
            }
            self.p0b.push(ret);
            self.p1f.push(on);
            self.dc1 += (self.lp1 - self.dc1) * 3e-4;
            let ws = (self.lp1 - self.dc1) * over * steep;
            let ws = ws / (1.0 + ws.abs()) * self.d1 * 0.42;
            let th = self.p1f.read(self.d1 - ws);
            self.lp1 += (th - self.lp1) * self.k_pipe;
            let ks = self.lp1 * 0.975;
            self.lbb += (self.bb.read(self.db) - self.lbb) * self.k_box;
            let hi = self.lbb * l.box_loss;
            let ni = 2.0 * (y1 * ks + yb * hi) / (y1 + yb);
            let (mut bs, mut ai, mut ys) = (ni - ks, ni - hi, 0.0);
            if open != 0.0 {
                self.lb2 += (ks - self.lb2) * self.k_mouth;
                let r = -0.9 * self.lb2;
                bs += (r - bs) * open;
                ai *= 1.0 - 0.92 * open;
                let k = (ks - r) * y1 * open;
                self.lr2 += (k - self.lr2) * self.k_mouth;
                ys = k - self.lr2 * 0.985;
            }
            self.p1b.push(bs);
            self.bf.push(ai);
            self.lb += (self.bf.read(self.db) - self.lb) * self.k_box;
            let ei = self.lb * l.box_loss;
            self.ltb += (self.tb.read(self.dt2) - self.ltb) * self.k_pipe;
            let ri = self.ltb * 0.975;
            let oi = 2.0 * (yb * ei + yt * ri) / (yb + yt);
            self.bb.push(oi - ei);
            self.tf.push(oi - ri);
            self.dc2 += (self.lt - self.dc2) * 3e-4;
            let vs = (self.lt - self.dc2) * over * steep;
            let vs = vs / (1.0 + vs.abs()) * self.dt2 * 0.42;
            let nh = self.tf.read(self.dt2 - vs);
            self.lt += (nh - self.lt) * self.k_pipe;
            let li = self.lt * 0.98;
            self.lm += (li - self.lm) * self.k_mouth;
            let ci = -0.93 * self.lm;
            self.tb.push(ci);
            // What leaves the tail pipe: the pressure wave and the hiss of the jet.
            let os = (li - ci) * yt;
            self.lrad += (os - self.lrad) * self.k_mouth;
            let wave = os - self.lrad * 0.985;
            let fi = os / self.tail_a * 0.0045;
            self.jet_e += (fi * fi - self.jet_e) * 0.25;
            self.lj += (z - self.lj) * 0.2;
            self.lj2 += (self.lj - self.lj2) * 0.06;
            let pi = self.lj - self.lj2;
            let mut ts = wave * 15.0 + pi * f64::min(1.6, self.jet_e) * l.jet * 0.34;
            if open != 0.0 {
                ts += ys * 17.0 + pi * f64::min(1.2, ys * ys * 40.0) * l.jet * 0.5;
            }
            ts /= 1.0 + 0.16 * ts.abs();
            self.dcy = ts - self.dcx + 0.9985 * self.dcy;
            self.dcx = ts;
            self.lvl += (self.dcy * self.dcy - self.lvl) * 16e-5;
            let cs = self.dcy * lev_ex;
            ex[ct] = (cs / (1.0 + cs * cs * 0.75).sqrt()) as f32;

            // Under the bonnet: inlet, block, valve gear, turbo, starter, fan.
            self.lin += (zt - self.lin) * self.k_in;
            self.linr += (self.lin - self.linr) * self.k_in_rad;
            let ut = (self.lin - self.linr * 0.97) * 26e-6;
            let rh = ut * 1.25 + 0.55 * ut * ut.abs() - 0.1 * ut * ut * ut / (1.0 + ut * ut * 0.15);
            self.in_env += (flow - self.in_env) * 0.08;
            self.n_in1 += (at - self.n_in1) * 0.2;
            self.n_in2 += (self.n_in1 - self.n_in2) * 0.055;
            let hiss =
                (self.n_in1 - self.n_in2) * self.in_env * (0.25 + 0.75 * w) * if trumpets { 1.5 } else { 1.0 };
            let block = self.sb.run(jumps * 26e-7 * (0.5 + z * 0.12));
            self.mech_x = self.mech_x * 0.6 + click * mech;
            let valves = self.mb.run(self.mech_x * (0.6 + 0.5 * at) + z * mech * 0.012);
            let mut rattle = 0.0;
            if self.kx > 1e-5 || knock + broken + starter > 0.0 || self.kl > 1e-5 {
                self.kl += (self.kx - self.kl) * 0.1;
                self.kx *= 0.9;
                rattle = self.kb.run(self.kl * (1.0 + 0.35 * z)) * 13.0;
                rattle /= 1.0 + 0.8 * rattle.abs();
            }
            let (mut turbo, mut hole) = (0.0, 0.0);
            if leak > 0.002 {
                self.lk_p += (22.0 + 9.0 * self.tfm) / sr;
                if self.lk_p > 1.0 {
                    self.lk_p -= 1.0;
                }
                self.lk1 += (z - self.lk1) * 0.62;
                self.lk2 += (self.lk1 - self.lk2) * 0.2;
                hole += (self.lk1 - self.lk2) * leak * (0.8 + 0.35 * sin(6.2832 * self.lk_p) * a.leak);
            }
            if let Some(q) = q {
                self.tfm += (z - self.tfm) * 0.002;
                self.tph += whine * (1.0 + self.tfm * 0.1) * mt;
                wrap(&mut self.tph);
                self.rush1 += (at - self.rush1) * k_rush;
                self.rush2 += (self.rush1 - self.rush2) * k_rush * 0.3;
                let r = sin(self.tph);
                turbo += (r + 0.22 * sin(2.0 * self.tph + 0.6)) * whistle * (1.0 + self.tfm * 5.0)
                    + (self.rush1 - self.rush2) * rush;
                if self.fl > 0.02 {
                    self.fl_ph += flutter / sr;
                    if self.fl_ph >= 1.0 {
                        self.fl_ph -= 1.0;
                    }
                    let k = if self.fl_ph < 0.08 { self.fl_ph / 0.08 } else { exp(-(self.fl_ph - 0.08) * 5.2) };
                    let g = 0.045 + 0.17 * self.fl * (1.0 - self.fl_ph * 0.6);
                    self.fl_b1 += g * (z - self.fl_b1 * 0.55 - self.fl_b2);
                    self.fl_b2 += g * self.fl_b1;
                    turbo += self.fl_b1 * k * pow(self.fl, 0.8) * 0.75 * q.blow_gain;
                    self.fl *= 1.0 - 2.1 * y;
                }
                if self.bov > 0.01 {
                    let k = 0.1 + 0.32 * self.bov;
                    self.bv1 += k * (at - self.bv1 * 0.9 - self.bv2);
                    self.bv2 += k * self.bv1;
                    turbo += self.bv1 * self.bov * 0.42 * q.blow_gain;
                    self.bov *= 1.0 - 7.5 * y;
                }
            }
            if let Some(b) = &l.blower {
                self.bph += self.rpm / 60.0 * b.lobes * mt;
                wrap(&mut self.bph);
                let p = self.bph;
                turbo += (sin(p) + 0.45 * sin(2.0 * p + 0.4) + 0.2 * sin(3.0 * p + 1.1)) * b.gain * st * (0.3 + 0.7 * rt) * (1.0 + 0.25 * z);
            }
            let inlet = (rh + hiss) * l.in_gain;
            let mut kt = inlet + block * 11.0 + valves * 2.6 + turbo;
            self.lvb += (kt * kt - self.lvb) * 16e-5;
            kt = (kt + (inlet * if trumpets { 1.0 } else { 3.0 } + turbo) * airbox) * lev_bay;
            kt /= 1.0 + 0.12 * kt.abs();
            kt += (rattle * self.gate + hole) * self.lv;
            if starter != 0.0 {
                let r = 0.5 + 0.5 * cos(et * 0.069813);
                let cranking = a.crank > 0.02;
                let k = if cranking { 1.0 } else { 0.0 } * (1.0 - 0.24 * r);
                self.st_f += (k - self.st_f) * if cranking { 0.0016 } else { 18e-5 };
                self.st_p += (300.0 + 130.0 * self.st_f) * self.st_f * mt;
                wrap(&mut self.st_p);
                let s = self.st_p;
                kt += starter
                    * (0.45 + 0.75 * r)
                    * ((sin(s)
                        + 0.7 * sin(2.0 * s + 0.5)
                        + 0.55 * sin(3.0 * s + 1.7)
                        + 0.3 * sin(5.0 * s)
                        + 0.22 * sin(8.0 * s + 1.0))
                        * 0.05
                        + (z * 0.6 + at * 0.4) * 0.022 * (1.0 + sin(s)));
            } else {
                self.st_f = 0.0;
            }
            if fan_l + ping > 0.0 || self.fx > 1e-5 {
                let r = self.fan_p;
                self.fan_p += self.fan_v * 7.0 * y;
                if self.fan_p >= 7.0 {
                    self.fan_p -= 7.0;
                }
                if self.fan_p as usize != r as usize {
                    self.fx += fan_l * FAN[self.fan_p as usize] * (0.7 + 0.5 * z * z) * (self.fan_v / 34.0);
                }
                self.fx *= 0.9;
                self.fz += (self.fx - self.fz) * 0.12;
                let fz = self.fz;
                kt += self.fb.shaped(|_, g| g * fz * (1.0 + 0.5 * at)) * 2.3;
            }
            self.by = kt - self.bx + 0.9975 * self.by;
            self.bx = kt;
            bay[ct] = self.by as f32;

            // Gears.
            let (mi, vs, us) = (ns / 60.0, self.shaft / 60.0, self.g_load);
            self.gj += (at - self.gj) * 0.004;
            self.gl1 += (z - self.gl1) * 0.05;
            let mut cs = 0.0;
            self.g_in += mi * mt;
            if wrap(&mut self.g_in) {
                if a.gbx > 0.3 {
                    cs += (a.gbx - 0.3) * (0.8 + 0.8 * z * z) * (0.25 + us) * 3.4;
                }
                if a.jam != 0.0 {
                    cs += 0.8 * (0.25 + us);
                }
            }
            self.g_out += vs * mt;
            if wrap(&mut self.g_out) && a.dif > 0.02 {
                cs += a.dif * (0.5 + 1.4 * at * at) * (0.3 + us) * 4.5;
            }
            self.g1 += mi * gn * mt * (1.0 + self.gj * 0.004);
            wrap(&mut self.g1);
            self.g2 += vs * gs.pinion * mt * (1.0 + self.gj * 0.003);
            wrap(&mut self.g2);
            let (g1, g2) = (self.g1, self.g2);
            let ui = 1.0
                + (0.2 + 0.5 * a.gbx) * sin(self.g_in)
                + (0.12 + 0.5 * a.dif) * sin(self.g_out + 1.1)
                + self.gj * 3.0
                + self.gl1 * 0.5;
            let mut tone = ui
                * us
                * (sin(g1) + 0.55 * sin(2.0 * g1 + 0.4) + 0.3 * sin(3.0 * g1 + 1.3) + 0.14 * sin(4.0 * g1 + 2.1))
                * 0.8;
            tone += (1.0 + 0.25 * sin(self.g_out))
                * (us * 0.7 + 0.08)
                * (sin(g2) + 0.5 * sin(2.0 * g2) + 0.3 * sin(3.0 * g2 + 0.7))
                * 0.55;
            if gs.drop != 0.0 {
                self.g3 += vs * gs.drop_ratio * gs.drop * mt;
                wrap(&mut self.g3);
                tone += ui * us * (sin(self.g3) + 0.3 * sin(2.0 * self.g3)) * 0.5;
            }
            let chatter = f64::max(0.0, 0.5 - us) * click * (0.5 + z) * if st < 0.45 { 1.0 } else { 0.4 } * 3.0;
            if grind > 0.004 {
                self.gr1 += (at - self.gr1) * 0.45;
                self.gr2 += (self.gr1 - self.gr2) * 0.1;
                let r = f64::max(0.0, sin(g1 * 0.5 + self.gj * 30.0));
                cs += (self.gr1 - self.gr2) * grind * (0.35 + 2.6 * r * r) * 2.4;
            }
            let case = self.cb.run(tone * pt + chatter + cs);
            gear[ct] = ((case * 1.5 + tone * pt * 0.035 * gs.prim) * gs.level * g_gear * 0.5) as f32;
        }
        self.seed = seed;
    }
}
