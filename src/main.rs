//! Scandinavian Flick: the window, the keyboard and the main loop.
use flick::ai::Driver;
use flick::audio::files::Files;
use flick::audio::mix::N;
use flick::audio::voice::How;
use flick::audio::{Music, Sound};
use flick::bar;
use flick::film::{Eye, Film, Fly, Set};
use flick::pad::{Hands, Pads, Press, Setup, STEPS};
use flick::reel::{Do, Reel, Snap};
use flick::scale;
use flick::net::line::{Finder, Net};
use flick::net::party::{Mate, Party, Sheet, COLOURS};
use flick::split::{self, By, Round};
use flick::net::wire::{Pedals, Pose};
use flick::net::{Doing, Offer, Player, Rules};
use flick::clip::{Clip, Start};
use flick::tape::{Tape, Track};
use flick::camera::{snap, Camera, Mode, Showroom, View};
use flick::livery::Look;
use flick::map::Atlas;
use flick::menu::front::{self, Front};
use flick::menu::rally::Record;
use flick::menu::{Act, Key, Menu, Page, Rest};
use flick::rally::{self, Pacer, Rally, Run};
use flick::codriver::Codriver;
use flick::data::{car, Car, TYRES};
use flick::hud::{Hud, Scene};
use flick::feats::{self, Facts, Swing};
use flick::vehicle::faults::{Dead, STEERING};
use flick::race::{self, Fault, Phase, Race};
use flick::render::ui::Ui;
use flick::render::body::Ghost;
use flick::render::{Detail, Dressed, Paint, Trip, Gpu, Half, Lens, Renderer, Shot, Traces};
use flick::store::{self, Plan, Store};
use flick::stage::Stage;
use flick::vehicle::pose::Trail;
use flick::journal::note;
use flick::vehicle::wreck::Wreck;
use flick::vehicle::{Input, Vehicle};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

mod duo;
mod spectate;
use duo::Duo;

const STEP: f64 = 1.0 / 120.0;

struct Options {
    /// Skip the menu.
    straight: bool,
    plan: Plan,
    ai: bool,
    /// Write a picture here instead of opening a window.
    shot: Option<String>,
    at: Option<f64>,
    seconds: f64,
    /// Drive by itself in the window for this long, print the frame rate and quit.
    bench: Option<f64>,
    /// Without dirt on the car.
    plain: bool,
    view: Option<Mode>,
    /// Look at the car from this side instead, degrees from behind.
    orbit: Option<f32>,
    size: [u32; 2],
    /// Percent.
    scale: u8,
    auto: bool,
    /// With --bench: two halves of the window, one above the other or side by side.
    split: Option<bool>,
    detail: Detail,
    mute: bool,
    /// Show this page of the menu in the picture.
    page: Option<Page>,
    /// For tests: keys to press, one each half second.
    keys: Vec<String>,
    /// For tests: where the window opens; it is smaller then.
    window: Option<[f32; 2]>,
    /// Write what is heard here instead of opening a window.
    wav: Option<String>,
    /// For tests: from this second on nobody steers and the throttle is open.
    crash: Option<f64>,
    /// For tests: from this second on the brake is pressed.
    brake: Option<f64>,
    /// For tests: focus and aperture of the picture.
    lens: Option<[f32; 2]>,
    /// For tests: show the drive again from this camera at this second, and with the photo page.
    replay: Option<(Eye, f64)>,
    /// A drive from a file: to watch, or to tell what happened in it.
    open: Option<Clip>,
    tell: bool,
    photo: bool,
    livery: String,
    number: u8,
    /// Show the page of the time of loading.
    loading: bool,
    /// For tests: a ghost drives this many seconds ahead.
    ghost: Option<f64>,
    /// For tests: where the right stick is held.
    look: [f64; 2],
}

const HELP: &str = "scandinavian-flick [options]
Without options the game opens with its menu. Those about the stage, car and camera go straight to the start.
  --stage NAME             forest, snow, ouninpohja, lankamaa, vargasen, ransby, turini, braus, prangli, nouni,
                           postitee, kintsli, polgaste, tabernas, rambla
  --reverse                drive it the other way
  --car NAME               a folder in assets/cars: halden, vesper, tarn, strale
  --light evening|clear|cloudy|mist|rain|night   weather; night is snowfall, evening and clear are a clear sky
  --clock HH:MM            time of day at the start
  --ai                     let the computer drive
  --at METRES              start this far along the stage, without a countdown
  --camera chase|far|bonnet|cockpit|bumper
  --shot FILE.png          save one picture and quit; see also --seconds, --size 1600x900, --orbit DEGREES
  --page NAME              show this page in the picture: title, main, garage, stage, loading, weekend,
                           briefing, pause, results, standings, service, podium, settings, controls
  --livery NAME, --number N   with --shot: paint of the car and its start number
  --wav FILE.wav           save the sound of --seconds of driving and quit
  --crash SECONDS          for tests, with --shot and --wav: let go of the wheel after this long
  --brake SECONDS          the same: press the brake after this long
  --lens METRES,APERTURE   with --shot: focus here with this aperture
  --replay CAMERA,SECOND   with --shot: watch the drive again; cameras are numbered from 0
  --look RIGHT,FORWARD     with --shot: hold the right stick there, each from -1 to 1
  --open FILE.replay       watch a saved drive; also with --shot and --replay
  --tell FILE.replay       write what happened to the car in a saved drive, and quit
  --photo                  with --shot: show the photo page
  --ghost SECONDS          with --shot: a ghost drives this far ahead
  --plain                  with --shot: hide dirt on the car
  --mute                   no sound
  --keys KEYS              for tests: press these keys, one each half second; also wait;
                           fast, which drives by computer at high speed to the finish; crash, which
                           holds the throttle without steering; and NAME.png, which saves the window
  --window X,Y             for tests: open a small window there
  --bench SECONDS          drive by itself this long, print the frame rate and quit
  --scale PERCENT          with --bench or --shot: render scale, 50 to 200
  --auto                   with --bench: automatic resolution
  --split over|beside      with --bench: two drives, one above the other or side by side
  --detail A,B,C           with --bench or --shot: shadow edges 0 to 1, edge smoothing 0 to 1,
                           textures at a slant 0 to 3; may go on with shade in corners, sunbeams,
                           scenery, each 0 or 1
Keys: arrows or WASD drive, space handbrake, Q/E gears, C camera, V B N look left, back and right, L lamps,
      hold R to get back on the road (+10 s), H display, M sound, Tab computer driver,
      F photo, F11 full screen, P or Esc pause. Gamepads and steering wheels: see Controls.";

fn options() -> Result<Options, String> {
    let mut o = Options {
        straight: false,
        plan: Plan::default(),
        ai: false,
        shot: None,
        at: None,
        seconds: 4.0,
        bench: None,
        plain: false,
        livery: String::new(),
        number: 27,
        loading: false,
        view: None,
        orbit: None,
        size: [1600, 900],
        scale: 100,
        auto: false,
        split: None,
        detail: Detail::default(),
        mute: false,
        page: None,
        keys: vec![],
        window: None,
        wav: None,
        crash: None,
        brake: None,
        lens: None,
        replay: None,
        open: None,
        tell: false,
        photo: false,
        ghost: None,
        look: [0.0; 2],
    };
    let mut a = std::env::args().skip(1);
    let mut light = None;
    let mut clock = None;
    while let Some(k) = a.next() {
        o.straight |= ["--stage", "--reverse", "--car", "--light", "--clock", "--ai", "--at", "--camera", "--bench"].contains(&k.as_str());
        let mut v = || a.next().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--stage" => {
                let v = v()?;
                if !rally::PLACES.contains_key(&v) {
                    let all: Vec<_> = rally::PLACES.keys().map(|k| k.as_str()).collect();
                    return Err(format!("no such stage: {v} ({})", all.join(", ")));
                }
                o.plan.go_to(&v);
            }
            "--reverse" => o.plan.reverse = true,
            "--car" => o.plan.car = v()?,
            "--light" => light = Some(v()?),
            "--clock" => {
                let v = v()?;
                let (h, m) = v.split_once(':').ok_or("--clock 19:40")?;
                clock = h.parse::<u32>().ok().zip(m.parse::<u32>().ok()).map(|(h, m)| h * 60 + m).filter(|c| *c < 1440);
                clock.ok_or("--clock 19:40")?;
            }
            "--ai" => o.ai = true,
            "--crash" => o.crash = Some(v()?.parse().map_err(|e| format!("--crash: {e}"))?),
            "--brake" => o.brake = Some(v()?.parse().map_err(|e| format!("--brake: {e}"))?),
            "--lens" => {
                let v = v()?;
                let p = v.split_once(',').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?]));
                o.lens = Some(p.ok_or("--lens METRES,APERTURE")?);
            }
            "--replay" => {
                let v = v()?;
                let p = v.split_once(',').and_then(|(a, b)| Some((*Eye::ALL.get(a.parse::<usize>().ok()?)?, b.parse().ok()?)));
                o.replay = Some(p.ok_or("--replay CAMERA,SECOND")?);
            }
            "--open" | "--tell" => {
                let v = v()?;
                let b = std::fs::read(&v).map_err(|e| format!("{v}: {e}"))?;
                o.open = Some(Clip::read(&b).ok_or(format!("{v} is not a saved drive"))?);
                o.tell |= k == "--tell";
                let c = o.open.as_ref().unwrap();
                (o.plan, o.livery, o.number) = (c.start.plan.clone(), c.livery.clone(), c.number);
            }
            "--photo" => o.photo = true,
            "--look" => {
                let v = v()?;
                let p = v.split_once(',').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?]));
                o.look = p.ok_or("--look RIGHT,FORWARD")?;
            }
            "--window" => {
                let v = v()?;
                let p = v.split_once(',').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?]));
                o.window = Some(p.ok_or("--window X,Y")?);
            }
            "--ghost" => o.ghost = Some(v()?.parse().map_err(|e| format!("--ghost: {e}"))?),
            "--mute" => o.mute = true,
            "--plain" => o.plain = true,
            "--keys" => o.keys = v()?.split(' ').rev().map(String::from).collect(),
            "--page" => o.page = Some(match v()?.as_str() {
                "title" => Page::Title,
                "main" => Page::Main,
                "garage" => Page::Garage,
                "stage" => Page::Select,
                "loading" => {
                    o.loading = true;
                    Page::Select
                }
                "pause" => Page::Pause,
                "weekend" => Page::Weekend,
                "briefing" => Page::Briefing,
                "standings" => Page::Standings,
                "service" => Page::Service,
                "podium" => Page::Podium,
                "results" => Page::Results,
                "settings" => Page::Settings,
                "controls" => Page::Controls,
                "feats" => Page::Feats,
                x => return Err(format!("no such page: {x}")),
            }),
            "--livery" => o.livery = v()?,
            "--number" => o.number = v()?.parse().map_err(|e| format!("--number: {e}"))?,
            "--wav" => o.wav = Some(v()?),
            "--shot" => o.shot = Some(v()?),
            "--at" => o.at = Some(v()?.parse().map_err(|e| format!("--at: {e}"))?),
            "--seconds" => o.seconds = v()?.parse().map_err(|e| format!("--seconds: {e}"))?,
            "--bench" => {
                o.bench = Some(v()?.parse().map_err(|e| format!("--bench: {e}"))?);
                o.ai = true;
            }
            "--orbit" => o.orbit = Some(v()?.parse().map_err(|e| format!("--orbit: {e}"))?),
            "--scale" => o.scale = v()?.parse().ok().filter(|s| (50..=200).contains(s)).ok_or("--scale 50 to 200")?,
            "--auto" => o.auto = true,
            "--split" => o.split = Some(v()? == "beside"),
            "--detail" => {
                let n: Vec<u8> = v()?.split(',').filter_map(|n| n.parse().ok()).collect();
                let &[shadows @ 0..=1, smooth @ 0..=1, slant @ 0..=3, ref more @ ..] = &n[..] else { return Err("--detail 1,1,2".into()) };
                let on = |i: usize| more.get(i) != Some(&0);
                o.detail = Detail { shadows, smooth, slant, shade: on(0), beams: on(1), scenery: on(2) };
            }
            "--size" => {
                let v = v()?;
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                o.size = [w.parse().map_err(|_| "--size WxH")?, h.parse().map_err(|_| "--size WxH")?];
            }
            "--camera" => o.view = Some(match v()?.as_str() {
                "chase" => Mode::Chase,
                "far" => Mode::Far,
                "bonnet" => Mode::Bonnet,
                "cockpit" => Mode::Cockpit,
                "bumper" => Mode::Bumper,
                x => return Err(format!("no such camera: {x}")),
            }),
            _ => return Err(HELP.into()),
        }
    }
    if !flick::data::CARS.iter().any(|c| c.id == o.plan.car) {
        let all: Vec<_> = flick::data::CARS.iter().map(|c| c.id.as_str()).collect();
        return Err(format!("no such car: {} ({})", o.plan.car, all.join(", ")));
    }
    if let Some(l) = light {
        let all: Vec<_> = o.plan.place().conditions.keys().map(|k| k.as_str()).collect();
        if !all.contains(&l.as_str()) {
            return Err(format!("no such light on this stage: {l} ({})", all.join(", ")));
        }
        o.plan.light = l;
        o.plan.tyre = o.plan.suggested().into();
    }
    o.plan.clock = clock.or(o.plan.clock);
    Ok(o)
}

/// Seconds before a car that cannot go on, or hardly, is told to be parked.
const PARKED: f64 = 3.5;
const LIMP: f64 = 12.0;
/// Seconds at the end of a drive that are shown behind its results.
const TAIL: f64 = 16.0;

/// Times to drive against.
struct Versus {
    name: String,
    times: [f64; 4],
    pacer: Pacer,
}

struct Game {
    plan: Plan,
    /// It is so late, or early.
    dark: bool,
    lamps: bool,
    /// The computer has driven some of this run.
    aided: bool,
    stage: Stage,
    car: &'static Car,
    v: Vehicle,
    ai: Driver,
    auto: bool,
    cam: Camera,
    left: f64,
    trail: Trail,
    start: f64,
    race: Race,
    rolling: bool,
    /// Seconds since the car was put at the start.
    waited: f64,
    /// Times at the splits and the finish as they come, and the best so far.
    times: [Option<f64>; 4],
    best: Option<[f64; 4]>,
    hud: Hud,
    s: f64,
    /// Seconds the car has stood without drive, and without a wheel or steering.
    idle: [f64; 2],
    snd: Option<(Sound, Codriver)>,
    /// This drive, and the best one to drive against.
    tape: Tape,
    track: Track,
    ghost: Option<Track>,
    /// The other players, and the seconds to our start.
    mates: Vec<Mate>,
    wait: Option<f64>,
    /// Steps driven since the start was made ready, and where the car was lately, for the others.
    beat: u32,
    news: Option<Pose>,
    launch: race::Launch,
    /// What the handbrake is called on what the driver holds.
    hand: &'static str,
    /// Whose time is the one to beat, if it is another player's.
    ahead: Option<(u32, f64)>,
    /// Damage the car starts with, the repairs done since, and how it is set up.
    wreck: Option<Wreck>,
    fixed: Vec<String>,
    tune: flick::service::Tune,
    /// "SS3" and the name of the stage in this rally.
    label: String,
    name: String,
    versus: Option<Versus>,
    /// The fastest rival on the way, and all of them.
    leader: Option<Pacer>,
    field: Vec<Run>,
    /// For the achievements.
    facts: Facts,
    swing: Swing,
    /// The car as it crossed the finish line.
    worn: Option<Option<Wreck>>,
}

