//! How asphalt tyres hold the road when keys are pressed all the way.
use flick::ai::Driver;
use flick::data::{car, CARS, TYRES};
use flick::map::ground;
use flick::rally::PLACES;
use flick::stage::{Course, Stage};
use flick::vehicle::{Input, Vehicle};

const STEP: f64 = 1.0 / 120.0;

fn braus() -> Stage {
    Stage::build(Course::named("braus").unwrap(), true, true)
}
/// The car rolling at `from` km/h at metre `at`, its wheels turning with it.
fn rolling(st: &Stage, id: &str, tyre: &str, at: usize, from: f64) -> Vehicle {
    let mut v = Vehicle::new(car(id), st, Default::default());
    (v.settings.steer_assist, v.settings.stability, v.settings.damage) = (0.5, 0.0, 0.0);
    v.set_tyre(&TYRES[tyre]);
    let w = from / 3.6;
    v.reset(st, at as f64 - w * 0.6, 0.0);
    for _ in 0..72 {
        v.vel = [st.tx[at] as f64 * w, v.vel[1], st.tz[at] as f64 * w];
        v.step(st, STEP, Some(&Input::default()));
    }
    v
}
/// The straightest 70 m without ice.
fn dry(st: &Stage) -> usize {
    let bend = |i: usize| st.k[i..i + 70].iter().map(|k| k.abs()).fold(0.0, f32::max);
    (st.start_s + 100..st.finish_s - 200).filter(|i| st.ice[*i..*i + 70].iter().all(|v| *v == 0.0)).min_by(|a, b| bend(*a).total_cmp(&bend(*b))).unwrap()
}

/// A key held in a bend does not push the front wheels along the road, and it turns.
#[test]
fn key_held() {
    let st = braus();
    for tyre in ["tarSoft", "tarHard"] {
        let mut v = rolling(&st, "halden", tyre, dry(&st), 80.0);
        for _ in 0..108 {
            v.step(&st, STEP, Some(&Input { steer: 1.0, throttle: 0.3, ..Default::default() }));
        }
        assert!(v.wheels[0].slide < 5.5, "{tyre}: {}", v.wheels[0].slide);
        assert!(v.wheels[2].slip_angle.abs() < 0.14, "{tyre}: the back stays behind");
    }
}

/// With ABS the wheels keep rolling: the computer gets up to speed and then only brakes, again and again.
#[test]
fn abs() {
    let st = braus();
    for c in CARS.iter().copied() {
        let tyre = &TYRES["tarHard"];
        let mut v = Vehicle::new(c, &st, Default::default());
        v.settings.damage = 0.0;
        v.set_tyre(tyre);
        let mut ai = Driver::new(&st, c, 0.8, Some(tyre));
        let mut s = st.start_s as f64;
        v.reset(&st, s, 0.0);
        let (mut left, mut wait, mut stops, mut all, mut slid) = (0, 600, 0, 0, 0);
        for _ in 0..120 * 150 {
            let i = (s as usize).min(st.n - 80);
            wait -= 1;
            if left == 0 && wait < 0 && v.speed > 18.0 && st.k[i..i + 30].iter().all(|k| k.abs() < 0.006) && st.ice[i..i + 30].iter().all(|v| *v == 0.0) {
                (left, wait, stops) = (72, 600, stops + 1);
            }
            let mut input = ai.control(&st, &v, STEP);
            if left > 0 {
                (input.brake, input.throttle) = (1.0, 0.0);
                left -= 1;
                let down = v.wheels.iter().filter(|w| w.load > 800.0 && w.surf == 6);
                all += 1;
                slid += down.filter(|w| w.slip_ratio < -0.3).count().min(1);
            }
            v.step(&st, STEP, Some(&input));
            v.events.clear();
            s = st.project(v.pos[0], v.pos[2], Some(s)).0;
        }
        println!("{}: {stops} stops, a wheel locks in {slid} of {all} steps", c.id);
        assert!(stops > 3 && slid * 20 < all, "{}: {stops} stops, a wheel locks in {slid} of {all} steps", c.id);
    }
}

/// On ice the brakes are stronger than the idling engine.
#[test]
fn ice() {
    let st = braus();
    let at = st.ice.iter().position(|v| *v > 0.9).unwrap();
    for c in CARS.iter().copied() {
        for tyre in ["tarSoft", "tarHard"] {
            let mut v = rolling(&st, &c.id, tyre, at, 40.0);
            let (p, mut t) = (v.pos, 0.0);
            while v.speed > 1.0 && t < 20.0 {
                v.step(&st, STEP, Some(&Input { brake: 1.0, ..Default::default() }));
                t += STEP;
            }
            let way = ((v.pos[0] - p[0]).powi(2) + (v.pos[2] - p[2]).powi(2)).sqrt();
            println!("{} {tyre}: {way:.0} m to stop on ice from 40 km/h", c.id);
            assert!(way < 40.0, "{} {tyre}: {way:.0} m", c.id);
        }
    }
}

/// The handbrake throws the car sideways with either gearbox.
#[test]
fn handbrake() {
    let st = braus();
    for auto in [true, false] {
        let mut v = rolling(&st, "halden", "tarSoft", dry(&st), 60.0);
        v.settings.auto_gear = auto;
        let mut most = 0.0f64;
        for _ in 0..120 {
            v.step(&st, STEP, Some(&Input { steer: 1.0, handbrake: 1.0, ..Default::default() }));
            most = most.max(v.wheels[2].slip_angle.abs().to_degrees());
        }
        println!("handbrake, automatic {auto}: {most:.0} degrees");
        assert!(most > 25.0, "automatic {auto}: {most:.0} degrees");
    }
}

/// The kinds of road on the map make 100 percent on every stage.
#[test]
fn percent() {
    for id in PLACES.keys() {
        let g = ground(&Stage::build(Course::named(id).unwrap(), false, false));
        println!("{id}: {g:?}");
        assert!(g.iter().map(|v| v.1).sum::<u32>() == 100 && g.iter().all(|v| v.1 > 0), "{id}: {g:?}");
    }
}
