//! The pages of a rally: its plan, the briefing before a stage, results, service, standings and the podium.
//! Measures and drawings are those of the original.
use super::front::{act, acts, head, hints, plate, tag, Box, DIM};
use super::*;
use crate::stage::Kind;
use crate::hud::nth;
use crate::map;
use crate::rally::{self, Rally, Row as Place, Run, Service, Stop, Who};
use crate::render::ui::Style;
use crate::service::{bill, Job, BUDGET, MAX_LATE, SLIDERS};
use crate::store::{tyres, Plan};

const OUT: Color = Color(0x6b7573, 1.0);
const LIGHT_SOFT: Color = Color(0xc3cbc7, 1.0);
const TINT: Color = Color(0xe3e7e2, 1.0);
/// Seconds of the penalty, as 1:20.
fn minutes(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
/// 08:48
pub(super) fn hour(min: u32) -> String {
    format!("{:02}:{:02}", min / 60 % 24, min % 60)
}
fn km(m: f64) -> String {
    format!("{:.2} km", m / 1000.0)
}
/// Without a sign, "12.3 s" or "2:08.4".
fn apart(s: f64) -> String {
    let t = gap(s.abs());
    format!("{}{}", &t[1..], if s.abs() < 59.95 { " s" } else { "" })
}
fn lower(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
}
fn upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
const fn cond(size: f32, weight: f32) -> Style {
    style(size, weight).wide(84.0)
}

/// What a drive did for the player's own best time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    pub before: Option<f64>,
    pub new: bool,
    /// The computer drove some of it.
    pub aided: bool,
}

/// A question over the page.
pub struct Ask {
    title: &'static str,
    text: String,
    yes: &'static str,
    no: &'static str,
    then: Act,
    /// 0 is no, 1 is yes.
    at: usize,
}

/// The crew's work, as long as its page is open.
#[derive(Default)]
pub struct Work {
    pub items: Vec<Job>,
    suggested: Vec<String>,
    pub repairs: Vec<String>,
    /// A slider that is being moved.
    held: bool,
    /// The first job on the page.
    from: usize,
}

impl Menu {
    /// The service page of the present rally.
    pub fn service(d: &Saved) -> Menu {
        let s = d.rally.as_ref().and_then(|r| r.at_service(&d.tyres));
        let Service { items, suggested, tyre } = s.unwrap_or(Service { items: vec![], suggested: vec![], tyre: String::new() });
        let at = if items.is_empty() { tyres(next(d).map_or(Kind::Gravel, |n| n.kind())).iter().position(|t| *t == tyre).unwrap_or(0) } else { 0 };
        Menu { at, work: Work { repairs: suggested.clone(), items, suggested, ..Work::default() }, ..Menu::new(Page::Service) }
    }
    pub fn results(record: Record) -> Menu {
        Menu { record, ..Menu::new(Page::Results) }
    }

    pub(super) fn ask(&mut self, title: &'static str, text: impl Into<String>, yes: &'static str, no: &'static str, then: Act) {
        self.asked = Some(Ask { title, text: text.into(), yes, no, then, at: 0 });
        self.spots.clear();
    }
    pub(super) fn answer(&mut self, k: Key) -> Option<Act> {
        let a = self.asked.as_mut()?;
        match k {
            Key::Left | Key::Right | Key::Up | Key::Down => a.at = matches!(k, Key::Right | Key::Down) as usize,
            Key::Ok => return self.asked.take().filter(|a| a.at == 1).map(|a| a.then),
            Key::Back => self.asked = None,
            _ => {}
        }
        None
    }
    pub(super) fn aim(&mut self, i: usize) {
        if let Some(a) = &mut self.asked {
            a.at = i;
        }
    }

    pub(super) fn let_go(&mut self) {
        self.work.held = false;
    }
    /// A slider that was clicked on one side.
    pub(super) fn slide(&mut self, up: bool, d: &mut Saved) -> Option<Act> {
        d.rally.as_mut()?.tune.step(self.at.checked_sub(self.work.items.len() + 3)?, if up { 1 } else { -1 }).then_some(Act::Changed)
    }
    /// Asked before a stage is given up.
    pub(super) fn give_up(&mut self, d: &Saved) {
        let text = match &d.rally {
            Some(r) if r.weekend && !r.last() => "The crew takes the car to service. You get the fastest time plus 5:00.",
            Some(r) if r.weekend => "It is the last stage. The rally ends here for you.",
            _ => "The run will not be timed.",
        };
        self.ask("Abandon this stage?", text, "Abandon", if self.parked { "Not yet" } else { "Drive on" }, Act::Leave);
    }

    pub(super) fn rally_rows(&self, d: &Saved) -> Vec<Row> {
        let v = |id, name: &'static str, v: &str| Row { id, name: name.into(), value: Some(v.into()), about: String::new() };
        let Some(r) = d.rally.as_ref().or(d.weekend.as_ref().filter(|_| self.page == Page::Weekend)) else {
            return match self.page {
                Page::Weekend => {
                    vec![row("begin", "Start the rally"), v("event", "Rally", &rally::event(&d.event).name), v("car", "Car", &car(&d.plan.car).name), v("level", "Rivals", &rally::level(&d.level).name)]
                }
                _ => vec![row("home", "Main menu")],
            };
        };
        let replay = self.replay.then(|| row("replay", "Watch replay"));
        match self.page {
            Page::Weekend => {
                let go = Row { name: format!("Continue at {}", r.stop().label).into(), ..row("continue", "") };
                vec![go, row("new", "Start a new rally")]
            }
            Page::Briefing => vec![row("go", "Drive to the start"), v("tyre", "Tyres", &TYRES[&r.tyre].name)],
            Page::Results => {
                let first = if r.can_rejoin() {
                    row("rejoin", "Rejoin with +5:00")
                } else {
                    row("next", if r.weekend { "Overall standings" } else { "Another stage" })
                };
                let stop = r.can_rejoin().then(|| row("stop", "Stop the rally here"));
                let again = (!r.weekend).then(|| row("again", "Drive it again"));
                [Some(first), replay, stop, again].into_iter().flatten().collect()
            }
            Page::Standings if r.done() => vec![row("podium", "Podium"), row("home", "Main menu")],
            Page::Standings => vec![row("service", "To service"), row("home", "Save and leave")],
            Page::Service => {
                let mut l: Vec<Row> = self.work.items.iter().map(|_| row("fix", "")).collect();
                l.extend([row("kind", ""), row("kind", ""), row("kind", "")]);
                l.extend(SLIDERS.iter().map(|s| Row { about: s.about.into(), ..row("set", s.name) }));
                l.push(row("leave", "Leave service"));
                l
            }
            _ => {
                let last = self.replay.then(|| row("replay", "Watch the last stage"));
                [Some(row("table", "Final classification")), last, Some(row("home", "Main menu"))].into_iter().flatten().collect()
            }
        }
    }

