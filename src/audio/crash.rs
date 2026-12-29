//! Recorded bangs in many layers, bending metal, scraping, steam and wind.
use super::dsp::{both, one, Bank};
use libm::{cos, exp, log, pow, sin};
use std::collections::HashMap;

const VOICES: usize = 72;
const MOST: usize = 56;
const SLIDES: usize = 6;
const BLIPS: usize = 14;

/// The body shell: frequency, ringing, gain.
const SHELL: [[f64; 3]; 10] = [
    [44., 0.34, 0.95], [57., 0.32, 1.05], [71., 0.28, 1.], [88., 0.24, 0.85], [118., 0.2, 0.62], [149., 0.17, 0.5],
    [196., 0.14, 0.4], [255., 0.12, 0.32], [330., 0.1, 0.25], [410., 0.09, 0.19],
];
/// What scrapes: its tones, then ring, raw noise, squeal, low rumble, hiss.
struct Stuff {
    m: [[f64; 3]; 8],
    ring: f64,
    raw: f64,
    sq: f64,
    low: f64,
    h: f64,
}
const STUFF: [Stuff; 5] = [
    Stuff { m: [[238., 0.05, 0.35], [412., 0.07, 0.5], [694., 0.08, 0.7], [1083., 0.07, 0.85], [1722., 0.06, 0.95], [2684., 0.05, 0.85], [4105., 0.035, 0.6], [6120., 0.02, 0.35]], ring: 0.8, raw: 0.62, sq: 1., low: 1., h: 1.5 },
    Stuff { m: [[310., 0.04, 0.4], [540., 0.05, 0.6], [905., 0.06, 0.9], [1410., 0.055, 1.], [2230., 0.045, 0.95], [3480., 0.035, 0.7], [5250., 0.025, 0.5], [7600., 0.015, 0.3]], ring: 0.75, raw: 0.6, sq: 0.6, low: 0.6, h: 1.5 },
    Stuff { m: [[176., 0.022, 0.8], [333., 0.018, 1.], [561., 0.015, 1.], [905., 0.012, 0.8], [1503., 0.009, 0.55], [2610., 0.006, 0.35], [4200., 0.004, 0.15], [6000., 0.003, 0.05]], ring: 0.62, raw: 0.72, sq: 0., low: 0.5, h: 1.1 },
    Stuff { m: [[205., 0.1, 0.5], [405., 0.2, 0.9], [720., 0.22, 1.], [1130., 0.2, 0.9], [1780., 0.16, 0.8], [2650., 0.12, 0.6], [3700., 0.08, 0.4], [5200., 0.05, 0.25]], ring: 1., raw: 0.5, sq: 0.8, low: 1.5, h: 1.1 },
    Stuff { m: [[95., 0.03, 1.], [170., 0.025, 0.9], [290., 0.02, 0.6], [480., 0.014, 0.4], [800., 0.01, 0.2], [1300., 0.007, 0.1], [2100., 0.005, 0.05], [3300., 0.004, 0.02]], ring: 0.8, raw: 0.3, sq: 0., low: 1., h: 0.25 },
];
/// What it scrapes on: noise (gain, frequency), grains (rate, gain, sharpness), hiss, squeal, rumble.
const ON: [[f64; 8]; 11] = [
    [0.55, 1900., 55., 1., 0.55, 0.2, 0.1, 0.8],
    [0.68, 1350., 80., 1., 0.42, 0.22, 0.03, 1.],
    [0.42, 850., 9., 0.35, 0.35, 0.16, 0., 0.7],
    [0.5, 1150., 8., 0.25, 0.4, 0.14, 0.03, 0.5],
    [0.38, 3000., 5., 0.3, 0.7, 0.4, 0.16, 0.25],
    [0.55, 620., 3., 0.18, 0.3, 0.2, 0., 0.55],
    [0.74, 3800., 150., 0.36, 0.75, 0.32, 0.55, 0.5],
    [0.45, 700., 16., 0.4, 0.45, 0.3, 0., 0.8],
    [0.6, 3200., 14., 0.5, 0.75, 0.18, 1., 0.45],
    [0.62, 2600., 42., 0.85, 0.7, 0.22, 0.32, 0.8],
    [0.55, 1500., 20., 0.7, 0.5, 0.1, 0.05, 0.7],
];

