//! Makes the buildings in `assets/buildings` and the pictures in `assets/surfaces`: walls, roofs, windows and
//! what they are made of. They lie along x with the front along z, and the floor of each is at 0. The game
//! knows nothing of this; a building made in another program does as well.
use flick::render::glb::Vertex;
use flick::render::tex::Img;
use flick::stage::homes::Body::{self, *};
use serde_json::{json, Value};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

// ---- surfaces: pictures that repeat every so many metres ----
const TILE: f32 = 2.5;
const PX: usize = 512;
#[derive(Clone, Copy)]
enum Tex { Board, Log, Stone, Brick, Wave, Reed, Plaster, Tin, Tile }
/// As their files are called.
const NAMES: [&str; 9] = ["board", "log", "stone", "brick", "wave", "reed", "plaster", "tin", "tile"];
const TEXTURES: [Tex; 9] = [Tex::Board, Tex::Log, Tex::Stone, Tex::Brick, Tex::Wave, Tex::Reed, Tex::Plaster, Tex::Tin, Tex::Tile];

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}
/// Smooth noise that repeats after `p` and `q` cells; `u` and `v` go from 0 to 1.
fn noise(u: f32, v: f32, p: i32, q: i32, seed: u32) -> f32 {
    let (x, y) = (u * p as f32, v * q as f32);
    let (i, j) = (x.floor(), y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (s(x - i), s(y - j));
    let g = |di: i32, dj: i32| hash((i as i32 + di).rem_euclid(p), (j as i32 + dj).rem_euclid(q), seed);
    (g(0, 0) * (1.0 - a) + g(1, 0) * a) * (1.0 - b) + (g(0, 1) * (1.0 - a) + g(1, 1) * a) * b
}
fn cloud(u: f32, v: f32, p: i32, seed: u32) -> f32 {
    (0..4).map(|o| noise(u, v, p << o, p << o, seed + o) * 0.533 / (1 << o) as f32).sum()
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Height in metres and colour of a surface.
fn surface(t: Tex, u: f32, v: f32) -> (f32, [f32; 3]) {
    let grey = |l: f32| [l; 3];
    match t {
        Tex::Board => {
            let (i, f) = ((u * 18.0) as i32, (u * 18.0).fract());
            let gap = step(0.0, 0.05, f) * step(1.0, 0.95, f);
            let grain = noise(u, v, 288, 9, 3) * 0.6 + noise(u, v, 144, 5, 4) * 0.4;
            let worn = cloud(u, v, 5, 5);
            let l = 0.80 + 0.12 * (hash(i, 0, 1) - 0.5) + 0.16 * (grain - 0.5) + 0.22 * (worn - 0.5);
            (gap * 0.014 + grain * 0.0016, grey(l * (0.42 + 0.58 * gap)))
        }
        Tex::Log => {
            let (i, f) = ((v * 10.0) as i32, (v * 10.0).fract());
            let round = (1.0 - (2.0 * f - 1.0).powi(2)).max(0.0).sqrt();
            let grain = noise(u, v, 6, 230, 11) * 0.6 + noise(u, v, 14, 120, 12) * 0.4;
            let crack = step(0.78, 0.86, noise(u, v, 5, 60, 13));
            let l = (0.76 + 0.14 * (hash(i, 7, 2) - 0.5) + 0.22 * (grain - 0.5)) * (1.0 - 0.45 * crack);
            let moss = step(0.42, 0.12, round);
            let c = l * (0.35 + 0.65 * step(0.1, 0.62, round));
            (round * 0.045 - crack * 0.006, [c * (1.0 + 0.10 * moss), c * (1.0 + 0.16 * moss), c])
        }
        Tex::Stone => {
            // Boulders of the fields, the nearest two decide.
            const N: [i32; 2] = [6, 9];
            let (x, y) = (u * N[0] as f32 + 0.8 * (cloud(u, v, 9, 20) - 0.5), v * N[1] as f32 + 0.8 * (cloud(u, v, 9, 24) - 0.5));
            let (i, j) = (x.floor() as i32, y.floor() as i32);
            let (mut a, mut b, mut id) = (9.0f32, 9.0f32, (0, 0));
            for dj in -1..=1 {
                for di in -1..=1 {
                    let k = ((i + di).rem_euclid(N[0]), (j + dj).rem_euclid(N[1]));
                    let px = (i + di) as f32 + 0.2 + 0.6 * hash(k.0, k.1, 21);
                    let py = (j + dj) as f32 + 0.2 + 0.6 * hash(k.0, k.1, 22);
                    let d = (x - px).hypot(y - py);
                    if d < a {
                        (b, a, id) = (a, d, k);
                    } else {
                        b = b.min(d);
                    }
                }
            }
            // Large and small ones, round at their corners, with much mortar between.
            let stone = step(0.10, 0.22, b - a) * step(0.66, 0.54, a + 0.18 * hash(id.0, id.1, 25));
            let speck = noise(u, v, 200, 200, 27) * 0.5 + cloud(u, v, 20, 28) * 0.5;
            let tone = hash(id.0, id.1, 23);
            let base = match (hash(id.0, id.1, 26) * 5.0) as i32 {
                0 => [0.60, 0.51, 0.47],
                1 => [0.50, 0.50, 0.50],
                2 => [0.60, 0.57, 0.52],
                3 => [0.44, 0.42, 0.42],
                _ => [0.57, 0.53, 0.49],
            };
            let k = (0.8 + 0.4 * tone) * (0.72 + 0.56 * speck);
            let mortar = 0.60 + 0.16 * (speck - 0.5);
            let c = std::array::from_fn(|n| (base[n] * k) * stone + mortar * [1.0, 0.98, 0.93][n] * (1.0 - stone));
            (stone * 0.02 + stone * step(0.1, 0.7, b - a) * 0.03 + speck * 0.004, c)
        }
        Tex::Brick => {
            let y = v * 28.0;
            let j = y as i32;
            let x = u * 10.0 + if j % 2 == 0 { 0.5 } else { 0.0 };
            let (f, g) = (x.fract(), y.fract());
            let i = (x as i32).rem_euclid(10);
            let brick = step(0.0, 0.05, f) * step(1.0, 0.95, f) * step(0.0, 0.13, g) * step(1.0, 0.87, g);
            let speck = noise(u, v, 256, 256, 31);
            let stain = cloud(u, v, 4, 32);
            let l = 0.86 + 0.12 * (hash(i, j, 33) - 0.5) + 0.07 * (speck - 0.5) + 0.22 * (stain - 0.5);
            let l = l * brick + 0.62 * (1.0 - brick);
            (brick * 0.008 + speck * 0.001, [l, l * 0.985, l * 0.95])
        }
        Tex::Wave => {
            // Sheets of fibre cement, each over the one below it.
            let wave = 0.5 + 0.5 * (u * 14.0 * TAU).cos();
            let row = (v * 2.0).fract();
            let lap = step(0.985, 1.0, row);
            let old = cloud(u, v, 4, 41);
            let dots = step(0.60, 0.72, noise(u, v, 70, 70, 42) * 0.6 + cloud(u, v, 9, 43) * 0.45);
            let l = (0.62 + 0.24 * (old - 0.5) + 0.10 * (noise(u, v, 180, 180, 44) - 0.5)) * (0.78 + 0.22 * wave) * (1.0 - 0.45 * lap);
            let moss = step(0.56, 0.74, cloud(u, v, 7, 47)) * (1.0 - 0.6 * wave);
            let c = [l + 0.10 * dots, l + 0.10 * dots, l * 0.98 + 0.05 * dots];
            let m = [0.36, 0.38, 0.22];
            (wave * 0.045 + (1.0 - row) * 0.004, std::array::from_fn(|n| c[n] * (1.0 - moss * 0.6) + m[n] * moss * 0.6))
        }
        Tex::Reed => {
            let straw = noise(u, v, 256, 14, 51) * 0.6 + noise(u, v, 128, 22, 52) * 0.4;
            let coat = (v * 7.0 + 0.35 * (cloud(u, v, 8, 53) - 0.5)).fract();
            let old = cloud(u, v, 3, 55);
            let l = (0.52 + 0.42 * (straw - 0.5) + 0.26 * (old - 0.5)) * (0.88 + 0.12 * step(0.0, 0.4, coat));
            let moss = step(0.54, 0.74, cloud(u, v, 5, 58)) * 0.7;
            let c = [l * 1.02, l * 0.95, l * 0.82];
            (straw * 0.02 + (1.0 - coat) * 0.01, std::array::from_fn(|n| c[n] * (1.0 - moss) + [0.34, 0.38, 0.18][n] * moss * (0.6 + straw)))
        }
        Tex::Plaster => {
            let stain = cloud(u, v, 3, 61);
            let run = noise(u, v, 40, 3, 64) * noise(u, v, 90, 4, 65);
            let crack = step(0.018, 0.004, (cloud(u, v, 4, 66) - 0.5).abs()) * step(0.5, 0.62, cloud(u, v, 3, 70));
            let speck = noise(u, v, 230, 230, 68);
            let l = (0.84 + 0.26 * (stain - 0.5) - 0.16 * run + 0.06 * (speck - 0.5)) * (1.0 - 0.45 * crack);
            (speck * 0.0025 + stain * 0.006 - crack * 0.004, [l, l * 0.99, l * 0.96])
        }
        Tex::Tile => {
            // Half pipes of clay, one row over the next, no two alike.
            let (x, y) = (u * 14.0, v * 7.0);
            let (i, f) = (x as i32, x.fract());
            let y = y + 0.12 * hash(i, 3, 81);
            let (j, g) = ((y as i32).rem_euclid(7), y.fract());
            let round = (1.0 - (2.0 * f - 1.0).powi(2)).max(0.0).sqrt();
            let lap = step(0.90, 1.0, g);
            let tone = hash(i, j, 82);
            let old = cloud(u, v, 5, 83);
            let l = (0.70 + 0.34 * (tone - 0.5) + 0.3 * (old - 0.5)) * (0.42 + 0.58 * step(0.1, 0.7, round)) * (1.0 - 0.45 * lap);
            let moss = step(0.58, 0.76, cloud(u, v, 7, 88)) * 0.5;
            let c = [l, l * (0.90 + 0.12 * hash(i, j, 84)), l * (0.85 + 0.2 * hash(i, j, 85))];
            (round * 0.05 + g * 0.014, std::array::from_fn(|n| c[n] * (1.0 - moss) + [0.45, 0.62, 0.5][n] * moss * l))
        }
        Tex::Tin => {
            let f = (u * 5.0).fract();
            let seam = step(0.03, 0.0, (f - 0.5).abs());
            let old = cloud(u, v, 4, 71);
            let rust = step(0.60, 0.78, cloud(u, v, 6, 75) + 0.10 * noise(u, v, 60, 9, 79));
            let l = 0.80 + 0.22 * (old - 0.5) - 0.10 * step(0.06, 0.02, (f - 0.5).abs()) * (1.0 - seam);
            (seam * 0.025 + old * 0.004, [l * (1.0 - 0.15 * rust), l * (1.0 - 0.48 * rust), l * (1.0 - 0.66 * rust)])
        }
    }
}
fn picture(t: Tex) -> [Img; 2] {
    let at: Vec<(f32, [f32; 3])> =
        (0..PX * PX).map(|i| surface(t, ((i % PX) as f32 + 0.5) / PX as f32, ((i / PX) as f32 + 0.5) / PX as f32)).collect();
    let h = |x: usize, y: usize| at[(y % PX) * PX + x % PX].0;
    let metre = PX as f32 / TILE / 2.0;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut n = Vec::with_capacity(at.len() * 4);
    for i in 0..at.len() {
        let (x, y) = (i % PX, i / PX);
        let v = Vec3::new((h(x + PX - 1, y) - h(x + 1, y)) * metre, (h(x, y + 1) - h(x, y + PX - 1)) * metre, 1.0).normalize();
        n.extend([byte(v.x * 0.5 + 0.5), byte(v.y * 0.5 + 0.5), byte(v.z * 0.5 + 0.5), 255]);
    }
    let c = at.iter().flat_map(|a| [byte(a.1[0]), byte(a.1[1]), byte(a.1[2]), 255]).collect();
    [c, n].map(|data| Img { w: PX as u32, h: PX as u32, data })
}

// ---- materials ----
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum M {
    Yellow, Green, Brown, Grey, Old, Log, LogDark, Stone, Brick, RedBrick, Wave, Reed, Plaster, Mint, Tin, RedTin,
    White, Dark, Glass, Film, Wood, Blue, Steel, DoorGreen, DoorBrown,
    FaluRed, WhiteBoard, Cream, Pale, Felt, RedLog, Orange, Lime, Tar,
    Snow, Lit, Candle,
    Clay, Ochre, Rose, Chalk, Shutter, Concrete, Sun, Lauze,
    Dead, Twig, Sage, Agave,
}
type Spec = (Option<Tex>, [f32; 3], f32, f32);
/// Surface, colour, how rough, lacquer.
const MATS: [Spec; 49] = [
    (Some(Tex::Board), [0.80, 0.52, 0.17], 0.8, 0.0),
    (Some(Tex::Board), [0.24, 0.36, 0.22], 0.8, 0.0),
    (Some(Tex::Board), [0.36, 0.13, 0.08], 0.8, 0.0),
    (Some(Tex::Board), [0.58, 0.60, 0.58], 0.8, 0.0),
    (Some(Tex::Board), [0.42, 0.38, 0.33], 0.92, 0.0),
    (Some(Tex::Log), [0.50, 0.42, 0.33], 0.9, 0.0),
    (Some(Tex::Log), [0.30, 0.24, 0.19], 0.9, 0.0),
    (Some(Tex::Stone), [0.92, 0.90, 0.88], 0.88, 0.0),
    (Some(Tex::Brick), [0.80, 0.79, 0.75], 0.9, 0.0),
    (Some(Tex::Brick), [0.52, 0.20, 0.13], 0.9, 0.0),
    (Some(Tex::Wave), [0.72, 0.73, 0.73], 0.88, 0.0),
    (Some(Tex::Reed), [0.80, 0.74, 0.62], 0.95, 0.0),
    (Some(Tex::Plaster), [0.72, 0.70, 0.64], 0.92, 0.0),
    (Some(Tex::Plaster), [0.34, 0.50, 0.42], 0.9, 0.0),
    (Some(Tex::Tin), [0.33, 0.35, 0.36], 0.6, 0.0),
    (Some(Tex::Tin), [0.27, 0.065, 0.045], 0.6, 0.0),
    (None, [0.70, 0.70, 0.67], 0.6, 0.0),
    (None, [0.012, 0.011, 0.010], 0.95, 0.0),
    (None, [0.018, 0.022, 0.026], 0.12, 0.9),
    (None, [0.62, 0.66, 0.66], 0.35, 0.35),
    (None, [0.30, 0.21, 0.12], 0.9, 0.0),
    (None, [0.03, 0.12, 0.42], 0.4, 0.0),
    (None, [0.35, 0.36, 0.37], 0.45, 0.0),
    (Some(Tex::Board), [0.10, 0.22, 0.14], 0.7, 0.0),
    (Some(Tex::Board), [0.26, 0.15, 0.08], 0.75, 0.0),
    // Finland: red ochre, white and light paint, roofing felt, red logs.
    (Some(Tex::Board), [0.36, 0.075, 0.045], 0.9, 0.0),
    (Some(Tex::Board), [0.90, 0.89, 0.85], 0.75, 0.0),
    (Some(Tex::Board), [0.95, 0.72, 0.30], 0.75, 0.0),
    (Some(Tex::Board), [0.55, 0.68, 0.55], 0.75, 0.0),
    (Some(Tex::Tin), [0.085, 0.09, 0.095], 0.7, 0.0),
    (Some(Tex::Log), [0.36, 0.085, 0.05], 0.9, 0.0),
    (None, [0.62, 0.17, 0.02], 0.5, 0.0),
    (None, [0.10, 0.28, 0.12], 0.5, 0.0),
    (None, [0.075, 0.045, 0.028], 0.6, 0.2),
    // Sweden: snow, a lit window, the candles in it.
    (None, [0.84, 0.88, 0.95], 0.92, 0.0),
    (None, [0.95, 0.50, 0.17], 0.4, 0.4),
    (None, [1.0, 0.80, 0.45], 0.5, 0.0),
    // Monte Carlo: clay tiles, plaster in warm colours, blue shutters, concrete, yellow paint, slabs of stone.
    (Some(Tex::Tile), [0.72, 0.36, 0.22], 0.9, 0.0),
    (Some(Tex::Plaster), [0.86, 0.62, 0.30], 0.92, 0.0),
    (Some(Tex::Plaster), [0.82, 0.50, 0.38], 0.92, 0.0),
    (Some(Tex::Plaster), [0.90, 0.84, 0.70], 0.92, 0.0),
    (Some(Tex::Board), [0.20, 0.36, 0.46], 0.75, 0.0),
    (Some(Tex::Plaster), [0.40, 0.40, 0.38], 0.95, 0.0),
    (None, [0.80, 0.52, 0.04], 0.5, 0.0),
    (Some(Tex::Stone), [0.50, 0.50, 0.50], 0.9, 0.0),
    // Spain: dead wood, twigs, dry leaves, agaves.
    (Some(Tex::Board), [0.62, 0.53, 0.43], 0.95, 0.0),
    (None, [0.25, 0.185, 0.12], 0.95, 0.0),
    (None, [0.27, 0.235, 0.12], 0.95, 0.0),
    (None, [0.20, 0.27, 0.20], 0.7, 0.0),
];
/// Light of its own, by surface.
fn shine(m: usize) -> f32 {
    if m == M::Lit as usize { 0.55 } else if m == M::Candle as usize { 2.5 } else { 0.0 }
}

// ---- shapes ----
struct Make {
    m: Mat4,
    /// 0: everything, 1: without small things, 2: only what is seen from far away.
    lod: usize,
    /// Snow on the roofs and lights in some windows.
    winter: bool,
    parts: Vec<(Vec<Vertex>, Vec<u32>)>,
}
fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
impl Make {
    /// A flat piece, its corners against the clock as seen from outside. `down` is the way the picture goes.
    fn face(&mut self, mat: M, p: &[Vec3], down: Vec3, dark: impl Fn(Vec3) -> f32) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        let down = (down - n * down.dot(n)).normalize_or(n.any_orthonormal_vector());
        let right = n.cross(down);
        let (v, i) = &mut self.parts[mat as usize];
        let first = v.len() as u32;
        let nrm = self.m.transform_vector3(n).normalize().to_array();
        v.extend(p.iter().map(|q| Vertex {
            pos: self.m.transform_point3(*q).to_array(),
            nrm,
            uv: [q.dot(right) / TILE, q.dot(down) / TILE],
            col: [(dark(*q).clamp(0.0, 1.0) * 255.0) as u8, 0, 0, 255],
        }));
        i.extend((2..p.len() as u32).flat_map(|k| [first, first + k - 1, first + k]));
    }
    fn on(&mut self, m: Mat4, f: impl FnOnce(&mut Make)) {
        let was = self.m;
        self.m = was * m;
        f(self);
        self.m = was;
    }
    fn cube(&mut self, mat: M, lo: Vec3, hi: Vec3) {
        self.block(mat, lo, hi, 1.0);
    }
    /// A box. Boards run along its longest side.
    fn block(&mut self, mat: M, lo: Vec3, hi: Vec3, light: f32) {
        let d = hi - lo;
        let boards = matches!(MATS[mat as usize].0, Some(Tex::Board | Tex::Tin) | None);
        let long = if !boards || d.y >= d.x.max(d.z) { Vec3::NEG_Y } else if d.x > d.z { Vec3::X } else { Vec3::Z };
        let at = |x: f32, y: f32, z: f32| lo + d * v3(x, y, z);
        let l = |_: Vec3| light;
        self.face(mat, &[at(0., 0., 1.), at(1., 0., 1.), at(1., 1., 1.), at(0., 1., 1.)], long, l);
        self.face(mat, &[at(1., 0., 0.), at(0., 0., 0.), at(0., 1., 0.), at(1., 1., 0.)], long, l);
        self.face(mat, &[at(1., 0., 1.), at(1., 0., 0.), at(1., 1., 0.), at(1., 1., 1.)], long, l);
        self.face(mat, &[at(0., 0., 0.), at(0., 0., 1.), at(0., 1., 1.), at(0., 1., 0.)], long, l);
        self.face(mat, &[at(0., 1., 1.), at(1., 1., 1.), at(1., 1., 0.), at(0., 1., 0.)], long, l);
        self.face(mat, &[at(0., 0., 0.), at(1., 0., 0.), at(1., 0., 1.), at(0., 0., 1.)], long, |_| light * 0.5);
    }
    /// A round post between two points.
    fn pole(&mut self, mat: M, a: Vec3, b: Vec3, r: f32) {
        let n = [7, 5, 4][self.lod];
        let d = (b - a).normalize();
        let x = d.any_orthonormal_vector();
        let y = d.cross(x);
        let at = |k: usize| (x * (k as f32 / n as f32 * TAU).cos() + y * (k as f32 / n as f32 * TAU).sin()) * r;
        for k in 0..n {
            let (p, q) = (at(k), at(k + 1));
            self.face(mat, &[a + p, a + q, b + q, b + p], d, |_| 1.0);
        }
        let end: Vec<Vec3> = (0..n).map(|k| b + at(k)).collect();
        self.face(mat, &end, x, |_| 1.0);
        let end: Vec<Vec3> = (0..n).rev().map(|k| a + at(k)).collect();
        self.face(mat, &end, x, |_| 1.0);
    }
    /// A piece of roof: its underside against the clock as seen from above, and how thick it is.
    fn slab(&mut self, [top, edge, under]: [M; 3], p: &[Vec3], thick: f32) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize() * thick;
        let high: Vec<Vec3> = p.iter().map(|q| *q + n).collect();
        self.face(top, &high, Vec3::NEG_Y, |_| 1.0);
        let low: Vec<Vec3> = p.iter().rev().copied().collect();
        self.face(under, &low, Vec3::NEG_Y, |_| 0.45);
        for i in 0..p.len() {
            let k = (i + 1) % p.len();
            self.face(edge, &[p[i], p[k], high[k], high[i]], p[k] - p[i], |_| 0.9);
        }
    }
    /// Four walls, darker at the ground and under the eaves.
    fn walls(&mut self, mat: M, a: f32, b: f32, low: f32, high: f32) {
        let at = [[-a, b], [a, b], [a, -b], [-a, -b]];
        let rows = if self.lod < 2 { vec![low, low + 0.5, high - 0.55, high] } else { vec![low, high] };
        for i in 0..4 {
            let (p, q) = (at[i], at[(i + 1) % 4]);
            for r in rows.windows(2) {
                let c = [v3(p[0], r[0], p[1]), v3(q[0], r[0], q[1]), v3(q[0], r[1], q[1]), v3(p[0], r[1], p[1])];
                self.face(mat, &c, Vec3::NEG_Y, |v| if v.y < low + 0.1 { 0.7 } else if v.y > high - 0.1 { 0.5 } else { 1.0 });
            }
        }
    }
    fn gables(&mut self, mat: M, a: f32, b: f32, low: f32, high: f32) {
        for s in [1.0, -1.0] {
            let p = [v3(s * a, low, s * b), v3(s * a, low, -s * b), v3(s * a, high, 0.0)];
            self.face(mat, &p, Vec3::NEG_Y, |v| if v.y > high - 0.1 { 0.55 } else { 0.95 });
        }
    }
    /// Two slopes over walls of height `eave`, with the ridge along x.
    fn roof(&mut self, m: [M; 3], [a, b]: [f32; 2], eave: f32, ridge: f32, [ox, oz]: [f32; 2], thick: f32) {
        let (x, z, y) = (a + ox, b + oz, eave - oz * (ridge - eave) / b);
        for s in [1.0, -1.0] {
            self.slab(m, &[v3(-s * x, y, s * z), v3(s * x, y, s * z), v3(s * x, ridge, 0.0), v3(-s * x, ridge, 0.0)], thick);
        }
        if self.winter {
            self.snow(x + 0.02, [y + thick, z + thick * 0.3], ridge + thick, 0.27);
        } else if self.lod < 2 {
            self.cube(m[1], v3(-x, ridge + thick * 0.9, -0.11), v3(x, ridge + thick * 1.45, 0.11));
        }
    }
    /// Snow over both slopes of a roof, round where it hangs over the eaves.
    fn snow(&mut self, x: f32, [y, z]: [f32; 2], ridge: f32, deep: f32) {
        let up = (ridge - y) / z;
        for s in [1.0, -1.0] {
            // From the eave up and over to the ridge.
            let line = [[z, y - 0.02], [z + 0.07, y + deep * 0.45], [z - 0.08, y + 0.08 * up + deep * 0.95], [z * 0.3, ridge - z * 0.3 * up + deep * 1.05], [0.0, ridge + deep * 0.9]];
            for (i, w) in line.windows(2).enumerate() {
                let l = |q: [f32; 2], p: f32| v3(s * p, q[1], s * q[0]);
                self.face(M::Snow, &[l(w[0], -x), l(w[0], x), l(w[1], x), l(w[1], -x)], Vec3::NEG_Y, |_| if i == 0 { 0.8 } else { 1.0 });
            }
            for e in [1.0, -1.0] {
                let mut p = vec![v3(e * x, ridge, 0.0)];
                p.extend(line.iter().map(|q| v3(e * x, q[1], s * q[0])));
                if e * s > 0.0 {
                    p.reverse();
                }
                self.face(M::Snow, &p, Vec3::NEG_Y, |_| 0.85);
            }
        }
    }
    /// The frame of a wall: right, up and out of it.
    fn wall(side: usize, a: f32, b: f32) -> Mat4 {
        let (r, t) = [(0.0, v3(0.0, 0.0, b)), (PI / 2.0, v3(a, 0.0, 0.0)), (PI, v3(0.0, 0.0, -b)), (-PI / 2.0, v3(-a, 0.0, 0.0))][side];
        Mat4::from_rotation_translation(Quat::from_rotation_y(r), t)
    }
    /// A window in the frame of its wall: middle, lower edge, size, panes.
    fn window(&mut self, trim: M, x: f32, y: f32, [w, h]: [f32; 2], [nx, ny]: [usize; 2]) {
        let (l, r, t) = (x - w / 2.0, x + w / 2.0, y + h);
        let up = Vec3::NEG_Y;
        let glass = self.glass(x, y);
        if self.lod == 2 {
            self.face(trim, &[v3(l - 0.1, y - 0.1, 0.02), v3(r + 0.1, y - 0.1, 0.02), v3(r + 0.1, t + 0.1, 0.02), v3(l - 0.1, t + 0.1, 0.02)], up, |_| 1.0);
            self.face(glass, &[v3(l, y, 0.05), v3(r, y, 0.05), v3(r, t, 0.05), v3(l, t, 0.05)], up, |_| 1.0);
            return;
        }
        self.face(glass, &[v3(l, y, 0.012), v3(r, y, 0.012), v3(r, t, 0.012), v3(l, t, 0.012)], up, |_| 0.9);
        self.cube(trim, v3(l - 0.11, y - 0.04, 0.0), v3(l, t, 0.05));
        self.cube(trim, v3(r, y - 0.04, 0.0), v3(r + 0.11, t, 0.05));
        self.cube(trim, v3(l - 0.15, t, 0.0), v3(r + 0.15, t + 0.15, 0.065));
        self.cube(trim, v3(l - 0.15, y - 0.1, 0.0), v3(r + 0.15, y, 0.1));
        if self.winter {
            self.cube(M::Snow, v3(l - 0.13, y, 0.03), v3(r + 0.13, y + 0.06, 0.11));
        }
        if self.lod == 0 && glass == M::Lit && (0.75..1.3).contains(&w) {
            // Seven candles of Advent on their arch.
            for i in -3..=3i32 {
                let c = x + i as f32 * 0.075;
                let top = y + 0.36 - 0.05 * i.abs() as f32;
                for (m, w, low, high) in [(M::White, 0.01, y + 0.08, top), (M::Candle, 0.016, top, top + 0.055)] {
                    self.face(m, &[v3(c - w, low, 0.02), v3(c + w, low, 0.02), v3(c + w, high, 0.02), v3(c - w, high, 0.02)], up, |_| 1.0);
                }
            }
        }
        if self.lod == 0 {
            self.cube(trim, v3(l - 0.19, t + 0.15, 0.0), v3(r + 0.19, t + 0.19, 0.12));
            for i in 1..nx {
                let c = l + w * i as f32 / nx as f32;
                self.cube(M::White, v3(c - 0.022, y, 0.0), v3(c + 0.022, t, 0.032));
            }
            for i in 1..ny {
                let c = y + h * i as f32 / ny as f32;
                self.cube(M::White, v3(l, c - 0.018, 0.0), v3(r, c + 0.018, 0.028));
            }
        }
    }
    /// A window between open shutters; some are closed.
    fn shuttered(&mut self, mat: M, x: f32, y: f32) {
        let (w, h) = (0.9, 1.35);
        let p = self.m.transform_point3(v3(x, y, 0.0)) * 10.0;
        if hash(p.x.round() as i32, p.z.round() as i32 + 31 * p.y.round() as i32, 78) < 0.25 {
            self.cube(mat, v3(x - w / 2.0, y, 0.0), v3(x + w / 2.0, y + h, 0.05));
            self.cube(M::Dark, v3(x - 0.012, y, 0.045), v3(x + 0.012, y + h, 0.053));
            return;
        }
        self.window(M::Plaster, x, y, [w, h], [2, 3]);
        for s in [-1.0, 1.0] {
            let c = x + s * (w / 2.0 + 0.36);
            self.cube(mat, v3(c - 0.23, y - 0.03, 0.02), v3(c + 0.23, y + h + 0.03, 0.075));
        }
    }
    /// Somebody is at home behind some of the windows.
    fn glass(&self, x: f32, y: f32) -> M {
        let p = self.m.transform_point3(v3(x, y, 0.0)) * 10.0;
        let lit = self.winter && hash(p.x.round() as i32, p.z.round() as i32 + 31 * p.y.round() as i32, 77) < 0.5;
        if lit { M::Lit } else { M::Glass }
    }
    fn door(&mut self, mat: M, trim: M, x: f32, y: f32, [w, h]: [f32; 2]) {
        let (l, r, t) = (x - w / 2.0, x + w / 2.0, y + h);
        self.cube(mat, v3(l, y, 0.0), v3(r, t, 0.035));
        if self.lod < 2 {
            self.cube(trim, v3(l - 0.11, y, 0.0), v3(l, t, 0.06));
            self.cube(trim, v3(r, y, 0.0), v3(r + 0.11, t, 0.06));
            self.cube(trim, v3(l - 0.15, t, 0.0), v3(r + 0.15, t + 0.14, 0.075));
        }
        if self.lod == 0 && w < 1.3 {
            self.cube(M::Steel, v3(r - 0.13, y + h * 0.46, 0.03), v3(r - 0.05, y + h * 0.5, 0.09));
        }
    }
    /// A pair of large doors with crossed boards.
    fn gate(&mut self, mat: M, x: f32, y: f32, size: [f32; 2]) {
        self.gates(mat, M::Old, x, y, size);
    }
    fn gates(&mut self, mat: M, brace: M, x: f32, y: f32, [w, h]: [f32; 2]) {
        for s in [-1.0, 1.0] {
            let c = x + s * w / 4.0;
            self.cube(mat, v3(c - w / 4.0 + 0.015, y, 0.0), v3(c + w / 4.0 - 0.015, y + h, 0.05));
            if self.lod == 0 {
                for k in [0.12, 0.84] {
                    self.cube(brace, v3(c - w / 4.0 + 0.05, y + h * k, 0.04), v3(c + w / 4.0 - 0.05, y + h * k + 0.13, 0.085));
                }
                let turn = Mat4::from_rotation_translation(Quat::from_rotation_z(s * (h * 0.66).atan2(w / 2.0)), v3(c, y + h * 0.51, 0.06));
                let long = (w / 2.0).hypot(h * 0.66) / 2.0 - 0.12;
                self.on(turn, |s| s.cube(brace, v3(-long, -0.06, -0.02), v3(long, 0.06, 0.02)));
            }
        }
    }
    fn chimney(&mut self, mat: M, x: f32, z: f32, low: f32, high: f32) {
        self.block(mat, v3(x - 0.3, low, z - 0.3), v3(x + 0.3, high, z + 0.3), 0.95);
        if self.lod < 2 {
            self.cube(M::Plaster, v3(x - 0.37, high, z - 0.37), v3(x + 0.37, high + 0.1, z + 0.37));
            self.cube(M::Dark, v3(x - 0.17, high + 0.1, z - 0.17), v3(x + 0.17, high + 0.13, z + 0.17));
        }
    }
    /// Where walls meet: white boards, or the ends of the logs.
    fn corners(&mut self, mat: M, a: f32, b: f32, low: f32, high: f32) {
        if self.lod == 2 {
            return;
        }
        let logs = matches!(mat, M::Log | M::LogDark);
        for (x, z) in [(a, b), (a, -b), (-a, b), (-a, -b)] {
            let (s, t) = (x.signum(), z.signum());
            let mut put = |p: [f32; 2], q: [f32; 2]| {
                let (p, q) = ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])]);
                self.block(mat, v3(p[0], low, p[1]), v3(q[0], high, q[1]), 0.9);
            };
            if logs {
                put([x, z], [x + s * 0.2, z - t * 0.2]);
                put([x, z], [x - s * 0.2, z + t * 0.2]);
            } else {
                put([x + s * 0.03, z + t * 0.03], [x - s * 0.13, z - t * 0.13]);
            }
        }
    }
    fn steps(&mut self, x: f32, y: f32, w: f32) {
        self.cube(M::Plaster, v3(x - w / 2.0, -1.0, 0.0), v3(x + w / 2.0, y - 0.03, 0.6));
        self.cube(M::Plaster, v3(x - w / 2.0, -1.0, 0.6), v3(x + w / 2.0, y - 0.2, 0.95));
        if self.winter {
            self.cube(M::Snow, v3(x - w / 2.0 - 0.02, y - 0.2, 0.62), v3(x + w / 2.0 + 0.02, y - 0.1, 0.98));
        }
    }
    /// A glazed veranda with a small roof of its own, in the frame of the wall.
    fn veranda(&mut self, wall: M, roof: M, x: f32, y: f32) {
        let (w, d) = (1.35, 1.7);
        self.on(Mat4::from_translation(v3(x, 0.0, d / 2.0)), |s| {
            s.walls(M::Plaster, w + 0.04, d / 2.0 + 0.04, -1.5, y);
            s.walls(wall, w, d / 2.0, y, y + 2.25);
            s.on(Mat4::from_rotation_y(PI / 2.0), |s| {
                s.gables(wall, d / 2.0, w, y + 2.25, y + 3.05);
                s.roof([roof, M::White, M::White], [d / 2.0, w], y + 2.25, y + 3.05, [0.3, 0.25], 0.06);
            });
            for side in 0..4 {
                if side == 2 {
                    continue;
                }
                let long = if side == 0 { w } else { d / 2.0 };
                s.on(Make::wall(side, w, d / 2.0), |s| {
                    if side == 1 {
                        s.door(M::DoorBrown, M::White, 0.0, y, [0.85, 2.0]);
                    } else {
                        s.window(M::White, 0.0, y + 0.95, [long * 2.0 - 0.4, 1.05], [if side == 0 { 6 } else { 4 }, 3]);
                    }
                });
            }
        });
    }
}

