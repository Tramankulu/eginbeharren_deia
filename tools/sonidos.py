#!/usr/bin/env python3
"""Sonidos reales del juego: corta y prepara grabaciones de dominio público.

    python3 tools/sonidos.py CARPETA

CARPETA tiene las grabaciones originales (ver assets/sonidos/CREDITOS.md).
Escribe un OGG mono por sonido en assets/sonidos/. Hace falta ffmpeg.
"""
import os, subprocess, sys
import numpy as np
from scipy.signal import butter, fftconvolve, resample, sosfilt

SR = 44100
AQUI = os.path.dirname(os.path.abspath(__file__))
SAL = os.path.join(AQUI, "..", "assets", "sonidos")


def lee(f):
    r = subprocess.run(["ffmpeg", "-v", "error", "-i", os.path.join(ORIG, f), "-ac", "2", "-ar", str(SR), "-f", "f32le", "-"],
                       capture_output=True, check=True).stdout
    x = np.frombuffer(r, np.float32).reshape(-1, 2).astype(float)
    # Micrófonos separados: sumarlos haría un peine; se toma uno
    return x.mean(1) if np.corrcoef(x.T)[0, 1] > 0.9 else x[:, 0]


def filtro(x, tipo, f, orden=2):
    return sosfilt(butter(orden, f, tipo, fs=SR, output="sos"), x)


def corta(f, t, dur, tono=1.0, antes=0.004):
    """`dur` segundos desde el golpe que hay cerca de `t`, a otro tono."""
    x = lee(f)
    a = int(max(t - 0.05, 0) * SR)
    v = np.abs(x[a:a + int(0.12 * SR)])
    a = max(a + int(np.argmax(v > v.max() * 0.25)) - int(antes * SR), 0)
    x = x[a:a + int(dur * tono * SR) + 1]
    x = filtro(x, "hp", 35)
    return resample(x, int(len(x) / tono)) if tono != 1.0 else x


def cola(x, fin):
    """Apaga los últimos `fin` segundos y quita el chasquido del principio."""
    x = x.copy()
    n = min(int(fin * SR), len(x))
    x[-n:] *= np.linspace(1, 0, n) ** 1.5
    x[:44] *= np.linspace(0, 1, 44)
    return x


def pico(x, p):
    return x * p / max(np.abs(x).max(), 1e-9)


def aprieta(x, k):
    """Compresor: el micro recoge un pico enorme y una cola floja; al oído, al
    lado del arma, es todo un golpe."""
    e, env = 0.0, np.zeros(len(x))
    cae = np.exp(-1 / (0.045 * SR))
    for i, v in enumerate(np.abs(pico(x, 1.0))):
        e = max(v, e * cae)
        env[i] = e
    return x * np.maximum(env, 0.02) ** (k - 1)


def calle(x, v):
    """El rebote de las fachadas: las tomas son de campo abierto y entre el tiro
    y su eco había un hueco mudo que en un pueblo no existe."""
    t = np.arange(int(0.45 * SR)) / SR
    ir = np.random.default_rng(7).normal(0, 1, len(t)) * np.exp(-t / 0.085) * np.clip(t / 0.006, 0, 1)
    ir = filtro(filtro(ir, "lp", 2800), "hp", 120)
    return pico(x, 1.0) + v * pico(fftconvolve(x, ir)[:len(x)], 1.0)


def tiro(f, t, dur=1.3, tono=1.0, grave=0.6, k=0.62):
    x = aprieta(calle(corta(f, t, dur, tono), 0.13), k)
    x = x + grave * filtro(x, "lp", 160)
    x = np.tanh(1.7 * pico(x, 1.0))
    return pico(cola(x, dur * 0.55), 0.95)


def lejano(f, t, dur=1.6):
    x = aprieta(corta(f, t, dur), 0.75)
    return pico(cola(filtro(x, "lp", 2600), dur * 0.6), 0.8)


def monta(dur, *partes, p=0.8):
    """Junta golpes: (sonido, segundo, volumen)."""
    y = np.zeros(int(dur * SR))
    for x, t, v in partes:
        i = int(t * SR)
        x = pico(x, v)[:len(y) - i]
        y[i:i + len(x)] += x
    return pico(cola(y, 0.03), p)


