//! Every shader parses and validates; no graphics card needed.
use wgpu::naga::{front::wgsl, valid::*};

fn check(name: &str, source: &str) {
    let m = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    if let Err(e) = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&m) {
        panic!("{name}: {}", e.emit_to_string(source));
    }
}

#[test]
fn shaders() {
    let scene = include_str!("../src/render/scene.wgsl");
    check("scene.wgsl", scene);
    check("post.wgsl", include_str!("../src/render/post.wgsl"));
    check("dof.wgsl", include_str!("../src/render/dof.wgsl"));
    check("ui.wgsl", include_str!("../src/render/ui.wgsl"));
    let shared = scene.split("// ==== end").next().unwrap();
    check("fx.wgsl", &format!("{shared}{}", include_str!("../src/render/fx.wgsl")));
    check("air.wgsl", &format!("{shared}{}", include_str!("../src/render/air.wgsl")));
    check("car.wgsl", &format!("{shared}{}", include_str!("../src/render/car.wgsl")));
}
