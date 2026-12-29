//! Watching a drive again, and taking photographs.
use crate::audio::Sound;
use crate::bar::{Bar, Cell, Hit};
use crate::camera::View;
use crate::film::{Dial, Eye, Film, Fly, Free, Photo};
use crate::hud::clock;
use crate::menu::Key;
use crate::render::ui::Ui;
use crate::render::{Lens, Renderer};
use crate::stage::Stage;
use crate::tape::{Player, Tape, STEP};
use crate::vehicle::pose::Pose;
use crate::vehicle::{Event, Vehicle};

pub const SPEEDS: [f64; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0];
/// Seconds of dust and tracks made up after a jump.
const WARM: usize = 480;

/// What the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Leave,
    Photo,
    Save,
    /// Keep the drive in a file.
    Keep,
}

pub struct Reel {
    pub player: Player,
    film: Film,
    bar: Bar,
    pub playing: bool,
    speed: usize,
    eye: usize,
    pub flying: bool,
    pub free: Free,
    /// A free camera was used, so there is one to go back to.
    mine: bool,
    pub hidden: bool,
    /// It can be kept in a file; false once it is.
    pub keep: bool,
    left: f64,
    to: Option<usize>,
    from: usize,
    len: usize,
    splits: Vec<f64>,
}

impl Reel {
    pub fn new(tape: &Tape, stage: &Stage, mut film: Film) -> Option<Reel> {
        let player = Player::new(tape, stage)?;
        film.cuts = film.set.direct(stage, tape);
        film.cut();
        let (from, len) = (tape.from(), tape.len());
        let total = (len - from) as f64 * STEP;
        Some(Reel {
            player,
            film,
            bar: Bar::default(),
            playing: true,
            speed: 3,
            eye: 0,
            flying: false,
            free: Free::default(),
            mine: false,
            hidden: false,
            keep: tape.start.is_some() && tape.good(),
            left: 0.0,
            to: Some(from),
            from,
            len,
            splits: tape.split_times().iter().map(|t| t / total).collect(),
        })
    }
    /// The cameras, to be used again.
    pub fn film(self) -> Film {
        self.film
    }
    pub fn ear(&self) -> crate::camera::Mode {
        if self.flying || self.eye() == Eye::Mine { crate::camera::Mode::Chase } else { self.film.ear() }
    }
    fn eye(&self) -> Eye {
        Eye::ALL[self.eye]
    }
    /// Seconds from the beginning.
    pub fn time(&self) -> f64 {
        (self.to.unwrap_or(self.player.at).saturating_sub(self.from)) as f64 * STEP
    }
    pub fn seconds(&self) -> f64 {
        (self.len - self.from) as f64 * STEP
    }
    pub fn seek(&mut self, t: f64) {
        self.to = Some(self.from + (t.clamp(0.0, self.seconds()) / STEP).round() as usize);
    }

    fn cells(&self) -> Vec<Cell> {
        let speed = format!("{}×", SPEEDS[self.speed]);
        let free = if self.flying {
            "Camera done"
        } else if self.eye() == Eye::Mine {
            "Move camera"
        } else {
            "Free camera"
        };
        vec![
            Cell::act("play", if self.playing { "Pause" } else { "Play" }),
            Cell::act("restart", "From the start"),
            Cell { still: true, ..Cell::act("time", &format!("{} of {}", clock(self.time()), clock(self.seconds()))) },
            Cell::dial("speed", "Speed", speed, 66.0),
            Cell::dial("camera", "Camera", self.eye().name().into(), 160.0),
            Cell::act("free", free),
            Cell::act("photo", "Photo"),
            Cell { still: !self.keep, ..Cell::act("keep", if self.keep { "Save replay" } else { "Saved" }) },
            Cell::act("exit", "Leave replay"),
        ]
    }

