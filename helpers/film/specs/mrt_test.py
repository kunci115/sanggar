"""Test spec: four shots of the MRT chapter, to check composition. Writes mrt_test.json."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from scenes import *

shots = []
shots.append({"id": "t1_platform", "narration": "Setiap pagi, warga Bekasi berdesakan di peron menuju Jakarta.",
    "props": street(-1.6) + skyline(5.0) + tracks(2.0) + [train(move={"to": [1.2, 2.0, 0.04], "seconds": 4.0, "smooth": True}, at=(-3.5, 2.0, 0.04)),
        {"kind": "build", "name": "station", "args": {"at": [0.0, 0.6, 0.0], "length": 3.2}}] + people(9, -1.4, 1.4, 0.4, 0.8, 0.05, 3, ("Idle_Loop", "Idle_Talking_Loop", "Walk_Loop"), rot=180),
    "camera": cam((-1.8, -1.0, 0.45), (0.2, 0.6, 0.25), (0.8, -1.2, 0.4), (0.2, 0.6, 0.25))})
shots.append({"id": "t2_map", "narration": "Rencana MRT Timur-Barat dari Tomang sampai Medan Satria.",
    "ground": False, "sky": [0.1, 0.16, 0.3],
    "props": [{"kind": "route", "points": [[-1.1, -1.8], [-0.6, -1.0], [0.0, -0.2], [0.5, 0.8], [1.0, 1.7]], "names": ["Tomang", "Semanggi", "Thamrin", "Pulogadung", "Medan Satria"], "size": [3.4, 5.0], "at": [0, 0, 0]}],
    "camera": cam((0, -4.0, 4.2), (0, 0, 0), (0.2, -3.2, 3.2), (0, 0.3, 0), 35)})
shots.append({"id": "t3_cut", "narration": "Ruas Thamrin direncanakan di bawah tanah, jadi jalan di atasnya tetap ramai.",
    "ground": False, "sky": [0.45, 0.7, 0.95],
    "props": [{"kind": "build", "name": "cutaway", "args": {"at": [0, 0, 0], "width": 4.0, "depth": 0.8, "tunnel_r": 0.28, "tunnel_z": -0.5}},
        {"kind": "asset", "name": "road-straight", "at": [0.0, -0.1, 0.0], "rot": 90}, {"kind": "asset", "name": "road-straight", "at": [1.0, -0.1, 0.0], "rot": 90}, {"kind": "asset", "name": "road-straight", "at": [-1.0, -0.1, 0.0], "rot": 90},
        {"kind": "asset", "name": "taxi", "at": [-1.2, -0.1, 0.02], "rot": 90, "move": {"to": [1.4, -0.1, 0.02]}},
        {"kind": "asset", "name": "bus-x", "at": [0, 0, 0]} if False else {"kind": "build", "name": "bus", "args": {"at": [1.4, 0.05, 0.02], "rot": 0}},
        train(at=(-1.0, -0.05, -0.74), size=0.9, move={"to": [1.0, -0.05, -0.74], "smooth": True})] + skyline(0.9, -2.5, 2.5, 4, 0.9) + [
        {"kind": "build", "name": "tbm", "args": {"at": [-1.7, -0.05, -0.5]}}],
    "camera": cam((0.4, -2.4, -0.25), (0.0, 0.0, -0.45), (-0.2, -2.2, -0.2), (0.0, 0.0, -0.45))})
shots.append({"id": "t4_semanggi", "narration": "Di Semanggi, jalurnya melewati bawah simpang susun dan Plaza Semanggi.",
    "props": [{"kind": "build", "name": "cloverleaf", "args": {"at": [0, 0, 0]}}, {"kind": "build", "name": "mall", "args": {"at": [1.2, -1.3, 0.0]}}]
        + skyline(2.6, -3.5, 3.5, 5, 1.0) + [palms([(-1.3, -1.1, 0), (-1.3, 1.1, 0), (1.4, 1.2, 0)])]
        + [{"kind": "asset", "name": "taxi", "at": [-0.3, -1.5, 0.02], "rot": 90, "size": 0.2, "move": {"to": [0.4, 0.0, 0.02]}}],
    "camera": cam((0.0, -3.6, 2.6), (0.2, 0.0, 0.3), (0.6, -3.0, 2.2), (0.2, 0.0, 0.3))})
json.dump({"fps": 20, "title": ["RENCANA MRT", "TIMUR-BARAT", "Bekasi - Jakarta"], "shots": shots}, open(os.path.join(os.path.dirname(__file__), "mrt_test.json"), "w"), indent=1)
print("ok", len(shots))
