//! Two players at this computer, each with their half of the window.
use super::*;

/// The second player's drive. The first one's is where that of a single player is.
pub struct Duo {
    pub g: Game,
    pub half: Half,
    pub round: Round,
    by: [By; 2],
    /// Seconds each has held the button to get back on the road, and has been done.
    held: [f64; 2],
    over: [f64; 2],
    hands: [Hands; 2],
    /// For tests: seconds driven at high speed.
    quick: bool,
}
/// Seconds before the first start: the co-driver has a word, and the countdown is within it.
const HEAD: f64 = 12.0;

impl App {
    pub fn gear(&mut self) -> split::Gear {
        let set = &self.store.data;
        let n = self.pads.each(0.0, set.wheel.as_ref()).len();
        (n, self.pads.wheel(set.wheel.as_ref(), set.settings.wheel_range).is_some())
    }
    /// The second player's car: the same, in other colours.
    fn second_look(&self) -> Look {
        let mut l = self.store.data.look_of(&self.store.data.plan.car);
        let all = flick::livery::liveries(&l.car);
        let i = all.iter().position(|x| x.id == l.livery).unwrap_or(0);
        l.livery = all[(i + 1) % all.len()].id.clone();
        l.number = if l.number < 99 { l.number + 1 } else { 16 };
        l
    }
    /// Makes room for the second player on the stage that is loaded.
    pub fn pair(&mut self) {
        let look = self.second_look();
        let plan = self.store.data.now();
        let Some(sc) = &mut self.screen else { return };
        if self.duo.as_ref().is_some_and(|d| d.g.plan.same_place(&plan) && *d.half.look() == look) {
            return;
        }
        let round = self.duo.take().map_or(Round::default(), |d| d.round);
        let (at, rolling) = (self.game.start, self.game.rolling);
        // Not in the same place while measuring, or everything would be drawn twice the same.
        let at = if self.bench.is_some() { at + 400.0 } else { at };
        sc.r.reset(&self.game.stage);
        let mut g = Game::on(self.game.stage.clone(), &plan, Some(at), rolling);
        let car = sc.r.tailor().dress(&look);
        let half = sc.r.half(&sc.gpu, car);
        if let Some(f) = &self.files {
            match Sound::open(f.clone(), &g.stage, g.car) {
                Ok(s) => g.listen(s),
                Err(e) => eprintln!("no sound: {e}"),
            }
        }
        let (held, over) = ([0.0; 2], [0.0; 2]);
        self.duo = Some(Box::new(Duo { g, half, round, by: [By::Keys; 2], held, over, hands: Default::default(), quick: false }));
    }
    /// Both to the start.
    pub fn begin_two(&mut self) {
        let gear = self.gear();
        let d = &self.store.data;
        let (plan, by, gap) = (d.now(), d.split.who(gear), d.gap.0 as f64);
        let Some(duo) = &mut self.duo else { return };
        (duo.by, duo.held, duo.over, duo.quick) = (by, [0.0; 2], [0.0; 2], false);
        duo.round.next(gap, HEAD);
        duo.g.plan = plan;
        duo.g.enter(None, false);
        duo.g.auto = self.ai;
        duo.g.restart();
        for g in [&mut self.game, &mut duo.g] {
            (g.ghost, g.ahead, g.versus) = (None, None, None);
        }
        if let Some(s) = &mut self.screen {
            s.r.swap(&mut duo.half);
            s.r.reset(&duo.g.stage);
            s.r.swap(&mut duo.half);
        }
        self.apply();
    }
    /// The table of this round as one of them sees it, or both.
    pub fn two(&self, me: u32) -> Option<Sheet> {
        let (duo, d) = (self.duo.as_ref()?, &self.store.data);
        let one = |g: &Game| split::drive(g.doing(), &g.times, g.race.penalty);
        let offer = Offer { plan: d.plan.clone(), rules: Rules::of(&d.settings), gap: d.gap.0 };
        Some(duo.round.sheet(me, [d.called(), d.split.called()], offer, [one(&self.game), one(&duo.g)]))
    }
    /// Which of them are not at the end yet.
    pub fn on_road(&self) -> [bool; 2] {
        let on = |g: &Game| g.doing().on_stage();
        self.duo.as_ref().map_or([false; 2], |d| [on(&self.game), on(&d.g)])
    }
    pub fn give_up(&mut self, i: usize) {
        let Some(duo) = &mut self.duo else { return };
        let g = if i == 0 { &mut self.game } else { &mut duo.g };
        if g.doing().on_stage() {
            g.race.retire();
        }
    }
    /// Both are at the end: keep the times and show them.
    pub fn finished_two(&mut self) {
        (0..2).for_each(|i| self.give_up(i));
        let sheet = self.two(0);
        let g = &mut self.game;
        // Only the first player is the one whose best times are kept here.
        let new = g.valid().filter(|t| g.best.is_none_or(|b| t[3] < b[3]));
        if let Some(t) = new {
            g.track.time = t[3];
            self.store.data.best.insert(g.plan.key(), t);
            self.store.save();
            self.store.keep(&g.plan.key(), &g.track);
        }
        if let Some(duo) = &mut self.duo {
            duo.round.done([self.game.times[3], duo.g.times[3]]);
        }
        let mut m = Menu::new(Page::Times);
        m.sheet = sheet;
        self.stop(m);
        if new.is_some() {
            let t = format!("{}: best time on this stage", self.store.data.called());
            self.tell(&t);
        }
    }

