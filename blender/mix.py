"""Build the eight-second stereo track from the game's own mono effects."""
from array import array
from functools import lru_cache
from math import cos, pi, sin, tanh
from pathlib import Path
import sys
import wave

SOUNDS = Path(__file__).resolve().parents[1] / 'assets' / 'sfx'
RATE = 48000
SECONDS = 8
FRAMES = RATE * SECONDS


@lru_cache(maxsize=None)
def sample(name):
    with wave.open(str(SOUNDS / (name + '.wav')), 'rb') as w:
        assert w.getsampwidth() == 2 and w.getnchannels() == 1
        data = array('h', w.readframes(w.getnframes()))
        if sys.byteorder == 'big':
            data.byteswap()
        data.append(0)
        return w.getframerate(), data


def make_mix(output):
    channels = [array('f', [0.0]) * FRAMES for _ in range(2)]

    def play(name, start, level, pan=0, speed=1, crossfade=.008):
        hz, data = sample(name)
        ratio = hz * speed / RATE
        duration = int((len(data) - 1) / ratio)
        first = round(start * RATE)
        angle = (pan + 1) * pi / 4
        left, right = cos(angle), sin(angle)
        ramp = RATE * crossfade
        for i in range(max(-first, 0), min(FRAMES-first, duration)):
            index = i * ratio
            k = int(index)
            v = data[k] + (index - k) * (data[k+1] - data[k])
            v *= level * min(1, i/ramp, (duration-i)/ramp)
            channels[0][first+i] += v * left
            channels[1][first+i] += v * right

    for start in (-1, 4.1):
        play('wind', start, .27, -.59, 1.03, .66)
        play('wind', start-.55, .22, .63, .94, .73)
    # The near tracking shot lasts from 2.5 to 5.5 seconds.
    for k in range(6):
        t = k * 1.60 - .48
        play('drive', t, .39, .10, 1.12, .186)
        play('turbo', t-.137, .11, -.11, 1.08, .24)
    play('steam', .18, .32, -.43, .88)
    play('steam', 4.93, .47, .24)
    play('horn', 1.87, .59, .35)
    play('horn', 2.138, .16, -.71, .995)
    play('horn', 2.353, .074, .58, .993)
    # Bogies cross rail joints every 12.214 metres. Each 32 m span
    # contributes a deeper impact as the front and rear bogies load it.
    speed = 21.25
    for k in range(-1, 15):
        t = k * 12.214 / speed
        play('wheels', t, .83, .28, 1.15, .001)
        play('wheels', t + 7.58/speed, .65, -.36, 1.06, .001)
    for x in range(-96, 97, 32):
        for car in range(4):
            t = (x + 84 - 3.79 + 12.214*car) / speed
            play('span', t, .65 - .092*car, .39 - .28*car, 1 - .037*car, .001)

    master = array('h')
    for i in range(FRAMES):
        t = i/RATE
        envelope = min(1, t/.24, (SECONDS-t)/.48)
        near = min(1, max(0, (t-2.1)/.51), max(0, (5.95-t)/.59))
        gain = envelope * (.83 + .58*near)
        for ch in channels:
            master.append(round(29700 * tanh(ch[i]*gain/24500)))
    if sys.byteorder == 'big':
        master.byteswap()
    with wave.open(str(output), 'wb') as wav:
        wav.setparams((2, 2, RATE, 0, 'NONE', 'not compressed'))
        wav.writeframes(master.tobytes())


if __name__ == '__main__':
    make_mix(Path(sys.argv[1]))
