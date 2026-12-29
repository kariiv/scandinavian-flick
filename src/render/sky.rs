//! The picture of the sky, painted once when a stage is loaded: sunlight scattered in the air, clouds, moon and stars.
//! It has always the same size and form, whatever is in it, so it costs nothing while driving.
use super::light::{pale, Condition};
use super::tex::Img;
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

const W: usize = 2048;
const H: usize = 576;
/// The part of a half turn, from straight up to a little below the horizon, that is in the picture.
const DOWN: f32 = 0.5625;

// The air: scattering and swallowing of red, green and blue per kilometre at sea level.
const EARTH: f32 = 6371.0;
const TOP: f32 = 80.0;
const RAY: Vec3 = Vec3::new(0.005802, 0.013558, 0.0331);
const MIE: f32 = 0.003996;
const OZONE: Vec3 = Vec3::new(0.00065, 0.001881, 0.000085);
const TN: [usize; 2] = [64, 128];
const MN: usize = 24;

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn exp(v: Vec3) -> Vec3 {
    Vec3::new(v.x.exp(), v.y.exp(), v.z.exp())
}
fn hg(mu: f32, g: f32) -> f32 {
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * mu).powf(1.5))
}
/// Work shared by all cores: one value for each number below `n`.
fn many<T: Send + Default + Clone>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); n];
    let k = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::Mutex::new(out.iter_mut().enumerate());
    std::thread::scope(|s| {
        for _ in 0..k {
            s.spawn(|| loop {
                let Some((i, o)) = next.lock().unwrap().next() else { return };
                *o = f(i);
            });
        }
    });
    out
}

