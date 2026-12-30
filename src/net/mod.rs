//! Several players on one stage, each on their own computer. One of them is the host: everybody talks to the host,
//! who passes on what the others need. Everything is said again and again as it stands now, so nothing has to arrive.
//! There is no server and no relay; how players find each other over the Internet is in `table`.
use crate::store::{Plan, Settings};
use crate::{asset, data, rally};
use std::collections::VecDeque;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};

pub mod fetch;
pub mod line;
pub mod others;
pub mod party;
pub mod table;
pub mod wire;
use fetch::{Fetch, Want};
use table::Table;
use wire::{Bad, Keys, Kind, Pose};

/// Raise it when packets, stages or the way cars drive change: only equal games can play together.
pub const PROTO: u8 = 14;
/// Players with the host.
pub const MOST: usize = 8;
/// Seconds from the last player being ready to the first start: a word from the co-driver and the countdown.
const HEAD_START: f64 = 12.0;
/// Seconds between two cars, as at the rally weekend. The host may choose another.
pub const GAPS: [u16; 5] = [120, 60, 30, 10, 0];
/// Seconds without a word until somebody is taken to be gone.
const SILENCE: f64 = 12.0;
const HOST: &str = "host";
const GUEST: &str = "guest";

/// What is the same for everybody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(rename = "g")]
    pub auto_gear: bool,
    #[serde(rename = "s")]
    pub steer_assist: u8,
    #[serde(rename = "a")]
    pub abs: bool,
    #[serde(rename = "t")]
    pub tc: u8,
    #[serde(rename = "e")]
    pub stability: u8,
    #[serde(rename = "d")]
    pub damage: u8,
}
impl Rules {
    pub fn of(s: &Settings) -> Rules {
        Rules { auto_gear: s.auto_gear, steer_assist: s.steer_assist, abs: s.abs, tc: s.tc, stability: s.stability, damage: s.damage }
    }
    pub fn put(&self, s: &mut Settings) {
        (s.auto_gear, s.steer_assist, s.abs) = (self.auto_gear, self.steer_assist.min(2), self.abs);
        (s.tc, s.stability, s.damage) = (self.tc.min(2), self.stability.min(2), self.damage.min(2));
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub plan: Plan,
    pub rules: Rules,
    /// Seconds between two starts.
    pub gap: u16,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    #[default]
    #[serde(rename = "l")]
    Lobby,
    #[serde(rename = "b")]
    Loading,
    /// At the start.
    #[serde(rename = "r")]
    Ready,
    #[serde(rename = "d")]
    Driving,
    #[serde(rename = "f")]
    Finished,
    /// Gave up.
    #[serde(rename = "o")]
    Out,
}
impl Doing {
    pub fn on_stage(self) -> bool {
        matches!(self, Doing::Loading | Doing::Ready | Doing::Driving)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Lobby,
    Loading,
    Race,
}
/// How a player's drive stands. On the line it is a list without names: a room has to fit into one packet.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Drive {
    /// Of which round.
    pub round: u32,
    pub doing: Doing,
    pub splits: Vec<f64>,
    pub time: Option<f64>,
    pub penalty: f64,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub drive: Drive,
    /// When it starts, by the clock of the host, and its place in the order.
    pub start: Option<f64>,
    pub no: u8,
    /// Milliseconds to the host and back.
    pub ping: u16,
    /// Percent of the host's car or road that is here, as long as something is missing.
    pub got: Option<u8>,
}
impl Serialize for Drive {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.round, self.doing, &self.splits, self.time, self.penalty).serialize(s)
    }
}
impl Serialize for Player {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.id, &self.name, &self.drive, self.start, self.no, self.ping, self.got).serialize(s)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Room {
    #[serde(rename = "o")]
    pub offer: Offer,
    /// Sums of the car and the road.
    #[serde(rename = "g")]
    sums: [u64; 2],
    #[serde(rename = "r")]
    pub round: u32,
    #[serde(rename = "h")]
    pub phase: Phase,
    /// The host comes first.
    #[serde(rename = "p")]
    pub players: Vec<Player>,
    /// The clock of the host.
    t: f64,
    /// The latest time heard from this guest, and how long ago.
    echo: Option<(f64, f64)>,
    /// What of it is not here yet: 0 the car or 1 the road, and its name.
    #[serde(skip)]
    pub lacks: Option<(u8, String)>,
}
/// From a guest to the host.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Me {
    name: String,
    drive: Drive,
    t: f64,
    ping: u16,
    got: Option<u8>,
}
/// Left in the table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Note {
    id: u32,
    at: Vec<SocketAddr>,
    /// Ports seen lately, if the router takes another one for everybody.
    ports: Vec<u16>,
}

