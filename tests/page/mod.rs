//! The files inside the original game's page, `scandinavian-flick.html`.
use base64::Engine;
use std::io::Read;

/// Where the game keeps the packed form of a file.
#[allow(dead_code)]
pub fn place(name: &str) -> String {
    let name = match name.strip_prefix("cars/") {
        Some(n) => {
            let (car, n) = n.split_once('.').unwrap();
            match (car.strip_suffix("_low"), n) {
                (Some(car), _) => format!("cars/{car}/low.glb"),
                (None, "glb") => format!("cars/{car}/body.glb"),
                (None, n) => format!("cars/{car}/{n}"),
            }
        }
        None => name.into(),
    };
    match name.strip_suffix(".glb") {
        Some(n) => format!("assets/{n}.model"),
        None => format!("assets/{name}.br"),
    }
}

/// Models and tables: name such as `cars/halden.glb`, and contents.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scandinavian-flick.html")).unwrap();
    let mut to = vec![];
    for part in page.split("<script type=\"text/plain\" data-asset=\"assets/").skip(1) {
        let (name, rest) = part.split_once('"').unwrap();
        // The sky is painted by the game, and it has other rocks.
        if name.starts_with("sky/") || name == "veg/rocks.glb" {
            continue;
        }
        // The damage tables belong to `data`.
        if ![".glb", ".bin", ".json"].iter().any(|e| name.ends_with(e)) || name.ends_with(".damage.json") {
            continue;
        }
        let (tag, rest) = rest.split_once('>').unwrap();
        let text: String = rest.split_once("</script>").unwrap().0.split_whitespace().collect();
        let mut b = base64::engine::general_purpose::STANDARD.decode(text).expect(name);
        if tag.contains("data-gz") {
            let mut d = vec![];
            flate2::read::GzDecoder::new(&b[..]).read_to_end(&mut d).expect(name);
            b = d;
        }
        assert!(tag.contains(&format!("data-bytes=\"{}\"", b.len())), "{name}");
        to.push((name.to_string(), b));
    }
    to
}
