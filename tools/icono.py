#!/usr/bin/env python3
"""Dibuja el icono: un soldado del juego ante la torre de Carentan.

Usa las mismas piezas y la misma textura que el juego (hay que pasar antes
`tools/figuras.py`). Deja assets/icon.png, icon-256.png e icon.ico.
Uso: python3 tools/icono.py   (numpy, opencv y Pillow)
"""
import os
import struct
import cv2
import numpy as np
from PIL import Image

A = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
N = 2048  # se dibuja al doble y se reduce


def piezas():
    d = open(os.path.join(A, "figuras", "soldado.bin"), "rb").read()
    o, todo = 0, []
    for _ in range(4):
        n, = struct.unpack_from("<H", d, o)
        o += 2
        nac = []
        for _ in range(n):
            nv, ni = struct.unpack_from("<HI", d, o)
            o += 6
            v = np.frombuffer(d, "<i2", nv * 3, o).reshape(-1, 3) / 20000
            o += nv * 6
            m = np.frombuffer(d, "i1", nv * 3, o).reshape(-1, 3) / 127
            o += nv * 3
            uv = np.frombuffer(d, "<u2", nv * 2, o).reshape(-1, 2) / 65535
            o += nv * 4
            t = np.frombuffer(d, "<u2", ni, o).reshape(-1, 3)
            o += ni * 2
            nac.append((v, m, uv, t))
        todo.append(nac)
    return todo


def gira(y=0.0, x=0.0):
    c, s, k, q = np.cos(y), np.sin(y), np.cos(x), np.sin(x)
    return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]]) @ np.array([[1, 0, 0], [0, k, -q], [0, q, k]])


