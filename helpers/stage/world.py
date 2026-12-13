"""Scenes put together from parts: a place, a few things and what each of them does.

A director (a language model or a person) only names them; nothing it writes is run, and a
name that is unknown is replaced by something harmless. Where things stand is decided here, so
they never pile up or leave the picture. Building is O(parts); a moment costs O(things).
"""
import math
import os
import random
import re

from mathutils import Matrix, Vector

import parts
from parts import *

WHITE, DARK, GREY = (244, 244, 240), (54, 56, 62), (150, 154, 164)
RED, GREEN, BLUE = (222, 66, 52), (52, 170, 96), (66, 134, 214)
YELLOW, ORANGE, BROWN, PINK = (255, 196, 40), (240, 138, 40), (146, 104, 66), (236, 134, 160)
SHINE = dict(rough=0.28, metal=1.0, glow=0.25)

THINGS = {}


def thing(build):
    """Registers a builder under its name. Each returns parts standing on z = 0, about 2 tall."""
    THINGS[build.__name__] = build
    return build


def disc(radius, thick, at, colour, **how):
    """A round plate facing the viewer."""
    o = tube(radius, thick, at, colour, sides=32, **how)
    o.rotation_euler.x = math.pi / 2
    return o


def flat(points, thick, colour, y=0.0, **how):
    """A shape drawn as (x, z) points, given a thickness."""
    n = len(points)
    verts = [(x, y - thick / 2, z) for x, z in points] + [(x, y + thick / 2, z) for x, z in points]
    faces = [tuple(range(n)), tuple(reversed(range(n, 2 * n)))]
    faces += [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)]
    return obj(verts, faces, colour, **how)


def wheels(xs, r=0.26, y=0.42):
    return [disc(r, 0.18, (x, side, r), DARK) for x in xs for side in (-y, y)]


# ---------- living ----------

@thing
def tree():
    leaves = [ball(random.uniform(0.42, 0.62), (random.uniform(-0.45, 0.45), random.uniform(-0.2, 0.2), 1.65 + random.uniform(-0.2, 0.45)),
                   random.choice([(76, 132, 62), (96, 150, 66), (62, 114, 58)])) for _ in range(8)]
    return [tube(0.16, 1.4, (0, 0, 0.7), BROWN)] + leaves


@thing
def plant():
    leaves = [ball(0.32, (math.cos(a) * 0.34, math.sin(a) * 0.2, 1.25 + 0.3 * math.sin(2 * a)), (86, 160, 76)) for a in
              [i * math.tau / 7 for i in range(7)]]
    return [tube(0.36, 0.75, (0, 0, 0.38), (196, 110, 70), top=0.5), tube(0.05, 0.7, (0, 0, 1.0), (76, 130, 60))] + leaves


@thing
def heart():
    points = []
    for i in range(48):
        a = math.tau * i / 48
        points.append((0.064 * 16 * math.sin(a) ** 3,
                       1.05 + 0.064 * (13 * math.cos(a) - 5 * math.cos(2 * a) - 2 * math.cos(3 * a) - math.cos(4 * a))))
    return [flat(points, 0.55, (230, 54, 80), bevel=0.12, rough=0.35, glow=0.12)]


@thing
def brain():
    lumps = [ball(random.uniform(0.3, 0.42), (math.cos(a) * 0.55, random.uniform(-0.2, 0.2), 1.1 + math.sin(a) * 0.36), PINK)
             for a in [i * math.tau / 11 for i in range(11)]]
    return lumps + [ball(0.6, (0, 0, 1.1), PINK), tube(0.12, 0.5, (0.1, 0, 0.42), (210, 120, 140))]


@thing
def apple():
    return [ball(0.7, (0, 0, 0.72), RED, rough=0.3), rod((0, 0, 1.3), (0.12, 0, 1.75), 0.05, BROWN),
            flat([(0.15, 1.58), (0.45, 1.8), (0.72, 1.66), (0.45, 1.5)], 0.08, GREEN)]


# ---------- places to live and work ----------

@thing
def house():
    roof = flat([(-1.15, 1.2), (1.15, 1.2), (0.0, 2.15)], 1.25, (186, 80, 52))
    return [box((1.8, 1.1, 1.2), (0, 0, 0.6), (236, 214, 168)), roof, box((0.42, 0.06, 0.72), (-0.35, -0.57, 0.36), BROWN),
            box((0.46, 0.06, 0.42), (0.45, -0.57, 0.7), (120, 170, 214), rough=0.15)]


def block(width, height, colour, rows, cols):
    parts = [box((width, 0.8, height), (0, 0, height / 2), colour)]
    for r in range(rows):
        for c in range(cols):
            parts.append(box((width / cols * 0.55, 0.05, height / rows * 0.5),
                             (-width / 2 + (c + 0.5) * width / cols, -0.42, (r + 0.5) * height / rows), (150, 208, 240), glow=0.15))
    return parts


@thing
def building():
    return block(1.4, 2.5, (150, 160, 182), 5, 3)


@thing
def shop():
    stripes = [box((0.34, 0.5, 0.1), (-0.85 + i * 0.34, -0.55, 1.28), RED if i % 2 else WHITE) for i in range(6)]
    return [box((2.0, 0.9, 1.6), (0, 0, 0.8), (240, 200, 120)), box((0.9, 0.06, 0.8), (-0.35, -0.47, 0.55), (150, 208, 240)),
            box((0.45, 0.06, 0.95), (0.55, -0.47, 0.48), BROWN)] + stripes


@thing
def factory():
    roofs = [flat([(-1.1 + i * 0.73, 1.1), (-0.37 + i * 0.73, 1.1), (-0.37 + i * 0.73, 1.55)], 0.85, GREY) for i in range(3)]
    smoke = [ball(0.2 + i * 0.07, (0.75 + i * 0.2, 0.1, 2.3 + i * 0.26), (214, 216, 222)) for i in range(3)]
    return [box((2.2, 0.9, 1.1), (0, 0, 0.55), (176, 118, 96)), tube(0.17, 1.2, (0.75, 0.15, 1.6), DARK)] + roofs + smoke


@thing
def bank():
    columns = [tube(0.11, 1.1, (-0.75 + i * 0.5, -0.4, 0.75), WHITE) for i in range(4)]
    return [box((2.1, 1.0, 0.2), (0, 0, 0.1), GREY), box((2.0, 0.9, 0.2), (0, 0, 1.4), WHITE),
            flat([(-1.1, 1.5), (1.1, 1.5), (0, 2.1)], 0.9, WHITE), disc(0.17, 0.06, (0, -0.47, 1.72), YELLOW, **SHINE)] + columns


@thing
def hospital():
    return block(1.8, 1.9, WHITE, 3, 4) + [box((0.2, 0.1, 0.62), (0, -0.45, 2.3), RED, glow=0.4),
                                          box((0.62, 0.1, 0.2), (0, -0.45, 2.3), RED, glow=0.4),
                                          box((0.9, 0.5, 0.8), (0, 0, 2.3), WHITE)]


# ---------- moving ----------

@thing
def car():
    return [box((2.1, 0.8, 0.5), (0, 0, 0.55), RED, bevel=0.2), box((1.1, 0.74, 0.46), (-0.1, 0, 1.0), RED, bevel=0.2),
            box((0.42, 0.78, 0.28), (-0.38, 0, 1.02), (170, 220, 245)), box((0.42, 0.78, 0.28), (0.16, 0, 1.02), (170, 220, 245))] \
        + wheels((-0.68, 0.68))


