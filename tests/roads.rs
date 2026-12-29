//! The stages on real roads: whether they can be driven and what the tables say of them.
use flick::ai::Driver;
use flick::data::{car, CARS, TYRES};
use flick::race::{Car, Phase, Race};
use flick::rally::{self, EVENTS, PLACES};
use flick::stage::{roads::ROADS, Course, Kind, Stage};
use flick::store::tyres;
use flick::vehicle::Vehicle;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const STEP: f64 = 1.0 / 120.0;

/// Finish and splits of the computer driver, and how often it had to be put back.
fn drive(stage: &Stage, id: &str, tyre: &str) -> (Option<[f64; 4]>, u32, String) {
    let (c, tyre) = (car(id), &TYRES[tyre]);
    let mut v = Vehicle::new(c, stage, Default::default());
    v.settings.damage = 0.0;
    v.set_tyre(tyre);
    let mut race = Race::new(stage);
    let mut ai = Driver::new(stage, c, 0.9, Some(tyre));
    let mut s = race.start_spot;
    v.reset(stage, s, 0.0);
    race.rolling(s);
    let (mut resets, mut t, mut at, mut top) = (0, 0.0, String::new(), 0.0);
    while race.phase == Phase::Running && t < 1100.0 {
        let i = ai.control(stage, &v, STEP);
        v.step(stage, STEP, Some(&i));
        v.events.clear();
        let d;
        (s, d) = stage.project(v.pos[0], v.pos[2], Some(s));
        let i = (s.round().max(0.0) as usize).min(stage.n - 1);
        let vs = v.vel[0] * stage.tx[i] as f64 + v.vel[2] * stage.tz[i] as f64;
        top = f64::max(top, v.speed);
        race.update(STEP, &Car { s, d, speed: v.speed, vs, up: v.up_y });
        race.events.clear();
        if ai.wants_reset {
            resets += 1;
            at += &format!(" {s:.0}");
            ai.reset();
            if let Some(to) = race.reset(s) {
                v.reset(stage, to, 0.0);
                s = to;
            }
        }
        t += STEP;
    }
    let sp = race.splits.clone();
    let done = race.finish.map(|f| [f, sp[0], sp[1], sp[2]].map(|v| (v * 10.0).round() / 10.0));
    (done, resets, format!("top {:.0} km/h, resets at{at}; stopped at {s:.0}", top * 3.6))
}

fn all<T: Send + Sync, R: Send>(jobs: Vec<T>, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|sc| {
        for _ in 0..6 {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(j) = jobs.get(i) else { break };
                let r = f(j);
                out.lock().unwrap().push((i, r));
            });
        }
    });
    let mut l = out.into_inner().unwrap();
    l.sort_by_key(|x| x.0);
    l.into_iter().map(|x| x.1).collect()
}

