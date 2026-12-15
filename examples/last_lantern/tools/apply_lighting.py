#!/usr/bin/env python3
"""Apply the Last Lantern scene material and light palette. Safe to re-run."""
import json
from pathlib import Path

ASSETS = Path(__file__).resolve().parents[1] / "assets"
SHADER = "shaders/lantern_surfaces.wgsl"
SOURCE = (ASSETS / SHADER).read_text()
CUSTOM = "vetrace.render.custom_shader_material"

PALETTES = {
    "walnut": (0, 1, [.33,.134,.059], [.104,.035,.018]),
    "brass": (1, 1, [.64,.38,.14], [.28,.124,.042]),
    "relay": (2, 1, [.20,.36,.42], [.06,.115,.145]),
    "station": (2, 1, [.16,.30,.35], [.05,.082,.12]),
    "furnace": (2, 1, [.20,.26,.30], [.07,.095,.13]),
    "lantern": (3, 1.55, [1,.56,.23], [.65,.24,.055]),
    "beacon": (3, 1.38, [.23,.95,.99], [.075,.42,.53]),
    "flood": (3, 1.25, [.58,.83,1], [.17,.40,.60]),
}

ROOM = {
    "Walnut table": "walnut", "Table plinth": "walnut", "Lantern glass": "lantern",
    **dict.fromkeys(("Lantern base", "Lantern cap", "Brass rail", "West pillar gold band",
                     "East pillar gold band", "West lantern trim", "East lantern trim"), "brass"),
}
YARD = {
    "Relay island": "relay", "West generator": "furnace", "East signal house": "station",
    "Cargo shelter": "station", **{f"Relay lamp {side}": "beacon" for side in ("-0.82", "0.82")},
    **{f"Flood lamp {i}": "flood" for i in range(1, 5)},
}


def update_scene(path, materials, yard):
    scene = json.loads(path.read_text())
    found = set()
    for actor in scene["roots"]:
        name = actor["name"]
        if name in materials:
            found.add(name)
            mode, gain, a, b = PALETTES[materials[name]]
            actor["components"] = [c for c in actor["components"] if c["type"] != CUSTOM]
            actor["components"].append({
                "type": CUSTOM,
                # The native runtime may launch from outside the project. Keep an
                # embedded export so loose scenes work regardless of caller CWD.
                "data": {"shader_id": "last_lantern.surfaces", "asset_path": f"assets/{SHADER}",
                         "wgsl_source": SOURCE, "params": [mode, gain], "fallback_color_a": a,
                         "fallback_color_b": b, "vertex_interface": "Legacy"},
            })
        for c in actor["components"]:
            if c["type"] == "vetrace.render.directional_light" and name == "Room light":
                c["data"]["color"] = [.66,.81,1] if yard else [.85,.87,1]
                c["data"]["direction"] = [-.42,-.92,-.24] if yard else [-.27,-.92,-.32]
            if c["type"] != "vetrace.render.point_light":
                continue
            if name == "Lantern light":
                c["data"].update(color=[.38,.86,1] if yard else [1,.66,.36],
                                 range=8.8 if yard else 7.0)
            elif name.endswith("wash light"):
                c["data"].update(color=[.88,.53,.31], intensity=6.2, range=6.8)
            elif yard and name.startswith("Flood light"):
                c["data"].update(color=[.52,.72,1], intensity=13, range=11.8)
    assert found == materials.keys(), sorted(materials.keys() - found)
    # Retain the existing one-actor-per-line scene format.
    prefix = {"version": scene["version"], "name": scene["name"]}
    encode = lambda value: json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    out = encode(prefix)[:-1] + ',"roots":[\n'
    out += ",\n".join("  " + encode(actor) for actor in scene["roots"])
    out += '\n],"resources":' + encode(scene.get("resources", {})) + "}\n"
    path.write_text(out)


if __name__ == "__main__":
    update_scene(ASSETS / "scenes/watch_room.vscene", ROOM, False)
    update_scene(ASSETS / "scenes/signal_yard.vscene", YARD, True)
