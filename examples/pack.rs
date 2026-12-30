//! Makes the packed files in `assets` from the original game's page: cargo run --release --example pack
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

mod packing;
#[path = "../tests/page/mod.rs"]
mod page;
use packing::{model, squeeze};

fn main() {
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let mut files = page::files();
    files.sort_by_key(|f| std::cmp::Reverse(f.1.len()));
    let (next, sum) = (AtomicUsize::new(0), [AtomicUsize::new(0), AtomicUsize::new(0)]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((name, b)) = files.get(next.fetch_add(1, Relaxed)) {
                    let to = page::place(name);
                    let p = if name.ends_with(".glb") { model(b) } else { squeeze(b) };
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
