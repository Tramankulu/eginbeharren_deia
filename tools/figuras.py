#!/usr/bin/env python3
"""Esculpe las piezas de los soldados y las guarda en assets/figuras/soldado.bin.

Cada pieza (torso, cabeza, casco, muslo, bota…) es una suma suave de formas
sencillas con pliegues de tela, convertida en malla. El juego las coloca y las
mueve (`geo::soldier`) y les da el color de cada ejército según la región.
Uso: python3 tools/figuras.py   (necesita numpy, scikit-image y fast_simplification)
"""
import os
import struct
import numpy as np
from skimage.measure import marching_cubes
import fast_simplification

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "figuras", "soldado.bin")
# Regiones de color (mismo orden que en geo.rs)
GUERRERA, BOLSILLO, PANTALON, POLAINA, BOTA, SUELA, CORREAJE, FUNDA, MOCHILA, PIEL, PELO, OJO, CASCO, METAL, BOCA = range(15)

rng = np.random.default_rng(7)
_g = rng.random((32, 32, 32))


def ruido(p, f):
    q = p * f + 11.3
    i = np.floor(q).astype(int)
    t = q - i
    t = t * t * (3 - 2 * t)
    r = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                w = (t[..., 0] if a else 1 - t[..., 0]) * (t[..., 1] if b else 1 - t[..., 1]) * (t[..., 2] if c else 1 - t[..., 2])
                r = r + w * _g[(i[..., 0] + a) % 32, (i[..., 1] + b) % 32, (i[..., 2] + c) % 32]
    return r


def pliegues(p, f=(9, 16, 9), k=0.007):
    """Arrugas de tela: crestas de ruido, estiradas de lado."""
    n = ruido(p * np.array(f) + 2.0 * ruido(p, 6)[..., None], 1.0)
    return k * (1 - np.abs(2 * n - 1) * 2)


def capsula(p, a, b, r0, r1=None):
    r1 = r0 if r1 is None else r1
    a, b = np.array(a, float), np.array(b, float)
    d = b - a
    t = np.clip(((p - a) @ d) / (d @ d), 0, 1)
    return np.linalg.norm(p - a - t[..., None] * d, axis=-1) - (r0 + (r1 - r0) * t)


def elipse(p, c, r):
    q = (p - np.array(c)) / np.array(r)
    l = np.linalg.norm(q, axis=-1)
    g = np.linalg.norm(q / np.array(r), axis=-1)
    return l * (l - 1) / np.maximum(g, 1e-6)


def caja(p, c, h, r=0.01):
    q = np.abs(p - np.array(c)) - (np.array(h) - r)
    return np.linalg.norm(np.maximum(q, 0), axis=-1) + np.minimum(q.max(-1), 0) - r


def une(a, b, k=0.03):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)


def seccion(p, ys, ax, az, n=2.4):
    """Cuerpo de sección ovalada que cambia con la altura."""
    y = p[..., 1]
    a, b = np.interp(y, ys, ax), np.interp(y, ys, az)
    q = ((np.abs(p[..., 0]) / a) ** n + (np.abs(p[..., 2]) / b) ** n) ** (1 / n)
    d = (q - 1) * np.minimum(a, b)
    return np.maximum(d, np.maximum(ys[0] - y, y - ys[-1]))


def malla(partes, lo, hi, caras, paso=0.007):
    """Une las partes (función, región), saca la malla y reparte las regiones."""
    lo, hi = np.array(lo, float), np.array(hi, float)
    n = np.ceil((hi - lo) / paso).astype(int) + 1
    g = np.stack(np.meshgrid(*[lo[k] + paso * np.arange(n[k]) for k in range(3)], indexing="ij"), -1)
    campo = lambda p: np.stack([f(p) for f, _ in partes])
    todo = campo(g).min(0)
    v, f, _, _ = marching_cubes(todo, 0, spacing=(paso,) * 3)
    v = (v + lo).astype(np.float32)
    if len(f) > caras:
        v, f = fast_simplification.simplify(v, f.astype(np.int32), 1 - caras / len(f), agg=3)
    e = 0.003
    grad = np.stack([campo(v + e * np.eye(3)[k]).min(0) - campo(v - e * np.eye(3)[k]).min(0) for k in range(3)], -1)
    nor = grad / np.maximum(np.linalg.norm(grad, axis=1, keepdims=True), 1e-6)
    # Rincones: lo que tiene materia cerca por delante queda más oscuro
    occ = sum(np.clip(campo(v + nor * h).min(0) / h, 0, 1) for h in (0.02, 0.05)) / 2
    # Las caras se orientan hacia fuera
    a, b, c = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
    mal = (np.cross(b - a, c - a) * nor[f].mean(1)).sum(1) < 0
    f[mal] = f[mal][:, ::-1]
    reg = np.array([r for _, r in partes])[campo((a + b + c) / 3).argmin(0)]
    # Un vértice por región, para que el color no se funda entre ellas
    clave = f * 32 + reg[:, None]
    u, inv = np.unique(clave, return_inverse=True)
    iv = u // 32
    return v[iv], nor[iv], occ[iv], (u % 32), inv.reshape(-1, 3)