@thing
def motorbike():
    return [disc(0.42, 0.14, (-0.7, 0, 0.42), DARK), disc(0.42, 0.14, (0.7, 0, 0.42), DARK),
            disc(0.16, 0.18, (-0.7, 0, 0.42), GREY), disc(0.16, 0.18, (0.7, 0, 0.42), GREY),
            box((0.9, 0.34, 0.34), (-0.05, 0, 0.75), BLUE, bevel=0.14), box((0.65, 0.3, 0.14), (-0.4, 0, 0.98), DARK, bevel=0.06),
            rod((0.7, 0, 0.42), (0.42, 0, 1.25), 0.07, GREY), rod((0.42, -0.35, 1.25), (0.42, 0.35, 1.25), 0.045, DARK),
            ball(0.13, (0.56, 0, 1.05), YELLOW, glow=0.8)]


@thing
def truck():
    return [box((1.4, 0.82, 1.0), (-0.35, 0, 0.95), WHITE, bevel=0.06), box((0.65, 0.8, 0.75), (0.75, 0, 0.8), BLUE, bevel=0.14),
            box((0.36, 0.84, 0.3), (0.85, 0, 0.95), (170, 220, 245))] + wheels((-0.75, -0.05, 0.75))


@thing
def bus():
    windows = [box((0.32, 0.86, 0.38), (-0.78 + i * 0.44, 0, 1.12), (170, 220, 245)) for i in range(4)]
    return [box((2.3, 0.82, 1.2), (0, 0, 0.95), YELLOW, bevel=0.18)] + windows + wheels((-0.72, 0.72))


@thing
def plane():
    return [box((2.1, 0.42, 0.46), (0, 0, 1.2), WHITE, bevel=0.2), flat([(-0.35, 1.2), (0.35, 1.2), (-0.15, 0.55)], 1.7, BLUE),
            flat([(-1.05, 1.3), (-0.65, 1.3), (-1.1, 1.95)], 0.1, RED)] + \
           [ball(0.07, (-0.35 + i * 0.28, -0.22, 1.28), (120, 180, 230)) for i in range(4)]


@thing
def rocket():
    return [tube(0.36, 1.3, (0, 0, 1.05), WHITE), tube(0.36, 0.6, (0, 0, 2.0), RED, top=0.02), disc(0.17, 0.1, (0, -0.35, 1.3), BLUE),
            flat([(-0.36, 0.9), (-0.75, 0.25), (-0.36, 0.4)], 0.1, RED), flat([(0.36, 0.9), (0.75, 0.25), (0.36, 0.4)], 0.1, RED),
            tube(0.04, 0.5, (0, 0, 0.15), ORANGE, top=0.28, glow=1.5)]


@thing
def ship():
    return [flat([(-1.2, 0.8), (1.2, 0.8), (0.85, 0.2), (-0.85, 0.2)], 0.75, (40, 60, 100)),
            box((1.1, 0.6, 0.45), (-0.2, 0, 1.0), WHITE), tube(0.14, 0.6, (0.05, 0, 1.45), RED),
            box((2.6, 0.9, 0.18), (0, 0, 0.12), BLUE, rough=0.1)]


# ---------- rail and building works ----------

GLASS = (170, 220, 245)


@thing
def train():
    """An urban rail train of three cars: white body, blue band, dark windows, a rounded nose."""
    cars = []
    for i in range(3):
        x = -1.45 + i * 1.45
        cars += [box((1.4, 0.8, 0.95), (x, 0, 0.85), WHITE, bevel=0.14), box((1.4, 0.82, 0.14), (x, 0, 0.72), BLUE, bevel=0.03)]
        cars += [box((0.26, 0.84, 0.3), (x - 0.45 + j * 0.45, 0, 1.0), GLASS) for j in range(3)]
        cars += [box((1.3, 0.5, 0.08), (x, 0, 1.36), GREY, bevel=0.03)]
    cars += [box((0.3, 0.78, 0.7), (2.28, 0, 0.8), WHITE, bevel=0.22), box((0.12, 0.7, 0.3), (2.4, 0, 1.0), GLASS),
             ball(0.07, (2.45, -0.25, 0.6), YELLOW, glow=0.9), ball(0.07, (2.45, 0.25, 0.6), YELLOW, glow=0.9)]
    cars += [box((4.9, 0.55, 0.1), (0.4, 0, 0.3), DARK)]
    return cars


@thing
def station():
    """A platform with a canopy on posts, a yellow safety line and a name board."""
    posts = [tube(0.05, 1.5, (x, y, 0.85), GREY) for x in (-1.3, 0.0, 1.3) for y in (-0.5, 0.5)]
    return [box((3.4, 1.7, 0.3), (0, 0, 0.15), GREY, bevel=0.03), box((3.4, 0.1, 0.02), (0, -0.7, 0.31), YELLOW),
            box((3.6, 1.5, 0.1), (0, 0, 1.65), BLUE, bevel=0.04), box((1.1, 0.06, 0.34), (0, -0.55, 1.35), WHITE),
            box((0.5, 0.06, 0.18), (0, -0.58, 1.35), BLUE)] + posts + [box((0.9, 0.35, 0.06), (-0.9, 0.5, 0.5), BROWN)]


@thing
def tunnel():
    """A tunnel mouth in a bank of earth: a dark opening in an arch of concrete."""
    arch = []
    for i in range(9):
        a = math.pi * i / 8
        arch.append(box((0.3, 0.9, 0.3), (1.0 * math.cos(a), 0, 0.5 + 1.0 * math.sin(a)), (176, 176, 168), bevel=0.04))
    return [box((3.2, 1.0, 1.9), (0, 0.3, 0.95), (120, 96, 70), bevel=0.06), box((1.7, 0.2, 1.4), (0, -0.2, 0.75), (14, 14, 18)),
            box((0.12, 0.2, 0.02), (0, -0.3, 0.03), GREY)] + arch + [box((1.9, 0.3, 0.08), (0, -0.25, 0.04), GREY)]


@thing
def crane():
    """A tower crane: a lattice mast, a long jib with a counterweight, a cable and a hook."""
    mast = [rod((x, y, 0.0), (x * 0.8, y * 0.8, 2.6), 0.035, YELLOW) for x in (-0.2, 0.2) for y in (-0.2, 0.2)]
    mast += [rod((-0.2, 0, 0.5 * k), (0.2, 0, 0.5 * k + 0.4), 0.025, YELLOW) for k in range(5)]
    return mast + [box((0.7, 0.7, 0.1), (0, 0, 0.05), GREY), box((3.0, 0.14, 0.14), (0.7, 0, 2.7), YELLOW),
                   box((0.5, 0.3, 0.3), (-0.65, 0, 2.55), GREY), box((0.3, 0.3, 0.3), (0, 0, 2.85), ORANGE, bevel=0.05),
                   rod((1.5, 0, 2.65), (1.5, 0, 1.6), 0.02, DARK), box((0.2, 0.12, 0.12), (1.5, 0, 1.55), RED)]


@thing
def excavator():
    """A digger on tracks: cab, a bent arm and a bucket."""
    return [box((1.6, 0.9, 0.3), (0, 0, 0.2), DARK, bevel=0.12), box((1.0, 0.8, 0.5), (-0.1, 0, 0.6), YELLOW, bevel=0.08),
            box((0.5, 0.7, 0.5), (0.15, 0, 1.0), YELLOW, bevel=0.08), box((0.34, 0.72, 0.34), (0.2, 0, 1.02), GLASS),
            rod((0.4, 0, 0.8), (1.15, 0, 1.4), 0.1, YELLOW), rod((1.15, 0, 1.4), (1.55, 0, 0.7), 0.08, YELLOW),
            box((0.4, 0.5, 0.25), (1.6, 0, 0.55), GREY, bevel=0.05)]


# ---------- money and trade ----------

@thing
def coins():
    parts = []
    for x, count in ((-0.55, 4), (0.05, 8), (0.65, 6)):
        parts += [tube(0.3, 0.13, (x, 0, 0.08 + i * 0.15), YELLOW, **SHINE) for i in range(count)]
    return parts


