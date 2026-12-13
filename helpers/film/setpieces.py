"""Set-pieces shared by the film specs (copied from the first film so a new spec does not have to import it)."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenes import *
import scenes


def platform(seed, n=10, train_move=True, kind="krl"):
    """People wait on a platform facing the rail; a train arrives and stops right beside them (rail y=1.15, platform edge y=0.95)."""
    pr = street(-1.0) + skyline(6.0, -7, 7, seed) + tracks(1.15) + [vehicle("taksi", (-1.6, -1.0, 0.0), 0, to=(1.8, -1.0, 0.0)), vehicle("mpv", (1.9, -0.8, 0.0), 180, to=(-1.5, -0.8, 0.0)), vehicle("motor", (-2.4, -1.15, 0.0), 0, to=(1.2, -1.15, 0.0))] + [{"kind": "build", "name": "station", "args": {"at": [0.0, 0.7, 0.0], "length": 3.6}}]
    pr += people(n, -1.2, 1.2, 0.5, 0.9, 0.05, seed, ("Idle_Loop",), face_y=1.15)
    pr.append(train(kind, at=(-2.6, 1.15, 0.04), rot=90, size=1.0, move={"to": [0.3, 1.15, 0.04], "seconds": 2.2, "smooth": True}) if train_move else train(kind, at=(0.3, 1.15, 0.04)))
    return pr


def road_scene(seed, cars=5, y=-0.8):
    import random
    r = random.Random(seed)
    pr = street(y, -9, 9) + street(y + 0.9, -9, 9) + skyline(3.5, -7, 7, seed)
    for i in range(cars + 4):
        kind = pick_vehicle(r)
        x = -2.0 + i * 0.55
        east = i % 2 == 0
        lane = y + (0.05 if not east else 0.9)
        pr.append(vehicle(kind, (x, lane, 0.0), 0 if east else 180, to=(x + (1.0 if east else -1.0), lane, 0.0)))
    pr.append(palms([(-1.8, y - 0.6, 0), (0.5, y - 0.6, 0), (2.0, y - 0.6, 0)]))
    return pr


def highway_aerial(seed, bus_count=0):
    """Drone view in the manner of Tol Becakayu over Jl. KH Noer Ali (Bekasi): an elevated toll road above an arterial, a canal beside it,
    dense low buildings on both sides, Indonesian traffic (motorbikes most, then family cars, angkot, buses, trucks) crawling both ways."""
    import random
    r = random.Random(seed)
    pr = []
    arterial = {-1.0: -1, 0.0: 1, 3.2: -1, 4.2: 1}
    for x in arterial:
        pr += [{"kind": "asset", "name": "road-straight", "at": [x, float(y), 0], "rot": 90} for y in range(-6, 12)]
    pr.append({"kind": "build", "name": "toll", "args": {"at": [-0.5, 3.0, 0.0], "length": 18.0, "width": 1.9, "height": 0.42}})
    pr.append({"kind": "build", "name": "canal", "args": {"at": [1.7, 3.0], "length": 18.0}})
    pr.append({"kind": "build", "name": "viaduct", "args": {"at": [-1.95, 3.0, 0.0], "rot": 90, "length": 18.0, "height": 0.55}})
    pr.append(train("lrt", at=(-1.95, -2.5, 0.535), rot=180, move={"to": [-1.95, 0.5, 0.535]}))        # LRT Bekasi line runs alongside the toll road
    for y in range(-6, 12, 1):
        for bx in (-3.2, -2.2, 5.4, 6.4):
            kind = r.choice(("ruko", "kampung", "kampung", "apartemen"))
            pr.append(gedung_prop(kind, (bx + r.uniform(-0.15, 0.15), y + r.uniform(-0.2, 0.2)), 0.9, 0.9, r.uniform(0.6, 1.0), r.randrange(1000), 90 if bx < 0 else -90))
    mix = TRAFFIC_MIX if bus_count else tuple((k_, w) for k_, w in TRAFFIC_MIX if k_ not in ("bus_tj", "kopaja", "metromini")) + (("bus_tj", 2),)
    lanes = [(x + dx, d, 0.0) for x, d in arterial.items() for dx in (-0.2, 0.2)] + [(-0.5 + dx, d, 0.42) for dx, d in ((-0.75, -1), (-0.4, -1), (0.4, 1), (0.75, 1))]
    for lx, d, z in lanes:
        dense = 0.6 if z < 0.1 else 0.8
        y = -5.5 + r.uniform(0, 0.4)
        while y < 11:
            kind = pick_vehicle(r, mix if z < 0.1 else TOLL_MIX)          # the elevated deck is the toll road: no motorbikes, bajaj or angkot up there
            pr.append(vehicle(kind, (lx, round(y, 2), z + 0.04), 90 if d > 0 else -90, to=(lx, round(y + d * r.uniform(0.5, 1.2), 2), z + 0.04)))
            y += dense * (0.55 if kind == "motor" else 1.0) + r.uniform(0, 0.4)
    return pr


def route(points, names, size=(3.6, 5.2), end=(1.0, 1.7)):
    return [{"kind": "route", "points": points, "names": names, "size": list(size), "at": [0, 0, 0]}]


def site(seed):
    pr = skyline(3.0, -5, 5, seed) + street(-1.2, -6, 6)
    pr += [{"kind": "build", "name": "crane", "args": {"at": [0.4, 0.2, 0], "height": 1.5}}, {"kind": "build", "name": "crane", "args": {"at": [-1.6, 0.6, 0], "height": 1.2, "rot": 30}},
           {"kind": "asset", "name": "tractor-shovel", "at": [-0.05, -0.45, 0], "rot": 200, "size": 0.35}]
    pr += [{"kind": "asset", "name": "construction-barrier", "at": [x, -0.75, 0], "rot": 0} for x in (-1.2, -0.6, 0.0, 0.6, 1.2)]
    pr += [{"kind": "asset", "name": "construction-cone", "at": [x, -0.9, 0]} for x in (-0.9, -0.3, 0.3, 0.9)]
    pr += people(2, -0.5, 0.5, -0.15, 0.0, 0.0, seed, ("Fixing_Kneeling",), face_y=0.2) + people(1, 0.5, 0.7, -0.2, -0.1, 0.0, seed + 5, ("Idle_Loop",), face_y=0.2)
    return pr


def reporter(seed, shirt=(0.2, 0.45, 0.85), kind="krl"):
    """The presenter in front of a passing train (so 'kereta' / 'MRT' in what they say is on screen)."""
    return tracks(1.6, -6, 6) + [train(kind, at=(-0.5, 1.6, 0.04), rot=90, move={"to": [0.6, 1.6, 0.04], "smooth": True})] + [{"kind": "person", "at": [0.0, 0.0, 0.0], "rot": 0, "shirt": list(shirt), "pants": [0.12, 0.14, 0.22], "hair": "Hair_SimpleParted", "anim": "Idle_Talking_Loop", "height": 0.42, "style": "suit", "tie_rgb": [0.7, 0.12, 0.15], "shoes": [0.05, 0.05, 0.06]}] \
        + street(-1.0, -6, 6) + skyline(2.8, -6, 6, seed) + [palms([(-1.4, 0.3, 0), (1.5, 0.4, 0)])]

