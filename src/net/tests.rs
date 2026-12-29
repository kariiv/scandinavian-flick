//! A small Internet with routers, delays and losses, on a clock of its own.
use super::table::{place, signed, Ben};
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
enum Router {
    /// None at all.
    Open,
    /// One port for everybody; lets in only answers from where was sent to.
    Kind,
    /// Another port for everybody.
    Hard,
}
struct House {
    ip: [u8; 4],
    router: Router,
    /// Ports towards each address, and which one they stand for.
    ways: BTreeMap<SocketAddr, u16>,
    next: u16,
    s: Session,
}
struct World {
    now: f64,
    houses: Vec<House>,
    nodes: Vec<(SocketAddr, [u8; 20], BTreeMap<Vec<u8>, Ben>)>,
    mail: Vec<(f64, SocketAddr, SocketAddr, Vec<u8>)>,
    dice: u64,
    loss: f64,
}
impl World {
    fn new(loss: f64) -> World {
        let nodes = (0..60u8).map(|i| ((SocketAddr::from(([50, 0, 0, i + 1], 6881))), sha1_smol::Sha1::from([i]).digest().bytes(), BTreeMap::new())).collect();
        World { now: 0.0, houses: vec![], nodes, mail: vec![], dice: 7, loss }
    }
    fn roll(&mut self) -> f64 {
        self.dice = self.dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.dice >> 33) as f64 / (1u64 << 31) as f64
    }
    fn add(&mut self, router: Router, mut s: Session) -> usize {
        let n = self.houses.len() as u8;
        let ip = [80, 0, 0, n + 1];
        s.doors(vec!["50.0.0.1:6881".parse().unwrap()]);
        s.local(vec![SocketAddr::from(([192, 168, 1, 20 + n], 48621))]);
        self.houses.push(House { ip, router, ways: BTreeMap::new(), next: 33000 + n as u16 * 4000, s });
        n as usize
    }
    fn send(&mut self, from: SocketAddr, to: SocketAddr, b: Vec<u8>) {
        if self.roll() >= self.loss && b.len() < 1500 {
            let t = self.now + 0.02 + self.roll() * 0.03;
            self.mail.push((t, from, to, b));
        }
    }
    fn run(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.now += 0.01;
            for i in 0..self.houses.len() {
                let now = self.now;
                for (to, b) in self.houses[i].s.tick(now) {
                    let h = &mut self.houses[i];
                    if private(&to) {
                        continue;
                    }
                    let port = match h.router {
                        Router::Open => 48621,
                        Router::Kind => *h.ways.entry(to).or_insert(20000),
                        Router::Hard => *h.ways.entry(to).or_insert_with(|| {
                            // Others in the street take ports, too.
                            h.next += 1 + (to.port() % 3);
                            h.next
                        }),
                    };
                    let from = SocketAddr::from((h.ip, port));
                    self.send(from, to, b);
                }
            }
            let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.mail).into_iter().partition(|m| m.0 <= self.now);
            self.mail = later;
            for (_, from, to, b) in due {
                let now = self.now;
                if let Some(h) = self.houses.iter_mut().find(|h| IpAddr::from(h.ip) == to.ip()) {
                    let inside = match h.router {
                        Router::Open => to.port() == 48621,
                        _ => h.ways.get(&from) == Some(&to.port()),
                    };
                    if inside {
                        h.s.hear(from, &b, now);
                    }
                } else if let Some(i) = self.nodes.iter().position(|n| n.0 == to) {
                    if let Some(a) = self.node(i, from, &b) {
                        self.send(to, from, a);
                    }
                }
            }
        }
    }
    /// A node of the public table.
    fn node(&mut self, i: usize, from: SocketAddr, b: &[u8]) -> Option<Vec<u8>> {
        let m = Ben::read(b)?;
        let a = m.get("a")?;
        let id = self.nodes[i].1;
        let mut r = vec![("id", Ben::text(id))];
        match m.str("q")? {
            b"get" => {
                let target: [u8; 20] = a.str("target")?.try_into().ok()?;
                let mut l: Vec<_> = self.nodes.iter().map(|n| (n.1, n.0)).collect();
                l.sort_by_key(|n| std::array::from_fn::<u8, 20, _>(|k| n.0[k] ^ target[k]));
                let compact = |(id, at): ([u8; 20], SocketAddr)| match at {
                    SocketAddr::V4(at) => [&id[..], &at.ip().octets(), &at.port().to_be_bytes()].concat(),
                    _ => vec![],
                };
                r.push(("nodes", Ben::text(l.into_iter().take(8).flat_map(compact).collect::<Vec<u8>>())));
                r.push(("token", Ben::text(b"tok")));
                if let Some(v) = self.nodes[i].2.get(&target[..]) {
                    for k in ["v", "seq", "sig"] {
                        r.push((k, v.get(k)?.clone()));
                    }
                }
            }
            b"put" => {
                assert_eq!(a.str("token"), Some(&b"tok"[..]));
                let k: [u8; 32] = a.str("k")?.try_into().ok()?;
                let (salt, seq, v) = (std::str::from_utf8(a.str("salt")?).ok()?, a.int("seq")?, a.str("v")?);
                assert!(v.len() < 996 && salt.len() <= 64);
                let sig = ed25519_dalek::Signature::from_slice(a.str("sig")?).ok()?;
                ed25519_dalek::VerifyingKey::from_bytes(&k).ok()?.verify_strict(&signed(salt, seq, v), &sig).expect("signed");
                let kept = &mut self.nodes[i].2;
                let at = place(&k, salt).to_vec();
                if kept.get(&at).and_then(|o| o.int("seq")).is_none_or(|o| o <= seq) {
                    kept.insert(at, a.clone());
                }
            }
            _ => {}
        }
        let SocketAddr::V4(f) = from else { return None };
        let ip = [&f.ip().octets()[..], &f.port().to_be_bytes()].concat();
        Some(Ben::map(&[("ip", Ben::text(ip)), ("r", Ben::map(&r)), ("t", Ben::text(m.str("t")?)), ("y", Ben::text("r"))]).bytes())
    }
    fn s(&mut self, i: usize) -> &mut Session {
        &mut self.houses[i].s
    }
    /// A host and guests who have only the code.
    fn party(routers: &[Router], loss: f64) -> World {
        let mut w = World::new(loss);
        for (i, r) in routers.iter().enumerate() {
            let code = "ABCDEFGH".to_string();
            let s = if i == 0 { Session::host(code, false, "Host", offer(60), 0.0) } else { Session::guest(code, None, &format!("Guest {i}"), 0.0) };
            w.add(*r, s);
        }
        w
    }
}
fn offer(gap: u16) -> Offer {
    Offer { plan: Plan::default(), rules: Rules { abs: true, damage: 2, ..Rules::default() }, gap }
}
fn doing(round: u32, doing: Doing) -> Drive {
    Drive { round, doing, ..Drive::default() }
}