@thing
def money():
    notes = [box((1.6, 0.85, 0.11), (random.uniform(-0.06, 0.06), 0, 0.1 + i * 0.13), (92, 164, 108)) for i in range(7)]
    return notes + [box((0.34, 0.9, 0.95), (0, 0, 0.5), (238, 224, 180))]


@thing
def wallet():
    return [box((1.7, 0.5, 1.2), (0, 0, 0.62), (138, 90, 56), bevel=0.16), box((1.72, 0.54, 0.34), (0, 0, 1.06), (112, 72, 46), bevel=0.12),
            box((0.5, 0.58, 0.36), (0.66, 0, 0.7), (112, 72, 46), bevel=0.1), disc(0.09, 0.08, (0.7, -0.31, 0.7), YELLOW, **SHINE),
            box((1.2, 0.1, 0.5), (-0.1, 0, 1.38), (92, 164, 108))]


@thing
def piggy_bank():
    body = ball(0.75, (0, 0, 0.95), PINK)
    body.scale = (0.95, 0.72, 0.72)
    legs = [tube(0.12, 0.4, (x, y, 0.2), PINK) for x in (-0.45, 0.4) for y in (-0.25, 0.25)]
    return [body, disc(0.24, 0.3, (0.0, -0.62, 0.92), (222, 110, 140)), ball(0.05, (-0.08, -0.79, 0.92), DARK),
            ball(0.05, (0.08, -0.79, 0.92), DARK), ball(0.08, (-0.3, -0.5, 1.28), DARK), ball(0.08, (0.3, -0.5, 1.28), DARK),
            flat([(-0.6, 1.4), (-0.25, 1.55), (-0.5, 1.9)], 0.15, PINK), flat([(0.6, 1.4), (0.25, 1.55), (0.5, 1.9)], 0.15, PINK),
            disc(0.24, 0.13, (0, 0, 1.85), YELLOW, **SHINE)] + legs


@thing
def parcel():
    return [box((1.4, 1.0, 1.1), (0, 0, 0.55), (200, 152, 100)), box((0.24, 1.03, 1.13), (0, 0, 0.56), (232, 206, 150)),
            box((0.45, 0.05, 0.3), (-0.4, -0.52, 0.7), WHITE)]


@thing
def shopping_bag():
    def one(x, colour, height):
        handle = [rod((x - 0.22, -0.2, height), (x - 0.12, -0.2, height + 0.35), 0.04, DARK),
                  rod((x - 0.12, -0.2, height + 0.35), (x + 0.12, -0.2, height + 0.35), 0.04, DARK),
                  rod((x + 0.12, -0.2, height + 0.35), (x + 0.22, -0.2, height), 0.04, DARK)]
        return [box((0.9, 0.45, height), (x, 0, height / 2), colour, bevel=0.05)] + handle

    return one(-0.4, PINK, 1.35) + one(0.55, BLUE, 1.0)


@thing
def cart():
    basket = flat([(-0.75, 1.45), (0.85, 1.45), (0.6, 0.65), (-0.55, 0.65)], 0.8, GREY, metal=0.6, rough=0.35)
    goods = [box((0.4, 0.4, 0.5), (-0.3, -0.1, 1.55), RED), box((0.4, 0.4, 0.65), (0.15, 0.05, 1.6), GREEN), ball(0.24, (0.55, -0.1, 1.55), ORANGE)]
    return [basket, rod((-0.75, 0, 1.45), (-1.15, 0, 1.75), 0.06, DARK), rod((-0.55, 0, 0.65), (-0.35, 0, 0.3), 0.05, DARK),
            box((1.0, 0.7, 0.08), (0.1, 0, 0.3), DARK)] + wheels((-0.3, 0.5), r=0.16, y=0.34) + goods


# ---------- signs and symbols ----------

@thing
def chart_up():
    bars = [box((0.38, 0.4, h), (-0.75 + i * 0.5, 0, h / 2), c, glow=0.15)
            for i, (h, c) in enumerate(((0.55, BLUE), (0.95, BLUE), (1.4, GREEN), (1.95, GREEN)))]
    return bars + [rod((-0.95, -0.3, 0.85), (0.75, -0.3, 2.25), 0.06, YELLOW, glow=0.6),
                   flat([(0.55, 2.32), (0.98, 2.45), (0.84, 2.02)], 0.1, YELLOW, y=-0.3, glow=0.6)]


@thing
def chart_down():
    bars = [box((0.38, 0.4, h), (-0.75 + i * 0.5, 0, h / 2), c, glow=0.15)
            for i, (h, c) in enumerate(((1.95, BLUE), (1.4, BLUE), (0.95, RED), (0.55, RED)))]
    return bars + [rod((-0.75, -0.3, 2.35), (0.8, -0.3, 1.05), 0.06, RED, glow=0.6),
                   flat([(0.62, 0.98), (1.02, 0.86), (0.92, 1.28)], 0.1, RED, y=-0.3, glow=0.6)]


def arrow(points, colour):
    return [flat(points, 0.4, colour, bevel=0.06, glow=0.35)]


@thing
def arrow_up():
    return arrow([(-0.35, 0.1), (0.35, 0.1), (0.35, 1.2), (0.8, 1.2), (0, 2.2), (-0.8, 1.2), (-0.35, 1.2)], GREEN)


@thing
def arrow_down():
    return arrow([(-0.35, 2.2), (0.35, 2.2), (0.35, 1.1), (0.8, 1.1), (0, 0.1), (-0.8, 1.1), (-0.35, 1.1)], RED)


@thing
def check():
    return [disc(0.95, 0.25, (0, 0, 1.05), GREEN, glow=0.15), rod((-0.45, -0.22, 1.05), (-0.12, -0.22, 0.7), 0.13, WHITE, glow=0.5),
            rod((-0.12, -0.22, 0.7), (0.5, -0.22, 1.45), 0.13, WHITE, glow=0.5)]


@thing
def cross():
    return [disc(0.95, 0.25, (0, 0, 1.05), RED, glow=0.15), rod((-0.42, -0.22, 0.65), (0.42, -0.22, 1.47), 0.13, WHITE, glow=0.5),
            rod((-0.42, -0.22, 1.47), (0.42, -0.22, 0.65), 0.13, WHITE, glow=0.5)]


@thing
def question():
    return [words("?", (0, 0, 1.15), 2.6, YELLOW, glow=0.6)]


@thing
def warning():
    return [flat([(-1.1, 0.1), (1.1, 0.1), (0, 2.1)], 0.3, YELLOW, bevel=0.08, glow=0.25),
            box((0.2, 0.1, 0.8), (0, -0.2, 1.05), DARK, bevel=0.06), ball(0.13, (0, -0.2, 0.42), DARK)]


@thing
def flag():
    return [tube(0.07, 2.3, (-0.6, 0, 1.15), DARK), flat([(-0.55, 2.25), (0.85, 1.9), (-0.55, 1.45)], 0.1, RED, glow=0.25),
            tube(0.35, 0.12, (-0.6, 0, 0.06), GREY)]


@thing
def trophy():
    handles = [rod((s * 0.55, 0, 1.75), (s * 0.95, 0, 1.55), 0.08, YELLOW, **SHINE) for s in (-1, 1)] + \
              [rod((s * 0.95, 0, 1.55), (s * 0.4, 0, 1.2), 0.08, YELLOW, **SHINE) for s in (-1, 1)]
    return [tube(0.35, 0.85, (0, 0, 1.55), YELLOW, top=0.65, **SHINE), tube(0.1, 0.55, (0, 0, 0.85), YELLOW, **SHINE),
            box((0.95, 0.6, 0.45), (0, 0, 0.32), BROWN)] + handles


