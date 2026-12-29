//! The driver used for the attract mode and reference times: plans a line and
//! speeds for the whole stage, then steers and slides the car along it.
use crate::data::{Car, TyreSet, SURFACES as MODEL};
use crate::jsmath::*;
use crate::stage::{pools::FILM, soil, Ground, Stage, SURFACES};
use crate::vehicle::{Input, Vehicle};

const G: f64 = 9.81;
const STEP: f64 = 2.0;

pub struct Driver {
    car: &'static Car,
    skill: f64,
    style: f64,
    m: usize,
    /// Racing line and its offset from the centre line.
    x: Vec<f32>,
    z: Vec<f32>,
    o: Vec<f32>,
    k: Vec<f32>,
    len: Vec<f32>,
    mu: Vec<f32>,
    v: Vec<f32>,
    v_real: Vec<f32>,
    pub wants_reset: bool,
    s: Option<f64>,
    stuck_t: f64,
    back_t: f64,
    backs: u32,
    hb_t: f64,
    hb_s: f64,
    thr: f64,
    brk: f64,
    time: f64,
    b_ref: f64,
    d_prev: Option<f64>,
    d_rate: f64,
    pressed: bool,
}

fn at(t: &[f32], s: f64) -> f64 {
    let i = clamp(s / STEP, 0.0, t.len() as f64 - 1.001);
    let n = i as usize;
    t[n] as f64 + (t[n + 1] as f64 - t[n] as f64) * (i - n as f64)
}

impl Driver {
    pub fn new(stage: &Stage, car: &'static Car, skill: f64, tyre: Option<&TyreSet>) -> Driver {
        let mut d = Driver {
            car,
            skill: clamp01(skill),
            style: 0.5,
            m: 0,
            x: vec![],
            z: vec![],
            o: vec![],
            k: vec![],
            len: vec![],
            mu: vec![],
            v: vec![],
            v_real: vec![],
            wants_reset: false,
            s: None,
            stuck_t: 0.0,
            back_t: 0.0,
            backs: 0,
            hb_t: 0.0,
            hb_s: -1e9,
            thr: 0.0,
            brk: 0.0,
            time: 0.0,
            b_ref: 0.0,
            d_prev: None,
            d_rate: 0.0,
            pressed: false,
        };
        let (rx, rz) = d.plan_line(stage, 60);
        d.plan_speed(stage, tyre, &rx, &rz);
        d
    }

    pub fn reset(&mut self) {
        self.s = None;
        self.stuck_t = 0.0;
        self.back_t = 0.0;
        self.wants_reset = false;
        self.hb_t = 0.0;
        self.hb_s = -1e9;
        self.thr = 0.0;
        self.brk = 0.0;
        self.time = 0.0;
        self.backs = 0;
        self.b_ref = 0.0;
        self.d_prev = None;
        self.d_rate = 0.0;
    }