// ---- the buildings ----
struct House {
    wall: M,
    /// Above the walls, at both ends.
    gable: M,
    trim: M,
    roof: M,
    eave: f32,
    chimneys: &'static [f32],
    veranda: Option<f32>,
    windows: &'static [f32],
    door: Option<f32>,
}
const FLOOR: f32 = 0.4;
impl House {
    fn build(&self, s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
        let logs = matches!(self.wall, M::Log | M::LogDark);
        s.walls(if matches!(self.wall, M::Brick | M::RedBrick | M::WhiteBoard | M::Pale) { M::Plaster } else { M::Stone }, a + 0.05, b + 0.05, -1.6, FLOOR);
        s.walls(self.wall, a, b, FLOOR, self.eave);
        s.gables(self.gable, a, b, self.eave, ridge);
        s.corners(if logs || matches!(self.wall, M::Brick | M::RedBrick) { self.wall } else { M::White }, a, b, FLOOR, self.eave);
        let edge = if logs { M::Old } else { M::White };
        s.roof([self.roof, edge, M::Old], [a, b], self.eave, ridge, [0.45, 0.5], 0.09);
        for x in self.chimneys {
            s.chimney(if self.wall == M::Brick { M::Brick } else { M::RedBrick }, *x, 0.25, ridge - 1.2, ridge + 0.85);
        }
        let y = FLOOR + 0.85;
        s.on(Make::wall(0, a, b), |s| {
            for x in self.windows {
                s.window(self.trim, *x, y, [0.95, 1.3], [2, 3]);
            }
            if let Some(x) = self.veranda {
                s.veranda(self.gable, self.roof, x, FLOOR);
            }
            if let Some(x) = self.door {
                s.door(M::DoorBrown, self.trim, x, FLOOR, [0.95, 2.05]);
                s.steps(x, FLOOR, 1.5);
            }
        });
        s.on(Make::wall(2, a, b), |s| {
            for x in [-a * 0.55, 0.1, a * 0.6] {
                s.window(self.trim, x, y, [0.9, 1.2], [2, 3]);
            }
        });
        for side in [1, 3] {
            s.on(Make::wall(side, a, b), |s| {
                for x in [-b * 0.45, b * 0.45] {
                    s.window(self.trim, x, y, [0.9, 1.3], [2, 3]);
                }
                if ridge - self.eave > 2.4 {
                    s.window(self.trim, 0.0, self.eave + 0.55, [0.8, 1.0], [2, 2]);
                }
            });
        }
    }
}

