//! The co-driver: decides when to read which pace note, and what else to say.
use crate::hud::Ahead;
use crate::audio::voice::How;
use crate::audio::Sound;
use crate::stage::notes::Note;
use crate::stage::Stage;
use crate::vehicle::faults::{self, Dead, Fault};
use crate::vehicle::{Event, EventKind, Vehicle};
use std::collections::HashMap;

/// Seconds before the corner that a note should have been said.
const AHEAD: f64 = 2.75;

struct Call {
    s: f64,
    tokens: Vec<&'static str>,
    /// Seconds to say it.
    len: f64,
}
struct Landing {
    at: f64,
    from: f64,
    speed: f64,
    hard: bool,
}

/// Something the co-driver may say about the car.
struct Remark {
    key: &'static str,
    /// More important ones go first.
    rank: f64,
    /// Seconds before it may be said again, and how long it stays worth saying.
    every: f64,
    hold: f64,
    /// Said even with the car on its roof.
    any: bool,
    /// Recording, if not named after the key and its number, and the words to show.
    lines: &'static [(&'static str, &'static str)],
}
const REMARKS: &[Remark] = &[
    Remark { key: "knock", rank: 0.0, every: 25.0, hold: 1.2, any: false, lines: &[
        ("smallhit", ""),
        ("", "Just a touch."),
        ("", "That's nothing."),
        ("", "Fine. Carry on."),
    ] },
    Remark { key: "running", rank: 1.0, every: 15.0, hold: 3.0, any: false, lines: &[
        ("", "It's running. Go."),
        ("", "There it is. Off we go."),
        ("", "Good, it's back. Go on."),
    ] },
    Remark { key: "broken", rank: 1.0, every: 60.0, hold: 4.0, any: false, lines: &[
        ("damage", ""),
    ] },
    Remark { key: "battery", rank: 2.0, every: 120.0, hold: 20.0, any: false, lines: &[
        ("", "Battery's damaged. Don't stall it."),
        ("", "No charge. Keep the engine running."),
        ("", "Don't let it stall. It won't start again."),
    ] },
    Remark { key: "fuel", rank: 2.0, every: 120.0, hold: 20.0, any: false, lines: &[
        ("", "We're losing fuel. Keep going."),
        ("", "Fuel's nearly out. Save what you can."),
        ("", "Tank's leaking. Just get us there."),
    ] },
    Remark { key: "stalled", rank: 2.0, every: 20.0, hold: 4.0, any: false, lines: &[
        ("stalled", ""),
    ] },
    Remark { key: "push", rank: 3.0, every: 30.0, hold: 4.0, any: false, lines: &[
        ("", "Battery's dead. We'll push it."),
    ] },
    Remark { key: "roll", rank: 3.0, every: 60.0, hold: 6.0, any: false, lines: &[
        ("", "It won't catch. Let it roll, or call it a day."),
    ] },
    Remark { key: "dark", rank: 3.0, every: 120.0, hold: 8.0, any: false, lines: &[
        ("lights", ""),
    ] },
    Remark { key: "hot", rank: 3.0, every: 60.0, hold: 20.0, any: false, lines: &[
        ("", "Water temperature's coming up. Ease it."),
        ("", "It's getting hot. Short shift."),
        ("", "Watch the temperature. Lift where you can."),
    ] },
    Remark { key: "brakes", rank: 4.0, every: 90.0, hold: 15.0, any: false, lines: &[
        ("", "Brakes are going. Brake early."),
        ("", "Soft pedal. Leave yourself room."),
        ("", "Careful, not much brake left."),
    ] },
    Remark { key: "bent", rank: 4.0, every: 60.0, hold: 15.0, any: false, lines: &[
        ("", "Steering's bent. It'll pull, hold it."),
        ("", "Wheel's not straight. Leave more room."),
        ("", "Steering's off. Turn in early."),
    ] },
    Remark { key: "bonnet", rank: 5.0, every: 60.0, hold: 12.0, any: false, lines: &[
        ("", "Bonnet's up. Slow down, listen to me."),
        ("", "You can't see. Ease off, I've got the notes."),
        ("", "Bonnet's blocking the view. Lift."),
    ] },
    Remark { key: "stuck", rank: 5.0, every: 90.0, hold: 20.0, any: false, lines: &[
        ("", "It's stuck in gear. Use what you've got."),
        ("", "Gearbox is jammed. Stay in this one."),
        ("", "No more shifts. Keep it rolling."),
    ] },
    Remark { key: "oil", rank: 6.0, every: 90.0, hold: 20.0, any: false, lines: &[
        ("", "Oil pressure's gone. Keep the revs down."),
        ("", "Oil light's on. Gently now."),
        ("", "No oil pressure. It won't last like this."),
    ] },
    Remark { key: "boil", rank: 6.0, every: 45.0, hold: 15.0, any: false, lines: &[
        ("", "It's boiling. Low revs now."),
        ("", "That's steam. Nurse it."),
        ("", "Too hot. Back off or we lose the engine."),
    ] },
    Remark { key: "fail", rank: 7.0, every: 60.0, hold: 20.0, any: false, lines: &[
        ("enginedamage", "Engine's not happy. Look after it."),
        ("", "Hear that knock? It won't last."),
        ("", "Engine's going. Just get us there."),
    ] },
    Remark { key: "hit", rank: 9.0, every: 25.0, hold: 4.0, any: false, lines: &[
        ("", "You okay? Good. Keep going."),
        ("", "Hard one. It's still running, go on."),
        ("", "Shake it off. On we go."),
    ] },
    Remark { key: "huge", rank: 9.0, every: 25.0, hold: 12.0, any: true, lines: &[
        ("", "You okay? I'm fine. Take a breath."),
        ("", "Big one. We're both fine. See if it drives."),
        ("", "I'm okay. You? Good. Check the lamps."),
    ] },
    Remark { key: "puncture", rank: 9.5, every: 6.0, hold: 6.0, any: false, lines: &[
        ("puncture", ""),
        ("", "Tyre's gone. Steady, we'll nurse it."),
        ("", "Flat tyre. Easy on that side."),
    ] },
    Remark { key: "lost", rank: 9.7, every: 20.0, hold: 15.0, any: false, lines: &[
        ("", "Wheel's gone. Slowly, keep it straight."),
        ("", "We've lost a wheel. Crawl it home."),
        ("", "Three wheels. No hurry now."),
    ] },
    Remark { key: "parked", rank: 10.0, every: 60.0, hold: 60.0, any: true, lines: &[
        ("", "It won't drive any more. We're done here."),
        ("", "That's as far as it goes."),
        ("", "No drive. We stop here."),
    ] },
    Remark { key: "dry", rank: 10.0, every: 1000000000.0, hold: 60.0, any: true, lines: &[
        ("", "Out of fuel. That's the end of it."),
        ("", "Tank's empty. We're done here."),
    ] },
    Remark { key: "dead", rank: 10.0, every: 1000000000.0, hold: 60.0, any: true, lines: &[
        ("", "That's it. Engine's gone. We're fine."),
        ("", "It's dead. Nothing more to do here."),
        ("", "Engine's finished. We're both okay."),
    ] },
];
fn remark(key: &str) -> &'static Remark {
    REMARKS.iter().find(|r| r.key == key).unwrap()
}
/// These only comfort, and do not stand for a report of damage.
fn comfort(key: &str) -> bool {
    key == "hit" || key == "huge"
}
struct Wish {
    key: &'static str,
    from: f64,
    until: f64,
}

