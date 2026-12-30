//! What is kept between visits: settings, the last choices and best times.
use crate::stage::{Course, Kind};
use crate::data::CARS;
use crate::livery::{liveries, livery, Look};
use crate::rally::{self, Rally};
use crate::tape::Track;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub auto_gear: bool,
    /// 0 off, 1 low, 2 high; the same for the next two.
    pub steer_assist: u8,
    pub tc: u8,
    pub stability: u8,
    pub abs: bool,
    /// 0 off, 1 reduced, 2 full.
    pub damage: u8,
    pub voice: bool,
    /// Later −1, normal 0, earlier 1, much earlier 2.
    pub call_timing: i8,
    pub notes: bool,
    pub subtitles: bool,
    /// The best drive goes along as a ghost.
    pub ghost: bool,
    /// Split times against your best drive instead of the fastest rival.
    pub against_best: bool,
    /// How far a steering wheel is turned for full lock, percent of its way.
    pub wheel_range: u8,
    /// Index into the cameras.
    pub camera: u8,
    pub hud: bool,
    /// Percent.
    pub ui_scale: u8,
    pub mph: bool,
    /// Percent of the window at which the scene is drawn.
    pub render_scale: u8,
    /// Goes below that when the game is slow.
    pub auto_scale: bool,
    /// See `render::Detail`.
    pub shadows: u8,
    pub smooth: u8,
    pub slant: u8,
    pub shade: bool,
    pub beams: bool,
    pub scenery: bool,
    /// A weak graphics card has had its say in these. After that they are the player's.
    pub eased: bool,
    /// Dust, mud and snow on the car. Only for the eye.
    pub dirt: bool,
    pub vol_master: u8,
    pub vol_engine: u8,
    pub vol_effects: u8,
    pub vol_voice: u8,
    pub vol_music: u8,
}
impl Default for Settings {
    fn default() -> Settings {
        Settings {
            auto_gear: true,
            steer_assist: 2,
            tc: 1,
            stability: 1,
            abs: true,
            damage: 2,
            voice: true,
            call_timing: 0,
            notes: true,
            subtitles: false,
            ghost: true,
            against_best: false,
            wheel_range: 60,
            camera: 0,
            hud: true,
            ui_scale: 100,
            mph: false,
            render_scale: 100,
            auto_scale: true,
            shadows: 1,
            smooth: 1,
            slant: 2,
            shade: true,
            beams: true,
            scenery: true,
            eased: false,
            dirt: true,
            vol_master: 80,
            vol_engine: 85,
            vol_effects: 80,
            vol_voice: 90,
            vol_music: 50,
        }
    }
}

impl Settings {
    /// For a weak graphics card, once: without what costs the most. True if something was changed.
    pub fn ease(&mut self) -> bool {
        if self.eased {
            return false;
        }
        (self.shade, self.beams, self.scenery, self.eased) = (false, false, false, true);
        true
    }
}

/// What to drive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub stage: String,
    pub reverse: bool,
    pub light: String,
    /// Minutes after midnight at the start; none: as usual for the weather.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<u32>,
    pub car: String,
    pub tyre: String,
}
impl Default for Plan {
    fn default() -> Plan {
        let s = |s: &str| s.to_string();
        let mut p = Plan { stage: s("forest"), reverse: false, light: s("evening"), clock: None, car: s("halden"), tyre: s("gravelMedium") };
        if !rally::PLACES.contains_key("forest") {
            p.go_to(&rally::PLACES.keys()[0]);
        }
        p.car = crate::data::car("halden").id.clone();
        p
    }
}
const GRAVEL: [&str; 3] = ["gravelSoft", "gravelMedium", "gravelHard"];
const SNOW: [&str; 3] = ["snowStud", "snowShort", "snowSoft"];
const TARMAC: [&str; 3] = ["tarSoft", "tarHard", "tarWinter"];

pub fn tyres(kind: Kind) -> &'static [&'static str; 3] {
    match kind {
        Kind::Gravel => &GRAVEL,
        Kind::Snow => &SNOW,
        Kind::Tarmac => &TARMAC,
    }
}

