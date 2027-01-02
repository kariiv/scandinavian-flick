//! A drive on tape. Physics gives the same drive again from the same input, so only what the
//! driver did is kept, with a copy of the car every four seconds or more to go back to.
use crate::render::body::Ghost;
use crate::stage::Stage;
use crate::vehicle::pose::Trail;
use crate::vehicle::{Event, EventKind, Input, Settings, Vehicle};

pub const STEP: f64 = 1.0 / 120.0;
const EVERY: usize = 480;
/// The most copies.
const MARKS: usize = 120;
/// Steps between points of the path.
pub const PATH: usize = 24;
/// Half an hour; what comes later is not on the tape.
const MOST: usize = 120 * 60 * 30;

/// One step: what the car was told.
#[derive(Clone, Copy)]
pub struct Beat {
    pub input: Input,
    pub hold: bool,
    pub lamps: bool,
}
struct Mark {
    step: usize,
    v: Vehicle,
}
/// Where the car was, for planning cameras.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: [f64; 3],
    pub speed: f64,
    pub s: f64,
}

#[derive(Default)]
pub struct Tape {
    /// What it began with, if it can be kept in a file.
    pub start: Option<crate::clip::Start>,
    pub(crate) beats: Vec<Beat>,
    pub(crate) settings: Vec<(usize, Settings)>,
    /// Put back on the road before this step, at this station.
    pub(crate) resets: Vec<(usize, f64)>,
    marks: Vec<Mark>,
    /// How often the distance between them was doubled.
    sparse: u32,
    /// Things knocked over.
    pub hits: Vec<(usize, EventKind)>,
    /// Steps at which the clock started, passed splits and stopped.
    pub go: Option<usize>,
    pub splits: Vec<usize>,
    pub path: Vec<Spot>,
    /// Landings, and harder things, for the cuts between cameras.
    pub bumps: Vec<(usize, bool)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Course;
    #[test]
    fn clock() {
        let t = Tape { go: Some(360), splits: vec![480, 600, 720, 840], ..Tape::default() };
        assert_eq!([0, 360, 480, 840, 2000].map(|s| t.clock(s).round()), [0.0, 0.0, 1.0, 4.0, 4.0]);
        assert_eq!(Tape::default().clock(50), 0.0);
    }
    #[test]
    fn long() {
        let st = Stage::build(Course::of("forest"), false, true);
        let v = Vehicle::new(crate::data::car("halden"), &st, Default::default());
        let mut t = Tape::default();
        for _ in 0..MOST + 10 {
            t.before(&v, &Input::default(), false, 0.0);
        }
        assert!(t.len() == MOST && t.marks.len() <= MARKS && t.marks[0].step == 0);
        assert!(t.marks.windows(2).all(|m| m[1].step - m[0].step == EVERY << t.sparse));
    }
}

impl Tape {
    pub fn len(&self) -> usize {
        self.beats.len()
    }
    pub fn is_empty(&self) -> bool {
        self.beats.is_empty()
    }
    /// The first step worth watching: three seconds before the start.
    pub fn from(&self) -> usize {
        self.go.map_or(0, |g| g.saturating_sub(360))
    }
    /// Long enough to be watched.
    pub fn good(&self) -> bool {
        self.go.is_some_and(|g| self.len() > g + 240)
    }
    pub fn seconds(&self) -> f64 {
        (self.len() - self.from()) as f64 * STEP
    }
    /// What the clock showed at this step; it stops at the finish.
    pub fn clock(&self, step: usize) -> f64 {
        let end = self.splits.get(3).map_or(step, |f| step.min(*f));
        self.go.map_or(0.0, |g| end.saturating_sub(g) as f64 * STEP)
    }
    /// Seconds of the replay at which the car passed the splits.
    pub fn split_times(&self) -> Vec<f64> {
        self.splits.iter().map(|s| s.saturating_sub(self.from()) as f64 * STEP).collect()
    }

