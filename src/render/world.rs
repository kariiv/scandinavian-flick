//! Everything standing on the stage, on the graphics card: models, trees,
//! props, people and the car, and the choice of what to draw each frame.
use crate::livery::Look;
use super::body::Body;
use super::glb::{Model, Vertex};
use super::plants::{self, rows, Plants};
use super::snap::{Album, Camera, Sitter, SIDES};
use super::tex;
use crate::data::{PEOPLE, TREES};
use crate::jsmath::*;
use crate::stage::{SolidKind, Stage};
use crate::vehicle::{EventKind, Vehicle};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use wgpu::util::DeviceExt;

const LEAF: f32 = 0.0;
const BARK: f32 = 1.0;
const COVER: f32 = 2.0;
const PROP: f32 = 3.0;
const CROWD: f32 = 4.0;
const CAR: f32 = 5.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Inst {
    pub m: [[f32; 4]; 3],
    pub ex: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass {
    Solid,
    Leaf,
    Glass,
}
pub struct Material {
    pub bind: wgpu::BindGroup,
    pub pass: Pass,
}

/// Part of the shared vertex and index buffers with one material.
#[derive(Clone, Copy)]
pub struct Geo {
    pub first: u32,
    pub count: u32,
    pub base: i32,
    pub mat: usize,
}
type Mesh = Vec<Geo>;

pub struct Draw {
    pub geo: Geo,
    pub inst: Range<u32>,
    /// Trees that change to another model.
    pub fades: bool,
}

/// Flat pictures of one tree species or the crowd.
pub struct Species {
    pub bind: wgpu::BindGroup,
    rows: HashMap<String, usize>,
    size: Vec<[f32; 3]>,
}
pub struct FarChunk {
    pub species: usize,
    pub range: Range<u32>,
    lo: Vec3,
    hi: Vec3,
}

#[derive(Default)]
pub struct Lists {
    pub inst: Vec<Inst>,
    pub draws: Vec<Draw>,
    pub shadow: [Vec<Draw>; 2],
    /// Flat trees that only cast shadows: species, range.
    pub flat: Vec<[f32; 8]>,
    pub flat_draws: [Vec<(usize, Range<u32>)>; 2],
    /// Flat trees: which, and how many of them.
    pub far: Vec<(usize, u32)>,
}

/// So much fog leaves one part in a hundred.
const GONE: f32 = 4.6;

pub struct Sight<'a> {
    /// What hills hide.
    pub veil: &'a super::veil::Veil,
    pub pos: Vec3,
    pub planes: [Vec4; 5],
    /// How much larger things look than with a normal lens, inverted.
    pub zoom: f32,
    /// How it moves over the ground, times `HASTE`.
    pub rush: Vec2,
    /// How much farther away undergrowth looks than with a normal lens.
    pub low: f32,
    /// Half a window, for one of two players: models close by have fewer triangles.
    pub half: bool,
    /// Fog as the shaders have it, and with real land around how much of the haze there is.
    pub fog: [f32; 4],
    pub haze: f32,
}
/// Where trees change to their light model and to a flat picture, metres.
const LIGHT: f32 = 24.0;
const FLAT: f32 = 60.0;
/// None is flat closer than this, however little it is seen.
pub const BLUR: f32 = 45.0;
/// A tree behind others that rushes past counts as farther away by as much as it goes past in this many seconds.
pub const HASTE: f32 = 1.5;
/// How much farther away than it is a tree counts as: in the first row by the road, and behind others.
pub const DEEP: [f32; 2] = [0.65, 1.8];

impl Sight<'_> {
    /// How far away a tree counts as: the same as `treeAway` in the shader. `deep`: how much it stands behind others.
    fn away(&self, x: f32, z: f32, deep: f32) -> f32 {
        let v = Vec2::new(x - self.pos.x, z - self.pos.z);
        let d = v.length();
        let k = ((d - 12.0) / 18.0).clamp(0.0, 1.0);
        (d + deep * self.rush.perp_dot(v).abs() / d.max(1.0) * k * k * (3.0 - 2.0 * k)) * (DEEP[0] + (DEEP[1] - DEEP[0]) * deep)
    }
    /// Whether anything is left of what is in this box, behind all the fog before it.
    pub fn clear(&self, lo: Vec3, hi: Vec3) -> bool {
        self.murk(lo, hi) < GONE
    }
    /// How much fog is before it: the same as `fogOD` in the shader, for the clearest way there is into the box.
    fn murk(&self, lo: Vec3, hi: Vec3) -> f32 {
        let l = gap(lo, hi, self.pos);
        let [thick, k, y, haze] = self.fog;
        let (mut t, mut near, mut far) = (k * (hi.y - self.pos.y), l, l);
        if self.haze > 0.0 {
            t = t.max(-1.2);
            (near, far) = (l / (1.0 + l * l / 1e6).sqrt(), self.haze * l / (1.0 + l / 3e4));
        }
        let m = if t.abs() > 1e-3 { (1.0 - (-t).exp()) / t } else { 1.0 - 0.5 * t };
        near * thick * (-k * (self.pos.y - y).clamp(-30.0, 900.0)).exp() * m + far * haze
    }
    /// In the picture, and not behind a hill.
    pub fn shows(&self, lo: Vec3, hi: Vec3) -> bool {
        self.sees(lo, hi) && !self.veil.hides(lo, hi)
    }
    pub fn sees(&self, lo: Vec3, hi: Vec3) -> bool {
        self.planes.iter().all(|p| {
            let q = Vec3::select(p.truncate().cmpge(Vec3::ZERO), hi, lo);
            p.truncate().dot(q) + p.w >= 0.0
        })
    }
}
fn gap(lo: Vec3, hi: Vec3, p: Vec3) -> f32 {
    (p.clamp(lo, hi) - p).length()
}

struct Group {
    levels: Vec<Mesh>,
    list: Vec<Placed>,
    range: [f32; 3],
    cast: bool,
}
#[derive(Clone)]
struct Placed {
    m: Mat4,
    p: Vec3,
}
#[derive(Clone)]
struct Flying {
    group: usize,
    at: usize,
    v: Vec3,
    q: Quat,
    w: Vec3,
    r: f32,
    scale: Vec3,
    t: f32,
}
/// The car of one drive, and the things along the road as that drive left them.
pub struct Own {
    car: Body,
    skin: Option<Skin>,
    mats: Vec<Material>,
    lists: Vec<Vec<Placed>>,
    flying: Vec<Flying>,
    falling: HashMap<usize, Falling>,
    lying: std::collections::BTreeSet<usize>,
    shrink: [f32; 2],
}
/// Everything that was knocked over.
pub struct Mess {
    flying: Vec<Flying>,
    falling: HashMap<usize, Falling>,
    lying: Vec<(usize, Vec3, Mat4)>,
}
#[derive(Clone)]
struct Falling {
    axis: Vec3,
    a: f32,
    w: f32,
}
struct Tree {
    levels: [Mesh; 2],
    /// What is drawn close by in half a window.
    fair: Mesh,
    sap: bool,
    species: usize,
    row: usize,
}

const CELL: f32 = 32.0;

