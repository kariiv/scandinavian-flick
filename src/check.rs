//! Looks over a finished stage as a driver would: whether things stand on the ground, whether they are inside
//! each other, and whether the ground has holes or steps. It uses the shapes that are drawn.
//!
//!     cargo run --release --example check -- [ROAD...]
use crate::data::{Foot, PROPS, ROCKS};
use crate::render::glb::Model;
use crate::render::land;
use crate::stage::{homes, rest, Stage};
use glam::{Mat4, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A part that should stand on the ground hangs in the air.
    Floats,
    /// Most of it is under the ground.
    Buried,
    /// Two things are in the same place.
    Inside,
    /// What is seen is not where the wheels are.
    Sheet,
    /// The ground that is seen ends in a step.
    Step,
    /// The ground under the wheels jumps.
    Jump,
}
#[derive(Clone, Debug)]
pub struct Fault {
    pub kind: Kind,
    /// Metre of the stage, and to the right of its middle.
    pub s: f64,
    pub d: f64,
    pub what: String,
    /// Metres; for things inside each other, litres.
    pub size: f64,
}

/// Metres a cell of a shape is wide.
const CELL: f32 = 0.08;
/// A model as its triangles, its feet and the room it takes.
struct Shape {
    feet: Vec<Vec3>,
    /// Points all over it.
    skin: Vec<Vec3>,
    lo: Vec3,
    hi: Vec3,
    cell: f32,
    n: [usize; 3],
    full: Vec<bool>,
}
impl Shape {
    fn new(m: &Model, name: &str) -> Option<Shape> {
        let mut tris = vec![];
        let n = &m.nodes[m.find(&format!("{name}_LOD0"))?];
        for p in &m.meshes[n.mesh?] {
            let at = |i: u32| n.world.transform_point3(p.verts[i as usize].pos.into());
            tris.extend(p.idx.chunks_exact(3).map(|t| [at(t[0]), at(t[1]), at(t[2])]));
        }
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for p in tris.iter().flatten() {
            (lo, hi) = (lo.min(*p), hi.max(*p));
        }
        // What is lowest in each part of its plan, if that is near the bottom of it all.
        let mut under: BTreeMap<(i32, i32), Vec3> = BTreeMap::new();
        for p in tris.iter().flatten().filter(|p| p.y < lo.y + 0.12) {
            let q = under.entry(((p.x / 0.4).round() as i32, (p.z / 0.4).round() as i32)).or_insert(*p);
            if p.y < q.y {
                *q = *p;
            }
        }
        let size = hi - lo;
        // Points all over it, on every side: on a steep bank the front may be out and the top not.
        let part = size.max_element() / 14.0;
        let mut over: BTreeMap<[i32; 3], Vec3> = BTreeMap::new();
        for p in tris.iter().flat_map(|t| dots(t, part * 0.5)) {
            let q = over.entry((p / part).round().as_ivec3().to_array()).or_insert(p);
            if p.y > q.y {
                *q = p;
            }
        }
        let cell = CELL.max(size.max_element() / 110.0);
        let n = (size / cell).to_array().map(|v| v as usize + 1);
        let mut shell = vec![false; n[0] * n[1] * n[2]];
        for t in &tris {
            for p in dots(t, cell * 0.7) {
                let c = ((p - lo) / cell).to_array();
                let c: [usize; 3] = std::array::from_fn(|i| (c[i] as usize).min(n[i] - 1));
                shell[(c[1] * n[2] + c[2]) * n[0] + c[0]] = true;
            }
        }
        // Inside is what has the skin on both sides, whichever way one looks.
        let step = [1, n[0] * n[2], n[0]];
        let mut full = vec![true; shell.len()];
        for a in 0..3 {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            for i in 0..n[b] {
                for j in 0..n[c] {
                    let at = |k: usize| i * step[b] + j * step[c] + k * step[a];
                    let first = (0..n[a]).find(|k| shell[at(*k)]).unwrap_or(n[a]);
                    let last = (0..n[a]).rev().find(|k| shell[at(*k)]).unwrap_or(0);
                    (0..n[a]).filter(|k| *k < first || *k > last).for_each(|k| full[at(k)] = false);
                }
            }
        }
        Some(Shape { feet: under.into_values().collect(), skin: over.into_values().collect(), lo, hi, cell, n, full })
    }
    fn has(&self, p: Vec3) -> bool {
        let c = (p - self.lo) / self.cell;
        if c.min_element() < 0.0 {
            return false;
        }
        let c = c.to_array().map(|v| v as usize);
        (0..3).all(|i| c[i] < self.n[i]) && self.full[(c[1] * self.n[2] + c[2]) * self.n[0] + c[0]]
    }
    /// The middles of the cells it fills.
    fn cells(&self) -> impl Iterator<Item = Vec3> + '_ {
        let [a, _, c] = self.n;
        let at = move |i: usize| Vec3::new((i % a) as f32 + 0.5, (i / (a * c)) as f32 + 0.5, (i / a % c) as f32 + 0.5);
        self.full.iter().enumerate().filter(|f| *f.1).map(move |(i, _)| self.lo + at(i) * self.cell)
    }
}
/// Points all over a triangle.
fn dots(t: &[Vec3; 3], gap: f32) -> impl Iterator<Item = Vec3> {
    let [a, b, c] = *t;
    let n = ((b - a).length().max((c - a).length()).max((c - b).length()) / gap).ceil().clamp(1.0, 400.0) as usize;
    (0..=n).flat_map(move |i| (0..=n - i).map(move |j| a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32)))
}

