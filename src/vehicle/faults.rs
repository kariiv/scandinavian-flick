//! What a bent structure does to the machinery, and how it gets worse while driving.
use super::damage::Effects;
use super::frame::Frame;
use super::{EventKind, Vehicle};
use crate::data::{Bounds, Car, Structure};
use crate::jsmath::*;
use super::wreck::{mil, Machinery};

pub const RADIATOR: usize = 0;
pub const FAN: usize = 1;
pub const INTERCOOLER: usize = 2;
pub const ENGINE: usize = 3;
pub const GEARBOX: usize = 4;
pub const BATTERY: usize = 5;
pub const AIRBOX: usize = 6;
pub const EXHAUST: usize = 7;
pub const DRIVESHAFT: usize = 8;
pub const FUEL_CELL: usize = 9;
pub const DIFF_R: usize = 10;
pub const LAMP_HL: usize = 11;
pub const STEERING: usize = 15;
/// Six per wheel from here: arm, strut, rod, shaft, brake, tyre.
pub const CORNER: usize = 16;
pub const PARTS: usize = CORNER + 24;
pub const ARM: usize = 0;
pub const STRUT: usize = 1;
pub const ROD: usize = 2;
pub const SHAFT: usize = 3;
pub const BRAKE: usize = 4;
pub const TYRE: usize = 5;
/// Index of a wheel's own part.
pub const fn at(kind: usize, wheel: usize) -> usize {
    CORNER + wheel * 6 + kind
}
/// Parts with a place in the car, and the squeeze at which damage starts and is complete.
const PLACED: [(&str, f64, f64); 15] = [
    ("radiator", 0.36, 0.72),
    ("fan", 0.5, 0.8),
    ("intercooler", 0.12, 0.7),
    ("engine", 0.45, 0.95),
    ("gearbox", 0.32, 0.85),
    ("battery", 0.35, 0.75),
    ("airbox", 0.25, 0.7),
    ("exhaust", 0.25, 0.8),
    ("driveshaft", 0.35, 0.85),
    ("fuel_cell", 0.45, 0.95),
    ("diff_R", 0.4, 0.95),
    ("lamp_HL", 0.1, 0.34),
    ("lamp_HR", 0.1, 0.34),
    ("lamp_TL", 0.1, 0.34),
    ("lamp_TR", 0.1, 0.34),
];
/// The original's name of a part.
pub fn name(id: usize) -> String {
    match id {
        0..STEERING => PLACED[id].0.into(),
        STEERING => "steering".into(),
        _ => {
            let (w, k) = ((id - CORNER) / 6, (id - CORNER) % 6);
            format!(
                "{}_{}",
                ["arm", "strut", "rod", "shaft", "brake", "tyre"][k],
                ["FL", "FR", "RL", "RR"][w]
            )
        }
    }
}

const OFF_HUB: f64 = 0.1;
const OFF_BOTH: f64 = 0.65;
const OFF_TORN: f64 = 0.12;
const OFF_CRUSH: f64 = 0.2;
const FLAT_AT: f64 = 0.13;
const CHAFE: f64 = 7e-4;
const PUSH_FORCE: f64 = 750.0;
const PUSH_TIME: f64 = 14.0;
const PUSH_SPEED: f64 = 1.6;
pub const STALL_AT: f64 = 8.5;

fn over(s: f64, t: f64, e: f64) -> f64 {
    f64::max(0.0, (s - t) / (e - t))
}
fn part(s: f64, t: f64, e: f64) -> f64 {
    clamp01((s - t) / (e - t))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dead {
    Smashed,
    Seized,
    Fuel,
}
/// What a fault message is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Part(usize),
    Gear(usize),
    Engine(Dead),
    Gasket,
    Overheat,
    Knock,
    Fuel,
}

/// Totals for the state-of-the-car display, 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Totals {
    pub body: f64,
    pub engine: f64,
    pub gearbox: f64,
    pub suspension: f64,
    pub steering: f64,
    pub lights: f64,
}

