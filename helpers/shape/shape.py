"""Turns one picture of a thing on a plain background into a coloured 3D mesh (TripoSR).

    python shape.py MODEL_FOLDER PICTURE OUT.ply [DEVICE]

MODEL_FOLDER holds config.yaml, config.json (the picture encoder's) and model.ckpt. The
background is found from the picture's border, so the picture must be a single object on a
plain backdrop. Prints one JSON line on success. Models are only read from the folder.
"""
import json
import os
import sys
import time

os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")
os.environ.setdefault("HF_HUB_OFFLINE", "1")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np
import torch
from PIL import Image

from enhance import enhance, write_ply
from tsr.system import TSR
from tsr.utils import resize_foreground

RESOLUTION = 160
BORDER = 6
DIFFERENT = 34


def cut_out(picture):
    """The object on a grey card, cropped square with room around it."""
    rgb = np.asarray(picture.convert("RGB"))
    a = rgb.astype(np.float32)
    edge = np.concatenate([a[:BORDER].reshape(-1, 3), a[-BORDER:].reshape(-1, 3)])
    alpha = (np.abs(a - np.median(edge, axis=0)).max(axis=2) > DIFFERENT).astype(np.uint8) * 255
    if alpha.max() == 0:
        raise ValueError("nothing stands out from the background")
    rgba = resize_foreground(Image.fromarray(np.dstack([rgb, alpha]), "RGBA"), 0.85)
    x = np.asarray(rgba).astype(np.float32) / 255.0
    x = x[:, :, :3] * x[:, :, 3:4] + (1 - x[:, :, 3:4]) * 0.5
    return Image.fromarray((x * 255).astype(np.uint8))


def main():
    folder, picture, out = sys.argv[1:4]
    device = sys.argv[4] if len(sys.argv) > 4 else ("mps" if torch.backends.mps.is_available() else "cpu")
    began = time.time()
    model = TSR.from_pretrained(folder, config_name="config.yaml", weight_name="model.ckpt")
    model.renderer.set_chunk_size(8192)
    model.to(device)
    with torch.no_grad():
        codes = model([cut_out(Image.open(picture))], device=device)
    mesh = model.extract_mesh(codes, True, resolution=RESOLUTION)[0]
    if os.environ.get("SANGGAR_RAW_MESH"):
        mesh.export(out)
    else:
        colours = np.asarray(mesh.visual.vertex_colors)
        xyz, rgba, faces, _ = enhance(np.asarray(mesh.vertices, np.float32), colours, np.asarray(mesh.faces, np.int32))
        write_ply(out, xyz, rgba, faces)
    print(json.dumps({"vertices": len(mesh.vertices), "faces": len(mesh.faces), "seconds": round(time.time() - began, 1), "device": device}))


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(1)
