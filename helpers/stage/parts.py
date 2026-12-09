"""Reusable parts: materials, shapes, people, plants, sky. Shapes share meshes, so a
thousand balls of one colour cost one mesh: O(kinds) memory, O(objects) to build."""
import math, random
import bmesh, bpy
from mathutils import Vector

_mats, _meshes = {}, {}

def lin(c):
    return tuple(((v / 255) / 12.92 if v / 255 <= 0.04045 else (((v / 255) + 0.055) / 1.055) ** 2.4) for v in c) + (1.0,)

# How colours are graded as materials are made: (saturation, brightness). The toy look keeps them as given.
GRADE = [1.0, 1.0]
# The sky and sun of a clear scene: (sky strength, sun strength, sun colour).
TONE = [0.75, 3.4, (1.0, 0.93, 0.82)]

def graded(colour):
    sat, gain = GRADE
    grey = sum(colour) / 3
    return tuple(max(0, min(255, (grey + (c - grey) * sat) * gain)) for c in colour)

def mat(colour, rough=0.8, metal=0.0, glow=0.0):
    key = (colour, rough, metal, glow)
    if key not in _mats:
        colour = graded(colour)
        m = bpy.data.materials.new(str(key))
        m.use_nodes = True
        node = m.node_tree.nodes["Principled BSDF"]
        node.inputs["Base Color"].default_value = lin(colour)
        node.inputs["Roughness"].default_value = rough
        node.inputs["Metallic"].default_value = metal
        if glow:
            node.inputs["Emission Color"].default_value = lin(colour)
            node.inputs["Emission Strength"].default_value = glow
        _mats[key] = m
    return _mats[key]

_into = [None]

def into(collection):
    """New objects go into `collection` from now on; None means the scene itself."""
    _into[0] = collection

def link(o):
    (_into[0] or bpy.context.scene.collection).objects.link(o)
    return o

def obj(verts, faces, colour, bevel=0.0, smooth=False, **how):
    mesh = bpy.data.meshes.new("m")
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    if smooth:
        for p in mesh.polygons:
            p.use_smooth = True
    o = bpy.data.objects.new("o", mesh)
    mesh.materials.append(mat(colour, **how))
    if bevel:
        b = o.modifiers.new("bevel", "BEVEL")
        b.width, b.segments = bevel, 2
    return link(o)

def box(size, at, colour, bevel=0.02, **how):
    x, y, z = (s / 2 for s in size)
    v = [(-x, -y, -z), (x, -y, -z), (x, y, -z), (-x, y, -z), (-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)]
    f = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    o = obj(v, f, colour, bevel, **how)
    o.location = at
    return o

def tube(radius, length, at, colour, sides=20, top=None, **how):
    top = radius if top is None else top
    v = [(r * math.cos(math.tau * i / sides), r * math.sin(math.tau * i / sides), z)
         for r, z in ((radius, -length / 2), (top, length / 2)) for i in range(sides)]
    f = [(i, (i + 1) % sides, sides + (i + 1) % sides, sides + i) for i in range(sides)]
    f += [tuple(reversed(range(sides))), tuple(range(sides, 2 * sides))]
    o = obj(v, f, colour, **how)
    o.location = at
    return o

def ball(radius, at, colour, **how):
    key = (colour, tuple(sorted(how.items())))
    if key not in _meshes:
        mesh = bpy.data.meshes.new("ball")
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=3, radius=1)
        bm.to_mesh(mesh)
        bm.free()
        for p in mesh.polygons:
            p.use_smooth = True
        mesh.materials.append(mat(colour, **how))
        _meshes[key] = mesh
    o = bpy.data.objects.new("ball", _meshes[key])
    o.location, o.scale = at, (radius,) * 3
    return link(o)

def between(o, a, b):
    """Stretches a tube of length 1 from a to b."""
    a, b = Vector(a), Vector(b)
    o.location = (a + b) / 2
    o.scale = (1, 1, max((b - a).length, 0.001))
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = (b - a).to_track_quat("Z", "Y")
    return o

def rod(a, b, radius, colour, **how):
    return between(tube(radius, 1.0, (0, 0, 0), colour, **how), a, b)

