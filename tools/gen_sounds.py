"""Generate the game's sounds into assets/sounds/*.ogg: synthesis with numpy, encoded with ffmpeg
(libvorbis). Mono, 44100 Hz. Music (the radio's songs) is in tools/radio.py.

A sound with several takes is written as name_1.ogg, name_2.ogg...: `Sfx::file` in src/audio.rs has
their number, the game picks one. Loops are made round: filters, echoes and everything mixed in go
on past the end at the start, so they repeat without a click. Engines are pitched by the game
(0.7 at rest to 1.8 at top speed).
Each sound has its own loudness (`SOUNDS`: dB, its loudest tenth of a second as the ear weighs it),
so the balance is in one table. Each take has its own random numbers: changing one never changes another.
Usage: python3 tools/gen_sounds.py [--only name,name] [out_dir]
"""
import subprocess, sys, zlib
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

SR = 44100
TAU = 2 * np.pi


# ---------------------------------------------------------------- tools
def n(secs):
    return int(round(secs * SR))


def times(secs):
    return np.arange(n(secs)) / SR


def noise(secs, rng):
    return rng.standard_normal(n(secs))


def shape(x, curve):
    """Through a filter: `curve(frequencies)` is how much of each stays. Round, for loops."""
    f = np.fft.rfftfreq(len(x), 1 / SR)
    return np.fft.irfft(np.fft.rfft(x) * curve(f), len(x))


def band(x, lo=0, hi=SR, steep=2):
    """Between `lo` and `hi` Hz; at the ends of a one-shot it needs some silence to ring into."""
    def curve(f):
        low = 1 / np.sqrt(1 + (lo / np.maximum(f, 1e-3)) ** (2 * steep)) if lo else 1.0
        return low / np.sqrt(1 + (f / hi) ** (2 * steep))
    return shape(x, curve)


def peak_at(x, centres, width=0.12, floor=0.0):
    """Resonances: (Hz, how strong) each, as a horn, a pipe or a throat has them."""
    return shape(x, lambda f: floor + sum(a * np.exp(-(np.log(np.maximum(f, 1) / c) / width) ** 2) for c, a in centres))


def decay(secs, tau, attack=0.001):
    t = times(secs)
    return np.minimum(1, t / attack) * np.exp(-t / tau)


def glide(freq, whole=False):
    """The phase (in cycles) of a tone following `freq` (Hz per sample); `whole`: ends on a whole cycle."""
    p = np.cumsum(freq) / SR
    return p * (round(p[-1]) / p[-1]) if whole else p


def saw(phase):
    """Without the harsh aliasing of a plain one (polyBLEP)."""
    d = np.maximum(np.diff(phase, append=2 * phase[-1] - phase[-2]), 1e-9)
    p = phase % 1.0
    y = 2 * p - 1
    a, b = p < d, p > 1 - d
    q = p[a] / d[a]
    y[a] -= 2 * q - q * q - 1
    q = (p[b] - 1) / d[b]
    y[b] -= q * q + 2 * q + 1
    return y


def square(phase, width=0.5):
    return saw(phase) - saw(phase + width)


def put(buf, x, at, level=1.0, wrap=False):
    """Mixes `x` into `buf` from `at` seconds; `wrap`: past the end round to the start (loops)."""
    i = n(at)
    if wrap:
        np.add.at(buf, (i + np.arange(len(x))) % len(buf), x * level)
    elif i < len(buf):
        x = x[: len(buf) - i]
        buf[i:i + len(x)] += x * level
    return buf


def ring(freqs, decays, levels, secs, rng):
    """Something struck: a sum of tones dying away."""
    t = times(secs)
    return sum(a * np.exp(-t / d) * np.sin(TAU * f * t + rng.uniform(0, TAU)) for f, d, a in zip(freqs, decays, levels))


def room(x, secs, rng, wet, lo=150, hi=4000, wrap=False, gap=0.01):
    """The echo of a street or a hall, `secs` long."""
    ir = band(noise(secs * 1.2, rng), lo, hi) * np.exp(-6.9 * times(secs * 1.2) / secs)  # (filtered after, its start would ring at its end)
    ir[: n(gap)] = 0
    ir /= np.sqrt((ir ** 2).sum())
    if wrap:
        ir = np.pad(ir, (0, -len(ir) % len(x))).reshape(-1, len(x)).sum(0)
        return x + wet * np.fft.irfft(np.fft.rfft(x) * np.fft.rfft(ir), len(x))
    size = len(x) + len(ir)
    return np.pad(x, (0, len(ir))) + wet * np.fft.irfft(np.fft.rfft(x, size) * np.fft.rfft(ir, size), size)


def hard(x, drive):
    """Driven till it bends: louder, rougher, never past 1."""
    return np.tanh(x / (np.abs(x).max() + 1e-9) * drive)