fn farm(s: &mut Make, [a, b]: [f32; 2], ridge: f32, reed: bool) {
    let eave = 2.5;
    s.walls(M::Stone, a + 0.06, b + 0.06, -1.6, 0.3);
    s.walls(M::LogDark, a, b, 0.3, eave);
    s.corners(M::LogDark, a, b, 0.3, eave);
    if reed {
        // The roof falls to all four sides, steep and thick, down to the height of a man.
        let (rl, oz, thick) = (a - 3.4, 0.75, 0.32);
        let y = eave - oz * (ridge - eave) / b;
        let z = b + oz;
        let x = rl + (ridge - y) * (a - rl) / (ridge - eave);
        let m = [M::Reed, M::Reed, M::Old];
        for q in [1.0, -1.0] {
            s.slab(m, &[v3(-q * x, y, q * z), v3(q * x, y, q * z), v3(q * rl, ridge, 0.0), v3(-q * rl, ridge, 0.0)], thick);
            s.slab(m, &[v3(q * x, y, q * z), v3(q * x, y, -q * z), v3(q * rl, ridge, 0.0)], thick);
        }
        s.cube(M::Reed, v3(-rl - 0.3, ridge - 0.05, -0.28), v3(rl + 0.3, ridge + 0.42, 0.28));
        if s.lod < 2 {
            // Crossed poles hold the ridge down.
            let n = (rl * 2.0 / 0.95) as usize;
            for i in 0..=n {
                let c = -rl + rl * 2.0 * i as f32 / n as f32;
                for q in [1.0, -1.0] {
                    s.pole(M::Old, v3(c + q * 0.05, ridge - 0.42, q * 0.85), v3(c + q * 0.05, ridge + 0.75, -q * 0.22), 0.045);
                }
            }
        }
    } else {
        s.gables(M::Old, a, b, eave, ridge);
        s.roof([M::Wave, M::Old, M::Old], [a, b], eave, ridge, [0.5, 0.65], 0.09);
    }
    s.chimney(M::RedBrick, -a * 0.36, 0.0, ridge - 1.0, ridge + 1.05);
    let trim = if reed { M::Old } else { M::White };
    for side in [0, 2] {
        let q = if side == 0 { 1.0 } else { -1.0 };
        s.on(Make::wall(side, a, b), |s| {
            for x in [-0.84, -0.66, -0.32] {
                s.window(trim, q * x * a, 0.95, [0.8, 0.9], [2, 2]);
            }
            s.gate(M::Old, q * a * 0.36, 0.05, [2.6, 2.05]);
        });
    }
    s.on(Make::wall(0, a, b), |s| {
        s.door(M::DoorBrown, trim, -a * 0.49, 0.3, [0.95, 1.85]);
        s.steps(-a * 0.49, 0.3, 1.4);
    });
}

fn barn(s: &mut Make, [a, b]: [f32; 2], ridge: f32, wall: M) {
    match wall {
        M::Brick => {
            let eave = 3.0;
            s.walls(M::Plaster, a + 0.06, b + 0.06, -1.6, 0.45);
            s.walls(M::Brick, a, b, 0.45, eave);
            s.gables(M::Old, a, b, eave, ridge);
            s.roof([M::Wave, M::Old, M::Old], [a, b], eave, ridge, [0.4, 0.55], 0.08);
            for side in [0, 2] {
                s.on(Make::wall(side, a, b), |s| {
                    let n = (a * 2.0 / 2.6) as i32;
                    for i in 0..n {
                        s.window(M::Plaster, (i as f32 + 0.5) / n as f32 * a * 2.0 - a, 1.45, [1.15, 0.75], [3, 1]);
                    }
                });
            }
            for side in [1, 3] {
                s.on(Make::wall(side, a, b), |s| s.gate(M::DoorGreen, 0.0, 0.05, [2.8, 2.7]));
            }
            // Air for the cows.
            for x in [-0.6, 0.0, 0.6] {
                s.cube(M::Old, v3(x * a - 0.35, ridge - 0.4, -0.35), v3(x * a + 0.35, ridge + 0.8, 0.35));
                s.cube(M::Tin, v3(x * a - 0.5, ridge + 0.8, -0.5), v3(x * a + 0.5, ridge + 0.86, 0.5));
            }
        }
        M::Stone => {
            let eave = 3.2;
            s.walls(M::Stone, a, b, -1.6, eave);
            s.gables(M::Old, a, b, eave, ridge);
            s.roof([M::Wave, M::Old, M::Old], [a, b], eave, ridge, [0.4, 0.55], 0.09);
            for side in [0, 2] {
                s.on(Make::wall(side, a, b), |s| {
                    for x in [-0.72, 0.05, 0.72] {
                        s.window(M::RedBrick, x * a, 1.5, [0.75, 0.75], [2, 2]);
                    }
                    for x in if side == 0 { vec![-0.34, 0.4] } else { vec![0.4] } {
                        // The opening is edged with brick.
                        s.cube(M::RedBrick, v3(x * a - 1.6, -0.4, 0.0), v3(x * a + 1.6, 2.75, 0.03));
                        s.gate(M::DoorBrown, x * a, 0.0, [2.6, 2.5]);
                    }
                });
            }
        }
        _ => {
            let eave = 3.1;
            s.walls(M::Stone, a + 0.05, b + 0.05, -1.6, 0.35);
            s.walls(M::Old, a, b, 0.35, eave);
            s.gables(M::Old, a, b, eave, ridge);
            s.roof([M::Tin, M::Old, M::Old], [a, b], eave, ridge, [0.4, 0.5], 0.05);
            s.on(Make::wall(0, a, b), |s| {
                s.gate(M::Old, 0.8, 0.1, [3.0, 2.7]);
                s.door(M::Old, M::Old, -a * 0.6, 0.35, [0.95, 1.9]);
            });
            for side in [1, 3] {
                s.on(Make::wall(side, a, b), |s| s.gate(M::Old, 0.0, eave + 0.1, [1.3, 1.3]));
            }
        }
    }
}

fn granary(s: &mut Make, [a, b]: [f32; 2], ridge: f32, [logs, boards, roof]: [M; 3]) {
    let (eave, floor, back) = (2.55, 0.5, 0.95);
    // It stands on stones, so that no mouse gets in, and has a gallery in front.
    for x in [-1.0, -0.33, 0.33, 1.0] {
        for z in [-1.0, 0.95] {
            s.block(M::Stone, v3(x * (a - 0.3) - 0.3, -1.4, z * (b - 0.3) - 0.3), v3(x * (a - 0.3) + 0.3, floor - 0.15, z * (b - 0.3) + 0.3), 0.8);
        }
    }
    s.cube(M::Old, v3(-a, floor - 0.15, -b), v3(a, floor, b));
    s.on(Mat4::from_translation(v3(0.0, 0.0, -back / 2.0)), |s| {
        s.walls(logs, a, b - back / 2.0, floor, eave);
        s.corners(logs, a - 0.05, b - back / 2.0, floor, eave);
        s.on(Make::wall(0, a, b - back / 2.0), |s| {
            for x in [-0.5, 0.5] {
                s.door(M::DoorBrown, M::Old, x * a, floor + 0.1, [1.0, 1.7]);
            }
        });
    });
    for x in [-1.0, -0.34, 0.34, 1.0] {
        s.cube(M::Old, v3(x * (a - 0.1) - 0.08, floor, b - 0.18), v3(x * (a - 0.1) + 0.08, eave, b - 0.02));
    }
    s.gables(boards, a, b, eave, ridge);
    s.cube(M::Old, v3(-a, eave - 0.18, b - 0.2), v3(a, eave, b));
    s.roof([roof, M::Old, M::Old], [a, b], eave, ridge, [0.35, 0.35], 0.07);
}

