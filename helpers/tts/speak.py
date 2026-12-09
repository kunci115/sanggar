"""Says what arrives on standard input, in the manner given, into a WAV file.

Usage: speak.py <manner> <out.wav>; the model folder is named by SANGGAR_TTS_MODEL.
The language is whatever the words are written in.

When every line looks like "@3.50 words", each line is said at that second (or when the one
before has finished, if later), all in the voice of the first.

When every line looks like "> words", the start and end of each line are written, one pair a
line, to <out> with the suffix .times. If SANGGAR_ASR_MODEL names a Whisper model folder, all
lines are said in one take, so nothing is ever joined, the times are found by listening to it,
and each pair is followed by "second:share" for every word: the share of the line's letters
spoken before that second. Without a recognizer, or if what it hears does not match the
words, the lines are said one by one and put together.
"""
import difflib
import os
import re
import sys
import tempfile
import unicodedata

TIMED = re.compile(r"^@(\d+(?:\.\d+)?) (.+)$")
BREATH = 0.08  # seconds of quiet kept between two lines
PAUSE = 0.35  # the same, when the lines are free to take their time
ENOUGH = 0.8  # the share of the letters that must be heard for one take to be trusted
TAKES = 2


def timed(text):
    """The (second, words) of every line, or None when this is plain text. O(n)."""
    found = [TIMED.match(line) for line in text.splitlines()]
    if not found or not all(found):
        return None
    return [(float(m.group(1)), m.group(2)) for m in found]


def listed(text):
    """The words of every line, or None unless each is marked "> ". O(n)."""
    lines = text.splitlines()
    if not lines or not all(line.startswith("> ") for line in lines):
        return None
    return [line[2:] for line in lines]


def letters(word):
    """`word` as the letters and digits that are said, in one case. O(n)."""
    return "".join(c for c in unicodedata.normalize("NFKC", word).casefold() if c.isalnum())


def one_take(lines):
    """The lines as one text, each closed so that a breath follows it. O(n)."""
    closed = [line.strip() for line in lines]
    return " ".join(line if line and unicodedata.category(line[-1]).startswith("P") else line + "." for line in closed)


def aligned(lines, heard):
    """Where each line was said, from the (word, start, end) a recognizer heard.

    Letters are matched in order, so spelling slips and languages without spaces still line
    up. Gives ([(start, end, [(second, share)])], the share of letters matched), or None if
    some line was not heard at all. O(n m) at worst for n script and m heard letters.
    """
    said, when = [], []
    for word, start, end in heard:
        mine = letters(word)
        for i, c in enumerate(mine):
            said.append(c)
            when.append((start + (end - start) * i / len(mine), start + (end - start) * (i + 1) / len(mine)))
    script = [letters(line) for line in lines]
    wanted = "".join(script)
    at = [None] * len(wanted)
    for a, b, size in difflib.SequenceMatcher(a=wanted, b="".join(said), autojunk=False).get_matching_blocks():
        for k in range(size):
            at[a + k] = when[b + k]
    matched = sum(t is not None for t in at) / max(len(wanted), 1)
    found, offset, last = [], 0, 0.0
    for line, mine in zip(lines, script):
        here = at[offset:offset + len(mine)]
        offset += len(mine)
        known = [t for t in here if t is not None]
        if not known:
            return None
        start, end = max(known[0][0], last), max(t[1] for t in known)
        end = max(end, start + 0.2)
        marks, before = [], 0
        for word in line.split() or [line]:
            size = len(letters(word))
            first = next((t for t in here[before:before + size] if t is not None), None)
            if first is not None and size:
                marks.append((max(first[0], start), before / len(mine)))
            before += size
        found.append((start, end, marks))
        last = end
    return found, matched


