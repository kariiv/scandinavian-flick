//! Buildings as the graphics card gets them, from their models in `assets/buildings`.
use super::glb::{Mat, Model, Node};
use super::tex::decode;
use crate::stage::homes::Home;
use std::collections::BTreeMap;

/// All of these in one model: what they are made of is there once.
pub fn model(homes: &[&'static Home]) -> Model {
    let mut out = Model { nodes: vec![], meshes: vec![], mats: vec![], images: vec![] };
    let read: Vec<Model> = std::thread::scope(|s| {
        let all: Vec<_> = homes.iter().map(|h| s.spawn(|| h.model())).collect();
        all.into_iter().map(|j| j.join().unwrap()).collect()
    });
    // Surfaces by name; those of another player's building may differ from ours.
    let mut from: BTreeMap<(String, u64), &Home> = BTreeMap::new();
    let mut wants: Vec<Option<(String, u64)>> = vec![];
    for (h, mut m) in homes.iter().zip(read) {
        let (images, meshes) = (out.images.len(), out.meshes.len());
        out.images.append(&mut m.images);
        let mats: Vec<usize> = m
            .mats
            .into_iter()
            .map(|mut x| {
                (x.base, x.normal) = (x.base.map(|i| i + images), x.normal.map(|i| i + images));
                let want = x.surface.clone().map(|s| (s, h.lender));
                if let Some(w) = &want {
                    from.entry(w.clone()).or_insert(h);
                }
                let same = |(o, w): (&Mat, &Option<_>)| *o == x && *w == want;
                out.mats.iter().zip(&wants).position(same).unwrap_or_else(|| {
                    out.mats.push(x);
                    wants.push(want);
                    wants.len() - 1
                })
            })
            .collect();
        for mut l in m.meshes {
            l.iter_mut().for_each(|p| p.mat = mats[p.mat]);
            out.meshes.push(l);
        }
        // In the file it may still have the name it had with its owner.
        out.nodes.extend(m.nodes.into_iter().map(|n| Node {
            name: format!("{}{}", h.name, n.name.find("_LOD").map_or("", |i| &n.name[i..])),
            mesh: n.mesh.map(|i| i + meshes),
            parent: None,
            world: n.world,
        }));
    }
    let first = out.images.len();
    out.images.extend(std::thread::scope(|s| {
        let all: Vec<_> = from.iter().flat_map(|((name, _), h)| ["", "_n"].map(|end| s.spawn(move || decode(&h.surface(name, end))))).collect();
        all.into_iter().map(|j| j.join().unwrap()).collect::<Vec<_>>()
    }));
    for (m, w) in out.mats.iter_mut().zip(&wants) {
        if let Some(i) = w.as_ref().and_then(|w| from.keys().position(|k| k == w)) {
            (m.base, m.normal) = (Some(first + i * 2), Some(first + i * 2 + 1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::glb::Vertex;
    use super::*;
    use crate::stage::homes::HOMES;
    use glam::Vec3;
    /// Every building is there in three sizes, faces outwards and is as large as the stage thinks.
    #[test]
    fn shapes() {
        let clock = std::time::Instant::now();
        let m = model(&HOMES.values().copied().collect::<Vec<_>>());
        println!("read in {:.0} ms", clock.elapsed().as_secs_f64() * 1e3);
        assert_eq!(m.nodes.len(), HOMES.len() * 3);
        for (h, n) in HOMES.values().zip(m.nodes.chunks(3)) {
            let mut count = vec![];
            for n in n {
                let mesh = &m.meshes[n.mesh.unwrap()];
                count.push(mesh.iter().map(|p| p.idx.len() / 3).sum::<usize>());
                let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
                for p in mesh {
                    for t in p.idx.chunks(3) {
                        let v: [&Vertex; 3] = std::array::from_fn(|i| &p.verts[t[i] as usize]);
                        let [a, b, c] = v.map(|v| Vec3::from(v.pos));
                        let n = (b - a).cross(c - a);
                        assert!(n.is_finite() && Vec3::from(v[0].nrm).is_normalized(), "{}", h.name);
                        assert!(n.length() < 1e-7 || n.normalize().dot(v[0].nrm.into()) > 0.98, "{}: a side looks inwards", h.name);
                        (lo, hi) = [a, b, c].iter().fold((lo, hi), |(l, h), p| (l.min(*p), h.max(*p)));
                    }
                }
                let round = h.body == crate::stage::homes::Body::Round;
                assert!(lo.x < -h.half[0] as f32 + 0.35 && hi.x > h.half[0] as f32 - 0.1, "{}: {lo} {hi}", h.name);
                assert!(round || hi.x < h.half[0] as f32 + 1.4, "{}: {lo} {hi}", h.name);
                assert!((hi.y - h.high as f32).abs() < 1.5, "{}: {hi}", h.name);
            }
            println!("{:18} {count:?} triangles", h.name);
            assert!(count[0] < 6000 && count[2] <= count[1] && count[1] <= count[0]);
        }
    }
}
