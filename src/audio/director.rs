//! Decides which recordings and synths make up the sound of an impact.
use super::crash::Event as Out;
use super::dsp::one;
use super::engine;
use crate::stage::{SolidKind, Stage};
use crate::vehicle::faults::{self, Dead, Fault};
use crate::vehicle::{Event, EventKind, Vehicle};
use std::collections::HashMap;

/// Materials by words in the name of what was hit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Matter {
    Wood, Rock, Rail, House, Post, Plastic, Soft, Snow, Ground,
}
use Matter::*;
struct Feel {
    /// Length of the thump, seconds.
    w: f64,
    metal: f64,
    lp: f64,
    br: f64,
    /// What it is like to scrape along it.
    gr: usize,
}
impl Matter {
    fn of(name: &str) -> Matter {
        const WORDS: [(&[&str], Matter); 7] = [
            (&["bale", "snow_pile", "hay"], Soft),
            (&["tree", "trunk", "spruce", "pine", "birch", "stump", "log", "wood", "fence", "stake", "sapling", "boat", "milk", "tower", "ark_se"], Wood),
            (&["snow_pole", "cone", "marker", "barrier", "flag", "tape", "arch", "mail"], Plastic),
            (&["guard", "rail", "lattice", "van", "pickup", "tractor", "gantry", "gazebo", "tripod", "vehicle"], Rail),
            (&["sign", "dist", "ctrl", "chevron", "arrow", "post", "board", "pole"], Post),
            (&["house", "barn", "shed", "chalet", "well", "bus_stop"], House),
            (&["snow", "bank"], Snow),
        ];
        let n = name.to_lowercase();
        WORDS
            .iter()
            .find(|(w, m)| w.iter().any(|w| n.contains(w)) || *m == Plastic && n.starts_with("ad_"))
            .map_or(Rock, |w| w.1)
    }
    fn feel(self) -> Feel {
        let (w, metal, lp, br, gr) = match self {
            Wood => (0.014, 0.78, 3400.0, 0.7, 10),
            Rock => (0.006, 1.0, 0.0, 1.15, 9),
            Rail => (0.012, 1.0, 0.0, 1.0, 8),
            House => (0.01, 0.9, 0.0, 1.0, 9),
            Post => (0.01, 0.7, 0.0, 1.0, 8),
            Plastic => (0.014, 0.3, 0.0, 0.8, 10),
            Soft => (0.022, 0.3, 1400.0, 0.3, 2),
            Snow => (0.025, 0.34, 1100.0, 0.22, 5),
            Ground => (0.015, 0.5, 2600.0, 0.75, 0),
        };
        Feel { w, metal, lp, br, gr }
    }
}

fn ramp(s: f64, a: f64, b: f64) -> f64 {
    ((s - a) / (b - a)).clamp(0.0, 1.0)
}

/// How a recording is played.
#[derive(Clone, Copy)]
struct How {
    rate: f64,
    delay: f64,
    lp: f64,
    inside: f64,
}
const PLAIN: How = How { rate: 1.0, delay: 0.0, lp: 0.0, inside: 0.7 };

#[derive(Clone, Default)]
struct Slot {
    key: &'static str,
    until: f64,
    lev: f64,
    v: f64,
    pan: f64,
    gr: usize,
    mat: usize,
    tune: f64,
    hot: bool,
}
/// Where a sound comes from, as heard by the listener.
#[derive(Clone, Copy)]
struct Spot {
    g: f64,
    d: f64,
    pan: f64,
    i: f64,
}
/// Car and listener.
#[derive(Clone, Copy, Default)]
pub struct Ears {
    pub car: [f64; 3],
    pub cam: [f64; 3],
    pub right: [f64; 3],
}

/// Sheet metal, plastic, castings and rubber, as the scraping synth numbers them.
fn sheet(name: &str) -> usize {
    match name {
        "steel" => 0,
        "alu" => 1,
        "plastic" | "carbon" | "glass" => 2,
        "cast" => 3,
        _ => 4,
    }
}
/// How hard each surface sounds.
const FIRM: [f64; 8] = [0.8, 0.7, 0.5, 0.65, 0.95, 0.35, 1.0, 0.5];

/// Damage to one wheel, as heard: rubbing, shredded, clicking shaft, knocking strut; or gone.
#[derive(Clone, Copy, Default)]
pub struct Limp {
    pub rub: f64,
    pub shred: f64,
    pub click: f64,
    pub knock: f64,
    pub lost: bool,
}
/// Gets used to a sound that goes on: loudness and how long it has lasted.
#[derive(Clone, Copy, Default)]
struct Habit {
    x: f64,
    t: f64,
}

pub struct Director {
    pub wheels: [Limp; 4],
    habits: HashMap<&'static str, Habit>,
    lamp_t: f64,
    bolt_t: f64,
    wheel_t: [f64; 4],
    clanks: u32,
    dazed: f64,
    /// Wind through broken windows.
    hole: f64,
    stall_t: f64,
    cranking: bool,
    rest: f64,
    fan: bool,
    sent: [f64; 7],
    seed: i32,
    names: Vec<String>,
    pub out: Vec<Out>,
    now: f64,
    ears: Ears,
    car_d: f64,
    rate: f64,
    sp: Spot,
    slots: [Slot; 6],
    hit_t: f64,
    prop_t: f64,
    land_t: f64,
    hit_x: f64,
    /// Ringing ears after a big one.
    pub stun: f64,
    stun_t: f64,
}