def grains(secs, rng, count, lo, hi, tau, spread=lambda r: r.random()):
    """Many tiny clicks: gravel, glass, crunching snow, rain."""
    out = np.zeros(n(secs))
    for _ in range(count):
        g = rng.standard_normal(n(tau * 5)) * decay(tau * 5, tau, 0.0003)
        put(out, g, spread(rng) * (secs - tau * 5), rng.uniform(0.2, 1) ** 2)
    return band(np.pad(out, n(0.05)), lo, hi)[n(0.05):][:len(out)]


def swells(secs, rng, parts=3):
    """A slow, round, random going up and down, 0..1."""
    t = times(secs) / secs
    y = sum(np.sin(TAU * (k * t + rng.random())) / k ** 0.5 for k in range(1, parts + 1))
    return (y - y.min()) / (y.max() - y.min())


# ---------------------------------------------------------------- vehicles
def engine(k, rng):
    """Firing cylinders ringing in an exhaust pipe: a car's four, a sports car's V8, a truck's
    diesel, a motorbike's uneven two."""
    fire, order, pipe, hiss, drive, clatter = [
        (62, [1, .86, .95, .8], [(95, 1), (190, .7), (420, .35), (900, .12)], .10, 1.6, .0),
        (84, [1, .55, .9, .7, .6, 1, .5, .85], [(80, 1), (170, 1), (330, .7), (760, .4), (1500, .15)], .12, 2.6, .0),
        (46, [1, .9, .8, .95, .85, .9], [(60, 1), (125, .9), (260, .4), (520, .2)], .10, 1.8, .5),
        (58, [1, .8], [(110, 1), (240, .9), (520, .5), (1250, .3)], .08, 2.4, .1),
    ][k]
    rounds = round(2.0 * fire / len(order))
    secs = rounds * len(order) / fire
    x = np.zeros(n(secs))
    soft = np.zeros(n(secs))
    for i in range(rounds * len(order)):
        late = 0.22 if k == 3 and i % 2 else 0.0  # the bike's limp
        at = (i + late + rng.normal(0, 0.012)) / fire
        a = order[i % len(order)] * rng.uniform(0.92, 1.05)
        puff = decay(0.03, 0.0035, 0.0012) - 0.5 * decay(0.03, 0.007, 0.004)
        put(x, puff, at % secs, a, wrap=True)
        put(soft, decay(0.012, 0.0016) * rng.standard_normal(n(0.012)), at % secs, a, wrap=True)
    body = peak_at(x, pipe, 0.35, 0.03)
    body = body / np.abs(body).max()
    air = band(noise(secs, rng), 400, 2600) * (0.5 + 0.5 * np.clip(body, 0, 1))
    y = hard(body + hiss * air / np.abs(air).max(), drive)
    if clatter:
        c = peak_at(soft, [(1100, 1), (2300, .8), (3400, .4)], 0.2)
        y = y + clatter * 0.35 * c / np.abs(c).max()
    return band(y, 38, 5000)


def tyres(k, rng):
    """Rubber sticking and slipping: a few wandering squeals over a hiss."""
    secs = 1.6
    t = times(secs) / secs
    y = np.zeros(n(secs))
    for f, a in [((820, 1), (1240, .7), (1660, .35)), ((690, 1), (1010, .8), (2050, .3))][k]:
        wander = 1 + 0.03 * np.sin(TAU * (3 * t + rng.random())) + 0.018 * np.sin(TAU * (11 * t + rng.random()))
        rough = shape(noise(secs, rng), lambda q: (q < 90) * 1.0)
        tone = saw(glide(f * wander * (1 + 0.012 * rough / rough.std()), whole=True))
        y += a * tone * (0.65 + 0.35 * swells(secs, rng, 9))
    y = peak_at(y, [(900, 1), (1700, .9), (3000, .5)], 0.3, 0.05)
    hiss = band(noise(secs, rng), 1200, 6000) * (0.6 + 0.4 * swells(secs, rng, 12))
    return y / y.std() + 0.45 * hiss / hiss.std()


def horn(k, rng):
    """Two notes through a trumpet: a car, a sports car, a truck's air horns, a motorbike's beep."""
    pair = [(415, 523), (494, 622), (185, 233, 277), (610, 0)][k]
    secs = 1.0
    y = sum(saw(glide(np.full(n(secs), float(f)), whole=True)) for f in pair if f)
    y = peak_at(hard(y, 1.6), [[(900, 1), (2100, .8)], [(1100, 1), (2600, .9)], [(380, 1), (900, .8), (1700, .4)], [(1300, 1), (2700, .5)]][k], 0.45, 0.12)
    return y


