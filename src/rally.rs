//! The rally: its stages, the rivals and their times, the tables and what is kept from stage to stage.
//! The stages themselves are data: each folder in `assets/roads` is a road and each file in `assets/rallies`
//! a rally on some of them; nothing here depends on their number or order.
use crate::asset::{source, Asset};
use crate::data::{car, kit, CARS, TYRES};
use crate::race::Fault;
use crate::service::{self, Job, Tune};
use crate::store::Plan;
use crate::vehicle::wreck::Wreck;
use crate::stage::{homes, roads, roads::Road, Course, Kind};
use crate::sun::Spot;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, OnceLock, RwLock};

/// One stage of a rally as it is planned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub course: String,
    pub reverse: bool,
    pub light: String,
    #[serde(default)]
    pub day: String,
    /// Minutes after midnight when the first car starts.
    pub clock: u32,
    /// The five fastest get more points.
    #[serde(default)]
    pub power: bool,
}
#[derive(Deserialize)]
pub struct Rival {
    pub id: String,
    pub num: u8,
    pub driver: String,
    pub nat: String,
    pub co: String,
    pub car: String,
    /// All as parts of the time: a hundredth is one second in a hundred.
    pace: f64,
    spread: f64,
    risk: f64,
    gravel: f64,
    snow: f64,
    tarmac: f64,
    night: f64,
    mist: f64,
    #[serde(default)]
    late: f64,
}
#[derive(Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    shift: f64,
    squeeze: f64,
    pub about: String,
}
#[derive(Deserialize)]
pub struct Light {
    pub name: String,
    pub clock: u32,
    pub temp: i32,
    pub sky: String,
    night: f64,
    mist: f64,
}
/// All about a road, from its folder in `assets/roads`.
#[derive(Deserialize)]
pub struct Place {
    /// Its place in the list; steps of ten leave room between.
    pub order: u32,
    pub name: String,
    /// "Other" for places that do not exist.
    pub country: String,
    pub surface: String,
    pub about: String,
    /// Metres from start to finish, forwards.
    pub length: f64,
    pub conditions: IndexMap<String, Light>,
    pub sun: Spot,
    /// The road itself.
    pub road: Road,
    /// Finish and splits of a computer driver, by way (`fwd`, `rev`, `fwd-rain`, `rev-rain`), car and tyre.
    /// A car made after the road brings its own.
    #[serde(skip)]
    pub times: HashMap<String, HashMap<String, Times>>,
    #[serde(skip)]
    asset: Option<&'static Asset>,
    #[serde(skip)]
    sum: OnceLock<u64>,
    #[serde(skip)]
    whole: OnceLock<Vec<u8>>,
}
pub type Times = HashMap<String, [f64; 4]>;
impl Place {
    fn new(asset: &'static Asset) -> Result<(String, Place), String> {
        // A new road is driven to measure its times before it has any.
        let timing = std::env::var_os("FLICK_UNTIMED").is_some();
        asset.needs(if timing { &["road.json", "land.road", "things.json"] } else { &crate::asset::ROAD })?;
        let mut p: Place = asset.json("road.json")?;
        if asset.has("times.json") {
            p.times = asset.json("times.json")?;
        }
        p.sun.check()?;
        p.asset = Some(asset);
        if p.conditions.is_empty() {
            return Err("road.json: no conditions".into());
        }
        if !timing && ["fwd", "rev"].iter().any(|w| p.times.get(*w).is_none_or(|t| t.is_empty())) {
            return Err("times.json: no times for both ways".into());
        }
        if asset.lender != 0 {
            homes::borrow(asset)?;
        }
        // One that wants a building nobody has is left out.
        roads::Thing::read(&asset.read("things.json")?, asset).map_err(|e| format!("things.json: {e}"))?;
        let r = &mut p.road;
        (r.id, r.name, r.asset) = (&asset.id, p.name.clone().leak(), Some(asset));
        Ok((asset.id.clone(), p))
    }
    /// To compare with those of others, and to send.
    pub fn sum(&self) -> u64 {
        *self.sum.get_or_init(|| {
            self.asset.map_or(0, |a| sum(a, &self.road.homes()))
        })
    }
    pub fn whole(&self) -> &[u8] {
        self.whole.get_or_init(|| {
            // Surfaces that several share go in once.
            let more: BTreeMap<_, _> = self.road.homes().iter().flat_map(|h| h.whole()).collect();
            self.asset.map_or(vec![], |a| a.whole("roads", more.into_iter().collect()))
        })
    }
}
/// The complete roads of a folder, in order.
pub fn places_in(dir: &std::path::Path) -> IndexMap<String, Place> {
    let mut all = crate::asset::all(dir, Place::new);
    all.sort_by(|a, b| (a.1.order, &a.0).cmp(&(b.1.order, &b.0)));
    all.into_iter().collect()
}
pub static PLACES: LazyLock<IndexMap<String, Place>> = LazyLock::new(|| {
    let all = places_in("assets/roads".as_ref());
    assert!(!all.is_empty(), "no complete road in assets/roads");
    all
});
/// Of a road and the buildings beside it, which are in order of their names.
pub(crate) fn sum(a: &Asset, homes: &[&'static homes::Home]) -> u64 {
    let own = ("road".to_string(), a.sum("roads").to_le_bytes().to_vec());
    let all = homes.iter().map(|h| (source(h.name).to_string(), h.sum().to_le_bytes().to_vec()));
    crate::asset::sum_of(std::iter::once(own).chain(all))
}
static LENT: RwLock<Vec<(&'static str, &'static Place)>> = RwLock::new(vec![]);
/// Takes a road from somebody else.
pub(crate) fn borrow(a: &'static Asset, want: u64) -> Result<(), String> {
    let (_, p) = Place::new(a)?;
    if p.sum() != want {
        return Err("this is something else".into());
    }
    let p: &'static Place = Box::leak(Box::new(p));
    let r = &p.road;
    r.check()?;
    // If it can be built, it can be driven.
    crate::stage::Stage::build(Course(r), false, true);
    LENT.write().unwrap().push((&a.id, p));
    Ok(())
}
/// A road that is here, own or lent.
pub fn find(id: &str) -> Option<&'static Place> {
    PLACES.get(id).or_else(|| LENT.read().unwrap().iter().find(|p| p.0 == id).map(|p| p.1))
}
/// A road by its name, or the first.
pub fn place(id: &str) -> &'static Place {
    find(id).unwrap_or(&PLACES[0])
}
/// A rally one can start.
#[derive(Deserialize)]
pub struct Event {
    #[serde(skip)]
    pub id: String,
    order: u32,
    pub name: String,
    pub about: String,
    pub legs: Vec<Leg>,
}
pub fn event(id: &str) -> &'static Event {
    EVENTS.iter().find(|e| e.id == id).unwrap_or(&EVENTS[0])
}
pub fn next_event(id: &str, by: i32) -> String {
    let i = EVENTS.iter().position(|e| e.id == id).unwrap_or(0) as i32;
    EVENTS[(i + by).rem_euclid(EVENTS.len() as i32) as usize].id.clone()
}
/// What the road of a stage is made of.
pub fn kind(course: &str) -> Kind {
    Course::named(course).map_or(Kind::Gravel, |c| c.kind())
}
macro_rules! table {
    ($name:ident, $ty:ty, $file:literal) => {
        pub static $name: LazyLock<$ty> =
            LazyLock::new(|| serde_json::from_slice(&crate::built_in!($file)).expect($file));
    };
}
table!(RIVALS, Vec<Rival>, "drivers.json");
table!(LEVELS, Vec<Level>, "levels.json");

