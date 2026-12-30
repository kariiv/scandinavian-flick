//! How things rest on the ground: they lean with it and sink until no foot is in the air. What a car can hit
//! stays where it is; this is only a matter of centimetres.
use super::{homes, Item, Rock, Stage};
use crate::data::{Foot, FEET};
use crate::jsmath::*;
use glam::{DMat4, DQuat, DVec3, EulerRot, Mat4};

/// What is added to the pose of a thing.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub down: f64,
    /// Along its length, as `Item::tilt`, and to the side.
    pub tilt: f64,
    pub lean: f64,
    /// Legs that reach down to lower ground.
    pub tall: f64,
}
impl Default for Rest {
    fn default() -> Rest {
        Rest { down: 0.0, tilt: 0.0, lean: 0.0, tall: 1.0 }
    }
}

fn pose(p: [f64; 3], yaw: f64, tilt: f64, sc: f64, st: f64, r: &Rest) -> DMat4 {
    DMat4::from_scale_rotation_translation(
        DVec3::new(sc, sc * r.tall, sc * st),
        DQuat::from_euler(EulerRot::YXZ, yaw, -(tilt + r.tilt), r.lean),
        DVec3::new(p[0], p[1] - r.down, p[2]),
    )
}
impl Item {
    fn at(&self, r: &Rest) -> DMat4 {
        pose([self.x, self.y, self.z], self.yaw, self.tilt, self.scale, self.stretch.unwrap_or(1.0), r)
    }
    /// Where its model stands.
    pub fn pose(&self) -> Mat4 {
        self.at(&self.rest).as_mat4()
    }
}
impl Rock {
    fn at(&self, r: &Rest) -> DMat4 {
        pose([self.x, self.y, self.z], self.yaw, 0.0, self.scale, 1.0, r)
    }
    pub fn pose(&self) -> Mat4 {
        self.at(&self.rest).as_mat4()
    }
}

/// The foot of a thing and the room it takes.
pub fn foot(name: &str) -> Foot {
    // Another player's copy of a building stands as ours does.
    FEET.get(crate::asset::source(name)).cloned().unwrap_or_else(|| {
        let h = homes::find(name).unwrap_or_else(|| panic!("no foot for {name}"));
        let [a, b] = h.half;
        let feet = [-1.0, 0.0, 1.0].into_iter().flat_map(|u| [-1.0, 1.0].map(|v| [u * a * 0.98, 0.0, v * b * 0.98])).collect();
        // Stones and boards stand out a little.
        let (a, b) = (a + 0.05, b + 0.05);
        Foot { feet, lo: [-a, 0.0, -b], hi: [a, h.high, b], skin: vec![] }
    })
}

#[derive(PartialEq)]
enum Way {
    /// Hangs on something, or has a height of its own.
    Never,
    /// Stays upright.
    Up,
    /// Upright, on legs that can be longer.
    Legs,
    /// Follows the ground along its length only: along z, or along x.
    Long(usize),
    /// Lies flat on whatever is there.
    Flat,
}
fn way(name: &str) -> Way {
    let is = |l: &[&str]| l.iter().any(|p| name.starts_with(p));
    if is(&["wire", "tape", "bridge_", "jetty"]) || name.ends_with("_snow") {
        Way::Never
    } else if is(&["arch_", "gantry", "gazebo"]) {
        Way::Legs
    } else if is(&["guardrail", "parapet", "fence", "barrier", "wall_dry"]) {
        Way::Long(2)
    } else if is(&["wall_"]) {
        Way::Long(0)
    } else if is(&["van_", "pickup", "tractor", "bale", "log_pile", "trunk", "boat", "wood_pile", "boulder", "snow_pile", "ark_"]) {
        Way::Flat
    } else {
        Way::Up
    }
}

