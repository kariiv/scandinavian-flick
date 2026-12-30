//! The pages around the driving: main menu, settings, pause, results.
use crate::data::{car, TYRES};
use crate::hud::{clock, gap};
use crate::race::Fault;
use crate::render::ui::{style, Align::*, Color, Ui, GREEN, INK, PAPER, RED, WHITE, YELLOW};
use crate::map::Atlas;
use crate::data::CARS;
use crate::store::{Saved, Settings};
use std::borrow::Cow;

pub mod front;
pub mod online;
pub mod rally;

const RULE: Color = Color(0xb8c0bc, 1.0);
const SOFT: Color = Color(0x55605f, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The name of the game.
    Title,
    Main,
    Garage,
    /// Choice of a stage.
    Select,
    /// The stages of the rally.
    Weekend,
    Briefing,
    Pause,
    Results,
    Standings,
    Service,
    Podium,
    Settings,
    Controls,
    /// Setting up a steering wheel.
    Wheel,
    /// Several players: host or join, choice of a game, the players, their times.
    Online,
    Join,
    Lobby,
    Times,
    /// Two players at this computer.
    Split,
    /// Drives kept in files.
    Replays,
    /// Achievements.
    Feats,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Prev,
    Next,
    Defaults,
    /// These are for replays and photographs.
    Camera,
    Free,
    Hide,
    Photo,
}
/// What the game has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Drive,
    Resume,
    Restart,
    Replay,
    /// Look for the drives kept in files; watch one of them.
    Files,
    Open(usize),
    Photo,
    /// Set up a steering wheel, the next step of that, the same without this part, forget it.
    Wheel,
    Step,
    Skip,
    Unwheel,
    Leave,
    Quit,
    /// Start a rally, go on with it, forget it.
    Rally,
    Continue,
    Forget,
    /// From the briefing to the start.
    Go,
    /// The page after this one.
    Next,
    Rejoin,
    /// The same stage once more.
    Again,
    /// The overall table at the end.
    Table,
    /// The repairs are done; or they take too long.
    Serviced,
    TooLate,
    Home,
    /// A setting or choice is different now.
    Changed,
    /// Several players: begin a game (over the Internet), join one found or by its code, start, to the players, leave.
    Host(bool),
    Join(usize),
    Code,
    Start,
    Lobby,
    /// Watch this player, who is still driving.
    Live(u32),
    Part,
    /// Two players at this computer: start, one of them gives up.
    Split,
    Out(usize),
}

/// How it stands when the game is paused.
#[derive(Clone, Debug, Default)]
pub struct Rest {
    /// "SS3" and the name of the stage.
    pub label: String,
    pub title: String,
    /// None before the start.
    pub time: Option<f64>,
    pub penalty: f64,
    pub splits: Vec<(f64, Option<f64>)>,
}

struct Row {
    id: &'static str,
    name: Cow<'static, str>,
    value: Option<String>,
    about: String,
}
fn row(id: &'static str, name: &'static str) -> Row {
    Row { id, name: name.into(), value: None, about: String::new() }
}

const TABS: [&str; 5] = ["Driving", "Co-driver", "Picture", "Graphics", "Sound"];
const CAMERAS: [&str; 5] = ["Behind, near", "Behind, far", "Bonnet", "Driver", "Bumper"];

fn settings(tab: usize, s: &Settings) -> Vec<Row> {
    let on = |b: bool| if b { "On" } else { "Off" }.to_string();
    let level = |n: u8| ["Off", "Low", "High"][n.min(2) as usize].to_string();
    let part = |n: u8| format!("{n} %");
    let r = |id, name: &'static str, v: String, about: &str| Row { id, name: name.into(), value: Some(v), about: about.into() };
    match tab {
        0 => vec![
            r("gears", "Gears", if s.auto_gear { "Automatic" } else { "Manual" }.into(), "Manual: E shifts up, Q shifts down."),
            r("steer", "Steering help", level(s.steer_assist), "Eases the steering at speed and adds a little opposite lock in a slide."),
            r("abs", "ABS", on(s.abs), "Keeps the wheels turning when you brake hard."),
            r("tc", "Traction control", level(s.tc), "Cuts power when the driven wheels spin."),
            r("stability", "Stability control", level(s.stability), "Brakes single wheels to stop a spin. Makes big slides harder."),
            r("ghost", "Ghost car", if s.ghost { "Your best run" } else { "Off" }.into(), "Drives along with you on stages you have finished before."),
            r("against", "Split times against", if s.against_best { "Your best" } else { "Stage leader" }.into(), "What the green and red differences at the splits refer to."),
            r("range", "Steering wheel", part(s.wheel_range), "How far a real steering wheel is turned to one side for full lock. Less makes it quicker."),
            r("damage", "Damage", ["Off", "Reduced", "Full"][s.damage.min(2) as usize].into(), "Full: metal bends and parts fail as in a real crash. Reduced: the car takes twice as much."),
        ],
        1 => {
            let timing = ["Later", "Normal", "Earlier", "Much earlier"][(s.call_timing + 1).clamp(0, 3) as usize];
            vec![
                r("voice", "Voice", on(s.voice), "Reads the pace notes."),
                r("timing", "Call timing", timing.into(), "How far ahead of the corner each note is read."),
                r("notes", "Pace notes on screen", if s.notes { "Show" } else { "Hide" }.into(), "The next corners as arrows at the top of the screen."),
                r("subtitles", "Subtitles", on(s.subtitles), "Writes out each note as it is read."),
            ]
        }
        2 => vec![
            r("camera", "Camera", CAMERAS[s.camera.min(4) as usize].into(), "C changes it while driving."),
            r("hud", "Interface while driving", if s.hud { "Show" } else { "Hide" }.into(), "H switches it at any time."),
            r("scale", "Interface size", part(s.ui_scale), ""),
            r("units", "Speed in", if s.mph { "mph" } else { "km/h" }.into(), ""),
        ],
        3 => vec![
            r("render", "Render scale", part(s.render_scale), "Below 100 is faster and softer. Above 100 is sharper and slower."),
            r("auto", "Automatic resolution", on(s.auto_scale), "Goes below the render scale for a while when the game runs under 60 pictures a second."),
            r("shadows", "Shadow edges", ["Sharp", "Soft"][s.shadows.min(1) as usize].into(), "Sharp is a little faster."),
            r("smooth", "Edge smoothing", ["2×", "4×"][s.smooth.min(1) as usize].into(), "More makes leaves and wires smoother. Less is faster. Never used with OpenGL."),
            r("slant", "Textures at a slant", ["Off", "4×", "8×", "16×"][s.slant.min(3) as usize].into(), "Keeps the road ahead sharp. Less is faster."),
            r("shade", "Shade in corners", on(s.shade), "Darker where things meet, as under bushes. Off is faster."),
            r("beams", "Sunbeams", on(s.beams), "Light on dust and mist in the air. Off is faster."),
            r("scenery", "Scenery", if s.scenery { "Full" } else { "Light" }.into(), "Light: simpler far away, small plants only near the car. Much faster."),
            r("dirt", "Dirt on the car", if s.dirt { "Show" } else { "Hide" }.into(), "Dust, mud and snow on the body and windscreen. Only for looks."),
        ],
        _ => vec![
            r("master", "Everything", part(s.vol_master), "M switches the sound off and on."),
            r("engine", "Engine", part(s.vol_engine), ""),
            r("effects", "Effects", part(s.vol_effects), "Gravel, wind, impacts, crowd."),
            r("speech", "Co-driver", part(s.vol_voice), ""),
            r("music", "Music", part(s.vol_music), "Plays in the main menu and in replays."),
        ],
    }
}

