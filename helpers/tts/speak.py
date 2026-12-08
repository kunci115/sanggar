"""Says what arrives on standard input, in the manner given, into a WAV file.

Usage: speak.py <manner> <out.wav>; the model folder is named by SANGGAR_TTS_MODEL.
The language is whatever the words are written in.

When every line looks like "@3.50 words", each line is said at that second (or when the one
before has finished, if later), all in the voice of the first.

When every line looks like "> words", the lines follow one another and the start and end of
each are written, one pair a line, to <out> with the suffix .times. If SANGGAR_ASR_MODEL names
a Whisper model folder, each pair is followed by "second:share" for every word heard: the
share of the line's letters spoken before that second.
"""
import os
import re
import sys
import tempfile

TIMED = re.compile(r"^@(\d+(?:\.\d+)?) (.+)$")
BREATH = 0.08  # seconds of quiet kept between two lines
PAUSE = 0.35  # the same, when the lines are free to take their time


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


def spoken(audio, rate, np):
    """`audio` without the silence the model leaves around it. O(n)."""
    loud = np.flatnonzero(np.abs(audio) > 0.02 * np.abs(audio).max())
    if loud.size == 0:
        return audio
    margin = int(0.05 * rate)
    return audio[max(loud[0] - margin, 0):loud[-1] + margin]


def marks(words, start, end):
    """" second:share" for each (word, second) heard between start and end. O(n)."""
    mine = [(w, at) for w, at in words if start - 0.2 <= at < end]
    total = sum(len(w) for w, _ in mine)
    out, before = "", 0
    for word, at in mine:
        out += f" {max(at, start):.3f}:{before / total:.4f}"
        before += len(word)
    return out


def heard(path):
    """Every (word, second) a recognizer hears in `path`; nothing if there is none. O(n)."""
    folder = os.environ.get("SANGGAR_ASR_MODEL")
    if not folder:
        return []
    try:
        from mlx_audio.stt.utils import load

        result = load(folder).generate(path, word_timestamps=True, verbose=None)
        words = []
        for segment in result.segments:
            for word in segment.get("words", []):
                words.append((word["word"].strip(), float(word["start"])))
        return [(w, at) for w, at in words if w]
    except Exception as why:  # timing is then estimated; the film must still be made
        print(f"could not time the words: {why}", file=sys.stderr)
        return []


def main() -> None:
    import numpy as np
    from mlx_audio.audio_io import write
    from mlx_audio.tts.utils import load

    manner, out = sys.argv[1], sys.argv[2]
    text = sys.stdin.read().strip()
    if not text:
        sys.exit("nothing to say")
    model = load(os.environ["SANGGAR_TTS_MODEL"])

    def say(words, **how):
        return np.concatenate([np.array(r.audio) for r in model.generate(text=words, **how)])

    marked = listed(text)
    lines = [(0.0, words) for words in marked] if marked else timed(text)
    if lines is None:
        write(out, say(text, instruct=manner), model.sample_rate)
        return
    rate = model.sample_rate
    (at, first), rest = lines[0], lines[1:]
    opening = say(first, instruct=manner)
    placed = [(at, opening)]
    with tempfile.TemporaryDirectory() as folder:
        # The first line is what the later ones are told to sound like.
        sample = os.path.join(folder, "voice.wav")
        write(sample, opening, rate)
        for at, words in rest:
            placed.append((at, say(words, ref_audio=sample,
                                   prompt_audio=sample, prompt_text=first)))
    track, free = np.zeros(0, dtype=opening.dtype), 0
    pause = PAUSE if marked else BREATH
    noted = []
    for at, audio in placed:
        audio = spoken(audio, rate, np)
        start = max(int(at * rate), free)
        quiet = np.zeros(start - len(track), dtype=opening.dtype)
        track = np.concatenate([track, quiet, audio])
        noted.append((start / rate, len(track) / rate))
        free = len(track) + int(pause * rate)
        track = np.concatenate([track, np.zeros(free - len(track), dtype=opening.dtype)])
    write(out, track, rate)
    if marked:
        del model  # the two models need not be in memory together
        words = heard(out)
        with open(os.path.splitext(out)[0] + ".times", "w", encoding="utf-8") as times:
            for start, end in noted:
                times.write(f"{start:.3f} {end:.3f}{marks(words, start, end)}\n")


if __name__ == "__main__":
    main()
