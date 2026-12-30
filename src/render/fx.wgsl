// Particles, tyre marks and light in the air. Follows the shared part of scene.wgsl.

struct Weather { size: vec4f, off: vec4f, fall: vec4f } // size of the box and particle; offset, gain; velocity, kind
struct Fx { camv: vec4f, res: vec4f, gnd: vec4f, heads: vec4f, flash: vec4f, flashc: vec4f, wx: array<Weather, 2> } // camv.w: near plane, res: size, lens, beam, gnd.w: flame
@group(1) @binding(0) var tA: texture_2d<f32>;
@group(1) @binding(1) var tB: texture_2d<f32>;
@group(1) @binding(2) var tDepth: texture_multisampled_2d<f32>;
@group(1) @binding(9) var sNear: sampler;
fn deep(p: vec2i) -> f32 { return textureLoad(tDepth, p, 0).r; }
@group(1) @binding(3) var<uniform> X: Fx;

fn sceneZ(px: vec2f) -> f32 { return X.camv.w / max(deep(vec2i(px)), 1e-6); }
fn soft(px: vec2f, z: f32, range: f32) -> f32 { return sat((sceneZ(px) - z) / range); }
fn airShadow(p: vec3f) -> f32 {
  let c = canopyAt(p); let far = mix(c.g, c.b, smoothstep(3., 15., p.y - c.a));
  let a = (F.light0 * vec4f(p, 1.)).xyz; let b = (F.light1 * vec4f(p, 1.)).xyz; let g = abs(b.xy - F.shift.xy); let kb = max(g.x, g.y);
  if (max(abs(a.x), abs(a.y)) < .92) { return textureSampleCompareLevel(tShadow, sCmp, a.xy * vec2f(.5, -.5) + .5, 0, a.z - .0006); }
  if (kb < .9 && b.z < 1.) { return mix(textureSampleCompareLevel(tShadow, sCmp, b.xy * vec2f(.5, -.5) + .5, 1, b.z - .001), far, smoothstep(.72, .9, kb)); }
  return far;
}
fn phase(mu: f32, g: f32) -> f32 { return (1. - g * g) / pow(max(1. + g * g - 2. * g * mu, 1e-3), 1.5); }
fn skyAmb(p: vec3f) -> vec3f {
  let s = F.sun.xyz; return (skyTex(vec3f(0., 1., 0.), 6.) * .6 + skyTex(normalize(vec3f(s.x, .35, s.z)), 6.) * .2 + skyTex(normalize(vec3f(-s.x, .35, -s.z)), 6.) * .2) * ambientOpen(p, canopyAt(p));
}
fn lampAir(p: vec3f) -> vec3f { let f = p - X.flash.xyz; return lampLight(p).rgb + rearLight(p, vec3f(0.), 1.) * 3.14 + X.flashc.rgb / (dot(f, f) + .25); }
fn clip(p: vec3f) -> vec4f { return F.vp * vec4f(p, 1.); }
fn depthOf(p: vec3f) -> f32 { return dot(p - F.cam.xyz, F.fwd.xyz); }
fn quad(i: u32) -> vec2f { return vec2f(select(-1., 1., i == 1u || i == 2u || i == 4u), select(-1., 1., i == 2u || i == 4u || i == 5u)); }
fn least(d: f32) -> f32 { return d / (X.res.z * max(X.res.y, 540.) * .5); }

