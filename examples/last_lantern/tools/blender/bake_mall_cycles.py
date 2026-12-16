"""Blender-only offline bake worker. Run through bake_mall_lightmap.sh."""
import json
import os
from pathlib import Path
import sys

import bpy
import bmesh
from mathutils import Vector
import numpy as np

work = Path(sys.argv[sys.argv.index('--') + 1]).resolve()
config = json.loads((work / 'config.json').read_text())
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(work / 'unlit.glb'), merge_vertices=False)
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
scene.render.threads_mode = 'FIXED'
scene.render.threads = min(8, os.cpu_count() or 1)
scene.cycles.samples = int(os.environ.get('SAMPLES', '24'))
scene.cycles.max_bounces = 5
scene.cycles.diffuse_bounces = 4
scene.cycles.glossy_bounces = 1
scene.cycles.use_denoising = True
scene.world = bpy.data.worlds.new('Atrium skylight')
scene.world.use_nodes = True
background = scene.world.node_tree.nodes.get('Background')
background.inputs['Color'].default_value = (.48, .62, .87, 1)
background.inputs['Strength'].default_value = .35


def area(name, location, aim, energy, color, size, width):
    data = bpy.data.lights.new(name, 'AREA')
    data.energy, data.color, data.shape = energy, color, 'RECTANGLE'
    data.size, data.size_y = size, width
    light = bpy.data.objects.new(name, data)
    scene.collection.objects.link(light)
    # Positions are in unshifted glTF coordinates; convert to Blender Z-up.
    to_blender = lambda xyz: Vector((xyz[0], -xyz[2], xyz[1] + 2.15))
    light.location = to_blender(location)
    light.rotation_euler = (to_blender(aim) - light.location).to_track_quat('-Z','Y').to_euler()


# Alternating warm storefront strips and broad cool skylight. The main
# directional light and nearby player lights are separate runtime sources.
for x in (-40, -29, -17, -5, 7, 19, 29):
    for z in (-7.1, 7.1):
        area('Storefront ceiling strip', (x, 3.45, z), (x, 0, z*.79), 240,
             (1, .78, .54), 6.0, .62)
for x in (-39, -26, -14, -2, 10, 22):
    area('Atrium skylight panel', (x, 7.2, 0), (x, 0, 0), 1300,
         (.66, .82, 1), 8.0, 5.0)
area('Fountain warm accent', (-8, 4.7, 3.0), (-8, .2, 0), 460, (1,.71,.42), 3.4, 1.7)
area('Fountain cool accent', (-10, 4.4, -3.7), (-8,.2,0), 365, (.48,.79,1), 3.0, 1.5)

# Transparent rail and waterfall retain their original runtime materials.
# Remove their polygons from the bake copy so neither can occlude the atlas.
bpy.ops.object.select_all(action='DESELECT')
objects = []
for obj in list(scene.objects):
    if obj.type != 'MESH':
        continue
    uv = obj.data.uv_layers
    light_uv = uv.get('UVMap.001')
    if not light_uv:
        obj.hide_render = True
        continue
    unbaked = {i for i, m in enumerate(obj.data.materials)
               if m and m.name.startswith(('Glass_Rail', 'Water_Fall'))}
    if unbaked:
        editable = bmesh.new()
        editable.from_mesh(obj.data)
        bmesh.ops.delete(editable, geom=[f for f in editable.faces if f.material_index in unbaked],
                         context='FACES')
        editable.to_mesh(obj.data)
        editable.free()
    uv.active = light_uv
    if obj.data.polygons:
        objects.append(obj)
        obj.select_set(True)
assert objects, 'No objects have atlas UVs'
bpy.context.view_layer.objects.active = objects[0]
# A single receiver keeps Cycles from initializing a bake for each prop.
bpy.ops.object.join()
target_obj = bpy.context.view_layer.objects.active
assert target_obj.data.uv_layers.get('UVMap.001')
materials = {m for m in target_obj.data.materials if m is not None}


def bake_image(name, bake_type):
    image = bpy.data.images.new(name, config['width'], config['height'], alpha=False, float_buffer=True)
    for material in materials:
        nodes = material.node_tree.nodes
        old = nodes.get('Light atlas target')
        if old:
            nodes.remove(old)
        target = nodes.new('ShaderNodeTexImage')
        target.name, target.image = 'Light atlas target', image
        nodes.active = target
    print(f'Baking {name}: {len(objects)} original meshes, {len(materials)} materials', flush=True)
    bpy.ops.object.bake(type=bake_type, margin=5, margin_type='EXTEND',
                        use_clear=True, uv_layer='UVMap.001', target='IMAGE_TEXTURES')
    pixels = np.empty(len(image.pixels), dtype='f4')
    image.pixels.foreach_get(pixels)
    np.save(work / (name + '.npy'), pixels.reshape(config['height'], config['width'], 4))
    bpy.data.images.remove(image)


scene.render.bake.use_pass_direct = True
scene.render.bake.use_pass_indirect = True
scene.render.bake.use_pass_color = False
bake_image('light', 'DIFFUSE')

# Short-radius geometric visibility gives crisp grounding even in broad light.
# Use its own pass to keep the indirect diffuse and AO responses controllable.
scene.cycles.samples = max(24, scene.cycles.samples)
for material in materials:
    tree = material.node_tree
    tree.nodes.clear()
    out = tree.nodes.new('ShaderNodeOutputMaterial')
    ao = tree.nodes.new('ShaderNodeAmbientOcclusion')
    ao.inputs['Distance'].default_value = 1.15
    ao.samples = 24
    emission = tree.nodes.new('ShaderNodeEmission')
    tree.links.new(ao.outputs['AO'], emission.inputs['Color'])
    tree.links.new(emission.outputs[0], out.inputs['Surface'])
bake_image('ao', 'EMIT')
