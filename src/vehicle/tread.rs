//! Tyres against stumps, rocks and posts: a wheel either rolls over one or is stopped by it.
use super::frame::{Frame, Ob, MAX_OBS};
use super::{Blow, EventKind, Vehicle};
use crate::jsmath::*;

const OVER: f64 = 0.215;
const SIDE: f64 = 0.075;
const NEAR: f64 = 0.15;
const ROUND: f64 = 0.1;
const RIM: f64 = 2e6;
const BACK: f64 = 0.35;
const CRUSH: f64 = 16e4;
const LOUD: f64 = 8.0;

/// Names an obstacle from one step to the next.
fn key(o: &Ob) -> (usize, Option<usize>) {
    (if o.ghost.is_some() { 0 } else { o.solid }, o.ghost)
}

#[derive(Clone)]
pub struct Tread {
    r: f64,
    ob: Vec<Ob>,
    was: Vec<(usize, Option<usize>)>,
    list: Vec<usize>,
    /// Wheels stopped by each obstacle, as bits.
    wall: [u8; MAX_OBS],
    /// Largest force on each tyre this step.
    pub f: [f64; 4],
    pub on: bool,
    top: f64,
    age: f64,
    off: f64,
    at: [f64; 6],
    o: Option<usize>,
    hit_o: Option<usize>,
    qn: [f64; 6],
}
impl Tread {
    pub fn new(radius: f64) -> Tread {
        Tread {
            r: radius,
            ob: Vec::with_capacity(MAX_OBS),
            was: Vec::with_capacity(MAX_OBS),
            list: Vec::with_capacity(MAX_OBS),
            wall: [0; MAX_OBS],
            f: [0.0; 4],
            on: false,
            top: 0.0,
            age: 0.0,
            off: 9.0,
            at: [0.0; 6],
            o: None,
            hit_o: None,
            qn: [0.0; 6],
        }
    }
    pub fn clear(&mut self, f: &mut Frame) {
        self.ob.clear();
        self.on = false;
        self.top = 0.0;
        self.off = 9.0;
        f.climb = [0; MAX_OBS];
        self.wall = [0; MAX_OBS];
        self.f = [0.0; 4];
    }

    pub fn begin(&mut self, f: &mut Frame, obs: &[Ob]) {
        self.on = false;
        if obs.is_empty() && self.ob.is_empty() {
            return;
        }
        self.was.clear();
        self.was.extend(self.ob.iter().map(key));
        let (climb, wall) = (f.climb, self.wall);
        self.ob.clear();
        self.ob.extend_from_slice(obs);
        for (c, o) in obs.iter().enumerate() {
            let old = self.was.iter().position(|w| *w == key(o));
            f.climb[c] = old.map_or(0, |k| climb[k]);
            self.wall[c] = old.map_or(0, |k| wall[k]);
        }
        if obs.is_empty() {
            self.f = [0.0; 4];
        }
    }

    pub fn step(&mut self, e: &mut Vehicle, i: &mut Frame, t: f64) {
        if self.ob.is_empty() {
            return;
        }
        self.f = [0.0; 4];
        let r = self.r;
        let [f, u, p, g] = e.quat;
        let upright = e.up_y > 0.6;
        let up = [2.0 * (f * u - g * p), 1.0 - 2.0 * (f * f + p * p), 2.0 * (u * p + g * f)];
        for y in 0..4 {
            if e.effects.lost[y] {
                continue;
            }
            let w = 1 << y;
            let s = i.wheel[y].first * 3;
            let m = e.comp[y] - e.cd[y] * t;
            let c: [f64; 3] = std::array::from_fn(|k| {
                (i.x[s + k] + i.x[s + 3 + k] + i.x[s + 6 + k] + i.x[s + 9 + k]) / 4.0 + up[k] * m
            });
            self.list.clear();
            for z in 0..self.ob.len() {
                let d = self.ob[z];
                if d.ghost.is_some() || d.down {
                    continue;
                }
                let (dx, dz) = (d.x - c[0], d.z - c[2]);
                let reach = d.r + r + NEAR;
                if dx * dx + dz * dz > reach * reach {
                    i.climb[z] &= !w;
                    self.wall[z] &= !w;
                    continue;
                }
                if (i.climb[z] | self.wall[z]) & w == 0 {
                    let a = d.y + if d.h != 0.0 { d.h } else { 2.0 };
                    let l = if upright && !d.wall { self.same(i, w, a, c[0], c[2]) } else { -1 };
                    let over = l > 0
                        || l == 0
                            && a < c[1] - r
                                + e.pen[y]
                                + rise(e, y, dx, dz, d.r)
                                + OVER
                                + (SIDE - OVER) * aside(e, i, y, &up);
                    if over {
                        i.climb[z] |= w;
                    } else {
                        self.wall[z] |= w;
                    }
                }
                if i.climb[z] & w != 0 {
                    self.list.push(z);
                }
            }
            if !self.list.is_empty() {
                self.ride(e, i, y, t, c, up);
            }
        }
    }

