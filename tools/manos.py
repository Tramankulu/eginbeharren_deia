"""Las manos del jugador: dedos de verdad, fundidos con la palma, en las cinco
posturas que usa. Mano DERECHA, en cm; la izquierda es su espejo.

  gatillo   empuña (eje y arriba, z hacia delante) con el índice en el gatillo
  puno      empuña con los cuatro dedos
  sosten    sostiene el guardamanos desde abajo (z a lo largo del arma)
  pellizco  coge algo pequeño entre el pulgar y dos dedos, en el origen
  abierta   dedos juntos y rectos hacia z, palma hacia -x (firmes y saludo)
"""
import cv2
import numpy as np
from skimage.measure import marching_cubes
import fast_simplification
from volumen import MANOS, Malla, piel, uv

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
    # Para la izquierda se refleja: aquí el pulgar se apoya a lo largo, por la derecha, con la uña a la vista
    "sosten": dict(
        muneca=(5.2, -4.9, -4.9), brazo=(9.4, -8.0, -8.0),
        nudillos=[(1.7, -3.9, 2.7), (1.6, -4.2, 0.9), (1.7, -4.1, -0.9), (1.9, -3.8, -2.6)],
        dedos=[[(-0.9, -4.0, 3.5), (-3.0, -2.5, 3.9), (-3.0, -0.3, 4.0)],
               [(-1.1, -4.2, 1.6), (-3.2, -2.6, 1.9), (-3.1, -0.1, 2.0)],
               [(-1.0, -4.1, -0.3), (-3.1, -2.6, -0.1), (-3.0, -0.4, 0.0)],
               [(-0.6, -3.8, -2.1), (-2.7, -2.7, -1.9), (-2.9, -0.9, -1.8)]],
        pulgar=[(4.0, -3.3, -2.5), (4.15, -1.7, 0.1), (3.95, -0.1, 2.3), (3.15, 0.75, 4.1)], gordo=1.18),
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


