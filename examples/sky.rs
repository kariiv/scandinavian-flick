//! Pictures of the sky: cargo run --release --example sky OUT STAGE WEATHER HH:MM ...
use flick::render::{light, sky};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for t in &a[4..] {
        let (h, m) = t.split_once(':').unwrap();
        let clock = h.parse::<u32>().unwrap() * 60 + m.parse::<u32>().unwrap();
        let plan = flick::store::Plan { stage: a[2].clone(), light: a[3].clone(), clock: Some(clock), ..Default::default() };
        let now = std::time::Instant::now();
        let c = light::condition(&plan.daylight());
        let first = now.elapsed();
        let (i, scale) = sky::paint(&c);
        println!(
            "{} {}: sun {:.1}, air {:.0} ms, sky {:.0} ms, scale {scale:.3}, light {:.2} {:.2?}, exposure {:.2}, key {:.3}, dome {:.2}",
            a[2], flick::sun::name(&a[2], &a[3], clock), plan.sun().el, first.as_secs_f64() * 1e3, (now.elapsed() - first).as_secs_f64() * 1e3, c.intensity, c.sun, c.exposure, c.key, c.dome
        );
        // As the camera would show it.
        let k = scale * c.exposure;
        let d: Vec<u8> = i.data.iter().map(|v| (*v as f32 / 255.0).powf(2.4) * k).map(|v| ((v / (1.0 + v * 0.6)).min(1.0).powf(1.0 / 2.2) * 255.0) as u8).collect();
        let d: Vec<u8> = d.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        image::save_buffer(format!("{}_{}{}.png", a[1], a[3], t.replace(':', "")), &d, i.w, i.h, image::ColorType::Rgba8).unwrap();
    }
}