def alarm(k, rng):
    """The car's own idea of a panic: whoops, two tones, a horn in bursts."""
    secs = 2.0
    t = times(secs)
    if k == 0:
        y = square(glide(700 + 900 * (t * 2.5 % 1.0), whole=True))
    elif k == 1:
        y = square(glide(np.where(t * 3 % 1 < 0.5, 1180.0, 880.0), whole=True), 0.35)
    else:
        on = (t * 2 % 1 < 0.55) * 1.0
        y = (saw(glide(np.full(len(t), 440.0), True)) + saw(glide(np.full(len(t), 554.0), True))) * shape(on, lambda f: 1 / (1 + (f / 60) ** 2))
    return room(peak_at(y, [(1250, 1), (2500, .8)], 0.35, 0.08), 0.5, rng, 0.35, wrap=True)


def siren(freq, rng):
    y = hard(saw(glide(freq, whole=True)), 1.5)
    return room(peak_at(y, [(750, .9), (1400, 1), (2600, .45)], 0.35, 0.04), 0.9, rng, 0.4, wrap=True)


def siren_police(k, rng):
    """The slow wail, and the quick yelp."""
    t = times(5.0 if k == 0 else 1.6)
    up = 0.5 - 0.5 * np.cos(TAU * t / 5.0) if k == 0 else 1 - np.abs((t / 0.4) % 1 * 1.6 - 0.8).clip(0, 0.8) / 0.8
    return siren(620 + 830 * up ** 0.8, rng)


def siren_ambulance(k, rng):
    """Hi-lo, and a slow warble."""
    t = times(2.4)
    high = 0.5 + 0.5 * np.tanh(12 * np.sin(TAU * t / 1.2))
    return siren(690 + 230 * high if k == 0 else 800 + 260 * np.sin(TAU * t / 0.6), rng)


def door(k, rng):
    """The handle, the hinge, and it falls shut."""
    y = np.zeros(n(0.6))
    put(y, band(noise(0.02, rng), 1500, 7000) * decay(0.02, 0.003), 0.0, 0.5)
    put(y, band(noise(0.02, rng), 1500, 7000) * decay(0.02, 0.002), 0.045, 0.35)
    at = 0.2 + 0.03 * k
    put(y, ring([78, 131, 214, 338, 560], [.07, .055, .04, .025, .015], [1, .9, .6, .4, .25], 0.35, rng), at)
    put(y, band(noise(0.1, rng), 200, 2800) * decay(0.1, 0.012), at, 0.8)
    put(y, band(noise(0.03, rng), 2200, 8000) * decay(0.03, 0.004), at + 0.012, 0.3)
    return room(y, 0.25, rng, 0.2)


def metal(rng, secs, lo, hi, count, tau):
    """Sheet metal hit: tones at odd distances, the high ones gone first."""
    f = np.exp(rng.uniform(np.log(lo), np.log(hi), count))
    return ring(f, tau * (lo / f) ** 0.45 * rng.uniform(0.6, 1.3, count), (lo / f) ** 0.3 * rng.uniform(0.3, 1, count), secs, rng)


def crash(k, rng):
    """A bump: a thud, a dented panel, bits falling."""
    y = np.zeros(n(0.9))
    t = times(0.3)
    put(y, np.sin(TAU * glide(110 * np.exp(-t / 0.08) + 45)) * decay(0.3, 0.06), 0, 1.0)
    put(y, metal(rng, 0.6, 170, 3200, 26, 0.12) * decay(0.6, 0.2), 0.0, 0.28)
    put(y, band(noise(0.3, rng), 250, 5000) * decay(0.3, 0.035), 0, 0.9)
    put(y, grains(0.6, rng, 26, 1500, 8000, 0.003, lambda r: r.random() ** 1.6), 0.05, 0.9)
    return room(hard(y, 2.0), 0.5, rng, 0.25)


def smash(k, rng):
    """A hard crash: the front folds up, a window goes."""
    y = np.zeros(n(1.8))
    t = times(0.5)
    put(y, np.sin(TAU * glide(130 * np.exp(-t / 0.1) + 36)) * decay(0.5, 0.11), 0, 1.3)
    for at, a in ((0, 1), (0.05 + rng.uniform(0, .03), .7), (0.13 + rng.uniform(0, .05), .5)):  # it folds in steps
        put(y, metal(rng, 0.9, 110, 3800, 34, 0.2) * decay(0.9, 0.25), at, 0.28 * a)
        put(y, band(noise(0.4, rng), 180, 5500) * decay(0.4, 0.05), at, a)
    glass = np.zeros(n(1.3))
    for _ in range(46):
        f = rng.uniform(2600, 8200)
        put(glass, ring([f, f * 1.51], [.025, .012], [1, .5], 0.12, rng), rng.random() ** 1.7 * 1.1, rng.uniform(0.1, 1) ** 2)
    put(y, glass, 0.08, 0.4)
    return room(hard(y, 2.6), 0.9, rng, 0.35)