/// The feet of all props and rocks, from their models; `data/feet.json` holds them.
pub fn feet() -> BTreeMap<String, Foot> {
    let mut out = BTreeMap::new();
    let cm = |v: Vec3| v.to_array().map(|v| (v as f64 * 100.0).round() / 100.0);
    let mut add = |n: String, q: Shape| {
        let legs = ["arch_", "gantry", "gazebo"].iter().any(|p| n.starts_with(p));
        // The outermost ones, or all of them.
        let mut some: Vec<[f64; 3]> = if legs { q.feet.iter().map(|f| cm(*f)).collect() } else { vec![] };
        for k in 0..8 {
            let d = glam::Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4 + 0.1);
            let far = q.feet.iter().max_by(|a, b| (a.x * d.x + a.z * d.y).total_cmp(&(b.x * d.x + b.z * d.y))).unwrap();
            if !some.contains(&cm(*far)) {
                some.push(cm(*far));
            }
        }
        let skin = if ROCKS.contains_key(&n) { q.skin.iter().map(|p| cm(*p)).collect() } else { vec![] };
        out.insert(n, Foot { feet: some, lo: cm(q.lo), hi: cm(q.hi), skin });
    };
    for (n, h) in homes::HOMES.iter() {
        add(n.to_string(), Shape::new(&crate::render::homes::model(&[h]), h.name).unwrap());
    }
    for (file, names) in [
        ("assets/props/props.model", PROPS.keys().cloned().collect::<Vec<_>>()),
        ("assets/veg/rocks.model", ROCKS.keys().cloned().collect()),
    ] {
        let m = Model::load(file);
        for n in names {
            if let Some(q) = Shape::new(&m, &n) {
                add(n, q);
            }
        }
    }
    out
}

/// Something that stands at the stage.
struct Thing {
    name: &'static str,
    at: Mat4,
    back: Mat4,
    lo: Vec3,
    hi: Vec3,
}

/// What hangs or lies on something else.
fn hangs(n: &str) -> bool {
    ["wire", "tape", "bridge_"].iter().any(|p| n.starts_with(p)) || n.ends_with("_snow")
}

