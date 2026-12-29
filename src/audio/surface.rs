//! Tyres on the ground, stones in the wheel arches, wind and rain.
use super::dsp::{both, one, Bank};
use crate::stage::soil::{blend, pure, Mix};
use libm::{cos, exp, pow, sin};

const TAU: f64 = 6.283185307;

/// Settings of one surface, blended when the ground changes. In order: rumble (gain,
/// frequency), body (gain, frequency, damping), grains (rate, frequency, spread, gain),
/// hiss, sliding (gain, frequency, damping, grains, chatter), top, texture, loose
/// stones, studs, squeak, squeal, wet.
const GROUND: [[f64; 22]; 8] = [
    [0.5, 190., 0.46, 430., 0.9, 9., 1150., 0.55, 0.95, 0., 1.75, 520., 1., 1.9, 0.45, 2200., 5., 0.3, 0., 0., 0., 0.],
    [0.58, 165., 0.62, 350., 1., 13., 950., 0.65, 1.35, 0., 2.2, 410., 1.1, 2.4, 0.55, 2000., 6., 0.6, 0., 0., 0., 0.],
    [0.5, 120., 0.34, 330., 1.1, 5., 700., 0.7, 0.26, 0.1, 0.95, 390., 1.1, 0.65, 0.3, 1900., 5., 0.06, 0., 0., 0., 0.],
    [0.56, 135., 0.46, 360., 0.9, 10., 700., 0.5, 0.85, 0., 1.35, 440., 0.9, 1.5, 0.35, 1600., 4., 0.06, 0.45, 0.5, 0., 0.],
    [0.32, 160., 0.24, 620., 0.8, 4., 1500., 0.4, 0.14, 0.06, 0.8, 900., 0.7, 0.5, 0.2, 2600., 3., 0., 1., 0.1, 0., 0.],
    [0.7, 105., 0.62, 290., 1.2, 9., 460., 0.6, 0.55, 0.06, 1.2, 320., 1.2, 0.9, 0.25, 1400., 5., 0.06, 0., 0.32, 0., 0.],
    [0.44, 170., 0.42, 700., 0.7, 2., 1300., 0.4, 0.08, 0.04, 0.7, 820., 0.6, 0.08, 0.15, 2100., 2., 0.02, 0., 0., 1., 0.],
    [0.52, 130., 0.5, 480., 1.1, 9., 850., 0.7, 0.4, 0.22, 1., 470., 1.1, 0.75, 0.4, 2500., 4., 0.15, 0., 0., 0., 1.],
];

/// The same for sand, mud, clay, turf and stones.
const MIXED: [[f64; 22]; 5] = [
    [0.52, 130., 0.4, 300., 1.2, 14., 1700., 0.8, 0.3, 0.12, 1.5, 340., 1.3, 0.7, 0.2, 2600., 3., 0.05, 0., 0., 0., 0.],
    [0.6, 105., 0.5, 260., 1.2, 7., 520., 0.7, 0.4, 0.03, 1.2, 280., 1.2, 0.8, 0.45, 1300., 5., 0.1, 0., 0.12, 0., 0.35],
    [0.45, 125., 0.38, 380., 1., 5., 700., 0.5, 0.25, 0.03, 1., 420., 1., 0.5, 0.3, 1600., 4., 0.05, 0., 0.2, 0., 0.12],
    GROUND[2],
    [0.6, 170., 0.64, 380., 1., 14., 1100., 0.65, 1.5, 0., 2.2, 440., 1.1, 2.6, 0.55, 2200., 6., 0.8, 0., 0., 0., 0.],
];

/// One wheel, as sent by the game.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tyre {
    pub surf: f32,
    /// What else is in the ground.
    pub mix: Mix,
    pub speed: f32,
    pub slide: f32,
    pub load: f32,
    pub contact: f32,
    /// Speed of the suspension.
    pub travel: f32,
    pub brake: f32,
    pub flat: f32,
    pub omega: f32,
    /// Damage: rubbing, shredded, clicking shaft, knocking strut.
    pub rub: f32,
    pub shred: f32,
    pub click: f32,
    pub knock: f32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct State {
    pub speed: f32,
    pub rain: f32,
    /// Water on the road, 0 to 1.
    pub wet: f32,
    pub inside: f32,
    pub level: f32,
    pub tyres: [Tyre; 4],
}

