//! Buildings and what stands beside them. Each is a folder in `assets/buildings`: `home.json` says how large it is
//! and what of it can be hit, `body.model` is its shape. Pictures of what they are made of are in `assets/surfaces`.
use crate::asset::Asset;
use crate::data::PropDef;
use crate::render::glb::Model;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, OnceLock, RwLock};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Home {
    #[serde(skip)]
    pub name: &'static str,
    /// Half its length and half its width, without the roof's edges.
    pub half: [f64; 2],
    pub high: f64,
    pub body: Body,
    /// What of it can be hit: posts in a row, as with every other thing beside the road.
    #[serde(skip)]
    pub solid: Option<PropDef>,
    /// Another player's road that it came with, or 0.
    #[serde(skip)]
    pub lender: u64,
    /// Where its files are: in its own folder, or in the bundle of that road.
    #[serde(skip)]
    asset: Option<&'static Asset>,
    #[serde(skip)]
    sum: OnceLock<u64>,
}
use Body::*;

pub const FILES: [&str; 2] = ["home.json", "body.model"];
/// The names that a building's files and its surfaces have in the bundle of a road.
pub fn packed(id: &str, file: &str) -> String {
    format!("homes/{id}/{file}")
}
pub fn packed_surface(name: &str, end: &str) -> String {
    format!("surfaces/{name}{end}.webp")
}

pub static HOMES: LazyLock<IndexMap<&'static str, &'static Home>> = LazyLock::new(|| {
    let all = crate::asset::all("assets/buildings".as_ref(), |a| Home::new(a, &a.id, 0));
    all.into_iter().map(|h| (h.name, h)).collect()
});
static LENT: RwLock<Vec<&'static Home>> = RwLock::new(vec![]);

pub fn find(name: &str) -> Option<&'static Home> {
    HOMES.get(name).copied().or_else(|| LENT.read().unwrap().iter().copied().find(|h| h.name == name))
}

impl Home {
    fn new(asset: &'static Asset, id: &str, lender: u64) -> Result<&'static Home, String> {
        let file = |f: &str| if lender == 0 { f.to_string() } else { packed(id, f) };
        asset.needs(&[&file(FILES[0]), &file(FILES[1])])?;
        let mut h: Home = asset.json(&file(FILES[0]))?;
        let near = |v: f64, a: f64, b: f64| (a..=b).contains(&v);
        if !h.half.iter().all(|v| near(*v, 0.05, 60.0)) || !near(h.high, 0.1, 100.0) || matches!(h.body, Light(m) if !near(m, 1.0, 1e5)) {
            return Err(format!("{id}: odd sizes"));
        }
        h.name = if lender == 0 { &asset.id } else { crate::asset::lent_name(id, lender).leak() };
        (h.solid, h.lender, h.asset) = (Some(h.posts()), lender, Some(asset));
        Ok(Box::leak(Box::new(h)))
    }
    fn file(&self, f: &str) -> String {
        if self.lender == 0 { f.into() } else { packed(crate::asset::source(self.name), f) }
    }
    fn read(&self, f: &str) -> Vec<u8> {
        self.asset.unwrap().read(&self.file(f)).unwrap_or_else(|e| panic!("{}: {e}", self.name))
    }
    pub fn model(&self) -> Model {
        Model::read(&self.read(FILES[1]))
    }
    /// A picture of what it is made of; with `_n` its bumps.
    pub fn surface(&self, name: &str, end: &str) -> Vec<u8> {
        let file = format!("assets/surfaces/{name}{end}.webp");
        let got = if self.lender == 0 { std::fs::read(&file).map_err(|e| e.to_string()) } else { self.asset.unwrap().read(&packed_surface(name, end)) };
        got.unwrap_or_else(|e| panic!("{file}: {e}"))
    }
    /// Names of its surfaces.
    pub fn surfaces(&self) -> Vec<String> {
        crate::render::glb::surfaces(&self.read(FILES[1]))
    }
    /// Two with the same sum look and feel the same.
    pub fn sum(&self) -> u64 {
        *self.sum.get_or_init(|| {
            crate::asset::sum_of(self.whole())
        })
    }
    /// Its files and surfaces for the bundle of a road.
    pub fn whole(&self) -> Vec<(String, Vec<u8>)> {
        let id = crate::asset::source(self.name);
        let own = FILES.iter().map(|f| (packed(id, f), self.read(f)));
        let all = self.surfaces().into_iter().flat_map(|s| ["", "_n"].map(|end| (packed_surface(&s, end), self.surface(&s, end))));
        own.chain(all).collect()
    }
}
/// Takes in those that came with a road.
pub(crate) fn borrow(asset: &'static Asset) -> Result<(), String> {
    let mut all = vec![];
    for id in asset.homes() {
        let h = Home::new(asset, &id, asset.lender)?;
        // Read here once, so that a mistake is found now.
        crate::render::homes::model(&[h]).check()?;
        all.push(h);
    }
    let mut lent = LENT.write().unwrap();
    lent.retain(|l| all.iter().all(|h| h.name != l.name));
    lent.extend(all);
    Ok(())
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
