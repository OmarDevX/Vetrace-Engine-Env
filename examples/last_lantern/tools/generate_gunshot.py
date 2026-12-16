"""Write assets/audio/gunshot.wav: an original procedural gunshot cue.

Sharp noise crack, a falling low thump and a low-passed room tail.
22.05 kHz mono 16-bit, matching the other Last Lantern cues.
"""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 22050


def main() -> None:
    rnd = random.Random(1408)
    samples, lp, lp2 = [], 0.0, 0.0
    for i in range(int(RATE * 0.9)):
        t = i / RATE
        noise = rnd.uniform(-1, 1)
        crack = noise * math.exp(-t * 90)
        thump = math.sin(2 * math.pi * (95 - 40 * t) * t) * math.exp(-t * 18) * 0.9
        lp += 0.18 * (noise - lp)
        lp2 += 0.05 * (lp - lp2)
        tail = lp2 * math.exp(-t * 5.5) * 5.0
        attack = min(1.0, t / 0.0015)
        samples.append(max(-1, min(1, attack * (crack * 0.85 + thump + tail) * 0.8)))
    peak = max(abs(v) for v in samples)
    out = Path(__file__).resolve().parent.parent / "assets" / "audio" / "gunshot.wav"
    with wave.open(str(out), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(v / peak * 0.92 * 32767)) for v in samples))


if __name__ == "__main__":
    main()