impl Director {
    pub fn new(names: Vec<String>) -> Director {
        let mut d = Director {
            wheels: Default::default(),
            habits: HashMap::new(),
            lamp_t: 0.0,
            bolt_t: 0.0,
            wheel_t: [0.0; 4],
            clanks: 0,
            dazed: 0.0,
            hole: 0.0,
            stall_t: 0.0,
            cranking: false,
            rest: 0.0,
            fan: false,
            sent: [0.0; 7],
            seed: 4711,
            names,
            out: vec![],
            now: 0.0,
            ears: Ears::default(),
            car_d: 6.0,
            rate: 1.0,
            sp: Spot { g: 1.0, d: 0.0, pan: 0.0, i: 1.0 },
            slots: Default::default(),
            hit_t: 0.0,
            prop_t: 0.0,
            land_t: 0.0,
            hit_x: 0.0,
            stun: 0.0,
            stun_t: 0.0,
        };
        d.clear();
        d
    }
    pub fn clear(&mut self) {
        (self.hit_t, self.prop_t, self.land_t) = (-9.0, -9.0, -9.0);
        (self.hit_x, self.stun, self.stun_t) = (0.0, 0.0, 0.0);
        (self.lamp_t, self.bolt_t, self.wheel_t) = (-9.0, -9.0, [-9.0; 4]);
        (self.dazed, self.hole, self.stall_t, self.rest) = (0.0, 0.0, 0.0, 0.0);
        (self.cranking, self.fan, self.clanks) = (false, false, 0);
        self.habits.clear();
        self.slots = std::array::from_fn(|_| Slot { until: -1.0, tune: 1.0, ..Slot::default() });
        self.out.clear();
    }
    fn rnd(&mut self) -> f64 {
        one(&mut self.seed)
    }
    fn put(&mut self, e: Out) {
        if self.out.len() < 160 {
            self.out.push(e);
        }
    }

    fn play(&mut self, name: &str, e: f64, h: How) {
        let Some(class) = self.names.iter().position(|n| n == name) else { return };
        let c = self.sp;
        if e * c.g.max(c.i * h.inside.abs()) < 0.004 {
            return;
        }
        let f = c.g.max(0.05);
        let rate = h.rate * (1.0 + (self.rnd() - 0.5) * 2.0 * 0.08);
        let pan = (c.pan + (self.rnd() - 0.5) * 0.25).clamp(-1.0, 1.0);
        self.put(Out::Play {
            class,
            gain: (e * f) as f32,
            rate: rate as f32,
            pan: pan as f32,
            delay: (h.delay + c.d) as f32,
            lowpass: h.lp as f32,
            inside: (h.inside * c.i / f) as f32,
        });
    }
    fn crunch(&mut self, energy: f64, bright: f64, body: f64) {
        let pan = self.sp.pan as f32;
        self.put(Out::Crunch { energy: energy as f32, pan, bright: bright as f32, body: body as f32 });
    }
    fn push(&mut self, gain: f64, width: f64, delay: f64) {
        self.put(Out::Push { gain: gain as f32, width: width as f32, delay: delay as f32 });
    }
    fn slide(&mut self, key: &'static str, mat: usize, gr: usize, lev: f64, v: f64, pan: f64, tune: f64) {
        let now = self.now;
        let k = match self.slots.iter().position(|f| f.key == key && now < f.until + 0.3) {
            Some(k) => k,
            None => {
                let level = |f: &Slot| if now > f.until { -1.0 } else { f.lev };
                let k = (0..6).min_by(|a, b| level(&self.slots[*a]).total_cmp(&level(&self.slots[*b]))).unwrap();
                if level(&self.slots[k]) > lev {
                    return;
                }
                let s = &mut self.slots[k];
                (s.key, s.lev, s.hot) = (key, 0.0, false);
                k
            }
        };
        let s = &mut self.slots[k];
        if !s.hot || lev > s.lev {
            (s.lev, s.v, s.pan, s.gr, s.mat, s.tune) = (lev, v, pan, gr, mat, tune);
        }
        s.hot = true;
        s.until = now + 0.14 / self.rate;
    }

    /// Works out direction and distance of something that happened at `o`.
    fn place(&mut self, o: [f64; 3]) {
        let (car, cam, f) = (self.ears.car, self.ears.cam, self.ears.right);
        let dot = |a: [f64; 3]| a[0] * f[0] + a[1] * f[1] + a[2] * f[2];
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let len = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let r = f64::min(1.0, 7.0 / self.car_d);
        let a = sub(o, car);
        let c = len(a);
        let mut e = Spot { g: 1.0, d: 0.0, i: 1.0, pan: (dot(a) / 1.1).clamp(-1.0, 1.0) * 0.55 * r };
        if c > 3.2 && c < 400.0 {
            let u = ((c - 3.2) / 3.0).clamp(0.0, 1.0);
            let p = self.car_d.max(0.5);
            let l = sub(o, cam);
            let g = len(l);
            e.g = 1.0 + (f64::min(1.6, (p.max(7.0) / g.max(5.0)).powf(0.92)) - 1.0) * u;
            e.d = ((g - p) / 343.0).clamp(0.0, 0.6);
            e.i = 1.0 / (1.0 + (c - 3.2) / 7.0);
            e.pan = (dot(l) / g.max(4.0)).clamp(-1.0, 1.0) * 0.8;
        }
        self.sp = e;
    }