fn ruin(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let wall = |s: &mut Make, from: Vec3, to: Vec3, seed: u32, gaps: &[(f32, f32, f32)]| {
        let d = to - from;
        let n = (d.length() / if s.lod == 0 { 0.55 } else { 1.1 }).round() as i32;
        let turn = Mat4::from_rotation_translation(Quat::from_rotation_y((-d.z).atan2(d.x)), from);
        s.on(turn, |s| {
            for i in 0..n {
                let (p, q) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                let mid = (p + q) / 2.0;
                // Highest at the corners, where the walls hold each other.
                let top = 0.9 + 1.2 * (2.0 * mid - 1.0).abs().powf(2.0) + 0.8 * noise(mid, 0.0, (n / 2).max(2), 1, seed) + 0.14 * hash(i, 1, seed);
                let gap = gaps.iter().find(|g| mid > g.0 && mid < g.1).map(|g| g.2);
                let l = d.length();
                s.block(M::Stone, v3(p * l, -1.4, -0.28), v3(q * l, gap.unwrap_or(top).min(top), 0.28), 0.92);
            }
        });
    };
    let (p, q) = (a - 0.3, b - 0.3);
    wall(s, v3(-p, 0.0, q), v3(p, 0.0, q), 5, &[(0.42, 0.58, 0.05), (0.14, 0.24, 0.9), (0.76, 0.86, 0.9)]);
    wall(s, v3(p, 0.0, q), v3(p, 0.0, -q), 6, &[(0.42, 0.58, 0.95)]);
    wall(s, v3(p, 0.0, -q), v3(-p, 0.0, -q), 7, &[(0.2, 0.3, 0.9), (0.62, 0.72, 0.9)]);
    wall(s, v3(-p, 0.0, -q), v3(-p, 0.0, q), 8, &[]);
    // The chimney outlives the house.
    s.block(M::RedBrick, v3(-1.75, -1.0, -0.65), v3(-0.35, 1.5, 0.65), 0.85);
    s.block(M::RedBrick, v3(-1.4, 1.5, -0.35), v3(-0.7, high, 0.35), 0.95);
    for (x, z, turn, lift, long) in [(1.6, 0.4, 0.5, 0.30, 3.2), (2.6, -0.8, -0.4, 0.22, 2.7), (-3.2, 0.6, 1.2, 0.35, 2.4), (0.8, 1.6, 0.1, 0.12, 2.9)] {
        let m = Mat4::from_rotation_translation(Quat::from_rotation_y(turn) * Quat::from_rotation_z(lift), v3(x, 0.45, z));
        s.on(m, |s| s.cube(M::Old, v3(-long, -0.09, -0.09), v3(long * 0.6, 0.09, 0.09)));
    }
    if s.lod == 0 {
        for i in 0..38 {
            let h = |k: u32| hash(i, 3, 80 + k);
            let r = 0.12 + 0.22 * h(2);
            let m = Mat4::from_rotation_translation(Quat::from_euler(glam::EulerRot::YXZ, h(3) * 6.0, h(4), h(5)), v3((h(0) * 2.0 - 1.0) * (a - 0.8), 0.05, (h(1) * 2.0 - 1.0) * (b - 0.8)));
            s.on(m, |s| s.block(if i % 5 == 0 { M::RedBrick } else { M::Stone }, v3(-r, -r * 0.7, -r), v3(r, r * 0.7, r), 0.8));
        }
    }
}

fn bus_stop(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    s.cube(M::Plaster, v3(-a - 0.1, -1.2, -b - 0.1), v3(a + 0.1, 0.08, b + 0.35));
    let mut wall = |lo: Vec3, hi: Vec3| {
        // Painted up to the waist, as they all were.
        let y = 1.05;
        s.block(M::Mint, lo, v3(hi.x, y, hi.z), 0.85);
        s.block(M::Plaster, v3(lo.x, y, lo.z), hi, 0.85);
    };
    let t = high - 0.25;
    wall(v3(-a, 0.0, -b), v3(a, t, -b + 0.14));
    wall(v3(-a, 0.0, -b + 0.14), v3(-a + 0.14, t, b));
    wall(v3(a - 0.14, 0.0, -b + 0.14), v3(a, t, b));
    let y = t;
    s.slab([M::Plaster; 3], &[v3(-a - 0.2, y, b + 0.45), v3(a + 0.2, y, b + 0.45), v3(a + 0.2, y - 0.06, -b - 0.15), v3(-a - 0.2, y - 0.06, -b - 0.15)], 0.15);
    for z in [0.0, 0.16] {
        s.cube(M::DoorBrown, v3(-a + 0.3, 0.45, -b + 0.2 + z), v3(a - 0.3, 0.49, -b + 0.33 + z));
    }
    for x in [-a * 0.6, a * 0.6] {
        s.cube(M::Plaster, v3(x - 0.09, 0.05, -b + 0.18), v3(x + 0.09, 0.45, -b + 0.5));
    }
    // The sign: a white bus on blue.
    let x = a + 0.75;
    s.pole(M::Steel, v3(x, -0.8, b + 0.2), v3(x, 2.75, b + 0.2), 0.035);
    s.on(Mat4::from_rotation_translation(Quat::from_rotation_y(PI / 2.0), v3(x, 2.35, b + 0.2)), |s| {
        s.cube(M::Blue, v3(-0.3, -0.4, -0.05), v3(0.3, 0.4, 0.05));
        if s.lod < 2 {
            for q in [0.052, -0.052] {
                let z = |d: f32| (q * d).min(q) ..(q * d).max(q);
                let mut put = |m: M, x0: f32, y0: f32, x1: f32, y1: f32, d: f32| s.cube(m, v3(x0, y0, z(d).start), v3(x1, y1, z(d).end));
                put(M::White, -0.23, -0.27, 0.23, 0.27, 1.05);
                put(M::Dark, -0.18, -0.13, 0.18, 0.14, 1.12);
                put(M::White, -0.14, 0.0, 0.14, 0.10, 1.18);
                put(M::Dark, -0.15, -0.18, -0.07, -0.13, 1.12);
                put(M::Dark, 0.07, -0.18, 0.15, -0.13, 1.12);
            }
        }
    });
}

/// The ring of logs around a well; one looks down into the dark.
fn ring(s: &mut Make, r: f32, high: f32) {
    let t = 0.13;
    s.block(M::Log, v3(-r, -0.7, r - t), v3(r, high, r), 0.95);
    s.block(M::Log, v3(-r, -0.7, -r), v3(r, high, -r + t), 0.95);
    s.block(M::Log, v3(-r, -0.7, -r + t), v3(-r + t, high, r - t), 0.95);
    s.block(M::Log, v3(r - t, -0.7, -r + t), v3(r, high, r - t), 0.95);
    s.corners(M::Log, r, r, -0.7, high - 0.08);
    s.cube(M::Dark, v3(-r + t, 0.0, -r + t), v3(r - t, high - 0.45, r - t));
}
fn bucket(s: &mut Make, at: Vec3) {
    s.pole(M::Steel, at, at + Vec3::Y * 0.3, 0.14);
}
fn well_shed(s: &mut Make, high: f32) {
    ring(s, 0.6, 0.85);
    for x in [-0.55, 0.55] {
        s.cube(M::Old, v3(x - 0.06, 0.7, -0.06), v3(x + 0.06, high - 0.35, 0.06));
    }
    s.pole(M::Wood, v3(-0.75, 1.3, 0.0), v3(0.75, 1.3, 0.0), 0.1);
    s.cube(M::Steel, v3(0.75, 1.27, -0.02), v3(0.79, 1.58, 0.02));
    s.cube(M::Steel, v3(0.75, 1.54, -0.02), v3(0.98, 1.58, 0.02));
    s.gables(M::Old, 0.66, 0.62, high - 0.55, high - 0.05);
    s.roof([M::Old, M::Old, M::Old], [0.66, 0.62], high - 0.55, high - 0.05, [0.22, 0.25], 0.04);
    if s.lod == 0 {
        s.pole(M::Dark, v3(0.0, 0.95, 0.0), v3(0.0, 1.3, 0.0), 0.012);
        bucket(s, v3(0.3, 0.85, 0.52));
    }
}
/// A long pole on a forked post, heavy at its foot, lifts the bucket.
fn well_pole(s: &mut Make) {
    ring(s, 0.6, 0.85);
    let (post, top) = (v3(2.9, 0.0, 0.0), 3.5);
    s.pole(M::Old, post - Vec3::Y, post + Vec3::Y * (top - 0.5), 0.13);
    for q in [-1.0, 1.0] {
        s.pole(M::Old, post + v3(0.0, top - 0.75, 0.0), post + v3(0.0, top + 0.35, q * 0.3), 0.08);
    }
    let pivot = post + Vec3::Y * top;
    let tip = v3(0.0, 6.2, 0.0);
    let dir = (pivot - tip).normalize();
    let foot = pivot + dir * 3.0;
    s.pole(M::Old, tip, pivot, 0.075);
    s.pole(M::Old, pivot, foot, 0.12);
    s.cube(M::Stone, foot - v3(0.28, 0.2, 0.28), foot + v3(0.2, 0.25, 0.28));
    s.pole(M::Old, v3(0.0, 1.35, 0.0), tip, 0.025);
    bucket(s, v3(0.0, 1.05, 0.0));
}

fn wood_pile(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let top = high - 0.25;
    s.block(M::Wood, v3(-a + 0.05, 0.1, -b + 0.03), v3(a - 0.05, top - 0.03, b - 0.03), 0.4);
    if s.lod == 0 {
        let r = 0.075;
        let (nx, ny) = (((a - 0.08) / r) as i32, ((top - 0.15) / (r * 1.75)) as i32);
        for j in 0..ny {
            for i in 0..nx - (j & 1) {
                let x = -a + 0.08 + r * (2 * i + 1 + (j & 1)) as f32;
                let y = 0.17 + r * 1.75 * j as f32;
                let k = r * (0.8 + 0.25 * hash(i, j, 90));
                for z in [1.0, -1.0] {
                    let f = b * z * (0.93 + 0.1 * hash(i, j, 91));
                    let p: Vec<Vec3> = (0..6).map(|c| c as f32 / 6.0 * TAU * z).map(|c| v3(x + k * c.cos(), y + k * c.sin(), f)).collect();
                    let l = 0.6 + 0.4 * hash(i, j, 92);
                    self::Make::face(s, if hash(i, j, 93) < 0.6 { M::Yellow } else { M::Old }, &p, Vec3::X, |_| l);
                }
            }
        }
    }
    for x in [-a, a] {
        s.cube(M::Old, v3(x - 0.05, -0.6, -0.06), v3(x + 0.05, top + 0.1, 0.06));
    }
    s.slab([M::Wave, M::Old, M::Old], &[v3(-a - 0.2, top, b + 0.15), v3(a + 0.2, top, b + 0.15), v3(a + 0.2, top + 0.14, -b - 0.12), v3(-a - 0.2, top + 0.14, -b - 0.12)], 0.05);
    if s.winter {
        s.slab([M::Snow; 3], &[v3(-a - 0.18, top + 0.05, b + 0.13), v3(a + 0.18, top + 0.05, b + 0.13), v3(a + 0.18, top + 0.19, -b - 0.1), v3(-a - 0.18, top + 0.19, -b - 0.1)], 0.2);
    }
}

/// Film over hoops.
fn greenhouse(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let n = [10, 6, 4][s.lod];
    let at = |k: usize| {
        let c = PI * k as f32 / n as f32;
        (b * c.cos(), 0.7 + (high - 0.7) * c.sin())
    };
    let mut side = vec![(b, -0.5)];
    side.extend((0..=n).map(at));
    side.push((-b, -0.5));
    for w in side.windows(2) {
        let ((z, y), (p, q)) = (w[0], w[1]);
        s.face(M::Film, &[v3(-a, y, z), v3(a, y, z), v3(a, q, p), v3(-a, q, p)], Vec3::NEG_Y, |v| 0.7 + 0.3 * step(0.0, 1.0, v.y));
    }
    for q in [1.0, -1.0] {
        let mut p: Vec<Vec3> = side.iter().map(|k| v3(q * a, k.1, k.0)).collect();
        if q < 0.0 {
            p.reverse();
        }
        p.reverse();
        s.face(M::Film, &p, Vec3::NEG_Y, |_| 0.85);
        s.on(Make::wall(if q > 0.0 { 1 } else { 3 }, a, b), |s| s.door(M::Film, M::Wood, 0.0, 0.0, [0.8, 1.75]));
    }
    if s.lod < 2 {
        for i in 0..=5 {
            let x = -a + a * 2.0 * i as f32 / 5.0;
            for w in side.windows(2) {
                let k = 1.012;
                s.pole(M::Wood, v3(x, w[0].1 * k, w[0].0 * k), v3(x, w[1].1 * k, w[1].0 * k), 0.022);
            }
        }
    }
}