/// The rallies in `assets/rallies` whose roads are all there.
pub static EVENTS: LazyLock<Vec<Event>> = LazyLock::new(|| {
    let dir = std::path::Path::new("assets/rallies");
    let files = Asset::folder(dir);
    let read = |id: &String| -> Result<Event, String> {
        let mut e: Event = files.json(&format!("{id}.json"))?;
        e.id = id.clone();
        match e.legs.iter().find(|l| !known(l)) {
            Some(l) => Err(format!("no road {} with {} weather", l.course, l.light)),
            None if e.legs.is_empty() => Err("no stages".into()),
            None => Ok(e),
        }
    };
    let mut all = vec![];
    // Plain or packed; one that is there as both counts once.
    let names = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().to_string());
    let ids: std::collections::BTreeSet<String> = names.filter_map(|n| n.strip_suffix(".br").unwrap_or(&n).strip_suffix(".json").map(String::from)).collect();
    for id in &ids {
        match read(id) {
            Ok(e) => all.push(e),
            Err(e) => eprintln!("assets/rallies/{id} is left out: {e}"),
        }
    }
    all.sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
    assert!(!all.is_empty(), "no rally in assets/rallies");
    all
});
fn known(l: &Leg) -> bool {
    PLACES.get(&l.course).is_some_and(|p| p.conditions.contains_key(&l.light)) && l.clock < 1440
}

