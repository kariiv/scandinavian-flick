// Light between the car and the camera: shade in corners and under things, and sunbeams in the
// air. Worked out at half size, then put over the picture. Follows the shared part of scene.wgsl.
struct Air { a: vec4f, b: vec4f, c: vec4f } // haze per metre, reach, strength, exposure; pixels per metre at 1 m, near plane, beams; size of the picture (some systems do not tell the size of tDepth where it is not read)
@group(1) @binding(0) var tDepth: texture_multisampled_2d<f32>;
@group(1) @binding(9) var sNear: sampler;
fn deep(p: vec2i) -> f32 { return textureLoad(tDepth, p, 0).r; }
@group(1) @binding(1) var tA: texture_2d<f32>;
@group(1) @binding(2) var tB: texture_2d<f32>;
@group(1) @binding(3) var tC: texture_2d<f32>;
@group(1) @binding(4) var<uniform> A: Air;

const SLICES = 2; const STEPS = 4; const BEAM = 24;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2. - 1., 0., 1.); }
fn far(p: vec2i) -> f32 { return min(A.b.y / max(deep(p), 1e-9), 60000.); }
fn bayer4(p: vec2i) -> f32 { let x = p.x & 3; let y = p.y & 3; let v = x ^ y; return f32(((v & 1) << 3u) | ((y & 1) << 2u) | (v & 2) | ((y & 2) >> 1u)) * .0625; }
fn ray(p: vec2i) -> vec2f { let uv = (vec2f(p) * 2. + .5) / A.c.xy; return (uv * 2. - 1.) * vec2f(F.right.w, -F.up.w); }

// x: how far away; y: whether it is a leaf or grass. Those shade nothing: a blade would darken the ground beside it as if it were a wall, and flicker in the wind.
@fragment fn halfz(@builtin(position) at: vec4f) -> @location(0) vec4f { let p = min(vec2i(at.xy) * 2, vec2i(textureDimensions(tDepth)) - 1); return vec4f(far(p), step(.04, textureLoad(tA, p, 0).a), 0., 1.); }

fn P(q: vec2i) -> vec3f { return Q(q).xyz; }
fn Q(q: vec2i) -> vec4f { let p = clamp(q, vec2i(0), vec2i(textureDimensions(tA)) - 1); let t = textureLoad(tA, p, 0).rg; return vec4f(ray(p) * t.r, -t.r, t.g); }
@fragment fn shade_ao(@builtin(position) at: vec4f) -> @location(0) vec4f { // how much of the sky the picture itself hides
  let R = 1.1; let reach = 90.; let p = vec2i(at.xy); let c4 = Q(p); var c = c4.xyz; let z = -c.z; let px = min(R * A.b.x / z, 72.); if (z > reach || px < 1.6 || c4.w > .5) { return vec4f(1., z, 0., 1.); }
  let hs = vec2i(textureDimensions(tA)) - 1; var l = P(p - vec2i(1, 0)); var r = P(p + vec2i(1, 0)); var b = P(p + vec2i(0, 1)); var t = P(p - vec2i(0, 1));
  if (p.x == 0) { l = c + c - r; } if (p.x == hs.x) { r = c + c - l; } if (p.y == hs.y) { b = c + c - t; } if (p.y == 0) { t = c + c - b; }
  let dx = select(r - c, c - l, abs(l.z - c.z) < abs(r.z - c.z)); let dy = select(t - c, c - b, abs(b.z - c.z) < abs(t.z - c.z)); let n = normalize(cross(dx, dy)); let v = normalize(-c);
  // leaves and needles: the depth jumps on both sides, there is no surface to shade
  let jx = min(abs(l.z - c.z), abs(r.z - c.z)); let jy = min(abs(b.z - c.z), abs(t.z - c.z)); let leaf = smoothstep(.006, .03, min(jx, jy) / z);
  let jit = bayer4(p); let jit2 = bayer4(p.yx + vec2i(1, 2)); var vis = 0.; var torn = 0.; c += n * z * .0012;
  for (var i = 0; i < SLICES; i++) {
    let ph = (f32(i) + jit) * PI / f32(SLICES); let om = vec2f(cos(ph), sin(ph)); let d = vec3f(om, 0.); let ax = normalize(cross(d, v)); let od = d - dot(d, v) * v; let pn = n - ax * dot(n, ax);
    let pl = length(pn); let cn = clamp(dot(pn, v) / max(pl, 1e-4), 0., 1.); let g = sign(dot(od, pn)) * acos(cn); var acc = 0.;
    for (var s = 0; s < 2; s++) {
      let sg = select(1., -1., s == 0); let low = cos(g + sg * PI * .5); var h = low;
      for (var j = 0; j < STEPS; j++) {
        let q = (f32(j) + .15 + .85 * jit2) / f32(STEPS); let off = om * vec2f(1., -1.) * sg * max(q * q * px, f32(j) + 1.); let e4 = Q(p + vec2i(round(off))); if (e4.w > .5) { continue; } let e = e4.xyz - c; let L = max(length(e), 1e-4); torn += step(R * 1.3, abs(e.z));
        h = max(h, mix(low, dot(e, v) / L, clamp(1.6 - 1.6 * L / R, 0., 1.)));
      }
      var a = sg * acos(clamp(h, -1., 1.)); a = g + clamp(a - g, -PI * .5, PI * .5); acc += (cn + 2. * a * sin(g) - cos(2. * a - g)) * .25;
    }
    vis += acc * pl;
  }
  vis = clamp(vis / f32(SLICES), 0., 1.);
  // many samples far in front or behind: twigs, crowns, outlines; shading them only gives halos
  let w = (1. - .72 * leaf) * (1. - .85 * smoothstep(.12, .5, torn / f32(SLICES * STEPS * 2))) * smoothstep(reach, reach * .45, z) * smoothstep(1.6, 5., px); return vec4f(mix(1., vis, w), z, 0., 1.);
}
@fragment fn blur_ao(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let p = vec2i(at.xy); let s = vec2i(textureDimensions(tA)) - 1; let z = textureLoad(tA, p, 0).g; var a = 0.; var w = 0.;
  for (var j = -2; j < 2; j++) { for (var i = -2; i < 2; i++) { let q = textureLoad(tA, clamp(p + vec2i(i, j), vec2i(0), s), 0).rg; let k = max(1e-4, 1. - abs(q.g - z) / (.02 * z + .02)); a += q.r * k; w += k; } }
  return vec4f(a / w, z, 0., 1.);
}

