//! Buildings of a country: their sizes and what of them can be hit. `render::homes` gives them their looks.
use crate::data::PropDef;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
pub enum Country {
    Estonia,
    Finland,
    Sweden,
    France,
    Spain,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Body {
    /// Closed on all sides.
    Block,
    /// Walls only, one can fall in: from behind along both sides, and in front too.
    Walls(bool),
    Round,
    /// Gives way: its mass in kg.
    Light(f64),
    /// Nothing to hit.
    Open,
}
/// Lies along x; its front looks along z.
pub struct Home {
    pub name: &'static str,
    /// Half its length and half its width, without the roof's edges.
    pub half: [f64; 2],
    pub high: f64,
    pub body: Body,
}
const fn home(name: &'static str, a: f64, b: f64, high: f64, body: Body) -> Home {
    Home { name, half: [a, b], high, body }
}
use Body::*;
pub static HOMES: [Home; 75] = [
    home("house_ee_yellow", 5.2, 3.7, 6.6, Block),
    home("house_ee_green", 5.8, 4.0, 6.9, Block),
    home("house_ee_brown", 4.7, 3.6, 6.4, Block),
    home("house_ee_grey", 5.0, 3.5, 6.2, Block),
    home("house_ee_brick", 4.8, 4.5, 8.4, Block),
    home("house_ee_log", 5.4, 3.3, 5.9, Block),
    home("farmhouse_ee_reed", 9.6, 4.4, 7.6, Block),
    home("farmhouse_ee_tin", 9.0, 4.0, 6.9, Block),
    home("barn_ee_stone", 9.0, 4.8, 7.6, Block),
    home("barn_ee_plank", 6.5, 4.0, 6.4, Block),
    home("barn_ee_brick", 14.0, 5.6, 6.6, Block),
    home("shed_ee_plank", 2.7, 1.9, 3.3, Block),
    home("shed_ee_granary", 4.0, 2.6, 4.6, Block),
    home("shed_ee_sauna", 3.1, 2.2, 3.9, Block),
    home("greenhouse_ee", 3.4, 1.5, 2.2, Block),
    home("ruin_stone_ee", 6.4, 4.1, 4.6, Walls(true)),
    home("bus_stop_ee", 1.9, 0.9, 2.5, Walls(false)),
    home("well_shed_ee", 0.7, 0.7, 2.3, Round),
    home("well_pole_ee", 0.7, 0.7, 6.5, Round),
    home("wood_pile_ee", 1.5, 0.35, 1.3, Block),
    // Finland.
    home("house_fi_red", 5.6, 3.7, 6.3, Block),
    home("house_fi_yellow", 5.6, 3.9, 6.9, Block),
    home("house_fi_white", 4.6, 3.9, 8.2, Block),
    home("house_fi_pale", 4.6, 3.9, 8.2, Block),
    home("house_fi_long", 9.0, 4.0, 6.9, Block),
    home("house_fi_brick", 7.6, 4.2, 4.6, Block),
    home("barn_fi_large", 10.5, 5.4, 9.0, Block),
    home("barn_fi_hay", 3.6, 2.8, 4.4, Block),
    home("shed_fi_red", 3.0, 2.2, 3.7, Block),
    home("shed_fi_granary", 3.6, 2.5, 4.9, Block),
    home("sauna_shed_fi", 3.4, 2.4, 3.9, Block),
    home("jetty_fi", 0.75, 4.0, 0.9, Open),
    home("boat_fi", 2.2, 0.7, 0.75, Light(90.0)),
    home("mail_fi", 1.0, 0.2, 1.4, Light(24.0)),
    home("milk_stand_fi", 0.95, 0.6, 1.5, Block),
    home("flag_pole_fi", 0.1, 0.1, 9.0, Round),
    // Sweden, in winter: snow lies on all of them.
    home("house_se_red", 5.2, 3.7, 6.7, Block),
    home("house_se_small", 4.2, 3.2, 5.7, Block),
    home("house_se_yellow", 5.7, 4.0, 7.2, Block),
    home("house_se_white", 4.7, 4.1, 7.6, Block),
    home("house_se_farm", 7.4, 3.6, 8.6, Block),
    home("house_se_low", 7.4, 4.2, 4.7, Block),
    home("barn_se_large", 11.0, 5.4, 9.0, Block),
    home("barn_se_grey", 5.4, 3.5, 5.8, Block),
    home("shed_se_red", 3.0, 2.1, 3.7, Block),
    home("shed_se_store", 2.5, 2.1, 4.8, Block),
    home("shed_se_forest", 2.6, 1.7, 3.1, Block),
    home("ark_se", 1.1, 0.8, 1.8, Light(160.0)),
    home("tower_se_hunt", 0.8, 0.8, 5.0, Round),
    home("mail_se", 1.0, 0.2, 1.4, Light(24.0)),
    home("wood_pile_se", 1.5, 0.35, 1.3, Block),
    home("snow_pile_se", 2.2, 1.5, 1.3, Block),
    // The mountains behind Monte Carlo.
    home("house_mc_stone", 5.0, 4.1, 7.8, Block),
    home("house_mc_ochre", 5.3, 4.5, 8.6, Block),
    home("house_mc_rose", 4.6, 4.3, 8.4, Block),
    home("house_mc_tall", 4.0, 4.4, 11.4, Block),
    home("house_mc_small", 4.1, 3.4, 5.2, Block),
    home("house_mc_hotel", 9.0, 5.6, 13.2, Block),
    home("house_mc_chapel", 2.7, 4.2, 6.4, Block),
    home("barn_mc_stone", 4.2, 3.0, 4.9, Block),
    home("shed_mc_stone", 2.3, 1.9, 3.2, Block),
    home("bunker_mc", 3.4, 2.8, 2.6, Block),
    home("fountain_mc", 1.2, 0.55, 1.5, Block),
    home("wall_mc_stone", 1.5, 0.28, 1.0, Block),
    home("km_stone_mc", 0.2, 0.2, 0.75, Light(90.0)),
    // Sides of a bridge: over the water, and where it rests on the bank.
    home("bridge_side", 1.0, 0.34, 1.1, Block),
    home("bridge_end", 1.0, 0.34, 1.1, Block),
    // Spain: white houses with flat roofs, and what is left of trees.
    home("house_es_white", 5.0, 4.0, 3.7, Block),
    home("house_es_two", 5.2, 4.2, 6.3, Block),
    home("farmhouse_es", 8.5, 3.4, 4.9, Block),
    home("ruin_stone_es", 5.5, 3.6, 3.6, Walls(true)),
    home("shed_es", 2.4, 1.9, 2.6, Block),
    home("trunk_es_a", 0.17, 0.17, 4.4, Round),
    home("trunk_es_b", 0.2, 0.2, 3.2, Round),
    home("trunk_es_low", 1.7, 0.2, 0.6, Light(160.0)),
];
pub fn find(name: &str) -> Option<&'static Home> {
    HOMES.iter().find(|h| h.name == name)
}