def pieza(f, t, dur, tono=1.0):
    """Ruido de una pieza del arma, grabado de cerca: se le lima el siseo."""
    return cola(filtro(corta(f, t, dur, tono, antes=0.01), "lp", 9000), dur * 0.4)


def limpio(f, a, b, tono=1.0, bajo=120, alto=7000):
    x = lee(f)[int(a * SR):int(b * SR)]
    x = filtro(filtro(x, "hp", bajo, 4), "lp", alto)
    n = int(0.04 * SR)
    x[:n] *= np.linspace(0, 1, n)
    x = cola(x, 0.12)
    return resample(x, int(len(x) / tono))


# Disparos: una toma por fila (archivo, segundo). Los automáticos llevan la cola
# corta porque la tapa el tiro siguiente. El tono acerca cada grabación al calibre.
R, A = dict(dur=1.35), dict(dur=0.60, grave=0.7)
TIROS = {
    "garand": (("B_17", 1.49), ("B_17", 6.30), ("B_18", 2.42), R),
    "springfield": (("E_20", 0.36), ("E_20", 3.86), ("E_23", 0.42), R),
    "kar98k": (("E_23", 4.82), ("B_18", 8.91), ("E_20", 3.86), dict(dur=1.35, tono=0.93)),
    "enfield": (("M_22", 1.18), ("M_22", 8.25), ("M_22", 16.17), dict(dur=1.35, tono=1.05)),
    "mosin": (("M_20", 1.83), ("M_20", 10.60), ("M_20", 18.73), dict(dur=1.35, tono=0.97)),
    "gewehr43": (("B_19", 0.97), ("B_19", 5.61), ("B_20", 1.56), dict(dur=1.2, tono=0.97)),
    "svt40": (("M_22", 31.65), ("M_22", 8.25), ("M_20", 10.60), dict(dur=1.2, tono=1.08)),
    "carabina": (("U_13", 2.36), ("U_13", 8.51), ("U_13", 17.00), dict(dur=1.0, tono=1.12, grave=0.4)),
    "stg44": (("C_39", 0.53), ("C_39", 3.76), ("C_39", 7.26), A),
    "bar": (("B_20", 7.20), ("B_19", 0.97), ("B_20", 1.56), dict(dur=0.7, tono=0.95, grave=0.8)),
    "bren": (("U_15", 1.71), ("U_15", 4.89), ("U_15", 8.35), dict(dur=0.65, tono=0.94, grave=0.8)),
    "dp28": (("M_20", 1.83), ("M_20", 18.73), ("M_22", 1.18), dict(dur=0.65, tono=0.95, grave=0.8)),
    "fg42": (("C_42", 0.72), ("C_42", 3.89), ("C_42", 6.78), dict(dur=0.5, tono=0.97, grave=0.8)),
    "mg42": (("B_17", 1.49), ("E_23", 0.42), ("E_20", 0.36), dict(dur=0.34, tono=1.04, grave=0.9)),
    "maxim": (("M_20", 1.83), ("M_20", 10.60), ("E_23", 4.82), dict(dur=0.6, tono=0.90, grave=0.9)),
    "thompson": (("A_35", 1.54), ("A_35", 5.45), ("A_36", 1.23), dict(dur=0.55, tono=0.95, grave=0.8)),
    "m3": (("A_36", 5.29), ("A_35", 1.54), ("A_36", 1.23), dict(dur=0.55, tono=0.86, grave=0.9)),
    "mp40": (("G_26", 0.28), ("G_26", 3.06), ("G_26", 6.92), dict(dur=0.55, tono=0.95, grave=0.7)),
    "sten": (("G_32", 0.30), ("G_32", 3.49), ("G_32", 6.72), dict(dur=0.55, tono=1.04, grave=0.6)),
    "ppsh": (("P_25", 1.59), ("P_25", 5.19), ("P_25", 8.88), dict(dur=0.45, grave=0.5)),
    "pps": (("P_31", 0.69), ("P_31", 4.11), ("P_31", 7.96), dict(dur=0.5, tono=0.94, grave=0.5)),
    "colt": (("A_35", 5.45), ("A_36", 1.23), ("A_36", 5.29), dict(dur=1.0)),
    "luger": (("X_38", 0.91), ("X_38", 6.29), ("X_38", 10.50), dict(dur=0.9, grave=0.4)),
    "p38": (("X_40", 1.75), ("X_40", 5.65), ("X_40", 10.09), dict(dur=0.9, tono=0.95, grave=0.5)),
    "tokarev": (("P_31", 11.14), ("P_31", 14.81), ("P_25", 12.27), dict(dur=0.9, tono=1.08, grave=0.3)),
    "revolver": (("V_24", 0.81), ("V_24", 5.86), ("V_26", 0.74), dict(dur=1.0, tono=0.93, grave=0.6)),
    "escopeta": (("K_19", 0.56), ("K_21", 0.68), ("K_19", 7.92), dict(dur=1.35, grave=0.9)),
}