/// Finds how something rests that stands at `at` when nothing is done.
fn settle(s: &Stage, f: &Foot, way: Way, at: impl Fn(&Rest) -> DMat4) -> Rest {
    let mut r = Rest::default();
    if way == Way::Never {
        return r;
    }
    let ground = |p: DVec3| s.ground(p.x, p.z).h;
    let gap = |r: &Rest| {
        let m = at(r);
        f.feet.iter().map(|q| m.transform_point3(DVec3::from(*q))).map(|p| p.y - ground(p)).fold(f64::MIN, f64::max)
    };
    if gap(&r) < 0.03 {
        return r;
    }
    let high = f.hi[1] - f.lo[1].min(0.0);
    match way {
        // Neighbours in a row meet: each end depends only on where it is.
        Way::Long(axis) => {
            let size = at(&r).transform_vector3(if axis == 0 { DVec3::X } else { DVec3::Z }).length();
            let low = f.feet.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
            let side = 2 - axis;
            let end = |to: f64| {
                let gap = [0.0, 0.8].map(|k| {
                    let mut q = [0.0, low, 0.0];
                    (q[axis], q[side]) = (to, lerp(f.lo[side], f.hi[side], 0.1 + k));
                    let p = at(&r).transform_point3(DVec3::from(q));
                    ground(p) - p.y
                });
                gap[0].min(gap[1]).clamp(-0.6 * high, 0.0)
            };
            let (a, b) = (f.lo[axis], f.hi[axis]);
            let (p, q) = (end(a), end(b));
            let turn = (q - p) / ((b - a).max(0.1) * size);
            if axis == 0 { r.lean = turn.atan() } else { r.tilt = turn.atan() }
            r.down = -(p - turn * a * size);
        }
        Way::Flat => {
            // The plane through the ground under its feet.
            for _ in 0..2 {
                let m = at(&r);
                let (x, z) = (m.transform_vector3(DVec3::X), m.transform_vector3(DVec3::Z));
                let c = m.w_axis.truncate();
                let half = |i: usize| (f.hi[i] - f.lo[i]).max(0.2) * 0.42;
                let slope = |v: DVec3, h: f64| {
                    let (a, b) = (c + v * h, c - v * h);
                    ((ground(a) - ground(b)) / (2.0 * h * v.length())).clamp(-0.6, 0.6).atan()
                };
                let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
                r.lean = slope(flat(x), half(0));
                r.tilt = slope(flat(z), half(2));
            }
            r.down = 0.0;
            r.down = (gap(&r) - 0.02).clamp(-0.3, 0.45 * high);
        }
        Way::Legs => {
            r.down = gap(&r).min(0.12);
            let left = gap(&r);
            if left > 0.02 {
                // The top stays where it is.
                r.tall = (high + left.min(high * 0.7)) / high;
                r.down += high * (r.tall - 1.0);
            }
        }
        _ => r.down = gap(&r).min(0.45 * high),
    }
    r
}

/// Whether a thing would hang over an edge, however it leans.
pub fn hangs(s: &Stage, i: &Item) -> bool {
    let (f, w) = (foot(i.name), way(i.name));
    // A house has its ground floor to stand on.
    if w == Way::Never || f.hi[0].max(f.hi[2]) > 2.3 && homes::find(i.name).is_some() {
        return false;
    }
    let m = i.at(&settle(s, &f, w, |r| i.at(r)));
    f.feet.iter().map(|q| m.transform_point3(DVec3::from(*q))).any(|p| p.y - s.ground(p.x, p.z).h > 0.35)
}

/// The same for a rock.
pub fn juts(s: &Stage, r: &Rock) -> bool {
    let f = foot(r.name);
    let m = r.at(&settle(s, &f, Way::Up, |q| r.at(q)));
    f.feet.iter().map(|q| m.transform_point3(DVec3::from(*q))).any(|p| p.y - s.ground(p.x, p.z).h > 0.35)
}

/// Whether nothing of a rock comes out of the ground.
pub fn hidden(s: &Stage, r: &Rock) -> bool {
    let f = foot(r.name);
    let m = r.at(&settle(s, &f, Way::Up, |q| r.at(q)));
    f.skin.iter().map(|q| m.transform_point3(DVec3::from(*q))).all(|p| p.y < s.ground(p.x, p.z).h + 0.05)
}

pub fn all(s: &mut Stage) {
    let mut items: Vec<Rest> = s.items.iter().map(|i| settle(s, &foot(i.name), way(i.name), |r| i.at(r))).collect();
    // Snow on a roof goes with its house.
    for (k, i) in s.items.iter().enumerate().filter(|i| i.1.name.ends_with("_snow")) {
        let base = i.name.trim_end_matches("_snow");
        if let Some(b) = s.items.iter().position(|b| b.name == base && b.x == i.x && b.z == i.z) {
            items[k] = items[b];
        }
    }
    let rocks: Vec<Rest> = s.rocks.iter().map(|i| settle(s, &foot(i.name), Way::Up, |r| i.at(r))).collect();
    s.items.iter_mut().zip(items).for_each(|(i, r)| i.rest = r);
    s.rocks.iter_mut().zip(rocks).for_each(|(i, r)| i.rest = r);
}

