//! Sound.
pub mod crash;
pub mod director;
mod dsp;
pub use dsp::one;
pub mod engine;
pub mod files;
pub mod master;
pub mod mix;
pub mod surface;
pub mod voice;

use crate::camera::{Mode, View};
use crate::stage::Stage;
use crate::vehicle::{Event, EventKind, Vehicle};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use director::{Director, Ears};
use files::Files;
use mix::{Bus, Group, Mixer, Msg, Shot, Tape, KNOBS, P, TAP};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use voice::{How, Said, Voice};

/// 0 to 1 each.
#[derive(Clone, Copy, Debug)]
pub struct Volumes {
    pub master: f64,
    pub engine: f64,
    pub effects: f64,
    pub voice: f64,
    pub music: f64,
    pub ui: f64,
}
impl Default for Volumes {
    fn default() -> Volumes {
        Volumes { master: 0.8, engine: 0.85, effects: 0.8, voice: 0.9, music: 0.5, ui: 0.8 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Music {
    Menu,
    Replay,
}

/// What is heard from one kind of camera.
struct Preset {
    /// From `P::OEx` to `P::ShotOut`.
    k: [f64; 12],
    bed: f64,
    rev: f64,
    inside: f64,
}
const COCKPIT: Preset =
    Preset { k: [0.05, 0.02, 0., 0.05, 0.95, 0.85, 0.26, 0.37, 0.23, 0.32, 1., 0.12], bed: 0.1, rev: 0.1, inside: 1. };
const BONNET: Preset =
    Preset { k: [0.3, 0.85, 0.12, 0.3, 0.3, 0.25, 0.1, 0.16, 0.08, 0.6, 0.45, 0.7], bed: 0.25, rev: 0.18, inside: 0. };
const CHASE: Preset =
    Preset { k: [0.92, 0.44, 0.11, 0.5, 0., 0., 0.015, 0.07, 0., 0.22, 0.12, 1.], bed: 0.45, rev: 0.28, inside: 0. };

fn preset(m: Mode) -> &'static Preset {
    match m {
        Mode::Cockpit => &COCKPIT,
        Mode::Bonnet | Mode::Bumper => &BONNET,
        _ => &CHASE,
    }
}

/// The game's side of the sound: turns what happens into messages for the mixer.
pub struct Sound {
    tx: Sender<Msg>,
    clock: Arc<AtomicU64>,
    sr: f64,
    files: Arc<Files>,
    pub volumes: Volumes,
    car: (f64, f64, f64),
    ratios: [f64; 6],
    final_drive: f64,
    snow: bool,
    set: [f64; KNOBS],
    voice: Voice,
    said: Vec<Msg>,
    crash: Director,
    mode: Option<Mode>,
    prev_cam: [f64; 3],
    at: [f64; 3],
    comp: [f64; 4],
    tap: usize,
    ear: f64,
    near: f64,
    near_t: f64,
    wet: bool,
    hand: bool,
    live: bool,
    playing: Option<Music>,
    pub voice_on: bool,
    cool: HashMap<&'static str, f64>,
    last: HashMap<String, usize>,
    seed: i32,
    side: Arc<std::sync::atomic::AtomicU8>,
    _stream: Option<cpal::Stream>,
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// How hard it rains.
const RAIN: f32 = 0.75;

impl Sound {
    /// Opens the default output and starts playing.
    pub fn open(files: Arc<Files>, stage: &Stage, car: &'static crate::data::Car) -> Result<Sound, String> {
        let dev = cpal::default_host().default_output_device().ok_or("no sound output")?;
        let conf = dev.default_output_config().map_err(|e| e.to_string())?;
        if conf.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("output wants {}", conf.sample_format()));
        }
        let conf: cpal::StreamConfig = conf.into();
        let ch = conf.channels as usize;
        let (mut s, mut mix) = Sound::silent(files, stage, car, conf.sample_rate as f64);
        let mut block = [[0f32; mix::N]; 2];
        let mut i = mix::N;
        let side = s.side.clone();
        let fill = move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
            for f in out.chunks_mut(ch) {
                if i == mix::N {
                    block = mix.block();
                    i = 0;
                }
                f.fill(0.0);
                // Each of two players is heard more on their own side.
                let [l, r]: [f32; 2] = [[1.0, 1.0], [1.0, 0.3], [0.3, 1.0]][side.load(Ordering::Relaxed).min(2) as usize];
                if ch == 1 {
                    f[0] = (block[0][i] + block[1][i]) * 0.5 * l.min(r).max(0.65);
                } else {
                    (f[0], f[1]) = (block[0][i] * l, block[1][i] * r);
                }
                i += 1;
            }
        };
        let stream = dev
            .build_output_stream::<f32, _, _>(conf, fill, |e| eprintln!("sound: {e}"), None)
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        s._stream = Some(stream);
        Ok(s)
    }

