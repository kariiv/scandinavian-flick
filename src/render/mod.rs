//! Draws the stage and the car with wgpu.
pub mod body;
pub mod dash;
pub mod debris;
pub mod fx;
pub mod glb;
pub mod grade;
pub mod land;
pub mod cliffs;
pub mod hills;
mod shade;
pub mod homes;
pub mod light;
pub mod plants;
pub mod sky;
pub mod tex;
mod snap;
mod thin;
mod veil;
mod wiper;
mod tread;
pub mod ui;
pub mod world;

use crate::stage::soil::{CELL, ON_LAND, ON_ROAD};
use crate::sun::Daylight;
use crate::camera::View;
use crate::livery::Look;
use crate::stage::Stage;
use crate::vehicle::{Event, EventKind, Vehicle};
use bytemuck::{Pod, Zeroable};
use dash::Dash;
pub use dash::Trip;
use fx::Fx;
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, Vec4};
use light::Condition;
use wgpu::util::DeviceExt;
pub use world::{Dressed, Paint, Tailor};
use world::{Inst, Layouts, Lists, Pass, Sight, World};

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Edge smoothing: samples of a pixel.
pub const SMOOTH: [u32; 2] = [2, 4];
/// Texture samples along a slanted surface.
pub const SLANT: [u16; 4] = [1, 4, 8, 16];
/// How finely things are drawn; each can be set by the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    /// Edges of shadows: 0 sharp, 1 soft.
    pub shadows: u8,
    /// Index into `SMOOTH`.
    pub smooth: u8,
    /// Index into `SLANT`.
    pub slant: u8,
    /// Shade where things meet, sunbeams, and all plants and models as far as they go.
    pub shade: bool,
    pub beams: bool,
    pub scenery: bool,
}
impl Default for Detail {
    fn default() -> Detail {
        Detail { shadows: 1, smooth: 1, slant: 2, shade: true, beams: true, scenery: true }
    }
}
const SHADOW: u32 = 2048;
const REACH: [f32; 2] = [26.0, 105.0];
const BLOOM: usize = 6;
/// Shade and sunbeams: entry points of air.wgsl and what they draw into.
const HAZE: [(&str, wgpu::TextureFormat); 6] = [
    ("halfz", wgpu::TextureFormat::Rg32Float),
    ("shade_ao", wgpu::TextureFormat::Rg16Float),
    ("blur_ao", wgpu::TextureFormat::Rg16Float),
    ("beams", HDR),
    ("blur_beams", HDR),
    ("combine", HDR),
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    vp: [[f32; 4]; 4],
    light: [[[f32; 4]; 4]; 2],
    right: [f32; 4],
    up: [f32; 4],
    fwd: [f32; 4],
    cam: [f32; 4],
    sun: [f32; 4],
    sunc: [f32; 4],
    foga: [f32; 4],
    fogt: [f32; 4],
    fogs: [f32; 4],
    skyp: [f32; 4],
    map: [f32; 4],
    shift: [f32; 4],
    wind: [f32; 4],
    lod: [f32; 4],
    centre: [f32; 4],
    /// Half a pixel's width one metre away; how many steps from clear to solid a thin blade
    /// has; how full a pixel of a flat tree must be to be drawn; `BLUR`.
    pixel: [f32; 4],
    push: [f32; 4],
    rush: [f32; 4],
    disc: [f32; 4],
    ground: [f32; 4],
    lamps: [[f32; 4]; 4],
    sh: [[f32; 4]; 9],
    w2c: [[f32; 4]; 4],
    body: [f32; 4],
    wh: [f32; 4],
    rear: [[f32; 4]; 3],
}

fn v4(v: Vec3, w: f32) -> [f32; 4] {
    v.extend(w).to_array()
}
fn a4(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub dev: wgpu::Device,
    pub q: wgpu::Queue,
    /// OpenGL, which stands for an old graphics card. Many cannot read a picture that has several samples
    /// of a pixel, so there is only one, and edges are not smoothed.
    pub plain: bool,
}
/// The way to the graphics card. The environment may choose the system.
pub fn instance() -> wgpu::Instance {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle().with_env();
    // Some old OpenGL drivers never tell that they are done, and the game would wait for ever.
    d.backend_options.gl.fence_behavior = wgpu::GlFenceBehavior::AutoFinish;
    wgpu::Instance::new(d)
}

/// Waits until everything asked for is drawn. OpenGL gives up after two seconds and has to be asked again.
pub fn settle(dev: &wgpu::Device) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 120 {
        if !matches!(dev.poll(wgpu::PollType::wait_indefinitely()), Err(wgpu::PollError::Timeout)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::journal::note("the graphics card does not answer"));
}

impl Gpu {
    pub fn new(inst: &wgpu::Instance, surface: Option<&wgpu::Surface<'static>>) -> Gpu {
        let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .expect("no graphics adapter");
        let (dev, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_limits: adapter.limits(),
            // Two samples of a pixel are not in the standard.
            required_features: adapter.features() & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
            ..Default::default()
        }))
        .expect("no graphics device");
        let i = adapter.get_info();
        crate::journal::note(&format!("draws with {} through {:?}, {} {}", i.name, i.backend, i.driver, i.driver_info));
        let plain = i.backend == wgpu::Backend::Gl;
        Gpu { adapter, dev, q, plain }
    }
}

struct Mesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    n: u32,
}
impl Mesh {
    fn new<T: Pod>(d: &wgpu::Device, v: &[T], i: &[u32]) -> Mesh {
        let make = |c: &[u8], usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: c, usage })
        };
        Mesh {
            vb: make(bytemuck::cast_slice(v), wgpu::BufferUsages::VERTEX),
            ib: make(bytemuck::cast_slice(i), wgpu::BufferUsages::INDEX),
            n: i.len() as u32,
        }
    }
    fn bind(&self, p: &mut wgpu::RenderPass) {
        p.set_vertex_buffer(0, self.vb.slice(..));
        p.set_index_buffer(self.ib.slice(..), wgpu::IndexFormat::Uint32);
    }
}

struct RoadPiece {
    near: Mesh,
    far: Mesh,
    lo: Vec3,
    hi: Vec3,
}

struct Pipes {
    car: wgpu::RenderPipeline,
    /// For a car that is torn: the depth of what is left, and the paint on just that.
    car_torn: [wgpu::RenderPipeline; 2],
    car_glass: wgpu::RenderPipeline,
    sh_car: wgpu::RenderPipeline,
    ghost: [wgpu::RenderPipeline; 2],
    glow: wgpu::RenderPipeline,
    /// Half size, widest discs, gathering, putting over the sharp picture.
    lens: [wgpu::RenderPipeline; 4],
    /// The passes of `HAZE`.
    haze: [wgpu::RenderPipeline; 6],
    expose: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    solid_whole: wgpu::RenderPipeline,
    leaf: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    imp: wgpu::RenderPipeline,
    flat: wgpu::RenderPipeline,
    land: wgpu::RenderPipeline,
    road: wgpu::RenderPipeline,
    cliff: wgpu::RenderPipeline,
    sh_cliff: wgpu::RenderPipeline,
    hills: wgpu::RenderPipeline,
    range: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    sh_solid: wgpu::RenderPipeline,
    sh_leaf: wgpu::RenderPipeline,
    sh_imp: wgpu::RenderPipeline,
    first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    upward: wgpu::RenderPipeline,
    last: wgpu::RenderPipeline,
    puff: wgpu::RenderPipeline,
    streak: wgpu::RenderPipeline,
    air: wgpu::RenderPipeline,
    flame: wgpu::RenderPipeline,
    beam: wgpu::RenderPipeline,
    bit: wgpu::RenderPipeline,
    mark: wgpu::RenderPipeline,
    chip: wgpu::RenderPipeline,
    spot: wgpu::RenderPipeline,
}

/// Textures that depend on the size of the picture.
struct Targets {
    size: [u32; 2],
    samples: u32,
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    hdr: wgpu::TextureView,
    bloom: Vec<wgpu::TextureView>,
    fx: wgpu::BindGroup,
    /// Inputs of each step: down, then up.
    binds: Vec<wgpu::BindGroup>,
    /// The scene before shade and sunbeams, what their passes draw into, and their inputs.
    scene: wgpu::TextureView,
    hz: [wgpu::TextureView; 6],
    haze: [wgpu::BindGroup; 6],
    /// Exposure of the last two pictures, by turns.
    used: [wgpu::TextureView; 2],
    last: [wgpu::BindGroup; 2],
    expose: [wgpu::BindGroup; 2],
    /// Whole textures of the sharp and the blurred picture, and what the lens steps draw into.
    whole: [wgpu::Texture; 2],
    soft: [wgpu::TextureView; 4],
    lens: [wgpu::BindGroup; 4],
    tile: u32,
    wide: f32,
}

pub struct Renderer {
    dev: wgpu::Device,
    q: wgpu::Queue,
    /// For each number of samples, made when first needed.
    pipes: Vec<(u32, std::sync::Arc<Pipes>)>,
    make_pipes: Box<dyn Fn(u32) -> Pipes>,
    /// The graphics card can take two samples of a pixel.
    two: bool,
    /// See `Gpu`.
    pub plain: bool,
    near: wgpu::Sampler,
    pub cond: Condition,
    sky: [f32; 4],
    sh: [[f32; 4]; 9],
    map: [f32; 4],
    snow: bool,
    land: light::Land,
    water_y: f32,
    pub world: World,
    dash: Option<Dash>,
    lay: Layouts,
    look: Look,
    lists: Lists,
    frame: wgpu::Buffer,
    shade: Shade,
    /// Shadows far away; the light map of the woods, and how shadow maps are drawn.
    shades: shade::Shades,
    cover: (wgpu::TextureView, wgpu::BindGroupLayout),
    make_shade: Box<dyn Fn() -> Shade>,
    /// For drawing the shadow maps, for each entry of `SLANT`.
    bind_sh: [[wgpu::BindGroup; 2]; 4],
    land_tiles: Vec<([f32; 2], Vec3, Vec3)>,
    veil: veil::Veil,
    land_mesh: Vec<(Mesh, wgpu::BindGroup)>,
    land_inst: wgpu::Buffer,
    roads: Vec<RoadPiece>,
    /// Rock on the banks: corners, triangles, pieces.
    cliffs: Option<(wgpu::Buffer, wgpu::Buffer, Vec<cliffs::Piece>)>,
    hills: Mesh,
    /// The real land beyond the edge, instead of those.
    range: Option<(Mesh, Vec<hills::Piece>, wgpu::BindGroup)>,
    water: Option<Mesh>,
    inst: wgpu::Buffer,
    flat: wgpu::Buffer,
    post_layout: wgpu::BindGroupLayout,
    post_u: wgpu::Buffer,
    haze_u: wgpu::Buffer,
    haze_layout: wgpu::BindGroupLayout,
    /// Where the camera was and looked in the last picture.
    seen: Option<(Vec3, Vec3)>,
    /// How fast it moves over the ground.
    rush: Vec2,
    lut: wgpu::TextureView,
    linear: wgpu::Sampler,
    targets: Option<Targets>,
    time: f32,
    count: u32,
    pub fill: bool,
    /// Centre of the wide shadow map and for how many pictures it has been kept.
    wide: Option<(Vec3, u32)>,
    /// Something was falling over in the last picture.
    stirred: bool,
    pub fx: Fx,
    tread: tread::Tread,
    fx_tex: [wgpu::TextureView; 2],
    fx_u: wgpu::Buffer,
    fx_layout: wgpu::BindGroupLayout,
    fx_plain: wgpu::BindGroup,
    /// Puffs, streaks, flames, stones, tyre marks.
    fx_buf: [wgpu::Buffer; 5],
    fx_marks: wgpu::Buffer,
    wreck: debris::Wreck,
    /// The shape of a chip, the chips, the spots.
    wreck_buf: [wgpu::Buffer; 3],
    pebble: (wgpu::Buffer, u32),
    /// The two triangles of a flat picture's four corners.
    corners: wgpu::Buffer,
    glow_buf: wgpu::Buffer,
    lens_u: wgpu::Buffer,
    lens_layout: wgpu::BindGroupLayout,
}

