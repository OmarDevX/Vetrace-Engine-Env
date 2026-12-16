"""Build a self-contained GLB from Kay Lousberg's CC0 Furniture Bits.

blender -b --python tools/blender/build_watch_room_furniture.py -- /path/to/Assets/gltf
Run from any directory. Upstream commit: 96d5930a8dbdb363409bbc2d3341718b00e17c9c.
"""
import bpy
import json
import math
import sys
from pathlib import Path

project = Path(__file__).resolve().parents[2]
source = Path(sys.argv[sys.argv.index("--") + 1])
output = project / "assets/models/watch_room/watch_room_furniture.glb"
bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete(use_global=False)

scene = json.loads((project / "assets/scenes/watch_room.vscene").read_text())
parts = []
material = None


def prop(model, name, position, yaw=0, scale=(1, 1, 1)):
    """Positions, scale and yaw use Vetrace/glTF coordinates (Y up)."""
    global material
    before=set(bpy.context.scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(source / (model+".gltf")))
    drawn=[obj for obj in bpy.context.scene.objects if obj not in before and obj.type=="MESH"]
    assert len(drawn)==1, model
    obj=drawn[0]
    obj.name=name
    x,y,z=position
    sx,sy,sz=scale
    obj.location=(x,-z,y)
    obj.rotation_euler[2]=yaw
    obj.scale=(sx,sz,sy)
    if material is None:
        material=obj.data.materials[0]
    else:
        for i in range(len(obj.data.materials)):
            obj.data.materials[i]=material
    parts.append(obj)


# Existing authored chairs are hidden only after the complete GLB mounts.
for actor in scene["roots"]:
    if actor["name"] in {f"Chair {i}" for i in range(1,7)}:
        t=actor["transform"]
        q=t["rotation"]
        prop("chair_B_wood",actor["name"]+" upholstered replacement",t["translation"],
             2*math.atan2(q[1],q[3])+math.pi,(.85,.88,.85))

# Paperwork at the table, runner, and wall gallery high enough to stay clear
# of live field movement and the existing table collision box.
prop("rug_rectangle_B","Quiet patterned rug",(0,.006,0),0,(1.7,.12,2.1))
prop("book_single","Ledger A",(-.89,1.082,-.79),.22,(.37,.35,.37))
prop("book_single","Ledger B",(.83,1.078,.80),-.25,(.34,.30,.34))
prop("book_set","Watch manuals",(.99,1.113,-1.22),.02,(.41,.46,.36))
for i,x in enumerate((-5.85,-2.7,2.7,5.85)):
    prop("pictureframe_large_A" if i%2==0 else "pictureframe_large_B",
         "Gallery print "+str(i),(x,1.88,-9.83),0,(.82,.86,.72))
for i,x in enumerate((-7.65,0,7.65)):
    prop("shelf_B_large_decorated","North upper bookcase "+str(i),(x,2.85,-9.96),
         0,(.93,.88,.70))

# Keep this static environment dressing to one shared texture/material and one
# renderable. Do not bake the rest of the level, shaders, or game-owned actors.
bpy.ops.object.select_all(action="DESELECT")
for obj in parts: obj.select_set(True)
bpy.context.view_layer.objects.active=parts[0]
bpy.ops.object.join()
combined=bpy.context.view_layer.objects.active
combined.name="Watch Room furnished gallery"
bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
output.parent.mkdir(parents=True,exist_ok=True)
bpy.ops.export_scene.gltf(filepath=str(output),export_format="GLB",use_selection=True,export_animations=False)
print(f"Exported {output.stat().st_size} bytes")
