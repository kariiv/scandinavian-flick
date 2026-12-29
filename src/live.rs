//! Watching another player on the road. Their game sends where the car is and what the driver does; the same car is
//! led along that way here, so that its wheels, dust and sound come about as in a drive of one's own.
use crate::audio::Sound;
use crate::bar::{Bar, Cell, Hit};
use crate::camera::Mode;
use crate::film::{Eye, Film};
use crate::hud::clock;
use crate::menu::online::clock_down;
use crate::menu::Key;
use crate::net::party::{Party, Sheet};
use crate::net::wire::Pedals;
use crate::net::{Doing, Player};
use crate::render::body::Ghost;
use crate::render::ui::Ui;
use crate::render::Renderer;
use crate::stage::Stage;
use crate::tape::STEP;
use crate::vehicle::pose::Trail;
use crate::vehicle::{Event, Input, Vehicle};

/// Without the cameras that need a tape or a hand.
const EYES: [Eye; 9] = [
    Eye::Chase,
    Eye::Trackside,
    Eye::Helicopter,
    Eye::Drone,
    Eye::Lead,
    Eye::Cockpit,
    Eye::Bonnet,
    Eye::Wheel,
    Eye::Rear,
];

/// The car that is led.
pub struct Led {
    pub v: Vehicle,
    pub trail: Trail,
    pub s: f64,
    pub lamps: bool,
    was: Option<([f64; 3], [f64; 4])>,
}
impl Led {
    /// `v`: a whole car as it is driven in this game.
    pub fn new(mut v: Vehicle) -> Led {
        let s = &mut v.settings;
        // What the helpers did is in what is sent.
        (s.auto_gear, s.steer_assist, s.tc, s.stability, s.damage) = (false, 0.0, 0.0, 0.0, 0.0);
        v.hold = false;
        Led { v, trail: Trail::default(), s: 0.0, lamps: false, was: None }
    }
    /// Another player, or one who was not seen for a while.
    pub fn lose(&mut self) {
        self.was = None;
    }
    pub fn seen(&self) -> bool {
        self.was.is_some()
    }
    /// One step along the way. Says whether the car was put somewhere else.
    pub fn step(&mut self, st: &Stage, g: &Ghost, p: &Pedals, mut on: impl FnMut(&Vehicle, &Event)) -> bool {
        let near = |a: &[f64; 3]| a.iter().zip(&g.pos).map(|(a, b)| (a - b).powi(2)).sum::<f64>() < 9.0;
        let was = self.was.filter(|w| near(&w.0));
        let moved = was.is_none();
        self.was = Some((g.pos, g.quat));
        self.s = st.project(g.pos[0], g.pos[2], Some(self.s).filter(|_| !moved)).0;
        if moved {
            self.v.reset(st, self.s, 0.0);
        }
        let (at, turn) = was.unwrap_or((g.pos, g.quat));
        let vel = std::array::from_fn(|i| (g.pos[i] - at[i]) / STEP);
        // The turn from there to here, about the axes of the world.
        let ([ax, ay, az, aw], [x, y, z, w]) = (turn, g.quat);
        let d = [w * -ax + x * aw - y * az + z * ay, w * -ay + x * az + y * aw - z * ax, w * -az - x * ay + y * ax + z * aw];
        let side = if ax * x + ay * y + az * z + aw * w < 0.0 { -2.0 } else { 2.0 };
        // From where it was, so that the step ends where it is.
        self.v.guide(at, turn, vel, d.map(|d| d * side / STEP), p.gear as i32, p.rpm as f64);
        let input = Input {
            steer: g.steer / self.v.car.steer.lock,
            throttle: p.gas as f64,
            brake: p.brake as f64,
            handbrake: p.hand as u8 as f64,
            analog: true,
            raw: true,
            ..Input::default()
        };
        self.lamps = p.lamps;
        self.v.step(st, STEP, Some(&input));
        for e in std::mem::take(&mut self.v.events) {
            st.knock(&e.kind);
            on(&self.v, &e);
        }
        if moved { self.trail.snap(&self.v) } else { self.trail.take(&self.v) }
        moved
    }
}

/// What the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Leave,
}

pub struct Live {
    pub car: Led,
    /// Who is watched.
    pub id: u32,
    pub film: Film,
    eye: usize,
    bar: Bar,
    pub left: f64,
    /// Our clock as the pictures go, without the unevenness of theirs.
    time: f64,
    pub hidden: bool,
    pub mph: bool,
    /// Seconds since the one who is watched has left the road.
    gone: f64,
}
impl Live {
    pub fn new(v: Vehicle, id: u32, mut film: Film) -> Live {
        film.cuts.clear();
        film.cut();
        Live { car: Led::new(v), id, film, eye: 0, bar: Bar::default(), left: 0.0, time: 0.0, hidden: false, mph: false, gone: 0.0 }
    }
    pub fn eye(&self) -> Eye {
        EYES[self.eye]
    }
    pub fn ear(&self) -> Mode {
        self.film.ear()
    }
    pub fn choose(&mut self, id: u32) {
        if id != self.id {
            (self.id, self.gone) = (id, 0.0);
            self.car.lose();
            self.film.cut();
        }
    }
    /// To the next one on the road.
    fn next(&mut self, by: i32, s: &Sheet) {
        let l = s.driving();
        let n = l.len() as i32;
        if n > 0 {
            let i = l.iter().position(|p| p.id == self.id).map_or(0, |i| (i as i32 + by).rem_euclid(n));
            self.choose(l[i as usize].id);
        }
    }
    /// Keeps to those who are driving. When one is at the end, that is shown for a moment. False when nobody is left.
    pub fn follow(&mut self, s: &Sheet, dt: f64) -> bool {
        if s.driving().iter().any(|p| p.id == self.id) {
            self.gone = 0.0;
            return true;
        }
        self.gone += dt;
        if self.gone > 3.0 {
            self.next(0, s);
        }
        self.gone <= 3.0
    }