const POINTS: [u32; 10] = [25, 17, 15, 12, 10, 8, 6, 4, 2, 1];
const POWER: [u32; 5] = [5, 4, 3, 2, 1];
/// Seconds between two cars.
const APART: u32 = 120;
/// Seconds more than the fastest for a stage that was not finished.
const REJOIN: f64 = 300.0;
/// How much a rival's own car changes their time against yours.
const BALANCE: f64 = 0.2;
pub const YOU: &str = "player";

pub fn level(id: &str) -> &'static Level {
    LEVELS.iter().find(|l| l.id == id).unwrap_or(&LEVELS[1])
}
pub fn next_level(id: &str, by: i32) -> String {
    let i = LEVELS.iter().position(|l| l.id == id).unwrap_or(1) as i32;
    LEVELS[(i + by).rem_euclid(LEVELS.len() as i32) as usize].id.clone()
}
pub fn suggested(course: &str, light: &str) -> &'static str {
    match (kind(course), light) {
        (Kind::Snow, _) => "snowStud",
        (Kind::Tarmac, _) => "tarSoft",
        (_, "mist" | "rain") => "gravelSoft",
        _ => "gravelMedium",
    }
}

fn down(s: f64) -> f64 {
    (s * 10.0 + 1e-4).floor() / 10.0
}
fn tenth(s: f64) -> f64 {
    crate::jsmath::round(s * 10.0) / 10.0
}
fn hash(words: &[&str]) -> u32 {
    let mut t = 2166136261u32;
    for c in words.join("|").chars() {
        t = (t ^ c as u32).wrapping_mul(16777619);
    }
    t ^= t >> 15;
    t = t.wrapping_mul(2246822507);
    t ^ t >> 13
}
/// Luck that is the same each time it is drawn from the same seed.
struct Dice(u32);
impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(1831565813);
        let mut i = self.0;
        i = (i ^ i >> 15).wrapping_mul(i | 1);
        i ^= i.wrapping_add((i ^ i >> 7).wrapping_mul(i | 61));
        (i ^ i >> 14) as f64 / 4294967296.0
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn gauss(&mut self) -> f64 {
        loop {
            let r = (-2.0 * (1.0 - self.next()).ln()).sqrt();
            let g = r * (2.0 * std::f64::consts::PI * self.next()).cos();
            if g.abs() <= 2.6 {
                return g;
            }
        }
    }
    fn pick<T: Copy>(&mut self, l: &[T]) -> T {
        l[(self.next() * l.len() as f64) as usize]
    }
}

/// One crew on one stage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: String,
    /// Retired earlier and not there at all.
    pub absent: bool,
    pub splits: Vec<Option<f64>>,
    /// None: did not finish.
    pub time: Option<f64>,
    /// Why not.
    pub reason: Option<String>,
    pub penalty: f64,
    pub penalties: Vec<(Fault, usize, f64)>,
    pub top_speed: f64,
    pub average: f64,
    /// Taken on after giving up.
    pub rejoined: bool,
}
impl Run {
    /// At a split, or at the finish for the number after the last.
    fn at(&self, line: usize, lines: usize) -> Option<f64> {
        if line >= lines { self.time } else { self.splits.get(line).copied().flatten() }
    }
}
/// How each crew feels on this weekend, or the one bad weekend they have.
fn form(seed: u32) -> HashMap<&'static str, f64> {
    let one = |r: &'static Rival| {
        let mut d = Dice(hash(&[&seed.to_string(), "form", &r.id]));
        let f = d.gauss() * 0.004;
        (r.id.as_str(), f + if d.next() < 0.09 { d.range(0.012, 0.028) } else { 0.0 })
    };
    RIVALS.iter().map(one).collect()
}

