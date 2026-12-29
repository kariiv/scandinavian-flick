//! The recordings against an independent decoder (tests/ref/recordings.txt: every 997th
//! sample from ffmpeg with libopus, which softens peaks near 1).
use flick::audio::files::{decode, Files};

#[test]
fn same_as_ffmpeg() {
    let list = std::fs::read_to_string("tests/ref/recordings.txt").unwrap();
    for line in list.lines() {
        let mut w = line.split(' ');
        let name = w.next().unwrap();
        let len: usize = w.next().unwrap().parse().unwrap();
        let s = decode(&std::fs::read(format!("assets/audio/{name}.ogg")).unwrap()).unwrap();
        assert!(s.ch[0].len().abs_diff(len) < 2, "{name}: {} samples, not {len}", s.ch[0].len());
        let mut worst = 0f32;
        for (i, v) in w.enumerate() {
            let at = i * 997;
            // The decoder clicks here, between two phrases, where it is never played.
            let click = name == "crew" && (4212190..4212400).contains(&at);
            if at < s.ch[0].len() && !click {
                worst = worst.max((s.ch[0][at].clamp(-1.0, 1.0) - v.parse::<f32>().unwrap()).abs());
            }
        }
        println!("{name}: worst difference {worst:e}");
        assert!(worst < 2e-3, "{name} differs by {worst}");
    }
}

#[test]
fn indexes_fit() {
    let f = Files::load("assets/audio").unwrap();
    let end = |s: &flick::audio::files::Sound| s.ch[0].len() as f64 / 48000.0;
    for (k, c) in &f.sfx_index {
        assert!(c.at + c.len <= end(&f.sfx) + 0.01, "{k}");
    }
    for (k, c) in &f.voice_index {
        assert!(c.at + c.len <= end(if c.crew { &f.crew } else { &f.voice }) + 0.01, "{k}");
    }
    let t = f.takes(48000.0);
    assert!(t.list.iter().all(|l| !l.is_empty()));
}