    /// Lets the car go on. Says whether it was put somewhere else.
    pub fn run(&mut self, st: &Stage, p: &mut Party, dt: f64, mut r: Option<&mut Renderer>, mut snd: Option<&mut Sound>) -> bool {
        let now = p.net.now();
        self.time += dt;
        let off = now - self.time;
        self.time = if off.abs() > 0.25 { now } else { self.time + off * f64::min(1.0, dt * 2.0) };
        self.left += dt;
        let mut moved = false;
        while self.left >= STEP {
            self.left -= STEP;
            let Some((g, hands)) = p.see(self.id, self.time - self.left, STEP, self.car.v.car.wheel.radius) else {
                self.car.lose();
                continue;
            };
            moved |= self.car.step(st, &g, &hands, |v, e| {
                if let Some(r) = &mut r {
                    r.event(st, v, e);
                }
                if let Some(s) = &mut snd {
                    s.event(st, e);
                }
            });
        }
        if moved {
            self.film.cut();
        }
        moved
    }

    fn cells(&self, s: &Sheet) -> Vec<Cell> {
        let name = s.room.players.iter().find(|p| p.id == self.id).map_or("", |p| p.name.as_str());
        vec![
            Cell::dial("player", "Player", name.into(), 250.0),
            Cell::dial("camera", "Camera", self.eye().name().into(), 160.0),
            Cell { still: true, ..Cell::act("time", &self.told(s)) },
            Cell::act("exit", "Back to the times"),
        ]
    }
    fn told(&self, s: &Sheet) -> String {
        let Some(p) = s.room.players.iter().find(|p| p.id == self.id) else { return "Not here any more".into() };
        let d = &p.drive;
        match (d.doing, d.time) {
            (Doing::Finished, Some(t)) => return format!("Finished: {}", clock(t)),
            (Doing::Out, _) => return "Gave up".into(),
            _ => {}
        }
        let (k, unit) = if self.mph { (2.23694, "mph") } else { (3.6, "km/h") };
        let speed = if self.car.seen() { format!("{:.0} {unit}", self.car.v.speed * k) } else { "No picture yet".into() };
        match way(p, s.time) {
            Some(t) if t < 0.0 => format!("Starts in {}", clock_down(-t)),
            Some(t) if d.penalty > 0.0 => format!("{}    +{:.0} s    {speed}", clock(t + d.penalty), d.penalty),
            Some(t) => format!("{}    {speed}", clock(t)),
            None => speed,
        }
    }
    fn turn(&mut self, id: &str, by: i32, s: &Sheet) {
        match id {
            "player" => self.next(by, s),
            "camera" => {
                self.eye = (self.eye as i32 + by).rem_euclid(EYES.len() as i32) as usize;
                self.film.cut();
            }
            _ => {}
        }
    }
    pub fn key(&mut self, k: Key, s: &Sheet) -> Option<Do> {
        let cells = self.cells(s);
        let id = cells[self.bar.at].id;
        match k {
            Key::Hide => self.hidden ^= true,
            Key::Back if self.hidden => self.hidden = false,
            Key::Back => return Some(Do::Leave),
            Key::Camera => self.turn("camera", 1, s),
            Key::Prev => self.next(-1, s),
            Key::Next => self.next(1, s),
            // Out of sight the bar cannot be used.
            _ if self.hidden => {}
            Key::Left => self.bar.go(-1, &cells),
            Key::Right => self.bar.go(1, &cells),
            Key::Up => self.turn(id, 1, s),
            Key::Down => self.turn(id, -1, s),
            Key::Ok if id == "exit" => return Some(Do::Leave),
            Key::Ok => self.turn(id, 1, s),
            _ => {}
        }
        None
    }
    pub fn point(&mut self, x: f32, y: f32, click: bool, s: &Sheet) -> Option<Do> {
        let (i, by) = match self.bar.hit(x, y)? {
            Hit::Cell(i) => (i, 1),
            Hit::Less(i) => (i, -1),
            _ => return None,
        };
        self.bar.at = i;
        let id = self.cells(s)[i].id;
        if !click {
            return None;
        }
        self.turn(id, by, s);
        (id == "exit").then_some(Do::Leave)
    }
    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2], s: &Sheet, st: &Stage) {
        if self.hidden {
            return self.bar.hide();
        }
        let (from, len) = (st.start_s as f64, (st.finish_s - st.start_s) as f64);
        let marks = st.splits.iter().map(|x| (*x as f64 - from) / len).collect();
        let hints: crate::bar::Hints = &[
            (&["←", "→"], "Move"),
            (&["↑", "↓"], "Change"),
            (&["Q", "E"], "Other player"),
            (&["C"], "Next camera"),
            (&["H"], "Hide"),
            (&["Esc"], "Back to the times"),
        ];
        let cells = self.cells(s);
        self.bar.draw(ui, page, &cells, Some(((self.car.s - from) / len, marks)), hints);
    }
}
/// Seconds since this player's start by the clock of the host.
pub fn way(p: &Player, now: f64) -> Option<f64> {
    p.start.map(|t| now - t)
}