# Lo fuerte que se oye cada cosa (dB), por el principio del nombre: el disparo
# manda, después los golpes y las voces, y al fondo los pasos y los mecanismos.
FUERZA = {
    "tiro_escopeta": -7.5, "tiro_garand": -8, "tiro_kar98k": -8, "tiro_springfield": -8, "tiro_enfield": -8, "tiro_mosin": -8, "tiro_svt40": -8.5, "tiro_gewehr43": -8.5,
    "tiro_colt": -10, "tiro_luger": -10.5, "tiro_p38": -10.5, "tiro_tokarev": -10.5, "tiro_revolver": -10, "tiro_": -9, "lejos_": -15,
    "culatazo": -12, "impacto": -14.5, "grito": -16, "quejido": -17, "zombi_": -14.5, "jadeo": -18, "debil": -18,
    "corre": -18, "anda": -19, "casquillo": -22, "seco": -20, "cambia_arma": -20, "": -18,
}


def fuerza(x):
    """El décimo de segundo más fuerte, con el oído menos atento a los graves."""
    y = filtro(x, "hp", 100)
    y = y + 0.6 * filtro(y, "hp", 1800, 1)
    y = np.pad(y, (0, max(4410 - len(y), 0)))
    return 20 * np.log10(max(np.sqrt((y[i:i + 4410] ** 2).mean()) for i in range(0, len(y) - 4409, 1100)) + 1e-9)


def nivela(nombre, x):
    """Lleva el sonido a su fuerza; si no cabe, redondea los picos, sin cortarlos."""
    quiero = next(v for k, v in FUERZA.items() if nombre.startswith(k))
    a, b = -40.0, 40.0
    for _ in range(30):
        g = (a + b) / 2
        y = np.tanh(10 ** (g / 20) * x / 0.82) * 0.82
        a, b = (g, b) if fuerza(y) < quiero else (a, g)
    return y