    /// Whether this wheel already treats something of the same height nearby as a step (1) or a wall (-1).
    fn same(&self, i: &Frame, t: u8, e: f64, x: f64, z: f64) -> i32 {
        let mut r = 0;
        for (o, a) in self.ob.iter().enumerate() {
            let l = i.climb[o] & t != 0;
            if (!l && self.wall[o] & t == 0) || a.wall {
                continue;
            }
            let h = a.r + self.r;
            let c = a.y + if a.h != 0.0 { a.h } else { 2.0 };
            let (dx, dz) = (a.x - x, a.z - z);
            if dx * dx + dz * dz <= h * h {
                if !l && c < e + 0.03 {
                    return -1;
                }
                if l && c > e - 0.03 {
                    r = 1;
                }
            }
        }
        r
    }

    /// Deepest contact of the tyre's ring with what it rolls over; fills `qn` with point and normal.
    fn deepest(&mut self, c: [f64; 3], n: [f64; 3], a: f64) -> f64 {
        let mut l = 9.0;
        for h in 0..self.list.len() {
            let o = self.ob[self.list[h]];
            let (f, w, q) = nearest(c, n, a, &o);
            if f >= l {
                continue;
            }
            l = f;
            self.o = Some(o.solid);
            self.qn[..3].copy_from_slice(&q);
            if f > 0.012 {
                for k in 0..3 {
                    self.qn[3 + k] = (w[k] - q[k]) / f;
                }
                continue;
            }
            let top = o.y + if o.h != 0.0 { o.h } else { 2.0 };
            let (p, g) = (c[0] - o.x, c[2] - o.z);
            let m = (p * p + g * g).sqrt();
            let d = if m > o.r { o.r / m } else { 1.0 };
            let v = p * (1.0 - d);
            let x = c[1] - f64::min(c[1], top);
            let b = g * (1.0 - d);
            let y = (v * v + x * x + b * b).sqrt() + 1e-9;
            self.qn[3] = v / y;
            self.qn[4] = x / y;
            self.qn[5] = b / y;
            l = f64::min(0.012, y - a);
        }
        l
    }

    fn ride(&mut self, h: &mut Vehicle, c: &mut Frame, t: usize, e: f64, hub: [f64; 3], up: [f64; 3]) {
        let p = c.wheel[t].first;
        let g = self.r - ROUND;
        let m = if h.punct[t] { 0.045 + h.effects.sink[t] } else { 0.0 };
        let d = ROUND - m;
        let ax = axle(h, t);
        let s = p * 3;
        let rate = h.cd[t];
        let mass = h.mw[t];
        let (kv, cv) = (h.car.tyre.kv, h.car.tyre.cv);
        let k = f64::max(0.004, super::damage::RIM_AT - m);
        let mut z = hub;
        let mut v: [f64; 3] = std::array::from_fn(|k| {
            (c.vn[s + k] + c.vn[s + 3 + k] + c.vn[s + 6 + k] + c.vn[s + 9 + k]) / 4.0 + up[k] * rate
        });
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * e;
        if self.deepest(z, ax, g) > d + l {
            return;
        }
        let o = f64::min(12.0, 2.0 + (l / 0.006).ceil());
        let n = e / o;
        let (mut imp, mut at, mut sum) = ([0.0; 3], [0.0; 3], 0.0);
        for _ in 0..o as usize {
            for k in 0..3 {
                z[k] += v[k] * n;
            }
            let ft = d - self.deepest(z, ax, g);
            if ft <= 0.0 {
                continue;
            }
            let nm = [self.qn[3], self.qn[4], self.qn[5]];
            let p = v[0] * nm[0] + v[1] * nm[1] + v[2] * nm[2];
            let mut f = kv * ft - cv * p;
            if ft > k {
                f += RIM * (ft - k);
            }
            if p > 0.0 {
                f *= BACK;
            }
            if f <= 0.0 {
                continue;
            }
            if f > self.f[t] {
                self.f[t] = f;
            }
            if f > CRUSH {
                f = CRUSH;
            }
            if f > self.top {
                self.top = f;
                self.at = self.qn;
                self.hit_o = self.o;
            }
            let x = f * n;
            let tt = x / mass;
            for k in 0..3 {
                v[k] += nm[k] * tt;
                imp[k] += nm[k] * x;
                at[k] += self.qn[k] * x;
            }
            sum += x;
        }
        if sum <= 0.0 {
            return;
        }
        self.on = true;
        at = at.map(|a| a / sum);
        // The springs take what is along the strut, the body the rest.
        let a = imp[0] * up[0] + imp[1] * up[1] + imp[2] * up[2];
        let q: [f64; 3] = std::array::from_fn(|k| imp[k] - a * up[k]);
        h.cd[t] += a / mass;
        push(h, q, std::array::from_fn(|k| at[k] - h.cg[k]));
        let et = 1.0 / g;
        let b: [f64; 3] = std::array::from_fn(|k| at[k] - hub[k]);
        let it = clamp((b[0] * up[0] + b[1] * up[1] + b[2] * up[2]) * et, -1.0, 1.0);
        let fore = clamp(
            (b[0] * (ax[1] * up[2] - ax[2] * up[1])
                + b[1] * (ax[2] * up[0] - ax[0] * up[2])
                + b[2] * (ax[0] * up[1] - ax[1] * up[0]))
                * et,
            -1.0,
            1.0,
        );
        for (k, side) in [fore, -fore, it, -it].into_iter().enumerate() {
            let ft = p + k;
            let share = (0.25 + side / 2.0) * c.im[ft];
            for j in 0..3 {
                c.vn[ft * 3 + j] += q[j] * share;
            }
        }
    }

