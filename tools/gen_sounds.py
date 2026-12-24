"""Generate the game's sounds into assets/sounds/*.ogg: simple synthesis (square waves, sweeps,
noise bursts) for the retro look. Mono, 22050 Hz, encoded with ffmpeg (libvorbis).

Loops (engine, tyres, horn, alarm, sirens, phone, rain, wind, street, shark, radio) are cut to whole periods so they repeat without
a click; the engine is pitched up by the game (playback speed), so it is one low note.
Each sound uses its own random.Random(seed): changing one never changes another.
Usage: python3 tools/gen_sounds.py [out_dir]
"""
import math, random, struct, subprocess, sys, tempfile, wave
from pathlib import Path

RATE = 22050
OUT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).parent.parent / "assets/sounds")


def n(secs):
    return int(secs * RATE)


def square(phase):
    return 1.0 if phase % 1.0 < 0.5 else -1.0


def tone(freqs, secs, wave_fn=square, whole=False):
    """A tone following `freqs(t)` (Hz). `whole`: frequency scaled so the phase ends on a whole
    cycle (for loops)."""
    count = n(secs)
    phases, p = [], 0.0
    for i in range(count):
        phases.append(p)
        p += freqs(i / RATE) / RATE
    k = round(p) / p if whole and p > 0 else 1.0
    return [wave_fn(ph * k) for ph in phases]


def noise(secs, rng, smooth=0.0):
    """White noise; `smooth` 0..1 low-passes it (one pole)."""
    out, y = [], 0.0
    for _ in range(n(secs)):
        y = smooth * y + (1 - smooth) * rng.uniform(-1, 1)
        out.append(y)
    return out


def env(samples, attack=0.005, decay=None):
    """Short fade-in, and an exponential decay with time constant `decay` (seconds) if given."""
    out = []
    for i, s in enumerate(samples):
        t = i / RATE
        a = min(1.0, t / attack) if attack else 1.0
        d = math.exp(-t / decay) if decay else 1.0
        out.append(s * a * d)
    return out


def mix(*tracks):
    length = max(len(t) for t in tracks)
    return [sum(t[i] for t in tracks if i < len(t)) for i in range(length)]


def gain(samples, g):
    return [s * g for s in samples]


def cat(*tracks):
    return [s for t in tracks for s in t]


def silence(secs):
    return [0.0] * n(secs)


def notes(seq, wave_fn=square):
    """(Hz, seconds) one after another, each with a short decay."""
    return cat(*[env(tone(lambda t, f=f: f, d, wave_fn), decay=d * 0.7) if f else silence(d) for f, d in seq])


def sine(phase):
    return math.sin(2 * math.pi * phase)


def triangle(phase):
    x = phase % 1.0
    return 4 * x - 1 if x < 0.5 else 3 - 4 * x


def engine():
    # 55 Hz rumble: square plus a fifth, a little noise; exactly 27 periods of 400 samples
    period = 400
    rng = random.Random(101)
    s = [0.6 * square(i / period) + 0.3 * square(i * 1.5 / period) + 0.15 * rng.uniform(-1, 1) for i in range(period * 27)]
    return gain(s, 0.5)


def tyres():
    rng = random.Random(102)
    hiss = noise(0.6, rng, 0.3)
    squeal = tone(lambda t: 1100 + 60 * math.sin(2 * math.pi * 5 * t), 0.6, triangle, whole=True)
    return gain(mix(gain(hiss, 0.5), gain(squeal, 0.35)), 0.6)


def horn():
    a = tone(lambda t: 400, 0.5, whole=True)
    b = tone(lambda t: 500, 0.5, whole=True)
    return gain(mix(a, b), 0.25)


def alarm():
    # whoop-whoop: 0.25 s up at 1300 Hz, 0.25 s at 900 Hz
    return gain(tone(lambda t: 1300 if t % 0.5 < 0.25 else 900, 1.0, whole=True), 0.3)


def siren_police():
    # a wail: up and down over 2 s
    return gain(tone(lambda t: 750 + 450 * math.sin(math.pi * t) ** 2, 2.0, triangle, whole=True), 0.5)


def siren_ambulance():
    # hi-lo
    return gain(tone(lambda t: 960 if t % 1.0 < 0.5 else 770, 1.0, triangle, whole=True), 0.5)