impl Game {
    fn new(plan: &Plan, at: Option<f64>, rolling: bool) -> Game {
        Game::on(Stage::build(plan.course(), plan.reverse, true), plan, at, rolling)
    }
    fn on(stage: Stage, plan: &Plan, at: Option<f64>, rolling: bool) -> Game {
        let car = car(&plan.car);
        let v = Vehicle::new(car, &stage, Default::default());
        let ai = Driver::new(&stage, car, 0.9, Some(&TYRES[&plan.tyre].on(&plan.light)));
        let race = Race::new(&stage);
        let start = at.unwrap_or(race.start_spot);
        let mut g = Game {
            plan: plan.clone(),
            dark: plan.sun().dark(),
            lamps: plan.sun().low(),
            aided: false,
            stage,
            car,
            v,
            ai,
            auto: false,
            cam: Camera::new(Mode::Chase),
            left: 0.0,
            trail: Trail::default(),
            start,
            race,
            rolling,
            waited: 0.0,
            times: [None; 4],
            best: None,
            hud: Hud::new(false),
            s: start,
            idle: [0.0; 2],
            snd: None,
            tape: Tape::default(),
            track: Track::default(),
            ghost: None,
            mates: vec![],
            wait: None,
            beat: 0,
            news: None,
            launch: Default::default(),
            hand: "Space",
            ahead: None,
            wreck: None,
            fixed: vec![],
            tune: Default::default(),
            label: String::new(),
            name: String::new(),
            versus: None,
            leader: None,
            field: vec![],
            facts: Facts::default(),
            swing: Swing::default(),
            worn: None,
        };
        g.enter(None, false);
        g.line_up();
        g
    }

    /// Takes over damage, setup and rivals. `best`: compare with your own best time, if there is one.
    fn enter(&mut self, rally: Option<&Rally>, best: bool) {
        let st = &self.stage;
        let lines: Vec<f64> = [st.start_s].iter().chain(&st.splits).chain([&st.finish_s]).map(|s| *s as f64).collect();
        let versus = |name: &str, times: [f64; 4]| Versus { name: name.into(), times, pacer: Pacer::new(&lines, &times) };
        let own = self.best.map(|b| versus("Your best", b));
        (self.wreck, self.fixed, self.tune) = Default::default();
        (self.label, self.name) = (String::new(), st.name.into());
        (self.leader, self.field, self.versus) = (None, vec![], None);
        let Some(r) = rally else {
            self.versus = own;
            return;
        };
        (self.wreck, self.fixed, self.tune) = (r.wreck.clone(), r.fixed.clone(), r.tune);
        if r.weekend {
            self.label = r.stop().label.clone();
        }
        self.name = r.stop().title.clone();
        let t = r.target();
        let who = versus(t.who.rsplit(' ').next().unwrap_or(t.who), t.times);
        self.leader = Some(who.pacer.clone());
        self.field = r.field();
        self.versus = own.filter(|_| best).or(Some(who));
    }
    /// Another car on the same road.
    fn change_car(&mut self, id: &str) {
        self.car = car(id);
        self.plan.car = id.into();
        self.ai = Driver::new(&self.stage, self.car, 0.9, Some(&TYRES[&self.plan.tyre].on(&self.plan.light)));
        self.line_up();
    }

    /// Where there is room to go round the car: flat road without trees beside it.
    fn show_place(&self) -> f64 {
        let st = &self.stage;
        let bad = |i: &usize| {
            let i = *i;
            let (x, y, z) = (st.x[i] as f64, st.y[i] as f64, st.z[i] as f64);
            let near: f64 = st
                .solids
                .iter()
                .filter(|s| s.y + s.h > y + 0.8)
                .map(|s| (s.x - x).hypot(s.z - z))
                .filter(|d| *d < 11.0)
                .map(|d| if d < 9.4 { 1.0 } else { 0.3 })
                .sum();
            let slope = (st.y[i + 3] - st.y[i - 3]).abs() as f64 / 6.0 + st.bank[i].abs() as f64;
            near + slope * 14.0 + (i - st.start_s) as f64 * 0.001
        };
        let all = (st.start_s + 24..(st.n - 20).min(st.start_s + 700)).step_by(6);
        all.min_by(|a, b| bad(a).total_cmp(&bad(b))).unwrap_or(st.start_s + 60) as f64
    }
    /// Puts the car where the pages around a drive show it. What is on tape stays there.
    fn show_off(&mut self, f: Front) {
        self.place();
        if !matches!(f, Front::Grid | Front::Service) {
            self.v.set_wreck(None, &[]);
            self.v.reset(&self.stage, self.start, 0.0);
        }
        match f {
            Front::Covered | Front::Rerun => {}
            Front::Grid | Front::Podium => {
                let s = self.stage.start_s as f64 + 4.0;
                if f == Front::Podium {
                    self.v.reset(&self.stage, s, 0.0);
                    self.s = s;
                }
                self.v.hold = true;
                for _ in 0..60 {
                    self.idle(f, None);
                }
            }
            Front::Garage | Front::Service => {
                let s = self.show_place();
                self.v.reset(&self.stage, s, 0.0);
                (self.v.hold, self.s) = (true, s);
                for _ in 0..60 {
                    self.idle(f, None);
                }
            }
            Front::Road => {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_nanos());
                let (from, to) = (self.stage.start_s as f64 + 40.0, self.stage.finish_s as f64 - 1200.0);
                self.s = from + (to - from).max(0.0) * (t % 1000) as f64 / 1000.0;
                self.v.reset(&self.stage, self.s, 0.0);
                self.v.hold = false;
                for _ in 0..700 {
                    self.idle(f, None);
                }
            }
        }
        self.trail.snap(&self.v);
    }
    /// A step of what goes on behind those pages; nothing counts and nothing is kept.
    fn idle(&mut self, f: Front, r: Option<&mut Renderer>) {
        let i = if f == Front::Road { self.ai.control(&self.stage, &self.v, STEP) } else { Input::default() };
        self.v.step(&self.stage, STEP, Some(&i));
        if f != Front::Road {
            // It stands, but nobody has a foot on the brake.
            (self.v.brake, self.v.handbrake) = (0.0, 0.0);
        }
        self.trail.take(&self.v);
        self.s = self.stage.project(self.v.pos[0], self.v.pos[2], Some(self.s)).0;
        let events = std::mem::take(&mut self.v.events);
        for e in &events {
            self.stage.knock(&e.kind);
        }
        if let Some(r) = r {
            for e in &events {
                r.event(&self.stage, &self.v, e);
            }
        }
    }
    /// How it is seen.
    fn scene(&self, f: Front, film: &mut Film, room: &mut Showroom, push: f64, dt: f64) -> (View, Option<Lens>) {
        if f == Front::Road {
            return film.view(&self.stage, &self.v, self.s, Eye::Trackside, 0.0, dt);
        }
        let (view, focus, fstop) = match f {
            Front::Grid => (room.line(&self.stage, &self.v, dt), 5.6, 2.8),
            Front::Podium => (room.podium(&self.stage, &self.v, dt), 8.5, 4.0),
            _ => (room.view(&self.stage, &self.v, push, dt), 7.4, 5.6),
        };
        (view, Some(Lens { focus, fstop, fine: false }))
    }

    fn apply(&mut self, s: &store::Settings) {
        let v = &mut self.v.settings;
        (v.abs, v.tc, v.stability) = (s.abs as u8 as f64, s.tc as f64 / 2.0, s.stability as f64 / 2.0);
        (v.steer_assist, v.auto_gear) = (s.steer_assist as f64 / 2.0, s.auto_gear);
        v.damage = s.damage as f64 / 2.0;
        let mode = Mode::ALL[s.camera.min(4) as usize];
        if mode != self.cam.mode {
            self.cam.mode = mode;
            self.cam.cut();
        }
        self.hud.mph = s.mph;
        if let Some((snd, co)) = &mut self.snd {
            let v = |n: u8| n as f64 / 100.0;
            let o = &mut snd.volumes;
            (o.master, o.engine, o.effects) = (v(s.vol_master), v(s.vol_engine), v(s.vol_effects));
            (o.voice, o.music) = (v(s.vol_voice), v(s.vol_music));
            snd.voice_on = s.voice;
            snd.levels();
            co.timing(s.call_timing);
        }
    }

    /// Puts the car at the start with everything reset.
    fn line_up(&mut self) {
        (self.tape, self.track) = Default::default();
        self.tape.go = self.rolling.then_some(0);
        self.tape.start = Some(self.place());
    }
    /// It is a new car each time: nothing is left of the drive before, so what is told here and the
    /// driver's input make the same drive again.
    fn place(&mut self) -> Start {
        self.stage.stand();
        let start = Start {
            plan: self.plan.clone(),
            settings: self.v.settings,
            s: self.start,
            wreck: self.wreck.clone(),
            fixed: self.fixed.clone(),
            tune: self.tune,
        };
        self.v = start.car(&self.stage);
        self.trail.snap(&self.v);
        self.ai.reset();
        self.cam.cut();
        self.race = Race::new(&self.stage);
        if self.rolling {
            self.race.rolling(self.start);
        }
        self.v.hold = !self.rolling;
        (self.beat, self.news, self.launch) = (0, None, Default::default());
        self.hud = Hud::new(self.hud.mph);
        (self.left, self.aided, self.idle) = (0.0, false, [0.0; 2]);
        (self.waited, self.times, self.s) = (0.0, [None; 4], self.start);
        self.worn = None;
        (self.facts, self.swing) = (Facts::default(), Swing::new(&self.stage));
        start
    }

    fn listen(&mut self, mut snd: Sound) {
        let co = Codriver::new(&self.stage, &mut snd);
        self.snd = Some((snd, co));
    }

    /// Sound and co-driver, once per picture.
    fn hear(&mut self, view: &View, dt: f64) {
        let Some((snd, co)) = &mut self.snd else { return };
        snd.update(&self.stage, &self.v, view, self.cam.mode, dt);
        let (s, d) = self.stage.project(self.v.pos[0], self.v.pos[2], Some(self.s));
        let hw = self.stage.hw[(s.round().max(0.0) as usize).min(self.stage.n - 1)] as f64;
        match self.race.phase {
            Phase::Running => {
                co.watch(dt, &self.v, d.abs() - hw > 0.9, self.dark, snd);
                co.update(dt, s, self.v.speed, snd);
            }
            Phase::Arrive | Phase::Countdown => {
                co.rest();
                co.update(dt, s, 0.0, snd);
            }
            _ => co.rest(),
        }
    }

    /// To the start, with the co-driver ready.
    fn restart(&mut self) {
        self.line_up();
        if let Some((snd, co)) = &mut self.snd {
            snd.hush();
            snd.moved();
            co.restart(self.start);
            if !self.rolling {
                co.ready(snd);
            }
            co.opening(self.start, snd);
        }
    }

    /// The rules of the stage, and what is heard and shown about them.
    fn judge(&mut self) {
        let (s, d) = self.stage.project(self.v.pos[0], self.v.pos[2], Some(self.s));
        self.s = s;
        self.waited += STEP;
        let busy = self.snd.as_ref().is_some_and(|(_, co)| co.busy());
        if self.race.phase == Phase::Arrive && (self.waited < 3.1 && self.snd.is_some() || busy && self.waited < 9.0) {
            return;
        }
        let i = (s.round().max(0.0) as usize).min(self.stage.n - 1);
        let vs = self.v.vel[0] * self.stage.tx[i] as f64 + self.v.vel[2] * self.stage.tz[i] as f64;
        self.race.update(STEP, &race::Car { s, d, speed: self.v.speed, vs, up: self.v.up_y });
        for e in std::mem::take(&mut self.race.events) {
            let (line, time) = match &e {
                race::Event::Split { index, time, .. } => (*index, *time),
                race::Event::Finish { time, .. } => (3, *time),
                _ => (0, f64::MAX),
            };
            let against = self.versus.as_ref().map(|v| v.times);
            let place = (!self.field.is_empty()).then(|| Rally::place(&self.field, line, time));
            self.hud.event(&e, against.as_ref(), place);
            match &e {
                race::Event::Go => {
                    self.v.hold = false;
                    self.tape.go = Some(self.tape.len());
                }
                race::Event::Split { index, time, .. } => {
                    self.times[*index] = Some(*time);
                    self.tape.splits.push(self.tape.len());
                }
                race::Event::Finish { time, .. } => {
                    self.times[3] = Some(*time);
                    self.worn = Some(self.v.wreck());
                    let wheels_off = self.v.wheels.iter().filter(|w| w.lost).count();
                    self.facts = Facts { finished: true, doors_off: self.v.doors_off(), wheels_off, ..self.facts };
                }
                _ => {}
            }
            let better = place == Some(1) || self.times[3].is_some_and(|t| self.best.is_some_and(|b| t < b[3]));
            let Some((snd, co)) = &mut self.snd else { continue };
            let urgent = How { urgent: true, ..How::default() };
            match e {
                race::Event::Count(n) => snd.count(n),
                race::Event::Go => snd.go(),
                race::Event::Split { index, time, .. } => {
                    snd.ui("ui_split");
                    if let Some(b) = against {
                        co.split(time - b[index], snd);
                    }
                }
                race::Event::Finish { time, .. } => {
                    snd.crowd(1.0);
                    let slow = against.is_some_and(|b| time - b[3] > 3.0);
                    let what = if better { "finishbest" } else if slow { "finishbad" } else { "finishgood" };
                    snd.say(&[what], How { wait: 4.0, ..How::default() });
                }
                race::Event::Penalty(f, _) => {
                    snd.ui("ui_error");
                    if f == Fault::FalseStart {
                        snd.say(&["falsestart"], How::default());
                    }
                }
                race::Event::WrongWay(true) => {
                    snd.say(&["wrongway"], urgent);
                }
                _ => {}
            }
        }
    }

    /// The times of a drive that counts.
    fn valid(&self) -> Option<[f64; 4]> {
        let [Some(a), Some(b), Some(c), Some(d)] = self.times else { return None };
        (!self.aided && !self.rolling).then_some([a, b, c, d])
    }

    fn step(&mut self, input: &Input, mut r: Option<&mut Renderer>) {
        self.aided |= self.auto;
        let i = match (self.auto, self.race.phase) {
            (true, Phase::Arrive) => Input::default(),
            (true, Phase::Countdown) => {
                Input { throttle: (self.race.countdown < 1.5) as u8 as f64, ..Input::default() }
            }
            (true, _) => self.ai.control(&self.stage, &self.v, STEP),
            _ => *input,
        };
        let held = race::Launch::held(i.throttle, i.brake, i.handbrake);
        // In the countdown the car is the driver's. It stands by itself only as long as nobody does anything.
        if self.race.phase == Phase::Countdown && !self.auto {
            self.v.hold = held && i.handbrake <= 0.25 && self.v.speed < 0.5;
        }
        self.tape.before(&self.v, &i, self.lamps, self.s);
        self.v.step(&self.stage, STEP, Some(&i));
        self.trail.take(&self.v);
        self.beat += 1;
        if self.beat % 4 == 0 {
            let steer = (self.v.wheels[0].steer + self.v.wheels[1].steer) / 2.0;
            let (pos, quat) = (self.v.pos.map(|x| x as f32), self.v.quat.map(|x| x as f32));
            let v = &self.v;
            let hands = Pedals {
                rpm: v.engine.rpm as f32,
                gas: v.throttle as f32,
                brake: v.brake as f32,
                gear: v.gear as i8,
                hand: v.handbrake > 0.5,
                lamps: self.lamps,
            };
            self.news = Some(Pose { t: (self.beat as f64 * STEP) as f32, pos, quat, steer: steer as f32, hands });
        }
        for e in std::mem::take(&mut self.v.events) {
            self.stage.knock(&e.kind);
            self.tape.event(&e);
            use flick::vehicle::EventKind::*;
            if matches!(e.kind, Hit { solid: Some(_), .. } | Scrape { solid: Some(_), .. } | Crunch { .. } | Roll) {
                self.swing.spoil();
            }
            if let Some(r) = &mut r {
                r.event(&self.stage, &self.v, &e);
            }
            if let Some((snd, co)) = &mut self.snd {
                snd.event(&self.stage, &e);
                co.event(&e);
            }
        }
        self.judge();
        let clock = if self.race.phase == Phase::Countdown { -self.race.countdown } else { self.race.clock };
        if matches!(self.race.phase, Phase::Countdown | Phase::Running) && !self.auto && !self.rolling {
            if let Some(t) = self.launch.add(clock, held, self.v.speed) {
                self.hud.reaction(t, self.race.penalties.iter().any(|p| p.fault == Fault::FalseStart));
            }
        }
        if self.race.phase == Phase::Running {
            self.track.add(self.race.clock, &self.v);
            self.facts.flick |= self.swing.add(self.s, self.v.beta, self.v.speed);
            self.facts.dead |= matches!(self.v.damage().faults.dead, Some(Dead::Smashed | Dead::Seized));
        }
        let still = self.race.phase == Phase::Running && self.v.speed < 1.5;
        let since = |t: f64, on: bool| if on && still { t + STEP } else { 0.0 };
        let was = self.idle[0];
        let odd = self.v.effects.n_lost > 0 || self.v.damage().faults.h[STEERING] > 0.9;
        self.idle = [since(was, !self.v.drives()), since(self.idle[1], odd)];
        if let (true, Some((_, co))) = (was <= PARKED && self.idle[0] > PARKED, &mut self.snd) {
            co.parked();
        }
        if self.auto && self.ai.wants_reset {
            self.recover();
            if let Some(r) = r {
                r.moved();
            }
        }
    }

    fn recover(&mut self) {
        self.ai.reset();
        let Some(s) = self.race.reset(self.s) else { return };
        self.tape.reset(s);
        self.swing.spoil();
        self.v.reset(&self.stage, s, 0.0);
        self.trail.snap(&self.v);
        self.s = s;
        self.cam.cut();
        if let Some((snd, co)) = &mut self.snd {
            snd.moved();
            co.reset(s);
        }
    }

    /// How far behind the times to beat: now, or at the finish.
    fn behind(&self) -> Option<f64> {
        let v = self.versus.as_ref()?;
        match self.race.phase {
            Phase::Running => Some(self.race.clock + self.race.penalty - v.pacer.time(self.race.max_s)),
            _ => self.times[3].map(|t| t - v.times[3]),
        }
    }
    /// The car stands and hardly gets going again.
    fn parked(&self) -> bool {
        self.idle[0] > PARKED || self.idle[1] > LIMP
    }
    fn rest(&self) -> Rest {
        let r = &self.race;
        let diff = |i: usize, t: f64| self.versus.as_ref().map(|v| t - v.times[i]);
        Rest {
            label: self.label.clone(),
            title: self.name.clone(),
            time: (!matches!(r.phase, Phase::Arrive | Phase::Countdown)).then(|| r.finish.unwrap_or(r.clock + r.penalty)),
            penalty: r.penalty,
            splits: self.times[..3].iter().enumerate().filter_map(|(i, t)| t.map(|t| (t, diff(i, t)))).collect(),
        }
    }
    /// This drive for the tables.
    fn run(&self, reason: Option<&str>) -> Run {
        let mut penalties: Vec<(Fault, usize, f64)> = vec![];
        for p in &self.race.penalties {
            match penalties.iter_mut().find(|q| q.0 == p.fault) {
                Some(q) => (q.1, q.2) = (q.1 + 1, q.2 + p.sec),
                None => penalties.push((p.fault, 1, p.sec)),
            }
        }
        Run {
            splits: self.times[..3].to_vec(),
            time: self.times[3],
            reason: reason.filter(|_| self.times[3].is_none()).map(Into::into),
            penalty: self.race.penalty,
            penalties,
            top_speed: self.race.top_speed,
            average: if self.race.clock > 0.0 {
                (self.race.max_s.min(self.stage.finish_s as f64) - self.stage.start_s as f64).max(0.0) / self.race.clock
            } else {
                0.0
            },
            ..Run::default()
        }
    }

    fn show(&mut self, ui: &mut Ui, view: &View, [w, h]: [u32; 2], half: Option<f32>, s: &store::Settings, dt: f64) {
        let page = ui.begin(w, h, half.unwrap_or(1.0) * s.ui_scale as f32 / 100.0);
        let mut names = vec![];
        for m in &self.mates {
            let Some(g) = &m.ghost else { continue };
            let at = glam::Vec3::new(g.pos[0] as f32, g.pos[1] as f32 + 1.5, g.pos[2] as f32) - view.pos;
            let [x, y, z] = [view.axes.x_axis, view.axes.y_axis, view.axes.z_axis].map(|a| a.dot(at));
            let a = self.seen(&g.pos, FAR) * ((z - 4.0) / 6.0).clamp(0.0, 1.0);
            if a > 0.02 {
                let k = page[1] / 2.0 / (view.fov / 2.0).tan() / z;
                names.push(([page[0] / 2.0 + x * k, page[1] / 2.0 - y * k], m.name.as_str(), m.colour, a));
            }
        }
        flick::hud::names(ui, &names);
        let co = self.snd.as_ref().map(|(_, co)| co);
        let scene = Scene {
            stage: &self.stage,
            race: &self.race,
            v: &self.v,
            s: self.s,
            notes: co.filter(|_| s.notes).map_or(vec![], |c| c.notes()),
            subtitle: match co {
                Some(c) => {
                    let t = if s.subtitles { c.subtitle() } else { String::new() };
                    if t.is_empty() { c.remark().into() } else { t }
                }
                None => String::new(),
            },
            parked: self.parked(),
            lamps: self.lamps,
            label: &self.label,
            title: &self.name,
            versus: self.versus.as_ref().map(|v| (v.name.as_str(), self.behind())),
            mates: &self.mates,
            wait: self.wait,
            hand: self.hand,
            half: half.is_some(),
            ghost: self.ghost.as_ref().filter(|_| s.ghost && self.mates.is_empty() && self.race.phase == Phase::Running).and_then(|g| {
                let [x, _, z] = g.place(self.race.clock)?;
                Some(self.stage.project(x as f64, z as f64, None).0)
            }),
            rival: self.leader.as_ref().filter(|_| self.race.phase == Phase::Running).map(|l| l.station(self.race.clock)),
        };
        self.hud.draw(ui, page, &scene, dt);
    }

    /// For the dashboard, of this drive or of its replay.
    fn trip(&self, watch: Option<&Reel>, mph: bool) -> Trip {
        let (s, clock) = match watch {
            Some(r) => (r.player.s, self.tape.clock(r.player.at)),
            None => (self.s, self.race.clock),
        };
        Trip { way: (s - self.start).max(0.0), clock, mph }
    }

    /// How the drive stands, for the others.
    fn doing(&self) -> Doing {
        match self.race.phase {
            Phase::Arrive => Doing::Ready,
            Phase::Countdown | Phase::Running => Doing::Driving,
            Phase::Finished | Phase::Done => Doing::Finished,
            Phase::Retired => Doing::Out,
        }
    }
    /// The others' times take the place of the rivals'.
    fn compare(&mut self, sheet: &Sheet) {
        let round = sheet.room.round;
        let list: Vec<_> = sheet.round().into_iter().filter(|p| p.id != sheet.id && p.drive.round == round).collect();
        let run = |p: &&Player| {
            let d = &p.drive;
            Run { splits: (0..3).map(|i| d.splits.get(i).copied()).collect(), time: d.time, ..Run::default() }
        };
        self.field = list.iter().map(run).collect();
        let done = list.iter().filter(|p| p.drive.splits.len() == 3).filter_map(|p| Some((p, p.drive.time?)));
        let Some((p, t)) = done.min_by(|a, b| a.1.total_cmp(&b.1)) else { return };
        if self.ahead != Some((p.id, t)) {
            self.ahead = Some((p.id, t));
            let st = &self.stage;
            let lines: Vec<f64> = [st.start_s].iter().chain(&st.splits).chain([&st.finish_s]).map(|s| *s as f64).collect();
            let times = [p.drive.splits[0], p.drive.splits[1], p.drive.splits[2], t];
            // What came in need not make sense.
            if times.windows(2).all(|w| 0.0 < w[0] && w[0] < w[1]) {
                self.versus = Some(Versus { name: p.name.clone(), times, pacer: Pacer::new(&lines, &times) });
            }
        }
    }
    /// The cars of the others, clear unless they are on top of ours or far away.
    fn haunts(&self) -> Vec<Ghost> {
        let mut l: Vec<_> = self.mates.iter().filter_map(|m| m.ghost).collect();
        for g in &mut l {
            // They are to be seen better than your own best drive.
            g.strength = 1.8 * self.seen(&g.pos, FAR);
        }
        l
    }
    fn seen(&self, pos: &[f64; 3], end: f64) -> f32 {
        let far = pos.iter().zip(&self.v.pos).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
        if far > end { 0.0 } else { ((far - 1.5) / 4.0).clamp(0.0, 1.0) as f32 }
    }
    /// The ghost beside the car as it is drawn, `ahead` seconds earlier than it was.
    fn haunt(&self, ahead: f64) -> Option<Ghost> {
        if self.race.phase != Phase::Running {
            return None;
        }
        // The picture is a little behind the clock.
        let at = self.race.clock - STEP + self.left + ahead;
        let mut g = self.ghost.as_ref()?.at(at, self.car.wheel.radius)?;
        g.strength = self.seen(&g.pos, 260.0);
        Some(g)
    }

    /// For the reports of --bench, --shot and --wav.
    fn title(&self) -> String {
        let t = self.race.finish.unwrap_or(self.race.clock + self.race.penalty);
        let gear = match self.v.gear {
            -1 => "R".to_string(),
            0 => "N".to_string(),
            g => g.to_string(),
        };
        format!(
            "{} · {} · {:.0} km/h · gear {gear} · {}:{:05.2}{}",
            self.stage.name,
            self.car.name,
            self.v.speed * 3.6,
            (t / 60.0) as u32,
            t % 60.0,
            if self.race.finish.is_some() { " · finished" } else { "" }
        )
    }
}