// ---- Finland ----
/// The cowshed of brick below, the hay above it behind red boards.
fn barn_large(s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
    let (low, eave) = (2.7, 4.7);
    s.walls(M::Plaster, a + 0.02, b + 0.02, -1.6, 0.4);
    s.walls(M::RedBrick, a, b, 0.4, low);
    s.walls(M::FaluRed, a + 0.05, b + 0.05, low, eave);
    s.gables(M::FaluRed, a + 0.05, b + 0.05, eave, ridge);
    s.corners(M::WhiteBoard, a + 0.05, b + 0.05, low, eave);
    s.roof([M::Tin, M::WhiteBoard, M::Old], [a, b], eave, ridge, [0.45, 0.55], 0.06);
    for side in [0, 2] {
        s.on(Make::wall(side, a, b), |s| {
            for i in 0..7 {
                let x = (i as f32 - 3.0) * a * 0.27;
                if side == 0 && i == 3 {
                    s.gates(M::DoorBrown, M::White, x, 0.05, [2.5, 2.4]);
                } else {
                    s.window(M::White, x, 1.35, [1.2, 0.75], [3, 1]);
                }
            }
        });
    }
    for side in [1, 3] {
        s.on(Make::wall(side, a + 0.05, b), |s| {
            s.gates(M::FaluRed, M::White, 0.0, low + 0.1, [2.8, 2.6]);
            s.door(M::DoorBrown, M::White, -b * 0.6, 0.4, [1.0, 2.0]);
            s.window(M::White, 0.0, eave + 1.5, [0.9, 0.9], [2, 2]);
        });
    }
}
/// Grey logs with gaps, wider at the top, so that rain drips off clear of the hay.
fn barn_hay(s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
    let (lean, eave) = (0.35, 2.7);
    let (p, q) = (a - lean, b - lean);
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            s.block(M::Stone, v3(x * p - 0.3, -1.2, z * q - 0.3), v3(x * p + 0.3, 0.22, z * q + 0.3), 0.8);
        }
    }
    let foot = [[-p, q], [p, q], [p, -q], [-p, -q]];
    let top = [[-a, b], [a, b], [a, -b], [-a, -b]];
    for i in 0..4 {
        let k = (i + 1) % 4;
        let c = [v3(foot[i][0], 0.2, foot[i][1]), v3(foot[k][0], 0.2, foot[k][1]), v3(top[k][0], eave, top[k][1]), v3(top[i][0], eave, top[i][1])];
        s.face(M::Log, &c, Vec3::NEG_Y, |v| if v.y > 1.0 { 0.65 } else { 0.8 });
        if s.lod < 2 {
            // The ends of the logs, along the leaning corner.
            let (u, w) = (v3(foot[i][0], 0.2, foot[i][1]), v3(top[i][0], eave, top[i][1]));
            let n = if s.lod == 0 { 10 } else { 5 };
            for j in 0..n {
                let c = u.lerp(w, (j as f32 + 0.5) / n as f32);
                let r = 0.24;
                s.block(M::Log, c - v3(r, 0.09, 0.09), c + v3(r, 0.09, 0.09), 0.8);
                s.block(M::Log, c - v3(0.09, 0.09, r), c + v3(0.09, 0.09, r), 0.8);
            }
        }
    }
    // The opening, half closed with poles, hay behind them.
    let tilt = Mat4::from_rotation_translation(Quat::from_rotation_x((lean / (eave - 0.2)).atan()), v3(0.0, 0.2, q + 0.02));
    s.on(tilt, |s| {
        s.cube(M::Dark, v3(-0.75, 0.1, -0.02), v3(0.75, 2.05, 0.01));
        s.cube(M::Yellow, v3(-0.74, 0.1, 0.0), v3(0.74, 0.8, 0.03));
        for y in [0.35, 0.75, 1.15] {
            s.cube(M::Old, v3(-0.95, y, 0.03), v3(0.95, y + 0.1, 0.1));
        }
    });
    s.gables(M::Old, a, b, eave, ridge);
    s.roof([M::Old, M::Old, M::Old], [a, b], eave, ridge, [0.45, 0.5], 0.07);
}
/// Beside a lake: two rooms and a porch that looks at the water.
fn sauna(s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
    let (eave, floor, back) = (2.45, 0.35, 1.3);
    s.walls(M::Stone, a - 0.1, b - 0.1, -1.6, floor - 0.12);
    s.cube(M::Old, v3(-a, floor - 0.14, -b), v3(a, floor, b));
    s.on(Mat4::from_translation(v3(0.0, 0.0, -back / 2.0)), |s| {
        let q = b - back / 2.0;
        s.walls(M::RedLog, a - 0.1, q, floor, eave);
        s.corners(M::RedLog, a - 0.1, q, floor, eave);
        s.on(Make::wall(0, a - 0.1, q), |s| {
            s.door(M::DoorBrown, M::White, -a * 0.5, floor, [0.85, 1.8]);
            s.window(M::White, a * 0.42, 1.15, [1.1, 0.75], [2, 1]);
        });
        for side in [1, 3] {
            s.on(Make::wall(side, a - 0.1, q), |s| s.window(M::White, 0.0, 1.3, [0.55, 0.55], [2, 2]));
        }
        s.cube(M::Old, v3(0.2, floor + 0.42, q + 0.12), v3(a - 0.35, floor + 0.47, q + 0.5));
    });
    for x in [-a + 0.12, 0.0, a - 0.12] {
        s.cube(M::WhiteBoard, v3(x - 0.06, floor, b - 0.16), v3(x + 0.06, eave, b - 0.04));
    }
    for (x, y) in [(-a + 0.12, floor + 0.8), (0.0, floor + 0.8)].into_iter().skip(1) {
        s.cube(M::WhiteBoard, v3(x, y, b - 0.14), v3(a - 0.12, y + 0.08, b - 0.06));
    }
    s.gables(M::FaluRed, a - 0.05, b, eave, ridge);
    s.roof([M::Felt, M::WhiteBoard, M::Old], [a, b], eave, ridge, [0.35, 0.35], 0.06);
    s.pole(M::Steel, v3(a * 0.55, ridge - 0.9, -0.3), v3(a * 0.55, ridge + 0.75, -0.3), 0.11);
    s.steps(-a * 0.5, floor, 1.0);
}
fn jetty(s: &mut Make, [a, b]: [f32; 2]) {
    let n = if s.lod == 0 { 26 } else { 1 };
    for i in 0..n {
        let (p, q) = (-b + 2.0 * b * i as f32 / n as f32, -b + 2.0 * b * (i + 1) as f32 / n as f32);
        s.block(M::Old, v3(-a, 0.0, p + 0.01), v3(a, 0.05, q - 0.01), 1.0);
    }
    for x in [-a + 0.12, a - 0.12] {
        s.cube(M::Old, v3(x - 0.06, -0.14, -b), v3(x + 0.06, 0.0, b));
        for z in [-0.35, 0.3, 0.95] {
            s.pole(M::Old, v3(x, -2.2, z * b), v3(x, if z > 0.9 { 0.75 } else { 0.0 }, z * b), 0.07);
        }
    }
    // A ladder for swimming.
    for x in [-0.22, 0.22] {
        s.pole(M::Steel, v3(x, -1.0, b + 0.06), v3(x, 0.8, b + 0.06), 0.02);
    }
}
fn boat(s: &mut Make, [a, b]: [f32; 2]) {
    let n = [14, 8, 6][s.lod];
    // Along the boat from -1 to 1: half its width, its keel, its upper edge.
    let at = |i: usize| {
        let t = i as f32 / n as f32 * 2.0 - 1.0;
        let w = (b * (1.0 - t.abs().powf(2.4)).max(0.0).powf(0.7)).max(0.015);
        (t * a, w, 0.05 + 0.32 * t.abs().powf(3.5), 0.42 + 0.26 * t * t)
    };
    for i in 0..n {
        let ((x, w, k, y), (p, v, l, h)) = (at(i), at(i + 1));
        for q in [1.0, -1.0] {
            let bilge = |x: f32, w: f32, k: f32| v3(x, k + 0.05, q * w * 0.62);
            let rows = [[v3(x, k, 0.0), v3(p, l, 0.0)], [bilge(x, w, k), bilge(p, v, l)], [v3(x, y, q * w), v3(p, h, q * v)]];
            for r in rows.windows(2) {
                let mut c = [r[0][0], r[0][1], r[1][1], r[1][0]];
                if q < 0.0 {
                    c.reverse();
                }
                // Twisted, so in triangles; at the very ends some have no area.
                for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                    if (t[1] - t[0]).cross(t[2] - t[0]).length() < 1e-4 {
                        continue;
                    }
                    s.face(M::Tar, &t, Vec3::X, |_| 0.9);
                    s.face(M::Wood, &[t[2], t[1], t[0]].map(|v| v + Vec3::Y * 0.012), Vec3::X, |v| 0.35 + v.y);
                }
            }
            s.pole(M::Wood, v3(x, y, q * w), v3(p, h, q * v), 0.025);
        }
    }
    for x in [-1.1, 0.0, 1.0] {
        let w = b * 0.86;
        s.cube(M::Wood, v3(x - 0.12, 0.36, -w), v3(x + 0.12, 0.39, w));
    }
    if s.lod == 0 {
        for q in [1.0, -1.0] {
            s.pole(M::Wood, v3(-1.5, 0.46, q * 0.22), v3(1.3, 0.44, q * 0.3), 0.022);
        }
    }
}
fn mailboxes(s: &mut Make, [a, _]: [f32; 2]) {
    for x in [-a + 0.12, a - 0.12] {
        s.pole(M::Old, v3(x, -0.6, 0.0), v3(x, 1.0, 0.0), 0.05);
    }
    s.cube(M::Old, v3(-a, 0.98, -0.12), v3(a, 1.02, 0.12));
    let n = 5;
    for i in 0..n {
        let x = -a + 0.2 + i as f32 * (2.0 * a - 0.4) / (n - 1) as f32;
        let m = [M::Lime, M::Orange, M::White, M::Lime, M::Blue][i];
        s.cube(m, v3(x - 0.15, 1.02, -0.2), v3(x + 0.15, 1.3, 0.2));
        // A lid like a small roof.
        s.slab([m; 3], &[v3(x - 0.17, 1.27, 0.23), v3(x + 0.17, 1.27, 0.23), v3(x + 0.17, 1.38, -0.22), v3(x - 0.17, 1.38, -0.22)], 0.015);
        if s.lod == 0 {
            s.cube(M::Dark, v3(x - 0.1, 1.2, 0.2), v3(x + 0.1, 1.215, 0.204));
            s.cube(M::White, v3(x - 0.07, 1.08, 0.2), v3(x + 0.07, 1.14, 0.204));
        }
    }
}
fn milk_stand(s: &mut Make, [a, b]: [f32; 2]) {
    for x in [-a + 0.1, a - 0.1] {
        for z in [-b + 0.1, b - 0.1] {
            s.cube(M::Old, v3(x - 0.07, -0.6, z - 0.07), v3(x + 0.07, 0.85, z + 0.07));
        }
    }
    s.cube(M::Old, v3(-a, 0.62, b - 0.06), v3(a, 0.76, b));
    let n = if s.lod == 0 { 7 } else { 1 };
    for i in 0..n {
        let (p, q) = (-b + 2.0 * b * i as f32 / n as f32, -b + 2.0 * b * (i + 1) as f32 / n as f32);
        s.cube(M::Old, v3(-a, 0.85, p + 0.008), v3(a, 0.9, q - 0.008));
    }
    s.cube(M::Old, v3(a, 0.4, -0.35), v3(a + 0.3, 0.45, 0.35));
    for (x, z) in [(-0.55, 0.05), (-0.08, -0.12), (0.4, 0.1)] {
        s.pole(M::Steel, v3(x, 0.9, z), v3(x, 1.33, z), 0.17);
        s.pole(M::Steel, v3(x, 1.33, z), v3(x, 1.45, z), 0.11);
        s.pole(M::Steel, v3(x, 1.45, z), v3(x, 1.51, z), 0.14);
    }
}
fn flag_pole(s: &mut Make, high: f32) {
    s.cube(M::Plaster, v3(-0.18, -0.8, -0.18), v3(0.18, 0.12, 0.18));
    s.pole(M::White, v3(0.0, 0.1, 0.0), v3(0.0, high, 0.0), 0.05);
    s.pole(M::Yellow, v3(0.0, high, 0.0), v3(0.0, high + 0.12, 0.0), 0.07);
    // The long pennant of a day without wind: blue, white, blue.
    let (top, tip) = (high - 0.3, high - 3.9);
    for (m, p, q) in [(M::Blue, 0.05, 0.17), (M::White, 0.17, 0.30), (M::Blue, 0.30, 0.42)] {
        let c = [v3(p, top - p * 1.1, 0.0), v3(0.12, tip, 0.05), v3(q, top - q * 1.1, 0.0)];
        s.face(m, &c, Vec3::NEG_Y, |_| 0.95);
        s.face(m, &[c[2], c[1], c[0]], Vec3::NEG_Y, |_| 0.95);
    }
}

// ---- Sweden, in winter ----
/// Two floors, as on the old farms of Värmland.
fn manor(s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
    let eave = 5.5;
    House {
        wall: M::FaluRed, gable: M::FaluRed, trim: M::White, roof: M::Felt, eave, chimneys: &[-3.2, 3.2], veranda: Some(0.0), windows: &[-5.8, -3.6, 3.6, 5.8], door: None,
    }
    .build(s, [a, b], ridge);
    let y = FLOOR + 3.45;
    for side in [0, 2] {
        s.on(Make::wall(side, a, b), |s| {
            for x in [-5.8, -3.6, 0.0, 3.6, 5.8] {
                s.window(M::White, x, y, [0.95, 1.2], [2, 3]);
            }
        });
    }
    for side in [1, 3] {
        s.on(Make::wall(side, a, b), |s| {
            for x in [-b * 0.45, b * 0.45] {
                s.window(M::White, x, y, [0.9, 1.2], [2, 3]);
            }
        });
    }
}
/// A store on short posts, its upper floor wider than the lower one.
fn store(s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
    let (p, q, floor, mid, eave) = (a - 0.35, b - 0.35, 0.65, 2.3, 3.6);
    for x in [-1.0, 0.0, 1.0] {
        for z in [-1.0, 1.0] {
            s.cube(M::Old, v3(x * (p - 0.2) - 0.14, -1.0, z * (q - 0.2) - 0.14), v3(x * (p - 0.2) + 0.14, floor, z * (q - 0.2) + 0.14));
        }
    }
    s.block(M::Old, v3(-p, floor - 0.1, -q), v3(p, floor, q), 0.6);
    s.walls(M::LogDark, p, q, floor, mid);
    s.corners(M::LogDark, p, q, floor, mid);
    s.block(M::Old, v3(-a, mid - 0.1, -b), v3(a, mid + 0.02, b), 0.7);
    s.walls(M::LogDark, a, b, mid, eave);
    s.corners(M::LogDark, a, b, mid, eave);
    s.gables(M::Old, a, b, eave, ridge);
    s.roof([M::Felt, M::Old, M::Old], [a, b], eave, ridge, [0.4, 0.45], 0.08);
    s.on(Make::wall(0, p, q), |s| {
        s.door(M::Old, M::Old, 0.0, floor, [0.9, 1.5]);
        s.cube(M::Plaster, v3(-0.6, -1.0, 0.15), v3(0.6, 0.3, 0.65));
    });
}
/// Over the moose's paths: a box on four legs with a slit to look out of.
fn hunting_tower(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let (floor, eave) = (2.7, high - 0.45);
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            s.pole(M::Old, v3(x * (a + 0.35), -0.7, z * (b + 0.35)), v3(x * (a - 0.05), floor, z * (b - 0.05)), 0.06);
        }
    }
    if s.lod < 2 {
        for z in [-1.0, 1.0] {
            s.pole(M::Old, v3(-a - 0.2, 0.7, z * (b + 0.22)), v3(a, floor - 0.2, z * b), 0.035);
            s.pole(M::Old, v3(z * (a + 0.22), 0.7, a + 0.2), v3(z * a, floor - 0.2, -b), 0.035);
        }
    }
    s.cube(M::Old, v3(-a, floor - 0.08, -b), v3(a, floor, b));
    s.walls(M::Brown, a, b, floor, floor + 1.0);
    for x in [-a + 0.05, a - 0.05] {
        for z in [-b + 0.05, b - 0.05] {
            s.cube(M::Old, v3(x - 0.05, floor + 1.0, z - 0.05), v3(x + 0.05, eave, z + 0.05));
        }
    }
    s.walls(M::Dark, a - 0.25, b - 0.25, floor + 0.9, eave);
    s.walls(M::Brown, a, b, floor + 1.45, eave);
    let (x, z) = (a + 0.15, b + 0.2);
    let c = |t: f32| [v3(-x, eave + t, z), v3(x, eave + t, z), v3(x, eave + 0.25 + t, -z), v3(-x, eave + 0.25 + t, -z)];
    s.slab([M::Felt, M::Old, M::Old], &c(0.0), 0.05);
    s.slab([M::Snow; 3], &c(0.05), 0.2);
    // A ladder at the back.
    for x in [-0.22, 0.22] {
        s.pole(M::Old, v3(x, -0.5, -b - 0.95), v3(x, floor + 0.7, -b - 0.05), 0.035);
    }
    if s.lod == 0 {
        for i in 0..9 {
            let t = (i as f32 + 1.0) / 10.0;
            let c = v3(0.0, -0.5, -b - 0.95).lerp(v3(0.0, floor + 0.7, -b - 0.05), t);
            s.pole(M::Old, c - v3(0.25, 0.0, 0.0), c + v3(0.25, 0.0, 0.0), 0.022);
        }
    }
}
/// A box on runners, pulled out on the ice to sit and fish in.
fn ark(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    for z in [-b + 0.12, b - 0.12] {
        s.cube(M::Wood, v3(-a - 0.2, 0.0, z - 0.04), v3(a + 0.2, 0.14, z + 0.04));
    }
    let eave = high - 0.25;
    s.walls(M::Green, a, b, 0.14, eave);
    s.on(Make::wall(0, a, b), |s| s.window(M::White, 0.35, 0.85, [0.45, 0.4], [1, 1]));
    s.on(Make::wall(1, a, b), |s| s.door(M::DoorBrown, M::White, 0.0, 0.16, [0.65, 1.3]));
    s.gables(M::Green, a, b, eave, high);
    s.roof([M::Felt, M::White, M::Old], [a, b], eave, high, [0.12, 0.12], 0.03);
    s.pole(M::Steel, v3(-a * 0.55, high - 0.2, 0.2), v3(-a * 0.55, high + 0.55, 0.2), 0.05);
}
/// Pushed together by a plough.
fn snow_pile(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let (n, m) = [(18, 6), (12, 4), (8, 3)][s.lod];
    let at = |i: usize, j: usize| {
        let (t, r) = ((i % n) as f32 / n as f32 * TAU, 1.0 - j as f32 / m as f32);
        let bump = if j == m { 1.0 } else { 0.86 + 0.28 * noise((i % n) as f32 / n as f32, j as f32 / m as f32, 7, 4, 95) };
        let y = high * (1.0 - r.powf(1.7)) * bump - 0.35 * (j == 0) as u8 as f32;
        v3(a * r * (0.9 + 0.1 * bump) * t.cos(), y, b * r * (0.9 + 0.1 * bump) * t.sin())
    };
    for j in 0..m {
        for i in 0..n {
            let c = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
            for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                if (t[1] - t[0]).cross(t[2] - t[0]).length() > 1e-4 {
                    s.face(M::Snow, &t, Vec3::X, |v| 0.8 + 0.2 * (v.y / high).max(0.0));
                }
            }
        }
    }
}

