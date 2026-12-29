//! What the cars can be painted in, and their start numbers.
use crate::render::tex::Img;
use crate::render::ui::letters;
use resvg::{tiny_skia, usvg};

type Rgb = [u8; 3];
pub struct Livery {
    pub id: &'static str,
    pub name: &'static str,
    /// To show in the garage.
    pub colours: [u32; 3],
    /// New colours in place of those of the first livery.
    swap: &'static [(&'static str, Rgb)],
}
/// A place with a start number: x, y, width, height and size of the letters in a picture 2048 wide.
struct Board {
    at: [f32; 4],
    size: f32,
    ink: &'static str,
    paper: &'static str,
    slant: bool,
    upside: bool,
}
struct Kit {
    key: &'static [(&'static str, Rgb)],
    /// Already painted on.
    number: u8,
    paper: &'static str,
    liveries: [Livery; 3],
    boards: &'static [Board],
    blank: &'static [[f32; 4]],
}
const fn board(x: f32, y: f32, w: f32, h: f32, size: f32, ink: &'static str, paper: &'static str) -> Board {
    Board { at: [x, y, w, h], size, ink, paper, slant: false, upside: false }
}
const fn slant(b: Board) -> Board {
    Board { slant: true, ..b }
}

static HALDEN: Kit = Kit {
    key: &[
        ("red", [194, 29, 2]), ("navy", [9, 34, 49]), ("deep", [5, 24, 32]), ("blue", [18, 57, 81]),
        ("teal", [14, 189, 182]), ("teal2", [12, 90, 101]), ("orange", [255, 108, 44]), ("white", [243, 244, 241]),
    ],
    number: 27,
    paper: "white",
    liveries: [
        Livery { id: "works", name: "Works", colours: [0xc21d02, 0x092231, 0x0ebdb6], swap: &[] },
        Livery {
            id: "glacier",
            name: "Glacier",
            colours: [0x0f57b4, 0x101317, 0xffc400],
            swap: &[
                ("red", [15, 87, 180]), ("navy", [16, 19, 23]), ("deep", [9, 11, 14]), ("blue", [38, 44, 52]),
                ("teal", [255, 196, 0]), ("teal2", [120, 92, 8]), ("orange", [70, 160, 236]),
            ],
        },
        Livery {
            id: "moss",
            name: "Moss",
            colours: [0x17553a, 0x1f1f1d, 0xe0ac3a],
            swap: &[
                ("red", [23, 85, 58]), ("navy", [31, 31, 29]), ("deep", [17, 17, 16]), ("blue", [52, 53, 48]),
                ("teal", [224, 172, 58]), ("teal2", [104, 82, 34]), ("orange", [112, 160, 74]),
            ],
        },
    ],
    boards: &[
        board(845.0, 313.0, 236.0, 122.0, 138.0, "deep", "white"),
        board(937.0, 911.0, 236.0, 122.0, 138.0, "deep", "white"),
        board(988.0, 1315.0, 100.0, 50.0, 46.0, "deep", "white"),
        board(162.0, 1477.0, 178.0, 152.0, 118.0, "deep", "white"),
        slant(board(1578.0, 1811.0, 64.0, 32.0, 36.0, "white", "navy")),
        slant(board(1766.0, 1811.0, 64.0, 32.0, 36.0, "white", "navy")),
    ],
    blank: &[[149.0, 1502.0, 12.0, 104.0]],
};
static VESPER: Kit = Kit {
    key: &[
        ("yellow", [249, 178, 0]), ("navy", [30, 27, 96]), ("teal", [0, 158, 151]), ("red", [233, 61, 24]),
        ("white", [246, 245, 240]), ("black", [14, 14, 16]),
    ],
    number: 7,
    paper: "white",
    liveries: [
        Livery { id: "works", name: "Works", colours: [0xf9b200, 0x1e1b60, 0x009e97], swap: &[] },
        Livery {
            id: "aurora",
            name: "Aurora",
            colours: [0xeceae4, 0xa81420, 0x17264d],
            swap: &[("yellow", [236, 234, 228]), ("navy", [168, 20, 32]), ("teal", [23, 38, 77]), ("red", [246, 164, 10])],
        },
        Livery {
            id: "lagoon",
            name: "Lagoon",
            colours: [0x0d7c92, 0x141a26, 0xf09a1e],
            swap: &[("yellow", [13, 124, 146]), ("navy", [20, 26, 38]), ("teal", [240, 154, 30]), ("red", [240, 236, 226])],
        },
    ],
    boards: &[
        board(803.0, 358.0, 76.0, 76.0, 92.0, "black", "white"),
        board(1106.0, 969.0, 76.0, 76.0, 92.0, "black", "white"),
        board(1662.0, 716.0, 58.0, 56.0, 66.0, "black", "white"),
        board(1609.0, 777.0, 22.0, 17.0, 17.0, "white", "red"),
    ],
    blank: &[[928.0, 402.0, 26.0, 14.0], [1231.0, 1013.0, 26.0, 14.0]],
};
static TARN: Kit = Kit {
    key: &[
        ("orange", [200, 76, 11]), ("cream", [237, 225, 190]), ("brown", [57, 24, 14]), ("amber", [237, 157, 26]),
        ("black", [16, 16, 16]),
    ],
    number: 27,
    paper: "cream",
    liveries: [
        Livery { id: "works", name: "Works", colours: [0xc84c0b, 0xede1be, 0x39180e], swap: &[] },
        Livery {
            id: "pine",
            name: "Pine",
            colours: [0x123f2b, 0xede1be, 0xd9a52c],
            swap: &[("orange", [18, 63, 43]), ("brown", [14, 26, 20]), ("amber", [217, 165, 44])],
        },
        Livery {
            id: "harbour",
            name: "Harbour",
            colours: [0x5f93b8, 0xede1be, 0xc8421a],
            swap: &[("orange", [95, 147, 184]), ("brown", [22, 34, 58]), ("amber", [200, 66, 26])],
        },
    ],
    boards: &[
        board(950.0, 388.0, 140.0, 106.0, 126.0, "brown", "cream"),
        board(956.0, 969.0, 140.0, 106.0, 126.0, "brown", "cream"),
        Board { upside: true, ..board(346.0, 1318.0, 78.0, 47.0, 56.0, "brown", "cream") },
    ],
    blank: &[],
};