# ---------- things at hand ----------

@thing
def phone():
    apps = [box((0.22, 0.04, 0.22), (-0.27 + c * 0.27, -0.12, 0.75 + r * 0.34), colour, glow=0.5)
            for r in range(3) for c, colour in enumerate((RED, GREEN, ORANGE))]
    return [box((1.1, 0.18, 2.1), (0, 0, 1.1), DARK, bevel=0.16), box((0.94, 0.06, 1.8), (0, -0.08, 1.1), (96, 170, 236), glow=0.35)] + apps


@thing
def laptop():
    return [box((1.9, 1.1, 0.12), (0, -0.2, 0.7), GREY, bevel=0.05), box((1.8, 0.1, 1.15), (0, 0.38, 1.35), DARK, bevel=0.05),
            box((1.62, 0.04, 0.96), (0, 0.31, 1.35), (96, 170, 236), glow=0.4), box((0.9, 0.5, 0.03), (0, -0.25, 0.77), DARK),
            box((2.3, 1.4, 0.12), (0, -0.1, 0.55), BROWN), box((0.14, 1.0, 0.5), (-0.95, 0, 0.25), BROWN),
            box((0.14, 1.0, 0.5), (0.95, 0, 0.25), BROWN)]


@thing
def book():
    return [flat([(-1.15, 1.55), (-0.05, 1.3), (-0.05, 0.35), (-1.15, 0.6)], 0.2, WHITE),
            flat([(1.15, 1.55), (0.05, 1.3), (0.05, 0.35), (1.15, 0.6)], 0.2, WHITE),
            flat([(-1.25, 1.55), (0, 1.25), (1.25, 1.55), (1.25, 0.5), (0, 0.2), (-1.25, 0.5)], 0.1, RED, y=0.16)] + \
           [box((0.75, 0.03, 0.05), (s * 0.6, -0.12, 0.75 + i * 0.2), GREY) for s in (-1, 1) for i in range(3)]


@thing
def bed():
    return [box((2.3, 1.2, 0.4), (0, 0, 0.45), BROWN), box((2.2, 1.15, 0.3), (0.02, 0, 0.78), WHITE, bevel=0.1),
            box((1.4, 1.18, 0.34), (0.42, 0, 0.82), BLUE, bevel=0.12), box((0.5, 0.8, 0.22), (-0.75, 0, 1.02), WHITE, bevel=0.1),
            box((0.14, 1.2, 1.35), (-1.2, 0, 0.68), BROWN)]


@thing
def chair():
    legs = [box((0.12, 0.12, 0.75), (x, y, 0.38), BROWN) for x in (-0.42, 0.42) for y in (-0.4, 0.4)]
    return [box((1.05, 1.0, 0.16), (0, 0, 0.82), ORANGE, bevel=0.06), box((1.05, 0.14, 1.1), (0, 0.45, 1.45), ORANGE, bevel=0.06)] + legs


@thing
def cup():
    steam = [ball(0.09 + i * 0.025, (0.12 * math.sin(i * 2), 0, 1.65 + i * 0.2), WHITE, glow=0.3) for i in range(3)]
    return [tube(0.5, 1.15, (0, 0, 0.7), WHITE, top=0.62), tube(0.55, 0.06, (0, 0, 1.3), (110, 70, 44)),
            rod((0.55, 0, 1.05), (0.95, 0, 0.9), 0.09, WHITE), rod((0.95, 0, 0.9), (0.52, 0, 0.45), 0.09, WHITE),
            tube(0.75, 0.1, (0, 0, 0.08), BLUE)] + steam


@thing
def bottle():
    return [tube(0.42, 1.35, (0, 0, 0.7), (110, 190, 230), rough=0.1), tube(0.42, 0.35, (0, 0, 1.55), (110, 190, 230), top=0.16, rough=0.1),
            tube(0.16, 0.25, (0, 0, 1.85), BLUE), tube(0.44, 0.5, (0, 0, 0.75), WHITE)]


@thing
def food():
    return [tube(1.1, 0.12, (0, 0, 0.45), WHITE), ball(0.45, (-0.3, 0, 0.7), (246, 240, 220)), ball(0.35, (0.4, -0.15, 0.7), (186, 110, 60)),
            ball(0.22, (0.15, 0.35, 0.72), GREEN), ball(0.2, (0.55, 0.3, 0.68), RED), tube(0.35, 0.4, (0, 0, 0.2), GREY)]


@thing
def cigarette():
    return [rod((-0.9, 0, 0.75), (0.5, 0, 1.15), 0.14, WHITE), rod((0.5, 0, 1.15), (0.95, 0, 1.28), 0.145, (214, 150, 80)),
            ball(0.15, (-0.95, 0, 0.73), ORANGE, glow=1.2)] + [ball(0.14 + i * 0.05, (-1.0 + 0.12 * i, 0, 1.1 + i * 0.3), GREY) for i in range(4)]


@thing
def medicine():
    pill = [rod((-0.75, -0.4, 0.35), (-0.3, -0.4, 0.6), 0.17, RED), rod((-0.3, -0.4, 0.6), (0.15, -0.4, 0.85), 0.17, WHITE)]
    return [tube(0.5, 1.3, (0.45, 0.2, 0.65), WHITE), tube(0.35, 0.3, (0.45, 0.2, 1.45), BLUE), box((0.14, 0.06, 0.5), (0.45, -0.32, 0.7), GREEN),
            box((0.5, 0.06, 0.14), (0.45, -0.32, 0.7), GREEN)] + pill


# ---------- ideas ----------

@thing
def clock():
    ticks = [ball(0.055, (0.74 * math.sin(i * math.tau / 12), -0.2, 1.15 + 0.74 * math.cos(i * math.tau / 12)), DARK) for i in range(12)]
    return [disc(1.0, 0.25, (0, 0, 1.15), RED), disc(0.86, 0.1, (0, -0.12, 1.15), WHITE), rod((0, -0.22, 1.15), (0, -0.22, 1.78), 0.06, DARK),
            rod((0, -0.22, 1.15), (0.42, -0.22, 0.95), 0.07, DARK), ball(0.1, (0, -0.24, 1.15), RED)] + ticks


@thing
def calendar():
    days = [box((0.22, 0.04, 0.2), (-0.6 + c * 0.3, -0.14, 0.4 + r * 0.3), RED if (r, c) == (0, 4) else (190, 196, 208)) for r in range(4) for c in range(5)]
    return [box((1.75, 0.22, 1.8), (0, 0, 1.0), WHITE), box((1.78, 0.28, 0.45), (0, 0, 1.75), RED),
            tube(0.07, 0.4, (-0.5, 0, 2.0), DARK), tube(0.07, 0.4, (0.5, 0, 2.0), DARK)] + days


@thing
def lightbulb():
    rays = [rod((0.85 * math.cos(a), 0, 1.4 + 0.85 * math.sin(a)), (1.2 * math.cos(a), 0, 1.4 + 1.2 * math.sin(a)), 0.05, YELLOW, glow=1.0)
            for a in [math.radians(d) for d in (0, 45, 90, 135, 180)]]
    return [ball(0.65, (0, 0, 1.4), (255, 232, 130), glow=1.1), tube(0.3, 0.4, (0, 0, 0.68), GREY, metal=0.8, rough=0.3),
            tube(0.2, 0.2, (0, 0, 0.4), DARK)] + rays


@thing
def lock():
    return [box((1.5, 0.55, 1.15), (0, 0, 0.65), YELLOW, bevel=0.12, **SHINE), rod((-0.45, 0, 1.2), (-0.45, 0, 1.75), 0.13, GREY),
            rod((0.45, 0, 1.2), (0.45, 0, 1.75), 0.13, GREY), rod((-0.5, 0, 1.75), (0.5, 0, 1.75), 0.13, GREY),
            disc(0.16, 0.08, (0, -0.3, 0.75), DARK), box((0.1, 0.06, 0.3), (0, -0.3, 0.55), DARK)]


