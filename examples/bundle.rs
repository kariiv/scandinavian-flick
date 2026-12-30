//! Packs all of a car or road into one file, which the game takes in place of the folder:
//! cargo run --release --example bundle -- cars strale strale.bundle
//! cargo run --release --example bundle -- FILE.bundle        what is in it
//! cargo run --release --example bundle -- open [FOLDER...]   unpacks the tables to change them
//! cargo run --release --example bundle -- pack [FOLDER...]   packs them again; without a folder all of them
mod packing;
use flick::asset;

/// Does it with every file of these folders, or of all cars, roads, buildings and rallies.
fn all(dirs: &[String], f: impl Fn(&std::path::Path)) {
    let list = |d: &str| std::fs::read_dir(d).unwrap_or_else(|e| panic!("{d}: {e}")).map(|f| f.unwrap().path()).collect::<Vec<_>>();
    let every = || ["assets/cars", "assets/roads", "assets/buildings"].iter().flat_map(|d| list(d)).filter(|p| p.is_dir()).chain(["assets/rallies".into()]).map(|p| p.to_str().unwrap().into()).collect();
    let dirs: Vec<String> = if dirs.is_empty() { every() } else { dirs.into() };
    dirs.iter().flat_map(|d| list(d)).for_each(|p| f(&p));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(|a| a.as_str()).collect::<Vec<_>>()[..] {
        ["open", ..] => all(&args[1..], |f| {
            let Some(to) = f.to_str().unwrap().strip_suffix(".json.br") else { return };
            std::fs::write(format!("{to}.json"), flick::pack::read(format!("{to}.json")).unwrap()).unwrap();
            std::fs::remove_file(f).unwrap();
        }),
        ["pack", ..] => all(&args[1..], |f| {
            let name = f.to_str().unwrap();
            if !(name.ends_with(".json") || name.ends_with(".road")) {
                return;
            }
            let b = std::fs::read(f).unwrap();
            if name.ends_with(".json") {
                // A slip of the pen is found here and not in the game.
                serde_json::from_slice::<serde_json::Value>(&b).unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            let p = packing::squeeze(&b);
            assert!(flick::pack::open(&p).unwrap() == b);
            std::fs::write(format!("{name}.br"), p).unwrap();
            std::fs::remove_file(f).unwrap();
        }),
        [kind @ ("cars" | "roads"), id, to] => {
            let from = asset::Asset::folder(&std::path::Path::new("assets").join(kind).join(id));
            let (must, may): (&[&str], &[&str]) = if kind == "cars" { (&asset::CAR, &asset::CAR_MORE) } else { (&asset::ROAD, &asset::ROAD_MORE) };
            from.needs(must).unwrap();
            let pack = |n: &&str| {
                let b = from.read(n).unwrap();
                // Models are packed already.
                if n.ends_with(".model") { (n.to_string(), b) } else { (format!("{n}.br"), packing::squeeze(&b)) }
            };
            let mut files: Vec<_> = must.iter().chain(may).filter(|n| from.has(n)).map(pack).collect();
            if kind == "roads" {
                // Its buildings and what they are made of.
                let homes = flick::rally::PLACES[id].road.homes();
                files.extend(homes.iter().flat_map(|h| h.whole()).collect::<std::collections::BTreeMap<_, _>>());
            }
            let b = asset::bundle(kind, id, &files);
            assert!(asset::open(&b).is_ok());
            std::fs::write(to, &b).unwrap();
            println!("{to}: {} bytes, {} files", b.len(), files.len());
        }
        [file] => {
            let (kind, a) = asset::open(&std::fs::read(file).unwrap()).unwrap();
            println!("{kind} {}", a.id);
            a.homes().iter().for_each(|h| println!("  building {h}"));
            for n in asset::CAR.iter().chain(&asset::CAR_MORE).chain(&asset::ROAD).chain(&asset::ROAD_MORE).collect::<std::collections::BTreeSet<_>>() {
                if a.has(n) {
                    println!("  {n}: {} bytes", a.read(n).unwrap().len());
                }
            }
        }
        _ => println!("cars|roads ID TO, or a bundle, or open or pack and folders"),
    }
}
