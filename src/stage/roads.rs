//! The roads of all stages. For real ones lines, heights, lakes, fields and buildings come from open map data:
//! `tools/roads.py` makes the `land.road` of each folder in `assets/roads`, `examples/made.rs` that of the
//! invented ones, and `road.json` says the rest.
use super::homes;
use super::noise::*;
use super::Kind;
use crate::jsmath::*;
use crate::asset::Asset;
use crate::render::hills::Hills;
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, OnceLock};

/// What the map knows nothing of.
#[derive(Deserialize)]
pub struct Road {
    #[serde(skip)]
    pub id: &'static str,
    #[serde(skip)]
    pub name: &'static str,
    pub kind: Kind,
    /// Half the width, steepest climb per metre, and how far heights along the road are evened out.
    pub hw: f64,
    pub grade: f64,
    pub smooth: usize,
    /// Slopes above and below the road.
    pub up: f64,
    pub down: f64,
    /// Where jumps are wanted, as a part of the way, and how high they are.
    pub jumps: Vec<(f64, f64)>,
    /// A jump at a certain metre of the road.
    pub crest: Option<(usize, f64)>,
    pub ice: Vec<f64>,
    /// How many of the trees are pines and birches.
    pub pine: f64,
    pub birch: f64,
    /// Whether young trees stand between the others.
    pub young: bool,
    /// Trees that stand alone, for land of which the map says little: how many near the road and far from it.
    pub sparse: Option<[f64; 2]>,
    /// How often a stone lies beside the road, 0 to 1.
    pub rocks: f64,
    /// Fences where fields reach the road.
    pub fences: bool,
    /// Stone parapets between the rails where the ground falls away.
    pub parapets: bool,
    /// The look of the ground and the bushes: sand and dry plants.
    pub dry: bool,
    /// Black asphalt with painted lines all the way.
    pub lines: bool,
    /// How much sand, mud, clay, turf in the middle of the road and stones there are, 0 to 1.
    pub soil: [f64; 5],
    pub(super) seed: u32,
    /// Its land does not exist: it ends at the edge of the map.
    #[serde(default)]
    pub made: bool,
    /// Height of the water that lies everywhere below it.
    #[serde(default)]
    pub water: Option<f64>,
    /// How straight the road is before and after a jump, and how far it is to the next.
    #[serde(default = "jump_room")]
    pub jump_room: [usize; 3],
    /// Where the road goes through water, as a part of the way.
    #[serde(default)]
    pub ford: Option<f64>,
    #[serde(default)]
    pub village: Option<Village>,
    /// Chalets at start and finish.
    #[serde(default)]
    pub chalets: Option<Chalets>,
    /// Openings in the forest: part of the way from the start, metres from there along the road and to the
    /// right, and radius.
    #[serde(default)]
    pub clearings: Vec<[f64; 4]>,
    /// More pines, or less, for each metre of height.
    #[serde(default)]
    pub pine_up: f64,
    /// Rails end without being bent away.
    #[serde(default)]
    pub blunt: bool,
    /// Another draw for the puddles.
    #[serde(default)]
    pub pools: Option<u32>,
    #[serde(skip)]
    pub(crate) asset: Option<&'static Asset>,
    #[serde(skip)]
    data: OnceLock<Data>,
}
fn jump_room() -> [usize; 3] {
    [80, 110, 240]
}
/// Houses on both sides of a paved part.
#[derive(Deserialize)]
pub struct Village {
    /// As a part of the way.
    pub at: f64,
    /// The sign with its name.
    pub sign: String,
}
#[derive(Deserialize)]
pub struct Chalets {
    /// The sign after the start.
    pub sign: String,
}
/// Those in `assets/roads` that exist; the made-up ones are not among them.
pub static ROADS: LazyLock<Vec<&'static Road>> = LazyLock::new(|| crate::rally::PLACES.values().map(|p| &p.road).filter(|r| !r.made).collect());
impl Road {
    /// Whether there is anything else in its ground.
    pub fn mixed(&self) -> bool {
        self.soil.iter().any(|v| *v > 0.0)
    }
    /// Values of a road from somewhere else that would make no road, or take for ever.
    pub(crate) fn check(&self) -> Result<(), String> {
        let near = |v: f64, a: f64, b: f64| (a..=b).contains(&v);
        let part = |v: f64| near(v, 0.0, 1.0);
        let good = near(self.hw, 1.0, 10.0) && near(self.grade, 0.0, 0.5) && self.smooth <= 200 && near(self.up, 0.0, 5.0) && near(self.down, 0.0, 5.0)
            && self.jumps.len() <= 100 && self.jumps.iter().all(|j| part(j.0) && near(j.1, 0.0, 6.0)) && self.crest.is_none_or(|c| near(c.1, 0.0, 6.0))
            && self.ice.len() <= 200 && self.ice.iter().all(|i| part(*i)) && self.soil.iter().all(|s| part(*s)) && near(self.pine, -5.0, 5.0) && near(self.birch, -5.0, 5.0)
            && self.water.is_none_or(|w| near(w, -999.0, 9e3)) && self.jump_room.iter().all(|v| *v <= 2000) && self.ford.is_none_or(part)
            && self.village.as_ref().is_none_or(|v| part(v.at)) && near(self.pine_up, -1.0, 1.0)
            && self.village.iter().map(|v| &v.sign).chain(self.chalets.iter().map(|c| &c.sign)).all(|s| crate::data::PROPS.contains_key(s))
            && self.clearings.len() <= 2000 && self.clearings.iter().flatten().all(|v| near(*v, -2000.0, 2000.0))
            && part(self.rocks) && self.sparse.is_none_or(|s| s.iter().all(|v| part(*v)));
        self.beyond()?;
        if good && (100..60_000).contains(&self.data().line.len()) { Ok(()) } else { Err("the road has odd values".into()) }
    }
}
impl std::fmt::Debug for Road {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.id)
    }
}
impl PartialEq for Road {
    fn eq(&self, o: &Road) -> bool {
        self.id == o.id
    }
}
impl Eq for Road {}
impl std::hash::Hash for Road {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.id.hash(h)
    }
}

