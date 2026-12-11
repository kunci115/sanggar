"""Runs a Blender script that models one object, and writes the result as a coloured PLY.

    blender -b --python scripted.py -- SCRIPT.py OUT.ply

The script comes from a language model, so it runs with a short list of builtins and may import
only bpy, bmesh, math, mathutils and random. Every part is given the base colour of its
material as vertex colours, which is what the film's stage reads. Prints one JSON line.
"""
import builtins
import json
import sys

import bpy

ALLOWED = {"bpy", "bmesh", "math", "mathutils", "random"}
SAFE = (
    "abs all any bool dict enumerate float int len list map max min pow range reversed round set "
    "sorted sum tuple zip isinstance str print True False None Exception ValueError"
).split()


def guarded_import(name, globals=None, locals=None, fromlist=(), level=0):
    if name.split(".")[0] not in ALLOWED:
        raise ImportError(f"{name} is not allowed")
    return builtins.__import__(name, globals, locals, fromlist, level)


def colour_of(material):
    """The base colour of a material, or the colour of its emission when it glows."""
    if material is None:
        return (0.6, 0.6, 0.6, 1.0)
    if material.use_nodes:
        for node in material.node_tree.nodes:
            if node.type == "BSDF_PRINCIPLED":
                glow = node.inputs.get("Emission Strength")
                if glow is not None and glow.default_value > 0.5:
                    return tuple(node.inputs["Emission Color"].default_value)
                return tuple(node.inputs["Base Color"].default_value)
    return tuple(material.diffuse_color)


def main():
    script, out = sys.argv[sys.argv.index("--") + 1:][:2]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    allowed = {name: getattr(builtins, name) for name in SAFE}
    allowed["__import__"] = guarded_import
    try:
        exec(compile(open(script).read(), "model.py", "exec"), {"__builtins__": allowed, "__name__": "model"})
    except Exception as error:
        print(json.dumps({"error": f"{type(error).__name__}: {error}"[:600]}))
        sys.exit(1)
    things = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not things:
        print(json.dumps({"error": "the script made no mesh object"}))
        sys.exit(1)
    depsgraph = bpy.context.evaluated_depsgraph_get()
    parts = []
    for o in things:
        o.select_set(False)
        mesh = bpy.data.meshes.new_from_object(o.evaluated_get(depsgraph), depsgraph=depsgraph)
        mesh.transform(o.matrix_world)
        paint = mesh.color_attributes.new("Col", "BYTE_COLOR", "POINT")
        for poly in mesh.polygons:
            material = mesh.materials[poly.material_index] if len(mesh.materials) else None
            colour = colour_of(material)
            for i in poly.vertices:
                paint.data[i].color = colour
        merged = bpy.data.objects.new(o.name, mesh)
        bpy.context.scene.collection.objects.link(merged)
        parts.append(merged)
    for o in things:
        bpy.data.objects.remove(o)
    bpy.ops.object.select_all(action="DESELECT")
    for o in parts:
        o.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    if len(parts) > 1:
        bpy.ops.object.join()
    if len(bpy.context.active_object.data.vertices) > 400000:
        print(json.dumps({"error": "the model is too heavy: use fewer segments"}))
        sys.exit(1)
    bpy.ops.wm.ply_export(filepath=out, export_selected_objects=True, export_colors="SRGB", apply_modifiers=False, export_triangulated_mesh=True)
    print(json.dumps({"vertices": len(bpy.context.active_object.data.vertices)}))


main()
