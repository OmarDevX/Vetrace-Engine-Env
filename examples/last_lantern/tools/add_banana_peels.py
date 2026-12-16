#!/usr/bin/env python3
"""Add original three-strip banana peels, hidden until the host exposes a trap."""
import json
import math
from pathlib import Path
from uuid import NAMESPACE_URL, uuid5

SCENES=Path(__file__).resolve().parent.parent/"assets/scenes"

def actor(name, xyz, rot=(0,0,0,1), components=(), children=()):
    return {"id":str(uuid5(NAMESPACE_URL,"vetrace/last-lantern/"+name)), "name":name,
            "transform":{"translation":xyz,"rotation":rot,"scale":[1,1,1]},
            "components":list(components),"children":list(children)}

def part(name, x, y, z, size, yaw, color):
    return actor(name,(x,y,z),(0,math.sin(yaw/2),0,math.cos(yaw/2)),[
        {"type":"vetrace.render.primitive","data":{"kind":"cube","size":size,"visible":True}},
        {"type":"vetrace.render.material","data":{"base_color":color,"roughness":.8,"metallic":0,"alpha":1}},
    ])

def peel(index):
    name=f"Banana peel {index}"
    cells=[part(name+" stem",0,.061,0,(.047,.122,.047),-.3,(.41,.23,.058))]
    for arm in range(3):
        yaw=(.47+arm*2*math.pi/3)
        for step,length in enumerate((.081,.12,.057)):
            bend=yaw+.31*step
            radius=(.056,.143,.225)[step]
            cells.append(part(f"{name} strip {arm}-{step}",math.sin(bend)*radius,
                (.038,.024,.022)[step],math.cos(bend)*radius,
                ((.074,.061,.039)[step],.024,length),bend,(.96,.7+step*.041,.066)))
    return actor(name,(0,-45,0),children=cells)

if __name__=="__main__":
    for path in sorted(SCENES.glob("*.vscene")):
        lines=[l for l in path.read_text().splitlines(keepends=True) if '"name":"Banana peel ' not in l]
        new="".join(lines[:1]+["  "+json.dumps(peel(i),separators=(",",":"))+",\n" for i in range(1,5)]+lines[1:])
        json.loads(new)
        path.write_text(new)