/// What takes up room at a stage: nothing may be put into anything else.
#[derive(Default)]
pub struct Taken {
    list: Vec<Block>,
    by: std::collections::HashMap<(i32, i32), Vec<u32>>,
}
/// A box on the ground: its middle, the direction of its z, half its width and length, its bottom and top.
#[derive(Clone, Copy)]
pub struct Block {
    pub name: &'static str,
    x: f64,
    z: f64,
    dir: [f64; 2],
    half: [f64; 2],
    y: [f64; 2],
}
impl Block {
    pub fn new(name: &'static str, p: [f64; 3], yaw: f64, scale: f64, stretch: f64) -> Block {
        let f = foot(name);
        let (c, n) = (cos(yaw), sin(yaw));
        // Some air around a board at a corner.
        let air = if name.starts_with("chevron") || name.starts_with("arrow") { 0.06 } else { 0.0 };
        let (a, b) = ((f.lo[0] + f.hi[0]) / 2.0 * scale, (f.lo[2] + f.hi[2]) / 2.0 * scale * stretch);
        Block {
            name,
            x: p[0] + a * c + b * n,
            z: p[2] - a * n + b * c,
            dir: [n, c],
            half: [(f.hi[0] - f.lo[0]) / 2.0 * scale, (f.hi[2] - f.lo[2]) / 2.0 * scale * stretch + air],
            // A wall goes up and down with the ground along it.
            y: if row(name) == 1 { [p[1] - 1.5, p[1] + f.hi[1] + 1.0] } else { [p[1] + f.lo[1] * scale, p[1] + f.hi[1] * scale] },
        }
    }
    pub fn round(x: f64, z: f64, r: f64, y: [f64; 2]) -> Block {
        Block { name: "", x, z, dir: [0.0, 1.0], half: [r, r], y }
    }
    /// How deep two of them are in each other; less than 0 if they are apart.
    pub fn depth(&self, o: &Block) -> f64 {
        let mut least = (self.y[1].min(o.y[1]) - self.y[0].max(o.y[0])).min(9.0);
        let (dx, dz) = (o.x - self.x, o.z - self.z);
        for d in [self.dir, [self.dir[1], -self.dir[0]], o.dir, [o.dir[1], -o.dir[0]]] {
            let reach = |b: &Block| (b.dir[0] * d[0] + b.dir[1] * d[1]).abs() * b.half[1] + (b.dir[1] * d[0] - b.dir[0] * d[1]).abs() * b.half[0];
            least = least.min(reach(self) + reach(o) - (dx * d[0] + dz * d[1]).abs());
        }
        least
    }
}
/// Parts of rows, which meet, and what goes with them.
pub fn row(n: &str) -> u8 {
    let is = |l: &[&str]| l.iter().any(|p| n.starts_with(p));
    if is(&["guardrail", "parapet", "bridge_", "wall_"]) {
        1
    } else if is(&["tape", "stake"]) {
        2
    } else if is(&["fence"]) {
        3
    } else if is(&["barrier"]) {
        4
    } else if is(&["wire", "pole_wood"]) {
        5
    } else {
        0
    }
}
/// What one goes under or stands in.
pub fn open(n: &str) -> bool {
    ["arch_", "gantry", "wire", "bridge_"].iter().any(|p| n.starts_with(p)) || n.ends_with("_snow")
}
impl Taken {
    pub fn add(&mut self, b: Block) {
        if open(b.name) {
            return;
        }
        let r = hypot2(b.half[0], b.half[1]);
        let c = |v: f64| (v / 8.0).floor() as i32;
        for i in c(b.x - r)..=c(b.x + r) {
            for j in c(b.z - r)..=c(b.z + r) {
                self.by.entry((i, j)).or_default().push(self.list.len() as u32);
            }
        }
        self.list.push(b);
    }
    /// What stands in the way of something, if anything does.
    pub fn hit(&self, b: &Block) -> Option<&'static str> {
        if open(b.name) {
            return None;
        }
        let r = hypot2(b.half[0], b.half[1]);
        let c = |v: f64| (v / 8.0).floor() as i32;
        for i in c(b.x - r)..=c(b.x + r) {
            for j in c(b.z - r)..=c(b.z + r) {
                for k in self.by.get(&(i, j)).into_iter().flatten() {
                    let o = &self.list[*k as usize];
                    let same = row(b.name) > 0 && row(b.name) == row(o.name);
                    if !same && b.depth(o) > 0.03 {
                        return Some(o.name);
                    }
                }
            }
        }
        None
    }
    /// The same for a tree or a person.
    pub fn at(&self, x: f64, z: f64, r: f64, y: [f64; 2]) -> bool {
        self.hit(&Block::round(x, z, r, y)).is_some()
    }
}