    pub fn end(&mut self, v: &mut Vehicle, t: f64) {
        if self.on {
            self.off = 0.0;
            self.age += t;
        } else if self.off < 9.0 {
            self.off += t;
        }
        if self.top > 0.0 && self.age >= 0.0 && (!self.on || self.age > 0.03) {
            let e = self.top / CRUSH * LOUD;
            if e > 0.3 {
                let i = self.at;
                let kind = EventKind::Hit {
                    solid: self.hit_o, dv: e, speed: e, surf: None, launch: None, spin: [0.0; 3], by: Blow::Tyre,
                };
                v.emit(kind, e / 16.0, [i[0], i[1], i[2]], [i[3], i[4], i[5]]);
            }
            self.age = -1e9;
        }
        if self.off > 0.12 {
            self.top = 0.0;
            self.age = 0.0;
        }
    }
}

/// The wheel's axis in the world.
fn axle(v: &Vehicle, t: usize) -> [f64; 3] {
    let (n, r) = (sin(v.steer_w[t]), cos(v.steer_w[t]));
    let [o, a, l, h] = v.quat;
    [
        (1.0 - 2.0 * (a * a + l * l)) * r - 2.0 * (o * l + h * a) * n,
        2.0 * (o * a + h * l) * r - 2.0 * (a * l - h * o) * n,
        2.0 * (o * l - h * a) * r - (1.0 - 2.0 * (o * o + a * a)) * n,
    ]
}

/// Height the ground gains between the wheel and the obstacle.
fn rise(v: &Vehicle, t: usize, e: f64, i: f64, n: f64) -> f64 {
    let g = v.gn[t];
    let l = (e * e + i * i).sqrt();
    if l > n { -(g[0] * e + g[2] * i) / f64::max(0.5, g[1]) * (1.0 - n / l) } else { 0.0 }
}

/// How much of the wheel's motion is sideways.
fn aside(v: &Vehicle, f: &Frame, t: usize, up: &[f64; 3]) -> f64 {
    let j = axle(v, t);
    let (r, o, a) = (&f.vn, f.wheel[t].first * 3, v.cd[t]);
    let m: [f64; 3] = std::array::from_fn(|k| (r[o + k] + r[o + 3 + k] + r[o + 6 + k] + r[o + 9 + k]) / 4.0 + up[k] * a);
    (m[0] * j[0] + m[1] * j[1] + m[2] * j[2]).abs()
        / f64::max(1.0, (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt())
}

/// Closest points of a disc (centre `c`, normal `n`, radius `a`) and an upright cylinder.
fn nearest(c: [f64; 3], n: [f64; 3], a: f64, l: &Ob) -> (f64, [f64; 3], [f64; 3]) {
    let h = l.y + if l.h != 0.0 { l.h } else { 2.0 };
    let mut w = c;
    for pass in 0.. {
        let (f, u) = (w[0] - l.x, w[2] - l.z);
        let p = (f * f + u * u).sqrt();
        let g = if p > l.r { l.r / p } else { 1.0 };
        let q = [l.x + f * g, if w[1] < h { w[1] } else { h }, l.z + u * g];
        if pass > 3 {
            let (x, y, z) = (w[0] - q[0], w[1] - q[1], w[2] - q[2]);
            return ((x * x + y * y + z * z).sqrt(), w, q);
        }
        let mut m: [f64; 3] = std::array::from_fn(|k| q[k] - c[k]);
        let x = m[0] * n[0] + m[1] * n[1] + m[2] * n[2];
        for k in 0..3 {
            m[k] -= x * n[k];
        }
        let b = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        let y = if b > a { a / b } else { 1.0 };
        w = std::array::from_fn(|k| c[k] + m[k] * y);
    }
    unreachable!()
}

/// Gives the body an impulse at a point relative to its centre of gravity.
fn push(v: &mut Vehicle, i: [f64; 3], r: [f64; 3]) {
    let ax = super::Axes::new(&v.quat);
    for k in 0..3 {
        v.vel[k] += i[k] / v.m;
    }
    let t = super::cross(&r, &i);
    let z = super::dot(&t, &ax.l) / v.inertia[0];
    let d = super::dot(&t, &ax.u) / v.inertia[1];
    let q = super::dot(&t, &ax.f) / v.inertia[2];
    for k in 0..3 {
        v.angvel[k] += z * ax.l[k] + d * ax.u[k] + q * ax.f[k];
    }
}
