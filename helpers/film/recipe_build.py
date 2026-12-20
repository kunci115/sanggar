"""Builds an object from a recipe (see crates/film/src/recipe.rs): parts in metres, z up, front facing -y, standing on z = 0.
The recipe is data; this is the only code that reads it, so a new object needs a new recipe and no new code.
As a script it renders the object alone from three sides, for the agent to look at:
    blender -b -P recipe_build.py -- recipe.json out_dir
A piece (a ring, a small product) is not built here: crates/film/src/solid.rs builds it in Rust and writes a glTF
binary, which is only drawn here, from the same three sides:
    blender -b -P recipe_build.py -- piece.glb out_dir"""
import json
import math
import os
import sys

import bmesh
import bpy

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kit  # noqa: E402


def _material(m):
    mat = kit.solid(m["name"], m["color"], m.get("rough", 0.6), m.get("glow", 0.0))
    mat.node_tree.nodes["Principled BSDF"].inputs["Metallic"].default_value = m.get("metal", 0.0)
    return mat


def _mesh(shape, axis):
    """A mesh of extent 1 on every axis; a cylinder or cone runs along `axis`."""
    bm = bmesh.new()
    if shape == "box":
        bmesh.ops.create_cube(bm, size=1.0)
    elif shape == "sphere":
        bmesh.ops.create_uvsphere(bm, u_segments=20, v_segments=12, radius=0.5)
    else:
        bmesh.ops.create_cone(bm, cap_ends=True, segments=20, radius1=0.5, radius2=0.5 if shape == "cylinder" else 0.0, depth=1.0)
        if axis == "x":
            bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=kit.Matrix.Rotation(math.pi / 2, 3, "Y"))
        elif axis == "y":
            bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=kit.Matrix.Rotation(-math.pi / 2, 3, "X"))
    me = bpy.data.meshes.new(shape)
    bm.to_mesh(me)
    bm.free()
    if shape != "box":
        for poly in me.polygons:
            poly.use_smooth = True
    return me


def _part(part, mat, at, rot, root):
    if part["shape"] == "text":
        curve = bpy.data.curves.new("text", "FONT")
        curve.body, curve.size, curve.align_x, curve.align_y = part["text"], part["size"][2], "CENTER", "CENTER"
        curve.extrude = max(part["size"][1] / 2, 0.004)
        ob = bpy.data.objects.new(part["id"], curve)
        ob.rotation_euler = (math.radians(rot[0]) + math.pi / 2, math.radians(rot[1]), math.radians(rot[2]))
    else:
        ob = bpy.data.objects.new(part["id"], _mesh(part["shape"], part.get("axis", "z")))
        ob.scale = part["size"]
        ob.rotation_euler = [math.radians(a) for a in rot]
    ob.data.materials.append(mat)
    kit.link(ob)
    ob.location, ob.parent = at, root
    return ob


def build(file=None, recipe=None, at=(0, 0, 0), rot=0.0, scale=1.0):
    """The object as one root empty. `scale` turns metres into scene units (0.132 in a map scene); `rot` is degrees about z."""
    recipe = recipe or json.load(open(file))
    root = kit.empty(recipe.get("object", "object"))
    mats = {m["name"]: _material(m) for m in recipe["materials"]}
    for part in recipe["parts"]:
        repeat = part.get("repeat") or {"count": 1, "step": [0, 0, 0]}
        sides = [1, -1] if part.get("mirror") in ("x", "y") else [1]
        k = {"x": 0, "y": 1}.get(part.get("mirror"), 0)
        for side in sides:
            for i in range(max(1, repeat["count"])):
                at_i = [part["at"][j] + repeat["step"][j] * i for j in range(3)]
                rot_i = list(part.get("rot", (0, 0, 0)))
                if side < 0:
                    at_i[k] = -at_i[k]
                    rot_i = [a if j == k else -a for j, a in enumerate(rot_i)]
                _part(part, mats[part["material"]], at_i, rot_i, root)
    root.location, root.rotation_euler, root.scale = at, (0, 0, math.radians(rot)), (scale, scale, scale)
    return root


def lies_across(x, y, size_m):
    """Whether a model of extents `x` and `y` is a long thing lying along x: clearly longer than
    wide by its real size, and its long side on x. A square thing (a lamp, a table) is left as it is."""
    real = sorted(float(v) for v in size_m[:2])
    long_thing = real[0] > 0 and real[1] / real[0] >= 1.3
    return long_thing and x > y * 1.15


