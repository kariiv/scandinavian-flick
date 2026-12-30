//! Maps of the stages: the road, the land around it and the height along the way, drawn as pictures.
use crate::pacenote::{read, Card, Kind};
use crate::render::ui::letters;
use crate::stage::{surf, Course, Ground, Stage};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{Arc, Mutex, OnceLock};

/// The part of the page the road has to fit in when the land is measured: x, y, width, height, and the edge kept free.
const ROOM: [f64; 4] = [0.0, 150.0, 1330.0, 660.0];
const EDGE: f64 = 84.0;
const RED: &str = "#c81e27";
const INK: &str = "#12181b";

/// Heights on a grid that covers the page.
struct Relief {
    u0: f64,
    v0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    h: Vec<f32>,
    wet: Option<Vec<f32>>,
    lo: f64,
    hi: f64,
}

pub struct Map {
    pub snow: bool,
    /// The map lies on its side, so north is to the left.
    pub turn: bool,
    /// u0, u1, v0, v1.
    bounds: [f64; 4],
    pts: Vec<[f64; 2]>,
    /// Side roads.
    sides: Vec<Vec<[f64; 2]>>,
    prof: Vec<f64>,
    step: f64,
    pub length: f64,
    lo: f64,
    hi: f64,
    /// Height above the sea of what is 0 here.
    base: f64,
    pub up: f64,
    pub down: f64,
    splits: [f64; 3],
    relief: Relief,
    /// What to watch for on the way: metres from the start, and the note.
    pub watch: Vec<(f64, Card)>,
    /// The kinds of road and how many percent of the way each makes, the most first.
    pub ground: Vec<(&'static str, u32)>,
}

/// A picture in red, green, blue and opacity.
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
fn path(p: &[[f64; 2]]) -> String {
    let mut s = String::new();
    for (i, p) in p.iter().enumerate() {
        let _ = write!(s, "{}{} {}", if i == 0 { 'M' } else { 'L' }, r1(p[0]), r1(p[1]));
    }
    s
}
/// The same with rounded corners.
fn curve(p: &[[f64; 2]], s: &mut String) {
    let _ = write!(s, "M{} {}", r1(p[0][0]), r1(p[0][1]));
    for w in p[1..].windows(2) {
        let [a, b] = [w[0], w[1]];
        let _ = write!(s, "Q{} {} {} {}", r1(a[0]), r1(a[1]), r1((a[0] + b[0]) / 2.0), r1((a[1] + b[1]) / 2.0));
    }
    let e = p[p.len() - 1];
    let _ = write!(s, "L{} {}", r1(e[0]), r1(e[1]));
}

/// Lines of equal height, in cells of the grid.
fn contours(h: &[f32], nx: usize, ny: usize, t: f32) -> Vec<Vec<[f64; 2]>> {
    // A point lies on the edge to the right of a corner (even) or below it (odd).
    let mut at: HashMap<usize, [f64; 2]> = HashMap::new();
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order = vec![];
    let part = |a: f32, b: f32| ((t - a) / (b - a)) as f64;
    for y in 0..ny - 1 {
        for x in 0..nx - 1 {
            let g = y * nx + x;
            let (a, b, c, d) = (h[g], h[g + 1], h[g + nx + 1], h[g + nx]);
            let kind = (a > t) as u8 | ((b > t) as u8) << 1 | ((c > t) as u8) << 2 | ((d > t) as u8) << 3;
            if kind == 0 || kind == 15 {
                continue;
            }
            let (fx, fy) = (x as f64, y as f64);
            let top = (g * 2, || [fx + part(a, b), fy]);
            let low = ((g + nx) * 2, || [fx + part(d, c), fy + 1.0]);
            let left = (g * 2 + 1, || [fx, fy + part(a, d)]);
            let right = ((g + 1) * 2 + 1, || [fx + 1.0, fy + part(b, c)]);
            let mut join = |p: (usize, [f64; 2]), q: (usize, [f64; 2])| {
                at.entry(p.0).or_insert(p.1);
                at.entry(q.0).or_insert(q.1);
                for (i, j) in [(p.0, q.0), (q.0, p.0)] {
                    let e = next.entry(i).or_insert_with(|| {
                        order.push(i);
                        vec![]
                    });
                    e.push(j);
                }
            };
            let top = || (top.0, top.1());
            let low = || (low.0, low.1());
            let left = || (left.0, left.1());
            let right = || (right.0, right.1());
            match kind {
                1 | 14 => join(left(), top()),
                2 | 13 => join(top(), right()),
                3 | 12 => join(left(), right()),
                4 | 11 => join(right(), low()),
                6 | 9 => join(top(), low()),
                7 | 8 => join(left(), low()),
                5 => {
                    join(left(), top());
                    join(right(), low());
                }
                _ => {
                    join(top(), right());
                    join(left(), low());
                }
            }
        }
    }
    let mut out = vec![];
    // Open lines first, from their ends; then closed ones.
    for open in [true, false] {
        for &i in &order {
            let n = next[&i].len();
            if n == 0 || open && n != 1 {
                continue;
            }
            let mut line = vec![at[&i]];
            let mut now = i;
            while let Some(to) = next.get_mut(&now).and_then(|v| if v.is_empty() { None } else { Some(v.remove(0)) }) {
                let back = next.get_mut(&to).unwrap();
                if let Some(k) = back.iter().position(|b| *b == now) {
                    back.remove(k);
                }
                line.push(at[&to]);
                now = to;
            }
            out.push(line);
        }
    }
    out
}

fn fit(b: [f64; 4], room: [f64; 4], pad: f64) -> [f64; 3] {
    let k = f64::min((room[2] - 2.0 * pad) / (b[1] - b[0]), (room[3] - 2.0 * pad) / (b[3] - b[2]));
    [k, room[0] + room[2] / 2.0 - k * (b[0] + b[1]) / 2.0, room[1] + room[3] / 2.0 - k * (b[2] + b[3]) / 2.0]
}

impl Relief {
    fn new(s: &Stage, bounds: [f64; 4], turn: bool) -> Relief {
        let [k, ox, oy] = fit(bounds, ROOM, EDGE);
        let (u0, u1) = ((-340.0 - ox) / k, (1940.0 - ox) / k);
        let (v0, v1) = ((-90.0 - oy) / k, (1220.0 - oy) / k);
        let cell = (u1 - u0) / 240.0;
        // Beyond the edge the invented land is mirrored.
        let edge = s.size.map(|v| v / 2.0 - 5.0);
        let back = |v: f64, k: usize| {
            let e = edge[k];
            (if v > e { 2.0 * e - v } else if v < -e { -2.0 * e - v } else { v }).clamp(-e, e)
        };
        let look = |x: f64, y: f64| {
            let (u, v) = (u0 + x * cell, v0 + y * cell);
            let (x, z) = if turn { (-v, u) } else { (u, v) };
            if !s.course.0.made && (x.abs() > edge[0] || z.abs() > edge[1]) {
                // Real land goes on.
                return Ground { h: s.natural(x, z), ..Ground::default() };
            }
            s.ground(back(x, 0), back(z, 1))
        };
        let (nx, ny) = (((u1 - u0) / cell).ceil() as usize + 1, ((v1 - v0) / cell).ceil() as usize + 1);
        let (mut h, mut water) = (vec![0f32; nx * ny], vec![false; nx * ny]);
        let (mut lo, mut hi) = (1e9, -1e9);
        for y in 0..ny {
            for x in 0..nx {
                let g = look(x as f64, y as f64);
                water[y * nx + x] = g.surf == surf::WATER;
                if g.h.is_finite() {
                    let y0 = g.h + s.base;
                    h[y * nx + x] = y0 as f32;
                    (lo, hi) = (f64::min(lo, y0), f64::max(hi, y0));
                }
            }
        }
        let inner = || (1..ny - 1).flat_map(|y| (1..nx - 1).map(move |x| (x, y)));
        let mut soft = h.clone();
        for (x, y) in inner() {
            let i = y * nx + x;
            let side = h[i - 1] + h[i + 1] + h[i - nx] + h[i + nx];
            let far = h[i - nx - 1] + h[i - nx + 1] + h[i + nx - 1] + h[i + nx + 1];
            soft[i] = (h[i] * 4.0 + 2.0 * side + far) / 16.0;
        }
        let wet = water.contains(&true).then(|| {
            let mut m = vec![0f32; nx * ny];
            for (x, y) in inner() {
                let near = (y - 1..=y + 1).any(|b| water[b * nx + x - 1..=b * nx + x + 1].contains(&true));
                if near {
                    let n = (0..9).filter(|i| {
                        let (dx, dy) = ((i % 3) as f64 - 1.0, (i / 3) as f64 - 1.0);
                        look(x as f64 + dx / 3.0, y as f64 + dy / 3.0).surf == surf::WATER
                    });
                    m[y * nx + x] = n.count() as f32 / 9.0;
                }
            }
            let mut w = vec![0f32; nx * ny];
            for (x, y) in inner() {
                let i = y * nx + x;
                w[i] = (m[i] * 4.0 + m[i - 1] + m[i + 1] + m[i - nx] + m[i + nx]) / 8.0;
            }
            w
        });
        Relief { u0, v0, cell, nx, ny, h: soft, wet, lo, hi }
    }