/// Metres at which other players can be seen.
const FAR: f64 = 600.0;

/// A rally with made-up times that has come to this page, for pictures.
fn sample(p: Page, plan: &Plan, wreck: Option<Wreck>) -> Rally {
    let mut r = Rally::weekend(plan, "national", 27, &Default::default(), 5);
    let stages = match p {
        Page::Weekend | Page::Briefing => 0,
        Page::Podium => r.legs.len(),
        Page::Service => 1,
        _ => 3,
    };
    for i in 0..stages {
        let t = r.target();
        let time = |k: usize| Some((t.times[k] * (1.03 - 0.008 * i as f64) * 10.0).round() / 10.0);
        let penalties = vec![(Fault::Cut, 2, 10.0), (Fault::Reset, 1, 10.0)];
        let you = Run { splits: (0..3).map(time).collect(), time: time(3), penalty: 20.0, penalties, top_speed: 47.2, average: 28.0, ..Run::default() };
        r.finish(you, wreck.clone());
        if i + 1 < stages {
            let tyre = r.at_service(&Default::default()).map(|s| s.tyre).unwrap_or_default();
            r.leave_service(&[], &tyre);
        }
    }
    r
}

fn picture(o: &Options, path: &str) {
    let t = Instant::now();
    let mut g = Game::new(&o.plan, o.at, o.at.is_some());
    let view = o.view.map_or(0, |v| v as u8);
    let prefs = store::Settings { subtitles: true, camera: view, ..Default::default() };
    g.auto = true;
    let gpu = Gpu::new(&flick::render::instance(), None);
    let f = wgpu::TextureFormat::Rgba8Unorm;
    let look = Look { car: o.plan.car.clone(), livery: o.livery.clone(), number: o.number };
    let mut r = Renderer::new(&gpu, f, &g.stage, &look, &o.plan.daylight());
    let mut ui = Ui::new(&gpu, f);
    // The notes on the display come from the co-driver, who needs the sounds.
    let mut mix = Files::load("assets/audio").ok().map(|f| {
        let (snd, mix) = Sound::silent(Arc::new(f), &g.stage, g.car, 48000.0);
        g.listen(snd);
        mix
    });
    g.apply(&prefs);
    if !g.rolling {
        g.enter(Some(&Rally::single(&o.plan, "national", o.number, 5)), false);
    }
    g.restart();
    println!("loaded in {:.1} s", t.elapsed().as_secs_f64());
    let [w, h] = o.size;
    let tex = canvas(&gpu, f, w, h);
    let view = tex.create_view(&Default::default());
    let frames = (o.seconds * 60.0) as usize;
    if let Some(ahead) = o.ghost {
        for _ in 0..((o.seconds + ahead + 2.0) * 120.0) as usize {
            g.step(&Input::default(), None);
        }
        g.ghost = Some(std::mem::take(&mut g.track));
        g.restart();
    }
    if let Some(p) = o.page.filter(|p| Menu::new(*p).front().is_some()) {
        front_picture(o, p, &mut g, &mut r, &mut ui, &gpu, &tex);
        image::save_buffer(path, &pixels(&gpu, &tex), w, h, image::ColorType::Rgba8).unwrap();
        return;
    }
    let frames = if let Some(c) = &o.open {
        g.tape = c.drive(&g.stage, |_, _, _| {}).0;
        0
    } else {
        frames.max(1)
    };
    let mut time = 0.0;
    for i in 0..frames {
        let after = |t: Option<f64>| t.is_some_and(|t| i as f64 >= t * 60.0);
        g.auto = !after(o.crash) && !after(o.brake);
        let brake = after(o.brake) as u8 as f64;
        for _ in 0..2 {
            g.step(&Input { throttle: 1.0 - brake, brake, ..Input::default() }, Some(&mut r));
        }
        g.cam.look = o.look;
        let mut v = g.cam.update(&g.stage, &g.v, 1.0 / 60.0);
        g.hear(&v, 1.0 / 60.0);
        if let Some(m) = &mut mix {
            for _ in (i * 800 / N)..((i + 1) * 800 / N) {
                m.block();
            }
        }
        if let Some(a) = o.orbit {
            v = v.round(&g.v, a.to_radians(), 1.0);
        }
        // The last seconds are drawn, for dust and other things that build up.
        g.hud.tick(if i + 180 >= frames { 0.0 } else { 1.0 / 60.0 });
        if i + 180 >= frames {
            r.fill = true;
            let t = Instant::now();
            g.v.dress(1.0);
            let mut shot = Shot::new(v, Some(&g.v), g.lamps, 1.0 / 60.0);
            shot.dirt = !o.plain;
            shot.scale = o.scale as f32 / 100.0;
            shot.detail = o.detail;
            shot.trip = g.trip(None, false);
            shot.lens = o.lens.map(|[focus, fstop]| Lens { focus, fstop, fine: true });
            shot.ghosts = o.ghost.and_then(|a| g.haunt(a)).into_iter().collect();
            r.draw(&g.stage, &shot, &view, w, h);
            if let Some(p) = o.page {
                let page = ui.begin(w, h, 1.0);
                let mut m = Menu::new(p);
                (m.rest, m.replay) = (g.rest(), true);
                m.draw(&mut ui, page, &store::Saved::default(), &Atlas::default());
                ui.draw(&view);
            } else if o.orbit.is_none() && !o.photo {
                g.show(&mut ui, &v, [w, h], None, &prefs, 1.0 / 60.0);
                ui.draw(&view);
            }
            gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            time += t.elapsed().as_secs_f64();
        }
    }
    println!("{} · {:.1} ms a frame", g.title(), time * 1e3 / frames.clamp(1, 180) as f64);
    if let Some((eye, at)) = o.replay {
        let t = Instant::now();
        let film = Film::new(Set::new(&g.stage));
        println!("{} cameras along the road, found in {:.2} s", film.set.posts.len(), t.elapsed().as_secs_f64());
        let traces = r.set_aside(&g.stage, &g.car.id);
        let mut reel = Reel::new(&g.tape, &g.stage, film).expect("a drive to show");
        reel.choose(eye);
        reel.seek(at);
        let mut last = g.cam.update(&g.stage, &g.v, 0.0);
        for i in 0..60 {
            let t = Instant::now();
            let fr = reel.frame(&g.tape, &g.stage, Some(&mut r), None, &Fly::default(), &last, 1.0 / 60.0);
            if i == 0 {
                println!("jumped in {:.2} s", t.elapsed().as_secs_f64());
            }
            last = fr.view;
            r.fill = true;
            let mut shot = Shot::new(fr.view, Some(&reel.player.v), reel.player.lamps, fr.dt as f32);
            shot.lens = fr.lens;
            shot.trip = g.trip(Some(&reel), false);
            r.draw(&g.stage, &shot, &view, w, h);
            gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let mut pose = fr.pose;
            pose.swap(&mut reel.player.v);
        }
        let page = ui.begin(w, h, 1.0);
        reel.draw(&mut ui, page);
        ui.draw(&view);
        r.put_back(&g.stage, traces);
    } else if o.photo {
        let page = ui.begin(w, h, 1.0);
        Snap::new(&g.cam.update(&g.stage, &g.v, 0.0)).draw(&mut ui, page);
        ui.draw(&view);
    }
    image::save_buffer(path, &pixels(&gpu, &tex), w, h, image::ColorType::Rgba8).unwrap();
}

