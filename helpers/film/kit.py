"""Blender-side kit for scripted explainer films: assets by name, characters, custom builders, look, camera.

Run inside Blender (`blender -b -P render_spec.py -- ...`). Nothing here runs code from a spec: a spec only
names things in the registries below.
"""
import glob
import math
import os

import bpy
from mathutils import Matrix, Vector

ASSETS = os.environ.get("SANGGAR_ASSETS", os.path.expanduser("~/Documents/Projects_/sanggar-assets"))
UNIT = 1.0          # one Kenney city tile is one unit (about 12 m); everything is sized against it
PERSON_H = 0.30     # a person is drawn bigger than life so faces and gestures read in a portrait frame
ANIM_FILE = "quaternius/anim/Universal Animation Library[Standard]/Unreal-Godot/UAL1_Standard.glb"
BODY_FILE = "quaternius/base/Universal Base Characters[Standard]/Base Characters/Godot - UE/%s_FullBody.gltf"
HAIR_DIR = "quaternius/base/Universal Base Characters[Standard]/Hairstyles/Rigged to Head Bone/glTF (Godot -Unreal)/"

# name -> (size rule). "len" scales the longest horizontal side to that many units, "h" the height, none keeps the file's size.
SIZES = {
    "taxi": ("len", 0.40), "sedan": ("len", 0.40), "suv": ("len", 0.42), "van": ("len", 0.44), "truck": ("len", 0.55),
    "ambulance": ("len", 0.5), "garbage-truck": ("len", 0.55), "tractor-shovel": ("len", 0.5), "delivery-flat": ("len", 0.5),
}
TRAIN_LEN = 1.0


def _index():
    found = {}
    for path in glob.glob(ASSETS + "/kenney/**/*.glb", recursive=True):
        found.setdefault(os.path.basename(path)[:-4], path)
    return found


INDEX = _index()
_ANIM = {}


def names(prefix=""):
    """Every asset name a spec may use (file names without extension)."""
    return sorted(n for n in INDEX if n.startswith(prefix))


# ---------- scene basics ----------

def fresh(fps=20, size=(540, 960)):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    _ANIM.clear()
    sc = bpy.context.scene
    sc.render.resolution_x, sc.render.resolution_y = size
    sc.render.fps = fps
    sc.render.engine = "BLENDER_EEVEE"
    sc.view_settings.view_transform = "Standard"
    return sc


def solid(name, rgb, rough=0.7, emit=0.0, alpha=1.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*rgb[:3], 1)
    b.inputs["Roughness"].default_value = rough
    if emit:
        b.inputs["Emission Color"].default_value = (*rgb[:3], 1)
        b.inputs["Emission Strength"].default_value = emit
    if alpha < 1:
        b.inputs["Alpha"].default_value = alpha
        m.surface_render_method = "BLENDED"
    return m


def empty(name="r"):
    o = bpy.data.objects.new(name, None)
    bpy.context.scene.collection.objects.link(o)
    return o


def link(o):
    bpy.context.scene.collection.objects.link(o)
    return o


def mesh_obj(name, verts, faces, mat):
    me = bpy.data.meshes.new(name)
    me.from_pydata(verts, [], faces)
    me.update()
    o = bpy.data.objects.new(name, me)
    o.data.materials.append(mat)
    return link(o)


def box(size, at, mat, rot=(0, 0, 0), parent=None):
    sx, sy, sz = size
    v = [(x * sx / 2, y * sy / 2, z * sz / 2) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]
    f = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    o = mesh_obj("box", v, f, mat)
    o.location, o.rotation_euler = at, rot
    if parent:
        o.parent = parent
    return o


def cyl(radius, length, at, mat, axis="x", sides=32, parent=None, open_front=False):
    """A cylinder along `axis`; `open_front` removes the half facing -y so its inside shows (a cutaway)."""
    import bmesh
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=sides, radius1=radius, radius2=radius, depth=length)
    if open_front:
        doomed = [f for f in bm.faces if f.calc_center_median().y < -0.001 or (abs(f.normal.z) > 0.9 and False)]
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if abs(f.normal.z) > 0.99] + [f for f in doomed if abs(f.normal.z) <= 0.99], context="FACES")
    me = bpy.data.meshes.new("cyl")
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new("cyl", me)
    o.data.materials.append(mat)
    link(o)
    o.location = at
    o.rotation_euler = {"x": (0, math.pi / 2, 0), "y": (math.pi / 2, 0, 0), "z": (0, 0, 0)}[axis]
    if parent:
        o.parent = parent
    return o


def ball(radius, at, mat, parent=None):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=radius, location=at, segments=24, ring_count=12)
    o = bpy.context.object
    o.data.materials.append(mat)
    if parent:
        o.parent = parent
    return o


# ---------- assets ----------

def _bounds(objs):
    pts = [o.matrix_world @ Vector(c) for o in objs if o.type == "MESH" for c in o.bound_box]
    lo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    hi = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    return lo, hi


def load_file(path):
    before = set(bpy.data.objects)
    if path.endswith(".gltf") or path.endswith(".glb"):
        bpy.ops.import_scene.gltf(filepath=path)
    return [o for o in bpy.data.objects if o not in before]


def place(name, at=(0, 0, 0), rot=0.0, size=None, tint=None, parent=None):
    """An asset by file name. `size` = target longest side (units); `rot` in degrees about z; `tint` recolours it."""
    if name not in INDEX:
        raise KeyError("unknown asset: " + name)
    new = load_file(INDEX[name])
    root = empty(name)
    for o in new:
        if o.parent is None:
            o.parent = root
    bpy.context.view_layer.update()
    rule = SIZES.get(name) if size is None else ("len", size)
    if name.startswith("train-") and size is None:
        rule = ("len", TRAIN_LEN)
    if rule:
        lo, hi = _bounds(new)
        d = hi - lo
        ref = max(d.x, d.y) if rule[0] == "len" else d.z
        if ref > 0:
            root.scale = (rule[1] / ref,) * 3
    root.location, root.rotation_euler.z = at, math.radians(rot)
    if tint:
        recolour(new, tint)
    if parent:
        root.parent = parent
    return root


def recolour(objs, rgb):
    for o in objs:
        if o.type == "MESH":
            for i, _ in enumerate(o.data.materials):
                m = o.data.materials[i].copy()
                m.use_nodes = True
                b = m.node_tree.nodes.get("Principled BSDF")
                if b:
                    for l in list(b.inputs["Base Color"].links):
                        m.node_tree.links.remove(l)
                    b.inputs["Base Color"].default_value = (*rgb[:3], 1)
                o.data.materials[i] = m


# ---------- people ----------

def _actions():
    if not _ANIM:
        for o in load_file(os.path.join(ASSETS, ANIM_FILE)):   # keep the actions, drop the carrier
            bpy.data.objects.remove(o)
        for a in bpy.data.actions:
            a.use_fake_user = True
            _ANIM[a.name] = a
    return _ANIM


def dress(body, shirt, pants, skin, sleeve=0.48, vest=None, tie=None, shoes=(0.08, 0.08, 0.09)):
    m = bpy.data.materials.new("dressed")
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    out, bs = nt.nodes.new("ShaderNodeOutputMaterial"), nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bs.outputs[0], out.inputs[0])
    bs.inputs["Roughness"].default_value = 0.7
    sp = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(nt.nodes.new("ShaderNodeTexCoord").outputs["Object"], sp.inputs[0])

    def m_(op, a, b=None):
        n = nt.nodes.new("ShaderNodeMath")
        n.operation = op
        for i, x in enumerate((a, b)):
            if x is None:
                continue
            if isinstance(x, (int, float)):
                n.inputs[i].default_value = x
            else:
                nt.links.new(x, n.inputs[i])
        return n.outputs[0]

    z, ax = sp.outputs[2], m_("ABSOLUTE", sp.outputs[0])
    shirtm = m_("MULTIPLY", m_("MULTIPLY", m_("GREATER_THAN", z, 0.95), m_("LESS_THAN", z, 1.5)), m_("LESS_THAN", ax, sleeve))
    pantsm = m_("MULTIPLY", m_("MULTIPLY", m_("LESS_THAN", z, 0.96), m_("GREATER_THAN", z, 0.11)), m_("LESS_THAN", ax, 0.25))     # legs only: hands hanging at the hips stay skin
    shoem = m_("LESS_THAN", z, 0.11)

    def mix(a, b, f):
        n = nt.nodes.new("ShaderNodeMix")
        n.data_type = "RGBA"
        nt.links.new(f, n.inputs[0])
        if isinstance(a, tuple):
            n.inputs[6].default_value = (*a[:3], 1)
        else:
            nt.links.new(a, n.inputs[6])
        n.inputs[7].default_value = (*b[:3], 1)
        return n.outputs[2]

    c = mix(skin, shirt, shirtm)
    front = m_("LESS_THAN", sp.outputs[1], 0.0)                     # the body faces -y
    if vest:                                                        # a white shirt showing between the lapels
        vm = m_("MULTIPLY", m_("MULTIPLY", m_("GREATER_THAN", z, 1.12), m_("LESS_THAN", z, 1.43)), m_("MULTIPLY", m_("LESS_THAN", ax, 0.07), front))
        c = mix(c, vest, vm)
    if tie:
        tm = m_("MULTIPLY", m_("MULTIPLY", m_("GREATER_THAN", z, 1.08), m_("LESS_THAN", z, 1.40)), m_("MULTIPLY", m_("LESS_THAN", ax, 0.02), front))
        c = mix(c, tie, tm)
    c = mix(c, pants, pantsm)
    c = mix(c, shoes, shoem)
    nt.links.new(c, bs.inputs["Base Color"])
    body.data.materials.clear()
    body.data.materials.append(m)


FACES = os.path.expanduser(os.environ.get("SANGGAR_FACES", "~/Documents/Projects_/sanggar-assets/faces"))
ANIME = False            # set by the renderer from the spec's "look"
HEAD_C, HEAD_R = (0.0, 0.0, 1.73), (0.135, 0.125, 0.16)       # centre and radii of the anime head in body space (metres)


