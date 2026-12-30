//! The car must not shake in the picture when pictures and physics steps do not coincide.
use flick::ai::Driver;
use flick::camera::{Camera, Mode};
use flick::data::{car, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::pose::Trail;
use flick::vehicle::{Settings, Vehicle};
use glam::Vec3;

const STEP: f64 = 1.0 / 120.0;

/// Drives a straight climb and returns how unevenly the car moves in the picture, in
/// millimetres (sideways, up, in depth), and the speed.
fn shake(mode: Mode, rate: f64, blend: bool) -> ([f64; 3], f64) {
    let st = Stage::build(Course::of("forest"), true, false);
    let c = car("halden");
    let tyre = &TYRES["gravelMedium"];
    let mut v = Vehicle::new(c, &st, Settings { damage: 0.0, ..Settings::default() });
    v.set_tyre(tyre);
    v.reset(&st, 3000.0, 0.0);
    let mut ai = Driver::new(&st, c, 1.0, Some(tyre));
    let mut cam = Camera::new(mode);
    let mut trail = Trail::default();
    trail.snap(&v);
    let (mut left, mut s, mut n, mut top) = (0.0, 3000.0, 0u32, 0.0);
    let mut seen: Vec<Vec3> = vec![];
    while s < 3540.0 {
        let dt = 1.0 / rate;
        left += dt;
        while left >= STEP - 1e-9 {
            left -= STEP;
            let i = ai.control(&st, &v, STEP);
            v.step(&st, STEP, Some(&i));
            v.events.clear();
            trail.take(&v);
        }
        s = st.project(v.pos[0], v.pos[2], Some(s)).0;
        let mut pose = trail.blend(if blend { left / STEP } else { 1.0 });
        pose.swap(&mut v);
        let view = cam.update(&st, &v, dt);
        let at = Vec3::from(v.pos.map(|x| x as f32)) - view.pos;
        pose.swap(&mut v);
        if s > 3380.0 {
            seen.push(view.axes.transpose() * at);
            top = v.speed;
        }
        n += 1;
        assert!(n < 20000, "stuck at {s}");
    }
    // The part of the movement that changes direction from picture to picture.
    let jerk = |k: usize| {
        let j = seen.windows(3).map(|w| ((w[2][k] - 2.0 * w[1][k] + w[0][k]) as f64).powi(2)).sum::<f64>();
        (j / (seen.len() - 2) as f64).sqrt() * 1000.0
    };
    ([jerk(0), jerk(1), jerk(2)], top)
}

#[test]
fn steady_picture() {
    for mode in [Mode::Chase, Mode::Far] {
        let (even, _) = shake(mode, 120.0, true);
        for rate in [60.0, 83.0, 97.0, 144.0] {
            let (old, _) = shake(mode, rate, false);
            let (new, v) = shake(mode, rate, true);
            println!("{} at {rate}: {old:.1?} -> {new:.1?} mm; in step {even:.1?}; {:.0} km/h", mode as u8, v * 3.6);
            let slack = 3.0 * (120.0f64 / rate).powi(2).max(1.0);
            for k in 0..3 {
                assert!(new[k] < even[k] * slack + 1.0, "axis {k} at {rate}: {} mm", new[k]);
            }
        }
    }
}

/// Bent metal must be drawn between the last two steps, as the car is, or it trembles in a crash.
#[test]
fn steady_metal() {
    let st = Stage::build(Course::of("snow"), false, true);
    let mut v = Vehicle::new(car("halden"), &st, Settings { damage: 1.0, ..Settings::default() });
    v.fit_skin(&["lamp_pod"]);
    v.set_tyre(&TYRES["gravelMedium"]);
    v.reset(&st, 1500.0, 0.0);
    let (q, a) = (v.quat, 28.0);
    v.vel = [
        2.0 * (q[0] * q[2] + q[3] * q[1]) * a,
        2.0 * (q[1] * q[2] - q[3] * q[0]) * a,
        (1.0 - 2.0 * (q[0] * q[0] + q[1] * q[1])) * a,
    ];
    let metal = |v: &Vehicle| v.damage().skin.as_ref().unwrap().x.clone();
    let mut most = 0.0f32;
    for t in 0..400 {
        let old = metal(&v);
        let input = flick::vehicle::Input { steer: if t > 60 { 0.5 } else { 0.0 }, throttle: 1.0, analog: true, ..Default::default() };
        v.step(&st, STEP, Some(&input));
        v.events.clear();
        let new = metal(&v);
        for part in [0.0, 0.3, 1.0] {
            v.dress(part);
            let s = v.damage().skin.as_ref().unwrap();
            for n in 0..s.n {
                for (k, x) in s.shown(n).into_iter().enumerate() {
                    let (a, b) = (old[n * 3 + k], new[n * 3 + k]);
                    assert!((x - (a + (b - a) * part as f32)).abs() < 1e-5, "node {n} in step {t}");
                    most = most.max((b - a).abs());
                }
            }
        }
    }
    assert!(most > 0.05, "nothing bent: {most}");
    v.repair();
    v.dress(0.0);
    let s = v.damage().skin.as_ref().unwrap();
    assert!((0..s.n).all(|n| s.shown(n)[..] == s.x[n * 3..n * 3 + 3]));
}