/// Shadow maps, and what is the same for a whole picture, for each entry of `SLANT`.
struct Shade {
    maps: [wgpu::TextureView; 2],
    bind: [wgpu::BindGroup; 4],
    /// Tracks beside the road.
    sheet: tread::Sheet,
}
/// All that belongs to one of two drives on the same stage. The other one is in the renderer.
pub struct Half {
    dirt: Dirt,
    own: world::Own,
    dash: Option<Dash>,
    look: Look,
    shade: Shade,
    targets: Option<Targets>,
    seen: Option<(Vec3, Vec3)>,
    rush: Vec2,
    time: f32,
    count: u32,
    fill: bool,
    wide: Option<(Vec3, u32)>,
    stirred: bool,
}
impl Half {
    pub fn look(&self) -> &Look {
        &self.look
    }
}

/// What a drive has left on the road.
pub struct Traces {
    mess: world::Mess,
    dirt: Dirt,
}
/// Dust, marks and debris.
struct Dirt {
    tread: tread::Tread,
    fx: Fx,
    wreck: debris::Wreck,
    bufs: [wgpu::Buffer; 3],
}

pub struct Shot<'a> {
    pub view: View,
    pub car: Option<&'a Vehicle>,
    pub lamps: bool,
    pub dt: f32,
    pub ghosts: Vec<body::Ghost>,
    pub lens: Option<Lens>,
    /// Times brighter than usual.
    pub gain: f32,
    /// Show dirt on the car.
    pub dirt: bool,
    /// For the dashboard.
    pub trip: Trip,
    /// How large the scene is drawn before it is fitted to the page: 1 is as large as the page.
    pub scale: f32,
    pub detail: Detail,
    /// Where on the page its left upper corner is, if it does not fill the page.
    pub part: Option<[u32; 2]>,
    /// Height of the page in heights of this picture. The things in it are drawn as finely as their size in pixels asks for.
    pub small: f32,
}
impl<'a> Shot<'a> {
    pub fn new(view: View, car: Option<&'a Vehicle>, lamps: bool, dt: f32) -> Shot<'a> {
        Shot { view, car, lamps, dt, ghosts: vec![], lens: None, gain: 1.0, dirt: true, trip: Trip::default(), scale: 1.0, detail: Detail::default(), part: None, small: 1.0 }
    }
}
/// A lens that is sharp at one distance only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// Metres.
    pub focus: f32,
    pub fstop: f32,
    /// Take the time for a good picture.
    pub fine: bool,
}
/// Height of the film, metres: 50 mm is a usual view.
pub const FILM: f32 = 0.02025;

/// Release builds leave out the checks that wgpu adds to shaders, for a little more speed.
/// So an index must stay inside its list, a loop must end and nothing whole may be divided by zero
/// by the shader's own doing. Development builds and tests keep the checks.
fn shader(d: &wgpu::Device, mut m: wgpu::ShaderModuleDescriptor, plain: bool) -> wgpu::ShaderModule {
    if let (true, wgpu::ShaderSource::Wgsl(text)) = (plain, &mut m.source) {
        // Through a sampler: without one, OpenGL reads nothing but zeros from such a picture.
        *text = text
            .replace("tDepth: texture_multisampled_2d<f32>", "tDepth: texture_2d<f32>")
            .replace(
                "return textureLoad(tDepth, p, 0).r;",
                "return textureSampleLevel(tDepth, sNear, (vec2f(p) + .5) / vec2f(textureDimensions(tDepth)), 0.).r;",
            )
            .into();
    }
    if cfg!(debug_assertions) {
        return d.create_shader_module(m);
    }
    // SAFETY: all shaders are the game's own and keep to the above.
    unsafe { d.create_shader_module_trusted(m, wgpu::ShaderRuntimeChecks::unchecked()) }
}

fn sampler(d: &wgpu::Device, wrap: bool, aniso: u16) -> wgpu::Sampler {
    let a = if wrap { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
    d.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: a,
        address_mode_v: a,
        address_mode_w: a,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: aniso,
        ..Default::default()
    })
}

fn layout(d: &wgpu::Device, e: &[(u32, wgpu::BindingType)]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = e
        .iter()
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
            binding: *binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: *ty,
            count: None,
        })
        .collect();
    d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
}
const UNI: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};
const SMP: wgpu::BindingType = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
const fn image(dim: wgpu::TextureViewDimension, filterable: bool) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable },
        view_dimension: dim,
        multisampled: false,
    }
}
const D2: wgpu::BindingType = image(wgpu::TextureViewDimension::D2, true);
const RAW: wgpu::BindingType = image(wgpu::TextureViewDimension::D2, false);
const NEAR: wgpu::BindingType = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering);

fn bind(d: &wgpu::Device, l: &wgpu::BindGroupLayout, e: Vec<(u32, wgpu::BindingResource)>) -> wgpu::BindGroup {
    let entries: Vec<_> =
        e.into_iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
    d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: l, entries: &entries })
}
use wgpu::BindingResource::{Sampler as Rs, TextureView as Rt};

