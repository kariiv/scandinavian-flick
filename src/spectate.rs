//! Watching another player who is still on the road, from the page with the times.
use super::*;
use flick::live::{self, Live};

pub struct Spectate {
    pub live: Live,
    traces: Option<Traces>,
    back: Menu,
}

impl App {
    /// From the times to the road, to this player.
    pub fn spectate(&mut self, id: u32) {
        if self.party.as_ref().is_none_or(|p| !p.sheet.driving().iter().any(|q| q.id == id)) {
            return;
        }
        self.unrun();
        let State::Menu(back) = std::mem::replace(&mut self.state, State::Drive) else { return };
        let g = &mut self.game;
        let film = self.film.take().unwrap_or_else(|| Film::new(Set::new(&g.stage)));
        let start = Start { plan: g.plan.clone(), settings: g.v.settings, s: g.start, wreck: None, fixed: vec![], tune: Default::default() };
        let mut v = start.car(&g.stage);
        v.settings = g.v.settings;
        g.stage.stand();
        let traces = self.screen.as_mut().map(|s| s.r.set_aside(&g.stage, &g.car.id));
        if let Some((snd, co)) = &mut g.snd {
            snd.hush();
            co.rest();
            snd.moved();
            snd.music(None);
            snd.still(false);
        }
        self.keys.clear();
        self.bare = false;
        self.state = State::Live(Box::new(Spectate { live: Live::new(v, id, film), traces, back }));
    }
    /// Back to the times, with everything as it was.
    pub fn unspectate(&mut self) {
        if !matches!(self.state, State::Live(_)) {
            return;
        }
        let State::Live(l) = std::mem::replace(&mut self.state, State::Drive) else { return };
        let g = &mut self.game;
        g.tape.stand(&g.stage, g.tape.len());
        if let (Some(s), Some(t)) = (&mut self.screen, l.traces) {
            s.r.put_back(&g.stage, t);
        }
        if let Some((snd, _)) = &mut g.snd {
            snd.hush();
            snd.moved();
        }
        g.cam.cut();
        self.film = Some(l.live.film);
        self.stop(l.back);
    }
    pub fn key_live(&mut self, k: Key) {
        let (State::Live(l), Some(p)) = (&mut self.state, &self.party) else { return };
        if l.live.key(k, &p.sheet) == Some(live::Do::Leave) {
            self.unspectate();
        }
    }
    pub fn point_live(&mut self, x: f32, y: f32, click: bool) {
        let (State::Live(l), Some(p)) = (&mut self.state, &self.party) else { return };
        if l.live.point(x, y, click, &p.sheet) == Some(live::Do::Leave) {
            self.unspectate();
        }
    }

    pub fn frame_live(&mut self, now: Instant, whole: f64) {
        let dt = whole.min(0.1);
        let on = match (&mut self.state, &self.party) {
            (State::Live(l), Some(p)) => l.live.follow(&p.sheet, dt),
            _ => false,
        };
        if !on {
            self.unspectate();
            return self.tell("Nobody is on the road any more");
        }
        let (State::Live(l), Some(p), Some(sc)) = (&mut self.state, &mut self.party, &mut self.screen) else { return };
        let (g, l, set) = (&mut self.game, &mut l.live, &self.store.data.settings);
        l.mph = set.mph;
        let snd = g.snd.as_mut().map(|s| &mut s.0);
        if l.run(&g.stage, p, dt, Some(&mut sc.r), snd) {
            sc.r.moved();
        }
        // From here to the end of the picture the car is where it is drawn.
        let t = l.left / STEP;
        let mut pose = l.car.trail.blend(t);
        pose.swap(&mut l.car.v);
        l.car.v.dress(t);
        let (view, lens) = l.film.view(&g.stage, &l.car.v, l.car.s, l.eye(), 0.0, dt);
        self.view = view;
        if let Some((snd, _)) = &mut g.snd {
            snd.still(!l.car.seen());
            snd.update(&g.stage, &l.car.v, &view, l.ear(), dt);
        }
        let ghosts: Vec<_> = p.mates(&g.stage, dt, g.car.wheel.radius, Some(l.id)).into_iter().filter_map(|m| m.ghost).collect();
        let (tex, waited) = sc.page();
        let Some(tex) = tex else {
            self.auto.pause();
            pose.swap(&mut l.car.v);
            // Hidden behind other windows, say. Nothing else holds the loop back then.
            std::thread::sleep(std::time::Duration::from_millis(30));
            return;
        };
        let to = tex.texture.create_view(&Default::default());
        let (w, h) = (sc.config.width, sc.config.height);
        let who = p.sheet.room.players.iter().find(|q| q.id == l.id);
        let clock = who.and_then(|q| live::way(q, p.sheet.time)).unwrap_or(0.0).max(0.0);
        let trip = Trip { way: (l.car.s - g.start).max(0.0), clock, mph: set.mph };
        let scale = set.render_scale as f32 / 100.0 * self.auto.k as f32;
        let car = l.car.seen().then_some(&l.car.v);
        let shot = Shot { lens, ghosts, trip, scale, dirt: set.dirt, detail: detail(set), ..Shot::new(view, car, l.car.lamps, dt as f32) };
        sc.r.draw(&g.stage, &shot, &to, w, h);
        pose.swap(&mut l.car.v);
        let page = sc.ui.begin(w, h, 1.0);
        l.draw(&mut sc.ui, page, &p.sheet, &g.stage);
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
            self.auto.add(whole * 1e3, work * 1e3);
        }
    }
}
