//! Crash damage: ties the bending structure, the tyres and the faults to the car.
use super::faults::{self, Faults, STALL_AT};
use super::frame::{Bind, Frame, Ob, Rigid, MAX_OBS};
use super::parts::Parts;
use super::skin::Skin;
use super::tread::Tread;
use super::wreck::{machinery, mil, wheel_of, zone_of, Wreck};
use super::{Axes, Blow, EventKind, Vehicle, BODY, LOW};
use crate::data::{structure, Car};
use crate::jsmath::*;
use crate::stage::{Solid, SolidKind, Stage};

/// Tyre squash at which the rim takes the blow.
pub const RIM_AT: f64 = 0.075;
const RIM_K: f64 = 7e5;
const RIM_FLAT: f64 = 12e4;
const RIM_STRUT: f64 = 6e4;
const RIM_WEAR: f64 = 1e-6;
const RIM_GROUND: [f64; 8] = [1.0, 1.0, 0.7, 0.6, 0.7, 0.3, 1.0, 0.5];
const TREAD_FLAT: f64 = 95e3;
const GROUND_AT: f64 = 3.2;
const BELLY_AT: f64 = 9.5;
const LAND_AT: f64 = 7.0;
/// Toppled posts that can be against the car at once.
const GHOSTS: usize = 4;

#[derive(Clone, Copy, Default)]
struct Ghost {
    ob: Ob,
    t: f64,
    fresh: bool,
}

#[derive(Clone)]
pub struct Damage {
    pub frame: Frame,
    pub faults: Faults,
    tread: Tread,
    obs: Vec<Ob>,
    pub on: bool,
    strength: f64,
    k: f64,
    /// Time left in which the structure meets the ground too.
    crash: f64,
    ghosts: [Ghost; GHOSTS],
    idle: f64,
    crunch_t: f64,
    crunch_sum: f64,
    n_dead: u32,
    dirty: bool,
    v0: [f64; 3],
    shed_seen: usize,
    slide_t: f64,
    blow: f64,
    /// What the resting car leans on: point, direction, and the point in car axes.
    lean: [[f64; 3]; 3],
    leans: bool,
    at: ([f64; 3], [f64; 4]),
    still_t: f64,
    strike: [f64; 4],
    pinch: [f64; 4],
    perch: bool,
    still: Still,
    /// Goes up whenever the shape of the car changes.
    pub version: u32,
    binds: Vec<Bind>,
    /// Cabin box and extra planes, which nothing solid gets through.
    pub cell_lo: [f64; 3],
    pub cell_hi: [f64; 3],
    pub cell_cut: Vec<[f64; 4]>,
    pub skin: Option<Box<Skin>>,
    pub parts: Option<Box<Parts>>,
    /// How far each wheel has been pushed in, in the last two steps, and which part of the way
    /// between them is drawn.
    hubs: [[[f64; 3]; 4]; 2],
    part: f64,
    /// Versions of the panels whose turning is worked out.
    turned: Vec<u32>,
}
#[derive(Clone, Copy, Default)]
struct Still {
    cg: [f64; 3],
    q: [f64; 4],
    comp: [f64; 4],
    controls: [f64; 4],
    gear: i32,
}

