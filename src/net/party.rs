//! The game's side of playing together: what it tells the session, and what the pages and the road show of it.
use super::line::Net;
use super::others::Others;
use super::wire::Pedals;
use super::*;
use crate::render::body::Ghost;
use crate::stage::Stage;
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Colours of the players, in the order of the list.
pub const COLOURS: [u32; MOST] = [0xffc400, 0x35b5ff, 0xff6a5e, 0x4fd483, 0xc58cff, 0xff9a3c, 0x5fe0d6, 0xff8ad1];

/// All that the pages show, as it was at the last picture.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub room: Room,
    pub link: Link,
    pub hard: bool,
    pub posted: bool,
    pub host: bool,
    pub wide: bool,
    pub id: u32,
    pub code: String,
    /// The clock of the host.
    pub time: f64,
    /// Seconds since we began.
    pub age: f64,
    /// Percent of what we get from the host.
    pub got: Option<u8>,
}
impl Sheet {
    pub fn over(&self) -> bool {
        matches!(self.link, Link::Lost | Link::Left | Link::Full | Link::Version | Link::Odd)
    }
    pub fn me(&self) -> Option<&Player> {
        self.room.players.iter().find(|p| p.id == self.id)
    }
    /// Those driving this round, the first starter first.
    pub fn round(&self) -> Vec<&Player> {
        let mut l: Vec<_> = self.room.players.iter().filter(|p| p.no > 0).collect();
        l.sort_by_key(|p| p.no);
        l
    }
    /// The fastest first, then those on the road, then who gave up.
    pub fn table(&self) -> Vec<&Player> {
        let mut l = self.round();
        let key = |p: &Player| {
            let here = p.drive.round == self.room.round;
            match p.drive.time.filter(|_| here) {
                Some(t) => (0, t),
                None if here && p.drive.doing == Doing::Out => (2, 0.0),
                None => (1, p.no as f64),
            }
        };
        l.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
        l
    }
    /// The others who are on their way now and can be watched, the first starter first.
    pub fn driving(&self) -> Vec<&Player> {
        let on = |p: &&Player| p.id != self.id && p.drive.round == self.room.round && p.drive.doing == Doing::Driving;
        self.round().into_iter().filter(on).collect()
    }
    pub fn colour(&self, id: u32) -> u32 {
        COLOURS[self.room.players.iter().position(|p| p.id == id).unwrap_or(0) % MOST]
    }
    /// Seconds to our own start; nothing as long as that is not known.
    pub fn wait(&self) -> Option<f64> {
        Some(self.me()?.start? - self.time)
    }
    /// What there is to tell while they come together.
    pub fn status(&self) -> String {
        if let (Link::On, Some((which, _))) = (self.link, &self.room.lacks) {
            let what = if *which == 0 { "car" } else { "road" };
            return match self.got {
                Some(p) if p >= 100 => format!("The host's {what} is here. Checking it…"),
                p => format!("You do not have the host's {what}. Getting it: {} %", p.unwrap_or(0)),
            };
        }
        let s = match self.link {
            Link::Offline if self.age > 12.0 => "No answer from the Internet yet. Is this computer connected?",
            Link::Offline => "Connecting to the Internet…",
            Link::Searching if self.age > 40.0 => "No game with this code yet. Check the code, and that the host's game is open.",
            Link::Searching => "Looking for the game…",
            Link::Knocking if self.hard => {
                "The game is found, but both networks change their ports all the time. They can hardly be connected directly. Another network for one of you helps, such as the Internet at home instead of a phone's."
            }
            Link::Knocking if self.wide && self.age > 45.0 => "The game is found, but nothing comes through yet. One of the networks may not let direct connections in.",
            Link::Knocking => "Found. Connecting…",
            Link::On if self.host && self.hard && self.room.players.len() == 1 => {
                "Somebody tries to join, but both networks change their ports all the time. Another network for one of you helps."
            }
            Link::On if self.host && self.wide && !self.posted => "Making the code known…",
            Link::On if self.host && self.wide => "Tell the others this code. They choose Join a game and type it.",
            Link::On if self.host => "Players in your network see this game when they choose Join a game.",
            Link::On => "The host chooses the stage and starts.",
            Link::Lost => "The connection to the host is lost",
            Link::Left => "The host has left the game",
            Link::Full => "This game is full",
            Link::Version => "The host has another version of the game",
            Link::Odd => "The host's car or road cannot be used here",
        };
        s.into()
    }
}