def paso(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def unidad(v):
    v = np.asarray(v, float)
    return v / max(np.linalg.norm(v), 1e-9)


def une_mallas(ms):
    b = np.cumsum([0] + [len(q.V) for q in ms])
    return Malla(*(np.concatenate([getattr(q, c) for q in ms]) for c in ("V", "N", "UV")), np.concatenate([q.F + o for q, o in zip(ms, b)]), np.concatenate([q.ids for q in ms]))


class Mano:
    """Una postura: la palma, los cuatro dedos y el pulgar, cada uno con su forma.

    Cada dedo es una pieza que nace fundida de la palma y luego va suelta: donde uno
    tapa a otro el borde sale limpio, sin puntos compartidos."""
    PALMA, PULGAR = 0, 5

    def __init__(s, p):
        v = lambda q: np.array(q, float)
        s.mu, s.br, s.nud, s.pul = v(p["muneca"]), v(p["brazo"]), [v(q) for q in p["nudillos"]], [v(q) for q in p["pulgar"]]
        s.gordo = p.get("gordo", 1.0)
        s.dedos = [[s.nud[k]] + [v(q) for q in p["dedos"][k]] for k in range(4)]
        # A lo largo (hacia los dedos), a lo ancho (hacia el meñique) y el dorso
        s.largo = unidad(np.mean(s.nud, 0) - s.mu)
        s.ancho = s.nud[3] - s.nud[0]
        s.dorso = unidad(np.cross(s.largo, s.ancho))
        if s.dorso @ (np.mean([d[3] for d in s.dedos], 0) - np.mean(s.nud, 0)) > 0:
            s.dorso = -s.dorso

    def palma(s, X):
        d = capsula(X, s.br, s.mu, 2.45, 2.12)[0]
        for k, n in enumerate(s.nud):
            d = une(d, capsula(X, s.mu + (n - s.mu) * 0.14, n, 1.55, [1.16, 1.20, 1.13, 1.02][k])[0], 1.2)
            # Nudillo
            d = une(d, np.linalg.norm(X - n - s.dorso * 0.34 + s.largo * 0.12, axis=-1) - [0.98, 1.02, 0.95, 0.84][k], 0.55)
        # Base del pulgar y canto del meñique
        d = une(d, capsula(X, s.mu + (s.pul[0] - s.mu) * 0.2, s.pul[0], 1.72, 1.62)[0], 1.3)
        d = une(d, capsula(X, s.mu * 0.75 + s.nud[3] * 0.25 - s.dorso * 0.5, s.nud[3] - s.dorso * 0.45 - s.largo * 0.7, 1.50, 1.12)[0], 1.0)
        return une(d, capsula(X, s.pul[0], s.nud[0] * 0.72 + s.pul[0] * 0.28, 1.2, 0.95)[0], 1.3)

    def suelto(s, X, k, desde=0):
        """El dedo k (4: pulgar) sin fundir, desde su falange `desde`; y a qué altura cae (0 nudillo … 3 yema)."""
        if k < 4:
            q, r, a, b, m = s.dedos[k], R[k] * 1.03, (1.14, 1.0, 0.94), (1.0, 0.94, 0.84), 0.20
        else:
            q, r, a, b, m = s.pul, s.gordo, (1.55, 1.16, 1.12), (1.16, 1.08, 0.94), 0.35
        f = t = cerca = None
        for j in range(desde, 3):
            g, h = capsula(X, q[j], q[j + 1], r * a[j], r * b[j])
            if f is None:
                f, t, cerca = g, j + h, g
            else:
                f, t, cerca = une(f, g, m), np.where(g < cerca, j + h, t), np.minimum(cerca, g)
            if j < 2:
                # Las articulaciones abultan
                f = une(f, np.linalg.norm(X - q[j + 1], axis=-1) - r * b[j] * 1.04, 0.3)
        return f, t

    def forma(s, X, i):
        """Distancia a la pieza i (0 palma, 1-4 dedos, 5 pulgar)."""
        return s.palma(X) if i == 0 else une(s.palma(X), s.suelto(X, i - 1)[0], 0.75 if i < 5 else 0.8)

    def todo(s, X):
        pa = s.palma(X)
        return np.min([pa] + [une(pa, s.suelto(X, k)[0], 0.75) for k in range(5)], 0)

    def normal(s, X, i, e=0.05):
        N = np.stack([s.forma(X + np.eye(3)[j] * e, i) - s.forma(X - np.eye(3)[j] * e, i) for j in range(3)], -1)
        return N / np.maximum(np.linalg.norm(N, axis=-1, keepdims=True), 1e-9)

    def tinta(s, X, i):
        """Número de pieza, que se iguala poco a poco con la palma donde nace el dedo: si salta
        o cambia deprisa, el juego lo entinta y parece una mancha."""
        if i == 0:
            return np.full(len(X), 0.42)
        f, t = s.suelto(X, i - 1)
        w = paso(0.20, 1.1, t) if i < 5 else paso(0.4, 1.7, t)
        return 0.42 + ((0.51, 0.33, 0.51, 0.33, 0.60)[i - 1] - 0.42) * w * np.clip((s.palma(X) - f) / 0.6, 0, 1)

    def malla(s, i, paso_=0.15):
        q = np.array([s.mu, s.br] + s.nud + s.pul if i == 0 else s.dedos[i - 1] if i < 5 else s.pul)
        a, b = q.min(0) - 2.9, q.max(0) + 2.9
        X = np.stack(np.meshgrid(*[np.arange(a[j], b[j], paso_) for j in range(3)], indexing="ij"), -1)
        V, F, _, _ = marching_cubes(s.forma(X, i), 0.0, spacing=(paso_,) * 3)
        V = V + a
        if i:
            # Solo lo que sobresale de la palma
            F = F[((s.palma(V) - s.forma(V, i)) > 0.02)[F].any(1)]
            usados, F = np.unique(F, return_inverse=True)
            V, F = V[usados], F.reshape(-1, 3)
        caras = 2000 if i == 0 else 760 if i < 5 else 900
        V, F = fast_simplification.simplify(V.astype(np.float32), F.astype(np.uint32), target_count=min(caras, len(F) - 1))
        V, F = V.astype(float), F.astype(int)
        N = s.normal(V, i)
        c = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
        mal = (c * N[F].mean(1)).sum(1) < 0
        F[mal] = F[mal][:, ::-1]
        return V, N, F, s.tinta(V, i)

    def color(s, X, i):
        """La pintura de la pieza i en los puntos X: RGB 0..1."""
        n = s.normal(X, i, 0.03)
        c = np.tile(np.array([207, 165, 128], float) / 255, (len(X), 1))
        def tono(m, k):
            nonlocal c
            c = c * (1 - m[:, None] * (1 - np.array(k)))
        linea = np.zeros(len(X))
        def traza(m):
            nonlocal linea
            linea = np.maximum(linea, np.clip(m, 0, 1))
        raya = lambda d, w: 1 - paso(w * 0.5, w * 1.7, np.abs(d))
        # Rubor en nudillos y yemas
        for q in s.nud + [d[1] for d in s.dedos] + [d[3] for d in s.dedos] + [s.pul[2], s.pul[3]]:
            tono(0.8 * (1 - paso(0.6, 1.9, np.linalg.norm(X - q, axis=1))), (1.0, 0.95, 0.92))
        # Sombra de los rincones, en dos escalones de aguada
        occ = np.mean([np.clip(s.todo(X + n * h) / h, 0, 1) for h in (0.35, 0.9, 2.0)], 0)
        tono(1 - paso(0.64, 0.74, occ), (0.87, 0.80, 0.77))
        tono(1 - paso(0.40, 0.48, occ), (0.84, 0.78, 0.76))
        # Articulaciones: arrugas por fuera y pliegue por dentro
        for k in ([i - 1] if i else []):
            q = s.dedos[k] if k < 4 else s.pul
            r = R[k] if k < 4 else 1.1 * s.gordo
            # El pulgar solo dobla a la vista en una
            for j in (1, 2) if k < 4 else (2,):
                te, ts = unidad(q[j] - q[j - 1]), unidad(q[j + 1] - q[j])
                bis = unidad(te + ts)
                do = te - ts if np.linalg.norm(te - ts) > 0.25 else s.dorso
                do = unidad(do - bis * (do @ bis))
                v = X - q[j]
                a, l, fuera = v @ bis, v @ np.cross(bis, do), n @ do
                junto = 1 - paso(1.3 * r, 1.7 * r, np.linalg.norm(v, axis=1))
                for o, m in ((-0.16, 0.34), (0.16, 0.24)):
                    traza((0.50 if j == 1 else 0.34) * raya(a - o * (1 - 1.6 * (l / r) ** 2), 0.04) * (1 - paso(m * r, (m + 0.22) * r, np.abs(l))) * paso(0.3, 0.6, fuera) * junto)
                traza(0.55 * raya(a - 0.10 * (l / r) ** 2, 0.045) * paso(0.25, 0.6, -fuera) * junto)
            if k < 4:
                te = unidad(q[1] - q[0])
                traza(0.45 * raya((X - q[0]) @ te - 1.25, 0.045) * paso(0.3, 0.6, -(n @ s.dorso)) * paso(0.05, 0.3, s.palma(X)))
        # Donde un dedo toca a otro, o se cierra sobre la palma
        for k in range(5):
            if k + 1 != i:
                f, t = s.suelto(X, k, 1)
                # Donde nace no toca: sale de ahí
                traza(0.85 * (1 - paso(0.04, 0.13, f)) * (paso(1.7, 2.0, t) if i == 0 or k == 4 else 1))
        if i:
            traza(0.8 * (1 - paso(0.03, 0.12, s.palma(X))) * paso(1.7, 2.0, s.suelto(X, i - 1)[1]))
        # Entre los nudillos, el surco que sube por el dorso
        w = X - s.dorso * ((X - s.nud[0]) @ s.dorso)[:, None]
        plano = lambda q: q - s.dorso * ((q - s.nud[0]) @ s.dorso)
        for k in range(3):
            m = (s.nud[k] + s.nud[k + 1]) / 2
            d, h = capsula(w, plano(m + s.largo * 1.3), plano(m - s.largo * (2.3 - 0.3 * k)), 0.07, 0.0)
            traza(0.72 * (1 - paso(0.0, 0.07, d)) * (1 - h) ** 0.6 * paso(0.25, 0.6, n @ s.dorso))
            tono(0.55 * (1 - paso(0.05, 0.75, d)) * (1 - h) * paso(0.2, 0.6, n @ s.dorso), (0.89, 0.83, 0.80))
        if i in (0, 5):
            # Rayas de la palma: vida, cabeza y corazón. De 0 (índice) a 1 (meñique) y hacia la muñeca
            e = s.nud[0] * 1.0
            u, z = (w - plano(e)) @ unidad(s.ancho) / np.linalg.norm(s.ancho), -((w - plano(e)) @ s.largo) / np.linalg.norm(np.mean(s.nud, 0) - s.mu)
            dentro = paso(0.55, 0.85, -(n @ s.dorso))
            t = np.linspace(0, 1, 160)[:, None]
            for a, b, f, g in (((-0.25, 0.32), (0.50, 0.36), (0.42, 0.98), 0.75), ((-0.22, 0.30), (0.40, 0.30), (1.02, 0.62), 0.6), ((1.20, 0.30), (0.70, 0.12), (0.18, 0.08), 0.6)):
                l = (1 - t) ** 2 * np.array(a) + 2 * t * (1 - t) * np.array(b) + t * t * np.array(f)
                d = np.min([np.hypot((u - x) * 5.4, (z - y) * 6.6) for x, y in l], 0)
                traza(g * 0.8 * (1 - paso(0.03, 0.10, d)) * dentro)
        t = linea[:, None]
        return np.clip(c * (1 - t) + np.array([0.36, 0.20, 0.13]) * t, 0, 1)

    def unas(s, m=9):
        """Las cinco uñas: un parche ovalado que se posa en el dorso de cada yema."""
        mallas = []
        a = np.linspace(-1, 1, m)
        A, B = np.meshgrid(a, a, indexing="ij")
        # Del cuadrado al óvalo, sin puntos de sobra en las esquinas
        U, W = A * np.sqrt(1 - B * B / 2), B * np.sqrt(1 - A * A / 2)
        for k, q in enumerate(s.dedos + [s.pul]):
            q0, q1, q2 = q[1:]
            r = R[k] * 0.86 if k < 4 else 0.96 * s.gordo
            z = unidad(q2 - q1)
            # El dorso queda al otro lado de donde se dobla el dedo
            y = q1 - (q0 + q2) / 2
            y = unidad(y - z * (y @ z))
            x = np.cross(y, z)
            P = q2 + z * r * 0.05 + U[..., None] * z * r * 0.74 + W[..., None] * x * r * 0.66 + y * 2.2 * r
            for _ in range(60):
                P = P - y * np.maximum(s.suelto(P, k)[0], 0.0)[..., None] * 0.8
            # Abombada: asoma por el centro y se mete en la carne por el borde
            P = P + y * (0.11 - 0.15 * (U * U + W * W)[..., None] ** 3)
            N = np.cross(np.gradient(P, axis=0), np.gradient(P, axis=1))
            N *= np.sign((N * y).sum(-1, keepdims=True))
            N /= np.maximum(np.linalg.norm(N, axis=-1, keepdims=True), 1e-9)
            i = np.arange(m * m).reshape(m, m)
            c = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4)
            F = np.concatenate([c[:, [0, 1, 2]], c[:, [0, 2, 3]]])
            ids = np.full(m * m, (0.57, 0.27, 0.57, 0.27, 0.66)[k])
            mallas.append(Malla(P.reshape(-1, 3), N.reshape(-1, 3), uv("una", P[..., 2].ravel(), (1 + (U.ravel() * 0.5 + 0.5) * 0.98) / 2), F, ids))
        return mallas


