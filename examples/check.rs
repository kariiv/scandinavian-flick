//! Tells what is wrong with stages: things in the air or inside each other, holes and steps in the ground.
//! cargo run --release --example check -- [ROAD[-rev]...]
//! With --feet it writes data/feet.json from the models.
use flick::check;
use flick::stage::{Course, Stage};
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--feet"] {
        let l: Vec<String> = check::feet().iter().map(|(n, f)| format!(" {n:?}: {}", serde_json::to_string(f).unwrap())).collect();
        std::fs::write("data/feet.json", format!("{{\n{}\n}}\n", l.join(",\n"))).unwrap();
        return;
    }
    let list: Vec<(String, bool)> = if args.is_empty() {
        flick::rally::PLACES.keys().flat_map(|k| [(k.to_string(), false), (k.to_string(), true)]).collect()
    } else {
        args.iter().map(|a| (a.trim_end_matches("-rev").into(), a.ends_with("-rev"))).collect()
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..5 {
            sc.spawn(|| {
                while let Some((id, rev)) = list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let s = Stage::build(Course::named(id).unwrap_or_else(|| panic!("no stage {id}")), *rev, true);
                    let f = check::all(&s);
                    let mut by: BTreeMap<_, Vec<_>> = BTreeMap::new();
                    f.iter().for_each(|f| by.entry((f.kind, f.what.clone())).or_default().push(f));
                    let mut text = format!("{id}{}: {} faults\n", if *rev { " reverse" } else { "" }, f.len());
                    for ((k, w), l) in by {
                        let some: Vec<String> = l.iter().take(5).map(|f| format!("{:.2} at {:.0} {:+.1}", f.size, f.s - s.start_s as f64, f.d)).collect();
                        text += &format!("  {k:?} {w}: {}: {}\n", l.len(), some.join(", "));
                    }
                    print!("{text}");
                }
            });
        }
    });
}