# ---------------------------------------------------------------- fights
def shot(rng, crack, body, thump, tail, wet, secs=0.45):
    """A gun: the crack, the muzzle's body, the kick, the street answering."""
    y = np.zeros(n(secs))
    put(y, band(noise(0.05, rng), 1200, 14000) * decay(0.05, crack, 0.0002), 0, 1.6)
    put(y, band(noise(0.25, rng), 220, 3200) * decay(0.25, body, 0.0004), 0, 1.7)
    t = times(0.25)
    put(y, np.sin(TAU * glide(thump * np.exp(-t / 0.03) + 48)) * decay(0.25, body * 1.6, 0.0008), 0, 1.3)
    y = hard(y, 3.2)
    slap = np.zeros(n(secs + 0.2))
    put(slap, y, 0)
    put(slap, band(np.pad(y, (0, n(0.1))), 200, 1800), 0.085 + rng.uniform(0, .03), 0.16)  # off the wall across
    return room(slap, tail, rng, wet, 120, 3000)


def gunshot(k, rng):
    return shot(rng, 0.004, 0.018, 190, 0.8, 0.30)


def smg(k, rng):
    return shot(rng, 0.003, 0.010, 230, 0.4, 0.18, 0.25)


def shotgun(k, rng):
    y = shot(rng, 0.007, 0.042, 140, 1.3, 0.45, 0.8)
    for at, f in ((0.42, 1), (0.55, 1.25)):  # and the pump
        put(y, metal(rng, 0.09, 700 * f, 5000, 12, 0.02) * 0.12 + band(noise(0.09, rng), 900, 6000) * decay(0.09, 0.012) * 0.25, at, 0.5)
    return y


def launcher(k, rng):
    t = times(1.1)
    whoosh = band(noise(1.1, rng), 250, 2400) * np.minimum(1, t / 0.03) * np.exp(-t / 0.35)
    y = np.zeros(n(1.1))
    put(y, whoosh / whoosh.std() * 0.3, 0.02)
    put(y, np.sin(TAU * glide(150 * np.exp(-t / 0.06) + 50)) * decay(1.1, 0.09), 0, 1.2)
    return room(y, 0.9, rng, 0.3)


def explosion(k, rng):
    """The blast, the boom under it, the fire's roar, things coming down."""
    secs = 3.2
    t = times(secs)
    y = np.zeros(n(secs))
    put(y, band(noise(0.2, rng), 500, 12000) * decay(0.2, 0.012, 0.0003), 0, 1.4)
    put(y, np.sin(TAU * glide(75 * np.exp(-t / 0.18) + 30)) * decay(secs, 0.42, 0.002), 0, 1.6)
    low, high = band(noise(secs, rng), 30, 260), band(noise(secs, rng), 200, 1700)
    put(y, low / low.std() * decay(secs, 0.55, 0.004), 0, 0.6)
    put(y, high / high.std() * decay(secs, 0.16, 0.003), 0, 0.55)
    flutter = 1 + 0.5 * shape(noise(secs, rng), lambda f: (f < 14) * 12.0)
    put(y, low / low.std() * flutter * np.exp(-((t - 0.7) / 0.6) ** 2), 0, 0.12)
    y = hard(y, 3.0)
    put(y, grains(2.2, rng, 70, 700, 6000, 0.004, lambda r: r.random() ** 1.3), 0.35, 0.25)
    for _ in range(5):
        put(y, metal(rng, 0.4, 400, 4000, 9, 0.07), rng.uniform(0.5, 1.9), rng.uniform(0.01, 0.035))
    return room(y, 1.8, rng, 0.4, 60, 1800)


def punch(k, rng):
    t = times(0.18)
    f = rng.uniform(95, 135)
    y = np.sin(TAU * glide(f * np.exp(-t / 0.05) + 45)) * decay(0.18, 0.03)
    slap = band(noise(0.18, rng), 350, 2600) * decay(0.18, rng.uniform(0.006, 0.011), 0.0006)
    cloth = band(noise(0.18, rng), 900, 4500) * decay(0.18, 0.03, 0.01)
    return room(hard(y + 1.1 * slap / np.abs(slap).max() + 0.1 * cloth, 1.8), 0.15, rng, 0.15)


def knock(k, rng):
    """A post or a bin on the bumper: a bar's own odd tones."""
    f = [212, 287, 168][k]
    y = ring([f, f * 2.76, f * 5.4, f * 8.9, f * 1.51], [.35, .22, .12, .06, .18], [1, .8, .5, .3, .4], 0.9, rng)
    y = y * 0.3 + np.pad(band(noise(0.05, rng), 500, 6000) * decay(0.05, 0.006), (0, n(0.9) - n(0.05)))
    return room(y, 0.4, rng, 0.2)


# ---------------------------------------------------------------- on foot
def step(k, rng):
    """A shoe on stone: heel, then sole."""
    y = np.zeros(n(0.16))
    for at, a in ((0, 1), (rng.uniform(0.035, 0.05), 0.45)):
        put(y, band(noise(0.04, rng), 700, 4200) * decay(0.04, rng.uniform(.003, .005), 0.0004), at, a)
        put(y, np.sin(TAU * rng.uniform(105, 140) * times(0.06)) * decay(0.06, 0.012), at, 0.35 * a)
    put(y, band(noise(0.08, rng) * np.hanning(n(0.08)), 2500, 7000), 0.03, 0.05)
    return room(y, 0.18, rng, 0.2)


