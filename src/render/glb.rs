//! Reader for the game's models: binary glTF, packed or plain.
use super::tex::{decode, Img};
use crate::pack;
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;
use std::path::Path;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
    pub col: [u8; 4],
}

pub struct Prim {
    pub verts: Vec<Vertex>,
    pub idx: Vec<u32>,
    pub mat: usize,
}
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub world: Mat4,
    pub mesh: Option<usize>,
}
#[derive(Clone, PartialEq)]
pub struct Mat {
    pub name: String,
    pub color: [f32; 4],
    pub rough: f32,
    pub metal: f32,
    pub coat: f32,
    pub emissive: f32,
    pub blend: bool,
    pub base: Option<usize>,
    pub normal: Option<usize>,
    /// Its pictures are in `assets/surfaces` under this name.
    pub surface: Option<String>,
}
pub struct Model {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Vec<Prim>>,
    pub mats: Vec<Mat>,
    pub images: Vec<Img>,
}

/// The names of all surfaces in a packed model.
pub fn surfaces(b: &[u8]) -> Vec<String> {
    let j = if b.starts_with(pack::MODEL) { pack::model(b).0 } else { pack::plain(b).0 };
    let all = j["materials"].as_array().into_iter().flatten().filter_map(|m| m["extras"]["surface"].as_str().map(String::from));
    all.collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

fn n(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}
fn floats<const N: usize>(v: &Value, d: [f32; N]) -> [f32; N] {
    v.as_array().map_or(d, |a| std::array::from_fn(|i| a[i].as_f64().unwrap() as f32))
}

struct Access<'a> {
    data: &'a [u8],
    stride: usize,
    kind: u64,
    norm: bool,
    /// Where the numbers start and how far they lie apart, when packed.
    low: Option<([f32; 3], f32)>,
    count: usize,
}
impl Access<'_> {
    fn get(&self, i: usize, c: usize) -> f32 {
        let v = self.raw(i, c);
        self.low.map_or(v, |(low, step)| low[c] + v * step)
    }
    fn raw(&self, i: usize, c: usize) -> f32 {
        let p = i * self.stride;
        let d = self.data;
        match self.kind {
            5126 => f32::from_le_bytes(d[p + c * 4..p + c * 4 + 4].try_into().unwrap()),
            5120 => {
                let v = d[p + c] as i8 as f32;
                if self.norm { (v / 127.0).max(-1.0) } else { v }
            }
            5121 => d[p + c] as f32 / if self.norm { 255.0 } else { 1.0 },
            5122 => {
                let v = i16::from_le_bytes([d[p + c * 2], d[p + c * 2 + 1]]) as f32;
                if self.norm { (v / 32767.0).max(-1.0) } else { v }
            }
            5123 => u16::from_le_bytes([d[p + c * 2], d[p + c * 2 + 1]]) as f32 / if self.norm { 65535.0 } else { 1.0 },
            _ => unreachable!("component type"),
        }
    }
    fn index(&self, i: usize) -> u32 {
        let p = i * self.stride;
        let d = self.data;
        match self.kind {
            5121 => d[p] as u32,
            5123 => u16::from_le_bytes([d[p], d[p + 1]]) as u32,
            _ => u32::from_le_bytes(d[p..p + 4].try_into().unwrap()),
        }
    }
}