#[derive(Clone, Default)]
struct Wheel {
    p: [f64; 22],
    v: f64, s: f64, load: f64, con: f64, brake: f64, punct: bool, ph: f64, l1: f64, l2: f64, b1: f64, b2: f64,
    gx: f64, gk: f64, g1: f64, g2: f64, gf: f64, n1: f64, n2: f64, cv: f64, s1: f64, s2: f64, sg1: f64, sg2: f64,
    sgf: f64, st1: f64, st2: f64, stx: f64, stf: f64, ch: f64, cht: f64, cta: f64, wet: f64, wn: f64, q0: f64,
    q1: f64, q2: f64, sqp: f64, sqn: f64, sqa: f64, bl: f64, bl2: f64, brp: f64, flap: f64, fna: f64, om: f64,
    rub: f64, shr: f64, clk: f64, stk: f64, r1: f64, r2: f64, rp: f64, cp: f64, sp2: f64, fs: f64, f1: f64, f2: f64,
}

/// Values worked out once per block for a wheel.
#[derive(Clone, Copy, Default)]
struct Now {
    lo: f64, klo: f64, mid: f64, km: f64, qm: f64, gp: f64, gf: f64, gs: f64, gg: f64, top: f64, hiss: f64,
    sl: f64, ksl: f64, qsl: f64, sgp: f64, sgg: f64, chat: f64, stone: f64, st_a: f64, stud: f64, stg: f64,
    sq: f64, squeal: f64, wet: f64, brk: f64, rub: f64, kr: f64, rw: f64, fa: f64, rag: f64, clk: f64,
}

#[derive(Default)]
struct Patch {
    x: f64,
    a: f64,
    b: f64,
}

pub struct Surface {
    sr: f64,
    seed: i32,
    m: State,
    fresh: bool,
    w: [Wheel; 4],
    arch: [Bank; 2],
    thud: [Bank; 2],
    roof: Bank,
    clonk: [Bank; 2],
    cq: [f64; 2],
    cs: [f64; 2],
    con: bool,
    mw: [[f64; 10]; 2],
    rattle: f64, rt1: f64, rt2: f64, speed: f64, rain: f64, inside: f64, level: f64,
    w_l: [f64; 4],
    w_r: [f64; 4],
    gust: f64, gust2: f64,
    pend: [f64; 8],
    hp: [f64; 12],
    pt: [Patch; 3],
    rh: f64, rh2: f64,
    wt: [f64; 2],
    stone: [f64; 2],
    t: [f64; 2],
}

fn scaled(sr: f64, p: f64, list: &[[f64; 3]]) -> Bank {
    Bank::ringing(sr, &list.iter().map(|[f, t, g]| [f * p, *t, *g]).collect::<Vec<_>>())
}

/// How much louder rain is than in the original game, on the roof and outside.
const LOUD: [f64; 2] = [4.0, 16.0];

