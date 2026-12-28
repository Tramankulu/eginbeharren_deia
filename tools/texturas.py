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
    """Aguadas de acuarela: manchas de borde neto, cálidas a la luz y frescas a la sombra."""
    n = 0.75 * ruido(escala * 1.3, beta=2.8) + 0.40 * trazos(escala)
    luz = (0.6 * suave(0.35, 0.60, n) + 0.4 * suave(1.0, 1.25, n))[..., None]
    som = (0.6 * suave(0.35, 0.60, -n) + 0.4 * suave(1.0, 1.25, -n))[..., None]
    img *= 1 + 1.7 * fuerza * (luz * np.array([1.0, 0.95, 0.72], np.float32) - som * np.array([1.0, 0.90, 0.74], np.float32))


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
JUNTA = (112, 84, 68)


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
    pal = np.array([[238, 208, 160], [226, 192, 146], [246, 222, 178], [214, 186, 148], [232, 190, 142], [206, 192, 166]], np.float32)
    col = pal[rng.integers(0, len(pal), 400)] * rng.uniform(0.88, 1.05, (400, 1))
    img = col[ident].astype(np.float32)
    pinceladas(img, 0.07, 60)
    pinceladas(img, 0.05, 20)
    capa(img, (250, 234, 200), 0.45 * (1 - suave(4, 12, arriba)) * suave(-0.6, 0.8, ruido(40)))
    capa(img, (176, 146, 124), 0.42 * (1 - suave(3, 15, abajo)))
    # Musgo y humedad, a manchas
    capa(img, (168, 164, 116), 0.30 * suave(0.9, 1.9, ruido(80, beta=2.8)))
    junta = 1 - suave(0.8, 3.6, dist + 0.9 * ruido(30))
    capa(img, JUNTA, junta * (0.55 + 0.35 * suave(-0.8, 1.0, ruido(60))))
    guardar("silleria", img)


# ------------------------------------------- Revoco viejo que deja ver la piedra (4 m)
def revoco():
    img = np.ones((N, N, 3), np.float32) * np.array([242, 216, 174], np.float32)
    pinceladas(img, 0.07, 130)
    pinceladas(img, 0.05, 44)
    capa(img, (222, 188, 150), 0.40 * suave(0.3, 1.6, ruido(130, beta=2.8)))
    capa(img, (248, 236, 208), 0.45 * suave(0.5, 1.7, ruido(100, beta=2.8)))
    # Chorretones que bajan y se pierden
    ch = trazos(34, vertical=True)
    capa(img, (188, 164, 140), 0.26 * suave(0.7, 2.0, ch) * suave(-0.4, 1.2, ruido(150)))
    # Donde ha saltado el revoco asoma la piedra, clara y con el borde blando
    n = ruido(150, beta=2.6) + 0.12 * ruido(9)
    m = suave(1.50, 1.54, n)
    i, j, _, dy = celdas(dispersos(260, 3, 1, 1.7), 1, 1.7, 2, 14)
    pal = np.array([[204, 176, 144], [192, 164, 136], [214, 188, 154], [186, 166, 146]], np.float32)
    piedra = pal[rng.integers(0, 4, 260)][i]
    capa(piedra, (228, 206, 172), 0.5 * suave(4, 12, -dy))
    capa(piedra, JUNTA, 0.8 * (1 - suave(0.8, 3.8, j)))
    img = img * (1 - m[..., None]) + piedra * m[..., None]
    capa(img, JUNTA, 0.7 * suave(0.0, 0.5, bordes(cv2.GaussianBlur(m, (0, 0), 1.2))))
    capa(img, (150, 118, 98), np.clip(m - np.roll(np.roll(m, 7, 0), 3, 1), 0, 1) * 0.6)
    capa(img, (252, 242, 218), np.clip(m - np.roll(np.roll(m, -4, 0), -2, 1), 0, 1) * 0.4)
    guardar("revoco", img)