@thing
def shield():
    return [flat([(-0.95, 1.95), (0, 2.2), (0.95, 1.95), (0.8, 0.9), (0, 0.15), (-0.8, 0.9)], 0.3, BLUE, bevel=0.08, glow=0.15),
            rod((-0.42, -0.2, 1.25), (-0.1, -0.2, 0.92), 0.12, WHITE, glow=0.5), rod((-0.1, -0.2, 0.92), (0.48, -0.2, 1.62), 0.12, WHITE, glow=0.5)]


@thing
def gear():
    teeth = [box((0.34, 0.3, 0.34), (0.88 * math.cos(a), 0, 1.15 + 0.88 * math.sin(a)), GREY, metal=0.8, rough=0.35)
             for a in [i * math.tau / 10 for i in range(10)]]
    return [disc(0.82, 0.3, (0, 0, 1.15), GREY, metal=0.8, rough=0.35), disc(0.3, 0.34, (0, 0, 1.15), DARK)] + teeth


@thing
def magnifier():
    ring = [ball(0.14, (-0.2 + 0.68 * math.cos(a), 0, 1.45 + 0.68 * math.sin(a)), DARK) for a in [i * math.tau / 36 for i in range(36)]]
    return [disc(0.62, 0.1, (-0.2, 0.02, 1.45), (180, 226, 250), rough=0.05, glow=0.2), rod((0.3, 0, 0.95), (0.95, 0, 0.25), 0.15, BROWN)] + ring


@thing
def globe():
    land = [ball(0.28, (0.62 * math.cos(a), -0.55 * abs(math.sin(a * 1.7)) - 0.12, 1.15 + 0.45 * math.sin(a)), GREEN) for a in (0.4, 2.2, 3.3, 4.9)]
    return [ball(0.85, (0, 0, 1.15), BLUE, rough=0.35), tube(0.08, 0.35, (0, 0, 0.18), GREY), tube(0.5, 0.1, (0, 0, 0.05), GREY)] + land


@thing
def fire():
    return [tube(0.6, 1.6, (0, 0, 1.0), (240, 92, 34), top=0.02, glow=1.0), tube(0.36, 1.0, (0.05, -0.35, 0.7), YELLOW, top=0.02, glow=1.5),
            rod((-0.7, 0, 0.15), (0.7, 0, 0.3), 0.14, BROWN), rod((-0.7, 0, 0.3), (0.7, 0, 0.15), 0.14, BROWN)]


@thing
def water_drop():
    return [ball(0.62, (0, 0, 0.75), (80, 160, 236), rough=0.08, glow=0.15), tube(0.54, 0.95, (0, 0, 1.5), (80, 160, 236), top=0.01, rough=0.08, glow=0.15)]


@thing
def rain():
    puffs = [ball(r, (x, 0, z), (170, 178, 194)) for x, z, r in ((0, 1.9, 0.6), (-0.65, 1.7, 0.42), (0.65, 1.7, 0.45))]
    return puffs + [rod((x, 0, z), (x - 0.12, 0, z - 0.28), 0.05, (80, 160, 236), glow=0.4)
                    for x, z in ((-0.7, 1.2), (-0.2, 0.9), (0.3, 1.25), (0.75, 0.85), (-0.45, 0.55), (0.15, 0.45))]


@thing
def sun():
    rays = [rod((0.8 * math.cos(a), 0, 1.5 + 0.8 * math.sin(a)), (1.15 * math.cos(a), 0, 1.5 + 1.15 * math.sin(a)), 0.07, ORANGE, glow=0.8)
            for a in [i * math.tau / 10 for i in range(10)]]
    return [ball(0.65, (0, 0, 1.5), YELLOW, glow=0.9)] + rays


@thing
def rock():
    return [ball(r, (x, y, z), c) for x, y, z, r, c in ((0, 0, 0.65, 0.8, (140, 136, 132)), (-0.7, -0.2, 0.35, 0.45, (122, 118, 116)),
                                                        (0.7, -0.1, 0.4, 0.5, (158, 154, 148)))]


@thing
def gold():
    return [box((0.75, 0.45, 0.28), ((i - (n - 1) / 2) * 0.82, 0, 0.16 + level * 0.3), YELLOW, bevel=0.08, **SHINE)
            for level, n in enumerate((3, 2, 1)) for i in range(n)]


# ---------- where it happens ----------

def far_wall(colour, floor, y=7.0):
    box((30, 0.3, 24), (0, y, 9), colour, bevel=0)
    box((30, 18, 0.2), (0, -2, -0.11), floor, bevel=0)


def park():
    terrain(0.0, lambda x, y: max(0.0, (y - 7) / 6) * (1.7 + math.sin(x * 0.4) * 0.8), (126, 164, 80))
    for x, y, s in ((-3.4, 7, 1.2), (3.2, 8, 1.4), (-1.2, 11, 1.1), (2.0, 12, 1.0), (-4.5, 3, 1.0), (4.4, 3.5, 0.9)):
        tree_at = (x, y, max(0.0, (y - 7) / 6) * (1.7 + math.sin(x * 0.4) * 0.8))
        parts.tree(tree_at, s)


def city():
    box((34, 30, 0.2), (0, 8, -0.11), (132, 136, 146), bevel=0)
    for i, (x, h) in enumerate(((-6, 5), (-4, 7.5), (-2.1, 4.2), (-0.2, 6.2), (1.8, 8.2), (3.9, 5), (5.8, 6.8))):
        for part in block(1.7, h, [(140, 154, 184), (186, 160, 140), (120, 142, 160)][i % 3], int(h * 1.4), 3):
            part.location.x += x
            part.location.y += 11 + (i % 2)


def room():
    far_wall((226, 208, 180), (176, 128, 86))
    box((2.6, 0.1, 2.2), (-2.6, 6.75, 4.2), (150, 208, 240), glow=0.35)
    box((0.12, 0.14, 2.2), (-2.6, 6.7, 4.2), WHITE)
    box((2.6, 0.14, 0.12), (-2.6, 6.7, 4.2), WHITE)
    box((1.8, 0.1, 1.3), (2.4, 6.75, 4.4), (120, 150, 190))
    box((30, 0.1, 0.22), (0, 6.8, 0.2), WHITE)


def office():
    far_wall((190, 206, 222), (110, 116, 134))
    for x in (-3.0, 0.0, 3.0):
        box((2.4, 0.1, 2.8), (x, 6.75, 4.3), (150, 208, 240), glow=0.3)
        box((0.1, 0.14, 2.8), (x, 6.7, 4.3), DARK)


def night():
    far_wall((24, 32, 66), (46, 54, 84))
    for _ in range(60):
        ball(random.uniform(0.02, 0.06), (random.uniform(-6, 6), 6.7, random.uniform(1.5, 9)), WHITE, glow=1.5)
    disc(0.65, 0.1, (-2.3, 6.7, 5.6), (240, 236, 200), glow=0.9)


def desert():
    terrain(0.0, lambda x, y: max(0.0, (y - 6) / 7) * (1.4 + math.sin(x * 0.3 + y * 0.2)), (222, 184, 122))
    for x, y in ((-3.4, 6), (3.6, 8)):
        tube(0.28, 2.4, (x, y, 1.2), (76, 140, 80))
        rod((x, y, 1.2), (x + 0.8, y, 1.5), 0.16, (76, 140, 80))
        rod((x + 0.8, y, 1.45), (x + 0.8, y, 2.3), 0.16, (76, 140, 80))