    /// Gamepads while two are driving.
    pub fn listen_two(&mut self, dt: f64) {
        let gear = self.gear();
        let set = &self.store.data;
        let (by, range) = (set.split.who(gear), set.settings.wheel_range);
        let pads = self.pads.each(dt, set.wheel.as_ref());
        let wheel = self.pads.wheel(set.wheel.as_ref(), range);
        let Some(duo) = &mut self.duo else { return };
        let gone = (0..2).any(|i| by[i] != duo.by[i] && duo.by[i] != By::Keys);
        duo.by = by;
        duo.hands = by.map(|b| match b {
            By::Pad(n) => pads.get(n as usize).cloned().unwrap_or_default(),
            By::Wheel => Hands { drive: wheel.unwrap_or_default(), ..Hands::default() },
            By::Keys => Hands::default(),
        });
        if gone {
            self.pause();
            return self.tell("The gamepad or wheel is gone");
        }
        for i in 0..2 {
            let pressed = self.duo.as_mut().map_or(vec![], |d| std::mem::take(&mut d.hands[i].pressed));
            for p in pressed {
                match p {
                    Press::Y => self.next_camera(i),
                    Press::Up => self.lamps_two(),
                    Press::X => self.drive_key(KeyCode::KeyH),
                    Press::Start => return self.pause(),
                    _ => {}
                }
            }
        }
    }
    fn next_camera(&mut self, i: usize) {
        let d = &mut self.store.data;
        let c = if i == 0 { &mut d.settings.camera } else { &mut d.split.camera };
        *c = (*c + 1) % 5;
        self.apply();
        self.store.save();
    }
    fn lamps_two(&mut self) {
        let Some(duo) = &mut self.duo else { return };
        self.game.lamps ^= true;
        duo.g.lamps = self.game.lamps;
    }
    /// A key while two are driving.
    pub fn key_two(&mut self, k: KeyCode) {
        let Some(by) = self.duo.as_ref().map(|d| d.by) else { return };
        let alone = (0..2).find(|i| by[*i] == By::Keys && by[1 - i] != By::Keys);
        match k {
            KeyCode::Escape | KeyCode::KeyP => self.pause(),
            KeyCode::KeyC if by.contains(&By::Keys) => self.next_camera(alone.unwrap_or(0)),
            KeyCode::Slash if by == [By::Keys; 2] => self.next_camera(1),
            KeyCode::KeyL => self.lamps_two(),
            KeyCode::KeyH => {
                self.store.data.settings.hud ^= true;
                self.store.save();
            }
            _ => {}
        }
    }

