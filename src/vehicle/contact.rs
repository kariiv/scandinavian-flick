//! Contact between the body box and an upright cylinder.
use crate::jsmath::clamp;

const SLICES: usize = 7;
const MAX: usize = 16;

#[derive(Clone)]
pub struct Contact {
    pub depth: f64,
    pub normal: [f64; 3],
    pub point: [f64; 3],
}

#[derive(Clone, Copy, Default)]
struct Plane {
    x: f64,
    y: f64,
    z: f64,
    /// Offset, shrunk by the rounding radius.
    k: f64,
    len: f64,
    /// Offset at the current slice height.
    c: f64,
}

fn inside(p: &[Plane], x: f64, z: f64, a: usize, b: usize) -> bool {
    p.iter().enumerate().all(|(i, q)| i == a || i == b || q.x * x + q.z * z <= q.c + 1e-9)
}

/// `m` is the body-to-world matrix by rows; the cylinder is relative to the centre of gravity.
#[allow(clippy::too_many_arguments)]
pub fn box_cylinder(
    m: &[f64; 9], lo: &[f64; 3], hi: &[f64; 3], cuts: &[[f64; 4]],
    x: f64, z: f64, y0: f64, y1: f64, radius: f64, round: f64,
) -> Option<Contact> {
    let reach = radius + round;
    let (mut mid, mut half) = (0.0, 0.0);
    let mut list = [Plane::default(); MAX];
    let mut n = 0;
    let mut add = |a: f64, b: f64, c: f64, d: f64| {
        let px = m[0] * a + m[1] * b + m[2] * c;
        let py = m[3] * a + m[4] * b + m[5] * c;
        let pz = m[6] * a + m[7] * b + m[8] * c;
        let len = (px * px + pz * pz).sqrt();
        list[n] = Plane { x: px, y: py, z: pz, k: d - round * len, len, c: 0.0 };
        n += 1;
    };
    for s in 0..3 {
        mid += (lo[s] + hi[s]) / 2.0 * m[3 + s];
        half += (hi[s] - lo[s]) / 2.0 * m[3 + s].abs();
        let e = |k: usize| if s == k { 1.0 } else { 0.0 };
        add(e(0), e(1), e(2), hi[s]);
        add(-e(0), -e(1), -e(2), -lo[s]);
    }
    for c in cuts {
        add(c[0], c[1], c[2], c[3]);
    }
    let p = &mut list[..n];
    let bottom = f64::max(mid - half, y0);
    let u = (f64::min(mid + half, y1) - bottom) / SLICES as f64;
    if u <= 0.0 {
        return None;
    }
    let (mut depth, mut nx, mut nz) = (0.0, 0.0, 0.0);
    let (mut first, mut found) = (0.0, false);
    let (mut fx, mut fz, mut from, mut to) = (0.0, 0.0, 0.0, 0.0);
    for s in 0..SLICES {
        let h = bottom + u * (s as f64 + 0.5);
        let (mut d, mut ax, mut az) = (9.0, 0.0, 0.0);
        let (mut cx, mut cz) = (x, z);
        let (mut clear, mut outside) = (false, false);
        for q in p.iter_mut() {
            q.c = q.k - q.y * h;
            if q.len < 0.001 {
                clear |= q.c < 0.0;
                continue;
            }
            let l = (q.c - q.x * x - q.z * z) / q.len;
            clear |= l < -reach;
            outside |= l < 0.0;
            if l < d {
                d = l;
                ax = -q.x / q.len;
                az = -q.z / q.len;
            }
        }
        if clear {
            continue;
        }
        if outside {
            // The axis is outside this slice: find the closest point on its outline.
            let mut best = 1e9;
            for a in 0..n {
                if best <= 1e8 {
                    break;
                }
                let q = p[a];
                let l = (q.c - q.x * x - q.z * z) / (q.len * q.len);
                if q.len < 0.001 || l >= 0.0 {
                    continue;
                }
                let (ox, oz) = (x + q.x * l, z + q.z * l);
                if inside(p, ox, oz, a, a) {
                    cx = ox;
                    cz = oz;
                    best = (ox - x) * (ox - x) + (oz - z) * (oz - z);
                }
            }
            if best > 1e8 {
                for a in 0..n {
                    for b in a + 1..n {
                        let (q, w) = (p[a], p[b]);
                        let det = q.x * w.z - q.z * w.x;
                        if det.abs() < 1e-6 {
                            continue;
                        }
                        let ox = (q.c * w.z - q.z * w.c) / det;
                        let oz = (q.x * w.c - q.c * w.x) / det;
                        let e = (ox - x) * (ox - x) + (oz - z) * (oz - z);
                        if e < best && inside(p, ox, oz, a, b) {
                            best = e;
                            cx = ox;
                            cz = oz;
                        }
                    }
                }
            }
            let c = best.sqrt();
            if c >= reach {
                continue;
            }
            d = reach - c;
            if c > 1e-6 {
                ax = (cx - x) / c;
                az = (cz - z) / c;
            }
        } else {
            d += reach;
        }
        if !found {
            found = true;
            first = h - u / 2.0;
            fx = cx;
            fz = cz;
        }
        if d > depth + 0.02 {
            from = h - u / 2.0;
        }
        if d > depth - 0.02 {
            to = h + u / 2.0;
        }
        if d > depth {
            depth = d;
            nx = ax;
            nz = az;
        }
    }
    let c = if depth > y1 - first {
        Contact { depth: y1 - first, normal: [0.0, 1.0, 0.0], point: [fx, y1, fz] }
    } else {
        Contact {
            depth,
            normal: [nx, 0.0, nz],
            point: [x + nx * radius, clamp(-0.05, from, to), z + nz * radius],
        }
    };
    (c.depth > 0.0).then_some(c)
}
