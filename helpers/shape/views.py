"""Draws four plain views (front, right, back, three-quarter from above) of a mesh, so that
someone, or a model that can see, can judge it before it is put in a film.

    blender -b --python views.py -- MESH.ply OUTFOLDER

Writes OUTFOLDER/view0.png .. view3.png and prints one JSON line with their names.
"""
import json
import math
import sys

import bpy
from mathutils import Vector

ply, folder = sys.argv[sys.argv.index("--") + 1:][:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.ply_import(filepath=ply)
thing = bpy.context.selected_objects[0]
paint = bpy.data.materials.new("paint")
paint.use_nodes = True
nodes = paint.node_tree.nodes
nodes.clear()
colour = nodes.new("ShaderNodeAttribute")
colour.attribute_name = "Col"
diffuse = nodes.new("ShaderNodeBsdfDiffuse")
surface = nodes.new("ShaderNodeOutputMaterial")
paint.node_tree.links.new(colour.outputs["Color"], diffuse.inputs["Color"])
paint.node_tree.links.new(diffuse.outputs[0], surface.inputs[0])
thing.data.materials.append(paint)
bpy.ops.object.shade_smooth()

scene = bpy.context.scene
camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
scene.collection.objects.link(camera)
scene.camera = camera
sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
sun.data.energy = 3
sun.rotation_euler = (0.8, 0.2, 0.6)
scene.collection.objects.link(sun)
scene.world = bpy.data.worlds.new("world")
scene.world.color = (0.85, 0.85, 0.85)
scene.render.engine = "BLENDER_WORKBENCH"
scene.render.resolution_x = 384
scene.render.resolution_y = 384
scene.display.shading.light = "STUDIO"
scene.display.shading.color_type = "VERTEX"

corners = [thing.matrix_world @ Vector(c) for c in thing.bound_box]
middle = sum(corners, Vector()) / 8
reach = max(thing.dimensions) * 1.7
names = []
for i, (turn, rise) in enumerate([(0, 0.15), (90, 0.15), (180, 0.15), (45, 0.6)]):
    a = math.radians(turn)
    camera.location = middle + Vector((math.sin(a) * reach, -math.cos(a) * reach, reach * rise))
    camera.rotation_euler = (middle - camera.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.filepath = f"{folder}/view{i}.png"
    bpy.ops.render.render(write_still=True)
    names.append(f"view{i}.png")
print(json.dumps({"views": names}))
