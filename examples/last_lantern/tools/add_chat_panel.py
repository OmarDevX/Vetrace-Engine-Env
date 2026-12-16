#!/usr/bin/env python3
"""Install the original Last Lantern chat widgets on all three maps."""
import json
from pathlib import Path
from uuid import NAMESPACE_URL, uuid5


def node(name, x, y, w, h, z, components):
    name = f"Chat {name}"
    return {
        "id": str(uuid5(NAMESPACE_URL, f"vetrace/last-lantern/{name}")),
        "name": name,
        "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1]},
        "components": [
            {"type": "vetrace.render.screen_space_rect", "data": {
                "anchor": [0, 0], "offset_px": [x + w / 2, y + h / 2], "size_px": [w, h], "z_order": z}},
            *({"type": kind, "data": data} for kind, data in components),
            {"type": "vetrace.ui.screen_space", "data": None},
        ],
        "children": [],
    }


def label(name, x, y, width=505, font=13, color=(.89, .93, .94)):
    return node(name, x, y, width, 18, 51, [
        ("vetrace.ui.label", {"text": "", "font_size": font, "color": color, "anchor": "TopLeft", "align": "Left"}),
    ])


def panel(name, x, y, w, h, color, z):
    return node(name, x, y, w, h, z, [
        ("vetrace.ui.panel", {"size": [w, h], "background": color, "anchor": "TopLeft", "alpha": 0}),
    ])


def button(name, x, y, w, h=28):
    return node(name, x, y, w, h, 54, [
        ("vetrace.ui.button", {"text": "", "size": [w, h], "hovered": False, "pressed": False, "enabled": False}),
        ("vetrace.render.material", {"base_color": [.11, .17, .21], "alpha": 0,
                                    "roughness": .9, "metallic": 0}),
        ("vetrace.ui.visual_style", {"corner_radius": 5, "border_width": 1, "border_color": [.24, .48, .53],
                                     "border_alpha": 0, "text_alpha": 1, "text_color": [.9, .95, .96],
                                     "font_size": 13, "hover_brightness": .22, "pressed_darkness": .22,
                                     "shadow_alpha": 0}),
    ])


widgets = [
    button("Toggle", 16, 92, 116),
    panel("Panel", 16, 126, 526, 307, [.037, .061, .079], 45),
    panel("Compose background", 27, 369, 504, 40, [.084, .128, .155], 46),
    label("Info", 28, 164, color=(.57, .74, .77)),
    label("Compose 1", 34, 372, 419),
    label("Compose 2", 34, 389, 419, color=(.64, .81, .83)),
    label("Help", 28, 412, color=(.57, .74, .77)),
    button("Older", 340, 132, 54), button("Newer", 398, 132, 55),
    button("Latest", 457, 132, 71),
    button("Send", 465, 375, 60),
]
for i, channel in enumerate(("here", "mafia", "veil", "realm")):
    widgets.append(button(channel, 27 + 77 * i, 132, 73))
for i in range(12):
    widgets.append(label(f"Row {i+1}", 28 if i % 2 == 0 else 40, 183 + 15 * i))

if __name__ == "__main__":
    scenes = Path(__file__).resolve().parents[1] / "assets" / "scenes"
    for scene in sorted(scenes.glob("*.vscene")):
        lines = [line for line in scene.read_text().splitlines(keepends=True) if '"name":"Chat ' not in line]
        new = ["  " + json.dumps(actor, separators=(",", ":")) + ",\n" for actor in widgets]
        scene.write_text("".join(lines[:1] + new + lines[1:]))
