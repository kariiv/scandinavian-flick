//! Pieces shared by the synths.
use libm::{cos, exp, sin};
use std::f64::consts::PI;

/// Turns the 32-bit noise into -1 to 1, or 0 to 1.
pub const BOTH: f64 = 4.656612873077393e-10;
pub const ONE: f64 = 2.3283064365386963e-10;

#[inline]
pub fn noise(s: &mut i32) -> i32 {
    *s ^= *s << 13;
    *s ^= ((*s as u32) >> 17) as i32;
    *s ^= *s << 5;
    *s
}
#[inline]
pub fn both(s: &mut i32) -> f64 {
    noise(s) as f64 * BOTH
}
#[inline]
pub fn one(s: &mut i32) -> f64 {
    noise(s) as u32 as f64 * ONE
}

/// Resonators in parallel.
#[derive(Default, Clone)]
pub struct Bank {
    pub g: Vec<f64>,
    pub a1: Vec<f64>,
    pub a2: Vec<f64>,
    pub y1: Vec<f64>,
    pub y2: Vec<f64>,
}
impl Bank {
    fn add(&mut self, a1: f64, a2: f64, g: f64) {
        self.a1.push(a1);
        self.a2.push(a2);
        self.g.push(g);
        self.y1.push(0.0);
        self.y2.push(0.0);
    }
    /// From frequency, quality and gain.
    pub fn tuned(sr: f64, list: &[[f64; 3]]) -> Bank {
        let mut b = Bank::default();
        for [f, q, k] in list {
            let w = 2.0 * PI * f.min(sr * 0.45) / sr;
            let c = exp(-w / (2.0 * q));
            b.add(2.0 * c * cos(w), -c * c, k * sin(w) * (1.0 - c) * 2.0);
        }
        b
    }
    /// From frequency, seconds of ringing and gain.
    pub fn ringing(sr: f64, list: &[[f64; 3]]) -> Bank {
        let mut b = Bank::default();
        for [f, t, k] in list {
            let c = exp(-6.9 / (t * sr));
            let w = 2.0 * PI * f.min(sr * 0.45) / sr;
            b.add(2.0 * c * cos(w), -c * c, k * sin(w));
        }
        b
    }
    #[inline]
    pub fn run(&mut self, x: f64) -> f64 {
        self.shaped(|_, g| g * x)
    }
    /// Runs one sample, with the input of each resonator given by its number and gain.
    #[inline]
    pub fn shaped(&mut self, x: impl Fn(usize, f64) -> f64) -> f64 {
        let mut s = 0.0;
        for i in 0..self.g.len() {
            let k = x(i, self.g[i]) + self.a1[i] * self.y1[i] + self.a2[i] * self.y2[i];
            self.y2[i] = self.y1[i];
            self.y1[i] = k;
            s += k;
        }
        s
    }
    pub fn still(&mut self) {
        self.y1.fill(0.0);
        self.y2.fill(0.0);
    }
}
