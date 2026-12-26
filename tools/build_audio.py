"""Synthesizes every sound, the distant front and both music loops from scratch (needs numpy and ffmpeg).

    Blender -b --factory-startup -P tools/build_audio.py -- assets/audio      (Blender's Python has numpy)
    Blender -b --factory-startup -P tools/build_audio.py -- assets/audio underground    (only that group)
"""
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

SR = 44100
rng = np.random.default_rng(7)


def T(d):
    return np.arange(int(SR * d)) / SR


def lp(x, fc, order=4):
    f = np.fft.rfftfreq(len(x), 1 / SR)
    return np.fft.irfft(np.fft.rfft(x) / (1 + (f / fc) ** order), len(x))


def hp(x, fc, order=4):
    return x - lp(x, fc, order)


def bp(x, a, b):
    return lp(hp(x, a), b)


def noise(d):
    return rng.standard_normal(int(SR * d))


def env(d, a=0.003, k=8.0):
    t = T(d)
    return np.minimum(t / a, 1) * np.exp(-k * t) * np.minimum((d - t) / 0.01, 1).clip(0, 1)


def sweep(f0, f1, d, k=1.0, shape=np.sin):
    t = T(d) / d
    f = f1 + (f0 - f1) * np.exp(-k * 5 * t)
    return shape(2 * np.pi * np.cumsum(f) / SR)


def saw(ph):
    return 2 * ((ph / (2 * np.pi)) % 1) - 1


def sq(ph):
    return np.tanh(3 * np.sin(ph))


def drive(x, g):
    return np.tanh(x * g) / np.tanh(g)


def mix(*xs):
    n = max(len(x) for x in xs)
    return sum(np.pad(x, (0, n - len(x))) for x in xs)


def at(x, t):
    return np.concatenate([np.zeros(int(SR * t)), x])


def room(x, d=0.6, amt=0.25, fc=4000):
    ir = np.stack([lp(noise(d) * np.exp(-T(d) * 6 / d), fc) for _ in range(2)])
    ir /= np.sqrt((ir ** 2).sum(1, keepdims=True))
    n = len(x) + ir.shape[1]
    wet = np.stack([np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(i, n), n) for i in ir])
    return np.pad(x, (0, n - len(x)))[None] * (1 - amt) + wet * amt * 1.6


def bell(f, d, k=5, partials=((1, 1), (2.76, 0.5), (5.4, 0.25), (8.9, 0.12))):
    t = T(d)
    return sum(a * np.sin(2 * np.pi * f * r * t) * np.exp(-k * t * (0.6 + 0.5 * r)) for r, a in partials) * np.minimum(t / 0.002, 1)


def horn(f, d, a=0.05, bright=1500):
    t = T(d)
    vib = 1 + 0.004 * np.sin(2 * np.pi * 5.1 * t) * np.minimum(t / 0.5, 1)
    ph = 2 * np.pi * np.cumsum(f * vib) / SR
    x = sum(saw(ph * dt + p) for dt, p in ((1, 0), (1.004, 1), (0.997, 2)))
    e = np.minimum(t / a, 1) * np.minimum((d - t) / 0.12, 1).clip(0, 1)
    return lp(x, bright) * e / 3


# ------------------------------------------------------------------ battlefield


def outdoors(x, tail=2.2, amt=0.5, echoes=6, spread=0.42):
    """Open ground: separate echoes off the terrain, then a dark rolling tail."""
    ir = np.zeros((2, int(SR * tail)))
    t = T(tail)
    # Air eats the treble first, so low bands ring much longer than high ones.
    for lo, hi, fade, g in ((30, 170, 1.0, 1.0), (170, 650, 0.7, 1.3), (650, 2300, 0.42, 1.1), (2300, 7500, 0.2, 0.7)):
        for c in range(2):
            ir[c] += bp(noise(tail), lo, hi) * np.exp(-6.9 * t / (tail * fade)) * g
    ir *= np.clip((t - 0.025) / 0.06, 0, 1)
    ir /= np.sqrt((ir ** 2).sum(1, keepdims=True))
    n = len(x) + ir.shape[1]
    X = np.fft.rfft(x, n)
    out = np.stack([np.fft.irfft(X * np.fft.rfft(k, n), n) for k in ir])
    # The hit itself stays on top; the landscape comes after it.
    out *= amt * np.abs(x).max() / np.abs(out).max()
    out += np.pad(x, (0, n - len(x)))[None]
    for k in range(echoes):
        d = 0.05 + spread * ((k + rng.uniform(0.2, 0.9)) / echoes)
        e = lp(x, 3800 / (1 + 1.1 * k)) * amt * 0.75 * 0.74 ** k
        a = int(d * SR)
        pan = rng.uniform(-0.8, 0.8)
        out[0, a:a + len(e)] += e[: n - a] * np.sqrt((1 - pan) / 2) * 1.4
        out[1, a:a + len(e)] += e[: n - a] * np.sqrt((1 + pan) / 2) * 1.4
    out *= np.minimum((n - np.arange(n)) / (0.12 * SR), 1)
    return out


def squash(x, g):
    """Loud like film: push into saturation, keep the first instant on top."""
    x = x / np.abs(x).max()
    return np.tanh(x * g) / np.tanh(g)


