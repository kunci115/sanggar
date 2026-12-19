"""Renders a film spec (JSON) to PNG frames with Blender. A spec only NAMES things from kit.py; no code in it is run.

    blender -b -P render_spec.py -- spec.json out_dir [shot_id ...] [--still] [--size 540x960]

Resumable: frames already on disk are skipped. `--still` renders only the middle frame of each shot (a preview).
"""
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy  # noqa: E402
import kit  # noqa: E402

import osm_city
import recipe_build

BUILD = {
    "osm": osm_city.build,
    "recipe": recipe_build.build,
    "model": recipe_build.build_model,
    "cutaway": kit.cutaway, "tbm": kit.tbm, "mall": kit.mall, "cloverleaf": kit.cloverleaf, "viaduct": kit.viaduct,
    "bus": kit.bus, "station": kit.station_canopy, "crane": kit.tower_crane, "cutaway_deep": kit.cutaway_deep, "train": kit.indo_train, "toll": kit.toll_deck, "kendaraan": kit.kendaraan, "note": kit.note, "depo": kit.depo, "gedung": kit.gedung, "canal": kit.canal,
}
POINT_KEYS = ("at", "to", "from", "look", "look_to")


def tup(v):
    return tuple(v) if isinstance(v, list) else v


def prop_kwargs(p, drop):
    return {k: tup(v) for k, v in p.items() if k not in drop}


LOOK = ""


def track_name(p):
    """The key under which a prop is reported as seen: it names the kind for vehicles and buildings, the text for labels."""
    kind = p["kind"]
    if kind == "build":
        sub = p.get("args", {}).get("kind")
        return p["name"] + (":" + sub if sub and p["name"] in ("kendaraan", "gedung") else "")
    if kind == "label":
        return p["text"]
    if kind == "person":
        return p.get("anim", "")
    return p.get("name") or ""