impl Surface {
    pub fn new(sr: f64) -> Surface {
        const ARCH: [[f64; 3]; 10] = [
            [182., 0.075, 0.55], [267., 0.06, 0.6], [391., 0.055, 0.8], [548., 0.045, 0.9], [790., 0.04, 1.],
            [1130., 0.035, 1.], [1610., 0.026, 0.8], [2280., 0.02, 0.55], [3150., 0.014, 0.34], [4600., 0.01, 0.16],
        ];
        const THUD: [[f64; 3]; 7] = [
            [47., 0.16, 1.2], [71., 0.15, 1.2], [104., 0.12, 1.], [149., 0.1, 0.8], [221., 0.08, 0.55],
            [333., 0.06, 0.4], [515., 0.05, 0.28],
        ];
        const ROOF: [[f64; 3]; 7] = [
            [320., 0.03, 0.4], [610., 0.028, 0.7], [980., 0.024, 0.9], [1520., 0.018, 1.], [2350., 0.012, 0.9],
            [3700., 0.008, 0.7], [5400., 0.006, 0.5],
        ];
        const CLONK: [[f64; 3]; 6] = [
            [205., 0.06, 0.9], [424., 0.07, 1.], [790., 0.06, 0.9], [1270., 0.05, 0.7], [2150., 0.035, 0.55],
            [3480., 0.02, 0.35],
        ];
        let w = Wheel { p: GROUND[0], ph: 3.0, gk: 0.1, gf: 0.1, sgf: 0.1, stf: 0.3, cta: 1.0, q0: 0.15, ..Wheel::default() };
        Surface {
            sr,
            seed: 987654321,
            m: State::default(),
            fresh: false,
            w: std::array::from_fn(|_| w.clone()),
            arch: [scaled(sr, 1.0, &ARCH), scaled(sr, 1.063, &ARCH)],
            thud: [scaled(sr, 1.0, &THUD), scaled(sr, 1.045, &THUD)],
            roof: scaled(sr, 1.0, &ROOF),
            clonk: [scaled(sr, 1.0, &CLONK), scaled(sr, 1.09, &CLONK)],
            cq: [0.0; 2],
            cs: [0.0; 2],
            con: false,
            mw: [[1.0; 10]; 2],
            rattle: 0.0, rt1: 0.0, rt2: 0.0, speed: 0.0, rain: 0.0, inside: 0.0, level: 0.0,
            w_l: [0.0; 4],
            w_r: [0.0; 4],
            gust: 0.0, gust2: 0.0,
            pend: [0.0; 8],
            hp: [0.0; 12],
            pt: std::array::from_fn(|_| Patch { x: 1.0, a: 0.0, b: 0.0 }),
            rh: 0.0, rh2: 0.0,
            wt: [0.0; 2],
            stone: [0.0; 2],
            t: [0.0; 2],
        }
    }

    pub fn set(&mut self, m: &State) {
        self.m = *m;
        self.fresh = true;
    }

    /// Slowly changing unevenness of the road.
    fn patch(&mut self, i: usize, t: f64) -> f64 {
        let p = &mut self.pt[i];
        p.x += t;
        if p.x >= 1.0 {
            p.x -= p.x.floor();
            p.a = p.b;
            p.b = 2.0 * one(&mut self.seed) - 1.0;
        }
        p.a + (p.b - p.a) * p.x * p.x * (3.0 - 2.0 * p.x)
    }