pub struct Air {
    /// Dust in it: 1 is very clean.
    dust: f32,
    /// How much light gets through to a height, from a direction.
    through: Vec<Vec3>,
    /// Light that was scattered more than once.
    more: Vec<Vec3>,
}
impl Air {
    pub fn new(dust: f32) -> Air {
        let mut a = Air { dust, through: vec![], more: vec![] };
        a.through = many(TN[0] * TN[1], |i| {
            let (h, mu) = Air::spot(i % TN[0], i / TN[0]);
            a.gone(h, mu)
        });
        a.more = many(MN * MN, |i| {
            let h = ((i % MN) as f32 / (MN - 1) as f32).powi(2) * 40.0;
            a.bounce(h, (i / MN) as f32 / (MN - 1) as f32 * 1.4 - 0.4)
        });
        a
    }
    fn spot(i: usize, j: usize) -> (f32, f32) {
        let m = j as f32 / (TN[1] - 1) as f32 * 2.0 - 1.0;
        ((i as f32 / (TN[0] - 1) as f32).powi(2) * TOP, m * m.abs())
    }
    /// Molecules, dust and ozone at a height, against sea level.
    fn dense(h: f32) -> [f32; 3] {
        [(-h / 8.0).exp(), (-h / 1.2).exp(), (1.0 - (h - 25.0).abs() / 15.0).max(0.0)]
    }
    fn stop(&self, d: [f32; 3]) -> Vec3 {
        RAY * d[0] + Vec3::splat(MIE * 1.11 * self.dust * d[1]) + OZONE * d[2]
    }
    /// Kilometres to the end of the air, and whether the ground is in the way.
    fn far(h: f32, mu: f32) -> (f32, bool) {
        let r = EARTH + h;
        let hit = r * r * (mu * mu - 1.0) + EARTH * EARTH;
        if mu < 0.0 && hit > 0.0 {
            return (-r * mu - hit.sqrt(), true);
        }
        let t = EARTH + TOP;
        (-r * mu + (r * r * (mu * mu - 1.0) + t * t).max(0.0).sqrt(), false)
    }
    fn up(h: f32, mu: f32, t: f32) -> f32 {
        let r = EARTH + h;
        // Without taking large numbers from each other.
        let q = t * t + 2.0 * r * mu * t;
        h + q / ((r * r + q).sqrt() + r)
    }
    fn gone(&self, h: f32, mu: f32) -> Vec3 {
        let (far, hit) = Air::far(h, mu);
        if hit {
            return Vec3::ZERO;
        }
        const N: usize = 48;
        let mut sum = Vec3::ZERO;
        for i in 0..N {
            let (a, b) = ((i as f32 / N as f32).powi(2) * far, ((i + 1) as f32 / N as f32).powi(2) * far);
            sum += self.stop(Air::dense(Air::up(h, mu, (a + b) / 2.0))) * (b - a);
        }
        exp(-sum)
    }
    /// The part of the sunlight that arrives.
    pub fn through(&self, h: f32, mu: f32) -> Vec3 {
        let x = (h.max(0.0) / TOP).sqrt().min(1.0) * (TN[0] - 1) as f32;
        let y = (mu.abs().sqrt() * mu.signum() + 1.0) / 2.0 * (TN[1] - 1) as f32;
        table(&self.through, TN[0], TN[1], x, y)
    }
    fn more(&self, h: f32, mu: f32) -> Vec3 {
        table(&self.more, MN, MN, (h.max(0.0) / 40.0).sqrt() * (MN - 1) as f32, (mu + 0.4) / 1.4 * (MN - 1) as f32)
    }
    fn bounce(&self, h: f32, sun: f32) -> Vec3 {
        let (mut light, mut again) = (Vec3::ZERO, Vec3::ZERO);
        const D: usize = 48;
        let s = Vec3::new((1.0 - sun * sun).max(0.0).sqrt(), sun, 0.0);
        for k in 0..D {
            let y = 1.0 - 2.0 * (k as f32 + 0.5) / D as f32;
            let (r, a) = ((1.0 - y * y).sqrt(), k as f32 * 2.3999632);
            let d = Vec3::new(r * a.cos(), y, r * a.sin());
            let (far, hit) = Air::far(h, y);
            let (mut open, n) = (Vec3::ONE, 16);
            for i in 0..n {
                let (a, b) = ((i as f32 / n as f32).powi(2) * far, ((i + 1) as f32 / n as f32).powi(2) * far);
                let t = (a + b) / 2.0;
                let (p, q) = (Air::up(h, y, t), self.sun_at(h, d, s, t));
                let e = Air::dense(p);
                let (stop, scatter) = (self.stop(e), RAY * e[0] + Vec3::splat(MIE * self.dust * e[1]));
                let pass = exp(-stop * (b - a));
                let part = scatter * (Vec3::ONE - pass) / stop * open;
                light += part * self.through(p, q) / (4.0 * PI);
                again += part;
                open *= pass;
            }
            if hit {
                // The ground gives a little back.
                light += open * self.through(0.0, sun) * sun.max(0.0) * 0.2 / PI;
            }
        }
        light / D as f32 / (Vec3::ONE - again / D as f32)
    }
    /// How high the sun stands from a point on a line of sight.
    fn sun_at(&self, h: f32, d: Vec3, s: Vec3, t: f32) -> f32 {
        let p = Vec3::new(d.x * t, EARTH + h + d.y * t, d.z * t);
        p.normalize().dot(s)
    }
    /// The clear sky for a sun of strength 1.
    pub fn sky(&self, d: Vec3, s: Vec3) -> Vec3 {
        let h = 0.3;
        let d = Vec3::new(d.x, d.y.max(0.0), d.z).normalize();
        let (far, _) = Air::far(h, d.y);
        let mu = d.dot(s);
        let ray = 3.0 / (16.0 * PI) * (1.0 + mu * mu);
        let mie = hg(mu, 0.76);
        let (mut sum, mut open) = (Vec3::ZERO, Vec3::ONE);
        const N: usize = 36;
        for i in 0..N {
            let (a, b) = ((i as f32 / N as f32).powi(2) * far, ((i + 1) as f32 / N as f32).powi(2) * far);
            let t = (a + b) / 2.0;
            let (p, q) = (Air::up(h, d.y, t), self.sun_at(h, d, s, t));
            let e = Air::dense(p);
            let (stop, r, m) = (self.stop(e), RAY * e[0], MIE * self.dust * e[1]);
            let pass = exp(-stop * (b - a));
            let got = (r * ray + Vec3::splat(m * mie)) * self.through(p, q) + (r + Vec3::splat(m)) * self.more(p, q);
            sum += open * got * (Vec3::ONE - pass) / stop;
            open *= pass;
        }
        sum
    }
    /// Light on level ground from the whole clear sky.
    pub fn dome(&self, s: Vec3) -> Vec3 {
        const N: usize = 48;
        (0..N)
            .map(|k| {
                let y = (k as f32 + 0.5) / N as f32;
                let (r, a) = ((1.0 - y * y).sqrt(), k as f32 * 2.3999632);
                self.sky(Vec3::new(r * a.cos(), y, r * a.sin()), s) * y
            })
            .sum::<Vec3>()
            * TAU
            / N as f32
    }
}
fn table(t: &[Vec3], w: usize, h: usize, x: f32, y: f32) -> Vec3 {
    let (x, y) = (x.clamp(0.0, w as f32 - 1.001), y.clamp(0.0, h as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let at = |i: usize, j: usize| t[j * w + i];
    at(i, j).lerp(at(i + 1, j), u).lerp(at(i, j + 1).lerp(at(i + 1, j + 1), u), v)
}

// ---- clouds ----
fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f);
    n = (n ^ n >> 13).wrapping_mul(0x5bd1e995);
    n = (n ^ n >> 15).wrapping_mul(0x27d4eb2d);
    ((n ^ n >> 16) & 0xffffff) as f32 / 16777216.0
}
fn noise(p: Vec3) -> f32 {
    let f = p.floor();
    let u = p - f;
    let u = u * u * (Vec3::splat(3.0) - 2.0 * u);
    let (x, y, z) = (f.x as i32, f.y as i32, f.z as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y: i32, z: i32| mix(hash(x, y, z), hash(x + 1, y, z), u.x);
    mix(mix(row(y, z), row(y + 1, z), u.y), mix(row(y, z + 1), row(y + 1, z + 1), u.y), u.z)
}
fn rough(mut p: Vec3, n: usize) -> f32 {
    let (mut s, mut a, mut w) = (0.0, 0.5, 0.0);
    for _ in 0..n {
        s += a * noise(p);
        w += a;
        a *= 0.5;
        // Turned, so that the grid does not show.
        p = Vec3::new(p.x * 1.62 + p.z * 1.18, p.y * 2.0 + 17.3, p.z * 1.62 - p.x * 1.18);
    }
    s / w
}

struct Clouds<'a> {
    air: &'a Air,
    at: Vec3,
    /// How much of the sky heaps and fleece cover.
    heaps: f32,
    fleece: f32,
}
const BASE: f32 = 1.5;
const TALL: f32 = 1.1;
const HIGH: f32 = 5.6;
impl Clouds<'_> {
    fn ground(&self, p: Vec3) -> f32 {
        let q = Vec3::new(p.x, 0.0, p.z) + self.at;
        rough(q / 5.5, 3) + self.heaps - 1.0
    }
    fn heap(&self, p: Vec3, here: f32) -> f32 {
        let y = (p.y - BASE) / TALL;
        if !(0.0..1.0).contains(&y) {
            return 0.0;
        }
        // Flat below, round on top.
        let v = here * 2.4 - y * y * 0.62 + 0.06;
        if v <= 0.0 {
            return 0.0;
        }
        let q = (p + self.at) / 0.85;
        (step(0.0, 0.07, y) * (v - (1.0 - rough(q, 4)) * 0.52)).max(0.0) * 3.2
    }
    /// Light of the clouds in a direction, and how much of what is behind them is seen. `suns`: where from and how strong.
    fn look(&self, d: Vec3, suns: &[(Vec3, Vec3)], dome: Vec3) -> (Vec3, f32) {
        let (mut sum, mut open) = (Vec3::ZERO, 1.0f32);
        // Where a line of sight comes to a height, over the round earth.
        let reach = |h: f32| {
            let b = EARTH * d.y;
            2.0 * EARTH * h / (b + (b * b + 2.0 * EARTH * h).sqrt())
        };
        let lit: Vec<(Vec3, Vec3, f32)> = suns
            .iter()
            .map(|(s, e)| {
                let mu = d.dot(*s);
                (*s, *e * pale(self.air.through(2.2, s.y), 0.45), 0.62 * hg(mu, 0.72) + 0.38 * hg(mu, -0.12) + 0.035)
            })
            .collect();
        let (a, b) = (reach(BASE), reach(BASE + TALL));
        let flat = |t: f32| Vec3::new(d.x * t, 0.0, d.z * t);
        if a < 90.0 && self.heaps > 0.0 {
            const N: usize = 20;
            let dt = (b - a) / N as f32;
            for i in 0..N {
                let k = (i as f32 + 0.5) / N as f32;
                let p = flat(a + (b - a) * k) + Vec3::Y * (BASE + TALL * k);
                let here = self.ground(p);
                if here <= -0.03 {
                    continue;
                }
                let v = self.heap(p, here);
                if v <= 0.01 {
                    continue;
                }
                let pass = (-v * dt.min(0.5) * 5.0).exp();
                let y = (p.y - BASE) / TALL;
                let mut c = dome / PI * (0.38 + 0.5 * y);
                for (s, e, f) in &lit {
                    let mut deep = 0.0;
                    for j in 0..3 {
                        let q = p + *s * (0.1 + 0.22 * j as f32);
                        deep += self.heap(q, self.ground(q)) * 0.2;
                    }
                    let o = deep * 5.0;
                    c += *e * *f * ((-o).exp() + 0.42 * (-o * 0.3).exp()) * (1.0 - 0.55 * (-v * 3.0).exp()) * 2.2;
                }
                let aloft = (-(a + (b - a) * k) / 55.0).exp();
                sum += c * open * (1.0 - pass) * aloft;
                open *= 1.0 - (1.0 - pass) * aloft;
                if open < 0.02 {
                    break;
                }
            }
        }
        let t = reach(HIGH);
        if t < 260.0 && self.fleece > 0.0 && open > 0.02 {
            let p = flat(t) + self.at * 3.0;
            let q = Vec3::new(p.x * 0.8 + p.z * 0.6, 0.0, p.z * 0.8 - p.x * 0.6);
            let cover = rough(Vec3::new(q.x / 17.0, 3.0, q.z / 30.0), 4) + self.fleece - 1.0;
            if cover > 0.0 {
                let wool = rough(Vec3::new(q.x / 1.5, 9.0, q.z / 2.3), 4);
                let hair = rough(Vec3::new(q.x / 1.3, 1.0, q.z / 11.0), 4);
                let v = step(0.3, 0.75, wool * 0.62 + hair * 0.3 + cover * 0.9 - 0.12) * step(0.0, 0.3, cover);
                let k = v * 0.86 * (-t / 170.0).exp();
                let mut c = dome / PI * 0.62;
                for (s, _, f) in &lit {
                    let e = suns.iter().find(|x| x.0 == *s).unwrap().1 * pale(self.air.through(HIGH, s.y), 0.45);
                    c += e * *f * (1.75 - 0.75 * v);
                }
                sum += c * open * k;
                open *= 1.0 - k;
            }
        }
        (sum, open)
    }
}

