//! Pictures of the tracks another player leaves beside the road: cargo run --example tread STAGE METRE LIGHT OUT
use flick::camera::View;
use flick::data::car;
use flick::livery::Look;
use flick::render::{body::Ghost, Gpu, Renderer, Shot};
use flick::stage::{Course, Stage};
use flick::vehicle::Vehicle;
use glam::{Mat3, Quat, Vec3};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let course = Course::named(&a[1]).expect("a stage");
    let stage = Stage::build(course, false, true);
    let i0: usize = a[2].parse().unwrap();
    let plan = flick::store::Plan { stage: a[1].clone(), light: a[3].clone(), ..Default::default() };
    let gpu = Gpu::new(&wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env()), None);
    let look = Look { car: "halden".into(), livery: Default::default(), number: 7 };
    let f = wgpu::TextureFormat::Rgba8Unorm;
    let mut r = Renderer::new(&gpu, f, &stage, &look, &plan.daylight());
    let (w, h) = (1280, 720);
    let tex = gpu.dev.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: f,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let to = tex.create_view(&Default::default());
    let mut v = Vehicle::new(car("halden"), &stage, Default::default());
    v.reset(&stage, i0 as f64 - 30.0, 0.0);
    // Out over the edge, along, and back in.
    let at = |t: f64| {
        let s = i0 as f64 + t;
        let i = s as usize;
        let k = s.fract();
        let mix = |v: &[f32]| v[i] as f64 * (1.0 - k) + v[i + 1] as f64 * k;
        let out = ((t / 9.0).clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin().powi(2) * 3.6 * ((44.0 - t) / 12.0).clamp(0.0, 1.0);
        let d = stage.hw[i] as f64 - 1.4 + out;
        let (x, z) = (mix(&stage.x) - mix(&stage.tz) * d, mix(&stage.z) + mix(&stage.tx) * d);
        Vec3::new(x as f32, stage.ground(x, z).h as f32, z as f32)
    };
    let eye = at(5.0) + Vec3::Y * 2.0;
    let aim = at(17.0) + Vec3::Y * 0.2;
    let dir = (aim - eye).normalize();
    let right = Vec3::Y.cross(dir).normalize();
    let view = View { pos: eye, axes: Mat3::from_cols(right, dir.cross(right), dir), fov: 0.75, near: 0.1, inside: false };
    let ghost = |r: &mut Renderer, t: Option<f64>| {
        let mut shot = Shot::new(view, Some(&v), false, 1.0 / 60.0);
        shot.ghosts = t
            .map(|t| {
                let (p, q) = (at(t), at(t + 0.2));
                let d = (q - p).normalize();
                // The tail hangs out on the way back.
                let yaw = d.x.atan2(d.z) + if t > 30.0 { 0.35 } else { 0.0 };
                let q = {
                    let g = stage.ground(p.x as f64, p.z as f64);
                    Quat::from_rotation_arc(Vec3::Y, Vec3::new(g.nx as f32, g.ny as f32, g.nz as f32)) * Quat::from_rotation_y(yaw)
                };
                Ghost { id: 2, pos: p.to_array().map(|v| v as f64), quat: q.to_array().map(|v| v as f64), steer: 0.0, spin: t * 3.0, strength: 1.0, tint: [1.0, 0.5, 0.2] }
            })
            .into_iter()
            .collect();
        r.fill = true;
        r.draw(&stage, &shot, &to, w, h);
        gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let save = |n: &str| {
        let row = w * 4;
        let buf = gpu.dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = gpu.dev.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        e.copy_texture_to_buffer(tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout }, tex.size());
        gpu.q.submit([e.finish()]);
        buf.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let d = buf.get_mapped_range(..).unwrap().to_vec();
        image::save_buffer(format!("{}_{n}.png", a[4]), &d, w, h, image::ColorType::Rgba8).unwrap();
    };
    let time = |g: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        (0..60).for_each(|_| g());
        t.elapsed().as_secs_f64() / 60.0 * 1e3
    };
    (0..60).for_each(|_| ghost(&mut r, None));
    let before = time(&mut || ghost(&mut r, None));
    save("before");
    for k in 0..220 {
        ghost(&mut r, Some(k as f64 * 0.2));
        if k == 80 {
            save("during");
        }
    }
    let after = time(&mut || ghost(&mut r, None));
    save("after");
    println!("{}: {before:.2} ms a picture before, {after:.2} ms after", a[1]);
}
