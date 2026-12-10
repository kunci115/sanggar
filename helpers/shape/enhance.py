"""Tidies a mesh made from one picture: floating specks go, the stair-steps of the grid are
smoothed away and the vertex colours are evened out. Only numpy is needed.

    python enhance.py IN.ply OUT.ply

Steps, each O(v + f) for v vertices and f faces (the loops run a fixed number of times, the
component search at most the longest path through the mesh):
  1. degenerate faces are dropped;
  2. connected pieces are found and every piece with under 12 % of the biggest piece's faces
     is dropped (the model's floating specks and slabs);
  3. Taubin smoothing (a shrink step, then a slightly larger grow step) removes the noise of
     the marching grid without making the thing smaller;
  4. colours are averaged with the neighbours, given a little more saturation, and a very dark
     thing is lifted so that its shape can be read.
"""
import json
import sys

import numpy as np

KEEP = 0.12
TAUBIN = (0.55, -0.58, 14)
COLOUR_PASSES = 2
SATURATION = 1.12
BRIGHT = 105.0  # a mesh darker than this on average is lifted towards it


def read_ply(path):
    """(vertices float32 n×3, colours uint8 n×4, faces int32 m×3) of a binary PLY of triangles."""
    raw = open(path, "rb").read()
    end = raw.index(b"end_header\n") + len(b"end_header\n")
    head = raw[:end].decode().split("\n")
    n = next(int(l.split()[2]) for l in head if l.startswith("element vertex"))
    m = next(int(l.split()[2]) for l in head if l.startswith("element face"))
    props = [l.split()[1:] for l in head if l.startswith("property") and "list" not in l]
    kinds = {"float": "<f4", "uchar": "u1", "int": "<i4", "uint": "<u4", "double": "<f8"}
    vertex = np.dtype([(name, kinds[kind]) for kind, name in props])
    v = np.frombuffer(raw, vertex, n, end)
    at = end + vertex.itemsize * n
    face = np.dtype([("n", "u1"), ("i", "<i4", 3)])
    f = np.frombuffer(raw, face, m, at)
    xyz = np.stack([v["x"], v["y"], v["z"]], 1).astype(np.float32)
    if "red" in v.dtype.names:
        alpha = v["alpha"] if "alpha" in v.dtype.names else np.full(n, 255, np.uint8)
        rgba = np.stack([v["red"], v["green"], v["blue"], alpha], 1).astype(np.uint8)
    else:
        rgba = np.full((n, 4), 200, np.uint8)
    return xyz, rgba, f["i"].astype(np.int32)


def write_ply(path, xyz, rgba, faces):
    n, m = len(xyz), len(faces)
    head = (
        "ply\nformat binary_little_endian 1.0\n"
        f"element vertex {n}\nproperty float x\nproperty float y\nproperty float z\n"
        "property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"
        f"element face {m}\nproperty list uchar int vertex_indices\nend_header\n"
    ).encode()
    vertex = np.zeros(n, np.dtype([("p", "<f4", 3), ("c", "u1", 4)]))
    vertex["p"], vertex["c"] = xyz, rgba
    face = np.zeros(m, np.dtype([("n", "u1"), ("i", "<i4", 3)]))
    face["n"], face["i"] = 3, faces
    with open(path, "wb") as out:
        out.write(head + vertex.tobytes() + face.tobytes())


def clean_faces(xyz, faces):
    a, b, c = faces[:, 0], faces[:, 1], faces[:, 2]
    area = np.linalg.norm(np.cross(xyz[b] - xyz[a], xyz[c] - xyz[a]), axis=1)
    return faces[(a != b) & (b != c) & (a != c) & (area > 1e-12)]


def pieces(count, faces):
    """A label for each vertex: the smallest vertex number in its connected piece."""
    label = np.arange(count)
    while True:
        low = label[faces].min(axis=1)
        before = label.copy()
        for k in range(3):
            np.minimum.at(label, faces[:, k], low)
        label = label[label]  # jump along the chains so long pieces settle quickly
        if np.array_equal(label, before):
            return label


def drop_specks(xyz, rgba, faces):
    label = pieces(len(xyz), faces)
    size = np.bincount(label[faces[:, 0]], minlength=len(xyz))
    keep = size >= KEEP * size.max()
    faces = faces[keep[label[faces[:, 0]]]]
    used = np.unique(faces)
    remap = np.full(len(xyz), -1, np.int64)
    remap[used] = np.arange(len(used))
    return xyz[used], rgba[used], remap[faces].astype(np.int32), int(keep.sum())


def neighbours(count, faces):
    """Edges both ways and how many each vertex has."""
    e = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    e = np.unique(np.sort(e, axis=1), axis=0)
    src, dst = np.concatenate([e[:, 0], e[:, 1]]), np.concatenate([e[:, 1], e[:, 0]])
    return src, dst, np.maximum(np.bincount(src, minlength=count), 1)


def mean_of_neighbours(values, src, dst, degree):
    total = np.zeros_like(values)
    np.add.at(total, src, values[dst])
    return total / degree[:, None]


def smooth(xyz, src, dst, degree):
    shrink, grow, rounds = TAUBIN
    p = xyz.astype(np.float64)
    for _ in range(rounds):
        for step in (shrink, grow):
            p += step * (mean_of_neighbours(p, src, dst, degree) - p)
    return p.astype(np.float32)


def enrich(rgba, src, dst, degree):
    c = rgba[:, :3].astype(np.float32)
    for _ in range(COLOUR_PASSES):
        c = 0.5 * c + 0.5 * mean_of_neighbours(c, src, dst, degree)
    grey = c.mean(axis=1, keepdims=True)
    c = np.clip(grey + (c - grey) * SATURATION, 0, 255)
    mean = float(c.mean())
    if mean < BRIGHT:
        # A gamma lift keeps the blacks black and opens up the shadows of a dark thing.
        gamma = np.log(BRIGHT / 255) / np.log(max(mean, 1.0) / 255)
        c = 255 * (c / 255) ** gamma
    out = rgba.copy()
    out[:, :3] = c.astype(np.uint8)
    return out


def roughness(xyz, faces):
    """The mean angle in degrees between the normals of faces that share a vertex pair."""
    n = np.cross(xyz[faces[:, 1]] - xyz[faces[:, 0]], xyz[faces[:, 2]] - xyz[faces[:, 0]])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    vertex = np.zeros_like(xyz)
    for k in range(3):
        np.add.at(vertex, faces[:, k], n)
    vertex /= np.maximum(np.linalg.norm(vertex, axis=1, keepdims=True), 1e-12)
    return float(np.degrees(np.arccos(np.clip((n[:, None, :] * vertex[faces]).sum(2), -1, 1))).mean())


def enhance(xyz, rgba, faces):
    """(vertices, colours, faces, report)."""
    report = {"before": {"vertices": len(xyz), "faces": len(faces), "rough": round(roughness(xyz, faces), 2)}}
    faces = clean_faces(xyz, faces)
    xyz, rgba, faces, kept = drop_specks(xyz, rgba, faces)
    src, dst, degree = neighbours(len(xyz), faces)
    xyz = smooth(xyz, src, dst, degree)
    rgba = enrich(rgba, src, dst, degree)
    report["after"] = {"vertices": len(xyz), "faces": len(faces), "rough": round(roughness(xyz, faces), 2), "pieces_kept": kept}
    return xyz, rgba, faces, report


def main():
    source, out = sys.argv[1:3]
    xyz, rgba, faces, report = enhance(*read_ply(source))
    write_ply(out, xyz, rgba, faces)
    print(json.dumps(report))


if __name__ == "__main__":
    main()