#[derive(Clone)]
pub struct Faults {
    here: [bool; PARTS],
    boxes: [Option<Bounds>; 15],
    rack: Bounds,
    wx0: [f64; 4],
    wz0: [f64; 4],
    /// Damage of every part, 0 to 1.
    pub h: [f64; PARTS],
    raw: [f64; PARTS],
    base: [f64; PARTS],
    /// Worst level reported so far: 1 slight, 2 serious, 3 broken.
    pub level: [u8; PARTS],
    pub temp: f64,
    pub coolant: f64,
    pub oil: f64,
    pub gear_oil: f64,
    pub fuel: f64,
    pub gasket: f64,
    pub bearing: f64,
    pub dead: Option<Dead>,
    pub stall_t: f64,
    pub push_t: f64,
    tries: u32,
    pub no_start: bool,
    at: [f64; 2],
    pub shred: [f64; 4],
    hot: bool,
    circuit: f64,
    /// Set by the panels: how much hangs open, wing damage.
    pub open: f64,
    pub wing: f64,
    /// The bonnet stands in front of the windscreen.
    pub view: f64,
    gear_lost: i32,
    pub totals: Totals,
}
impl Faults {
    pub fn new(car: &Car, spec: &Structure, wx: [f64; 4], wz: [f64; 4]) -> Faults {
        let boxes: [Option<Bounds>; 15] = std::array::from_fn(|i| spec.parts.get(PLACED[i].0).map(|p| p.bounds));
        let n = car.wheelbase / 2.0;
        let rack = Bounds { min: [-0.42, 0.2, n - 0.3], max: [0.42, 0.44, n - 0.02] };
        Self::sound(std::array::from_fn(|i| i >= STEERING || boxes[i].is_some()), boxes, rack, wx, wz, [0.0; 2])
    }
    /// A car with nothing wrong.
    fn sound(
        here: [bool; PARTS], boxes: [Option<Bounds>; 15], rack: Bounds, wx0: [f64; 4], wz0: [f64; 4], at: [f64; 2],
    ) -> Faults {
        Faults {
            here,
            boxes,
            rack,
            wx0,
            wz0,
            at,
            h: [0.0; PARTS],
            raw: [0.0; PARTS],
            base: [0.0; PARTS],
            level: [0; PARTS],
            temp: 88.0,
            coolant: 1.0,
            oil: 1.0,
            gear_oil: 1.0,
            fuel: 1.0,
            gasket: 0.0,
            bearing: 0.0,
            dead: None,
            stall_t: 0.0,
            push_t: 0.0,
            tries: 0,
            no_start: false,
            shred: [0.0; 4],
            hot: false,
            circuit: 1.0,
            open: 0.0,
            wing: 0.0,
            view: 0.0,
            gear_lost: 0,
            totals: Totals::default(),
        }
    }

    pub fn repair(&mut self, v: &mut Vehicle) {
        *self = Self::sound(self.here, self.boxes, self.rack, self.wx0, self.wz0, self.at);
        v.effects = Effects::default();
        v.fault_rng.0 = 1364835083;
        v.wx = self.wx0;
        v.wz = self.wz0;
        v.toe = [0.0; 4];
        v.camb = [0.0; 4];
    }

