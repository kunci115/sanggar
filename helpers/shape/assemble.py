"""Puts meshes together like Lego, each fitted to a box.

    python assemble.py MANIFEST.json OUT.ply

MANIFEST is {"parts": [{"file", "remap", "center": [x, y, z], "size": [x, y, z]}]}. A mesh made
from a picture of a part seen from the left, its front to the right, has its depth on x, its
length on y and its height on z; "remap" turns that into x length, y width, z up. Each mesh is
stretched to the size of its box and centred on it. Needs numpy only. Prints one JSON line.
"""
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from enhance import read_ply, write_ply  # noqa: E402


def main():
    manifest, out = sys.argv[1:3]
    wanted = json.load(open(manifest))["parts"]
    base = os.path.dirname(os.path.abspath(manifest))
    points, colours, faces, offset = [], [], [], 0
    for part in wanted:
        xyz, rgba, tri = read_ply(os.path.join(base, os.path.basename(part["file"])))
        xyz = np.asarray(xyz, np.float64)
        if part.get("remap"):
            xyz = np.stack([xyz[:, 1], xyz[:, 0], xyz[:, 2]], 1)
        low, high = xyz.min(axis=0), xyz.max(axis=0)
        size = np.maximum(high - low, 1e-6)
        want = np.maximum(np.asarray(part["size"], np.float64), 0.005)
        xyz = (xyz - (low + high) / 2) / size * want + np.asarray(part["center"], np.float64)
        points.append(xyz)
        colours.append(rgba)
        faces.append(np.asarray(tri) + offset)
        offset += len(xyz)
    if not points:
        raise ValueError("there are no parts")
    write_ply(out, np.concatenate(points).astype(np.float32), np.concatenate(colours), np.concatenate(faces).astype(np.int32))
    print(json.dumps({"parts": len(points), "vertices": offset}))


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(1)
