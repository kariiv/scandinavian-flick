"""Cars as lists of triangles with their crash cloth: reading and writing the files that
`examples/car.rs` unpacks and packs. For Blender's Python, which has numpy."""
import json, struct
import numpy as np

CT = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}
RIGID, TRIM, NONE = 32768, 16384, 65535


def turn(q):
    x, y, z, w = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


class Prim:
    """Triangles of one material: corners in the car, and for each the cloth node it follows."""

    def __init__(self, mat, p, n, uv, col, idx, part=None, node=None, flag=None):
        self.mat, self.p, self.n, self.uv, self.col, self.idx = mat, p, n, uv, col, idx
        k = len(p)
        self.part = np.full(k, -1) if part is None else part
        self.node = np.zeros(k, int) if node is None else node
        self.flag = np.zeros(k, int) if flag is None else flag

    def keep(self, tri):
        """Only some of the triangles."""
        idx = self.idx.reshape(-1, 3)[tri]
        used, new = np.unique(idx, return_inverse=True)
        self.idx = new.reshape(-1)
        for k in ('p', 'n', 'uv', 'col', 'part', 'node', 'flag'):
            setattr(self, k, getattr(self, k)[used])


class Part:
    """Cloth of one part of the body."""

    def __init__(self, name, kind, x, n, stiff, links):
        self.name, self.kind, self.x, self.n, self.stiff, self.links = name, kind, x, n, stiff, links