# ---------------------------------------------------------------- Mampostería (3 m)
def mamposteria():
    p = dispersos(330, 3, 1, 1.45)
    i, j, dx, dy = celdas(p, 1, 1.45, 3.4, 26)
    pal = np.array([[228, 198, 154], [212, 180, 138], [238, 212, 170], [200, 178, 148], [222, 184, 136]], np.float32)
    img = (pal[rng.integers(0, 5, 330)] * rng.uniform(0.88, 1.05, (330, 1)))[i].astype(np.float32)
    pinceladas(img, 0.06, 24)
    capa(img, (240, 224, 192), 0.5 * suave(4, 18, -dy + 0.25 * -dx) * suave(3, 9, j))
    capa(img, (150, 122, 108), 0.45 * suave(5, 19, dy))
    capa(img, (150, 154, 98), 0.32 * suave(1.0, 1.9, ruido(70, beta=2.8)))
    capa(img, JUNTA, (1 - suave(1.0, 4.2, j + 0.9 * ruido(26))) * 0.85)
    guardar("mamposteria", img)


# ---------------------------------------------------------------- Adoquín (3 m)
def adoquin():
    """Losas irregulares y claras, con la junta fina y parda de las láminas de los mapas."""
    n = 130
    p = dispersos(n, 5, 1, 1.35)
    i, j, dx, dy = celdas(p, 1, 1.35, 4.0, 34)
    pal = np.array([[230, 200, 164], [218, 184, 148], [238, 212, 178], [206, 180, 152], [224, 186, 146]], np.float32)
    img = (pal[rng.integers(0, 5, n)] * rng.uniform(0.90, 1.05, (n, 1)))[i].astype(np.float32)
    pinceladas(img, 0.08, 44)
    capa(img, (246, 226, 196), 0.40 * suave(8, 11, j) * suave(4, 20, -dy - 0.4 * dx))
    capa(img, (178, 142, 112), 0.38 * (1 - suave(5, 8, j + 1.5 * ruido(20))) * suave(-4, 14, dy + 0.4 * dx))
    junta = 1 - suave(1.4, 4.4, j + 1.0 * ruido(26))
    capa(img, JUNTA, junta * (0.55 + 0.35 * suave(-0.6, 0.8, ruido(50))))
    # Hierba en las juntas, a rodales
    capa(img, (138, 148, 78), (1 - suave(3, 6, j + 2.0 * ruido(14))) * 0.8 * suave(1.0, 1.4, ruido(100, beta=2.8)))
    guardar("adoquin", img)


# ------------------------------------------------- Tierra removida con cascotes (4 m)
def tierra():
    img = np.ones((N, N, 3), np.float32) * np.array([222, 188, 142], np.float32)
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
    """Prado en tres verdes de borde neto, con matas sueltas."""
    img = np.ones((N, N, 3), np.float32) * np.array([152, 164, 78], np.float32)
    capa(img, (186, 188, 92), 0.85 * suave(0.35, 0.55, ruido(74, beta=2.6)))
    capa(img, (118, 142, 70), 0.75 * suave(0.45, 0.65, ruido(62, beta=2.6)))
    pinceladas(img, 0.09, 40)
    base = img.copy()
    # Matas a pincel: cada una es un abanico de briznas del color que tiene debajo
    for k in range(700):
        x, y = rng.random(2) * N
        claro = rng.random() < 0.5
        for b in range(rng.integers(4, 8)):
            a = rng.normal(-np.pi / 2, 0.55)
            l = rng.uniform(12, 30)
            c = base[int(y), int(x)] * (rng.uniform(1.10, 1.22) if claro else rng.uniform(0.66, 0.82))
            x0 = x + rng.normal(0, 7)
            for ox in (0, -N, N):
                for oy in (0, -N, N):
                    if -40 < x0 + ox < N + 40 and -40 < y + oy < N + 40:
                        t = np.array([(x0 + ox - 3, y + oy), (x0 + ox + 3, y + oy), (x0 + ox + l * np.cos(a), y + oy + l * np.sin(a))])
                        cv2.fillConvexPoly(img, (t * 16).astype(np.int32), c.tolist(), cv2.LINE_AA, 4)
    # Flores del prado, en grupos
    g = ruido(70, beta=2.8)
    for _ in range(1300):
        x, y = rng.integers(6, N - 6, 2)
        if g[y, x] > 1.0:
            cv2.circle(img, (int(x), int(y)), int(rng.integers(2, 4)), [(250, 246, 226), (246, 220, 120), (226, 150, 130)][rng.choice(3, p=(0.6, 0.3, 0.1))], -1, cv2.LINE_AA)
    capa(img, (214, 180, 126), suave(1.75, 1.85, ruido(90, beta=2.8)) * 0.7)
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
    pal = np.array([[126, 144, 158], [114, 132, 148], [140, 156, 166], [106, 124, 142], [150, 156, 158], [124, 140, 150]], np.float32)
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
    pal = np.array([[190, 148, 106], [176, 132, 94], [204, 162, 116], [166, 128, 98]], np.float32)
    img = (pal[rng.integers(0, 4, tablas)] * rng.uniform(0.95, 1.05, (tablas, 1)))[k].astype(np.float32)
    pinceladas(img, 0.05, 60)
    veta = trazos(46, vertical=True) + 0.4 * ruido(60)
    capa(img, (134, 100, 72), 0.36 * suave(0.5, 1.8, veta))
    capa(img, (216, 182, 140), 0.36 * suave(0.6, 1.8, -veta))
    capa(img, (78, 52, 40), (1 - suave(1.2, 4.4, dx)) * 0.9)
    guardar("madera", img)