def words(text, at, size, colour, glow=0.0, lie=False):
    curve = bpy.data.curves.new("t", "FONT")
    curve.body, curve.size, curve.align_x, curve.align_y = text, size, "CENTER", "CENTER"
    curve.extrude = size * 0.08
    curve.materials.append(mat(colour, glow=glow))
    o = bpy.data.objects.new("t", curve)
    o.location = at
    o.rotation_euler = (0 if lie else math.radians(90), 0, 0)
    return link(o)

def group(parts, at=(0, 0, 0)):
    """Parents parts to an empty at `at` so they move together."""
    root = link(bpy.data.objects.new("g", None))
    root.location = at
    for p in parts:
        p.parent = root
        p.location = Vector(p.location) - Vector(at)
    return root

SKIN, SHIRT, PANTS, HAT = (226, 184, 146), (130, 178, 214), (112, 98, 72), (240, 188, 52)

STRIDE = 1.2          # ground covered by one full cycle of two steps


class Man:
    """A jointed figure: hips, knees and shoulders turn, so it walks instead of sliding."""

    def __init__(self, at, shirt=SHIRT, hat=HAT):
        x, y, z = at
        self.legs, self.knees, self.arms = [], [], []
        parts = []
        for side in (-1, 1):
            lx, ax = x + side * 0.12, x + side * 0.31
            shin = [box((0.14, 0.15, 0.34), (lx, y, z + 0.22), PANTS, bevel=0.06),
                    box((0.17, 0.28, 0.1), (lx, y - 0.06, z + 0.06), (40, 36, 34), bevel=0.04)]
            knee = group(shin, (lx, y, z + 0.38))
            hip = group([box((0.16, 0.17, 0.34), (lx, y, z + 0.52), PANTS, bevel=0.06), knee], (lx, y, z + 0.68))
            arm = group([box((0.11, 0.12, 0.52), (ax, y, z + 0.99), shirt, bevel=0.05),
                         ball(0.065, (ax, y, z + 0.69), SKIN)], (ax, y, z + 1.22))
            self.legs.append(hip); self.knees.append(knee); self.arms.append(arm)
            parts += [hip, arm]
        parts += [box((0.46, 0.24, 0.6), (x, y, z + 0.97), shirt, bevel=0.1), ball(0.19, (x, y, z + 1.5), SKIN),
                  ]
        if hat:
            parts += [tube(0.27, 0.035, (x, y, z + 1.64), hat), ball(0.17, (x, y, z + 1.66), hat)]
        else:
            parts += [ball(0.18, (x, y + 0.04, z + 1.58), (58, 42, 34))]  # hair
        parts += [ball(0.024, (x + side * 0.065, y - 0.178, z + 1.52), (30, 24, 22)) for side in (-1, 1)]
        self.root = group(parts, at)

    def pose(self, phase=0.0, stride=0.0, left=0.0, right=0.0, breathe=0.0):
        """Legs follow `phase` scaled by `stride`; arms swing with them plus what is asked."""
        for i, (leg, knee, arm) in enumerate(zip(self.legs, self.knees, self.arms)):
            p = phase + i * math.pi
            leg.rotation_euler.x = -0.55 * math.sin(p) * stride
            knee.rotation_euler.x = 0.95 * max(0.0, math.cos(p)) * stride
            side = (left, right)[i]
            arm.rotation_euler.x = 0.5 * math.sin(p) * stride - side
            arm.rotation_euler.y = (0.05 if i == 0 else -0.05) * breathe

    def walk(self, path, t, speed=1.5, ground=None, t0=0.0, arms=None):
        """Walks the points of `path` from second `t0`; stands at the end. Returns True while moving."""
        points = [Vector(p) for p in path]
        gone = max(0.0, t - t0) * speed
        left, where, heading = gone, points[0], points[1] - points[0]
        walked, moving = 0.0, False
        for a, b in zip(points, points[1:]):
            length = (b - a).length
            heading = b - a
            if left < length:
                where, walked, moving = a.lerp(b, left / length), walked + left, t > t0
                break
            left, walked, where = left - length, walked + length, b
        phase = math.tau * walked / STRIDE
        z = ground(where.x, where.y) if ground else where.z
        self.root.location = (where.x, where.y, z + (0.04 * abs(math.cos(phase)) if moving else 0.012 * math.sin(t * 3)))
        facing = math.atan2(heading.x, -heading.y)
        # Standing, it turns back toward the viewer.
        settle = 0.0 if moving else ease((left) / (speed * 0.4)) if gone > 0 else 1.0
        self.root.rotation_euler.z = facing * (1 - settle)
        extra = arms or (0.0, 0.0)
        self.pose(phase, 1.0 if moving else 0.0, extra[0], extra[1], math.sin(t * 3))
        return moving


