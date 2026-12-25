"""Las manos del jugador: dedos de verdad, fundidos con la palma, en las cinco
posturas que usa. Mano DERECHA, en cm; la izquierda es su espejo.

  gatillo   empuña (eje y arriba, z hacia delante) con el índice en el gatillo
  puno      empuña con los cuatro dedos
  sosten    sostiene el guardamanos desde abajo (z a lo largo del arma)
  pellizco  coge algo pequeño entre el pulgar y dos dedos, en el origen
  abierta   dedos juntos y rectos hacia z, palma hacia -x (firmes y saludo)
"""
import numpy as np
from skimage.measure import marching_cubes
import fast_simplification
from volumen import Malla, piel, uv

R = [0.98, 1.01, 0.96, 0.86]  # índice, corazón, anular, meñique


def dedo(*p, r):
    return [np.array(q, float) for q in p], r


POSTURAS = {
    "gatillo": dict(
        muneca=(2.3, -2.6, -6.6), brazo=(2.9, -4.6, -11.0),
        nudillos=[(2.9, 1.9, 0.6), (3.05, 0.1, 0.9), (3.0, -1.7, 0.7), (2.75, -3.3, 0.2)],
        dedos=[[(2.75, 2.5, 3.4), (1.7, 2.5, 5.2), (0.5, 2.1, 5.5)],
               [(2.3, 0.0, 3.1), (0.0, -0.1, 3.7), (-1.9, -0.2, 2.7)],
               [(2.2, -1.8, 2.9), (0.0, -1.9, 3.5), (-1.9, -1.9, 2.4)],
               [(2.0, -3.4, 2.4), (0.0, -3.5, 3.0), (-1.7, -3.4, 2.0)]],
        pulgar=[(1.2, 0.3, -3.6), (-0.9, 1.9, -2.6), (-2.2, 2.4, -0.3), (-2.35, 2.2, 1.9)]),
    "puno": dict(
        muneca=(2.5, -1.6, -6.6), brazo=(3.4, -3.0, -11.2),
        nudillos=[(2.95, 2.3, 0.7), (3.1, 0.5, 0.95), (3.0, -1.3, 0.8), (2.75, -2.9, 0.3)],
        dedos=[[(2.4, 2.4, 3.0), (0.2, 2.4, 3.6), (-1.8, 2.2, 2.7)],
               [(2.4, 0.5, 3.2), (0.1, 0.5, 3.8), (-1.95, 0.4, 2.8)],
               [(2.2, -1.4, 3.0), (0.0, -1.5, 3.6), (-1.9, -1.5, 2.5)],
               [(2.0, -3.0, 2.5), (0.0, -3.1, 3.1), (-1.7, -3.0, 2.1)]],
        pulgar=[(1.4, 0.9, -3.5), (-0.8, 2.6, -2.4), (-2.0, 3.4, 0.0), (-1.7, 3.6, 2.2)]),
    # Para la izquierda se refleja: aquí el pulgar sube por la derecha
    "sosten": dict(
        muneca=(5.2, -4.9, -4.9), brazo=(9.4, -8.0, -8.0),
        nudillos=[(1.7, -3.9, 2.7), (1.6, -4.2, 0.9), (1.7, -4.1, -0.9), (1.9, -3.8, -2.6)],
        dedos=[[(-0.9, -4.0, 3.5), (-3.0, -2.5, 3.9), (-3.0, -0.3, 4.0)],
               [(-1.1, -4.2, 1.6), (-3.2, -2.6, 1.9), (-3.1, -0.1, 2.0)],
               [(-1.0, -4.1, -0.3), (-3.1, -2.6, -0.1), (-3.0, -0.4, 0.0)],
               [(-0.6, -3.8, -2.1), (-2.7, -2.7, -1.9), (-2.9, -0.9, -1.8)]],
        pulgar=[(4.0, -3.3, -2.5), (4.0, -1.5, -1.0), (3.55, 0.35, 0.2), (2.65, 1.35, 1.3)], gordo=1.24),
    "pellizco": dict(
        muneca=(3.2, -2.6, -7.4), brazo=(4.8, -5.0, -11.4),
        nudillos=[(2.4, 1.4, -3.0), (2.9, 0.0, -2.8), (2.9, -1.6, -3.0), (2.6, -3.1, -3.4)],
        dedos=[[(2.4, 2.0, -0.4), (1.4, 1.2, 1.0), (0.6, 0.3, 0.6)],
               [(2.8, 0.4, 0.0), (1.8, -0.4, 1.4), (0.7, -0.9, 0.9)],
               [(2.6, -1.6, -0.3), (1.2, -2.2, 0.6), (-0.2, -2.3, -0.4)],
               [(2.2, -3.2, -1.0), (0.8, -3.6, -0.3), (-0.3, -3.4, -1.3)]],
        pulgar=[(1.4, -0.6, -5.4), (-0.6, 0.5, -3.7), (-1.3, 0.6, -1.5), (-0.7, 0.0, 0.3)]),
    "abierta": dict(
        muneca=(0.2, -0.6, -7.2), brazo=(0.3, -0.7, -11.6),
        nudillos=[(0.3, 2.7, 0.4), (0.45, 0.9, 0.7), (0.4, -0.9, 0.4), (0.2, -2.6, -0.3)],
        dedos=[[(0.2, 2.5, 4.2), (-0.05, 2.25, 6.4), (-0.4, 2.0, 8.2)],
               [(0.35, 0.8, 4.8), (0.1, 0.72, 7.3), (-0.3, 0.65, 9.2)],
               [(0.3, -0.9, 4.4), (0.05, -0.8, 6.8), (-0.35, -0.65, 8.6)],
               [(0.05, -2.5, 3.1), (-0.15, -2.25, 5.0), (-0.45, -1.95, 6.6)]],
        pulgar=[(-0.7, 1.2, -4.6), (-1.2, 2.9, -2.6), (-1.2, 3.7, -0.2), (-1.0, 3.6, 1.8)]),
}


