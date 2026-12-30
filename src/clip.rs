//! A drive in a file. It holds how the car stood at the start and what the driver did; opening it
//! drives the same again. The car's place is noted once a second, which tells whether it still is
//! the same drive in another version of the game.
use crate::data::{car, TYRES};
use crate::livery::Look;
use crate::render::body::pod;
use crate::service::Tune;
use crate::stage::Stage;
use crate::store::Plan;
use crate::tape::{Beat, Tape, STEP};
use crate::vehicle::wreck::Wreck;
use crate::vehicle::{Event, EventKind, Input, Settings, Vehicle};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const HEAD: &[u8; 8] = b"FLICKRP1";
/// The longest description, and the most steps, that are believed.
const MOST: usize = 64 << 20;
const STEPS: usize = 120 * 60 * 31;
/// Steps between the places noted.
const EVERY: usize = 120;
/// Metres it may be off them.
const NEAR: f64 = 0.02;

/// All that a drive begins with.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Start {
    pub plan: Plan,
    pub settings: Settings,
    /// Station.
    pub s: f64,
    /// Damage from earlier stages, and what was repaired.
    pub wreck: Option<Wreck>,
    pub fixed: Vec<String>,
    pub tune: Tune,
}
impl Start {
    /// A new car, standing there.
    pub fn car(&self, stage: &Stage) -> Vehicle {
        let c = car(&self.plan.car);
        let mut v = Vehicle::new(c, stage, self.settings);
        v.fit_skin(if pod(&c.id, self.plan.sun().dark()) { &[] } else { &["lamp_pod"] });
        v.set_tyre(&TYRES[&self.plan.tyre].on(&self.plan.light));
        v.set_wreck(self.wreck.as_ref(), &self.fixed);
        v.apply_setup(&self.tune.setup());
        v.reset(stage, self.s, 0.0);
        v
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    pub start: Start,
    pub livery: String,
    pub number: u8,
    /// Version of the game, and seconds since 1970.
    pub game: String,
    pub date: u64,
    /// Time at the finish.
    pub time: Option<f64>,
    go: Option<usize>,
    splits: Vec<usize>,
    settings: Vec<(usize, Settings)>,
    resets: Vec<(usize, f64)>,
    places: Vec<[f64; 3]>,
    #[serde(skip)]
    beats: Vec<Beat>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

impl Clip {
    /// None before the start.
    pub fn of(t: &Tape, look: &Look) -> Option<Clip> {
        if !t.good() {
            return None;
        }
        Some(Clip {
            start: t.start.clone()?,
            livery: look.livery.clone(),
            number: look.number,
            game: env!("CARGO_PKG_VERSION").into(),
            date: now(),
            time: t.splits.get(3).map(|f| t.clock(*f)),
            go: t.go,
            splits: t.splits.clone(),
            settings: t.settings.clone(),
            resets: t.resets.clone(),
            places: t.path.iter().step_by(EVERY / crate::tape::PATH).map(|p| p.p).collect(),
            beats: t.beats.clone(),
        })
    }
    pub fn look(&self) -> Look {
        Look { car: self.start.plan.car.clone(), livery: self.livery.clone(), number: self.number }
    }
    pub fn seconds(&self) -> f64 {
        (self.settings.last().map_or(0, |s| s.0).max(self.places.len().saturating_sub(1) * EVERY)) as f64 * STEP
    }

    /// Only what changes from one step to the next is written.
    pub fn bytes(&self) -> Vec<u8> {
        let meta = serde_json::to_vec(self).expect("plain data");
        let mut o = HEAD.to_vec();
        o.extend((meta.len() as u32).to_le_bytes());
        o.extend(meta);
        o.extend((self.beats.len() as u32).to_le_bytes());
        let (mut was, mut i) = (([0u64; 5], 0u8), 0);
        while i < self.beats.len() {
            let b = plain(&self.beats[i]);
            let same = self.beats[i..].iter().take(u16::MAX as usize).take_while(|x| plain(x) == b).count();
            let mask = (0..5).filter(|k| b.0[*k] != was.0[*k]).fold(0u8, |m, k| m | 1 << k);
            o.extend((same as u16).to_le_bytes());
            o.extend([mask, b.1]);
            (0..5).filter(|k| mask >> k & 1 == 1).for_each(|k| o.extend(b.0[k].to_le_bytes()));
            (was, i) = (b, i + same);
        }
        o
    }
    /// The description alone; it is all that a list of files needs.
    fn meta(b: &[u8]) -> Option<(Clip, &[u8])> {
        let (n, b) = b.strip_prefix(HEAD)?.split_first_chunk::<4>()?;
        let n = u32::from_le_bytes(*n) as usize;
        if n > MOST || n > b.len() {
            return None;
        }
        let mut c: Clip = serde_json::from_slice(&b[..n]).ok()?;
        let plan = c.start.plan.clone();
        c.start.plan.check();
        // Without its car or road there is nothing to show.
        let fine = c.start.plan.same_road(&plan) && c.start.plan.car == plan.car && c.start.s.is_finite() && !c.settings.is_empty() && c.settings[0].0 == 0;
        fine.then_some((c, &b[n..]))
    }
    pub fn read(b: &[u8]) -> Option<Clip> {
        let (mut c, b) = Clip::meta(b)?;
        let (n, mut b) = b.split_first_chunk::<4>()?;
        let n = u32::from_le_bytes(*n) as usize;
        let mut was = [0u64; 5];
        while c.beats.len() < n {
            let (h, rest) = b.split_first_chunk::<4>()?;
            b = rest;
            let same = u16::from_le_bytes([h[0], h[1]]) as usize;
            for (k, w) in was.iter_mut().enumerate().filter(|(k, _)| h[2] >> k & 1 == 1) {
                let _ = k;
                let (x, rest) = b.split_first_chunk::<8>()?;
                (*w, b) = (u64::from_le_bytes(*x), rest);
                if !f64::from_bits(*w).is_finite() {
                    return None;
                }
            }
            if same == 0 || c.beats.len() + same > n.min(STEPS) {
                return None;
            }
            c.beats.extend(std::iter::repeat_n(beat(&was, h[3]), same));
        }
        Some(c)
    }

    /// Drives it again. Tells every event, with the car and the seconds on the clock. Also says after
    /// how many seconds it became another drive, if it did.
    pub fn drive(&self, stage: &Stage, on: impl FnMut(&Vehicle, &Event, f64)) -> (Tape, Option<f64>) {
        self.drive_with(stage, on, |_, _, _, _| {})
    }
    /// The same, and shows the car after every step with the seconds and the metre.
    pub fn drive_with(
        &self, stage: &Stage, mut on: impl FnMut(&Vehicle, &Event, f64), mut each: impl FnMut(&Vehicle, &Input, f64, f64),
    ) -> (Tape, Option<f64>) {
        stage.stand();
        let mut v = self.start.car(stage);
        let mut t = Tape::default();
        (t.start, t.go, t.splits) = (Some(self.start.clone()), self.go, self.splits.clone());
        let (mut s, mut off) = (self.start.s, None);
        let (mut resets, mut settings) = (self.resets.iter().peekable(), self.settings.iter().peekable());
        for (n, b) in self.beats.iter().enumerate() {
            while let Some(r) = resets.next_if(|r| r.0 <= n) {
                t.reset(r.1);
                v.reset(stage, r.1, 0.0);
                s = r.1;
            }
            while let Some(x) = settings.next_if(|x| x.0 <= n) {
                v.settings = x.1;
            }
            if let Some(p) = self.places.get(n / EVERY).filter(|_| n % EVERY == 0 && off.is_none()) {
                let d = (0..3).map(|k| (p[k] - v.pos[k]).powi(2)).sum::<f64>().sqrt();
                off = (d.is_nan() || d > NEAR).then_some(t.clock(n));
            }
            v.hold = b.hold;
            t.before(&v, &b.input, b.lamps, s);
            v.step(stage, STEP, Some(&b.input));
            for e in std::mem::take(&mut v.events) {
                stage.knock(&e.kind);
                t.event(&e);
                on(&v, &e, t.clock(n));
            }
            s = stage.project(v.pos[0], v.pos[2], Some(s)).0;
            each(&v, &b.input, t.clock(n), s);
        }
        (t, off)
    }

    /// Writes it to this folder under a name of its own.
    pub fn save(&self, dir: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let p = &self.start.plan;
        let [y, m, d] = day(self.date / 86400);
        let t = self.date % 86400;
        let name = format!("{}-{}-{y}{m:02}{d:02}-{:02}{:02}{:02}", p.stage, p.car, t / 3600, t / 60 % 60, t % 60);
        let path = dir.join(name + ".replay");
        let new = path.with_extension("new");
        std::fs::write(&new, self.bytes())?;
        std::fs::rename(&new, &path)?;
        Ok(path)
    }
    /// The newest files in a folder.
    pub fn list(dir: &Path, most: usize) -> Vec<(PathBuf, Clip)> {
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
        let read = |p: PathBuf| Some((Clip::meta(&std::fs::read(&p).ok()?)?.0, p));
        let mut l: Vec<_> = files.filter(|p| p.extension().is_some_and(|e| e == "replay")).filter_map(read).collect();
        l.sort_by_key(|(c, _)| std::cmp::Reverse(c.date));
        l.truncate(most);
        l.into_iter().map(|(c, p)| (p, c)).collect()
    }
    /// How long ago it was, in words.
    pub fn age(&self) -> String {
        let s = now().saturating_sub(self.date);
        let n = |n: u64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" });
        match s {
            0..120 => "Just now".into(),
            120..7200 => n(s / 60, "minute"),
            7200..172800 => n(s / 3600, "hour"),
            _ => n(s / 86400, "day"),
        }
    }

    /// What happened to the car, line by line, to find faults with.
    pub fn report(&self, stage: &Stage) -> String {
        use std::fmt::Write;
        let p = &self.start.plan;
        let mut o = format!(
            "{} {} {} {} at {}:{:02}, {} on {}, game {}, {:.1} s\n{:?}\n", p.stage, if p.reverse { "reverse" } else { "forwards" },
            p.key(), p.light, p.hour() / 60, p.hour() % 60, p.car, p.tyre, self.game, self.beats.len() as f64 * STEP, self.start.settings
        );
        let mut s = self.start.s;
        let (_, off) = self.drive(stage, |v, e, t| {
            let what = match &e.kind {
                EventKind::Hit { solid, dv, speed, launch, .. } => {
                    let name = solid.map_or("the ground".into(), |i| stage.solid_name(i));
                    format!("hit {name} at {speed:.1} m/s, lost {dv:.1} m/s{}", if launch.is_some() { ", knocked over" } else { "" })
                }
                EventKind::Shift { .. } | EventKind::Pop | EventKind::Rattle { .. } | EventKind::Drag { .. } | EventKind::Scrape { .. } | EventKind::Clank { .. } => return,
                k => format!("{k:?}"),
            };
            let near = stage.project(v.pos[0], v.pos[2], Some(s));
            s = near.0;
            let skin = v.damage().skin.as_ref();
            let gone = skin.map_or(0, |k| k.mounts.iter().filter(|m| m.broken).count());
            let _ = writeln!(
                o, "{t:7.2} s  {:6.0} m {:+5.1}  {:3.0} km/h  {what}  [{gone} fixings broken]",
                s - stage.start_s as f64, near.1, v.speed * 3.6
            );
        });
        if let Some(t) = off {
            let _ = writeln!(o, "From {t:.0} s on it is another drive than the one recorded.");
        }
        o
    }
}

fn plain(b: &Beat) -> ([u64; 5], u8) {
    let i = &b.input;
    let bits = [i.gear_up, i.gear_down, i.analog, i.raw, b.hold, b.lamps];
    (
        [i.steer, i.throttle, i.brake, i.handbrake, i.clutch].map(f64::to_bits),
        bits.iter().enumerate().fold(0, |m, (k, x)| m | (*x as u8) << k),
    )
}
fn beat(v: &[u64; 5], bits: u8) -> Beat {
    let [steer, throttle, brake, handbrake, clutch] = v.map(f64::from_bits);
    let b = |k: u8| bits >> k & 1 == 1;
    let input = Input { steer, throttle, brake, handbrake, clutch, gear_up: b(0), gear_down: b(1), analog: b(2), raw: b(3) };
    Beat { input, hold: b(4), lamps: b(5) }
}
/// Year, month and day of so many days after 1 January 1970.
fn day(n: u64) -> [u64; 3] {
    let z = n + 719468;
    let (era, doe) = (z / 146097, z % 146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    [yoe + era * 400 + (m <= 2) as u64, m, doy - (153 * mp + 2) / 5 + 1]
}

#[cfg(test)]
mod tests {
    #[test]
    fn days() {
        assert_eq!([0, 59, 11016, 20816].map(super::day), [[1970, 1, 1], [1970, 3, 1], [2000, 2, 29], [2026, 12, 29]]);
    }
}
