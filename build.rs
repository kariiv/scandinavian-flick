//! Packs what lies in `data` for building it into the program.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=data");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::env::var("OUT_DIR").unwrap();
    let files = ["data", "data/roads"].iter().flat_map(|d| std::fs::read_dir(d).expect(d)).map(|f| f.unwrap().path());
    let files: Vec<_> = files.filter(|f| f.is_file()).collect();
    std::thread::scope(|s| {
        for part in files.chunks(files.len().div_ceil(4)) {
            let out = Path::new(&out);
            s.spawn(move || {
                for f in part {
                    let mut to = Vec::new();
                    let set = brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 22, ..Default::default() };
                    brotli::BrotliCompress(&mut &std::fs::read(f).unwrap()[..], &mut to, &set).unwrap();
                    std::fs::write(out.join(format!("{}.br", f.file_name().unwrap().to_str().unwrap())), to).unwrap();
                }
            });
        }
    });
}