/// How far a guest has come, or whether others can come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// The Internet has not answered yet.
    Offline,
    /// The host is not found yet.
    Searching,
    /// Found; now a way through both routers is needed.
    Knocking,
    /// For the host: others can find us.
    On,
    Lost,
    Left,
    Full,
    Version,
    /// The host's car or road cannot be used here.
    Odd,
}

struct Peer {
    id: u32,
    at: SocketAddr,
    seq: u32,
    heard: f64,
    me: Me,
    /// Not passed on yet.
    pose: Vec<Pose>,
    /// The clock it sent last, and when that came.
    echo: Option<(f64, f64)>,
    start: Option<f64>,
    no: u8,
    /// Pieces it waits for.
    wants: VecDeque<(u8, u16)>,
}
/// Somebody who may be behind these addresses.
struct Try {
    id: u32,
    at: Vec<SocketAddr>,
    ports: Vec<u16>,
    ip: Option<Ipv4Addr>,
    until: f64,
    next: f64,
    /// Ports still to be knocked at.
    spray: Vec<u16>,
    rounds: u32,
}

pub struct Session {
    pub code: String,
    pub host: bool,
    pub id: u32,
    pub link: Link,
    /// Both routers take another port for everybody: this will hardly work.
    pub hard: bool,
    /// Our note is in the table.
    pub posted: bool,
    keys: Keys,
    lan: bool,
    seq: u32,
    me: Me,
    room: Room,
    peers: Vec<Peer>,
    /// Who said goodbye. Whoever joins again has a new number.
    gone: Vec<u32>,
    tries: Vec<Try>,
    table: Option<Table>,
    /// Addresses of this computer itself.
    local: Vec<SocketAddr>,
    /// Number of the last note read, the note left last and when it is due again.
    read: i64,
    note: Option<(Note, f64)>,
    look: f64,
    say: f64,
    began: f64,
    loading: f64,
    /// The clock of the host less ours, how long the way there and back took, and when that was.
    clock: Option<(f64, f64, f64)>,
    poses: Vec<(u32, Pose)>,
    pass: f64,
    out: Vec<(SocketAddr, Vec<u8>)>,
    /// What we get from the host.
    fetch: Option<Fetch>,
    /// For tests: what is here does not count.
    #[cfg(test)]
    bare: bool,
}

fn private(a: &SocketAddr) -> bool {
    match a.ip() {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.segments()[0] & 0xffc0 == 0xfe80,
    }
}
/// What the host's car and road are, for guests to compare.
fn sums(p: &Plan) -> [u64; 2] {
    [data::kit(&p.car).sum(), p.place().sum()]
}
/// To the millisecond.
fn short(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}
/// Names are short and in one line.
pub fn tidy_name(n: &str) -> String {
    n.chars().filter(|c| !c.is_control()).take(16).collect::<String>().trim().into()
}