    /// 0: heard in the middle, 1: more on the left, 2: more on the right.
    pub fn side(&self, n: u8) {
        self.side.store(n, Ordering::Relaxed);
    }

    /// The same without an output: the caller takes the samples from the mixer.
    pub fn silent(files: Arc<Files>, stage: &Stage, car: &'static crate::data::Car, sr: f64) -> (Sound, Mixer) {
        let (tx, rx) = channel();
        let clock = Arc::new(AtomicU64::new(0));
        let snow = stage.is_snow();
        let mix = Mixer::new(sr, &car.id, snow, files.clone(), rx, clock.clone());
        let mut s = Sound {
            tx,
            clock,
            sr,
            volumes: Volumes::default(),
            car: match car.id.as_str() {
                "vesper" => (0.8, 1.0, 0.72),
                "tarn" => (0.72, 1.18, 0.8),
                _ => (0.8, 0.95, 0.85),
            },
            ratios: car.gears.ratios,
            final_drive: car.gears.final_drive,
            snow,
            set: [f64::NAN; KNOBS],
            voice: Voice::new(&files.voice_index),
            said: vec![],
            crash: Director::new(files.crash_names()),
            files,
            mode: None,
            prev_cam: [0.0; 3],
            at: [0.0; 3],
            comp: [0.0; 4],
            tap: 0,
            ear: 0.0,
            near: 0.0,
            near_t: 0.0,
            wet: false,
            hand: false,
            live: false,
            playing: None,
            voice_on: true,
            cool: HashMap::new(),
            last: HashMap::new(),
            seed: 4711,
            side: Default::default(),
            _stream: None,
        };
        s.levels();
        s.listener(0, 6.0, 0.0, true, 0.0);
        s.send(Msg::Loop(Group::Bed, Some(snow as usize), 1.0, 0.4));
        s.send(Msg::Loop(Group::Crowd, Some(2), 1.0, 0.4));
        (s, mix)
    }

    fn send(&self, m: Msg) {
        // The mixer only goes away together with the stream.
        let _ = self.tx.send(m);
    }
    /// Seconds of sound played so far.
    fn now(&self) -> f64 {
        self.clock.load(Ordering::Relaxed) as f64 / self.sr
    }
    fn to(&mut self, i: usize, v: f64, tau: f64) {
        let r = self.set[i];
        if (r - v).abs() <= 1e-4 * v.abs().max(0.001) {
            return;
        }
        self.set[i] = v;
        self.send(Msg::To(i, v, tau));
    }
    fn knob(&mut self, p: P, v: f64, tau: f64) {
        self.to(p as usize, v, tau);
    }
    fn fx(&self) -> f64 {
        self.volumes.effects.powf(1.6) * 1.35
    }

    /// Applies the volumes.
    pub fn levels(&mut self) {
        let (v, c) = (self.volumes, self.car);
        let e = v.engine.powf(1.6) * 1.25;
        self.knob(P::Out, v.master.powf(1.6), 0.03);
        self.knob(P::Voice, v.voice.powf(1.6) * 1.25, 0.03);
        self.knob(P::Ui, v.ui.powf(1.6), 0.03);
        self.knob(P::Music, v.music.powf(1.6) * 1.4, 0.1);
        self.knob(P::Ex, e * c.0, 0.03);
        self.knob(P::Bay, e * c.1, 0.03);
        self.knob(P::Gear, e * c.2, 0.03);
        self.knob(P::Fx, self.fx(), 0.03);
    }