    /// Before each step.
    pub fn before(&mut self, v: &Vehicle, input: &Input, lamps: bool, s: f64) {
        let n = self.len();
        if n >= MOST {
            return;
        }
        let every = EVERY << self.sparse;
        if n % every == 0 {
            self.marks.push(Mark { step: n, v: v.clone() });
            // Copies are large: in a long drive they are further apart.
            if self.marks.len() > MARKS {
                self.sparse += 1;
                self.marks.retain(|m| m.step % (every * 2) == 0);
            }
        }
        if self.settings.last().is_none_or(|l| l.1 != v.settings) {
            self.settings.push((n, v.settings));
        }
        if n % PATH == 0 {
            self.path.push(Spot { p: v.pos, speed: v.speed, s });
        }
        self.beats.push(Beat { input: *input, hold: v.hold, lamps });
    }
    /// What happened in the step.
    pub fn event(&mut self, e: &Event) {
        let n = self.len();
        if n >= MOST {
            return;
        }
        match &e.kind {
            EventKind::Hit { solid, launch, .. } => {
                if solid.is_some() && launch.is_some() {
                    self.hits.push((n - 1, e.kind.clone()));
                }
                if e.strength > 0.3 {
                    self.bumps.push((n, true));
                }
            }
            EventKind::Roll => self.bumps.push((n, true)),
            EventKind::Land { air, .. } if *air > 0.32 => self.bumps.push((n, false)),
            _ => {}
        }
    }
    /// The car is put back on the road before the next step.
    pub fn reset(&mut self, s: f64) {
        if self.len() < MOST {
            self.resets.push((self.len(), s));
        }
    }
}

/// Plays a tape.
pub struct Player {
    pub v: Vehicle,
    /// The next step.
    pub at: usize,
    pub lamps: bool,
    pub trail: Trail,
    /// Station of the car.
    pub s: f64,
    /// The car is a copy from the tape, already put back on the road if it was at this step.
    copied: bool,
}
impl Player {
    /// At the beginning.
    pub fn new(t: &Tape, stage: &Stage) -> Option<Player> {
        let v = t.marks.first()?.v.clone();
        let mut p = Player { v, at: 0, lamps: false, trail: Trail::default(), s: 0.0, copied: true };
        p.back(t, stage, t.from());
        Some(p)
    }

    /// Does the next step, telling what happens. Says whether the car was put somewhere else
    /// before it; None at the end.
    pub fn step(&mut self, t: &Tape, stage: &Stage, mut on: impl FnMut(&Vehicle, &Event)) -> Option<bool> {
        let b = t.beats.get(self.at)?;
        let mut moved = false;
        let copied = std::mem::take(&mut self.copied);
        for (_, s) in t.resets.iter().filter(|r| r.0 == self.at && !copied) {
            self.v.reset(stage, *s, 0.0);
            self.trail.snap(&self.v);
            moved = true;
        }
        let k = t.settings.partition_point(|s| s.0 <= self.at);
        self.v.settings = t.settings[k - 1].1;
        (self.v.hold, self.lamps) = (b.hold, b.lamps);
        self.v.step(stage, STEP, Some(&b.input));
        self.trail.take(&self.v);
        for e in std::mem::take(&mut self.v.events) {
            stage.knock(&e.kind);
            on(&self.v, &e);
        }
        self.at += 1;
        self.s = stage.project(self.v.pos[0], self.v.pos[2], Some(self.s)).0;
        Some(moved)
    }

    /// Goes to a step, by way of the last copy of the car before it. The stage is put as it was then.
    pub fn back(&mut self, t: &Tape, stage: &Stage, to: usize) {
        let to = to.min(t.len());
        let m = &t.marks[t.marks.partition_point(|m| m.step <= to) - 1];
        self.v = m.v.clone();
        (self.at, self.copied) = (m.step, true);
        self.s = stage.project(self.v.pos[0], self.v.pos[2], None).0;
        self.trail.snap(&self.v);
        t.stand(stage, m.step);
        while self.at < to {
            self.step(t, stage, |_, _| {});
        }
    }
}
impl Tape {
    /// Puts the things along the road as they were before a step.
    pub fn stand(&self, stage: &Stage, step: usize) {
        stage.stand();
        self.hits.iter().take_while(|h| h.0 < step).for_each(|h| stage.knock(&h.1));
    }
}