/// One of the pages before a drive, with what is behind it.
#[allow(clippy::too_many_arguments)]
fn front_picture(o: &Options, p: Page, g: &mut Game, r: &mut Renderer, ui: &mut Ui, gpu: &Gpu, tex: &wgpu::Texture) {
    let view = tex.create_view(&Default::default());
    let (w, h) = (tex.width(), tex.height());
    let mut d = store::Saved {
        plan: o.plan.clone(),
        livery: [(o.plan.car.clone(), o.livery.clone())].into(),
        number: store::Number(o.number),
        ..Default::default()
    };
    let around = matches!(p, Page::Briefing | Page::Results | Page::Standings | Page::Service | Page::Podium);
    if around {
        // The car for the service comes from a drive, with --crash after an accident.
        let to = if p == Page::Service { o.seconds } else { 0.0 };
        for i in 0..(to * 120.0) as usize {
            g.auto = o.crash.is_none_or(|c| (i as f64) < c * 120.0);
            g.step(&Input { throttle: 1.0, ..Input::default() }, None);
        }
        let wreck = if to > 0.0 { g.v.wreck() } else { None };
        let r = sample(p, &o.plan, wreck);
        flick::map::map(r.stop().course(), r.stop().leg.reverse);
        g.enter(Some(&r), false);
        d.rally = Some(r);
    }
    let mut m = if p == Page::Service { Menu::service(&d) } else { Menu::new(p) };
    m.record = Record { before: Some(348.4), new: true, aided: false };
    m.replay = true;
    let front = match m.front().expect("a front page") {
        Front::Rerun => Front::Road,
        f => f,
    };
    let atlas = Atlas::default();
    for waiting in [false, true] {
        atlas.wait(front::wanted(&o.plan, waiting, w, h));
    }
    g.show_off(front);
    let mut film = Film::new(Set::new(&g.stage));
    let mut room = Showroom::default();
    room.enter();
    r.fill = true;
    for i in 0..((o.seconds * 60.0) as usize).max(30) {
        for _ in 0..2 {
            g.idle(front, Some(r));
        }
        let (v, lens) = g.scene(front, &mut film, &mut room, 0.0, 1.0 / 60.0);
        if i + 120 >= (o.seconds * 60.0) as usize {
            g.v.dress(1.0);
            let page = ui.begin(w, h, 1.0);
            let v = v.aside(m.aside(page), w as f32 / h as f32).raise(m.lift());
            let shot = Shot { lens, ..Shot::new(v, Some(&g.v), g.lamps, 1.0 / 60.0) };
            r.draw(&g.stage, &shot, &view, w, h);
            gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
    }
    let page = ui.begin(w, h, 1.0);
    if o.loading {
        front::loading(ui, page, &d, &atlas, w, h);
    } else {
        m.draw(ui, page, &d, &atlas);
    }
    ui.draw(&view);
}

/// Something to draw on that can be read.
fn canvas(gpu: &Gpu, format: wgpu::TextureFormat, w: u32, h: u32) -> wgpu::Texture {
    gpu.dev.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
/// What is on it: red, green, blue and opacity.
fn pixels(gpu: &Gpu, tex: &wgpu::Texture) -> Vec<u8> {
    let (w, h) = (tex.width(), tex.height());
    let row = (w * 4).next_multiple_of(256);
    let buf = gpu.dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: row as u64 * h as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut e = gpu.dev.create_command_encoder(&Default::default());
    e.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        tex.size(),
    );
    gpu.q.submit([e.finish()]);
    buf.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    gpu.dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let d = buf.get_mapped_range(..).unwrap();
    let mut px: Vec<u8> = d.chunks(row as usize).flat_map(|r| r[..(w * 4) as usize].to_vec()).collect();
    let bgra = tex.format().remove_srgb_suffix() == wgpu::TextureFormat::Bgra8Unorm;
    for p in px.chunks_exact_mut(4) {
        if bgra {
            p.swap(0, 2);
        }
        p[3] = 255;
    }
    px
}
/// Where photographs go.
fn album() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("FLICK_PICTURES") {
        return p.into();
    }
    let home = store::home().unwrap_or_default();
    let d = home.join("Downloads");
    if d.is_dir() { d } else { home }
}

/// Drives without a window and writes what would be heard.
fn record(o: &Options, path: &str) {
    const SR: usize = 48000;
    let mut g = Game::new(&o.plan, o.at, o.at.is_some());
    g.auto = true;
    let t = Instant::now();
    let files = Arc::new(Files::load("assets/audio").expect("sounds"));
    println!("sounds loaded in {:.1} s", t.elapsed().as_secs_f64());
    let (snd, mut mix) = Sound::silent(files, &g.stage, g.car, SR as f64);
    g.listen(snd);
    g.apply(&store::Settings { camera: o.view.map_or(0, |v| v as u8), ..Default::default() });
    g.restart();
    let mut pcm: Vec<i16> = vec![];
    let mut spent = (0.0, 0.0f64);
    for i in 0..(o.seconds * 60.0) as usize {
        g.auto = o.crash.is_none_or(|t| (i as f64) < t * 60.0);
        for _ in 0..2 {
            g.step(&Input { throttle: 1.0, ..Input::default() }, None);
        }
        let view = g.cam.update(&g.stage, &g.v, 1.0 / 60.0);
        g.hear(&view, 1.0 / 60.0);
        while pcm.len() / 2 < (i + 1) * SR / 60 {
            let t = Instant::now();
            let [l, r] = mix.block();
            let t = t.elapsed().as_secs_f64();
            spent = (spent.0 + t, spent.1.max(t));
            pcm.extend(l.iter().zip(&r).flat_map(|(l, r)| [l, r].map(|v| (v * 32767.0) as i16)));
        }
    }
    let have = N as f64 / SR as f64;
    let blocks = (pcm.len() / 2 / N) as f64;
    println!(
        "{} · {:.1}% of the time for sound, worst block {:.0}%",
        g.title(),
        spent.0 / blocks / have * 100.0,
        spent.1 / have * 100.0
    );
    let n = pcm.len() as u32 * 2;
    let mut w = Vec::with_capacity(n as usize + 44);
    for (id, v) in [(b"RIFF", n + 36), (b"WAVE", 0), (b"fmt ", 16)] {
        w.extend(id);
        if id != b"WAVE" {
            w.extend(v.to_le_bytes());
        }
    }
    w.extend([1u8, 0, 2, 0]);
    w.extend((SR as u32).to_le_bytes());
    w.extend((SR as u32 * 4).to_le_bytes());
    w.extend([4u8, 0, 16, 0]);
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    w.extend(pcm.iter().flat_map(|v| v.to_le_bytes()));
    std::fs::write(path, w).expect("wav file");
}

struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    r: Drawn,
    ui: Ui,
}

impl Screen {
    /// What is shown next, if there is anything to draw on, and how long it took to get it.
    fn page(&mut self) -> (Option<wgpu::SurfaceTexture>, std::time::Duration) {
        use wgpu::CurrentSurfaceTexture as T;
        let asked = Instant::now();
        // A slow card would otherwise gather pictures that are long out of date.
        if self.gpu.plain {
            flick::render::settle(&self.gpu.dev);
        }
        let tex = match self.surface.get_current_texture() {
            T::Success(t) | T::Suboptimal(t) => Some(t),
            T::Outdated | T::Lost => {
                flick::render::settle(&self.gpu.dev);
                self.surface.configure(&self.gpu.dev, &self.config);
                None
            }
            _ => None,
        };
        (tex, asked.elapsed())
    }
}

/// The renderer. It is only gone while the next one is made: two at once need twice the memory.
struct Drawn(Option<Renderer>);
impl std::ops::Deref for Drawn {
    type Target = Renderer;
    fn deref(&self) -> &Renderer {
        self.0.as_ref().expect("a stage")
    }
}
impl std::ops::DerefMut for Drawn {
    fn deref_mut(&mut self) -> &mut Renderer {
        self.0.as_mut().expect("a stage")
    }
}

/// Made in the background: another car, or other paint for the one there.
enum Fresh {
    Car(Dressed),
    Paint(Paint),
}
enum State {
    Menu(Menu),
    /// Pictures shown since loading was asked for; the work starts after the first.
    Loading(u32),
    Drive,
    /// Watching the drive again; then back to the menu.
    Watch(Box<Watch>),
    /// Watching another player who is still driving.
    Live(Box<spectate::Spectate>),
    /// Taking a photograph of what was there before.
    Photo(Box<Snap>, Box<State>),
}
struct Watch {
    reel: Reel,
    traces: Option<Traces>,
    back: Menu,
}
/// What the left mouse button holds.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Time,
    Look,
}

struct App {
    /// The first picture was shown.
    shown: bool,
    /// Pictures since the last line in the log; seconds of them, of the game's own work and of waiting; such lines.
    pace: (u32, [f64; 3], u32),
    game: Game,
    store: Store,
    state: State,
    files: Option<Arc<Files>>,
    screen: Option<Screen>,
    keys: HashSet<KeyCode>,
    last: Instant,
    /// Seconds R has been held, and seconds since the car stopped after the finish.
    held: f64,
    over: f64,
    mouse: [f32; 2],
    muted: bool,
    ai: bool,
    script: Vec<String>,
    window: Option<[f32; 2]>,
    script_t: f64,
    fast: bool,
    /// For tests: seconds more of full throttle without steering.
    blind: f64,
    /// For tests: full throttle at the start, with the handbrake until just after it or without.
    launch: Option<bool>,
    /// Automatic resolution, and the settings it began with.
    auto: scale::Auto,
    asked: (u8, bool, Detail),
    bench: Option<f64>,
    /// Frame times of the benchmark, seconds.
    times: Vec<f64>,
    pads: Pads,
    hands: Hands,
    setup: Setup,
    /// The keyboard was used last, not a gamepad or wheel.
    typing: bool,
    /// Seconds a gamepad's View has been held.
    view_held: f64,
    grip: Option<Grip>,
    /// Movement of the mouse and its wheel since the last picture.
    drag: [f64; 2],
    wheel: f64,
    /// The picture shown last.
    view: View,
    film: Option<Film>,
    /// What is behind the front pages now, the camera in the garage, and pages hidden to see it better.
    front: Option<Front>,
    room: Showroom,
    bare: bool,
    /// The end of the drive, shown behind its results.
    rerun: Option<(Reel, Option<Traces>)>,
    /// Drives in files, and the one to show once its stage is there.
    clips: Vec<(std::path::PathBuf, Clip)>,
    clip: Option<Clip>,
    atlas: Atlas,
    /// A car being painted.
    paint: Option<std::sync::mpsc::Receiver<Fresh>>,
    /// The car whose engine is heard.
    heard: String,
    toast: Option<(String, f64)>,
    /// Achievements still to be shown, and for how long.
    won: VecDeque<(&'static feats::Feat, f64)>,
    /// A photograph was asked for.
    snap: bool,
    /// For tests: save the next picture of the window here.
    catch: Option<String>,
    saving: Vec<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// The game with others, and the search for one in the local network.
    party: Option<Party>,
    finder: Option<Finder>,
    /// The second player at this computer.
    duo: Option<Box<Duo>>,
}

impl App {
    fn input(&self) -> Input {
        if self.blind > 0.0 {
            return Input { throttle: 1.0, ..Input::default() };
        }
        if let Some(pull) = self.launch {
            let r = &self.game.race;
            let wait = matches!(r.phase, Phase::Arrive | Phase::Countdown) || r.clock < 0.25;
            return Input { throttle: 1.0, handbrake: (pull && wait) as u8 as f64, ..Input::default() };
        }
        if !self.typing {
            return self.hands.drive;
        }
        let k = |a: KeyCode, b: KeyCode| (self.keys.contains(&a) || self.keys.contains(&b)) as u8 as f64;
        use KeyCode::*;
        Input {
            steer: k(ArrowRight, KeyD) - k(ArrowLeft, KeyA),
            throttle: k(ArrowUp, KeyW),
            brake: k(ArrowDown, KeyS),
            handbrake: k(Space, Space),
            gear_up: self.keys.contains(&KeyE),
            gear_down: self.keys.contains(&KeyQ),
            ..Input::default()
        }
    }

