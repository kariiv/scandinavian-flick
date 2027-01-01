// How much of the sun gets past trees and houses to the ground, once for a whole stage.
struct Tile { light: mat4x4f, at: vec4f, map: vec4f }
@group(0) @binding(0) var<uniform> T: Tile;
@group(0) @binding(1) var tFrom: texture_2d<f32>; // the light map of the woods with the height of the ground; or the next larger size
@group(0) @binding(2) var tDeep: texture_depth_2d;
@group(0) @binding(3) var sCmp: sampler_comparison;
@group(0) @binding(4) var sClamp: sampler;

@vertex fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2. - 1., 0., 1.);
}
@fragment fn fs_shade(@builtin(position) p: vec4f) -> @location(0) vec4f {
  // Several places in the square, so that edges are soft and nothing thin is missed.
  var s = 0.;
  for (var j = 0; j < 4; j++) {
    for (var i = 0; i < 4; i++) {
      let q = (floor(p.xy) + (vec2f(f32(i), f32(j)) + .5) / 4.) * T.at.zw;
      let h = textureSampleLevel(tFrom, sClamp, q * T.map.xy, 0.).a;
      let c = T.light * vec4f(T.at.x + q.x, h + .15, T.at.y + q.y, 1.);
      s += textureSampleCompareLevel(tDeep, sCmp, c.xy * vec2f(.5, -.5) + .5, c.z - .0002);
    }
  }
  return vec4f(s / 16.);
}
@fragment fn fs_less(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let most = vec2i(textureDimensions(tFrom)) - 1; let c = vec2i(p.xy) * 2; var s = vec4f(0.);
  for (var i = 0; i < 4; i++) { s += textureLoad(tFrom, min(c + vec2i(i & 1, i >> 1u), most), 0); }
  return s * .25;
}