/// A grid of heights with its middle at the middle of the map.
struct Grid {
    nx: usize,
    nz: usize,
    step: f64,
    h: Vec<f32>,
}
impl Grid {
    /// Smooth between the points; the edge goes on outside.
    fn at(&self, x: f64, z: f64) -> f64 {
        let gx = clamp(x / self.step + (self.nx / 2) as f64, 1.0, self.nx as f64 - 2.001);
        let gz = clamp(z / self.step + (self.nz / 2) as f64, 1.0, self.nz as f64 - 2.001);
        let (i, j) = (gx as usize, gz as usize);
        let c = |t: f64| {
            let (a, b) = (t * t, t * t * t);
            [-0.5 * t + a - 0.5 * b, 1.0 - 2.5 * a + 1.5 * b, 0.5 * t + 2.0 * a - 1.5 * b, 0.5 * b - 0.5 * a]
        };
        let (u, v) = (c(gx - i as f64), c(gz - j as f64));
        (0..4).map(|b| v[b] * (0..4).map(|a| u[a] * self.h[(j + b - 1) * self.nx + i + a - 1] as f64).sum::<f64>()).sum()
    }
}

/// A building beside the road.
#[derive(Clone, Copy, Debug)]
pub struct Home {
    pub x: f64,
    pub z: f64,
    /// Direction of its longest wall.
    pub yaw: f64,
    pub area: f64,
    pub kind: Use,
    /// Its longest wall, if it is known.
    pub long: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Any,
    Greenhouse,
    BusStop,
    Ruin,
}

/// Something that stands beside the road: a building (`homes`) or a prop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    pub what: String,
    pub x: f64,
    pub z: f64,
    pub yaw: f64,
    /// Without a height it stands on the ground.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// How far around it no trees grow. A building knows this by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear: Option<f64>,
}
impl Thing {
    /// All of a road's, from its `things.json`: the same whichever way one drives.
    pub fn read(b: &[u8], road: &Asset) -> Result<Vec<Thing>, String> {
        let mut l: Vec<Thing> = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        if l.len() > 20_000 {
            return Err("too much".into());
        }
        for t in &mut l {
            // It may bring its own.
            if road.lender != 0 && road.has(&homes::packed(&t.what, homes::FILES[0])) {
                t.what = crate::asset::lent_name(&t.what, road.lender);
            }
            if homes::find(&t.what).is_none() && !crate::data::PROPS.contains_key(&t.what) {
                return Err(format!("nothing is called {}", t.what));
            }
            let far = [t.x, t.z, t.yaw, t.y.unwrap_or(0.0)].iter().any(|v| v.abs() > 50_000.0);
            if far || !(0.0..=100.0).contains(&t.clear.unwrap_or(0.0)) {
                return Err(format!("{} stands nowhere", t.what));
            }
        }
        Ok(l)
    }
}

/// A public road that leaves the stage at a crossing.
#[derive(Clone, Debug)]
pub struct Side {
    /// The metre of the stage where it leaves.
    pub s: usize,
    /// Half the width.
    pub hw: f64,
    /// 1: a track, 2: to a house or a field, 3: a small road, 4 and 5: large ones.
    pub rank: u8,
    pub paved: bool,
    /// Three metres apart, from the middle of the stage outwards.
    pub line: Vec<[f64; 2]>,
}

