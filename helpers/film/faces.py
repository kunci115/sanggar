#!/usr/bin/env python3
"""Anime faces drawn by code: transparent PNGs (eyes, brows, nose, mouth, blush) that the head material lays over the skin.

    python3 faces.py            # writes every expression x iris colour into $SANGGAR_FACES (default ~/Documents/Projects_/sanggar-assets/faces)

Blender's Python has no Pillow, so run this once with the system python (like the OSM basemaps).
Face space: u 0..1 across the head (0.5 = centre), v 0..1 from chin (0) to crown (1); the PNG is 512 x 512 with v flipped as in any image.
"""
import math
import os
import sys

from PIL import Image, ImageDraw, ImageFilter

OUT = os.path.expanduser(os.environ.get("SANGGAR_FACES", "~/Documents/Projects_/sanggar-assets/faces"))
S = 4                       # supersampling
N = 512
IRIS = {"brown": (110, 66, 38), "black": (38, 30, 36), "hazel": (140, 100, 50), "blue": (70, 110, 170)}
EXPRESSIONS = ("neutral", "smile", "talk", "surprised", "worried")
INK = (38, 26, 30, 255)


def px(v):
    return v * N * S


def arc(d, pts, width, fill=INK):
    d.line([(px(x), px(y)) for x, y in pts], fill=fill, width=max(1, int(width * N * S)), joint="curve")


def bez(p0, p1, p2, n=24):
    return [((1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * p1[0] + t * t * p2[0], (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * p1[1] + t * t * p2[1]) for t in [i / (n - 1) for i in range(n)]]


def eye(d, cx, cy, side, iris, expr):
    """One eye, side = -1 (viewer's left) or +1. Big almond white, tall iris with a gradient, pupil, two highlights, heavy upper lash with a flick."""
    w, h = 0.19, (0.215 if expr == "surprised" else 0.175)
    if expr == "smile":
        h *= 0.78
    x0, x1, y0, y1 = cx - w / 2, cx + w / 2, cy - h / 2, cy + h / 2
    d.ellipse([px(x0), px(y0), px(x1), px(y1)], fill=(250, 250, 252, 255))
    iw, ih = w * 0.72, h * 0.98
    ix, iy = cx + side * 0.004, cy + h * 0.02
    steps = 18
    for k in range(steps):                                   # iris: dark at the top, lighter toward the bottom
        t = k / (steps - 1)
        col = tuple(int(c * (0.45 + 0.85 * t)) for c in iris) + (255,)
        r = 1 - 0.35 * t
        d.ellipse([px(ix - iw / 2 * r), px(iy - ih / 2 + ih * 0.3 * t), px(ix + iw / 2 * r), px(iy + ih / 2 * (0.55 + 0.45 * (1 - t)) )], fill=col)
    d.ellipse([px(ix - iw * 0.2), px(iy - ih * 0.2), px(ix + iw * 0.2), px(iy + ih * 0.22)], fill=(15, 10, 14, 255))
    d.ellipse([px(ix - iw * 0.32), px(iy - ih * 0.40), px(ix - iw * 0.02), px(iy - ih * 0.08)], fill=(255, 255, 255, 255))
    d.ellipse([px(ix + iw * 0.12), px(iy + ih * 0.12), px(ix + iw * 0.28), px(iy + ih * 0.28)], fill=(255, 255, 255, 220))
    top = bez((x0 - 0.004, cy + h * 0.15), (cx, y0 - h * 0.22), (x1 + 0.004, cy + h * 0.1))
    arc(d, top, 0.013)                                       # upper lash
    flick = (x1 + 0.016, cy - h * 0.02) if side > 0 else (x0 - 0.016, cy - h * 0.02)
    arc(d, [top[-1] if side > 0 else top[0], flick], 0.010)
    arc(d, bez((x0 + 0.01, y1 - 0.005), (cx, y1 + 0.012), (x1 - 0.01, y1 - 0.005)), 0.004, (60, 40, 40, 200))   # lower lash
    # eyebrow
    by = y0 - 0.06
    lift = {"neutral": 0.0, "smile": -0.008, "talk": -0.004, "surprised": -0.03, "worried": 0.0}[expr]
    tilt = {"worried": -0.026}.get(expr, 0.0) * side                         # inner end up when worried
    arc(d, bez((cx - w * 0.5, by + 0.016 + lift + tilt), (cx, by - 0.012 + lift), (cx + w * 0.5, by + 0.012 + lift - tilt)), 0.012, (50, 34, 30, 255))


def mouth(d, expr):
    cx, cy = 0.5, 0.81
    if expr == "smile":
        arc(d, bez((cx - 0.05, cy - 0.006), (cx, cy + 0.032), (cx + 0.05, cy - 0.006)), 0.007, (150, 60, 60, 255))
    elif expr == "talk":
        d.ellipse([px(cx - 0.032), px(cy - 0.012), px(cx + 0.032), px(cy + 0.034)], fill=(120, 36, 44, 255))
        d.ellipse([px(cx - 0.02), px(cy + 0.015), px(cx + 0.02), px(cy + 0.032)], fill=(215, 105, 110, 255))
    elif expr == "surprised":
        d.ellipse([px(cx - 0.016), px(cy - 0.004), px(cx + 0.016), px(cy + 0.036)], fill=(120, 36, 44, 255))
    elif expr == "worried":
        arc(d, bez((cx - 0.04, cy + 0.01), (cx, cy - 0.012), (cx + 0.04, cy + 0.01)), 0.007, (150, 60, 60, 255))
    else:
        arc(d, bez((cx - 0.034, cy), (cx, cy + 0.008), (cx + 0.034, cy)), 0.006, (150, 60, 60, 255))


def face(expr, iris_name, path):
    big = Image.new("RGBA", (N * S, N * S), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    for side in (-1, 1):
        eye(d, 0.5 + side * 0.2, 0.60, side, IRIS[iris_name], expr)
    mouth(d, expr)
    arc(d, bez((0.485, 0.72), (0.5, 0.735), (0.515, 0.72)), 0.004, (170, 110, 90, 190))        # nose
    blush = Image.new("RGBA", big.size, (0, 0, 0, 0))
    bd = ImageDraw.Draw(blush)
    for side in (-1, 1):
        bd.ellipse([px(0.5 + side * 0.25 - 0.05), px(0.72), px(0.5 + side * 0.25 + 0.05), px(0.76)], fill=(235, 110, 110, 70))
    blush = blush.filter(ImageFilter.GaussianBlur(S * 5))
    out = Image.alpha_composite(blush, big).resize((N, N), Image.LANCZOS)
    out.save(path)


def main():
    os.makedirs(OUT, exist_ok=True)
    for e in EXPRESSIONS:
        for i in IRIS:
            face(e, i, os.path.join(OUT, "face_%s_%s.png" % (e, i)))
    print(len(EXPRESSIONS) * len(IRIS), "faces in", OUT)


if __name__ == "__main__":
    main()
