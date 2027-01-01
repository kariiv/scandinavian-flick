//! Shadows of trees and houses far away. The sun stands still during a drive, so what they shade is
//! drawn once while a stage loads: how much of the sun reaches each small square of the ground.
//! Close to the car there are shadow maps that are made anew all the time.
use super::{bind, layout, sampler, Frame, Rs, Rt, D2, DEPTH, SMP, UNI};
use super::world::World;
use crate::stage::Stage;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

/// Metres of ground in one square, and in one piece that is drawn at a time.
const CELL: f32 = 1.25;
const PIECE: u32 = 800;
/// Points of the depth map of a piece.
const FINE: u32 = 4096;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// How far a shadow may fall.
const FALLS: f32 = 260.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Tile {
    light: [[f32; 4]; 4],
    /// Corner of the map, metres of a square; one over the size of the map of the ground's height.
    at: [f32; 4],
    map: [f32; 4],
}

pub struct Shades {
    tex: wgpu::Texture,
    size: [u32; 2],
    mips: u32,
    cell: [f32; 2],
    done: bool,
}

/// What throws them, how they are drawn, and where the ground is.
pub struct Scene<'a> {
    pub world: &'a World,
    pub cover: &'a wgpu::TextureView,
    pub cover_size: [f32; 2],
    pub lay: &'a wgpu::BindGroupLayout,
    pub solid: &'a wgpu::RenderPipeline,
    pub leaf: &'a wgpu::RenderPipeline,
    pub flat: &'a wgpu::RenderPipeline,
}

impl Shades {
    pub fn new(d: &wgpu::Device, s: &Stage) -> Shades {
        let size = s.size.map(|v| v as f32);
        // Weak computers get larger squares.
        let cell = if d.adapter_info().backend == wgpu::Backend::Gl { 2.0 * CELL } else { CELL };
        let most = d.limits().max_texture_dimension_2d.min(8192) as f32;
        let n = size.map(|v| (v / cell).min(most).ceil() as u32);
        let mips = 6;
        let tex = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("shades"),
            size: wgpu::Extent3d { width: n[0], height: n[1], depth_or_array_layers: 1 },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Shades { tex, size: n, mips, cell: [size[0] / n[0] as f32, size[1] / n[1] as f32], done: false }
    }
    pub fn view(&self) -> wgpu::TextureView {
        self.tex.create_view(&Default::default())
    }

