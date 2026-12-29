#!/usr/bin/env python3
"""Генератор процедурных звуковых эффектов FROSTLINE 09.

Пишет 6 лёгких WAV-файлов (16-bit PCM, моно, 22050 Hz) в assets/sfx/.
Только стандартная библиотека Python — без внешних зависимостей.

Запуск:  python scripts/gen_sfx.py
"""
import math
import os
import random
import struct
import wave

SR = 22050
OUT_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "sfx")
random.seed(1909)


def write_wav(name, samples):
    os.makedirs(OUT_DIR, exist_ok=True)
    path = os.path.join(OUT_DIR, name)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        frames = bytearray()
        for s in samples:
            v = max(-1.0, min(1.0, s))
            frames += struct.pack("<h", int(round(v * 32767.0)))
        w.writeframes(bytes(frames))
    print(f"[sfx] {name}: {len(samples) / SR:.2f} s, {len(samples) * 2} bytes")


def smooth(x):
    x = max(0.0, min(1.0, x))
    return x * x * (3.0 - 2.0 * x)


def lowpass(samples, cutoff_hz):
    a = math.exp(-2.0 * math.pi * cutoff_hz / SR)
    y = 0.0
    out = []
    for s in samples:
        y = (1.0 - a) * s + a * y
        out.append(y)
    return out


def highpass(samples, cutoff_hz):
    lp = lowpass(samples, cutoff_hz)
    return [s - l for s, l in zip(samples, lp)]


def normalize(samples, peak):
    m = max(1e-9, max(abs(s) for s in samples))
    k = peak / m
    return [s * k for s in samples]


def fade_edges(samples, fade_in=0.0, fade_out=0.0):
    n = len(samples)
    fi = int(fade_in * SR)
    fo = int(fade_out * SR)
    out = list(samples)
    for i in range(min(fi, n)):
        out[i] *= i / max(1, fi)
    for i in range(min(fo, n)):
        out[n - 1 - i] *= i / max(1, fo)
    return out


# ---------------------------------------------------------------------------
# wheels.wav — мягкий ритмичный стук колёс (один цикл «та-так» + тишина).
# Файл бесшовный: начинается и заканчивается тишиной. В игре цикл
# перезапускается с интервалом, зависящим от скорости состава.
# ---------------------------------------------------------------------------
def make_wheels():
    dur = 0.60
    n = int(dur * SR)
    out = [0.0] * n
    # Пара ударов колёсной пары: мягкий низкий «тук» + короткий «клац».
    for start, amp, pitch in ((0.0, 1.0, 1.0), (0.078, 0.72, 0.92)):
        s0 = int(start * SR)
        for i in range(int(0.21 * SR)):
            if s0 + i >= n:
                break
            t = i / SR
            # Низкий глухой удар.
            att = smooth(t / 0.004)
            thump = math.sin(2.0 * math.pi * (86.0 * pitch * t - 38.0 * t * t)) * math.exp(-t * 27.0)
            # Мягкий стук бандажа (отфильтрованный шум).
            nz = random.uniform(-1.0, 1.0)
            out[s0 + i] += amp * att * (0.62 * thump + 0.10 * nz * math.exp(-t * 55.0))
    # Слегка приглушаем верх и убираем щелчок на границах.
    out = lowpass(out, 1500.0)
    out = fade_edges(out, 0.002, 0.005)
    return normalize(out, 0.42)


# ---------------------------------------------------------------------------
# horn.wav — глубокий низкий гудок локомотива.
# ---------------------------------------------------------------------------
def make_horn():
    dur = 1.55
    n = int(dur * SR)
    out = []
    for i in range(n):
        t = i / SR
        # Плавная атака и длинный выдох.
        env = smooth(t / 0.09) * (1.0 - smooth((t - (dur - 0.42)) / 0.42))
        vib = 1.0 + 0.0035 * math.sin(2.0 * math.pi * 4.6 * t)
        tone = 0.0
        # Два регистра низкого гудка с лёгкой расстройкой.
        for freq, gain in ((65.41, 0.60), (98.0, 0.42), (130.81, 0.24), (196.0, 0.09)):
            ph = 2.0 * math.pi * freq * vib * t
            tone += gain * (math.sin(ph) + 0.16 * math.sin(2.0 * ph) + 0.05 * math.sin(3.0 * ph))
        # Мягкая «шероховатость» воздуха.
        tone += 0.02 * random.uniform(-1.0, 1.0)
        out.append(env * tone)
    out = lowpass(out, 720.0)
    out = fade_edges(out, 0.01, 0.02)
    return normalize(out, 0.62)