pub struct World {
    pub vb: wgpu::Buffer,
    pub ib: wgpu::Buffer,
    pub mats: Vec<Material>,
    /// Those of the car are the last, from here.
    skin: Option<Skin>,
    pub car_mats: usize,
    pub species: Vec<Species>,
    pub far_buf: wgpu::Buffer,
    pub far: Vec<FarChunk>,
    /// The first of them that is not on the stage itself.
    pub hills: usize,
    pub people: Option<(usize, wgpu::Buffer, u32)>,
    /// Where each tree of the stage is among them.
    stands: HashMap<u32, u32>,
    /// The trees whose flat pictures were taken away.
    down: std::collections::HashSet<usize>,
    trees: Vec<Tree>,
    /// How much each stands behind others.
    deep: Vec<f32>,
    cells: usize,
    cells_z: usize,
    cell_at: Vec<u32>,
    cell_ix: Vec<u32>,
    cell_y: Vec<[f32; 2]>,
    half: [f32; 2],
    groups: Vec<Group>,
    items: HashMap<usize, (usize, usize)>,
    flying: Vec<Flying>,
    falling: HashMap<usize, Falling>,
    /// Things along the road that were knocked over.
    lying: std::collections::BTreeSet<usize>,
    crowd: HashMap<usize, Vec<Mesh>>,
    plants: Plants,
    plant_mesh: Vec<Mesh>,
    /// The same for farther away.
    plant_light: Vec<Mesh>,
    /// The young trees.
    saps: Vec<u32>,
    pub car: Body,
    shrink: [f32; 2],
    seed: u32,
}

#[derive(Clone)]
pub struct Layouts {
    pub mesh: wgpu::BindGroupLayout,
    pub imp: wgpu::BindGroupLayout,
    pub car: wgpu::BindGroupLayout,
}

struct Build<'a> {
    dev: &'a wgpu::Device,
    q: &'a wgpu::Queue,
    lay: &'a Layouts,
    white: wgpu::TextureView,
    /// No moss in a desert.
    dry: bool,
    /// Shown on the display in the car.
    dash: Option<&'a wgpu::TextureView>,
    v: Vec<Vertex>,
    i: Vec<u32>,
    mats: Vec<Material>,
    skin: Option<Skin>,
}

/// A picture in all its sizes, and whether it is in colour.
type Chain = (Vec<tex::Img>, bool);
fn chains(m: &mut Model) -> Vec<Chain> {
    let images = std::mem::take(&mut m.images);
    let color: Vec<bool> = (0..images.len()).map(|i| m.mats.iter().any(|x| x.base == Some(i))).collect();
    std::thread::scope(|s| {
        let j: Vec<_> =
            images.into_iter().zip(color).map(|(i, c)| s.spawn(move || (tex::mips(i, c), c))).collect();
        j.into_iter().map(|j| j.join().unwrap()).collect()
    })
}

fn send(dev: &wgpu::Device, q: &wgpu::Queue, chains: Vec<Chain>) -> Vec<wgpu::TextureView> {
    chains.into_iter().map(|(c, srgb)| tex::upload(dev, q, &[tex::thrifty(dev, c)], srgb, false)).collect()
}

/// A car read from disk and painted, its pictures on the graphics card. Can be made in the background.
pub struct Dressed {
    pub look: Look,
    model: Model,
    views: Vec<wgpu::TextureView>,
    /// The bodywork, if it is known where its materials go.
    body: Option<Body>,
}
/// Makes cars for a stage that is there, in the background.
pub struct Tailor {
    pub dev: wgpu::Device,
    pub q: wgpu::Queue,
    pub lay: wgpu::BindGroupLayout,
    pub night: bool,
    pub mats: usize,
}
impl Tailor {
    pub fn dress(&self, look: &Look) -> Dressed {
        let mut d = Dressed::new(&self.dev, &self.q, look);
        d.body = Some(Body::new(&self.dev, &self.q, &self.lay, &d.model, self.mats, &look.car, self.night));
        d
    }
    pub fn paint(&self, look: &Look) -> Paint {
        Paint::new(&self.dev, &self.q, look)
    }
}
impl Dressed {
    fn new(dev: &wgpu::Device, q: &wgpu::Queue, look: &Look) -> Dressed {
        let mut model = crate::data::kit(&look.car).body();
        if let Some(i) = model.mats.iter().find(|m| m.name == "paint").and_then(|m| m.base) {
            look.paint(&mut model.images[i]);
        }
        let views = send(dev, q, chains(&mut model));
        Dressed { look: look.clone(), model, views, body: None }
    }
    fn build(self, b: &mut Build, night: bool) -> (Body, Option<Skin>) {
        // Paint has a number of its own: scratches go through it.
        let mats = b.finish(&self.model, &self.views, |n| if n == "paint" { CAR + 1.0 } else { CAR }, false);
        let body = self.body.unwrap_or_else(|| Body::new(b.dev, b.q, &b.lay.car, &self.model, mats, &self.look.car, night));
        (body, b.skin.take())
    }
}
/// New paint for the car that is there. Can be made in the background.
pub struct Paint {
    pub look: Look,
    view: Option<wgpu::TextureView>,
}
impl Paint {
    fn new(dev: &wgpu::Device, q: &wgpu::Queue, look: &Look) -> Paint {
        let mut model = crate::data::kit(&look.car).body();
        let i = model.mats.iter().find(|m| m.name == "paint").and_then(|m| m.base);
        let view = i.map(|i| {
            let mut i = model.images.swap_remove(i);
            look.paint(&mut i);
            tex::upload(dev, q, &[tex::thrifty(dev, tex::mips(i, true))], true, false)
        });
        Paint { look: look.clone(), view }
    }
}
/// The paint of a car, and what it is turning into.
struct Skin {
    /// Among the materials.
    mat: usize,
    u: [[f32; 4]; 3],
    ub: wgpu::Buffer,
    base: wgpu::TextureView,
    normal: wgpu::TextureView,
    next: Option<(wgpu::TextureView, f32)>,
}
/// Seconds from one paint to another.
const FADE: f32 = 0.22;
impl Skin {
    fn bind(&self, dev: &wgpu::Device, lay: &Layouts) -> wgpu::BindGroup {
        let next = self.next.as_ref().map_or(&self.base, |n| &n.0);
        bind(dev, lay, "paint", [&self.base, &self.normal, next], &self.ub)
    }
    fn mix(&mut self, q: &wgpu::Queue, k: f32) {
        self.u[2][3] = k;
        q.write_buffer(&self.ub, 0, bytemuck::cast_slice(&self.u));
    }
}
fn bind(dev: &wgpu::Device, lay: &Layouts, name: &str, [base, normal, next]: [&wgpu::TextureView; 3], ub: &wgpu::Buffer) -> wgpu::BindGroup {
    let tv = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout: &lay.mesh,
        entries: &[tv(0, base), tv(1, normal), wgpu::BindGroupEntry { binding: 2, resource: ub.as_entire_binding() }, tv(3, next)],
    })
}

