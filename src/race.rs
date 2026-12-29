//! The rules of a timed stage: start, splits, penalties, finish.
use crate::stage::Stage;

const COUNTDOWN: f64 = 5.0;
/// From the car's middle to its nose.
const NOSE: f64 = 2.0;
const CUT_MARGIN: f64 = 1.4;
const CUT_SAVES: f64 = 0.1;
const JUMP: f64 = 30.0;
const JUMP_PACE: f64 = 16.0;
const STUCK: f64 = 3.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Arrive,
    Countdown,
    Running,
    Finished,
    Done,
    Retired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Fault {
    FalseStart,
    Cut,
    Shortcut,
    MissedControl,
    MissedFinish,
    Reset,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Ready,
    Count(u32),
    Go,
    Penalty(Fault, f64),
    /// Line number and time with penalties.
    Split { index: usize, time: f64, missed: bool },
    Finish { time: f64, missed: bool },
    Stop,
    Stuck(bool),
    WrongWay(bool),
    Retired,
}
#[derive(Clone, Copy, Debug)]
pub struct Penalty {
    pub fault: Fault,
    pub sec: f64,
    pub s: f64,
}
/// How quickly the driver leaves the start: when the car was let go, against the moment of the start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Launch {
    let_go: Option<f64>,
    told: bool,
}
impl Launch {
    /// Whether the driver keeps the car where it is. Until there is gas it stands by itself.
    pub fn held(throttle: f64, brake: f64, handbrake: f64) -> bool {
        throttle < 0.05 || brake > 0.5 || handbrake > 0.25
    }
    /// After each step. `clock`: seconds since the start, negative before it. Says once when the car was let go.
    pub fn add(&mut self, clock: f64, held: bool, speed: f64) -> Option<f64> {
        if self.told {
            return None;
        }
        if speed < 0.5 {
            // It may be caught again before it is gone.
            self.let_go = if held { None } else { self.let_go.or(Some(clock)) };
            return None;
        }
        if clock < 0.0 {
            return None;
        }
        self.told = true;
        self.let_go
    }
}

/// What the rules need to know about the car.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub s: f64,
    pub d: f64,
    pub speed: f64,
    /// Speed along the stage.
    pub vs: f64,
    pub up: f64,
}

pub struct Race {
    pub phase: Phase,
    pub clock: f64,
    pub countdown: f64,
    pub penalties: Vec<Penalty>,
    pub penalty: f64,
    /// Times at the splits passed.
    pub splits: Vec<f64>,
    pub finish: Option<f64>,
    pub stuck: bool,
    pub wrong_way: bool,
    pub cutting: bool,
    pub in_box: bool,
    pub overshoot: bool,
    pub resets: u32,
    pub top_speed: f64,
    pub distance: f64,
    pub max_s: f64,
    pub events: Vec<Event>,
    pub start_spot: f64,
    /// The start is not ours yet.
    pub hold: bool,
    start: f64,
    end: f64,
    lines: Vec<f64>,
    next: usize,
    hw: Vec<f32>,
    k: Vec<f32>,
    /// Speed that a quick driver would have at each metre.
    pace: Vec<f32>,
    from: Option<f64>,
    settle: f64,
    jumped: bool,
    saved: f64,
    skipped: f64,
    entry: f64,
    wrong_t: f64,
    roll_t: f64,
    still_t: f64,
    off_t: f64,
    leap: Option<f64>,
    leap_t: f64,
    since: f64,
    after: f64,
}

fn down(s: f64) -> f64 {
    (s * 10.0 + 1e-4).floor() / 10.0
}
fn tenth(s: f64) -> f64 {
    (s * 10.0 + 0.5).floor() / 10.0
}

