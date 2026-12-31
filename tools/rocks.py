"""Makes the rocks of the game from scanned ones: free (CC0) scans from polyhaven.com.

    python3 -I tools/rocks.py fetch DIR
    blender -b --factory-startup --python-exit-code 1 --python tools/rocks.py -- DIR
    cargo run --release --example rocks -- DIR

Boulders: each scan of some ten thousand triangles is baked into three light models, whose normal
map keeps what the triangles lost. All share one picture.
Cliffs: one square that repeats, with its colour, its height, which `src/render/cliffs.rs` gives to
the banks beside the road, and normals of all that is finer than those triangles.
"""
import json, os, subprocess, sys

DIR = os.path.abspath(sys.argv[-1])
CLIFF = 'marble_cliff_03'  # by Amal Kumar
SETS = ['rock_moss_set_01', 'rock_moss_set_02']  # by Kless Gyzen


def fetch():
    get = lambda url, to: subprocess.run(['curl', '-sSf', '-m', '100', '-A', 'asset-fetch/1.0', url, '-o', to], check=True)
    jobs = []
    for n in [CLIFF, *SETS]:
        os.makedirs(f'{DIR}/{n}/textures', exist_ok=True)
        get(f'https://api.polyhaven.com/files/{n}', f'{DIR}/{n}/files.json')
        f = json.load(open(f'{DIR}/{n}/files.json'))
        if n == CLIFF:
            jobs += [(f[k]['2k'][e]['url'], f'{n}/{k}.{e}') for k, e in [('Diffuse', 'jpg'), ('nor_gl', 'jpg'), ('Displacement', 'png')]]
        else:
            g = f['gltf']['2k']['gltf']
            jobs += [(g['url'], f'{n}/m.gltf')] + [(v['url'], f'{n}/{p}') for p, v in g['include'].items()]
    for url, to in jobs:
        assert url.startswith('https://dl.polyhaven.org/') and '..' not in to, url
        get(url, f'{DIR}/{to}')


if 'fetch' in sys.argv:
    fetch()
    sys.exit()

import bpy  # noqa: E402
import numpy as np  # noqa: E402
from mathutils import Vector  # noqa: E402
from mathutils.bvhtree import BVHTree  # noqa: E402

LIGHT = np.array([0.2126, 0.7152, 0.0722])
linear = lambda c: np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
srgb = lambda c: np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)


def picture(path):
    i = bpy.data.images.load(path)
    i.colorspace_settings.name = 'Non-Color'
    return pixels(i)


def pixels(i):
    p = np.empty(len(i.pixels), np.float32)
    i.pixels.foreach_get(p)
    return p.reshape(i.size[1], i.size[0], 4)[..., :3].astype(float)


def write(p, name, quality):
    h, w = p.shape[:2]
    i = bpy.data.images.new(name, w, h)
    i.colorspace_settings.name = 'Non-Color'
    i.pixels.foreach_set(np.dstack([np.clip(p, 0, 1), np.ones((h, w))]).astype(np.float32).ravel())
    i.filepath_raw, i.file_format = f'{DIR}/{name}.png', 'PNG'
    i.save()
    subprocess.run(['cwebp', '-quiet', '-q', str(quality), '-m', '6', '-sharp_yuv', f'{DIR}/{name}.png', '-o', f'{DIR}/{name}.webp'], check=True)


def even(c, light, grey):
    """Less colour, and the same brightness on average: the stage gives the rock its tone."""
    c = linear(c)
    l = (c @ LIGHT)[..., None]
    c = l * grey + c * (1 - grey)
    return srgb(c * light / (c @ LIGHT).mean())