class Car:
    def __init__(self, glb, skin=None):
        b = open(glb, 'rb').read()
        k = struct.unpack('<I', b[12:16])[0]
        self.j = j = json.loads(b[20:20 + k])
        bin = b[28 + k:]

        def get(i):
            a = j['accessors'][i]
            v = j['bufferViews'][a['bufferView']]
            c, t = NC[a['type']], CT[a['componentType']]
            size = c * np.dtype(t).itemsize
            step = v.get('byteStride') or size
            at = v.get('byteOffset', 0) + a.get('byteOffset', 0)
            raw = np.frombuffer(bin, np.uint8, offset=at, count=(a['count'] - 1) * step + size)
            r = np.lib.stride_tricks.as_strided(raw, (a['count'], size), (step, 1)).copy().view(t).reshape(-1, c)
            if a['type'] == 'SCALAR':
                return r.reshape(-1).astype(int)
            r = r.astype(float)
            if a.get('normalized'):
                r = np.maximum(r / {5120: 127, 5121: 255, 5122: 32767, 5123: 65535}[a['componentType']], -1)
            return r

        self.mats = j['materials']
        self.name = [m['name'] for m in self.mats]
        self.images = []
        for i in j.get('images', []):
            v = j['bufferViews'][i['bufferView']]
            self.images.append(bin[v.get('byteOffset', 0):][:v['byteLength']])
        nodes = j['nodes']
        up = [None] * len(nodes)
        for i, x in enumerate(nodes):
            for c in x.get('children', []):
                up[c] = i

        def world(i):
            x = nodes[i]
            m = np.eye(4)
            m[:3, :3] = turn(x.get('rotation', [0, 0, 0, 1])) * np.array(x.get('scale', [1, 1, 1]))
            m[:3, 3] = x.get('translation', [0, 0, 0])
            return m if up[i] is None else world(up[i]) @ m

        self.parts, order = {}, []
        own = first = None
        if skin:
            b = open(skin, 'rb').read()
            k = struct.unpack('<I', b[4:8])[0]
            s = json.loads(b[8:8 + k])
            take = lambda n, t: np.frombuffer(b, t, offset=8 + k + s['arrays'][n][1], count=s['arrays'][n][2])
            x, n = take('x', np.float32).reshape(-1, 3).astype(float), take('n', np.float32).reshape(-1, 3).astype(float)
            stiff, links = take('stiff', np.float32).copy(), take('links', np.uint16).reshape(-1, 2).astype(int)
            own = take('own', np.uint16).astype(int)
            first = {(m, p): (f, c) for m, p, f, c in s['prims']}
            of = np.zeros(len(x), int)
            starts = []
            for i, p in enumerate(s['parts']):
                a, c = p['first'], p['count']
                of[a:a + c] = i
                starts.append(a)
                l = links[(links[:, 0] >= a) & (links[:, 0] < a + c)] - a
                self.parts[p['name']] = Part(p['name'], p['kind'], x[a:a + c], n[a:a + c], stiff[a:a + c], l)
                order.append(p['name'])
            starts = np.array(starts)
        self.order = order
        # Places: name, what they hang from, turn, middle, triangles.
        self.spots = []
        for i, x in enumerate(nodes):
            m = world(i)
            r = m[:3, :3] / np.linalg.norm(m[:3, :3], axis=0)
            prims = []
            if 'mesh' in x:
                for k, p in enumerate(j['meshes'][x['mesh']]['primitives']):
                    a = p['attributes']
                    pos = get(a['POSITION'])
                    t = Prim(p['material'], pos @ m[:3, :3].T + m[:3, 3], get(a['NORMAL']) @ r.T,
                             get(a['TEXCOORD_0']) if 'TEXCOORD_0' in a else np.zeros((len(pos), 2)),
                             get(a['COLOR_0']) if 'COLOR_0' in a else np.ones((len(pos), 4)), get(p['indices']))
                    if own is not None and (x['mesh'], k) in first:
                        f, c = first[x['mesh'], k]
                        o = own[f:f + c]
                        t.flag = np.where(o == NONE, NONE, o & (RIGID | TRIM))
                        g = np.where(o == NONE, 0, o & (TRIM - 1))
                        t.part = np.where(o == NONE, -1, of[g])
                        t.node = g - starts[of[g]]
                    prims.append(t)
            self.spots.append(dict(name=x['name'], up=up[i], r=r, at=m[:3, 3].copy(), prims=prims,
                                   rot=x.get('rotation') if up[i] is None else None))

    def spot(self, name):
        return next(s for s in self.spots if s['name'] == name)

    def drop(self, part):
        """Takes away a part: its cloth, its triangles and its places."""
        k = self.order.index(part)
        self.order.remove(part)
        del self.parts[part]
        for s in self.spots:
            for p in s['prims']:
                p.keep(~((p.part == k) & (p.flag != NONE))[p.idx.reshape(-1, 3)].any(1))
                p.part = np.where(p.part > k, p.part - 1, p.part)
            s['prims'] = [p for p in s['prims'] if len(p.idx)]

    def tidy(self):
        """Takes away places without a name."""
        new, k = {}, 0
        for i, s in enumerate(self.spots):
            if s['name']:
                new[i] = k
                k += 1
        self.spots = [dict(s, up=None if s['up'] is None else new[s['up']]) for s in self.spots if s['name']]

    def save(self, glb, skin, name):
        self.tidy()
        j, bin, acc, views = self.j, bytearray(), [], []

        def put(a, kind, norm=False):
            while len(bin) % 4:
                bin.append(0)
            views.append(dict(buffer=0, byteOffset=len(bin), byteLength=a.nbytes))
            code = next(k for k, t in CT.items() if t == a.dtype.type)
            d = dict(bufferView=len(views) - 1, componentType=code, count=len(a), type=kind)
            if norm:
                d['normalized'] = True
            acc.append(d)
            bin.extend(a.tobytes())
            return len(acc) - 1

        starts = dict(zip(self.order, np.cumsum([0] + [len(self.parts[p].x) for p in self.order])))
        start = np.array([starts[p] for p in self.order])
        nodes, meshes, prims, own = [], [], [], []
        for s in self.spots:
            x = dict(name=s['name'])
            t = s['at']
            if s['up'] is not None:
                t = t - self.spots[s['up']]['at']
                assert np.allclose(self.spots[s['up']]['r'], np.eye(3), atol=1e-5)
            x['translation'] = [round(float(v), 6) for v in t]
            if s['rot']:
                x['rotation'] = s['rot']
            nodes.append(x)
            if s['prims']:
                x['mesh'] = len(meshes)
                m = []
                for p in s['prims']:
                    assert len(p.p) < 65536 and p.idx.max() < len(p.p)
                    n = p.n / np.maximum(np.linalg.norm(p.n, axis=1, keepdims=True), 1e-9)
                    a = dict(POSITION=put(((p.p - s['at']) @ s['r']).astype(np.float32), 'VEC3'),
                             NORMAL=put(np.round(n @ s['r'] * 127).astype(np.int8), 'VEC3', True),
                             TEXCOORD_0=put(np.round(np.clip(p.uv, 0, 1) * 65535).astype(np.uint16), 'VEC2', True),
                             COLOR_0=put(np.round(np.clip(p.col, 0, 1) * 255).astype(np.uint8), 'VEC4', True))
                    prims.append([len(meshes), len(m), sum(len(o) for o in own), len(p.p)])
                    m.append(dict(attributes=a, indices=put(p.idx.astype(np.uint16), 'SCALAR'), material=p.mat))
                    own.append(np.where(p.flag == NONE, NONE, start[p.part] + p.node + np.where(p.flag == NONE, 0, p.flag)))
                meshes.append(dict(primitives=m))
        for i, s in enumerate(self.spots):
            if s['up'] is not None:
                nodes[s['up']].setdefault('children', []).append(i)
        images = []
        for i, b in enumerate(self.images):
            while len(bin) % 4:
                bin.append(0)
            views.append(dict(buffer=0, byteOffset=len(bin), byteLength=len(b)))
            bin.extend(b)
            images.append(dict(name=f'{name}_{i}', mimeType='image/webp', bufferView=len(views) - 1))
        out = dict(asset=dict(version='2.0', generator='tools/' + name + '.py'), scene=0,
                   scenes=[dict(nodes=[i for i, s in enumerate(self.spots) if s['up'] is None])], nodes=nodes, meshes=meshes,
                   materials=self.mats, textures=j['textures'], samplers=j['samplers'], images=images, accessors=acc,
                   bufferViews=views, buffers=[dict(byteLength=len(bin))], extensionsUsed=j['extensionsUsed'])
        t = json.dumps(out, separators=(',', ':')).encode()
        t += b' ' * (-len(t) % 4)
        bin += b'\0' * (-len(bin) % 4)
        open(glb, 'wb').write(struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(bin)) + struct.pack('<II', len(t), 0x4E4F534A)
                              + t + struct.pack('<II', len(bin), 0x4E4942) + bin)
        # The cloth.
        P = [self.parts[p] for p in self.order]
        x = np.concatenate([p.x for p in P])
        n = np.concatenate([p.n for p in P])
        n = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
        links = np.concatenate([p.links + s for p, s in zip(P, start)])
        assert len(x) < TRIM
        arrays, body = {}, b''
        for k, a, t in (('x', x, np.float32), ('n', n, np.float32), ('stiff', np.concatenate([p.stiff for p in P]), np.float32),
                        ('links', links, np.uint16), ('own', np.concatenate(own), np.uint16)):
            a = a.reshape(-1).astype(t)
            arrays[k] = ['Uint16Array' if t == np.uint16 else 'Float32Array', len(body), len(a)]
            body += a.tobytes()
        t = json.dumps(dict(id=name, nodes=len(x), vertices=sum(len(o) for o in own),
                            parts=[dict(name=p.name, kind=p.kind, first=int(s), count=len(p.x)) for p, s in zip(P, start)],
                            prims=prims, arrays=arrays), separators=(',', ':')).encode()
        t += b' ' * (-len(t) % 4)
        open(skin, 'wb').write(b'SKN1' + struct.pack('<I', len(t)) + t + body)