impl Race {
    pub fn new(st: &Stage) -> Race {
        let mut h: Vec<f32> =
            st.k.iter().map(|k| f64::min(40.0, (4.5 / f64::max(1e-6, (*k as f64).abs())).sqrt()) as f32).collect();
        for i in (0..h.len().saturating_sub(1)).rev() {
            h[i] = f64::min(h[i] as f64, ((h[i + 1] as f64).powi(2) + 8.0).sqrt()) as f32;
        }
        for i in 1..h.len() {
            h[i] = f64::min(h[i] as f64, ((h[i - 1] as f64).powi(2) + 5.0).sqrt()) as f32;
        }
        let start = st.start_s as f64;
        Race {
            phase: Phase::Arrive,
            clock: 0.0,
            countdown: COUNTDOWN,
            penalties: vec![],
            penalty: 0.0,
            splits: vec![],
            finish: None,
            stuck: false,
            wrong_way: false,
            cutting: false,
            in_box: false,
            overshoot: false,
            resets: 0,
            top_speed: 0.0,
            distance: 0.0,
            max_s: 0.0,
            events: vec![],
            start_spot: start - NOSE - 1.0,
            hold: false,
            start,
            end: st.finish_s as f64,
            lines: st.splits.iter().map(|s| *s as f64).chain([st.finish_s as f64]).collect(),
            next: 0,
            hw: st.hw.clone(),
            k: st.k.clone(),
            pace: h,
            from: None,
            settle: 0.0,
            jumped: false,
            saved: 0.0,
            skipped: 0.0,
            entry: 0.0,
            wrong_t: 0.0,
            roll_t: 0.0,
            still_t: 0.0,
            off_t: 0.0,
            leap: None,
            leap_t: 0.0,
            since: 99.0,
            after: 0.0,
        }
    }

    /// Skips the start and lets the clock run from here.
    pub fn rolling(&mut self, s: f64) {
        self.phase = Phase::Running;
        self.next = self.lines.iter().take_while(|l| **l < s).count().min(self.lines.len() - 1);
        self.max_s = s;
    }

    /// How much the road turns between two points.
    fn turn(&self, a: f64, b: f64) -> f64 {
        if b < a {
            return -self.turn(b, a);
        }
        let r = |x: f64| (x + 0.5).floor();
        let mut h = 0.0;
        let mut q = r(a);
        while q <= r(b) {
            let k = self.k[(q.max(0.0) as usize).min(self.k.len() - 1)] as f64;
            h += k * f64::max(0.0, b.min(q + 0.5) - a.max(q - 0.5));
            q += 1.0;
        }
        h
    }
    fn at(list: &[f32], s: f64) -> f64 {
        list[((s + 0.5).floor().max(0.0) as usize).min(list.len() - 1)] as f64
    }
    fn fine(&mut self, fault: Fault, sec: f64, s: f64) {
        self.penalties.push(Penalty { fault, sec, s: (s + 0.5).floor() });
        self.penalty += sec;
        self.events.push(Event::Penalty(fault, sec));
    }
    /// Settles what was gained by leaving the road.
    fn judge(&mut self, s: f64) {
        if self.saved > CUT_SAVES {
            if self.skipped != 0.0 {
                let sec = f64::min(120.0, 5.0 * ((5.0 + self.skipped / JUMP_PACE) / 5.0).ceil());
                self.fine(Fault::Shortcut, sec, s);
            } else {
                self.fine(Fault::Cut, 5.0, s);
            }
            self.saved = 0.0;
        }
        self.skipped = 0.0;
    }
    fn line(&mut self, i: usize, clock: f64, missed: bool) {
        let last = i == self.lines.len() - 1;
        self.next = i + 1;
        if missed {
            self.fine(if last { Fault::MissedFinish } else { Fault::MissedControl }, 30.0, self.lines[i]);
        }
        let time = tenth(down(clock) + self.penalty);
        if last {
            self.phase = Phase::Finished;
            self.after = 0.0;
            self.finish = Some(time);
            self.events.push(Event::Finish { time, missed });
        } else {
            self.splits.push(time);
            self.events.push(Event::Split { index: i, time, missed });
        }
    }

    pub fn begin(&mut self) {
        if self.phase == Phase::Arrive {
            self.phase = Phase::Countdown;
            self.countdown = COUNTDOWN;
            self.events.push(Event::Ready);
            self.events.push(Event::Count(COUNTDOWN as u32));
        }
    }

