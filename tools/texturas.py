#!/usr/bin/env python3
"""Genera las texturas «pintadas a mano» del juego en assets/texturas/.

Todo sale de este programa (ruido, celdas y trazos): no usa imágenes de nadie.
Uso: python3 tools/texturas.py   (necesita numpy, scipy, opencv y pillow)
"""
import os
import numpy as np
import cv2
from scipy.spatial import cKDTree
from PIL import Image, ImageDraw, ImageFont

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
OUT = os.path.join(RAIZ, "assets", "texturas")
N = 1024
rng = np.random.default_rng(1944)
Y, X = np.mgrid[0:N, 0:N].astype(np.float32)


def ruido(escala, h=N, w=N, beta=0.0):
    """Ruido continuo por los bordes, de media 0 y desviación 1. `escala` en píxeles."""
    f = np.fft.rfft2(rng.standard_normal((h, w)))
    fy, fx = np.fft.fftfreq(h)[:, None], np.fft.rfftfreq(w)[None]
    k = np.sqrt(fx**2 + fy**2)
    filtro = np.exp(-((k * escala) ** 2) * 3)
    if beta:
        filtro = 1 / (1 + (k * escala) ** beta)
    r = np.fft.irfft2(f * filtro, (h, w))
    return ((r - r.mean()) / r.std()).astype(np.float32)


