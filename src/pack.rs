//! Packed files. Everything is Brotli; the numbers of a model are put in a better order for it first.
//! `examples/pack.rs` makes the files in `assets` from those in the original game's page.
use serde_json::Value;
use std::io;
use std::path::Path;

/// Unpacks Brotli.
pub fn open(b: &[u8]) -> io::Result<Vec<u8>> {
    let mut to = Vec::with_capacity(b.len() * 4);
    brotli_decompressor::BrotliDecompress(&mut &b[..], &mut to)?;
    Ok(to)
}
/// The same, but gives up when it gets larger than `most`.
pub fn open_most(b: &[u8], most: usize) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut to = Vec::with_capacity(most.min(b.len() * 4));
    brotli_decompressor::Decompressor::new(b, 1 << 16).take(most as u64 + 1).read_to_end(&mut to)?;
    if to.len() > most { Err(io::Error::other("too large")) } else { Ok(to) }
}
/// Reads `path` from the packed file `path.br`.
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut p = path.as_ref().as_os_str().to_owned();
    p.push(".br");
    open(&std::fs::read(p)?)
}
/// A file of the `data` folder, which `build.rs` packed into the program.
#[macro_export]
macro_rules! built_in {
    ($name:expr) => {
        $crate::pack::open(include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".br"))).expect($name)
    };
}

pub const MODEL: &[u8; 4] = b"FLM1";

/// Bytes of one number, and numbers in one entry, of a list in a model.
pub fn shape(a: &Value) -> (usize, usize) {
    let size = match a["componentType"].as_u64() {
        Some(5120 | 5121) => 1,
        Some(5122 | 5123) => 2,
        _ => 4,
    };
    let n = match a["type"].as_str() {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        _ => 4,
    };
    (size, n)
}

/// Whole numbers as the step from the one before, small steps of both signs as small numbers;
/// then all first bytes, all second bytes and so on, one component after the other.
pub fn shuffle(b: &[u8], size: usize, n: usize) -> Vec<u8> {
    let mut to = Vec::with_capacity(b.len());
    for c in 0..n {
        let mut last = 0u32;
        let steps: Vec<u32> = b
            .chunks_exact(size * n)
            .map(|e| {
                let mut v = [0; 4];
                v[..size].copy_from_slice(&e[c * size..(c + 1) * size]);
                let v = u32::from_le_bytes(v);
                if size == 4 {
                    return v;
                }
                let up = 32 - 8 * size as u32;
                let d = (v.wrapping_sub(last) << up) as i32 >> up;
                last = v;
                ((d << 1) ^ (d >> 31)) as u32
            })
            .collect();
        for k in 0..size {
            to.extend(steps.iter().map(|s| (s >> (8 * k)) as u8));
        }
    }
    to
}
/// The reverse.
pub fn unshuffle(b: &[u8], size: usize, n: usize) -> Vec<u8> {
    let count = b.len() / (size * n);
    let mut to = vec![0; b.len()];
    for c in 0..n {
        let from = &b[c * size * count..];
        let mut last = 0u32;
        for i in 0..count {
            let mut v = (0..size).fold(0, |v, k| v | (from[k * count + i] as u32) << (8 * k));
            if size < 4 {
                v = last.wrapping_add((v >> 1) ^ (v & 1).wrapping_neg());
                last = v;
            }
            let at = (i * n + c) * size;
            to[at..at + size].copy_from_slice(&v.to_le_bytes()[..size]);
        }
    }
    to
}

/// The description and the bytes of a packed model, as in a binary glTF file.
pub fn model(b: &[u8]) -> (Value, Vec<u8>) {
    let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&b[..4], MODEL, "no packed model");
    let end = 8 + word(b, 4);
    let mut d = open_most(&b[8..end], 256 << 20).expect("packed model");
    let len = word(&d, 0);
    let j: Value = serde_json::from_slice(&d[4..4 + len]).expect("model");
    let mut lists = d.split_off(4 + len);
    for a in j["accessors"].as_array().into_iter().flatten() {
        let (size, n) = shape(a);
        let at = a["byteOffset"].as_u64().unwrap() as usize;
        let part = &mut lists[at..at + size * n * a["count"].as_u64().unwrap() as usize];
        let v = unshuffle(part, size, n);
        part.copy_from_slice(&v);
    }
    lists.extend_from_slice(&b[end..]);
    (j, lists)
}
/// The same from a plain binary glTF file.
pub fn plain(b: &[u8]) -> (Value, Vec<u8>) {
    let len = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    (serde_json::from_slice(&b[20..20 + len]).expect("glb json"), b[20 + len + 8..].to_vec())
}
