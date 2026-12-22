#!/usr/bin/env python3
"""Hace el icono a partir del boceto del soldado (assets/icon-boceto.png).

Deja assets/icon.png, icon-256.png e icon.ico.
Uso: python3 tools/icono.py   (numpy, opencv y Pillow)
"""
import os
import cv2
import numpy as np
from PIL import Image, ImageDraw

A = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
N = 2048  # se compone al doble y se reduce


def cuadro(margen, r):
    a = Image.new("L", (N, N))
    ImageDraw.Draw(a).rounded_rectangle((margen, margen, N - 1 - margen, N - 1 - margen), r, 255)
    return a


def main():
    # Ampliar sin dientes: suaviza las manchas y conserva la línea de tinta
    b = cv2.imread(os.path.join(A, "icon-boceto.png"))
    b = cv2.resize(b, None, fx=4, fy=4, interpolation=cv2.INTER_LANCZOS4)
    b = cv2.bilateralFilter(b, 11, 26, 7)
    b = np.clip(b * 1.5 - cv2.GaussianBlur(b, (0, 0), 5) * 0.5, 0, 255)
    # Algo más de contraste y color, para que se lea en pequeño
    g = b.mean(-1, keepdims=True)
    b = np.clip((g + (b - g) * 1.18 - 128) * 1.08 + 130, 0, 255).astype(np.uint8)
    m = N // 26
    foto = Image.fromarray(b[..., ::-1]).resize((N - 2 * m, N - 2 * m), Image.LANCZOS)
    r = int(N * 0.20)
    im = Image.new("RGB", (N, N), "#231815")
    im.paste("#f3dfae", (0, 0), cuadro(N // 64, r - N // 64))
    lienzo = Image.new("RGB", (N, N))
    lienzo.paste(foto, (m, m))
    im.paste(lienzo, (0, 0), cuadro(m, r - m))
    im.putalpha(cuadro(0, r))
    im = im.resize((1024, 1024), Image.LANCZOS)
    im.save(os.path.join(A, "icon.png"))
    im.resize((256, 256), Image.LANCZOS).save(os.path.join(A, "icon-256.png"))
    im.save(os.path.join(A, "icon.ico"), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])


if __name__ == "__main__":
    main()