def todas():
    """Las cinco manos ya con su sitio en la textura, y la mitad de abajo de `materiales.png` (BGR)."""
    import xatlas
    at, piezas = xatlas.Atlas(), []
    for n, p in POSTURAS.items():
        m = Mano(p)
        # Las que se ven de cerca en primera persona llevan más píxeles
        dens = 0.75 if n in ("puno", "abierta") else 1.0
        for i in range(6):
            V, N, F, I = m.malla(i)
            piezas.append((n, m, i, V, N, F, I))
            at.add_mesh((V * dens).astype(np.float32), F.astype(np.uint32), N.astype(np.float32))
    co, po = xatlas.ChartOptions(), xatlas.PackOptions()
    co.max_cost = 4.0
    po.resolution, po.padding, po.bilinear, po.create_image = MANOS, 3, True, False
    px = 40.0
    while True:
        # Dos cuadrados, uno al lado del otro
        po.texels_per_unit = px
        at.generate(co, po)
        if at.atlas_count <= 2:
            break
        px *= 0.96
    img, lleno = np.zeros((MANOS, MANOS * 2, 3), np.float32), np.zeros((MANOS, MANOS * 2), np.uint8)
    salida = {n: [] for n in POSTURAS}
    for j, (n, m, i, V, N, F, I) in enumerate(piezas):
        vm, idx, t = at[j]
        # Las caras sin área se quedan sin sitio
        t, idx = np.nan_to_num(t), idx[np.isfinite(t[idx]).all((1, 2))]
        # A qué cuadrado ha ido cada punto
        hoja = np.asarray(at.get_mesh_vertex_assignment(j)[0]).astype(int)
        q = t * MANOS + np.stack([hoja * MANOS, 0 * hoja], -1)
        cara = np.full(lleno.shape, -1, np.int32)
        for k, tri in enumerate(idx):
            cv2.fillConvexPoly(cara, np.round((q[tri] - 0.5) * 256).astype(np.int32), int(k), cv2.LINE_8, 8)
        yy, xx = np.nonzero(cara >= 0)
        f = idx[cara[yy, xx]]
        A, B, C = q[f[:, 0]], q[f[:, 1]], q[f[:, 2]]
        z = np.stack([xx + 0.5, yy + 0.5], -1)
        cr = lambda a, b: a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]
        den = cr(B - A, C - A)
        den = np.where(np.abs(den) < 1e-9, 1e-9, den)
        wb, wc = cr(z - A, C - A) / den, cr(B - A, z - A) / den
        w = np.clip(np.stack([1 - wb - wc, wb, wc], -1), 0, 1)
        w /= w.sum(-1, keepdims=True)
        P = (V[vm][f] * w[..., None]).sum(1)
        img[yy, xx] = m.color(P, i)[:, ::-1]
        lleno[yy, xx] = 1
        T = np.stack([q[:, 0] / (2 * MANOS), 0.5 + q[:, 1] / (2 * MANOS)], -1)
        salida[n].append(Malla(V[vm], N[vm], T, idx.astype(int), I[vm]))
        if i == 5:
            salida[n] += m.unas()
    # Los márgenes toman el color vecino, para que no asomen costuras
    _, lab = cv2.distanceTransformWithLabels(1 - lleno, cv2.DIST_L2, 5, labelType=cv2.DIST_LABEL_PIXEL)
    ys, xs = np.nonzero(lleno)
    o = np.zeros(lab.max() + 1, np.int64)
    o[lab[ys, xs]] = np.arange(len(ys))
    print(f"manos: {px:.0f} px/cm, ocupado {lleno.mean() * 100:.0f} %, caras {[sum(len(q.F) for q in v) for v in salida.values()]}")
    return salida, np.round(img[ys[o[lab]], xs[o[lab]]] * 255).astype(np.uint8)


