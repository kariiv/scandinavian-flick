//! The wipers. In the models they lie still as parts of the shell; here their pieces are found, so
//! that they can go over the windscreen when it rains. On the glass a place is (x, height over its
//! foot, stretched as in the shader); how far the glass lies back there is a curved sheet laid through it.
use super::glb::Model;
use glam::{Vec2, Vec3};
use std::collections::HashMap;

/// Pieces are told apart by the middle of their box: for each wiper its arm and its blade.
fn pieces(car: &str) -> &'static [[Vec3; 2]] {
    const HALDEN: [[Vec3; 2]; 1] = [[Vec3::new(0.075, 1.06, 0.682), Vec3::new(0.1, 1.105, 0.55)]];
    const VESPER: [[Vec3; 2]; 2] = [
        [Vec3::new(0.388, 0.948, 0.937), Vec3::new(0.273, 0.961, 0.898)],
        [Vec3::new(-0.161, 0.948, 0.962), Vec3::new(-0.262, 0.961, 0.9)],
    ];
    const TARN: [[Vec3; 2]; 2] = [
        [Vec3::new(0.373, 0.966, 0.553), Vec3::new(0.246, 0.983, 0.521)],
        [Vec3::new(-0.106, 0.985, 0.591), Vec3::new(-0.231, 0.983, 0.523)],
    ];
    match car {
        "halden" => &HALDEN,
        "vesper" => &VESPER,
        _ => &TARN,
    }
}
/// `kind[3]` of a vertex of the first wiper's arm; its blade, then the second's arm and blade follow.
pub const ARM: u8 = 20;

#[derive(Clone, Copy, Default, Debug)]
pub struct Wiper {
    pub pivot: Vec2,
    /// Direction it points to at rest, from upright towards the left of the car, and its length to the blade's middle.
    pub rest: f32,
    pub reach: f32,
    /// How far the blade must turn to lie along the arm, and half its length.
    pub turn: f32,
    pub half: f32,
}
#[derive(Clone, Default, Debug)]
pub struct Wipers {
    pub all: Vec<Wiper>,
    /// The glass: z = a + b x² + c y + d y² + e x² y.
    pub glass: [f32; 5],
}

/// The vertices that belong to wipers, by node, piece of its mesh and number.
pub fn find(m: &Model, car: &str, foot: f32, high: f32) -> (HashMap<(usize, usize), Vec<(usize, u8)>>, Wipers) {
    let mut marks: HashMap<(usize, usize), Vec<(usize, u8)>> = HashMap::new();
    let flat = |p: &Vec3| Vec2::new(p.x, (p.y - foot) / high);
    let want = pieces(car);
    let mut got: Vec<[Vec<Vec2>; 2]> = vec![Default::default(); want.len()];
    let mut glass = vec![];
    for (i, node) in m.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else { continue };
        let mut up = Some(i);
        let mut screen = false;
        while let Some(k) = up {
            screen |= ["windscreen", "glass_windscreen"].contains(&m.nodes[k].name.as_str());
            up = m.nodes[k].parent;
        }
        for (k, p) in m.meshes[mesh].iter().enumerate() {
            let mat = m.mats[p.mat].name.as_str();
            let at = || p.verts.iter().map(|v| node.world.transform_point3(v.pos.into())).collect::<Vec<_>>();
            if mat == "glass" && screen {
                glass.extend(at());
            }
            if mat != "rubber" && mat != "black_plastic" {
                continue;
            }
            let v = at();
            for (part, points) in split(&v, &p.idx) {
                let (lo, hi) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(v[*p]), b.max(v[*p])));
                for (w, pair) in want.iter().enumerate() {
                    for (b, c) in pair.iter().enumerate() {
                        if ((lo + hi) / 2.0).distance(*c) < 0.012 && part > 20 {
                            marks.entry((i, k)).or_default().extend(points.iter().map(|q| (*q, ARM + (w * 2 + b) as u8)));
                            got[w][b].extend(points.iter().map(|q| flat(&v[*q])));
                        }
                    }
                }
            }
        }
    }
    if glass.is_empty() || got.iter().any(|g| g.iter().any(|p| p.is_empty())) {
        return Default::default();
    }
    let mid = |p: &[Vec2]| {
        let (a, b) = p.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        (a + b) / 2.0
    };
    let all = got
        .iter()
        .map(|[arm, blade]| {
            let c = mid(blade);
            // The far end of the arm.
            let most = arm.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
            let end: Vec<Vec2> = arm.iter().copied().filter(|p| p.distance(c) > most - 0.012).collect();
            let pivot = mid(&end);
            let a = c - pivot;
            let rest = a.x.atan2(a.y);
            // The direction in which the blade is longest.
            let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
            for p in blade {
                let d = *p - c;
                (xx, xy, yy) = (xx + d.x * d.x, xy + d.x * d.y, yy + d.y * d.y);
            }
            let t = 0.5 * (2.0 * xy).atan2(xx - yy);
            let along = Vec2::new(t.cos(), t.sin());
            let half = blade.iter().map(|p| (*p - c).dot(along).abs()).fold(0.0, f32::max);
            let pi = std::f32::consts::PI;
            let turn = (rest - along.x.atan2(along.y) + pi / 2.0).rem_euclid(pi) - pi / 2.0;
            Wiper { pivot, rest, reach: a.length(), turn, half }
        })
        .collect();
    let glass: Vec<(Vec2, f32)> = glass.iter().map(|p| (flat(p), p.z)).collect();
    (marks, Wipers { all, glass: sheet(&glass) })
}

