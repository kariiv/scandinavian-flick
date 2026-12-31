//! Pictures of a model from all around, taken on the graphics card while a stage loads. They stand in
//! for the model far away, so they are of the very model they take turns with.
use super::world::{Geo, Inst, Material, Pass};
use glam::Vec3;
use wgpu::util::DeviceExt;

/// From how many sides.
pub const SIDES: u32 = 16;
/// Each picture is taken this much larger and then made smaller.
const FINE: u32 = 4;
const FORMATS: [wgpu::TextureFormat; 3] =
    [wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rg8Unorm];
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Sheets of pictures: a column for each side, a row for each model.
pub struct Album {
    film: [wgpu::Texture; 3],
    cell: [u32; 2],
    mips: u32,
}
/// A model and what of it fits on the picture: width, height, lowest point.
pub struct Sitter<'a> {
    pub mesh: &'a [Geo],
    pub size: [f32; 3],
}

fn sheet(d: &wgpu::Device, format: wgpu::TextureFormat, w: u32, h: u32, mips: u32) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: Some("snap"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
fn level(t: &wgpu::Texture, l: u32) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { base_mip_level: l, mip_level_count: Some(1), ..Default::default() })
}

impl Album {
    pub fn new(d: &wgpu::Device, cell: [u32; 2], rows: u32) -> Album {
        // As many pixels as a tree has on a usual screen where it becomes flat. Weak computers draw small,
        // and may not take a sheet this wide.
        let mut cell = [(cell[0] * 3 / 4).next_multiple_of(16), cell[1] * 3 / 4];
        while cell[0] * SIDES > d.limits().max_texture_dimension_2d || d.adapter_info().backend == wgpu::Backend::Gl && cell[1] > 256 {
            cell = cell.map(|v| v / 2);
        }
        // The smallest still keep the sides apart.
        let mips = cell[0].trailing_zeros().min(5) + 1;
        Album { film: FORMATS.map(|f| sheet(d, f, cell[0] * SIDES, cell[1] * rows, mips)), cell, mips }
    }
    pub fn views(&self) -> [wgpu::TextureView; 3] {
        [0, 1, 2].map(|i| self.film[i].create_view(&Default::default()))
    }
}