fn adjust(id: &str, by: i32, s: &mut Settings) {
    let turn = |v: u8, n: i32| (v as i32 + by).rem_euclid(n) as u8;
    let vol = |v: u8| (v as i32 + by * 5).clamp(0, 100) as u8;
    match id {
        "gears" => s.auto_gear ^= true,
        "steer" => s.steer_assist = turn(s.steer_assist, 3),
        "abs" => s.abs ^= true,
        "tc" => s.tc = turn(s.tc, 3),
        "stability" => s.stability = turn(s.stability, 3),
        "damage" => s.damage = turn(s.damage, 3),
        "ghost" => s.ghost ^= true,
        "against" => s.against_best ^= true,
        "range" => s.wheel_range = (s.wheel_range as i32 + by * 5).clamp(20, 100) as u8,
        "voice" => s.voice ^= true,
        "timing" => s.call_timing = turn((s.call_timing + 1).max(0) as u8, 4) as i8 - 1,
        "notes" => s.notes ^= true,
        "subtitles" => s.subtitles ^= true,
        "camera" => s.camera = turn(s.camera, 5),
        "hud" => s.hud ^= true,
        "scale" => s.ui_scale = (s.ui_scale as i32 + by * 5).clamp(80, 120) as u8,
        "units" => s.mph ^= true,
        "render" => s.render_scale = (s.render_scale as i32 + by * 10).clamp(50, 200) as u8,
        "auto" => s.auto_scale ^= true,
        "shadows" => s.shadows = turn(s.shadows, 2),
        "smooth" => s.smooth = turn(s.smooth, 2),
        "slant" => s.slant = turn(s.slant, 4),
        "shade" => s.shade ^= true,
        "beams" => s.beams ^= true,
        "scenery" => s.scenery ^= true,
        "dirt" => s.dirt ^= true,
        "master" => s.vol_master = vol(s.vol_master),
        "engine" => s.vol_engine = vol(s.vol_engine),
        "effects" => s.vol_effects = vol(s.vol_effects),
        "speech" => s.vol_voice = vol(s.vol_voice),
        "music" => s.vol_music = vol(s.vol_music),
        _ => {}
    }
}