    fn apply(&mut self) {
        let mut s = self.store.data.effective();
        if self.muted {
            s.vol_master = 0;
        }
        if let Some(duo) = &mut self.duo {
            // Two cars together are not louder than one.
            s.vol_master = (s.vol_master as u32 * 4 / 5) as u8;
            let camera = self.store.data.split.camera;
            duo.g.apply(&store::Settings { camera, ..s.clone() });
        }
        for (g, side) in [(Some(&self.game), self.duo.is_some() as u8), (self.duo.as_ref().map(|d| &d.g), 2)] {
            if let Some((snd, _)) = g.and_then(|g| g.snd.as_ref()) {
                snd.side(side);
            }
        }
        self.game.apply(&s);
    }

    /// Goes to the start of what is loaded.
    fn begin(&mut self) {
        (self.front, self.bare, self.paint) = (None, false, None);
        if self.heard != self.game.car.id {
            self.sound();
        }
        self.unrun();
        self.prepare();
        self.game.auto = self.ai;
        self.game.restart();
        self.apply();
        if let Some(s) = &mut self.screen {
            s.r.reset(&self.game.stage);
        }
        if self.store.data.duo {
            self.begin_two();
        }
        self.drive();
        self.over = 0.0;
    }
    /// Times and rivals of the stage to drive now.
    fn prepare(&mut self) {
        let (g, d) = (&mut self.game, &self.store.data);
        g.plan = d.now();
        g.ghost = self.store.ghost(&g.plan.key());
        g.best = d.best.get(&g.plan.key()).copied();
        g.enter(d.rally.as_ref(), d.settings.against_best);
        (g.mates, g.wait, g.ahead) = (vec![], None, None);
    }
    /// The page before the start.
    fn briefing(&mut self) {
        (self.front, self.bare) = (None, false);
        self.prepare();
        self.game.line_up();
        self.apply();
        if self.heard != self.game.car.id {
            self.sound();
        }
        self.stop(Menu::new(Page::Briefing));
    }
    /// To the briefing of the present stage, which may have to be made first.
    fn travel(&mut self) {
        let d = &self.store.data;
        let look = d.look_of(&d.now().car);
        let painted = self.screen.as_ref().is_none_or(|c| *c.r.look() == look);
        if self.game.plan.same_place(&d.now()) && painted && self.game.car.id == look.car {
            self.briefing();
        } else {
            self.state = State::Loading(0);
        }
    }
    /// Keeps a rally weekend as it stands now.
    fn keep(&mut self) {
        let d = &mut self.store.data;
        if d.rally.as_ref().is_some_and(|r| r.weekend) {
            d.weekend = d.rally.clone();
            self.store.save_weekend();
        }
    }
    fn drop_weekend(&mut self) {
        self.store.data.weekend = None;
        self.store.save_weekend();
    }
    fn pause(&mut self) {
        let g = &self.game;
        let two = self.duo.is_some();
        let rest = if two { Rest { title: g.name.clone(), ..Rest::default() } } else { g.rest() };
        let mut m = Menu::pause(rest, g.parked() && !two, g.tape.good(), &self.store.data);
        m.driving = self.on_road();
        self.stop(m);
        // The others do not wait.
        if let (Some(_), Some((snd, _))) = (&self.party, &mut self.game.snd) {
            snd.still(false);
            snd.music(None);
        }
    }
    fn drive(&mut self) {
        self.state = State::Drive;
        self.keys.clear();
        let second = self.duo.as_mut().and_then(|d| d.g.snd.as_mut());
        for (snd, _) in self.game.snd.iter_mut().chain(second) {
            snd.still(false);
            snd.music(None);
        }
    }
    fn stop(&mut self, mut m: Menu) {
        m.replay = self.game.tape.good();
        if let Some((snd, _)) = self.duo.as_mut().and_then(|d| d.g.snd.as_mut()) {
            snd.still(true);
        }
        if let Some((snd, _)) = &mut self.game.snd {
            snd.still(true);
            snd.music(m.front().map(|f| if f == Front::Rerun { Music::Replay } else { Music::Menu }));
        }
        self.keys.clear();
        self.state = State::Menu(m);
    }

    fn sound(&mut self) {
        self.heard = self.game.car.id.clone();
        let Some(f) = &self.files else { return };
        // Without sound the game is still worth playing.
        match Sound::open(f.clone(), &self.game.stage, self.game.car) {
            Ok(s) => self.game.listen(s),
            Err(e) => eprintln!("no sound: {e}"),
        }
    }

    /// The files with drives, for the menu.
    fn files(&mut self) {
        self.clips = self.store.replays().map_or(vec![], |d| Clip::list(&d, flick::menu::KEPT.len()));
        let State::Menu(m) = &mut self.state else { return };
        let tell = |(_, c): &(std::path::PathBuf, Clip)| {
            let p = &c.start.plan;
            let time = c.time.map_or("Not finished".into(), |t| flick::hud::clock(t));
            let way = if p.reverse { ", reverse" } else { "" };
            [format!("{}{way}, {}", p.place().name, car(&p.car).name), time, c.age()]
        };
        m.kept = self.clips.iter().map(tell).collect();
    }
    /// Loads the stage of a drive from a file and shows it.
    fn open(&mut self, c: Clip) {
        self.store.data.watched = Some((c.start.plan.clone(), c.look()));
        self.clip = Some(c);
        self.state = State::Loading(0);
    }
    fn load(&mut self) {
        let plan = self.store.data.now();
        let look = self.store.data.look_of(&plan.car);
        if self.game.plan.same_place(&plan) {
            if let Some(d) = self.screen.as_ref().map(|s| s.r.tailor().dress(&look)) {
                self.put_on(d);
            }
        } else {
            (self.film, self.duo) = (None, None);
            self.game = Game::new(&plan, None, false);
            self.sound();
            if let Some(s) = &mut self.screen {
                note(&format!("loads {}", plan.course().0.id));
                s.r.0 = None;
                flick::render::settle(&s.gpu.dev);
                s.r.0 = Some(Renderer::new(&s.gpu, s.config.format, &self.game.stage, &look, &self.game.plan.daylight()));
                note("loaded");
            }
        }
        if self.store.data.duo {
            self.pair();
        }
        if let Some(c) = self.clip.take() {
            let (tape, off) = c.drive(&self.game.stage, |_, _, _| {});
            self.game.tape = tape;
            self.front = None;
            self.stop(Menu::replays());
            self.files();
            self.watch();
            if let State::Watch(w) = &mut self.state {
                w.reel.keep = false;
            }
            if let Some(t) = off {
                self.tell(&format!("Made with another version of the game: from {} on it is not the same drive", flick::hud::clock(t)));
            }
            self.last = Instant::now();
            return;
        }
        if self.store.data.rally.is_some() { self.briefing() } else { self.begin() }
        self.last = Instant::now();
    }

    /// The car as it is painted takes the place of the one there.
    fn put_on(&mut self, d: Dressed) {
        if d.look.car != self.game.car.id {
            self.game.change_car(&d.look.car);
            self.front = None;
            self.apply();
        }
        if let Some(s) = &mut self.screen {
            s.r.change_car(&s.gpu, d);
        }
    }
    /// Paints the chosen car in the background.
    fn dress(&mut self) {
        let want = self.store.data.look_of(&self.store.data.now().car);
        // One change after the other.
        let still = self.screen.as_ref().is_some_and(|s| !s.r.fading());
        if let Some(p) = self.paint.as_ref().filter(|_| still) {
            use std::sync::mpsc::TryRecvError::*;
            match p.try_recv() {
                Ok(d) => {
                    self.paint = None;
                    // Something else may have been chosen meanwhile.
                    match d {
                        Fresh::Car(d) if d.look == want => self.put_on(d),
                        Fresh::Paint(p) if p.look == want => {
                            if let Some(s) = &mut self.screen {
                                s.r.repaint(p);
                            }
                        }
                        _ => {}
                    }
                }
                Err(Empty) => return,
                Err(Disconnected) => self.paint = None,
            }
        }
        if let Some(s) = self.screen.as_ref().filter(|s| *s.r.look() != want && self.paint.is_none()) {
            let (tx, rx) = std::sync::mpsc::channel();
            let (t, same) = (s.r.tailor(), s.r.look().car == want.car);
            std::thread::spawn(move || {
                tx.send(if same { Fresh::Paint(t.paint(&want)) } else { Fresh::Car(t.dress(&want)) })
            });
            self.paint = Some(rx);
        }
    }

    // ---- with others ----

    fn meet(&mut self, net: std::io::Result<Net>) {
        match net {
            Ok(n) => {
                self.store.data.rally = None;
                self.party = Some(Party::new(n));
                self.stop(Menu::new(Page::Lobby));
                self.together();
            }
            Err(e) => self.tell(&format!("No network: {e}")),
        }
    }
    /// Leaves the others.
    fn part(&mut self) {
        (self.party, self.store.data.online) = (None, None);
        (self.duo, self.store.data.duo) = (None, false);
        (self.game.mates, self.game.wait) = (vec![], None);
        self.apply();
        self.home(Menu::party());
    }
    /// We are at the start or on the way, even if the menu is open over it.
    fn driven(&self) -> bool {
        let racing = self.party.as_ref().is_some_and(|p| p.racing);
        matches!(self.state, State::Drive) || racing && matches!(&self.state, State::Menu(m) if m.front().is_none())
    }
    /// Hears from the others, and goes where the host sends us.
    fn together(&mut self) {
        match &mut self.state {
            State::Menu(m) if m.page == Page::Join => {
                let f = self.finder.get_or_insert_default();
                f.tick();
                m.found = f.list.iter().map(|l| l.1.clone()).collect();
            }
            _ => self.finder = None,
        }
        let Some(p) = &mut self.party else { return };
        let d = &mut self.store.data;
        if p.sheet.host {
            p.net.lock().offer(Offer { plan: d.plan.clone(), rules: Rules::of(&d.settings), gap: d.gap.0 });
        }
        if p.racing {
            let doing = if matches!(self.state, State::Loading(_)) { Doing::Loading } else { self.game.doing() };
            let g = &self.game;
            if doing == Doing::Loading { p.tell(doing, &[None; 4], 0.0) } else { p.tell(doing, &g.times, g.race.penalty) }
        }
        p.tick();
        let known = p.sheet.host || !p.sheet.room.players.is_empty() && p.sheet.room.lacks.is_none();
        let offer = known.then(|| p.sheet.room.offer.clone());
        let new = d.online.as_ref().map(|o| o.rules) != offer.as_ref().map(|o| o.rules);
        d.online = offer;
        let (go, over, racing) = (p.called(), p.sheet.over(), p.racing);
        let news = over && racing && !std::mem::replace(&mut p.said, true);
        if let State::Menu(m) = &mut self.state {
            m.sheet = Some(p.sheet.clone());
        }
        if new {
            self.apply();
        }
        if news {
            let t = self.party.as_ref().map_or(String::new(), |p| p.sheet.status());
            self.tell(&format!("{t}. You can still finish the stage"));
        }
        if go {
            // From wherever we are.
            if let State::Photo(_, back) = &mut self.state {
                self.state = std::mem::replace(&mut **back, State::Drive);
            }
            self.unspectate();
            self.unwatch();
            self.unrun();
            (self.game.mates, self.bare) = (vec![], false);
            self.state = State::Loading(0);
        } else if over && matches!(self.state, State::Live(_)) {
            self.unspectate();
        } else if over && !racing && !matches!(&self.state, State::Menu(m) if m.page == Page::Times) {
            let t = self.party.as_ref().map_or(String::new(), |p| p.sheet.status());
            self.part();
            self.tell(&t);
        }
    }

    fn act(&mut self, a: Act, el: &ActiveEventLoop) {
        if !matches!(a, Act::Changed | Act::TooLate) {
            self.unrun();
        }
        match a {
            Act::Files => self.files(),
            Act::Open(i) => {
                let file = self.clips.get(i).and_then(|(p, _)| std::fs::read(p).ok());
                match file.and_then(|b| Clip::read(&b)) {
                    Some(c) => self.open(c),
                    None => self.tell("This replay cannot be read"),
                }
            }
            Act::Drive => {
                let d = &mut self.store.data;
                d.rally = Some(Rally::single(&d.plan, &d.level, d.number.0, rally::seed()));
                self.travel();
            }
            Act::Rally => {
                let d = &mut self.store.data;
                d.rally = Some(Rally::at(rally::event(&d.event), &d.plan, &d.level, d.number.0, &d.tyres, rally::seed()));
                self.keep();
                self.travel();
            }
            Act::Continue => {
                let d = &mut self.store.data;
                d.rally = d.weekend.clone();
                let Some(r) = &d.rally else { return };
                // What is on tape is another drive.
                (self.game.tape, self.front) = Default::default();
                if !r.driven() {
                    self.travel();
                } else if r.can_rejoin() {
                    self.stop(Menu::results(Record::default()));
                } else if r.done() {
                    self.drop_weekend();
                    self.stop(Menu::new(Page::Podium));
                } else {
                    self.service();
                }
            }
            Act::Forget => {
                self.drop_weekend();
                if let State::Menu(m) = &mut self.state {
                    m.at = 0;
                }
            }
            Act::Go | Act::Restart => self.begin(),
            Act::Again => {
                let d = &mut self.store.data;
                d.rally = d.rally.as_ref().map(Rally::again);
                self.travel();
            }
            Act::Next => {
                let page = if let State::Menu(m) = &self.state { m.page } else { return };
                let Some(r) = &self.store.data.rally else { return };
                if !r.weekend {
                    return self.home(Menu::choose());
                }
                if page == Page::Results && !r.stopped {
                    self.stop(Menu::new(Page::Standings));
                } else if r.done() {
                    self.drop_weekend();
                    self.stop(Menu::new(Page::Podium));
                } else {
                    self.service();
                }
            }
            Act::Table => self.stop(Menu::new(Page::Standings)),
            Act::Rejoin => {
                if let Some(r) = &mut self.store.data.rally {
                    r.rejoin();
                }
                self.keep();
                self.stop(Menu::new(Page::Standings));
            }
            Act::Serviced => {
                let State::Menu(m) = &self.state else { return };
                let d = &mut self.store.data;
                let Some(r) = &mut d.rally else { return };
                let Some(s) = r.at_service(&d.tyres) else { return };
                if r.leave_service(&m.work.repairs, &s.tyre) {
                    self.keep();
                    self.travel();
                }
            }
            Act::TooLate => self.beep("ui_error"),
            Act::Host(wide) => {
                let d = &self.store.data;
                let o = Offer { plan: d.plan.clone(), rules: Rules::of(&d.settings), gap: d.gap.0 };
                self.meet(Net::host(!wide, &d.called(), o));
            }
            Act::Join(i) => {
                let Some((at, f, _)) = self.finder.as_ref().and_then(|f| f.list.get(i)).cloned() else { return };
                self.meet(Net::guest(&f.code, Some(at), &self.store.data.called()));
            }
            Act::Code => {
                let State::Menu(m) = &self.state else { return };
                self.meet(Net::guest(&m.typed.clone(), None, &self.store.data.called()));
            }
            Act::Start => {
                if let Some(p) = &self.party {
                    p.net.lock().start(p.net.now());
                }
            }
            Act::Lobby => {
                if self.duo.is_some() { self.stop(Menu::split()) } else if self.party.is_some() { self.stop(Menu::new(Page::Lobby)) } else { self.home(Menu::party()) }
            }
            Act::Live(id) => self.spectate(id),
            Act::Part => self.part(),
            Act::Split => {
                (self.store.data.rally, self.store.data.duo) = (None, true);
                (self.front, self.bare) = (None, false);
                self.state = State::Loading(0);
            }
            Act::Out(i) => {
                self.give_up(i);
                self.drive();
            }
            Act::Home => self.home(Menu::new(Page::Main)),
            Act::Resume => self.drive(),
            Act::Leave if self.duo.is_some() => self.finished_two(),
            Act::Leave => {
                // Without a rally or damage there is nothing to write down.
                let single = self.store.data.rally.as_ref().is_some_and(|r| !r.weekend);
                if self.store.data.rally.is_none() && self.party.is_none() {
                    self.home(Menu::new(Page::Main));
                } else if single && self.game.v.wreck().is_none() && self.game.times[3].is_none() {
                    self.home(Menu::choose());
                } else {
                    let why = if self.game.parked() { "The car would not drive any more" } else { "Stopped by the driver" };
                    self.game.race.retire();
                    self.finished(Some(why));
                }
            }
            Act::Quit => el.exit(),
            Act::Replay => self.watch(),
            Act::Photo => {
                let back = Box::new(std::mem::replace(&mut self.state, State::Drive));
                self.state = State::Photo(Box::new(Snap::new(&self.view)), back);
                self.keys.clear();
            }
            Act::Wheel => self.setup = Setup::default(),
            Act::Step | Act::Skip => {
                if let Some(w) = self.setup.next(&self.pads.raw, a == Act::Skip) {
                    self.store.data.wheel = Some(w);
                    self.store.save();
                    self.typing = false;
                    if let State::Menu(m) = &mut self.state {
                        m.key(Key::Back, &mut self.store.data);
                    }
                    self.tell("The steering wheel is ready");
                } else if self.setup.step >= STEPS.len() {
                    self.setup = Setup::default();
                    self.setup.again = "That did not work. Start again: fully left.";
                }
            }
            Act::Unwheel => {
                self.store.data.wheel = None;
                self.store.save();
            }
            Act::Changed => {
                self.apply();
                self.store.save();
                if self.store.data.rally.is_some() {
                    self.keep();
                }
            }
        }
    }

