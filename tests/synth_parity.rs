//! Tyre, crash and mastering synths against recordings of the original (tools/synth_ref.cjs).
use flick::audio::crash::{Crash, Event, Takes};
use flick::audio::master::Master;
use flick::audio::surface::{State, Surface, Tyre};

struct Check {
    name: &'static str,
    want: Vec<f32>,
    at: usize,
    worst: f32,
    place: usize,
    loud: f32,
}
impl Check {
    fn new(name: &'static str) -> Check {
        let b = std::fs::read(format!("tests/ref/{name}.bin")).unwrap();
        let want = b.chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        Check { name, want, at: 0, worst: 0.0, place: 0, loud: 0.0 }
    }
    fn block(&mut self, ch: &[[f32; 128]]) {
        for s in (0..128).step_by(16) {
            for c in ch {
                let w = self.want[self.at];
                self.at += 1;
                self.loud = self.loud.max(w.abs());
                let d = (c[s] - w).abs();
                if d > self.worst || d.is_nan() {
                    (self.worst, self.place) = (d, self.at);
                }
            }
        }
    }
    fn done(self) {
        println!("{}: worst difference {:e} at {} of {}, peak {}", self.name, self.worst, self.place, self.at, self.loud);
        assert_eq!(self.at, self.want.len());
        assert!(self.loud > 0.05, "the reference is nearly silent");
        assert!(self.worst < 1e-3, "{} differs by {:e}", self.name, self.worst);
    }
}

#[test]
fn surface() {
    let mut c = Check::new("surface");
    let mut s = Surface::new(48000.0);
    let mut ch = [[0f32; 128]; 6];
    for k in 0..2400 {
        if k % 6 == 0 {
            let t = k as f64 / 2400.0;
            let n = k / 6;
            let sp = 40.0 * f64::min(1.0, t * 3.0);
            let hurt = t > 0.75;
            let mut m = State { speed: sp as f32, level: 1.0, ..State::default() };
            m.rain = if t > 0.5 { 0.6 } else { 0.0 };
            m.inside = if t > 0.6 { 1.0 } else { 0.0 };
            for w in 0..4 {
                m.tyres[w] = Tyre {
                    surf: (t * 8.0).floor() as f32,
                    mix: Default::default(),
                    speed: sp as f32,
                    slide: (6.0 * ((n + w * 3) % 20) as f64 / 20.0) as f32,
                    load: (0.8 + 0.1 * w as f64) as f32,
                    contact: 1.0,
                    travel: if (n + w) % 25 == 0 { 1.5 } else { 0.1 },
                    brake: if n % 60 > 40 { 0.7 } else { 0.0 },
                    flat: if hurt && w == 1 { 1.0 } else { 0.0 },
                    omega: (sp * 3.0) as f32,
                    rub: if hurt { 0.5 } else { 0.0 },
                    shred: if hurt && w == 2 { 0.5 } else { 0.0 },
                    click: if hurt { 0.6 } else { 0.0 },
                    knock: if hurt { 0.6 } else { 0.0 },
                };
            }
            s.set(&m);
        }
        s.process(&mut ch.each_mut().map(|c| &mut c[..]));
        c.block(&ch);
    }
    c.done();
}

#[test]
fn crash() {
    let mut c = Check::new("crash");
    let mut s = Crash::new(48000.0);
    s.load(Takes {
        pcm: (0..48000i64).map(|i| ((i * i * 31 + i * 977) % 40001 - 20000) as i16).collect(),
        names: ["gb", "gm", "gs", "crush", "bang"].map(String::from).to_vec(),
        list: vec![
            vec![[0, 6000], [6000, 5000]],
            vec![[11000, 4000], [15000, 4000]],
            vec![[19000, 2000], [21000, 1500]],
            vec![[23000, 15000]],
            vec![[38000, 9000]],
        ],
    });
    let mut ch = [[0f32; 128]; 4];
    for k in 0..2000 {
        let ev: &[Event] = match k {
            5 => &[
                Event::Play { class: 4, gain: 0.8, rate: 0.95, pan: -0.3, delay: 0.01, lowpass: 2400.0, inside: 0.7 },
                Event::Push { gain: 0.9, width: 0.012, delay: 0.0 },
            ],
            40 => &[
                Event::Crunch { energy: 900.0, pan: 0.4, bright: 1.0, body: 1.0 },
                Event::Push { gain: 0.5, width: 0.02, delay: 0.04 },
            ],
            200 => &[
                Event::Crunch { energy: 6000.0, pan: -0.2, bright: 0.5, body: 0.8 },
                Event::Play { class: 4, gain: 0.5, rate: 1.4, pan: 0.5, delay: 0.0, lowpass: 0.0, inside: -0.5 },
            ],
            600 => &[
                Event::Slide { slot: 0, stuff: 0.55, ground: 8, level: 0.8, speed: 20.0, pan: 0.3, hold: 0.6 },
                Event::Slide { slot: 1, stuff: 3.4, ground: 6, level: 0.6, speed: 12.0, pan: -0.4, hold: 1.0 },
            ],
            1100 => &[Event::Set([0.8, 0.5, 0.9, 0.9, 0.8, 0.4, 0.3])],
            1700 => &[Event::Set([0.0; 7])],
            _ => &[],
        };
        ev.iter().for_each(|e| s.event(e));
        s.process(&mut ch.each_mut().map(|c| &mut c[..]));
        c.block(&ch);
    }
    c.done();
}

#[test]
fn master() {
    let mut c = Check::new("master");
    let mut s = Master::new(48000.0);
    for k in 0..600usize {
        let g = if k > 200 && k < 350 { 2.0 } else { 0.2 };
        let mut a: [f32; 128] = std::array::from_fn(|s| (g * libm::sin((k * 128 + s) as f64 * 0.03)) as f32);
        let mut b: [f32; 128] = std::array::from_fn(|s| (g * libm::sin((k * 128 + s) as f64 * 0.041 + 1.0)) as f32);
        s.process(&mut a, &mut b);
        c.block(&[a, b]);
    }
    c.done();
}
