//! Places props, spectators, rocks and trees along a stage.
//!
//! The order of random draws defines the layout, so it must not change.
use super::noise::*;
use super::*;
use crate::data::{PEOPLE, PROPS, ROCKS, TREES};
use std::f64::consts::PI;

const BOULDERS: [&str; 13] = [
    "rock_a", "rock_b", "rock_c", "rock_d", "rock_e", "rock_f", "rock_g", "rock_h", "rock_i", "rock_j", "rock_k", "rock_l", "rock_m",
];

const SNOW_TREES: [&str; 11] = [
    "spruce_snow_a", "spruce_snow_b", "spruce_snow_c", "pine_snow_a", "pine_snow_b", "pine_snow_c",
    "spruce_snow_sap_a", "spruce_snow_sap_b", "spruce_snow_sap_c", "pine_snow_sap_b", "pine_snow_sap_c",
];
const FOREST_TREES: [&str; 17] = [
    "spruce_a", "spruce_b", "spruce_c", "pine_a", "pine_b", "pine_c", "birch_a", "birch_b", "birch_c",
    "spruce_sap_a", "spruce_sap_b", "spruce_sap_c", "pine_sap_b", "pine_sap_c", "birch_sap_a",
    "birch_sap_b", "birch_sap_c",
];

/// Options for a prop that is not simply standing on the ground.
#[derive(Default, Clone, Copy)]
struct Opt {
    y: Option<f64>,
    stretch: Option<f64>,
    tilt: f64,
    ghost: bool,
    /// Its place is kept for it.
    kept: bool,
}
/// A length of rail or parapet.
struct Rail {
    /// Metre of the road, and side.
    i: usize,
    q: usize,
    rail: bool,
    p: (f64, f64),
    yaw: f64,
    o: Opt,
}

struct Crowd {
    tape: bool,
    rows: f64,
    e0: f64,
}
const CROWD: Crowd = Crowd { tape: true, rows: 3.0, e0: 5.2 };

/// Public for the tool that chooses the buildings (`examples/homes`).
pub struct Placer<'a> {
    pub s: &'a mut Stage,
    rng: Rng,
    /// Circles kept free of trees: x, z, radius.
    pub clear: Vec<[f64; 3]>,
    crowd: Vec<usize>,
    marshals: Vec<usize>,
    /// Buildings: middle, direction, half their size.
    pub built: Vec<([f64; 3], [f64; 2])>,
    /// Side roads are closed off: nothing else may stand on them.
    closed: bool,
    taken: rest::Taken,
    /// Rocks may lie against each other, but nothing else in them.
    stones: Vec<rest::Block>,
    rails: Vec<Rail>,
    /// Things of the road's file that have no room.
    left_out: Vec<usize>,
}

pub fn place(s: &mut Stage) {
    let mut p = Placer::begin(s);
    p.homes();
    p.clearings();
    p.corners();
    p.roadside();
    p.rocks();
    p.trees();
    rest::all(p.s);
    p.s.clear = std::mem::take(&mut p.clear);
}

impl Rail {
    fn block(&self) -> rest::Block {
        let name = if self.rail { "guardrail" } else { "parapet_stone" };
        rest::Block::new(name, [self.p.0, self.o.y.unwrap(), self.p.1], self.yaw, 1.0, self.o.stretch.unwrap())
    }
}
impl<'a> Placer<'a> {
    /// All that stands before the buildings do.
    pub fn begin(s: &'a mut Stage) -> Placer<'a> {
        let season = if s.is_snow() { "winter" } else { "summer" };
        let of = |se: &str| (0..PEOPLE.len()).filter(|i| PEOPLE[*i].se == se).collect();
        let mut p = Placer {
            rng: Rng::new(s.course.0.seed),
            clear: vec![],
            crowd: of(season),
            marshals: of("marshal"),
            built: vec![],
            closed: false,
            taken: Default::default(),
            stones: vec![],
            rails: vec![],
            left_out: vec![],
            s,
        };
        // Nobody stands where a building will be.
        p.built = p.s.data().things.iter().filter_map(plot).collect();
        p.crossings();
        p.keep();
        p.start_and_finish();
        for f in p.s.feats.clone() {
            p.feature(f);
        }
        p.bridges();
        p
    }
    fn road(&self) -> &'static roads::Road {
        self.s.course.0
    }
    /// Whether something stands here already, or closer than `gap`.
    pub fn in_building(&self, x: f64, z: f64, gap: f64) -> bool {
        self.built.iter().any(|([a, b, yaw], half)| {
            let (dx, dz, c, n) = (x - a, z - b, cos(*yaw), sin(*yaw));
            (dx * c - dz * n).abs() < half[0] + gap && (dx * n + dz * c).abs() < half[1] + gap
        })
    }
    /// Puts up a thing from the file of the road, and keeps trees out of it.
    pub fn put(&mut self, t: &roads::Thing) {
        let (x, z, yaw) = (t.x, t.z, t.yaw);
        let home = homes::find(&t.what);
        let name = home.map(|h| h.name).or_else(|| PROPS.get_key_value(&t.what).map(|p| p.0.as_str())).expect("known things");
        // A small thing between two parts of the road may have the height of the other one in the file.
        let small = home.is_some_and(|h| h.half[0].max(h.half[1]) < 0.7);
        self.prop(name, x, z, yaw, Opt { y: t.y.filter(|v| !small || (v - self.h((x, z))).abs() < 0.6), kept: true, ..Opt::default() });
        if let Some(r) = t.clear {
            self.clear.push([x, z, r]);
        }
        let Some(home) = home.filter(|h| h.body != homes::Body::Open) else { return };
        let [a, b] = home.half;
        let n = if t.clear.is_some() { 0.0 } else { (a / b).ceil().max(1.0) };
        for i in 0..n as usize {
            let u = ((i as f64 + 0.5) / n * 2.0 - 1.0) * a;
            self.clear.push([x + u * cos(yaw), z - u * sin(yaw), hypot2(a / n, b) + if b < 1.6 { 0.6 } else { 1.6 }]);
        }
    }
    /// Rails along the decks of bridges.
    fn bridges(&mut self) {
        for b in self.s.bridges.clone() {
            let n = b.half.round() as i32 + 1;
            for (i, side) in (0..n).flat_map(|i| [(i, 1.0), (i, -1.0)]) {
                let along = (2 * i - n + 1) as f64;
                let g = self.station(b.at as f64 + along);
                let out = self.hw(g) + 0.52;
                let (x, z) = self.at(g as f64, side * out);
                let name = if along.abs() > b.half - 2.6 { "bridge_end" } else { "bridge_side" };
                let yaw = atan2(-self.s.tz[g] as f64 * side, self.s.tx[g] as f64 * side);
                let y = self.s.y[g] as f64 - self.s.bank[g] as f64 * side * out;
                self.prop(homes::find(name).unwrap().name, x, z, yaw, Opt { y: Some(y), ..Opt::default() });
            }
            self.clear.push([b.x, b.z, b.half + 3.0]);
        }
    }
    pub fn station(&self, g: f64) -> usize {
        clamp(round(g), 0.0, (self.s.n - 1) as f64) as usize
    }
    pub fn hw(&self, i: usize) -> f64 {
        self.s.hw[i] as f64
    }
    pub fn at(&self, g: f64, d: f64) -> (f64, f64) {
        let i = self.station(g);
        let s = &self.s;
        (s.x[i] as f64 - s.tz[i] as f64 * d, s.z[i] as f64 + s.tx[i] as f64 * d)
    }
    fn h(&self, p: (f64, f64)) -> f64 {
        self.s.ground(p.0, p.1).h
    }
    pub fn road_dist(&self, x: f64, z: f64) -> f64 {
        let t = &self.s.terrain;
        let (i, j) = (round((x - t.x0) / t.gs), round((z - t.z0) / t.gs));
        if i < 0.0 || j < 0.0 || i >= t.n as f64 || j >= t.nz as f64 { 99.0 } else { t.dist[j as usize * t.n + i as usize] as f64 }
    }
    /// Heading of the road, or against it.
    pub fn yaw(&self, g: f64, back: bool) -> f64 {
        let i = self.station(g);
        let q = if back { -1.0 } else { 1.0 };
        atan2(q * self.s.tx[i] as f64, q * self.s.tz[i] as f64)
    }
    pub fn towards(&self, i: usize, x: f64, z: f64) -> f64 {
        atan2(self.s.x[i] as f64 - x, self.s.z[i] as f64 - z)
    }

