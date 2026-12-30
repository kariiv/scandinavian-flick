//! The stage rules against the original (tools/race_ref.cjs).
use flick::race::{Car, Event, Fault, Phase, Race};
use flick::stage::{Course, Stage};
use serde_json::{json, Value};

fn show(e: &Event) -> Value {
    let kind = |f: &Fault| match f {
        Fault::FalseStart => "false-start",
        Fault::Cut => "cut",
        Fault::Shortcut => "shortcut",
        Fault::MissedControl => "missed-control",
        Fault::MissedFinish => "missed-finish",
        Fault::Reset => "reset",
    };
    match e {
        Event::Ready => json!(["ready", null, null]),
        Event::Count(n) => json!(["count", null, *n as f64]),
        Event::Go => json!(["go", null, null]),
        Event::Penalty(f, s) => json!(["penalty", kind(f), s]),
        Event::Split { time, .. } => json!(["split", null, time]),
        Event::Finish { time, .. } => json!(["finish", null, time]),
        Event::Stop => json!(["stop", null, null]),
        Event::Stuck(on) => json!([if *on { "stuck" } else { "unstuck" }, null, null]),
        Event::WrongWay(on) => json!([if *on { "wrong-way" } else { "right-way" }, null, null]),
        Event::Retired => json!(["retired", null, null]),
    }
}

#[test]
fn same_rulings() {
    let all: Vec<Value> = serde_json::from_slice(&std::fs::read("tests/ref/race.json").unwrap()).unwrap();
    for (n, o) in all.iter().enumerate() {
        let course = if o["course"] == "snow" { Course::of("snow") } else { Course::of("forest") };
        let st = Stage::build(course, o["reverse"] == true, false);
        let mut r = Race::new(&st);
        let mut got = vec![];
        let steps: Vec<f64> = o["steps"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        for (i, c) in steps.chunks(6).enumerate() {
            if c[0] == 1.0 {
                // The recording holds the place after the reset; the ruling must lead to it.
                if let Some(s) = r.reset(steps[i * 6 - 5] + steps[i * 6 - 2] / 60.0) {
                    assert!((s - c[1]).abs() < 1.0, "drive {n}: put back at {s}, not {}", c[1]);
                }
            }
            r.update(1.0 / 60.0, &Car { s: c[1], d: c[2], speed: c[3], vs: c[4], up: c[5] });
            for e in r.events.drain(..) {
                let mut v = show(&e);
                v.as_array_mut().unwrap().insert(0, json!(i));
                got.push(v);
            }
        }
        let num = |v: &Value| v.as_f64();
        for (k, (a, b)) in got.iter().zip(o["ev"].as_array().unwrap()).enumerate() {
            let same = a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && match (num(&a[3]), num(&b[3])) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-9,
                (x, y) => x == y,
            };
            assert!(same, "drive {n}, event {k}: {a} and {b}");
        }
        assert_eq!(got.len(), o["ev"].as_array().unwrap().len());
        assert_eq!(r.phase == Phase::Done, o["phase"] == "done");
        assert!((r.clock - num(&o["clock"]).unwrap()).abs() < 1e-6);
        assert!((r.distance - num(&o["distance"]).unwrap()).abs() < 1e-3);
        assert_eq!(r.penalty, num(&o["penalty"]).unwrap());
        assert_eq!(r.resets as f64, num(&o["resets"]).unwrap());
    }
}
