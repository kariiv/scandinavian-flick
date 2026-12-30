//! Playing together: host or join, the page where everybody waits, and the times.
use super::front::{self, head, hints, line};
use super::*;
use crate::net::wire::CODE;
use crate::net::{Doing, Phase, Rules};
use crate::store::Plan;

/// "ABCD-EFGH", with room for what is missing.
fn spaced(code: &str) -> String {
    let c: Vec<char> = code.chars().chain(std::iter::repeat('_')).take(CODE).collect();
    let (a, b) = c.split_at(CODE / 2);
    format!("{}-{}", a.iter().collect::<String>(), b.iter().collect::<String>())
}
fn gap_name(g: u16) -> String {
    match g {
        0 => "All together".into(),
        g if g >= 60 => format!("{} min", g / 60),
        g => format!("{g} s"),
    }
}
/// What is the same for everybody, as rows.
fn shared(p: &Plan, r: &Rules, gap: u16) -> Vec<Row> {
    let mut s = Settings::default();
    r.put(&mut s);
    let v = |id, name: &'static str, v: &str, about: &str| Row { id, name: name.into(), value: Some(v.into()), about: about.into() };
    let mut l = vec![
        v("country", "Country", &p.place().country, &p.place().about),
        v("course", "Stage", &p.place().name, &p.place().about),
        v("way", "Direction", if p.reverse { "Reverse" } else { "Forwards" }, "The same road the other way round."),
        v("light", "Conditions", crate::sun::weather(&p.light), &super::front::weather(p)),
        v("clock", "Start time", &super::rally::hour(p.hour()), &crate::sun::about(&p.stage, p.hour())),
        v("car", "Car", &car(&p.car).name, "Everybody drives the same car."),
        v("tyre", "Tyres", &TYRES[&p.tyre].name, &TYRES[&p.tyre].about),
        v("gap", "Between two starts", &gap_name(gap), "At the rally weekend it is 2 minutes. With less you see more of each other."),
    ];
    l.extend(settings(0, &s).into_iter().filter(|r| RULES.contains(&r.id)));
    l
}
/// Those with a value, without what is said about them.
fn shown(l: &[Row]) -> Vec<Row> {
    let with = l.iter().filter(|r| r.value.is_some());
    with.map(|r| Row { id: r.id, name: r.name.clone(), value: r.value.clone(), about: String::new() }).collect()
}
/// Settings that the host makes for everybody.
pub(super) const RULES: [&str; 6] = ["gears", "steer", "abs", "tc", "stability", "damage"];

