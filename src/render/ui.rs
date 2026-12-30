//! Draws boxes, letters and symbols over the picture.
use super::Gpu;
use ab_glyph::{Font, FontRef, ScaleFont, VariableFont};
use std::collections::HashMap;

const ATLAS: u32 = 4096;
static FONT: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| crate::built_in!("archivo.ttf"));

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Quad {
    rect: [f32; 4],
    uv: [f32; 4],
    fill: [f32; 4],
    edge: [f32; 4],
    shape: [f32; 4],
}

/// Red, green, blue as in `0xc81e27`, and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u32, pub f32);
impl Color {
    fn rgba(self) -> [f32; 4] {
        let c = |s: u32| (self.0 >> s & 255) as f32 / 255.0;
        [c(16), c(8), c(0), self.1]
    }
    pub fn fade(self, a: f32) -> Color {
        Color(self.0, self.1 * a)
    }
}
pub const INK: Color = Color(0x12181b, 1.0);
pub const PAPER: Color = Color(0xf2f4f1, 1.0);
pub const WHITE: Color = Color(0xffffff, 1.0);
pub const YELLOW: Color = Color(0xffc800, 1.0);
pub const RED: Color = Color(0xc81e27, 1.0);
pub const GREEN: Color = Color(0x0a7d42, 1.0);

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}
/// Lettering. Sizes are in units of the layout, 1080 to the height of the window.
#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub weight: f32,
    /// Percent.
    pub width: f32,
    /// Extra space after each letter, in parts of the size.
    pub space: f32,
    /// Digits all as wide as a zero, so numbers do not jump about.
    pub even: bool,
}
pub const fn style(size: f32, weight: f32) -> Style {
    Style { size, weight, width: 100.0, space: 0.0, even: true }
}
impl Style {
    pub const fn wide(self, width: f32) -> Style {
        Style { width, ..self }
    }
    pub const fn space(self, space: f32) -> Style {
        Style { space, ..self }
    }
}

#[derive(Clone, Copy)]
struct Spot {
    uv: [f32; 4],
    /// Offset of the picture from the pen and its size, pixels.
    at: [f32; 2],
    size: [f32; 2],
}

type Face = (u32, u32);
pub struct Ui {
    dev: wgpu::Device,
    q: wgpu::Queue,
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    view: wgpu::Buffer,
    tex: wgpu::Texture,
    buf: wgpu::Buffer,
    quads: Vec<Quad>,
    faces: HashMap<Face, FontRef<'static>>,
    glyphs: HashMap<(char, u32, Face), Option<Spot>>,
    icons: HashMap<(String, u32, u32), Spot>,
    smp: wgpu::Sampler,
    /// Which picture is in the graphics card.
    shown: u64,
    pen: [u32; 3],
    /// There was no room for something.
    full: bool,
    size: [f32; 2],
    /// The left upper corner on the page, if the layout does not fill the page.
    pub part: Option<[u32; 2]>,
    /// Pixels to a unit of the layout.
    pub u: f32,
    /// Everything drawn is moved, shrunk and faded by this: x, y, scale, opacity.
    pub shift: [f32; 4],
}

fn bind(
    dev: &wgpu::Device,
    pipe: &wgpu::RenderPipeline,
    view: &wgpu::Buffer,
    letters: &wgpu::Texture,
    smp: &wgpu::Sampler,
    photo: &wgpu::TextureView,
) -> wgpu::BindGroup {
    use wgpu::{BindGroupEntry as E, BindingResource as R};
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ui"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            E { binding: 0, resource: view.as_entire_binding() },
            E { binding: 1, resource: R::TextureView(&letters.create_view(&Default::default())) },
            E { binding: 2, resource: R::Sampler(smp) },
            E { binding: 3, resource: R::TextureView(photo) },
        ],
    })
}

