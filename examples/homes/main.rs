//! Decides which building stands on each spot where the map has one, and what belongs to it: wells, saunas, bales,
//! dry walls. Run it once for a new road, after `tools/roads.py`; from then on `things.json` is all there is, and
//! it can be changed by hand:
//! cargo run --release --example homes -- ROAD...
//! cargo run --release --example homes -- buildings        makes all of `assets/buildings` anew
//! cargo run --release --example homes -- surfaces FOLDER  draws what they are made of
//! cargo run --release --example homes -- check [ROAD...]    only says whether the files are what it would write
mod farms;
#[path = "../packing/mod.rs"]
mod packing;
mod shapes;
use farms::Maker;
use flick::rally::{self, PLACES};
use flick::stage::{roads::Thing, scatter::Placer, Course, Stage};

fn things(id: &str) -> Vec<Thing> {
    let place = rally::find(id).unwrap_or_else(|| panic!("no road {id}"));
    let road = &place.road;
    let mut st = Stage::build(Course(road), false, false);
    let mut p = Placer::begin(&mut st);
    // Those of the last time do not count.
    p.built.clear();
    let mut m = Maker::new(p);
    let d = road.data();
    match place.country.as_str() {
        "Estonia" => m.estonia(d),
        "Finland" => m.finland(d),
        "Sweden" => m.sweden(d),
        "France" => m.france(d),
        "Spain" => m.spain(d),
        c => panic!("nothing is known here about the buildings of {c}: add it to examples/homes/farms.rs, or write things.json by hand"),
    }
    m.out
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(|a| a.as_str()).collect::<Vec<_>>()[..] {
        ["buildings"] => return shapes::write(packing::model, packing::squeeze),
        ["surfaces", to] => return shapes::pictures(to),
        _ => {}
    }
    let check = args.first().is_some_and(|a| a == "check");
    if check {
        args.remove(0);
        if args.is_empty() {
            args = PLACES.iter().filter(|p| !p.1.road.made).map(|p| p.0.clone()).collect();
        }
    }
    assert!(!args.is_empty(), "which roads?");
    // A new road has no times yet, and an empty list at first.
    std::env::set_var("FLICK_UNTIMED", "1");
    for id in &args {
        let to = format!("assets/roads/{id}/things.json");
        if ![to.clone(), to.clone() + ".br"].iter().any(|f| std::path::Path::new(f).exists()) {
            std::fs::write(&to, "[]").unwrap();
        }
    }
    for id in &args {
        let t = things(id);
        let n = t.len();
        if check {
            let same = rally::place(id).road.data().things == t;
            println!("{id}: {n} things, {}", if same { "as in the file" } else { "the file says something else" });
            continue;
        }
        // One to a line.
        let list: Vec<_> = t.iter().map(|t| serde_json::to_string(t).unwrap()).collect();
        let text = format!("[\n{}\n]\n", list.join(",\n"));
        let to = format!("assets/roads/{id}/things.json");
        std::fs::write(&to, text).unwrap();
        let _ = std::fs::remove_file(format!("{to}.br"));
        println!("{to}: {n} things; pack it with the example `bundle`");
    }
}