    /// Light from the upper left: how bright (up to 1) or dark (down to -1) the land is here.
    fn shade(&self, x: usize, y: usize) -> f64 {
        let at = |x: usize, y: usize| self.h[y * self.nx + x] as f64;
        let k = 1.5 / self.cell;
        let p = (at((x + 1).min(self.nx - 1), y) - at(x.max(1) - 1, y)) * k;
        let g = (at(x, (y + 1).min(self.ny - 1)) - at(x, y.max(1) - 1)) * k;
        let d = (p * 0.62 + g * 0.62 + 1.0) / (p * p + g * g + 4.0).sqrt() - 0.5;
        if d < 0.0 { -(d * -1.55).min(1.0) * 150.0 / 255.0 } else { (d * 2.0).min(1.0) * 210.0 / 255.0 }
    }
}

impl Map {
    pub fn new(s: &Stage) -> Map {
        let (a, b) = (s.start_s, s.finish_s.min(s.n - 1));
        let range = |v: &[f32]| v[a..=b].iter().fold([1e9f64, -1e9], |r, v| [r[0].min(*v as f64), r[1].max(*v as f64)]);
        let ([x0, x1], [z0, z1], [lo, hi]) = (range(&s.x), range(&s.z), range(&s.y));
        let (mut up, mut down) = (0.0, 0.0);
        for i in (a + 10..=b).step_by(10) {
            let d = s.y[i] as f64 - s.y[i - 10] as f64;
            if d > 0.0 { up += d } else { down -= d }
        }
        let turn = z1 - z0 > (x1 - x0) * 1.15;
        let step = (((b - a) as f64 / 900.0).round() as usize).max(1);
        let (mut pts, mut prof) = (vec![], vec![]);
        for i in (a..b).step_by(step).chain([b]) {
            let (x, z) = (s.x[i] as f64, s.z[i] as f64);
            pts.push(if turn { [z, -x] } else { [x, z] });
            prof.push(s.y[i] as f64);
        }
        let bounds = if turn { [z0, z1, -x1, -x0] } else { [x0, x1, z0, z1] };
        Map {
            snow: s.is_snow(),
            turn,
            bounds,
            pts,
            sides: s.sides.iter().map(|q| q.line.iter().map(|[x, z]| if turn { [*z, -*x] } else { [*x, *z] }).collect()).collect(),
            prof,
            step: step as f64,
            length: (b - a) as f64,
            lo,
            hi,
            base: s.base,
            up: up.round(),
            down: down.round(),
            splits: s.splits.map(|p| p as f64 - s.start_s as f64),
            relief: Relief::new(s, bounds, turn),
            watch: watch(s, (b - a) as f64),
            ground: ground(s),
        }
    }

