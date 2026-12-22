#!/usr/bin/env python3
"""Esculpe y pinta los soldados de cada ejército.

Cada pieza (torso, cabeza, casco, pierna…) es una suma de formas sencillas con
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

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
LADO = 1792  # píxeles del cuadrante de cada ejército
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


# ---------------------------------------------------------------- Torso
def torso(nac, abrigo=False):
    ruso, britanico, aleman, yanqui = nac == "ru", nac == "uk", nac == "de", nac == "us"
    bajo = {"us": -0.17, "uk": -0.10, "ru": -0.23, "de": -0.23}[nac]
    ys = [bajo - 0.02, -0.10, 0.0, 0.055, 0.12, 0.24, 0.36, 0.46, 0.515, 0.545]
    ax = [0.205, 0.196, 0.178, 0.166, 0.184, 0.204, 0.212, 0.182, 0.120, 0.080]
    az = [0.158, 0.150, 0.134, 0.126, 0.142, 0.152, 0.150, 0.124, 0.092, 0.070]
    if abrigo:
        # Abrigo hasta la rodilla, con vuelo
        bajo = -0.60
        ys = [bajo - 0.02, -0.36] + ys[1:]
        ax, az = [0.268, 0.236] + ax[1:], [0.232, 0.196] + az[1:]
    if britanico:
        ax[0:2], az[0:2] = [0.176, 0.178], [0.138, 0.140]
    cuerpo = lambda p, k=0.0: seccion(p, ys, np.array(ax) + k, np.array(az) + k)
    # Frunces: verticales junto al cinturón, sesgados arriba
    def tela(p):
        y = p[..., 1]
        a = pliegue(p, 11, 0.85, 0.16) * (1 - paso(0.38, 0.42, y) * (np.abs(p[..., 0]) < 0.10))
        th = np.arctan2(p[..., 0], p[..., 2])
        n = ruido(V(th * 5.0, y * 5, 0 * y + 3))
        v = (1 - paso(0.10, 0.2, np.abs(2 * n - 1))) * (1 - paso(0.03, 0.12, np.abs(y - 0.055)))
        return np.maximum(a * paso(0.0, 0.05, np.abs(y - 0.055)), v)

    def guerrera(p):
        d = cuerpo(p)
        d = une(d, elipse(espejo(p), (0.175, 0.435, -0.004), (0.082, 0.080, 0.084)), 0.05)
        return d

    P = [Parte(guerrera, "guerrera", tela)]
    # Cuello vuelto
    def cuello(p):
        r = np.hypot(p[..., 0], (p[..., 2] - 0.002) * 1.05)
        y = p[..., 1]
        alto = 0.597 - 0.55 * np.clip(p[..., 2], 0, 1)
        d = np.abs(r - (0.071 + np.clip(alto - y, 0, 0.1) * 0.5)) - 0.007
        ab = 0.012 + np.clip(0.60 - y, 0, 1) * 0.30
        d = np.maximum(d, np.maximum(y - alto, 0.505 - y - 0.0 * r))
        return np.maximum(d, np.where(p[..., 2] > 0, (ab - np.abs(p[..., 0])) * 0.9, -1))
    P.append(Parte(cuello, "cuello" if aleman else "guerrera"))
    # Hombreras
    if not britanico:
        hom = lambda p: np.maximum(une(cuerpo(p, 0.010), elipse(espejo(p), (0.175, 0.435, -0.004), (0.091, 0.089, 0.093)), 0.05),
                                   np.maximum(entre(np.abs(p[..., 0]), 0.092, 0.232), np.abs(p[..., 2] + 0.004) - 0.026 - 0.0 * p[..., 0]))
        P.append(Parte(lambda p: np.maximum(hom(p), 0.44 - p[..., 1]), "hombrera" if nac in ("ru", "de") else "guerrera"))
    cinto = lambda p: np.maximum(cuerpo(p, 0.012), entre(p[..., 1], 0.030, 0.080))
    P.append(Parte(cinto, "funda" if yanqui or britanico else "correa"))
    # Tirantes: delante bajan al cinto; detrás se juntan en Y
    def tirantes(p):
        x, y, z = np.abs(p[..., 0]), p[..., 1], p[..., 2]
        c = 0.112 - 0.022 * np.clip((y - 0.05) / 0.45, 0, 1)
        c = np.where(z < 0, 0.018 + 0.075 * paso(0.22, 0.50, y) if aleman else 0.085, c)
        w = 0.020 if britanico else 0.0165
        return np.maximum(une(cuerpo(p, 0.010), elipse(espejo(p), (0.175, 0.435, -0.004), (0.089, 0.087, 0.091)), 0.05), np.maximum(np.abs(x - c) - w, entre(y, 0.05, 0.56)))
    P.append(Parte(tirantes, "correa"))
    q = espejo
    if yanqui:
        def carto(p):
            r = 1
            for x, z in ((0.060, 0.132), (0.121, 0.112), (0.166, 0.060)):
                a = np.arctan2(x, z * 1.4) * 0.8
                c, s = np.cos(a), np.sin(a)
                t = q(p) - np.array([x, 0.052, z])
                r = np.minimum(r, caja(V(t[..., 0] * c - t[..., 2] * s, t[..., 1], t[..., 0] * s + t[..., 2] * c), (0, 0, 0.006), (0.0275, 0.040, 0.024), 0.010))
            return r
        P.append(Parte(carto, "funda"))
        P.append(Parte(lambda p: np.minimum(elipse(p, (-0.108, 0.262, 0.176), (0.027, 0.036, 0.026)), capsula(p, (-0.108, 0.29, 0.176), (-0.108, 0.312, 0.174), 0.009)), "granada"))
    elif britanico:
        carto = lambda p: caja(q(p), (0.098, 0.158, 0.146), (0.043, 0.074, 0.034), 0.014)
        P.append(Parte(carto, "funda"))
    elif aleman:
        def carto(p):
            r = 1
            for x, z, a in ((0.054, 0.134, 0.15), (0.099, 0.122, 0.45), (0.139, 0.096, 0.85)):
                c, s = np.cos(a), np.sin(a)
                t = q(p) - np.array([x, 0.058, z])
                r = np.minimum(r, caja(V(t[..., 0] * c - t[..., 2] * s, t[..., 1], t[..., 0] * s + t[..., 2] * c), (0, 0, 0.008), (0.0205, 0.043, 0.027), 0.008))
            return r
        P.append(Parte(carto, "funda"))
    else:
        carto = lambda p: caja(q(p), (0.092, 0.050, 0.128), (0.040, 0.040, 0.032), 0.012)
        P.append(Parte(carto, "funda"))
        # Bandolera de la bolsa de la máscara, en diagonal
        P.append(Parte(lambda p: np.maximum(cuerpo(p, 0.013), np.maximum(np.abs(p[..., 0] * 0.86 + (p[..., 1] - 0.29) * 0.51) - 0.013, entre(p[..., 1], 0.08, 0.50))), "lona"))
    if not yanqui:
        P.append(Parte(lambda p: caja(p, (0, 0.055, 0.139), (0.024, 0.020, 0.010), 0.004), "metal"))
    # Faldones con bolsillos abultados
    if (aleman or yanqui) and not abrigo:
        P.append(Parte(lambda p: np.maximum(cuerpo(p, 0.013), caja(q(p), (0.125, -0.085, 0.13), (0.055, 0.060, 0.12), 0.012)), "guerrera", tela))
    if (aleman or yanqui or ruso) and not abrigo:
        P.append(Parte(lambda p: np.maximum(cuerpo(p, 0.009), caja(q(p), (0.100, 0.315, 0.13), (0.050, 0.052, 0.09), 0.012)), "guerrera", tela))

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        ax_ = np.abs(x)
        del_ = paso(0.05, 0.2, n[:, 2])
        g = (reg == "guerrera").astype(np.float32)
        # Escote en V con la camisa y las solapas
        if not ruso or abrigo:
            v = 0.40 if yanqui else 0.425 if aleman or abrigo else 0.44
            m = g * del_ * (y > v - 0.01)
            borde = ax_ - (y - v) * 0.36
            L.pinta(dentro(borde) * m, pal["camisa"])
            L.linea(trazo(borde, 0.0018) * m * (y > v))
            L.tono(dentro(borde) * m * paso(0.0, 0.001, 0.02 + (y - v) * 0.2 - ax_ * 0 - np.abs(x + 0.004)) * 0 + 0, 1)
            L.linea(trazo(x, 0.0012) * dentro(borde) * m)
            # Solapa: pico hacia el hombro
            sol = np.where(y > v + 0.055, ax_ - 0.020 - (y - v) * 0.62, ax_ - (y - v) * 1.02 - 0.0)
            L.linea(trazo(sol) * m * (y > v) * (ax_ > (y - v) * 0.36))
            L.linea(trazo(y - (v + 0.055) - (ax_ - 0.045) * 0.35, 0.0013) * m * (sol < 0) * (borde > 0.012))
            L.tono(dentro(-sol) * dentro(sol - 0.010) * m * (y > v), 0.72)
        else:
            # Tapeta de la gimnastiorka
            m = g * del_ * (y > 0.26)
            L.linea(trazo(ax_ - 0.017) * m)
            L.linea(trazo(y - 0.262) * m * (ax_ < 0.017))
        # Cierre y botones
        for by in np.arange(max(bajo, -0.30) + 0.08, 0.42, 0.072 if not ruso else 0.06):
            if abs(by - 0.055) < 0.05 or britanico:
                continue
            d = np.hypot(x - (0.0 if ruso else 0.012), y - by)
            L.pinta(dentro(d - 0.0068) * g * del_, pal["metal"] * 0.85 if aleman else pal["guerrera"] * 0.62)
            L.linea(trazo(d - 0.0072, 0.0011) * g * del_)
        L.linea(trazo(x + 0.010) * g * del_ * (y < (0.40 if not ruso else 0.262)))
        # Costuras de los hombros y del costado, y canesú de la espalda
        L.linea(trazo(z - 0.0, 0.0010) * g * (ax_ > 0.10) * (y < 0.36) * 0.8)
        L.linea(trazo(x, 0.0012) * g * paso(0.2, 0.4, -n[:, 2]) * (y < 0.42))
        if abrigo:
            # Abertura de la espalda, pliegues que caen y bolsillos de tapeta
            L.linea(trazo(np.abs(x) - 0.004, 0.0012) * g * (z < 0) * (y < -0.05))
            th = np.arctan2(x, z)
            n2 = ruido(V(np.sin(th) * 3.4, y * 1.2, np.cos(th) * 3.4))
            L.tono((1 - paso(0.05, 0.09, np.abs(2 * n2 - 1))) * g * paso(-0.02, -0.12, y), 0.72)
            for hx in (0.135,):
                d = rect(ax_, y - 0.25 * (ax_ - hx), hx, -0.10, 0.052, 0.020, 0.006)
                L.linea(trazo(d) * g * del_)
                L.tono(dentro(np.abs(d - 0.004) - 0.004) * (y < -0.10) * g * del_, 0.74)
        elif not britanico:
            tapa = dict(tapa=0.36, col=pal["metal"] * 0.8 if aleman else pal["guerrera"] * 0.6)
            bolsillo(L, ax_, y, g * del_, 0.100, 0.315, 0.049, 0.051, **tapa)
            if aleman:
                L.linea(trazo(ax_ - 0.094, 0.001) * g * del_ * entre(y, 0.27, 0.325).__lt__(0))
                L.linea(trazo(ax_ - 0.106, 0.001) * g * del_ * entre(y, 0.27, 0.325).__lt__(0))
            if aleman or yanqui:
                bolsillo(L, ax_, y, g * paso(0.0, 0.1, n[:, 2]), 0.125, -0.085, 0.054, 0.059, **tapa)
        else:
            bolsillo(L, ax_, y, g * del_, 0.100, 0.335, 0.046, 0.045, tapa=0.36)
            # Por debajo del cinturón ya es el pantalón
            L.pinta(g * dentro(y - 0.03), pal["pantalon"])
            L.linea(trazo(x) * g * (y < 0.03))
        L.linea(trazo(y - bajo - 0.006, 0.001) * g * 0.7)
        c = (reg == "cuello").astype(np.float32) + g * (y > 0.53)
        if aleman:
            # Galones lisos del cuello, sin emblemas
            t = V(ax_ - 0.052, y - 0.548)
            d = np.maximum(np.abs(t[:, 0] * 0.8 + t[:, 1] * 0.6) - 0.021, np.abs(t[:, 1] * 0.8 - t[:, 0] * 0.6) - 0.012)
            m = (reg == "cuello") * (z > 0.02)
            L.pinta(dentro(d) * m, pal["cuello"] * 0.7)
            for s in (-0.0052, 0.0052):
                L.pinta(dentro(np.maximum(np.abs(t[:, 0] * 0.8 + t[:, 1] * 0.6) - 0.018, np.abs(t[:, 1] * 0.8 - t[:, 0] * 0.6 + s) - 0.0030)) * m, pal["blanco"])
            L.linea(trazo(d, 0.001) * m)
        if ruso:
            t = V(ax_ - 0.050, y - 0.548)
            m = g * (z > 0.02) * (y > 0.52)
            d = np.maximum(np.abs(t[:, 0] * 0.8 + t[:, 1] * 0.6) - 0.019, np.abs(t[:, 1] * 0.8 - t[:, 0] * 0.6) - 0.010)
            L.pinta(dentro(d) * m, pal["rojo"])
            L.linea(trazo(d, 0.001) * m)
        h = (reg == "hombrera") * 1.0
        if h.any():
            L.pinta(h * dentro(0.020 - np.abs(z + 0.004)), pal["blanco"] * 0.85 if aleman else pal["rojo"] * 0.75)
            L.linea(h * trazo(np.abs(z + 0.004) - 0.0195, 0.0009))
            d = np.hypot(ax_ - 0.108, z + 0.004)
            L.pinta(dentro(d - 0.006) * h, pal["metal"])
            L.linea(trazo(d - 0.0065, 0.001) * h)
        # Cartucheras: tapa, correíta y broche
        f = (reg == "funda") * (y < 0.25) * (y > 0.0)
        if yanqui:
            L.linea(trazo(y - 0.060 + 0.006 * np.cos(ax_ * 95)) * f)
            for cx in (0.060, 0.121, 0.166):
                d = np.hypot(np.where(cx > 0.15, z - 0.060, ax_ - cx) * 1.0, y - 0.064)
                L.pinta(dentro(d - 0.005) * f, pal["negro"])
        elif britanico:
            L.linea(trazo(y - 0.180) * f * (ax_ > 0.05))
            L.tono(f * dentro(np.abs(y - 0.176) - 0.004) * (ax_ > 0.05), 0.75)
            L.linea(trazo(np.abs(ax_ - 0.098) - 0.010, 0.0011) * f * entre(y, 0.135, 0.20).__lt__(0))
            d = np.hypot(ax_ - 0.098, y - 0.146)
            L.pinta(dentro(d - 0.006) * f, pal["metal"])
            L.linea(trazo(d - 0.0065, 0.001) * f)
        else:
            L.linea(trazo(y - (0.066 if aleman else 0.060)) * f)
            L.tono(f * dentro(np.abs(y - (0.062 if aleman else 0.056)) - 0.004), 0.72)
            for cx in ((0.057, 0.104, 0.146) if aleman else (0.092,)):
                L.linea(trazo(np.abs(ax_ - cx) - 0.0065, 0.0010) * f * entre(y, 0.035, 0.085).__lt__(0))
                L.pinta(dentro(rect(ax_, y, cx, 0.046, 0.0065, 0.005, 0.002)) * f, pal["metal"])
                L.linea(trazo(rect(ax_, y, cx, 0.046, 0.007, 0.0055, 0.002), 0.0009) * f)
            L.tono(f * dentro(np.abs(y - 0.088) - 0.0035), 1.35)
        # Correaje: pespunte y hebillas
        r = (reg == "correa") * 1.0
        if not britanico:
            L.tono(r * dentro(np.abs(y - 0.072) - 0.003) * (y < 0.08), 1.35)
        c0 = 0.112 - 0.022 * np.clip((y - 0.05) / 0.45, 0, 1)
        for hy in (0.20, 0.375):
            hebilla(L, ax_, y, r * (z > 0) * (y > 0.09), 0.112 - 0.022 * (hy - 0.05) / 0.45, hy, 0.017, pal["metal"])
        L.linea(trazo(np.abs(ax_ - c0) - 0.0115, 0.0006) * r * (z > 0) * (y > 0.09) * 0.45)
        gr = (reg == "granada") * (y < 0.292)
        L.linea(np.maximum(trazo(((y / 0.0145) % 1 - 0.5) * 0.0145, 0.0011), trazo(((np.arctan2(x + 0.108, z - 0.176) * 1.6) % 1 - 0.5) * 0.017, 0.0011)) * gr)
        mt = (reg == "metal") * 1.0
        L.linea(trazo(rect(x, y, 0, 0.055, 0.017, 0.013, 0.003), 0.0010) * mt)
        manchas(L, p, g)
        manchas(L, p, 1 - g, 1.25, 0.8, 0.7)
    return P, pinta, (-0.31, bajo - 0.04, -0.22 - 0.03 * abrigo), (0.31, 0.62, 0.23 + 0.02 * abrigo), 2700 if abrigo else 2300, 0.85 if abrigo else 1.0


# ---------------------------------------------------------------- Equipo a la espalda
def equipo(nac):
    q = espejo
    lisa = lambda p: pliegue(p + np.array([0, 0, 0.2]), 13, 0.7, 0.05)
    pala = [Parte(lambda p: capsula(p, (-0.185, 0.02, -0.075), (-0.175, -0.27, -0.055), 0.0125), "madera"),
            Parte(lambda p: caja(p, (-0.185, 0.005, -0.082), (0.026, 0.062, 0.020), 0.010), "funda" if nac != "ru" else "correa")]
    cantim = lambda x: [Parte(lambda p: elipse(p, (x, -0.045, -0.100), (0.055, 0.078, 0.046)), "cantim"),
                        Parte(lambda p: capsula(p, (x, 0.03, -0.100), (x, 0.052, -0.100), 0.016), "negro")]
    if nac in ("us", "uk", "ru"):
        cx, cy, cz = 0, 0.27, -0.215
        h = {"us": (0.125, 0.150, 0.066), "uk": (0.145, 0.140, 0.072), "ru": (0.140, 0.165, 0.082)}[nac]
        r = {"us": 0.030, "uk": 0.024, "ru": 0.075}[nac]
        saco = lambda p: caja(p, (cx, cy, cz), h, r)
        techo = cy + h[1]
        tapa = lambda p: np.maximum(caja(p, (cx, cy + 0.010, cz - 0.004), (h[0] + 0.007, h[1], h[2] + 0.008), r), techo - h[1] * 0.95 - p[..., 1])
        cor = lambda p: np.maximum(caja(p, (cx, cy + 0.008, cz - 0.004), (h[0] + 0.012, h[1] + 0.004, h[2] + 0.014), r), np.maximum(np.abs(np.abs(p[..., 0]) - 0.066) - 0.012, techo - h[1] * 1.45 - p[..., 1]))
        P = [Parte(saco, "mochila", lisa), Parte(tapa, "mochila", lisa), Parte(cor, "correa")]
        if nac != "us":
            ry = techo + 0.040
            P += [Parte(lambda p: np.maximum(capsula(p, (-0.13, ry, cz + 0.02), (0.13, ry, cz + 0.02), 0.052), np.abs(p[..., 0]) - 0.150), "mochila", lambda p: 0 * p[..., 0]),
                  Parte(lambda p: np.maximum(capsula(p, (-0.13, ry, cz + 0.02), (0.13, ry, cz + 0.02), 0.056), np.abs(np.abs(p[..., 0]) - 0.066) - 0.010), "correa")]
        P += [Parte(lambda p: caja(p, (-0.0, -0.03, -0.165), (0.055, 0.055, 0.040), 0.018), "mochila", lisa)] if nac != "us" else []
        P += cantim(0.150) + pala
    else:
        h, techo, cy, cz = (0.1,) * 3, 0.4, 0.3, -0.2
        # Manta enrollada, bote de la máscara antigás, bolsa del pan y marmita
        P = [Parte(lambda p: np.maximum(capsula(p, (-0.10, 0.385, -0.195), (0.10, 0.385, -0.195), 0.062), np.abs(p[..., 0]) - 0.128), "lona", lisa),
             Parte(lambda p: np.maximum(capsula(p, (-0.10, 0.385, -0.195), (0.10, 0.385, -0.195), 0.066), np.abs(np.abs(p[..., 0]) - 0.060) - 0.010), "correa")]
        a, b = np.array([-0.135, 0.055, -0.185]), np.array([0.085, 0.165, -0.195])
        e = (b - a) / np.linalg.norm(b - a)
        def bote(p, r=0.056):
            t = (p - a) @ e
            return np.maximum(np.linalg.norm(p - a - t[..., None] * e, axis=-1) - r, entre(t, 0, np.linalg.norm(b - a)))
        P += [Parte(bote, "metal"), Parte(lambda p: np.maximum(bote(p, 0.060), entre((p - a) @ e, 0.175, 0.225)), "metal"),
              Parte(lambda p: caja(p, (0.085, -0.045, -0.150), (0.072, 0.072, 0.034), 0.018), "lona", lisa),
              Parte(lambda p: np.maximum(caja(p, (0.085, -0.045, -0.150), (0.076, 0.076, 0.039), 0.018), -0.045 - p[..., 1]), "lona", lisa)]
        P += [Parte(lambda p: elipse(p, (0.165, -0.050, -0.075), (0.045, 0.072, 0.050)), "cantim"), Parte(lambda p: capsula(p, (0.165, 0.02, -0.075), (0.165, 0.045, -0.075), 0.015), "negro")] + pala

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        L.pinta(reg == "cantim", pal["funda"] if nac in ("us", "uk") else hexa("8c6f4e") if nac == "de" else pal["mochila"] * 0.95)
        atras = paso(0.05, 0.2, -n[:, 2])
        m = (reg == "mochila") * atras
        if nac != "de":
            for hy in (techo - h[1] * 1.15,):
                for s in (-1, 1):
                    hebilla(L, x, y, (reg == "correa") * atras, s * 0.066, hy, 0.015, pal["metal"])
            L.linea(trazo(np.abs(x) - h[0] + 0.012, 0.0008) * m * 0.7)
        if nac == "us":
            # Visto desde atrás, la derecha es -x
            L.linea(letras("U.S.", -x, y - (techo - h[1] * 0.42), 0.034) * m * (y > techo - h[1]) * 0.85)
            c = (reg == "cantim") * atras
            L.linea(letras("U.S.", -(x - 0.150), y + 0.055, 0.016) * c * 0.8)
        if nac == "ru":
            d = estrella(x - 0.15, y + 0.05, 0.026)
            L.pinta(dentro(d) * (reg == "cantim") * atras, pal["rojo"])
            L.linea(trazo(d, 0.001) * (reg == "cantim") * atras)
        if nac != "de":
            # Espiral del rollo
            ro = np.hypot(y - techo - 0.040, z - cz - 0.02)
            an = np.arctan2(y - techo - 0.040, z - cz - 0.02) / (2 * np.pi)
            L.linea(trazo(((ro / 0.013 - an) % 1 - 0.5) * 0.013, 0.0014) * (np.abs(x) > 0.140) * (reg == "mochila") * (y > techo))
        else:
            k = (reg == "metal") * 1.0
            t = (p - a) @ e
            w = p - a - t[:, None] * e
            an = np.arctan2(w[:, 1], w[:, 2])
            L.linea(trazo(np.sin(an * 11) * 0.006, 0.0012) * k * (t < 0.165) * (t > 0.015) * 0.8)
            L.tono(k * (np.sin(an * 11 + 0.9) > 0.55) * (t < 0.165), 1.18)
            L.tono(k, 0.72)
            ro = np.hypot(y - 0.385, z + 0.195)
            an = np.arctan2(y - 0.385, z + 0.195) / (2 * np.pi)
            L.linea(trazo(((ro / 0.014 - an) % 1 - 0.5) * 0.014, 0.0014) * (np.abs(x) > 0.118) * (reg == "lona") * (y > 0.3))
            c = (reg == "lona") * atras * (y < 0.1)
            for s in (0.050, 0.120):
                hebilla(L, x, y, c, s, -0.045, 0.010, pal["metal"])
        c = (reg == "cantim") * 1.0
        x0 = 0.165 if nac == "de" else 0.150
        L.pinta(dentro(np.abs(x - x0) - 0.007) * c * (nac == "de"), pal["correa"])
        L.linea(trazo(np.abs(x - x0) - 0.0075, 0.001) * c * (nac == "de"))
        manchas(L, p, np.ones(len(x)), 1.15, 0.82, 0.9)
    return P, pinta, (-0.25, -0.31, -0.33), (0.25, 0.56, 0.0), 1700, 0.8


# ---------------------------------------------------------------- Cabeza
def cabeza(nac, grito=False):
    def cara(p):
        q = espejo(p)
        d = elipse(p, (0, 0.170, -0.008), (0.078, 0.095, 0.094))
        # Mandíbula afilada, pómulos y barbilla
        d = une(d, elipse(p, (0, 0.108, 0.030), (0.056, 0.058, 0.060)), 0.05)
        d = une(d, elipse(p, (0, 0.066, 0.062), (0.024, 0.020, 0.024)), 0.035)
        d = une(d, elipse(q, (0.040, 0.118, 0.050), (0.026, 0.024, 0.030)), 0.03)
        d = une(d, capsula(p, (0, 0.146, 0.086), (0, 0.119, 0.106), 0.007, 0.0095), 0.016)
        d = une(d, elipse(p, (0, 0.089, 0.085), (0.020, 0.007, 0.010)), 0.012)
        d = une(d, elipse(q, (0.082, 0.128, -0.006), (0.010, 0.026, 0.018)), 0.006)
        return une(d, capsula(p, (0, -0.07, -0.014), (0, 0.08, -0.006), 0.060, 0.052), 0.035)
    P = [Parte(cara, "piel")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        ax_ = np.abs(x)
        f = paso(0.02, 0.05, z)
        # Pelo: sienes y nuca, con mechones en punta bajo el casco
        th = np.arctan2(ax_, z)
        dien = np.abs(((th * 7.5 + 0.35 * np.sin(th * 9)) % 1) - 0.5) * 2
        raya = np.interp(th, [0, 0.55, 0.85, 1.15, 1.45, 1.75, 2.2, 3.2], [0.200, 0.186, 0.158, 0.112, 0.150, 0.150, 0.082, 0.064]) + 0.020 * dien * np.interp(th, [0, 0.6, 1.0, 3.2], [1.0, 1.0, 0.5, 0.9])
        oreja = elipse(espejo(p), (0.082, 0.128, -0.006), (0.013, 0.029, 0.021)) < 0
        hair = dentro(raya - y) * ~oreja
        L.pinta(hair, pal["pelo"])
        L.tono(hair * paso(0.62, 0.66, ruido(V(th * 9, y * 7, 0 * y))), 1.7)
        s = 1 - hair
        # Sombra plana: bajo el casco, bajo la mandíbula y en el cuello
        som = np.maximum(dentro(0.1745 + 0.008 * np.cos(th * 2) - y), dentro(y - 0.058 - 0.010 * np.clip(ax_ / 0.05, 0, 1) - 0.030 * paso(0.045, 0.0, z)) * (n[:, 2] > -2))
        L.pinta(som * s, pal["piel"] * np.array([0.76, 0.66, 0.62], np.float32))
        # Ojos: blanco, iris, pestaña gruesa y ceja con gesto resuelto
        ex, ey = (ax_ - 0.0340) / 1.18, (y - 0.1385) / 1.28
        arriba = 0.0088 * np.sqrt(np.clip(1 - (ex / 0.0168) ** 2, 0, 1)) + ex * 0.10
        abajo = -0.0060 * np.sqrt(np.clip(1 - (ex / 0.0168) ** 2, 0, 1)) + ex * 0.10
        ojo = dentro(np.maximum(np.maximum(ey - arriba, abajo - ey), np.abs(ex) - 0.0165)) * f
        L.pinta(ojo, hexa("f3eadc"))
        L.pinta(ojo * dentro(0.0045 - (arriba - ey)), hexa("c9b6a6"))
        ir = np.hypot((ex + 0.0008) * 1.12, ey - 0.0012)
        L.pinta(ojo * dentro(ir - 0.0074), hexa("3a241a"))
        L.pinta(ojo * dentro(ir - 0.0040), hexa("120c0b"))
        L.pinta(ojo * dentro(np.hypot(x - np.sign(x) * 0.0340 - 0.0030, ey - 0.0040) - 0.0019), hexa("ffffff"))
        L.linea(dentro(np.abs(ey - arriba) - 0.0016 - 0.05 * np.clip(ex + 0.006, 0, 0.02)) * f * dentro(np.abs(ex) - 0.0175))
        L.linea(trazo(ey - abajo, 0.0005) * f * dentro(np.abs(ex - 0.004) - 0.011) * 0.75)
        L.linea(trazo(ey - arriba - 0.0048, 0.0004) * f * dentro(np.abs(ex) - 0.012) * 0.55)
        ce = y - (0.1590 + 0.36 * ex - 9.0 * np.clip(ex, 0, 1) ** 2)
        L.pinta(dentro(np.abs(ce) - 0.0050 * np.clip(1.15 - np.abs(ex + 0.004) / 0.024, 0, 1) ** 0.5) * f * dentro(np.abs(ex + 0.001) - 0.0215), pal["pelo"])
        # Nariz: sombra a un lado y base
        L.pinta(dentro(np.maximum(np.abs(x - 0.0065 - (0.146 - y) * 0.10) - 0.0036, entre(y, 0.115, 0.142))) * f * s, pal["piel"] * np.array([0.88, 0.80, 0.76], np.float32))
        L.linea(trazo(y - 0.1105 - 0.5 * ax_ * ax_ / 0.01, 0.0009) * f * dentro(ax_ - 0.0075) * 0.8)
        if grito:
            # Boca abierta: hueco oscuro, dientes y lengua
            d = (np.hypot(x / 0.0165, (y - 0.0790) / 0.0150) - 1) * 0.015
            m = dentro(d) * f
            L.pinta(m, hexa("5e2420"))
            L.pinta(m * dentro(0.0862 - y), hexa("f4ece0"))
            L.pinta(m * dentro(np.hypot(x / 0.011, (y - 0.0665) / 0.0070) - 1), hexa("c4685a"))
            L.linea(trazo(d, 0.0013) * f)
        else:
            L.linea(trazo(y - 0.0895 + 7.0 * x * x, 0.0011) * f * dentro(ax_ - 0.0165))
            L.linea(trazo(y - 0.0805, 0.0007) * f * dentro(ax_ - 0.0065) * 0.6)
        # Oreja y línea de la mandíbula
        o = elipse(espejo(p), (0.082, 0.128, -0.006), (0.0145, 0.0205, 0.0135))
        L.linea(trazo(o, 0.0010) * oreja * 0.8)
        L.linea(trazo(y - 0.060 - 0.42 * np.clip(0.055 - z, 0, 0.05), 0.0010) * (z > 0.004) * s * (n[:, 1] < 0.2) * 0.8)
        L.tono(paso(0.80, 0.82, ruido(p, 70)) * s * 0.6, 0.86)
    return P, pinta, (-0.12, -0.11, -0.13), (0.12, 0.29, 0.14), 1500, 2.0


def _casco(cupula, ala, hueco):
    return lambda p: np.maximum(np.minimum(cupula(p), ala(p)), -hueco(p))


def azimut(p, c):
    """Coordenadas planas sobre una cúpula (radianes desde la coronilla)."""
    d = p - np.array(c)
    r = np.linalg.norm(d, axis=-1)
    lat = np.arccos(np.clip(d[..., 1] / r, -1, 1))
    az = np.arctan2(d[..., 0], d[..., 2])
    return lat * np.sin(az), lat * np.cos(az), lat


def malla_red(L, p, m, pal, paso_=0.20):
    u, v, _ = azimut(p, (0, 0.165, 0))
    w = 0.05 * (ruido(p, 28) - 0.5)
    u, v = u + w, v - w
    a, b = (u + v) * 0.7071 / paso_, (u - v) * 0.7071 / paso_
    r = np.minimum(np.abs((a % 1) - 0.5), np.abs((b % 1) - 0.5)) * paso_ * 0.13
    claro = pal["red"].mean() > 0.5
    L.tono(dentro(r - 0.0036) * m, 0.45 if claro else 0.80)
    L.pinta(trazo(r, 0.0018 if claro else 0.0010) * m, pal["red"])


def casco(nac, gorro=""):
    c = (0, 0.168, 0.0)
    rr = lambda p, b: np.hypot(p[..., 0], (p[..., 2] - 0.004) * b)
    barb = lambda p: np.maximum(np.abs(elipse(p, (0, 0.112, 0.012), (0.0835, 0.100, 0.080))) - 0.0045, np.maximum(np.abs(p[..., 2] - 0.022 - (0.13 - p[..., 1]) * 0.25) - 0.0075, p[..., 1] - 0.17))
    if gorro == "pilotka":
        # Gorra de tela, en cuña
        cuna = lambda p, k=0.0: seccion(p + V(0 * p[..., 0], -0.10 * p[..., 2], 0 * p[..., 0]), [0.166, 0.195, 0.255, 0.312], np.array([0.088, 0.090, 0.062, 0.007]) + k, np.array([0.106, 0.114, 0.122, 0.092]) + k, 2.0, -0.006)
        vuelta = lambda p: np.maximum(cuna(p, 0.005), p[..., 1] - 0.10 * p[..., 2] - 0.250 + 0.42 * np.abs(p[..., 2]))
        P = [Parte(cuna, "guerrera", lambda p: pliegue(p, 14, 0.5, 0.05)), Parte(vuelta, "guerrera")]
    elif gorro:
        # Ushanka: copa, frontal y orejeras de piel
        pelo = lambda p: -0.006 * ruido(p, 60) - 0.004 * ruido(p, 130)
        copa = lambda p: np.maximum(elipse(p, (0, 0.200, -0.010), (0.112, 0.112, 0.126)), 0.18 - p[..., 1]) + 0.5 * pelo(p)
        frente = lambda p: np.maximum(np.maximum(np.abs(seccion(p, [0.15, 0.20, 0.27], [0.102, 0.104, 0.088], [0.114, 0.117, 0.102], 2.0, -0.004)) - 0.021, np.abs(p[..., 1] - 0.212) - 0.043), 0.050 - p[..., 2]) - 0.004 + pelo(p)
        lado = lambda p: np.maximum(np.maximum(np.abs(seccion(p, [0.03, 0.18, 0.26], [0.088, 0.104, 0.088], [0.102, 0.116, 0.100], 2.0, -0.004)) - 0.014, entre(p[..., 1], 0.080 + 0.55 * np.clip(p[..., 2] + 0.01, 0, 1) + 0.30 * np.clip(-0.05 - p[..., 2], 0, 1), 0.240)), p[..., 2] - 0.075) - 0.004 + pelo(p)
        P = [Parte(copa, "piel_gorro"), Parte(frente, "piel_gorro"), Parte(lado, "piel_gorro"), Parte(barb, "correa")]
    elif nac == "us":
        borde = lambda p: 0.156 + 0.014 * np.clip(p[..., 2] / 0.14, -1, 1) - 0.012 * np.abs(p[..., 0]) / 0.13
        cup = lambda p: np.maximum(elipse(p, c, (0.128, 0.126, 0.150)), borde(p) - p[..., 1])
        ala = lambda p: np.maximum(np.abs(rr(p, 0.86) - 0.133) - 0.014 - 0.014 * np.clip(p[..., 2] / 0.14, 0, 1), np.abs(p[..., 1] - borde(p) + (rr(p, 0.86) - 0.12) * 0.35) - 0.006)
        P = [Parte(_casco(cup, ala, lambda p: elipse(p, c, (0.114, 0.112, 0.136))), "casco"), Parte(barb, "correa")]
    elif nac == "uk":
        # Mk III: hondo, de ala corta, con red
        borde = lambda p: 0.152 + 0.022 * np.clip(p[..., 2] / 0.14, -1, 1)
        cup = lambda p: np.maximum(elipse(p, c, (0.129, 0.118, 0.151)), borde(p) - p[..., 1])
        ala = lambda p: np.maximum(np.abs(rr(p, 0.88) - 0.138) - 0.023, np.abs(p[..., 1] - borde(p) + (rr(p, 0.88) - 0.12) * 0.45) - 0.0065)
        P = [Parte(_casco(cup, ala, lambda p: elipse(p, c, (0.115, 0.104, 0.137))), "casco"), Parte(barb, "correa")]
    elif nac == "ru":
        borde = lambda p: 0.150 + 0.022 * np.clip(p[..., 2] / 0.14, -1, 1)
        cup = lambda p: np.maximum(elipse(p, (0, 0.165, 0), (0.129, 0.136, 0.152)), borde(p) - p[..., 1])
        ala = lambda p: np.maximum(np.abs(rr(p, 0.86) - 0.132) - 0.012, np.abs(p[..., 1] - borde(p) + (rr(p, 0.86) - 0.12) * 0.3) - 0.006)
        P = [Parte(_casco(cup, ala, lambda p: elipse(p, (0, 0.165, 0), (0.115, 0.122, 0.138))), "casco"), Parte(barb, "correa")]
    else:
        # Alemán: visera, escalón en las sienes y faldón que se abre hacia la nuca
        borde = lambda p: 0.166 - 0.068 * paso(0.075, 0.005, p[..., 2])
        def perfil(p, k):
            y = p[..., 1]
            t = np.clip((0.178 - y) / 0.08, 0, 1)
            abre = 0.030 * t ** 1.6 + 0.0
            r = rr(p, 0.85)
            pared = r - (0.128 + abre + k)
            dom = elipse(p, c, (0.128 + k, 0.125 + k, 0.151 + k))
            return np.where(y > 0.178, dom, pared * 0.93)
        cup = lambda p: np.maximum(perfil(p, 0.0), borde(p) - p[..., 1])
        ala = lambda p: np.maximum(np.maximum(np.abs(p[..., 1] - 0.164 + (rr(p, 0.80) - 0.12) * 0.42) - 0.0055, rr(p, 0.80) - 0.146), 0.030 - p[..., 2])
        P = [Parte(_casco(cup, ala, lambda p: perfil(p, -0.013)), "casco"), Parte(barb, "correa")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        k = (reg == "casco") * 1.0
        fuera = k * paso(-0.1, 0.1, np.einsum("ij,ij->i", p - np.array((0, 0.13, 0)), n) * 12)
        L.tono(k * (1 - fuera), 0.45)
        if gorro == "pilotka":
            m = (z > 0.06) * 1.0
            d = estrella(x, y - 0.212, 0.016)
            L.pinta(dentro(d) * m, pal["rojo"] * 1.12)
            L.linea(trazo(d, 0.0011) * m)
            L.linea(trazo(x, 0.0011) * (y > 0.232))
            manchas(L, p, np.ones(len(x)), 1.12, 0.82)
            return
        if gorro:
            g = (reg == "piel_gorro") * 1.0
            # Mechones cortos de piel
            a = ruido(p * np.array([75, 38, 75]) + 1.5 * ruido(p, 30)[:, None])
            L.tono(paso(0.62, 0.66, a) * g, 0.76)
            L.tono(paso(0.70, 0.73, ruido(p * np.array([80, 40, 80]) + 7)) * g, 1.16)
            m = g * (z > 0.08)
            d = estrella(x, y - 0.214, 0.025)
            L.pinta(dentro(d) * m, pal["rojo"] * 1.12)
            L.linea(trazo(d, 0.0013) * m)
            t = (np.arctan2(x, y - 0.214) + np.pi / 5) % (2 * np.pi / 5) - np.pi / 5
            L.tono(dentro(d) * m * (t > 0), 0.78)
            return
        if nac in ("us", "uk"):
            malla_red(L, p, fuera, pal, 0.21 if nac == "us" else 0.17)
        else:
            # Desconchones y reflejo pintado
            r = ruido(p, 26) * 0.6 + ruido(p, 60) * 0.4
            L.tono(paso(0.66, 0.68, r) * fuera, 1.22)
            L.tono(paso(0.68, 0.70, ruido(p + 5, 22)) * fuera, 0.84)
        if nac == "us" or nac == "ru":
            m = fuera * (z > 0.07)
            d = estrella(x, y - (0.222 if nac == "us" else 0.224), 0.024 if nac == "us" else 0.027)
            L.pinta(dentro(d) * m, pal["blanco"] if nac == "us" else pal["rojo"] * 1.1)
            L.linea(trazo(d, 0.0011) * m)
            if nac == "us":
                L.pinta(dentro(np.abs(y - 0.180 - 0.0 * x) - 0.006) * fuera * (z > 0.05), pal["correa"])
                L.linea(trazo(np.abs(y - 0.180) - 0.0065, 0.001) * fuera * (z > 0.05))
        if nac == "de":
            # Escudo tricolor (solo los colores) en el costado derecho
            m = fuera * (x > 0.05)
            u, v = -(z - 0.004), y - 0.214
            d = np.maximum(np.abs(u) - 0.0135 * np.clip(1 - np.clip(-v - 0.002, 0, 1) / 0.022, 0.0, 1) ** 0.6, np.abs(v) - 0.0185)
            diag = v + u * 0.9
            L.pinta(dentro(d) * m, pal["blanco"])
            L.pinta(dentro(d) * dentro(0.0065 - diag) * m, pal["negro"])
            L.pinta(dentro(d) * dentro(diag + 0.0065) * m, pal["rojo"])
            L.linea(trazo(d, 0.0013) * m)
        if nac != "us" and nac != "uk":
            for rz, ry in ((0.055, 0.205), (-0.055, 0.205), (0.0, 0.250)) if nac == "ru" else ((0.052, 0.198), (0.036, 0.222), (-0.075, 0.190)):
                d = np.hypot(z - rz, y - ry)
                m = fuera * (np.abs(x) > 0.05)
                L.tono(dentro(d - 0.0045) * m, 1.25)
                L.linea(trazo(d - 0.0050, 0.0010) * m)
        L.linea(trazo(np.abs(p[:, 1] - 0.105) - 0.006, 0.0008) * (reg == "correa"))
        manchas(L, p, fuera, 1.15, 0.86, 0.6)
    return P, pinta, (-0.20, -0.02, -0.21), (0.20, 0.33, 0.21), 1300, 1.25


# ---------------------------------------------------------------- Extremidades
def pierna(nac):
    """De la cadera (origen) al tobillo (y = -0.84); la rodilla está en -0.44."""
    boot = nac in ("de", "ru")
    corte = {"de": -0.585, "ru": -0.560}.get(nac, -0.625)
    ys = [corte - 0.03, corte, corte + 0.035, -0.52, -0.44, -0.30, -0.12, 0.0, 0.07]
    rs = [0.055, 0.070, 0.094, 0.096, 0.087, 0.096, 0.108, 0.110, 0.085]
    def pant(p):
        y = p[..., 1]
        r = np.interp(y, ys, rs)
        z0 = 0.012 * np.exp(-((y + 0.42) / 0.09) ** 2) - 0.012 * np.exp(-((y + 0.62) / 0.1) ** 2)
        d = np.hypot(p[..., 0], p[..., 2] - z0) - r
        return np.maximum(d * 0.85, np.maximum(ys[0] - y, np.linalg.norm(p - np.array([0, 0.0, 0]), axis=-1) - 0.112 - np.clip(-y, 0, 1)))
    tela = lambda p: np.maximum(pliegue(p, 12, 0.9, 0.05), pliegue(p + 0.31, 17, 1.2, 0.03) * np.maximum(np.exp(-((p[..., 1] + 0.45) / 0.10) ** 2), np.exp(-((p[..., 1] - corte - 0.05) / 0.07) ** 2)) > 0.5) * 1.0
    cana = [(-0.88, 0.044), (-0.80, 0.047), (-0.74, 0.056), (-0.66, 0.064), (corte + 0.02, 0.066 if not boot else 0.074)]
    def baja(p):
        y = p[..., 1]
        r = np.interp(y, [a for a, _ in cana], [b for _, b in cana])
        d = np.hypot(p[..., 0], p[..., 2] + 0.010 * np.exp(-((y + 0.66) / 0.09) ** 2)) - r
        return np.maximum(d * 0.9, entre(y, -0.875, corte + (0.02 if not boot else 0.012)))
    P = [Parte(pant, "pantalon", tela), Parte(baja, "polaina", (lambda p: pliegue(p, 26, 0.8, 0.02)) if boot else None)]
    if nac in ("us", "uk"):
        P.append(Parte(lambda p: np.maximum(pant(p) - 0.011, caja(p, (0.09, -0.20, 0.0), (0.09, 0.085, 0.062), 0.012)), "pantalon", tela))

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        t = (reg == "pantalon") * 1.0
        # Costura lateral
        L.linea(trazo(z + 0.006, 0.0010) * t * (np.abs(n[:, 0]) > 0.3) * 0.7 * ~((x > 0) & (np.abs(y + 0.2) < 0.085) & (nac in ("us", "uk"))))
        if nac in ("us", "uk"):
            bolsillo(L, z, y, t * paso(0.1, 0.3, n[:, 0]), 0.0, -0.20, 0.061, 0.084, 0.28)
        b = (reg == "polaina") * 1.0
        th = np.arctan2(x, z)
        if nac in ("us", "uk"):
            # Polaina de lona: ojales y cordón por fuera, correa bajo el pie
            lado = b * (n[:, 0] > 0.2)
            L.linea(trazo(z - 0.012) * lado)
            for k in np.arange(-0.83, corte - 0.01, 0.034):
                d = np.hypot(z - 0.022, y - k)
                L.pinta(dentro(d - 0.0045) * lado, pal["metal"] * 0.7)
                L.linea(trazo(d - 0.005, 0.0008) * lado)
                L.linea(trazo(seg(z, y, (0.022, k), (0.004, k + 0.017)), 0.0010) * lado)
            for k in (-0.655, -0.80):
                L.pinta(dentro(np.abs(y - k) - 0.0075) * b, pal["correa"])
                L.linea(trazo(np.abs(y - k) - 0.008, 0.0010) * b)
        else:
            # Caña de cuero con brillo pintado
            L.linea(trazo(x, 0.0011) * b * (z < 0))
            L.tono(b * paso(0.60, 0.63, ruido(V(th * 1.6, y * 13, 0 * y + 4))) * (np.abs(th) < 1.6), 1.45)
            L.linea(trazo(y - corte + 0.018, 0.0010) * b)
        manchas(L, p, t, 1.12, 0.80)
        manchas(L, p, b, 1.25, 0.78)
    return P, pinta, (-0.14, -0.885, -0.14), (0.16, 0.13, 0.14), 1500, 0.9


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


def brazo(nac):
    """Del hombro (origen) a la muñeca (y = -0.54); el codo está en -0.29."""
    ys = [-0.545, -0.49, -0.40, -0.31, -0.22, -0.10, 0.0, 0.05]
    rs = [0.047, 0.055, 0.067, 0.071, 0.073, 0.082, 0.082, 0.070]
    def manga(p):
        y = p[..., 1]
        d = np.hypot(p[..., 0], p[..., 2]) - np.interp(y, ys, rs)
        return np.maximum(d * 0.88, np.maximum(-0.535 - y, np.linalg.norm(p, axis=-1) - 0.083 - np.clip(-y, 0, 1)))
    tela = lambda p: np.maximum(pliegue(p, 13, 0.95, 0.045), pliegue(p + 0.21, 19, 1.25, 0.03) * (np.exp(-((p[..., 1] + 0.30) / 0.09) ** 2) + np.exp(-((p[..., 1] + 0.45) / 0.05) ** 2) > 0.5))
    puno = lambda p: np.maximum((np.hypot(p[..., 0], p[..., 2]) - 0.0575) * 0.95, entre(p[..., 1], -0.545, -0.485 if nac != "de" else -0.455))
    P = [Parte(manga, "guerrera", tela), Parte(puno, "guerrera")]

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        L.linea(trazo(z + 0.004, 0.0010) * (x < 0) * 0.8)
        L.linea(trazo(y + 0.538, 0.0010))
        d = np.hypot(z - 0.018, y + 0.508)
        L.pinta(dentro(d - 0.0058) * (x > 0), pal["metal"] * 0.75 if nac == "de" else pal["guerrera"] * 0.6)
        L.linea(trazo(d - 0.0062, 0.0010) * (x > 0))
        L.tono(dentro(y + 0.538), 0.5)
        manchas(L, p, np.ones(len(x)), 1.12, 0.80)
    return P, pinta, (-0.10, -0.555, -0.10), (0.10, 0.10, 0.10), 1000, 1.05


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


def parche(nac):
    """Banderita del brazo derecho (EE. UU.), ceñida a la manga."""
    manga = lambda p: np.abs(np.hypot(p[..., 0], p[..., 2]) - np.interp(p[..., 1], [-0.22, -0.10, 0.0], [0.0755, 0.0835, 0.0835])) - 0.0025
    f = lambda p: np.maximum(manga(p), np.maximum(rect(p[..., 2], p[..., 1], 0.0, -0.095, 0.043, 0.029, 0.002), 0.02 - p[..., 0]))
    galon = lambda p: np.maximum(manga(p), np.maximum(rect(p[..., 2], p[..., 1], 0.0, -0.163, 0.031, 0.027, 0.002), 0.02 - p[..., 0]))

    def pinta(L, p, n, reg, pal):
        x, y, z = p.T
        u, v = (z + 0.042) / 0.084, (y + 0.123) / 0.056  # cantón hacia el frente
        u = 1 - u
        L.pinta(np.ones(len(x)), pal["blanco"])
        L.pinta((np.floor(v * 13) % 2 == 0) * 1.0, pal["rojo"])
        c = (u < 0.42) * (v > 6 / 13)
        L.pinta(c * 1.0, hexa("3b4a68"))
        gu, gv = u / 0.42 * 6, (v - 6 / 13) / (7 / 13) * 5
        L.pinta(c * (np.hypot((gu % 1 - 0.5), (gv % 1 - 0.5)) < 0.26), pal["blanco"])
        L.linea(trazo(rect(z, y, 0, -0.095, 0.0415, 0.0275, 0.002), 0.0012))
        g = (reg == "guerrera") * 1.0
        L.pinta(g, pal["guerrera"] * 0.62)
        for k in (0.0, 0.017):
            L.pinta(dentro(np.abs(y + 0.168 - k + 0.62 * np.abs(z)) - 0.0045) * g * dentro(np.abs(z) - 0.026), hexa("d8b04e"))
        L.linea(trazo(rect(z, y, 0, -0.163, 0.0295, 0.0255, 0.002), 0.0011) * g)
        manchas(L, p, np.ones(len(x)), 1.05, 0.85)
    return [Parte(f, "blanco"), Parte(galon, "guerrera")], pinta, (-0.02, -0.20, -0.06), (0.10, -0.05, 0.06), 200, 2.0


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
    L.tono(1 - paso(0.60, 0.66, occ), 0.72)
    # En la piel basta un tono: con dos, los huecos entre dedos salen negros
    L.tono((1 - paso(0.38, 0.44, occ)) * (reg != "piel"), 0.72)
    L.tono(paso(0.45, 0.5, -n[:, 1]), 0.84)
    # Tinta donde una parte toca con otra
    if len(P) > 1:
        otra = campo.copy()
        otra[k, np.arange(len(p))] = 9
        fuerza = np.array([q.tinta for q in P])[k]
        L.linea((1 - paso(0.0020, 0.0020 + tx, otra.min(0))) * fuerza)
    t = L.tinta[:, None]
    c = np.clip(L.c, 0, 1)
    return c * (1 - t) + (c * 0.16 + np.array([0.035, 0.025, 0.022], np.float32)) * t


def ejercito(nac):
    pal = PAL[nac]
    piezas = [torso(nac), equipo(nac), cabeza(nac), casco(nac), pierna(nac), bota(nac), brazo(nac), mano(nac)]
    piezas += [cabeza(nac, True), apoyo(nac)]
    piezas += {"ru": lambda: [casco(nac, "ushanka"), casco(nac, "pilotka"), torso(nac, True)], "de": lambda: [torso(nac, True)], "us": lambda: [parche(nac)]}.get(nac, list)()
    at = xatlas.Atlas()
    mallas = []
    for P, pinta, lo, hi, caras, dens in piezas:
        v, f, n = malla(P, lo, hi, caras, 0.0045 if dens >= 1.6 else 0.0065)
        mallas.append((v, f, n))
        at.add_mesh(v * dens, f, n)
    co = xatlas.ChartOptions()
    co.max_cost = 4.0
    po = xatlas.PackOptions()
    po.resolution, po.padding, po.bilinear, po.create_image = LADO, 3, True, False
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
        print(f"  {nac} {j}: {len(vo)} vértices, {len(idx)} caras, {len(p)} píxeles", flush=True)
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
