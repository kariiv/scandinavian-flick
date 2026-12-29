//! Light on a stage: sun or moon, sky, fog and grading, from the weather and the height of the sun.
use super::{grade::Look, sky::Air, tex::Img};
use crate::sun::Daylight;
use glam::Vec3;

pub struct Condition {
    /// The light that casts shadows, sun or moon: height in degrees and direction from east by south, radians.
    pub el: f32,
    lamp: Vec3,
    pub sun: [f32; 3],
    pub intensity: f32,
    pub exposure: f32,
    pub fog: [f32; 4],
    pub tint: [f32; 3],
    pub glow: [f32; 3],
    pub amb: f32,
    pub env: f32,
    pub wind: f32,
    pub mist: f32,
    /// Sunbeams in the air.
    pub beams: f32,
    /// Brightness the eye settles on.
    pub key: f32,
    pub night: bool,
    /// It snows, where there is snow.
    pub falling: bool,
    pub rain: bool,
    pub look: Look,
    disc: [f32; 3],
    haze: f32,
    /// Light on the ground against that at the usual hour.
    level: f32,
    // For the picture of the sky.
    pub air: Air,
    /// Where the sun and the moon really are, and their light above the air.
    pub true_sun: Vec3,
    pub power: Vec3,
    pub moon: Vec3,
    pub moonlight: Vec3,
    /// Light of the clear sky on level ground.
    pub dome: Vec3,
    /// The part of the sky behind one grey cloud, and of the sunlight that gets through it.
    pub overcast: f32,
    pub direct: f32,
    pub seed: u32,
}

/// How a kind of weather looks with the sun at a certain height; the rest follows from that.
struct Weather {
    el: f32,
    sun: [f32; 3],
    intensity: f32,
    /// Sunlight above the air.
    power: f32,
    dust: f32,
    overcast: f32,
    exposure: f32,
    fog: [f32; 4],
    tint: [f32; 3],
    glow: [f32; 3],
    amb: f32,
    wind: f32,
    mist: f32,
    beams: f32,
    key: f32,
    /// How fast exposure and key follow the light.
    follow: [f32; 2],
    haze: f32,
    look: Look,
}
const NIGHT: Look = Look { slope: 2.85, toe: 1.5, shoulder: 1.5, sat: 1.15, lo: [-0.004, 0.0, 0.01], hi: [0.006, 0.003, -0.004] };