pub struct Camera<'a> {
    d: &'a wgpu::Device,
    q: &'a wgpu::Queue,
    leaf: wgpu::RenderPipeline,
    bark: wgpu::RenderPipeline,
    less: wgpu::RenderPipeline,
    tile: wgpu::BindGroup,
    lay: wgpu::BindGroupLayout,
}
impl<'a> Camera<'a> {
    pub fn new(d: &'a wgpu::Device, q: &'a wgpu::Queue, mesh: &wgpu::BindGroupLayout) -> Camera<'a> {
        let module = d.create_shader_module(wgpu::include_wgsl!("snap.wgsl"));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = |e: &[_]| d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("snap"), entries: e });
        let l0 = layout(&[entry(0, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))]);
        let tex = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uni = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let lay = layout(&[entry(1, uni), entry(2, tex), entry(3, tex), entry(4, tex)]);
        let v = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4];
        let i = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
        let buf = |array_stride, step_mode, attributes| Some(wgpu::VertexBufferLayout { array_stride, step_mode, attributes });
        let buffers = [
            buf(36, wgpu::VertexStepMode::Vertex, &v[..]),
            buf(std::mem::size_of::<Inst>() as u64, wgpu::VertexStepMode::Instance, &i[..]),
        ];
        let make = |groups: &[Option<&wgpu::BindGroupLayout>], vs, fs, model: bool| {
            let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, immediate_size: 0 });
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: if model { &buffers } else { &[] },
                },
                primitive: Default::default(),
                depth_stencil: model.then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &FORMATS.map(|f| Some(f.into())),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let s = d.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let tile = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &l0,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&s) }],
        });
        Camera {
            leaf: make(&[Some(&l0), Some(mesh)], "vs_snap", "fs_leaf", true),
            bark: make(&[Some(&l0), Some(mesh)], "vs_snap", "fs_bark", true),
            less: make(&[Some(&lay)], "vs_less", "fs_less", false),
            d,
            q,
            tile,
            lay,
        }
    }

    /// Fills an album. `vb`, `ib`: where the models are.
    pub fn take(&self, album: &Album, mats: &[Material], vb: &wgpu::Buffer, ib: &wgpu::Buffer, who: &[Sitter]) {
        let [w, h] = album.cell;
        // What the last one needed is given back first.
        super::settle(self.d);
        let big = FORMATS.map(|f| sheet(self.d, f, w * FINE, h * FINE, 1));
        let depth = sheet(self.d, DEPTH, w * FINE, h * FINE, 1).create_view(&Default::default());
        let big = [0, 1, 2].map(|i| level(&big[i], 0));
        let mut views = vec![];
        for s in who {
            let [wide, high, low] = s.size;
            for k in 0..SIDES {
                let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
                let to = Vec3::new(a.sin(), 0.0, a.cos());
                let right = Vec3::new(to.z, 0.0, -to.x) * 2.0 / wide;
                let near = to / (wide * 1.2);
                views.push(Inst {
                    m: [right.extend(0.0), Vec3::Y.extend(-low) * (2.0 / high) - glam::Vec4::W, near.extend(0.5)].map(|v| v.to_array()),
                    ex: to.extend(0.0).to_array(),
                });
            }
        }
        let inst = self.d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&views),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let sheets: Vec<[wgpu::TextureView; 3]> = (0..album.mips).map(|l| [0, 1, 2].map(|i| level(&album.film[i], l))).collect();
        for (row, s) in who.iter().enumerate() {
            let mut e = self.d.create_command_encoder(&Default::default());
            for k in 0..SIDES {
                {
                    let mut rp = pass(&mut e, &big, Some(&depth), true);
                    rp.set_bind_group(0, &self.tile, &[]);
                    rp.set_vertex_buffer(0, vb.slice(..));
                    rp.set_vertex_buffer(1, inst.slice(..));
                    rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    for g in s.mesh {
                        rp.set_pipeline(if mats[g.mat].pass == Pass::Leaf { &self.leaf } else { &self.bark });
                        rp.set_bind_group(1, &mats[g.mat].bind, &[]);
                        let i = row as u32 * SIDES + k;
                        rp.draw_indexed(g.first..g.first + g.count, g.base, i..i + 1);
                    }
                }
                self.shrink(&mut e, &big, &sheets[0], [k * w, row as u32 * h], [w, h], FINE, row == 0 && k == 0);
            }
            self.q.submit([e.finish()]);
        }
        let mut e = self.d.create_command_encoder(&Default::default());
        for l in 1..album.mips {
            let size = [(w * SIDES) >> l, (h * who.len() as u32) >> l];
            self.shrink(&mut e, &sheets[l as usize - 1], &sheets[l as usize], [0, 0], size, 2, true);
        }
        self.q.submit([e.finish()]);
    }

    fn shrink(&self, e: &mut wgpu::CommandEncoder, from: &[wgpu::TextureView; 3], to: &[wgpu::TextureView; 3], at: [u32; 2], size: [u32; 2], by: u32, clear: bool) {
        let u = self.d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[0, 0, at[0], at[1], by, 0, 0, 0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let tv = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
        let bind = self.d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.lay,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: u.as_entire_binding() },
                tv(2, &from[0]),
                tv(3, &from[1]),
                tv(4, &from[2]),
            ],
        });
        let mut rp = pass(e, to, None, clear);
        rp.set_viewport(at[0] as f32, at[1] as f32, size[0] as f32, size[1] as f32, 0.0, 1.0);
        rp.set_scissor_rect(at[0], at[1], size[0], size[1]);
        rp.set_pipeline(&self.less);
        rp.set_bind_group(0, &bind, &[]);
        rp.draw(0..3, 0..1);
    }
}

fn pass<'e>(e: &'e mut wgpu::CommandEncoder, to: &[wgpu::TextureView; 3], depth: Option<&wgpu::TextureView>, clear: bool) -> wgpu::RenderPass<'e> {
    let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
    let color = [0, 1, 2].map(|i| {
        Some(wgpu::RenderPassColorAttachment {
            view: &to[i],
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })
    });
    e.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("snap"),
        color_attachments: &color,
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}