impl Menu {
    pub(super) fn online_rows(&self, d: &Saved) -> Vec<Row> {
        let info = |id, name: &'static str, about: &str| Row { about: about.into(), ..row(id, name) };
        match self.page {
            Page::Online => vec![
                Row { id: "name", name: "Your name".into(), value: Some(d.name.clone()), about: "The others see it. Type it here; without one you are called by your start number.".into() },
                info("hostlan", "Host on the local network", "For players in the same house or on the same Wi-Fi."),
                info("hostnet", "Host over the Internet", "You get a code for the others. Players are connected directly and so learn each other's IP address."),
                info("join", "Join a game", "One in your network, or over the Internet with a code."),
                info("split", "Split screen", "Two players at this computer, with a gamepad or on the same keyboard."),
            ],
            Page::Split => {
                let mut l = shared(&d.plan, &Rules::of(&d.settings), d.gap.0);
                let v = |id, name: Cow<'static, str>, v: String, about: &str| Row { id, name, value: Some(v), about: about.into() };
                l.push(v("by0", d.called().into(), d.split.device(0, self.gear), "What this player drives with. Two can share the keyboard."));
                l.push(v("name2", "Second player".into(), d.split.name.clone(), "Type the name here."));
                l.push(v("by1", d.split.called().into(), d.split.device(1, self.gear), "What this player drives with. Two can share the keyboard."));
                l.push(v("beside", "Pictures".into(), if d.split.beside { "Side by side" } else { "One above the other" }.into(), "How the screen is split."));
                l.push(row("two", "Start the stage"));
                l.push(row("part", "Back"));
                l
            }
            Page::Join => {
                let mut l = vec![Row {
                    id: "code",
                    name: "Code".into(),
                    value: Some(spaced(&self.typed)),
                    about: if self.typed.len() < CODE { "Over the Internet: type the code that the host sees." } else { "Enter connects." }.into(),
                }];
                for (i, f) in self.found.iter().enumerate() {
                    let n = f.players;
                    l.push(Row {
                        id: ["game0", "game1", "game2", "game3", "game4"][i.min(4)],
                        name: format!("{}: {}", f.name, if f.title.is_empty() { &f.stage } else { &f.title }).into(),
                        value: None,
                        about: if f.proto != crate::net::PROTO {
                            "This is another version of the game.".into()
                        } else {
                            format!("In your network, {n} {}.", if n == 1 { "player" } else { "players" })
                        },
                    });
                }
                l
            }
            Page::Times => {
                let live = self.sheet.iter().flat_map(|s| s.driving().into_iter().map(|p| Row { name: p.name.clone().into(), ..row("live", "") }).collect::<Vec<_>>());
                std::iter::once(row("lobby", "Back to the players")).chain(live).collect()
            }
            _ => {
                let Some(s) = &self.sheet else { return vec![row("part", "Leave the game")] };
                if !s.host {
                    return vec![row("part", "Leave the game")];
                }
                let mut l = shared(&d.plan, &Rules::of(&d.settings), d.gap.0);
                l.push(match s.room.phase {
                    Phase::Lobby => info("start", "Start the stage", if s.room.players.len() == 1 {
                        "Nobody else is here yet."
                    } else if s.room.players.iter().any(|p| p.got.is_some()) {
                        "Somebody is still getting the car or road. The start waits up to a minute and a half."
                    } else {
                        "Everybody goes to the start."
                    }),
                    _ => info("start", "Start anew", "Some are still on the road. They finish on their own."),
                });
                l.push(row("part", "Leave the game"));
                l
            }
        }
    }
    /// Whether letters are written into the present row.
    pub fn writes(&self, d: &Saved) -> bool {
        matches!(self.page, Page::Online | Page::Join | Page::Split) && self.rows(d).get(self.at).is_some_and(|r| matches!(r.id, "name" | "name2" | "code"))
    }
    pub fn write(&mut self, t: &str, d: &mut Saved) {
        if self.page == Page::Join {
            self.typed = crate::net::wire::tidy(&(self.typed.clone() + t));
        } else {
            // A space at the end stays while more is typed.
            let n = self.named(d);
            n.extend(t.chars().filter(|c| !c.is_control()));
            *n = n.trim_start().chars().take(16).collect();
        }
    }
    /// The name that is written on this page.
    fn named<'a>(&self, d: &'a mut Saved) -> &'a mut String {
        if self.page == Page::Split { &mut d.split.name } else { &mut d.name }
    }
    pub fn erase(&mut self, d: &mut Saved) {
        if self.page == Page::Join { self.typed.pop() } else { self.named(d).pop() };
    }
    /// With a gamepad: turns the last letter, or adds one.
    fn spin(&mut self, k: Key, d: &mut Saved) {
        const ALL: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        match k {
            Key::Left => self.erase(d),
            Key::Right => self.write("A", d),
            _ => {
                let by = if k == Key::Next { 1 } else { ALL.len() - 1 };
                let last = if self.page == Page::Join { self.typed.chars().last() } else { self.named(d).chars().last() };
                let Some(i) = last.and_then(|c| ALL.find(c.to_ascii_uppercase())) else { return self.write("A", d) };
                self.erase(d);
                self.write(&ALL[(i + by) % ALL.len()..][..1], d);
            }
        }
    }
    pub(super) fn online_key(&mut self, k: Key, d: &mut Saved) -> Option<Act> {
        let rows = self.rows(d);
        let n = rows.len();
        // The game that was chosen may be gone.
        if self.at >= n {
            self.at = n - 1;
            return None;
        }
        let r = &rows[self.at];
        let writes = self.writes(d);
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            Key::Left | Key::Right | Key::Prev | Key::Next if writes => {
                self.spin(k, d);
                return Some(Act::Changed);
            }
            Key::Back => match self.page {
                Page::Lobby => self.leave_game(),
                Page::Times => return Some(Act::Lobby),
                Page::Split => return Some(Act::Part),
                _ => self.back(),
            },
            Key::Left | Key::Right | Key::Ok => {
                let by = if k == Key::Left { -1 } else { 1 };
                if r.value.is_some() && !writes {
                    // While they drive, this is not to be changed.
                    if self.page == Page::Lobby && self.sheet.as_ref().is_some_and(|s| s.room.phase != Phase::Lobby) {
                        return None;
                    }
                    self.change(r.id, by, d);
                    return Some(Act::Changed);
                }
                if k != Key::Ok {
                    return None;
                }
                match r.id {
                    "name" => self.at = 1,
                    "name2" => self.at += 1,
                    "split" => self.open(Page::Split),
                    "two" => return Some(Act::Split),
                    "part" if self.page == Page::Split => return Some(Act::Part),
                    "hostlan" => return Some(Act::Host(false)),
                    "hostnet" => return Some(Act::Host(true)),
                    "join" => {
                        self.typed.clear();
                        self.open(Page::Join);
                    }
                    "code" if self.typed.len() == CODE => return Some(Act::Code),
                    "game0" | "game1" | "game2" | "game3" | "game4" => return Some(Act::Join(self.at - 1)),
                    "lobby" => return Some(Act::Lobby),
                    "live" => return self.sheet.as_ref()?.driving().get(self.at - 1).map(|p| Act::Live(p.id)),
                    "start" => return Some(Act::Start),
                    "part" => self.leave_game(),
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }
    fn leave_game(&mut self) {
        let alone = self.sheet.as_ref().is_none_or(|s| s.room.players.len() < 2);
        if alone {
            self.ask("Leave?", "The search for players ends.", "Leave", "Stay", Act::Part);
        } else if self.sheet.as_ref().is_some_and(|s| s.host) {
            self.ask("Leave the game?", "You are the host. It ends for everybody.", "Leave", "Stay", Act::Part);
        } else {
            self.ask("Leave the game?", "The others go on without you.", "Leave", "Stay", Act::Part);
        }
    }

    pub(super) fn lobby(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &Atlas) {
        self.spots.clear();
        self.tabs.clear();
        let Some(s) = self.sheet.clone() else { return };
        let known = s.host || !s.room.players.is_empty() && s.room.lacks.is_none();
        let p = if known { &s.room.offer.plan } else { &d.plan };
        let h = page[1];
        if known {
            front::chart(ui, page, p, atlas);
        } else {
            ui.fill([0.0, 0.0, page[0], h], 0.0, Color(0xdfe6d2, 1.0));
        }
        // Who is here.
        let n = s.room.players.len().max(1) as f32;
        let big = s.host && s.wide;
        // It lies over the profile of the road, which is part of the map.
        let w = page[0] - 690.0;
        let words = ui.lines(&s.status(), &style(23.0, 500.0), w - 60.0);
        let ph = 30.0 + if big { 92.0 } else { 0.0 } + 32.0 * words.len() as f32 + 22.0 + 50.0 * n + 12.0;
        let ph = f32::max(ph, 200.0);
        let (x, mut y) = (48.0, h - 46.0 - ph);
        ui.framed([x, y, w, ph], 8.0, PAPER, 5.0, INK);
        y += 26.0;
        if big {
            ui.text("Code", x + 30.0, y, 80.0, style(27.0, 600.0), Left, SOFT);
            ui.text(&spaced(&s.code), x + 130.0, y, 80.0, style(74.0, 850.0).wide(112.0).space(0.02), Left, INK);
            y += 92.0;
        }
        for l in words {
            ui.text(&l, x + 30.0, y, 32.0, style(23.0, 500.0), Left, INK);
            y += 32.0;
        }
        y += 14.0;
        for q in &s.room.players {
            ui.fill([x + 5.0, y, w - 10.0, 2.0], 0.0, RULE);
            ui.framed([x + 30.0, y + 14.0, 22.0, 22.0], 11.0, Color(s.colour(q.id), 1.0), 3.0, INK);
            ui.text(&q.name, x + 70.0, y, 50.0, style(25.0, 700.0), Left, INK);
            let on = q.drive.doing.on_stage();
            let what = match q.drive.doing {
                _ if q.got.is_some() => format!("Getting files, {} %", q.got.unwrap_or(0)),
                _ if on => "On the stage".into(),
                Doing::Finished if q.drive.time.is_some() => format!("Last time {}", clock(q.drive.time.unwrap())),
                Doing::Out => "Gave up".into(),
                _ if q.id == s.room.players[0].id => "Host".into(),
                _ => "Ready".into(),
            };
            ui.text(&what, x + 480.0, y, 50.0, style(23.0, 500.0), Left, SOFT);
            if q.ping > 0 {
                ui.text(&format!("{} ms", q.ping), x + w - 30.0, y, 50.0, style(23.0, 500.0), Right, SOFT);
            }
            y += 50.0;
        }

        // What is driven, and how.
        let rows = self.rows(d);
        let list = if s.host { shown(&rows) } else if known { shared(p, &s.room.offer.rules, s.room.offer.gap) } else { vec![] };
        let locked = !s.host || s.room.phase != Phase::Lobby;
        let about = if !s.host && known { "The host chooses these for everybody." } else { "" };
        self.column(ui, page, if s.host { "Your game" } else { "Joined game" }, (&rows, &list), (s.host, locked), about);
        self.buttons(ui, page, &rows);
    }
    /// The choices for two players at this computer.
    pub(super) fn pair(&mut self, ui: &mut Ui, page: [f32; 2], d: &Saved, atlas: &Atlas) {
        self.spots.clear();
        self.tabs.clear();
        front::chart(ui, page, &d.plan, atlas);
        let rows = self.rows(d);
        let own = rows.iter().position(|r| r.id == "by0").unwrap_or(0);
        self.column(ui, page, "Split screen", (&rows, &shown(&rows[..own])), (true, false), "");
        let (x, w, ph) = (48.0, page[0] - 690.0, 230.0);
        let y = page[1] - 46.0 - ph;
        ui.framed([x, y, w, ph], 8.0, PAPER, 5.0, INK);
        for (i, r) in rows[own..own + 4].iter().enumerate() {
            let y = y + 15.0 + 50.0 * i as f32;
            let v = r.value.as_deref().unwrap_or("");
            let vw = ui.width(v, &style(25.0, 700.0));
            line(ui, [x + 5.0, y, w - 10.0, 50.0], &r.name, v, vw, own + i == self.at);
            if let Some(k) = [Some(0), None, Some(1), None][i] {
                ui.framed([x + 18.0, y + 14.0, 22.0, 22.0], 11.0, Color(crate::net::party::COLOURS[k], 1.0), 3.0, INK);
            }
            self.spots.push([x + 5.0, y, w - 10.0, 50.0]);
        }
        self.buttons(ui, page, &rows);
    }

    /// The choices on the right side.
    fn column(&mut self, ui: &mut Ui, page: [f32; 2], title: &str, (rows, list): (&[Row], &[Row]), (host, locked): (bool, bool), else_about: &str) {
        let h = page[1];
        let (x, w) = (page[0] - 555.0, 555.0);
        ui.fill([x - 5.0, 0.0, 5.0, h], 0.0, INK);
        ui.fill([x, 0.0, w, h], 0.0, PAPER);
        let mut y = head(ui, x, w, title, &[]);
        for (i, r) in list.iter().enumerate() {
            let v = r.value.as_deref().unwrap_or("");
            let vw = ui.width(v, &style(25.0, 700.0));
            let on = host && i == self.at;
            line(ui, [x, y, w, 50.0], &r.name, v, vw, on && !locked);
            if on && locked {
                ui.framed([x + 4.0, y + 2.0, w - 8.0, 44.0], 4.0, Color(0, 0.0), 3.0, YELLOW);
            }
            if host {
                self.spots.push([x, y, w, 50.0]);
            }
            y += if i == 6 { 53.0 } else { 50.0 };
            if i == 6 {
                ui.fill([x, y - 5.0, w, 3.0], 0.0, INK);
            }
        }
        let small = style(22.0, 500.0);
        let about = rows.get(self.at).map_or("", |r| r.about.as_str());
        let about = if about.is_empty() { else_about } else { about };
        for l in ui.lines(about, &small, w - 96.0).into_iter().take(3) {
            ui.text(&l, x + 48.0, y + 8.0, 27.0, small, Left, SOFT);
            y += 27.0;
        }
    }
    /// What is done with the choices, below them.
    fn buttons(&mut self, ui: &mut Ui, page: [f32; 2], rows: &[Row]) {
        let (x, w, h) = (page[0] - 555.0, 555.0, page[1]);
        let last: Vec<&Row> = rows.iter().filter(|r| r.value.is_none()).collect();
        let first = rows.len() - last.len();
        let mut y = h - 67.0 - 66.0 * last.len() as f32;
        for (i, r) in last.iter().enumerate() {
            let on = first + i == self.at;
            let (bg, fg) = if on { (YELLOW, INK) } else if matches!(r.id, "start" | "two") { (INK, PAPER) } else { (PAPER, INK) };
            ui.fill([x, y, w, 3.0], 0.0, INK);
            ui.fill([x, y + 3.0, w, 63.0], 0.0, bg);
            ui.text(&r.name, x + 48.0, y + 3.0, 62.0, style(28.0, 750.0).wide(114.0), Left, fg);
            self.spots.push([x, y, w, 66.0]);
            y += 66.0;
        }
        hints(ui, x, w, h, 36.0, 20.0, &[(&["←", "→"], "Change"), (&["Enter"], "Select"), (&["Esc"], if self.page == Page::Split { "Back" } else { "Leave" })]);
    }

    /// The times of a round, while others may still be driving.
    pub(super) fn times(&mut self, ui: &mut Ui, page: [f32; 2]) {
        self.spots.clear();
        self.tabs.clear();
        let Some(s) = self.sheet.clone() else { return };
        let (w, h) = (1180.0, page[1]);
        ui.fill([0.0, 0.0, w, h], 0.0, PAPER);
        ui.fill([w, 0.0, 5.0, h], 0.0, INK);
        let p = &s.room.offer.plan;
        let facts = [vec![(p.place().name.clone(), true)], vec![(format!("{}, {}", crate::sun::weather(&p.light), super::rally::hour(p.hour())), false)]];
        let mut y = head(ui, 0.0, w, "Times", &facts);
        let small = style(21.0, 500.0);
        let cols = [560.0, 710.0, 860.0, 1010.0, 1132.0];
        for (t, x, a) in [("Split 1", cols[0], Right), ("Split 2", cols[1], Right), ("Split 3", cols[2], Right), ("Time", cols[3], Right), ("Gap", cols[4], Right)] {
            ui.text(t, x, y, 44.0, small, a, SOFT);
        }
        y += 44.0;
        ui.fill([0.0, y, w, 3.0], 0.0, INK);
        y += 3.0;
        let on: Vec<u32> = s.driving().iter().map(|p| p.id).collect();
        self.at = self.at.min(on.len());
        let mut spots = vec![[0.0; 4]; on.len()];
        let l = s.table();
        let best = l.first().and_then(|p| p.drive.time);
        for (i, q) in l.iter().enumerate() {
            let here = q.drive.round == s.room.round;
            if q.id == s.id {
                ui.fill([0.0, y, w, 62.0], 0.0, YELLOW);
            }
            let ink = if q.id == s.id { front::DIM } else { SOFT };
            let b = style(26.0, 700.0);
            let done = q.drive.time.filter(|_| here);
            if done.is_some() {
                ui.text(&(i + 1).to_string(), 48.0, y, 60.0, style(28.0, 800.0), Left, INK);
            }
            ui.framed([92.0, y + 20.0, 22.0, 22.0], 11.0, Color(s.colour(q.id), 1.0), 3.0, INK);
            ui.text(&q.name, 132.0, y, 60.0, b, Left, INK);
            for (k, x) in cols[..3].iter().enumerate() {
                if let Some(t) = q.drive.splits.get(k).filter(|_| here) {
                    ui.text(&clock(*t), *x, y, 60.0, style(24.0, 500.0), Right, ink);
                }
            }
            let what = match (done, q.drive.doing) {
                (Some(t), _) => clock(t),
                (_, Doing::Out) if here => "Gave up".into(),
                (_, Doing::Driving) if here => "Driving".into(),
                _ => q.start.map_or("Waiting".into(), |t| if t > s.time { format!("Starts in {}", clock_down(t - s.time)) } else { "Waiting".into() }),
            };
            ui.text(&what, cols[3], y, 60.0, b, Right, INK);
            if let (Some(t), Some(b), true) = (done, best, i > 0) {
                ui.text(&gap(t - b), cols[4], y, 60.0, style(24.0, 600.0), Right, ink);
            }
            if let Some(k) = on.iter().position(|id| *id == q.id) {
                let r = [cols[4] - 98.0, y + 11.0, 106.0, 38.0];
                let here = self.at == k + 1;
                ui.framed(r, 6.0, if here { YELLOW } else { PAPER }, 3.0, INK);
                ui.text("Watch", r[0] + r[2] / 2.0, y + 11.0, 37.0, style(22.0, 700.0), Center, INK);
                spots[k] = [0.0, y, w, 62.0];
            }
            ui.fill([0.0, y + 60.0, w, 2.0], 0.0, RULE);
            y += 62.0;
        }
        if s.over() {
            ui.text(&s.status(), 48.0, y + 20.0, 34.0, style(25.0, 600.0), Left, RED);
        }
        let y = h - 67.0 - 84.0;
        ui.fill([0.0, y, w, 3.0], 0.0, INK);
        ui.fill([0.0, y + 3.0, w, 81.0], 0.0, if self.at == 0 { YELLOW } else { PAPER });
        ui.text("Back to the players", 48.0, y, 84.0, style(31.0, 750.0).wide(118.0), Left, INK);
        chevron(ui, w - 61.0, y + 30.0, false, INK);
        self.spots.push([0.0, y, w, 84.0]);
        self.spots.extend(spots);
        hints(ui, 0.0, w, h, 48.0, 30.0, &[(&["↑", "↓"], "Choose"), (&["Enter"], "Select"), (&["H"], "Hide interface")]);
    }
}
/// "1:05"
pub fn clock_down(t: f64) -> String {
    let t = t.max(0.0).ceil() as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{party::Sheet, Offer, Room};
    #[test]
    fn walk() {
        let mut d = Saved::default();
        let mut m = Menu::new(Page::Main);
        m.at = 2;
        m.key(Key::Ok, &mut d);
        assert_eq!((m.page, m.writes(&d)), (Page::Online, true));
        m.write("Kati\n öö and a very long tail", &mut d);
        assert_eq!(d.name, "Kati öö and a ve");
        m.erase(&mut d);
        assert_eq!(d.name, "Kati öö and a v");
        m.key(Key::Ok, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Host(false)));
        m.key(Key::Down, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Host(true)));
        m.key(Key::Down, &mut d);
        m.key(Key::Ok, &mut d);
        assert_eq!((m.page, m.writes(&d)), (Page::Join, true));
        m.write("abc-d", &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), None);
        m.write("efgh", &mut d);
        assert_eq!((m.key(Key::Ok, &mut d), m.typed.as_str()), (Some(Act::Code), "ABCDEFGH"));
        // With a gamepad.
        m.key(Key::Left, &mut d);
        m.key(Key::Right, &mut d);
        m.key(Key::Prev, &mut d);
        m.key(Key::Prev, &mut d);
        assert_eq!(m.typed, "ABCDEFG8");
        m.found = vec![crate::net::line::Found { code: "ABCDEFGH".into(), name: "Host".into(), stage: "forest".into(), title: String::new(), players: 2, proto: crate::net::PROTO }];
        m.key(Key::Down, &mut d);
        assert_eq!((m.writes(&d), m.key(Key::Ok, &mut d)), (false, Some(Act::Join(0))));
        // It is gone while it was chosen.
        m.found.clear();
        assert_eq!((m.key(Key::Ok, &mut d), m.at), (None, 0));
    }
    #[test]
    fn split_screen() {
        let mut d = Saved::default();
        let mut m = Menu::split();
        m.gear = (1, false);
        let n = m.rows(&d).len();
        // Every value can be changed, and the name can be written.
        for i in 0..n - 2 {
            m.at = i;
            let was = d.clone();
            if m.writes(&d) {
                m.write("Kati", &mut d);
                assert_eq!((d.split.called(), d.name.as_str()), ("Kati".into(), ""));
            } else {
                assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
            }
            assert_ne!(was, d, "row {i}");
        }
        m.at = n - 2;
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Split));
        assert_eq!(m.key(Key::Back, &mut d), Some(Act::Part));
        // In the pause each can give up as long as they drive.
        d.duo = true;
        let mut m = Menu::pause(Rest::default(), false, true, &d);
        m.driving = [false, true];
        let ids: Vec<_> = m.rows(&d).iter().map(|r| r.id).collect();
        assert_eq!(ids, ["resume", "restart", "out1", "settings", "controls", "leave"]);
    }
    /// Who still drives can be watched from the times, and nobody else.
    #[test]
    fn watching() {
        let mut d = Saved::default();
        let doing = [Doing::Out, Doing::Driving, Doing::Finished, Doing::Ready, Doing::Driving];
        let player = |(i, doing): (usize, Doing)| crate::net::Player {
            id: 10 + i as u32,
            no: 1 + i as u8,
            drive: crate::net::Drive { round: 3, doing, ..Default::default() },
            ..Default::default()
        };
        let mut s = crate::split::Round::default().sheet(10, ["A".into(), "B".into()], Offer::default(), Default::default());
        (s.id, s.room.round, s.room.players) = (10, 3, doing.into_iter().enumerate().map(player).collect());
        let mut m = Menu { sheet: Some(s), ..Menu::new(Page::Times) };
        assert_eq!(m.rows(&d).len(), 3);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Lobby));
        m.key(Key::Down, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Live(11)));
        m.key(Key::Down, &mut d);
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Live(14)));
        // The last one is at the end while the choice was there.
        m.sheet.as_mut().unwrap().room.players[4].drive.doing = Doing::Finished;
        assert_eq!((m.key(Key::Ok, &mut d), m.at), (None, 1));
        // One of an earlier round does not count.
        m.sheet.as_mut().unwrap().room.round = 4;
        assert_eq!(m.rows(&d).len(), 1);
    }
    #[test]
    fn host_and_guest() {
        let mut d = Saved::default();
        let mut room = Room::default();
        room.offer.plan = d.plan.clone();
        let sheet = Sheet {
            room,
            link: crate::net::Link::On,
            hard: false,
            posted: true,
            host: true,
            wide: true,
            id: 1,
            code: "ABCDEFGH".into(),
            time: 0.0,
            got: None, age: 0.0,
        };
        let mut m = Menu { sheet: Some(sheet.clone()), ..Menu::new(Page::Lobby) };
        let n = m.rows(&d).len();
        // Whatever is chosen here is new for everybody.
        for i in 0..n - 2 {
            m.at = i;
            let was = (d.plan.clone(), d.settings.clone(), d.gap);
            assert_eq!(m.key(Key::Right, &mut d), Some(Act::Changed));
            assert_ne!(was, (d.plan.clone(), d.settings.clone(), d.gap), "row {i}");
        }
        m.at = n - 2;
        assert_eq!(m.key(Key::Ok, &mut d), Some(Act::Start));
        m.sheet.as_mut().unwrap().room.phase = Phase::Race;
        m.at = 0;
        assert_eq!(m.key(Key::Right, &mut d), None);
        // Leaving is asked for.
        m.key(Key::Back, &mut d);
        assert_eq!((m.key(Key::Right, &mut d), m.key(Key::Ok, &mut d)), (None, Some(Act::Part)));
        let mut g = Menu { sheet: Some(Sheet { host: false, ..sheet }), ..Menu::new(Page::Lobby) };
        assert_eq!(g.rows(&d).len(), 1);
        g.key(Key::Ok, &mut d);
        assert!(g.asked.is_some());
        // The host's rules cannot be changed in the settings.
        d.online = Some(Offer { rules: Rules { abs: false, ..Rules::default() }, ..Offer::default() });
        d.settings = Settings::default();
        let mut s = Menu::new(Page::Settings);
        for i in 0..9 {
            s.at = i;
            let (id, was) = (s.rows(&d)[i].id, d.settings.clone());
            let act = s.key(Key::Right, &mut d);
            assert_eq!((act.is_none(), was == d.settings), (RULES.contains(&id), RULES.contains(&id)), "{id}");
        }
        assert_eq!(s.rows(&d)[2].value.as_deref(), Some("Off"));
        assert_eq!((d.effective().abs, d.settings.abs), (false, true));
    }
}