def step_soft(k, rng):
    """On grass, sand or earth."""
    y = grains(0.2, rng, 60, 300, 3000, 0.004, lambda r: r.beta(2, 3))
    thud = np.sin(TAU * 85 * times(0.2)) * decay(0.2, 0.022, 0.004)
    return y / np.abs(y).max() + 0.6 * thud


def step_snow(k, rng):
    """Snow crunches: pressed, then it gives."""
    y = grains(0.26, rng, 150, 900, 6500, 0.0022, lambda r: r.beta(2, 2.5))
    squeak = band(noise(0.26, rng), 1500, 2300) * np.exp(-((times(0.26) - 0.13) / 0.05) ** 2)
    return y / np.abs(y).max() + 0.25 * squeak / np.abs(squeak).max()


# ---------------------------------------------------------------- water
def bubbles(secs, rng, count, lo, hi):
    y = np.zeros(n(secs))
    for _ in range(count):
        f, d = rng.uniform(lo, hi), rng.uniform(0.006, 0.02)
        t = times(d * 5)
        put(y, np.sin(TAU * glide(f * (1 + 6 * t))) * decay(d * 5, d, 0.002), rng.random() * (secs - d * 5), rng.uniform(0.2, 1) ** 2)
    return y


def swim(k, rng):
    t = times(0.6)
    y = band(noise(0.6, rng), 350, 3800) * np.sin(np.pi * t / 0.6) ** 1.5 * (1 - 0.6 * t / 0.6)
    return y / np.abs(y).max() + 0.6 * bubbles(0.6, rng, 9, 350, 900)


def splash(k, rng):
    secs = 1.7
    y = np.zeros(n(secs))
    t = times(0.4)
    put(y, np.sin(TAU * glide(120 * np.exp(-t / 0.07) + 45)) * decay(0.4, 0.08), 0, 0.9)
    spray = band(noise(secs, rng), 500, 7000) * decay(secs, 0.3, 0.02)
    put(y, spray / np.abs(spray).max(), 0.01, 1.1)
    put(y, bubbles(1.4, rng, 60, 300, 1600), 0.2, 0.35)
    return room(y, 0.5, rng, 0.15)


def shark(k, rng):
    """Something big under you: two low strings, closing in, over a slow heart."""
    secs = 1.6
    y = np.zeros(n(secs))
    for at, f in ((0.0, 41.2), (0.8, 43.65)):
        t = times(0.6)
        bow = saw(glide(np.full(len(t), f * 2))) + saw(glide(np.full(len(t), f * 2.01))) + saw(glide(np.full(len(t), f)))
        put(y, band(bow, 40, 700) * np.minimum(1, t / 0.05) * np.exp(-t / 0.28), at, 0.5, wrap=True)
        beat = np.sin(TAU * glide(70 * np.exp(-t / 0.05) + 40)) * decay(0.6, 0.07, 0.004)
        put(y, beat, at, 1.0, wrap=True)
    return room(y, 1.2, rng, 0.35, 50, 900, wrap=True)


def bite(k, rng):
    y = np.zeros(n(1.3))
    for at in (0.0, 0.16):
        put(y, grains(0.14, rng, 40, 700, 6000, 0.003), at, 1.2)
        t = times(0.2)
        put(y, np.sin(TAU * glide(140 * np.exp(-t / 0.04) + 50)) * decay(0.2, 0.04), at, 0.8)
    put(y, splash(0, rng), 0.05, 0.6)
    return hard(y, 1.8)


# ---------------------------------------------------------------- all around
def rain(k, rng):
    secs = 9.0
    hiss = shape(noise(secs, rng), lambda f: (f / 2500) ** 0.5 / (1 + (f / 5200) ** 2.4) * (f > 150))
    low = band(noise(secs, rng), 180, 700)
    y = hiss / hiss.std() * (0.9 + 0.1 * swells(secs, rng, 6)) + 0.35 * low / low.std()
    drops = np.zeros(n(secs))
    for _ in range(900):  # on tin, stone and puddles near you
        f = np.exp(rng.uniform(np.log(700), np.log(5200)))
        put(drops, np.sin(TAU * f * times(0.02)) * decay(0.02, rng.uniform(.0015, .005), 0.0003), rng.random() * secs, rng.uniform(.1, 1) ** 3, wrap=True)
    return y * 0.2 + drops * 0.8


def wind(k, rng):
    secs = 16.0
    y = band(noise(secs, rng), 60, 260) * 3 * (0.4 + 0.6 * swells(secs, rng, 4))
    for f in (330, 460, 640, 900):  # round corners and through wires, each when it likes
        howl = peak_at(noise(secs, rng), [(f, 1)], 0.05)
        y += howl / howl.std() * 0.5 * swells(secs, rng, 5) ** 2.5 * (330 / f) ** 0.6
    return y


