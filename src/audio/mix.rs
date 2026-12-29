//! The mixing desk. Runs on the sound card's thread, fed by messages from the game.
use super::crash::{self, Crash};
use super::engine::{self, Engine};
use super::files::{Files, RATE};
use super::master::Master;
use super::surface::{self, Surface};
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

pub const N: usize = 128;
type Pair = [[f32; N]; 2];
const QUIET: Pair = [[0.0; N]; 2];

/// The knobs. Names: `O` outside the car, `I` inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum P {
    Out, Voice, Ui, Music, Duck, Live, Ex, Bay, Gear, Fx,
    OEx, OBay, OGear, OTy, IEx, IBay, IGear, IFloor, ITy, IAir, ShotIn, ShotOut,
    ExLow, ExPeak, AirLow, Send, SendDelay, Rev, Tunnel, Bed, Crowd, CrowdLow,
    /// First listener; the second follows. They swap when the camera jumps.
    TapDelay, TapGround, TapGain, TapLow, TapHigh, TapPan, TapReflect,
    Tap2Delay, Tap2Ground, Tap2Gain, Tap2Low, Tap2High, Tap2Pan, Tap2Reflect,
}
pub const KNOBS: usize = P::Tap2Reflect as usize + 1;
pub const TAP: usize = P::Tap2Delay as usize - P::TapDelay as usize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bus {
    Outside,
    Inside,
    Live,
    Ui,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tape {
    Sfx,
    Voice,
    Crew,
}
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub tape: Tape,
    /// Seconds.
    pub at: f64,
    pub len: f64,
    pub rate: f64,
    pub gain: f32,
    /// Seconds from now, or for speech the time on the mixer's clock.
    pub start: f64,
    /// 0 for none.
    pub low: f64,
    pub pan: f64,
    pub to: Bus,
}
#[derive(Clone, Debug)]
pub enum Msg {
    /// Turn a knob: value, and seconds to get about two thirds there.
    To(usize, f64, f64),
    Engine(engine::State),
    Bang(f64),
    Tyres(surface::State),
    Crash(crash::Event),
    CrashReset,
    Shot(Shot),
    /// Speech that has not begun is dropped; what is being said fades.
    Hush,
    /// Lower everything else between these times.
    Duck(f64, f64),
    /// Repeat this loop in place of another of the same group: number, level, seconds.
    Loop(Group, Option<usize>, f64, f64),
    /// Silence everything but the interface and the music.
    Still(bool),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    Bed,
    Crowd,
    Music,
}