/// Pieces that hang together, with the number of their points.
fn split(v: &[Vec3], idx: &[u32]) -> Vec<(usize, Vec<usize>)> {
    fn root(u: &mut [usize], mut i: usize) -> usize {
        while u[i] != i {
            u[i] = u[u[i]];
            i = u[i];
        }
        i
    }
    let mut u: Vec<usize> = (0..v.len()).collect();
    let mut join = |a: usize, b: usize| {
        let (a, b) = (root(&mut u, a), root(&mut u, b));
        u[a] = b;
    };
    let mut same = HashMap::new();
    for (i, p) in v.iter().enumerate() {
        join(i, *same.entry((*p * 5000.0).round().to_array().map(|x| x as i32)).or_insert(i));
    }
    idx.chunks(3).for_each(|t| t[1..].iter().for_each(|k| join(t[0] as usize, *k as usize)));
    let mut all: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..v.len() {
        all.entry(root(&mut u, i)).or_default().push(i);
    }
    all.into_values().map(|p| (p.len(), p)).collect()
}

/// Least squares.
fn sheet(p: &[(Vec2, f32)]) -> [f32; 5] {
    let mut a = [[0.0f64; 6]; 5];
    for (q, z) in p {
        let (x, y) = (q.x as f64, q.y as f64);
        let b = [1.0, x * x, y, y * y, x * x * y];
        for i in 0..5 {
            for j in 0..5 {
                a[i][j] += b[i] * b[j];
            }
            a[i][5] += b[i] * *z as f64;
        }
    }
    for i in 0..5 {
        let top = (i..5).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap();
        a.swap(i, top);
        for j in 0..5 {
            if j != i && a[i][i] != 0.0 {
                let k = a[j][i] / a[i][i];
                let from = a[i];
                a[j].iter_mut().zip(from).for_each(|(v, f)| *v -= k * f);
            }
        }
    }
    std::array::from_fn(|i| (a[i][5] / a[i][i]) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn found() {
        for (car, foot, high, n) in [("halden", 0.93, 0.5, 1), ("vesper", 0.93, 0.62, 2), ("tarn", 0.9, 0.62, 2)] {
            let m = Model::load(format!("assets/cars/{car}.model"));
            let (marks, w) = find(&m, car, foot, high);
            println!("{car}: {} points, {w:?}", marks.values().map(|v| v.len()).sum::<usize>());
            assert_eq!(w.all.len(), n, "{car}");
            for w in &w.all {
                assert!((0.15..0.7).contains(&w.reach) && (0.15..0.5).contains(&w.half), "{car}: {w:?}");
            }
        }
    }
}