    /// One picture of both drives, on the road or with the pause page over them.
    pub fn frame_two(&mut self, now: Instant, whole: f64) {
        let dt = whole.min(0.1);
        let driving = matches!(self.state, State::Drive);
        let sheets = [self.two(1), self.two(2)];
        let on = self.on_road();
        let fast = self.fast;
        let d = &self.store.data;
        let (set, names, split) = (&d.settings, [d.called(), d.split.called()], &d.split);
        let (Some(sc), Some(duo)) = (&mut self.screen, &mut self.duo) else { return };
        let Duo { g, half, round, by, held, over, hands, quick } = &mut **duo;
        let mut gs = [&mut self.game, g];
        let keys = |i: usize| (by[i] == By::Keys).then(|| Keys::of(&self.keys, (by[1 - i] == By::Keys).then_some(i)));
        let run = if driving { dt } else { 0.0 };
        if fast && !*quick {
            gs.iter_mut().for_each(|g| g.auto = true);
        }
        *quick = fast;
        if driving {
            self.blind -= dt;
            round.t += if fast { 0.5 } else { dt };
            for i in 0..2 {
                let g = &mut *gs[i];
                let k = keys(i);
                // Whoever is done stands and waits for the other.
                let stop = matches!(g.race.phase, Phase::Done | Phase::Retired);
                g.auto &= !stop;
                let input = match &k {
                    _ if stop => Input { brake: (g.v.speed > 2.0) as u8 as f64, handbrake: 1.0, ..Input::default() },
                    _ if self.blind > 0.0 => Input { throttle: 1.0, ..Input::default() },
                    Some(k) => k.drive,
                    None => hands[i].drive,
                };
                if !g.rolling {
                    g.wait = Some(round.wait(i)).filter(|w| *w > 5.0);
                    g.race.hold = g.wait.is_some();
                }
                if let Some(s) = &sheets[i] {
                    g.compare(s);
                }
                g.hand = match by[i] {
                    By::Pad(_) => "A",
                    By::Wheel => "Handbrake",
                    By::Keys if i == 1 && by[0] == By::Keys => "Right Shift",
                    By::Keys => "Space",
                };
                if i == 1 {
                    sc.r.swap(half);
                }
                g.left += if fast { 0.5 } else { dt };
                while g.left >= STEP {
                    g.left -= STEP;
                    g.step(&input, Some(&mut sc.r));
                    g.aided &= !fast;
                }
                let before = held[i];
                held[i] = if k.is_some_and(|k| k.back) || hands[i].view { before + dt } else { 0.0 };
                if before < 0.4 && held[i] >= 0.4 {
                    g.recover();
                    sc.r.moved();
                }
                if matches!(g.race.phase, Phase::Done | Phase::Retired) {
                    over[i] += dt;
                }
                if i == 1 {
                    sc.r.swap(half);
                }
            }
        }
        // From here to the end of the picture both cars are where they are drawn.
        let mut poses = [0, 1].map(|i| {
            let g = &mut *gs[i];
            let mut p = g.trail.blend(g.left / STEP);
            p.swap(&mut g.v);
            g.v.dress(g.left / STEP);
            p
        });
        let seen = [0, 1].map(|i| {
            let (v, colour) = (&gs[i].v, COLOURS[i]);
            let ghost = (gs[i].race.phase != Phase::Arrive).then(|| Ghost {
                id: 1 + i as u32,
                pos: v.pos,
                quat: v.quat,
                steer: (v.wheels[0].steer + v.wheels[1].steer) / 2.0,
                spin: v.wheels[2].spin,
                strength: 1.0,
                tint: flick::net::party::tint(colour),
            });
            Mate { name: names[i].clone(), colour, s: ghost.map(|_| gs[i].s), ghost }
        });
        let (w, h) = (sc.config.width, sc.config.height);
        let parts = split.parts(w, h);
        // In half a window the display would be too small to read.
        let zoom = if split.beside { 1.3 } else { 1.15 };
        let mut views = [self.view; 2];
        for i in 0..2 {
            let g = &mut *gs[i];
            g.mates = vec![seen[1 - i].clone()];
            let mut to = hands[i].glance;
            keys(i).iter().for_each(|k| (0..3).for_each(|n| to[n] |= k.look[n]));
            g.cam.snap = if driving { snap(to) } else { None };
            g.cam.look = if driving { [hands[i].sticks[2], hands[i].sticks[3]] } else { [0.0; 2] };
            let [_, _, a, b] = parts[i];
            views[i] = g.cam.update(&g.stage, &g.v, run).fit(a as f32 / b as f32);
            if driving {
                g.hear(&views[i], dt);
            }
        }
        self.view = views[0];
        let (tex, waited) = sc.page();
        let Some(tex) = tex else {
            self.auto.pause();
            (0..2).for_each(|i| poses[i].swap(&mut gs[i].v));
            // Hidden behind other windows, say. Nothing else holds the loop back then.
            std::thread::sleep(std::time::Duration::from_millis(30));
            return;
        };
        let to = tex.texture.create_view(&Default::default());
        for i in 0..2 {
            let g = &mut *gs[i];
            let [x, y, a, b] = parts[i];
            let shot = Shot {
                dirt: set.dirt,
                trip: g.trip(None, set.mph),
                scale: set.render_scale as f32 / 100.0 * self.auto.k as f32,
                detail: detail(set),
                ghosts: g.haunts(),
                part: Some([x, y]),
                small: h as f32 / b as f32,
                ..Shot::new(views[i], Some(&g.v), g.lamps, run as f32)
            };
            if i == 1 {
                sc.r.swap(half);
            }
            sc.r.draw(&g.stage, &shot, &to, a, b);
            if i == 1 {
                sc.r.swap(half);
            }
        }
        (0..2).for_each(|i| poses[i].swap(&mut gs[i].v));
        for i in 0..2 {
            let g = &mut *gs[i];
            let [x, y, a, b] = parts[i];
            if driving && set.hud {
                g.show(&mut sc.ui, &views[i], [a, b], Some(zoom), set, dt);
            } else {
                g.hud.tick(run);
                sc.ui.begin(a, b, zoom);
            }
            sc.ui.part = Some([x, y]);
            if driving && over[i] > 3.0 && on[1 - i] {
                let u = sc.ui.u;
                bar::toast(&mut sc.ui, [a as f32 / u, b as f32 / u], &format!("{} is still driving", names[1 - i]));
            }
            sc.ui.draw(&to);
        }
        let page = sc.ui.begin(w, h, set.ui_scale as f32 / 100.0);
        let [x, y, ..] = parts[1].map(|v| v as f32 / sc.ui.u);
        let line = if split.beside { [x - 2.0, 0.0, 4.0, page[1]] } else { [0.0, y - 2.0, page[0], 4.0] };
        sc.ui.fill(line, 0.0, flick::render::ui::INK);
        if driving && set.hud {
            let first = [0, 1, 2].map(|k| Some((gs[0].times[k]? > gs[1].times[k]?) as usize));
            let who = [0, 1].map(|i| (COLOURS[i], gs[i].s));
            flick::hud::between(&mut sc.ui, page, split.beside, &gs[0].stage, &gs[0].race, who, first);
        }
        sc.ui.draw(&to);
        let page = sc.ui.begin(w, h, 1.0);
        if let State::Menu(m) = &mut self.state {
            m.driving = on;
            m.draw(&mut sc.ui, page, &self.store.data, &self.atlas);
        }
        if let Some((t, _)) = &self.toast {
            bar::toast(&mut sc.ui, page, t);
        }
        sc.ui.draw(&to);
        if let Some(n) = self.catch.take() {
            image::save_buffer(n, &pixels(&sc.gpu, &tex.texture), w, h, image::ColorType::Rgba8).unwrap();
        }
        sc.gpu.q.present(tex);
        if set.auto_scale {
            let work = now.elapsed().saturating_sub(waited).as_secs_f64();
            if self.auto.add(whole * 1e3, work * 1e3) && self.bench.is_some() {
                println!("{:.1} s: {:.0} %", self.times.iter().sum::<f64>(), set.render_scale as f64 * self.auto.k);
            }
        }
        if self.bench.is_some() {
            self.times.push(dt);
        }
        let done = |i: usize| over[i] > if gs[i].race.phase == Phase::Retired { 3.0 } else { 1.5 };
        if driving && done(0) && done(1) {
            self.finished_two();
        }
    }
}