def _skin_head(skin, expr, iris):
    """The head material: skin colour with the drawn face (eyes, brows, nose, mouth, blush) laid over the front only."""
    m = bpy.data.materials.new("anime_head")
    m.use_nodes = True
    nt = m.node_tree
    bs = nt.nodes["Principled BSDF"]
    bs.inputs["Roughness"].default_value = 0.8
    cx, cy, cz = HEAD_C
    rx, ry, rz = HEAD_R
    coord = nt.nodes.new("ShaderNodeTexCoord")
    mp = nt.nodes.new("ShaderNodeMapping")
    mp.vector_type = "POINT"
    mp.inputs["Location"].default_value = (-cx / (2 * rx) + 0.5, -cy, -(cz - rz) / (2 * rz))
    mp.inputs["Scale"].default_value = (1 / (2 * rx), 1.0, 1 / (2 * rz))
    nt.links.new(coord.outputs["Object"], mp.inputs[0])
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(mp.outputs[0], sep.inputs[0])
    comb = nt.nodes.new("ShaderNodeCombineXYZ")
    nt.links.new(sep.outputs[0], comb.inputs[0])
    nt.links.new(sep.outputs[2], comb.inputs[1])
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = bpy.data.images.load(os.path.join(FACES, "face_%s_%s.png" % (expr, iris)), check_existing=True)
    tex.extension = "CLIP"
    nt.links.new(comb.outputs[0], tex.inputs[0])
    front = nt.nodes.new("ShaderNodeMath")                     # only the front of the head carries the face
    front.operation = "LESS_THAN"
    nt.links.new(sep.outputs[1], front.inputs[0])
    front.inputs[1].default_value = 0.0
    k = nt.nodes.new("ShaderNodeMath")
    k.operation = "MULTIPLY"
    nt.links.new(tex.outputs["Alpha"], k.inputs[0])
    nt.links.new(front.outputs[0], k.inputs[1])
    mix = nt.nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    nt.links.new(k.outputs[0], mix.inputs[0])
    mix.inputs[6].default_value = (*skin[:3], 1)
    nt.links.new(tex.outputs["Color"], mix.inputs[7])
    nt.links.new(mix.outputs[2], bs.inputs["Base Color"])
    return m


def _skin_it(ob, arm, group="Head"):
    """Glue a mesh (modelled in body space) to a bone: all its vertices follow it, through the armature."""
    vg = ob.vertex_groups.new(name=group)
    vg.add(list(range(len(ob.data.vertices))), 1.0, "REPLACE")
    md = ob.modifiers.new("arm", "ARMATURE")
    md.object = arm
    ob.parent = arm
    ob.matrix_parent_inverse = Matrix.Identity(4)


def anime_head(arm, body, skin, hair_rgb, hair="short", expr="neutral", iris="brown"):
    """Swaps the realistic head for an anime one: the body's head vertices are cut away, a taller ellipsoid head with a pointed chin and a
    drawn face takes their place (on the head bone), and hair is built from tapered locks. All of it is code; nothing is imported."""
    import bmesh
    cx, cy, cz = HEAD_C
    rx, ry, rz = HEAD_R
    # 1. cut the realistic head out of the body
    hg = body.vertex_groups.get("Head")
    bm = bmesh.new()
    bm.from_mesh(body.data)
    lay = bm.verts.layers.deform.verify()
    gone = [v for v in bm.verts if v[lay].get(hg.index, 0) > 0.5 and v.co.z > 1.6] if hg else []
    bmesh.ops.delete(bm, geom=gone, context="VERTS")
    bm.to_mesh(body.data)
    bm.free()
    # 2. the head: a sphere stretched to anime proportions, chin pulled to a point
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=40, v_segments=24, radius=1.0)
    for v in bm.verts:
        x, y, z = v.co
        if z < 0:
            t = (-z) ** 1.4
            x, y = x * (1 - 0.42 * t), y * (1 - 0.25 * t)
        v.co = (cx + x * rx, cy + y * ry, cz + z * rz)
    for f in bm.faces:
        f.smooth = True
    me = bpy.data.meshes.new("anime_head")
    bm.to_mesh(me)
    bm.free()
    head = bpy.data.objects.new("anime_head", me)
    link(head)
    me.materials.append(_skin_head(skin, expr, iris))
    _skin_it(head, arm)
    # 3. hair
    parts = _hair_parts(hair)
    hm = solid("hair", hair_rgb, 0.6)
    hair_obj = None
    for o in parts:
        o.data.materials.append(hm)
        for f in o.data.polygons:
            f.use_smooth = True
        hair_obj = o if hair_obj is None else hair_obj
    if len(parts) > 1:
        bpy.ops.object.select_all(action="DESELECT")
        for o in parts:
            o.select_set(True)
        bpy.context.view_layer.objects.active = parts[0]
        bpy.ops.object.join()
        hair_obj = bpy.context.view_layer.objects.active
    _skin_it(hair_obj, arm)
    return head, hair_obj


def _lock(base, to, radius, name="lock"):
    """One tapered lock of hair from `base` to a point `to` (a cone that ends in a point), made in body space."""
    import bmesh
    d = Vector(to) - Vector(base)
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=10, radius1=radius, radius2=0.0, depth=d.length)
    bmesh.ops.translate(bm, verts=bm.verts, vec=(0, 0, d.length / 2))
    rot = Vector((0, 0, 1)).rotation_difference(d.normalized()).to_matrix().to_4x4()
    bmesh.ops.transform(bm, matrix=Matrix.Translation(base) @ rot, verts=bm.verts)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    link(o)
    return o


def _hair_parts(style):
    """Hair as separate meshes (later joined): a cap over the skull that leaves the face open, a fringe of locks, side locks, and a
    longer curtain or a bun for some styles. Coordinates are body space; the head ellipsoid is HEAD_C / HEAD_R."""
    import bmesh
    cx, cy, cz = HEAD_C
    rx, ry, rz = HEAD_R
    out = []
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=36, v_segments=22, radius=1.0)
    gone = []
    low = -0.15 if style in ("long", "bob") else 0.15
    for v in bm.verts:
        x, y, z = v.co
        if (y < -0.25 and z < 0.55) or z < low:          # open the face, and the neck side for short styles
            gone.append(v)
    bmesh.ops.delete(bm, geom=gone, context="VERTS")
    for v in bm.verts:
        v.co = (cx + v.co.x * rx * 1.09, cy + 0.012 + v.co.y * ry * 1.10, cz + 0.006 + v.co.z * rz * 1.08)
    me = bpy.data.meshes.new("cap")
    bm.to_mesh(me)
    bm.free()
    cap = bpy.data.objects.new("cap", me)
    link(cap)
    sol = cap.modifiers.new("thick", "SOLIDIFY")
    sol.thickness = 0.006
    out.append(cap)
    # fringe: locks along the hairline, pointing down and a little forward
    n = 9
    for i in range(n):
        t = (i / (n - 1)) * 2 - 1                          # -1 .. 1
        x = t * rx * 0.88
        yy = cy - ry * math.sqrt(max(0.0, 1 - (x / (rx * 1.05)) ** 2)) * 0.9
        zt = cz + rz * 0.80 - abs(t) * 0.015
        length = 0.05 - 0.018 * abs(t) + (0.008 if i % 2 else 0)
        out.append(_lock((x, yy - 0.004, zt), (x * 1.04 + 0.01 * t, yy - 0.015, zt - length), 0.022))
    for sgn in (-1, 1):                                    # side locks in front of the ears
        out.append(_lock((sgn * rx * 0.98, cy - 0.03, cz + 0.02), (sgn * rx * 1.02, cy - 0.045, cz - 0.07), 0.024))
    if style in ("long", "bob"):
        drop = 0.30 if style == "long" else 0.14
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=24, v_segments=14, radius=1.0)
        for v in bm.verts:
            v.co = (cx + v.co.x * rx * 1.05, cy + ry * 0.55 + v.co.y * 0.045, cz - drop / 2 + 0.02 + v.co.z * (rz * 0.6 + drop / 2))
        me = bpy.data.meshes.new("curtain")
        bm.to_mesh(me)
        bm.free()
        o = bpy.data.objects.new("curtain", me)
        link(o)
        out.append(o)
        for sgn in (-1, 1):
            out.append(_lock((sgn * rx * 1.0, cy - 0.02, cz - 0.01), (sgn * rx * 1.05, cy - 0.01, cz - drop - 0.06), 0.03))
    if style == "bun":
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=18, v_segments=12, radius=0.05)
        bmesh.ops.translate(bm, verts=bm.verts, vec=(cx, cy + ry * 0.55, cz + rz * 1.05))
        me = bpy.data.meshes.new("bun")
        bm.to_mesh(me)
        bm.free()
        o = bpy.data.objects.new("bun", me)
        link(o)
        out.append(o)
    return out


def person(at=(0, 0, 0), rot=0.0, shirt=(0.2, 0.45, 0.85), pants=(0.15, 0.2, 0.35), skin=(0.78, 0.55, 0.4),
           hair="Hair_SimpleParted", hair_rgb=(0.05, 0.04, 0.04), anim="Idle_Loop", sex="Male", height=PERSON_H, t0=0.0, face=None,
           style="kemeja", carry=None, anime=None, expr="neutral", iris="brown", hair_style="short", carry_rgb=(0.15, 0.15, 0.2), tie_rgb=(0.7, 0.12, 0.15), shoes=(0.1, 0.1, 0.12)):
    """A rigged person doing a library animation. `face` = an (x, y) point the person looks toward; it overrides `rot`.
    `style`: casual (short sleeves, jeans), kemeja (long sleeves, trousers) or suit (jacket, white shirt, tie, trousers).
    `carry`: ransel (backpack), buku (a book in the hand), tas_kerja (briefcase), tas_tangan (handbag) or None."""
    if face is not None:
        rot = math.degrees(math.atan2(face[0] - at[0], -(face[1] - at[1])))
    new = load_file(os.path.join(ASSETS, BODY_FILE % ("Superhero_" + sex)))
    arm = next(o for o in new if o.type == "ARMATURE")
    body = next(o for o in new if o.type == "MESH" and o.name.lower().startswith("superhero"))
    for o in new:
        if o.name.startswith("Icosphere"):
            bpy.data.objects.remove(o)
    look = STYLES.get(style, STYLES['kemeja'])
    dress(body, shirt, pants, skin, look['sleeve'], (0.95, 0.95, 0.95) if look['vest'] else None, tie_rgb if look['vest'] else None, shoes)
    for o in load_file(os.path.join(ASSETS, HAIR_DIR + hair + ".gltf")):
        if o.type == "MESH":
            for md in o.modifiers:
                if md.type == "ARMATURE":
                    md.object = arm
            for mt in o.data.materials:
                bs = mt.node_tree.nodes.get("Principled BSDF")
                if bs:
                    for l in list(bs.inputs["Base Color"].links):
                        mt.node_tree.links.remove(l)
                    bs.inputs["Base Color"].default_value = (*hair_rgb, 1)
            o.parent = arm
            o.matrix_parent_inverse = Matrix.Identity(4)
            o.location, o.rotation_euler, o.scale = (0, 0, 0), (0, 0, 0), (1, 1, 1)
        elif o.type == "ARMATURE":
            bpy.data.objects.remove(o)
    if anime is None:
        anime = ANIME
    if anime:
        for o in list(bpy.data.objects):                       # the library hair belongs to the realistic head
            if o.name.startswith("Hair_") or o.name in ("Eyes", "Eyebrows"):
                if o.parent == arm:
                    bpy.data.objects.remove(o)
        anime_head(arm, body, skin, hair_rgb, hair_style if hair_style != "short" or sex == "Male" else "long", expr, iris)
    root = empty("person")
    arm.parent = root
    root.location, root.rotation_euler.z, root.scale = at, math.radians(rot), (height / 1.82,) * 3
    set_action(arm, anim, t0)
    if carry:
        bpy.context.view_layer.update()
        _carry(root, arm, carry, carry_rgb)
    return root, arm


