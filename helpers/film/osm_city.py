"""A real place in 3D from OpenStreetMap data (made by `sanggar film area` / `resolve`, crate osm.rs).
Blender only draws: buildings are extruded from their real outlines, roads and rails are ribbons of their
real width, water is flat. Heights are real when mapped and a steady guess otherwise (`h_src`).
Coordinates in the file are metres east/north of the area centre; the scene uses SCALE units per metre
(a car 4.4 m is 0.58 units, so 0.132). Merged into a few meshes per material so thousands of buildings stay fast."""
import json
import math
import random

import bpy
import bmesh

import kit

SCALE = 0.132
WALLS = [(0.93, 0.86, 0.74), (0.88, 0.78, 0.66), (0.80, 0.84, 0.88), (0.92, 0.80, 0.72), (0.84, 0.88, 0.78), (0.95, 0.93, 0.88)]
GLASS = [(0.52, 0.74, 0.88), (0.45, 0.68, 0.82), (0.60, 0.80, 0.86)]
ROAD = (0.20, 0.21, 0.24)
TOLL = (0.15, 0.17, 0.24)
FOOT = (0.78, 0.76, 0.72)
RAIL = (0.38, 0.34, 0.30)
WATER = (0.30, 0.58, 0.82)
GROUND = (0.62, 0.70, 0.52)


def _area(pts):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1])) / 2


def _bucket_of(b, wall_i, rng):
    """Tall towers read as glass; the rest take a steady wall colour."""
    return ("glass", rng.randrange(len(GLASS))) if b["h"] >= 45 else ("wall", wall_i % len(WALLS))


def _buildings(data, s):
    """Extrude every outline into one mesh per colour."""
    rng = random.Random(7)
    groups = {}
    for i, b in enumerate(data["buildings"]):
        pts = [tuple(p) for p in b["pts"]]
        if len(pts) < 3 or abs(_area(pts)) < 4:
            continue
        if _area(pts) < 0:
            pts.reverse()
        groups.setdefault(_bucket_of(b, i + rng.randrange(3), rng), []).append((pts, b["h"] * s))
    objs = []
    for (kind, k), items in groups.items():
        bm = bmesh.new()
        for pts, h in items:
            try:
                f = bm.faces.new([bm.verts.new((x * s, y * s, 0.0)) for x, y in pts])
            except ValueError:
                continue
            ext = bmesh.ops.extrude_face_region(bm, geom=[f])
            top = [v for v in ext["geom"] if isinstance(v, bmesh.types.BMVert)]
            bmesh.ops.translate(bm, vec=(0, 0, h), verts=top)
            bm.faces.remove(f)
        colour = (GLASS if kind == "glass" else WALLS)[k]
        me = bpy.data.meshes.new(f"bld_{kind}{k}")
        bm.normal_update()
        bm.to_mesh(me)
        bm.free()
        o = bpy.data.objects.new(f"bld_{kind}{k}", me)
        o.data.materials.append(kit.solid(f"bld_{kind}{k}", colour, 0.35 if kind == "glass" else 0.8))
        objs.append(kit.link(o))
    return objs


def _ribbon(pts, width, z):
    """Vertices and quads of a flat strip of `width` along a polyline (mitred, clipped at sharp corners)."""
    verts, faces = [], []
    n = len(pts)
    if n < 2:
        return verts, faces
    hw = width / 2
    for i, (x, y) in enumerate(pts):
        a = pts[max(i - 1, 0)]
        b = pts[min(i + 1, n - 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        d = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / d, dx / d
        verts.append((x + nx * hw, y + ny * hw, z))
        verts.append((x - nx * hw, y - ny * hw, z))
    for i in range(n - 1):
        faces.append((2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2))
    return verts, faces


def _strips(items, s, colour, name, z_of):
    """One merged mesh of ribbons: items are (points in metres, width in metres, layer)."""
    verts, faces = [], []
    for pts, w, layer in items:
        v, f = _ribbon([(x * s, y * s) for x, y in pts], w * s, z_of(layer))
        faces += [tuple(i + len(verts) for i in q) for q in f]
        verts += v
    if not faces:
        return None
    return kit.mesh_obj(name, verts, faces, kit.solid(name, colour, 0.9))


def build(data=None, area=None, scale=SCALE, ground=True, tunnels=False):
    """The place as one root empty at the origin. `data` is the scene file (put there by resolve)."""
    if not data:
        raise ValueError(f"osm area {area!r} has no data: run `sanggar film resolve` or `film area` first")
    d = json.load(open(data))
    s = scale
    root = kit.empty(f"osm_{area or 'place'}")
    parts = _buildings(d, s)
    def z_road(layer):
        return 0.004 + max(layer, 0) * 5.0 * s
    drawn = [r for r in d["roads"] if not r["tunnel"] and len(r["pts"]) >= 2]
    for tag, colour, sel in (
        ("road", ROAD, lambda r: r["kind"] not in ("footway", "pedestrian", "path", "cycleway") and not r["toll"]),
        ("toll", TOLL, lambda r: r["toll"]),
        ("foot", FOOT, lambda r: r["kind"] in ("footway", "pedestrian", "path", "cycleway")),
    ):
        items = [(r["pts"], r["w"], r["layer"]) for r in drawn if sel(r)]
        o = _strips(items, s, colour, tag, (lambda l: z_road(l) + (0.002 if tag == "foot" else 0)))
        parts.append(o)
    rails = [(r["pts"], 3.0, r["layer"]) for r in d["rails"] if (tunnels or not r["tunnel"]) and len(r["pts"]) >= 2]
    parts.append(_strips(rails, s, RAIL, "rail", lambda l: 0.006 + max(l, 0) * 5.0 * s))
    water = [(w["pts"], w["w"], 0) for w in d["water"] if not w["area"] and len(w["pts"]) >= 2]
    parts.append(_strips(water, s, WATER, "stream", lambda l: 0.003))
    for w in d["water"]:
        if w["area"] and len(w["pts"]) >= 3:
            parts.append(kit.mesh_obj("lake", [(x * s, y * s, 0.003) for x, y in w["pts"]], [tuple(range(len(w["pts"])))], kit.solid("lake", WATER, 0.3)))
    if ground:
        g = kit.ground(GROUND, size=4000 * s)
        parts.append(g)
    for o in parts:
        if o is not None:
            o.parent = root
    root["landmarks"] = json.dumps(d.get("landmarks", []))
    root["credit"] = d.get("credit", "")
    return root