    fn rand(&mut self) -> f64 {
        dsp::one(&mut self.seed)
    }

    /// Plays one of the short recordings; `name` may leave out the number.
    fn shot(&mut self, name: &str, gain: f64, spread: f64, o: Shot) {
        let clip = match self.files.sfx_index.get(name) {
            Some(c) => *c,
            None => {
                let files = self.files.clone();
                let l: Vec<_> = files.sfx_index.iter().filter(|(k, _)| files::base(k) == name).collect();
                if l.is_empty() {
                    return;
                }
                let mut y = (self.rand() * l.len() as f64) as usize % l.len();
                if self.last.get(name) == Some(&y) {
                    y = (y + 1) % l.len();
                }
                self.last.insert(name.into(), y);
                *l[y].1
            }
        };
        let rate = o.rate * (1.0 + (self.rand() - 0.5) * 2.0 * spread);
        self.send(Msg::Shot(Shot { at: clip.at, len: clip.len, gain: gain as f32, rate, ..o }));
    }
    /// The same thing heard from outside and through the body.
    fn hit(&mut self, name: &str, e: f64, o: Shot, in_gain: f64, in_low: f64) {
        let e = e * self.fx();
        self.shot(name, e, 0.05, Shot { to: Bus::Outside, ..o });
        self.shot(name, e * in_gain, 0.05, Shot { to: Bus::Inside, low: in_low, ..o });
    }
    fn ok(&mut self, what: &'static str, every: f64) -> bool {
        let now = self.now();
        if now < *self.cool.get(what).unwrap_or(&0.0) {
            return false;
        }
        self.cool.insert(what, now + every);
        true
    }

    pub fn event(&mut self, stage: &Stage, e: &Event) {
        self.crash.event(stage, e);
        let k = e.strength.clamp(0.0, 1.0);
        let fx = self.fx();
        match e.kind {
            EventKind::Land { .. } if self.ok("land", 0.12) => {
                let o = 0.3 + 1.15 * k.powf(0.7);
                self.hit("land", o, Shot { rate: 1.08 - 0.16 * k, low: 4200.0, ..SHOT }, 1.15, 2800.0);
                if k > 0.35 {
                    self.hit("spray", 0.6 * k, Shot { start: 0.06, low: 2400.0, ..SHOT }, 1.0, 1700.0);
                }
            }
            EventKind::Shift { .. } if self.ok("shift", 0.05) => {
                let (g, rate) = (if self.car.0 == 0.8 && self.car.1 < 1.0 { 1.1 } else { 0.9 }, self.car.1);
                let rate = if rate > 1.1 { 0.92 } else { 1.03 };
                self.shot("gear", 0.42 * fx * g, 0.05, Shot { rate, to: Bus::Inside, ..SHOT });
                self.shot("gear", 0.16 * fx, 0.05, Shot { low: 3000.0, ..SHOT });
            }
            EventKind::Puncture { .. } => {
                self.hit("puncture", 0.95, Shot { low: 5200.0, ..SHOT }, 1.0, 4200.0);
            }
            EventKind::Pop => {
                let g = if self.car.1 > 1.1 { 0.4 } else if self.car.1 == 1.0 { 0.7 } else { 1.0 };
                self.send(Msg::Bang((3e4 + 95e3 * k) * g));
            }
            _ => {}
        }
    }

    /// The car was put somewhere else.
    pub fn moved(&mut self) {
        self.crash.clear();
        self.send(Msg::CrashReset);
    }

    /// Cheering and horns from whoever stands near.
    pub fn crowd(&mut self, t: f64) {
        let e = self.near * t;
        if e < 0.03 {
            return;
        }
        let fx = self.fx();
        let pan = (self.rand() - 0.5) * 0.8;
        self.shot("cheer", e * 0.8 * fx, 0.06, Shot { to: Bus::Live, pan, ..SHOT });
        if self.rand() < 0.7 {
            let (start, pan) = (0.2 + self.rand(), self.rand() * 1.4 - 0.7);
            self.shot("horn", e * 0.34 * fx, 0.08, Shot { to: Bus::Live, start, pan, ..SHOT });
        }
    }