def manga(tela, m=26):
    """Antebrazo con la manga, a lo largo de -z desde la muñeca (origen): puño vuelto con
    su costura y su botón, y pliegues que se deshacen hacia el codo."""
    z = np.concatenate([[0, 0.12, 0.45, 0.7, 0.82, 3.0, 3.35, 3.5], np.arange(4.1, 46, 0.9), [50, 60, 75]])
    r = np.interp(z, [0, 0.12, 0.45, 0.7, 0.82, 3.0, 3.35, 3.5, 5.2, 12, 30, 46, 75], [2.75, 2.98, 3.06, 3.0, 3.08, 3.36, 3.28, 2.98, 3.62, 4.4, 5.6, 6.4, 7.6])
    r = r + np.where(z > 4, 0.24 * np.sin(z * 1.35) * np.exp(-(z - 4) / 12), 0)
    k = len(z)
    C = np.stack([0.25 * np.sin(z * 0.33) * paso(3, 6, z), 0.18 * np.cos(z * 0.41) * paso(3, 6, z), -z], -1)
    X, Y = np.tile([-1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1))
    s = piel(C, X, Y, r, r * 0.94, 2.1, tela, m, 0.12)
    s.ids = np.where(s.V[:, 2] > -0.75, 0.32, np.where(s.V[:, 2] > -3.4, 0.20, 0.52))
    # Botón, a cada lado para que se vea en las dos manos
    ms = [s]
    for q in (-1, 1):
        a = np.array([0.0, 0.45, 0.8, 1.0]) * 0.42
        b = np.arange(10) * np.pi / 5
        c, n = np.array([q * 2.55, 2.0, -2.0]), unidad([q * 2.55, 2.0, 0])
        x, y = np.array([0, 0, 1.0]), np.cross([0, 0, 1.0], n)
        P = np.concatenate([c + n * (0.20 - 0.10 * (e / 0.42) ** 4) + e * (np.cos(b)[:, None] * x + np.sin(b)[:, None] * y) for e in a])
        N = np.concatenate([np.array([unidad(n + 0.9 * e * (np.cos(g) * x + np.sin(g) * y)) for g in b]) for e in a])
        F = np.array([t for i in range(3) for j in range(10) for t in ((i * 10 + j, i * 10 + (j + 1) % 10, i * 10 + 10 + j), (i * 10 + (j + 1) % 10, i * 10 + 10 + (j + 1) % 10, i * 10 + 10 + j))])
        ms.append(Malla(P, N, uv("baquelita", P[:, 2], np.full(len(P), 0.3)), F, np.full(len(P), 0.85)))
    return une_mallas(ms)