pub struct Menu {
    pub page: Page,
    /// Pages to go back to, with the row that was chosen.
    trail: Vec<(Page, usize)>,
    pub at: usize,
    tab: usize,
    pub record: rally::Record,
    pub work: rally::Work,
    pub rest: Rest,
    /// The car cannot go on.
    pub parked: bool,
    asked: Option<rally::Ask>,
    /// There is a drive to watch.
    pub replay: bool,
    /// Step of setting up a wheel, what is connected, and what went wrong.
    pub setup: (usize, String, &'static str),
    /// The game with others, as it stands now; games in the local network; the code as far as it is typed.
    pub sheet: Option<crate::net::party::Sheet>,
    pub found: Vec<crate::net::line::Found>,
    /// Drives in files: name, and what is said about it.
    pub kept: Vec<[String; 3]>,
    pub typed: String,
    /// Gamepads and wheel that are there; which of two players at this computer are still driving.
    pub gear: crate::split::Gear,
    pub driving: [bool; 2],
    /// Where the rows were drawn, and the tabs.
    spots: Vec<[f32; 4]>,
    tabs: Vec<[f32; 4]>,
}

/// Rows of drives in files.
pub const KEPT: [&str; 9] = ["kept0", "kept1", "kept2", "kept3", "kept4", "kept5", "kept6", "kept7", "kept8"];

impl Menu {
    pub fn new(page: Page) -> Menu {
        Menu {
            page,
            trail: vec![],
            at: 0,
            tab: 0,
            record: Default::default(),
            work: Default::default(),
            rest: Default::default(),
            parked: false,
            asked: None,
            replay: false,
            setup: Default::default(),
            sheet: None,
            found: vec![],
            kept: vec![],
            typed: String::new(),
            gear: (0, false),
            driving: [false; 2],
            spots: vec![],
            tabs: vec![],
        }
    }
    /// The choice of a stage, with the main menu before it.
    pub fn choose() -> Menu {
        Menu { trail: vec![(Page::Main, 1)], ..Menu::new(Page::Select) }
    }
    /// To host or join, with the main menu before it.
    pub fn party() -> Menu {
        Menu { trail: vec![(Page::Main, 2)], at: 1, ..Menu::new(Page::Online) }
    }
    /// The drives in files.
    pub fn replays() -> Menu {
        Menu { trail: vec![(Page::Main, 4)], ..Menu::new(Page::Replays) }
    }
    /// To the choices for two players at this computer.
    pub fn split() -> Menu {
        Menu { trail: vec![(Page::Main, 2), (Page::Online, 4)], ..Menu::new(Page::Split) }
    }
    /// While a stage is driven; a car that cannot go on had better be given up.
    pub fn pause(rest: Rest, parked: bool, replay: bool, d: &Saved) -> Menu {
        let mut m = Menu { rest, parked, replay, ..Menu::new(Page::Pause) };
        m.at = if parked { m.rows(d).len() - 1 } else { 0 };
        m
    }
    fn open(&mut self, p: Page) {
        self.trail.push((self.page, self.at));
        (self.page, self.at) = (p, 0);
        self.spots.clear();
        self.tabs.clear();
    }

    fn back(&mut self) {
        if let Some((p, at)) = self.trail.pop() {
            (self.page, self.at) = (p, at);
            self.spots.clear();
        }
    }

    fn rows(&self, d: &Saved) -> Vec<Row> {
        match self.page {
            Page::Title | Page::Main | Page::Garage | Page::Select => front::rows(self.page, d),
            Page::Online | Page::Join | Page::Lobby | Page::Times | Page::Split => self.online_rows(d),
            Page::Pause => {
                let mut r = vec![row("resume", "Continue")];
                let alone = d.online.is_none();
                r.extend((alone && !weekend(d)).then(|| row("restart", "Restart stage")));
                if d.duo {
                    let names = [d.called(), d.split.called()];
                    for (i, n) in names.into_iter().enumerate().filter(|(i, _)| self.driving[*i] && self.driving != [false; 2]) {
                        r.push(Row { name: format!("{n} gives up").into(), ..row(["out0", "out1"][i], "") });
                    }
                } else {
                    r.extend((alone && self.replay).then(|| row("replay", "Watch replay")));
                    r.extend(alone.then(|| row("photo", "Take a photo")));
                }
                r.extend([
                    row("settings", "Settings"),
                    row("controls", "Controls"),
                    row("leave", "Abandon stage"),
                ]);
                r
            }
            Page::Settings => {
                let mut l = settings(self.tab, &d.effective());
                for r in l.iter_mut().filter(|r| d.online.is_some() && online::RULES.contains(&r.id)) {
                    r.about = "The host chooses this for everybody.".into();
                }
                l
            }
            Page::Controls => {
                let again = d.wheel.is_some();
                let mut r = vec![row("wheel", if again { "Set up the steering wheel again" } else { "Set up a steering wheel" })];
                r.extend(again.then(|| row("unwheel", "Forget the steering wheel")));
                r
            }
            Page::Wheel => vec![],
            Page::Feats => {
                let one = |f: &crate::feats::Feat| {
                    let told = !f.secret || d.feats.contains_key(f.id);
                    let (name, how) = if told { (f.name, f.how) } else { ("Secret", "Nobody tells you how. Keep driving, whatever happens.") };
                    Row { about: how.into(), ..row("feat", name) }
                };
                crate::feats::ALL.iter().map(one).collect()
            }
            Page::Replays => {
                let l = self.kept.iter().zip(KEPT);
                let r = l.map(|([name, time, about], id)| Row { name: name.clone().into(), about: format!("{time}. {about}"), ..row(id, "") });
                let r: Vec<Row> = r.collect();
                if r.is_empty() {
                    return vec![Row { about: "Choose Save replay while you watch a drive.".into(), ..row("none", "Nothing is saved yet") }];
                }
                r
            }
            _ => self.rally_rows(d),
        }
    }
    fn of_rally(&self) -> bool {
        use Page::*;
        matches!(self.page, Weekend | Briefing | Results | Standings | Service | Podium)
    }

    fn of_online(&self) -> bool {
        matches!(self.page, Page::Online | Page::Join | Page::Lobby | Page::Times | Page::Split)
    }