/// A stage of this rally with its names.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub leg: Leg,
    /// "SS3".
    pub label: String,
    pub title: String,
    pub light: &'static str,
    pub temp: i32,
    pub length: f64,
}
impl Stop {
    /// The weather in a word.
    pub fn sky(&self) -> &'static str {
        crate::sun::weather(&self.leg.light)
    }
    pub fn kind(&self) -> Kind {
        kind(&self.leg.course)
    }
    pub fn course(&self) -> Course {
        Course::of(&self.leg.course)
    }
    pub fn plan(&self, car: &str, tyre: &str) -> Plan {
        let l = &self.leg;
        Plan { stage: l.course.clone(), reverse: l.reverse, light: l.light.clone(), clock: Some(l.clock), car: car.into(), tyre: tyre.into() }
    }
}
fn road(l: &Leg) -> String {
    format!("{}-{}", l.course, if l.reverse { "rev" } else { "fwd" })
}
/// The computer's times on the road of a leg, dry or wet, with a car, by tyre.
pub fn times(l: &Leg, car: &str) -> Times {
    let way = if l.reverse { "rev" } else { "fwd" };
    let wet = format!("{way}-rain");
    let of = |course: &str, way: &str, car: &str| -> Option<&'static Times> {
        // The tables know what is lent by its usual name.
        let here = find(course)?.times.get(way).and_then(|t| t.get(source(car)));
        here.or_else(|| kit(car).times.get(&format!("{}-{way}", source(course))))
    };
    let way = if l.light == "rain" && place(&l.course).times.contains_key(&wet) { &wet } else { way };
    if let Some(t) = of(&l.course, way, car) {
        return t.clone();
    }
    // Neither knows the other: as much slower or faster than another car as on the roads both have driven.
    let (other, base) = place(&l.course).times[way].iter().min_by_key(|t| t.0).unwrap();
    let mut by = vec![];
    for (course, p) in PLACES.iter() {
        for w in p.times.keys() {
            if let (Some(a), Some(b)) = (of(course, w, car), of(course, w, other)) {
                by.extend(a.iter().filter_map(|(tyre, t)| Some(t[0] / b.get(tyre)?[0])));
            }
        }
    }
    let k = if by.is_empty() { 1.0 } else { by.iter().sum::<f64>() / by.len() as f64 };
    base.iter().map(|(tyre, t)| (tyre.clone(), t.map(|s| s * k))).collect()
}
/// Metres from start to finish.
fn length(l: &Leg) -> f64 {
    place(&l.course).length - if l.reverse { 110.0 } else { 0.0 }
}
pub fn stops(legs: &[Leg]) -> Vec<Stop> {
    let name = |l: &Leg| format!("{}{}", place(&l.course).name, if l.reverse { " reverse" } else { "" });
    let names: Vec<String> = legs.iter().map(name).collect();
    let count = |n: &String, to: usize| names[..to].iter().filter(|x| *x == n).count();
    legs.iter()
        .enumerate()
        .map(|(i, leg)| {
            let light = &place(&leg.course).conditions[&leg.light];
            let n = &names[i];
            let title = if count(n, names.len()) > 1 { format!("{n} {}", count(n, i) + 1) } else { n.clone() };
            Stop { leg: leg.clone(), label: format!("SS{}", i + 1), title, light: &light.name, temp: light.temp, length: length(leg) }
        })
        .collect()
}