    /// Pauses what is heard of the car and its surroundings.
    pub fn still(&mut self, on: bool) {
        self.send(Msg::Still(on));
    }
    pub fn music(&mut self, m: Option<Music>) {
        if m != self.playing {
            self.playing = m;
            let i = m.map(|m| if m == Music::Menu { 3 } else { 4 });
            self.send(Msg::Loop(Group::Music, i, 1.0, if m.is_some() { 0.5 } else { 0.35 }));
        }
    }

    /// A sound of the interface.
    pub fn ui(&mut self, name: &str) {
        let beep = name.starts_with("beep");
        let spread = if beep || name == "ui_split" { 0.0 } else { 0.03 };
        self.shot(name, if beep { 0.5 } else { 0.6 }, spread, Shot { to: Bus::Ui, ..SHOT });
    }
    pub fn count(&mut self, n: u32) {
        if (1..=5).contains(&n) {
            self.ui("beep_lo");
            self.say(&[["c1", "c2", "c3", "c4", "c5"][n as usize - 1]], How { urgent: true, ..How::default() });
        }
    }
    pub fn go(&mut self) {
        self.ui("beep_hi");
        self.say(&["go"], How { urgent: true, ..How::default() });
        self.crowd(0.6);
    }

    pub fn estimate(&mut self, t: &[&str]) -> f64 {
        self.voice.estimate(t)
    }
    pub fn say(&mut self, t: &[&str], how: How) -> Option<Said> {
        if !self.voice_on {
            return None;
        }
        let now = self.now();
        let mut out = std::mem::take(&mut self.said);
        let r = self.voice.say(now, t, how, &mut out);
        out.drain(..).for_each(|m| self.send(m));
        self.said = out;
        r
    }
    pub fn hush(&mut self) {
        let now = self.now();
        let mut out = vec![];
        self.voice.clear(now, &mut out);
        out.into_iter().for_each(|m| self.send(m));
    }