#[derive(Clone, Copy)]
struct Knob {
    v: f64,
    /// At the start of this block.
    from: f64,
    to: f64,
    tau: f64,
}
impl Knob {
    fn new(v: f64) -> Knob {
        Knob { v, from: v, to: v, tau: 0.0 }
    }
    fn step(&mut self, t: f64) {
        self.from = self.v;
        if self.tau <= 0.0 {
            self.v = self.to;
            self.from = self.to;
        } else {
            self.v += (self.to - self.v) * (1.0 - (-t / self.tau).exp());
        }
    }
    #[inline]
    fn at(&self, i: usize) -> f64 {
        self.from + (self.v - self.from) * ((i + 1) as f64 / N as f64)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Low,
    High,
    Band,
    Peak,
    Shelf,
}
/// A second-order filter with the browser's definitions.
#[derive(Clone)]
struct Filter {
    kind: Kind,
    sr: f64,
    q: f64,
    set: (f64, f64),
    k: [f64; 5],
    s: [[f64; 2]; 2],
}
impl Filter {
    fn new(sr: f64, kind: Kind, f: f64, q: f64, gain: f64) -> Filter {
        let mut x = Filter { kind, sr, q, set: (-1.0, 0.0), k: [0.0; 5], s: [[0.0; 2]; 2] };
        x.tune(f, gain);
        x
    }
    fn tune(&mut self, f: f64, gain: f64) {
        if self.set == (f, gain) {
            return;
        }
        self.set = (f, gain);
        let w = 2.0 * PI * f.clamp(1.0, self.sr * 0.4999) / self.sr;
        let (s, c) = w.sin_cos();
        let a = 10f64.powf(gain / 40.0);
        let (b, d) = match self.kind {
            Kind::Low | Kind::High => {
                let al = s / (2.0 * 10f64.powf(self.q / 20.0));
                let b = if self.kind == Kind::Low {
                    [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0]
                } else {
                    [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0]
                };
                (b, [1.0 + al, -2.0 * c, 1.0 - al])
            }
            Kind::Band => {
                let al = s / (2.0 * self.q);
                ([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al])
            }
            Kind::Peak => {
                let al = s / (2.0 * self.q);
                ([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a])
            }
            Kind::Shelf => {
                let r = 2.0 * a.sqrt() * s / 2.0 * 2f64.sqrt();
                (
                    [
                        a * (a + 1.0 + (a - 1.0) * c + r),
                        -2.0 * a * (a - 1.0 + (a + 1.0) * c),
                        a * (a + 1.0 + (a - 1.0) * c - r),
                    ],
                    [a + 1.0 - (a - 1.0) * c + r, 2.0 * (a - 1.0 - (a + 1.0) * c), a + 1.0 - (a - 1.0) * c - r],
                )
            }
        };
        self.k = [b[0] / d[0], b[1] / d[0], b[2] / d[0], d[1] / d[0], d[2] / d[0]];
    }
    fn run(&mut self, c: usize, x: &mut [f32; N]) {
        let (k, s) = (&self.k, &mut self.s[c]);
        for v in x {
            let i = *v as f64;
            let y = k[0] * i + s[0];
            s[0] = k[1] * i - k[3] * y + s[1];
            s[1] = k[2] * i - k[4] * y;
            *v = y as f32;
        }
    }
    fn both(&mut self, x: &mut Pair) {
        self.run(0, &mut x[0]);
        self.run(1, &mut x[1]);
    }
}

/// Up to three seconds of the past.
struct Delay {
    b: [Vec<f32>; 2],
    i: usize,
}
impl Delay {
    fn new(sr: f64) -> Delay {
        let n = (sr * 3.0) as usize + N + 2;
        Delay { b: [vec![0.0; n], vec![0.0; n]], i: 0 }
    }
    fn write(&mut self, x: &Pair) {
        let n = self.b[0].len();
        for c in 0..2 {
            for (k, v) in x[c].iter().enumerate() {
                self.b[c][(self.i + k) % n] = *v;
            }
        }
        self.i = (self.i + N) % n;
    }
    /// Reads the block just written, later by `d` seconds.
    fn read(&self, d: &Knob, sr: f64) -> Pair {
        let n = self.b[0].len();
        let mut o = QUIET;
        for k in 0..N {
            let back = (N - k) as f64 + (d.at(k) * sr).clamp(0.0, (n - N - 2) as f64);
            let p = self.i as f64 + n as f64 * 2.0 - back;
            let f = (p - p.floor()) as f32;
            let i = p as usize % n;
            let j = if f > 0.0 { (i + 1) % n } else { i };
            for c in 0..2 {
                o[c][k] = self.b[c][i] + (self.b[c][j] - self.b[c][i]) * f;
            }
        }
        o
    }
}

/// Convolution with a recorded or computed echo, in equal parts.
struct Echo {
    block: usize,
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    ir: [Vec<Vec<Complex32>>; 2],
    past: [Vec<Vec<Complex32>>; 2],
    head: usize,
    x: [Vec<f32>; 2],
    y: [Vec<f32>; 2],
    fill: usize,
    time: Vec<f32>,
    sum: Vec<Complex32>,
    work: Vec<Complex32>,
}
impl Echo {
    /// Large blocks cost less but answer one block late; the start of the echo,
    /// which must be silent for that long, is cut to make up for it.
    fn new(ir: &[Vec<f32>; 2], sr: f64, block: usize) -> Echo {
        let late = if block > N { block } else { 0 };
        debug_assert!(ir.iter().all(|c| c[..late].iter().all(|v| *v == 0.0)));
        // The browser evens out the loudness of echoes like this.
        let n = ir[0].len();
        let power = (ir.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / (2 * n) as f64).sqrt();
        let scale = (0.00125 * 44100.0 / sr / power.max(0.000125)) as f32;
        let mut pl = RealFftPlanner::<f32>::new();
        let (fwd, inv) = (pl.plan_fft_forward(block * 2), pl.plan_fft_inverse(block * 2));
        let mut time = fwd.make_input_vec();
        let work = vec![Complex32::ZERO; fwd.get_scratch_len().max(inv.get_scratch_len())];
        let part = |c: &Vec<f32>, time: &mut Vec<f32>| {
            c[late..]
                .chunks(block)
                .map(|p| {
                    time.fill(0.0);
                    for (t, v) in time.iter_mut().zip(p) {
                        *t = v * scale / (block * 2) as f32;
                    }
                    let mut o = fwd.make_output_vec();
                    fwd.process(time, &mut o).unwrap();
                    o
                })
                .collect::<Vec<_>>()
        };
        let ir = [part(&ir[0], &mut time), part(&ir[1], &mut time)];
        let past = std::array::from_fn(|c| vec![fwd.make_output_vec(); ir[c].len()]);
        let sum = fwd.make_output_vec();
        let b = || [vec![0.0; block * 2], vec![0.0; block * 2]];
        Echo { block, fwd, inv, ir, past, head: 0, x: b(), y: b(), fill: 0, time, sum, work }
    }
    fn run(&mut self, x: &Pair) -> Pair {
        let b = self.block;
        let mut o = QUIET;
        let f = self.fill;
        for c in 0..2 {
            self.x[c][b + f..b + f + N].copy_from_slice(&x[c]);
            if b > N {
                o[c].copy_from_slice(&self.y[c][f..f + N]);
            }
        }
        self.fill += N;
        if self.fill < b {
            return o;
        }
        self.fill = 0;
        let parts = self.ir[0].len();
        self.head = (self.head + parts - 1) % parts;
        for c in 0..2 {
            self.time.copy_from_slice(&self.x[c]);
            self.x[c].copy_within(b.., 0);
            let slot = &mut self.past[c][self.head];
            let _ = self.fwd.process_with_scratch(&mut self.time, slot, &mut self.work);
            self.sum.fill(Complex32::ZERO);
            for (p, h) in self.ir[c].iter().enumerate() {
                let x = &self.past[c][(self.head + p) % parts];
                for ((s, a), b) in self.sum.iter_mut().zip(x).zip(h) {
                    s.re += a.re * b.re - a.im * b.im;
                    s.im += a.re * b.im + a.im * b.re;
                }
            }
            (self.sum[0].im, self.sum[b].im) = (0.0, 0.0);
            let _ = self.inv.process_with_scratch(&mut self.sum, &mut self.time, &mut self.work);
            self.y[c][..b].copy_from_slice(&self.time[b..]);
            if b == N {
                o[c].copy_from_slice(&self.y[c][..N]);
            }
        }
        o
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Forest,
    Mountain,
    Tunnel,
    Cabin,
}
/// Makes up an echo out of fading noise.
fn echo(p: Place, sr: f64) -> [Vec<f32>; 2] {
    let (n, letters) = match p {
        Place::Forest => ([1.3, 0.62, 2600.0, 0.022, 5200.0], 6),
        Place::Mountain => ([2.7, 1.6, 1700.0, 0.05, 3800.0], 8),
        Place::Tunnel => ([0.8, 0.65, 3800.0, 0.004, 7000.0], 6),
        Place::Cabin => ([0.09, 0.035, 2600.0, 8e-4, 5200.0], 5),
    };
    let len = (n[0] * sr).ceil() as usize;
    let mut seed: i32 = 1234567 + letters * 991;
    let mut l = || super::dsp::noise(&mut seed) as u32 as f64 / 2147483648.0 - 1.0;
    std::array::from_fn(|side| {
        let mut c = vec![0f32; len];
        let first = (n[3] * sr) as usize;
        let (mut f, mut u) = (0.0, 0.0);
        for m in first..len {
            let d = (m - first) as f64 / sr;
            let v = 1.0 - (-6.2832 * (n[2] + (n[4] - n[2]) * (-d / (n[1] * 0.35)).exp()) / sr).exp();
            let mut x = l();
            if p == Place::Forest && l().abs() >= 0.1 + 0.9 * f64::min(1.0, d / 0.28) {
                x *= 0.12;
            }
            f += (x - f) * v;
            u += (f - u) * 0.004;
            c[m] = ((f - u)
                * (-6.9 * d / (n[1] * 1.35)).exp()
                * f64::min(1.0, d / if p == Place::Mountain { 0.12 } else { 0.004 })
                * f64::min(1.0, (len - m) as f64 / (sr * 0.02))) as f32;
        }
        if p == Place::Mountain {
            for (m, d) in [(0.34, 0.9), (0.61, 0.7), (0.97, 0.55), (1.42, 0.4)] {
                let v = ((m + side as f64 * 0.021) * sr) as usize;
                let mut x = 0.0;
                for b in 0..((sr * 0.05).ceil() as usize).min(len - v) {
                    x += (l() - x) * 0.12;
                    c[v + b] += (x * d * 2.2 * (-(b as f64) / (sr * 0.014)).exp()) as f32;
                }
            }
        }
        if p == Place::Forest {
            for _ in 0..14 {
                let d = ((0.018 + 0.3 * l().abs().powf(1.4)) * sr) as usize;
                let mut v = 0.0;
                for x in 0..160 {
                    v += (l() - v) * 0.3;
                    c[d + x] += (v * 0.9 * (-(x as f64) / 40.0).exp() * (-(d as f64) / sr * 4.0).exp()) as f32;
                }
            }
        }
        let g = 1.0 / c.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt();
        c.iter_mut().for_each(|v| *v = (*v as f64 * g) as f32);
        if p == Place::Cabin {
            c[0] += 0.2;
        }
        c
    })
}

/// Equal-power balance of a stereo sound.
fn pan(x: &mut Pair, p: impl Fn(usize) -> f64) {
    for i in 0..N {
        let p = p(i).clamp(-1.0, 1.0);
        let a = (if p <= 0.0 { p + 1.0 } else { p }) * PI / 2.0;
        let (s, c) = (a.sin() as f32, a.cos() as f32);
        let (l, r) = (x[0][i], x[1][i]);
        (x[0][i], x[1][i]) = if p <= 0.0 { (l + r * c, r * s) } else { (l * c, r + l * s) };
    }
}
fn add(to: &mut Pair, x: &Pair, g: impl Fn(usize) -> f64) {
    for i in 0..N {
        let g = g(i) as f32;
        to[0][i] += x[0][i] * g;
        to[1][i] += x[1][i] * g;
    }
}
fn add_mono(to: &mut Pair, x: &[f32; N], g: impl Fn(usize) -> f64) {
    for i in 0..N {
        let v = x[i] * g(i) as f32;
        to[0][i] += v;
        to[1][i] += v;
    }
}

struct Playing {
    shot: Shot,
    /// Position on the tape in samples, and its end.
    pos: f64,
    end: f64,
    /// Samples until it starts.
    wait: f64,
    low: Option<Filter>,
    /// Speech being cut off: level and change per sample.
    fade: Option<(f32, f32)>,
}
struct Looping {
    group: Group,
    n: usize,
    pos: f64,
    gain: Knob,
    stop: bool,
}
struct Tap {
    refl: Filter,
    low: Filter,
    high: Filter,
}

pub struct Mixer {
    sr: f64,
    rx: Receiver<Msg>,
    files: Arc<Files>,
    clock: Arc<AtomicU64>,
    frames: u64,
    k: [Knob; KNOBS],
    engine: Engine,
    surface: Surface,
    crash: Crash,
    master: Master,
    ex_peak: Filter,
    ex_low: Filter,
    bay_low: Filter,
    gear_high: Filter,
    i_ex: [Filter; 4],
    i_ex2: Filter,
    i_bay: [Filter; 3],
    i_gear: [Filter; 2],
    i_ty: Filter,
    air_low: Filter,
    crowd_low: Filter,
    send_high: Filter,
    taps: [Tap; 2],
    delay: Delay,
    send: Delay,
    place: Echo,
    tunnel: Echo,
    cabin: Echo,
    shots: Vec<Playing>,
    loops: Vec<Looping>,
    ducks: Vec<(f64, f64)>,
    still: bool,
}

impl Mixer {
    pub fn new(sr: f64, car: &str, snow: bool, files: Arc<Files>, rx: Receiver<Msg>, clock: Arc<AtomicU64>) -> Mixer {
        use Kind::*;
        let f = |k, hz, q, g| Filter::new(sr, k, hz, q, g);
        let mut crash = Crash::new(sr);
        crash.load(files.takes(sr));
        let mut k = [Knob::new(0.0); KNOBS];
        for (p, v) in [
            (P::Duck, 1.0), (P::ExLow, 15000.0), (P::ExPeak, 2.5), (P::AirLow, 9000.0), (P::CrowdLow, 6000.0),
            (P::TapLow, 18000.0), (P::Tap2Low, 18000.0), (P::TapReflect, 0.38), (P::Tap2Reflect, 0.38),
        ] {
            k[p as usize] = Knob::new(v);
        }
        Mixer {
            still: false,
            sr,
            rx,
            clock,
            frames: 0,
            k,
            engine: Engine::new(sr, car),
            surface: Surface::new(sr),
            crash,
            master: Master::new(sr),
            ex_peak: f(Peak, 2400.0, 0.6, 2.5),
            ex_low: f(Low, 15000.0, 0.5, 0.0),
            bay_low: f(Low, 9000.0, 0.5, 0.0),
            gear_high: f(High, 250.0, 0.707, 0.0),
            i_ex: [f(Low, 520.0, 0.6, 0.0), f(Peak, 92.0, 1.1, 5.0), f(Peak, 178.0, 1.4, 4.0), f(Peak, 1150.0, 0.8, -3.0)],
            i_ex2: f(Band, 1500.0, 0.45, 0.0),
            i_bay: [f(High, 90.0, 0.707, 0.0), f(Peak, 420.0, 1.0, 3.0), f(Low, 3600.0, 0.5, 0.0)],
            i_gear: [f(High, 220.0, 0.707, 0.0), f(Low, 6500.0, 0.5, 0.0)],
            i_ty: f(Low, 1300.0, 0.5, 0.0),
            air_low: f(Low, 9000.0, 0.5, 0.0),
            crowd_low: f(Low, 6000.0, 0.5, 0.0),
            send_high: f(High, 160.0, 0.707, 0.0),
            taps: std::array::from_fn(|_| Tap {
                refl: f(Low, 2200.0, 0.5, 0.0),
                low: f(Low, 18000.0, 0.5, 0.0),
                high: f(Shelf, 4500.0, 0.7, 0.0),
            }),
            delay: Delay::new(sr),
            send: Delay::new(sr),
            place: Echo::new(&echo(if snow { Place::Mountain } else { Place::Forest }, sr), sr, 512),
            tunnel: Echo::new(&echo(Place::Tunnel, sr), sr, N),
            cabin: Echo::new(&echo(Place::Cabin, sr), sr, N),
            shots: Vec::with_capacity(64),
            loops: Vec::with_capacity(8),
            ducks: Vec::with_capacity(16),
            files,
        }
    }

