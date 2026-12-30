//! A drive sent as other players see it, and the car that is led along it: it goes the same way and sounds the same.
use flick::ai::Driver;
use flick::data::{car, TYRES};
use flick::live::Led;
use flick::net::others::Others;
use flick::net::wire::{Pedals, Pose};
use flick::stage::{Course, Stage};
use flick::vehicle::Vehicle;

const STEP: f64 = 1.0 / 120.0;

fn follow(course: Course, id: &str, tyre: &str) {
    let stage = Stage::build(course, false, true);
    let (c, tyre) = (car(id), &TYRES[tyre]);
    let make = || {
        let mut v = Vehicle::new(c, &stage, Default::default());
        v.fit_skin(&[]);
        v.set_tyre(tyre);
        v
    };
    let mut v = make();
    let mut ai = Driver::new(&stage, c, 0.9, Some(tyre));
    let start = stage.start_s as f64;
    v.reset(&stage, start, 0.0);
    let (mut mail, mut drive) = (vec![], vec![]);
    let n = 120 * 60;
    for k in 1..=n {
        let i = ai.control(&stage, &v, STEP);
        v.step(&stage, STEP, Some(&i));
        v.events.clear();
        if k % 4 == 0 {
            let steer = (v.wheels[0].steer + v.wheels[1].steer) as f32 / 2.0;
            let hands = Pedals { rpm: v.engine.rpm as f32, gas: v.throttle as f32, brake: v.brake as f32, gear: v.gear as i8, hand: v.handbrake > 0.5, lamps: true };
            let p = Pose { t: (k as f64 * STEP) as f32, pos: v.pos.map(|x| x as f32), quat: v.quat.map(|x| x as f32), steer, hands };
            // On the line it is rounded; it comes late, and some never.
            if k % 92 != 0 {
                mail.push((k as f64 * STEP + 0.04 + (k * 7919 % 25) as f64 * 1e-3, Pose::read(&p.bytes()).unwrap()));
            }
        }
        drive.push((v.pos, v.speed, v.engine.rpm, v.wheels, v.comp));
    }
    mail.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut others, mut led, mut m, mut moves) = (Others::default(), Led::new(make()), 0, 0);
    let (mut off, mut fast, mut rpm, mut comp, mut air, mut slide, mut count) = (0.0f64, 0.0f64, 0.0, 0.0, 0, [0.0; 2], 0);
    for k in 0..n {
        let now = k as f64 * STEP;
        while m < mail.len() && mail[m].0 <= now {
            others.add(1, mail[m].1, mail[m].0);
            m += 1;
        }
        let Some(g) = others.at(1, now, STEP, c.wheel.radius) else { continue };
        moves += led.step(&stage, &g, &others.hands(1), |_, _| {}) as u32;
        let w = &led.v;
        off = off.max((0..3).map(|i| (w.pos[i] - g.pos[i]).powi(2)).sum::<f64>().sqrt());
        if k < 240 {
            continue;
        }
        // The moment of the drive that is shown now.
        let near = |d: &([f64; 3], f64, f64, _, [f64; 4])| (0..3).map(|i| (d.0[i] - g.pos[i]).powi(2)).sum::<f64>();
        let d = drive[k - 60..k].iter().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap();
        assert!(near(d) < 0.2, "{k}: {}", near(d));
        fast = fast.max((w.speed - d.1).abs());
        rpm += (w.engine.rpm - d.2).abs();
        comp += (0..4).map(|i| (w.comp[i] - d.4[i]).abs()).sum::<f64>() / 4.0;
        air += (0..4).filter(|i| w.wheels[*i].contact != d.3[*i].contact).count();
        slide[0] += (0..4).map(|i| w.wheels[i].slide).sum::<f64>();
        slide[1] += (0..4).map(|i| d.3[i].slide).sum::<f64>();
        count += 1;
    }
    let n = count as f64;
    println!(
        "{id} {}: {:.0} m, off by at most {:.1} mm, speed {fast:.2} m/s, rpm {:.0}, springs {:.1} mm, wheels wrongly in the air {:.2} %, slide {:.2} and {:.2}, put back {moves}",
        stage.name, led.s - start, off * 1e3, rpm / n, comp / n * 1e3, air as f64 / n * 25.0, slide[0] / n, slide[1] / n
    );
    assert!(moves == 1 && off < 0.05 && rpm / n < 400.0 && comp / n < 0.03 && led.s > start + 500.0);
}

#[test]
fn led() {
    std::thread::scope(|s| {
        s.spawn(|| follow(Course::of("forest"), "halden", "gravelMedium"));
        s.spawn(|| follow(Course::of("forest"), "vesper", "gravelMedium"));
        s.spawn(|| follow(Course::of("snow"), "tarn", "snowStud"));
    });
}
