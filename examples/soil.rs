//! Makes the pictures of sand, mud and clay: cargo run --release --example soil OUT_FOLDER
//! They are then packed with `cwebp -q 88` into assets/ground/forest_8, 9 and 10.
const N: usize = 1024;

fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Noise that repeats after `f` cells, 0 to 1.
fn noise(u: f32, v: f32, f: i32, s: u32) -> f32 {
    let (x, y) = (u * f as f32, v * f as f32);
    let (i, j) = (x.floor(), y.floor());
    let (a, b) = (x - i, y - j);
    let (a, b) = (a * a * (3.0 - 2.0 * a), b * b * (3.0 - 2.0 * b));
    let h = |p: i32, q: i32| hash((i as i32 + p).rem_euclid(f), (j as i32 + q).rem_euclid(f), s);
    (h(0, 0) * (1.0 - a) + h(1, 0) * a) * (1.0 - b) + (h(0, 1) * (1.0 - a) + h(1, 1) * a) * b
}
fn fbm(u: f32, v: f32, f: i32, n: i32, s: u32) -> f32 {
    let (mut sum, mut w, mut all) = (0.0, 0.5, 0.0);
    for k in 0..n {
        sum += w * noise(u, v, f << k, s + k as u32);
        all += w;
        w *= 0.5;
    }
    sum / all
}
/// Distances to the two nearest points, one in each of `f` by `f` cells, and which one is nearest.
fn cells(u: f32, v: f32, f: i32, s: u32) -> (f32, f32, f32) {
    let (x, y) = (u * f as f32, v * f as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut a, mut b, mut id) = (9.0f32, 9.0f32, 0.0);
    for q in -1..=1 {
        for p in -1..=1 {
            let (ci, cj) = ((i + p).rem_euclid(f), (j + q).rem_euclid(f));
            let (px, py) = ((i + p) as f32 + hash(ci, cj, s), (j + q) as f32 + hash(ci, cj, s + 1));
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d < a {
                (b, a, id) = (a, d, hash(ci, cj, s + 2));
            } else if d < b {
                b = d;
            }
        }
    }
    (a, b, id)
}
/// Height and colour.
type Kind = fn(f32, f32) -> (f32, [f32; 3]);

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}
fn sand(u: f32, v: f32) -> (f32, [f32; 3]) {
    let bend = fbm(u, v, 4, 3, 1);
    let soft = fbm(u, v, 6, 5, 7);
    let ripple = 0.5 + 0.5 * ((v * 26.0 + bend * 5.0) * std::f32::consts::TAU).sin();
    let grain = noise(u, v, 512, 21) * 0.6 + noise(u, v, 256, 22) * 0.4;
    let (d, _, id) = cells(u, v, 46, 31);
    let r = 0.05 + 0.3 * (id * 57.0).fract().powi(2);
    let stone = if id > 0.86 { (1.0 - (d / r).powi(2)).max(0.0).sqrt() } else { 0.0 };
    let h = 0.4 * soft + 0.07 * ripple * step(0.35, 0.65, fbm(u, v, 3, 2, 40)) + 0.035 * grain + 0.09 * stone;
    let mut c = mix([0.66, 0.53, 0.37], [0.82, 0.70, 0.52], soft * 1.5 - 0.3);
    c = mix(c, [0.52, 0.42, 0.31], (0.5 - grain) * 0.7);
    c = mix(c, [0.50, 0.46, 0.42], if stone > 0.0 { 0.75 } else { 0.0 });
    (h, c)
}
fn mud(u: f32, v: f32) -> (f32, [f32; 3]) {
    let (wx, wy) = (fbm(u, v, 5, 3, 3) * 0.09, fbm(u, v, 5, 3, 13) * 0.09);
    let big = fbm(u + wx, v + wy, 5, 4, 9);
    let (a, b, id) = cells(u + wx, v + wy, 15, 51);
    let clod = step(0.0, 0.4, b - a) * (0.45 + 0.55 * id);
    let (a2, b2, id2) = cells(u + wy, v + wx, 43, 61);
    let small = step(0.0, 0.5, b2 - a2) * id2;
    let fine = fbm(u, v, 64, 3, 71);
    let h = 0.62 * big + 0.13 * clod * step(0.35, 0.6, big) + 0.05 * small * step(0.3, 0.6, big) + 0.03 * fine;
    let mut c = mix([0.25, 0.18, 0.125], [0.43, 0.33, 0.235], (h - 0.3) * 2.2);
    c = mix(c, [0.36, 0.29, 0.22], fine * 0.35);
    // Straw and bits of leaves.
    let (d, _, i3) = cells(u, v, 60, 81);
    if i3 > 0.94 && d < 0.2 {
        c = mix(c, [0.55, 0.45, 0.28], 0.6);
    }
    (h, c)
}
fn clay(u: f32, v: f32) -> (f32, [f32; 3]) {
    let (wx, wy) = (fbm(u, v, 6, 4, 5) * 0.06, fbm(u, v, 6, 4, 15) * 0.06);
    let big = fbm(u, v, 4, 4, 19);
    let (a, b, id) = cells(u + wx, v + wy, 13, 91);
    let dry = step(0.45, 0.62, fbm(u, v, 3, 3, 95));
    let crack = (1.0 - step(0.0, 0.075, b - a)) * dry;
    let smear = fbm(u * 1.0, v, 8, 2, 101) * 0.5 + noise(u, v, 128, 103) * 0.12;
    let fine = fbm(u, v, 128, 2, 111);
    let h = 0.5 * big + 0.12 * smear + 0.05 * id * dry - 0.12 * crack + 0.02 * fine + 0.1;
    let mut c = mix([0.50, 0.33, 0.215], [0.66, 0.47, 0.33], big * 1.4 - 0.2 + (id - 0.5) * 0.3 * dry);
    c = mix(c, [0.42, 0.28, 0.19], (0.55 - smear) * 0.6);
    c = mix(c, [0.24, 0.16, 0.11], crack * 0.8);
    (h, mix(c, [0.6, 0.45, 0.34], (fine - 0.5) * 0.5))
}
fn main() {
    let to = std::env::args().nth(1).expect("a folder");
    let kinds: [(Kind, f32); 3] = [(sand, 26.0), (mud, 22.0), (clay, 20.0)];
    std::thread::scope(|sc| {
        for (k, (f, steep)) in kinds.into_iter().enumerate() {
            let to = &to;
            sc.spawn(move || {
                let p: Vec<_> = (0..N * N).map(|i| f((i % N) as f32 / N as f32, (i / N) as f32 / N as f32)).collect();
                let (lo, hi) = p.iter().fold((9.0f32, -9.0f32), |m, v| (m.0.min(v.0), m.1.max(v.0)));
                let (mut a, mut n) = (vec![], vec![]);
                for (i, (h, c)) in p.iter().enumerate() {
                    let at = |dx: usize, dy: usize| p[(i / N + dy) % N * N + (i % N + dx) % N].0;
                    let (gx, gy) = ((at(1, 0) - at(N - 1, 0)) * steep, (at(0, 1) - at(0, N - 1)) * steep);
                    let l = 0.5 / (1.0 + gx * gx + gy * gy).sqrt();
                    // Hollows are darker.
                    let dark = 0.82 + 0.3 * (h - lo) / (hi - lo);
                    a.extend(c.map(|v| (v * dark * 255.0).clamp(0.0, 255.0) as u8));
                    n.extend([0.5 - gx * l, 0.5 + gy * l, (h - lo) / (hi - lo)].map(|v| (v * 255.0).clamp(0.0, 255.0) as u8));
                }
                for (name, d) in [("a", a), ("n", n)] {
                    image::save_buffer(format!("{to}/forest_{}_{name}.png", 8 + k), &d, N as u32, N as u32, image::ColorType::Rgb8).unwrap();
                }
            });
        }
    });
}