impl Session {
    pub fn host(code: String, lan: bool, name: &str, offer: Offer, now: f64) -> Session {
        let mut s = Session::new(code, true, lan, name, now);
        s.room.sums = sums(&offer.plan);
        s.room.offer = offer;
        s.link = if lan { Link::On } else { Link::Offline };
        s
    }
    /// `at`: where the host is, if that is known.
    pub fn guest(code: String, at: Option<SocketAddr>, name: &str, now: f64) -> Session {
        let mut s = Session::new(code, false, at.is_some(), name, now);
        s.link = if at.is_some() { Link::Knocking } else { Link::Offline };
        s.tries.extend(at.map(|a| Try::new(0, vec![a], vec![], f64::MAX)));
        s
    }
    fn new(code: String, host: bool, lan: bool, name: &str, now: f64) -> Session {
        let keys = Keys::new(&code);
        let id = u32::from_le_bytes(wire::random()) | 1;
        Session {
            host,
            id,
            link: Link::Offline,
            hard: false,
            posted: false,
            table: (!lan).then(|| Table::new(&keys.place)),
            code,
            keys,
            lan,
            seq: 0,
            me: Me { name: tidy_name(name), ..Me::default() },
            room: Room::default(),
            peers: vec![],
            gone: vec![],
            tries: vec![],
            local: vec![],
            read: 0,
            note: None,
            look: 0.0,
            say: 0.0,
            began: now,
            loading: 0.0,
            clock: None,
            poses: vec![],
            pass: 0.0,
            out: vec![],
            fetch: None,
            #[cfg(test)]
            bare: false,
        }
    }
    /// Doors to the public table, once their addresses are known.
    pub fn doors(&mut self, l: Vec<SocketAddrV4>) {
        if let Some(t) = &mut self.table {
            t.doors = l;
        }
    }
    pub fn local(&mut self, l: Vec<SocketAddr>) {
        self.local = l;
    }
    pub fn wide(&self) -> bool {
        !self.lan
    }

    /// The clock of the host.
    pub fn time(&self, now: f64) -> f64 {
        now + self.clock.map_or(0.0, |c| c.0)
    }
    /// Everybody and everything as known here.
    pub fn room(&self) -> Room {
        let mut r = self.room.clone();
        if self.host {
            r.players = self.players();
        } else if let Some(p) = r.players.iter_mut().find(|p| p.id == self.id) {
            // Our own drive we know better.
            p.drive = self.me.drive.clone();
        }
        r
    }
    fn players(&self) -> Vec<Player> {
        let own = self.room.players.first().cloned().unwrap_or_default();
        let first = Player { id: self.id, name: self.me.name.clone(), drive: self.me.drive.clone(), ping: 0, got: None, ..own };
        let rest = self.peers.iter().map(|p| Player {
            id: p.id,
            name: p.me.name.clone(),
            drive: p.me.drive.clone(),
            start: p.start,
            no: p.no,
            ping: p.me.ping,
            got: p.me.got,
        });
        std::iter::once(first).chain(rest).collect()
    }
    pub fn poses(&mut self) -> Vec<(u32, Pose)> {
        std::mem::take(&mut self.poses)
    }

    // ---- what the game tells ----

    pub fn offer(&mut self, o: Offer) {
        if self.host && self.room.phase == Phase::Lobby && self.room.offer != o {
            self.room.sums = sums(&o.plan);
            self.room.offer = o;
            self.say = 0.0;
        }
    }
    pub fn drive(&mut self, mut d: Drive) {
        d.splits.iter_mut().chain(&mut d.time).chain([&mut d.penalty]).for_each(|t| *t = short(*t));
        if self.me.drive != d {
            self.me.drive = d;
            self.say = 0.0;
        }
    }
    /// Where our own car is.
    pub fn pose(&mut self, p: Pose) {
        if self.host {
            let list = [&self.id.to_le_bytes()[..], &p.bytes()].concat();
            let to: Vec<_> = self.peers.iter().map(|p| p.at).collect();
            to.into_iter().for_each(|a| self.send(a, Kind::Poses, &list));
        } else if let (Link::On, Some(h)) = (self.link, self.peers.first()) {
            self.send(h.at, Kind::Pose, &p.bytes());
        }
    }
    /// Those who are still on the stage.
    pub fn underway(&self) -> Vec<String> {
        self.players().into_iter().filter(|p| p.drive.doing.on_stage()).map(|p| p.name).collect()
    }
    /// The host sends everybody who is not driving to the stage.
    pub fn start(&mut self, now: f64) {
        if !self.host {
            return;
        }
        // The first time as they came; later the slowest goes first, as at the rally.
        let round = self.room.round;
        let mut l: Vec<Player> = self.players().into_iter().filter(|p| !p.drive.doing.on_stage()).collect();
        if round > 0 {
            let rank = |p: &Player| p.drive.time.filter(|_| p.drive.round == round).unwrap_or(f64::MAX);
            l.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        }
        let order: Vec<u32> = l.iter().map(|p| p.id).collect();
        let no = |id: u32| order.iter().position(|o| *o == id).map_or(0, |i| i as u8 + 1);
        self.room.players = vec![Player { no: no(self.id), ..Player::default() }];
        for p in &mut self.peers {
            (p.no, p.start) = (no(p.id), None);
        }
        (self.room.round, self.room.phase) = (round + 1, Phase::Loading);
        (self.loading, self.say) = (now, 0.0);
    }
    /// Says goodbye; what is in `tick`'s list has to be sent still.
    pub fn leave(&mut self) {
        let to: Vec<_> = self.peers.iter().map(|p| p.at).collect();
        for _ in 0..3 {
            to.iter().for_each(|a| self.send(*a, Kind::Bye, &[]));
        }
    }

