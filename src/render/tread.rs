//! What cars leave behind beside the road: plants pressed down, turf torn up. It stays until the next start.
use crate::data::Car;
use crate::stage::{surf, Stage};
use glam::{Quat, Vec2, Vec3};
use std::collections::HashMap;

/// Squares as large as those of the plants, metres.
const SIZE: f32 = super::plants::SIZE as f32;
/// Cells of turf and of plants along a square.
const TURF: usize = 128;
const BEND: usize = 32;
/// Squares along the part of the stage that is on the graphics card.
const WIDE: i32 = 16;
const MIPS: u32 = 4;

type Key = (i32, i32);

struct Square {
    /// Pressed down, torn.
    turf: Vec<[u8; 2]>,
    /// How far down, which way (x, z), and how the ground rises that way.
    bend: Vec<[i8; 4]>,
    changed: bool,
}
impl Square {
    fn new() -> Square {
        Square { turf: vec![[0; 2]; TURF * TURF], bend: vec![[0; 4]; BEND * BEND], changed: true }
    }
}

/// Where a car was last.
struct Last {
    pos: Vec3,
    wheels: [Option<Vec2>; 4],
}

#[derive(Default)]
pub struct Tread {
    squares: HashMap<Key, Square>,
    last: HashMap<u32, Last>,
}

fn split(v: f32, n: usize) -> (i32, usize) {
    let a = (v / SIZE).floor();
    (a as i32, (((v / SIZE - a) * n as f32) as usize).min(n - 1))
}

impl Tread {
    pub fn is_empty(&self) -> bool {
        self.squares.is_empty()
    }
    pub fn clear(&mut self) {
        self.squares.clear();
        self.last.clear();
    }
    /// The car was put somewhere else.
    pub fn moved(&mut self, id: u32) {
        self.last.remove(&id);
    }
    pub fn knows(&self, key: Key) -> bool {
        self.squares.contains_key(&key)
    }

    /// For a plant: which way it lies, as long as it is pressed down, and the slope that way.
    pub fn bent(&self, x: f32, z: f32) -> [f32; 3] {
        let ((a, i), (b, j)) = (split(x, BEND), split(z, BEND));
        let Some(q) = self.squares.get(&(a, b)) else { return [0.0; 3] };
        let [k, dx, dz, up] = q.bend[j * BEND + i].map(|v| v as f32 / 127.0);
        [dx * k, dz * k, up * 2.0]
    }

    /// A car drove on to `pos`. How much each wheel slides, if it is on the ground; guessed from the way the car moves if it is not known.
    pub fn drive(&mut self, s: &Stage, id: u32, pos: [f64; 3], quat: [f64; 4], car: &Car, slides: Option<[Option<f64>; 4]>, dt: f32) {
        let (p, q) = (Vec3::from(pos.map(|v| v as f32)), Quat::from_array(quat.map(|v| v as f32)));
        let Some(was) = self.last.get(&id) else {
            self.last.insert(id, Last { pos: p, wheels: [None; 4] });
            return;
        };
        let step = p - was.pos;
        let way = Vec2::new(step.x, step.z);
        if way.length() < 0.08 {
            return;
        }
        let (from, mut wheels) = (was.pos, was.wheels);
        // Faster than any car: it was put there.
        if step.length() > 6.0 {
            wheels = [None; 4];
        } else {
            let half = Vec2::new(car.body.w as f32, car.body.l as f32) / 2.0;
            let off = |v: Vec3| {
                let g = s.ground(v.x as f64, v.z as f64);
                (matches!(g.surf, surf::GRASS | surf::DEEP_SNOW), g.h as f32)
            };
            let beside = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                .iter()
                .any(|(x, z)| off(p + q * Vec3::new(x * half.x, 0.0, z * half.y)).0);
            if beside && p.y - off(p).1 < 0.5 {
                self.press(s, from, step, q, half, car.track_f as f32 / 2.0);
            }
            let dir = way.normalize();
            for (i, last) in wheels.iter_mut().enumerate() {
                let side = if i & 1 == 1 { -1.0 } else { 1.0 };
                let (track, z) = if i > 1 { (car.track_r, -0.5) } else { (car.track_f, 0.5) };
                let w = p + q * Vec3::new(side * track as f32 / 2.0, 0.0, z * car.wheelbase as f32);
                let (soft, h) = off(w);
                let down = slides.map_or(w.y - h < 0.22, |l| l[i].is_some());
                if !soft || !down {
                    *last = None;
                    continue;
                }
                let at = Vec2::new(w.x, w.z);
                let slide = slides.map_or_else(
                    || {
                        let left = q * Vec3::X;
                        (dir.dot(Vec2::new(left.x, left.z)) * way.length() / dt.max(0.004)).abs()
                    },
                    |l| l[i].unwrap_or(0.0).abs() as f32,
                );
                if let Some(l) = *last {
                    let torn = 0.4 + ((slide - 0.8) / 6.0).clamp(0.0, 0.6);
                    self.roll(l, at, car.wheel.width as f32 * 0.55, torn);
                }
                *last = Some(at);
            }
        }
        self.last.insert(id, Last { pos: p, wheels });
    }

