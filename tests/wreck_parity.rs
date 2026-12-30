//! Damage kept between stages, compared with the original (`node tools/wreck_ref.cjs`): what the
//! original saved is loaded here, some jobs are done, and the car must be in the same state.
use flick::data::{car, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::{faults, wreck::Wreck, Input, Settings, Vehicle};
use serde_json::Value;

const NO: f64 = f64::NAN;

/// The same lists as in the tool, with `NO` for what cannot be seen from outside.
fn state(v: &Vehicle) -> [Vec<f64>; 5] {
    let sum = |a: &[f64]| a.iter().fold(0.0, |s, x| s + x.abs());
    let sm = |a: &[f32]| a.iter().fold(0.0, |s, x| s + x.abs() as f64);
    let on = |a: &[bool]| a.iter().filter(|b| **b).count() as f64;
    let d = v.damage();
    let (f, t, k) = (&d.frame, &d.faults, &v.effects);
    let (s, p) = (d.skin.as_ref().unwrap(), d.parts.as_ref().unwrap());
    let frame = vec![sum(&f.u), NO, NO, f.n_dead as f64, on(&f.gone), f.damaged as u8 as f64, sum(&f.zone_crush)];
    // One car has no intercooler.
    let spec = flick::data::structure(&v.car.id);
    let has = |i: &usize| *i >= faults::STEERING || spec.parts.contains_key(&faults::name(*i));
    let ids: Vec<usize> = (0..faults::PARTS).filter(has).collect();
    let mut fault: Vec<f64> = ids.iter().map(|i| t.h[*i]).collect();
    fault.extend(ids.iter().map(|i| t.level[*i] as f64));
    fault.extend([t.temp, t.coolant, t.oil, t.fuel, k.fluid, t.gasket, t.bearing, NO, NO]);
    let mut e = vec![k.torque, k.misfire, k.run as u8 as f64, k.lock, k.n_lost as f64, k.cd_a, k.cl_f, k.cl_r];
    e.extend(k.gear.map(|g| g as u8 as f64));
    for l in [k.rub, k.ks, k.cs, k.brake, k.shaft.map(|g| g as u8 as f64), k.lost.map(|g| g as u8 as f64)] {
        e.extend(l);
    }
    let b = v.damage_box();
    e.extend([b[1], b[0]]);
    e.extend(v.toe);
    e.extend([NO; 12]);
    e.extend(v.wheels.each_ref().map(|w| w.punctured as u8 as f64));
    let far = s.x.iter().zip(&s.x0).fold(0.0, |s, (x, y)| s + (*x as f64 - *y as f64).abs());
    let skin = vec![
        far,
        sm(&s.nrm),
        sm(&s.strain),
        sm(&s.scrape),
        sm(&s.lost),
        sm(&s.soil),
        NO,
        NO,
        NO,
        on(&s.ldead),
        s.lt.iter().filter(|x| **x > 99.0).count() as f64,
        s.mounts.iter().filter(|m| m.broken).count() as f64,
        s.panels.iter().map(|q| q.torn as f64).sum(),
        s.panels.iter().filter(|q| q.loose).count() as f64,
        s.panels.iter().map(|q| q.stress).sum(),
        s.panels.iter().map(|q| q.crush).sum(),
    ];
    let mut parts = vec![p.bodies.len() as f64];
    for k in 0..3 {
        parts.push(p.bodies.iter().map(|b| b.x[k]).sum());
    }
    for k in 0..3 {
        parts.push(p.bodies.iter().map(|b| b.v[k]).sum());
    }
    parts.push(p.glass.iter().map(|g| *g as f64).sum());
    parts.push(p.n_crack as f64);
    parts.push(p.crack.iter().flatten().fold(0.0, |s, x| s + x.abs() as f64));
    parts.push(on(&p.off));
    parts.push(NO);
    parts.push(p.state.iter().map(|s| s.map_or(0.0, |s| if s == flick::vehicle::parts::State::Off { 2.0 } else { 1.0 })).sum());
    parts.push(p.t.iter().flatten().fold(0.0, |s, x| s + x.abs() as f64));
    [frame, fault, e, skin, parts]
}

fn same(got: &[Vec<f64>; 5], want: &Value, near: f64, what: &str) {
    for (g, n) in got.iter().zip(["frame", "faults", "effects", "skin", "parts"]) {
        let w = want[n].as_array().unwrap();
        assert_eq!(g.len(), w.len(), "{what} {n}");
        for (i, (x, y)) in g.iter().zip(w).enumerate() {
            // What the original does not repeat itself after a nudge is left out.
            let Some(y) = y.as_f64() else { continue };
            assert!(x.is_nan() || (x - y).abs() <= near * (1.0 + y.abs()), "{what} {n}[{i}]: {x}, not {y}");
        }
    }
}

fn run(idx: usize) {
    let all: Value = serde_json::from_slice(&std::fs::read("tests/ref/wreck.json").unwrap()).unwrap();
    let r = &all[idx];
    let course = if r["course"] == "snow" { Course::of("snow") } else { Course::of("forest") };
    let stage = Stage::build(course, r["reverse"].as_bool().unwrap(), true);
    let settings =
        Settings { abs: 1.0, tc: 0.0, stability: 0.0, steer_assist: 1.0, auto_gear: true, damage: 1.0 };
    let wreck: Wreck = serde_json::from_value(r["wreck"].clone()).unwrap();
    // Nothing of what the original keeps is left out.
    assert_eq!(serde_json::to_value(&wreck).unwrap()["skin"], r["wreck"]["skin"]);
    let s = r["s"].as_f64().unwrap();
    assert_eq!(faults::PARTS, 40);
    for a in r["after"].as_array().unwrap() {
        let jobs: Vec<String> = serde_json::from_value(a["jobs"].clone()).unwrap();
        let what = format!("{} {} after {jobs:?}", r["course"], r["car"]);
        let mut v = Vehicle::new(car(r["car"].as_str().unwrap()), &stage, settings);
        v.fit_skin(&["lamp_pod"]);
        v.set_tyre(&TYRES["gravelMedium"]);
        v.reset(&stage, s, 0.0);
        v.set_wreck(Some(&wreck), &jobs);
        assert!(v.events.is_empty());
        same(&state(&v), &a["now"], 1e-7, &what);
        let kept = v.wreck();
        let want: Option<Wreck> = serde_json::from_value(a["saved"].clone()).unwrap();
        assert_eq!(kept.is_some(), want.is_some(), "{what}");
        if let (Some(k), Some(w)) = (kept, want) {
            assert_eq!((&k.frame, &k.faults, &k.zones), (&w.frame, &w.faults, &w.zones), "{what}");
            assert!(k.parts == w.parts, "{what}: {:?} {:?}", k.parts, w.parts);
            for (n, p) in &w.skin {
                assert!(k.skin.get(n) == Some(p), "{what}: {n} is kept differently");
            }
            assert_eq!(k.skin.len(), w.skin.len(), "{what}");
        }
        v.reset(&stage, s + 40.0, 0.0);
        v.hold = true;
        for _ in 0..60 {
            v.step(&stage, 1.0 / 120.0, Some(&Input { brake: 1.0, handbrake: 1.0, ..Input::default() }));
        }
        same(&state(&v), &a["later"], 1e-4, &format!("{what}, later"));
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
fn snow_reverse_halden() {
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
fn forest_halden_hard() {
    run(6);
}
#[test]
fn forest_reverse_tarn_hard() {
    run(7);
}
