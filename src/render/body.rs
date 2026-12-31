//! The car on the graphics card. Every vertex of the body follows up to four nodes of the
//! bodywork model and the part it belongs to, so it bends, tears and comes off with them.
use super::glb::Model;
use super::tex::{self, Img};
use super::world::Inst;
use crate::data::{car, structure, style, Lamps};
use crate::stage::pools::FILM;
use crate::vehicle::skin::SkinData;
use crate::vehicle::Vehicle;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pos: [f32; 3],
    nrm: [f32; 3],
    uv: [f32; 2],
    col: [u8; 4],
    node: [u16; 4],
    weight: [u8; 4],
    /// Part and one, 127 for trim that only follows a panel, 128 more for parts that move with
    /// the wheels; what it is (`what`); outside, 2 more for plastic; what it turns with (`JOINTS`).
    kind: [u8; 4],
}
pub const ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4, 8 => Uint16x4, 9 => Unorm8x4, 10 => Uint8x4];

/// Where to draw something, and how far a part is from its usual place there: shift, then whether it is
/// whole or over 1 crazed; rotation.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Placed {
    at: Inst,
    off: [f32; 4],
    turn: [f32; 4],
}
impl Placed {
    fn usual(at: &Inst) -> Placed {
        Placed { at: *at, off: [0.0, 0.0, 0.0, 1.0], turn: [0.0, 0.0, 0.0, 1.0] }
    }
}
pub const PLACE: [wgpu::VertexAttribute; 6] =
    wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 11 => Float32x4, 12 => Float32x4];

/// Numbers known to car.wgsl.
mod what {
    pub const PLAIN: u8 = 0;
    pub const LAMP: u8 = 2;
    pub const TYRE: u8 = 16;
    pub const RIM: u8 = 18;
    pub const SCREEN: u8 = 20;
    pub const INNER: u8 = 22;
    pub const STRUCT: u8 = 23;
    /// Displays, and dials with their needles.
    pub const PANE: u8 = 24;
    pub const GAUGE: u8 = 25;
    /// Lamps that shine; one more for the right one.
    pub const HEAD: u8 = 32;
    pub const TAIL: u8 = 34;
    pub const BRAKE: u8 = 36;
    pub const REVERSE: u8 = 38;
    pub const POD: u8 = 40;
}

const CORNERS: [&str; 4] = ["FL", "FR", "RL", "RR"];
const SPOTS: [&str; 9] =
    ["", "wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR", "brake_FL", "brake_FR", "brake_RL", "brake_RR"];
/// What moves inside the car, numbered from 1. The arms bend after the wheel.
const JOINTS: [&str; 11] = [
    "steering_wheel", "driver_arm_L", "driver_arm_R", "driver_head", "codriver_head", "needle_rev", "needle_speed",
    "needle_boost", "needle_oilp", "needle_oilt", "needle_water",
];
/// Range of each needle, on dials that say so.
const DIALS: [[f32; 2]; 6] = [[0.0, 10000.0], [0.0, 220.0], [0.0, 2.5], [0.0, 10.0], [40.0, 160.0], [40.0, 140.0]];
/// A moving piece: its pivot, the direction it turns about, and how far it is turned in the model.
#[derive(Clone, Copy, Default)]
struct Joint {
    at: Vec3,
    axis: Vec3,
    turned: f32,
    /// Where an arm holds the wheel, from the shoulder.
    hand: Vec3,
}
/// The driver at work; only while seen from the seat.
#[derive(Clone, Copy, Default)]
struct Seat {
    wheel: f32,
    nod: f32,
    needles: [f32; 6],
    time: f32,
}
const TRIM: u8 = 127;
const MOVING: u8 = 128;
/// Which model vertices follow which nodes.
struct Binder {
    d: &'static SkinData,
    ra: Vec<usize>,
    rn: Vec<usize>,
    sig: Vec<f32>,
    /// Part and one of every node.
    of: Vec<u8>,
    seen: Vec<u32>,
    t: u32,
}
impl Binder {
    fn new(d: &'static SkinData) -> Binder {
        let mut ra = vec![0; d.nodes + 1];
        for l in &d.links {
            ra[*l as usize + 1] += 1;
        }
        for i in 0..d.nodes {
            ra[i + 1] += ra[i];
        }
        let mut at = ra.clone();
        let mut rn = vec![0; d.links.len()];
        for l in d.links.chunks_exact(2) {
            let (a, b) = (l[0] as usize, l[1] as usize);
            rn[at[a]] = b;
            at[a] += 1;
            rn[at[b]] = a;
            at[b] += 1;
        }
        let x = |i: usize| Vec3::from_slice(&d.x[i * 3..]);
        let sig = (0..d.nodes)
            .map(|i| {
                let near = &rn[ra[i]..ra[i + 1]];
                let sum: f32 = near.iter().map(|k| x(*k).distance(x(i))).sum();
                if near.is_empty() { 100.0 } else { (near.len() as f32 / (1.6 * sum)).powi(2) }
            })
            .collect();
        let mut of = vec![0; d.nodes];
        for (i, (_, _, first, count)) in d.parts.iter().enumerate() {
            of[*first..first + count].fill(i as u8 + 1);
        }
        Binder { d, ra, rn, sig, of, seen: vec![0; d.nodes], t: 0 }
    }

