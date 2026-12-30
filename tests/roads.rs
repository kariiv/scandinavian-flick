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
fn drive(stage: &Stage, id: &str, tyre: &str, light: &str) -> (Option<[f64; 4]>, u32, String) {
    let (c, tyre) = (car(id), &TYRES[tyre].on(light));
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
    let jobs: Vec<_> = ROADS.iter().copied().flat_map(|r| [(r, false), (r, true)]).collect();
    let bad: Vec<String> = all(jobs, |(r, reverse)| {
        let st = Stage::build(Course(r), *reverse, true);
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
    let jobs: Vec<_> = ROADS.iter().copied().flat_map(|r| [(r, false), (r, true)]).collect();
    let bad: Vec<String> = all(jobs, |(r, reverse)| {
        let st = Stage::build(Course(r), *reverse, true);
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

/// A car sliding tail first along a rail is not torn apart by it, and does not get through.
#[test]
fn rails() {
    let st = Stage::build(Course::named("braus").unwrap(), false, true);
    let (mut fixings, mut slides) = (0, 0);
    for at in [994.0, 998.0, 1002.0] {
        for v0 in [16.0, 20.0, 24.0] {
            for side in 0..6 {
                st.stand();
                let i = (at + st.start_s as f64) as usize;
                let (tx, tz) = (st.tx[i] as f64, st.tz[i] as f64);
                // To the right, where the rail is, with the nose into the bend.
                let (nx, nz) = (-tz, tx);
                let d = 1.0 + side as f64 * 0.4;
                let mut v = Vehicle::new(car("vesper"), &st, Default::default());
                v.fit_skin(&["lamp_pod"]);
                v.set_tyre(&TYRES["tarSoft"]);
                v.reset_at(&st, st.x[i] as f64 + nx * d, st.z[i] as f64 + nz * d, tx.atan2(tz) + 0.7);
                v.vel = [tx * v0 + nx * 0.5, 0.0, tz * v0 + nz * 0.5];
                for _ in 0..110 {
                    v.step(&st, STEP, Some(&flick::vehicle::Input { throttle: 0.6, analog: true, ..Default::default() }));
                    v.events.drain(..).for_each(|e| st.knock(&e.kind));
                }
                assert!(st.project(v.pos[0], v.pos[2], None).1 < 5.6);
                fixings += v.damage().skin.as_ref().unwrap().mounts.iter().filter(|m| m.broken).count();
                slides += 1;
            }
        }
    }
    println!("{fixings} fixings broken in {slides} slides");
    assert!(fixings < 66, "{fixings}");
}

/// In the rain every tyre has less grip, and the computer knows it: slower, but still on the road.
#[test]
fn rain() {
    for (id, t) in TYRES.iter() {
        let (dry, wet) = (t.on("cloudy"), t.on("rain"));
        assert!(!dry.wet && dry.grip == t.grip && wet.wet && wet.grip.iter().zip(&t.grip).all(|(w, d)| w <= d || t.rain > 1.0), "{id}");
        assert!(wet.grip[6] < t.grip[6] * 0.85, "{id}");
    }
    let of = |id: &str| TYRES[id].on("rain").grip;
    assert!(of("gravelSoft")[0] > of("gravelMedium")[0] && of("gravelMedium")[0] > of("gravelHard")[0]);
    all(vec![("braus", "halden", "tarSoft", 1.04..1.14), ("nouni", "vesper", "gravelSoft", 1.01..1.06)], |(road, c, tyre, slower)| {
        let st = Stage::build(Course::named(road).unwrap(), false, true);
        let [dry, wet] = ["cloudy", "rain"].map(|l| drive(&st, c, tyre, l));
        let k = wet.0.unwrap()[0] / dry.0.unwrap()[0];
        assert!(slower.contains(&k) && wet.1 == 0, "{road}: {k}, {}", wet.2);
    });
    // Each real rally outside Sweden has a wet stage.
    let wet = |e: &rally::Event| e.legs.iter().filter(|l| l.light == "rain").count();
    assert_eq!(EVENTS.iter().map(wet).sum::<usize>(), 3);
}

/// Puddles lie at the same places both ways, and only a wet tyre feels them: one on the right pulls to the right.
#[test]
fn puddles() {
    for road in ["nouni", "ouninpohja", "braus", "postitee"] {
        let [st, back] = [false, true].map(|r| Stage::build(Course::named(road).unwrap(), r, true));
        let deep = |s: usize, d: f64| st.pool(s as f64, d);
        let (mut seen, mut count, mut wet, mut off, mut all) = (false, 0, 0, 0.0, 0.0);
        for s in 0..st.n - 1 {
            let row: Vec<f64> = (-20..=20).map(|c| deep(s, c as f64 * 0.2)).collect();
            // The road is a little wider or narrower the other way, which moves those at its edge.
            off += (-20..=20).map(|c| (deep(s, c as f64 * 0.2) - back.pool((st.n - 1 - s) as f64, c as f64 * -0.2)).abs()).sum::<f64>();
            all += row.iter().sum::<f64>();
            let now = row.iter().any(|d| *d > 0.008);
            count += (now && !seen) as usize;
            wet += now as usize;
            seen = now;
        }
        let km = st.n as f64 / 1000.0;
        println!("{road}: {:.0} puddles a km, on {:.0}% of the length", count as f64 / km, wet as f64 / st.n as f64 * 100.0);
        assert!((5.0..32.0).contains(&(count as f64 / km)), "{road}");
        assert!(off < all * 0.25, "{road}: {off} of {all}");
        // A straight spot with water under the right wheels only.
        let (l, r) = (car("halden").track_f / -2.0, car("halden").track_f / 2.0);
        let spot = (200..st.n - 200).filter(|s| (s - 20..s + 40).all(|i| st.k[i].abs() < 0.004)).max_by(|a, b| {
            let v = |s: usize| (0..8).map(|i| deep(s + i, r) - 3.0 * deep(s + i, l)).sum::<f64>();
            v(*a).total_cmp(&v(*b))
        });
        let s = spot.unwrap();
        let go = |light: &str, v0: f64| {
            let mut v = Vehicle::new(car("halden"), &st, Default::default());
            v.set_tyre(&TYRES["gravelSoft"].on(light));
            v.reset(&st, s as f64 - 6.0, 0.0);
            let (tx, tz) = (st.tx[s - 6] as f64, st.tz[s - 6] as f64);
            v.vel = [tx * v0, 0.0, tz * v0];
            let mut turned = 0.0f64;
            for _ in 0..(20.0 / v0 * 120.0) as usize {
                v.step(&st, STEP, Some(&flick::vehicle::Input { throttle: 0.3, analog: true, ..Default::default() }));
                turned += v.yaw_rate * STEP;
            }
            (turned.to_degrees(), v.speed, v.wheels.iter().any(|w| w.pool > 0.0))
        };
        for v0 in [10.0, 25.0, 38.0] {
            let (dry, wet) = (go("cloudy", v0), go("rain", v0));
            println!("  {:.0} km/h at {s}, {:.0} mm: turned {:+.2} dry, {:+.2} wet, speed {:.1} and {:.1}", v0 * 3.6, deep(s + 3, r) * 1000.0, dry.0, wet.0, dry.1 * 3.6, wet.1 * 3.6);
            assert!(!dry.2);
        }
    }
}

#[test]
fn tables() {
    for e in EVENTS.iter() {
        let stops = rally::stops(&e.legs);
        assert_eq!((stops.len(), stops.iter().filter(|s| s.leg.power).count(), stops[5].leg.power), (6, 1, true), "{}", e.id);
        for s in stops {
            assert!(Course::named(&s.leg.course).is_some());
            for c in CARS.iter().copied() {
                assert!(rally::times(&s.leg, &c.id).contains_key(rally::suggested(&s.leg.course, &s.leg.light)));
            }
        }
    }
}

/// The table of times is what the computer needs: `cargo test --release --test roads times -- --ignored --nocapture`
/// prints it. FLICK_ROADS picks some of the roads, FLICK_TYRES=first only the first tyres,
/// FLICK_CARS some of the cars, FLICK_RAIN=1 drives in the rain.
#[test]
#[ignore]
fn times() {
    let only = std::env::var("FLICK_ROADS").unwrap_or_default();
    let rain = std::env::var("FLICK_RAIN").is_ok();
    let cars = std::env::var("FLICK_CARS").unwrap_or_default();
    let first = std::env::var("FLICK_TYRES").is_ok_and(|v| v == "first");
    let want: Vec<&str> = PLACES.keys().map(|k| k.as_str()).filter(|k| if only.is_empty() { Course::named(k).is_some_and(|c| !c.0.made) } else { only.split(',').any(|o| o == *k) }).collect();
    let roads: Vec<_> = want.iter().flat_map(|r| [(*r, false), (*r, true)]).collect();
    let stages = all(roads.clone(), |(r, rev)| std::sync::Arc::new(Mutex::new(Some(Stage::build(Course::named(r).unwrap(), *rev, true)))));
    let mut jobs = vec![];
    for (i, (r, rev)) in roads.iter().enumerate() {
        for c in CARS.iter().copied().filter(|c| cars.is_empty() || cars.split(',').any(|o| o == c.id)) {
            for t in &tyres(rally::kind(r))[..if first { 1 } else { 3 }] {
                jobs.push((i, *r, *rev, c.id.as_str(), *t));
            }
        }
    }
    // A stage is not shared between threads: each road and direction is driven by one.
    let by: Vec<Vec<_>> = (0..roads.len()).map(|i| jobs.iter().filter(|j| j.0 == i).cloned().collect()).collect();
    let done = all(by, |list| {
        let st = stages[list[0].0].lock().unwrap();
        list.iter().map(|j| (*j, drive(st.as_ref().unwrap(), j.3, j.4, if rain { "rain" } else { "clear" }))).collect::<Vec<_>>()
    })
    .concat();
    for ((_, r, rev, c, t), (time, resets, told)) in done {
        let key = format!("{r}-{}{}", if rev { "rev" } else { "fwd" }, if rain { "-rain" } else { "" });
        match time {
            Some(v) => println!("TIME {key} {c} {t} {} {} {} {} {resets} {:.0} km/h, {told}", v[0], v[1], v[2], v[3], (PLACES[r].length / v[0]) * 3.6),
            None => println!("NONE {key} {c} {t} {resets} {told}"),
        }
    }
    let _ = Kind::Gravel;
}

/// A building can be hit, is clear of the road and has nobody inside.
fn clear_of_all(s: &Stage, i: &flick::stage::Item, h: &flick::stage::homes::Home) {
    assert!(!i.solids.is_empty() || h.body == flick::stage::homes::Body::Open, "{} cannot be hit", i.name);
    let (c, n) = (i.yaw.cos(), i.yaw.sin());
    for (p, q) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0), (0.0, 1.0), (0.0, -1.0)] {
        let (p, q) = (p * h.half[0], q * h.half[1]);
        let (x, z) = (i.x + p * c + q * n, i.z - p * n + q * c);
        let g = s.ground(x, z);
        let edge = g.d.abs() - s.hw[g.s.max(0.0) as usize] as f64;
        // The width of the road differs a little by direction, and buildings are chosen forwards.
        assert!(edge > if s.reverse { 0.65 } else { 0.95 }, "{} at {:.0} m is {edge:.1} m from the road", i.name, g.s);
    }
    assert!(!s.people.iter().any(|m| {
        let (dx, dz) = (m.x - i.x, m.z - i.z);
        (dx * c - dz * n).abs() < h.half[0] && (dx * n + dz * c).abs() < h.half[1]
    }), "someone stands inside {}", i.name);
}

/// The buildings of Estonia stand where the map has them, clear of the road, and can be hit.
#[test]
fn estonia() {
    use flick::stage::homes;
    for id in ["prangli", "nouni", "postitee"] {
        let road = ROADS.iter().copied().find(|r| r.id == id).unwrap();
        for back in [false, true] {
            let s = Stage::build(Course(road), back, true);
            let map = &road.data().homes;
            let all: Vec<_> = s.items.iter().filter_map(|i| homes::find(i.name).map(|h| (i, h))).collect();
            let count = |k: &str| all.iter().filter(|(i, _)| i.name.contains(k)).count();
            let farms = all.iter().filter(|(i, _)| !["well", "wood_pile", "bus_stop"].iter().any(|k| i.name.contains(k))).count();
            println!("{id}: {farms} of {} buildings, {} wells, {} bus stops, {} ruins", map.len(), count("well"), count("bus_stop"), count("ruin"));
            assert!(farms * 10 > map.len() * 7 && count("well") > 5 && (2..8).contains(&count("bus_stop")) && count("ruin") > 0);
            assert!(!s.items.iter().any(|i| i.name == "house_red" || i.name == "barn_red"), "Swedish houses in {id}");
            for (i, h) in &all {
                clear_of_all(&s, i, h);
                let far = map.iter().map(|m| (m.x - i.x).hypot(m.z - i.z)).fold(f64::MAX, f64::min);
                assert!(far < 25.0 || i.name == "bus_stop_ee", "{} stands {far:.0} m from any building on the map", i.name);
            }
        }
    }
}

/// Finland has its own farms, saunas with jetties on the water, hay barns and mailboxes.
#[test]
fn finland() {
    use flick::stage::homes;
    for id in ["ouninpohja", "lankamaa"] {
        let road = ROADS.iter().copied().find(|r| r.id == id).unwrap();
        for back in [false, true] {
            let s = Stage::build(Course(road), back, true);
            let map = &road.data().homes;
            let all: Vec<_> = s.items.iter().filter_map(|i| homes::find(i.name).map(|h| (i, h))).collect();
            let count = |k: &str| all.iter().filter(|(i, _)| i.name.contains(k)).count();
            let near = |i: &flick::stage::Item| map.iter().map(|m| (m.x - i.x).hypot(m.z - i.z)).fold(f64::MAX, f64::min);
            let farms = all.iter().filter(|(i, _)| ["house_fi", "shed_fi", "barn_fi_large"].iter().any(|k| i.name.contains(k)) && near(i) < 6.0).count();
            println!("{id}: {farms} of {} buildings, {} jetties, {} hay barns, {} mailboxes", map.len(), count("jetty"), count("hay"), count("mail"));
            assert!(farms * 10 >= map.len() * 7 && count("jetty") > 0 && count("hay") > 0 && count("mail") > 2);
            assert!(!s.items.iter().any(|i| i.name == "house_red" || i.name == "barn_red"), "Swedish houses in {id}");
            for (i, h) in &all {
                clear_of_all(&s, i, h);
                if i.name == "jetty_fi" {
                    let (x, z) = (i.x + i.yaw.sin() * 3.5, i.z + i.yaw.cos() * 3.5);
                    let w = s.water_at(x, z);
                    assert!((i.y - w - 0.35).abs() < 0.05 && s.terr(x, z) < w, "a jetty on dry land at {x:.0} {z:.0}");
                }
            }
        }
    }
}

/// Sweden: farms where the map has them, and in the empty forest huts, towers and shelters on the ice.
#[test]
fn sweden() {
    use flick::stage::homes;
    for (id, ice) in [("vargasen", 1), ("ransby", 0)] {
        let road = ROADS.iter().copied().find(|r| r.id == id).unwrap();
        for back in [false, true] {
            let s = Stage::build(Course(road), back, true);
            let d = road.data();
            let all: Vec<_> = s.items.iter().filter_map(|i| homes::find(i.name).map(|h| (i, h))).collect();
            let count = |k: &str| all.iter().filter(|(i, _)| i.name.contains(k)).count();
            let near = |i: &flick::stage::Item| d.homes.iter().map(|m| (m.x - i.x).hypot(m.z - i.z)).fold(f64::MAX, f64::min);
            let farms = all.iter().filter(|(i, _)| !i.name.contains("wood_pile") && near(i) < 6.0).count();
            println!("{id}: {farms} of {} buildings, {} huts, {} towers, {} on the ice", d.homes.len(), count("forest"), count("tower"), count("ark"));
            assert!(farms * 10 >= d.homes.len() * 8 && count("forest") > 2 && count("tower") > 2 && count("ark") >= ice);
            assert!(!s.items.iter().any(|i| i.name.starts_with("house_red") || i.name.starts_with("barn_red")), "old houses in {id}");
            for (i, h) in &all {
                assert!(i.name.contains("_se"), "{} has no snow on it", i.name);
                clear_of_all(&s, i, h);
                if i.name == "ark_se" {
                    assert!(d.lake(i.x, i.z).is_some_and(|l| l.1 > 0.9), "a fishing shelter on land");
                }
            }
        }
    }
}

/// The mountains of Monte Carlo: villages, one chapel, a stone for each kilometre.
#[test]
fn france() {
    use flick::stage::homes;
    for id in ["turini", "braus"] {
        let road = ROADS.iter().copied().find(|r| r.id == id).unwrap();
        for back in [false, true] {
            let s = Stage::build(Course(road), back, true);
            let map = &road.data().homes;
            let all: Vec<_> = s.items.iter().filter_map(|i| homes::find(i.name).map(|h| (i, h))).collect();
            let count = |k: &str| all.iter().filter(|(i, _)| i.name.contains(k)).count();
            let near = |i: &flick::stage::Item| map.iter().map(|m| (m.x - i.x).hypot(m.z - i.z)).fold(f64::MAX, f64::min);
            let farms = all.iter().filter(|(i, _)| ["house", "barn", "shed"].iter().any(|k| i.name.contains(k)) && near(i) < 6.0).count();
            println!("{id}: {farms} of {} buildings, {} chapels, {} walls, {} kilometres", map.len(), count("chapel"), count("wall"), count("km_"));
            assert!(farms * 10 >= map.len() * 8 && count("chapel") == 1 && count("wall") > 8 && count("km_") > 6);
            assert!(!s.items.iter().any(|i| i.name == "chalet"), "old houses in {id}");
            for (i, h) in &all {
                clear_of_all(&s, i, h);
            }
        }
    }
}

/// A car thrown at the front of a building stops there and does not come through.
#[test]
fn walls() {
    use flick::stage::homes;
    let mut seen = vec![];
    for r in ROADS.iter().copied() {
        let s = Stage::build(Course(r), false, true);
        for it in &s.items {
            let Some(h) = homes::find(it.name) else { continue };
            if h.body == homes::Body::Open {
                continue;
            }
            let (n, c) = (it.yaw.sin(), it.yaw.cos());
            let off = h.half[1] + 5.0;
            let (x, z) = (it.x + n * off, it.z + c * off);
            // Level ground in front of it, and nothing else in the way.
            let mut free = true;
            s.solids_near(x, z, 2.6, |_, _| free = false);
            if seen.contains(&it.name) || !free || (s.terr(x, z) - it.y).abs() > 0.5 {
                continue;
            }
            seen.push(it.name);
            let mut v = Vehicle::new(car("halden"), &s, Default::default());
            v.reset_at(&s, x, z, it.yaw + std::f64::consts::PI);
            v.vel = [-n * 16.7, 0.0, -c * 16.7];
            let (mut deep, mut hits) = (f64::MAX, 0);
            for _ in 0..180 {
                v.step(&s, STEP, None);
                hits += v.events.len();
                v.events.clear();
                let (dx, dz) = (v.pos[0] - it.x, v.pos[2] - it.z);
                if (dx * c - dz * n).abs() < h.half[0] {
                    deep = deep.min(dx * n + dz * c - h.half[1]);
                }
            }
            println!("{:18} the middle of the car came as near as {deep:.1} m to the wall, {:.0} km/h after it", it.name, v.speed * 3.6);
            // Half the car is 2 m long; its nose is crushed.
            if matches!(h.body, homes::Body::Light(_)) {
                assert!(hits > 0, "{} was not hit", it.name);
                continue;
            }
            let least = if h.half[0] < 2.0 { -1.0 } else { 0.7 };
            assert!(hits > 0 && deep > least && deep < 2.6, "{}: {deep:.2} m", it.name);
        }
    }
    assert!(seen.len() >= 50, "only {seen:?}");
}

/// Stages that turn from road to road: every kind of road is there, asphalt begins without a gap, and a
/// bridge has a level deck over water with rails on both sides.
#[test]
fn joined() {
    use flick::stage::{surf, Bridge};
    all(["kintsli", "polgaste", "tabernas", "rambla"].iter().flat_map(|r| [(*r, false), (*r, true)]).collect(), |(id, reverse)| {
        let r = ROADS.iter().copied().find(|r| r.id == *id).unwrap();
        let st = Stage::build(Course(r), *reverse, true);
        assert!(st.joined);
        let way = st.start_s..st.finish_s;
        let paved = way.clone().filter(|i| st.surf_c[*i] == surf::ASPHALT).count() as f64 / way.len() as f64;
        let (lo, hi) = way.clone().fold((9.0f32, 0.0f32), |(l, h), i| (l.min(st.hw[i]), h.max(st.hw[i])));
        println!("{id} {reverse}: {:.0}% paved, half width {lo:.1} to {hi:.1} m, {} bridges, {} dead trees", paved * 100.0, st.bridges.len(), st.items.iter().filter(|i| i.name.starts_with("trunk_es")).count());
        assert!(*id == "tabernas" || (0.1..0.7).contains(&paved) && hi - lo > 0.8);
        assert_eq!(st.bridges.len(), matches!(*id, "kintsli" | "polgaste") as usize);
        assert_eq!(st.dry(), matches!(*id, "tabernas" | "rambla"));
        for b in &st.bridges {
            let deck = st.y[b.at] as f64;
            for i in b.at - b.half as usize..=b.at + b.half as usize {
                assert!((st.y[i] as f64 - deck).abs() < 0.05, "the deck climbs");
                for side in [-1.0, 1.0] {
                    let d = side * (st.hw[i] as f64 + 0.5);
                    let (x, z) = (st.x[i] as f64 - st.tz[i] as f64 * d, st.z[i] as f64 + st.tx[i] as f64 * d);
                    let mut rail = false;
                    st.solids_near(x, z, 0.6, |_, _| rail = true);
                    assert!(rail, "no rail at {i}");
                }
            }
            // The stream beside the bridge, on both sides.
            for q in [-12.0, 12.0] {
                let (x, z) = (b.x - b.tz * q - b.tx * b.bend(q), b.z + b.tx * q - b.tz * b.bend(q));
                let g = st.ground(x, z);
                assert!(g.h < b.water - 0.3 && g.h < deck - 2.0 && g.surf == surf::WATER, "{id}: {:.1} m under the deck, water {:.1}", deck - g.h, deck - b.water);
                assert!(q.abs() < Bridge::REACH);
            }
        }
    });
}

/// The same buildings stand at the same places whichever way one drives.
#[test]
fn both_ways() {
    use flick::stage::homes;
    for r in ROADS.iter().copied() {
        let l = [false, true].map(|back| {
            let s = Stage::build(Course(r), back, true);
            let of = |i: &flick::stage::Item| homes::find(i.name).filter(|_| !i.name.starts_with("bridge")).map(|_| (format!("{} {} {} {}", i.name, i.x, i.z, i.yaw), i.y));
            s.items.iter().filter_map(of).collect::<Vec<_>>()
        });
        assert!(l[0].len() > 20 && l[0].len() == l[1].len(), "{}", r.id);
        // A few small things take their height from the ground, which is worked out anew for each direction.
        for (a, b) in l[0].iter().zip(&l[1]) {
            assert!(a.0 == b.0 && (a.1 - b.1).abs() < 0.2, "{}: {a:?} and {b:?}", r.id);
        }
    }
}