fn font(weight: f64, width: f64) -> FontRef<'static> {
    let mut f = FontRef::try_from_slice(&FONT).expect("font");
    f.set_variation(b"wght", weight as f32);
    f.set_variation(b"wdth", width as f32);
    f
}
/// How wide `letters` are.
pub fn width_of(t: &str, size: f64, weight: f64, width: f64) -> f64 {
    let f = font(weight, width);
    let k = size as f32 / f.units_per_em().unwrap_or(1000.0);
    t.chars().map(|c| f.h_advance_unscaled(f.glyph_id(c)) * k).sum::<f32>() as f64
}
/// A line of text as a path for drawings, standing on y = 0. `side`: 0 begins at x = 0, 0.5 has its middle there, 1 ends there.
pub fn letters(t: &str, size: f64, weight: f64, width: f64, side: f64) -> String {
    use std::fmt::Write;
    let f = font(weight, width);
    let k = size as f32 / f.units_per_em().unwrap_or(1000.0);
    let mut pen = (-width_of(t, size, weight, width) * side) as f32;
    let mut out = String::new();
    for c in t.chars() {
        let id = f.glyph_id(c);
        let mut last = None;
        for c in f.outline(id).into_iter().flat_map(|o| o.curves) {
            let at = |p: ab_glyph::Point| (pen + p.x * k, -p.y * k);
            use ab_glyph::OutlineCurve::*;
            let (from, to) = match c {
                Line(a, b) | Quad(a, _, b) | Cubic(a, _, _, b) => (a, b),
            };
            if last != Some(from) {
                let _ = write!(out, "M{:.2} {:.2}", at(from).0, at(from).1);
            }
            let (x, y) = at(to);
            let _ = match c {
                Line(..) => write!(out, "L{x:.2} {y:.2}"),
                Quad(_, p, _) => write!(out, "Q{:.2} {:.2} {x:.2} {y:.2}", at(p).0, at(p).1),
                Cubic(_, p, q, _) => {
                    write!(out, "C{:.2} {:.2} {:.2} {:.2} {x:.2} {y:.2}", at(p).0, at(p).1, at(q).0, at(q).1)
                }
            };
            last = Some(to);
        }
        pen += f.h_advance_unscaled(id) * k;
    }
    out
}