# ------------------------------------------------- Atlas con transparencia (2048×1024)
def hoja(d, cx, cy, l, a, c):
    """Una hoja de cinco lóbulos blandos, con su filo oscuro."""
    t = np.linspace(-np.pi, np.pi, 40, endpoint=False)
    r = l * (0.27 + 0.32 * np.abs(np.cos(2.5 * t)) ** 1.8 * (0.65 + 0.35 * np.cos(t)))
    x, y = cx + r * np.cos(t + a), cy + r * np.sin(t + a)
    d.polygon(list(zip(x, y)), fill=c)
    d.line(list(zip(x, y))[8:32], fill=tuple(int(v * 0.72) for v in c[:3]) + (255,), width=3)


def racimo(n, tonos, r0=0.93, tam=(58, 92)):
    """Ramillete de hojas de 512×512: oscuras detrás, claras delante y arriba."""
    im = Image.new("RGBA", (512, 512), tonos[0] + (0,))
    d = ImageDraw.Draw(im)
    for k in range(n):
        t = k / n
        a, r = rng.uniform(0, 2 * np.pi), 205 * np.sqrt(rng.random()) * r0
        bulto = 0.8 + 0.2 * np.sin(a * 5 + 1.3)
        x, y = 256 + r * bulto * np.cos(a), 256 + r * bulto * np.sin(a) * 0.9
        luz = t * 0.70 + 0.45 * (256 - y) / 256 + rng.uniform(-0.12, 0.12)
        c = tonos[int(np.clip(luz * len(tonos), 0, len(tonos) - 1))]
        hoja(d, x, y, rng.uniform(*tam), rng.uniform(0, 2 * np.pi), c + (255,))
    return im


