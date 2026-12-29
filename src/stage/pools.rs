//! Where rain gathers on the road: in the ruts, along the edges and across hollows. The car, the
//! computer driver and the picture read the same depths, so a puddle is as deep as it looks. Dry
//! stages have them too, but nothing asks for them.
use super::noise::{gradient, Rng};
use super::{Kind, Stage};
use crate::jsmath::*;

/// Metres between the columns, and the number of columns, the road's middle in the middle one.
const ACROSS: f64 = 0.2;
const COLUMNS: usize = 49;
const MIDDLE: f64 = (COLUMNS / 2) as f64;
/// The deepest, metres: 255 in the map.
pub const DEEPEST: f64 = 0.06;
/// Shallower water is only a film: no tyre notices it and it does not look like a puddle.
pub const FILM: f64 = 0.005;

#[derive(Clone, Default)]
pub struct Pools {
    depth: Vec<[u8; COLUMNS]>,
}

impl Stage {
    /// Metres of water at a station, `d` metres to the right of the middle, when it rains.
    pub fn pool(&self, s: f64, d: f64) -> f64 {
        let c = d / ACROSS + MIDDLE;
        if s < 0.0 || c < 0.0 || c >= (COLUMNS - 1) as f64 {
            return 0.0;
        }
        let (i, j) = (s as usize, c as usize);
        let Some([a, b]) = self.pools.depth.get(i..i + 2) else { return 0.0 };
        let (u, v) = (s - i as f64, c - j as f64);
        let row = |r: &[u8; COLUMNS]| r[j] as f64 * (1.0 - v) + r[j + 1] as f64 * v;
        (row(a) * (1.0 - u) + row(b) * u) / 255.0 * DEEPEST
    }
}

/// The same pools lie on the road in both directions.
pub(super) fn lay(st: &Stage) -> Pools {
    let mut depth = vec![[0u8; COLUMNS]; st.n];
    let seed = if let super::Course::Real(r) = st.course { r.seed as u32 } else { super::FOREST_SEED } ^ 0x9001;
    let mut r = Rng::new(seed);
    let at = |s: usize| if st.reverse { st.n - 1 - s } else { s };
    let tar = st.kind() == Kind::Tarmac;
    // How far the road lies below its surroundings.
    let sag = |s: usize| {
        let y = |i: usize| st.y[at(i.min(st.n - 1))] as f64;
        (y(s.saturating_sub(28)) + y(s + 28)) / 2.0 - y(s)
    };
    let mut s = 30.0;
    loop {
        s += 9.0 + -(1.0 - r.next()).ln() * if tar { 34.0 } else { 24.0 };
        let i = s as usize;
        // Always as many draws, so that one pool more or less does not move the others.
        let [place, side, long, wide, deep, keep] = std::array::from_fn(|_| r.next());
        if i + 40 >= st.n {
            break;
        }
        let hollow = smooth(0.05, 0.9, sag(i));
        let k = at(i);
        // Water runs down a steep road, and the ford is water already.
        let steep = (st.y[at(i + 6)] as f64 - st.y[at(i - 6)] as f64).abs() / 12.0;
        if keep > 0.55 + 0.45 * hollow - 4.0 * (steep - 0.045).max(0.0) || st.wet[k] > 0.0 {
            continue;
        }
        let hw = st.hw[k] as f64;
        let way = if side < 0.5 { -1.0 } else { 1.0 };
        let (d, half, len, most) = if hollow > 0.55 && place < 0.45 {
            (0.0, hw + 0.4, 3.0 + 4.0 * long, 0.022 + 0.026 * deep)
        } else if place < 0.72 {
            (0.79 * way, 0.34 + 0.35 * wide, 1.5 + 5.5 * long * long, 0.012 + 0.026 * deep)
        } else {
            ((hw - 0.55) * way, 0.5 + 0.6 * wide, 1.8 + 5.0 * long, 0.016 + 0.034 * deep)
        };
        let most = most * (0.8 + 0.4 * hollow);
        for q in (s - len * 1.4) as usize..=(s + len * 1.4) as usize {
            let row = &mut depth[at(q)];
            for (c, v) in row.iter_mut().enumerate() {
                let x = (c as f64 - MIDDLE) * ACROSS;
                let e = (q as f64 - s) / len;
                let f = (x - d) / half;
                let rough = 0.45 * gradient(q as f64 * 0.41 + seed as f64 * 0.013, x * 0.9 + s);
                let w = most * (1.0 - smooth(0.25, 1.15, (e * e + f * f).sqrt() + rough));
                let w = w * (1.0 - smooth(hw - 0.25, hw + 0.15, x.abs()));
                let w = clamp(w / DEEPEST * 255.0, 0.0, 255.0) as u8;
                // Seen from the other end left is right.
                *v = (*v).max(w);
            }
        }
    }
    if st.reverse {
        depth.iter_mut().for_each(|r| r.reverse());
    }
    Pools { depth }
}