    /// Puts single parts right.
    pub(super) fn mend(&mut self, v: &mut Vehicle, f: &Frame, names: &[String]) {
        for n in 0..PARTS {
            if !self.here[n] || !names.contains(&name(n)) {
                continue;
            }
            (self.h[n], self.level[n]) = (0.0, 0);
            if n <= STEERING {
                self.base[n] = if f.damaged { f64::INFINITY } else { 0.0 };
            }
            let k = &mut v.effects;
            match n {
                ENGINE => {
                    (self.oil, self.bearing, self.gasket) = (1.0, 0.0, 0.0);
                    (self.dead, self.stall_t) = (None, 0.0);
                    (k.run, k.jam) = (true, false);
                }
                RADIATOR => (self.coolant, self.temp) = (1.0, 88.0),
                FUEL_CELL => {
                    self.fuel = 1.0;
                    if self.dead == Some(Dead::Fuel) {
                        (self.dead, k.run) = (None, true);
                    }
                }
                GEARBOX => {
                    (self.gear_oil, self.gear_lost) = (1.0, 0);
                    k.gear.fill(true);
                    (k.stuck, k.no_drive) = (false, false);
                }
                _ => {}
            }
            if n < CORNER {
                continue;
            }
            let o = (n - CORNER) / 6;
            match (n - CORNER) % 6 {
                ARM => {
                    (v.wx[o], v.wz[o], v.camb[o], v.toe[o]) = (self.wx0[o], self.wz0[o], 0.0, 0.0);
                    (k.rub[o], k.drop[o]) = (0.0, 0.0);
                    if k.lost[o] {
                        k.lost[o] = false;
                        k.n_lost -= 1;
                        v.wheels[o].lost = false;
                    }
                }
                ROD => (k.rod[o], k.flop[o]) = (false, 0.0),
                SHAFT => k.shaft[o] = false,
                BRAKE => (k.brake[o], k.fluid) = (1.0, 1.0),
                TYRE => {
                    self.shred[o] = 0.0;
                    (k.mu[o], k.roll[o], k.sink[o]) = (1.0, 1.0, 0.0);
                    v.punct[o] = false;
                    v.wheels[o].punctured = false;
                }
                _ => {}
            }
        }
        if self.h.iter().all(|h| *h <= 0.0) && !f.damaged {
            self.repair(v);
        } else {
            self.apply(v, f);
        }
    }
    pub(super) fn save(&self, v: &Vehicle) -> Machinery {
        let (k, bit) = (&v.effects, |b: [bool; 4]| b.map(|b| b as u8 as f64));
        let ids = (0..PARTS).filter(|i| self.here[*i]);
        // Single precision would do here, but the original keeps the rubbing as it is.
        Machinery {
            h: ids.clone().filter(|i| self.h[*i] > 0.0).map(|i| (name(i), mil(self.h[i]))).collect(),
            base: ids
                .filter(|i| self.base[*i] > 0.0 && self.base[*i] < 99.0)
                .map(|i| (name(i), (self.base[i] * 1e3 + 5.0).ceil() / 1e3))
                .collect(),
            flat: bit(v.punct),
            lost: bit(k.lost),
            gear: k.gear.iter().map(|g| *g as u8).collect(),
            rub: k.rub,
            shred: self.shred,
            temp: mil(self.temp),
            coolant: mil(self.coolant),
            oil: mil(self.oil),
            goil: mil(self.gear_oil),
            fuel: mil(self.fuel),
            fluid: mil(k.fluid),
            gasket: mil(self.gasket),
            bearing: mil(self.bearing),
            dead: match self.dead {
                None => "",
                Some(Dead::Smashed) => "smashed",
                Some(Dead::Seized) => "seized",
                Some(Dead::Fuel) => "fuel",
            }
            .into(),
            open: self.open,
            wing: self.wing,
            view: self.view,
            gear_lost: self.gear_lost as f64,
        }
    }
    pub(super) fn load(&mut self, v: &mut Vehicle, f: &mut Frame, t: &Machinery) {
        self.repair(v);
        for i in 0..PARTS {
            let n = name(i);
            if !self.here[i] {
                continue;
            }
            if let Some(h) = t.h.get(&n).filter(|h| **h > 0.0) {
                self.h[i] = *h;
                self.level[i] = if *h >= 0.95 { 3 } else if *h >= 0.5 { 2 } else { 1 };
                v.effects.on = true;
            }
            if let Some(b) = t.base.get(&n) {
                self.base[i] = *b;
            }
        }
        (self.coolant, self.oil, self.gear_oil) = (t.coolant, t.oil, t.goil);
        (self.fuel, self.gasket, self.bearing) = (t.fuel, t.gasket, t.bearing);
        (self.open, self.wing, self.view) = (t.open, t.wing, t.view);
        self.gear_lost = t.gear_lost as i32;
        v.effects.fluid = t.fluid;
        self.dead = match t.dead.as_str() {
            "smashed" => Some(Dead::Smashed),
            "seized" => Some(Dead::Seized),
            "fuel" => Some(Dead::Fuel),
            _ => None,
        };
        if let Some(d) = self.dead {
            v.effects.run = false;
            v.effects.jam = d != Dead::Fuel;
        }
        // It has cooled down since.
        self.temp = f64::min(t.temp, 95.0);
        for i in 0..4 {
            if t.flat[i] > 0.0 {
                self.puncture(v, i, true);
            }
        }
        for (g, t) in v.effects.gear.iter_mut().zip(&t.gear) {
            *g = *t > 0;
        }
        v.effects.rub = t.rub;
        self.shred = t.shred;
        for i in 0..4 {
            if t.lost[i] > 0.0 {
                self.lose(v, f, i);
            }
        }
        self.crush(v, f);
        self.apply(v, f);
    }

