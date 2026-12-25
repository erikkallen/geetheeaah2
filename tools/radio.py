"""The songs on the car radio, for gen_sounds.py: 16 bars each, played by a small band of synths.
The first two are the first city's (a synth pop song, a latin one), the others New York's (electro, funk).
Notes are MIDI numbers; times are in sixteenths."""
import numpy as np
from gen_sounds import SR, TAU, band, bell, brass, decay, glide, hard, n, noise, note, peak_at, put, ring, room, saw, square, times


def kick(rng, low=46, long=0.16):
    t = times(0.5)
    return np.sin(TAU * glide(120 * np.exp(-t / 0.022) + low)) * decay(0.5, long, 0.001) + 0.12 * band(noise(0.5, rng), 1500, 8000) * decay(0.5, 0.004)


def snare(rng, long=0.09):
    t = times(0.4)
    body = np.sin(TAU * glide(110 * np.exp(-t / 0.02) + 175)) * decay(0.4, 0.05)
    return 0.7 * body + band(noise(0.4, rng), 900, 9000) * decay(0.4, long) * 0.55


def clap(rng):
    y = np.zeros(n(0.4))
    for at in (0, 0.011, 0.023):
        put(y, noise(0.02, rng) * decay(0.02, 0.005), at)
    put(y, noise(0.3, rng) * decay(0.3, 0.06), 0.03, 0.7)
    return peak_at(np.pad(y, n(0.05)), [(1150, 1), (2300, .5)], 0.35)[n(0.05):]


def hat(rng, long=0.02):
    return band(noise(0.3, rng), 7000, 16000, 3) * decay(0.3, long)


def conga(f, rng):
    t = times(0.35)
    return np.sin(TAU * glide(f * (1 + 0.25 * np.exp(-t / 0.012)))) * decay(0.35, 0.075) + 0.15 * band(noise(0.35, rng), 800, 5000) * decay(0.35, 0.005)


def cowbell(rng):
    t = times(0.3)
    return band(square(560 * t) + square(845 * t), 500, 4000) * decay(0.3, 0.06) * 0.5


def bass(m, secs, kind):
    t = times(secs + 0.05)
    p = glide(np.full(len(t), note(m)))
    x = saw(p) + 0.6 * square(p) if kind != "round" else square(p, 0.5) * 0.6 + 1.2 * np.sin(TAU * p)
    dull, sharp = band(x, 30, 350), band(x, 30, 2600 if kind == "slap" else 1500)
    y = dull + (sharp - dull) * np.exp(-t / (0.035 if kind == "slap" else 0.09))
    if kind == "slap":
        y += 0.5 * peak_at(x, [(1900, 1)], 0.3) * np.exp(-t / 0.02)
    return y * np.minimum(1, t / 0.003) * np.clip((secs + 0.05 - t) / 0.05, 0, 1)


def pad(ms, secs):
    t = times(secs + 0.3)
    x = sum(saw(glide(note(m) * d * (1 + 0.002 * np.sin(TAU * 0.7 * t + m)))) for m in ms for d in (0.993, 1.006))
    return band(x, 180, 1700) * np.minimum(1, t / 0.12) * np.clip((secs + 0.3 - t) / 0.3, 0, 1) / len(ms)


def lead(m, secs, rng):
    t = times(secs + 0.12)
    f = note(m) * (1 + 0.006 * np.clip((t - 0.15) * 6, 0, 1) * np.sin(TAU * 5.6 * t)) * (1 - 0.05 * np.exp(-t / 0.015))
    x = square(glide(f), 0.32) + 0.7 * saw(glide(f * 1.004))
    return band(x, 250, 3600) * np.minimum(1, t / 0.008) * np.where(t < secs, 0.75 + 0.25 * np.exp(-t / 0.2), 0.75 * np.exp(-(t - secs) / 0.03))


def piano(m, secs):
    t = times(0.9)
    y = sum(np.sin(TAU * note(m) * h * (1 + 0.0004 * h * h) * t) * np.exp(-t * (2.2 + 1.6 * h)) / h ** 1.1 for h in range(1, 8))
    return y * np.minimum(1, t / 0.002) * np.where(t < secs, 1, np.exp(-(t - secs) / 0.05))


def clav(m, secs):
    t = times(0.4)
    return band(square(glide(np.full(len(t), note(m))), 0.18), 300, 4200) * np.exp(-t / 0.11) * np.where(t < secs, 1, np.exp(-(t - secs) / 0.01))


