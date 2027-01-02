//! What the driver sees over the road: time, notes, speed and gear.
use crate::net::party::Mate;
use crate::pacenote::{read, sign, Card, Kind};
use crate::race::{Event, Fault, Phase, Race};
use crate::render::ui::{style, Align, Color, Ui, GREEN, INK, PAPER, RED, WHITE, YELLOW};
use crate::stage::Stage;
use crate::vehicle::faults::{self, Dead};
use crate::vehicle::Vehicle;
use Align::*;

const PANEL: Color = Color(0x101518, 0.93);
const LINE: Color = Color(0xf2f4f1, 0.95);
const DIM: Color = Color(0xc6cecb, 1.0);
const CARD: Color = Color(0xfbfcfa, 1.0);

// Drawings of the warning lamps, 100 by 100.
const OIL: &str = r##"<path d="M8 40l14 6 12 24h32l22-32-20 8-10-8H34l-12 8M46 38V27M36 27h20" fill="none" stroke="currentColor" stroke-width="7" stroke-linejoin="round" stroke-linecap="round"/><path d="M90 52q8 12 0 17-8-5 0-17z" fill="currentColor"/>"##;
const TEMP: &str = r##"<path d="M46 12v38M46 16h18M46 31h18M8 78q10-10 21 0t21 0 21 0 21 0" fill="none" stroke="currentColor" stroke-width="8" stroke-linecap="round"/><circle cx="46" cy="56" r="11" fill="currentColor"/>"##;
const GEARBOX: &str = r##"<path d="M22 24v52M50 24v52M78 24v26H22" fill="none" stroke="currentColor" stroke-width="7"/><circle cx="22" cy="18" r="8" fill="currentColor"/><circle cx="50" cy="18" r="8" fill="currentColor"/><circle cx="78" cy="18" r="8" fill="currentColor"/><circle cx="22" cy="82" r="8" fill="currentColor"/><circle cx="50" cy="82" r="8" fill="currentColor"/>"##;
const BRAKES: &str = r##"<circle cx="50" cy="50" r="27" fill="none" stroke="currentColor" stroke-width="7"/><path d="M50 35v18M50 63v2M17 21a42 42 0 0 0 0 58M83 21a42 42 0 0 1 0 58" fill="none" stroke="currentColor" stroke-width="8" stroke-linecap="round"/>"##;
const FLAT: &str = r##"<path d="M27 12Q6 48 28 74h44Q94 48 73 12M50 24v26M50 61v2M30 76v11M43 76v11M57 76v11M70 76v11" fill="none" stroke="currentColor" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/>"##;
const PUMP: &str = r##"<path d="M18 88V18q0-6 6-6h22q6 0 6 6v70M10 88h50M28 26h14v16H28zM52 50h10v18a9 9 0 0 0 18 0V38L66 24" fill="none" stroke="currentColor" stroke-width="7" stroke-linejoin="round" stroke-linecap="round"/>"##;
const BATTERY: &str = r##"<path d="M8 32h84v48H8zM20 32V20h16v12M64 32V20h16v12M20 56h18M62 56h18M71 47v18" fill="none" stroke="currentColor" stroke-width="7" stroke-linejoin="round" stroke-linecap="round"/>"##;
/// The car from above, 110 by 200.
const PLAN: &str = r##"<g fill="none" stroke="currentColor" stroke-width="4.500" stroke-linejoin="round" stroke-linecap="round"><path d="M22 30Q22 12 38 9Q55 6 72 9Q88 12 88 30V168Q88 184 76 188Q55 193 34 188Q22 184 22 168Z"/><path d="M31 76Q55 64 79 76L73 96H37ZM37 146H73L78 164Q55 172 32 164ZM37 96V146M73 96V146"/><path d="M26 197H84"/></g>"##;
const CORNERS: [&str; 4] = ["Front left", "Front right", "Rear left", "Rear right"];

/// 1:02.3
pub fn clock(s: f64) -> String {
    let n = (s.max(0.0) * 10.0 + 1e-4).floor() as u64;
    let (t, s) = (n % 10, n / 10);
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}.{t}") } else { format!("{m}:{s:02}.{t}") }
}
/// +3.4 or −3.4
pub fn gap(s: f64) -> String {
    let r = (s * 10.0).round() / 10.0;
    let sign = if r < 0.0 { "−" } else { "+" };
    if r.abs() < 60.0 { format!("{sign}{:.1}", r.abs()) } else { format!("{sign}{}", clock(r.abs() + 1e-6)) }
}