    fn plan_line(&mut self, e: &Stage, rounds: usize) -> (Vec<f32>, Vec<f32>) {
        let r = ((e.n - 1) as f64 / STEP).floor() as usize + 1;
        self.m = r;
        let a = self.car.body.w / 2.0;
        let b: Vec<usize> = (0..r).map(|x| (e.n - 1).min(round(x as f64 * STEP) as usize)).collect();
        let c: Vec<f32> = b.iter().map(|b| e.x[*b]).collect();
        let f: Vec<f32> = b.iter().map(|b| e.z[*b]).collect();
        let u: Vec<f32> = b.iter().map(|b| -e.tz[*b]).collect();
        let p: Vec<f32> = b.iter().map(|b| e.tx[*b]).collect();
        let wide: Vec<f32> = b.iter().map(|b| f64::max(0.05, e.hw[*b] as f64 - a - 0.35) as f32).collect();
        let g: Vec<f64> = (0..r)
            .map(|x| (x.saturating_sub(2)..=(r - 1).min(x + 2)).fold(wide[x], |m, y| m.min(wide[y])) as f64)
            .collect();
        let mut h = vec![0.0f32; r];
        for x in [24usize, 12, 6, 3, 1] {
            for _ in 0..if x == 1 { rounds } else { rounds * 2 } {
                for w in (2 * x..r - 2 * x).step_by(x) {
                    let mid = |c: &[f32], u: &[f32]| {
                        let q = |i: usize| c[i] as f64 + h[i] as f64 * u[i] as f64;
                        (-q(w - 2 * x) + 4.0 * q(w - x) + 4.0 * q(w + x) - q(w + 2 * x)) / 6.0
                    };
                    let z = (mid(&c, &u) - c[w] as f64) * u[w] as f64 + (mid(&f, &p) - f[w] as f64) * p[w] as f64;
                    let o = h[w] as f64;
                    h[w] = clamp(o + (z - o) * 1.3, -g[w], g[w]) as f32;
                }
            }
            if x > 1 {
                let mut y = 2 * x;
                while y < r - 3 * x {
                    for w in 1..x {
                        let (a, b) = (h[y] as f64, h[y + x] as f64);
                        h[y + w] = clamp(a + (b - a) * (w as f64 / x as f64), -g[y + w], g[y + w]) as f32;
                    }
                    y += x;
                }
            }
        }
        let line = |c: &[f32], u: &[f32]| -> Vec<f32> {
            (0..r).map(|i| (c[i] as f64 + h[i] as f64 * u[i] as f64) as f32).collect()
        };
        let (m, d) = (line(&c, &u), line(&f, &p));
        let mut v = vec![0.0f32; r];
        self.len = vec![STEP as f32; r];
        self.k = vec![0.0; r];
        for x in 1..r - 1 {
            let (b, y) = (m[x] as f64 - m[x - 1] as f64, d[x] as f64 - d[x - 1] as f64);
            let (w, s) = (m[x + 1] as f64 - m[x] as f64, d[x + 1] as f64 - d[x] as f64);
            let (l0, l1) = (hypot2(b, y), hypot2(w, s));
            self.len[x] = l1 as f32;
            v[x] = ((b * s - y * w) / (l0 * l1 * 0.5 * (l0 + l1) + 1e-9)) as f32;
        }
        for x in 2..r - 2 {
            let q = |i: usize| v[i] as f64;
            self.k[x] = ((q(x - 2) + 2.0 * q(x - 1) + 3.0 * q(x) + 2.0 * q(x + 1) + q(x + 2)) / 9.0) as f32;
        }
        self.x = m;
        self.z = d;
        self.o = h;
        (u, p)
    }

