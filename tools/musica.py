#!/usr/bin/env python3
"""Compone y graba el himno del menú (assets/sonidos/himno.ogg).

Pieza original: solemne, a paso lento, en re mayor. Empieza una trompa sola
sobre las cuerdas graves, el tema pasa a la cuerda y al coro, crece hasta la
orquesta entera y se apaga para volver a empezar.
Uso: python3 tools/musica.py
Necesita fluidsynth, el banco de sonidos FluidR3_GM (licencia MIT, paquete
fluid-soundfont-gm), mido, soundfile, scipy y numpy.
"""
import os
import subprocess
import tempfile
import mido
import numpy as np
import soundfile
from scipy.signal import butter, fftconvolve, sosfilt

SALIDA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "sonidos", "himno.ogg")
SF2 = "/usr/share/sounds/sf2/FluidR3_GM.sf2"
BPM, T = 60, 480
rng = np.random.default_rng(5)
N = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def nota(s):
    return N[s[0]] + (s.count("#") - s.count("b")) + 12 * (int(s[-1]) + 1)


# Un acorde por compás: bajo y tres o cuatro voces
ACORDES = {
    "D": "D2 A3 D4 F#4", "A/C#": "C#2 A3 C#4 E4", "Bm": "B1 F#3 B3 D4", "G": "G1 G3 B3 D4", "Em7": "E2 G3 B3 D4",
    "D/F#": "F#2 A3 D4 F#4", "A4": "A1 A3 D4 E4", "A": "A1 A3 C#4 E4", "A7": "A1 G3 C#4 E4", "F#m": "F#2 A3 C#4 F#4",
    "Gm": "G1 G3 Bb3 D4", "G/B": "B1 G3 B3 D4",
}
ARMONIA = ("D D G/B D "                                  # 0  trompa sola
           "D A/C# Bm G Em7 D/F# G A4 "                  # 4  tema en los violonchelos
           "D A/C# Bm G D/F# Em7 A7 D "                  # 12 violines y trompas
           "G D/F# Em7 Bm G A F#m A4 "                   # 20 sube
           "D A/C# Bm G D/F# Em7 A7 Bm "                 # 28 orquesta entera
           "G Gm D/F# A4 D D").split()                   # 36 final
INTRO = "A3:3 D4:1 E4:2 D4:2 B3:3 D4:1 A3:4"
TEMA = "F#4:2 E4:1 F#4:1 A4:3 E4:1 D4:2 C#4:1 D4:1 B3:3 D4:1 G4:2 F#4:1 E4:1 F#4:2 D4:2 E4:2 D4:1 B3:1 E4:4"
TEMA2 = "F#4:2 E4:1 F#4:1 A4:2 B4:1 C#5:1 D5:3 A4:1 B4:2 A4:1 G4:1 F#4:2 A4:2 G4:1 F#4:1 E4:2 D4:1 E4:1 C#4:2 D4:4"
PUENTE = "B4:3 C#5:1 D5:2 A4:2 G4:3 A4:1 F#4:4 B4:2 D5:2 C#5:3 B4:1 A4:2 C#5:2 E5:4"
FINAL = "B4:2 A4:2 Bb4:2 A4:2 F#4:4 E4:4 D4:4 D4:4"
CONTRA = "A4:4 E4:4 F#4:2 A4:2 D5:4 A4:4 B4:2 G4:2 G4:2 E4:2 F#4:4"

mid = mido.MidiFile(ticks_per_beat=T)
pistas = {}


def canal(nombre, prog, ch, pan, vol):
    tr = []
    pistas[nombre] = (tr, ch)
    tr += [(0, mido.Message("program_change", program=prog, channel=ch)), (0, mido.Message("control_change", control=10, value=pan, channel=ch)),
           (0, mido.Message("control_change", control=7, value=vol, channel=ch)), (0, mido.Message("control_change", control=91, value=0, channel=ch))]


def toca(n, m, ini, dur, vel, ligado=1.03):
    tr, ch = pistas[n]
    a = max(0, ini * T + rng.normal(0, 5))
    tr.append((a, mido.Message("note_on", note=m, velocity=int(np.clip(vel + rng.normal(0, 2), 1, 127)), channel=ch)))
    tr.append((a + dur * T * ligado, mido.Message("note_off", note=m, velocity=0, channel=ch)))


