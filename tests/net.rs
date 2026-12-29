//! Two players on this computer, with real sockets.
use flick::net::line::{Finder, Net};
use flick::net::wire::Pose;
use flick::net::{Doing, Drive, Link, Offer, Phase, Rules};
use flick::store::Plan;
use std::time::{Duration, Instant};

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed().as_secs() < 20, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn local() {
    let mut plan = Plan::default();
    plan.go_to("snow");
    let host = Net::host(true, "Anna", Offer { plan, rules: Rules { tc: 2, ..Rules::default() }, gap: 30 }).unwrap();
    let code = host.lock().code.clone();
    // Other games in this network may be found, too.
    let mut f = Finder::default();
    until("found", || {
        f.tick();
        f.list.iter().any(|l| l.1.code == code)
    });
    let (at, g, _) = f.list.iter().find(|l| l.1.code == code).unwrap().clone();
    assert_eq!((g.name.as_str(), g.stage.as_str(), g.players), ("Anna", "snow", 1));
    let guest = Net::guest(&g.code, Some(at), "Bruno").unwrap();
    until("joined", || guest.lock().link == Link::On && host.lock().room().players.len() == 2);
    assert_eq!(guest.lock().room().offer, host.lock().room().offer);
    // Both clocks show the same, though one game is older.
    std::thread::sleep(Duration::from_millis(500));
    let (a, b) = (host.now(), guest.lock().time(guest.now()));
    assert!((a - b).abs() < 0.03, "{a} {b}");
    host.lock().start(host.now());
    until("called", || guest.lock().room().round == 1);
    for n in [&host, &guest] {
        n.lock().drive(Drive { round: 1, doing: Doing::Ready, ..Drive::default() });
    }
    until("starts", || guest.lock().room().phase == Phase::Race);
    let r = guest.lock().room();
    assert_eq!((r.players[1].start.unwrap() - r.players[0].start.unwrap()).round(), 30.0);
    for i in 0..60 {
        let p = Pose { t: i as f32 / 30.0, pos: [i as f32, 0.0, 0.0], quat: [0.0, 0.0, 0.0, 1.0], steer: 0.0, hands: Default::default() };
        host.lock().pose(p);
        guest.lock().pose(p);
        std::thread::sleep(Duration::from_millis(5));
    }
    until("poses", || host.lock().poses().len() + guest.lock().poses().len() > 0);
    // The host says goodbye.
    drop(host);
    until("left", || guest.lock().link == Link::Left);
}
