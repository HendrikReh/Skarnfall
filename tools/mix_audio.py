"""Mixes a logged battle down to one file, to hear or measure the sound design without playing.

    SKARN_SOUNDLOG=1 SKARN_BOT=2:1:1 SKARN_SHOTS=... target/release/skarnfall > battle.log
    python3 tools/mix_audio.py battle.log assets/audio out.wav [start seconds] [length seconds]

Needs numpy and ffmpeg. Prints peak, loudness and the share of samples that would clip.
"""
import os
import re
import subprocess
import sys
import wave

import numpy as np

SR = 44100


def load(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "f32le", "-ac", "2", "-ar", str(SR), "-"], check=True, capture_output=True).stdout
    return np.frombuffer(raw, "<f4").reshape(-1, 2).T


def main():
    log, folder, out = sys.argv[1:4]
    start, length = (float(x) for x in (sys.argv[4:6] + ["0", "60"][len(sys.argv[4:6]):]))
    mix = np.zeros((2, int(SR * (length + 12))))
    clips, count = {}, {}
    for line in open(log, errors="ignore"):
        m = re.match(r"SFX ([\d.]+) ([\w/]+) (\d+) ([\d.]+) ([\d.]+)", line)
        if not m or not start <= float(m[1]) < start + length:
            continue
        t, name, turn, vol, pitch = float(m[1]) - start, m[2].lower(), m[3], float(m[4]), float(m[5])
        path = os.path.join(folder, f"{name}_{turn}.ogg")
        if not os.path.exists(path):
            path = os.path.join(folder, f"{name}.ogg")
        x = clips.setdefault(path, load(path) if path not in clips else None)
        n = int(x.shape[1] / pitch)
        y = np.stack([np.interp(np.arange(n) * pitch, np.arange(x.shape[1]), c) for c in x]) * vol
        i = int(t * SR)
        n = min(n, mix.shape[1] - i)
        mix[:, i:i + n] += y[:, :n]
        count[name] = count.get(name, 0) + 1
    front = os.path.join(folder, "front.ogg")
    if os.path.exists(front):
        mix += np.resize(load(front).T, (mix.shape[1], 2)).T * 0.24
    mix = mix[:, : int(SR * length)]
    clipped = (np.abs(mix) > 1).mean() * 100
    spec = np.abs(np.fft.rfft(mix.mean(0))) ** 2
    f = np.fft.rfftfreq(mix.shape[1], 1 / SR)
    share = lambda a, b: 100 * spec[(f >= a) & (f < b)].sum() / spec.sum()
    print(" ".join(f"{k}:{v}" for k, v in sorted(count.items(), key=lambda kv: -kv[1])))
    print(f"peak {np.abs(mix).max():.2f}  rms {np.sqrt((mix ** 2).mean()):.3f}  clipped {clipped:.3f}%  "
          f"energy below 120 Hz {share(0, 120):.0f}%  120-500 {share(120, 500):.0f}%  500-2k {share(500, 2000):.0f}%  above 2k {share(2000, 22050):.0f}%")
    with wave.open(out, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes((np.clip(mix, -1, 1).T * 32767).astype("<i2").tobytes())


main()