    /// Nodes, weights and part for a vertex at `p` that belongs to `own`.
    fn bind(&mut self, own: u16, mut p: Vec3) -> ([u16; 4], [u8; 4], u8) {
        if own == u16::MAX {
            return ([0; 4], [0; 4], 0);
        }
        let at = (own & 16383) as usize;
        let mut part = self.of[at];
        if own & 32768 != 0 {
            return ([at as u16, 0, 0, 0], [255, 0, 0, 0], part);
        }
        let x = |i: usize| Vec3::from_slice(&self.d.x[i * 3..]);
        let mut most = 255.0;
        if own & 16384 != 0 {
            let n = Vec3::from_slice(&self.d.n[at * 3..]);
            let off = (x(at) - p).dot(n);
            let c = ((0.16 - off) / 0.1).clamp(0.0, 1.0);
            p += n * off;
            most *= c * c * (3.0 - 2.0 * c);
            part = TRIM;
        }
        self.t += 1;
        let mut near: Vec<(f32, usize)> = vec![];
        let mut look = |r: usize| {
            if std::mem::replace(&mut self.seen[r], self.t) == self.t {
                return;
            }
            let k = 1.0 - x(r).distance_squared(p) * self.sig[r];
            if k > 0.0 {
                near.push((k * k, r));
            }
        };
        look(at);
        let ring = |i: usize| self.ra[i]..self.ra[i + 1];
        for r in ring(at) {
            look(self.rn[r]);
        }
        for r in ring(at) {
            for k in ring(self.rn[r]) {
                look(self.rn[k]);
            }
        }
        near.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The fifth is taken off the others, so that weights fade smoothly to nothing.
        let floor = near.get(4).map_or(0.0, |n| n.0);
        near.truncate(4);
        let sum: f32 = near.iter().map(|n| n.0 - floor).sum();
        if sum <= 1e-6 {
            return ([at as u16, 0, 0, 0], [most as u8, 0, 0, 0], part);
        }
        let (mut n, mut w) = ([0; 4], [0; 4]);
        for (i, (k, r)) in near.iter().enumerate() {
            n[i] = *r as u16;
            w[i] = ((k - floor) / sum * most).round() as u8;
        }
        (n, w, part)
    }
}

/// An arm, strut, rod or shaft between the body and a wheel.
struct Link {
    part: usize,
    wheel: usize,
    a: Vec3,
    /// Outer end from the hub.
    b: Vec3,
    dir: Vec3,
    spin: bool,
    /// Its inner end sits on the steering rack.
    rack: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    /// Bodywork is bent; snow; wheel radius; height of the windscreen.
    a: [f32; 4],
    crack: [[f32; 4]; 3],
    soil: [f32; 4],
    /// Dust, mud, snow from the road; half the wheelbase.
    dirt: [f32; 4],
    /// Half the length; foot of the windscreen; seen from the seat; water splashed on the glass.
    size: [f32; 4],
    /// Wipers: pivot, shortest and longest reach; angles they sweep.
    wipe: [[f32; 4]; 2],
    sweep: [f32; 4],
    /// Colour of the bare shell.
    shell: [f32; 4],
    lamp: [[f32; 4]; 9],
    /// Middle of a head lamp and one over its size; for a ghost: brightness, w strength.
    head: [f32; 4],
    /// Seen from the seat; light of displays, dials, and the lamp in the roof.
    seat: [f32; 4],
    /// Axis and angle of the steering wheel.
    axle: [f32; 4],
    /// Pivot and rotation of each of `JOINTS`, counted from 1; for an arm the shoulder, where it starts to follow, and the hand.
    joint: [[[f32; 4]; 2]; 12],
    /// Wipers at rest: angle, length, turn of the blade; the glass they go over, the last of it in the first w.
    rest: [[f32; 4]; 2],
    glass: [f32; 4],
}

/// The triangles of one part; 0 for what belongs to none, else the part and one. All of them, and
/// with fewer for the picture and for the shadow.
struct Piece {
    part: u8,
    range: [Range<u32>; 3],
}
pub struct Geo {
    pieces: Vec<Piece>,
    pub mat: usize,
    pub spot: usize,
}

/// The triangles that are left when points closer than so many metres become one. Points of different
/// parts stay apart, and if it is to be looked at, also those that face or are painted differently.
fn rough(v: &[Vertex], ix: &[u32], size: f32, looks: bool) -> Vec<u32> {
    let mut held = HashMap::new();
    let to: Vec<u32> = (0..)
        .zip(v)
        .map(|(i, v)| {
            let look = if looks { [v.nrm[0] * 1.5, v.nrm[1] * 1.5, v.nrm[2] * 1.5, v.uv[0] * 24.0, v.uv[1] * 24.0] } else { [0.0; 5] };
            *held.entry((v.pos.map(|p| (p / size).round() as i32), look.map(|l| l.round() as i32), v.kind)).or_insert(i)
        })
        .collect();
    let mut had = HashSet::new();
    let all = ix.chunks_exact(3).map(|t| [0, 1, 2].map(|k| to[t[k] as usize]));
    all.filter(|t| {
        let mut same = *t;
        same.sort();
        same[0] != same[1] && same[1] != same[2] && had.insert(same)
    })
    .flatten()
    .collect()
}

pub struct Body {
    id: String,
    pub vb: wgpu::Buffer,
    pub ib: wgpu::Buffer,
    pub geos: Vec<Geo>,
    /// Which place each part is drawn with, if it is still there.
    places: Vec<Option<u32>>,
    pub inst: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
    nodes: wgpu::Texture,
    uni: wgpu::Buffer,
    /// Rest places of the hubs and brakes.
    at: [Vec3; 9],
    links: Vec<Link>,
    pub lamps: [Vec3; 2],
    pub exhausts: Vec<Vec3>,
    names: BTreeMap<&'static str, usize>,
    joints: [Joint; 11],
    seat: Option<Seat>,
    node_data: Vec<Three>,
    seen: Vec<u32>,
    moves: bool,
    bent: bool,
    /// The worst tyre.
    shred: f32,
    flat: [f32; 4],
    pod: bool,
    /// Which wheels and brakes are still to be drawn.
    pub shown: [bool; 9],
    /// How well each head lamp still works.
    pub beam: [f32; 2],
    tails: [Vec3; 2],
    pods: Vec<Vec3>,
    /// How far the brake and reverse lamps are lit; a bulb takes a moment.
    glowing: [f32; 2],
    /// Water thrown over the windscreen, and whether a front wheel is in a puddle.
    splash: f32,
    wipers: super::wiper::Wipers,
    pub glow: Vec<[[f32; 4]; 3]>,
    /// Tail lamps as lights: places and strengths, then their direction.
    pub rear: [[f32; 4]; 3],
    ghosts: Vec<Copy>,
}
/// The same car drawn once more, whole.
struct Copy {
    inst: wgpu::Buffer,
    uni: wgpu::Buffer,
    bind: wgpu::BindGroup,
}
/// Where the ghost is.
#[derive(Clone, Copy, Debug)]
pub struct Ghost {
    /// Another player, whose car leaves tracks beside the road; 0 for a drive that is only remembered.
    pub id: u32,
    pub pos: [f64; 3],
    pub quat: [f64; 4],
    pub steer: f64,
    pub spin: f64,
    pub strength: f32,
    pub tint: [f32; 3],
}
/// Seen at once: your best drive or the other players.
pub const GHOSTS: usize = 8;
/// Your best drive.
pub const PALE: [f32; 3] = [0.45, 0.8, 1.0];