/// What the land is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Forest,
    Open,
    Scrub,
    Lake,
}

/// A part of the stage that is of one kind, up to the next.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub s: usize,
    /// Half the width.
    pub hw: f64,
    /// As with a side road.
    pub rank: u8,
    pub paved: bool,
    /// Black asphalt with painted lines.
    pub lines: bool,
    pub bridge: bool,
}

pub struct Data {
    pub size: [f64; 2],
    /// Height above the sea of what is 0 in the game.
    pub base: f64,
    pub line: Vec<[f32; 2]>,
    /// Buildings on the map: what the tool `examples/homes` starts from.
    pub homes: Vec<Home>,
    pub things: Vec<Thing>,
    pub sides: Vec<Side>,
    /// Empty where the whole stage is of one kind.
    pub pieces: Vec<Piece>,
    near: Grid,
    far: Grid,
    /// Heights of the lakes.
    pub lakes: Vec<f64>,
    cell: f64,
    cx: usize,
    cz: usize,
    cover: Vec<u8>,
    /// Exact heights and directions along the line, if they do not follow from it and the land.
    pub heading: Vec<f64>,
    pub profile: Vec<f64>,
    /// Hills beyond the edge, as `render::land::ring` lays them out, and how far they go.
    pub around: Option<(f64, Vec<f32>)>,
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (a, b) = self.0.split_at(N);
        self.0 = b;
        a.try_into().unwrap()
    }
    fn f(&mut self) -> f64 {
        f32::from_le_bytes(self.take()) as f64
    }
    fn n(&mut self) -> usize {
        u32::from_le_bytes(self.take()) as usize
    }
    fn exact(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| f64::from_le_bytes(self.take())).collect()
    }
    fn singles(&mut self, n: usize) -> Vec<f32> {
        let (a, b) = self.0.split_at(n * 4);
        self.0 = b;
        crate::pack::unshuffle(a, 4, 1).chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
    }
    fn heights(&mut self, nx: usize, nz: usize, step: f64, unit: f32) -> Grid {
        Grid { nx, nz, step, h: (0..nx * nz).map(|_| i16::from_le_bytes(self.take()) as f32 / unit).collect() }
    }
}

impl Road {
    /// The buildings beside it, each once, by name.
    pub fn homes(&self) -> Vec<&'static homes::Home> {
        let names: std::collections::BTreeSet<&str> = self.data().things.iter().map(|t| t.what.as_str()).collect();
        names.into_iter().filter_map(homes::find).collect()
    }
    /// The real land beyond its edge, if there is a file with it.
    pub fn beyond(&self) -> Result<Option<Hills>, String> {
        self.asset.map_or(Ok(None), |a| Hills::read(a, self.data().size))
    }
    pub fn data(&self) -> &Data {
        self.data.get_or_init(|| {
            let file = self.asset.expect(self.id).read("land.road").unwrap_or_else(|e| panic!("{}: {e}", self.id));
            let mut r = Reader(&file);
            // The second kind has the heights of invented land as they are.
            let kind = r.take::<8>();
            assert!(["ROAD1\0\0\0", "ROAD2\0\0\0"].iter().any(|k| k.as_bytes() == kind), "{} is no road file", self.id);
            let made = kind[4] == b'2';
            let size = [r.f(), r.f()];
            let [near, far, cell, base] = [r.f(), r.f(), r.f(), r.f()];
            let [n, ax, az, bx, bz, lakes, homes, sides] = std::array::from_fn(|_| r.n());
            let line: Vec<[f32; 2]> = (0..n).map(|_| [r.f() as f32, r.f() as f32]).collect();
            let near = if made { Grid { nx: ax, nz: az, step: near, h: r.singles(ax * az) } } else { r.heights(ax, az, near, 20.0) };
            let far = r.heights(bx, bz, far, 4.0);
            let lakes = (0..lakes).map(|_| r.f()).collect();
            let mut homes: Vec<Home> =
                (0..homes).map(|_| Home { x: r.f(), z: r.f(), yaw: r.f(), area: r.f(), kind: Use::Any, long: None }).collect();
            let packed = r.n();
            let cover: Vec<u8> =
                r.0[..packed].chunks(2).flat_map(|c| std::iter::repeat_n(c[1], c[0] as usize)).collect();
            let (cx, cz) = ((size[0] / cell) as usize, (size[1] / cell) as usize);
            assert_eq!(cover.len(), cx * cz);
            r.0 = &r.0[packed..];
            let sides = (0..sides)
                .map(|_| {
                    let (s, hw, rank, paved, n) = (r.n(), r.f(), r.n() as u8, r.n() == 1, r.n());
                    Side { s, hw, rank, paved, line: (0..n).map(|_| [r.f(), r.f()]).collect() }
                })
                .collect();
            // Files made since the buildings of Estonia say more about each.
            if !r.0.is_empty() && !made {
                for h in &mut homes {
                    h.kind = [Use::Any, Use::Greenhouse, Use::BusStop, Use::Ruin][r.take::<1>()[0] as usize];
                    h.long = Some(r.f());
                }
            }
            // Stages that turn from road to road say where each begins.
            let pieces = if r.0.is_empty() { 0 } else { r.n() };
            let pieces = (0..pieces)
                .map(|_| {
                    let (s, hw, [rank, paved, lines, bridge]) = (r.n(), r.f(), r.take());
                    Piece { s, hw, rank, paved: paved == 1, lines: lines == 1, bridge: bridge == 1 }
                })
                .collect();
            let (mut profile, mut heading, mut around) = (vec![], vec![], None);
            if made {
                (profile, heading) = (r.exact(n), r.exact(n));
                let [a, b] = crate::render::land::RING;
                around = Some((r.f(), r.singles(a * b)));
            }
            let file = self.asset.unwrap().read("things.json").unwrap_or_else(|e| panic!("{}: {e}", self.id));
            let things = Thing::read(&file, self.asset.unwrap()).unwrap_or_else(|e| panic!("{}: things.json: {e}", self.id));
            Data { size, base, line, homes, things, sides, pieces, near, far, lakes, cell, cx, cz, cover, heading, profile, around }
        })
    }
}