STYLES = {"casual": {"sleeve": 0.30, "vest": False}, "kemeja": {"sleeve": 0.48, "vest": False}, "suit": {"sleeve": 0.48, "vest": True}}


def _hang(root, arm, bone, part, world):
    """Parks `part` at the world matrix `world` and glues it to a bone so it moves with the animation."""
    part.matrix_world = world
    b = arm.pose.bones[bone]
    parent = arm.matrix_world @ b.matrix @ Matrix.Translation((0, b.length, 0))
    part.parent, part.parent_type, part.parent_bone = arm, "BONE", bone
    part.matrix_parent_inverse = parent.inverted()
    part.matrix_basis = world


def _carry(root, arm, what, rgb):
    """Things people carry, in body metres (the person root scales them): the backpack sits on the back (+y), a book, a briefcase or a handbag hangs in the right hand."""
    mat = solid("carry", rgb, 0.8)
    strap = solid("strap", tuple(c * 0.5 for c in rgb), 0.9)
    base = root.matrix_world

    def at(x, y, z):
        return base @ Matrix.Translation((x, y, z))

    if what == "ransel":
        _hang(root, arm, "spine_03", box((0.30, 0.15, 0.40), (0, 0, 0), mat), at(0, 0.14, 1.24))
        _hang(root, arm, "spine_03", box((0.24, 0.03, 0.16), (0, 0, 0), strap), at(0, 0.23, 1.14))
        for x in (-0.095, 0.095):
            _hang(root, arm, "spine_03", box((0.035, 0.03, 0.34), (0, 0, 0), strap), at(x, -0.115, 1.27))
            _hang(root, arm, "spine_03", box((0.035, 0.26, 0.025), (0, 0, 0), strap), at(x, 0.01, 1.455))
    else:
        hand = arm.matrix_world @ arm.pose.bones["hand_r"].head
        size = {"buku": (0.20, 0.035, 0.27), "tas_kerja": (0.36, 0.10, 0.27), "tas_tangan": (0.24, 0.08, 0.19)}[what]
        drop = {"buku": 0.02, "tas_kerja": 0.15, "tas_tangan": 0.10}[what]
        w = Matrix.LocRotScale(hand + kit_vec((0, 0, -drop * root.scale[0])), root.rotation_euler, root.scale)
        _hang(root, arm, "hand_r", box(size, (0, 0, 0), mat if what != "buku" else solid("book", (0.9, 0.85, 0.7), 0.9)), w)
        if what == "buku":
            _hang(root, arm, "hand_r", box((0.205, 0.04, 0.275), (0, 0, 0), solid("cover", rgb, 0.8)), w @ Matrix.Translation((0, 0, 0)))


def kit_vec(t):
    return Vector(t)


def set_action(arm, name, t0=0.0):
    """Plays a library loop on the rig, started `t0` seconds into the loop so a crowd does not move in step.
    (The glTF importer already converts the clip's seconds to scene frames, so it runs at real speed at any fps.)"""
    act = _actions()[name]
    fps = bpy.context.scene.render.fps
    ad = arm.animation_data_create()
    ad.action = None
    for track in list(ad.nla_tracks):
        ad.nla_tracks.remove(track)
    strip = ad.nla_tracks.new().strips.new(name, 1, act)
    if act.slots:
        strip.action_slot = act.slots[0]
    strip.repeat = 80
    strip.frame_start_ui = 1 - t0 * fps
    arm["t0"] = t0


def move(o, to, frames, f0=1, smooth=False):
    """Moves any object from where it is to `to` over `frames` (steady speed unless `smooth`)."""
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "BEZIER" if smooth else "LINEAR"
    o.keyframe_insert("location", frame=f0)
    o.location = to
    o.keyframe_insert("location", frame=f0 + frames)


def spin(o, axis, turns, frames, f0=1):
    """Turns an object `turns` full turns about an axis (0 x, 1 y, 2 z) at a steady rate."""
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"
    o.keyframe_insert("rotation_euler", index=axis, frame=f0)
    o.rotation_euler[axis] += math.tau * turns
    o.keyframe_insert("rotation_euler", index=axis, frame=f0 + frames)


# ---------- builders ----------

GREY, DARK, WHITE = (0.55, 0.57, 0.6), (0.12, 0.12, 0.14), (0.95, 0.95, 0.93)
BLUE, RED, YELLOW, ORANGE, GREEN = (0.2, 0.45, 0.85), (0.85, 0.2, 0.18), (1.0, 0.8, 0.15), (0.95, 0.5, 0.12), (0.3, 0.65, 0.35)
SOIL, GLASS = (0.45, 0.3, 0.2), (0.55, 0.78, 0.95)


def ground(color=(0.42, 0.58, 0.38), size=60, z=-0.005):
    bpy.ops.mesh.primitive_plane_add(size=size, location=(0, 0, z))
    o = bpy.context.object
    o.name = "ground"
    o.data.materials.append(solid("ground", color, 0.95))
    return o


def label(text, at, size=0.25, color=WHITE, extrude=0.03, face=None, rot=(math.pi / 2, 0, 0)):
    """3D text. Letters come from Blender's font, so what is written is exactly what a spec says."""
    c = bpy.data.curves.new("txt", "FONT")
    c.body, c.size, c.extrude, c.align_x = text, size, extrude, "CENTER"
    c.bevel_depth = 0.004
    o = bpy.data.objects.new("label", c)
    o.data.materials.append(solid("lab", color, 0.5))
    link(o)
    o.location, o.rotation_euler = at, rot
    if face is not None:
        t = o.constraints.new("TRACK_TO")
        t.target, t.track_axis, t.up_axis = face, "TRACK_Z", "UP_Y"
    return o


_NARROW, _WIDE = set("IJ1.,:!'"), set("MW")


def typewriter(text, at, size, color, start, per_char, rot=(math.pi / 2, 0, 0), parent=None):
    """3D text that appears letter by letter: each letter pops in (scale 0 -> 1) `per_char` seconds after the last, from `start` seconds.
    Returns the seconds when the last letter is in. Letter spacing follows rough font widths so the word looks set, not stacked."""
    fps = bpy.context.scene.render.fps
    adv = [size * (0.34 if c in _NARROW else 0.95 if c in _WIDE else 0.7 if c != " " else 0.42) for c in text]
    x = at[0] - sum(adv) / 2
    t = start
    for ch, a in zip(text, adv):
        if ch != " ":
            o = label(ch, (x + a / 2, at[1], at[2]), size, color, rot=rot)
            if parent:
                o.parent = parent
            f = 1 + round(t * fps)
            bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"
            o.scale = (0.001, 0.001, 0.001)
            o.keyframe_insert("scale", frame=1)
            o.keyframe_insert("scale", frame=max(1, f - 1))
            o.scale = (1.25, 1.25, 1.25)
            o.keyframe_insert("scale", frame=f + 2)
            o.scale = (1, 1, 1)
            o.keyframe_insert("scale", frame=f + 5)
        x += a
        t += per_char
    return t


def note(title=("CATATAN", "PENTING"), word="RENCANA", small=("BELUM ADA", "YANG SELESAI", "DIBANGUN"), at=(0, 0, 0)):
    """A pinned paper note on a wall. The title is printed, then `word` types in letter by letter, then the small lines."""
    r = empty("note")
    box((6.0, 0.05, 4.0), (0, 0.2, 1.0), solid("wall", (0.93, 0.9, 0.84), 0.9), parent=r)                      # wall
    paper = box((1.9, 0.03, 2.5), (0, 0, 1.0), solid("paper", (1.0, 0.93, 0.55), 0.8), rot=(0, math.radians(1.2), 0), parent=r)
    box((1.9, 0.034, 0.22), (0, -0.004, 2.1), solid("band", (0.9, 0.3, 0.25), 0.6), parent=r)                      # red header strip
    for sx in (-0.75, 0.75):                                                                                       # tape
        box((0.34, 0.034, 0.1), (sx, -0.012, 2.22), solid("tape", (0.95, 0.95, 0.9), 0.5, alpha=0.8), rot=(0, math.radians(sx * 10), 0), parent=r)
    typewriter(title[0], (0, -0.03, 1.8), 0.17, (0.12, 0.12, 0.15), 0.0, 0.0, parent=r)
    typewriter(title[1], (0, -0.03, 1.58), 0.17, (0.12, 0.12, 0.15), 0.0, 0.0, parent=r)
    box((1.5, 0.02, 0.012), (0, -0.02, 1.42), solid("rule", (0.2, 0.2, 0.25), 0.6), parent=r)
    t = typewriter(word, (0, -0.03, 0.98), 0.3, (0.85, 0.12, 0.12), 0.5, 0.2, parent=r)
    t += 0.4
    for i, line in enumerate(small):
        t = typewriter(line, (0, -0.03, 0.5 - i * 0.2), 0.13, (0.15, 0.15, 0.2), t, 0.07, parent=r) + 0.15
    r.location = at
    return r


