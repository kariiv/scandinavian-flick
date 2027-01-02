//! The light model of a tree or plant, cut from its detailed one while a stage loads: every leaf card and branch
//! stays where it is, with fewer triangles. So nothing jumps when one takes the place of the other.
use super::glb::Vertex;
use glam::Vec3;

/// How far parts of a tree may move, metres. About a pixel where its light model comes in.
pub const OFF: f32 = 0.05;
/// The same for the trees close by in half a window.
pub const FAIR: f32 = 0.02;

/// All cards and branches are grids whose points lie in the file row by row.
struct Grid {
    base: u32,
    wide: u32,
    high: u32,
    /// Its triangles go round the other way.
    turned: bool,
}
fn grid(idx: &[u32]) -> Option<Grid> {
    let (base, end) = (*idx.iter().min()?, *idx.iter().max()? + 1);
    let (points, tris) = (end - base, idx.len() as u32 / 3);
    (2..=points / 2).find_map(|wide| {
        let high = points / wide;
        let at = |i: u32| (((i - base) % wide) as i32, ((i - base) / wide) as i32);
        let fits = wide * high == points
            && tris == 2 * (wide - 1) * (high - 1)
            && idx.chunks(3).all(|t| {
                let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
                let near = |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs() < 2 && (p.1 - q.1).abs() < 2;
                near(a, b) && near(b, c) && near(c, a)
            });
        let [a, b, c] = [at(idx[0]), at(idx[1]), at(idx[2])];
        let turned = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) < 0;
        fits.then_some(Grid { base, wide, high, turned })
    })
}

/// The parts of a mesh: triangles that follow each other and share points.
fn parts(idx: &[u32]) -> Vec<&[u32]> {
    let (mut out, mut from, mut top) = (vec![], 0, 0);
    for (k, t) in idx.chunks(3).enumerate() {
        if k > 0 && t.iter().all(|i| *i > top) {
            out.push(&idx[from..k * 3]);
            from = k * 3;
        }
        top = top.max(*t.iter().max().unwrap());
    }
    out.push(&idx[from..]);
    out
}

/// `off`: how far a part may move, metres.
pub fn thin(v: &[Vertex], idx: &[u32], off: f32) -> (Vec<Vertex>, Vec<u32>) {
    let (mut out, mut tris) = (vec![], vec![]);
    for part in parts(idx) {
        let Some(g) = grid(part) else {
            let (lo, hi) = (*part.iter().min().unwrap(), *part.iter().max().unwrap());
            tris.extend(part.iter().map(|i| i - lo + out.len() as u32));
            out.extend_from_slice(&v[lo as usize..=hi as usize]);
            continue;
        };
        let cols: Vec<u32> = match g.wide {
            3 => vec![0, 2],
            // Round a thick branch, the first and the last being the same place.
            n if n > 8 => (0..n - 1).step_by(2).chain([n - 1]).collect(),
            n => (0..n).collect(),
        };
        let at = |r: u32, c: u32| &v[(g.base + r * g.wide + c) as usize];
        let pos = |r: u32, c: u32| Vec3::from(at(r, c).pos);
        // A row goes if those before and after it make the same shape without it.
        let same = |a: u32, b: u32| {
            (a + 1..b).all(|r| {
                let first = pos(a, cols[0]).distance(pos(b, cols[0])).max(1e-6);
                let t = (pos(a, cols[0]).distance(pos(r, cols[0])) / first).min(1.0);
                cols.iter().all(|c| pos(a, *c).lerp(pos(b, *c), t).distance(pos(r, *c)) < off)
            })
        };
        let mut rows = vec![0];
        while *rows.last().unwrap() < g.high - 1 {
            let a = *rows.last().unwrap();
            rows.push((a + 1..g.high).rev().find(|b| same(a, *b)).unwrap_or(a + 1));
        }
        let first = out.len() as u32;
        out.extend(rows.iter().flat_map(|r| cols.iter().map(|c| *at(*r, *c))));
        let n = cols.len() as u32;
        for r in 0..rows.len() as u32 - 1 {
            for c in 0..n - 1 {
                let a = first + r * n + c;
                let q = [a, a + 1, a + n, a + 1, a + n + 1, a + n];
                tris.extend(if g.turned { [q[0], q[2], q[1], q[3], q[5], q[4]] } else { q });
            }
        }
    }
    (out, tris)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::glb::Model;

    /// Every light tree keeps the size of the detailed one, and most of its leaves' surface, for fewer triangles.
    #[test]
    fn keeps_shape() {
        for f in ["birch", "pine", "spruce"] {
            let m = Model::load(format!("assets/veg/{f}.model"));
            for n in m.nodes.iter().filter(|n| n.name.ends_with("_LOD0") && !n.name.contains("sap")) {
                for p in &m.meshes[n.mesh.unwrap()] {
                    let (v, i) = thin(&p.verts, &p.idx, OFF);
                    let area = |v: &[Vertex], i: &[u32]| -> f32 {
                        let at = |k: u32| Vec3::from(v[k as usize].pos);
                        i.chunks(3).map(|t| (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).length() / 2.0).sum()
                    };
                    let size = |v: &[Vertex]| {
                        v.iter().fold((Vec3::MAX, Vec3::MIN), |b, v| (b.0.min(v.pos.into()), b.1.max(v.pos.into())))
                    };
                    let k = area(&v, &i) / area(&p.verts, &p.idx);
                    println!("{} {}: {} of {} triangles, {k:.2} of the surface", n.name, m.mats[p.mat].name, i.len() / 3, p.idx.len() / 3);
                    assert!((0.85..1.02).contains(&k) && i.len() < p.idx.len());
                    let (a, b) = (size(&v), size(&p.verts));
                    assert!(a.0.distance(b.0) < 0.2 && a.1.distance(b.1) < 0.2);
                    // Both face the same way.
                    let turn = |v: &[Vertex], i: &[u32]| {
                        let at = |k: u32| Vec3::from(v[k as usize].pos);
                        (at(i[1]) - at(i[0])).cross(at(i[2]) - at(i[0])).normalize()
                    };
                    assert!(turn(&v, &i).dot(turn(&p.verts, &p.idx)) > 0.5);
                }
            }
        }
    }
}