    pub fn hurt(&mut self, v: &mut Vehicle, t: usize, e: f64, quiet: bool) {
        if !(e > self.h[t]) {
            return;
        }
        let h = clamp01(e);
        self.h[t] = h;
        v.effects.on = true;
        let n = if h >= 0.95 { 3 } else if h >= 0.5 { 2 } else { (h > 0.06) as u8 };
        if n > self.level[t] {
            self.level[t] = n;
            if !quiet {
                self.say(v, Fault::Part(t), n);
            }
        }
    }
    fn say(&self, v: &mut Vehicle, id: Fault, level: u8) {
        v.emit(EventKind::Fault { id, level }, level as f64 / 3.0, v.pos, [0.0, 1.0, 0.0]);
    }

    /// Reads the damage off the bent structure.
    pub fn crush(&mut self, v: &mut Vehicle, t: &mut Frame) {
        if !t.damaged {
            return;
        }
        t.measure();
        for o in 0..15 {
            if let Some(b) = &self.boxes[o] {
                self.raw[o] = over(t.squeeze(b), PLACED[o].1, PLACED[o].2);
            }
        }
        self.raw[STEERING] = over(t.squeeze(&self.rack), 0.22, 0.8);
        for o in &t.solids {
            let a = o.node * 3;
            let h = hypot(&t.u[a..a + 3]);
            let c = if o.gearbox { GEARBOX } else { ENGINE };
            let k = if o.out || o.loose {
                self.base[c] + 1.0
            } else if o.gearbox {
                over(h, 0.07, 0.36)
            } else {
                over(h, 0.08, 0.42)
            };
            self.raw[c] = f64::max(self.raw[c], k);
            if !o.gearbox {
                if self.here[RADIATOR] {
                    self.raw[RADIATOR] = f64::max(self.raw[RADIATOR], over(h, 0.12, 0.3));
                }
                if self.here[DRIVESHAFT] {
                    self.raw[DRIVESHAFT] = f64::max(self.raw[DRIVESHAFT], over(h, 0.14, 0.34));
                }
            }
        }
        for o in 0..=STEERING {
            if self.here[o] {
                let (e, i) = (self.raw[o], self.base[o]);
                if e < i {
                    self.base[o] = e;
                } else if e > i {
                    self.hurt(v, o, e - i, false);
                }
            }
        }
        for o in 0..4 {
            let a = &t.wheel[o];
            let h = if o & 1 == 1 { -1.0 } else { 1.0 };
            let c = hypot(&a.d);
            let [dx, dy, dz] = a.d;
            let off = t.gone[a.first]
                || (c > OFF_HUB && c + a.crush > OFF_BOTH && a.torn > OFF_TORN)
                || (a.crush > OFF_CRUSH && (a.torn > 0.72 || (a.arm > 0.7 && a.strut > 0.6)));
            if v.effects.lost[o] {
                continue;
            }
            self.hurt(v, at(ARM, o), f64::max(a.arm, part(c, 0.05, 0.45)), false);
            let bend = a.camber.abs() + dy.abs() * 1.5;
            self.hurt(v, at(STRUT, o), f64::max(a.strut, part(bend, 0.06, 0.5)), false);
            self.hurt(v, at(ROD, o), f64::max(a.rod, part(a.toe.abs(), 0.06, 0.6)), false);
            self.hurt(v, at(SHAFT, o), part(c, 0.14, 0.34), false);
            self.hurt(v, at(BRAKE, o), part(c, 0.15, 0.36), false);
            if off {
                self.lose(v, t, o);
                continue;
            }
            if (c - 0.03) * v.puncture_rate > FLAT_AT {
                self.puncture(v, o, false);
            }
            if c > 0.004 {
                v.wx[o] = self.wx0[o] + dx;
                v.wz[o] = self.wz0[o] + dz;
                v.toe[o] = clamp(a.toe, -0.6, 0.6);
                v.camb[o] = clamp(-h * a.camber, -0.6, 0.6);
                v.effects.drop[o] = clamp(dy, -0.09, 0.12);
                v.effects.on = true;
                let u = if o < 2 { -dz } else { dz };
                v.effects.rub[o] = part(f64::max(u, dz * if o < 2 { 0.7 } else { -0.7 }), 0.07, 0.26)
                    .max(part(-h * dx, 0.1, 0.24))
                    .max(part(dy, 0.09, 0.2));
            }
        }
        self.apply(v, t);
    }