    /// Draws them, the first time only.
    pub fn fill(&mut self, d: &wgpu::Device, q: &wgpu::Queue, s: &Stage, sun: Vec3, on: &Scene) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let module = d.create_shader_module(wgpu::include_wgsl!("shade.wgsl"));
        let depth_kind = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let look = layout(d, &[(0, UNI), (1, D2), (2, depth_kind), (3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)), (4, SMP)]);
        let less = layout(d, &[(1, D2)]);
        let make = |l: &wgpu::BindGroupLayout, fs| {
            let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(l)], immediate_size: 0 });
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_all"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (gather, shrink) = (make(&look, "fs_shade"), make(&less, "fs_less"));
        let depth = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("shades"),
                size: wgpu::Extent3d { width: FINE, height: FINE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let cmp = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let (repeat, linear) = (sampler(d, true, 1), sampler(d, false, 1));
        let level = |l| self.tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: l, mip_level_count: Some(1), ..Default::default() });
        let top = level(0);

        // Across the light, up along it, and away from it.
        let l = Vec3::Y.cross(sun).normalize();
        let u = sun.cross(l).normalize();
        let flat_sun = Vec3::new(sun.x, 0.0, sun.z).normalize();
        let falls = (36.0 * sun.x.hypot(sun.z) / sun.y.max(0.02)).min(FALLS);
        let corner = s.size.map(|v| -v as f32 / 2.0);
        let casts = on.world.casts(s);
        let buffer = |label, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        for y in (0..self.size[1]).step_by(PIECE as usize) {
            for x in (0..self.size[0]).step_by(PIECE as usize) {
                let n = [PIECE.min(self.size[0] - x), PIECE.min(self.size[1] - y)];
                let lo = [corner[0] + x as f32 * self.cell[0], corner[1] + y as f32 * self.cell[1]];
                let hi = [lo[0] + n[0] as f32 * self.cell[0], lo[1] + n[1] as f32 * self.cell[1]];
                // The ground here, a little higher and lower than at some of its points.
                let (mut low, mut high) = (f32::MAX, f32::MIN);
                for j in 0..=12 {
                    for i in 0..=12 {
                        let h = s.terr((lo[0] + (hi[0] - lo[0]) * i as f32 / 12.0) as f64, (lo[1] + (hi[1] - lo[1]) * j as f32 / 12.0) as f64) as f32;
                        (low, high) = (low.min(h), high.max(h));
                    }
                }
                let (low, high) = (low - 8.0, high + 8.0);
                let mid = Vec3::new((lo[0] + hi[0]) / 2.0, (low + high) / 2.0, (lo[1] + hi[1]) / 2.0);
                let half = (Vec3::new(hi[0], high, hi[1]) - Vec3::new(lo[0], low, lo[1])) / 2.0;
                let reach = [l, u, sun].map(|a| a.abs().dot(half) + 1.0);
                // Everything that could throw a shadow on it.
                let near = |p: Vec3, r: f32| {
                    let v = p - mid;
                    let (across, along) = (v.dot(l).abs(), v.dot(flat_sun));
                    let wide = half.x.hypot(half.z);
                    across < reach[0] + r && along > -wide - r && along < wide + falls + r
                };
                let (flat, solid) = casts.near(near);
                let (flat_buf, solid_buf) = (buffer("shades", or(&flat.0), wgpu::BufferUsages::VERTEX), buffer("shades", or(&solid.0), wgpu::BufferUsages::VERTEX));
                let deep = reach[2] + falls + 60.0;
                let row = |a: Vec3, k: f32, o: f32| Vec4::new(a.x, a.y, a.z, -a.dot(mid)) * k + Vec4::W * o;
                let light = Mat4::from_cols(row(l, 1.0 / reach[0], 0.0), row(u, 1.0 / reach[1], 0.0), row(-sun, 0.5 / deep, 0.5), Vec4::W).transpose();
                let frame = Frame { light: [light.to_cols_array_2d(); 2], sun: sun.extend(0.0).into(), ..Zeroable::zeroed() };
                let tile = Tile {
                    light: light.to_cols_array_2d(),
                    at: [corner[0], corner[1], self.cell[0], self.cell[1]],
                    map: [1.0 / on.cover_size[0], 1.0 / on.cover_size[1], 0.0, 0.0],
                };
                let uni = |c| buffer("shades", c, wgpu::BufferUsages::UNIFORM);
                let (frame, zero, tile) = (uni(bytemuck::bytes_of(&frame)), uni(&[0; 16]), uni(bytemuck::bytes_of(&tile)));
                let cast = bind(d, on.lay, vec![(0, frame.as_entire_binding()), (8, zero.as_entire_binding()), (9, Rs(&repeat))]);
                let see = bind(d, &look, vec![(0, tile.as_entire_binding()), (1, Rt(on.cover)), (2, Rt(&depth)), (3, Rs(&cmp)), (4, Rs(&linear))]);
                let mut e = d.create_command_encoder(&Default::default());
                {
                    let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("shades"),
                        color_attachments: &[],
                        depth_stencil_attachment: Some(super::depth(&depth, 1.0, true)),
                        ..Default::default()
                    });
                    rp.set_bind_group(0, &cast, &[]);
                    rp.set_pipeline(on.flat);
                    rp.set_vertex_buffer(0, flat_buf.slice(..));
                    for (sp, r) in &flat.1 {
                        rp.set_bind_group(1, &on.world.species[*sp].bind, &[]);
                        rp.draw(0..6, r.clone());
                    }
                    rp.set_vertex_buffer(0, on.world.vb.slice(..));
                    rp.set_vertex_buffer(1, solid_buf.slice(..));
                    rp.set_index_buffer(on.world.ib.slice(..), wgpu::IndexFormat::Uint32);
                    for (g, r) in &solid.1 {
                        let m = &on.world.mats[g.mat];
                        rp.set_pipeline(match m.pass {
                            super::world::Pass::Solid => on.solid,
                            super::world::Pass::Leaf => on.leaf,
                            _ => continue,
                        });
                        rp.set_bind_group(1, &m.bind, &[]);
                        rp.draw_indexed(g.first..g.first + g.count, g.base, r.clone());
                    }
                }
                {
                    let mut rp = onto(&mut e, &top, x == 0 && y == 0);
                    rp.set_viewport(x as f32, y as f32, n[0] as f32, n[1] as f32, 0.0, 1.0);
                    rp.set_scissor_rect(x, y, n[0], n[1]);
                    rp.set_pipeline(&gather);
                    rp.set_bind_group(0, &see, &[]);
                    rp.draw(0..3, 0..1);
                }
                q.submit([e.finish()]);
            }
        }
        let mut e = d.create_command_encoder(&Default::default());
        for i in 1..self.mips {
            let b = bind(d, &less, vec![(1, Rt(&level(i - 1)))]);
            let to = level(i);
            let mut rp = onto(&mut e, &to, true);
            rp.set_pipeline(&shrink);
            rp.set_bind_group(0, &b, &[]);
            rp.draw(0..3, 0..1);
        }
        q.submit([e.finish()]);
    }
}

/// A buffer may not be empty.
fn or<T: Pod>(l: &[T]) -> &[u8] {
    if l.is_empty() { &[0; 64] } else { bytemuck::cast_slice(l) }
}
fn onto<'e>(e: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'e> {
    let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::WHITE) } else { wgpu::LoadOp::Load };
    e.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("shades"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    })
}
