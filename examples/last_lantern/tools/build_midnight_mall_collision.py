#!/usr/bin/env python3
"""Derive the playable concourse's collision envelopes from Vinish.Dev's GLB.

Usage: python3 tools/build_midnight_mall_collision.py /path/to/source.glb
Only the author mall's ground-floor mesh nodes are projected. Upper-level
and outside scenery remain visible but aren't player-accessible.
"""
import json
import struct
import sys
from pathlib import Path

b = Path(sys.argv[1]).read_bytes()
n = struct.unpack_from("<I", b, 12)[0]
d = json.loads(b[20:20+n])
data = b[28+n:]
root = next(node for node in d["nodes"] if node["name"] == "Shopping_Mall_Interior")
assert root.get("translation") == [0, 2, 0], "expected original author root transform"


def verts(i):
    a = d["accessors"][i]
    v = d["bufferViews"][a["bufferView"]]
    assert a["type"] == "VEC3" and a["componentType"] == 5126
    stride = v.get("byteStride", 12)
    start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    return (struct.unpack_from("<fff", data, start+k*stride) for k in range(a["count"]))


def transform(p, q, t, scale):
    x, y, z = (p[i]*scale[i] for i in range(3))
    a, c, e, w = q
    u, v, k = 2*(c*z-e*y), 2*(e*x-a*z), 2*(a*y-c*x)
    return (x+w*u+c*k-e*v+t[0], y+w*v+e*u-a*k+t[1]-.15, z+w*k+a*v-c*u+t[2])


bounds = dict(min_x=-49.8, max_x=29.85, min_z=-13.85, max_z=13.85)
obstacles = []
for node_id in root["children"]:
    node = d["nodes"][node_id]
    name = node["name"]
    if "mesh" not in node or not name.startswith((
        "Escalator_", "Fountain_", "Glass_Lift_", "Tree_Tub_", "Info_Kiosk_", "Bench_", "Bin_",
    )):
        continue
    t = node.get("translation", [0, 0, 0])
    q = node.get("rotation", [0, 0, 0, 1])
    scale = node.get("scale", [1, 1, 1])
    assert "matrix" not in node
    points = [transform(p, q, t, scale)
              for primitive in d["meshes"][node["mesh"]]["primitives"]
              for p in verts(primitive["attributes"]["POSITION"])]
    minima = [min(p[i] for p in points) for i in range(3)]
    maxima = [max(p[i] for p in points) for i in range(3)]
    x1, y1, z1 = minima
    x2, y2, z2 = maxima
    if (y1 >= 1.4 or y2 <= .2 or x2 < bounds["min_x"] or x1 > bounds["max_x"]
            or z2 < bounds["min_z"] or z1 > bounds["max_z"]):
        continue
    obstacles.append(dict(name=name, min_x=round(x1, 3), max_x=round(x2, 3),
                          min_z=round(z1, 3), max_z=round(z2, 3), sight=y2 >= 1.4))


def points(pairs):
    return [dict(x=x, z=z) for x, z in pairs]


patrol = points([
    (-47,0),(-43,-9),(-35,-9),(-26,-9),(-18,-9),(-10,-8),(-1,-9),
    (7,-9),(14,-10),(21,-9),(28,-9),(28,0),(28,9),(22,10),(14,9),
    (6,9),(-2,9),(-10,9),(-18,10),(-26,9),(-35,9),(-43,9),
    (-41,0),(-35,1),(-26,-1),(-18,0),(-12,-4),(-4,-4),(-4,4),
    (2,0),(12,0),(21,0),
])
zones = []
for left, right, name in [
    (-50,-36,"West entrance"),(-36,-25,"Information atrium"),(-25,-18,"West escalators"),
    (-18,-3,"Fountain court"),(-3,14,"Central gallery"),(14,20,"East escalators"),
    (20,30,"Anchor promenade"),
]:
    zones.append(dict(name=name,min_x=left,max_x=right,min_z=-14,max_z=14))
layout = dict(id="midnight_mall", bounds=bounds, obstacles=obstacles, patrol=patrol,
              zones=zones, seat_focus=dict(x=-8,z=0), face_outward=True,
              seats=points([(-8,4.15),(-11.7,2.2),(-11.7,-2.2),(-8,-4.15),(-4.3,-2.2),(-4.3,2.2)]))
out = Path(__file__).resolve().parent.parent/"assets/maps/midnight_mall.json"
out.write_text(json.dumps(layout, indent=2)+"\n")
print(f"{len(obstacles)} grounded authored objects in {out}")