    pub fn event(&mut self, stage: &Stage, ev: &Event) {
        let e = ev.strength.clamp(0.0, 1.0);
        let solid = |s: &Option<usize>| {
            s.map(|i| {
                let s = &stage.solids[i];
                let m = match s.kind {
                    SolidKind::Prop(p) => Matter::of(stage.items[p].name),
                    SolidKind::Rock => Rock,
                    SolidKind::Tree(_) => Wood,
                };
                (m, s.heft())
            })
        };
        match &ev.kind {
            EventKind::Hit { solid: s, dv, speed, surf, .. } => {
                self.place(ev.pos);
                self.hit(solid(s), *dv, speed.abs(), *surf);
            }
            EventKind::Scrape { solid: s, speed, surf, steel } => {
                self.place(ev.pos);
                let pan = self.sp.pan;
                let gr = solid(s).map_or(surf.unwrap_or(0) as usize, |s| s.0.feel().gr);
                if *steel {
                    self.slide("s", 0, gr, 0.8, *speed, pan, 1.03);
                } else {
                    self.slide("p", 2, gr, 0.5, *speed, pan, 1.03);
                }
            }
            EventKind::Crunch { solid: s, dv, speed, slide, surf } => {
                self.place(ev.pos);
                self.fold(solid(s).map(|s| s.0), *dv, speed.max(0.0), *slide, surf.unwrap_or(0));
            }
            EventKind::Drag { name, v, sheet: m, surf, hanging, mass, size } => {
                self.place(ev.pos);
                let wheel = ["wheel", "rim", "hub"].iter().any(|w| name.contains(w));
                if let Some(i) = ["FL", "FR", "RL", "RR"].iter().position(|w| wheel && name.ends_with(w)) {
                    self.wheel_t[i] = self.now;
                }
                let mass = if *hanging { mass * 0.5 } else { *mass };
                let lev = if wheel { 0.7 } else { (0.16 + 0.13 * (1.0 + mass.max(0.0) / 2.0).log2()).clamp(0.16, 0.62) };
                let (pan, tune) = (self.sp.pan, (1.45 - 0.42 * size).clamp(0.68, 1.5));
                self.slide(name, if wheel { 3 } else { sheet(m) }, *surf as usize, lev * self.sp.g, *v, pan, tune);
            }
            EventKind::Part { name, hanging, mass, size, sheet } => {
                self.place(ev.pos);
                self.part(name, *hanging, *mass, *size, sheet);
            }
            EventKind::Glass { name, shattered, area } => {
                self.place(ev.pos);
                self.glass(name, *shattered, *area);
            }
            EventKind::Clank { name, v, mass, size, sheet, surf, solid: s } => {
                self.place(ev.pos);
                self.clank(name, *v, *mass, *size, sheet, *surf, solid(s).map(|s| s.0));
            }
            EventKind::Rattle { v, mass, sheet, .. } => {
                self.place(ev.pos);
                self.rattle(*v, *mass, sheet);
            }
            EventKind::Fault { id, level } => {
                self.place(ev.pos);
                self.fault(*id, *level as f64);
            }
            EventKind::Start { fail: true } => (self.rest, self.cranking) = (0.8, false),
            EventKind::Roll => {
                self.place(ev.pos);
                self.play("groan", 0.55, How { delay: 0.05, inside: 1.2, ..PLAIN });
                self.play("loose", 0.16, How { inside: 5.0, delay: 0.1, ..PLAIN });
                self.crunch(7.0, 0.8, 0.8);
            }
            EventKind::Land { .. } if e > 0.3 => {
                self.sp = Spot { g: 1.0, d: 0.0, pan: 0.0, i: 1.0 };
                self.push(0.5 * e, 0.022, 0.0);
                if e > 0.55 && self.now > self.land_t + 0.3 {
                    self.land_t = self.now;
                    self.play("loose", 0.06 * e, How { inside: 6.0, ..PLAIN });
                    if e > 0.7 {
                        self.play("bangl", 0.5 * e, How { lp: 1500.0, ..PLAIN });
                    }
                }
            }
            _ => {}
        }
    }