    fn message(&mut self, m: Msg) {
        match m {
            Msg::To(i, v, tau) => {
                (self.k[i].to, self.k[i].tau) = (v, tau);
            }
            Msg::Engine(s) => self.engine.set(&s),
            Msg::Bang(b) => self.engine.bang(b),
            Msg::Tyres(s) => self.surface.set(&s),
            Msg::Crash(e) => self.crash.event(&e),
            Msg::CrashReset => self.crash.reset(),
            Msg::Shot(s) => {
                let now = self.frames as f64;
                let wait = if s.tape == Tape::Sfx { s.start * self.sr } else { s.start * self.sr - now };
                let low = (s.low > 0.0).then(|| Filter::new(self.sr, Kind::Low, s.low, 0.6, 0.0));
                let pos = s.at * RATE;
                let end = (s.at + s.len) * RATE;
                self.shots.push(Playing { shot: s, pos, end, wait: wait.max(0.0), low, fade: None });
            }
            Msg::Hush => {
                self.ducks.clear();
                let step = -1.0 / (0.04 * self.sr) as f32;
                self.shots.retain_mut(|p| {
                    if p.shot.tape == Tape::Sfx {
                        return true;
                    }
                    p.fade.get_or_insert((1.0, step));
                    p.wait <= 0.0
                });
            }
            Msg::Still(on) => self.still = on,
            Msg::Duck(a, b) => self.ducks.push((a, b)),
            Msg::Loop(group, n, gain, tau) => {
                for l in self.loops.iter_mut().filter(|l| l.group == group) {
                    (l.gain.to, l.gain.tau, l.stop) = (0.0, tau, true);
                }
                if let Some(n) = n {
                    let mut g = Knob::new(0.0);
                    (g.to, g.tau) = (gain, tau);
                    self.loops.push(Looping { group, n, pos: self.files.loops[n].2[0], gain: g, stop: false });
                }
            }
        }
    }