    fn turn(&mut self, id: &str, by: i32) {
        match id {
            "speed" => self.speed = (self.speed as i32 + by).clamp(0, SPEEDS.len() as i32 - 1) as usize,
            "camera" => {
                let n = Eye::ALL.len() as i32 - !self.mine as i32;
                self.eye = (self.eye as i32 + by).rem_euclid(n) as usize;
                self.flying = false;
                self.film.cut();
            }
            _ => {}
        }
    }
    fn act(&mut self, id: &str, view: &View) -> Option<Do> {
        match id {
            "play" => self.play(),
            "restart" => {
                self.seek(0.0);
                self.playing = true;
            }
            "free" => {
                if self.flying {
                    self.flying = false;
                } else {
                    if self.eye() != Eye::Mine {
                        self.free = Free::at(view);
                    }
                    self.eye = Eye::ALL.len() - 1;
                    (self.flying, self.mine) = (true, true);
                }
            }
            "photo" => return Some(Do::Photo),
            "keep" => return self.keep.then_some(Do::Keep),
            "exit" => return Some(Do::Leave),
            id => self.turn(id, 1),
        }
        None
    }

    /// Starts and stops.
    pub fn play(&mut self) {
        if !self.playing && self.time() >= self.seconds() - 0.05 {
            self.seek(0.0);
        }
        self.playing ^= true;
    }
    pub fn stop(&mut self) {
        self.playing = false;
    }
    /// Shows it from here, for pictures.
    pub fn choose(&mut self, eye: Eye) {
        self.eye = Eye::ALL.iter().position(|e| *e == eye).unwrap_or(0);
        self.film.cut();
    }
    /// The car as it is drawn between two steps.
    pub fn pose(&self) -> (Pose, f64) {
        // At the end there is no next step to go towards.
        let t = if self.player.at >= self.len { 1.0 } else { self.left / STEP };
        (self.player.trail.blend(t), t)
    }

    /// `view` is the picture shown now.
    pub fn key(&mut self, k: Key, view: &View) -> Option<Do> {
        let cells = self.cells();
        let id = cells[self.bar.at].id;
        // Out of sight the bar cannot be used, only what the keys do by themselves.
        let blind = self.hidden || self.flying;
        match k {
            Key::Left if !blind => self.bar.go(-1, &cells),
            Key::Right if !blind => self.bar.go(1, &cells),
            Key::Up if !blind => self.turn(id, 1),
            Key::Down if !blind => self.turn(id, -1),
            Key::Ok if !blind => return self.act(id, view),
            Key::Ok => return self.act("play", view),
            Key::Left | Key::Prev => self.seek(self.time() - 5.0),
            Key::Right | Key::Next => self.seek(self.time() + 5.0),
            Key::Camera if !self.flying => self.turn("camera", 1),
            Key::Free => return self.act("free", view),
            Key::Hide => self.hidden ^= true,
            Key::Photo => return Some(Do::Photo),
            Key::Back if self.hidden => self.hidden = false,
            Key::Back if self.flying => self.flying = false,
            Key::Back => return Some(Do::Leave),
            _ => {}
        }
        None
    }
    /// The pointer is at a place in units of the layout. `drag`: the button is held since it was
    /// pressed on the timeline.
    pub fn point(&mut self, x: f32, y: f32, click: bool, drag: bool, view: &View) -> (Option<Hit>, Option<Do>) {
        let hit = self.bar.hit(x, y);
        match hit {
            Some(Hit::Time(t)) if click || drag => self.seek(t * self.seconds()),
            Some(Hit::Cell(i) | Hit::Less(i)) => {
                self.bar.at = i;
                if click {
                    let id = self.cells()[i].id;
                    if let (Hit::Less(_), true) = (hit.unwrap(), ["speed", "camera"].contains(&id)) {
                        self.turn(id, -1);
                    } else {
                        return (hit, self.act(id, view));
                    }
                }
            }
            _ => {}
        }
        (hit, None)
    }

