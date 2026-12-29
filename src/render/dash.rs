//! The display on the dashboard, drawn while the driver looks at it.
use super::ui::{style, Align, Color, Ui};
use super::Gpu;
use crate::vehicle::Vehicle;

/// What the car itself does not know.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trip {
    /// Driven on this stage, metres.
    pub way: f64,
    pub clock: f64,
    pub mph: bool,
}

const LEVELS: u32 = 3;

pub struct Dash {
    ui: Ui,
    levels: Vec<wgpu::TextureView>,
    pub view: wgpu::TextureView,
    size: [u32; 2],
    tripmeter: bool,
    /// Seconds since it was drawn, and what it showed.
    wait: f32,
    shown: String,
}

impl Dash {
    /// None for a car without one.
    pub fn new(gpu: &Gpu, car: &str) -> Option<Dash> {
        let (size, tripmeter) = match car {
            "halden" => ([1024, 584], false),
            "vesper" => ([512, 192], true),
            _ => return None,
        };
        let t = gpu.dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("dashboard"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
            texture_binding_view_dimension: None,
        });
        let levels = (0..LEVELS)
            .map(|i| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let view = t.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
            ..Default::default()
        });
        let ui = Ui::new(gpu, wgpu::TextureFormat::Rgba8Unorm);
        Some(Dash { ui, levels, view, size, tripmeter, wait: 9.0, shown: String::new() })
    }

    /// Nothing was drawn on it yet.
    pub fn blank(&self) -> bool {
        self.shown.is_empty()
    }

    /// At most twenty times a second, and only when something on it changes.
    pub fn update(&mut self, v: &Vehicle, trip: &Trip, dt: f32) {
        self.wait += dt;
        if dt > 0.0 && self.wait < 0.05 {
            return;
        }
        let e = &v.engine;
        let rev = (e.rpm / v.car.engine.redline).clamp(0.0, 1.0);
        let speed = (v.speed * if trip.mph { 2.236936 } else { 3.6 }).round() as i64;
        let gear = match e.gear {
            g if g < 0 => "R".to_string(),
            0 => "N".to_string(),
            g => g.to_string(),
        };
        let f = &v.damage().faults;
        let (water, oil) = (f.temp.round() as i64, (f.temp + 12.0).round() as i64);
        let t = trip.clock.max(0.0);
        let clock = format!("{:02}:{:04.1}", (t / 60.0) as u32, (t % 60.0 * 10.0).floor() / 10.0);
        let boost = format!("{:.1}", 0.2 + e.boost * 1.55);
        let turns = ((e.rpm / 50.0).round() * 50.0) as i64;
        let now = if self.tripmeter {
            format!("{:.0} {}", trip.way / 10.0, t as u32)
        } else {
            format!("{:.0} {speed} {gear} {water} {boost} {turns} {clock} {} {} {}", rev * 30.0, e.als, e.limiter, trip.mph)
        };
        if now == self.shown {
            return;
        }
        (self.shown, self.wait) = (now, 0.0);
        // Every size of the picture is drawn by itself, so letters stay clear from any distance.
        for (i, to) in self.levels.iter().enumerate() {
            let (w, h) = (self.size[0] >> i, self.size[1] >> i);
            let ui = &mut self.ui;
            let wide = if self.tripmeter { 256.0 } else { 512.0 };
            ui.begin(w, h, w as f32 / wide / f32::min(w as f32 / 1920.0, h as f32 / 1080.0));
            let mut put = |s: &str, x: f32, base: f32, size: f32, weight: f32, a: Align, c: u32| {
                ui.text(s, x, base - 0.334 * size, 0.0, style(size, weight), a, Color(c, 1.0));
            };
            use Align::*;
            if self.tripmeter {
                let k = if trip.mph { 1609.344 } else { 1000.0 };
                let mean = if t > 1.0 { trip.way / k / t * 3600.0 } else { 0.0 };
                const AMBER: u32 = 0xffb02e;
                put(&format!("{:06.2}", trip.way.max(0.0) / k), 204.0, 51.0, 50.0, 600.0, Right, AMBER);
                put(if trip.mph { "mi" } else { "km" }, 212.0, 51.0, 20.0, 600.0, Left, AMBER);
                put(&format!("AVG {mean:.1}"), 28.0, 82.0, 17.0, 600.0, Left, AMBER);
                put(&format!("T {:02}:{:02}", (t / 60.0) as u32, t as u32 % 60), 228.0, 82.0, 17.0, 600.0, Right, AMBER);
            } else {
                put(&gear, 256.0, 178.0, 150.0, 800.0, Center, 0xf5f8fa);
                put(&speed.to_string(), 92.0, 118.0, 58.0, 800.0, Center, 0xf5f8fa);
                put(if trip.mph { "mph" } else { "km/h" }, 92.0, 142.0, 20.0, 600.0, Center, 0x8b97a3);
                put(&turns.to_string(), 92.0, 186.0, 34.0, 800.0, Center, 0x25d3c4);
                for (k, (name, value, hot)) in
                    [("WATER", water.to_string(), water > 110), ("OIL", oil.to_string(), oil > 122), ("BOOST", boost.clone(), false)]
                        .iter()
                        .enumerate()
                {
                    let y = 92.0 + k as f32 * 36.0;
                    put(name, 352.0, y, 20.0, 600.0, Left, 0x8b97a3);
                    put(value, 494.0, y + 2.0, 28.0, 800.0, Right, if *hot { 0xff4a30 } else { 0xf5f8fa });
                }
                if e.als {
                    put("ALS", 494.0, 200.0, 22.0, 800.0, Right, 0xff6a3c);
                }
                let mut bar = |r: [f32; 4], c: u32| ui.fill(r, 0.0, Color(c, 1.0));
                for k in 0..3 {
                    bar([352.0, 102.0 + k as f32 * 36.0, 142.0, 1.5], 0x1c242c);
                }
                let flash = rev > 0.955 || e.limiter;
                for k in 0..30 {
                    let at = k as f64 / 30.0;
                    let zone = if at < 0.55 { 0 } else if at < 0.8 { 1 } else { 2 };
                    let c = match at < rev {
                        true if flash => 0x3f7dff,
                        true => [0x22d67a, 0xffc21e, 0xff3426][zone],
                        false => [0x07251a, 0x2a2107, 0x2b0a08][zone],
                    };
                    bar([16.0 + k as f32 * 16.0, 12.0, 13.0, 34.0], c);
                }
                bar([0.0, 256.0, 512.0, 36.0], 0x0a2333);
                ui.text(&clock, 256.0, 256.0, 36.0, style(24.0, 800.0), Center, Color(0xf5f8fa, 1.0));
            }
            ui.draw_on(to, Color(if self.tripmeter { 0x060a08 } else { 0x04070b }, 1.0));
        }
    }
}