def street(k, rng):
    """The city far off: a rumble, cars going by streets away, a hum."""
    secs = 24.0
    t = times(secs)
    y = band(noise(secs, rng), 35, 170) * 5 * (0.7 + 0.3 * swells(secs, rng, 4))
    for _ in range(9):
        at, wide = rng.random() * secs, rng.uniform(0.9, 2.2)
        near = (t - at + secs / 2) % secs - secs / 2
        car = band(noise(secs, rng), 180, rng.uniform(700, 1500))
        y += car / car.std() * np.exp(-(near / wide) ** 2) * rng.uniform(0.25, 0.6)
    for f in (60, 120, 181):
        y += 0.05 * np.sin(TAU * round(f * secs) / secs * t)
    return room(y, 1.5, rng, 0.3, 60, 900, wrap=True)


def surf(k, rng):
    """The sea along a beach: waves run up, foam runs back."""
    secs = 22.0
    t = times(secs)
    y = band(noise(secs, rng), 50, 260) * 1.5
    deep, foam = band(noise(secs, rng), 120, 900), band(noise(secs, rng), 900, 6500)
    for at in (0.5, 8.3, 14.9):
        since = (t - at) % secs
        y += deep / deep.std() * (since / 1.8) ** 2 * np.exp(2 - 2 * since / 1.8) * 0.8
        y += foam / foam.std() * (since / 3.0) ** 2.5 * np.exp(2.5 - 2.5 * since / 3.0) * 0.4
    return y


def crickets(k, rng):
    """A warm night: a few of them, each with its own note and pace."""
    secs = 12.0
    y = np.zeros(n(secs))
    for f, every, pulses, a in ((4300, 0.75, 4, 1), (4720, 1.0, 5, .6), (3950, 0.6, 3, .45), (5200, 1.5, 9, .25)):
        t = times(0.022)
        chirp = np.sin(TAU * f * t) * np.hanning(len(t))
        for i in range(round(secs / every)):
            for p in range(pulses):
                put(y, chirp, (i * every + rng.uniform(0, .03) + p * 0.036) % secs, a * rng.uniform(.7, 1), wrap=True)
    return room(y, 0.6, rng, 0.3, 2000, 7000, wrap=True)


def gull(k, rng):
    """A seagull's cry, a few in a row, falling."""
    y = np.zeros(n(2.4))
    at = 0.0
    for i in range([2, 4, 3][k]):
        d = [0.55, 0.28, 0.4][k] * rng.uniform(0.85, 1.1)
        t = times(d) / d
        f = [1250, 1450, 1100][k] * (1 + 0.45 * np.sin(np.pi * np.minimum(1, t * 1.5)) - 0.25 * t) * (1 + 0.02 * np.sin(TAU * 38 * t * d))
        cry = peak_at(saw(glide(f)), [(1500, 1), (2900, .8), (4300, .3)], 0.25, 0.02) * np.sin(np.pi * t) ** 0.6
        put(y, cry, at, rng.uniform(0.7, 1))
        at += d + rng.uniform(0.06, 0.14)
    return room(y, 1.2, rng, 0.4, 500, 4000)


def far(x, rng, hi, secs=2.2):
    """Streets away: dull, and mostly echo."""
    return room(band(np.pad(x, n(0.1)), 150, hi), secs, rng, 1.0, 150, hi, gap=0.05)


def far_siren(k, rng):
    t = times(6.0)
    f = 620 + 700 * (0.5 - 0.5 * np.cos(TAU * t / 3.0)) if k == 0 else 700 + 200 * np.tanh(9 * np.sin(TAU * t / 1.3))
    return far(saw(glide(f)) * np.sin(np.pi * t / 6.0) ** 1.5, rng, 1300)


def far_horn(k, rng):
    y = np.zeros(n(1.6))
    for at, d in [((0, .14), (.24, .7)), ((0, .9),), ((0, .1), (.17, .1), (.34, .4))][k]:
        t = times(d)
        tone = sum(saw(glide(np.full(len(t), f))) for f in [(392, 494), (311, 370), (466, 587)][k])
        put(y, tone * np.minimum(1, np.minimum(t, d - t) / 0.02), at)
    return far(y, rng, 1500)


def subway(k, rng):
    """Under the street: it swells, the wheels go over the joints in twos, the rails sing."""
    secs = 8.0
    t = times(secs)
    y = band(noise(secs, rng), 28, 130) * 6
    at = 0.3
    while at < secs - 0.6:
        for off, a in ((0, 1), (0.14, .8)):
            hit = ring([58, 97, 143, 410], [.09, .07, .05, .02], [1, .8, .5, .15], 0.3, rng)
            put(y, hit, at + off, 0.9 * a)
        at += 0.68
    sing = peak_at(noise(secs, rng), [(1720, 1), (2380, .5)], 0.012)
    y += sing / sing.std() * 0.05 * swells(secs, rng, 7) ** 2
    return room(y * np.sin(np.pi * t / secs) ** 1.4, 1.5, rng, 0.4, 40, 700)


