//! Stages on real roads. Their lines, heights, lakes, fields and buildings come from open map data;
//! `tools/roads.py` makes the files in `data/roads`.
use super::homes::Country;
use super::noise::*;
use super::Kind;
use crate::jsmath::*;
use std::sync::OnceLock;

/// What was added to a real road: map data knows nothing of it.
pub struct Road {
    pub id: &'static str,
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
    pub jumps: &'static [(f64, f64)],
    /// A jump at a certain metre of the road.
    pub crest: Option<(usize, f64)>,
    pub ice: &'static [f64],
    /// How many of the trees are pines and birches.
    pub pine: f64,
    pub birch: f64,
    /// Alpine houses and stone parapets beside the road.
    pub alps: bool,
    /// Sand, stones and dry bushes instead of a forest.
    pub desert: bool,
    /// Black asphalt with painted lines all the way.
    pub lines: bool,
    /// Whose buildings stand beside it.
    pub country: Country,
    /// How much sand, mud, clay, turf in the middle of the road and stones there are, 0 to 1.
    pub soil: [f64; 5],
    pub(super) seed: u32,
    file: &'static [u8],
}
static DATA: [OnceLock<Data>; ROADS.len()] = [const { OnceLock::new() }; ROADS.len()];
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

macro_rules! file {
    ($n:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $n, ".road.br"))
    };
}
const GRAVEL: Road = Road {
    id: "", name: "", kind: Kind::Gravel, hw: 3.4, grade: 0.11, smooth: 9, up: 0.75, down: 0.62, jumps: &[], crest: None,
    ice: &[], pine: 0.36, birch: 0.16, alps: false, desert: false, lines: false, country: Country::Finland, soil: [0.0; 5], seed: 0, file: &[],
};
const SNOW: Road = Road { kind: Kind::Snow, hw: 3.2, smooth: 11, ..GRAVEL };
const TARMAC: Road =
    Road { kind: Kind::Tarmac, hw: 3.15, grade: 0.115, smooth: 28, up: 1.15, down: 1.0, pine: 0.62, birch: 0.06, alps: true, ..GRAVEL };

const DESERT: Road = Road {
    hw: 2.6, grade: 0.12, smooth: 12, up: 1.0, down: 0.8, pine: 1.2, birch: -0.5, desert: true, country: Country::Spain,
    soil: [0.8, 0.0, 0.3, 0.0, 0.75], ..GRAVEL
};

