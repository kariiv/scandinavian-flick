//! What the ground of the stages is mixed from.
use flick::stage::{roads::ROADS, soil, surf, Course, Kind, Stage};

#[test]
fn shares() {
    std::thread::scope(|sc| {
        for r in ROADS.iter().copied() {
            sc.spawn(move || {
                let t = std::time::Instant::now();
                let st = Stage::build(Course::Real(r), false, false);
                let back = Stage::build(Course::Real(r), true, false);
                let _ = t;
                let (mut on, mut land, mut n) = ([0.0f64; 5], [0.0f64; 5], 0.0);
                let (mut low, mut high) = (9.0f64, 0.0f64);
                let mut most = [(0.0f32, 0usize); 5];
                for i in (st.start_s..st.finish_s).step_by(4) {
                    let at = |d: f64| (st.x[i] as f64 - st.tz[i] as f64 * d, st.z[i] as f64 + st.tx[i] as f64 * d);
                    for d in [-2.6, -0.8, 0.0, 0.8, 2.6, 12.0] {
                        let (x, z) = at(d);
                        let g = st.ground(x, z);
                        let sum: f32 = g.mix.iter().sum();
                        assert!(g.mix.iter().all(|v| (0.0..=1.0).contains(v)) && sum < 1.001, "{:?}", g.mix);
                        assert!(!matches!(g.surf, surf::WATER | surf::ICE) || soil::pure(&g.mix));
                        // The same road the other way round.
                        let b = back.ground(x, z);
                        if d.abs() < 1.0 && b.surf == g.surf {
                            for k in 0..5 {
                                assert!((b.mix[k] - g.mix[k]).abs() < 0.12, "{} at {i}, {d}: {:?} and {:?}", r.id, g.mix, b.mix);
                            }
                        }
                        if d < 9.0 {
                            (0..5).filter(|k| g.mix[*k] > most[*k].0).collect::<Vec<_>>().into_iter().for_each(|k| most[k] = (g.mix[k], i - st.start_s));
                        }
                        let to = if d > 9.0 { &mut land } else { &mut on };
                        (0..5).for_each(|k| to[k] += g.mix[k] as f64 / if d > 9.0 { 1.0 } else { 5.0 });
                        if d.abs() == 0.8 {
                            let mu = soil::grip(&g.mix, flick::stage::SURFACES[g.surf as usize].mu, None);
                            (low, high) = (low.min(mu), high.max(mu));
                        }
                    }
                    n += 1.0;
                }
                let p = |v: [f64; 5]| v.map(|v| (v / n * 100.0).round() as i32);
                println!("{:<11} sand, mud, clay, turf, stones: road {:?} %, land {:?} %; grip in the tracks {low:.2} to {high:.2}; most at {:?}", r.id, p(on), p(land), most.map(|m| m.1));
                assert!(on.iter().sum::<f64>() / n > 0.01, "{}", r.id);
                assert!(on[3] == 0.0 || r.kind == Kind::Gravel);
            });
        }
    });
    // The invented stages stay as they were.
    for c in [Course::Forest, Course::Snow] {
        let st = Stage::build(c, false, false);
        assert!(st.soil.map.is_empty());
        for i in (0..st.n).step_by(10) {
            assert!(soil::pure(&st.ground(st.x[i] as f64 + 1.0, st.z[i] as f64).mix));
        }
    }
}

#[test]
fn mixing() {
    let grip = [1.0; 8];
    let f = |m: soil::Mix| soil::feel(&m, 0, &grip, 0.84, 0.01, 0.12);
    // Nothing mixed in changes nothing; half and half lies in the middle.
    assert_eq!(f([0.0; 5]).mu, 0.84);
    let (sand, half) = (f([1.0, 0.0, 0.0, 0.0, 0.0]), f([0.5, 0.0, 0.0, 0.0, 0.0]));
    assert!((half.mu - (sand.mu + 0.84) / 2.0).abs() < 1e-9 && (half.model.py - (sand.model.py + f([0.0; 5]).model.py) / 2.0).abs() < 1e-9);
    // Three at once.
    let three = f([0.2, 0.3, 0.0, 0.1, 0.0]).mu;
    assert!(three < 0.84 && three > 0.5, "{three}");
}
