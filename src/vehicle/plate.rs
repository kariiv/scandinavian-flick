//! Coarse models that give a panel its large shape: sheet metal that folds along lines, and
//! stiff boards that stay flat until they snap.
use super::skin::{add3, at3, dist, Panel, Skin};
use crate::jsmath::*;
use indexmap::IndexMap;

const CELL: f64 = 3.2;
const ITERS: usize = 10;
const HELD: f64 = 0.1;
const PUSH: f64 = 0.9;
const BEND: f64 = 0.9;
const BOLT: f64 = 0.75;
const YIELD: f64 = 0.06;
const SOFT: f64 = 0.8;
const EY: f64 = 0.012;
const CRUMPLE: f64 = 0.5;
const DENSE: f64 = 0.4;
const TEAR: f64 = 1.2;
const CUT: f64 = 0.4;
/// Where a bonnet and a boot lid are weakened so they fold in the middle.
const CREASE: f64 = 0.5;
const WEAK: f32 = 1.0;
const NONE: usize = usize::MAX;

type V = [f64; 3];
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[derive(Clone)]
pub struct Plate {
    /// Skin nodes used as corners, and the edges between them.
    c: Vec<usize>,
    a: Vec<usize>,
    b: Vec<usize>,
    l: Vec<f32>,
    lr: Vec<f32>,
    dead: Vec<bool>,
    of: Vec<u16>,
    left: Vec<u16>,
    cut: Vec<usize>,
    /// Hinges between triangles: four corners, four edges and the shared edge.
    h: Vec<[usize; 9]>,
    r: Vec<[f32; 3]>,
    c0: Vec<f32>,
    c1: Vec<f32>,
    fold: Vec<f32>,
    fold0: Vec<f32>,
    nn: Vec<f32>,
    i: Vec<[usize; 3]>,
    w: Vec<[f32; 3]>,
    d: Vec<f32>,
    m: Vec<f32>,
    hold: Vec<f32>,
    first: usize,
}
impl Plate {
    pub fn new(t: &Skin, e: &Panel) -> Plate {
        let x0 = &t.x0;
        let (c, f) = (e.a, e.e - e.a);
        let u = |a: usize| at3(x0, a * 3);
        let mut p = 0.0;
        for a in e.l0..e.l1 {
            p += t.l0[a] as f64;
        }
        p /= (e.l1 - e.l0) as f64;
        let g = p * CELL;
        // Spread corners evenly over the panel.
        let mut m = vec![1e9f64; f];
        let mut d = vec![NONE; f];
        let mut v: Vec<usize> = vec![];
        loop {
            let (mut a, mut l) = (NONE, g);
            for (h, m) in m.iter().enumerate() {
                if *m > l {
                    l = *m;
                    a = h;
                    if l > 1e8 {
                        break;
                    }
                }
            }
            if a == NONE {
                break;
            }
            let o = v.len();
            v.push(c + a);
            m[a] = 0.0;
            d[a] = o;
            let mut n = std::collections::VecDeque::from([a]);
            while let Some(h) = n.pop_front() {
                for q in t.ra[c + h]..t.ra[c + h + 1] {
                    let k = t.rn[q] - c;
                    let w = m[h] + dist(x0, c + h, c + k);
                    if w < m[k] - 1e-6 {
                        m[k] = w;
                        d[k] = o;
                        n.push_back(k);
                    }
                }
            }
        }
        // Triangles between them.
        let mut tris: IndexMap<[usize; 3], [usize; 3]> = IndexMap::new();
        let mut b: Vec<Vec<[usize; 3]>> = vec![vec![]; v.len()];
        for a in 0..f {
            let (l, o) = (t.ra[c + a], t.ra[c + a + 1]);
            for n in l..o {
                if t.gap_at[n] {
                    continue;
                }
                let h = [d[a], d[t.rn[n] - c], d[t.rn[if n + 1 < o { n + 1 } else { l }] - c]];
                if h[0] == h[1] || h[1] == h[2] || h[0] == h[2] {
                    continue;
                }
                let mut q = h;
                q.sort_unstable();
                if !tris.contains_key(&q) {
                    tris.insert(q, h);
                    for k in h {
                        b[k].push(h);
                    }
                }
            }
        }
        let key = |a: usize, l: usize| (a.min(l), a.max(l));
        let mut w: Vec<(usize, usize)> = vec![];
        let mut seen = std::collections::HashSet::new();
        let mut edge = |a: usize, l: usize| {
            if seen.insert(key(a, l)) {
                w.push((a, l));
            }
        };
        for a in e.l0..e.l1 {
            let (l, o) = (d[t.la[a] - c], d[t.lb[a] - c]);
            if l != o {
                edge(l, o);
            }
        }
        for a in tris.values() {
            for l in 0..3 {
                edge(a[l], a[(l + 1) % 3]);
            }
        }
        let front = |e: &(usize, usize)| x0[v[e.0] * 3 + 2] as f64 + x0[v[e.1] * 3 + 2] as f64;
        w.sort_by(|a, l| front(l).total_cmp(&front(a)));
        let y: std::collections::HashMap<_, _> = w.iter().enumerate().map(|(o, e)| (key(e.0, e.1), o)).collect();
        let l: Vec<f32> = w.iter().map(|e| dist(x0, v[e.0], v[e.1]) as f32).collect();
        let mut of = vec![0u16; w.len()];
        let mut cut = vec![NONE; e.l1 - e.l0];
        for a in e.l0..e.l1 {
            let (q, o) = (d[t.la[a] - c], d[t.lb[a] - c]);
            if q != o {
                cut[a - e.l0] = y[&key(q, o)];
                of[cut[a - e.l0]] += 1;
            }
        }
        // Hinges.
        let mut sides: IndexMap<(usize, usize), Vec<[usize; 2]>> = IndexMap::new();
        for a in tris.values() {
            for l in 0..3 {
                sides.entry(key(a[l], a[(l + 1) % 3])).or_default().push([a[l], a[(l + 2) % 3]]);
            }
        }
        let (mut hinges, mut r) = (vec![], vec![]);
        for (a, l) in &sides {
            if l.len() != 2 || l[0][1] == l[1][1] {
                continue;
            }
            let o = y[a];
            let n = l[0][0];
            let h = if w[o].0 == n { w[o].1 } else { w[o].0 };
            let (q, k) = (l[0][1], l[1][1]);
            let (pw, py, pj, pz) = (u(v[n]), u(v[h]), u(v[k]), u(v[q]));
            let (s, qq, j) = (sub(py, pw), sub(pz, pj), sub(pw, pj));
            let (et, bb, xt, yt, it) = (dot(s, s), dot(s, qq), dot(qq, qq), dot(s, j), dot(qq, j));
            let det = et * xt - bb * bb;
            if det < 1e-12 {
                continue;
            }
            let dt = (bb * it - xt * yt) / det;
            let ft = (et * it - bb * yt) / det;
            let arm = xt.sqrt() * ft * (1.0 - ft);
            let off = hypot(&std::array::from_fn::<f64, 3, _>(|p| j[p] + dt * s[p] - ft * qq[p]));
            if dt < 0.03 || dt > 0.97 || ft < 0.1 || ft > 0.9 || off > arm * 1.6 {
                continue;
            }
            let id = |a, b| y[&key(a, b)];
            hinges.push([n, h, k, q, id(n, k), id(h, k), id(n, q), id(h, q), o]);
            r.push([dt as f32, ft as f32, arm as f32]);
        }
        // How every node of the panel follows the corners.
        let (mut i, mut iw) = (vec![[0; 3]; f], vec![[0.0f32; 3]; f]);
        for a in 0..f {
            i[a][0] = d[a];
            iw[a][0] = 1.0;
            if v[d[a]] == c + a {
                continue;
            }
            let l = u(c + a);
            let (mut o, mut n) = (-9.0, None);
            let mut near = vec![d[a]];
            for w in &b[d[a]] {
                for y in w {
                    if !near.contains(y) {
                        near.push(*y);
                    }
                }
            }
            for w in &near {
                for y in &b[*w] {
                    let j = u(v[y[0]]);
                    let (q, s, lt) = (sub(u(v[y[1]]), j), sub(u(v[y[2]]), j), sub(l, j));
                    let (bb, xt, yt, it, at) = (dot(q, q), dot(q, s), dot(s, s), dot(lt, q), dot(lt, s));
                    let det = bb * yt - xt * xt;
                    if det < 1e-12 {
                        continue;
                    }
                    let ft = (yt * it - xt * at) / det;
                    let vt = (bb * at - xt * it) / det;
                    let off = f64::max(0.0, dot(lt, lt) - ft * it - vt * at).sqrt();
                    let s = ft.min(vt).min(1.0 - ft - vt).min(0.0)
                        - off / g * 1.5
                        - if y.contains(&d[a]) { 0.0 } else { 0.02 };
                    if s > o {
                        o = s;
                        n = Some((*y, [1.0 - ft - vt, ft, vt]));
                    }
                }
            }
            if let Some((y, q)) = n.filter(|_| o >= -1.2) {
                let q = q.map(|w| f64::max(-0.25, w));
                let k = q[0] + q[1] + q[2];
                i[a] = y;
                iw[a] = q.map(|q| (q / k) as f32);
            }
        }
        let nh = r.len();
        let mut fold0 = vec![0.0f32; nh];
        if matches!(e.name, "bonnet" | "boot") {
            let (mut a, mut l) = (1e9, -1e9);
            for n in &v {
                a = f64::min(a, x0[n * 3 + 2] as f64);
                l = f64::max(l, x0[n * 3 + 2] as f64);
            }
            let o = a + (l - a) * CREASE;
            for n in 0..nh {
                let (h, q) = (u(v[hinges[n][0]]), u(v[hinges[n][1]]));
                let (k, w) = (h[2] - o, q[2] - o);
                let s = k.abs().min(w.abs()).min(if k * w < 0.0 { 0.0 } else { 1.0 });
                if s < g * 0.35 && (h[0] - q[0]).abs() > (k - w).abs() {
                    fold0[n] = WEAK;
                }
            }
        }
        let ne = w.len();
        let mut s = Plate {
            d: vec![0.0; v.len() * 3],
            m: vec![0.0; v.len()],
            hold: vec![0.0; e.mounts.len() * 3],
            c: v,
            a: w.iter().map(|e| e.0).collect(),
            b: w.iter().map(|e| e.1).collect(),
            lr: l.clone(),
            l,
            dead: vec![false; ne],
            left: of.clone(),
            of,
            cut,
            h: hinges,
            r,
            c0: vec![0.0; nh],
            c1: vec![0.0; nh],
            fold: vec![0.0; nh],
            fold0,
            nn: vec![0.0; nh * 3],
            i,
            w: iw,
            first: c,
        };
        s.measure(x0);
        s.reset();
        s
    }