#[test]
fn through_routers() {
    use Router::*;
    for (routers, works) in [
        ([Kind, Kind], true),
        ([Open, Hard], true),
        ([Hard, Open], true),
        ([Kind, Hard], true),
        ([Hard, Kind], true),
        ([Hard, Hard], false),
    ] {
        let mut w = World::party(&routers, 0.05);
        w.run(40.0);
        let n = w.s(0).room().players.len();
        let what = routers.map(|r| r as u8);
        assert_eq!((n, w.s(1).link == Link::On), (1 + works as usize, works), "{what:?}");
        // If it cannot work it says so.
        assert_eq!(w.s(1).hard, !works, "{what:?}");
        if works {
            assert_eq!(w.s(1).room().offer, offer(60));
            assert_eq!(w.s(1).room().players[1].name, "Guest 1");
        }
    }
}

#[test]
fn many_at_once() {
    let mut w = World::party(&[Router::Kind; MOST + 1], 0.05);
    w.run(90.0);
    assert_eq!(w.s(0).room().players.len(), MOST);
    let on = (1..=MOST).filter(|i| w.houses[*i].s.link == Link::On).count();
    let full = (1..=MOST).filter(|i| w.houses[*i].s.link == Link::Full).count();
    assert_eq!((on, full), (MOST - 1, 1));
    // Who was turned away is left to chance.
    w.houses.retain(|h| h.s.link != Link::Full);
    // The longest state still fits into one packet.
    for i in 0..MOST {
        let long = Drive { round: 1000, doing: Doing::Finished, splits: vec![1234.5; 3], time: Some(1234.5), penalty: 30.0 };
        w.s(i).drive(long);
        w.s(i).me.name = "Ääääöööõõõüüü--".into();
    }
    w.run(1.0);
    let b = serde_json::to_vec(&w.s(0).room()).unwrap().len();
    // With what goes around it less than the 1500 bytes of a packet.
    assert!(b < 1400, "{b} bytes");
    assert_eq!(w.s(3).room().players[4].drive.round, 1000);
    // One leaves, another goes silent.
    w.s(1).leave();
    w.houses[1].s.link = Link::Left;
    w.run(1.0);
    assert_eq!(w.s(0).room().players.len(), MOST - 1);
    w.houses.remove(2);
    w.run(SILENCE + 1.0);
    assert_eq!(w.s(0).room().players.len(), MOST - 2);
    w.s(0).leave();
    w.run(0.015);
    w.houses.remove(0);
    w.run(0.5);
    assert!(w.houses[1..].iter().filter(|h| h.s.link == Link::Left).count() >= MOST - 4);
}