def suave(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def capa(img, color, m):
    """Pinta `color` (0..255) sobre img según la máscara m (0..1)."""
    m = m[..., None]
    img *= 1 - m
    img += np.array(color, np.float32) * m


def trazos(escala, vertical=False):
    """Marcas de pincel plano: ruido estirado, continuo por los bordes."""
    f = np.fft.rfft2(rng.standard_normal((N, N)))
    fy, fx = np.fft.fftfreq(N)[:, None], np.fft.rfftfreq(N)[None]
    a, b = (0.12, 1.0) if vertical else (1.0, 0.12)
    r = np.fft.irfft2(f * np.exp(-((fx * escala * a) ** 2 + (fy * escala * b) ** 2) * 8), (N, N))
    return (r / r.std()).astype(np.float32)


def pinceladas(img, fuerza=0.06, escala=26):
    """Capas de gouache: manchas que se funden, templadas a la luz y frescas a la sombra."""
    n = 0.75 * ruido(escala * 1.3, beta=2.8) + 0.45 * trazos(escala)
    luz = suave(0.2, 1.3, n)[..., None]
    som = suave(0.2, 1.3, -n)[..., None]
    img *= 1 + 1.5 * fuerza * (luz * np.array([1.0, 0.95, 0.72], np.float32) - som * np.array([1.0, 0.86, 0.66], np.float32))


def bordes(m):
    """Línea de tinta en el contorno de una máscara 0..1."""
    gx = np.roll(m, -1, 1) - np.roll(m, 1, 1)
    gy = np.roll(m, -1, 0) - np.roll(m, 1, 0)
    return np.clip(np.hypot(gx, gy) * 1.6, 0, 1)


def guardar(nombre, img, calidad=88):
    img = np.clip(img, 0, 255).astype(np.uint8)
    Image.fromarray(img).save(os.path.join(OUT, nombre + ".jpg"), quality=calidad)


def celdas(pts, ax=1.0, ay=1.0, onda=0.0, esc=20):
    """Voronoi continuo por los bordes: índice, distancia a la junta (px) y centro."""
    P = np.concatenate([pts + [dx * N, dy * N] for dy in (-1, 0, 1) for dx in (-1, 0, 1)])
    t = cKDTree(P * [ax, ay])
    q = np.stack([X + onda * ruido(esc), Y + onda * ruido(esc)], -1).reshape(-1, 2)
    d, i = t.query(q * [ax, ay], k=2)
    a, b = P[i[:, 0]] * [ax, ay], P[i[:, 1]] * [ax, ay]
    junta = ((b - a) * (0.5 * (a + b) - q * [ax, ay])).sum(1) / np.maximum(np.linalg.norm(b - a, axis=1), 1e-3)
    dx, dy = (q - P[i[:, 0]]).T
    r = lambda v: v.reshape(N, N).astype(np.float32)
    return (i[:, 0] % len(pts)).reshape(N, N), r(junta), r(dx), r(dy)


def dispersos(n, vueltas=4, ax=1.0, ay=1.0):
    """Puntos repartidos con cierta regularidad (relajación de Lloyd)."""
    p = rng.random((n, 2)) * N
    g = rng.random((60000, 2)) * N
    for _ in range(vueltas):
        P = np.concatenate([p + [dx * N, dy * N] for dy in (-1, 0, 1) for dx in (-1, 0, 1)])
        _, i = cKDTree(P * [ax, ay]).query(g * [ax, ay])
        for k in range(n):
            s = i == k + 4 * n
            if s.any():
                p[k] = g[s].mean(0)
    return p


TINTA = (62, 46, 40)
# En el escenario no hay línea negra: las juntas son del mismo pigmento, más oscuro
JUNTA = (122, 94, 80)


# ---------------------------------------------------------------- Sillería (4 m)
def silleria():
    filas = np.cumsum([0] + list(rng.uniform(0.8, 1.2, 12)))
    filas = filas / filas[-1] * N
    wx, wy = X + 2.6 * ruido(26), Y + 2.6 * ruido(26)
    wy = wy % N
    fila = np.clip(np.searchsorted(filas, wy.ravel(), side="right").reshape(N, N) - 1, 0, 11)
    arriba = wy - filas[fila]
    abajo = filas[fila + 1] - wy
    lado = np.zeros((N, N), np.float32)
    ident = np.zeros((N, N), int)
    for f in range(12):
        c = np.cumsum(rng.uniform(0.6, 1.5, rng.integers(6, 9)))
        c = c / c[-1] * N
        x = (wx + rng.random() * N) % N
        k = np.clip(np.searchsorted(c, x.ravel()).reshape(N, N), 0, len(c) - 1)
        ini = np.concatenate([[0], c[:-1]])
        s = fila == f
        lado[s] = np.minimum(x - ini[k], c[k] - x)[s]
        ident[s] = (k + f * 16)[s]
    # Esquinas redondeadas: distancia a la junta como en un cojín
    v = np.minimum(arriba, abajo)
    r = 13.0
    dist = np.where((v < r) & (lado < r), r - np.hypot(r - np.minimum(v, r), r - np.minimum(lado, r)), np.minimum(v, lado))
    pal = np.array([[228, 206, 168], [220, 196, 158], [234, 214, 180], [212, 192, 160], [222, 192, 156], [206, 194, 172]], np.float32)
    col = pal[rng.integers(0, len(pal), 400)] * rng.uniform(0.95, 1.04, (400, 1))
    img = col[ident].astype(np.float32)
    pinceladas(img, 0.07, 60)
    pinceladas(img, 0.05, 20)
    capa(img, (250, 234, 200), 0.45 * (1 - suave(4, 12, arriba)) * suave(-0.6, 0.8, ruido(40)))
    capa(img, (176, 146, 124), 0.42 * (1 - suave(3, 15, abajo)))
    # Musgo y humedad, a manchas
    capa(img, (168, 164, 116), 0.30 * suave(0.9, 1.9, ruido(80, beta=2.8)))
    junta = 1 - suave(0.4, 4.6, dist + 1.1 * ruido(30))
    capa(img, JUNTA, junta * (0.30 + 0.42 * suave(-0.8, 1.0, ruido(60))))
    guardar("silleria", img)


# ------------------------------------------- Revoco viejo que deja ver la piedra (4 m)
def revoco():
    img = np.ones((N, N, 3), np.float32) * np.array([238, 218, 182], np.float32)
    pinceladas(img, 0.06, 130)
    pinceladas(img, 0.045, 44)
    capa(img, (222, 188, 150), 0.40 * suave(0.3, 1.6, ruido(130, beta=2.8)))
    capa(img, (248, 236, 208), 0.45 * suave(0.5, 1.7, ruido(100, beta=2.8)))
    # Chorretones que bajan y se pierden
    ch = trazos(34, vertical=True)
    capa(img, (188, 164, 140), 0.26 * suave(0.7, 2.0, ch) * suave(-0.4, 1.2, ruido(150)))
    # Donde ha saltado el revoco asoma la piedra, clara y con el borde blando
    n = ruido(150, beta=3.0) + 0.10 * ruido(16)
    m = suave(1.55, 1.68, n)
    i, j, _, dy = celdas(dispersos(260, 3, 1, 1.7), 1, 1.7, 2, 14)
    pal = np.array([[204, 176, 144], [192, 164, 136], [214, 188, 154], [186, 166, 146]], np.float32)
    piedra = pal[rng.integers(0, 4, 260)][i]
    capa(piedra, (228, 206, 172), 0.5 * suave(4, 12, -dy))
    capa(piedra, JUNTA, 0.6 * (1 - suave(0.8, 4.5, j)))
    img = img * (1 - m[..., None]) + piedra * m[..., None]
    capa(img, (150, 118, 98), np.clip(m - np.roll(np.roll(m, 7, 0), 3, 1), 0, 1) * 0.6)
    capa(img, (252, 242, 218), np.clip(m - np.roll(np.roll(m, -4, 0), -2, 1), 0, 1) * 0.4)
    guardar("revoco", img)


# ---------------------------------------------------------------- Mampostería (3 m)
def mamposteria():
    p = dispersos(330, 3, 1, 1.45)
    i, j, dx, dy = celdas(p, 1, 1.45, 3.4, 26)
    pal = np.array([[212, 190, 158], [198, 174, 146], [220, 202, 172], [188, 172, 152], [206, 178, 142]], np.float32)
    img = (pal[rng.integers(0, 5, 330)] * rng.uniform(0.93, 1.05, (330, 1)))[i].astype(np.float32)
    pinceladas(img, 0.06, 24)
    capa(img, (240, 224, 192), 0.5 * suave(4, 18, -dy + 0.25 * -dx) * suave(3, 9, j))
    capa(img, (150, 122, 108), 0.45 * suave(5, 19, dy))
    capa(img, (150, 154, 98), 0.32 * suave(1.0, 1.9, ruido(70, beta=2.8)))
    capa(img, JUNTA, (1 - suave(1.0, 6.5, j + 1.0 * ruido(26))) * 0.72)
    guardar("mamposteria", img)


# ---------------------------------------------------------------- Adoquín (3 m)
def adoquin():
    p = dispersos(420, 7, 1, 1.15)
    i, j, dx, dy = celdas(p, 1, 1.15, 2.8, 24)
    pal = np.array([[212, 194, 168], [200, 182, 160], [220, 202, 176], [192, 178, 162], [206, 184, 154]], np.float32)
    img = (pal[rng.integers(0, 5, 420)] * rng.uniform(0.94, 1.05, (420, 1)))[i].astype(np.float32)
    pinceladas(img, 0.06, 22)
    capa(img, (242, 228, 200), 0.45 * suave(3, 15, -dy - 0.3 * dx) * suave(4, 9, j))
    capa(img, (164, 140, 126), 0.40 * suave(4, 16, dy + 0.3 * dx))
    capa(img, (142, 118, 100), (1 - suave(1.2, 7.0, j + 1.1 * ruido(26))) * 0.80)
    # Hierba en las juntas, a rodales
    capa(img, (142, 148, 88), (1 - suave(1.5, 8.0, j + 1.5 * ruido(12))) * 0.85 * suave(0.5, 1.4, ruido(100, beta=2.8)))
    # Tierra que tapa parte de los adoquines
    m = suave(0.7, 1.5, ruido(110, beta=2.8) + 0.12 * ruido(10))
    tierra = np.ones_like(img) * np.array([208, 184, 150], np.float32)
    pinceladas(tierra, 0.06, 40)
    img = img * (1 - 0.75 * m[..., None]) + tierra * 0.75 * m[..., None]
    guardar("adoquin", img)


# ------------------------------------------------- Tierra removida con cascotes (4 m)
def tierra():
    img = np.ones((N, N, 3), np.float32) * np.array([206, 180, 144], np.float32)
    pinceladas(img, 0.08, 100)
    pinceladas(img, 0.05, 30)
    capa(img, (176, 148, 118), 0.40 * suave(0.4, 1.5, ruido(70, beta=2.8)))
    capa(img, (158, 156, 96), 0.38 * suave(1.0, 1.8, ruido(60, beta=2.8)))
    p = rng.random((900, 2)) * N
    i, j, dx, dy = celdas(p, 1, 1.2, 2.5, 18)
    grande = (rng.random(900) < 0.16)[i]
    s = suave(5, 7.5, j) * grande
    pal = np.array([[222, 204, 174], [200, 178, 150], [212, 190, 160]], np.float32)
    piedra = pal[rng.integers(0, 3, 900)][i]
    capa(piedra, (158, 132, 114), 0.6 * suave(1, 11, dy))
    sombra = np.roll(np.roll(s, 4, 0), -3, 1)
    capa(img, (140, 112, 94), np.clip(sombra - s, 0, 1) * 0.6)
    img = img * (1 - s[..., None]) + piedra * s[..., None]
    guardar("tierra", img)


# ---------------------------------------------------------------- Césped (5 m)
def cesped():
    img = np.ones((N, N, 3), np.float32) * np.array([134, 152, 80], np.float32)
    pinceladas(img, 0.13, 130)
    capa(img, (172, 186, 100), 0.55 * suave(0.2, 1.5, ruido(110, beta=2.8)))
    capa(img, (92, 124, 70), 0.45 * suave(0.4, 1.6, ruido(80, beta=2.8)))
    base = img.copy()
    # Matas a pincel: cada brizna sale del color que tiene debajo, algo más clara o más oscura
    for k in range(9000):
        x, y = rng.random(2) * N
        a = rng.normal(-np.pi / 2, 0.4)
        l = rng.uniform(8, 20)
        c = base[int(y), int(x)] * (rng.uniform(0.86, 0.95) if k % 2 else rng.uniform(1.05, 1.16))
        q = (int(x + l * np.cos(a)), int(y + l * np.sin(a)))
        for ox in (0, -N, N):
            for oy in (0, -N, N):
                if -30 < x + ox < N + 30 and -30 < y + oy < N + 30:
                    cv2.line(img, (int(x + ox), int(y + oy)), (q[0] + ox, q[1] + oy), c.tolist(), 3, cv2.LINE_AA)
    # Flores del prado, en grupos
    g = ruido(70, beta=2.8)
    for _ in range(1500):
        x, y = rng.integers(6, N - 6, 2)
        if g[y, x] > 1.0:
            cv2.circle(img, (int(x), int(y)), int(rng.integers(2, 4)), [(250, 246, 226), (246, 220, 120), (226, 150, 130)][rng.choice(3, p=(0.6, 0.3, 0.1))], -1, cv2.LINE_AA)
    capa(img, (198, 174, 132), suave(1.6, 2.0, ruido(90, beta=2.8)) * 0.7)
    guardar("cesped", img)


# ---------------------------------------------------------------- Pizarra (3 m)
def pizarra():
    filas, cols = 22, 16
    wx, wy = (X + 2.0 * ruido(22)) % N, (Y + 2.0 * ruido(22)) % N
    fh, cw = N / filas, N / cols
    f = np.floor(wy / fh).astype(int) % filas
    x = (wx + (f % 2) * cw / 2) % N
    c = np.floor(x / cw).astype(int) % cols
    dx = np.minimum(x % cw, cw - x % cw)
    dy = wy % fh
    pal = np.array([[138, 146, 150], [126, 136, 142], [150, 154, 154], [118, 130, 138], [158, 154, 146], [136, 142, 140]], np.float32)
    col = pal[rng.integers(0, 6, filas * cols)] * rng.uniform(0.94, 1.06, (filas * cols, 1))
    img = col[f * cols + c].astype(np.float32)
    pinceladas(img, 0.08, 70)
    pinceladas(img, 0.05, 24)
    capa(img, (166, 178, 190), 0.45 * suave(fh - 22, fh - 7, dy) * (1 - suave(fh - 6, fh - 2, dy)))
    capa(img, (66, 74, 96), 0.42 * (1 - suave(1, 15, dy)))
    capa(img, (70, 74, 94), np.maximum(1 - suave(0.6, 3.6, dx), suave(fh - 4.0, fh - 1.0, dy)) * 0.62)
    capa(img, (150, 154, 104), suave(1.1, 1.9, ruido(80, beta=2.8)) * 0.5)
    guardar("pizarra", img)


# ---------------------------------------------------------------- Madera (2 m)
def madera():
    tablas = 8
    w = N / tablas
    k = np.floor(X / w).astype(int)
    dx = np.minimum(X % w, w - X % w)
    pal = np.array([[182, 146, 108], [170, 134, 98], [194, 158, 118], [162, 130, 100]], np.float32)
    img = (pal[rng.integers(0, 4, tablas)] * rng.uniform(0.95, 1.05, (tablas, 1)))[k].astype(np.float32)
    pinceladas(img, 0.05, 60)
    veta = trazos(46, vertical=True) + 0.4 * ruido(60)
    capa(img, (134, 100, 72), 0.36 * suave(0.5, 1.8, veta))
    capa(img, (216, 182, 140), 0.36 * suave(0.6, 1.8, -veta))
    capa(img, (96, 70, 54), (1 - suave(0.8, 5.0, dx)) * 0.8)
    guardar("madera", img)


# ------------------------------------------------- Atlas con transparencia (2048×1024)
def hoja(d, cx, cy, l, a, c):
    """Una pincelada de hoja: ovalada y con la punta blanda."""
    u, v = np.array([np.cos(a), np.sin(a)]), np.array([-np.sin(a), np.cos(a)])
    p = [np.array([cx, cy]) + u * l * (0.5 - 0.5 * np.cos(t)) + v * l * 0.31 * np.sin(t) * (1.15 - 0.3 * (0.5 - 0.5 * np.cos(t))) for t in np.linspace(0, 2 * np.pi, 14, endpoint=False)]
    d.polygon([tuple(q) for q in p], fill=c)


def racimo(n, tonos, r0=0.93, tam=(26, 44)):
    """Ramillete de hojas de 512×512: oscuras detrás, claras delante."""
    im = Image.new("RGBA", (512, 512), tonos[0] + (0,))
    d = ImageDraw.Draw(im)
    for k in range(n):
        t = k / n
        a, r = rng.uniform(0, 2 * np.pi), 215 * np.sqrt(rng.random()) * r0
        bulto = 0.8 + 0.2 * np.sin(a * 5 + 1.3)
        x, y = 256 + r * bulto * np.cos(a), 256 + r * bulto * np.sin(a) * 0.9
        luz = t * 0.75 + 0.35 * (256 - y) / 256 + rng.uniform(-0.18, 0.18)
        c = tonos[int(np.clip(luz * len(tonos), 0, len(tonos) - 1))]
        hoja(d, x, y, rng.uniform(*tam), rng.uniform(0, 2 * np.pi), c + (255,))
    return im


def atlas():
    A = Image.new("RGBA", (2048, 1024), (128, 128, 128, 0))
    verdes = [(58, 88, 60), (76, 112, 62), (104, 140, 68), (142, 170, 80), (188, 202, 108)]
    A.paste(racimo(520, verdes), (0, 0))
    A.paste(racimo(430, verdes, 0.88, (30, 50)), (512, 0))
    hiedra = [(52, 82, 56), (72, 106, 60), (98, 134, 66), (138, 164, 84)]
    A.paste(racimo(260, hiedra, 0.95, (30, 46)), (1024, 0))
    # Ventana alta de seis cristales, 256×512
    for ox, rota in ((1536, False), (1792, True)):
        v = Image.new("RGBA", (256, 512), (226, 212, 184, 255))
        d = ImageDraw.Draw(v)
        for f in range(4):
            for c in range(2):
                x0, y0 = 18 + c * 114, 16 + f * 123
                x1, y1 = x0 + 104, y0 + 113
                base = np.array([84, 112, 134]) + rng.integers(-8, 10)
                d.rectangle((x0, y0, x1, y1), fill=tuple(int(q) for q in base) + (255,))
                if rota and rng.random() < 0.6:
                    d.rectangle((x0, y0, x1, y1), fill=(66, 70, 86, 255))
                    for _ in range(3):
                        e = rng.integers(0, 3)
                        px = [(x0, y1), (x0 + rng.integers(20, 60), y1), (x0, y1 - rng.integers(30, 80))]
                        if e == 1:
                            px = [(x1, y0), (x1 - rng.integers(20, 60), y0), (x1, y0 + rng.integers(30, 80))]
                        d.polygon(px, fill=(124, 154, 178, 255))
                else:
                    # Reflejo del cielo en diagonal
                    d.polygon([(x0, y0 + 62), (x0 + 66, y0), (x1, y0), (x0, y1)], fill=(116, 150, 172, 255))
                    d.polygon([(x0, y0 + 34), (x0 + 36, y0), (x0 + 54, y0), (x0, y0 + 52)], fill=(176, 206, 216, 255))
                d.rectangle((x0, y0, x1, y1), outline=(118, 96, 82, 255), width=4)
                d.rectangle((x0, y0, x1, y0 + 9), fill=(64, 82, 104, 255))
        d.rectangle((0, 0, 255, 511), outline=(118, 96, 82, 255), width=5)
        A.paste(v, (ox, 0))
    # Contraventana (128×512), puerta (256×512)
    s = Image.new("RGBA", (128, 512), (112, 142, 154, 255))
    d = ImageDraw.Draw(s)
    for y in range(26, 490, 17):
        if 246 < y < 266:
            continue
        d.rectangle((18, y, 110, y + 11), fill=(140, 168, 176, 255))
        d.line((18, y + 13, 110, y + 13), fill=(82, 108, 124, 255), width=4)
    d.rectangle((0, 0, 127, 511), outline=(76, 98, 114, 255), width=6)
    d.rectangle((15, 20, 112, 246), outline=(76, 98, 114, 255), width=3)
    d.rectangle((15, 266, 112, 492), outline=(76, 98, 114, 255), width=3)
    for _ in range(26):
        x, y = rng.integers(8, 110), rng.integers(8, 490)
        d.ellipse((x, y, x + rng.integers(3, 12), y + rng.integers(3, 16)), fill=(160, 178, 178, 255))
    A.paste(s, (1536, 512))
    p = Image.new("RGBA", (256, 512), (138, 104, 76, 255))
    d = ImageDraw.Draw(p)
    for x in range(0, 256, 43):
        d.rectangle((x, 0, x + 42, 511), fill=tuple(int(q) for q in np.array([140, 106, 76]) + rng.integers(-12, 14)) + (255,))
        d.line((x, 0, x, 511), fill=(92, 66, 50, 255), width=4)
        for _ in range(5):
            y = rng.integers(0, 460)
            d.line((x + rng.integers(8, 36), y, x + rng.integers(8, 36), y + rng.integers(30, 90)), fill=(114, 84, 62, 255), width=2)
    for y in (90, 400):
        d.rectangle((0, y, 255, y + 34), fill=(122, 90, 64, 255), outline=(92, 66, 50, 255), width=4)
    d.ellipse((204, 246, 228, 270), fill=(60, 56, 58, 255), outline=(30, 26, 26, 255), width=3)
    d.rectangle((0, 0, 255, 511), outline=(88, 64, 50, 255), width=6)
    A.paste(p, (1664, 512))
    # Rótulo de Carentan (512×192)
    r = Image.new("RGBA", (512, 192), (0, 0, 0, 0))
    d = ImageDraw.Draw(r)
    d.rounded_rectangle((3, 3, 508, 188), 20, fill=(120, 98, 78, 255), outline=(44, 34, 32, 255), width=5)
    d.rounded_rectangle((16, 16, 495, 175), 14, fill=(228, 208, 172, 255), outline=(96, 76, 62, 255), width=3)
    f = ImageFont.truetype(os.path.join(RAIZ, "assets/fonts/Outfit-Bold.ttf"), 80)
    w = d.textlength("CARENTAN", font=f)
    d.text(((512 - w) / 2, 50), "CARENTAN", font=f, fill=(58, 52, 52, 255))
    a = np.array(r).astype(np.float32)
    n = ruido(30, 192, 512, beta=2.4)
    m = suave(0.9, 0.98, n) * (a[..., 3] > 0) * 0.5
    a[..., :3] = a[..., :3] * (1 - m[..., None]) + np.array([170, 138, 108]) * m[..., None]
    r = Image.fromarray(a.astype(np.uint8))
    d = ImageDraw.Draw(r)
    for x, y in ((34, 34), (478, 34), (34, 158), (478, 158)):
        d.ellipse((x - 7, y - 7, x + 7, y + 7), fill=(84, 72, 66, 255), outline=(40, 32, 30, 255), width=2)
    A.paste(r, (0, 512))
    # Rótulos de comercios (512×128) y carteles (256×320), con nombres inventados
    for k, (t, fondo, tinta) in enumerate((("BOULANGERIE", (134, 62, 48), (240, 220, 180)), ("CAFÉ DU PONT", (52, 78, 74), (240, 222, 176)), ("TABAC", (150, 54, 44), (244, 228, 190)))):
        s = Image.new("RGBA", (512, 100), fondo + (255,))
        d = ImageDraw.Draw(s)
        f = ImageFont.truetype(os.path.join(RAIZ, "assets/fonts/Lora-Bold.ttf"), 58)
        w = d.textlength(t, font=f)
        d.text(((512 - w) / 2, 10), t, font=f, fill=tinta + (255,))
        d.rectangle((0, 0, 511, 99), outline=(44, 34, 32, 255), width=5)
        d.rectangle((11, 11, 500, 88), outline=tinta + (255,), width=2)
        A.paste(s, (0, 712 + k * 104))
    for k, (t, fondo) in enumerate((("BAL|14|JUILLET", (196, 74, 52)), ("CIRQUE|DE LA|MANCHE", (62, 98, 128)))):
        c = Image.new("RGBA", (240, 320), (232, 214, 178, 255))
        d = ImageDraw.Draw(c)
        d.rectangle((14, 14, 225, 200), fill=fondo + (255,))
        d.ellipse((60, 40, 180, 160), fill=(238, 200, 110, 255), outline=(70, 50, 44, 255), width=4)
        f = ImageFont.truetype(os.path.join(RAIZ, "assets/fonts/Outfit-Bold.ttf"), 34)
        for q, linea in enumerate(t.split("|")):
            d.text(((240 - d.textlength(linea, font=f)) / 2, 202 + q * 34), linea, font=f, fill=(60, 48, 46, 255))
        d.polygon([(240, 0), (240, 60), (196, 0)], fill=(0, 0, 0, 0))
        d.rectangle((0, 0, 239, 319), outline=(60, 48, 44, 255), width=4)
        A.paste(c, (540 + k * 256, 540))
    # El color de las hojas se extiende por debajo de lo transparente (sin halos)
    a = np.array(A)
    vacio = a[..., 3] < 128
    a[vacio & (Y[:1, 0:1] >= 0), :3] = np.where(np.arange(2048)[None, :, None] < 1536, np.array([80, 100, 50]), np.array([150, 130, 110])).repeat(1024, 0)[vacio]
    Image.fromarray(a).save(os.path.join(OUT, "atlas.png"))


def campo():
    """Trigo y hierba alta: van en el hueco libre del atlas ya hecho."""
    r = np.random.default_rng(44)
    f = os.path.join(OUT, "atlas.png")
    A = Image.open(f)
    for y0, alto, n, tonos, fondo in (
        (516, 246, 300, [(150, 104, 48), (184, 134, 62), (212, 164, 80), (232, 192, 108)], (190, 146, 72)),
        (774, 246, 260, [(70, 92, 44), (92, 116, 52), (122, 144, 64), (152, 170, 84)], (100, 124, 58)),
    ):
        im = Image.new("RGBA", (488, alto), fondo + (0,))
        d = ImageDraw.Draw(im)
        for k in range(n):
            t = k / n
            x = r.uniform(12, 476)
            # Más baja hacia los lados: así no se ve el corte recto del recorte
            borde = np.clip(min(x - 12, 476 - x) / (60 if y0 < 700 else 200), 0, 1) ** 0.6
            h = alto * r.uniform(0.62, 0.97) * (1 - 0.12 * t) * (0.3 + 0.7 * borde)
            dx = r.uniform(-26, 26)
            c = tonos[int(np.clip(t * 1.6 + r.uniform(-0.6, 2.6), 0, 3))]
            px = lambda q: (x + dx * q * q, alto - h * q)
            w = 5 if y0 < 700 else 8
            # Tallo u hoja: ancha abajo y en punta
            izq = [(px(q)[0] - w * (1 - q) / 2 - 1, px(q)[1]) for q in np.linspace(0, 1, 7)]
            der = [(px(q)[0] + w * (1 - q) / 2 + 1, px(q)[1]) for q in np.linspace(1, 0, 7)]
            d.polygon(izq + der, fill=c + (255,))
            if y0 < 700:
                for q in np.linspace(0.76, 0.98, 6):
                    cx, cy = px(q)
                    e = tonos[min(3, tonos.index(c) + 1)]
                    for s in (-1, 1):
                        d.polygon([(cx, cy + 7), (cx + s * 8, cy), (cx + s * 3, cy - 10), (cx, cy - 3)], fill=e + (255,))
                cx, cy = px(1.0)
                d.line((cx, cy, cx + dx * 0.3, max(cy - 14, 0)), fill=c + (255,), width=2)
        A.paste(im, (1044, y0))
    A.save(f)


# ------------------------------------------------- Cielo pintado (4096×1024)
def cielo():
    """Panorama de 360°; v=0 cénit, v=1 horizonte. Cúmulos hechos de bolas."""
    W, H = 4096, 1024
    v = np.linspace(0, 1, H, dtype=np.float32)[:, None, None]
    img = np.zeros((H, W, 3), np.float32)
    paradas = [(0, (44, 108, 190)), (0.45, (82, 156, 218)), (0.8, (142, 202, 232)), (1, (214, 232, 232))]
    for (a, ca), (b, cb) in zip(paradas, paradas[1:]):
        t = np.clip((v - a) / (b - a), 0, 1)
        s = (v >= a) & (v <= b)
        img = np.where(s, np.array(ca) * (1 - t) + np.array(cb) * t, img)
    img = np.ascontiguousarray(img).astype(np.float32)
    # Velos altos
    n = cv2.resize(ruido(60, 256, 1024, beta=2.2), (W, H), interpolation=cv2.INTER_CUBIC)
    alfa = 0.28 * suave(0.7, 1.7, n) * suave(0.05, 0.4, v[..., 0])
    capa(img, (236, 242, 250), alfa)
    warp = [cv2.resize(ruido(46, 512, 1024, beta=3.2), (W // 2, H), interpolation=cv2.INTER_CUBIC) for _ in range(2)]

    def nube(cx, base, tam, tenue):
        """Una nube: altura = máximo de semiesferas, luz por la normal, en tres tonos."""
        w, h = int(tam * 3.4), int(tam * 2.0)
        yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
        ox, oy = rng.integers(0, W // 2 - 1), rng.integers(0, 200)
        ix = (np.arange(w) + ox) % (W // 2)
        iy = (np.arange(h) + oy) % H
        am = tam * 0.022
        xw, yw = xx + warp[0][iy][:, ix] * am, yy + warp[1][iy][:, ix] * am
        alt = np.full((h, w), -1e3, np.float32)
        suelo = h * 0.86
        # Coliflor: bolas grandes que llevan otras encima, y estas otras
        bolas = []
        for _ in range(13):
            t = rng.uniform(-1, 1)
            r = tam * rng.uniform(0.22, 0.38) * (1 - 0.5 * abs(t))
            bolas.append((w / 2 + t * tam * 1.2, suelo - r * rng.uniform(0.3, 0.9) - tam * 0.8 * (1 - abs(t)) ** 1.3 * rng.random(), r))
        for nivel, cuantas in ((bolas[:], 9), (None, 4)):
            for bx, by, r in nivel or bolas[13:]:
                for _ in range(cuantas):
                    a = rng.uniform(-np.pi * 1.05, 0.05)
                    bolas.append((bx + r * 0.82 * np.cos(a), by + r * 0.82 * np.sin(a), r * rng.uniform(0.3, 0.52)))
        for bx, by, r in bolas:
            X0, X1, Y0, Y1 = (int(np.clip(v, 0, m)) for v, m in ((bx - r - tam * 0.1, w), (bx + r + tam * 0.1, w), (by - r - tam * 0.1, h), (by + r + tam * 0.1, h)))
            z = np.s_[Y0:Y1, X0:X1]
            q = r * r - (xw[z] - bx) ** 2 - (yw[z] - by) ** 2
            alt[z] = np.maximum(alt[z], np.where(q > 0, np.sqrt(np.maximum(q, 0)) + r * 0.25, -1e3))
        dentro = (alt > 0).astype(np.float32)
        a = cv2.GaussianBlur(dentro, (0, 0), max(1.0, tam * 0.005))
        # La panza se deshace en el cielo
        a *= 1 - suave(suelo - tam * 0.34, suelo + tam * 0.05, yw + warp[0][iy][:, ix] * tam * 0.05)
        alto = np.where(alt > 0, alt, 0).astype(np.float32)
        def luces(borron):
            hh = cv2.GaussianBlur(alto, (0, 0), borron)
            gx, gy = cv2.Sobel(hh, cv2.CV_32F, 1, 0) / 8, cv2.Sobel(hh, cv2.CV_32F, 0, 1) / 8
            nz = 1 / np.sqrt(1 + gx**2 + gy**2)
            return (gx * 0.45 + gy * 0.75) * nz + 0.45 * nz
        # El bulto entero manda; las bolas pequeñas solo lo pican
        luz = 0.62 * luces(tam * 0.085) + 0.38 * luces(max(1.5, tam * 0.022)) + 0.62 * (suelo - yy) / h - 0.20
        c = np.ones((h, w, 3), np.float32) * np.array([158, 182, 212], np.float32)
        capa(c, (190, 208, 228), suave(0.02, 0.26, luz))
        capa(c, (230, 234, 238), suave(0.24, 0.46, luz))
        capa(c, (255, 251, 240), suave(0.46, 0.64, luz))
        x0, y0 = int(cx - w / 2), int(base - suelo)
        cols = (np.arange(w) + x0) % W
        fil = np.arange(h) + y0
        ok = (fil >= 0) & (fil < H)
        d = img[fil[ok]][:, cols]
        m = (a[ok] * (1 - tenue))[..., None]
        nc = c[ok]
        # Hacia el horizonte se funden con la calima
        cal = suave(0.72, 1.0, fil[ok] / H)[:, None, None] * 0.55
        nc = nc * (1 - cal) + np.array([212, 222, 234]) * cal
        img[np.ix_(fil[ok], cols)] = d * (1 - m) + nc * m

    for k in range(30):
        nube(rng.uniform(0, W), rng.uniform(960, 1010), rng.uniform(70, 120), 0.25)
    for k in range(16):
        nube(k * W / 16 + rng.uniform(-90, 90), rng.uniform(800, 930), rng.uniform(130, 220), 0.05)
    for k in range(9):
        nube(k * W / 9 + rng.uniform(-150, 150), rng.uniform(520, 720), rng.uniform(210, 340), 0.0)
    for k in range(5):
        nube(k * W / 5 + rng.uniform(-250, 250), rng.uniform(270, 380), rng.uniform(170, 260), 0.0)
    guardar("cielo", img, 86)


# ------------------------------------------------- Túnez: cal, arena y zoco
def cal():
    """Encalado a brochazos sobre adobe."""
    img = np.ones((N, N, 3), np.float32) * np.array([246, 236, 216], np.float32)
    pinceladas(img, 0.035, 80)
    pinceladas(img, 0.03, 24)
    capa(img, (226, 204, 168), 0.6 * suave(0.55, 0.7, ruido(70, beta=2.6)))
    # Donde ha saltado la cal se ve el adobe
    m = suave(1.95, 2.0, ruido(80, beta=2.8) + 0.3 * ruido(12))
    adobe = np.ones_like(img) * np.array([204, 156, 108], np.float32)
    pinceladas(adobe, 0.08, 16)
    img = img * (1 - m[..., None]) + adobe * m[..., None]
    capa(img, (150, 116, 88), bordes(m) * 0.8)
    # Grietas sueltas
    for _ in range(9):
        x, y = rng.random(2) * N
        a = rng.uniform(0.6, 2.4)
        p = [(x, y)]
        for _ in range(14):
            a += rng.normal(0, 0.45)
            x, y = x + 13 * np.cos(a), y + 13 * np.sin(a)
            p.append((x, y))
        cv2.polylines(img, [np.array(p, np.int32)], False, (168, 140, 112), 2, cv2.LINE_AA)
    guardar("cal", img)


def arena():
    img = np.ones((N, N, 3), np.float32) * np.array([222, 186, 134], np.float32)
    pinceladas(img, 0.05, 90)
    # Ondas del viento
    f = 2 * np.pi * (Y * 14 + X * 3) / N + 1.5 * ruido(110, beta=2.8)
    capa(img, (238, 208, 158), 0.45 * suave(0.45, 0.6, np.sin(f)) * suave(-0.3, 0.6, ruido(120)))
    capa(img, (194, 154, 108), 0.4 * suave(0.75, 0.9, np.sin(f + 1.2)) * suave(-0.3, 0.6, ruido(120)))
    p = rng.random((420, 2)) * N
    i, j, dx, dy = celdas(p, 1, 1.2, 1.5, 10)
    s = suave(9, 11, j) * (rng.random(420) < 0.16)[i]
    capa(img, (190, 156, 118), s)
    capa(img, (120, 92, 70), bordes(s) * 0.6)
    guardar("arena", img)


def nieve():
    """Nieve pisada, con huellas azuladas y algo de barro."""
    img = np.ones((N, N, 3), np.float32) * np.array([232, 238, 246], np.float32)
    pinceladas(img, 0.025, 100)
    capa(img, (204, 216, 234), 0.7 * suave(0.35, 0.5, ruido(60, beta=2.6)))
    capa(img, (250, 251, 253), 0.8 * suave(0.7, 0.8, ruido(44, beta=2.6)))
    for _ in range(120):
        x, y = rng.random(2) * N
        a = np.degrees(rng.normal(-np.pi / 2, 0.6))
        cv2.ellipse(img, (int(x), int(y)), (13, 6), a, 0, 360, (186, 200, 222), -1, cv2.LINE_AA)
        cv2.ellipse(img, (int(x) + 2, int(y) + 2), (10, 4), a, 0, 360, (212, 221, 236), -1, cv2.LINE_AA)
    capa(img, (170, 152, 138), 0.35 * suave(1.7, 1.9, ruido(50, beta=2.6)))
    guardar("nieve", img)


def ladrillo():
    """Ladrillo viejo a hiladas, 16 por lado."""
    filas, cols = 32, 8
    a, l = N // filas, N // cols
    img = np.ones((N, N, 3), np.float32) * np.array([188, 172, 156], np.float32)
    pal = np.array([[164, 92, 70], [150, 80, 62], [176, 104, 78], [138, 76, 62], [184, 118, 90]], np.float32)
    for f in range(filas):
        for c in range(cols + 1):
            x = c * l - (l // 2 if f % 2 else 0)
            col = pal[(f * 7 + (c % cols) * 3 + (f * c) % 5) % 5] * (0.92 + 0.16 * ((f * 13 + (c % cols) * 29) % 7) / 7)
            cv2.rectangle(img, (x + 3, f * a + 3), (x + l - 4, f * a + a - 4), tuple(float(q) for q in col), -1)
            cv2.rectangle(img, (x + 3, f * a + 3), (x + l - 4, f * a + a - 4), (74, 50, 46), 2, cv2.LINE_AA)
            cv2.line(img, (x + 6, f * a + 7), (x + l - 9, f * a + 7), tuple(float(min(q * 1.16, 255)) for q in col), 3)
    pinceladas(img, 0.07, 60)
    capa(img, (96, 78, 76), 0.4 * suave(0.9, 1.1, ruido(80, beta=2.6)))
    guardar("ladrillo", img)


def ladrillo_fino():
    """El mismo ladrillo a la mitad de tamaño, para los bloques de pisos."""
    v = cv2.resize(np.array(Image.open(os.path.join(OUT, "ladrillo.jpg"))), (N // 2, N // 2), interpolation=cv2.INTER_AREA)
    # Anaranjado y claro, como el de los adosados del parque
    v = np.clip(v.astype(np.float32).mean(-1, keepdims=True) * np.array([1.62, 0.92, 0.68]), 0, 255)
    guardar("ladrillo_fino", np.tile(v, (2, 2, 1)))


def zigzag():
    """Adoquín de hormigón que encaja en zigzag, pajizo con una banda rojiza (2,7 m)."""
    r = np.random.default_rng(77)
    cols, filas = 10, 20
    w, h = N / cols, N / filas
    fila = np.floor(Y / h).astype(int)
    onda = lambda x: np.clip(np.abs(((x / w) % 1) * 2 - 1) * 2.4 - 0.7, 0, 1) * 13
    v = Y + onda(X)
    f = np.floor(v / h).astype(int)
    u = X + (f % 2) * w * 0.5 + 5 * np.sign(np.sin(v / h * 2 * np.pi))
    c = np.floor(u / w).astype(int)
    j = np.minimum(np.minimum(v % h, h - v % h), np.minimum(u % w, w - u % w))
    f, c = f % filas, c % cols
    tono = r.uniform(0.88, 1.08, (filas, cols))
    roja = (c >= 7) | ((f >= 16) & (c % 5 < 3))
    img = np.where(roja[..., None], (176, 122, 112), (204, 188, 152)).astype(np.float32) * tono[f, c][..., None]
    pinceladas(img, 0.06, 18)
    capa(img, (236, 224, 194), 0.4 * suave(5, 9, j) * suave(0.0, 0.35, 0.35 - (v % h) / h))
    capa(img, (92, 96, 62), 0.92 * (1 - suave(1.6, 4.2, j + 0.8 * ruido(20))))
    capa(img, (150, 150, 92), 0.35 * suave(1.0, 1.4, ruido(70, beta=2.6)))
    guardar("zigzag", img)


def lago():
    """El atlas en euskera con las hojas en gris: en el lago cada árbol pone su color."""
    A = np.array(Image.open(os.path.join(OUT, "atlas_euskal.png"))).astype(np.float32)
    z = A[0:512, 0:1024]
    z[..., :3] = 96 + 159 * np.clip((z[..., :3].mean(-1, keepdims=True) - 45) / 100, 0, 1)
    Image.fromarray(A.astype(np.uint8)).save(os.path.join(OUT, "atlas_lago.png"))


def zoco():
    """Puerta, celosía, alfombra y hoja de palmera, en los huecos del atlas."""
    r = np.random.default_rng(43)
    f = os.path.join(OUT, "atlas.png")
    A = Image.open(f)
    tinta = (40, 38, 48, 255)
    p = Image.new("RGBA", (128, 248), (238, 226, 200, 255))
    d = ImageDraw.Draw(p)
    # Marco de arco de herradura y dos hojas azules claveteadas
    d.rectangle((6, 74, 121, 247), fill=(212, 164, 84, 255))
    d.ellipse((2, 4, 125, 127), fill=(212, 164, 84, 255), outline=tinta, width=3)
    d.rectangle((17, 78, 110, 247), fill=(58, 112, 160, 255), outline=tinta, width=3)
    d.ellipse((14, 18, 113, 117), fill=(58, 112, 160, 255), outline=tinta, width=3)
    d.rectangle((20, 78, 107, 112), fill=(58, 112, 160, 255))
    d.line((64, 20, 64, 247), fill=tinta, width=3)
    for y in range(40, 240, 22):
        for x in (30, 44, 84, 98):
            if y > 60 or 40 < x < 90:
                d.ellipse((x - 3, y - 3, x + 3, y + 3), fill=(30, 44, 66, 255))
    d.ellipse((50, 150, 60, 164), outline=(226, 190, 104, 255), width=3)
    d.ellipse((68, 150, 78, 164), outline=(226, 190, 104, 255), width=3)
    A.paste(p, (1920, 512))
    v = Image.new("RGBA", (128, 128), (70, 124, 172, 255))
    d = ImageDraw.Draw(v)
    d.rectangle((14, 14, 113, 113), fill=(36, 34, 48, 255), outline=tinta, width=3)
    for q in range(-100, 128, 17):
        d.line((14 + q, 14, 114 + q, 114), fill=(96, 148, 190, 255), width=5)
        d.line((114 - q, 14, 14 - q, 114), fill=(82, 134, 178, 255), width=5)
    for c in ((0, 0, 127, 13), (0, 114, 127, 127), (0, 0, 13, 127), (114, 0, 127, 127)):
        d.rectangle(c, fill=(70, 124, 172, 255))
    d.rectangle((0, 0, 127, 127), outline=tinta, width=4)
    d.rectangle((13, 13, 114, 114), outline=tinta, width=3)
    A.paste(v, (1920, 764))
    a = Image.new("RGBA", (128, 128), (168, 50, 40, 255))
    d = ImageDraw.Draw(a)
    d.rectangle((8, 8, 119, 119), outline=(232, 188, 96, 255), width=5)
    d.rectangle((18, 18, 109, 109), outline=(44, 66, 104, 255), width=6)
    for t, c in ((38, (232, 188, 96)), (28, (44, 66, 104)), (18, (222, 206, 170)), (9, (168, 50, 40))):
        d.polygon([(64, 64 - t), (64 + t, 64), (64, 64 + t), (64 - t, 64)], fill=c + (255,))
    for x in (30, 98):
        for y in (30, 98):
            d.polygon([(x, y - 8), (x + 8, y), (x, y + 8), (x - 8, y)], fill=(232, 188, 96, 255))
    for x in range(3, 128, 6):
        d.line((x, 0, x, 5), fill=(236, 222, 190, 255), width=2)
        d.line((x, 122, x, 127), fill=(236, 222, 190, 255), width=2)
    A.paste(a, (1920, 896))
    h = Image.new("RGBA", (488, 150), (104, 124, 58, 0))
    d = ImageDraw.Draw(h)
    tonos = [(66, 90, 44), (92, 118, 54), (122, 144, 66), (150, 166, 84)]
    for k in range(150):
        x = 8 + 440 * (k // 2) / 75
        s = 1 if k % 2 else -1
        l = 66 * np.sin(np.pi * min(1, 0.22 + 0.8 * x / 460)) ** 0.7 * r.uniform(0.85, 1.05)
        punta = (x + 26 + r.uniform(-4, 4), 75 + s * l)
        d.polygon([(x - 4, 75), punta, (x + 5, 75)], fill=tonos[r.integers(0, 4)] + (255,))
    d.polygon([(0, 70), (484, 74), (484, 76), (0, 80)], fill=(150, 140, 76, 255))
    A.paste(h, (544, 868))
    A.save(f)


def tejas():
    """Tejado de Borgoña: tejas planas esmaltadas en rombos."""
    f, c = 32, 32
    a, l = N // f, N // c
    pal = {"r": (164, 74, 50), "a": (222, 172, 74), "v": (74, 104, 72), "n": (62, 50, 56)}
    img = np.zeros((N, N, 3), np.float32)
    for y in range(f):
        for x in range(c + 1):
            # Rombos de 16 tejas: contorno negro, filo amarillo, centro verde
            q = abs((x + (0.5 if y % 2 else 0)) % 16 - 8) + abs(y % 16 - 8)
            k = "n" if 6.6 <= q < 7.7 else "a" if 5.4 <= q < 6.6 or q < 1.3 else "v" if 2.6 <= q < 3.8 else "r"
            col = np.array(pal[k]) * (0.9 + 0.2 * rng.random())
            x0 = x * l - (l // 2 if y % 2 else 0)
            cv2.rectangle(img, (x0, y * a), (x0 + l - 1, y * a + a - 1), tuple(float(v) for v in col), -1)
            cv2.rectangle(img, (x0 + 2, y * a + 2), (x0 + l - 4, y * a + 9), tuple(float(min(v * 1.16, 255)) for v in col), -1)
            cv2.line(img, (x0, y * a + a - 2), (x0 + l, y * a + a - 2), tuple(float(v) for v in TINTA), 3)
            cv2.line(img, (x0, y * a), (x0, y * a + a), tuple(float(v * 0.45) for v in col), 2)
    # Las del borde izquierdo son las mismas que asoman por el derecho
    img[:, : l // 2] = np.where((np.arange(N) // a % 2 == 1)[:, None, None], img[:, N - l // 2 :][:, ::1], img[:, : l // 2])
    pinceladas(img, 0.06, 50)
    guardar("tejas", img)


def otono():
    """El atlas, con las hojas de oro, rojo y granate, y la hierba seca."""
    A = np.array(Image.open(os.path.join(OUT, "atlas.png"))).astype(np.float32)
    for x0, x1, y0, y1, tonos in (
        (0, 512, 0, 512, [(92, 58, 26), (156, 92, 30), (210, 138, 44), (240, 188, 84)]),
        (512, 1024, 0, 512, [(84, 36, 24), (150, 58, 32), (204, 90, 44), (234, 142, 70)]),
        (1024, 1536, 0, 512, [(70, 24, 28), (122, 36, 36), (170, 56, 44), (214, 100, 62)]),
        (1040, 1536, 768, 1024, [(96, 86, 42), (134, 120, 56), (172, 154, 78), (206, 188, 108)]),
    ):
        z = A[y0:y1, x0:x1]
        t = np.clip((z[..., :3].mean(-1) - 45) / 100, 0, 1) * (len(tonos) - 1)
        i = np.clip(t.astype(int), 0, len(tonos) - 2)
        p = np.array(tonos, np.float32)
        z[..., :3] = p[i] + (p[i + 1] - p[i]) * (t - i)[..., None]
    Image.fromarray(A.astype(np.uint8)).save(os.path.join(OUT, "atlas_otono.png"))


def teja():
    """Tejado de teja curva, con su liquen."""
    f, c = 16, 16
    a, l = N // f, N // c
    img = np.zeros((N, N, 3), np.float32)
    pal = np.array([[186, 98, 64], [172, 84, 56], [200, 116, 76], [160, 78, 56], [208, 132, 92]], np.float32)
    x = np.arange(l) / l
    # Media caña: canal en sombra y cobija a la luz
    onda = 0.62 + 0.5 * np.sin(np.pi * np.clip(x * 1.5, 0, 1)) ** 0.7
    for i in range(f):
        for j in range(c):
            col = pal[rng.integers(0, 5)] * rng.uniform(0.92, 1.06)
            z = img[i * a : (i + 1) * a, j * l : (j + 1) * l]
            z[:] = col * onda[None, :, None]
            z[-6:] *= 0.5
            z[:8] *= 1.1
            z[:, int(l * 0.67) : int(l * 0.67) + 3] = TINTA
    pinceladas(img, 0.07, 50)
    capa(img, (150, 146, 92), 0.45 * suave(1.2, 1.35, ruido(36, beta=2.6)))
    guardar("teja", img)


def euskal():
    """El atlas con los rótulos, carteles y portales de Barañáin y Pamplona."""
    A = Image.open(os.path.join(OUT, "atlas.png")).copy()
    fuente = lambda n, t: ImageFont.truetype(os.path.join(RAIZ, "assets/fonts", n), t)
    tinta = (44, 34, 32, 255)
    r = Image.new("RGBA", (512, 192), (0, 0, 0, 0))
    d = ImageDraw.Draw(r)
    d.rounded_rectangle((3, 3, 508, 188), 16, fill=(236, 232, 218, 255), outline=tinta, width=5)
    d.rounded_rectangle((15, 15, 496, 176), 10, outline=(46, 96, 70, 255), width=5)
    for t, y, k in (("BARAÑAIN", 22, 78), ("LAKUA", 108, 50)):
        f = fuente("Outfit-Bold.ttf", k)
        d.text(((512 - d.textlength(t, font=f)) / 2, y), t, font=f, fill=(40, 58, 52, 255))
    A.paste(r, (0, 512))
    for k, (t, fondo, letra) in enumerate((("OKINDEGIA", (134, 62, 48), (240, 220, 180)), ("TABERNA", (44, 84, 62), (240, 222, 176)), ("LIBURU-DENDA", (50, 74, 112), (244, 228, 190)))):
        s = Image.new("RGBA", (512, 100), fondo + (255,))
        d = ImageDraw.Draw(s)
        f = fuente("Lora-Bold.ttf", 56)
        d.text(((512 - d.textlength(t, font=f)) / 2, 12), t, font=f, fill=letra + (255,))
        d.rectangle((0, 0, 511, 99), outline=tinta, width=5)
        d.rectangle((11, 11, 500, 88), outline=letra + (255,), width=2)
        A.paste(s, (0, 712 + k * 104))
    for k, (t, fondo) in enumerate((("IRUÑA|SAN FERMIN|UZTAILAK 7", (238, 232, 216)), ("PILOTA|PARTIDA|IGANDEAN", (70, 118, 92)))):
        c = Image.new("RGBA", (240, 320), (232, 214, 178, 255))
        d = ImageDraw.Draw(c)
        d.rectangle((14, 14, 225, 200), fill=fondo + (255,))
        if k == 0:
            # Pañuelo rojo anudado
            d.polygon([(40, 62), (200, 62), (120, 176)], fill=(196, 40, 40, 255), outline=tinta)
            d.polygon([(28, 46), (212, 46), (200, 74), (40, 74)], fill=(214, 52, 48, 255), outline=tinta)
            d.ellipse((104, 44, 136, 78), fill=(170, 30, 34, 255), outline=tinta, width=3)
        else:
            # Frontón y pelota
            d.rectangle((14, 120, 225, 200), fill=(206, 186, 146, 255))
            d.line((14, 120, 225, 120), fill=tinta, width=4)
            d.line((150, 120, 190, 200), fill=(236, 232, 218, 255), width=5)
            d.ellipse((74, 54, 122, 102), fill=(240, 234, 214, 255), outline=tinta, width=4)
            d.arc((66, 40, 122, 96), 300, 70, fill=tinta, width=3)
        for q, linea in enumerate(t.split("|")):
            f = fuente("Outfit-Bold.ttf", 32)
            d.text(((240 - d.textlength(linea, font=f)) / 2, 204 + q * 34), linea, font=f, fill=(60, 48, 46, 255))
        d.rectangle((0, 0, 239, 319), outline=(60, 48, 44, 255), width=4)
        A.paste(c, (540 + k * 256, 540))
    # Portal de sillería con arco de medio punto
    p = Image.new("RGBA", (128, 248), (214, 192, 158, 255))
    d = ImageDraw.Draw(p)
    for y in range(64, 248, 26):
        for x0, x1 in ((0, 17), (110, 127)):
            d.rectangle((x0, y, x1, y + 26), outline=tinta, width=2)
    for k in range(9):
        t = np.pi * k / 8
        d.line((64 - 46 * np.cos(t), 64 - 46 * np.sin(t), 64 - 70 * np.cos(t), 64 - 70 * np.sin(t)), fill=tinta, width=2)
    d.ellipse((17, 17, 110, 110), fill=(74, 52, 40, 255), outline=tinta, width=3)
    d.rectangle((17, 64, 110, 247), fill=(92, 62, 44, 255), outline=tinta, width=3)
    d.rectangle((20, 60, 107, 68), fill=(92, 62, 44, 255))
    d.line((64, 18, 64, 247), fill=tinta, width=3)
    for y in range(76, 240, 20):
        for x in (28, 40, 52, 76, 88, 100):
            d.ellipse((x - 3, y - 3, x + 3, y + 3), fill=(40, 34, 36, 255))
    A.paste(p, (1920, 512))
    # Esfera de reloj
    v = Image.new("RGBA", (128, 128), (214, 192, 158, 255))
    d = ImageDraw.Draw(v)
    d.ellipse((4, 4, 123, 123), fill=(238, 232, 214, 255), outline=(150, 112, 50, 255), width=7)
    for k in range(12):
        t = k * np.pi / 6
        d.line((64 + 40 * np.sin(t), 64 - 40 * np.cos(t), 64 + 49 * np.sin(t), 64 - 49 * np.cos(t)), fill=tinta, width=5)
    # Las doce del mediodía menos un minuto
    d.line((64, 64, 60, 24), fill=tinta, width=4)
    d.line((64, 64, 63, 38), fill=tinta, width=7)
    A.paste(v, (1920, 764))
    # Placa de calle, en azulejo
    v = Image.new("RGBA", (128, 128), (236, 232, 220, 255))
    d = ImageDraw.Draw(v)
    d.rectangle((3, 3, 124, 124), outline=(42, 74, 132, 255), width=7)
    for t, y, k in (("IRUÑA", 24, 34), ("ALDE", 62, 26), ("ZAHARRA", 88, 20)):
        f = fuente("Outfit-Bold.ttf", k)
        d.text(((128 - d.textlength(t, font=f)) / 2, y), t, font=f, fill=(34, 52, 100, 255))
    A.paste(v, (1920, 896))
    A.save(os.path.join(OUT, "atlas_euskal.png"))


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    import sys
    for f in (silleria, revoco, mamposteria, adoquin, tierra, cesped, pizarra, madera, atlas, campo, cielo, cal, arena, zoco, nieve, ladrillo, tejas, otono, teja, euskal, ladrillo_fino, zigzag, lago):
        if len(sys.argv) < 2 or f.__name__ in sys.argv[1:]:
            f()
            print(f.__name__)