    /// The body goes over the plants.
    fn press(&mut self, s: &Stage, from: Vec3, step: Vec3, q: Quat, half: Vec2, track: f32) {
        let cell = SIZE / BEND as f32;
        let r = half.length();
        let (left, ahead) = (q * Vec3::X, q * Vec3::Z);
        let (left, ahead) = (Vec2::new(left.x, left.z), Vec2::new(ahead.x, ahead.z));
        let way = Vec2::new(step.x, step.z).normalize();
        let n = (step.length() / 0.5).ceil().max(1.0);
        for i in 1..=n as usize {
            let c = from + step * (i as f32 / n);
            let c = Vec2::new(c.x, c.z);
            let low = ((c - r) / cell).floor();
            let high = ((c + r) / cell).floor();
            for b in low.y as i32..=high.y as i32 {
                for a in low.x as i32..=high.x as i32 {
                    let at = (Vec2::new(a as f32, b as f32) + 0.5) * cell;
                    let (x, z) = ((at - c).dot(left), (at - c).dot(ahead));
                    if x.abs() > half.x + 0.1 || z.abs() > half.y {
                        continue;
                    }
                    let k = if (x.abs() - track).abs() < 0.3 { 1.0 } else { 0.78f32 };
                    let ((sa, i), (sb, j)) = (split(at.x, BEND), split(at.y, BEND));
                    let v = &mut self.squares.entry((sa, sb)).or_insert_with(Square::new).bend[j * BEND + i];
                    if k * 127.0 < v[0] as f32 + 5.0 {
                        continue;
                    }
                    // Along the way of the car and a little out from under it.
                    let d = (way + left * (x / half.x * 0.45)).normalize_or(way);
                    let g = s.ground(at.x as f64, at.y as f64);
                    let up = -(g.nx as f32 * d.x + g.nz as f32 * d.y) / (g.ny as f32).max(0.3);
                    *v = [k, d.x, d.y, up / 2.0].map(|v| (v.clamp(-1.0, 1.0) * 127.0).round() as i8);
                }
            }
        }
    }

    /// A wheel goes from one place to another.
    fn roll(&mut self, a: Vec2, b: Vec2, half: f32, torn: f32) {
        let cell = SIZE / TURF as f32;
        let (d, r) = (b - a, half + cell);
        let len = d.length_squared().max(1e-6);
        let low = ((a.min(b) - r) / cell).floor();
        let high = ((a.max(b) + r) / cell).floor();
        for z in low.y as i32..=high.y as i32 {
            for x in low.x as i32..=high.x as i32 {
                let at = (Vec2::new(x as f32, z as f32) + 0.5) * cell;
                let gap = (at - a - d * ((at - a).dot(d) / len).clamp(0.0, 1.0)).length();
                let k = ((r - gap) / cell).clamp(0.0, 1.0);
                if k <= 0.0 {
                    continue;
                }
                let ((sa, i), (sb, j)) = (split(at.x, TURF), split(at.y, TURF));
                let q = self.squares.entry((sa, sb)).or_insert_with(Square::new);
                let v = &mut q.turf[j * TURF + i];
                let new = [k, k * torn].map(|v| (v * 255.0) as u8);
                if new[0] > v[0] || new[1] > v[1] {
                    *v = [v[0].max(new[0]), v[1].max(new[1])];
                    q.changed = true;
                }
            }
        }
    }
}

/// The squares around the camera on the graphics card. Every square has its fixed place in the picture,
/// which repeats every `SPAN` metres.
pub struct Sheet {
    tex: wgpu::Texture,
    /// What is in each place.
    held: Vec<Option<Key>>,
}
/// In no stage.
const UNKNOWN: Option<Key> = Some((i32::MAX, i32::MAX));