struct PuffOut {
  @builtin(position) clip: vec4f, @location(0) u: vec2f, @location(1) q: vec2f, @location(2) w: vec4f, @location(3) v: vec4f, @location(4) col: vec4f,
  @location(5) sun: vec3f, @location(6) amb: vec3f, @location(7) loc: vec3f, @location(8) fogc: vec4f, @location(9) k: vec3f,
}
@vertex fn vs_puff(@builtin(vertex_index) i: u32, @location(0) P: vec4f, @location(1) C: vec4f, @location(2) M: vec4f, @location(3) St: vec4f) -> PuffOut {
  var o: PuffOut; let cell = i / 6u; let q = (vec2f(f32(cell % 3u), f32(cell / 3u)) + quad(i % 6u) * .5 + .5) / 1.5 - 1.;
  let c = P.xyz; var V = c - F.cam.xyz; let dist = length(V); V /= max(dist, 1e-3);
  var R = F.right.xyz; R = normalize(R - V * dot(R, V)); let U = cross(R, V); var rot = M.x; let s = vec2f(dot(St.xyz, R), dot(St.xyz, U)); let sl = length(s);
  if (M.y > 5.5 && M.y < 6.5 && sl > .001) { rot = atan2(s.y, s.x); }
  let cr = cos(rot); let sr = sin(rot); let A = R * cr + U * sr; let B = U * cr - R * sr; var off = (A * q.x + B * q.y) * P.w;
  if (sl > .001) { let sd = (R * s.x + U * s.y) / sl; off += sd * dot(off, sd) / P.w * sl; }
  let p = c + off; o.clip = clip(p); let id = floor(M.y + .5);
  o.u = (vec2f(id % 4., floor(id / 4.)) + q * .985 * .5 + .5) * vec2f(.25, .5); o.q = q * .5 + vec2f(id * .37, M.x * .3);
  let S = F.sun.xyz; let l = vec3f(dot(S, A), dot(S, B), dot(S, -V)); o.w = vec4f(max(l, vec3f(0.)) * max(l, vec3f(0.)), 0.); o.v = vec4f(max(-l, vec3f(0.)) * max(-l, vec3f(0.)), 0.);
  let mu = dot(V, S); let ph = .8 * phase(mu, -.12) + .2 * phase(mu, .55) + .055 * phase(mu, .86); let sh = airShadow(c + off * .75); let sky = skyAmb(c);
  o.sun = C.rgb * F.sunc.rgb * .3183 * sh * M.w * ph; o.amb = C.rgb * sky; o.loc = C.rgb * lampAir(p) * .16;
  o.col = vec4f(C.rgb * (sky * .5 + F.sunc.rgb * max(S.y, .05) * .3183 * sh * .6) * X.gnd.rgb * .8, C.a);
  let T = exp(-fogOD(F.cam.xyz, c - F.cam.xyz, dist)); o.fogc = vec4f(fogIn(V) * (1. - T), T); o.k = vec3f(M.z, P.w, depthOf(p)); return o;
}
@fragment fn fs_puff(i: PuffOut) -> @location(0) vec4f {
  let n = textureSample(tNoise, sRep, i.q * .55 + i.k.x * .1); let n2 = textureSample(tNoise, sRep, i.q * 1.6 - i.k.x * .17); let u = i.u + (vec2f(n.r, n2.r) - .5) * vec2f(.035, .07) * (.35 + i.k.x);
  let a = textureSample(tA, sClamp, u); let b = textureSample(tB, sClamp, u); if (a.a < .004) { discard; }
  let er = i.k.x * .62; var al = smoothstep(er * .9, er * .9 + .55, a.a * (.55 + .3 * b.a + .3 * n.r + .18 * n2.r)) * a.a;
  al *= i.col.a * soft(i.clip.xy, i.k.z, i.k.y * .55 + .12); if (al < .0015) { discard; }
  let sun = dot(a.rgb, i.w.xyz) + dot(b.rgb, i.v.xyz); let c = i.sun * sun * 1.25 + i.amb * (.42 + .75 * a.g + .12 * b.g) * .8 + i.col.rgb * (.3 + b.g) + i.loc * (.45 + .7 * max(b.b, a.b));
  return vec4f((c * i.fogc.a + i.fogc.rgb) * al, al);
}

struct DotOut { @builtin(position) clip: vec4f, @location(0) u: vec2f, @location(1) c: vec4f, @location(2) k: vec3f }
@vertex fn vs_streak(@builtin(vertex_index) vi: u32, @location(0) P: vec4f, @location(1) Ve: vec4f, @location(2) C: vec4f) -> DotOut {
  var o: DotOut; let q = quad(vi); let c = P.xyz; var V = c - F.cam.xyz; let d = length(V); V /= max(d, 1e-3); let hot = C.a > 1.;
  var h = (Ve.xyz - X.camv.xyz * .85) * select(.0036, .0075, hot); h -= V * dot(h, V); var L = length(h); var dir = F.right.xyz; if (L > 1e-4) { dir = h / L; }
  let w = max(P.w, least(d) * .62); let thin = P.w / w; L = min(L, .5) + w; let side = normalize(cross(dir, V)); let p = c + dir * q.x * L + side * q.y * w; o.clip = clip(p); o.u = q; o.k = vec3f(L / w, depthOf(p), 0.);
  let mu = dot(V, F.sun.xyz); let shine = Ve.w; let sky = skyAmb(c); let near = smoothstep(.35, 1.1, d);
  let lit = C.rgb * (F.sunc.rgb * .3183 * airShadow(c) * (mix(.8, .35, shine) + shine * 5. * pow(max(mu, 0.), 6.) + shine * .9) + sky * mix(1., 1.4, shine) + lampAir(c) * .32 * (1. + shine));
  if (hot) { o.c = vec4f(C.rgb * (C.a - 1.) * mix(1., thin, .7), 0.) * near; } else { let a = C.a * clamp(thin * w / L * 1.7 + .06, 0., 1.) * mix(1., thin, .8); o.c = vec4f(lit * a, a) * near; }
  let T = exp(-fogOD(F.cam.xyz, c - F.cam.xyz, d)); o.c = vec4f(o.c.rgb * T + fogIn(V) * (1. - T) * o.c.a, o.c.a); return o;
}
@fragment fn fs_streak(i: DotOut) -> @location(0) vec4f {
  let x = max(abs(i.u.x) * i.k.x - (i.k.x - 1.), 0.); let r = x * x + i.u.y * i.u.y; if (r > 1.) { discard; }
  let a = (1. - r * r) * soft(i.clip.xy, i.k.y, .04); if (a < .003) { discard; } return i.c * a;
}