// ---- the mountains behind Monte Carlo ----
/// How far their walls reach down on a slope.
const FOOT: f32 = -3.6;
struct Villa {
    wall: M,
    shutter: M,
    floors: usize,
    /// Windows along the front; the door takes the place of one of them on the ground floor.
    windows: &'static [f32],
    door: usize,
    balcony: bool,
}
impl Villa {
    fn build(&self, s: &mut Make, [a, b]: [f32; 2], ridge: f32) {
        let step = 2.75;
        let eave = 0.35 + self.floors as f32 * step + 0.15;
        s.walls(M::Stone, a + 0.05, b + 0.05, FOOT, 0.35);
        s.walls(self.wall, a, b, 0.35, eave);
        s.gables(self.wall, a, b, eave, ridge);
        s.roof([M::Clay, M::Clay, M::Old], [a, b], eave, ridge, [0.3, 0.55], 0.13);
        s.chimney(if self.wall == M::Stone { M::Stone } else { M::Concrete }, a * 0.45, -0.5, ridge - 1.6, ridge + 0.6);
        for floor in 0..self.floors {
            let y = 0.35 + floor as f32 * step + 0.8;
            for side in [0, 2] {
                s.on(Make::wall(side, a, b), |s| {
                    for (i, x) in self.windows.iter().enumerate() {
                        if side == 0 && floor == 0 && i == self.door {
                            s.door(M::DoorBrown, M::Plaster, *x, 0.35, [1.05, 2.1]);
                            s.steps(*x, 0.35, 1.5);
                        } else if side == 0 || (i + floor) % 2 == 0 {
                            s.shuttered(self.shutter, *x, y);
                        }
                    }
                });
            }
            for side in [1, 3] {
                s.on(Make::wall(side, a, b), |s| {
                    let q = if side == 1 { b * 0.42 } else { -b * 0.42 };
                    s.shuttered(self.shutter, q, y);
                    if self.floors < 4 {
                        s.shuttered(self.shutter, -q, y);
                    }
                });
            }
            if self.balcony && floor > 0 {
                s.on(Make::wall(0, a, b), |s| {
                    let (y, w, out) = (0.35 + floor as f32 * step, a * 0.92, 1.1);
                    s.cube(M::Wood, v3(-w, y - 0.12, 0.0), v3(w, y, out));
                    s.cube(M::Wood, v3(-w, y + 0.92, out - 0.08), v3(w, y + 1.0, out));
                    if s.lod < 2 {
                        let n = if s.lod == 0 { (w * 2.0 / 0.5) as usize } else { 12 };
                        for i in 0..=n {
                            let x = -w + 0.04 + (w * 2.0 - 0.08) * i as f32 / n as f32;
                            s.cube(M::Wood, v3(x - 0.04, y, out - 0.07), v3(x + 0.04, y + 0.92, out - 0.02));
                        }
                    }
                });
            }
        }
    }
}
/// The front with the door and the bell looks along z, the ridge as well.
fn chapel(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let (eave, ridge) = (3.3, high - 1.6);
    s.on(Mat4::from_rotation_y(PI / 2.0), |s| {
        s.walls(M::Stone, b + 0.05, a + 0.05, FOOT, 0.3);
        s.walls(M::Chalk, b, a, 0.3, eave);
        s.gables(M::Chalk, b, a, eave, ridge);
        s.roof([M::Clay, M::Clay, M::Old], [b, a], eave, ridge, [0.12, 0.35], 0.13);
        for side in [0, 2] {
            s.on(Make::wall(side, b, a), |s| {
                for x in [-b * 0.45, b * 0.35] {
                    s.window(M::Concrete, x, 1.6, [0.5, 1.0], [2, 3]);
                }
            });
        }
    });
    // The bell in its arch over the front.
    let z = b - 0.35;
    for x in [-1.0, 1.0] {
        s.cube(M::Chalk, v3(x * 0.55 - 0.17, ridge - 0.5, z - 0.22), v3(x * 0.55 + 0.17, high - 0.3, z + 0.22));
    }
    s.cube(M::Chalk, v3(-0.72, ridge - 0.5, z - 0.22), v3(0.72, ridge + 0.32, z + 0.22));
    s.cube(M::Concrete, v3(-0.82, high - 0.3, z - 0.3), v3(0.82, high - 0.14, z + 0.3));
    s.pole(M::Tar, v3(0.0, ridge + 0.55, z), v3(0.0, ridge + 0.85, z), 0.2);
    s.pole(M::Tar, v3(0.0, ridge + 0.85, z), v3(0.0, high - 0.3, z), 0.09);
    s.cube(M::Tar, v3(-0.025, high - 0.14, z - 0.025), v3(0.025, high + 0.55, z + 0.025));
    s.cube(M::Tar, v3(-0.17, high + 0.24, z - 0.025), v3(0.17, high + 0.29, z + 0.025));
    s.on(Make::wall(0, a, b), |s| {
        s.door(M::DoorBrown, M::Concrete, 0.0, 0.3, [1.25, 2.2]);
        s.steps(0.0, 0.3, 1.9);
    });
}
/// Of the line that once guarded the border: thick concrete with a slit.
fn bunker(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    let c = |p: f32, q: f32, y: f32| [v3(-p, y, q), v3(p, y, q), v3(p, y, -q), v3(-p, y, -q)];
    let (low, top) = (c(a, b, FOOT), c(a - 0.35, b - 0.35, high - 0.5));
    for i in 0..4 {
        let k = (i + 1) % 4;
        s.face(M::Concrete, &[low[i], low[k], top[k], top[i]], Vec3::NEG_Y, |v| if v.y > 0.0 { 1.0 } else { 0.7 });
    }
    s.slab([M::Concrete; 3], &c(a - 0.1, b - 0.1, high - 0.5), 0.5);
    s.on(Mat4::from_translation(v3(0.0, 0.0, b - 0.27)), |s| {
        s.cube(M::Concrete, v3(-1.5, 0.95, -0.4), v3(1.5, 1.75, 0.18));
        s.cube(M::Dark, v3(-1.1, 1.2, 0.1), v3(1.1, 1.45, 0.19));
    });
    s.on(Mat4::from_translation(v3(a - 0.27, 0.0, 0.0)) * Mat4::from_rotation_y(PI / 2.0), |s| {
        s.cube(M::Tar, v3(-0.45, 0.0, -0.3), v3(0.45, 1.7, 0.2));
    });
}
fn fountain(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    s.cube(M::Lauze, v3(-a, -1.0, -b), v3(a, 0.12, b));
    let t = 0.13;
    for (lo, hi) in [(v3(-a, 0.1, b - t), v3(a, 0.62, b)), (v3(-a, 0.1, -b), v3(a, 0.62, -b + t)), (v3(-a, 0.1, -b), v3(-a + t, 0.62, b)), (v3(a - t, 0.1, -b), v3(a, 0.62, b))] {
        s.block(M::Concrete, lo, hi, 1.0);
    }
    s.face(M::Glass, &[v3(-a, 0.54, b), v3(a, 0.54, b), v3(a, 0.54, -b), v3(-a, 0.54, -b)], Vec3::X, |_| 1.0);
    s.cube(M::Lauze, v3(-0.22, 0.1, -b - 0.02), v3(0.22, high - 0.12, -b + 0.38));
    s.cube(M::Concrete, v3(-0.3, high - 0.12, -b - 0.08), v3(0.3, high, -b + 0.45));
    s.pole(M::Tar, v3(0.0, 0.98, -b + 0.36), v3(0.0, 0.94, -b + 0.66), 0.025);
}
/// A white block with a low wall around its flat roof; without floors it is a shed of clay.
fn flat(s: &mut Make, [a, b]: [f32; 2], high: f32, floors: usize) {
    let wall = if floors == 0 { M::Ochre } else { M::Chalk };
    let block = |s: &mut Make, a: f32, b: f32, low: f32, top: f32| {
        s.walls(wall, a, b, low, top);
        let (y, t) = (top - 0.35, 0.22);
        s.face(M::Concrete, &[v3(-a, y, b), v3(a, y, b), v3(a, y, -b), v3(-a, y, -b)], Vec3::X, |_| 0.9);
        for (lo, hi) in [(v3(-a, y, b - t), v3(a, top + 0.02, b + 0.02)), (v3(-a, y, -b - 0.02), v3(a, top + 0.02, -b + t)), (v3(-a - 0.02, y, -b), v3(-a + t, top + 0.02, b)), (v3(a - t, y, -b), v3(a + 0.02, top + 0.02, b))] {
            s.block(wall, lo, hi, 1.0);
        }
    };
    let first = if floors == 2 { high * 0.54 } else { high };
    block(s, a, b, FOOT, first);
    s.on(Make::wall(0, a, b), |s| {
        s.door(if floors == 0 { M::Old } else { M::DoorGreen }, M::Plaster, -a * 0.15, 0.15, [1.05, 2.05]);
        if floors > 0 {
            for x in [-a * 0.65, a * 0.35, a * 0.72] {
                s.window(M::DoorGreen, x, 1.15, [0.85, 1.05], [2, 2]);
            }
        }
    });
    if floors == 0 {
        return;
    }
    for side in [1, 2, 3] {
        s.on(Make::wall(side, a, b), |s| s.window(M::DoorGreen, 0.8, 1.3, [0.7, 0.85], [2, 2]));
    }
    if floors == 2 {
        // Half as large: the rest of the roof is a terrace.
        s.on(Mat4::from_translation(v3(-a * 0.4, 0.0, -b * 0.15)), |s| {
            let (a, b) = (a * 0.58, b * 0.8);
            block(s, a, b, first - 0.4, high);
            for side in [0, 1, 2] {
                s.on(Make::wall(side, a, b), |s| s.window(M::DoorGreen, 0.4, first + 0.75, [0.85, 1.05], [2, 2]));
            }
        });
    }
    s.cube(M::Chalk, v3(a * 0.55, first - 0.4, -b * 0.7), v3(a * 0.55 + 0.5, first + 0.7, -b * 0.7 + 0.5));
}
/// A dead tree that still stands, without bark.
fn trunk(s: &mut Make, r: f32, high: f32, seed: u32) {
    let mut at = v3(0.0, -0.5, 0.0);
    let n = 5;
    for i in 0..n {
        let t = (i + 1) as f32 / n as f32;
        let to = v3((hash(i, 1, seed) - 0.5) * 0.5 * t, high * t, (hash(i, 2, seed) - 0.5) * 0.5 * t);
        let thick = r * (1.0 - 0.75 * i as f32 / n as f32);
        s.pole(M::Dead, at, to, thick);
        if i > 0 && (s.lod < 2 || i % 2 == 0) {
            for k in 0..2 {
                let a = TAU * hash(i, 5 + k, seed);
                let long = (0.5 + 0.7 * hash(i, 9 + k, seed)) * (1.35 - t * 0.7) * high * 0.24;
                let mid = at + (to - at) * 0.6 + v3(a.cos(), 0.35, a.sin()) * long;
                s.pole(M::Dead, at + (to - at) * 0.6, mid, thick * 0.42);
                if s.lod < 2 {
                    s.pole(M::Dead, mid, mid + v3((a + 0.6).cos(), 0.8, (a + 0.6).sin()) * long * 0.7, thick * 0.24);
                }
            }
        }
        at = to;
    }
}
/// A thin twig: three sides, no ends.
fn twig(s: &mut Make, mat: M, a: Vec3, b: Vec3, r: f32) {
    let d = (b - a).normalize();
    let x = d.any_orthonormal_vector();
    let y = d.cross(x);
    let at = |k: usize| (x * (k as f32 / 3.0 * TAU).cos() + y * (k as f32 / 3.0 * TAU).sin()) * r;
    for k in 0..3 {
        s.face(mat, &[a + at(k), a + at(k + 1), b + at(k + 1) * 0.5, b + at(k) * 0.5], d, |v| 0.5 + v.y * 1.2);
    }
}
/// A dry bush, half a metre high; `b` has some leaves left.
fn bush(s: &mut Make, b: bool) {
    let seed = if b { 71 } else { 37 };
    let n = if b { 22 } else { 28 };
    for i in 0..n {
        let r = |k: i32| hash(i, k, seed);
        let a = i as f32 * 2.4 + r(1);
        let out = 0.18 + 0.75 * r(2);
        let dir = v3(a.cos() * out, 1.0 - 0.45 * out, a.sin() * out);
        let long = 0.3 + 0.24 * r(3);
        let mid = dir * long * 0.55;
        let turn = a + (r(4) - 0.5) * 1.6;
        let tip = mid + v3(turn.cos() * out, 0.75 - 0.3 * out, turn.sin() * out) * long * 0.6;
        twig(s, M::Twig, v3(0.0, -0.05, 0.0), mid, 0.008);
        twig(s, M::Twig, mid, tip, 0.005);
        let other = mid + v3((turn + 1.9).cos(), 0.8, (turn + 1.9).sin()) * long * 0.35;
        twig(s, M::Twig, mid, other, 0.004);
        for (k, p) in [tip, other, (mid + tip) * 0.5].into_iter().enumerate().take(if b { 3 } else { 1 }) {
            let q = TAU * r(6 + k as i32);
            let (u, v) = (v3(q.cos(), 0.5, q.sin()) * 0.055, v3(-q.sin(), 0.25, q.cos()) * 0.03);
            let l = [p - v, p + v, p + u];
            s.face(M::Sage, &l, Vec3::NEG_Y, |_| 0.9);
            s.face(M::Sage, &[l[1], l[0], l[2]], Vec3::NEG_Y, |_| 0.7);
        }
    }
}
/// Thick pointed leaves around a dead flower stalk as high as a house door is twice.
fn agave(s: &mut Make) {
    for i in 0..18 {
        let r = |k: i32| hash(i, k, 53);
        let a = i as f32 * 2.4;
        let flat = 0.35 + 0.6 * (i as f32 / 18.0);
        let (d, w) = (v3(a.cos(), 0.0, a.sin()), v3(-a.sin(), 0.0, a.cos()));
        let long = 0.75 + 0.3 * r(1);
        let at = |t: f32| d * (0.08 + long * t * flat) + v3(0.0, long * (t * (1.25 - flat) - 0.25 * flat * t * t), 0.0);
        let wide = |t: f32| 0.085 * (1.0 - t).powf(0.7);
        for k in 0..3 {
            let (p, q) = (k as f32 / 3.0, (k + 1) as f32 / 3.0);
            let l = [at(p) - w * wide(p), at(p) + w * wide(p), at(q) + w * wide(q), at(q) - w * wide(q)];
            let l = if k == 2 { vec![l[0], l[1], at(1.0)] } else { l.to_vec() };
            s.face(M::Agave, &l, Vec3::NEG_Y, |v| 0.55 + v.y * 0.7);
            let back: Vec<Vec3> = l.into_iter().rev().collect();
            s.face(M::Agave, &back, Vec3::NEG_Y, |v| 0.4 + v.y * 0.6);
        }
    }
    s.pole(M::Twig, v3(0.0, 0.0, 0.0), v3(0.06, 3.9, 0.04), 0.035);
    for i in 0..9 {
        let (a, y) = (i as f32 * 2.4, 2.3 + i as f32 * 0.17);
        let l = 0.62 - i as f32 * 0.045;
        let tip = v3(a.cos() * l, y + 0.2, a.sin() * l);
        twig(s, M::Twig, v3(0.04, y, 0.03), tip, 0.014);
        s.cube(M::Twig, tip - v3(0.09, 0.02, 0.09), tip + v3(0.09, 0.05, 0.09));
    }
}
/// One length of a bridge seen from the side: beam, rail, and shade or a wall under it.
fn bridge(s: &mut Make, [a, b]: [f32; 2], high: f32, end: bool) {
    // A little longer than its share, so that pieces close in a bend.
    let l = a + 0.03;
    s.cube(M::Concrete, v3(-l, -0.8, -b), v3(l, 0.16, b));
    let under = if end { M::Concrete } else { M::Dark };
    s.cube(under, v3(-l, -4.2, -b + 0.05), v3(l, -0.8, b - 0.04));
    s.cube(M::Concrete, v3(-0.09, 0.16, -0.05), v3(0.09, high - 0.1, 0.13));
    for y in [0.5, high - 0.12] {
        s.cube(M::Steel, v3(-l, y, -0.1), v3(l, y + 0.12, -0.03));
    }
    if end {
        s.cube(M::Concrete, v3(-0.35, 0.16, -b * 0.7), v3(0.35, high, b * 0.7));
    }
}
/// Stones laid without mortar; the ones on top stand on edge.
fn dry_wall(s: &mut Make, [a, b]: [f32; 2], high: f32) {
    // Longer than what can be hit, to close the gap to the next piece.
    let a = a + 0.3;
    let top = high - 0.14;
    s.walls(M::Lauze, a + 0.12, b, -0.9, top);
    s.face(M::Lauze, &[v3(-a - 0.12, top, b), v3(a + 0.12, top, b), v3(a + 0.12, top, -b), v3(-a - 0.12, top, -b)], Vec3::X, |_| 0.8);
    if s.lod < 2 {
        let n = if s.lod == 0 { 11 } else { 5 };
        for i in 0..n {
            let (p, q) = (hash(i, 1, 96), hash(i, 2, 96));
            let w = (a + 0.1) / n as f32;
            let x = -a - 0.1 + w * (2 * i + 1) as f32;
            s.block(M::Lauze, v3(x - w * 0.9, top - 0.03, -b * (0.7 + 0.35 * p)), v3(x + w * 0.9, top + 0.08 + 0.12 * q, b * (0.7 + 0.35 * q)), 0.85 + 0.15 * p);
        }
    }
}
/// White with a yellow head, round on top.
fn km_stone(s: &mut Make, [a, _]: [f32; 2], high: f32) {
    let (d, r) = (0.11, a);
    s.cube(M::White, v3(-a, -0.4, -d), v3(a, high - r - 0.12, d));
    s.cube(M::Sun, v3(-a, high - r - 0.12, -d), v3(a, high - r, d));
    let n = [10, 6, 4][s.lod];
    let at = |i: usize| (i as f32 / n as f32 * PI).sin_cos();
    for i in 0..n {
        let ((p, q), (u, w)) = (at(i), at(i + 1));
        let c = |x: f32, y: f32, z: f32| v3(x * r, high - r + y * r, z);
        s.face(M::Sun, &[c(q, p, d), c(q, p, -d), c(w, u, -d), c(w, u, d)], Vec3::X, |_| 1.0);
        s.face(M::Sun, &[c(0.0, 0.0, d), c(q, p, d), c(w, u, d)], Vec3::NEG_Y, |_| 1.0);
        s.face(M::Sun, &[c(0.0, 0.0, -d), c(w, u, -d), c(q, p, -d)], Vec3::NEG_Y, |_| 1.0);
    }
    if s.lod == 0 {
        s.cube(M::Tar, v3(-0.1, 0.16, d), v3(0.1, 0.2, d + 0.003));
        s.cube(M::Tar, v3(-0.06, 0.26, d), v3(0.06, 0.34, d + 0.003));
    }
}