impl Renderer {
    pub fn new(gpu: &Gpu, out: wgpu::TextureFormat, s: &Stage, paint: &Look, day: &Daylight) -> Renderer {
        let (d, q) = (gpu.dev.clone(), gpu.q.clone());
        let snow = s.is_snow();
        let cond = light::condition(day);
        let sun = cond.sun_dir();

        // Group 0: the frame.
        let ((img, scale), (cn, cd)) = std::thread::scope(|sc| {
            let p = sc.spawn(|| sky::paint(&cond));
            let c = land::canopy(s, sun);
            (p.join().unwrap(), c)
        });
        let chain = tex::mips(img, false);
        let sh = light::ambient(&cond, &chain, scale, light::Land::of(s));
        let t_sky = tex::upload(&d, &q, &[chain], false, false);
        let t_canopy = tex::raw(&d, &q, [cn[0], cn[1], 1], HDR, bytemuck::cast_slice(&cd));
        let t_noise = tex::upload(&d, &q, &[land::noise_tex()], false, false);
        let frame = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cmp = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let (repeat, linear) = (sampler(&d, true, 1), sampler(&d, false, 1));
        let depth_array = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let l0 = layout(
            &d,
            &[
                (0, UNI),
                (1, D2),
                (2, D2),
                (3, D2),
                (4, depth_array),
                (5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                (6, SMP),
                (7, SMP),
                (9, SMP),
                (10, D2),
                (11, D2),
            ],
        );
        let shades = shade::Shades::new(&d, s);
        let t_shades = shades.view();
        let fine = SLANT.map(|n| sampler(&d, true, n));
        let fine2 = fine.clone();
        let (d2, l02, frame2, linear2, repeat2) = (d.clone(), l0.clone(), frame.clone(), linear.clone(), repeat.clone());
        let cover2 = t_canopy.clone();
        let make_shade: Box<dyn Fn() -> Shade> = Box::new(move || {
            let (d, l0, frame, linear, repeat, fine) = (&d2, &l02, &frame2, &linear2, &repeat2, &fine2);
            let shadow_tex = d.create_texture(&wgpu::TextureDescriptor {
                label: Some("shadow"),
                size: wgpu::Extent3d { width: SHADOW, height: SHADOW, depth_or_array_layers: 2 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let shadow = std::array::from_fn(|i| {
                shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            });
            let shadow_all = shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let sheet = tread::Sheet::new(d);
            let trod = sheet.view();
            let bind0 = std::array::from_fn(|i| bind(
                d,
                l0,
                vec![
                    (0, frame.as_entire_binding()),
                    (1, Rt(&t_sky)),
                    (2, Rt(&cover2)),
                    (3, Rt(&t_noise)),
                    (4, Rt(&shadow_all)),
                    (5, Rs(&cmp)),
                    (6, Rs(repeat)),
                    (7, Rs(linear)),
                    (9, Rs(&fine[i])),
                    (10, Rt(&trod)),
                    (11, Rt(&t_shades)),
                ],
            ));
            Shade { maps: shadow, bind: bind0, sheet }
        });
        let ls = layout(&d, &[(0, UNI), (8, UNI), (9, SMP)]);
        let bind_sh = std::array::from_fn(|k| std::array::from_fn(|i| {
            let u = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&[i as u32, 0, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            bind(&d, &ls, vec![(0, frame.as_entire_binding()), (8, u.as_entire_binding()), (9, Rs(&fine[k]))])
        }));

        // Models.
        let lay = Layouts {
            mesh: layout(&d, &[(0, D2), (1, D2), (2, UNI), (3, D2)]),
            imp: layout(&d, &[(0, D2), (1, D2), (4, UNI), (5, D2)]),
            car: layout(&d, &[(0, UNI), (1, RAW), (3, D2)]),
        };
        let dash = Dash::new(gpu, &paint.car);
        let beyond = s.beyond().map(|k| hills::land(&k, s, sun));
        let world = World::new(&d, &q, &lay, s, beyond.as_ref().map_or(&[], |l| &l.trees), paint, cond.night, dash.as_ref().map(|d| &d.view));

        // Ground.
        let arr = image(wgpu::TextureViewDimension::D2Array, true);
        let lg = layout(
            &d,
            &[(10, arr), (11, arr), (12, D2), (13, image(wgpu::TextureViewDimension::D2, false)), (14, UNI), (16, D2), (17, D2)],
        );
        let (id, look) = if snow { ("snow", SNOW_LOOK) } else if s.dry() { ("forest", DESERT_LOOK) } else { ("forest", FOREST_LOOK) };
        // The desert is made of the same pictures in other places.
        let from: &[usize] = if s.dry() { &DESERT_FROM } else { &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] };
        // The rock of all stages is the same, in its own tone.
        let rock = if snow { 3 } else { 5 };
        let set = |k: &str, srgb: bool| {
            let layers: Vec<_> = std::thread::scope(|sc| {
                let j: Vec<_> = (0..look.len())
                    .map(|i| {
                        let name = if i == rock { format!("cliff_{k}") } else { format!("{id}_{}_{k}", from[i]) };
                        sc.spawn(move || tex::mips(tex::load(format!("assets/ground/{name}.webp")), srgb))
                    })
                    .collect();
                j.into_iter().map(|j| tex::thrifty(&d, j.join().unwrap())).collect()
            });
            tex::upload(&d, &q, &layers, srgb, true)
        };
        let (alb, nrm, cliffs) = std::thread::scope(|sc| {
            let c = sc.spawn(|| cliffs::Cliffs::new(s, &tex::load("assets/ground/cliff_n.webp")));
            (set("a", true), set("n", false), c.join().unwrap())
        });
        let cliffs = (!cliffs.pieces.is_empty()).then(|| {
            let make = |c: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: c, usage });
            (make(bytemuck::cast_slice(&cliffs.v), wgpu::BufferUsages::VERTEX), make(bytemuck::cast_slice(&cliffs.i), wgpu::BufferUsages::INDEX), cliffs.pieces)
        });
        let ctl = tex::upload(&d, &q, &[land::control(s)], false, false);
        let side = tex::upload(&d, &q, &[land::sides(s)], false, false);
        let soil = tex::upload(&d, &q, &[land::soil(s)], false, false);
        let t = &s.terrain;
        let mut g = [[0.0f32; 4]; 18];
        g[0] = [t.x0 as f32, t.z0 as f32, (1.0 / (t.n as f64 * t.gs)) as f32, (1.0 / (t.nz as f64 * t.gs)) as f32];
        g[1] = [t.x0 as f32, t.z0 as f32, t.gs as f32, t.n as f32];
        for (i, l) in look.iter().enumerate() {
            g[2 + i] = [l[0], l[1], l[2], l[3]];
            g[14 + i / 4][i % 4] = l[4];
        }
        let m = &s.soil;
        if !m.map.is_empty() {
            let wide = |n: usize| (1.0 / (n as f64 * CELL)) as f32;
            g[17] = [wide(m.n), wide(m.nz), ON_ROAD as f32, if snow { 0.0 } else { ON_LAND as f32 }];
        }
        let gu = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&g),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let land_mesh = [1usize, 2, 4, 8]
            .into_iter()
            .map(|step| {
                let h = land::heights(s, step);
                let th = tex::raw(
                    &d,
                    &q,
                    [t.n as u32, t.nz as u32, 1],
                    wgpu::TextureFormat::R32Float,
                    bytemuck::cast_slice(&h),
                );
                let (v, i) = land::tile(step, t.gs);
                let b = bind(
                    &d,
                    &lg,
                    vec![
                        (10, Rt(&alb)),
                        (11, Rt(&nrm)),
                        (12, Rt(&ctl)),
                        (13, Rt(&th)),
                        (14, gu.as_entire_binding()),
                        (16, Rt(&side)),
                        (17, Rt(&soil)),
                    ],
                );
                (Mesh::new(&d, &v, &i), b)
            })
            .collect();
        let land_tiles = land::tiles(s);
        let roads = (0..s.n - 1)
            .step_by(96)
            .map(|y| {
                let j = (s.n - 1).min(y + 96);
                let (v, i) = land::road(s, y, j, 1, land::NEAR);
                let (fv, fi) = land::road(s, y, y + (j - y).div_ceil(4) * 4, 4, land::FAR);
                let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
                for p in &v {
                    lo = lo.min(p.p.into());
                    hi = hi.max(p.p.into());
                }
                RoadPiece { near: Mesh::new(&d, &v, &i), far: Mesh::new(&d, &fv, &fi), lo, hi }
            })
            .collect();
        let (hv, hi) = land::hills(s);
        let lr = layout(&d, &[(20, D2)]);
        let range = beyond.map(|l| {
            let t = tex::upload(&d, &q, &[hills::canopy()], false, false);
            (Mesh::new(&d, &l.v, &l.i), l.pieces, bind(&d, &lr, vec![(20, Rt(&t))]))
        });
        let (wv, wi) = land::water(s);
        let depth_ms = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: !gpu.plain,
        };
        let post_layout =
            layout(&d, &[(0, D2), (1, SMP), (2, UNI), (3, D2), (4, image(wgpu::TextureViewDimension::D3, true)), (5, D2), (6, depth_ms), (9, NEAR)]);
        let haze_layout = layout(&d, &[(0, depth_ms), (1, RAW), (2, RAW), (3, RAW), (4, UNI), (9, NEAR)]);
        let fx_layout = layout(&d, &[(0, D2), (1, D2), (2, depth_ms), (3, UNI), (9, NEAR)]);
        let lens_layout = layout(&d, &[(0, D2), (1, SMP), (2, UNI), (3, D2), (4, depth_ms), (9, NEAR)]);
        let fx_small = layout(&d, &[(3, UNI), (4, D2)]);
        let wear = tex::upload(&d, &q, &[body::noise()], false, false);
        let fx_u = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<fx::Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fx_plain = bind(&d, &fx_small, vec![(3, fx_u.as_entire_binding()), (4, Rt(&wear))]);
        let peb = fx::pebble();
        let marks: Vec<u32> = (0..(fx::ROWS * 4) as u32)
            .flat_map(|r| {
                (0..fx::SEGMENT as u32 / 2 - 1).flat_map(move |z| {
                    let (a, b) = (r * fx::SEGMENT as u32 + z, r * fx::SEGMENT as u32 + z + fx::SEGMENT as u32 / 2);
                    [a, b, a + 1, a + 1, b, b + 1]
                })
            })
            .collect();
        let made = |c: &[u8], usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: c, usage })
        };
        let n = grade::SIZE;
        let lut = tex::raw(&d, &q, [n, n, n], HDR, bytemuck::cast_slice(&grade::table(&cond.look)));
        let vbuf = |size: u64| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Renderer {
            pipes: vec![],
            make_pipes: {
                let (d, lay) = (d.clone(), lay.clone());
                let (p, f) = ([&post_layout, &lens_layout, &haze_layout].map(Clone::clone), [&fx_layout, &fx_small].map(Clone::clone));
                let (mixed, dry, plain) = (!s.soil.map.is_empty(), s.dry(), gpu.plain);
                let ls = ls.clone();
                Box::new(move |samples| pipelines(&d, out, &l0, &ls, &lay, [&lg, &lr], p.each_ref(), f.each_ref(), samples, plain, mixed, dry))
            },
            plain: gpu.plain,
            near: d.create_sampler(&Default::default()),
            two: [HDR, DEPTH].iter().all(|f| {
                d.features().contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
                    && gpu.adapter.get_texture_format_features(*f).flags.sample_count_supported(2)
            }),
            sky: [scale, 0.0, 1.0, 0.0],
            sh,
            map: [(-s.size[0] / 2.0) as f32, (-s.size[1] / 2.0) as f32, 1.0 / (cn[0] as f32 * 5.0), 1.0 / (cn[1] as f32 * 5.0)],
            snow,
            land: light::Land::of(s),
            water_y: s.water as f32,
            world,
            dash,
            lay,
            look: paint.clone(),
            lists: Lists::default(),
            shades,
            cover: (t_canopy, ls),
            shade: make_shade(),
            make_shade,
            bind_sh,
            land_inst: vbuf((land_tiles.len() * 8) as u64),
            land_tiles,
            veil: veil::Veil::new(s),
            land_mesh,
            roads,
            cliffs,
            hills: Mesh::new(&d, &hv, &hi),
            range,
            water: (!wi.is_empty()).then(|| Mesh::new(&d, &wv, &wi)),
            inst: vbuf(1 << 22),
            flat: vbuf(1 << 20),
            post_layout,
            post_u: d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            haze_u: d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 48,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            haze_layout,
            seen: None,
            rush: Vec2::ZERO,
            lut,
            linear,
            targets: None,
            time: 0.0,
            count: 0,
            fill: true,
            wide: None,
            stirred: false,
            fx: Fx::new(snow, &cond),
            tread: Default::default(),
            fx_tex: fx::sprites().map(|c| tex::upload(&d, &q, &[c], false, false)),
            fx_u,
            fx_layout,
            fx_plain,
            fx_buf: [1 << 18, 1 << 17, 1 << 10, 1 << 16, (fx::ROWS * 4 * fx::SEGMENT * 40) as u64].map(vbuf),
            wreck: debris::Wreck::new(snow, cond.night, cond.mist, cond.exposure, &paint.car),
            wreck_buf: [
                made(bytemuck::cast_slice(&debris::chip()), wgpu::BufferUsages::VERTEX),
                vbuf((debris::CHIPS * debris::SIZE) as u64),
                vbuf((debris::SPOTS * debris::SIZE) as u64),
            ],
            fx_marks: made(bytemuck::cast_slice(&marks), wgpu::BufferUsages::INDEX),
            corners: made(bytemuck::cast_slice(&[0u16, 1, 2, 2, 1, 3]), wgpu::BufferUsages::INDEX),
            pebble: (made(bytemuck::cast_slice(&peb), wgpu::BufferUsages::VERTEX), peb.len() as u32),
            glow_buf: vbuf(48 * 16),
            lens_u: d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            lens_layout,
            frame,
            cond,
            dev: d,
            q,
        }
    }

    fn target(&mut self, w: u32, h: u32, samples: u32) {
        if self.targets.as_ref().is_some_and(|t| t.size == [w, h] && t.samples == samples) {
            return;
        }
        let d = &self.dev;
        let whole = |w: u32, h: u32, samples: u32, format| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: if samples > 1 && format != DEPTH {
                    // Only its average is kept, so some cards need no memory for it.
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT
                } else {
                    wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST
                },
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let make = |w, h, samples, format| whole(w, h, samples, format).create_view(&Default::default());
        let sharp = whole(w, h, 1, HDR);
        let blurred = whole(w, h, 1, HDR);
        let hdr = sharp.create_view(&Default::default());
        let bloom: Vec<_> = (0..BLOOM).map(|i| make(w >> (i + 1), h >> (i + 1), 1, HDR)).collect();
        let depth = make(w, h, samples, DEPTH);
        // The exposure of this picture and the last one.
        let used = match self.targets.take() {
            // Another size of the same picture: the eye stays used to it.
            Some(t) => t.used,
            None => {
                self.seen = None;
                [make(1, 1, 1, HDR), make(1, 1, 1, HDR)]
            }
        };
        let step3 = |i: &wgpu::TextureView, b: &wgpu::TextureView, x: &wgpu::TextureView| {
            bind(
                d,
                &self.post_layout,
                vec![
                    (0, Rt(i)),
                    (1, Rs(&self.linear)),
                    (2, self.post_u.as_entire_binding()),
                    (3, Rt(b)),
                    (4, Rt(&self.lut)),
                    (5, Rt(x)),
                    (6, Rt(&depth)),
                    (9, Rs(&self.near)),
                ],
            )
        };
        let step = |i: &wgpu::TextureView, b: &wgpu::TextureView| step3(i, b, &used[0]);
        let mut binds = vec![step(&hdr, &hdr)];
        binds.extend((0..BLOOM - 1).map(|i| step(&bloom[i], &hdr)));
        binds.extend((1..BLOOM).rev().map(|i| step(&bloom[i], &hdr)));
        let last = [0, 1].map(|i| step3(&hdr, &bloom[0], &used[i]));
        let expose = [0, 1].map(|i| step3(&bloom[4], &hdr, &used[1 - i]));
        let fx = bind(
            d,
            &self.fx_layout,
            vec![
                (0, Rt(&self.fx_tex[0])),
                (1, Rt(&self.fx_tex[1])),
                (2, Rt(&depth)),
                (3, self.fx_u.as_entire_binding()),
                (9, Rs(&self.near)),
            ],
        );
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let wide = (h as f32 * 0.5 * 0.045).clamp(4.0, 60.0);
        let tile = wide.ceil() as u32;
        let soft = [
            make(hw, hh, 1, HDR),
            make(hw.div_ceil(tile), hh.div_ceil(tile), 1, HDR),
            make(hw, hh, 1, HDR),
            blurred.create_view(&Default::default()),
        ];
        let lens = [(&hdr, &hdr), (&soft[0], &soft[0]), (&soft[0], &soft[1]), (&hdr, &soft[2])].map(|(a, b)| {
            bind(
                d,
                &self.lens_layout,
                vec![(0, Rt(a)), (1, Rs(&self.linear)), (2, self.lens_u.as_entire_binding()), (3, Rt(b)), (4, Rt(&depth)), (9, Rs(&self.near))],
            )
        });
        let scene = blurred.create_view(&Default::default());
        let hz: [_; 6] = std::array::from_fn(|i| if i < 5 { make(hw, hh, 1, HAZE[i].1) } else { sharp.create_view(&Default::default()) });
        let haze = [
            [&scene, &scene, &scene],
            [&hz[0], &scene, &scene],
            [&hz[1], &scene, &scene],
            [&hz[0], &scene, &scene],
            [&hz[3], &scene, &scene],
            [&scene, &hz[2], &hz[4]],
        ]
        .map(|[a, b, c]| {
            let u = self.haze_u.as_entire_binding();
            bind(d, &self.haze_layout, vec![(0, Rt(&depth)), (1, Rt(a)), (2, Rt(b)), (3, Rt(c)), (4, u), (9, Rs(&self.near))])
        });
        self.targets = Some(Targets {
            scene,
            hz,
            haze,
            used,
            last,
            expose,
            whole: [sharp, blurred],
            soft,
            lens,
            tile,
            wide,
            size: [w, h],
            samples,
            fx,
            // Not needed without smoothing.
            msaa: if self.plain { make(1, 1, 1, HDR) } else { make(w, h, samples, HDR) },
            depth,
            hdr,
            bloom,
            binds,
        });
    }

    /// Shows something that happened to the car.
    pub fn event(&mut self, s: &Stage, car: &Vehicle, e: &Event) {
        self.world.hit(s, &e.kind);
        if !self.wreck.event(&mut self.fx, s, car, e) {
            self.fx.event(s, car, e, self.world.exhausts());
        }
    }
    /// The car was put somewhere else.
    pub fn moved(&mut self) {
        self.fx.moved();
        self.tread.moved(0);
        self.wreck.moved();
        self.world.car.refresh();
        self.wide = None;
    }
    /// How the car is painted now.
    pub fn look(&self) -> &Look {
        &self.look
    }
    /// Another car, or other paint.
    pub fn change_car(&mut self, gpu: &Gpu, d: Dressed) {
        let c = &self.cond;
        if d.look.car != self.look.car {
            self.dash = Dash::new(gpu, &d.look.car);
            self.wreck = debris::Wreck::new(self.snow, c.night, c.mist, c.exposure, &d.look.car);
        }
        self.look = d.look.clone();
        let dash = self.dash.as_ref().map(|d| &d.view);
        self.world.change_car(&self.dev, &self.q, &self.lay, d, c.night, dash);
    }

    pub fn tailor(&self) -> Tailor {
        Tailor { dev: self.dev.clone(), q: self.q.clone(), lay: self.lay.car.clone(), night: self.cond.night, mats: self.world.car_mats }
    }
    /// The same car turns into other paint, over the next moments.
    pub fn repaint(&mut self, p: Paint) {
        self.look = p.look.clone();
        self.world.repaint(&self.dev, &self.q, &self.lay, p);
    }
    pub fn fading(&self) -> bool {
        self.world.fading()
    }
    pub fn fade(&mut self, dt: f32) {
        self.world.fade(&self.dev, &self.q, &self.lay, dt);
    }

    /// A new start on a clean road.
    pub fn reset(&mut self, s: &Stage) {
        self.world.reset(s);
        self.fx.reset();
        self.tread.clear();
        self.wreck.reset();
        self.world.car.refresh();
        self.wide = None;
    }

    /// Puts the traces of the drive away and starts on a clean road, for a replay.
    pub fn set_aside(&mut self, s: &Stage, car: &str) -> Traces {
        let mut t = Traces { mess: self.world.mess(), dirt: self.clean(car) };
        self.exchange(&mut t.dirt);
        self.shade.sheet.forget();
        self.reset(s);
        t
    }
    fn clean(&self, car: &str) -> Dirt {
        let size = |b: &wgpu::Buffer| (b.size(), b.usage());
        let fresh = |b: &wgpu::Buffer| {
            let (size, usage) = size(b);
            self.dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false })
        };
        let bufs = [fresh(&self.fx_buf[4]), fresh(&self.wreck_buf[1]), fresh(&self.wreck_buf[2])];
        let c = &self.cond;
        let wreck = debris::Wreck::new(self.snow, c.night, c.mist, c.exposure, car);
        Dirt { tread: Default::default(), fx: Fx::new(self.snow, &self.cond), wreck, bufs }
    }

    /// Room for a second drive on the same stage, with a car of its own.
    pub fn half(&mut self, gpu: &Gpu, d: Dressed) -> Half {
        let look = d.look.clone();
        let dash = Dash::new(gpu, &look.car);
        let own = self.world.other(&self.dev, &self.q, &self.lay, d, self.cond.night, dash.as_ref().map(|d| &d.view));
        Half {
            dirt: self.clean(&look.car),
            own,
            dash,
            look,
            shade: (self.make_shade)(),
            targets: None,
            seen: None,
            rush: Vec2::ZERO,
            time: self.time,
            count: 0,
            fill: true,
            wide: None,
            stirred: false,
        }
    }
    /// The other drive takes the place of this one. Everything that was asked of the renderer for one
    /// of them is asked for the other from here on.
    pub fn swap(&mut self, h: &mut Half) {
        use std::mem::swap;
        self.exchange(&mut h.dirt);
        self.world.swap(&mut h.own);
        swap(&mut self.dash, &mut h.dash);
        swap(&mut self.look, &mut h.look);
        swap(&mut self.shade, &mut h.shade);
        swap(&mut self.targets, &mut h.targets);
        swap(&mut self.seen, &mut h.seen);
        swap(&mut self.rush, &mut h.rush);
        swap(&mut self.time, &mut h.time);
        swap(&mut self.count, &mut h.count);
        swap(&mut self.fill, &mut h.fill);
        swap(&mut self.wide, &mut h.wide);
        swap(&mut self.stirred, &mut h.stirred);
    }
    pub fn put_back(&mut self, s: &Stage, mut t: Traces) {
        self.exchange(&mut t.dirt);
        self.shade.sheet.forget();
        self.world.lay(s, t.mess);
        self.moved();
    }
    fn exchange(&mut self, t: &mut Dirt) {
        std::mem::swap(&mut self.fx, &mut t.fx);
        std::mem::swap(&mut self.tread, &mut t.tread);
        std::mem::swap(&mut self.wreck, &mut t.wreck);
        let [a, b, c] = &mut t.bufs;
        std::mem::swap(&mut self.fx_buf[4], a);
        let [_, x, y] = &mut self.wreck_buf;
        std::mem::swap(x, b);
        std::mem::swap(y, c);
    }
    /// A clean road but for the things knocked over so far, each with the seconds since.
    pub fn strew<'a>(&mut self, s: &Stage, hits: impl Iterator<Item = (f64, &'a EventKind)>) {
        self.reset(s);
        let mut last: Option<f64> = None;
        let pass = |w: &mut World, t: f64| {
            let n = (t.clamp(0.0, 8.0) * 30.0) as usize;
            (0..n).for_each(|_| w.animate(s, 1.0 / 30.0));
        };
        for (ago, e) in hits {
            if let Some(l) = last {
                pass(&mut self.world, l - ago);
            }
            self.world.hit(s, e);
            last = Some(ago);
        }
        if let Some(l) = last {
            pass(&mut self.world, l);
        }
    }
    /// Lets time pass for dust and debris without a picture.
    pub fn pass(&mut self, s: &Stage, car: &Vehicle, view: &View, dt: f32) {
        self.world.animate(s, dt);
        self.tread_on(s, car, dt);
        self.wreck.update(&mut self.fx, s, car, dt);
        let eye = self.eye(view, 16.0 / 9.0);
        self.fx.update(s, car, dt, &eye, self.world.exhausts());
    }
    /// The car presses down what grows beside the road.
    fn tread_on(&mut self, s: &Stage, car: &Vehicle, dt: f32) {
        let slides = std::array::from_fn(|i| car.wheels[i].contact.then_some(car.wheels[i].slide));
        self.tread.drive(s, 0, car.pos, car.quat, car.car, Some(slides), dt);
    }
    fn eye(&self, v: &View, aspect: f32) -> fx::Eye {
        fx::Eye {
            pos: v.pos,
            dir: v.axes.z_axis,
            k: 1.0 / (v.fov / 2.0).tan(),
            aspect,
            near: v.near,
            inside: v.inside,
            sun: self.cond.sun_dir(),
        }
    }

    pub fn draw(&mut self, s: &Stage, shot: &Shot, out: &wgpu::TextureView, w: u32, h: u32) {
        // Only the last pass draws at the size of the page.
        let spot = shot.part.map(|[x, y]| [x, y, w, h].map(|v| v as f32));
        let k = shot.scale.min(8192.0 / w.max(h) as f32);
        let [w, h] = [w, h].map(|v| ((v as f32 * k).round() as u32).max(16));
        let samples = if self.plain { 1 } else if self.two { SMOOTH[shot.detail.smooth as usize] } else { 4 };
        let pipes = match self.pipes.iter().find(|p| p.0 == samples) {
            Some(p) => p.1.clone(),
            None => {
                crate::journal::note("prepares drawing");
                self.pipes.push((samples, std::sync::Arc::new((self.make_pipes)(samples))));
                crate::journal::note("ready to draw");
                self.pipes.last().unwrap().1.clone()
            }
        };
        self.shades.fill(&self.dev, &self.q, s, self.cond.sun_dir(), &shade::Scene {
            world: &self.world,
            cover: &self.cover.0,
            cover_size: [1.0 / self.map[2], 1.0 / self.map[3]],
            lay: &self.cover.1,
            solid: &pipes.sh_solid,
            leaf: &pipes.sh_leaf,
            flat: &pipes.sh_imp,
        });
        let slant = shot.detail.slant as usize;
        self.target(w, h, samples);
        self.time += shot.dt;
        self.count = self.count.wrapping_add(1);
        self.world.animate(s, shot.dt);
        if let Some(car) = shot.car {
            self.tread_on(s, car, shot.dt);
            for g in shot.ghosts.iter().filter(|g| g.id > 0) {
                self.tread.drive(s, g.id, g.pos, g.quat, car.car, None, shot.dt);
            }
        }
        self.shade.sheet.update(&self.q, &mut self.tread, shot.view.pos);
        let v = &shot.view;
        let (r, u, f) = (v.axes.x_axis, v.axes.y_axis, v.axes.z_axis);
        let ty = (v.fov / 2.0).tan();
        let tx = ty * w as f32 / h as f32;
        // Reversed depth without a far limit.
        let row = |a: Vec3, k: f32| Vec4::new(a.x, a.y, a.z, -a.dot(v.pos)) * k;
        let rows = [row(r, 1.0 / tx), row(u, 1.0 / ty), Vec4::new(0.0, 0.0, 0.0, v.near), row(f, 1.0)];
        let vp = Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose();
        let fw = rows[3];
        // How the view moves, evened out: trees that rush past are drawn more simply. A photo has none of that.
        let go = match self.seen {
            None => shot.car.map(|c| Vec2::new(c.vel[0] as f32, c.vel[2] as f32)),
            Some((p, _)) => Some((v.pos - p).xz() / shot.dt.max(1e-4)).filter(|g| shot.dt > 0.0 && g.length() < 100.0),
        };
        if shot.lens.is_some_and(|l| l.fine) {
            self.rush = Vec2::ZERO;
        } else if let Some(go) = go {
            let k = if self.seen.is_none() { 1.0 } else { 1.0 - (-shot.dt / 0.7).exp() };
            self.rush += (go - self.rush) * k;
        }
        let zoom = ty / 25f32.to_radians().tan() * shot.small * if shot.detail.scenery { 1.0 } else { 2.5 };
        let mut veil = std::mem::take(&mut self.veil);
        veil.look(s, v.pos, f, tx.hypot(ty).atan() * 1.1);
        let sight = Sight {
            veil: &veil,
            pos: v.pos,
            planes: [fw + rows[0], fw - rows[0], fw + rows[1], fw - rows[1], fw],
            zoom,
            rush: self.rush * world::HASTE,
            low: zoom.clamp(0.5, 4.0),
            half: shot.part.is_some(),
            fog: self.cond.fog,
            // Over mountains clear air is clearer, but rain and mist stay as they are.
            haze: if self.range.is_none() { 0.0 } else { 1.0 - 0.4 * (1.0 - (self.cond.fog[3] - 2e-4) / 3e-4).clamp(0.0, 1.0) },
        };

        // Shadow maps: a sharp one near the car, a wide one ahead. The wide one hardly changes and
        // is kept until the view has moved some way.
        let sun = self.cond.sun_dir();
        let l = Vec3::Y.cross(sun).normalize();
        let hh = sun.cross(l).normalize();
        let car = shot.car.map_or(v.pos, |c| Vec3::from(c.pos.map(|x| x as f32)));
        let ahead = Vec3::new(f.x, f.y * 0.3, f.z).normalize();
        let far = v.pos.distance(car);
        let k = ((far - 25.0) / 40.0).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let mut at = [
            v.pos.lerp(car, 0.5 + 0.5 * k) + ahead * REACH[0] * 0.55 * (1.0 - k),
            v.pos + ahead * (REACH[1] * 0.64).max(far - 60.0),
        ];
        at[1].y = car.y;
        let want = at[1];
        for (c, reach) in at.iter_mut().zip(REACH) {
            let px = 2.0 * reach / SHADOW as f32;
            let snap = |a: Vec3| (c.dot(a) / px).round() * px - c.dot(a);
            *c += l * snap(l) + hh * snap(hh);
        }
        let stirs = self.world.stirs();
        let still = !stirs && !std::mem::replace(&mut self.stirred, stirs);
        let kept = self.wide.filter(|(c, age)| still && lasts(c.distance(at[1]), *age));
        let (c, age) = kept.map_or((at[1], 0), |(c, age)| (c, age + 1));
        (at[1], self.wide) = (c, Some((c, age)));
        let shift = [l, hh].map(|a| (want - c).dot(a) / REACH[1]);
        let light: [Mat4; 2] = std::array::from_fn(|i| {
            let c = at[i];
            let row = |a: Vec3, k: f32, o: f32| Vec4::new(a.x, a.y, a.z, -a.dot(c)) * k + Vec4::W * o;
            Mat4::from_cols(
                row(l, 1.0 / REACH[i], 0.0),
                row(hh, 1.0 / REACH[i], 0.0),
                row(-sun, 1.0 / 419.0, 209.0 / 419.0),
                Vec4::W,
            )
            .transpose()
        });
        let cast = [Some((at[0], REACH[0])), kept.is_none().then_some((at[1], REACH[1]))];
        let mut lists = std::mem::take(&mut self.lists);
        self.world.fell(&self.q, s);
        let lod = self.world.gather(s, shot.car, &self.tread, &sight, sun, cast, self.fill, &mut lists);
        self.fill = false;
        if let Some(car) = shot.car {
            if let Some(d) = self.dash.as_mut().filter(|d| v.inside || d.blank()) {
                d.update(car, &shot.trip, shot.dt);
            }
            let on = body::Lights { on: shot.lamps, night: self.cond.night, exposure: self.cond.exposure, inside: v.inside, dirt: shot.dirt };
            self.world.car.update(&self.q, car, &on, self.snow, shot.dt);
        }
        let ghosts: Vec<_> = shot
            .ghosts
            .iter()
            .filter(|g| g.strength > 0.01)
            .filter_map(|g| {
                let p = Vec3::from(g.pos.map(|x| x as f32));
                let d = p.distance(v.pos) * zoom;
                sight.shows(p - 3.0, p + 3.0).then_some((g, if d < 14.0 { None } else { Some((d > 45.0) as usize) }))
            })
            .take(body::GHOSTS)
            .collect();
        for (i, (g, _)) in ghosts.iter().enumerate() {
            self.world.car.haunt(&self.q, i, g, self.cond.exposure);
        }

        let c = &self.cond;
        let mut lamps = [[0.0; 4]; 4];
        if let (true, Some(car)) = (shot.lamps, shot.car) {
            let q = Quat::from_array(car.quat.map(|x| x as f32));
            for (i, p) in self.world.lamps().into_iter().enumerate() {
                lamps[i * 2] = v4(Vec3::from(car.pos.map(|x| x as f32)) + q * p, 34.0 * self.world.car.beam[i]);
                lamps[i * 2 + 1] = v4(q * Vec3::new(0.0, -0.045, 1.0).normalize(), 0.0);
            }
        }
        let wet = if c.rain { 1.0 } else if c.mist > 0.5 { 0.8 } else { 0.0 };
        let sc = c.sun.map(|x| x * c.intensity);
        let eye = self.eye(v, w as f32 / h as f32);
        let (mut w2c, mut body, mut wh) = (Mat4::IDENTITY, [0.0; 4], [0.0; 4]);
        if let Some(car) = shot.car {
            self.wreck.update(&mut self.fx, s, car, shot.dt);
            self.fx.update(s, car, shot.dt, &eye, self.world.exhausts());
            let q = Quat::from_array(car.quat.map(|x| x as f32));
            w2c = Mat4::from_rotation_translation(q, Vec3::from(car.pos.map(|x| x as f32))).inverse();
            let c = car.car;
            body = [c.body.w as f32 / 2.0, c.body.h as f32, c.body.l as f32 / 2.0, 0.74];
            let air = (car.pos[1] - s.ground(car.pos[0], car.pos[2]).h).clamp(0.0, 2.0);
            wh = [c.track_f / 2.0, c.track_r / 2.0, c.wheelbase / 2.0, air].map(|x| x as f32);
        }
        let frame = Frame {
            w2c: w2c.to_cols_array_2d(),
            body,
            wh,
            vp: vp.to_cols_array_2d(),
            light: light.map(|m| m.to_cols_array_2d()),
            right: v4(r, tx),
            up: v4(u, ty),
            fwd: v4(f, 0.0),
            cam: v4(v.pos, self.time),
            sun: v4(sun, c.amb),
            sunc: a4(sc, c.env),
            foga: c.fog,
            fogt: a4(c.tint, c.haze()),
            fogs: a4(c.glow, wet),
            skyp: self.sky,
            map: self.map,
            shift: [shift[0], shift[1], shot.detail.shadows as f32, sight.haze],
            wind: [0.92, 0.0, 0.39, c.wind],
            lod: [lod[0], lod[1], lod[2], 55.0],
            centre: v4(v.pos, sight.low),
            pixel: [ty / h as f32, if samples > 2 { samples as f32 } else { 1.0 }, if samples > 1 { 0.06 } else { 0.4 }, world::BLUR],
            rush: [sight.rush.x, sight.rush.y, world::DEEP[0], world::DEEP[1]],
            push: v4(car, !self.tread.is_empty() as u8 as f32),
            disc: a4(c.disc(), self.water_y),
            ground: a4(c.ground(self.land), self.snow as u8 as f32),
            lamps,
            rear: if shot.car.is_some() { self.world.car.rear } else { [[0.0; 4]; 3] },
            sh: self.sh,
        };
        self.q.write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
        let fill = |b: &mut wgpu::Buffer, data: &[u8]| {
            if data.len() as u64 > b.size() {
                *b = self.dev.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: (data.len() as u64).next_power_of_two(),
                    usage: b.usage(),
                    mapped_at_creation: false,
                });
            }
            if !data.is_empty() {
                self.q.write_buffer(b, 0, data);
            }
        };
        fill(&mut self.inst, bytemuck::cast_slice(&lists.inst));
        fill(&mut self.flat, bytemuck::cast_slice(&lists.flat));
        let mut by: [Vec<[f32; 2]>; 4] = Default::default();
        for (p, lo, hi) in &self.land_tiles {
            if sight.shows(*lo, *hi) {
                let d = (v.pos.clamp(*lo, *hi) - v.pos).length() * sight.zoom;
                by[if d < 200.0 { 0 } else if d < 430.0 { 1 } else if d < 900.0 && sight.clear(*lo, *hi) { 2 } else { 3 }].push(*p);
            }
        }
        self.q.write_buffer(&self.land_inst, 0, bytemuck::cast_slice(&by.concat()));
        self.q.write_buffer(&self.fx_u, 0, bytemuck::bytes_of(&self.fx.uniform(&eye, w as f32, h as f32)));
        let b = &mut self.fx.batch;
        fill(&mut self.fx_buf[0], bytemuck::cast_slice(&b.puffs));
        fill(&mut self.fx_buf[1], bytemuck::cast_slice(&b.streaks));
        fill(&mut self.fx_buf[2], bytemuck::cast_slice(&b.flames));
        fill(&mut self.fx_buf[3], bytemuck::cast_slice(&b.bits));
        // Rows that follow each other go in one piece: thousands are cleared at every start.
        for l in b.marks.chunk_by(|a, b| a.0 + 1 == b.0) {
            let data: Vec<_> = l.iter().map(|v| v.1).collect();
            self.q.write_buffer(&self.fx_buf[4], (l[0].0 * fx::SEGMENT * 40) as u64, bytemuck::cast_slice(&data));
        }
        b.marks.clear();
        for (b, r) in self.wreck_buf[1..].iter().zip([&mut self.wreck.chips, &mut self.wreck.spots]) {
            if let Some((at, d)) = r.changed() {
                self.q.write_buffer(b, (at * debris::SIZE) as u64, bytemuck::cast_slice(d));
            }
        }
        fill(&mut self.glow_buf, bytemuck::cast_slice(&self.world.car.glow));
        let t = self.targets.as_ref().unwrap();
        let lens = shot.lens.and_then(|l| {
            let f = 0.5 * FILM / ty;
            let focus = l.focus.max(f * 4.0);
            // Radius in pixels of the half picture of something far away.
            let k = f * f / (l.fstop * (focus - f)) / FILM * h as f32 * 0.25;
            let look = [t.tile as f32, if l.fine { 160.0 } else { 40.0 }, 0.0, 0.0];
            (k > 0.15).then_some([[k, focus, t.wide, v.near], look])
        });
        if let Some(u) = &lens {
            self.q.write_buffer(&self.lens_u, 0, bytemuck::cast_slice(u));
        }
        // Used to the light at once after a cut.
        let cut = self.seen.replace((v.pos, f)).is_none_or(|(p, d)| p.distance_squared(v.pos) > 36.0 || d.dot(f) < 0.8);
        let aspect = w as f32 / h as f32;
        let deep = sun.dot(f);
        let (sx, sy) = (0.5 + 0.5 * sun.dot(r) / (deep * tx), 0.5 - 0.5 * sun.dot(u) / (deep * ty));
        let near = -0.15..1.15;
        let facing = deep > 0.05 && !c.night && near.contains(&sx) && near.contains(&sy);
        let post = [
            [shot.gain, 0.045, 0.1, (self.count % 997) as f32],
            [c.exposure, shot.dt, cut as u8 as f32, c.key],
            [sx, sy, facing as u8 as f32, aspect],
            a4(c.glow.map(|x| x * 0.55), 0.0),
        ];
        let beams = c.beams > 0.0 && shot.detail.beams;
        let high = v.pos.y - s.ground(v.pos.x as f64, v.pos.z as f64).h as f32;
        let thick = 0.0125 * (-(high - 6.0) * 0.07).exp().clamp(0.08, 1.0) * (1.0 + 1.5 * c.mist);
        let haze = [[thick, 130.0, 3.2 * c.beams, c.exposure], [h as f32 * 0.25 / ty, v.near, beams as u8 as f32, 0.0], [w as f32, h as f32, 0.0, 0.0]];
        self.q.write_buffer(&self.haze_u, 0, bytemuck::cast_slice(&haze));
        self.q.write_buffer(&self.post_u, 0, bytemuck::cast_slice(&post));

        let mut e = self.dev.create_command_encoder(&Default::default());
        let (p, wd) = (&pipes, &self.world);
        // With light scenery the car has fewer triangles too, but not around the driver's eyes.
        let less = !shot.detail.scenery;
        let body = |rp: &mut wgpu::RenderPass, pass: Pass, pipe: &wgpu::RenderPipeline, rough: Option<usize>| {
            if shot.car.is_none() {
                return;
            }
            let c = &wd.car;
            rp.set_pipeline(pipe);
            rp.set_bind_group(2, &c.bind, &[]);
            rp.set_vertex_buffer(0, c.vb.slice(..));
            rp.set_vertex_buffer(1, c.inst.slice(..));
            rp.set_index_buffer(c.ib.slice(..), wgpu::IndexFormat::Uint32);
            for g in c.geos.iter().filter(|g| wd.mats[g.mat].pass == pass && c.shown[g.spot]) {
                rp.set_bind_group(1, &wd.mats[g.mat].bind, &[]);
                for (ix, at) in c.draws(g, rough, false) {
                    rp.draw_indexed(ix, 0, at..at + 1);
                }
            }
        };
        for i in (0..2).filter(|i| cast[*i].is_some()) {
            let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shade.maps[i], 1.0, true)),
                ..Default::default()
            });
            rp.set_bind_group(0, &self.bind_sh[slant][i], &[]);
            if let Some((vb, ib, pieces)) = &self.cliffs {
                rp.set_pipeline(&p.sh_cliff);
                rp.set_vertex_buffer(0, vb.slice(..));
                rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint16);
                for x in pieces.iter().filter(|x| (v.pos.clamp(x.lo, x.hi) - v.pos).length() < REACH[i] * 1.2) {
                    rp.draw_indexed(x.levels[i].clone(), x.base, 0..1);
                }
            }
            rp.set_vertex_buffer(0, wd.vb.slice(..));
            rp.set_vertex_buffer(1, self.inst.slice(..));
            rp.set_index_buffer(wd.ib.slice(..), wgpu::IndexFormat::Uint32);
            for (pass, pipe) in [(Pass::Solid, &p.sh_solid), (Pass::Leaf, &p.sh_leaf)] {
                rp.set_pipeline(pipe);
                for x in lists.shadow[i].iter().filter(|x| wd.mats[x.geo.mat].pass == pass) {
                    rp.set_bind_group(1, &wd.mats[x.geo.mat].bind, &[]);
                    rp.draw_indexed(x.geo.first..x.geo.first + x.geo.count, x.geo.base, x.inst.clone());
                }
            }
            if i == 0 {
                body(&mut rp, Pass::Solid, &p.sh_car, (less || sight.half).then_some(1));
            }
            rp.set_pipeline(&p.sh_imp);
            rp.set_vertex_buffer(0, self.flat.slice(..));
            for (sp, r) in &lists.flat_draws[i] {
                rp.set_bind_group(1, &wd.species[*sp].bind, &[]);
                rp.draw(0..6, r.clone());
            }
        }
        {
            let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: if self.plain { &t.scene } else { &t.msaa },
                    depth_slice: None,
                    resolve_target: (!self.plain).then_some(&t.scene),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: if self.plain { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
                    },
                })],
                depth_stencil_attachment: Some(depth(&t.depth, 0.0, true)),
                ..Default::default()
            });
            rp.set_bind_group(0, &self.shade.bind[slant], &[]);
            let models = |rp: &mut wgpu::RenderPass, pass: Pass, pipe: &wgpu::RenderPipeline, fades: bool| {
                rp.set_pipeline(pipe);
                rp.set_vertex_buffer(0, wd.vb.slice(..));
                rp.set_vertex_buffer(1, self.inst.slice(..));
                rp.set_index_buffer(wd.ib.slice(..), wgpu::IndexFormat::Uint32);
                for x in lists.draws.iter().filter(|x| wd.mats[x.geo.mat].pass == pass && (pass != Pass::Solid || x.fades == fades)) {
                    rp.set_bind_group(1, &wd.mats[x.geo.mat].bind, &[]);
                    rp.draw_indexed(x.geo.first..x.geo.first + x.geo.count, x.geo.base, x.inst.clone());
                }
            };
            models(&mut rp, Pass::Solid, &p.solid_whole, false);
            models(&mut rp, Pass::Solid, &p.solid, true);
            let rough = (less && !v.inside).then_some(0);
            if wd.car.whole() {
                body(&mut rp, Pass::Solid, &p.car, rough);
            } else {
                p.car_torn.iter().for_each(|pipe| body(&mut rp, Pass::Solid, pipe, rough));
            }
            rp.set_pipeline(&p.road);
            rp.set_bind_group(1, &self.land_mesh[0].1, &[]);
            for x in &self.roads {
                let d = (v.pos.clamp(x.lo, x.hi) - v.pos).length() * sight.zoom;
                if d < 2600.0 && sight.shows(x.lo, x.hi) {
                    let m = if d < 130.0 { &x.near } else { &x.far };
                    m.bind(&mut rp);
                    rp.draw_indexed(0..m.n, 0, 0..1);
                }
            }
            if let Some((vb, ib, pieces)) = &self.cliffs {
                rp.set_pipeline(&p.cliff);
                rp.set_vertex_buffer(0, vb.slice(..));
                rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint16);
                for x in pieces {
                    let d = (v.pos.clamp(x.lo, x.hi) - v.pos).length() * sight.zoom;
                    if d < 700.0 && sight.shows(x.lo, x.hi) {
                        rp.draw_indexed(x.levels[if d < 45.0 { 0 } else if d < 130.0 { 1 } else { 2 }].clone(), x.base, 0..1);
                    }
                }
            }
            rp.set_pipeline(&p.land);
            let mut a = 0;
            for (i, (m, b)) in self.land_mesh.iter().enumerate() {
                let n = by[i].len() as u32;
                if n > 0 {
                    m.bind(&mut rp);
                    rp.set_vertex_buffer(1, self.land_inst.slice(..));
                    rp.set_bind_group(1, b, &[]);
                    rp.draw_indexed(0..m.n, 0, a..a + n);
                }
                a += n;
            }
            rp.set_bind_group(1, &self.fx_plain, &[]);
            rp.set_pipeline(&p.mark);
            rp.set_vertex_buffer(0, self.fx_buf[4].slice(..));
            rp.set_index_buffer(self.fx_marks.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..(fx::ROWS * 4 * (fx::SEGMENT / 2 - 1) * 6) as u32, 0, 0..1);
            if self.wreck.spots.top > 0 {
                rp.set_pipeline(&p.spot);
                rp.set_vertex_buffer(0, self.wreck_buf[2].slice(..));
                rp.draw(0..6, 0..self.wreck.spots.top as u32);
            }
            if self.wreck.chips.top > 0 {
                rp.set_pipeline(&p.chip);
                rp.set_vertex_buffer(0, self.wreck_buf[0].slice(..));
                rp.set_vertex_buffer(1, self.wreck_buf[1].slice(..));
                rp.draw(0..72, 0..self.wreck.chips.top as u32);
            }
            if !self.fx.batch.bits.is_empty() {
                rp.set_pipeline(&p.bit);
                rp.set_vertex_buffer(0, self.pebble.0.slice(..));
                rp.set_vertex_buffer(1, self.fx_buf[3].slice(..));
                rp.draw(0..self.pebble.1, 0..self.fx.batch.bits.len() as u32);
            }
            models(&mut rp, Pass::Leaf, &p.leaf, true);
            rp.set_pipeline(&p.flat);
            rp.set_vertex_buffer(0, wd.far_buf.slice(..));
            rp.set_index_buffer(self.corners.slice(..), wgpu::IndexFormat::Uint16);
            for (i, n) in &lists.far {
                let c = &wd.far[*i];
                rp.set_bind_group(1, &wd.species[c.species].bind, &[]);
                rp.draw_indexed(0..6, 0, c.range.start..c.range.start + n);
            }
            if let Some((sp, b, n)) = &wd.people {
                rp.set_pipeline(&p.imp);
                rp.set_vertex_buffer(0, b.slice(..));
                rp.set_bind_group(1, &wd.species[*sp].bind, &[]);
                rp.draw_indexed(0..6, 0, 0..*n);
            }
            if let Some((m, pieces, b)) = &self.range {
                rp.set_pipeline(&p.range);
                rp.set_bind_group(1, b, &[]);
                m.bind(&mut rp);
                for x in pieces.iter().filter(|x| sight.shows(x.lo, x.hi)) {
                    let i = if shot.detail.scenery && sight.clear(x.lo, x.hi) { &x.fine } else { &x.rough };
                    rp.draw_indexed(i.clone(), 0, 0..1);
                }
            } else {
                rp.set_pipeline(&p.hills);
                self.hills.bind(&mut rp);
                rp.draw_indexed(0..self.hills.n, 0, 0..1);
            }
            rp.set_pipeline(&p.sky);
            rp.draw(0..3, 0..1);
            if let Some(m) = &self.water {
                rp.set_pipeline(&p.water);
                m.bind(&mut rp);
                rp.draw_indexed(0..m.n, 0, 0..1);
            }
            models(&mut rp, Pass::Glass, &p.glass, true);
            body(&mut rp, Pass::Glass, &p.car_glass, None);
            for (i, (_, rough)) in ghosts.iter().enumerate() {
                let c = &wd.car;
                rp.set_vertex_buffer(0, c.vb.slice(..));
                rp.set_index_buffer(c.ib.slice(..), wgpu::IndexFormat::Uint32);
                c.haunting(&mut rp, i);
                for pipe in &p.ghost {
                    rp.set_pipeline(pipe);
                    for g in c.geos.iter().filter(|g| wd.mats[g.mat].pass == Pass::Solid) {
                        rp.set_bind_group(1, &wd.mats[g.mat].bind, &[]);
                        for (ix, at) in c.draws(g, *rough, true) {
                            rp.draw_indexed(ix, 0, at..at + 1);
                        }
                    }
                }
            }
        }
        for i in 0..5 {
            // Without shade the picture of it is just white.
            let shade = shot.detail.shade;
            let bare = !shade && i == 2;
            if [shade || beams, shade, true, beams, beams][i] {
                let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(HAZE[i].0),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &t.hz[i],
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(if bare { wgpu::Color::WHITE } else { wgpu::Color::BLACK }), store: wgpu::StoreOp::Store },
                    })],
                    ..Default::default()
                });
                if bare {
                    continue;
                }
                rp.set_pipeline(&p.haze[i]);
                rp.set_bind_group(0, &self.shade.bind[slant], &[]);
                rp.set_bind_group(1, &t.haze[i], &[]);
                rp.draw(0..3, 0..1);
            }
        }
        {
            let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("effects"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.hdr,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            rp.set_bind_group(0, &self.shade.bind[slant], &[]);
            // The scene with shade and sunbeams first, in the same pass: the picture is written only once.
            rp.set_pipeline(&p.haze[5]);
            rp.set_bind_group(1, &t.haze[5], &[]);
            rp.draw(0..3, 0..1);
            rp.set_bind_group(1, &t.fx, &[]);
            let b = &self.fx.batch;
            for (k, pipe, verts, n) in
                [(0, &p.puff, 54, b.puffs.len()), (1, &p.streak, 6, b.streaks.len()), (2, &p.flame, 6, b.flames.len())]
            {
                if n > 0 {
                    rp.set_pipeline(pipe);
                    rp.set_vertex_buffer(0, self.fx_buf[k].slice(..));
                    rp.draw(0..verts, 0..n as u32);
                }
            }
            if lamps[0][3] + lamps[2][3] > 0.0 && c.night {
                rp.set_pipeline(&p.beam);
                rp.draw(0..3, 0..1);
            }
            if shot.car.is_some() && !wd.car.glow.is_empty() && !v.inside {
                rp.set_pipeline(&p.glow);
                rp.set_vertex_buffer(0, self.glow_buf.slice(..));
                rp.draw(0..6, 0..wd.car.glow.len() as u32);
            }
            rp.set_pipeline(&p.air);
            for (i, n) in self.fx.weather().enumerate() {
                let i = i as u32 * 100000;
                rp.draw(0..6, i..i + n);
            }
        }
        let full = |e: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, b: &wgpu::BindGroup, keep: bool, spot: Option<[f32; 4]>| {
            let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if keep { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if let Some([x, y, w, h]) = spot {
                rp.set_viewport(x, y, w, h, 0.0, 1.0);
            }
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, b, &[]);
            rp.draw(0..3, 0..1);
        };
        if lens.is_some() {
            for i in 0..4 {
                full(&mut e, &t.soft[i], &p.lens[i], &t.lens[i], false, None);
            }
            let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
            e.copy_texture_to_texture(t.whole[1].as_image_copy(), t.whole[0].as_image_copy(), size);
        }
        for i in 0..BLOOM {
            full(&mut e, &t.bloom[i], if i == 0 { &p.first } else { &p.down }, &t.binds[i], false, None);
        }
        for i in 0..BLOOM - 1 {
            full(&mut e, &t.bloom[BLOOM - 2 - i], &p.upward, &t.binds[BLOOM + i], true, None);
        }
        let now = (self.count & 1) as usize;
        full(&mut e, &t.used[now], &p.expose, &t.expose[now], false, None);
        full(&mut e, out, &p.last, &t.last[now], spot.is_some(), spot);
        self.q.submit([e.finish()]);
        self.lists = lists;
        self.veil = veil;
    }
}

