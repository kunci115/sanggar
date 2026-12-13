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

BUILD = {
    "cutaway": kit.cutaway, "tbm": kit.tbm, "mall": kit.mall, "cloverleaf": kit.cloverleaf, "viaduct": kit.viaduct,
    "bus": kit.bus, "station": kit.station_canopy, "crane": kit.tower_crane, "cutaway_deep": kit.cutaway_deep, "train": kit.indo_train, "toll": kit.toll_deck, "kendaraan": kit.kendaraan, "note": kit.note, "gedung": kit.gedung, "canal": kit.canal,
}
POINT_KEYS = ("at", "to", "from", "look", "look_to")


def tup(v):
    return tuple(v) if isinstance(v, list) else v


def prop_kwargs(p, drop):
    return {k: tup(v) for k, v in p.items() if k not in drop}


def build_shot(shot, fps, size):
    shot.setdefault("seconds", 5.0)
    sc = kit.fresh(fps, size)
    n = max(1, round(shot["seconds"] * fps))
    sc.frame_start, sc.frame_end = 1, n
    g = shot.get("ground", True)
    if g:
        kit.ground(tup(g.get("color", (0.42, 0.58, 0.38))) if isinstance(g, dict) else (0.42, 0.58, 0.38))
    kit.sun_and_sky(shot.get("sun", 3.0), tup(shot.get("sky", (0.45, 0.7, 0.95))))
    tracked = []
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
            kit.label(p["text"], tup(p["at"]), p.get("size", 0.25), tup(p.get("color", kit.WHITE)), rot=tup(p.get("rot", (math.pi / 2, 0, 0))))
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
        if root is not None:
            tracked.append((p.get("kind"), p.get("name") or ("person:" + p.get("anim", "")), root))
        if root is not None and p.get("move"):
            m = p["move"]
            kit.move(root, tup(m["to"]), round(m.get("seconds", shot["seconds"]) * fps), 1 + round(m.get("delay", 0) * fps), m.get("smooth", False))
        if root is not None and p.get("spin"):
            kit.spin(root, p["spin"].get("axis", 2), p["spin"].get("turns", 1), n)
    kit.outline()
    c = shot.get("camera", {"from": (0, -3, 1), "look": (0, 0, 0.3)})
    kit.camera(n - 1, tup(c["from"]), tup(c.get("to", c["from"])), tup(c["look"]), tup(c["look_to"]) if c.get("look_to") else None,
               c.get("lens", 35), 1, c.get("smooth", True))
    shot["_tracked"] = tracked
    return sc, n


def visibility(sc, tracked, n):
    """For frames at the start, middle and end: which tracked things are inside the camera's view."""
    from bpy_extras.object_utils import world_to_camera_view
    seen = {}
    for f in sorted({1, max(1, n // 2), n}):
        sc.frame_set(f)
        for kind, name, ob in tracked:
            pts = [ob.matrix_world.translation + (ob.matrix_world.to_quaternion() @ kit.Vector((0, 0, 0.12)))]
            for c in ob.children_recursive[:1]:
                pass
            v = world_to_camera_view(sc, sc.camera, pts[0])
            inside = v.z > 0 and -0.02 <= v.x <= 1.02 and -0.02 <= v.y <= 1.02
            key = f"{kind}:{name}"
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
