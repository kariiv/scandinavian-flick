//! Makes the land of the two invented roads: their lines and hills come from formulas.
//!
//!     cargo run --release --example made
//!
//! It writes `land.road` into `assets/roads/forest` and `snow`; `cargo run --release --example bundle -- pack`
//! packs them. The game knows nothing of these formulas: it reads the file as it does with every other road.
use flick::jsmath::*;
use flick::render::land::{ring, RING};
use flick::stage::box_blur;
use flick::stage::noise::*;

const SIZE: f64 = 3400.0;
/// Metres between two heights.
const STEP: f64 = 10.0;
const FOREST_SEED: u32 = 11;
#[rustfmt::skip]
const FOREST_GUIDE: [[f64; 2]; 31] = [
    [-1310., 1020.], [-1000., 1100.], [-560., 1130.], [-190., 1010.], [60., 1080.], [330., 860.],
    [120., 610.], [-210., 520.], [-520., 640.], [-820., 470.], [-1130., 380.], [-1190., 60.],
    [-960., -190.], [-1050., -480.], [-740., -640.], [-470., -430.], [-140., -470.], [120., -250.],
    [60., 60.], [330., 190.], [640., 60.], [860., 260.], [1130., 130.], [1190., -170.], [930., -330.],
    [980., -640.], [700., -830.], [360., -700.], [130., -900.], [-260., -930.], [-600., -1090.],
];
#[rustfmt::skip]
const SNOW_VERTS: [[f64; 3]; 55] = [
    [-1010., 1395., 0.], [-840., 1400., 160.], [-690., 1345., 90.], [-560., 1380., 60.], [-420., 1300., 42.],
    [-290., 1335., 55.], [-150., 1255., 60.], [0., 1290., 80.], [120., 1215., 36.], [235., 1240., 45.],
    [395., 1165., 12.], [250., 1085., 70.], [130., 1110., 50.], [10., 1035., 34.], [-110., 1060., 55.],
    [-290., 985., 11.5], [-150., 915., 60.], [-20., 945., 45.], [90., 870., 40.], [200., 885., 45.],
    [360., 795., 12.], [220., 735., 60.], [110., 755., 40.], [0., 680., 32.], [-130., 690., 60.],
    [-275., 610., 12.], [-120., 545., 80.], [20., 560., 60.], [150., 490., 45.], [270., 505., 40.],
    [395., 430., 28.], [420., 300., 70.], [360., 190., 45.], [430., 80., 38.], [395., -40., 60.],
    [290., -130., 45.], [240., -260., 90.], [310., -380., 32.], [250., -480., 40.], [130., -505., 50.],
    [60., -600., 17.], [180., -690., 40.], [330., -700., 55.], [470., -790., 13.], [330., -870., 60.],
    [190., -850., 45.], [70., -930., 34.], [-60., -920., 60.], [-190., -1010., 30.], [-170., -1120., 45.],
    [-290., -1210., 40.], [-430., -1190., 90.], [-560., -1260., 70.], [-720., -1240., 120.], [-900., -1290., 0.],
];


