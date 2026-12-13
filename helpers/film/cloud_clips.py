#!/usr/bin/env python3
"""Cloud version of the film: one ElevenLabs (Veo) clip per shot, from the shot's prompt, then turned into frames so `sanggar film assemble`
can put the same narration, subtitles, title bar and loudness on top. Python first (exploration), Rust once it is settled.

    python3 cloud_clips.py <resolved.json> <out_dir> [ids...]      # makes <out_dir>/clips/<id>.mp4 and <out_dir>/frames/<id>/NNNN.png
Needs ELEVENLABS_API_KEY in the environment. Costs credits at the service (failed clips are not charged).
"""
import concurrent.futures as cf, hashlib, json, os, subprocess, sys, time

HOST = "https://api.elevenlabs.io"
MODEL = os.environ.get("CLIP_MODEL", "veo-3.1-fast-generate-001")


def call(method, path, key, body=None):
    """The service over curl (the Python on this Mac has no certificate store)."""
    cmd = ["curl", "-s", "-X", method, HOST + path, "-H", "xi-api-key: " + key, "-H", "Content-Type: application/json", "-w", "\n%{http_code}"]
    if body is not None:
        cmd += ["-d", json.dumps(body)]
    out = subprocess.run(cmd, capture_output=True, text=True).stdout
    text, _, code = out.rpartition("\n")
    try:
        return int(code), json.loads(text or "{}")
    except ValueError:
        return int(code or 0), {}


def prompt_of(spec, shot):
    """The ONE prompt of a shot, taken from the same resolved.json the local renderer uses: its brief plus the film's look. Nothing is written
    for the cloud alone; to change what the cloud gets, change the spec, and then both sides are made again."""
    return (shot["brief"] + " " + spec.get("look_text", "")).strip()


def stamp(spec, shot):
    """Fingerprint of everything that decides the picture: prompt, what to avoid, length. Equal on both sides, or the shot is stale."""
    text = json.dumps([prompt_of(spec, shot), spec.get("avoid", ""), round(shot["seconds"], 2)])
    return hashlib.sha1(text.encode()).hexdigest()[:12]


def length_for(seconds):
    return 4 if seconds <= 4.0 else 6 if seconds <= 6.0 else 8


def make(key, prompt, avoid, seconds, out):
    if os.path.exists(out):
        return "cached"
    status, said = call("POST", "/v1/flows/video", key, {"model_id": MODEL, "prompt": prompt, "aspect_ratio": "9:16", "duration_secs": length_for(seconds),
                        "resolution": "720p", "generate_audio": False, "enhance_prompt": True, "negative_prompt": avoid})
    if status >= 400:
        return "refused %s %s" % (status, json.dumps(said)[:200])
    vid, started = said.get("id"), time.time()
    while time.time() - started < 20 * 60:
        time.sleep(10)
        _, a = call("GET", "/v1/flows/video/" + vid, key)
        if a.get("status") == "completed" and a.get("content_url"):
            subprocess.run(["curl", "-s", "-L", "-o", out, a["content_url"]], check=True)
            return "ok"
        if a.get("status") == "failed":
            return "failed %s %s" % (a.get("failure_reason"), a.get("error_message"))
    return "timeout"


def frames(mp4, seconds, fps, folder):
    """The clip fitted to the shot's length: slowed to fill it if shorter, trimmed if longer (a 4 s clip for a 4.5 s shot is stretched 12%)."""
    os.makedirs(folder, exist_ok=True)
    n = round(seconds * fps)
    dur = float(subprocess.check_output(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", mp4]).decode())
    factor = max(1.0, seconds / dur)
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", mp4, "-vf", "setpts=%.4f*PTS,fps=%d,scale=540:960:force_original_aspect_ratio=increase,crop=540:960" % (factor, fps),
                    "-frames:v", str(n), os.path.join(folder, "f_%04d.png")], check=True)
    got = len([f for f in os.listdir(folder) if f.endswith(".png")])
    return got, n


def main():
    resolved, out = sys.argv[1:3]
    ids = sys.argv[3:]
    key = os.environ["ELEVENLABS_API_KEY"]
    spec = json.load(open(resolved))
    shots = [s for s in spec["shots"] if not ids or s["id"] in ids]
    os.makedirs(os.path.join(out, "clips"), exist_ok=True)

    def one(s):
        mp4 = os.path.join(out, "clips", s["id"] + ".mp4")
        side = mp4 + ".stamp"
        if os.path.exists(mp4) and (not os.path.exists(side) or open(side).read() != stamp(spec, s)):
            os.remove(mp4)                                                   # made from an older prompt: make it again
        res = make(key, prompt_of(spec, s), spec.get("avoid", ""), s["seconds"], mp4)
        if res in ("ok", "cached"):
            open(side, "w").write(stamp(spec, s))
            g, n = frames(mp4, s["seconds"], spec.get("fps", 20), os.path.join(out, "frames", s["id"]))
            res += " frames %d/%d" % (g, n)
        print(s["id"], res, flush=True)
        return res
    with cf.ThreadPoolExecutor(5) as ex:
        list(ex.map(one, shots))


if __name__ == "__main__":
    main()