impl Damage {
    pub fn new(car: &Car, wx: [f64; 4], wz: [f64; 4], half: f64) -> Damage {
        const G: f64 = 0.05;
        let spec = structure(&car.id);
        let (c, u, p, m) = (&spec.cell, car.cg.y, car.cg.z, half - 0.17);
        Damage {
            frame: Frame::new(car, spec),
            faults: Faults::new(car, spec, wx, wz),
            tread: Tread::new(car.wheel.radius),
            obs: Vec::with_capacity(MAX_OBS),
            on: false,
            strength: 1.0,
            k: 1.0,
            crash: 0.0,
            ghosts: Default::default(),
            idle: 9.0,
            crunch_t: 0.0,
            crunch_sum: 0.0,
            n_dead: 0,
            dirty: false,
            v0: [0.0; 3],
            shed_seen: 0,
            slide_t: 0.0,
            blow: 0.0,
            lean: [[0.0; 3]; 3],
            leans: false,
            at: ([0.0; 3], [0.0; 4]),
            still_t: 0.0,
            strike: [0.0; 4],
            pinch: [0.0; 4],
            perch: false,
            still: Still::default(),
            version: 0,
            binds: vec![],
            cell_lo: [-m, c.min[1] - u, c.min[2] + G - p],
            cell_hi: [m, c.max[1] - G - u, c.max[2] - G - p],
            cell_cut: c
                .planes
                .iter()
                .filter(|v| v[..3].iter().filter(|x| **x != 0.0).count() > 1)
                .map(|v| [v[0], v[1], v[2], v[3] - G - v[1] * u - v[2] * p])
                .collect(),
            skin: None,
            parts: None,
            hubs: [[[0.0; 3]; 4]; 2],
            part: 1.0,
            turned: vec![],
        }
    }
    pub(super) fn fit(&mut self, v: &Vehicle, without: &[&str]) {
        let skin = Skin::new(&v.car.id, &self.frame);
        self.parts = Some(Box::new(Parts::new(v, &skin, without)));
        self.skin = Some(Box::new(skin));
    }

    /// Gets the bodywork ready for a picture `t` of the way through the last step, with the car
    /// drawn at `pos`, `quat`.
    pub(super) fn dress(&mut self, t: f64, pos: [f64; 3], quat: [f64; 4]) {
        let (Some(skin), Some(parts)) = (&mut self.skin, &mut self.parts) else { return };
        parts.place(t, pos, quat);
        skin.part = t;
        self.part = t;
        self.turned.resize(skin.panels.len(), 0);
        if skin.damaged {
            for i in 0..skin.panels.len() {
                let now = skin.panels[i].version;
                if std::mem::replace(&mut self.turned[i], now) != now {
                    skin.turn(i);
                }
            }
        }
    }