    /// Takes the bends of a straight panel.
    fn measure(&mut self, t: &[f32]) {
        self.measure_to(t, false);
    }
    fn measure_to(&mut self, t: &[f32], now: bool) {
        for p in 0..self.h.len() {
            let h = self.h[p];
            let (b, y) = (self.r[p][0] as f64, self.r[p][1] as f64);
            let [m, d, v, x] = [h[0], h[1], h[2], h[3]].map(|k| at3(t, self.c[k] * 3));
            let (e, f) = (sub(d, m), sub(x, v));
            let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
            let (mut w, mut s) = (0.0, 0.0);
            for k in 0..3 {
                w += n[k] * n[k];
                s += n[k] * (m[k] * (1.0 - b) + d[k] * b - v[k] * (1.0 - y) - x[k] * y);
            }
            let c = if w > 1e-14 { s / w.sqrt() } else { 0.0 } as f32;
            if now {
                self.c0[p] = c;
            } else {
                self.c1[p] = c;
            }
        }
    }
    pub fn reset(&mut self) {
        self.lr.copy_from_slice(&self.l);
        self.dead.fill(false);
        self.left.copy_from_slice(&self.of);
        self.c0.copy_from_slice(&self.c1);
        self.fold.copy_from_slice(&self.fold0);
    }
    /// Takes the shape of a panel that is bent already.
    pub fn settle(&mut self, t: &[f32]) {
        for p in 0..self.a.len() {
            let (l, at) = (self.l[p] as f64, |k: usize| at3(t, self.c[k] * 3));
            let d = sub(at(self.a[p]), at(self.b[p]));
            self.lr[p] = f64::max(l * DENSE, dot(d, d).sqrt()) as f32;
            if self.lr[p] as f64 > l * 1.6 {
                self.dead[p] = true;
            }
        }
        self.measure_to(t, true);
        for p in 0..self.h.len() {
            let bent = (self.c0[p] as f64 - self.c1[p] as f64).abs() / self.r[p][2] as f64;
            self.fold[p] = f64::max(self.fold0[p] as f64, f64::min(3.0, bent)) as f32;
        }
    }
    /// A link of the skin tore; enough of them cut an edge.
    pub fn tear(&mut self, t: usize) {
        let e = self.cut[t];
        if e != NONE {
            self.left[e] = self.left[e].wrapping_sub(1);
            if (self.left[e] as f64) < self.of[e] as f64 * CUT {
                self.dead[e] = true;
            }
        }
    }

