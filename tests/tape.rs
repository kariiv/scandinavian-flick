//! A replay must be the same drive again, also after jumping about in it.
use flick::ai::Driver;
use flick::clip::{Clip, Start};
use flick::livery::Look;
use flick::store::Plan;
use flick::data::{car, TYRES};
use flick::stage::{Course, Stage};
use flick::tape::{Player, Tape, Track, STEP};
use flick::vehicle::{Input, Settings, Vehicle};
use std::time::Instant;

/// All that can be seen of a car, to the last bit.
fn print(v: &Vehicle) -> Vec<u64> {
    let d = v.damage();
    let mut o: Vec<u64> = v.pos.iter().chain(&v.quat).chain(&v.vel).chain(&v.angvel).map(|x| x.to_bits()).collect();
    o.extend(v.wheels.iter().flat_map(|w| [w.spin, w.steer, w.comp, w.omega]).map(f64::to_bits));
    o.extend(d.faults.h.iter().map(|x| x.to_bits()));
    if let Some(s) = &d.skin {
        o.extend(s.x.iter().map(|x| x.to_bits() as u64));
    }
    if let Some(p) = &d.parts {
        o.extend(p.t.iter().flatten().map(|x| x.to_bits() as u64));
    }
    o
}

fn drive(course: Course, id: &str, tyre: &str) {
    let stage = Stage::build(course, false, true);
    let c = car(id);
    let light = if course == Course::of("snow") { "clear" } else { "evening" };
    let plan = Plan { stage: if course == Course::of("snow") { "snow" } else { "forest" }.into(), light: light.into(), car: id.into(), tyre: tyre.into(), ..Plan::default() };
    let settings = Settings { damage: 1.0, ..Settings::default() };
    let start = Start { plan, settings, s: 60.0, wreck: None, fixed: vec![], tune: Default::default() };
    let mut v = start.car(&stage);
    let mut ai = Driver::new(&stage, c, 0.9, Some(&TYRES[tyre]));
    v.hold = true;
    let (mut tape, mut s) = (Tape::default(), 60.0);
    (tape.go, tape.start) = (Some(0), Some(start));
    let (mut seen, mut track) = (vec![], Track::default());
    let mut noise = 1u32;
    const N: usize = 120 * 75;
    for n in 0..N {
        // Driven, then let go, then put back on the road and driven on with other settings.
        let i = match n {
            0..4800 | 5760.. => ai.control(&stage, &v, STEP),
            _ => Input { throttle: 1.0, steer: 0.3, ..Input::default() },
        };
        if n == 120 {
            v.hold = false;
        }
        if n == 5760 {
            v.settings.abs = 0.0;
            v.reset(&stage, s, 0.0);
            ai.reset();
            tape.reset(s);
        }
        tape.before(&v, &i, false, s);
        v.step(&stage, STEP, Some(&i));
        for e in std::mem::take(&mut v.events) {
            stage.knock(&e.kind);
            tape.event(&e);
        }
        s = stage.project(v.pos[0], v.pos[2], Some(s)).0;
        track.add(n as f64 * STEP, &v);
        // Pictures come at any time and must not matter.
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        if noise >> 30 == 0 {
            v.dress((noise >> 8 & 255) as f64 / 255.0);
        }
        if n % 600 == 599 {
            v.dress(1.0);
            seen.push(print(&v));
        }
    }
    let at = Instant::now();
    let copy = v.clone();
    let copying = at.elapsed().as_secs_f64() * 1e3;
    drop(copy);
    let fallen = stage.solids.iter().filter(|s| s.down.get()).count();
    let at = Instant::now();
    let mut p = Player::new(&tape, &stage).unwrap();
    p.back(&tape, &stage, 0);
    for (k, want) in seen.iter().enumerate() {
        while p.at < (k + 1) * 600 {
            p.step(&tape, &stage, |_, _| {}).unwrap();
        }
        p.v.dress(1.0);
        assert!(print(&p.v) == *want, "{id}: another drive after {} s", (k + 1) * 5);
    }
    let whole = at.elapsed().as_secs_f64();
    assert!(p.step(&tape, &stage, |_, _| {}).is_none());
    let mut worst: f64 = 0.0;
    for k in [3usize, 12, 0, 8, 14, 10] {
        let at = Instant::now();
        p.back(&tape, &stage, (k + 1) * 600);
        worst = worst.max(at.elapsed().as_secs_f64());
        p.v.dress(1.0);
        assert!(print(&p.v) == seen[k], "{id}: another drive after going to {} s", (k + 1) * 5);
    }
    // At the step at which the car is put back on the road there is also a copy of it.
    p.back(&tape, &stage, 5760);
    while p.at < 6600 {
        p.step(&tape, &stage, |_, _| {});
    }
    p.v.dress(1.0);
    assert!(print(&p.v) == seen[10], "{id}: another drive after being put back");
    p.back(&tape, &stage, N);
    assert_eq!(fallen, stage.solids.iter().filter(|s| s.down.get()).count());
    println!("{id}: {fallen} down, {} hits, copy {copying:.2} ms, played in {whole:.2} s, a jump takes at most {:.0} ms", tape.hits.len(), worst * 1e3);

    // From a file it is the same drive again, to the last bit.
    let clip = Clip::of(&tape, &Look { car: id.into(), livery: String::new(), number: 27 }).unwrap();
    let bytes = clip.bytes();
    let at = Instant::now();
    let (again, off) = Clip::read(&bytes).unwrap().drive(&stage, |_, _, _| {});
    println!("{id}: a file of {} kB, opened in {:.2} s", bytes.len() / 1000, at.elapsed().as_secs_f64());
    assert_eq!((off, again.len()), (None, N));
    let mut q = Player::new(&again, &stage).unwrap();
    for k in [14usize, 3, 10] {
        q.back(&again, &stage, (k + 1) * 600);
        q.v.dress(1.0);
        assert!(print(&q.v) == seen[k], "{id}: another drive from the file after {} s", (k + 1) * 5);
    }
    // Damaged files are refused.
    for n in [0, 7, 11, 500, bytes.len() / 2, bytes.len() - 1] {
        assert!(Clip::read(&bytes[..n]).is_none(), "{n}");
    }
    let dir = std::env::temp_dir().join(format!("flick-clip-{id}-{}", std::process::id()));
    let path = clip.save(&dir).unwrap();
    let list = Clip::list(&dir, 9);
    assert_eq!((list.len(), &list[0].0, list[0].1.look()), (1, &path, clip.look()));
    std::fs::remove_dir_all(&dir).unwrap();

    // The ghost is close to where the car was, and survives being kept.
    let kept = Track::read(&track.bytes()).unwrap();
    assert_eq!(kept, track);
    assert!(Track::read(&track.bytes()[..100]).is_none());
    p.back(&tape, &stage, 3000);
    let g = kept.at(2999.0 * STEP, c.wheel.radius).unwrap();
    let off = (0..3).map(|k| (g.pos[k] - p.v.pos[k]).powi(2)).sum::<f64>().sqrt();
    assert!(off < 0.05, "ghost {off} m off");
}

#[test]
fn same_again() {
    std::thread::scope(|s| {
        s.spawn(|| drive(Course::of("forest"), "halden", "gravelMedium"));
        s.spawn(|| drive(Course::of("snow"), "vesper", "snowStud"));
        s.spawn(|| drive(Course::of("snow"), "tarn", "snowStud"));
    });
}