pub struct Party {
    pub net: Net,
    others: Others,
    pub sheet: Sheet,
    /// The last round we went to.
    round: u32,
    /// We are on the stage.
    pub racing: bool,
    /// That the host is gone has been said.
    pub said: bool,
    /// Station of each car, to find it again quickly.
    at: BTreeMap<u32, f64>,
    /// Something from the host is being opened.
    check: Option<Receiver<Result<(), String>>>,
}
/// Another player on the stage, for the display.
#[derive(Clone, Debug)]
pub struct Mate {
    pub name: String,
    pub colour: u32,
    /// Where on the road, if on it.
    pub s: Option<f64>,
    /// The car, if it can be seen.
    pub ghost: Option<Ghost>,
}

/// A little paler than the dot beside the name, or it is lost against the road.
pub fn tint(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|b| 0.3 + 0.7 * ((colour >> b & 255) as f32 / 255.0).powi(2))
}

fn sheet(net: &Net) -> Sheet {
    let now = net.now();
    let s = net.lock();
    Sheet {
        room: s.room(),
        link: s.link,
        hard: s.hard,
        posted: s.posted,
        host: s.host,
        wide: s.wide(),
        id: s.id,
        code: s.code.clone(),
        time: s.time(now),
        age: now,
        got: s.got(),
    }
}
impl Party {
    pub fn new(net: Net) -> Party {
        Party { sheet: sheet(&net), net, others: Others::default(), round: 0, racing: false, said: false, at: BTreeMap::new(), check: None }
    }
    pub fn tick(&mut self) {
        let now = self.net.now();
        for (id, p) in self.net.lock().poses() {
            self.others.add(id, p, now);
        }
        // Another thread opens it: it takes longer than a picture may.
        if let Some((w, b)) = self.net.lock().parcel() {
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(crate::asset::borrow(&b, w.which, &w.id, w.sum)));
            self.check = Some(rx);
        }
        match self.check.as_ref().map(|c| c.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Ok(Ok(()))) => self.check = None,
            Some(e) => {
                eprintln!("not usable: {e:?}");
                self.check = None;
                self.net.lock().refuse();
            }
        }
        self.sheet = sheet(&self.net);
    }
    /// Whether to go to the stage now.
    pub fn called(&mut self) -> bool {
        let (r, me) = (&self.sheet.room, self.sheet.me());
        let go = r.lacks.is_none() && r.phase != Phase::Lobby && r.round > self.round && me.is_some_and(|m| m.no > 0) && !self.sheet.over();
        if go {
            self.round = r.round;
            self.racing = true;
            self.others.clear();
            self.at.clear();
        }
        go
    }
    pub fn tell(&self, doing: Doing, times: &[Option<f64>; 4], penalty: f64) {
        let splits = times[..3].iter().map_while(|t| *t).collect();
        self.net.lock().drive(Drive { round: self.round, doing, splits, time: times[3], penalty });
    }
    /// One of them at a moment of our clock, `dt` after the one asked for before.
    pub fn see(&mut self, id: u32, at: f64, dt: f64, radius: f64) -> Option<(Ghost, Pedals)> {
        self.others.at(id, at, dt, radius).map(|g| (g, self.others.hands(id)))
    }
    /// The others as they are now, on this stage, but for the one who is watched.
    pub fn mates(&mut self, st: &Stage, dt: f64, radius: f64, watched: Option<u32>) -> Vec<Mate> {
        let now = self.net.now();
        let mut l = vec![];
        for p in self.sheet.round() {
            if p.id == self.sheet.id || Some(p.id) == watched || p.drive.round != self.round {
                continue;
            }
            let colour = self.sheet.colour(p.id);
            let mut ghost = self.others.at(p.id, now, dt, radius);
            let s = ghost.as_mut().map(|g| {
                g.tint = tint(colour);
                let s = st.project(g.pos[0], g.pos[2], self.at.get(&p.id).copied()).0;
                self.at.insert(p.id, s);
                s
            });
            l.push(Mate { name: p.name.clone(), colour, s, ghost });
        }
        l
    }
}
