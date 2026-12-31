//! Careless driving with damage on, compared with the original (`node tools/crash_ref.cjs`).
//! A crash magnifies rounding, so samples count only while the original agrees with itself
//! after a nudge of 1e-10 m/s.
use flick::data::{car, TYRES};
use flick::stage::{Course, Solid, SolidKind, Stage};
use flick::vehicle::{Event, EventKind, Input, Settings, Vehicle};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn name(e: &Event) -> &'static str {
    match e.kind {
        EventKind::Shift { .. } => "shift",
        EventKind::Pop => "pop",
        EventKind::Land { .. } => "land",
        EventKind::Hit { .. } => "hit",
        EventKind::Scrape { .. } => "scrape",
        EventKind::Roll => "roll",
        EventKind::Stall => "stall",
        EventKind::Crunch { .. } => "crunch",
        EventKind::Puncture { .. } => "puncture",
        EventKind::WheelOff { .. } => "part",
        EventKind::Fault { .. } => "fault",
        EventKind::Start { .. } => "start",
        EventKind::Push => "push",
        EventKind::Glass { .. } => "glass",
        EventKind::Part { .. } => "part",
        EventKind::Clank { .. } => "clank",
        EventKind::Rattle { .. } => "rattle",
        EventKind::Drag { .. } => "drag",
    }
}

/// Sums that describe the bodywork, as `tools/crash_ref.cjs --skin` records them.
fn body(v: &Vehicle) -> Vec<f64> {
    let (s, p) = (v.damage().skin.as_ref().unwrap(), v.damage().parts.as_ref().unwrap());
    let sum = |a: &[f32]| a.iter().fold(0.0, |s, x| s + x.abs() as f64);
    let far = s.x.iter().zip(&s.x0).fold(0.0, |s, (x, y)| s + (*x as f64 - *y as f64).abs());
    let mut out = vec![far, sum(&s.strain), sum(&s.scrape), sum(&s.lost), sum(&s.soil)];
    out.push(s.mounts.iter().filter(|m| m.broken).count() as f64);
    out.push(s.panels.iter().map(|q| q.torn as f64).sum());
    out.push(s.panels.iter().filter(|q| q.loose).count() as f64);
    out.push(s.panels.iter().map(|q| q.stress).sum());
    out.push(p.bodies.len() as f64);
    for k in 0..3 {
        out.push(p.bodies.iter().map(|b| b.x[k]).sum());
    }
    for k in 0..3 {
        out.push(p.bodies.iter().map(|b| b.v[k]).sum());
    }
    out.push(p.glass.iter().map(|g| *g as f64).sum());
    out.push(p.n_crack as f64);
    out.push(p.crack.iter().flatten().fold(0.0, |s, x| s + x.abs() as f64));
    out
}

