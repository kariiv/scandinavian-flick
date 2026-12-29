//! How a saved drive used its tyres: `cargo run --release --example grip -- FILE.replay [every seconds]`
//! For each kind of ground: how fast the tyres slid, how much black they would leave, and where.
use flick::{clip::Clip, stage::{surf, Stage}};
fn main() {
    let mut a = std::env::args().skip(1);
    let c = Clip::read(&std::fs::read(a.next().expect("a replay file")).unwrap()).expect("no replay");
    let every: f64 = a.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let p = &c.start.plan;
    let st = Stage::build(p.course(), p.reverse, true);
    let mut by: std::collections::BTreeMap<u8, Vec<(f64, f64, f64, f64, f64)>> = Default::default();
    let mut next = 0.0;
    c.drive_with(&st, |_, _, _| {}, |v, b, t, s| {
        let w = &v.wheels;
        let slide = w.iter().map(|w| w.slide).fold(0.0, f64::max);
        let drift = w[2].slip_angle.abs().max(w[3].slip_angle.abs()).to_degrees();
        let front = w[0].slip_angle.abs().max(w[1].slip_angle.abs()).to_degrees();
        if v.speed > 3.0 {
            by.entry(w[0].surf).or_default().push((slide, drift, front, v.speed * 3.6, b.brake));
        }
        if every > 0.0 && t >= next {
            next = t + every;
            let i = (s as usize).min(st.n - 1);
            println!(
                "{t:6.1} s {:5.0} m {:3.0} km/h steer {:+.2} gas {:.2} brake {:.2} hand {:.0} | drift {drift:4.1} front {front:4.1} | slide {} | ground {} mu {} ice {:.2} bend {:4.0} m",
                s - st.start_s as f64, v.speed * 3.6, b.steer, b.throttle, b.brake, b.handbrake,
                w.iter().map(|w| format!("{:4.1}", w.slide)).collect::<String>(), w[0].surf, v.grip().map(|m| format!("{m:.2} ")).concat(), st.ice[i], 1.0 / (st.k[i].abs() as f64).max(1e-3)
            );
        }
    });
    for (k, l) in by {
        let part = |f: &dyn Fn(&(f64, f64, f64, f64, f64)) -> bool| l.iter().filter(|v| f(v)).count() as f64 / l.len() as f64 * 100.0;
        let mut q: Vec<f64> = l.iter().map(|v| v.0).collect();
        q.sort_by(f64::total_cmp);
        println!(
            "ground {k}{}: {:5.1} s; slide middle {:.1}, tenth {:.1} m/s; over 1.2 m/s {:.0}% of the time, over 3 {:.0}%; drift over 10 degrees {:.0}%; brakes on {:.0}%",
            if k == surf::ICE { " (ice)" } else { "" }, l.len() as f64 / 120.0, q[q.len() / 2], q[q.len() * 9 / 10], part(&|v| v.0 > 1.2), part(&|v| v.0 > 3.0), part(&|v| v.1 > 10.0), part(&|v| v.4 > 0.05)
        );
    }
}