    // ---- packets ----

    fn send(&mut self, to: SocketAddr, kind: Kind, body: &[u8]) {
        self.seq += 1;
        self.out.push((to, self.keys.seal(self.id, self.seq, kind, body)));
    }

    pub fn hear(&mut self, from: SocketAddr, b: &[u8], now: f64) {
        if let Some(t) = &mut self.table {
            if t.hear(from, b, now) {
                return;
            }
        }
        if self.host && self.lan && b == line::ASK && private(&from) {
            let p = &self.room.offer.plan;
            let f = line::Found {
                code: self.code.clone(),
                name: self.me.name.clone(),
                stage: p.stage.clone(),
                title: p.place().name.clone(),
                players: 1 + self.peers.len() as u8,
                proto: PROTO,
            };
            self.out.push((from, [line::TELL, &serde_json::to_vec(&f).unwrap()].concat()));
            return;
        }
        let p = match self.keys.open(b) {
            Ok(p) => p,
            Err(Bad::Version) => {
                // Only from where the host may be; anybody can send this.
                if !self.host && self.link == Link::Knocking && self.tries.iter().any(|t| t.at.contains(&from)) {
                    self.link = Link::Version;
                }
                return;
            }
            Err(_) => return,
        };
        if p.from == self.id {
            return;
        }
        if let Some(q) = self.peers.iter_mut().find(|q| q.id == p.from) {
            if p.seq > q.seq {
                (q.seq, q.heard, q.at) = (p.seq, now, from);
            } else if !matches!(p.kind, Kind::Want | Kind::Piece) {
                // What stands now has come already. Only for files the order does not matter.
                return;
            }
        }
        if self.host { self.from_guest(p, from, now) } else { self.from_host(p, from, now) }
    }
    fn from_guest(&mut self, p: wire::Packet, from: SocketAddr, now: f64) {
        // A packet may come in after a goodbye that was sent later.
        if self.gone.contains(&p.from) {
            return;
        }
        match p.kind {
            Kind::Me => {
                let Ok(mut me) = serde_json::from_slice::<Me>(&p.body) else { return };
                me.name = tidy_name(&me.name);
                me.drive.splits.truncate(3);
                let i = self.peers.iter().position(|q| q.id == p.from);
                if i.is_none() && self.peers.len() + 1 >= MOST {
                    return self.send(from, Kind::Full, &[]);
                }
                let i = i.unwrap_or_else(|| {
                    self.tries.retain(|t| t.id != p.from);
                    self.say = 0.0;
                    let me = Me::default();
                    self.peers.push(Peer { id: p.from, at: from, seq: p.seq, heard: now, me, pose: vec![], echo: None, start: None, no: 0, wants: VecDeque::new() });
                    self.peers.len() - 1
                });
                let q = &mut self.peers[i];
                if q.me.drive != me.drive {
                    self.say = 0.0;
                }
                (q.echo, q.me) = (Some((me.t, now)), me);
            }
            Kind::Pose => {
                if let (Some(q), Some(b)) = (self.peers.iter_mut().find(|q| q.id == p.from), Pose::read(&p.body)) {
                    if q.pose.len() < 4 {
                        q.pose.push(b);
                    }
                    self.poses.push((p.from, b));
                }
            }
            Kind::Want => {
                let Some((which, sum, l)) = fetch::read(&p.body) else { return };
                if self.room.sums.get(which as usize) != Some(&sum) {
                    return;
                }
                if let Some(q) = self.peers.iter_mut().find(|q| q.id == p.from) {
                    // Of what it wanted before the stage was changed it needs nothing more.
                    let room = 600usize.saturating_sub(q.wants.len());
                    q.wants.extend(l.into_iter().map(|i| (which, i)).take(room));
                }
            }
            Kind::Bye => {
                self.peers.retain(|q| q.id != p.from);
                if !self.gone.contains(&p.from) {
                    self.gone.truncate(63);
                    self.gone.insert(0, p.from);
                }
            }
            // It has come through; this answer opens our side for that address, too.
            Kind::Knock if !self.peers.iter().any(|q| q.id == p.from) => self.send(from, Kind::Knock, &[]),
            _ => {}
        }
        self.poses.truncate(400);
    }
    fn from_host(&mut self, p: wire::Packet, from: SocketAddr, now: f64) {
        let known = self.peers.first().is_some_and(|h| h.id == p.from);
        match p.kind {
            Kind::Room => {
                let Ok(mut r) = serde_json::from_slice::<Room>(&p.body) else { return };
                if !known {
                    // Once there is a host there is no other.
                    if !self.peers.is_empty() {
                        return;
                    }
                    let me = Me::default();
                    self.peers.push(Peer { id: p.from, at: from, seq: p.seq, heard: now, me, pose: vec![], echo: None, start: None, no: 0, wants: VecDeque::new() });
                    self.tries.clear();
                    self.table = None;
                }
                r.players.truncate(MOST);
                if !matches!(self.link, Link::Odd | Link::Version) && self.settle(&mut r).is_none() {
                    self.link = Link::Version;
                }
                if matches!(self.link, Link::Odd | Link::Version) {
                    return;
                }
                for p in &mut r.players {
                    p.name = tidy_name(&p.name);
                    p.drive.splits.truncate(3);
                }
                if let Some((t, held)) = r.echo {
                    let trip = (now - t - held).max(0.0);
                    // The quickest trip tells the time best; an old one not for ever.
                    if self.clock.is_none_or(|c| trip <= c.1 || now - c.2 > 60.0) {
                        self.clock = Some((r.t + trip / 2.0 - now, trip, now));
                    }
                    self.me.ping = (trip * 1000.0).min(9999.0) as u16;
                }
                (self.room, self.link) = (r, Link::On);
            }
            Kind::Poses if known => {
                for c in p.body.chunks_exact(4 + Pose::SIZE).take(4 * MOST) {
                    let id = u32::from_le_bytes(c[..4].try_into().unwrap());
                    if let Some(b) = Pose::read(&c[4..]).filter(|_| id != self.id) {
                        self.poses.push((id, b));
                    }
                }
                self.poses.truncate(400);
            }
            Kind::Piece if known => {
                if let Some(f) = &mut self.fetch {
                    f.hear(&p.body, now);
                }
            }
            Kind::Bye if known => self.link = Link::Left,
            Kind::Full if self.peers.is_empty() => self.link = Link::Full,
            Kind::Knock if self.peers.is_empty() => {
                match self.tries.iter_mut().find(|t| t.id == p.from || t.id == 0) {
                    Some(t) if t.at.contains(&from) => {}
                    Some(t) => t.at.insert(0, from),
                    None => self.tries.push(Try::new(p.from, vec![from], vec![], now + 30.0)),
                }
                self.greet(from, now);
            }
            _ => {}
        }
    }
    /// Finds the host's car and road here. What is missing is asked for. Nothing if this cannot be driven at all.
    fn settle(&mut self, r: &mut Room) -> Option<()> {
        let p = &mut r.offer.plan;
        let mut lack = None;
        for (which, id) in [&mut p.car, &mut p.stage].into_iter().enumerate() {
            // Names from outside say nothing of what we have been lent before.
            if asset::lent(id) {
                return None;
            }
            let (which, sum) = (which as u8, r.sums[which]);
            match self.here(which, id, sum) {
                Some(name) => *id = name,
                // Without a sum there is nothing to be had.
                None if sum == 0 => return None,
                None => lack = lack.or(Some(Want { which, id: id.clone(), sum })),
            }
        }
        r.lacks = lack.clone().map(|w| (w.which, w.id));
        match lack {
            Some(w) => {
                if self.fetch.as_ref().is_none_or(|f| f.want != w) {
                    self.fetch = Some(Fetch::new(w));
                }
            }
            None => {
                self.fetch = None;
                let plan = r.offer.plan.clone();
                r.offer.plan.check();
                if plan != r.offer.plan {
                    return None;
                }
            }
        }
        Some(())
    }
    /// Our name for a car or road of the host, if it is here.
    fn here(&self, which: u8, id: &str, sum: u64) -> Option<String> {
        let sum_of = |id: &str| if which == 0 { data::find(id).map(|k| k.sum()) } else { rally::find(id).map(|p| p.sum()) };
        #[cfg(test)]
        let own = !self.bare;
        #[cfg(not(test))]
        let own = true;
        if own && sum_of(id) == Some(sum) {
            return Some(id.into());
        }
        let name = asset::lent_name(id, sum);
        sum_of(&name).map(|_| name)
    }
    /// A bundle that is complete; it still has to be opened (`asset::borrow`).
    pub fn parcel(&mut self) -> Option<(Want, Vec<u8>)> {
        let f = self.fetch.as_mut()?;
        f.take().map(|b| (f.want.clone(), b))
    }
    /// Percent of what we get from the host.
    pub fn got(&self) -> Option<u8> {
        self.fetch.as_ref().map(|f| (f.part() * 100.0) as u8)
    }
    /// It could not be opened.
    pub fn refuse(&mut self) {
        if !self.host {
            self.link = Link::Odd;
        }
    }

