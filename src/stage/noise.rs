//! Seeded random numbers and lattice noise.
use crate::jsmath::*;
use std::sync::LazyLock;

pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed)
    }
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(1831565813);
        let t = self.0;
        let mut e = (t ^ (t >> 15)).wrapping_mul(1 | t);
        e = e.wrapping_add((e ^ (e >> 7)).wrapping_mul(61 | e)) ^ e;
        (e ^ (e >> 14)) as f64 / 4294967296.0
    }
    /// Integer in `0..n`.
    pub fn index(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

struct Tables {
    perm: [u8; 512],
    value: [f32; 512],
    gx: [f32; 256],
    gy: [f32; 256],
}

static T: LazyLock<Tables> = LazyLock::new(|| {
    let mut rng = Rng::new(91);
    let mut p: Vec<u8> = (0..=255).collect();
    for e in (1..256usize).rev() {
        let i = (rng.next() * (e + 1) as f64) as usize;
        p.swap(e, i);
    }
    let mut t = Tables { perm: [0; 512], value: [0.0; 512], gx: [0.0; 256], gy: [0.0; 256] };
    for i in 0..512 {
        t.perm[i] = p[i & 255];
        t.value[i] = (t.perm[i] as f64 / 127.5 - 1.0) as f32;
    }
    for i in 0..256 {
        let a = i as f64 / 256.0 * std::f64::consts::PI * 2.0;
        t.gx[i] = (cos(a) * 1.5) as f32;
        t.gy[i] = (sin(a) * 1.5) as f32;
    }
    t
});

#[inline]
fn fade(n: f64) -> f64 {
    n * n * n * (n * (n * 6.0 - 15.0) + 10.0)
}

/// Value noise, about -1..1.
pub fn value(s: f64, t: f64) -> f64 {
    let tb = &*T;
    let (e, i) = (s.floor(), t.floor());
    let (n, r) = (fade(s - e), fade(t - i));
    let (e, i) = (e as i64, i as i64);
    let o = tb.perm[(e & 255) as usize] as usize;
    let a = tb.perm[((e + 1) & 255) as usize] as usize;
    let (l, l1) = ((i & 255) as usize, ((i + 1) & 255) as usize);
    let v = |k: usize| tb.value[k] as f64;
    let (h, c, f, u) = (v(o + l), v(o + l1), v(a + l), v(a + l1));
    let p = h + (f - h) * n;
    let g = c + (u - c) * n;
    p + (g - p) * r
}

/// Gradient noise.
pub fn gradient(s: f64, t: f64) -> f64 {
    let tb = &*T;
    let (e, i) = (s.floor(), t.floor());
    let (n, r) = (s - e, t - i);
    let (o, a) = (fade(n), fade(r));
    let (e, i) = (e as i64, i as i64);
    let l = tb.perm[(e & 255) as usize] as usize;
    let h = tb.perm[((e + 1) & 255) as usize] as usize;
    let (c, f) = ((i & 255) as usize, ((i + 1) & 255) as usize);
    let g = |k: usize, x: f64, y: f64| {
        let q = tb.perm[k] as usize;
        tb.gx[q] as f64 * x + tb.gy[q] as f64 * y
    };
    let d = g(l + c, n, r);
    let v = g(h + c, n - 1.0, r);
    let x = g(l + f, n, r - 1.0);
    let b = g(h + f, n - 1.0, r - 1.0);
    let y = d + (v - d) * o;
    let w = x + (b - x) * o;
    y + (w - y) * a
}

/// Fractal sum of gradient noise.
pub fn fractal(mut s: f64, mut t: f64, octaves: u32) -> f64 {
    let (mut i, mut n) = (0.55, 0.0);
    for _ in 0..octaves {
        n += i * gradient(s, t);
        let o = s * 1.62 + t * 1.18;
        t = -s * 1.18 + t * 1.62 + 7.1;
        s = o + 3.7;
        i *= 0.5;
    }
    n
}

/// Ridged fractal noise, for mountains.
pub fn ridged(mut s: f64, mut t: f64, octaves: u32) -> f64 {
    let (mut i, mut n, mut r) = (0.5, 0.0, 1.0);
    for _ in 0..octaves {
        let mut a = 1.0 - gradient(s, t).abs() * 1.25;
        a = if a < 0.0 { 0.0 } else { a * a * r };
        n += i * a;
        r = clamp01(a * 1.8);
        let l = s * 1.62 + t * 1.18;
        t = -s * 1.18 + t * 1.62 + 7.1;
        s = l + 3.7;
        i *= 0.5;
    }
    n
}

const BUMP: usize = 256;
static BUMPS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let tile = |e: f64, i: f64, n: f64| {
        let (r, o) = (e.floor(), i.floor());
        let (a, l) = (e - r, i - o);
        let a = a * a * (3.0 - 2.0 * a);
        let l = l * l * (3.0 - 2.0 * l);
        let h = |c: f64, f: f64| value((c % n + n) % n + 500.0, (f % n + n) % n + 77.0 + n);
        lerp(
            lerp(h(r, o), h(r + 1.0, o), a),
            lerp(h(r, o + 1.0), h(r + 1.0, o + 1.0), a),
            l,
        )
    };
    let mut s = vec![0.0; BUMP * BUMP];
    for e in 0..BUMP {
        for i in 0..BUMP {
            let (x, y) = (i as f64, e as f64);
            s[e * BUMP + i] = (0.55 * tile(x / 16.0 + 0.5, y / 16.0 + 0.5, 16.0)
                + 0.3 * tile(x / 8.0 + 0.5, y / 8.0 + 0.5, 32.0)
                + 0.15 * tile(x / 4.0 + 0.5, y / 4.0 + 0.5, 64.0)) as f32;
        }
    }
    s
});

/// Small road surface bumps, tiled every 64 m.
pub fn bump(s: f64, t: f64) -> f64 {
    let b = &*BUMPS;
    let (e, i) = (s * 4.0, t * 4.0);
    let (n, r) = (e.floor(), i.floor());
    let (o, a) = (e - n, i - r);
    let (n, r) = (n as i64, r as i64);
    let l = ((r & 255) << 8) as usize;
    let h = (((r + 1) & 255) << 8) as usize;
    let c = (n & 255) as usize;
    let f = ((n + 1) & 255) as usize;
    let v = |k: usize| b[k] as f64;
    (v(l + c) * (1.0 - o) + v(l + f) * o) * (1.0 - a) + (v(h + c) * (1.0 - o) + v(h + f) * o) * a
}