    pub fn update(&mut self, dt: f64, c: &Car) {
        if matches!(self.phase, Phase::Done | Phase::Retired) || dt <= 0.0 {
            return;
        }
        let nose = c.s + NOSE;
        let from = *self.from.get_or_insert_with(|| {
            self.max_s = c.s;
            c.s
        });
        self.from = Some(c.s);
        let step = c.s - from;
        self.since += dt;
        self.top_speed = self.top_speed.max(c.speed);
        match self.phase {
            Phase::Arrive => {
                let ok = nose <= self.start + 0.2 && nose >= self.start - 6.0;
                self.in_box = ok;
                self.settle = if ok && c.speed < 0.35 { self.settle + dt } else { 0.0 };
                self.overshoot = nose > self.start + 0.2;
                if self.settle >= 0.8 && !self.hold {
                    self.begin();
                }
                return;
            }
            Phase::Countdown => {
                let before = self.countdown.ceil();
                self.countdown -= dt;
                let now = self.countdown.ceil();
                if !self.jumped && nose > self.start + 0.35 {
                    self.jumped = true;
                    self.fine(Fault::FalseStart, 10.0, c.s);
                }
                if now < before && now > 0.0 {
                    self.events.push(Event::Count(now as u32));
                }
                if self.countdown <= 0.0 {
                    self.phase = Phase::Running;
                    self.clock = -self.countdown;
                    self.countdown = 0.0;
                    self.max_s = c.s;
                    self.events.push(Event::Go);
                }
                return;
            }
            _ => {}
        }
        let clock = self.clock;
        self.clock += dt;
        if self.phase == Phase::Finished {
            self.after += dt;
            if c.speed < 0.5 || self.after > 9.0 {
                self.phase = Phase::Done;
                self.events.push(Event::Stop);
            }
            return;
        }
        let w = c.d.abs() - Self::at(&self.hw, c.s);
        let off_road = w > 2.0;
        self.distance += f64::min(c.speed * dt, 5.0);
        let y = w > CUT_MARGIN;
        let j = if c.vs < 0.0 { 0.0 } else { c.speed };
        if !y {
            self.entry = c.speed.max(self.entry - 5.0 * dt);
        }
        let z = self.entry.min(Self::at(&self.pace, c.s));
        if y && step.abs() < JUMP {
            let sign = if c.d > 0.0 { 1.0 } else if c.d < 0.0 { -1.0 } else { 0.0 };
            self.saved += sign * w * self.turn(from, c.s) / c.speed.max(14.0);
        }
        if j < z {
            self.saved -= (1.0 - j / z) * dt;
        }
        if self.leap.is_none() && step > f64::max(6.0, c.speed * dt * 3.0 + 4.0) {
            self.leap = Some(from);
            self.leap_t = 0.0;
        }
        let last = self.lines.len() - 1;
        if let Some(a) = self.leap {
            let gone = c.s - a;
            if gone < JUMP {
                self.leap = None;
            } else if w < 1.0 {
                self.leap_t += dt;
                if self.leap_t > 0.6 {
                    self.skipped += gone;
                    self.saved += gone / JUMP_PACE;
                    self.leap = None;
                    if j >= z {
                        self.judge(c.s);
                    }
                    while self.phase == Phase::Running && self.next <= last && self.lines[self.next] < c.s {
                        if self.next == last {
                            self.judge(c.s);
                        }
                        self.line(self.next, self.clock, true);
                    }
                    self.max_s = self.max_s.max(c.s);
                }
            }
        } else {
            while self.phase == Phase::Running && self.next <= last && c.s >= self.lines[self.next] {
                let l = self.lines[self.next];
                let e = if step > 1e-6 { ((l - from) / step).clamp(0.0, 1.0) } else { 1.0 };
                if self.next == last && !y {
                    self.judge(c.s);
                }
                self.line(self.next, clock + dt * e, w > 9.0);
            }
            self.max_s = self.max_s.max(c.s);
        }
        if self.phase != Phase::Running {
            return;
        }
        if !y && self.leap.is_none() {
            if j >= z {
                self.judge(c.s);
            }
            if self.saved <= CUT_SAVES {
                self.saved = f64::max(0.0, self.saved - CUT_SAVES / 10.0 * dt);
                self.skipped = 0.0;
            }
        }
        self.cutting = self.saved + self.leap.map_or(0.0, |a| (c.s - a) / JUMP_PACE) > CUT_SAVES;
        self.still_t = if c.speed < 0.7 { self.still_t + dt } else { 0.0 };
        self.roll_t = if c.up < 0.25 && c.speed < 3.0 { self.roll_t + dt } else { 0.0 };
        let mut stuck = self.still_t > STUCK || self.roll_t > 1.4;
        if !stuck && off_road {
            self.off_t = if c.speed < 2.0 { self.off_t + dt } else { 0.0 };
            stuck = self.off_t > STUCK * 1.6;
        }
        if stuck != self.stuck {
            self.stuck = stuck;
            self.events.push(Event::Stuck(stuck));
        }
        if c.vs < -2.5 {
            self.wrong_t += dt;
        } else if c.vs > 0.5 || c.speed < 0.5 {
            self.wrong_t = 0.0;
        }
        let wrong = self.wrong_t > 1.2;
        if wrong != self.wrong_way {
            self.wrong_way = wrong;
            self.events.push(Event::WrongWay(wrong));
        }
    }

