//! The packed files in `assets` hold what is in the original game's page.
use flick::render::glb::Model;
mod page;

#[test]
fn like_the_page() {
    let files = page::files();
    assert_eq!(files.len(), 24);
    std::thread::scope(|s| {
        for (name, b) in &files {
            s.spawn(move || match name.strip_suffix(".glb") {
                Some(_) => same(name, b),
                None => assert!(*b == flick::pack::open(&std::fs::read(page::place(name)).unwrap()).unwrap(), "{name}"),
            });
        }
    });
}
fn same(name: &str, b: &[u8]) {
    let [a, b] = [Model::read(b), Model::load(page::place(name))];
    let nodes = |m: &Model| m.nodes.iter().map(|n| (n.name.clone(), n.parent, n.world, n.mesh)).collect::<Vec<_>>();
    assert_eq!(nodes(&a), nodes(&b), "{name}");
    let mats = |m: &Model| m.mats.iter().map(|m| (m.name.clone(), m.color, m.base, m.normal, m.blend)).collect::<Vec<_>>();
    assert_eq!(mats(&a), mats(&b), "{name}");
    assert!(a.images.len() == b.images.len() && a.images.iter().zip(&b.images).all(|(a, b)| a.data == b.data), "{name}");
    assert_eq!(a.meshes.len(), b.meshes.len());
    let mut off = 0f32;
    for (a, b) in a.meshes.iter().flatten().zip(b.meshes.iter().flatten()) {
        assert!(a.idx == b.idx && a.mat == b.mat && a.verts.len() == b.verts.len(), "{name}");
        let axis = |c: usize| a.verts.iter().map(move |v| v.pos[c]);
        let long = (0..3).map(|c| axis(c).fold(f32::MIN, f32::max) - axis(c).fold(f32::MAX, f32::min)).fold(0.0, f32::max);
        for (a, b) in a.verts.iter().zip(&b.verts) {
            assert!(a.nrm == b.nrm && a.uv == b.uv && a.col == b.col, "{name}");
            for (a, b) in a.pos.iter().zip(b.pos) {
                off = off.max((a - b).abs());
                assert!((a - b).abs() <= long / 65535.0 * 0.6 + 2e-6, "{name}: {a} {b}");
            }
        }
    }
    println!("{name}: moved at most {off}");
}