fn rnd(n: u32, k: u32) -> f32 { var i = (n * 374761393u) ^ (k * 668265263u) ^ 2147001325u; i = (i ^ (i >> 13u)) * 1274126177u; i = (i ^ (i >> 15u)) * 2246822519u; return f32((i ^ (i >> 16u)) >> 8u) / 16777216.; }
@vertex fn vs_air(@builtin(vertex_index) vi: u32, @builtin(instance_index) n: u32) -> DotOut {
  var o: DotOut; let which = n / 100000u; let W = X.wx[which]; let box = W.size.xyz; let kind = W.fall.w; let q = quad(vi); let t = F.cam.w;
  let s = vec4f(rnd(n, 0u), rnd(n, 1u), rnd(n, 2u), rnd(n, 3u)); let ctr = F.cam.xyz + F.fwd.xyz * box * .34; let ph = s.w * 6.283;
  var a = s.xyz * box + W.off.xyz * (.75 + .5 * s.w); a += vec3f(sin(t * (.8 + s.x) + ph), .4 * sin(t * 1.1 + ph * 2.), cos(t * (.7 + s.z) + ph)) * select(.35, .22, kind < .5);
  let g = a - ctr + box * .5; let c = g - floor(g / box) * box - box * .5 + ctr; var V = c - F.cam.xyz; let d = length(V); V /= max(d, 1e-3);
  let lc = (F.w2c * vec4f(c, 1.)).xyz; let inside = abs(lc.x) < F.body.x && lc.y > -.1 && lc.y < F.body.y && abs(lc.z) < F.body.z;
  let size = W.size.w * (.55 + .9 * s.w); let w = max(size, least(d) * .6); let thin = size / w; var st = (W.fall.xyz - X.camv.xyz) * .0038; st -= V * dot(st, V); var L = min(length(st), .9); var dir = F.right.xyz; if (L > 1e-4) { dir = st / L; }
  let e = abs(c - ctr) / (box * .5); let edge = smoothstep(1., .82, max(e.x, max(e.y, e.z))); let near = smoothstep(.45, select(1.1, 2.4, kind < .5), d);
  let sh = airShadow(c); let sky = skyAmb(c); let S = F.sun.xyz; let mu = max(dot(V, S), 0.); var lit = vec3f(0.); var al = 0.; var p = c;
  if (kind > 2.5) { // rain
    let sp = W.fall.xyz - X.camv.xyz; var h = sp * .011; h -= V * dot(h, V); L = min(length(h), .5) + w; if (L > w + 1e-4) { dir = normalize(h); }
    let side = normalize(cross(dir, V)); p = c + dir * q.x * L + side * q.y * w; o.k = vec3f(L / w, 0., 0.);
    lit = vec3f(.9, .96, 1.) * (sky * 1.25 + F.sunc.rgb * .3183 * sh * (.3 + 3. * pow(mu, 6.)) + lampAir(c) * .5); al = .27 * near * edge * thin;
  } else if (kind > 1.5) {
    let x = t * (1.5 + 2. * s.x) + ph; let b = t * (1. + 2. * s.z) + ph * 3.; let N = normalize(vec3f(-sin(x) * cos(b), .6 + .4 * sin(b), cos(x) * cos(b))); var A = vec3f(cos(x), sin(b) * .5, sin(x)); A = normalize(A - N * dot(A, N)); let B = cross(N, A);
    p = c + A * q.x * w * 1.6 + B * q.y * w + dir * dot(q, vec2f(.5)) * L * .4; let ns = abs(dot(N, S)); let alb = mix(vec3f(.42, .27, .05), vec3f(.3, .12, .03), s.y) * (.7 + .6 * s.z);
    lit = alb * (F.sunc.rgb * .3183 * sh * (.35 * ns + 1.2 * mu * ns + .25) + sky * .8); al = near * edge; o.k = vec3f(1., 0., 1.);
  } else {
    L += w; let side = normalize(cross(dir, V)); p = c + dir * q.x * L + side * q.y * w; o.k = vec3f(L / w, 0., 0.);
    if (kind < .5) { lit = vec3f(.92, .95, 1.) * (F.sunc.rgb * .3183 * sh * (.45 + 4.5 * pow(mu, 8.)) + sky * 1.05 + lampAir(c) * .62); al = .85 * near * edge * thin * thin * clamp(w / L * 2.2 + .16, 0., 1.); }
    else { let tw = .35 + .65 * pow(.5 + .5 * sin(t * (2. + 5. * s.x) + ph), 3.); lit = mix(vec3f(.75, .66, .5), vec3f(1., .97, .9), s.y) * (F.sunc.rgb * .3183 * sh * (.5 + 9. * pow(mu, 5.)) * tw + sky * .35); al = .55 * near * edge * thin * thin * clamp(w / L * 2. + .1, 0., 1.); }
  }
  al *= W.off.w; let T = exp(-fogOD(F.cam.xyz, c - F.cam.xyz, d)); o.c = vec4f(lit * al * T + fogIn(V) * (1. - T) * al, al); o.u = q; o.k.y = depthOf(p);
  o.clip = clip(p); if (inside || al < .002) { o.clip = vec4f(2., 2., 2., 1.); } return o;
}
@fragment fn fs_air(i: DotOut) -> @location(0) vec4f {
  if (i.k.z > .5) { let e = abs(i.u.y) - .85 * (1. - i.u.x * i.u.x) * (1. - .25 * i.u.x); if (e > 0.) { discard; } return i.c * (1. - smoothstep(-.15, 0., e)) * soft(i.clip.xy, i.k.y, .03) * (.75 + .25 * smoothstep(0., .12, abs(i.u.y))); }
  let x = max(abs(i.u.x) * i.k.x - (i.k.x - 1.), 0.); let r = x * x + i.u.y * i.u.y; if (r > 1.) { discard; }
  let a = (1. - r) * soft(i.clip.xy, i.k.y, .06); if (a < .003) { discard; } return i.c * min(a * 1.5, 1.);
}