/// Who drives: a rival or you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Who {
    pub id: &'static str,
    pub num: u8,
    pub driver: &'static str,
    pub co: &'static str,
    /// Empty for you.
    pub nat: &'static str,
    pub car: &'static str,
}
impl Who {
    pub fn you(&self) -> bool {
        self.id == YOU
    }
}
/// Position and distance to the first; no position without a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Row<T> {
    pub who: Who,
    pub pos: Option<usize>,
    pub gap: f64,
    pub of: T,
}
/// Fastest first, equal times share a position, those without a time last.
fn rank<T>(mut list: Vec<T>, time: impl Fn(&T) -> Option<f64>) -> Vec<(Option<usize>, f64, T)> {
    list.sort_by(|a, b| match (time(a), time(b)) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    let first = list.first().and_then(&time);
    let mut last = (None, 0);
    list.into_iter()
        .enumerate()
        .map(|(i, x)| {
            let t = time(&x);
            if t != last.0 {
                last = (t, i + 1);
            }
            (t.map(|_| last.1), t.zip(first).map_or(0.0, |(t, f)| tenth(t - f)), x)
        })
        .collect()
}
/// Your time at a line against the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub finish: bool,
    pub time: Option<f64>,
    pub diff: Option<f64>,
    pub pos: Option<usize>,
    pub fastest: bool,
}
pub struct Outcome {
    pub rows: Vec<Row<Run>>,
    pub lines: Vec<Line>,
}
/// A crew in the overall table.
#[derive(Clone, Debug, PartialEq)]
pub struct Total {
    pub time: Option<f64>,
    pub times: Vec<Option<f64>>,
    /// Stage and reason.
    pub stopped: Option<(String, String)>,
    /// Places won since the stage before.
    pub moved: i32,
    pub points: u32,
    pub wins: usize,
}
/// The time to beat.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub who: &'static str,
    pub times: [f64; 4],
    pub podium: f64,
}
pub struct Service {
    pub items: Vec<Job>,
    pub suggested: Vec<String>,
    pub tyre: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub penalty: u32,
    pub used: u32,
    pub repaired: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rally {
    /// False for a single stage against the same rivals.
    pub weekend: bool,
    /// Which of the rallies; empty for the original.
    #[serde(default)]
    pub event: String,
    pub legs: Vec<Leg>,
    pub car: String,
    pub level: String,
    pub seed: u32,
    /// Your start number.
    pub number: u8,
    pub index: usize,
    pub results: Vec<Vec<Run>>,
    pub service: Vec<Work>,
    pub wreck: Option<Wreck>,
    /// Repaired at the last service.
    pub fixed: Vec<String>,
    pub tyre: String,
    pub tune: Tune,
    /// You gave up and have not gone on.
    pub stopped: bool,
    /// Driven so far by yourself, to every finish and without damage. False for rallies from before this was noted.
    #[serde(default)]
    pub clean: bool,
    #[serde(skip)]
    pub stops: Vec<Stop>,
}

impl Rally {
    fn new(weekend: bool, legs: Vec<Leg>, plan: &Plan, level: &str, number: u8, tyres: &BTreeMap<String, String>, seed: u32) -> Rally {
        let first = &legs[0];
        Rally {
            weekend,
            event: String::new(),
            tyre: tyre(tyres, &first.course, &first.light),
            stops: stops(&legs),
            legs,
            car: plan.car.clone(),
            level: level.into(),
            seed,
            number,
            index: 0,
            results: vec![],
            service: vec![],
            wreck: None,
            fixed: vec![],
            tune: Tune::default(),
            stopped: false,
            clean: true,
        }
    }
    pub fn weekend(plan: &Plan, level: &str, number: u8, tyres: &BTreeMap<String, String>, seed: u32) -> Rally {
        Rally::new(true, event("northland").legs.clone(), plan, level, number, tyres, seed)
    }
    pub fn at(e: &Event, plan: &Plan, level: &str, number: u8, tyres: &BTreeMap<String, String>, seed: u32) -> Rally {
        Rally { event: e.id.clone(), ..Rally::new(true, e.legs.clone(), plan, level, number, tyres, seed) }
    }
    pub fn single(plan: &Plan, level: &str, number: u8, seed: u32) -> Rally {
        let clock = plan.hour();
        let leg = Leg { course: plan.stage.clone(), reverse: plan.reverse, light: plan.light.clone(), day: String::new(), clock, power: false };
        Rally { tyre: plan.tyre.clone(), ..Rally::new(false, vec![leg], plan, level, number, &BTreeMap::new(), seed) }
    }
    /// The same stage and rivals once more.
    pub fn again(&self) -> Rally {
        Rally { index: 0, results: vec![], service: vec![], wreck: None, fixed: vec![], stopped: false, clean: true, ..self.clone() }
    }
    /// After reading it from a file; None if it makes no sense.
    pub fn check(mut self) -> Option<Rally> {
        let lines = |r: &Run| r.id == YOU || r.absent || RIVALS.iter().any(|x| x.id == r.id);
        let fine = self.index < self.legs.len()
            && self.legs.iter().all(known)
            && (self.index..=self.index + 1).contains(&self.results.len())
            && self.service.len() == self.index
            && CARS.iter().any(|c| c.id == self.car)
            && self.results.iter().all(|r| r.iter().any(|x| x.id == YOU) && r.iter().all(lines))
            && TYRES.get(&self.tyre).is_some();
        self.stops = if fine { stops(&self.legs) } else { vec![] };
        fine.then_some(self)
    }

    pub fn stop(&self) -> &Stop {
        &self.stops[self.index]
    }
    pub fn last(&self) -> bool {
        self.index + 1 == self.legs.len()
    }
    /// This stage has been driven.
    pub fn driven(&self) -> bool {
        self.results.len() > self.index
    }
    pub fn done(&self) -> bool {
        self.results.len() == self.legs.len() || self.stopped
    }
    pub fn can_rejoin(&self) -> bool {
        self.stopped && self.weekend && !self.last()
    }
    pub fn who(&self, id: &str) -> Who {
        match RIVALS.iter().find(|r| r.id == id) {
            Some(r) => Who { id: &r.id, num: r.num, driver: &r.driver, co: &r.co, nat: &r.nat, car: &car(&r.car).name },
            None => Who { id: YOU, num: self.number, driver: "You", co: "", nat: "", car: &car(&self.car).name },
        }
    }
    /// Rivals who have retired before stage `n`.
    fn out(&self, n: usize) -> Vec<&str> {
        let runs = self.results.iter().take(n).flatten();
        runs.filter(|r| r.id != YOU && r.time.is_none()).map(|r| r.id.as_str()).collect()
    }

