//! Service between two stages: what is broken, what it takes to repair, and how the car is set up.
use crate::vehicle::wreck::{Mark, Wreck};
use crate::vehicle;
use serde::{Deserialize, Serialize};

pub const BUDGET: u32 = 30;
/// More than this many minutes late is not allowed.
pub const MAX_LATE: u32 = 15;
pub const LATE_PER_MINUTE: u32 = 10;

const WHEELS: [&str; 4] = ["FL", "FR", "RL", "RR"];
const LAMPS: [(&str, &str); 4] =
    [("lamp_HL", "Left headlamp"), ("lamp_HR", "Right headlamp"), ("lamp_TL", "Left tail lamp"), ("lamp_TR", "Right tail lamp")];

/// Seconds to replace a part that is wholly broken.
fn work(part: &str) -> f64 {
    match part {
        "radiator" | "arm" | "strut" => 240.0,
        "fan" | "battery" => 90.0,
        "intercooler" | "exhaust" | "shaft" => 180.0,
        "engine" => 900.0,
        "gearbox" => 720.0,
        "airbox" | "lamp_HL" | "lamp_HR" | "tyre" => 60.0,
        "driveshaft" => 300.0,
        "fuel_cell" | "diff_R" => 420.0,
        "lamp_TL" | "lamp_TR" => 45.0,
        "steering" => 360.0,
        "rod" | "brake" => 150.0,
        _ => 0.0,
    }
}
fn effort(part: &str, k: f64) -> f64 {
    work(part) * (0.15 + 0.85 * k)
}
const MACHINES: [(&str, &[&str]); 10] = [
    ("radiator", &["radiator", "fan"]),
    ("intercooler", &["intercooler"]),
    ("engine", &["engine"]),
    ("gearbox", &["gearbox"]),
    ("driveline", &["driveshaft", "diff_R"]),
    ("fuel_cell", &["fuel_cell"]),
    ("battery", &["battery"]),
    ("airbox", &["airbox"]),
    ("exhaust", &["exhaust"]),
    ("steering", &["steering"]),
];
struct Panels {
    id: &'static str,
    zone: Option<usize>,
    crush: f64,
    work: f64,
    /// Name, seconds, and what the crew calls it.
    parts: &'static [(&'static str, f64, &'static str)],
}
const BODY: [Panels; 6] = [
    Panels { id: "front", zone: Some(0), crush: 0.5, work: 480.0, parts: &[
        ("bonnet", 60.0, "bonnet"), ("bumper_F", 60.0, "bumper"), ("fender_FL", 75.0, "left wing"), ("fender_FR", 75.0, "right wing"),
        ("splitter", 30.0, "splitter"), ("mudflap_FL", 10.0, ""), ("mudflap_FR", 10.0, ""),
    ] },
    Panels { id: "rear", zone: Some(1), crush: 0.5, work: 420.0, parts: &[
        ("boot", 60.0, "boot lid"), ("wing_R", 45.0, "spoiler"), ("bumper_R", 60.0, "bumper"), ("quarter_L", 90.0, "left panel"),
        ("quarter_R", 90.0, "right panel"), ("mudflap_RL", 10.0, ""), ("mudflap_RR", 10.0, ""),
    ] },
    Panels { id: "side_L", zone: Some(2), crush: 0.22, work: 300.0, parts: &[
        ("door_L", 60.0, "door"), ("door_RL", 60.0, "rear door"), ("mirror_L", 10.0, "mirror"),
    ] },
    Panels { id: "side_R", zone: Some(3), crush: 0.22, work: 300.0, parts: &[
        ("door_R", 60.0, "door"), ("door_RR", 60.0, "rear door"), ("mirror_R", 10.0, "mirror"),
    ] },
    Panels { id: "roof", zone: Some(4), crush: 0.16, work: 360.0, parts: &[] },
    Panels { id: "glass", zone: None, crush: 1.0, work: 0.0, parts: &[
        ("glass_windscreen", 120.0, ""), ("glass_rear", 45.0, ""), ("glass_door_L", 30.0, ""), ("glass_door_R", 30.0, ""),
        ("glass_door_RL", 30.0, ""), ("glass_door_RR", 30.0, ""), ("glass_quarter_L", 20.0, ""), ("glass_quarter_R", 20.0, ""),
    ] },
];

