#!/usr/bin/env python3
"""Build a UV2 atlased Mall GLB and pack offline Cycles lighting.
Run: PYTHON=python3 BLENDER=blender sh examples/last_lantern/tools/blender/bake_mall_lightmap.sh
Tool-only requirements: Blender 4.3+, numpy, SciPy, Pillow and xatlas 0.0.11.
"""
import argparse
import copy
import io
import json
from pathlib import Path
import struct

import numpy as np

HERE = Path(__file__).resolve().parent
ASSETS = HERE.parents[1] / 'assets/models/midnight_mall'
SOURCE = ASSETS / 'shopping-mall-interior.glb'


def read_glb(path):
    data = path.read_bytes()
    magic, version, size, nj, jt = struct.unpack_from('<4sIII4s', data)
    assert (magic, version, size, jt) == (b'glTF', 2, len(data), b'JSON')
    nb, bt = struct.unpack_from('<I4s', data, 20 + nj)
    assert bt == b'BIN\0'
    return json.loads(data[20:20 + nj]), bytearray(data[28 + nj:28 + nj + nb])


def view(doc, binary, data, target=None):
    binary.extend(bytes(-len(binary) % 4))
    record = dict(buffer=0, byteOffset=len(binary), byteLength=len(data))
    if target:
        record['target'] = target
    idx = len(doc['bufferViews'])
    doc['bufferViews'].append(record)
    binary.extend(data)
    return idx


def write_glb(path, doc, binary):
    binary.extend(bytes(-len(binary) % 4))
    doc['buffers'][0]['byteLength'] = len(binary)
    js = json.dumps(doc, separators=(',', ':')).encode()
    js += b' ' * (-len(js) % 4)
    path.write_bytes(struct.pack('<4sIII4s', b'glTF', 2, 28 + len(js) + len(binary),
                                 len(js), b'JSON') + js +
                     struct.pack('<I4s', len(binary), b'BIN\0') + binary)


DTYPES = {5126: '<f4', 5123: '<u2', 5125: '<u4'}
WIDTH = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}


def get_accessor(doc, binary, idx):
    a = doc['accessors'][idx]
    b = doc['bufferViews'][a['bufferView']]
    assert not a.get('sparse')
    dtype, width = DTYPES[a['componentType']], WIDTH[a['type']]
    size = np.dtype(dtype).itemsize
    return np.ndarray((a['count'], width), dtype=dtype, buffer=binary,
                      offset=b.get('byteOffset', 0) + a.get('byteOffset', 0),
                      strides=(b.get('byteStride', size * width), size)).copy()


def add_accessor(doc, binary, data, kind, key, target, normalized=False):
    if key == 5126:
        data = np.asarray(data, dtype='<f4')
    else:
        data = np.asarray(data, dtype=DTYPES[key])
    a = dict(bufferView=view(doc, binary, data.tobytes(), target), componentType=key,
             count=len(data), type=kind)
    if normalized:
        a['normalized'] = True
    a.update(min=data.reshape(len(data), -1).min(axis=0).tolist(),
             max=data.reshape(len(data), -1).max(axis=0).tolist())
    doc['accessors'].append(a)
    return len(doc['accessors']) - 1


def transform(node):
    if 'matrix' in node:
        return np.asarray(node['matrix']).reshape(4, 4).T
    x, y, z, w = node.get('rotation', [0, 0, 0, 1])
    mat = np.eye(4)
    mat[:3, :3] = np.array([
        [1 - 2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)],
        [2*(x*y+z*w), 1 - 2*(x*x+z*z), 2*(y*z-x*w)],
        [2*(x*z-y*w), 2*(y*z+x*w), 1 - 2*(x*x+y*y)]
    ]) @ np.diag(node.get('scale', [1, 1, 1]))
    mat[:3, 3] = node.get('translation', [0, 0, 0])
    return mat


