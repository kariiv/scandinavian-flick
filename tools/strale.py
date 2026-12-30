"""Builds the Strale from the Tarn: the same shell, crash cloth and crash structure pulled into
another shape, the engine moved behind the seats, and new ends, lamps, wing and paint.

    cargo run --release --example car -- open DIR
    blender -b --factory-startup --python-exit-code 1 --python tools/strale.py -- DIR
    cargo run --release --example car -- pack DIR strale
"""
import json, os, sys
import numpy as np

import bmesh
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + '/tools')
from shape import Car, Part, Prim, RIGID  # noqa: E402

DIR = sys.argv[sys.argv.index('--') + 1]
car = Car(f'{DIR}/tarn.glb', f'{DIR}/tarn.skin.bin')
spec = json.load(open(f"{DIR}/tarn.damage.json"))
AXLE = 1.215


def ease(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def line(x, *knots):
    k = np.array(knots, float)
    y = np.interp(x, k[:, 0], k[:, 1])
    y = np.where(x < k[0, 0], x - k[0, 0] + k[0, 1], y)
    return np.where(x > k[-1, 0], x - k[-1, 0] + k[-1, 1], y)


def level(x, *knots):
    """The same, but level past the ends."""
    k = np.array(knots, float)
    return np.interp(x, k[:, 0], k[:, 1])


# ---- the shape ----

def body(p):
    """Where a point of the Tarn's shell goes."""
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    a = np.abs(x)
    # Along the car: the cabin moves forward between the wheels, which stay.
    up = ease(.72, .93, y)
    low = line(z, (-2.06, -1.99), (-1.65, -1.62), (-.83, -.83), (-.66, -.5), (.49, .65), (.83, .84), (1.62, 1.62), (1.88, 1.9))
    high = line(z, (-2.06, -1.99), (-1.6, -1.47), (-1.33, -1.06), (-.83, -.64), (-.66, -.5), (.49, .66), (.6, .82), (.9, 1.),
                (1.215, 1.235), (1.62, 1.62), (1.88, 1.9))
    zz = low + (high - low) * up
    # Up: a low roof, and a nose that falls away.
    side = ease(.40, .64, a)
    was = level(z, (-2.05, .915), (-1.4, .955), (.5, .95), (.85, .93), (1.25, .9), (1.55, .855), (1.75, .81), (1.88, .775))
    was = was - side * level(z, (-1.4, .015), (.5, .05), (1.25, .05), (1.55, .045), (1.8, .03))
    mid = level(z, (-2.05, .885), (-1.4, .9), (-1., .87), (.4, .87), (.6, .865), (.85, .835), (1.25, .745), (1.55, .675), (1.75, .635), (1.88, .61))
    edge = level(z, (-2.05, .89), (-1.215, .905), (-.6, .85), (.5, .845), (.85, .845), (1.215, .83), (1.45, .775), (1.65, .715), (1.88, .625))
    now = mid + (edge - mid) * side
    # Below this nothing moves: the arches stay where the wheels are.
    arch = np.maximum(ease(.62, .45, np.abs(z - AXLE)), ease(.62, .45, np.abs(z + AXLE))) * ease(.4, .55, a)
    keep = .28 + .40 * arch
    keep = np.minimum(keep, now - .05)
    t = np.clip((y - keep) / np.maximum(was - keep, .01), 0, None)
    yy = np.where(y < keep, y, keep + (now - keep) * t)
    roof = now + (y - was) * level(z, (-1.35, .72), (-.8, .79), (.5, .79), (.7, 1.))
    yy = np.where(y > was, roof, yy)
    # Across: wider everywhere below the glass, and much wider over the wheels.
    f = ease(.70, .90, zz) * ease(1.93, 1.55, zz)
    r = ease(-.60, -.86, zz) * ease(-2.02, -1.55, zz) * .8 + .2 * ease(-.60, -.86, zz)
    dx = .025 + .075 * f + .095 * r
    dx = dx * ease(.28, .60, a) * (1 - .35 * ease(.72, .95, y)) * (1 - .75 * ease(.95, 1.1, y))
    return np.stack([x + np.sign(x) * dx, yy, zz], 1)


def crew(p, k=.91):
    """The crew sits lower and further forward."""
    return np.stack([p[:, 0], .235 + (p[:, 1] - .24) * k, -.38 + (p[:, 2] + .38) * k + .15], 1)


def inside(p):
    """Seats go with the crew; what reaches the walls goes with the shell."""
    w = np.maximum(ease(.55, .68, np.abs(p[:, 0])), ease(.30, .58, p[:, 2]))
    w = np.maximum(w, ease(1.12, 1.24, p[:, 1]))[:, None]
    q = body(p)
    return crew(p) * (1 - w) + q * w


def shift(x=0., y=0., z=0.):
    return lambda p: p + np.array([x, y, z])


HUBS = {'F': (.755, .305, AXLE), 'R': (.765, .305, -AXLE)}
ENGINE = shift(z=-2.09, y=.01)
TANK = shift(z=2.66)


def bend(p, n, f):
    """Points and normals through a shape."""
    e = 2e-3
    d = np.stack([(f(p + e * a) - f(p - e * a)) / (2 * e) for a in np.eye(3)], 2)  # d[:, i, k] = dq_i / dp_k
    m = np.linalg.solve(np.transpose(d, (0, 2, 1)) + 1e-6 * np.eye(3), n[:, :, None])[:, :, 0]
    m = m / np.maximum(np.linalg.norm(m, axis=1, keepdims=True), 1e-9)
    return f(p), np.where(np.isfinite(m).all(1, keepdims=True), m, n)


def finer(s, most=.07):
    """Long triangles in more pieces, so that they can bend. The same edge is cut alike everywhere."""
    for p in s['prims']:
        for _ in range(4):
            t = p.idx.reshape(-1, 3)
            e = np.stack([t, np.roll(t, -1, 1)], 2)
            long = np.linalg.norm(p.p[e[..., 0]] - p.p[e[..., 1]], axis=2) > most
            if not long.any() or len(p.p) > 50000:
                break
            key = np.sort(e[long], 1)
            pairs, at = np.unique(key, axis=0, return_inverse=True)
            mid = np.full(long.shape, -1)
            mid[long] = len(p.p) + at.reshape(-1)
            a, b = pairs.T
            n = p.n[a] + p.n[b]
            p.p, p.n = np.concatenate([p.p, (p.p[a] + p.p[b]) / 2]), np.concatenate([p.n, n])
            p.uv, p.col = np.concatenate([p.uv, (p.uv[a] + p.uv[b]) / 2]), np.concatenate([p.col, (p.col[a] + p.col[b]) / 2])
            for k in ('part', 'node', 'flag'):
                v = getattr(p, k)
                setattr(p, k, np.concatenate([v, v[a]]))
            out = []
            for (i, j, k), (x, y, z) in zip(t.tolist(), mid.tolist()):
                # Corners and cuts in order; a fan from a corner between two cuts, or from a cut.
                q = [v for v in (i, x, j, y, k, z) if v >= 0]
                if len(q) == 6:
                    out += [i, x, z, x, j, y, y, k, z, x, y, z]
                elif len(q) == 5:
                    c = i if y < 0 and x >= 0 and z >= 0 else j if z < 0 else k
                    o = q[q.index(c):] + q[:q.index(c)]
                    out += [o[0], o[1], o[4], o[1], o[2], o[3], o[1], o[3], o[4]]
                elif len(q) == 4:
                    c = next(v for v in (x, y, z) if v >= 0)
                    o = q[q.index(c):] + q[:q.index(c)]
                    out += [o[0], o[1], o[2], o[0], o[2], o[3]]
                else:
                    out += [i, j, k]
            p.idx = np.array(out)
        cloth = (p.flag == 0) & (p.part >= 0)
        for k in np.unique(p.part[cloth]):
            w = np.where(cloth & (p.part == k))[0]
            p.node[w] = closest(car.parts[car.order[k]].x, p.p[w])


def closest(x, p):
    out = np.zeros(len(p), int)
    for i in range(0, len(p), 2000):
        out[i:i + 2000] = ((p[i:i + 2000, None] - x[None]) ** 2).sum(2).argmin(1)
    return out


def rule(name):
    """How a part or place is moved, by its name."""
    name = name.removesuffix('_geo').removesuffix('_hub')
    if name.startswith(('wheel_', 'brake_')):
        was = car.spot('wheel_' + name[6:])['at']
        h = np.array(HUBS[name[6]]) * [np.sign(was[0]), 1, 1]
        return lambda p: p - was + h
    if name in ('engine', 'gearbox', 'airbox'):
        return ENGINE
    if name == 'fuel_cell':
        return TANK
    if name.startswith(('driver', 'codriver', 'steering', 'needle', 'cam_driver')) and name != 'driveshaft':
        return crew
    if name == 'lamp_pod' or name.startswith('pod_'):
        return shift(y=.0, z=.02)
    if name == 'interior':
        return inside
    return body


GONE = ['lamp_HL', 'lamp_HR', 'lamp_TL', 'lamp_TR', 'exhaust', 'driveshaft']
for g in GONE:
    car.drop(g)
    for s in car.spots:
        if s['name'] in (g, g + '_geo'):
            s['name'] = ''


def strip(place, *mats):
    s = car.spot(place)
    s['prims'] = [p for p in s['prims'] if car.name[p.mat] not in mats]


strip('bumper_F_geo', 'chrome', 'black_plastic', 'cabin', 'lamp_amber', 'rubber')
strip('bumper_R_geo', 'chrome', 'black_plastic', 'cabin', 'rubber')
strip('boot_geo', 'chrome')
for s in 'LR':
    strip(f'fender_F{s}_geo', 'chrome')
    strip(f'quarter_{s}_geo', 'chrome')
# The old filler cap: the tank is in the nose now.
for p in car.spot('quarter_R_geo')['prims']:
    if car.name[p.mat] == 'metal':
        p.keep((p.flag == RIGID)[p.idx.reshape(-1, 3)].all(1) & (p.p[p.idx.reshape(-1, 3)][..., 1].max(1) < .74))
moves = {s['name']: rule(s['name']) for s in car.spots}
for s in car.spots:
    f = moves[s['name']]
    if f is body and s['prims']:
        finer(s)
    for p in s['prims']:
        p.p, p.n = bend(p.p, p.n, f)
    s['at'] = f(s['at'][None])[0]
for p in car.parts.values():
    p.x, p.n = bend(p.x, p.n, rule(p.name))

# The sheet inside the sills stays inside.
for s in car.spots:
    if s['name'].startswith(('cell_geo', 'quarter_')):
        for p in s['prims']:
            if car.name[p.mat] == 'primer':
                x, y, z = p.p.T
                k = ease(.62, .70, np.abs(x)) * ease(-.98, -.84, z) * ease(-.36, -.5, z) * ease(.44, .36, y)
                p.p = p.p - np.stack([np.sign(x) * k * .02, -k * .006, 0 * x], 1)

# ---- new parts ----

GOLD = [.62, .40, .10, 1]
next(m for m in car.mats if m['name'] == 'rim')['pbrMetallicRoughness']['baseColorFactor'] = GOLD
BLACK = car.name.index('black_plastic')
for s in car.spots:
    # Black where the old car had chrome.
    if s['name'] in ('cell_geo', 'door_L_geo', 'door_R_geo', 'mirror_L_geo', 'mirror_R_geo'):
        for p in s['prims']:
            if car.name[p.mat] == 'chrome':
                p.mat = BLACK


def tree(*places):
    v, f, o = [], [], 0
    for n in places:
        for p in car.spot(n + '_geo')['prims']:
            if car.name[p.mat] == 'paint':
                v += p.p.tolist()
                f += (p.idx.reshape(-1, 3) + o).tolist()
                o += len(p.p)
    return BVHTree.FromPolygons(v, f)


SHELL = tree('bumper_F', 'bumper_R', 'boot', 'quarter_L', 'quarter_R', 'fender_FL', 'fender_FR', 'bonnet')


def hit(o, d):
    h = SHELL.ray_cast(Vector(o), Vector(d))
    return None if h[0] is None else np.array(h[0])


SWATCH = (.971, .635)


def add(place, mat, v, faces, own=None, rigid=False, ao=.9, sharp=35., uv=SWATCH):
    """Puts a piece on a part: corners, faces, and the part whose cloth it follows."""
    v = np.array(v, float)
    tri = np.array([t for f in faces for t in ((f[0], f[k], f[k + 1]) for k in range(1, len(f) - 1))])
    a, b, c = v[tri[:, 0]], v[tri[:, 1]], v[tri[:, 2]]
    fn = np.cross(b - a, c - a)
    ok = np.linalg.norm(fn, axis=1) > 1e-10
    tri, fn = tri[ok], fn[ok]
    u = fn / np.linalg.norm(fn, axis=1, keepdims=True)
    at = {}
    for i, t in enumerate(tri):
        for k in t:
            at.setdefault(int(k), []).append(i)
    p, n, idx, seen = [], [], [], {}
    for i, t in enumerate(tri):
        for k in t:
            near = [q for q in at[int(k)] if u[q] @ u[i] > np.cos(np.radians(sharp))]
            m = fn[near].sum(0)
            m = m / np.linalg.norm(m)
            key = (int(k), *np.round(m, 2))
            if key not in seen:
                seen[key] = len(p)
                p.append(v[k])
                n.append(m)
            idx.append(seen[key])
    p, n = np.array(p), np.array(n)
    own = own or place
    part = car.parts[own]
    q = Prim(car.name.index(mat), p, n, np.tile(uv, (len(p), 1)), np.tile([ao, ao, ao, 1.], (len(p), 1)), np.array(idx),
             np.full(len(p), car.order.index(own)),
             np.full(len(p), closest(part.x, p.mean(0)[None])[0]) if rigid else closest(part.x, p), np.full(len(p), RIGID if rigid else 0))
    # One list for each material keeps the car quick to draw.
    s = car.spot(place + '_geo')
    for o in s['prims']:
        if o.mat == q.mat:
            q.idx = q.idx + len(o.p)
            for k in ('p', 'n', 'uv', 'col', 'part', 'node', 'flag', 'idx'):
                setattr(o, k, np.concatenate([getattr(o, k), getattr(q, k)]))
            return
    s['prims'].append(q)


def cube(lo, hi, cut=.004, move=None):
    """A box with its edges taken off."""
    b = bmesh.new()
    bmesh.ops.create_cube(b, size=1)
    lo, hi = np.array(lo, float), np.array(hi, float)
    for v in b.verts:
        v.co = Vector((lo + hi) / 2 + np.array(v.co) * (hi - lo))
    if cut:
        bmesh.ops.bevel(b, geom=b.edges[:], offset=min(cut, (hi - lo).min() * .45), segments=2, profile=.5, affect='EDGES')
    v = np.array([v.co for v in b.verts])
    b.verts.index_update()
    f = [[x.index for x in q.verts] for q in b.faces]
    b.free()
    return (v if move is None else move(v)), f


def tilt(at, deg, axis=0):
    a = np.radians(deg)
    r = {0: [[1, 0, 0], [0, np.cos(a), -np.sin(a)], [0, np.sin(a), np.cos(a)]],
         1: [[np.cos(a), 0, np.sin(a)], [0, 1, 0], [-np.sin(a), 0, np.cos(a)]]}[axis]
    return lambda v: (v - at) @ np.array(r).T + at


def loft(rows, closed=True, caps=True):
    """Rows of points, joined: outside on the left of the direction in which each row goes."""
    k = len(rows[0])
    v = np.concatenate(rows)
    f = []
    for i in range(len(rows) - 1):
        for j in range(k if closed else k - 1):
            a, b = i * k + j, i * k + (j + 1) % k
            f.append([a, b, b + k, a + k])
    if caps:
        f += [list(range(k))[::-1], list(range(len(v) - k, len(v)))]
    return v, f


def outward(v, f):
    """Faces turned so that they look out of the piece."""
    b = bmesh.new()
    q = [b.verts.new(p) for p in v]
    for x in f:
        b.faces.new([q[i] for i in x])
    bmesh.ops.recalc_face_normals(b, faces=b.faces[:])
    b.verts.index_update()
    f = [[x.index for x in p.verts] for p in b.faces]
    b.free()
    return v, f


def patch(o, d, us, vs, lift):
    """A piece of skin just outside the shell: rays from o(u, v) along d."""
    g, d = [], np.array(d, float)
    for u in us:
        for v in vs:
            h = hit(o(u, v), d)
            assert h is not None, (u, v)
            g.append(h - d * lift)
    k = len(vs)
    f = [[i * k + j, i * k + j + 1, (i + 1) * k + j + 1, (i + 1) * k + j] for i in range(len(us) - 1) for j in range(k - 1)]
    a = np.cross(np.array(g[f[0][1]]) - g[f[0][0]], np.array(g[f[0][2]]) - g[f[0][0]])
    return np.array(g), f if a @ d < 0 else [q[::-1] for q in f]


def letters(text, high, put, deep=.004):
    """Raised letters: put(x, y, out) places a point of the writing."""
    c = bpy.data.curves.new('t', 'FONT')
    c.body, c.font, c.size, c.extrude, c.align_x, c.resolution_u = text, FONT, high / .7, deep / 2, 'CENTER', 3
    o = bpy.data.objects.new('t', c)
    m = o.to_mesh()
    v = np.array([put(p.co.x, p.co.y, p.co.z + deep / 2) for p in m.vertices])
    f = [list(p.vertices) for p in m.polygons]
    o.to_mesh_clear()
    a, b, d = (np.array(put(*q)) for q in ((1, 0, 0), (0, 1, 0), (0, 0, 1)))
    z = np.array(put(0, 0, 0))
    return v, f if np.linalg.det(np.stack([a - z, b - z, d - z])) > 0 else [q[::-1] for q in f]


def cloth(name, kind, v, stiff, step, mount, after):
    """Cloth nodes for a new part, spread over its corners."""
    v = np.array(v)
    pick = [int(np.argmin(v[:, 0]))]
    d = np.linalg.norm(v - v[pick[0]], axis=1)
    while d.max() > step:
        pick.append(int(d.argmax()))
        d = np.minimum(d, np.linalg.norm(v - v[pick[-1]], axis=1))
    x = v[pick]
    n = x - x.mean(0) + np.array([0, .02, 0])
    r = np.linalg.norm(x[:, None] - x[None], axis=2)
    a, b = np.where(np.triu(r < step * 1.9, 1))
    p = Part(name, kind, x, n, np.full(len(x), stiff, np.float32), np.stack([a, b], 1))
    car.parts[name] = p
    at = car.order.index(after)
    car.order.insert(at, name)
    for s in car.spots:
        for q in s['prims']:
            q.part = np.where(q.part >= at, q.part + 1, q.part)
    c = (x.min(0) + x.max(0)) / 2
    car.spots.append(dict(name=name, up=None, r=np.eye(3), at=c, prims=[], rot=None))
    car.spots.append(dict(name=name + '_geo', up=len(car.spots) - 1, r=np.eye(3), at=c.copy(), prims=[], rot=None))
    q = dict(json.loads(json.dumps(mount)))
    q['box'] = dict(min=[round(float(t), 4) for t in x.min(0)], max=[round(float(t), 4) for t in x.max(0)])
    MADE[name] = q


FONT = bpy.data.fonts.load(ROOT + '/data/archivo.ttf')
MADE = {}
SPEC = spec['parts']


def bolts(*at, to, strength):
    return [dict(p=[float(c) for c in p], to=to, strength=strength, kind='bolt') for p in at]


def both(f):
    for side in (1, -1):
        f(side)


def mirrored(side, v, f):
    v = np.array(v) * [side, 1, 1]
    return v, f if side > 0 else [q[::-1] for q in f]


# The nose: two flat lamps on each side, slats between them.
def face(x):
    """How far forward the nose is at the lamps."""
    return 1.905 - .09 * (abs(x) / .66) ** 2.2


LOW, TOP = .468, .572


def lamps(side):
    name = 'lamp_H' + 'LR'[side < 0]
    pieces = []
    for a, b in ((.372, .494), (.502, .632)):
        def lean(v, a=a, b=b):
            v = v.copy()
            v[:, 2] += face((a + b) / 2) + (v[:, 0] - (a + b) / 2) * (face(b) - face(a)) / (b - a) - .02
            return v
        pieces.append(('black_plastic', cube((a, LOW, -.05), (b, TOP, -.012), .006, lean)))
        for q in (((a, LOW, -.02), (b, LOW + .009, .004)), ((a, TOP - .009, -.02), (b, TOP, .004)),
                  ((a, LOW, -.02), (a + .009, TOP, .004)), ((b - .009, LOW, -.02), (b, TOP, .004))):
            pieces.append(('black_plastic', cube(*q, .003, lean)))
        pieces.append(('lamp_head', cube((a + .009, LOW + .009, -.014), (b - .009, TOP - .009, -.010), 0, lean)))
        pieces.append(('glass_lamp', cube((a + .008, LOW + .008, -.004), (b - .008, TOP - .008, .001), .002, lean)))
    v = np.concatenate([p[1][0] for p in pieces]) * [side, 1, 1]
    m = dict(SPEC[name], mounts=bolts((side * .40, .57, 1.80), (side * .60, .57, 1.78), (side * .5, .47, 1.80), to='front_struct', strength=.9))
    cloth(name, 'soft', v, 1, .06, m, 'glass_windscreen')
    for mat, p in pieces:
        add(name, mat, *mirrored(side, *p))
    car.spot('head_' + 'LR'[side < 0])['at'] = np.array([side * .5, .52, face(.5) + .01])


both(lamps)

def grille():
    xs = np.linspace(-.36, .36, 13)
    rows = [np.array([[x, LOW - .025, face(x) - .055], [x, TOP + .035, face(x) - .055]]) for x in np.linspace(-.69, .69, 25)]
    v, f = loft(rows, False, False)
    add('bumper_F', 'black_plastic', v, f, ao=.25)
    for y in np.linspace(LOW + .012, TOP - .012, 5):
        r = [np.array([[x, y - .0035, face(x) - .045], [x, y - .0035, face(x) - .004], [x, y + .0035, face(x) - .008], [x, y + .0035, face(x) - .045]]) for x in xs]
        add('bumper_F', 'black_plastic', *outward(*loft(r)), ao=.8)
    # Behind the slot below, and lamps for turning in the round holes.
    rake = lambda c, y: lambda v: v + np.stack([0 * v[:, 0], 0 * v[:, 0], (v[:, 1] - y) * .52 - (np.abs(v[:, 0]) - c) * .28 * (c > 0)], 1)
    add('bumper_F', 'black_plastic', *cube((-.40, .265, 1.785), (.40, .375, 1.795), 0, rake(0, .32)), ao=.3)
    for s in (1, -1):
        add('bumper_F', 'lamp_amber', *cube((s * .54 - .085, .265, 1.75), (s * .54 + .085, .40, 1.766), .006, rake(.54, .33)), rigid=True)


grille()


def ring(part, y0, y1, middle, a0, a1, out, count=41, only=None):
    """A rubber strip around an end of the car."""
    rows = []
    for a in np.radians(np.linspace(a0, a1, count)):
        d = np.array([np.sin(a), 0, np.cos(a)])
        q = []
        for y in (y0, y1):
            h = hit(np.array([0, y, middle]) + d * 3, -d)
            assert h is not None, (y, a)
            q.append(h)
        m = (y0 + y1) / 2
        lo, hi = q
        rows.append(np.array([lo - d * .01, lo + d * out * .7, (lo + d * out) * [1, 0, 1] + [0, m - .012, 0], (hi + d * out) * [1, 0, 1] + [0, m + .012, 0],
                              hi + d * out * .7, hi - d * .01]))
    add(part, 'black_plastic', *outward(*loft(rows)))


ring('bumper_F', .395, .452, 1.1, -45, 45, .022)
ring('bumper_R', .385, .455, -1.2, 180 - 43, 180 + 43, .024)


# The tail: a dark panel with the lamps in it.
def back(u, v):
    return (u, v, -3.)


add('bumper_R', 'black_plastic', *patch(back, (0, 0, 1), np.linspace(-.655, .655, 25), np.linspace(.545, .765, 6), .006), ao=.7)
for y in np.linspace(.565, .745, 7):
    r = []
    for x in np.linspace(-.33, .33, 13):
        z = hit(back(x, y), (0, 0, 1))[2]
        r.append(np.array([[x, y - .005, z], [x, y - .009, z - .022], [x, y - .004, z - .024], [x, y + .005, z]]))
    add('bumper_R', 'black_plastic', *outward(*loft(r)))


# The plate; the old one's shadow is gone from the metal.
for n in ('bumper_F_geo', 'bumper_R_geo'):
    for p in car.spot(n)['prims']:
        if car.name[p.mat] == 'paint':
            p.col[:, :3] = np.maximum(p.col[:, :3], .85)
Z = hit(back(0, .5), (0, 0, 1))[2]
add('bumper_R', 'paint', *cube((-.20, .466, Z - .012), (.20, .536, Z + .02), .003), rigid=True, uv=(.971, 1500 / 2048))
add('bumper_R', 'black_plastic', *letters('STR 1982', .042, lambda x, y, o: (-x, .480 + y, Z - .012 - o), .003), rigid=True)


def tails(side):
    name = 'lamp_T' + 'LR'[side < 0]
    pieces = []
    for a, b, mat in ((.365, .425, 'lamp_reverse'), (.432, .532, 'lamp_brake'), (.539, .640, 'lamp_tail')):
        z = hit(back((a + b) / 2, .655), (0, 0, 1))[2]
        slope = (hit(back(b, .655), (0, 0, 1))[2] - hit(back(a, .655), (0, 0, 1))[2]) / (b - a)

        def lean(v, z=z, slope=slope, c=(a + b) / 2):
            v = v.copy()
            v[:, 2] += z + (v[:, 0] - c) * slope
            return v
        pieces.append(('black_plastic', cube((a, .575, -.018), (b, .735, .004), .004, lean)))
        pieces.append((mat, cube((a + .006, .581, -.026), (b - .006, .729, -.012), .004, lean)))
    v = np.concatenate([p[1][0] for p in pieces]) * [side, 1, 1]
    m = dict(SPEC[name], mounts=bolts((side * .40, .67, -1.96), (side * .62, .67, -1.95), to='quarter_' + 'LR'[side < 0], strength=.8))
    cloth(name, 'soft', v, 1, .06, m, 'glass_windscreen')
    for mat, p in pieces:
        add(name, mat, *mirrored(side, *p))


both(tails)


# Air for the engine behind the doors.
def intake(side):
    part = 'quarter_' + 'LR'[side < 0]
    zs, ys = np.linspace(-.83, -.655, 8), np.linspace(.555, .765, 7)
    o = lambda z, y: (side * 3, y + (z + .74) * .12, z)
    d = (-side, 0, 0)
    add(part, 'black_plastic', *patch(o, d, zs, ys, .004), ao=.35)
    for y in np.linspace(.575, .745, 6):
        r = []
        for z in zs:
            h = hit(o(z, y), d)
            r.append(np.array([h - [side * .003, .003, 0], h + [side * .017, -.012, 0], h + [side * .017, -.007, 0], h + [-side * .003, .003, 0]]))
        add(part, 'black_plastic', *outward(*loft(r)), ao=.85)
    # A lip at its back edge that catches the air.
    r = []
    for y in ys:
        h = hit(o(-.83, y), d)
        r.append(np.array([h + [0, 0, .004], h + [side * .026, 0, .012], h + [side * .024, 0, -.004], h + [0, 0, -.055]]))
    add(part, 'paint', *outward(*loft(r)))


both(intake)


# Slats over the engine.
def deck():
    down = (0, -1, 0)
    xs = np.linspace(-.40, .40, 13)
    add('boot', 'black_plastic', *patch(lambda x, z: (x, 3, z), down, xs, np.linspace(-1.77, -1.27, 8), .003), ao=.3)
    for z in np.linspace(-1.74, -1.31, 9):
        r = []
        for x in xs:
            y = hit((x, 3, z), down)[1]
            r.append(np.array([[x, y, z + .020], [x, y + .020, z - .018], [x, y + .016, z - .021], [x, y - .002, z + .014]]))
        add('boot', 'black_plastic', *outward(*loft(r)), ao=.85)
    for s in (1, -1):
        add('boot', 'black_plastic', *cube((s * .41 - .008, .893, -1.79), (s * .41 + .008, .924, -1.26), .004))


deck()


def wing():
    pieces = []
    rows = []
    for x in np.linspace(-.76, .76, 25):
        drop = -.03 * (abs(x) / .76) ** 3
        # Turned-over section, nose first.
        s = np.array([[-1.775, 0], [-1.785, .012], [-1.83, .020], [-1.90, .026], [-1.97, .040], [-2.035, .066], [-2.037, .061], [-1.97, .026], [-1.90, .006], [-1.83, -.006], [-1.785, -.008]])
        rows.append(np.stack([np.full(len(s), x), s[:, 1] + 1.035 + drop, s[:, 0]], 1))
    pieces.append(('paint', outward(*loft(rows))))
    for s in (1, -1):
        pieces.append(('black_plastic', cube((s * .763 - .005, .955, -2.045), (s * .763 + .005, 1.095, -1.765), .003)))

        def lean(v, s=s):
            v = v.copy()
            v[:, 2] += (v[:, 1] - .89) * -.35
            return v
        pieces.append(('black_plastic', cube((s * .5 - .007, .875, -1.90), (s * .5 + .007, 1.045, -1.79), .003, lean)))
    m = dict(parent='boot', mass=7, kind='panel', sheet='carbon', gauge_mm=1.8, fold_m=.2, tear=.02, behind=[], drag=.7,
             mounts=bolts((.5, .89, -1.8), (.5, .89, -1.89), (-.5, .89, -1.8), (-.5, .89, -1.89), to='boot', strength=3.2))
    m['yield'] = 1.4
    cloth('wing_R', 'sheet', np.concatenate([p[1][0] for p in pieces]), .3, .07, m, 'splitter')
    for mat, p in pieces:
        add('wing_R', mat, *p)


wing()


def tube(path, r, sides=14, inner=None):
    path = np.array(path, float)
    d = np.gradient(path, axis=0)
    d /= np.linalg.norm(d, axis=1, keepdims=True)
    rows = []
    for p, t in zip(path, d):
        u = np.cross(t, [0, 1, 0])
        u /= np.linalg.norm(u)
        w = np.cross(u, t)
        a = np.linspace(0, 2 * np.pi, sides, endpoint=False)[:, None]
        rows.append(p + r * (np.cos(a) * u + np.sin(a) * w))
    return outward(*loft(rows))


def exhaust():
    pieces = [('exhaust', cube((-.30, .265, -1.90), (.30, .385, -1.735), .035))]
    for x in (.16, .25):
        pieces.append(('steel_bare', tube([(x, .32, -1.88), (x, .318, -1.96), (x, .315, -2.045)], .029)))
        pieces.append(('black_plastic', tube([(x, .315, -2.02), (x, .315, -2.0465)], .024)))
    pieces.append(('exhaust', tube([(.0, .42, -1.10), (.18, .40, -1.25), (.22, .36, -1.5), (.2, .33, -1.76)], .032)))
    m = dict(SPEC_ALL['exhaust'], mounts=[dict(p=[x, .39, z], to='rear_struct', strength=3, kind='clip') for x, z in ((.24, -1.8), (-.24, -1.8), (.2, -1.45))])
    cloth('exhaust', 'field', np.concatenate([p[1][0] for p in pieces]), 1, .1, m, 'fuel_cell')
    for mat, p in pieces:
        add('exhaust', mat, *p)


SPEC_ALL = json.load(open(f"{DIR}/tarn.damage.json"))['parts']
exhaust()
for s in car.spots:
    if s['name'] == 'exhaust_1':
        s['at'] = np.array([.205, .315, -2.05])

# ---- paint ----

SIZE = 2048
GLOSS = (255, 87, 0)
RED, NAVY, AMBER, WHITE, DARK = (200, 28, 30), (20, 30, 72), (242, 160, 28), (244, 243, 238), (16, 16, 16)


def where():
    """The place on the car of every point of the picture of the paint."""
    at = np.full((SIZE, SIZE, 3), np.nan, np.float32)
    up = np.zeros((SIZE, SIZE), np.float32)
    for s in car.spots:
        if not s['name'].endswith('_geo') or s['name'].startswith(('mirror', 'wing')):
            continue
        for p in s['prims']:
            if car.name[p.mat] != 'paint':
                continue
            t = p.idx.reshape(-1, 3)
            uv = p.uv[t] * SIZE - .5
            size = np.ptp(uv, axis=1).max(1)
            for i in np.where((size > .3) & (size < 700))[0]:
                q = uv[i]
                lo, hi = np.floor(q.min(0) - 1).astype(int).clip(0, SIZE - 1), np.ceil(q.max(0) + 1).astype(int).clip(0, SIZE - 1)
                m = np.stack([q[1] - q[0], q[2] - q[0]], 1)
                d = np.linalg.det(m)
                if abs(d) < 1e-6:
                    continue
                x, y = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1))
                w = np.linalg.inv(m) @ np.stack([x.ravel() - q[0, 0], y.ravel() - q[0, 1]])
                a = np.stack([1 - w.sum(0), w[0], w[1]], 1)
                pad = 1.2 / max(np.sqrt(abs(d)), 1.2)
                ok = (a > -pad).all(1)
                x, y, a = x.ravel()[ok], y.ravel()[ok], a[ok]
                at[y, x] = a @ p.p[t[i]]
                up[y, x] = a @ p.n[t[i]][:, 1]
    # Triangles thinner than a point of the picture.
    g = np.array([(a, b, 9 - a - b) for a in range(10) for b in range(10 - a)]) / 9
    for s in car.spots:
        if s['name'].endswith('_geo') and not s['name'].startswith(('mirror', 'wing')):
            for p in s['prims']:
                if car.name[p.mat] == 'paint':
                    t = p.idx.reshape(-1, 3)
                    uv = p.uv[t] * SIZE - .5
                    size = np.ptp(uv, axis=1).max(1)
                    t = t[(size > .3) & (size < 60)]
                    q = np.einsum('gk,tkc->tgc', g, p.uv[t] * SIZE - .5).reshape(-1, 2)
                    v = np.einsum('gk,tkc->tgc', g, p.p[t]).reshape(-1, 3)
                    n = np.einsum('gk,tk->tg', g, p.n[t][..., 1]).reshape(-1)
                    for r in (np.floor, np.ceil):
                        i = r(q).astype(int).clip(0, SIZE - 1)
                        new = np.isnan(at[i[:, 1], i[:, 0], 0])
                        at[i[new, 1], i[new, 0]], up[i[new, 1], i[new, 0]] = v[new], n[new]
    return at, up