@fragment fn beams(@builtin(position) at: vec4f) -> @location(0) vec4f { // sun on the dust, mist and frost in the air
  let p = vec2i(at.xy); let z = textureLoad(tA, p, 0).r; let q = ray(p); let v = F.fwd.xyz + F.right.xyz * q.x + F.up.xyz * q.y; let len = length(v); let d = v / len; let T = min(z * len, A.a.y); let mu = dot(d, F.sun.xyz);
  let ph = .085 + .34 * pow(max(mu, 0.), 6.) + .75 * pow(max(mu, 0.), 40.) + .05 * mu * mu; let jit = bayer4(p); var sum = 0.; var od = 0.; var t0 = 0.;
  // A short way through the air needs fewer steps for the same picture.
  let n = i32(ceil(f32(BEAM) * clamp(sqrt(T / A.a.y), .3, 1.)));
  for (var i = 0; i < n; i++) {
    let t1 = T * pow(f32(i + 1) / f32(n), 1.6); let t = mix(t0, t1, jit); let dt = t1 - t0; t0 = t1; let w = F.cam.xyz + d * t; var s = 1.;
    let a = (F.light0 * vec4f(w, 1.)).xyz; let b = (F.light1 * vec4f(w, 1.)).xyz; let g = abs(b.xy - F.shift.xy); let kb = max(g.x, g.y);
    if (max(abs(a.x), abs(a.y)) < .98 && a.z < 1.) { s = pcf(0, a.xy * vec2f(.5, -.5) + .5, a.z - .0004, false); }
    else {
      let c = canopyAt(w); let fr = mix(c.g, c.b, smoothstep(3., 15., w.y - c.a)); s = fr;
      if (kb < .9 && b.z < 1.) { s = mix(pcf(1, b.xy * vec2f(.5, -.5) + .5, b.z - .0008, false), fr, smoothstep(.74, .9, kb)); } s *= c.b;
    }
    let den = A.a.x * clamp(exp(-F.foga.y * (w.y - F.cam.y)), .25, 1.6) * (.12 + exp(-t * .022)); sum += s * den * dt * exp(-od - .5 * den * dt); od += den * dt;
  }
  return vec4f(min(F.fogs.rgb * A.a.z * ph * sum, vec3f(60.)), z);
}
@fragment fn blur_beams(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let p = vec2i(at.xy); let s = vec2i(textureDimensions(tA)) - 1; let z = textureLoad(tA, p, 0).a; var a = vec3f(0.); var w = 0.;
  for (var j = -2; j < 2; j++) { for (var i = -2; i < 2; i++) { let q = textureLoad(tA, clamp(p + vec2i(i, j), vec2i(0), s), 0); let k = max(1e-3, 1. - abs(q.a - z) / (.06 * z + .1)); a += q.rgb * k; w += k; } }
  return vec4f(a / w, z);
}

@fragment fn combine(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let p = vec2i(at.xy); var c = clamp(textureLoad(tA, p, 0).rgb, vec3f(0.), vec3f(4096.)); let z = far(p); let h = vec2f(p) * .5; let f = fract(h); let b = vec2i(h); let s = vec2i(textureDimensions(tB)) - 1;
  let q0 = min(b, s); let q1 = min(b + vec2i(1, 0), s); let q2 = min(b + vec2i(0, 1), s); let q3 = min(b + vec2i(1, 1), s);
  let a0 = textureLoad(tB, q0, 0).rg; let a1 = textureLoad(tB, q1, 0).rg; let a2 = textureLoad(tB, q2, 0).rg; let a3 = textureLoad(tB, q3, 0).rg;
  var w = vec4f((1. - f.x) * (1. - f.y), f.x * (1. - f.y), (1. - f.x) * f.y, f.x * f.y); w = (w + .002) / (abs(vec4f(a0.g, a1.g, a2.g, a3.g) - z) / z + .004); w /= w.x + w.y + w.z + w.w;
  // only the light of the sky may be hidden: bright, sunlit places take less of it
  let ao = dot(w, vec4f(a0.r, a1.r, a2.r, a3.r)); c *= mix(ao, 1., .65 * smoothstep(.12, .9, dot(c, vec3f(.2126, .7152, .0722)) * A.a.w));
  if (A.b.z > .5) { c += textureLoad(tC, q0, 0).rgb * w.x + textureLoad(tC, q1, 0).rgb * w.y + textureLoad(tC, q2, 0).rgb * w.z + textureLoad(tC, q3, 0).rgb * w.w; }
  return vec4f(c, 1.);
}