    pub fn step(&mut self, t: &mut Skin, id: usize) {
        let (y, w0, ti, n0, gap) = (&mut t.x, &t.x0, &t.ti, &t.n0, &t.gap);
        let e = &t.panels[id];
        let shape = e.shape;
        let c = &mut self.d;
        let f = &mut self.m;
        let (n, b) = (&self.c, self.first);
        for (l, &q) in n.iter().enumerate() {
            c[l * 3..l * 3 + 3].copy_from_slice(&y[q * 3..q * 3 + 3]);
            f[l] = if t.hit[q] { HELD as f32 } else { 1.0 };
        }
        let live = |m: &super::skin::Mount| !m.broken && !t.panels[m.to].loose;
        for (l, m) in e.mounts.iter().enumerate() {
            let o = &t.mounts[*m];
            if !live(o) {
                continue;
            }
            let mut k = [0.0; 3];
            for (bind, sign) in [(&o.on, 1.0), (&o.own, -1.0)] {
                for (&i, &w) in bind.i.iter().zip(&bind.w) {
                    for q in 0..3 {
                        k[q] += sign * ((y[i * 3 + q] as f64 - w0[i * 3 + q] as f64) * w as f64);
                    }
                }
            }
            for q in 0..3 {
                self.hold[l * 3 + q] = k[q] as f32;
            }
        }
        let z = shape.hinge * YIELD;
        let d = shape.push / 0.34 * PUSH;
        let k = self.a.len();
        for l in 0..ITERS {
            let back = l & 1 == 1;
            for h in 0..k {
                let q = if back { k - 1 - h } else { h };
                if self.dead[q] {
                    continue;
                }
                let (k, w) = (self.a[q], self.b[q]);
                let v = sub(at3(c, w * 3), at3(c, k * 3));
                let j = dot(v, v).sqrt() + 1e-9;
                let lt = j - self.lr[q] as f64;
                let (fk, fw) = (f[k] as f64, f[w] as f64);
                let et = (if lt > 0.0 { 1.0 } else { d }) * lt / j / (fk + fw);
                let (p, r) = (et * fk, et * fw);
                add3(c, k * 3, [v[0] * p, v[1] * p, v[2] * p]);
                add3(c, w * 3, [-(v[0] * r), -(v[1] * r), -(v[2] * r)]);
            }
            for h in 0..self.h.len() {
                let q = &self.h[h];
                if [8, 4, 5, 6, 7].iter().any(|k| self.dead[q[*k]]) {
                    continue;
                }
                let [w, yy, j, zz] = [q[0], q[1], q[2], q[3]].map(|k| k * 3);
                let (s, r) = (self.r[h][0] as f64, self.r[h][1] as f64);
                let (js, lt) = (1.0 - s, 1.0 - r);
                let mut nm = at3(&self.nn, h * 3);
                if l % 3 == 0 {
                    let (t, b) = (sub(at3(c, yy), at3(c, w)), sub(at3(c, zz), at3(c, j)));
                    nm = [t[1] * b[2] - t[2] * b[1], t[2] * b[0] - t[0] * b[2], t[0] * b[1] - t[1] * b[0]];
                    let m = dot(nm, nm).sqrt() + 1e-12;
                    nm = nm.map(|n| n / m);
                    for k in 0..3 {
                        self.nn[h * 3 + k] = nm[k] as f32;
                    }
                }
                let yt = z * self.r[h][2] as f64 / (1.0 + self.fold[h] as f64 * SOFT);
                let (a, b, g, v) = (at3(c, w), at3(c, yy), at3(c, j), at3(c, zz));
                let m = |k: usize| a[k] * js + b[k] * s - g[k] * lt - v[k] * r;
                let it = m(0) * nm[0] + m(1) * nm[1] + m(2) * nm[2] - self.c0[h] as f64;
                let it = if it > yt { yt } else if it < -yt { -yt } else { it };
                let at = f[q[0]] as f64 * js;
                let dt = f[q[1]] as f64 * s;
                let ft = f[q[2]] as f64 * lt;
                let vt = f[q[3]] as f64 * r;
                let k = BEND * it / (at * js + dt * s + ft * lt + vt * r);
                for (node, share) in [(w, -(k * at)), (yy, -(k * dt)), (j, k * ft), (zz, k * vt)] {
                    add3(c, node, [nm[0] * share, nm[1] * share, nm[2] * share]);
                }
            }
            // Out of the structure behind the panel.
            for (h, &q) in n.iter().enumerate() {
                let g = at3(n0, q * 3);
                let v = sub(at3(ti, q * 3), at3(c, h * 3));
                let z = v[0] * g[0] + v[1] * g[1] + v[2] * g[2] - gap[q] as f64;
                if z > 0.0 {
                    add3(c, h * 3, [g[0] * z, g[1] * z, g[2] * z]);
                }
            }
            for (h, m) in e.mounts.iter().enumerate() {
                let q = &t.mounts[*m];
                if !live(q) {
                    continue;
                }
                let k = q.own.i[0] - b;
                let mut v = at3(&self.hold, h * 3);
                let mut s = 1e-6;
                for j in 0..3 {
                    let w = self.w[k][j] as f64;
                    let at = self.i[k][j];
                    let (p, r) = (at3(c, at * 3), at3(y, n[at] * 3));
                    for x in 0..3 {
                        v[x] -= (p[x] - r[x]) * w;
                    }
                    s += w * w;
                }
                for j in 0..3 {
                    let w = self.w[k][j] as f64 / s * BOLT;
                    add3(c, self.i[k][j] * 3, [v[0] * w, v[1] * w, v[2] * w]);
                }
            }
        }
        // What stays bent.
        let most = 1.0 + e.tear * TEAR;
        for l in 0..k {
            if self.dead[l] {
                continue;
            }
            let v = sub(at3(c, self.b[l] * 3), at3(c, self.a[l] * 3));
            let w = dot(v, v).sqrt();
            let (rest, own) = (self.l[l] as f64, self.lr[l] as f64);
            let yy = w - own;
            let j = EY * rest;
            if yy < -j {
                self.lr[l] = f64::max(DENSE * rest, own + (yy + j) * shape.crumple * CRUMPLE) as f32;
            } else if yy > j {
                self.lr[l] = (own + (yy - j) * 0.3) as f32;
                if w > rest * most {
                    self.dead[l] = true;
                }
            }
        }
        for l in 0..self.h.len() {
            let [p, h, q, k] = [0, 1, 2, 3].map(|k| at3(c, self.h[l][k] * 3));
            let [w, yy, j] = self.r[l].map(|r| r as f64);
            let nm = at3(&self.nn, l * 3);
            let lim = z * j / (1.0 + self.fold[l] as f64 * SOFT);
            let m = |x: usize| p[x] * (1.0 - w) + h[x] * w - q[x] * (1.0 - yy) - k[x] * yy;
            let v = m(0) * nm[0] + m(1) * nm[1] + m(2) * nm[2] - self.c0[l] as f64;
            let over = v.abs() - lim;
            if over > 0.0 {
                self.c0[l] = (self.c0[l] as f64 + if v > 0.0 { over } else { -over } * 0.9) as f32;
                let lt = (self.c0[l] as f64 - self.c1[l] as f64).abs() / j;
                if lt > self.fold[l] as f64 {
                    self.fold[l] = f64::min(3.0, lt) as f32;
                }
            }
        }
        for (l, &q) in n.iter().enumerate() {
            let v = at3(y, q * 3);
            add3(c, l * 3, [-v[0], -v[1], -v[2]]);
        }
        for (a, (i, w)) in self.i.iter().zip(&self.w).enumerate() {
            let w = w.map(|w| w as f64);
            let (h, q, k) = (at3(c, i[0] * 3), at3(c, i[1] * 3), at3(c, i[2] * 3));
            add3(y, (b + a) * 3, std::array::from_fn(|x| h[x] * w[0] + q[x] * w[1] + k[x] * w[2]));
        }
    }
}