def thunder(k, rng):
    """A crack (the first two takes), then it rolls about and away."""
    secs = 6.5
    t = times(secs)
    roll = band(noise(secs, rng), 25, [260, 180, 110][k])
    loud = np.zeros(n(secs))
    for i in range(9):
        at = [0.05, 0.1, 0.6][k] + i * rng.uniform(0.35, 0.65)
        loud += np.exp(-((t - at) / rng.uniform(.15, .5)) ** 2) * rng.uniform(.4, 1) * np.exp(-i / 3.5)
    y = roll / roll.std() * loud * 0.4
    if k < 2:
        put(y, grains(0.5, rng, 90, 300, 7000, 0.006, lambda r: r.random() ** 2.5), 0, [1.6, 0.7][k])
        put(y, band(noise(0.5, rng), 90, 2500) * decay(0.5, 0.07, 0.002), 0.02, [1.2, .6][k])
    return room(y * np.minimum(1, (secs - t) / 0.8), 3.0, rng, 0.6, 30, 500)


# ---------------------------------------------------------------- phone, menus and banners
def phone(k, rng):
    """A payphone's two brass bells and the clapper between them; then quiet."""
    y = np.zeros(n(3.0))
    for i in range(24):
        f = (1130, 1410)[i % 2]
        put(y, ring([f, f * 2.02, f * 2.98, f * 4.1], [.16, .09, .05, .03], [1, .5, .4, .2], 0.5, rng), i * 0.05 + rng.uniform(0, .003), rng.uniform(.8, 1))
        put(y, band(noise(0.01, rng), 2000, 9000) * decay(0.01, 0.001), i * 0.05, 0.4)
    return room(y, 0.5, rng, 0.2, wrap=True)


def click(k, rng):
    y = np.sin(TAU * glide(np.full(n(0.06), 1250.0))) * decay(0.06, 0.008) + 0.4 * np.sin(TAU * 2500 * times(0.06)) * decay(0.06, 0.004)
    return y


def note(m):
    return 440 * 2 ** ((m - 69) / 12)


def brass(m, secs, bright=1.0):
    """A synth's brass: three saws, opening up and closing."""
    t = times(secs + 0.25)
    x = sum(saw(glide(np.full(len(t), note(m) * d))) for d in (0.994, 1.0, 1.007))
    dull, sharp = band(x, 60, 900), band(x, 60, 1200 + 4200 * bright)
    gate = np.minimum(1, t / 0.012) * np.where(t < secs, 1, np.exp(-(t - secs) / 0.06))
    return (dull + (sharp - dull) * np.exp(-t / 0.18)) * gate / 3


def tune(parts, secs, rng, wet=0.35):
    """(when, how long, notes, brightness): chords of brass in a hall."""
    y = np.zeros(n(secs))
    for at, d, ms, b in parts:
        for m in ms:
            put(y, brass(m, d, b), at)
    return room(y, 1.6, rng, wet, 200, 5000)


def bell(m, secs=1.2):
    t = times(secs)
    return np.sin(TAU * note(m) * t + 2.5 * np.exp(-t / 0.15) * np.sin(TAU * note(m) * 3.5 * t)) * decay(secs, 0.35)


def passed(k, rng):
    y = tune([(0, .13, (60, 64, 67), .8), (.18, .13, (60, 64, 67), .8), (.36, .3, (65, 69, 72), 1), (.72, 1.1, (67, 71, 74, 79), 1)], 2.6, rng)
    for i, m in enumerate((79, 83, 86, 91)):
        put(y, bell(m), 0.74 + i * 0.09, 0.5)
    return y


def failed(k, rng):
    return tune([(0, .22, (57, 60, 64), .6), (.3, .22, (55, 58, 62), .5), (.6, 1.2, (50, 53, 57, 45), .35)], 2.4, rng)


def wasted(k, rng):
    """The floor goes: a hit, and a chord sinking away."""
    secs = 3.0
    t = times(secs)
    sink = 2 ** (-np.clip(t - 0.4, 0, 9) * 0.35)
    x = sum(saw(glide(note(m) * sink * d)) for m in (45, 52, 57, 60) for d in (0.995, 1.005))
    y = band(x, 40, 900) * np.minimum(1, t / 0.02) * np.exp(-t / 1.1) / 8
    put(y, np.sin(TAU * glide(90 * np.exp(-t / 0.1) + 32)) * decay(secs, 0.5), 0, 1.2)
    put(y, band(noise(0.4, rng), 100, 3000) * decay(0.4, 0.05), 0, 0.6)
    return room(y, 2.2, rng, 0.5, 80, 2500)