    /// Once per picture.
    pub fn update(&mut self, stage: &Stage, v: &Vehicle, view: &View, mode: Mode, dt: f64) {
        let dt = dt.clamp(0.001, 0.1);
        if !self.live {
            self.live = true;
            self.knob(P::Live, 1.0, 0.06);
        }
        let cam = view.pos.to_array().map(|x| x as f64);
        let right = view.axes.x_axis.to_array().map(|x| x as f64);
        let g = dist(cam, v.pos).max(0.5);
        let d = v.speed.abs();
        let cut = self.mode != Some(mode) || dist(cam, self.prev_cam) > 6.0 + d.max(5.0) * dt * 3.0;
        let w = preset(mode);
        if cut {
            let n = if self.mode.is_none() { 0.0 } else { 0.035 };
            for (i, k) in w.k.iter().enumerate() {
                self.to(P::OEx as usize + i, *k, n);
            }
            self.knob(P::AirLow, if w.inside > 0.0 { 2400.0 } else { 11e3 }, n);
            self.mode = Some(mode);
        }
        self.prev_cam = cam;
        if dist(v.pos, self.at) > 5.0 + d * dt * 4.0 {
            self.moved();
        }
        self.at = v.pos;
        let now = self.now();
        let ills = self.crash.frame(Ears { car: v.pos, cam, right }, v, now, dt, g);
        let lev = ills.lev;

        let e = &v.engine;
        let spin = v.wheels.iter().map(|w| w.omega.abs()).sum::<f64>() / 4.0;
        let ratio = if e.gear > 0 { self.ratios[(e.gear as usize).min(6) - 1] } else { 0.0 };
        self.send(Msg::Engine(engine::State {
            rpm: e.rpm,
            thr: e.throttle.clamp(0.0, 1.0),
            load: e.load.clamp(0.0, 1.0),
            boost: e.boost.clamp(0.0, 1.2),
            gear: e.gear as f64,
            shifting: e.shifting as u8 as f64,
            limiter: e.limiter as u8 as f64,
            als: e.als as u8 as f64,
            shaft: spin * 9.5493 * self.final_drive,
            on: if e.rpm < 250.0 { 0.0 } else { ills.on },
            idle: 1200.0,
            redline: 7500.0,
            ratio,
            ..ills
        }));

        let mut s =
            surface::State { speed: d as f32, inside: w.inside as f32, level: lev as f32, rain: if v.rain { RAIN } else { 0.0 }, wet: v.rain as u8 as f32, ..surface::State::default() };
        let (mut water, mut deep) = (false, 0.0f64);
        for q in 0..4 {
            let j = &v.wheels[q];
            let travel = (j.comp - self.comp[q]) / dt;
            self.comp[q] = j.comp;
            let limp = self.crash.wheels[q];
            let on = (j.contact && !limp.lost) as u8 as f64;
            let pool = on > 0.0 && j.pool > 0.007;
            water |= pool || on > 0.0 && j.surf == 7;
            deep = f64::max(deep, if j.surf == 7 { 0.04 } else { j.pool });
            let load = if j.load > 6.0 { j.load / 3000.0 } else { j.load };
            s.tyres[q] = surface::Tyre {
                surf: if pool { 7.0 } else { j.surf as f32 },
                mix: j.mix,
                speed: f64::max(d * on, j.omega.abs() * 0.32 * on * 0.7) as f32,
                slide: (j.slide * on) as f32,
                load: load.clamp(0.0, 2.0) as f32,
                contact: on as f32,
                travel: travel.abs().min(6.0) as f32,
                brake: f64::max(v.brake, if q > 1 { v.handbrake } else { 0.0 }).clamp(0.0, 1.0) as f32,
                flat: j.punctured as u8 as f32,
                omega: j.omega as f32,
                rub: limp.rub as f32,
                shred: limp.shred as f32,
                click: limp.click as f32,
                knock: limp.knock as f32,
            };
        }
        self.send(Msg::Tyres(s));
        for e in std::mem::take(&mut self.crash.out) {
            self.send(Msg::Crash(e));
        }
        let fx = self.fx();
        if water && !self.wet && d > 4.0 && self.ok("splash", 0.5) {
            let k = (d / 30.0).clamp(0.1, 1.0) * (0.35 + deep / 0.045).min(1.0);
            // It also thumps under the floor.
            if v.rain {
                self.shot("splash", 1.1 * k * self.fx(), 0.05, Shot { to: Bus::Inside, low: 260.0, rate: 0.6, ..SHOT });
            }
            self.hit("splash", 0.5 + 0.9 * k, Shot { low: 3200.0, ..SHOT }, 1.0, 2400.0);
        }
        self.wet = water;
        let hand = v.handbrake > 0.5;
        if hand && !self.hand && self.ok("hand", 0.25) {
            self.shot("handbrake", 0.55 * fx, 0.05, Shot { to: Bus::Inside, ..SHOT });
            self.shot("handbrake", 0.12 * fx, 0.05, Shot { low: 2500.0, ..SHOT });
        }
        self.hand = hand;

        // Where the listener is: ahead of the car or behind it, and to which side.
        let o = v.quat;
        let (n, h) = (2.0 * (o[0] * o[2] + o[3] * o[1]), 1.0 - 2.0 * (o[0] * o[0] + o[1] * o[1]));
        let (x, z) = (cam[0] - v.pos[0], cam[2] - v.pos[2]);
        let len = x.hypot(z).max(1e-9);
        let q = (x * n + z * h) / len;
        let side = (-(x * right[0] + z * right[2]) / g.max(4.0)).clamp(-1.0, 1.0) * 0.75;
        if cut {
            let old = self.tap;
            self.to(P::TapGain as usize + old * TAP, 0.0, 0.018);
            self.listener(1 - old, g, side, true, 0.02);
        } else {
            self.listener(self.tap, g, side, false, 0.045);
        }
        self.knob(P::ExLow, if q > 0.0 { 9e3 - 6200.0 * q } else { 16e3 }, 0.08);
        self.knob(P::OEx, w.k[0] * if q > 0.0 { 1.0 - 0.45 * q } else { 1.0 }, 0.08);
        self.knob(P::OBay, w.k[1] * (1.0 + 0.7 * q.max(-0.5)), 0.08);
        let trees = if self.snow { 0.25 } else { 0.8 };
        self.knob(P::Send, w.rev * 1.5 / (1.0 + g / 45.0), 0.1);
        self.knob(P::SendDelay, f64::min(2.8, g / 343.0), 0.15);
        self.knob(P::Rev, 0.3 + 0.7 * trees, 0.2);
        self.knob(P::Tunnel, 0.1 * trees, 0.12);

        self.near_t -= dt;
        if self.near_t < 0.0 {
            self.near_t = 0.25;
            let m = stage.people.iter().map(|p| (p.x - cam[0]).hypot(p.z - cam[2])).fold(1e9, f64::min);
            self.near = (1.0 - (m - 8.0) / 95.0).clamp(0.0, 1.0).powf(1.6);
        }
        let near = self.near;
        let inside = w.inside > 0.0;
        self.knob(
            P::Bed,
            w.bed * fx * if self.snow { 1.15 } else { 0.85 } * lev,
            if lev < 0.9 { 0.04 } else { 0.25 },
        );
        self.knob(P::Crowd, near * if inside { 0.16 } else { 0.42 } * fx, 0.2);
        self.knob(P::CrowdLow, 1400.0 + 7e3 * near, 0.2);
        let (a, b) = (6.0 + 5.0 * self.rand(), 5.0 + 9.0 * self.rand());
        if near > 0.35 && d > 7.0 && g < 60.0 && self.ok("cheer", a) {
            self.crowd(if inside { 0.25 } else { 0.5 });
        } else if near > 0.12 && self.ok("horn", b) {
            let pan = self.rand() * 1.6 - 0.8;
            let gain = near * 0.22 * if inside { 0.3 } else { 1.0 } * fx;
            self.shot("horn", gain, 0.09, Shot { low: 1500.0 + 3500.0 * near, to: Bus::Live, pan, ..SHOT });
        }
        self.ear = self.ear.max(self.crash.stun);
        if self.ear > 0.0 {
            self.ear = (self.ear - dt * 0.9).max(0.0);
            self.knob(P::ExPeak, 4.0 - 12.0 * self.ear, 0.03);
        }
    }

