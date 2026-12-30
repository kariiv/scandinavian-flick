//! Decides which building stands on each spot where the map has one, and what belongs to it: wells, saunas, bales,
//! dry walls. Run it once for a new road, after `tools/roads.py`; from then on `things.json` is all there is, and
//! it can be changed by hand:
//! cargo run --release --example homes -- ROAD...
//! cargo run --release --example homes -- check [ROAD...]    only says whether the files are what it would write
mod farms;
use farms::Maker;
use flick::rally::{self, PLACES};
use flick::stage::{roads::Things, scatter::Placer, Course, Stage};

fn things(id: &str) -> Things {
    let place = rally::find(id).unwrap_or_else(|| panic!("no road {id}"));
    let road = place.road.as_ref().expect("its land is made by the program");
    let way = |back: bool| {
        let mut st = Stage::build(Course::Real(road), back, false);
        let mut m = Maker::new(Placer::begin(&mut st));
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
    };
    Things { fwd: way(false), rev: way(true) }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.first().is_some_and(|a| a == "check");
    if check {
        args.remove(0);
        if args.is_empty() {
            args = PLACES.iter().filter(|p| p.1.road.is_some()).map(|p| p.0.clone()).collect();
        }
    }
    assert!(!args.is_empty(), "which roads?");
    // A new road has no times yet, and an empty list at first.
    std::env::set_var("FLICK_UNTIMED", "1");
    for id in &args {
        let to = format!("assets/roads/{id}/things.json");
        if ![to.clone(), to.clone() + ".br"].iter().any(|f| std::path::Path::new(f).exists()) {
            std::fs::write(&to, r#"{"fwd":[],"rev":[]}"#).unwrap();
        }
    }
    for id in &args {
        let t = things(id);
        let n = (t.fwd.len(), t.rev.len());
        if check {
            let same = rally::place(id).road.as_ref().unwrap().data().things == t;
            println!("{id}: {n:?} things, {}", if same { "as in the file" } else { "the file says something else" });
            continue;
        }
        // One to a line.
        let list = |l: &[flick::stage::roads::Thing]| l.iter().map(|t| serde_json::to_string(t).unwrap()).collect::<Vec<_>>().join(",\n");
        let text = format!("{{\"fwd\":[\n{}\n],\"rev\":[\n{}\n]}}\n", list(&t.fwd), list(&t.rev));
        let to = format!("assets/roads/{id}/things.json");
        std::fs::write(&to, text).unwrap();
        let _ = std::fs::remove_file(format!("{to}.br"));
        println!("{to}: {n:?} things forwards and in reverse; pack it with the example `bundle`");
    }
}
