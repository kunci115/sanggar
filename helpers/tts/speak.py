"""Says what arrives on standard input, in the manner given, into a WAV file.

Usage: speak.py <manner> <out.wav>; the model folder is named by SANGGAR_TTS_MODEL.
The language is whatever the words are written in.
"""
import os
import sys

import numpy as np
from mlx_audio.audio_io import write
from mlx_audio.tts.utils import load


def main() -> None:
    manner, out = sys.argv[1], sys.argv[2]
    text = sys.stdin.read().strip()
    if not text:
        sys.exit("nothing to say")
    model = load(os.environ["SANGGAR_TTS_MODEL"])
    audio = np.concatenate([np.array(r.audio) for r in model.generate(text=text, instruct=manner)])
    write(out, audio, model.sample_rate)


if __name__ == "__main__":
    main()