/// Nodes in one row of their picture, as car.wgsl reads them.
const ROW: usize = 256;
type Three = [[f32; 4]; 3];
fn grid(d: &wgpu::Device, label: &str, n: usize) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: 3 * ROW as u32, height: n.div_ceil(ROW).max(1) as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
/// Whole rows at once, then what is left.
fn fill(q: &wgpu::Queue, to: &wgpu::Texture, data: &[Three]) {
    let whole = data.len() / ROW * ROW;
    for (y, part, wide) in [(0, &data[..whole], ROW), (whole / ROW, &data[whole..], data.len() - whole)] {
        if !part.is_empty() {
            q.write_texture(
                wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x: 0, y: y as u32, z: 0 }, ..to.as_image_copy() },
                bytemuck::cast_slice(part),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some((wide * std::mem::size_of::<Three>()) as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d { width: 3 * wide as u32, height: part.len().div_ceil(ROW) as u32, depth_or_array_layers: 1 },
            );
        }
    }
}

/// Whether the car carries its extra lamps.
pub fn pod(car: &str, night: bool) -> bool {
    style(car).pod == Lamps::Always || night
}

impl Body {
    pub fn new(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        lay: &wgpu::BindGroupLayout,
        m: &Model,
        mats: usize,
        id: &str,
        night: bool,
    ) -> Body {
        let data = SkinData::get(id);
        let mut binder = Binder::new(data);
        let sheets = structure(id);
        let names: BTreeMap<&'static str, usize> = data.parts.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
        let prims: BTreeMap<(usize, usize), (usize, usize)> =
            data.prims.iter().map(|p| ((p[0], p[1]), (p[2], p[3]))).collect();
        let at = |n: &str| m.find(n).map_or(Vec3::ZERO, |i| m.nodes[i].world.w_axis.truncate());
        let (marks, wipers) = super::wiper::find(m, id, style(id).glass.foot, style(id).glass.high);
        // Pieces inside that move by themselves and are not part of the bodywork.
        let apart = |n: &str| {
            n.starts_with("needle_")
                || n.starts_with("mudflap_")
                || ["steering_wheel", "driver_arm_L", "driver_arm_R", "driver_head", "codriver_head"].contains(&n)
        };
        let inside = |n: &str| {
            ["interior", "driver", "codriver", "codriver_arm_L", "codriver_arm_R"].contains(&n)
                || apart(n) && !n.starts_with("mudflap_")
        };
        let mut merged: BTreeMap<(usize, usize), (Vec<Vertex>, Vec<u32>)> = BTreeMap::new();
        for (i, node) in m.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh else { continue };
            let (mut spot, mut own, mut free, mut inner) = (0, None, None, false);
            let mut up = Some(i);
            while let Some(k) = up {
                let n = m.nodes[k].name.as_str();
                if let Some(p) = SPOTS.iter().position(|s| !s.is_empty() && n == *s) {
                    spot = p;
                }
                if own.is_none() && names.contains_key(n) {
                    own = Some(n);
                }
                if free.is_none() && apart(n) {
                    free = Some(n);
                }
                inner |= inside(n);
                up = m.nodes[k].parent;
            }
            let own = own.unwrap_or("");
            let to = Mat4::from_translation(if spot == 0 { Vec3::ZERO } else { -at(SPOTS[spot]) }) * node.world;
            let turn = to.inverse().transpose();
            let moving = CORNERS.iter().any(|c| {
                own.strip_suffix(c).is_some_and(|k| ["arm_", "strut_", "rod_", "shaft_"].contains(&k))
            }) || own == "lamp_pod";
            for (k, p) in m.meshes[mesh].iter().enumerate() {
                let mat = m.mats[p.mat].name.as_str();
                let shell = panel(own);
                let follows = spot == 0 && free.is_none_or(|f| f.starts_with("mudflap_") && mat == "metal");
                let first = prims.get(&(mesh, k)).filter(|x| follows && x.1 == p.verts.len()).map(|x| x.0);
                let kind = match mat {
                    _ if (1..5).contains(&spot) && (mat == "rubber" || mat == "tyre_letter") => what::TYRE,
                    _ if (1..5).contains(&spot) => what::RIM,
                    "primer" if shell => what::STRUCT,
                    "primer" => what::INNER,
                    "lamp_pod_glass" => what::POD,
                    "glass_lamp" => what::LAMP,
                    "screen" => what::PANE,
                    "gauge" => what::GAUGE,
                    "lamp_head" if own == "lamp_pod" => what::POD,
                    "lamp_head" if own != "bumper_F" => what::HEAD,
                    "lamp_tail" => what::TAIL,
                    "lamp_brake" if !inner => what::BRAKE,
                    "lamp_reverse" => what::REVERSE,
                    "glass" if own == "windscreen" || own == "glass_windscreen" => what::SCREEN,
                    _ => what::PLAIN,
                };
                let hidden = matches!(
                    mat,
                    "primer" | "interior_dark" | "fabric" | "interior_detail" | "interior_atlas" | "gauge" | "screen"
                        | "helmet" | "visor"
                );
                let outside = mat != "primer" && shell || !(hidden || inner);
                let joint = free.and_then(|f| JOINTS.iter().position(|j| *j == f)).map_or(0, |j| j as u8 + 1);
                let soft = sheets.parts.get(own).is_some_and(|p| p.sheet.contains("plastic") || p.sheet.contains("carbon"));
                let e = merged.entry((spot, p.mat)).or_default();
                let base = e.0.len() as u32;
                let mut wipes = vec![0u8; if marks.contains_key(&(i, k)) { p.verts.len() } else { 0 }];
                marks.get(&(i, k)).into_iter().flatten().for_each(|(v, w)| wipes[*v] = *w);
                for (i, v) in p.verts.iter().enumerate() {
                    let joint = wipes.get(i).copied().filter(|w| *w > 0).unwrap_or(joint);
                    let pos = to.transform_point3(v.pos.into());
                    let (node, weight, part) = match first {
                        Some(f) => binder.bind(data.own[f + i], pos),
                        None => ([0; 4], [0; 4], 0),
                    };
                    let kind = if (what::HEAD..what::POD).contains(&kind) && pos.x < 0.0 { kind + 1 } else { kind };
                    let part = if moving && part != 0 && part != TRIM { part | MOVING } else { part };
                    e.0.push(Vertex {
                        pos: pos.to_array(),
                        nrm: turn.transform_vector3(v.nrm.into()).normalize_or(Vec3::Y).to_array(),
                        uv: v.uv,
                        col: v.col,
                        node,
                        weight,
                        kind: [part, kind, outside as u8 | (soft as u8) << 1, joint],
                    });
                }
                e.1.extend(p.idx.iter().map(|i| i + base));
            }
        }
        let joints = std::array::from_fn(|j| {
            let Some(i) = m.find(JOINTS[j]) else { return Joint::default() };
            let (world, up) = (m.nodes[i].world, m.nodes[i].parent.map_or(Mat4::IDENTITY, |p| m.nodes[p].world));
            let own = (up.inverse() * world).to_scale_rotation_translation().1;
            let at = world.w_axis.truncate();
            // The hand is the far end of the arm.
            let far: Vec<Vec3> = merged
                .values()
                .flat_map(|(v, _)| v.iter().filter(|v| v.kind[3] as usize == j + 1).map(|v| Vec3::from(v.pos) - at))
                .collect();
            let most = far.iter().map(|p| p.length()).fold(0.0, f32::max) * 0.86;
            let far: Vec<Vec3> = far.into_iter().filter(|p| p.length() > most).collect();
            Joint {
                at,
                axis: world.transform_vector3(Vec3::Z).normalize_or(Vec3::Z),
                turned: 2.0 * own.z.atan2(own.w),
                hand: far.iter().sum::<Vec3>() / far.len().max(1) as f32,
            }
        });
        let (mut v, mut ix, mut geos) = (vec![], vec![], vec![]);
        for ((spot, mat), (a, b)) in merged {
            let base = v.len() as u32;
            // The part of a triangle. Trim belongs to none.
            let part = |t: &[u32]| t.iter().map(|i| a[*i as usize].kind[0] & 127).find(|k| *k != 0 && *k != TRIM).unwrap_or(0);
            let mut by: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
            for t in b.chunks_exact(3) {
                by.entry(part(t)).or_default().extend(t);
            }
            let mut pieces: Vec<_> = by.keys().map(|k| Piece { part: *k, range: [0..0, 0..0, 0..0] }).collect();
            for level in 0..3 {
                for (p, all) in pieces.iter_mut().zip(by.values()) {
                    let first = ix.len() as u32;
                    match level {
                        0 => ix.extend(all.iter().map(|i| i + base)),
                        1 => ix.extend(rough(&a, all, 0.012, true).iter().map(|i| i + base)),
                        _ => ix.extend(rough(&a, all, 0.035, false).iter().map(|i| i + base)),
                    }
                    p.range[level] = first..ix.len() as u32;
                }
            }
            geos.push(Geo { pieces, mat: mats + mat, spot });
            v.extend(a);
        }
        let made = |label, c: &[u8], usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: c, usage })
        };
        use wgpu::BufferUsages as U;
        let hold = |label, size: usize, usage| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | U::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let nodes = grid(d, "car nodes", data.nodes);
        assert!(data.parts.len() < TRIM as usize);
        let see = |t: &wgpu::Texture| t.create_view(&Default::default());
        let see_nodes = see(&nodes);
        let uni = hold("car", std::mem::size_of::<Uniform>(), U::UNIFORM);
        let noise = tex::upload(d, q, &[noise()], false, false);
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("car"),
            layout: lay,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uni.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&see_nodes) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&noise) },
            ],
        });
        let ghosts = {
            let one = || {
                let inst = hold("ghost", 9 * std::mem::size_of::<Placed>(), U::VERTEX);
                let uni = hold("ghost", std::mem::size_of::<Uniform>(), U::UNIFORM);
                let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ghost"),
                    layout: lay,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: uni.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&see_nodes) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&noise) },
                    ],
                });
                Copy { inst, uni, bind }
            };
            (0..GHOSTS).map(|_| one()).collect()
        };
        // The brake lamps' middles, moved to the back of the car.
        let (w, l) = (car(id).body.w as f32, car(id).body.l as f32);
        let high = style(id).tail_height;
        let tails = [1.0, -1.0].map(|s| Vec3::new(s * w * 0.38, high, 0.02 - l / 2.0));
        let mut pods: Vec<_> = m.nodes.iter().filter(|n| n.name.starts_with("pod_")).collect();
        pods.sort_by(|a, b| a.name.cmp(&b.name));
        let mut out: Vec<_> =
            m.nodes.iter().filter(|n| n.name.starts_with("exhaust_") && !n.name.ends_with("geo")).collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Body {
            id: id.to_string(),
            vb: made("car", bytemuck::cast_slice(&v), U::VERTEX),
            ib: made("car", bytemuck::cast_slice(&ix), U::INDEX),
            geos,
            inst: hold("car", (9 + data.parts.len()) * std::mem::size_of::<Placed>(), U::VERTEX),
            bind,
            nodes,
            uni,
            places: vec![Some(0); data.parts.len()],
            at: std::array::from_fn(|i| if i == 0 { Vec3::ZERO } else { at(SPOTS[i]) }),
            links: links(id, &names),
            lamps: [at("head_L"), at("head_R")],
            exhausts: out.iter().map(|n| n.world.w_axis.truncate()).collect(),
            names,
            node_data: vec![[[0.0; 4]; 3]; data.nodes],
            seen: vec![u32::MAX; data.parts.len()],
            moves: false,
            bent: true,
            shred: 0.0,
            flat: [0.0; 4],
            pod: pod(id, night),
            shown: [true; 9],
            beam: [1.0; 2],
            tails,
            pods: pods.iter().map(|n| n.world.w_axis.truncate()).collect(),
            glowing: [0.0; 2],
            splash: 0.0,
            glow: vec![],
            rear: [[0.0; 4]; 3],
            ghosts,
            joints,
            wipers,
            seat: None,
        }
    }

    /// Puts the car where it is now. `Vehicle::dress` must have been called for this picture.
    pub fn update(&mut self, q: &wgpu::Queue, v: &Vehicle, on: &Lights, snow: bool, dt: f32) {
        let dmg = v.damage();
        let hurt = dmg.skin.as_deref().zip(dmg.parts.as_deref()).filter(|(s, p)| s.damaged || p.any);
        let body = Mat4::from_rotation_translation(
            Quat::from_array(v.quat.map(|x| x as f32)),
            Vec3::from(v.pos.map(|x| x as f32)),
        );
        let still = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let mut t = hurt.map_or(vec![still; self.names.len()], |(_, p)| p.t.clone());
        let mut inst = [Inst { m: super::plants::rows(&body), ex: [0.0; 4] }; 9];
        let top = style(&self.id).bump;
        self.shown = [true; 9];
        for i in 0..4 {
            let w = &v.wheels[i];
            let shift = dmg.hub(i).map(|x| x as f32);
            let limit = top + shift[1].clamp(0.0, 0.15);
            let up = w.comp as f32;
            let soft = limit * 0.6;
            let up = if up > soft { soft + limit * 0.4 * ((up - soft) / (limit * 0.4)).tanh() } else { up };
            // A bent strut shows more than it is.
            let lean = w.camber as f32;
            let lean = 2.0 * lean - lean.clamp(-0.12, 0.12);
            let sink = if w.punctured { 0.028 } else { 0.0 };
            let mut turn = Quat::from_rotation_y(w.steer as f32) * Quat::from_rotation_z(-lean);
            let mut at = self.at[1 + i] + Vec3::new(shift[0], up - sink, shift[2]);
            if w.lost {
                let p = dmg.parts.as_deref().map(|p| p.wheel_t[i]).filter(|p| p[3] > 0.5);
                let shown = p.is_some();
                (self.shown[1 + i], self.shown[5 + i]) = (shown, shown);
                if let Some(p) = p {
                    turn = Quat::from_slice(&p[4..]).normalize();
                    at = turn * self.at[1 + i] + Vec3::from_slice(&p);
                }
            } else {
                for l in self.links.iter().filter(|l| l.wheel == i) {
                    let loose = hurt.is_some_and(|(_, p)| p.state[l.part].is_some());
                    if !loose {
                        t[l.part] = l.place(self.at[1 + i], at, turn, w.spin as f32);
                    }
                }
            }
            self.flat[i] = if w.punctured && !w.lost { (self.flat[i] + dt * 4.0).min(1.0) } else { 0.0 };
            let shred = if w.lost { 0.0 } else { dmg.faults.shred[i] as f32 };
            self.shred = if i == 0 { shred } else { self.shred.max(shred) };
            let ex = [0.0, 0.0, self.flat[i], shred];
            let spun = turn * Quat::from_rotation_x(w.spin as f32);
            inst[1 + i] = Inst { m: super::plants::rows(&(body * Mat4::from_rotation_translation(spun, at))), ex };
            // The brake's own place is the hub's.
            let off = turn * (self.at[5 + i] - self.at[1 + i]);
            inst[5 + i] =
                Inst { m: super::plants::rows(&(body * Mat4::from_rotation_translation(turn, at + off))), ex: [0.0; 4] };
        }
        if let (false, Some(i)) = (self.pod, self.names.get("lamp_pod")) {
            t[*i][3] = 0.0;
        }
        // Parts in their usual place are drawn together, the others each with a place of its own.
        let mut inst: Vec<_> = inst.iter().map(Placed::usual).collect();
        for (to, t) in self.places.iter_mut().zip(&t) {
            *to = if t[3] < 0.5 {
                None
            } else if *t == still {
                Some(0)
            } else {
                inst.push(Placed { off: [t[0], t[1], t[2], t[3]], turn: [t[4], t[5], t[6], t[7]], ..inst[0] });
                Some(inst.len() as u32 - 1)
            };
        }
        q.write_buffer(&self.inst, 0, bytemuck::cast_slice(&inst));
        let bent = dmg.skin.as_deref().filter(|s| s.damaged);
        if let Some(s) = bent {
            let mut changed = false;
            let moves = std::mem::replace(&mut self.moves, s.moved) || s.moved;
            for (i, p) in s.panels.iter().enumerate() {
                if self.seen[i] == p.version && self.bent && !moves {
                    continue;
                }
                self.seen[i] = p.version;
                changed = true;
                let g = if p.name == "cell" { 64.0 / 127.0 } else { 1.0 };
                for k in p.a..p.e {
                    let (x, x0) = (Vec3::from(s.shown(k)), Vec3::from_slice(&s.x0[k * 3..]));
                    let r = Quat::from_slice(&s.q[k * 4..]);
                    let o = x - r * x0;
                    self.node_data[k] = [[o.x, o.y, o.z, 0.0], r.to_array(), [s.strain[k] * g, s.scrape[k], s.lost[k], s.soil[k]]];
                }
            }
            if changed {
                fill(q, &self.nodes, &self.node_data);
            }
        }
        if bent.is_none() {
            self.seen.fill(u32::MAX);
        }
        self.bent = bent.is_some();
        let high = style(&self.id).glass.high;
        let soil: [f32; 3] = if snow { [0.83, 0.87, 0.93] } else { [0.43, 0.345, 0.25] };
        use crate::vehicle::faults::LAMP_HL;
        // Lamps are as bright in the picture at night as by day: strengths are over the exposure.
        let rt = 1.0 / on.exposure;
        let works = |n: &str, f: usize| {
            let gone = self.names.get(n).is_some_and(|p| t[*p][3] < 0.5);
            if gone { 0.0 } else { 1.0 - (dmg.faults.h[LAMP_HL + f] as f32).clamp(0.0, 1.0) }
        };
        let ok = [works("lamp_HL", 0), works("lamp_HR", 1), works("lamp_TL", 2), works("lamp_TR", 3)];
        self.beam = [ok[0], ok[1]];
        let brakes = v.brake > 0.06 || v.handbrake > 0.3;
        let k = 1.0 - (-dt * 28.0).exp();
        for (g, on) in self.glowing.iter_mut().zip([brakes, v.engine.gear < 0]) {
            *g += (on as u8 as f32 - *g) * k;
        }
        let [brake, back] = self.glowing;
        self.splash *= (-dt * 2.2).exp();
        for w in v.wheels.iter().take(2).filter(|w| w.contact) {
            let k = ((w.pool - FILM) / 0.02).clamp(0.0, 1.0) * ((v.speed - 9.0) / 16.0).clamp(0.0, 1.0);
            self.splash = self.splash.max(k as f32);
        }
        let c = |l: f32, g: f32, b: f32, ok: f32| [l * rt * ok, l * g * rt * ok, l * b * rt * ok, 0.0];
        let head = match (on.on, on.night) {
            (true, true) => 46.0,
            (true, false) => 26.0,
            _ => 7.0,
        };
        // On some cars the brake lamps are separate; on others the tail lamps get brighter too.
        let tail = if on.on { 1.5 } else { 0.0 } + if style(&self.id).brake_in_tail { brake * 3.0 } else { 0.0 };
        let pod_ok = self.names.get("lamp_pod").is_none_or(|p| t[*p][3] > 0.5) as u8 as f32;
        let pod = if on.on && self.pod { if on.night { 40.0 } else { 20.0 } } else { 0.0 };
        let mut lamp = [[0.0; 4]; 9];
        for i in 0..2 {
            lamp[i] = c(head, 0.95, 0.86, ok[i]);
            lamp[2 + i] = c(tail, 0.012, 0.006, ok[2 + i]);
            lamp[4 + i] = c(brake * 7.0, 0.018, 0.008, ok[2 + i]);
            lamp[6 + i] = c(back * 9.0, 0.95, 0.85, ok[2 + i]);
        }
        lamp[8] = c(pod, 0.93, 0.78, pod_ok);
        self.glow.clear();
        let mut shine = |at: Vec3, part: &str, l: [f32; 3], front: f32| {
            let own = self.names.get(part).map_or(still, |p| t[*p]);
            let q = Quat::from_slice(&own[4..]).normalize();
            let at = body.transform_point3(q * at + Vec3::from_slice(&own));
            let dir = body.transform_vector3(q * Vec3::Z * front);
            if l[0] > 1e-4 && own[3] > 0.5 {
                self.glow.push([at.extend(front).to_array(), dir.extend(0.0).to_array(), [l[0], l[1], l[2], 0.0]]);
            }
            at
        };
        let bright = if on.night { 0.75 } else if on.on { 0.32 } else { 0.1 };
        for i in 0..2 {
            let l = lamp[i].map(|x| x * bright * 0.1);
            shine(self.lamps[i], ["lamp_HL", "lamp_HR"][i], [l[0], l[1], l[2]], 1.0);
            let k = if on.night { 0.075 } else { 0.02 };
            let l: [f32; 3] = std::array::from_fn(|j| (lamp[2 + i][j] + lamp[4 + i][j]) * k);
            let at = shine(self.tails[i], ["lamp_TL", "lamp_TR"][i], l, -1.0);
            let s = 0.5 * rt * (if on.on { 0.3 } else { 0.0 } + brake * 1.5) * ok[2 + i];
            self.rear[i] = at.extend(s).to_array();
        }
        self.rear[2] = body.transform_vector3(Vec3::NEG_Z).extend(0.0).to_array();
        for p in &self.pods {
            let l = lamp[8].map(|x| x * bright * 0.09);
            shine(*p, "lamp_pod", [l[0], l[1], l[2]], 1.0);
        }
        let [r, g, b] = style(&self.id).shell.parts().map(f32::from);
        let shell = [r, g, b, 255.0];
        let sweep = if self.wipers.all.len() == 1 { [-1.42, 1.3, 0.0, 0.0] } else { [-1.4, 0.15, -1.4, 0.15] };
        let (mut wipe, mut rest) = ([[0.0, 0.0, 0.0, -1.0]; 2], [[0.0; 4]; 2]);
        for (i, w) in self.wipers.all.iter().enumerate() {
            wipe[i] = [w.pivot.x, w.pivot.y, (w.reach - w.half).max(0.03), w.reach + w.half];
            rest[i] = [w.rest, w.reach, w.turn, 0.0];
        }
        let [a, b, c, d, e] = self.wipers.glass;
        rest[0][3] = e;
        let (axle, joint) = self.work(v, on.inside, dt);
        let u = Uniform {
            seat: [
                on.inside as u8 as f32,
                rt * if on.night { 0.85 } else { 0.75 },
                rt * if on.night { 14.0 } else { 0.16 },
                if on.night { rt * 0.16 } else { 0.0 },
            ],
            axle,
            joint,
            lamp,
            head: [self.lamps[0].x.abs(), self.lamps[0].y, 1.0 / 0.085, 0.0],
            a: [self.bent as u8 as f32, snow as u8 as f32, v.car.wheel.radius as f32, high],
            crack: hurt.map_or([[0.0; 4]; 3], |(_, p)| p.crack),
            soil: [soil[0], soil[1], soil[2], 0.0],
            dirt: { let [d, m, s] = if on.dirt { v.dirt } else { [0.0; 3] }; [d, m, s, v.car.wheelbase / 2.0].map(|x| x as f32) },
            size: [v.car.body.l as f32 / 2.0, style(&self.id).glass.foot, on.inside as u8 as f32, self.splash],
            wipe,
            sweep,
            rest,
            glass: [a, b, c, d],
            shell: shell.map(|c| (c / 255.0f32).powf(2.2)),
        };
        q.write_buffer(&self.uni, 0, bytemuck::bytes_of(&u));
    }

    /// Hands, wheel, needles and the co-driver's head. Everything rests while nobody looks from the seat.
    fn work(&mut self, v: &Vehicle, inside: bool, dt: f32) -> ([f32; 4], [[[f32; 4]; 2]; 12]) {
        let mut out = [[[0.0; 4], [0.0, 0.0, 0.0, 1.0]]; 12];
        if !inside {
            self.seat = None;
            return ([0.0; 4], out);
        }
        // A real wheel turns further; the drawn arms would not follow.
        let want = -(v.wheels[0].steer + v.wheels[1].steer) as f32 / 2.0 * v.car.steer.ratio as f32;
        let want = 1.55 * (want / 1.55).tanh();
        let (e, f) = (&v.engine, &v.damage().faults);
        let (rpm, boost, temp) = (e.rpm as f32, e.boost as f32, f.temp as f32);
        let shown = [
            rpm,
            v.speed as f32 * 3.6,
            0.35 + boost * 1.45,
            (2.2 + rpm / 1900.0) * (f.oil as f32 * 3.0).min(1.0),
            temp + 12.0,
            temp,
        ];
        let look = (-want * 0.3).clamp(-0.4, 0.4);
        let s = self.seat.get_or_insert(Seat { wheel: want, nod: look, needles: shown, time: 0.0 });
        s.time = (s.time + dt) % 1000.0;
        // A picture that stands still, perhaps after a jump in a replay, shows things as they are.
        let near = |rate: f32| if dt > 0.0 { (dt * rate).min(1.0) } else { 1.0 };
        s.wheel += (want - s.wheel) * near(30.0);
        s.nod += (look - s.nod) * near(5.0);
        for (n, to) in s.needles.iter_mut().zip(shown) {
            *n += (to - *n) * near(22.0);
        }
        let (s, style) = (*s, style(&self.id));
        for (k, j) in self.joints.iter().enumerate() {
            let q = match k {
                0 => Quat::from_axis_angle(j.axis, s.wheel),
                1 | 2 => {
                    out[k + 1] = [j.at.extend(style.shoulder).to_array(), j.hand.extend(0.0).to_array()];
                    continue;
                }
                3 => Quat::IDENTITY,
                4 => Quat::from_rotation_x(0.16 + 0.05 * (s.time * 0.7).sin()) * Quat::from_rotation_y(s.nod * 0.3),
                _ if j.axis == Vec3::ZERO => continue,
                _ => {
                    let (x, [lo, hi]) = (s.needles[k - 5], DIALS[k - 5]);
                    let part = (x - lo) / (hi - lo);
                    let n = &style.needles;
                    let a = n.first + n.sweep * part.clamp(0.0, n.past) - if n.own { j.turned } else { 0.0 };
                    Quat::from_axis_angle(j.axis, a)
                }
            };
            out[k + 1] = [j.at.extend(0.0).to_array(), q.to_array()];
        }
        (self.joints[0].axis.extend(s.wheel).to_array(), out)
    }

    /// The next car may be bent in another way.
    pub fn refresh(&mut self) {
        self.bent = false;
    }

    /// Places a ghost.
    pub fn haunt(&self, q: &wgpu::Queue, i: usize, g: &Ghost, exposure: f32) {
        let to = &self.ghosts[i];
        let body = Mat4::from_rotation_translation(
            Quat::from_array(g.quat.map(|x| x as f32)),
            Vec3::from(g.pos.map(|x| x as f32)),
        );
        let inst: [Placed; 9] = std::array::from_fn(|i| {
            let turn = if i == 0 || (i - 1) % 4 > 1 { Quat::IDENTITY } else { Quat::from_rotation_y(g.steer as f32) };
            let hub = if i > 4 { self.at[i - 4] } else { self.at[i] };
            let spin = if (1..5).contains(&i) { Quat::from_rotation_x(g.spin as f32) } else { Quat::IDENTITY };
            let at = hub + turn * (self.at[i] - hub);
            Placed::usual(&Inst { m: super::plants::rows(&(body * Mat4::from_rotation_translation(turn * spin, at))), ex: [0.0; 4] })
        });
        q.write_buffer(&to.inst, 0, bytemuck::cast_slice(&inst));
        let [r, gr, b] = g.tint;
        let u = Uniform { head: [1.0 / exposure, 0.0, 0.0, g.strength], shell: [r, gr, b, 1.0], ..Uniform::zeroed() };
        q.write_buffer(&to.uni, 0, bytemuck::bytes_of(&u));
    }
    /// What to draw of `g`, and with which place: all of it, or with fewer triangles for the picture or the shadow.
    pub fn draws<'a>(&'a self, g: &'a Geo, rough: Option<usize>, ghost: bool) -> impl Iterator<Item = (Range<u32>, u32)> + 'a {
        let level = rough.map_or(0, |i| i + 1);
        let mut left = g.pieces.iter().peekable();
        std::iter::from_fn(move || loop {
            let place = |p: &Piece| match p.part {
                0 => Some(g.spot as u32),
                k if ghost => (self.pod || self.names.get("lamp_pod") != Some(&(k as usize - 1))).then_some(0),
                k => self.places[k as usize - 1],
            };
            let p = left.next()?;
            let Some(at) = place(p) else { continue };
            let mut to = p.range[level].clone();
            while let Some(n) = left.next_if(|n| place(n) == Some(at)) {
                to.end = n.range[level].end;
            }
            if !to.is_empty() {
                return Some((to, at));
            }
        })
    }
    /// Whether nothing of it is torn or in shreds.
    pub fn whole(&self) -> bool {
        !self.bent && self.shred < 0.1
    }
    pub fn haunting(&self, rp: &mut wgpu::RenderPass, i: usize) {
        rp.set_bind_group(2, &self.ghosts[i].bind, &[]);
        rp.set_vertex_buffer(1, self.ghosts[i].inst.slice(..));
    }
}