    /// Whether a prop would stand on a side road.
    fn blocked(&self, name: &str, x: f64, z: f64, yaw: f64, o: &Opt) -> bool {
        // Boards at a corner stand in front of the barriers.
        if !self.closed || name.starts_with("chevron") || name.starts_with("arrow") {
            return false;
        }
        let long = ["guardrail", "parapet", "tape", "fence", "barrier"].iter().any(|n| name.starts_with(n));
        let end = if long { 4.0 * o.stretch.unwrap_or(0.75) } else { 0.0 };
        [0.0, 0.5, 1.0].iter().any(|t| self.s.on_side(x + sin(yaw) * end * t, z + cos(yaw) * end * t, 0.5))
    }
    fn prop(&mut self, name: &'static str, x: f64, z: f64, yaw: f64, o: Opt) {
        if self.blocked(name, x, z, yaw, &o) {
            return;
        }
        let y = o.y.unwrap_or_else(|| self.h((x, z)));
        if !o.kept {
            let b = rest::Block::new(name, [x, y, z], yaw, 1.0, o.stretch.unwrap_or(1.0));
            if self.taken.hit(&b).is_some() {
                return;
            }
            self.taken.add(b);
            // Only the legs are in the way.
            if name.starts_with("gantry") || name.starts_with("arch_") {
                let far = rest::foot(name).feet.iter().fold(0.0, |m, f| f64::max(m, f[0])) - 0.65;
                for a in [-far, far] {
                    self.taken.add(rest::Block::round(x + a * cos(yaw), z - a * sin(yaw), 0.7, [y - 1.0, y + 4.0]));
                }
            }
        }
        let mut item = Item {
            name, x, y, z, yaw, scale: 1.0, stretch: o.stretch, tilt: o.tilt, down: Default::default(), solids: vec![], rest: Default::default(),
        };
        if !o.ghost && rest::hangs(self.s, &item) {
            return;
        }
        let id = self.s.items.len();
        let mut solids = vec![];
        if !o.ghost {
            if let Some(def) = PROPS.get(name).or_else(|| homes::find(name)?.solid.as_ref()) {
                let (c, n) = (cos(yaw), sin(yaw));
                // A rail is one beam: nothing gets caught between its posts.
                let beam: Vec<[f64; 3]> = if name == "guardrail" {
                    (0..16).map(|i| [0.0, i as f64 / 4.0 + 0.125, def.s[0][2]]).collect()
                } else {
                    def.s.clone()
                };
                for [a, b, r] in &beam {
                    solids.push(self.s.add_solid(Solid {
                        x: x + a * c + b * n,
                        z: z - a * n + b * c,
                        y: y - 0.1,
                        r: *r,
                        h: f64::max(0.35, def.h),
                        mass: def.m,
                        hold: def.hold * 1000.0,
                        kind: SolidKind::Prop(id),
                        down: Default::default(),
                    }));
                }
            }
        }
        item.solids = solids;
        self.s.items.push(item);
    }
    /// Keeps the places of all that cannot stand anywhere else: what the file of the road says, and rails.
    fn keep(&mut self) {
        for (n, t) in self.s.data().things.iter().enumerate() {
            let name = homes::find(&t.what).map(|h| h.name).unwrap_or_else(|| known(&t.what));
            let y = t.y.unwrap_or_else(|| self.h((t.x, t.z)));
            let b = rest::Block::new(name, [t.x, y, t.z], t.yaw, 1.0, 1.0);
            // Two bales in one place.
            if name.starts_with("bale") && self.taken.hit(&b).is_some() {
                self.left_out.push(n);
                continue;
            }
            self.taken.add(b);
        }
        self.rails = self.plan();
        for r in &self.rails {
            self.taken.add(r.block());
        }
    }
    /// Another place close by for a sign whose own is taken: nearer to the road, behind, before or after.
    fn free(&self, name: &'static str, g: f64, d: f64, yaw: f64) -> Option<(f64, f64, f64)> {
        let (hw, q) = (self.hw(self.station(g)), if d < 0.0 { -1.0 } else { 1.0 });
        // Facing the road, as a board on a wall does.
        let (x, z) = self.at(g, d);
        let across = self.towards(self.station(g), x, z);
        let turn = |k: f64| yaw + sin(across - yaw).atan2(cos(across - yaw)) * k;
        for along in [0.0, 1.5, -1.5, 3.0, -3.0, 5.0, -5.0] {
            for (out, k) in [(0.0, 0.0), (-0.5, 0.0), (-0.75, 0.0), (-0.75, 0.4), (-0.9, 0.6), (-0.9, 0.8), (-1.05, 0.8), (0.7, 0.0), (1.2, 0.0)] {
                let d = d + q * out;
                if d.abs() < hw + 0.7 && out != 0.0 {
                    continue;
                }
                let ((x, z), yaw) = (self.at(g + along, d), turn(k));
                let y = self.h((x, z));
                let level = (y - self.s.y[self.station(g + along)] as f64).abs() < 0.8;
                if (level || out <= 0.0) && self.taken.hit(&rest::Block::new(name, [x, y, z], yaw, 1.0, 1.0)).is_none() {
                    return Some((x, z, yaw));
                }
            }
        }
        None
    }
    /// A prop at road coordinates.
    fn along(&mut self, name: &'static str, g: f64, d: f64, yaw: f64) {
        if ["chevron", "arrow", "dist_", "sign_", "ctrl_"].iter().any(|n| name.starts_with(n)) {
            if let Some((x, z, yaw)) = self.free(name, g, d, yaw) {
                self.prop(name, x, z, yaw, Opt::default());
            }
            return;
        }
        let (x, z) = self.at(g, d);
        self.prop(name, x, z, yaw, Opt::default());
    }
    fn person(&mut self, x: f64, z: f64, yaw: f64, variant: usize) {
        let y = self.h((x, z));
        let phase = self.rng.next() * 6.28;
        let scale = 0.96 + self.rng.next() * 0.08;
        if self.taken.at(x, z, 0.2, [y + 0.1, y + 1.7]) {
            return;
        }
        self.s.people.push(Person { x, y, z, yaw, variant, phase, scale });
    }
    /// Whether someone could stand here: level, dry and not on another part of the road.
    pub fn standable(&self, g: f64, d: f64) -> bool {
        let (x, z) = self.at(g, d);
        let b = self.s.ground(x, z);
        b.ny > 0.86
            && (b.h - self.s.y[self.station(g)] as f64).abs() < 3.2
            && (b.d.abs() - d.abs()).abs() < 1.2
            && b.h > self.s.water_at(x, z) + 0.3
            && !self.s.on_side(x, z, 0.6)
            && !self.in_building(x, z, 0.5)
    }
    /// The side of the road with standing room, if any.
    fn side(&self, g: f64, d: f64) -> f64 {
        if self.standable(g, d) { 1.0 } else if self.standable(g, -d) { -1.0 } else { 0.0 }
    }
    fn side_or(&self, g: f64, d: f64) -> f64 {
        let s = self.side(g, d);
        if s == 0.0 { 1.0 } else { s }
    }