# ---------------------------------------------------------------------------
# steam.wav — шипение сброса пара с лёгким треском метели.
# ---------------------------------------------------------------------------
def make_steam():
    dur = 1.65
    n = int(dur * SR)
    white = [random.uniform(-1.0, 1.0) for _ in range(n)]
    hp = highpass(white, 1100.0)
    mid = lowpass(hp, 5200.0)
    # Низкий ветер метели.
    wind = lowpass([random.uniform(-1.0, 1.0) for _ in range(n)], 320.0)
    out = []
    crackle = 0.0
    crackle_gain = 0.0
    for i in range(n):
        t = i / SR
        env = smooth(t / 0.035) * (1.0 - smooth((t - (dur - 0.55)) / 0.55))
        flutter = 0.82 + 0.18 * math.sin(2.0 * math.pi * 7.0 * t + math.sin(t * 23.0) * 0.7)
        # Редкие мягкие потрескивания снежной крупы.
        if random.random() < 0.0016:
            crackle_gain = random.uniform(0.25, 0.6)
        crackle = crackle * 0.86 + random.uniform(-1.0, 1.0) * crackle_gain
        crackle_gain *= 0.80
        s = (0.72 * mid[i] + 0.55 * wind[i]) * flutter + 0.22 * crackle
        out.append(env * s)
    out = fade_edges(out, 0.005, 0.02)
    return normalize(out, 0.40)


# ---------------------------------------------------------------------------
# impact.wav — глухой удар при таране ледяного завала.
# ---------------------------------------------------------------------------
def make_impact():
    dur = 0.62
    n = int(dur * SR)
    out = []
    lp_noise = 0.0
    cry = 0.0
    cry_gain = 0.0
    for i in range(n):
        t = i / SR
        att = smooth(t / 0.003)
        # Низкий удар с падением тона.
        f = 52.0 + 78.0 * math.exp(-t * 16.0)
        thump = math.sin(2.0 * math.pi * f * t) * math.exp(-t * 11.5)
        # Глухой шумовой хлопок.
        nz = random.uniform(-1.0, 1.0)
        lp_noise = lp_noise * 0.82 + nz * 0.18
        body = lp_noise * math.exp(-t * 26.0)
        # Короткий ледяной треск в первые 0.15 с.
        if 0.012 < t < 0.16 and random.random() < 0.0022:
            cry_gain = random.uniform(0.15, 0.42)
        cry = cry * 0.72 + random.uniform(-1.0, 1.0) * cry_gain
        cry_gain *= 0.72
        s = att * (1.05 * thump + 0.55 * body) + 0.10 * cry * math.exp(-t * 14.0)
        out.append(s)
    out = lowpass(out, 1300.0)
    out = fade_edges(out, 0.002, 0.03)
    return normalize(out, 0.78)


# ---------------------------------------------------------------------------
# click.wav — приятный мягкий механический клик интерфейса.
# ---------------------------------------------------------------------------
def make_click():
    dur = 0.11
    n = int(dur * SR)
    out = []
    for i in range(n):
        t = i / SR
        # Две короткие затухающие моды + мягкий шумовой контакт.
        m1 = math.sin(2.0 * math.pi * 1040.0 * t) * math.exp(-t * 72.0)
        m2 = math.sin(2.0 * math.pi * 1860.0 * t) * math.exp(-t * 105.0)
        nz = random.uniform(-1.0, 1.0) * math.exp(-t * 240.0)
        s = smooth(t / 0.0015) * (0.55 * m1 + 0.30 * m2 + 0.20 * nz)
        out.append(s)
    out = lowpass(out, 3600.0)
    out = fade_edges(out, 0.002, 0.02)
    return normalize(out, 0.34)


# ---------------------------------------------------------------------------
# chime.wav — мягкий перезвон колокольчиков (новогодние события и финал).
# ---------------------------------------------------------------------------
def make_chime():
    dur = 1.9
    n = int(dur * SR)
    out = [0.0] * n
    notes = ((0.00, 659.25), (0.13, 783.99), (0.26, 987.77), (0.41, 1318.51), (0.62, 1567.98))
    for start, freq in notes:
        s0 = int(start * SR)
        length = min(n - s0, int(1.25 * SR))
        for i in range(length):
            t = i / SR
            att = smooth(t / 0.006)
            # Колокольчик: основной тон + негармонические обертоны.
            s = (
                0.62 * math.sin(2.0 * math.pi * freq * t) * math.exp(-t * 3.8)
                + 0.24 * math.sin(2.0 * math.pi * freq * 2.76 * t) * math.exp(-t * 7.5)
                + 0.12 * math.sin(2.0 * math.pi * freq * 5.40 * t) * math.exp(-t * 12.0)
                + 0.08 * math.sin(2.0 * math.pi * freq * 0.5 * t) * math.exp(-t * 4.5)
            )
            trem = 0.86 + 0.14 * math.sin(2.0 * math.pi * 5.2 * t)
            out[s0 + i] += att * s * trem * 0.55
    out = lowpass(out, 6200.0)
    out = fade_edges(out, 0.003, 0.08)
    return normalize(out, 0.46)


def main():
    write_wav("wheels.wav", make_wheels())
    write_wav("horn.wav", make_horn())
    write_wav("steam.wav", make_steam())
    write_wav("impact.wav", make_impact())
    write_wav("click.wav", make_click())
    write_wav("chime.wav", make_chime())
    print("[sfx] готово:", OUT_DIR)


if __name__ == "__main__":
    main()