    /// Goes to where it was asked to, making the dust and tracks of the seconds before it.
    fn jump(&mut self, tape: &Tape, stage: &Stage, r: &mut Option<&mut Renderer>, view: &View) {
        let Some(to) = self.to.take() else { return };
        self.player.back(tape, stage, to.saturating_sub(WARM));
        if let Some(r) = r {
            let at = self.player.at;
            let past = tape.hits.iter().take_while(|h| h.0 < at).map(|h| ((at - h.0) as f64 * STEP, &h.1));
            r.strew(stage, past);
        }
        let p = &mut self.player;
        while p.at < to {
            let moved = p.step(tape, stage, |v, e| {
                if let Some(r) = r {
                    r.event(stage, v, e);
                }
            });
            let Some(moved) = moved else { break };
            if let Some(r) = r {
                if moved {
                    r.moved();
                }
                if p.at % 4 == 0 {
                    // Dust is made where it is seen, so the camera has to be near.
                    let near = Vehicle::beside(&p.v, *view);
                    r.pass(stage, &p.v, &near, 4.0 * STEP as f32);
                }
            }
        }
        self.film.cut();
        self.left = 0.0;
    }

    /// The next picture. The car is left where it is drawn; `pose` puts it back.
    pub fn frame(&mut self, tape: &Tape, stage: &Stage, mut r: Option<&mut Renderer>, mut snd: Option<&mut Sound>, fly: &Fly, last: &View, dt: f64) -> Frame {
        if self.to.is_some() {
            self.jump(tape, stage, &mut r, last);
            if let Some(s) = &mut snd {
                s.moved();
            }
        }
        let run = if self.playing { dt * SPEEDS[self.speed] } else { 0.0 };
        self.left += run;
        while self.left >= STEP {
            self.left -= STEP;
            let moved = self.player.step(tape, stage, |v: &Vehicle, e: &Event| {
                if let Some(r) = &mut r {
                    r.event(stage, v, e);
                }
                if let Some(s) = &mut snd {
                    s.event(stage, e);
                }
            });
            match moved {
                None => {
                    (self.playing, self.left) = (false, 0.0);
                }
                Some(true) => {
                    if let Some(r) = &mut r {
                        r.moved();
                    }
                    self.film.cut();
                }
                _ => {}
            }
        }
        let (mut pose, t) = self.pose();
        let p = &mut self.player;
        pose.swap(&mut p.v);
        p.v.dress(t);
        let (view, lens) = if self.flying || Eye::ALL[self.eye] == Eye::Mine {
            if self.flying {
                self.free.fly(stage, fly, dt);
            }
            (self.free.view(), None)
        } else {
            let at = (p.at.saturating_sub(self.from)) as f64 * STEP + self.left;
            self.film.view(stage, &p.v, p.s, Eye::ALL[self.eye], at, run)
        };
        Frame { view, lens, pose, dt: run }
    }

    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2]) {
        if self.hidden {
            self.bar.hide();
            return;
        }
        let cells = self.cells();
        let time = (self.time() / self.seconds().max(0.1), self.splits.clone());
        let hints: crate::bar::Hints = if self.flying {
            &[
                (&["W", "A", "S", "D"], "Fly"),
                (&["Q", "E"], "Down, up"),
                (&["Drag"], "Look"),
                (&["↑", "↓"], "Zoom"),
                (&["Space"], "Play, pause"),
                (&["←", "→"], "5 seconds"),
                (&["H"], "Hide"),
                (&["Esc"], "Camera done"),
            ]
        } else {
            &[
                (&["←", "→"], "Move"),
                (&["↑", "↓"], "Change"),
                (&["Q", "E"], "5 seconds back, forward"),
                (&["C"], "Next camera"),
                (&["F"], "Free camera"),
                (&["H"], "Hide"),
                (&["Esc"], "Leave"),
            ]
        };
        self.bar.draw(ui, page, &cells, Some(time), hints);
    }
}
/// A picture of a replay.
pub struct Frame {
    pub view: View,
    pub lens: Option<Lens>,
    pub pose: Pose,
    /// Time that passed for the car.
    pub dt: f64,
}