    fn spectators(&mut self, g: f64, p: f64, side: f64, count: usize, o: Crowd) {
        let tape = if self.rng.next() < 0.5 { "tape_red" } else { "tape_rally" };
        if o.tape {
            let mut q = g - 2.0;
            while q < p + 2.0 {
                let i = self.station(q);
                let j = (i + 4).min(self.s.n - 1);
                let a = side * (self.hw(i) + o.e0 - 1.0);
                let b = side * (self.hw(j) + o.e0 - 1.0);
                if self.standable(q, a) && self.standable(q + 4.0, b) {
                    let (f, t) = (self.at(q, a), self.at(q + 4.0, b));
                    let len = hypot2(t.0 - f.0, t.1 - f.1);
                    self.prop("stake", f.0, f.1, 0.0, Opt::default());
                    let rise = self.h(t) - self.h(f);
                    self.prop(tape, f.0, f.1, atan2(t.0 - f.0, t.1 - f.1), Opt {
                        stretch: Some(len / 4.0),
                        tilt: atan2(rise, len),
                        ..Opt::default()
                    });
                    if q + 4.0 >= p + 2.0 {
                        self.prop("stake", t.0, t.1, 0.0, Opt::default());
                    }
                }
                q += 4.0;
            }
        }
        for _ in 0..count {
            let at = lerp(g, p, self.rng.next());
            let row = (self.rng.next() * self.rng.next() * o.rows).floor();
            let i = self.station(at);
            let d = side * (self.hw(i) + o.e0 + 0.2 + row * 0.95 + self.rng.next() * 0.5);
            if !self.standable(at, d) {
                continue;
            }
            let (x, z) = self.at(at, d);
            let near = |q: &Person| (q.x - x) * (q.x - x) + (q.z - z) * (q.z - z) < 0.42;
            if self.s.people.iter().any(near) {
                continue;
            }
            let v = self.crowd[self.rng.index(self.crowd.len())];
            let yaw = self.towards(i, x, z) + (self.rng.next() - 0.5) * 1.1;
            self.person(x, z, yaw, v);
        }
        let (x, z) = self.at((g + p) / 2.0, side * 9.0);
        self.clear.push([x, z, f64::min(16.0, (p - g) / 2.0 + 3.0)]);
    }

    fn marshal(&mut self, g: f64, d: f64, pose: Option<&str>) {
        if !self.standable(g, d) {
            return;
        }
        let (x, z) = self.at(g, d);
        let list: Vec<usize> =
            self.marshals.iter().copied().filter(|i| pose.is_none_or(|p| PEOPLE[*i].p == p)).collect();
        let yaw = self.towards(round(g) as usize, x, z);
        let v = list[self.rng.index(list.len())];
        self.person(x, z, yaw, v);
    }

    fn clear_at(&mut self, g: f64, d: f64, r: f64) {
        let (x, z) = self.at(g, d);
        self.clear.push([x, z, r]);
    }

    fn start_and_finish(&mut self) {
        let (ci, fi) = (self.s.start_s, self.s.finish_s);
        let (c, f) = (ci as f64, fi as f64);
        for (g, r) in [(c - 12.0, 34.0), (c + 22.0, 20.0), (f, 26.0), (f + 70.0, 30.0)] {
            self.clear_at(g, 0.0, r);
        }
        self.along("arch_start", c + 1.5, 0.0, self.yaw(c, true));
        self.along("gantry_finish", f, 0.0, self.yaw(f, true));
        for g in [-1.0, 1.0] {
            self.along("ctrl_flag_r", c - 0.5, g * (self.hw(ci) + 1.6), self.yaw(c, true));
            self.along("ctrl_clock_r", c - 32.0, g * (self.hw(ci - 32) + 1.4), self.yaw(c - 32.0, true));
            self.along("ctrl_flag_y", f - 100.0, g * (self.hw(fi - 100) + 1.4), self.yaw(f - 100.0, true));
            self.along("ctrl_flag_r", f - 1.0, g * (self.hw(fi) + 1.5), self.yaw(f, true));
            self.along("ctrl_stop_r", f + 120.0, g * (self.hw(fi + 120) + 1.4), self.yaw(f + 120.0, true));
            for (p, name) in ["flag_foreland", "flag_talvio", "flag_brenka", "flag_solvane"].into_iter().enumerate() {
                self.along(name, c + 10.0 + p as f64 * 5.0, g * (self.hw(ci) + 2.6), self.yaw(c, true));
            }
            let ads = ["ad_talvio", "ad_fjellbrus", "ad_lumenor", "ad_oktavin", "ad_hexolub", "ad_korvax"];
            for p in 0..5 {
                let name = ads[(p + if g > 0.0 { 3 } else { 0 }) % 6];
                let yaw = self.yaw(f - 8.0, true) + g * -1.25;
                self.along(name, f - 8.0 - p as f64 * 3.4, g * (self.hw(fi - 8) + 2.2), yaw);
            }
            for p in 0..6 {
                self.along("barrier", c - 6.0 - p as f64 * 2.35, g * (self.hw(ci - 10) + 2.3), self.yaw(c - 8.0, false));
            }
        }
        for (g, name) in [
            (100, "dist_100m"), (200, "dist_200m"), (300, "dist_300m"), (500, "dist_500m"),
            (1000, "dist_1k"), (2000, "dist_2k"), (3000, "dist_3k"), (4000, "dist_4k"),
        ] {
            if fi - g > ci + 100 {
                let at = (fi - g) as f64;
                self.along(name, at, self.hw(fi - g) + 1.3, self.yaw(at, true));
            }
        }
        let g = self.side_or(c - 20.0, 9.0);
        self.along("gazebo", c - 4.0, -g * 9.4, self.yaw(c, false) + g * PI / 2.0);
        self.along("van_service", c - 22.0, g * 9.5, self.yaw(c, false) + 0.15);
        self.along("van_medical", c - 30.0, -g * 9.2, self.yaw(c, false) - 0.12);
        self.along("pickup_recovery", f + 60.0, g * 8.6, self.yaw(f + 60.0, false) + 0.1);
        self.along("gazebo", f + 112.0, g * 8.4, self.yaw(f + 110.0, false) - g * PI / 2.0);
        self.marshal(c - 2.0, -g * 5.2, Some("marshal"));
        self.marshal(c + 3.0, g * 5.4, Some("radio"));
        self.marshal(f + 2.0, g * 6.0, None);
        self.marshal(f + 118.0, g * 5.6, Some("marshal"));

        self.spectators(c + 4.0, c + 40.0, 1.0, 34, CROWD);
        self.spectators(c + 4.0, c + 40.0, -1.0, 30, CROWD);
        self.spectators(c - 26.0, c - 6.0, 1.0, 14, Crowd { tape: false, ..CROWD });
        self.spectators(f - 70.0, f - 26.0, 1.0, 40, CROWD);
        self.spectators(f - 60.0, f - 26.0, -1.0, 26, CROWD);
        self.spectators(f + 6.0, f + 34.0, -1.0, 22, CROWD);
        if let Some(l) = &self.road().chalets {
            self.chalets(c, f, &l.sign);
        }
    }

