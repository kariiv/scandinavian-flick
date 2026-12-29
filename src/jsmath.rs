//! Math with the same results as the JavaScript engine the game was written for.
//! V8 uses fdlibm for the transcendental functions, as does `libm`.
pub use libm::{atan, atan2, cos, exp, pow, sin, tan};

/// `Math.round`: halves go towards positive infinity.
#[inline]
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `Math.sign`: zero for zero, unlike `f64::signum`.
#[inline]
pub fn sign(x: f64) -> f64 {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { x }
}

/// `Math.hypot` as V8 computes it: scaled, with Kahan summation.
pub fn hypot(v: &[f64]) -> f64 {
    let max = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut comp) = (0.0, 0.0);
    for x in v {
        let n = x.abs() / max;
        let summand = n * n - comp;
        let prelim = sum + summand;
        comp = (prelim - sum) - summand;
        sum = prelim;
    }
    sum.sqrt() * max
}

#[inline]
pub fn hypot2(a: f64, b: f64) -> f64 {
    hypot(&[a, b])
}

/// Clamp with the game's comparison order (NaN passes through).
#[inline]
pub fn clamp(s: f64, lo: f64, hi: f64) -> f64 {
    if s < lo { lo } else if s > hi { hi } else { s }
}

#[inline]
pub fn clamp01(s: f64) -> f64 {
    clamp(s, 0.0, 1.0)
}

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Smoothstep from `a` to `b`; `a > b` gives a falling edge.
#[inline]
pub fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let e = clamp01((x - a) / (b - a));
    e * e * (3.0 - 2.0 * e)
}