const SECTION: f64 = 0.2;
const STIFF: f64 = 0.9;
const SNAP: f64 = 0.05;
const HEAVY: f32 = 6.0;
const FIBRE: usize = 4;
/// Sections turned further apart than this have broken off each other.
const ANGLE: f64 = 0.06;

/// A carbon panel: a row of rigid sections that come apart when bent too far.
#[derive(Clone)]
pub struct Board {
    ns: usize,
    ord: Vec<usize>,
    st: Vec<usize>,
    /// Links that cross each joint.
    over: Vec<Vec<usize>>,
    lt0: Vec<f32>,
    w: Vec<f32>,
    whole: Vec<bool>,
    q: Vec<[f64; 4]>,
    s: Vec<[f64; 16]>,
    r: [f64; 9],
    m: [f64; 9],
    t: [f64; 3],
}
impl Board {
    pub fn new(t: &Skin, e: &Panel) -> Board {
        let i = &t.x0;
        let (a, l) = (e.a, e.e - e.a);
        let (mut h, mut c) = (1e9, -1e9);
        for g in e.a..e.e {
            h = f64::min(h, i[g * 3] as f64);
            c = f64::max(c, i[g * 3] as f64);
        }
        let f = usize::max(2, round((c - h) / SECTION) as usize);
        let u: Vec<usize> = (0..l)
            .map(|m| usize::min(f - 1, ((i[(a + m) * 3] as f64 - h) / (c - h) * f as f64).floor() as usize))
            .collect();
        let mut ord: Vec<usize> = (a..a + l).collect();
        ord.sort_by_key(|g| (u[g - a], *g));
        let mut st = vec![0; f + 1];
        for g in &u {
            st[g + 1] += 1;
        }
        for g in 0..f {
            st[g + 1] += st[g];
        }
        let mut over = vec![vec![]; f - 1];
        for g in e.l0..e.l1 {
            let (m, d) = (u[t.la[g] - a], u[t.lb[g] - a]);
            for v in &mut over[m.min(d)..m.max(d)] {
                v.push(g);
            }
        }
        for g in &mut over {
            g.sort_by(|m, d| i[t.la[*m] * 3 + 2].total_cmp(&i[t.la[*d] * 3 + 2]));
        }
        let mut b = Board {
            ns: f,
            ord,
            st,
            over,
            lt0: t.lt[e.l0..e.l1].to_vec(),
            w: vec![1.0; l],
            whole: vec![true; f],
            q: vec![[0.0, 0.0, 0.0, 1.0]; f],
            s: vec![[0.0; 16]; f],
            r: [0.0; 9],
            m: [0.0; 9],
            t: [0.5; 3],
        };
        b.whole[f - 1] = false;
        b
    }
    pub fn reset(&mut self, lt: &mut [f32]) {
        self.whole.fill(true);
        self.whole[self.ns - 1] = false;
        self.q.fill([0.0, 0.0, 0.0, 1.0]);
        lt.copy_from_slice(&self.lt0);
    }

