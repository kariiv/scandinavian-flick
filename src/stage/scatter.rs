//! Places props, spectators, rocks and trees along a stage.
//!
//! The order of random draws defines the layout, so it must not change.
use super::noise::*;
use super::*;
use crate::data::{PEOPLE, PROPS, ROCKS, TREES};
use std::f64::consts::PI;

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
}

struct Crowd {
    tape: bool,
    rows: f64,
    e0: f64,
}
const CROWD: Crowd = Crowd { tape: true, rows: 3.0, e0: 5.2 };

struct Placer<'a> {
    s: &'a mut Stage,
    rng: Rng,
    /// Circles kept free of trees: x, z, radius.
    clear: Vec<[f64; 3]>,
    crowd: Vec<usize>,
    marshals: Vec<usize>,
    /// Buildings of a country: middle, direction, half their size.
    built: Vec<([f64; 3], [f64; 2])>,
    /// How many of the circles were there before the buildings.
    before: usize,
    /// Side roads are closed off: nothing else may stand on them.
    closed: bool,
}

pub fn place(s: &mut Stage) {
    let snow = s.is_snow();
    let season = if snow { "winter" } else { "summer" };
    let of = |se: &str| (0..PEOPLE.len()).filter(|i| PEOPLE[*i].se == se).collect();
    let mut p = Placer {
        rng: Rng::new(match s.course { Course::Forest => 33, Course::Snow => 77, Course::Real(r) => r.seed }),
        clear: vec![],
        crowd: of(season),
        marshals: of("marshal"),
        built: vec![],
        before: 0,
        closed: false,
        s,
    };
    p.crossings();
    p.start_and_finish();
    for f in p.s.feats.clone() {
        p.feature(f);
    }
    p.homes();
    p.clearings();
    p.corners();
    p.roadside();
    p.rocks();
    p.trees();
    p.s.clear = std::mem::take(&mut p.clear);
}