fn turn(list: &[&str], now: &str, by: i32) -> String {
    let i = list.iter().position(|x| *x == now).unwrap_or(0) as i32;
    list[(i + by).rem_euclid(list.len() as i32) as usize].into()
}
impl Plan {
    pub fn course(&self) -> Course {
        Course::of(&self.stage)
    }
    pub fn kind(&self) -> Kind {
        self.course().kind()
    }
    pub fn place(&self) -> &'static rally::Place {
        rally::place(&self.stage)
    }
    fn lights(&self) -> Vec<&'static str> {
        let all = &self.place().conditions;
        // Where both names of a clear sky are known, rallies use the other one; it is the same weather.
        all.keys().map(|k| k.as_str()).filter(|k| *k != "evening" || !all.contains_key("clear")).collect()
    }
    /// Minutes after midnight at the start.
    pub fn hour(&self) -> u32 {
        self.clock.unwrap_or(self.place().conditions[&self.light].clock)
    }
    /// Half an hour later or earlier, on the hour or half past.
    pub fn next_hour(&mut self, by: i32) {
        let h = self.hour() as i32;
        let to = if by > 0 { h.div_euclid(30) + 1 } else { (h - 1).div_euclid(30) };
        self.clock = Some((to * 30).rem_euclid(1440) as u32);
    }
    pub fn suggested(&self) -> &'static str {
        rally::suggested(&self.stage, &self.light)
    }
    pub fn next_stage(&mut self, by: i32) {
        let here = &self.place().country;
        let all: Vec<_> = rally::PLACES.iter().filter(|p| p.1.country == *here).map(|p| p.0.as_str()).collect();
        let to = turn(&all, &self.stage, by);
        self.go_to(&to);
    }
    /// The first stage of another country.
    pub fn next_country(&mut self, by: i32) {
        let mut all: Vec<_> = rally::PLACES.values().map(|p| p.country.as_str()).collect();
        all.dedup();
        let to = turn(&all, &self.place().country, by);
        let first = rally::PLACES.iter().find(|p| p.1.country == to).map(|p| p.0.clone());
        self.go_to(&first.unwrap());
    }
    /// Another road, in its first conditions.
    pub fn go_to(&mut self, stage: &str) {
        self.stage = stage.into();
        self.light = self.lights()[0].into();
        self.clock = None;
        self.tyre = self.suggested().into();
    }
    pub fn next_light(&mut self, by: i32) {
        // The hour stays as it is.
        self.clock = Some(self.hour());
        self.light = turn(&self.lights(), &self.light, by);
        self.tyre = self.suggested().into();
    }
    pub fn next_car(&mut self, by: i32) {
        let all: Vec<_> = CARS.iter().map(|c| c.id.as_str()).collect();
        self.car = turn(&all, &self.car, by);
    }
    pub fn next_tyre(&mut self, by: i32) {
        self.tyre = turn(tyres(self.kind()), &self.tyre, by);
    }
    /// Repairs a choice that does not exist, as after editing the file by hand.
    pub fn check(&mut self) {
        if rally::find(&self.stage).is_none() {
            *self = Plan::default();
        }
        if !self.lights().contains(&self.light.as_str()) {
            self.clock = self.clock.or(self.place().conditions.get(&self.light).map(|c| c.clock));
            self.light = self.lights()[0].into();
        }
        self.clock = self.clock.filter(|c| *c < 1440);
        if crate::data::find(&self.car).is_none() {
            self.car = CARS[0].id.clone();
        }
        if !tyres(self.kind()).contains(&self.tyre.as_str()) {
            self.tyre = self.suggested().into();
        }
    }
    /// Times are compared among drives with the same key.
    pub fn key(&self) -> String {
        // Most roads got mixed ground, which is slower: older times are kept, but not compared.
        let soil = if self.course().0.mixed() { "/soil" } else { "" };
        let light = if self.lights().contains(&self.light.as_str()) { &self.light } else { "clear" };
        format!("{}/{}/{light}/{}{soil}", self.stage, if self.reverse { "reverse" } else { "forward" }, self.car)
    }
    /// Whether it is the same road, driven with the same car and tyres.
    pub fn same_road(&self, o: &Plan) -> bool {
        (&self.stage, self.reverse, &self.car, &self.tyre) == (&o.stage, o.reverse, &o.car, &o.tyre)
    }
    /// Whether it is the same road in the same weather; the car may differ.
    pub fn same_place(&self, o: &Plan) -> bool {
        (&self.stage, self.reverse, &self.light, self.hour()) == (&o.stage, o.reverse, &o.light, o.hour())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub settings: Settings,
    pub plan: Plan,
    /// Times at the three splits and the finish.
    pub best: BTreeMap<String, [f64; 4]>,
    /// Chosen for each car.
    pub livery: BTreeMap<String, String>,
    /// On the doors.
    pub number: Number,
    /// The steering wheel, once it is set up.
    pub wheel: Option<crate::pad::Wheel>,
    /// Achievements, and where they were earned.
    pub feats: BTreeMap<String, String>,
    /// How quick the rivals are.
    pub level: String,
    /// The rally chosen for the weekend.
    pub event: String,
    /// Tyres chosen last for each kind of road.
    pub tyres: BTreeMap<String, String>,
    /// The single stage or rally that is being driven.
    #[serde(skip)]
    pub rally: Option<Rally>,
    /// For the other players.
    pub name: String,
    /// Seconds between two starts, when hosting.
    pub gap: Gap,
    /// Two players at this computer, and whether they are driving now.
    pub split: crate::split::Split,
    #[serde(skip)]
    pub duo: bool,
    /// The drive from a file that is being watched, and its car.
    #[serde(skip)]
    pub watched: Option<(Plan, Look)>,
    /// What the host has chosen for everybody, in a game with others.
    #[serde(skip)]
    pub online: Option<crate::net::Offer>,
    /// The rally weekend to go on with. It has a file of its own.
    #[serde(skip)]
    pub weekend: Option<Rally>,
}