#[test]
fn rounds() {
    let mut w = World::party(&[Router::Open, Router::Kind, Router::Kind], 0.1);
    // The clocks of two computers have nothing to do with each other: here all run alike, so the difference must be nought.
    w.run(40.0);
    for i in 1..3 {
        let now = w.now;
        let d = w.s(i).time(now) - now;
        assert!(d.abs() < 0.02, "{d}");
    }
    let t = w.now;
    w.s(0).start(t);
    w.run(1.5);
    for i in 0..3 {
        assert_eq!((w.s(i).room().round, w.s(i).room().phase), (1, Phase::Loading));
        w.s(i).drive(doing(1, Doing::Loading));
    }
    w.run(3.0);
    // What is chosen now does not change the round.
    w.s(0).offer(offer(5));
    assert_eq!(w.s(0).room().offer.gap, 60);
    w.s(0).drive(doing(1, Doing::Ready));
    w.s(1).drive(doing(1, Doing::Ready));
    w.run(3.0);
    assert_eq!(w.s(0).room().phase, Phase::Loading);
    w.s(2).drive(doing(1, Doing::Ready));
    w.run(1.0);
    let r = w.s(2).room();
    assert_eq!(r.phase, Phase::Race);
    let order: Vec<_> = r.players.iter().map(|p| (p.no, (p.start.unwrap() - r.players[0].start.unwrap()).round())).collect();
    assert_eq!(order, [(1, 0.0), (2, 60.0), (3, 120.0)]);
    assert!(r.players[0].start.unwrap() - w.now > HEAD_START - 1.5);
    // Poses reach everybody but the one they are from.
    let p = Pose { t: 1.0, pos: [1.0, 2.0, 3.0], quat: [0.0, 0.0, 0.0, 1.0], steer: 0.0, hands: Default::default() };
    let mut got = [0; 3];
    for k in 0..30 {
        w.s(1).pose(Pose { t: k as f32, ..p });
        w.s(0).pose(Pose { t: k as f32, ..p });
        w.run(0.03);
        for i in 0..3 {
            let own = w.s(i).id;
            let l = w.s(i).poses();
            assert!(l.iter().all(|x| x.0 != own));
            got[i] += l.len();
        }
    }
    assert!(got[0] > 20 && got[1] > 20 && got[2] > 38, "{got:?}");
    // All done: the lobby again. Then the slowest starts first.
    let ids: Vec<u32> = (0..3).map(|i| w.houses[i].s.id).collect();
    for (i, t) in [(0, 200.0), (1, 180.0), (2, 220.0)] {
        assert_eq!(w.s(0).room().phase, Phase::Race);
        w.s(i).drive(Drive { time: Some(t), ..doing(1, Doing::Finished) });
        w.run(1.0);
    }
    assert_eq!(w.s(1).room().phase, Phase::Lobby);
    assert_eq!(w.s(1).room().players.iter().map(|p| p.drive.time.unwrap()).collect::<Vec<_>>().len(), 3);
    let t = w.now;
    w.s(0).start(t);
    w.run(1.0);
    let mut l = w.s(1).room().players;
    l.sort_by_key(|p| p.no);
    assert_eq!(l.iter().map(|p| p.id).collect::<Vec<_>>(), [ids[2], ids[0], ids[1]]);
}