    /// The rivals' drives on the present stage: always the same for the same seed.
    pub fn field(&self) -> Vec<Run> {
        let (leg, ground) = (&self.stop().leg, self.stop().kind());
        let light = &place(&leg.course).conditions[&leg.light];
        let level = level(&self.level);
        let form = if self.weekend { form(self.seed) } else { HashMap::new() };
        let no = if self.weekend {
            self.index as u32 + 1
        } else {
            hash(&[&format!("{}-{}", road(leg), leg.light)]) % 97 + 100
        };
        let times = |car: &str| times(leg, car)[suggested(&leg.course, &leg.light)];
        let own = times(&self.car);
        let x: Vec<f64> = [0.0].into_iter().chain(own[1..].iter().map(|s| s / own[0])).chain([1.0]).collect();
        let out = self.out(self.index);
        let (stops, ditch): (&[&str], _) = if ground == Kind::Snow {
            (&["Stuck in a snow bank", "Off the road", "Broken steering", "Gearbox", "Engine"], "Stuck in snow")
        } else {
            (&["Rolled", "Broken suspension", "Engine", "Off the road", "Gearbox", "Hit a rock"], "Off the road")
        };
        let run = |y: &Rival| {
            if out.contains(&y.id.as_str()) {
                return Run { id: y.id.clone(), absent: true, splits: vec![None; 3], ..Run::default() };
            }
            let mut w = Dice(hash(&[&self.seed.to_string(), "stage", &no.to_string(), &leg.course, &leg.light, &y.id]));
            let par = own[0] * (1.0 + BALANCE * (times(&y.car)[0] / own[0] - 1.0));
            let skill = y.pace
                + match ground { Kind::Gravel => y.gravel, Kind::Snow => y.snow, Kind::Tarmac => y.tarmac }
                + y.night * light.night
                + y.mist * light.mist
                + form.get(y.id.as_str()).unwrap_or(&0.0)
                + w.gauss() * y.spread * 0.6;
            let skill = skill * level.squeeze + level.shift;
            let risk = y.risk * (1.0 + 0.35 * light.night + 0.25 * light.mist);
            let sector = 1 + (w.next() * (x.len() - 1) as f64) as usize;
            let (mut loss, mut reason) = (0.0, None);
            if w.next() < risk {
                let a = w.next();
                if a < 0.4 {
                    (loss, reason) = (w.range(5.0, 15.0), Some("Spin"));
                } else if a < 0.68 {
                    (loss, reason) = (w.range(18.0, 70.0), Some("Puncture"));
                } else if a < 0.86 {
                    (loss, reason) = (w.range(35.0, 150.0), Some(ditch));
                } else {
                    (loss, reason) = (f64::INFINITY, Some(w.pick(stops)));
                }
            }
            let (mut t, mut at) = (0.0, vec![]);
            for a in 1..x.len() {
                let (long, mid) = (x[a] - x[a - 1], (x[a] + x[a - 1]) / 2.0);
                t += par * long * (1.0 + skill + y.late * (0.5 - mid) + w.gauss() * y.spread * level.squeeze);
                if a == sector {
                    t += loss;
                }
                at.push(t.is_finite().then(|| down(t)));
            }
            let time = at.pop().unwrap();
            Run { id: y.id.clone(), splits: at, time, reason: reason.map(Into::into), ..Run::default() }
        };
        RIVALS.iter().map(run).collect()
    }

    /// The fastest rival and the time for the podium.
    pub fn target(&self) -> Target {
        let mut f: Vec<Run> = self.field().into_iter().filter(|r| r.time.is_some()).collect();
        f.sort_by(|a, b| a.time.unwrap().total_cmp(&b.time.unwrap()));
        let r = &f[0];
        let s = |i: usize| r.splits[i].unwrap();
        Target { who: self.who(&r.id).driver, times: [s(0), s(1), s(2), r.time.unwrap()], podium: f[f.len().min(3) - 1].time.unwrap() }
    }
    /// Where you stand after `line` of the present stage with this time, among the rivals.
    pub fn place(field: &[Run], line: usize, time: f64) -> usize {
        1 + field.iter().filter_map(|r| r.at(line, r.splits.len())).filter(|t| *t < time).count()
    }
    /// Seconds after midnight and your number on the road.
    pub fn start(&self) -> (u32, usize) {
        let out = self.out(self.index);
        let order: Vec<&str> = if self.index > 0 {
            self.overall(self.index - 1).iter().rev().filter(|r| r.of.time.is_some()).map(|r| r.who.id).collect()
        } else {
            RIVALS.iter().map(|r| r.id.as_str()).chain([YOU]).collect()
        };
        let i = order.iter().filter(|o| !out.contains(o)).position(|o| *o == YOU).unwrap_or(0);
        (self.stop().leg.clock * 60 + i as u32 * APART, i + 1)
    }