    fn plan_speed(&mut self, t: &Stage, tyre: Option<&TyreSet>, rx: &[f32], rz: &[f32]) {
        let e = self.m;
        let car = self.car;
        let r = self.skill;
        let wet = tyre.is_some_and(|t| t.wet);
        let grip = |z: usize| {
            SURFACES[z].mu * tyre.map_or(1.0, |t| t.grip[z]) * match z {
                // Leaves something in hand on tyres that grip this well.
                6 if tyre.is_some_and(|t| t.course == "tarmac") => 0.8,
                6 => 0.87,
                4 => 0.93,
                _ => 1.0,
            }
        };
        let (mut h, mut c, mut f) = (vec![0.0f32; e], vec![0.0f32; e], vec![0.0f32; e]);
        for z in 0..e {
            let side = |a: f64| {
                t.ground(self.x[z] as f64 + rx[z] as f64 * a, self.z[z] as f64 + rz[z] as f64 * a)
            };
            let (a, b) = (side(-0.75), side(0.75));
            // Puddles count for the computer as they do for its tyres.
            let water = |g: &Ground| if wet { 1.0 - 0.38 * smooth(FILM, 0.022, t.pool(g.s, g.d)) } else { 1.0 };
            let [p, q] = [&a, &b].map(|g| soil::grip(&g.mix, grip(g.surf as usize), tyre) * water(g));
            h[z] = ((a.h + b.h) / 2.0) as f32;
            c[z] = (0.5 * ((p + q) / 2.0) + 0.5 * f64::min(9.0, p).min(q)) as f32;
            f[z] = ((a.h - b.h) / 1.5) as f32;
        }
        let near = |z: usize, o: isize| (z as isize + o).clamp(0, e as isize - 1) as usize;
        let (mut g, mut m, mut d) = (vec![0.0f32; e], vec![0.0f32; e], vec![0.0f32; e]);
        for z in 0..e {
            let (mut sum, mut w, mut low) = (0.0, 0.0, 9.0f64);
            for o in -2isize..=2 {
                let a = near(z, o);
                let l = 3.0 - o.abs() as f64;
                sum += h[a] as f64 * l;
                w += l;
                low = low.min(c[a] as f64);
            }
            g[z] = (sum / w) as f32;
            d[z] = low as f32;
        }
        for z in 2..e - 2 {
            m[z] = ((g[z + 2] as f64 - 2.0 * g[z] as f64 + g[z - 2] as f64) / (4.0 * STEP * STEP)) as f32;
        }
        let v = car.tyre.grip_f.min(car.tyre.grip_r);
        let x = 0.6 + 0.35 * r;
        let b = 0.8 + 1.3 * r * r;
        let top = car.engine.limiter / 60.0 * 2.0 * std::f64::consts::PI
            / (car.gears.ratios[5] * car.gears.final_drive)
            * car.wheel.radius
            * 0.985;
        // Cornering and crest limits.
        let mut y = vec![0.0f32; e];
        for z in 0..e {
            let k = self.k[z] as f64;
            let mu = d[z] as f64 * v * x;
            let bank = clamp(f[z] as f64, -0.2, 0.2) * sign(k);
            let mut crest = 0.0f64;
            for o in -2..=2 {
                crest = crest.min(m[near(z, o)] as f64);
            }
            let a = k.abs() - mu * crest * if k.abs() > 0.004 { 1.0 } else { 0.0 };
            let mut l = if a > 1e-5 { (G * f64::max(0.05, mu + bank * 0.8) / a).sqrt() } else { 99.0 };
            if crest < -5e-4 {
                l = l.min((G * b / -crest).sqrt());
            }
            y[z] = l.min(top) as f32;
        }
        let slope = |z: usize| (g[(e - 1).min(z + 1)] as f64 - g[z.saturating_sub(1)] as f64) / (2.0 * STEP);
        // Backwards: braking.
        let push = 0.52 + 0.34 * r;
        for z in (0..e - 1).rev() {
            let mu = d[z] as f64 * v;
            let n = y[z + 1] as f64;
            let light = clamp(1.0 + n * n * f64::min(0.0, m[z] as f64) / G, 0.15, 1.0);
            let c = f64::min(1.0, n * n * (self.k[z] as f64).abs() / (mu * G));
            let a = f64::max(0.25, (1.0 - c * c * 0.92).sqrt()) * mu * G * push * light + slope(z) * G * 0.9;
            y[z] = f64::min(y[z] as f64, (n * n + 2.0 * a.max(0.4) * self.len[z] as f64).sqrt()) as f32;
        }
        // Forwards: acceleration.
        let power = car.engine.curve.iter().fold(0.0, |m, [a, b]| f64::max(m, a * b * std::f64::consts::PI / 30.0))
            * car.gears.eff
            * 0.88;
        let mass = car.mass + car.crew;
        let driven = if car.diff.split > 0.0 { 1.0 } else { 0.62 };
        let mut k = y.clone();
        k[0] = k[0].min(5.0);
        for z in 1..e {
            let p = k[z - 1] as f64;
            let s = p.max(4.0);
            let mu = d[z] as f64 * v;
            let i = f64::min(1.0, s * s * (self.k[z] as f64).abs() / (mu * G));
            let a = f64::min(mu * G * driven * (1.0 - i * i * 0.9).sqrt(), power / (mass * s))
                - 0.6 * car.aero.cd_a * s * s / mass
                - 0.2
                - slope(z) * G;
            k[z] = f64::min(y[z] as f64, f64::max(4.0, p * p + 2.0 * a * self.len[z] as f64).sqrt()) as f32;
        }
        self.mu = d;
        self.v = y;
        self.v_real = k;
    }

    /// Predicted time between two stations.
    pub fn estimate(&self, from: f64, to: f64) -> f64 {
        let mut i = 0.0;
        let mut n = (from / STEP).ceil() as usize;
        while (n as f64) < to / STEP && n < self.m {
            i += self.len[n] as f64 / f64::max(1.0, self.v_real[n] as f64);
            n += 1;
        }
        i
    }