# chords by bar (4, played over and over): bass note, the notes on top
SONGS = [
    dict(bpm=104, chords=[(33, (57, 60, 64, 67)), (29, (57, 60, 65, 69)), (36, (55, 60, 64, 67)), (31, (55, 59, 62, 67))],
         tune=[(0, 76, 3), (3, 74, 3), (6, 72, 4), (12, 74, 2), (14, 76, 2), (16, 77, 6), (24, 76, 2), (26, 74, 2), (28, 72, 4), (32, 79, 6), (40, 76, 6), (48, 74, 3), (51, 76, 3), (54, 74, 2), (56, 71, 8)]),
    dict(bpm=116, chords=[(38, (57, 60, 65, 69)), (31, (55, 59, 65, 69)), (36, (55, 59, 64, 67)), (33, (57, 61, 64, 67))],
         tune=[(0, 77, 2), (3, 76, 1), (4, 74, 4), (10, 72, 2), (12, 74, 3), (16, 71, 6), (24, 74, 2), (26, 77, 4), (32, 76, 3), (35, 79, 3), (38, 76, 6), (48, 73, 4), (52, 76, 2), (54, 79, 2), (56, 81, 6)]),
    dict(bpm=112, chords=[(33, (57, 60, 64)), (33, (57, 60, 64)), (29, (57, 60, 65)), (28, (56, 59, 64))],
         tune=[(0, 69, 2), (4, 69, 1), (6, 72, 2), (10, 71, 2), (12, 67, 4), (18, 69, 2), (22, 76, 4), (28, 74, 2), (30, 72, 2), (32, 72, 2), (36, 72, 1), (38, 76, 2), (42, 74, 2), (44, 72, 4), (50, 71, 3), (54, 68, 3), (58, 71, 6)]),
    dict(bpm=106, chords=[(40, (59, 62, 66, 67)), (33, (57, 61, 64, 67)), (38, (57, 61, 62, 66)), (35, (57, 59, 62, 66))],
         tune=[(2, 74, 2), (4, 76, 3), (8, 79, 1), (10, 78, 2), (12, 76, 3), (18, 73, 2), (20, 76, 6), (34, 74, 2), (36, 78, 3), (40, 81, 2), (42, 78, 2), (44, 74, 4), (50, 74, 2), (52, 73, 2), (54, 71, 8)]),
]


def outside(k):
    """The same song, as you hear it standing beside the car: the bass and a body panel buzzing along, hardly any tune."""
    y = song(k)
    return band(y, 40, 220) + 0.3 * band(y, 220, 800) + 0.25 * peak_at(y, [(115, 1)], 0.2)