impl Model {
    pub fn load(path: impl AsRef<Path>) -> Model {
        let p = path.as_ref();
        Self::read(&std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
    }
    pub fn read(b: &[u8]) -> Model {
        let (j, bin) = if b.starts_with(pack::MODEL) { pack::model(b) } else { pack::plain(b) };
        let view = |i: usize| {
            let v = &j["bufferViews"][i];
            let o = n(&v["byteOffset"]);
            (&bin[o..o + n(&v["byteLength"])], v["byteStride"].as_u64().map(|s| s as usize))
        };
        let access = |i: usize| {
            let a = &j["accessors"][i];
            let (size, comps) = pack::shape(a);
            let (d, s) = view(n(&a["bufferView"]));
            Access {
                data: &d[n(&a["byteOffset"])..],
                stride: s.unwrap_or(size * comps),
                kind: a["componentType"].as_u64().unwrap(),
                low: a["step"].as_f64().map(|s| (floats(&a["low"], [0.0; 3]), s as f32)),
                norm: a["normalized"].as_bool().unwrap_or(false),
                count: n(&a["count"]),
            }
        };
        let list = |k: &str| j[k].as_array().cloned().unwrap_or_default();
        let meshes = list("meshes")
            .iter()
            .map(|m| {
                m["primitives"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let a = &p["attributes"];
                        let get = |k: &str| a[k].as_u64().map(|i| access(i as usize));
                        let (pos, nrm, uv, col) =
                            (get("POSITION").unwrap(), get("NORMAL").unwrap(), get("TEXCOORD_0"), get("COLOR_0"));
                        let verts = (0..pos.count)
                            .map(|i| Vertex {
                                pos: std::array::from_fn(|c| pos.get(i, c)),
                                nrm: std::array::from_fn(|c| nrm.get(i, c)),
                                uv: uv.as_ref().map_or([0.0; 2], |u| std::array::from_fn(|c| u.get(i, c))),
                                col: col
                                    .as_ref()
                                    .map_or([255; 4], |u| std::array::from_fn(|c| (u.get(i, c) * 255.0 + 0.5) as u8)),
                            })
                            .collect();
                        let ix = access(n(&p["indices"]));
                        Prim { verts, idx: (0..ix.count).map(|i| ix.index(i)).collect(), mat: n(&p["material"]) }
                    })
                    .collect()
            })
            .collect();
        let raw = list("nodes");
        let mut nodes: Vec<Node> = raw
            .iter()
            .map(|x| Node {
                name: x["name"].as_str().unwrap_or("").to_string(),
                parent: None,
                world: Mat4::from_scale_rotation_translation(
                    Vec3::from(floats(&x["scale"], [1.0; 3])),
                    Quat::from_array(floats(&x["rotation"], [0.0, 0.0, 0.0, 1.0])),
                    Vec3::from(floats(&x["translation"], [0.0; 3])),
                ),
                mesh: x["mesh"].as_u64().map(|m| m as usize),
            })
            .collect();
        for (i, x) in raw.iter().enumerate() {
            for c in x["children"].as_array().into_iter().flatten() {
                nodes[n(c)].parent = Some(i);
            }
        }
        let local: Vec<Mat4> = nodes.iter().map(|x| x.world).collect();
        for i in 0..nodes.len() {
            let (mut m, mut p) = (local[i], nodes[i].parent);
            while let Some(k) = p {
                m = local[k] * m;
                p = nodes[k].parent;
            }
            nodes[i].world = m;
        }
        let tex = |v: &Value| {
            v["index"].as_u64().map(|t| {
                let t = &j["textures"][t as usize];
                t["extensions"]["EXT_texture_webp"]["source"].as_u64().or(t["source"].as_u64()).unwrap() as usize
            })
        };
        let mats = list("materials")
            .iter()
            .map(|m| {
                let p = &m["pbrMetallicRoughness"];
                Mat {
                    name: m["name"].as_str().unwrap_or("").to_string(),
                    color: floats(&p["baseColorFactor"], [1.0; 4]),
                    rough: p["roughnessFactor"].as_f64().unwrap_or(1.0) as f32,
                    metal: p["metallicFactor"].as_f64().unwrap_or(1.0) as f32,
                    coat: m["extensions"]["KHR_materials_clearcoat"]["clearcoatFactor"].as_f64().unwrap_or(0.0) as f32,
                    emissive: floats(&m["emissiveFactor"], [0.0; 3])[0],
                    blend: m["alphaMode"] == "BLEND",
                    base: tex(&p["baseColorTexture"]),
                    normal: tex(&m["normalTexture"]),
                    surface: m["extras"]["surface"].as_str().map(String::from),
                }
            })
            .collect();
        let images = list("images");
        let images = std::thread::scope(|s| {
            let jobs: Vec<_> = images
                .iter()
                .map(|i| {
                    let d = view(n(&i["bufferView"])).0;
                    s.spawn(move || decode(d))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        Model { nodes, meshes, mats, images }
    }

    /// Whether everything in it points at something that is there; for models from elsewhere.
    pub fn check(&self) -> Result<(), String> {
        let prim = |p: &Prim| p.mat < self.mats.len() && p.idx.iter().all(|i| (*i as usize) < p.verts.len()) && p.verts.iter().all(|v| v.pos.iter().chain(&v.nrm).chain(&v.uv).all(|x| x.abs() < 1e4));
        let pictures = self.mats.iter().all(|m| [m.base, m.normal].iter().flatten().all(|i| *i < self.images.len()));
        let nodes = !self.nodes.is_empty() && self.nodes.iter().all(|n| n.mesh.is_some_and(|m| m < self.meshes.len()));
        if pictures && nodes && self.meshes.iter().flatten().all(prim) { Ok(()) } else { Err("a model is damaged".into()) }
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|x| x.name == name)
    }
}
