//! Compares generated stages with ones produced by the original JavaScript
//! (`node tools/stage_ref.cjs`).
use flick::stage::{Course, FeatKind, Solid, SolidKind, Stage};
use serde_json::Value;

struct Diff(&'static str, f64, usize, usize);
impl Diff {
    fn add(&mut self, a: f64, b: &Value) {
        let e = (a - b.as_f64().unwrap()).abs();
        self.2 += 1;
        if e != 0.0 {
            self.3 += 1;
        }
        self.1 = if e.is_nan() { f64::INFINITY } else { self.1.max(e) };
    }
    fn check(self, tol: f64) {
        println!("  {:<12} max diff {:.3e}, {} of {} differ", self.0, self.1, self.3, self.2);
        assert!(self.1 <= tol, "{}: {} > {}", self.0, self.1, tol);
    }
}
fn diff(name: &'static str) -> Diff {
    Diff(name, 0.0, 0, 0)
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn close(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
}
/// How many of the original's are not here; there must be few, and hardly any that are only here.
fn same<'a>(what: &str, own: impl Iterator<Item = (&'a str, Vec<f64>)>, want: impl Iterator<Item = (&'a str, Vec<f64>)>) -> usize {
    let (mut own, want): (Vec<_>, Vec<_>) = (own.collect(), want.collect());
    let mut lost = vec![];
    for w in &want {
        match own.iter().position(|o| o.0 == w.0 && close(&o.1, &w.1)) {
            Some(i) => drop(own.remove(i)),
            None => lost.push(w.0),
        }
    }
    println!("  {what:<12} {} of {} elsewhere or left out {lost:?}, {} moved here", lost.len(), want.len(), own.len());
    // Half of the rocks in the snow of the original lie wholly under the ground: those are not here.
    let most = if what == "rocks" { 0.6 } else { 0.05 };
    assert!((lost.len() as f64) < want.len() as f64 * most && own.len() <= lost.len(), "{what}: {} of {}, {}", lost.len(), want.len(), own.len());
    lost.len()
}

fn check(course: Course, reverse: bool) {
    let file = format!("tests/ref/stage_{}{}.json", course.id(), if reverse { "_rev" } else { "" });
    let r: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let s = Stage::build(course, reverse, true);
    println!("{file}");
    let int = |k: &str| r[k].as_u64().unwrap() as usize;
    assert_eq!((s.n, s.start_s, s.finish_s), (int("n"), int("startS"), int("finishS")));
    for (i, q) in s.splits.iter().enumerate() {
        assert_eq!(*q as u64, r["splits"][i].as_u64().unwrap());
    }
    for (f, q) in s.feats.iter().zip(r["feats"].as_array().unwrap()) {
        let t = match f.kind {
            FeatKind::Jump => "jump",
            FeatKind::Water => "water",
            FeatKind::Asphalt => "asphalt",
            FeatKind::Ice => "ice",
        };
        assert_eq!((f.i as u64, t), (q["i"].as_u64().unwrap(), q["t"].as_str().unwrap()));
    }
    let mut d = diff("road");
    for (a, b) in [&s.x, &s.y, &s.z, &s.tx, &s.tz, &s.k, &s.bank, &s.hw].iter().zip(r["road"].as_array().unwrap()) {
        for (v, w) in a.iter().zip(b.as_array().unwrap()) {
            d.add(*v as f64, w);
        }
    }
    d.check(1e-4);
    assert_eq!(s.notes.len(), r["notes"].as_array().unwrap().len());
    for (n, q) in s.notes.iter().zip(r["notes"].as_array().unwrap()) {
        assert_eq!(n.s, q[0].as_f64().unwrap());
        let t: Vec<&str> = q[2].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(n.tokens, t);
    }
    let list = |k: &str| r[k].as_array().unwrap().clone();
    // Nothing stands in anything else here, and nothing in the air: a few things of the original are elsewhere or
    // left out for that, and none is new.
    let props = same(
        "props",
        s.items.iter().map(|a| (a.name, vec![a.x, a.y, a.z, a.yaw, a.scale, a.stretch.is_some() as u8 as f64, a.tilt])),
        list("items").iter().map(|b| (b[0].as_str().unwrap(), vec![num(&b[1]), num(&b[2]), num(&b[3]), num(&b[4]), num(&b[5]), !b[6].is_null() as u8 as f64, num(&b[7])])),
    );
    let people = same(
        "people",
        s.people.iter().map(|a| ("", vec![a.x, a.y, a.z, a.yaw, a.variant as f64, a.phase, a.scale])),
        list("people").iter().map(|b| ("", (0..7).map(|k| num(&b[k])).collect())),
    );
    let rocks = same(
        "rocks",
        s.rocks.iter().map(|a| (a.name, vec![a.x, a.y, a.z, a.yaw, a.scale])),
        list("rocks").iter().map(|b| (b[0].as_str().unwrap(), (1..6).map(|k| num(&b[k])).collect())),
    );
    let gone = int("trees") - s.trees.kind.len();
    println!("  trees        {gone} of {} left out", int("trees"));
    assert!(gone < 200);
    // Without their heights: beside the road some stand lower.
    let flat = |l: &[f64]| l.chunks_exact(5).map(|t| ("", vec![t[0], t[2], t[3], t[4]])).collect::<Vec<_>>();
    let own: Vec<f64> = s.trees.data.iter().flatten().map(|v| *v as f64).collect();
    let near = |l: Vec<f64>| if l[0] == own[0] { flat(&own[..1500]) } else { flat(&own[own.len() - 1500..]) };
    for part in ["treeHead", "treeTail"] {
        let want: Vec<f64> = list(part).iter().map(num).collect();
        let here = near(want.clone());
        let lost = flat(&want).iter().filter(|w| !here.iter().any(|h| close(&h.1, &w.1))).count();
        assert!(lost < 3, "{part}: {lost}");
    }
    let changed = props + people + rocks + gone;
    // Rails are one beam here, sixteen pieces each; in the original only their four posts are solid.
    let rail = |c: &Solid| matches!(c.kind, SolidKind::Prop(i) if s.items[i].name == "guardrail");
    let rails = s.items.iter().filter(|i| i.name == "guardrail").count();
    assert_eq!(s.solids.iter().filter(|c| rail(c)).count(), rails * 16);
    assert!(s.solids.len().abs_diff(int("nsolids") + rails * 12) <= changed * 4);
    let mut d = diff("ground");
    let mut h = diff("solids");
    let (mut other, mut new) = (0, 0);
    for p in &list("probes") {
        let (x, z) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        let g = s.ground(x, z);
        for (k, v) in [g.h, g.nx, g.ny, g.nz, g.surf as f64, g.s, g.d].into_iter().enumerate() {
            d.add(v, &p[k + 2]);
        }
        let mut hits = vec![];
        s.solids_near(x, z, 4.0, |_, c| {
            if !rail(c) {
                hits.push([c.x, c.z, c.y, c.r, c.h, c.mass]);
            }
        });
        let want: Vec<&Value> = p[9].as_array().unwrap().iter().filter(|b| b[3] != 0.15 || b[4] != 0.76).collect();
        let there = |b: &&Value| hits.iter().any(|h| (h[0] - num(&b[0])).abs() + (h[1] - num(&b[1])).abs() < 1e-3);
        if hits.len() != want.len() || !want.iter().all(there) {
            other += 1;
            let old = |h: &&[f64; 6]| want.iter().any(|b| (h[0] - num(&b[0])).abs() + (h[1] - num(&b[1])).abs() < 1e-3);
            new += (!hits.iter().all(|h| old(&h))) as usize;
            continue;
        }
        for (a, b) in hits.iter().zip(want) {
            for k in 0..6 {
                h.add(a[k], &b[k]);
            }
        }
    }
    println!("  solids missing or other at {other} of {} places, new ones at {new}", list("probes").len());
    assert!(other < 60 + rocks * 4 && new < 30, "{other}, {new}");
    d.check(1e-4);
    h.check(1e-4);
}

#[test]
fn forest() {
    check(Course::of("forest"), false);
}
#[test]
fn forest_reverse() {
    check(Course::of("forest"), true);
}
#[test]
fn snow() {
    check(Course::of("snow"), false);
}
#[test]
fn snow_reverse() {
    check(Course::of("snow"), true);
}
