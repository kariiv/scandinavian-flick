//! Farms and what belongs to them, country by country.
use super::*;

impl Placer<'_> {
    /// Whether something stands here already, or closer than `gap`.
    pub(super) fn in_building(&self, x: f64, z: f64, gap: f64) -> bool {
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
                || g.s >= 0.0 && g.d.abs() < self.hw(g.s as usize) + 1.0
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
        let y = if small { low + (high - low) * 0.4 } else { f64::min(high + 0.05, low + if home.name.contains("_mc") || home.name.contains("_es") { 2.9 } else { 1.3 }) };
        self.prop(home.name, x, z, yaw, Opt { y: Some(y), ..Opt::default() });
        let n = (a / b).ceil().max(1.0);
        for i in 0..n as usize {
            let (u, v) = at(((i as f64 + 0.5) / n * 2.0 - 1.0) * a, 0.0);
            self.clear.push([u, v, hypot2(a / n, b) + if small { 0.6 } else { 1.6 }]);
        }
        true
    }
    /// Which way a building's front looks: along its walls on the map, on the side of the road.
    fn front(&self, o: &roads::Home) -> f64 {
        let yaw = o.yaw + PI / 2.0;
        let g = self.s.ground(o.x, o.z).s.max(0.0) as usize;
        if cos(self.towards(g, o.x, o.z) - yaw) < 0.0 { yaw + PI } else { yaw }
    }
    /// Puts a building where the map has it. The road of the game is wider than the real one:
    /// houses right beside it step back a little. Says where it stands.
    fn beside(&mut self, home: &'static homes::Home, o: &roads::Home, yaw: f64, gap: f64) -> Option<(f64, f64)> {
        let g = self.s.ground(o.x, o.z);
        let to = self.towards(g.s.max(0.0) as usize, o.x, o.z);
        (0..6)
            .map(|k| (o.x - sin(to) * k as f64 * 0.9, o.z - cos(to) * k as f64 * 0.9))
            .find(|p| self.build(home, p.0, p.1, yaw, gap))
    }
    /// Where lanes leave the road: station, rank, half their width and the side.
    fn lanes(&self) -> Vec<(f64, u8, f64, f64)> {
        let side = |q: &roads::Side| {
            let p = q.line.get(4)?;
            Some((q.s as f64, q.rank, q.hw, self.s.ground(p[0], p[1]).d.signum()))
        };
        self.s.sides.iter().filter_map(side).collect()
    }
    /// Something small at the edge of the road, which it looks at.
    fn at_lane(&mut self, name: &str, g: f64, side: f64, gap: f64) -> bool {
        let home = homes::find(name).unwrap();
        let d = side * (self.hw(self.station(g)) + gap + 0.1 + home.half[1]);
        if !self.standable(g, d) {
            return false;
        }
        let (x, z) = self.at(g, d);
        let yaw = self.towards(self.station(g), x, z);
        self.build(home, x, z, yaw, gap)
    }
    /// A piece of dry wall at the foot of a slope, however steep.
    fn dry_wall(&mut self, g: f64, side: f64) -> bool {
        let i = self.station(g);
        let d = side * (self.hw(i) + 2.6);
        let (x, z) = self.at(g, d);
        let b = self.s.ground(x, z);
        if (b.d.abs() - d.abs()).abs() > 0.5 || (b.h - self.s.y[i] as f64).abs() > 1.6 || self.s.on_side(x, z, 2.0) {
            return false;
        }
        self.build(homes::find("wall_mc_stone").unwrap(), x, z, self.towards(i, x, z), 1.2)
    }
    /// Rails along the decks of bridges.
    pub(super) fn bridges(&mut self) {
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
    /// The few houses of the desert, and dead trees.
    pub(super) fn spain(&mut self, d: &roads::Data) {
        let (c, f) = (self.s.start_s, self.s.finish_s);
        self.before = self.clear.len();
        let mut rng = Rng::new(9900 + d.homes.len() as u32);
        let mut order: Vec<usize> = (0..d.homes.len()).collect();
        order.sort_by(|a, b| d.homes[*b].area.total_cmp(&d.homes[*a].area));
        for o in order.iter().map(|i| &d.homes[*i]) {
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            let r = [rng.next(), rng.next()];
            if near(c) || near(f) {
                continue;
            }
            let pick = |l: &[&'static str]| l[((r[0] * l.len() as f64) as usize).min(l.len() - 1)];
            let name = match () {
                _ if o.kind == roads::Use::Ruin || o.area > 40.0 && r[1] < 0.15 => "ruin_stone_es",
                _ if o.area < 45.0 => "shed_es",
                _ if o.area > 170.0 => pick(&["farmhouse_es", "farmhouse_es", "house_es_two"]),
                _ => pick(&["house_es_white", "house_es_two", "house_es_white", "ruin_stone_es"]),
            };
            let yaw = self.front(o);
            if self.beside(homes::find(name).unwrap(), o, yaw, 2.5).is_none() {
                self.beside(homes::find("shed_es").unwrap(), o, yaw, 2.5);
            }
        }
        let mut g = c as f64 + 60.0;
        while g < f as f64 - 60.0 {
            let r: [f64; 5] = std::array::from_fn(|_| rng.next());
            let side = if r[0] < 0.5 { 1.0 } else { -1.0 };
            let at = side * (self.hw(self.station(g)) + 3.0 + 24.0 * r[1] * r[1]);
            let (x, z) = self.at(g, at);
            let name = ["trunk_es_a", "trunk_es_b", "trunk_es_low"][(r[2] * 2.99) as usize];
            let long = if name.ends_with("low") { 1.7 } else { 0.2 };
            if self.standable(g, at) && self.road_dist(x, z) > self.hw(self.station(g)) + 1.2 + long {
                self.build(homes::find(name).unwrap(), x, z, r[3] * 6.28, 1.0);
            }
            g += 22.0 + 50.0 * r[4];
        }
    }
    /// The farms of Estonia, where the map has buildings.
    pub(super) fn estonia(&mut self, d: &roads::Data) {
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
            let yaw = self.front(o);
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

    /// Finland: farms where the map has buildings, saunas by the lakes, hay barns in the fields, mailboxes at the lanes.
    pub(super) fn finland(&mut self, d: &roads::Data) {
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let get = |n: &str| homes::find(n).unwrap();
        self.before = self.clear.len();
        let mut rng = Rng::new(9300 + d.homes.len() as u32);
        let wet = |x: f64, z: f64| d.lake(x, z).is_some_and(|l| l.1 > 0.5);
        // One yellow house stands where the cars fly past it.
        let jumps: Vec<f64> = self.s.feats.iter().filter(|q| matches!(q.kind, FeatKind::Jump)).map(|q| q.i as f64).collect();
        let yellow = (0..d.homes.len())
            .filter(|i| (62.0..170.0).contains(&d.homes[*i].area))
            .filter_map(|i| {
                let g = self.s.ground(d.homes[i].x, d.homes[i].z);
                let near = g.s > 0.0 && g.d.abs() < 40.0 && g.s > c as f64 + 60.0 && g.s < f as f64 - 60.0;
                near.then(|| (i, jumps.iter().map(|j| (j - g.s).abs()).fold(f64::MAX, f64::min)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|q| q.0);
        let mut order: Vec<usize> = (0..d.homes.len()).collect();
        order.sort_by(|a, b| d.homes[*b].area.total_cmp(&d.homes[*a].area));
        for i in order {
            let o = &d.homes[i];
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            let r = [rng.next(), rng.next(), rng.next(), rng.next()];
            if near(c) || near(f) {
                continue;
            }
            let slim = o.long.map_or(1.4, |l| l * l / o.area);
            let pick = |l: &[&'static str]| l[((r[0] * l.len() as f64) as usize).min(l.len() - 1)];
            let shore = (0..8).any(|k| wet(o.x + 38.0 * cos(k as f64 * PI / 4.0), o.z + 38.0 * sin(k as f64 * PI / 4.0)));
            let name = match () {
                _ if Some(i) == yellow => "house_fi_yellow",
                _ if o.area < 70.0 && shore => "sauna_shed_fi",
                _ if o.area < 34.0 => "shed_fi_red",
                _ if o.area < 62.0 => pick(&["shed_fi_granary", "shed_fi_red", "sauna_shed_fi", "shed_fi_granary"]),
                _ if o.area > 270.0 => "barn_fi_large",
                _ if o.area > 165.0 && slim > 1.5 => pick(&["barn_fi_large", "house_fi_long", "house_fi_brick"]),
                _ if o.area > 165.0 => pick(&["barn_fi_large", "house_fi_long"]),
                _ if slim > 1.7 => pick(&["house_fi_brick", "house_fi_red", "house_fi_yellow"]),
                _ => pick(&["house_fi_white", "house_fi_red", "house_fi_yellow", "house_fi_pale", "house_fi_white", "house_fi_red"]),
            };
            let (yaw, home) = (self.front(o), get(name));
            let Some((x, z)) = self.beside(home, o, yaw, 1.8)
            else {
                let _ = home.half[0] > 4.0 && self.build(get("shed_fi_red"), o.x, o.z, yaw, 1.8);
                continue;
            };
            if !name.starts_with("house") {
                continue;
            }
            let [a, b] = home.half;
            let at = |p: f64, q: f64| (x + p * cos(yaw) + q * sin(yaw), z - p * sin(yaw) + q * cos(yaw));
            if r[2] < 0.75 {
                for (p, q) in [(a * 0.9, b + 4.5), (-a * 0.9, b + 4.5), (a + 4.0, 0.0), (-a - 4.0, 0.0)] {
                    let (x, z) = at(p, q);
                    if self.build(get("flag_pole_fi"), x, z, yaw, 2.6) {
                        break;
                    }
                }
            }
            if r[1] < 0.5 {
                let side = if r[3] < 0.5 { 1.0 } else { -1.0 };
                let (x, z) = at(side * (a + 0.95), -0.8);
                self.build(get("wood_pile_ee"), x, z, yaw + side * PI / 2.0, 1.6);
            }
        }
        // A sauna where a lake comes near the road, with a jetty and a boat.
        let mut last = [-1e9; 2];
        let mut g = c as f64 + 80.0;
        while g < f as f64 - 80.0 {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let hw = self.hw(self.station(g));
                let Some(t) = (6..38).map(|t| t as f64 * 2.0).find(|t| {
                    let p = self.at(g, side * (hw + t));
                    wet(p.0, p.1)
                }) else {
                    continue;
                };
                if g - last[k] < 420.0 || t < 18.0 {
                    continue;
                }
                let (s, w) = (self.at(g, side * (hw + t - 9.5)), self.at(g, side * (hw + t)));
                let yaw = atan2(w.0 - s.0, w.1 - s.1);
                let out = |p: f64, q: f64| (w.0 + p * cos(yaw) + q * sin(yaw), w.1 - p * sin(yaw) + q * cos(yaw));
                // Water under the outer half of the jetty.
                let level = self.s.water_at(w.0, w.1);
                let deep = [2.0, 3.5, 5.0, 6.5].iter().all(|q| {
                    let (x, z) = out(0.0, *q);
                    wet(x, z) && self.s.terr(x, z) < level - 0.1
                });
                if !deep {
                    continue;
                }
                // Not across another bend of the road.
                if self.road_dist(w.0, w.1) < t - 4.0 || !self.build(get("sauna_shed_fi"), s.0, s.1, yaw, 3.0) {
                    continue;
                }
                last[k] = g;
                let (x, z) = out(0.0, 1.6);
                let y = level + 0.35;
                self.prop("jetty_fi", x, z, yaw, Opt { y: Some(y), ..Opt::default() });
                let (x, z) = out(if rng.next() < 0.5 { 4.0 } else { -4.0 }, -3.4);
                self.build(get("boat_fi"), x, z, yaw + PI / 2.0 + (rng.next() - 0.5) * 0.7, 3.0);
            }
            g += 20.0;
        }
        // Old hay barns out in the fields, and this summer's bales.
        let open = |x: f64, z: f64| d.cover(x, z) == roads::Cover::Open;
        let (mut barn, mut bales) = ([-1e9; 2], [-1e9; 2]);
        let mut g = c as f64 + 70.0;
        while g < f as f64 - 70.0 {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let r = [rng.next(), rng.next(), rng.next(), rng.next()];
                let hw = self.hw(self.station(g));
                let (x, z) = self.at(g, side * (hw + 13.0 + r[0] * 22.0));
                if ![(0.0, 0.0), (7.0, 0.0), (-7.0, 0.0), (0.0, 7.0), (0.0, -7.0)].iter().all(|q| open(x + q.0, z + q.1)) {
                    continue;
                }
                if g - barn[k] > 380.0 && r[1] < 0.5 {
                    let yaw = self.yaw(g, false) + (r[2] - 0.5) * 1.6 + if side > 0.0 { -PI / 2.0 } else { PI / 2.0 };
                    if self.build(get("barn_fi_hay"), x, z, yaw, 6.0) {
                        barn[k] = g;
                    }
                } else if g - bales[k] > 300.0 && r[1] > 0.6 {
                    bales[k] = g;
                    let name = if r[2] < 0.6 { "bale_wrapped" } else { "bale_round" };
                    for i in 0..5 + (r[3] * 5.0) as usize {
                        let (x, z) = (x + (rng.next() - 0.5) * 34.0, z + (rng.next() - 0.5) * 34.0);
                        let yaw = rng.next() * 6.28;
                        if i < 12 && open(x, z) && self.road_dist(x, z) > hw + 7.0 && !self.in_building(x, z, 1.5) && !self.s.on_side(x, z, 1.5) {
                            self.prop(name, x, z, yaw, Opt::default());
                            self.clear.push([x, z, 1.4]);
                        }
                    }
                }
            }
            g += 30.0;
        }
        // Mailboxes where a lane begins, and stands from which the milk was once fetched.
        let lanes = self.lanes();
        let mut milk = -1e9;
        for (s, rank, half, side) in lanes {
            if s < c as f64 + 60.0 || s > f as f64 - 60.0 {
                continue;
            }
            if rank <= 3 {
                let _ = [half + 2.6, -half - 2.6, half + 4.5, -half - 4.5].iter().any(|k| self.at_lane("mail_fi", s + k, side, 1.0));
            }
            if rank <= 3 && s - milk > 1500.0 && [half + 7.0, -half - 7.0].iter().any(|k| self.at_lane("milk_stand_fi", s + k, side, 1.6)) {
                milk = s;
            }
        }
    }

    /// Sweden in winter: red farms where the map has buildings; in the forest huts, hunting towers and shelters on the ice.
    pub(super) fn sweden(&mut self, d: &roads::Data) {
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let (from, to) = (c as f64 + 80.0, f as f64 - 80.0);
        let get = |n: &str| homes::find(n).unwrap();
        self.before = self.clear.len();
        let mut rng = Rng::new(9500 + self.s.n as u32);
        let mut order: Vec<&roads::Home> = d.homes.iter().collect();
        order.sort_by(|a, b| b.area.total_cmp(&a.area));
        for o in order {
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            let r = [rng.next(), rng.next(), rng.next()];
            if near(c) || near(f) {
                continue;
            }
            let slim = o.long.map_or(1.4, |l| l * l / o.area);
            let pick = |l: &[&'static str]| l[((r[0] * l.len() as f64) as usize).min(l.len() - 1)];
            let name = match () {
                _ if o.area < 46.0 => pick(&["shed_se_red", "shed_se_store", "shed_se_red"]),
                _ if o.area < 64.0 => pick(&["house_se_small", "barn_se_grey", "shed_se_store", "house_se_small"]),
                _ if o.area > 210.0 => "barn_se_large",
                _ if o.area > 125.0 && slim > 2.2 => pick(&["house_se_farm", "barn_se_large"]),
                _ if o.area > 125.0 => pick(&["house_se_farm", "house_se_low", "house_se_yellow"]),
                _ if slim > 1.9 => pick(&["house_se_low", "barn_se_grey", "house_se_red"]),
                _ => pick(&["house_se_red", "house_se_yellow", "house_se_red", "house_se_white", "house_se_small", "house_se_red"]),
            };
            let (yaw, home) = (self.front(o), get(name));
            let Some((x, z)) = self.beside(home, o, yaw, 2.6) else {
                let _ = home.half[0] > 4.0 && self.build(get("shed_se_red"), o.x, o.z, yaw, 2.6);
                continue;
            };
            if name.starts_with("house") && r[1] < 0.6 {
                let side = if r[2] < 0.5 { 1.0 } else { -1.0 };
                let (p, q) = (side * (home.half[0] + 0.95), -0.8);
                let (x, z) = (x + p * cos(yaw) + q * sin(yaw), z - p * sin(yaw) + q * cos(yaw));
                self.build(get("wood_pile_se"), x, z, yaw + side * PI / 2.0, 2.2);
            }
        }
        // What the plough left where lanes begin, and mailboxes.
        for (s, rank, half, side) in self.lanes() {
            if s < from || s > to {
                continue;
            }
            if rank <= 3 {
                let _ = [half + 2.8, -half - 2.8, half + 4.6, -half - 4.6].iter().any(|k| self.at_lane("mail_se", s + k, side, 1.3));
            }
            let k = if rng.next() < 0.5 { 1.0 } else { -1.0 };
            let _ = [k * (half + 5.4), -k * (half + 5.4), k * (half + 8.0)].iter().any(|k| self.at_lane("snow_pile_se", s + k, side, 2.0));
        }
        // Shelters for fishing on the frozen lakes.
        let ice = |x: f64, z: f64| [(0.0, 0.0), (4.0, 0.0), (-4.0, 0.0), (0.0, 4.0), (0.0, -4.0)].iter().all(|q| d.lake(x + q.0, z + q.1).is_some_and(|l| l.1 > 0.9));
        let open = |x: f64, z: f64| d.cover(x, z) == roads::Cover::Open;
        let (mut fish, mut tower, mut hut) = ([-1e9; 2], -1e9, from - 1300.0);
        let mut g = from;
        while g < to {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let r = [rng.next(), rng.next(), rng.next(), rng.next()];
                let hw = self.hw(self.station(g));
                if g - fish[k] > 260.0 {
                    if let Some((x, z)) = (4..30).map(|t| self.at(g, side * (hw + t as f64 * 2.5))).find(|p| ice(p.0, p.1)) {
                        for i in 0..1 + (r[0] * 2.6) as usize {
                            let (u, v) = (x + (rng.next() - 0.5) * 30.0 * i as f64, z + (rng.next() - 0.5) * 30.0 * i as f64);
                            if ice(u, v) && self.build(get("ark_se"), u, v, rng.next() * 6.28, 5.0) {
                                fish[k] = g;
                            }
                        }
                    }
                }
                // A tower looks over a field, or where there is none along the road.
                let (x, z) = self.at(g, side * (hw + 9.0 + r[1] * 14.0));
                let far = if open(x, z) { 1000.0 } else { 1900.0 };
                if g - tower > far && r[2] < 0.5 && !ice(x, z) && self.standable(g, side * (hw + 9.0 + r[1] * 14.0)) {
                    let yaw = self.towards(self.station(g), x, z) + (r[3] - 0.5) * 1.2;
                    if self.build(get("tower_se_hunt"), x, z, yaw, 5.0) {
                        tower = g;
                    }
                }
                // Huts of the foresters, far from any farm.
                let at = hw + 7.5 + r[3] * 7.0;
                let (x, z) = self.at(g, side * at);
                let lonely = !d.homes.iter().any(|h| hypot2(h.x - x, h.z - z) < 260.0);
                if g - hut > 1900.0 && lonely && !ice(x, z) && self.standable(g, side * at) {
                    let yaw = self.towards(self.station(g), x, z) + (r[0] - 0.5) * 0.8;
                    if self.build(get("shed_se_forest"), x, z, yaw, 4.0) {
                        hut = g;
                        let (x, z) = (x + 3.6 * cos(yaw), z - 3.6 * sin(yaw));
                        self.build(get("wood_pile_se"), x, z, yaw + PI / 2.0, 3.0);
                    }
                }
            }
            g += 24.0;
        }
    }

    /// The mountains of the Monte Carlo rally: villages of stone and plaster, hotels at the pass, a chapel,
    /// dry walls along the fields and a white stone for each kilometre.
    pub(super) fn france(&mut self, d: &roads::Data) {
        let (c, f) = (self.s.start_s, self.s.finish_s);
        let (from, to) = (c as f64 + 80.0, f as f64 - 80.0);
        let get = |n: &str| homes::find(n).unwrap();
        self.before = self.clear.len();
        let mut rng = Rng::new(9700 + d.homes.len() as u32);
        let mut order: Vec<usize> = (0..d.homes.len()).collect();
        order.sort_by(|a, b| d.homes[*b].area.total_cmp(&d.homes[*a].area));
        // How many others stand around each.
        let crowd = |o: &roads::Home| d.homes.iter().filter(|q| hypot2(q.x - o.x, q.z - o.z) < 70.0).count() - 1;
        // The chapel: a small one near the road, as much alone as can be.
        let chapel = (0..d.homes.len())
            .filter(|i| {
                let g = self.s.ground(d.homes[*i].x, d.homes[*i].z);
                (24.0..100.0).contains(&d.homes[*i].area) && g.d.abs() < 45.0 && g.s > from && g.s < to
            })
            .min_by_key(|i| crowd(&d.homes[*i]));
        let mut water: Vec<(f64, f64)> = vec![];
        for i in order {
            let o = &d.homes[i];
            let near = |s: usize| hypot2(o.x - self.s.x[s] as f64, o.z - self.s.z[s] as f64) < 46.0;
            let r = [rng.next(), rng.next(), rng.next()];
            if near(c) || near(f) {
                continue;
            }
            let many = crowd(o);
            let pick = |l: &[&'static str]| l[((r[0] * l.len() as f64) as usize).min(l.len() - 1)];
            let name = match () {
                _ if Some(i) == chapel => "house_mc_chapel",
                _ if o.area < 26.0 => "shed_mc_stone",
                _ if o.area < 46.0 => pick(&["barn_mc_stone", "shed_mc_stone", "house_mc_small"]),
                _ if o.area > 205.0 => pick(&["house_mc_hotel", "house_mc_hotel", "house_mc_ochre"]),
                _ if many > 5 => pick(&["house_mc_tall", "house_mc_rose", "house_mc_ochre", "house_mc_stone", "house_mc_tall"]),
                _ if o.area < 70.0 => pick(&["house_mc_small", "house_mc_stone", "barn_mc_stone"]),
                _ => pick(&["house_mc_stone", "house_mc_ochre", "house_mc_rose", "house_mc_small"]),
            };
            let (yaw, home) = (self.front(o), get(name));
            let Some((x, z)) = self.beside(home, o, yaw, 2.5) else {
                // The roads are close to each other here: something smaller.
                let _ = ["house_mc_small", "barn_mc_stone", "shed_mc_stone"]
                    .iter()
                    .filter(|n| get(n).half[0] < home.half[0])
                    .any(|n| self.beside(get(n), o, yaw, 2.5).is_some());
                continue;
            };
            if many > 2 && r[1] < 0.5 && !water.iter().any(|w| hypot2(w.0 - x, w.1 - z) < 160.0) {
                let q = home.half[1] + 2.2;
                let (x, z) = (x + q * sin(yaw), z + q * cos(yaw));
                if self.build(get("fountain_mc"), x, z, yaw, 1.6) {
                    water.push((x, z));
                }
            }
        }
        // Forts from before the war look down on the pass.
        let mut fort = from + 300.0;
        let mut g = from;
        while g < to {
            let r = [rng.next(), rng.next()];
            let side = if r[0] < 0.5 { 1.0 } else { -1.0 };
            let at = side * (self.hw(self.station(g)) + 7.0 + r[1] * 6.0);
            if g > fort && self.standable(g, at) {
                let (x, z) = self.at(g, at);
                let yaw = self.towards(self.station(g), x, z);
                if self.build(get("bunker_mc"), x, z, yaw, 3.0) {
                    fort = g + 4200.0;
                }
            }
            g += 40.0;
        }
        // Dry walls along the foot of the terraces.
        let open = |x: f64, z: f64| d.cover(x, z) != roads::Cover::Forest;
        for side in [1.0, -1.0] {
            let mut g = from;
            while g < to {
                let hw = self.hw(self.station(g));
                let (p, q) = (self.at(g, side * (hw + 3.0)), self.at(g, side * (hw + 9.0)));
                // In the forest only where it is steep, left over from old fields.
                let (often, rise) = if open(q.0, q.1) { (0.45, 0.5) } else { (0.12, 1.6) };
                if rng.next() < often && self.s.terr(q.0, q.1) > self.s.terr(p.0, p.1) + rise {
                    for _ in 0..8 + (rng.next() * 14.0) as usize {
                        if g > to || !self.dry_wall(g, side) {
                            break;
                        }
                        // Pieces lie end to end, closer on the inside of a bend.
                        let (a, b) = (self.at(g, side * (hw + 2.5)), self.at(g + 1.0, side * (hw + 2.5)));
                        g += 3.65 / clamp(hypot2(a.0 - b.0, a.1 - b.1), 0.6, 1.6);
                        g = g.ceil();
                    }
                }
                g += 30.0;
            }
        }
        let mut g = c as f64 + 1000.0;
        while g < to {
            let _ = [0.0, 3.0, -3.0, 6.0].iter().any(|k| self.at_lane("km_stone_mc", g + k, 1.0, 1.0));
            g += 1000.0;
        }
    }
}
