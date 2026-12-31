#!/usr/bin/env python3
"""«За перевалом» — оригинальная фоновая петля для Frostline 09."""
from math import exp, sin, tau
from pathlib import Path
import struct
import wave

RATE = 11025
LENGTH = 24 * RATE
OUTPUT = Path(__file__).resolve().parents[1] / "assets" / "sfx" / "pass.wav"


def compose():
    track = [0.0] * LENGTH

    def voice(start, midi, duration, gain, bell=False):
        # Конец фразы переходит в начало цикла вместе с затуханием и эхом.
        offset = round(start * RATE)
        angular = tau * 440 * 2 ** ((midi - 69) / 12)
        for i in range(round(duration * RATE)):
            t = i / RATE
            phase = angular * t
            if bell:
                env = (1 - exp(-38 * t)) * exp(-1.3 * t) * (1 - t / duration)
                tone = sin(phase) + 0.27 * sin(phase * 2.013) + 0.12 * sin(phase * 3.89)
            else:
                env = sin(tau * 0.5 * t / duration) ** 2
                tone = sin(phase + 0.42 * sin(2.8 * t)) + 0.5 * sin(1.002 * phase)
                tone += 0.19 * sin(phase * 2) + 0.07 * sin(phase * 3)
            track[(offset + i) % LENGTH] += tone * gain * env

    # Медленно сменяющиеся созвучия и неровный ритм далёких колокольцев.
    for i, chord in enumerate([(40, 47, 54), (38, 45, 52), (42, 49, 57), (33, 47, 52)]):
        for part, note in enumerate(chord):
            voice(i * 6 - 2 + part * 0.34, note, 10.5, (0.47, 0.28, 0.19)[part])
    for start, note, gain in [(0.8, 71, 0.28), (2.6, 66, 0.32), (3.1, 67, 0.17),
                              (6.4, 64, 0.38), (10.7, 57, 0.27), (12.2, 61, 0.43),
                              (15.6, 69, 0.28), (16.2, 66, 0.23), (21.9, 59, 0.37)]:
        voice(start, note, 4, gain, bell=True)
        voice(start + 0.72, note, 4, gain * 0.19, bell=True)

    # Начинаем вблизи нуля, чтобы и первый запуск был мягким.
    cut = min(range(RATE), key=lambda i: abs(track[i]) + abs(track[i - 1]))
    peak = max(map(abs, track))
    return [round(0.42 * 32767 * sample / peak) for sample in track[cut:] + track[:cut]]


if __name__ == "__main__":
    samples = compose()
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(OUTPUT), "wb") as wav:
        wav.setparams((1, 2, RATE, LENGTH, "NONE", ""))
        wav.writeframes(struct.pack(f"<{LENGTH}h", *samples))