def phone():
    # a ring burst (440 + 480 Hz, warbling at 20 Hz), then quiet
    ring = tone(lambda t: 460 + 20 * square(20 * t), 0.8, whole=True)
    return cat(gain(ring, 0.3), silence(1.2))


def crash():
    rng = random.Random(103)
    bang = env(noise(0.5, rng, 0.5), decay=0.12)
    thump = env(tone(lambda t: 70 - 40 * t, 0.3, triangle), decay=0.08)
    return gain(mix(bang, gain(thump, 0.8)), 0.9)


def explosion():
    rng = random.Random(104)
    boom = env(noise(1.4, rng, 0.85), attack=0.01, decay=0.35)
    rumble = env(tone(lambda t: 50 - 20 * t, 1.4, triangle), decay=0.4)
    return gain(mix(gain(boom, 2.5), rumble), 0.8)


def gunshot():
    rng = random.Random(105)
    return gain(env(noise(0.2, rng, 0.2), attack=0.0, decay=0.03), 0.9)


def punch():
    rng = random.Random(106)
    thud = env(tone(lambda t: 140 - 300 * t, 0.12, triangle), decay=0.03)
    return gain(mix(thud, env(gain(noise(0.12, rng, 0.6), 0.6), decay=0.02)), 0.9)


def step():
    rng = random.Random(107)
    return gain(env(noise(0.05, rng, 0.7), attack=0.002, decay=0.012), 0.5)


def knock():
    # a metal clang: a few out-of-tune partials
    parts = [env(tone(lambda t, f=f: f, 0.4, sine), decay=0.1) for f in (523, 811, 1307)]
    return gain(mix(*parts), 0.3)


def door():
    rng = random.Random(108)
    clunk = env(tone(lambda t: 180, 0.12, square), decay=0.025)
    return gain(mix(gain(clunk, 0.5), env(noise(0.12, rng, 0.4), decay=0.02)), 0.6)


def click():
    return gain(env(tone(lambda t: 1500, 0.03), attack=0.0, decay=0.01), 0.3)


C, E, G = 523.25, 659.25, 783.99


def passed():
    return gain(notes([(C, 0.12), (E, 0.12), (G, 0.12), (C * 2, 0.5)]), 0.3)


def failed():
    return gain(notes([(G / 2, 0.2), (E / 2, 0.2), (C / 2, 0.2), (C / 2 * 0.94, 0.6)]), 0.3)


def wasted():
    # a slow fall
    return gain(env(tone(lambda t: 300 * 0.5 ** t, 1.6), decay=0.9), 0.3)


def busted():
    # "bwah bwah", then a siren blip
    low = notes([(220, 0.3), (0, 0.05), (165, 0.5)])
    blip = gain(tone(lambda t: 900 + 600 * t * 4, 0.25, triangle), 0.6)
    return gain(cat(low, silence(0.1), blip), 0.3)


def smooth(samples, k):
    """One-pole low-pass: k 0 (nothing) .. 1 (everything gone)."""
    out, y = [], 0.0
    for s in samples:
        y = k * y + (1 - k) * s
        out.append(y)
    return out


def rough(samples, k):
    """What `smooth` takes away: a high-pass."""
    return [s - l for s, l in zip(samples, smooth(samples, k))]


def looped(samples, fade):
    """A loop out of a sound that isn't periodic (noise): its last `fade` seconds blend into its start."""
    f = n(fade)
    size = len(samples) - f
    turn = [math.pi / 2 * i / f for i in range(f)]
    return [samples[i] * math.sin(turn[i]) + samples[size + i] * math.cos(turn[i]) for i in range(f)] + samples[f:size]


def swell(samples, volume):
    """Each sample times volume(t)."""
    return [s * volume(i / RATE) for i, s in enumerate(samples)]


def add(buf, samples, at):
    """Mixes `samples` into the loop `buf` from sample `at`, on past its end round to its start."""
    for i, s in enumerate(samples):
        buf[(at + i) % len(buf)] += s


def echo(samples, delay, level, times=3):
    """Between tall buildings: it comes back a few times, quieter."""
    return mix(samples, *[cat(silence(delay * k), gain(samples, level**k)) for k in range(1, times + 1)])