@vertex fn vs_flame(@builtin(vertex_index) vi: u32, @location(0) P: vec4f, @location(1) D: vec4f) -> DotOut {
  var o: DotOut; let q = quad(vi); let V = normalize(P.xyz - F.cam.xyz); let d = D.xyz; let s = normalize(cross(d, V) + 1e-4); let e = 1. - abs(dot(normalize(d), V));
  o.u = q * .5 + .5; let p = P.xyz + d * (o.u.x * mix(.35, 1., e) - .08) + s * q.y * P.w; o.clip = clip(p); o.k = vec3f(D.w, depthOf(p), P.w); return o;
}
@fragment fn fs_flame(i: DotOut) -> @location(0) vec4f {
  let u = i.u; let t = i.k.x; let s = i.k.z; let n = textureSample(tNoise, sRep, vec2f(u.x * .5 - t * 1.6 + s * 7., u.y * .35 + s * 13.)).r; let m = textureSample(tNoise, sRep, vec2f(u.x * 1.4 - t * 3., u.y * .9 + s * 5.)).r;
  let y = abs(u.y - .5 + (n - .5) * .35 * u.x) * 2.; let w = mix(.42, .85, smoothstep(0., .45, u.x)) * (1. - smoothstep(.35, 1., u.x)) + .05;
  var b = (1. - smoothstep(w * .15, w, y)) * smoothstep(0., .06, u.x) * (1. - smoothstep(.45, 1., u.x + (m - .5) * .8 + t * .5)); b *= (1. - t) * soft(i.clip.xy, i.k.y, .08); if (b < .004) { discard; }
  var c = mix(vec3f(1., .22, .03), vec3f(1., .62, .2), smoothstep(.2, .7, b)); c = mix(c, vec3f(1., .92, .75), smoothstep(.65, 1., b)); c = mix(c, vec3f(.25, .45, 1.), (1. - smoothstep(0., .22, u.x)) * .7);
  return vec4f(c * b * b * X.gnd.w, 0.);
}

// The glare of a lamp, seen from its front.
struct GlowOut { @builtin(position) clip: vec4f, @location(0) u: vec2f, @location(1) c: vec3f, @location(2) z: f32 }
@vertex fn vs_glow(@builtin(vertex_index) vi: u32, @location(0) P: vec4f, @location(1) D: vec4f, @location(2) C: vec4f) -> GlowOut {
  var o: GlowOut; let q = quad(vi); let v = F.cam.xyz - P.xyz; let d = length(v); let k = max(dot(D.xyz, v / d), 0.); let head = P.w > 0.;
  let s = select(.20, .34, head) * (.6 + .4 * k) + d * select(.004, .010, head); let p = P.xyz + v / d * .22 + (F.right.xyz * q.x + F.up.xyz * q.y) * s;
  o.u = q; o.c = C.rgb * select(k * k, pow(k, 5.), head) * exp(-fogOD(F.cam.xyz, -v, d)); o.z = depthOf(p); o.clip = clip(p); if (d < .5 || k <= 0.) { o.clip = vec4f(2., 2., 2., 1.); } return o;
}
@fragment fn fs_glow(i: GlowOut) -> @location(0) vec4f {
  let r = length(i.u); if (r > 1.) { discard; } return vec4f(i.c * (exp(-r * r * 7.) * .5 + pow(1. - r, 3.) * .10) * soft(i.clip.xy, i.z, .05), 0.);
}