/// Something to repair.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub name: String,
    /// How badly it is broken, to 1.
    pub k: f64,
    pub state: String,
    pub effect: String,
    pub minutes: u32,
    pub weight: f64,
    /// The car does not drive without it.
    pub stops: bool,
}

struct Look<'a> {
    w: &'a Wreck,
    night: bool,
    rwd: bool,
}
impl Look<'_> {
    fn h(&self, part: &str) -> f64 {
        self.w.faults.h.get(part).copied().unwrap_or(0.0)
    }
    /// 0 whole, 1 hangs on, 2 gone; crazed or cracked glass counts as neither.
    fn part(&self, part: &str) -> u8 {
        match self.w.parts.get(part) {
            None => 0,
            Some(Mark::Is(n)) => *n,
            Some(Mark::Crack(_)) => 3,
        }
    }
    fn zone(&self, i: usize) -> f64 {
        self.w.zones.get(i).copied().unwrap_or(0.0)
    }

    /// Every job with its extent and seconds of work.
    fn list(&self, fixed: &[String]) -> Vec<(String, f64, f64)> {
        let f = &self.w.faults;
        let mut out = vec![];
        let mut add = |id: &str, k: f64, work: f64| {
            if k > 0.02 && !fixed.iter().any(|x| x == id) {
                out.push((id.to_string(), k.clamp(0.0, 1.0), crate::jsmath::round(work.max(30.0))));
            }
        };
        let l = |p: &str| self.h(p).clamp(0.0, 1.0);
        for (id, parts) in MACHINES {
            let (mut k, mut u) = (0.0f64, 0.0);
            for p in parts {
                if l(p) > 0.02 {
                    k = k.max(if *p == "fan" { l(p) * 0.5 } else { l(p) });
                    u += effort(p, l(p));
                }
            }
            if id == "engine" {
                let p = if f.dead == "smashed" || f.dead == "seized" { 1.0 } else { 0.0 };
                let p = f64::max(p, f.bearing).max(f.gasket * 0.9);
                if p > k {
                    (k, u) = (p, effort("engine", p));
                }
            }
            if id == "fuel_cell" && f.dead == "fuel" {
                (k, u) = (1.0, u.max(effort("fuel_cell", 0.3)));
            }
            add(id, k, u);
        }
        for (i, c) in WHEELS.iter().enumerate() {
            let (mut k, mut u) = (0.0f64, 0.0);
            for d in ["arm", "strut", "rod", "shaft", "brake"] {
                let v = l(&format!("{d}_{c}"));
                if v > 0.04 {
                    k = k.max(v);
                    u += effort(d, v);
                }
            }
            let v = f64::max(l(&format!("tyre_{c}")), if f.flat[i] != 0.0 { 0.6 } else { 0.0 });
            if v > 0.04 {
                k = k.max(v * 0.7);
                u += work("tyre");
            }
            if f.lost[i] != 0.0 {
                (k, u) = (1.0, 720.0);
            }
            add(&format!("corner_{c}"), k, u.min(720.0));
        }
        let (mut k, mut u) = (0.0f64, 0.0);
        for (p, _) in LAMPS {
            let off = self.part(p) != 0;
            if l(p).max(if off { 1.0 } else { 0.0 }) > 0.04 {
                let v = if off { 1.0 } else { l(p) };
                k = k.max(v);
                u += work(p) * (0.5 + 0.5 * v);
            }
        }
        if self.part("lamp_pod") != 0 {
            (k, u) = (1.0, u + 45.0);
        }
        add("lights", k, u);
        for b in &BODY {
            let z = b.zone.map_or(0.0, |z| self.zone(z));
            let mut p = 0.0;
            for (part, sec, _) in b.parts {
                match self.part(part) {
                    0 => {}
                    n => p += sec * if n == 1 { 0.5 } else { 1.0 },
                }
            }
            if b.id == "front" && self.part("bonnet") == 0 && (f.view > 0.1 || f.open > 0.1)
                || b.id == "rear" && self.part("wing_R") == 0 && f.wing > 0.1
            {
                p += 45.0;
            }
            let m = if z > 0.02 { (z / b.crush).clamp(0.0, 1.0) } else { 0.0 };
            add(b.id, m.max(f64::min(0.9, p / 150.0)), p + if m != 0.0 { b.work * (0.12 + 0.88 * m) } else { 0.0 });
        }
        out
    }

    /// The jobs without which the car stays where it is.
    fn stops(&self) -> Vec<String> {
        let f = &self.w.faults;
        let mut e: Vec<String> = vec![];
        if !f.dead.is_empty() {
            e.push(if f.dead == "fuel" { "fuel_cell" } else { "engine" }.into());
        } else if self.h("engine") >= 0.92 {
            e.push("engine".into());
        }
        if self.h("gearbox") >= 0.97 {
            e.push("gearbox".into());
        }
        let line = self.h("driveshaft") > 0.8 || self.h("diff_R") > 0.9;
        let idle = [0, 1, 2, 3].map(|i| f.lost[i] != 0.0 || self.h(&format!("shaft_{}", WHEELS[i])) > 0.85);
        let corner = |i: usize| format!("corner_{}", WHEELS[i]);
        if (self.rwd || idle[0] && idle[1]) && (line || idle[2] && idle[3]) {
            if line {
                e.push("driveline".into());
            }
            if idle[2] && idle[3] {
                e.extend([corner(2), corner(3)]);
            }
        }
        if f.lost.iter().filter(|l| **l != 0.0).count() > 1 {
            for i in 0..4 {
                if f.lost[i] != 0.0 && !e.contains(&corner(i)) {
                    e.push(corner(i));
                }
            }
        }
        e
    }

    /// What a side of the body looks like.
    fn panels(&self, id: &str) -> String {
        let b = BODY.iter().find(|b| b.id == id).unwrap();
        let z = self.zone(b.zone.unwrap());
        let named = |gone: bool| -> Vec<&str> {
            let all = b.parts.iter().filter(|p| !p.2.is_empty());
            all.filter(|p| if gone { self.part(p.0) == 2 } else { self.part(p.0) != 0 }).map(|p| p.2).take(2).collect()
        };
        let (gone, any) = (named(true), named(false));
        let (list, how) = if gone.is_empty() { (any, "loose") } else { (gone, "gone") };
        if !list.is_empty() {
            return format!("{} {how}", upper(&list.join(" and ")));
        }
        if z > 0.25 { "Crushed" } else if z > 0.06 { "Pushed in" } else { "Dented" }.into()
    }

    /// Name, state, effect and weight.
    fn words(&self, id: &str, s: f64) -> (String, String, String, f64) {
        let f = &self.w.faults;
        if let Some(c) = id.strip_prefix("corner_") {
            let i = WHEELS.iter().position(|w| *w == c).unwrap();
            let (state, effect, weight) = self.corner(i);
            let name = ["Front left wheel", "Front right wheel", "Rear left wheel", "Rear right wheel"][i];
            return (name.into(), state, effect.into(), weight);
        }
        let mut own = None;
        let looks = "Looks only";
        let (name, state, effect, weight): (_, &str, _, _) = match id {
            "radiator" => {
                if self.h("radiator") > 0.05 {
                    let state = if self.h("radiator") > 0.5 || f.coolant < 0.3 { "Holed" } else { "Leaking" };
                    ("Radiator", state, "Loses coolant, the engine will overheat", 40.0 + 45.0 * s)
                } else {
                    ("Radiator", "Fan broken", "Gets hot at low speed", 6.0)
                }
            }
            "engine" => {
                let (state, effect, w) = if f.dead == "seized" {
                    ("Seized", "Will not run", 100.0)
                } else if f.dead == "smashed" || self.h("engine") >= 0.92 {
                    ("Block broken", "Will not run", 100.0)
                } else if f.bearing > 0.3 {
                    ("Bearings worn", "Knocks, can stop at any moment", 55.0)
                } else if f.gasket > 0.15 && f.gasket > self.h("engine") {
                    ("Head gasket blown", "Misfires, down on power", 40.0)
                } else if s > 0.55 {
                    ("Sump cracked", "Loses oil, will not last the stage", 50.0)
                } else if s > 0.25 {
                    ("Oil leak", "Loses oil, down on power", 32.0)
                } else {
                    ("Mounts bent", "A little down on power", 3.0 + 12.0 * s)
                };
                ("Engine", state, effect, w)
            }
            "gearbox" => {
                let lost = f.gear.iter().skip(1).filter(|g| **g == 0).count();
                let (state, effect, w) = if s >= 0.97 {
                    ("Broken", "No drive", 100.0)
                } else if s > 0.8 {
                    ("Jammed", "Stuck in one gear", 60.0)
                } else if lost > 0 {
                    own = (lost > 1).then(|| format!("{lost} gears gone"));
                    ("One gear gone", "Skips the missing gears, shifts slowly", 30.0 + 10.0 * lost as f64)
                } else if s > 0.3 {
                    ("Case cracked", "Loses oil, gears will go", 24.0)
                } else {
                    ("Selector bent", "Shifts slowly", 4.0 + 10.0 * s)
                };
                ("Gearbox", state, effect, w)
            }
            "driveline" => {
                if s > 0.8 {
                    ("Drive shaft", "Broken", if self.rwd { "No drive" } else { "No drive to the rear wheels" }, 40.0)
                } else {
                    ("Drive shaft", "Bent", "Can break on the next stage", 14.0 * s)
                }
            }
            "fuel_cell" => {
                if f.dead == "fuel" || f.fuel < 0.1 {
                    ("Fuel tank", "Empty, leaking", "The engine gets no fuel", 100.0)
                } else if s > 0.3 {
                    ("Fuel tank", "Leaking", "Can run dry on the stage", 55.0)
                } else {
                    ("Fuel tank", "Dented", "Holds for now", 5.0)
                }
            }
            "steering" => {
                if s > 0.5 {
                    ("Steering", "Rack bent", "Turns less and slowly, pulls to one side", 45.0)
                } else {
                    ("Steering", "Off centre", "Pulls to one side", 10.0 + 30.0 * s)
                }
            }
            "battery" => {
                if s >= 0.85 {
                    ("Battery", "Broken", "Has to be pushed if it stalls", 34.0)
                } else {
                    ("Battery", "Loose", if s > 0.5 { "Misfires" } else { "Holds for now" }, 12.0 * s)
                }
            }
            "intercooler" => {
                if s > 0.5 {
                    ("Intercooler", "Split", "Boost escapes, much less power", 26.0 * s)
                } else {
                    ("Intercooler", "Leaking", "Down on power", 26.0 * s)
                }
            }
            "airbox" => ("Air box", "Crushed", "Less air, less power", 18.0 * s),
            "exhaust" => ("Exhaust", if s > 0.5 { "Broken" } else { "Squashed" }, "A little down on power", 8.0 * s),
            "lights" => {
                let n: Vec<&str> = LAMPS.iter().filter(|(p, _)| self.h(p) > 0.04 || self.part(p) != 0).map(|l| l.1).collect();
                own = match n.len() {
                    0 => None,
                    1 => Some(format!("{} broken", n[0])),
                    n => Some(format!("{n} broken")),
                };
                let (effect, w) = if self.night { ("The next stage is run at night", 40.0) } else { ("Not needed by day", 2.0) };
                ("Lamps", "Lamp pod loose", effect, w * s)
            }
            "front" => {
                own = Some(self.panels(id));
                let (effect, w) = if f.view > 0.1 {
                    ("The bonnet blocks the view", 50.0)
                } else if self.zone(0) > 0.2 {
                    ("Less air to the radiator, more drag", 12.0)
                } else {
                    ("A little slower on the straights", 4.0 * s)
                };
                ("Front end", "", effect, w)
            }
            "rear" => {
                own = Some(self.panels(id));
                let light = f.wing > 0.1 || self.part("wing_R") != 0;
                let (effect, w) = if light { ("Light at the back at speed", 10.0) } else { (looks, 2.0 * s) };
                ("Rear end", "", effect, w)
            }
            "side_L" | "side_R" => {
                own = Some(self.panels(id));
                (if id == "side_L" { "Left side" } else { "Right side" }, "", looks, 1.5 * s)
            }
            "roof" => ("Roof", if self.zone(4) > 0.08 { "Pushed in" } else { "Dented" }, looks, 1.5 * s),
            _ => match self.part("glass_windscreen") {
                0 => ("Glass", "Windows broken", looks, 1.0),
                2 => ("Glass", "Windscreen gone", "Wind and stones in the car", 16.0),
                _ => ("Glass", "Windscreen cracked", "Hard to see ahead", 16.0),
            },
        };
        (name.into(), own.unwrap_or_else(|| state.into()), effect.into(), weight)
    }

    fn corner(&self, i: usize) -> (String, &'static str, f64) {
        let f = &self.w.faults;
        if f.lost[i] != 0.0 {
            return ("Wheel torn off".into(), "Hardly drives, hardly steers", 98.0);
        }
        let [arm, strut, rod, shaft, brake] = ["arm", "strut", "rod", "shaft", "brake"].map(|g| self.h(&format!("{g}_{}", WHEELS[i])));
        let flat = f.flat[i] != 0.0;
        let c: Vec<&str> = [
            (rod > 0.85, "track rod broken"),
            (brake > 0.7, "brake line cut"),
            (flat, "tyre flat"),
            (shaft > 0.85, "drive shaft broken"),
            (arm > 0.3, "arm bent"),
            (strut > 0.6, "damper broken"),
            (strut > 0.12 && strut <= 0.6, "damper leaking"),
            (rod > 0.15 && rod <= 0.85, "track rod bent"),
            (brake > 0.2 && brake <= 0.7, "brake disc bent"),
            (shaft > 0.3 && shaft <= 0.85, "drive shaft bent"),
        ]
        .iter()
        .filter(|x| x.0)
        .map(|x| x.1)
        .collect();
        let (effect, weight) = if rod > 0.85 {
            ("The wheel steers itself", 70.0)
        } else if brake > 0.7 {
            ("No brake here, brake fluid leaks", 60.0)
        } else if flat {
            ("Little grip, pulls to one side", 58.0)
        } else if shaft > 0.85 {
            ("No drive to this wheel", 38.0)
        } else if arm > 0.3 {
            ("Out of line, wears the tyre", 14.0 + 40.0 * arm)
        } else if strut > 0.3 {
            ("The wheel bounces, less grip", 12.0 + 24.0 * strut)
        } else {
            ("Not quite straight", 2.0 + 10.0 * arm.max(strut).max(rod).max(shaft).max(brake))
        };
        let two = c.iter().take(2).copied().collect::<Vec<_>>().join(", ");
        let state = if c.is_empty() { "Knocked".into() } else { upper(if two.len() < 25 { &two } else { c[0] }) };
        (state, effect, weight)
    }
}
fn upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// What there is to repair, the most important first.
pub fn jobs(w: Option<&Wreck>, fixed: &[String], night: bool, rwd: bool) -> Vec<Job> {
    let Some(w) = w else { return vec![] };
    let l = Look { w, night, rwd };
    let stops = l.stops();
    let mut out: Vec<Job> = l
        .list(fixed)
        .into_iter()
        .map(|(id, k, work)| {
            let (name, state, effect, weight) = l.words(&id, k);
            let stop = weight >= 95.0 || stops.contains(&id);
            let minutes = crate::jsmath::round(work / 60.0).max(1.0) as u32;
            Job { id, name, k, state, effect, minutes, weight: if stop { 100.0 } else { weight }, stops: stop }
        })
        .collect();
    out.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    out
}