fn weather(id: &str) -> Weather {
    let clear = Weather {
        el: 17.0, sun: [1.0, 0.83, 0.66], intensity: 13.0, power: 18.0, dust: 1.3, overcast: 0.0, exposure: 0.56,
        fog: [22e-5, 0.02, 90.0, 7e-5], tint: [0.92, 0.98, 1.1], glow: [1.1, 0.74, 0.46], amb: 0.6,
        wind: 0.3, mist: 0.0, beams: 0.45, key: 0.2, follow: [0.5, 0.58], haze: 0.28,
        look: Look { slope: 2.95, toe: 1.5, shoulder: 1.7, sat: 1.28, lo: [-0.006, 0.0, 0.014], hi: [0.008, 0.003, -0.008] },
    };
    match id {
        "evening" => Weather {
            el: 19.0, sun: [1.0, 0.69, 0.4], intensity: 19.0, power: 26.0, dust: 2.2, overcast: 0.0, exposure: 0.7,
            fog: [0.001, 0.045, -8.0, 14e-5], tint: [1.02, 0.98, 0.92], glow: [1.9, 1.04, 0.48], amb: 0.42,
            wind: 0.32, mist: 0.1, beams: 0.85, key: 0.105, follow: [0.31, 0.31], haze: 0.28,
            look: Look { slope: 3.0, toe: 1.5, shoulder: 1.55, sat: 1.3, lo: [-0.004, 0.002, 0.012], hi: [0.014, 0.004, -0.016] },
        },
        "mist" => Weather {
            el: 24.0, sun: [1.0, 0.92, 0.8], intensity: 5.4, power: 26.0, dust: 3.0, overcast: 0.96, exposure: 0.78,
            fog: [0.0062, 0.055, -9.0, 0.0011], tint: [1.0; 3], glow: [0.62, 0.55, 0.44], amb: 0.5,
            wind: 0.16, mist: 0.75, beams: 1.0, key: 0.2, follow: [0.31, 0.31], haze: 0.9,
            look: Look { slope: 2.75, toe: 1.6, shoulder: 1.6, sat: 1.18, lo: [0.0, 0.004, 0.008], hi: [0.004, 0.003, -0.003] },
        },
        "clear" => clear,
        "cloudy" => Weather {
            el: 24.0, sun: [1.0, 0.95, 0.88], intensity: 0.9, power: 24.0, dust: 1.8, overcast: 0.96, exposure: 0.92,
            fog: [0.0012, 0.02, 40.0, 3e-4], tint: [0.97, 1.0, 1.04], glow: [0.3, 0.29, 0.27], amb: 0.55,
            wind: 0.5, mist: 0.05, beams: 0.0, key: 0.17, follow: [0.31, 0.31], haze: 0.45,
            look: Look { slope: 2.85, toe: 1.55, shoulder: 1.6, sat: 1.2, lo: [-0.002, 0.001, 0.008], hi: [0.002, 0.002, -0.002] },
        },
        "rain" => Weather {
            el: 24.0, sun: [0.95, 0.97, 1.0], intensity: 0.5, power: 24.0, dust: 2.4, overcast: 0.98, exposure: 0.86,
            fog: [0.0032, 0.022, 20.0, 7e-4], tint: [0.95, 1.0, 1.07], glow: [0.16, 0.17, 0.18], amb: 0.55,
            wind: 0.75, mist: 0.2, beams: 0.0, key: 0.145, follow: [0.31, 0.31], haze: 0.75,
            look: Look { slope: 2.8, toe: 1.55, shoulder: 1.6, sat: 1.1, lo: [-0.003, 0.001, 0.01], hi: [-0.002, 0.002, 0.002] },
        },
        "night" => Weather {
            intensity: 1.6, overcast: 0.9, fog: [0.0016, 0.012, 90.0, 0.0011], tint: [0.9, 1.0, 1.15], glow: [0.12, 0.1, 0.08],
            wind: 0.42, mist: 0.25, beams: 0.0, haze: 0.5, ..clear
        },
        _ => panic!("no such weather: {id} (evening, mist, clear, cloudy, rain, night)"),
    }
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Less of its colour.
pub fn pale(v: Vec3, k: f32) -> Vec3 {
    v.lerp(Vec3::splat(lum(v)) * Vec3::new(1.25, 0.95, 0.75), k)
}
fn lum(v: Vec3) -> f32 {
    v.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}
/// Towards a height and a direction from north by east, degrees. On the map x is east and z south.
fn towards(el: f32, az: f32) -> Vec3 {
    let (e, a) = (el.to_radians(), az.to_radians());
    Vec3::new(e.cos() * a.sin(), e.sin(), -e.cos() * a.cos())
}

pub fn condition(d: &Daylight) -> Condition {
    let w = weather(&d.weather);
    let (el, az) = (d.sun.el as f32, d.sun.az as f32);
    let air = Air::new(w.dust);
    let anchor = Vec3::from(w.sun) * w.intensity;
    let usual = air.through(0.3, w.el.to_radians().sin());
    // What makes the colour of the usual hour out of the bare sum; around noon the light is white.
    let own = anchor / (usual * w.power);
    let white = Vec3::splat(lum(own));
    // Low light is red enough by itself.
    let own = own.lerp(white, (0.75 * step(w.el + 2.0, 48.0, el)).max(0.95 * step(11.0, 1.0, el)));
    let seen = step(-0.9, 0.6, el);
    let sun = pale(air.through(0.3, el.max(-0.2).to_radians().sin()), 0.35 * step(9.0, 0.0, el)) * w.power * own * seen;
    // The moon is full, so it stands across from the sun.
    let dark = step(-1.0, -7.0, el);
    let moon = towards((-el).clamp(14.0, 60.0), az + 180.0);
    let moonlight = Vec3::new(0.62, 0.8, 1.0) * 0.42 * dark;
    let under = Vec3::new(0.52, 0.68, 1.0) * 0.24 * dark;

    let true_sun = towards(el, az);
    // The eye makes more of the dusk than the exposure does.
    let power = Vec3::ONE.lerp(Vec3::new(2.6, 3.7, 3.8), step(-0.5, -4.0, el)) * if el > -18.0 { w.power } else { 0.0 };
    let dome = |s: Vec3, p: Vec3| air.dome(s) * p;
    let sky = dome(true_sun, power) + if dark > 0.0 { dome(moon, moonlight) } else { Vec3::ZERO };
    let covered = 1.0 - w.overcast * 0.25;
    let ground = |light: Vec3, el: f32, sky: Vec3| lum(light) * el.to_radians().sin().max(0.0) + lum(sky) * covered;
    let base = ground(anchor, w.el, dome(towards(w.el, 0.0), Vec3::splat(w.power)));
    let level = ground(sun, el, sky) / base + lum(under) * 0.5 / base;

    let by_sun = lum(sun) >= lum(under);
    let (light, lamp, high) = if by_sun { (sun, towards(el.max(1.2), az), el) } else { (under, moon, -el) };
    let most = light.max_element().max(1e-6);
    let warm = 1.0 - 0.8 * step(w.el + 4.0, 50.0, el);
    let mix = |a: f64, b: f64| a + (b - a) * dark as f64;
    let l = &w.look;
    let look = Look {
        slope: mix(l.slope, NIGHT.slope),
        toe: mix(l.toe, NIGHT.toe),
        shoulder: mix(l.shoulder, NIGHT.shoulder),
        sat: mix(l.sat, NIGHT.sat),
        lo: std::array::from_fn(|i| mix(l.lo[i], NIGHT.lo[i])),
        hi: std::array::from_fn(|i| mix(l.hi[i] * warm as f64, NIGHT.hi[i])),
    };
    let glow = if by_sun { Vec3::from(w.glow) * sun / anchor } else { Vec3::new(0.02, 0.03, 0.045) * dark };
    let disc = if !by_sun {
        Vec3::new(1.4, 1.6, 2.0) * dark
    } else if w.overcast > 0.5 {
        Vec3::new(60.0, 52.0, 42.0) * (sun / anchor) * if d.weather == "mist" { 1.0 } else { 0.0 }
    } else {
        light * 420.0 / w.intensity
    };
    Condition {
        el,
        lamp,
        sun: (light / most).to_array(),
        intensity: most,
        exposure: (w.exposure * level.powf(-w.follow[0])).clamp(0.2, 2.7),
        fog: w.fog,
        tint: w.tint,
        glow: glow.to_array(),
        amb: w.amb,
        env: 1.0,
        wind: w.wind,
        mist: w.mist,
        beams: w.beams * step(-0.5, 4.0, el) * (1.0 - 0.4 * step(25.0, 50.0, high)),
        key: w.key * level.powf(w.follow[1]).clamp(0.14, 1.4),
        night: d.sun.dark(),
        falling: d.weather == "night",
        rain: d.weather == "rain",
        look,
        disc: disc.to_array(),
        haze: w.haze + (w.haze.max(0.5) - w.haze) * dark,
        level,
        true_sun,
        power,
        moon,
        moonlight,
        dome: sky,
        // At night the moon shines through.
        overcast: w.overcast + if d.weather == "night" { (0.35 - w.overcast) * dark } else { 0.0 },
        direct: w.intensity / (w.power * lum(usual)),
        air,
        seed: d.seed,
    }
}

impl Condition {
    /// Towards the light that casts the shadows.
    pub fn sun_dir(&self) -> Vec3 {
        self.lamp
    }
    pub fn disc(&self) -> [f32; 3] {
        self.disc
    }
    pub fn haze(&self) -> f32 {
        self.haze
    }
    pub fn ground(&self, land: Land) -> [f32; 3] {
        let g = match land {
            Land::Snow => [0.6, 0.66, 0.75],
            Land::Green => [0.07, 0.075, 0.045],
            Land::Sand => [0.24, 0.185, 0.125],
        };
        g.map(|v| v * self.level.clamp(0.012, 2.0))
    }
}

/// What lies all around and throws light back.
#[derive(Clone, Copy, PartialEq)]
pub enum Land {
    Green,
    Snow,
    Sand,
}
impl Land {
    pub fn of(s: &crate::stage::Stage) -> Land {
        if s.is_snow() { Land::Snow } else if s.desert() { Land::Sand } else { Land::Green }
    }
}

/// Second-order spherical harmonics of the light arriving from the sky and
/// ground, already convolved to average radiance over the hemisphere.
pub fn ambient(c: &Condition, chain: &[Img], scale: f32, land: Land) -> [[f32; 4]; 9] {
    let blur = &chain[chain.len().saturating_sub(6)];
    let tex = |i: &Img, d: Vec3| {
        let u = (d.z.atan2(d.x) * 0.15915494 + 0.5).rem_euclid(1.0);
        let v = ((0.5 - d.y.clamp(-1.0, 1.0).asin() * 0.31830989) / 0.5625).clamp(0.002, 0.995);
        let x = ((u * i.w as f32) as u32).min(i.w - 1);
        let y = ((v * i.h as f32) as u32).min(i.h - 1);
        let k = ((y * i.w + x) * 4) as usize;
        Vec3::from_array(std::array::from_fn(|c| (i.data[k + c] as f32 / 255.0).powf(2.4))) * scale
    };
    let sun = c.sun_dir();
    let ground = Vec3::from(c.ground(land));
    let mut sh = [Vec3::ZERO; 9];
    const N: usize = 4096;
    for i in 0..N {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / N as f32;
        let r = (1.0 - y * y).sqrt();
        let a = i as f32 * 2.3999632;
        let d = Vec3::new(r * a.cos(), y, r * a.sin());
        let mut col = tex(&chain[2], Vec3::new(d.x, y.max(0.004), d.z));
        let mu = d.dot(sun).max(0.0);
        let hz = tex(blur, Vec3::new(d.x, y.max(0.035), d.z).normalize()) * Vec3::from(c.tint)
            + Vec3::from(c.glow) * (0.22 * mu.powi(5) + 0.55 * mu.powi(28));
        col = col.lerp(hz, c.haze() * (-y.max(0.0) * 9.0).exp());
        col = col.lerp(ground * 3.0, step(0.01, -0.06, y));
        for (k, b) in basis(d).iter().enumerate() {
            sh[k] += col * *b;
        }
    }
    let w = 4.0 * std::f32::consts::PI / N as f32;
    let band = [1.0, 2.0 / 3.0, 0.25];
    std::array::from_fn(|k| {
        let b = band[if k == 0 { 0 } else if k < 4 { 1 } else { 2 }];
        (sh[k] * w * b).extend(0.0).to_array()
    })
}

fn basis(d: Vec3) -> [f32; 9] {
    [
        0.282095,
        0.488603 * d.y,
        0.488603 * d.z,
        0.488603 * d.x,
        1.092548 * d.x * d.y,
        1.092548 * d.y * d.z,
        0.315392 * (3.0 * d.z * d.z - 1.0),
        1.092548 * d.x * d.z,
        0.546274 * (d.x * d.x - d.y * d.y),
    ]
}