    /// The next 128 samples, left and right.
    pub fn block(&mut self) -> Pair {
        while let Ok(m) = self.rx.try_recv() {
            self.message(m);
        }
        let sr = self.sr;
        let t = N as f64 / sr;
        let now = self.frames as f64 / sr;
        self.ducks.retain(|d| d.1.max(d.0 + 0.1) > now);
        let duck = self.ducks.iter().any(|d| now >= d.0 - 0.05);
        let d = &mut self.k[P::Duck as usize];
        (d.to, d.tau) = if self.still {
            (0.0, 0.06)
        } else if duck { (10f64.powf(-4.2 / 20.0), 0.045) } else { (1.0, 0.16) };
        self.k.iter_mut().for_each(|k| k.step(t));
        let k = self.k;
        let g = |p: P| move |i: usize| k[p as usize].at(i);
        let gg = |p: P, q: P| move |i: usize| k[p as usize].at(i) * k[q as usize].at(i);
        let v = |p: P| k[p as usize].v;

        let (mut ex, mut bay, mut gear) = ([0f32; N], [0f32; N], [0f32; N]);
        self.engine.process(&mut ex, &mut bay, &mut gear);
        let mut s = [[0f32; N]; 6];
        self.surface.process(&mut s.each_mut().map(|c| &mut c[..]));
        let [t0, t1, f0, f1, a0, a1] = s;
        let (tyres, floor, mut air): (Pair, Pair, Pair) = ([t0, t1], [f0, f1], [a0, a1]);
        let mut c = [[0f32; N]; 4];
        self.crash.process(&mut c.each_mut().map(|c| &mut c[..]));
        let (crash_out, crash_in): (Pair, Pair) = ([c[0], c[1]], [c[2], c[3]]);

        let (mut outside, mut inside, mut live, mut sum) = (QUIET, QUIET, QUIET, QUIET);
        let (mut shot_out, mut shot_in) = (QUIET, QUIET);
        let files = &self.files;
        self.shots.retain_mut(|p| {
            if p.wait >= N as f64 {
                p.wait -= N as f64;
                return true;
            }
            let from = p.wait as usize;
            p.wait = 0.0;
            let tape = match p.shot.tape {
                Tape::Sfx => &files.sfx,
                Tape::Voice => &files.voice,
                Tape::Crew => &files.crew,
            };
            let step = p.shot.rate * RATE / sr;
            let mut b = [0f32; N];
            let mut on = true;
            for v in &mut b[from..] {
                if p.pos >= p.end {
                    on = false;
                    break;
                }
                *v = tape.at(0, p.pos) * p.shot.gain;
                if let Some((g, d)) = &mut p.fade {
                    *v *= *g;
                    *g += *d;
                    if *g <= 0.0 {
                        on = false;
                        break;
                    }
                }
                p.pos += step;
            }
            if let Some(f) = &mut p.low {
                f.run(0, &mut b);
            }
            // One channel to two: full level in the middle unless it is panned.
            let (l, r) = if p.shot.pan == 0.0 {
                (1.0, 1.0)
            } else {
                let a = (p.shot.pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
                (a.cos() as f32, a.sin() as f32)
            };
            let to = match (p.shot.tape, p.shot.to) {
                (Tape::Sfx, Bus::Outside) => &mut shot_out,
                (Tape::Sfx, Bus::Inside) => &mut shot_in,
                (Tape::Sfx, Bus::Live) => &mut live,
                _ => &mut sum,
            };
            let bus = if p.shot.tape != Tape::Sfx { P::Voice } else { P::Ui };
            for i in 0..N {
                let g = if p.shot.tape != Tape::Sfx || p.shot.to == Bus::Ui { k[bus as usize].at(i) as f32 } else { 1.0 };
                to[0][i] += b[i] * l * g;
                to[1][i] += b[i] * r * g;
            }
            on
        });
        let mut crowd = QUIET;
        self.loops.retain_mut(|l| {
            l.gain.step(t);
            let (_, tape, [a, b]) = &files.loops[l.n];
            let (to, p) = match l.group {
                Group::Bed => (&mut live, Some(P::Bed)),
                Group::Crowd => (&mut crowd, None),
                Group::Music => (&mut sum, Some(P::Music)),
            };
            for i in 0..N {
                let g = (l.gain.at(i) * p.map_or(1.0, |p| k[p as usize].at(i))) as f32;
                to[0][i] += tape.at(0, l.pos) * g;
                to[1][i] += tape.at(1, l.pos) * g;
                l.pos += RATE / sr;
                if l.pos >= *b {
                    l.pos -= b - a;
                }
            }
            !l.stop || l.gain.v > 1e-4
        });
        self.crowd_low.tune(v(P::CrowdLow), 0.0);
        self.crowd_low.both(&mut crowd);
        add(&mut live, &crowd, g(P::Crowd));

        // Outside the car.
        add(&mut shot_out, &crash_out, g(P::Fx));
        add(&mut outside, &shot_out, g(P::ShotOut));
        add(&mut outside, &tyres, gg(P::Fx, P::OTy));
        let mut x = ex;
        self.ex_peak.tune(2400.0, v(P::ExPeak));
        self.ex_low.tune(v(P::ExLow), 0.0);
        self.ex_peak.run(0, &mut x);
        self.ex_low.run(0, &mut x);
        add_mono(&mut outside, &x, gg(P::Ex, P::OEx));
        x = bay;
        self.bay_low.run(0, &mut x);
        add_mono(&mut outside, &x, gg(P::Bay, P::OBay));
        x = gear;
        self.gear_high.run(0, &mut x);
        add_mono(&mut outside, &x, gg(P::Gear, P::OGear));

        // Inside it.
        add(&mut shot_in, &crash_in, g(P::Fx));
        add(&mut inside, &shot_in, g(P::ShotIn));
        add(&mut inside, &floor, gg(P::Fx, P::IFloor));
        let mut y = tyres;
        self.i_ty.both(&mut y);
        add(&mut inside, &y, gg(P::Fx, P::ITy));
        x = ex;
        self.i_ex.iter_mut().for_each(|f| f.run(0, &mut x));
        add_mono(&mut inside, &x, gg(P::Ex, P::IEx));
        x = ex;
        self.i_ex2.run(0, &mut x);
        add_mono(&mut inside, &x, move |i| k[P::Ex as usize].at(i) * k[P::IEx as usize].at(i) * 0.16);
        x = bay;
        self.i_bay.iter_mut().for_each(|f| f.run(0, &mut x));
        add_mono(&mut inside, &x, gg(P::Bay, P::IBay));
        x = gear;
        self.i_gear.iter_mut().for_each(|f| f.run(0, &mut x));
        add_mono(&mut inside, &x, gg(P::Gear, P::IGear));
        add(&mut live, &inside, |_| 0.86);
        add(&mut live, &self.cabin.run(&inside), |_| 0.42);
        self.air_low.tune(v(P::AirLow), 0.0);
        self.air_low.both(&mut air);
        add(&mut live, &air, gg(P::Fx, P::IAir));

        // The way to the listener: distance, the ground's reflection, echoes.
        self.delay.write(&outside);
        for (n, t) in self.taps.iter_mut().enumerate() {
            let q = |p: P| &k[p as usize + n * TAP];
            let gain = *q(P::TapGain);
            let mut x = self.delay.read(q(P::TapDelay), sr);
            let mut r = self.delay.read(q(P::TapGround), sr);
            t.refl.both(&mut r);
            let refl = *q(P::TapReflect);
            add(&mut x, &r, |i| refl.at(i));
            t.low.tune(q(P::TapLow).v, 0.0);
            t.high.tune(4500.0, q(P::TapHigh).v);
            t.low.both(&mut x);
            t.high.both(&mut x);
            if gain.v < 1e-6 && gain.from < 1e-6 {
                continue;
            }
            x.iter_mut().for_each(|c| c.iter_mut().enumerate().for_each(|(i, v)| *v *= gain.at(i) as f32));
            let p = *q(P::TapPan);
            pan(&mut x, |i| p.at(i));
            add(&mut live, &x, |_| 1.0);
        }
        let mut sent = QUIET;
        add(&mut sent, &outside, g(P::Send));
        self.send.write(&sent);
        let sent = self.send.read(&k[P::SendDelay as usize], sr);
        add(&mut live, &self.tunnel.run(&sent), g(P::Tunnel));
        let mut far = sent;
        self.send_high.both(&mut far);
        for i in 0..N {
            let g = k[P::Rev as usize].at(i) as f32;
            (far[0][i], far[1][i]) = (far[0][i] * g, far[1][i] * g);
        }
        add(&mut live, &self.place.run(&far), |_| 0.95);

        add(&mut sum, &live, gg(P::Live, P::Duck));
        let [l, r] = &mut sum;
        self.master.process(l, r);
        for i in 0..N {
            let g = k[P::Out as usize].at(i) as f32;
            (l[i], r[i]) = (l[i] * g, r[i] * g);
        }
        self.frames += N as u64;
        self.clock.store(self.frames, Ordering::Relaxed);
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blockwise echo against the plain definition of convolution.
    #[test]
    fn echo_is_convolution() {
        for block in [128, 512] {
            let mut seed = 77;
            let mut ir: [Vec<f32>; 2] =
                std::array::from_fn(|_| (0..1500).map(|_| super::super::dsp::both(&mut seed) as f32).collect());
            if block > N {
                ir.iter_mut().for_each(|c| c[..block].fill(0.0));
            }
            let x: Vec<f32> = (0..N * 20).map(|_| super::super::dsp::both(&mut seed) as f32).collect();
            let mut e = Echo::new(&ir, 44100.0, block);
            let p = (ir.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / 3000.0).sqrt();
            for b in 0..20 {
                let i: [f32; N] = x[b * N..][..N].try_into().unwrap();
                let o = e.run(&[i, i]);
                for s in 0..N {
                    let t = b * N + s;
                    let want: f64 = (0..=t.min(1499)).map(|j| ir[1][j] as f64 * x[t - j] as f64).sum::<f64>() * 0.00125 / p;
                    assert!((o[1][s] as f64 - want).abs() < 1e-5, "block {block}, sample {t}: {} and {want}", o[1][s]);
                }
            }
        }
    }

    /// Gain of a filter at one frequency, measured with a sine.
    fn gain(f: &mut Filter, hz: f64) -> f64 {
        let mut peak = 0f32;
        for b in 0..400 {
            let mut x: [f32; N] = std::array::from_fn(|i| (2.0 * PI * hz * (b * N + i) as f64 / 48000.0).sin() as f32);
            f.run(0, &mut x);
            if b > 300 {
                peak = x.iter().fold(peak, |p, v| p.max(v.abs()));
            }
        }
        20.0 * (peak as f64).log10()
    }
    #[test]
    fn filters() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.1, "{a} dB, not {b}");
        near(gain(&mut Filter::new(48000.0, Kind::Low, 1000.0, 0.5, 0.0), 1000.0), 0.5);
        near(gain(&mut Filter::new(48000.0, Kind::High, 1000.0, 0.707, 0.0), 1000.0), 0.707);
        near(gain(&mut Filter::new(48000.0, Kind::Peak, 1000.0, 1.0, 5.0), 1000.0), 5.0);
        near(gain(&mut Filter::new(48000.0, Kind::Shelf, 1000.0, 0.7, -9.0), 15000.0), -9.0);
        near(gain(&mut Filter::new(48000.0, Kind::Shelf, 1000.0, 0.7, -9.0), 30.0), 0.0);
        near(gain(&mut Filter::new(48000.0, Kind::Band, 1000.0, 0.45, 0.0), 1000.0), 0.0);
    }
    #[test]
    fn delays() {
        let mut d = Delay::new(48000.0);
        let mut k = Knob::new(300.5 / 48000.0);
        k.step(1.0);
        for b in 0..2000usize {
            let x: [f32; N] = std::array::from_fn(|i| ((b * N + i) % 1000) as f32);
            d.write(&[x, x]);
            let o = d.read(&k, 48000.0);
            for i in 0..N {
                let t = b * N + i;
                if t > 400 && (t - 301) % 1000 != 999 {
                    let want = ((t - 301) % 1000) as f32 + 0.5;
                    assert!((o[0][i] - want).abs() < 0.01, "{t}: {} and {want}", o[0][i]);
                }
            }
        }
    }
}