#[test]
fn local_network() {
    let mut h = Session::host("ABCDEFGH".into(), true, "Host", offer(120), 0.0);
    let (a, b): (SocketAddr, SocketAddr) = ("192.168.1.2:48621".parse().unwrap(), "192.168.1.3:5000".parse().unwrap());
    h.hear(b, line::ASK, 0.0);
    // Not to somebody outside.
    h.hear("80.1.2.3:5000".parse().unwrap(), line::ASK, 0.0);
    let o = h.tick(0.0);
    assert_eq!((o.len(), o[0].0, o[0].1.starts_with(line::TELL)), (1, b, true));
    let mut g = Session::guest("ABCDEFGH".into(), Some(a), "  A name that is too long for this", 0.0);
    let mut other = Session::guest("ABCDEFGJ".into(), Some(a), "Other", 0.0);
    for i in 0..100 {
        let t = i as f64 * 0.01;
        other.tick(t).into_iter().for_each(|(_, m)| h.hear("192.168.1.4:5000".parse().unwrap(), &m, t));
        g.tick(t).into_iter().for_each(|(_, m)| h.hear(b, &m, t));
        h.tick(t).into_iter().filter(|m| m.0 == b).for_each(|(_, m)| g.hear(a, &m, t));
    }
    assert_eq!((g.link, h.room().players.len()), (Link::On, 2));
    assert_eq!(h.room().players[1].name, "A name that is");
    // Whatever comes in, nothing breaks.
    for n in 0..200usize {
        let junk: Vec<u8> = (0..n).map(|i| (i * 31 + n * 17) as u8).collect();
        for k in [wire::Kind::Me, wire::Kind::Room, wire::Kind::Pose, wire::Kind::Poses, wire::Kind::Knock] {
            let p = h.keys.seal(77, n as u32 + 1, k, &junk);
            h.hear(b, &p, 1.0);
            g.hear(a, &p, 1.0);
        }
        h.hear(b, &junk, 1.0);
    }
    assert_eq!((g.link, h.room().players.len()), (Link::On, 2));
}

#[test]
fn late_packet_after_goodbye() {
    let mut w = World::party(&[Router::Kind; 2], 0.0);
    w.run(30.0);
    assert_eq!(w.s(0).room().players.len(), 2);
    let at = w.s(0).peers[0].at;
    let g = w.s(1);
    let me = serde_json::to_vec(&g.me).unwrap();
    g.out.clear();
    g.send(at, Kind::Me, &me);
    g.leave();
    let l = std::mem::take(&mut g.out);
    let now = w.now;
    // The goodbye overtakes what was sent before it.
    for (_, b) in l.iter().skip(1).chain(l.first()) {
        w.s(0).hear(at, b, now);
    }
    assert!(w.s(0).peers.is_empty());
}