def film(x, low=0.5, mid=1.5, high=2.2, push=2.0, squeeze_to=0.3):
    """Final colour. Less mud, more bite, and saturation, whose overtones let small speakers suggest the bass."""
    x = np.atleast_2d(x)
    out = []
    for c in x:
        c = hp(c, 34)
        a, b = lp(c, 170, 3), lp(c, 1000, 3)
        out.append(a * low + (b - a) * mid + (c - b) * high)
    out = np.stack(out)
    out = np.tanh(out / np.abs(out).max() * push) / np.tanh(push)
    return squeeze(out, squeeze_to)


def squeeze(x, thr):
    """Limiter with 4 ms of foresight. Pulls the spike down to where the boom behind it can be heard."""
    w = int(0.004 * SR)
    a = np.abs(x).max(0)
    pad = np.pad(a, (w, w))
    peak = np.lib.stride_tricks.sliding_window_view(pad, 2 * w + 1).max(1)
    # Let go slowly, over about 90 ms.
    k, y, level = np.exp(-1 / (0.09 * SR)), np.empty_like(peak), 0.0
    for i, p in enumerate(peak):
        level = p if p > level else level * k + p * (1 - k)
        y[i] = level
    gain = np.minimum(1, (thr / np.maximum(y, 1e-6)) ** 0.8)
    soft = np.ones(w) / w
    return x * np.convolve(np.pad(gain, (w // 2, w - w // 2 - 1), mode="edge"), soft, "valid")


def crack(d=0.05, k=170):
    return hp(noise(d), 1400) * env(d, 0.0004, k)


def clack(f, k=30, d=0.14):
    """Steel on steel."""
    return (bell(f, d, k, ((1, 1), (1.47, 0.9), (2.09, 0.7), (3.43, 0.5), (4.9, 0.3))) + 0.8 * bp(noise(d), 1200, 7000) * env(d, 0.0005, 90)) * 0.5


def grit(d, count, lo=700, hi=5200, late=2.2):
    """Dirt and splinters coming down after a blast."""
    out = np.zeros(int(SR * d))
    for _ in range(count):
        t0 = min(rng.exponential(d / late) + 0.06, d - 0.05)
        n = int(SR * rng.uniform(0.004, 0.03))
        g = rng.standard_normal(n) * np.exp(-np.linspace(0, 6, n)) * rng.uniform(0.2, 1) * np.exp(-1.6 * t0 / d)
        i = int(t0 * SR)
        out[i:i + n] += g[: len(out) - i]
    return bp(out, lo, hi)


def explosion(size=1.0, d=1.7, dirt=110):
    t = T(d)
    n = noise(d)
    layers = [(6500, 40, 0.9), (2200, 13, 1.0), (800, 5.5 / size, 1.5), (260, 2.6 / size, 2.6), (95, 1.5 / size, 4.2)]
    fire = sum(lp(n, fc) / np.sqrt(fc / 2200) * np.exp(-k * t) * g * 0.55 for fc, k, g in layers)
    # Slow churning, so the rumble rolls instead of just fading.
    churn = 1 + 0.45 * lp(noise(d), 9, 2) / 0.02 * 0.35
    sub = sweep(88 / size ** 0.4, 24, d, 0.9) * np.exp(-3.0 * t / size) * 2.3
    x = (fire * np.clip(churn, 0.35, 1.8) + sub) * np.minimum(t / 0.0015, 1)
    x = squash(x, 3.2)
    return mix(x, crack(0.06, 110) * 1.1, grit(d, dirt) * 0.55) * np.minimum((d - T(d)) / 0.2, 1).clip(0, 1)


def gunshot(body, sub, length, snap=1.0):
    t = T(length)
    n = noise(length)
    x = bp(n, 130, body) * np.exp(-26 * t / (length / 0.3)) * 1.5 + lp(n, 420) * np.exp(-13 * t / (length / 0.3)) * 2.4
    x += sweep(sub * 2.6, sub, length, 1.6) * np.exp(-11 * t / (length / 0.3)) * 1.7
    return mix(squash(x * np.minimum(t / 0.0006, 1), 3.4), crack(0.03, 260) * snap)


def siren(d, lo=190, hi=430, up=0.45, down=0.35):
    """Hand-cranked air-raid siren: two rotor rings a minor third apart."""
    t = T(d) / d
    f = np.where(t < up, lo + (hi - lo) * np.sin(np.pi / 2 * np.minimum(t / up, 1)) ** 1.2, np.where(t > 1 - down, hi - (hi - lo) * 0.75 * (np.maximum(t - 1 + down, 0) / down) ** 1.5, hi))
    ph = 2 * np.pi * np.cumsum(f) / SR
    x = np.tanh(2.2 * np.sin(ph)) + 0.75 * np.tanh(2.2 * np.sin(ph * 6 / 5 + 0.7)) + 0.25 * bp(noise(d), 500, 2500)
    return lp(x, 2300) * np.minimum(t / 0.12, 1) * np.minimum((1 - t) / 0.22, 1)


def whistle(d, f0=2100, f1=820):
    """An incoming shell."""
    t = T(d) / d
    f = f0 + (f1 - f0) * t ** 1.3
    ph = 2 * np.pi * np.cumsum(f * (1 + 0.006 * lp(noise(d), 40, 2) / 0.04)) / SR
    return (np.sin(ph) + 0.35 * np.sin(2.01 * ph) + 0.5 * bp(noise(d), 900, 3200)) * t ** 1.8 * np.minimum((1 - t) / 0.03, 1)


def throat(d, f, formants, rough=23, breath=0.5):
    """Something large with lungs. f is the pitch curve in Hz."""
    t = T(d)
    jitter = 1 + 0.05 * np.sin(2 * np.pi * rough * t) + 0.09 * lp(noise(d), 28, 2) / 0.036
    ph = 2 * np.pi * np.cumsum(f * jitter) / SR
    src = saw(ph) + 0.8 * saw(ph / 2 + 1) + breath * noise(d) * (0.6 + 0.4 * np.sin(ph / 2))
    return sum(bp(src, a, b) * g for a, b, g in formants)


def rubble(d, count):
    """Shell plates and stone falling over each other."""
    return mix(*[at(clack(rng.uniform(190, 720), rng.uniform(26, 60), 0.12) * rng.uniform(0.2, 1) + sweep(150, 60, 0.12) * env(0.12, 0.001, 30) * 0.6, t) for t in np.sort(rng.uniform(0, d, count))])


# ------------------------------------------------------------------ effects


def effects():
    """name -> sound, or a list of variants so that steady fire never repeats exactly."""
    s = {}
    # Small arms: three rounds with a lazy, human rhythm, and the hills answering.
    s["rifle"] = [outdoors(mix(*[at(gunshot(4200, 95, 0.16, 1.25) * g, t) for t, g in zip(np.cumsum([0, rng.uniform(0.075, 0.1), rng.uniform(0.07, 0.11)]), (1, 0.85, 0.95))]), 1.5, 0.42, 5, 0.38) for _ in range(3)]
    s["cannon"] = [outdoors(mix(gunshot(2600, 52, 0.34, 1.0), at(clack(rng.uniform(300, 380), 34) * 0.32, 0.055), at(bell(rng.uniform(2300, 3100), 0.12, 34) * 0.10, rng.uniform(0.16, 0.22))), 1.5, 0.40, 5, 0.36) for _ in range(4)]
    # Mortar: a hollow tube, then the shell coming down.
    tube = lambda: squash(sweep(150, 58, 0.5, 1.1) * env(0.5, 0.002, 9) * 1.6 + bp(noise(0.5), 210, 480) * env(0.5, 0.004, 13) * 2.6 + lp(noise(0.5), 1500) * env(0.5, 0.001, 30), 2.6)
    s["mortar"] = [outdoors(mix(tube(), clack(240, 26) * 0.4, at(whistle(0.62, f, f * 0.42) * 0.08, 0.42)), 2.0, 0.45, 6, 0.5) for f in (2150, 1900, 2350)]
    s["blast"] = [outdoors(explosion(1.0, 1.7, 130), 2.8, 0.5, 6, 0.6) for _ in range(3)]
    s["pop"] = [outdoors(explosion(0.55, 0.9, 60), 1.8, 0.42, 5, 0.45) for _ in range(3)]
    # The Arc Pylon is a thunderstorm at arm's length.
    def thunder():
        d = 0.9
        tear = np.repeat(rng.random(int(d * 900) + 1) > 0.5 + 0.45 * np.linspace(0, 1, int(d * 900) + 1), SR // 900 + 1)[: int(SR * d)]
        x = hp(noise(d), 1300) * lp(tear.astype(float), 6000) * env(d, 0.0005, 11) * 1.5 + lp(noise(d), 520) * env(d, 0.004, 5) * 3 + sweep(95, 34, d) * env(d, 0.002, 6)
        return squash(x + sq(2 * np.pi * np.cumsum(100 + 1300 * np.exp(-T(d) * 30)) / SR) * env(d, 0.001, 16) * 0.35, 3)
    s["zap"] = [outdoors(thunder(), 2.4, 0.5, 6, 0.55) for _ in range(3)]
    d = 0.7
    steam = np.sin(np.pi * T(d) / d) ** 0.6
    s["cryo"] = outdoors((hp(lp(noise(d), 7500), 900) + 0.8 * bp(noise(d), 130, 420)) * steam, 0.9, 0.22, 3)
    # Meridian Lance: a relay slams shut, a beam tears the air, the thunder follows.
    d = 1.1
    beam = sweep(2600, 90, d, 0.55, saw) * env(d, 0.001, 5.0) * 0.55 + lp(saw(2 * np.pi * 47 * T(d)) + saw(2 * np.pi * 47.6 * T(d)), 900) * env(d, 0.002, 4.2) * 0.8
    s["lance"] = [outdoors(mix(squash(beam + lp(noise(d), 700) * env(d, 0.001, 4.5) * 2.4 + sweep(110, 28, d, 0.8) * env(d, 0.001, 3.6) * 2.0, 3.4), crack(0.08, 80) * 1.2, clack(190, 18) * 0.5), 2.8, 0.52, 6, 0.6) for _ in range(2)]
    # Missile: ignition, then the motor tearing away from you.
    def missile():
        d = 1.15
        t = T(d)
        rush = bp(noise(d), 160, 2600) * (1 + 0.7 * lp(noise(d), 45, 2) / 0.045) * np.minimum(t / 0.02, 1) * np.exp(-t * 2.6)
        return mix(gunshot(1800, 60, 0.3, 0.7), squash(rush + sweep(420, 120, d, 0.7, saw) * np.exp(-t * 4) * 0.12, 2.4) * 0.8)
    s["missile"] = [outdoors(missile(), 1.5, 0.35, 4) for _ in range(2)]
    # Chitin: a crunch, a wet burst, a body hitting the ground.
    def squish():
        d = 0.32
        crunch = mix(*[at(bp(noise(0.03), 700, 4800) * env(0.03, 0.0005, 120) * rng.uniform(0.5, 1), t) for t in np.sort(rng.uniform(0, 0.09, 7))])
        wet = bp(noise(d), 180, 1100) * env(d, 0.004, 13) * (0.6 + 0.4 * np.sin(2 * np.pi * rng.uniform(30, 50) * T(d)))
        return squash(mix(crunch * 1.2, wet * 1.6, at(sweep(140, 46, d, 1.4) * env(d, 0.002, 13) * 1.4, 0.03)), 2.2)
    s["squish"] = [outdoors(squish(), 0.8, 0.22, 3) for _ in range(4)]
    d = 2.0
    t = T(d) / d
    fall = throat(d, 150 * (1 - 0.72 * t ** 0.7) + 30, ((90, 420, 1.2), (500, 1100, 0.9), (1500, 2900, 0.5)), 31, 0.7) * np.minimum(t / 0.03, 1) * (1 - t) ** 0.8
    s["bigdeath"] = outdoors(mix(squash(fall, 3.0) * 0.85, at(explosion(1.2, 1.9, 150) * 0.95, 0.55), at(rubble(1.3, 26) * 0.5, 0.6)), 3.2, 0.5, 6, 0.6)
    d = 2.4
    t = T(d) / d
    s["roar"] = outdoors(squash(throat(d, 46 + 62 * np.sin(np.pi * t ** 0.7) ** 1.5, ((40, 260, 2.0), (330, 820, 1.2), (1100, 2300, 0.6)), 19, 0.8) * np.sin(np.pi * t ** 0.75) ** 0.6, 3.6), 3.4, 0.62, 7, 0.7)
    d = 1.7
    e = np.sin(np.pi * T(d) / d) ** 1.3
    s["choir"] = room(sum(bp(saw(2 * np.pi * np.cumsum(f * (1 + 0.012 * np.sin(2 * np.pi * (4.3 + i * 0.4) * T(d) + i))) / SR), 260, 1300) for i, f in enumerate((116.5, 174.6, 185.0, 246.9, 349.2))) * e, 2.6, 0.62, 2600)
    # The Beacon is hit: the tower rings like a hull, and a klaxon goes off inside.
    d = 0.42
    klaxon = lambda: lp(sq(2 * np.pi * np.cumsum(330 - 70 * T(d) / d) / SR) + 0.6 * saw(2 * np.pi * np.cumsum(166 - 35 * T(d) / d) / SR), 2100) * np.minimum(T(d) / 0.02, 1) * np.minimum((d - T(d)) / 0.05, 1)
    s["alarm"] = outdoors(mix(explosion(0.7, 0.8, 30) * 0.9, bell(98, 1.3, 2.2, ((1, 1), (2.31, 0.8), (3.87, 0.6), (5.9, 0.35))) * 0.8, at(klaxon() * 0.55, 0.16), at(klaxon() * 0.55, 0.66)), 1.6, 0.4, 5)
    # A wave: the siren winds up while the guns open fire far away.
    far = lambda g: lp(explosion(1.3, 1.6, 0), 190) * g
    s["horn"] = outdoors(mix(siren(3.4) * 0.62, at(far(1.0), 0.25), at(far(0.8), 1.05), at(far(1.1), 1.5), horn(73.4, 2.6, 0.5, 700) * 0.9), 3.2, 0.6, 7, 0.7)
    # Quiet again: field drum and two low brass notes.
    snare = lambda g: (bp(noise(0.2), 700, 6000) * env(0.2, 0.001, 22) + 0.7 * sweep(230, 150, 0.2) * env(0.2, 0.001, 24)) * g
    roll = [at(snare(0.16 + 0.5 * i / 11), i * 0.052) for i in range(12)]
    s["waveclear"] = outdoors(mix(*roll, at(snare(1.0), 0.64), at(drum(110, 44, 0.9, 5, 0.4), 0.64), at((horn(146.8, 1.5, 0.05, 1300) + 0.8 * horn(220, 1.5, 0.05, 1300) + 0.7 * horn(73.4, 1.5, 0.05, 900)) * 1.2, 0.64)), 2.2, 0.4, 4)
    s["build"] = outdoors(mix(squash(sweep(120, 34, 0.5, 1.3) * env(0.5, 0.002, 8) * 1.8 + lp(noise(0.5), 700) * env(0.5, 0.001, 12) * 1.6, 2.6), clack(210, 16, 0.3) * 0.7, at(clack(330, 24) * 0.6, 0.16), at(clack(290, 24) * 0.7, 0.29)), 1.1, 0.3, 4)
    # A bolt pulled back and let go, then the new barrel locks in.
    s["upgrade"] = outdoors(mix(clack(620, 40) * 0.8, at(bp(noise(0.1), 900, 4200) * env(0.1, 0.02, 20) * 0.4, 0.05), at(clack(430, 34) * 1.0, 0.17), at(squash(sweep(140, 46, 0.4, 1.3) * env(0.4, 0.002, 10) * 1.5 + clack(240, 14, 0.4) * 1.2, 2.2), 0.36)), 1.0, 0.28, 4)
    s["sell"] = outdoors(mix(rubble(0.5, 9) * 0.8, at(clack(260, 16, 0.3) * 0.9, 0.32)), 0.9, 0.25, 3)
    s["click"] = room(mix(clack(880, 90, 0.05) * 0.8, sweep(300, 120, 0.04) * env(0.04, 0.001, 80) * 0.6), 0.1, 0.08)
    s["deny"] = room(mix(clack(170, 40) * 0.8, lp(sq(2 * np.pi * 92 * T(0.2)), 700) * env(0.2, 0.004, 12) * 0.7), 0.25, 0.12)
    # Skyfire: it screams down for 0.85 s, then the ground goes.
    d = 0.92
    t = T(d) / d
    dive = np.tanh(1.8 * np.sin(2 * np.pi * np.cumsum(1500 - 820 * t ** 1.4) / SR)) + 0.6 * np.sin(2 * np.pi * np.cumsum((1500 - 820 * t ** 1.4) * 1.19) / SR)
    s["strikecharge"] = outdoors((lp(dive, 3000) * 0.8 + bp(noise(d), 200, 1500) * 0.9 + lp(noise(d), 160) * 1.8 * t) * (0.08 + t ** 2.2) * np.minimum((1 - t) / 0.02, 1), 1.0, 0.3, 4)
    d = 2.6
    t = T(d)
    furnace = (lp(noise(d), 900) * 2 + bp(noise(d), 900, 4200) * 0.35) * (1 + 0.5 * lp(noise(d), 14, 2) / 0.025 * 0.4) * np.minimum(t / 0.05, 1) * np.exp(-0.9 * t) * np.minimum((d - t) / 0.8, 1)
    s["strikefire"] = outdoors(squash(mix(explosion(1.9, 2.6, 260) * 1.3, furnace * 0.7, at(explosion(1.2, 1.6, 120) * 0.6, 0.45), at(explosion(1.4, 1.6, 120) * 0.55, 0.95)), 2.0), 4.2, 0.55, 8, 0.9)
    # Overclock: engines spin up, belts lock.
    d = 1.5
    t = T(d) / d
    f = 34 * 2 ** (2.3 * t ** 1.4)
    motor = lp(saw(2 * np.pi * np.cumsum(f) / SR) + 0.7 * saw(2 * np.pi * np.cumsum(f * 1.503) / SR) + 0.5 * noise(d) * (0.5 + 0.5 * np.sin(2 * np.pi * np.cumsum(f) / SR)), 1900) * (0.25 + t) * np.minimum((1 - t) / 0.08, 1)
    s["overclock"] = outdoors(mix(squash(motor, 2.6) * 0.8, clack(300, 24) * 0.7, at(clack(420, 26) * 0.7, 0.2), at(gunshot(1500, 48, 0.4, 0.8), 1.38)), 1.8, 0.4, 5)
    timp = lambda f, g: drum(f * 1.12, f, 1.3, 3.4, 0.35, 420) * g
    s["victory"] = outdoors(mix(*[at(snare(0.1 + 0.4 * i / 15), i * 0.045) for i in range(16)], *[at((horn(f, L, 0.04, 2400) + 0.7 * horn(f * 1.5, L, 0.04, 2400) + 0.7 * horn(f / 2, L, 0.05, 1500)) * 1.3, t0) for f, L, t0 in ((196, 0.34, 0.72), (220, 0.34, 1.0), (261.6, 0.55, 1.28), (246.9, 0.32, 1.74), (293.7, 2.6, 2.02))],
                                *[at(timp(f, g), t0) for f, g, t0 in ((65.4, 0.9, 0.72), (65.4, 0.8, 1.28), (73.4, 1.3, 2.02), (73.4, 0.7, 2.4), (73.4, 1.2, 2.78))], at(hp(noise(2.4), 2600) * env(2.4, 0.004, 1.8) * 0.3, 2.02), at(far(0.9), 2.05)), 3.0, 0.42, 5)
    s["defeat"] = outdoors(mix(explosion(1.8, 2.4, 200) * 1.1, *[at((horn(f, L, 0.12, 900) + 0.8 * horn(f * 1.189, L, 0.12, 900) + 0.8 * horn(f / 2, L, 0.1, 700)) * 1.1, t0 + 0.9) for f, L, t0 in ((220, 0.9, 0), (207.7, 0.9, 0.8), (174.6, 0.9, 1.6), (155.6, 3.0, 2.4))],
                              *[at(timp(38.9 * 1.5, g), t0) for g, t0 in ((0.8, 0.9), (0.6, 1.7), (0.7, 2.5), (1.2, 3.3))], at(siren(3.4, 90, 330, 0.02, 0.95) * 0.35, 1.0)), 3.6, 0.5, 6, 0.8)
    return s


def underground():
    """The sandworm and the mines. Drawn from their own random numbers, so the older sounds stay as they are."""
    global rng
    rng = np.random.default_rng(41)
    s = {}
    # It comes up: the road tears open, stones fly, and something breathes out for the first time in a while.
    d = 2.3
    t = T(d) / d
    breath = throat(d, 34 + 58 * np.sin(np.pi * t ** 0.55) ** 2, ((38, 210, 2.2), (260, 700, 1.3), (900, 2600, 0.8)), 15, 1.3) * np.sin(np.pi * t ** 0.6) ** 0.8
    tear = lp(noise(1.1), 240) * (0.4 + 0.6 * np.repeat(rng.random(28), int(SR * 1.1) // 28 + 1)[: int(SR * 1.1)]) * env(1.1, 0.05, 3.0) * 4
    s["breach"] = [outdoors(mix(squash(tear, 2.4) * 0.8, explosion(1.1, 1.5, 260) * 0.6, at(squash(breath, 3.4) * 0.85, 0.12), at(rubble(1.4, 24) * 0.4, 0.25)), 3.0, 0.5, 6, 0.6) for _ in range(2)]
    # Down there: a long grind under your boots.
    d = 1.9
    t = T(d) / d
    grind = lp(noise(d), 120) * 3.2 * (1 + 0.6 * np.sin(2 * np.pi * np.cumsum(7 + 3 * np.sin(2 * np.pi * t)) / SR)) + bp(noise(d), 160, 520) * 0.7 * (lp(noise(d), 16, 2) / 0.027).clip(0, 2)
    s["dig"] = [outdoors((mix(grind, grit(d, 90, 400, 2400, 1.0) * 1.4)[: int(SR * d)]) * np.sin(np.pi * t) ** 1.2, 1.4, 0.35, 3) for _ in range(2)]
    # A mine: the click you get to hear, then a tall column of dirt.
    s["mine"] = [outdoors(mix(clack(rng.uniform(1300, 1700), 90, 0.05) * 0.7, at(explosion(0.8, 1.3, 260), 0.055), at(rubble(0.7, 9) * 0.25, 0.35)), 2.3, 0.46, 6, 0.5) for _ in range(3)]
    return s


def wire():
    """Something heavy leans into barbed wire: strands ring, twang and scrape past one another."""
    global rng
    rng = np.random.default_rng(67)
    out = []
    for _ in range(3):
        d = 0.9
        x = grit(d, 46, 2200, 7200, 1.3) * 0.7
        for _ in range(9):
            f = rng.uniform(420, 1900)
            n = rng.uniform(0.18, 0.5)
            # A plucked strand bends down a little as it goes slack.
            bend = f * (1 + 0.05 * np.exp(-T(n) * 22))
            ph = 2 * np.pi * np.cumsum(bend) / SR
            strand = (np.sin(ph) + 0.6 * np.sin(2.76 * ph) + 0.35 * np.sin(5.4 * ph)) * env(n, 0.002, 9.0)
            x = mix(x, at(strand * rng.uniform(0.08, 0.22), rng.uniform(0, 0.38)))
        scrape = bp(noise(0.55), 1500, 5200) * (0.3 + 0.7 * np.repeat(rng.random(22), int(SR * 0.55) // 22 + 1)[: int(SR * 0.55)]) * env(0.55, 0.03, 4.0)
        thud = lp(noise(0.2), 200) * env(0.2, 0.002, 20) * 2.2
        out.append(outdoors(mix(x, scrape * 0.5, thud), 0.9, 0.22, 3))
    return {"wire": out}


GROUPS = {"effects": effects, "underground": underground, "wire": wire}

# Lows, mids, highs and saturation where the usual mix does not fit.
COLOUR = {
    "rifle": (0.42, 1.7, 3.2, 2.4), "cannon": (0.34, 1.8, 3.4, 2.4), "mortar": (0.40, 2.2, 2.4, 2.0), "missile": (0.35, 1.5, 1.8, 2.0),
    "blast": (0.55, 1.9, 2.6, 2.6, 0.16), "pop": (0.45, 1.9, 2.4, 2.4, 0.2), "zap": (0.6, 1.8, 1.2, 2.2, 0.2), "lance": (0.5, 1.9, 2.2, 2.4, 0.2),
    "squish": (0.40, 2.0, 2.6, 1.8), "bigdeath": (0.6, 1.6, 2.4, 2.2), "roar": (0.45, 1.7, 2.4, 2.2), "strikefire": (0.6, 1.9, 2.8, 2.8, 0.16), "strikecharge": (1, 1, 1, 1.5, 0.6),
    "build": (0.35, 1.7, 2.0, 1.8), "upgrade": (0.4, 1.3, 1.3, 1.5), "sell": (0.5, 1.3, 1.3, 1.4), "click": (1, 1, 1, 1.0, 1), "deny": (1, 1, 1, 1.0, 1),
    "cryo": (0.7, 1, 0.8, 1.0), "choir": (1, 1, 1, 1.0), "horn": (0.8, 1.2, 1.6, 1.5), "waveclear": (0.7, 1.1, 1.3, 1.4), "victory": (0.8, 1.1, 1.3, 1.4), "defeat": (0.7, 1.2, 1.6, 1.5),
    "breach": (0.55, 1.8, 2.4, 2.4, 0.22), "dig": (0.7, 1.6, 1.4, 1.4, 0.5), "mine": (0.5, 2.0, 3.0, 2.8, 0.16),
    "wire": (0.5, 1.3, 1.6, 1.4, 0.5),
}


def front():
    """The rest of the war, somewhere past the horizon. Loops under every battle."""
    L = Loop(32)
    for lo, hi, g in ((28, 90, 1.0), (90, 260, 0.22)):
        for pan in (-0.7, 0.7):
            n = bp(noise(32), lo, hi)
            swell = 0.6 + 0.4 * np.sin(2 * np.pi * (np.arange(L.n) / L.n * 3 + rng.random()))
            L.add(n * swell, 0, 0.35 * g, pan)
    for t0 in np.sort(rng.uniform(0, 32, 21)):
        size = rng.uniform(0.9, 1.8)
        L.add(lp(explosion(size, 1.9, 0), rng.uniform(110, 330)) * rng.uniform(0.25, 1.0), t0, 0.8, rng.uniform(-0.9, 0.9))
    for t0 in rng.uniform(0, 31, 4):
        # A machine gun, two hills away.
        for i in range(rng.integers(5, 12)):
            L.add(lp(gunshot(1500, 70, 0.14, 0.2), 620) * 0.12, t0 + i * 0.105, 1.0, rng.choice((-0.6, 0.6)))
    return L.space(3.5, 0.9, 700)


# ------------------------------------------------------------------ music

NOTE = {n: i for i, n in enumerate("C C# D D# E F F# G G# A A# B".split())}


def hz(name):
    return 440 * 2 ** ((NOTE[name[:-1]] + 12 * (int(name[-1]) + 1) - 69) / 12)


class Loop:
    """Stereo buffer whose tails wrap round, so the loop point is inaudible."""

    def __init__(self, dur):
        self.n = int(SR * dur)
        self.b = np.zeros((2, self.n))

    def add(self, x, t, g=1.0, pan=0.0):
        i = (int(t * SR) + np.arange(len(x))) % self.n
        for c, k in ((0, np.sqrt((1 - pan) / 2)), (1, np.sqrt((1 + pan) / 2))):
            np.add.at(self.b[c], i, x * g * k * 1.414)

    def space(self, d, amt, fc):
        out = self.b * (1 - amt * 0.4)
        for c in range(2):
            ir = lp(noise(d) * np.exp(-T(d) * 6 / d), fc)
            ir = np.pad(ir / np.sqrt((ir ** 2).sum()), (0, max(0, self.n - len(ir))))[: self.n]
            out[c] += np.fft.irfft(np.fft.rfft(self.b[c]) * np.fft.rfft(ir), self.n) * amt
        return out


def drum(f0, f1, d, k, n=0.0, fc=800):
    return sweep(f0, f1, d, 1.5) * env(d, 0.002, k) + n * lp(noise(d), fc) * env(d, 0.001, k * 2)


def music_battle():
    beat = 60 / 108
    bars = 16
    L = Loop(bars * 4 * beat)
    chords = [("D2", ("D3", "A3", "F4")), ("D2", ("D3", "A3", "E4")), ("A#1", ("D3", "A#3", "F4")), ("C2", ("E3", "G3", "E4")),
              ("G1", ("D3", "A#3", "D4")), ("G1", ("D3", "G3", "C4")), ("A1", ("E3", "A3", "D4")), ("A1", ("E3", "A3", "C#4"))]
    # Uneven 3+3+2 pulse in the low strings.
    for b in range(bars):
        root, ch = chords[(b if b < 8 else b) % 8]
        t0 = b * 4 * beat
        for h in range(2):
            for i, s in enumerate((0, 0.5, 1.0, 1.5)):
                acc = 1.0 if i in (0, 3) else 0.62
                f = hz(root) * (2 if i in (1, 3) else 1)
                n = lp(saw(2 * np.pi * f * T(0.26)) + saw(2 * np.pi * f * 1.006 * T(0.26)), 520 + 480 * acc) * env(0.26, 0.006, 9)
                L.add(n, t0 + (h * 2 + s) * beat, 0.30 * acc, -0.25 if i % 2 else 0.2)
        for i, c in enumerate(ch):
            L.add(horn(hz(c), 4 * beat * 0.98, 0.35, 720 + 380 * (b >= 8)), t0, 0.13, (i - 1) * 0.6)
        # Timpani and field drum.
        for s, g in ((0, 1.0), (1.5, 0.55), (2.5, 0.7)):
            L.add(drum(130, 52, 0.7, 7, 0.4), t0 + s * beat, 0.62 * g)
        roll = [1, 3, 3.5] if b % 4 != 3 else [1, 2, 2.5, 3, 3.25, 3.5, 3.75]
        for s in roll:
            sn = bp(noise(0.16), 900, 6500) * env(0.16, 0.001, 26) + 0.5 * sweep(260, 170, 0.16) * env(0.16, 0.001, 30)
            L.add(sn, t0 + s * beat, 0.13 + 0.05 * (s % 1 == 0), 0.12)
        for s in range(8):
            L.add(hp(noise(0.05), 6500) * env(0.05, 0.001, 80), t0 + s * beat / 2, 0.05 if s % 2 else 0.028, 0.4)
        if b % 8 == 0:
            L.add(hp(noise(2.2), 2800) * env(2.2, 0.004, 2.0), t0, 0.10, -0.2)
    # Second half: a horn tune, wide leaps and long holds.
    tune = [("A3", 0, 1.5), ("D4", 1.5, 1), ("C4", 2.5, 1.5), ("G3", 4, 3), ("A3", 7, 1), ("A#3", 8, 1.5), ("F4", 9.5, 1), ("D4", 10.5, 1.5), ("E4", 12, 3.5),
            ("D4", 16, 1.5), ("G4", 17.5, 1), ("F4", 18.5, 1.5), ("D4", 20, 2), ("C4", 22, 2), ("E4", 24, 2), ("D4", 26, 2), ("C#4", 28, 3.6)]
    for n, s, d in tune:
        for det, pan in ((1, -0.3), (1.003, 0.3)):
            L.add(horn(hz(n) * det, d * beat, 0.05, 1700), (32 + s) * beat, 0.17, pan)
    return L.space(1.7, 0.42, 3800)


def music_menu():
    beat = 60 / 66
    bars = 16
    L = Loop(bars * 4 * beat)
    chords = [("D2", ("A3", "D4", "F4")), ("A#1", ("A#3", "D4", "F4")), ("G1", ("A#3", "D4", "G4")), ("A1", ("A3", "C#4", "E4")),
              ("F1", ("A3", "C4", "F4")), ("C2", ("G3", "C4", "E4")), ("G1", ("G3", "A#3", "D4")), ("A1", ("A3", "D4", "E4"))]
    for k, (root, ch) in enumerate(chords):
        t0, d = k * 8 * beat, 8 * beat + 1.6
        e = np.sin(np.pi * np.minimum(T(d) / d, 1)) ** 0.7
        for i, c in enumerate(ch):
            f = hz(c)
            for det in (0.997, 1, 1.0035):
                x = lp(saw(2 * np.pi * f * det * T(d) + i), 640 + 90 * i)
                L.add(x * e, t0 - 0.8, 0.055, (i - 1) * 0.7)
        r = hz(root)
        L.add((np.sin(2 * np.pi * r * T(d)) + 0.35 * np.sin(4 * np.pi * r * T(d))) * e, t0 - 0.8, 0.22)
        # The Beacon: a slow lamp chime, answered from far away.
        L.add(bell(hz(ch[2]) * 2, 4, 1.1), t0 + 1 * beat, 0.085, 0.45)
        L.add(bell(hz(ch[1]) * 2, 4, 1.3), t0 + 4.5 * beat, 0.05, -0.6)
        L.add(drum(85, 42, 1.4, 3.6, 0.15, 300), t0, 0.40)
        L.add(drum(85, 42, 1.2, 4.2, 0.1, 300), t0 + 3 * beat, 0.20)
    tune = [("F4", 16, 3), ("E4", 19, 1), ("D4", 20, 4), ("A#3", 24, 2), ("C#4", 26, 2), ("E4", 28, 3.5), ("C5", 32, 3), ("A4", 35, 1), ("G4", 36, 3.5), ("F4", 40, 2), ("D4", 42, 2), ("E4", 44, 5)]
    for n, s, d in tune:
        L.add(horn(hz(n), d * beat, 0.25, 950), (8 + s) * beat, 0.12, 0.1)
    return L.space(3.4, 0.75, 3000)


def save(name, x, out, peak):
    x = np.atleast_2d(x)
    if x.shape[0] == 1:
        x = np.repeat(x, 2, 0)
    x = x - x.mean(1, keepdims=True)
    x = x / np.abs(x).max() * peak
    with tempfile.NamedTemporaryFile(suffix=".wav") as f:
        with wave.open(f.name, "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes((x.T * 32767).astype("<i2").tobytes())
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", f.name, "-c:a", "vorbis", "-strict", "-2", "-q:a", "7", os.path.join(out, name + ".ogg")], check=True)
    rms = np.sqrt((x ** 2).mean())
    print(f"AUDIO {name:14} {x.shape[1] / SR:6.2f}s rms {rms:.3f}")


def save_group(name, out):
    for k, v in GROUPS[name]().items():
        for i, x in enumerate(v if isinstance(v, list) else [v]):
            save(f"{k}_{i + 1}", film(x, *COLOUR.get(k, ())), out, 0.92)


if __name__ == "__main__":
    out, *only = sys.argv[sys.argv.index("--") + 1:]
    os.makedirs(out, exist_ok=True)
    if only:
        for g in only:
            save_group(g, out)
        sys.exit()
    for f in os.listdir(out):
        if f.endswith(".ogg"):
            os.remove(os.path.join(out, f))
    save_group("effects", out)
    save("front", film(front(), 0.8, 2.0, 1.0, 1.3, 1.0), out, 0.8)
    save("music_battle", music_battle(), out, 0.85)
    save("music_menu", music_menu(), out, 0.8)
    save_group("underground", out)
    save_group("wire", out)
