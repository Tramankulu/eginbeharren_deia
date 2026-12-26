#!/usr/bin/env python3
"""Compone la intro del juego: una percusión tocada con tiros, cerrojos y explosiones.

Pieza original. Los tiros son las grabaciones CC0 de assets/sonidos, cada una reforzada con
un golpe de timbal afinado; las explosiones y el redoble se sintetizan aquí. Deja
assets/sonidos/intro.ogg y assets/intro.txt, con el instante de cada golpe para la imagen.
Uso: python3 tools/intro.py
"""
import os
import numpy as np
import soundfile
from scipy.signal import butter, sosfilt, resample_poly

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
F, BPM = 44100, 132
PASO = 60 / BPM / 4
rng = np.random.default_rng(7)

# Dieciséis pasos por compás. A B C D: cuatro tiradores, de grave a agudo. M: ametralladora.
# K: explosión. h: cerrojo. p: el «ping» del Garand. X: la explosión final
COMPASES = [
    {"K": "9.........6.....", "h": "....5.......7..."},
    {"K": "9.........7...5.", "h": "....6..4....7.6."},
    {"K": "7...............", "A": "9..7......7.....", "B": "......8......6..", "C": "..........8.....", "D": "..............7.", "h": "....5.......5..."},
    {"K": "7.......6.......", "A": "9..7.....7......", "B": "......8......7..", "C": "....6......8....", "D": "............6.79"},
    {"K": "8.......8.......", "M": "..456..6..567...", "A": "9.....7.........", "C": "............8.7.", "D": "..............8."},
    {"K": "9...7...9...7...", "M": "..45..45..45..67", "B": "...7......7.....", "D": ".......7......8."},
    {"K": "8...8...8...8...", "A": "96..............", "B": "....96..........", "C": "........96......", "D": "............9678", "M": "..34..45..56...."},
    {"R": "3456789999......", "K": "8...8...........", "p": "............7..."},
    {"X": "9...............", "K": "........4......."},
]


def lee(n):
    s, f = soundfile.read(f"{RAIZ}/assets/sonidos/{n}.ogg")
    s = s if s.ndim == 1 else s.mean(1)
    return resample_poly(s, F, f) if f != F else s


def tono(s, k):
    """Más grave (k < 1) o más agudo."""
    return np.interp(np.arange(0, len(s) - 1, k), np.arange(len(s)), s)


def filtra(s, tipo, corte):
    return sosfilt(butter(2, corte, tipo, fs=F, output="sos"), s)


def timbal(hz, dura=0.45, cae=1.7):
    t = np.arange(int(F * dura)) / F
    fase = 2 * np.pi * np.cumsum(hz * (1 + (cae - 1) * np.exp(-t * 28))) / F
    return (np.sin(fase) + 0.35 * np.sin(1.59 * fase)) * np.exp(-t * 9)


def suma(a, b, k=1.0):
    n = max(len(a), len(b))
    s = np.zeros(n)
    s[:len(a)] += a
    s[:len(b)] += b * k
    return s


def norma(s, p=1.0):
    return s * p / np.abs(s).max()


def explosion(dura, corte):
    t = np.arange(int(F * dura)) / F
    grave = filtra(rng.normal(size=len(t)), "low", corte) * np.exp(-t * 3.2 / dura)
    roto = filtra(rng.normal(size=len(t)), "band", [300, 2600]) * np.exp(-t * 14)
    golpe = np.sin(2 * np.pi * np.cumsum(38 + 90 * np.exp(-t * 16)) / F) * np.exp(-t * 5 / dura)
    return norma(norma(grave) * 0.8 + norma(roto) * 0.45 + golpe)


def tiro(n, k, hz):
    s = tono(lee(n), k)[: int(F * 0.6)]
    s = norma(s * np.linspace(1, 0, len(s)) ** 1.5)
    return norma(suma(s, timbal(hz), 0.85))


SON = {
    "A": tiro("tiro_garand_0", 0.80, 73.4), "B": tiro("tiro_kar98k_0", 0.92, 98.0),
    "C": tiro("tiro_enfield_0", 1.08, 130.8), "D": tiro("tiro_colt_0", 1.22, 174.6),
    "M": tiro("tiro_mg42_0", 1.05, 146.8)[: int(F * 0.22)],
    "K": explosion(1.1, 170), "X": explosion(4.2, 230),
    "h": norma(lee("cerrojo_cierra")),
}
t = np.arange(int(F * 1.4)) / F
SON["p"] = sum(a * np.sin(2 * np.pi * h * t) * np.exp(-t * d) for h, a, d in [(2960, 1, 4), (5130, .5, 7), (7420, .3, 11)])
SON["p"] = norma(SON["p"])
GANA = {"A": .62, "B": .60, "C": .56, "D": .54, "M": .36, "K": .80, "X": 1.0, "h": .34, "p": .22}
LADO = {"A": -.35, "B": .3, "C": -.15, "D": .45, "M": .1, "h": .2}

mezcla = np.zeros((int(F * (len(COMPASES) * 16 * PASO + 3.0)), 2))
golpes = []


def pon(q, k, v):
    i = int(q * F)
    s = SON[k] * GANA[k] * (0.25 + 0.75 * v ** 1.4)
    s = s[: len(mezcla) - i]
    p = LADO.get(k, 0.0)
    mezcla[i:i + len(s), 0] += s * np.sqrt((1 - p) / 2) * 1.2
    mezcla[i:i + len(s), 1] += s * np.sqrt((1 + p) / 2) * 1.2
    golpes.append((q, k, v))


for c, compas in enumerate(COMPASES):
    for k, fila in compas.items():
        for i, x in enumerate(fila):
            if x == ".":
                continue
            q = (c * 16 + i) * PASO
            if k == "R":
                # Redoble: dos tiros de ametralladora por paso
                pon(q, "M", int(x) / 9)
                pon(q + PASO / 2, "M", int(x) / 9 * 0.8)
            else:
                pon(q, k, int(x) / 9)

# Un zumbido grave que crece hasta el silencio de antes del final
n = int((7 * 16 + 10) * PASO * F)
q = np.arange(n) / F
zumbe = (np.sin(2 * np.pi * 36.7 * q) + 0.5 * np.sin(2 * np.pi * 55.0 * q)) * np.linspace(0.02, 0.16, n) * np.minimum(1, (n - np.arange(n)) / 800)
mezcla[:n] += zumbe[:, None]
# Sala: ecos cortos y difusos; la pausa queda seca salvo por esta cola
cola = rng.normal(size=(int(F * 0.7), 2)) * np.exp(-np.arange(int(F * 0.7)) / F * 9)[:, None]
from scipy.signal import fftconvolve
eco = np.stack([fftconvolve(mezcla[:, k], cola[:, k])[: len(mezcla)] for k in (0, 1)], 1)
mezcla += eco / np.abs(eco).max() * 0.16
mezcla = np.tanh(mezcla * 1.25)
fin = int(F * 1.2)
mezcla[-fin:] *= np.linspace(1, 0, fin)[:, None]
soundfile.write(f"{RAIZ}/assets/sonidos/intro.ogg", mezcla * 0.93 / np.abs(mezcla).max(), F, format="OGG", subtype="VORBIS")
with open(f"{RAIZ}/assets/intro.txt", "w") as f:
    f.write("# Golpes de la intro: segundo, instrumento y fuerza. Lo escribe tools/intro.py\n")
    for q, k, v in sorted(golpes):
        f.write(f"{q:.3f} {k} {v:.2f}\n")
print(f"{len(mezcla) / F:.1f} s, {len(golpes)} golpes")
