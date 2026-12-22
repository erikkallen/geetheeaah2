"""Generate the game's sounds into assets/sounds/*.ogg: simple synthesis (square waves, sweeps,
noise bursts) for the retro look. Mono, 22050 Hz, encoded with ffmpeg (libvorbis).

Loops (engine, tyres, horn, alarm, sirens, phone) are cut to whole periods so they repeat without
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


SOUNDS = [engine, tyres, horn, alarm, siren_police, siren_ambulance, phone, crash, explosion, gunshot, punch, step, knock, door, click, passed, failed, wasted, busted]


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
