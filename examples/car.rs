//! Files for `tools/strale.py`, which builds a car in Blender, and the finished car for the game:
//! cargo run --release --example car -- open DIR
//! cargo run --release --example car -- pack DIR strale
mod packing;
#[path = "../tests/page/mod.rs"]
mod page;

fn main() {
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(|a| a.as_str()).collect::<Vec<_>>()[..] {
        ["open", dir] => {
            std::fs::create_dir_all(dir).unwrap();
            for (name, b) in page::files() {
                if let Some(n) = name.strip_prefix("cars/").filter(|n| n.starts_with("tarn")) {
                    std::fs::write(format!("{dir}/{n}"), b).unwrap();
                }
            }
            let b = flick::asset::Asset::folder("assets/cars/tarn".as_ref()).read("damage.json").unwrap();
            std::fs::write(format!("{dir}/tarn.damage.json"), b).unwrap();
        }
        ["pack", dir, id] => {
            let read = |n: &str| std::fs::read(format!("{dir}/{id}.{n}")).unwrap();
            let (m, s) = std::thread::scope(|t| {
                let m = t.spawn(|| packing::model(&read("glb")));
                (packing::squeeze(&read("skin.bin")), m.join().unwrap())
            });
            println!("cloth {}, model {}", m.len(), s.len());
            let to = format!("assets/cars/{id}");
            std::fs::create_dir_all(&to).unwrap();
            std::fs::write(format!("{to}/skin.bin.br"), m).unwrap();
            std::fs::write(format!("{to}/body.model"), s).unwrap();
            std::fs::write(format!("{to}/damage.json.br"), packing::squeeze(&read("damage.json"))).unwrap();
        }
        _ => println!("open DIR, or pack DIR ID"),
    }
}