def atlas():
    A = Image.new("RGBA", (2048, 1024), (128, 128, 128, 0))
    verdes = [(54, 88, 62), (78, 118, 68), (110, 148, 72), (150, 178, 82), (192, 204, 100)]
    A.paste(racimo(300, verdes), (0, 0))
    A.paste(racimo(220, verdes, 0.88, (70, 108)), (512, 0))
    hiedra = [(50, 84, 58), (74, 112, 64), (104, 142, 70), (146, 172, 86)]
    A.paste(racimo(150, hiedra, 0.95, (62, 92)), (1024, 0))
    # Ventana alta de seis cristales, 256×512
    for ox, rota in ((1536, False), (1792, True)):
        v = Image.new("RGBA", (256, 512), (226, 212, 184, 255))
        d = ImageDraw.Draw(v)
        for f in range(4):
            for c in range(2):
                x0, y0 = 18 + c * 114, 16 + f * 123
                x1, y1 = x0 + 104, y0 + 113
                base = np.array([58, 98, 138]) + rng.integers(-8, 10)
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
                    d.polygon([(x0, y0 + 62), (x0 + 66, y0), (x1, y0), (x0, y1)], fill=(88, 136, 174, 255))
                    d.polygon([(x0, y0 + 34), (x0 + 36, y0), (x0 + 54, y0), (x0, y0 + 52)], fill=(160, 204, 226, 255))
                d.rectangle((x0, y0, x1, y1), outline=(92, 70, 58, 255), width=4)
                d.rectangle((x0, y0, x1, y0 + 9), fill=(64, 82, 104, 255))
        d.rectangle((0, 0, 255, 511), outline=(118, 96, 82, 255), width=5)
        A.paste(v, (ox, 0))
    # Contraventana (128×512), puerta (256×512)
    s = Image.new("RGBA", (128, 512), (78, 126, 168, 255))
    d = ImageDraw.Draw(s)
    for y in range(26, 490, 17):
        if 246 < y < 266:
            continue
        d.rectangle((18, y, 110, y + 11), fill=(104, 154, 192, 255))
        d.line((18, y + 13, 110, y + 13), fill=(44, 78, 112, 255), width=4)
    d.rectangle((0, 0, 127, 511), outline=(40, 66, 94, 255), width=6)
    d.rectangle((15, 20, 112, 246), outline=(40, 66, 94, 255), width=3)
    d.rectangle((15, 266, 112, 492), outline=(40, 66, 94, 255), width=3)
    for _ in range(26):
        x, y = rng.integers(8, 110), rng.integers(8, 490)
        d.ellipse((x, y, x + rng.integers(3, 12), y + rng.integers(3, 16)), fill=(138, 180, 208, 255))
    A.paste(s, (1536, 512))
    p = Image.new("RGBA", (256, 512), (150, 96, 58, 255))
    d = ImageDraw.Draw(p)
    for x in range(0, 256, 43):
        d.rectangle((x, 0, x + 42, 511), fill=tuple(int(q) for q in np.array([156, 98, 58]) + rng.integers(-12, 14)) + (255,))
        d.line((x, 0, x, 511), fill=(74, 46, 34, 255), width=4)
        for _ in range(5):
            y = rng.integers(0, 460)
            d.line((x + rng.integers(8, 36), y, x + rng.integers(8, 36), y + rng.integers(30, 90)), fill=(114, 84, 62, 255), width=2)
    for y in (90, 400):
        d.rectangle((0, y, 255, y + 34), fill=(136, 82, 48, 255), outline=(74, 46, 34, 255), width=4)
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
        (516, 246, 190, [(150, 98, 40), (190, 132, 52), (222, 168, 74), (244, 202, 112)], (196, 142, 62)),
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
            w = 7 if y0 < 700 else 8
            # Tallo u hoja: ancha abajo y en punta
            izq = [(px(q)[0] - w * (1 - q) / 2 - 1, px(q)[1]) for q in np.linspace(0, 1, 7)]
            der = [(px(q)[0] + w * (1 - q) / 2 + 1, px(q)[1]) for q in np.linspace(1, 0, 7)]
            d.polygon(izq + der, fill=c + (255,))
            if y0 < 700:
                # Espiga gorda, con el filo de cada grano
                for q in np.linspace(0.66, 0.97, 7):
                    cx, cy = px(q)
                    e = tonos[min(3, tonos.index(c) + 1)]
                    for s in (-1, 1):
                        grano = [(cx, cy + 9), (cx + s * 9, cy + 3), (cx + s * 11, cy - 7), (cx + s * 5, cy - 13), (cx, cy - 4)]
                        d.polygon(grano, fill=e + (255,), outline=tuple(int(v * 0.70) for v in e) + (255,))
                cx, cy = px(1.0)
                d.line((cx, cy, cx + dx * 0.3, max(cy - 14, 0)), fill=c + (255,), width=2)
        A.paste(im, (1044, y0))
    A.save(f)