    /// Turns a value; the name of the row says which.
    fn change(&mut self, id: &str, by: i32, d: &mut Saved) {
        match id {
            "country" | "course" | "light" => {
                match id {
                    "country" => d.plan.next_country(by),
                    "light" => d.plan.next_light(by),
                    _ => d.plan.next_stage(by),
                }
                d.fit_tyre();
            }
            "clock" => d.plan.next_hour(by),
            "way" => d.plan.reverse ^= true,
            "level" => d.level = crate::rally::next_level(&d.level, by),
            "car" => d.plan.next_car(by),
            "tyre" => {
                d.plan.next_tyre(by);
                let p = d.plan.clone();
                d.keep_tyre(&p.stage, &p.tyre);
            }
            "livery" => d.next_livery(by),
            "number" => d.number.step(by),
            "gap" => {
                let all = crate::net::GAPS;
                let i = all.iter().position(|g| *g == d.gap.0).unwrap_or(0) as i32;
                d.gap.0 = all[(i + by).rem_euclid(all.len() as i32) as usize];
            }
            "by0" => d.split.next(0, by, self.gear),
            "by1" => d.split.next(1, by, self.gear),
            "beside" => d.split.beside ^= true,
            id => adjust(id, by, &mut d.settings),
        }
    }

    pub fn key(&mut self, k: Key, d: &mut Saved) -> Option<Act> {
        if self.asked.is_some() {
            return self.answer(k);
        }
        if self.of_rally() {
            return self.rally_key(k, d);
        }
        if self.of_online() {
            return self.online_key(k, d);
        }
        let rows = self.rows(d);
        let n = rows.len().max(1);
        if self.page == Page::Wheel {
            match k {
                Key::Ok => return Some(Act::Step),
                Key::Defaults => return Some(Act::Skip),
                Key::Back => {}
                _ => return None,
            }
        }
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            Key::Left | Key::Right | Key::Ok => {
                let Some(r) = rows.get(self.at) else { return self.key(Key::Back, d) };
                let by = if k == Key::Left { -1 } else { 1 };
                if r.value.is_some() {
                    if d.online.is_some() && online::RULES.contains(&r.id) {
                        return None;
                    }
                    self.change(r.id, by, d);
                    return Some(Act::Changed);
                }
                if k != Key::Ok {
                    // The cars in the garage lie side by side.
                    if r.id == "pick" {
                        self.at = (self.at as i32 + by).clamp(2, n as i32 - 1) as usize;
                    }
                    return None;
                }
                match r.id {
                    "enter" => self.open(Page::Main),
                    "weekend" => self.open(Page::Weekend),
                    "stage" => self.open(Page::Select),
                    "garage" => self.open(Page::Garage),
                    "replays" => {
                        self.open(Page::Replays);
                        return Some(Act::Files);
                    }
                    id if KEPT.contains(&id) => return Some(Act::Open(self.at)),
                    "feats" => self.open(Page::Feats),
                    "online" => self.open(Page::Online),
                    "pick" => {
                        d.plan.car = CARS[self.at - 2].id.clone();
                        return Some(Act::Changed);
                    }
                    "drive" => return Some(Act::Drive),
                    "resume" => return Some(Act::Resume),
                    "restart" => return Some(Act::Restart),
                    "replay" => return Some(Act::Replay),
                    "photo" => return Some(Act::Photo),
                    "unwheel" => {
                        self.at = 0;
                        return Some(Act::Unwheel);
                    }
                    "wheel" => {
                        self.open(Page::Wheel);
                        return Some(Act::Wheel);
                    }
                    "out0" => self.ask("Give up?", "The other player drives on.", "Give up", "Drive on", Act::Out(0)),
                    "out1" => self.ask("Give up?", "The other player drives on.", "Give up", "Drive on", Act::Out(1)),
                    "leave" if d.duo => self.ask("Abandon this stage?", "It ends for both players.", "Abandon", "Drive on", Act::Leave),
                    "leave" => self.give_up(d),
                    "quit" => return Some(Act::Quit),
                    "settings" => self.open(Page::Settings),
                    "controls" => self.open(Page::Controls),
                    _ => {}
                }
            }
            // Not back to the welcome.
            Key::Back if self.page == Page::Main => {
                self.ask("Quit the game?", "Your records and settings are saved.", "Quit", "Stay", Act::Quit);
            }
            Key::Back if !self.trail.is_empty() => self.back(),
            Key::Back if self.page == Page::Pause => return Some(Act::Resume),
            Key::Prev | Key::Next if self.page == Page::Garage => {
                d.plan.next_car(if k == Key::Next { 1 } else { -1 });
                return Some(Act::Changed);
            }
            Key::Prev | Key::Next if self.page == Page::Settings => {
                self.tab = (self.tab + if k == Key::Next { 1 } else { TABS.len() - 1 }) % TABS.len();
                self.at = 0;
            }
            // The host has chosen some of these.
            Key::Defaults if self.page == Page::Settings && self.tab == 0 && d.online.is_some() => {}
            Key::Defaults if self.page == Page::Settings => {
                let (old, new) = (d.settings.clone(), Settings::default());
                let s = &mut d.settings;
                match self.tab {
                    0 => {
                        (s.auto_gear, s.steer_assist, s.abs) = (new.auto_gear, new.steer_assist, new.abs);
                        (s.tc, s.stability, s.damage) = (new.tc, new.stability, new.damage);
                        (s.ghost, s.against_best, s.wheel_range) = (new.ghost, new.against_best, new.wheel_range);
                    }
                    1 => {
                        (s.voice, s.call_timing) = (new.voice, new.call_timing);
                        (s.notes, s.subtitles) = (new.notes, new.subtitles);
                    }
                    2 => (s.camera, s.hud, s.ui_scale, s.mph) = (new.camera, new.hud, new.ui_scale, new.mph),
                    3 => {
                        (s.render_scale, s.auto_scale, s.dirt) = (new.render_scale, new.auto_scale, new.dirt);
                        (s.shadows, s.smooth, s.slant) = (new.shadows, new.smooth, new.slant);
                        (s.shade, s.beams, s.scenery, s.eased) = (new.shade, new.beams, new.scenery, new.eased);
                    }
                    _ => {
                        *s = Settings {
                            vol_master: new.vol_master,
                            vol_engine: new.vol_engine,
                            vol_effects: new.vol_effects,
                            vol_voice: new.vol_voice,
                            vol_music: new.vol_music,
                            ..old.clone()
                        }
                    }
                }
                return (old != d.settings).then_some(Act::Changed);
            }
            _ => {}
        }
        None
    }

