"""Film spec: planned Bekasi-Jakarta rail, about five minutes, in five chapters. Writes mrt_jakarta.json.

Facts are PLANS, not built works: every line says "rencana" where the project is not yet built.
"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from scenes import *

P = []          # shots
CH = {"1": ["BEKASI - JAKARTA", "SETIAP PAGI", "yang kita tempuh"], "2": ["RENCANA MRT", "TIMUR-BARAT", "Tomang - Medan Satria"],
      "3": ["KE ARAH TIMUR", "KRL & JALUR GANDA", "Cikampek - Cikarang"], "4": ["STASIUN BEKASI", "EKSTENSI & TOD", "kawasan terpadu"],
      "5": ["BELUM PASTI", "APA YANG MASIH", "menunggu keputusan"]}


def add(ch, text, props, camera, **kw):
    s = {"id": "c%s_%02d" % (ch, len([x for x in P if x["id"].startswith("c" + ch)]) + 1), "narration": text, "title": CH[ch], "props": props, "camera": camera}
    if any(p.get("name") == "cutaway" for p in props):
        s["ground"] = False
    if any(p.get("kind") == "route" for p in props):
        s["ground"], s["sky"] = False, [0.55, 0.75, 0.95]
    s.update(kw)
    P.append(s)


# ---- set-pieces -------------------------------------------------------------------------------------------------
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


def cutaway_scene(seed, with_tbm=True, with_train=True):
    pr = [{"kind": "build", "name": "cutaway", "args": {"at": [0, 0, 0], "width": 4.6, "depth": 0.8, "tunnel_r": 0.28, "tunnel_z": -0.5}},
          {"kind": "build", "name": "cutaway_deep", "args": {}}]
    for x in range(-2, 3):
        pr.append({"kind": "asset", "name": "road-straight", "at": [float(x), -0.1, 0.0], "rot": 90})
    pr += [vehicle("taksi", (-1.0, -0.1, 0.0), 0, to=(1.0, -0.1, 0.0)), vehicle("bus_tj", (0.7, 0.05, 0.0), 180, to=(-0.4, 0.05, 0.0)), vehicle("motor", (-1.6, 0.12, 0.0), 0, to=(1.4, 0.12, 0.0))]
    pr += skyline(1.1, -3.0, 3.0, seed, 0.95)
    if with_train:
        pr.append(train("mrt", at=(-0.2, -0.05, -0.74), size=0.9, move={"to": [0.9, -0.05, -0.74], "smooth": True}))
    if with_tbm:
        pr.append({"kind": "build", "name": "tbm", "args": {"at": [-0.55, -0.05, -0.5]}})
    return pr


def site(seed):
    pr = skyline(3.0, -5, 5, seed) + street(-1.2, -6, 6)
    pr += [{"kind": "build", "name": "crane", "args": {"at": [0.4, 0.2, 0], "height": 1.5}}, {"kind": "build", "name": "crane", "args": {"at": [-1.6, 0.6, 0], "height": 1.2, "rot": 30}},
           {"kind": "asset", "name": "tractor-shovel", "at": [-0.05, -0.45, 0], "rot": 200, "size": 0.35}]
    pr += [{"kind": "asset", "name": "construction-barrier", "at": [x, -0.75, 0], "rot": 0} for x in (-1.2, -0.6, 0.0, 0.6, 1.2)]
    pr += [{"kind": "asset", "name": "construction-cone", "at": [x, -0.9, 0]} for x in (-0.9, -0.3, 0.3, 0.9)]
    pr += people(2, -0.5, 0.5, -0.15, 0.0, 0.0, seed, ("Fixing_Kneeling",), face_y=0.2) + people(1, 0.5, 0.7, -0.2, -0.1, 0.0, seed + 5, ("Idle_Loop",), face_y=0.2)
    return pr


def timeline_blocks(years, y=0.0):
    pr = []
    for i, yr in enumerate(years):
        x = -1.2 + i * 1.2
        pr.append({"kind": "build", "name": "station", "args": {"at": [x, y, 0], "length": 0.9}})
        pr.append({"kind": "label", "text": yr, "at": [x, y - 0.4, 0.62], "size": 0.2, "color": [1, 0.85, 0.2]})
    return pr


def reporter(seed, shirt=(0.2, 0.45, 0.85), kind="krl"):
    """The presenter in front of a passing train (so 'kereta' / 'MRT' in what they say is on screen)."""
    return tracks(1.6, -6, 6) + [train(kind, at=(-0.5, 1.6, 0.04), rot=90, move={"to": [0.6, 1.6, 0.04], "smooth": True})] + [{"kind": "person", "at": [0.0, 0.0, 0.0], "rot": 0, "shirt": list(shirt), "pants": [0.12, 0.14, 0.22], "hair": "Hair_SimpleParted", "anim": "Idle_Talking_Loop", "height": 0.42, "style": "suit", "tie_rgb": [0.7, 0.12, 0.15], "shoes": [0.05, 0.05, 0.06]}] \
        + street(-1.0, -6, 6) + skyline(2.8, -6, 6, seed) + [palms([(-1.4, 0.3, 0), (1.5, 0.4, 0)])]


# ---- cameras ----------------------------------------------------------------------------------------------------
C_PLAT = [cam((-1.6, -2.3, 0.55), (0.1, 1.0, 0.1), (0.4, -2.3, 0.52), (0.1, 1.0, 0.1), 32), cam((0.0, -2.6, 0.6), (0.0, 1.0, 0.1), (0.5, -2.5, 0.55), (0.2, 1.0, 0.1), 32),
          cam((-3.8, 0.1, 0.7), (1.2, 1.0, 0.45), (-3.2, 0.2, 0.7), (1.2, 1.0, 0.45), 34),          # end-on: along the platform toward the train
          cam((0.6, -3.4, 1.7), (0.0, 1.0, 0.2), (-0.3, -3.2, 1.6), (0.0, 1.0, 0.2), 30),            # high and wide from the street side
          cam((1.2, -1.9, 2.3), (0.0, 0.9, 0.0), (-0.6, -1.7, 2.1), (0.0, 0.9, 0.0), 34)]            # bird's-eye over the platform
C_ROAD = [cam((-2.0, -3.3, 0.7), (-0.1, 0.0, 0.3), (0.4, -3.2, 0.65), (0.3, 0.0, 0.3), 30), cam((0.0, -2.6, 0.7), (0.0, 0.2, 0.45), (0.5, -2.2, 0.55), (0.0, 0.2, 0.45), 38)]
C_MAP = [cam((0.0, -1.2, 6.8), (0.0, 0.0, 0.0), (0.1, -0.7, 6.1), (0.0, 0.0, 0.0), 35), cam((-0.2, -1.4, 7.0), (0.0, 0.1, 0.0), (0.2, -0.6, 6.2), (0.0, 0.0, 0.0), 35)]
C_CUT = [cam((0.0, -2.4, 0.0), (0.0, 0, -0.15), (-0.4, -2.3, 0.0), (0.2, 0, -0.15), 34), cam((-0.8, -2.3, 0.0), (-0.4, 0, -0.15), (0.8, -2.3, 0.0), (0.4, 0, -0.15), 34)]
C_TBM = cam((-1.2, -2.2, -0.25), (-0.5, 0.0, -0.5), (-0.4, -2.0, -0.3), (-0.3, 0.0, -0.5), 32)
C_DEPO = cam((0.9, -3.3, 1.1), (0.0, 0.5, 0.4), (-0.5, -3.1, 1.0), (0.0, 0.5, 0.4), 32)
C_SITE = [cam((-0.6, -2.4, 0.5), (0.2, 0.2, 0.65), (0.6, -2.2, 0.45), (0.2, 0.2, 0.65), 38), cam((1.6, -2.4, 0.9), (0.0, 0.2, 0.6), (-1.0, -2.6, 0.8), (0.0, 0.2, 0.6), 38)]
C_AIR = [cam((0.0, -4.6, 3.2), (0.2, 0.0, 0.3), (0.8, -3.8, 2.6), (0.2, 0.0, 0.3), 34), cam((-3.0, -3.0, 2.0), (0.3, 0.0, 0.3), (1.0, -3.6, 2.4), (0.3, 0.0, 0.3), 34)]
C_REP = [cam((0.25, -1.3, 0.32), (0.0, 0.0, 0.5), (0.05, -0.9, 0.34), (0.0, 0.0, 0.5), 40)]

# ---- chapter 1: today -------------------------------------------------------------------------------------------
add("1", "Setiap pagi, ribuan warga Bekasi berangkat ke Jakarta sebelum matahari benar-benar terbit.", platform(11), C_PLAT[0])
add("1", "Kereta datang penuh. Peron sesak, dan banyak yang harus menunggu kereta berikutnya.", platform(12, 14), C_PLAT[2])
add("1", "Sebagian warga bahkan berangkat sebelum subuh, supaya tidak terjebak macet di jalan.", road_scene(17, 4), C_ROAD[0], sky=[0.95, 0.7, 0.45], sun=2.0)
add("1", "Yang tidak naik kereta turun ke jalan. Tol dan arteri menuju Jakarta padat sejak subuh.", highway_aerial(13), cam((-3.4, -3.2, 3.6), (0.4, 2.2, 0.1), (-2.6, -0.6, 3.3), (0.4, 3.6, 0.1), 32), sky=[0.95, 0.7, 0.45], sun=2.0)
import scenes
scenes.ZONE = "sudirman"
add("1", "Bus, taksi, dan sepeda motor berbaris panjang, merayap menuju Sudirman dan Thamrin.", highway_aerial(14, 4), cam((-3.0, -1.4, 1.5), (0.6, 2.4, 0.2), (-1.8, 0.8, 1.5), (0.8, 3.6, 0.2), 34))
scenes.ZONE = "bekasi"
add("1", "Perjalanan yang di peta terlihat dekat, di jam sibuk bisa memakan waktu berjam-jam.", route([[-0.6, -1.8], [0.0, -0.4], [0.7, 1.7]], ["Bekasi", "", "Jakarta"]), C_MAP[0])
add("1", "Karena itu pemerintah menyusun sejumlah rencana jalur kereta baru ke arah timur Jakarta.", route([[-1.1, -1.8], [-0.3, -0.6], [0.6, 0.7], [1.2, 1.8]], ["Bekasi", "Cikarang", "", "Jakarta"]), C_MAP[1])
add("1", "Satu catatan penting: yang kita bahas di sini adalah rencana, belum ada yang selesai dibangun.", reporter(15), C_REP[0])
add("1", "LRT Bekasi sampai Dukuh Atas sudah beroperasi. Kali ini kita bicara tentang yang belum ada.", platform(16, 8, False), C_PLAT[3])

# ---- chapter 2: MRT Timur-Barat ----------------------------------------------------------------------------------
add("2", "Yang pertama adalah MRT Timur-Barat, jalur raksasa yang melintang dari barat ke timur Jakarta.", route([[-1.2, -1.9], [-0.6, -1.0], [0.0, -0.2], [0.5, 0.8], [1.1, 1.8]], ["Tomang", "Semanggi", "Thamrin", "", "Medan Satria"]), C_MAP[0])
add("2", "Tahap pertamanya direncanakan membentang dari Tomang sampai Medan Satria, sepanjang dua puluh empat koma lima kilometer.", route([[-1.2, -1.9], [-0.4, -0.8], [0.3, 0.3], [1.1, 1.8]], ["Tomang", "", "", "Medan Satria"]), C_MAP[1])
scenes.ZONE = "sudirman"
add("2", "Di tengah kota, ruas Thamrin direncanakan berjalan di bawah tanah.", cutaway_scene(21, False), C_CUT[0])
add("2", "Jalan di atasnya tetap ramai, sementara kereta melintas tenang di bawahnya.", cutaway_scene(22, False), C_CUT[1])
add("2", "Untuk menggali terowongan, dipakai mesin bor raksasa yang bekerja pelan di bawah gedung dan jalan.", cutaway_scene(23, True, False), C_TBM)
add("2", "Di sekitar Semanggi, jalurnya direncanakan lewat dekat simpang susun dan pusat perbelanjaan.", [{"kind": "build", "name": "cloverleaf", "args": {"at": [0, 0, 0]}}, {"kind": "build", "name": "mall", "args": {"at": [1.2, -1.3, 0.0]}}] + skyline(2.7, -4, 4, 24, 1.0) + [palms([(-1.4, -1.1, 0), (-1.4, 1.1, 0), (1.5, 1.2, 0)])], C_AIR[0])
scenes.ZONE = "bekasi"
add("2", "Depo keretanya direncanakan berada di Rorotan, tempat kereta dirawat dan dirapikan setiap hari.", [{"kind": "build", "name": "depo", "args": {"at": [0.0, 0.45, 0.0], "length": 2.8, "height": 0.85}}, train("mrt", at=(-0.5, 0.72, 0.04), rot=90), train("mrt", at=(0.5, 0.12, 0.04), rot=90), {"kind": "label", "text": "DEPO ROROTAN", "at": [0.0, -0.3, 0.95], "size": 0.16, "color": [1, 0.85, 0.2]}] + street(-0.9, -6, 6) + skyline(3.5, -5, 5, 25) + site(25)[-3:], C_DEPO)
scenes.ZONE = "sudirman"
add("2", "Stasiun-stasiunnya direncanakan terhubung dengan MRT, LRT, dan KRL yang sudah ada, supaya pindah moda lebih mudah.", platform(20, 12, True, "mrt"), C_PLAT[1])
scenes.ZONE = "bekasi"
add("2", "Dananya direncanakan datang dari pinjaman lembaga pembangunan Jepang, JICA, dan Bank Pembangunan Asia, ADB.", [{"kind": "label", "text": "JICA", "at": [-0.55, 0.0, 0.5], "size": 0.22, "color": [1, 0.9, 0.3]}, {"kind": "label", "text": "ADB", "at": [0.55, 0.0, 0.5], "size": 0.22, "color": [0.4, 0.8, 1]}] + skyline(3.0, -5, 5, 26), cam((0.0, -2.6, 0.7), (0.0, 0.0, 0.5), (0.2, -2.2, 0.6), (0.0, 0.0, 0.5), 34))
add("2", "Konstruksi direncanakan dimulai sekitar tahun dua ribu dua puluh enam, tetapi kabar terbarunya belum terkonfirmasi.", site(27), C_SITE[0])
add("2", "Bila berjalan sesuai rencana, kereta baru beroperasi sekitar tahun dua ribu tiga puluh satu sampai tiga puluh dua.", timeline_blocks(["2026", "2028", "2030", "2032"]) + skyline(3.5, -5, 5, 28), cam((0.0, -3.2, 1.0), (0.0, 0.0, 0.3), (0.3, -2.8, 0.8), (0.3, 0.0, 0.3), 34))
add("2", "Jadi untuk saat ini, MRT Timur-Barat masih rencana. Cek kabar resmi sebelum menyimpulkan apa pun.", reporter(29, kind="mrt"), C_REP[0])

# ---- chapter 3: east line -----------------------------------------------------------------------------------------
add("3", "Sekarang kita bergeser ke timur, ke jalur kereta rel listrik yang selama ini melayani warga Bekasi.", route([[-1.1, -1.8], [-0.5, -0.8], [0.2, 0.2], [0.9, 1.4], [1.3, 2.0]], ["Jakarta", "Bekasi", "Cikarang", "Karawang", "Cikampek"], end=(1.3, 2.0)), C_MAP[1])
add("3", "Ada rencana memperpanjang layanan KRL sampai Cikampek, dengan target sekitar tahun dua ribu dua puluh tujuh sampai dua puluh delapan.", platform(31, 8, True), C_PLAT[4])
add("3", "Artinya warga di timur Bekasi bisa naik kereta komuter tanpa harus berpindah jauh ke stasiun besar.", platform(32, 10, False), C_PLAT[2])
add("3", "Supaya kereta jarak jauh dan komuter tidak saling menunggu, diusulkan jalur ganda berganda antara Bekasi dan Cikarang.", tracks(0.3, -4, 4) + tracks(0.75, -4, 4) + tracks(1.2, -4, 4) + tracks(1.65, -4, 4) + [train(at=(-3.0, 0.75, 0.04), move={"to": [3.0, 0.75, 0.04]}), train("krl", at=(3.0, 1.2, 0.04), rot=-90, move={"to": [-3.0, 1.2, 0.04]})] + skyline(4.0, -6, 6, 33), cam((-2.5, -2.6, 1.4), (0.0, 1.0, 0.2), (1.5, -2.8, 1.2), (0.3, 1.0, 0.2), 32))
add("3", "Selain itu ada rencana menambah jumlah kereta dan memperbanyak jadwal di jam sibuk.", platform(37, 14, True), C_PLAT[0])
add("3", "Tetapi jalur ganda berganda itu belum dianggarkan. Status resminya masih sebatas usulan.", reporter(34, (0.9, 0.5, 0.2)), C_REP[0])
add("3", "Pada dua puluh tujuh April dua ribu dua puluh enam, terjadi kecelakaan kereta di Bekasi Timur. Kejadian itu mengingatkan kita bahwa keselamatan harus selalu jadi prioritas.", [p for p in platform(35, 3, False) if p.get("name") != "kendaraan"] + [{"kind": "asset", "name": "ambulance", "at": [-0.55, -0.7, 0.0], "rot": 20, "size": 0.45}, {"kind": "asset", "name": "police", "at": [0.5, -0.75, 0.0], "rot": -15, "size": 0.42}] + [{"kind": "asset", "name": "cone", "at": [x, -0.45, 0.0], "size": 0.08} for x in (-0.5, 0.0, 0.5)], cam((-0.4, -2.3, 0.55), (0.0, 0.2, 0.2), (0.4, -2.2, 0.55), (0.0, 0.2, 0.2), 32), sun=1.6)
add("3", "Karena itu, peningkatan kapasitas dan keselamatan perlu berjalan bersama pembangunan jalur baru.", viaduct_scene := (street(-1.5) + [{"kind": "build", "name": "viaduct", "args": {"at": [0, 0.6, 0], "length": 7.0}}, train("lrt", at=(-3.4, 0.6, 0.36), size=0.9, move={"to": [2.2, 0.6, 0.36], "smooth": True})] + skyline(3.6, -6, 6, 36)), cam((-1.5, -2.8, 0.7), (0.0, 0.6, 0.35), (1.2, -2.8, 0.7), (0.5, 0.6, 0.35), 32))

# ---- chapter 4: Bekasi station / TOD -------------------------------------------------------------------------------
add("4", "Kembali ke Bekasi, ada rencana pembangunan Stasiun Bekasi Ekstensi di kawasan terpadu.", [{"kind": "build", "name": "station", "args": {"at": [0.0, 0.2, 0.0], "length": 3.0, "name": "BEKASI"}}] + tracks(1.4, -5, 5) + skyline(4.0, -6, 6, 41), C_PLAT[1])
add("4", "Konsepnya transit oriented development, yaitu stasiun, apartemen, dan pusat belanja dibangun menyatu.", [{"kind": "asset", "name": n, "at": [x, 1.2, 0], "rot": 180, "size": s} for n, x, s in (("building-skyscraper-b", -1.8, 1.6), ("building-skyscraper-d", -0.6, 1.9), ("building-skyscraper-c", 0.7, 1.5), ("building-skyscraper-e", 1.9, 1.7))] + [{"kind": "build", "name": "station", "args": {"at": [0.0, -0.4, 0.0], "length": 3.2}}] + people(8, -1.4, 1.4, -0.6, -0.2, 0.05, 42, ("Walk_Formal_Loop", "Idle_Loop"), rot=90, walk_to=0.8), C_AIR[0])
add("4", "Pengembangnya pernah menargetkan peletakan batu pertama pada Juli dua ribu dua puluh enam, tetapi belum ada kabar terbaru yang terkonfirmasi.", site(43), C_SITE[1])
add("4", "Bila lancar, warga bisa turun dari kereta dan langsung sampai ke tempat tinggal atau tempat kerja.", platform(44, 12, True), C_PLAT[3])
add("4", "Ruang publik dan jalur pejalan kaki juga direncanakan di sekitar stasiun, supaya warga nyaman berjalan.", [{"kind": "build", "name": "station", "args": {"at": [0.0, 0.4, 0.0], "length": 3.0}}] + people(10, -1.4, 1.4, -0.5, 0.1, 0.05, 47, ("Walk_Formal_Loop",), rot=90, walk_to=1.0) + skyline(3.8, -6, 6, 47) + [palms([(-1.2, -0.8, 0), (0.0, -0.8, 0), (1.2, -0.8, 0)])], C_PLAT[0])
add("4", "Tentu rencana ini bergantung pada izin, pendanaan, dan koordinasi banyak pihak.", reporter(45), C_REP[0])
add("4", "Karena itu jadwalnya bisa bergeser, dan angka yang kita sebut di sini adalah target, bukan kepastian.", timeline_blocks(["2026", "2027", "2028"]) + skyline(3.5, -5, 5, 46), cam((0.0, -3.0, 1.0), (0.0, 0.0, 0.3), (0.3, -2.7, 0.8), (0.2, 0.0, 0.3), 34))

# ---- chapter 5: what is uncertain ----------------------------------------------------------------------------------
add("5", "Ada juga gagasan yang lebih besar, yaitu MRT dari Cikarang sampai Balaraja sepanjang kira-kira delapan puluh empat kilometer.", route([[-1.3, -1.9], [-0.7, -0.9], [0.0, 0.0], [0.7, 0.9], [1.3, 1.9]], ["Cikarang", "", "Jakarta", "", "Balaraja"]), C_MAP[0])
add("5", "Gagasan itu masih tahap awal, jadi belum ada jadwal pasti dan belum ada kepastian pendanaan.", reporter(51, (0.5, 0.4, 0.8)), C_REP[0])
add("5", "Kalau semua rencana ini berjalan, waktu tempuh Bekasi ke Jakarta bisa jauh lebih singkat.", route([[-0.6, -1.8], [0.0, -0.4], [0.7, 1.7]], ["Bekasi", "", "Jakarta"]), C_MAP[1])
add("5", "Jadi apa yang pasti? Yang pasti adalah kebutuhan warga Bekasi akan transportasi yang cepat dan terjangkau.", platform(52, 14, False), C_PLAT[4])
add("5", "Yang belum pasti adalah kapan jalur-jalur baru itu mulai dibangun dan kapan bisa dipakai.", [{"kind": "label", "text": "?", "at": [0.0, 0.0, 0.5], "size": 1.4, "color": [1, 0.85, 0.2]}] + skyline(3.6, -6, 6, 53), cam((0.0, -3.0, 0.7), (0.0, 0.0, 0.6), (0.2, -2.5, 0.6), (0.0, 0.0, 0.6), 34))
add("5", "Sampai ada keputusan resmi, tetap rujuk pada kabar dari pemerintah dan operator kereta.", reporter(54), C_REP[0])
add("5", "Tapi itu semua masih andai-andai. Kita tunggu keputusan dan jadwal resminya.", reporter(56, (0.8, 0.3, 0.3)), C_REP[0])
add("5", "Terima kasih sudah menonton. Ini rangkuman rencana kereta Bekasi menuju Jakarta, dan kita pantau terus kabarnya.", road_scene(55, 4), C_ROAD[1], sky=[0.95, 0.65, 0.4], sun=2.4)

# ---- fixes from the sentence-vs-picture review: each shot must SHOW what its sentence says ---------------------------
def L(text, at, size=0.22, color=(1, 0.85, 0.2)):
    return {"kind": "label", "text": text, "at": list(at), "size": size, "color": list(color)}


def fix(sid, props=None, add_props=(), camera=None, **kw):
    sh = next(x for x in P if x["id"] == sid)
    if props is not None:
        sh["props"] = props
    sh["props"] = sh["props"] + list(add_props)
    if camera is not None:
        sh["camera"] = camera
    sh.update(kw)
    for p in sh["props"]:
        if p.get("kind") == "route":
            sh["ground"], sh["sky"] = False, [0.55, 0.75, 0.95]


def station_named(props, name):
    for p in props:
        if p.get("name") == "station":
            p["args"]["name"] = name
    return props


fix("c1_03", add_props=people(7, -1.8, -0.2, -0.45, -0.25, 0.0, 61, ("Walk_Formal_Loop",), rot=90, walk_to=2.2))              # people leave home before dawn
fix("c1_08", props=[{"kind": "build", "name": "note", "args": {}}], camera=cam((0.0, -4.2, 1.0), (0.0, 0.0, 1.0), (0.0, -3.6, 1.0), (0.0, 0.0, 1.0), 34), ground=False, sky=[0.93, 0.9, 0.84])
fix("c1_09", props=platform(16, 8, False, "lrt"), add_props=[L("LRT BEKASI - DUKUH ATAS", (-1.0, 0.7, 0.78), 0.12, (1, 1, 1)), L("SUDAH BEROPERASI", (-0.6, 0.7, 0.62), 0.1, (0.4, 1, 0.5))])
fix("c2_02", add_props=[L("24,5 KM", (-0.3, 0.0, 0.3), 0.32)])
fix("c2_08", props=tracks(-0.6, -4, 4) + tracks(0.2, -4, 4) + tracks(1.0, -4, 4)
    + [train("krl", at=(0.2, -0.6, 0.04), rot=90), train("mrt", at=(0.2, 0.2, 0.04), rot=90), train("lrt", at=(0.2, 1.0, 0.04), rot=90),
       {"kind": "build", "name": "station", "args": {"at": [0.2, -1.2, 0.0], "length": 3.4}}]
    + people(8, -1.2, 1.4, -1.35, -1.05, 0.05, 28, ("Walk_Formal_Loop",), rot=90, walk_to=1.2) + skyline(3.2, -5, 5, 28)
    + [L("KRL", (-2.1, -0.6, 0.25), 0.2, (1, 0.5, 0.2)), L("MRT", (-2.1, 0.2, 0.25), 0.2, (0.4, 0.7, 1)), L("LRT", (-2.1, 1.0, 0.25), 0.2, (1, 0.4, 0.4))],
    camera=cam((-1.6, -4.0, 2.8), (0.2, 0.4, 0.2), (0.6, -3.6, 2.5), (0.2, 0.4, 0.2), 34))
fix("c2_09", add_props=[])
fix("c2_11", props=timeline_blocks(["2031", "2032"]) + skyline(3.5, -5, 5, 28) + [train("mrt", at=(0.3, 0.8, 0.04), rot=90, move={"to": [1.6, 0.8, 0.04], "smooth": True}), L("MRT BEROPERASI", (-0.9, -0.9, 0.8), 0.16, (0.4, 0.8, 1))],
    camera=cam((0.0, -3.4, 1.0), (0.0, 0.0, 0.3), (0.3, -3.0, 0.9), (0.3, 0.0, 0.3), 34))
fix("c3_02", props=route([[-1.3, -1.8], [-0.4, -0.5], [0.5, 0.8], [1.2, 1.9]], ["Jakarta", "Bekasi", "Cikarang", "Cikampek"]) , add_props=[L("2027 - 2028", (-0.5, -0.2, 0.3), 0.3)], camera=C_MAP[1])
station_named(P[[x["id"] for x in P].index("c3_03")]["props"], "CIKARANG")
fix("c3_05", add_props=tracks(1.75, -6, 6) + [train("krl", at=(-2.4, 1.75, 0.04), rot=90, move={"to": [1.5, 1.75, 0.04], "seconds": 3.0, "smooth": True}), L("LEBIH SERING", (-0.7, 0.7, 0.78), 0.14)])
fix("c3_06", add_props=[L("USULAN", (-0.35, 0.5, 0.95), 0.22)])
fix("c3_07", add_props=[L("KESELAMATAN", (-0.95, 0.7, 0.78), 0.18, (1, 1, 1))])
fix("c4_04", props=platform(44, 3, True) + people(8, -1.3, 0.3, 0.5, 0.9, 0.05, 45, ("Walk_Formal_Loop",), rot=90, walk_to=1.4)[0:0] + people(8, -1.3, 0.3, 0.5, 0.9, 0.05, 45, ("Walk_Formal_Loop",), rot=90, walk_to=1.4))
fix("c4_06", add_props=[L("IZIN", (-1.0, 0.4, 1.0), 0.18), L("DANA", (-0.15, 0.4, 1.0), 0.18), L("KOORDINASI", (0.4, 0.4, 0.8), 0.14)])
fix("c4_07", props=timeline_blocks(["2026", "2027", "2028"]) + skyline(3.5, -5, 5, 46) + [L("TARGET, BUKAN KEPASTIAN", (-1.4, -0.9, 1.0), 0.13, (1, 1, 1))],
    camera=cam((0.0, -4.4, 1.2), (0.0, 0.0, 0.3), (0.3, -4.0, 1.0), (0.2, 0.0, 0.3), 34))
fix("c5_02", add_props=[L("JADWAL ?", (-1.0, 0.4, 1.0), 0.18), L("DANA ?", (0.1, 0.4, 0.8), 0.18)])
fix("c5_03", add_props=[L("LEBIH CEPAT", (-0.1, -0.1, 0.3), 0.3)])
fix("c4_02", add_props=[gedung_prop("apartemen", (-1.6, 1.0), 0.8, 0.5, 1.0, 7), gedung_prop("menara_kaca", (1.8, 1.0), 0.5, 0.5, 1.6, 8)])
fix("c5_07", add_props=[L("?", (-0.15, 0.4, 1.0), 0.5)])
fix("c5_08", props=platform(57, 9, True), camera=C_PLAT[1], sky=[0.95, 0.65, 0.4], sun=2.4)


# ---- maps on real geography (stations: real coordinates, see mapdata.STATIONS) -----------------------------------------
def realroute(base, stops, names=None):
    return [{"kind": "route", "basemap": base, "stops": stops, "names": names or stops}]


fix("c1_06", props=realroute("bj", ["Bekasi", "Dukuh Atas"]), camera=C_MAP[0])
fix("c1_07", props=realroute("bje", ["Dukuh Atas", "Manggarai", "Bekasi", "Cikarang"]), camera=C_MAP[1])
fix("c2_01", props=realroute("mrt", ["Tomang", "Semanggi", "Thamrin", "Medan Satria"]), camera=C_MAP[0])
fix("c2_02", props=realroute("mrt", ["Tomang", "Semanggi", "Thamrin", "Medan Satria"]), add_props=[], camera=C_MAP[1])
fix("c3_01", props=realroute("bje", ["Manggarai", "Cawang", "Bekasi"]), camera=C_MAP[0])
fix("c3_02", props=realroute("bkc", ["Bekasi", "Cikarang", "Karawang", "Cikampek"]), add_props=[], camera=C_MAP[1])
fix("c5_01", props=realroute("cb", ["Balaraja", "Tomang", "Dukuh Atas", "Bekasi", "Cikarang"]), camera=C_MAP[0])
fix("c5_03", props=realroute("bj", ["Bekasi", "Dukuh Atas"]), camera=C_MAP[1])

json.dump({"fps": 20, "min_seconds": 4.5, "voice": "o5s6XRBkPSTD4syv6mZg", "title": CH["1"], "shots": P}, open(os.path.join(os.path.dirname(__file__), "mrt_jakarta.json"), "w"), ensure_ascii=False, indent=1)
words = sum(len(s["narration"].split()) for s in P)
print("shots", len(P), "words", words, "est seconds", round(words / 2.6))
