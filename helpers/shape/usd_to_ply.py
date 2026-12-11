"""Turns a textured USD/USDZ model (from photogrammetry) into a PLY with vertex colours.

    blender -b --python usd_to_ply.py -- MODEL.usdz OUT.ply [MOST_TRIANGLES]

The colour of each vertex is the picture of its material sampled where the vertex sits in the
texture, averaged over the faces that share it. Prints one JSON line.
"""
import json
import sys

import bpy
import numpy as np


def texture_of(material):
    if material is None or not material.use_nodes:
        return None
    for node in material.node_tree.nodes:
        if node.type == "TEX_IMAGE" and node.image is not None:
            return node.image
    return None


def base_of(material):
    if material is not None and material.use_nodes:
        for node in material.node_tree.nodes:
            if node.type == "BSDF_PRINCIPLED":
                return tuple(node.inputs["Base Color"].default_value)
    return (0.6, 0.6, 0.6, 1.0)


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    source, out = args[:2]
    most = int(args[2]) if len(args) > 2 else 60000
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.usd_import(filepath=source)
    things = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not things:
        print(json.dumps({"error": "the model has no mesh"}))
        sys.exit(1)
    bpy.ops.object.select_all(action="DESELECT")
    for o in things:
        o.select_set(True)
    bpy.context.view_layer.objects.active = things[0]
    if len(things) > 1:
        bpy.ops.object.join()
    thing = bpy.context.active_object
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    mesh = thing.data
    if len(mesh.polygons) > most:
        mod = thing.modifiers.new("fewer", "DECIMATE")
        mod.ratio = most / len(mesh.polygons)
        bpy.ops.object.modifier_apply(modifier="fewer")
        mesh = thing.data
    count = len(mesh.vertices)
    sums = np.zeros((count, 3))
    seen = np.zeros(count)
    uv = mesh.uv_layers.active
    cache = {}
    for poly in mesh.polygons:
        material = mesh.materials[poly.material_index] if len(mesh.materials) else None
        image = texture_of(material)
        if image is not None and image.name not in cache:
            w, h = image.size
            cache[image.name] = (np.asarray(image.pixels[:], np.float32).reshape(h, w, -1), w, h)
        for loop in poly.loop_indices:
            v = mesh.loops[loop].vertex_index
            if image is not None and uv is not None:
                pixels, w, h = cache[image.name]
                u, t = uv.data[loop].uv
                colour = pixels[min(h - 1, max(0, int(t * h))), min(w - 1, max(0, int(u * w))), :3]
            else:
                colour = base_of(material)[:3]
            sums[v] += colour
            seen[v] += 1
    paint = mesh.color_attributes.new("Col", "BYTE_COLOR", "POINT")
    mean = sums / np.maximum(seen, 1)[:, None]
    for i in range(count):
        paint.data[i].color = (*mean[i], 1.0)
    bpy.ops.object.select_all(action="DESELECT")
    thing.select_set(True)
    bpy.ops.wm.ply_export(filepath=out, export_selected_objects=True, export_colors="SRGB",
                          apply_modifiers=False, export_triangulated_mesh=True)
    print(json.dumps({"vertices": count, "triangles": len(mesh.polygons)}))


main()
