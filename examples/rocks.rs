//! Puts what `tools/rocks.py` made into the game: cargo run --release --example rocks -- DIR
mod packing;

fn main() {
    let dir = std::env::args().nth(1).expect("the folder of tools/rocks.py");
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let read = |n: &str| std::fs::read(format!("{dir}/{n}")).unwrap();
    std::fs::write("assets/veg/rocks.model", packing::model(&read("rocks.glb"))).unwrap();
    std::fs::write("data/rocks.json", read("rocks.json")).unwrap();
    for n in ["a", "n"] {
        std::fs::write(format!("assets/ground/cliff_{n}.webp"), read(&format!("cliff_{n}.webp"))).unwrap();
    }
}
