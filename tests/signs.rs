//! Light signs knocked over one after the other hardly mark the car, on any stage.
use flick::data::{car, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::{Input, Settings, Vehicle};

#[test]
fn one_after_another() {
    std::thread::scope(|t| {
        for road in ["braus", "forest", "snow"] {
            t.spawn(move || knock_over(road));
        }
    });
}
/// Tearing a steel post out costs a slow car much of its speed and a fast one little, and never throws it back.
#[test]
fn posts_hold() {
    for road in ["braus", "forest"] {
        let st = Stage::build(Course::named(road).unwrap(), true, true);
        let it = st.items.iter().find(|i| i.name.starts_with("chevron")).unwrap();
        for id in ["halden", "vesper", "tarn", "strale"] {
            let lost = [2.0, 4.0, 8.0, 15.0, 30.0].map(|speed| {
                st.stand();
                for (k, o) in st.solids.iter().enumerate() {
                    o.down.set(!it.solids.contains(&k));
                }
                let mut v = Vehicle::new(car(id), &st, Settings { damage: 1.0, ..Default::default() });
                v.set_tyre(&TYRES["tarSoft"]);
                v.fit_skin(&["lamp_pod"]);
                let near = st.project(it.x, it.z, None).0 as usize;
                let yaw = (st.tx[near] as f64).atan2(st.tz[near] as f64);
                let (dx, dz) = (yaw.sin(), yaw.cos());
                v.reset_at(&st, it.x - dx * 3.6, it.z - dz * 3.6, yaw);
                v.guide(v.pos, v.quat, [dx * speed, 0.0, dz * speed], [0.0; 3], 0, 1500.0);
                let mut lost = None;
                for _ in 0..240 {
                    v.step(&st, 1.0 / 120.0, Some(&Input::default()));
                    for e in v.events.drain(..) {
                        if let flick::vehicle::EventKind::Hit { solid: Some(_), launch: Some(_), dv, speed: s, .. } = e.kind {
                            lost = Some((s, dv));
                        }
                        st.knock(&e.kind);
                    }
                }
                let (s, dv) = lost.expect("it falls");
                assert!(dv <= s + 1e-9, "{id} thrown back");
                dv
            });
            println!("{road} {id}: lost {lost:.2?} m/s at 2, 4, 8, 15 and 30 m/s");
            assert!(lost[2] > 0.25 && lost[2] < 1.5 && lost[4] < 0.6 && lost[3] < lost[2], "{road} {id} {lost:?}");
        }
    }
}
fn knock_over(road: &str) {
    let st = Stage::build(Course::named(road).unwrap(), true, true);
    let signs: Vec<usize> = (0..st.items.len()).filter(|i| st.items[*i].name.starts_with("chevron")).take(6).collect();
    for id in ["halden", "vesper", "tarn", "strale"] {
        for turns in [[0.0, 0.0, 0.0], [0.0, 1.6, -1.6], [2.2, -0.7, 0.7]] {
            let mut v = Vehicle::new(car(id), &st, Settings { damage: 1.0, ..Default::default() });
            v.set_tyre(&TYRES["tarSoft"]);
            v.fit_skin(&["lamp_pod"]);
            let mut hits = 0;
            for (n, &i) in signs.iter().enumerate() {
                // Nothing else stands near.
                for (k, o) in st.solids.iter().enumerate() {
                    o.down.set(!st.items[i].solids.contains(&k));
                }
                // A different corner of the car each time.
                let (it, off, side) = (&st.items[i], [0.6, -0.6, 0.3][n % 3], turns[n % 3]);
                let near = st.project(it.x, it.z, None).0 as usize;
                let yaw = (st.tx[near] as f64).atan2(st.tz[near] as f64);
                let (dx, dz) = (yaw.sin(), yaw.cos());
                v.reset_at(&st, it.x - dx * 4.5 + dz * off, it.z - dz * 4.5 - dx * off, yaw + side);
                v.guide(v.pos, v.quat, [dx * 11.0, 0.0, dz * 11.0], [0.0; 3], 0, 1500.0);
                for _ in 0..80 {
                    v.step(&st, 1.0 / 120.0, Some(&Input::default()));
                    v.events.drain(..).for_each(|e| st.knock(&e.kind));
                }
                hits += st.items[i].down.get() as u32;
            }
            let k = v.damage().skin.as_ref().unwrap();
            let dent = k.x.iter().zip(&k.x0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            println!("{road} {id} turned {turns:?}: {hits} signs, dent {dent:.2} m");
            assert!(hits > 2 && dent < 0.15, "{road} {id} turned {turns:?}: {hits} signs, {dent} m");
        }
    }
}
