#!/usr/bin/env python3
"""Synthesize original, deterministic Last Lantern cues as mono PCM WAV."""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 22050
DEST = Path(__file__).resolve().parents[1] / "assets/audio"
TAU = 2 * math.pi

# Each layer is (start, duration, starting/ending Hz, amplitude, overtone).
CUES = {
    "dusk": (0.86, [(0, .58, 145, 132, .27, .23), (.14, .68, 98, 91, .25, .16)], .018),
    "emp_on": (.59, [(0, .47, 420, 72, .40, .39), (.06, .39, 185, 80, .24, .3)], .12),
    "emp_off": (.42, [(0, .34, 110, 295, .17, .20), (.11, .29, 275, 333, .24, .10)], .018),
    "strike": (.24, [(0, .22, 125, 62, .4, .1), (.02, .13, 380, 190, .11, .25)], .17),
    "shield": (.50, [(0, .29, 320, 485, .24, .42), (.075, .41, 510, 535, .23, .22)], .025),
    "dawn": (.84, [(0, .54, 261, 261, .22, .1), (.17, .57, 329, 329, .22, .08),
                   (.32, .49, 392, 395, .18, .08)], 0),
    "vote": (.20, [(0, .105, 490, 410, .20, .24), (.065, .12, 390, 320, .18, .12)], .035),
    "step": (.14, [(0, .12, 103, 59, .15, .1)], .11),
}


def render(name, length, layers, texture):
    rng = random.Random(name)
    noise = 0.0
    out = bytearray()
    for i in range(round(length * RATE)):
        t = i / RATE
        value = 0.0
        for start, duration, f0, f1, amplitude, over in layers:
            x = t - start
            if 0 <= x < duration:
                env = min(x / .011, 1) * (1 - x / duration) ** 1.8
                a = TAU * (f0 * x + (f1 - f0) * x*x / (duration * 2))
                value += amplitude * env * (math.sin(a) + over * math.sin(2.018*a))
        noise = .58 * noise + .42 * rng.uniform(-1, 1)
        value += texture * noise * min(1, t/.006) * max(0, 1 - t/length) ** 4
        value *= min(1, (length-t)/.012)
        out.extend(struct.pack("<h", round(32767 * max(-.95, min(.95, value)))))
    return out


if __name__ == "__main__":
    DEST.mkdir(parents=True, exist_ok=True)
    for name, args in CUES.items():
        with wave.open(str(DEST / (name + ".wav")), "wb") as fp:
            fp.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
            fp.writeframes(render(name, *args))