def spoken(audio, rate, np):
    """`audio` without the silence around it and without stray scraps of sound. O(n).

    The model sometimes leaves a short burst before or after the words, cut off from them by
    quiet; such a burst is dropped, and both ends are faded so nothing clicks.
    """
    step = max(int(0.01 * rate), 1)
    level = np.array([np.abs(audio[i:i + step]).max() for i in range(0, len(audio), step)])
    if level.size == 0 or level.max() == 0:
        return audio
    loud = np.flatnonzero(level > 0.03 * level.max())
    # Runs of sound, as (first, last) steps, joined across gaps shorter than 40 ms.
    runs = []
    for i in loud:
        if runs and i - runs[-1][1] <= 4:
            runs[-1][1] = i
        else:
            runs.append([i, i])
    while len(runs) > 1 and runs[0][1] - runs[0][0] < 15 and runs[1][0] - runs[0][1] > 10:
        runs.pop(0)
    while len(runs) > 1 and runs[-1][1] - runs[-1][0] < 12:
        runs.pop()
    cut = np.array(audio[max(runs[0][0] * step - int(0.05 * rate), 0):(runs[-1][1] + 1) * step + int(0.06 * rate)], dtype=np.float32)
    rise, fall = min(int(0.012 * rate), len(cut)), min(int(0.04 * rate), len(cut))
    cut[:rise] *= np.linspace(0.0, 1.0, rise, dtype=np.float32)
    cut[len(cut) - fall:] *= np.linspace(1.0, 0.0, fall, dtype=np.float32)
    return cut


def listen(path, folder):
    """Every (word, start, end) a recognizer hears in `path`. O(n)."""
    from mlx_audio.stt.utils import load

    result = load(folder).generate(path, word_timestamps=True, verbose=None)
    words = [(w["word"].strip(), float(w["start"]), float(w["end"]))
             for segment in result.segments for w in segment.get("words", [])]
    return [w for w in words if w[0]]


def noted(path, times):
    """Writes "start end second:share..." lines. O(n)."""
    with open(os.path.splitext(path)[0] + ".times", "w", encoding="utf-8") as out:
        for start, end, marks in times:
            said = "".join(f" {second:.3f}:{share:.4f}" for second, share in marks)
            out.write(f"{start:.3f} {end:.3f}{said}\n")


def single(lines, say, rate, out, write, np):
    """Says all lines in one take and times them by ear; False if that cannot be done."""
    folder = os.environ.get("SANGGAR_ASR_MODEL")
    if not folder:
        return False
    for take in range(TAKES):
        try:
            write(out, spoken(say(one_take(lines)), rate, np), rate)
            found = aligned(lines, listen(out, folder))
        except Exception as why:  # the film can still be made line by line
            print(f"could not time one take: {why}", file=sys.stderr)
            return False
        if found and found[1] >= ENOUGH:
            noted(out, found[0])
            return True
        print(f"take {take + 1} did not match the words", file=sys.stderr)
    return False


def main() -> None:
    import numpy as np
    from mlx_audio.audio_io import write
    from mlx_audio.tts.utils import load

    manner, out = sys.argv[1], sys.argv[2]
    text = sys.stdin.read().strip()
    if not text:
        sys.exit("nothing to say")
    model = load(os.environ["SANGGAR_TTS_MODEL"])
    rate = model.sample_rate

    def say(words, **how):
        how = how or {"instruct": manner}
        return np.concatenate([np.array(r.audio) for r in model.generate(text=words, **how)])

    marked = listed(text)
    if marked and single(marked, say, rate, out, write, np):
        return
    lines = [(0.0, words) for words in marked] if marked else timed(text)
    if lines is None:
        write(out, say(text), rate)
        return
    (at, first), rest = lines[0], lines[1:]
    opening = spoken(say(first), rate, np)
    placed = [(at, opening)]
    with tempfile.TemporaryDirectory() as folder:
        # The first line is what the later ones are told to sound like.
        sample = os.path.join(folder, "voice.wav")
        write(sample, opening, rate)
        for at, words in rest:
            audio = say(words, ref_audio=sample, prompt_audio=sample, prompt_text=first)
            placed.append((at, spoken(audio, rate, np)))
    track, free = np.zeros(0, dtype=np.float32), 0
    pause = PAUSE if marked else BREATH
    times = []
    for at, audio in placed:
        start = max(int(at * rate), free)
        quiet = np.zeros(start - len(track), dtype=np.float32)
        track = np.concatenate([track, quiet, audio])
        times.append((start / rate, len(track) / rate, []))
        free = len(track) + int(pause * rate)
        track = np.concatenate([track, np.zeros(free - len(track), dtype=np.float32)])
    write(out, track, rate)
    if marked:
        noted(out, times)


if __name__ == "__main__":
    main()
