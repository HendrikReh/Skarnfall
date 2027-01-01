"""Records everything the announcer says with the open speech model Kokoro.

    <python with kokoro> tools/build_voice.py <model folder> assets/audio/voice
    <python with kokoro> tools/build_voice.py <model folder> assets/audio/voice cathedral last_3    (only these lines)

The words are in LINES in crates/core/src/data.rs, because the game shows them too. Three voices say every sentence together, and a
fourth under them has no melody left. The model folder holds config.json, kokoro-v1_0.pth and, in voices/, af_heart.pt and
bf_emma.pt from https://huggingface.co/hexgrad/Kokoro-82M (Apache 2.0). It needs Python 3.12 with the packages kokoro and
soundfile, the language package en_core_web_sm for spaCy, and ffmpeg. The game needs none of this, only the recordings.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
import soundfile
import torch

# Newer versions of PyTorch dropped this. A package that is not used here still asks for it.
if not hasattr(torch.jit, "script"):
    torch.jit.script = lambda function=None, *args, **kwargs: function

from kokoro import KModel, KPipeline

REPO = "hexgrad/Kokoro-82M"
SR = 24000
LOUDNESS, PEAK = 0.125, 0.92
# Who is in the crowd: how much of her is Heart (the rest is Emma), semitones down, loudness, place from left to right, and
# how many seconds late. The first one leads. More than three semitones down, and a woman turns into a man.
CROWD = [(0.35, 1.0, 1.00, 0.0, 0.0), (1.0, 0.0, 0.26, -0.8, 0.012), (0.0, 2.2, 0.30, 0.8, 0.018)]
# How loud the voice without a melody is, how much the throat hums, and how much the plate around it rings.
FLAT, HUM, RING = 0.16, 0.10, 0.16
# They stand in a hall with little echo, so that every word stays clear.
HALL = ("aresample=48000,highpass=f=90,lowpass=f=11000,equalizer=f=3000:t=o:w=1.2:g=4,apad=pad_dur=0.5,aecho=0.9:0.6:31|53:0.14|0.09,"
        "acompressor=threshold=-24dB:ratio=4:attack=4:release=110:makeup=2.6,volume=7.5dB,alimiter=limit=0.9:level=false,aresample=44100")


def lines():
    source = (Path(__file__).resolve().parents[1] / "crates/core/src/data.rs").read_text()
    table = source.split("pub const LINES", 1)[1].split("];", 1)[0]
    return dict(re.findall(r'^    \("(\w+)", "(.*)"\),$', table, re.M))


def trimmed(x):
    """Without the silence around it."""
    loud = np.flatnonzero(np.abs(x) > 0.012)
    margin = SR // 40
    return x[max(0, loud[0] - margin):loud[-1] + 2 * margin]


def lowered(x, semitones):
    """Played slower: lower, and as if from a larger body."""
    return np.interp(np.arange(0, len(x) - 1, 2 ** (-semitones / 12)), np.arange(len(x)), x)


def flat(x, pitch):
    """The same words with every breath and melody taken out: the phase of each short piece is thrown away."""
    n, hop = 1024, int(SR / pitch)
    window = np.hanning(n)
    x = np.pad(x, n)
    out = np.zeros(len(x) + n)
    for i in range(0, len(x) - n, hop):
        out[i:i + n] += np.fft.fftshift(np.fft.irfft(np.abs(np.fft.rfft(x[i:i + n] * window)))) * window
    out = out[n:len(x) - n]
    return out * np.abs(x).max() / max(1e-9, np.abs(out).max())


def in_unison(speak, voices, text):
    """All of them say a sentence at the speed that makes them end together."""
    pause, pieces, sounds = np.zeros((int(SR * 0.26), 2)), [], []
    # Kokoro rushes through short sentences, so each one is spoken by itself.
    for sentence in re.split(r"(?<=[.?]) ", text):
        def say(heart, speed):
            return next(iter(speak(sentence, voice=heart * voices["af_heart"] + (1 - heart) * voices["bf_emma"], speed=speed)))
        long, crowd = None, []
        for heart, down, loud, side, late in CROWD:
            first = say(heart, 0.95)
            length = len(trimmed(first.audio.numpy())) * 2 ** (down / 12)
            if long is None:                                        # the first one leads
                long = length * 0.98
                sounds.append(first.phonemes)
            clip = lowered(trimmed(say(heart, 0.95 * length / long).audio.numpy()), down)
            clip = np.interp(np.linspace(0, len(clip) - 1, int(long)), np.arange(len(clip)), clip)
            crowd.append((clip / np.sqrt((clip ** 2).mean()), loud, side, int(late * SR)))
        out = np.zeros((int(long) + SR // 8, 2))
        crowd.append((flat(crowd[0][0], 185.0), FLAT, 0.0, 0))
        for clip, loud, side, late in crowd:
            for ear, gain in enumerate((np.sqrt((1 - side) / 2), np.sqrt((1 + side) / 2))):
                out[late:late + len(clip), ear] += clip * loud * gain
        pieces += [pause] * bool(pieces) + [out]
    x = np.concatenate(pieces)
    t = np.arange(len(x)) / SR
    x = 0.80 * x + HUM * x * np.sin(2 * np.pi * 46 * t)[:, None]     # a hum that opens and shuts the throat
    ring = int(SR / 370)                                                # and plate that rings along
    for i in range(1, 5):
        x[ring * i:] += x[:-ring * i] * RING ** i
    level = float(np.sqrt((x[np.abs(x) > 0.05 * np.abs(x).max()] ** 2).mean()))
    return x * min(LOUDNESS / level, PEAK / float(np.abs(x).max())), " ".join(sounds)


def main():
    folder, out, asked = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:]
    torch.manual_seed(26)
    model = KModel(repo_id=REPO, config=str(folder / "config.json"), model=str(folder / "kokoro-v1_0.pth")).eval()
    speak = KPipeline(lang_code="a", repo_id=REPO, model=model)
    voices = {name: torch.load(folder / f"voices/{name}.pt", weights_only=True) for name in ("af_heart", "bf_emma")}
    out.mkdir(parents=True, exist_ok=True)
    for name, text in lines().items():
        if asked and name not in asked:
            continue
        x, sounds = in_unison(speak, voices, text)
        with tempfile.TemporaryDirectory() as scratch:
            wav = Path(scratch) / "line.wav"
            soundfile.write(wav, x, SR, subtype="PCM_16")
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", wav, "-af", HALL, "-c:a", "vorbis", "-strict", "-2", "-q:a", "7", out / f"{name}.ogg"], check=True)
        print(f"VOICE {name:15} {len(x) / SR:4.1f} s  {text}  /{sounds}/", flush=True)


if __name__ == "__main__":
    main()