    fn greet(&mut self, to: SocketAddr, now: f64) {
        self.me.t = short(now);
        self.me.got = self.got();
        let b = serde_json::to_vec(&self.me).unwrap();
        self.send(to, Kind::Me, &b);
    }

    // ---- as time goes by ----

    /// What has to be sent now.
    pub fn tick(&mut self, now: f64) -> Vec<(SocketAddr, Vec<u8>)> {
        let over = matches!(self.link, Link::Lost | Link::Left | Link::Full | Link::Version | Link::Odd);
        if !over {
            self.meet(now);
            self.knock(now);
        }
        if self.host {
            self.peers.retain(|p| now - p.heard < SILENCE);
            self.steer(now);
        } else if self.link == Link::On && self.peers.first().is_none_or(|h| now - h.heard > SILENCE) {
            self.link = Link::Lost;
        }
        if now >= self.say && !over {
            // Often while everybody waits for it, seldom while they drive.
            self.say = now + if self.me.drive.doing == Doing::Driving { 0.5 } else { 0.25 };
            if self.host {
                let mut r = self.room();
                r.t = short(now);
                for i in 0..self.peers.len() {
                    r.echo = self.peers[i].echo.map(|(t, at)| (t, short(now - at)));
                    let b = serde_json::to_vec(&r).unwrap();
                    self.send(self.peers[i].at, Kind::Room, &b);
                }
            } else if let (Link::On, Some(h)) = (self.link, self.peers.first()) {
                self.greet(h.at, now);
            }
        }
        // While somebody drives, the cars go first.
        let calm = self.room.phase == Phase::Lobby;
        if let (Some(f), Link::On, Some(h)) = (&mut self.fetch, self.link, self.peers.first().map(|h| h.at)) {
            let l = f.ask(now, if calm { 512 } else { 24 });
            l.iter().for_each(|b| self.send(h, Kind::Want, b));
        }
        for i in 0..if self.host { self.peers.len() } else { 0 } {
            for _ in 0..if calm { 24 } else { 2 } {
                let Some((which, n)) = self.peers[i].wants.pop_front() else { break };
                let p = &self.room.offer.plan;
                let all = if which == 0 { data::kit(&p.car).whole() } else { p.place().whole() };
                if let Some(b) = fetch::piece(which, self.room.sums[which as usize], all, n) {
                    self.send(self.peers[i].at, Kind::Piece, &b);
                }
            }
        }
        // Where each of the guests is, for the others.
        if self.host && now >= self.pass {
            self.pass = now + 0.015;
            let l: Vec<(u32, Pose)> = self.peers.iter_mut().flat_map(|p| p.pose.drain(..).map(|b| (p.id, b)).collect::<Vec<_>>()).collect();
            for i in 0..self.peers.len() {
                let (id, at) = (self.peers[i].id, self.peers[i].at);
                let b: Vec<u8> = l.iter().filter(|p| p.0 != id).flat_map(|p| p.0.to_le_bytes().into_iter().chain(p.1.bytes())).collect();
                if !b.is_empty() {
                    self.send(at, Kind::Poses, &b);
                }
            }
        }
        std::mem::take(&mut self.out)
    }