def build_model(file=None, at=(0, 0, 0), rot=0.0, scale=1.0, size_m=(1.0, 1.0, 1.0)):
    """A ready-made glTF model fitted to a size in metres, centred and standing on z = 0, as one root empty.
    A tall thing (a lamp) is fitted by its height, anything else by its longest horizontal side."""
    new = kit.load_file(file)
    top = [o for o in new if o.parent is None]
    bpy.context.view_layer.update()
    lo, hi = kit._bounds(new)
    size = hi - lo
    length, height = max(size_m[0], size_m[1]), size_m[2]
    if size.z > 0 and height >= length:
        fit = height / size.z
    else:
        fit = length / max(size.x, size.y, 1e-6)
    root = kit.empty(os.path.basename(file))
    pivot = kit.empty("pivot")
    pivot.parent = root
    for o in top:
        o.parent = pivot
    cx, cy = -(lo.x + hi.x) / 2, -(lo.y + hi.y) / 2
    if lies_across(size.x, size.y, size_m):
        # A long thing (a car) lies along y here, as the packs' models and the recipes do. A
        # downloaded model may lie along x: it is turned a quarter, about its own middle.
        pivot.rotation_euler = (0, 0, math.pi / 2)
        pivot.location = (-cy, cx, -lo.z)
    else:
        pivot.location = (cx, cy, -lo.z)
    k = fit * scale
    root.location, root.rotation_euler, root.scale = at, (0, 0, math.radians(rot)), (k, k, k)
    return root


def _extent(root):
    """The corners of everything under `root`, in world space: (low, high)."""
    bpy.context.view_layer.update()
    pts = []
    for ob in root.children_recursive:
        pts += [ob.matrix_world @ kit.Vector(c) for c in ob.bound_box]
    low = [min(p[i] for p in pts) for i in range(3)]
    high = [max(p[i] for p in pts) for i in range(3)]
    return low, high


def views(recipe_path, out):
    """Three pictures of the object alone on a plain floor: front-left, side, from above. Also writes its measured size."""
    sc = kit.fresh(size=(640, 640))
    drawn_only = recipe_path.endswith(".glb")
    if drawn_only:  # built in Rust, in metres: drawn as it is
        root = kit.empty("piece")
        for ob in kit.load_file(recipe_path):
            if ob.parent is None:
                ob.parent = root
    else:
        root = build(file=recipe_path)
    low, high = _extent(root)
    mid = [(low[i] + high[i]) / 2 for i in range(3)]
    reach = max(math.dist(low, high) / 2, 0.0005 if drawn_only else 0.05)
    kit.box((reach * 40, reach * 40, 0.02), (mid[0], mid[1], -0.01), kit.solid("floor", (0.42, 0.43, 0.47), 0.9))
    kit.sun_and_sky(2.0, (0.55, 0.6, 0.7))
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    kit.link(cam)
    cam.data.lens = 50
    sc.camera = cam
    away = reach / math.tan(cam.data.angle / 2) * 1.25
    cam.data.clip_start, cam.data.clip_end = away / 100, away * 100  # a ring is 2 cm, a plaza 80 m
    os.makedirs(out, exist_ok=True)
    for name, turn, lift in (("front", -35, 14), ("side", 90, 8), ("above", -35, 52)):
        a, e = math.radians(turn - 90), math.radians(lift)
        cam.location = (mid[0] + away * math.cos(e) * math.cos(a), mid[1] + away * math.cos(e) * math.sin(a), mid[2] + away * math.sin(e))
        cam.rotation_euler = (kit.Vector(mid) - cam.location).to_track_quat("-Z", "Y").to_euler()
        sc.render.filepath = os.path.join(out, name + ".png")
        bpy.ops.render.render(write_still=True)
    if drawn_only:  # its builder measured it, in its own unit
        print("VIEWS", flush=True)
        return
    size = [round(high[i] - low[i], 3) for i in range(3)]
    json.dump({"size_m": size, "lowest_m": round(low[2], 3), "parts": len(root.children_recursive)}, open(os.path.join(out, "measured.json"), "w"))
    print("VIEWS", size, flush=True)


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:]
    views(args[0], args[1])