# ------------------------------------------------- Cielo pintado (4096×2048)
def cielo():
    """Media vuelta de cielo (se repite detrás); v=0 cénit, v=1 horizonte. Cúmulos hechos de bolas."""
    W, H = 4096, 2048
    v = np.linspace(0, 1, H, dtype=np.float32)[:, None, None]
    img = np.zeros((H, W, 3), np.float32)
    paradas = [(0, (42, 106, 170)), (0.45, (58, 130, 190)), (0.8, (92, 158, 206)), (1, (152, 196, 218))]
    for (a, ca), (b, cb) in zip(paradas, paradas[1:]):
        t = np.clip((v - a) / (b - a), 0, 1)
        s = (v >= a) & (v <= b)
        img = np.where(s, np.array(ca) * (1 - t) + np.array(cb) * t, img)
    img = np.ascontiguousarray(img).astype(np.float32)
    # El azul, a la aguada: manchas de borde neto, más hondas y más claras
    n = cv2.resize(ruido(16, 512, 1024, beta=2.0), (W, H), interpolation=cv2.INTER_CUBIC)
    img *= 1 + 0.030 * (suave(0.3, 0.8, n) - suave(0.3, 0.8, -n))[..., None]

    def nube(cx, base, tam, tenue):
        """Una nube a pincel: bolitas apiladas en tres capas (malva, gris perla y crema), cada
        una con el borde de bollo de la anterior, subida hacia la luz."""
        w, h = int(tam * 3.6), int(tam * 2.0)
        suelo = h * 0.80
        # Perfil: dos o tres montes de distinta altura
        montes = [(rng.uniform(-0.75, 0.75), rng.uniform(0.35, 1.0), rng.uniform(0.18, 0.42)) for _ in range(rng.integers(3, 6))] + [(0, 0.22, 0.95)]
        alto = lambda t: max(a * np.exp(-(((t - m) / s) ** 4)) for m, a, s in montes) * (1 - abs(t) ** 4)
        f1 = rng.uniform(5, 11)
        onda = [cv2.resize(ruido(14, 256, 512, beta=2.2), (w, h), interpolation=cv2.INTER_CUBIC) * tam * 0.012 for _ in range(2)]
        yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
        bolas = []
        for _ in range(900):
            t = rng.uniform(-1, 1)
            q = rng.random()
            r = tam * (0.035 + 0.15 * rng.random() ** 2.2) * (1 - 0.35 * abs(t))
            bolas.append((w / 2 + t * tam * 1.55, suelo - q * alto(t) * tam * 1.05 + rng.normal(0, 0.03) * tam, r, q * (0.3 + 0.7 * alto(t)) - 0.10 * t + 0.16 * np.sin(t * f1 + q * 5) + rng.normal(0, 0.05)))
        def capa_de(corte, dx, dy, k):
            m = np.zeros((h, w), np.uint8)
            if corte < 0:
                # El cuerpo va relleno: entre bolita y bolita no se cuela el cielo
                cv2.fillPoly(m, [np.array([(w / 2 + t * tam * 1.55, suelo - 0.92 * alto(t) * tam * 1.05) for t in np.linspace(-1, 1, 60)], np.int32)], 255)
            for bx, by, r, luz in bolas:
                if luz > corte:
                    cv2.circle(m, (int((bx + dx * r) * 16), int((by + dy * r) * 16)), int(r * k * 16), 255, -1, cv2.LINE_AA, 4)
            return cv2.GaussianBlur(cv2.remap(m, xx + onda[0], yy + onda[1], cv2.INTER_LINEAR).astype(np.float32) / 255, (0, 0), 1.0)
        a = capa_de(-9, 0, 0, 1.0)
        c = np.ones((h, w, 3), np.float32) * np.array([170, 188, 214], np.float32)
        capa(c, (194, 204, 222), capa_de(0.10, -0.1, -0.2, 0.92))
        capa(c, (222, 222, 226), capa_de(0.24, -0.2, -0.3, 0.86))
        capa(c, (246, 236, 220), capa_de(0.36, -0.2, -0.3, 0.92))
        capa(c, (255, 247, 232), capa_de(0.55, -0.3, -0.4, 0.80))
        x0, y0 = int(cx - w / 2), int(base - suelo)
        cols = (np.arange(w) + x0) % W
        fil = np.arange(h) + y0
        ok = (fil >= 0) & (fil < H)
        d = img[fil[ok]][:, cols]
        m = (a[ok] * (1 - tenue))[..., None]
        nc = c[ok]
        # Hacia el horizonte se funden con la calima
        cal = suave(0.72, 1.0, fil[ok] / H)[:, None, None] * 0.55
        nc = nc * (1 - 0.6 * cal) + np.array([196, 214, 230]) * 0.6 * cal
        img[np.ix_(fil[ok], cols)] = d * (1 - m) + nc * m

    for k in range(16):
        nube(rng.uniform(0, W), rng.uniform(1900, 2010), rng.uniform(80, 150), 0.12)
    for k in range(9):
        nube(k * W / 9 + rng.uniform(-90, 90), rng.uniform(1600, 1840), rng.uniform(130, 250), 0.0)
    for k in range(6):
        nube(k * W / 6 + rng.uniform(-150, 150), rng.uniform(1130, 1450), rng.uniform(230, 400), 0.0)
    for k in range(4):
        nube(k * W / 4 + rng.uniform(-250, 250), rng.uniform(560, 800), rng.uniform(170, 300), 0.0)
    # Lomas azules a lo lejos, donde el cielo toca el suelo
    x = np.arange(W) / W * 2 * np.pi
    for base, alto, color in ((1962, 26, (128, 168, 198)), (1986, 18, (106, 150, 176))):
        y = base + alto * sum(np.sin(x * k + rng.uniform(0, 6)) / k**0.6 for k in (3, 5, 8, 13, 21)) / 2.4
        capa(img, color, suave(-1, 1, np.arange(H)[:, None] - y[None]))
    guardar("cielo", img, 86)