    fn chalets(&mut self, c: f64, f: f64, sign: &str) {
        let g = self.side_or(c + 60.0, 22.0);
        for (p, d, name, cap) in [
            (c + 66.0, 21.0, "chalet", "chalet_snow"),
            (c + 22.0, 27.0, "chalet", "chalet_snow"),
            (c + 56.0, -24.0, "chalet", "chalet_snow"),
            (f - 40.0, 30.0, "chalet", "chalet_snow"),
            (f + 60.0, -24.0, "chalet", "chalet_snow"),
            (c + 92.0, -18.0, "shed", "shed_snow"),
        ] {
            let (x, z) = self.at(p, d * g);
            if self.road_dist(x, z) < 14.0 {
                continue;
            }
            self.clear.push([x, z, 13.0]);
            let y = self.lowest(x, z, &[(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)]) + 0.5;
            let yaw = self.towards(round(p) as usize, x, z) + (self.rng.next() - 0.5) * 0.5;
            self.prop(name, x, z, yaw, Opt { y: Some(y), ..Opt::default() });
            self.prop(cap, x, z, yaw, Opt { y: Some(y), ghost: true, ..Opt::default() });
        }
        self.along(known(sign), c + 120.0, self.hw(c as usize + 120) + 1.6, self.yaw(c + 120.0, true));
    }

    fn lowest(&self, x: f64, z: f64, at: &[(f64, f64)]) -> f64 {
        at.iter().map(|k| self.s.terr(x + k.0, z + k.1)).fold(f64::INFINITY, f64::min)
    }

    fn feature(&mut self, f: Feat) {
        let i = f.i as f64;
        match f.kind {
            FeatKind::Jump => {
                let p = self.side_or(i + 20.0, 7.0);
                self.spectators(i - 4.0, i + 44.0, p, 42, CROWD);
                if self.standable(i + 16.0, -p * 7.0) {
                    self.spectators(i + 8.0, i + 34.0, -p, 16, CROWD);
                }
                let yaw = self.yaw(i + 30.0, true) + p * 0.25;
                let before = self.s.items.len();
                self.along("camera_tripod", i + 30.0, -p * (self.hw(f.i + 30) + 2.8), yaw);
                if self.s.items.len() > before {
                    let t = self.s.items.last().unwrap();
                    let (x, z, yaw) = (t.x - sin(t.yaw) * 0.85, t.z - cos(t.yaw) * 0.85, t.yaw);
                    let op = *self.marshals.iter().find(|i| PEOPLE[**i].p == "operator").unwrap();
                    self.person(x, z, yaw, op);
                }
                self.marshal(i - 30.0, p * 5.8, Some("radio"));
            }
            FeatKind::Water => {
                let p = self.side_or(i, 7.0);
                self.spectators(i - 6.0, i + 22.0, p, 26, CROWD);
            }
            FeatKind::Asphalt => self.village(f.i, self.road().village.as_ref().map_or("sign_50", |v| &v.sign)),
            FeatKind::Ice => {}
        }
    }

    fn village(&mut self, i: usize, sign: &str) {
        let p = i as f64;
        let x = if self.rng.next() < 0.5 { -1.0 } else { 1.0 };
        self.clear_at(p, x * 32.0, 44.0);
        self.clear_at(p + 20.0, -x * 40.0, 46.0);
        self.clear_at(p - 50.0, x * 30.0, 34.0);
        self.clear_at(p + 55.0, x * 34.0, 34.0);
        for (name, at, d, turn) in [
            ("house_red", p - 14.0, x * 17.5, 0.12),
            ("barn_red", p + 24.0, x * 27.0, -0.35),
            ("shed", p - 34.0, x * 26.0, 0.7),
            ("house_red", p + 58.0, -x * 21.0, -0.2),
            ("tractor", p + 6.0, x * 12.5, 1.2),
        ] {
            let (a, b) = self.at(at, d);
            if self.road_dist(a, b) < 10.0 {
                continue;
            }
            let y = self.lowest(a, b, &[(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0), (0.0, 0.0)]) + 0.32;
            let yaw = self.towards(round(at) as usize, a, b) + turn;
            self.prop(name, a, b, yaw, Opt { y: Some(y), ..Opt::default() });
        }
        for q in 0..9 {
            let (a, b) = self.at(
                p + 40.0 + (q % 3) as f64 * 1.7 - if q > 5 { 8.0 } else { 0.0 },
                -x * (24.0 + (q / 3) as f64 * 1.6),
            );
            let yaw = self.rng.next() * 0.3;
            self.prop("bale_wrapped", a, b, yaw, Opt::default());
        }
        for side in [-1.0, 1.0] {
            for q in (i - 85..i + 81).step_by(3) {
                if side == x && (q as f64 - p + 2.0).abs() < 9.0 {
                    continue;
                }
                let a = self.at(q as f64, side * (self.hw(q) + 3.1));
                let b = self.at((q + 3) as f64, side * (self.hw(q + 3) + 3.1));
                let tilt = atan2(self.h(b) - self.h(a), 3.0);
                self.prop("fence_pole", a.0, a.1, atan2(b.0 - a.0, b.1 - a.1), Opt { tilt, ..Opt::default() });
            }
        }
        self.along("sign_50", p - 91.0, self.hw(i - 95) + 2.0, self.yaw(p - 95.0, true));
        self.along(known(sign), p - 125.0, self.hw(i - 125) + 2.4, self.yaw(p - 125.0, true));
        self.spectators(p - 10.0, p + 12.0, -x, 14, Crowd { tape: false, e0: 4.6, ..CROWD });
        let mut last: Option<[f64; 3]> = None;
        for q in (i - 150..=i + 150).step_by(38) {
            let (a, b) = self.at(q as f64, -x * 13.5);
            let y = self.h((a, b));
            if let Some(o) = last {
                let len = hypot2(a - o[0], b - o[1]);
                let yaw = atan2(a - o[0], b - o[1]);
                for g in [-0.75, 0.0, 0.75] {
                    self.prop("wire", o[0] + cos(yaw) * g, o[1] - sin(yaw) * g, yaw, Opt {
                        y: Some(o[2] + 8.72),
                        stretch: Some(len / 40.0),
                        tilt: atan2(y - o[2], len),
                        ghost: true,
                        ..Opt::default()
                    });
                }
                self.prop("pole_wood", o[0], o[1], yaw, Opt::default());
            }
            last = Some([a, b, y]);
            self.clear.push([a, b, 5.0]);
        }
    }