    /// Takes the shape of a panel that is bent or broken already.
    pub fn settle(&mut self, t: &mut Skin, links: std::ops::Range<usize>, a: usize) {
        self.reset(&mut t.lt[links]);
        self.w.fill(1.0);
        self.sums(&t.x, &t.x0, &vec![false; t.n], a);
        for i in 0..self.ns {
            self.fit(i, i, 40);
        }
        for i in 0..self.ns - 1 {
            let d: f64 = (0..4).map(|k| self.q[i][k] * self.q[i + 1][k]).sum();
            if d.abs() < cos(ANGLE / 2.0) {
                self.whole[i] = false;
                for p in self.over[i].iter().step_by(FIBRE) {
                    t.lt[*p] = 1e3;
                }
            }
        }
    }

    fn snap(&mut self, t: usize, i: &mut Skin, n: usize) {
        self.whole[t] = false;
        for (u, &p) in self.over[t].iter().enumerate() {
            let (g, m) = (i.la[p], i.lb[p]);
            if u % FIBRE == 0 {
                i.lt[p] = 1e3;
            } else if !i.ldead[p] {
                i.ldead[p] = true;
                i.panels[n].torn += 1;
                i.rip[g] = 1;
                i.rip[m] = 1;
            }
            i.strain[g] = i.strain[g].max(0.7);
            i.strain[m] = i.strain[m].max(0.7);
        }
    }