def studio():
    far_wall((70, 84, 130), (96, 110, 156))
    for i in range(-5, 6):
        box((0.05, 0.05, 20), (i * 1.2, 6.8, 8), (92, 108, 158), bevel=0)


def sea():
    terrain(0.0, lambda x, y: 0.16 * math.sin(x * 0.9 + y * 0.7), (44, 108, 170))
    for x, y, r in ((-6.0, 17.0, 1.6), (5.5, 20.0, 2.2)):
        tube(r, 1.2, (x, y, 0.4), (96, 120, 84), top=0.3)


def beach():
    terrain(0.0, lambda x, y: max(0.0, 0.5 - (y + 9) * 0.03) + 0.05 * math.sin(x * 0.5), (236, 214, 160))
    box((34, 17, 0.1), (0, 17.5, 0.08), (56, 134, 190), bevel=0)
    for x, y in ((-3.6, 5.0), (3.8, 6.5)):
        rod((x, y, 0.0), (x + 0.3, y, 2.6), 0.14, BROWN)
        for dx in (-0.9, 0.0, 0.9):
            rod((x + 0.3, y, 2.6), (x + 0.3 + dx, y, 2.2), 0.1, (60, 150, 84))


def forest():
    terrain(0.0, lambda x, y: 0.15 * math.sin(x * 0.4 + y * 0.3), (84, 140, 76))
    random.seed(11)
    for _ in range(22):
        x, y = random.uniform(-7.5, 7.5), random.uniform(4.0, 20.0)
        if abs(x) > 1.4 or y > 8:
            parts.tree((x, y, 0.0), random.uniform(0.9, 1.5))


def mountain():
    terrain(0.0, lambda x, y: max(0.0, (y - 6) / 8) * 0.6, (110, 142, 96))
    for x, y, h in ((-5.5, 15.0, 7.0), (0.5, 19.0, 9.5), (6.0, 16.0, 6.5)):
        tube(h * 0.55, h, (x, y, h / 2), (120, 118, 124), top=0.02)
        tube(h * 0.22, h * 0.34, (x, y, h * 0.83), WHITE, top=0.02)


def snow():
    terrain(0.0, lambda x, y: 0.2 * math.sin(x * 0.35) + max(0.0, (y - 8) / 10) * 0.8, (236, 241, 247))
    for x, y in ((-4.2, 8.0), (3.4, 10.0), (-1.4, 13.0), (5.2, 6.0), (1.6, 16.0)):
        tube(0.12, 0.8, (x, y, 0.4), BROWN)
        tube(0.75, 2.0, (x, y, 1.8), (40, 98, 64), top=0.02)
        tube(0.5, 0.6, (x, y, 2.4), WHITE, top=0.02)


def space():
    far_wall((8, 10, 28), (14, 18, 40))
    random.seed(5)
    for _ in range(90):
        ball(random.uniform(0.02, 0.07), (random.uniform(-9, 9), 6.7, random.uniform(0.8, 10)), WHITE, glow=1.6)
    ball(2.3, (3.2, 6.4, 6.0), (196, 118, 84), rough=0.9)
    disc(3.4, 0.05, (3.2, 6.3, 6.0), (222, 190, 150))


def river():
    """Grass with a band of water across the middle, where the things stand."""
    terrain(0.0, lambda x, y: 0.1 * math.sin(x * 0.4 + y * 0.3), (84, 140, 76))
    box((40, 4.6, 0.3), (0, 0.0, 0.0), (52, 112, 170), bevel=0, rough=0.1, glow=0.08)
    random.seed(5)
    for x in (-6.5, -4.2, 4.4, 6.6):
        parts.tree((x, random.uniform(5.0, 9.0), 0.0), random.uniform(0.9, 1.3))


def underwater():
    far_wall((22, 96, 132), (214, 190, 140))
    random.seed(8)
    for _ in range(26):
        ball(random.uniform(0.05, 0.16), (random.uniform(-7, 7), random.uniform(3, 6.6), random.uniform(0.6, 9)), (190, 232, 244), glow=0.3)
    for x in (-5.0, -3.2, 3.6, 5.4):
        for i in range(3):
            rod((x + i * 0.25, 5.5, 0.0), (x + i * 0.25 + 0.2 * math.sin(i), 5.5, 1.6 + i * 0.4), 0.07, (46, 150, 90))


PLACES = {"park": park, "city": city, "room": room, "office": office, "night": night, "desert": desert, "studio": studio,
          "sea": sea, "beach": beach, "forest": forest, "mountain": mountain, "snow": snow, "space": space, "underwater": underwater, "river": river}
VEHICLES = {"car", "motorbike", "truck", "bus", "plane", "ship"}
ACTIONS = ["still", "walk_in", "walk_out", "appear", "grow", "shrink", "fall", "rise", "shake", "spin", "bounce", "sink", "hop_across"]

# Where the first, second, ... thing stands (x, y, height, size), by how many there are. The
# third kind of spot hovers above, where nothing can hide it.
SPOTS = {
    1: [(0.0, 0.0, 0.0, 1.45)],
    2: [(-1.2, 0.0, 0.0, 0.98), (1.2, 0.0, 0.0, 0.98)],
    3: [(0.0, -0.8, 0.0, 1.05), (-1.3, 1.0, 2.45, 0.66), (1.3, 1.0, 2.45, 0.66)],
}


def acting(action, k, t):
    """(offset, size, turn, lean) of a thing doing `action`, k in 0..1 of the way through it."""
    off, size, turn, lean = Vector((0, 0, 0)), 1.0, 0.0, 0.0
    if action == "walk_in":
        off.x = -5.5 * (1 - ease(k))
    elif action == "walk_out":
        off.x = 5.5 * ease(k)
    elif action == "appear":
        size = pop(k)
    elif action == "grow":
        size = 0.45 + 0.85 * ease(k)
    elif action == "shrink":
        size = 1.2 - 0.8 * ease(k)
    elif action == "fall":
        off.z = 7 * (1 - min(k * 1.6, 1.0) ** 2) + (0.35 * abs(math.sin((k - 0.625) * 16)) * (1 - k) if k > 0.625 else 0)
    elif action == "rise":
        off.z = 0.8 * ease(k)
    elif action == "shake":
        off.x, lean = 0.1 * math.sin(t * 32) * ease(k * 3), 0.07 * math.sin(t * 27)
    elif action == "spin":
        turn = math.tau * t / 5.0  # a steady turntable: a turn every five seconds, whatever the scene's length
    elif action == "bounce":
        off.z = 0.7 * abs(math.sin(t * 5))
    elif action == "hop_across":
        # Hops from one side of the picture to the other, landing on whatever is in between.
        off.x, off.z = -3.4 + 6.8 * ease(min(k, 1.0)), 0.45 + 0.3 * abs(math.sin(k * math.pi * 5))
    elif action == "sink":
        off.z, lean = -2.6 * ease(k), 0.28 * ease(k)  # goes down tilting, below the water
    return off, size, turn, lean


def make_weather(kinds):
    """Water and weather for a scene: returns a function of (t, d) that moves them, and the height
    things float at. `flood` is water rising; `rain` falls; `storm` and `night` dim the sky."""
    streaks = []
    water = None
    flooded = "flooded" in kinds  # the water came in an earlier scene and is already high
    if "flood" in kinds or flooded:
        water = box((90, 70, 2.0), (0, 8, -1.0), (52, 112, 170), bevel=0, rough=0.1, glow=0.08)
    if "rain" in kinds or "storm" in kinds:
        rng = random.Random(7)
        streaks = [(tube(0.014, 0.75, (rng.uniform(-6, 6), rng.uniform(-4, 12), 5.0), (196, 214, 238), glow=0.25), rng.random() * 8.0)
                   for _ in range(90)]

    def level(t, d):
        if not water:
            return 0.0
        return 1.54 if flooded else 0.04 + 1.5 * ease(t / d)

    def move(t, d):
        if "night" in kinds:
            parts.sky_tone(0.20, 0.55, (0.66, 0.76, 1.0))
        elif "storm" in kinds:
            parts.sky_tone(0.24, 1.0, (0.78, 0.84, 0.98))
        elif "rain" in kinds:
            parts.sky_tone(0.45, 1.8, (0.9, 0.93, 1.0))
        if water:
            water.location.z = -1.0 + level(t, d) + (0.03 * math.sin(t * 2.2) if flooded else 0.0)
        for streak, phase in streaks:
            streak.location.z = 8.5 - (t * 9.0 + phase) % 8.5
            streak.rotation_euler.y = 0.12

    return move, level