    /// Closes the public roads that leave the stage.
    fn crossings(&mut self) {
        let sides = std::mem::take(&mut self.s.sides);
        let snow = self.s.is_snow();
        // Draws of its own: what stands elsewhere does not depend on the crossings.
        let mut rng = Rng::new(4000 + sides.len() as u32 * 7);
        std::mem::swap(&mut rng, &mut self.rng);
        for q in &sides {
            let point = |t: f64| {
                let f = clamp(t / 3.0, 0.0, q.line.len() as f64 - 1.001);
                let (a, b, k) = (q.line[f as usize], q.line[f as usize + 1], f.fract());
                let l = hypot2(b[0] - a[0], b[1] - a[1]).max(1e-6);
                ([lerp(a[0], b[0], k), lerp(a[1], b[1], k)], [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
            };
            // Across the side road, as near to the stage as both ends are clear of it.
            const PIECE: f64 = 2.35;
            let n = ((q.hw * 2.0 + 1.0) / PIECE).ceil();
            let half = n * PIECE / 2.0;
            let clear = |x: f64, z: f64| self.road_dist(x, z) - self.hw(self.s.ground(x, z).s.max(0.0) as usize);
            let mut t = 5.0;
            while t < 60.0 {
                let (p, d) = point(t);
                if [-half, 0.0, half].iter().all(|k| clear(p[0] - d[1] * k, p[1] + d[0] * k) > 3.6) {
                    break;
                }
                t += 0.5;
            }
            let (p, d) = point(t);
            // Its own direction, and the direction across it.
            let (out, across) = (atan2(d[0], d[1]), atan2(-d[1], d[0]));
            for i in 0..n as usize {
                let k = -half + i as f64 * PIECE;
                let (a, b) = ((p[0] - d[1] * k, p[1] + d[0] * k), (p[0] - d[1] * (k + PIECE), p[1] + d[0] * (k + PIECE)));
                let tilt = atan2(self.h(b) - self.h(a), PIECE);
                self.prop("barrier", a.0, a.1, across, Opt { tilt, ..Opt::default() });
            }
            self.clear.push([p[0], p[1], half + 1.5]);
            // Heavy bales behind it, and on the larger roads a car across.
            if q.rank >= 2 {
                let (p, _) = point(t + 2.2);
                let row = if q.rank >= 4 { [-1.7, 1.7].as_slice() } else { &[0.0] };
                for k in row {
                    self.prop("bale_stack", p[0] - d[1] * k, p[1] + d[0] * k, out, Opt::default());
                }
            }
            let long = q.line.len() as f64 * 3.0;
            if q.rank >= 3 && long > t + 24.0 {
                let (p, d) = point(t + 11.0);
                let across = atan2(-d[1], d[0]);
                let name = if q.rank >= 4 { "van_service" } else if snow || self.rng.next() < 0.5 { "pickup_recovery" } else { "tractor" };
                let turn = (self.rng.next() - 0.5) * 0.5;
                self.prop(name, p[0], p[1], across + turn, Opt::default());
                self.clear.push([p[0], p[1], 5.0]);
            }
            // Someone who watches over it, and those who came along this road.
            let back = out + PI;
            let stand = |me: &mut Self, along: f64, k: f64, list: usize| {
                let (p, d) = point(t + along);
                let (x, z) = (p[0] - d[1] * k, p[1] + d[0] * k);
                if me.s.people.iter().any(|q| hypot2(q.x - x, q.z - z) < 0.65) || me.h((x, z)) < me.s.water_at(x, z) + 0.2 {
                    return;
                }
                let yaw = back + (me.rng.next() - 0.5) * 0.7;
                me.person(x, z, yaw, list);
            };
            if q.rank >= 2 {
                let list: Vec<usize> = self.marshals.iter().copied().filter(|i| PEOPLE[*i].p != "operator").collect();
                let v = list[self.rng.index(list.len())];
                stand(self, 0.9, q.hw - 0.4, v);
            }
            if q.rank >= 3 {
                for _ in 0..3 + self.rng.index(8) {
                    let (a, k) = (3.6 + self.rng.next() * 4.0, (self.rng.next() * 2.0 - 1.0) * q.hw);
                    let v = self.crowd[self.rng.index(self.crowd.len())];
                    stand(self, a, k, v);
                }
            }
        }
        std::mem::swap(&mut rng, &mut self.rng);
        self.closed = !sides.is_empty();
        self.s.sides = sides;
    }

    /// The buildings that stand beside the road.
    fn homes(&mut self) {
        let d = self.s.data();
        let (c, f) = (self.s.start_s, self.s.finish_s);
        for (n, t) in d.things.iter().enumerate() {
            if self.left_out.contains(&n) {
                continue;
            }
            self.put(t);
        }
        // Fences where fields reach the road, in places.
        if !self.road().fences {
            return;
        }
        for side in [-1.0, 1.0] {
            let mut q = c + 120;
            while q + 3 < f - 120 {
                let run = value(q as f64 * 0.011, side * 31.0) > 0.15;
                let (a, b) = (self.at(q as f64, side * (self.hw(q) + 4.4)), self.at((q + 3) as f64, side * (self.hw(q + 3) + 4.4)));
                let open = |p: (f64, f64)| d.cover(p.0, p.1) == roads::Cover::Open;
                if run && open(a) && open(b) && self.standable(q as f64, side * (self.hw(q) + 4.4)) {
                    let tilt = atan2(self.h(b) - self.h(a), 3.0);
                    self.prop("fence_pole", a.0, a.1, atan2(b.0 - a.0, b.1 - a.1), Opt { tilt, ..Opt::default() });
                }
                q += 3;
            }
        }
    }

    /// Openings in the forest that let the view out.
    fn clearings(&mut self) {
        let c = self.s.start_s as f64;
        let len = self.s.finish_s as f64 - c;
        for [at, along, across, r] in &self.road().clearings {
            self.clear_at(c + len * at + along, *across, *r);
        }
    }

    fn corners(&mut self) {
        let snow = self.s.is_snow();
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let mut crowd_at = (c + 60) as f64;
        let mut sign_at = 0.0;
        let corners: Vec<_> = self.s.notes.iter().filter_map(|n| n.corner.clone()).collect();
        for p in corners {
            if p.a < c + 50 || p.b > f - 60 {
                continue;
            }
            let side = if p.right { -1.0 } else { 1.0 };
            let x = p.mi as f64;
            let hairpin = p.sev == "hairpin";
            if p.grade <= 2 {
                for t in -2isize..=2 {
                    let i = p.mi as isize + t * if hairpin { 5 } else { 7 };
                    let d = side * (self.hw(i as usize) + 2.1 + if snow { 0.5 } else { 0.0 });
                    let (a, b) = self.at(i as f64, d);
                    // Another part of the road runs there.
                    if self.road_dist(a, b) < d.abs() - 1.6 {
                        continue;
                    }
                    let yaw = self.towards(p.a.saturating_sub(14), a, b);
                    self.along(if p.right { "chevron_R" } else { "chevron_L" }, i as f64, d, yaw);
                }
            } else if p.grade == 3 {
                let i = p.a - 12;
                let yaw = self.yaw(i as f64, true);
                self.along(if p.right { "arrow_R" } else { "arrow_L" }, i as f64, self.hw(i) + 1.5, yaw);
            }
            if p.dont_cut {
                let d = -side * (self.hw(p.mi) + if snow { 1.1 } else { 0.75 });
                if self.rng.next() < 0.45 {
                    self.along("bale_stack", x, d - side * 0.3, self.yaw(x, false) + PI / 2.0);
                } else {
                    let size = if self.rng.next() < 0.5 { 1.2 } else { 0.8 };
                    let (a, b) = self.at(x, d - side * 0.25);
                    let size = size * (1.0 + self.rng.next() * 0.3);
                    let yaw = self.rng.next() * 6.28;
                    self.rock(BOULDERS[p.mi % 13], a, b, size, yaw);
                }
            }
            if (hairpin || p.grade <= 3) && x - crowd_at > if hairpin { 150.0 } else { 520.0 } {
                if hairpin {
                    self.spectators(x - 14.0, x + 16.0, -side, 34, Crowd { e0: 4.4, ..CROWD });
                    self.spectators(x + 14.0, x + 40.0, side, 22, Crowd { e0: 7.0, ..CROWD });
                } else {
                    self.spectators(x - 20.0, x + 16.0, side, 18, Crowd { e0: 8.2, ..CROWD });
                }
                crowd_at = x;
            }
            let a = p.a as f64;
            if !snow && p.grade >= 5 && a - sign_at > 900.0 {
                self.along("sign_elk", a - 40.0, self.hw(p.a - 40) + 2.0, self.yaw(a - 40.0, true));
                sign_at = a;
            }
            if snow && p.grade <= 3 && a - sign_at > 1100.0 {
                self.along("sign_snow", a - 50.0, self.hw(p.a - 50) + 1.7, self.yaw(a - 50.0, true));
                sign_at = a;
            }
        }
    }

    fn roadside(&mut self) {
        let snow = self.s.is_snow();
        let (c, f, e) = (self.s.start_s, self.s.finish_s, self.s.n);
        let mut g = (c + 330) as f64;
        while g < (f - 200) as f64 {
            let p = if self.rng.next() < 0.5 { -1.0 } else { 1.0 };
            if self.standable(g, p * 7.5) {
                if self.rng.next() < 0.6 {
                    let n = 4.0 + self.rng.next() * 5.0;
                    self.spectators(g, g + 8.0, p, n.ceil() as usize, Crowd { tape: false, e0: 5.4, ..CROWD });
                } else if !snow {
                    self.clear_at(g, p * 11.0, 6.0);
                    let yaw = self.yaw(g, false) + PI / 2.0 * -p;
                    self.along("log_pile", g, p * (self.hw(self.station(g)) + 4.8), yaw);
                }
            }
            g += 260.0 + self.rng.next() * 420.0;
        }
        let kind = self.s.kind();
        if kind == Kind::Gravel {
            return;
        }
        for i in (14..if snow { e - 10 } else { 0 }).step_by(22) {
            for x in [-1.0, 1.0] {
                if i.abs_diff(c) > 12 && i.abs_diff(f) > 8 {
                    self.along("snow_pole", i as f64, x * (self.hw(i) + 1.05), 0.0);
                }
            }
        }
        let mut runs: Vec<[usize; 3]> = vec![];
        let rails = std::mem::take(&mut self.rails);
        for (n, r) in rails.iter().enumerate() {
            self.prop(if r.rail { "guardrail" } else { "parapet_stone" }, r.p.0, r.p.1, r.yaw, r.o);
            if r.rail {
                match runs.last_mut() {
                    Some(l) if l[1] == r.i && l[2] == r.q => l[1] = r.i + 4,
                    _ => runs.push([r.i, r.i + 4, r.q]),
                }
            }
            if !self.road().blunt && rails.get(n + 1).is_none_or(|k| k.q != r.q) {
                for l in std::mem::take(&mut runs) {
                    let x = [-1.0, 1.0][l[2]];
                    self.rail_end(l[0], x, -1.0);
                    self.rail_end(l[1], x, 1.0);
                }
            }
        }
    }

    /// Rails and parapets where the ground falls away.
    fn plan(&self) -> Vec<Rail> {
        let mut out = vec![];
        if self.s.kind() == Kind::Gravel {
            return out;
        }
        let (c, f, e) = (self.s.start_s, self.s.finish_s, self.s.n);
        let mut drop = vec![[0.0f32; 2]; e];
        for i in 0..e {
            for q in 0..2 {
                let (a, b) = self.at(i as f64, [-1.0, 1.0][q] * (self.hw(i) + 14.0));
                drop[i][q] = (self.s.y[i] as f64 - self.s.terr(a, b)) as f32;
            }
        }
        for q in 0..2 {
            let x = [-1.0, 1.0][q];
            for i in (c + 40..f - 30).step_by(4) {
                if (drop[i][q] as f64) < 7.2 || (drop[i + 4][q] as f64) < 7.2 {
                    continue;
                }
                let rail = (i / 160) % 3 == 0 || !self.road().parapets;
                let end = |i: usize| (self.at(i as f64, x * (self.hw(i) + 1.75)), self.s.y[i] as f64 + 0.3);
                let (mut a, mut b) = (end(i), end(i + 4));
                let len = hypot2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
                if rail && x < 0.0 {
                    std::mem::swap(&mut a, &mut b);
                }
                let yaw = atan2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
                let o = Opt { y: Some(a.1), stretch: Some(len / 4.0), tilt: atan2(b.1 - a.1, 4.0), ghost: false, kept: true };
                let r = Rail { i, q, rail, p: a.0, yaw, o };
                // Not through what closes a side road, nor where the file of the road has a wall.
                if !self.blocked("guardrail", a.0 .0, a.0 .1, yaw, &o) && self.taken.hit(&r.block()).is_none() {
                    out.push(r);
                }
            }
        }
        out
    }

    /// Rails end bent away from the road and buried, so that no car runs onto a blunt end.
    fn rail_end(&mut self, i: usize, x: f64, ahead: f64) {
        let d = self.hw(i) + 1.75;
        let from = (self.at(i as f64, x * d), self.s.y[i] as f64 + 0.3);
        let to = self.at(i as f64 + ahead * 4.0, x * (d + 1.5));
        // Lower than the rail is high.
        let to = (to, f64::min(self.h(to), from.1) - 0.95);
        let (a, b) = if (ahead > 0.0) == (x > 0.0) { (from, to) } else { (to, from) };
        let len = hypot2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
        let yaw = atan2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
        self.taken.add(rest::Block::new("guardrail", [a.0 .0, a.1.min(b.1), a.0 .1], yaw, 1.0, len / 4.0));
        let first = self.s.solids.len();
        self.prop("guardrail", a.0 .0, a.0 .1, yaw, Opt {
            y: Some(a.1), stretch: Some(len / 4.0), tilt: atan2(b.1 - a.1, len), ghost: false, kept: true,
        });
        // What can be hit goes down with it.
        for s in &mut self.s.solids[first..] {
            s.y += (b.1 - a.1) * clamp(hypot2(s.x - a.0 .0, s.z - a.0 .1) / len, 0.0, 1.0);
        }
    }

    /// Chance that belongs to one place, so that nothing else moves when it is used more or less.
    fn own(&self, g: usize, side: f64) -> Rng {
        Rng::new((g as u32 * 2 + (side > 0.0) as u32).wrapping_mul(0x9E3779B1))
    }

    fn add_rock(&mut self, x: f64, y: f64, z: f64, r: f64, h: f64) {
        self.s.add_solid(Solid { x, y, z, r, h, mass: 0.0, hold: 0.0, kind: SolidKind::Rock, down: Default::default() });
    }

    /// One of `scale` metres; whether there was room for it.
    fn rock(&mut self, name: &'static str, x: f64, z: f64, scale: f64, yaw: f64) -> bool {
        let def = &ROCKS[name];
        let h = self.h((x, z));
        let mut low = h;
        for k in 0..6 {
            let a = k as f64 * 1.05;
            low = low.min(self.h((x + cos(a) * def.r * scale * 0.85, z + sin(a) * def.r * scale * 0.85)));
        }
        let y = f64::min(h - def.h * scale * 0.16, low - 0.05);
        // Nothing that nobody sees.
        let stone = Rock { name, x, y, z, yaw, scale, rest: Default::default() };
        if rest::hidden(self.s, &stone) || rest::juts(self.s, &stone) {
            return false;
        }
        let (r, high) = (def.r * scale, [h - 0.2, h + def.h * scale * 0.8]);
        if self.taken.at(x, z, r, high) {
            return false;
        }
        self.stones.push(rest::Block::round(x, z, r, high));
        self.s.rocks.push(stone);
        if def.r * scale > 0.24 {
            self.add_rock(x, h - 0.3, z, def.r * scale * 0.82, def.h * scale * 0.8 + 0.25);
        }
        true
    }

    fn rocks(&mut self) {
        for p in &self.s.people {
            self.taken.add(rest::Block::round(p.x, p.z, 0.25, [p.y, p.y + 1.8]));
        }
        let snow = self.s.is_snow();
        let e = self.s.n;
        let often = self.road().rocks;
        for g in (10..e - 10).step_by(7) {
            for p in [-1.0, 1.0] {
                if self.rng.next() >= often {
                    continue;
                }
                let d = p * (self.hw(g) + 2.6 + self.rng.next() * self.rng.next() * 16.0);
                let mut own = self.own(g, p);
                self.rng.next();
                let (x, z) = self.at(g as f64, d);
                if self.road_dist(x, z) < self.hw(g) + 2.2 || self.clear.iter().any(|w| inside(w, x, z)) || self.s.on_side(x, z, 1.4) {
                    continue;
                }
                self.rng.next();
                self.rng.next();
                // Many small ones, and now and then a large one with what broke off it.
                let size = (0.3 * own.next().max(0.004).powf(-0.52)).min(3.4);
                let yaw = own.next() * 6.28;
                if self.rock(BOULDERS[own.index(13)], x, z, size, yaw) && size > 0.7 {
                    for _ in 0..own.index(5) {
                        let (a, r) = (own.next() * 6.28, size * (0.45 + 0.7 * own.next()));
                        let (bx, bz) = (x + cos(a) * r, z + sin(a) * r);
                        let part = size * (0.1 + 0.3 * own.next() * own.next());
                        let yaw = own.next() * 6.28;
                        if self.road_dist(bx, bz) > self.hw(g) + 2.2 && !self.s.on_side(bx, bz, 1.4) {
                            self.rock(BOULDERS[own.index(13)], bx, bz, part, yaw);
                        }
                    }
                }
            }
        }
        let mut g = 20;
        while g < e - 20 {
            for p in [-1.0, 1.0] {
                let (x, z) = self.at(g as f64, p * (self.hw(g) + 6.2));
                let t = self.s.terr(x, z);
                let rise = t - self.s.y[g] as f64;
                if rise > if snow { 3.1 } else { 2.4 } && self.rng.next() < 0.5 {
                    self.rng.next();
                    let mut own = self.own(g, p);
                    let scale = clamp(rise / 3.2, 0.7, 1.7);
                    if self.road_dist(x, z) < self.hw(g) + 1.5 * scale + 1.6 || self.s.on_side(x, z, 2.5) {
                        continue;
                    }
                    self.rng.next();
                    // Steeper banks are rock all over.
                    let q = self.s.ground(x, z);
                    let slope = (1.0 / (q.ny * q.ny) - 1.0).max(0.0).sqrt();
                    if self.s.cliff(x, z, slope, 6.2) < 0.3 && own.next() < 0.4 {
                        let yaw = own.next() * 6.28;
                        self.rock(BOULDERS[own.index(13)], x, z, scale * (0.9 + 1.7 * own.next()), yaw);
                    }
                    g += 1;
                }
            }
            g += 3;
        }
    }

    fn trees(&mut self) {
        let snow = self.s.is_snow();
        let names: &'static [&'static str] = if snow { &SNOW_TREES } else { &FOREST_TREES };
        let defs: Vec<_> = names.iter().map(|n| &TREES[*n]).collect();
        let step = 4.1;
        let [cols, rows] = self.s.size.map(|v| ((v - 30.0) / step).floor() as usize);
        let (hx, hz) = (cols as f64 * step / 2.0, rows as f64 * step / 2.0);
        let d = self.s.data();
        let roads::Road { pine: pines, birch: birches, young, sparse, pine_up, .. } = *self.road();
        let bin = 40.0;
        let mut clear: HashMap<i32, Vec<[f64; 3]>> = HashMap::new();
        for g in &self.clear {
            let lo = |v: f64| ((v - g[2]) / bin).floor() as i64;
            let hi = |v: f64| ((v + g[2]) / bin).floor() as i64;
            for p in lo(g[0])..=hi(g[0]) {
                for f in lo(g[1])..=hi(g[1]) {
                    clear.entry(cell_key(p, f)).or_default().push(*g);
                }
            }
        }
        for b in std::mem::take(&mut self.stones) {
            self.taken.add(b);
        }
        let mut out = Trees { names, ..Trees::default() };
        for j in 0..rows {
            for i in 0..cols {
                let x = -hx + (i as f64 + 0.1 + 0.8 * self.rng.next()) * step;
                let z = -hz + (j as f64 + 0.1 + 0.8 * self.rng.next()) * step;
                let keep = self.rng.next();
                let dist = self.road_dist(x, z);
                let close = dist < 50.0;
                if keep > if close { 0.84 } else { 0.4 } {
                    continue;
                }
                let mut edge = 99.0;
                if close {
                    let t = &self.s.terrain;
                    let k = round((z - t.z0) / t.gs) as usize * t.n + round((x - t.x0) / t.gs) as usize;
                    edge = dist - self.hw(t.near[k] as usize);
                    if edge < 2.7 {
                        continue;
                    }
                }
                let y = self.s.terr(x, z);
                if y < self.s.water_at(x, z) + 0.35 || self.s.side(x, z).is_some_and(|q| q.0 < 1.7) {
                    continue;
                }
                if let Some(l) = clear.get(&cell_key((x / bin).floor() as i64, (z / bin).floor() as i64)) {
                    if l.iter().any(|w| inside(w, x, z)) {
                        continue;
                    }
                }
                // Straight edges of the map data get a little uneven.
                let (a, b) = (5.0 * gradient(x * 0.07, z * 0.07), 5.0 * gradient(x * 0.07 + 40.0, z * 0.07));
                let mut few = match d.cover(x + a, z + b) {
                    roads::Cover::Forest => 1.0,
                    roads::Cover::Open => 0.012,
                    roads::Cover::Scrub => 0.22,
                    roads::Cover::Lake => 0.0,
                };
                if let Some(s) = sparse.filter(|_| few > 0.0) {
                    few = s[if close { 0 } else { 1 }];
                }
                if snow && d.lake(x, z).is_some_and(|l| l.1 > 0.0) {
                    few = 0.0;
                }
                let thin = gradient(x * 0.011, z * 0.011);
                let mix = gradient(x * 0.006 + 30.0, z * 0.006 + 9.0);
                let s = &self.s;
                let slope = hypot2(s.terr(x + 2.0, z) - s.terr(x - 2.0, z), s.terr(x, z + 2.0) - s.terr(x, z - 2.0)) / 4.0;
                let rng = &mut self.rng;
                let mut scale = 0.78 + 0.42 * rng.next();
                let kind;
                if snow {
                    let line = smooth(272.0, 205.0, y + 26.0 * thin);
                    let p = if thin > 0.55 { 0.3 } else { 1.0 } * line;
                    if rng.next() > p * few || slope > 1.15 {
                        continue;
                    }
                    scale *= lerp(0.55, 1.0, line);
                    kind = if close && rng.next() < 0.16 {
                        6 + rng.index(5)
                    } else if rng.next() < 0.68 + 0.3 * mix {
                        rng.index(3)
                    } else {
                        3 + rng.index(3)
                    };
                } else {
                    let p = if thin > 0.62 { 0.25 } else if thin < -0.6 { 0.75 } else { 1.0 };
                    if rng.next() > p * few || slope > 1.1 {
                        continue;
                    }
                    let verge = close && edge < 9.0;
                    let r = rng.next();
                    let birch = clamp01(if verge { birches + 0.21 } else { birches } + 0.22 * mix);
                    let pine = clamp01(pines + y * pine_up - 0.25 * mix);
                    let grown = if r < birch {
                        6 + rng.index(3)
                    } else if r < birch + pine {
                        3 + rng.index(3)
                    } else {
                        rng.index(3)
                    };
                    kind = if close && young && rng.next() < if verge { 0.3 } else { 0.15 } { 9 + rng.index(8) } else { grown };
                }
                let def = defs[kind];
                if edge < 99.0 && !def.sap && names[kind].contains("spruce") && edge < 3.6 {
                    continue;
                }
                if def.sap {
                    scale = 0.8 + 0.5 * rng.next();
                }
                let yaw = rng.next() * 6.283;
                if edge < 60.0 && self.taken.at(x, z, def.r * scale, [y, y + 2.5]) {
                    continue;
                }
                let id = out.kind.len();
                // Beside the road the ground is not quite the land; beyond its ends it is.
                let g = self.s.ground(x, z);
                let low = if edge < 6.0 && g.s > 0.01 && g.s < self.s.n as f64 - 1.01 { g.h } else { y };
                out.data.push([x, low - 0.12 - slope * def.r * 2.0, z, scale, yaw].map(|v| v as f32));
                out.kind.push(kind as u8);
                if edge < 42.0 && def.h * scale > 2.2 {
                    self.s.add_solid(Solid {
                        x,
                        z,
                        y: y - 0.3,
                        r: f64::max(0.05, def.r * scale * if def.sap { 1.2 } else { 1.05 }),
                        h: def.h * scale,
                        mass: if def.sap { 6.0 + 22.0 * def.r * 10.0 * scale } else { 0.0 },
                        hold: 0.0,
                        kind: SolidKind::Tree(id),
                        down: Default::default(),
                    });
                }
            }
        }
        self.s.trees = out;
    }
}

/// The ground that a building takes: middle, direction, half its size.
pub fn plot(t: &roads::Thing) -> Option<([f64; 3], [f64; 2])> {
    let home = homes::find(&t.what).filter(|h| h.body != homes::Body::Open)?;
    Some(([t.x, t.z, t.yaw], home.half))
}
/// The name of a prop, as it is in the table.
fn known(name: &str) -> &'static str {
    PROPS.get_key_value(name).map(|p| p.0.as_str()).unwrap_or_else(|| panic!("nothing is called {name}"))
}
fn inside(w: &[f64; 3], x: f64, z: f64) -> bool {
    let (a, b) = (w[0] - x, w[1] - z);
    a * a + b * b < w[2] * w[2]
}