    fn hit(&mut self, solid: Option<(Matter, f64)>, a: f64, speed: f64, surf: Option<u8>) {
        let surf = surf.unwrap_or(0);
        let n = solid.map_or(if surf == 5 { Snow } else { Ground }, |s| s.0);
        if let Some((_, mass)) = solid.filter(|s| s.1 > 0.0) {
            return self.prop(n, mass, speed);
        }
        let r = n.feel();
        let again = self.now - self.hit_t < 0.1;
        if again && a < self.hit_x * 1.35 {
            return;
        }
        let h = (a / 22.0).clamp(0.004, 2.2).powf(0.8);
        let c = if again { 0.75 } else { 1.0 };
        (self.hit_t, self.hit_x) = (self.now, a);
        let f = 1.0 - ramp(a, 3.0, 8.0);
        let u = ramp(a, 9.0, 20.0);
        let p = f64::max(0.0, 1.0 - f - u);
        let g = r.metal;
        let lp = r.lp * (1.0 + a / 14.0);
        let d = h.powf(0.78) * c * (1.0 + 0.5 * f);
        let v = matches!(n, Snow | Soft);
        let b = 1.06 - 0.12 * h.min(1.3);
        let q = PLAIN;
        self.push(
            if v { 1.25 } else if n == Ground { 0.8 } else { 0.95 } * h.powf(0.85) * c * (1.0 + 0.5 * f),
            r.w * (1.25 - 0.3 * h.min(1.0)),
            0.0,
        );
        if a > 9.0 {
            let t = 0.035 + 0.03 * self.rnd();
            self.push(0.5 * h * c, r.w * 1.9, t);
        }
        if f > 0.05 {
            self.play("bangl", 0.85 * d * f * g, How { rate: b, lp, inside: 1.1, ..q });
        }
        if p > 0.05 {
            self.play("bangm", 0.95 * d * p * g, How { rate: b, lp, ..q });
        }
        if u > 0.05 {
            self.play("bangh", 0.9 * d.min(1.15) * u * g, How { rate: b + 0.03, lp, inside: 0.85, ..q });
        }
        let z = h.min(1.2);
        match n {
            Wood => {
                self.play("wood", 1.05 * d, How { rate: 1.14 - 0.24 * z, ..q });
                if a > 7.0 {
                    let delay = 0.03 + 0.05 * self.rnd();
                    self.play("wood", 0.6 * d, How { rate: 0.74, delay, ..q });
                }
                if a > 12.0 {
                    let delay = 0.12 + 0.25 * self.rnd();
                    self.play("wood", 0.5 * d, How { rate: 1.3, delay, ..q });
                }
                if a > 2.0 {
                    let delay = 0.06 + 0.1 * self.rnd();
                    self.play("leaves", 0.42 * h.sqrt(), How { delay, inside: 0.18, ..q });
                }
            }
            Rock => {
                self.play("rock", 1.15 * d, How { rate: 1.12 - 0.22 * z, ..q });
                if a > 6.0 {
                    let delay = 0.02 + 0.05 * self.rnd();
                    self.play("rock", 0.6 * d, How { rate: 0.8, delay, ..q });
                }
                if a > 5.0 {
                    let delay = 0.08 + 0.12 * self.rnd();
                    self.play("stones", 0.45 * h.sqrt(), How { delay, inside: 0.4, ..q });
                }
            }
            Rail => self.play("rail", 0.85 * d, How { rate: 1.08 - 0.16 * z, inside: 0.6, ..q }),
            House => {
                self.play("rock", 0.7 * d, How { rate: 0.85, lp: 3800.0, ..q });
                self.play("wood", 0.6 * d, How { rate: 0.72, delay: 0.01, ..q });
            }
            Snow | Soft => {
                self.play("snow", 1.05 * d, How { rate: 1.1 - 0.2 * h.min(1.0), inside: 0.8, ..q });
                if a > 8.0 {
                    let delay = 0.09 + 0.08 * self.rnd();
                    self.play("snow", 0.6 * d, How { rate: 0.8, delay, ..q });
                }
            }
            _ => {
                let lp = if surf == 6 || surf == 4 { 0.0 } else { 2800.0 };
                self.play("ground", 0.95 * d, How { rate: 1.12 - 0.2 * h.min(1.0), lp, ..q });
                self.crunch(1.6 * a * a, r.br, 0.5);
                if surf < 2 {
                    self.play("stones", 0.3 * d, How { delay: 0.05, inside: 0.5, ..q });
                }
            }
        }
        if a < 8.0 {
            self.play("knock", 0.6 * d * f, How { lp, rate: 0.95, inside: 1.2, ..q });
        }
        if a > 3.0 && n != Ground {
            for y in (0..1 + ((a / 9.0) as usize).min(3)).rev() {
                let e = (0.35 + 0.4 * self.rnd()) * d * if v { 0.45 } else { 1.0 };
                let delay = 0.004 + 0.07 * self.rnd() * (y + 1) as f64 / 2.0;
                let rate = 0.85 + 0.4 * self.rnd();
                self.play("snap", e, How { delay, rate, lp: if v { 2600.0 } else { 0.0 }, ..q });
            }
        }
        if a > 2.0 {
            self.play("loose", 0.1 * d, How { inside: 6.0, delay: 0.01, ..q });
        }
        if a > 11.0 {
            let delay = 0.22 + 0.35 * self.rnd();
            self.play("groan", 0.42 * d, How { delay, inside: 1.0, ..q });
            if !v {
                let delay = 0.03 + 0.05 * self.rnd();
                self.play("tear", 0.55 * d, How { delay, ..q });
            }
        }
        if a > 12.0 {
            self.daze(ramp(a, 10.0, 32.0));
        }
    }