def todo():
    for nombre, (*tomas, op) in TIROS.items():
        for i, (f, t) in enumerate(tomas):
            yield f"tiro_{nombre}_{i}", tiro(f + ".wav", t, **op)
    yield "lejos_fusil", lejano("M_23.wav", 0.97)
    yield "lejos_fusil2", lejano("B_21.wav", 1.81)
    yield "lejos_subfusil", lejano("G_13.wav", 3.00, 0.8)

    # --- Mecanismos
    yield "cerrojo_abre", monta(0.34, (pieza("M_2.wav", 0.77, 0.16), 0.0, 0.6), (pieza("M_4.wav", 1.00, 0.22), 0.11, 0.9))
    yield "cerrojo_cierra", monta(0.36, (pieza("M_6.wav", 0.93, 0.2), 0.0, 0.9), (pieza("M_7.wav", 0.80, 0.2), 0.13, 0.7))
    yield "cargador_fuera", pico(pieza("C_11.wav", 0.30, 0.3), 0.7)
    yield "cargador_dentro", monta(0.4, (pieza("C_10.wav", 0.22, 0.22), 0.0, 0.9), (pieza("G_8.wav", 0.52, 0.2, 0.9), 0.02, 0.5))
    yield "subfusil_fuera", pico(pieza("G_9.wav", 1.21, 0.3), 0.7)
    yield "subfusil_dentro", pico(pieza("G_8.wav", 1.89, 0.35), 0.8)
    yield "tambor_fuera", pico(pieza("P_7.wav", 0.15, 0.4), 0.7)
    yield "tambor_dentro", pico(pieza("P_6.wav", 0.54, 0.4), 0.8)
    yield "pistola_fuera", pico(pieza("A_5.wav", 0.20, 0.3), 0.6)
    yield "pistola_dentro", pico(pieza("A_4.wav", 0.90, 0.3), 0.75)
    yield "corredera", pico(pieza("A_17.wav", 0.90, 0.3), 0.8)
    yield "monta_fusil", monta(0.5, (pieza("C_0.wav", 0.43, 0.2), 0.0, 0.7), (pieza("C_1.wav", 0.95, 0.24), 0.17, 0.9))
    yield "monta_subfusil", monta(0.45, (pieza("G_2.wav", 0.94, 0.4), 0.0, 0.9))
    yield "suelta_cerrojo", pico(pieza("U_2.wav", 0.81, 0.35), 0.85)
    yield "peine", monta(0.62, (pieza("M_1.wav", 3.29, 0.75), 0.0, 0.8))
    yield "peine_garand", monta(0.4, (pieza("U_0.wav", 5.57, 0.25), 0.0, 0.6), (pieza("C_10.wav", 0.22, 0.2, 0.9), 0.1, 0.8))
    yield "cartucho", pico(pieza("K_3.wav", 4.65, 0.3), 0.65)
    yield "bala", pico(pieza("C_15.wav", 1.18, 0.22), 0.6)
    yield "corredera_escopeta", monta(0.55, (pieza("K_4.wav", 1.39, 0.25), 0.0, 0.9), (pieza("K_5.wav", 1.21, 0.28), 0.22, 1.0))
    yield "revolver_abre", pico(pieza("V_11.wav", 1.50, 0.25), 0.6)
    yield "revolver_cierra", pico(pieza("V_12.wav", 0.87, 0.25), 0.7)
    yield "seco_fusil", pico(pieza("B_9.wav", 0.44, 0.2), 0.6)
    yield "seco_pistola", pico(pieza("A_19.wav", 0.70, 0.2), 0.55)
    # Un casquillo de latón: golpes de metal pequeño, agudos y cada vez más flojos
    tin = [corta(f"k_impactMetal_light_00{i}.ogg", 0.0, 0.10, 1.9) for i in range(4)]
    yield "casquillo", filtro(monta(0.5, (tin[0], 0, 0.8), (tin[1], 0.13, 0.5), (tin[2], 0.22, 0.3), (tin[3], 0.28, 0.2)), "hp", 900)

    # --- Coger cosas y culatazo
    yield "municion", monta(0.75, (limpio("k_cloth1.ogg", 0, 0.6), 0.0, 0.45), (pieza("C_15.wav", 1.18, 0.2), 0.16, 0.6),
                            (pieza("C_15.wav", 1.91, 0.2), 0.27, 0.5), (pieza("C_15.wav", 0.54, 0.2), 0.40, 0.7))
    yield "coge_arma", monta(0.6, (limpio("k_clothBelt.ogg", 0, 0.7, bajo=200), 0.0, 0.7), (pieza("C_11.wav", 0.30, 0.2, 0.85), 0.25, 0.5))
    yield "cambia_arma", monta(0.45, (limpio("k_clothBelt2.ogg", 0, 0.7, bajo=200), 0.0, 0.6), (pieza("P_9.wav", 0.52, 0.15), 0.2, 0.35))
    for i, (h, p) in enumerate((("h26.flac", 0), ("h28.flac", 1), ("h30.flac", 2))):
        # Culata de madera contra el cuerpo: el golpe, la madera y el correaje
        yield f"culatazo_{i}", np.tanh(1.5 * monta(0.5, (corta(h, 0.16, 0.45), 0.0, 1.0), (corta(f"k_impactPunch_heavy_00{p}.ogg", 0.02, 0.3), 0.0, 0.7),
                                                   (corta("k_impactWood_heavy_000.ogg", 0.0, 0.2, 1.6), 0.0, 0.5), p=1.0)) * 0.95

    # --- Pasos: bota sobre piedra. Corriendo pisa más fuerte y salta la grava
    for i in range(6):
        bota = corta(f"k_f{(0, 1, 2, 3, 6, 7)[i]}.ogg", 0.02, 0.2, 0.92 + 0.03 * (i % 3))
        suela = corta(f"s_stone_{1 + i % 3}.ogg", 0.02, 0.28, (0.95, 1.05)[i // 3])
        arena = corta(f"s_sand_{1 + i % 3}.ogg", 0.02, 0.3, (1.0, 0.9)[i // 3])
        correaje = limpio(f"k_cloth{(2, 4)[i % 2]}.ogg", 0, 0.35, 1.1)
        yield f"anda_{i}", monta(0.32, (bota, 0.0, 0.7), (suela, 0.015, 0.45), (arena, 0.03, 0.15), p=0.75)
        yield f"corre_{i}", np.tanh(1.4 * monta(0.36, (bota, 0.0, 1.0), (filtro(bota, "lp", 180), 0.0, 0.6), (suela, 0.01, 0.6),
                                                (arena, 0.025, 0.45), (correaje, 0.05, 0.22), p=1.0)) * 0.95

    # --- Respiración: jadeo tras correr; herido, más lento y ronco
    for i, (a, b) in enumerate(((0.04, 0.95), (1.22, 2.10), (2.42, 3.12))):
        yield f"jadeo_{i}", pico(limpio("bt2.wav", a, b, 1.0, 260), 0.7)
        yield f"debil_{i}", pico(limpio("bt2.wav", a, b, 0.78, 260, 4200), 0.7)

    # --- Heridos: la bala que da en el cuerpo, quejidos cortos y gritos al caer
    for i, h in enumerate(("h26.flac", "h28.flac", "h30.flac")):
        yield f"impacto_{i}", np.tanh(1.8 * monta(0.24, (corta(h, 0.16, 0.2, 1.25), 0.0, 1.0), (corta(f"k_impactPunch_heavy_00{i}.ogg", 0.02, 0.2, 1.15), 0.0, 0.8),
                                                  (limpio("k_cloth2.ogg", 0, 0.2, 1.3), 0.0, 0.25), p=1.0)) * 0.95
    for i, (a, b) in enumerate(((6.94, 7.36), (8.36, 9.02), (29.84, 30.32), (31.52, 32.16))):
        yield f"quejido_{i}", pico(limpio("quejidos.wav", a, b, 1.0, 90, 9000), 0.85)
    for i, (a, b) in enumerate(((0.50, 1.80), (14.44, 15.95), (47.38, 48.70))):
        yield f"grito_{i}", pico(limpio("quejidos.wav", a, b, 1.0, 90, 9000), 0.85)

    # --- Zombis: gruñidos largos al acercarse, gritos cortos al atacar, golpe al herirlos
    for g, ks, tono in (("gime", (16, 17, 18, 21), 0.90), ("ataca", (8, 9, 12, 19), 0.92), ("muere", (15, 20, 22), 0.85)):
        for i, k in enumerate(ks):
            yield f"zombi_{g}_{i}", pico(limpio(f"z{k}.wav", 0, 9, tono, 60, 6000), 0.8)


if __name__ == "__main__":
    ORIG = sys.argv[1]
    total = 0
    for nombre, x in todo():
        x = nivela(nombre, x)
        assert np.isfinite(x).all() and 0.03 < np.abs(x).max() <= 1.0 and len(x) > 2000, nombre
        f = os.path.join(SAL, nombre + ".ogg")
        # Al comprimir, los picos crecen un poco: si se pasan, se baja lo justo
        for _ in range(4):
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-map_metadata", "-1",
                            "-fflags", "+bitexact", "-c:a", "libvorbis", "-q:a", "5", f], input=x.astype(np.float32).tobytes(), check=True)
            m = np.abs(lee(os.path.abspath(f))).max()
            if m < 0.98:
                break
            x = x * 0.96 / m
        total += os.path.getsize(f)
    print(f"{total / 1024:.0f} KB")
