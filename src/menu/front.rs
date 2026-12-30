//! The front of the game: the plate with its name, the road book of the main menu, the garage and the choice of a stage.
//! Measures and symbols are those of the original.
use super::*;
use crate::livery::livery;
use crate::map;
use crate::data::CARS;
use crate::rally::{self, level};
use crate::stage::Kind;
use crate::store::Plan;
use std::hash::{Hash, Hasher};

const SNOW_WHITE: Color = Color(0xfbfcfa, 1.0);
/// Beside words on yellow.
pub(super) const DIM: Color = Color(0x3a3f2a, 1.0);

/// What is behind the front pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// The car driven along the road by the computer.
    Road,
    Garage,
    /// The page covers everything.
    Covered,
    /// The car waiting at the start.
    Grid,
    /// The car as it is, for the crew to work on.
    Service,
    Podium,
    /// The end of the drive, again and again.
    Rerun,
}

fn tulip(line: &str, [x, y, turn, bx, by]: [i32; 5], roads: &str, more: &str) -> String {
    format!(
        r##"<path d="{roads}" fill="none" stroke="currentColor" stroke-width="5"/><path d="{line}" fill="none" stroke="currentColor" stroke-width="10" stroke-linejoin="round"/><circle cx="{bx}" cy="{by}" r="11" fill="currentColor"/><path transform="translate({x} {y}) rotate({turn})" d="M0-22L15 4H-15z" fill="currentColor"/>{more}"##
    )
}
fn symbol(id: &str) -> String {
    match id {
        "weekend" => tulip("M34 102V78C34 40 62 62 80 42S126 16 126 52V60", [126, 74, 180, 34, 104], "M34 78V14M80 42L64 10M126 40V8", ""),
        "stage" => tulip("M62 104V70C62 46 98 58 98 36V34", [98, 28, 0, 62, 104], "M62 70V12M98 52L136 74", ""),
        "online" => tulip("M40 106V84C40 60 80 66 80 44V34", [80, 28, 0, 40, 104], "M120 106V84C120 60 80 66 80 44", r#"<circle cx="120" cy="104" r="11" fill="currentColor"/>"#),
        "garage" => tulip(
            "M54 104V58H92",
            [100, 58, 90, 54, 104],
            "M54 58V12",
            r#"<path d="M128 34v48M128 34l-10 0M128 82l-10 0" fill="none" stroke="currentColor" stroke-width="5"/>"#,
        ),
        "settings" => tulip(
            "M80 106V84A26 26 0 0 0 100 42L110 33",
            [118, 26, 48, 80, 106],
            "M80 32V6M54 58H18M80 84A26 26 0 1 1 100 42",
            "",
        ),
        "feats" => tulip("M80 106V84", [80, 78, 0, 80, 106], "", r#"<path d="M58 14h44v26a22 22 0 0 1-44 0zM58 21H40q0 26 22 28M102 21h18q0 26-22 28" fill="none" stroke="currentColor" stroke-width="7" stroke-linejoin="round"/>"#),
        "controls" => tulip("M80 106V36", [80, 30, 0, 80, 106], "M20 60H140", ""),
        _ => tulip("M80 106V60H36", [28, 60, -90, 80, 106], "M80 60V12M80 60H140", ""),
    }
}
const FLICK: &str = r#"<path d="M92 424V262C92 130 156 78 300 78H410M262 424V296C262 262 278 246 314 246H410" fill="none" stroke="currentColor" stroke-width="9"/><path d="M184 338C184 262 128 268 128 212C128 140 196 162 276 162" fill="none" stroke="currentColor" stroke-width="31" stroke-linejoin="round"/><path d="M350 162L268 113V211Z" fill="currentColor"/><circle cx="184" cy="342" r="35" fill="currentColor"/>"#;

fn minus(t: &str) -> String {
    t.replace('-', "−")
}

/// Which picture lies behind the choice of a stage, or is shown while one is made.
pub fn wanted(p: &Plan, waiting: bool, w: u32, h: u32) -> map::Want {
    map::Want { course: p.course(), reverse: p.reverse, waiting, w, h }
}
/// Puts it behind the page once it is made.
pub fn backdrop(ui: &mut Ui, atlas: &map::Atlas, want: map::Want) -> bool {
    let Some(p) = atlas.get(want) else { return false };
    let mut h = std::hash::DefaultHasher::new();
    want.hash(&mut h);
    ui.backdrop(h.finish() | 1, p.w, p.h, &p.px);
    true
}
/// The page while a stage is made.
pub fn loading(ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &map::Atlas, w: u32, h: u32) {
    let p = &d.now();
    let stop = d.rally.as_ref().map(|r| r.stop());
    if !backdrop(ui, atlas, wanted(p, true, w, h)) {
        ui.fill([0.0, 0.0, page[0], page[1]], 0.0, INK);
    }
    let big = style(118.0, 800.0).wide(125.0).space(-0.035);
    ui.text(stop.map_or(course(p), |s| &s.title), 96.0, 92.0, 112.0, big, Left, PAPER);
    let s = style(32.0, 500.0);
    let mut x = 100.0;
    if let Some(s) = stop.filter(|_| weekend(d)) {
        let bold = style(32.0, 700.0);
        ui.text(&s.label, x, 238.0, 40.0, bold, Left, PAPER);
        x += ui.width(&s.label, &bold) + 34.0;
    }
    let long = map::ready(p.course(), p.reverse).map(|m| format!("{:.2} km", m.length / 1000.0));
    for t in [Some(crate::sun::weather(&p.light).into()), Some(super::rally::hour(p.hour())), long, Some(car(&p.car).name.clone())].into_iter().flatten() {
        ui.text(&t, x, 238.0, 40.0, s, Left, Color(0xc9d0cc, 1.0));
        x += ui.width(&t, &s) + 34.0;
    }
    ui.text("Building the road", 100.0, page[1] - 86.0, 34.0, style(27.0, 500.0), Left, PAPER);
}

fn course(p: &Plan) -> &'static str {
    &p.place().name
}

pub(super) fn weather(p: &Plan) -> String {
    let sky = &p.place().conditions[&p.light];
    format!("{}, {} °C.", sky.sky, sky.temp)
}

pub(super) fn rows(page: Page, d: &Saved) -> Vec<Row> {
    let v = |id, name: &'static str, v: &str, about: String| Row { id, name: name.into(), value: Some(v.into()), about };
    let info = |id, name, about: &str| Row { about: about.into(), ..row(id, name) };
    let p = &d.plan;
    let c = car(&p.car);
    match page {
        Page::Title => vec![row("enter", "Start")],
        Page::Main => vec![
            info("weekend", "Rally weekend", &d.weekend.as_ref().map_or(format!("{} rallies, service between the stages", rally::EVENTS.len()), |r| {
                let s = r.stop();
                let place = r.position().map_or(String::new(), |p| format!(". You are {}", crate::hud::nth(p)));
                format!("Continue at {}, {}{place}", s.label, s.title)
            })),
            info("stage", "Single stage", "One run, your choice of course and conditions"),
            info("online", "Multiplayer", "Two at this computer, or over the network"),
            info("garage", "Garage", &format!("{} is ready", c.name)),
            info("replays", "Replays", "Drives you have saved"),
            info("feats", "Achievements", &format!("{} of {} earned", crate::feats::ALL.iter().filter(|f| d.feats.contains_key(f.id)).count(), crate::feats::ALL.len())),
            info("settings", "Settings", "Driving, co-driver, picture, sound"),
            info("controls", "Controls", "Keyboard, gamepad and steering wheel"),
            info("quit", "Quit", "Until the next stage"),
        ],
        Page::Garage => [
            v("livery", "Livery", &livery(&p.car, &d.look().livery).name, String::new()),
            v("number", "Start number", "", String::new()),
        ]
        .into_iter()
        .chain(CARS.iter().map(|_| row("pick", "")))
        .collect(),
        _ => {
            let tyre = &TYRES[&p.tyre];
            let rivals = level(&d.level);
            vec![
                v("country", "Country", &p.place().country, p.place().about.clone()),
                v("course", "Stage", course(p), p.place().about.clone()),
                v("way", "Direction", if p.reverse { "Reverse" } else { "Forwards" },
                    "The same road the other way round, with its own pace notes and records.".into()),
                v("light", "Conditions", crate::sun::weather(&p.light), weather(p)),
                v("clock", "Start time", &super::rally::hour(p.hour()), crate::sun::about(&p.stage, p.hour())),
                v("car", "Car", &c.name, c.stats.blurb.clone()),
                v("tyre", "Tyres", &tyre.name, tyre.about.clone()),
                v("level", "Rivals", &rivals.name, format!("{} Fourteen rivals, matched to your car.", rivals.about)),
                row("drive", "Drive this stage"),
            ]
        }
    }
}

impl Menu {
    /// What to show behind the page, if it is one before a drive.
    pub fn front(&self) -> Option<Front> {
        let root = self.trail.first().map_or(self.page, |t| t.0);
        (root != Page::Pause).then_some(match self.page {
            Page::Garage => Front::Garage,
            Page::Select | Page::Lobby | Page::Split => Front::Covered,
            Page::Briefing => Front::Grid,
            Page::Service => Front::Service,
            Page::Podium => Front::Podium,
            Page::Results | Page::Standings | Page::Times => Front::Rerun,
            _ => Front::Road,
        })
    }
    /// How much higher than the middle it stands; the half height is 1.
    pub fn lift(&self) -> f32 {
        match self.page {
            Page::Weekend => 0.32,
            Page::Standings => 0.2,
            Page::Results => -0.16,
            Page::Briefing => 0.16,
            _ => 0.0,
        }
    }
    /// How far the car stands beside the middle of the picture, so that the page does not hide it; the half width is 1.
    pub fn aside(&self, page: [f32; 2]) -> f32 {
        match self.page {
            Page::Title => 0.0,
            Page::Main => 830.0 / page[0],
            Page::Garage => 0.386,
            Page::Weekend | Page::Standings => 0.66,
            Page::Results | Page::Times => 0.6,
            Page::Briefing => 0.47,
            Page::Service => 0.04,
            Page::Podium => 0.0,
            _ => 980.0 / page[0],
        }
    }

    pub(super) fn draw_front(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &map::Atlas) {
        self.spots.clear();
        self.tabs.clear();
        match self.page {
            Page::Title => self.title(ui, page),
            Page::Main => self.road_book(ui, page, d),
            Page::Garage => self.garage(ui, page, d),
            _ => self.select(ui, page, d, atlas),
        }
    }

    fn title(&mut self, ui: &mut Ui, page: [f32; 2]) {
        let (x, y, w, h) = (96.0, page[1] - 110.0 - 452.0, 1180.0, 452.0);
        for i in 0..6 {
            let g = 6.0 + i as f32 * 7.0;
            ui.fill([x - g, y + 16.0 - g, w + 2.0 * g, h + 2.0 * g], 30.0 + g, Color(0, 0.06));
        }
        ui.fill([x - 3.0, y - 3.0, w + 6.0, h + 6.0], 33.0, INK.fade(0.9));
        ui.fill([x, y, w, h], 30.0, SNOW_WHITE);
        ui.fill([x + 20.0, y + 20.0, 386.0, h - 40.0], 14.0, YELLOW);
        ui.fill([x + 200.0, y + 20.0, 206.0, h - 40.0], 0.0, YELLOW);
        ui.icon(FLICK, [0.0, 0.0, 386.0, 412.0], [x + 20.0, y + 20.0, 386.0, h - 40.0], INK);
        ui.fill([x + 406.0, y + 20.0, 6.0, h - 40.0], 0.0, INK);
        ui.framed([x + 14.0, y + 14.0, w - 28.0, h - 28.0], 20.0, Color(0xfbfcfa, 0.0), 6.0, INK);
        let (l, r) = (x + 452.0, x + w - 60.0);
        ui.text("SCANDINAVIAN", l, y + 64.0, 67.5, style(67.5, 850.0).wide(125.0).space(-0.022), Left, INK);
        ui.text("FLICK", l - 8.0, y + 140.5, 181.0, style(181.0, 900.0).wide(125.0).space(-0.035), Left, INK);
        ui.fill([l, y + 354.0, r - l, 4.0], 0.0, INK);
        ui.text("Kaarnajoki", l, y + 372.0, 34.0, style(27.0, 650.0), Left, INK);
        ui.text("Col de Sarvaz", r, y + 372.0, 34.0, style(27.0, 650.0), Right, INK);
        let s = style(25.0, 600.0);
        let kw = ui.width("Enter", &style(19.0, 700.0).wide(88.0)) + 19.0;
        let bw = 14.0 + kw + 14.0 + ui.width("Start", &s) + 20.0;
        let y = page[1] - 38.0 - 53.0;
        ui.fill([96.0, y, bw, 53.0], 7.0, INK);
        key_in(ui, "Enter", 110.0, y + 10.0, PAPER, INK);
        ui.text("Start", 124.0 + kw, y + 10.0, 32.0, s, Left, PAPER);
        self.spots.push([96.0, y, bw, 53.0]);
    }

    fn road_book(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved) {
        let (w, h) = (825.0, page[1]);
        ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
        ui.fill([w, 0.0, 5.0, h], 0.0, INK);
        ui.text("SCANDINAVIAN FLICK", 48.0, 42.0, 49.5, style(49.5, 850.0).wide(125.0).space(-0.03), Left, INK);
        ui.fill([0.0, 115.5, w, 5.0], 0.0, INK);
        let small = style(21.0, 500.0);
        for (t, x) in [("No.", 20.0), ("Direction", 109.0), ("Information", 285.0)] {
            ui.text(t, x, 129.5, 26.0, small, Left, SOFT);
        }
        ui.fill([0.0, 164.5, w, 3.0], 0.0, INK);
        let rows = self.rows(d);
        let (top, end) = (167.5, h - 67.0);
        let rh = (end - top) / rows.len() as f32;
        for (i, r) in rows.iter().enumerate() {
            let (y, on) = (top + i as f32 * rh, i == self.at);
            if on {
                ui.fill([0.0, y, w, rh], 0.0, YELLOW);
            }
            ui.fill([0.0, y + rh - 3.0, w, 3.0], 0.0, INK);
            let mid = rh - 3.0;
            ui.text(&(i + 1).to_string(), 43.0, y, mid, style(34.0, 800.0).wide(88.0), Center, INK);
            let ih = f32::min(112.0, mid - 24.0);
            ui.icon(&symbol(r.id), [0.0, 0.0, 160.0, 120.0], [105.0, y + (mid - ih) / 2.0, 141.0, ih], INK);
            let t = y + (mid - 77.3) / 2.0;
            ui.text(&r.name, 288.0, t, 41.6, style(40.0, 800.0).wide(125.0).space(-0.015), Left, INK);
            ui.text(&r.about, 288.0, t + 48.6, 28.7, style(23.0, 500.0), Left, if on { DIM } else { SOFT });
            self.spots.push([0.0, y, w, rh]);
        }
        for x in [86.0, 262.0] {
            ui.fill([x, 120.5, 3.0, end - 120.5], 0.0, INK);
        }
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["↑", "↓"], "Move"), (&["Enter"], "Select"), (&["H"], "Hide interface")]);
    }

    fn garage(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved) {
        let (w, h) = (635.0, page[1]);
        let c = car(&d.plan.car);
        ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
        ui.fill([w, 0.0, 5.0, h], 0.0, INK);
        let mut y = head(ui, 0.0, w, "Garage", &[]);
        ui.text(&c.name, 48.0, y + 26.0, 55.9, style(57.0, 800.0).wide(125.0).space(-0.03), Left, INK);
        y += 26.0 + 55.9 + 15.0;
        let s = style(24.0, 500.0);
        for l in ui.lines(&c.stats.blurb, &s, w - 96.0) {
            ui.text(&l, 48.0, y, 31.7, s, Left, SOFT);
            y += 31.7;
        }
        y += 24.0;
        ui.fill([0.0, y, w, 3.0], 0.0, INK);
        y += 7.0;
        let t = &c.stats;
        let drive = match t.drive.as_str() {
            "4WD" => "All four wheels",
            "RWD" => "Rear wheels",
            _ => "Front wheels",
        };
        let facts = [
            ("Class", c.year.as_str()), ("Engine", &t.engine), ("Power", &t.power), ("Torque", &t.torque),
            ("Weight", &t.weight), ("Drive", drive), ("Gearbox", &t.gearbox), ("Difficulty", ""),
        ];
        for (name, v) in facts {
            ui.text(name, 48.0, y + 11.0, 30.0, s, Left, SOFT);
            ui.text(v, w - 48.0, y + 11.0, 30.0, style(24.0, 700.0), Right, INK);
            if v.is_empty() {
                let full = ((t.bars.difficulty * 5.0).round() as usize).max(1);
                for i in 0..5 {
                    let x = w - 48.0 - 154.0 + i as f32 * 32.0;
                    ui.framed([x, y + 16.0, 26.0, 20.0], 3.0, if i < full { INK } else { PAPER }, 3.0, INK);
                }
            } else {
                ui.fill([48.0, y + 52.0, w - 96.0, 2.0], 0.0, RULE);
            }
            y += 54.0;
        }
        // Paint and number, at the foot of the page.
        let rows = self.rows(d);
        let look = livery(&d.plan.car, &d.look().livery);
        y = h - 67.0 - 124.0;
        for (i, r) in rows.iter().take(2).enumerate() {
            let v = r.value.as_deref().unwrap_or("");
            let vw = if i == 1 { 46.0 } else { ui.width(v, &style(25.0, 700.0)) };
            line(ui, [0.0, y, w, 62.0], &r.name, v, vw, i == self.at);
            if i == 0 {
                let from = 48.0 + ui.width(&r.name, &style(25.0, 500.0));
                let x = (from + w - 48.0 - vw - 27.0) / 2.0 - 49.0;
                for (k, c) in look.colours.iter().enumerate() {
                    ui.framed([x + k as f32 * 35.0, y + 16.0, 28.0, 28.0], 5.0, Color(c.0, 1.0), 3.0, INK);
                }
            } else {
                plate(ui, w - 48.0 - 46.0, y + 13.0, d.number.0);
            }
            self.spots.push([0.0, y, w, 62.0]);
            y += 62.0;
        }
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["Q", "E"], "Car"), (&["←", "→"], "Change"), (&["Esc"], "Back")]);
        // The cars, below on the right.
        let s = style(25.0, 700.0);
        let wide: Vec<f32> = CARS.iter().map(|c| 28.0 + 27.0 + ui.width(&c.name, &s) + 28.0).collect();
        let all: f32 = wide.iter().sum::<f32>() + 6.0;
        let (mut x, y) = (page[0] - 48.0 - 5.0 - all, h - 48.0 - 69.0);
        ui.framed([x - 5.0, y - 5.0, all + 10.0, 74.0], 8.0, PAPER, 5.0, INK);
        for (i, c) in CARS.iter().enumerate() {
            let (sel, on) = (c.id == d.plan.car, self.at == i + 2);
            let (bg, fg) = if on { (YELLOW, INK) } else if sel { (INK, PAPER) } else { (PAPER, INK) };
            ui.fill([x, y, wide[i], 64.0], if sel || on { 3.0 } else { 0.0 }, bg);
            ui.text(&(i + 1).to_string(), x + 28.0, y, 64.0, style(25.0, 600.0).wide(76.0), Left, fg);
            ui.text(&c.name, x + 55.0, y, 64.0, s, Left, fg);
            self.spots.push([x, y, wide[i], 64.0]);
            x += wide[i];
            if i + 1 < CARS.len() {
                ui.fill([x, y, 3.0, 64.0], 0.0, INK);
                x += 3.0;
            }
        }
    }

    fn select(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &map::Atlas) {
        let (h, p) = (page[1], &d.plan);
        chart(ui, page, p, atlas);
        // The choices.
        let (x, w) = (page[0] - 555.0, 555.0);
        ui.fill([x - 5.0, 0.0, 5.0, h], 0.0, INK);
        ui.fill([x, 0.0, w, h], 0.0, PAPER);
        let mut y = head(ui, x, w, "Single stage", &[]);
        let rows = self.rows(d);
        let n = rows.len() - 1;
        for (i, r) in rows[..n].iter().enumerate() {
            let v = r.value.as_deref().unwrap_or("");
            let vw = ui.width(v, &style(25.0, 700.0));
            line(ui, [x, y, w, 62.0], &r.name, v, vw, i == self.at);
            self.spots.push([x, y, w, 62.0]);
            y += 62.0;
        }
        y += 20.0;
        ui.text(&drive(&p.car), x + 48.0, y, 30.0, style(24.0, 700.0), Left, INK);
        y += 40.0;
        let s = style(24.0, 500.0);
        for l in ui.lines(&minus(&rows[self.at.min(n)].about), &s, w - 96.0) {
            ui.text(&l, x + 48.0, y, 30.0, s, Left, SOFT);
            y += 30.0;
        }
        let y = h - 67.0 - 84.0 - 62.0;
        ui.fill([x, y, w, 3.0], 0.0, INK);
        ui.text(&format!("Your best, {}", car(&p.car).name), x + 48.0, y + 17.0, 31.0, style(25.0, 500.0), Left, INK);
        let best = d.best.get(&p.key()).map_or("None yet".into(), |b| clock(b[3]));
        ui.text(&best, x + w - 48.0, y + 17.0, 31.0, style(25.0, 700.0), Right, INK);
        let y = y + 62.0;
        let (bg, fg) = if self.at == n { (YELLOW, INK) } else { (INK, PAPER) };
        ui.fill([x, y, w, 84.0], 0.0, bg);
        ui.text(&rows[n].name, x + 48.0, y, 84.0, style(31.0, 750.0).wide(118.0), Left, fg);
        chevron(ui, x + w - 61.0, y + 30.0, false, fg);
        self.spots.push([x, y, w, 84.0]);
        hints(ui, x, w, h, 36.0, 20.0, &[(&["←", "→"], "Change"), (&["Enter"], "Select"), (&["Esc"], "Back")]);
    }
}