def rain():
    # the hiss of it all, and drops ticking close by
    rng = random.Random(109)
    hiss = looped(smooth(rough(noise(4.5, rng), 0.8), 0.35), 0.5)
    for _ in range(260):
        drop = env(tone(lambda t, f=rng.uniform(1200, 3200): f, 0.012, sine), attack=0.001, decay=0.003)
        add(hiss, gain(drop, rng.uniform(0.1, 0.4)), rng.randrange(len(hiss)))
    return gain(hiss, 0.7)


def wind():
    # dull noise with a howl in it that comes and goes (whole swells in 8 s)
    rng = random.Random(110)
    low = looped(smooth(smooth(noise(9.0, rng), 0.93), 0.9), 1.0)
    howl, y, v = [], 0.0, 0.0
    for i, s in enumerate(noise(9.0, rng)):  # a resonance around 400 Hz, wandering
        w = 2 * math.pi * (400 + 130 * math.sin(2 * math.pi * i / RATE / 4)) / RATE
        v += w * (0.05 * s - 0.06 * v - y)
        y += w * v
        howl.append(y)
    howl = looped(howl, 1.0)
    gust = lambda t: 0.6 + 0.3 * math.sin(2 * math.pi * t / 8) + 0.1 * math.sin(2 * math.pi * t * 3 / 8)
    return gain(swell(mix(gain(low, 4.0), gain(howl, 2.2)), gust), 0.45)


def street():
    # far traffic: a dull roar that swells as things go by, a little hiss of tyres, engines humming
    rng = random.Random(111)
    roar = looped(smooth(smooth(noise(13.0, rng), 0.96), 0.9), 1.0)
    tyres = looped(smooth(rough(noise(13.0, rng), 0.9), 0.75), 1.0)
    by = lambda t: 0.6 + 0.25 * math.sin(2 * math.pi * t / 6) + 0.15 * math.sin(2 * math.pi * t * 5 / 12 + 1)
    hum = mix(*[gain(tone(lambda t, f=f: f, 12.0, triangle, whole=True), 0.05) for f in (62, 83.5, 111)])
    other = lambda t: 0.5 + 0.5 * math.sin(2 * math.pi * t / 4 + 2)
    return gain(mix(swell(gain(roar, 6.0), by), swell(gain(tyres, 0.35), other), swell(hum, by)), 0.5)


def far_siren():
    # blocks away: dull, coming and going, echoing off the walls
    wail = tone(lambda t: 620 + 380 * math.sin(math.pi * t / 2.2) ** 2, 5.0, triangle)
    wail = swell(wail, lambda t: math.sin(math.pi * t / 5.0) ** 2)
    return gain(echo(smooth(wail, 0.75), 0.23, 0.45), 0.6)


def far_horn():
    honk = lambda secs: env(tone(lambda t: 370, secs, square), attack=0.02) + silence(0.09)
    low = lambda secs: env(tone(lambda t: 466, secs, square), attack=0.02) + silence(0.09)
    pair = lambda secs: swell(mix(honk(secs), low(secs)), lambda t: min(1.0, max(0.0, secs - t) / 0.03))
    return gain(echo(smooth(smooth(cat(pair(0.16), pair(0.55)), 0.7), 0.6), 0.19, 0.4), 0.3)


def subway():
    # under the street: a rumble that swells, wheels over the rail joints in twos, a faint squeal
    rng = random.Random(112)
    secs = 7.0
    rumble = gain(smooth(smooth(noise(secs, rng), 0.95), 0.93), 9.0)
    clacks = silence(secs)
    t = 0.5
    while t < secs - 0.6:
        for off in (0.0, 0.13):
            hit = mix(env(tone(lambda t: 95 - 200 * t, 0.12, triangle), decay=0.04), env(gain(noise(0.05, rng, 0.8), 1.2), decay=0.015))
            add(clacks, gain(hit, 0.6), n(t + off))
        t += 0.62
    squeal = gain(tone(lambda t: 1750 + 40 * math.sin(2 * math.pi * 3 * t), secs, sine), 0.03)
    return gain(swell(mix(rumble, clacks, squeal), lambda t: math.sin(math.pi * t / secs) ** 1.5), 0.75)