const NONE: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Zero,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// Whether the wide shadow map still does, `d` metres from where it should be. It reaches 8 m
/// farther than shadows are drawn from it.
fn lasts(d: f32, age: u32) -> bool {
    d <= 8.0 && (age < 30 || d <= 0.3) && age < 120
}

fn depth(view: &wgpu::TextureView, clear: f32, keep: bool) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: if keep { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
        }),
        stencil_ops: None,
    }
}

/// Gain, tile size and roughness of each ground material.
const FOREST_LOOK: &[[f32; 5]] = &[
    [1.16, 1.12, 1.08, 2.6, 0.96],
    [1.18, 1.17, 1.15, 2.9, 0.97],
    [0.92, 1.02, 0.8, 2.4, 0.95],
    [0.36, 0.47, 0.38, 2.6, 0.97],
    [0.5, 0.6, 0.74, 2.7, 0.95],
    [0.66, 0.68, 0.69, 7.5, 0.9],
    [0.52, 0.55, 0.58, 3.4, 0.9],
    [0.95, 0.95, 0.95, 2.6, 0.82],
    // Sand, mud and clay.
    [0.86, 0.84, 0.8, 3.1, 0.95],
    [1.0, 1.0, 1.0, 3.6, 0.6],
    [0.66, 0.72, 0.78, 3.8, 0.72],
];
/// Sand where grass grows elsewhere, stones and dry earth instead of the floor of a forest.
const DESERT_FROM: [usize; 11] = [0, 1, 8, 1, 10, 5, 6, 8, 8, 9, 10];
const DESERT_LOOK: &[[f32; 5]] = &[
    [1.42, 1.26, 1.08, 2.6, 0.97],
    [1.36, 1.22, 1.04, 2.9, 0.97],
    [0.92, 0.88, 0.80, 3.4, 0.97],
    [1.22, 1.06, 0.88, 3.1, 0.97],
    [1.05, 0.98, 0.88, 4.1, 0.95],
    [1.25, 0.98, 0.74, 7.5, 0.95],
    [0.62, 0.61, 0.6, 3.4, 0.92],
    [0.82, 0.79, 0.72, 2.8, 0.95],
    [0.96, 0.92, 0.84, 3.1, 0.96],
    [1.0, 1.0, 1.0, 3.6, 0.7],
    [1.1, 0.98, 0.86, 3.8, 0.9],
];
const SNOW_LOOK: &[[f32; 5]] = &[
    [1.98, 1.9, 1.68, 3.0, 0.62],
    [1.84, 1.74, 1.54, 2.8, 0.72],
    [1.42, 1.43, 1.46, 4.6, 0.84],
    [0.52, 0.55, 0.6, 7.5, 0.85],
    [0.7, 0.75, 0.75, 3.2, 0.8],
    [2.6, 2.3, 2.6, 3.6, 0.16],
];

