#!/usr/bin/env python3
"""Regenerate *game* actors for the unchanged downloaded Shopping Mall Interior.

The mall geometry is not generated here. It is credited and mounted as a stock
GLB. The authored X/Z layout is preserved and mapped at its actual dimensions.
"""
from copy import deepcopy
from pathlib import Path
import json
import math
import uuid

ASSETS = Path(__file__).resolve().parents[1] / "assets"
SCENES = ASSETS / "scenes"
NS = uuid.UUID("2b59535d-c4b0-4598-b7e8-cdaff207f3cf")
MALL_CENTER = -8.0
GALLERY_SEATS = ((-12.5,5.5),(-10.2,5.5),(-5.8,5.5),(-3.5,5.5),(-13.8,2.7),(-2.2,2.7),
                 (-13.8,-2.7),(-2.2,-2.7),(-12.5,-5.5),(-10.2,-5.5),(-5.8,-5.5),(-3.5,-5.5),(-14.8,0),(-1.2,0))
DEFAULT_SEATS = ((-8,4.15),(-11.7,2.2),(-11.7,-2.2),(-8,-4.15),(-4.3,-2.2),(-4.3,2.2))


def actor(name, pos, components=()):
    return dict(id=str(uuid.uuid5(NS, name)), name=name,
                transform=dict(translation=pos,rotation=[0,0,0,1],scale=[1,1,1]),
                components=list(components),children=[])


def light(name, pos, color, intensity, reach):
    return actor(name,pos,[{"type":"vetrace.render.point_light","data":{
        "color":color,"intensity":intensity,"range":reach,"shadow_mode":"None"}}])


def build(watch_room, seats):
    roots=[actor("Map Midnight Mall",(0,-70,0))]
    roots.append(actor("Room light",(0,12,0),[{"type":"vetrace.render.directional_light","data":{
        "direction":[-.25,-.96,-.12],"color":[.80,.87,1],"intensity":1.45,"shadow_mode":"Soft"}}]))
    for side,color in ((1,[.73,.84,1]),(-1,[1,.81,.66])):
        roots.append(actor("Mall facade bounce "+str(side),(0,12,0),[
            {"type":"vetrace.render.directional_light","data":{
                "direction":[.06,-.24,side*.97],"color":color,"intensity":.72,"shadow_mode":"None"}},
        ]))
    roots.append(light("Lantern light",(-6.6,4.3,0),[1,.83,.62],18,23))
    for name,pos,color in (("Entrance",(-34,4,0),[.79,.90,1]),("West passage",(-22,3.8,0),[1,.76,.51]),
        ("East passage",(13,4.4,0),[.83,.92,1]),("Anchor aisle",(31,4.6,0),[1,.78,.54]),
        ("Far atrium",(43,4.3,0),[.77,.90,1])):
        roots.append(light("Mall fill "+name,pos,color,11,20))
    for old in watch_room["roots"]:
        name=old["name"]
        if (name.startswith(("HUD ","Seat ","Trail mark ","Veil ","Evidence marker ","Detention ","Guest flashlight ","Chat ","World ","Banana peel "))
            or name in {"Top rail","Round console","Primary action","Secondary action","Blackout screen",
                        "Field console","Feedback tint"}):
            roots.append(old)
        elif name.startswith(("Guest ","Chair ")):
            index=int(name.split()[-1])-1
            gallery=index>=len(seats)
            x,z=GALLERY_SEATS[index-len(seats)] if gallery else seats[index]
            node=deepcopy(old)
            angle=math.atan2(x-MALL_CENTER,z)
            node["transform"]["translation"]=[x,-45 if gallery else 0,z]
            node["transform"]["rotation"]=[0,math.sin(angle/2),0,math.cos(angle/2)]
            roots.append(node)
    return dict(version=1,name="Last Lantern — Midnight Mall",roots=roots,resources={"source_files":[]})


if __name__=="__main__":
    data = ASSETS/"maps/midnight_mall.json"
    seats = DEFAULT_SEATS
    if data.is_file():
        seats = [(s["x"],s["z"]) for s in json.loads(data.read_text())["seats"]]
    scene = build(json.loads((SCENES/"watch_room.vscene").read_text()),seats)
    encode = lambda v: json.dumps(v,ensure_ascii=False,separators=(",",":"))
    header = encode(dict(version=scene["version"],name=scene["name"]))[:-1]
    packed = header+',"roots":[\n'+",\n".join("  "+encode(a) for a in scene["roots"])
    (SCENES/"midnight_mall.vscene").write_text(packed+'\n],"resources":'+encode(scene["resources"])+"}\n")