impl Build<'_> {
    fn push(&mut self, v: &[Vertex], i: &[u32], mat: usize) -> Geo {
        let g = Geo { first: self.i.len() as u32, count: i.len() as u32, base: self.v.len() as i32, mat };
        self.v.extend_from_slice(v);
        self.i.extend_from_slice(i);
        g
    }

    /// Uploads a model's pictures and materials; returns the first material's index.
    fn materials(&mut self, m: &mut Model, kind: impl Fn(&str) -> f32, snow: bool) -> usize {
        let views = send(self.dev, self.q, chains(m));
        self.finish(m, &views, kind, snow)
    }
    /// The same with the pictures prepared.
    fn finish(&mut self, m: &Model, views: &[wgpu::TextureView], kind: impl Fn(&str) -> f32, snow: bool) -> usize {
        let first = self.mats.len();
        for x in &m.mats {
            let k = kind(&x.name);
            let mut color = x.color;
            let mut trans = x.coat;
            let mut extra = 0.0;
            if k == LEAF {
                let under = x.name == "leaf_under";
                if under && snow {
                    color = [1.0, 0.92, 0.8, 1.0];
                }
                trans = if under { 0.7 } else if x.name.contains("birch") { 0.8 } else { 0.5 };
                extra = if under || snow { 0.3 } else { 1.0 };
            } else if k == COVER {
                extra = if snow { 1.0 } else if self.dry { -1.0 } else if x.name == "stone" { 0.3 } else { 0.65 };
            }
            let glow: f32 = if x.name == "screen" || x.name == "prop_screen" { 0.9 } else { 0.0 };
            let u: [[f32; 4]; 3] = [
                color,
                [x.rough, x.metal, trans, k],
                [glow.max(x.emissive * 0.6), x.normal.is_some() as u8 as f32, x.base.is_some() as u8 as f32, extra],
            ];
            let ub = self.dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&u),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let tv = |i: Option<usize>| i.map_or(&self.white, |i| &views[i]);
            let base = match self.dash {
                Some(d) if x.name == "screen" && x.base.is_some() => d,
                _ => tv(x.base),
            };
            let bind = bind(self.dev, self.lay, &x.name, [base, tv(x.normal), &self.white], &ub);
            if k == CAR + 1.0 {
                self.skin = Some(Skin { mat: self.mats.len(), u, ub, base: base.clone(), normal: tv(x.normal).clone(), next: None });
            }
            let pass = if k == LEAF { Pass::Leaf } else if x.blend { Pass::Glass } else { Pass::Solid };
            self.mats.push(Material { bind, pass });
        }
        first
    }

    fn node(&mut self, m: &Model, name: &str, mats: usize) -> Option<Mesh> {
        self.plant(m, name, mats, false)
    }
    fn plant(&mut self, m: &Model, name: &str, mats: usize, light: bool) -> Option<Mesh> {
        let n = &m.nodes[m.find(name)?];
        Some(
            m.meshes[n.mesh?]
                .iter()
                .map(|p| {
                    let mut v = transform(&p.verts, &n.world);
                    let mut i = p.idx.clone();
                    if light {
                        (v, i) = super::thin::thin(&v, &i, 0.01);
                    }
                    if plants::GRASS.contains(&name) {
                        plants::blades(&mut v, &mut i, light);
                    }
                    self.push(&v, &i, mats + p.mat)
                })
                .collect(),
        )
    }

    /// A lighter model of a grown tree, whose parts may move by `off`.
    fn light(&mut self, m: &Model, name: &str, mats: usize, off: f32) -> Mesh {
        let n = &m.nodes[m.find(&format!("{name}_LOD0")).unwrap()];
        m.meshes[n.mesh.unwrap()]
            .iter()
            .map(|p| {
                let (v, i) = super::thin::thin(&transform(&p.verts, &n.world), &p.idx, off);
                self.push(&v, &i, mats + p.mat)
            })
            .collect()
    }

    fn levels(&mut self, m: &Model, name: &str, mats: usize) -> Vec<Mesh> {
        (0..3).map_while(|l| self.node(m, &format!("{name}_LOD{l}"), mats)).collect()
    }
}

fn transform(v: &[Vertex], m: &Mat4) -> Vec<Vertex> {
    let n = m.inverse().transpose();
    v.iter()
        .map(|v| Vertex {
            pos: m.transform_point3(v.pos.into()).to_array(),
            nrm: n.transform_vector3(v.nrm.into()).normalize_or(Vec3::Y).to_array(),
            ..*v
        })
        .collect()
}

