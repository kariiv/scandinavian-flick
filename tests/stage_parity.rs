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
    let mut d = diff("props");
    for (a, b) in s.items.iter().zip(&list("items")) {
        assert_eq!(a.name, b[0].as_str().unwrap());
        for (k, v) in [a.x, a.y, a.z, a.yaw, a.scale].into_iter().enumerate() {
            d.add(v, &b[k + 1]);
        }
        assert_eq!(a.stretch.is_some(), !b[6].is_null(), "{}", a.name);
        d.add(a.tilt, &b[7]);
    }
    assert_eq!(s.items.len(), list("items").len());
    d.check(1e-4);
    let mut d = diff("people");
    assert_eq!(s.people.len(), list("people").len());
    for (a, b) in s.people.iter().zip(&list("people")) {
        for (k, v) in [a.x, a.y, a.z, a.yaw, a.variant as f64, a.phase, a.scale].into_iter().enumerate() {
            d.add(v, &b[k]);
        }
    }
    d.check(1e-4);
    let mut d = diff("rocks");
    assert_eq!(s.rocks.len(), list("rocks").len());
    for (a, b) in s.rocks.iter().zip(&list("rocks")) {
        assert_eq!(a.name, b[0].as_str().unwrap());
        for (k, v) in [a.x, a.y, a.z, a.yaw, a.scale].into_iter().enumerate() {
            d.add(v, &b[k + 1]);
        }
    }
    d.check(1e-4);
    assert_eq!(s.trees.kind.len(), int("trees"));
    let flat: Vec<f32> = s.trees.data.iter().flatten().copied().collect();
    let mut d = diff("trees");
    for (a, b) in flat.iter().zip(&list("treeHead")) {
        d.add(*a as f64, b);
    }
    for (a, b) in flat[flat.len() - 500..].iter().zip(&list("treeTail")) {
        d.add(*a as f64, b);
    }
    d.check(1e-4);
    let mut d = diff("tree sum");
    d.add(flat.iter().map(|v| *v as f64).sum(), &r["treeSum"]);
    d.check(1.0);
    // Rails are one beam here, sixteen pieces each; in the original only their four posts are solid.
    let rail = |c: &Solid| matches!(c.kind, SolidKind::Prop(i) if s.items[i].name == "guardrail");
    let rails = s.items.iter().filter(|i| i.name == "guardrail").count();
    assert_eq!(s.solids.iter().filter(|c| rail(c)).count(), rails * 16);
    assert_eq!(s.solids.len(), int("nsolids") + rails * 12);
    let mut d = diff("ground");
    let mut h = diff("solids");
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
        assert_eq!(hits.len(), want.len());
        for (a, b) in hits.iter().zip(want) {
            for k in 0..6 {
                h.add(a[k], &b[k]);
            }
        }
    }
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
