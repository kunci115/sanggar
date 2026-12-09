"""The ready-made scenes. Each builds its set around x0 and returns how it moves and how it
is looked at, both as functions of the seconds since the scene began and its length.
They carry no words: the studio writes those over the picture, in any language.
Building a set is O(objects); posing a moment is O(moving objects)."""
import math, random

import bmesh, bpy
from mathutils import Vector, noise

from parts import *

GOLD = dict(rough=0.28, metal=1.0, glow=0.25)
YELLOW = (255, 196, 40)
DARK = (54, 56, 62)

def hills(x, y):
    far = max(0.0, (y - 7) / 6)
    return far * (1.6 + 1.4 * noise.noise(Vector((x * 0.18, y * 0.18, 0.0))))

def view(x0, aim, away, up=4.0, swing=0.0):
    a = Vector((x0 + aim[0], aim[1], aim[2]))
    s = math.radians(swing)
    return a + Vector((math.sin(s) * away, -math.cos(s) * away, up)), a

def walk(x0):
    """Someone walks toward the viewer between trees: an opening or a closing."""
    terrain(x0, hills, (150, 160, 82))
    man = Man((x0 + 3.4, 3.4, 0.0))
    for x, y, s in ((-3.2, 2.4, 1.2), (3.4, 6.0, 1.4), (-1.4, 7.5, 1.0), (1.0, 9.0, 1.2), (-4.8, 6.0, 1.3), (-2.6, -1.6, 0.7)):
        tree((x0 + x, y, hills(x, y)), s)
    stones = [ball(random.uniform(0.07, 0.2), (x0 + random.uniform(-3, 3), random.uniform(-3, 2), 0.05), (150, 146, 140))
              for _ in range(26)]

    def move(t, d):
        man.walk([(x0 + 3.4, 3.4, 0), (x0 + 1.0, 0.6, 0), (x0 - 0.2, -1.2, 0)], t, speed=max(1.2, 6.0 / max(d, 0.1)))

    return move, lambda t, d: view(x0, (0.0, 0.0, 1.5), 20 - 4.0 * t / d, 5.0, -10 + 18 * t / d)

def doubt(x0):
    terrain(x0, hills, (160, 146, 86))
    man = Man((x0 - 2.4, -1.2, 0.0))
    shovel = group([rod((x0 - 2.1, -1.45, 1.0), (x0 - 2.1, -2.1, 0.3), 0.035, (150, 106, 60)),
                    box((0.3, 0.36, 0.06), (x0 - 2.1, -2.18, 0.22), (170, 176, 184), metal=0.8, rough=0.35)], (x0 - 2.4, -1.2, 0.0))
    spots = [(1.5, -0.6), (-1.9, 1.4), (2.1, 2.6), (-1.2, -2.6), (0.3, 3.6)]
    holes = []
    for x, y in spots:
        parts = [tube(0.55, 0.05, (x0 + x, y, 0.03), (52, 36, 26))]
        parts += [ball(random.uniform(0.12, 0.26), (x0 + x + 0.6 + random.uniform(-0.25, 0.25), y + random.uniform(-0.3, 0.3), 0.05),
                       (140, 100, 66)) for _ in range(7)]
        holes.append(group(parts, (x0 + x, y, 0.0)))
    mark = words("?", (x0 - 0.3, 0.0, 3.2), 1.9, YELLOW, glow=0.6)
    for x, y, s in ((-3.4, 6, 1.3), (3.2, 7, 1.5), (-1.6, 9, 1.1), (5, 5, 1.0)):
        tree((x0 + x, y, hills(x, y)), s)

    def move(t, d):
        dig = 0.9 + 0.45 * math.sin(t * 8)
        walking = man.walk([(x0 - 2.4, -1.2, 0), (x0 + 0.4, -0.5, 0)], t, speed=1.9, arms=(dig, dig))
        shovel.location, shovel.rotation_euler.z = man.root.location, man.root.rotation_euler.z
        shovel.rotation_euler.x = 0.0 if walking else 0.3 * math.sin(t * 8)
        for i, h in enumerate(holes):
            h.scale = (max(pop((t - 0.15 - i * 0.25) / 0.35), 0.001),) * 3
        mark.scale = (max(pop((t - d * 0.45) / 0.4), 0.001),) * 3
        mark.rotation_euler.z = 0.3 * math.sin(t * 4)

    return move, lambda t, d: view(x0, (0.0, 0.0, 1.9), 21 - 3.5 * t / d, 6.5, -12 + 18 * t / d)