/// Height of the land before the road is cut into it.
fn natural(id: &str, s: f64, t: f64) -> f64 {
    match id {
        "forest" => {
            21.0 * fractal(s * 0.0021 + 3.1, t * 0.0021 + 8.4, 2)
                + 9.0 * gradient(s * 0.0062 + 40.0, t * 0.0062)
                + 3.4 * gradient(s * 0.0155, t * 0.0155 + 9.0)
                + 1.1 * fractal(s * 0.05, t * 0.05, 3)
        }
        _ => {
            let e = s + 110.0 * gradient(s * 0.0013 + 4.0, t * 0.0013 + 2.2);
            let i = t + 110.0 * gradient(s * 0.0013 + 41.0, t * 0.0013 + 17.0);
            let q = t / 1010.0;
            let n = 292.0 / (1.0 + q * q);
            let r = s + 46.0 * gradient(s * 0.0058, t * 0.0058 + 3.3) - 455.0;
            let o = smooth(0.0, 300.0, r)
                * (1.0
                    - smooth(
                        0.5,
                        1.25,
                        (t + 60.0 * gradient(s * 0.004 + 8.0, t * 0.004) - 150.0 - r * 0.1).abs()
                            / (215.0 + 0.45 * r.max(0.0)),
                    ));
            let a = ((e + 20.0).abs() - 380.0 - 0.75 * (t.abs() - 620.0).max(0.0)).max(0.0);
            let l = 330.0 * ((a * a) / (a * a + 560.0 * 560.0)) * (1.15 - 0.4 * clamp01(t.abs() / 1700.0));
            let h = ridged(e * 0.00155 + 9.0, i * 0.00155 + 2.0, 5) - 0.45;
            n + l + h * (34.0 + l * 0.75)
                + 7.0 * gradient(s * 0.009, t * 0.009)
                + 1.9 * fractal(s * 0.03, t * 0.03, 3)
                - o * (150.0 + l * 0.9 + 34.0 * gradient(s * 0.008, t * 0.008) + 60.0 * (h + 0.2))
        }
    }
}

fn wander(s: &[[f64; 2]], seed: u32) -> Vec<[f64; 3]> {
    let mut e = Rng::new(seed);
    let mut i = vec![[s[0][0], s[0][1], 0.0]];
    let mut n = 1.0;
    for r in 0..s.len() - 1 {
        let (o, a) = (s[r], s[r + 1]);
        let l = hypot2(a[0] - o[0], a[1] - o[1]);
        let h = -(a[1] - o[1]) / l;
        let c = (a[0] - o[0]) / l;
        let mut f = 70.0 + e.next() * 60.0;
        if r == 0 {
            f = 190.0;
        }
        while f < l - 62.0 {
            let u = n * (8.0 + 34.0 * pow(e.next(), 1.25));
            n = if e.next() < 0.8 { -n } else { n };
            i.push([
                o[0] + (a[0] - o[0]) * f / l + h * u,
                o[1] + (a[1] - o[1]) * f / l + c * u,
                24.0 + 190.0 * pow(e.next(), 1.5),
            ]);
            f += 70.0 + e.next() * 105.0;
        }
        if r < s.len() - 2 {
            i.push([a[0], a[1], 17.0 + 80.0 * pow(e.next(), 1.35)]);
        }
    }
    let last = s[s.len() - 1];
    i.push([last[0], last[1], 0.0]);
    i
}

struct Path {
    x: Vec<f32>,
    z: Vec<f32>,
    h: Vec<f64>,
}

/// Rounds the corners of a polyline and resamples it every metre.
fn trace(s: &[[f64; 3]]) -> Path {
    use std::f64::consts::PI;
    let mut e: Vec<f64> = Vec::new();
    let (mut i, mut n) = (s[0][0], s[0][1]);
    for u in 1..s.len() {
        let [p, g, m] = s[u];
        let d = hypot2(p - i, g - n);
        let v = atan2(p - i, g - n);
        let (mut x, mut b, mut y) = (0.0, 0.0, 0.0);
        if u < s.len() - 1 {
            let q = s[u + 1];
            let len = hypot2(q[0] - p, q[1] - g);
            let t = atan2(q[0] - p, q[1] - g);
            b = atan2(sin(t - v), cos(t - v));
            let tn = tan(f64::abs(b) / 2.0);
            let k = f64::min(d - 2.0, len * 0.52);
            x = f64::min(m * tn, k);
            y = if tn > 1e-4 { x / tn } else { 1e4 };
        }
        let mut q = 0.0;
        while q < d - x {
            e.push(v);
            q += 0.5;
        }
        let w = b.abs() * y;
        q = 0.0;
        while q < w {
            e.push(v + b * q / w);
            q += 0.5;
        }
        let t = v + b;
        i = p + sin(t) * x;
        n = g + cos(t) * x;
    }
    for u in 1..e.len() {
        while e[u] - e[u - 1] > PI {
            e[u] -= 2.0 * PI;
        }
    }
    for u in 1..e.len() {
        while e[u] - e[u - 1] < -PI {
            e[u] += 2.0 * PI;
        }
    }
    let mut r = e;
    for _ in 0..3 {
        r = box_blur(&r, 9);
    }
    let o = (r.len() - 1) / 2;
    let mut out = Path { x: vec![], z: vec![], h: vec![] };
    let (mut c, mut f) = (s[0][0], s[0][1]);
    for u in 0..o {
        out.x.push(c as f32);
        out.z.push(f as f32);
        out.h.push(r[2 * u]);
        for p in 0..2 {
            c += sin(r[2 * u + p]) * 0.5;
            f += cos(r[2 * u + p]) * 0.5;
        }
    }
    out
}

