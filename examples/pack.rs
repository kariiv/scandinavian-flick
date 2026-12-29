//! Makes the packed files in `assets` from the original game's page: cargo run --release --example pack
use flick::pack::{plain, shape, shuffle, MODEL};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[path = "../tests/page/mod.rs"]
mod page;

/// What the game reads of a corner; the rest is left out.
const USED: [&str; 4] = ["POSITION", "NORMAL", "TEXCOORD_0", "COLOR_0"];

fn squeeze(b: &[u8]) -> Vec<u8> {
    let mut to = Vec::new();
    let set = brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 24, ..Default::default() };
    brotli::BrotliCompress(&mut &b[..], &mut to, &set).unwrap();
    to
}
fn n(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}

fn model(b: &[u8]) -> Vec<u8> {
    let (mut j, bin) = plain(b);
    let (old, views) = (j["accessors"].take(), j["bufferViews"].take());
    let mut lists: Vec<u8> = vec![];
    let mut new: Vec<Value> = vec![];
    let mut place = vec![None; old.as_array().unwrap().len()];
    let mut list = |i: usize, name: &str| -> usize {
        *place[i].get_or_insert_with(|| {
            let a = &old[i];
            let v = &views[n(&a["bufferView"])];
            let (size, c) = shape(a);
            let step = v["byteStride"].as_u64().map_or(size * c, |s| s as usize);
            let from = n(&v["byteOffset"]) + n(&a["byteOffset"]);
            let mut d: Vec<u8> = (0..n(&a["count"])).flat_map(|k| &bin[from + k * step..][..size * c]).copied().collect();
            let mut to = json!({ "bufferView": 0, "byteOffset": lists.len(), "componentType": a["componentType"], "count": a["count"], "type": a["type"] });
            if a["normalized"] == true {
                to["normalized"] = true.into();
            }
            let mut size = size;
            if name == "POSITION" && size == 4 {
                // 16 bits over the longest side.
                let p: Vec<f32> = d.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
                let ends = |c: usize| p.iter().skip(c).step_by(3).fold([f32::MAX, f32::MIN], |e, &x| [e[0].min(x), e[1].max(x)]);
                let e = [0, 1, 2].map(ends);
                let step = e.iter().map(|e| e[1] - e[0]).fold(0.0, f32::max).max(1e-6) / 65535.0;
                d = p.iter().enumerate().flat_map(|(i, x)| (((x - e[i % 3][0]) / step).round() as u16).to_le_bytes()).collect();
                (to["componentType"], to["low"], to["step"]) = (5123.into(), json!(e.map(|e| e[0])), json!(step));
                size = 2;
            }
            lists.extend(shuffle(&d, size, c));
            new.push(to);
            new.len() - 1
        })
    };
    for m in j["meshes"].as_array_mut().unwrap() {
        for p in m["primitives"].as_array_mut().unwrap() {
            p["indices"] = list(n(&p["indices"]), "").into();
            let a = p["attributes"].as_object_mut().unwrap();
            a.retain(|k, _| USED.contains(&k.as_str()));
            for (k, v) in a {
                *v = list(n(v), k).into();
            }
        }
    }
    // Pictures are packed already and follow as they are.
    let mut pictures = vec![];
    let mut place = vec![json!({ "byteOffset": 0, "byteLength": lists.len() })];
    for i in j["images"].as_array_mut().into_iter().flatten() {
        let v = &views[n(&i["bufferView"])];
        i["bufferView"] = place.len().into();
        place.push(json!({ "byteOffset": lists.len() + pictures.len(), "byteLength": v["byteLength"] }));
        pictures.extend(&bin[n(&v["byteOffset"])..][..n(&v["byteLength"])]);
    }
    (j["accessors"], j["bufferViews"]) = (new.into(), place.into());
    let text = serde_json::to_vec(&j).unwrap();
    let body = squeeze(&[&(text.len() as u32).to_le_bytes()[..], &text, &lists].concat());
    [&MODEL[..], &(body.len() as u32).to_le_bytes(), &body, &pictures].concat()
}

fn main() {
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let mut files = page::files();
    files.sort_by_key(|f| std::cmp::Reverse(f.1.len()));
    let (next, sum) = (AtomicUsize::new(0), [AtomicUsize::new(0), AtomicUsize::new(0)]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((name, b)) = files.get(next.fetch_add(1, Relaxed)) {
                    let (to, p) = match name.strip_suffix(".glb") {
                        Some(n) => (format!("assets/{n}.model"), model(b)),
                        None => (format!("assets/{name}.br"), squeeze(b)),
                    };
                    std::fs::create_dir_all(Path::new(&to).parent().unwrap()).unwrap();
                    std::fs::write(&to, &p).unwrap();
                    println!("{:>9} {:>9}  {}", b.len(), p.len(), to);
                    sum[0].fetch_add(b.len(), Relaxed);
                    sum[1].fetch_add(p.len(), Relaxed);
                }
            });
        }
    });
    println!("{:>9} {:>9}  together", sum[0].load(Relaxed), sum[1].load(Relaxed));
}