/// Recordings by name: start and length of each take, in samples.
#[derive(Default)]
pub struct Takes {
    pub pcm: Vec<i16>,
    pub names: Vec<String>,
    pub list: Vec<Vec<[usize; 2]>>,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Play { class: usize, gain: f32, rate: f32, pan: f32, delay: f32, lowpass: f32, inside: f32 },
    Crunch { energy: f32, pan: f32, bright: f32, body: f32 },
    /// A thump of the whole shell: strength, seconds, delay.
    Push { gain: f32, width: f32, delay: f32 },
    /// Scraping. The part after the point of `stuff` tunes it.
    Slide { slot: usize, stuff: f32, ground: usize, level: f32, speed: f32, pan: f32, hold: f32 },
    /// Steam, whistle, bubbling, ticking metal, dripping, wind, smoke.
    Set([f32; 7]),
}

#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    pos: f64, end: f64, rate: f64, wait: f64, lp: f64, z: f64, gl: f64, gr: f64, gi: f64, k: f64, fi: f64, fo: f64,
    fd: f64, rel: f64, rs: f64, lev: f64, pan: f64,
    bus: bool,
}
#[derive(Clone)]
struct Slide {
    mat: usize,
    gr: usize,
    lev: f64, v: f64, pan: f64, hold: f64, env: f64, sp: f64, y1: [f64; 8], y2: [f64; 8], c: [f64; 8], g: [f64; 8],
    ft: [f64; 8], gt: [f64; 8], f: [f64; 8], a: [f64; 8], tune: f64, n1: f64, n2: f64, g1: f64, g2: f64, gk: f64,
    r1: f64, r2: f64, h: f64, ch: f64, ct: f64, cn: f64, sq: f64, sf: f64, sa: f64, st: f64,
}
#[derive(Clone, Copy, Default)]
struct Blip {
    p: f64, i: f64, k: f64, a: f64, d: f64, g: f64,
}

pub struct Crash {
    sr: f64,
    seed: i32,
    takes: Takes,
    own: HashMap<String, usize>,
    last: Vec<Option<usize>>,
    v: [Voice; VOICES],
    live: i32,
    b: [[f64; 128]; 8],
    shell: Bank,
    push: [(f64, f64, f64); 16],
    pl: f64,
    push_on: bool,
    mats: Vec<Bank>,
    sl: Vec<Slide>,
    rf: f64, rs: f64, cp: f64, cl: f64,
    par: [f64; 7],
    ps: [f64; 7],
    blips: [Blip; BLIPS],
    nb: usize,
    s1: f64, s2: f64, w1: f64, w2: f64, fl: f64, wd: f64,
    d: [f64; 8],
    hp: [f64; 8],
    idle: bool,
}

fn soft(g: f64) -> f64 {
    let i = g.abs();
    if i <= 0.85 {
        return g;
    }
    let t = 0.85 + 0.75 * (1.0 - exp((0.85 - i) / 0.75));
    if g < 0.0 { -t } else { t }
}