    fn plan(&mut self, t: f64) -> [Now; 4] {
        let b = self.sr;
        let a = TAU / b;
        let d = 1.0 - exp(-t / (b * 0.022));
        let x = 1.0 - exp(-t / (b * 0.035));
        let m = self.m;
        self.speed += (m.speed as f64 - self.speed) * d;
        self.rain += (m.rain as f64 - self.rain) * d * 0.3;
        let wet = m.wet as f64;
        self.inside += (m.inside as f64 - self.inside) * d;
        self.level += (m.level as f64 - self.level) * d;
        for i in 0..4 {
            let (e, t) = (&mut self.w[i], m.tyres[i]);
            let g = &GROUND[(t.surf as i32).clamp(0, 7) as usize];
            for f in 0..22 {
                let to = if pure(&t.mix) { g[f] } else { blend(&t.mix, g[f], |k| MIXED[k][f]) };
                // Water under the tyres: it hisses, and asphalt does not squeal.
                let to = match f {
                    9 => to + 0.1 * wet,
                    20 => to * (1.0 - 0.85 * wet),
                    21 => f64::max(to, 0.42 * wet),
                    _ => to,
                };
                e.p[f] += (to - e.p[f]) * x;
            }
            e.v += ((t.speed as f64).abs() - e.v) * d;
            e.s += (f64::min(25.0, (t.slide as f64).abs()) - e.s) * d;
            e.load += (f64::min(2.0, t.load as f64) - e.load) * d;
            e.con += (t.contact as f64 - e.con) * f64::min(1.0, d * 2.0);
            e.brake += (t.brake as f64 - e.brake) * d;
            e.punct = t.flat > 0.5;
            e.om = if t.omega != 0.0 { t.omega as f64 } else { e.v * 3.1 }.abs();
            e.rub += (f64::min(1.0, t.rub as f64) - e.rub) * d;
            e.shr += (f64::min(1.0, t.shred as f64) - e.shr) * d;
            e.clk = t.click as f64;
            e.stk = t.knock as f64;
            if e.rub < 0.003 {
                e.rub = 0.0;
            }
            let f = (t.travel as f64).abs();
            e.cv += (f64::min(1.5, f * 2.2) - e.cv) * d;
            if self.fresh {
                if f > 0.3 {
                    self.pend[i] = self.pend[i].max(f64::min(2.4, (f - 0.3) * 0.8));
                }
                if e.stk > 0.03 && f > 0.16 {
                    self.pend[4 + i] = self.pend[4 + i].max(e.stk * f64::min(1.5, 0.2 + (f - 0.16) * 0.75));
                }
            }
        }
        self.fresh = false;
        let s = self.speed.clamp(0.0, 90.0);
        let rt = s * t / b;
        let o = self.patch(0, rt / 24.0);
        let h = [self.patch(1, rt / 3.1), self.patch(2, rt / 3.7)];
        std::array::from_fn(|w| {
            let (e, g) = (&self.w[w], &self.w[w].p);
            let v = f64::min(1.5, e.v / 28.0);
            let r = f64::max(0.0, e.load).sqrt() * e.con * (1.0 - 0.75 * e.shr);
            let f = f64::min(1.3, e.s * e.s / (e.s + 3.0 + 0.1 * e.v) / 6.2);
            let tt = pow(10.0, g[16] * (o * 0.55 + h[w & 1] * 0.45) / 20.0);
            let pt = tt * tt;
            let ot = 1.0 / (1.0 + 0.45 * v);
            let dt = pow(v, 0.9) * ot;
            Now {
                lo: g[0] * dt * r * 1.3 * (0.7 + 0.55 * e.cv) * tt.sqrt(),
                klo: f64::min(0.4, a * g[1] * (0.7 + 0.6 * v)),
                mid: g[2] * pow(v, 1.15) * ot * r * 1.6 * tt,
                km: f64::min(0.6, a * g[3] * (0.75 + 0.5 * v)),
                qm: g[4],
                gp: f64::min(0.06, g[5] * e.v / b),
                gf: a * g[6],
                gs: g[7],
                gg: g[8] * r * (0.25 + 0.75 * v.sqrt()) * ot * 6.0 * pt,
                top: f64::min(0.8, a * g[15] * (1.0 + 0.45 * f64::min(1.0, f))),
                hiss: g[9] * pow(v, 1.4) * r * 0.5,
                sl: g[10] * pow(f, 0.8) * r * 2.6,
                ksl: f64::min(0.7, a * g[11] * (0.8 + 0.45 * f)),
                qsl: g[12],
                sgp: f64::min(0.08, (60.0 + 34.0 * e.s) * g[13] / b * if f > 0.02 { 1.0 } else { 0.0 }),
                sgg: g[13] * f.sqrt() * pow(f, 0.3) * r * 3.2,
                chat: g[14],
                stone: f64::min(
                    0.004,
                    g[17] * (e.v * 0.75 + e.s * 2.6 * if e.v > 0.5 || e.s > 1.5 { 1.0 } else { 0.0 }) * e.con / b * 0.85,
                ),
                st_a: 0.25 + 0.75 * f64::min(1.2, (e.v + e.s) / 24.0),
                stud: f64::min(0.12, g[18] * e.v * 36.0 / b),
                stg: g[18] * r * (0.35 + 0.65 * f64::min(1.0, v + f)) * 0.3,
                sq: g[19] * r * f64::min(1.0, e.s / 2.5) * f64::max(0.0, 1.0 - e.s / 14.0),
                squeal: g[20] * r * ((e.s - 1.2) / 3.0).clamp(0.0, 1.0) * 0.5,
                wet: g[21] * e.con * f64::min(1.6, pow(e.v / 14.0, 1.4)),
                brk: e.brake * f64::min(1.0, e.v / 6.0) * if e.v > 0.3 { 1.0 } else { 0.0 },
                rub: e.rub * f64::min(1.0, e.om / 18.0) * 0.55,
                kr: f64::min(0.5, a * (420.0 + 22.0 * f64::min(60.0, e.om))),
                rw: 1.3 - 1.9 * e.rub,
                fa: if e.shr > 0.9 {
                    0.0
                } else {
                    (1.0 + 0.6 * e.shr) * if e.v < 3.0 { e.v / 3.0 } else { 1.0 } * (0.62 + 0.38 * v)
                },
                rag: if e.shr > 0.15 && e.shr < 0.93 { e.shr } else { 0.0 },
                clk: e.clk * f64::min(1.0, e.om / 5.0) * (0.45 + 0.55 * f64::min(1.0, e.load)),
            }
        })
    }