/// Height of the hills beyond the edge of the map, `out` metres from it.
fn hill(id: &str, x: f64, z: f64, y: usize, out: f64) -> f64 {
    let mut h = natural(id, x, z);
    if id == "snow" {
        let w = ridged(x * 33e-5 + 2.3, z * 33e-5 + 7.7, 6);
        h += smooth(0.0, 1800.0, out) * (w * 1500.0 - 330.0) + smooth(400.0, 5e3, out) * 240.0;
        if y == 0 {
            h -= 3.0;
        }
    } else {
        h += if y == 0 {
            -2.0
        } else {
            11.0 + 5.0 * gradient(x * 0.021, z * 0.021) + 3.0 * gradient(x * 0.06, z * 0.06)
        };
        h += smooth(600.0, 4e3, out) * 46.0 * (0.6 + gradient(x * 0.0011, z * 0.0011));
    }
    h
}

fn main() {
    for id in ["forest", "snow"] {
        let Path { x, z, h } = if id == "forest" { trace(&wander(&FOREST_GUIDE, FOREST_SEED)) } else { trace(&SNOW_VERTS) };
        let mut b = b"ROAD2\0\0\0".to_vec();
        let f = |b: &mut Vec<u8>, v: f64| b.extend((v as f32).to_le_bytes());
        let n = |b: &mut Vec<u8>, v: usize| b.extend((v as u32).to_le_bytes());
        // Two points more on each side, for the curve between them.
        let across = (SIZE / STEP) as usize / 2 * 2 + 10;
        [SIZE, SIZE, STEP, STEP, SIZE, 0.0].iter().for_each(|v| f(&mut b, *v));
        [x.len(), across, across, 0, 0, 0, 0, 0].iter().for_each(|v| n(&mut b, *v));
        x.iter().zip(&z).for_each(|(x, z)| b.extend([x.to_le_bytes(), z.to_le_bytes()].concat()));
        let at = |i: usize| (i as f64 - (across / 2) as f64) * STEP;
        let many = |l: Vec<f64>| flick::pack::shuffle(&l.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect::<Vec<_>>(), 4, 1);
        b.extend(many((0..across * across).map(|k| natural(id, at(k % across), at(k / across))).collect()));
        // Forest everywhere.
        n(&mut b, 2);
        b.extend([1, 0]);
        // No parts; then what is exact: heights and directions along the road, and the hills around.
        n(&mut b, 0);
        x.iter().zip(&z).for_each(|(x, z)| b.extend(natural(id, *x as f64, *z as f64).to_le_bytes()));
        h.iter().for_each(|h| b.extend(h.to_le_bytes()));
        let wide = if id == "snow" { 11e3 } else { 5200.0 };
        f(&mut b, wide);
        let l: Vec<f64> = (0..RING[0] * RING[1])
            .map(|k| {
                let ([x, z], out) = ring([SIZE; 2], wide, k % RING[0], k / RING[0]);
                hill(id, x, z, k / RING[0], out)
            })
            .collect();
        b.extend(many(l));
        std::fs::write(format!("assets/roads/{id}/land.road"), b).unwrap();
        std::fs::write(format!("assets/roads/{id}/things.json"), "[]\n").unwrap();
    }
}