impl Placer<'_> {
    /// Whether the houses and parapets are those of the Alps.
    fn alps(&self) -> bool {
        matches!(self.s.course, Course::Real(r) if r.alps)
    }
    fn station(&self, g: f64) -> usize {
        clamp(round(g), 0.0, (self.s.n - 1) as f64) as usize
    }
    fn hw(&self, i: usize) -> f64 {
        self.s.hw[i] as f64
    }
    fn at(&self, g: f64, d: f64) -> (f64, f64) {
        let i = self.station(g);
        let s = &self.s;
        (s.x[i] as f64 - s.tz[i] as f64 * d, s.z[i] as f64 + s.tx[i] as f64 * d)
    }
    fn h(&self, p: (f64, f64)) -> f64 {
        self.s.ground(p.0, p.1).h
    }
    fn road_dist(&self, x: f64, z: f64) -> f64 {
        let t = &self.s.terrain;
        let (i, j) = (round((x - t.x0) / t.gs), round((z - t.z0) / t.gs));
        if i < 0.0 || j < 0.0 || i >= t.n as f64 || j >= t.nz as f64 { 99.0 } else { t.dist[j as usize * t.n + i as usize] as f64 }
    }
    /// Heading of the road, or against it.
    fn yaw(&self, g: f64, back: bool) -> f64 {
        let i = self.station(g);
        let q = if back { -1.0 } else { 1.0 };
        atan2(q * self.s.tx[i] as f64, q * self.s.tz[i] as f64)
    }
    fn towards(&self, i: usize, x: f64, z: f64) -> f64 {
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
        let id = self.s.items.len();
        let mut solids = vec![];
        if !o.ghost {
            if let Some(def) = PROPS.get(name).or_else(|| homes::solid(name)) {
                let (c, n) = (cos(yaw), sin(yaw));
                // A rail is one beam: on the real roads nothing gets caught between its posts.
                let beam: Vec<[f64; 3]> = if name == "guardrail" && self.s.real().is_some() {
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
                        kind: SolidKind::Prop(id),
                        down: Cell::new(false),
                    }));
                }
            }
        }
        self.s.items.push(Item {
            name, x, y, z, yaw, scale: 1.0, stretch: o.stretch, tilt: o.tilt, down: Cell::new(false), solids,
        });
    }
    /// A prop at road coordinates.
    fn along(&mut self, name: &'static str, g: f64, d: f64, yaw: f64) {
        let (x, z) = self.at(g, d);
        self.prop(name, x, z, yaw, Opt::default());
    }
    fn person(&mut self, x: f64, z: f64, yaw: f64, variant: usize) {
        let y = self.h((x, z));
        let phase = self.rng.next() * 6.28;
        let scale = 0.96 + self.rng.next() * 0.08;
        self.s.people.push(Person { x, y, z, yaw, variant, phase, scale });
    }
    /// Whether someone could stand here: level, dry and not on another part of the road.
    fn standable(&self, g: f64, d: f64) -> bool {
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
        if self.s.course != Course::Snow {
            return;
        }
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
        self.along("sign_col", c + 120.0, self.hw(ci + 120) + 1.6, self.yaw(c + 120.0, true));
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
            FeatKind::Asphalt => self.village(f.i),
            FeatKind::Ice => {}
        }
    }

    fn village(&mut self, i: usize) {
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
        self.along("sign_kaarnajoki", p - 125.0, self.hw(i - 125) + 2.4, self.yaw(p - 125.0, true));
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

    /// The buildings that stand beside a real road.
    fn homes(&mut self) {
        let Some(d) = self.s.real() else { return };
        let kind = self.s.kind();
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let estonia = matches!(self.s.course, Course::Real(r) if r.estonia);
        if estonia {
            self.estonia(d);
        }
        for o in d.homes.iter().filter(|_| !estonia) {
            let (name, cap, r) = match kind {
                _ if o.area < 45.0 => ("shed", "shed_snow", 2.6),
                _ if self.alps() => ("chalet", "", 5.6),
                _ if o.area > 170.0 => ("barn_red", "barn_red_snow", 9.0),
                _ => ("house_red", "house_red_snow", 6.0),
            };
            let g = self.s.ground(o.x, o.z);
            let i = g.s.max(0.0) as usize;
            // Clear of the road, of the start and the finish, and of each other.
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            if self.road_dist(o.x, o.z) < self.hw(i) + r + 3.0
                || self.clear.iter().any(|w| w[2] < 12.0 && hypot2(w[0] - o.x, w[1] - o.z) < r + w[2] - 1.0)
                || self.s.side(o.x, o.z).is_some_and(|q| q.0 < r)
                || near(c)
                || near(f)
                || self.s.terr(o.x, o.z) < self.s.water_at(o.x, o.z) + 0.4
            {
                continue;
            }
            self.clear.push([o.x, o.z, r + 2.0]);
            let q = r * 0.6;
            let y = self.lowest(o.x, o.z, &[(-q, -q), (q, -q), (-q, q), (q, q), (0.0, 0.0)]) + 0.32;
            // Their long side lies along x, the wall on the map along z.
            let yaw = o.yaw + PI / 2.0;
            self.prop(name, o.x, o.z, yaw, Opt { y: Some(y), ..Opt::default() });
            if kind == Kind::Snow {
                self.prop(cap, o.x, o.z, yaw, Opt { y: Some(y), ghost: true, ..Opt::default() });
            }
        }
        // Fences where fields reach the road, in places.
        if kind == Kind::Snow || self.alps() {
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

    /// Whether something stands here already, or closer than `gap`.
    fn in_building(&self, x: f64, z: f64, gap: f64) -> bool {
        self.built.iter().any(|([a, b, yaw], half)| {
            let (dx, dz, c, n) = (x - a, z - b, cos(*yaw), sin(*yaw));
            (dx * c - dz * n).abs() < half[0] + gap && (dx * n + dz * c).abs() < half[1] + gap
        })
    }
    /// Puts up a building if there is room: `gap` metres to the edge of the road.
    fn build(&mut self, home: &'static homes::Home, x: f64, z: f64, yaw: f64, gap: f64) -> bool {
        let [a, b] = home.half;
        let (c, n) = (cos(yaw), sin(yaw));
        let at = |p: f64, q: f64| (x + p * c + q * n, z - p * n + q * c);
        let steps = (a / 1.5).ceil();
        let edge: Vec<(f64, f64)> = (0..=steps as usize * 2)
            .flat_map(|i| [-1.0, 0.0, 1.0].map(|q| ((i as f64 / steps - 1.0) * a, q * b)))
            .collect();
        for (p, q) in &edge {
            let (u, v) = at(*p, *q);
            let g = self.s.ground(u, v);
            if self.road_dist(u, v) < self.hw(g.s.max(0.0) as usize) + gap
                || self.s.on_side(u, v, 0.5)
                || self.in_building(u, v, 0.3)
                || self.s.terr(u, v) < self.s.water_at(u, v) + 0.4
                || self.clear[..self.before].iter().any(|w| w[2] < 12.0 && hypot2(w[0] - u, w[1] - v) < w[2] - 1.0)
                || self.s.people.iter().any(|m| hypot2(m.x - u, m.z - v) < 1.2)
            {
                return false;
            }
        }
        // And nothing that stands lies inside this one.
        self.built.push(([x, z, yaw], home.half));
        let i = self.built.len() - 1;
        let last = self.built[i];
        let over = self.built[..i].iter().any(|([u, v, w], h)| {
            let (c, n) = (cos(*w), sin(*w));
            [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0), (0.0, 0.0)].iter().any(|(p, q)| {
                let (p, q) = (p * h[0], q * h[1]);
                let (dx, dz) = (u + p * c + q * n - last.0[0], v - p * n + q * c - last.0[1]);
                let (c, n) = (cos(yaw), sin(yaw));
                (dx * c - dz * n).abs() < a + 0.3 && (dx * n + dz * c).abs() < b + 0.3
            })
        });
        if over {
            self.built.pop();
            return false;
        }
        // On a slope the floor lies just above the higher side, and the foot of the walls reaches down.
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for (p, q) in &edge {
            let (u, v) = at(*p, *q);
            let h = self.s.terr(u, v);
            (low, high) = (low.min(h), high.max(h));
        }
        let small = b < 1.6;
        let y = if small { low + (high - low) * 0.4 } else { f64::min(high + 0.05, low + 1.3) };
        self.prop(home.name, x, z, yaw, Opt { y: Some(y), ..Opt::default() });
        let n = (a / b).ceil().max(1.0);
        for i in 0..n as usize {
            let (u, v) = at(((i as f64 + 0.5) / n * 2.0 - 1.0) * a, 0.0);
            self.clear.push([u, v, hypot2(a / n, b) + if small { 0.6 } else { 1.6 }]);
        }
        true
    }
    /// The farms of Estonia, where the map has buildings.
    fn estonia(&mut self, d: &roads::Data) {
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let get = |n: &str| homes::find(n).unwrap();
        self.before = self.clear.len();
        // Draws of their own: what else stands along the road does not depend on them.
        let mut rng = Rng::new(9100 + d.homes.len() as u32);
        let mut wells: Vec<(f64, f64)> = vec![];
        // The large ones first, the small ones where there is room beside them.
        let mut order: Vec<usize> = (0..d.homes.len()).collect();
        order.sort_by(|a, b| d.homes[*b].area.total_cmp(&d.homes[*a].area));
        for o in order.iter().map(|i| &d.homes[*i]) {
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            let r = [rng.next(), rng.next(), rng.next(), rng.next()];
            if near(c) || near(f) {
                continue;
            }
            // How many times longer than wide.
            let slim = o.long.map_or(1.4, |l| l * l / o.area);
            // Nothing else for a long way around.
            let alone = !d.homes.iter().any(|q| (q.x, q.z) != (o.x, o.z) && hypot2(q.x - o.x, q.z - o.z) < 32.0);
            let pick = |l: &[&'static str]| l[((r[0] * l.len() as f64) as usize).min(l.len() - 1)];
            let name = match o.kind {
                roads::Use::Greenhouse => "greenhouse_ee",
                roads::Use::BusStop => "bus_stop_ee",
                roads::Use::Ruin => "ruin_stone_ee",
                _ if o.area < 22.0 => pick(&["shed_ee_plank", "shed_ee_plank", "shed_ee_sauna"]),
                _ if o.area < 42.0 => pick(&["shed_ee_sauna", "shed_ee_granary", "shed_ee_plank"]),
                _ if o.area > 45.0 && alone && r[1] < 0.6 => "ruin_stone_ee",
                _ if o.area < 62.0 => pick(&["shed_ee_granary", "house_ee_log", "barn_ee_plank"]),
                _ if o.area > 330.0 => "barn_ee_brick",
                _ if o.area > 115.0 && slim > 1.75 => pick(&["farmhouse_ee_reed", "farmhouse_ee_tin", "barn_ee_stone"]),
                _ if o.area > 165.0 => pick(&["barn_ee_stone", "farmhouse_ee_tin", "barn_ee_plank"]),
                _ if slim < 1.3 && o.area > 80.0 => pick(&["house_ee_brick", "house_ee_green", "house_ee_yellow"]),
                _ => pick(&["house_ee_yellow", "house_ee_log", "house_ee_brown", "house_ee_green", "house_ee_grey", "house_ee_log", "house_ee_brick"]),
            };
            // The front looks at the road.
            let mut yaw = o.yaw + PI / 2.0;
            let g = self.s.ground(o.x, o.z).s.max(0.0) as usize;
            let to = self.towards(g, o.x, o.z);
            if cos(to - yaw) < 0.0 {
                yaw += PI;
            }
            let home = get(name);
            let gap = if home.half[1] < 1.6 { 1.4 } else { 2.4 };
            if !self.build(home, o.x, o.z, yaw, gap) {
                // Something smaller fits between it and the road.
                let _ = home.half[0] > 4.0
                    && (self.build(get("shed_ee_granary"), o.x, o.z, yaw, gap) || self.build(get("shed_ee_plank"), o.x, o.z, yaw, gap));
                continue;
            }
            if !name.contains("house_ee") || name == "greenhouse_ee" {
                continue;
            }
            // A well in the yard, and firewood by the wall.
            let [a, b] = home.half;
            let at = |p: f64, q: f64| (o.x + p * cos(yaw) + q * sin(yaw), o.z - p * sin(yaw) + q * cos(yaw));
            if r[2] < 0.8 && !wells.iter().any(|w| hypot2(w.0 - o.x, w.1 - o.z) < 55.0) {
                let well = get(if r[3] < 0.45 { "well_pole_ee" } else { "well_shed_ee" });
                for (p, q) in [(a * 0.7, b + 5.5), (-a * 0.7, b + 5.5), (a + 5.0, 1.0), (-a - 5.0, 1.0), (0.0, -b - 5.0)] {
                    let (x, z) = at(p, q);
                    if self.build(well, x, z, yaw, 2.6) {
                        wells.push((x, z));
                        break;
                    }
                }
            }
            if r[1] < 0.6 {
                let side = if r[3] < 0.5 { 1.0 } else { -1.0 };
                let (x, z) = at(side * (a + 0.95), -0.8);
                self.build(get("wood_pile_ee"), x, z, yaw + side * PI / 2.0, 1.6);
            }
        }
        // Buses stop near the larger crossings too, unless the map has a stop there.
        let real: Vec<f64> =
            d.homes.iter().filter(|h| h.kind == roads::Use::BusStop).map(|h| self.s.ground(h.x, h.z).s).collect();
        let mut last = -1500.0;
        let sides: Vec<(usize, u8)> = self.s.sides.iter().map(|q| (q.s, q.rank)).collect();
        for (s, _) in sides.iter().filter(|q| q.1 >= 3) {
            for (g, side) in [(28.0, 1.0), (-28.0, 1.0), (28.0, -1.0), (-28.0, -1.0)] {
                let g = *s as f64 + g;
                if g - last < 1500.0 || real.iter().any(|r| (r - g).abs() < 1000.0) || g < c as f64 + 150.0 || g > f as f64 - 150.0 {
                    continue;
                }
                let home = get("bus_stop_ee");
                let d = side * (self.hw(self.station(g)) + 1.9 + home.half[1]);
                if !self.standable(g, d) {
                    continue;
                }
                let (x, z) = self.at(g, d);
                let yaw = self.towards(self.station(g), x, z);
                if self.build(home, x, z, yaw, 1.5) {
                    last = g;
                }
            }
        }
    }

    /// Openings in the forest that let the view out.
    fn clearings(&mut self) {
        if self.s.real().is_some() {
            return;
        }
        let c = self.s.start_s as f64;
        let len = self.s.finish_s as f64 - c;
        if self.s.is_snow() {
            for (g, p) in [(0.3, 1.0), (0.335, -1.0), (0.47, 1.0), (0.505, -1.0), (0.6, 1.0)] {
                for (x, d, r) in [(0.0, 30.0, 27.0), (34.0, 32.0, 26.0), (-34.0, 33.0, 26.0), (10.0, 58.0, 30.0)] {
                    self.clear_at(c + len * g + x, p * d, r);
                }
            }
            return;
        }
        let list = [
            (0.07, 1.0), (0.145, -1.0), (0.265, 1.0), (0.415, -1.0), (0.52, 1.0), (0.565, -1.0),
            (0.655, 1.0), (0.76, -1.0), (0.845, 1.0), (0.93, -1.0),
        ];
        for (f, (g, p)) in list.into_iter().enumerate() {
            let q = f % 3;
            for (x, d, r) in [(0.0, 33.0, 30.0), (38.0, 36.0, 29.0), (-34.0, 38.0, 28.5), (20.0, 62.0, 34.0)] {
                let r = r - q as f64 * 1.5 + if q != 0 { 3.0 } else { 0.0 };
                self.clear_at(c + len * g + x, p * d, r);
            }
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
                    if self.s.real().is_some() && self.road_dist(a, b) < d.abs() - 1.6 {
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
                    let name = if self.rng.next() < 0.5 { "boulder_d" } else { "boulder_e" };
                    let (a, b) = self.at(x, d - side * 0.25);
                    let scale = 1.0 + self.rng.next() * 0.3;
                    self.rock(name, a, b, scale);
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
        // Rails and parapets where the ground falls away.
        let mut drop = vec![[0.0f32; 2]; e];
        for i in 0..e {
            for q in 0..2 {
                let (a, b) = self.at(i as f64, [-1.0, 1.0][q] * (self.hw(i) + 14.0));
                drop[i][q] = (self.s.y[i] as f64 - self.s.terr(a, b)) as f32;
            }
        }
        for q in 0..2 {
            let x = [-1.0, 1.0][q];
            let mut runs: Vec<[usize; 2]> = vec![];
            for i in (c + 40..f - 30).step_by(4) {
                if (drop[i][q] as f64) < 7.2 || (drop[i + 4][q] as f64) < 7.2 {
                    continue;
                }
                let rail = (i / 160) % 3 == 0 || self.s.real().is_some() && !snow && !self.alps();
                let end = |s: &Self, i: usize| (s.at(i as f64, x * (s.hw(i) + 1.75)), s.s.y[i] as f64 + 0.3);
                let (mut a, mut b) = (end(self, i), end(self, i + 4));
                let len = hypot2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
                if rail && x < 0.0 {
                    std::mem::swap(&mut a, &mut b);
                }
                let yaw = atan2(b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
                let before = self.s.items.len();
                self.prop(if rail { "guardrail" } else { "parapet_stone" }, a.0 .0, a.0 .1, yaw, Opt {
                    y: Some(a.1),
                    stretch: Some(len / 4.0),
                    tilt: atan2(b.1 - a.1, 4.0),
                    ghost: false,
                });
                if rail && self.s.items.len() > before {
                    match runs.last_mut() {
                        Some(r) if r[1] == i => r[1] = i + 4,
                        _ => runs.push([i, i + 4]),
                    }
                }
            }
            // The stages of the original keep their blunt ends.
            if self.s.real().is_some() {
                for r in runs {
                    self.rail_end(r[0], x, -1.0);
                    self.rail_end(r[1], x, 1.0);
                }
            }
        }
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
        let first = self.s.solids.len();
        self.prop("guardrail", a.0 .0, a.0 .1, yaw, Opt {
            y: Some(a.1), stretch: Some(len / 4.0), tilt: atan2(b.1 - a.1, len), ghost: false,
        });
        // What can be hit goes down with it.
        for s in &mut self.s.solids[first..] {
            s.y += (b.1 - a.1) * clamp(hypot2(s.x - a.0 .0, s.z - a.0 .1) / len, 0.0, 1.0);
        }
    }

    fn add_rock(&mut self, x: f64, y: f64, z: f64, r: f64, h: f64) {
        self.s.add_solid(Solid { x, y, z, r, h, mass: 0.0, kind: SolidKind::Rock, down: Cell::new(false) });
    }

    fn rock(&mut self, name: &'static str, x: f64, z: f64, scale: f64) {
        let def = &ROCKS[name];
        let h = self.h((x, z));
        let mut low = h;
        for k in 0..6 {
            let a = k as f64 * 1.05;
            low = low.min(self.h((x + cos(a) * def.r * scale * 0.85, z + sin(a) * def.r * scale * 0.85)));
        }
        let y = f64::min(h - def.h * scale * 0.16, low - 0.05);
        let yaw = self.rng.next() * 6.28;
        self.s.rocks.push(Rock { name, x, y, z, yaw, scale });
        if def.r * scale > 0.24 {
            self.add_rock(x, h - 0.3, z, def.r * scale * 0.82, def.h * scale * 0.8 + 0.25);
        }
    }

    fn rocks(&mut self) {
        let snow = self.s.is_snow();
        let e = self.s.n;
        const KINDS: [&str; 8] = [
            "boulder_a", "boulder_b", "boulder_c", "boulder_d", "boulder_d", "boulder_e", "boulder_e", "boulder_f",
        ];
        for g in (10..e - 10).step_by(7) {
            for p in [-1.0, 1.0] {
                if self.rng.next() >= if snow { 0.06 } else { 0.11 } {
                    continue;
                }
                let d = p * (self.hw(g) + 2.6 + self.rng.next() * self.rng.next() * 16.0);
                let name = KINDS[self.rng.index(8)];
                let (x, z) = self.at(g as f64, d);
                if self.road_dist(x, z) < self.hw(g) + 2.2 || self.clear.iter().any(|w| inside(w, x, z)) || self.s.on_side(x, z, 1.4) {
                    continue;
                }
                let scale = 0.7 + self.rng.next() * 0.8;
                self.rock(name, x, z, scale);
            }
        }
        let mut g = 20;
        while g < e - 20 {
            for p in [-1.0, 1.0] {
                let (x, z) = self.at(g as f64, p * (self.hw(g) + 6.2));
                let t = self.s.terr(x, z);
                let rise = t - self.s.y[g] as f64;
                if rise > if snow { 3.1 } else { 2.4 } && self.rng.next() < 0.5 {
                    let name = if self.rng.next() < 0.6 { "rock_face_a" } else { "rock_face_b" };
                    let scale = clamp(rise / 3.2, 0.7, 1.7);
                    if self.s.real().is_some() && (self.road_dist(x, z) < self.hw(g) + 1.5 * scale + 1.6 || self.s.on_side(x, z, 2.5)) {
                        continue;
                    }
                    let yaw = self.towards(g, x, z) + (self.rng.next() - 0.5) * 0.5;
                    self.s.rocks.push(Rock { name, x, y: t - rise * 0.5 - 1.4 * scale, z, yaw, scale });
                    self.add_rock(x, t - rise, z, 1.5 * scale, 3.0);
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
        let real = self.s.real();
        let (pines, birches) = if let Course::Real(r) = self.s.course { (r.pine, r.birch) } else { (0.33, 0.13) };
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
                let mut few = 1.0;
                if let Some(d) = real {
                    // Straight edges of the map data get a little uneven.
                    let (a, b) = (5.0 * gradient(x * 0.07, z * 0.07), 5.0 * gradient(x * 0.07 + 40.0, z * 0.07));
                    few = match d.cover(x + a, z + b) {
                        roads::Cover::Forest => 1.0,
                        roads::Cover::Open => 0.012,
                        roads::Cover::Scrub => 0.22,
                        roads::Cover::Lake => 0.0,
                    };
                    if snow && d.lake(x, z).is_some_and(|l| l.1 > 0.0) {
                        few = 0.0;
                    }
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
                    let pine = clamp01(pines + if real.is_some() { 0.0 } else { y * 0.018 } - 0.25 * mix);
                    let grown = if r < birch {
                        6 + rng.index(3)
                    } else if r < birch + pine {
                        3 + rng.index(3)
                    } else {
                        rng.index(3)
                    };
                    kind = if close && rng.next() < if verge { 0.3 } else { 0.15 } { 9 + rng.index(8) } else { grown };
                }
                let def = defs[kind];
                if edge < 99.0 && !def.sap && names[kind].contains("spruce") && edge < 3.6 {
                    continue;
                }
                if def.sap {
                    scale = 0.8 + 0.5 * rng.next();
                }
                let yaw = rng.next() * 6.283;
                let id = out.kind.len();
                out.data.push([x, y - 0.12 - slope * def.r * 2.0, z, scale, yaw].map(|v| v as f32));
                out.kind.push(kind as u8);
                if edge < 42.0 && def.h * scale > 2.2 {
                    self.s.add_solid(Solid {
                        x,
                        z,
                        y: y - 0.3,
                        r: f64::max(0.05, def.r * scale * if def.sap { 1.2 } else { 1.05 }),
                        h: def.h * scale,
                        mass: if def.sap { 6.0 + 22.0 * def.r * 10.0 * scale } else { 0.0 },
                        kind: SolidKind::Tree(id),
                        down: Cell::new(false),
                    });
                }
            }
        }
        self.s.trees = out;
    }
}

fn inside(w: &[f64; 3], x: f64, z: f64) -> bool {
    let (a, b) = (w[0] - x, w[1] - z);
    a * a + b * b < w[2] * w[2]
}