    /// Something loose, knocked away.
    fn prop(&mut self, t: Matter, e: f64, i: f64) {
        if self.now - self.prop_t < 0.05 {
            return;
        }
        self.prop_t = self.now;
        let n = f64::min(1.2, 1.35 * (e / 60.0).min(1.0).powf(0.3) * (i / 22.0).powf(0.6));
        let r = f64::min(1.0, e / 30.0);
        if n < 0.02 {
            return;
        }
        let q = PLAIN;
        self.push(0.45 * n * (0.4 + 0.6 * r), 0.013, 0.0);
        self.play("knock", 0.75 * n, How { rate: 1.05 - 0.15 * r, inside: 1.2, ..q });
        match t {
            Wood => self.play("wood", 0.8 * n, How { rate: 1.55 - 0.45 * r, ..q }),
            Plastic => self.play("lplastic", 0.9 * n, How { rate: 1.25 - 0.3 * r, ..q }),
            Soft => {
                self.play("snow", 0.8 * n, How { rate: 1.25, lp: 1800.0, ..q });
                self.push(0.5 * n, 0.024, 0.0);
            }
            Rail => self.play("rail", 0.75 * n, How { rate: 1.1, ..q }),
            _ => self.play("post", 0.85 * n, How { rate: 1.18 - 0.3 * r, ..q }),
        }
        if t != Soft {
            if i > 2.0 {
                self.play("snap", 0.6 * n, How { delay: 0.006, rate: 1.1, inside: 0.8, ..q });
            }
            if i > 7.0 {
                if e > 5.0 {
                    self.play("bangl", 0.55 * n, How { rate: 1.12, ..q });
                }
                self.crunch(0.5 * e * i * i / 1250.0, 1.0, 0.5);
            }
        }
    }

    fn daze(&mut self, t: f64) {
        self.dazed = self.dazed.max(t);
        if t > self.stun {
            (self.stun, self.stun_t) = (t, 0.22 + 0.25 * t);
        }
    }

    /// Metal folding.
    fn fold(&mut self, solid: Option<Matter>, e: f64, i: f64, slide: f64, surf: u8) {
        let r = solid.unwrap_or(if surf == 5 { Snow } else { Ground }).feel();
        let o = e * (i + e * 0.5);
        if o <= 0.25 || o.is_nan() {
            return;
        }
        let a = (o / 90.0).powf(0.35);
        self.crunch(o * (0.45 + 0.55 * r.metal), r.br, 1.0);
        let w = 0.017 + 0.008 * self.rnd();
        self.push(0.3 * (e / 8.0).powf(0.7) * o.min(1.0), w, 0.0);
        if self.rnd() < (e / 7.0).min(0.6) {
            let (delay, rate) = (0.03 * self.rnd(), 0.8 + 0.5 * self.rnd());
            self.play("snap", 0.45 * a * r.metal, How { delay, rate, ..PLAIN });
        }
        if e > 2.5 && self.rnd() < 0.4 {
            let what = if self.rnd() < 0.5 { "tear" } else { "groan" };
            let delay = 0.05 + 0.12 * self.rnd();
            self.play(what, 0.4 * a * r.metal, How { delay, ..PLAIN });
        }
        if slide > 2.0 {
            let gr = if solid.is_some() { r.gr } else { surf as usize };
            self.slide("c", 0, gr, 0.7, slide, self.sp.pan, 1.03);
        }
        if e > 12.0 {
            self.daze(ramp(e, 9.0, 34.0));
        }
    }

    /// A part comes loose or off.
    fn part(&mut self, name: &str, hanging: bool, mass: f64, size: f64, stuff: &str) {
        let i = if mass > 0.0 { mass } else { 5.0 };
        let n = if size > 0.0 { size } else { 0.7 };
        let o = 1.5 * (0.42 + 0.22 * (1.0 + i / 5.0).log2()).clamp(0.3, 1.1);
        let metal = sheet(stuff) < 2;
        let q = PLAIN;
        if hanging {
            self.play("bolt", 0.45 * o, q);
            if metal {
                self.play("groan", 0.3 * o, How { rate: 1.25, ..q });
            } else {
                self.play("snap", 0.5 * o, q);
            }
        } else if stuff == "glass" {
            self.glass(name, true, n * n * 0.5);
        } else if stuff == "cast" || name.contains("wheel") {
            self.play("bolt", 0.95, How { rate: 0.8, ..q });
            let delay = 0.02 + 0.04 * self.rnd();
            self.play("bolt", 0.7, How { rate: 0.72, delay, ..q });
            self.play("lheavy", 0.7, How { rate: 0.85, delay: 0.01, ..q });
            self.play("tear", 0.45, How { delay: 0.02, ..q });
            self.push(0.35, 0.012, 0.0);
        } else if metal {
            self.play("tear", 0.75 * o, How { rate: (1.25 - 0.22 * n).clamp(0.75, 1.2), delay: 0.01, ..q });
            for l in (0..1 + (i > 6.0) as u32 + (i > 13.0) as u32).rev() {
                let e = (0.4 + 0.3 * self.rnd()) * o;
                let delay = 0.02 + 0.16 * self.rnd() * l as f64;
                let rate = 0.9 + 0.35 * self.rnd();
                self.play("bolt", e, How { delay, rate, ..q });
            }
        } else {
            self.play("snap", 0.8 * o, How { rate: (1.2 - 0.2 * n).clamp(0.8, 1.25), ..q });
            let delay = 0.02 + 0.06 * self.rnd();
            self.play("snap", 0.5 * o, How { delay, ..q });
            if i > 3.0 {
                self.play("bolt", 0.3 * o, How { delay: 0.03, ..q });
            }
            if name.contains("lamp") || name.contains("light") {
                self.lamp(0.6);
            }
        }
    }
    fn lamp(&mut self, e: f64) {
        if self.now - self.lamp_t >= 0.25 {
            self.lamp_t = self.now;
            self.play("lamp", e, How { inside: 0.3, ..PLAIN });
        }
    }
    fn glass(&mut self, name: &str, shattered: bool, area: f64) {
        if ["lamp", "light", "mirror"].iter().any(|w| name.contains(w)) {
            return self.lamp(0.7);
        }
        let i = (area / 0.35).sqrt().clamp(0.5, 1.35);
        if !shattered {
            return self.play("lam", 0.85 * i, How { inside: 1.5, rate: 1.1 - 0.12 * i, ..PLAIN });
        }
        self.play("temp", 0.62 * i, How { inside: 1.15, rate: 1.08 - 0.1 * i, ..PLAIN });
        let delay = 0.3 + 0.25 * self.rnd();
        self.play("trickle", 0.35 * i, How { delay, inside: 1.2, ..PLAIN });
        self.hole = f64::min(1.0, self.hole + if name.contains("wind") { 0.7 } else { 0.35 });
    }