fn kit(car: &str) -> &'static Kit {
    match car {
        "vesper" => &VESPER,
        "tarn" => &TARN,
        _ => &HALDEN,
    }
}
pub fn liveries(car: &str) -> &'static [Livery; 3] {
    &kit(car).liveries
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
        let kit = kit(&self.car);
        let livery = livery(&self.car, &self.livery);
        if !livery.swap.is_empty() {
            swap(&mut i.data, kit.key, livery.swap);
        }
        if self.number == kit.number {
            return;
        }
        let colour = |n: &str| {
            let find = |l: &[(&str, Rgb)]| l.iter().find(|c| c.0 == n).map(|c| c.1);
            let [r, g, b] = find(livery.swap).or_else(|| find(kit.key)).unwrap();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let mut s = String::new();
        for [x, y, w, h] in kit.blank {
            s += &format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/>"##, colour(kit.paper));
        }
        for b in kit.boards {
            let [x, y, w, h] = b.at;
            let (text, size) = (self.number.to_string(), b.size as f64);
            let wide = crate::render::ui::width_of(&text, size, 900.0, 100.0) as f32;
            let squeeze = f32::min(1.0, w * 0.94 / wide);
            s += &format!(
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/><g transform="translate({} {}) rotate({}) scale({squeeze} 1) skewX({}) translate(0 {})"><path d="{}" fill="{}"/></g>"##,
                colour(b.paper),
                x + w / 2.0,
                y + h / 2.0,
                if b.upside { 180 } else { 0 },
                if b.slant { -12 } else { 0 },
                // Digits stand on their line; this puts their middle in the middle.
                b.size * 0.36,
                letters(&text, size, 900.0, 100.0, 0.5),
                colour(b.ink),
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
fn swap(px: &mut [u8], key: &[(&str, Rgb)], new: &[(&str, Rgb)]) {
    const N: usize = 64;
    let f = |c: Rgb| c.map(f32::from);
    let from: Vec<[f32; 3]> = key.iter().map(|k| f(k.1)).collect();
    let by: Vec<[f32; 3]> = key
        .iter()
        .map(|k| {
            let to = new.iter().find(|n| n.0 == k.0).map_or(k.1, |n| n.1);
            std::array::from_fn(|c| to[c] as f32 - k.1[c] as f32)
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
