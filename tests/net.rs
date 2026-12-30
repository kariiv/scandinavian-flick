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

/// Two programs with files of their own: the guest lacks the car and has another version of the road. It gets both
/// from the host, drives with them, and its own files stay as they are.
#[test]
fn lends() {
    use flick::net::party::Party;
    let mut plan = Plan { car: "strale".into(), ..Plan::default() };
    plan.go_to("braus");
    if let Ok(code) = std::env::var("FLICK_GUEST") {
        // This is the guest, started below in a folder of its own.
        assert!(flick::data::find("strale").is_none() && flick::rally::place("braus").name == "Another Braus");
        let mut f = Finder::default();
        until("found", || {
            f.tick();
            f.list.iter().any(|l| l.1.code == code)
        });
        let (at, g, _) = f.list.iter().find(|l| l.1.code == code).unwrap().clone();
        assert_eq!(g.title, "Col de Braus");
        let t = Instant::now();
        let mut p = Party::new(Net::guest(&code, Some(at), "Bruno").unwrap());
        let mut said = vec![];
        until("lent", || {
            p.tick();
            said.push(p.sheet.status());
            p.sheet.link == Link::On && p.sheet.room.lacks.is_none()
        });
        said.dedup();
        println!("{:.2} s, {} messages, such as {:?}", t.elapsed().as_secs_f64(), said.len(), said.iter().find(|s| s.contains("Getting")));
        let o = p.sheet.room.offer.plan.clone();
        assert_eq!((o.place().name.as_str(), flick::data::car(&o.car).name.as_str()), ("Col de Braus", "Strale 2000 K"));
        assert!(o.stage != "braus" && flick::rally::place("braus").name == "Another Braus");
        // With the buildings of the host, though the guest has one of that name.
        let high = |n: &str| flick::stage::homes::find(n).unwrap().high;
        let lent = o.place().road.homes();
        let wall = lent.iter().find(|h| h.name.starts_with("wall_mc_stone~")).unwrap();
        assert!(high("wall_mc_stone") > 10.0 && wall.high < 5.0 && lent.iter().all(|h| h.name.contains('~')));
        assert!(flick::render::homes::model(&lent).nodes.len() == lent.len() * 3);
        // It drives.
        let st = flick::stage::Stage::build(o.course(), o.reverse, true);
        let mut v = flick::vehicle::Vehicle::new(flick::data::car(&o.car), &st, Default::default());
        v.set_tyre(&flick::data::TYRES[&o.tyre]);
        v.fit_skin(&[]);
        v.reset(&st, st.start_s as f64 + 50.0, 20.0);
        (0..240).for_each(|_| v.step(&st, 1.0 / 120.0, Some(&Default::default())));
        println!("place {:?}", v.pos.map(|x| (x * 1e6).round()));
        return;
    }
    let dir = std::env::temp_dir().join(format!("flick-guest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let homes: Vec<String> = flick::rally::place("braus").road.homes().iter().map(|h| format!("buildings/{}", h.name)).collect();
    for d in ["cars/halden", "roads/forest", "roads/braus", "surfaces"].into_iter().chain(homes.iter().map(|h| h.as_str())) {
        let to = dir.join("assets").join(d);
        std::fs::create_dir_all(&to).unwrap();
        for f in std::fs::read_dir(format!("assets/{d}")).unwrap().flatten() {
            std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
        }
    }
    let road = String::from_utf8(flick::pack::read("assets/roads/braus/road.json").unwrap()).unwrap();
    std::fs::remove_file(dir.join("assets/roads/braus/road.json.br")).unwrap();
    std::fs::write(dir.join("assets/roads/braus/road.json"), road.replace("Col de Braus", "Another Braus")).unwrap();
    // One of its buildings has the same name and is another.
    let odd = dir.join("assets/buildings/wall_mc_stone/home.json");
    let text = String::from_utf8(flick::pack::read(&odd).unwrap()).unwrap();
    std::fs::remove_file(odd.with_file_name("home.json.br")).unwrap();
    std::fs::write(&odd, text.replace("\"high\": ", "\"high\": 1")).unwrap();
    let host = Net::host(true, "Anna", Offer { plan: plan.clone(), ..Offer::default() }).unwrap();
    let code = host.lock().code.clone();
    let o = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["lends", "--exact", "--nocapture"])
        .env("FLICK_GUEST", code)
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let said = String::from_utf8_lossy(&o.stdout).to_string();
    println!("{said}{}", String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success());
    // Both drive the same to the last digit that matters.
    let st = flick::stage::Stage::build(plan.course(), plan.reverse, true);
    let mut v = flick::vehicle::Vehicle::new(flick::data::car("strale"), &st, Default::default());
    v.set_tyre(&flick::data::TYRES[&plan.tyre]);
    v.fit_skin(&[]);
    v.reset(&st, st.start_s as f64 + 50.0, 20.0);
    (0..240).for_each(|_| v.step(&st, 1.0 / 120.0, Some(&Default::default())));
    assert!(said.contains(&format!("place {:?}", v.pos.map(|x| (x * 1e6).round()))), "{:?}", v.pos);
}