def piezas():
    P = []
    # ---- Torso (origen en la cadera)
    ys = [-0.15, -0.08, 0.02, 0.10, 0.22, 0.36, 0.46, 0.52, 0.55]
    ax = [0.185, 0.182, 0.165, 0.158, 0.178, 0.196, 0.178, 0.115, 0.07]
    az = [0.140, 0.136, 0.122, 0.118, 0.132, 0.136, 0.115, 0.085, 0.06]
    cuerpo = lambda p, k=0.0: seccion(p, ys, np.array(ax) + k, np.array(az) + k)
    entre = lambda v, a, b: np.maximum(a - v, v - b)
    def guerrera(p):
        d = cuerpo(p) + pliegues(p, (7, 15, 7), 0.008)
        for s in (-1, 1):
            d = une(d, elipse(p, (s * 0.175, 0.44, 0), (0.075, 0.07, 0.075)) + pliegues(p), 0.05)
        return une(d, np.abs(np.hypot(np.hypot(p[..., 0], p[..., 2] * 1.1) - 0.07, 0)) * 0.6 + np.abs(p[..., 1] - 0.545) * 0.5 - 0.012, 0.012)
    cinto = lambda p: np.maximum(cuerpo(p, 0.013), entre(p[..., 1], 0.035, 0.08))
    def tirantes(p):
        x = np.abs(p[..., 0])
        c = 0.095 - 0.03 * np.clip((p[..., 1] - 0.1) / 0.4, 0, 1)
        return np.maximum(cuerpo(p, 0.011), np.maximum(np.abs(x - c) - 0.017, entre(p[..., 1], 0.05, 0.53)))
    def bolsillos(p):
        q = np.stack([np.abs(p[..., 0]), p[..., 1], p[..., 2]], -1)
        return np.maximum(cuerpo(p, 0.010) + pliegues(p, k=0.003), np.minimum(caja(q, (0.10, 0.315, 0.13), (0.052, 0.058, 0.09)), caja(q, (0.12, -0.045, 0.13), (0.05, 0.055, 0.09))))
    def cartucheras(p):
        q = np.stack([np.abs(p[..., 0]), p[..., 1], p[..., 2]], -1)
        d = np.minimum(caja(q, (0.055, 0.052, 0.128), (0.030, 0.038, 0.03), 0.012), caja(q, (0.118, 0.052, 0.100), (0.030, 0.038, 0.035), 0.012))
        return np.minimum(d, caja(q, (0.166, 0.045, 0.02), (0.026, 0.04, 0.042), 0.012))
    hebilla = lambda p: caja(p, (0, 0.057, 0.136), (0.016, 0.018, 0.012), 0.004)
    P.append(malla([(guerrera, GUERRERA), (cinto, CORREAJE), (tirantes, CORREAJE), (bolsillos, BOLSILLO), (cartucheras, FUNDA), (hebilla, METAL)], (-0.29, -0.17, -0.2), (0.29, 0.59, 0.2), 2300))

    # ---- Mochila americana: saco con solapa, correas, pala y cantimplora
    saco = lambda p: caja(p, (0, 0.285, -0.205), (0.135, 0.165, 0.078), 0.045) + pliegues(p, (8, 11, 8), 0.008)
    solapa = lambda p: np.maximum(caja(p, (0, 0.375, -0.212), (0.146, 0.092, 0.086), 0.045) + pliegues(p, k=0.004), 0)  # la solapa cae sobre el saco
    solapa = lambda p: caja(p, (0, 0.385, -0.212), (0.145, 0.082, 0.086), 0.045) + pliegues(p, k=0.004)
    def correas(p):
        x = np.abs(p[..., 0])
        return np.maximum(np.minimum(caja(p, (0, 0.29, -0.21), (0.15, 0.178, 0.092), 0.045), 1), np.maximum(np.abs(x - 0.062) - 0.013, 0.13 - p[..., 1]))
    hebillas = lambda p: caja(np.stack([np.abs(p[..., 0]), p[..., 1], p[..., 2]], -1), (0.062, 0.268, -0.302), (0.018, 0.016, 0.01), 0.003)
    cantimplora = lambda p: elipse(p, (0.175, -0.035, -0.085), (0.05, 0.075, 0.055))
    bolsa = lambda p: caja(p, (-0.165, -0.03, -0.075), (0.045, 0.075, 0.07), 0.025) + pliegues(p, k=0.004)
    rollo = lambda p: capsula(p, (-0.12, 0.475, -0.185), (0.12, 0.475, -0.185), 0.05) + pliegues(p, (4, 20, 20), 0.005)
    P.append(malla([(saco, MOCHILA), (solapa, FUNDA), (correas, CORREAJE), (hebillas, METAL), (cantimplora, FUNDA), (bolsa, FUNDA), (rollo, MOCHILA)], (-0.25, -0.15, -0.34), (0.25, 0.56, -0.02), 1500))
    # ---- Equipo alemán: bolsa de pan, cantimplora, bote de la máscara y marmita
    bote = lambda p: capsula(p, (-0.13, 0.13, -0.16), (0.10, 0.02, -0.165), 0.052)
    pan = lambda p: caja(p, (0.12, -0.03, -0.10), (0.075, 0.075, 0.045), 0.02) + pliegues(p, k=0.005)
    marmita = lambda p: caja(p, (0.0, 0.33, -0.17), (0.075, 0.075, 0.05), 0.025)
    manta = lambda p: np.abs(np.hypot(np.hypot(p[..., 0] / 1.15, p[..., 1] - 0.33) - 0.125, (p[..., 2] + 0.165) * 1.1)) - 0.036 + pliegues(p, k=0.005)
    P.append(malla([(bote, METAL), (pan, MOCHILA), (marmita, METAL), (manta, FUNDA)], (-0.25, -0.13, -0.27), (0.25, 0.55, -0.03), 1300))

    # ---- Cabeza (origen en la base del cuello)
    def cara(p):
        q = np.stack([np.abs(p[..., 0]), p[..., 1], p[..., 2]], -1)
        d = elipse(p, (0, 0.165, -0.005), (0.077, 0.098, 0.095))
        d = une(d, elipse(p, (0, 0.095, 0.035), (0.054, 0.055, 0.058)), 0.045)
        d = une(d, elipse(p, (0, 0.058, 0.062), (0.026, 0.02, 0.022)), 0.03)
        d = une(d, elipse(q, (0.04, 0.112, 0.055), (0.026, 0.022, 0.026)), 0.03)
        d = une(d, capsula(p, (0, 0.148, 0.09), (0, 0.112, 0.108), 0.010, 0.015), 0.018)
        d = une(d, elipse(q, (0.03, 0.163, 0.080), (0.032, 0.010, 0.016)), 0.015)
        d = np.maximum(d, -elipse(q, (0.031, 0.143, 0.100), (0.020, 0.010, 0.016)) - 0.0)
        d = une(d, elipse(q, (0.080, 0.125, -0.005), (0.012, 0.028, 0.02)), 0.01)
        d = une(d, elipse(p, (0, 0.082, 0.088), (0.022, 0.007, 0.012)), 0.01)
        return une(d, capsula(p, (0, -0.05, -0.01), (0, 0.08, -0.005), 0.056, 0.05), 0.04)
    ojos = lambda p: elipse(np.stack([np.abs(p[..., 0]), p[..., 1], p[..., 2]], -1), (0.031, 0.143, 0.083), (0.015, 0.0075, 0.010))
    boca = lambda p: caja(p, (0, 0.0815, 0.094), (0.016, 0.002, 0.008), 0.002)
    pelo = lambda p: np.maximum(elipse(p, (0, 0.165, -0.012), (0.082, 0.105, 0.098)), np.maximum(p[..., 2] - 0.025 - 0.5 * (p[..., 1] - 0.13), 0.095 - p[..., 1]))
    P.append(malla([(cara, PIEL), (ojos, OJO), (boca, BOCA), (pelo, PELO)], (-0.11, -0.12, -0.13), (0.11, 0.29, 0.14), 1500, 0.0048))

    # ---- Cascos (mismo origen que la cabeza)
    def cupula(c, r, corte, ala, fondo):
        def f(p):
            d = np.maximum(elipse(p, c, r), corte(p) - p[..., 1])
            d = np.minimum(d, ala(p))
            return np.maximum(d, -np.maximum(elipse(p, c, np.array(r) - 0.014), -1))
        return f
    rr = lambda p, b: np.hypot(p[..., 0], (p[..., 2] - 0.004) * b)
    # M1: borde ondulado con visera corta
    borde1 = lambda p: 0.158 + 0.012 * np.clip(p[..., 2] / 0.14, -1, 1) - 0.010 * np.abs(p[..., 0]) / 0.13
    m1 = cupula((0, 0.168, 0.0), (0.126, 0.128, 0.150), borde1, lambda p: np.maximum(np.abs(rr(p, 0.86) - 0.133) - 0.014 - 0.012 * np.clip(p[..., 2] / 0.14, 0, 1), np.abs(p[..., 1] - borde1(p) + (rr(p, 0.86) - 0.12) * 0.35) - 0.006), 0)
    barboquejo = lambda p: np.maximum(np.abs(elipse(p, (0, 0.10, 0.02), (0.078, 0.098, 0.075))) - 0.005, np.maximum(np.abs(p[..., 2] - 0.030) - 0.008, p[..., 1] - 0.16))
    P.append(malla([(m1, CASCO), (barboquejo, CORREAJE)], (-0.18, -0.03, -0.19), (0.18, 0.32, 0.2), 1100))
    # Brodie: plato de ala ancha
    brodie = cupula((0, 0.170, 0), (0.128, 0.105, 0.145), lambda p: 0.180, lambda p: np.maximum(rr(p, 0.93) - 0.195, np.abs(p[..., 1] - 0.186 + (rr(p, 0.93) - 0.12) * 0.22) - 0.006), 0)
    P.append(malla([(brodie, CASCO), (barboquejo, CORREAJE)], (-0.22, -0.03, -0.24), (0.22, 0.32, 0.24), 900))
    # SSh-40: cúpula alta de borde recto
    borde3 = lambda p: 0.150 + 0.02 * np.clip(p[..., 2] / 0.14, -1, 1)
    ssh = cupula((0, 0.165, 0), (0.128, 0.140, 0.150), borde3, lambda p: np.maximum(np.abs(rr(p, 0.86) - 0.131) - 0.009, np.abs(p[..., 1] - borde3(p)) - 0.006), 0)
    P.append(malla([(ssh, CASCO), (barboquejo, CORREAJE)], (-0.18, -0.03, -0.19), (0.18, 0.33, 0.2), 900))
    # Alemán: faldón que cubre orejas y nuca, y visera
    borde4 = lambda p: 0.163 - 0.062 * np.clip((0.045 - p[..., 2]) / 0.05, 0, 1)
    faldon = lambda p: np.maximum(np.maximum(np.abs(rr(p, 0.86) - (0.127 + np.clip(0.165 - p[..., 1], 0, 1) * 0.42)) - 0.008, borde4(p) - p[..., 1]), p[..., 1] - 0.185)
    stahl = lambda p: np.minimum(cupula((0, 0.168, 0), (0.127, 0.125, 0.149), lambda p: 0.165, faldon, 0)(p), np.maximum(np.maximum(np.abs(p[..., 1] - 0.160 + (p[..., 2] - 0.13) * 0.3) - 0.006, rr(p, 0.80) - 0.138), 0.05 - p[..., 2]))
    P.append(malla([(stahl, CASCO), (barboquejo, CORREAJE)], (-0.2, -0.03, -0.21), (0.2, 0.32, 0.22), 1100))

    # ---- Muslo (origen en la cadera, hacia abajo) con bolsillo lateral
    muslo = lambda p: une(capsula(p, (0, 0.03, 0), (0, -0.44, 0.005), 0.098, 0.070), elipse(p, (0, -0.43, 0.02), (0.068, 0.07, 0.068)), 0.05) + pliegues(p, (10, 12, 10), 0.011)
    bols = lambda p: np.maximum(capsula(p, (0, 0.0, 0), (0, -0.44, 0.005), 0.110, 0.083) + pliegues(p, k=0.004), caja(p, (0.1, -0.20, 0.0), (0.07, 0.085, 0.066), 0.01))
    P.append(malla([(muslo, PANTALON), (bols, BOLSILLO)], (-0.13, -0.53, -0.13), (0.14, 0.15, 0.13), 700))
    # ---- Pantorrilla con polaina o caña de bota
    pant = lambda p: capsula(p, (0, 0.0, 0.003), (0, -0.16, 0.0), 0.071, 0.074) + pliegues(p, (10, 22, 10), 0.012)
    polaina = lambda p: np.maximum(une(capsula(p, (0, -0.14, -0.006), (0, -0.40, 0), 0.066, 0.050), elipse(p, (0, -0.18, -0.02), (0.064, 0.10, 0.062)), 0.03) + pliegues(p, (4, 26, 4), 0.004), p[..., 1] + 0.125)
    P.append(malla([(pant, PANTALON), (polaina, POLAINA)], (-0.11, -0.47, -0.11), (0.11, 0.09, 0.11), 650))
    # ---- Bota (origen en el tobillo)
    empeine = lambda p: np.maximum(une(capsula(p, (0, 0.03, -0.012), (0, -0.03, -0.005), 0.052, 0.050), une(elipse(p, (0, -0.045, 0.06), (0.047, 0.045, 0.095)), elipse(p, (0, -0.05, 0.125), (0.050, 0.036, 0.055)), 0.03), 0.05), -0.068 - p[..., 1])
    suela = lambda p: np.maximum(caja(p, (0, -0.073, 0.055), (0.052, 0.014, 0.135), 0.012), np.hypot(p[..., 0] / 0.054, (p[..., 2] - 0.055) / 0.132) * 0.05 - 0.05)
    P.append(malla([(empeine, BOTA), (suela, SUELA)], (-0.08, -0.1, -0.1), (0.08, 0.1, 0.21), 600, 0.006))
    # ---- Brazo y antebrazo (hacia abajo)
    brazo = lambda p: capsula(p, (0, 0.0, 0), (0, -0.29, 0), 0.074, 0.060) + pliegues(p, (12, 16, 12), 0.010)
    P.append(malla([(brazo, GUERRERA)], (-0.1, -0.37, -0.1), (0.1, 0.1, 0.1), 420))
    ante = lambda p: capsula(p, (0, 0.0, 0), (0, -0.235, 0), 0.060, 0.046) + pliegues(p, (12, 18, 12), 0.009)
    puno = lambda p: np.maximum(np.hypot(p[..., 0], p[..., 2]) - 0.053, entre(p[..., 1], -0.262, -0.215)) + pliegues(p, k=0.002)
    P.append(malla([(ante, GUERRERA), (puno, BOLSILLO)], (-0.09, -0.29, -0.09), (0.09, 0.08, 0.09), 420))
    # ---- Mano cerrada: palma arriba (+Y hacia la muñeca), agarra a lo largo de Z
    def mano(p):
        d = elipse(p, (0.012, -0.045, 0), (0.020, 0.045, 0.043))
        d = une(d, capsula(p, (0, 0.03, 0), (0.006, -0.02, 0), 0.028, 0.026), 0.02)
        for k in range(4):
            z = -0.032 + k * 0.0205
            r = 0.0112 - 0.0008 * abs(k - 1.5)
            for a, b in (((0.014, -0.085, z), (-0.024, -0.098, z)), ((-0.024, -0.098, z), (-0.044, -0.074, z)), ((-0.044, -0.074, z), (-0.036, -0.050, z))):
                d = une(d, capsula(p, a, b, r), 0.005)
        return une(d, une(capsula(p, (0.0, -0.02, 0.035), (-0.030, -0.040, 0.050), 0.014, 0.012), capsula(p, (-0.030, -0.040, 0.050), (-0.042, -0.058, 0.022), 0.012, 0.010), 0.006), 0.012)
    P.append(malla([(mano, PIEL)], (-0.08, -0.13, -0.08), (0.07, 0.08, 0.09), 700, 0.0042))
    return P


def main():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "wb") as f:
        P = piezas()
        f.write(struct.pack("<H", len(P)))
        for k, (v, n, o, r, t) in enumerate(P):
            print(f"pieza {k}: {len(v)} vértices, {len(t)} caras")
            f.write(struct.pack("<HI", len(v), t.size))
            f.write(np.round(v * 20000).astype("<i2").tobytes())
            f.write(np.round(n * 127).astype("i1").tobytes())
            f.write(np.round(np.clip(o, 0, 1) * 255).astype("u1").tobytes())
            f.write(r.astype("u1").tobytes())
            f.write(t.astype("<u2").tobytes())


if __name__ == "__main__":
    main()