    /// Writes down your drive among the others.
    pub fn finish(&mut self, you: Run, wreck: Option<Wreck>) {
        if self.driven() {
            return;
        }
        let mut all = self.field();
        self.stopped = you.time.is_none();
        all.push(Run { id: YOU.into(), ..you });
        self.results.push(all);
        self.wreck = wreck;
        self.fixed.clear();
    }
    pub fn result(&self, n: usize) -> Outcome {
        let here: Vec<Run> = self.results[n].iter().filter(|r| !r.absent).cloned().collect();
        let rows: Vec<Row<Run>> =
            rank(here, |r| r.time).into_iter().map(|(pos, gap, of)| Row { who: self.who(&of.id), pos, gap, of }).collect();
        let count = rows.iter().map(|r| r.of.splits.len()).max().unwrap_or(0);
        let line = |s: usize| {
            let at = |r: &Run| r.at(s, count);
            let sector = |r: &Run| {
                let from = if s > 0 { r.at(s - 1, count) } else { Some(0.0) };
                Some(tenth(at(r)? - from?))
            };
            // The first of the fastest, in the order of the results.
            let quick = rows.iter().filter_map(|r| Some((r, sector(&r.of)?))).reduce(|a, b| if b.1 < a.1 { b } else { a });
            let time = rows.iter().find(|r| r.who.you()).and_then(|r| at(&r.of));
            let others: Vec<f64> = rows.iter().filter(|r| !r.who.you()).filter_map(|r| at(&r.of)).collect();
            let top = others.iter().copied().reduce(f64::min);
            Line {
                finish: s == count,
                time,
                diff: time.zip(top).map(|(t, b)| tenth(t - b)),
                pos: time.map(|t| 1 + others.iter().filter(|o| **o < t).count()),
                fastest: quick.is_some_and(|q| q.0.who.you()),
            }
        };
        Outcome { lines: (0..=count).map(line).collect(), rows }
    }
    /// The table after stage `n`, counted from 0.
    pub fn overall(&self, n: usize) -> Vec<Row<Total>> {
        let ids = || RIVALS.iter().map(|r| r.id.as_str()).chain([YOU]);
        let table = |n: usize| {
            let list = ids().map(|id| {
                let (mut sum, mut late, mut stopped, mut times) = (0.0, 0, None, vec![]);
                for (k, stage) in self.results.iter().enumerate().take(n + 1) {
                    let run = stage.iter().find(|r| r.id == id);
                    let time = run.and_then(|r| r.time);
                    if time.is_none() && stopped.is_none() {
                        let why = run.and_then(|r| r.reason.clone()).unwrap_or_else(|| "Retired".into());
                        stopped = Some((self.stops[k].label.clone(), why));
                    }
                    times.push(time);
                    sum += time.unwrap_or(0.0);
                    if id == YOU && k < n {
                        late += self.service.get(k).map_or(0, |s| s.penalty);
                    }
                }
                let time = stopped.is_none().then(|| tenth(sum + late as f64));
                (id, Total { time, times, stopped, moved: 0, points: 0, wins: 0 })
            });
            rank(list.collect(), |t| t.1.time)
        };
        let before = if n > 0 { table(n - 1) } else { vec![] };
        let was = |id: &str| before.iter().find(|b| b.2.0 == id).and_then(|b| b.0);
        table(n)
            .into_iter()
            .map(|(pos, gap, (id, t))| {
                let moved = was(id).zip(pos).map_or(0, |(a, b)| a as i32 - b as i32);
                Row { who: self.who(id), pos, gap, of: Total { moved, ..t } }
            })
            .collect()
    }
    /// Your place at the moment, once a stage is done.
    pub fn position(&self) -> Option<usize> {
        self.overall(self.results.len().checked_sub(1)?).iter().find(|r| r.who.you())?.pos
    }