struct BeamOut { @builtin(position) clip: vec4f, @location(0) d: vec3f }
@vertex fn vs_beam(@builtin(vertex_index) i: u32) -> BeamOut {
  var o: BeamOut; let p = vec2f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1.); o.clip = vec4f(p, 0., 1.); o.d = F.fwd.xyz + F.right.xyz * p.x * F.right.w + F.up.xyz * p.y * F.up.w; return o;
}
@fragment fn fs_beam(i: BeamOut) -> @location(0) vec4f { // light of the head lamps on falling snow and mist
  let D = normalize(i.d); let mx = min(sceneZ(i.clip.xy) / max(dot(D, F.fwd.xyz), .05), 70.); let P = (F.lamps[0].xyz + F.lamps[2].xyz) * .5; let B = F.lamps[1].xyz;
  let dn = dot(D, B); let h = dot(P - F.cam.xyz, B); var t0 = 0.; var t1 = mx; if (abs(dn) > 1e-4) { let t = h / dn; if (dn > 0.) { t0 = max(t0, t); } else { t1 = min(t1, t); } }
  if (t1 <= t0) { discard; } var s = vec3f(0.); let j = fract(ign(i.clip.xy) + F.cam.w * 7.13);
  for (var k = 0; k < 14; k++) { let a = f32(k) / 14.; let b = f32(k + 1) / 14.; let ta = t0 + (t1 - t0) * a * a; let tb = t0 + (t1 - t0) * b * b; let p = F.cam.xyz + D * mix(ta, tb, j); let n = textureSampleLevel(tNoise, sRep, p.xz * .045 + F.cam.w * .02, 0.).r * .8 + .6; s += lampLight(p).rgb * n * (tb - ta) * smoothstep(.2, 2.5, length(p - P)); }
  return vec4f(min(s * X.res.w, vec3f(30.)), 0.);
}

