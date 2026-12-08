"""Says what arrives on standard input, in the manner given, into a WAV file.

Usage: speak.py <manner> <out.wav>; the model folder is named by SANGGAR_TTS_MODEL.
The language is whatever the words are written in.

When every line looks like "@3.50 words", each line is said at that second (or when the one
before has finished, if later), all in the voice of the first.
"""
import os
import re
import sys
import tempfile

TIMED = re.compile(r"^@(\d+(?:\.\d+)?) (.+)$")
BREATH = 0.08  # seconds of quiet kept between two lines


def timed(text):
    """The (second, words) of every line, or None when this is plain text. O(n)."""
    found = [TIMED.match(line) for line in text.splitlines()]
    if not found or not all(found):
        return None
    return [(float(m.group(1)), m.group(2)) for m in found]


def spoken(audio, rate, np):
    """`audio` without the silence the model leaves around it. O(n)."""
    loud = np.flatnonzero(np.abs(audio) > 0.02 * np.abs(audio).max())
    if loud.size == 0:
        return audio
    margin = int(0.05 * rate)
    return audio[max(loud[0] - margin, 0):loud[-1] + margin]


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

    lines = timed(text)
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
    for at, audio in placed:
        audio = spoken(audio, rate, np)
        start = max(int(at * rate), free)
        quiet = np.zeros(start - len(track), dtype=opening.dtype)
        track = np.concatenate([track, quiet, audio])
        free = len(track) + int(BREATH * rate)
        track = np.concatenate([track, np.zeros(free - len(track), dtype=opening.dtype)])
    write(out, track, rate)


if __name__ == "__main__":
    main()
