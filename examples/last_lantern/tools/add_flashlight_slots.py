#!/usr/bin/env python3
"""Add the reusable flashlight spotlight slots to all Last Lantern arenas."""
import json
from pathlib import Path
import uuid

NS = uuid.UUID("84932484-8cef-4d5e-b1c6-369566ad5946")
SCENES = Path(__file__).resolve().parents[1] / "assets/scenes"
PREFIX = "Guest flashlight "
for path in sorted(SCENES.glob("*.vscene")):
    scene = json.loads(path.read_text())
    scene["roots"] = [actor for actor in scene["roots"] if not actor["name"].startswith(PREFIX)]
    for index in range(1, 5):
        name = PREFIX + str(index)
        scene["roots"].append(dict(
            id=str(uuid.uuid5(NS, scene["name"] + name)), name=name,
            transform=dict(translation=[0, 0, 0], rotation=[0, 0, 0, 1], scale=[1, 1, 1]),
            components=[{"type": "vetrace.render.spot_light", "data": dict(
                direction=[0, 0, -1], color=[1, .89, .73], intensity=0, range=16,
                inner_cone_angle=.15, outer_cone_angle=.34, shadow_mode="None"
            )}], children=[]))
    encode = lambda value: json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    header = encode({"version": scene["version"], "name": scene["name"]})[:-1]
    path.write_text(header + ',"roots":[\n' +
                    ",\n".join("  " + encode(a) for a in scene["roots"]) +
                    '\n],"resources":' + encode(scene.get("resources", {})) + "}\n")
