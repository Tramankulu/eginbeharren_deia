#!/usr/bin/env python3
"""Pone cada lámina de docs/referencias/mapas al lado de la misma vista del juego.

Uso: DEIA_PAISAJES=1 DEIA_CAPTURA=fotos … (el juego) y después
     python3 tools/revisa/pares.py fotos salida     # una hoja por mapa: lámina | juego
"""
import glob
import os
import sys
import cv2
import numpy as np

fotos, salida = sys.argv[1:3]
os.makedirs(salida, exist_ok=True)
laminas = sorted(glob.glob(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../docs/referencias/mapas/*.jpg")))
# El nombre de la lámina es el de la captura: mapa_vista
filas = {}
for f in laminas:
    n = os.path.basename(f)[:4]
    g = cv2.imread(os.path.join(fotos, n + ".png"))
    if g is not None:
        # Las láminas son 2:1 y las capturas 16:9: se recorta lo que sobra arriba y abajo
        s = (g.shape[0] - g.shape[1] // 2) // 2
        filas.setdefault(n[:2], []).append(np.hstack([cv2.resize(i, (960, 480), interpolation=cv2.INTER_AREA) for i in (cv2.imread(f), g[s : g.shape[0] - s])]))
for m, h in filas.items():
    cv2.imwrite(os.path.join(salida, m + ".jpg"), np.vstack(h), [cv2.IMWRITE_JPEG_QUALITY, 88])
print(len(filas), "mapas en", salida)
