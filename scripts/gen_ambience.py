"""Regenerate the bundled Foley and dispatch calls with numpy, scipy and espeakng-loader 0.2.4.
Only the PCM output is used by the game. No network or speech engine at runtime.
"""
import ctypes as ct
from pathlib import Path

import espeakng_loader
import numpy as np
from scipy import signal
from scipy.io.wavfile import write

OUT = Path(__file__).resolve().parents[1] / 'assets' / 'sfx'
RATE = 12000
random = np.random.default_rng(902)


def save(name, samples):
    data = samples * (24800 / np.max(np.abs(samples)))
    write(OUT / (name + '.wav'), RATE, np.round(data).astype('<i2'))


def timeline(seconds):
    return np.arange(round(seconds * RATE)) / RATE


def hiss(t, center, width):
    # A periodic noise band keeps the wind loop continuous at both ends.
    hz = np.fft.rfftfreq(len(t), 1 / RATE)
    level = np.exp(-0.5 * ((hz - center) / width) ** 2)
    wave = np.fft.irfft(level * np.exp(2j * np.pi * random.random(len(hz))), n=len(t))
    return wave / wave.std()


def foley():
    t = timeline(6)
    gust = 0.62 + 0.20 * np.sin(t * np.pi / 3) + 0.15 * np.sin(t * np.pi)
    wind = hiss(t, 340, 180) + 0.28 * hiss(t, 1050, 96) + 0.12 * hiss(t, 1890, 390)
    save('wind', wind * gust + 0.33 * hiss(t, 580, 17) * (1 - gust))
    t = timeline(2)
    cycle = 2 * np.pi * 13 * t
    gear = np.sin(6 * cycle) + 0.44 * np.sin(12 * cycle + 0.8 * np.sin(cycle))
    gear += 0.23 * np.sin(19 * cycle) + 0.12 * hiss(t, 520, 190)
    save('drive', gear * (0.7 + 0.25 * np.cos(cycle) + 0.05 * np.sin(5 * cycle)))
    t = timeline(1.3)
    bend = np.sin(2 * np.pi * t * (476 - 41 * t) + 0.8 * np.sin(51 * t))
    bend += 0.7 * np.sin(2 * np.pi * t * (932 - 70 * t)) + 0.8 * hiss(t, 1150, 85)
    strain = bend * np.exp(-16 * (t - 0.36)**2) * (0.5 + 0.5 * np.sin(41 * t))
    for at, amp in [(0.02, 0.8), (0.55, 1.0), (0.75, 0.38)]:
        impact = hiss(t, 380, 250) + np.sin(2 * np.pi * t * 191)
        strain += amp * impact * np.exp(-20 * np.maximum(0, t - at)) * (t >= at)
    save('strain', strain * np.minimum(1, (1.3 - t) * 12))


def radio():
    # Both languages are synthesized offline through the same narrowband radio.
    lib = ct.CDLL(espeakng_loader.get_library_path())
    rate = lib.espeak_Initialize(2, 0, espeakng_loader.get_data_path().encode(), 0)
    if rate <= 0:
        raise RuntimeError("Speech data unavailable")
    lib.espeak_SetParameter(1, 156, 0)
    lib.espeak_SetParameter(3, 32, 0)
    chunks = []

    @ct.CFUNCTYPE(ct.c_int, ct.POINTER(ct.c_short), ct.c_int, ct.c_void_p)
    def capture(buf, size, events):
        if buf and size:
            chunks.append(np.ctypeslib.as_array(buf, shape=(size,)).copy())
        return 0

    lib.espeak_SetSynthCallback(capture)
    for name, line in [
        ('dispatch', 'Девятый, приём. Путь свободен.'),
        ('platform', 'Мостовая на связи. Ждём вас.'),
        ('dome', 'Купол на связи. Не выше сорока.'),
        ('dispatch_en', 'Nine, come in. The line is clear.'),
        ('platform_en', "Mostovaya here. We're ready for you."),
        ('dome_en', 'Dome calling. Stay below forty.'),
    ]:
        if name.startswith('dispatch'):
            language = b'en' if name.endswith('_en') else b'ru'
            if lib.espeak_SetVoiceByName(language) != 0:
                raise RuntimeError(f"Speech data unavailable for {language}")
        chunks.clear()
        text = line.encode()
        if lib.espeak_Synth(text, ct.c_size_t(len(text) + 1), 0, 1, 0, 1, None, None):
            raise RuntimeError("Speech synthesis failed")
        speech = signal.resample_poly(np.concatenate(chunks).astype(float), RATE, rate)
        speech = np.tanh(0.95 * speech / speech.std())
        speech = signal.sosfilt(signal.butter(3, (370, 2750), 'bandpass', fs=RATE, output='sos'), speech)
        speech = np.pad(speech, (1200, 650))
        t = np.arange(len(speech)) / RATE
        noise = 0.032 + 0.14 * np.exp(-26 * t) + 0.12 * np.exp(18 * (t - t[-1]))
        burst = hiss(t, 2250, 1100) * noise
        save(name, (speech + burst) * np.clip(np.minimum(t, t[-1] - t) * 100, 0, 1))
    lib.espeak_Terminate()



def mechanisms():
    # Engine at high revs. Integer harmonic cycles keep the loop periodic.
    t = timeline(2)
    phase = 2 * np.pi * 23 * t
    shaft = np.sin(5 * phase) + 0.55 * np.sin(10 * phase + 0.4 * np.cos(phase))
    turbo = np.sin(25 * phase + 0.85 * np.sin(3 * np.pi * t))
    crank = (0.64 + 0.23 * np.sin(phase) + 0.13 * np.cos(2 * phase))
    save('turbo', crank * shaft + 0.13 * turbo + 0.18 * hiss(t, 670, 320))

    # Friction of the shoes, with intermittent high metallic overtones.
    t = timeline(2)
    sweep = np.sin(2 * np.pi * 1276 * t + 9 * np.sin(3 * np.pi * t))
    grit = 0.85 * hiss(t, 1490, 660) + 0.7 * hiss(t, 410, 160)
    save('brakes', 0.5 * grit + sweep * (0.28 + 0.22 * np.sin(7 * np.pi * t)))

    # Expansion joints excite the steel spans after each axle pair.
    t = timeline(0.55)
    span = np.zeros_like(t)
    for at, level in [(0, 1), (0.063, 0.75), (0.145, 0.23)]:
        x = np.maximum(0, t - at)
        ring = sum(np.sin(2 * np.pi * hz * x) * np.exp(-x * decay)
                   for hz, decay in [(92, 12), (137, 16), (356, 21), (723, 28)])
        strike = hiss(t, 910, 410) * np.exp(-60 * x)
        span += level * (ring + strike) * np.minimum(x * 550, 1)
    save('span', span * np.minimum((t[-1] - t) * 35, 1))

    # Platform machinery under the awning: air pump and a distant exhaust valve.
    t = timeline(4)
    pump = (0.5 + 0.5 * np.sin(2 * np.pi * 2 * t)) ** 2
    valve = np.exp(-((t - 1.8) / 0.37) ** 2)
    distant = 0.25 * np.sin(2 * np.pi * 99 * t) + 0.15 * hiss(t, 265, 118)
    save('depot', distant + pump * 0.36 * hiss(t, 160, 80) + valve * hiss(t, 1710, 850))


if __name__ == '__main__':
    foley()
    radio()
    mechanisms()
