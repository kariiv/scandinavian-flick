//! What the game hears from gamepads, for some seconds: cargo run --release --example pads [SECONDS]
use flick::pad::Pads;
use std::time::{Duration, Instant};

fn main() {
    let time = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let (mut pads, mut was) = (Pads::new(), [false; 3]);
    let end = Instant::now() + Duration::from_secs(time);
    while Instant::now() < end {
        let h = pads.update(0.01, false, false, None, 100);
        for p in &h.pressed {
            println!("pressed {p:?}");
        }
        if h.glance != was {
            was = h.glance;
            println!("look: {:?} [left, back, right] = {was:?}", flick::camera::snap(was).map(|a| a.to_degrees().round()));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{:?}", pads.list());
}