struct BitIn { @location(0) p: vec3f, @location(1) n: vec3f, @location(2) P: vec4f, @location(3) S: vec4f, @location(4) R: vec4f, @location(5) C: vec4f, @location(6) Ve: vec4f }
struct BitOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) c: vec3f }
fn turn(v: vec3f, q: vec4f) -> vec3f { return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
@vertex fn vs_bit(i: BitIn) -> BitOut {
  var o: BitOut; var n = normalize(turn(i.n / max(i.S.xyz, vec3f(1e-4)), i.R)); if (min(i.C.x, i.C.z) > .7) { n = normalize(n + vec3f(0., 1.6, 0.)); }
  var p = turn(i.p * i.S.xyz, i.R); let rv = i.Ve.xyz - X.camv.xyz; let L = length(rv); if (L > .5) { let d = rv / L; let a = max(i.S.x, max(i.S.y, i.S.z)); p += d * dot(p, d) / max(a, 1e-4) * min(L * .0045, a * 2.2); }
  o.wp = p + i.P.xyz; o.n = n; o.c = i.C.rgb; o.clip = clip(o.wp); return o;
}
@fragment fn fs_bit(i: BitOut) -> @location(0) vec4f {
  var m: Lit; m.alb = i.c; m.n = normalize(i.n); m.wp = i.wp; m.rough = .9; m.metal = 0.; m.spec = 1.; m.ao = 1.; m.aoDirect = 1.; m.cover = canopyAt(i.wp); m.sh = sunShadow(i.wp, m.n, false, m.cover); return vec4f(fog(shade(m), i.wp), 1.);
}

struct MarkOut { @builtin(position) clip: vec4f, @location(0) p: vec3f, @location(1) t: vec3f, @location(2) f: f32, @location(3) d: vec2f }
@vertex fn vs_mark(@location(0) p: vec3f, @location(1) t: vec4f, @location(2) d: vec3f) -> MarkOut {
  var o: MarkOut; let v = p - F.cam.xyz; o.p = p; o.clip = clip(F.cam.xyz + v * (1. - .0012)); let w = i32(t.w) % 8; o.t = vec3f(t.x, t.y, t.z + 4. * floor(t.w / 8.));
  o.f = clamp((d.z + 1098. - X.heads[w]) / 275., 0., 1.) * (1. - smoothstep(60., 170., dot(v, F.fwd.xyz))); o.d = d.xy; return o;
}
@fragment fn fs_mark(i: MarkOut) -> @location(0) vec4f {
  let x = i.t.x; let y = i.t.y; let K = floor(i.t.z / 4. + .01); let vs = i.t.z - K * 4.; let px = max(fwidth(x), 1e-4); let py = fwidth(y);
  let n = textureSample(tNoise, sRep, i.p.xz * 1.9); let l = textureSample(tNoise, sRep, i.p.xz * .23); let st = textureSample(tNoise, sRep, vec2f(y * .22, x * 2.6)); if (i.f < .01) { discard; }
  let fine = 1. - smoothstep(.012, .03, max(px, py)); let hw = .098 + .035 * vs; let wob = (n.r - .5) * .022; let tyre = 1. - smoothstep(hw - .012 - px, hw + .014 + px, abs(x) + wob);
  let e = (abs(x) - hw - .03) / (.022 + .012 * vs + px); let ridge = exp(-e * e) * (.45 + .9 * n.g); let g = abs(fract(y / .056 + abs(x) * 6.) - .5) * 2.;
  let h = mix(.5, smoothstep(.4, .62, g) * step(.012, abs(x)) * (1. - smoothstep(hw - .01, hw + .01, abs(x))), fine * (1. - vs * .85)); let snow = K > 2.5 && K < 5.5; var dark = 0.; var relief = .5;
  if (snow) { dark = mix(.93, .8, smoothstep(.3, 1.2, K - 3.)) - .1 * vs; if (K < 4.5 && K > 3.5) { dark = 1.1; } relief = 1.; } else if (K > 5.5) { dark = .82 - .3 * vs; } else { dark = mix(.92, .76, clamp(vs * 1.1, 0., 1.)) + (l.g - .5) * .22 + (n.a - .5) * .14; }
  let smear = mix(1., .82 + .36 * st.a, vs * .9); var f = mix(1., dark * smear * (1. - (h - .5) * .16 * relief) * (.94 + .12 * n.g), tyre * (.55 + .45 * l.r + .3 * vs)); f *= 1. + ridge * select(.06, .08, snow) * (.4 + vs);
  let s = sign(x) * dot(normalize(vec3f(i.d.x, 1e-4, i.d.y)), F.sun.xyz) * (1. - F.sun.y); f *= 1. + relief * s * ridge * select(.28, .45, snow) * (.5 + .6 * vs) * (1. - smoothstep(.02, .06, px));
  let v = i.p - F.cam.xyz; let k = i.f * exp(-fogOD(F.cam.xyz, v, length(v))) * select(min(1., vs * .5 + select(.75, .35, K > 3.5 && K < 4.5)), smoothstep(0., .6, vs) * .85, K > 5.5);
  let c = mix(vec3f(1.), f * mix(vec3f(1.), select(vec3f(1., .975, .94), vec3f(.965, .99, 1.02), snow), tyre), k); return vec4f(clamp(c, vec3f(0.), vec3f(1.9)) * .5, 1.);
}

// ---- chips and marks of a crash ----
@group(1) @binding(4) var tWear: texture_2d<f32>;
fn hd(n: f32) -> f32 { return fract(sin(n * 91.345 + 7.13) * 47453.5453); }
fn hd2(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn chipKind(k: i32) -> vec4f { // roughness, metalness, own colour behind, lumpiness
  switch (k) {
    case 0: { return vec4f(.32, 0., 1., 0.); } case 1: { return vec4f(.55, 0., 0., 0.); } case 2: { return vec4f(.1, 0., 0., 0.); }
    case 3: { return vec4f(.38, .85, 0., .55); } case 4: { return vec4f(.06, 0., 0., 1.); } case 5: { return vec4f(.8, 0., 0., .3); }
    case 6: { return vec4f(.95, 0., 1., .25); } case 7: { return vec4f(.92, 0., 0., 1.); } case 8: { return vec4f(.98, 0., 0., 1.); }
    case 9: { return vec4f(.98, 0., 1., .8); } case 10: { return vec4f(.85, 0., 0., 1.); } case 11: { return vec4f(.88, 0., 0., .1); }
    case 12: { return vec4f(.75, 0., 0., 0.); } default: { return vec4f(.9, 0., 0., .2); }
  }
}
fn chipBack(k: i32) -> vec3f { switch (k) { case 0: { return vec3f(.17, .17, .165); } case 6: { return vec3f(.46, .29, .15); } case 9: { return vec3f(.075, .05, .032); } default: { return vec3f(0.); } } }
struct ChipIn { @location(0) p: vec3f, @location(1) f: vec2f, @location(2) P: vec4f, @location(3) S: vec4f, @location(4) R: vec4f, @location(5) C: vec4f, @location(6) V: vec4f }
struct ChipOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) c: vec3f, @location(2) m: vec3f }
@vertex fn vs_chip(i: ChipIn) -> ChipOut {
  var o: ChipOut; let kd = i32(i.C.a + .5); let kv = chipKind(kd); var S = i.S.xyz; let sd = i.P.w; let a0 = max(S.x, max(S.y, S.z)); let px = least(length(i.P.xyz - F.cam.xyz)) * .75; var keep = 1.; var a = a0;
  if (a0 < px) { keep = a0 / px; keep *= keep; S *= px / max(a0, 1e-5); a = px; } S.y = max(S.y, px * .22); // smaller than a pixel: fewer, not dimmer
  let lump = kv.w; let co = i.f.y; let h1 = hd(co + sd * 57.); let h2 = hd(co + 11. + sd * 83. + select(0., 5., i.f.x > .5 && i.p.y < 0.)); var q = i.p;
  if (co < 5.5) {
    let an = (hd(co + 23. + sd * 41.) - .5) * .95; let sn = sin(an); let cs = cos(an); let r = vec2f(cs * q.x - sn * q.z, sn * q.x + cs * q.z) * mix(.40 + .85 * h1, .62 + .5 * h2, lump) * mix(1., .86, lump);
    q = vec3f(r.x, q.y * mix(1., .35 + .6 * h2, lump), r.y);
  } else { q.y *= mix(1., 1.05, lump); }
  var t = q * S; t.y += (1. - lump) * (hd(sd * 31.) - .35) * .55 * (q.x * q.x * S.x + .4 * q.z * abs(q.z) * S.z) * i.S.w; t = turn(t, i.R);
  let rv = i.V.xyz - X.camv.xyz; let L = length(rv) * i.V.w; if (L > .5) { let d = rv / length(rv); t += d * dot(t, d) / max(a, 1e-5) * min(L * .0045, a * 2.5 + .01); } // a short exposure smears what is fast
  o.wp = t + i.P.xyz; if (a0 < 1e-6 || hd(sd * 17.) > keep) { o.wp = vec3f(0., -1e4, 0.); }
  let back = kv.z * step(.5, i.f.x); o.c = mix(i.C.rgb, chipBack(kd), back); o.m = vec3f(kv.x + .25 * back, kv.y, i.C.a); o.clip = clip(o.wp); return o;
}
@fragment fn fs_chip(i: ChipOut) -> @location(0) vec4f {
  var n = cross(dpdx(i.wp), dpdy(i.wp)); let l = length(n); n = select(vec3f(0., 1., 0.), n / l, l > 1e-12); if (dot(n, F.cam.xyz - i.wp) < 0.) { n = -n; }
  if (i.m.z > 9.5 && i.m.z < 10.5) { n = normalize(n * .45 + vec3f(0., 1., 0.)); } else if (i.m.z > 11.5) { n = normalize(n + vec3f(0., .5, 0.)); }
  var m: Lit; m.alb = i.c; m.n = n; m.wp = i.wp; m.rough = i.m.x; m.metal = i.m.y; m.spec = 1.; m.ao = 1.; m.aoDirect = 1.; m.cover = canopyAt(i.wp); m.sh = sunShadow(i.wp, n, false, m.cover); return vec4f(fog(shade(m), i.wp), 1.);
}