# Las armas son más anchas que de verdad y los dedos llegan a rodearlas
for p in POSTURAS.values():
    p["dedos"] = [[(x * 1.16, y, z) for x, y, z in d] for d in p["dedos"]]
    p["pulgar"] = [(x * 1.16, y, z) for x, y, z in p["pulgar"]]
    p["nudillos"] = [(x * 1.10, y, z) for x, y, z in p["nudillos"]]


def capsula(X, a, b, ra, rb):
    d = b - a
    h = np.clip(((X - a) @ d) / (d @ d), 0, 1)
    return np.linalg.norm(X - a - h[..., None] * d, axis=-1) - (ra + (rb - ra) * h), h


def une(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b + (a - b) * h - k * h * (1 - h)


def campo(X, p):
    """Distancia a la mano, y qué dedo es (0 palma … 1 yema de cada uno)."""
    mu, br = np.array(p["muneca"], float), np.array(p["brazo"], float)
    nud = [np.array(q, float) for q in p["nudillos"]]
    pul = [np.array(q, float) for q in p["pulgar"]]
    # Palma: metacarpos fundidos entre sí
    palma = capsula(X, br, mu, 2.75, 2.35)[0]
    for k, n in enumerate(nud):
        ini = mu + (n - mu) * 0.12
        palma = une(palma, capsula(X, ini, n, 1.55, [1.18, 1.22, 1.15, 1.02][k])[0], 1.3)
    palma = une(palma, capsula(X, mu + (pul[0] - mu) * 0.2, pul[0], 1.7, 1.55)[0], 1.4)
    # Almohadilla del pulgar, hacia la base del índice
    palma = une(palma, capsula(X, pul[0], nud[0] * 0.72 + pul[0] * 0.28, 1.2, 0.95)[0], 1.3)
    d = palma
    cerca = np.full(X.shape[:-1], 0.25)
    quien = np.zeros(X.shape[:-1])
    dedos = []
    for k in range(4):
        r = R[k]
        q = [nud[k]] + [np.array(v, float) for v in p["dedos"][k]]
        f = None
        for j in range(3):
            g, h = capsula(X, q[j], q[j + 1], r * [1.16, 1.0, 0.95][j], r * [1.0, 0.95, 0.80][j])
            g0 = f
            f = g if f is None else une(f, g, 0.22)
            avance = (j + h) if j else h
            if j == 0:
                t = avance
            else:
                t = np.where(g < g0m, avance, t)
            g0m = g if j == 0 else np.minimum(g0m, g)
        dedos.append((f, t))
    q, gordo = pul, p.get("gordo", 1.0)
    f = None
    for j in range(3):
        g, h = capsula(X, q[j], q[j + 1], [1.5, 1.16, 1.08][j] * gordo, [1.16, 1.08, 0.90][j] * gordo)
        f = g if f is None else une(f, g, 0.35)
        if j == 0:
            t, g0m = h, g
        else:
            t = np.where(g < g0m, j + h, t)
            g0m = np.minimum(g0m, g)
    dedos.append((f, t))
    # Los dedos se funden con la palma pero apenas entre ellos: quedan surcos
    todos = dedos[0][0]
    for f, _ in dedos[1:4]:
        todos = une(todos, f, 0.12)
    d = une(palma, todos, 0.75)
    d = une(d, dedos[4][0], 0.7)
    ids = np.full(X.shape[:-1], 0.42)
    mejor = palma
    # El pulgar no lleva tinta propia: sigue a la palma y una raya ahí parece una herida
    for (f, t), i in zip(dedos[:4], (0.66, 0.24, 0.66, 0.24)):
        m = f < mejor
        w = np.clip((t - 0.15) / 0.75, 0, 1)
        w = w * np.clip((palma - f) / 0.7, 0, 1)  # sin rayas donde nace
        ids = np.where(m, 0.42 + (i - 0.42) * w, ids)
        mejor = np.minimum(mejor, f)
    return d, ids


def mano(nombre, paso=0.17, caras=5200):
    p = POSTURAS[nombre]
    pts = np.array([p["muneca"], p["brazo"]] + p["nudillos"] + p["pulgar"] + sum(p["dedos"], []), float)
    a, b = pts.min(0) - 3.2, pts.max(0) + 3.2
    ejes = [np.arange(a[i], b[i], paso) for i in range(3)]
    X = np.stack(np.meshgrid(*ejes, indexing="ij"), -1)
    d = campo(X, p)[0]
    V, F, _, _ = marching_cubes(d, 0.0, spacing=(paso,) * 3)
    V = V + a
    V, F = fast_simplification.simplify(V.astype(np.float32), F.astype(np.uint32), target_count=caras)
    V = V.astype(float)
    # Normales del propio volumen, así salen lisas
    e = 0.05
    N = np.stack([campo(V + np.eye(3)[i] * e, p)[0] - campo(V - np.eye(3)[i] * e, p)[0] for i in range(3)], -1)
    N /= np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-9)
    ids = campo(V, p)[1]
    return Malla(V, N, uv("piel", V[:, 2], np.full(len(V), 0.3)), F.astype(int), ids)


def manga(tela, m=26):
    """Antebrazo con la manga, a lo largo de -z desde la muñeca (origen)."""
    # Puño, pliegues que se deshacen hacia el codo
    z = np.concatenate([[0, 0.5, 1.6, 2.2], np.arange(2.9, 46, 0.9), [50, 60, 75]])
    r = np.interp(z, [0, 0.5, 1.6, 2.2, 3.4, 12, 30, 46, 75], [3.05, 3.35, 3.4, 3.15, 3.7, 4.5, 5.6, 6.4, 7.6])
    r = r + np.where(z > 2.5, 0.20 * np.sin(z * 1.55) * np.exp(-(z - 3) / 11), 0)
    k = len(z)
    C = np.stack([0.25 * np.sin(z * 0.33) * (z > 2), 0.18 * np.cos(z * 0.41) * (z > 2), -z], -1)
    X, Y = np.tile([-1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1))
    s = piel(C, X, Y, r, r * 0.94, 2.1, tela, m, 0.25)
    s.ids = np.where(s.V[:, 2] > -1.9, 0.20, 0.52)
    return s