impl Crash {
    pub fn new(sr: f64) -> Crash {
        let mats = STUFF
            .iter()
            .map(|l| {
                let mut a = Bank::ringing(sr, &l.m);
                for p in 0..8 {
                    a.g[p] = 1.41
                        * l.m[p][2]
                        * (1.0 - exp(-13.8 / (l.m[p][1] * sr))).sqrt()
                        * sin(6.2832 * l.m[p][0].min(sr * 0.45) / sr);
                }
                a
            })
            .collect();
        let slide = Slide {
            mat: 0, gr: 0, lev: 0.0, v: 0.0, pan: 0.0, hold: 0.0, env: 0.0, sp: 0.0, y1: [0.0; 8], y2: [0.0; 8],
            c: [0.0; 8], g: [0.0; 8], ft: [1.0; 8], gt: [1.0; 8], f: [1.0; 8], a: [1.0; 8], tune: 1.0, n1: 0.0,
            n2: 0.0, g1: 0.0, g2: 0.0, gk: 0.3, r1: 0.0, r2: 0.0, h: 0.0, ch: 0.6, ct: 0.6, cn: 0.0, sq: 0.0,
            sf: 900.0, sa: 0.0, st: 0.0,
        };
        Crash {
            sr,
            seed: 24036583,
            takes: Takes::default(),
            own: HashMap::new(),
            last: vec![],
            v: [Voice::default(); VOICES],
            live: 0,
            b: [[0.0; 128]; 8],
            shell: Bank::ringing(sr, &SHELL),
            push: [(0.0, 1.0, 0.0); 16],
            pl: 0.0,
            push_on: false,
            mats,
            sl: vec![slide; SLIDES],
            rf: 0.0, rs: 0.0, cp: 0.0, cl: 1.0,
            par: [0.0; 7],
            ps: [0.0; 7],
            blips: [Blip::default(); BLIPS],
            nb: 0,
            s1: 0.0, s2: 0.0, w1: 0.0, w2: 0.0, fl: 0.0, wd: 0.0,
            d: [0.0; 8],
            hp: [0.0; 8],
            idle: true,
        }
    }

    pub fn load(&mut self, t: Takes) {
        self.own = t.names.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
        self.last = vec![None; t.list.len()];
        self.takes = t;
    }

    /// Lets everything that sounds fade away quickly.
    pub fn reset(&mut self) {
        for v in &mut self.v {
            if v.on && v.rs == 0.0 {
                v.rs = 1.0 / (self.sr * 0.02);
            }
        }
        (self.rf, self.rs) = (0.0, 0.0);
        self.sl.iter_mut().for_each(|s| s.hold = 0.0);
        self.par = [0.0; 7];
        self.push.iter_mut().for_each(|p| p.2 = 0.0);
    }

    fn rand(&mut self) -> f64 {
        one(&mut self.seed)
    }

    pub fn event(&mut self, e: &Event) {
        match *e {
            Event::Play { class, gain, rate, pan, delay, lowpass, inside } => {
                self.play(class, gain as f64, rate as f64, pan as f64, delay as f64, lowpass as f64, inside as f64, None)
            }
            Event::Crunch { energy, pan, bright, body } => {
                self.crunch(energy as f64, pan as f64, bright as f64, body as f64)
            }
            Event::Push { gain, width, delay } => {
                let u = self.push.iter().position(|p| p.0 >= p.1).unwrap_or(0);
                self.push[u] =
                    (-(delay.max(0.0) as f64 * self.sr).trunc(), f64::max(16.0, width as f64 * self.sr), gain as f64);
                self.push_on = true;
                self.idle = false;
            }
            Event::Slide { slot, stuff, ground, level, speed, pan, hold } => {
                let Some(n) = self.sl.get_mut(slot) else { return };
                let u = (stuff as usize).min(STUFF.len() - 1);
                if n.mat != u {
                    if n.env < 0.01 {
                        n.y1 = [0.0; 8];
                        n.y2 = [0.0; 8];
                    }
                    n.mat = u;
                }
                if n.env < 0.001 {
                    n.tune = (2.0 * (stuff as f64 - u as f64)).clamp(0.6, 1.6) * (0.82 + 0.36 * one(&mut self.seed));
                }
                n.gr = ground.min(ON.len() - 1);
                n.lev = level as f64;
                n.v = speed.max(0.0) as f64;
                n.pan = pan as f64;
                n.hold = hold as f64 * self.sr;
                self.idle = false;
            }
            Event::Set(p) => {
                self.par = p.map(|v| v.max(0.0) as f64);
                self.idle = false;
            }
        }
    }

