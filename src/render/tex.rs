//! Image decoding, mipmaps and texture uploads.
use std::path::Path;

pub struct Img {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

pub fn decode(bytes: &[u8]) -> Img {
    let i = image::load_from_memory(bytes).expect("image").to_rgba8();
    Img { w: i.width(), h: i.height(), data: i.into_raw() }
}
pub fn load(path: impl AsRef<Path>) -> Img {
    let p = path.as_ref();
    decode(&std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

fn to_linear() -> [f32; 256] {
    std::array::from_fn(|i| {
        let c = i as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}
fn to_srgb(c: f32) -> u8 {
    let v = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u8
}

fn half_size(i: &Img, srgb: bool, lin: &[f32; 256]) -> Img {
    let (w, h) = ((i.w / 2).max(1), (i.h / 2).max(1));
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let at = |dx: u32, dy: u32| {
                (((y * 2 + dy).min(i.h - 1) * i.w + (x * 2 + dx).min(i.w - 1)) * 4) as usize
            };
            let q = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            for c in 0..4 {
                data.push(if srgb && c < 3 {
                    to_srgb(q.iter().map(|k| lin[i.data[k + c] as usize]).sum::<f32>() / 4.0)
                } else {
                    ((q.iter().map(|k| i.data[k + c] as u32).sum::<u32>() + 2) / 4) as u8
                });
            }
        }
    }
    Img { w, h, data }
}

/// Image plus its full mip chain.
pub fn mips(i: Img, srgb: bool) -> Vec<Img> {
    let lin = to_linear();
    let mut out = vec![i];
    while out.last().unwrap().w > 1 || out.last().unwrap().h > 1 {
        out.push(half_size(out.last().unwrap(), srgb, &lin));
    }
    out
}

/// Without the largest size of a large picture, on OpenGL: such computers are weak and draw small.
pub fn thrifty(dev: &wgpu::Device, mut chain: Vec<Img>) -> Vec<Img> {
    if chain.len() > 1 && chain[0].w * chain[0].h >= 1 << 20 && dev.adapter_info().backend == wgpu::Backend::Gl {
        chain.remove(0);
    }
    chain
}

/// Uploads one texture; several layers make an array.
pub fn upload(
    dev: &wgpu::Device,
    q: &wgpu::Queue,
    layers: &[Vec<Img>],
    srgb: bool,
    array: bool,
) -> wgpu::TextureView {
    let f = if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
    let base = &layers[0][0];
    let t = dev.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: base.w, height: base.h, depth_or_array_layers: layers.len() as u32 },
        mip_level_count: layers[0].len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: f,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
            texture_binding_view_dimension: None,
    });
    for (l, chain) in layers.iter().enumerate() {
        for (m, i) in chain.iter().enumerate() {
            write(q, &t, m as u32, l as u32, i.w, i.h, 4, &i.data);
        }
        // Hands it over now: otherwise a copy of everything waits in memory for the first picture.
        if chain[0].data.len() >= 1 << 20 {
            q.submit([]);
        }
    }
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(if array { wgpu::TextureViewDimension::D2Array } else { wgpu::TextureViewDimension::D2 }),
        ..Default::default()
    })
}

pub fn write(q: &wgpu::Queue, t: &wgpu::Texture, mip: u32, layer: u32, w: u32, h: u32, px: u32, data: &[u8]) {
    q.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: t,
            mip_level: mip,
            origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * px), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

/// Uploads a single-level texture of raw data.
pub fn raw(
    dev: &wgpu::Device,
    q: &wgpu::Queue,
    size: [u32; 3],
    format: wgpu::TextureFormat,
    data: &[u8],
) -> wgpu::TextureView {
    let px = format.block_copy_size(None).unwrap();
    let t = dev.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
        mip_level_count: 1,
        sample_count: 1,
        dimension: if size[2] > 1 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
            texture_binding_view_dimension: None,
    });
    q.write_texture(
        t.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * px),
            rows_per_image: Some(size[1]),
        },
        wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
    );
    t.create_view(&Default::default())
}

/// Half-precision bits of a non-negative or negative finite float.
pub fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let a = f32::from_bits(b & 0x7fff_ffff).min(65504.0);
    if a < 6.1035156e-5 {
        return sign | (a * 16777216.0 + 0.5) as u16;
    }
    let r = a.to_bits() + 0x1000;
    sign | ((r >> 13) - (112 << 10)) as u16
}
