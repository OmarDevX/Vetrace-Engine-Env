#!/usr/bin/env python3
"""Add only the runtime door/locker actor subtrees to each Last Lantern arena."""
import json
from pathlib import Path
from uuid import NAMESPACE_URL, uuid5

SCENES = Path(__file__).resolve().parent.parent / "assets/scenes"
PALETTES = {
    "watch_room": ((.22,.102,.047),(.39,.20,.081),(.53,.33,.13),(.15,.25,.23)),
    "signal_yard": ((.14,.215,.245),(.20,.35,.38),(.60,.53,.28),(.20,.31,.35)),
    "midnight_mall": ((.27,.25,.226),(.41,.32,.24),(.59,.44,.27),(.22,.34,.36)),
}
HIDE = -10000


def group(scope, name, xyz=(0,0,0), children=(), components=()):
    return dict(id=str(uuid5(NAMESPACE_URL, f"last-lantern/world-furniture/{scope}/{name}")),
                name=name, transform=dict(translation=xyz,rotation=(0,0,0,1),scale=(1,1,1)),
                components=list(components), children=list(children))


def cube(scope,n,xyz,size,color,metal,glow,group_tag):
    material=dict(base_color=color,roughness=.62,metallic=metal,alpha=1)
    if glow: material["emissive"]=glow
    return group(scope,n,xyz,components=[
        dict(type="vetrace.render.primitive",data=dict(kind="cube",size=size,visible=False)),
        dict(type="vetrace.render.material",data=material),
        dict(type="vetrace.scene.tags",data=[group_tag]),
    ])


def make(scope, index, palette):
    trim, panel, brass, locker = palette
    dark=(.062,.073,.077)
    amber=(.19,.76,.51)
    glow=(.021,.115,.055)
    prefix=f"World node {index}"
    door=prefix+" door"
    lock=prefix+" locker"
    def d(label, xyz, size, rgb, metal=0, g=None):
        return cube(scope,door+" "+label,xyz,size,rgb,metal,g,door)
    def l(label, xyz, size, rgb, metal=0, g=None):
        return cube(scope,lock+" "+label,xyz,size,rgb,metal,g,lock)
    frame=[
        d("lintel",(0,2.09,0),(1.50,.12,.20),trim),
        d("jamb A",(-.66,1.04,0),(.10,2.07,.18),trim),
        d("jamb B",(.66,1.04,0),(.10,2.07,.18),trim),
    ]
    for side,x in (("A",-1.30),("B",1.30)):
        frame += [
            d("wing "+side,(x,1.06,0),(1.20,2.12,.14),trim),
            d("wing plinth "+side,(x,.18,0),(1.18,.30,.17),panel),
            d("wing fascia "+side,(x,1.79,0),(1.18,.33,.165),panel),
            d("wing belt "+side,(x,1.52,0),(1.18,.04,.176),brass,.24),
        ]
    leaves=[
        d("blade",(.60,1.035,0),(1.20,2.015,.106),panel),
        d("raised rail",(.60,1.30,0),(1.16,.085,.116),trim),
        d("kickplate",(.60,.19,0),(1.08,.30,.119),trim),
        d("handle", (1.035,.99,0),(.17,.046,.205),brass,.34),
        d("indicator",(1.075,1.18,0),(.105,.038,.127),amber,.1,glow),
    ]
    frame.append(group(scope,door+" hinge",(-.60,0,0),leaves))
    cabinet=[
        l("left",(-.375,.975,0),(.05,1.95,.64),locker,.14),
        l("right",(.375,.975,0),(.05,1.95,.64),locker,.14),
        l("back",(0,.975,.295),(.70,1.95,.05),dark),
        l("roof",(0,1.915,0),(.70,.07,.62),locker,.14),
        l("plinth",(0,.068,0),(.70,.136,.62),trim),
        l("shelf",(0,1.61,.025),(.69,.034,.53),dark),
    ]
    leaf=[
        l("blade",(.35,1.015,.014),(.70,1.77,.043),locker,.18),
        l("handle",(.59,.99,-.02),(.055,.16,.048),brass,.30),
        l("indicator",(.59,1.19,-.014),(.066,.033,.026),amber,.1,glow),
    ]
    for i in range(3):
        leaf.append(l(f"vent {i+1}",(.35,1.64+i*.048,-.011),(.36,.020,.013),dark))
    cabinet.append(group(scope,lock+" hinge",(-.35,0,-.295),leaf))
    return group(scope,prefix,(HIDE,HIDE,HIDE),[
        group(scope,door,(HIDE,0,0),frame),
        group(scope,lock,(HIDE,0,0),cabinet),
    ])


def add(path, palette):
    src=path.read_text()
    doc=json.loads(src)
    marker="World node "
    original=src.splitlines(keepends=True)
    # Generated blocks use one complete tree per line; preserve every other actor byte.
    existing=[i for i,line in enumerate(original) if line.startswith('  {"id":') and
              any(f'"name":"{marker}{j}"' in line for j in range(1,5))]
    if existing:
        assert existing==list(range(len(original)-5,len(original)-1)), path
        del original[-5:-1]
        original[-2]=original[-2].removesuffix(",\n")+"\n"
    elif any(item.get("name","").startswith(marker) for item in doc["roots"]):
        raise ValueError(f"Unexpected root formatting in {path}")
    assert original[-1].startswith('],"resources"'), path
    rows=[make(path.stem,i,palette) for i in range(1,5)]
    ending=original.pop()
    last=original.pop()
    new_lines=[last.rstrip("\n")+",\n"]+[
        "  "+json.dumps(row,separators=(",",":"))+("," if i<3 else "")+"\n"
        for i,row in enumerate(rows)
    ]
    new="".join(original+new_lines+[ending])
    json.loads(new)
    if new!=src: path.write_text(new)


if __name__=="__main__":
    for scene,palette in PALETTES.items():
        add(SCENES/(scene+".vscene"),palette)
