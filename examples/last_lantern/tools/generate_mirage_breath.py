#!/usr/bin/env python3
"""Render the original Last Lantern Mirage inhale/exhale (no recorded assets)."""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 22050
LENGTH = 1.34
DEST = Path(__file__).resolve().parents[1] / "assets/audio/mirage_breath.wav"


def swell(t, start, duration):
    x = (t - start) / duration
    return math.sin(math.pi * x) ** 1.45 if 0 < x < 1 else 0


def synthesize():
    rng = random.Random(872406)
    broad = body = rolloff = drift = 0.0
    output = bytearray()
    for i in range(round(LENGTH * RATE)):
        t = i / RATE
        # Two different bands of shaped air, not a played note or voice sample.
        noise = rng.uniform(-1, 1)
        broad += .34 * (noise - broad)
        body += .13 * (broad - body)
        rolloff += .022 * (body - rolloff)
        drift += .008 * (noise - drift)
        air = broad - body
        chest = body - rolloff
        inhale = swell(t, .025, .53)
        exhale = swell(t, .64, .66)
        flutter = .87 + .09 * math.sin(2 * math.pi * (16 * t + 3 * t * t)) + .24 * drift
        sample = flutter * (inhale * (.18 * air + .30 * chest)
                            + exhale * (.10 * air + .42 * chest))
        output.extend(struct.pack("<h", round(32767 * sample)))
    return output


if __name__ == "__main__":
    with wave.open(str(DEST), "wb") as output:
        output.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        output.writeframes(synthesize())
