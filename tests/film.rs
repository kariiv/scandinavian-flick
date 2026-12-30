//! The cameras of a replay: they stand where they can, see the car, and never go into the ground.
use flick::ai::Driver;
use flick::data::{car, TYRES};
use flick::film::{Eye, Film, Fly, Free, Set};
use flick::reel::Reel;
use flick::stage::{Course, Stage};
use flick::tape::{Tape, STEP};
use flick::vehicle::Vehicle;
use std::time::Instant;

const N: usize = 120 * 60;

fn watch(course: Course, reverse: bool, tyre: &str) {
    let stage = Stage::build(course, reverse, true);
    let c = car("halden");
    let mut v = Vehicle::new(c, &stage, Default::default());
    v.fit_skin(&[]);
    v.set_tyre(&TYRES[tyre]);
    let mut ai = Driver::new(&stage, c, 0.9, Some(&TYRES[tyre]));
    let mut s = stage.start_s as f64;
    v.reset(&stage, s, 0.0);
    let mut tape = Tape::default();
    tape.go = Some(0);
    for _ in 0..N {
        let i = ai.control(&stage, &v, STEP);
        tape.before(&v, &i, false, s);
        v.step(&stage, STEP, Some(&i));
        for e in std::mem::take(&mut v.events) {
            stage.knock(&e.kind);
            tape.event(&e);
        }
        s = stage.project(v.pos[0], v.pos[2], Some(s)).0;
    }
    let t = Instant::now();
    let set = Set::new(&stage);
    let took = t.elapsed().as_secs_f64();
    let posts = &set.posts.clone();
    assert!(posts.len() > 40, "{} cameras", posts.len());
    for (a, b) in posts.iter().zip(&posts[1..]) {
        assert!(a.to > a.from && a.to == b.from, "a gap in the road: {a:?} {b:?}");
    }
    for p in posts {
        assert!(p.at[1] > stage.ground(p.at[0], p.at[2]).h + 0.8, "in the ground: {p:?}");
        let (s, d) = stage.project(p.at[0], p.at[2], None);
        assert!(d.abs() > stage.hw[s as usize] as f64 + 1.0, "on the road: {p:?}");
    }
    let cuts = set.direct(&stage, &tape);
    assert!(cuts.len() > 5 && cuts[0].from == 0.0 && (cuts.last().unwrap().to - tape.seconds()).abs() < 0.3);
    for (a, b) in cuts.iter().zip(&cuts[1..]) {
        assert!(a.to == b.from && a.to > a.from, "{a:?} {b:?}");
    }
    let kinds: std::collections::BTreeSet<_> = cuts.iter().map(|c| c.eye.name()).collect();
    assert!(kinds.len() >= 3, "always the same: {kinds:?}");

    let mut reel = Reel::new(&tape, &stage, Film::new(set)).unwrap();
    let mut last = Free::default().view();
    for eye in &Eye::ALL[..10] {
        reel.choose(*eye);
        reel.seek(0.0);
        reel.playing = true;
        let (mut n, mut seen, mut worst) = (0, 0, 0.0f64);
        while reel.playing && n < 60 * 70 {
            let t = Instant::now();
            let f = reel.frame(&tape, &stage, None, None, &Fly::default(), &last, 1.0 / 30.0);
            if n > 0 {
                worst = worst.max(t.elapsed().as_secs_f64());
            }
            let mut pose = f.pose;
            last = f.view;
            let p = last.pos;
            assert!(p.is_finite() && last.axes.is_finite() && last.fov > 0.05 && last.fov < 1.6, "{eye:?} {last:?}");
            let g = stage.ground(p.x as f64, p.z as f64).h;
            assert!(p.y as f64 > g - 0.05 || last.inside, "{eye:?} at {:.1} s: {} under the ground", reel.time(), g - p.y as f64);
            let to = glam::Vec3::from(reel.player.v.pos.map(|x| x as f32)) + glam::Vec3::Y * 0.5 - p;
            let l = last.axes.transpose() * to;
            let k = (last.fov / 2.0).tan();
            seen += (l.z > 0.0 && l.y.abs() < l.z * k && l.x.abs() < l.z * k * 16.0 / 9.0) as u32;
            n += 1;
            pose.swap(&mut reel.player.v);
        }
        assert_eq!(reel.time().round(), 60.0, "{eye:?} stopped early");
        let part = seen as f64 / n as f64;
        println!("{} {eye:?}: car in the picture {:.1} %, slowest picture {:.1} ms", stage.name, part * 100.0, worst * 1e3);
        if [Eye::Trackside, Eye::Helicopter, Eye::Drone, Eye::Lead, Eye::Chase].contains(eye) {
            assert!(part > 0.97, "{eye:?} loses the car: {part}");
        }
    }
    println!("{}: {} cameras in {took:.2} s, {} cuts: {kinds:?}", stage.name, posts.len(), cuts.len());

    // The flying camera stays above the ground however it is pushed.
    let mut f = Free::at(&last);
    for i in 0..600 {
        let h = Fly { ahead: 1.0, up: -1.0, yaw: 0.01, pitch: if i < 60 { -0.01 } else { 0.0 }, speed: 34.0, ..Fly::default() };
        f.fly(&stage, &h, 1.0 / 60.0);
        assert!(f.p[1] >= stage.ground(f.p[0], f.p[2]).h - 0.01);
    }
}

#[test]
fn cameras() {
    std::thread::scope(|s| {
        s.spawn(|| watch(Course::of("forest"), false, "gravelMedium"));
        s.spawn(|| watch(Course::of("snow"), false, "snowStud"));
        s.spawn(|| watch(Course::of("snow"), true, "snowStud"));
    });
}