def crowd_spots(x, size, count):
    """Where each of `count` copies of a thing stands round its spot: (x, y, size)."""
    n = max(1, min(int(count or 1), 5))
    if n == 1:
        return [(x, 0.0, size)]
    gap = 0.46 * size
    return [(x + (i - (n - 1) / 2) * gap, (0.35 if i % 2 else -0.15), size * 0.8) for i in range(n)]


def person_at(x, y, size, action, begin, rise=None):
    man = Man((0.0, 0.0, 0.0), hat=None)
    man.root.location, man.root.scale = (x, y, 0.0), (size * 1.2,) * 3

    def move(t, d):
        late = t - begin * d
        arms, breathe = (0.0, 0.0), math.sin(t * 3)
        if action in ("walk_in", "walk_out"):
            ends = ((x - 4.5, y, 0), (x, y, 0)) if action == "walk_in" else ((x, y, 0), (x + 4.5, y, 0))
            man.walk(ends, t, speed=max(1.6, 4.5 / (d * 0.75)), t0=begin * d)
            return
        off, grown, turn, lean = acting(action, late / (d * 0.55), t)
        man.root.location = Vector((x, y, 0.012 * breathe + (rise(t, d) if rise else 0.0))) + off
        man.root.scale = (size * 1.2 * max(grown, 0.001),) * 3
        man.root.rotation_euler = (0, lean, turn)
        if action == "shake":
            arms = (2.5, 2.5)  # both hands to the head
        elif action in ("bounce", "rise"):
            arms = (2.8, 2.8)
        else:
            arms = (0.12 * math.sin(t * 2.4), 0.5 + 0.35 * math.sin(t * 4))  # talking
        man.pose(0.0, 0.0, arms[0], arms[1], breathe)

    return move


MESH_LONGEST = 1.3  # metres: the longest side of a mesh whose real size nobody told
MESH_LEAST, MESH_MOST = 0.5, 3.0  # what the camera of a scene can frame, in metres


def drawn_length(size_cm):
    """The longest side, in scene metres, of a thing that is `size_cm` long in real life. The
    scene is a stage for people 1.8 m tall, so what is real-size small or modest stays true to
    scale and what is huge (an ark, a mountain) is squeezed until the camera can see it whole."""
    if not size_cm:
        return MESH_LONGEST
    real = size_cm / 100.0
    squeezed = real if real <= 1.5 else 1.5 + 0.9 * math.log(real / 1.5)
    return max(MESH_LEAST, min(MESH_MOST, squeezed))


def meshed(file, size_cm=0):
    """A mesh made from a picture (a PLY kept by the studio), stood upright on the ground and
    scaled to a common size. Anything unreadable gives None and the thing is drawn another way."""
    path = os.path.join(os.environ.get("SANGGAR_ASSETS", ""), file or "")
    if not re.fullmatch(r"c_[a-z0-9_]{1,21}\.ply", file or ""):
        return None
    if not os.path.isfile(path):
        return None
    try:
        before = set(bpy.data.objects)
        bpy.ops.wm.ply_import(filepath=path)
        made = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
        if not made:
            return None
        o = made[0]
        for c in list(o.users_collection):
            c.objects.unlink(o)
        mesh = o.data
        # The camera looks along y. A long thing seen end-on shows nothing of itself, so one whose
        # length runs along y is turned broadside.
        wide = [v.co.x for v in mesh.vertices]
        deep = [v.co.y for v in mesh.vertices]
        if max(deep) - min(deep) > 1.25 * (max(wide) - min(wide)):
            mesh.transform(Matrix.Rotation(math.pi / 2, 4, "Z"))
        xs = [v.co.x for v in mesh.vertices]
        ys = [v.co.y for v in mesh.vertices]
        zs = [v.co.z for v in mesh.vertices]
        longest = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs)) or 1.0
        k = drawn_length(size_cm) / longest
        mesh.transform(Matrix.Translation(Vector((-(max(xs) + min(xs)) / 2, -(max(ys) + min(ys)) / 2, -min(zs)))))
        mesh.transform(Matrix.Scale(k, 4))
        for poly in mesh.polygons:
            poly.use_smooth = True
        m = bpy.data.materials.new("mesh")
        m.use_nodes = True
        node = m.node_tree.nodes["Principled BSDF"]
        has_material = False
        albedo = path[:-4] + ".albedo.png"
        normal = path[:-4] + ".normal.png"
        material = path[:-4] + ".material.png"
        if mesh.uv_layers and os.path.isfile(albedo):
            # A scan: colour and surface detail were baked into pictures kept beside the mesh.
            colour = m.node_tree.nodes.new("ShaderNodeTexImage")
            colour.image = bpy.data.images.load(albedo)
            m.node_tree.links.new(colour.outputs["Color"], node.inputs["Base Color"])
            if os.path.isfile(normal):
                detail = m.node_tree.nodes.new("ShaderNodeTexImage")
                detail.image = bpy.data.images.load(normal)
                detail.image.colorspace_settings.name = "Non-Color"
                bump = m.node_tree.nodes.new("ShaderNodeNormalMap")
                m.node_tree.links.new(detail.outputs["Color"], bump.inputs["Color"])
                m.node_tree.links.new(bump.outputs["Normal"], node.inputs["Normal"])
            if os.path.isfile(material):
                # Roughness in green and metal in blue, the way glTF packs them.
                pack = m.node_tree.nodes.new("ShaderNodeTexImage")
                pack.image = bpy.data.images.load(material)
                pack.image.colorspace_settings.name = "Non-Color"
                split = m.node_tree.nodes.new("ShaderNodeSeparateColor")
                m.node_tree.links.new(pack.outputs["Color"], split.inputs["Color"])
                m.node_tree.links.new(split.outputs["Green"], node.inputs["Roughness"])
                m.node_tree.links.new(split.outputs["Blue"], node.inputs["Metallic"])
                has_material = True
        elif mesh.color_attributes:
            look = m.node_tree.nodes.new("ShaderNodeVertexColor")
            look.layer_name = mesh.color_attributes[0].name
            m.node_tree.links.new(look.outputs[0], node.inputs["Base Color"])
        if not has_material:
            node.inputs["Roughness"].default_value = 0.75
        mesh.materials.append(m)
        return link(o)
    except Exception:
        return None