/// A note that was read out, for the display.
struct Shown {
    id: usize,
    s: f64,
    tokens: Vec<&'static str>,
    at: f64,
    until: f64,
}

pub struct Codriver {
    /// Seconds between the end of a note and the corner.
    ahead: f64,
    shown: Vec<Shown>,
    calls: Vec<Call>,
    next: usize,
    now: f64,
    /// When the current speech ends.
    end: f64,
    s: Option<f64>,
    speed: f64,
    wait: HashMap<&'static str, f64>,
    quiet: f64,
    crash_t: f64,
    trouble_t: f64,
    land: Option<Landing>,
    shock: Vec<(&'static str, f64, bool)>,
    finish: f64,
    last_km: bool,
    off_t: f64,
    spin_t: f64,
    up: bool,
    /// What is waiting to be said, and what is wrong at the moment.
    wishes: Vec<Wish>,
    state: HashMap<&'static str, bool>,
    /// Which line was used last.
    used: HashMap<&'static str, usize>,
    text: &'static str,
    text_until: f64,
    /// The end has been announced: nothing more to say.
    over: bool,
    seen: bool,
    live: bool,
    seed: i32,
    /// Last time on the side, and last serious blow.
    side_t: f64,
    blow_t: f64,
    upright: bool,
    /// Wheels lost and flat, and how many of them were spoken of.
    lost: [usize; 2],
    flat: [usize; 2],
}

/// What must not be left out when a note is late.
fn short(tokens: &[&'static str]) -> Vec<&'static str> {
    const KEEP: [&str; 15] = [
        "left", "right", "1", "2", "3", "4", "5", "6", "hairpin", "square", "jump", "watersplash", "water", "caution", "into",
    ];
    let mut t = vec![];
    for e in tokens {
        if KEEP.contains(e) {
            t.push(*e);
        } else if t.len() > 1 {
            break;
        }
    }
    if t.last() == Some(&"into") {
        t.pop();
    }
    t
}
fn guess(tokens: &[&str]) -> f64 {
    let one = |e: &&str| match *e {
        e if e.len() > 1 && e.bytes().all(|c| c.is_ascii_digit()) => 0.55,
        "left" | "right" | "into" => 0.27,
        e if e.len() == 1 => 0.27,
        _ => 0.5,
    };
    0.08 + tokens.iter().map(one).sum::<f64>()
}
/// Seconds to cover a distance, expecting the car to speed up to 24 m/s.
fn time(d: f64, v: f64) -> f64 {
    let a = if v < 24.0 { 4.5 * (1.0 - v / 24.0) } else { 0.0 };
    if a < 0.05 {
        return d / v.max(0.1);
    }
    let t = (24.0 - v) / a;
    let far = v * t + a * t * t / 2.0;
    if d < far { (-v + (v * v + 2.0 * a * d).sqrt()) / a } else { t + (d - far) / 24.0 }
}

impl Codriver {
    pub fn new(stage: &Stage, snd: &mut Sound) -> Codriver {
        let call = |n: &Note, snd: &mut Sound| {
            let e = snd.estimate(&n.tokens);
            Call { s: n.s, tokens: n.tokens.clone(), len: if e > 0.0 { e } else { guess(&n.tokens) } }
        };
        Codriver {
            ahead: AHEAD,
            shown: vec![],
            calls: stage.notes.iter().map(|n| call(n, snd)).collect(),
            next: 0,
            now: 0.0,
            end: 0.0,
            s: None,
            speed: 20.0,
            wait: HashMap::new(),
            quiet: 0.0,
            crash_t: -99.0,
            trouble_t: -99.0,
            land: None,
            shock: vec![],
            finish: stage.finish_s as f64,
            last_km: false,
            off_t: 0.0,
            spin_t: 0.0,
            up: true,
            wishes: vec![],
            state: HashMap::new(),
            used: HashMap::new(),
            text: "",
            text_until: 0.0,
            over: false,
            seen: false,
            live: true,
            seed: 90210,
            side_t: -99.0,
            blow_t: -99.0,
            upright: true,
            lost: [0; 2],
            flat: [0; 2],
        }
    }

    /// The car is now here.
    pub fn reset(&mut self, s: f64) {
        self.next = self.calls.iter().position(|c| c.s >= s + 4.0).unwrap_or(self.calls.len());
        (self.end, self.s, self.land, self.quiet) = (self.now, Some(s), None, self.now + 3.0);
        (self.off_t, self.spin_t) = (0.0, 0.0);
        self.shown.clear();
        self.text = "";
        for k in ["knock", "hit", "huge", "broken", "running"] {
            self.forget(k);
        }
    }
    /// A new start in a sound car.
    pub fn restart(&mut self, s: f64) {
        self.reset(s);
        self.wishes.clear();
        self.state.clear();
        self.wait.clear();
        self.shock.clear();
        (self.over, self.seen, self.last_km) = (false, false, false);
        (self.crash_t, self.trouble_t, self.side_t, self.blow_t) = (-99.0, -99.0, -99.0, -99.0);
        (self.lost, self.flat) = ([0; 2], [0; 2]);
    }

    fn forget(&mut self, key: &str) {
        self.wishes.retain(|w| w.key != key);
    }
    fn is(&self, key: &str) -> bool {
        self.state.get(key) == Some(&true)
    }
    /// Wants to say something `after` some seconds.
    fn wish(&mut self, key: &'static str, after: f64) {
        let r = remark(key);
        let spent = self.over || (self.is("dead") || self.is("dry")) && r.rank < 10.0;
        if spent || self.now < *self.wait.get(key).unwrap_or(&0.0) || self.wishes.iter().any(|w| w.key == key) {
            return;
        }
        let from = self.now + after;
        self.wishes.push(Wish { key, from, until: from + r.hold });
    }
    /// Speaks up when a trouble begins.
    fn set(&mut self, key: &'static str, on: bool) {
        if on && !self.is(key) && self.seen {
            self.wish(key, 0.0);
        }
        self.state.insert(key, on);
    }
    /// The car still has everything it needs.
    fn sound(&self) -> bool {
        !["dead", "dry", "push", "fail"].iter().any(|k| self.is(k)) && self.lost[0] == 0
    }
    /// Seconds left before the next note is due.
    fn room(&self, ahead: f64) -> f64 {
        match (self.calls.get(self.next), self.s) {
            (Some(c), Some(s)) if self.speed >= 2.0 => time(c.s - s, self.speed) - c.len - ahead,
            _ => f64::INFINITY,
        }
    }
    /// The recording of a line, if there is one and he may speak.
    fn clip(key: &str, i: usize, snd: &mut Sound) -> Option<(String, f64)> {
        let c = remark(key).lines[i].0;
        let c = if c.is_empty() { format!("{key}{}", i + 1) } else { c.into() };
        let len = if snd.voice_on { snd.estimate(&[&c]) } else { 0.0 };
        (len > 0.0).then_some((c, len))
    }
    fn line(&mut self, key: &'static str, snd: &mut Sound) -> Option<usize> {
        let l = remark(key).lines;
        let ok = |i: &usize| {
            let wrong = key == "lost" && *i == 2 && self.lost[0] > 1 || key == "huge" && *i == 1 && !self.upright;
            let again = self.used.get(key) == Some(i) && (l[*i].0.is_empty() || !l[*i].1.is_empty()) && l.len() > 1;
            !wrong && !again
        };
        let all: Vec<usize> = (0..l.len()).filter(ok).collect();
        let (loud, mute): (Vec<_>, Vec<_>) = all.into_iter().partition(|i| Self::clip(key, *i, snd).is_some());
        let mute: Vec<_> = mute.into_iter().filter(|i| l[*i].0.is_empty()).collect();
        let from = if loud.is_empty() { mute } else { loud };
        let k = crate::audio::one(&mut self.seed) * from.len() as f64;
        from.get(k as usize).copied()
    }

    /// Says the most important thing there is, if a note leaves room for it.
    fn speak(&mut self, snd: &mut Sound) {
        let now = self.now;
        let (state, blow) = (&self.state, self.blow_t);
        self.wishes.retain(|w| now <= w.until && state.get(w.key) != Some(&false) && !(w.key == "knock" && now - blow < 3.0));
        let fit = |k: &str| {
            now - self.crash_t > 0.9 && (now - self.side_t > 0.9 || self.speed < 2.0 && remark(k).any)
        };
        let mut best: Option<&'static str> = None;
        for w in self.wishes.iter().rev().filter(|w| now >= w.from && fit(w.key)) {
            if best.is_none_or(|b| remark(w.key).rank > remark(b).rank) {
                best = Some(w.key);
            }
        }
        let Some(key) = best else { return };
        let soon = if key == "lost" || key == "puncture" { 2.0 } else { 0.0 };
        if now < self.quiet - soon || now < self.end + 0.15 || self.room(1.7) < 1.2 {
            return;
        }
        let Some(i) = self.line(key, snd) else { return self.forget(key) };
        let (r, text) = (remark(key), remark(key).lines[i].1);
        let clip = Self::clip(key, i, snd);
        let len = clip.as_ref().map_or(0.5 + text.chars().count() as f64 * 0.055, |c| c.1);
        let ahead = if clip.is_some() && r.rank > 4.0 && !comfort(key) { 1.7 } else { AHEAD };
        if self.room(ahead) < len {
            return;
        }
        let mut until = now + len;
        if let Some((c, _)) = &clip {
            let Some(s) = snd.say(&[c], How { wait: 1.0, ..How::default() }) else { return };
            until = now + s.start + s.duration;
            self.end = self.end.max(until);
        }
        self.forget(key);
        self.used.insert(key, i);
        self.wait.insert(key, now + r.every);
        (self.text, self.text_until) = (text, until + 1.2);
        self.quiet = until + if key == "stalled" { 0.5 } else { 3.0 };
        match key {
            "puncture" => self.flat[1] = self.flat[0],
            "lost" => self.lost[1] = self.lost[0],
            "boil" => {
                self.forget("hot");
                self.wait.insert("hot", now + 60.0);
            }
            _ if r.rank == 10.0 => {
                self.over = true;
                self.wishes.clear();
            }
            _ => {}
        }
        if r.rank > 1.0 && !comfort(key) {
            self.forget("broken");
            let w = self.wait.entry("broken").or_default();
            *w = w.max(now + 6.0);
        }
    }
    /// The words of his last remark, for a moment.
    pub fn remark(&self) -> &'static str {
        if self.now < self.text_until { self.text } else { "" }
    }
    /// The car stands and will not go again.
    pub fn parked(&mut self) {
        self.wish("parked", 0.0);
    }

    /// Reads the first note before setting off, if it could not be read in time later.
    pub fn opening(&mut self, s: f64, snd: &mut Sound) {
        self.reset(s);
        let Some(i) = self.calls.iter().position(|c| c.s > s - 4.0) else { return };
        self.next = i;
        let c = &self.calls[i];
        if time((c.s - s).max(0.0), 0.0) - c.len - 0.6 < self.ahead - 0.4 {
            self.next = i + 1;
            let t = c.tokens.clone();
            let len = c.len;
            self.read(&t, &[(i, t.clone(), len)], snd);
        }
    }

    /// Reads the tokens aloud; `notes` are the notes they come from, with how long each takes.
    fn read(&mut self, tokens: &[&str], notes: &[(usize, Vec<&'static str>, f64)], snd: &mut Sound) {
        let r = snd.say(tokens, How { wait: 9.0, ..How::default() });
        let (start, len) = r.map_or(((self.end - self.now).max(0.0), guess(tokens)), |r| (r.start, r.duration));
        self.end = self.now + start + len;
        let mut at = self.now + start;
        for (id, tokens, len) in notes {
            self.shown.push(Shown { id: *id, s: self.calls[*id].s, tokens: tokens.clone(), at, until: at + len });
            at += len;
        }
    }

    /// When notes are read: later −1, normal 0, earlier 1, much earlier 2.
    pub fn timing(&mut self, t: i8) {
        self.ahead = AHEAD + [-0.6, 0.0, 0.8, 1.6][(t + 1).clamp(0, 3) as usize];
    }

    /// The next notes that were read: number, words and distance.
    pub fn notes(&self) -> Vec<Ahead> {
        let s = self.s.unwrap_or(0.0);
        let due = self.shown.iter().filter(|n| self.now >= n.at - 0.05 && n.s > s);
        due.take(2).map(|n| Ahead { id: n.id, tokens: n.tokens.clone(), dist: n.s - s }).collect()
    }
    /// What is being read just now.
    pub fn subtitle(&self) -> String {
        let n = self.shown.iter().rev().find(|n| self.now >= n.at && self.now < n.until + 0.5);
        n.map_or(String::new(), |n| crate::pacenote::read(&n.tokens).text)
    }
    pub fn busy(&self) -> bool {
        self.now < self.end
    }
    /// Told once the car waits before the line.
    pub fn ready(&mut self, snd: &mut Sound) {
        self.react("ready", 12.0, true, &[], snd);
    }
    /// How the split compares with the time to beat.
    pub fn split(&mut self, diff: f64, snd: &mut Sound) {
        let what = if diff < -0.4 { "goodsplit" } else if diff > 0.4 { "slowsplit" } else { "evensplit" };
        if self.sound() && self.upright && self.now - self.crash_t > 3.0 {
            self.react(what, 0.0, false, &[], snd);
        }
    }

    pub fn update(&mut self, dt: f64, s: f64, speed: f64, snd: &mut Sound) {
        self.now += dt;
        self.speed = speed;
        if self.s.is_some_and(|p| s < p - 25.0) {
            self.reset(s);
        }
        self.s = Some(s);
        self.shown.retain(|n| s <= n.s + if n.id > 0 { 1.0 } else { 8.0 });
        self.landed(snd);
        if !self.wishes.is_empty() {
            self.speak(snd);
        }
        if speed < 1.5 && self.calls.first().is_some_and(|c| s > c.s) {
            return;
        }
        while let Some(c) = self.calls.get(self.next) {
            if c.s <= s + 1.0 {
                self.next += 1;
                continue;
            }
            let left = time(c.s - s, speed);
            let busy = (self.end - self.now).max(0.0);
            if left - busy - c.len > self.ahead {
                break;
            }
            if left - busy - c.len < f64::min(1.7, self.ahead - 0.6) {
                // Late: only the corner itself, or nothing.
                let (t, id) = (short(&c.tokens), self.next);
                self.next += 1;
                let need = if t.is_empty() { 9.0 } else { snd.estimate(&t).max(0.2) };
                if !t.is_empty() && left - busy - need >= 0.9 {
                    self.read(&t, &[(id, t.clone(), need)], snd);
                }
                continue;
            }
            // Notes that follow closely are read in one go.
            let (mut n, mut len) = (1, c.len);
            while let Some(k) = self.calls.get(self.next + n).filter(|_| n < 4) {
                if time(k.s - s, speed) - k.len - self.ahead > busy + len + 0.35 || len + k.len > 6.2 {
                    break;
                }
                len += k.len;
                n += 1;
            }
            let end = self.next + n;
            let mut t: Vec<&'static str> = self.calls[self.next..end].iter().flat_map(|c| c.tokens.clone()).collect();
            if t.last() == Some(&"into") && end < self.calls.len() {
                t.pop();
            }
            let notes: Vec<_> = (self.next..end).map(|i| (i, self.calls[i].tokens.clone(), self.calls[i].len)).collect();
            self.next = end;
            self.read(&t, &notes, snd);
        }
        if !self.last_km && s > self.finish - 1000.0 && s < self.finish - 700.0 {
            self.last_km = self.sound() && self.now - self.crash_t > 8.0 && self.react("lastkm", 12.0, false, &[], snd);
        }
    }

    /// Says something about what just happened, unless a note is due.
    fn react(&mut self, what: &'static str, every: f64, force: bool, not: &[&str], snd: &mut Sound) -> bool {
        if self.now < *self.wait.get(what).unwrap_or(&0.0) || !force && self.now < self.end + 0.2 {
            return false;
        }
        let e = snd.estimate(&[what]);
        let len = if e > 0.0 { e } else { 1.6 };
        if let (false, Some(c), Some(s)) = (force, self.calls.get(self.next), self.s) {
            let v = if self.speed > 0.0 { self.speed } else { 20.0 };
            if time(c.s - s, v) - c.len - self.ahead < len + 0.3 {
                return false;
            }
        }
        let Some(r) = snd.say(&[what], How { wait: 1.0, not, ..How::default() }) else { return false };
        self.wait.insert(what, self.now + every);
        self.end = self.end.max(self.now + r.start + r.duration);
        true
    }

    /// Whether there is nothing more important than how the driving goes.
    fn chatty(&self) -> bool {
        !self.over && self.now >= self.quiet && self.wishes.is_empty()
    }
    fn landed(&mut self, snd: &mut Sound) {
        let Some(l) = &self.land else { return };
        let t = self.now - l.at;
        let fine = t >= 0.8 && self.up && self.speed > 0.75 * l.speed && self.chatty();
        let what = if l.hard { "hardlanding" } else { "landing" };
        if self.trouble_t >= l.from || t > 1.6 || fine && self.react(what, 25.0, false, &[], snd) {
            self.land = None;
        }
    }

    pub fn event(&mut self, e: &Event) {
        if !self.live {
            return;
        }
        let now = self.now;
        match e.kind {
            EventKind::Hit { solid, dv, .. } if dv > if solid.is_some() { 3.5 } else { 5.0 } => {
                (self.crash_t, self.trouble_t) = (now, now);
                if dv > 8.0 {
                    self.blow_t = now;
                    self.shock.push(("crash", 15.0, dv <= 14.0));
                    if dv > 14.0 { self.wish("huge", 2.6) } else { self.wish("hit", 1.8) }
                } else if now > *self.wait.get("knock").unwrap_or(&0.0) {
                    if crate::audio::one(&mut self.seed) < 0.4 {
                        self.wish("knock", 0.8);
                    } else {
                        self.wait.insert("knock", now + 8.0);
                    }
                }
            }
            EventKind::Roll => {
                (self.crash_t, self.trouble_t, self.blow_t) = (now, now, now);
                self.shock.push(("roll", 20.0, false));
                self.wish("huge", 3.0);
            }
            EventKind::Land { air, .. } if air > 0.45 => {
                self.land = Some(Landing { at: now, from: now - air, speed: self.speed, hard: e.strength > 0.6 });
            }
            EventKind::Puncture { .. } => (self.trouble_t, self.blow_t) = (now, now),
            EventKind::Start { fail: false } => self.wish("running", 0.3),
            EventKind::Push => self.wish("push", 0.0),
            EventKind::Fault { id, level } if level > 1 => {
                (self.trouble_t, self.blow_t) = (now, now);
                if !matches!(id, Fault::Part(p) if (faults::LAMP_HL..faults::STEERING).contains(&p)) {
                    self.wish("broken", 1.5);
                }
            }
            _ => {}
        }
    }

    /// The stage is not being driven at the moment.
    pub fn rest(&mut self) {
        self.live = false;
        self.shock.clear();
    }

    /// Looks at how the car is doing; `off` when it has left the road.
    pub fn watch(&mut self, dt: f64, v: &Vehicle, off: bool, night: bool, snd: &mut Sound) {
        self.live = true;
        self.speed = v.speed;
        let slip = v.beta.abs();
        let upright = v.up_y > 0.7 && v.grounded > 1;
        self.upright = upright;
        self.up = v.grounded > 2 && slip < 0.26 && !off;
        let (f, k) = (&v.damage().faults, &v.effects);
        let lost = k.lost.iter().filter(|l| **l).count();
        let flat = (0..4).filter(|i| !k.lost[*i] && v.wheels[*i].punctured).count();
        if v.up_y < 0.7 {
            self.side_t = self.now;
        }
        if lost > self.lost[0] {
            self.blow_t = self.now;
        }
        if v.up_y < 0.85 || slip > 0.52 || lost > self.lost[0] {
            self.trouble_t = self.now;
        }
        let told = |old: usize, n: usize| if self.seen { old.min(n) } else { n };
        self.lost = [lost, told(self.lost[1], lost)];
        self.flat = [flat, told(self.flat[1], flat)];
        self.state.insert("parked", v.speed < 2.0);
        let end = f.dead.map(|d| if d == Dead::Fuel { "dry" } else { "dead" });
        if self.over && end.is_none() && v.speed > 4.0 {
            self.over = false;
        }
        let stalled = f.stall_t > 0.0;
        if let Some(end) = end {
            if !self.is(end) {
                self.wishes.clear();
            }
            self.set(end, true);
        } else {
            self.state.insert("dead", false);
            self.state.insert("dry", false);
            let part = |k: usize, i: usize| f.h[faults::at(k, i)];
            let (hot, boil) = (self.is("hot"), self.is("boil"));
            self.set("hot", f.temp > if hot { 98.0 } else { 106.0 });
            self.set("boil", f.temp > if boil { 110.0 } else { 118.0 });
            self.set("oil", f.oil < 0.35);
            self.set("fail", f.bearing > 0.45 || f.gasket > 0.5);
            self.set("fuel", f.fuel < 0.2);
            self.set("battery", f.h[faults::BATTERY] > 0.7);
            self.set("stalled", stalled && !f.no_start);
            self.set("roll", f.no_start);
            self.set("stuck", k.stuck);
            let rods = part(faults::ROD, 0).max(part(faults::ROD, 1));
            self.set("bent", f.h[faults::STEERING] > 0.4 || rods > 0.85);
            let soft = part(faults::BRAKE, 0).max(part(faults::BRAKE, 1)) > 0.7;
            self.set("brakes", k.fluid < 0.7 || soft);
            self.set("bonnet", v.damage().parts.as_ref().is_some_and(|p| p.blind()));
            self.set("dark", night && f.h[faults::LAMP_HL] > 0.8 && f.h[faults::LAMP_HL + 1] > 0.8);
        }
        self.state.insert("push", stalled);
        self.state.insert("running", !stalled);
        let sound = self.sound();
        self.state.insert("hit", sound);
        let (gone, burst) = (lost > self.lost[1], flat > self.flat[1]);
        self.state.insert("lost", gone);
        self.state.insert("puncture", burst);
        if gone {
            self.wish("lost", 0.8);
        }
        if burst {
            self.wish("puncture", 0.3);
        }
        self.seen = true;
        for (what, every, small) in std::mem::take(&mut self.shock) {
            let not: &[&str] = if small && sound && upright { &[] } else { &["crash~1", "crash~3"] };
            self.react(what, every, true, not, snd);
        }
        let calm = upright && self.now - self.crash_t > 3.0 && self.chatty();
        self.off_t = if off { self.off_t + dt } else { 0.0 };
        if self.off_t > 0.7 && v.speed > 4.0 {
            if calm {
                self.react("offroad", 25.0, false, &[], snd);
            }
            self.off_t = -5.0;
        }
        self.spin_t = if slip > 1.9 && v.speed > 5.0 { self.spin_t + dt } else { 0.0 };
        if self.spin_t > 0.25 {
            if upright && v.gear >= 0 && self.chatty() {
                self.react("spin", 20.0, false, &[], snd);
            }
            self.spin_t = -5.0;
        }
    }
}