fn json(p: &str) -> serde_json::Value {
    serde_json::from_slice(&crate::pack::read(p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap()
}

/// `pine_snow_a` belongs to `pine_snow`.
fn family(n: &str) -> &str {
    n.strip_suffix("_a").or(n.strip_suffix("_b")).or(n.strip_suffix("_c")).unwrap_or(n)
}

impl World {
    pub fn new(
        dev: &wgpu::Device,
        q: &wgpu::Queue,
        lay: &Layouts,
        s: &Stage,
        hills: &[[f32; 5]],
        look: &Look,
        night: bool,
        dash: Option<&wgpu::TextureView>,
    ) -> World {
        let snow = s.is_snow();
        let white = tex::upload(dev, q, &[vec![tex::Img { w: 1, h: 1, data: vec![255; 4] }]], false, false);
        let mut b = Build { dev, q, lay, white, dry: s.dry(), dash, v: vec![], i: vec![], mats: vec![], skin: None };

        let names = s.trees.names;
        let mut files: Vec<String> = vec![];
        for n in names {
            let f = n.split('_').next().unwrap().to_string();
            if !files.contains(&f) {
                files.push(f);
            }
        }
        let mut paths: Vec<String> = files.iter().map(|f| format!("assets/veg/{f}.model")).collect();
        for p in ["veg/undergrowth", "veg/rocks", "veg/deadwood", "props/props", "props/people"] {
            paths.push(format!("assets/{p}.model"));
        }
        let (mut models, dressed): (Vec<Model>, _) = std::thread::scope(|sc| {
            let car = sc.spawn(|| Dressed::new(dev, q, look));
            let j: Vec<_> = paths.iter().map(|p| sc.spawn(move || Model::load(p))).collect();
            (j.into_iter().map(|j| j.join().unwrap()).collect(), car.join().unwrap())
        });
        let mut people = models.pop().unwrap();
        let mut props = models.pop().unwrap();
        let mut wood = models.pop().unwrap();
        let mut rocks = models.pop().unwrap();
        let mut under = models.pop().unwrap();

        // Trees and their flat pictures.
        let veg = |n: &str| if n.starts_with("leaf") { LEAF } else { BARK };
        let bases: Vec<usize> = models.iter_mut().map(|m| b.materials(m, veg, snow)).collect();
        let imp = json("assets/veg/impostors.json");
        let mut species: Vec<Species> = vec![];
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut albums = vec![];
        let mut trees = vec![];
        for n in names {
            let f = files.iter().position(|f| n.starts_with(f.as_str())).unwrap();
            let sap = TREES[*n].sap;
            let mut l = b.levels(&models[f], n, bases[f]);
            assert!(l.len() >= 2, "tree model {n}");
            if !sap {
                l[1] = b.light(&models[f], n, bases[f], super::thin::OFF);
            }
            let fair = if sap { l[0].clone() } else { b.light(&models[f], n, bases[f], super::thin::FAIR) };
            let (mut sp, mut row) = (0, 0);
            if !sap {
                let fam = family(n);
                sp = *index.entry(fam.to_string()).or_insert_with(|| {
                    let j = &imp[fam];
                    let cell = [0, 1].map(|i| j["cell"][i].as_u64().unwrap() as u32);
                    let album = Album::new(dev, cell, j["variants"].as_array().unwrap().len() as u32);
                    species.push(tree(&b, j, album.views(), if fam.contains("birch") { 0.8 } else { 0.5 }));
                    albums.push(album);
                    species.len() - 1
                });
                row = species[sp].rows[*n];
            }
            let l1 = l.swap_remove(1);
            trees.push(Tree { levels: [l.swap_remove(0), l1], fair, sap, species: sp, row });
        }

        // Undergrowth, stones and wood.
        let cover = |n: &str| if n.starts_with("leaf") { LEAF } else { COVER };
        let mut bushes = s.dry().then(|| Model::load("assets/veg/dry.model"));
        let mb = bushes.as_mut().map(|m| b.materials(m, |_| PROP, snow));
        let (mu, mr, mw) =
            (b.materials(&mut under, cover, snow), b.materials(&mut rocks, cover, snow), b.materials(&mut wood, cover, snow));
        let mut grown = |n: &str, light: bool| {
            b.plant(&under, n, mu, light)
                .or_else(|| b.plant(&rocks, n, mr, light))
                .or_else(|| b.plant(&wood, n, mw, light))
                .or_else(|| b.plant(bushes.as_ref()?, n, mb?, light))
        };
        // Those of a desert are only there.
        let plant_mesh = plants::KINDS.iter().map(|n| grown(n, false).unwrap_or_default()).collect();
        let plant_light = plants::KINDS
            .iter()
            .map(|n| {
                // Stones and wood have lighter models of their own.
                let less = n.replace("LOD1", "LOD2").replace("LOD0", "LOD1");
                grown(&less, true).or_else(|| grown(n, true)).unwrap_or_default()
            })
            .collect();

        // Props and rocks.
        let mp = b.materials(&mut props, |_| PROP, snow);
        let sizes: HashMap<String, f32> = json("assets/props/manifest.json")["props"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let m = p["size"].as_array().unwrap().iter().fold(0.0, |m, v| f64::max(m, v.as_f64().unwrap()));
                (p["name"].as_str().unwrap().to_string(), m as f32)
            })
            .collect();
        let names: std::collections::BTreeSet<&str> = s.items.iter().map(|i| i.name).collect();
        let mut homes = super::homes::model(&names.into_iter().filter_map(crate::stage::homes::find).collect::<Vec<_>>());
        let mh = b.materials(&mut homes, |_| PROP, snow);
        let range = |r: f32| {
            let r = r.max(0.35);
            [(r * 11.0 + 7.0).clamp(12.0, 90.0), (r * 42.0 + 20.0).clamp(45.0, 330.0), (r * 240.0 + 60.0).clamp(140.0, 2600.0)]
        };
        let mut groups: Vec<Group> = vec![];
        let mut by_name: HashMap<&str, usize> = HashMap::new();
        let mut items = HashMap::new();
        for (i, it) in s.items.iter().enumerate() {
            let g = *by_name.entry(it.name).or_insert_with(|| {
                let home = crate::stage::homes::find(it.name);
                let mut levels = if home.is_some() { b.levels(&homes, it.name, mh) } else { b.levels(&props, it.name, mp) };
                assert!(!levels.is_empty(), "prop model {}", it.name);
                if it.name == "gantry_finish" {
                    for n in ["gantry_finish_screen_F", "gantry_finish_screen_B"] {
                        let m = b.node(&props, n, mp).unwrap_or_default();
                        levels.iter_mut().for_each(|l| l.extend(m.iter().copied()));
                    }
                }
                let wire = it.name == "wire";
                let size = home.map_or(sizes.get(it.name).copied().unwrap_or(1.0), |h| f64::max(h.half[0] * 2.0, h.high) as f32) * it.scale as f32;
                groups.push(Group {
                    levels,
                    list: vec![],
                    range: if wire { [60.0, 200.0, 420.0] } else { range(size * 0.5) },
                    cast: !wire && !it.name.contains("tape"),
                });
                groups.len() - 1
            });
            let m = it.pose();
            items.insert(i, (g, groups[g].list.len()));
            groups[g].list.push(Placed { m, p: m.w_axis.truncate() });
        }
        // Large ones are seen from further away than small ones.
        let mut sizes: HashMap<(&str, i32), usize> = HashMap::new();
        for r in &s.rocks {
            let class = r.scale.log2().round() as i32;
            let g = *sizes.entry((r.name, class)).or_insert_with(|| {
                let levels = b.levels(&rocks, r.name, mr);
                groups.push(Group { levels, list: vec![], range: range(2f32.powi(class) * 0.6), cast: true });
                groups.len() - 1
            });
            let m = r.pose();
            groups[g].list.push(Placed { m, p: m.w_axis.truncate() });
        }

        // Spectators.
        let mc = b.materials(&mut people, |_| CROWD, snow);
        let mut crowd = HashMap::new();
        for p in &s.people {
            crowd.entry(p.variant).or_insert_with(|| b.levels(&people, &PEOPLE[p.variant].n, mc));
        }
        let people = (!s.people.is_empty()).then(|| {
            let sp = flat(&b, &json("assets/props/impostors.json")["people"], "assets/props", 0.0, [1.0, 1.0]);
            let data: Vec<[f32; 8]> = s
                .people
                .iter()
                .map(|p| {
                    let v = sp.size[p.variant];
                    [
                        p.x as f32, p.y as f32 + v[2], p.z as f32, p.scale as f32, p.variant as f32, p.yaw as f32, v[0], v[1],
                    ]
                })
                .collect();
            species.push(sp);
            (species.len() - 1, buffer(dev, &data, wgpu::BufferUsages::VERTEX), data.len() as u32)
        });

        // Trees by square.
        let half = s.size.map(|v| (v / 2.0) as f32);
        let [cells, cells_z] = s.size.map(|v| (v as f32 / CELL).ceil() as usize);
        let t = &s.trees.data;
        let cell = |v: f32, half: f32, n: usize| (((v + half) / CELL).floor().max(0.0) as usize).min(n - 1);
        let key = |i: usize| cell(t[i][2], half[1], cells_z) * cells + cell(t[i][0], half[0], cells);
        let mut cell_at = vec![0u32; cells * cells_z + 1];
        let mut cell_y = vec![[1e9f32, -1e9f32]; cells * cells_z];
        for i in 0..t.len() {
            let k = key(i);
            cell_at[k + 1] += 1;
            cell_y[k] = [cell_y[k][0].min(t[i][1]), cell_y[k][1].max(t[i][1])];
        }
        for k in 0..cells * cells_z {
            cell_at[k + 1] += cell_at[k];
        }
        let mut next = cell_at.clone();
        let mut cell_ix = vec![0u32; t.len()];
        for i in 0..t.len() {
            let k = key(i);
            cell_ix[next[k] as usize] = i as u32;
            next[k] += 1;
        }
        let deep = behind(s, |i| !trees[s.trees.kind[i] as usize].sap);
        const BLOCK: usize = 5;
        let mut far = vec![];
        let mut stands = HashMap::new();
        let mut data: Vec<[f32; 8]> = vec![];
        for y in (0..cells_z).step_by(BLOCK) {
            for x in (0..cells).step_by(BLOCK) {
                let mut sort: BTreeMap<usize, Vec<([f32; 8], u32)>> = BTreeMap::new();
                let (mut lo, mut hi) = (1e9f32, -1e9f32);
                for a in y..(y + BLOCK).min(cells_z) {
                    for c in x..(x + BLOCK).min(cells) {
                        let k = a * cells + c;
                        for i in &cell_ix[cell_at[k] as usize..cell_at[k + 1] as usize] {
                            let tr = &trees[s.trees.kind[*i as usize] as usize];
                            if !tr.sap {
                                sort.entry(tr.species).or_default().push((flat_inst(&t[*i as usize], tr, &species, deep[*i as usize]), *i));
                            }
                        }
                        lo = lo.min(cell_y[k][0]);
                        hi = hi.max(cell_y[k][1]);
                    }
                }
                let at = |v: usize, k: usize| v as f32 * CELL - half[k];
                for (sp, l) in sort {
                    far.push(FarChunk {
                        species: sp,
                        range: data.len() as u32..(data.len() + l.len()) as u32,
                        lo: Vec3::new(at(x, 0) - 5.0, lo - 1.0, at(y, 1) - 5.0),
                        hi: Vec3::new(at(x + BLOCK, 0) + 5.0, hi + 28.0, at(y + BLOCK, 1) + 5.0),
                    });
                    for (v, i) in l {
                        stands.insert(i, data.len() as u32);
                        data.push(v);
                    }
                }
            }
        }
        // Those on the hills around are only ever seen from far away. They are the same mix as those by the road.
        let mut parts: BTreeMap<(i32, i32, usize), Vec<[f32; 8]>> = BTreeMap::new();
        let first_hill = far.len();
        let young: Vec<bool> = trees.iter().map(|t| t.sap).collect();
        let grown: Vec<usize> = s.trees.kind.iter().map(|k| *k as usize).filter(|k| !trees[*k].sap).step_by(37).collect();
        for (i, p) in hills.iter().enumerate().filter(|_| !grown.is_empty()) {
            let tr = &trees[grown[i * 7 % grown.len()]];
            parts.entry(((p[0] / 400.0).floor() as i32, (p[2] / 400.0).floor() as i32, tr.species)).or_default().push(flat_inst(p, tr, &species, 1.0));
        }
        for ((_, _, species), mut l) in parts {
            // In no order, so that any part of them is spread over all of the place.
            l.sort_by_key(|v| v[5].to_bits().wrapping_mul(0x9e37_79b1));
            let low = |c: usize| l.iter().map(|v| v[c]).fold(f32::MAX, f32::min);
            let top = |c: usize| l.iter().map(|v| v[c]).fold(f32::MIN, f32::max);
            far.push(FarChunk {
                species,
                range: data.len() as u32..(data.len() + l.len()) as u32,
                lo: Vec3::new(low(0) - 6.0, low(1) - 1.0, low(2) - 6.0),
                hi: Vec3::new(top(0) + 6.0, top(1) + 32.0, top(2) + 6.0),
            });
            data.extend(l);
        }
        let far_buf = buffer(dev, &data, wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST);
        let car_mats = b.mats.len();
        let (car, skin) = dressed.build(&mut b, night);
        let vb = buffer(dev, &b.v, wgpu::BufferUsages::VERTEX);
        let ib = buffer(dev, &b.i, wgpu::BufferUsages::INDEX);
        let camera = Camera::new(dev, q, &lay.mesh);
        for (i, a) in albums.iter().enumerate() {
            // Not every stage has all of a kind.
            let who: Vec<_> = (0..species[i].size.len())
                .map(|r| Sitter {
                    mesh: trees.iter().find(|t: &&Tree| !t.sap && t.species == i && t.row == r).map_or(&[], |t| &t.levels[1]),
                    size: species[i].size[r],
                })
                .collect();
            camera.take(a, &b.mats, &vb, &ib, &who);
        }
        World {
            vb,
            ib,
            mats: b.mats,
            car_mats,
            species,
            far_buf,
            stands,
            deep,
            down: Default::default(),
            far,
            hills: first_hill,
            people,
            trees,
            cells,
            cells_z,
            cell_at,
            cell_ix,
            cell_y,
            half,
            groups,
            items,
            flying: vec![],
            falling: HashMap::new(),
            lying: Default::default(),
            crowd,
            saps: (0..s.trees.kind.len() as u32).filter(|i| young[s.trees.kind[*i as usize] as usize]).collect(),
            plants: Plants::new(s),
            plant_mesh,
            plant_light,
            car,
            skin,
            shrink: [1.0; 2],
            seed: 1,
        }
    }

    /// Puts another car, or the same in other colours, in the place of this one.
    pub fn change_car(
        &mut self,
        dev: &wgpu::Device,
        q: &wgpu::Queue,
        lay: &Layouts,
        d: Dressed,
        night: bool,
        dash: Option<&wgpu::TextureView>,
    ) {
        self.mats.truncate(self.car_mats);
        (self.car, self.skin) = self.dress(dev, q, lay, d, night, dash);
    }
    /// The same car begins to turn into other paint.
    pub fn repaint(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, lay: &Layouts, p: Paint) {
        self.fade(dev, q, lay, FADE);
        if let (Some(s), Some(v)) = (&mut self.skin, p.view) {
            s.next = Some((v, 0.0));
            s.mix(q, 0.0);
            self.mats[s.mat].bind = s.bind(dev, lay);
        }
    }
    pub fn fading(&self) -> bool {
        self.skin.as_ref().is_some_and(|s| s.next.is_some())
    }
    pub fn fade(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, lay: &Layouts, dt: f32) {
        let Some(s) = &mut self.skin else { return };
        let Some((v, t)) = &mut s.next else { return };
        *t += dt / FADE;
        let t = *t;
        if t < 1.0 {
            return s.mix(q, t * t * (3.0 - 2.0 * t));
        }
        (s.base, s.next) = (v.clone(), None);
        s.mix(q, 0.0);
        self.mats[s.mat].bind = s.bind(dev, lay);
    }
    fn dress(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, lay: &Layouts, d: Dressed, night: bool, dash: Option<&wgpu::TextureView>) -> (Body, Option<Skin>) {
        let white = tex::upload(dev, q, &[vec![tex::Img { w: 1, h: 1, data: vec![255; 4] }]], false, false);
        let mats = std::mem::take(&mut self.mats);
        let mut b = Build { dev, q, lay, white, dry: false, dash, v: vec![], i: vec![], mats, skin: None };
        let car = d.build(&mut b, night);
        self.mats = b.mats;
        car
    }

    /// What a second drive on this stage needs for itself.
    pub fn other(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, lay: &Layouts, d: Dressed, night: bool, dash: Option<&wgpu::TextureView>) -> Own {
        let mine = self.mats.split_off(self.car_mats);
        let (car, skin) = self.dress(dev, q, lay, d, night, dash);
        let mats = self.mats.split_off(self.car_mats);
        self.mats.extend(mine);
        Own {
            car,
            skin,
            mats,
            lists: self.groups.iter().map(|g| g.list.clone()).collect(),
            flying: self.flying.clone(),
            falling: self.falling.clone(),
            lying: self.lying.clone(),
            shrink: [1.0; 2],
        }
    }
    pub fn swap(&mut self, o: &mut Own) {
        use std::mem::swap;
        let mats = self.mats.split_off(self.car_mats);
        self.mats.append(&mut o.mats);
        o.mats = mats;
        swap(&mut self.car, &mut o.car);
        swap(&mut self.skin, &mut o.skin);
        self.groups.iter_mut().zip(&mut o.lists).for_each(|(g, l)| swap(&mut g.list, l));
        swap(&mut self.flying, &mut o.flying);
        swap(&mut self.falling, &mut o.falling);
        swap(&mut self.lying, &mut o.lying);
        swap(&mut self.shrink, &mut o.shrink);
    }

    /// Head lamp positions in the car's frame.
    pub fn lamps(&self) -> [Vec3; 2] {
        self.car.lamps
    }

    pub fn exhausts(&self) -> &[Vec3] {
        &self.car.exhausts
    }

    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16777216.0
    }

    /// Reacts to something being knocked over.
    pub fn hit(&mut self, s: &Stage, e: &EventKind) {
        let EventKind::Hit { solid: Some(id), launch: Some(l), spin, .. } = e else { return };
        match s.solids[*id].kind {
            SolidKind::Prop(i) => {
                if !self.lying.insert(i) {
                    return;
                }
                let Some(&(group, at)) = self.items.get(&i) else { return };
                let l = l.map(|v| v as f32);
                let up = l[1].max(0.5 + 0.12 * l[0].hypot(l[2]));
                let (scale, q, _) = self.groups[group].list[at].m.to_scale_rotation_translation();
                self.flying.push(Flying {
                    group,
                    at,
                    v: Vec3::new(l[0], up, l[2]),
                    q,
                    w: Vec3::from(spin.map(|v| v as f32)),
                    r: 0.12,
                    scale,
                    t: 0.0,
                });
            }
            SolidKind::Tree(i) => {
                let d = Vec3::new(l[2] as f32, 0.0, -l[0] as f32).normalize_or(Vec3::X);
                self.falling.entry(i).or_insert(Falling { axis: d, a: 0.0, w: 1.5 });
            }
            SolidKind::Rock => {}
        }
    }

    pub fn animate(&mut self, s: &Stage, dt: f32) {
        for f in self.falling.values_mut() {
            f.w += 5.4 * dt;
            f.a = (f.a + f.w * dt).min(1.42);
        }
        let mut k = 0;
        while k < self.flying.len() {
            let kick = self.rand();
            let f = &mut self.flying[k];
            let p = &mut self.groups[f.group].list[f.at];
            if f.t == 0.0 {
                f.w.y += (kick - 0.5) * 2.0;
            }
            f.t += dt;
            f.v.y -= 9.81 * dt;
            p.p += f.v * dt;
            let h = s.ground(p.p.x as f64, p.p.z as f64).h as f32;
            if p.p.y < h + f.r * 0.4 {
                p.p.y = h + f.r * 0.4;
                if f.v.y < 0.0 {
                    f.v.y *= -0.28;
                }
                let d = (-5.0 * dt).exp();
                f.v.x *= d;
                f.v.z *= d;
                f.w *= (-4.0 * dt).exp();
            }
            let w = f.w.length();
            if w > 0.001 {
                f.q = Quat::from_axis_angle(f.w / w, (w * dt).min(1.0)) * f.q;
            }
            p.m = Mat4::from_scale_rotation_translation(f.scale, f.q.normalize(), p.p);
            if f.t > 7.0 || (f.t > 1.2 && f.v.length() < 0.12 && w < 0.2) {
                self.flying.swap_remove(k);
            } else {
                k += 1;
            }
        }
    }

    /// Something is falling over or flying.
    pub fn stirs(&self) -> bool {
        !self.flying.is_empty() || self.falling.values().any(|f| f.a < 1.42)
    }

    /// What is lying about, and where.
    pub fn mess(&self) -> Mess {
        let at = |i: &usize| self.items.get(i).map(|&(g, k)| (*i, self.groups[g].list[k].p, self.groups[g].list[k].m));
        Mess { flying: self.flying.clone(), falling: self.falling.clone(), lying: self.lying.iter().filter_map(at).collect() }
    }
    pub fn lay(&mut self, s: &Stage, m: Mess) {
        self.reset(s);
        (self.flying, self.falling) = (m.flying, m.falling);
        for (i, p, t) in m.lying {
            let (g, k) = self.items[&i];
            (self.groups[g].list[k].p, self.groups[g].list[k].m) = (p, t);
            self.lying.insert(i);
        }
    }

    /// Puts everything back up.
    pub fn reset(&mut self, s: &Stage) {
        self.flying.clear();
        self.falling.clear();
        for i in std::mem::take(&mut self.lying) {
            let it = &s.items[i];
            if let Some(&(g, k)) = self.items.get(&i) {
                let m = it.pose();
                let p = &mut self.groups[g].list[k];
                p.m = m;
                p.p = m.w_axis.truncate();
            }
        }
    }

    /// Takes away the flat pictures of trees that were knocked over, and gives back those put up again.
    pub fn fell(&mut self, q: &wgpu::Queue, s: &Stage) {
        let set = |i: usize, k: f32| {
            if let Some(at) = self.stands.get(&(i as u32)) {
                q.write_buffer(&self.far_buf, *at as u64 * 32 + 12, bytemuck::bytes_of(&k));
            }
        };
        for i in self.falling.keys().filter(|i| !self.down.contains(i)) {
            set(*i, 0.0);
        }
        for i in self.down.iter().filter(|i| !self.falling.contains_key(i)) {
            set(*i, s.trees.data[*i][3]);
        }
        if self.down.len() != self.falling.len() || !self.falling.keys().all(|i| self.down.contains(i)) {
            self.down = self.falling.keys().copied().collect();
        }
    }

    fn tree(&self, s: &Stage, i: usize) -> [[f32; 4]; 3] {
        let [x, y, z, k, yaw] = s.trees.data[i];
        let q = match self.falling.get(&i) {
            Some(f) => Quat::from_axis_angle(f.axis, f.a) * Quat::from_rotation_y(yaw),
            None => Quat::from_rotation_y(yaw),
        };
        rows(&Mat4::from_scale_rotation_translation(Vec3::splat(k), q, Vec3::new(x, y, z)))
    }

    /// Fills the lists for a frame. `cast` holds the centre and reach of each shadow
    /// map that is drawn.
    pub fn gather(
        &mut self,
        s: &Stage,
        car: Option<&Vehicle>,
        tread: &super::tread::Tread,
        eye: &Sight,
        sun: Vec3,
        cast: [Option<(Vec3, f32)>; 2],
        fill: bool,
        out: &mut Lists,
    ) -> [f32; 3] {
        *out = Lists::default();
        let (cx, cz) = (eye.pos.x, eye.pos.z);
        let zoom = eye.zoom;
        // Each tree changes at a distance of its own around these (see `treeNear` in the shader).
        let near = (LIGHT / zoom).min(74.0) * self.shrink[0];
        let mid = ((FLAT / zoom).min(150.0) * self.shrink[1]).max(near * 1.6);
        let count = [self.cells, self.cells_z];
        let cell = |v: f32, k: usize| ((v + self.half[k]) / CELL).floor().clamp(0.0, (count[k] - 1) as f32) as usize;
        let n = self.trees.len();
        let mut lv: [Vec<Vec<u32>>; 2] = [vec![vec![]; n], vec![vec![]; n]];
        let far = mid / DEEP[0];
        for y in cell(cz - far, 1)..=cell(cz + far, 1) {
            for x in cell(cx - far, 0)..=cell(cx + far, 0) {
                let k = y * self.cells + x;
                let a = Vec3::new(x as f32 * CELL - self.half[0] - 4.0, self.cell_y[k][0] - 1.0, y as f32 * CELL - self.half[1] - 4.0);
                let b = Vec3::new(a.x + CELL + 8.0, self.cell_y[k][1] + 27.0, a.z + CELL + 8.0);
                if self.cell_at[k] == self.cell_at[k + 1] || !eye.shows(a, b) {
                    continue;
                }
                for i in &self.cell_ix[self.cell_at[k] as usize..self.cell_at[k + 1] as usize] {
                    let t = &s.trees.data[*i as usize];
                    if self.falling.contains_key(&(*i as usize)) {
                        continue;
                    }
                    let d = eye.away(t[0], t[2], self.deep[*i as usize]);
                    let flat = d.min((t[0] - cx).hypot(t[2] - cz) * zoom / BLUR * mid);
                    let kind = s.trees.kind[*i as usize] as usize;
                    if d < near * 1.2 {
                        lv[0][kind].push(*i);
                    }
                    if d > near * 0.8 && flat < mid + 1.0 && !self.trees[kind].sap {
                        lv[1][kind].push(*i);
                    }
                }
            }
        }
        // Young ones have no flat picture: the model shrinks far away.
        for i in &self.saps {
            let t = &s.trees.data[*i as usize];
            let p = Vec3::new(t[0], t[1], t[2]);
            if self.falling.contains_key(&(*i as usize)) {
                continue;
            }
            let d = (t[0] - cx).hypot(t[2] - cz);
            if eye.away(t[0], t[2], self.deep[*i as usize]) > near * 0.8 && d < mid * 4.5 && eye.sees(p - Vec3::new(2.5, 1.0, 2.5), p + Vec3::new(2.5, 10.0, 2.5)) {
                lv[1][s.trees.kind[*i as usize] as usize].push(*i);
            }
        }
        for (l, limit) in [(0, 260), (1, 2000)] {
            let count: usize = lv[l].iter().map(|v| v.len()).sum();
            self.shrink[l] = if count > limit { self.shrink[l] * 0.95 } else { (self.shrink[l] * 1.015).min(1.0) };
            for k in 0..n {
                if lv[l][k].is_empty() {
                    continue;
                }
                // Those that are not just changing first (see `treeNear`, `treeFar`), and of each the nearest: they hide much of the others.
                let mut still = 0;
                lv[l][k].sort_by_cached_key(|i| {
                    let t = &s.trees.data[*i as usize];
                    let far = (t[0] - cx).hypot(t[2] - cz);
                    let d = eye.away(t[0], t[2], self.deep[*i as usize]) * zoom;
                    let [near, mid] = [near * zoom, mid * zoom];
                    let calm = if l == 0 { d < near * 0.8 } else { d > near * 1.2 && d.min(far * zoom / BLUR * mid) < mid * 0.67 };
                    still += calm as u32;
                    (!calm, (far * 8.0) as u32)
                });
                let a = out.inst.len() as u32;
                let mode = if l == 1 && self.trees[k].sap { 4.0 } else { l as f32 + 1.0 };
                out.inst.extend(lv[l][k].iter().map(|i| Inst { m: self.tree(s, *i as usize), ex: [mode, self.deep[*i as usize], 0., 0.] }));
                let r = a..out.inst.len() as u32;
                for g in if l == 0 && eye.half { &self.trees[k].fair } else { &self.trees[k].levels[l] } {
                    if self.mats[g.mat].pass == Pass::Solid && !self.trees[k].sap {
                        out.draws.push(Draw { geo: *g, inst: r.start..r.start + still, fades: false });
                        out.draws.push(Draw { geo: *g, inst: r.start + still..r.end, fades: true });
                    } else {
                        out.draws.push(Draw { geo: *g, inst: r.clone(), fades: true });
                    }
                }
            }
        }
        out.draws.retain(|d| !d.inst.is_empty());
        let away = |f: &FarChunk| gap(f.lo, f.hi, eye.pos);
        // Those knocked over have no flat picture that would show them lying.
        for i in self.falling.keys() {
            let t = &s.trees.data[*i];
            let p = Vec3::new(t[0], t[1], t[2]);
            let d = p.distance(eye.pos) * zoom;
            if d < 900.0 && eye.sees(p - Vec3::splat(28.0), p + Vec3::splat(28.0)) {
                let a = out.inst.len() as u32;
                out.inst.push(Inst { m: self.tree(s, *i), ex: [0.0; 4] });
                let l = (d > LIGHT) as usize;
                out.draws.extend(self.trees[s.trees.kind[*i] as usize].levels[l].iter().map(|g| Draw { geo: *g, inst: a..a + 1, fades: false }));
            }
        }
        for (i, f) in self.far.iter().enumerate() {
            if away(f) * zoom > if i < self.hills { 3400.0 } else { 7000.0 } || !eye.shows(f.lo, f.hi) {
                continue;
            }
            let murk = eye.murk(f.lo, f.hi);
            // On the hills around, where woods are painted on the ground, they get fewer as they fade.
            let part = if i < self.hills { (murk < GONE) as u8 as f32 } else { ((3.0 - murk) / 1.4).clamp(0.0, 1.0) };
            let n = (f.range.len() as f32 * part) as u32;
            if n > 0 {
                out.far.push((i, n));
            }
        }
        // The nearest first: they hide much of the others.
        out.far.sort_by_cached_key(|(i, _)| away(&self.far[*i]) as u32);

        // Tree shadows: models close by, flat pictures farther away.
        let flat_sun = Vec3::new(sun.x, 0.0, sun.z).normalize();
        let reach = (24.0 / (sun.y / sun.x.hypot(sun.z))).min(110.0);
        let falls = |p: Vec3, c: Vec3, r: f32| {
            let d = p - c;
            let a = d.dot(flat_sun);
            (d.z * flat_sun.x - d.x * flat_sun.z).abs() < r + 4.0 && a > -r - 4.0 && a < r + reach
        };
        for (l, (c, r)) in cast.iter().enumerate().filter_map(|(l, c)| Some((l, c.as_ref()?))) {
            let r = if l == 0 { r * 1.2 + 15.0 } else { r * 1.05 };
            let w = (r + reach) * 1.2;
            let mut full: Vec<Vec<u32>> = vec![vec![]; n];
            let mut thin: BTreeMap<usize, Vec<[f32; 8]>> = BTreeMap::new();
            for y in cell(c.z - w, 1)..=cell(c.z + w, 1) {
                for x in cell(c.x - w, 0)..=cell(c.x + w, 0) {
                    let k = y * self.cells + x;
                    for i in &self.cell_ix[self.cell_at[k] as usize..self.cell_at[k + 1] as usize] {
                        let t = &s.trees.data[*i as usize];
                        let p = Vec3::new(t[0], 0.0, t[2]);
                        if !falls(p, *c, r) {
                            continue;
                        }
                        let kind = s.trees.kind[*i as usize] as usize;
                        let tr = &self.trees[kind];
                        let close = l == 0 && (t[0] - cx).hypot(t[2] - cz) < 30.0;
                        if close || self.falling.contains_key(&(*i as usize)) {
                            full[kind].push(*i);
                        } else if !tr.sap {
                            thin.entry(tr.species).or_default().push(flat_inst(t, tr, &self.species, 0.0));
                        } else if l == 0 {
                            full[kind].push(*i);
                        }
                    }
                }
            }
            for (k, list) in full.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                let a = out.inst.len() as u32;
                out.inst.extend(list.iter().map(|i| Inst { m: self.tree(s, *i as usize), ex: [0.0; 4] }));
                let r = a..out.inst.len() as u32;
                out.shadow[l].extend(self.trees[k].levels[1].iter().map(|g| Draw { geo: *g, inst: r.clone(), fades: false }));
            }
            for (sp, list) in thin {
                let a = out.flat.len() as u32;
                out.flat.extend(list);
                out.flat_draws[l].push((sp, a..out.flat.len() as u32));
            }
        }

        // Props, rocks.
        let add = |out: &mut Lists, mesh: &Mesh, list: Vec<Inst>, shadow: [bool; 2], seen: bool| {
            if list.is_empty() {
                return;
            }
            let a = out.inst.len() as u32;
            out.inst.extend(list);
            let r = a..out.inst.len() as u32;
            for g in mesh {
                for l in 0..2 {
                    if shadow[l] && self.mats[g.mat].pass != Pass::Glass {
                        out.shadow[l].push(Draw { geo: *g, inst: r.clone(), fades: false });
                    }
                }
                if seen {
                    out.draws.push(Draw { geo: *g, inst: r.clone(), fades: false });
                }
            }
        };
        for g in &self.groups {
            let mut l: [Vec<Inst>; 3] = Default::default();
            for p in &g.list {
                let d = p.p.distance(eye.pos) * zoom;
                if d > g.range[2] {
                    continue;
                }
                let k = if d < g.range[0] { 0 } else if d < g.range[1] { 1 } else { 2 };
                l[k.min(g.levels.len() - 1)].push(Inst { m: rows(&p.m), ex: [0.0; 4] });
            }
            for (k, l) in l.into_iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                add(out, &g.levels[k], l, [g.cast && k < 2; 2], true);
            }
        }

        // People turn towards the car.
        let mut who: BTreeMap<(usize, usize), Vec<Inst>> = BTreeMap::new();
        for p in &s.people {
            let d = (p.x as f32 - cx).hypot(p.z as f32 - cz) * zoom;
            if d > 55.0 {
                continue;
            }
            let mut yaw = p.yaw;
            if let Some(c) = car {
                let (dx, dz) = (c.pos[0] - p.x, c.pos[2] - p.z);
                let e = atan2(dx, dz) - yaw;
                yaw += clamp(atan2(sin(e), cos(e)), -1.1, 1.1) * f64::max(0.0, 1.0 - hypot2(dx, dz) / 70.0);
            }
            let l = if d < 13.0 { 0 } else { self.crowd[&p.variant].len() - 1 };
            let m = Mat4::from_scale_rotation_translation(
                Vec3::splat(p.scale as f32),
                Quat::from_rotation_y(yaw as f32),
                Vec3::new(p.x as f32, p.y as f32, p.z as f32),
            );
            who.entry((p.variant, l)).or_default().push(Inst { m: rows(&m), ex: [0.0; 4] });
        }
        for ((v, l), list) in who {
            add(out, &self.crowd[&v][l], list, [true, false], true);
        }

        // Undergrowth.
        let mut grow: [Vec<Vec<Inst>>; 2] = [0; 2].map(|_| vec![vec![]; self.plant_mesh.len()]);
        let k = eye.low as f64;
        self.plants.around(s, eye, plants::REACH / k, k, if fill { 400 } else { 6 }, |v, kind, l| {
            let lie = kind < plants::STIFF && tread.knows(v.at);
            if !v.shown && !plants::casts(kind) {
                return;
            }
            // The whole part of `ex.x` says how it fades, the rest how many kilometres it is seen.
            grow[(v.near * k > if eye.half { plants::SOON } else { plants::LIGHT }) as usize][kind].extend(l.iter().map(|(far, m)| {
                let [x, z, up] = if lie { tread.bent(m[0][3], m[2][3]) } else { [0.0; 3] };
                Inst { m: *m, ex: [3.0 + far / 1000.0, x, z, up] }
            }));
        });
        for (l, mesh) in grow.into_iter().zip([&self.plant_mesh, &self.plant_light]) {
            for (k, l) in l.into_iter().enumerate() {
                add(out, &mesh[k], l, [plants::casts(k), false], true);
            }
        }

        [near * zoom, mid * zoom, zoom]
    }
}