/// Taking a photograph.
pub struct Snap {
    pub photo: Photo,
    pub free: Free,
    bar: Bar,
    pub hidden: bool,
    auto: f64,
}
const DIALS: [(&str, &str, Dial, f32); 5] = [
    ("lens", "Lens", Dial::Lens, 88.0),
    ("focus", "Focus", Dial::Focus, 130.0),
    ("aperture", "Aperture", Dial::Aperture, 72.0),
    ("exposure", "Exposure", Dial::Exposure, 62.0),
    ("tilt", "Tilt", Dial::Tilt, 62.0),
];
impl Snap {
    pub fn new(view: &View) -> Snap {
        let free = Free::at(view);
        Snap { photo: Photo::with(free.fov), free, bar: Bar::default(), hidden: false, auto: 8.0 }
    }
    fn cells(&self) -> Vec<Cell> {
        let mut c = vec![Cell::act("save", "Save picture")];
        c.extend(DIALS.iter().map(|d| Cell::dial(d.0, d.1, self.photo.show(d.2), d.3)));
        c.push(Cell::act("exit", "Done"));
        c
    }
    fn turn(&mut self, i: usize, by: i32) {
        if (1..=DIALS.len()).contains(&i) {
            self.photo.turn(DIALS[i - 1].2, by, self.auto);
        }
    }
    fn act(&mut self, i: usize) -> Option<Do> {
        match i {
            0 => return Some(Do::Save),
            i if i > DIALS.len() => return Some(Do::Leave),
            i => self.turn(i, 1),
        }
        None
    }
    /// The mouse wheel turns the lens.
    pub fn lens(&mut self, by: i32) {
        self.photo.turn(Dial::Lens, by, 0.0);
    }
    pub fn key(&mut self, k: Key) -> Option<Do> {
        let cells = self.cells();
        match k {
            Key::Hide => self.hidden ^= true,
            Key::Back if self.hidden => self.hidden = false,
            Key::Back => return Some(Do::Leave),
            Key::Ok if self.hidden => return Some(Do::Save),
            _ if self.hidden => {}
            Key::Left => self.bar.go(-1, &cells),
            Key::Right => self.bar.go(1, &cells),
            Key::Up => self.turn(self.bar.at, 1),
            Key::Down => self.turn(self.bar.at, -1),
            Key::Ok => return self.act(self.bar.at),
            _ => {}
        }
        None
    }
    pub fn point(&mut self, x: f32, y: f32, click: bool) -> (Option<Hit>, Option<Do>) {
        let hit = self.bar.hit(x, y);
        if let Some(Hit::Cell(i) | Hit::Less(i)) = hit {
            self.bar.at = i;
            if click {
                if matches!(hit, Some(Hit::Less(_))) && (1..=DIALS.len()).contains(&i) {
                    self.turn(i, -1);
                } else {
                    return (hit, self.act(i));
                }
            }
        }
        (hit, None)
    }
    pub fn frame(&mut self, stage: &Stage, fly: &Fly, dt: f64) -> View {
        self.free.fly(stage, &Fly { zoom: 0.0, ..*fly }, dt);
        self.free.fov = self.photo.fov();
        self.free.roll = -self.photo.tilt.to_radians();
        self.free.view()
    }
    pub fn sharp(&mut self, view: &View, car: [f64; 3], fine: bool) -> Lens {
        self.auto = crate::film::auto(view, car);
        self.photo.lens(view, car, fine)
    }
    pub fn gain(&self) -> f32 {
        2f32.powf(self.photo.exposure as f32)
    }
    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2]) {
        if self.hidden {
            self.bar.hide();
            return;
        }
        let hints: crate::bar::Hints = &[
            (&["W", "A", "S", "D"], "Fly"),
            (&["Q", "E"], "Down, up"),
            (&["Drag"], "Look"),
            (&["Shift", "Ctrl"], "Fast, slow"),
            (&["←", "→", "↑", "↓"], "Move, change"),
            (&["Enter"], "Select"),
            (&["H"], "Hide"),
            (&["Esc"], "Done"),
        ];
        self.bar.draw(ui, page, &self.cells(), None, hints);
    }
}