    fn sums(&mut self, t: &[f32], e: &[f32], hit: &[bool], a: usize) {
        for h in 0..self.ns {
            let mut o = [0.0; 16];
            for &z in &self.ord[self.st[h]..self.st[h + 1]] {
                let r = if hit[z] { HEAVY } else { self.w[z - a] } as f64;
                let i = at3(t, z * 3).map(|v| v * r);
                let l = at3(e, z * 3);
                o[0] += r;
                for k in 0..3 {
                    o[1 + k] += i[k];
                    o[4 + k] += l[k] * r;
                    for j in 0..3 {
                        o[7 + k * 3 + j] += i[k] * l[j];
                    }
                }
            }
            self.s[h] = o;
        }
    }

    /// Best rotation and shift of sections `t..=e`.
    fn fit(&mut self, t: usize, e: usize, iters: usize) {
        let (mut l, mut h, mut u) = (0.0, [0.0; 3], [0.0; 3]);
        let r = &mut self.m;
        *r = [0.0; 9];
        for n in &self.s[t..=e] {
            l += n[0];
            for k in 0..3 {
                h[k] += n[1 + k];
                u[k] += n[4 + k];
            }
            for s in 0..9 {
                r[s] += n[7 + s];
            }
        }
        h = h.map(|h| h / l);
        u = u.map(|u| u / l);
        for k in 0..3 {
            for j in 0..3 {
                r[k * 3 + j] -= l * h[k] * u[j];
            }
        }
        let [mut d, mut v, mut x, mut b] = self.q[t];
        let o = &mut self.r;
        let mut y = 0;
        loop {
            *o = [
                1.0 - 2.0 * (v * v + x * x),
                2.0 * (d * v - x * b),
                2.0 * (d * x + v * b),
                2.0 * (d * v + x * b),
                1.0 - 2.0 * (d * d + x * x),
                2.0 * (v * x - d * b),
                2.0 * (d * x - v * b),
                2.0 * (v * x + d * b),
                1.0 - 2.0 * (d * d + v * v),
            ];
            if y >= iters {
                break;
            }
            y += 1;
            let (mut w, mut s, mut m, mut k) = (0.0, 0.0, 0.0, 1e-9);
            for a in 0..3 {
                let (l, p, n) = (o[a], o[a + 3], o[a + 6]);
                let (h, q, z) = (r[a], r[a + 3], r[a + 6]);
                w += p * z - n * q;
                s += n * h - l * z;
                m += l * q - p * h;
                k += l * h + p * q + n * z;
            }
            k = 1.0 / k.abs();
            w *= k;
            s *= k;
            m *= k;
            let t = (w * w + s * s + m * m).sqrt();
            if t < 1e-7 {
                break;
            }
            let e = sin(t / 2.0) / t;
            let k = cos(t / 2.0);
            w *= e;
            s *= e;
            m *= e;
            let z = k * d + w * b + s * x - m * v;
            let dd = k * v - w * x + s * b + m * d;
            let rr = k * x + w * v - s * d + m * b;
            let i = k * b - w * d - s * v - m * x;
            let c = 1.0 / (z * z + dd * dd + rr * rr + i * i).sqrt();
            d = z * c;
            v = dd * c;
            x = rr * c;
            b = i * c;
        }
        self.q[t..=e].fill([d, v, x, b]);
        self.t = std::array::from_fn(|k| h[k] - o[k * 3] * u[0] - o[k * 3 + 1] * u[1] - o[k * 3 + 2] * u[2]);
    }