fn build(name: &str, half: [f32; 2], high: f32, s: &mut Make) {
    let [a, b] = half;
    let plain = House {
        wall: M::Yellow, gable: M::Yellow, trim: M::White, roof: M::Wave, eave: 3.2, chimneys: &[-0.8], veranda: Some(0.6),
        windows: &[-3.9, -2.3, 3.6], door: None,
    };
    match name {
        "house_ee_yellow" => plain.build(s, half, high),
        "house_ee_green" => House {
            wall: M::Green, gable: M::Green, roof: M::RedTin, chimneys: &[-2.2, 2.4], veranda: Some(0.0), windows: &[-4.4, -2.7, 2.7, 4.4], ..plain
        }
        .build(s, half, high),
        "house_ee_brown" => House { wall: M::Brown, gable: M::Brown, chimneys: &[0.9], veranda: None, windows: &[-3.2, -1.4, 3.0], door: Some(1.1), ..plain }.build(s, half, high),
        "house_ee_grey" => House { wall: M::Grey, gable: M::Grey, roof: M::Tin, veranda: Some(-2.4), windows: &[0.7, 2.4, 4.0], ..plain }.build(s, half, high),
        "house_ee_brick" => House {
            wall: M::Brick, gable: M::Brown, eave: 3.4, chimneys: &[1.2], veranda: None, windows: &[-3.0, -1.1, 3.2], door: Some(1.2), ..plain
        }
        .build(s, half, high),
        "house_ee_log" => House {
            wall: M::Log, gable: M::Old, eave: 2.9, chimneys: &[0.0], veranda: None, windows: &[-4.1, -2.4, 2.4, 4.1], door: Some(0.2), ..plain
        }
        .build(s, half, high),
        "farmhouse_ee_reed" => farm(s, half, high - 0.45, true),
        "farmhouse_ee_tin" => farm(s, half, high, false),
        "barn_ee_stone" => barn(s, half, high, M::Stone),
        "barn_ee_plank" => barn(s, half, high, M::Old),
        "barn_ee_brick" => barn(s, half, high, M::Brick),
        "shed_ee_plank" => {
            s.walls(M::Stone, a + 0.03, b + 0.03, -1.4, 0.15);
            s.walls(M::Old, a, b, 0.15, 2.2);
            s.gables(M::Old, a, b, 2.2, high);
            s.roof([M::Tin, M::Old, M::Old], half, 2.2, high, [0.25, 0.3], 0.05);
            s.on(Make::wall(0, a, b), |s| s.door(M::DoorBrown, M::Old, -0.7, 0.15, [0.95, 1.8]));
            s.on(Make::wall(1, a, b), |s| s.window(M::Old, 0.0, 1.0, [0.6, 0.6], [2, 2]));
        }
        "shed_ee_granary" => granary(s, half, high, [M::Log, M::Old, M::Wave]),
        "shed_ee_sauna" => {
            s.walls(M::Stone, a + 0.04, b + 0.04, -1.5, 0.25);
            s.walls(M::Log, a, b, 0.25, 2.3);
            s.corners(M::Log, a, b, 0.25, 2.3);
            s.gables(M::Old, a, b, 2.3, high);
            s.roof([M::Wave, M::Old, M::Old], half, 2.3, high, [0.35, 0.4], 0.07);
            s.chimney(M::RedBrick, a * 0.45, 0.0, high - 0.9, high + 0.6);
            s.on(Make::wall(0, a, b), |s| {
                s.door(M::DoorBrown, M::Old, -a * 0.45, 0.25, [0.85, 1.75]);
                s.window(M::White, a * 0.4, 1.05, [0.6, 0.6], [2, 2]);
                s.cube(M::Old, v3(0.0, 0.42, 0.12), v3(a - 0.2, 0.47, 0.5));
                for x in [0.15, a - 0.35] {
                    s.cube(M::Old, v3(x - 0.04, -0.5, 0.16), v3(x + 0.04, 0.42, 0.46));
                }
            });
        }
        "greenhouse_ee" => greenhouse(s, half, high),
        "ruin_stone_ee" => ruin(s, half, high),
        "bus_stop_ee" => bus_stop(s, half, high),
        "well_shed_ee" => well_shed(s, high),
        "well_pole_ee" => well_pole(s),
        "wood_pile_ee" => wood_pile(s, half, high),
        "house_fi_red" => House {
            wall: M::FaluRed, gable: M::FaluRed, roof: M::Felt, eave: 3.3, chimneys: &[-0.6], veranda: Some(0.3), windows: &[-4.2, -2.4, 2.8, 4.4], ..plain
        }
        .build(s, half, high),
        "house_fi_yellow" => House {
            wall: M::Cream, gable: M::Cream, roof: M::RedTin, eave: 3.5, chimneys: &[-2.0, 1.8], veranda: Some(0.0), windows: &[-4.3, -2.6, 2.6, 4.3], ..plain
        }
        .build(s, half, high),
        // After the war every second house was one of these: square, with a steep roof.
        "house_fi_white" => House {
            wall: M::WhiteBoard, gable: M::WhiteBoard, trim: M::DoorGreen, roof: M::Felt, eave: 3.5, chimneys: &[0.3], veranda: Some(-1.6), windows: &[0.9, 3.1], ..plain
        }
        .build(s, half, high),
        "house_fi_pale" => House {
            wall: M::Pale, gable: M::Pale, roof: M::RedTin, eave: 3.5, chimneys: &[0.3], veranda: Some(1.6), windows: &[-3.1, -0.9], ..plain
        }
        .build(s, half, high),
        "house_fi_long" => House {
            wall: M::FaluRed, gable: M::FaluRed, roof: M::Tin, eave: 3.6, chimneys: &[-4.6, 3.4], veranda: Some(-0.6), windows: &[-7.6, -5.6, -3.4, 2.4, 4.6, 7.0], ..plain
        }
        .build(s, half, high),
        "house_fi_brick" => House {
            wall: M::RedBrick, gable: M::WhiteBoard, roof: M::Felt, eave: 2.95, chimneys: &[1.6], veranda: None, windows: &[-6.2, -4.7, -3.2, 2.6, 4.4, 6.0], door: Some(-0.6), ..plain
        }
        .build(s, half, high),
        "barn_fi_large" => barn_large(s, half, high),
        "barn_fi_hay" => barn_hay(s, half, high),
        "shed_fi_red" => {
            s.walls(M::Stone, a + 0.03, b + 0.03, -1.5, 0.2);
            s.walls(M::FaluRed, a, b, 0.2, 2.4);
            s.corners(M::WhiteBoard, a, b, 0.2, 2.4);
            s.gables(M::FaluRed, a, b, 2.4, high);
            s.roof([M::Felt, M::WhiteBoard, M::Old], half, 2.4, high, [0.3, 0.35], 0.05);
            s.on(Make::wall(0, a, b), |s| {
                s.gates(M::FaluRed, M::White, -a * 0.35, 0.1, [2.2, 2.0]);
                s.window(M::White, a * 0.6, 1.1, [0.7, 0.7], [2, 2]);
            });
        }
        "shed_fi_granary" => granary(s, half, high, [M::RedLog, M::FaluRed, M::Felt]),
        "sauna_shed_fi" => sauna(s, half, high),
        "jetty_fi" => jetty(s, half),
        "boat_fi" => boat(s, half),
        "mail_fi" => mailboxes(s, half),
        "milk_stand_fi" => milk_stand(s, half),
        "flag_pole_fi" => flag_pole(s, high),
        "house_se_red" => House {
            wall: M::FaluRed, gable: M::FaluRed, roof: M::RedTin, eave: 3.3, chimneys: &[0.4], veranda: Some(0.0), windows: &[-3.8, -2.2, 2.2, 3.8], ..plain
        }
        .build(s, half, high),
        "house_se_small" => House {
            wall: M::FaluRed, gable: M::FaluRed, roof: M::Felt, eave: 2.9, chimneys: &[-0.8], veranda: None, windows: &[-2.6, 2.4], door: Some(0.0), ..plain
        }
        .build(s, half, high),
        "house_se_yellow" => House {
            wall: M::Cream, gable: M::Cream, roof: M::Felt, eave: 3.6, chimneys: &[-1.6, 2.0], veranda: Some(0.4), windows: &[-4.4, -2.6, 2.8, 4.5], ..plain
        }
        .build(s, half, high),
        "house_se_white" => House {
            wall: M::WhiteBoard, gable: M::WhiteBoard, trim: M::Grey, roof: M::RedTin, eave: 3.6, chimneys: &[0.5], veranda: Some(1.5), windows: &[-3.2, -1.3], ..plain
        }
        .build(s, half, high),
        "house_se_low" => House {
            wall: M::Brick, gable: M::Brown, trim: M::DoorBrown, roof: M::Felt, eave: 2.95, chimneys: &[-1.4], veranda: None, windows: &[-5.9, -4.2, -2.4, 2.4, 4.4, 5.9], door: Some(0.4), ..plain
        }
        .build(s, half, high),
        "house_se_farm" => manor(s, half, high),
        "barn_se_large" => {
            let eave = 4.5;
            s.walls(M::Stone, a + 0.03, b + 0.03, -1.6, 0.9);
            s.walls(M::FaluRed, a, b, 0.9, eave);
            s.gables(M::FaluRed, a, b, eave, high);
            s.corners(M::White, a, b, 0.9, eave);
            s.roof([M::Tin, M::White, M::Old], half, eave, high, [0.45, 0.55], 0.06);
            for side in [0, 2] {
                s.on(Make::wall(side, a, b), |s| {
                    s.gates(M::FaluRed, M::White, a * 0.3, 0.1, [3.2, 3.2]);
                    s.door(M::FaluRed, M::White, -a * 0.12, 0.2, [1.1, 2.1]);
                    for i in 0..4 {
                        s.window(M::White, -a * 0.9 + i as f32 * 1.9, 1.7, [0.95, 0.75], [3, 2]);
                    }
                });
            }
            for side in [1, 3] {
                s.on(Make::wall(side, a, b), |s| {
                    s.gates(M::FaluRed, M::White, 0.0, eave - 0.6, [1.9, 2.0]);
                    s.window(M::White, -b * 0.5, 1.7, [0.95, 0.75], [3, 2]);
                    s.window(M::White, b * 0.5, 1.7, [0.95, 0.75], [3, 2]);
                });
            }
        }
        "barn_se_grey" => {
            s.walls(M::Stone, a + 0.03, b + 0.03, -1.6, 0.25);
            s.walls(M::Log, a, b, 0.25, 3.2);
            s.corners(M::Log, a, b, 0.25, 3.2);
            s.gables(M::Old, a, b, 3.2, high);
            s.roof([M::Tin, M::Old, M::Old], half, 3.2, high, [0.45, 0.5], 0.06);
            for side in [0, 2] {
                s.on(Make::wall(side, a, b), |s| s.gate(M::Old, 0.6, 0.05, [2.6, 2.4]));
            }
        }
        "shed_se_red" => {
            s.walls(M::Stone, a + 0.03, b + 0.03, -1.5, 0.2);
            s.walls(M::FaluRed, a, b, 0.2, 2.4);
            s.corners(M::White, a, b, 0.2, 2.4);
            s.gables(M::FaluRed, a, b, 2.4, high);
            s.roof([M::Felt, M::White, M::Old], half, 2.4, high, [0.3, 0.35], 0.05);
            s.on(Make::wall(0, a, b), |s| {
                s.door(M::DoorGreen, M::White, -a * 0.4, 0.2, [0.95, 1.9]);
                s.window(M::White, a * 0.45, 1.1, [0.8, 0.7], [2, 2]);
            });
        }
        "shed_se_store" => store(s, half, high),
        "shed_se_forest" => {
            s.walls(M::LogDark, a, b, -0.8, 2.05);
            s.corners(M::LogDark, a, b, -0.8, 2.05);
            s.gables(M::Old, a, b, 2.05, high);
            s.roof([M::Felt, M::Old, M::Old], half, 2.05, high, [0.55, 0.4], 0.06);
            s.on(Make::wall(0, a, b), |s| {
                s.door(M::Old, M::Old, -a * 0.4, 0.05, [0.8, 1.65]);
                s.window(M::White, a * 0.4, 0.95, [0.6, 0.55], [2, 2]);
            });
            s.pole(M::Steel, v3(a * 0.5, high - 0.6, -0.4), v3(a * 0.5, high + 0.9, -0.4), 0.08);
        }
        "ark_se" => ark(s, half, high),
        "tower_se_hunt" => hunting_tower(s, half, high),
        "mail_se" => {
            mailboxes(s, half);
            s.cube(M::Snow, v3(-a, 1.36, -0.23), v3(a, 1.5, 0.2));
        }
        "wood_pile_se" => wood_pile(s, half, high),
        "snow_pile_se" => snow_pile(s, half, high),
        "house_mc_stone" => {
            Villa { wall: M::Stone, shutter: M::Shutter, floors: 2, windows: &[-3.2, 0.0, 3.2], door: 1, balcony: false }.build(s, half, high)
        }
        "house_mc_ochre" => {
            Villa { wall: M::Ochre, shutter: M::DoorGreen, floors: 2, windows: &[-3.7, -1.3, 1.3, 3.7], door: 1, balcony: false }.build(s, half, high)
        }
        "house_mc_rose" => {
            Villa { wall: M::Rose, shutter: M::Grey, floors: 2, windows: &[-3.0, 0.0, 3.0], door: 0, balcony: true }.build(s, half, high)
        }
        "house_mc_tall" => {
            Villa { wall: M::Chalk, shutter: M::Shutter, floors: 3, windows: &[-2.4, 0.0, 2.4], door: 2, balcony: false }.build(s, half, high)
        }
        "house_mc_small" => {
            Villa { wall: M::Chalk, shutter: M::DoorBrown, floors: 1, windows: &[-2.5, 0.0, 2.5], door: 1, balcony: false }.build(s, half, high)
        }
        "house_mc_hotel" => {
            Villa { wall: M::Chalk, shutter: M::DoorBrown, floors: 4, windows: &[-7.4, -4.9, -2.45, 0.0, 2.45, 4.9, 7.4], door: 3, balcony: true }.build(s, half, high)
        }
        "house_mc_chapel" => chapel(s, half, high),
        "barn_mc_stone" => {
            s.walls(M::Stone, a, b, FOOT, 2.9);
            s.gables(M::Stone, a, b, 2.9, high);
            s.roof([M::Clay, M::Clay, M::Old], half, 2.9, high, [0.2, 0.35], 0.13);
            s.on(Make::wall(0, a, b), |s| {
                s.gate(M::Old, -a * 0.35, 0.05, [2.2, 2.2]);
                s.window(M::Old, a * 0.5, 1.2, [0.6, 0.6], [2, 2]);
            });
        }
        "shed_mc_stone" => {
            s.walls(M::Lauze, a, b, FOOT, 2.0);
            s.gables(M::Lauze, a, b, 2.0, high);
            s.roof([M::Lauze, M::Lauze, M::Old], half, 2.0, high, [0.15, 0.25], 0.12);
            s.on(Make::wall(0, a, b), |s| s.door(M::Old, M::Old, 0.0, 0.05, [0.9, 1.7]));
        }
        "bunker_mc" => bunker(s, half, high),
        "fountain_mc" => fountain(s, half, high),
        "bridge_side" | "bridge_end" => bridge(s, half, high, name == "bridge_end"),
        "house_es_white" => flat(s, half, high, 1),
        "house_es_two" => flat(s, half, high, 2),
        "shed_es" => flat(s, half, high, 0),
        "farmhouse_es" => {
            Villa { wall: M::Chalk, shutter: M::DoorGreen, floors: 1, windows: &[-6.6, -3.9, -1.2, 1.5, 4.2, 6.8], door: 2, balcony: false }.build(s, half, high)
        }
        "ruin_stone_es" => ruin(s, half, high),
        "trunk_es_a" => trunk(s, a, high, 11),
        "trunk_es_b" => trunk(s, a, high, 29),
        "trunk_es_low" => {
            s.pole(M::Dead, v3(-a, 0.1, 0.0), v3(a * 0.2, 0.2, 0.05), b);
            s.pole(M::Dead, v3(a * 0.2, 0.2, 0.05), v3(a, 0.34, -0.12), b * 0.7);
            s.pole(M::Dead, v3(a * 0.3, 0.2, 0.0), v3(a * 0.75, high + 0.15, 0.4), 0.05);
            s.pole(M::Dead, v3(-a * 0.2, 0.2, 0.0), v3(-a * 0.05, high, -0.45), 0.045);
        }
        "wall_mc_stone" => dry_wall(s, half, high),
        "km_stone_mc" => km_stone(s, half, high),
        _ => panic!("no building {name}"),
    }
}