#[allow(clippy::too_many_arguments)]
fn pipelines(
    d: &wgpu::Device,
    out: wgpu::TextureFormat,
    l0: &wgpu::BindGroupLayout,
    ls: &wgpu::BindGroupLayout,
    lay: &Layouts,
    [lg, lr]: [&wgpu::BindGroupLayout; 2],
    lp: [&wgpu::BindGroupLayout; 3],
    lf: [&wgpu::BindGroupLayout; 2],
    samples: u32,
    plain: bool,
    mixed: bool,
    dry: bool,
) -> Pipes {
    // Stages without mixed ground do not pay for it.
    let own = include_str!("scene.wgsl").replace("const MIXED = false;", if mixed { "const MIXED = true;" } else { "const MIXED = false;" });
    let own = if dry { own.replace("const DRY = false;", "const DRY = true;") } else { own };
    let scene = shader(d, wgpu::ShaderModuleDescriptor { label: Some("scene.wgsl"), source: wgpu::ShaderSource::Wgsl(own.into()) }, plain);
    let post = shader(d, wgpu::include_wgsl!("post.wgsl"), plain);
    let shared = include_str!("scene.wgsl").split("// ==== end").next().unwrap();
    let fx = shader(d, wgpu::ShaderModuleDescriptor {
        label: Some("fx.wgsl"),
        source: wgpu::ShaderSource::Wgsl(format!("{shared}{}", include_str!("fx.wgsl")).into()),
    }, plain);
    let dof = shader(d, wgpu::include_wgsl!("dof.wgsl"), plain);
    let haze = shader(d, wgpu::ShaderModuleDescriptor {
        label: Some("air.wgsl"),
        source: wgpu::ShaderSource::Wgsl(format!("{shared}{}", include_str!("air.wgsl")).into()),
    }, plain);
    let car = shader(d, wgpu::ShaderModuleDescriptor {
        label: Some("car.wgsl"),
        source: wgpu::ShaderSource::Wgsl(format!("{shared}{}", include_str!("car.wgsl")).into()),
    }, plain);
    let four = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
    let bit_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    let bit_i = wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
    let chip_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2];
    let spot_i = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
    let mark_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x3];
    let mesh_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4];
    let mesh_i = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
    let imp_i = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
    let land_v = wgpu::vertex_attr_array![0 => Float32x3];
    let land_i = wgpu::vertex_attr_array![1 => Float32x2];
    let road_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Unorm8x4, 4 => Unorm8x4];
    let cliff_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Snorm8x4];
    let hill_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    let range_v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4, 3 => Unorm8x4];
    let water_v = wgpu::vertex_attr_array![0 => Float32x4];
    fn vb(stride: usize, a: &[wgpu::VertexAttribute], inst: bool) -> Option<wgpu::VertexBufferLayout<'_>> {
        Some(wgpu::VertexBufferLayout {
            array_stride: stride as u64,
            step_mode: if inst { wgpu::VertexStepMode::Instance } else { wgpu::VertexStepMode::Vertex },
            attributes: a,
        })
    }
    let mesh = [vb(36, &mesh_v, false), vb(std::mem::size_of::<Inst>(), &mesh_i, true)];
    let body = [vb(std::mem::size_of::<body::Vertex>(), &body::ATTRS, false), vb(std::mem::size_of::<body::Placed>(), &body::PLACE, true)];
    let imp = [vb(32, &imp_i, true)];
    let land = [vb(12, &land_v, false), vb(8, &land_i, true)];
    let road = [vb(std::mem::size_of::<land::RoadVertex>(), &road_v, false)];
    let cliff = [vb(std::mem::size_of::<cliffs::Vertex>(), &cliff_v, false)];
    let hill = [vb(24, &hill_v, false)];
    let range = [vb(std::mem::size_of::<hills::Vertex>(), &range_v, false)];
    let water = [vb(16, &water_v, false)];

    struct P<'a> {
        module: &'a wgpu::ShaderModule,
        groups: &'a [Option<&'a wgpu::BindGroupLayout>],
        vs: &'a str,
        fs: Option<&'a str>,
        buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
        target: Option<(wgpu::TextureFormat, Option<wgpu::BlendState>)>,
        /// Format-independent depth setup: compare, write, bias.
        depth: Option<(wgpu::CompareFunction, bool)>,
        cull: bool,
        samples: u32,
        coverage: bool,
    }
    // Writes depth only.
    const DARK: wgpu::BlendState = wgpu::BlendState { color: NONE, alpha: NONE };
    let make = |p: P| {
        if plain {
            // An old driver may crash here and take the game with it. Then the last line tells where.
            crate::journal::note(&format!("  makes {} {}", p.vs, p.fs.unwrap_or("")));
        }
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: p.groups,
            immediate_size: 0,
        });
        let targets = [p.target.map(|(format, blend)| wgpu::ColorTargetState {
            format,
            blend,
            write_mask: if blend == Some(DARK) { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
        })];
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(p.fs.unwrap_or(p.vs)),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: p.module,
                entry_point: Some(p.vs),
                compilation_options: Default::default(),
                buffers: p.buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: p.cull.then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: p.depth.map(|(c, w)| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(w),
                depth_compare: Some(c),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: p.samples,
                mask: !0,
                alpha_to_coverage_enabled: p.coverage && p.samples > 1,
            },
            fragment: p.fs.map(|f| wgpu::FragmentState {
                module: p.module,
                entry_point: Some(f),
                compilation_options: Default::default(),
                targets: if p.target.is_some() { &targets } else { &[] },
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
    // The last channel tells what is a leaf (see `Cut` in scene.wgsl): glass and the like leave it alone.
    let solid = |b: wgpu::BlendState| wgpu::BlendState { alpha: NONE, ..b };
    let gm = [Some(l0), Some(&lay.mesh)];
    let gi = [Some(l0), Some(&lay.imp)];
    let gg = [Some(l0), Some(lg)];
    let gr = [Some(l0), Some(lr)];
    let g0 = [Some(l0)];
    let gc = [Some(l0), Some(&lay.mesh), Some(&lay.car)];
    let main = |groups, vs, fs, buffers, cull, coverage, blend: Option<wgpu::BlendState>| {
        make(P {
            module: if vs == "vs_car" { &car } else { &scene },
            groups,
            vs,
            fs: Some(fs),
            buffers,
            target: Some((HDR, blend.map(solid))),
            depth: Some((wgpu::CompareFunction::GreaterEqual, blend.is_none() && vs != "vs_sky")),
            cull,
            samples,
            coverage,
        })
    };
    let sm = [Some(ls), Some(&lay.mesh)];
    let si = [Some(ls), Some(&lay.imp)];
    let sc = [Some(ls), Some(&lay.mesh), Some(&lay.car)];
    let shadow = |groups, vs, fs, buffers| {
        make(P {
            module: if vs == "vs_sh_car" { &car } else { &scene },
            groups,
            vs,
            fs,
            buffers,
            target: None,
            depth: Some((wgpu::CompareFunction::Less, true)),
            cull: false,
            samples: 1,
            coverage: false,
        })
    };
    let gx = [Some(l0), Some(lf[0])];
    let gy = [Some(l0), Some(lf[1])];
    let air = |vs, fs, buffers| {
        make(P {
            module: &fx,
            groups: &gx,
            vs,
            fs: Some(fs),
            buffers,
            target: Some((HDR, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))),
            depth: None,
            cull: false,
            samples: 1,
            coverage: false,
        })
    };
    let onto = |vs, fs, buffers, blend: Option<wgpu::BlendState>| {
        make(P {
            module: &fx,
            groups: &gy,
            vs,
            fs: Some(fs),
            buffers,
            target: Some((HDR, blend.map(solid))),
            depth: Some((wgpu::CompareFunction::GreaterEqual, blend.is_none())),
            cull: false,
            samples,
            coverage: false,
        })
    };
    // The picture times twice the source.
    let times = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Dst,
        dst_factor: wgpu::BlendFactor::Src,
        operation: wgpu::BlendOperation::Add,
    };
    let keep = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    let gp = [Some(lp[0])];
    let gl = [Some(lp[1])];
    let gh = [Some(l0), Some(lp[2])];
    let haze = |fs, format| {
        make(P {
            module: &haze,
            groups: &gh,
            vs: "vs",
            fs: Some(fs),
            buffers: &[],
            target: Some((format, None)),
            depth: None,
            cull: false,
            samples: 1,
            coverage: false,
        })
    };
    let screen = |fs, format, blend| {
        let lens = ["half", "tile", "gather", "over"].contains(&fs);
        make(P {
            module: if lens { &dof } else { &post },
            groups: if lens { &gl } else { &gp },
            vs: "vs",
            fs: Some(fs),
            buffers: &[],
            target: Some((format, blend)),
            depth: None,
            cull: false,
            samples: 1,
            coverage: false,
        })
    };
    let haunt = |fs, blend: Option<wgpu::BlendState>, compare, write| {
        make(P {
            module: &car,
            groups: &gc,
            vs: "vs_car",
            fs: Some(fs),
            buffers: &body,
            target: Some((HDR, blend.map(solid))),
            depth: Some((compare, write)),
            cull: false,
            samples,
            coverage: false,
        })
    };
    Pipes {
        ghost: [
            haunt("fs_ghost_depth", Some(DARK), wgpu::CompareFunction::GreaterEqual, true),
            haunt("fs_ghost", Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), wgpu::CompareFunction::GreaterEqual, false),
        ],
        glow: air("vs_glow", "fs_glow", &[vb(48, &four[..3], true)]),
        lens: ["half", "tile", "gather", "over"].map(|n| screen(n, HDR, None)),
        car: main(&gc, "vs_car", "fs_car", &body, false, false, None),
        car_torn: [
            haunt("fs_car_depth", Some(DARK), wgpu::CompareFunction::GreaterEqual, true),
            haunt("fs_car", None, wgpu::CompareFunction::Equal, false),
        ],
        car_glass: main(&gc, "vs_car", "fs_car_glass", &body, false, false, blend),
        sh_car: shadow(&sc, "vs_sh_car", Some("fs_sh_car"), &body),
        solid: main(&gm, "vs_mesh", "fs_mesh", &mesh, false, false, None),
        solid_whole: main(&gm, "vs_mesh", "fs_mesh_whole", &mesh, false, false, None),
        leaf: main(&gm, "vs_mesh", "fs_leaf", &mesh, false, true, None),
        glass: main(&gm, "vs_mesh", "fs_glass", &mesh, false, false, blend),
        imp: main(&gi, "vs_imp", "fs_imp", &imp, false, false, None),
        flat: main(&gi, "vs_imp", "fs_flat", &imp, false, true, None),
        land: main(&gg, "vs_land", "fs_land", &land, false, false, None),
        road: main(&gg, "vs_road", "fs_road", &road, false, false, None),
        cliff: main(&gg, "vs_cliff", "fs_cliff", &cliff, false, false, None),
        sh_cliff: shadow(&[Some(ls)], "vs_sh_cliff", None, &cliff),
        hills: main(&g0, "vs_far", "fs_far", &hill, false, false, None),
        range: main(&gr, "vs_range", "fs_range", &range, false, false, None),
        water: main(&g0, "vs_water", "fs_water", &water, false, false, blend),
        sky: main(&g0, "vs_sky", "fs_sky", &[], false, false, None),
        sh_solid: shadow(&sm, "vs_sh_mesh", None, &mesh),
        sh_leaf: shadow(&sm, "vs_sh_mesh", Some("fs_sh_leaf"), &mesh),
        sh_imp: shadow(&si, "vs_sh_imp", Some("fs_sh_imp"), &imp),
        first: screen("first", HDR, None),
        down: screen("down", HDR, None),
        upward: screen("upward", HDR, blend),
        last: screen("last", out, None),
        expose: screen("expose", HDR, None),
        haze: std::array::from_fn(|i| haze(HAZE[i].0, HAZE[i].1)),
        puff: air("vs_puff", "fs_puff", &[vb(64, &four, true)]),
        streak: air("vs_streak", "fs_streak", &[vb(48, &four[..3], true)]),
        flame: air("vs_flame", "fs_flame", &[vb(32, &four[..2], true)]),
        air: air("vs_air", "fs_air", &[]),
        beam: air("vs_beam", "fs_beam", &[]),
        bit: onto("vs_bit", "fs_bit", &[vb(24, &bit_v, false), vb(80, &bit_i, true)], None),
        chip: onto("vs_chip", "fs_chip", &[vb(20, &chip_v, false), vb(80, &bit_i, true)], None),
        spot: onto("vs_spot", "fs_spot", &[vb(80, &spot_i, true)], blend),
        mark: onto("vs_mark", "fs_mark", &[vb(40, &mark_v, false)], Some(wgpu::BlendState { color: times, alpha: keep })),
    }
}

#[cfg(test)]
mod tests {
    /// Shadows are drawn from nine tenths of the wide map, wherever the view has gone since.
    #[test]
    fn wide_map_lasts() {
        let farthest = (0..200).map(|d| d as f32 * 0.1).filter(|d| super::lasts(*d, 0)).fold(0.0, f32::max);
        assert!(farthest > 5.0 && farthest / super::REACH[1] + 0.9 < 0.995, "{farthest}");
        assert!(!super::lasts(0.0, 120));
    }
}