    /// A key on one of these pages.
    pub(super) fn rally_key(&mut self, k: Key, d: &mut Saved) -> Option<Act> {
        let rows = self.rally_rows(d);
        let n = rows.len();
        let id = rows.get(self.at).map_or("", |r| r.id);
        let by = if k == Key::Left { -1 } else { 1 };
        if self.page == Page::Service {
            let jobs = self.work.items.len();
            let left = self.at < jobs;
            if self.work.held {
                match k {
                    Key::Left | Key::Right => {
                        let r = d.rally.as_mut()?;
                        return r.tune.step(self.at - jobs - 3, by).then_some(Act::Changed);
                    }
                    Key::Ok | Key::Back => self.work.held = false,
                    Key::Up | Key::Down => {
                        self.work.held = false;
                        return self.rally_key(k, d);
                    }
                    _ => {}
                }
                return None;
            }
            match k {
                Key::Up if left => self.at = self.at.saturating_sub(1),
                Key::Down if left => self.at = (self.at + 1).min(jobs - 1),
                Key::Up => self.at = if self.at == jobs { n - 1 } else { self.at - 1 },
                Key::Down => self.at = if self.at == n - 1 { jobs } else { self.at + 1 },
                Key::Right if left => self.at = jobs + self.kinds(d).1,
                Key::Left if jobs > 0 && !left => self.at = self.work.from,
                Key::Defaults => self.work.repairs = self.work.suggested.clone(),
                Key::Ok => return self.work_on(id, d),
                _ => {}
            }
            return None;
        }
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            Key::Left | Key::Right | Key::Ok if rows[self.at].value.is_some() => {
                match id {
                    "event" => d.event = rally::next_event(&d.event, by),
                    "car" => d.plan.next_car(by),
                    "level" => d.level = rally::next_level(&d.level, by),
                    _ => {
                        let r = d.rally.as_mut()?;
                        let mut p: Plan = r.stop().plan(&r.car, &r.tyre);
                        p.next_tyre(by);
                        r.tyre = p.tyre.clone();
                        d.keep_tyre(&p.stage, &p.tyre);
                    }
                }
                return Some(Act::Changed);
            }
            Key::Ok => {
                match id {
                    "new" => self.ask("Start a new rally?", "The rally you are in will be lost.", "Start again", "Keep it", Act::Forget),
                    "stop" => self.ask("Stop the rally here?", "You will not be classified.", "Stop", "Back", Act::Next),
                    _ => {}
                }
                return match id {
                    "begin" => Some(Act::Rally),
                    "continue" => Some(Act::Continue),
                    "go" => Some(Act::Go),
                    "next" | "podium" | "service" => Some(Act::Next),
                    "table" => Some(Act::Table),
                    "rejoin" => Some(Act::Rejoin),
                    "again" => Some(Act::Again),
                    "replay" => Some(Act::Replay),
                    "home" => Some(Act::Home),
                    _ => None,
                };
            }
            Key::Back if self.page == Page::Weekend => self.back(),
            Key::Back if self.page == Page::Briefing => return Some(Act::Home),
            _ => {}
        }
        None
    }
    fn work_on(&mut self, id: &str, d: &mut Saved) -> Option<Act> {
        let jobs = self.work.items.len();
        match id {
            "fix" => {
                let id = &self.work.items[self.at].id;
                match self.work.repairs.iter().position(|r| r == id) {
                    Some(i) => _ = self.work.repairs.remove(i),
                    None => self.work.repairs.push(id.clone()),
                }
                None
            }
            "kind" => {
                let (course, t) = (next(d)?.leg.course.clone(), self.at - jobs);
                d.keep_tyre(&course, tyres(rally::kind(&course))[t]);
                Some(Act::Changed)
            }
            "set" => {
                self.work.held = true;
                None
            }
            _ => {
                let b = bill(&self.work.items, &self.work.repairs);
                if !b.allowed {
                    return Some(Act::TooLate);
                }
                if b.stops {
                    let left = self.work.items.iter().filter(|j| j.stops && !self.work.repairs.contains(&j.id));
                    let left: Vec<String> = left.map(|j| lower(&j.name)).collect();
                    self.ask("The car will not drive", format!("Not repaired: {}.", left.join(", ")), "Leave anyway", "Back", Act::Serviced);
                    return None;
                }
                Some(Act::Serviced)
            }
        }
    }
    /// The kind of road of the next stage, and which of its tyres is chosen.
    fn kinds(&self, d: &Saved) -> (Kind, usize) {
        let Some(n) = next(d) else { return (Kind::Gravel, 0) };
        let t = rally::tyre(&d.tyres, &n.leg.course, &n.leg.light);
        (n.kind(), tyres(n.kind()).iter().position(|x| *x == t).unwrap_or(0))
    }

    pub(super) fn draw_rally(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved) {
        self.spots.clear();
        self.tabs.clear();
        let r = d.rally.as_ref().or(d.weekend.as_ref().filter(|_| self.page == Page::Weekend));
        match (self.page, r) {
            (Page::Weekend, r) => self.plan(ui, page, d, r),
            (_, None) => {}
            (Page::Briefing, Some(r)) => self.briefing(ui, page, d, r),
            (Page::Results, Some(r)) => self.result(ui, page, d, r),
            (Page::Standings, Some(r)) => self.standings(ui, page, d, r),
            (Page::Service, Some(r)) => self.repairs(ui, page, d, r),
            (_, Some(r)) => self.podium(ui, page, d, r),
        }
    }

    /// The stages of the weekend.
    fn plan(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: Option<&Rally>) {
        let (w, h) = (1285.0, page[1]);
        let all = r.map_or_else(|| rally::stops(&rally::event(&d.event).legs), |r| r.stops.clone());
        sheet(ui, w, h);
        let long: f64 = all.iter().map(|s| s.length).sum();
        let facts = [
            vec![(format!("{} stages", all.len()), true), (format!(", {}", km(long)), false)],
            vec![(format!("{BUDGET} minutes of service between stages"), false)],
        ];
        let event = rally::event(r.map_or(&d.event, |r| &r.event));
        let y = head(ui, 0.0, w, &event.name, &facts);
        let x = [48.0, 138.0, 238.0, 613.0, 869.0, 1035.0, 1163.0];
        let th = cond(21.0, 500.0);
        for (i, t) in [(1, "First car"), (2, "Stage"), (3, "Conditions"), (4, "Height")] {
            ui.text(t, x[i], y, 39.0, th, Left, SOFT);
        }
        ui.text("Length", x[5] + 112.0, y, 39.0, th, Right, SOFT);
        ui.text(if r.is_some() { "You" } else { "" }, x[6] + 74.0, y, 39.0, th, Right, SOFT);
        ui.fill([0.0, y + 39.0, w, 3.0], 0.0, INK);
        let mut y = y + 42.0;
        let days = all.iter().enumerate().filter(|(i, s)| *i == 0 || all[i - 1].leg.day != s.leg.day).count();
        let rh = ((h - 67.0 - y - 52.0 * days as f32) / all.len() as f32).min(102.0);
        let (mut day, mut no) = ("", 0);
        for (i, s) in all.iter().enumerate() {
            if s.leg.day != day {
                day = &s.leg.day;
                ui.fill([0.0, y, w, 52.0], 0.0, Color([0xffe08a, 0xbfe0c1, 0xbcd9ea][no % 3], 1.0));
                ui.fill([0.0, y + 49.0, w, 3.0], 0.0, INK);
                ui.text(day, 48.0, y, 49.0, style(23.0, 750.0).wide(112.0), Left, INK);
                (y, no) = (y + 52.0, no + 1);
            }
            let now = r.is_some_and(|r| r.index == i);
            let (fg, soft) = if now { (PAPER, LIGHT_SOFT) } else { (INK, SOFT) };
            ui.fill([0.0, y, w, rh], 0.0, if now { INK } else { PAPER });
            ui.fill([0.0, y + rh - 1.5, w, 1.5], 0.0, if now { INK } else { RULE });
            let t = cond(26.0, 550.0);
            ui.text(&s.label, x[0], y, rh, cond(26.0, 800.0), Left, fg);
            ui.text(&hour(s.leg.clock), x[1], y, rh, t, Left, soft);
            let name = style(28.0, 750.0).wide(92.0);
            ui.text(&s.title, x[2], y, rh, name, Left, fg);
            if s.leg.power {
                let at = x[2] + ui.width(&s.title, &name) + 12.0;
                tag(ui, "Power stage", at, y + (rh - 38.0) / 2.0, 21.0);
            }
            ui.text(s.sky(), x[3], y, rh, t, Left, fg);
            if let Some(m) = map::ask(s.course(), s.leg.reverse) {
                let at = [x[4], y + (rh - 58.0) / 2.0, 150.0, 58.0];
                for (svg, c) in m.small().iter().zip([fg.fade(0.1), fg, RED]) {
                    ui.icon(svg, [0.0, 0.0, 150.0, 58.0], at, c);
                }
            }
            ui.text(&km(s.length), x[5] + 112.0, y, rh, t, Right, fg);
            let you = match r {
                Some(r) if i < r.results.len() => {
                    let me = r.result(i).rows.into_iter().find(|x| x.who.you());
                    me.and_then(|m| m.pos).map_or(String::new(), nth)
                }
                Some(_) if now => "Next".into(),
                _ => String::new(),
            };
            ui.text(&you, x[6] + 74.0, y, rh, cond(26.0, 750.0), Right, fg);
            y += rh;
        }
        let keys: &[(&[&str], &str)] = match r {
            Some(_) => &[(&["↑", "↓"], "Move"), (&["Enter"], "Select"), (&["Esc"], "Back")],
            None => &[(&["↑", "↓"], "Move"), (&["←", "→"], "Change"), (&["Esc"], "Back")],
        };
        hints(ui, 0.0, w, h, 48.0, 30.0, keys);
        let rows = self.rows(d);
        let s = style(23.0, 500.0);
        let text = match r {
            Some(r) => format!("{}, {} rivals.", car(&r.car).name, rally::level(&r.level).name),
            None => format!("{} {} Fourteen rivals, matched to your car.", event.about, rally::level(&d.level).about),
        };
        let lines = ui.lines(&text, &s, 474.0);
        let bold = if r.is_none() { 40.5 } else { 0.0 };
        let more = 38.0 + bold + 28.75 * lines.len() as f32;
        let Box { x, mut y, w } = acts(ui, page, 540.0, &rows, 70.0, more, self.at, &mut self.spots);
        ui.fill([x, y, w, 2.0], 0.0, RULE);
        y += 18.0;
        if r.is_none() {
            ui.text(&front::drive(&d.plan.car), x + 28.0, y, 32.5, style(26.0, 700.0), Left, INK);
            y += bold;
        }
        for l in lines {
            ui.text(&l, x + 28.0, y, 28.75, s, Left, SOFT);
            y += 28.75;
        }
    }

    fn briefing(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: &Rally) {
        let (w, h, s) = (895.0, page[1], r.stop());
        sheet(ui, w, h);
        let facts = if r.weekend {
            vec![vec![(s.label.clone(), true), (format!(" of {}", r.stops.len()), false)], vec![(s.leg.day.clone(), false)]]
        } else {
            vec![vec![("Single stage".into(), true)]]
        };
        let mut y = head(ui, 0.0, w, &s.title, &facts);
        let m = map::ask(s.course(), s.leg.reverse);
        let long = m.map_or(s.length, |m| m.length);
        let val = style(25.0, 700.0).wide(92.0);
        let cells = [
            ("Conditions", s.sky().to_string()),
            ("Air", format!("{} °C", s.temp).replace('-', "−")),
            ("Length", km(long)),
            ("Climb", m.map_or(String::new(), |m| format!("{:.0} m", m.up))),
        ];
        let first = f32::max(w / 4.0, 70.0 + ui.width(s.sky(), &val));
        for (i, (name, v)) in cells.iter().enumerate() {
            let x = if i == 0 { 26.0 } else { first + (i - 1) as f32 * (w - first) / 3.0 };
            if i > 0 {
                ui.fill([x, y, 2.0, 87.0], 0.0, RULE);
            }
            ui.text(name, x + 24.0 - (i == 0) as u8 as f32 * 2.0, y + 14.0, 25.0, style(20.0, 500.0), Left, SOFT);
            ui.text(v, x + 24.0 - (i == 0) as u8 as f32 * 2.0, y + 41.0, 31.0, val, Left, INK);
        }
        ui.fill([0.0, y + 87.0, w, 3.0], 0.0, INK);
        y += 90.0;
        let small = style(21.0, 500.0);
        for (t, x) in [("km", 34.0), ("Direction", 135.0), ("Watch for", 283.0)] {
            ui.text(t, x, y + 9.0, 26.0, small, Left, SOFT);
        }
        ui.fill([0.0, y + 44.0, w, 3.0], 0.0, INK);
        for x in [112.0, 260.0] {
            ui.fill([x, y, 3.0, 44.0], 0.0, INK);
        }
        y += 47.0;
        let notes = m.map_or(&[][..], |m| &m.watch);
        let rh = ((h - 67.0 - y) / (notes.len() + 1) as f32).min(132.0);
        for (s, c) in notes {
            ui.text(&format!("{:.2}", s / 1000.0), 56.0, y, rh - 2.0, style(29.0, 750.0).wide(88.0), Center, INK);
            use crate::pacenote::{sign, Kind};
            match c.kind {
                Kind::Sign(k) => ui.icon(&sign(k), [0.0, 0.0, 100.0, 100.0], [149.0, y + (rh - 78.0) / 2.0, 76.0, 76.0], INK),
                _ => {
                    let a = f32::min(100.0, rh - 14.0);
                    let t = m.unwrap().tulip(*s);
                    ui.icon(&t, [0.0, 0.0, 120.0, 120.0], [187.0 - a / 2.0, y + (rh - 2.0 - a) / 2.0, a, a], INK);
                }
            }
            let t = style(28.0, 650.0);
            let lines = ui.lines(&upper(&c.text), &t, w - 262.0 - 48.0);
            let mut ty = y + (rh - 2.0 - 35.0 * lines.len() as f32) / 2.0;
            for l in lines {
                ui.text(&l, 286.0, ty, 35.0, t, Left, INK);
                ty += 35.0;
            }
            ui.fill([0.0, y + rh - 2.0, w, 2.0], 0.0, INK);
            for x in [112.0, 260.0] {
                ui.fill([x, y, 2.0, rh], 0.0, INK);
            }
            y += rh;
        }
        let back = if r.weekend { "Leave rally" } else { "Back" };
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["Enter"], "Select"), (&["←", "→"], "Change"), (&["Esc"], back)]);

        let rows = self.rows(d);
        let (clock, no) = r.start();
        let t = r.target();
        let last = t.who.rsplit(' ').next().unwrap_or("");
        let mut list = vec![
            ("You start".to_string(), format!("{}, {} on the road", hour(clock / 60), nth(no))),
            (format!("Time to beat, {last}"), crate::hud::clock(t.times[3])),
            ("Podium".into(), crate::hud::clock(t.podium)),
        ];
        let best = d.best.get(&s.plan(&r.car, &r.tyre).key());
        list.extend(best.map(|b| ("Your best".into(), crate::hud::clock(b[3]))));
        let more = 106.0 + 10.0 + 54.0 * list.len() as f32 - 2.0;
        let Box { x, mut y, w } = acts(ui, page, 640.0, &rows, 72.0, more, self.at, &mut self.spots);
        let tyre = &TYRES[&r.tyre];
        let small = style(22.0, 500.0);
        ui.fill([x, y - 2.0, w, 2.0], 0.0, RULE);
        let mut ty = y;
        for l in ui.lines(&tyre.about, &small, w - 56.0) {
            ui.text(&l, x + 28.0, ty, 27.5, small, Left, SOFT);
            ty += 27.5;
        }
        let fit = rally::suggested(&s.leg.course, &s.leg.light);
        if fit != r.tyre {
            let tw = tag(ui, "Recommended", x + 28.0, ty + 3.0, 19.0);
            ui.text(&TYRES[fit].name, x + 28.0 + tw + 10.0, ty + 4.0, 30.0, small, Left, SOFT);
        }
        ui.fill([x, y + 103.0, w, 3.0], 0.0, INK);
        y += 110.0;
        table(ui, [x + 28.0, y, w - 56.0], &list.iter().map(|(a, b)| (a.as_str(), b.as_str(), INK)).collect::<Vec<_>>());
    }

    fn result(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: &Rally) {
        if !r.driven() {
            return;
        }
        let (w, h, s, o) = (1145.0, page[1], r.stop(), r.result(r.index));
        sheet(ui, w, h);
        let y = head(ui, 0.0, w, &s.title, &[vec![("Stage result".into(), false)], vec![(s.sky().into(), true)]]);
        let x = [48.0, 110.0, 176.0, 230.0, 681.0, 865.0, 993.0];
        let th = cond(21.0, 500.0);
        ui.text("No.", x[1] + 25.0, y, 39.0, th, Center, SOFT);
        ui.text("Crew", x[3], y, 39.0, th, Left, SOFT);
        ui.text("Car", x[4], y, 39.0, th, Left, SOFT);
        ui.text("Time", x[5] + 112.0, y, 39.0, th, Right, SOFT);
        ui.text("Gap", x[6] + 104.0, y, 39.0, th, Right, SOFT);
        ui.fill([0.0, y + 39.0, w, 3.0], 0.0, INK);
        let y = y + 42.0;
        let rh = ((h - 67.0 - y) / o.rows.len() as f32).min(58.0);
        for (i, p) in o.rows.iter().enumerate() {
            let y = y + i as f32 * rh;
            let (fg, soft) = entry(ui, [0.0, y, w, rh], p, p.of.time.is_none(), [x[0] + 46.0, x[1], x[2]]);
            crew(ui, &p.who, p.who.co, x[3], y, rh, 435.0, fg, soft);
            match p.of.time {
                Some(t) => {
                    ui.text(p.who.car, x[4], y, rh, cond(25.0, 550.0), Left, soft);
                    ui.text(&clock(t), x[5] + 112.0, y, rh, style(26.0, 750.0).wide(92.0), Right, fg);
                    if p.pos != Some(1) {
                        ui.text(&gap(p.gap), x[6] + 104.0, y, rh, cond(25.0, 550.0), Right, fg);
                    }
                }
                None => {
                    let why = p.of.reason.as_deref().map_or(String::new(), |t| format!(", {}", lower(t)));
                    ui.text(&format!("Retired{why}"), x[6] + 104.0, y, rh, style(24.0, 550.0).wide(92.0), Right, fg);
                }
            }
        }
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["Enter"], "Select"), (&["H"], "Hide interface")]);

        // Your own drive, above on the right.
        let Some(me) = o.rows.iter().find(|p| p.who.you()) else { return };
        let small = style(25.0, 500.0);
        let price = "The crew takes the car to service. For this stage you get the fastest time plus 5:00.";
        let price = if r.can_rejoin() { ui.lines(price, &small, 594.0) } else { vec![] };
        let mut facts: Vec<(&str, String, Color)> = vec![];
        if me.of.penalty > 0.0 {
            facts.push(("Penalties", format!("{:.0} s, {}", me.of.penalty, faults(&me.of)), RED));
        }
        let speed = |v: f64| if d.settings.mph { format!("{:.0} mph", v * 2.23694) } else { format!("{:.0} km/h", v * 3.6) };
        if me.of.top_speed > 1.0 {
            facts.push(("Top speed", speed(me.of.top_speed), INK));
            facts.push(("Average", speed(me.of.average), INK));
        }
        if let (false, Some(t)) = (self.record.new, self.record.before) {
            facts.push(("Your best", clock(t), INK));
        }
        if self.record.aided {
            facts.push(("The computer drove", "Not kept as your best".into(), INK));
        }
        let long = if price.is_empty() { 0.0 } else { 41.0 + 33.75 * price.len() as f32 };
        let tall = 69.0 + 38.0 + 56.0 * o.lines.len() as f32 + long + if facts.is_empty() { 0.0 } else { 11.0 + 54.0 * facts.len() as f32 };
        let (x, mut y, w) = (page[0] - 48.0 - 655.0, 53.0, 650.0);
        ui.framed([x - 5.0, y - 5.0, w + 10.0, tall + 10.0], 8.0, PAPER, 5.0, INK);
        let title = me.pos.map_or("You did not finish".into(), |p| format!("You finished {}", nth(p)));
        ui.text(&title, x + 28.0, y, 66.0, style(27.0, 750.0).wide(112.0), Left, INK);
        if let (true, Some(t)) = (self.record.new, me.of.time) {
            let t = self.record.before.map_or("Your first time here".into(), |b| format!("Your best by {:.1} s", b - t));
            let tw = ui.width(&t, &style(21.0, 750.0).wide(92.0)) + 28.0;
            tag(ui, &t, x + w - 28.0 - tw, y + 14.0, 21.0);
        }
        ui.fill([x, y + 66.0, w, 3.0], 0.0, INK);
        y += 69.0;
        let ends = [x + 404.0, x + 532.0, x + 622.0];
        for (t, e) in ["You", "To leader", "Place"].iter().zip(ends) {
            ui.text(t, e, y, 35.0, style(21.0, 500.0), Right, SOFT);
        }
        ui.fill([x, y + 35.0, w, 3.0], 0.0, INK);
        y += 38.0;
        for (i, l) in o.lines.iter().enumerate() {
            let plain = style(24.0, 500.0);
            let bold = style(24.0, 700.0);
            let name = if l.finish { "Finish".into() } else { format!("Split {}", i + 1) };
            let s = if l.finish { bold } else { plain };
            ui.text(&name, x + 28.0, y, 54.5, s, Left, INK);
            if l.fastest {
                let nw = ui.width(&name, &s);
                tag(ui, "Fastest sector", x + 36.0 + nw, y + 10.0, 19.0);
            }
            if let Some(t) = l.time {
                ui.text(&clock(t), ends[0], y, 54.5, bold, Right, INK);
            }
            if let Some(g) = l.diff {
                ui.text(&gap(g), ends[1], y, 54.5, bold, Right, if g < 0.0 { GREEN } else if g > 0.0 { RED } else { INK });
            }
            if let Some(p) = l.pos {
                ui.text(&nth(p), ends[2], y, 54.5, plain, Right, INK);
            }
            if i + 1 < o.lines.len() {
                ui.fill([x, y + 54.5, w, 1.5], 0.0, RULE);
            }
            y += 56.0;
        }
        if !price.is_empty() {
            ui.fill([x, y, w, 3.0], 0.0, INK);
            for (i, l) in price.iter().enumerate() {
                ui.text(l, x + 28.0, y + 21.0 + i as f32 * 33.75, 33.75, small, Left, INK);
            }
            y += long;
        }
        if !facts.is_empty() {
            ui.fill([x, y, w, 3.0], 0.0, INK);
            table(ui, [x + 28.0, y + 7.0, w - 56.0], &facts.iter().map(|f| (f.0, f.1.as_str(), f.2)).collect::<Vec<_>>());
        }
        acts(ui, page, 470.0, &self.rows(d), 70.0, 0.0, self.at, &mut self.spots);
    }

    fn standings(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: &Rally) {
        let t = r.results.len();
        if t == 0 {
            return;
        }
        let (end, h) = (r.done(), page[1]);
        let cars = t < 5;
        let all = if end { r.end().0 } else { r.overall(t - 1) };
        let w = if end { 970.0 } else if cars { 1075.0 } else { 930.0 } + t as f32 * 100.0;
        sheet(ui, w, h);
        let y = if end {
            head(ui, 0.0, w, "Final classification", &[])
        } else {
            let left = r.stops.len() - t;
            let word = if left == 1 { " stage to go" } else { " stages to go" };
            head(ui, 0.0, w, &format!("Overall after SS{t}"), &[vec![(left.to_string(), true), (word.into(), false)]])
        };
        // From the right: points, gap, total, the stages.
        let mut e = w - 48.0;
        let points = e;
        e -= if end { 90.0 } else { 0.0 };
        let (gaps, total) = (e, e - 128.0);
        let stage = |k: usize| total - 134.0 - (t - 1 - k) as f32 * 100.0;
        let no = if end { 110.0 } else { 186.0 };
        let x = [94.0, no, no + 66.0, no + 120.0];
        let th = cond(21.0, 500.0);
        ui.text("No.", x[1] + 25.0, y, 39.0, th, Center, SOFT);
        ui.text("Crew", x[3], y, 39.0, th, Left, SOFT);
        for k in 0..t {
            ui.text(&format!("SS{}", k + 1), stage(k), y, 39.0, th, Right, SOFT);
        }
        ui.text("Total", total, y, 39.0, th, Right, SOFT);
        ui.text("Gap", gaps, y, 39.0, th, Right, SOFT);
        ui.text(if end { "Points" } else { "" }, points, y, 39.0, th, Right, SOFT);
        ui.fill([0.0, y + 39.0, w, 3.0], 0.0, INK);
        let y = y + 42.0;
        let rh = ((h - 67.0 - y) / all.len() as f32).min(58.0);
        for (i, p) in all.iter().enumerate() {
            let y = y + i as f32 * rh;
            let (fg, soft) = entry(ui, [0.0, y, w, rh], p, p.of.time.is_none(), [x[0], x[1], x[2]]);
            if !end && p.of.moved != 0 {
                let up = p.of.moved > 0;
                let c = match (up, p.who.you()) {
                    (true, false) => GREEN,
                    (false, false) => RED,
                    (true, true) => Color(0x58d794, 1.0),
                    (false, true) => Color(0xff8c86, 1.0),
                };
                let d = if up { "M8 0L16 11H0z" } else { "M8 11L16 0H0z" };
                ui.icon(&format!(r#"<path d="{d}" fill="currentColor"/>"#), [0.0, 0.0, 16.0, 11.0], [110.0, y + rh / 2.0 - 6.0, 16.0, 11.0], c);
                ui.text(&p.of.moved.abs().to_string(), 131.0, y, rh, cond(22.0, 700.0), Left, c);
            }
            let room = stage(0) - 100.0 - x[3];
            crew(ui, &p.who, if cars { p.who.car } else { "" }, x[3], y, rh, room, fg, soft);
            for (k, t) in p.of.times.iter().enumerate() {
                if let Some(t) = t {
                    ui.text(&clock(*t), stage(k), y, rh, style(23.0, 600.0).wide(76.0), Right, soft);
                }
            }
            match (p.of.time, &p.of.stopped) {
                (Some(t), _) => {
                    ui.text(&clock(t), total, y, rh, style(26.0, 750.0).wide(92.0), Right, fg);
                    if p.pos != Some(1) {
                        ui.text(&gap(p.gap), gaps, y, rh, cond(25.0, 550.0), Right, fg);
                    }
                    if end && p.of.points > 0 {
                        ui.text(&p.of.points.to_string(), points, y, rh, cond(25.0, 700.0), Right, fg);
                    }
                }
                (None, s) => {
                    let s = s.as_ref().map_or("", |s| s.0.as_str());
                    ui.text(&format!("Retired, {s}"), points, y, rh, style(24.0, 550.0).wide(92.0), Right, fg);
                }
            }
        }
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["Enter"], "Select"), (&["H"], "Hide interface")]);
        let room = (page[0] - w - 5.0 - 96.0).min(470.0);
        acts(ui, page, room, &self.rows(d), 70.0, 0.0, self.at, &mut self.spots);
    }

    fn repairs(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: &Rally) {
        let Some(next) = next(d) else { return };
        let (w, h, jobs) = (755.0, page[1], self.work.items.len());
        let b = bill(&self.work.items, &self.work.repairs);
        sheet(ui, w, h);
        let after = |a: &str, b: &str| vec![(format!("{a} "), false), (b.to_string(), true)];
        let mut y = head(ui, 0.0, w, "Service", &[after("After", &r.stop().label), after("Next", &next.title)]);

        // The time it takes.
        let s = style(24.0, 500.0);
        let (ty, th) = (y + 20.0, 55.0);
        if b.stops {
            let s = style(26.0, 750.0);
            let tw = ui.width("The car will not drive", &s) + 34.0;
            ui.framed([48.0, ty + 8.0, tw, 43.0], 6.0, RED, 3.0, INK);
            ui.text("The car will not drive", 65.0, ty + 7.0, 43.0, s, Left, WHITE);
        } else if b.late > 0 {
            let t = format!("{} min late: ", b.late);
            ui.text(&t, 48.0, ty + 4.0, th, s, Left, INK);
            let at = 48.0 + ui.width(&t, &s);
            ui.text(&format!("+{}", minutes(b.penalty)), at, ty + 4.0, th, style(26.0, 700.0), Left, RED);
        } else {
            ui.text(&format!("{} min left", b.left), 48.0, ty + 4.0, th, s, Left, INK);
        }
        let c = if b.late > 0 { RED } else { INK };
        let of = format!("of {BUDGET} min");
        let s = style(26.0, 600.0);
        ui.text(&of, w - 48.0, ty + 4.0, th, s, Right, c);
        let at = w - 48.0 - ui.width(&of, &s) - 10.0;
        ui.text(&b.used.to_string(), at, ty, th, style(44.0, 800.0).wide(112.0).space(-0.02), Right, c);
        y += 87.0;
        let all = (BUDGET + MAX_LATE) as f32;
        let px = |m: f32| 48.0 + m / all * (w - 96.0);
        let mut m = 0.0;
        for j in self.work.items.iter().filter(|j| self.work.repairs.contains(&j.id)) {
            let (from, to) = (m, f32::min(m + j.minutes as f32, all));
            m += j.minutes as f32;
            let half = BUDGET as f32;
            for (a, b, c) in [(from, to.min(half), INK), (from.max(half), to, RED)] {
                if b > a {
                    ui.fill([px(a) + 1.0, y + 2.0, px(b) - px(a) - 2.0, 28.0], 0.0, c);
                }
            }
        }
        ui.fill([48.0, y + 31.5, w - 96.0, 3.0], 0.0, INK);
        for i in 0..=BUDGET + MAX_LATE {
            let (tall, wide) = if i % 10 == 0 { (11.0, 2.5) } else if i % 5 == 0 { (8.0, 2.5) } else { (4.0, 1.5) };
            ui.fill([px(i as f32) - wide / 2.0, y + 33.0, wide, tall], 0.0, INK);
            if i % 10 == 0 {
                let a = if i == 0 { Left } else { Center };
                ui.text(&i.to_string(), px(i as f32), y + 42.0, 21.0, style(17.0, 600.0).wide(92.0), a, INK);
            }
        }
        ui.fill([px(BUDGET as f32) - 2.0, y, 4.0, 44.0], 0.0, RED);
        ui.fill([0.0, y + 76.0, w, 3.0], 0.0, INK);
        y += 79.0;

        if jobs == 0 {
            let s = style(27.0, 500.0);
            for (i, l) in ui.lines("Nothing to repair. The crew checks the bolts and washes the lamps.", &s, w - 96.0).iter().enumerate() {
                ui.text(l, 48.0, y + 34.0 + i as f32 * 33.75, 33.75, s, Left, INK);
            }
        }
        let foot = if jobs > 0 { h - 67.0 } else { h };
        let rh = ((foot - y) / (jobs + 1) as f32).clamp(78.0, 96.0);
        let fit = (((foot - y) / rh) as usize).max(1);
        if self.at < jobs {
            self.work.from = self.work.from.clamp((self.at + 1).saturating_sub(fit), self.at);
        }
        for i in 0..jobs {
            if i < self.work.from || i >= self.work.from + fit {
                self.spots.push([0.0; 4]);
                continue;
            }
            let j = &self.work.items[i];
            let y = y + (i - self.work.from) as f32 * rh;
            let (on, sel) = (i == self.at, self.work.repairs.contains(&j.id));
            if on {
                ui.fill([0.0, y, w, rh], 0.0, YELLOW);
            }
            ui.fill([0.0, y + rh - 2.0, w, 2.0], 0.0, RULE);
            let mid = y + (rh - 2.0) / 2.0;
            ui.framed([48.0, mid - 21.0, 42.0, 42.0], 6.0, WHITE, 4.0, INK);
            if sel {
                let tick = r#"<path d="M6 21l10 10L35 9" fill="none" stroke="currentColor" stroke-width="7"/>"#;
                ui.icon(tick, [0.0, 0.0, 40.0, 40.0], [56.0, mid - 13.0, 26.0, 26.0], INK);
            }
            let icon = if j.id.starts_with("corner_") { "suspension" } else { &j.id };
            ui.icon(&symbol(icon), [0.0, 0.0, 100.0, 100.0], [120.0, mid - 27.0, 54.0, 54.0], INK);
            let name = style(27.0, 700.0);
            ui.text(&j.name, 194.0, mid - 31.0, 33.75, name, Left, INK);
            let state = if j.stops { style(23.0, 650.0) } else { style(23.0, 500.0) };
            let nw = ui.width(&j.name, &name);
            ui.text(&j.state, 208.0 + nw, mid - 30.0, 33.75, state, Left, if j.stops { RED } else { INK });
            ui.text(&j.effect, 194.0, mid + 3.0, 27.5, style(22.0, 500.0), Left, if on { DIM } else { SOFT });
            let s = style(21.0, 500.0);
            ui.text("min", w - 48.0, mid - 16.0, 39.0, s, Right, INK);
            let mw = ui.width("min", &s) + 8.0;
            ui.text(&j.minutes.to_string(), w - 48.0 - mw, mid - 19.0, 39.0, style(31.0, 800.0).wide(92.0), Right, INK);
            self.spots.push([0.0, y, w, rh]);
        }
        if jobs > fit {
            let (track, k) = (foot - y, (foot - y) / jobs as f32);
            ui.fill([w - 14.0, y, 14.0, track], 0.0, TINT);
            ui.fill([w - 11.0, y + self.work.from as f32 * k, 8.0, fit as f32 * k], 4.0, SOFT);
        }
        if jobs > 0 {
            hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["Enter"], "Repair"), (&["X"], "Best plan"), (&["→"], "Tyres, setup")]);
            self.damage(ui, [w + 5.0, h], page[0] - 680.0 - w - 5.0, &r.car);
        }

        // The car, on the right.
        let (x, w) = (page[0] - 675.0, 675.0);
        ui.fill([x - 5.0, 0.0, 5.0, h], 0.0, INK);
        ui.fill([x, 0.0, w, h], 0.0, PAPER);
        let title = style(27.0, 750.0).wide(112.0).space(-0.005);
        ui.text(&format!("Tyres for {}, {}", next.label, lower(next.sky())), x + 40.0, 42.0, 30.0, title, Left, INK);
        ui.fill([x, 82.0, w, 3.0], 0.0, INK);
        let mut y = 85.0;
        let (snow, chosen) = self.kinds(d);
        let fit = rally::suggested(&next.leg.course, &next.leg.light);
        for (i, id) in tyres(snow).iter().enumerate() {
            if self.at == jobs + i {
                ui.fill([x, y, w, 58.0], 0.0, YELLOW);
            }
            ui.fill([x, y + 56.0, w, 2.0], 0.0, RULE);
            ui.framed([x + 40.0, y + 12.0, 32.0, 32.0], 16.0, INK.fade(0.0), 4.0, INK);
            if i == chosen {
                ui.fill([x + 49.0, y + 21.0, 14.0, 14.0], 7.0, INK);
            }
            ui.text(&TYRES[*id].name, x + 96.0, y, 56.0, style(25.0, 650.0), Left, INK);
            if *id == fit && i != chosen {
                let tw = ui.width("Recommended", &style(21.0, 750.0).wide(92.0)) + 28.0;
                tag(ui, "Recommended", x + w - 40.0 - tw, y + 9.0, 21.0);
            }
            self.spots.push([x, y, w, 58.0]);
            y += 58.0;
        }
        ui.text("Setup", x + 40.0, y + 26.0, 30.0, title, Left, INK);
        ui.fill([x, y + 66.0, w, 3.0], 0.0, INK);
        y += 69.0;
        let foot = h - 67.0 - 84.0 - 94.0;
        let rh = ((foot - y) / 4.0).min(104.0);
        for (i, s) in SLIDERS.iter().enumerate() {
            let on = self.at == jobs + 3 + i;
            if on {
                ui.fill([x, y, w, rh], 0.0, YELLOW);
            }
            ui.fill([x, y + rh - 2.0, w, 2.0], 0.0, RULE);
            if on && self.work.held {
                ui.framed([x, y, w, rh], 0.0, INK.fade(0.0), 6.0, INK);
            }
            let t = y + (rh - 65.0) / 2.0 - 1.0;
            ui.text(s.name, x + 40.0, t, 31.0, style(25.0, 500.0), Left, INK);
            ui.text(&r.tune.show(i), x + w - 40.0, t, 31.0, style(25.0, 700.0), Right, INK);
            let (t, soft) = (t + 37.0, if on { INK } else { SOFT });
            ui.text(s.low, x + 40.0, t, 26.0, style(21.0, 500.0), Left, soft);
            ui.text(s.high, x + w - 40.0, t, 26.0, style(21.0, 500.0), Right, soft);
            let (x0, long) = (x + 130.0, w - 260.0);
            ui.fill([x0, t + 11.5, long, 3.0], 0.0, INK);
            for k in 0..9 {
                ui.fill([x0 + (long - 2.5) * k as f32 / 8.0, t, 2.5, 26.0], 0.0, INK);
            }
            let v = (r.tune.get(i) + 4) as f32 / 8.0;
            ui.framed([x0 + (long - 2.5) * v - 6.0, t - 1.0, 14.0, 28.0], 4.0, RED, 3.0, INK);
            self.spots.push([x, y, w, rh]);
            y += rh;
        }
        let about = match self.at {
            i if i < jobs => {
                let j = &self.work.items[i];
                if j.stops {
                    "The car needs this to drive."
                } else if j.weight >= 40.0 {
                    "Better not to start the stage like this."
                } else if j.weight >= 10.0 {
                    "The car drives like this, but worse."
                } else {
                    "It can stay as it is."
                }
            }
            i if i < jobs + 3 => &TYRES[tyres(snow)[i - jobs]].about,
            i if i < jobs + 7 => SLIDERS[i - jobs - 3].about,
            _ => "Every minute over 30 costs ten seconds. More than 15 minutes late is not allowed.",
        };
        ui.fill([x, foot, w, 94.0], 0.0, TINT);
        ui.fill([x, foot, w, 3.0], 0.0, INK);
        let s = style(23.0, 500.0);
        for (i, l) in ui.lines(about, &s, w - 80.0).iter().enumerate() {
            ui.text(l, x + 40.0, foot + 18.0 + i as f32 * 30.0, 30.0, s, Left, INK);
        }
        let y = foot + 94.0;
        let (bg, fg) = if self.at == jobs + 7 { (YELLOW, INK) } else { (INK, PAPER) };
        ui.fill([x, y, w, 84.0], 0.0, bg);
        let t = match (b.allowed, b.late) {
            (false, _) => "Too late, drop a repair".into(),
            (_, 0) => "Leave service".into(),
            _ => format!("Leave service, +{}", minutes(b.penalty)),
        };
        ui.text(&t, x + 40.0, y, 84.0, style(31.0, 750.0).wide(118.0), Left, fg);
        chevron(ui, x + w - 53.0, y + 30.0, false, fg);
        self.spots.push([x, y, w, 84.0]);
        let slider = (jobs + 3..jobs + 7).contains(&self.at);
        let mut keys: Vec<(&[&str], &str)> = if self.work.held {
            vec![(&["←", "→"], "Change"), (&["Enter"], "Done")]
        } else {
            vec![(&["Enter"], if slider { "Change" } else { "Select" })]
        };
        if jobs > 0 && !self.work.held {
            keys.push((&["←"], "Repairs"));
        }
        hints(ui, x, w, h, 36.0, 20.0, &keys);
    }

    /// The car from above with what is broken.
    fn damage(&self, ui: &mut Ui, [x, h]: [f32; 2], w: f32, id: &str) {
        let mw = (w - 36.0).min(800.0);
        let mh = mw * 228.0 / 440.0;
        let y = h - mh - 79.0;
        ui.fill([x, y, w, h - y], 0.0, PAPER);
        ui.fill([x, y, w, 5.0], 0.0, INK);
        let (view, at) = ([0.0, 6.0, 440.0, 228.0], [x + (w - mw) / 2.0, y + 23.0, mw, mh]);
        let edge = |d: &str, w: f32| format!(r#"<g fill="none" stroke="currentColor" stroke-width="{w}" stroke-linejoin="round">{d}</g>"#);
        let hull = r#"<path d="M58 49H392Q420 53 424 84V156Q420 187 392 191H58Q22 189 17 156V84Q22 51 58 49z"/>"#;
        ui.icon(&format!(r#"<g fill="currentColor">{hull}</g>"#), view, at, WHITE);
        ui.icon(&edge(hull, 3.0), view, at, INK);
        // With the engine behind the seats it is drawn there, and the tank in front.
        let behind = crate::data::structure(id).parts.get("engine").is_some_and(|e| e.bounds.min[2] < 0.0);
        for (id, shape, wire) in PARTS {
            let aside = match id {
                "engine" | "airbox" | "gearbox" if behind => 200,
                "fuel_cell" if behind => -272,
                _ => 0,
            };
            let moved = format!(r#"<g transform="translate({aside} 0)">{shape}</g>"#);
            let shape = if aside == 0 { shape } else { moved.as_str() };
            let wire = if behind && id == "driveline" { "" } else { wire };
            let job = self.work.items.iter().enumerate().find(|j| j.1.id == id);
            let fixed = job.is_some_and(|j| self.work.repairs.contains(&j.1.id));
            let here = job.is_some_and(|j| j.0 == self.at);
            let small = job.is_some_and(|j| j.1.k < 0.35);
            let grey = Color(0x9aa5a0, 1.0);
            let (fill, rim, wires, thick) = match job {
                Some(_) if here => (YELLOW, INK, INK, 7.0),
                Some(_) if fixed => (if small { Color(0x7fbe99, 1.0) } else { GREEN }, WHITE, GREEN, 5.0),
                Some(_) => (if small { Color(0xe58a8e, 1.0) } else { RED }, WHITE, RED, 5.0),
                None => (PAPER, grey, grey, 5.0),
            };
            if id == "steering" {
                ui.icon(r#"<circle cx="226" cy="143" r="21" fill="currentColor"/>"#, view, at, WHITE);
            }
            if !wire.is_empty() {
                ui.icon(&edge(wire, thick), view, at, wires);
            }
            if !shape.is_empty() {
                ui.icon(&format!(r#"<g fill="currentColor">{shape}</g>"#), view, at, fill);
                ui.icon(&edge(shape, if here { 4.0 } else { 2.0 }), view, at, rim);
            }
        }
        let s = style(22.0, 500.0);
        let (a, b) = (ui.width("Broken", &s), ui.width("Gets repaired", &s));
        let mut kx = x + (w - a - b - 90.0) / 2.0;
        for (t, tw, c) in [("Broken", a, RED), ("Gets repaired", b, GREEN)] {
            ui.fill([kx, h - 40.0, 20.0, 20.0], 4.0, c);
            ui.text(t, kx + 30.0, h - 44.0, 28.0, s, Left, INK);
            kx += 60.0 + tw;
        }
    }

    fn podium(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, r: &Rally) {
        let (all, power) = r.end();
        let me = all.iter().find(|p| p.who.you());
        let place = me.and_then(|m| m.pos);
        let title = match place {
            Some(1) => "You won the rally".into(),
            Some(p) => format!("You finished {}", nth(p)),
            None => "You did not finish".into(),
        };
        let mut text = vec![];
        if let (Some(m), Some(p)) = (me, place) {
            let far = if p == 1 {
                format!("{} ahead of {}", apart(all[1].gap), all[1].who.driver)
            } else {
                format!("{} behind {}", apart(m.gap), all[0].who.driver)
            };
            let wins = match m.of.wins {
                0 => String::new(),
                1 => ", 1 stage win".into(),
                n => format!(", {n} stage wins"),
            };
            text.push(format!("{far}. {} points{wins}.", m.of.points));
        } else if let Some((stage, why)) = me.and_then(|m| m.of.stopped.as_ref()) {
            text.push(format!("Stopped on {stage}: {}.", lower(why)));
        }
        text.extend(power.first().map(|(who, t, p)| format!("Power stage: {}, {}, +{p} points.", who.driver, clock(*t))));
        let (big, s) = (style(40.0, 800.0).wide(125.0).space(-0.015), style(25.0, 500.0));
        let lines: Vec<(bool, String)> =
            text.iter().flat_map(|t| ui.lines(t, &s, 690.0).into_iter().enumerate().map(|(i, l)| (i == 0, l)).collect::<Vec<_>>()).collect();
        let wide = ui.width(&title, &big);
        let wide = lines.iter().map(|l| ui.width(&l.1, &s)).fold(wide, f32::max);
        let tall = 41.6 + lines.iter().map(|l| if l.0 { 41.25 } else { 31.25 }).sum::<f32>();
        ui.framed([48.0, 48.0, wide + 70.0, tall + 56.0], 8.0, PAPER, 5.0, INK);
        ui.text(&title, 83.0, 75.0, 41.6, big, Left, INK);
        let mut y = 75.0 + 41.6;
        for (first, l) in &lines {
            y += if *first { 10.0 } else { 0.0 };
            ui.text(l, 83.0, y, 31.25, s, Left, SOFT);
            y += 31.25;
        }

        let rows = self.rows(d);
        let tall = f32::max(231.0, 91.0 + 70.0 * (rows.len() - 1) as f32);
        let y = page[1] - tall;
        ui.fill([0.0, y, page[0], tall], 0.0, PAPER);
        ui.fill([0.0, y, page[0], 5.0], 0.0, INK);
        let w = (page[0] - 480.0) / 3.0;
        for (i, p) in all.iter().take(3).enumerate().filter(|p| p.1.pos.is_some()) {
            let x = i as f32 * w;
            ui.fill([x + w - 3.0, y, 3.0, tall], 0.0, INK);
            let c = if p.who.you() { RED } else { INK };
            ui.text(&(i + 1).to_string(), x + 48.0, y + 40.0, 114.0, style(142.0, 900.0).wide(88.0).space(-0.04), Left, c);
            let (x, mut y) = (x + 184.0, y + 31.0);
            let name = style(32.0, 750.0).wide(112.0).space(-0.005);
            for l in ui.lines(p.who.driver, &name, w - 184.0 - 37.0) {
                ui.text(&l, x, y, 34.6, name, Left, INK);
                y += 34.6;
            }
            y += 4.0;
            let after = if p.who.you() {
                plate(ui, x, y, p.who.num);
                58.0
            } else {
                flag(ui, p.who.nat, x, y + 3.0);
                48.0
            };
            let co = if p.who.co.is_empty() { p.who.car } else { p.who.co };
            ui.text(co, x + after, y, 31.0, style(23.0, 500.0), Left, SOFT);
            y += if p.who.you() { 38.0 } else { 33.0 };
            let t = if i > 0 { gap(p.gap) } else { p.of.time.map_or(String::new(), clock) };
            ui.text(&t, x, y, 32.5, style(26.0, 700.0), Left, INK);
        }
        let mut y = y + 5.0;
        for (i, r) in rows.iter().enumerate() {
            let rh = if i == 0 { 86.0 } else { 70.0 };
            act(ui, [page[0] - 480.0, y, 480.0, rh], r, i == 0, i == self.at);
            self.spots.push([page[0] - 480.0, y, 480.0, rh]);
            y += rh;
        }
    }

    /// The question over everything.
    pub(super) fn draw_question(&mut self, ui: &mut Ui, page: [f32; 2]) {
        let Some(a) = &self.asked else { return };
        ui.fill([0.0, 0.0, page[0], page[1]], 0.0, Color(0x0a0e10, 0.55));
        let s = style(25.0, 500.0);
        let lines = ui.lines(&a.text, &s, 670.0);
        let tall = 32.0 + 37.4 + 44.0 + 33.75 * lines.len() as f32 + 3.0 + 76.0;
        let (x, y) = ((page[0] - 750.0) / 2.0, (page[1] - tall) / 2.0);
        ui.framed([x - 5.0, y - 5.0, 760.0, tall + 10.0], 10.0, PAPER, 5.0, INK);
        ui.text(a.title, x + 40.0, y + 32.0, 37.4, style(34.0, 750.0).wide(112.0).space(-0.005), Left, INK);
        for (i, l) in lines.iter().enumerate() {
            ui.text(l, x + 40.0, y + 83.4 + i as f32 * 33.75, 33.75, s, Left, INK);
        }
        let y = y + tall - 76.0;
        ui.fill([x, y - 3.0, 750.0, 3.0], 0.0, INK);
        self.spots.clear();
        for (i, t) in [a.no, a.yes].iter().enumerate() {
            let x = x + i as f32 * 376.5;
            if a.at == i {
                ui.fill([x, y, 373.5, 76.0], 5.0, YELLOW);
            }
            ui.text(t, x + 40.0, y, 76.0, style(26.0, 700.0), Left, INK);
            self.spots.push([x, y, 373.5, 76.0]);
        }
        ui.fill([x + 373.5, y, 3.0, 76.0], 0.0, INK);
    }
}

/// The stage after the present one.
fn next(d: &Saved) -> Option<&Stop> {
    d.rally.as_ref().and_then(|r| r.stops.get(r.index + 1))
}
fn sheet(ui: &mut Ui, w: f32, h: f32) {
    ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
    ui.fill([w, 0.0, 5.0, h], 0.0, INK);
}
/// Lines of a name and what it is, at both ends.
fn table(ui: &mut Ui, [x, y, w]: [f32; 3], list: &[(&str, &str, Color)]) {
    for (i, (name, v, c)) in list.iter().enumerate() {
        let y = y + i as f32 * 54.0;
        ui.text(name, x, y + 11.0, 30.0, style(24.0, 500.0), Left, INK);
        ui.text(v, x + w, y + 11.0, 30.0, style(24.0, 700.0), Right, *c);
        if i + 1 < list.len() {
            ui.fill([x, y + 52.0, w, 2.0], 0.0, RULE);
        }
    }
}
/// A line of a timing sheet with position, number and flag. Returns the colours to go on with.
fn entry<T>(ui: &mut Ui, r: [f32; 4], p: &Place<T>, out: bool, [pos, num, nat]: [f32; 3]) -> (Color, Color) {
    let (you, [x, y, w, h]) = (p.who.you(), r);
    if you {
        ui.fill(r, 0.0, INK);
    } else {
        ui.fill([x, y + h - 1.5, w, 1.5], 0.0, RULE);
    }
    let (fg, soft) = match (you, out) {
        (true, _) => (PAPER, LIGHT_SOFT),
        (_, true) => (OUT, OUT),
        _ => (INK, SOFT),
    };
    if let Some(n) = p.pos {
        ui.text(&n.to_string(), x + pos, y, h, style(28.0, 800.0).wide(92.0), Right, fg);
    }
    plate(ui, x + num + 2.0, y + (h - 34.0) / 2.0, p.who.num);
    flag(ui, p.who.nat, x + nat + 1.0, y + (h - 24.0) / 2.0);
    (fg, soft)
}
/// The driver and, smaller, somebody or something else, cut off where there is no more room.
#[allow(clippy::too_many_arguments)]
fn crew(ui: &mut Ui, who: &Who, more: &str, x: f32, y: f32, h: f32, room: f32, fg: Color, soft: Color) {
    let (big, small) = (style(25.0, 750.0).wide(92.0), cond(22.0, 550.0));
    ui.text(who.driver, x, y, h, big, Left, fg);
    let at = ui.width(who.driver, &big) + 12.0;
    let mut t = more.to_string();
    if at + ui.width(&t, &small) > room {
        while !t.is_empty() && at + ui.width(&format!("{t}…"), &small) > room {
            t.pop();
        }
        t = format!("{}…", t.trim_end());
    }
    ui.text(&t, x + at, y + 1.0, h, small, Left, soft);
}
/// What the penalties were for.
fn faults(r: &Run) -> String {
    let one = |(f, n, _): &(Fault, usize, f64)| {
        let what = match f {
            Fault::Cut => "cutting",
            Fault::Reset => "back to the road",
            Fault::FalseStart => "false start",
            Fault::MissedControl => "missed control",
            Fault::MissedFinish => "missed finish",
            Fault::Shortcut => "shortcut",
        };
        if *n > 1 { format!("{n} × {what}") } else { what.into() }
    };
    r.penalties.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// 36 by 24.
fn flag(ui: &mut Ui, nat: &str, x: f32, y: f32) {
    type Part = (f32, f32, f32, f32, u32);
    let all = |c: u32| (0.0, 0.0, 36.0, 24.0, c);
    let upright = |c: [u32; 3]| (0..3).map(|i| (i as f32 * 12.0, 0.0, 12.0, 24.0, c[i])).collect::<Vec<Part>>();
    let bands = |c: [u32; 3]| (0..3).map(|i| (0.0, i as f32 * 8.0, 36.0, 8.0, c[i])).collect::<Vec<Part>>();
    let cross = |back: u32, arm: u32| vec![all(back), (10.0, 0.0, 6.0, 24.0, arm), (0.0, 9.0, 36.0, 6.0, arm)];
    let parts: Vec<Part> = match nat {
        "FIN" => cross(0xffffff, 0x16407f),
        "SWE" => cross(0x0b5fa5, 0xfdc500),
        "NOR" => {
            let mut p = cross(0xc1272d, 0xffffff);
            p.extend([(11.5, 0.0, 3.0, 24.0, 0x16305f), (0.0, 10.5, 36.0, 3.0, 0x16305f)]);
            p
        }
        "FRA" => upright([0x1d3a8f, 0xffffff, 0xd8202c]),
        "ITA" => upright([0x0c8a48, 0xffffff, 0xcc2434]),
        "IRL" => upright([0x148f55, 0xffffff, 0xf28a2e]),
        "BEL" => upright([0x17181a, 0xf8d12f, 0xdd2f36]),
        "EST" => bands([0x1b76c0, 0x17181a, 0xffffff]),
        "AUT" => bands([0xd8202c, 0xffffff, 0xd8202c]),
        "GER" => bands([0x17181a, 0xd5202a, 0xf7c92c]),
        "POL" => vec![all(0xffffff), (0.0, 12.0, 36.0, 12.0, 0xd3203f)],
        "LAT" => vec![all(0x97293a), (0.0, 9.6, 36.0, 4.8, 0xffffff)],
        "SUI" => vec![all(0xd5202a), (15.5, 5.0, 5.0, 14.0, 0xffffff), (11.0, 9.5, 14.0, 5.0, 0xffffff)],
        "JPN" => vec![all(0xffffff)],
        _ => return,
    };
    for (a, b, w, h, c) in parts {
        ui.fill([x + a, y + b, w, h], 0.0, Color(c, 1.0));
    }
    if nat == "JPN" {
        ui.fill([x + 11.5, y + 5.5, 13.0, 13.0], 6.5, Color(0xc81432, 1.0));
    }
    ui.framed([x - 0.5, y - 0.5, 37.0, 25.0], 0.0, INK.fade(0.0), 1.5, INK.fade(0.4));
}

/// Drawings of the machinery, 100 by 100.
fn symbol(id: &str) -> String {
    let d = match id {
        "engine" => "M26 34h12v-8h22v8h8l8 10h10v28H76l-8 10H34l-8-10V60H14v10H6V38h8v10h12z",
        "suspension" => "M50 6v12M50 82v12M32 18h36M32 82h36M32 26l36 10-36 10 36 10-36 10 36 10",
        "steering" => "M88 50a38 38 0 1 1-76 0a38 38 0 1 1 76 0zM14 46h72M50 50v36M55 50a5 5 0 1 1-10 0a5 5 0 1 1 10 0z",
        "lights" => "M50 20c-26 0-34 14-34 30s8 30 34 30zM62 26l30-8M62 42l32-3M62 58l32 3M62 74l30 8",
        "radiator" => "M14 28h72v46H14zM32 28v46M50 28v46M68 28v46M26 28V14M74 74v14",
        "intercooler" => "M8 34h14v32H8M92 34H78v32h14M22 26h56v48H22zM36 26l-8 24 8 24M52 26l-8 24 8 24M68 26l-8 24 8 24",
        "driveline" => "M8 32v36M92 32v36M8 50h22M70 50h22M30 38h40v24H30zM50 38v24",
        "fuel_cell" => "M18 88V18q0-6 6-6h22q6 0 6 6v70M10 88h50M28 26h14v16H28zM52 50h10v18a9 9 0 0 0 18 0V38L66 24",
        "battery" => "M8 32h84v48H8zM20 32V20h16v12M64 32V20h16v12M20 56h18M62 56h18M71 47v18",
        "airbox" => "M12 46h76v38H12zM22 46l10-28h36l10 28M12 62h76",
        "exhaust" => "M6 62h20M26 46h44v32H26zM70 62h10M88 36q-9-8 0-16M74 32q-9-8 0-16",
        "front" => "M14 80V54l9-28q27-8 54 0l9 28v26zM14 54h72M25 67h9M66 67h9",
        "rear" => "M14 80V56l9-24q27-8 54 0l9 24v24zM14 56h72M8 18h84M28 18v13M72 18v13M22 68h14M64 68h14",
        "glass" => "M8 78L24 24q26-8 52 0l16 54q-42-12-84 0zM46 36L34 58M62 40L50 62",
        "gearbox" => "M22 24v52M50 24v52M78 24v26H22M26 18a4 4 0 1 1-8 0a4 4 0 1 1 8 0zM54 18a4 4 0 1 1-8 0a4 4 0 1 1 8 0zM82 18a4 4 0 1 1-8 0a4 4 0 1 1 8 0zM26 82a4 4 0 1 1-8 0a4 4 0 1 1 8 0zM54 82a4 4 0 1 1-8 0a4 4 0 1 1 8 0z",
        _ => "M6 66V52l16-6 14-18h32l14 18 12 4v16M37 68a10 10 0 1 1-20 0a10 10 0 1 1 20 0zM85 68a10 10 0 1 1-20 0a10 10 0 1 1 20 0zM40 68h22",
    };
    format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="7" stroke-linejoin="round" stroke-linecap="round"/>"#)
}
/// The car from above, 440 wide: the job, its shape, and lines without a shape.
const PARTS: [(&str, &str, &str); 21] = [
    ("roof", r#"<rect x="206" y="77" width="104" height="86" rx="10"/>"#, ""),
    ("glass", r#"<path d="M176 70Q166 120 176 170L201 159V81zM315 82V158L334 166Q341 120 334 74z"/>"#, ""),
    ("front", r#"<path d="M80 49H58Q22 51 17 84V156Q22 189 58 191H80V176H62Q36 174 33 152V88Q36 66 62 64H80z"/>"#, ""),
    ("rear", r#"<path d="M370 49H392Q420 53 424 84V156Q420 187 392 191H370V176H388Q405 172 408 152V88Q405 68 388 64H370z"/>"#, ""),
    ("side_R", r#"<path d="M86 49H364V63H86z"/>"#, ""),
    ("side_L", r#"<path d="M86 177H364V191H86z"/>"#, ""),
    ("exhaust", r#"<rect x="350" y="152" width="40" height="16" rx="7"/>"#, r#"<path d="M130 160H356"/>"#),
    ("driveline", r#"<circle cx="350" cy="120" r="13"/>"#, r#"<path d="M176 120H346"/>"#),
    ("intercooler", r#"<rect x="40" y="84" width="9" height="72" rx="2"/>"#, ""),
    ("radiator", r#"<rect x="54" y="80" width="12" height="80" rx="2"/>"#, ""),
    ("engine", r#"<path d="M76 94H86V88H112V94H122V146H112V152H86V146H76z"/>"#, ""),
    ("airbox", r#"<rect x="78" y="68" width="34" height="15" rx="3"/>"#, ""),
    ("battery", r#"<rect x="126" y="68" width="28" height="18" rx="2"/>"#, ""),
    ("gearbox", r#"<path d="M127 98H146L172 110V130L146 142H127z"/>"#, ""),
    ("fuel_cell", r#"<rect x="370" y="92" width="29" height="56" rx="4"/>"#, ""),
    ("steering", "", r#"<circle cx="226" cy="143" r="13"/><path d="M212 143H178"/>"#),
    ("corner_FR", r#"<rect x="78" y="17" width="50" height="25" rx="6"/>"#, r#"<path d="M103 42V62"/>"#),
    ("corner_FL", r#"<rect x="78" y="198" width="50" height="25" rx="6"/>"#, r#"<path d="M103 198V178"/>"#),
    ("corner_RR", r#"<rect x="325" y="17" width="50" height="25" rx="6"/>"#, r#"<path d="M350 42V62"/>"#),
    ("corner_RL", r#"<rect x="325" y="198" width="50" height="25" rx="6"/>"#, r#"<path d="M350 198V178"/>"#),
    ("lights", r#"<path d="M26 72L40 58L50 62L34 80zM26 168L40 182L50 178L34 160zM402 58H414L418 78H408zM402 182H414L418 162H408z"/>"#, ""),
];