/// How the driver has set the lamps, and what the eye is used to.
pub struct Lights {
    /// Show what the road has left on the car.
    pub dirt: bool,
    /// Seen from the seat.
    pub inside: bool,
    pub on: bool,
    pub night: bool,
    pub exposure: f32,
}

/// Panels and what lies behind them: their insides are painted, not trimmed.
fn panel(n: &str) -> bool {
    [
        "bumper", "bonnet", "boot", "fender", "quarter", "splitter", "mirror", "wing", "lamp", "front_struct",
        "rear_struct", "radiator", "intercooler", "airbox", "battery", "exhaust", "wheel_",
    ]
    .iter()
    .any(|p| n.starts_with(p))
}

fn links(id: &str, names: &BTreeMap<&'static str, usize>) -> Vec<Link> {
    let s = structure(id);
    let v = |p: [f64; 3]| Vec3::from(p.map(|x| x as f32));
    let mut out = vec![];
    for (wheel, c) in CORNERS.iter().enumerate() {
        let o = &s.susp[*c];
        let hub = v(o.hub);
        let mount = |k: usize| s.parts.get(&format!("shaft_{c}")).and_then(|p| p.mounts.get(k)).map(|m| v(m.p));
        let strut = format!("strut_{c}");
        let foot = s.parts.get(&format!("brake_{c}")).and_then(|p| p.mounts.iter().find(|m| m.to == strut));
        let foot = foot.map_or(Vec3::new(o.ball[0] as f32, hub.y + 0.09, hub.z), |m| v(m.p));
        let shaft = mount(0).unwrap_or(Vec3::new(hub.x.signum() * 0.14, hub.y, hub.z));
        let list = [
            ("arm", (v(o.arm_in[0]) + v(o.arm_in[1])) * 0.5, v(o.ball)),
            ("strut", v(o.strut_top), foot),
            ("rod", v(o.rod_in), v(o.rod_out)),
            ("shaft", shaft, mount(1).unwrap_or(hub)),
        ];
        for (n, a, b) in list {
            let Some(part) = names.get(format!("{n}_{c}").as_str()) else { continue };
            let b = b - hub;
            out.push(Link {
                part: *part,
                wheel,
                a,
                b,
                dir: (hub + b - a).normalize(),
                spin: n == "shaft",
                rack: n == "rod" && wheel < 2,
            });
        }
    }
    out
}
impl Link {
    /// Offset, visibility and rotation of the part for a hub now at `at`, turned by `turn`.
    fn place(&self, hub: Vec3, at: Vec3, turn: Quat, spin: f32) -> [f32; 8] {
        let b = turn * self.b + at;
        let mut a = self.a;
        if self.rack {
            a.x += b.x - (self.b.x + hub.x);
        }
        let mut q = Quat::from_rotation_arc(self.dir, (b - a).normalize());
        if self.spin {
            q *= Quat::from_rotation_x(spin);
        }
        let o = a - q * self.a;
        [o.x, o.y, o.z, 1.0, q.x, q.y, q.z, q.w]
    }
}

