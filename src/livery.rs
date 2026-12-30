//! What the cars can be painted in, and their start numbers.
use crate::data::{style, Rgb};
use crate::render::tex::Img;
use crate::render::ui::letters;
use indexmap::IndexMap;
use resvg::{tiny_skia, usvg};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Livery {
    pub id: String,
    pub name: String,
    /// To show in the garage.
    pub colours: [Rgb; 3],
    /// New colours in place of those of the first livery.
    swap: IndexMap<String, Rgb>,
}
/// A place with a start number: x, y, width, height and size of the letters in a picture 2048 wide.
#[derive(Deserialize)]
struct Board {
    at: [f32; 4],
    size: f32,
    ink: String,
    paper: String,
    #[serde(default)]
    slant: bool,
    #[serde(default)]
    upside: bool,
}
/// The paint of a car, in its `look.json`.
#[derive(Deserialize)]
pub struct Paint {
    /// The colours of the picture in the model.
    key: IndexMap<String, Rgb>,
    /// Already painted on; 0 if there is none.
    number: u8,
    paper: String,
    list: Vec<Livery>,
    boards: Vec<Board>,
    blank: Vec<[f32; 4]>,
}
impl Paint {
    /// Every colour that is named must be known.
    pub fn check(&self) -> Result<(), String> {
        if self.list.is_empty() {
            return Err("look.json: no livery".into());
        }
        let used = self.boards.iter().flat_map(|b| [&b.ink, &b.paper]).chain([&self.paper]).chain(self.list.iter().flat_map(|l| l.swap.keys()));
        match used.into_iter().find(|c| !self.key.contains_key(*c)) {
            Some(c) => Err(format!("look.json: no colour {c}")),
            None => Ok(()),
        }
    }
}

pub fn liveries(car: &str) -> &'static [Livery] {
    &style(car).paint.list
}
/// The livery of this name, or the first.
pub fn livery(car: &str, id: &str) -> &'static Livery {
    let l = liveries(car);
    l.iter().find(|l| l.id == id).unwrap_or(&l[0])
}

/// How a car is painted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub car: String,
    pub livery: String,
    pub number: u8,
}

impl Look {
    /// Repaints the picture of the bodywork.
    pub fn paint(&self, i: &mut Img) {
        let kit = &style(&self.car).paint;
        let livery = livery(&self.car, &self.livery);
        if !livery.swap.is_empty() {
            swap(&mut i.data, &kit.key, &livery.swap);
        }
        if self.number == kit.number {
            return;
        }
        let colour = |n: &str| {
            let [r, g, b] = livery.swap.get(n).unwrap_or(&kit.key[n]).parts();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let mut s = String::new();
        for [x, y, w, h] in &kit.blank {
            s += &format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/>"##, colour(&kit.paper));
        }
        for b in &kit.boards {
            let [x, y, w, h] = b.at;
            let (text, size) = (self.number.to_string(), b.size as f64);
            let wide = crate::render::ui::width_of(&text, size, 900.0, 100.0) as f32;
            let squeeze = f32::min(1.0, w * 0.94 / wide);
            s += &format!(
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/><g transform="translate({} {}) rotate({}) scale({squeeze} 1) skewX({}) translate(0 {})"><path d="{}" fill="{}"/></g>"##,
                colour(&b.paper),
                x + w / 2.0,
                y + h / 2.0,
                if b.upside { 180 } else { 0 },
                if b.slant { -12 } else { 0 },
                // Digits stand on their line; this puts their middle in the middle.
                b.size * 0.36,
                letters(&text, size, 900.0, 100.0, 0.5),
                colour(&b.ink),
            );
        }
        let doc = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{1}" viewBox="0 0 2048 {2}">{s}</svg>"##, i.w, i.h, 2048.0 * i.h as f32 / i.w as f32);
        let tree = usvg::Tree::from_str(&doc, &Default::default(), &Default::default()).expect("numbers");
        let mut over = tiny_skia::Pixmap::new(i.w, i.h).unwrap();
        resvg::render(&tree, Default::default(), &mut over.as_mut());
        for (to, o) in i.data.chunks_exact_mut(4).zip(over.data().chunks_exact(4)).filter(|x| x.1[3] > 0) {
            for c in 0..3 {
                to[c] = o[c].saturating_add((to[c] as u32 * (255 - o[3] as u32) / 255) as u8);
            }
        }
    }
}

/// Moves the colours of the first livery to those of another, and mixtures of two of them with them.
fn swap(px: &mut [u8], key: &IndexMap<String, Rgb>, new: &IndexMap<String, Rgb>) {
    const N: usize = 64;
    let f = |c: &Rgb| c.parts().map(f32::from);
    let from: Vec<[f32; 3]> = key.iter().map(|k| f(k.1)).collect();
    let by: Vec<[f32; 3]> = key
        .iter()
        .map(|k| {
            let (to, old) = (f(new.get(k.0).unwrap_or(k.1)), f(k.1));
            std::array::from_fn(|c| to[c] - old[c])
        })
        .collect();
    let mut table = vec![[0i16; 3]; N * N * N];
    for (i, out) in table.iter_mut().enumerate() {
        let m = [i / N / N, i / N % N, i % N].map(|v| v as f32 * 4.0 + 2.0);
        let mut best = (f32::MAX, 0, 0, 0.0);
        for a in 0..from.len() {
            for b in a..from.len() {
                let (p, e): ([f32; 3], [f32; 3]) = (from[a], std::array::from_fn(|c| from[b][c] - from[a][c]));
                let sq: f32 = e.iter().map(|v| v * v).sum();
                let dot: f32 = (0..3).map(|c| (m[c] - p[c]) * e[c]).sum();
                let t = if sq > 0.0 { (dot / sq).clamp(0.0, 1.0) } else { 0.0 };
                let off: f32 = (0..3).map(|c| (m[c] - p[c] - e[c] * t).powi(2)).sum();
                let off = off + if a == b { 0.0 } else { 60.0 };
                if off < best.0 {
                    best = (off, a, b, t);
                }
            }
        }
        let (off, a, b, t) = best;
        let w = (1.0 - off / 3600.0).max(0.0);
        *out = std::array::from_fn(|c| (w * (by[a][c] * (1.0 - t) + by[b][c] * t)) as i16);
    }
    for p in px.chunks_exact_mut(4) {
        let d = table[((p[0] >> 2) as usize * N + (p[1] >> 2) as usize) * N + (p[2] >> 2) as usize];
        for c in 0..3 {
            p[c] = (p[c] as i16 + d[c]).clamp(0, 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paint() {
        let look = |l: &str, number| Look { car: "halden".into(), livery: l.into(), number };
        let new = || Img { w: 2048, h: 2048, data: [194, 29, 2, 255].repeat(2048 * 2048) };
        let mut i = new();
        look("works", 27).paint(&mut i);
        assert!(i.data == new().data, "as it was");
        look("glacier", 27).paint(&mut i);
        assert!((0..3).all(|c| (i.data[c] as i32 - [15, 87, 180][c]).abs() < 6), "{:?}", &i.data[..3]);
        look("works", 44).paint(&mut i);
        let at = (320 * 2048 + 850) * 4;
        assert_eq!(i.data[at..at + 3], [243, 244, 241]);
        let dark = (313..435).flat_map(|y| (845..1081).map(move |x| (y * 2048 + x) * 4)).filter(|k| i.data[*k] < 40).count();
        assert!((3000..20000).contains(&dark), "{dark}");
    }
}