    /// Out of the stage or rally, to a page of the main menu.
    fn home(&mut self, m: Menu) {
        self.store.data.rally = None;
        if let Some((snd, _)) = &mut self.game.snd {
            snd.hush();
        }
        self.front = None;
        self.game.best = None;
        self.game.enter(None, false);
        self.game.line_up();
        self.game.cam.cut();
        self.stop(m);
    }
    fn service(&mut self) {
        let r = self.store.data.rally.as_ref();
        // The damage of now, not that of the last start.
        self.game.enter(r, false);
        self.front = None;
        self.stop(Menu::service(&self.store.data));
    }
    /// Everything as it was before the end of the drive was shown again.
    fn unrun(&mut self) {
        let Some((reel, traces)) = self.rerun.take() else { return };
        let g = &mut self.game;
        g.tape.stand(&g.stage, g.tape.len());
        if let (Some(s), Some(t)) = (&mut self.screen, traces) {
            s.r.put_back(&g.stage, t);
        }
        self.film = Some(reel.film());
    }

    fn tell(&mut self, t: &str) {
        self.toast = Some((t.into(), 3.0));
    }

    /// Shows the drive again.
    fn watch(&mut self) {
        self.unrun();
        let g = &mut self.game;
        let film = self.film.take().unwrap_or_else(|| Film::new(Set::new(&g.stage)));
        let Some(reel) = Reel::new(&g.tape, &g.stage, film) else { return };
        let State::Menu(back) = std::mem::replace(&mut self.state, State::Drive) else { return };
        let traces = self.screen.as_mut().map(|s| s.r.set_aside(&g.stage, &g.car.id));
        if let Some((snd, co)) = &mut g.snd {
            snd.hush();
            co.rest();
            snd.moved();
            snd.music(Some(Music::Replay));
        }
        self.keys.clear();
        self.state = State::Watch(Box::new(Watch { reel, traces, back }));
        self.last = Instant::now();
    }
    /// Everything as it was before the replay.
    fn unwatch(&mut self) {
        let State::Watch(w) = std::mem::replace(&mut self.state, State::Drive) else { return };
        let g = &mut self.game;
        g.tape.stand(&g.stage, g.tape.len());
        if let (Some(s), Some(t)) = (&mut self.screen, w.traces) {
            s.r.put_back(&g.stage, t);
        }
        if let Some((snd, _)) = &mut g.snd {
            snd.moved();
        }
        g.cam.cut();
        self.film = Some(w.reel.film());
        // A drive from a file is no drive of ours.
        if self.store.data.watched.take().is_some() {
            g.tape = Tape::default();
            self.front = None;
        }
        self.stop(w.back);
        self.last = Instant::now();
    }
    fn perform(&mut self, d: Option<Do>) {
        match d {
            Some(Do::Save) => self.snap = true,
            Some(Do::Keep) if flick::asset::lent(&self.game.plan.car) || flick::asset::lent(&self.game.plan.stage) => {
                // It could not be watched later.
                self.tell("This drive used the host's car or road and cannot be saved");
            }
            Some(Do::Keep) => {
                let clip = Clip::of(&self.game.tape, &self.store.data.look_of(&self.game.car.id));
                let done = clip.zip(self.store.replays()).map(|(c, dir)| c.save(&dir));
                if let (State::Watch(w), Some(Ok(_))) = (&mut self.state, &done) {
                    w.reel.keep = false;
                }
                self.tell(&match done {
                    Some(Ok(p)) => format!("Saved as {}", p.file_name().unwrap_or_default().to_string_lossy()),
                    Some(Err(e)) => format!("The replay could not be saved: {e}"),
                    None => "The replay could not be saved".into(),
                });
            }
            Some(Do::Photo) => {
                if let State::Watch(w) = &mut self.state {
                    w.reel.stop();
                }
                let back = Box::new(std::mem::replace(&mut self.state, State::Drive));
                self.state = State::Photo(Box::new(Snap::new(&self.view)), back);
            }
            Some(Do::Leave) => {
                self.keys.clear();
                if let State::Photo(_, back) = &mut self.state {
                    let back = std::mem::replace(&mut **back, State::Drive);
                    self.state = back;
                } else {
                    self.unwatch();
                }
            }
            None => {}
        }
    }

    /// What the hands do to a flying camera.
    fn fly(&mut self, dt: f64) -> Fly {
        let watching = matches!(self.state, State::Watch(_));
        let k = |k: KeyCode| self.keys.contains(&k) as u8 as f64;
        use KeyCode::*;
        if matches!(self.state, State::Drive | State::Menu(_) | State::Loading(_)) {
            self.wheel = 0.0;
        }
        let h = &self.hands;
        let look = 0.0024 * self.view.fov.to_degrees() as f64 / 50.0;
        let turn = 1.9 * self.view.fov.to_degrees() as f64 / 50.0 * dt;
        let [dx, dy] = std::mem::take(&mut self.drag);
        let fast = k(ShiftLeft) + k(ShiftRight) > 0.0;
        let slow = k(ControlLeft) + k(ControlRight) > 0.0;
        Fly {
            ahead: (k(KeyW) - k(KeyS) + h.sticks[1]).clamp(-1.0, 1.0),
            right: (k(KeyD) - k(KeyA) + h.sticks[0]).clamp(-1.0, 1.0),
            up: (k(KeyE) - k(KeyQ) + h.triggers[1] - h.triggers[0]).clamp(-1.0, 1.0),
            yaw: -dx * look - h.sticks[2] * turn,
            pitch: -dy * look + h.sticks[3] * turn,
            zoom: (k(ArrowDown) - k(ArrowUp)) * dt - if watching { std::mem::take(&mut self.wheel) * 0.05 } else { 0.0 },
            speed: if fast { 34.0 } else if slow { 1.5 } else { 8.0 },
        }
    }

    fn beep(&mut self, name: &str) {
        if let Some((snd, _)) = &mut self.game.snd {
            snd.ui(name);
        }
    }

    /// Achievements of this drive that are new. The computer cannot earn any.
    fn reward(&mut self) {
        let g = &self.game;
        if g.aided || g.rolling {
            return;
        }
        let had = &self.store.data.feats;
        let new: Vec<_> = feats::earned(&g.facts, |id| had.contains_key(id)).collect();
        if new.is_empty() {
            return;
        }
        for f in new {
            self.store.data.feats.insert(f.id.into(), format!("{}, {}", g.stage.name, g.car.name));
            self.won.push_back((f, 6.0));
        }
        self.store.save();
        if let Some((snd, _)) = &mut self.game.snd {
            snd.ui("ui_split");
        }
    }