    /// Last known station.
    pub fn station(&self) -> Option<f64> {
        self.s
    }

    /// Offset of the planned line from the centre of the road.
    pub fn offset(&self, s: f64) -> f64 {
        at(&self.o, s)
    }

    pub fn control(&mut self, n: &Stage, t: &Vehicle, e: f64) -> Input {
        let r = self.car;
        let o = self.skill;
        self.time += e;
        let (l, h) = (t.cg[0], t.cg[2]);
        let c = hypot2(t.vel[0], t.vel[2]);
        let f = t.forward_speed;
        let mut a = n.project(l, h, self.s);
        if a.1.abs() > 60.0 && self.s.is_some() {
            a = n.project(l, h, None);
        }
        let (u, off) = a;
        self.s = Some(u);
        let half = n.hw[clamp(round(u), 0.0, (n.n - 1) as f64) as usize] as f64;
        let g = &MODEL.model[t.wheels[0].surf as usize & 7];
        let rwd = r.diff.split == 0.0;
        let lock = r.steer.lock;
        let mut i = Input { analog: true, raw: true, ..Input::default() };
        if let Some(p) = self.d_prev {
            if e > 0.0 {
                self.d_rate += (clamp((off - p) / e, -15.0, 15.0) - self.d_rate) * f64::min(1.0, e * 10.0);
            }
        }
        self.d_prev = Some(off);
        let v = half - r.body.w / 2.0 + 0.1;
        let x = off + self.d_rate * 0.6;
        let room = clamp01((v - 0.1 - off.abs().max(x.abs())) / 0.9);
        let y = t.quat;
        let w = 2.0 * (y[0] * y[2] + y[3] * y[1]);
        let s = 1.0 - 2.0 * (y[0] * y[0] + y[1] * y[1]);
        let look = clamp(3.8 + 0.42 * c, 5.0, 26.0);
        let to = f64::min(u + look, (self.m - 2) as f64 * STEP);
        let (mut kx, mut kz) = (at(&self.x, to) - l, at(&self.z, to) - h);
        let mut dist = hypot2(kx, kz);
        if dist == 0.0 {
            dist = 1.0;
        }
        kx /= dist;
        kz /= dist;
        // Heading: where the car points when slow, where it moves when fast.
        let mv = clamp01((c - 2.0) / 4.0);
        let ahead = f >= 0.0;
        let on = if ahead { 1.0 } else { 0.0 };
        let mut hx = w * (1.0 - mv) + t.vel[0] / c.max(0.1) * mv * on + if ahead { 0.0 } else { w * mv };
        let mut hz = s * (1.0 - mv) + t.vel[2] / c.max(0.1) * mv * on + if ahead { 0.0 } else { s * mv };
        let len = match hypot2(hx, hz) {
            0.0 => 1.0,
            v => v,
        };
        hx /= len;
        hz /= len;
        let err = atan2(hx * kz - hz * kx, hx * kx + hz * kz);
        let curve = 2.0 * sin(clamp(err, -1.3, 1.3)) / dist;
        let grip = at(&self.mu, u) * r.tyre.grip_f * G;
        let q = at(&self.k, u);
        let k = r.wheelbase;
        let yr = k / 2.0 + r.cg.z;
        let mass = r.mass + r.crew;
        let peak = atan(g.py);
        let beta = if c > 2.0 && f > 0.0 { t.beta } else { 0.0 };
        let yaw = -t.yaw_rate;
        let lt = 1.12 * grip / c.max(3.0);
        let et = clamp(curve * c, -lt, lt);
        let b = clamp(curve * c * c / grip, -1.2, 1.2);
        let xt = b.abs();
        let yt = sign(b);
        let it = clamp((g.py - 0.12) / 0.1, 0.15, 1.0);
        let slide = self.style
            * it
            * room
            * if rwd { 0.75 } else { 0.62 }
            * clamp((42.0 - c) / 20.0, 0.15, 1.0)
            * clamp01((xt - 0.3) / 0.4);
        let mut dt = clamp(
            yr * et / c.max(4.0)
                - yt * (peak * (1.0 - f64::max(0.0, 1.0 - xt.min(0.97)).sqrt()) * 0.9 + slide),
            -0.85,
            0.85,
        );
        dt *= clamp01((c - 4.0) / 4.0);
        self.b_ref += (dt - self.b_ref) * f64::min(1.0, e * 7.0);
        dt = self.b_ref;
        let ft = clamp(et + 3.2 * (beta - dt), -2.6, 2.6);
        let vt = 7.5 * (ft - yaw);
        let lat = et * c + clamp(et * c + t.path_rate * c, -0.5 * grip, 0.5 * grip) * 0.35;
        let load = mass * G * yr / k * 0.5 * 2.0;
        let need = (mass * lat * yr / k + r.inertia.yaw * vt / k * 1.0)
            / (f64::max(0.12, at(&self.mu, u)) * r.tyre.grip_f * load);
        let xx = need.abs().min(1.6);
        let tt = if xx < 0.96 { 1.0 - (1.0 - xx).sqrt() } else { 0.8 + (xx - 0.96) * 0.6 };
        let mix = clamp01((c - 1.5) / 4.0);
        let angle = if c > 1.5 && f > 0.0 {
            (t.front_dir + sign(need) * peak * tt) * mix + k * curve * 1.15 * (1.0 - mix)
        } else {
            clamp(err * 1.6, -1.0, 1.0) * lock
        };
        let mut steer = clamp(angle / lock, -1.0, 1.0);

        // Speed.
        let mut gt = at(&self.v, u + c * 0.1).min(at(&self.v, u + c * 0.32));
        let over = off.abs() - v;
        let soon = if x * self.d_rate > 0.0 { x.abs() - v } else { -1.0 };
        if over > 0.0 {
            gt = gt.min(f64::max(8.0, gt * (1.0 - 0.25 * over)));
        }
        let finish = n.finish_s as f64;
        if u > finish {
            gt = gt.min((2.0 * 3.2 * grip / 7.5 * f64::max(0.0, (n.n - 1) as f64 - u - 14.0)).sqrt());
        }
        gt *= 1.0 - clamp((err.abs() - 0.35) * 0.8, 0.0, 0.6);
        let ht = gt - c;
        let (mut thr, mut brk) = (0.0, 0.0);
        if ht < -0.6 {
            brk = clamp01((-ht - 0.4) * (0.2 + 0.06 * o));
        } else {
            thr = clamp01(0.3 + ht * 0.55);
        }
        if gt < 1.0 && u > finish {
            thr = 0.0;
            brk = f64::max(brk, 0.4);
        }
        if soon > 0.0 && c > 8.0 {
            thr *= clamp(1.0 - 1.1 * soon, 0.12, 1.0);
            if soon > 0.7 && brk < 0.25 {
                brk = f64::min(0.25, (soon - 0.7) * 0.5);
            }
        }
        if t.air_time > 0.03 {
            brk = 0.0;
            thr = f64::min(thr, 0.4);
        }
        let mut om = 0.0;
        for w in &t.wheels[if rwd { 2 } else { 0 }..] {
            if w.contact {
                om = f64::max(om, w.omega);
            }
        }
        let spin = (om * r.wheel.radius - f.max(0.0)) / f.max(6.0);
        let most = g.px * if rwd { 1.25 } else { 1.8 };
        if spin > most {
            thr *= clamp(1.0 - (spin - most) * if rwd { 2.2 } else { 1.1 }, 0.12, 1.0);
        }
        let wild = beta.abs() - dt.abs().max(0.3);
        if wild > 0.08 {
            thr *= clamp(1.0 - (wild - 0.08) * if rwd { 2.4 } else { 0.9 }, 0.12, 1.0);
        }
        if beta.abs() > 0.5 {
            brk *= 0.4;
        }

        // Handbrake turns.
        self.hb_t -= e;
        let bend = at(&self.k, u + c * 0.3);
        let lazy = yt != 0.0 && (beta - dt) * yt > 0.16;
        if o > 0.3
            && self.hb_t <= -0.6
            && u - self.hb_s > 18.0
            && c > 7.0
            && room > 0.3
            && sign(bend) == yt
            && lazy
            && t.air_time == 0.0
        {
            let turn = self.turn(u, 26.0).abs();
            if c < 19.0 && bend.abs() > 0.058 && turn > 0.9 {
                self.hb_t = 0.55;
                self.hb_s = u;
            } else if self.style > 0.35 && c < 25.0 && bend.abs() > 0.017 && turn > 0.45 && it > 0.6 && ht < 2.0 {
                self.hb_t = 0.3 + 0.25 * (self.style - 0.35);
                self.hb_s = u;
            }
        }
        if self.hb_t > 0.0 {
            if beta.abs() > dt.abs() * 0.72 || need * yt < 0.0 || room == 0.0 {
                self.hb_t = 0.0;
            } else {
                i.handbrake = 1.0;
                thr = 0.0;
                brk = f64::min(brk, 0.35);
            }
        } else if lazy && self.style > 0.3 && q.abs() > 0.012 && xt > 0.45 && ht > -2.5 && room > 0.2 {
            thr = f64::max(thr, self.style * if rwd { 0.7 } else { 0.9 });
        }

        // Getting unstuck.
        if c < 1.2 && u < finish + 20.0 && self.time > 1.5 && !t.hold {
            self.stuck_t += e;
        } else if self.back_t <= 0.0 {
            self.stuck_t = f64::max(0.0, self.stuck_t - e * 2.0);
        }
        if self.back_t > 0.0 {
            self.back_t -= e;
            thr = 0.0;
            brk = 1.0;
            steer = -steer;
            self.stuck_t = 0.0;
            if self.back_t <= 0.0 {
                self.time = 0.0;
            }
        } else if self.stuck_t > 1.1 {
            self.back_t = 2.2;
            self.stuck_t = 0.0;
            self.backs += 1;
        }
        if self.backs > 3 || (t.up_y < 0.3 && c < 1.5) || off.abs() > 45.0 {
            self.wants_reset = true;
        }
        if !t.settings.auto_gear && !t.engine.shifting {
            self.shift(&mut i, t, c, thr, brk);
            if t.engine.gear == -1 && self.back_t > 0.0 {
                (thr, brk) = (brk * 0.7, thr);
            }
        }
        self.thr += clamp(thr - self.thr, -e * 12.0, e * 7.0);
        self.brk += clamp(brk - self.brk, -e * 12.0, e * 9.0);
        i.throttle = self.thr;
        i.brake = self.brk;
        i.steer = steer;
        if self.back_t <= 0.0 && c < 0.8 && i.brake > 0.4 {
            i.brake = 0.4;
        }
        i
    }