/// Name, half its length and half its width without the roof's edges, height, and what of it can be hit.
const HOMES: [(&str, f64, f64, f64, Body); 75] = [
    ("house_ee_yellow", 5.2, 3.7, 6.6, Block),
    ("house_ee_green", 5.8, 4.0, 6.9, Block),
    ("house_ee_brown", 4.7, 3.6, 6.4, Block),
    ("house_ee_grey", 5.0, 3.5, 6.2, Block),
    ("house_ee_brick", 4.8, 4.5, 8.4, Block),
    ("house_ee_log", 5.4, 3.3, 5.9, Block),
    ("farmhouse_ee_reed", 9.6, 4.4, 7.6, Block),
    ("farmhouse_ee_tin", 9.0, 4.0, 6.9, Block),
    ("barn_ee_stone", 9.0, 4.8, 7.6, Block),
    ("barn_ee_plank", 6.5, 4.0, 6.4, Block),
    ("barn_ee_brick", 14.0, 5.6, 6.6, Block),
    ("shed_ee_plank", 2.7, 1.9, 3.3, Block),
    ("shed_ee_granary", 4.0, 2.6, 4.6, Block),
    ("shed_ee_sauna", 3.1, 2.2, 3.9, Block),
    ("greenhouse_ee", 3.4, 1.5, 2.2, Block),
    ("ruin_stone_ee", 6.4, 4.1, 4.6, Walls(true)),
    ("bus_stop_ee", 1.9, 0.9, 2.5, Walls(false)),
    ("well_shed_ee", 0.7, 0.7, 2.3, Round),
    ("well_pole_ee", 0.7, 0.7, 6.5, Round),
    ("wood_pile_ee", 1.5, 0.35, 1.3, Block),
    // Finland.
    ("house_fi_red", 5.6, 3.7, 6.3, Block),
    ("house_fi_yellow", 5.6, 3.9, 6.9, Block),
    ("house_fi_white", 4.6, 3.9, 8.2, Block),
    ("house_fi_pale", 4.6, 3.9, 8.2, Block),
    ("house_fi_long", 9.0, 4.0, 6.9, Block),
    ("house_fi_brick", 7.6, 4.2, 4.6, Block),
    ("barn_fi_large", 10.5, 5.4, 9.0, Block),
    ("barn_fi_hay", 3.6, 2.8, 4.4, Block),
    ("shed_fi_red", 3.0, 2.2, 3.7, Block),
    ("shed_fi_granary", 3.6, 2.5, 4.9, Block),
    ("sauna_shed_fi", 3.4, 2.4, 3.9, Block),
    ("jetty_fi", 0.75, 4.0, 0.9, Open),
    ("boat_fi", 2.2, 0.7, 0.75, Light(90.0)),
    ("mail_fi", 1.0, 0.2, 1.4, Light(24.0)),
    ("milk_stand_fi", 0.95, 0.6, 1.5, Block),
    ("flag_pole_fi", 0.1, 0.1, 9.0, Round),
    // Sweden, in winter: snow lies on all of them.
    ("house_se_red", 5.2, 3.7, 6.7, Block),
    ("house_se_small", 4.2, 3.2, 5.7, Block),
    ("house_se_yellow", 5.7, 4.0, 7.2, Block),
    ("house_se_white", 4.7, 4.1, 7.6, Block),
    ("house_se_farm", 7.4, 3.6, 8.6, Block),
    ("house_se_low", 7.4, 4.2, 4.7, Block),
    ("barn_se_large", 11.0, 5.4, 9.0, Block),
    ("barn_se_grey", 5.4, 3.5, 5.8, Block),
    ("shed_se_red", 3.0, 2.1, 3.7, Block),
    ("shed_se_store", 2.5, 2.1, 4.8, Block),
    ("shed_se_forest", 2.6, 1.7, 3.1, Block),
    ("ark_se", 1.1, 0.8, 1.8, Light(160.0)),
    ("tower_se_hunt", 0.8, 0.8, 5.0, Round),
    ("mail_se", 1.0, 0.2, 1.4, Light(24.0)),
    ("wood_pile_se", 1.5, 0.35, 1.3, Block),
    ("snow_pile_se", 2.2, 1.5, 1.3, Block),
    // The mountains behind Monte Carlo.
    ("house_mc_stone", 5.0, 4.1, 7.8, Block),
    ("house_mc_ochre", 5.3, 4.5, 8.6, Block),
    ("house_mc_rose", 4.6, 4.3, 8.4, Block),
    ("house_mc_tall", 4.0, 4.4, 11.4, Block),
    ("house_mc_small", 4.1, 3.4, 5.2, Block),
    ("house_mc_hotel", 9.0, 5.6, 13.2, Block),
    ("house_mc_chapel", 2.7, 4.2, 6.4, Block),
    ("barn_mc_stone", 4.2, 3.0, 4.9, Block),
    ("shed_mc_stone", 2.3, 1.9, 3.2, Block),
    ("bunker_mc", 3.4, 2.8, 2.6, Block),
    ("fountain_mc", 1.2, 0.55, 1.5, Block),
    ("wall_mc_stone", 1.5, 0.28, 1.0, Block),
    ("km_stone_mc", 0.2, 0.2, 0.75, Light(90.0)),
    // Sides of a bridge: over the water, and where it rests on the bank.
    ("bridge_side", 1.0, 0.34, 1.1, Block),
    ("bridge_end", 1.0, 0.34, 1.1, Block),
    // Spain: white houses with flat roofs, and what is left of trees.
    ("house_es_white", 5.0, 4.0, 3.7, Block),
    ("house_es_two", 5.2, 4.2, 6.3, Block),
    ("farmhouse_es", 8.5, 3.4, 4.9, Block),
    ("ruin_stone_es", 5.5, 3.6, 3.6, Walls(true)),
    ("shed_es", 2.4, 1.9, 2.6, Block),
    ("trunk_es_a", 0.17, 0.17, 4.4, Round),
    ("trunk_es_b", 0.2, 0.2, 3.2, Round),
    ("trunk_es_low", 1.7, 0.2, 0.6, Light(160.0)),
];

/// A binary glTF file of these shapes: corners, triangles and what they are made of.
fn file(shapes: Vec<(String, Vec<(Vec<Vertex>, Vec<u32>)>)>) -> Vec<u8> {
    let (mut bin, mut views, mut lists): (Vec<u8>, Vec<Value>, Vec<Value>) = Default::default();
    let mut list = |d: Vec<u8>, kind: u32, of: &str, size: usize, norm: bool| {
        views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": d.len() }));
        lists.push(json!({ "bufferView": views.len() - 1, "componentType": kind, "count": d.len() / size, "type": of, "normalized": norm }));
        bin.extend(d);
        bin.resize(bin.len().next_multiple_of(4), 0);
        lists.len() - 1
    };
    let (mut nodes, mut meshes, mut used) = (vec![], vec![], vec![]);
    for (name, parts) in shapes {
        nodes.push(json!({ "name": name, "mesh": meshes.len() }));
        let mut prims = vec![];
        for (m, (v, i)) in parts.into_iter().enumerate().filter(|p| !p.1 .1.is_empty()) {
            let mat = used.iter().position(|u| *u == m).unwrap_or_else(|| {
                used.push(m);
                used.len() - 1
            });
            let pos = list(v.iter().flat_map(|v| v.pos).flat_map(f32::to_le_bytes).collect(), 5126, "VEC3", 12, false);
            let nrm = list(v.iter().flat_map(|v| v.nrm).flat_map(f32::to_le_bytes).collect(), 5126, "VEC3", 12, false);
            let uv = list(v.iter().flat_map(|v| v.uv).flat_map(f32::to_le_bytes).collect(), 5126, "VEC2", 8, false);
            let col = list(v.iter().flat_map(|v| v.col).collect(), 5121, "VEC4", 4, true);
            let idx = if v.len() < 65536 {
                list(i.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect(), 5123, "SCALAR", 2, false)
            } else {
                list(i.iter().flat_map(|i| i.to_le_bytes()).collect(), 5125, "SCALAR", 4, false)
            };
            prims.push(json!({ "attributes": { "POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv, "COLOR_0": col }, "indices": idx, "material": mat }));
        }
        meshes.push(json!({ "primitives": prims }));
    }
    let mats: Vec<Value> = used
        .into_iter()
        .map(|m| {
            let (tex, c, rough, coat) = MATS[m];
            let glow = shine(m);
            let mut v = json!({
                "name": format!("home{m}"),
                "pbrMetallicRoughness": { "baseColorFactor": [c[0], c[1], c[2], 1.0], "roughnessFactor": rough, "metallicFactor": 0.0 },
                "emissiveFactor": [glow, glow, glow],
                "extensions": { "KHR_materials_clearcoat": { "clearcoatFactor": coat } },
            });
            if let Some(t) = tex {
                v["extras"] = json!({ "surface": NAMES[t as usize] });
            }
            v
        })
        .collect();
    let mut text = serde_json::to_vec(&json!({
        "asset": { "version": "2.0" }, "nodes": nodes, "meshes": meshes, "materials": mats, "accessors": lists, "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }],
    }))
    .unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let word = |n: usize| (n as u32).to_le_bytes();
    [b"glTF", &word(2)[..], &word(28 + text.len() + bin.len()), &word(text.len()), b"JSON", &text, &word(bin.len()), b"BIN\0", &bin].concat()
}

/// Writes all of them.
pub fn write(pack: impl Fn(&[u8]) -> Vec<u8> + Sync, squeeze: impl Fn(&[u8]) -> Vec<u8> + Sync) {
    let make = |lod, winter, f: &dyn Fn(&mut Make)| {
        let mut s = Make { m: Mat4::IDENTITY, lod, winter, parts: vec![Default::default(); MATS.len()] };
        f(&mut s);
        s.parts
    };
    let (pack, squeeze) = (&pack, &squeeze);
    let one = |(name, a, b, high, body): &(&str, f64, f64, f64, Body)| {
        let winter = name.ends_with("_se") || name.contains("_se_");
        let shape = |lod| (format!("{name}_LOD{lod}"), make(lod, winter, &|s| build(name, [*a as f32, *b as f32], *high as f32, s)));
        let to = format!("assets/buildings/{name}");
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(format!("{to}/body.model"), pack(&file((0..3).map(shape).collect()))).unwrap();
        let body = serde_json::to_string(body).unwrap();
        std::fs::write(format!("{to}/home.json.br"), squeeze(format!("{{\"half\": [{a}, {b}], \"high\": {high}, \"body\": {body}}}\n").as_bytes())).unwrap();
    };
    std::thread::scope(|s| HOMES.chunks(HOMES.len().div_ceil(8)).for_each(|l| {
        s.spawn(move || l.iter().for_each(one));
    }));
    // What grows in a desert.
    let plant = |name: &str| (name.to_string(), make(1, false, &|s| if name == "agave" { agave(s) } else { bush(s, name == "bush_dry_b") }));
    std::fs::write("assets/veg/dry.model", pack(&file(["bush_dry_a", "bush_dry_b", "agave"].map(plant).into()))).unwrap();
}
/// Draws the surfaces as PNG files, to be packed with `cwebp -lossless -z 9` into `assets/surfaces`.
pub fn pictures(to: &str) {
    for (t, name) in TEXTURES.iter().zip(NAMES) {
        for (p, end) in picture(*t).into_iter().zip(["", "_n"]) {
            image::RgbaImage::from_raw(p.w, p.h, p.data).unwrap().save(format!("{to}/{name}{end}.png")).unwrap();
        }
    }
}