    /// Sets one of the two listeners: distance, side, and whether to jump there.
    fn listener(&mut self, t: usize, e: f64, pan: f64, cut: bool, tau: f64) {
        self.tap = t;
        let i = |p: P| p as usize + t * TAP;
        let l = (e - 7.0).max(0.0);
        let c = f64::min(2.9, e / 343.0);
        let f = 1.5 * 0.5 * 2.0 / e.max(3.0);
        let u = f64::min(2.95, c + f / 343.0 * 2.0);
        let h = if cut { 0.0 } else { 0.045 };
        for (p, v) in [(P::TapDelay, c), (P::TapGround, u)] {
            self.set[i(p)] = f64::NAN;
            self.to(i(p), v, if cut { 0.0 } else { 0.05 });
        }
        self.to(i(P::TapGain), (7.0 / e.max(7.0)).powf(0.92), tau);
        self.to(i(P::TapLow), f64::max(700.0, 19e3 / (1.0 + (l / 85.0).powf(1.15))), h);
        self.to(i(P::TapHigh), -f64::min(14.0, l * 0.05), h);
        self.to(i(P::TapPan), pan, h);
        self.to(i(P::TapReflect), 0.16 + 0.28 * f64::min(1.0, l / 20.0), h);
    }
}

const SHOT: Shot =
    Shot { tape: Tape::Sfx, at: 0.0, len: 0.0, rate: 1.0, gain: 1.0, start: 0.0, low: 0.0, pan: 0.0, to: Bus::Outside };