    fn shift(&mut self, i: &mut Input, t: &Vehicle, speed: f64, thr: f64, brk: f64) {
        let was = std::mem::take(&mut self.pressed);
        if was {
            return;
        }
        let r = self.car;
        let gear = t.engine.gear;
        let rpm = t.engine.rpm;
        let best = r.engine.shift_rpm;
        let g = |n: i32| r.gears.ratios[n as usize - 1];
        if self.back_t > 0.0 && speed < 2.0 && gear > -1 {
            i.gear_down = true;
        } else if self.back_t <= 0.0 && gear < 1 {
            i.gear_up = true;
        } else if gear > 0
            && gear < 6
            && rpm > best
            && thr > 0.3
            && speed * g(gear) > 0.6 * best * r.wheel.radius / r.gears.final_drive / 9.549
        {
            i.gear_up = true;
        } else if gear > 1 && rpm * g(gear - 1) / g(gear) < best * if brk > 0.2 { 0.8 } else { 0.72 } {
            i.gear_down = true;
        }
        self.pressed = i.gear_up || i.gear_down;
    }

    /// How far the line turns over the next `len` metres.
    fn turn(&self, s: f64, len: f64) -> f64 {
        let n = f64::max(0.0, (s / STEP).floor()) as usize;
        let r = (self.m - 1).min(((s + len) / STEP).ceil() as usize);
        (n..r).map(|o| self.k[o] as f64 * self.len[o] as f64).sum()
    }
}