def prepare(work, resolution):
    import xatlas
    doc, binary = read_glb(SOURCE)
    atlas = xatlas.Atlas()
    baked_materials = set()
    instances = []
    original = doc['meshes']
    doc['meshes'] = []

    def add_node(idx, parent):
        node = doc['nodes'][idx]
        matrix = parent @ transform(node)
        if 'mesh' in node:
            mesh = copy.deepcopy(original[node['mesh']])
            node['mesh'] = len(doc['meshes'])
            doc['meshes'].append(mesh)
            for p in mesh['primitives']:
                mat = doc['materials'][p['material']]
                if mat.get('alphaMode', 'OPAQUE') == 'BLEND':
                    continue
                values = {k: get_accessor(doc, binary, a) for k, a in p['attributes'].items()}
                positions = values['POSITION']
                normals = values['NORMAL']
                wp = (positions @ matrix[:3,:3].T + matrix[:3,3]).astype('f4')
                wn = (normals @ np.linalg.inv(matrix[:3,:3])).astype('f4')
                wn /= np.maximum(np.linalg.norm(wn, axis=1, keepdims=True), 1e-8)
                faces = get_accessor(doc, binary, p['indices']).astype('u4').reshape(-1,3)
                atlas.add_mesh(wp, faces, wn)
                instances.append((p, values))
                baked_materials.add(p['material'])
        for child in node.get('children', []):
            add_node(child, matrix)

    for root in doc['scenes'][doc.get('scene', 0)]['nodes']:
        add_node(root, np.eye(4))
    pack = xatlas.PackOptions()
    pack.texels_per_unit = resolution / 1536 * 5.4
    pack.padding = 6
    pack.bilinear = True
    atlas.generate(pack_options=pack)
    assert atlas.atlas_count == 1
    for i, (primitive, values) in enumerate(instances):
        vertex_map, indices, uvs = atlas[i]
        attrs = primitive['attributes']
        for name, old in list(attrs.items()):
            a = doc['accessors'][old]
            attrs[name] = add_accessor(doc, binary, values[name][vertex_map], a['type'],
                                       a['componentType'], 34962, a.get('normalized', False))
        if 'TEXCOORD_0' not in attrs:
            attrs['TEXCOORD_0'] = add_accessor(doc, binary, np.zeros_like(uvs), 'VEC2', 5126, 34962)
        attrs['TEXCOORD_1'] = add_accessor(doc, binary, uvs, 'VEC2', 5126, 34962)
        primitive['indices'] = add_accessor(doc, binary, indices.reshape(-1), 'SCALAR',
                                             5123 if len(vertex_map) <= 65536 else 5125, 34963)
    write_glb(work / 'unlit.glb', doc, binary)
    (work / 'config.json').write_text(json.dumps(dict(width=atlas.width, height=atlas.height,
                                                    materials=sorted(baked_materials))))
    print(f'Packed {len(instances)} UV2 primitives in {atlas.width}x{atlas.height}: {atlas.utilization:.0%} covered')


def pack(work, output):
    from PIL import Image
    from scipy.ndimage import gaussian_filter
    doc, binary = read_glb(work / 'unlit.glb')
    config = json.loads((work / 'config.json').read_text())
    # Cycles saves scene-linear float arrays. Apply a stable display-independent
    # light calibration, not an HDR display LUT. Alpha stays linear AO.
    lit = np.maximum(0, np.nan_to_num(np.load(work / 'light.npy')[:, :, :3]))
    ao = np.clip(np.nan_to_num(np.load(work / 'ao.npy')[:, :, 0]), 0, 1)
    # Limit smoothing to populated texels. The atlas has six pixels of chart
    # padding; a radius of 3 smooths Monte Carlo noise without reaching a
    # neighboring chart from its actual UV footprint. Leave AO sharper.
    mask = ((ao > 0) | (lit.max(axis=2) > 0)).astype('f4')
    blur_mask = np.maximum(gaussian_filter(mask, 1.55, radius=3), 1e-5)
    for c in range(3):
        lit[:, :, c] = gaussian_filter(lit[:, :, c], 1.55, radius=3) / blur_mask
    ao = gaussian_filter(ao, .70, radius=2) / np.maximum(gaussian_filter(mask, .70, radius=2), 1e-5)
    print('RGB levels:', np.quantile(lit[mask > 0], [.1, .5, .9, .99]))
    # A soft highlight shoulder and square-root encoding preserve smooth
    # gradients in dim halls while retaining the local ceiling highlights.
    radiance = 1 - np.exp(-(lit * .70 + .018))
    rgb = np.sqrt(np.clip(radiance, 0, 1)) * mask[:, :, None]
    rgba = np.dstack((rgb, np.clip(ao, 0, 1) * mask))
    rgba = np.rint(rgba * 255).astype('u1')
    # Blender readback begins at lower-left; glTF texels begin at upper-left.
    png = io.BytesIO()
    Image.fromarray(rgba[::-1]).save(png, format='PNG', compress_level=7)
    iv = view(doc, binary, png.getvalue())
    image = len(doc['images'])
    texture = len(doc['textures'])
    doc['images'].append(dict(name='Midnight Mall | RGB irradiance and alpha AO', bufferView=iv, mimeType='image/png'))
    doc['textures'].append(dict(source=image))
    for i in config['materials']:
        material = doc['materials'][i]
        material.setdefault('extras', {})['vetrace_baked_rgb_ao'] = True
        material['occlusionTexture'] = dict(index=texture, texCoord=1)
    write_glb(output, doc, binary)
    print(f'Packed {output} ({output.stat().st_size:,} bytes)')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('phase', choices=['prepare','pack'])
    parser.add_argument('work', type=Path)
    parser.add_argument('--resolution', type=int, default=1536)
    parser.add_argument('--output', type=Path, default=ASSETS / 'shopping-mall-lit.glb')
    opts = parser.parse_args()
    opts.work.mkdir(parents=True, exist_ok=True)
    if opts.phase == 'prepare':
        prepare(opts.work, opts.resolution)
    else:
        pack(opts.work, opts.output)
