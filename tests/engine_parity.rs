//! The engine synth against a recording of the original (tools/engine_ref.cjs).
use flick::audio::engine::{Engine, State};

/// The same drive as `script` in tools/engine_ref.cjs.
fn script(t: f64, idle: f64, redline: f64, ratio: [f64; 3]) -> State {
    let mut p = State { rpm: idle, idle, redline, ..State::default() };
    let at = |p: &mut State, g: usize, rpm: f64| {
        p.gear = g as f64;
        p.ratio = ratio[g - 1];
        p.rpm = rpm;
        p.shaft = rpm / p.ratio;
    };
    if t > 0.15 && t < 0.6 {
        let g = f64::min(2.0, ((t - 0.15) / 0.15).floor());
        let u = (t - 0.15 - g * 0.15) / 0.15;
        at(&mut p, g as usize + 1, redline * (0.55 + 0.45 * u));
        (p.thr, p.load, p.boost) = (1.0, 0.9, f64::min(1.0, u * 1.5));
        if u > 0.92 {
            (p.shifting, p.thr) = (1.0, 0.5);
        }
    } else if (0.6..0.66).contains(&t) {
        at(&mut p, 3, redline);
        (p.thr, p.load, p.boost, p.limiter) = (1.0, 1.0, 1.0, 1.0);
    } else if (0.66..0.8).contains(&t) {
        at(&mut p, 3, redline * (0.95 - 2.5 * (t - 0.66)));
        (p.als, p.boost) = (1.0, 0.5);
    } else if t >= 0.8 {
        at(&mut p, 2, redline * 0.6);
        (p.thr, p.load, p.boost) = (0.7, 0.6, 0.6);
        (p.mis, p.knk, p.brk, p.exh, p.exl, p.leak) = (0.5, 0.7, 0.5, 0.8, 0.6, 0.6);
        (p.air, p.gbx, p.fan, p.det, p.dif) = (0.5, 0.6, 0.6, 0.5, 0.5);
        p.jam = if t > 0.9 { 1.0 } else { 0.0 };
        if t > 0.95 {
            (p.on, p.rpm, p.crank, p.thr) = (0.0, 0.0, 0.8, 0.0);
        }
    }
    p
}

fn run(car: &str, idle: f64, redline: f64, ratio: [f64; 3]) {
    let want: Vec<f32> = std::fs::read(format!("tests/ref/engine_{car}.bin"))
        .unwrap()
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let mut e = Engine::new(48000.0, car);
    let (mut a, mut b, mut c) = ([0f32; 128], [0f32; 128], [0f32; 128]);
    let mut worst = (0.0f32, 0, 0);
    let mut loud = [0.0f32; 3];
    let mut it = want.iter();
    for k in 0..1500 {
        if k % 6 == 0 {
            e.set(&script(k as f64 / 1500.0, idle, redline, ratio));
        }
        e.process(&mut a, &mut b, &mut c);
        for s in (0..128).step_by(16) {
            for (i, x) in [a[s], b[s], c[s]].into_iter().enumerate() {
                let w = *it.next().unwrap();
                loud[i] = loud[i].max(w.abs());
                let d = (x - w).abs();
                if d > worst.0 || d.is_nan() {
                    worst = (d, k, i);
                }
            }
        }
    }
    println!("{car}: worst difference {:e} (block {}, channel {}), peaks {loud:?}", worst.0, worst.1, worst.2);
    assert!(loud.iter().all(|l| *l > 0.05), "the reference is nearly silent");
    assert!(worst.0 < 1e-3, "{car} differs by {:e} at block {} channel {}", worst.0, worst.1, worst.2);
}

#[test]
fn halden() {
    run("halden", 2100.0, 8500.0, [2.86, 2.11, 1.66]);
}
#[test]
fn vesper() {
    run("vesper", 1150.0, 7500.0, [3.1, 2.2, 1.68]);
}
#[test]
fn tarn() {
    run("tarn", 1250.0, 9000.0, [2.4, 1.8, 1.45]);
}
