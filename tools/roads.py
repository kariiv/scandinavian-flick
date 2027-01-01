#!/usr/bin/env python3
"""Turns open map data into the road files of the game (assets/roads/ROAD/land.road).

    python3 -I tools/roads.py CACHE_FOLDER OUTPUT_FOLDER [road ...]

CACHE_FOLDER holds all_ID.json and rel_ID.json, answers of the Overpass API
with everything around a road, and gets the elevation tiles. If it also holds
wide_ID_*.json, the woods, fields and rocks for 15 km around, the land beyond
the edge is written as well (assets/roads/ROAD/hills.road).

Roads, lakes, fields and buildings: (c) OpenStreetMap contributors, ODbL.
Heights: Terrain Tiles on AWS (Mapzen, Tilezen), see the README.
"""
import array, glob, heapq, json, math, os, struct, sys, urllib.request, zlib
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor

# way: places the road passes (latitude, longitude); skip, long: metres to leave out at the start and to keep;
# soft: how much the drawn line is smoothed; hill: metres the heights are smoothed; broad: least half width;
# drop: side roads left out, by their metre, because they cross others at another height.
ROADS = {
    'ouninpohja': dict(way=[(61.7425, 25.0801), (61.7559, 24.9023)], long=10900, soft=60, hill=14),
    'lankamaa': dict(way=[(62.4607, 26.1737), (62.4277, 26.1899)], long=9000, soft=25, hill=14),
    'vargasen': dict(way=[(59.9933, 13.2880), (60.0050, 13.2928), (60.0401, 13.3135), (60.0543, 13.3568)], long=10600, soft=60, hill=14),
    'ransby': dict(way=[(60.0190, 13.1440), (60.0370, 13.2517)], long=9000, soft=40, hill=14),
    'turini': dict(way=[(43.9869, 7.3582), (43.9767, 7.3914), (43.9424, 7.4130)], long=10600, soft=2, hill=16, least=10),
    'braus': dict(way=[(43.8571, 7.3774), (43.8757, 7.4433)], skip=3300, long=10600, soft=2, hill=16, least=10),
    'prangli': dict(way=[(58.1068, 26.7641), (58.1661, 26.7747)], long=10600, soft=60, hill=14),
    'nouni': dict(way=[(58.1029, 26.4956), (58.1434, 26.4762), (58.1448, 26.5599)], long=10600, soft=100, hill=14),
    # These turn from road to road. `data`: whose map they use; `turns`: the file says what each part is like.
    'kintsli': dict(way=[(58.1187505, 26.4642538), (58.1155737, 26.460302), (58.111076, 26.4620069), (58.1083259, 26.4678925), (58.1070065, 26.4750119),
                         (58.1036225, 26.4832021), (58.102029, 26.4878541), (58.1029114, 26.4952648), (58.1063709, 26.5000835), (58.109602, 26.5026136),
                         (58.1138491, 26.501846), (58.1131536, 26.5092748), (58.1167346, 26.51309), (58.1226008, 26.5183011), (58.1267766, 26.5219705),
                         (58.1309464, 26.5227143), (58.1358901, 26.5208358), (58.1384998, 26.5179396), (58.1426754, 26.516825), (58.1472943, 26.5167231),
                         (58.1498862, 26.513703), (58.1497405, 26.509826)], long=10600, soft=3, hill=14, least=12, data='nouni', turns=1),
    'polgaste': dict(way=[(58.0021971, 26.8880184), (58.003773, 26.8952287), (58.0071189, 26.901635), (58.0105435, 26.9095683), (58.013904, 26.9137108),
                          (58.0139561, 26.9207443), (58.0106939, 26.9248215), (58.0039253, 26.9266089), (58.0015332, 26.9207174), (57.9994579, 26.9139932),
                          (57.995634, 26.909601), (57.992193, 26.9083025), (57.9883281, 26.912351), (57.984793, 26.9173658), (57.980888, 26.9160504),
                          (57.9773562, 26.9142386), (57.9764143, 26.9056552), (57.9775108, 26.8980371), (57.9761578, 26.8922774), (57.9754297, 26.8863921),
                          (57.9787428, 26.8818286), (57.9780004, 26.8771178)], long=10900, soft=3, hill=14, least=12, data='kanepi', turns=1),
    'tabernas': dict(way=[(37.0173109, -2.4186993), (37.0184417, -2.4210061), (37.0200918, -2.4228702), (37.0217537, -2.4246009), (37.0236976, -2.4256072),
                          (37.0246596, -2.4233093), (37.0259456, -2.4219575), (37.0268245, -2.4195001), (37.0280985, -2.4172024), (37.0285366, -2.4149191),
                          (37.0287592, -2.4129716), (37.029241, -2.409828), (37.0303416, -2.4071686), (37.0302701, -2.4038177), (37.0298476, -2.4008676),
                          (37.0297657, -2.398215), (37.030338, -2.3955333), (37.0325284, -2.3945374), (37.034633, -2.392896), (37.0366747, -2.3922809),
                          (37.0384815, -2.3921695), (37.0387486, -2.394958), (37.0396706, -2.3967939), (37.0410597, -2.3988713), (37.0406568, -2.4009313),
                          (37.0418082, -2.4035651), (37.0433432, -2.4068279), (37.0447709, -2.4095284), (37.0442948, -2.4123587), (37.0438581, -2.4154714),
                          (37.0430775, -2.4182056), (37.0410527, -2.4195821), (37.0395752, -2.4216646), (37.0375707, -2.4237944), (37.0381165, -2.4256956),
                          (37.0399027, -2.4269271), (37.0377194, -2.4292404), (37.0354393, -2.4319522), (37.0371397, -2.4317624), (37.0384625, -2.4324511),
                          (37.0398413, -2.4313031)],
                     long=11400, soft=3, hill=12, least=12, turns=1, broad=2.4),
    'rambla': dict(way=[(37.0472331, -2.3678021), (37.0480999, -2.3693997), (37.0504627, -2.3692056), (37.052433, -2.369068), (37.0544066, -2.3694677),
                          (37.0558622, -2.3695455), (37.056286, -2.3666943), (37.0557915, -2.3638967), (37.0561811, -2.3618321), (37.0566296, -2.3592921),
                          (37.0568243, -2.3563752), (37.0583569, -2.3542763), (37.0603732, -2.3528266), (37.062017, -2.3514533), (37.0645383, -2.3522533),
                          (37.06599, -2.3532666), (37.0683421, -2.3528884), (37.0701077, -2.3544656), (37.0718888, -2.3568023), (37.070769, -2.3588175),
                          (37.0716796, -2.360923), (37.0702179, -2.3631814), (37.0682426, -2.3654613), (37.0661195, -2.3672262), (37.0639337, -2.3679992),
                          (37.0621251, -2.3695655), (37.0610078, -2.3726769), (37.0597266, -2.3751645), (37.0579693, -2.377103), (37.0569997, -2.3794171),
                          (37.0560965, -2.3816288), (37.0550688, -2.3843837), (37.0532205, -2.3865656), (37.0548401, -2.3868233), (37.0558928, -2.3869478),
                          (37.0541722, -2.388337), (37.0523471, -2.3897567), (37.0501859, -2.3907421), (37.0482529, -2.3915298), (37.0482238, -2.3922728)],
                     long=11400, soft=3, hill=12, least=12, turns=1, broad=2.2, data='tabernas',
                   drop=(7272, 7555, 10454, 10548)),
    'postitee': dict(way=[(58.1752, 26.8315), (58.1372, 26.9150)], long=10600, soft=4, hill=9),
}
# Roads that leave the stage: how important, half the width, whether paved when the map does not say.
SIDES = {'primary': (5, 3.5, 1), 'secondary': (5, 3.3, 1), 'tertiary': (4, 3.0, 1), 'unclassified': (3, 2.5, 0),
         'residential': (3, 2.4, 0), 'service': (2, 1.9, 0), 'track': (1, 1.6, 0)}