/// The ground as it is drawn next to the car.
pub struct Seen<'a> {
    s: &'a Stage,
    tris: Vec<[Vec3; 3]>,
    by: HashMap<(i32, i32), Vec<u32>>,
    hr: Vec<f32>,
}
impl<'a> Seen<'a> {
    pub fn new(s: &'a Stage) -> Seen<'a> {
        let mut tris = vec![];
        for y in (0..s.n - 1).step_by(96) {
            let (v, i) = land::road(s, y, (s.n - 1).min(y + 96), 1, land::NEAR);
            tris.extend(i.chunks_exact(3).map(|t| [0, 1, 2].map(|k| Vec3::from(v[t[k] as usize].p))));
        }
        let mut by: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            for a in lo.x.floor() as i32..=hi.x.floor() as i32 {
                for b in lo.z.floor() as i32..=hi.z.floor() as i32 {
                    by.entry((a, b)).or_default().push(i as u32);
                }
            }
        }
        Seen { s, tris, by, hr: land::heights(s, 1) }
    }
    /// Height of the land without the road, as its triangles lie.
    fn land(&self, x: f32, z: f32) -> f32 {
        let t = &self.s.terrain;
        let (f, g) = ((x as f64 - t.x0) / t.gs, (z as f64 - t.z0) / t.gs);
        let (i, j) = ((f.max(0.0) as usize).min(t.n - 2), (g.max(0.0) as usize).min(t.nz - 2));
        let (u, v) = ((f - i as f64) as f32, (g - j as f64) as f32);
        let h = |a: usize, b: usize| self.hr[(j + b) * t.n + i + a];
        // The same halves of each square as `land::tile` makes: l and a there are one more than the cell's far corner.
        if (i % land::TILE + j % land::TILE + 4) & 1 == 1 {
            // From the near right to the far left corner.
            if u + v < 1.0 { h(0, 0) + (h(1, 0) - h(0, 0)) * u + (h(0, 1) - h(0, 0)) * v } else { h(1, 1) + (h(0, 1) - h(1, 1)) * (1.0 - u) + (h(1, 0) - h(1, 1)) * (1.0 - v) }
        } else if u > v {
            h(0, 0) + (h(1, 0) - h(0, 0)) * u + (h(1, 1) - h(1, 0)) * v
        } else {
            h(0, 0) + (h(1, 1) - h(0, 1)) * u + (h(0, 1) - h(0, 0)) * v
        }
    }
    /// The highest ground at a place.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let mut top = self.land(x, z);
        for i in self.by.get(&(x.floor() as i32, z.floor() as i32)).into_iter().flatten() {
            let [a, b, c] = self.tris[*i as usize];
            let k = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
            if k.abs() < 1e-7 {
                continue;
            }
            let u = ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / k;
            let v = ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / k;
            if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001 {
                top = top.max(a.y * u + b.y * v + c.y * (1.0 - u - v));
            }
        }
        top
    }
}

/// Holes and steps in the ground on both sides of the road.
pub fn ground(s: &Stage, seen: &Seen) -> Vec<Fault> {
    let mut out = vec![];
    let side = |x: f64, z: f64| s.ground(x, z);
    for i in (4..s.n - 4).step_by(2) {
        let (x0, z0, tx, tz) = (s.x[i] as f64, s.z[i] as f64, s.tx[i] as f64, s.tz[i] as f64);
        if s.on_bridge(i as f64) {
            continue;
        }
        let wide = s.hw[i] as f64 + 9.0;
        let mut last: Option<(f64, f64)> = None;
        let mut d = -wide;
        let mut worst: BTreeMap<Kind, (f64, f64)> = BTreeMap::new();
        let mut note = |k: Kind, d: f64, v: f64| {
            let w = worst.entry(k).or_insert((d, v));
            if v > w.1 {
                *w = (d, v);
            }
        };
        while d <= wide {
            let (x, z) = (x0 - tz * d, z0 + tx * d);
            let (h, v) = (side(x, z).h, seen.at(x as f32, z as f32) as f64);
            // On a steep bank a little to the side is a lot of height.
            let slope = ((side(x - tz * 0.3, z + tx * 0.3).h - side(x + tz * 0.3, z - tx * 0.3).h) / 0.6).abs();
            note(Kind::Sheet, d, (h - v).abs() / f64::hypot(1.0, slope));
            if let Some((a, b)) = last {
                // Steep, or a jump: that is as high however close one looks.
                if (h - a).abs() > 0.12 {
                    let at = |d: f64| side(x0 - tz * d, z0 + tx * d).h;
                    let (mut p, mut q, mut hp, mut hq) = (d - 0.1, d, a, h);
                    for _ in 0..7 {
                        let m = (p + q) / 2.0;
                        let hm = at(m);
                        if (hm - hp).abs() > (hq - hm).abs() { (q, hq) = (m, hm) } else { (p, hp) = (m, hm) }
                    }
                    note(Kind::Jump, d, (hq - hp).abs());
                }
                // More than what is really there.
                note(Kind::Step, d, ((v - b).abs() - (h - a).abs()) / f64::hypot(1.0, slope));
            }
            last = Some((h, v));
            d += 0.1;
        }
        for (kind, limit) in [(Kind::Sheet, if worst.get(&Kind::Sheet).is_some_and(|w| w.0.abs() > s.hw[i] as f64 + 5.0) { 0.7 } else { 0.35 }), (Kind::Jump, 0.05), (Kind::Step, 0.17)] {
            if let Some((d, v)) = worst.get(&kind).filter(|w| w.1 > limit) {
                out.push(Fault { kind, s: i as f64, d: *d, what: "ground".into(), size: *v });
            }
        }
    }
    out
}