def thunder():
    # a crack, then it rolls away in lumps
    rng = random.Random(113)
    secs = 5.0
    roll = smooth(smooth(noise(secs, rng), 0.93), 0.9)
    lumps = [(0.12, 1.0, 0.25), (0.7, 0.7, 0.35), (1.35, 0.8, 0.4), (2.3, 0.45, 0.6), (3.2, 0.25, 0.7)]
    loud = lambda t: sum(a * math.exp(-(((t - at) / w) ** 2)) for at, a, w in lumps) * min(1.0, (secs - t) / 0.5)
    crack = env(noise(0.35, rng, 0.35), attack=0.002, decay=0.07)
    return gain(mix(swell(gain(roll, 11.0), loud), gain(crack, 0.5)), 0.9)


def swim():
    # an arm through the water: a soft swish, a few bubbles
    rng = random.Random(114)
    swish = swell(smooth(rough(noise(0.42, rng), 0.93), 0.6), lambda t: math.sin(math.pi * t / 0.42) ** 2)
    drops = silence(0.42)
    for at in (0.16, 0.23, 0.31):
        add(drops, gain(env(tone(lambda t, f=rng.uniform(420, 700): f + 1800 * t, 0.05, sine), decay=0.015), 0.25), n(at))
    return gain(mix(gain(swish, 1.3), drops), 0.6)


def splash():
    # something heavy falls in: a thump, the water thrown up, drops coming down again
    rng = random.Random(115)
    thump = env(tone(lambda t: 120 - 160 * t, 0.25, triangle), decay=0.06)
    spray = env(smooth(rough(noise(1.1, rng), 0.95), 0.45), attack=0.02, decay=0.22)
    drops = silence(1.1)
    for _ in range(26):
        blip = env(tone(lambda t, f=rng.uniform(500, 1300): f + 2500 * t, 0.04, sine), decay=0.01)
        add(drops, gain(blip, 0.15), n(rng.uniform(0.25, 1.0)))
    return gain(swell(mix(gain(thump, 0.8), gain(spray, 1.6), drops), lambda t: min(1.0, (1.1 - t) / 0.1)), 0.4)


def shark():
    # something big under you: a heartbeat, low, with a growl of water under it (loops; faster as it nears)
    rng = random.Random(116)
    beat = silence(1.4)
    for at, loud in ((0.05, 1.0), (0.36, 0.7)):
        add(beat, gain(env(tone(lambda t: 88 - 60 * t, 0.3, triangle), attack=0.01, decay=0.08), loud), n(at))
    growl = looped(smooth(smooth(noise(1.7, rng), 0.95), 0.9), 0.3)
    return gain(mix(beat, gain(growl, 3.0)), 0.8)


def bite():
    # water rushing up, then (0.7 s in: water.rs CLOSES) the jaws snap shut
    rng = random.Random(117)
    rush = swell(smooth(rough(noise(0.7, rng), 0.95), 0.5), lambda t: (t / 0.7) ** 2)
    snap = mix(env(noise(0.3, rng, 0.3), attack=0.001, decay=0.04), env(tone(lambda t: 160 - 250 * t, 0.3, square), decay=0.05))
    return gain(cat(gain(rush, 1.2), gain(snap, 0.8), silence(0.05)), 0.62)