def soldado(tam):
    """Busto en color y su máscara, con sombra de tebeo y contorno de tinta."""
    TORSO, MOCHILA, CASCO, BRAZO, GRITO, PARCHE = 0, 1, 3, 6, 8, 9
    us = piezas()[0]
    tex = cv2.imread(os.path.join(A, "texturas", "soldados.jpg"))
    cuerpo, cab = gira(0.62), gira(0.40, -0.05)
    cuello = cuerpo @ np.array([0, 0.55, 0.01])
    esc = {TORSO: (cuerpo, np.zeros(3), 1), MOCHILA: (cuerpo, np.zeros(3), 1), GRITO: (cab, cuello, 1.12), CASCO: (cab, cuello, 1.142)}
    lista = [(k, *v, 1) for k, v in esc.items()]
    for s in (1, -1):
        b = cuerpo @ gira(0, 0.12)
        lista.append((BRAZO, b, cuerpo @ np.array([0.185 * s, 0.44, 0]), 1, s))
        if s > 0:
            lista.append((PARCHE, b, cuerpo @ np.array([0.185, 0.44, 0]), 1, 1))
    zb = np.full((tam, tam), -9.0)
    col = np.zeros((tam, tam, 3), np.float32)
    ids = np.zeros((tam, tam), np.int32)
    k = tam / 0.54
    sol = np.array([-0.45, 0.62, 0.64])
    for j, (p, R, o, s, lado) in enumerate(lista):
        v, n, uv, t = us[p]
        q = (v * [lado, 1, 1] * s) @ R.T + o
        m = (n * [lado, 1, 1]) @ R.T
        # La cámara mira desde +Z; la derecha del soldado queda a la izquierda
        X, Y, Z = tam * 0.49 - q[:, 0] * k, tam * 0.5 - (q[:, 1] - 0.675) * k, q[:, 2]
        for a, b, c in t:
            x, y = X[[a, b, c]], Y[[a, b, c]]
            x0, x1, y0, y1 = max(int(x.min()), 0), min(int(x.max()) + 1, tam - 1), max(int(y.min()), 0), min(int(y.max()) + 1, tam - 1)
            if x0 > x1 or y0 > y1:
                continue
            den = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0])
            if abs(den) < 1e-9:
                continue
            gy, gx = np.mgrid[y0:y1 + 1, x0:x1 + 1]
            w1 = ((gx - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (gy - y[0])) / den
            w2 = ((x[1] - x[0]) * (gy - y[0]) - (gx - x[0]) * (y[1] - y[0])) / den
            w0 = 1 - w1 - w2
            z = w0 * Z[a] + w1 * Z[b] + w2 * Z[c]
            ok = (w0 >= -1e-6) & (w1 >= -1e-6) & (w2 >= -1e-6) & (z > zb[y0:y1 + 1, x0:x1 + 1])
            if not ok.any():
                continue
            W = np.stack([w0[ok], w1[ok], w2[ok]], -1)
            T = W @ uv[[a, b, c]]
            nn = W @ m[[a, b, c]]
            luz = nn @ sol / np.maximum(np.linalg.norm(nn, axis=1), 1e-6)
            h, w = tex.shape[:2]
            xy = (T * [w, h] - 0.5).astype(np.float32)
            # remap no admite tiras de más de 32767 puntos
            c0 = np.concatenate([cv2.remap(tex, q[None, :, 0], q[None, :, 1], cv2.INTER_LINEAR)[0] for q in np.split(xy, range(30000, len(xy), 30000))]).astype(np.float32) / 255
            f = np.clip((luz - 0.02) / 0.10, 0, 1)[:, None]
            yy, xx = gy[ok], gx[ok]
            zb[yy, xx] = z[ok]
            col[yy, xx] = c0 * (np.array([0.80, 0.66, 0.66]) * (1 - f) + np.array([1.02, 1.16, 1.24]) * f)
            ids[yy, xx] = {CASCO: 2, GRITO: 3, PARCHE: 5}.get(p, 4 if p == MOCHILA else 1)
    # Tinta donde cambia la pieza, más gruesa en la silueta
    def borde(m, r):
        e = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (r, r))
        return cv2.dilate(m, e) != cv2.erode(m, e)
    tinta = borde(ids.astype(np.uint8), tam // 140)
    col[tinta & (ids > 0)] *= 0.16
    return col, (ids > 0).astype(np.uint8)


def main():
    S = cv2.LINE_AA
    # Cielo de atardecer con rayos
    y = np.linspace(0, 1, N)[:, None, None]
    bgr = lambda h: np.array([int(h[k:k + 2], 16) for k in (4, 2, 0)], np.float32) / 255
    im = np.repeat(bgr("e8742c") * (1 - y) + bgr("ffd27a") * y, N, 1).astype(np.float32)
    c = (int(N * 0.5), int(N * 0.60))
    capa = im.copy()
    for k in range(12):
        a = [2 * np.pi * (k + d) / 12 for d in (0.0, 0.5)]
        pts = [c] + [(int(c[0] + 2 * N * np.cos(t)), int(c[1] + 2 * N * np.sin(t))) for t in a]
        cv2.fillConvexPoly(capa, np.array(pts), tuple(map(float, bgr("ffe3a0"))), S)
    im = im * 0.55 + capa * 0.45
    # Pueblo en silueta: casas y la torre de la iglesia
    osc = tuple(map(float, bgr("6b3a34")))
    P = lambda *q: np.array([(int(a * N), int(b * N)) for a, b in q])
    for q in (P((.02, 1), (.02, .60), (.10, .52), (.18, .60), (.18, 1)), P((.16, 1), (.16, .66), (.24, .58), (.33, .66), (.33, 1)),
              P((.70, 1), (.70, .64), (.79, .56), (.88, .64), (.88, 1)), P((.86, 1), (.86, .58), (.93, .51), (1, .58), (1, 1)),
              P((.775, 1), (.775, .34), (.825, .10), (.875, .34), (.875, 1))):
        cv2.fillPoly(im, [q], osc, S)
    # Soldado, con un halo claro que lo separa del fondo
    col, m = soldado(N)
    halo = cv2.dilate(m, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (N // 38, N // 38)))
    tinta = cv2.dilate(m, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (N // 90, N // 90)))
    im[halo > 0] = bgr("fff0cf")
    im[tinta > 0] = bgr("231815")
    im[m > 0] = col[m > 0]
    # Marco redondeado
    def cuadro(margen, r):
        a = np.zeros((N, N), np.uint8)
        e = N - 1 - margen
        cv2.rectangle(a, (margen + r, margen), (e - r, e), 255, -1)
        cv2.rectangle(a, (margen, margen + r), (e, e - r), 255, -1)
        for x in (margen + r, e - r):
            for z in (margen + r, e - r):
                cv2.circle(a, (x, z), r, 255, -1, S)
        return a
    r = int(N * 0.20)
    fuera, crema, dentro = cuadro(0, r), cuadro(N // 60, r - N // 60), cuadro(N // 24, r - N // 24)
    out = np.empty((N, N, 3), np.float32)
    out[:] = bgr("231815")
    out[crema > 127] = bgr("f3dfae")
    out[dentro > 127] = im[dentro > 127]
    rgba = np.dstack([np.clip(out[..., ::-1], 0, 1) * 255, fuera]).round().astype(np.uint8)
    img = Image.fromarray(rgba, "RGBA").resize((1024, 1024), Image.LANCZOS)
    img.save(os.path.join(A, "icon.png"))
    img.resize((256, 256), Image.LANCZOS).save(os.path.join(A, "icon-256.png"))
    img.save(os.path.join(A, "icon.ico"), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])


if __name__ == "__main__":
    main()