def melodia(n, txt, compas, vel, oct_=0):
    t = compas * 4
    for x in txt.split():
        k, d = x.split(":")
        d = float(d)
        toca(n, nota(k) + 12 * oct_, t, d, vel + (4 if t % 4 == 0 else 0))
        t += d


def matiz(n, puntos):
    """Crecendos: (compás, intensidad 0-127), unidos en línea recta."""
    tr, ch = pistas[n]
    x, y = zip(*puntos)
    for t in np.arange(x[0], x[-1], 0.125):
        # Cada compás respira un poco
        v = np.interp(t, x, y) * (0.93 + 0.07 * np.sin(np.pi * (t % 2) / 2))
        tr.append((t * 4 * T, mido.Message("control_change", control=11, value=int(np.clip(v, 0, 127)), channel=ch)))


canal("contrabajos", 43, 0, 80, 100)
canal("chelos", 42, 1, 76, 104)
canal("cuerda", 48, 2, 60, 96)
canal("violines", 48, 3, 44, 104)
canal("trompas", 60, 4, 50, 98)
canal("coro", 52, 5, 64, 92)
canal("trompeta", 56, 6, 72, 74)
canal("trombones", 57, 7, 84, 76)
canal("timbales", 47, 8, 64, 108)
canal("arpa", 46, 10, 38, 72)
canal("flauta", 73, 11, 54, 78)
canal("caja", 48, 9, 60, 60)

for c, a in enumerate(ARMONIA):
    bajo, *voces = [nota(x) for x in ACORDES[a].split()]
    toca("contrabajos", bajo + (12 if bajo < 28 else 0), c * 4, 4, 72)
    if c >= 4:
        toca("chelos", bajo + 12, c * 4, 4, 62)
    for v in voces:
        toca("cuerda", v, c * 4, 4, 66)
        if 12 <= c < 20 or c >= 24:
            toca("coro", v, c * 4, 4, 70)
        if 28 <= c < 37:
            toca("coro", v + 12, c * 4, 4, 62)
            toca("trombones", v, c * 4, 4, 66)
    if 20 <= c < 28 or c >= 38:
        for k, v in enumerate(sorted(voces) + [voces[0] + 12, voces[1] + 12, voces[2] + 12, voces[1] + 12, voces[0] + 12]):
            toca("arpa", v, c * 4 + k * 0.5, 1.5, 52)
melodia("trompas", INTRO, 0, 66)
melodia("chelos", TEMA, 4, 88)
melodia("violines", TEMA2, 12, 82)
melodia("trompas", CONTRA, 12, 62, -1)
melodia("flauta", CONTRA, 12, 52)
melodia("violines", PUENTE, 20, 84)
melodia("chelos", PUENTE, 20, 80, -1)
melodia("violines", TEMA2, 28, 100, 1)
melodia("violines", TEMA2, 28, 96)
melodia("trompas", TEMA2, 28, 92)
melodia("trompeta", CONTRA, 28, 72)
melodia("trompas", FINAL, 36, 64, -1)
melodia("violines", FINAL, 36, 70)
melodia("flauta", "D5:4 D5:4 D5:4 A4:4 F#4:8", 36, 46)
# Timbales: redobles que llevan a cada llegada y golpes en el clímax
for c in (27, 11, 19):
    for k in range(32):
        toca("timbales", nota("A2"), c * 4 + k / 8, 0.125, (22 if c < 27 else 34) + k * (0.9 if c < 27 else 2.0))
for c in range(28, 37):
    b = nota(ACORDES[ARMONIA[c]].split()[0]) % 12
    toca("timbales", 36 + b + (12 if b < 2 else 0), c * 4, 2, 88)
    toca("timbales", 45, c * 4 + 3, 1, 56)
# Caja militar muy lejana y platos en las llegadas
for c in range(20, 36):
    v = 20 + (c - 20) * 1.5
    for t, g in ((0, 1.2), (1, .8), (1.5, .7), (2, 1.0), (3, .8), (3.25, .6), (3.5, .7), (3.75, .8)):
        toca("caja", 38, c * 4 + t, 0.2, v * g)
toca("caja", 49, 28 * 4, 4, 78)
toca("caja", 49, 36 * 4, 4, 50)