    pub fn lose(&mut self, v: &mut Vehicle, f: &Frame, t: usize) {
        let e = &mut v.effects;
        if e.lost[t] {
            return;
        }
        e.lost[t] = true;
        e.n_lost += 1;
        e.shaft[t] = true;
        e.brake[t] = 0.0;
        for r in 0..6 {
            self.hurt(v, at(r, t), 1.0, true);
        }
        v.lost_wheel(t);
        self.apply(v, f);
    }

    pub fn puncture(&mut self, v: &mut Vehicle, t: usize, quiet: bool) {
        if v.punct[t] || v.effects.lost[t] {
            return;
        }
        v.punct[t] = true;
        v.wheels[t].punctured = true;
        self.hurt(v, at(TYRE, t), 0.6, true);
        if !quiet {
            v.emit(EventKind::Puncture { wheel: t }, 1.0, v.wheels[t].pos, [0.0, 1.0, 0.0]);
        }
    }

    /// Turns part damage into effects on the car.
    pub fn apply(&mut self, v: &mut Vehicle, f: &Frame) {
        if !v.effects.on {
            return;
        }
        let e = self.h;
        let n = part(self.temp, 112.0, 165.0);
        let r = self.bearing;
        v.effects.torque = (1.0 - 0.45 * e[ENGINE])
            * (1.0 - 0.55 * n)
            * (1.0 - 0.35 * self.gasket)
            * (1.0 - 0.3 * r)
            * (1.0 - 0.3 * e[AIRBOX])
            * (1.0 - 0.42 * e[INTERCOOLER])
            * (1.0 - 0.1 * e[EXHAUST])
            * if self.fuel < 0.06 { self.fuel / 0.06 } else { 1.0 };
        v.effects.misfire = clamp01(
            part(e[ENGINE], 0.35, 1.0) * 0.5
                + self.gasket * 0.35
                + part(e[BATTERY], 0.5, 1.0) * 0.3
                + if self.fuel < 0.1 { 0.3 } else { 0.0 },
        );
        v.effects.friction = 1.0 + 3.0 * r;
        if self.dead.is_none() {
            if e[ENGINE] >= 0.92 {
                self.die(v, Dead::Smashed);
            } else if self.bearing >= 1.0 {
                self.die(v, Dead::Seized);
            } else if self.fuel <= 0.0 {
                self.die(v, Dead::Fuel);
            }
        }
        let o = e[GEARBOX];
        let a = v.effects.gear.len() as i32 - 1;
        let l = (part(o, 0.22, 0.86) * 3.99).floor() as i32;
        while self.gear_lost < l {
            let g = 1 + (v.fault_rng.next() * a as f64).floor() as i32 % a;
            if v.effects.gear[g as usize] {
                v.effects.gear[g as usize] = false;
                self.gear_lost += 1;
                let kind = EventKind::Fault { id: Fault::Gear(g as usize), level: 2 };
                v.emit(kind, 0.6, v.pos, [0.0, 1.0, 0.0]);
            }
        }
        let t = &mut v.effects;
        t.shift = 1.0 + 3.5 * o;
        t.stuck = o > 0.8;
        t.no_drive = o >= 0.97;
        t.prop = e[DRIVESHAFT] > 0.8 || e[DIFF_R] > 0.9;
        let h = e[STEERING];
        t.lock = 1.0 - 0.55 * h;
        t.rate = 1.0 - 0.6 * h;
        t.play = if h > 0.15 { 0.05 * h } else { 0.0 };
        t.pull = if h > 0.1 { (if v.toe[0] + v.toe[1] >= 0.0 { -1.0 } else { 1.0 }) * 0.06 * h } else { 0.0 };
        let mut c = 1.0;
        for f in 0..4 {
            if e[at(BRAKE, f)] > 0.7 {
                t.brake[f] = 0.0;
                c = 0.75;
            }
            t.rod[f] = f < 2 && e[at(ROD, f)] > 0.85;
            if e[at(SHAFT, f)] > 0.85 || t.lost[f] {
                t.shaft[f] = true;
            }
            let p = e[at(STRUT, f)];
            t.ks[f] = 1.0 - 0.7 * part(p, 0.45, 1.0);
            t.cs[f] = 1.0 - 0.85 * part(p, 0.12, 0.8);
        }
        self.circuit = c;
        self.sync(v, f);
    }

