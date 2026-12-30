"""Reconstruct logged effects, announcements and the distant front for listening.

    SKARN_SOUNDLOG=1 SKARN_BOT=2:1:3 target/release/skarnfall > battle.log
    python3 tools/mix_audio.py battle.log assets/audio out.wav [start] [length] [--compare]

Requires NumPy and FFmpeg. Times are real seconds from the log. Music and game
state transitions are absent from this capture. See docs/development/accessibility.md.
"""
import argparse
from collections import Counter
from dataclasses import dataclass
from functools import lru_cache
import math
from pathlib import Path
import re
import subprocess
import wave

import numpy as np

SR = 44100
FRONT = 0.30 * 0.8  # Effects at 8, fully faded into battle.
RECORD = re.compile(r"SFX (\d+(?:\.\d+)?) ((?:voice/)?[a-zA-Z0-9_]+) ([1-9]\d*) (\d+(?:\.\d+)?) (\d+(?:\.\d+)?)")


@dataclass(frozen=True)
class Event:
    frame: int
    name: str
    variant: int
    volume: float
    pitch: float


def events(lines):
    for number, line in enumerate(lines, 1):
        if not line.startswith("SFX "):
            continue
        match = RECORD.fullmatch(line.strip())
        if match:
            time, name, turn, volume, pitch = match.groups()
            frame = float(time) * SR
            if math.isfinite(frame) and 0 <= float(volume) <= 2 and 0.5 <= float(pitch) <= 2:
                yield Event(round(frame), name.lower(), int(turn), float(volume), float(pitch))
                continue
        raise ValueError(f"invalid SFX record on line {number}")


def load(path):
    if not path.is_file() or path.is_symlink() or path.parent.is_symlink():
        raise ValueError(f"missing or linked recording: {path.name}")
    raw = subprocess.run([
        "ffmpeg", "-nostdin", "-v", "error", "-f", "ogg", "-i", path,
        "-f", "f32le", "-ac", "2", "-ar", str(SR), "-",
    ], check=True, stdout=subprocess.PIPE).stdout
    data = np.frombuffer(raw, "<f4").reshape(-1, 2).T
    if not data.size or not np.isfinite(data).all():
        raise ValueError(f"invalid recording: {path.name}")
    return data


def trial_gain(name, frames):
    """Listening proposal only. Keep the impact and speech gains unchanged."""
    if name == "horn":
        # Ease out before the announcer starts at 2.8 seconds.
        return np.interp(frames, [2.1 * SR, 2.8 * SR], [1.0, 0.0])
    if name in {"rifle", "cannon"}:
        return 10 ** (-2 / 20)
    if name == "front":
        return 10 ** (-3 / 20)
    return 1.0


def render(records, read, start, length, compare=False):
    """Use absolute sample positions so slicing preserves tails, pitch and loop phase."""
    stop = start + length
    original = np.zeros((2, length))
    trial = np.zeros_like(original) if compare else None
    counts = Counter()
    voice_end = stop
    # The next logged line replaces the current speaker. The log does not
    # record earlier cancellations while a new line is waiting to start.
    for event in reversed(records):
        if event.frame >= stop:
            continue
        name = event.name
        end = stop
        if name.startswith("voice/"):
            end, voice_end = voice_end, event.frame
            filename = f"{name}.ogg"
        else:
            filename = f"{name}_{event.variant}.ogg"
        clip = read(filename)
        first = max(0, start - event.frame)
        last = min(end - event.frame, int(clip.shape[1] / event.pitch))
        if last <= first:
            continue
        frames = np.arange(first, last)
        source = frames * event.pitch
        samples = np.arange(clip.shape[1])
        sound = np.stack([np.interp(source, samples, channel) for channel in clip]) * event.volume
        offset = event.frame + first - start
        region = slice(offset, offset + len(frames))
        original[:, region] += sound
        if compare:
            trial[:, region] += sound * trial_gain(name, frames)
        counts[name] += 1

    front = read("front.ogg")
    if front is not None:
        size = front.shape[1]
        offset = 0
        while offset < length:
            phase = (start + offset) % size
            n = min(size - phase, length - offset)
            bed = front[:, phase:phase + n] * FRONT
            original[:, offset:offset + n] += bed
            if compare:
                trial[:, offset:offset + n] += bed * trial_gain("front", None)
            offset += n
    return original, trial, counts


def report(label, mix):
    clipped = (np.abs(mix) > 1).mean() * 100
    spec = np.abs(np.fft.rfft(mix.mean(0))) ** 2
    f = np.fft.rfftfreq(mix.shape[1], 1 / SR)
    total = spec.sum()

    def share(a, b):
        return 100 * spec[(f >= a) & (f < b)].sum() / total if total else 0

    print(f"{label} peak {np.abs(mix).max():.3f}  rms {np.sqrt((mix ** 2).mean()):.3f}  "
          f"over full scale {clipped:.4f}%  energy below 120 Hz {share(0, 120):.0f}%  "
          f"120-500 {share(120, 500):.0f}%  500-2k {share(500, 2000):.0f}%  above 2k {share(2000, SR/2):.0f}%")


def write(out, original, trial):
    # Preserve the ordinary render's absolute level for comparison across logs.
    # In a listening pair, never normalise A and B independently.
    gain = 1.0
    if trial is not None:
        peak = max(np.abs(original).max(), np.abs(trial).max())
        gain = 0.8 / peak if peak > 0.8 else 1.0
        print(f"Shared playback gain {gain:.4f}. Trial starts at {original.shape[1] / SR + 1:.3f}s.")
    with wave.open(str(out), "wb") as stream:
        stream.setnchannels(2)
        stream.setsampwidth(2)
        stream.setframerate(SR)
        for index, block in enumerate((original, trial)):
            if block is None:
                break
            if index:
                stream.writeframes(bytes(SR * 4))
            scaled = block * gain
            # Cuts in a sustained sound can click. Apply identical 10 ms fades
            # to the review pair only, keeping raw excerpts sample-aligned.
            fade = min(SR // 100, scaled.shape[1] // 2)
            if trial is not None and fade > 1:
                ramp = np.linspace(0, 1, fade)
                scaled[:, :fade] *= ramp
                scaled[:, -fade:] *= ramp[::-1]
            stream.writeframes((np.clip(scaled, -1, 1).T * 32767).astype("<i2").tobytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("folder", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("start", type=float, nargs="?", default=0.0)
    parser.add_argument("length", type=float, nargs="?", default=60.0)
    parser.add_argument("--compare", action="store_true", help="play original then trial with a one-second gap")
    args = parser.parse_args()
    if not (math.isfinite(args.start * SR) and args.start >= 0
            and math.isfinite(args.length * SR) and args.length * SR >= 1):
        parser.error("start must be nonnegative and length must be at least one sample")
    if args.out.suffix.lower() != ".wav" or args.out.is_symlink() or args.out.resolve() == args.log.resolve():
        parser.error("choose a separate .wav output file")

    @lru_cache(maxsize=None)
    def read(name):
        path = args.folder / name
        if name == "front.ogg" and not path.exists():
            return None
        return load(path)

    with args.log.open(encoding="utf-8", errors="replace") as log:
        records = sorted(events(log), key=lambda event: event.frame)
    if not records:
        parser.error("no SFX records found, capture a battle with SKARN_SOUNDLOG=1")
    original, trial, counts = render(records, read, round(args.start * SR), round(args.length * SR), args.compare)
    print(" ".join(f"{name}:{count}" for name, count in counts.most_common()))
    report("Original", original)
    if trial is not None:
        report("Trial", trial)
    write(args.out, original, trial)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Mix failed: {error}") from None
