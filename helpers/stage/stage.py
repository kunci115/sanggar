"""Renders the 3D frames of a film.

Usage: blender -b --factory-startup -P stage.py -- <job.json> <out folder>
The job names the frame rate, the size, each scene with its first and last second, and the
frames wanted. Each frame is saved and then named on a line "FRAME <path>".

Only the scene on screen is drawn: the others are switched off, so a frame costs what its
own scene costs, O(objects + pixels), however many the film has.
"""
import json
import random
import sys
from bisect import bisect_right
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).parent))
from parts import cloud, into, link, sky_and_sun
from scenes import SCENES


def main() -> None:
    job_path, out = sys.argv[sys.argv.index("--") + 1:]
    job = json.loads(Path(job_path).read_text())
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    sky_and_sun()

    # One set for each kind used, however often it is used.
    sets = {}
    for kind in dict.fromkeys(s["kind"] for s in job["scenes"]):
        collection = bpy.data.collections.new(kind)
        scene.collection.children.link(collection)
        into(collection)
        random.seed(kind)
        move, look = SCENES[kind](0.0)
        clouds = [(cloud((x, y, z)), x) for x, y, z in ((-3.2, 16, 6.8), (2.6, 20, 9.0), (0.4, 24, 5.2))]
        # The model stands in a dark room, where a sky would not belong.
        sets[kind] = (collection, move, look, [] if kind == "model" else clouds)
        if kind == "model":
            for one, _ in clouds:
                for part in one.children:
                    part.hide_render = True
        into(None)

    camera = link(bpy.data.objects.new("camera", bpy.data.cameras.new("camera")))
    camera.data.lens = 62
    scene.camera = camera
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = job["size"]
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "Standard"
    scene.eevee.taa_render_samples = 16
    for name in ("use_shadows", "use_raytracing"):
        if hasattr(scene.eevee, name):
            setattr(scene.eevee, name, True)

    starts = [s["start"] for s in job["scenes"]]
    shown = None
    for n in job["frames"]:
        t = n / job["fps"]
        cut = job["scenes"][max(bisect_right(starts, t) - 1, 0)]
        collection, move, look, clouds = sets[cut["kind"]]
        if collection is not shown:
            for other, *_ in sets.values():
                other.hide_render = other.hide_viewport = other is not collection
            shown = collection
        since, length = max(t - cut["start"], 0.0), max(cut["end"] - cut["start"], 0.1)
        move(since, length)
        for one, home in clouds:
            one.location.x = home + since * 0.45
        camera.location, aim = look(since, length)
        camera.rotation_euler = (aim - camera.location).to_track_quat("-Z", "Y").to_euler()
        path = str(Path(out) / f"{n:05d}.png")
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        print(f"\nFRAME {path}", flush=True)


main()
