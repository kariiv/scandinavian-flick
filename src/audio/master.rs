//! Evens out the loudness of everything and keeps it from clipping.
use libm::{exp, pow};

const THRESHOLD: f64 = 0.16;
const CEILING: f64 = 0.891;

pub struct Master {
    sr: f64,
    bl: Vec<f32>,
    br: Vec<f32>,
    q: Vec<f32>,
    i: usize,
    gs: f64,
    hold: f64,
    cnt: usize,
    rel: f64,
    att: f64,
    hx: [f64; 4],
    rms: f64,
}
impl Master {
    pub fn new(sr: f64) -> Master {
        let n = (sr * 0.004).round() as usize + 1;
        Master {
            sr,
            bl: vec![0.0; n],
            br: vec![0.0; n],
            q: vec![1.0; n],
            i: 0,
            gs: 1.0,
            hold: 1.0,
            cnt: 0,
            rel: 1.0 - exp(-1.0 / (sr * 0.11)),
            att: 1.0 - exp(-1.0 / (sr * 0.0011)),
            hx: [0.0; 4],
            rms: 0.0,
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = self.bl.len();
        let p = 1.0 - exp(-1.0 / (self.sr * 0.12));
        let a = 1.0 - 82.0 / self.sr;
        for (l, r) in l.iter_mut().zip(r) {
            let ok = |v: f32| if (v as f64).abs() < 64.0 { v as f64 } else { 0.0 };
            let (b, m) = (ok(*l), ok(*r));
            let h = &mut self.hx;
            let d = b - h[0] + a * h[1];
            (h[0], h[1]) = (b, d);
            let e = m - h[2] + a * h[3];
            (h[2], h[3]) = (m, e);
            self.rms += ((d * d + e * e) * 0.5 - self.rms) * p;
            let x = self.rms.sqrt();
            let s = if x > THRESHOLD { pow(THRESHOLD / x, 0.45) } else { 1.0 };
            let (b, m) = (d * s, e * s);
            let o = self.i;
            let (ol, or) = (self.bl[o] as f64, self.br[o] as f64);
            (self.bl[o], self.br[o]) = (b as f32, m as f32);
            let z = b.abs().max(m.abs());
            let v = if z > CEILING { CEILING / z } else { 1.0 };
            self.q[o] = v as f32;
            self.i = if o + 1 == n { 0 } else { o + 1 };
            if v < self.hold {
                (self.hold, self.cnt) = (v, n);
            } else if self.cnt == 0 {
                let i = self.q.iter().fold(1.0f64, |i, q| i.min(*q as f64));
                (self.hold, self.cnt) = (i, if i < 1.0 { n >> 2 } else { 64 });
            } else {
                self.cnt -= 1;
            }
            self.gs += (self.hold - self.gs) * if self.hold < self.gs { self.att * 1.6 } else { self.rel };
            *l = (ol * self.gs).clamp(-0.985, 0.985) as f32;
            *r = (or * self.gs).clamp(-0.985, 0.985) as f32;
        }
    }
}
