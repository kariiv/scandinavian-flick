//! The car with its engine behind the seats: it stays whole on the road, and in crashes it breaks at the right end.
use flick::ai::Driver;
use flick::data::{car, structure, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::{Input, Settings, Vehicle};

const D: f64 = 1.0 / 120.0;

fn loose(v: &Vehicle) -> Vec<&'static str> {
    let s = v.damage().skin.as_ref().unwrap();
    s.panels.iter().filter(|p| p.loose).map(|p| p.name).collect()
}
fn fresh(id: &str, st: &Stage) -> Vehicle {
    let mut v = Vehicle::new(car(id), st, Settings { damage: 1.0, ..Default::default() });
    v.set_tyre(&TYRES["gravelMedium"]);
    v.fit_skin(&["lamp_pod"]);
    v
}

#[test]
fn whole_on_the_road() {
    std::thread::scope(|sc| {
        for road in ["forest", "ouninpohja", "nouni"] {
            sc.spawn(move || {
                let st = Stage::build(Course::named(road).unwrap(), false, true);
                let mut v = fresh("strale", &st);
                let mut ai = Driver::new(&st, v.car, 0.9, Some(&TYRES["gravelMedium"]));
                v.reset(&st, st.start_s as f64, 0.0);
                for _ in 0..120 * 120 {
                    let i = ai.control(&st, &v, D);
                    v.step(&st, D, Some(&i));
                    v.events.clear();
                }
                println!("{road}: {:.0} km/h, off: {:?}", v.speed * 3.6, loose(&v));
                assert!(loose(&v).is_empty() && v.drives(), "{road}: {:?}", loose(&v));
            });
        }
    });
}

/// Off the road into whatever stands there, nose or tail first: harm to engine and radiator, summed over many places.
fn crashes(id: &str, back: bool) -> [f64; 3] {
    let st = Stage::build(Course::of("forest"), false, true);
    let mut sum = [0.0; 3];
    for k in 0..24 {
        let mut v = fresh(id, &st);
        v.reset(&st, 600.0 + 330.0 * k as f64, 0.0);
        let side = if k % 2 == 0 { 0.6 } else { -0.6 };
        let yaw = {
            let s = (600.0 + 330.0 * k as f64) as usize;
            (st.tx[s] as f64).atan2(st.tz[s] as f64) + side
        };
        let face = if back { yaw + std::f64::consts::PI } else { yaw };
        v.reset_at(&st, v.pos[0], v.pos[2], face);
        let q = v.quat;
        v.guide(v.pos, q, [yaw.sin() * 24.0, 0.0, yaw.cos() * 24.0], [0.0; 3], 0, 1500.0);
        for _ in 0..360 {
            v.step(&st, D, Some(&Input::default()));
            v.events.clear();
        }
        let d = v.damage();
        assert!(v.pos.iter().all(|p| p.is_finite()));
        sum[0] += d.faults.totals.engine + d.faults.totals.gearbox;
        sum[1] += d.frame.zone_crush[0];
        sum[2] += d.frame.zone_crush[1];
    }
    println!("{id} {}: engine and gearbox {:.2}, crushed in front {:.2} m, behind {:.2} m", if back { "tail first" } else { "nose first" }, sum[0], sum[1], sum[2]);
    sum
}

#[test]
fn breaks_where_things_are() {
    let [a, b, c, d] = std::thread::scope(|s| {
        let all = [("strale", false), ("strale", true), ("tarn", false), ("tarn", true)].map(|(i, b)| s.spawn(move || crashes(i, b)));
        all.map(|t| t.join().unwrap())
    });
    assert!(a[1] > a[2] && b[2] > b[1], "crushed at the wrong end");
    // The Tarn's engine suffers nose first, this one's tail first.
    assert!(b[0] > a[0] && c[0] > d[0], "{a:?} {b:?} {c:?} {d:?}");
}

#[test]
fn things_are_where_they_should_be() {
    let p = &structure("strale").parts;
    let z = |n: &str| (p[n].bounds.min[2] + p[n].bounds.max[2]) / 2.0;
    assert!(z("engine") < -0.5 && z("gearbox") < z("engine") && z("fuel_cell") > 0.8 && z("radiator") > 1.4);
    assert!(!p.contains_key("driveshaft") && p.contains_key("wing_R"));
    assert!(car("strale").cg.z < -0.1);
}
