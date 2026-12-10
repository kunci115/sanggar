"""Renders the 3D frames of a film.

Usage: blender -b --factory-startup -P stage.py -- <job.json> <out folder>
The job names the frame rate, the size, each scene with its first and last second, and the
frames wanted. Each frame is saved and then named on a line "FRAME <path>".

Only the scene on screen is drawn: the others are switched off, so a frame costs what its
own scene costs, O(objects + pixels), however many the film has.
"""
import json
import math
import random
import sys
from bisect import bisect_right
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).parent))
import parts
from parts import cloud, into, link, sky_and_sun, sky_tone
from scenes import SCENES
from world import compose


def key_of(cut):
    """What makes two scenes the same set."""
    return json.dumps([cut["kind"], cut.get("place"), cut.get("things"), cut.get("custom"), cut.get("weather"), cut.get("backdrop")], sort_keys=True)


def main() -> None:
    job_path, out = sys.argv[sys.argv.index("--") + 1:]
    job = json.loads(Path(job_path).read_text())
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    film = job.get("look", "film") == "film"
    if film:
        # Quieter colours, a low warm sun and a shallow focus: it reads as a picture, not a toy.
        parts.GRADE[:] = [0.78, 0.9]
        parts.TONE[:] = [0.5, 4.6, (1.0, 0.8, 0.58)]
    sky_and_sun()
    if film:
        bpy.data.objects["sun"].rotation_euler = (math.radians(64), math.radians(-35), 0)

    # One set for each different scene, however often it is used.
    sets = {}
    for cut in job["scenes"]:
        key = key_of(cut)
        if key in sets:
            continue
        collection = bpy.data.collections.new(str(len(sets)))
        scene.collection.children.link(collection)
        into(collection)
        random.seed(key)
        move, look = compose(cut) if cut["kind"] == "compose" else SCENES[cut["kind"]](0.0)
        # A sky has no place indoors or in the model's dark room.
        indoors = cut["kind"] == "model" or cut.get("place") in ("room", "office", "night", "studio", "space", "underwater")
        clouds = [] if indoors else [(cloud((x, y, z)), x) for x, y, z in ((-3.2, 16, 6.8), (2.6, 20, 9.0), (0.4, 24, 5.2))]
        sets[key] = (collection, move, look, clouds)
        into(None)

    camera = link(bpy.data.objects.new("camera", bpy.data.cameras.new("camera")))
    camera.data.lens = 62
    if film:
        camera.data.dof.use_dof = True
        camera.data.dof.aperture_fstop = 1.8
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
        collection, move, look, clouds = sets[key_of(cut)]
        if collection is not shown:
            for other, *_ in sets.values():
                other.hide_render = other.hide_viewport = other is not collection
            shown = collection
        since, length = max(t - cut["start"], 0.0), max(cut["end"] - cut["start"], 0.1)
        sky_tone()  # a scene that wants another sky sets it in its own move
        move(since, length)
        for one, home in clouds:
            one.location.x = home + since * 0.45
        camera.location, aim = look(since, length)
        camera.rotation_euler = (aim - camera.location).to_track_quat("-Z", "Y").to_euler()
        if film:
            camera.data.dof.focus_distance = (aim - camera.location).length
        path = str(Path(out) / f"{n:05d}.png")
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        print(f"\nFRAME {path}", flush=True)


main()