def radio():
    """Sixteen bars of electro, as on a New York car radio in 1983: drum machine, synth bass, a
    few chords and a lead in the second half. 108 beats a minute is 12,250 samples a beat. Our own tune."""
    beat = 12250
    buf = [0.0] * (beat * 4 * 16)
    rng = random.Random(118)
    at = lambda bar, step: bar * 4 * beat + step * beat // 4
    kick = env(tone(lambda t: 48 + 130 * math.exp(-t * 35), 0.28, sine), attack=0.001, decay=0.11)
    snare = mix(env(noise(0.2, rng, 0.2), attack=0.001, decay=0.055), gain(env(tone(lambda t: 190, 0.12, triangle), decay=0.03), 0.6))
    hat = env(rough(noise(0.05, rng), 0.5), attack=0.0, decay=0.012)
    open_hat = env(rough(noise(0.2, rng), 0.5), attack=0.0, decay=0.07)
    bell = env(mix(tone(lambda t: 562, 0.2), tone(lambda t: 845, 0.2)), attack=0.001, decay=0.045)
    pitch = lambda semis: 55.0 * 2 ** (semis / 12)  # from the low A
    fade = lambda s: swell(s, lambda t: min(1.0, max(0.0, len(s) / RATE - t) / 0.01))

    def bass(semis, steps):
        secs = steps * beat / 4 / RATE * 0.92
        saw = lambda p: 2 * (p % 1.0) - 1
        raw = mix(gain(tone(lambda t: pitch(semis), secs, saw), 0.7), gain(tone(lambda t: pitch(semis) * 1.006, secs, square), 0.4))
        dull, y = [], 0.0
        for i, s in enumerate(raw):  # the filter closes on every note
            y += (0.05 + 0.3 * math.exp(-i / RATE / 0.07)) * (s - y)
            dull.append(y)
        return fade(env(dull, attack=0.003, decay=0.35))

    def chord(notes_, secs):
        parts = [tone(lambda t, f=pitch(s) * k: f, secs, triangle) for s in notes_ for k in (0.997, 1.004)]
        return fade(env(mix(*parts), attack=0.01, decay=0.3))

    def lead(semis, steps):
        secs = steps * beat / 4 / RATE * 0.95
        return fade(env(smooth(tone(lambda t: pitch(semis) * (1 + 0.006 * math.sin(2 * math.pi * 5.5 * t)), secs), 0.45), attack=0.008, decay=0.5))

    # root and chord of each bar (semitones above A), twice through
    roots = [0, 0, 3, 5, 0, 0, 8, 7]
    chords = [(24, 27, 31), (24, 27, 34), (27, 31, 34), (26, 29, 33), (24, 27, 31), (24, 29, 32), (24, 27, 32), (23, 26, 31)]
    line = [(0, 0, 3), (3, 12, 1), (4, 0, 2), (7, 10, 1), (8, 0, 2), (10, 12, 2), (13, 7, 1), (14, 10, 2)]  # step, above the root, length
    tune = {8: [(0, 36, 3), (3, 39, 3), (6, 43, 4), (12, 41, 4)], 9: [(0, 39, 6), (8, 36, 2), (10, 34, 6)], 10: [(0, 39, 3), (3, 43, 3), (6, 46, 6)], 11: [(0, 45, 4), (4, 41, 4), (8, 38, 8)],
            12: [(0, 36, 3), (3, 39, 3), (6, 43, 4), (12, 48, 4)], 13: [(0, 46, 6), (8, 43, 2), (10, 41, 6)], 14: [(0, 44, 4), (4, 43, 4), (8, 39, 6)], 15: [(0, 38, 4), (4, 35, 4), (8, 31, 6)]}
    for bar in range(16):
        for s in (0, 3, 8, 10) if bar % 2 == 0 else (0, 6, 8, 11):
            add(buf, gain(kick, 0.85), at(bar, s))
        for s in (4, 12) + ((15,) if bar % 4 == 3 else ()):
            add(buf, gain(snare, 0.5), at(bar, s))
        for s in range(16):
            add(buf, gain(open_hat if s % 8 == 6 else hat, 0.22 if s % 2 == 0 else 0.13), at(bar, s))
        if bar % 4 >= 2 or bar >= 8:
            for s in (2, 5, 9, 13):
                add(buf, gain(bell, 0.07), at(bar, s))
        for s, up, steps in line:
            add(buf, gain(bass(roots[bar % 8] + up, steps), 0.75), at(bar, s))
        for s in (2, 7, 10):
            add(buf, gain(chord(chords[bar % 8], 0.3), 0.055), at(bar, s))
        for s, semis, steps in tune.get(bar, []):
            add(buf, gain(lead(semis, steps), 0.2), at(bar, s))
    return gain(buf, 0.45)


SOUNDS = [engine, tyres, horn, alarm, siren_police, siren_ambulance, phone, crash, explosion, gunshot, punch, step, knock, door, click, passed, failed, wasted, busted,
          rain, wind, street, far_siren, far_horn, subway, thunder, swim, splash, shark, bite, radio]


def write(name, samples):
    peak = max(1e-9, max(abs(s) for s in samples))
    scale = min(1.0, 0.95 / peak)
    with tempfile.NamedTemporaryFile(suffix=".wav") as tmp:
        with wave.open(tmp.name, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(b"".join(struct.pack("<h", int(max(-1.0, min(1.0, s * scale)) * 32767)) for s in samples))
        out = OUT / f"{name}.ogg"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", tmp.name, "-c:a", "libvorbis", "-q:a", "1", "-map_metadata", "-1", "-fflags", "+bitexact", str(out)], check=True)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for fn in SOUNDS:
        write(fn.__name__, fn())
    print(f"{len(SOUNDS)} sounds in {OUT}")
