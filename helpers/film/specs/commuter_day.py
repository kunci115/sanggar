"""Film spec (new prompt): "Sehari bersama Rani", a Bekasi commuter's day by KRL to Sudirman and back. Writes commuter_day.json.

Prompt as a user would give it: "Buat video reporter sekitar 3 menit tentang sehari seorang pekerja yang berangkat dari kampung di Bekasi,
naik ojek, naik KRL lewat Manggarai ke Sudirman, bekerja, lalu pulang sore hari. Pagi, siang, sore, dan malam harus terlihat berbeda."
Only things that exist today appear here (KRL, Manggarai, Sudirman, Dukuh Atas); nothing planned, nothing with a made-up number.
"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from scenes import *
from setpieces import *
import scenes

P = []
CH = {"1": ["PAGI", "KAMPUNG DI BEKASI", "pukul lima"], "2": ["DI JALUR", "KRL KE JAKARTA", "Bekasi - Manggarai"],
      "3": ["SIANG", "KOTA SUDIRMAN", "gedung kaca"], "4": ["SORE & MALAM", "PULANG KE BEKASI", "lampu kampung"]}
BRIEFS = {
 "c1_01": "Dawn, orange sky. A narrow lane in a Bekasi kampung: low houses packed on both sides, palm trees. Rani, a woman with her hair in a bun, white shirt, dark trousers and a red backpack, walks along the lane; a few residents walk or stand and one scooter passes. Slow tracking camera.",
 "c1_02": "Dawn, orange sky. A quiet road in Bekasi with a few scooters and cars driving slowly, low buildings along it and a railway station canopy in the background. Side tracking camera.",
 "c1_03": "Dawn, orange sky. In front of a Bekasi station canopy about ten commuters walk or stand on the street, some with backpacks and some holding books; low buildings behind them.",
 "c1_04": "Dawn, orange sky. About nine commuters wait on a station platform facing the track while an electric KRL commuter train slides in beside them; a street with a few vehicles behind.",
 "c2_01": "Midday. A silver KRL commuter train runs along an elevated viaduct beside a small canal, low houses and a skyline behind; side tracking camera at street level.",
 "c2_02": "Dawn light. High aerial view of an elevated toll road packed with slow cars and trucks only, no motorbikes on it; beside it an LRT viaduct and a canal, dense low buildings, and an arterial road below.",
 "c2_03": "Dawn light. Low aerial view of the arterial road below the toll road: motorbikes, buses, taxis and cars crawling in long lines; the elevated toll road and an LRT viaduct beside it.",
 "c2_04": "Midday. A KRL commuter train stopped at a platform that has a sign reading MANGGARAI; about twelve passengers on the platform, a street with vehicles and low buildings behind.",
 "c2_05": "Midday. A crowded station platform with about sixteen people standing close together and a KRL train waiting at the platform; street and low buildings behind.",
 "c2_06": "A flat map of the Jakarta and Bekasi area seen straight from above, with a route line running from Bekasi through Manggarai to Dukuh Atas and a small label at each stop; slow zoom in.",
 "c3_01": "Midday. A KRL train runs on an elevated viaduct in front of a row of tall glass towers in Sudirman; camera at street level moving sideways.",
 "c3_02": "Midday. A station platform with a sign reading DUKUH ATAS, an MRT train stopped at it, about twelve passengers waiting, glass towers behind.",
 "c3_03": "Midday. A wide sidewalk with about fourteen office workers walking in one direction, palm trees, glass towers behind; camera moves along with them.",
 "c3_04": "Midday. A male presenter in a dark suit and red tie stands talking to camera in front of a KRL train that rolls slowly past on the track behind him; a street and glass towers behind.",
 "c3_05": "Midday. A street with a line of cars and sky-blue taxis moving slowly and a few scooters, glass towers behind; camera low at the roadside.",
 "c4_01": "Sunset, orange sky. Glass towers in Sudirman glowing orange, palm trees in the foreground and an empty street; slow camera.",
 "c4_02": "Sunset, orange sky. A road with a long line of buses, taxis, cars and scooters crawling, glass towers behind.",
 "c4_03": "Sunset, orange sky. A station platform with about fourteen waiting passengers while a KRL train slides in beside them.",
 "c4_04": "Night, dark blue sky. A kampung lane in Bekasi with low houses, palm trees, a few residents and one scooter; Rani, in a white shirt with a red backpack, walks along it.",
 "c4_05": "Night, dark blue sky. A male presenter in a dark suit and blue tie talks to camera in front of a KRL train rolling slowly past on the track behind him; low buildings behind."
}
LOOK = "Stylised 3D cartoon look: low-poly shapes, flat bright colours, soft shadows, simple dark outlines. Vertical 9:16. No captions, no logos, no watermark."
AVOID = "captions, subtitles, watermark, logo, motorbikes on a toll road, distorted faces, extra limbs"
DAWN, DUSK, NIGHT = dict(sky=[0.95, 0.7, 0.45], sun=2.0), dict(sky=[0.95, 0.5, 0.32], sun=1.5), dict(sky=[0.06, 0.08, 0.2], sun=0.25)
NOON = dict(sky=[0.5, 0.75, 0.98], sun=3.2)


def add(ch, text, props, camera, **kw):
    s = {"id": "c%s_%02d" % (ch, len([x for x in P if x["id"].startswith("c" + ch)]) + 1), "narration": text, "title": CH[ch], "props": props, "camera": camera}
    if any(p.get("kind") == "route" for p in props):
        s["ground"], s["sky"] = False, [0.55, 0.75, 0.95]
    s.update(kw)
    s["brief"] = BRIEFS[s["id"]]            # ONE description of the shot, sent unchanged to the local renderer's check and to the cloud
    P.append(s)


def L(text, at, size=0.2, color=(1, 0.85, 0.2)):
    return {"kind": "label", "text": text, "at": list(at), "size": size, "color": list(color)}


def kampung(seed, n=7):
    """Narrow lane of a Bekasi kampung: low houses packed on both sides, palms, a few residents, a motorbike."""
    import random
    r = random.Random(seed)
    pr = street(-0.2, -6, 6) + [palms([(-1.4, -0.9, 0), (0.6, -0.95, 0), (1.9, -0.9, 0)])]
    for x in range(-6, 7):
        for side, y in ((1, 0.7), (-1, -1.1)):
            pr.append(gedung_prop("kampung" if r.random() < 0.75 else "ruko", (x + r.uniform(-0.1, 0.1), y + side * r.uniform(0.0, 0.15)), 0.85, 0.85, r.uniform(0.35, 0.6), r.randrange(1000), 90 if side > 0 else -90))
    pr += people(n, -1.4, 1.4, -0.35, -0.05, 0.0, seed, ("Walk_Formal_Loop", "Idle_Loop"), rot=90, walk_to=1.2)
    pr.append(vehicle("motor", (-2.0, -0.12, 0.0), 0, to=(1.8, -0.12, 0.0)))
    return pr


def rani(seed):
    """Rani, the person the story follows: a woman in office clothes with a backpack, walking."""
    return [{"kind": "person", "at": [-0.6, -0.3, 0.0], "rot": 90, "sex": "Female", "hair": "Hair_Buns", "hair_rgb": [0.05, 0.04, 0.04], "shirt": [0.95, 0.95, 0.97], "pants": [0.12, 0.12, 0.16], "skin": [0.78, 0.55, 0.4], "style": "kemeja", "carry": "ransel", "carry_rgb": [0.5, 0.1, 0.12], "shoes": [0.06, 0.06, 0.07], "anim": "Walk_Formal_Loop", "height": 0.34, "move": {"to": [0.9, -0.3, 0.0], "seconds": round(1.5 / walk_speed(0.34), 2)}}]


C_PLAT = [cam((-1.6, -2.3, 0.55), (0.1, 1.0, 0.1), (0.4, -2.3, 0.52), (0.1, 1.0, 0.1), 32), cam((0.0, -2.6, 0.6), (0.0, 1.0, 0.1), (0.5, -2.5, 0.55), (0.2, 1.0, 0.1), 32),
          cam((-3.8, 0.1, 0.7), (1.2, 1.0, 0.45), (-3.2, 0.2, 0.7), (1.2, 1.0, 0.45), 34), cam((0.6, -3.4, 1.7), (0.0, 1.0, 0.2), (-0.3, -3.2, 1.6), (0.0, 1.0, 0.2), 30),
          cam((1.2, -1.9, 2.3), (0.0, 0.9, 0.0), (-0.6, -1.7, 2.1), (0.0, 0.9, 0.0), 34)]
C_ROAD = [cam((-2.0, -3.3, 0.7), (-0.1, 0.0, 0.3), (0.4, -3.2, 0.65), (0.3, 0.0, 0.3), 30), cam((0.0, -2.6, 0.7), (0.0, 0.2, 0.45), (0.5, -2.2, 0.55), (0.0, 0.2, 0.45), 38)]
C_MAP = [cam((0.0, -1.2, 6.8), (0.0, 0.0, 0.0), (0.1, -0.7, 6.1), (0.0, 0.0, 0.0), 35)]
C_REP = [cam((0.25, -1.3, 0.32), (0.0, 0.0, 0.5), (0.05, -0.9, 0.34), (0.0, 0.0, 0.5), 40)]
C_KAMP = [cam((-1.6, -1.5, 0.45), (0.3, -0.2, 0.2), (0.4, -1.4, 0.4), (0.5, -0.2, 0.2), 34), cam((2.2, -1.2, 0.3), (-0.2, -0.2, 0.2), (0.8, -1.4, 0.35), (-0.2, -0.2, 0.2), 36)]

# ---- 1: morning in the kampung ------------------------------------------------------------------------------------
scenes.ZONE = "bekasi"
add("1", "Pukul lima pagi di sebuah kampung di Bekasi. Rani sudah rapi, bersiap berangkat kerja ke Jakarta.", kampung(71) + rani(71), C_KAMP[0], **DAWN)
add("1", "Ke stasiun, Rani naik ojek. Jalan kampung masih lengang, hanya ada beberapa motor.", road_scene(72, 3) + [{"kind": "build", "name": "station", "args": {"at": [1.6, 1.0, 0.0], "length": 2.4, "name": "BEKASI"}}], C_ROAD[0], **DAWN)
add("1", "Di depan stasiun, warga mulai ramai. Ada yang membawa tas, ada yang membawa buku.", [{"kind": "build", "name": "station", "args": {"at": [0.0, 0.2, 0.0], "length": 3.0, "name": "BEKASI"}}] + street(-0.9, -6, 6) + skyline(4.0, -6, 6, 73) + people(10, -1.4, 1.4, -0.7, -0.2, 0.0, 73, ("Walk_Formal_Loop", "Idle_Loop"), rot=90, walk_to=1.0), C_PLAT[1], **DAWN)
add("1", "Rani naik ke peron. Dari arah timur, kereta sudah terlihat mendekat.", platform(74, 9, True, "krl"), C_PLAT[0], **DAWN)

# ---- 2: on the line -------------------------------------------------------------------------------------------------
add("2", "Kereta melaju melewati permukiman padat dan sungai kecil di sepanjang jalur.", street(-1.5) + [{"kind": "build", "name": "viaduct", "args": {"at": [0, 0.6, 0], "length": 7.0}}, train("krl", at=(-3.4, 0.6, 0.36), size=0.9, move={"to": [2.2, 0.6, 0.36], "smooth": True}), {"kind": "build", "name": "canal", "args": {"at": [0.0, -0.9], "length": 12.0}}] + skyline(3.6, -6, 6, 75),
    cam((-1.5, -2.8, 0.7), (0.0, 0.6, 0.35), (1.2, -2.8, 0.7), (0.5, 0.6, 0.35), 32), **NOON)
scenes.ZONE = "sudirman"
add("2", "Di dekat rel, jalan tol sudah padat oleh mobil dan truk yang merayap.", highway_aerial(76), cam((-3.4, -3.2, 3.6), (0.4, 2.2, 0.1), (-2.6, -0.6, 3.3), (0.4, 3.6, 0.1), 32), **DAWN)
add("2", "Sementara di jalan arteri di bawahnya, motor dan bus berbaris panjang.", highway_aerial(77, 4), cam((-3.0, -1.4, 1.5), (0.6, 2.4, 0.2), (-1.8, 0.8, 1.5), (0.8, 3.6, 0.2), 34), **DAWN)
scenes.ZONE = "bekasi"
add("2", "Kereta berhenti di Stasiun Manggarai, salah satu titik pindah jalur utama di Jakarta.", [p for p in platform(78, 12, True, "krl")] + [L("MANGGARAI", (-0.9, 0.7, 0.85), 0.16, (1, 1, 1))], C_PLAT[3], **NOON)
add("2", "Banyak penumpang turun dan naik. Peron menjadi ramai dalam hitungan menit.", platform(79, 16, False), C_PLAT[2], **NOON)
add("2", "Rute Rani hari ini: dari Bekasi, lewat Manggarai, sampai ke Sudirman.", route([[-0.5, -1.5], [0.2, 0.0], [0.5, 0.5]], ["Bekasi", "Manggarai", "Dukuh Atas"]), C_MAP[0])

# ---- 3: midday in the city ------------------------------------------------------------------------------------------
scenes.ZONE = "sudirman"
add("3", "Dari Manggarai, Rani lanjut ke Sudirman. Gedung kaca menjulang di kanan dan kiri.", street(-1.5) + [{"kind": "build", "name": "viaduct", "args": {"at": [0, 0.6, 0], "length": 7.0}}, train("krl", at=(-3.4, 0.6, 0.36), size=0.9, move={"to": [2.2, 0.6, 0.36], "smooth": True})] + skyline(1.6, -6, 6, 81, 0.9), cam((-1.5, -2.6, 0.5), (0.0, 0.8, 0.6), (1.2, -2.6, 0.5), (0.5, 0.8, 0.6), 30), **NOON)
add("3", "Di Dukuh Atas, KRL, MRT, dan LRT bertemu, jadi pindah moda tidak perlu jauh berjalan.", [p for p in platform(82, 12, True, "mrt")] + [L("DUKUH ATAS", (-0.9, 0.7, 0.85), 0.16, (1, 1, 1))], C_PLAT[1], **NOON)
add("3", "Trotoar penuh pejalan kaki. Semua bergegas menuju kantor masing-masing.", street(-0.9, -6, 6) + skyline(2.0, -6, 6, 83, 0.9) + people(14, -2.0, 2.0, -0.7, -0.15, 0.0, 83, ("Walk_Formal_Loop",), rot=90, walk_to=1.6) + [palms([(-1.4, -1.1, 0), (0.2, -1.1, 0), (1.8, -1.1, 0)])], cam((-2.4, -2.6, 0.55), (0.3, 0.0, 0.3), (0.2, -2.4, 0.5), (0.4, 0.0, 0.3), 34), **NOON)
add("3", "Kisah Rani adalah gambaran sehari-hari ribuan komuter yang berangkat dari Bekasi.", reporter(84), C_REP[0], **NOON)
add("3", "Jam makan siang, jalan di sekitar kantor ikut padat oleh taksi dan mobil.", road_scene(85, 6) + [vehicle("taksi", (-0.2, -1.5, 0.0), 0, to=(0.5, -1.5, 0.0)), vehicle("mpv", (0.7, -1.5, 0.0), 0, to=(1.3, -1.5, 0.0))], cam((0.3, -4.4, 1.0), (0.3, -0.5, 0.25), (1.0, -4.2, 0.95), (0.5, -0.5, 0.25), 32), **NOON)

# ---- 4: evening and night --------------------------------------------------------------------------------------------
add("4", "Sore hari, matahari turun. Gedung-gedung di Sudirman berubah jingga.", skyline(1.6, -6, 6, 91, 0.9) + street(-1.5) + [palms([(-1.4, -1.0, 0), (1.5, -1.0, 0)])], cam((-1.2, -3.0, 0.4), (0.3, 1.0, 0.8), (1.0, -2.8, 0.45), (0.3, 1.0, 0.8), 30), **DUSK)
add("4", "Jalan macet lagi. Bus, taksi, dan mobil berbaris panjang di arah pulang.", road_scene(92, 7), C_ROAD[0], **DUSK)
add("4", "Rani memilih naik kereta lagi. Pulang dengan kereta lebih pasti daripada berlama-lama di jalan.", platform(93, 14, True), C_PLAT[0], **DUSK)
scenes.ZONE = "bekasi"
add("4", "Tiba kembali di Bekasi, langit sudah gelap dan lampu-lampu kampung menyala.", kampung(94, 5) + rani(94), C_KAMP[1], **NIGHT)
add("4", "Begitulah sehari bersama Rani. Terima kasih sudah menonton, sampai jumpa di cerita berikutnya.", reporter(95, (0.3, 0.55, 0.9)), C_REP[0], **NIGHT)

if __name__ == "__main__":
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "commuter_day.json")
    json.dump({"fps": 20, "voice": "o5s6XRBkPSTD4syv6mZg", "look_text": LOOK, "avoid": AVOID, "title": CH["1"], "shots": P}, open(out, "w"), ensure_ascii=False, indent=1)
    print("shots", len(P), "words", sum(len(s["narration"].split()) for s in P), "est seconds", round(sum(len(s["narration"].split()) for s in P) / 2.6))