/// The player's own folder.
pub fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// A start number; 1 to 15 are taken.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Number(pub u8);
impl Default for Number {
    fn default() -> Number {
        Number(27)
    }
}
/// Seconds between two starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap(pub u16);
impl Default for Gap {
    fn default() -> Gap {
        Gap(crate::net::GAPS[0])
    }
}
impl Number {
    pub fn step(&mut self, by: i32) {
        self.0 = (self.0 as i32 + by).clamp(16, 99) as u8;
    }
}
impl Saved {
    /// How the chosen car is painted.
    pub fn look(&self) -> Look {
        self.look_of(&self.plan.car)
    }
    pub fn look_of(&self, car: &str) -> Look {
        if let Some((_, l)) = self.watched.as_ref().filter(|w| w.1.car == car) {
            return Look { car: car.into(), livery: livery(car, &l.livery).id.clone(), number: l.number };
        }
        // Somebody else's car of this name is painted like ours.
        let id = self.livery.get(crate::asset::source(car)).map_or("", |s| s.as_str());
        Look { car: car.into(), livery: livery(car, id).id.clone(), number: self.number.0 }
    }
    /// The stage to drive now, with its car and tyres.
    pub fn now(&self) -> Plan {
        if let Some((p, _)) = &self.watched {
            return p.clone();
        }
        if let Some(o) = &self.online {
            return o.plan.clone();
        }
        self.rally.as_ref().map_or_else(|| self.plan.clone(), |r| r.stop().plan(&r.car, &r.tyre))
    }
    /// The settings to drive with: some may be the host's.
    pub fn effective(&self) -> Settings {
        let mut s = self.settings.clone();
        if let Some(o) = &self.online {
            o.rules.put(&mut s);
        }
        s
    }
    /// The name the others see.
    pub fn called(&self) -> String {
        let n = crate::net::tidy_name(&self.name);
        if n.is_empty() { format!("Driver {}", self.number.0) } else { n }
    }
    /// After another road or weather was chosen.
    pub fn fit_tyre(&mut self) {
        self.plan.tyre = rally::tyre(&self.tyres, &self.plan.stage, &self.plan.light);
    }
    pub fn keep_tyre(&mut self, course: &str, tyre: &str) {
        self.tyres.insert(rally::kind(course).id().into(), tyre.into());
    }
    pub fn next_livery(&mut self, by: i32) {
        let ids: Vec<_> = liveries(&self.plan.car).iter().map(|l| l.id.as_str()).collect();
        let id = turn(&ids, &self.look().livery, by);
        self.livery.insert(self.plan.car.clone(), id);
    }
}

pub struct Store {
    pub data: Saved,
    /// None: nothing is kept.
    path: Option<PathBuf>,
}