/// 1st, 2nd, 3rd, 11th
pub fn nth(n: usize) -> String {
    let end = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// A note to show, and how far ahead it is.
pub struct Ahead {
    pub id: usize,
    pub tokens: Vec<&'static str>,
    pub dist: f64,
}

pub struct Scene<'a> {
    pub stage: &'a Stage,
    pub race: &'a Race,
    pub v: &'a Vehicle,
    pub s: f64,
    pub notes: Vec<Ahead>,
    pub subtitle: String,
    pub lamps: bool,
    /// The car will not go on.
    pub parked: bool,
    /// "SS3" and "Kaarnajoki 2".
    pub label: &'a str,
    pub title: &'a str,
    /// Whose time it is measured against: name and the gap now.
    pub versus: Option<(&'a str, Option<f64>)>,
    /// Station of the fastest rival after the same time.
    pub rival: Option<f64>,
    /// Station of the ghost, your own best drive.
    pub ghost: Option<f64>,
    /// Other players on the stage.
    pub mates: &'a [Mate],
    /// Seconds to our start, if others start before.
    pub wait: Option<f64>,
    /// What the handbrake is called on what the driver holds.
    pub hand: &'a str,
    /// Half a window. The way along the road is shown between the two: see `between`.
    pub half: bool,
}
/// Names over the cars of the others: where on the page, name and colour, how clear.
pub fn names(ui: &mut Ui, list: &[([f32; 2], &str, u32, f32)]) {
    let s = style(21.0, 700.0);
    for ([x, y], name, colour, a) in list {
        let w = ui.width(name, &s) + 44.0;
        ui.fill([x - w / 2.0, y - 34.0, w, 34.0], 8.0, Color(0x101518, 0.72 * a));
        ui.fill([x - w / 2.0 + 11.0, y - 23.0, 12.0, 12.0], 6.0, Color(*colour, *a));
        ui.text(name, x - w / 2.0 + 31.0, y - 34.0, 33.0, s, Left, PAPER.fade(*a));
    }
}

struct Shown {
    id: usize,
    card: Card,
    /// Place in the row: 0 is next; it slides there.
    at: f32,
    to: f32,
    alpha: f32,
}
struct Banner {
    text: String,
    color: Color,
    ink: Color,
    until: f64,
    from: f64,
}

#[derive(Default)]
pub struct Hud {
    time: f64,
    cards: Vec<Shown>,
    banner: Option<Banner>,
    /// Name, time, gap, when it was, whether it is the finish, and the place.
    split: Option<(String, String, Option<f64>, f64, bool, Option<usize>)>,
    marks: [Option<bool>; 3],
    go: f64,
    /// Seconds from the start until the car was let go, whether that was punished, and until when it is shown.
    reaction: Option<(f64, bool, f64)>,
    hot: bool,
    /// State of each wheel: 1 worn, 2 worn out, 3 rubbing, 4 flat, 5 gone.
    wheels: Option<[u8; 4]>,
    pub mph: bool,
}

fn panel(ui: &mut Ui, r: [f32; 4]) {
    ui.fill(r, 12.0, PANEL);
    ui.framed([r[0] + 5.0, r[1] + 5.0, r[2] - 10.0, r[3] - 10.0], 8.0, Color(0, 0.0), 2.5, Color(0xf2f4f1, 0.9));
}
/// A coloured box with a light line and a dark one round it.
fn plate(ui: &mut Ui, r: [f32; 4], radius: f32, c: Color) {
    ui.fill([r[0] - 3.0, r[1] - 3.0, r[2] + 6.0, r[3] + 6.0], radius + 3.0, PANEL);
    ui.framed(r, radius, c, 3.0, LINE);
}

/// What is left of the stage, and in which unit.
fn to_go(st: &Stage, s: f64) -> [String; 2] {
    let left = (st.finish_s as f64 - s.max(st.start_s as f64)).max(0.0);
    if left >= 1000.0 {
        [format!("{:.1}", left / 1000.0), "km".into()]
    } else {
        [format!("{:.0}", (left / 10.0).round() * 10.0), "m".into()]
    }
}
/// The finish on the line of the road, around this point.
fn flag(ui: &mut Ui, x: f32, y: f32, size: f32) {
    let (x, y, k) = (x - size / 2.0, y - size / 2.0, size / 4.0);
    ui.fill([x - 3.0, y - 3.0, size + 6.0, size + 6.0], 8.0, Color(0x101518, 1.0));
    ui.fill([x, y, size, size], 5.0, WHITE);
    for i in 0..8 {
        let (a, b) = (i % 4, i / 4);
        let row = b * 2 + (a + 1) % 2;
        ui.fill([x + a as f32 * k, y + row as f32 * k, k, k], 0.0, INK);
    }
}
/// Where a pointer points.
#[derive(Clone, Copy)]
enum Way {
    Up,
    Down,
    Left,
    Right,
}
/// Shows a place on the line of the road. `c` may let some of what is behind through.
fn pointer(ui: &mut Ui, [x, y]: [f32; 2], size: f32, way: Way, c: Color) {
    let d = match way {
        Way::Down => "M2 3h20L12 21z",
        Way::Up => "M2 21h20L12 3z",
        Way::Right => "M3 2v20L21 12z",
        Way::Left => "M21 2v20L3 12z",
    };
    let edge = format!(r#"<path d="{d}" fill="currentColor" stroke="currentColor" stroke-width="5" stroke-linejoin="round"/>"#);
    let (r, view) = ([x - size / 2.0, y - size / 2.0, size, size], [-2.0, -2.0, 28.0, 28.0]);
    ui.icon(&edge, view, r, Color(0x101518, c.1));
    ui.icon(&format!(r#"<path d="{d}" fill="currentColor"/>"#), view, r, c);
}
/// The way along the road for two players, on the line between their halves of the page: each points at it from
/// their own side. `beside`: the halves are side by side, and the line goes up. `who`: their colours and where
/// they are; `first`: who was faster to each split, once both have been there.
pub fn between(ui: &mut Ui, page: [f32; 2], beside: bool, stage: &Stage, race: &Race, who: [(u32, f64); 2], first: [Option<usize>; 3]) {
    const THICK: f32 = 40.0;
    // Room for what each has left: the first player's at the left or upper end.
    let end = if beside { 76.0 } else { 118.0 };
    let (long, mid) = if beside { (page[1], page[0] / 2.0) } else { (page[0], page[1] / 2.0) };
    let all = (long * 0.64).min(1300.0);
    let from = (long - all) / 2.0;
    // A place along the bar and across it.
    let at = |a: f32, b: f32| if beside { [mid + b, a] } else { [a, mid + b] };
    let area = |a: f32, b: f32, la: f32, lb: f32| {
        let [x, y] = at(a, b);
        if beside { [x, y, lb, la] } else { [x, y, la, lb] }
    };
    ui.fill(area(from, -THICK / 2.0, all, THICK), 12.0, Color(0x101518, 1.0));
    let (a, len) = (from + end + 8.0, all - 2.0 * end - 16.0);
    let along = |s: f64| {
        let p = race.progress(s) as f32;
        a + len * if beside { 1.0 - p } else { p }
    };
    ui.fill(area(a, -3.0, len, 6.0), 3.0, Color(0x6d7774, 1.0));
    for (i, (colour, s)) in who.iter().enumerate() {
        // Each side of the line fills up with the colour of whoever drives there.
        let (p, zero) = (along(*s), along(stage.start_s as f64));
        ui.fill(area(p.min(zero), i as f32 * 3.0 - 3.0, (p - zero).abs(), 3.0), 0.0, Color(*colour, 1.0));
    }
    let [x, y] = at(along(stage.finish_s as f64), 0.0);
    flag(ui, x, y, 24.0);
    for (i, s) in stage.splits.iter().enumerate() {
        let [x, y] = at(along(*s as f64), 0.0);
        let c = first[i].map_or(Color(0xe7ebe8, 1.0), |k| Color(who[k].0, 1.0));
        ui.fill([x - 13.0, y - 13.0, 26.0, 26.0], 7.0, Color(0x101518, 1.0));
        ui.fill([x - 11.0, y - 11.0, 22.0, 22.0], 5.0, c);
        ui.text(&(i + 1).to_string(), x, y - 11.0, 22.0, style(18.0, 850.0), Center, INK);
    }
    for (i, (colour, s)) in who.iter().enumerate() {
        let way = [[Way::Down, Way::Up], [Way::Right, Way::Left]][beside as usize][i];
        let [x, y] = at(along(*s), if i == 0 { -9.5 } else { 9.5 });
        pointer(ui, [x, y], 21.0, way, Color(*colour, 1.0));
        let (n, unit) = (to_go(stage, *s), style(20.0, 750.0));
        let m = if i == 0 { from + end / 2.0 } else { from + all - end / 2.0 };
        let [x, y] = at(m, 0.0);
        let c = Color(*colour, 1.0);
        if beside {
            ui.text(&n[0], x, y - 25.0, 26.0, unit, Center, c);
            ui.text(&n[1], x, y - 2.0, 24.0, style(18.0, 650.0), Center, c);
        } else {
            ui.text(&n.join(" "), x, y - 16.0, 32.0, style(22.0, 750.0), Center, c);
        }
    }
}

impl Hud {
    pub fn new(mph: bool) -> Hud {
        Hud { go: -9.0, mph, ..Hud::default() }
    }

    /// Lets time pass without drawing.
    pub fn tick(&mut self, dt: f64) {
        self.time += dt;
    }

    /// The car was let go this long after the start, or before it.
    pub fn reaction(&mut self, t: f64, fined: bool) {
        self.reaction = Some((t, fined, self.time + 3.5));
    }

    /// `best`: the times to beat; `place`: yours among the rivals at this line.
    pub fn event(&mut self, e: &Event, best: Option<&[f64; 4]>, place: Option<usize>) {
        let time = self.time;
        let mut say = |text: String, color, ink, len| {
            self.banner = Some(Banner { text, color, ink, from: time, until: time + len });
        };
        match e {
            Event::Go => self.go = time,
            Event::Penalty(f, sec) => {
                let why = match f {
                    Fault::Cut => "Cutting the corner",
                    Fault::Reset => "Back to the road",
                    Fault::FalseStart => "False start",
                    Fault::MissedControl => "Missed control",
                    Fault::MissedFinish => "Missed finish",
                    Fault::Shortcut => "Shortcut",
                };
                say(format!("+{sec} s   {why}"), RED, WHITE, 2.6);
            }
            Event::Retired => say("Retired".into(), RED, WHITE, 6.0),
            Event::Split { index, time: t, .. } => {
                let d = best.map(|b| ((t - b[*index]) * 10.0).round() / 10.0);
                self.marks[*index] = d.map(|d| d <= 0.0);
                self.split = Some((format!("Split {}", index + 1), clock(*t), d, time, false, place));
            }
            Event::Finish { time: t, .. } => {
                let d = best.map(|b| ((t - b[3]) * 10.0).round() / 10.0);
                self.split = Some(("Finish".into(), clock(*t), d, time, true, place));
            }
            _ => {}
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2], c: &Scene, dt: f64) {
        self.time += dt;
        let [w, h] = page;
        // On very wide windows everything stays near the middle.
        let l = f32::max(0.0, w / 2.0 - 1080.0);
        let r = w - l;
        self.clock(ui, l + 48.0, 44.0, c);
        if !c.half {
            self.strip(ui, l + 48.0, 408.0, h - 292.0 - 408.0, c);
        }
        self.notes(ui, w / 2.0, 40.0, c, dt as f32);
        self.middle(ui, w / 2.0, 396.0, c);
        if !c.subtitle.is_empty() {
            let s = style(32.0, 600.0);
            let tw = ui.width(&c.subtitle, &s) + 48.0;
            ui.fill([(w - tw) / 2.0, h - 126.0, tw, 62.0], 8.0, Color(0x101518, 0.9));
            ui.text(&c.subtitle, w / 2.0, h - 116.0, 40.0, s, Center, PAPER);
        }
        if c.parked {
            // Not under what is between two halves.
            let h = if c.half { h - 30.0 } else { h };
            let s = style(23.0, 550.0);
            let t = "You can abandon the stage from the pause menu";
            let (kw, tw) = (52.0, ui.width(t, &s));
            let x = (w - tw - kw - 44.0) / 2.0;
            ui.fill([x, h - 54.0, tw + kw + 44.0, 44.0], 8.0, Color(0x101518, 0.78));
            ui.framed([x + 12.0, h - 48.0, kw, 32.0], 5.0, Color(0, 0.0), 2.5, PAPER);
            ui.text("Esc", x + 12.0 + kw / 2.0, h - 48.0, 31.0, style(20.0, 700.0).wide(88.0), Center, PAPER);
            ui.text(t, x + kw + 24.0, h - 54.0, 43.0, s, Left, PAPER);
        }
        self.dash(ui, r - 48.0, h - 44.0, c);
        self.warnings(ui, r - 48.0, h - 44.0 - 256.0 - 17.0, c);
        self.state(ui, l + 48.0, h - 44.0, c);
    }

    /// What is wrong with the car, over the dials: 1 yellow, 2 red, 3 flashing.
    fn warnings(&mut self, ui: &mut Ui, right: f32, bottom: f32, c: &Scene) {
        let (v, f, k) = (c.v, &c.v.damage().faults, &c.v.effects);
        let (dead, stalled) = (f.dead.is_some(), f.stall_t > 0.0);
        let worst = if dead { 2 } else { 3 };
        let any = |t: &dyn Fn(usize) -> bool| (0..4).any(t);
        self.hot = f.temp > if self.hot { 100.0 } else { 105.0 };
        let flat = f.h[faults::BATTERY];
        let gears = f.h[faults::GEARBOX];
        let level = |l: &[(bool, u8)]| l.iter().find(|x| x.0).map_or(0, |x| x.1);
        let hot = self.hot || f.coolant < 0.3;
        let lamps = [
            (OIL, level(&[(f.oil < 0.35 || f.bearing > 0.45, worst), (dead || stalled, 2), (f.oil < 0.65, 1)])),
            (TEMP, level(&[(!hot, 0), (f.temp > 116.0, worst), (f.temp > 108.0, 2), (true, 1)])),
            (GEARBOX, level(&[(k.stuck || gears >= 0.97, 2), (gears > 0.3, 1)])),
            (BRAKES, level(&[(k.fluid < 0.55, 2), (k.fluid < 0.85 || any(&|i| f.h[faults::at(faults::BRAKE, i)] > 0.7), 1)])),
            (FLAT, level(&[(k.n_lost > 0, 2), (any(&|i| v.wheels[i].punctured || k.rub[i] > 0.02), 1)])),
            (PUMP, level(&[(f.dead == Some(Dead::Fuel), 2), (f.fuel < 0.12, worst), (f.fuel < 0.4, 1)])),
            (BATTERY, level(&[(stalled && flat >= 0.85, 3), (stalled || dead || flat >= 0.85, 2), (flat > 0.5, 1)])),
        ];
        let blink = self.time % 0.8 >= 0.4;
        let mut x = right - 60.0;
        for (svg, l) in lamps.into_iter().filter(|x| x.1 > 0) {
            let (bg, fg) = match l {
                1 => (YELLOW, INK),
                3 if blink => (INK, Color(0xff5a4e, 1.0)),
                _ => (RED, WHITE),
            };
            plate(ui, [x, bottom - 60.0, 60.0, 60.0], 10.0, bg);
            ui.icon(svg, [0.0, 0.0, 100.0, 100.0], [x + 10.0, bottom - 50.0, 40.0, 40.0], fg);
            x -= 69.0;
        }
    }

    /// The car from above with what is wrong with its wheels.
    fn state(&mut self, ui: &mut Ui, x: f32, bottom: f32, c: &Scene) {
        let (v, k) = (c.v, &c.v.effects);
        let now: [u8; 4] = std::array::from_fn(|i| match v.wear[i] {
            _ if k.lost[i] => 5,
            _ if v.wheels[i].punctured => 4,
            _ if k.rub[i] > 0.02 => 3,
            w if w > 0.85 => 2,
            w if w > 0.6 => 1,
            _ => 0,
        });
        if let Some(old) = self.wheels {
            let new = (0..4).filter(|i| now[*i] > 2 && now[*i] > old[*i]).max_by_key(|i| (now[*i], *i));
            if let Some(i) = new {
                let side = if i < 2 { "Steering is weaker" } else { "The back slides more" };
                let text = match now[i] {
                    5 => format!("{} wheel gone", CORNERS[i]),
                    4 => format!("{} tyre flat   {side}", CORNERS[i]),
                    _ => format!("{} tyre rubbing   It wears through at speed", CORNERS[i]),
                };
                self.banner = Some(Banner { text, color: YELLOW, ink: INK, from: self.time, until: self.time + 4.5 });
            }
        }
        self.wheels = Some(now);
        const BAD: Color = Color(0xff8d84, 1.0);
        let mut list: Vec<(&str, &str, Color)> = vec![];
        for i in 0..4 {
            match now[i] {
                3 => list.push((CORNERS[i], "Rubbing", YELLOW)),
                4 => list.push((CORNERS[i], "Flat", BAD)),
                5 => list.push((CORNERS[i], "Gone", BAD)),
                _ => {}
            }
        }
        let worn = now.iter().filter(|w| **w < 3).max().copied().unwrap_or(0);
        if worn > 0 && list.len() < 4 {
            list.push(("Tyres", "Worn", if worn > 1 { BAD } else { YELLOW }));
        }
        if list.is_empty() {
            return;
        }
        let (name, val) = (style(24.0, 600.0), style(24.0, 700.0));
        let room = list.iter().map(|l| ui.width(l.0, &name) + 20.0 + ui.width(l.1, &val)).fold(196.0, f32::max);
        let y = bottom - 222.0;
        panel(ui, [x, y, 169.0 + room, 222.0]);
        let r = [x + 20.0, y + 19.0, 101.0, 184.0];
        ui.icon(PLAN, [0.0, 0.0, 110.0, 200.0], r, Color(0xcfd6d3, 1.0));
        for (i, w) in now.iter().enumerate() {
            let (wx, wy) = ([5, 91][i % 2], [30, 138][i / 2]);
            let rect = format!(r#"<rect x="{wx}" y="{wy}" width="14" height="34" rx="3" "#);
            let (style, c) = match w {
                0 => (r#"fill="currentColor"/>"#, Color(0xcfd6d3, 1.0)),
                1 | 3 => (r#"fill="currentColor"/>"#, YELLOW),
                2 | 4 => (r#"fill="currentColor"/>"#, Color(0xff5a4e, 1.0)),
                _ => (r#"fill="none" stroke="currentColor" stroke-width="3" stroke-dasharray="6 5"/>"#, Color(0xff5a4e, 1.0)),
            };
            ui.icon(&(rect + style), [0.0, 0.0, 110.0, 200.0], r, c);
        }
        let mut at = y + 111.0 - list.len() as f32 * 18.0;
        for (a, b, c) in list {
            ui.text(a, x + 143.0, at, 36.0, name, Left, PAPER);
            ui.text(b, x + 143.0 + room, at, 36.0, val, Right, c);
            at += 36.0;
        }
    }

    fn clock(&mut self, ui: &mut Ui, x: f32, y: f32, c: &Scene) {
        let on = !matches!(c.race.phase, Phase::Arrive | Phase::Countdown);
        let line = c.race.penalty > 0.0 || c.versus.is_some();
        let h = if line { 187.0 } else { 152.0 };
        panel(ui, [x, y, 400.0, h]);
        let kind = match c.stage.kind() { crate::stage::Kind::Gravel => "Gravel", crate::stage::Kind::Snow => "Snow", crate::stage::Kind::Tarmac => "Asphalt" };
        ui.text(if c.label.is_empty() { kind } else { c.label }, x + 24.0, y + 17.0, 29.0, style(23.0, 700.0), Left, PAPER);
        ui.text(c.title, x + 376.0, y + 17.0, 29.0, style(23.0, 600.0).wide(88.0), Right, DIM);
        let t = if on { c.race.finish.unwrap_or(c.race.clock + c.race.penalty) } else { 0.0 };
        ui.text(&clock(t), x + 20.0, y + 53.0, 84.0, style(85.0, 780.0).wide(106.0).space(-0.035), Left, PAPER);
        let small = style(23.0, 600.0).wide(88.0);
        let gap_now = c.versus.and_then(|v| v.1).filter(|_| on);
        if let (Some((name, _)), Some(d)) = (c.versus, gap_now) {
            ui.text(name, x + 24.0, y + 142.0, 30.0, small, Left, PAPER);
            let d = (d * 10.0).round() / 10.0;
            let c = if d < 0.0 { Color(0x58d794, 1.0) } else if d > 0.0 { Color(0xff8d84, 1.0) } else { PAPER };
            ui.text(&gap(d), x + 376.0, y + 142.0, 30.0, style(25.0, 800.0), Right, c);
        } else if c.race.penalty > 0.0 {
            ui.text("Penalties", x + 24.0, y + 142.0, 30.0, small, Left, PAPER);
            let p = c.race.penalty;
            let p = format!("{}:{:02}", (p / 60.0) as u32, (p % 60.0).round() as u32);
            ui.text(&p, x + 376.0, y + 142.0, 30.0, style(25.0, 800.0), Right, Color(0xff8d84, 1.0));
        } else if let Some((name, _)) = c.versus {
            ui.text(name, x + 24.0, y + 142.0, 30.0, small, Left, PAPER);
        }
        let Some((name, time, diff, from, last, place)) = &self.split else { return };
        let age = (self.time - from) as f32;
        if age > 5.2 && !last {
            self.split = None;
            return;
        }
        let open = (age / 0.34).min(1.0);
        let old = ui.shift;
        ui.shift[3] = open;
        ui.shift[1] = (1.0 - open) * -20.0;
        let y = y + h + 12.0;
        let color = match diff {
            None => INK,
            Some(d) if *d <= 0.0 => GREEN,
            _ => RED,
        };
        plate(ui, [x, y, 400.0, 138.0], 12.0, color);
        ui.text(name, x + 25.0, y + 16.0, 31.0, style(24.0, 650.0), Left, WHITE);
        if diff.is_some() {
            let t = place.map_or(time.clone(), |p| format!("{time}   {}", nth(p)));
            ui.text(&t, x + 375.0, y + 16.0, 31.0, style(25.0, 700.0), Right, WHITE);
        }
        let big = diff.map_or(time.clone(), gap);
        ui.text(&big, x + 25.0, y + 49.0, 74.0, style(74.0, 820.0).wide(106.0).space(-0.03), Left, WHITE);
        ui.shift = old;
    }

    fn strip(&mut self, ui: &mut Ui, x: f32, y: f32, h: f32, c: &Scene) {
        panel(ui, [x, y, 64.0, h]);
        let (top, len) = (y + 36.0, h - 62.0);
        let at = |p: f64| top + len * (1.0 - p as f32);
        let dark = Color(0x101518, 1.0);
        let p = c.race.progress(c.s);
        ui.fill([x + 29.0, top, 6.0, len], 3.0, Color(0x6d7774, 1.0));
        ui.fill([x + 29.0, at(p), 6.0, top + len - at(p)], 3.0, PAPER);
        flag(ui, x + 32.0, top, 28.0);
        for (i, s) in c.stage.splits.iter().enumerate() {
            let y = at(c.race.progress(*s as f64)) - 14.0;
            let (bg, fg) = match self.marks[i] {
                None => (Color(0xe7ebe8, 1.0), INK),
                Some(true) => (Color(0x1fa964, 1.0), WHITE),
                Some(false) => (Color(0xd93a3f, 1.0), WHITE),
            };
            ui.fill([x + 15.0, y - 3.0, 34.0, 34.0], 8.0, dark);
            ui.fill([x + 18.0, y, 28.0, 28.0], 5.0, bg);
            ui.text(&(i + 1).to_string(), x + 32.0, y, 28.0, style(21.0, 850.0), Center, fg);
        }
        let left = to_go(c.stage, c.s).join(" ");
        // The others point at the line from the left and you from the right.
        let (mut others, side) = (vec![], x + 32.0);
        others.extend(c.ghost.map(|s| (s, Color(0xb4e2ff, 0.72))));
        others.extend(c.rival.map(|s| (s, Color(0x4f9fe8, 1.0))));
        others.extend(c.mates.iter().filter_map(|m| Some((m.s?, Color(m.colour, 1.0)))));
        for (s, colour) in others {
            pointer(ui, [side - 16.5, at(c.race.progress(s))], 24.0, Way::Right, colour);
        }
        // Yellow may be the colour of another player.
        let own = if c.mates.is_empty() { YELLOW } else { WHITE };
        let (s, y) = (style(23.0, 750.0), at(p));
        pointer(ui, [side + 16.5, y], 24.0, Way::Left, own);
        let tw = ui.width(&left, &s) + 24.0;
        ui.fill([x + 70.0, y - 20.0, tw, 40.0], 8.0, PANEL);
        ui.text(&left, x + 82.0, y - 20.0, 40.0, s, Left, own);
    }

    fn notes(&mut self, ui: &mut Ui, x: f32, y: f32, c: &Scene, dt: f32) {
        for s in &mut self.cards {
            s.to = c.notes.iter().position(|n| n.id == s.id).map_or(-1.0, |p| p as f32);
        }
        for (i, n) in c.notes.iter().enumerate() {
            if !self.cards.iter().any(|s| s.id == n.id) {
                let i = i as f32;
                self.cards.push(Shown { id: n.id, card: read(&n.tokens), at: i + 0.3, to: i, alpha: 0.0 });
            }
        }
        let k = 1.0 - (-dt / 0.06).exp();
        self.cards.retain_mut(|s| {
            s.at += (s.to - s.at) * k;
            s.alpha += (if s.to < 0.0 { 0.0 } else { 1.0 } - s.alpha) * k;
            s.to >= 0.0 || s.alpha > 0.02
        });
        // The nearest one is on top.
        self.cards.sort_by(|a, b| b.at.total_cmp(&a.at));
        for s in &self.cards {
            let (dx, zoom) = if s.at < 0.0 { (s.at * 120.0, 1.0 + s.at * 0.3) } else { (s.at * 206.0, 1.0 - s.at * 0.2) };
            ui.shift = [x + dx, y, zoom, s.alpha];
            card(ui, &s.card);
        }
        ui.shift = [0.0, 0.0, 1.0, 1.0];
        let Some(n) = c.notes.first() else { return };
        if c.notes.len() > 1 && self.cards.iter().any(|s| s.id == n.id && s.card.link) {
            let d = "M4 4l15 13L4 30";
            let a = format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="13" stroke-linejoin="round" stroke-linecap="round"/>"#);
            let b = format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="7"/>"#);
            let r = [x + 104.0, y + 84.0, 34.0, 42.0];
            ui.icon(&a, [-4.0, -4.0, 34.0, 42.0], r, Color(0x101518, 0.88));
            ui.icon(&b, [-4.0, -4.0, 34.0, 42.0], r, CARD);
        }
        let d = n.dist.max(0.0);
        let d = if d < 6.0 {
            "Now".into()
        } else {
            let step = if d > 100.0 { 10.0 } else { 5.0 };
            format!("{:.0} m", (d / step).round() * step)
        };
        ui.fill([x - 62.0, y + 264.0, 124.0, 46.0], 8.0, PANEL);
        ui.text(&d, x, y + 264.0, 45.0, style(30.0, 750.0), Center, PAPER);
    }

    fn middle(&mut self, ui: &mut Ui, x: f32, mut y: f32, c: &Scene) {
        let since = self.time - self.go;
        let go = c.race.phase == Phase::Running && since < 0.9;
        if c.race.phase == Phase::Countdown || go {
            let n = c.race.countdown.ceil().max(1.0) as usize;
            let bg = if go { GREEN } else { INK };
            ui.fill([x - 139.0, y - 4.0, 278.0, 305.0], 22.0, PANEL);
            ui.framed([x - 135.0, y, 270.0, 297.0], 18.0, bg, 3.0, LINE);
            if go {
                ui.text("Go", x, y + 3.0, 226.0, style(128.0, 880.0).space(-0.04), Center, WHITE);
            } else {
                ui.text(&n.to_string(), x - 5.0, y + 3.0, 226.0, style(236.0, 880.0).space(-0.04), Center, WHITE);
            }
            ui.fill([x - 132.0, y + 229.0, 264.0, 40.0], 0.0, CARD);
            ui.fill([x - 132.0, y + 240.0, 264.0, 54.0], 15.0, CARD);
            for i in 0..5 {
                let on = if go { Color(0x1fa964, 1.0) } else if i < n { Color(0xe0262f, 1.0) } else { Color(0xc9cfcc, 1.0) };
                ui.framed([x - 109.0 + i as f32 * 46.0, y + 245.0, 34.0, 34.0], 17.0, on, 4.0, INK);
            }
            y += 311.0;
        }
        let mut show = |ui: &mut Ui, text: &str, key: Option<&str>, sym: Option<String>, bg: Color, fg: Color, zoom: f32| {
            let s = style(36.0, 780.0);
            let ks = style(28.0, 700.0).wide(88.0);
            let kw = key.map_or(0.0, |k| f32::max(46.0, ui.width(k, &ks) + 14.0) + 20.0);
            let iw = if sym.is_some() { 66.0 } else { 0.0 };
            let w = ui.width(text, &s) + 60.0 + kw + iw;
            ui.shift = [x * (1.0 - zoom), y * (1.0 - zoom), zoom, 1.0];
            plate(ui, [x - w / 2.0, y, w, 77.0], 12.0, bg);
            let mut at = x - w / 2.0 + 30.0;
            if let Some(k) = key {
                ui.framed([at, y + 15.0, kw - 20.0, 47.0], 5.0, bg, 3.5, fg);
                ui.fill([at + 3.0, y + 55.0, kw - 26.0, 5.0], 0.0, fg);
                ui.text(k, at + (kw - 20.0) / 2.0, y + 15.0, 42.0, ks, Center, fg);
                at += kw;
            }
            if let Some(svg) = sym {
                ui.icon(&svg, [0.0, 0.0, 100.0, 100.0], [at, y + 15.0, 46.0, 46.0], fg);
                at += iw;
            }
            ui.text(text, at, y + 15.0, 45.0, s, Left, fg);
            ui.shift = [0.0, 0.0, 1.0, 1.0];
            y += 91.0;
        };
        if c.race.phase == Phase::Arrive {
            let t = if c.race.overshoot {
                "Too far. Go back to the line"
            } else if c.race.in_box {
                "Hold still"
            } else {
                "Stop at the start line"
            };
            match c.wait.filter(|_| !c.race.overshoot && c.race.in_box) {
                Some(w) => show(ui, &format!("You start in {}", crate::menu::online::clock_down(w)), None, None, INK, WHITE, 1.0),
                None => show(ui, t, c.race.overshoot.then_some("Hold R"), None, INK, WHITE, 1.0),
            }
        }
        if c.race.phase == Phase::Countdown && c.v.hold {
            show(ui, "Hold until Go", Some(c.hand), None, YELLOW, INK, 1.0);
        }
        if let Some((t, fined, _)) = self.reaction.filter(|r| self.time < r.2) {
            let (text, bg, fg) = if fined {
                (format!("{:.0} ms too early", -t * 1e3), RED, WHITE)
            } else if t < 0.0 {
                (format!("{:.0} ms before Go, not over the line", -t * 1e3), YELLOW, INK)
            } else {
                (format!("Reaction {:.0} ms", t * 1e3), if t < 0.3 { GREEN } else { INK }, WHITE)
            };
            show(ui, &text, None, None, bg, fg, 1.0);
        }
        if c.race.wrong_way {
            show(ui, "Wrong way", None, Some(sign("uturn")), RED, WHITE, 1.0);
        } else if c.race.stuck && !c.parked {
            show(ui, "Back to the road  +10 s", Some("Hold R"), None, YELLOW, INK, 1.0);
        }
        if let Some(b) = &self.banner {
            if self.time < b.until {
                let k = ((self.time - b.from) / 0.2).min(1.0) as f32;
                show(ui, &b.text, None, None, b.color, b.ink, 0.8 + 0.2 * k);
            }
        }
    }

    fn dash(&mut self, ui: &mut Ui, right: f32, bottom: f32, c: &Scene) {
        let (x, y) = (right - 470.0, bottom - 256.0);
        let v = c.v;
        panel(ui, [x, y, 470.0, 256.0]);
        let car = v.car;
        let red = car.engine.redline;
        let top = ((red + 300.0) / 1000.0).ceil().max(1.0);
        let o = (v.engine.rpm / red - 0.72) / 0.26;
        let cut = o >= 1.0 || v.engine.limiter;
        let lit = if cut {
            if (self.time * 14.0) as i64 % 2 == 1 { 9 } else { 0 }
        } else {
            (o * 9.0).ceil().clamp(0.0, 9.0) as i32
        };
        for i in 0..9 {
            let lx = x + 26.0 + i as f32 * (396.0 / 8.0);
            if i < lit {
                let c = [PAPER, YELLOW, Color(0xff3b34, 1.0)][i as usize / 3];
                ui.fill([lx - 2.0, y + 18.0, 26.0, 26.0], 13.0, Color(0xffffff, 0.55));
                ui.fill([lx, y + 20.0, 22.0, 22.0], 11.0, c);
            } else {
                ui.framed([lx, y + 20.0, 22.0, 22.0], 11.0, Color(0x333c3f, 1.0), 2.0, Color(0x59635f, 1.0));
            }
        }
        ui.fill([x + 20.0, y + 55.0, 118.0, 126.0], 9.0, if cut { YELLOW } else { CARD });
        let g = match v.gear {
            -1 => "R".into(),
            0 => "N".into(),
            g => g.to_string(),
        };
        ui.text(&g, x + 77.0, y + 55.0, 126.0, style(128.0, 850.0).space(-0.03), Center, INK);
        let (k, unit) = if self.mph { (2.23694, "mph") } else { (3.6, "km/h") };
        let speed = format!("{:.0}", v.speed.abs() * k);
        ui.text(&speed, x + 449.0, y + 38.0, 127.0, style(127.0, 800.0).wide(112.0).space(-0.045), Right, PAPER);
        ui.text(unit, x + 447.0, y + 155.0, 29.0, style(23.0, 600.0), Right, DIM);
        let (rx, ry, rw) = (x + 20.0, y + 193.0, 430.0);
        ui.fill([rx, ry, rw, 18.0], 3.0, Color(0x39423f, 1.0));
        let rd = (1.0 - red / 1000.0 / top).max(0.0) as f32 * rw;
        ui.stripes([rx + rw - rd, ry, rd, 18.0], RED, Color(0x7a1a1f, 1.0));
        let f = (v.engine.rpm / 1000.0 / top).clamp(0.0, 1.0) as f32;
        ui.fill([rx, ry, rw * f, 18.0], if f > 0.02 { 3.0 } else { 0.0 }, if cut { Color(0xff5a4e, 1.0) } else { PAPER });
        let n = top as i32;
        for i in 0..=n {
            if n > 8 && i % 2 == 1 && i != n {
                continue;
            }
            let (tx, a) = if i == 0 { (rx, Left) } else if i == n { (rx + rw, Right) } else { (rx + rw * i as f32 / n as f32, Center) };
            ui.text(&i.to_string(), tx, ry + 22.0, 25.0, style(20.0, 650.0).wide(88.0), a, Color(0xd5dbd8, 1.0));
        }
        // Lamps beside it, from the bottom up.
        let mut ty = bottom - 60.0;
        let mut tell = |ui: &mut Ui, on: bool, bg: Color, fg: Color, t: Result<&str, &str>| {
            if !on {
                return;
            }
            let r = [x - 76.0, ty, 60.0, 60.0];
            plate(ui, r, 10.0, bg);
            match t {
                Ok(t) => ui.text(t, r[0] + 30.0, ty, 60.0, style(23.0, 850.0).wide(84.0), Center, fg),
                Err(svg) => ui.icon(svg, [0.0, 0.0, 100.0, 100.0], [r[0] + 10.0, ty + 10.0, 40.0, 40.0], fg),
            }
            ty -= 69.0;
        };
        const HAND: &str = r#"<g fill="none" stroke="currentColor" stroke-width="8"><circle cx="50" cy="50" r="30"/><path d="M43 67V34H53A9 9 0 0 1 53 53H43M15 22A45 45 0 0 0 15 78M85 22A45 45 0 0 1 85 78"/></g>"#;
        const LIGHTS: &str = r#"<g fill="none" stroke="currentColor" stroke-width="7"><path d="M50 20c-26 0-34 14-34 30s8 30 34 30z" stroke-linejoin="round"/><path d="M62 26l30-8M62 42l32-3M62 58l32 3M62 74l30 8"/></g>"#;
        tell(ui, v.handbrake > 0.5, RED, WHITE, Err(HAND));
        let abs = v.brake > 0.1 && v.abs_f.iter().any(|f| *f < 0.95);
        tell(ui, abs, YELLOW, INK, Ok("ABS"));
        tell(ui, v.throttle > 0.1 && v.tc_f < 0.95, YELLOW, INK, Ok("TC"));
        tell(ui, c.lamps, Color(0x2c6fb3, 1.0), WHITE, Err(LIGHTS));
    }
}

/// One pace note; the middle of its top edge is at 0, 0.
fn card(ui: &mut Ui, c: &Card) {
    ui.fill([-96.0, -3.0, 192.0, 254.0], 18.0, Color(0xfbfcfa, 0.95));
    ui.framed([-93.0, 0.0, 186.0, 248.0], 15.0, CARD, 6.0, INK);
    ui.icon(&c.drawing(), [0.0, 0.0, 100.0, 100.0], [-73.0, 16.0, 146.0, 150.0], INK);
    let (bg, fg) = match (c.kind, c.sev) {
        (Kind::Corner, Some(1..=2)) | (Kind::Hairpin | Kind::Square, _) => (RED, WHITE),
        (Kind::Corner, Some(3..=4)) => (YELLOW, INK),
        _ => (INK, PAPER),
    };
    ui.fill([-87.0, 174.0, 174.0, 40.0], 0.0, bg);
    ui.fill([-87.0, 190.0, 174.0, 52.0], 9.0, bg);
    let change = c.mods.iter().find(|m| *m == "tightens" || *m == "opens");
    let sign_of = c.features.first();
    let other: Vec<&str> = c
        .words
        .iter()
        .take(c.mods.len())
        .filter(|w| !w.starts_with("tightens") && !w.starts_with("opens"))
        .map(|s| s.as_str())
        .collect();
    let other = other.join(" ");
    let sev = match c.kind {
        Kind::Corner => c.sev.map(|s| s.to_string()).unwrap_or_default(),
        Kind::Hairpin if change.is_some() || sign_of.is_some() => "hairpin".into(),
        Kind::Square if change.is_some() || sign_of.is_some() => "square".into(),
        _ => {
            let all: Vec<&str> =
                std::iter::once(c.name.as_str()).chain(c.words.iter().map(|s| s.as_str())).filter(|w| !w.is_empty()).collect();
            return lines(ui, &all.join(" "), 0.0, 160.0, style(27.0, 750.0).wide(80.0), Center, fg);
        }
    };
    let many = c.to.is_some() && sign_of.is_some();
    let big = if c.kind == Kind::Corner { style(if many { 42.0 } else { 48.0 }, 850.0) } else { style(30.0, 850.0).wide(78.0) };
    let gap = if many { 4.0 } else { 9.0 };
    let (mw, iw) = if many { (30.0, 36.0) } else { (42.0, 44.0) };
    let to = c.to.map(|t| t.to_string());
    let small = style(25.0, 750.0).wide(78.0);
    let word = (!other.is_empty() && !(change.is_some() && sign_of.is_some()) && c.kind == Kind::Corner).then_some(other);
    let mut w = ui.width(&sev, &big);
    if change.is_some() {
        w += gap + mw + to.as_ref().map_or(0.0, |t| gap + ui.width(t, &big));
    }
    let used = w;
    let icon = if word.is_some() && change.is_some() { None } else { sign_of };
    if icon.is_some() {
        w += gap + iw;
    }
    let room = f32::max(40.0, 160.0 - w - gap);
    let ww = word.as_ref().map(|t| wrap(ui, t, room, &small).1);
    w += ww.map_or(0.0, |w| w + gap);
    let mut x = -w / 2.0;
    ui.text(&sev, x, 174.0, 68.0, big, Left, fg);
    x += ui.width(&sev, &big) + gap;
    if let Some(m) = change {
        let d = if m == "tightens" { "M8 5l44 15L8 35" } else { "M52 5L8 20l44 15" };
        let svg = format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="7"/>"#);
        ui.icon(&svg, [0.0, 0.0, 60.0, 40.0], [x, 208.0 - mw / 3.0, mw, mw * 2.0 / 3.0], fg);
        x += mw + gap;
        if let Some(t) = &to {
            ui.text(t, x, 174.0, 68.0, big, Left, fg);
            x += used - (x + w / 2.0) + gap;
        }
    }
    if let (Some(t), Some(ww)) = (&word, ww) {
        lines(ui, t, x, room, small, Left, fg);
        x += ww + gap;
    }
    if let Some(s) = icon {
        ui.icon(&sign(s), [0.0, 0.0, 100.0, 100.0], [x, 208.0 - iw / 2.0, iw, iw], fg);
    }
}

/// Breaks text into lines; also returns the width of the longest.
fn wrap(ui: &mut Ui, t: &str, room: f32, s: &crate::render::ui::Style) -> (Vec<String>, f32) {
    let mut out: Vec<String> = vec![];
    for w in t.split(' ') {
        match out.last_mut() {
            Some(l) if ui.width(&format!("{l} {w}"), s) <= room => *l += &format!(" {w}"),
            _ => out.push(w.into()),
        }
    }
    let w = out.iter().map(|l| ui.width(l, s)).fold(0.0, f32::max);
    (out, w)
}
/// Up to a few lines in the lower part of a card.
fn lines(ui: &mut Ui, t: &str, x: f32, room: f32, s: crate::render::ui::Style, a: Align, c: Color) {
    let (l, w) = wrap(ui, t, room, &s);
    let fit = f32::min(1.0, f32::min(60.0 / (l.len() as f32 * s.size * 0.96), room / w));
    let s = crate::render::ui::Style { size: s.size * fit, ..s };
    let h = s.size * 0.96;
    let y = 208.0 - h * l.len() as f32 / 2.0;
    for (i, l) in l.iter().enumerate() {
        ui.text(l, x, y + i as f32 * h, h, s, a, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        assert_eq!(clock(62.35), "1:02.3");
        assert_eq!(clock(3725.0), "1:02:05.0");
        assert_eq!(gap(-3.42), "−3.4");
        assert_eq!(gap(75.0), "+1:15.0");
    }
}