/// What throws a shadow that is seen from far away: grown trees as flat pictures, and houses.
pub struct Casts {
    /// By species: place, height, and how it is drawn.
    flat: BTreeMap<usize, Vec<(Vec3, f32, [f32; 8])>>,
    solid: Vec<(Mesh, Vec<Placed>)>,
}
type Drawn<T, K> = (Vec<T>, Vec<(K, std::ops::Range<u32>)>);
impl Casts {
    /// Those for which `near` holds, given a place and a size, ready to be drawn.
    pub fn near(&self, near: impl Fn(Vec3, f32) -> bool) -> (Drawn<[f32; 8], usize>, Drawn<Inst, Geo>) {
        let (mut flat, mut solid): (Drawn<_, _>, Drawn<_, _>) = Default::default();
        for (sp, l) in &self.flat {
            let a = flat.0.len() as u32;
            flat.0.extend(l.iter().filter(|(p, r, _)| near(*p, *r)).map(|t| t.2));
            flat.1.push((*sp, a..flat.0.len() as u32));
        }
        for (mesh, l) in &self.solid {
            let a = solid.0.len() as u32;
            solid.0.extend(l.iter().filter(|p| near(p.p, 20.0)).map(|p| Inst { m: rows(&p.m), ex: [0.0; 4] }));
            let r = a..solid.0.len() as u32;
            if !r.is_empty() {
                solid.1.extend(mesh.iter().map(|g| (*g, r.clone())));
            }
        }
        flat.1.retain(|(_, r)| !r.is_empty());
        (flat, solid)
    }
}
impl World {
    pub fn casts(&self, s: &Stage) -> Casts {
        let mut flat: BTreeMap<usize, Vec<_>> = BTreeMap::new();
        for (t, k) in s.trees.data.iter().zip(&s.trees.kind) {
            let tr = &self.trees[*k as usize];
            if !tr.sap {
                let v = flat_inst(t, tr, &self.species, 0.0);
                flat.entry(tr.species).or_default().push((Vec3::new(t[0], t[1], t[2]), v[6] * t[3] / 2.0, v));
            }
        }
        // Small things are not even drawn where these shadows begin.
        let large = self.groups.iter().filter(|g| g.cast && g.range[2] > 200.0);
        Casts { flat, solid: large.map(|g| (g.levels[1.min(g.levels.len() - 1)].clone(), g.list.clone())).collect() }
    }
}

