//! What the road is mixed from, metre by metre: cargo run --release --example ground STAGE [FROM TO STEP]
use flick::stage::{Course, Stage};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let st = Stage::build(Course::named(&a[1]).unwrap(), false, false);
    let n = |i: usize, v: usize| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(v);
    println!("metre  sand  mud clay turf stones, in %, at the left edge | left track | right track | right edge");
    for m in (n(2, 0)..n(3, st.length())).step_by(n(4, 100)) {
        let i = st.start_s + m;
        let row = [-2.5, -0.8, 0.8, 2.5].map(|d| {
            let g = st.ground(st.x[i] as f64 - st.tz[i] as f64 * d, st.z[i] as f64 + st.tx[i] as f64 * d);
            g.mix.map(|v| format!("{:3.0}", v * 100.0)).join(" ")
        });
        println!("{m:5}  {}", row.join(" | "));
    }
}