    /// Goes on after giving up, for a price.
    pub fn rejoin(&mut self) {
        if !self.can_rejoin() {
            return;
        }
        let all = self.results.last_mut().unwrap();
        let top = all.iter().filter_map(|r| r.time).fold(f64::INFINITY, f64::min);
        let me = all.iter_mut().find(|r| r.id == YOU).unwrap();
        (me.time, me.rejoined, me.splits) = (Some(tenth(down(top) + REJOIN)), true, vec![]);
        // The crew has it running again.
        let jobs = service::jobs(self.wreck.as_ref(), &self.fixed, false, self.rwd());
        self.fixed.extend(jobs.into_iter().filter(|j| j.stops).map(|j| j.id));
        self.stopped = false;
    }
    fn rwd(&self) -> bool {
        car(&self.car).diff.split == 0.0
    }
    /// The service after this stage, if there is one.
    pub fn at_service(&self, tyres: &BTreeMap<String, String>) -> Option<Service> {
        if !self.weekend || self.last() || self.stopped || !self.driven() {
            return None;
        }
        let next = &self.stops[self.index + 1].leg;
        let items = service::jobs(self.wreck.as_ref(), &self.fixed, next.light == "night" || crate::sun::over(&next.course, next.clock).dark(), self.rwd());
        Some(Service { suggested: service::best(&items), items, tyre: tyre(tyres, &next.course, &next.light) })
    }
    /// On to the next stage; false if these repairs take too long.
    pub fn leave_service(&mut self, repairs: &[String], tyre: &str) -> bool {
        let Some(s) = self.at_service(&BTreeMap::new()) else { return false };
        let b = service::bill(&s.items, repairs);
        if b.allowed {
            self.service.push(Work { penalty: b.penalty, used: b.used, repaired: repairs.to_vec() });
            self.fixed.extend(repairs.iter().cloned());
            self.tyre = tyre.into();
            self.index += 1;
        }
        b.allowed
    }

    /// The table with points, and those of the power stage.
    pub fn end(&self) -> (Vec<Row<Total>>, Vec<(Who, f64, u32)>) {
        let mut all = self.overall(self.results.len().saturating_sub(1));
        let power: Vec<(Who, f64, u32)> = match self.legs.iter().position(|l| l.power).filter(|p| *p < self.results.len()) {
            Some(p) => self
                .result(p)
                .rows
                .iter()
                .filter_map(|r| Some((r.who, r.of.time?, *POWER.get(r.pos? - 1)?)))
                .collect(),
            None => vec![],
        };
        let winners: Vec<&str> = (0..self.results.len())
            .filter_map(|n| self.result(n).rows.first().filter(|r| r.pos.is_some()).map(|r| r.who.id))
            .collect();
        for r in &mut all {
            let place = r.pos.and_then(|p| POINTS.get(p - 1)).copied().unwrap_or(0);
            r.of.points = place + power.iter().filter(|p| p.0.id == r.who.id).map(|p| p.2).sum::<u32>();
            r.of.wins = winners.iter().filter(|w| **w == r.who.id).count();
        }
        (all, power)
    }
}
/// The one last chosen for this kind of road, else the usual.
pub fn tyre(chosen: &BTreeMap<String, String>, course: &str, light: &str) -> String {
    chosen.get(kind(course).id()).cloned().unwrap_or_else(|| suggested(course, light).into())
}

/// Something new each time.
pub fn seed() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    hash(&[&t.as_nanos().to_string()]) % 1_000_000_000
}

/// Time against distance: between two lines it runs evenly.
#[derive(Clone, Debug)]
pub struct Pacer {
    /// Station and time at start, splits and finish.
    at: Vec<[f64; 2]>,
}
impl Pacer {
    pub fn new(lines: &[f64], times: &[f64]) -> Pacer {
        Pacer { at: lines.iter().copied().zip([0.0].into_iter().chain(times.iter().copied())).map(|(s, t)| [s, t]).collect() }
    }
    fn read(&self, x: f64, from: usize) -> f64 {
        let (a, to) = (&self.at, 1 - from);
        if x <= a[0][from] {
            return a[0][to];
        }
        match a.windows(2).find(|w| x < w[1][from]) {
            Some(w) => w[0][to] + (w[1][to] - w[0][to]) * (x - w[0][from]) / (w[1][from] - w[0][from]),
            None => a[a.len() - 1][to],
        }
    }
    pub fn time(&self, s: f64) -> f64 {
        self.read(s, 0)
    }
    pub fn station(&self, t: f64) -> f64 {
        self.read(t, 1)
    }
}