pub static ROADS: [Road; 13] = [
    Road {
        id: "ouninpohja", name: "Ouninpohja", hw: 3.6, seed: 101, file: file!("ouninpohja"), country: Country::Finland,
        soil: [0.3, 0.3, 0.0, 0.3, 0.35],
        jumps: &[(0.09, 1.7), (0.22, 2.0), (0.35, 1.6), (0.48, 2.1), (0.62, 1.7), (0.76, 2.0), (0.91, 1.7)],
        ..GRAVEL
    },
    Road {
        id: "lankamaa", name: "Lankamaa", hw: 3.5, seed: 102, file: file!("lankamaa"), country: Country::Finland,
        soil: [0.75, 0.35, 0.0, 0.4, 0.3],
        jumps: &[(0.17, 1.7), (0.42, 1.6), (0.68, 1.9), (0.88, 1.6)],
        ..GRAVEL
    },
    Road {
        id: "vargasen", name: "Vargåsen", seed: 103, file: file!("vargasen"), country: Country::Sweden,
        soil: [0.0, 0.0, 0.0, 0.0, 0.5],
        // Colin's Crest.
        crest: Some((1724, 1.3)),
        jumps: &[(0.47, 1.7), (0.8, 1.7)],
        ice: &[0.07, 0.29, 0.41, 0.57, 0.69, 0.9],
        ..SNOW
    },
    Road {
        id: "ransby", name: "Ransby", seed: 104, file: file!("ransby"), country: Country::Sweden,
        soil: [0.0, 0.0, 0.0, 0.0, 0.6],
        jumps: &[(0.25, 1.6), (0.55, 1.8), (0.82, 1.6)],
        ice: &[0.12, 0.36, 0.47, 0.66, 0.91],
        ..SNOW
    },
    Road {
        id: "turini", name: "Col de Turini", seed: 105, file: file!("turini"), country: Country::France,
        soil: [0.15, 0.0, 0.3, 0.0, 0.85],
        ice: &[0.3, 0.46, 0.58, 0.66, 0.73, 0.78, 0.84, 0.93],
        ..TARMAC
    },
    Road {
        id: "braus", lines: true, name: "Col de Braus", seed: 106, file: file!("braus"), country: Country::France,
        soil: [0.3, 0.0, 0.3, 0.0, 0.8],
        ice: &[0.37, 0.53, 0.64, 0.83],
        ..TARMAC
    },
    Road {
        id: "prangli", name: "Prangli", hw: 3.3, seed: 107, file: file!("prangli"), country: Country::Estonia, pine: 0.42, birch: 0.24,
        soil: [0.9, 0.35, 0.15, 0.55, 0.25],
        jumps: &[(0.1, 1.6), (0.26, 1.8), (0.44, 1.6), (0.63, 1.9), (0.84, 1.6)],
        ..GRAVEL
    },
    Road {
        id: "nouni", name: "Nõuni", hw: 3.2, seed: 108, file: file!("nouni"), country: Country::Estonia, pine: 0.3, birch: 0.26,
        soil: [0.35, 0.55, 0.85, 0.65, 0.2],
        jumps: &[(0.13, 1.7), (0.31, 1.6), (0.5, 1.8), (0.7, 1.6), (0.9, 1.7)],
        ..GRAVEL
    },
    Road {
        id: "postitee", name: "Postitee", hw: 3.0, smooth: 5, seed: 109, file: file!("postitee"), country: Country::Estonia,
        soil: [0.4, 0.4, 0.6, 0.0, 0.6],
        up: 0.75, down: 0.62, pine: 0.4, birch: 0.24, alps: false,
        // The old road goes over every hillock.
        jumps: &[(0.12, 1.2), (0.3, 1.4), (0.47, 1.2), (0.64, 1.4), (0.85, 1.3)],
        ..TARMAC
    },
    Road {
        id: "tabernas", name: "Tabernas", hw: 2.6, seed: 112, file: file!("tabernas"), jumps: &[(0.14, 1.3), (0.38, 1.4), (0.66, 1.5), (0.88, 1.3)],
        ..DESERT
    },
    Road {
        id: "rambla", name: "Las Ramblas", hw: 2.6, seed: 113, file: file!("rambla"), jumps: &[(0.2, 1.3), (0.52, 1.4), (0.8, 1.3)],
        ..DESERT
    },
    Road {
        id: "kintsli", name: "Kintsli", hw: 2.8, seed: 110, file: file!("kintsli"), country: Country::Estonia, pine: 0.32, birch: 0.26,
        soil: [0.35, 0.5, 0.6, 0.6, 0.45],
        jumps: &[(0.2, 1.4), (0.45, 1.5), (0.72, 1.4)],
        ..GRAVEL
    },
    Road {
        id: "polgaste", name: "Põlgaste", hw: 2.8, seed: 111, file: file!("polgaste"), country: Country::Estonia, pine: 0.36, birch: 0.24,
        soil: [0.7, 0.35, 0.35, 0.5, 0.4],
        jumps: &[(0.16, 1.5), (0.5, 1.4), (0.8, 1.5)],
        ..GRAVEL
    },
];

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
    pub homes: Vec<Home>,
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
    fn heights(&mut self, nx: usize, nz: usize, step: f64, unit: f32) -> Grid {
        Grid { nx, nz, step, h: (0..nx * nz).map(|_| i16::from_le_bytes(self.take()) as f32 / unit).collect() }
    }
}

impl Road {
    pub fn data(&self) -> &Data {
        let i = ROADS.iter().position(|r| r == self).unwrap();
        DATA[i].get_or_init(|| {
            let file = crate::pack::open(self.file).expect(self.id);
            let mut r = Reader(&file);
            assert_eq!(&r.take::<8>(), b"ROAD1\0\0\0", "{} is no road file", self.id);
            let size = [r.f(), r.f()];
            let [near, far, cell, base] = [r.f(), r.f(), r.f(), r.f()];
            let [n, ax, az, bx, bz, lakes, homes, sides] = std::array::from_fn(|_| r.n());
            let line = (0..n).map(|_| [r.f() as f32, r.f() as f32]).collect();
            let near = r.heights(ax, az, near, 20.0);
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
            if !r.0.is_empty() {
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
            Data { size, base, line, homes, sides, pieces, near, far, lakes, cell, cx, cz, cover }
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