/// What of a building can be hit: posts in a row, as with every other thing beside the road.
pub fn solid(name: &str) -> Option<&'static PropDef> {
    static ALL: LazyLock<Vec<PropDef>> = LazyLock::new(|| HOMES.iter().map(Home::posts).collect());
    HOMES.iter().position(|h| h.name == name).map(|i| &ALL[i])
}
impl Home {
    fn posts(&self) -> PropDef {
        let [a, b] = self.half;
        let mut s = vec![];
        let mut row = |from: [f64; 2], to: [f64; 2], r: f64, step: f64| {
            let n = ((to[0] - from[0]).hypot(to[1] - from[1]) / step).ceil().max(1.0);
            for i in 0..=n as usize {
                let t = i as f64 / n;
                s.push([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t, r]);
            }
        };
        let mut m = 0.0;
        match self.body {
            Open => {}
            Light(kg) => {
                m = kg;
                row([b - a, 0.0], [a - b, 0.0], b, b * 1.5);
            }
            Round => row([0.0; 2], [0.0; 2], a, 9.0),
            Block => {
                row([b - a, 0.0], [a - b, 0.0], b, b * 0.8);
                // The corners.
                let r = 0.5f64.min(b / 2.0);
                for (x, z) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    row([x * (a - r), z * (b - r)], [x * (a - b * 0.45).max(0.0), z * (b - r)], r, r * 1.6);
                }
            }
            Walls(front) => {
                let r: f64 = if a > 3.0 { 0.35 } else { 0.14 };
                let (p, q) = (a - r, b - r);
                row([-p, -q], [p, -q], r, r * 1.7);
                for x in [-p, p] {
                    row([x, -q], [x, q], r, r * 1.7);
                }
                if front {
                    row([-p, q], [-1.1, q], r, r * 1.7);
                    row([1.1, q], [p, q], r, r * 1.7);
                }
            }
        }
        // Row ends that meet are there once.
        s.dedup_by(|a, b| a == b);
        PropDef { m, hold: 0.0, h: self.high * 0.8, s }
    }
}