impl Store {
    /// The usual place, or the file named by FLICK_SAVE.
    pub fn open() -> Store {
        Store::at(Store::file())
    }
    fn file() -> Option<PathBuf> {
        std::env::var_os("FLICK_SAVE").map(PathBuf::from).or_else(|| {
            let dir = if cfg!(windows) {
                PathBuf::from(std::env::var_os("APPDATA")?)
            } else if cfg!(target_os = "macos") {
                home()?.join("Library/Application Support")
            } else {
                home()?.join(".local/share")
            };
            Some(dir.join("Scandinavian Flick").join("save.json"))
        })
    }
    /// Where the game keeps its things.
    pub fn folder() -> Option<PathBuf> {
        let d = Store::file()?.parent()?.to_path_buf();
        std::fs::create_dir_all(&d).ok().map(|_| d)
    }
    pub fn at(path: Option<PathBuf>) -> Store {
        let mut data = Saved::default();
        if let Some((p, text)) = path.as_ref().and_then(|p| Some((p, std::fs::read(p).ok()?))) {
            match serde_json::from_slice(&text) {
                Ok(d) => data = d,
                Err(e) => {
                    // Keep the unreadable file; the next save would replace it.
                    eprintln!("{} cannot be read ({e}); starting afresh", p.display());
                    let _ = std::fs::rename(p, p.with_extension("unreadable.json"));
                }
            }
        }
        data.plan.check();
        data.number.step(0);
        data.name = crate::net::tidy_name(&data.name);
        if !crate::net::GAPS.contains(&data.gap.0) {
            data.gap = Gap::default();
        }
        let p = data.plan.clone();
        let kinds = [Kind::Gravel, Kind::Snow, Kind::Tarmac];
        data.tyres.retain(|c, t| kinds.iter().any(|k| k.id() == c && tyres(*k).contains(&t.as_str())));
        if p.tyre != p.suggested() {
            data.tyres.entry(p.kind().id().into()).or_insert(p.tyre);
        }
        data.fit_tyre();
        let weekend = path.as_ref().and_then(|p| std::fs::read(p.with_file_name("rally.json")).ok());
        data.weekend = weekend.and_then(|t| serde_json::from_slice::<Rally>(&t).ok()?.check());
        let s = &mut data.settings;
        s.camera = s.camera.min(4);
        s.ui_scale = s.ui_scale.clamp(80, 120);
        s.render_scale = s.render_scale.clamp(50, 200);
        (s.shadows, s.smooth, s.slant) = (s.shadows.min(1), s.smooth.min(1), s.slant.min(3));
        s.wheel_range = s.wheel_range.clamp(20, 100);
        let mut store = Store { data, path };
        store.merge();
        store
    }
    /// Where drives are kept.
    pub fn replays(&self) -> Option<PathBuf> {
        Some(self.path.as_ref()?.parent()?.join("replays"))
    }
    /// Clear weather had two names on some roads, with records of their own: the better one counts.
    fn merge(&mut self) {
        let old = self.data.best.clone();
        for (k, t) in old.iter().filter(|(k, _)| k.contains("/evening/")) {
            let place = k.split('/').next().and_then(|s| rally::PLACES.get(s));
            if !place.is_some_and(|p| p.conditions.contains_key("clear")) {
                continue;
            }
            let to = k.replace("/evening/", "/clear/");
            if self.data.best.get(&to).is_none_or(|b| t[3] < b[3]) {
                let ghost = self.ghost(k);
                self.data.best.insert(to.clone(), *t);
                if let Some(g) = ghost {
                    self.keep(&to, &g);
                }
            }
        }
    }
    fn track(&self, key: &str) -> Option<PathBuf> {
        Some(self.path.as_ref()?.parent()?.join("ghosts").join(key.replace('/', "-") + ".ghost"))
    }
    /// The ghost of the best drive, if it is the one with this time.
    pub fn ghost(&self, key: &str) -> Option<Track> {
        let t = Track::read(&std::fs::read(self.track(key)?).ok()?)?;
        self.data.best.get(key).is_some_and(|b| (b[3] - t.time).abs() < 0.01).then_some(t)
    }
    pub fn keep(&self, key: &str, t: &Track) {
        let Some(p) = self.track(key) else { return };
        let write = || {
            std::fs::create_dir_all(p.parent().unwrap())?;
            let new = p.with_extension("new");
            std::fs::write(&new, t.bytes())?;
            std::fs::rename(&new, &p)
        };
        if let Err(e) = write() {
            eprintln!("could not save to {}: {e}", p.display());
        }
    }
    /// Keeps the rally weekend as it stands, or forgets it.
    pub fn save_weekend(&self) {
        let Some(p) = self.path.as_ref().map(|p| p.with_file_name("rally.json")) else { return };
        let done = match &self.data.weekend {
            None if !p.exists() => Ok(()),
            None => std::fs::remove_file(&p),
            Some(w) => (|| {
                std::fs::create_dir_all(p.parent().unwrap())?;
                let new = p.with_extension("new");
                std::fs::write(&new, serde_json::to_vec(w)?)?;
                std::fs::rename(&new, &p)
            })(),
        };
        if let Err(e) = done {
            eprintln!("could not save to {}: {e}", p.display());
        }
    }
    pub fn save(&self) {
        let Some(p) = &self.path else { return };
        let write = || {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            let new = p.with_extension("new");
            std::fs::write(&new, serde_json::to_vec_pretty(&self.data)?)?;
            std::fs::rename(&new, p)
        };
        if let Err(e) = write() {
            eprintln!("could not save to {}: {e}", p.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eases_a_weak_card_once() {
        let mut s = Settings::default();
        assert!(s.ease() && !s.shade && !s.beams && !s.scenery);
        s.beams = true;
        assert!(!s.ease() && s.beams, "the player's choice stays");
    }

    #[test]
    fn kept() {
        let dir = std::env::temp_dir().join(format!("flick-store-{}", std::process::id()));
        let file = dir.join("save.json");
        let mut s = Store::at(Some(file.clone()));
        assert_eq!(s.data, Saved::default());
        s.data.settings.tc = 2;
        s.data.plan.next_stage(1);
        s.data.best.insert(s.data.plan.key(), [60.1, 120.2, 180.3, 240.4]);
        s.save();
        assert_eq!(Store::at(Some(file.clone())).data, s.data);
        // The rally, until it is forgotten.
        s.data.weekend = Some(Rally::weekend(&s.data.plan, "works", 27, &s.data.tyres, 7));
        s.save_weekend();
        assert_eq!(Store::at(Some(file.clone())).data, s.data);
        s.data.weekend = None;
        s.save_weekend();
        assert_eq!(Store::at(Some(file.clone())).data, s.data);
        // A setting from another version is ignored, a missing one gets its default.
        std::fs::write(&file, r#"{"settings":{"tc":0,"new":1},"plan":{"stage":"moon"}}"#).unwrap();
        let t = Store::at(Some(file.clone()));
        assert_eq!((t.data.settings.tc, t.data.settings.abs, t.data.plan), (0, true, Plan::default()));
        // Soft shadows had two kinds once.
        std::fs::write(&file, r#"{"settings":{"shadows":2}}"#).unwrap();
        assert_eq!(Store::at(Some(file.clone())).data.settings.shadows, 1);
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Store::at(Some(file.clone())).data, Saved::default());
        assert!(dir.join("save.unreadable.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn choices() {
        let mut p = Plan::default();
        p.next_light(-1);
        assert_eq!((p.light.as_str(), p.tyre.as_str()), ("rain", "gravelSoft"));
        p.next_light(-1);
        assert_eq!((p.light.as_str(), p.tyre.as_str()), ("mist", "gravelSoft"));
        p.next_stage(1);
        assert_eq!((p.light.as_str(), p.tyre.as_str()), ("clear", "snowStud"));
        p.next_car(-2);
        assert_eq!(p.key(), "snow/forward/clear/tarn");
        assert!(Plan { stage: "nouni".into(), ..Plan::default() }.key().ends_with("/soil"));
    }
    #[test]
    fn weather() {
        // Every stage has several kinds of weather, each once, and the hour stays when they change.
        for stage in rally::PLACES.keys() {
            let mut p = Plan::default();
            p.go_to(stage);
            p.next_hour(3);
            let (hour, first) = (p.hour(), p.light.clone());
            let mut names = vec![];
            loop {
                names.push(crate::sun::weather(&p.light));
                p.next_light(1);
                assert_eq!(p.hour(), hour, "{stage}");
                if p.light == first {
                    break;
                }
            }
            println!("{stage}: {}", names.join(", "));
            let all = names.len();
            names.sort();
            names.dedup();
            assert!(names.len() == all && all >= 3, "{stage}");
        }
        // Clear evenings had records of their own once. The better one is kept, with its ghost.
        let dir = std::env::temp_dir().join(format!("flick-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("save.json");
        let (a, b) = ("braus/forward/evening/vesper/soil", "braus/forward/clear/vesper/soil");
        let text = format!(r#"{{"plan":{{"stage":"braus","light":"evening","car":"vesper","tyre":"tarSoft"}},"best":{{"{a}":[1,2,3,4],"{b}":[1,2,3,5]}}}}"#);
        std::fs::write(&file, text).unwrap();
        let mut ghost = Track::default();
        ghost.time = 4.0;
        let st = crate::stage::Stage::build(Course::of("forest"), false, true);
        ghost.add(1.0, &crate::vehicle::Vehicle::new(crate::data::car("vesper"), &st, Default::default()));
        Store { data: Saved::default(), path: Some(file.clone()) }.keep(a, &ghost);
        let s = Store::at(Some(file));
        assert_eq!((s.data.plan.light.as_str(), s.data.plan.hour(), s.data.plan.key().as_str()), ("clear", 1010, b));
        assert_eq!((s.data.best[b][3], s.data.best.len(), s.ghost(b).map(|g| g.time)), (4.0, 2, Some(4.0)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