    fn die(&mut self, v: &mut Vehicle, t: Dead) {
        self.dead = Some(t);
        v.effects.run = false;
        v.effects.jam = t != Dead::Fuel;
        v.emit(EventKind::Fault { id: Fault::Engine(t), level: 3 }, 1.0, v.pos, [0.0, 1.0, 0.0]);
    }

    pub fn sync(&mut self, v: &mut Vehicle, n: &Frame) {
        let (t, e, o) = (&v.effects, &self.h, &n.zone_crush);
        let r = &mut self.totals;
        r.body = clamp01(
            (o[0] + o[1]) / 1.1 + (o[2] + o[3]) / 0.5 + o[4] / 0.2 + self.open * 0.1 + self.wing * 0.1,
        );
        r.engine = if self.dead.is_some() { 1.0 } else { clamp(1.0 - t.torque + t.misfire * 0.3, 0.0, 0.98) };
        r.gearbox = e[GEARBOX];
        r.suspension = (0..4).fold(0.0, |a: f64, c| a.max(e[at(ARM, c)]).max(e[at(STRUT, c)]).max(e[at(ROD, c)]));
        r.steering = f64::max(e[STEERING], (t.rod[0] || t.rod[1]) as u8 as f64);
        let (mut l, mut h) = (0.0, 0);
        for c in LAMP_HL..STEERING {
            if self.here[c] {
                h += 1;
                l += e[c];
            }
        }
        r.lights = if h > 0 { l / h as f64 } else { part(o[0], 0.1, 0.5) };
        for c in 0..4 {
            v.wheels[c].bent = v.toe[c].abs();
        }
    }