/// How much each tree is hidden from the road by others: 0 for the first row and those alone in a field,
/// 1 for those with two or more before them.
fn behind(s: &Stage, tall: impl Fn(usize) -> bool) -> Vec<f32> {
    const SIDE: f32 = 8.0;
    let t = &s.trees.data;
    let key = |x: f32, z: f32| ((x / SIDE).floor() as i32, (z / SIDE).floor() as i32);
    let mut near: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
    for (_, v) in t.iter().enumerate().filter(|(i, _)| tall(*i)) {
        near.entry(key(v[0], v[2])).or_default().push(Vec2::new(v[0], v[2]));
    }
    t.iter()
        .map(|v| {
            let g = s.ground(v[0] as f64, v[2] as f64);
            if g.s < 0.0 {
                return 1.0;
            }
            let (k, a) = (g.s as usize, Vec2::new(v[0], v[2]));
            let way = Vec2::new(s.x[k], s.z[k]) - a;
            let (l, way) = (way.length(), way.normalize_or_zero());
            let ((x0, z0), (x1, z1)) = (key(v[0], v[2]), key(s.x[k], s.z[k]));
            let mut n = 0;
            for x in x0.min(x1) - 1..=x0.max(x1) + 1 {
                for z in z0.min(z1) - 1..=z0.max(z1) + 1 {
                    n += near.get(&(x, z)).map_or(0, |c| {
                        c.iter().filter(|p| (1.0..l).contains(&(**p - a).dot(way)) && (**p - a).perp_dot(way).abs() < 2.5).count()
                    });
                    if n > 1 {
                        return 1.0;
                    }
                }
            }
            n as f32 / 2.0
        })
        .collect()
}