/// The best drive on a stage, as shown by the ghost: where the car was, 15 times a second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// Time at the finish.
    pub time: f64,
    pos: Vec<[f32; 3]>,
    quat: Vec<[f32; 4]>,
    steer: Vec<f32>,
}
const RATE: f64 = 15.0;
const HEAD: &[u8; 8] = b"FLICKGH1";
impl Track {
    pub fn add(&mut self, clock: f64, v: &Vehicle) {
        while self.pos.len() as f64 / RATE <= clock + 1e-6 && self.pos.len() < 30 * 60 * 15 {
            self.pos.push(v.pos.map(|x| x as f32));
            self.quat.push(v.quat.map(|x| x as f32));
            self.steer.push(((v.wheels[0].steer + v.wheels[1].steer) / 2.0) as f32);
        }
    }
    pub fn seconds(&self) -> f64 {
        (self.pos.len().max(1) - 1) as f64 / RATE
    }
    /// About where the car was at this time, quickly.
    pub fn place(&self, clock: f64) -> Option<[f32; 3]> {
        self.pos.get((clock >= 0.05).then_some((clock * RATE) as usize)?).copied()
    }
    /// Where the car was at this time; `radius` is that of its wheels.
    pub fn at(&self, clock: f64, radius: f64) -> Option<Ghost> {
        if clock < 0.05 || clock >= self.seconds() {
            return None;
        }
        let t = clock * RATE;
        let i = (t as usize).min(self.pos.len() - 2);
        let r = t - i as f64;
        let p = |k: usize| self.pos[k.min(self.pos.len() - 1)].map(|x| x as f64);
        let (a, b, c, d) = (p(i.saturating_sub(1)), p(i), p(i + 1), p(i + 2));
        let gap = |a: &[f64; 3], b: &[f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        // Put back on the road: no line between the two places.
        let far = gap(&b, &c) > 8.0;
        let near = gap(&a, &b) < 8.0 && gap(&c, &d) < 8.0;
        let pos = std::array::from_fn(|k| {
            let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
            if far {
                b
            } else if near {
                0.5 * (2.0 * b + (c - a) * r + (2.0 * a - 5.0 * b + 4.0 * c - d) * r * r + (3.0 * b - a - 3.0 * c + d) * r * r * r)
            } else {
                b + (c - b) * r
            }
        });
        let r = if far { 0.0 } else { r };
        let (x, y) = (self.quat[i], self.quat[i + 1]);
        let side = if x.iter().zip(&y).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        let q: [f64; 4] = std::array::from_fn(|k| x[k] as f64 * (1.0 - r) + (y[k] * side) as f64 * r);
        let len = q.iter().map(|q| q * q).sum::<f64>().sqrt().max(1e-9);
        let rolled: f64 = (0..i).map(|k| gap(&p(k), &p(k + 1))).filter(|g| *g < 8.0).sum::<f64>() + gap(&b, &c) * r;
        Some(Ghost {
            id: 0,
            pos,
            quat: q.map(|q| q / len),
            steer: self.steer[i] as f64 * (1.0 - r) + self.steer[i + 1] as f64 * r,
            spin: (rolled / radius) % std::f64::consts::TAU,
            strength: 1.0,
            tint: crate::render::body::PALE,
        })
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut o = HEAD.to_vec();
        o.extend(self.time.to_le_bytes());
        for i in 0..self.pos.len() {
            let row = self.pos[i].iter().chain(&self.quat[i]).chain(std::iter::once(&self.steer[i]));
            row.for_each(|v| o.extend(v.to_le_bytes()));
        }
        o
    }
    pub fn read(b: &[u8]) -> Option<Track> {
        let b = b.strip_prefix(HEAD)?;
        let (time, rows) = b.split_at_checked(8)?;
        let mut t = Track { time: f64::from_le_bytes(time.try_into().ok()?), ..Track::default() };
        if rows.len() % 32 != 0 || rows.len() < 64 {
            return None;
        }
        for r in rows.chunks_exact(32) {
            let v: [f32; 8] = std::array::from_fn(|i| f32::from_le_bytes(r[i * 4..i * 4 + 4].try_into().unwrap()));
            if v.iter().any(|v| !v.is_finite()) {
                return None;
            }
            t.pos.push([v[0], v[1], v[2]]);
            t.quat.push([v[3], v[4], v[5], v[6]]);
            t.steer.push(v[7]);
        }
        Some(t)
    }
}