impl Ui {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Ui {
        use wgpu::*;
        let dev = gpu.dev.clone();
        let sm = super::shader(&dev, ShaderModuleDescriptor {
            label: Some("ui"),
            source: ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
        }, false);
        let pipe = dev.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("ui"),
            layout: None,
            vertex: VertexState {
                module: &sm,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: size_of::<Quad>() as u64,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4],
                })],
            },
            primitive: PrimitiveState { topology: PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &sm,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let tex = dev.create_texture(&TextureDescriptor {
            label: Some("letters"),
            size: Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let buffer = |size, usage| {
            dev.create_buffer(&BufferDescriptor {
                label: Some("ui"),
                size,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let view = buffer(16, BufferUsages::UNIFORM);
        let buf = buffer(1024 * size_of::<Quad>() as u64, BufferUsages::VERTEX);
        let smp = dev.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let photo = super::tex::raw(&dev, &gpu.q, [1, 1, 1], TextureFormat::Rgba8Unorm, &[0; 4]);
        let bind = bind(&dev, &pipe, &view, &tex, &smp, &photo);
        Ui {
            dev,
            q: gpu.q.clone(),
            pipe,
            bind,
            view,
            tex,
            buf,
            quads: vec![],
            faces: HashMap::new(),
            glyphs: HashMap::new(),
            icons: HashMap::new(),
            smp,
            shown: 0,
            pen: [1, 1, 0],
            full: false,
            size: [1.0; 2],
            part: None,
            u: 1.0,
            shift: [0.0, 0.0, 1.0, 1.0],
        }
    }

    /// Starts a picture of this size in pixels, with the layout enlarged by `zoom`. Returns the size of the layout.
    pub fn begin(&mut self, w: u32, h: u32, zoom: f32) -> [f32; 2] {
        self.quads.clear();
        if std::mem::take(&mut self.full) {
            self.glyphs.clear();
            self.icons.clear();
            self.pen = [1, 1, 0];
        }
        self.shift = [0.0, 0.0, 1.0, 1.0];
        self.size = [w as f32, h as f32];
        self.part = None;
        self.u = f32::min(w as f32 / 1920.0, h as f32 / 1080.0) * zoom;
        [w as f32 / self.u, h as f32 / self.u]
    }

    fn put(&mut self, r: [f32; 4], fill: Color, edge: Color, shape: [f32; 4]) {
        let [x, y, s, a] = self.shift;
        let u = self.u * s;
        self.quads.push(Quad {
            rect: [(r[0] * s + x) * self.u, (r[1] * s + y) * self.u, r[2] * u, r[3] * u],
            uv: [0.0; 4],
            fill: fill.fade(a).rgba(),
            edge: edge.fade(a).rgba(),
            shape: [shape[0] * u, shape[1] * u, shape[2], u],
        });
    }
    /// A box: x, y, width, height; corner radius.
    pub fn fill(&mut self, r: [f32; 4], radius: f32, c: Color) {
        self.put(r, c, c, [radius, 0.0, 0.0, 0.0]);
    }
    /// A box with an edge inside its bounds.
    pub fn framed(&mut self, r: [f32; 4], radius: f32, c: Color, width: f32, edge: Color) {
        self.put(r, c, edge, [radius, width, 0.0, 0.0]);
    }
    pub fn stripes(&mut self, r: [f32; 4], a: Color, b: Color) {
        self.put(r, a, b, [2.0, 0.0, 2.0, 0.0]);
    }

    /// Finds room in the texture and copies a picture there.
    fn store(&mut self, w: u32, h: u32, px: &[u8]) -> [f32; 4] {
        if self.pen[0] + w + 1 > ATLAS {
            self.pen = [1, self.pen[1] + self.pen[2] + 1, 0];
        }
        if self.pen[1] + h + 1 > ATLAS || w + 2 > ATLAS {
            // Full, after many window sizes: start over with the next picture. This one goes without.
            self.full = true;
            return [0.0; 4];
        }
        let [x, y, row] = self.pen;
        self.pen = [x + w + 1, y, row.max(h)];
        self.q.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            px,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: None },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        [x, y, x + w, y + h].map(|v| v as f32 / ATLAS as f32)
    }

    fn face(&mut self, s: &Style) -> Face {
        let k = (s.weight as u32, s.width as u32);
        self.faces.entry(k).or_insert_with(|| {
            let mut f = FontRef::try_from_slice(&FONT).expect("font");
            f.set_variation(b"wght", s.weight);
            f.set_variation(b"wdth", s.width);
            f
        });
        k
    }

    fn glyph(&mut self, c: char, px: u32, k: Face) -> Option<Spot> {
        if let Some(g) = self.glyphs.get(&(c, px, k)) {
            return *g;
        }
        let f = &self.faces[&k];
        let scale = f.pt_to_px_scale(0.75 * px as f32 / 4.0).unwrap();
        let spot = f.outline_glyph(f.glyph_id(c).with_scale(scale)).map(|o| {
            let b = o.px_bounds();
            let (w, h) = (b.width() as u32, b.height() as u32);
            let mut a = vec![0u8; (w * h) as usize];
            o.draw(|x, y, v| a[(y * w + x) as usize] = (v * 255.0 + 0.5) as u8);
            (b.min, w, h, a)
        });
        let spot = spot.map(|(m, w, h, a)| Spot {
            uv: self.store(w, h, &a),
            at: [m.x, m.y],
            size: [w as f32, h as f32],
        });
        self.glyphs.insert((c, px, k), spot);
        spot
    }

    /// A picture in colour that fills the window. `id` tells pictures apart; one at a time is kept.
    pub fn backdrop(&mut self, id: u64, w: u32, h: u32, px: &[u8]) {
        if self.shown != id {
            let t = super::tex::raw(&self.dev, &self.q, [w, h, 1], wgpu::TextureFormat::Rgba8Unorm, px);
            self.bind = bind(&self.dev, &self.pipe, &self.view, &self.tex, &self.smp, &t);
            self.shown = id;
        }
        self.quads.push(Quad {
            rect: [0.0, 0.0, self.size[0], self.size[1]],
            uv: [0.0, 0.0, 1.0, 1.0],
            fill: [1.0; 4],
            edge: [0.0; 4],
            shape: [0.0, 0.0, 3.0, 0.0],
        });
    }
    /// Text broken into lines no wider than this.
    pub fn lines(&mut self, t: &str, s: &Style, wide: f32) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for w in t.split_whitespace() {
            let longer = out.last().map(|l| format!("{l} {w}"));
            match longer {
                Some(l) if self.width(&l, s) <= wide => *out.last_mut().unwrap() = l,
                _ => out.push(w.into()),
            }
        }
        out
    }

    /// Width of a line of text.
    pub fn width(&mut self, t: &str, s: &Style) -> f32 {
        let k = self.face(s);
        let f = &self.faces[&k];
        let f = f.as_scaled(f.pt_to_px_scale(0.75 * s.size).unwrap());
        let zero = f.h_advance(f.glyph_id('0'));
        t.chars()
            .map(|c| if s.even && c.is_ascii_digit() { zero } else { f.h_advance(f.glyph_id(c)) } + s.space * s.size)
            .sum()
    }

    /// One line of text in a line box of height `h` whose top is `y`.
    /// `x` is its left end, middle or right end.
    pub fn text(&mut self, t: &str, x: f32, y: f32, h: f32, s: Style, a: Align, c: Color) {
        let w = if a == Align::Left { 0.0 } else { self.width(t, &s) };
        let x = match a {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let k = self.face(&s);
        let [sx, sy, zoom, fade] = self.shift;
        let u = self.u * zoom;
        let px = (s.size * u * 4.0).round().max(4.0) as u32;
        let (up, down, zero) = {
            let f = &self.faces[&k];
            let f = f.as_scaled(f.pt_to_px_scale(0.75 * s.size).unwrap());
            (f.ascent(), f.descent(), f.h_advance(f.glyph_id('0')))
        };
        let base = ((y + (h + up + down) / 2.0) * zoom + sy) * self.u;
        let mut pen = x;
        for ch in t.chars() {
            let own = {
                let f = &self.faces[&k];
                let f = f.as_scaled(f.pt_to_px_scale(0.75 * s.size).unwrap());
                f.h_advance(f.glyph_id(ch))
            };
            let even = s.even && ch.is_ascii_digit();
            let off = if even { (zero - own) / 2.0 } else { 0.0 };
            if let Some(g) = self.glyph(ch, px, k) {
                let gx = (((pen + off) * zoom + sx) * self.u).round() + g.at[0];
                self.quads.push(Quad {
                    rect: [gx, base.round() + g.at[1], g.size[0], g.size[1]],
                    uv: g.uv,
                    fill: c.fade(fade).rgba(),
                    edge: [0.0; 4],
                    shape: [0.0, 0.0, 1.0, 0.0],
                });
            }
            pen += if even { zero } else { own } + s.space * s.size;
        }
    }

    /// A one-colour drawing given as the inside of an SVG and its view box.
    pub fn icon(&mut self, svg: &str, view: [f32; 4], r: [f32; 4], c: Color) {
        let [x, y, zoom, fade] = self.shift;
        let u = self.u * zoom;
        let (w, h) = (((r[2] * u).round() as u32).max(1), ((r[3] * u).round() as u32).max(1));
        let key = (svg.to_string(), w, h);
        let spot = match self.icons.get(&key) {
            Some(s) => *s,
            None => {
                let [a, b, vw, vh] = view;
                let doc = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{a} {b} {vw} {vh}" width="{vw}" height="{vh}">{}</svg>"##,
                    svg.replace("currentColor", "#fff")
                );
                let tree = resvg::usvg::Tree::from_str(&doc, &Default::default(), &Default::default()).expect("drawing");
                let mut map = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
                let k = f32::min(w as f32 / vw, h as f32 / vh);
                let t = resvg::tiny_skia::Transform::from_scale(k, k)
                    .post_translate((w as f32 - vw * k) / 2.0, (h as f32 - vh * k) / 2.0);
                resvg::render(&tree, t, &mut map.as_mut());
                // Only the part with something on it is kept.
                let ink = |x: u32, y: u32| map.data()[((y * w + x) * 4 + 3) as usize];
                let rows: Vec<u32> = (0..h).filter(|y| (0..w).any(|x| ink(x, *y) > 0)).collect();
                let cols: Vec<u32> = (0..w).filter(|x| rows.iter().any(|y| ink(*x, *y) > 0)).collect();
                let ends = |l: &[u32]| l.first().map_or((0, 1), |a| (*a, l[l.len() - 1] + 1));
                let ((y0, y1), (x0, x1)) = (ends(&rows), ends(&cols));
                let a: Vec<u8> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| ink(x, y))).collect();
                let (cw, ch) = (x1 - x0, y1 - y0);
                let s = Spot { uv: self.store(cw, ch, &a), at: [x0 as f32, y0 as f32], size: [cw as f32, ch as f32] };
                self.icons.insert(key, s);
                s
            }
        };
        self.quads.push(Quad {
            rect: [
                ((r[0] * zoom + x) * self.u).round() + spot.at[0],
                ((r[1] * zoom + y) * self.u).round() + spot.at[1],
                spot.size[0],
                spot.size[1],
            ],
            uv: spot.uv,
            fill: c.fade(fade).rgba(),
            edge: [0.0; 4],
            shape: [0.0, 0.0, 1.0, 0.0],
        });
    }

    pub fn draw(&mut self, out: &wgpu::TextureView) {
        if !self.quads.is_empty() {
            self.send(out, wgpu::LoadOp::Load);
        }
    }
    /// The same on a plain ground.
    pub fn draw_on(&mut self, out: &wgpu::TextureView, ground: Color) {
        let [r, g, b, a] = ground.rgba().map(f64::from);
        self.send(out, wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }));
    }
    fn send(&mut self, out: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) {
        let need = std::mem::size_of_val(&self.quads[..]) as u64;
        if need > self.buf.size() {
            self.buf = self.dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui"),
                size: need.next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.q.write_buffer(&self.buf, 0, bytemuck::cast_slice(&self.quads));
        self.q.write_buffer(&self.view, 0, bytemuck::bytes_of(&[self.size[0], self.size[1], 0.0, 0.0]));
        let mut e = self.dev.create_command_encoder(&Default::default());
        {
            let mut rp = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: out,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            if let Some([x, y]) = self.part {
                rp.set_viewport(x as f32, y as f32, self.size[0], self.size[1], 0.0, 1.0);
            }
            rp.set_pipeline(&self.pipe);
            rp.set_bind_group(0, &self.bind, &[]);
            rp.set_vertex_buffer(0, self.buf.slice(..));
            rp.draw(0..4, 0..self.quads.len() as u32);
        }
        self.q.submit([e.finish()]);
    }
}