PAVED = {'asphalt', 'paved', 'concrete', 'paving_stones', 'sett', 'chipseal'}
SIDE = 300.0                             # metres of a side road that are kept
NEAR, FAR, CELL = 20.0, 250.0, 10.0      # grids: heights here, hills far away, land cover
MARGIN = 460.0
REACH = 13000.0
FOREST, OPEN, SCRUB, LAKE = 0, 1, 2, 16  # a lake is LAKE + its number
OPENS = {'farmland', 'meadow', 'grass', 'residential', 'farmyard', 'grassland', 'heath', 'wetland', 'bare_rock', 'scree',
         'orchard', 'vineyard', 'cemetery', 'sand', 'shingle', 'industrial', 'commercial', 'quarry', 'recreation_ground'}


def png(data):
    """8 bit RGB, not interlaced: rows of bytes."""
    at, body, w, h = 8, b'', 0, 0
    while at < len(data):
        n, kind = struct.unpack('>I4s', data[at:at + 8])
        if kind == b'IHDR':
            w, h, bits, colour, _, _, lace = struct.unpack('>IIBBBBB', data[at + 8:at + 21])
            assert (bits, colour, lace) == (8, 2, 0)
        elif kind == b'IDAT':
            body += data[at + 8:at + 8 + n]
        at += 12 + n
    raw, line, out, last = zlib.decompress(body), w * 3, [], bytearray(w * 3)
    for y in range(h):
        kind, row = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1:(y + 1) * (line + 1)])
        if kind == 1:
            for i in range(3, line): row[i] = (row[i] + row[i - 3]) & 255
        elif kind == 2:
            for i in range(line): row[i] = (row[i] + last[i]) & 255
        elif kind == 3:
            for i in range(line): row[i] = (row[i] + ((row[i - 3] if i > 2 else 0) + last[i]) // 2) & 255
        elif kind == 4:
            for i in range(line):
                a, b, c = (row[i - 3] if i > 2 else 0), last[i], (last[i - 3] if i > 2 else 0)
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                row[i] = (row[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        out.append(row)
        last = row
    return out


class Heights:
    def __init__(self, cache, zoom):
        self.dir, self.z, self.tiles = os.path.join(cache, 'heights'), zoom, {}
        os.makedirs(self.dir, exist_ok=True)

    def get(self, key):
        if key not in self.tiles:
            f = os.path.join(self.dir, '%d_%d_%d.png' % ((self.z,) + key))
            if not os.path.exists(f):
                u = 'https://s3.amazonaws.com/elevation-tiles-prod/terrarium/%d/%d/%d.png' % ((self.z,) + key)
                d = urllib.request.urlopen(u, timeout=60).read()
                with open(f + '.%d' % os.getpid(), 'wb') as o: o.write(d)
                os.replace(f + '.%d' % os.getpid(), f)
            self.tiles[key] = png(open(f, 'rb').read())
        return self.tiles[key]

    def spot(self, lat, lon):
        n = 2 ** self.z * 256
        return (lon + 180) / 360 * n - .5, (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n - .5

    def ready(self, spots):
        """Fetches all tiles for these places side by side."""
        want = {(int(x + d) // 256, int(y + e) // 256) for x, y in spots for d in (0, 1) for e in (0, 1)}
        with ThreadPoolExecutor(8) as p: list(p.map(self.get, sorted(want)))

    def at(self, x, y):
        i, j = math.floor(x), math.floor(y)
        def px(i, j):
            r, k = self.get((i // 256, j // 256))[j % 256], i % 256 * 3
            return r[k] * 256 + r[k + 1] + r[k + 2] / 256 - 32768
        u, v = x - i, y - j
        return (px(i, j) * (1 - u) + px(i + 1, j) * u) * (1 - v) + (px(i, j + 1) * (1 - u) + px(i + 1, j + 1) * u) * v


def blur(g, w, h, sigma):
    r = max(1, math.ceil(sigma * 2.5))
    k = [math.exp(-.5 * (i / sigma) ** 2) for i in range(-r, r + 1)]
    t = sum(k)
    k = [v / t for v in k]
    a = [sum(k[q + r] * g[y * w + min(w - 1, max(0, x + q))] for q in range(-r, r + 1)) for y in range(h) for x in range(w)]
    return [sum(k[q + r] * a[min(h - 1, max(0, y + q)) * w + x] for q in range(-r, r + 1)) for y in range(h) for x in range(w)]


def route(ways, places, flat):
    """Shortest way along the roads through all places."""
    at, edges = {}, {}
    for w in ways:
        g = [p for p in w['geometry']]
        for p, q in zip(g, g[1:]):
            if p and q:
                a, b = [(round(v['lat'], 7), round(v['lon'], 7)) for v in (p, q)]
                at[a], at[b] = flat(*a), flat(*b)
                d = math.dist(at[a], at[b])
                edges.setdefault(a, []).append((b, d))
                edges.setdefault(b, []).append((a, d))
    ends = [min(at, key=lambda k: math.dist(at[k], flat(*p))) for p in places]
    out = [ends[0]]
    for a, b in zip(ends, ends[1:]):
        best, back, todo = {a: 0}, {}, [(0, a)]
        while todo:
            d, k = heapq.heappop(todo)
            if k == b: break
            if d > best[k]: continue
            for n, e in edges[k]:
                if d + e < best.get(n, 1e18):
                    best[n], back[n] = d + e, k
                    heapq.heappush(todo, (d + e, n))
        leg = [b]
        while leg[-1] != a: leg.append(back[leg[-1]])
        out += leg[::-1][1:]
    return [at[k] for k in out], out


def sides(ways, keys, move, road, alps):
    """The roads that leave the stage at its crossings: station, importance, half width, paved, points 3 m apart."""
    edges, used = {}, {frozenset(e) for e in zip(keys, keys[1:])}
    for w in ways:
        g = [p and (round(p['lat'], 7), round(p['lon'], 7)) for p in w['geometry']]
        t = w['tags']
        if t.get('tunnel', 'no') != 'no' or t.get('area') == 'yes' or t['highway'] not in SIDES: continue
        for a, b in zip(g, g[1:]):
            if a and b and a != b:
                edges.setdefault(a, []).append((b, t))
                edges.setdefault(b, []).append((a, t))
    cells = {}
    for i, (x, z) in enumerate(road): cells.setdefault((int(x // 20), int(z // 20)), []).append(i)
    def near(p):
        c = (int(p[0] // 20), int(p[1] // 20))
        return min(((math.dist(p, road[i]), i) for a in (-1, 0, 1) for b in (-1, 0, 1) for i in cells.get((c[0] + a, c[1] + b), ())), default=(99, -1))
    stage, out = set(keys), []
    for k in dict.fromkeys(keys):
        at = move(*k)
        off, s = near(at)
        if off > 14 or s < 5 or s > len(road) - 6: continue
        for n, tags in edges.get(k, ()):
            if frozenset((k, n)) in used: continue
            # Out along the straightest way.
            line, a, b, t, seen = [at, move(*n)], k, n, tags, {k}
            while b not in stage and b not in seen and sum(math.dist(*e) for e in zip(line, line[1:])) < SIDE + 10:
                seen.add(b)
                p, q = line[-2:]
                h = math.atan2(q[0] - p[0], q[1] - p[1])
                on = []
                for c, u in edges[b]:
                    if c == a: continue
                    m = move(*c)
                    d = abs(math.remainder(math.atan2(m[0] - q[0], m[1] - q[1]) - h, math.tau))
                    on.append((d + (0 if u is t else .3), c, m, u))
                if not on: break
                d, c, m, u = min(on, key=lambda v: v[0])
                if d > 1.9: break
                line.append(m)
                a, b, t = b, c, u
            # The stage was smoothed: carry the crossing over to it.
            dx, dz = road[s][0] - at[0], road[s][1] - at[1]
            run, moved = 0.0, []
            for i, p in enumerate(line):
                if i: run += math.dist(line[i - 1], p)
                f = max(0.0, 1 - run / 60)
                moved.append((p[0] + dx * f, p[1] + dz * f))
            fine = metres(moved, 10 ** 9)
            for _ in range(2):
                x, z = [soften([p[c] for p in fine], 2) for c in (0, 1)]
                fine = [fine[0]] + list(zip(x, z))[1:]
            fine = fine[:int(SIDE)]
            away = [near(p)[0] for p in fine]
            if len(fine) < 16 or max(away[:46]) < 13: continue
            far = next(i for i, d in enumerate(away) if d > 13)
            end = next((i for i in range(far, len(away)) if away[i] < 12), len(away))
            if end < len(away): end = end // 2 + 3   # it comes back to the stage: the other end is a side road too
            fine = fine[:end:3]
            if len(fine) < 5: continue
            rank, half, hard = SIDES[tags['highway']]
            if 'surface' in tags: hard = tags['surface'] in PAVED
            elif alps and rank > 1: hard = 1
            q = fine[min(len(fine) - 1, 5)]
            out.append((s, rank, half, int(hard), fine, math.atan2(q[0] - road[s][0], q[1] - road[s][1])))
    # Two that leave side by side: the larger one stays.
    out.sort(key=lambda v: (-v[1], -len(v[4])))
    keep = []
    for v in out:
        # Nor both arms of a fork: the stage climbs between them, so they cannot meet at one height.
        fork = any(w[0] != v[0] and min(math.dist(a, b) for a in v[4][:16] for b in w[4][:16]) < 7 for w in keep if abs(v[0] - w[0]) < 70)
        if not fork and all(abs(v[0] - w[0]) > 16 or abs(math.remainder(v[5] - w[5], math.tau)) > .9 for w in keep): keep.append(v)
    return sorted(keep, key=lambda v: v[0])


# Half the width by importance, paved and not.
WIDE = {5: (3.6, 3.1), 4: (3.0, 2.8), 3: (2.5, 2.3), 2: (2.2, 2.0), 1: (1.9, 1.85)}


def pieces(ways, keys, move, road, least):
    """What the stage runs on: from which metre, half width, importance, paved, painted lines, bridge."""
    what = {}
    for w in ways:
        g = [p and (round(p['lat'], 7), round(p['lon'], 7)) for p in w['geometry']]
        t = w['tags']
        if t['highway'] not in SIDES: continue
        rank = SIDES[t['highway']][0]
        hard = t['surface'] in PAVED if 'surface' in t else rank > 3
        wide = WIDE[rank][0 if hard else 1]
        try: wide = min(3.8, max(1.85, float(t['width']) / 2))
        except (KeyError, ValueError): pass
        for a, b in zip(g, g[1:]):
            if a and b: what[frozenset((a, b))] = (max(wide, least), rank, int(hard), int(hard and (rank == 5 or t.get('lanes') == '2')), int(t.get('bridge', 'no') != 'no'))
    at, out = 0, []
    for a, b in zip(keys, keys[1:]):
        p = move(*a)
        at = min(range(at, min(len(road), at + 260)), key=lambda i: math.dist(road[i], p))
        v = what.get(frozenset((a, b)))
        if v and (not out or out[-1][1:] != v): out.append((at,) + v)
    # A few metres of something else are a flaw of the map, unless it is a bridge.
    keep = []
    for i, v in enumerate(out):
        long = (out[i + 1][0] if i + 1 < len(out) else len(road)) - v[0]
        if keep and long < 30 and not v[5]: continue
        if not keep or keep[-1][1:] != v[1:]: keep.append(v)
    keep[0] = (0,) + keep[0][1:]
    return keep


def smooth(line, soft):
    """Lets the line bend evenly and pass near the drawn points: least third difference."""
    p, hold = [line[0]], [1.0]
    for a, b in zip(line, line[1:]):
        n = max(1, round(math.dist(a, b) / 3))
        for i in range(1, n + 1):
            p.append((a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n))
            hold.append(1.0 if i == n else 0.0)
    n = len(p)
    A = [[0.0] * 4 for _ in range(n)]              # the diagonal and three below it
    for i in range(n): A[i][0] = hold[i] + 1e-9
    d3 = (-1, 3, -3, 1)
    for i in range(n - 3):
        for r in range(4):
            for c in range(r + 1): A[i + r][r - c] += soft * d3[r] * d3[c]
    L = [[0.0] * 4 for _ in range(n)]
    for i in range(n):
        for k in range(min(3, i), -1, -1):
            j = i - k
            s = A[i][k] - sum(L[i][i - m] * L[j][j - m] for m in range(max(0, i - 3), j))
            L[i][k] = math.sqrt(s) if k == 0 else s / L[j][0]
    out = []
    for c in (0, 1):
        y = [0.0] * n
        for i in range(n): y[i] = (hold[i] * p[i][c] - sum(L[i][k] * y[i - k] for k in range(1, min(3, i) + 1))) / L[i][0]
        for i in range(n - 1, -1, -1): y[i] = (y[i] - sum(L[i + k][k] * y[i + k] for k in range(1, min(3, n - 1 - i) + 1))) / L[i][0]
        out.append(y)
    off = max(math.hypot(out[0][i] - p[i][0], out[1][i] - p[i][1]) for i in range(n) if hold[i])
    return list(zip(*out)), off


def metres(line, long):
    """One point for each metre, on a curve through the points."""
    fine = []
    for i in range(len(line) - 1):
        a, b, c, d = (line[max(0, min(len(line) - 1, i + k))] for k in (-1, 0, 1, 2))
        for q in range(12):
            t = q / 12
            fine.append(tuple(.5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t
                                    + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t ** 3) for k in (0, 1)))
    fine.append(line[-1])
    out, want, gone = [fine[0]], 1.0, 0.0
    for a, b in zip(fine, fine[1:]):
        d = math.dist(a, b)
        while gone + d >= want and d > 0:
            t = (want - gone) / d
            out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
            want += 1
        gone += d
    return out[:long]


def soften(v, r):
    """Running mean over 2 r + 1 values, three times; the ends count further."""
    for _ in range(3):
        n, t = len(v), [0.0]
        w = [v[0]] * (r + 1) + v + [v[-1]] * r
        for x in w: t.append(t[-1] + x)
        v = [(t[i + 2 * r + 2] - t[i + 1]) / (2 * r + 1) for i in range(n)]
    return v


def bends(p):
    h = [math.atan2(b[0] - a[0], b[1] - a[1]) for a, b in zip(p, p[1:])]
    for i in range(1, len(h)):
        h[i] = h[i - 1] + math.remainder(h[i] - h[i - 1], math.tau)
    return h


def widen(p, least):
    """Opens corners tighter than `least` metres; everything else stays where it is."""
    top = 1 / least
    for step in range(60):
        h = soften(bends(p), 1)
        k = [b - a for a, b in zip(h, h[1:])]
        if step > 3 and max(map(abs, k)) < top * 1.04: break
        todo, m, cap = [i for i, v in enumerate(k) if abs(v) > top * .97], len(k) - 1, top * .97
        for _ in range(400):                       # hand what is too much to both sides
            next = set()
            for i, o in [(i, k[i] - math.copysign(cap, k[i])) for i in todo if abs(k[i]) > cap + 1e-5]:
                k[i] -= o
                for j in (max(0, i - 2), min(m, i + 2)):
                    k[j] += o / 2
                    next.add(j)
            if not next: break
            todo = sorted(next)
        a, q = h[0], [p[0]]
        for i in range(len(p) - 1):
            q.append((q[-1][0] + math.sin(a), q[-1][1] + math.cos(a)))
            if i < len(k): a += k[i]
        back = [soften([u[c] - v[c] for u, v in zip(p, q)], 14) for c in (0, 1)]
        p = metres([(v[0] + x, v[1] + z) for v, x, z in zip(q, *back)], 10 ** 9)
    return p


def apart(p, gap):
    """Pushes legs of the road that run closer than `gap` metres away from each other; None if there are none."""
    cells = {}
    for i, (x, z) in enumerate(p): cells.setdefault((int(x // gap), int(z // gap)), []).append(i)
    push, any = [[0.0] * len(p), [0.0] * len(p)], False
    for i, (x, z) in enumerate(p):
        c = (int(x // gap), int(z // gap))
        best = None
        for a in (-1, 0, 1):
            for b in (-1, 0, 1):
                for j in cells.get((c[0] + a, c[1] + b), ()):
                    # Along a hairpin the way round is short: that is no other leg.
                    d = math.dist(p[i], p[j])
                    if d < gap and abs(i - j) > 2.2 * gap and (best is None or d < best[0]): best = (d, j)
        if best and best[0] < gap - .4:
            d, j = best
            any = True
            # Across the road, to the side the other leg is not on.
            a, b = p[max(0, i - 3)], p[min(len(p) - 1, i + 3)]
            tx, tz = b[0] - a[0], b[1] - a[1]
            t = math.hypot(tx, tz)
            side = 1 if (x - p[j][0]) * -tz + (z - p[j][1]) * tx > 0 else -1
            for k, n in ((0, -tz / t), (1, tx / t)): push[k][i] = side * n * (gap - d) * .9
    if not any: return None
    push = [soften(v, 7) for v in push]
    return metres([(x + a, z + b) for (x, z), a, b in zip(p, *push)], 10 ** 9)


def rings(e):
    """Closed outlines of an area, holes as well."""
    if e['type'] == 'way':
        return [[(p['lat'], p['lon']) for p in e['geometry'] if p]]
    parts = [[(p['lat'], p['lon']) for p in m['geometry'] if p] for m in e.get('members', ()) if m['type'] == 'way' and m.get('geometry')]
    out = []
    while parts:
        r = parts.pop()
        go = True
        while r[0] != r[-1] and go:
            go = False
            for i, q in enumerate(parts):
                if q[0] == r[-1] or q[-1] == r[-1]:
                    r += (q if q[0] == r[-1] else q[::-1])[1:]
                    parts.pop(i)
                    go = True
                    break
        out.append(r)
    return out


def paint(grid, w, h, x0, z0, shape, value, CELL=CELL):
    rows = {}
    for r in shape:
        for (x, y), (p, q) in zip(r, r[1:] + r[:1]):
            if y == q: continue
            if y > q: x, y, p, q = p, q, x, y
            for j in range(max(0, math.ceil((y - z0) / CELL - .5)), min(h - 1, math.ceil((q - z0) / CELL - .5) - 1) + 1):
                rows.setdefault(j, []).append(x + (p - x) * (z0 + (j + .5) * CELL - y) / (q - y))
    done = []
    for j, c in rows.items():
        c.sort()
        for a, b in zip(c[::2], c[1::2]):
            for i in range(max(0, math.ceil((a - x0) / CELL - .5)), min(w - 1, math.ceil((b - x0) / CELL - .5) - 1) + 1):
                grid[j * w + i] = value
                done.append(j * w + i)
    return done


def pack(b):
    out = bytearray()
    i = 0
    while i < len(b):
        n = 1
        while n < 255 and i + n < len(b) and b[i + n] == b[i]: n += 1
        out += bytes((n, b[i]))
        i += n
    return bytes(out)


AROUND, OUT, ROUND = 768, 256, 40000.0      # points of the land beyond the edge, and how far it goes
SEA, ROCK, TOWN = 3, 4, 5
WIDES = {'wood': FOREST, 'forest': FOREST, 'scrub': SCRUB, 'heath': SCRUB, 'bare_rock': ROCK, 'scree': ROCK, 'quarry': ROCK, 'shingle': ROCK,
         'water': SEA, 'residential': TOWN, 'industrial': TOWN, 'commercial': TOWN}


def hills(files, cache, size, here, back, base):
    """The land beyond the edge, in rings that get wider: heights and what grows there."""
    step = 25.0
    n = int(30000 / step)
    cover, areas = bytearray(b'\xff' * (n * n)), []
    seen = set()
    for e in (e for f in files for e in json.load(open(f))['elements']):
        if (e['type'], e['id']) in seen: continue
        seen.add((e['type'], e['id']))
        t = e.get('tags', {})
        value = WIDES.get(t.get('natural') or t.get('landuse'), OPEN)
        shape = [[here(*p) for p in r] for r in rings(e) if len(r) > 2]
        big = abs(sum(x * q - p * y for r in shape for (x, y), (p, q) in zip(r, r[1:] + r[:1])) / 2)
        if big > 2000: areas.append((value == SEA, -big, value, shape))
    for _, _, value, shape in sorted(areas, key=lambda a: a[:2]): paint(cover, n, n, -15000, -15000, shape, value, step)
    fine, wide = Heights(cache, 12), Heights(cache, 9)
    spots = []
    for y in range(OUT):
        for i in range(AROUND):
            a = i / AROUND * math.tau
            c, s = math.cos(a), math.sin(a)
            edge = min((size[0] / 2 - 6) / max(abs(c), 1e-9), (size[1] / 2 - 6) / max(abs(s), 1e-9))
            g = edge * (ROUND / edge) ** (y / (OUT - 1))
            spots.append((c * g, s * g, g))
    where = lambda t, few: [t.spot(*back(x, z)) for x, z, g in spots if few(g)]
    fine.ready(where(fine, lambda g: g < 16500))
    wide.ready(where(wide, lambda g: g > 13000))
    high, land = array.array('h'), bytearray()
    for x, z, g in spots:
        h, k = 0, min(1, max(0, (g - 13000) / 3000))
        if k < 1: h += fine.at(*fine.spot(*back(x, z))) * (1 - k)
        if k > 0: h += wide.at(*wide.spot(*back(x, z))) * k
        i, j = int((x + 15000) // step), int((z + 15000) // step)
        v = cover[j * n + i] if 0 <= i < n and 0 <= j < n else 255
        if h < .5: h, v = 0, SEA
        high.append(round((h - base) * 4))
        land.append(v)
    rows = bytearray()
    for y in range(OUT):                      # steps from one point to the next pack best
        last = high[(y - 1) * AROUND] if y else 0
        for v in high[y * AROUND:(y + 1) * AROUND]:
            rows += struct.pack('<H', (v - last) & 0xffff)
            last = v
    return b'HILL1\0\0\0' + struct.pack('<2If', AROUND, OUT, ROUND) + bytes(rows[::2] + rows[1::2]) + bytes(land)


def make(job):
    id, cache, folder = job
    R = ROADS[id]
    all = json.load(open(os.path.join(cache, 'all_%s.json' % R.get('data', id))))['elements']
    whole = json.load(open(os.path.join(cache, 'rel_%s.json' % R.get('data', id))))['elements']
    la0, lo0 = R['way'][0]
    k = math.cos(math.radians(la0))
    flat = lambda la, lo: ((lo - lo0) * 111320 * k, -(la - la0) * 111320)   # east, south
    ways = [w for w in all if 'highway' in w.get('tags', {}) and 'geometry' in w]
    line, keys = route(ways, R['way'], flat)
    line, off = smooth(line, R['soft'])
    drawn = metres(line, R.get('skip', 0) + R['long'])[R.get('skip', 0):]
    road = widen(drawn, R.get('least', 15))
    for _ in range(40):
        q = apart(road, 15.0)
        if not q: break
        road = widen(q, R.get('least', 15))
    moved = max(min(math.dist(a, b) for b in drawn[max(0, i - 400):i + 400]) for i, a in enumerate(road) if i % 5 == 0 and drawn[max(0, i - 400):i + 400])
    lo = [min(p[c] for p in road) for c in (0, 1)]
    hi = [max(p[c] for p in road) for c in (0, 1)]
    mid = [(lo[c] + hi[c]) / 2 for c in (0, 1)]
    size = [math.ceil((hi[c] - lo[c] + 2 * MARGIN) / 160) * 160 for c in (0, 1)]
    here = lambda la, lo: tuple(v - m for v, m in zip(flat(la, lo), mid))
    back = lambda x, z: (la0 - (z + mid[1]) / 111320, lo0 + (x + mid[0]) / 111320 / k)
    road = [(x - mid[0], z - mid[1]) for x, z in road]

    arms = sides(ways, keys, here, road, R.get('least', 15) < 11)
    arms = [a for a in arms if a[0] not in R.get('drop', ())]
    parts = pieces(ways, keys, here, road, R.get('broad', 0)) if 'turns' in R else []

    # Heights near by and far away; both reach beyond their square a little.
    def grid(step, half, zoom, sigma):
        n = [int(math.ceil(v / step)) * 2 + 7 for v in half]
        t = Heights(cache, zoom)
        at = [t.spot(*back((i - n[0] // 2) * step, (j - n[1] // 2) * step)) for j in range(n[1]) for i in range(n[0])]
        t.ready(at)
        return n, blur([t.at(*p) for p in at], n[0], n[1], sigma / step)
    nn, near = grid(NEAR, [v / 2 for v in size], 13, R['hill'])
    fn, far = grid(FAR, [v / 2 + REACH for v in size], 10, 150)
    def high(x, z):
        x, z = x / NEAR + nn[0] // 2, z / NEAR + nn[1] // 2
        i, j = int(x), int(z)
        u, v, q = x - i, z - j, j * nn[0] + i
        return (near[q] * (1 - u) + near[q + 1] * u) * (1 - v) + (near[q + nn[0]] * (1 - u) + near[q + nn[0] + 1] * u) * v
    base = math.floor(min(high(*p) for p in road))

    # Land cover, large areas first.
    w, h = [int(v / CELL) for v in size]
    x0, z0 = -size[0] / 2, -size[1] / 2
    cover, areas = bytearray(w * h), []
    full = {e['id'] for e in whole}
    for e in [e for e in all if e['type'] == 'way' or e['id'] not in full] + whole:
        t = e.get('tags', {})
        kind = t.get('natural') or t.get('landuse')
        if not kind or 'highway' in t: continue
        value = FOREST if kind in ('forest', 'wood') else SCRUB if kind == 'scrub' else LAKE if kind == 'water' else OPEN if kind in OPENS else None
        if value is None or (e['type'] == 'way' and len(e.get('geometry', ())) < 4): continue
        shape = [[here(*p) for p in r] for r in rings(e) if len(r) > 2]
        big = abs(sum(x * q - p * y for r in shape for (x, y), (p, q) in zip(r, r[1:] + r[:1])) / 2)
        areas.append((value == LAKE, -big, value, shape))
    lakes = []
    for lake, big, value, shape in sorted(areas, key=lambda a: a[:2]):
        if lake and (-big < 1200 or len(lakes) >= 230): continue
        done = paint(cover, w, h, x0, z0, shape, LAKE + len(lakes) if lake else value)
        if lake and done:
            y = sorted(high(x0 + (c % w + .5) * CELL, z0 + (c // w + .5) * CELL) for c in done)
            lakes.append(y[len(y) // 3])

    # Buildings that can be seen from the road.
    homes, cells = [], {}
    for i, (x, z) in enumerate(road): cells.setdefault((int(x // 40), int(z // 40)), []).append(i)
    for e in all:
        if e['type'] != 'way' or 'building' not in e['tags']: continue
        p = [here(q['lat'], q['lon']) for q in e['geometry'] if q]
        if len(p) < 4: continue
        area = abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(p, p[1:] + p[:1])) / 2)
        x, z = sum(a[0] for a in p[:-1]) / (len(p) - 1), sum(a[1] for a in p[:-1]) / (len(p) - 1)
        c = (int(x // 40), int(z // 40))
        close = [math.dist(road[i], (x, z)) for a in range(-4, 5) for b in range(-4, 5) for i in cells.get((c[0] + a, c[1] + b), ())]
        if area < 12 or not close or not 9 < min(close) < 150: continue
        a, b = max(zip(p, p[1:]), key=lambda s: math.dist(*s))
        t = e['tags']
        kind = 1 if t['building'] == 'greenhouse' else 2 if t.get('shelter_type') == 'public_transport' else 3 if t['building'] == 'ruins' else 0
        homes.append((x, z, math.atan2(b[0] - a[0], b[1] - a[1]), area, kind, math.dist(a, b)))

    out = bytearray(b'ROAD1\0\0\0')
    out += struct.pack('<2f3f', *size, NEAR, FAR, CELL) + struct.pack('<f', base)
    out += struct.pack('<8I', len(road), nn[0], nn[1], fn[0], fn[1], len(lakes), len(homes), len(arms))
    for p in road: out += struct.pack('<2f', *p)
    for g in (near, far): out += b''.join(struct.pack('<h', max(-32768, min(32767, round((v - base) * 20 if g is near else (v - base) * 4)))) for v in g)
    for v in lakes: out += struct.pack('<f', v - base)
    for v in homes: out += struct.pack('<4f', *v[:4])
    c = pack(cover)
    out += struct.pack('<I', len(c)) + c
    for s, rank, half, hard, p, _ in arms:
        out += struct.pack('<If3I', s, half, rank, hard, len(p)) + b''.join(struct.pack('<2f', *q) for q in p)
    for v in homes: out += struct.pack('<Bf', *v[4:])   # what it is, and its longest wall
    if parts: out += struct.pack('<I', len(parts)) + b''.join(struct.pack('<If4B', *v) for v in parts)
    os.makedirs(os.path.join(folder, id), exist_ok=True)
    with open(os.path.join(folder, id, 'land.road'), 'wb') as f: f.write(out)
    files = sorted(glob.glob(os.path.join(cache, 'wide_%s_*.json' % R.get('data', id))))
    if files:
        with open(os.path.join(folder, id, 'hills.road'), 'wb') as f: f.write(hills(files, cache, size, here, back, base))
    # The packed one was made from the last map.
    if os.path.exists(os.path.join(folder, id, 'land.road.br')): os.remove(os.path.join(folder, id, 'land.road.br'))

    close = min((math.dist(road[i], road[j]) for i in range(0, len(road), 4) for j in range(i + 48, min(len(road), i + 500), 3)), default=99)
    bend = [0.0] * len(road)
    for i in range(6, len(road) - 6):
        a, b, c = road[i - 6], road[i], road[i + 6]
        d = math.atan2(c[0] - b[0], c[1] - b[1]) - math.atan2(b[0] - a[0], b[1] - a[1])
        bend[i] = abs(math.atan2(math.sin(d), math.cos(d))) / 6
    y = [high(*p) for p in road]
    n = [cover.count(v) / len(cover) * 100 for v in (FOREST, OPEN, SCRUB)]
    return ('%-7s %5d m, %4.0f x %4.0f m, smoothed by %.1f m, corners opened by %.1f m, legs %.0f m apart, tightest %3.0f m, corners under 60 m: %3d m, road %4.0f to %4.0f m, end %4.0f -> %4.0f, '
            'forest %.0f open %.0f scrub %.0f %%, %d lakes, %d buildings, %d side roads %s, %d kB') % (
        id, len(road), *size, off, moved, close, 1 / max(bend), sum(b > 1 / 60 for b in bend), min(y), max(y), y[0], y[-1], *n, len(lakes), len(homes), len(arms), [sum(a[1] == k for a in arms) for k in (5, 4, 3, 2, 1)], len(out) // 1024)


if __name__ == '__main__':
    cache, folder = sys.argv[1:3]
    os.makedirs(folder, exist_ok=True)
    with ProcessPoolExecutor(6) as p:
        for t in p.map(make, [(i, cache, folder) for i in sys.argv[3:] or ROADS]): print(t, flush=True)