impl Data {
    fn code(&self, i: isize, j: isize) -> u8 {
        if i < 0 || j < 0 || i >= self.cx as isize || j >= self.cz as isize {
            return 0;
        }
        self.cover[j as usize * self.cx + i as usize]
    }
    pub fn cover(&self, x: f64, z: f64) -> Cover {
        let g = |v: f64, half: f64| ((v + half) / self.cell).floor() as isize;
        match self.code(g(x, self.size[0] / 2.0), g(z, self.size[1] / 2.0)) {
            0 => Cover::Forest,
            1 => Cover::Open,
            2 => Cover::Scrub,
            _ => Cover::Lake,
        }
    }
    /// Height of the lake here and how much of the land around this point is under it.
    pub fn lake(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        let (gx, gz) = ((x + self.size[0] / 2.0) / self.cell - 0.5, (z + self.size[1] / 2.0) / self.cell - 0.5);
        let (i, j) = (gx.floor(), gz.floor());
        let (u, v) = (gx - i, gz - j);
        let (mut part, mut lake) = (0.0, None);
        for (a, b, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let c = self.code(i as isize + a, j as isize + b);
            if c >= 16 {
                part += w;
                lake.get_or_insert(self.lakes[c as usize - 16]);
            }
        }
        lake.map(|y| (y, part))
    }
    /// Cells of ten metres with a lake in them or beside them: corner and height.
    pub fn lake_cells(&self) -> Vec<([f64; 2], f64)> {
        let mut out = vec![];
        for j in 0..self.cz as isize {
            for i in 0..self.cx as isize {
                let near = (-1..=1).flat_map(|b| (-1..=1).map(move |a| (a, b)));
                if let Some(c) = near.map(|(a, b)| self.code(i + a, j + b)).find(|c| *c >= 16) {
                    let at = [i as f64 * self.cell - self.size[0] / 2.0, j as f64 * self.cell - self.size[1] / 2.0];
                    out.push((at, self.lakes[c as usize - 16]));
                }
            }
        }
        out
    }
    /// Height of the land before the road is cut into it.
    pub fn natural(&self, x: f64, z: f64, frozen: bool) -> f64 {
        if self.around.is_some() {
            return self.near.at(x, z);
        }
        let (hx, hz) = (self.size[0] / 2.0, self.size[1] / 2.0);
        let (ex, ez) = (clamp(x, -hx, hx), clamp(z, -hz, hz));
        let out = hypot2(x - ex, z - ez);
        let mut h = if out == 0.0 {
            self.near.at(x, z)
        } else {
            // The far heights are coarse: carry the difference at the edge along for a while.
            self.far.at(x, z) + (self.near.at(ex, ez) - self.far.at(ex, ez)) * (1.0 - smooth(0.0, 1200.0, out))
        };
        h += 0.7 * gradient(x * 0.0155, z * 0.0155 + 9.0) + 0.7 * fractal(x * 0.05, z * 0.05, 3);
        if let Some((y, part)) = self.lake(x, z) {
            let shape = if frozen { y } else { y + (0.5 - part) * 3.4 };
            h = lerp(h.max(y + 0.1), shape, smooth(0.0, 0.6, part));
        }
        h
    }
}