    /// A question is open.
    pub fn asks(&self) -> bool {
        self.asked.is_some()
    }
    /// Whether there is something to press here.
    pub fn over(&self, x: f32, y: f32) -> bool {
        self.spots.iter().any(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
    }
    /// The pointer is here, in units of the layout. Says whether it is on something.
    pub fn point(&mut self, x: f32, y: f32, click: bool, d: &mut Saved) -> Option<Act> {
        let hit = |r: &[f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        if let Some(i) = self.tabs.iter().position(hit) {
            if click && self.page == Page::Settings {
                (self.tab, self.at) = (i, 0);
            }
            return None;
        }
        let i = self.spots.iter().position(hit)?;
        if self.asked.is_some() {
            self.aim(i);
            return if click { self.key(Key::Ok, d) } else { None };
        }
        let r = self.spots[i];
        if self.page == Page::Service && self.at != i {
            self.let_go();
        }
        self.at = i;
        if !click {
            return None;
        }
        if self.page == Page::Service && self.rows(d)[i].id == "set" {
            return self.slide(x > r[0] + r[2] / 2.0, d);
        }
        // The left arrow of a value turns it back.
        let back = self.rows(d).get(self.at).is_some_and(|w| w.value.is_some()) && x < r[0] + r[2] * 0.5;
        self.key(if back { Key::Left } else { Key::Ok }, d)
    }

    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &Atlas) {
        if matches!(self.page, Page::Title | Page::Main | Page::Garage | Page::Select) {
            self.draw_front(ui, page, d, atlas);
            return self.draw_question(ui, page);
        }
        if matches!(self.page, Page::Lobby | Page::Times | Page::Split) {
            match self.page {
                Page::Lobby => self.lobby(ui, page, d, atlas),
                Page::Split => self.pair(ui, page, d, atlas),
                _ => self.times(ui, page),
            }
            return self.draw_question(ui, page);
        }
        if self.of_rally() || self.page == Page::Pause {
            if self.of_rally() { self.draw_rally(ui, page, d) } else { self.paused(ui, page, d) }
            return self.draw_question(ui, page);
        }
        let h = page[1];
        let rows = self.rows(d);
        let w = 980.0;
        ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
        ui.fill([w - 5.0, 0.0, 5.0, h], 0.0, INK);
        let w = w - 5.0;
        let title = match self.page {
            Page::Settings => "Settings",
            Page::Controls => "Controls",
            Page::Online => "Multiplayer",
            Page::Join => "Join a game",
            Page::Replays => "Replays",
            Page::Feats => "Achievements",
            _ => "Steering wheel",
        };
        ui.text(title, 48.0, 40.0, 52.0, style(40.0, 850.0).wide(125.0).space(-0.03), Left, INK);
        ui.fill([0.0, 114.0, w, 5.0], 0.0, INK);
        let mut y = 119.0;
        self.spots.clear();
        self.tabs.clear();
        match self.page {
            Page::Settings => {
                let s = style(25.0, 600.0);
                let mut x = 40.0;
                for (i, t) in TABS.iter().enumerate() {
                    let tw = ui.width(t, &s) + 38.0;
                    if i == self.tab {
                        ui.fill([x, y, tw, 60.0], 6.0, INK);
                        ui.fill([x, y + 30.0, tw, 30.0], 0.0, INK);
                    }
                    ui.text(t, x + 19.0, y + 14.0, 31.0, s, Left, if i == self.tab { PAPER } else { INK });
                    self.tabs.push([x, y, tw, 60.0]);
                    x += tw + 4.0;
                }
                ui.fill([0.0, y + 60.0, w, 3.0], 0.0, INK);
                y += 63.0;
            }
            Page::Controls => y = controls(ui, w, y),
            Page::Wheel => {
                let (i, list, again) = &self.setup;
                let (what, how) = crate::pad::STEPS[(*i).min(crate::pad::STEPS.len() - 1)];
                let text = |ui: &mut Ui, t: &str, y: f32, s: f32, b: f32, c: Color| {
                    ui.text(t, 48.0, y, s * 1.4, style(s, b), Left, c);
                };
                text(ui, &format!("Step {} of {}", i + 1, crate::pad::STEPS.len()), y + 40.0, 24.0, 600.0, SOFT);
                text(ui, what, y + 86.0, 44.0, 780.0, INK);
                text(ui, how, y + 160.0, 26.0, 550.0, INK);
                text(ui, again, y + 216.0, 26.0, 700.0, RED);
                let list = if list.is_empty() { "Nothing is connected." } else { list };
                text(ui, list, y + 300.0, 23.0, 500.0, SOFT);
                y += 360.0;
            }
            _ => {}
        }
        for (i, r) in rows.iter().enumerate() {
            let on = i == self.at;
            let main = i == 0 && r.value.is_none() && !matches!(self.page, Page::Controls | Page::Replays | Page::Feats);
            let writes = matches!(r.id, "name" | "code");
            let rh = if main { 84.0 } else { 66.0 };
            let (bg, fg) = match (on, main) {
                (true, _) => (YELLOW, INK),
                (_, true) => (INK, PAPER),
                _ => (PAPER, INK),
            };
            ui.fill([0.0, y, w, rh], 0.0, bg);
            if !main {
                ui.fill([0.0, y + rh - 2.0, w, 2.0], 0.0, RULE);
            }
            let s = if main { style(31.0, 750.0).wide(118.0) } else { style(26.0, 550.0) };
            if self.page == Page::Feats {
                let won = d.feats.get(crate::feats::ALL[i].id);
                if let Some(at) = won {
                    ui.icon(crate::bar::CUP, [0.0, 0.0, 100.0, 100.0], [44.0, y + 13.0, 38.0, 38.0], INK);
                    ui.text(at, w - 48.0, y, rh - 2.0, style(23.0, 500.0), Right, SOFT);
                }
                let (b, c) = if won.is_some() { (750.0, INK) } else { (500.0, SOFT) };
                ui.text(&r.name, 104.0, y, rh - 2.0, style(26.0, b), Left, c);
            } else {
                ui.text(&r.name, 48.0, y, rh - 2.0, s, Left, fg);
            }
            if let (Some(v), true) = (&r.value, writes) {
                let s = style(if r.id == "code" { 34.0 } else { 26.0 }, 750.0);
                ui.text(v, w - 74.0, y, rh - 2.0, s, Right, fg);
                if on {
                    ui.fill([w - 70.0, y + 14.0, 3.0, rh - 30.0], 0.0, fg);
                }
            } else if let Some(v) = &r.value {
                let s = style(26.0, 700.0);
                ui.text(v, w - 74.0, y, rh - 2.0, s, Right, fg);
                if on {
                    let vw = ui.width(v, &s);
                    chevron(ui, w - 74.0 - vw - 28.0, y + rh / 2.0 - 11.0, true, fg);
                    chevron(ui, w - 60.0, y + rh / 2.0 - 11.0, false, fg);
                }
            } else if main {
                chevron(ui, w - 64.0, y + rh / 2.0 - 12.0, false, fg);
            }
            self.spots.push([0.0, y, w, rh]);
            y += rh;
        }
        let about = rows.get(self.at).map_or("", |r| r.about.as_str());
        ui.text(about, 48.0, y + 18.0, 32.0, style(23.0, 500.0).wide(92.0), Left, SOFT);
        if self.page == Page::Join && rows.len() == 1 {
            ui.text("Looking for games in your network…", 48.0, y + 74.0, 32.0, style(23.0, 600.0), Left, INK);
        }
        // What the keys do.
        ui.fill([0.0, h - 66.0, w, 3.0], 0.0, INK);
        let keys: &[(&[&str], &str)] = match self.page {
            Page::Settings => &[(&["↑", "↓", "←", "→"], "Move, change"), (&["Q", "E"], "Page"), (&["X"], "Defaults"), (&["Esc"], "Back")],
            Page::Controls => &[(&["Enter"], "Select"), (&["Esc"], "Back")],
            Page::Feats => &[(&["↑", "↓"], "Move"), (&["Esc"], "Back")],
            Page::Wheel => &[(&["Enter"], "Done, next"), (&["X"], "Skip"), (&["Esc"], "Stop")],
            _ => &[(&["↑", "↓"], "Move"), (&["Enter"], "Select"), (&["Esc"], "Back")],
        };
        let mut x = 48.0;
        for (k, what) in keys {
            for k in *k {
                x += key(ui, k, x, h - 48.0) + 4.0;
            }
            let s = style(22.0, 500.0);
            ui.text(what, x + 6.0, h - 48.0, 32.0, s, Left, INK);
            x += ui.width(what, &s) + 36.0;
        }
    }

    fn paused(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved) {
        let (w, h, p) = (635.0, page[1], self.rest.clone());
        ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
        ui.fill([w, 0.0, 5.0, h], 0.0, INK);
        let mut y = front::head(ui, 0.0, w, "Paused", &[vec![(p.label, true)], vec![(p.title, false)]]);
        self.spots.clear();
        self.tabs.clear();
        for (i, r) in self.rows(d).iter().enumerate() {
            if i == self.at {
                ui.fill([0.0, y, w, 88.0], 0.0, YELLOW);
            }
            ui.fill([0.0, y + 86.0, w, 2.0], 0.0, RULE);
            ui.text(&r.name, 48.0, y, 86.0, style(31.0, 700.0).wide(108.0), Left, INK);
            self.spots.push([0.0, y, w, 88.0]);
            y += 88.0;
        }
        let s = style(24.0, 500.0);
        let b = style(24.0, 700.0);
        let mut list: Vec<(String, String, Option<f64>, Color)> = vec![];
        if let Some(t) = p.time {
            list.push(("Time so far".into(), clock(t), None, INK));
        }
        if p.penalty > 0.0 {
            let t = p.penalty.round() as u32;
            list.push(("Penalties in it".into(), format!("{}:{:02}", t / 60, t % 60), None, RED));
        }
        list.extend(p.splits.iter().enumerate().map(|(i, (t, d))| (format!("Split {}", i + 1), clock(*t), *d, INK)));
        let mut y = h - 67.0 - 10.0 - 54.0 * list.len() as f32;
        ui.fill([0.0, y - 9.0, w, 3.0], 0.0, INK);
        for (i, (name, v, diff, c)) in list.iter().enumerate() {
            ui.text(name, 48.0, y + 11.0, 30.0, s, Left, INK);
            let mut x = w - 48.0;
            if let Some(d) = diff {
                let c = if *d < 0.0 { GREEN } else if *d > 0.0 { RED } else { INK };
                ui.text(&gap(*d), x, y + 11.0, 30.0, b, Right, c);
                x -= ui.width(&gap(*d), &b) + 20.0;
            }
            ui.text(v, x, y + 11.0, 30.0, b, Right, *c);
            if i + 1 < list.len() {
                ui.fill([48.0, y + 52.0, w - 96.0, 2.0], 0.0, RULE);
            }
            y += 54.0;
        }
        front::hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["↑", "↓"], "Move"), (&["Enter"], "Select"), (&["Esc"], "Continue")]);
    }
}
fn weekend(d: &Saved) -> bool {
    d.rally.as_ref().is_some_and(|r| r.weekend)
}