def cliff():
    d = f'{DIR}/{CLIFF}'
    # The scan is 5.75 m wide and its heights span 0.46 m.
    step, deep = 5.748 / 2048, 0.46
    h = picture(f'{d}/Displacement.png')[..., 0]
    n = picture(f'{d}/nor_gl.jpg') * 2 - 1
    z = np.maximum(n[..., 2], 0.15)
    # Without the slopes that the triangles have.
    f = np.fft.fftfreq(2048, step)
    soft = np.fft.ifft2(np.fft.fft2(h) * np.exp(-2 * (np.pi * 0.17) ** 2 * (f[:, None] ** 2 + f ** 2))).real * deep
    x = -n[..., 0] / z - (np.roll(soft, -1, 1) - np.roll(soft, 1, 1)) / (2 * step)
    y = -n[..., 1] / z - (np.roll(soft, -1, 0) - np.roll(soft, 1, 0)) / (2 * step)
    n = np.dstack([-x, -y, np.ones_like(x)])
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    half = lambda p: (p[::2, ::2] + p[1::2, ::2] + p[::2, 1::2] + p[1::2, 1::2]) / 4
    lo, hi = np.quantile(h, [0.005, 0.995])
    write(half(np.dstack([n[..., 0] * 0.5 + 0.5, n[..., 1] * 0.5 + 0.5, (h - lo) / (hi - lo)])), 'cliff_n', 88)
    write(half(even(picture(f'{d}/Diffuse.jpg'), 0.25, 0.6)), 'cliff_a', 82)


def only(*l):
    bpy.ops.object.select_all(action='DESELECT')
    for o in l:
        o.select_set(True)
    bpy.context.view_layer.objects.active = l[-1]


def bake(kind, size):
    """What the high models show, on the surface of the light ones."""
    img = bpy.data.images.new(kind, size, size, float_buffer=True)
    img.colorspace_settings.name = 'Non-Color'
    for low, high in pairs:
        m = low.data.materials[0]
        t = m.node_tree.nodes.get('to') or m.node_tree.nodes.new('ShaderNodeTexImage')
        t.name, t.image = 'to', img
        m.node_tree.nodes.active = t
    sc = bpy.context.scene
    sc.render.engine, sc.cycles.samples, sc.cycles.device = 'CYCLES', 1, 'CPU'
    for low, high in pairs:
        only(high, low)
        size_of = max(low.dimensions)
        bpy.ops.object.bake(type=kind, use_selected_to_active=True, cage_extrusion=0.09 * size_of, max_ray_distance=0.25 * size_of, margin=6, use_clear=False)
    return pixels(img)


def shade(o, tree):
    """Darkness of hollows, moss on top, and a tone of its own for each corner."""
    me = o.data
    rays = np.random.default_rng(3).normal(size=(40, 3))
    rays /= np.linalg.norm(rays, axis=1, keepdims=True)
    a = me.color_attributes.new('Color', 'FLOAT_COLOR', 'POINT')
    for v in me.vertices:
        l = [Vector(r) if v.normal.dot(Vector(r)) > 0 else -Vector(r) for r in rays]
        free = [tree.ray_cast(v.co + v.normal * 0.012, r, 0.5)[0] is None and not (r.z < 0 and v.co.z < 0.3 * -r.z) for r in l]
        w = [max(v.normal.dot(r), 0.05) for r in l]
        ao = sum(w * f for w, f in zip(w, free)) / sum(w)
        up = max(0.0, min(1.0, (v.normal.z - 0.15) / 0.75))
        a.data[v.index].color = (0.25 + 0.75 * ao, up, 0.5, 1)