    /// Leaks, heat and wear.
    pub fn update(&mut self, n: &mut Vehicle, f: &Frame, t: f64) {
        if !n.effects.on {
            return;
        }
        let r = n.speed;
        let o = f64::max(0.0, n.te);
        let a = o * n.we;
        let l = self.h[RADIATOR];
        if l > 0.05 && self.coolant > 0.0 {
            self.coolant = f64::max(
                0.0,
                self.coolant - t * (0.0012 + 0.075 * l * l * l) * part(self.temp, 55.0, 90.0) - t * 0.004 * l,
            );
        }
        let h = (0.22 + 0.78 * part(r, 2.0, 26.0)) * (1.0 - 0.55 * part(f.zone_crush[0], 0.2, 0.9))
            + if self.h[FAN] > 0.6 { 0.0 } else { 0.22 * (1.0 - part(r, 4.0, 14.0)) };
        let c = part(self.temp, 82.0, 92.0);
        let cool = self.coolant * (1.0 - 0.55 * l) * h * c;
        let run = n.effects.run;
        let u = run as u8 as f64;
        self.temp += t * (u * (6500.0 + 0.44 * a) - (150.0 + 1750.0 * cool) * (self.temp - 20.0))
            / (92e3 + 3e4 * self.coolant);
        if self.temp > 128.0 && run {
            let d = self.gasket;
            self.gasket = clamp01(self.gasket + t * (self.temp - 128.0) / 900.0);
            if d < 0.15 && self.gasket >= 0.15 {
                self.say(n, Fault::Gasket, 2);
            }
        }
        if self.temp > 118.0 && !self.hot {
            self.hot = true;
            self.say(n, Fault::Overheat, 2);
        } else if self.temp < 104.0 {
            self.hot = false;
        }
        let p = self.h[ENGINE];
        if p > 0.25 && self.oil > 0.0 {
            self.oil = f64::max(0.0, self.oil - t * 0.012 * (p - 0.2) * (0.3 + n.we / 600.0));
        }
        let g = part(0.35 - self.oil, 0.0, 0.3);
        if run && (g > 0.0 || self.temp > 140.0 || p > 0.55) {
            let d = self.bearing;
            self.bearing = clamp01(
                self.bearing
                    + t * (n.we / 600.0)
                        * (0.3 + o / 300.0)
                        * (g * 0.022
                            + f64::max(0.0, self.temp - 140.0) * 6e-4
                            + f64::max(0.0, p - 0.55) * 0.012),
            );
            if d < 0.3 && self.bearing >= 0.3 {
                self.say(n, Fault::Knock, 2);
            }
        }
        if self.h[FUEL_CELL] > 0.3 && self.fuel > 0.0 {
            let d = self.fuel;
            self.fuel = f64::max(0.0, self.fuel - t * 0.012 * (self.h[FUEL_CELL] - 0.25));
            if d > 0.1 && self.fuel <= 0.1 {
                self.say(n, Fault::Fuel, 2);
            }
        }
        let m = self.h[GEARBOX];
        if m > 0.3 && m < 0.95 {
            self.gear_oil = f64::max(0.0, self.gear_oil - t * 0.009 * m);
            if self.gear_oil < 0.5 {
                let worn = t * (0.5 - self.gear_oil) * 0.012 * (0.3 + (n.lam_c / 0.002).abs() / 400.0);
                self.hurt(n, GEARBOX, m + worn, false);
            }
        }
        if self.circuit < 1.0 && n.effects.fluid > 0.45 {
            n.effects.fluid = f64::max(0.45, n.effects.fluid - t * 0.02 * (0.2 + 3.0 * n.brake));
        }
        for d in 0..4 {
            if n.effects.lost[d] {
                continue;
            }
            let ty = at(TYRE, d);
            if !n.punct[d] {
                n.effects.sink[d] = 0.0;
            }
            let rub = n.effects.rub[d];
            let om = n.om[d].abs();
            if rub > 0.02 && !n.punct[d] && om > 4.0 {
                self.h[ty] = clamp01(self.h[ty] + t * rub * rub * om * CHAFE);
                if self.h[ty] > 0.55 {
                    self.puncture(n, d, false);
                }
            }
            if n.punct[d] {
                self.shred[d] = clamp01(self.shred[d] + t * om * (1.0 + n.wheels[d].slide * 0.1) * 42e-5);
                let y = part(self.shred[d], 0.4, 1.0);
                n.effects.mu[d] = 1.0 - 0.28 * y;
                n.effects.roll[d] = 1.0 + 2.0 * y;
                n.effects.sink[d] = 0.045 * y;
                self.h[ty] = f64::max(self.h[ty], 0.6 + 0.4 * self.shred[d]);
                if y >= 1.0 && self.level[ty] < 3 {
                    self.level[ty] = 3;
                    self.say(n, Fault::Part(ty), 3);
                }
            }
            let b = self.h[at(STRUT, d)];
            if b > 0.15 && b < 0.6 {
                self.h[at(STRUT, d)] = f64::min(0.6, b + t * 0.003 * (1.0 + n.cd[d].abs() * 2.0));
            }
            if n.effects.rod[d] {
                let y = atan2(n.vl + n.wy * n.wz[d], f64::max(1.5, n.vf.abs()));
                let w = clamp(y + 0.16 * sin(n.spin[d] * 0.5) * part(r, 2.0, 8.0), -0.62, 0.62);
                n.effects.flop[d] += (w - n.effects.flop[d]) * f64::min(1.0, t * 9.0);
            }
        }
        if self.stall_t > 0.0 {
            self.stall_t -= t;
            if self.stall_t <= 0.0 {
                if self.dead.is_some() {
                    self.stall_t = 0.0;
                } else if self.h[BATTERY] < 0.85 || n.vf.abs() > PUSH_SPEED {
                    self.caught(n);
                } else {
                    self.stall_t = 2.5;
                    n.emit(EventKind::Start { fail: true }, 0.3, n.pos, [0.0, 1.0, 0.0]);
                    self.tries += 1;
                    if self.tries == 2 && n.effects.n_lost == 0 {
                        self.push_t = PUSH_TIME;
                        self.no_start = false;
                        n.emit(EventKind::Push, 1.0, n.pos, [0.0, 1.0, 0.0]);
                    }
                }
            }
        }
        if self.push_t > 0.0 {
            self.push(n, t);
        } else if self.no_start
            && self.stall_t > 0.0
            && hypot2(n.pos[0] - self.at[0], n.pos[2] - self.at[1]) > 3.0
        {
            self.no_start = false;
            self.tries = 0;
        }
        if n.tick & 15 == 0 {
            self.apply(n, f);
        }
    }