/// Clouds, fine grain, specks and scratches, for wear and dirt.
pub(super) fn noise() -> Vec<Img> {
    const N: usize = 512;
    fn hash(s: i32, t: i32, e: i32) -> f32 {
        let i = s.wrapping_mul(374761393) ^ t.wrapping_mul(668265263) ^ e.wrapping_mul(1274126177);
        let i = (i ^ ((i as u32) >> 13) as i32).wrapping_mul(1274126177);
        (i ^ ((i as u32) >> 16) as i32) as u32 as f32 / 4294967296.0
    }
    fn waves(to: &mut [f32], w: usize, h: usize, seed: i32, amp: f32) {
        let r: Vec<f32> = (0..w * h).map(|i| hash((i % w) as i32, (i / w) as i32, seed)).collect();
        let cell = |i: usize, n: usize| {
            let v = i as f32 / N as f32 * n as f32;
            let f = v.fract();
            (v as usize, f * f * (3.0 - 2.0 * f))
        };
        for y in 0..N {
            let (cy, u) = cell(y, h);
            let (p, g) = (cy * w, (cy + 1) % h * w);
            for x in 0..N {
                let (d, t) = cell(x, w);
                let v = (d + 1) % w;
                to[y * N + x] +=
                    amp * ((r[p + d] * (1.0 - t) + r[p + v] * t) * (1.0 - u) + (r[g + d] * (1.0 - t) + r[g + v] * t) * u);
            }
        }
    }
    let mut c: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0; N * N]);
    let mut a = 1.0;
    for o in 0..6 {
        waves(&mut c[0], 4 << o, 4 << o, 3 + o, a);
        a *= 0.52;
    }
    a = 1.0;
    for o in 0..3 {
        waves(&mut c[1], 64 << o, 64 << o, 31 + o, a);
        a *= 0.7;
    }
    for (w, h, s, a) in [(5, 48, 51, 1.0), (9, 96, 52, 0.8), (16, 200, 53, 0.6), (32, 400, 54, 0.4)] {
        waves(&mut c[3], w, h, s, a);
    }
    for o in 0..2600 {
        let r = |k: i32| hash(o, k, if k > 4 { 69 + k } else { 70 + k });
        let (at, size) = (Vec2::new(r(1), r(2)) * N as f32, 1.4 + 15.0 * r(3).powi(7) + 2.0 * r(5));
        let (long, turn) = (1.0 + r(6) * 0.9, Vec2::from_angle(r(7) * 3.14));
        let g = (size * long).ceil() as i32;
        for y in -g..=g {
            for x in -g..=g {
                let p = turn.rotate(Vec2::new(x as f32, -y as f32));
                let b = Vec2::new((x as f32 * turn.x + y as f32 * turn.y) / long, p.y).length() / size;
                if b < 1.0 {
                    let i = (at.y as i32 + y).rem_euclid(N as i32) as usize * N + (at.x as i32 + x).rem_euclid(N as i32) as usize;
                    c[2][i] = c[2][i].max(1.0 - b);
                }
            }
        }
    }
    for k in [0, 1, 3] {
        let mut s = c[k].clone();
        s.sort_by(f32::total_cmp);
        let (lo, hi) = (s[(s.len() as f32 * 0.02) as usize], s[(s.len() as f32 * 0.98) as usize]);
        c[k].iter_mut().for_each(|v| *v = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0));
    }
    let data = (0..N * N).flat_map(|i| [0, 1, 2, 3].map(|k| (c[k][i] * 255.0) as u8)).collect();
    tex::mips(Img { w: N as u32, h: N as u32, data }, false)
}