def mix(to, c, k):
    """Paints with a colour where k is one."""
    to += (np.array(c, np.float32) - to) * np.clip(k, 0, 1)[..., None]


def paint():
    at, up = where()
    x, y, z = np.moveaxis(np.nan_to_num(at, nan=9.), 2, 0)
    soft = 1100.
    band = lambda v, a, b: np.clip((v - a) * soft + .5, 0, 1) * np.clip((b - v) * soft + .5, 0, 1)
    to = np.empty((SIZE, SIZE, 3), np.float32)
    to[:] = RED
    on = np.isfinite(at[..., 0])
    # The tail in another colour, behind stripes that lean forward.
    u = z + (np.minimum(y, .97) - .6) * .8
    for a, b, c in ((-9, -.70, NAVY), (-.68, -.60, WHITE), (-.58, -.52, AMBER), (-.50, -.47, WHITE)):
        mix(to, c, band(u, a, b) * on)
    # Below the doors.
    low = .335
    mix(to, NAVY, band(y, 0, low) * on * (z > -.95))
    mix(to, WHITE, band(y, low + .012, low + .026) * on * (u > -.47))
    # Stripes over the bonnet and the roof.
    top = on * ((up > .55) | (z > 1.72) & (y > .55)) * (y > .5) * (u > -.47)
    for a, b, c in ((.10, .20, NAVY), (.215, .275, WHITE), (.29, .33, AMBER)):
        mix(to, c, band(x, a, b) * top)
    return to, at


