//! The rally and service rules against the original: `node tools/rally_ref.cjs` writes the expected values.
use flick::rally::{Pacer, Rally, Row, Run, Total, YOU};
use flick::service;
use flick::store::Plan;
use flick::vehicle::wreck::Wreck;
use serde_json::{json, Value};

fn read(name: &str) -> Value {
    let p = format!("{}/tests/ref/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}
#[track_caller]
fn same(what: &str, a: Value, b: &Value) {
    fn eq(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| eq(a, b)),
            (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9,
            _ => a == b,
        }
    }
    if let (Value::Array(x), Value::Array(y)) = (&a, b) {
        for (i, (x, y)) in x.iter().zip(y).enumerate() {
            assert!(eq(x, y), "{what}, line {i}:\n{x}\n{y}");
        }
    }
    assert!(eq(&a, b), "{what}:\n{a}\n{b}");
}
fn table(t: &[Row<Total>]) -> Value {
    t.iter().map(|r| json!([r.who.id, r.pos, r.gap, r.of.time, r.of.moved, r.of.times, r.of.stopped])).collect()
}
fn result(r: &Rally) -> [Value; 2] {
    let o = r.result(r.index);
    [
        o.rows.iter().map(|r| json!([r.who.id, r.pos, r.gap, r.of.time])).collect(),
        o.lines.iter().map(|l| json!([l.time, l.diff, l.pos, l.fastest])).collect(),
    ]
}

#[test]
fn rallies() {
    let wrecks: Vec<Wreck> = read("wreck").as_array().unwrap().iter().filter(|w| !w["wreck"].is_null())
        .map(|w| serde_json::from_value(w["wreck"].clone()).unwrap()).collect();
    for (n, o) in read("rally").as_array().unwrap().iter().enumerate() {
        let s = |k: &str| o[k].as_str().unwrap().to_string();
        let plan = Plan { stage: s("course"), reverse: o["reverse"].as_bool().unwrap(), light: s("condition"), clock: None, car: s("car"), tyre: "gravelHard".into() };
        let seed = o["seed"].as_u64().unwrap() as u32;
        let none = Default::default();
        let mut r = if o["weekend"] == true { Rally::weekend(&plan, &s("level"), 27, &none, seed) } else { Rally::single(&plan, &s("level"), 27, seed) };
        let stops: Value = r.stops.iter().map(|s| json!([s.label, s.title, s.light, s.temp, s.length, s.leg.clock])).collect();
        same("stages", stops, &o["stops"]);
        for (k, st) in o["steps"].as_array().unwrap().iter().enumerate() {
            let at = |t: &str| format!("rally {n}, stage {k}, {t}");
            let f = r.field();
            same(&at("field"), f.iter().map(|r| json!([r.id, r.absent, r.splits, r.time])).collect(), &st["field"]);
            let t = r.target();
            let [a, b, c, d] = t.times;
            same(&at("target"), json!([t.who, a, b, c, d, t.podium]), &st["target"]);
            let (clock, no) = r.start();
            same(&at("start"), json!([clock, no]), &st["start"]);
            let you = &st["you"];
            let wreck = you["wreck"].as_u64().map(|i| wrecks[i as usize].clone());
            let list = |v: &Value| -> Vec<Option<f64>> { v.as_array().unwrap().iter().map(|x| x.as_f64()).collect() };
            let run = Run { splits: list(&you["splits"]), time: you["time"].as_f64(), reason: you["reason"].as_str().map(Into::into), ..Run::default() };
            if let Some(t) = run.time {
                let pos = r.field().iter().filter(|x| x.time.is_some_and(|x| x < t)).count() + 1;
                assert_eq!(Rally::place(&f, 3, t), pos);
            }
            r.finish(run, wreck);
            let check = |r: &Rally, what: &str, v: &Value| {
                let [rows, lines] = result(r);
                same(&at(what), rows, &v["rows"]);
                same(&at(what), lines, &v["lines"]);
                assert_eq!(json!(r.can_rejoin()), v["can"]);
            };
            check(&r, "result", &st["result"]);
            if !st["again"].is_null() {
                r.rejoin();
                check(&r, "after going on", &st["again"]);
            }
            same(&at("overall"), table(&r.overall(r.index)), &st["overall"]);
            // Nothing is lost in the file.
            let text = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Rally>(&text).unwrap().check().as_ref(), Some(&r));
            if !st["end"].is_null() {
                assert!(r.done() && r.at_service(&none).is_none());
                let (all, power) = r.end();
                let all: Value = all.iter().map(|r| json!([r.who.id, r.of.points, r.of.wins])).collect();
                same(&at("end"), json!([all, power.iter().map(|p| json!([p.0.id, p.1, p.2])).collect::<Value>()]), &st["end"]);
                continue;
            }
            let s = r.at_service(&none).unwrap();
            let jobs = s.items.iter().map(|j| json!([j.id, j.name, j.k, j.state, j.effect, j.minutes, j.weight, j.stops]));
            same(&at("jobs"), jobs.collect(), &st["items"]);
            same(&at("plan"), json!([s.suggested, s.tyre]), &json!([st["suggested"], st["tyre"]]));
            let pick: Vec<String> = serde_json::from_value(st["pick"].clone()).unwrap();
            let b = service::bill(&s.items, &pick);
            same(&at("bill"), json!([b.used, b.left, b.late, b.penalty, b.allowed, b.stops]), &st["bill"]);
            let left = r.leave_service(&pick, &s.tyre);
            assert_eq!(json!(left), st["left"]);
            if !left {
                r.leave_service(&[], &s.tyre);
            }
        }
    }
}

#[test]
fn nonsense_is_refused() {
    let r = Rally::weekend(&Plan::default(), "works", 27, &Default::default(), 5);
    assert!(r.clone().check().is_some());
    assert!(Rally { index: 6, ..r.clone() }.check().is_none());
    assert!(Rally { car: "boat".into(), ..r.clone() }.check().is_none());
    assert!(Rally { results: vec![vec![]], ..r.clone() }.check().is_none());
    let mut other = r.clone();
    other.legs[2].light = "noon".into();
    assert!(other.check().is_none());
    // Fewer stages than now are fine: the rally goes on as it was planned.
    let mut short = r;
    short.legs.truncate(2);
    assert_eq!(short.check().unwrap().stops.len(), 2);
    assert_eq!(YOU, "player");
}
#[test]
fn pacer() {
    let p = Pacer::new(&[100.0, 200.0, 400.0], &[10.0, 20.0]);
    assert_eq!([50.0, 100.0, 150.0, 300.0, 500.0].map(|s| p.time(s)), [0.0, 0.0, 5.0, 15.0, 20.0]);
    assert_eq!([-1.0, 5.0, 15.0, 30.0].map(|t| p.station(t)), [100.0, 150.0, 300.0, 400.0]);
}
