#!/usr/bin/env python3
"""Esculpe y pinta los soldados de cada ejército.

El cuerpo, los brazos, las piernas y las mochilas salen de las láminas dibujadas
(`laminas.py`). Cada una de las
demás piezas (cabeza, casco, bota, mano…) es una suma de formas sencillas con
pliegues de tela, convertida en malla. Después se despliega y cada punto de su
textura se pinta mirando la forma original: color, tinta en los bordes, pliegues
en sombra, costuras, hebillas, la cara… El juego coloca y mueve las piezas
(`figura::soldier`).
  assets/figuras/soldado.bin   mallas
  assets/texturas/soldados.jpg  textura (un cuadrante por ejército)
Uso: python3 tools/figuras.py   (numpy, opencv, scikit-image, fast_simplification, xatlas)
"""
import os
import struct
import sys
import cv2
import numpy as np
import xatlas
from skimage.measure import marching_cubes
import fast_simplification

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import laminas

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
LADO = 2048  # píxeles del cuadrante de cada ejército
HUECO = 1200  # parte del cuadrante para las piezas esculpidas; el resto, para las dibujadas
NACIONES = ["us", "uk", "ru", "de"]  # mismo orden que sim::nation

rng = np.random.default_rng(7)
_g = rng.random((32, 32, 32)).astype(np.float32)


def hexa(s):
    return np.array([int(s[k:k + 2], 16) for k in (0, 2, 4)], np.float32) / 255


# Colores por ejército, sacados de las láminas
COMUN = dict(piel="f0b886", pelo="2b1e1a", suela="2c211d", metal="8b8a84", acero="4b4d50", madera="8a5a33", blanco="e4dcc4", rojo="b13a28", negro="26221f", boca="8a4634")
PAL = {
    "us": dict(COMUN, guerrera="8a7947", camisa="6f6138", pantalon="857648", polaina="ab9661", bota="5a3f2e", correa="6e5031", funda="a18c55", mochila="9a8650", casco="5a5434", red="c0b07a", granada="5a5a34"),
    "uk": dict(COMUN, guerrera="98804e", camisa="7a6639", pantalon="947d4e", polaina="b09a66", bota="4c372b", correa="ab9562", funda="b19b67", mochila="a8935f", casco="80714a", red="463b24"),
    "ru": dict(COMUN, guerrera="917a48", camisa="6f5c36", pantalon="897448", polaina="3d3633", bota="3d3633", correa="744a2e", funda="83482c", mochila="8a7a50", casco="626a3a", piel_gorro="75706e", hombrera="a8432e", lona="b39c60"),
    "de": dict(COMUN, guerrera="6e6e59", camisa="504f42", pantalon="706f59", polaina="463933", bota="463933", correa="4e3a30", funda="43342d", mochila="7c6d4a", casco="5e6054", cuello="505443", hombrera="555644", lona="8c7748"),
}
for p in PAL.values():
    for k in p:
        p[k] = np.clip(hexa(p[k]) * (1.0 if k in ("piel", "blanco", "negro", "pelo", "red", "boca") else 1.10), 0, 1)


for p in PAL.values():
    p["piel"] = laminas.piel()
# El pelo y los ojos cambian con el ejército
for nac, pelo, ojo in (("us", "3a2a20", "6b4a2e"), ("uk", "6a4326", "5a7a4e"), ("ru", "4a3222", "6b4a2e"), ("de", "5c4029", "66757c")):
    PAL[nac].update(pelo=hexa(pelo), ojo=hexa(ojo))


# ---------------------------------------------------------------- Herramientas
def ruido(p, f=1.0):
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