    fn caught(&mut self, e: &mut Vehicle) {
        e.effects.run = true;
        e.we = f64::max(e.we, 95.0);
        self.stall_t = 0.0;
        self.push_t = 0.0;
        self.tries = 0;
        self.no_start = false;
        e.emit(EventKind::Start { fail: false }, 1.0, e.pos, [0.0, 1.0, 0.0]);
    }

    /// The crew pushes a car whose battery is flat.
    fn push(&mut self, e: &mut Vehicle, t: f64) {
        if self.stall_t <= 0.0 || self.dead.is_some() {
            self.push_t = 0.0;
            return;
        }
        if e.brake > 0.3 {
            return;
        }
        self.push_t -= t;
        if e.vf.abs() > PUSH_SPEED {
            self.caught(e);
            return;
        }
        if self.push_t <= 0.0 {
            self.push_t = 0.0;
            self.no_start = true;
            self.at = [e.pos[0], e.pos[2]];
            return;
        }
        let i = e.quat;
        if 1.0 - 2.0 * (i[0] * i[0] + i[2] * i[2]) < 0.7 {
            return;
        }
        let r = 2.0 * (i[1] * i[2] - i[3] * i[0]);
        let back = if e.vf.abs() > 0.4 { e.vf < 0.0 } else { e.engine.gear < 0 || r > 0.03 };
        let a = if back { -1.0 } else { 1.0 } * PUSH_FORCE / e.m * t;
        e.vel[0] += 2.0 * (i[0] * i[2] + i[3] * i[1]) * a;
        e.vel[1] += r * a;
        e.vel[2] += (1.0 - 2.0 * (i[0] * i[0] + i[1] * i[1])) * a;
    }

    /// A blow that stalls the engine.
    pub fn knock(&mut self, v: &mut Vehicle, t: f64) {
        if self.dead.is_some() || self.stall_t > 0.0 || t < STALL_AT {
            return;
        }
        v.effects.on = true;
        v.effects.run = false;
        self.stall_t = 1.4 + v.fault_rng.next() * 1.2;
    }
}