/// Things that hang in the air, are buried or stand in each other.
pub fn things(s: &Stage, seen: &Seen) -> Vec<Fault> {
    let props = Model::load("assets/props/props.model");
    let rocks = Model::load("assets/veg/rocks.model");
    let mut shapes: HashMap<&str, Shape> = HashMap::new();
    for it in &s.items {
        shapes.entry(it.name).or_insert_with(|| {
            let made = homes::find(it.name).map(|h| Shape::new(&crate::render::homes::model(&[h]), h.name));
            made.unwrap_or_else(|| Shape::new(&props, it.name)).unwrap_or_else(|| panic!("no shape for {}", it.name))
        });
    }
    for r in &s.rocks {
        shapes.entry(r.name).or_insert_with(|| Shape::new(&rocks, r.name).expect(r.name));
    }
    let all: Vec<Thing> = s
        .items
        .iter()
        .map(|i| (i.name, i.pose()))
        .chain(s.rocks.iter().map(|r| (r.name, r.pose())))
        .map(|(name, at)| {
            let q = &shapes[name];
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for c in 0..8 {
                let p = at.transform_point3(Vec3::select(glam::BVec3::new(c & 1 > 0, c & 2 > 0, c & 4 > 0), q.hi, q.lo));
                (lo, hi) = (lo.min(p), hi.max(p));
            }
            Thing { name, at, back: at.inverse(), lo, hi }
        })
        .collect();
    let mut out = vec![];
    let mut add = |kind, p: Vec3, what: String, size: f64| {
        let (a, d) = s.project(p.x as f64, p.z as f64, None);
        out.push(Fault { kind, s: a, d, what, size });
    };
    for t in &all {
        if hangs(t.name) {
            continue;
        }
        let mut gap = (f32::MIN, Vec3::ZERO);
        let mut least = f32::MAX;
        for f in &shapes[t.name].feet {
            let p = t.at.transform_point3(*f);
            let g = p.y - seen.at(p.x, p.z);
            least = least.min(g);
            if g > gap.0 {
                gap = (g, p);
            }
        }
        if gap.0 > if t.name == "guardrail" { 0.25 } else { 0.15 } {
            add(Kind::Floats, gap.1, t.name.into(), gap.0 as f64);
        }
        let high = t.hi.y - t.lo.y;
        // The end of a rail is buried on purpose. Of a rock some part must be seen.
        let buried = if ROCKS.contains_key(t.name) {
            shapes[t.name].skin.iter().map(|p| t.at.transform_point3(*p)).all(|p| p.y < seen.at(p.x, p.z) - 0.05)
        } else {
            -gap.0 > high * 0.6 && t.name != "guardrail"
        };
        if buried {
            add(Kind::Buried, t.at.w_axis.truncate(), t.name.into(), -gap.0 as f64);
        }
    }
    // Pairs, by squares of 8 m.
    let mut by: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, t) in all.iter().enumerate() {
        for a in (t.lo.x / 8.0).floor() as i32..=(t.hi.x / 8.0).floor() as i32 {
            for b in (t.lo.z / 8.0).floor() as i32..=(t.hi.z / 8.0).floor() as i32 {
                by.entry((a, b)).or_default().push(i);
            }
        }
    }
    let mut done = HashSet::new();
    for l in by.values() {
        for (k, i) in l.iter().enumerate() {
            for j in &l[k + 1..] {
                let (a, b) = (&all[*i], &all[*j]);
                let rock = |i: usize| i >= s.items.len();
                let meet = rest::row(a.name) > 0 && rest::row(a.name) == rest::row(b.name);
                if meet || a.name.ends_with("_snow") || b.name.ends_with("_snow") || (rock(*i) && rock(*j)) || a.lo.cmpgt(b.hi).any() || b.lo.cmpgt(a.hi).any() || !done.insert((*i, *j)) {
                    continue;
                }
                // The finer of the two is laid into the other.
                let (p, q) = if shapes[a.name].cell <= shapes[b.name].cell { (a, b) } else { (b, a) };
                let (sp, sq) = (&shapes[p.name], &shapes[q.name]);
                let to = q.back * p.at;
                let hits: Vec<Vec3> = sp.cells().filter(|c| sq.has(to.transform_point3(*c))).collect();
                let litres = hits.len() as f32 * sp.cell.powi(3) * p.at.determinant().abs() * 1000.0;
                if litres > 10.0 {
                    let mid = p.at.transform_point3(hits.iter().sum::<Vec3>() / hits.len() as f32);
                    // Under the ground nobody sees it.
                    if hits.iter().any(|h| { let w = p.at.transform_point3(*h); w.y > seen.at(w.x, w.z) }) {
                        let mut n = [a.name, b.name];
                        n.sort();
                        add(Kind::Inside, mid, format!("{} in {}", n[0], n[1]), litres as f64);
                    }
                }
            }
        }
    }
    // People and trees.
    let near = |x: f32, z: f32, r: f32, lo: f32, hi: f32| {
        by.get(&((x / 8.0).floor() as i32, (z / 8.0).floor() as i32)).into_iter().flatten().find(|i| {
            let t = &all[**i];
            !hangs(t.name) && x + r > t.lo.x && x - r < t.hi.x && z + r > t.lo.z && z - r < t.hi.z && hi > t.lo.y && lo < t.hi.y && {
                let q = &shapes[t.name];
                (0..12).any(|k| (0..8).any(|a| {
                    let d = glam::Vec2::from_angle(a as f32 * 0.785) * r;
                    q.has(t.back.transform_point3(Vec3::new(x + d.x, lo + (hi - lo) * k as f32 / 11.0, z + d.y)))
                }))
            }
        }).map(|i| all[*i].name)
    };
    for p in &s.people {
        let (x, y, z) = (p.x as f32, p.y as f32, p.z as f32);
        let g = y - seen.at(x, z);
        if g.abs() > 0.35 {
            add(if g > 0.0 { Kind::Floats } else { Kind::Buried }, Vec3::new(x, y, z), "person".into(), g.abs() as f64);
        }
        if let Some(n) = near(x, z, 0.16, y + 0.2, y + 1.6) {
            add(Kind::Inside, Vec3::new(x, y, z), format!("person in {n}"), 1.0);
        }
    }
    for (t, k) in s.trees.data.iter().zip(&s.trees.kind) {
        if s.project_near(t[0] as f64, t[2] as f64).is_none_or(|d| d > 40.0) {
            continue;
        }
        let def = &crate::data::TREES[s.trees.names[*k as usize]];
        let g = t[1] - seen.at(t[0], t[2]);
        if g > 0.15 {
            add(Kind::Floats, Vec3::new(t[0], t[1], t[2]), "tree".into(), g as f64);
        } else if g < -1.2 {
            add(Kind::Buried, Vec3::new(t[0], t[1], t[2]), "tree".into(), -g as f64);
        }
        if let Some(n) = near(t[0], t[2], def.r as f32 * t[3], t[1] + 0.1, t[1] + 2.5) {
            add(Kind::Inside, Vec3::new(t[0], t[1], t[2]), format!("tree in {n}"), 1.0);
        }
    }
    out
}

pub fn all(s: &Stage) -> Vec<Fault> {
    let seen = Seen::new(s);
    let mut out = ground(s, &seen);
    out.extend(things(s, &seen));
    out.sort_by(|a, b| (a.kind, &a.what).cmp(&(b.kind, &b.what)).then(b.size.total_cmp(&a.size)));
    out
}