    /// The drive is over: keep the time and show how it went.
    fn finished(&mut self, why: Option<&str>) {
        let g = &mut self.game;
        let mut record = Record { before: g.best.map(|b| b[3]), new: false, aided: g.aided };
        if let Some(t) = g.valid() {
            // A time with a car or on a road of somebody else stays with the others' times.
            let own = !flick::asset::lent(&g.plan.car) && !flick::asset::lent(&g.plan.stage);
            if own && g.best.is_none_or(|b| t[3] < b[3]) {
                record.new = true;
                g.track.time = t[3];
                self.store.data.best.insert(g.plan.key(), t);
                self.store.save();
                self.store.keep(&g.plan.key(), &g.track);
            }
        }
        let wreck = g.worn.take().unwrap_or_else(|| g.v.wreck());
        let run = g.run(why);
        if let Some(p) = &mut self.party {
            let doing = if g.times[3].is_some() { Doing::Finished } else { Doing::Out };
            p.tell(doing, &g.times, g.race.penalty);
            p.racing = false;
            if record.new {
                self.tell("Your best time on this stage");
            }
            return self.stop(Menu::new(Page::Times));
        }
        let Some(r) = &mut self.store.data.rally else { return self.home(Menu::new(Page::Main)) };
        r.clean &= wreck.is_none() && g.valid().is_some() && self.store.data.settings.damage > 0;
        r.finish(run, wreck);
        g.facts.spotless = r.weekend && r.clean && r.results.len() == r.legs.len();
        self.keep();
        self.reward();
        self.stop(Menu::results(record));
    }

    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let whole = (now - self.last).as_secs_f64();
        let dt = whole.min(0.1);
        self.last = now;
        if self.screen.as_ref().is_some_and(|s| s.gpu.plain) && self.store.data.settings.ease() {
            self.store.save();
        }
        let set = &self.store.data.settings;
        let asked = (set.render_scale, set.auto_scale, detail(set));
        if self.asked != asked {
            let weak = self.screen.as_ref().is_some_and(|s| s.gpu.plain);
            (self.auto, self.asked) = (if weak && set.auto_scale { scale::Auto::small() } else { scale::Auto::default() }, asked);
        }
        if let State::Loading(n) = &mut self.state {
            *n += 1;
            if *n > 2 {
                self.load();
            }
        }
        self.listen(dt, el);
        self.together();
        if let Some(t) = &mut self.toast {
            t.1 -= dt;
        }
        self.toast.take_if(|t| t.1 <= 0.0);
        if self.driven() && self.duo.is_none() {
            self.reward();
        }
        if let Some(f) = self.won.front_mut() {
            f.1 -= whole.min(1.0);
        }
        self.won.pop_front_if(|f| f.1 <= 0.0);
        self.saving.retain(|s| match s.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            r => {
                let t = match r {
                    Ok(Ok(())) => "Picture saved to your downloads".into(),
                    Ok(Err(e)) => format!("The picture could not be saved: {e}"),
                    Err(_) => "The picture could not be saved".into(),
                };
                self.toast = Some((t, 3.0));
                false
            }
        });
        let mut front = match &self.state {
            State::Menu(m) => m.front(),
            _ => None,
        };
        if front.is_some() {
            self.dress();
        }
        if let Some(s) = &mut self.screen {
            s.r.fade(dt as f32);
        }
        if front == Some(Front::Rerun) && !self.game.tape.good() {
            front = Some(Front::Road);
        }
        if front != Some(Front::Rerun) {
            self.unrun();
        } else if self.rerun.is_none() {
            let g = &mut self.game;
            let film = self.film.take().unwrap_or_else(|| Film::new(Set::new(&g.stage)));
            if let Some(mut reel) = Reel::new(&g.tape, &g.stage, film) {
                reel.choose(Eye::Trackside);
                reel.seek(reel.seconds() - TAIL);
                let traces = self.screen.as_mut().map(|s| s.r.set_aside(&g.stage, &g.car.id));
                (self.rerun, self.front) = (Some((reel, traces)), front);
            }
        }
        if self.duo.is_some() && front.is_none() && matches!(self.state, State::Drive | State::Menu(_)) {
            return self.frame_two(now, whole);
        }
        if matches!(self.state, State::Live(_)) {
            return self.frame_live(now, whole);
        }
        let gear = self.gear();
        let push = (self.hands.sticks[2] + self.drag[0] / (dt * 600.0).max(1.0)).clamp(-1.5, 1.5);
        let fly = self.fly(dt);
        let (hands, driving) = (matches!(self.state, State::Drive), self.driven());
        // With the menu open the car stops, and the clock goes on.
        let slow = Input { brake: (self.game.v.speed > 2.0) as u8 as f64, handbrake: 1.0, ..Input::default() };
        let input = if hands { self.input() } else { slow };
        // What is photographed: the car on the road, or that of the replay.
        let photo = matches!(self.state, State::Photo(..));
        let Some(sc) = &mut self.screen else { return };
        let g = &mut self.game;
        if driving {
            self.blind -= dt;
            if let Some(p) = &mut self.party {
                g.wait = p.sheet.wait().or(Some(f64::MAX)).filter(|w| *w > 5.0);
                g.race.hold = g.wait.is_some();
                g.wait = g.wait.filter(|w| *w < 1e6);
                g.compare(&p.sheet);
                g.mates = p.mates(&g.stage, dt, g.car.wheel.radius, None);
            }
            g.hand = if self.typing { "Space" } else if gear.1 { "Handbrake" } else { "A" };
            g.left += if self.fast { 0.5 } else { dt };
            if g.race.phase == Phase::Running {
                g.facts.picture(whole);
            }
            while g.left >= STEP {
                g.left -= STEP;
                g.step(&input, Some(&mut sc.r));
                g.aided &= !self.fast;
            }
            if let (Some(p), Some(n)) = (&self.party, g.news.take().filter(|_| !matches!(g.race.phase, Phase::Arrive))) {
                p.net.lock().pose(n);
            }
            let before = self.held;
            let hold = hands && self.keys.contains(&KeyCode::KeyR) || self.view_held >= 0.1;
            self.held = if hold { before + dt } else { 0.0 };
            if before < 0.4 && self.held >= 0.4 {
                g.recover();
                sc.r.moved();
            }
            if matches!(g.race.phase, Phase::Done | Phase::Retired) {
                self.over += dt;
            }
        }
        if let Some(f) = front.filter(|f| *f != Front::Rerun) {
            if f != Front::Covered && self.front != Some(f) {
                self.front = front;
                g.show_off(f);
                g.left = 0.0;
                sc.r.reset(&g.stage);
                self.room.enter();
                if let Some(film) = &mut self.film {
                    film.cut();
                }
            }
            if f != Front::Covered {
                g.left += dt;
                while g.left >= STEP {
                    g.left -= STEP;
                    g.idle(f, Some(&mut sc.r));
                }
                let lost = g.ai.wants_reset || g.s > g.stage.finish_s as f64 - 60.0 || !g.v.drives();
                if f == Front::Road && lost {
                    self.front = None;
                }
            }
        }
        let behind = match &mut self.state {
            State::Photo(_, b) => &mut **b,
            s => s,
        };
        let mut watch = match behind {
            State::Watch(w) => Some(&mut w.reel),
            State::Menu(_) => self.rerun.as_mut().map(|r| &mut r.0),
            _ => None,
        };
        let rerun = self.front == Some(Front::Rerun) && front == self.front;
        // From here to the end of the picture the car is where it is drawn.
        let (mut pose, mut view, mut lens, run);
        match &mut watch {
            Some(reel) if !photo => {
                if rerun && !reel.playing {
                    reel.seek(reel.seconds() - TAIL);
                    reel.playing = true;
                }
                let snd = g.snd.as_mut().map(|s| &mut s.0).filter(|_| !rerun);
                let f = reel.frame(&g.tape, &g.stage, Some(&mut sc.r), snd, &fly, &self.view, dt);
                (pose, view, lens, run) = (f.pose, f.view, f.lens, f.dt);
                if let Some((snd, _)) = g.snd.as_mut().filter(|_| !rerun) {
                    snd.still(run == 0.0);
                    if run > 0.0 {
                        snd.update(&g.stage, &reel.player.v, &view, reel.ear(), dt);
                    }
                }
            }
            Some(reel) => {
                let t;
                (pose, t) = reel.pose();
                pose.swap(&mut reel.player.v);
                reel.player.v.dress(t);
                (view, lens, run) = (self.view, None, 0.0);
            }
            None => {
                pose = g.trail.blend(g.left / STEP);
                pose.swap(&mut g.v);
                g.v.dress(g.left / STEP);
                let mut to = [KeyCode::KeyV, KeyCode::KeyB, KeyCode::KeyN].map(|k| self.keys.contains(&k));
                to.iter_mut().zip(self.hands.glance).for_each(|(k, h)| *k |= h);
                g.cam.snap = if driving { snap(to) } else { None };
                g.cam.look = if driving { [self.hands.sticks[2], self.hands.sticks[3]] } else { [0.0; 2] };
                let scene = front.filter(|f| *f != Front::Covered).map(|f| {
                    let film = self.film.get_or_insert_with(|| Film::new(Set::new(&g.stage)));
                    g.scene(f, film, &mut self.room, push, dt)
                });
                view = if photo { self.view } else { g.cam.update(&g.stage, &g.v, if driving { dt } else { 0.0 }) };
                let paused = !driving && g.race.phase != Phase::Arrive;
                (lens, run) = (None, if paused || photo { 0.0 } else { dt });
                if let Some(s) = scene {
                    (view, lens) = s;
                }
            }
        }
        if let (State::Menu(m), Some(_), false) = (&*behind, front, self.bare) {
            let wide = sc.config.width as f32 / sc.config.height as f32;
            let page = [f32::max(1920.0, 1080.0 * wide), 1080.0];
            view = view.aside(m.aside(page), wide).raise(m.lift());
        }
        if driving {
            g.hear(&view, dt);
        }
        // Again, because the state was looked at in between.
        let (mut snap, behind) = match &mut self.state {
            State::Photo(p, b) => (Some(p), &mut **b),
            s => (None, s),
        };
        let mut watch = match behind {
            State::Watch(w) => Some(&mut w.reel),
            State::Menu(_) => self.rerun.as_mut().map(|r| &mut r.0),
            _ => None,
        };
        let own = watch.is_none() && snap.is_none() && self.store.data.settings.ghost;
        let ghosts = if self.party.is_some() {
            if watch.is_none() { g.haunts() } else { vec![] }
        } else if own {
            g.haunt(0.0).into_iter().collect()
        } else {
            vec![]
        };
        let trip = g.trip(watch.as_deref(), self.store.data.settings.mph);
        let (car, lamps) = match &mut watch {
            Some(reel) => (&mut reel.player.v, reel.player.lamps),
            None => (&mut g.v, g.lamps),
        };
        let mut gain = 1.0;
        if let Some(p) = &mut snap {
            view = p.frame(&g.stage, &fly, dt);
            lens = Some(p.sharp(&view, car.pos, false));
            gain = p.gain();
        }
        self.view = view;
        let (tex, mut waited) = sc.page();
        let Some(tex) = tex else {
            self.auto.pause();
            pose.swap(car);
            // Hidden behind other windows, say. Nothing else holds the loop back then.
            std::thread::sleep(std::time::Duration::from_millis(30));
            return;
        };
        let to = tex.texture.create_view(&Default::default());
        let (w, h) = (sc.config.width, sc.config.height);
        let car: &Vehicle = car;
        let set = &self.store.data.settings;
        let mut shot = Shot { lens, gain, dirt: set.dirt, trip, scale: set.render_scale as f32 / 100.0 * self.auto.k as f32, detail: detail(set), ..Shot::new(view, Some(car), lamps, run as f32) };
        if let (Some(p), true) = (&mut snap, std::mem::take(&mut self.snap)) {
            // Large, without anything over it, and written while the game goes on.
            let big = (3840.0 / w as f64).max(1.0).min(8192.0 / w.max(h) as f64).max(1.0);
            let (bw, bh) = ((w as f64 * big).round() as u32, (h as f64 * big).round() as u32);
            let page = canvas(&sc.gpu, sc.config.format, bw, bh);
            shot.lens = Some(p.sharp(&view, car.pos, true));
            let scale = std::mem::replace(&mut shot.scale, 1.0);
            let fine = std::mem::take(&mut shot.detail);
            sc.r.fill = true;
            sc.r.draw(&g.stage, &shot, &page.create_view(&Default::default()), bw, bh);
            let px = pixels(&sc.gpu, &page);
            shot.lens = lens;
            (shot.scale, shot.detail) = (scale, fine);
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis());
            let place = match g.plan.stage.as_str() { "snow" => "sarvaz", "forest" => "kaarnajoki", s => s };
            let path = album().join(format!("rally-{place}-{}-{t}.png", g.plan.light));
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let r = image::save_buffer(&path, &px, bw, bh, image::ColorType::Rgba8);
                let _ = tx.send(r.map_err(|e| e.to_string()));
            });
            self.saving.push(rx);
            if let Some((snd, _)) = &mut g.snd {
                snd.ui("shutter");
            }
        }
        shot.ghosts = ghosts;
        let play = now.elapsed().saturating_sub(waited);
        sc.r.draw(&g.stage, &shot, &to, w, h);
        match &mut watch {
            Some(reel) => pose.swap(&mut reel.player.v),
            None => pose.swap(&mut g.v),
        }
        match &mut self.state {
            State::Drive => {
                if self.store.data.settings.hud {
                    g.show(&mut sc.ui, &view, [w, h], None, &self.store.data.settings, dt);
                } else {
                    g.hud.tick(dt);
                    sc.ui.begin(w, h, 1.0);
                }
            }
            State::Menu(m) => {
                let page = sc.ui.begin(w, h, 1.0);
                m.gear = gear;
                m.setup = (self.setup.step, self.pads.list().join(", "), self.setup.again);
                if !self.bare {
                    m.draw(&mut sc.ui, page, &self.store.data, &self.atlas);
                }
            }
            State::Watch(w1) => {
                let page = sc.ui.begin(w, h, 1.0);
                w1.reel.draw(&mut sc.ui, page);
            }
            State::Photo(p, _) => {
                let page = sc.ui.begin(w, h, 1.0);
                p.draw(&mut sc.ui, page);
            }
            State::Live(_) => {}
            State::Loading(_) => {
                let page = sc.ui.begin(w, h, 1.0);
                front::loading(&mut sc.ui, page, &self.store.data, &self.atlas, w, h);
            }
        }
        if let Some((t, _)) = &self.toast {
            let u = sc.ui.u;
            bar::toast(&mut sc.ui, [w as f32 / u, h as f32 / u], t);
        } else if let Some((f, _)) = self.won.front() {
            let u = sc.ui.u;
            bar::feat(&mut sc.ui, [w as f32 / u, h as f32 / u], f);
        }
        sc.ui.draw(&to);
        if let Some(n) = self.catch.take() {
            let t = &tex.texture;
            image::save_buffer(n, &pixels(&sc.gpu, t), w, h, image::ColorType::Rgba8).unwrap();
        }
        let done = Instant::now();
        sc.gpu.q.present(tex);
        waited += done.elapsed();
        if !std::mem::replace(&mut self.shown, true) {
            note("first picture is shown");
        }
        // How fast it goes, for whoever reads the log of another computer.
        let (n, sum, lines) = &mut self.pace;
        *n += 1;
        for (s, x) in sum.iter_mut().zip([now.elapsed(), play, waited].map(|t| t.as_secs_f64())) {
            *s += x;
        }
        if *lines < 4 || *lines < 16 && sum[0] >= 10.0 {
            let part = set.render_scale as f64 * self.auto.k;
            let [all, play, wait] = sum.map(|s| s * 1e3 / *n as f64);
            note(&format!("{all:.0} ms a picture ({n}): {play:.0} the game, {:.0} giving orders to draw, {wait:.0} waiting; scale {part:.0} % of {}x{}", (all - play - wait).max(0.0), sc.config.width, sc.config.height));
            (*n, *sum, *lines) = (0, [0.0; 3], *lines + 1);
        }
        if set.auto_scale {
            // Waiting for the graphics card or the screen is no work.
            let work = now.elapsed().saturating_sub(waited).as_secs_f64();
            let changed = self.auto.add(whole * 1e3, work * 1e3);
            if changed && self.bench.is_some() {
                println!("{:.1} s: {:.0} %", self.times.iter().sum::<f64>(), set.render_scale as f64 * self.auto.k);
            }
        }
        if self.bench.is_some() {
            self.times.push(dt);
        }
        let retired = self.game.race.phase == Phase::Retired;
        if driving && self.over > if retired { 3.0 } else { 1.5 } {
            self.finished(None);
        }
    }

    /// Gamepads and steering wheels.
    fn listen(&mut self, dt: f64, el: &ActiveEventLoop) {
        let flying = match &self.state {
            State::Photo(..) => true,
            State::Watch(w) => w.reel.flying,
            _ => false,
        };
        let drive = matches!(self.state, State::Drive);
        let wheel = self.store.data.wheel.as_ref();
        self.hands = self.pads.update(dt, !drive, !flying, wheel, self.store.data.settings.wheel_range);
        if self.hands.used {
            self.typing = false;
        }
        let before = self.view_held;
        self.view_held = if drive && self.hands.view { before + dt } else { 0.0 };
        if drive && self.duo.is_some() {
            return self.listen_two(dt);
        }
        if self.hands.lost && drive {
            self.pause();
            self.tell("The gamepad or wheel is gone");
            return;
        }
        use Press::*;
        for p in std::mem::take(&mut self.hands.pressed) {
            let k = match (&self.state, p) {
                (State::Drive, p) => {
                    let k = match p {
                        Y => KeyCode::KeyC,
                        Up => KeyCode::KeyL,
                        X => KeyCode::KeyH,
                        Start => KeyCode::Escape,
                        _ => continue,
                    };
                    self.drive_key(k);
                    continue;
                }
                // The buttons of the wheel are being asked for there.
                (State::Menu(m), _) if m.page == Page::Wheel => continue,
                (_, Up) => Key::Up,
                (_, Down) => Key::Down,
                (_, Left) => Key::Left,
                (_, Right) => Key::Right,
                (_, A) => Key::Ok,
                (_, B) => Key::Back,
                (State::Watch(w), X) if w.reel.flying => Key::Back,
                (State::Watch(_), X) => Key::Free,
                (_, X) => Key::Defaults,
                (State::Watch(_) | State::Live(_), Y) => Key::Camera,
                (_, PrevShoulder) => Key::Prev,
                (_, NextShoulder) => Key::Next,
                (State::Menu(m), Start) if m.page != Page::Pause => Key::Ok,
                (_, Start) => Key::Back,
                (_, View) => Key::Hide,
                (_, Y) => continue,
            };
            self.menu_key(k, el);
        }
    }

    fn scripted(&mut self, el: &ActiveEventLoop) {
        if self.script_t > 0.0 || self.catch.is_some() || self.script.is_empty() || matches!(self.state, State::Loading(_)) {
            return;
        }
        if self.fast {
            if matches!(self.state, State::Drive) {
                return;
            }
            self.fast = false;
        }
        if self.blind > 0.0 && matches!(self.state, State::Drive) {
            return;
        }
        self.script_t = 0.5;
        let what = match &self.state {
            State::Menu(m) => format!("{:?}, row {}{}", m.page, m.at, if m.asks() { ", asks" } else { "" }),
            State::Watch(w) => format!("replay at {:.1} of {:.1}", w.reel.time(), w.reel.seconds()),
            State::Photo(..) => "photo".into(),
            State::Live(l) => format!("live, {} at {:.0} m, {:.1} m/s, seen {}", l.live.eye().name(), l.live.car.s, l.live.car.v.speed, l.live.car.seen()),
            _ => format!("driving, {:?}", self.game.race.phase),
        };
        let k = self.script.pop().unwrap();
        let look = self.screen.as_ref().map(|s| s.r.look()).filter(|_| matches!(self.state, State::Menu(_)));
        println!("{what}: {k} {}", look.map_or(String::new(), |l| format!("({} {} {})", l.car, l.livery, l.number)));
        use KeyCode::*;
        let code = match k.as_str() {
            "up" => ArrowUp,
            "down" => ArrowDown,
            "left" => ArrowLeft,
            "right" => ArrowRight,
            "enter" => Enter,
            "esc" => Escape,
            "tab" => Tab,
            "c" => KeyC,
            "h" => KeyH,
            k if k.ends_with(".png") => {
                self.catch = Some(k.into());
                return;
            }
            "l" => KeyL,
            // Kept held: looks that way until the same word comes again.
            "v" | "b" | "n" => {
                let k = [KeyV, KeyB, KeyN][["v", "b", "n"].iter().position(|x| *x == k).unwrap()];
                if !self.keys.remove(&k) {
                    self.keys.insert(k);
                }
                return;
            }
            "e" => KeyE,
            "f" => KeyF,
            "q" => KeyQ,
            "w" => KeyW,
            "x" => KeyX,
            "space" => Space,
            k if k.starts_with('=') => {
                // Typed letters.
                if let State::Menu(m) = &mut self.state {
                    m.write(&k[1..], &mut self.store.data);
                }
                return;
            }
            "crash" => {
                self.blind = 16.0;
                return;
            }
            "launch" | "early" => {
                self.launch = Some(k == "launch");
                return;
            }
            // From the next start on the computer drives.
            "auto" => {
                self.ai = true;
                return;
            }
            "fast" => {
                self.fast = true;
                self.game.auto = true;
                return;
            }
            _ => return,
        };
        self.pressed(code, false, None, el);
        self.keys.remove(&code);
    }

    fn pressed(&mut self, k: KeyCode, repeat: bool, text: Option<&str>, el: &ActiveEventLoop) {
        let menu = !matches!(self.state, State::Drive | State::Loading(_));
        self.typing = true;
        // A name or a code is written; only keys without a letter do what they do elsewhere.
        if let State::Menu(m) = &mut self.state {
            let d = &mut self.store.data;
            if m.writes(d) {
                if k == KeyCode::Backspace {
                    return m.erase(d);
                }
                if let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c))) {
                    return m.write(t, d);
                }
            }
        }
        // Held keys repeat in menus only.
        if !self.keys.insert(k) && !(menu && repeat && k != KeyCode::Enter) {
            return;
        }
        match k {
            KeyCode::F11 => {
                if let Some(s) = &self.screen {
                    let on = s.window.fullscreen().is_some();
                    s.window.set_fullscreen((!on).then_some(Fullscreen::Borderless(None)));
                }
            }
            KeyCode::KeyM => {
                self.muted ^= true;
                self.apply();
            }
            _ if menu => {
                if let Some(k) = self.meaning(k) {
                    self.menu_key(k, el);
                }
            }
            _ if matches!(self.state, State::Drive) => self.drive_key(k),
            _ => {}
        }
    }

    /// What a key of the keyboard is for where it does not drive.
    fn meaning(&mut self, k: KeyCode) -> Option<Key> {
        use KeyCode::*;
        let (watch, flying) = match &mut self.state {
            State::Watch(w) => {
                if k == Space {
                    w.reel.play();
                    return None;
                }
                (true, w.reel.flying)
            }
            State::Photo(..) => (false, true),
            State::Live(_) if matches!(k, KeyC | KeyV) => return Some(Key::Camera),
            _ => (false, false),
        };
        Some(match k {
            ArrowLeft => Key::Left,
            ArrowRight => Key::Right,
            // They zoom instead.
            ArrowUp | ArrowDown if watch && flying => return None,
            ArrowUp => Key::Up,
            ArrowDown => Key::Down,
            Enter | NumpadEnter => Key::Ok,
            Escape | Backspace => Key::Back,
            KeyH => Key::Hide,
            KeyF if watch => Key::Free,
            KeyV | KeyC if watch => Key::Camera,
            // The others fly the camera.
            _ if flying => return None,
            KeyW => Key::Up,
            KeyS => Key::Down,
            KeyA => Key::Left,
            KeyD => Key::Right,
            Space => Key::Ok,
            KeyQ => Key::Prev,
            KeyE => Key::Next,
            KeyX => Key::Defaults,
            _ => return None,
        })
    }

    /// A key while a menu, a replay or the photo page is open.
    fn menu_key(&mut self, k: Key, el: &ActiveEventLoop) {
        if matches!(self.state, State::Live(_)) {
            return self.key_live(k);
        }
        let d = match &mut self.state {
            State::Watch(w) => w.reel.key(k, &self.view),
            State::Photo(p, _) => p.key(k),
            _ => None,
        };
        if !matches!(self.state, State::Menu(_)) {
            return self.perform(d);
        }
        let State::Menu(m) = &mut self.state else { return };
        // Without the page only the scene behind it is seen; any key brings the page back.
        if self.bare || k == Key::Hide && m.front().is_some_and(|f| f != Front::Covered) {
            self.bare ^= true;
            return;
        }
        let act = m.key(k, &mut self.store.data);
        self.beep(match k {
            Key::Ok => "ui_select",
            Key::Back => "ui_back",
            _ => "ui_move",
        });
        if let Some(a) = act {
            self.act(a, el);
        }
    }

    fn point(&mut self, click: bool, el: &ActiveEventLoop) {
        let u = self.screen.as_ref().map_or(1.0, |s| s.ui.u);
        let [x, y] = self.mouse.map(|m| m / u);
        if matches!(self.state, State::Live(_)) {
            return self.point_live(x, y, click);
        }
        let looking = self.grip == Some(Grip::Look);
        let (hit, d) = match &mut self.state {
            _ if looking => return,
            State::Watch(w) => w.reel.point(x, y, click, self.grip == Some(Grip::Time), &self.view),
            State::Photo(p, _) => p.point(x, y, click),
            _ => (None, None),
        };
        if !matches!(self.state, State::Menu(_)) {
            if click {
                self.grip = match hit {
                    None => Some(Grip::Look),
                    Some(bar::Hit::Time(_)) => Some(Grip::Time),
                    _ => None,
                };
            }
            return self.perform(d);
        }
        let (State::Menu(m), Some(sc)) = (&mut self.state, &self.screen) else { return };
        if self.bare {
            if click {
                self.bare = false;
            }
            return;
        }
        let (u, old) = (sc.ui.u, m.at);
        let act = m.point(self.mouse[0] / u, self.mouse[1] / u, click, &mut self.store.data);
        let moved = m.at != old;
        if click && m.page == Page::Garage && !m.over(self.mouse[0] / u, self.mouse[1] / u) {
            self.grip = Some(Grip::Look);
            return;
        }
        if click || moved {
            self.beep(if click { "ui_select" } else { "ui_move" });
        }
        if let Some(a) = act {
            self.act(a, el);
        }
    }

    fn drive_key(&mut self, k: KeyCode) {
        if self.duo.is_some() {
            return self.key_two(k);
        }
        let g = &mut self.game;
        let set = &mut self.store.data.settings;
        match k {
            KeyCode::Escape | KeyCode::KeyP => self.pause(),
            KeyCode::KeyC => {
                set.camera = (set.camera + 1) % 5;
                self.apply();
                self.store.save();
            }
            KeyCode::KeyH => {
                set.hud ^= true;
                self.store.save();
            }
            KeyCode::KeyL => g.lamps ^= true,
            KeyCode::KeyF if self.party.is_some() => {}
            KeyCode::KeyF => {
                self.pause();
                self.perform(Some(Do::Photo));
            }
            KeyCode::Tab if self.party.is_some() => {}
            KeyCode::Tab => {
                g.auto = !g.auto;
                g.ai.reset();
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let mut a = Window::default_attributes()
            .with_title("Scandinavian Flick")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        if let Some([x, y]) = self.window {
            a = a.with_inner_size(winit::dpi::LogicalSize::new(720, 405)).with_position(winit::dpi::LogicalPosition::new(x, y));
        }
        let window = Arc::new(el.create_window(a).expect("window"));
        let inst = flick::render::instance();
        note("window is open");
        for a in pollster::block_on(inst.enumerate_adapters(wgpu::Backends::all())) {
            let i = a.get_info();
            note(&format!("there is {} through {:?} ({:?})", i.name, i.backend, i.device_type));
        }
        let surface = inst.create_surface(window.clone()).expect("surface");
        let gpu = Gpu::new(&inst, Some(&surface));
        let size = window.inner_size();
        let mut config =
            surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("surface format");
        config.format = config.format.remove_srgb_suffix();
        if !self.script.is_empty() && surface.get_capabilities(&gpu.adapter).usages.contains(wgpu::TextureUsages::COPY_SRC) {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        surface.configure(&gpu.dev, &config);
        note(&format!("shows {}x{} {:?}", config.width, config.height, config.format));
        let r = Renderer::new(&gpu, config.format, &self.game.stage, &self.store.data.look(), &self.game.plan.daylight());
        let ui = Ui::new(&gpu, config.format);
        note("first stage is loaded");
        self.screen = Some(Screen { window, surface, config, gpu, r: Drawn(Some(r)), ui });
        self.last = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                if self.bench.is_none() && !self.fast && self.script.is_empty() && matches!(self.state, State::Drive) {
                    self.pause();
                }
                self.grip = None;
                if let (State::Watch(w), true) = (&mut self.state, self.script.is_empty()) {
                    w.reel.stop();
                }
            }
            WindowEvent::Resized(s) => {
                if let Some(sc) = self.screen.as_mut().filter(|_| s.width > 0 && s.height > 0) {
                    (sc.config.width, sc.config.height) = (s.width, s.height);
                    flick::render::settle(&sc.gpu.dev);
                    sc.surface.configure(&sc.gpu.dev, &sc.config);
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame(el);
                self.script_t -= self.last.elapsed().as_secs_f64().max(1.0 / 120.0);
                self.scripted(el);
                if let Some(limit) = self.bench {
                    if self.times.iter().sum::<f64>() >= limit {
                        // The first pictures after loading prepare things and are not like the others.
                        self.times.drain(..self.times.len().min(10));
                        self.times.sort_by(f64::total_cmp);
                        let n = self.times.len().max(1);
                        let mean = self.times.iter().sum::<f64>() / n as f64;
                        println!(
                            "{} · {n} frames · {:.0} a second · slowest 1% {:.1} ms",
                            self.game.title(),
                            1.0 / mean,
                            self.times.get(n * 99 / 100).map_or(0.0, |t| t * 1e3)
                        );
                        self.bench = None;
                        el.exit();
                    }
                }
                if let Some(s) = &self.screen {
                    s.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let old = self.mouse;
                self.mouse = [position.x as f32, position.y as f32];
                if self.grip == Some(Grip::Look) {
                    let k = self.screen.as_ref().map_or(1.0, |s| s.window.scale_factor());
                    self.drag[0] += (self.mouse[0] - old[0]) as f64 / k;
                    self.drag[1] += (self.mouse[1] - old[1]) as f64 / k;
                }
                self.point(false, el);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.point(true, el),
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => self.grip = None,
            WindowEvent::MouseWheel { delta, .. } => {
                let by = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 40.0,
                };
                self.wheel += by;
                if let State::Photo(p, _) = &mut self.state {
                    let n = self.wheel.trunc();
                    self.wheel -= n;
                    p.lens(n as i32);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(k) = event.physical_key else { return };
                if event.state == ElementState::Released {
                    self.keys.remove(&k);
                    return;
                }
                self.pressed(k, event.repeat, event.text.as_deref(), el);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(s) = &self.screen {
            s.window.request_redraw();
        }
    }
}

fn detail(s: &store::Settings) -> Detail {
    Detail { shadows: s.shadows, smooth: s.smooth, slant: s.slant, shade: s.shade, beams: s.beams, scenery: s.scenery }
}

/// The assets folder lies where the game was started, beside the program, or in the project it was built from.
fn find_assets() {
    let has = |d: &std::path::Path| d.join("assets").join("cars").is_dir();
    if has(std::path::Path::new(".")) {
        return;
    }
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let dir = beside.into_iter().chain([env!("CARGO_MANIFEST_DIR").into()]).find(|d| has(d));
    if dir.and_then(|d| std::env::set_current_dir(d).ok()).is_none() {
        eprintln!("The assets folder is missing. It belongs beside the program.");
        std::process::exit(1);
    }
}

fn main() {
    find_assets();
    let o = options().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    if let (Some(c), true) = (&o.open, o.tell) {
        let p = &c.start.plan;
        return print!("{}", c.report(&Stage::build(p.course(), p.reverse, true)));
    }
    if let Some(p) = &o.wav {
        return record(&o, p);
    }
    if let Some(p) = &o.shot {
        return picture(&o, p);
    }
    // Where a player finds it: beside the program on Windows, otherwise beside what the game keeps.
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let kept = Store::folder();
    let dirs: Vec<_> = if cfg!(windows) { beside.into_iter().chain(kept).collect() } else { kept.into_iter().collect() };
    if o.bench.is_none() {
        flick::journal::open(&dirs);
    }
    let el = EventLoop::new().expect("event loop");
    el.set_control_flow(ControlFlow::Poll);
    let mut store = if o.bench.is_some() { Store::at(None) } else { Store::open() };
    if o.bench.is_some() {
        (store.data.settings.render_scale, store.data.settings.auto_scale) = (o.scale, o.auto);
        let s = &mut store.data.settings;
        (s.shadows, s.smooth, s.slant) = (o.detail.shadows, o.detail.smooth, o.detail.slant);
        (s.shade, s.beams, s.scenery, s.eased) = (o.detail.shade, o.detail.beams, o.detail.scenery, true);
    }
    if o.straight {
        store.data.plan = o.plan.clone();
    }
    if let Some(v) = o.view {
        store.data.settings.camera = v as u8;
    }
    let game = Game::new(&store.data.plan, o.at, o.at.is_some() || o.bench.is_some());
    let files = if o.mute { None } else { Files::load("assets/audio").map_err(|e| eprintln!("no sound: {e}")).ok() };
    let mut app = App {
        shown: false,
        pace: (0, [0.0; 3], 0),
        game,
        store,
        state: State::Drive,
        files: files.map(Arc::new),
        screen: None,
        keys: HashSet::new(),
        last: Instant::now(),
        held: 0.0,
        over: 0.0,
        front: None,
        room: Showroom::default(),
        bare: false,
        rerun: None,
        clips: vec![],
        clip: None,
        atlas: Atlas::default(),
        paint: None,
        heard: String::new(),
        mouse: [0.0; 2],
        muted: false,
        ai: o.ai,
        script: o.keys.clone(),
        window: o.window,
        script_t: 0.0,
        fast: false,
        blind: 0.0,
        launch: None,
        auto: scale::Auto::default(),
        asked: (0, false, Detail::default()),
        bench: o.bench,
        times: vec![],
        pads: Pads::new(),
        hands: Hands::default(),
        setup: Setup::default(),
        typing: true,
        view_held: 0.0,
        grip: None,
        drag: [0.0; 2],
        wheel: 0.0,
        view: View { pos: Default::default(), axes: Default::default(), fov: 0.8, near: 0.1, inside: false },
        film: None,
        toast: None,
        won: Default::default(),
        snap: false,
        catch: None,
        saving: vec![],
        party: None,
        finder: None,
        duo: None,
    };
    app.sound();
    if let (Some(beside), true) = (o.split, o.bench.is_some()) {
        (app.store.data.duo, app.store.data.split.beside) = (true, beside);
        app.state = State::Loading(0);
    } else if let Some(c) = o.open {
        app.apply();
        app.open(c);
    } else if o.straight {
        if !app.game.rolling {
            let d = &mut app.store.data;
            d.rally = Some(Rally::single(&d.plan, &d.level, d.number.0, rally::seed()));
        }
        app.begin();
    } else {
        app.apply();
        app.stop(Menu::new(Page::Title));
    }
    el.run_app(&mut app).expect("event loop");
}