    /// A loose part hits the ground or something else.
    #[allow(clippy::too_many_arguments)]
    fn clank(&mut self, name: &str, v: f64, mass: f64, size: f64, stuff: &str, surf: Option<u8>, solid: Option<Matter>) {
        self.clanks += 1;
        if self.clanks > 4 {
            return;
        }
        let wheel = name.contains("wheel");
        let n = if mass > 0.0 { mass } else { 5.0 };
        let r = if size > 0.0 { size.clamp(0.1, 2.2) } else { 0.7 };
        let h = match solid {
            Some(Soft) => 0.5,
            Some(_) => 1.0,
            None => FIRM[surf.unwrap_or(0) as usize & 7],
        };
        let c = 1.6
            * (v / 8.0).clamp(0.0, 2.2).powf(0.75)
            * (0.36 + 0.24 * (1.0 + n / 4.0).log2()).clamp(0.2, 1.25)
            * (0.55 + 0.45 * h);
        if c < 0.02 {
            return;
        }
        let q = How { lp: if h < 0.9 { 900.0 + 7e3 * h * h } else { 0.0 }, ..PLAIN };
        if wheel || stuff == "rubber" {
            self.play("lwheel", 0.95 * c, How { rate: (1.25 - n / 80.0).clamp(0.85, 1.3), ..q });
            if wheel && h > 0.75 && v > 2.5 {
                self.play("lheavy", 0.3 * c, How { rate: 1.3, ..q });
            }
        } else if stuff == "cast" {
            self.play("lheavy", 1.05 * c, How { rate: (1.25 - 0.16 * (1.0 + n / 12.0).log2()).clamp(0.6, 1.25), ..q });
            if n > 40.0 {
                self.push(0.25 * c, 0.02, 0.0);
            }
        } else if stuff == "glass" {
            self.play("trickle", 0.6 * c, q);
        } else if sheet(stuff) < 2 {
            self.play("lsheet", 0.95 * c, How { rate: (1.45 - 0.42 * r).clamp(0.68, 1.6), ..q });
            if h > 0.75 && v > 3.0 {
                self.crunch(0.4 * v, h, 0.3);
            }
        } else {
            self.play("lplastic", 0.9 * c, How { rate: (1.4 - 0.3 * r).clamp(0.8, 1.6), lp: q.lp * 0.8, ..q });
        }
        if h < 0.55 && v > 3.0 {
            self.play("snow", 0.22 * c, How { rate: 1.6, lp: 2200.0, ..PLAIN });
        } else if surf.is_some_and(|s| s < 2) && v > 4.0 && solid.is_none() {
            self.play("stones", 0.2 * c, How { delay: 0.02, ..PLAIN });
        }
    }

    /// A hanging part knocks against the car.
    fn rattle(&mut self, v: f64, mass: f64, stuff: &str) {
        let e = if mass > 0.0 { mass } else { 4.0 };
        let r = 1.5 * (v / 4.0).clamp(0.0, 1.8).powf(0.8) * (0.3 + 0.2 * (1.0 + e / 4.0).log2()).clamp(0.2, 0.8);
        if r < 0.02 {
            return;
        }
        self.clanks += 1;
        if self.clanks > 5 {
            return;
        }
        let q = PLAIN;
        if sheet(stuff) < 2 && e > 5.0 {
            self.play("slap", 0.8 * r, How { inside: 1.1, rate: (1.2 - e / 60.0).clamp(0.85, 1.2), ..q });
            let rate = 1.1 + 0.3 * self.rnd();
            self.play("lsheet", 0.3 * r, How { rate, ..q });
        } else if sheet(stuff) < 2 {
            self.play("lsheet", 0.4 * r, How { rate: 1.35, ..q });
        } else if stuff == "cast" {
            self.play("lheavy", 0.5 * r, How { rate: 1.2, ..q });
        } else {
            self.play("knock", 0.7 * r, How { rate: 1.2, ..q });
        }
    }

