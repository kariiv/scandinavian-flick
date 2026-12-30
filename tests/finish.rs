//! The computer drives whole stages with full damage, in every car.
use flick::ai::Driver;
use flick::data::{car, TYRES};
use flick::race::{Car, Phase, Race};
use flick::stage::{Course, Stage};
use flick::vehicle::Vehicle;
use std::time::Instant;

const STEP: f64 = 1.0 / 120.0;

fn drive(course: Course, id: &str, tyre: &str) -> (bool, String) {
    let stage = Stage::build(course, false, true);
    let (c, tyre) = (car(id), &TYRES[tyre]);
    let mut v = Vehicle::new(c, &stage, Default::default());
    v.settings.damage = 1.0;
    v.fit_skin(&[]);
    v.set_tyre(tyre);
    let mut race = Race::new(&stage);
    let mut ai = Driver::new(&stage, c, 0.9, Some(tyre));
    let mut s = race.start_spot;
    v.reset(&stage, s, 0.0);
    race.rolling(s);
    let (from, mut resets, mut t, mut hits) = (Instant::now(), 0, 0.0, 0);
    while race.phase == Phase::Running && t < 900.0 {
        let i = ai.control(&stage, &v, STEP);
        v.step(&stage, STEP, Some(&i));
        hits += v.events.drain(..).filter(|e| matches!(e.kind, flick::vehicle::EventKind::Hit { .. })).count();
        let d;
        (s, d) = stage.project(v.pos[0], v.pos[2], Some(s));
        let i = (s.round().max(0.0) as usize).min(stage.n - 1);
        let vs = v.vel[0] * stage.tx[i] as f64 + v.vel[2] * stage.tz[i] as f64;
        race.update(STEP, &Car { s, d, speed: v.speed, vs, up: v.up_y });
        race.events.clear();
        if ai.wants_reset {
            resets += 1;
            ai.reset();
            if let Some(at) = race.reset(s) {
                v.reset(&stage, at, 0.0);
                s = at;
            }
        }
        t += STEP;
    }
    let f = &v.damage().faults;
    let worst = f.h.iter().cloned().fold(0.0, f64::max);
    let ms = from.elapsed().as_secs_f64() / (t / STEP) * 1000.0;
    let told = format!(
        "{id} {}: {t:.0} s, at {s:.0} of {:.0} m, {hits} hits, {resets} resets, worst part {worst:.2}, wheels lost {}, dead {:?}, {ms:.3} ms a step",
        stage.name, stage.finish_s, v.effects.n_lost, f.dead
    );
    (race.finish.is_some(), told)
}

#[test]
fn whole_stages() {
    let runs = ["halden", "vesper", "tarn", "strale"].map(|c| [(Course::of("forest"), c, "gravelMedium"), (Course::of("snow"), c, "snowStud")]);
    let runs = runs.concat();
    let mut bad = 0;
    for pair in runs.chunks(3) {
        std::thread::scope(|sc| {
            let all: Vec<_> = pair.iter().map(|r| sc.spawn(|| drive(r.0, r.1, r.2))).collect();
            for (ok, told) in all.into_iter().map(|t| t.join().unwrap()) {
                println!("{} {told}", if ok { "finished" } else { "STOPPED " });
                bad += !ok as u32;
            }
        });
    }
    assert_eq!(bad, 0);
}