def _lattice(r, mat, p0, p1, width, bars=6):
    """A truss between two points (x along the span): two chords and zig-zag diagonals, the look of a crane arm or mast."""
    x0, y0, z0 = p0
    x1, y1, z1 = p1
    for dz in (0, width):
        box((abs(x1 - x0) + 0.01, 0.012, 0.012), ((x0 + x1) / 2, y0, z0 + dz), mat, parent=r)
    step = (x1 - x0) / bars
    for k in range(bars):
        a = math.atan2(width, step) if step else 0
        box((math.hypot(step, width), 0.008, 0.008), (x0 + step * (k + 0.5), y0, z0 + width / 2), mat, rot=(0, -a if k % 2 else a, 0), parent=r)


def tower_crane(at=(0, 0, 0), height=1.3, rot=0.0):
    """A tower crane as seen on any site: concrete base, lattice mast, slewing cab, a long jib with a trolley and hook, a counter-jib with weights."""
    r = empty("crane")
    mat, dark, conc = solid("cr", YELLOW), solid("crd", DARK), solid("crc", (0.7, 0.7, 0.68))
    box((0.22, 0.22, 0.05), (0, 0, 0.025), conc, parent=r)
    w = 0.07
    for x in (-w, w):
        for y in (-w, w):
            box((0.014, 0.014, height), (x, y, height / 2), mat, parent=r)
    for k in range(int(height / 0.1)):
        z = 0.06 + k * 0.1
        a = 0.05 if k % 2 else -0.05
        box((2 * w + 0.01, 0.01, 0.01), (0, w, z), mat, parent=r)
        box((0.01, 2 * w + 0.01, 0.01), (w, 0, z + 0.05), mat, parent=r)
        box((0.2, 0.008, 0.008), (0, -w, z + 0.05), mat, rot=(0, a * 5, 0), parent=r)
    top = height + 0.02
    box((0.2, 0.2, 0.05), (0, 0, top), dark, parent=r)
    box((0.1, 0.09, 0.09), (0.06, 0, top + 0.07), solid("cab", ORANGE), parent=r)
    box((0.07, 0.092, 0.04), (0.09, 0, top + 0.08), solid("cabg", GLASS), parent=r)
    _lattice(r, mat, (-0.05, 0, top + 0.03), (1.05, 0, top + 0.03), 0.07, bars=12)
    _lattice(r, mat, (-0.45, 0, top + 0.03), (-0.05, 0, top + 0.03), 0.07, bars=4)
    box((0.16, 0.1, 0.1), (-0.38, 0, top + 0.05), solid("cw", GREY), parent=r)
    box((0.12, 0.1, 0.08), (-0.25, 0, top + 0.05), solid("cw2", GREY), parent=r)
    box((0.02, 0.02, 0.14), (0.0, 0, top + 0.16), mat, parent=r)
    trolley = 0.75
    box((0.06, 0.04, 0.03), (trolley, 0, top + 0.01), dark, parent=r)
    box((0.004, 0.004, height * 0.5), (trolley, 0, top - height * 0.25), dark, parent=r)
    box((0.05, 0.035, 0.04), (trolley, 0, top - height * 0.5 - 0.02), solid("hk", RED), parent=r)
    box((0.07, 0.04, 0.03), (trolley, 0, top - height * 0.5 - 0.06), solid("load", (0.55, 0.55, 0.6)), parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def depo(at=(0, 0, 0), rot=0.0, length=2.4, depth=0.9, height=0.4, tracks=3):
    """A rail depot: a long open-fronted shed over `tracks` rails running in at the front, with a sloped roof, pillars, a light strip, a washing gantry."""
    r = empty("depo")
    wall, roof, conc = solid("dw", (0.78, 0.8, 0.82)), solid("dr", (0.35, 0.42, 0.55)), solid("dc", (0.62, 0.62, 0.6))
    box((length, depth + 0.5, 0.02), (0, -0.2, 0.01), conc, parent=r)
    box((length, 0.03, height), (0, depth / 2, height / 2 + 0.02), wall, parent=r)
    for sx in (-length / 2, length / 2):
        box((0.03, depth, height), (sx, 0, height / 2 + 0.02), wall, parent=r)
    box((length + 0.1, depth + 0.1, 0.03), (0, 0, height + 0.05), roof, rot=(0.12, 0, 0), parent=r)
    box((length, 0.04, 0.03), (0, -depth / 2 + 0.05, height - 0.02), solid("dl", (1.0, 0.95, 0.6), 0.2), parent=r)
    for k in range(int(length / 0.6) + 1):
        box((0.04, 0.04, height), (-length / 2 + k * 0.6, -depth / 2, height / 2 + 0.02), conc, parent=r)
    for k in range(tracks):
        y = depth / 2 - 0.18 - k * (depth - 0.3) / max(1, tracks - 1)
        for dy in (-0.025, 0.025):
            box((length + 0.6, 0.008, 0.012), (0, y + dy, 0.03), solid("rail", GREY), parent=r)
        for k2 in range(int(length / 0.12)):
            box((0.02, 0.07, 0.008), (-length / 2 - 0.2 + k2 * 0.12, y, 0.025), solid("tie", (0.4, 0.3, 0.2)), parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def bus(at=(0, 0, 0), rot=0.0, color=BLUE):
    """A city bus (TransJakarta colours): long body, windows band, wheels."""
    r = empty("bus")
    box((0.9, 0.26, 0.3), (0, 0, 0.22), solid("busb", color), parent=r)
    box((0.86, 0.27, 0.1), (0, 0, 0.3), solid("busg", GLASS), parent=r)
    box((0.9, 0.262, 0.03), (0, 0, 0.14), solid("busw", WHITE), parent=r)
    for x in (-0.28, 0.28):
        for y in (-0.13, 0.13):
            cyl(0.06, 0.04, (x, y, 0.06), solid("tyre", DARK), axis="y", parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


# Indonesian rolling stock, drawn from what the operators' trains look like (colours are approximate, shapes simplified):
#   krl = KAI Commuter (Japanese-built stainless-steel EMU: boxy, flat black cab front, four doors a side, red-orange + blue stripes)
#   mrt = MRT Jakarta "Ratangga" (stainless body, blue band, black sloped cab glass, wide windows)
#   lrt = LRT Jabodebek (white body, red and black band, rounded black front)
TRAINS = {
    "krl": {"body": (0.80, 0.82, 0.84), "stripe": (0.92, 0.32, 0.12), "stripe2": (0.14, 0.27, 0.62), "front": "flat", "doors": 4},
    "mrt": {"body": (0.86, 0.88, 0.91), "stripe": (0.12, 0.38, 0.80), "stripe2": (0.85, 0.16, 0.18), "front": "slope", "doors": 3},
    "lrt": {"body": (0.95, 0.95, 0.94), "stripe": (0.82, 0.12, 0.14), "stripe2": (0.1, 0.1, 0.12), "front": "slope", "doors": 2},
}


def indo_train(kind="krl", cars=2, at=(0, 0, 0), rot=0.0, length=1.5, width=0.4, height=0.44):
    """A train of `cars` cars; its front points to +x at rot=0. Rails are at the root's z (give it the rail height)."""
    t = TRAINS[kind]
    r = empty(kind)
    z0 = 0.09
    body, st, st2 = solid("tb", t["body"], 0.45), solid("ts", t["stripe"], 0.5), solid("ts2", t["stripe2"], 0.5)
    glass, dark = solid("tg", (0.08, 0.1, 0.14), 0.15), solid("td", DARK, 0.8)
    door = solid("tdoor", tuple(c * 0.8 for c in t["body"]), 0.5)
    lamp = solid("tl", (1.0, 0.95, 0.7), 0.3, emit=2.0)
    for c in range(cars):
        cx = -c * (length + 0.03)
        box((length, width, height), (cx, 0, z0 + height / 2), body, parent=r)
        box((length - 0.02, width + 0.006, 0.06), (cx, 0, z0 + 0.03), dark, parent=r)                       # skirt over the bogies
        box((length + 0.002, width + 0.008, 0.045), (cx, 0, z0 + 0.19), st, parent=r)                       # main stripe
        box((length + 0.002, width + 0.008, 0.02), (cx, 0, z0 + 0.145), st2, parent=r)                      # second stripe
        box((length - 0.1, width * 0.5, 0.04), (cx, 0, z0 + height + 0.02), solid("ac", GREY, 0.7), parent=r)  # roof air-conditioners
        n = t["doors"]
        for i in range(n):                                                                                   # doors, evenly spread
            x = cx - length / 2 + length * (i + 0.5) / n
            for s in (-1, 1):
                box((0.15, 0.006, 0.28), (x, s * (width / 2 + 0.004), z0 + 0.25), door, parent=r)
                box((0.1, 0.008, 0.14), (x, s * (width / 2 + 0.006), z0 + 0.3), glass, parent=r)
            if i < n - 1:                                                                                    # window between two doors
                xw = cx - length / 2 + length * (i + 1) / n
                for s in (-1, 1):
                    box((length / n * 0.48, 0.008, 0.11), (xw, s * (width / 2 + 0.005), z0 + 0.31), glass, parent=r)
        for bx in (-length * 0.33, length * 0.33):                                                           # wheels
            for s in (-1, 1):
                cyl(0.04, 0.03, (cx + bx, s * (width / 2 - 0.05), z0 - 0.005), dark, axis="y", parent=r)
        if c:
            box((0.03, width * 0.7, 0.3), (cx + length / 2 + 0.015, 0, z0 + 0.22), dark, parent=r)           # gangway between cars
    fx = length / 2                                                                                          # front face of car 0
    if t["front"] == "flat":
        box((0.012, width * 0.9, 0.2), (fx + 0.006, 0, z0 + 0.3), glass, parent=r)
        box((0.014, 0.1, 0.06), (fx + 0.007, 0, z0 + 0.12), solid("tfd", t["stripe"], 0.5), parent=r)
    else:
        box((0.03, width * 0.92, 0.24), (fx + 0.02, 0, z0 + 0.3), glass, rot=(0, math.radians(-16), 0), parent=r)
        box((0.05, width * 0.96, 0.1), (fx + 0.015, 0, z0 + 0.1), st, parent=r)
    for s in (-1, 1):
        box((0.016, 0.04, 0.03), (fx + 0.02, s * width * 0.36, z0 + 0.11), lamp, parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def toll_deck(at=(0, 0, 0), length=18.0, width=1.9, height=0.4, rot=0.0):
    """An elevated toll road running along y: dark deck, edge barriers, lane lines, pillars with crossheads (like Tol Becakayu over Jl. KH Noer Ali)."""
    r = empty("toll")
    box((width, length, 0.06), (0, 0, height - 0.03), solid("deck", (0.3, 0.3, 0.33), 0.9), parent=r)
    for s in (-1, 1):
        box((0.05, length, 0.07), (s * (width / 2 - 0.02), 0, height + 0.035), solid("rail", (0.72, 0.72, 0.7), 0.8), parent=r)
    box((0.05, length, 0.06), (0, 0, height + 0.03), solid("med", (0.72, 0.72, 0.7), 0.8), parent=r)
    for s in (-0.5, 0.5):
        for yy in range(int(-length / 2), int(length / 2), 1):
            box((0.012, 0.32, 0.004), (s * width / 2 * 0.9 * 0.5 + (s * width * 0.12), yy + 0.5, height + 0.002), solid("lane", WHITE), parent=r)
    py = -length / 2 + 0.8
    while py < length / 2:
        box((0.16, 0.16, height - 0.06), (0, py, (height - 0.06) / 2), solid("pil", (0.62, 0.62, 0.6), 0.9), parent=r)
        box((width * 0.55, 0.2, 0.06), (0, py, height - 0.09), solid("cap", (0.62, 0.62, 0.6), 0.9), parent=r)
        py += 1.6
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def canal(at=(0, 0), length=18.0, width=0.5):
    """A narrow canal (Saluran Kalimalang style) along y, set slightly into the ground colour."""
    r = empty("canal")
    box((width, length, 0.012), (0, 0, 0.006), solid("water", (0.25, 0.5, 0.45), 0.2), parent=r)
    r.location = (at[0], at[1], 0.0)
    return r


# Indonesian road vehicles, built from shapes (front toward +x at rot 0). Every kind a film may name must be listed here:
# tests/test_film.py fails when narration names a vehicle that is not in this tuple. Shapes are simplified, colours approximate.
KENDARAAN_KINDS = ("mpv", "sedan", "taksi", "angkot", "bajaj", "motor", "bus_tj", "kopaja", "metromini", "truk")
CAR_COLOURS = ((0.93, 0.93, 0.92), (0.75, 0.76, 0.78), (0.1, 0.1, 0.12), (0.62, 0.1, 0.1), (0.35, 0.37, 0.4), (0.9, 0.9, 0.9))


def _wheel(r, rad, x, y, parent, width=0.03):
    cyl(rad, width, (x, y, rad), solid("wh", (0.06, 0.06, 0.07), 0.9), axis="y", parent=parent)


HELMETS = ((0.1, 0.1, 0.12), (0.9, 0.9, 0.9), (0.85, 0.15, 0.15), (0.1, 0.5, 0.25), (0.95, 0.8, 0.1))
OJOL = (0.1, 0.65, 0.3)                                  # the green ride-hailing jacket seen everywhere in Jakarta


def ojol_jacket(at):
    """Jacket colour of a rider: every third is a green ride-hailing driver, the rest wear plain clothes."""
    h = hash(tuple(at))
    return OJOL if h % 3 == 0 else CAR_COLOURS[h % 4]


def pose_rider(arm):
    """Bends a standing rig into a seated rider: thighs forward, knees down, arms reaching the handlebar."""
    if arm.animation_data:
        for track in list(arm.animation_data.nla_tracks):
            arm.animation_data.nla_tracks.remove(track)
        arm.animation_data.action = None
    for name, euler in (("thigh_l", (-1.45, 0, 0.12)), ("thigh_r", (-1.45, 0, -0.12)), ("calf_l", (1.45, 0, 0)), ("calf_r", (1.45, 0, 0)),
                        ("upperarm_l", (0.7, 0, 0.0)), ("upperarm_r", (0.7, 0, 0.0)), ("lowerarm_l", (0.5, 0, 0.0)), ("lowerarm_r", (0.5, 0, 0.0)),
                        ("spine_01", (0.18, 0, 0))):
        pb = arm.pose.bones.get(name)
        if pb:
            pb.rotation_mode = "XYZ"
            pb.rotation_euler = euler


def kendaraan(kind="mpv", color=None, at=(0, 0, 0), rot=0.0, rider=True):
    """One road vehicle. kinds: mpv (Avanza-like family car), sedan, taksi (sky-blue taxi with roof lamp), angkot (small public van),
    bajaj (orange three-wheeler), motor (motorbike with a helmeted rider), bus_tj (TransJakarta: long blue-white bus, tall windows),
    kopaja (green-white city bus), metromini (orange-blue small city bus), truk (box truck)."""
    assert kind in KENDARAAN_KINDS, kind
    r = empty(kind)
    glass, dark, lamp = solid("vg", (0.1, 0.13, 0.18), 0.15), solid("vd", DARK, 0.8), solid("vl", (1, 0.95, 0.7), 0.3, emit=1.5)
    tail = solid("vt", (0.9, 0.1, 0.1), 0.4, emit=0.6)
    col = tuple(color) if color else CAR_COLOURS[hash((kind, tuple(at))) % len(CAR_COLOURS)]
    body = solid("vb", col, 0.45)
    if kind in ("mpv", "sedan", "taksi"):
        if kind == "taksi":
            body = solid("vb", (0.38, 0.72, 0.95), 0.4)
        L, W = (0.58, 0.25) if kind == "mpv" else (0.56, 0.24)
        box((L, W, 0.085), (0, 0, 0.1), body, parent=r)                                  # lower body
        cab_l = 0.36 if kind == "mpv" else 0.27
        box((cab_l, W * 0.92, 0.085), (-0.04 if kind == "mpv" else -0.02, 0, 0.185), glass, parent=r)   # glasshouse
        box((cab_l - 0.02, W * 0.94, 0.012), (-0.04 if kind == "mpv" else -0.02, 0, 0.232), body, parent=r)  # roof
        if kind != "mpv":
            box((0.1, W * 0.95, 0.04), (-0.2, 0, 0.16), body, parent=r)                   # boot
        if kind == "taksi":
            box((0.1, 0.05, 0.03), (-0.02, 0, 0.255), solid("sign", WHITE, 0.4, emit=0.6), parent=r)   # roof lamp
        for sx in (-0.19, 0.19):
            for sy in (-1, 1):
                _wheel(0.036, 0.036, sx, sy * (W / 2 - 0.01), r)
        for sy in (-1, 1):
            box((0.012, 0.05, 0.025), (L / 2, sy * 0.08, 0.11), lamp, parent=r)
            box((0.012, 0.05, 0.025), (-L / 2, sy * 0.08, 0.12), tail, parent=r)
    elif kind == "angkot":
        body = solid("vb", color or (0.2, 0.55, 0.35), 0.45)
        box((0.5, 0.24, 0.17), (0, 0, 0.14), body, parent=r)
        box((0.5, 0.245, 0.04), (0, 0, 0.17), solid("vs", WHITE, 0.5), parent=r)         # stripe
        box((0.3, 0.235, 0.07), (-0.05, 0, 0.22), glass, parent=r)
        box((0.14, 0.24, 0.1), (0.22, 0, 0.1), body, parent=r)                           # bonnet
        for sx in (-0.17, 0.2):
            for sy in (-1, 1):
                _wheel(0.036, 0.036, sx, sy * 0.115, r)
    elif kind == "bajaj":
        body = solid("vb", color or (0.95, 0.5, 0.12), 0.5)
        box((0.26, 0.17, 0.1), (-0.02, 0, 0.12), body, parent=r)
        box((0.22, 0.18, 0.012), (-0.04, 0, 0.23), solid("roof", (0.15, 0.25, 0.6), 0.5), parent=r)
        box((0.012, 0.16, 0.1), (0.07, 0, 0.18), glass, parent=r)
        _wheel(0.03, 0.03, 0.14, 0, r)
        for sy in (-1, 1):
            _wheel(0.03, 0.03, -0.1, sy * 0.1, r)
    elif kind == "motor":
        # Honda BeAT-class matic scooter, the commonest bike in Indonesia (about 92% of new motorbikes are matic): 1877 x 669 x 1074 mm,
        # wheelbase 1256 mm, seat 740 mm (autofun.co.id specs). Scale 0.132 units per metre, the same as the MPV.
        m = 0.132
        col = color or CAR_COLOURS[hash(tuple(at)) % len(CAR_COLOURS)]
        body = solid("vb", col, 0.45)
        wb = 1.256 * m / 2
        for sx, wid in ((wb, 0.07 * m), (-wb, 0.1 * m)):                                      # front tyre 80/90-14, rear 90/90-14
            _wheel(0.26 * m, 0.26 * m, sx, 0, r, wid)
        box((0.80 * m, 0.30 * m, 0.14 * m), (-0.02 * m, 0, 0.28 * m), body, parent=r)         # floorboard and frame
        box((0.62 * m, 0.34 * m, 0.30 * m), (-0.38 * m, 0, 0.45 * m), body, parent=r)         # rear cowl under the seat
        box((0.14 * m, 0.38 * m, 0.55 * m), (0.43 * m, 0, 0.50 * m), body, parent=r)          # leg shield
        box((0.30 * m, 0.34 * m, 0.17 * m), (0.52 * m, 0, 0.84 * m), body, parent=r)          # headlight and meter cowl
        box((0.03 * m, 0.20 * m, 0.10 * m), (0.69 * m, 0, 0.84 * m), lamp, parent=r)          # headlight
        box((0.55 * m, 0.30 * m, 0.10 * m), (-0.30 * m, 0, 0.74 * m), dark, parent=r)         # seat (0.74 m high)
        box((0.18 * m, 0.30 * m, 0.06 * m), (-0.73 * m, 0, 0.62 * m), body, parent=r)         # tail
        box((0.03 * m, 0.16 * m, 0.05 * m), (-0.83 * m, 0, 0.58 * m), solid("tl", (0.9, 0.1, 0.1), 0.5, emit=2.0), parent=r)
        box((0.05 * m, 0.50 * m, 0.04 * m), (0.45 * m, 0, 0.96 * m), dark, parent=r)          # handlebar (the 669 mm is mirror to mirror)
        for sy in (-1, 1):
            box((0.02 * m, 0.02 * m, 0.16 * m), (0.43 * m, sy * 0.22 * m, 1.04 * m), dark, parent=r)    # mirror stalk
            box((0.05 * m, 0.10 * m, 0.07 * m), (0.43 * m, sy * 0.25 * m, 1.14 * m), dark, parent=r)    # mirror
            box((0.04 * m, 0.04 * m, 0.56 * m), (0.60 * m, sy * 0.07 * m, 0.30 * m), dark, parent=r)    # fork leg
        box((0.55 * m, 0.08 * m, 0.09 * m), (-0.50 * m, 0.17 * m, 0.30 * m), dark, parent=r)  # exhaust, right side
        if rider:
            rs, arm = person(at=(0, 0, 0), rot=0, shirt=ojol_jacket(at), pants=(0.12, 0.14, 0.22), anim="Idle_Loop", height=1.62 * m, style="kemeja", hair="Hair_SimpleParted")
            rs.parent = r
            rs.location, rs.rotation_euler.z = (-0.30 * m, 0, 0.0), math.radians(90)      # on the seat, facing forward (+x)
            bpy.context.view_layer.update()
            for o in list(bpy.data.objects):                                                # the helmet covers the hair
                if o.parent == arm and o.name.startswith("Hair"):
                    bpy.data.objects.remove(o)
            pose_rider(arm)
            bpy.context.view_layer.update()
            bpy.ops.mesh.primitive_uv_sphere_add(radius=0.145 * 1.82 / 1.62, location=(0, 0, 0))   # the rider's root is scaled by height/1.82, and the helmet rides under it
            hd = bpy.context.object
            hd.scale = (1.15, 1.0, 1.0)
            hd.data.materials.append(solid("helm", HELMETS[hash(tuple(at)) % len(HELMETS)], 0.35))
            bpy.ops.object.shade_smooth()
            pb = arm.pose.bones["Head"]
            hw = arm.matrix_world @ pb.matrix @ Matrix.Translation((0, pb.length * 0.55, 0.01))
            _hang(rs, arm, "Head", hd, hw)                                                  # rides on the head bone
    elif kind in ("bus_tj", "kopaja", "metromini"):
        if kind == "bus_tj":
            L, H, lower, upper = 1.35, 0.36, (0.1, 0.36, 0.78), (0.92, 0.94, 0.97)
        elif kind == "kopaja":
            L, H, lower, upper = 0.95, 0.3, (0.18, 0.55, 0.3), (0.95, 0.95, 0.92)
        else:
            L, H, lower, upper = 0.8, 0.27, (0.95, 0.5, 0.12), (0.2, 0.35, 0.7)
        W = 0.3
        box((L, W, H * 0.45), (0, 0, 0.05 + H * 0.225), solid("bl", lower, 0.45), parent=r)
        box((L, W, H * 0.55), (0, 0, 0.05 + H * 0.725), solid("bu", upper, 0.45), parent=r)
        box((L - 0.04, W + 0.006, H * 0.3), (0, 0, 0.05 + H * 0.7), glass, parent=r)       # window band
        box((0.012, W * 0.9, H * 0.4), (L / 2 + 0.005, 0, 0.05 + H * 0.68), glass, parent=r)  # windscreen
        if kind == "bus_tj":
            for dx in (-0.4, 0.05, 0.45):                                                  # tall double doors, right side
                box((0.16, 0.006, H * 0.7), (dx, -W / 2 - 0.004, 0.05 + H * 0.38), solid("dr", (0.8, 0.85, 0.9), 0.4), parent=r)
            box((L * 0.4, W * 0.5, 0.03), (-0.2, 0, 0.05 + H + 0.015), solid("ac", GREY, 0.7), parent=r)
        for sx in (-L * 0.32, L * 0.32):
            for sy in (-1, 1):
                _wheel(0.05, 0.05, sx, sy * (W / 2 - 0.015), r)
        for sy in (-1, 1):
            box((0.012, 0.05, 0.03), (L / 2, sy * 0.1, 0.1), lamp, parent=r)
    else:                                                                                   # truk
        box((0.22, 0.26, 0.2), (0.27, 0, 0.15), solid("cab", (0.85, 0.65, 0.15), 0.5), parent=r)
        box((0.6, 0.27, 0.26), (-0.16, 0, 0.18), solid("box", (0.9, 0.9, 0.88), 0.5), parent=r)
        for sx in (-0.3, -0.05, 0.27):
            for sy in (-1, 1):
                _wheel(0.045, 0.045, sx, sy * 0.125, r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


# Jakarta / Bekasi buildings, from reference (Google Maps satellite, Wikipedia, Skyscraper Center): see reference/REFERENCES.md.
GEDUNG_KINDS = ("menara_kaca", "wisma46", "menara_kembar", "ruko", "kampung", "apartemen")
GLASS_TINTS = ((0.30, 0.55, 0.62), (0.28, 0.45, 0.70), (0.35, 0.62, 0.60), (0.40, 0.50, 0.65), (0.25, 0.40, 0.55))
SHOP_COLOURS = ((0.93, 0.85, 0.7), (0.88, 0.62, 0.55), (0.75, 0.85, 0.8), (0.95, 0.92, 0.8), (0.7, 0.75, 0.9))


def _tower(r, ox, oy, w, d, h, tint, crown=True):
    glass = solid("tw", tint, 0.15)
    band = solid("tb", (0.82, 0.84, 0.86), 0.5)
    box((w, d, h), (ox, oy, h / 2 + 0.12), glass, parent=r)
    floors = max(6, int(h / 0.12))
    for i in range(1, floors):                                                         # one spandrel band per floor
        z = 0.12 + h * i / floors
        box((w + 0.006, d + 0.006, 0.012), (ox, oy, z), band, parent=r)
    for sx in (-1, 1):                                                                 # corner columns
        for sy in (-1, 1):
            box((0.014, 0.014, h), (ox + sx * w / 2, oy + sy * d / 2, h / 2 + 0.12), band, parent=r)
    if crown:
        box((w * 0.72, d * 0.72, h * 0.06), (ox, oy, h + 0.12 + h * 0.03), band, parent=r)
        box((w * 0.4, d * 0.4, h * 0.05), (ox, oy, h + 0.12 + h * 0.085), glass, parent=r)


def gedung(kind="menara_kaca", at=(0, 0, 0), rot=0.0, w=0.5, d=0.5, h=1.6, seed=0):
    """A building from Jakarta/Bekasi reality. menara_kaca: CBD glass tower on a podium with a stepped crown (Sudirman/SCBD);
    wisma46: tapering 'fountain pen' tower with a blue glass tip and antenna (Wisma 46, BNI City); menara_kembar: twin glass towers
    joined by a podium (IDX towers); ruko: row of 3-4 storey shophouses with awnings and signs (Bekasi); kampung: cluster of low
    houses with orange tile roofs; apartemen: residential slab with balcony strips."""
    assert kind in GEDUNG_KINDS, kind
    import random
    rng = random.Random(seed)
    r = empty(kind)
    conc = solid("pod", (0.74, 0.74, 0.72), 0.8)
    tint = GLASS_TINTS[rng.randrange(len(GLASS_TINTS))]
    if kind == "menara_kaca":
        box((w * 1.5, d * 1.5, 0.12), (0, 0, 0.06), conc, parent=r)
        _tower(r, 0, 0, w, d, h, tint)
    elif kind == "wisma46":
        box((w * 1.6, d * 1.6, 0.12), (0, 0, 0.06), conc, parent=r)
        _tower(r, 0, 0, w * 0.8, d * 0.8, h * 0.78, GLASS_TINTS[1], crown=False)
        z = 0.12 + h * 0.78
        for k_, f in enumerate((0.95, 0.78, 0.6, 0.42)):                               # the tapering "pen nib"
            box((w * 0.8 * f, d * 0.8 * f, h * 0.055), (0, 0, z + h * 0.055 * (k_ + 0.5)), solid("tip", (0.2, 0.45, 0.85), 0.12), parent=r)
        cyl(0.008, h * 0.2, (0, 0, z + h * 0.22 + h * 0.1), solid("ant", GREY, 0.5), axis="z", parent=r)
    elif kind == "menara_kembar":
        box((w * 2.8, d * 1.4, 0.12), (0, 0, 0.06), conc, parent=r)
        _tower(r, -w * 0.7, 0, w * 0.9, d, h, tint)
        _tower(r, w * 0.7, 0, w * 0.9, d, h * 0.92, tint)
    elif kind == "ruko":
        n = 4
        for i in range(n):
            col = SHOP_COLOURS[rng.randrange(len(SHOP_COLOURS))]
            x = (i - (n - 1) / 2) * (w / n)
            fl = 3 + rng.randrange(2)
            hh = 0.11 * fl
            box((w / n - 0.006, d, hh), (x, 0, hh / 2), solid("rk", col, 0.7), parent=r)
            box((w / n, d + 0.03, 0.02), (x, -0.005, 0.09), solid("aw", SHOP_COLOURS[(i + 2) % 5], 0.6), parent=r)     # awning over the shop front
            box((w / n * 0.7, 0.01, 0.03), (x, -d / 2 - 0.005, 0.13), solid("sg", (0.9, 0.2, 0.2) if i % 2 else (0.2, 0.45, 0.85), 0.5), parent=r)   # sign
            for f in range(1, fl):
                box((w / n * 0.6, 0.008, 0.05), (x, -d / 2 - 0.003, 0.05 + 0.11 * f + 0.03), solid("wn", (0.12, 0.15, 0.2), 0.2), parent=r)
            box((w / n, d, 0.012), (x, 0, hh + 0.006), solid("rf", (0.55, 0.55, 0.55), 0.8), parent=r)
    elif kind == "kampung":
        for i in range(6):
            hx, hy = rng.uniform(-w / 2, w / 2), rng.uniform(-d / 2, d / 2)
            s = rng.uniform(0.12, 0.18)
            col = SHOP_COLOURS[rng.randrange(len(SHOP_COLOURS))]
            box((s, s, s * 0.8), (hx, hy, s * 0.4), solid("kh", col, 0.8), parent=r)
            for sy in (-1, 1):                                                         # gable roof from two tilted slabs
                box((s * 1.15, s * 0.62, 0.01), (hx, hy + sy * s * 0.24, s * 0.8 + s * 0.14), solid("tile", (0.78, 0.33, 0.18), 0.8), rot=(sy * math.radians(32), 0, 0), parent=r)
    else:                                                                              # apartemen
        box((w, d, h * 0.6), (0, 0, h * 0.3), solid("ap", (0.9, 0.88, 0.84), 0.7), parent=r)
        for i in range(1, int(h * 0.6 / 0.1)):
            box((w + 0.02, d + 0.02, 0.012), (0, 0, i * 0.1), solid("bal", (0.45, 0.48, 0.52), 0.8), parent=r)
        box((w * 0.8, d * 0.7, 0.03), (0, 0, h * 0.6 + 0.015), solid("apr", (0.6, 0.6, 0.6), 0.8), parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def station_canopy(at=(0, 0, 0), rot=0.0, length=1.6, color=BLUE, name=None):
    r = empty("station")
    box((length, 0.5, 0.05), (0, 0, 0.025), solid("plat", (0.72, 0.72, 0.7)), parent=r)
    box((length, 0.02, 0.006), (0, -0.2, 0.052), solid("line", YELLOW), parent=r)
    box((length + 0.1, 0.44, 0.03), (0, 0, 0.42), solid("roof", color), parent=r)
    for x in (-length / 2 + 0.1, 0, length / 2 - 0.1):
        box((0.015, 0.015, 0.4), (x, 0.17, 0.22), solid("post", GREY), parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    if name:
        label(name, (at[0], at[1] - 0.26, 0.55), 0.1, WHITE, rot=(math.pi / 2, 0, 0))
    return r


def mall(at=(0, 0, 0), rot=0.0, text="PLAZA SEMANGGI"):
    """A round glass tower on a wide podium, with its name on the front."""
    r = empty("mall")
    box((1.0, 0.8, 0.22), (0, 0, 0.11), solid("pod", (0.82, 0.8, 0.75)), parent=r)
    cyl(0.28, 0.9, (0, 0, 0.67), solid("twr", GLASS, 0.15), axis="z", sides=40, parent=r)
    for k in range(5):
        cyl(0.285, 0.012, (0, 0, 0.3 + k * 0.17), solid("band", WHITE), axis="z", sides=40, parent=r)
    cyl(0.3, 0.05, (0, 0, 1.14), solid("topc", RED), axis="z", sides=40, parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    if text:
        label(text, (at[0], at[1] - 0.42, 0.3), 0.09, DARK)
    return r


def road_ribbon(points, width=0.12, mat=None, z_offset=0.0):
    """A road laid along 3D points (a curve with a flat rectangle swept along it)."""
    cu = bpy.data.curves.new("road", "CURVE")
    cu.dimensions = "3D"
    sp = cu.splines.new("POLY")
    sp.points.add(len(points) - 1)
    for p, (x, y, z) in zip(sp.points, points):
        p.co = (x, y, z + z_offset, 1)
    prof = bpy.data.curves.new("prof", "CURVE")
    prof.dimensions = "2D"
    ps = prof.splines.new("POLY")
    ps.points.add(3)
    for p, (x, y) in zip(ps.points, ((-width / 2, 0), (width / 2, 0), (width / 2, 0.015), (-width / 2, 0.015))):
        p.co = (x, y, 0, 1)
    ps.use_cyclic_u = True
    po = bpy.data.objects.new("prof", prof)
    cu.bevel_mode = "OBJECT"
    cu.bevel_object = po
    o = bpy.data.objects.new("road", cu)
    o.data.materials.append(mat or solid("asphalt", (0.28, 0.29, 0.32), 0.9))
    link(o)
    return o


def cloverleaf(at=(0, 0, 0), rot=0.0, r=0.5):
    """A four-leaf interchange: two crossing roads, one raised, with a loop ramp in each corner."""
    root = empty("cloverleaf")
    asph = solid("asphalt", (0.28, 0.29, 0.32), 0.9)
    L = 1.6
    road_ribbon([(-L, 0, 0.0), (L, 0, 0.0)], 0.16, asph).parent = root       # lower road
    road_ribbon([(0, -L, 0.12), (0, L, 0.12)], 0.16, asph).parent = root     # raised road
    for sx, sy in ((1, 1), (-1, 1), (-1, -1), (1, -1)):
        pts = []
        for k in range(0, 28):                                   # 270 degrees round the corner
            a = math.radians(k * 270 / 27)
            cx, cy = sx * (r + 0.1), sy * (r + 0.1)
            ang = math.atan2(-sy, -sx) + (a if sx * sy > 0 else -a)
            pts.append((cx + r * 0.75 * math.cos(ang), cy + r * 0.75 * math.sin(ang), 0.02 + 0.1 * k / 27))
        road_ribbon([(sx * L * 0.55, 0, 0.0)] + pts[:1], 0.08, asph).parent = root
        road_ribbon(pts, 0.08, asph).parent = root
        road_ribbon(pts[-1:] + [(0, sy * L * 0.55, 0.12)], 0.08, asph).parent = root
    pill = solid("pil", (0.7, 0.7, 0.68))
    for sy in (-0.5, 0.5):
        box((0.04, 0.04, 0.12), (0, sy, 0.06), pill, parent=root)
    root.location, root.rotation_euler.z = at, math.radians(rot)
    return root


def viaduct(at=(0, 0, 0), rot=0.0, length=3.0, height=0.32):
    """An elevated rail line: a deck on pillars, with two rails."""
    r = empty("viaduct")
    conc = solid("conc", (0.75, 0.75, 0.72))
    box((length, 0.16, 0.03), (0, 0, height), conc, parent=r)
    for y in (-0.04, 0.04):
        box((length, 0.008, 0.012), (0, y, height + 0.02), solid("rail", GREY), parent=r)
    n = int(length / 0.5)
    for i in range(n + 1):
        x = -length / 2 + i * length / n
        box((0.05, 0.07, height), (x, 0, height / 2), conc, parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def cutaway(at=(0, 0, 0), width=4.0, depth=0.8, tunnel_r=0.28, tunnel_z=-0.5, rot=0.0):
    """A cross-section block of earth under a street with a tunnel cut lengthwise, seen from -y.

    The soil is built as an upper slab, a lower slab and an open band between them (the tunnel), whose back is a
    dark wall with concrete ribs and a light strip. Put a train at z = tunnel_z - tunnel_r + 0.04.
    """
    r = empty("cutaway")
    soil = solid("soil", SOIL, 0.95)
    top_z, band_lo, band_hi, bottom = 0.0, tunnel_z - tunnel_r, tunnel_z + tunnel_r, -1.3
    box((width, depth, top_z - band_hi), (0, 0, (top_z + band_hi) / 2), soil, parent=r)
    box((width, depth, band_lo - bottom), (0, 0, (band_lo + bottom) / 2), soil, parent=r)
    box((width, depth, 0.02), (0, 0, 0.01), solid("grass", (0.42, 0.58, 0.38), 0.95), parent=r)
    for k, c in enumerate(((0.52, 0.36, 0.25), (0.4, 0.27, 0.18), (0.47, 0.33, 0.22))):       # strata on the upper face
        box((width + 0.002, 0.01, 0.1), (0, -depth / 2 - 0.002, -0.08 - k * 0.1), solid("st%d" % k, c, 1.0), parent=r)
    box((width, 0.02, 2 * tunnel_r), (0, depth / 2 - 0.02, tunnel_z), solid("tunnelback", (0.16, 0.17, 0.2), 0.9), parent=r)
    ribs = solid("lining", (0.72, 0.72, 0.7), 0.9)
    n = int(width / 0.35)
    for k in range(n + 1):
        x = -width / 2 + k * width / n
        box((0.03, 0.05, 2 * tunnel_r), (x, depth / 2 - 0.06, tunnel_z), ribs, parent=r)
    box((width, depth - 0.04, 0.03), (0, 0, band_lo + 0.015), solid("ballast", (0.35, 0.34, 0.33)), parent=r)
    for y in (-0.06, 0.06):
        box((width, 0.012, 0.012), (0, y, band_lo + 0.04), solid("rail", GREY), parent=r)
    box((width, 0.03, 0.02), (0, depth / 2 - 0.06, band_hi - 0.04), solid("lamp", (1, 0.95, 0.7), 0.5, emit=3.0), parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    return r


def cutaway_deep(**_):
    """Earth below the cutaway block so the frame is full of ground, not sky."""
    return box((40, 0.8, 8), (0, 0, -5.3), solid("deep", (0.34, 0.23, 0.16), 1.0))


def tbm(at=(0, 0, 0), rot=0.0, radius=0.25, length=0.6):
    """A tunnel boring machine: shield, spoked cutter head (spins), a tail of segments."""
    r = empty("tbm")
    cyl(radius, length, (0, 0, 0), solid("shield", ORANGE), axis="x", parent=r)
    head = empty("head")
    head.parent = r
    head.location = (length / 2 + 0.01, 0, 0)
    disc = cyl(radius * 1.02, 0.04, (0, 0, 0), solid("cut", (0.3, 0.3, 0.35)), axis="x", parent=head)
    for k in range(6):
        a = k * math.pi / 3
        box((0.05, 0.03, radius * 1.9), (0.03, 0, 0), solid("spoke", RED), rot=(a, 0, 0), parent=head)
    cyl(radius * 0.8, length * 0.8, (-length * 0.9, 0, 0), solid("tail", GREY), axis="x", parent=r)
    r.location, r.rotation_euler.z = at, math.radians(rot)
    r["head"] = head.name
    return r


def route_map(points, names, at=(0, 0, 0), size=(3.2, 5.0), color=(0.62, 0.78, 0.6), line=RED, image=None, credit=True):
    """A flat map with a route drawn between named stops; returns (root, curve) so the line can grow.
    `image` = a basemap picture (real geography); the plane then shows it and `size` must match its aspect."""
    r = empty("map")
    if image:
        mat = bpy.data.materials.new("basemap")
        mat.use_nodes = True
        nt = mat.node_tree
        for n in list(nt.nodes):
            nt.nodes.remove(n)
        tex, em, out = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeEmission"), nt.nodes.new("ShaderNodeOutputMaterial")
        tex.image = bpy.data.images.load(image)
        tex.interpolation = "Cubic"
        em.inputs["Strength"].default_value = 0.8
        nt.links.new(tex.outputs["Color"], em.inputs["Color"])
        nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
        plane = box((size[0], size[1], 0.04), (0, 0, -0.02), mat, parent=r)
        # the picture goes on the top face only: box() has simple UVs, so lay a thin textured plane over it instead
        bpy.data.objects.remove(plane)
        me = bpy.data.meshes.new("mapplane")
        hx, hy = size[0] / 2, size[1] / 2
        me.from_pydata([(-hx, -hy, 0), (hx, -hy, 0), (hx, hy, 0), (-hx, hy, 0)], [], [(0, 1, 2, 3)])
        uv = me.uv_layers.new(name="UV")
        for loop, (u, v) in zip(me.loops, ((0, 0), (1, 0), (1, 1), (0, 1))):
            uv.data[loop.index].uv = (u, v)
        me.materials.append(mat)
        po = bpy.data.objects.new("mapplane", me)
        link(po)
        po.parent = r
        if credit:
            label("(c) OpenStreetMap contributors", (hx - 0.05, -hy + 0.06, 0.02), 0.07, (0.15, 0.15, 0.2), rot=(0, 0, 0)).parent = r
    else:
        box((size[0], size[1], 0.04), (0, 0, -0.02), solid("map", color, 1.0), parent=r)
    cu = bpy.data.curves.new("route", "CURVE")
    cu.dimensions = "3D"
    cu.bevel_depth = 0.035 if not image else 0.05
    cu.bevel_resolution = 4
    sp = cu.splines.new("POLY")
    sp.points.add(len(points) - 1)
    for p, (x, y) in zip(sp.points, points):
        p.co = (x, y, 0.04, 1)
    o = bpy.data.objects.new("route", cu)
    o.data.materials.append(solid("routem", (0.85, 0.04, 0.04), 0.4, emit=0.5))
    link(o)
    o.parent = r
    for (x, y), n in zip(points, names):
        ball(0.085, (x, y, 0.08), solid("stop", WHITE), parent=r)
        if n:
            label(n, (x, y + 0.15, 0.12), 0.16, (0.02, 0.03, 0.12), extrude=0.02, rot=(0, 0, 0)).parent = r
    r.location = at
    return r, cu


def trees(positions, kind="tree_palmTall", size=0.5):
    out = []
    for p in positions:
        out.append(place(kind, p, rot=(p[0] * 97) % 360, size=size))
    return out


# ---------- look ----------

def sun_and_sky(strength=3.0, sky=(0.45, 0.7, 0.95), horizon=1.0):
    bpy.ops.object.light_add(type="SUN", location=(5, -5, 10))
    s = bpy.context.object
    s.data.energy, s.data.angle = strength, 0.1
    s.rotation_euler = (0.85, 0.25, 0.5)
    w = bpy.data.worlds.new("w")
    bpy.context.scene.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes["Background"]
    bg.inputs[0].default_value = (*sky, 1)
    bg.inputs[1].default_value = horizon * 0.8


# Light presets for real places: sun colour, strength, elevation and compass angle (degrees), sky at the top and at the horizon
# (display colours, converted below). A gradient sky and a tone curve that holds highlights keep the city from washing out.
CITY_LIGHT = {
    "golden": dict(sun=(1.0, 0.88, 0.70), power=4.6, elev=28, turn=-35, sky=1.0, exposure=0.7, top=(0.46, 0.61, 0.85), mid=(0.76, 0.81, 0.89), low=(1.0, 0.92, 0.82)),
    "noon": dict(sun=(1.0, 0.96, 0.90), power=4.0, elev=62, turn=-35, top=(0.30, 0.55, 0.88), low=(0.80, 0.88, 0.96)),
    "overcast": dict(sun=(0.90, 0.93, 1.0), power=1.2, elev=55, turn=-35, top=(0.62, 0.66, 0.72), low=(0.78, 0.80, 0.83)),
    "dusk": dict(sun=(1.0, 0.55, 0.40), power=3.0, elev=8, turn=-35, top=(0.12, 0.17, 0.38), low=(0.96, 0.52, 0.40)),
}


def city_light(name="golden", sun_scale=1.0):
    """Low warm sun, gradient sky, soft shadows and filmic tone mapping, for scenes built from real map data."""
    p = CITY_LIGHT[name]
    lin = lambda c: tuple(v ** 2.2 for v in c)
    bpy.ops.object.light_add(type="SUN", location=(0, 0, 50))
    s = bpy.context.object
    s.data.energy, s.data.angle, s.data.color = p["power"] * sun_scale, math.radians(1.6), p["sun"]
    s.rotation_euler = (math.radians(90 - p["elev"]), 0.0, math.radians(p["turn"]))
    w = bpy.data.worlds.new("sky")
    bpy.context.scene.world = w
    w.use_nodes = True
    nt = w.node_tree
    bg = nt.nodes["Background"]
    coord, sep = nt.nodes.new("ShaderNodeTexCoord"), nt.nodes.new("ShaderNodeSeparateXYZ")
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    # The ramp reads the z of the view direction (sin of the elevation): the sky is the horizon
    # colour at 0, the middle blue at 8 degrees and full blue at 25, because a street shot sees
    # little else than the band of sky just over the roofs.
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[1].position = 0.0, 0.42
    ramp.color_ramp.elements[0].color = (*lin(p["low"]), 1)
    ramp.color_ramp.elements[1].color = (*lin(p["top"]), 1)
    middle = ramp.color_ramp.elements.new(0.14)
    middle.color = (*lin(p.get("mid", p["top"])), 1)
    nt.links.new(coord.outputs["Generated"], sep.inputs[0])
    nt.links.new(sep.outputs["Z"], ramp.inputs[0])
    nt.links.new(ramp.outputs["Color"], bg.inputs[0])
    # The sky lights the scene too: kept below the sun, or its blue floods every shadow.
    bg.inputs[1].default_value = p.get("sky", 1.0)
    sc = bpy.context.scene
    for transform in ("AgX", "Filmic", "Standard"):
        try:
            sc.view_settings.view_transform = transform
            break
        except TypeError:
            continue
    sc.view_settings.exposure = p.get("exposure", 0.0)
    sc.eevee.use_raytracing = True
    sc.eevee.use_fast_gi = True
    return s


def toon(bands=(0.52, 0.80, 1.0), edges=(0.34, 0.68), rim=0.10, rim_at=0.72):
    """Cel shading (the anime look): every opaque material becomes flat colour times three hard light bands taken from the real
    lighting (Shader to RGB -> constant colour ramp), plus a thin rim light. Glass, maps and emissive things are left alone.
    Needs EEVEE (Shader to RGB does not exist in Cycles)."""
    seen = set()
    for o in bpy.data.objects:
        if o.type != "MESH":
            continue
        for m in o.data.materials:
            if m is None or m.name in seen or not m.use_nodes:
                continue
            seen.add(m.name)
            nt = m.node_tree
            bs = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
            out = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL"), None)
            if bs is None or out is None or m.name.startswith(("ink", "basemap")) or bs.inputs["Alpha"].default_value < 1 or bs.inputs["Alpha"].is_linked:
                continue
            base = bs.inputs["Base Color"]
            diff = nt.nodes.new("ShaderNodeBsdfDiffuse")
            to_rgb = nt.nodes.new("ShaderNodeShaderToRGB")
            ramp = nt.nodes.new("ShaderNodeValToRGB")
            ramp.color_ramp.interpolation = "CONSTANT"
            els = ramp.color_ramp.elements
            els[0].position, els[0].color = 0.0, (bands[0], bands[0], bands[0], 1)
            els.new(edges[0]).color = (bands[1], bands[1], bands[1], 1)
            els.new(edges[1]).color = (bands[2], bands[2], bands[2], 1)
            nt.links.new(diff.outputs[0], to_rgb.inputs[0])
            nt.links.new(to_rgb.outputs[0], ramp.inputs[0])
            lit = nt.nodes.new("ShaderNodeMix")
            lit.data_type, lit.blend_type = "RGBA", "MULTIPLY"
            lit.inputs[0].default_value = 1.0
            nt.links.new(ramp.outputs[0], lit.inputs[6])
            if base.is_linked:
                nt.links.new(base.links[0].from_socket, lit.inputs[7])
            else:
                lit.inputs[7].default_value = base.default_value
            lw = nt.nodes.new("ShaderNodeLayerWeight")
            lw.inputs["Blend"].default_value = 0.5
            edge = nt.nodes.new("ShaderNodeValToRGB")
            edge.color_ramp.interpolation = "CONSTANT"
            edge.color_ramp.elements[0].color = (0, 0, 0, 1)
            edge.color_ramp.elements[1].position, edge.color_ramp.elements[1].color = rim_at, (rim, rim, rim, 1)
            nt.links.new(lw.outputs["Fresnel"], edge.inputs[0])
            glow = nt.nodes.new("ShaderNodeMix")
            glow.data_type, glow.blend_type = "RGBA", "ADD"
            glow.inputs[0].default_value = 1.0
            nt.links.new(lit.outputs[2], glow.inputs[6])
            nt.links.new(edge.outputs[0], glow.inputs[7])
            em = nt.nodes.new("ShaderNodeEmission")
            nt.links.new(glow.outputs[2], em.inputs[0])
            nt.links.new(em.outputs[0], out.inputs["Surface"])


def outline(objs=None, thickness=0.006, ink=(0.02, 0.02, 0.03)):
    """A cartoon outline by the inverted-hull trick: a thin shell of flipped faces in `ink` (near black; anime uses a deep blue-brown)."""
    black = solid("ink", ink, 1.0)
    black.use_backface_culling = True        # the shell's flipped faces show only where they stick out past the model
    for o in (objs or [o for o in bpy.data.objects if o.type == "MESH" and not o.name.startswith("ground")]):
        if len(o.data.polygons) > 40000:
            continue
        o.data.materials.append(black)
        md = o.modifiers.new("ink", "SOLIDIFY")
        md.thickness, md.offset, md.use_flip_normals = thickness, 1, True
        md.material_offset = len(o.data.materials) - 1
        md.use_rim = False


def camera(frames, start, end, look_start, look_end=None, lens=35, f0=1, ease=True):
    """A camera moving from `start` to `end` over `frames` while looking at a point that moves from `look_start` to `look_end`."""
    sc = bpy.context.scene
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    link(cam)
    sc.camera = cam
    cam.data.lens = lens
    cam.data.clip_end = 400
    tgt = empty("look")
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "BEZIER" if ease else "LINEAR"
    cam.location, tgt.location = start, look_start
    cam.keyframe_insert("location", frame=f0)
    tgt.keyframe_insert("location", frame=f0)
    cam.location, tgt.location = end, look_end or look_start
    cam.keyframe_insert("location", frame=f0 + frames)
    tgt.keyframe_insert("location", frame=f0 + frames)
    c = cam.constraints.new("TRACK_TO")
    c.target, c.track_axis, c.up_axis = tgt, "TRACK_NEGATIVE_Z", "UP_Y"
    return cam, tgt