impl Sheet {
    pub fn new(d: &wgpu::Device) -> Sheet {
        let n = TURF as u32 * WIDE as u32;
        let tex = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("tread"),
            size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Sheet { tex, held: vec![None; (WIDE * WIDE) as usize] }
    }
    pub fn view(&self) -> wgpu::TextureView {
        self.tex.create_view(&Default::default())
    }
    /// Another drive's traces are to be shown.
    pub fn forget(&mut self) {
        self.held.fill(UNKNOWN);
    }
    pub fn update(&mut self, q: &wgpu::Queue, t: &mut Tread, eye: Vec3) {
        let mid = [eye.x, eye.z].map(|v| (v / SIZE).round() as i32 - WIDE / 2);
        for i in 0..WIDE * WIDE {
            let place = [i % WIDE, i / WIDE];
            let [a, b] = std::array::from_fn(|k| mid[k] + (place[k] - mid[k]).rem_euclid(WIDE));
            let held = &mut self.held[i as usize];
            let square = t.squares.get_mut(&(a, b));
            let want = square.is_some().then_some((a, b));
            if *held == want && !square.as_ref().is_some_and(|s| s.changed) {
                continue;
            }
            *held = want;
            let mut data = match square {
                Some(s) => {
                    s.changed = false;
                    s.turf.clone()
                }
                None => vec![[0; 2]; TURF * TURF],
            };
            let mut n = TURF;
            for mip in 0..MIPS {
                if mip > 0 {
                    let from = |x: usize, y: usize, k: usize| data[y * n + x][k] as u16;
                    let m = n / 2;
                    data = (0..m * m)
                        .map(|i| {
                            let (x, y) = (i % m * 2, i / m * 2);
                            std::array::from_fn(|k| ((from(x, y, k) + from(x + 1, y, k) + from(x, y + 1, k) + from(x + 1, y + 1, k)) / 4) as u8)
                        })
                        .collect();
                    n = m;
                }
                let e = n as u32;
                let mut to = self.tex.as_image_copy();
                to.mip_level = mip;
                to.origin = wgpu::Origin3d { x: place[0] as u32 * e, y: place[1] as u32 * e, z: 0 };
                let lay = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(e * 2), rows_per_image: Some(e) };
                q.write_texture(to, bytemuck::cast_slice(&data), lay, wgpu::Extent3d { width: e, height: e, depth_or_array_layers: 1 });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::car;
    use crate::stage::Course;

    /// Drives along the stage so far from the middle of the road, in steps of so many metres.
    fn along(t: &mut Tread, s: &Stage, id: u32, out: f64, step: f64) {
        for k in 0..(60.0 / step) as usize {
            let at = 700.0 + k as f64 * step;
            let (i, f) = (at as usize, at.fract());
            let mix = |v: &[f32]| v[i] as f64 * (1.0 - f) + v[i + 1] as f64 * f;
            let (tx, tz) = (mix(&s.tx), mix(&s.tz));
            let d = s.hw[i] as f64 + out;
            let (x, z) = (mix(&s.x) - tz * d, mix(&s.z) + tx * d);
            let g = s.ground(x, z);
            let up = Quat::from_rotation_arc(Vec3::Y, Vec3::new(g.nx as f32, g.ny as f32, g.nz as f32));
            let q = up * Quat::from_rotation_y(tx.atan2(tz) as f32);
            t.drive(s, id, [x, g.h, z], q.to_array().map(|v| v as f64), car("halden"), None, (step / 30.0) as f32);
        }
    }
    fn sums(t: &Tread) -> [f64; 2] {
        let turf = t.squares.values().flat_map(|q| &q.turf).map(|v| v[0] as f64 / 255.0).sum();
        [turf, t.squares.values().flat_map(|q| &q.bend).filter(|v| v[0] > 0).count() as f64]
    }

    #[test]
    fn tracks() {
        for course in [Course::of("forest"), Course::of("snow")] {
            let s = Stage::build(course, false, true);
            let mut t = Tread::default();
            along(&mut t, &s, 0, -2.6, 0.5);
            assert!(t.is_empty(), "tracks on the road");
            let clock = std::time::Instant::now();
            along(&mut t, &s, 0, 2.5, 0.5);
            let took = clock.elapsed().as_secs_f64() / 120.0;
            let slow = sums(&t);
            // Two ruts, 60 m long; plants as wide as the car.
            let cell = (SIZE / TURF as f32).powi(2) as f64;
            let wide = slow[0] * cell / 60.0 / 2.0;
            assert!((0.2..0.6).contains(&wide), "a rut {wide:.2} m wide");
            assert!((400.0..620.0).contains(&slow[1]), "{} cells of plants", slow[1]);
            println!("{}: ruts {wide:.2} m wide, {:.0} us a step, {} squares", s.name, took * 1e6, t.squares.len());
            // A jump to another place draws no line; the same way again changes hardly anything.
            along(&mut t, &s, 0, 2.5, 0.5);
            assert!((sums(&t)[0] / slow[0] - 1.0).abs() < 0.02);
            // Few pictures a second leave the same.
            let mut u = Tread::default();
            along(&mut u, &s, 3, 2.5, 2.0);
            for (a, b) in sums(&u).iter().zip(slow) {
                assert!((a / b - 1.0).abs() < 0.12, "{a} and {b}");
            }
            t.clear();
            assert!(t.is_empty());
        }
    }
}