    /// The host leads everybody through a round.
    fn steer(&mut self, now: f64) {
        let round = self.room.round;
        let all = self.players();
        match self.room.phase {
            Phase::Lobby => {}
            Phase::Loading => {
                let there = |p: &&Player| p.drive.round == round && p.drive.doing == Doing::Ready;
                let (n, of) = (all.iter().filter(there).count(), all.iter().filter(|p| p.no > 0).count());
                if n < of && now - self.loading < 90.0 {
                    return;
                }
                // Those who are not here yet start as soon as they are.
                let go = now + HEAD_START;
                let gap = self.room.offer.gap as f64;
                let at = |no: u8| (no > 0).then(|| short(go) + (no - 1) as f64 * gap);
                if let Some(p) = self.room.players.first_mut() {
                    p.start = at(p.no);
                }
                self.peers.iter_mut().for_each(|p| p.start = at(p.no));
                (self.room.phase, self.say) = (Phase::Race, 0.0);
            }
            Phase::Race => {
                let busy = |p: &Player| p.no > 0 && (p.drive.round == round && p.drive.doing.on_stage());
                if !all.iter().any(busy) {
                    (self.room.phase, self.say) = (Phase::Lobby, 0.0);
                }
            }
        }
    }

    /// Notes in the public table.
    fn meet(&mut self, now: f64) {
        let Some(t) = &mut self.table else { return };
        let mut out = std::mem::take(&mut self.out);
        let ends = t.tick(now, &mut |to, b| out.push((to, b.to_vec())));
        self.out = out;
        let (own, other) = if self.host { (HOST, GUEST) } else { (GUEST, HOST) };
        for o in ends {
            self.posted |= o.salt == own && o.kept > 0;
            if o.salt == own && o.kept == 0 {
                self.note = None;
            }
            let Some((seq, b)) = o.found.filter(|f| o.salt == other && f.0 != self.read) else { continue };
            let Some(n) = self.keys.unlock(&b).ok().and_then(|b| serde_json::from_slice::<Note>(&b).ok()) else { continue };
            self.read = seq;
            if n.id == self.id || self.peers.iter().any(|p| p.id == n.id) || self.tries.len() >= 16 {
                continue;
            }
            let hard = !n.ports.is_empty() && self.note.as_ref().is_some_and(|m| !m.0.ports.is_empty());
            self.hard = hard;
            let at: Vec<_> = n.at.into_iter().filter(|a| a.port() > 0 && !a.ip().is_unspecified() && !a.ip().is_multicast()).take(6).collect();
            let ports: Vec<u16> = n.ports.into_iter().take(16).collect();
            // One that is tried already goes on where it is.
            match self.tries.iter_mut().find(|t| t.id == n.id) {
                Some(t) => (t.at, t.ports, t.until) = (at, ports, now + 30.0),
                None => self.tries.push(Try::new(n.id, at, ports, now + 30.0)),
            }
        }
        let t = self.table.as_mut().unwrap();
        if self.link == Link::Offline && t.online() {
            self.link = if self.host { Link::On } else { Link::Searching };
        }
        if !self.host && !self.tries.is_empty() {
            self.link = Link::Knocking;
        }
        // Nobody comes in while all are on the road, but then the host may be found all the same.
        let calm = self.host && (self.room.phase != Phase::Lobby || self.peers.len() + 1 >= MOST || now - self.began > 900.0);
        if now >= self.look && !t.busy(other) && !t.doors.is_empty() {
            self.look = now + if calm { 15.0 } else if self.link == Link::Offline { 2.0 } else { 3.0 };
            t.search(other, None, now);
        }
        // A host without a public address yet still leaves the one at home.
        let seen = t.address();
        if seen.is_none() && now - self.began < 12.0 || t.busy(own) || !t.online() {
            return;
        }
        let (ip, ports) = seen.map_or((None, vec![]), |(ip, p)| (Some(ip), p));
        let open = ip.zip(ports.first()).map(|(ip, p)| SocketAddr::from((ip, *p)));
        let mut at = self.local.clone();
        at.extend(open);
        at.dedup();
        let n = Note { id: self.id, at, ports: if ports.len() > 1 { ports } else { vec![] } };
        // Where ports change all the time a note is not left for each of them.
        let same = self.note.as_ref().is_some_and(|(o, _)| o.at.first() == n.at.first() && (o.at == n.at || !o.ports.is_empty() && !n.ports.is_empty()));
        // Guests share one place, so theirs goes there again until the host has seen it. The table forgets after two hours.
        let due = self.note.as_ref().is_none_or(|m| now >= m.1);
        if !same || due {
            let again = if self.host { 600.0 } else { 4.0 + wire::random::<1>()[0] as f64 / 100.0 };
            t.search(own, Some(self.keys.lock(&serde_json::to_vec(&n).unwrap())), now);
            self.note = Some((n, now + again));
        }
    }