def fit_labels(sc, labels, n):
    """Make every 3D text fully visible at the middle of the shot: shrink it to at most 86% of the frame width, then slide it
    along the camera's right and up axes until its whole box sits inside the margins (measured, so it converges)."""
    from bpy_extras.object_utils import world_to_camera_view
    sc.frame_set(max(1, n // 2))
    cam = sc.camera
    rot = cam.matrix_world.to_quaternion()
    right, up = rot @ kit.Vector((1, 0, 0)), rot @ kit.Vector((0, 1, 0))

    def box(ob):
        bpy.context.view_layer.update()
        pts = [world_to_camera_view(sc, cam, ob.matrix_world @ kit.Vector(c)) for c in ob.bound_box]
        return min(p.x for p in pts), max(p.x for p in pts), min(p.y for p in pts), max(p.y for p in pts)

    for ob in labels:
        for _ in range(6):
            x0, x1, y0, y1 = box(ob)
            if x1 - x0 > 0.86:
                ob.scale = [v * 0.86 / (x1 - x0) for v in ob.scale]
                continue
            cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
            tx = min(max(cx, 0.07 + (x1 - x0) / 2), 0.93 - (x1 - x0) / 2)
            ty = min(max(cy, 0.2 + (y1 - y0) / 2), 0.85 - (y1 - y0) / 2)
            if abs(tx - cx) < 0.005 and abs(ty - cy) < 0.005:
                break
            here = world_to_camera_view(sc, cam, ob.matrix_world.translation)
            px = world_to_camera_view(sc, cam, ob.matrix_world.translation + right)
            py = world_to_camera_view(sc, cam, ob.matrix_world.translation + up)
            dx, dy = px.x - here.x, py.y - here.y
            ob.location += right * ((tx - cx) / dx if abs(dx) > 1e-6 else 0) + up * ((ty - cy) / dy if abs(dy) > 1e-6 else 0)

    placed = []
    for ob in labels:                      # then stack labels that landed on top of each other
        for _ in range(8):
            x0, x1, y0, y1 = box(ob)
            hit = next((b for b in placed if x0 < b[1] and x1 > b[0] and y0 < b[3] and y1 > b[2]), None)
            if hit is None:
                break
            here = world_to_camera_view(sc, cam, ob.matrix_world.translation)
            py = world_to_camera_view(sc, cam, ob.matrix_world.translation + up)
            dy = py.y - here.y
            ob.location += up * ((hit[2] - 0.03 - y1) / dy if abs(dy) > 1e-6 else 0)
        placed.append(box(ob))


def build_shot(shot, fps, size):
    shot.setdefault("seconds", 5.0)
    sc = kit.fresh(fps, size)
    n = max(1, round(shot["seconds"] * fps))
    sc.frame_start, sc.frame_end = 1, n
    g = shot.get("ground", True)
    if g:
        kit.ground(tup(g.get("color", (0.42, 0.58, 0.38))) if isinstance(g, dict) else (0.42, 0.58, 0.38))
    if shot.get("light"):
        kit.city_light(shot["light"], shot.get("sun", 1.0))
    else:
        kit.sun_and_sky(shot.get("sun", 3.0), tup(shot.get("sky", (0.45, 0.7, 0.95))))
    tracked, label_objs = [], []
    for p in shot.get("props", []):
        kind, root = p["kind"], None
        if kind == "asset":
            root = kit.place(p["name"], tup(p.get("at", (0, 0, 0))), p.get("rot", 0), p.get("size"), tup(p["tint"]) if p.get("tint") else None)
        elif kind == "person":
            root, arm = kit.person(**prop_kwargs(p, {"kind", "move", "spin"}))
        elif kind == "build":
            fn = BUILD[p["name"]]
            root = fn(**prop_kwargs(p.get("args", {}), set()))
            if p["name"] == "tbm":
                kit.spin(bpy.data.objects[root["head"]], 0, p.get("turns", 6) * shot["seconds"] / 5.0, n)
        elif kind == "label":
            root = kit.label(p["text"], tup(p["at"]), p.get("size", 0.25), tup(p.get("color", kit.WHITE)), rot=tup(p.get("rot", (math.pi / 2, 0, 0))))
        elif kind == "route":
            if p.get("image"):                      # resolved by `sanggar film resolve` (Rust): real points + basemap picture
                root, cu = kit.route_map([tuple(x) for x in p["points"]], p["names"], (0, 0, 0), tuple(p["size"]), image=p["image"])
            else:
                root, cu = kit.route_map([tuple(x) for x in p["points"]], p["names"], tup(p.get("at", (0, 0, 0))), tuple(p.get("size", (3.2, 5.0))))
            cu.bevel_factor_start = 0.0
            for f, v in ((1, 0.0), (max(2, int(n * 0.8)), 1.0)):
                cu.bevel_factor_end = v
                cu.keyframe_insert("bevel_factor_end", frame=f)
        elif kind == "trees":
            kit.trees([tuple(x) for x in p["at"]], p.get("name", "tree_palmTall"), p.get("size", 0.5))
        if kind == "label":
            label_objs.append(root)
        if root is not None:
            tracked.append((kind, track_name(p), root))
        if root is not None and p.get("move"):
            m = p["move"]
            kit.move(root, tup(m["to"]), round(m.get("seconds", shot["seconds"]) * fps), 1 + round(m.get("delay", 0) * fps), m.get("smooth", False))
        if root is not None and p.get("spin"):
            kit.spin(root, p["spin"].get("axis", 2), p["spin"].get("turns", 1), n)
    if LOOK == "anime":
        kit.toon()
    kit.outline(ink=(0.07, 0.04, 0.06) if LOOK == "anime" else (0.02, 0.02, 0.03), thickness=0.007 if LOOK == "anime" else 0.006)
    c = shot.get("camera", {"from": (0, -3, 1), "look": (0, 0, 0.3)})
    kit.camera(n - 1, tup(c["from"]), tup(c.get("to", c["from"])), tup(c["look"]), tup(c["look_to"]) if c.get("look_to") else None,
               c.get("lens", 35), 1, c.get("smooth", True))
    fit_labels(sc, label_objs, n)
    sc.frame_set(1)
    shot["_tracked"] = tracked
    return sc, n


LEADS = {"depo", "tbm", "cutaway", "train", "station", "crane", "toll", "depo", "viaduct", "cloverleaf", "mall", "note", "canal", "bus"}


def _framed(sc, ob, lead):
    """Is the thing shown whole enough to be recognised? Its screen box must be at least half inside the frame and not tiny
    (a lead object such as the tunnel machine or the train must fill 1% of the frame; a crowd member or a car, 0.05%)."""
    from bpy_extras.object_utils import world_to_camera_view
    meshes = [o for o in [ob] + list(ob.children_recursive[:80]) if o.type == "MESH"]
    xs, ys = [], []
    for o in meshes:
        for c in o.bound_box:
            v = world_to_camera_view(sc, sc.camera, o.matrix_world @ kit.Vector(c))
            if v.z > 0:
                xs.append(v.x)
                ys.append(v.y)
    if not xs:
        return True                      # text and curves: inside the frame is enough
    raw = (max(xs) - min(xs)) * (max(ys) - min(ys))
    if raw <= 0:
        return False
    w = max(0.0, min(1.0, max(xs)) - max(0.0, min(xs)))
    h = max(0.0, min(1.0, max(ys)) - max(0.0, min(ys)))
    clipped = w * h
    return (clipped / raw >= 0.5 or raw >= 0.6) and clipped >= (0.01 if lead else 0.0005)    # big things may run off the frame; small ones must not be cut


def _under(ob, root):
    while ob is not None:
        if ob == root:
            return True
        ob = ob.parent
    return False


def visibility(sc, tracked, n):
    """For frames at the start, middle and end: which tracked things have a part the camera really sees.
    A part counts when its centre is inside the frame AND a ray from the camera reaches it (nothing else is in front).
    Text and curves cannot be ray-cast, so they only need to be inside the frame.
    Result: {"kind:name": [samples seen, samples]}; Rust turns it back into props (`film check --seen`)."""
    from bpy_extras.object_utils import world_to_camera_view
    seen = {}
    for f in sorted({1, max(1, n // 2), n}):
        sc.frame_set(f)
        bpy.context.view_layer.update()
        deps = bpy.context.evaluated_depsgraph_get()
        eye = sc.camera.matrix_world.translation
        for kind, name, ob in tracked:
            parts = [ob] + list(ob.children_recursive[:40])
            inside = False
            for part in parts:
                solid_part = part.type == "MESH"
                centre = part.matrix_world @ (sum((kit.Vector(c) for c in part.bound_box), kit.Vector()) / 8) if part.type in ("MESH", "FONT", "CURVE") else part.matrix_world.translation
                v = world_to_camera_view(sc, sc.camera, centre)
                if not (v.z > 0 and 0.0 <= v.x <= 1.0 and 0.0 <= v.y <= 1.0):
                    continue
                if solid_part:
                    ray = centre - eye
                    hit, loc, _nor, _idx, hit_ob, _m = sc.ray_cast(deps, eye, ray.normalized(), distance=ray.length + 0.02)
                    if hit and not _under(hit_ob, ob) and (loc - eye).length < ray.length - 0.03:
                        continue
                inside = True
                break
            if inside:
                inside = _framed(sc, ob, name.split(":")[0] in LEADS)
            key = f"{kind}:{name}" if name else kind
            seen.setdefault(key, [0, 0])
            seen[key][0] += 1 if inside else 0
            seen[key][1] += 1
    return seen


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    still = "--still" in args
    size = (540, 960)
    if "--size" in args:
        w, h = args[args.index("--size") + 1].split("x")
        size = (int(w), int(h))
    pos = [a for i, a in enumerate(args) if not a.startswith("--") and not (i > 0 and args[i - 1] == "--size")]
    spec = json.load(open(pos[0]))
    global LOOK
    LOOK = spec.get("look", "")
    kit.ANIME = LOOK == "anime"
    out, only = pos[1], set(pos[2:])
    fps = spec.get("fps", 20)
    if "--report" in args:
        report = {}
        for shot in spec["shots"]:
            if only and shot["id"] not in only:
                continue
            sc, n = build_shot(shot, fps, (270, 480))
            report[shot["id"]] = visibility(sc, shot["_tracked"], n)
        os.makedirs(out, exist_ok=True)
        json.dump(report, open(os.path.join(out, "visibility.json"), "w"), indent=1)
        print("REPORT", len(report), flush=True)
        return
    for shot in spec["shots"]:
        if only and shot["id"] not in only:
            continue
        sc, n = build_shot(shot, fps, size)
        folder = os.path.join(out, shot["id"])
        os.makedirs(folder, exist_ok=True)
        if still:
            sc.frame_set(n // 2)
            sc.render.filepath = os.path.join(out, shot["id"] + ".png")
            bpy.ops.render.render(write_still=True)
        else:
            sc.render.use_overwrite = False
            sc.render.filepath = os.path.join(folder, "f_")
            bpy.ops.render.render(animation=True)
        print("SHOT", shot["id"], n, "frames", flush=True)


main()
