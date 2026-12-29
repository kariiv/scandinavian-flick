//! The sky at different hours. It keeps all cores busy, so it has a program of its own.
use flick::render::{light, sky::paint};
use flick::store::Plan;

const W: usize = 2048;

#[test]
fn hours() {
    let at = |light: &str, h: u32| {
        let p = Plan { stage: "ouninpohja".into(), light: light.into(), clock: Some(h * 60), ..Default::default() };
        let c = light::condition(&p.daylight());
        let (i, scale) = paint(&c);
        assert_eq!((i.w, i.h, i.data.len()), (2048, 576, 2048 * 576 * 4));
        let l: Vec<f32> = i.data.chunks(4).map(|p| (p[1] as f32 / 255.0).powf(2.4) * scale).collect();
        assert!(c.exposure.is_finite() && c.key > 0.0 && c.sun_dir().y > 0.0 && c.sun_dir().is_normalized() && scale.is_finite());
        (l.iter().sum::<f32>() / l.len() as f32, l, c)
    };
    for w in ["evening", "cloudy", "mist", "rain"] {
        // From noon to midnight it gets darker, and the eye opens.
        let day = [13, 19, 22, 1].map(|h| at(w, h));
        assert!(day.windows(2).all(|d| d[0].0 > d[1].0 * 1.2 && d[0].2.exposure <= d[1].2.exposure), "{w}: {:?}", day.map(|d| d.0));
    }
    // In the evening the sun is in the west, and so is the bright part of the sky.
    let (_, l, c) = at("evening", 20);
    assert!(c.sun_dir().x < -0.8 && (c.sun_dir().z.atan2(c.sun_dir().x) - c.true_sun.z.atan2(c.true_sun.x)).abs() < 0.01);
    let side = |west: bool| (0..W * 512).filter(|i| ((i % W) < W / 4 || (i % W) >= W * 3 / 4) == west).map(|i| l[i]).sum::<f32>();
    assert!(side(true) > side(false) * 1.2);
    // The picture closes around the whole circle.
    let edge = (0..512).map(|j| (l[j * W] - l[j * W + W - 1]).abs()).sum::<f32>() / 512.0;
    assert!(edge < 0.06, "{edge}");
}