def reveal(x0):
    terrain(x0, hills, (150, 146, 140))
    mesh = bpy.data.meshes.new("boulder")
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=3, radius=1.55)
    for v in bm.verts:
        v.co *= 1 + 0.22 * noise.noise(v.co * 1.3)
    bm.to_mesh(mesh)
    bm.free()
    mesh.materials.append(mat((120, 116, 112), rough=0.9))
    stone = link(bpy.data.objects.new("boulder", mesh))
    stone.location = (x0, 0.6, 1.5)
    specks = []
    for i in range(40):
        a, b = random.uniform(-1.0, 1.0), random.uniform(-0.9, 1.1)
        n = Vector((a, -1.3, b)).normalized()
        specks.append((ball(0.028, Vector((x0, 0.6, 1.5)) + n * 1.62, YELLOW, **GOLD), Vector((x0, 0.6, 1.5)) + n * 1.62))
    stand = tube(0.65, 0.35, (x0, -2.6, 0.18), DARK)

    def move(t, d):
        stone.rotation_euler.z = 0.28 * math.sin(t * 1.1)
        for i, (speck, home) in enumerate(specks):
            k = ease((t - d * 0.45 - i * 0.012) / 0.7)
            goal = Vector((x0 + (i % 5 - 2) * 0.1, -2.6 + ((i // 5) % 3 - 1) * 0.1, 0.42 + (i % 3) * 0.06))
            speck.location = home.lerp(goal, k) + Vector((0, 0, math.sin(math.pi * k) * 1.2))
            speck.scale = (0.028 + 0.025 * k + 0.012 * max(0.0, math.sin(t * 7 + i)),) * 3

    return move, lambda t, d: view(x0, (0.0, -0.6, 2.0), 22 - 3.5 * ease(t / d), 5.0, 14 - 20 * t / d)

def layers(x0):
    cut_ground(x0)
    vein = [(2.3, -7.0), (-1.1, -0.0), (-0.65, 0.0), (2.9, -7.0)]
    obj([(x0 + x, -0.06, z) for x, z in vein], [(0, 1, 2, 3)], (236, 232, 220), rough=0.3, glow=0.12)
    along = lambda k: Vector((x0 + 2.6 - 3.48 * k, -0.12, -7.0 + 7.0 * k))
    hot = [ball(0.13, along(0), (255, 110, 30), glow=2.5) for _ in range(9)]
    specks = [ball(random.uniform(0.05, 0.1), along(0.12 + 0.8 * i / 22) + Vector((random.uniform(-0.2, 0.2), -0.02, 0)), YELLOW, **GOLD)
              for i in range(22)]
    man = Man((x0 + 3.2, 0.4, 0.05))
    paper = box((0.62, 0.05, 0.46), (x0 + 0.7, 0.1, 1.0), (244, 238, 214))
    for x in (-3.2, 3.4):
        tree((x0 + x, 4.0, 0.0), 1.1)

    def move(t, d):
        for i, h in enumerate(hot):
            k = (t * 0.22 + i / len(hot)) % 1.0
            h.location = along(k)
            on = ease((t - d * 0.35) / 0.4)
            h.scale = (0.14 * on + 0.001,) * 3
        for i, s in enumerate(specks):
            s.hide_render = t < d * 0.55 + i * 0.035
        moving = man.walk([(x0 + 3.2, 0.4, 0.05), (x0 + 0.7, 0.4, 0.05)], t, speed=1.6, arms=(0.9, 0.9) if t > 2.5 / 1.6 else None)
        paper.location = man.root.location + Vector((0, -0.36, 1.0))
        paper.rotation_euler.y = 0.08 * math.sin(t * 2.2)
        paper.hide_render = moving

    return move, lambda t, d: view(x0, (0.1, 0.0, -0.3 - 0.4 * ease(t / d * 1.3)), 25 - 2 * ease(t / d), 2.6, 4 - 8 * t / d)

def river(x0):
    path = lambda y: 1.3 * math.sin(y * 0.42) + 0.2
    def land(x, y):
        mountain = 6.5 * math.exp(-(((x - 0.5) / 4.2) ** 2 + ((y - 18) / 4.5) ** 2))
        bed = -0.35 * math.exp(-(((x - path(y)) / 0.8) ** 2))
        return hills(x, y) * 0.5 + mountain + bed + 0.04 * noise.noise(Vector((x, y, 2.0)))
    terrain(x0, land, (128, 150, 76))
    ys = [-9 + i * 0.4 for i in range(int(25 / 0.4))]
    verts = []
    for y in ys:
        z = max(land(path(y) + 0.7, y), land(path(y) - 0.7, y), land(path(y), y)) - 0.02
        verts += [(x0 + path(y) - 0.65, y, z), (x0 + path(y) + 0.65, y, z)]
    obj(verts, [(2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2) for i in range(len(ys) - 1)], (58, 140, 196), rough=0.08, smooth=True)
    surface = lambda y: verts[min(max(int((y + 9) / 0.4), 0), len(ys) - 1) * 2][2]
    flow = [(ball(0.085, (x0, 0, 0), YELLOW, **GOLD), random.uniform(0, 20), random.uniform(-0.4, 0.4)) for _ in range(46)]
    px = path(-1.0) - 1.15
    man = Man((x0 + px, -1.0, land(px, -1.0)))
    ground = lambda x, y: land(x - x0, y)
    upstream = [(x0 + path(y) - 1.25, y, 0) for y in (-1.0, 0.6, 2.2, 3.8, 5.4, 7.0)]
    pan = group([tube(0.42, 0.1, (x0 + px + 0.65, -1.3, 0.72), (82, 86, 92), top=0.52, metal=0.7, rough=0.4)] +
                [ball(0.05, (x0 + px + 0.65 + random.uniform(-0.2, 0.2), -1.3 + random.uniform(-0.2, 0.2), 0.8), YELLOW, **GOLD) for _ in range(6)],
                (x0 + px + 0.65, -1.3, 0.72))
    arrows = []
    for i, y in enumerate((2.0, 4.8, 7.6, 10.4)):
        # flat chevrons lying on the water, pointing upstream
        cx, z = x0 + path(y), surface(y) + 0.3
        shape = [(-0.7, -0.45), (0.0, 0.35), (0.7, -0.45), (0.7, 0.0), (0.0, 0.8), (-0.7, 0.0)]
        a = obj([(cx + dx, y + dy, z) for dx, dy in shape], [(0, 1, 4, 5), (1, 2, 3, 4)], (255, 90, 40), glow=0.9)
        arrows.append(group([a], (cx, y, z)))
    for _ in range(26):
        x, y = random.uniform(-7, 7), random.uniform(-2, 15)
        if abs(x - path(y)) > 2.2:
            tree((x0 + x, y, land(x, y) - 0.1), random.uniform(0.6, 1.0))

    def move(t, d):
        for g, start, across in flow:
            y = 15.5 - (start + t * 2.6) % 22
            g.location = (x0 + path(y) + across, y, surface(y) + 0.09)
        go = d * 0.4
        shake = math.sin(t * 8)
        man.walk(upstream, t, speed=2.4, ground=ground, t0=go, arms=(1.1 + 0.2 * shake, 1.1 - 0.2 * shake) if t < go else (0.0, 0.0))
        pan.rotation_euler = (0.16 * math.sin(t * 8), 0.16 * math.cos(t * 8), 0)
        pan.hide_render = t >= go
        for part in pan.children:
            part.hide_render = t >= go
        for i, a in enumerate(arrows):
            a.scale = (max(pop((t - go - i * 0.2) / 0.35), 0.001),) * 3
            a.location.z = surface(a.location.y) + 0.3 + 0.12 * math.sin(t * 6 - i)

    def look(t, d):
        k = ease((t - d * 0.4 + 0.3) / 1.8)
        return view(x0, (0.1, -0.5 + 5.5 * k, 1.1 + 1.0 * k), 21 + 3 * k, 8.5, -9 + 9 * t / d)

    return move, look

def survey(x0):
    terrain(x0, lambda x, y: hills(x, y) * 0.8, (172, 132, 86))
    hot = Vector((0.7, 1.6, 0))
    flags = []
    for row in range(8):
        for col in range(7):
            x, y = (col - 3) * 1.05, (row - 3) * 1.15 + 0.5
            near = (Vector((x, y, 0)) - hot).length
            colour = (226, 62, 40) if near < 1.2 else (240, 140, 34) if near < 2.2 else (240, 210, 70) if near < 3.0 else (222, 222, 214)
            parts = [tube(0.03, 0.75, (x0 + x, y, 0.38), (80, 64, 50)),
                     box((0.42, 0.04, 0.27), (x0 + x + 0.22, y, 0.62), colour, glow=0.35 if near < 2.2 else 0.0),
                     tube(0.14, 0.04, (x0 + x, y, 0.02), (96, 66, 42))]
            flags.append((group(parts, (x0 + x, y, 0.0)), row * 7 + col, near))
    man = Man((x0 - 3.5, -3.4, 0.0))
    rounds = [(x0 - 3.5, -3.4, 0), (x0 + 3.5, -3.4, 0), (x0 + 3.9, -1.2, 0), (x0 - 3.9, -1.2, 0), (x0 - 3.9, 1.2, 0)]
    ring = [ball(0.09, (x0 + hot.x + 2.0 * math.cos(math.tau * i / 40), hot.y + 2.0 * math.sin(math.tau * i / 40), 1.05), (255, 255, 255), glow=1.2)
            for i in range(40)]

    def move(t, d):
        for f, order, near in flags:
            start = d * 0.05
            f.scale = (max(pop((t - start - order * (d * 0.65 - start) / 56) / 0.3), 0.001),) * 3
            if near < 1.2:
                f.location.z = 0.16 * max(0.0, math.sin(t * 7)) * ease((t - d * 0.65) / 0.3)
        man.walk(rounds, t, speed=2.6)
        for i, dot in enumerate(ring):
            dot.hide_render = t < d * 0.75 - 0.25 + i * 0.01
            dot.location.z = 1.05 + 0.08 * math.sin(t * 5 + i * 0.5)

    return move, lambda t, d: view(x0, (0.2, 0.9, 0.7), 23 - 4 * ease(t / d), 14.0, -8 + 14 * t / d)

def scan(x0):
    cut_ground(x0)
    body = []
    for _ in range(90):
        p = Vector((random.gauss(0.6, 0.75), -0.05, random.gauss(-4.0, 0.5)))
        body.append((ball(random.uniform(0.09, 0.2), (x0 + p.x, p.y, p.z), (104, 88, 72)), p))
    lit = [ball(o.scale[0] * 1.05, o.location - Vector((0, 0.02, 0)), YELLOW, **GOLD) for o, _ in body]
    plane = group([box((1.5, 0.34, 0.36), (x0, 0.5, 3.0), (236, 236, 240), bevel=0.15),
                   box((0.42, 2.3, 0.07), (x0 + 0.1, 0.5, 3.12), (214, 74, 40)),
                   box((0.28, 0.9, 0.05), (x0 - 0.68, 0.5, 3.08), (214, 74, 40)),
                   box((0.26, 0.06, 0.42), (x0 - 0.7, 0.5, 3.32), (214, 74, 40)),
                   box((0.05, 0.06, 0.8), (x0 + 0.8, 0.5, 3.0), DARK)], (x0, 0.5, 3.0))
    waves = []
    for _ in range(4):
        waves.append([ball(0.06, (x0, -0.2, 0), (120, 235, 255), glow=2.0) for _ in range(23)])
    for x in (-3.0, -1.4, 2.8):
        tree((x0 + x, 4.5, 0.0), 1.0)

    def move(t, d):
        x = -4.2 + 8.4 * (t / d)
        plane.location = (x0 + x, 0.5, 3.0 + 0.12 * math.sin(t * 5))
        for w, wave in enumerate(waves):
            k = (t * 0.8 + w / 4) % 1.0
            r = 0.4 + 5.6 * k
            for i, dot in enumerate(wave):
                a = math.radians(-145 + 110 * i / 22)
                dot.location = (x0 + x + r * math.cos(a), -0.2, 2.6 + r * math.sin(a))
                dot.scale = (0.065 * (1 - k) + 0.01,) * 3
        for (o, p), gold in zip(body, lit):
            gold.hide_render = t < d * 0.4 + (p.x + 1.5) * 0.22

    return move, lambda t, d: view(x0, (0.0, 0.0, -0.5), 25.5, 2.4, -3 + 6 * t / d)

def drill(x0):
    cut_ground(x0)
    for _ in range(110):
        ball(random.uniform(0.08, 0.17), (x0 + random.gauss(0, 0.8), -0.03, random.gauss(-4.4, 0.45)), YELLOW, **GOLD)
    RED = (214, 74, 40)
    for sx in (-0.55, 0.55):
        rod((x0 + sx, 0.3, 0.1), (x0, 0.3, 3.9), 0.07, RED)
    for z in (1.0, 1.9, 2.8):
        w = 0.55 * (1 - z / 3.9)
        rod((x0 - w, 0.3, z), (x0 + w, 0.3, z), 0.045, RED)
    box((1.7, 0.9, 0.3), (x0, 0.5, 0.2), DARK)
    box((0.9, 0.8, 0.75), (x0 - 1.4, 0.7, 0.45), (238, 176, 40), bevel=0.08)
    head = box((0.42, 0.34, 0.5), (x0, 0.15, 3.0), (238, 176, 40), bevel=0.06)
    pipe = tube(0.08, 1.0, (x0, -0.1, 0), (196, 202, 212), metal=0.9, rough=0.25)
    bit = tube(0.02, 0.34, (x0, -0.1, 0), (230, 232, 236), top=0.17, sides=6, metal=0.9, rough=0.2)
    core = []
    for i, colour in enumerate([(139, 98, 62), (170, 122, 80), (126, 88, 60), (150, 106, 74), (92, 74, 62), (92, 74, 62), (150, 106, 74)]):
        part = [tube(0.17, 0.44, (x0 - 1.35 + i * 0.45, -1.4, 0.75), colour)]
        part[0].rotation_euler.y = math.radians(90)
        if i in (4, 5):
            part += [ball(0.055, (x0 - 1.35 + i * 0.45 + random.uniform(-0.17, 0.17), -1.57, 0.75 + random.uniform(-0.09, 0.09)), YELLOW, **GOLD)
                     for _ in range(7)]
        core.append(group(part, (x0 - 1.35 + i * 0.45, -1.4, 0.75)))
    tray = box((3.5, 0.55, 0.1), (x0, -1.4, 0.5), (130, 100, 70))
    man = Man((x0 + 1.3, 0.3, 0.05))
    bands = [tube(0.105, 0.09, (x0, -0.1, 0), (238, 176, 40)) for _ in range(8)]
    mud = [ball(random.uniform(0.05, 0.1), (x0, 0, 0), (140, 100, 66)) for _ in range(18)]
    bench = group([box((1.5, 0.6, 0.08), (x0 + 2.0, -1.4, 1.05), (236, 236, 240)),
                   box((0.1, 0.5, 1.0), (x0 + 1.35, -1.4, 0.52), DARK), box((0.1, 0.5, 1.0), (x0 + 2.65, -1.4, 0.52), DARK),
                   tube(0.17, 0.42, (x0 + 1.65, -1.4, 1.3), (80, 190, 210), top=0.06, rough=0.1),
                   tube(0.12, 0.34, (x0 + 2.1, -1.4, 1.26), (250, 170, 60), rough=0.1)], (x0 + 2.0, -1.4, 0.0))
    bubbles = [ball(0.04, (x0 + 1.65, -1.4, 1.5), (190, 245, 255), glow=0.8) for _ in range(7)]

    def move(t, d):
        deep, lift, lab = d * 0.25, d * 0.55 - 0.4, d * 0.75
        down = max(0.0, min(1.0, t / (deep + 0.5)))
        tip = 0.2 - 4.55 * down
        head.location.z = 3.4 - 2.6 * down
        between(pipe, (x0, -0.1, tip), (x0, -0.1, head.location.z))
        bit.location.z = tip - 0.12
        bit.rotation_euler.z = t * 18
        for i, band in enumerate(bands):
            # the bands run down the turning pipe, so drilling never looks stopped
            span = max(head.location.z - tip - 0.3, 0.1)
            band.location.z = head.location.z - 0.3 - (i / len(bands) * span + t * 1.7) % span
        for i, m in enumerate(mud):
            k = (t * 1.4 + i / len(mud)) % 1.0
            side = -1 if i % 2 else 1
            m.location = (x0 + side * (0.15 + 0.9 * k), -0.2, 0.15 + 0.9 * math.sin(math.pi * k))
            m.hide_render = t > lift
        man.walk([(x0 + 1.3, 0.3, 0.05), (x0 + 2.4, -0.6, 0.05)], t, speed=1.4, t0=lab - 0.4,
                 arms=(0.5 + 0.3 * math.sin(t * 6), 0.5 - 0.3 * math.sin(t * 6)))
        shown = max(pop((t - lab + 0.3) / 0.45), 0.001)
        bench.scale = (shown,) * 3
        for i, b in enumerate(bubbles):
            k = (t * 0.9 + i / len(bubbles)) % 1.0
            b.location = (x0 + 1.65 + 0.07 * math.sin(i * 3 + t * 4), -1.5, 1.5 + 0.6 * k)
            b.hide_render = t < lab
        tray.hide_render = t < lift
        for i, c in enumerate(core):
            k = ease((t - lift - i * 0.09) / 0.45)
            c.hide_render = k == 0
            for p in c.children:
                p.hide_render = k == 0
            c.location = Vector((x0, -0.1, -4.4)).lerp(Vector((x0 - 1.35 + i * 0.45, -1.4, 0.75)), k)
            # then each piece goes on to the bench to be tested
            on = ease((t - lab - i * 0.1) / 0.7)
            c.location = c.location.lerp(Vector((x0 + 1.55 + i * 0.15, -1.45, 1.2)), on)
            c.scale = (1 - 0.55 * on,) * 3

    def look(t, d):
        k = ease((t - d * 0.55 + 0.6) / 1.2)
        return view(x0, (0.35 * k, -0.5, -0.1 + 0.9 * k), 26 - 4.0 * k - 1.0 * t / d, 3.4, 10 - 18 * t / d)

    return move, look

def model(x0):
    box((24, 0.3, 14), (x0, 7.0, -2.0), (34, 40, 56), bevel=0)
    box((24, 14, 0.3), (x0, 1.0, -7.2), (46, 54, 72), bevel=0)
    for i in range(-6, 7):
        rod((x0 + i, 6.8, -7), (x0 + i, 6.8, 2.5), 0.012, (92, 108, 140))
    for z in range(-6, 3):
        rod((x0 - 6, 6.8, z), (x0 + 6, 6.8, z), 0.012, (92, 108, 140))
    holes = []
    for i, (x, y) in enumerate([(-1.8, 0), (-0.6, 1.2), (0.6, -0.3), (1.8, 1.0), (-1.2, 2.4), (1.2, 2.6), (0.0, 1.0)]):
        pipe = tube(0.05, 1.0, (x0 + x, y, 0), (226, 232, 244), glow=0.5)
        cap = tube(0.2, 0.1, (x0 + x, y, 1.6), (214, 74, 40))
        holes.append((pipe, cap, x, y))
    cells = []
    for ix in range(-6, 7):
        for iy in range(0, 6):
            for iz in range(-4, 5):
                x, y, z = ix * 0.34, 0.1 + iy * 0.42, -3.2 + iz * 0.34
                q = (x / 2.0) ** 2 + ((y - 1.1) / 1.4) ** 2 + ((z + 3.2 - x * 0.3) / 0.85) ** 2
                if q + 0.35 * noise.noise(Vector((x * 1.7, y * 1.7, z * 1.7))) < 1:
                    rich = q < 0.35
                    c = box((0.3, 0.38, 0.3), (x0 + x, y, z), YELLOW if rich else (214, 138, 44), bevel=0.03,
                            rough=0.35, metal=0.6 if rich else 0.2, glow=0.35 if rich else 0.08)
                    cells.append((q, c))
    cells.sort(key=lambda pair: pair[0])

    def move(t, d):
        for i, (pipe, cap, x, y) in enumerate(holes):
            k = ease((t - i * 0.2) / 0.5)
            between(pipe, (x0 + x, y, 1.6), (x0 + x, y, 1.6 - 5.8 * k - 0.001))
            cap.hide_render = k == 0
        start = d * 0.35
        shown = int(len(cells) * ease((t - start) / (d * 0.85 - start)))
        for i, (_, c) in enumerate(cells):
            c.hide_render = i >= shown

    return move, lambda t, d: view(x0, (0.0, 1.0, -1.1), 23, 3.5, -28 + 52 * ease(t / d))

def balance(x0):
    terrain(x0, hills, (150, 160, 82))
    tube(0.55, 0.3, (x0, 0.0, 0.15), DARK)
    tube(0.14, 2.6, (x0, 0.0, 1.5), (170, 176, 188), metal=0.8, rough=0.3)
    beam = box((4.6, 0.18, 0.16), (x0, 0.0, 2.85), DARK, metal=0.5, rough=0.4)
    pans = []
    for side in (-1, 1):
        x = x0 + side * 2.1
        parts = [tube(0.95, 0.09, (x, 0.0, 1.55), (186, 190, 200), metal=0.8, rough=0.35),
                 rod((x - 0.8, 0, 1.55), (x, 0, 2.85), 0.018, (90, 94, 102)),
                 rod((x + 0.8, 0, 1.55), (x, 0, 2.85), 0.018, (90, 94, 102))]
        if side < 0:
            parts += [box((0.5, 0.5, 0.42), (x - 0.35, 0.05, 1.82), (150, 100, 60)), box((0.42, 0.42, 0.34), (x + 0.25, -0.1, 1.78), (110, 118, 134)),
                      tube(0.2, 0.5, (x + 0.1, 0.3, 1.85), (60, 120, 90))]
        else:
            for level, count in enumerate((3, 2, 1)):
                parts += [box((0.48, 0.3, 0.18), (x - (count - 1) * 0.26 + i * 0.52, 0.0, 1.7 + level * 0.2), YELLOW, bevel=0.05, **GOLD)
                          for i in range(count)]
        pans.append((group(parts, (x, 0.0, 2.85)), side))
    permit = group([box((1.1, 0.06, 1.35), (x0 - 1.1, -1.8, 3.9), (246, 242, 226)),
                    rod((x0 - 1.38, -1.9, 3.72), (x0 - 1.18, -1.9, 3.5), 0.06, (30, 150, 80), glow=0.5),
                    rod((x0 - 1.18, -1.9, 3.5), (x0 - 0.76, -1.9, 3.96), 0.06, (30, 150, 80), glow=0.5)], (x0 - 1.1, -1.8, 3.9))
    nature = group([tube(0.09, 0.8, (x0 + 1.15, -1.8, 3.6), (112, 84, 56))] +
                   [ball(0.34, (x0 + 1.15 + dx, -1.8, 4.15 + dz), (82, 146, 66)) for dx, dz in ((0, 0.25), (-0.28, 0), (0.28, 0), (0, -0.05))],
                   (x0 + 1.15, -1.8, 3.9))
    for x in (-3.4, 3.4, 0.4):
        tree((x0 + x, 8.0, hills(x, 8.0)), 1.4)

    def move(t, d):
        tilt = 0.17 * math.sin(t * 3.8) * (1 - 0.6 * ease(t / d)) + 0.08 * ease((t - d * 0.25) / 0.8)
        beam.rotation_euler.y = tilt
        for pan, side in pans:
            pan.location = (x0 + side * 2.1 * math.cos(tilt), 0.0, 2.85 - side * 2.1 * math.sin(tilt))
        permit.scale = (max(pop((t - d * 0.45) / 0.4), 0.001),) * 3
        nature.scale = (max(pop((t - d * 0.65) / 0.4), 0.001),) * 3
        permit.rotation_euler.y = 0.1 * math.sin(t * 4)
        nature.rotation_euler.y = 0.1 * math.sin(t * 4 + 1)

    return move, lambda t, d: view(x0, (0.0, -0.6, 2.5), 24 - 2 * ease(t / d), 3.5, 6 - 10 * t / d)

def dig(x0):
    PIT = Vector((0.6, 3.2, 0))
    def land(x, y):
        r = math.hypot(x - PIT.x, y - PIT.y)
        if r < 3.0:
            return -0.17 * math.ceil((3.0 - r) / 0.42)
        return hills(x, y - 4) * 0.6
    terrain(x0, land, (170, 128, 82), step=0.14, wide=26, near=-9, far=20)
    crosses = []
    for x, y in [(-3.0, -2.4), (-1.0, -3.4), (2.2, -2.6), (3.6, 0.2), (-3.4, 1.0), (-3.2, 5.6), (3.8, 6.4), (0.4, 8.4), (2.9, 9.6), (-2.0, 9.2)]:
        bars = [box((0.9, 0.16, 0.1), (x0 + x, y, 1.0), (214, 52, 40), glow=0.5) for _ in range(2)]
        bars[0].rotation_euler.z, bars[1].rotation_euler.z = math.radians(45), math.radians(-45)
        crosses.append(group(bars, (x0 + x, y, 1.0)))
    flag = group([tube(0.06, 2.2, (x0 + PIT.x - 2.9, PIT.y - 1.5, 1.1), DARK),
                  box((1.0, 0.06, 0.6), (x0 + PIT.x - 2.4, PIT.y - 1.5, 1.9), YELLOW, glow=0.5)], (x0 + PIT.x - 2.9, PIT.y - 1.5, 0.0))
    truck = group([box((1.0, 0.62, 0.45), (x0 + 0.15, 0, 0.55), (238, 176, 40), bevel=0.08),
                   box((0.42, 0.62, 0.55), (x0 - 0.6, 0, 0.6), (238, 176, 40), bevel=0.08)] +
                  [ball(0.17, (x0 + x, y, 0.22), (36, 36, 40)) for x in (-0.6, 0.45) for y in (-0.3, 0.3)], (x0, 0, 0))
    digger_floor = land(PIT.x, PIT.y)
    ex, ey = PIT.x + 2.2, PIT.y - 2.6
    base = [box((1.1, 0.8, 0.3), (x0 + ex, ey, 0.2), DARK), box((0.75, 0.7, 0.55), (x0 + ex + 0.15, ey, 0.62), (238, 176, 40), bevel=0.08)]
    scoop = box((0.4, 0.4, 0.3), (x0 + ex - 1.45, ey + 0.5, 0.35), DARK, bevel=0.08)
    boom = [rod((x0 + ex - 0.15, ey, 0.85), (x0 + ex - 0.9, ey + 0.3, 1.7), 0.09, (238, 176, 40)),
            rod((x0 + ex - 0.9, ey + 0.3, 1.7), (x0 + ex - 1.45, ey + 0.5, 0.5), 0.07, (238, 176, 40)), scoop]
    arm = group(boom, (x0 + ex - 0.15, ey, 0.85))
    digger = group(base + [arm], (x0 + ex, ey, 0.0))
    boss = Man((x0 - 3.6, -1.8, 0.0))
    dust = [ball(0.12, (x0 + ex - 1.45, ey + 0.5, 0.3), (196, 160, 118)) for _ in range(12)]
    for i in range(30):
        ball(random.uniform(0.09, 0.19), (x0 + PIT.x + random.gauss(0, 0.4), PIT.y + random.gauss(0, 0.4), digger_floor + 0.08), YELLOW, **GOLD)

    def move(t, d):
        passed, dig = d * 0.5, d * 0.65 - 0.5
        for i, c in enumerate(crosses):
            c.scale = (max(pop((t - 0.1 - i * 0.17) / 0.3), 0.001),) * 3
            c.rotation_euler.z = 0.2 * math.sin(t * 3 + i)
        flag.scale = (max(pop((t - passed) / 0.45), 0.001),) * 3
        flag.rotation_euler.z = 0.15 * math.sin(t * 7)
        truck.location = (x0 - 4.5 + 1.7 * max(0.0, t - passed), -0.6, 0.0)
        boss.walk([(x0 - 3.6, -1.8, 0), (x0 + 1.2, -1.0, 0)], t, speed=1.5)
        digger.scale = (max(pop((t - passed - 0.2) / 0.4), 0.001),) * 3
        swing = ease((t - dig) / 0.3)
        arm.rotation_euler.y = -0.45 * max(0.0, math.sin((t - dig) * 7)) * swing
        arm.rotation_euler.z = 0.35 * math.sin((t - dig) * 3.5) * swing
        for i, grain in enumerate(dust):
            k = (t * 1.6 + i / len(dust)) % 1.0
            grain.location = (x0 + ex - 1.45 + math.cos(i * 2.1) * k, ey + 0.5 + math.sin(i * 2.1) * k, 0.25 + 0.8 * math.sin(math.pi * k))
            grain.scale = (0.12 * (1 - k) + 0.01,) * 3
            grain.hide_render = t < dig

    return move, lambda t, d: view(x0, (0.2, 2.0, 0.2), 26 - 4.5 * t / d, 21.0, -14 + 26 * t / d)

def pump(x0):
    """A pump jack over a well cut open; first the machine, then down to the piston."""
    # ---------- ground, cut open at y = 0 ----------
    HALF = 0.55          # half width of the well
    DEPTH = 6.4
    layers = [(0.0, 0.35, (139, 98, 62)), (0.35, 1.7, (170, 122, 80)), (1.7, 3.0, (126, 88, 60)),
              (3.0, 4.2, (156, 110, 76)), (4.2, DEPTH, (84, 66, 54))]
    for top, bottom, colour in layers:
        for x0, x1 in ((-14, -HALF), (HALF, 14)):
            box((x1 - x0, 6, bottom - top), ((x0 + x1) / 2, 3, -(top + bottom) / 2), colour, bevel=0.015)
    box((28, 6, 4), (0, 3, -DEPTH - 2), (66, 52, 44))
    box((2 * HALF, 5.2, DEPTH), (0, 3.4, -DEPTH / 2), (92, 66, 48))
    for _ in range(420):
        x = random.uniform(-6, 7)
        if abs(x) < HALF + 0.05:
            continue
        z = random.uniform(-DEPTH, -0.1)
        deep = z < -4.2
        ball(random.uniform(0.02, 0.07) * (1.3 if deep else 1), (x, 0.0, z),
             (22, 18, 16) if deep else random.choice([(105, 76, 52), (186, 150, 112)]), rough=0.35 if deep else 0.9)
    for x0, x1 in ((-14, -HALF), (HALF, 14)):
        box((x1 - x0, 5.98, 0.06), ((x0 + x1) / 2, 3.0, 0.02), (198, 162, 120), bevel=0)

    # ---------- the well ----------
    STEEL, DARK, OIL, RED, YELLOW = (178, 184, 190), (52, 54, 60), (122, 72, 18), (196, 70, 34), (232, 176, 40)
    for side in (-1, 1):
        box((0.07, 0.34, DEPTH + 0.1), (side * (HALF - 0.06), 0.14, -DEPTH / 2), STEEL, metal=0.7, rough=0.35)
        box((0.05, 0.28, DEPTH - 0.2), (side * 0.27, 0.12, -DEPTH / 2 + 0.1), (120, 128, 138), metal=0.8, rough=0.3)
    box((0.49, 0.06, DEPTH - 0.2), (0, 0.26, -DEPTH / 2 + 0.1), (84, 90, 98), metal=0.5)
    oil_low = box((0.49, 0.2, 1.1), (0, 0.13, -DEPTH + 0.7), OIL, bevel=0, rough=0.15)
    oil_high = box((0.49, 0.2, 1.0), (0, 0.13, -3.0), OIL, bevel=0, rough=0.15)
    for dz in (0, 1, 2):                      # holes where the oil seeps in
        for side in (-1, 1):
            ball(0.07, (side * (HALF - 0.06), -0.03, -DEPTH + 0.35 + dz * 0.3), OIL, rough=0.2)
    BOTTOM_SEAT = -DEPTH + 0.55
    for side in (-1, 1):
        box((0.16, 0.24, 0.12), (side * 0.18, 0.05, BOTTOM_SEAT), YELLOW)
    standing = ball(0.12, (0, -0.02, BOTTOM_SEAT + 0.1), (230, 232, 236), metal=0.9, rough=0.2)
    piston = [box((0.12, 0.26, 0.55), (side * 0.18, 0.05, 0), YELLOW) for side in (-1, 1)]
    seat = [box((0.11, 0.24, 0.1), (side * 0.12, 0.05, 0), YELLOW) for side in (-1, 1)]
    travelling = ball(0.11, (0, -0.02, 0), (230, 232, 236), metal=0.9, rough=0.2)
    drops = [ball(0.05, (0, -0.02, 0), (214, 150, 40), rough=0.2) for _ in range(9)]
    shaft = tube(0.045, 1.0, (0, -0.03, 0), (210, 214, 220), metal=0.9, rough=0.25)
    tube(0.12, 0.5, (0, 0.05, 0.3), DARK, metal=0.6, rough=0.4)
    tube(0.2, 0.09, (0, 0.05, 0.09), RED)

    # ---------- pump jack ----------
    PIVOT = Vector((2.2, 0.35, 2.75))
    for dy in (-0.22, 0.62):
        for foot in (1.45, 2.95):
            leg = tube(0.075, 1.0, (0, 0, 0), DARK, metal=0.5, rough=0.45)
            between(leg, (foot, dy, 0.1), (PIVOT.x, 0.2 if dy < 0 else 0.5, PIVOT.z - 0.08))
    box((4.6, 0.12, 0.14), (2.7, -0.25, 0.09), DARK)
    box((4.6, 0.12, 0.14), (2.7, 0.65, 0.09), DARK)
    tube(0.12, 0.6, tuple(PIVOT), (190, 190, 196), metal=0.8, rough=0.3).rotation_euler.x = math.pi / 2

    beam_root = bpy.data.objects.new("beam", None)
    beam_root.location = PIVOT
    link(beam_root)

    def child(o, parent):
        o.parent = parent
        return o

    child(box((3.55, 0.26, 0.26), (-0.28, 0, 0.14), DARK, metal=0.4, rough=0.45), beam_root)
    R = PIVOT.x          # the cable hangs over the well
    outline = [(-R * math.cos(a), R * math.sin(a)) for a in [math.radians(d) for d in range(-24, 25, 4)]]
    outline += [(-1.72, 0.36), (-1.62, -0.1)]
    v = [(x, -0.17, z) for x, z in outline] + [(x, 0.17, z) for x, z in outline]
    n = len(outline)
    faces = [tuple(range(n)), tuple(reversed(range(n, 2 * n)))] + [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)]
    child(obj(v, faces, RED, bevel=0.03, rough=0.45), beam_root)

    CRANK = Vector((3.75, 0.2, 1.0))
    box((0.5, 0.5, 0.95), (CRANK.x, 0.35, 0.58), (70, 74, 82), metal=0.5, rough=0.45)
    tube(0.26, 0.85, (4.65, 0.35, 0.5), (78, 130, 122), metal=0.4, rough=0.4).rotation_euler.y = math.pi / 2
    crank_root = bpy.data.objects.new("crank", None)
    crank_root.location = (CRANK.x, -0.12, CRANK.z)
    link(crank_root)
    child(box((0.85, 0.09, 0.2), (0.12, 0, 0), YELLOW), crank_root)
    child(box((0.42, 0.14, 0.5), (0.58, 0, 0), YELLOW, bevel=0.06), crank_root)
    CR, REAR = 0.42, 1.5
    pitman = tube(0.055, 1.0, (0, 0, 0), DARK, metal=0.5)
    cable = tube(0.018, 1.0, (0, 0, 0), (40, 40, 44))
    bridle = box((0.34, 0.12, 0.07), (0, -0.03, 0), YELLOW)

    # ---------- a person, a house, trees ----------
    Man((-1.15, 0.7, 0.0))

    def house(x, y, w):
        box((w, 1.8, 1.7), (x, y, 0.88), (214, 188, 140), bevel=0.03)
        for sign in (-1, 1):
            roof = box((w + 0.35, 1.25, 0.1), (x, y + sign * 0.5, 2.12), (170, 78, 46), bevel=0.02)
            roof.rotation_euler.x = -sign * math.radians(34)
        box((0.45, 0.05, 1.0), (x - w / 4, y - 0.91, 0.55), (112, 72, 44))
        box((0.5, 0.05, 0.45), (x + w / 4, y - 0.91, 1.05), (94, 132, 164), rough=0.2)

    house(-1.7, 4.6, 2.9)
    house(3.6, 5.2, 3.2)
    for i in range(46):
        box((0.07, 0.07, 0.72), (-5 + i * 0.25, 3.0, 0.36), (190, 158, 96), bevel=0.025)
    box((11.4, 0.05, 0.07), (0.6, 3.0, 0.55), (170, 138, 80))
    for x, y, s in ((0.9, 4.4, 1.0), (-3.6, 3.6, 0.8), (6.0, 4.0, 1.2), (1.9, 5.6, 1.15)):
        tube(0.12 * s, 1.9 * s, (x, y, 0.95 * s), (112, 84, 56))
        for _ in range(9):
            ball(random.uniform(0.32, 0.55) * s, (x + random.uniform(-0.55, 0.55) * s, y + random.uniform(-0.3, 0.3),
                 (2.1 + random.uniform(-0.25, 0.55)) * s), random.choice([(76, 132, 62), (96, 150, 66), (62, 114, 58)]))

    def move(t, d):
        theta = math.tau * t / 2.4
        phi = math.asin(CR * math.sin(theta) / REAR)
        beam_root.rotation_euler.y = -phi          # rear up, head down
        crank_root.rotation_euler.y = -theta
        pin = (CRANK.x + CR * math.cos(theta), -0.12, CRANK.z + CR * math.sin(theta))
        tail = (PIVOT.x + REAR * math.cos(phi), 0.12, PIVOT.z + REAR * math.sin(phi))
        between(pitman, pin, tail)
        lift = -R * phi                             # the cable end goes down when the rear goes up
        top = 1.45 + lift
        between(cable, (0.0, -0.03, PIVOT.z), (0.0, -0.03, top))
        bridle.location.z = top
        # the piston follows the rod, drawn with a longer stroke so it can be seen
        centre = -DEPTH + 1.75 + lift * 0.62
        for o, side in zip(piston, (-1, 1)):
            o.location.z = centre
        for o in seat:
            o.location.z = centre - 0.22
        rising = math.cos(theta) < 0
        travelling.location.z = centre - 0.13 + (0.0 if rising else 0.2)
        standing.location.z = BOTTOM_SEAT + 0.1 + (0.18 if rising else 0.0)
        between(shaft, (0, -0.03, centre + 0.2), (0, -0.03, top))
        oil_low.scale.z = 1.0
        column = -3.4 + 0.9 * ease(t / d) + 0.12 * math.sin(theta)
        oil_high.scale.z = column - (centre + 0.3) if column > centre + 0.3 else 0.01
        oil_high.location.z = (column + centre + 0.3) / 2
        # drops climb only while the piston lifts, which is what the two valves are for
        cycle = t / 2.4
        done = math.floor(cycle)
        part = (cycle - done) * 2.4
        climbed = done + ease((part - 0.6) / 1.2) if part < 1.8 else done + 1.0
        for i, drop in enumerate(drops):
            z = -DEPTH + 0.75 + ((i * 0.37 + climbed * 0.9) % 3.0)
            drop.location = (0.13 if i % 2 else -0.13, -0.05, z)

    def look(t, d):
        k = ease((t - d * 0.4) / (d * 0.5))
        aim = Vector((1.75 * (1 - k) + 0.15 * k, 0, -1.35 * (1 - k) - 4.5 * k))
        away = 25.0 * (1 - k) + 11.0 * k
        swing = math.radians(-7 + 14.0 * t / d)
        return aim + Vector((math.sin(swing) * away, -math.cos(swing) * away, 2.6 * (1 - k) + 0.4 * k)), aim

    return move, look


# The names are the ones the studio offers (`SCENES` in crates/core/src/explain.rs).
SCENES = {"walk": walk, "doubt": doubt, "reveal": reveal, "map": layers, "river": river, "survey": survey,
          "scan": scan, "drill": drill, "pump": pump, "model": model, "balance": balance, "dig": dig}