# ------------------------------------------------- Túnez: cal, arena y zoco
def cal():
    """Encalado a brochazos sobre adobe."""
    img = np.ones((N, N, 3), np.float32) * np.array([242, 226, 204], np.float32)
    pinceladas(img, 0.05, 120)
    pinceladas(img, 0.04, 40)
    capa(img, (234, 214, 182), 0.42 * suave(0.4, 1.7, ruido(120, beta=2.8)))
    capa(img, (218, 200, 174), 0.24 * suave(0.7, 2.0, trazos(34, vertical=True)))
    # Donde ha saltado la cal se ve el adobe: pocos claros, grandes y de borde blando
    m = suave(1.74, 1.78, ruido(230, beta=2.8) + 0.08 * ruido(12))
    adobe = np.ones_like(img) * np.array([216, 176, 128], np.float32)
    pinceladas(adobe, 0.08, 26)
    img = img * (1 - m[..., None]) + adobe * m[..., None]
    capa(img, (176, 140, 108), np.clip(m - np.roll(np.roll(m, 6, 0), 3, 1), 0, 1) * 0.5)
    capa(img, JUNTA, 0.5 * suave(0.0, 0.5, bordes(cv2.GaussianBlur(m, (0, 0), 1.2))))
    guardar("cal", img)


def arena():
    img = np.ones((N, N, 3), np.float32) * np.array([230, 184, 138], np.float32)
    pinceladas(img, 0.06, 120)
    # Ondas del viento
    f = 2 * np.pi * (Y * 14 + X * 3) / N + 1.5 * ruido(110, beta=2.8)
    z = suave(-0.5, 0.9, ruido(120))
    capa(img, (242, 202, 156), 0.42 * suave(-0.1, 0.9, np.sin(f)) * z)
    capa(img, (210, 160, 114), 0.32 * suave(0.2, 1.0, np.sin(f + 2.2)) * z)
    # Alguna piedra suelta
    p = rng.random((420, 2)) * N
    i, j, dx, dy = celdas(p, 1, 1.2, 2.5, 20)
    s = suave(12, 15, j) * (rng.random(420) < 0.05)[i]
    capa(img, (212, 184, 148), s)
    capa(img, (156, 122, 92), np.clip(np.roll(np.roll(s, 3, 0), -2, 1) - s, 0, 1) * 0.6)
    guardar("arena", img)


