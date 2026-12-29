//! Colour grading: an AgX-style tone curve with a look per lighting condition,
//! baked into a 3D lookup table over log exposure.
use super::tex::half;

pub const SIZE: u32 = 48;
pub const LO: f64 = -9.5;
pub const HI: f64 = 6.5;
const EV0: f64 = -12.47393;
const EV1: f64 = 4.026069;

type M = [f64; 9];
const INSET: M = [
    0.856627153315983, 0.0951212405381588, 0.0482516061458583, 0.137318972929847, 0.761241990602591,
    0.101439036467562, 0.11189821299995, 0.0767994186031903, 0.811302368396859,
];
const OUTSET: M = [
    1.1271005818144368, -0.11060664309660323, -0.016493938717834573, -0.1413297634984383, 1.157823702216272,
    -0.016493938717834257, -0.14132976349843826, -0.11060664309660294, 1.2519364065950405,
];
const TO_2020: M = [0.6274, 0.3293, 0.0433, 0.0691, 0.9195, 0.0113, 0.0164, 0.088, 0.8956];
const TO_709: M = [1.6605, -0.5876, -0.0728, -0.1246, 1.1329, -0.0083, -0.0182, -0.1006, 1.1187];

fn mul(m: &M, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| m[i * 3] * v[0] + m[i * 3 + 1] * v[1] + m[i * 3 + 2] * v[2])
}
fn lum(v: &[f64; 3]) -> f64 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}
fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Look {
    pub slope: f64,
    pub toe: f64,
    pub shoulder: f64,
    pub sat: f64,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

fn curve(l: &Look) -> impl Fn(f64) -> f64 {
    let i = (-2.47393 - EV0) / (EV1 - EV0);
    let n = 0.18f64.powf(1.0 / 2.2);
    let (s, t, e) = (l.slope, l.toe, l.shoulder);
    let r = |h: f64, c: f64, f: f64, u: f64| ((f * h).powf(-u) * ((f * h / c).powf(u) - 1.0)).powf(-1.0 / u);
    let o = -r(i, n, s, t);
    let a = r(1.0 - i, 1.0 - n, s, e);
    move |h| {
        let (c, f) = if h < i { (o, t) } else { (a, e) };
        let x = s * (h - i) / c;
        c * (x / (1.0 + x.powf(f)).powf(1.0 / f)) + n
    }
}

pub fn table(l: &Look) -> Vec<u16> {
    let f = curve(l);
    let k = SIZE as usize;
    let lv: Vec<f64> =
        (0..k).map(|i| if i == 0 { 0.0 } else { (LO + (HI - LO) * i as f64 / (k - 1) as f64).exp2() }).collect();
    let mut out = Vec::with_capacity(k * k * k * 4);
    for b in 0..k {
        for g in 0..k {
            for r in 0..k {
                let a = mul(&INSET, mul(&TO_2020, [lv[r], lv[g], lv[b]]));
                let a = a.map(|v| f(((v.max(1e-10).log2() - EV0) / (EV1 - EV0)).clamp(0.0, 1.0)));
                let mut a = mul(&TO_709, mul(&OUTSET, a).map(|v| v.max(0.0).powf(2.2)));
                let u = lum(&a);
                let hi = a[0].max(a[1]).max(a[2]);
                let lo = a[0].min(a[1]).min(a[2]);
                let sat = if hi > 1e-6 { (hi - lo.max(0.0)) / hi } else { 0.0 };
                let d =
                    1.0 + (l.sat - 1.0) * (1.0 - 0.55 * smooth(0.55, 0.95, sat)) * (1.0 - 0.7 * smooth(0.55, 1.0, u));
                a = a.map(|v| u + (v - u) * d);
                let u = lum(&a).clamp(0.0, 1.0);
                let lo = a[0].min(a[1]).min(a[2]);
                let hi = a[0].max(a[1]).max(a[2]);
                let mut q: f64 = 1.0;
                if lo < 0.0 {
                    q = q.min(u / (u - lo).max(1e-6));
                }
                if hi > 1.0 {
                    q = q.min((1.0 - u) / (hi - u).max(1e-6));
                }
                let a = a.map(|v| {
                    let c = (u + (v - u) * q).clamp(0.0, 1.0);
                    if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
                });
                let y = lum(&a);
                let w = (1.0 - y) * (1.0 - y) * smooth(0.0, 0.1, y) * 1.5;
                let s = y * y * (1.0 - smooth(0.86, 1.0, y)) * 1.5;
                for c in 0..3 {
                    out.push(half((a[c] + l.lo[c] * w + l.hi[c] * s).clamp(0.0, 1.0) as f32));
                }
                out.push(half(1.0));
            }
        }
    }
    out
}