def built(recipe):
    """Parts for a thing the agent described as data: shapes, centimetres and colours. Each part is
    bounded by the studio before it gets here; one that is still wrong is left out."""
    if recipe.get("mesh"):
        one = meshed(recipe["mesh"], int(recipe.get("size_cm") or 0))
        if one is not None:
            return [one]
    made = []
    for p in recipe.get("parts", [])[:24]:
        try:
            wide, deep, high = (max(float(v), 1.0) / 100 for v in p["size"])
            at = tuple(float(v) / 100 for v in p["at"])
            colour = tuple(max(0, min(255, int(c))) for c in p["colour"])
            shape = p["shape"]
            look = dict(rough=max(5, min(100, int(p.get("rough", 70)))) / 100, metal=max(0, min(100, int(p.get("metal", 0)))) / 100)
            soft = max(0, min(30, int(p.get("round", 0)))) / 100  # millimetres of rounding on every edge
            profile = [(float(a) / 100, float(b) / 100) for a, b in p.get("profile", [])[:20]]
            if shape == "box":
                o = box((wide, deep, high), at, colour, bevel=soft or 0.02, **look)
            elif shape == "cylinder":
                o = tube(wide / 2, high, at, colour, sides=28, smooth=True, **look)
            elif shape == "cone":
                o = tube(wide / 2, high, at, colour, top=0.01, sides=28, smooth=True, **look)
            elif shape == "ball":
                o = ball(wide / 2, at, colour, **look)
            elif shape == "lathe" and len(profile) >= 2:
                # A turned shape: (radius, height) points spun round the upright axis.
                sides = 28
                verts = [(r * math.cos(math.tau * i / sides), r * math.sin(math.tau * i / sides), h) for r, h in profile for i in range(sides)]
                faces = [(k * sides + i, k * sides + (i + 1) % sides, (k + 1) * sides + (i + 1) % sides, (k + 1) * sides + i)
                         for k in range(len(profile) - 1) for i in range(sides)]
                o = obj(verts, faces, colour, smooth=True, **look)
                o.location = at
            elif shape == "extrude" and len(profile) >= 3:
                # A flat outline of (sideways, height) points, as thick as the depth.
                o = flat(profile, deep, colour, bevel=soft, **look)
                o.location = at
            else:
                continue
            o.rotation_euler.y = math.radians(max(-90.0, min(90.0, float(p.get("tilt", 0)))))
            made.append(o)
        except (KeyError, TypeError, ValueError):
            continue
    return made or [ball(0.5, (0, 0, 0.5), GREY)]


def thing_at(name, x, y, z, size, action, begin, order, custom=None, rise=None):
    root = group(THINGS[name]() if name in THINGS else built((custom or {}).get(name, {})), (0.0, 0.0, 0.0))

    def move(t, d):
        k = (t - begin * d) / (d * (0.35 if action in ("appear", "fall") else 0.6))
        off, grown, turn, lean = acting(action, k, t)
        float_ = 0.05 * math.sin(t * 2.6 + order * 2)
        root.location = Vector((x, y, z + float_ + 0.05 + (rise(t, d) if rise else 0.0))) + off
        root.scale = (size * max(grown, 0.001),) * 3
        root.rotation_euler = (0, lean, turn + 0.16 * math.sin(t * 1.4 + order))

    return move


def floor_of(image):
    """The average colour (0-255) of the picture's lowest tenth, which is its floor.
    O(p) for p pixels; grey if the picture cannot be read."""
    try:
        w, h = image.size
        rows = max(h // 10, 1)
        data = list(image.pixels[: w * rows * 4])
        n = w * rows
        mean = [sum(data[c::4]) / n for c in range(3)]
        # Pixels are linear; the material wants display colours.
        return tuple(int(255 * min(1.0, v) ** (1 / 2.2)) for v in mean)
    except Exception:
        return (168, 170, 174)


INDOORS = ("studio", "room", "office")
HERO_LENGTH = 3.3  # metres: how long a lone product is drawn at least, so it fills the picture (a portrait frame is narrow)


def hero_boost(thing, custom):
    """How much larger a lone made thing (a shoe, a cup) is drawn so that it is the picture
    and not a speck: 1 for what already fills it. O(1)."""
    made = custom.get(thing) or {}
    if not made.get("mesh"):
        return 1.0
    length = drawn_length(made.get("size_cm")) * SPOTS[1][0][3]
    return max(1.0, min(4.0, HERO_LENGTH / length))


def backdrop(path, y=6.5, wide=15.0):
    """A painted picture standing behind the things, lit by itself so it keeps its colours.
    O(1) in the picture; a missing or unreadable file leaves the built place as it was."""
    if not os.path.isfile(path):
        return
    try:
        image = bpy.data.images.load(path)
    except RuntimeError:
        return
    m = bpy.data.materials.new("backdrop")
    m.use_nodes = True
    nodes, links = m.node_tree.nodes, m.node_tree.links
    nodes.clear()
    tex, glow, out = nodes.new("ShaderNodeTexImage"), nodes.new("ShaderNodeEmission"), nodes.new("ShaderNodeOutputMaterial")
    tex.image = image
    tex.extension = "EXTEND"
    glow.inputs["Strength"].default_value = 0.9
    links.new(tex.outputs["Color"], glow.inputs["Color"])
    links.new(glow.outputs["Emission"], out.inputs["Surface"])
    mesh = bpy.data.meshes.new("backdrop")
    h = wide
    mesh.from_pydata([(-wide / 2, y, 0), (wide / 2, y, 0), (wide / 2, y, h), (-wide / 2, y, h)], [], [(0, 1, 2, 3)])
    layer = mesh.uv_layers.new()
    for loop, uv in zip(mesh.loops, ((0, 0), (1, 0), (1, 1), (0, 1))):
        layer.data[loop.index].uv = uv
    mesh.materials.append(m)
    link(bpy.data.objects.new("backdrop", mesh))
    # The picture's own floor ends where the plane does, so the stage floor takes its colour.
    box((40, 24, 0.2), (0, 6.0, -0.09), floor_of(image), bevel=0, rough=0.35)


def compose(spec):
    """Builds the scene `spec` names; returns how it moves and how it is looked at."""
    PLACES.get(spec.get("place"), park)()
    # A painted view replaces only a room: parks and rivers keep their trees and water.
    if spec.get("backdrop") and spec.get("place") in INDOORS:
        backdrop(spec["backdrop"])
    custom = spec.get("custom") or {}
    listed = [t for t in spec.get("things", []) if t.get("thing") == "person" or t.get("thing") in THINGS or t.get("thing") in custom][:3]
    listed = listed or [{"thing": "question", "action": "appear"}]
    # People stand on the ground, so they take the first spots.
    listed.sort(key=lambda t: t["thing"] != "person")
    moves = []
    weather_move, rise = make_weather(spec.get("weather") or [])
    moves.append(weather_move)
    for order, (one, (x, y, z, size)) in enumerate(zip(listed, SPOTS[len(listed)])):
        if len(listed) == 1 and one["thing"] != "person":
            size *= hero_boost(one["thing"], custom)
        action = one.get("action") if one.get("action") in ACTIONS else "appear"
        # Only people and vehicles travel; anything else would just leave the picture.
        if action in ("walk_in", "walk_out") and one["thing"] != "person" and one["thing"] not in VEHICLES:
            action = "appear"
        # Someone who merely appears in the opening spot walks to it instead.
        if one["thing"] == "person" and action == "appear":
            action = "walk_in"
        begin = 0.0 if order == 0 else 0.12 * order
        for cx, cy, csize in crowd_spots(x, size, one.get("count")):
            if one["thing"] == "person":
                moves.append(person_at(cx, y + cy, csize, action, begin, rise))
            else:
                moves.append(thing_at(one["thing"], cx, y + cy, z, csize, action, begin, order, custom, rise))

    def move(t, d):
        for act in moves:
            act(t, d)

    seed = random.random()
    swing = math.radians(-9 if seed < 0.5 else 9)

    def look(t, d):
        # The things sit in the lower two thirds; the words go above them.
        aim = Vector((0.0, 0.3, 2.15))
        # One thing alone is shown close, so that its shape can be seen.
        away = (17.2 - 1.6 * ease(t / d)) * (0.66 if len(listed) == 1 else 1.0)
        turned = swing * (1 - 1.6 * t / d)
        return aim + Vector((math.sin(turned) * away, -math.cos(turned) * away, 3.4)), aim

    return move, look