    /// Starts a recording. `part` picks a stretch of it: where, and seconds.
    #[allow(clippy::too_many_arguments)]
    fn play(&mut self, i: usize, t: f64, n: f64, u: f64, l: f64, a: f64, p: f64, part: Option<(f64, f64)>) {
        if self.takes.pcm.is_empty() || t.is_nan() || t <= 0.0015 {
            return;
        }
        let Some(count) = self.takes.list.get(i).map(|m| m.len()).filter(|n| *n > 0) else { return };
        let mut k = (self.rand() * count as f64) as usize;
        if Some(k) == self.last[i] {
            k = (k + 1) % count;
        }
        self.last[i] = Some(k);
        if self.live >= MOST as i32 {
            let (mut worst, mut z) = (None, 1e9);
            for (i, v) in self.v.iter().enumerate() {
                if v.on && v.rs == 0.0 && v.lev < z {
                    (z, worst) = (v.lev, Some(i));
                }
            }
            match worst {
                Some(k) if z < t * 0.5 => {
                    self.v[k].rs = 1.0 / (self.sr * 0.004);
                    self.live -= 1;
                }
                _ => return,
            }
        }
        let Some(d) = self.v.iter().position(|v| !v.on) else { return };
        let x = self.sr;
        self.idle = false;
        self.live += 1;
        let n = if n == 0.0 { 1.0 } else { n }.clamp(0.3, 3.0);
        let [s, o] = self.takes.list[i][k].map(|v| v as f64);
        let u = u.clamp(-1.0, 1.0);
        let h = t / 32768.0;
        let mut v = Voice {
            on: true,
            rate: n,
            pos: s,
            end: s + o - 2.0,
            k: 0.0,
            fi: 0.0,
            fo: 1e12,
            fd: 1.0,
            rel: 1.0,
            rs: 0.0,
            z: 0.0,
            wait: (l.max(0.0) * x).trunc(),
            lev: t,
            lp: if a > 0.0 && a < x * 0.3 { 1.0 - exp(-2.0 * std::f64::consts::PI * a / x) } else { 1.0 },
            gl: h * f64::min(1.0, 1.0 - u * 0.8),
            gr: h * f64::min(1.0, 1.0 + u * 0.8),
            pan: u * 0.6,
            gi: h * p.abs(),
            bus: p < 0.0,
        };
        if let Some((y, b)) = part {
            v.pos = s + y * f64::max(0.0, o - b * x * n - 4.0);
            v.fi = x * 0.004;
            v.fo = b * x * 0.35;
            v.fd = b * x * 0.65;
        }
        self.v[d] = v;
    }

    fn crunch(&mut self, i: f64, t: f64, n: f64, u: f64) {
        if i.is_nan() || i <= 0.0 {
            return;
        }
        self.rf += f64::min(2500.0, i);
        self.rs += f64::min(400.0, i * 0.13);
        self.cp = t;
        self.cl = n;
        self.idle = false;
        let l = pow(i / 250.0, 0.4);
        if u > 0.0 && l > 0.1 {
            if let Some(c) = self.own.get("crush").copied() {
                let rate = 0.8 + 0.35 * self.rand();
                let at = self.rand();
                let len = 0.1 + 0.24 * f64::min(1.3, l) * (0.7 + 0.6 * self.rand());
                let lp = if n > 0.9 { 0.0 } else { 900.0 + 5200.0 * n };
                self.play(c, f64::min(1.5, l) * 0.55 * u, rate, t * 0.6, 0.0, lp, 0.8, Some((at, len)));
            }
        }
    }

    fn blip(&mut self, i: f64, t: f64, n: f64, u: f64, l: f64) {
        let p = self.sr;
        self.nb = (self.nb + 1) % BLIPS;
        self.blips[self.nb] =
            Blip { p: 0.0, i: 6.2832 * i / p, k: 1.0 + t / (n * p), d: exp(-6.9 / (n * p)), a: u, g: l };
    }