def paso(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def V(*c):
    return np.stack(np.broadcast_arrays(*c), -1)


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


def entre(v, a, b):
    return np.maximum(a - v, v - b)


def espejo(p):
    return V(np.abs(p[..., 0]), p[..., 1], p[..., 2])


def seccion(p, ys, ax, az, n=2.4, c=0.0):
    """Cuerpo de sección ovalada que cambia con la altura."""
    y = p[..., 1]
    a, b = np.interp(y, ys, ax), np.interp(y, ys, az)
    q = ((np.abs(p[..., 0]) / a) ** n + (np.abs(p[..., 2] - c) / b) ** n) ** (1 / n)
    d = (q - 1) * np.minimum(a, b) * 0.9
    return np.maximum(d, np.maximum(ys[0] - y, y - ys[-1]))


def pliegue(p, fy, densidad=1.0, sesgo=0.10):
    """Pliegues de tela como trazos de pincel: 0 liso … 1 fondo del pliegue."""
    th = np.arctan2(p[..., 0], p[..., 2])
    y = p[..., 1]
    c, s = np.sin(th), np.cos(th)
    r = 0
    for k, (sg, f) in enumerate([(sesgo, 1.0), (-sesgo, 0.8)]):
        n = ruido(V(c * 1.15 + 5 * k, (y + sg * np.sin(th + k)) * fy * f, s * 1.15 + 3 * k) + 0.25 * ruido(p, 9)[..., None])
        ancho = 0.23 * paso(0.60 - 0.22 * densidad, 0.86 - 0.16 * densidad, ruido(V(c * 1.7 + 9 * k, y * 9, s * 1.7)))
        r = np.maximum(r, 1 - paso(0.6 * ancho, ancho + 1e-3, np.abs(2 * n - 1)))
    return r


class Parte:
    def __init__(self, f, region, tela=None, tinta=1.0):
        self.f, self.region, self.tinta = f, region, tinta
        # tela: función punto → pliegue (0..1), que hunde la forma y la sombrea
        self.tela = tela

    def __call__(self, p):
        d = self.f(p)
        return d + 0.005 * self.tela(p) if self.tela else d


# ---------------------------------------------------------------- Pintura
TX = 0.0014  # tamaño de un píxel en metros (se ajusta en cada pieza)


def trazo(d, w=0.0016):
    """Línea de tinta de semiancho w en torno a d = 0."""
    return 1 - paso(w, w + TX * 0.9, np.abs(d))


def dentro(d):
    return 1 - paso(-TX * 0.5, TX * 0.5, d)


def seg(x, y, a, b):
    """Distancia al segmento a-b en el plano."""
    a, b = np.array(a, float), np.array(b, float)
    q = V(x, y) - a
    d = b - a
    t = np.clip((q @ d) / (d @ d), 0, 1)
    return np.linalg.norm(q - t[..., None] * d, axis=-1)


def rect(x, y, cx, cy, hx, hy, r=0.004):
    qx, qy = np.abs(x - cx) - hx + r, np.abs(y - cy) - hy + r
    return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r


def estrella(x, y, R):
    a = np.arctan2(x, y)
    k = np.pi / 5
    a = np.abs((a + k) % (2 * k) - k)
    r = np.hypot(x, y)
    px, py = r * np.sin(a), r * np.cos(a)
    # Arista de la punta exterior al valle interior
    A, B = np.array([0, R]), np.array([np.sin(k), np.cos(k)]) * R * 0.40
    n = np.array([-(B - A)[1], (B - A)[0]])
    n /= np.linalg.norm(n)
    return (px - A[0]) * n[0] + (py - A[1]) * n[1]


class Lienzo:
    """Color de cada punto de la superficie y las capas que se le pintan."""

    def __init__(self, c):
        self.c = c.astype(np.float32).copy()
        self.tinta = np.zeros(len(c), np.float32)
        self.dibujo = np.zeros(len(c), np.float32)  # donde manda la lámina, que ya trae sus sombras

    def pinta(self, m, col):
        m = np.asarray(m, np.float32)[:, None]
        self.c = self.c * (1 - m) + np.asarray(col, np.float32) * m

    def tono(self, m, k):
        self.c *= (1 - np.asarray(m, np.float32) * (1 - k))[:, None]

    def linea(self, m, k=1.0):
        self.tinta = np.maximum(self.tinta, np.asarray(m, np.float32) * k)


def bolsillo(L, x, y, m, cx, cy, hx, hy, tapa=0.35, boton=True, col=None):
    """Bolsillo de parche con cartera y botón, visto de frente."""
    d = rect(x, y, cx, cy, hx, hy, 0.008)
    t = cy + hy * (1 - 2 * tapa)
    L.linea(trazo(d) * m)
    # Cartera en pico
    pico = t - 0.010 * (1 - np.abs(x - cx) / hx)
    L.linea(trazo(y - pico) * dentro(d) * m)
    L.tono(dentro(d) * paso(pico - 0.013, pico - 0.012, y) * (y < pico) * m, 0.74)
    if boton:
        b = np.hypot(x - cx, y - pico - 0.012)
        L.linea(trazo(b - 0.0055, 0.001) * m)
        L.pinta(dentro(b - 0.005) * m, col if col is not None else L.c.mean(0) * 0.8)


def hebilla(L, x, y, m, cx, cy, s, col):
    d = rect(x, y, cx, cy, s, s * 0.8, 0.003)
    L.pinta(dentro(np.abs(d) - 0.0022) * m, col)
    L.linea(trazo(np.abs(d) - 0.003, 0.0009) * m)


def manchas(L, p, m, claro=1.12, oscuro=0.82, k=1.0):
    """Barro y roces: motas sueltas de bordes netos."""
    a, b = ruido(p, 34), ruido(p, 95)
    g = ruido(p, 11)
    L.tono(paso(0.735, 0.75, a * 0.75 + g * 0.35 - 0.02) * m * k, oscuro)
    L.tono(paso(0.80, 0.82, b) * paso(0.45, 0.5, g) * m * k, oscuro)
    L.tono(paso(0.81, 0.83, ruido(p + 3.7, 80)) * paso(0.5, 0.55, 1 - g) * m * k, claro)


def letras(txt, x, y, alto):
    """Máscara de un texto centrado en el origen."""
    im = np.zeros((96, 320), np.uint8)
    (w, h), _ = cv2.getTextSize(txt, cv2.FONT_HERSHEY_TRIPLEX, 2.0, 5)
    cv2.putText(im, txt, (160 - w // 2, 48 + h // 2), cv2.FONT_HERSHEY_TRIPLEX, 2.0, 255, 5, cv2.LINE_AA)
    e = h / alto
    i, j = np.clip(48 - y * e, 0, 95).astype(int), np.clip(160 + x * e, 0, 319).astype(int)
    return im[i, j] / 255.0


# ---------------------------------------------------------------- Equipo a la espalda del alemán
def equipo_aleman():
    """Manta enrollada y bote de la máscara antigás, donde los pone la lámina."""
    manta = lambda p, r: capsula(p, (-0.04, 0.392, -0.175), (0.16, 0.392, -0.175), r)
    P = [Parte(lambda p: np.maximum(manta(p, 0.066), np.abs(p[..., 0] - 0.058) - 0.120), "lona"),
         Parte(lambda p: np.maximum(manta(p, 0.070), np.abs(np.abs(p[..., 0] - 0.058) - 0.050) - 0.010), "correa")]
    a, b = np.array([-0.082, 0.145, -0.170]), np.array([0.196, 0.250, -0.170])
    e = (b - a) / np.linalg.norm(b - a)
    def bote(p, r=0.060):
        t = (p - a) @ e
        return np.maximum(np.linalg.norm(p - a - t[..., None] * e, axis=-1) - r, entre(t, 0, np.linalg.norm(b - a)))
    P += [Parte(bote, "metal"), Parte(lambda p: np.maximum(bote(p, 0.064), np.minimum(entre((p - a) @ e, 0.0, 0.018), entre((p - a) @ e, 0.225, 0.250))), "metal")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        ro, an = np.hypot(y - 0.392, z + 0.175), np.arctan2(y - 0.392, z + 0.175) / (2 * np.pi)
        L.linea(trazo(((ro / 0.014 - an) % 1 - 0.5) * 0.014, 0.0014) * (np.abs(x - 0.058) > 0.112) * (reg == "lona"))
        L.tono((reg == "metal") * 1.0, 0.75)
        # Por detrás, el dibujo
        c, m = laminas.espalda("de", p)
        m = m * paso(0.25, 0.4, -n[:, 2])
        L.pinta(m, c)
        L.tinta *= 1 - m
        L.dibujo = m
    return P, pinta, (-0.16, 0.05, -0.26), (0.28, 0.48, -0.08), 700, 1.0


# ---------------------------------------------------------------- Cabeza
OREJA = (0.089, 0.124, -0.012)
DENS_CARA = 3.6
OJO = 0.150  # altura de los ojos: el resto de la cara se mide desde aquí

# Tres soldados por ejército. mandibula: ancho de la parte baja; ojos: lo abiertos
# que están; ceja: grosor; tez: tono de la piel; y lo que cada uno lleva en la cara
CARAS = {
    "us": [dict(pelo="2c2320", iris="3a2a22"),
           dict(pelo="6b4526", iris="4d6a78", mandibula=0.95, ojos=0.90, ceja=0.85, tez=(1.02, 1.03, 1.05), pecas=1),
           dict(pelo="211b1a", iris="35261f", ojos=0.80, ceja=1.2, tez=(0.90, 0.85, 0.80), barba=1)],
    "uk": [dict(pelo="5a3a24", iris="4c6044", ojos=0.92),
           dict(pelo="8a5228", iris="4d6a78", mandibula=0.94, ceja=0.9, tez=(1.02, 1.03, 1.06), pecas=1),
           dict(pelo="3a2a20", iris="3a2a22", ojos=0.80, ceja=1.1, tez=(0.96, 0.94, 0.92), bigote=1)],
    "ru": [dict(pelo="2c2320", iris="33251f"),
           dict(pelo="a9803f", iris="4f7186", mandibula=0.95, ceja=0.85, tez=(1.02, 1.02, 1.04)),
           dict(pelo="4a3222", iris="4a3a26", ojos=0.80, ceja=1.2, tez=(0.95, 0.91, 0.88), barba=1, cicatriz=1)],
    "de": [dict(pelo="2f2623", iris="47555c", ojos=0.88),
           dict(pelo="b08a4a", iris="557488", mandibula=0.95, ojos=0.95, ceja=0.85, tez=(1.02, 1.03, 1.06)),
           dict(pelo="3c2d24", iris="3a2a22", ojos=0.78, ceja=1.15, tez=(0.94, 0.90, 0.87), barba=1, tirita=1)],
}


def cara(p, j=1.0):
    """Cabeza de las láminas: frente recta, pómulo alto y mandíbula angulosa."""
    q = espejo(p)
    ys = [0.028, 0.036, 0.050, 0.072, 0.098, 0.125, 0.152, 0.180, 0.205]
    ax = np.array([0.021, 0.037, 0.054, 0.068, 0.0765, 0.0815, 0.0845, 0.0865, 0.086])
    ax = ax * np.interp(ys, [0.03, 0.15], [j ** 1.6, 1])
    fr = np.array([0.071, 0.083, 0.0875, 0.0875, 0.0885, 0.0890, 0.0865, 0.0895, 0.0885])
    at = np.array([0.036, 0.020, 0.000, -0.026, -0.052, -0.068, -0.082, -0.092, -0.096])
    d = seccion(p, ys, ax, (fr - at) / 2, 2.45, np.interp(p[..., 1], ys, (fr + at) / 2))
    d = une(d, elipse(p, (0, 0.190, -0.008), (0.088, 0.096, 0.101)), 0.030)
    d = une(d, elipse(p, (0, 0.044, 0.070), (0.022, 0.014, 0.0185)), 0.020)
    d = une(d, elipse(q, (0.036, 0.177, 0.079), (0.030, 0.007, 0.010)), 0.016)
    d = une(d, capsula(p, (0, 0.152, 0.0850), (0, 0.1150, 0.1005), 0.0045, 0.0072), 0.013)
    d = une(d, elipse(p, (0, 0.0745, 0.0835), (0.021, 0.0075, 0.0075)), 0.012)
    d = une(d, elipse(q, OREJA, (0.009, 0.029, 0.018)), 0.006)
    return une(d, capsula(p, (0, -0.07, -0.016), (0, 0.09, -0.008), 0.057, 0.050), 0.026)


def pincelada(a, y, puntos, m=1.0):
    """Distancia a un trazo de grosor variable: puntos (a, y, semigrosor)."""
    d = 1.0
    for (a0, y0, r0), (a1, y1, r1) in zip(puntos, puntos[1:]):
        t = np.clip(((a - a0) * (a1 - a0) + (y - y0) * (y1 - y0)) / ((a1 - a0) ** 2 + (y1 - y0) ** 2), 0, 1)
        d = np.minimum(d, np.hypot(a - a0 - t * (a1 - a0), y - y0 - t * (y1 - y0)) - m * (r0 + t * (r1 - r0)))
    return d


def cabeza(nac, grito=False, quien=0):
    c = CARAS[nac][quien]
    P = [Parte(lambda p: cara(p, c.get("mandibula", 1.0)), "piel")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        a = np.abs(x)
        v = y - OJO
        de_frente = paso(0.0, 0.03, z)
        piel = pal["piel"] * np.array(c.get("tez", (1, 1, 1)), np.float32)
        cabello = hexa(c["pelo"])
        # Las cejas de los rubios, más oscuras que el pelo: si no, la cara se queda sin gesto
        cejas = cabello * min(0.8, 0.20 / cabello.mean())
        L.pinta(np.ones(len(x)), piel)
        # Pelo: flequillo en mechones grandes, patillas y nuca
        th, giro = np.arctan2(a, z), np.arctan2(x, z) + 0.37 * quien
        w = giro * 3.4 + 0.35 * np.sin(giro * 7 + quien)
        dien = 1 - (w % 1)  # diente de sierra: mechones echados hacia un lado
        raya = np.interp(th, [0, 0.45, 0.80, 0.98, 1.10, 1.32, 1.50, 1.80, 2.2, 3.2], [0.180, 0.181, 0.179, 0.160, 0.122, 0.112, 0.160, 0.150, 0.096, 0.080]) + np.interp(th, [0, 0.7, 1.0, 1.4, 3.2], [0.022, 0.020, 0.012, 0.012, 0.018]) * dien
        oreja = elipse(espejo(p), OREJA, (0.012, 0.032, 0.021)) < 0
        pelo = dentro(raya - y) * ~oreja
        s = 1 - pelo
        # Sombra plana y cálida: la del casco en la frente y la de la mandíbula en el cuello
        sombra = piel * np.array([0.88, 0.81, 0.79], np.float32)
        L.pinta(dentro(0.008 - 0.16 * np.clip(a - 0.012, 0, 1) - v) * s, sombra)
        L.pinta(dentro(np.maximum(a - 0.120, 0.0655 + 0.12 * np.clip(0.150 - y, 0, 1) - a)) * dentro(0.060 - y) * (z > 0.0) * s, sombra)
        L.pinta(dentro(y - np.interp(z, [-0.03, 0.01, 0.045, 0.060], [0.098, 0.066, 0.038, 0.030])) * dentro(np.maximum(z - 0.062, -0.026 - 0.5 * np.clip(y, -1, 0.05) - z)) * s, sombra)
        if c.get("barba"):
            # Barba de tres días
            m = np.maximum(y - np.interp(a, [0, 0.012, 0.030, 0.060, 0.080], [0.100, 0.099, 0.070, 0.086, 0.118]), 0.026 - y)
            m = dentro(m) * paso(-0.045, -0.02, z) * s * ~oreja
            L.pinta(m * 0.30, cabello)
        L.pinta(pelo, cabello)
        L.pinta(pelo * paso(0.62, 0.65, ruido(V(giro * 11, y * 10, 0 * y))), np.minimum(cabello * 1.45 + 0.02, 1))
        L.linea(trazo(raya - y, 0.0007) * ~oreja * 0.6)

        # Ojos: anchos, de párpado grueso, con el iris oscuro y alto
        u, k = a - 0.0425, c.get("ojos", 1.0) * (1.06 if grito else 1.0)
        t = np.clip(u / 0.0178, -1, 1)
        arriba = (0.0124 * k) * (1 - np.abs(t) ** 2.6) + 0.0010 * t
        abajo = -0.0122 * (1 - np.abs(t) ** 2.4)
        en = dentro(np.maximum(v - arriba, abajo - v)) * dentro(np.abs(u) - 0.0178) * de_frente
        L.pinta(en, hexa("fbf6ee"))
        L.pinta(en * dentro(arriba - 0.0034 - v), hexa("cfc2bb"))
        iris = dentro((np.hypot((u + 0.0008) / 0.0088, (v + 0.0004) / 0.0118) - 1) * 0.009) * en
        color = hexa(c["iris"])
        L.pinta(iris, color * 0.42)
        L.pinta(iris * dentro(np.hypot((u + 0.0008) / 0.0062, (v + 0.0062) / 0.0046) * 0.005 - 0.005), color * 1.15)
        L.pinta(iris * dentro((np.hypot((u + 0.0008) / 0.0044, (v - 0.0004) / 0.0066) - 1) * 0.005), hexa("120d0c"))
        brillo = np.hypot((x - np.sign(x) * 0.0417 + 0.0018) / 0.85, v - 0.0046)
        L.pinta(iris * dentro(brillo - 0.0026), hexa("ffffff"))
        # Pestaña, más gruesa hacia fuera y con su rabillo
        parpado = pincelada(u, v, [(q, 0.0124 * k * (1 - abs(q / 0.0178) ** 2.6) + 0.056 * q + 0.0004, r) for q, r in ((-0.0178, 0.0006), (-0.0150, 0.0010), (-0.0100, 0.0014), (0, 0.0017), (0.0100, 0.0019), (0.0150, 0.0020), (0.0178, 0.0018))] + [(0.0212, -0.0022, 0.0006)])
        L.linea(dentro(parpado) * de_frente)
        L.linea(trazo(v - abajo, 0.0005) * dentro(np.abs(u - 0.001) - 0.0105) * de_frente * 0.7)
        # Cejas: gruesas, caídas hacia la nariz
        baja = 0.0030 if grito else 0.0
        ceja = pincelada(a, v, [(0.0185, 0.0150 - baja, 0.0012), (0.0300, 0.0190 - baja, 0.0036), (0.0480, 0.0238 - baja * 0.5, 0.0040), (0.0620, 0.0255, 0.0032), (0.0740, 0.0195, 0.0006)], c.get("ceja", 1.0))
        L.pinta(dentro(ceja) * de_frente, cejas)
        if grito:
            for q in (-1, 1):
                L.linea(trazo(seg(x, v, (q * 0.0075, 0.022), (q * 0.0050, 0.012)), 0.0006) * de_frente * 0.8)
        # Nariz: caballete a un lado y los dos orificios
        L.pinta(dentro(np.maximum(np.maximum(v + 0.006, -0.0385 - v), np.maximum(0.0030 - x, x - 0.0040 - (-0.006 - v) * 0.22))) * (z > 0.05) * 0.6, sombra)
        L.linea(dentro(pincelada(x, v, [(0.0030, -0.0175, 0.0003), (0.0026, -0.0270, 0.0007), (0.0058, -0.0335, 0.0004)])) * de_frente * 0.55)
        for q in (-0.0052, 0.0058):
            L.linea(dentro((np.hypot((x - q) / 0.0017, (v + 0.0400) / 0.0012) - 1) * 0.0013) * de_frente * 0.9)
        # Boca
        if grito:
            g = v + 0.0760
            d = (np.hypot(x / np.where(g > 0, 0.0225, 0.0225 + 0.12 * g), g / np.where(g > 0, 0.0145, 0.0235)) - 1) * 0.016
            m = dentro(d) * de_frente
            L.pinta(m, hexa("4e1f1d"))
            L.pinta(m * dentro(0.0068 - g), hexa("fbf6ee"))
            L.pinta(m * dentro((np.hypot(x / 0.0150, (g + 0.0190) / 0.0105) - 1) * 0.01), hexa("d0705f"))
            L.linea(trazo(d, 0.0010) * de_frente)
            for q in (-1, 1):
                L.linea(trazo(seg(x, v, (q * 0.0225, -0.052), (q * 0.0300, -0.068)), 0.0005) * de_frente * 0.6)
        else:
            L.linea(dentro(pincelada(x, v, [(-0.0215, -0.0772, 0.0004), (-0.012, -0.0750, 0.0009), (0.004, -0.0743, 0.0009), (0.014, -0.0750, 0.0008), (0.0215, -0.0768, 0.0004)])) * de_frente)
            L.linea(trazo(v + 0.0870 + 8 * x ** 2, 0.0005) * dentro(a - 0.0065) * de_frente * 0.6)
        # Lo de cada uno
        if c.get("bigote"):
            d = pincelada(a, v, [(0.0, -0.0610, 0.0030), (0.0110, -0.0622, 0.0048), (0.0220, -0.0650, 0.0024), (0.0280, -0.0655, 0.0004)])
            L.pinta(dentro(d) * de_frente, cabello)
            L.linea(trazo(d, 0.0005) * de_frente * 0.7)
        if c.get("pecas"):
            f = V((x + 0.0021 * np.sin(y * 900)) / 0.0072, (y + 0.0017 * np.sin(x * 800)) / 0.0062)
            e = np.linalg.norm((f % 1) - 0.5, axis=-1) * 0.0066
            L.pinta(dentro(e - 0.0011) * dentro((np.hypot((a - 0.036) / 0.020, (v + 0.030) / 0.0095) - 1) * 0.01) * de_frente * 0.5, piel * np.array([0.72, 0.52, 0.42], np.float32))
        if c.get("cicatriz"):
            L.pinta(dentro(pincelada(x, v, [(0.050, -0.016, 0.0004), (0.044, -0.035, 0.0011), (0.040, -0.052, 0.0003)])) * de_frente, piel * np.array([0.80, 0.52, 0.46], np.float32))
        if c.get("tirita"):
            e = (x + 0.050) * 0.94 + (v + 0.032) * 0.34, (v + 0.032) * 0.94 - (x + 0.050) * 0.34
            d = rect(*e, 0, 0, 0.0125, 0.0050, 0.003)
            L.pinta(dentro(d) * de_frente, hexa("ead9bd"))
            L.linea(np.maximum(trazo(d, 0.0005), trazo(np.abs(e[0]) - 0.0045, 0.0003) * dentro(d)) * de_frente * 0.8)
        # Oreja
        hy, hz = y - OREJA[1], z - OREJA[2]
        L.pinta(dentro(np.hypot(hy / 1.7, hz - 0.003) - 0.0080) * oreja, sombra)
        L.linea(trazo(np.hypot(hy / 1.75, hz + 0.001) - 0.0110, 0.0007) * (hz < 0.006 + hy * 0.3) * oreja)
        L.linea(trazo(seg(hy, hz, (0.006, 0.005), (-0.010, -0.002)), 0.0007) * oreja)
        L.linea(trazo(elipse(espejo(p), OREJA, (0.012, 0.032, 0.021)), 0.0007) * (z < 0.004) * s * 0.7)
        L.dibujo = np.ones(len(x), np.float32)
    return P, pinta, (-0.12, -0.05, -0.13), (0.12, 0.30, 0.14), 2000, DENS_CARA


# ---------------------------------------------------------------- Cascos y gorros
# Semiancho, semifondo y alto de la cúpula; altura del ecuador, faldón, vuelo del
# ala a los lados, delante y detrás, e inclinación hacia la nuca (grados)
CASCOS = {
    "us": (0.115, 0.136, 0.116, 0.202, 0.036, 0.011, 0.022, 0.012, 11),
    "uk": (0.117, 0.136, 0.106, 0.202, 0.030, 0.020, 0.020, 0.018, 9),
    "ru": (0.113, 0.135, 0.120, 0.201, 0.034, 0.010, 0.017, 0.010, 10),
    "de": (0.113, 0.135, 0.112, 0.202, 0.026, 0.024, 0.021, 0.030, 3),
}


def casco(nac, gorro=""):
    correa = lambda p: np.maximum(np.abs(cara(p) - 0.0030) - 0.0042, np.maximum(np.abs(p[..., 2] - 0.026 - (0.16 - p[..., 1]) * 0.30) - 0.0065, np.maximum(p[..., 1] - 0.20, 0.012 - p[..., 1])))
    if gorro == "pilotka":
        # Gorra de tela, en cuña
        cuna = lambda p, k=0.0: seccion(p + V(0 * p[..., 0], -0.10 * p[..., 2] - 0.019, 0 * p[..., 0]), [0.166, 0.195, 0.255, 0.306], np.array([0.093, 0.095, 0.066, 0.007]) + k, np.array([0.107, 0.113, 0.118, 0.088]) + k, 2.0, -0.006)
        vuelta = lambda p: np.maximum(cuna(p, 0.005), p[..., 1] - 0.10 * p[..., 2] - 0.266 + 0.42 * np.abs(p[..., 2]))
        P = [Parte(cuna, "guerrera", lambda p: pliegue(p, 14, 0.5, 0.05)), Parte(vuelta, "guerrera")]
    elif gorro:
        # Ushanka: copa, frontal y orejeras mullidas de piel
        pelo = lambda p: -0.005 * ruido(p, 55) - 0.003 * ruido(p, 120)
        def rosca(p, yc, alto, gordo):
            r = np.hypot(p[..., 0] / 0.106, (p[..., 2] + 0.004) / 0.118) * 0.112
            return np.hypot(np.maximum(np.abs(r - 0.108) - 0.004, 0), np.maximum(np.abs(p[..., 1] - yc) - alto, 0)) - gordo
        copa = lambda p: np.maximum(elipse(p, (0, 0.215, -0.006), (0.108, 0.106, 0.120)), 0.19 - p[..., 1]) + 0.5 * pelo(p)
        frente = lambda p: np.maximum(rosca(p, 0.228, 0.022, 0.017), 0.040 - p[..., 2]) + pelo(p)
        lado = lambda p: np.maximum(rosca(p, 0.190 - 0.10 * np.clip(-p[..., 2], 0, 1), 0.052, 0.013), p[..., 2] - 0.050) + pelo(p)
        P = [Parte(copa, "piel_gorro"), Parte(frente, "piel_gorro"), Parte(lado, "piel_gorro")]
    else:
        ax, az, alto, y0, falda, lados, delante, detras, gira = CASCOS[nac]
        cg, sg = np.cos(np.radians(gira)), np.sin(np.radians(gira))

        def recto(p):
            """Del soldado al casco sin inclinar."""
            y, z = p[..., 1] - 0.17, p[..., 2]
            return V(p[..., 0], y * cg - z * sg + 0.17, y * sg + z * cg)

        def largo(q):
            # El alemán baja en escalón por las sienes hasta cubrir orejas y nuca
            return falda + (0.050 * paso(0.070, 0.022, q[..., 2]) if nac == "de" else 0.0)

        def cupula(q, k):
            c = q[..., 2] / np.maximum(np.hypot(q[..., 0], q[..., 2]), 1e-6)
            vuelo = lados + np.where(c > 0, (delante - lados) * c ** 2, (detras - lados) * c ** 2)
            t = np.clip((y0 - q[..., 1]) / largo(q), 0, 1)
            pared = (np.hypot(q[..., 0] / ax, q[..., 2] / az) - 1) * ax - vuelo * t ** 1.7 + k
            return np.where(q[..., 1] > y0, elipse(q, (0, y0, 0), (ax - k, alto - k, az - k)), pared * 0.93)

        def f(p):
            q = recto(p)
            return np.maximum(np.maximum(cupula(q, 0.0), -cupula(q, 0.009)), y0 - largo(q) - q[..., 1])
        P = [Parte(f, "casco"), Parte(correa, "correa")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        if gorro == "pilotka":
            m = (z > 0.06) * 1.0
            d = estrella(x, y - 0.232, 0.016)
            L.pinta(dentro(d) * m, pal["rojo"] * 1.12)
            L.linea(trazo(d, 0.0011) * m)
            L.linea(trazo(x, 0.0011) * (y > 0.252))
            return
        if gorro:
            # Mechones cortos de piel
            r = ruido(p * np.array([75, 38, 75]) + 1.5 * ruido(p, 30)[:, None])
            L.tono(paso(0.66, 0.70, r), 0.80)
            L.tono(paso(0.72, 0.75, ruido(p * np.array([80, 40, 80]) + 7)), 1.14)
            m = (z > 0.08) * 1.0
            d = estrella(x, y - 0.230, 0.022)
            L.pinta(dentro(d) * m, pal["rojo"] * 1.12)
            L.linea(trazo(d, 0.0013) * m)
            t = (np.arctan2(x, y - 0.230) + np.pi / 5) % (2 * np.pi / 5) - np.pi / 5
            L.tono(dentro(d) * m * (t > 0), 0.78)
            return
        k = reg == "casco"
        q = recto(p)
        cen = np.array((0, y0 - 0.02, 0))
        fuera = k * paso(-0.1, 0.1, np.einsum("ij,ij->i", p - cen, n) * 12)
        borde = q[:, 1] - y0 + largo(q)
        L.tono(k * (1 - fuera), 0.42)
        # Medio tono sobre el ala y canto claro
        L.tono(fuera * dentro(borde - 0.020 - 0.006 * np.sin(np.arctan2(x, z) * 3 + 1)), 0.84)
        if nac in ("us", "uk"):
            # Red de camuflaje: cuadrícula echada sobre la cúpula y algo torcida
            s = np.arccos(np.clip((q[:, 1] - y0) / alto, 0, 1)) * 0.120 + np.clip(y0 - q[:, 1], 0, 1)
            r = np.maximum(np.hypot(x, q[:, 2]), 1e-6)
            g = np.stack([s * x / r, s * q[:, 2] / r], -1)
            w = np.stack([ruido(p, 26), ruido(p + 5, 26)], -1) - 0.5
            g = (g @ np.array([[0.77, -0.64], [0.64, 0.77]]) + 0.016 * w) / (0.0235 if nac == "us" else 0.0185)
            h = np.abs((g + 0.5) % 1 - 0.5).min(-1) * 0.02
            h2 = np.abs((g + 0.43) % 1 - 0.5).min(-1) * 0.02
            L.tono(dentro(h2 - 0.0016) * fuera, 0.62)
            L.pinta(dentro(h - 0.0011) * fuera * (0.95 if nac == "us" else 0.7), pal["red"] if nac == "us" else pal["casco"] * 1.45)
            L.tono(paso(0.62, 0.65, ruido(p, 30)) * fuera * dentro(0.0011 - h), 0.86)
        else:
            L.tono(paso(0.74, 0.76, ruido(p, 60)) * fuera * 0.6, 1.14)
        if nac == "ru":
            m = (z > 0.06) * fuera
            d = estrella(x, y - 0.238, 0.019)
            L.pinta(dentro(d) * m, pal["rojo"] * 1.12)
            L.linea(trazo(d, 0.0011) * m)
        if nac == "de":
            # Remaches y respiradero
            for cy, cz in ((0.222, 0.030), (0.212, 0.044), (0.212, -0.085)):
                d = np.hypot(q[:, 1] - cy, q[:, 2] - cz) - 0.0036
                L.tono(dentro(d) * fuera, 1.25)
                L.linea(trazo(d, 0.0008) * fuera)
        L.linea(trazo(borde - 0.0055, 0.0006) * fuera * 0.8)
        L.tono(dentro(borde - 0.0050) * fuera, 1.45)
        L.dibujo = np.maximum(L.dibujo, k * 1.0)
    return P, pinta, (-0.19, -0.02, -0.19), (0.19, 0.35, 0.20), 1500, 1.35


# ---------------------------------------------------------------- Extremidades
def bota(nac):
    empeine = lambda p: np.maximum(une(capsula(p, (0, 0.05, -0.014), (0, -0.03, -0.010), 0.050, 0.050), une(elipse(p, (0, -0.040, 0.055), (0.047, 0.046, 0.095)), elipse(p, (0, -0.044, 0.125), (0.052, 0.040, 0.058)), 0.03), 0.05), np.maximum(-0.068 - p[..., 1], p[..., 1] - 0.06))
    def suela(p):
        z = p[..., 2]
        w = np.interp(z, [-0.08, -0.03, 0.03, 0.12, 0.19], [0.040, 0.046, 0.043, 0.058, 0.040])
        return np.maximum(np.maximum(np.abs(p[..., 0]) - w, entre(z, -0.072, 0.188 - 0.5 * np.clip(np.abs(p[..., 0]) - 0.02, 0, 1))), np.maximum(entre(p[..., 1], -0.092, -0.064), np.where(entre(z, -0.005, 0.03) < 0, -0.080 - p[..., 1], -1)))
    P = [Parte(empeine, "bota"), Parte(suela, "suela")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        b = (reg == "bota") * 1.0
        L.linea(trazo(z - 0.120 - 0.0 * x + 0.25 * np.abs(x), 0.0013) * b * (y > -0.062))
        L.linea(trazo(z + 0.018 - y * 0.2, 0.0012) * b)
        if nac in ("us", "uk"):
            m = b * (n[:, 1] > 0.05) * (z > 0.0) * (z < 0.105)
            for k in np.arange(0.012, 0.10, 0.017):
                L.linea(np.maximum(trazo(seg(x, z, (-0.017, k), (0.017, k + 0.010)), 0.0016), trazo(seg(x, z, (0.017, k), (-0.017, k + 0.010)), 0.0016)) * m)
            L.linea(trazo(np.abs(x) - 0.023, 0.0010) * m)
        L.tono(b * paso(0.58, 0.61, ruido(p * np.array([14, 20, 26]))) * (n[:, 1] > -0.1), 1.35)
        L.tono(b * paso(0.64, 0.66, ruido(p + 2, 30)), 0.72)
        s = (reg == "suela") * 1.0
        L.linea(trazo(((z / 0.014) % 1 - 0.5) * 0.014, 0.0014) * s * (y < -0.082))
        manchas(L, p, b, 1.35, 0.8)
    return P, pinta, (-0.08, -0.10, -0.09), (0.08, 0.075, 0.21), 560, 1.1


def mano(nac):
    """Mano cerrada: palma arriba (+Y hacia la muñeca), agarra a lo largo de Z."""
    def palma(p):
        d = elipse(p, (0.012, -0.045, 0), (0.021, 0.046, 0.043))
        d = une(d, capsula(p, (0, 0.030, 0), (0.006, -0.02, 0), 0.029, 0.027), 0.02)
        # Relleno del puño: sin él se ve un hueco negro entre los dedos y el pulgar
        return une(d, capsula(p, (-0.018, -0.062, -0.030), (-0.018, -0.062, 0.030), 0.019), 0.006)
    def dedo(k):
        z = -0.032 + k * 0.0208
        r = 0.0116 - 0.0008 * abs(k - 1.5)
        def f(p):
            d = 1
            for a, b in (((0.016, -0.070, z), (0.012, -0.087, z)), ((0.012, -0.087, z), (-0.024, -0.098, z)), ((-0.024, -0.098, z), (-0.044, -0.074, z)), ((-0.044, -0.074, z), (-0.036, -0.050, z))):
                d = une(d, capsula(p, a, b, r), 0.004)
            return d
        return f
    pulgar = lambda p: une(capsula(p, (0.0, -0.02, 0.034), (-0.030, -0.040, 0.050), 0.0145, 0.0125), capsula(p, (-0.030, -0.040, 0.050), (-0.042, -0.058, 0.022), 0.0125, 0.0105), 0.006)
    P = [Parte(palma, "piel", tinta=0.35)] + [Parte(dedo(k), "piel", tinta=0.8) for k in range(4)] + [Parte(pulgar, "piel", tinta=0.8)]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        # Nudillos y uña del pulgar
        L.linea(trazo(np.hypot(x + 0.024, y + 0.100) - 0.0105, 0.0007) * (y < -0.098) * 0.5)
        d = np.hypot((z - 0.024) * 0.9, y + 0.060)
        m = (x < -0.045) * (z > 0.012)
        L.pinta(dentro(d - 0.0062) * m, pal["piel"] * 1.08)
        L.linea(trazo(d - 0.0066, 0.0006) * m * 0.7)
    return P, pinta, (-0.08, -0.13, -0.08), (0.07, 0.08, 0.09), 1100, 2.0


def apoyo(nac):
    """Mano izquierda que sostiene el arma desde abajo, con la palma hacia arriba.

    El origen es el centro del guardamanos; X derecha, Y arriba, Z la boca.
    """
    def palma(p):
        d = elipse(p, (-0.002, -0.0405, -0.006), (0.034, 0.0165, 0.044))
        d = une(d, elipse(p, (-0.020, -0.040, -0.028), (0.020, 0.020, 0.030)), 0.018)  # base del pulgar
        return une(d, capsula(p, (-0.012, -0.045, -0.035), (-0.036, -0.068, -0.110), 0.0265, 0.0275), 0.022)
    def dedo(k):
        # Índice delante, meñique detrás
        z = 0.031 - k * 0.0205
        r = [0.0104, 0.0108, 0.0102, 0.0090][k]
        alto = [0.010, 0.016, 0.012, 0.002][k]
        pts = [(0.012, -0.042, z), (0.034, -0.032, z), (0.0365, -0.008, z + 0.002), (0.030, alto, z + 0.003)]
        def f(p):
            d = capsula(p, pts[0], pts[1], r + 0.001, r)
            for a, b in zip(pts[1:], pts[2:]):
                d = une(d, capsula(p, a, b, r, r - 0.0008), 0.004)
            return d
        return f
    pulgar = lambda p: une(capsula(p, (-0.024, -0.034, -0.018), (-0.0365, -0.012, 0.004), 0.0145, 0.0122), capsula(p, (-0.0365, -0.012, 0.004), (-0.0345, 0.004, 0.030), 0.0120, 0.0098), 0.008)
    P = [Parte(palma, "piel", tinta=0.35)] + [Parte(dedo(k), "piel") for k in range(4)] + [Parte(pulgar, "piel", tinta=0.8)]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        # Uña y nudillo del pulgar
        m = (x < -0.036) * 1.0
        d = np.hypot((y - 0.002) * 1.25, (z - 0.030) * 0.85) - 0.0062
        L.pinta(dentro(d) * m, pal["piel"] * 1.10)
        L.linea(trazo(d, 0.0006) * m * 0.8)
        for k in (0.003, 0.0065):
            L.linea(trazo((z - k) + 0.5 * (y + 0.012), 0.0006) * m * dentro(np.abs(y + 0.010) - 0.007) * 0.7)
        # Pliegue de la muñeca
        L.linea(trazo(z + 0.068 + 0.3 * x, 0.0007) * (x < -0.02) * 0.6)
    return P, pinta, (-0.075, -0.105, -0.145), (0.055, 0.035, 0.055), 1300, 2.0


# ---------------------------------------------------------------- Malla y pintura
def malla(P, lo, hi, caras, paso_):
    lo, hi = np.array(lo, float), np.array(hi, float)
    n = np.ceil((hi - lo) / paso_).astype(int) + 1
    g = np.stack(np.meshgrid(*[lo[k] + paso_ * np.arange(n[k]) for k in range(3)], indexing="ij"), -1)
    v, f, _, _ = marching_cubes(np.min([q(g) for q in P], 0), 0, spacing=(paso_,) * 3)
    v = (v + lo).astype(np.float32)
    if len(f) > caras:
        v, f = fast_simplification.simplify(v, f.astype(np.int32), 1 - caras / len(f), agg=3)
    # La luz del juego sigue la forma sin arrugas: las arrugas ya van pintadas
    nor = normal([q.f for q in P], v, 0.006)
    a, b, c = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
    mal = (np.cross(b - a, c - a) * nor[f].mean(1)).sum(1) < 0
    f[mal] = f[mal][:, ::-1]
    return v.astype(np.float32), f.astype(np.uint32), nor.astype(np.float32)


def normal(P, v, e=0.003):
    s = lambda p: np.min([q(p) for q in P], 0)
    g = np.stack([s(v + e * np.eye(3)[k]) - s(v - e * np.eye(3)[k]) for k in range(3)], -1)
    return g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-6)


def colorea(P, pinta, p, nl, pal, tx):
    """Color de los puntos `p` de la malla (con normal `nl`), ya sobre la forma."""
    global TX
    TX = tx
    for _ in range(3):
        d = np.min([q(p) for q in P], 0)
        p = p - normal(P, p, 0.0015) * np.clip(d, -0.01, 0.01)[:, None]
    n = normal(P, p, 0.002)
    campo = np.stack([q(p) for q in P])
    k = campo.argmin(0)
    reg = np.array([q.region for q in P])[k]
    L = Lienzo(np.stack([pal.get(r, pal["negro"]) for r in reg]))
    # Pliegues: trazo oscuro y, en lo más hondo, otro más
    for j, q in enumerate(P):
        if q.tela:
            m = (k == j) * 1.0
            w = q.tela(p) * 1.0
            L.tono(paso(0.30, 0.45, w) * m, 0.74)
            L.tono(paso(0.90, 0.98, w) * m, 0.80)
    pinta(L, p, n, reg, pal)
    # Sombra plana en los rincones y en lo que mira hacia abajo
    occ = sum(np.clip(np.min([q(p + n * h) for q in P], 0) / h, 0, 1) for h in (0.008, 0.02, 0.04)) / 3
    libre = 1 - L.dibujo
    L.tono((1 - paso(0.60, 0.66, occ)) * libre, 0.72)
    # En la piel basta un tono: con dos, los huecos entre dedos salen negros
    L.tono((1 - paso(0.38, 0.44, occ)) * (reg != "piel") * libre, 0.72)
    L.tono(paso(0.45, 0.5, -n[:, 1]) * libre, 0.84)
    # Tinta donde una parte toca con otra
    if len(P) > 1:
        otra = campo.copy()
        otra[k, np.arange(len(p))] = 9
        fuerza = np.array([q.tinta for q in P])[k]
        L.linea((1 - paso(0.0020, 0.0020 + tx, otra.min(0))) * fuerza)
    t = L.tinta[:, None]
    c = np.clip(L.c, 0, 1)
    return c * (1 - t) + (c * 0.16 + np.array([0.035, 0.025, 0.022], np.float32)) * t


def coloca(tiras):
    """Reparte rectángulos (pieza, mitad, ancho, alto) en la L que dejan las
    piezas esculpidas. None si no caben."""
    zonas = [[HUECO + 4, 4, LADO, LADO], [4, HUECO + 4, HUECO, LADO]]  # x, y, x1, y1
    sitio = {}
    for i, m, w, h in tiras:
        z = next((z for z in zonas if z[0] + w + 4 <= z[2] and z[1] + h + 4 <= z[3]), None)
        if z is None:
            return None
        x, y = z[:2]
        sitio[i, m] = (x, y, w, h)
        # Lo que queda a la derecha y debajo
        zonas += [[x + w + 6, y, z[2], y + h], [x, y + h + 6, z[2], z[3]]]
        zonas.remove(z)
        zonas.sort(key=lambda q: (q[2] - q[0]) * (q[3] - q[1]))
    return sitio


def ejercito(nac):
    pal = PAL[nac]
    dib = laminas.cuerpo(nac)
    orden = [dib["torso"], dib.get("mochila") or equipo_aleman(), cabeza(nac), casco(nac), dib["pierna"], bota(nac), dib["brazo"], mano(nac)]
    orden += [cabeza(nac, True), apoyo(nac)]
    orden += {"ru": lambda: [casco(nac, "ushanka"), casco(nac, "pilotka"), laminas.abrigo(nac)], "de": lambda: [laminas.abrigo(nac)], "us": lambda: [None]}.get(nac, list)()
    # Las otras dos caras, al final: tranquila y gritando
    orden += [cabeza(nac, g, q) for q in (1, 2) for g in (False, True)]
    piezas = [q for q in orden if isinstance(q, tuple)]
    at = xatlas.Atlas()
    mallas = []
    for P, pinta, lo, hi, caras, dens in piezas:
        v, f, n = malla(P, lo, hi, caras, 0.0045 if dens >= 1.6 else 0.0065)
        mallas.append((v, f, n))
        if dens == DENS_CARA:
            # Para repartir la textura, la nuca y el cráneo cuentan como pequeños: los
            # píxeles, a la cara. La pintura sale de la forma de verdad, así que no se deforma
            k = 0.32 + 0.68 * paso(-0.005, 0.045, v[:, 2]) * paso(0.235, 0.205, v[:, 1])
            c = np.array([0, 0.12, 0.02])
            at.add_mesh(((v - c) * k[:, None] * dens).astype(np.float32), f)
            continue
        at.add_mesh(v * dens, f, n)
    co = xatlas.ChartOptions()
    co.max_cost = 4.0
    po = xatlas.PackOptions()
    po.resolution, po.padding, po.bilinear, po.create_image = HUECO, 3, True, False
    # La mayor densidad con la que todo cabe en un solo cuadrante
    dens_px = 900.0
    while True:
        po.texels_per_unit = dens_px
        at.generate(co, po)
        if at.atlas_count == 1:
            break
        dens_px *= 0.96
    img = np.zeros((LADO, LADO, 3), np.float32)
    lleno = np.zeros((LADO, LADO), np.uint8)
    salida = []
    for j, ((P, pinta, _, _, _, dens), (v, f, n)) in enumerate(zip(piezas, mallas)):
        vm, idx, uv = at[j]
        uv = uv * HUECO / LADO
        px = uv * LADO
        # Cada triángulo, a su sitio de la textura
        cara = np.full((LADO, LADO), -1, np.int32)
        for t, tri in enumerate(idx):
            cv2.fillConvexPoly(cara, np.round((px[tri] - 0.5) * 256).astype(np.int32), int(t), cv2.LINE_8, 8)
        yy, xx = np.nonzero(cara >= 0)
        t = idx[cara[yy, xx]]
        A, B, C = px[t[:, 0]], px[t[:, 1]], px[t[:, 2]]
        q = np.stack([xx + 0.5, yy + 0.5], -1)
        cr = lambda a, b: a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]
        den = cr(B - A, C - A)
        den = np.where(np.abs(den) < 1e-9, 1e-9, den)
        wb, wc = cr(q - A, C - A) / den, cr(B - A, q - A) / den
        w = np.clip(np.stack([1 - wb - wc, wb, wc], -1), 0, 1)
        w /= w.sum(-1, keepdims=True)
        vo = v[vm]
        p = (vo[t] * w[..., None]).sum(1).astype(np.float64)
        for s in range(0, len(p), 200000):
            e = slice(s, s + 200000)
            img[yy[e], xx[e]] = colorea(P, pinta, p[e], None, pal, 1 / (dens_px * dens))
        lleno[yy, xx] = 1
        salida.append((vo, n[vm], uv, idx))
    # Piezas dibujadas: cada mitad es un rectángulo; se colocan por estantes en
    # la L que dejan las esculpidas
    dibujadas = [laminas.parche_us() if q is None else laminas.monta(laminas.pieza(**q)) for q in orden if not isinstance(q, tuple)]
    sitio, k = None, 1.0
    while sitio is None:
        tiras = sorted(((i, m, int(h.shape[1] * k), int(h.shape[0] * k)) for i, d in enumerate(dibujadas) for m, h in enumerate(d[5])), key=lambda t: -t[3])
        sitio = coloca(tiras)
        k *= 0.97
    for (i, m), (x, y, w, h) in sitio.items():
        img[y:y + h, x:x + w] = cv2.resize(dibujadas[i][5][m], (w, h), interpolation=cv2.INTER_AREA)
        lleno[y:y + h, x:x + w] = 1
    print(f"{nac}: piezas dibujadas al {k / 0.97 * 100:.0f} %")
    # Un punto de tinta para las tapas
    img[HUECO + 1:HUECO + 4, :4] = laminas.TINTA
    lleno[HUECO + 1:HUECO + 4, :4] = 1
    juntas = []
    for i, (v, n, uv, mitad, f, _) in enumerate(dibujadas):
        t = np.tile(np.array([2.0, HUECO + 2.5]) / LADO, (len(v), 1))
        for m in range(2):
            if (i, m) in sitio:
                x, y, w, h = sitio[i, m]
                g = mitad == m
                t[g] = (np.array([x, y]) + 0.75 + uv[g] * (np.array([w, h]) - 1.5)) / LADO
        juntas.append((v, n, t, f))
    a, b = iter(salida), iter(juntas)
    salida = [next(a) if isinstance(q, tuple) else next(b) for q in orden]
    # Los márgenes toman el color vecino, para que no asomen costuras
    _, lab = cv2.distanceTransformWithLabels(1 - lleno, cv2.DIST_L2, 5, labelType=cv2.DIST_LABEL_PIXEL)
    ys, xs = np.nonzero(lleno)
    orden = np.zeros(lab.max() + 1, np.int64)
    orden[lab[ys, xs]] = np.arange(len(ys))
    img = img[ys[orden[lab]], xs[orden[lab]]]
    print(f"{nac}: {dens_px:.0f} px/m, ocupado {lleno.mean() * 100:.0f} %")
    return img, salida


def main():
    from multiprocessing import Pool
    with Pool(2) as pool:
        todo = pool.map(ejercito, NACIONES, 1)
    hoja = np.zeros((LADO * 2, LADO * 2, 3), np.float32)
    os.makedirs(os.path.join(RAIZ, "figuras"), exist_ok=True)
    with open(os.path.join(RAIZ, "figuras", "soldado.bin"), "wb") as f:
        for k, (img, piezas) in enumerate(todo):
            ox, oy = k % 2, k // 2
            hoja[oy * LADO:(oy + 1) * LADO, ox * LADO:(ox + 1) * LADO] = img
            f.write(struct.pack("<H", len(piezas)))
            for v, n, uv, t in piezas:
                f.write(struct.pack("<HI", len(v), t.size))
                f.write(np.round(v * 20000).astype("<i2").tobytes())
                f.write(np.round(n * 127).astype("i1").tobytes())
                f.write(np.round((uv + [ox, oy]) / 2 * 65535).astype("<u2").tobytes())
                f.write(t.astype("<u2").tobytes())
    cv2.imwrite(os.path.join(RAIZ, "texturas", "soldados.jpg"), np.round(hoja[..., ::-1] * 255).astype(np.uint8), [cv2.IMWRITE_JPEG_QUALITY, 90])


if __name__ == "__main__":
    main()