def song(k):
    s = SONGS[k]
    rng = np.random.default_rng(1980 + k)
    step = 15.0 / s["bpm"]
    drums, low, mid, top = (np.zeros(n(256 * step)) for _ in range(4))
    cache = {}

    def play(buf, key, make, at, level):
        if key not in cache:
            cache[key] = make()
        # a hand is never quite on time
        put(buf, cache[key], at * step + abs(rng.normal(0, 0.002)), level * rng.uniform(0.9, 1.05), wrap=True)

    for bar in range(16):
        b0, (root, chord) = bar * 16, s["chords"][bar % 4]
        full, last = bar >= 4, bar % 8 == 7
        hits = [
            dict(k=(0, 8) if bar % 2 == 0 else (0, 6, 8), s=(4, 12), h=range(0, 16, 2), o=(14,)),
            dict(k=(0, 3, 8, 11), s=(4, 12), h=range(16), o=()),
            dict(k=(0, 3, 6, 10) if bar % 2 == 0 else (0, 7, 10), s=(4, 12), h=range(16), o=(6, 14)),
            dict(k=(0, 7, 10) if bar % 2 == 0 else (0, 2, 10), s=(4, 12), h=range(16), o=(2, 10)),
        ][k]
        for i in hits["k"]:
            play(drums, "k", lambda: kick(rng, *((40, 0.32) if k == 2 else (46, 0.14))), b0 + i, 1.0)
        for i in hits["s"] + ((13, 14, 15) if last else ()):
            if k in (2, 3) and i in (4, 12):
                play(drums, "c", lambda: clap(rng), b0 + i, 0.9)
            play(drums, "s", lambda: room(snare(rng, 0.11 if k == 0 else 0.07), 0.5 if k == 0 else 0.2, rng, 0.5 if k == 0 else 0.2, 400, 7000), b0 + i, 0.6)
        for i in hits["h"]:
            play(drums, "h", lambda: hat(rng), b0 + i, 0.34 if i % 4 == 0 else 0.2 if i % 2 == 0 else 0.13)
        for i in hits["o"]:
            play(drums, "o", lambda: hat(rng, 0.09), b0 + i, 0.22)
        if k == 1:
            for i, f in ((2, 290), (6, 215), (7, 215), (10, 290), (14, 215), (15, 290)):
                play(drums, f"conga{f}", lambda: conga(f, rng), b0 + i, 0.4)
            for i in ((0, 6, 12) if bar % 2 == 0 else (4, 8)):
                play(drums, "b", lambda: cowbell(rng), b0 + i, 0.22)
        if k == 2 and full:
            for i in (3, 9, 11):
                play(drums, "b", lambda: cowbell(rng), b0 + i, 0.16)
        # the bass: (step, above the root, how long)
        line = [
            [(i, 12 if i % 4 == 2 else 0, 1.6) for i in range(0, 16, 2)],
            [(0, 0, 3), (3, 7, 3), (6, 12, 2), (8, 0, 3), (11, 7, 3), (14, 12, 2)],
            [(0, 0, 2), (3, 0, 1), (5, 12, 1), (6, 0, 2), (10, 10, 1), (11, 12, 1), (13, 7, 1), (14, 10, 1.6)],
            [(0, 0, 2), (3, 12, .8), (4, 0, 1), (6, 10, .8), (7, 12, 1), (10, 0, 1.5), (12, 3, 1), (13, 5, 1), (14, 7, 1.6)],
        ][k]
        for i, up, d in line:
            play(low, f"b{root + up}{d}", lambda: bass(root + up, d * step, ("saw", "round", "saw", "slap")[k]), b0 + i, 0.8)
        # what fills it
        if k in (0, 2):
            play(mid, f"p{bar % 4}", lambda: pad(chord, 16 * step), b0, 0.5 if k == 0 else 0.3)
        if k == 0 and full:
            for i in range(0, 16, 2):  # an arpeggio
                m = chord[(i // 2) % len(chord)] + 12
                play(mid, f"a{m}", lambda: bell(m, 0.6), b0 + i + 1, 0.13)
        if k == 1:
            for i in (0, 3, 4, 7, 10, 12, 15):
                for m in chord:
                    play(mid, f"m{m}", lambda: piano(m, 1.4 * step), b0 + i, 0.24)
        if k == 2:
            for i in (4, 7, 14):
                for m in chord:
                    play(mid, f"x{m}", lambda: brass(m, step, 0.8), b0 + i, 0.22)
        if k == 3:
            for i in (1, 3, 6, 9, 11, 14):
                for m in chord[1:]:
                    play(mid, f"c{m}", lambda: clav(m, 0.8 * step), b0 + i, 0.2)
            if bar % 4 == 3:
                for m in chord:
                    play(mid, f"y{m}", lambda: brass(m + 12, 2 * step, 1), b0 + 12, 0.2)
        # the tune comes in after four bars, rests in the third four
        if bar // 4 in (1, 3):
            for i, m, d in s["tune"]:
                if i // 16 == bar % 4:
                    m = m + (12 if bar >= 12 and k == 2 else 0)
                    play(top, f"l{m}{d}", lambda: piano(m, d * step) + 0.6 * piano(m + 12, d * step) if k == 1 else lead(m, d * step, rng), b0 + i % 16, 0.75 if k == 1 else 0.33)
        elif bar // 4 == 2 and bar % 2:
            for i, m in enumerate(chord):
                play(top, f"z{m}", lambda: bell(m + 24, 1.0), b0 + 8 + i * 2, 0.22)
    # an echo on the tune, three sixteenths later
    for i in (1, 2, 3):
        top += np.roll(top, n(3 * step)) * 0.28 / i
    y = drums * 0.9 + low * 0.55 + room(mid, 0.8, rng, 0.3, 200, 5000, wrap=True) + room(top, 1.2, rng, 0.25, 300, 5000, wrap=True)
    return band(hard(y, 2.0), 45, 11000)
