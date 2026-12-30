//! Drives whole stages with the AI and compares every sample with the original
//! JavaScript physics (`node tools/drive_ref.cjs`).
use flick::ai::Driver;
use flick::data::{car, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::{EventKind, Settings, Vehicle};
use serde_json::Value;
use std::collections::BTreeMap;

fn run(idx: usize) {
    let all: Value = serde_json::from_slice(&std::fs::read("tests/ref/drive.json").unwrap()).unwrap();
    let r = &all[idx];
    let num = |v: &Value| v.as_f64().unwrap();
    let course = if r["course"] == "snow" { Course::of("snow") } else { Course::of("forest") };
    let stage = Stage::build(course, r["reverse"].as_bool().unwrap(), true);
    let q = &r["settings"];
    let settings = Settings {
        abs: num(&q["abs"]),
        tc: num(&q["tc"]),
        stability: num(&q["stability"]),
        steer_assist: num(&q["steerAssist"]),
        auto_gear: q["autoGear"].as_bool().unwrap(),
        damage: 0.0,
    };
    let spec = car(r["car"].as_str().unwrap());
    let tyre = &TYRES[r["tyre"].as_str().unwrap()];
    let mut v = Vehicle::new(spec, &stage, settings);
    v.set_tyre(tyre);
    v.reset(&stage, stage.start_s as f64 - 3.0, 0.0);
    let mut ai = Driver::new(&stage, spec, num(&r["skill"]), Some(tyre));
    let est = ai.estimate(stage.start_s as f64, stage.finish_s as f64);
    println!("{} {}: estimate diff {:.3e}", r["course"], r["car"], (est - num(&r["estimate"])).abs());

    let samples = r["samples"].as_array().unwrap();
    let mut next = 0;
    let mut events = BTreeMap::new();
    let mut worst = 0.0f64;
    let mut first_bad = None;
    let mut done = None;
    let clock = std::time::Instant::now();
    for tick in 0..120 * 600u64 {
        let input = ai.control(&stage, &v, 1.0 / 120.0);
        v.step(&stage, 1.0 / 120.0, Some(&input));
        for e in v.events.drain(..) {
            let k = match e.kind {
                EventKind::Shift { .. } => "shift",
                EventKind::Pop => "pop",
                EventKind::Land { .. } => "land",
                EventKind::Hit { .. } => "hit",
                EventKind::Scrape { .. } => "scrape",
                EventKind::Roll => "roll",
                EventKind::Stall => "stall",
                k => panic!("damage is off, but: {k:?}"),
            };
            *events.entry(k).or_insert(0u64) += 1;
        }
        if next < samples.len() && num(&samples[next][0]) as u64 == tick {
            let mut s: Vec<f64> = vec![];
            s.extend(v.pos);
            s.extend(v.quat);
            s.extend(v.vel);
            s.extend(v.angvel);
            s.extend([v.engine.rpm, v.gear as f64, v.steer_angle]);
            s.extend(v.comp);
            s.extend(v.om);
            s.push(v.turbo);
            for (k, x) in s.iter().enumerate() {
                let e = (x - num(&samples[next][k + 1])).abs();
                if (e > 1e-6 || e.is_nan()) && first_bad.is_none() {
                    first_bad = Some((tick, k, *x, num(&samples[next][k + 1])));
                }
                worst = if e.is_nan() { f64::INFINITY } else { worst.max(e) };
            }
            next += 1;
        }
        if ai.wants_reset {
            v.reset(&stage, ai.station().unwrap(), 0.0);
            ai.reset();
        }
        if stage.project(v.pos[0], v.pos[2], None).0 >= stage.finish_s as f64 {
            done = Some(tick);
            break;
        }
    }
    println!(
        "  finish tick {:?} (js {}), {} samples, worst diff {:.3e}, first bad {:?}, {:.0} ms",
        done, r["done"], next, worst, first_bad, clock.elapsed().as_secs_f64() * 1e3
    );
    println!("  events {:?}\n  js     {}", events, r["events"]);
    assert_eq!(done, r["done"].as_u64());
    assert!(worst < 1e-6);
    for (k, n) in &events {
        assert_eq!(Some(*n), r["events"][*k].as_u64(), "{k}");
    }
}

#[test]
fn forest_halden() {
    run(0);
}
#[test]
fn snow_vesper() {
    run(1);
}
#[test]
fn forest_reverse_tarn_manual() {
    run(2);
}
#[test]
fn snow_reverse_halden_no_abs() {
    run(3);
}
