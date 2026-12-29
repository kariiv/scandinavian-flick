//! Hard asphalt tyres as they were and as they are: `cargo run --release --example asphalt`
//! The computer drives with keys (all left, nothing, all right), then come braking and ice.
use flick::ai::Driver;
use flick::data::{car, TyreSet, TYRES};
use flick::stage::{Course, Stage};
use flick::vehicle::{Input, Vehicle};

const STEP: f64 = 1.0 / 120.0;

fn keys(st: &Stage, tyre: &TyreSet, pace: &TyreSet, skill: f64) -> String {
    let c = car("halden");
    let mut v = Vehicle::new(c, st, Default::default());
    (v.settings.steer_assist, v.settings.stability, v.settings.damage) = (0.5, 0.0, 0.0);
    v.set_tyre(tyre);
    let mut ai = Driver::new(st, c, skill, Some(pace));
    let mut s = st.start_s as f64;
    v.reset(st, s, 0.0);
    let (mut n, mut slid, mut marks, mut drift, mut resets, mut key, mut held, mut t) = (0.0, 0.0, 0.0, 0.0, 0, 0.0, 0, 0.0);
    while s < st.finish_s as f64 && t < 500.0 {
        let mut i = ai.control(st, &v, STEP);
        // How far the keys have turned the wheel, and the key that brings it to what is wanted.
        let owed = v.steer_angle / c.steer.lock;
        held += 1;
        if held > 8 {
            let k = if i.steer - owed > 0.03 { 1.0 } else if i.steer - owed < -0.03 { -1.0 } else if (i.steer - owed) * key > 0.0 { key } else { 0.0 };
            if k != key {
                (key, held) = (k, 0)
            }
        }
        i.steer = key;
        (i.analog, i.raw) = (false, false);
        v.step(st, STEP, Some(&i));
        v.events.clear();
        t += STEP;
        s = st.project(v.pos[0], v.pos[2], Some(s)).0;
        if ai.wants_reset {
            resets += 1;
            ai.reset();
            v.reset(st, s, 0.0);
        }
        if v.speed > 3.0 && v.wheels[0].surf == 6 {
            let slide = v.wheels.iter().map(|w| w.slide).fold(0.0, f64::max);
            n += 1.0;
            slid += (slide > 3.0) as u8 as f64;
            marks += (slide > 4.0) as u8 as f64;
            drift += (v.wheels[2].slip_angle.abs() > 0.1745) as u8 as f64;
        }
    }
    format!("{t:5.1} s, {resets} resets; slide over 3 m/s {:.0}%, over 4 {:.0}%, drift over 10 degrees {:.0}%", slid / n * 100.0, marks / n * 100.0, drift / n * 100.0)
}

/// The car rolling at `from` km/h at metre `at`, its wheels turning with it.
fn rolling<'a>(st: &'a Stage, tyre: &TyreSet, at: f64, from: f64) -> Vehicle {
    let mut v = Vehicle::new(car("halden"), st, Default::default());
    (v.settings.steer_assist, v.settings.stability, v.settings.damage) = (0.5, 0.0, 0.0);
    v.set_tyre(tyre);
    let i = at as usize;
    let w = from / 3.6;
    v.reset(st, at - w * 0.6, 0.0);
    for _ in 0..72 {
        v.vel = [st.tx[i] as f64 * w, v.vel[1], st.tz[i] as f64 * w];
        v.step(st, STEP, Some(&Input::default()));
    }
    v
}

/// Metres to stop and the fastest slide while braking.
fn brake(st: &Stage, tyre: &TyreSet, at: f64, from: f64) -> String {
    let mut v = rolling(st, tyre, at, from);
    let (p, mut most, mut t, mut mu) = (v.pos, 0.0f64, 0.0, 0.0);
    while v.speed > 1.0 && t < 30.0 {
        v.step(st, STEP, Some(&Input { brake: 1.0, ..Default::default() }));
        t += STEP;
        mu += v.grip()[0];
        if v.speed > 4.0 {
            most = v.wheels.iter().map(|w| w.slide).fold(most, f64::max)
        }
    }
    format!("{:.0} m, slide up to {most:.1} m/s (friction {:.2})", ((v.pos[0] - p[0]).powi(2) + (v.pos[2] - p[2]).powi(2)).sqrt(), mu / t * STEP)
}

/// A steering key held for a second: angle and slide of the tyres, and how hard it turns.
fn hold(st: &Stage, tyre: &TyreSet, at: f64, from: f64) -> String {
    let mut v = rolling(st, tyre, at, from);
    let mut out = String::new();
    let mut last = v.vel;
    for n in 1..=180 {
        v.step(st, STEP, Some(&Input { steer: 1.0, throttle: 0.3, ..Default::default() }));
        if n % 36 == 0 {
            let a = hypot(v.vel[0] - last[0], v.vel[2] - last[2]) / 0.3 / 9.81;
            let w = &v.wheels;
            out += &format!(" | {:.1} s front {:.0} rear {:.0} degrees, slide {:.1} {:.1}, {a:.2} g", n as f64 * STEP, w[0].slip_angle.abs().to_degrees(), w[2].slip_angle.abs().to_degrees(), w[0].slide, w[2].slide);
            last = v.vel;
        }
    }
    out
}
fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

fn main() {
    for id in ["tarSoft", "tarHard"] {
        let now = TYRES[id].clone();
        let mut old = now.clone();
        old.course = "gravel".into();
        (old.grip[6], old.grip[4]) = if id == "tarSoft" { (1.10, 0.60) } else { (1.06, 0.52) };
        let st = Stage::build(Course::named("braus").unwrap(), true, true);
        // The straightest 60 m without ice, and the middle of the first ice.
        let dry = (st.start_s + 100..st.finish_s - 200).filter(|i| st.ice[*i..*i + 70].iter().all(|v| *v == 0.0))
            .min_by(|a, b| { let k = |i: usize| st.k[i..i + 70].iter().map(|k| k.abs()).fold(0.0, f32::max); k(*a).total_cmp(&k(*b)) }).unwrap() as f64;
        let ice = st.ice.iter().position(|v| *v > 0.9).unwrap() as f64;
        println!("ice {ice} for {} m, dry at {dry}", st.ice[ice as usize..].iter().take_while(|v| **v > 0.5).count());
        drop(st);
        let road = || Stage::build(Course::named("braus").unwrap(), true, true);
        std::thread::scope(|sc| {
            let mut l = vec![];
            let old = &old;
            for (name, t) in [("was", old), ("now", &now)] {
                for (skill, pace, word) in [(0.7, old, "same pace"), (0.85, old, "same pace"), (0.85, t, "own pace")] {
                    l.push(sc.spawn(move || format!("{id} {name} keys, skill {skill}, {word}: {}", keys(&road(), t, pace, skill))));
                }
                l.push(sc.spawn(move || {
                    let st = road();
                    [60.0, 80.0, 110.0, 150.0].map(|v| format!("{id} {name} key held at {v}{}", hold(&st, t, dry, v))).join("\n")
                }));
                l.push(sc.spawn(move || {
                    let st = road();
                    format!("{id} {name} braking from 90: {}; on ice from 40: {}", brake(&st, t, dry, 90.0), brake(&st, t, ice, 40.0))
                }));
            }
            for h in l {
                println!("{}", h.join().unwrap())
            }
        });
    }
}