FIN = len(ARMONIA)
matiz("contrabajos", [(0, 58), (11, 70), (20, 76), (28, 112), (36, 100), (40, 66), (FIN, 34)])
matiz("cuerda", [(0, 34), (4, 56), (12, 70), (19, 82), (20, 72), (28, 110), (36, 98), (39, 66), (FIN, 26)])
matiz("chelos", [(4, 84), (12, 74), (20, 84), (28, 108), (36, 90), (FIN, 34)])
matiz("violines", [(12, 80), (19, 94), (20, 84), (28, 120), (36, 98), (39, 68), (FIN, 28)])
matiz("trompas", [(0, 74), (4, 60), (12, 76), (28, 116), (36, 84), (FIN, 40)])
matiz("coro", [(12, 46), (19, 70), (24, 62), (28, 112), (36, 88), (FIN, 30)])
matiz("trombones", [(28, 92), (35, 104), (37, 60)])
matiz("trompeta", [(28, 88), (36, 100)])

for tr, _ in pistas.values():
    t = mido.MidiTrack()
    mid.tracks.append(t)
    if len(mid.tracks) == 1:
        t.append(mido.MetaMessage("set_tempo", tempo=mido.bpm2tempo(BPM)))
    # Una nota que se repite tiene que soltarse antes de volver a sonar, o se corta
    ataques = sorted((a, m.note) for a, m in tr if m.type == "note_on")
    notas = [(a, m) for a, m in tr if not m.type.startswith("note")]
    pares = [(tr[k], tr[k + 1]) for k in range(len(tr) - 1) if tr[k][1].type == "note_on"]
    for (ini, on), (fin, off) in pares:
        sig = next((a for a, n in ataques if n == on.note and a > ini + 1), 1e12)
        notas += [(ini, on), (min(fin, sig - 12), off)]
    ant = 0
    for a, m in sorted(notas, key=lambda e: e[0]):
        t.append(m.copy(time=int(a) - ant))
        ant = int(a)

SR = 44100
with tempfile.TemporaryDirectory() as d:
    mid.save(f"{d}/h.mid")
    subprocess.run(["fluidsynth", "-ni", "-g", "0.5", "-R", "0", "-C", "0", "-r", str(SR), "-F", f"{d}/h.wav", SF2, f"{d}/h.mid"], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    x, _ = soundfile.read(f"{d}/h.wav")
# Sala grande: cola de tres segundos, distinta en cada oído
n = int(3.2 * SR)
t = np.arange(n) / SR
cola = rng.standard_normal((n, 2)) * np.exp(-t / 0.55)[:, None] * np.minimum(t / 0.03, 1)[:, None]
cola = sosfilt(butter(2, [180, 4200], "band", fs=SR, output="sos"), cola, axis=0)
cola /= np.sqrt((cola ** 2).sum(0))
x = np.vstack([x, np.zeros((n, 2))])
wet = np.stack([fftconvolve(x[:, k], cola[:, k])[: len(x)] for k in (0, 1)], -1)
y = x * 0.72 + wet * 0.42
# Quitar silencio del final, suavizar los extremos y dejar volumen parejo
largo = min(len(y), int((FIN * 4 * 60 / BPM + 3.0) * SR))
y = y[:largo]
y[: SR // 4] *= np.linspace(0, 1, SR // 4)[:, None]
y[-3 * SR:] *= np.linspace(1, 0, 3 * SR)[:, None] ** 1.5
# Acercar lo flojo a lo fuerte sin perder el crecendo: si no, el principio no se oye
caja_ = int(4 * SR)
nivel = np.sqrt(fftconvolve((y ** 2).mean(1), np.hanning(caja_) / np.hanning(caja_).sum(), "same").clip(1e-9))
y *= (np.maximum(nivel, nivel.max() * 0.05) / nivel.max())[:, None] ** -0.55
y[-3 * SR:] *= np.linspace(1, 0, 3 * SR)[:, None]
y = np.tanh(y / np.abs(y).max() * 1.35)
y *= 0.80 / np.abs(y).max()
os.makedirs(os.path.dirname(SALIDA), exist_ok=True)
with soundfile.SoundFile(SALIDA, "w", SR, 2, format="OGG", subtype="VORBIS", compression_level=0.72) as f:
    for k in range(0, len(y), SR):  # a trozos: libsndfile falla con bloques grandes de Vorbis
        f.write(y[k:k + SR])
r = [np.sqrt((y[int(c * 4 * SR):int((c + 4) * 4 * SR)] ** 2).mean()) for c in range(0, FIN, 4)]
print(f"{len(y) / SR:.0f} s, {os.path.getsize(SALIDA) / 1e6:.2f} MB; volumen por tramos:", " ".join(f"{v:.3f}" for v in r))