    fn fault(&mut self, id: Fault, i: f64) {
        let q = PLAIN;
        let part = match id {
            Fault::Gear(_) => {
                self.play("bolt", 0.3, How { inside: 2.2, rate: 0.75, ..q });
                self.play("lheavy", 0.2, How { inside: 2.0, rate: 1.4, delay: 0.05, ..q });
                return;
            }
            Fault::Engine(why) => {
                if why != Dead::Fuel {
                    self.play("lheavy", 0.75, How { rate: 0.75, inside: 1.2, ..q });
                    self.play("bolt", 0.6, How { rate: 0.7, delay: 0.03, ..q });
                    self.push(0.35, 0.014, 0.0);
                    if why == Dead::Seized {
                        self.play("groan", 0.4, How { rate: 1.5, inside: 1.2, ..q });
                    }
                }
                return;
            }
            Fault::Part(p) => p,
            _ => return,
        };
        if (faults::LAMP_HL..faults::STEERING).contains(&part) {
            if i > 1.0 {
                self.lamp(0.55);
            }
            return;
        }
        if self.now - self.bolt_t < 0.08 {
            return;
        }
        self.bolt_t = self.now;
        let tyre = part >= faults::CORNER && (part - faults::CORNER) % 6 == faults::TYRE;
        match part {
            faults::EXHAUST if i > 1.0 => {
                self.play("lsheet", 0.5, How { rate: 1.3, ..q });
                self.play("bolt", 0.4, How { delay: 0.04, ..q });
            }
            faults::INTERCOOLER if i > 1.0 => self.play("snap", 0.5, How { rate: 0.8, ..q }),
            faults::RADIATOR | faults::FAN => self.play("snap", 0.25 * i, How { rate: 0.75, ..q }),
            faults::DRIVESHAFT | faults::DIFF_R | faults::STEERING.. if !tyre => {
                self.play("bolt", 0.22 + 0.2 * i, How { rate: 0.9 - 0.06 * i, inside: 1.2, ..q });
            }
            _ => {}
        }
    }

    /// Loud at first, then `n` of that once it has gone on for a while.
    fn habit(&mut self, key: &'static str, e: f64, dt: f64, n: f64) -> f64 {
        let r = self.habits.entry(key).or_default();
        if e < 0.02 {
            r.x = f64::max(0.0, r.x - dt * 0.1);
            return 0.0;
        }
        if e > r.x + 0.15 {
            *r = Habit { x: e, t: 0.0 };
        }
        r.t += dt;
        e * (1.0 - (1.0 - n) * ramp(r.t, 8.0, 16.0))
    }