    /// Fills two stereo pairs, outside and inside the car; at most 128 samples.
    pub fn process(&mut self, out: &mut [&mut [f32]; 4]) {
        let len = out[0].len();
        if self.idle {
            out.iter_mut().for_each(|o| o.fill(0.0));
            return;
        }
        let (p, t) = (self.sr, len as f64);
        self.b.iter_mut().for_each(|b| b[..len].fill(0.0));
        let mut busy = false;
        if self.rf + self.rs > 0.02 {
            // Metal folding: many small sounds, big ones rare.
            busy = true;
            let o = self.rf / 0.07 + self.rs / 0.55;
            self.rf *= exp(-t / (p * 0.07));
            self.rs *= exp(-t / (p * 0.55));
            let h = f64::min(330.0, 12.0 * pow(o, 0.36)) * t / p;
            let x = pow(o / 3500.0, 0.38);
            if o < 1.0 {
                self.rf = 0.0;
                if self.rs < 0.3 {
                    self.rs = 0.0;
                }
            }
            let own = ["gb", "gm", "gs"].map(|n| self.own.get(n).copied());
            let mut at = -log(1.0 - self.rand() * 0.999999) / h;
            let (mut v, mut c) = (0, 1.0);
            while at < 1.0 && v < 12 {
                v += 1;
                let w = f64::min(5.5, pow(1.0 - self.rand() * 0.9999, -0.435)) / 2.1 * c;
                let e = x * w;
                let g = if e > 1.1 { own[0] } else if e > 0.42 { own[1] } else { own[2] };
                let pan = f64::max(-1.0, f64::min(1.0, self.cp + (self.rand() - 0.5) * 1.1));
                let r = self.rand();
                let f = if self.cl > 0.9 { 0.0 } else { 700.0 + 6500.0 * self.cl };
                if let Some(g) = g {
                    let gain = if e > 1.1 { 0.62 * f64::min(1.5, e) } else if e > 0.42 { 0.6 * e } else { 0.55 * e };
                    let rate = if e > 1.1 { 0.74 } else { 0.82 } + 0.5 * r;
                    self.play(g, gain, rate, pan, at * t / p, f, if e > 0.42 { 0.85 } else { 0.45 }, None);
                }
                if self.rand() < 0.42 {
                    c = 0.45 + 0.5 * self.rand();
                    at += -log(1.0 - self.rand() * 0.999) * 0.006 * p / t * 0.5;
                } else {
                    c = 1.0;
                    at += -log(1.0 - self.rand() * 0.999999) / h;
                }
            }
        }
        let k = &self.takes.pcm;
        for v in &mut self.v {
            if !v.on {
                continue;
            }
            busy = true;
            if v.wait >= t {
                v.wait -= t;
                continue;
            }
            let from = v.wait as usize;
            v.wait = 0.0;
            let mut e = 0.0f64;
            let (n, u) = (v.gi * (1.0 - v.pan.max(0.0)), v.gi * (1.0 + v.pan.min(0.0)));
            let side = if v.bus { 2 } else { 4 };
            let mut over = false;
            for h in from..len {
                if v.pos >= v.end {
                    over = true;
                    break;
                }
                let j = v.pos as usize;
                let ht = k[j] as f64;
                let mut lt = ht + (k[j + 1] as f64 - ht) * (v.pos - j as f64);
                v.pos += v.rate;
                if v.k < v.fi {
                    lt *= v.k / v.fi;
                }
                if v.k > v.fo {
                    let y = 1.0 - (v.k - v.fo) / v.fd;
                    if y <= 0.0 {
                        over = true;
                        break;
                    }
                    lt *= y * y;
                }
                v.k += 1.0;
                if v.rs != 0.0 {
                    v.rel -= v.rs;
                    if v.rel <= 0.0 {
                        over = true;
                        break;
                    }
                    lt *= v.rel;
                }
                v.z += (lt - v.z) * v.lp;
                let c = v.z;
                e = e.max(c.abs());
                self.b[0][h] += c * v.gl;
                self.b[1][h] += c * v.gr;
                self.b[side][h] += c * n;
                self.b[side + 1][h] += c * u;
            }
            if over {
                v.on = false;
                if v.rs == 0.0 {
                    self.live -= 1;
                }
            } else {
                v.lev = f64::max(e * v.gl.max(v.gr), v.lev * 0.6);
            }
        }
        if self.push_on {
            busy = true;
            let mut more = false;
            for (v, c, w) in &mut self.push {
                if *v >= *c {
                    continue;
                }
                more = true;
                for e in 0..len {
                    if *v >= 0.0 && *v < *c {
                        let g = *w * (0.5 - 0.5 * cos(6.283185307 * *v / *c));
                        self.b[7][e] += g;
                        self.b[6][e] += g * 2.0 / *c;
                    }
                    *v += 1.0;
                }
            }
            let mut x = 0.0;
            for i in 0..len {
                let c = self.shell.run(self.b[6][i]);
                self.pl += (self.b[7][i] - self.pl) * 0.006;
                let c = c * 0.6 + (self.b[7][i] - self.pl) * 0.3;
                x += c.abs();
                self.b[0][i] += c * 0.62;
                self.b[1][i] += c * 0.62;
                self.b[2][i] += c * 1.15;
                self.b[3][i] += c * 1.15;
            }
            if !more && x / t < 1e-5 {
                self.push_on = false;
                self.shell.still();
            }
        }
        for h in &mut self.sl {
            h.hold -= t;
            let on = h.hold > 0.0;
            if !on && h.env < 8e-4 {
                h.env = 0.0;
                continue;
            }
            busy = true;
            let (m, v, c) = (&STUFF[h.mat], &self.mats[h.mat], &ON[h.gr]);
            let w = 1.0 - exp(-1.0 / (p * if on { 0.014 } else { 0.045 }));
            let e = 1.0 - exp(-t / (p * 0.05));
            h.sp += (h.v - h.sp) * e;
            h.st += (h.lev - h.st) * e;
            let g = f64::min(45.0, h.sp);
            let fast = f64::min(1.2, g / 22.0);
            let r = 1.0 - exp(-6.2832 * c[1] * (0.35 + 0.75 * fast) / p);
            let tt = f64::min(0.25, c[2] * g / p);
            let pt = h.st * (0.036 + 0.09 * fast.sqrt());
            let ot = 1.0 - exp(-6.2832 * (45.0 + 60.0 * fast) / p);
            let dt = c[6] * m.sq * f64::min(1.0, g / 5.0) * 0.8;
            let gl = [f64::min(1.0, 1.0 - h.pan * 0.8) * 0.8, f64::min(1.0, 1.0 + h.pan * 0.8) * 0.8];
            let gi = [f64::min(1.0, 1.0 - h.pan * 0.5), f64::min(1.0, 1.0 + h.pan * 0.5)];
            for u in 0..8 {
                h.f[u] += (h.ft[u] - h.f[u]) * e;
                h.a[u] += (h.gt[u] - h.a[u]) * f64::min(1.0, e * 3.0);
                let it = 6.2832 * f64::min(m.m[u][0] * h.tune * h.f[u], p * 0.45) / p;
                h.c[u] = 2.0 * (-v.a2[u]).sqrt() * cos(it);
                h.g[u] = v.g[u] * h.a[u];
            }
            for u in 0..len {
                let it = both(&mut self.seed);
                let j = one(&mut self.seed);
                h.cn -= 1.0;
                if h.cn <= 0.0 {
                    h.cn = p * (0.022 + 0.1 * j) / (0.5 + 0.7 * fast);
                    h.ct = if j < 0.16 { 0.12 } else { 0.4 + 1.0 * it.abs() };
                    if it.abs() > 0.55 {
                        h.sf = 640.0 + 1500.0 * j * j + 380.0 * fast;
                    }
                    let mut d = self.seed;
                    for k in 0..8 {
                        d = d.wrapping_mul(1664525).wrapping_add(1013904223);
                        let vt = (d as u32 >> 8) as f64 / 16777216.0;
                        h.gt[k] = 0.15 + 1.9 * vt * vt;
                        h.ft[k] = 1.0 + 0.16 * (((d as u32 >> 3) & 1023) as f64 / 1023.0 - 0.5);
                    }
                }
                h.ch += (h.ct - h.ch) * 0.0016;
                h.env += (on as u8 as f64 - h.env) * w;
                let (ht, ut) = (h.ch, h.env);
                h.n1 += (it - h.n1) * r;
                h.n2 += (h.n1 - h.n2) * r;
                let mut lt = 0.0;
                if j < tt {
                    let d = j / tt;
                    lt = (0.25 + 3.0 * d * d * d * d) * if it > 0.0 { 1.0 } else { -1.0 };
                    h.gk = f64::min(0.9, c[4] * (0.25 + 0.75 * it.abs()));
                }
                h.g1 += (lt - h.g1) * h.gk;
                h.g2 += (h.g1 - h.g2) * h.gk;
                h.h += (it - h.h) * 0.5;
                let hiss = (it - h.h) * c[5] * ht;
                h.r1 += (it - h.r1) * ot;
                h.r2 += (h.r1 - h.r2) * ot;
                let y = (h.n2 * c[0] * 2.2 * ht + h.g2 * c[3] * 1.5 * (0.4 + 0.6 * ht)) * ut * pt;
                let mut mt = 0.0;
                for d in 0..8 {
                    let k = h.g[d] * y + h.c[d] * h.y1[d] + v.a2[d] * h.y2[d];
                    h.y2[d] = h.y1[d];
                    h.y1[d] = k;
                    mt += k;
                }
                let mut q = 0.0;
                if dt > 0.004 {
                    h.sa += (h.sf - h.sa) * 4e-4;
                    h.sq += 6.2832 * h.sa * (1.0 + h.r2 * 2.5) / p;
                    if h.sq > 6.2832 {
                        h.sq -= 6.2832;
                    }
                    let d = f64::max(0.0, ht - 0.55);
                    let s = h.sq;
                    q = (sin(s) + 0.6 * sin(2.0 * s + 0.7) + 0.4 * sin(3.0 * s + 1.9) + 0.25 * sin(5.0 * s))
                        * dt * d * d * 1.6;
                }
                let low = h.r2 * c[7] * m.low * 5.0 * (0.5 + 0.5 * ht) * ut * pt;
                let ct = mt * m.ring * 1.6
                    + ((h.n1 * c[0] * 1.6 * ht + h.g1 * c[3]) * m.raw * 1.6 + hiss * m.h + q) * ut * pt;
                for i in 0..2 {
                    self.b[i][u] += (ct + low * 0.5) * gl[i];
                    self.b[4 + i][u] += (ct * 0.55 + low) * gi[i];
                }
            }
        }
        let c = 1.0 - exp(-t / (p * 0.12));
        let mut j = 0.0;
        for o in 0..7 {
            self.ps[o] += (f64::min(1.5, self.par[o]) - self.ps[o]) * c;
            if self.ps[o] < 1e-4 {
                self.ps[o] = 0.0;
            }
            j += self.ps[o];
        }
        let v = self.ps;
        if j > 0.0 {
            busy = true;
            let o = t / p;
            let sq = |x: f64| x * x;
            if self.rand() < v[2] * 26.0 * o {
                let h = 130.0 + 480.0 * sq(self.rand());
                let (a, b) = (0.5 + 0.6 * self.rand(), 0.03 + 0.05 * self.rand());
                let g = (0.05 + 0.17 * sq(self.rand())) * v[2].sqrt();
                self.blip(h, a, b, g, 0.8);
            }
            if self.rand() < v[3] * 3.2 * o {
                let h = 2300.0 + 3900.0 * self.rand();
                let x = (0.012 + 0.07 * pow(self.rand(), 3.0)) * (0.5 + 0.5 * v[3]);
                let d = 0.02 + 0.03 * self.rand();
                self.blip(h, 0.0, d, x, 0.35);
                self.blip(h * 1.47, 0.0, 0.012, x * 0.7, 0.3);
                if self.rand() < 0.25 {
                    let f = 700.0 + 500.0 * self.rand();
                    self.blip(f, 0.0, 0.03, x * 1.2, 0.8);
                }
            }
            if self.rand() < v[4] * 5.0 * o {
                let h = 900.0 + 1500.0 * self.rand();
                let x = 0.018 + 0.05 * sq(self.rand());
                self.blip(h, 0.7, 0.025, x, 0.15);
                self.blip(5200.0, 0.0, 0.004, x * 0.8, 0.05);
            }
        }
        let some = self.blips.iter().any(|b| b.a > 1e-5);
        if j > 0.0 || some {
            busy = true;
            let whistle = 6.2832 * 2380.0 / p;
            for w in 0..len {
                let e = both(&mut self.seed);
                let (mut g, mut low) = (0.0, 0.0);
                if v[0] + v[6] + v[5] > 0.0 {
                    self.fl += (e - self.fl) * 9e-4;
                    let r = 1.0 + self.fl * 16.0;
                    self.s1 += (e - self.s1) * 0.3;
                    self.s2 += (self.s1 - self.s2) * 0.16;
                    let f = self.s1 - self.s2;
                    g += f * (v[0] * 0.23 + v[6] * 0.24) * if r < 0.2 { 0.2 } else { r };
                    self.wd += (e - self.wd) * 0.03;
                    low += self.wd * v[5] * 0.9 * r + f * v[5] * 0.1;
                }
                if v[1] > 0.0 {
                    self.w1 += whistle * (1.0 + self.fl * 0.5) * (e * 0.5 - self.w1 * 0.035 - self.w2);
                    self.w2 += whistle * self.w1;
                    g += self.w1 * v[1] * 0.06;
                }
                if some {
                    for b in &mut self.blips {
                        let f = b.a;
                        if f > 1e-5 {
                            b.p += b.i;
                            b.i *= b.k;
                            b.a = f * b.d;
                            let s = sin(b.p) * f;
                            g += s;
                            low += s * b.g * 0.8;
                        }
                    }
                }
                self.b[0][w] += g;
                self.b[1][w] += g * 0.93;
                self.b[4][w] += g * 0.16 + low;
                self.b[5][w] += g * 0.16 + low;
            }
        }
        let st = 1.0 - exp(-6.2832 * 1100.0 / p);
        let rt = 1.0 - exp(-6.2832 * 3000.0 / p);
        for o in 0..len {
            for (i, (bus, k)) in [(2, st), (3, st), (4, rt), (5, rt)].into_iter().enumerate() {
                self.d[i * 2] += (self.b[bus][o] - self.d[i * 2]) * k;
                self.d[i * 2 + 1] += (self.d[i * 2] - self.d[i * 2 + 1]) * k;
            }
            let mix = [
                self.b[0][o],
                self.b[1][o],
                self.d[1] + self.d[5] + self.b[4][o] * 0.1,
                self.d[3] + self.d[7] + self.b[5][o] * 0.1,
            ];
            for (i, h) in mix.into_iter().enumerate() {
                let b = &mut self.hp[i * 2..i * 2 + 2];
                b[0] = h - b[1] + 0.997 * b[0];
                b[1] = h;
                out[i][o] = soft(b[0]) as f32;
            }
        }
        if !busy {
            self.idle = true;
            self.d = [0.0; 8];
            self.hp = [0.0; 8];
        }
    }
}
