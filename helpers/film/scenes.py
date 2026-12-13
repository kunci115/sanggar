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


PERSON_H = 0.30                       # same as kit.PERSON_H (scenes.py does not import Blender)
WALK_BODY_SPEED = 0.78                # metres per second of the library walk, measured on the foot while it is on the ground
DENIM = [(0.16, 0.26, 0.5), (0.2, 0.32, 0.58), (0.1, 0.17, 0.36)]
BAHAN = [(0.12, 0.12, 0.14), (0.25, 0.25, 0.28), (0.4, 0.34, 0.26), (0.18, 0.2, 0.3)]          # trousers
SUIT = [(0.1, 0.12, 0.22), (0.12, 0.12, 0.14), (0.28, 0.28, 0.32)]
KEMEJA = [(0.92, 0.92, 0.95), (0.7, 0.82, 0.95), (0.95, 0.85, 0.75), (0.75, 0.9, 0.8), (0.85, 0.85, 0.9)]
BAG = [(0.15, 0.4, 0.2), (0.7, 0.5, 0.1), (0.15, 0.2, 0.45), (0.5, 0.1, 0.12), (0.12, 0.12, 0.14), (0.25, 0.15, 0.08)]


def walk_speed(height=PERSON_H):
    """World units per second at which a person of this height must move for the feet not to slide."""
    return WALK_BODY_SPEED * height / 1.82


def outfit(r, fem):
    """A believable Jakarta commuter: office suit and trousers, shirt and trousers, or t-shirt and jeans, with a backpack, a book,
    a briefcase or a handbag on some. Returns the person props for clothes and what they carry."""
    roll = r.random()
    if roll < 0.14 and not fem:
        c = r.choice(SUIT)
        return {"style": "suit", "shirt": list(c), "pants": list(c), "tie_rgb": list(r.choice([(0.7, 0.12, 0.15), (0.15, 0.25, 0.55), (0.9, 0.75, 0.15)])),
                "carry": r.choice(["tas_kerja", "tas_kerja", None]), "carry_rgb": list(r.choice(BAG)), "shoes": [0.05, 0.05, 0.06]}
    if roll < 0.40:
        p = {"style": "kemeja", "shirt": list(r.choice(KEMEJA)), "pants": list(r.choice(BAHAN)), "shoes": [0.08, 0.07, 0.07]}
        p["carry"] = r.choice(["buku", "ransel", "tas_tangan" if fem else None, None, None])
    else:
        p = {"style": "casual", "shirt": list(r.choice(SHIRTS)), "pants": list(r.choice(DENIM)), "shoes": list(r.choice([(0.9, 0.9, 0.9), (0.1, 0.1, 0.12)]))}
        p["carry"] = r.choice(["ransel", "ransel", "buku", "tas_tangan" if fem else None, None])
    p["carry_rgb"] = list(r.choice(BAG))
    return p


def people(n, x0, x1, y0, y1, z=0.0, seed=1, anims=("Idle_Loop",), rot=0.0, walk_to=None, face_y=None):
    """n people spread over a rectangle; each gets its own outfit, hair, carried thing, animation and a different moment in the
    loop (so a crowd never moves in step). `walk_to` = x shift for walkers: they face the way they go and cover it at the speed
    their feet really step (`walk_speed`), so nobody skates. `face_y` makes everyone face that y (the rail they wait beside)."""
    r = random.Random(seed)
    out = []
    for i in range(n):
        fem = r.random() < 0.45
        anim = r.choice(anims)
        p = {"kind": "person", "at": [round(r.uniform(x0, x1), 3), round(r.uniform(y0, y1), 3), z], "rot": rot + r.uniform(-15, 15),
             "skin": list(r.choice(SKINS)), "hair": r.choice(HAIRS_F if fem else HAIRS_M), "hair_rgb": list(r.choice(HAIR_RGB)),
             "sex": "Female" if fem else "Male", "anim": anim, "t0": round(r.uniform(0, 1.3), 2)}
        p.update(outfit(r, fem))
        if face_y is not None:                       # everyone looks at the same line (the track, a stage...)
            p["face"] = [p["at"][0] + r.uniform(-0.15, 0.15), face_y]
            del p["rot"]
        if walk_to is not None and anim.startswith("Walk"):
            p["rot"] = (90 if walk_to > 0 else -90) + r.uniform(-4, 4)
            p.pop("face", None)
            p["move"] = {"to": [p["at"][0] + walk_to, p["at"][1], z], "seconds": round(abs(walk_to) / walk_speed(), 2)}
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


# Indonesian toll roads (PP 15/2005 jo. PP 44/2009, UU 38/2004): only vehicles with four or more wheels. Motorbikes, bajaj, angkot and the
# small city buses (kopaja, metromini) are not allowed; TransJakarta buses run in their own busway, not on the toll road.
# (The few exceptions are separate motorbike-only lanes, e.g. Suramadu and Bali Mandara; none of them is in this film.)
NOT_ON_TOLL = ("motor", "bajaj", "angkot", "kopaja", "metromini", "bus_tj")
TOLL_MIX = tuple((k, w) for k, w in TRAFFIC_MIX if k not in NOT_ON_TOLL)         # cars, taxis and trucks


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