def busted(k, rng):
    """Two stabs, and the cell door."""
    y = tune([(0, .12, (45, 57, 60, 63), .9), (.24, .5, (44, 56, 59, 62), .8)], 2.2, rng)
    put(y, metal(rng, 1.2, 180, 4200, 30, 0.35), 0.85, 0.10)
    put(y, np.sin(TAU * 62 * times(0.3)) * decay(0.3, 0.07), 0.85, 0.5)
    return y


# (sound, takes, loudness in dB, bitrate quality)
SOUNDS = [
    (engine, 4, -19, 4), (tyres, 2, -17, 4), (horn, 4, -14, 4), (alarm, 3, -15.5, 4), (siren_police, 2, -13.5, 4), (siren_ambulance, 2, -13.5, 4), (door, 3, -20, 4),
    (crash, 4, -14, 4), (smash, 3, -11, 4), (gunshot, 3, -12, 5), (smg, 3, -14, 5), (shotgun, 2, -10.5, 5), (launcher, 1, -13, 4), (explosion, 3, -10, 4),
    (punch, 4, -18, 4), (knock, 3, -15, 4), (step, 5, -28, 4), (step_soft, 4, -29, 4), (step_snow, 5, -27, 4),
    (swim, 3, -20, 4), (splash, 2, -14.5, 4), (shark, 1, -23, 4), (bite, 1, -12, 4),
    (rain, 1, -14, 3), (wind, 1, -23, 3), (street, 1, -23, 3), (surf, 1, -21, 3), (crickets, 1, -21, 3), (gull, 3, -14, 4),
    (far_siren, 2, -13, 3), (far_horn, 3, -13, 3), (subway, 1, -20, 3), (thunder, 3, -15, 3),
    (phone, 1, -14, 4), (click, 1, -22, 4), (passed, 1, -13, 5), (failed, 1, -15, 5), (wasted, 1, -14, 5), (busted, 1, -14, 5),
]


def loudness(x):
    """The loudest tenth of a second, dB, weighed as the ear does (A)."""
    x = np.pad(x, (0, SR // 5))
    q = np.fft.rfftfreq(len(x), 1 / SR) ** 2
    a = 12194 ** 2 * q * q / ((q + 20.6 ** 2) * np.sqrt((q + 107.7 ** 2) * (q + 737.9 ** 2)) * (q + 12194 ** 2) + 1e-9) * 1.2589
    c = np.cumsum(np.r_[0, np.fft.irfft(np.fft.rfft(x) * a, len(x)) ** 2])
    w = SR // 10
    return 10 * np.log10(max((c[w:] - c[:-w]).max() / w, 1e-12))


def finish(x, db, loop):
    """At its loudness; peaks bent, not cut; a one-shot ends in silence."""
    x = x - x.mean()
    if not loop:
        loud = np.nonzero(np.abs(x) > np.abs(x).max() * 0.002)[0][-1] + 1
        x = x[:loud].copy()
        out = min(len(x) // 4, n(0.03))
        x[-out:] *= np.linspace(1, 0, out)
    for _ in range(4):  # bending takes a little off again
        x = x * 10 ** ((db - loudness(x)) / 20)
        x = np.where(np.abs(x) > 0.6, np.sign(x) * (0.6 + 0.25 * np.tanh((np.abs(x) - 0.6) / 0.25)), x)
    return x


def write(out, name, x, quality):
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2").tobytes()
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "s16le", "-ar", str(SR), "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", str(quality),
                    "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", str(out / f"{name}.ogg")], input=pcm, check=True)


LOOPS = {"engine", "tyres", "horn", "alarm", "siren_police", "siren_ambulance", "shark", "rain", "wind", "street", "surf", "crickets", "phone"}


def make(job):
    out, name, k, takes, db, quality = job
    if name.startswith("radio"):
        import radio
        x, loop = (radio.song if name == "radio" else radio.outside)(k), True
    else:
        x, loop = globals()[name](k, np.random.default_rng(zlib.crc32(f"{name}{k}".encode()))), name in LOOPS
    write(out, f"{name}_{k + 1}" if takes > 1 else name, finish(x, db, loop), quality)


if __name__ == "__main__":
    args = sys.argv[1:]
    only = args[args.index("--only") + 1].split(",") if "--only" in args else None
    rest = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or args[i - 1] != "--only")]
    out = Path(rest[0]) if rest else Path(__file__).parent.parent / "assets/sounds"
    out.mkdir(parents=True, exist_ok=True)
    table = [(fn.__name__, takes, db, q) for fn, takes, db, q in SOUNDS] + [("radio", 4, -17, 4), ("radio_out", 4, -25, 3)]
    jobs = [(out, name, k, takes, db, q) for name, takes, db, q in table if only is None or name in only for k in range(takes)]
    with ProcessPoolExecutor(6) as pool:
        list(pool.map(make, jobs))
    print(f"{len(jobs)} sounds in {out}")
