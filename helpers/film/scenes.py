"""Set-pieces for film specs: plain Python that returns prop lists (no Blender needed).

A spec author calls these to fill a shot instead of writing every building and person by hand.
"""
import random

SHIRTS = [(0.2, 0.45, 0.85), (0.9, 0.3, 0.3), (0.95, 0.8, 0.25), (0.3, 0.65, 0.4), (0.95, 0.55, 0.2), (0.6, 0.4, 0.8), (0.9, 0.9, 0.9), (0.2, 0.7, 0.75)]
PANTS = [(0.15, 0.2, 0.35), (0.2, 0.2, 0.22), (0.35, 0.28, 0.2), (0.12, 0.3, 0.25)]
SKINS = [(0.78, 0.55, 0.4), (0.65, 0.45, 0.32), (0.88, 0.68, 0.52), (0.55, 0.38, 0.28)]
HAIRS_M = ["Hair_SimpleParted", "Hair_Buzzed", "Hair_Beard"]
HAIRS_F = ["Hair_Buns", "Hair_Long", "Hair_BuzzedFemale"]
HAIR_RGB = [(0.05, 0.04, 0.04), (0.1, 0.07, 0.05), (0.2, 0.12, 0.07)]
BUILDINGS = list("abcdefghijklmn")
SKY = ["building-skyscraper-" + c for c in "abcde"]


def people(n, x0, x1, y0, y1, z=0.0, seed=1, anims=("Idle_Loop",), rot=0.0, walk_to=None, face_y=None):
    """n people spread over a rectangle; each gets its own clothes, hair and animation. `walk_to` = x shift for walkers;
    `face_y` makes them all face that y (e.g. the rail they wait beside) instead of a random heading."""
    r = random.Random(seed)
    out = []
    for i in range(n):
        fem = r.random() < 0.45
        anim = r.choice(anims)
        p = {"kind": "person", "at": [round(r.uniform(x0, x1), 3), round(r.uniform(y0, y1), 3), z], "rot": rot + r.uniform(-15, 15),
             "shirt": list(r.choice(SHIRTS)), "pants": list(r.choice(PANTS)), "skin": list(r.choice(SKINS)),
             "hair": r.choice(HAIRS_F if fem else HAIRS_M), "hair_rgb": list(r.choice(HAIR_RGB)),
             "sex": "Female" if fem else "Male", "anim": anim}
        if face_y is not None:                       # everyone looks at the same line (the track, a stage...)
            p["face"] = [p["at"][0] + r.uniform(-0.15, 0.15), face_y]
            del p["rot"]
        if walk_to is not None and anim.startswith("Walk"):
            p["move"] = {"to": [p["at"][0] + walk_to, p["at"][1], z]}
        out.append(p)
    return out


ZONE = "bekasi"          # "bekasi" (shophouses, kampung roofs, apartments) or "sudirman" (glass towers); a spec switches it per section


def gedung_prop(kind, at, w, d, h, seed, rot=0.0):
    return {"kind": "build", "name": "gedung", "args": {"kind": kind, "at": [round(at[0], 2), round(at[1], 2), 0.0], "rot": rot, "w": w, "d": d, "h": h, "seed": seed}}


def skyline(y=5.0, x0=-6.0, x1=6.0, seed=2, step=0.95, tall_every=4, rot=180, zone=None):
    """A row of buildings standing at depth y, drawn from the zone's real building types (kit.gedung)."""
    z = zone or ZONE
    r = random.Random(seed)
    out, x, k = [], x0, 0
    while x <= x1:
        if z == "sudirman":
            kind = r.choices(("menara_kaca", "menara_kembar", "wisma46", "apartemen", "ruko"), (55, 10, 12, 8, 6))[0]
            h = r.uniform(1.5, 2.6)
        else:
            kind = r.choices(("ruko", "kampung", "apartemen", "menara_kaca"), (38, 22, 22, 12))[0]
            h = r.uniform(0.7, 1.3) if kind in ("apartemen", "menara_kaca") else 0.4
        w = 0.55 if kind in ("menara_kaca", "wisma46") else 1.0 if kind == "menara_kembar" else 0.9
        out.append(gedung_prop(kind, (x, y + r.uniform(-0.2, 0.2)), w, w if kind != "ruko" else 0.4, h, r.randrange(1000)))
        x += step + (0.35 if kind == "menara_kembar" else 0)
        k += 1
    return out


def street(y=-1.5, x0=-8, x1=8, rot=0):
    return [{"kind": "asset", "name": "road-straight", "at": [float(x), y, 0], "rot": rot} for x in range(int(x0), int(x1) + 1)]


def tracks(y=2.0, x0=-6.0, x1=6.0, step=0.35, z=0.0):
    out, x = [], x0
    while x <= x1:
        out.append({"kind": "asset", "name": "track-single", "at": [round(x, 2), y, z], "rot": 0, "size": step})
        x += step
    return out


def train(name="krl", at=(0, 2.0, 0.04), rot=90, size=1.0, move=None, cars=2):
    """An Indonesian train (kit.indo_train). `name`: krl | mrt | lrt (old Kenney names still work and mean krl).
    `rot` keeps the old meaning: 90 = travelling toward +x, -90 = toward -x."""
    kind = name if name in ("krl", "mrt", "lrt") else "krl"
    p = {"kind": "build", "name": "train", "args": {"kind": kind, "cars": cars, "at": list(at), "rot": rot - 90}}
    if move:
        p["move"] = move
    return p


def palms(points, size=0.5):
    return {"kind": "trees", "at": [list(p) for p in points], "name": "tree_palmTall", "size": size}


def cam(frm, look, to=None, look_to=None, lens=35, smooth=True):
    c = {"from": list(frm), "look": list(look), "lens": lens, "smooth": smooth}
    if to:
        c["to"] = list(to)
    if look_to:
        c["look_to"] = list(look_to)
    return c


# ---- Indonesian road traffic ------------------------------------------------------------------------------------------
TRAFFIC_MIX = (("motor", 45), ("mpv", 16), ("sedan", 8), ("angkot", 6), ("bus_tj", 5), ("kopaja", 4), ("metromini", 2), ("truk", 5), ("taksi", 6), ("bajaj", 3))


def pick_vehicle(rng, mix=TRAFFIC_MIX):
    total = sum(w for _, w in mix)
    t = rng.uniform(0, total)
    for k, w in mix:
        t -= w
        if t <= 0:
            return k
    return mix[0][0]


def vehicle(kind, at, heading, to=None, seconds=None):
    """A vehicle prop. `heading` in degrees: 0 = toward +x, 90 = +y, 180 = -x, -90 = -y. `to` = where it crawls to."""
    p = {"kind": "build", "name": "kendaraan", "args": {"kind": kind, "at": list(at), "rot": heading}}
    if to is not None:
        p["move"] = {"to": list(to)}
        if seconds:
            p["move"]["seconds"] = seconds
    return p