    /// After each step.
    pub(super) fn follow_hubs(&mut self) {
        let f = &self.frame;
        self.hubs[0] = self.hubs[1];
        self.hubs[1] = std::array::from_fn(|i| if f.damaged { f.hub(i) } else { f.wheel[i].d });
    }
    /// The wheels were put there, not pushed.
    fn still_hubs(&mut self) {
        self.follow_hubs();
        self.follow_hubs();
    }
    /// How far a wheel is drawn from its place.
    pub fn hub(&self, i: usize) -> [f64; 3] {
        let [a, b] = [self.hubs[0][i], self.hubs[1][i]];
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * self.part)
    }

    pub fn clean(&self, v: &Vehicle) -> bool {
        !self.frame.damaged && !v.effects.on
    }

    /// Before a step: finds what the structure may touch and wakes it.
    pub(super) fn begin(&mut self, e: &mut Vehicle, stage: &Stage, t: f64) {
        self.k = e.settings.damage;
        self.on = self.k > 0.0;
        self.obs.clear();
        if !self.on {
            if self.frame.awake {
                self.frame.sleep();
            }
            return;
        }
        self.strength = 1.0 / self.k;
        let ax = Axes::new(&e.quat);
        let tipped = e.up_y < 0.8;
        for &id in &e.sol {
            let g = &stage.solids[id];
            if g.down.get() || g.mass > 0.0 {
                continue;
            }
            let (m, d) = (g.x - e.cg[0], g.z - e.cg[2]);
            let v = 0.16 + g.r + e.speed * t * 1.5;
            let x = if tipped {
                hypot2(m, d) - 2.4
            } else {
                let b = (m * ax.l[0] + d * ax.l[2]).abs();
                let y = m * ax.f[0] + d * ax.f[2];
                let w = f64::max(0.0, b - e.box_hi[0] - 0.06);
                let s = f64::max(0.0, f64::max(y - e.box_hi[2] - 0.06, e.box_lo[2] - 0.06 - y));
                (w * w + s * s).sqrt()
            };
            if x < v {
                self.obs.push(ob(stage, id, g));
            }
        }
        for (k, p) in self.ghosts.iter_mut().enumerate() {
            if p.t > 0.0 {
                p.t -= t;
                p.ob.ghost = Some(k);
                self.obs.push(p.ob);
            }
        }
        self.tread.begin(&mut self.frame, &self.obs);
        if self.perch {
            return;
        }
        let r = &mut self.frame;
        if self.crash > 0.0 || (!self.obs.is_empty() && (r.awake || e.speed > 0.08 || crept(&self.at, e))) {
            r.wake(&e.cg, &e.quat, &e.vel, &e.angvel);
        }
        if !r.awake {
            return;
        }
        for (k, p) in self.ghosts.iter_mut().enumerate() {
            if p.fresh {
                p.fresh = false;
                if p.t > 0.0 && !r.clear(&mut p.ob) {
                    p.t = 0.0;
                    p.ob.down = true;
                }
                if let Some(o) = self.obs.iter_mut().find(|o| o.ghost == Some(k)) {
                    *o = p.ob;
                }
            }
        }
        if self.crash <= 0.0 {
            r.ground_on = false;
        } else {
            r.ground(stage, e.up_y, t);
            // The structure carries the car now, except for its belly.
            let bon = &mut e.bon;
            e.active.retain(|&m| {
                let keep = (m > 1 && m < 6) || m >= BODY;
                if !keep {
                    bon[m] = false;
                }
                keep
            });
        }
        self.v0 = e.vel;
        r.csum = 0.0;
        r.cp = [0.0; 3];
        r.cq = [0.0; 3];
        r.cn = [0.0; 3];
        r.last_ob = None;
    }

    /// The car was put somewhere else.
    pub(super) fn moved(&mut self, v: &Vehicle) {
        self.perch = false;
        self.strike = [-1.0; 4];
        self.tread.clear(&mut self.frame);
        self.lifted();
        self.leans = false;
        self.crash = 0.0;
        self.idle = 9.0;
        self.obs.clear();
        self.blow = 0.0;
        self.crunch_sum = 0.0;
        self.still_t = 0.0;
        for t in &mut self.ghosts {
            t.t = 0.0;
        }
        if let Some(p) = &mut self.parts {
            p.moved(v);
        }
    }
    pub(super) fn shift(&mut self, d: [f64; 3]) {
        if self.frame.awake {
            self.frame.shift(d);
        }
    }
    pub(super) fn lifted(&mut self) {
        if self.frame.awake {
            self.frame.sleep();
        }
    }

    pub(super) fn sub(&mut self, v: &mut Vehicle, t: f64) {
        if self.on {
            self.rims(v);
        }
        if self.frame.awake {
            self.leans = false;
            self.tread.step(v, &mut self.frame, t);
            let body = Rigid {
                cg: &v.cg, q: &v.quat, v: &mut v.vel, w: &mut v.angvel, inertia: &v.inertia, mass: v.m,
            };
            self.frame.step(t, body, &mut self.obs, self.strength);
            for o in &self.obs {
                if let Some(k) = o.ghost {
                    self.ghosts[k].ob = *o;
                }
            }
        } else if self.leans {
            self.lean(v);
        }
    }

    /// Holds a resting car against what it leans on without running the structure.
    fn lean(&mut self, v: &mut Vehicle) {
        let ax = Axes::new(&v.quat);
        let [a, n, own] = self.lean;
        let (w, s) = (n[0], n[2]);
        let r = ax.world(own[0], own[1], own[2]);
        let e = (v.cg[0] + r[0] - a[0]) * w + (v.cg[2] + r[2] - a[2]) * s;
        if e > 0.03 {
            self.leans = false;
            return;
        }
        if e >= 0.0 {
            return;
        }
        v.cg[0] -= w * e * 0.2;
        v.cg[2] -= s * e * 0.2;
        let i = v.angvel;
        let k = (v.vel[0] + i[1] * r[2] - i[2] * r[1]) * w + (v.vel[2] + i[0] * r[1] - i[1] * r[0]) * s;
        if k >= 0.0 {
            return;
        }
        let inertia = v.inertia;
        let turn = |q: [f64; 3]| {
            let a = super::dot(&q, &ax.l) / inertia[0];
            let b = super::dot(&q, &ax.u) / inertia[1];
            let c = super::dot(&q, &ax.f) / inertia[2];
            let t: [f64; 3] = std::array::from_fn(|i| a * ax.l[i] + b * ax.u[i] + c * ax.f[i]);
            t
        };
        let d = turn([r[1] * s, r[2] * w - r[0] * s, -r[1] * w]);
        let h = -k / (1.0 / v.m + (d[1] * r[2] - d[2] * r[1]) * w + (d[0] * r[1] - d[1] * r[0]) * s);
        v.vel[0] += w * h / v.m;
        v.vel[2] += s * h / v.m;
        for k in 0..3 {
            v.angvel[k] += d[k] * h;
        }
        let i = v.angvel;
        let q = v.vel[0] + i[1] * r[2] - i[2] * r[1];
        let y = v.vel[1] + i[2] * r[0] - i[0] * r[2];
        let z = v.vel[2] + i[0] * r[1] - i[1] * r[0];
        let along = q * w + z * s;
        let j = [q - along * w, y, z - along * s];
        let l = hypot(&j) + 1e-6;
        let f = -f64::min(0.5 * h, l * v.m * 0.3) / l;
        let j = j.map(|j| j * f);
        let d = turn(super::cross(&r, &j));
        for k in 0..3 {
            v.vel[k] += j[k] / v.m;
            v.angvel[k] += d[k];
        }
    }

    /// A body point meets the ground at `e` m/s.
    pub(super) fn ground(&mut self, o: &Vehicle, t: usize, e: f64, n: [f64; 3]) {
        if !self.on || e < GROUND_AT {
            return;
        }
        let l = super::dot(&n, &Axes::new(&o.quat).f);
        let belly = t < LOW && o.up_y > 0.75 && !((t < 2 && l < -0.32) || (t > 7 && t < 10 && l > 0.32));
        if !belly || e > BELLY_AT {
            self.crash = f64::max(self.crash, 0.5);
        }
    }

    /// A post was knocked over; what is left of it still pushes the structure for a moment.
    pub(super) fn post(&mut self, id: usize, t: &Solid, e: f64, i: f64) {
        if !self.on {
            return;
        }
        let mut n = 0;
        for k in 1..GHOSTS {
            if self.ghosts[k].t < self.ghosts[n].t {
                n = k;
            }
        }
        let r = hypot2(e, i);
        let ob = Ob {
            x: t.x + e,
            y: t.y,
            z: t.z + i,
            r: t.r + 0.04,
            h: if t.h != 0.0 { t.h } else { 2.0 },
            mass: clamp(t.heft() * 0.35, 1.0, 120.0),
            vx: 0.0,
            vz: 0.0,
            ux: if r > 1e-6 { e / r } else { 0.0 },
            uz: if r > 1e-6 { i / r } else { 0.0 },
            down: false,
            solid: id,
            ghost: Some(n),
            wall: false,
        };
        self.ghosts[n] = Ghost { ob, t: 0.14, fresh: true };
        if let Some(o) = self.obs.iter_mut().find(|o| o.ghost == Some(n)) {
            *o = ob;
        }
    }

    /// Hard knocks on the rims: punctures and tired struts.
    fn rims(&mut self, t: &mut Vehicle) {
        for o in 0..4 {
            let (a, r) = (t.pen[o], self.tread.f[o]);
            if t.effects.lost[o] {
                self.strike[o] = -1.0;
            } else if a > RIM_AT || r > 0.0 {
                if self.strike[o] < 0.0 {
                    continue;
                }
                let l = if a > RIM_AT {
                    (t.car.tyre.kv * a + RIM_K * (a - RIM_AT)) * RIM_GROUND[t.surf_w[o] as usize]
                } else {
                    0.0
                };
                self.strike[o] = self.strike[o].max(l).max(r);
                self.pinch[o] = self.pinch[o].max(l / RIM_FLAT).max(r / TREAD_FLAT);
            } else if self.strike[o] < 0.0 {
                self.strike[o] = 0.0;
                self.pinch[o] = 0.0;
            } else if self.strike[o] > 0.0 {
                let l = self.strike[o] * self.k;
                let flat = self.pinch[o] * self.k * t.puncture_rate.sqrt() > 1.0;
                self.strike[o] = 0.0;
                self.pinch[o] = 0.0;
                if flat {
                    self.faults.puncture(t, o, false);
                }
                if l > RIM_STRUT {
                    self.wear(t, o, (l - RIM_STRUT) * RIM_WEAR);
                }
            }
        }
    }
    pub(super) fn land(&mut self, v: &mut Vehicle, t: f64) {
        if self.on && t > LAND_AT {
            for e in 0..4 {
                if !v.effects.lost[e] {
                    self.wear(v, e, (t - LAND_AT) * if e < 2 { 0.055 } else { 0.035 } * self.k);
                }
            }
        }
    }
    fn wear(&mut self, v: &mut Vehicle, wheel: usize, i: f64) {
        let r = faults::at(faults::STRUT, wheel);
        self.faults.hurt(v, r, self.faults.h[r] + i, false);
        self.faults.apply(v, &self.frame);
    }
    pub(super) fn cabin(&mut self, dv: f64) {
        self.blow += dv;
    }

    /// After a step: messages, faults, and going back to sleep.
    pub(super) fn end(&mut self, e: &mut Vehicle, stage: &Stage, t: f64) {
        if !self.on {
            if self.parts.as_ref().is_some_and(|p| p.any) {
                self.update_parts(e, stage, t);
            }
            return;
        }
        if self.frame.awake {
            self.contact(e, t);
        }
        self.tread.end(e, t);
        if self.crash > 0.0 {
            self.crash -= t;
            let touching = self.frame.awake && self.frame.csum > 0.0;
            if e.up_y < 0.75 && e.speed > 0.5 && e.air_time < 1.5 {
                self.crash = f64::max(self.crash, 0.3);
            }
            if e.air_time > 0.1 && e.speed > 6.0 {
                self.crash = f64::max(self.crash, 0.2);
            }
            if touching && (e.speed > 0.4 || hypot(&e.angvel) > 0.4) {
                self.crash = f64::max(self.crash, 0.25);
            }
        }
        if self.frame.awake && self.obs.is_empty() && self.crash <= 0.0 && self.idle > 0.3 {
            self.rest(e);
        }
        if self.perch {
            self.perched(e);
        } else if self.frame.awake {
            let w = e.angvel;
            if e.speed < 0.05 && w[0].abs() + w[1].abs() + w[2].abs() < 0.05 && e.throttle < 0.05 {
                self.still_t += t;
                if self.still_t > 0.5 {
                    self.crash = 0.0;
                    self.rest(e);
                    if self.tread.on {
                        self.perch = true;
                        self.still =
                            Still { cg: e.cg, q: e.quat, comp: e.comp, controls: controls(e), gear: e.gear };
                        return;
                    }
                    let n = &mut self.lean[1];
                    let r = hypot2(n[0], n[2]);
                    if !self.obs.is_empty() && self.idle < 0.1 && r > 0.7 {
                        n[0] /= r;
                        n[2] /= r;
                        let ax = Axes::new(&e.quat);
                        let d: [f64; 3] = std::array::from_fn(|k| self.lean[0][k] - e.cg[k]);
                        self.lean[2] = [super::dot(&ax.l, &d), super::dot(&ax.u, &d), super::dot(&ax.f, &d)];
                        self.leans = true;
                    }
                }
            } else {
                self.still_t = 0.0;
            }
        }
        if e.effects.on {
            self.faults.update(e, &self.frame, t);
        }
        if let Some(s) = &mut self.skin {
            s.step(e, &self.frame, &self.obs, &self.v0);
        }
        self.update_parts(e, stage, t);
    }
    fn update_parts(&mut self, e: &mut Vehicle, stage: &Stage, t: f64) {
        if let (Some(p), Some(s)) = (&mut self.parts, &mut self.skin) {
            p.update(e, stage, s, &self.frame, &mut self.faults, t);
        }
    }

    fn contact(&mut self, e: &mut Vehicle, t: f64) {
        let i = &self.frame;
        let n = i.csum;
        if n > 0.0 {
            let at = i.cp.map(|c| c / n);
            let f = hypot(&i.cn);
            let u = i.cn.map(|c| c / if f != 0.0 { f } else { 1.0 });
            let m = hypot(&i.cq) / e.m;
            let solid = i.last_ob.filter(|o| o.ghost.is_none()).map(|o| o.solid);
            let x: [f64; 3] = std::array::from_fn(|k| at[k] - e.cg[k]);
            let w = e.angvel;
            let s = [
                self.v0[0] + w[1] * x[2] - w[2] * x[1],
                self.v0[1] + w[2] * x[0] - w[0] * x[2],
                self.v0[2] + w[0] * x[1] - w[1] * x[0],
            ];
            let speed = -super::dot(&s, &u);
            let slide = f64::max(0.0, super::dot(&s, &s) - speed * speed).sqrt();
            let surf = if solid.is_some() { None } else { Some(e.bs[0]) };
            if self.idle > 0.12 && speed > 0.6 {
                let kind = EventKind::Hit {
                    solid,
                    dv: f64::min(speed, 1.1 * speed),
                    speed,
                    surf,
                    launch: None,
                    spin: [0.0; 3],
                    by: Blow::Frame,
                };
                e.emit(kind, speed / if solid.is_some() { 16.0 } else { 20.0 }, at, u);
            }
            self.lean[0] = at;
            self.lean[1][0] = u[0];
            self.lean[1][2] = u[2];
            self.idle = 0.0;
            self.crunch_sum += f64::max(0.0, m - 11.0 * t);
            self.crunch_t -= t;
            if self.crunch_t <= 0.0 {
                self.crunch_t = 0.033;
                if self.crunch_sum > 0.12 {
                    let kind = EventKind::Crunch { solid, dv: self.crunch_sum, speed, slide, surf };
                    e.emit(kind, self.crunch_sum / 3.0, at, u);
                }
                self.crunch_sum = 0.0;
            }
            self.slide_t -= t;
            if slide > 1.5 && self.slide_t <= 0.0 {
                self.slide_t = 0.06;
                e.emit(EventKind::Scrape { solid, speed: slide, surf, steel: true }, slide / 25.0, at, u);
            }
            self.blow += m.abs();
        } else {
            self.idle += t;
            self.crunch_t = 0.0;
        }
        self.blow *= exp(-t / 0.09);
        if self.blow > STALL_AT {
            self.faults.knock(e, self.blow);
            self.blow = 0.0;
        }
        let i = &mut self.frame;
        if i.n_dead != self.n_dead || (i.held && e.tick & 7 == 0) {
            self.dirty |= i.n_dead != self.n_dead;
            self.n_dead = i.n_dead;
            i.detach();
            while self.shed_seen < i.shed.len() {
                self.dirty = true;
                if let (Some(p), Some(s)) = (&mut self.parts, &mut self.skin) {
                    p.shed(e, s, &i.shed[self.shed_seen]);
                }
                self.shed_seen += 1;
            }
        }
        if (n > 0.0 || self.tread.on) && i.damaged {
            self.dirty = true;
        }
        if self.dirty && (e.tick & 3 == 0 || n == 0.0) {
            self.dirty = false;
            self.version += 1;
            self.faults.crush(e, &mut self.frame);
            self.shape(e);
        }
    }

    /// Moves the body's contact points and box with the metal.
    fn shape(&mut self, t: &mut Vehicle) {
        let e = &self.frame;
        if self.binds.is_empty() {
            self.binds =
                t.b0[..BODY].iter().map(|b| e.bind([b[0], b[1] + t.cgy, b[2] + t.cgz], 3, |_| false)).collect();
        }
        for l in 0..BODY {
            if (2..6).contains(&l) {
                continue;
            }
            if let Some(i) = e.sample(&self.binds[l]) {
                t.b[l] = [
                    t.b0[l][0] + clamp(i[0], -0.6, 0.6),
                    t.b0[l][1] + clamp(i[1], -0.4, 0.4),
                    t.b0[l][2] + clamp(i[2], -1.2, 1.2),
                ];
            }
        }
        let (mut n, mut r) = (-9.0, 9.0);
        for l in 0..e.n {
            if e.gone[l] || e.kind[l] != 0 {
                continue;
            }
            let h = e.p[l * 3 + 2] + e.u[l * 3 + 2];
            if h > n {
                n = h;
            }
            if h < r {
                r = h;
            }
        }
        t.box_hi[2] = clamp(n + 0.11, 0.8, t.box_z0[1] + 0.15);
        t.box_lo[2] = clamp(r - 0.11, t.box_z0[0] - 0.15, -0.8);
    }

    /// Keeps a car that hangs on something exactly still until the driver does something.
    fn perched(&mut self, t: &mut Vehicle) {
        let e = self.still;
        t.cg = e.cg;
        t.quat = e.q;
        t.comp = e.comp;
        t.vel = [0.0; 3];
        t.angvel = [0.0; 3];
        t.cd = [0.0; 4];
        t.speed = 0.0;
        let now = controls(t);
        let change: f64 = (0..4).map(|k| (now[k] - e.controls[k]).abs()).sum();
        if change > 0.03 || t.gear != e.gear {
            self.perch = false;
            self.still_t = 0.0;
            self.frame.wake(&t.cg, &t.quat, &t.vel, &t.angvel);
        }
    }

    fn rest(&mut self, v: &mut Vehicle) {
        self.at = (v.cg, v.quat);
        self.frame.sleep();
        if self.frame.damaged {
            self.faults.crush(v, &mut self.frame);
            self.shape(v);
        } else {
            self.frame.u.fill(0.0);
        }
    }

    pub(super) fn repair(&mut self, e: &mut Vehicle) {
        self.frame.repair();
        self.faults.repair(e);
        self.n_dead = 0;
        self.shed_seen = 0;
        self.crash = 0.0;
        for n in &mut self.ghosts {
            n.t = 0.0;
        }
        e.b = e.b0;
        e.box_lo[2] = e.box_z0[0];
        e.box_hi[2] = e.box_z0[1];
        for n in &mut e.wheels {
            n.bent = 0.0;
        }
        if let (Some(p), Some(s)) = (&mut self.parts, &mut self.skin) {
            s.repair(&self.frame, None);
            p.repair(&mut e.effects, s, &mut self.faults, None);
        }
        self.version += 1;
        self.still_hubs();
    }

    /// Does some of the jobs of a service.
    pub(super) fn mend(&mut self, e: &mut Vehicle, jobs: &[String]) {
        let zones: Vec<u8> = jobs.iter().filter_map(|j| zone_of(j)).collect();
        let wheels: Vec<usize> = jobs.iter().filter_map(|j| wheel_of(j)).collect();
        let lumps = ["engine", "gearbox"].map(|l| jobs.iter().any(|j| j == l));
        if self.frame.damaged && (!zones.is_empty() || !wheels.is_empty() || lumps != [false; 2]) {
            self.frame.mend(&zones, &wheels, lumps);
        }
        let names: Vec<String> = jobs.iter().flat_map(|j| machinery(j)).collect();
        self.faults.mend(e, &self.frame, &names);
        if let (Some(p), Some(s)) = (&mut self.parts, &mut self.skin) {
            s.repair(&self.frame, Some((&zones, jobs)));
            p.repair(&mut e.effects, s, &mut self.faults, Some(jobs));
        }
        if self.frame.damaged {
            self.faults.crush(e, &mut self.frame);
            self.shape(e);
        } else {
            e.b = e.b0;
            e.box_lo[2] = e.box_z0[0];
            e.box_hi[2] = e.box_z0[1];
        }
        self.faults.sync(e, &self.frame);
        self.version += 1;
        self.still_hubs();
    }
    pub(super) fn save(&mut self, v: &Vehicle) -> Option<Wreck> {
        if self.clean(v) && !self.parts.as_ref().is_some_and(|p| p.any) {
            return None;
        }
        self.frame.measure();
        self.faults.view = self.parts.as_ref().is_some_and(|p| p.blind()) as u8 as f64;
        let body = self.parts.as_ref().zip(self.skin.as_ref());
        Some(Wreck {
            v: 1,
            frame: self.frame.damaged.then(|| self.frame.save()),
            faults: self.faults.save(v),
            zones: self.frame.zone_crush.iter().map(|z| mil(*z)).collect(),
            parts: body.map(|(p, s)| p.save(s)).unwrap_or_default(),
            skin: body.map(|(_, s)| s.save()).unwrap_or_default(),
        })
    }
    /// The car must be whole before.
    pub(super) fn load(&mut self, v: &mut Vehicle, t: &Wreck) {
        if t.frame.as_ref().is_some_and(|f| !self.frame.load(f)) {
            return;
        }
        self.n_dead = self.frame.n_dead;
        self.faults.load(v, &mut self.frame, &t.faults);
        if let (Some(p), Some(s)) = (&mut self.parts, &mut self.skin) {
            s.load(&self.frame, &t.skin);
            p.load(v, s, &mut self.faults, &t.parts);
        }
        if self.frame.damaged {
            self.shape(v);
        }
        self.version += 1;
        self.still_hubs();
    }
}