/// The picture, with the strength of its brightest colour.
pub fn paint(c: &Condition) -> (Img, f32) {
    let k = c.overcast;
    let clouds = {
        let r = |i: i32| hash(c.seed as i32, i, 77);
        let at = Vec3::new(r(0) * 900.0, 0.0, r(1) * 900.0);
        Clouds { air: &c.air, at, heaps: 0.42 + 0.1 * r(2), fleece: 0.4 + 0.24 * r(3) }
    };
    let suns: Vec<(Vec3, Vec3)> = [(c.true_sun, c.power), (c.moon, c.moonlight)].into_iter().filter(|s| s.1.max_element() > 0.0).collect();
    // The clear sky is smooth: a coarse table over the way round from each light and the height is enough.
    const A: usize = 97;
    const R: usize = 192;
    let up = |v: f32| (0.5 - v * DOWN) * PI;
    let high = |j: usize| up(j as f32 / (R - 1) as f32 * 0.5 / DOWN);
    let tables: Vec<(f32, Vec<Vec3>)> = suns
        .iter()
        .map(|(s, e)| {
            let el = s.y.clamp(-1.0, 1.0).asin();
            let t = many(A * R, |i| {
                let (a, y) = ((i % A) as f32 / (A - 1) as f32 * PI, high(i / A));
                c.air.sky(Vec3::new(y.cos() * a.cos(), y.sin(), y.cos() * a.sin()), Vec3::new(el.cos(), el.sin(), 0.0)) * *e
            });
            (s.z.atan2(s.x), t)
        })
        .collect();
    let clear = |az: f32, el: f32| -> Vec3 {
        let y = (0.5 - el.max(0.0) / PI) / 0.5 * (R - 1) as f32;
        tables
            .iter()
            .map(|(a, t)| {
                let w = ((az - a + PI).rem_euclid(TAU) - PI).abs();
                table(t, A, R, w / PI * (A - 1) as f32, y)
            })
            .sum::<Vec3>()
    };
    let dome = c.dome;
    let grey = dome.lerp(Vec3::splat(dome.element_sum() / 3.0) * Vec3::new(0.93, 0.98, 1.09), 0.75);
    let stars = step(-5.0, -11.0, c.el);
    let rows: Vec<Vec<Vec3>> = many(H, |j| {
        let el = up((j as f32 + 0.5) / H as f32);
        // A dull mirror of the sky below the horizon, hardly ever seen.
        let (el, dim) = if el < 0.0 { (-el, 0.8) } else { (el, 1.0) };
        (0..W)
            .map(|i| {
                let az = ((i as f32 + 0.5) / W as f32 - 0.5) * TAU;
                let d = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
                let mut l = clear(az, el);
                if stars > 0.0 {
                    l += star(d, 1.0 / (H as f32)) * stars * 0.09;
                }
                if k < 0.98 {
                    let (cl, open) = clouds.look(d, &suns, dome);
                    l = l * open + cl;
                }
                if k > 0.02 {
                    let n = rough(d * 2.3 + clouds.at, 4);
                    let mut g = grey * 0.42 * (0.86 + 0.34 * d.y) * (0.72 + 0.56 * n);
                    for (s, e) in &suns {
                        let m = d.dot(*s).max(0.0);
                        g += *e * c.air.through(1.0, s.y) * (0.012 * m.powi(6) + 0.05 * m.powi(60)) * c.direct.max(0.1);
                    }
                    l = l.lerp(g, k);
                }
                l * dim
            })
            .collect()
    });
    // Eight bits have to do: nothing beside the sun is brighter than so many times the middle.
    let all = rows.iter().take(H * 8 / 9).flatten();
    let mean = all.clone().map(|v| v.element_sum()).sum::<f32>() / 3.0 / (W * H * 8 / 9) as f32;
    let most = all.map(|v| v.max_element()).fold(0.0, f32::max);
    let scale = most.min(mean * 14.0).max(1e-5);
    let mut data = Vec::with_capacity(W * H * 4);
    for (j, r) in rows.iter().enumerate() {
        for (i, v) in r.iter().enumerate() {
            // Hides the steps between neighbouring shades.
            let n = hash(i as i32, j as i32, 5) - 0.5;
            data.extend((*v / scale).to_array().map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.4) * 255.0 + 0.5 + n * 0.9) as u8));
            data.push(255);
        }
    }
    (Img { w: W as u32, h: H as u32, data }, scale)
}

fn star(d: Vec3, px: f32) -> Vec3 {
    let p = d * 95.0;
    let f = p.round();
    let (x, y, z) = (f.x as i32, f.y as i32, f.z as i32);
    let h = hash(x, y, z);
    if h > 0.055 {
        return Vec3::ZERO;
    }
    let o = Vec3::new(hash(x, y, z + 991), hash(x + 991, y, z), hash(x, y + 991, z)) - 0.5;
    let at = (f + o * 0.6).normalize();
    let r = Vec2::new(at.distance(d) / (px * 1.6), 0.0).length();
    let b = (h / 0.055).powi(7) * 1.6 + 0.12;
    Vec3::new(1.0, 0.97, 0.93).lerp(Vec3::new(0.8, 0.9, 1.1), hash(z, x, y)) * b * (-r * r).exp()
}