/// The map of a stage over the whole page, with its name.
pub(super) fn chart(ui: &mut Ui, page: [f32; 2], p: &Plan, atlas: &map::Atlas) {
    let h = page[1];
    let [pw, ph] = page.map(|v| (v * ui.u).round() as u32);
    if !backdrop(ui, atlas, wanted(p, false, pw, ph)) {
        ui.fill([0.0, 0.0, page[0], h], 0.0, Color(if p.kind() == Kind::Snow { 0xeaeff1 } else { 0xdfe6d2 }, 1.0));
    }
    // For the time of loading.
    atlas.get(wanted(p, true, pw, ph));

    // Name and scale.
    let m = map::ready(p.course(), p.reverse);
    let big = style(52.0, 800.0).wide(125.0).space(-0.025);
    let small = style(25.0, 500.0);
    let mut facts = p.place().surface.clone();
    if let Some(m) = m {
        facts = m.ground.iter().map(|(k, n)| format!("{k} {n}%")).collect::<Vec<_>>().join(", ");
        facts += &format!("   {:.2} km, {:.0} m up, {:.0} m down", m.length / 1000.0, m.up, m.down);
    }
    let nw = f32::max(ui.width(course(p), &big), ui.width(&facts, &small)) + 60.0;
    let scale = m.map(|m| (m.scale(page.map(f64::from)), m.turn));
    let sw = scale.map_or(0.0, |((_, px), _)| 3.0 + 52.0 + px as f32 + 26.0 + 30.0);
    let (x, y) = (53.0, 49.0);
    ui.framed([48.0, 44.0, nw + sw + 10.0, 143.0], 8.0, PAPER, 5.0, INK);
    ui.text(course(p), x + 30.0, y + 20.0, 52.0, big, Left, INK);
    ui.text(&facts, x + 30.0, y + 83.0, 31.0, small, Left, SOFT);
    if let Some(((metres, px), turn)) = scale {
        let (x, px) = (x + nw, px as f32);
        ui.fill([x, y, 3.0, 133.0], 0.0, INK);
        ui.text(&format!("{metres:.0} m"), x + 29.0, y + 45.0, 26.0, style(21.0, 500.0), Left, INK);
        for r in [[0.0, 0.0, 3.0, 11.0], [px - 3.0, 0.0, 3.0, 11.0], [0.0, 8.0, px, 3.0]] {
            ui.fill([x + 29.0 + r[0], y + 77.0 + r[1], r[2], r[3]], 0.0, INK);
        }
        let turn = if turn { -90 } else { 0 };
        let north = format!(r#"<path transform="rotate({turn} 28 28)" d="M28 0l12 26H31v30h-6V26H16z" fill="currentColor"/>"#);
        ui.icon(&north, [0.0, 0.0, 56.0, 56.0], [x + 29.0 + px + 13.0, y + 38.5, 56.0, 56.0], INK);
    }

    if !p.course().0.made {
        let s = style(18.0, 500.0);
        ui.text("Map data © OpenStreetMap contributors (ODbL). Heights: Terrain Tiles, Mapzen.", 50.0, h - 40.0, 26.0, s, Left, SOFT);
    }
}

/// "All-wheel drive, 380 hp, 1230 kg"
pub(super) fn drive(id: &str) -> String {
    let t = &car(id).stats;
    let drive = match t.drive.as_str() {
        "4WD" => "All-wheel drive",
        "RWD" => "Rear-wheel drive",
        _ => "Front-wheel drive",
    };
    format!("{drive}, {}, {}", t.power, t.weight)
}

/// The name of a page, and on the right some lines of facts, parts of them bold; returns where the page goes on.
pub(super) fn head(ui: &mut Ui, x: f32, w: f32, t: &str, facts: &[Vec<(String, bool)>]) -> f32 {
    let end = 44.0 + f32::max(41.6, 29.3 * facts.len() as f32);
    ui.text(t, x + 48.0, end - 41.6, 41.6, style(40.0, 800.0).wide(125.0).space(-0.015), Left, INK);
    for (i, line) in facts.iter().rev().enumerate() {
        let mut x = x + w - 48.0;
        for (t, bold) in line.iter().rev() {
            let s = style(24.0, if *bold { 700.0 } else { 500.0 });
            ui.text(t, x, end - 29.3 * (i + 1) as f32, 29.3, s, Right, if *bold { INK } else { SOFT });
            x -= ui.width(t, &s);
        }
    }
    ui.fill([x, end + 22.0, w, 5.0], 0.0, INK);
    end + 27.0
}
/// Words on yellow; returns how wide they are.
pub(super) fn tag(ui: &mut Ui, t: &str, x: f32, y: f32, size: f32) -> f32 {
    let s = style(size, 750.0).wide(92.0);
    let w = ui.width(t, &s) + 28.0;
    let h = size * 1.1 + 15.0;
    ui.framed([x, y, w, h], 6.0, YELLOW, 3.0, INK);
    ui.text(t, x + 14.0, y, h - 1.0, s, Left, INK);
    w
}
/// What there is to do, below on the right, with room for more under it.
pub(super) struct Box {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}
#[allow(clippy::too_many_arguments)]
pub(super) fn acts(ui: &mut Ui, page: [f32; 2], w: f32, rows: &[Row], rh: f32, more: f32, at: usize, spots: &mut Vec<[f32; 4]>) -> Box {
    let tall = 86.0 + rh * (rows.len() - 1) as f32 + more;
    let (x, mut y, w) = (page[0] - 48.0 - w + 5.0, page[1] - 53.0 - tall, w - 10.0);
    ui.framed([x - 5.0, y - 5.0, w + 10.0, tall + 10.0], 8.0, PAPER, 5.0, INK);
    for (i, r) in rows.iter().enumerate() {
        let h = if i == 0 { 86.0 } else { rh };
        act(ui, [x, y, w, h], r, i == 0, i == at);
        spots.push([x, y, w, h]);
        y += h;
    }
    Box { x, y, w }
}
pub(super) fn act(ui: &mut Ui, [x, y, w, h]: [f32; 4], r: &Row, first: bool, on: bool) {
    let (bg, fg) = match (on, first) {
        (true, _) => (YELLOW, INK),
        (_, true) => (INK, PAPER),
        _ => (PAPER, INK),
    };
    ui.fill([x, y, w, h], if first { 3.0 } else { 0.0 }, bg);
    if first {
        ui.text(&r.name, x + 28.0, y, h, style(31.0, 750.0).wide(118.0), Left, fg);
        return chevron(ui, x + w - 41.0, y + h / 2.0 - 12.0, false, fg);
    }
    ui.fill([x, y, w, 2.0], 0.0, RULE);
    let Some(v) = &r.value else {
        return ui.text(&r.name, x + 28.0, y + 2.0, h - 2.0, style(27.0, 700.0), Left, fg);
    };
    let s = style(25.0, 700.0);
    ui.text(&r.name, x + 28.0, y + 2.0, h - 2.0, style(25.0, 500.0), Left, fg);
    ui.text(v, x + w - 28.0, y + 2.0, h - 2.0, s, Right, fg);
    if on {
        let vw = ui.width(v, &s);
        chevron(ui, x + w - 28.0 - vw - 24.0, y + h / 2.0 - 11.0, true, fg);
        chevron(ui, x + w - 20.0, y + h / 2.0 - 11.0, false, fg);
    }
}
/// A choice with its value, which is `vw` wide.
pub(super) fn line(ui: &mut Ui, [x, y, w, h]: [f32; 4], name: &str, value: &str, vw: f32, on: bool) {
    if on {
        ui.fill([x, y, w, h], 0.0, YELLOW);
    }
    ui.fill([x, y + h - 2.0, w, 2.0], 0.0, RULE);
    ui.text(name, x + 48.0, y, h - 2.0, style(25.0, 500.0), Left, INK);
    ui.text(value, x + w - 48.0, y, h - 2.0, style(25.0, 700.0), Right, INK);
    if on {
        let y = y + h / 2.0 - 13.0;
        chevron(ui, x + w - 48.0 - vw - 27.0, y, true, INK);
        chevron(ui, x + w - 32.0, y, false, INK);
    }
}
pub(super) fn plate(ui: &mut Ui, x: f32, y: f32, n: u8) {
    ui.framed([x, y, 46.0, 34.0], 6.0, WHITE, 3.0, INK);
    ui.text(&n.to_string(), x + 23.0, y, 34.0, style(23.0, 850.0).wide(88.0), Center, INK);
}
/// What the keys do, at the foot of a page.
pub(super) fn hints(ui: &mut Ui, x: f32, w: f32, h: f32, left: f32, gap: f32, list: &[(&[&str], &str)]) {
    ui.fill([x, h - 67.0, w, 3.0], 0.0, INK);
    let mut x = x + left;
    let s = style(22.0, 500.0);
    for (keys, what) in list {
        for k in *keys {
            x += key(ui, k, x, h - 49.0) + 4.0;
        }
        ui.text(what, x + 6.0, h - 49.0, 32.0, s, Left, INK);
        x += 6.0 + ui.width(what, &s) + gap;
    }
}