def tree(at, s=1.0):
    x, y, z = at
    tube(0.12 * s, 1.5 * s, (x, y, z + 0.75 * s), (112, 84, 56))
    for _ in range(7):
        ball(random.uniform(0.32, 0.52) * s,
             (x + random.uniform(-0.45, 0.45) * s, y + random.uniform(-0.3, 0.3) * s, z + (1.7 + random.uniform(-0.25, 0.5)) * s),
             random.choice([(76, 132, 62), (96, 150, 66), (62, 114, 58)]))

def terrain(x0, height, colour, wide=34, near=-9, far=26, step=0.5):
    nx, ny = int(wide / step) + 1, int((far - near) / step) + 1
    v = [(x0 - wide / 2 + i * step, near + j * step, height(-wide / 2 + i * step, near + j * step))
         for j in range(ny) for i in range(nx)]
    f = [(j * nx + i, j * nx + i + 1, (j + 1) * nx + i + 1, (j + 1) * nx + i)
         for j in range(ny - 1) for i in range(nx - 1)]
    return obj(v, f, colour, smooth=True)

LAYERS = [(0.0, 0.35, (139, 98, 62)), (0.35, 1.8, (170, 122, 80)), (1.8, 3.3, (126, 88, 60)),
          (3.3, 4.8, (150, 106, 74)), (4.8, 9.0, (92, 74, 62))]

def cut_ground(x0, grass=(150, 160, 82), pebbles=260):
    """Ground cut open at y = 0: layers below, a surface behind."""
    for top, bottom, colour in LAYERS:
        box((30, 8, bottom - top), (x0, 4, -(top + bottom) / 2), colour, bevel=0.015)
    box((30, 20, 0.08), (x0, 10.0, 0.0), grass, bevel=0)
    for _ in range(pebbles):
        ball(random.uniform(0.02, 0.07), (x0 + random.uniform(-7, 7), -0.01, random.uniform(-7.5, -0.15)),
             random.choice([(105, 76, 52), (186, 150, 112), (110, 100, 92)]))

def ease(x):
    x = max(0.0, min(1.0, x))
    return x * x * (3 - 2 * x)

def pop(x):
    """Grows past its size and settles."""
    x = max(0.0, min(1.0, x))
    return 0.0 if x == 0 else ease(x) * (1 + 0.28 * math.sin(math.pi * x))

def sky_and_sun():
    scene = bpy.context.scene
    world = scene.world = bpy.data.worlds.new("sky")
    world.use_nodes = True
    nodes, links = world.node_tree.nodes, world.node_tree.links
    coords, split, ramp = nodes.new("ShaderNodeTexCoord"), nodes.new("ShaderNodeSeparateXYZ"), nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[0].color = 0.0, lin((200, 224, 240))
    ramp.color_ramp.elements[1].position, ramp.color_ramp.elements[1].color = 0.4, lin((62, 128, 206))
    links.new(coords.outputs["Generated"], split.inputs[0])
    links.new(split.outputs["Z"], ramp.inputs[0])
    links.new(ramp.outputs[0], nodes["Background"].inputs[0])
    nodes["Background"].inputs[1].default_value = 0.75
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.color, sun.data.angle = 3.4, (1.0, 0.93, 0.82), math.radians(3)
    sun.rotation_euler = (math.radians(42), math.radians(-28), 0)
    link(sun)

def sky_tone(strength=None, sun=None, tint=None):
    """How bright the sky and the sun are: the default is a clear day; storms and nights dim both."""
    strength = TONE[0] if strength is None else strength
    sun = TONE[1] if sun is None else sun
    tint = TONE[2] if tint is None else tint
    bpy.context.scene.world.node_tree.nodes["Background"].inputs[1].default_value = strength
    light = bpy.data.objects["sun"].data
    light.energy, light.color = sun, tint

def cloud(at):
    x, y, z = at
    parts = [ball(r, (x + dx, y, z + dz), (246, 248, 252), glow=0.12)
             for dx, dz, r in ((0, 0.1, 0.55), (-0.55, -0.05, 0.38), (0.55, -0.08, 0.42), (0.15, 0.4, 0.34))]
    return group(parts, at)