/// Every side road can be driven on, meets the stage without a step and is closed across its whole width.
#[test]
fn crossings() {
    let jobs: Vec<_> = ROADS.iter().flat_map(|r| [(r, false), (r, true)]).collect();
    let bad: Vec<String> = all(jobs, |(r, reverse)| {
        let st = Stage::build(Course::Real(r), *reverse, true);
        let mut bad = vec![];
        assert!(!st.sides.is_empty(), "{} has no crossings", r.id);
        for q in &st.sides {
            let name = format!("{}{} at {}", r.id, if *reverse { " reverse" } else { "" }, q.s);
            let (x, z) = (st.x[q.s] as f64, st.z[q.s] as f64);
            if (q.line[0][0] - x).hypot(q.line[0][1] - z) > 1.5 {
                bad.push(format!("{name}: does not begin on the stage"));
            }
            // Along three lines: a step, and whether anything stops a car.
            for off in [-0.6, 0.0, 0.6] {
                let (mut last, mut hit): (Option<f64>, bool) = (None, false);
                for w in q.line.windows(2).take(30) {
                    let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]).max(1e-6);
                    let (a, b) = ((w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l);
                    for k in 0..10 {
                        let t = l * k as f64 / 10.0;
                        let (x, z) = (w[0][0] + a * t - b * off * q.hw, w[0][1] + b * t + a * off * q.hw);
                        let g = st.ground(x, z);
                        if let Some(y) = last.filter(|_| k > 0) {
                            if (g.h - y as f64).abs() > 0.16 {
                                bad.push(format!("{name}: step of {:.2} m, {:.0} m out, {:.1} m from the middle of the stage", g.h - y, w[0][0].hypot(0.0) * 0.0 + (x - q.line[0][0]).hypot(z - q.line[0][1]), g.d));
                            }
                        }
                        last = Some(g.h);
                        st.solids_near(x, z, 0.85, |_, s| hit |= !matches!(s.kind, flick::stage::SolidKind::Tree(_)));
                    }
                }
                if !hit {
                    bad.push(format!("{name}: open at {off}"));
                }
            }
        }
        bad.dedup();
        bad.join("\n")
    });
    let bad: Vec<_> = bad.into_iter().filter(|b| !b.is_empty()).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn stages() {
    let jobs: Vec<_> = ROADS.iter().flat_map(|r| [(r, false), (r, true)]).collect();
    let bad: Vec<String> = all(jobs, |(r, reverse)| {
        let st = Stage::build(Course::Real(r), *reverse, true);
        let mut bad = vec![];
        let long = PLACES[r.id].length - if *reverse { 110.0 } else { 0.0 };
        if st.length() as f64 != long {
            bad.push(format!("{} is {} m long, the table says {long}", r.id, st.length()));
        }
        let steep = (1..st.n).map(|i| (st.y[i] - st.y[i - 1]).abs()).fold(0.0, f32::max);
        let tight = st.k.iter().fold(0.0f32, |m, k| m.max(k.abs()));
        // The road must be where the land says it is, and nothing may stand on it.
        let mut lost = 0;
        for i in (st.start_s..st.finish_s).step_by(3) {
            let g = st.ground(st.x[i] as f64, st.z[i] as f64);
            lost += (g.d.abs() > 0.6 || (g.h - st.y[i] as f64).abs() > 0.3 || g.surf == 7) as u32;
        }
        let mut on = 0;
        for i in (st.start_s..st.finish_s).step_by(2) {
            let w = st.hw[i] as f64 - 0.4;
            st.solids_near(st.x[i] as f64, st.z[i] as f64, w, |_, s| on += (s.y < st.y[i] as f64 + 3.0 && s.y + s.h > st.y[i] as f64) as u32);
        }
        println!(
            "{:<11}{} {:>6} m, steepest {:>4.1} %, tightest {:>3.0} m, {} notes, {} trees, {} things, {} people, lost {lost}, in the way {on}",
            r.id, if *reverse { " reverse" } else { "        " }, st.length(), steep * 100.0, 1.0 / tight, st.notes.len(), st.trees.kind.len(), st.items.len(), st.people.len()
        );
        if lost > 0 || on > 0 {
            bad.push(format!("{}: {lost} places off the road, {on} things in the way", r.id));
        }
        bad
    })
    .concat();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn tables() {
    for e in EVENTS.iter() {
        let stops = rally::stops(e.legs());
        assert_eq!((stops.len(), stops.iter().filter(|s| s.leg.power).count(), stops[5].leg.power), (6, 1, true), "{}", e.id);
        for s in stops {
            assert!(Course::named(&s.leg.course).is_some());
            let road = format!("{}-{}", s.leg.course, if s.leg.reverse { "rev" } else { "fwd" });
            for c in CARS.iter() {
                assert!(rally::TIMES[&road][&c.id].contains_key(rally::suggested(&s.leg.course, &s.leg.light)));
            }
        }
    }
}

/// The table of times is what the computer needs: `cargo test --release --test roads times -- --ignored --nocapture`
/// prints it. FLICK_ROADS picks some of the roads, FLICK_TYRES=first only the first tyres.
#[test]
#[ignore]
fn times() {
    let only = std::env::var("FLICK_ROADS").unwrap_or_default();
    let first = std::env::var("FLICK_TYRES").is_ok_and(|v| v == "first");
    let want: Vec<&str> = PLACES.keys().map(|k| k.as_str()).filter(|k| if only.is_empty() { Course::named(k).is_some_and(|c| matches!(c, Course::Real(_))) } else { only.split(',').any(|o| o == *k) }).collect();
    let roads: Vec<_> = want.iter().flat_map(|r| [(*r, false), (*r, true)]).collect();
    let stages = all(roads.clone(), |(r, rev)| std::sync::Arc::new(Mutex::new(Some(Stage::build(Course::named(r).unwrap(), *rev, true)))));
    let mut jobs = vec![];
    for (i, (r, rev)) in roads.iter().enumerate() {
        for c in CARS.iter() {
            for t in &tyres(rally::kind(r))[..if first { 1 } else { 3 }] {
                jobs.push((i, *r, *rev, c.id.as_str(), *t));
            }
        }
    }
    // A stage is not shared between threads: each road and direction is driven by one.
    let by: Vec<Vec<_>> = (0..roads.len()).map(|i| jobs.iter().filter(|j| j.0 == i).cloned().collect()).collect();
    let done = all(by, |list| {
        let st = stages[list[0].0].lock().unwrap();
        list.iter().map(|j| (*j, drive(st.as_ref().unwrap(), j.3, j.4))).collect::<Vec<_>>()
    })
    .concat();
    for ((_, r, rev, c, t), (time, resets, told)) in done {
        let key = format!("{r}-{}", if rev { "rev" } else { "fwd" });
        match time {
            Some(v) => println!("TIME {key} {c} {t} {} {} {} {} {resets} {:.0} km/h, {told}", v[0], v[1], v[2], v[3], (PLACES[r].length / v[0]) * 3.6),
            None => println!("NONE {key} {c} {t} {resets} {told}"),
        }
    }
    let _ = Kind::Gravel;
}
