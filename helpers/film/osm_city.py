"""A real place in 3D from OpenStreetMap data. The geometry is made in Rust (crates/film osm.rs + osm_mesh.rs, run by
`sanggar film resolve` or `sanggar film area`): buildings extruded from their real outlines, roads and rails as ribbons,
water, ground, written as one OBJ per colour plus a manifest. Blender only imports the files and colours them.
Scene units: 0.132 per metre (a 4.4 m car is 0.58 units); origin is the centre of the area, y is north."""
import json

import bpy

import kit


def build(mesh=None, area=None, data=None):
    """The place as one root empty at the origin. `mesh` is the manifest path put there by resolve."""
    if not mesh:
        raise ValueError(f"osm area {area!r} has no mesh: run `sanggar film resolve` or `film area` first")
    manifest = json.load(open(mesh))
    root = kit.empty(f"osm_{area or 'place'}")
    for g in manifest["groups"]:
        before = set(bpy.data.objects)
        bpy.ops.wm.obj_import(filepath=g["file"], forward_axis="Y", up_axis="Z")   # axes kept as written (z up)
        for o in set(bpy.data.objects) - before:
            o.data.materials.clear()
            o.data.materials.append(kit.solid(g["name"], g["colour"], g["rough"]))
            o.parent = root
    root["landmarks"] = json.dumps(manifest.get("landmarks") or [])
    root["credit"] = manifest.get("credit") or ""
    return root