cliff()
bpy.ops.wm.read_factory_settings(use_empty=True)
pairs = []
for s in SETS:
    old = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=f'{DIR}/{s}/m.gltf')
    for o in sorted((o for o in set(bpy.data.objects) - old if o.type == 'MESH'), key=lambda o: o.name):
        name = 'rock_' + 'abcdefghijklmnop'[len(pairs) // 3]
        o.parent = None
        only(o)
        bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
        p = np.array([v.co for v in o.data.vertices])
        lo, hi = p.min(0), p.max(0)
        # One metre long, standing in the middle.
        p = (p - [(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, lo[2]]) / max(hi[:2] - lo[:2])
        if hi[1] - lo[1] > hi[0] - lo[0]:
            p = np.stack([p[:, 1], -p[:, 0], p[:, 2]], 1)
        o.data.vertices.foreach_set('co', p.ravel())
        o.data.update()
        # Its own brightness varies little: only one picture, one tone.
        for m in o.data.materials:
            m.node_tree.nodes['Principled BSDF'].inputs['Metallic'].default_value = 0
        o.name = name
        tree = BVHTree.FromObject(o, bpy.context.evaluated_depsgraph_get())
        for lod, tris in enumerate([620, 170, 44]):
            w = o.copy()
            w.data = o.data.copy()
            w.name = w.data.name = f'{name}_LOD{lod}'
            bpy.context.collection.objects.link(w)
            only(w)
            bpy.ops.object.mode_set(mode='EDIT')
            bpy.ops.mesh.select_all(action='SELECT')
            bpy.ops.mesh.remove_doubles(threshold=1e-5)
            bpy.ops.object.mode_set(mode='OBJECT')
            d = w.modifiers.new('less', 'DECIMATE')
            d.ratio = tris / sum(len(f.vertices) - 2 for f in w.data.polygons)
            bpy.ops.object.modifier_apply(modifier='less')
            bpy.ops.object.shade_smooth()
            for k in list(w.data.uv_layers):
                w.data.uv_layers.remove(k)
            w.data.uv_layers.new(name='uv')
            bpy.ops.object.mode_set(mode='EDIT')
            bpy.ops.mesh.select_all(action='SELECT')
            bpy.ops.uv.smart_project(angle_limit=1.25, island_margin=0)
            bpy.ops.object.mode_set(mode='OBJECT')
            # Those further away get less of the picture.
            uv = w.data.uv_layers[0].data
            area = sum(f.area for f in w.data.polygons) ** 0.5
            for q in uv:
                q.uv = q.uv * area * [1, 0.45, 0.22][lod]
            shade(w, tree)
            pairs.append((w, o))

stone = bpy.data.materials.new('stone')
stone.use_nodes = True
for low, _ in pairs:
    low.data.materials.clear()
    low.data.materials.append(stone)
only(*[p[0] for p in pairs])
bpy.ops.object.mode_set(mode='EDIT')
bpy.ops.mesh.select_all(action='SELECT')
bpy.ops.uv.select_all(action='SELECT')
bpy.ops.uv.pack_islands(rotate=False, margin=0.002)
bpy.ops.object.mode_set(mode='OBJECT')

n = bake('NORMAL', 2048)
sc = bpy.context.scene
sc.render.bake.use_pass_direct = sc.render.bake.use_pass_indirect = False
c = bake('DIFFUSE', 2048)
full = c.sum(2) > 0
light = (c[full] @ LIGHT)
print('ROCKS', len(pairs) // 3, 'covered', full.mean().round(2), 'light', light.mean().round(3))
c = c * 0.55 + (c @ LIGHT)[..., None] * 0.45
c[~full] = c[full].mean(0)
n[~full | (n.sum(2) < 0.4)] = [0.5, 0.5, 1]
write(srgb(c * 0.17 / light.mean()), 'rocks_c', 78)
write(n, 'rocks_n', 78)

for i, (img, at) in enumerate([('rocks_c', 'Base Color'), ('rocks_n', None)]):
    t = stone.node_tree.nodes.new('ShaderNodeTexImage')
    t.image = bpy.data.images.load(f'{DIR}/{img}.webp')
    b = stone.node_tree.nodes['Principled BSDF']
    if at:
        stone.node_tree.links.new(t.outputs[0], b.inputs[at])
    else:
        t.image.colorspace_settings.name = 'Non-Color'
        k = stone.node_tree.nodes.new('ShaderNodeNormalMap')
        stone.node_tree.links.new(t.outputs[0], k.inputs['Color'])
        stone.node_tree.links.new(k.outputs[0], b.inputs['Normal'])
stone.node_tree.nodes.remove(stone.node_tree.nodes['to'])
b.inputs['Roughness'].default_value = 0.88
b.inputs['Metallic'].default_value = 0
only(*[p[0] for p in pairs])
bpy.ops.export_scene.gltf(filepath=f'{DIR}/rocks.glb', use_selection=True, export_image_format='AUTO', export_vertex_color='ACTIVE', export_all_vertex_colors=False)
size = {}
for low, _ in pairs[::3]:
    p = np.array([v.co for v in low.data.vertices])
    x, y, z = p.max(0) - p.min(0)
    size[low.name[:-5]] = {'size': [round(float(v), 3) for v in (x, z, y)], 'r': round(float(x + y) / 4, 3), 'h': round(float(z) * 0.9, 3)}
json.dump(size, open(f'{DIR}/rocks.json', 'w'))
print('ROCKS', size)