def raster(v, f, to, colour):
    """Fills flat triangles, given in points of the picture, with smooth edges."""
    lo, hi = np.floor(v.min(0)).astype(int) - 1, np.ceil(v.max(0)).astype(int) + 2
    k = 4
    m = np.zeros(((hi[1] - lo[1]) * k, (hi[0] - lo[0]) * k), bool)
    for t in f:
        q = (v[list(t)] - lo) * k - .5
        a, b = np.floor(q.min(0)).astype(int).clip(0), np.ceil(q.max(0)).astype(int)
        e = np.stack([q[1] - q[0], q[2] - q[0]], 1)
        if abs(np.linalg.det(e)) < 1e-9:
            continue
        x, y = np.meshgrid(np.arange(a[0], b[0] + 1), np.arange(a[1], b[1] + 1))
        w = np.linalg.inv(e) @ np.stack([x.ravel() - q[0, 0], y.ravel() - q[0, 1]])
        ok = (w[0] > -1e-6) & (w[1] > -1e-6) & (w.sum(0) < 1 + 1e-6)
        m[y.ravel()[ok], x.ravel()[ok]] = True
    c = m.reshape(m.shape[0] // k, k, -1, k).mean((1, 3)).astype(np.float32)
    mix(to[lo[1]:hi[1], lo[0]:hi[0]], colour, c)


def write(to, text, x, y, high, colour, wide=1., turn=0, slant=0.):
    """Writing with its middle at a point of the picture."""
    c = bpy.data.curves.new('t', 'FONT')
    c.body, c.font, c.size, c.align_x, c.resolution_u, c.fill_mode = text, FONT, high / .7, 'CENTER', 6, 'FRONT'
    c.offset = .014 * c.size
    m = bpy.data.objects.new('t', c).to_mesh()
    m.calc_loop_triangles()
    v = np.array([p.co[:2] for p in m.vertices])
    v[:, 0] += slant * v[:, 1]
    v = v * [wide, -1] + [0, high / 2]
    a = np.radians(turn)
    v = v @ np.array([[np.cos(a), np.sin(a)], [-np.sin(a), np.cos(a)]]) + [x, y]
    raster(v, [t.vertices[:] for t in m.loop_triangles], to, colour)


def box(to, x, y, w, h, colour, r=0):
    a = np.linspace(0, np.pi / 2, 7)
    v = [[x + sx * (w / 2 - r) + r * np.cos(b + q), y + sy * (h / 2 - r) + r * np.sin(b + q)]
         for sx, sy, b in ((1, 1, 0), (-1, 1, np.pi / 2), (-1, -1, np.pi), (1, -1, -np.pi / 2)) for q in a]
    raster(np.array(v), [(0, i, i + 1) for i in range(1, len(v) - 1)], to, colour)


picture, AT = paint()


def find(p, side):
    """The point of the picture at a place on the car."""
    d = np.nansum((AT - np.array(p, np.float32)) ** 2, 2) + np.where(np.isnan(AT[..., 0]), 9, 0)
    i = np.unravel_index(d.argmin(), d.shape)
    return np.array([i[1], i[0]], float)


BOARDS = []


def decals():
    to = picture
    for side in (1, -1):
        # Doors: a white board with the number.
        c = find((side * .81, .60, .10), side)
        along = find((side * .81, .60, .35), side) - c
        k = np.linalg.norm(along) / .25
        box(to, *c, .47 * k, .40 * k, DARK, 8)
        box(to, *c, .46 * k, .39 * k, WHITE, 6)
        box(to, c[0], c[1] - .165 * k, .46 * k, .05 * k, NAVY)
        write(to, 'FORELAND RALLY 1982', c[0], c[1] - .165 * k, .026 * k, WHITE)
        BOARDS.append([c[0] - .2 * k, c[1] - .125 * k, .4 * k, .30 * k, .25 * k / .70])
        f = find((side * .80, .70, .47), side)
        write(to, 'M. SERANO', *f, .026 * k, WHITE, 1, 0, .2)
        write(to, 'L. VANTI', f[0], f[1] + .042 * k, .026 * k, WHITE, 1, 0, .2)
        f = find((side * .80, .45, .49), side)
        box(to, *f, .20 * k, .06 * k, AMBER, 9)
        write(to, 'VARNOL', *f, .032 * k, NAVY)
        f = find((side * .80, .47, -.33), side)
        write(to, 'TREVANE', *f, .030 * k, WHITE)
        f = find((side * .84, .76, -1.62), side)
        write(to, 'STRALE', *f, .075 * k, WHITE, 1.05, 0, .2)
        f = find((side * .85, .50, -1.79), side)
        write(to, 'DUNMOOR', *f, .026 * k, WHITE)
        f = find((side * .88, .71, .80), side)
        write(to, 'Orbelux', *f, .040 * k, WHITE)
    # A board on the bonnet, read from the front.
    c = find((-.22, .70, 1.42), 0)
    box(to, *c, 160, 104, DARK, 7)
    box(to, *c, 156, 100, WHITE, 6)
    BOARDS.append([c[0] - 70, c[1] - 44, 140, 88, 66 / .70])
    # Squares from which small pieces take their colour.
    for y, c in ((1300, RED), (1400, NAVY), (1500, WHITE), (1600, DARK)):
        box(to, 1989, y, 80, 80, c)


decals()


def webp(a):
    h, w = a.shape[:2]
    i = bpy.data.images.new('p', w, h, alpha=False)
    q = np.ones((h, w, 4), np.float32)
    q[..., :3] = np.round(a[::-1]) / 255
    i.pixels.foreach_set(q.ravel())
    i.file_format = 'WEBP'
    i.save(filepath=DIR + '/t.webp', quality=100)
    return open(DIR + '/t.webp', 'rb').read()


car.images[1] = webp(picture)
car.images[2] = webp(np.full((16, 16, 3), GLOSS, np.float32))
print('boards', [[round(float(v), 1) for v in b] for b in BOARDS])

# ---- the structure ----

def corners(b, f):
    lo, hi = np.array(b['min']), np.array(b['max'])
    g = np.stack(np.meshgrid(*[np.linspace(lo[k], hi[k], 5) for k in range(3)], indexing='ij'), -1).reshape(-1, 3)
    q = f(g)
    return dict(b, min=[round(float(v), 4) for v in q.min(0)], max=[round(float(v), 4) for v in q.max(0)])


def spot(p, f):
    return [round(float(v), 4) for v in f(np.array([p], float))[0]]


spec['id'] = 'strale'
for name, p in list(spec['parts'].items()):
    if name in MADE:
        spec['parts'][name] = MADE[name]
        continue
    if name in GONE:
        del spec['parts'][name]
        continue
    f = rule(name)
    own = car.parts.get(name)
    if own is not None and len(own.x) > 4:
        p['box'] = dict(min=[round(float(v), 4) for v in own.x.min(0)], max=[round(float(v), 4) for v in own.x.max(0)])
    else:
        p['box'] = corners(p['box'], f)
    if 'core' in p:
        p['core'].update(corners({k: p['core'][k] for k in ('min', 'max')}, f))
        if 'block' in p['core']:
            p['core']['block'] = [round(z + f(np.zeros((1, 3)))[0][2], 4) for z in p['core']['block']]
    for m in p['mounts']:
        m['p'] = spot(m['p'], f)
    if 'hinge' in p:
        p['hinge']['a'], p['hinge']['b'] = spot(p['hinge']['a'], f), spot(p['hinge']['b'], f)
        p['latch'] = [spot(q, f) for q in p['latch']]
spec['parts'].update({k: v for k, v in MADE.items() if k not in spec['parts']})
for z in spec['zones']:
    z['box'] = corners(z['box'], body)
for k, s in spec['susp'].items():
    for n, v in s.items():
        s[n] = [spot(q, body) for q in v] if n == 'armIn' else spot(v, body)
    h = HUBS[k[0]]
    s['hub'] = [h[0] * (1 if k[1] == 'L' else -1), h[1], h[2]]
spec['axles'] = dict(F=dict(z=AXLE, track=1.51, r=.305, w=.2), R=dict(z=-AXLE, track=1.53, r=.305, w=.2))
spec['eye'] = spot(spec['eye'], crew)
spec['mass'], spec['size'] = 1000, [3.95, 1.86, 1.21]

car.save(f'{DIR}/strale.glb', f'{DIR}/strale.skin.bin', 'strale')
json.dump(spec, open(f'{DIR}/strale.damage.json', 'w'))
for n in ('bonnet', 'fender_FL', 'quarter_L', 'boot', 'cell', 'door_L', 'engine', 'gearbox', 'fuel_cell'):
    print(n, car.parts[n].x.min(0).round(2), car.parts[n].x.max(0).round(2))
