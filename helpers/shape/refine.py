"""Makes a photogrammetry scan (USD) into a game-ready mesh, the way a 3D artist does it:
clean it, rebuild it with fewer, tidy faces, unwrap it, and bake the detail of the dense scan into
textures of the light mesh.

    blender -b --python refine.py -- SCAN.usdz OUT.ply [FACES] [TEXTURE_PIXELS]

Writes OUT.ply (with UVs), OUT.albedo.png (colour) and OUT.normal.png (surface detail), and prints
one JSON line with what was done.
"""
import json
import math
import sys

import bmesh
import bpy


def fail(why):
    print(json.dumps({"error": why}))
    sys.exit(1)


def only(things):
    bpy.ops.object.select_all(action="DESELECT")
    for o in things:
        o.select_set(True)
    bpy.context.view_layer.objects.active = things[0]


def clean(thing):
    """Joins the pieces, merges doubled points, and drops what is not the object: islands of
    faces that are loose from the main body and small beside it."""
    bpy.ops.object.mode_set(mode="OBJECT")
    mesh = thing.data
    cut = bmesh.new()
    cut.from_mesh(mesh)
    bmesh.ops.remove_doubles(cut, verts=cut.verts, dist=1e-6)
    cut.faces.ensure_lookup_table()
    seen, islands = set(), []
    for face in cut.faces:
        if face.index in seen:
            continue
        stack, group = [face], []
        seen.add(face.index)
        while stack:
            f = stack.pop()
            group.append(f)
            for edge in f.edges:
                for g in edge.link_faces:
                    if g.index not in seen:
                        seen.add(g.index)
                        stack.append(g)
        islands.append(group)
    islands.sort(key=lambda g: -sum(f.calc_area() for f in g))
    biggest = sum(f.calc_area() for f in islands[0])
    drop = [f for g in islands[1:] if sum(f.calc_area() for f in g) < 0.03 * biggest for f in g]
    bmesh.ops.delete(cut, geom=drop, context="FACES")
    loose = [v for v in cut.verts if not v.link_faces]
    bmesh.ops.delete(cut, geom=loose, context="VERTS")
    cut.to_mesh(mesh)
    cut.free()
    return len(islands), len(drop)


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    source, out = args[:2]
    faces = int(args[2]) if len(args) > 2 else 30000
    size = int(args[3]) if len(args) > 3 else 2048
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.usd_import(filepath=source)
    things = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not things:
        fail("the model has no mesh")
    only(things)
    if len(things) > 1:
        bpy.ops.object.join()
    high = bpy.context.active_object
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    islands, dropped = clean(high)
    high.name = "high"
    dense = len(high.data.polygons)

    # The light mesh: a copy with fewer faces. Quadriflow gives tidy quads when the scan is
    # closed enough for it; otherwise the faces are collapsed.
    low = high.copy()
    low.data = high.data.copy()
    low.name = "low"
    bpy.context.scene.collection.objects.link(low)
    low.data.materials.clear()
    only([low])
    how = "collapse"
    if dense > faces:
        try:
            bpy.ops.object.quadriflow_remesh(target_faces=faces, use_mesh_symmetry=False,
                                              use_preserve_sharp=False, use_preserve_boundary=False)
            how = "quadriflow"
            if len(low.data.polygons) < faces // 4:
                raise RuntimeError("too few faces")
        except Exception:
            low.data = high.data.copy()
            low.data.materials.clear()
            mod = low.modifiers.new("fewer", "DECIMATE")
            mod.ratio = faces / dense
            bpy.ops.object.modifier_apply(modifier="fewer")
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.quads_convert_to_tris() if False else None
    bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.003)
    bpy.ops.object.mode_set(mode="OBJECT")

    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 1
    scene.cycles.use_denoising = False
    paint = {}
    for kind, space in (("albedo", "sRGB"), ("normal", "Non-Color")):
        image = bpy.data.images.new(kind, size, size, alpha=False)
        image.colorspace_settings.name = space
        paint[kind] = image
    material = bpy.data.materials.new("bake")
    material.use_nodes = True
    low.data.materials.append(material)
    target = material.node_tree.nodes.new("ShaderNodeTexImage")
    cage = size // 128 + 2

    def bake(kind, **options):
        target.image = paint[kind]
        material.node_tree.nodes.active = target
        only([high, low])
        bpy.context.view_layer.objects.active = low
        scene.render.bake.use_selected_to_active = True
        scene.render.bake.margin = cage
        scene.render.bake.cage_extrusion = 0.02 * max(high.dimensions)
        scene.render.bake.max_ray_distance = 0.06 * max(high.dimensions)
        bpy.ops.object.bake(**options)

    bake("normal", type="NORMAL")
    scene.render.bake.use_pass_direct = False
    scene.render.bake.use_pass_indirect = False
    scene.render.bake.use_pass_color = True
    bake("albedo", type="DIFFUSE")
    for kind, image in paint.items():
        image.filepath_raw = out[:-4] + f".{kind}.png"
        image.file_format = "PNG"
        image.save()
    only([low])
    bpy.ops.wm.ply_export(filepath=out, export_selected_objects=True, export_colors="NONE",
                          export_uv=True, export_normals=True, apply_modifiers=True,
                          export_triangulated_mesh=True)
    print(json.dumps({"dense": dense, "light": len(low.data.polygons), "islands": islands,
                      "dropped": dropped, "remesh": how, "texture": size}))


main()
