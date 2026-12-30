//! The handbrake keeps every car on every start line at full throttle; without it the car is gone too early.
use flick::data::{car, TYRES};
use flick::race::{Car, Fault, Phase, Race};
use flick::stage::{roads, Course, Kind, Stage};
use flick::vehicle::{Input, Vehicle};

const STEP: f64 = 1.0 / 120.0;

/// Full throttle through the countdown and three seconds more. The handbrake is let go at the start, or never pulled.
/// How far the car crept before the start, its penalty and its speed at the end.
fn go(stage: &Stage, id: &str, tyre: &str, pull: bool) -> (f64, f64, f64) {
    let mut v = Vehicle::new(car(id), stage, Default::default());
    v.set_tyre(&TYRES[tyre]);
    let mut race = Race::new(stage);
    let mut s = race.start_spot;
    v.reset(stage, s, 0.0);
    race.begin();
    let (from, mut crept) = (v.pos, 0.0f64);
    for k in 0..(8.0 / STEP) as usize {
        let before = race.phase == Phase::Countdown;
        let i = Input { throttle: 1.0, handbrake: (pull && before) as u8 as f64, ..Input::default() };
        v.step(stage, STEP, Some(&i));
        v.events.clear();
        if before {
            crept = crept.max((v.pos[0] - from[0]).hypot(v.pos[2] - from[2]));
        }
        let d;
        (s, d) = stage.project(v.pos[0], v.pos[2], Some(s));
        race.update(STEP, &Car { s, d, speed: v.speed, vs: v.forward_speed, up: v.up_y });
        assert!(k < 700 || race.phase == Phase::Running);
    }
    assert!(race.penalties.iter().all(|p| p.fault == Fault::FalseStart && p.sec == 10.0 || !pull));
    (crept, race.penalties.iter().filter(|p| p.fault == Fault::FalseStart).map(|p| p.sec).sum(), v.speed)
}

#[test]
fn every_line() {
    let courses: Vec<Course> = [Course::of("forest"), Course::of("snow")].into_iter().chain(roads::ROADS.iter().copied().map(Course)).collect();
    let bad = std::sync::Mutex::new(vec![]);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(c) = courses.get(n / 2) else { return };
                let stage = Stage::build(*c, n % 2 == 1, true);
                let tyre = if c.kind() == Kind::Snow { "snowStud" } else { "gravelMedium" };
                for id in ["halden", "vesper", "tarn", "strale"] {
                    let (a, b) = (go(&stage, id, tyre, true), go(&stage, id, tyre, false));
                    let told = format!("{} {} {id}: held {a:.2?}, not held {b:.2?}", c.id(), n % 2);
                    println!("{told}");
                    if a.0 > 0.3 || a.1 != 0.0 || a.2 < 5.0 || b.1 != 10.0 {
                        bad.lock().unwrap().push(told);
                    }
                }
            });
        }
    });
    assert!(bad.lock().unwrap().is_empty(), "{:#?}", bad.lock().unwrap());
}