fn controls(e: &Vehicle) -> [f64; 4] {
    [e.throttle, e.brake, e.handbrake, e.steer_angle]
}

/// Whether the car has moved since the structure went to sleep.
fn crept(i: &([f64; 3], [f64; 4]), v: &Vehicle) -> bool {
    let (t, e) = (&v.cg, &v.quat);
    let n = e[0] * i.1[0] + e[1] * i.1[1] + e[2] * i.1[2] + e[3] * i.1[3];
    hypot(&[t[0] - i.0[0], t[1] - i.0[1], t[2] - i.0[2]]) + 4.0 * f64::max(0.0, 1.0 - n * n).sqrt() > 0.005
}

fn ob(stage: &Stage, id: usize, g: &Solid) -> Ob {
    let wall = matches!(g.kind, SolidKind::Prop(p) if matches!(stage.items[p].name, "guardrail" | "parapet_stone"));
    Ob { x: g.x, y: g.y, z: g.z, r: g.r, h: g.h, mass: g.mass, solid: id, wall, ..Ob::default() }
}

/// Multipliers and flags that faults apply to the vehicle.
#[derive(Clone)]
pub struct Effects {
    pub on: bool,
    pub torque: f64,
    pub misfire: f64,
    pub run: bool,
    pub friction: f64,
    pub gear: [bool; 7],
    pub stuck: bool,
    pub shift: f64,
    pub no_drive: bool,
    pub lock: f64,
    pub rate: f64,
    pub pull: f64,
    pub play: f64,
    pub rod: [bool; 4],
    pub brake: [f64; 4],
    pub rub: [f64; 4],
    pub ks: [f64; 4],
    pub cs: [f64; 4],
    pub drop: [f64; 4],
    pub shaft: [bool; 4],
    pub prop: bool,
    pub lost: [bool; 4],
    pub n_lost: u32,
    pub mu: [f64; 4],
    pub roll: [f64; 4],
    pub sink: [f64; 4],
    pub cd_a: f64,
    pub cl_f: f64,
    pub cl_r: f64,
    /// Angle of a front wheel whose track rod is broken.
    pub flop: [f64; 4],
    /// Brake fluid left.
    pub fluid: f64,
    /// The engine is seized or smashed.
    pub jam: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Effects {
            on: false,
            torque: 1.0,
            misfire: 0.0,
            run: true,
            friction: 1.0,
            gear: [true; 7],
            stuck: false,
            shift: 1.0,
            no_drive: false,
            lock: 1.0,
            rate: 1.0,
            pull: 0.0,
            play: 0.0,
            rod: [false; 4],
            brake: [1.0; 4],
            rub: [0.0; 4],
            ks: [1.0; 4],
            cs: [1.0; 4],
            drop: [0.0; 4],
            shaft: [false; 4],
            prop: false,
            lost: [false; 4],
            n_lost: 0,
            mu: [1.0; 4],
            roll: [1.0; 4],
            sink: [0.0; 4],
            cd_a: 1.0,
            cl_f: 1.0,
            cl_r: 1.0,
            flop: [0.0; 4],
            fluid: 1.0,
            jam: false,
        }
    }
}

/// Random numbers for faults, separate from the vehicle's own.
#[derive(Clone)]
pub struct FaultRng(pub i32);
impl FaultRng {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345) & 2147483647;
        self.0 as f64 / 2147483647.0
    }
}