/// What a choice of repairs costs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bill {
    pub used: u32,
    pub left: u32,
    pub late: u32,
    /// Seconds.
    pub penalty: u32,
    pub allowed: bool,
    /// The car would still not drive.
    pub stops: bool,
}
pub fn bill(jobs: &[Job], chosen: &[String]) -> Bill {
    let used = jobs.iter().filter(|j| chosen.contains(&j.id)).map(|j| j.minutes).sum::<u32>();
    let late = used.saturating_sub(BUDGET);
    Bill {
        used,
        left: BUDGET.saturating_sub(used),
        late,
        penalty: late * LATE_PER_MINUTE,
        allowed: late <= MAX_LATE,
        stops: jobs.iter().any(|j| j.stops && !chosen.contains(&j.id)),
    }
}
/// The repairs worth most for the time they take.
pub fn best(jobs: &[Job]) -> Vec<String> {
    let mut e: Vec<(f64, Vec<String>)> = vec![(0.0, vec![]); (BUDGET + MAX_LATE + 1) as usize];
    for j in jobs {
        let worth = if j.stops { 1000.0 } else { j.weight };
        for a in (j.minutes as usize..e.len()).rev() {
            let from = &e[a - j.minutes as usize];
            if from.0 + worth > e[a].0 + 1e-9 {
                let mut ids = from.1.clone();
                ids.push(j.id.clone());
                e[a] = (from.0 + worth, ids);
            }
        }
    }
    let (mut at, mut top) = (0, 0.0);
    for (i, r) in e.iter().enumerate() {
        let v = r.0 - i.saturating_sub(BUDGET as usize) as f64 * 12.0;
        if v > top + 1e-9 {
            (at, top) = (i, v);
        }
    }
    e.swap_remove(at).1
}