pub(crate) fn chevron(ui: &mut Ui, x: f32, y: f32, left: bool, c: Color) {
    let d = if left { "M11 2L2 12l9 10" } else { "M2 2l9 10-9 10" };
    let svg = format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="4"/>"#);
    ui.icon(&svg, [0.0, 0.0, 13.0, 24.0], [x, y, 13.0, 24.0], c);
}

/// A key cap; returns its width.
pub(crate) fn key(ui: &mut Ui, k: &str, x: f32, y: f32) -> f32 {
    key_in(ui, k, x, y, INK, WHITE)
}
fn key_in(ui: &mut Ui, k: &str, x: f32, y: f32, ink: Color, paper: Color) -> f32 {
    let turn = match k {
        "↑" => Some(0),
        "→" => Some(90),
        "↓" => Some(180),
        "←" => Some(270),
        _ => None,
    };
    let s = style(19.0, 700.0).wide(88.0);
    let w = if turn.is_some() { 32.0 } else { f32::max(32.0, ui.width(k, &s) + 19.0) };
    ui.framed([x, y, w, 32.0], 5.0, paper, 2.5, ink);
    ui.fill([x + 2.0, y + 27.0, w - 4.0, 3.0], 0.0, ink);
    match turn {
        Some(a) => {
            let svg = format!(r#"<path transform="rotate({a} 10 10)" d="M10 18V4M4 10l6-6 6 6" fill="none" stroke="currentColor" stroke-width="2.6"/>"#);
            ui.icon(&svg, [0.0, 0.0, 20.0, 20.0], [x + 6.5, y + 4.0, 19.0, 19.0], ink);
        }
        None => ui.text(k, x + w / 2.0, y + 1.0, 26.0, s, Center, ink),
    }
    w
}

fn controls(ui: &mut Ui, w: f32, mut y: f32) -> f32 {
    const LIST: [(&str, &[&str], &[&str]); 17] = [
        ("Accelerate", &["W", "↑"], &["RT"]),
        ("Brake, reverse", &["S", "↓"], &["LT"]),
        ("Steer", &["A", "D", "←", "→"], &["Left stick"]),
        ("Handbrake", &["Space"], &["A", "B"]),
        ("Gear up", &["E"], &["RB"]),
        ("Gear down", &["Q"], &["LB"]),
        ("Back to the road (hold), +10 s", &["R"], &["View"]),
        ("Lamps", &["L"], &["↑"]),
        ("Camera", &["C"], &["Y"]),
        ("Look left, back, right", &["V", "B", "N"], &["←", "↓", "→"]),
        ("Look around", &[], &["Right stick"]),
        ("Photo", &["F"], &[]),
        ("Hide interface", &["H"], &["X"]),
        ("Pause", &["P", "Esc"], &["Menu"]),
        ("Sound off, on", &["M"], &[]),
        ("Computer driver", &["Tab"], &[]),
        ("Full screen", &["F11"], &[]),
    ];
    let small = style(21.0, 600.0);
    ui.text("Keyboard", 470.0, y, 40.0, small, Left, SOFT);
    ui.text("Gamepad", 740.0, y, 40.0, small, Left, SOFT);
    y += 40.0;
    for (what, keys, pad) in &LIST {
        ui.text(what, 48.0, y, 42.0, style(24.0, 600.0), Left, INK);
        for (mut x, keys) in [(470.0, keys), (740.0, pad)] {
            for k in *keys {
                x += key(ui, k, x, y + 5.0) + 6.0;
            }
        }
        ui.fill([0.0, y + 42.0, w, 1.5], 0.0, RULE);
        y += 43.5;
    }
    y + 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk() {
        let mut d = Saved::default();
        let mut m = Menu::new(Page::Title);
        assert_eq!((m.key(Key::Ok, &mut d), m.page, m.front()), (None, Page::Main, Some(front::Front::Road)));
        // The rally, and back.
        m.key(Key::Ok, &mut d);
        assert_eq!((m.page, m.front()), (Page::Weekend, Some(front::Front::Road)));
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Rally));
        m.key(Key::Back, &mut d);
        m.key(Key::Down, &mut d);
        // The stage.
        m.key(Key::Ok, &mut d);
        assert_eq!((m.page, m.front()), (Page::Select, Some(front::Front::Covered)));
        // Countries, one after another; the invented stages come last.
        let mut seen = vec![];
        for _ in 0..6 {
            assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
            seen.push(d.plan.place().country.as_str());
        }
        assert_eq!(seen, ["Estonia", "Finland", "France", "Spain", "Sweden", "Other"]);
        assert_eq!(d.plan.stage, "forest");
        // Stages stay within the country.
        m.key(Key::Down, &mut d);
        assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
        assert_eq!((d.plan.stage.as_str(), d.plan.tyre.as_str()), ("snow", "snowStud"));
        // The hour of the start; other weather does not change it.
        for _ in 0..3 {
            m.key(Key::Down, &mut d);
        }
        let usual = d.plan.hour();
        assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
        assert!(d.plan.hour() % 30 == 0 && d.plan.hour() > usual);
        for _ in 0..48 {
            m.key(Key::Left, &mut d);
        }
        assert_eq!(d.plan.hour(), (usual / 30 + 1) * 30);
        m.key(Key::Up, &mut d);
        m.key(Key::Right, &mut d);
        assert_eq!((d.plan.light.as_str(), d.plan.hour()), ("cloudy", (usual / 30 + 1) * 30));
        m.key(Key::Right, &mut d);
        assert_eq!((d.plan.light.as_str(), d.plan.hour()), ("night", (usual / 30 + 1) * 30));
        for _ in 0..5 {
            m.key(Key::Down, &mut d);
        }
        assert_eq!(m.key(Key::Left, &mut d), None);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Drive));
        assert_eq!((m.key(Key::Back, &mut d), m.page, m.at), (None, Page::Main, 1));
        // The garage: paint is kept for each car, the number for all.
        m.key(Key::Down, &mut d);
        m.key(Key::Down, &mut d);
        m.key(Key::Ok, &mut d);
        assert_eq!((m.page, m.front()), (Page::Garage, Some(front::Front::Garage)));
        assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
        assert_eq!(d.look().livery, "glacier");
        assert_eq!(m.key(Key::Next, &mut d), Some(Act::Changed));
        assert_eq!((d.look().car.as_str(), d.look().livery.as_str()), ("vesper", "works"));
        m.key(Key::Down, &mut d);
        m.key(Key::Left, &mut d);
        assert_eq!(d.look().number, 26);
        m.key(Key::Down, &mut d);
        for _ in 1..CARS.len() {
            assert_eq!(m.key(Key::Right, &mut d), None);
        }
        assert_eq!(m.at, CARS.len() + 1);
        m.key(Key::Ok, &mut d);
        assert_eq!(d.plan.car, crate::data::CARS.last().unwrap().id);
        m.key(Key::Left, &mut d);
        m.key(Key::Left, &mut d);
        m.key(Key::Left, &mut d);
        m.key(Key::Ok, &mut d);
        assert_eq!(d.look(), crate::livery::Look { car: "halden".into(), livery: "glacier".into(), number: 26 });
        m.key(Key::Back, &mut d);
        m.key(Key::Down, &mut d);
        // Drives in files: none, then one.
        assert_eq!((m.key(Key::Ok, &mut d), m.page), (Some(Act::Files), Page::Replays));
        assert_eq!(m.key(Key::Ok, &mut d), None);
        m.kept = vec![["Road, car".into(), "1:00.0".into(), "Just now".into()]];
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Open(0)));
        m.key(Key::Back, &mut d);
        // Achievements are only looked at.
        m.key(Key::Down, &mut d);
        assert_eq!((m.key(Key::Ok, &mut d), m.page), (None, Page::Feats));
        assert_eq!((m.key(Key::Ok, &mut d), m.key(Key::Left, &mut d), m.page), (None, None, Page::Feats));
        assert!(m.rows(&d).iter().any(|r| r.name == "Secret"));
        d.feats.insert("slides".into(), "Kaarnajoki".into());
        assert!(!m.rows(&d).iter().any(|r| r.name == "Secret"));
        m.key(Key::Back, &mut d);
        m.key(Key::Down, &mut d);
        m.key(Key::Ok, &mut d);
        assert_eq!(m.page, Page::Settings);
        // Every setting can be changed and put back on every tab.
        for t in 0..TABS.len() {
            for i in 0..m.rows(&d).len() {
                let before = d.settings.clone();
                assert_eq!((m.at, m.tab), (i, t));
                m.key(Key::Left, &mut d);
                assert_ne!(before, d.settings, "tab {t} row {i}");
                m.key(Key::Down, &mut d);
            }
            assert_eq!(m.key(Key::Defaults, &mut d), Some(Act::Changed));
            assert_eq!(d.settings, Settings::default());
            m.key(Key::Next, &mut d);
        }
        m.key(Key::Back, &mut d);
        assert_eq!((m.page, m.at), (Page::Main, 6));
        // Back in the main menu asks before the game ends; another Back, or No, stays.
        for no in [Key::Back, Key::Ok] {
            assert_eq!((m.key(Key::Back, &mut d), m.asked.is_some()), (None, true));
            assert_eq!((m.key(no, &mut d), m.asked.is_some(), m.page, m.at), (None, false, Page::Main, 6));
        }
        m.key(Key::Back, &mut d);
        m.key(Key::Right, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Quit));
        assert_eq!(Menu::new(Page::Pause).key(Key::Back, &mut d), Some(Act::Resume));
        for replay in [false, true] {
            let mut m = Menu { replay, ..Menu::new(Page::Pause) };
            (0..2 + replay as usize).for_each(|_| _ = m.key(Key::Down, &mut d));
            assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Photo));
            m.key(Key::Up, &mut d);
            assert_eq!(m.key(Key::Ok, &mut d), Some(if replay { Act::Replay } else { Act::Restart }));
        }
        // To the steering wheel and back.
        let mut m = Menu::new(Page::Main);
        m.key(Key::Up, &mut d);
        m.key(Key::Up, &mut d);
        m.key(Key::Ok, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Wheel));
        assert_eq!((m.key(Key::Ok, &mut d), m.key(Key::Defaults, &mut d)), (Some(Act::Step), Some(Act::Skip)));
        assert_eq!((m.key(Key::Down, &mut d), m.key(Key::Back, &mut d), m.page), (None, None, Page::Controls));
    }
}