/// What one player does with the keyboard.
struct Keys {
    drive: Input,
    /// Left, back, right; two at one keyboard have only back.
    look: [bool; 3],
    back: bool,
}
impl Keys {
    /// `half`: 0 has the left side of the keyboard and 1 the right one; otherwise all of it.
    fn of(keys: &HashSet<KeyCode>, half: Option<usize>) -> Keys {
        use KeyCode::*;
        let on = |i: usize, l: &[KeyCode]| half.is_none_or(|h| h == i) && l.iter().any(|k| keys.contains(k));
        let two = |a: &[KeyCode], b: &[KeyCode]| on(0, a) || on(1, b);
        let n = |b: bool| b as u8 as f64;
        Keys {
            drive: Input {
                steer: n(two(&[KeyD], &[ArrowRight])) - n(two(&[KeyA], &[ArrowLeft])),
                throttle: n(two(&[KeyW], &[ArrowUp])),
                brake: n(two(&[KeyS], &[ArrowDown])),
                handbrake: n(two(&[Space], &[ShiftRight])),
                gear_up: two(&[KeyE], &[Period]),
                gear_down: two(&[KeyQ], &[Comma]),
                ..Input::default()
            },
            look: if half.is_none() { [KeyV, KeyB, KeyN].map(|k| keys.contains(&k)) } else { [false, two(&[KeyB], &[KeyN]), false] },
            back: two(&[KeyR], &[Enter]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two at one keyboard do not touch each other's car; one alone has all of it.
    #[test]
    fn sides() {
        use KeyCode::*;
        let all: HashSet<_> = [KeyW, KeyD, KeyE, ArrowDown, ArrowLeft, ShiftRight, Enter].into();
        let (a, b) = (Keys::of(&all, Some(0)), Keys::of(&all, Some(1)));
        assert_eq!((a.drive.throttle, a.drive.brake, a.drive.steer, a.drive.handbrake, a.drive.gear_up, a.back), (1.0, 0.0, 1.0, 0.0, true, false));
        assert_eq!((b.drive.throttle, b.drive.brake, b.drive.steer, b.drive.handbrake, b.drive.gear_up, b.back), (0.0, 1.0, -1.0, 1.0, false, true));
        let c = Keys::of(&all, None);
        assert_eq!((c.drive.throttle, c.drive.brake, c.drive.steer, c.drive.handbrake), (1.0, 1.0, 0.0, 1.0));
    }
}