    pub fn step(&mut self, t: &mut Skin, id: usize) {
        self.w.fill(1.0);
        let e = &t.panels[id];
        for m in &e.mounts {
            let r = &t.mounts[*m];
            if !r.broken && !t.panels[r.to].loose {
                for o in &r.own.i {
                    self.w[o - e.a] = HEAVY;
                }
            }
        }
        self.pull(t, id, false);
    }

    /// Pulls the panel towards its rigid sections. `last` also checks for breaking.
    pub fn pull(&mut self, t: &mut Skin, id: usize, last: bool) {
        self.sums(&t.x, &t.x0, &t.hit, t.panels[id].a);
        let (mut p, mut g) = (0.0, None);
        let mut m = 0;
        while m < self.ns {
            let mut d = m;
            while self.whole[d] {
                d += 1;
            }
            self.fit(m, d, 3);
            let (c, v) = (self.r, self.t);
            if last && d > m {
                let (mut f, mut q) = ([0.0; 3], [0.0; 3]);
                for e in m..d {
                    let (h, z) = (&self.s[e], &self.s[e + 1]);
                    let n = h[0];
                    let u = [h[4], h[5], h[6]];
                    let a: [f64; 3] = std::array::from_fn(|k| h[1 + k] / n);
                    let w: [f64; 3] = std::array::from_fn(|k| {
                        h[1 + k] - c[k * 3] * u[0] - c[k * 3 + 1] * u[1] - c[k * 3 + 2] * u[2] - n * v[k]
                    });
                    for k in 0..3 {
                        f[k] += w[k];
                    }
                    q[0] += a[1] * w[2] - a[2] * w[1];
                    q[1] += a[2] * w[0] - a[0] * w[2];
                    q[2] += a[0] * w[1] - a[1] * w[0];
                    let b: [f64; 3] = std::array::from_fn(|k| (a[k] + z[1 + k] / z[0]) / 2.0);
                    let j = [
                        q[0] - b[1] * f[2] + b[2] * f[1],
                        q[1] - b[2] * f[0] + b[0] * f[2],
                        q[2] - b[0] * f[1] + b[1] * f[0],
                    ];
                    let l = dot(j, j).sqrt();
                    if l > p {
                        p = l;
                        g = Some(e);
                    }
                }
            }
            for &y in &self.ord[self.st[m]..self.st[d + 1]] {
                let w = y * 3;
                let s = at3(&t.x0, w);
                for k in 0..3 {
                    let r = t.x[w + k] as f64;
                    let to = c[k * 3] * s[0] + c[k * 3 + 1] * s[1] + c[k * 3 + 2] * s[2] + v[k];
                    t.x[w + k] = (r + (to - r) * STIFF) as f32;
                }
            }
            m = d + 1;
        }
        if let Some(g) = g.filter(|_| last && p > SNAP) {
            self.snap(g, t, id);
        }
    }
}

#[derive(Clone)]
pub enum Far {
    Plate(Plate),
    Board(Board),
}