fn flat_inst(t: &[f32; 5], tr: &Tree, sp: &[Species], deep: f32) -> [f32; 8] {
    let v = sp[tr.species].size[tr.row];
    [t[0], t[1] + v[2] * t[3], t[2], t[3], tr.row as f32 + deep * 0.4, t[4], v[0], v[1]]
}

fn buffer<T: Pod>(dev: &wgpu::Device, d: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let empty = [0u8; 64];
    dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: if d.is_empty() { &empty } else { bytemuck::cast_slice(d) },
        usage,
    })
}

fn flat(b: &Build, j: &serde_json::Value, dir: &str, trans: f32, q: [f32; 2]) -> Species {
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let load = |k: &str, srgb: bool| {
        let i = tex::load(format!("{dir}/{}", j[k].as_str().unwrap()));
        tex::upload(b.dev, b.q, &[tex::thrifty(b.dev, tex::mips(i, srgb))], srgb, false)
    };
    let (c, n) = (load("color", true), load("normal", false));
    let u = [[f(&j["cols"]), f(&j["rows"]), j["blocks"].as_f64().unwrap_or(1.0) as f32, trans], [q[0], q[1], 0.0, 0.0]];
    card(b, j, [&c, &n, &b.white], u)
}
/// A tree from an album.
fn tree(b: &Build, j: &serde_json::Value, v: [wgpu::TextureView; 3], trans: f32) -> Species {
    let rows = j["variants"].as_array().unwrap().len() as f32;
    card(b, j, [&v[0], &v[1], &v[2]], [[SIDES as f32, rows, 1.0, trans], [0.0, 1.0, 0.0, 0.0]])
}
fn card(b: &Build, j: &serde_json::Value, [c, n, k]: [&wgpu::TextureView; 3], u: [[f32; 4]; 2]) -> Species {
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let ub = b.dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&u),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind = b.dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("flat"),
        layout: &b.lay.imp,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(c) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(n) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(k) },
            wgpu::BindGroupEntry { binding: 4, resource: ub.as_entire_binding() },
        ],
    });
    let v = j["variants"].as_array().unwrap();
    Species {
        bind,
        rows: v.iter().enumerate().map(|(i, v)| (v["name"].as_str().unwrap().to_string(), i)).collect(),
        size: v.iter().map(|v| [f(&v["width"]), f(&v["height"]), f(&v["y0"])]).collect(),
    }
}