/// Steps of −4 to 4 from the standard car.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    pub ride: i8,
    pub gearing: i8,
    pub diff: i8,
    pub brake: i8,
}
pub struct Slider {
    pub id: &'static str,
    pub name: &'static str,
    pub low: &'static str,
    pub high: &'static str,
    pub about: &'static str,
}
pub const SLIDERS: [Slider; 4] = [
    Slider { id: "ride", name: "Ride height", low: "Low", high: "High", about: "High clears ruts and rocks. Low leans less in corners but hits the ground over crests." },
    Slider { id: "gearing", name: "Gearing", low: "Short", high: "Long", about: "Short pulls harder out of corners. Long gives more top speed on fast roads." },
    Slider { id: "diff", name: "Differential lock", low: "Free", high: "Locked", about: "More lock drives out of loose corners but pushes wide on the way in. Less turns in easily and spins a wheel." },
    Slider { id: "brake", name: "Brake balance", low: "Rear", high: "Front", about: "Rearwards helps the car rotate when you brake into a corner. Forwards is steadier in a straight line." },
];
impl Tune {
    fn slot(&mut self, i: usize) -> &mut i8 {
        [&mut self.ride, &mut self.gearing, &mut self.diff, &mut self.brake].into_iter().nth(i).unwrap()
    }
    pub fn get(mut self, i: usize) -> i8 {
        *self.slot(i)
    }
    /// False at the end of the way.
    pub fn step(&mut self, i: usize, by: i32) -> bool {
        let v = self.slot(i);
        let new = (*v as i32 + by).clamp(-4, 4) as i8;
        std::mem::replace(v, new) != new
    }
    pub fn show(self, i: usize) -> String {
        let v = self.get(i) as i32;
        if v == 0 {
            return "Standard".into();
        }
        let signed = |k: i32, unit| format!("{}{}{unit}", if v > 0 { '+' } else { '−' }, v.abs() * k);
        match i {
            0 => signed(5, " mm"),
            1 => signed(2, " %"),
            2 => signed(20, " %"),
            _ => format!("{} % to the {}", v.abs() as f64 * 1.5, if v > 0 { "front" } else { "rear" }),
        }
    }
    pub fn setup(self) -> vehicle::Setup {
        vehicle::Setup {
            ride_height: self.ride as f64 * 0.005,
            final_drive: 1.0 - self.gearing as f64 * 0.02,
            diff_lock: 0.5 + self.diff as f64 * 0.125,
            brake_front: 0.62 + self.brake as f64 * 0.015,
        }
    }
}