    /// Small, 150 by 58: the ground under the road, floor and splits, and the line of the road.
    pub fn small(&self) -> [String; 3] {
        let tall = f64::max(24.0, self.hi - self.lo);
        let low = self.lo - (tall - (self.hi - self.lo)) / 2.0;
        let (x, y) = (|s: f64| 2.0 + 146.0 * s / self.length, |v: f64| 52.0 - 44.0 * (v - low) / tall);
        let n = self.prof.len();
        let pts: Vec<_> = (0..n).step_by(2).chain([n - 1]).map(|i| [x(self.length.min(i as f64 * self.step)), y(self.prof[i])]).collect();
        let line = path(&pts);
        let mut floor = r##"<path d="M2 52H148" stroke="currentColor" stroke-width="3"/>"##.to_string();
        for s in self.splits {
            let top = y(self.prof[((s / self.step).round() as usize).min(n - 1)]);
            let _ = write!(floor, r##"<path d="M{} 52V{}" stroke="currentColor" stroke-width="2.5"/>"##, r1(x(s)), r1(top));
        }
        [
            format!(r##"<path d="{line}L148 52L2 52Z" fill="currentColor"/>"##),
            floor,
            format!(r##"<path d="{line}" fill="none" stroke="currentColor" stroke-width="5" stroke-linejoin="round"/>"##),
        ]
    }
    /// The road at a place on the way, drawn like an arrow in a road book, 120 by 120.
    pub fn tulip(&self, s: f64) -> String {
        let n = &self.pts;
        let at = |p: f64| ((p / self.step).round().max(0.0) as usize).min(n.len() - 1);
        let way = |p: usize| (n[p + 1][0] - n[p][0]).atan2(n[p + 1][1] - n[p][1]);
        // As far as the corner goes, and a little of the straight after it.
        let last = (n.len() - 3).min(at(s + 260.0));
        let (mut end, mut bent, mut straight) = (last.max(at(s)), 0.0, 0.0);
        for p in at(s)..last {
            let g = way(p + 1) - way(p);
            let g = g.sin().atan2(g.cos());
            bent += g.abs();
            straight = if g.abs() / self.step < 0.0045 { straight + self.step } else { 0.0 };
            if bent > 0.25 && straight >= 18.0 {
                end = (p + (12.0 / self.step).ceil() as usize).min(n.len() - 1);
                break;
            }
        }
        let road: Vec<[f64; 2]> = n[at(s - 45.0)..=end].iter().map(|p| if self.turn { [-p[1], p[0]] } else { *p }).collect();
        let from = road[0];
        let to = road[4.min(road.len() - 1)];
        let (r, c) = (to[0] - from[0]).atan2(to[1] - from[1]).sin_cos();
        // Up the page is the way one comes.
        let mut f: Vec<[f64; 2]> = road
            .iter()
            .map(|p| {
                let (x, y) = (p[0] - from[0], p[1] - from[1]);
                [-(x * c - y * r), -(x * r + y * c)]
            })
            .collect();
        let (l, h) = (f[f.len() - 1], f[f.len().saturating_sub(5)]);
        let (ts, tc) = (l[0] - h[0]).atan2(-(l[1] - h[1])).sin_cos();
        let head = |f: &[[f64; 2]]| {
            let [x, y] = f[f.len() - 1];
            [[x + ts * 18.45, y - tc * 18.45], [x + tc * 13.5, y + ts * 13.5], [x - tc * 13.5, y - ts * 13.5]]
        };
        for d in 0..3 {
            let all: Vec<_> = f.iter().copied().chain(head(&f)).collect();
            let range = |k: usize| all.iter().fold([1e9f64, -1e9], |r, p| [r[0].min(p[k]), r[1].max(p[k])]);
            let ([x0, x1], [y0, y1]) = (range(0), range(1));
            let k = if d == 2 { 1.0 } else { f64::min(88.0 / (x1 - x0), 88.0 / (y1 - y0)) };
            f.iter_mut().for_each(|p| *p = [60.0 + (p[0] - (x0 + x1) / 2.0) * k, 60.0 + (p[1] - (y0 + y1) / 2.0) * k]);
        }
        format!(
            r##"<path d="{}" fill="none" stroke="currentColor" stroke-width="9" stroke-linejoin="round"/><path d="{}Z" fill="currentColor"/><circle cx="{}" cy="{}" r="10" fill="currentColor"/>"##,
            path(&f), path(&head(&f)), r1(f[0][0]), r1(f[0][1])
        )
    }

    fn room(page: [f64; 2]) -> [f64; 4] {
        [0.0, ROOM[1], page[0] - 590.0, page[1] - 420.0]
    }
    /// A round length for the scale on a page of this size: metres, and how long that is on the page.
    pub fn scale(&self, page: [f64; 2]) -> (f64, f64) {
        let k = fit(self.bounds, Map::room(page), EDGE)[0];
        let m = [1000.0, 500.0, 250.0, 200.0, 100.0].into_iter().find(|m| m * k < 260.0).unwrap_or(100.0);
        (m, m * k)
    }

    /// The whole page behind the choice of a stage.
    fn sheet(&self, page: [f64; 2], w: u32, h: u32) -> Picture {
        let room = Map::room(page);
        let [k, ox, oy] = fit(self.bounds, room, EDGE);
        let on = |p: [f64; 2]| [ox + p[0] * k, oy + p[1] * k];
        let (paper, line, dark, light) = if self.snow {
            ([234.0, 239.0, 241.0], "#5f88a3", [84.0, 112.0, 140.0], [255.0; 3])
        } else {
            ([223.0, 230.0, 210.0], "#a8763c", [58.0, 70.0, 38.0], [250.0, 251.0, 238.0])
        };
        let back = if self.snow { "#eaeff1" } else { "#dfe6d2" };
        let g = &self.relief;
        let from = on([g.u0, g.v0]);
        let t = g.cell * k;

        // The land, lit from the upper left.
        let shades: Vec<f64> = (0..g.nx * g.ny).map(|i| g.shade(i % g.nx, i / g.nx)).collect();
        let mut map = tiny_skia::Pixmap::new(w, h).expect("a page with a size");
        let px = page[0] / w as f64;
        for (i, out) in map.data_mut().chunks_exact_mut(4).enumerate() {
            let x = (((i as u32 % w) as f64 + 0.5) * px - from[0]) / t;
            let y = (((i as u32 / w) as f64 + 0.5) * px - from[1]) / t;
            let (x, y) = (x.clamp(0.0, g.nx as f64 - 1.001), y.clamp(0.0, g.ny as f64 - 1.001));
            let (ix, iy) = (x as usize, y as usize);
            let (fx, fy) = (x - ix as f64, y - iy as f64);
            let at = |a: usize, b: usize| shades[(iy + b) * g.nx + ix + a];
            let s = (at(0, 0) * (1.0 - fx) + at(1, 0) * fx) * (1.0 - fy) + (at(0, 1) * (1.0 - fx) + at(1, 1) * fx) * fy;
            let (to, a) = (if s < 0.0 { dark } else { light }, s.abs() * 0.62);
            for c in 0..3 {
                out[c] = (paper[c] + (to[c] - paper[c]) * a).round() as u8;
            }
            out[3] = 255;
        }

        let mut p = String::new();
        let grid = |l: &[[f64; 2]]| l.iter().map(|c| [from[0] + c[0] * t, from[1] + c[1] * t]).collect::<Vec<_>>();
        if let Some(wet) = &g.wet {
            for l in contours(wet, g.nx, g.ny, 0.3).iter().filter(|l| l.len() > 5) {
                let mut d = String::new();
                curve(&grid(l), &mut d);
                let _ = write!(p, r##"<path d="{d}" fill="#8fbdd6" stroke="#3c7ba3" stroke-width="2"/>"##);
            }
        }
        let every = [2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
        let every = every.into_iter().find(|e| (g.hi - g.lo) / e <= 22.0).unwrap_or(200.0);
        let (mut thin, mut thick, mut names) = (String::new(), String::new(), String::new());
        let mut i = (g.lo / every).ceil();
        while i * every < g.hi {
            for l in contours(&g.h, g.nx, g.ny, (i * every) as f32).iter().filter(|l| l.len() >= 7) {
                let l = grid(l);
                if i as i64 % 5 != 0 {
                    curve(&l, &mut thin);
                    continue;
                }
                curve(&l, &mut thick);
                if l.len() > 46 {
                    let o = (l.len() as f64 * 0.37) as usize;
                    let (n, m) = (l[o], l[(o + 2).min(l.len() - 1)]);
                    let mut turn = (m[1] - n[1]).atan2(m[0] - n[0]).to_degrees();
                    if turn > 90.0 { turn -= 180.0 }
                    if turn < -90.0 { turn += 180.0 }
                    if n[0] > 20.0 && n[0] < page[0] - 20.0 && n[1] > 20.0 && n[1] < page[1] - 20.0 {
                        let d = letters(&format!("{}", i * every), 15.0, 600.0, 100.0, 0.5);
                        let _ = write!(
                            names,
                            r##"<g transform="translate({} {}) rotate({}) translate(0 6)"><path d="{d}" fill="{back}" stroke="{back}" stroke-width="5"/><path d="{d}" fill="{line}"/></g>"##,
                            r1(n[0]), r1(n[1]), r1(turn)
                        );
                    }
                }
            }
            i += 1.0;
        }
        let _ = write!(p, r##"<path d="{thin}" fill="none" stroke="{line}" stroke-width="1.3" opacity=".62"/><path d="{thick}" fill="none" stroke="{line}" stroke-width="2.4" opacity=".8"/>{names}"##);

        // Public roads that leave the stage.
        let mut d = String::new();
        for l in &self.sides {
            d += &path(&l.iter().map(|p| on(*p)).collect::<Vec<_>>());
        }
        let _ = write!(p, r##"<path d="{d}" fill="none" stroke="#6d756f" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><path d="{d}" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round"/>"##);
        self.route(&mut p, room);
        // The height along the way, on a plate of its own.
        let (y, hh) = (page[1] - 44.0 - 204.0, 204.0);
        let _ = write!(
            p,
            r##"<rect x="50.500" y="{}" width="1227" height="{}" rx="5.500" fill="#f2f4f1" stroke="{INK}" stroke-width="5"/><g transform="translate(61 {})">{}</g>"##,
            y + 2.5, hh - 5.0, y + 17.0, self.profile([1200.0, 176.0], [78.0, 24.0, 26.0, 40.0], RED, INK, 1.0, true)
        );
        paint(&mut map, &p, page);
        Picture { w, h, px: map.take() }
    }

    /// The road with its start, finish, splits and kilometres.
    fn route(&self, p: &mut String, room: [f64; 4]) {
        let [k, ox, oy] = fit(self.bounds, room, EDGE);
        let m: Vec<[f64; 2]> = self.pts.iter().map(|p| [ox + p[0] * k, oy + p[1] * k]).collect();
        let d = path(&m);
        let _ = write!(p, r##"<path d="{d}" fill="none" stroke="#fff" stroke-width="20.700" stroke-linejoin="round" stroke-linecap="round"/><path d="{d}" fill="none" stroke="{RED}" stroke-width="9" stroke-linejoin="round" stroke-linecap="round"/>"##);
        let last = m.len() - 1;
        // Where the road is after this many metres, and its direction there.
        let at = |s: f64| {
            let f = (s / self.step).clamp(0.0, last as f64);
            let i = f as usize;
            let (a, b, k) = (m[i], m[(i + 1).min(last)], f - f.floor());
            let (c, e) = (m[(i + 4).min(last)], m[i.max(4) - 4]);
            ([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k], (c[1] - e[1]).atan2(c[0] - e[0]))
        };
        // The freest place for a sign this far from the road.
        let mut taken: Vec<[f64; 2]> = vec![];
        let mut place = |s: f64, far: f64| {
            let (a, h) = at(s);
            let (mut best, mut room_there) = (None, -1.0);
            for z in 0..16 {
                let t = h + std::f64::consts::PI * (0.5 + z as f64 / 8.0);
                let q = [a[0] + t.cos() * far, a[1] + t.sin() * far];
                if q[0] < room[0] + 30.0 || q[0] > room[0] + room[2] - 30.0 || q[1] < room[1] + 30.0 || q[1] > room[1] + room[3] - 30.0 {
                    continue;
                }
                let away = |o: &[f64; 2]| (o[0] - q[0]).hypot(o[1] - q[1]);
                let c = m.iter().step_by(2).map(away).fold(1e9, f64::min);
                let c = taken.iter().map(|o| away(o) - 26.0).fold(c, f64::min);
                if c > room_there + 1.5 {
                    (room_there, best) = (c, Some(q));
                }
            }
            let q = best.unwrap_or([a[0], a[1] - far]);
            taken.push(q);
            (a, h, q)
        };
        let mut signs = String::new();
        let mut sign = |s: f64, inside: &str, fill: &str, size: f64, far: f64| {
            let (a, _, q) = place(s, far);
            let _ = write!(
                signs,
                r##"<path d="M{} {}L{} {}" stroke="{INK}" stroke-width="4"/><circle cx="{}" cy="{}" r="8" fill="#fff" stroke="{INK}" stroke-width="4"/><g transform="translate({} {})"><rect x="{}" y="{}" width="{size}" height="{size}" rx="5" fill="{fill}" stroke="{INK}" stroke-width="4"/>{inside}</g>"##,
                r1(a[0]), r1(a[1]), r1(q[0]), r1(q[1]), r1(a[0]), r1(a[1]), r1(q[0]), r1(q[1]), -size / 2.0, -size / 2.0
            );
        };
        sign(0.0, r##"<path d="M-9-15V16M-9-14H14L8-6l6 8H-9" fill="none" stroke="#fff" stroke-width="5"/>"##, RED, 52.0, 62.0);
        sign(self.length, r##"<path d="M-15-15h10v10h-10zM5-15h10v10H5zM-5-5H5V5H-5zM-15 5h10v10h-10zM5 5h10v10H5z" fill="#12181b"/>"##, "#fff", 52.0, 62.0);
        for (i, s) in self.splits.iter().enumerate() {
            let d = letters(&format!("{}", i + 1), 30.0, 800.0, 100.0, 0.5);
            sign(*s, &format!(r##"<path transform="translate(0 11)" d="{d}" fill="{INK}"/>"##), "#ffc800", 42.0, 54.0);
        }
        let mut km = 1000.0;
        while km < self.length - 250.0 {
            if !self.splits.iter().any(|s| (s - km).abs() < 90.0) {
                let (a, h, q) = place(km, 30.0);
                let (c, s) = ((h + std::f64::consts::FRAC_PI_2).cos() * 11.0, (h + std::f64::consts::FRAC_PI_2).sin() * 11.0);
                let d = letters(&format!("{}", km / 1000.0), 22.0, 800.0, 100.0, 0.5);
                let _ = write!(
                    p,
                    r##"<path d="M{} {}L{} {}" stroke="{INK}" stroke-width="4"/><g transform="translate({} {})"><path d="{d}" fill="#fff" stroke="#fff" stroke-width="6" stroke-linejoin="round"/><path d="{d}" fill="{INK}"/></g>"##,
                    r1(a[0] - c), r1(a[1] - s), r1(a[0] + c), r1(a[1] + s), r1(q[0]), r1(q[1] + 7.0)
                );
            }
            km += 1000.0;
        }
        p.push_str(&signs);
    }

    /// Height along the way. `edge`: left, right, top, bottom.
    fn profile(&self, [w, h]: [f64; 2], [l, r, t, b]: [f64; 4], line: &str, ink: &str, size: f64, words: bool) -> String {
        let n = self.prof.len();
        let tall = f64::max(24.0, self.hi - self.lo);
        let low = self.lo - (tall - (self.hi - self.lo)) / 2.0;
        let x = |s: f64| l + (w - l - r) * s / self.length;
        let y = |v: f64| h - b - (h - t - b) * (v - low) / tall;
        let mut pts: Vec<_> = (0..n).step_by(2).map(|i| [x(self.length.min(i as f64 * self.step)), y(self.prof[i])]).collect();
        pts.push([x(self.length), y(self.prof[n - 1])]);
        let (g, floor) = (path(&pts), h - b);
        let mut v = format!(
            r##"<path d="{g}L{} {floor}L{l} {floor}Z" fill="{ink}" opacity=".1"/><path d="M{l} {floor}H{}" stroke="{ink}" stroke-width="3"/>"##,
            r1(x(self.length)), w - r
        );
        let word = |v: &mut String, t: &str, x: f64, y: f64, side: f64| {
            let d = letters(t, 21.0, 600.0, 92.0, side);
            let _ = write!(v, r##"<path transform="translate({} {})" d="{d}" fill="{ink}"/>"##, r1(x), r1(y));
        };
        for (i, s) in self.splits.iter().enumerate() {
            let top = y(self.prof[((s / self.step).round() as usize).min(n - 1)]);
            let _ = write!(v, r##"<path d="M{} {floor}V{}" stroke="{ink}" stroke-width="2.500"/>"##, r1(x(*s)), r1(top));
            if words {
                word(&mut v, &format!("Split {}", i + 1), x(*s), h - 10.0, 0.5);
            }
        }
        let _ = write!(v, r##"<path d="{g}" fill="none" stroke="{line}" stroke-width="{}" stroke-linejoin="round"/>"##, 5.0 * size);
        if words {
            word(&mut v, "Start", l, h - 10.0, 0.0);
            word(&mut v, "Finish", w - r, h - 10.0, 1.0);
            word(&mut v, &format!("{:.0} m", self.hi + self.base), l - 12.0, y(self.hi) + 7.0, 1.0);
            word(&mut v, &format!("{:.0} m", self.lo + self.base), l - 12.0, f64::max(y(self.hi) + 34.0, y(self.lo) + 4.0), 1.0);
        }
        v
    }

    /// What is seen while the stage is made: its road and heights on black.
    fn waiting(&self, page: [f64; 2], w: u32, h: u32) -> Picture {
        let mut map = tiny_skia::Pixmap::new(w, h).expect("a page with a size");
        map.fill(tiny_skia::Color::from_rgba8(0x12, 0x18, 0x1b, 255));
        let [k, ox, oy] = fit(self.bounds, [0.0, 0.0, 620.0, 470.0], 16.0);
        let m: Vec<[f64; 2]> = self.pts.iter().map(|p| [ox + p[0] * k, oy + p[1] * k]).collect();
        let (a, b) = (m[0], m[m.len() - 1]);
        let wide = page[0] - 120.0;
        let p = format!(
            r##"<g transform="translate({} 84)"><path d="{}" fill="none" stroke="#ffc800" stroke-width="9" stroke-linejoin="round"/><circle cx="{}" cy="{}" r="10" fill="#f2f4f1"/><circle cx="{}" cy="{}" r="9" fill="{INK}" stroke="#f2f4f1" stroke-width="5"/></g><g transform="translate(60 {}) scale({})">{}</g>"##,
            page[0] - 716.0, path(&m), r1(a[0]), r1(a[1]), r1(b[0]), r1(b[1]),
            page[1] - 124.0 - 420.0 * wide / 1800.0, wide / 1800.0,
            self.profile([1800.0, 420.0], [60.0, 60.0, 40.0, 56.0], "#ffc800", "#f2f4f1", 1.8, true)
        );
        paint(&mut map, &p, page);
        Picture { w, h, px: map.take() }
    }
}

fn paint(to: &mut tiny_skia::Pixmap, svg: &str, page: [f64; 2]) {
    let doc = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}">{svg}</svg>"##, page[0], page[1]);
    let tree = usvg::Tree::from_str(&doc, &Default::default(), &Default::default()).expect("map");
    let k = to.width() as f32 / page[0] as f32;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut to.as_mut());
}

#[derive(Default)]
struct Slot {
    map: OnceLock<Map>,
    asked: std::sync::Once,
}
fn slot(course: Course, reverse: bool) -> &'static Slot {
    static ALL: Mutex<Option<HashMap<(Course, bool), &'static Slot>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap();
    // One for each road and direction, kept for good.
    all.get_or_insert_default().entry((course, reverse)).or_insert_with(|| Box::leak(Box::default()))
}
/// The map of a stage. Making it takes a moment.
pub fn map(course: Course, reverse: bool) -> &'static Map {
    slot(course, reverse).map.get_or_init(|| Map::new(&Stage::build(course, reverse, false)))
}
/// The same if it is there already.
pub fn ready(course: Course, reverse: bool) -> Option<&'static Map> {
    slot(course, reverse).map.get()
}
/// The same, and has it made if it is not there.
pub fn ask(course: Course, reverse: bool) -> Option<&'static Map> {
    slot(course, reverse).asked.call_once(|| {
        std::thread::spawn(move || map(course, reverse));
    });
    ready(course, reverse)
}

/// The kinds of road from start to finish in whole percent, which make 100 together.
pub fn ground(s: &Stage) -> Vec<(&'static str, u32)> {
    let (a, b) = (s.start_s, s.finish_s.min(s.n - 1));
    let mut all: Vec<(&'static str, usize)> = vec![];
    for i in a..b {
        let k = match s.surf_c[i] {
            surf::ASPHALT if s.lines[i] > 0.5 => "Tarmac with lines",
            surf::ASPHALT => "Asphalt",
            surf::LOOSE => "Loose gravel",
            surf::SNOW | surf::DEEP_SNOW => "Snow",
            surf::ICE => "Ice",
            surf::WATER => "Water",
            _ => "Gravel",
        };
        match all.iter_mut().find(|v| v.0 == k) {
            Some(v) => v.1 += 1,
            None => all.push((k, 1)),
        }
    }
    all.sort_by_key(|v| std::cmp::Reverse(v.1));
    // What is there at all is at least 1; the most common takes what is left over.
    let mut out: Vec<_> = all.iter().map(|(k, n)| (*k, (((n * 100) as f64 / (b - a) as f64).round() as u32).max(1))).collect();
    let rest: u32 = out.iter().skip(1).map(|v| v.1).sum();
    if let Some(v) = out.first_mut() {
        v.1 = 100 - rest;
    }
    out
}

/// Up to five notes to be careful about, spread along the way: metres from the start and what the note says.
fn watch(s: &Stage, length: f64) -> Vec<(f64, Card)> {
    let weigh = |c: &Card| {
        let has = |f: &str| matches!(c.kind, Kind::Sign(k) if k == f) || c.features.contains(&f);
        let any = |m: &str| c.mods.iter().any(|x| x == m) as i32;
        let of = |f: &str, w: i32| has(f) as i32 * w;
        of("caution2", 9) + of("caution", 6) + of("jump", 7) + of("water", 6) + of("bridge", 5)
            + matches!(c.kind, Kind::Hairpin | Kind::Square) as i32 * 5
            + match c.sev { Some(1) => 4, Some(2) => 2, _ => 0 }
            + any("tightens") * 3 + any("dontcut") * 2
    };
    let all: Vec<(f64, Card, i32)> = s
        .notes
        .iter()
        .map(|n| {
            let c = read(&n.tokens);
            let w = weigh(&c);
            (n.s - s.start_s as f64, c, w)
        })
        .collect();
    (0..5)
        .filter_map(|r| {
            let (a, b) = (length * r as f64 / 5.0, length * (r + 1) as f64 / 5.0);
            let here = all.iter().filter(|n| n.0 >= a && n.0 < b && n.2 > 0);
            here.reduce(|x, y| if y.2 > x.2 { y } else { x }).map(|n| (n.0, n.1.clone()))
        })
        .collect()
}

/// Which picture: road, reverse, for the time of loading, and its size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Want {
    pub course: Course,
    pub reverse: bool,
    pub waiting: bool,
    pub w: u32,
    pub h: u32,
}
impl Want {
    pub fn make(&self) -> Picture {
        let u = f64::min(self.w as f64 / 1920.0, self.h as f64 / 1080.0);
        let page = [self.w as f64 / u, self.h as f64 / u];
        let m = map(self.course, self.reverse);
        if self.waiting { m.waiting(page, self.w, self.h) } else { m.sheet(page, self.w, self.h) }
    }
}
/// Pictures made or being made in the background.
#[derive(Clone, Default)]
pub struct Atlas(Arc<Mutex<HashMap<Want, Option<Arc<Picture>>>>>);
impl Atlas {
    /// Makes a picture at once.
    pub fn wait(&self, want: Want) {
        let p = Arc::new(want.make());
        self.0.lock().unwrap().insert(want, Some(p));
    }
    /// The picture, or None while it is being made.
    pub fn get(&self, want: Want) -> Option<Arc<Picture>> {
        let mut m = self.0.lock().unwrap();
        // Pictures of another size of the window are of no use any more.
        m.retain(|k, v| v.is_none() || (k.w, k.h) == (want.w, want.h));
        if let Some(p) = m.get(&want) {
            return p.clone();
        }
        m.insert(want, None);
        let all = self.0.clone();
        std::thread::spawn(move || {
            let p = Arc::new(want.make());
            all.lock().unwrap().insert(want, Some(p));
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps() {
        // The original says: 9.94 km, 278 m up, 273 m down, from -9 to 17 m.
        let m = map(Course::of("forest"), false);
        assert_eq!((m.length / 10.0).round(), 994.0);
        assert_eq!((m.up, m.down, m.lo.round(), m.hi.round(), m.turn), (278.0, 273.0, -9.0, 17.0, false));
        assert_eq!(m.scale([1920.0, 1080.0]).0, 1000.0);
        let p = Want { course: Course::of("forest"), reverse: false, waiting: false, w: 480, h: 270 }.make();
        assert_eq!(p.px.len(), 480 * 270 * 4);
        assert!(p.px.chunks(4).any(|c| c[0] > 180 && c[1] < 60 && c[2] < 70), "a red road");
    }
    #[test]
    fn ring() {
        let mut h = [0f32; 25];
        h[12] = 1.0;
        let c = contours(&h, 5, 5, 0.5);
        assert_eq!((c.len(), c[0].len(), c[0][0]), (1, 5, c[0][4]));
    }
}