def nieve():
    """Nieve pisada, con huellas azuladas y algo de barro."""
    img = np.ones((N, N, 3), np.float32) * np.array([240, 238, 240], np.float32)
    pinceladas(img, 0.025, 100)
    capa(img, (204, 216, 234), 0.7 * suave(0.35, 0.5, ruido(60, beta=2.6)))
    capa(img, (254, 250, 244), 0.8 * suave(0.7, 0.8, ruido(44, beta=2.6)))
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
    pal = np.array([[178, 110, 86], [166, 98, 78], [188, 122, 94], [156, 96, 80], [194, 134, 104]], np.float32)
    for f in range(filas):
        for c in range(cols + 1):
            x = c * l - (l // 2 if f % 2 else 0)
            col = pal[(f * 7 + (c % cols) * 3 + (f * c) % 5) % 5] * (0.92 + 0.16 * ((f * 13 + (c % cols) * 29) % 7) / 7)
            cv2.rectangle(img, (x + 3, f * a + 3), (x + l - 4, f * a + a - 4), tuple(float(q) for q in col), -1)
            cv2.rectangle(img, (x + 3, f * a + 3), (x + l - 4, f * a + a - 4), tuple(float(q * 0.80) for q in col), 1, cv2.LINE_AA)
            cv2.line(img, (x + 6, f * a + 7), (x + l - 9, f * a + 7), tuple(float(min(q * 1.16, 255)) for q in col), 3)
    img[:] = cv2.GaussianBlur(img, (0, 0), 1.1, borderType=cv2.BORDER_REPLICATE)
    pinceladas(img, 0.08, 60)
    capa(img, (140, 112, 104), 0.3 * suave(0.6, 1.8, ruido(100, beta=2.8)))
    guardar("ladrillo", img)


def ladrillo_fino():
    """El mismo ladrillo a la mitad de tamaño, para los bloques de pisos."""
    v = cv2.resize(np.array(Image.open(os.path.join(OUT, "ladrillo.jpg"))), (N // 2, N // 2), interpolation=cv2.INTER_AREA)
    # Anaranjado y claro, como el de los adosados del parque
    v = np.clip(v.astype(np.float32).mean(-1, keepdims=True) * np.array([1.46, 0.96, 0.75]), 0, 255)
    guardar("ladrillo_fino", np.tile(v, (2, 2, 1)))


def zigzag():
    """Adoquín de hormigón que encaja en zigzag, pajizo con una banda rojiza (2,7 m)."""
    r = np.random.default_rng(77)
    cols, filas = 10, 20
    w, h = N / cols, N / filas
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
    capa(img, (134, 134, 90), 0.8 * (1 - suave(1.0, 5.5, j + 0.8 * ruido(24))))
    capa(img, (150, 150, 92), 0.35 * suave(1.0, 1.4, ruido(70, beta=2.6)))
    guardar("zigzag", img)


def lago():
    """El atlas en euskera con las hojas en gris: en el lago cada árbol pone su color."""
    A = np.array(Image.open(os.path.join(OUT, "atlas_euskal.png"))).astype(np.float32)
    z = A[0:512, 0:1024]
    z[..., :3] = 96 + 159 * np.clip((z[..., :3].mean(-1, keepdims=True) - 52) / 113, 0, 1)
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
    pal = {"r": (180, 96, 68), "a": (226, 184, 96), "v": (96, 126, 90), "n": (98, 80, 82)}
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
            cv2.line(img, (x0, y * a + a - 2), (x0 + l, y * a + a - 2), tuple(float(v * 0.62) for v in col), 3)
            cv2.line(img, (x0, y * a), (x0, y * a + a), tuple(float(v * 0.45) for v in col), 2)
    # Las del borde izquierdo son las mismas que asoman por el derecho
    img[:, : l // 2] = np.where((np.arange(N) // a % 2 == 1)[:, None, None], img[:, N - l // 2 :][:, ::1], img[:, : l // 2])
    pinceladas(img, 0.06, 50)
    guardar("tejas", img)


def otono():
    """El atlas, con las hojas de oro, rojo y granate, y la hierba seca."""
    A = np.array(Image.open(os.path.join(OUT, "atlas.png"))).astype(np.float32)
    for x0, x1, y0, y1, tonos in (
        (0, 512, 0, 512, [(160, 84, 32), (210, 122, 38), (238, 166, 52), (250, 208, 100)]),
        (512, 1024, 0, 512, [(138, 50, 30), (194, 72, 36), (228, 106, 46), (246, 152, 70)]),
        (1024, 1536, 0, 512, [(100, 28, 32), (152, 36, 36), (198, 56, 44), (228, 102, 62)]),
        (1040, 1536, 768, 1024, [(96, 86, 42), (134, 120, 56), (172, 154, 78), (206, 188, 108)]),
    ):
        z = A[y0:y1, x0:x1]
        t = np.clip((z[..., :3].mean(-1) - 52) / 113, 0, 1) * (len(tonos) - 1)
        i = np.clip(t.astype(int), 0, len(tonos) - 2)
        p = np.array(tonos, np.float32)
        z[..., :3] = p[i] + (p[i + 1] - p[i]) * (t - i)[..., None]
    Image.fromarray(A.astype(np.uint8)).save(os.path.join(OUT, "atlas_otono.png"))


def teja():
    """Tejado de teja curva, con su liquen."""
    f, c = 16, 16
    a, l = N // f, N // c
    img = np.zeros((N, N, 3), np.float32)
    pal = np.array([[196, 118, 84], [184, 104, 74], [206, 132, 94], [174, 98, 76], [212, 146, 108]], np.float32)
    x = np.arange(l) / l
    # Media caña: canal en sombra y cobija a la luz
    onda = 0.62 + 0.5 * np.sin(np.pi * np.clip(x * 1.5, 0, 1)) ** 0.7
    for i in range(f):
        for j in range(c):
            col = pal[rng.integers(0, 5)] * rng.uniform(0.92, 1.06)
            z = img[i * a : (i + 1) * a, j * l : (j + 1) * l]
            z[:] = col * onda[None, :, None]
            z[-6:] *= 0.66
            z[:8] *= 1.1
            z[:, int(l * 0.67) : int(l * 0.67) + 4] *= 0.62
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