    /// Sends to where others may be. Each packet that leaves makes our router let answers from there in.
    fn knock(&mut self, now: f64) {
        self.tries.retain(|t| now < t.until);
        if !self.host && self.link == Link::Knocking && self.tries.is_empty() {
            (self.link, self.read) = (Link::Searching, 0);
        }
        let hard = self.note.as_ref().is_some_and(|n| !n.0.ports.is_empty());
        let mut l = std::mem::take(&mut self.tries);
        for t in &mut l {
            if now < t.next {
                continue;
            }
            t.next = now + if t.spray.is_empty() { 0.3 } else { 0.05 };
            if t.spray.is_empty() || t.rounds % 6 == 0 {
                for a in &t.at {
                    if self.host { self.send(*a, Kind::Knock, &[]) } else { self.greet(*a, now) }
                }
            }
            // Its router takes a port nobody knows, but one near those it took before. That does not help if ours does the same.
            if let (Some(ip), false) = (t.ip, hard) {
                if t.spray.is_empty() && t.rounds % 6 == 0 {
                    t.spray = around(&t.ports);
                }
                let some = t.spray.len().saturating_sub(48);
                for p in t.spray.split_off(some) {
                    self.send(SocketAddr::from((ip, p)), Kind::Knock, &[]);
                }
            }
            t.rounds += 1;
        }
        self.tries = l;
    }
}
impl Try {
    fn new(id: u32, at: Vec<SocketAddr>, ports: Vec<u16>, until: f64) -> Try {
        // The public address is the last one.
        let ip = at.iter().rev().find_map(|a| if let IpAddr::V4(a) = a.ip() { Some(a) } else { None }).filter(|_| !ports.is_empty());
        Try { id, at, ports, ip, until, next: 0.0, spray: vec![], rounds: 0 }
    }
}
/// Ports near those, the nearest at the end.
fn around(ports: &[u16]) -> Vec<u16> {
    let mut l: Vec<u16> = vec![];
    for d in 0..=64i32 {
        for p in ports {
            for q in [*p as i32 + d, *p as i32 - d] {
                if (1024..65536).contains(&q) && !l.contains(&(q as u16)) && l.len() < 768 {
                    l.push(q as u16);
                }
            }
        }
    }
    l.reverse();
    l
}

#[cfg(test)]
mod tests;