fn run(idx: usize) {
    drive(idx, false);
}
fn drive(idx: usize, skin: bool) {
    let file = if skin { "tests/ref/skin.json" } else { "tests/ref/crash.json" };
    let all: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let r = &all[idx];
    let num = |v: &Value| v.as_f64().unwrap();
    let course = if r["course"] == "snow" { Course::of("snow") } else { Course::of("forest") };
    let mut stage = Stage::build(course, r["reverse"].as_bool().unwrap(), true);
    // In the original nothing holds signs in the ground (`tests/signs.rs` is about that here).
    stage.solids.iter_mut().for_each(|s| s.hold = 0.0);
    // Nor are its rocks these: here are those of the original.
    for s in stage.solids.iter_mut().filter(|s| matches!(s.kind, SolidKind::Rock)) {
        s.y = -1e6;
    }
    let ways = if r["reverse"] == true { "_rev" } else { "" };
    let old: Value = serde_json::from_slice(&std::fs::read(format!("tests/ref/stage_{}{ways}.json", course.id())).unwrap()).unwrap();
    for b in old["rocks"].as_array().unwrap() {
        let (x, z, k) = (num(&b[1]), num(&b[3]), num(&b[5]));
        let y = stage.ground(x, z).h;
        let of = [("a", 1.31, 1.19), ("b", 0.92, 1.24), ("c", 0.73, 1.03), ("d", 0.53, 0.5), ("e", 0.34, 0.25), ("f", 0.17, 0.15)];
        let (y, r, h) = match b[0].as_str().unwrap().strip_prefix("boulder_") {
            Some(n) => of.iter().find(|o| o.0 == n).map(|o| (y - 0.3, o.1 * k * 0.82, o.2 * k * 0.8 + 0.25)).unwrap(),
            None => (y - 3.0, 1.5 * k, 3.0),
        };
        if r > 0.24 * 0.82 {
            stage.add_solid(Solid { x, y, z, r, h, mass: 0.0, hold: 0.0, kind: SolidKind::Rock, down: Default::default() });
        }
    }
    let settings =
        Settings { abs: 1.0, tc: 0.0, stability: 0.0, steer_assist: 1.0, auto_gear: true, damage: num(&r["damage"]) };
    let spec = car(r["car"].as_str().unwrap());
    let mut v = Vehicle::new(spec, &stage, settings);
    if skin {
        v.fit_skin(&["lamp_pod"]);
    }
    v.set_tyre(&TYRES["gravelMedium"]);
    let (s, a) = (num(&r["s"]), num(&r["v0"]));
    let go = |v: &mut Vehicle, s: f64| {
        v.reset(&stage, s, 0.0);
        let q = v.quat;
        v.vel = [
            2.0 * (q[0] * q[2] + q[3] * q[1]) * a,
            2.0 * (q[1] * q[2] - q[3] * q[0]) * a,
            (1.0 - 2.0 * (q[0] * q[0] + q[1] * q[1])) * a,
        ];
        v.om = [a / spec.wheel.radius; 4];
        v.gear = 3;
    };
    go(&mut v, s);
    let samples = r["samples"].as_array().unwrap();
    let mut events: BTreeMap<&str, u64> = BTreeMap::new();
    let agree = r["agree"].as_u64().unwrap();
    // In this drive the original drags the bodywork along with a post that fell earlier, a fault
    // corrected here (`tests/signs.rs`): from then on only the rest of the car is compared.
    let sound = if skin && idx == 5 { 170 } else { u64::MAX };
    let (mut still, mut places, mut worst, mut bad) = (0, 0, 0.0f64, None);
    let clock = std::time::Instant::now();
    let mut slowest = 0.0f64;
    for t in 0..120 * r["secs"].as_u64().unwrap() {
        let time = t as f64 / 120.0;
        still = if v.speed < 1.0 { still + 1 } else { 0 };
        let back = (still > 120 && still < 360) || (t % 1200 > 900 && v.speed < 3.0);
        let input = Input {
            steer: num(&r["amp"]) * libm::sin(time * num(&r["rate"])) + 0.15 * libm::sin(time * 7.0),
            throttle: if back { 0.0 } else { 1.0 },
            brake: if back { 1.0 } else { 0.0 },
            handbrake: if t % 700 > 660 { 1.0 } else { 0.0 },
            analog: true,
            ..Input::default()
        };
        let step = std::time::Instant::now();
        v.step(&stage, 1.0 / 120.0, Some(&input));
        slowest = slowest.max(step.elapsed().as_secs_f64() * 1e3);
        for e in v.events.drain(..) {
            *events.entry(name(&e)).or_default() += 1;
        }
        if t % 10 == 0 && t / 10 < agree {
            let d = v.damage();
            let (f, z, w) = (&d.frame, d.faults.totals, v.damage_box());
            let mut got = vec![t as f64];
            got.extend(v.pos);
            got.extend(v.quat);
            got.extend(v.vel);
            got.extend(v.angvel);
            got.extend([v.engine.rpm, v.gear as f64, f.u.iter().fold(0.0, |a, x| a + x.abs()), f.n_dead as f64]);
            got.extend([d.faults.temp, v.effects.torque, v.effects.n_lost as f64]);
            got.extend([z.body, z.engine, z.gearbox, z.suspension, z.steering, z.lights, w[1], w[0]]);
            got.extend(v.toe);
            if skin {
                got.extend(body(&v));
            }
            assert_eq!(got.len(), samples[t as usize / 10].as_array().unwrap().len());
            let n = got.len();
            let rest = if skin && t >= sound { n - 19 } else { n };
            for (k, (x, y)) in got[..rest].iter().zip(samples[t as usize / 10].as_array().unwrap()).enumerate() {
                let e = (x - num(y)).abs();
                worst = if e.is_nan() { f64::INFINITY } else { worst.max(e) };
                if e.is_nan() || e > 1e-6 {
                    bad = bad.or(Some((t, k, *x, num(y))));
                }
            }
        }
        if still > 600 || t == 2400 {
            places += 1;
            if places % 2 == 0 {
                v.repair();
            }
            go(&mut v, s + places as f64 * 150.0);
            still = 0;
        }
    }
    println!("{} {}: worst {worst:.2e}, first bad {bad:?}, compared {:.1} s", r["course"], r["car"], agree as f64 / 12.0);
    println!("  {:.0} ms, slowest step {slowest:.2} ms", clock.elapsed().as_secs_f64() * 1e3);
    println!("  rust {events:?}\n  js   {}", r["events"]);
    assert!(worst < 1e-4);
    if r["eventsAgree"] != true || sound < u64::MAX {
        return;
    }
    for (k, n) in r["events"].as_object().unwrap() {
        assert_eq!(events.get(k.as_str()).copied(), n.as_u64(), "{k}");
    }
}

#[test]
fn forest_halden() {
    run(0);
}
#[test]
fn forest_tarn() {
    run(1);
}
#[test]
fn snow_vesper() {
    run(2);
}
#[test]
fn snow_reverse_halden_reduced() {
    run(3);
}
#[test]
fn forest_reverse_vesper() {
    run(4);
}
#[test]
fn snow_tarn() {
    run(5);
}

#[test]
fn skin_forest_halden() {
    drive(0, true);
}
#[test]
fn skin_forest_tarn() {
    drive(1, true);
}
#[test]
fn skin_snow_vesper() {
    drive(2, true);
}
#[test]
fn skin_snow_reverse_halden_reduced() {
    drive(3, true);
}
#[test]
fn skin_forest_reverse_vesper() {
    drive(4, true);
}
#[test]
fn skin_snow_tarn() {
    drive(5, true);
}