struct SpotOut { @builtin(position) clip: vec4f, @location(0) q: vec4f, @location(1) wp: vec3f, @location(2) n: vec3f, @location(3) @interpolate(flat) k: vec3f, @location(4) @interpolate(flat) c: vec3f }
@vertex fn vs_spot(@builtin(vertex_index) i: u32, @location(0) A: vec4f, @location(1) B: vec4f, @location(2) H: vec4f, @location(3) K: vec4f, @location(4) C: vec4f) -> SpotOut {
  var o: SpotOut; let p = quad(i); let hh = select(select(H.z, H.w, p.x < 0.), select(H.y, H.x, p.x < 0.), p.y < 0.);
  let al = vec3f(B.x, (H.y + H.z - H.x - H.w) * .25, B.y); let ac = vec3f(B.z, (H.z + H.w - H.x - H.y) * .25, B.w); var n = normalize(cross(ac, al) + vec3f(0., 1e-9, 0.)); if (n.y < 0.) { n = -n; }
  o.wp = A.xyz + vec3f(B.x * p.x + B.z * p.y, hh, B.y * p.x + B.w * p.y); o.n = n; o.q = vec4f(p, length(B.xy), length(B.zw)); o.k = vec3f(A.w, K.x, K.y); o.c = C.rgb; o.clip = clip(F.cam.xyz + (o.wp - F.cam.xyz) * (1. - .0014)); return o;
}
@fragment fn fs_spot(i: SpotOut) -> @location(0) vec4f {
  let kd = i.k.x; let sd = i.k.y; let q = i.q.xy; let sz = i.q.zw; let W = i.wp.xz; let snow = F.ground.w > .5; let us = f32(snow); let pxm = max(fwidth(W.x) + fwidth(W.y), 1e-4);
  let n1 = textureSample(tWear, sRep, W * 1.7 + sd); let n2 = textureSample(tWear, sRep, W * 7.3 + sd * 3.); let streak = textureSample(tWear, sRep, vec2f(q.x * sz.x * .22 + sd, q.y * sz.y * 9. + sd * 7.)).a; let r = length(q);
  var co = i.c; var hgt = 0.; var rg = .5; var al = 0.;
  if (kd < .5) { let e = .62 + .55 * (n1.r - .5) + .30 * (n2.r - .5); al = 1. - smoothstep(e - .10, e + .16, r); hgt = al * .002; rg = .10 + .35 * n2.g * (1. - us); al *= .9; }
  else if (kd < 1.5) { let w = .55 + .8 * (n1.r - .5) + .45 * (n2.r - .5); let x = abs(q.y); al = (1. - smoothstep(w - .15, w + .3, x)) * (1. - smoothstep(.8, 1., abs(q.x))) * smoothstep(.12, .42, n2.r * .5 + n1.g * .6); rg = .14 + .35 * n2.g; hgt = al * .001; al *= .85; }
  else if (kd < 2.5) {
    let x = q.y + (n1.r - .5) * .55 + (n2.r - .5) * .3; let a = abs(x) * (.8 + .5 * n1.g); let ch = n2.g * .6 + n2.r * .5; let groove = 1. - smoothstep(.20, .50, a); let e = (a - .62) / .16; let berm = exp(-e * e) * (.55 + ch); hgt = (berm * .55 - groove + (ch - .5) * .5) * min(sz.y, .16) * .55;
    al = clamp(groove * .95 + berm * .8 * smoothstep(.45, .8, ch), 0., 1.) * (1. - smoothstep(.78, 1., a)) * (1. - smoothstep(.92, 1.02, abs(q.x))); co *= mix(.8, select(.36, .8, snow), groove) * (.65 + .6 * ch); rg = .95;
  } else if (kd < 3.5) { al = smoothstep(.62, .86, streak) * (1. - smoothstep(.5, 1., abs(q.y))) * .75 * (1. - smoothstep(.85, 1., abs(q.x))); rg = .4; }
  else if (kd < 4.5) { let d = n2.b * .75 + n1.b * .5; al = max(smoothstep(.30 + r * .55, .42 + r * .6, d + .25 * n1.r), .55 * (1. - smoothstep(.15, 1., r + (n1.r - .5) * .9))) * (1. - smoothstep(.72, 1., r)); hgt = d * .008; co *= .7 + .6 * n2.g; rg = .97; }
  else if (kd < 5.5) {
    let g = W * 150. + n2.rg * 1.2; let f = floor(g); let cc = f - 511. * floor(f / 511.); let h = hd2(cc); let fine = 1. - smoothstep(.004, .011, pxm); let cover = .15 * (1. - smoothstep(.05, 1., r + (n1.r - .5) * .9)) * smoothstep(.30, .72, n2.g * .6 + n1.b * .5);
    al = mix(cover * .45, step(1. - cover, h) * (1. - smoothstep(.40, .62, length(fract(g) - .5))), fine); co *= mix(.62, .25 + 1.05 * hd2(cc + 7.), fine); rg = mix(.8, .16, fine);
  } else { let e = .60 + .55 * (n1.r - .5) + .16 * (n2.r - .5); let wet = 1. - smoothstep(e - .07, e + .07, r); al = max(wet * .86, (1. - smoothstep(e + .08, e + .30, r + .1 * n2.g)) * .55); hgt = n2.g * .0015 * (1. - wet); rg = mix(.6, .06, wet); }
  let dx = dpdx(i.wp); let dy = dpdy(i.wp); let hx = dpdx(hgt); let hy = dpdy(hgt); al *= i.k.z; if (al < .006) { discard; }
  var n = normalize(i.n); let r1 = cross(dy, n); let r2 = cross(n, dx); let dt = dot(dx, r1); n = normalize(abs(dt) * n - sign(dt) * (1. - smoothstep(.006, .03, pxm)) * (hx * r1 + hy * r2) + n * 1e-12);
  var m: Lit; m.alb = co; m.n = n; m.wp = i.wp; m.rough = rg; m.metal = 0.; m.spec = select(1., .38, kd > 5.5); m.ao = 1.; m.aoDirect = 1.; m.cover = canopyAt(i.wp); m.sh = sunShadow(i.wp, i.n, false, m.cover); return vec4f(fog(shade(m), i.wp), al);
}