    /// Asks to be put back on the road at `s`. Returns where, if it is allowed now.
    pub fn reset(&mut self, s: f64) -> Option<f64> {
        if self.phase == Phase::Arrive {
            self.from = None;
            self.settle = 0.0;
            self.overshoot = false;
            return Some(self.start_spot);
        }
        if self.phase != Phase::Running || self.since < 1.2 {
            return None;
        }
        self.since = 0.0;
        self.resets += 1;
        let to = f64::max(self.start + 1.0, self.leap.unwrap_or(s).min(self.max_s) - 6.0);
        self.leap = None;
        self.from = Some(to);
        (self.saved, self.skipped, self.entry) = (0.0, 0.0, 0.0);
        (self.still_t, self.roll_t, self.wrong_t, self.off_t) = (0.0, 0.0, 0.0, 0.0);
        (self.cutting, self.stuck, self.wrong_way) = (false, false, false);
        self.fine(Fault::Reset, 10.0, to);
        Some(to)
    }

    pub fn retire(&mut self) {
        if !matches!(self.phase, Phase::Retired | Phase::Done | Phase::Finished) {
            self.phase = Phase::Retired;
            self.events.push(Event::Retired);
        }
    }

    /// 0 at the start, 1 at the finish.
    pub fn progress(&self, s: f64) -> f64 {
        ((s - self.start) / (self.end - self.start)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launch() {
        let run = |l: &[(f64, bool, f64)]| l.iter().filter_map({
            let mut a = Launch::default();
            move |x| a.add(x.0, x.1, x.2)
        }).collect::<Vec<_>>();
        // Let go after the start, caught once before it, and too early.
        assert_eq!(run(&[(-1.0, true, 0.0), (0.2, true, 0.0), (0.31, false, 0.1), (0.4, false, 0.6), (0.5, false, 1.0)]), [0.31]);
        assert_eq!(run(&[(-2.0, false, 0.1), (-1.9, true, 0.2), (0.2, false, 0.1), (0.3, false, 0.6)]), [0.2]);
        assert_eq!(run(&[(-0.8, false, 0.1), (-0.5, false, 2.0), (0.01, false, 5.0), (0.02, false, 5.0)]), [-0.8]);
        assert!(Launch::held(1.0, 0.0, 1.0) && Launch::held(0.0, 0.0, 0.0) && Launch::held(1.0, 1.0, 0.0) && !Launch::held(1.0, 0.0, 0.0));
    }
}
