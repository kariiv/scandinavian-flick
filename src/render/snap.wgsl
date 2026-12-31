// Takes the pictures of the trees that stand far away, of their own light models (see snap.rs).

struct Mat { color: vec4f, p: vec4f, q: vec4f } // as in scene.wgsl
@group(0) @binding(0) var sTile: sampler;
@group(1) @binding(0) var tBase: texture_2d<f32>;
@group(1) @binding(1) var tNorm: texture_2d<f32>;
@group(1) @binding(2) var<uniform> M: Mat;

struct In {
  @location(0) pos: vec3f, @location(1) nrm: vec3f, @location(2) uv: vec2f, @location(3) col: vec4f,
  @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f, @location(7) ex: vec4f, // rows of the view; ex: towards the camera
}
struct Out { @builtin(position) clip: vec4f, @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) col: vec4f, @location(4) v: vec3f }
@vertex fn vs_snap(i: In) -> Out {
  let h = vec4f(i.pos, 1.); var o: Out; o.clip = vec4f(dot(i.r0, h), dot(i.r1, h), dot(i.r2, h), 1.);
  o.p = i.pos; o.n = i.nrm; o.uv = i.uv; o.col = i.col; o.v = i.ex.xyz; return o;
}

// Colour; the way it faces, shade; how much of a leaf, how near.
struct Film { @location(0) c: vec4f, @location(1) n: vec4f, @location(2) k: vec4f }

fn facing(i: Out, ng: vec3f) -> vec3f {
  let m = textureSample(tNorm, sTile, i.uv).xy * 2. - 1.; let dpx = dpdx(i.p); let dpy = dpdy(i.p); let dux = dpdx(i.uv); let duy = dpdy(i.uv);
  let q1 = cross(dpy, ng); let q0 = cross(ng, dpx); let t = q1 * dux.x + q0 * duy.x; let b = q1 * dux.y + q0 * duy.y;
  let d = max(dot(t, t), dot(b, b)); if (d <= 0.) { return ng; }
  let k = 1. / sqrt(d); return normalize(t * k * m.x - b * k * m.y + ng * sqrt(max(.02, 1. - dot(m, m))));
}
@fragment fn fs_leaf(i: Out) -> Film {
  let t = textureSample(tBase, sTile, i.uv); let gn = normalize(cross(dpdx(i.p), dpdy(i.p))); let n = facing(i, normalize(i.n));
  if (t.a * smoothstep(.04, .22, abs(dot(gn, i.v))) < .4) { discard; }
  var o: Film; o.c = vec4f(t.rgb * M.color.rgb * (1. + (i.col.b - .5) * vec3f(.256, .16, .064)), 1.);
  o.n = vec4f(n * .5 + .5, i.col.r); o.k = vec4f(1., i.clip.z, 0., 1.); return o;
}
@fragment fn fs_bark(i: Out, @builtin(front_facing) front: bool) -> Film {
  var n = normalize(i.n); if (!front) { n = -n; } let b = facing(i, n); if (M.q.y > .5) { n = b; }
  let t = textureSample(tBase, sTile, i.uv).rgb; var alb = M.color.rgb; if (M.q.z > .5) { alb *= t; }
  let s = smoothstep(.34, .60, i.col.b * .9 + (dot(alb, vec3f(.33)) - .12) * .6) * step(.02, i.col.b); alb = mix(alb, vec3f(.80, .84, .90), s);
  var o: Film; o.c = vec4f(alb, 1.); o.n = vec4f(n * .5 + .5, i.col.r); o.k = vec4f(0., i.clip.z, 0., 1.); return o;
}

// Makes a picture smaller. What is empty stays black: whoever reads it divides by how full it is.
struct Step { src: vec2u, dst: vec2u, by: u32 }
@group(0) @binding(1) var<uniform> P: Step;
@group(0) @binding(2) var tC: texture_2d<f32>;
@group(0) @binding(3) var tN: texture_2d<f32>;
@group(0) @binding(4) var tK: texture_2d<f32>;
@vertex fn vs_less(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.); }
@fragment fn fs_less(@builtin(position) at: vec4f) -> Film {
  let q = (vec2u(at.xy) - P.dst) * P.by + P.src; let top = textureDimensions(tC) - 1u; var o: Film; let k = 1. / f32(P.by * P.by);
  for (var y = 0u; y < P.by; y++) { for (var x = 0u; x < P.by; x++) {
    let u = min(q + vec2u(x, y), top); o.c += textureLoad(tC, u, 0) * k; o.n += textureLoad(tN, u, 0) * k; o.k += textureLoad(tK, u, 0) * k;
  } }
  return o;
}