    /// Fills three stereo pairs: outside the car, through its floor, and air.
    pub fn process(&mut self, out: &mut [&mut [f32]; 6]) {
        let len = out[0].len();
        let b = self.sr;
        let a = TAU / b;
        let x = self.plan(len as f64);
        let s_ = self.speed.clamp(0.0, 90.0);
        let vol = self.level.clamp(0.0, 1.0);
        let wind = pow(f64::min(1.4, s_ / 40.0), 2.1) * 0.36;
        let ki = f64::min(0.25, a * (170.0 + s_ * 13.0));
        let kb = f64::min(0.5, a * (600.0 + s_ * 26.0));
        let kt = a * 2600.0;
        let mut c = self.seed;
        for n in 0..len {
            // Outside, floor, stones and thumps; left and right.
            let (mut o, mut fl, mut st, mut th) = ([0.0f64; 2], [0.0f64; 2], [0.0f64; 2], [0.0f64; 2]);
            for f in 0..4 {
                let (s, m) = (&mut self.w[f], &x[f]);
                let (me, he) = (f & 1, 1 - (f & 1));
                let w = both(&mut c);
                let q = one(&mut c);
                s.l1 += (w - s.l1) * m.klo;
                s.l2 += (s.l1 - s.l2) * m.klo;
                let low = s.l2 * m.lo * 5.5;
                s.b1 += m.km * (2.0 * q - 1.0 - s.b1 * m.qm - s.b2);
                s.b2 += m.km * s.b1;
                let body = s.b1 * m.mid;
                if q < m.gp {
                    let p = q / m.gp;
                    let bt = p * p;
                    s.gx += (0.22 + 2.6 * bt * bt) * if w > 0.0 { 1.0 } else { -1.0 };
                    s.gk = 0.3 - 0.2 * p;
                    s.gf = m.gf * (1.35 - 0.75 * p) * (1.0 - m.gs * 0.5 + m.gs * w.abs());
                }
                let gs = s.gx * s.gk;
                s.gx -= gs;
                s.g1 += s.gf * (gs - s.g1 * 0.8 - s.g2);
                s.g2 += s.gf * s.g1;
                let grain = s.g1 * m.gg;
                let hiss = w * m.hiss;
                s.cht -= 1.0;
                if s.cht <= 0.0 {
                    s.cht = b * (0.016 + 0.07 * q);
                    s.cta = 0.35 + 1.1 * w.abs();
                }
                s.ch += (s.cta - s.ch) * 0.0022;
                let mut hs = 0.0;
                if 1.0 - q < m.sgp {
                    let p = (1.0 - q) / m.sgp;
                    hs = (0.4 + 3.0 * p * p * p) * if w > 0.0 { 1.0 } else { -1.0 };
                    s.sgf = m.ksl * (0.7 + 1.3 * w.abs());
                }
                s.sg1 += s.sgf * (hs - s.sg1 * 0.8 - s.sg2);
                s.sg2 += s.sgf * s.sg1;
                s.s1 += m.ksl * (w - s.s1 * m.qsl - s.s2);
                s.s2 += m.ksl * s.s1;
                let slide = (s.s1 * m.sl + s.sg1 * m.sgg) * (1.0 - m.chat + m.chat * s.ch);
                let mut ct = 0.0;
                if q > 0.5 && (q - 0.5) * 2.0 < m.stud {
                    ct = 0.4 + 1.2 * w.abs();
                    s.stf = 0.2 + 0.14 * w.abs();
                }
                s.stx += (ct - s.stx) * 0.3;
                s.st1 += s.stf * (s.stx * 5.0 - s.st1 * 0.5 - s.st2);
                s.st2 += s.stf * s.st1;
                let stud = s.st1 * m.stg;
                let mut creak = 0.0;
                if m.sq > 0.005 {
                    s.sqp += (38.0 + 70.0 * s.ch) / b;
                    let mut p = 0.0;
                    if s.sqp >= 1.0 {
                        s.sqp -= 1.0;
                        p = 0.6 + 0.8 * w.abs();
                        s.q0 = a * (820.0 + 700.0 * q);
                    }
                    let bt = s.q0;
                    s.q1 += bt * (p - s.q1 * 0.14 - s.q2);
                    s.q2 += bt * s.q1;
                    creak = s.q1 * m.sq * 0.8;
                }
                let mut squeal = 0.0;
                if m.squeal > 0.003 {
                    s.sqn += (w - s.sqn) * 0.01;
                    s.sqa += a * (620.0 + 160.0 * s.ch + 26.0 * f as f64) * (1.0 + s.sqn * 0.5);
                    if s.sqa > TAU {
                        s.sqa -= TAU;
                    }
                    squeal = (sin(s.sqa) + 0.5 * sin(2.0 * s.sqa + 0.5) + 0.28 * sin(3.0 * s.sqa)) * m.squeal * 0.2 * s.ch;
                }
                let mut wet = 0.0;
                if m.wet > 0.004 {
                    s.wet += (w - s.wet) * 0.3;
                    s.wn += (s.wet - s.wn) * 0.03;
                    wet = (s.wet - s.wn) * m.wet * (0.55 + 0.6 * s.ch) * 0.5;
                }
                let mut brake = 0.0;
                if m.brk > 0.01 {
                    s.ph += s.om / b;
                    if s.ph > TAU {
                        s.ph -= TAU;
                    }
                    s.bl += (w - s.bl) * 0.13;
                    s.bl2 += (s.bl - s.bl2) * 0.16;
                    brake = s.bl2 * m.brk * 0.135 * (1.0 + 0.6 * sin(s.ph));
                    if s.v < 7.0 {
                        s.brp += a * (2240.0 + f as f64 * 170.0);
                        if s.brp > TAU {
                            s.brp -= TAU;
                        }
                        brake += (sin(s.brp) + 0.15 * sin(2.0 * s.brp)) * m.brk * 0.013 * (1.0 - s.v / 7.0) * s.ch;
                    }
                }
                if s.punct && s.v > 0.4 {
                    s.flap += s.om / TAU / b;
                    if s.flap >= 1.0 {
                        s.flap -= 1.0;
                        s.fna = f64::min(1.0, m.fa);
                        let p = (0.55 + 0.5 * q) * m.fa;
                        th[me] += p * 3.2;
                        st[me] += p * 1.3;
                    }
                    s.fna *= 1.0 - 26.0 / b;
                } else if s.fna != 0.0 {
                    s.fna *= 1.0 - 60.0 / b;
                    if s.fna < 0.002 {
                        s.fna = 0.0;
                    }
                }
                if m.rag != 0.0 && s.v > 0.4 {
                    s.sp2 += s.om / b * (2.3 + 1.2 * s.ch) / TAU;
                    if s.sp2 >= 1.0 {
                        s.sp2 -= 1.0;
                        if q < 0.8 {
                            let p = m.rag * (0.2 + 1.1 * q * q);
                            s.fs = p;
                            st[me] += p * 1.9;
                            th[me] += p * 0.8;
                        }
                    }
                    s.fs *= 1.0 - 60.0 / b;
                } else {
                    s.fs = 0.0;
                }
                let mut rub = 0.0;
                if m.rub > 0.002 {
                    s.rp += s.om / b;
                    if s.rp > TAU {
                        s.rp -= TAU;
                    }
                    let p = cos(s.rp) + 0.25 * cos(3.0 * s.rp + f as f64) - m.rw + 0.6;
                    if p > 0.0 {
                        s.r1 += (w - s.r1) * m.kr;
                        s.r2 += (s.r1 - s.r2) * m.kr;
                        rub = (s.r1 * 0.7 + s.r2 * 1.5) * f64::min(1.0, p) * m.rub * 5.0;
                    }
                }
                if m.clk > 0.02 {
                    s.cp += s.om / TAU * (2.6 + 0.9 * s.ch) / b;
                    if s.cp >= 1.0 {
                        s.cp -= 1.0;
                        if q < 0.82 {
                            self.cq[me] += m.clk * (0.35 + 0.9 * q) * 1.9;
                            self.con = true;
                        }
                    }
                }
                if self.pend[4 + f] > 0.0 && q < 0.006 {
                    self.cq[me] += self.pend[4 + f] * 1.9;
                    th[me] += self.pend[4 + f] * 0.7;
                    self.pend[4 + f] = 0.0;
                    self.con = true;
                }
                s.f1 += (if s.fna > 0.002 { s.fna * s.fna * w } else { 0.0 } - s.f1) * 0.1;
                s.f2 += (s.f1 - s.f2) * 0.1;
                let flap = if s.fs > 0.002 { s.fs * w * 0.5 * s.con } else { (s.f1 * 8.0 + s.f2 * 6.0) * s.con };
                if q > 0.2 && q - 0.2 < m.stone {
                    let p = (q - 0.2) / m.stone;
                    let bt = (0.16 + 1.15 * p * p * p * p) * m.st_a;
                    let es = 0.5 + 0.5 * w;
                    let mut v = c;
                    for g in &mut self.mw[me] {
                        v = v.wrapping_mul(1103515245).wrapping_add(12345);
                        let k = ((v as u32 >> 12) & 1023) as f64 / 1023.0;
                        *g = 0.12 + 1.6 * k * k;
                    }
                    st[me] += bt;
                    st[he] += bt * 0.25 * es;
                    th[me] += bt * 0.25;
                }
                if self.pend[f] > 0.0 && q < 0.004 {
                    let p = self.pend[f];
                    self.pend[f] = 0.0;
                    th[me] += p;
                    th[he] += p * 0.4;
                    st[me] += p * 0.1;
                    self.rattle = f64::min(1.0, self.rattle + p * 0.4);
                }
                s.n1 += (body + hiss + slide + wet - s.n1) * m.top;
                s.n2 += (s.n1 - s.n2) * m.top;
                let road = s.n2;
                let z = low * 0.95 + road + grain + stud + creak + squeal + brake + flap + rub;
                let u = low * 1.0 + road * 0.42 + grain * 0.3 + stud * 0.28 + creak * 0.5 + squeal * 0.4 + brake * 0.8
                    + flap * 1.2 + rub * 0.75;
                o[me] += z;
                o[he] += z * 0.32;
                fl[me] += u;
                fl[he] += u * 0.45;
            }
            let (mut arch, mut thud) = ([0.0; 2], [0.0; 2]);
            for i in 0..2 {
                self.stone[i] += (st[i] * 0.75 - self.stone[i]) * 0.19;
                let (v, mw) = (self.stone[i], &self.mw[i]);
                arch[i] = self.arch[i].shaped(|k, g| g * mw[k] * v);
            }
            for i in 0..2 {
                self.t[i] += (th[i] * 1.0 - self.t[i]) * 0.025;
                thud[i] = self.thud[i].run(self.t[i]);
            }
            let nn = both(&mut c);
            let u = both(&mut c);
            let mut clonk = [0.0; 2];
            if self.con {
                for i in 0..2 {
                    self.cs[i] += (self.cq[i] - self.cs[i]) * 0.16;
                    self.cq[i] *= 0.8;
                    clonk[i] = self.clonk[i].run(self.cs[i]);
                }
            }
            let mut ht = 0.0;
            if self.rattle > 0.003 {
                self.rattle *= 1.0 - 22.0 / b;
                self.rt1 += 0.42 * (nn * if u > 0.75 { 1.0 } else { 0.0 } - self.rt1 * 0.3 - self.rt2);
                self.rt2 += 0.42 * self.rt1;
                ht = self.rt1 * self.rattle * 0.5;
            }
            let mix = [
                o[0] + arch[0] * 0.16 + thud[0] * 0.25 + clonk[0] * 0.42 + clonk[1] * 0.15,
                o[1] + arch[1] * 0.16 + thud[1] * 0.25 + clonk[1] * 0.42 + clonk[0] * 0.15,
                fl[0] + arch[0] * 0.95 + thud[0] * 1.15 + ht + clonk[0] + clonk[1] * 0.5,
                fl[1] + arch[1] * 0.95 + thud[1] * 1.15 + ht * 0.8 + clonk[1] + clonk[0] * 0.5,
            ];
            for (i, v) in mix.into_iter().enumerate() {
                let j = &mut self.hp[i * 2..i * 2 + 2];
                j[0] = v - j[1] + 0.996 * j[0];
                j[1] = v;
                let q = j[0] * 0.55;
                out[i][n] = (vol * q / (1.0 + 0.28 * q.abs())) as f32;
            }
            self.gust += (nn - self.gust) * 6e-4;
            self.gust2 += (self.gust - self.gust2) * 6e-4;
            let gust = 1.0 + f64::max(-0.6, f64::min(0.9, self.gust2 * 38.0));
            let mut air = [0.0; 2];
            for (i, (w, p, q)) in [(&mut self.w_l, nn, u), (&mut self.w_r, u, nn)].into_iter().enumerate() {
                w[0] += (p - w[0]) * ki;
                w[1] += (w[0] - w[1]) * ki;
                w[2] += (q - w[2]) * kb;
                w[3] += (w[2] - w[3]) * kb * 0.35;
                self.wt[i] += (w[2] - w[3] - self.wt[i]) * kt;
                air[i] = (w[1] * 7.0 + self.wt[i] * 0.75) * wind * gust;
            }
            if self.rain > 0.004 {
                // In a rally car it has to be heard over the engine.
                let loud = LOUD.map(|k| 1.0 + (k - 1.0) * self.m.wet as f64);
                let f = (60.0 + 1500.0 * self.rain) * (1.0 + s_ * 0.02) / b;
                let s = one(&mut c);
                let mut m = 0.0;
                if s < f {
                    let k = s / f;
                    m = (0.2 + 2.2 * k * k * k * k) * (0.5 + 0.5 * self.rain);
                }
                let w = self.roof.shaped(|_, g| g * m * 0.085) * loud[0];
                self.rh += (nn - self.rh) * 0.15;
                self.rh2 += (self.rh - self.rh2) * 0.06;
                let q = (self.rh - self.rh2) * self.rain * 0.3 * loud[1];
                air[0] += w * self.inside * 0.8 + q * (1.0 - 0.75 * self.inside);
                air[1] += w * self.inside * 0.62 + q * (1.0 - 0.75 * self.inside) * 0.9;
            }
            for i in 0..2 {
                let j = &mut self.hp[8 + i * 2..10 + i * 2];
                j[0] = air[i] - j[1] + 0.995 * j[0];
                j[1] = air[i];
                out[4 + i][n] = (vol * j[0]) as f32;
            }
        }
        self.seed = c;
        if self.con {
            let w: f64 = self.cq[0]
                + self.cq[1]
                + self.clonk.iter().flat_map(|b| b.y1.iter().chain(&b.y2)).map(|v| v.abs()).sum::<f64>();
            if w < 1e-5 {
                self.con = false;
            }
        }
    }
}