    /// How a damaged car sounds: what goes to the engine, the wheels, and steam and drips.
    fn ills(&mut self, v: &Vehicle, n: f64) -> engine::State {
        let mut l = engine::State::default();
        let r = v.speed.abs();
        let (f, k) = (&v.damage().faults, &v.effects);
        let g = &f.h;
        let (m, d) = (f.temp, f.coolant);
        let (dead, stalled) = (f.dead.is_some(), f.stall_t > 0.0);
        if dead || stalled {
            l.on = 0.0;
        }
        l.mis = k.misfire.clamp(0.0, 1.0);
        l.knk = self.habit("knk", ramp(f.bearing, 0.1, 0.95).powf(0.75), n, 0.6);
        l.brk = self.habit("brk", ramp(g[faults::ENGINE], 0.3, 0.95), n, 0.55);
        l.exh = ramp(g[faults::EXHAUST], 0.35, 0.9);
        l.exl = self.habit("exh", l.exh, n, 0.5);
        l.leak = self.habit("leak", ramp(g[faults::INTERCOOLER], 0.1, 0.9), n, 0.6);
        l.air = self.habit("air", ramp(g[faults::AIRBOX], 0.3, 0.9), n, 0.55);
        l.gbx = self.habit("gbx", ramp(g[faults::GEARBOX], 0.15, 0.9), n, 0.5);
        l.jam = k.stuck as u8 as f64;
        l.det = ramp(m, 111.0, 127.0);
        let dif = ramp(g[faults::DIFF_R], 0.2, 0.95).max(0.8 * ramp(g[faults::DRIVESHAFT], 0.3, 0.9));
        l.dif = self.habit("dif", dif, n, 0.55);
        self.fan = !dead && (m > if self.fan { 86.0 } else { 94.0 } || m > 84.0 && r < 6.0);
        let fan = g[faults::FAN];
        if self.fan && fan > 0.1 && fan < 0.97 {
            l.fan = self.habit("fan", 0.4 + 0.6 * ramp(fan, 0.1, 0.5), n, 0.55);
        }
        if stalled && !dead {
            self.stall_t += n;
            if self.rest > 0.0 {
                self.rest -= n;
            }
            let on = self.stall_t > 0.5 + 0.6 * self.dazed && self.rest <= 0.0 && r < 4.5;
            if on && !self.cranking {
                self.sp = Spot { g: 1.0, d: 0.0, pan: 0.0, i: 1.0 };
                self.play("bolt", 0.14, How { inside: 1.6, rate: 1.1, ..PLAIN });
            }
            self.cranking = on;
        } else {
            (self.stall_t, self.cranking, self.rest) = (0.0, false, 0.0);
            if self.stun < 0.05 {
                self.dazed = 0.0;
            }
        }
        l.crank = self.cranking as u8 as f64 * (1.0 - 0.4 * ramp(g[faults::BATTERY], 0.3, 1.0));
        let (h, shreds) = (*g, f.shred);
        let (oil, fuel) = (f.oil, f.fuel);
        const KEYS: [[&str; 4]; 4] = [
            ["rub0", "sh0", "st0", "rim0"],
            ["rub1", "sh1", "st1", "rim1"],
            ["rub2", "sh2", "st2", "rim2"],
            ["rub3", "sh3", "st3", "rim3"],
        ];
        for i in 0..4 {
            let [rub, sh, st, rim] = KEYS[i];
            let part = |k: usize| h[faults::at(k, i)];
            let lost = k.lost[i];
            let shred = if lost { 0.0 } else { shreds[i] };
            let knock = ramp(part(faults::STRUT), 0.15, 0.8)
                .max(0.7 * ramp(part(faults::ARM), 0.3, 0.9))
                .max(0.6 * ramp(part(faults::ROD), 0.3, 0.9));
            self.wheels[i] = Limp {
                rub: if lost { 0.0 } else { self.habit(rub, k.rub[i], n, 0.5) },
                shred,
                click: if lost { 0.0 } else { self.habit(sh, ramp(part(faults::SHAFT), 0.25, 0.85), n, 0.5) },
                knock: self.habit(st, knock, n, 0.6),
                lost,
            };
            let down = if lost { v.up_y > 0.3 } else { v.wheels[i].contact };
            if (lost || shred > 0.3) && down && r > 0.6 && self.now - self.wheel_t[i] > 0.25 {
                let lev = self.habit(rim, if lost { 0.75 } else { 0.3 + 0.45 * ramp(shred, 0.3, 1.0) }, n, 0.55);
                let pan = if i & 1 == 1 { 0.4 } else { -0.4 };
                self.slide(rim, 3, v.wheels[i].surf as usize, lev, r, pan, 1.03);
            }
        }
        let w = ramp(h[faults::RADIATOR], 0.05, 0.55);
        let steam = if m > 60.0 {
            (w * (0.25 + 0.75 * ramp(m, 70.0, 108.0)) * (d * 2.6 + 0.04).min(1.0) * ramp(m, 60.0, 78.0))
                .max(0.8 * ramp(m, 114.0, 130.0) * (d * 3.0).min(1.0))
                .max(if d < 0.05 && m > 100.0 { 0.12 } else { 0.0 })
        } else {
            0.0
        };
        let still = dead || stalled || v.engine.rpm < 250.0;
        let drip = f64::max(if d > 0.0 { w } else { 0.0 }, if h[faults::ENGINE] > 0.25 && oil > 0.0 { 0.6 } else { 0.0 })
            .max(if h[faults::FUEL_CELL] > 0.3 && fuel > 0.0 { 0.7 } else { 0.0 });
        let c = [
            self.habit("steam", steam, n, 0.5),
            if d > 0.05 { 0.7 * ramp(m, 109.0, 119.0) * (1.0 - ramp(m, 122.0, 130.0)) } else { 0.0 },
            ramp(m, 104.0, 119.0) * (d * 3.0).min(1.0),
            if still && m > 58.0 { ramp(m, 58.0, 105.0) * if r < 4.0 { 1.0 } else { 0.3 } } else { 0.0 },
            if r < 1.5 { 0.85 * drip } else { 0.0 },
            self.hole * (r / 38.0).min(1.2).powi(2),
            0.0,
        ];
        if c.iter().zip(&self.sent).any(|(a, b)| (a - b).abs() > 0.015 || (*a == 0.0) != (*b == 0.0)) {
            self.sent = c;
            self.put(Out::Set(c.map(|x| x as f32)));
        }
        l
    }

    /// Once per picture. Returns what to add to the sound of the engine; `lev` is how loud the
    /// world is to stunned ears.
    pub fn frame(&mut self, ears: Ears, car: &Vehicle, now: f64, dt: f64, dist: f64) -> engine::State {
        let a = now - self.now;
        if a > 1e-4 && a < 0.5 {
            self.rate += ((dt / a).clamp(0.1, 1.0) - self.rate) * 0.25;
        }
        (self.ears, self.car_d, self.now, self.clanks) = (ears, dist, now, 0);
        if self.stun_t > 0.0 {
            self.stun_t -= dt;
        } else {
            self.stun = if self.stun < 0.01 { 0.0 } else { self.stun * (-dt / 0.55).exp() };
        }
        let mut ills = self.ills(car, dt);
        ills.lev = 1.0 - 0.72 * self.stun.min(1.0);
        for g in 0..6 {
            let m = &mut self.slots[g];
            if m.hot {
                m.hot = false;
                let e = Out::Slide {
                    slot: g,
                    stuff: (m.mat as f64 + m.tune / 2.0) as f32,
                    ground: m.gr,
                    level: m.lev as f32,
                    speed: m.v as f32,
                    pan: m.pan as f32,
                    hold: f64::min(1.5, 0.14 / self.rate) as f32,
                };
                self.put(e);
            }
        }
        ills
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn materials() {
        for (n, m) in [("snow_pole", Plastic), ("hay_bale", Soft), ("guardrail", Rail), ("fence", Wood), ("chalet", House), ("boulder", Rock)] {
            assert_eq!(Matter::of(n), m, "{n}");
        }
    }
}
