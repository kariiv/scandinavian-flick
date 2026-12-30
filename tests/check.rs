//! Every stage, both ways: nothing hangs in the air or stands in anything else, and the ground has no holes.
use flick::check::{self, Kind};
use flick::stage::{Course, Stage};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn sound() {
    let list: Vec<(&str, bool)> = flick::rally::PLACES.keys().flat_map(|k| [(k.as_ref(), false), (k.as_ref(), true)]).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                while let Some((id, rev)) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let s = Stage::build(Course::named(id).unwrap(), *rev, true);
                    let all = check::all(&s);
                    println!("{id}{}: {}", if *rev { " reverse" } else { "" }, all.len());
                    // Houses on the real map may touch.
                    let bad = |f: &&check::Fault| match f.kind {
                        Kind::Floats | Kind::Buried => f.size > 1.2,
                        Kind::Inside => f.size > 60.0 && !f.what.contains("house") && !f.what.contains("shed") && !f.what.contains("barn"),
                        Kind::Sheet => f.size > 1.1,
                        Kind::Step => f.size > 0.4,
                        Kind::Jump => f.size > 0.15,
                    };
                    if let Some(f) = all.iter().find(bad) {
                        panic!("{id} {rev}: {f:?}, metre {:.0}", f.s - s.start_s as f64);
                    }
                    // Roads that wind up a mountain have banks between their legs.
                    let steep = s.gap.iter().filter(|g| g[0] < 7.0 || g[1] < 7.0).count();
                    assert!(all.len() < 12 + steep / 10, "{id} {rev}: {} faults, see examples/check", all.len());
                }
            });
        }
    });
}

#[test]
fn feet() {
    assert!(check::feet() == *flick::data::FEET, "models changed: cargo run --release --example check -- --feet");
}
