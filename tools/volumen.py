"""Con qué se modelan las armas y las manos del jugador: cañones redondos, culatas
curvas y dedos que agarran. Medidas en centímetros, tomadas de las láminas:
x a la derecha, y hacia arriba (0 = línea de mira) y z hacia la boca.

Escribe assets/figuras/armas.bin y assets/texturas/materiales.png.
    python3 tools/exporta.py   (pip install scikit-image fast-simplification)
"""
import os, struct
import cv2
import numpy as np
from scipy.interpolate import PchipInterpolator

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# ---------------------------------------------------------------- Materiales
# Una franja por material (BGR). El sombreador da brillo a los aceros (primeras
# franjas) y un poco de barniz a las maderas (las siguientes).
MAT = {
    # Tonos de acuarela: metal gris azulado y claro, maderas de castaño y miel, nada negro del todo
    "acero": (106, 101, 94), "acero_osc": (82, 75, 70), "acero_claro": (158, 160, 156), "negro": (40, 35, 38),
    "nogal": (62, 88, 128), "arce": (78, 110, 150), "roble": (104, 144, 180), "nogal_osc": (60, 78, 106),
    "baquelita": (62, 74, 106), "oliva": (92, 132, 128), "arena": (134, 172, 192), "camo": (86, 116, 104), "laton": (98, 168, 208),
    "cacha": (56, 78, 114), "piel": (134, 172, 220),
    "tela_us": (76, 124, 136), "tela_uk": (80, 123, 141), "tela_ru": (76, 132, 157), "tela_de": (98, 108, 106), "tela_z": (74, 82, 80),
    "una": (160, 188, 232),
}
FRANJA, ANCHO = 48, 1024
ALTO = 2048  # la mitad de abajo es de las manos (`manos.py`)
MANOS = 1024
LARGO = 128.0  # cm que caben a lo ancho de la textura


def materiales(manos=None):
    """Franjas pintadas como a gouache: pinceladas anchas que cambian de tono, no solo de luz."""
    rng = np.random.default_rng(3)
    t = np.zeros((ALTO - MANOS, ANCHO, 3), np.uint8)

    def mancha(x, y):
        m = cv2.GaussianBlur(rng.normal(0, 1, (FRANJA, ANCHO)).astype(np.float32), (0, 0), sigmaX=x, sigmaY=y)
        return m / m.std()

    for k, (n, c) in enumerate(MAT.items()):
        b = np.tile(np.array(c, np.float32), (FRANJA, ANCHO, 1))
        madera = n in ("nogal", "arce", "roble", "nogal_osc", "cacha")
        if madera:
            # Pocas vetas, largas y blandas, que tiran a rojizo
            v = mancha(75, 2.2) + 0.5 * np.sin(np.arange(FRANJA)[:, None] * 0.42 + 6 * np.sin(np.arange(ANCHO) / 90 + k)[None])
            f = 1 - 0.13 * np.clip((v - 0.5) / 0.5, 0, 1) - 0.09 * np.clip((v - 1.4) / 0.3, 0, 1) + 0.08 * np.clip((-v - 0.7) / 0.5, 0, 1)
            b *= f[..., None] ** np.array([1.5, 1.2, 0.8], np.float32)
        elif n == "camo":
            m = mancha(16, 13)
            b[m > 0.5] = (92, 140, 158)
            b[m < -0.9] = (74, 92, 116)
        elif n == "una":
            # De la raíz, rosada, al borde libre, casi blanco
            q = np.linspace(0, 1, FRANJA)[:, None, None]
            b += (np.array((188, 210, 238), np.float32) - b) * np.clip((q - 0.74) / 0.08, 0, 1)
            b += (np.array((174, 200, 236), np.float32) - b) * np.clip((0.24 - q) / 0.08, 0, 1)
        elif n.startswith("tela"):
            m = mancha(16, 5)
            b *= (1 - 0.10 * (m > 0.9))[..., None]
            # Arrugas: trazos curvos cruzados, más juntos cerca del puño
            raya = np.zeros((FRANJA, ANCHO), np.uint8)
            for _ in range(70):
                x, y, l = rng.uniform(0, ANCHO), rng.uniform(0, FRANJA), rng.uniform(8, 22)
                q = np.array([[x, y], [x + rng.uniform(3, 7), y + l / 2], [x + rng.uniform(-2, 3), y + l]], np.float32)
                cv2.polylines(raya, [np.round(q * 8).astype(np.int32)], False, 255, 2, cv2.LINE_AA, 3)
            b *= 1 - 0.34 * (cv2.GaussianBlur(raya, (0, 0), 1.3) / 255.0)[..., None]
        if not n.startswith(("tela", "piel", "una")):
            # La aguada: unas zonas más cálidas y otras más frías, con el borde de la pincelada
            m = mancha(34, 9)
            b *= 1 + m[..., None] * np.array([-0.035, 0.004, 0.030], np.float32)
            b *= (1 + 0.045 * np.tanh(3 * mancha(26, 5)) + 0.018 * mancha(9, 1.0))[..., None]
            # Roces: motas claras donde se ha ido la pintura
            if not madera and n != "negro":
                b *= (1 + 0.16 * (mancha(5, 1.6) > 2.35))[..., None]
        t[k * FRANJA:(k + 1) * FRANJA] = np.clip(b, 0, 255)
    t = cv2.resize(t, (2 * MANOS, ALTO - MANOS), interpolation=cv2.INTER_LINEAR)
    return np.vstack([t, np.zeros((MANOS, 2 * MANOS, 3), np.uint8) if manos is None else manos])


def uv(mat, largo, vuelta):
    """`largo` en cm; `vuelta` 0..1, de ida y vuelta para que no haya costura."""
    k = list(MAT).index(mat)
    u = np.mod(np.asarray(largo) / LARGO + 0.4, 1.0) * 0.96 + 0.02
    v = (k * FRANJA + 5 + np.abs(2 * np.mod(vuelta, 1.0) - 1) * (FRANJA - 10)) / ALTO
    return np.stack([u, v], -1)


# ---------------------------------------------------------------- Volúmenes
class Malla:
    def __init__(s, V, N, UV, F, ids=None, fino=False):
        s.V, s.N, s.UV, s.F, s.ids, s.fino = V, N, UV, F, ids, fino


def seccion(m, n):
    """Contorno redondeado (superelipse de radio 1) con puntos bien repartidos."""
    a = np.linspace(0, 2 * np.pi, 721)
    c, s = np.cos(a), np.sin(a)
    p = np.stack([np.sign(c) * np.abs(c) ** (2 / n), np.sign(s) * np.abs(s) ** (2 / n)], -1)
    d = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(p, axis=0).T))])
    q = np.linspace(0, d[-1], m + 1)[:-1]
    return np.stack([np.interp(q, d, p[:, 0]), np.interp(q, d, p[:, 1])], -1)


def piel(C, X, Y, rx, ry, n, mat, m, canto=0.0, tapas=(True, True), largo=None, fino=False):
    """Recubre una fila de secciones: centros C, ejes X e Y, medios ejes rx y ry,
    y `n`, lo cuadrada que es cada una. `canto`: redondeo de los extremos."""
    C, X, Y = (np.asarray(q, float) for q in (C, X, Y))
    k = len(C)
    rx, ry, n = (np.broadcast_to(np.asarray(q, float), (k,)).copy() for q in (rx, ry, n))
    T = np.gradient(C, axis=0)
    T /= np.maximum(np.linalg.norm(T, axis=1, keepdims=True), 1e-9)
    filas = []  # centro, X, Y, rx, ry, n
    pasos = [0.0, 0.35, 0.7, 1.0] if canto > 0 else [1.0]
    def borde(i, s):
        r = []
        for q in pasos:
            a = q * np.pi / 2
            f = canto * (1 - np.sin(a))
            r.append((C[i] + s * T[i] * canto * np.cos(a) - s * T[i] * canto, X[i], Y[i], max(rx[i] - f, rx[i] * 0.05), max(ry[i] - f, ry[i] * 0.05), n[i]))
        return r
    ini = borde(0, -1) if tapas[0] else [(C[0], X[0], Y[0], rx[0], ry[0], n[0])]
    fin = borde(k - 1, 1)[::-1] if tapas[1] else [(C[-1], X[-1], Y[-1], rx[-1], ry[-1], n[-1])]
    filas = ini + [(C[i], X[i], Y[i], rx[i], ry[i], n[i]) for i in range(1, k - 1)] + fin
    V = np.stack([c + (seccion(m, e) * [a, b]) @ np.stack([x, y]) for c, x, y, a, b, e in filas])
    # Normales suaves: tangente a lo largo por tangente alrededor
    dl = np.gradient(V, axis=0)
    da = np.roll(V, -1, 1) - np.roll(V, 1, 1)
    N = np.cross(da, dl)
    N /= np.maximum(np.linalg.norm(N, axis=2, keepdims=True), 1e-9)
    # hacia fuera
    cen = np.stack([f[0] for f in filas])[:, None]
    if ((V - cen) * N).sum() < 0:
        N = -N
    pas = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(cen[:, 0], axis=0), axis=1))])
    L = pas if largo is None else np.asarray([f[0] for f in filas]) @ np.asarray(largo, float)
    q = len(filas)
    U = np.stack([uv(mat, np.full(m, L[i]), np.arange(m) / m) for i in range(q)])
    i, j = np.meshgrid(np.arange(q - 1), np.arange(m), indexing="ij")
    a, b, c, d = i * m + j, i * m + (j + 1) % m, (i + 1) * m + j, (i + 1) * m + (j + 1) % m
    F = [np.stack([a, b, d], -1).reshape(-1, 3), np.stack([a, d, c], -1).reshape(-1, 3)]
    V, N, U = V.reshape(-1, 3), N.reshape(-1, 3), U.reshape(-1, 2)
    for hay, fila, s in ((tapas[0], 0, -1), (tapas[1], q - 1, 1)):
        if hay:
            t = T[0 if s < 0 else -1] * s
            b0 = len(V)
            anillo = V[fila * m:(fila + 1) * m]
            V = np.concatenate([V, anillo, anillo.mean(0)[None]])
            N = np.concatenate([N, np.tile(t, (m + 1, 1))])
            U = np.concatenate([U, U[fila * m:(fila + 1) * m], U[fila * m][None]])
            e = np.arange(m)
            F.append(np.stack([b0 + e, b0 + (e + 1) % m, np.full(m, b0 + m)], -1))
    return Malla(V, N, U, np.concatenate(F), fino=fino)


def mira(f):
    """Lo que dibuja `f` crece desde su eje, sin ensancharse."""
    def g(s, *a, x=0.0, **k):
        s.centro = x
        f(s, *a, x=x, **k)
        s.centro = None
    return g


class Arma:
    """Piezas de un arma; `lejos` las hace con pocas caras."""
    CUERPO, CARGADOR, CORREDERA, ABATE, CERROJO = range(5)

    def __init__(s, lejos, dy=0.0, dx=0.0):
        s.lejos, s.dy, s.dx = lejos, dy, dx
        s.p = [[] for _ in range(5)]
        s.a = s.CUERPO
        s.m = 7 if lejos else 24
        s.datos = {}
        # En pantalla las medidas reales se ven flacas: se ensancha todo menos
        # las miras, que crecen por igual desde su centro
        s.ancho, s.centro = 1.34, None

    def en(s, cual):
        s.a = cual
        return s

    def pon(s, malla):
        # De lejos sobra lo pequeño; el cargador y la corredera se quedan, que se mueven
        menudo = s.a == s.CUERPO and np.ptp(malla.V, axis=0).max() < 4.5
        if not (s.lejos and (malla.fino or menudo)):
            k = np.array([s.ancho, 1, 1]) if s.centro is None else np.array([1.2, 1.2, 1])
            c = [s.centro or 0, 0, 0]
            n = malla.N / k
            malla.N = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
            malla.V = c + (malla.V - c) * k + [s.dx, s.dy, 0]
            s.p[s.a].append(malla)

    def suave(s, z, *curvas):
        """Más estaciones por una curva que pasa por las dadas."""
        z = np.asarray(z, float)
        k = max(int((z[-1] - z[0]) / (9.0 if s.lejos else 2.0)), 3)
        zz = np.linspace(z[0], z[-1], k)
        return [zz] + [PchipInterpolator(z, np.broadcast_to(np.asarray(c, float), z.shape))(zz) for c in curvas]

    # -- a lo largo del arma
    def madera(s, mat, filas, hw, n=2.5, canto=0.7):
        """Filas (z, arriba, abajo); `hw`: medio ancho, uno o uno por fila."""
        f = np.asarray(filas, float)
        z, up, dn, w = s.suave(f[:, 0], f[:, 1], f[:, 2], hw)
        C = np.stack([0 * z, (up + dn) / 2, z], -1)
        k = len(z)
        s.pon(piel(C, np.tile([1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1)), w, (up - dn) / 2, n, mat, s.m, canto, largo=(0, 0, 1)))

    def tubo(s, z0, z1, r, y, mat="acero", x=0.0, canto=0.12, r1=None, fino=False, hueco=0.0):
        if s.centro is None and not fino:
            # Cañones y tubos algo más gruesos y de boca roma
            g = 1.10 if r < 1.4 else 1.03
            r, r1, canto, hueco = r * g, r1 and r1 * g, min(max(canto, 0.2) * 1.4, r * 0.5, abs(z1 - z0) * 0.45), hueco * g
        z = np.linspace(z0, z1, 2 if s.lejos else 4)
        C = np.stack([0 * z + x, 0 * z + y, z], -1)
        k = len(z)
        s.pon(piel(C, np.tile([1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1)), np.linspace(r, r1 or r, k), np.linspace(r, r1 or r, k) * min(s.ancho, 1.12), 2.0, mat, s.m, canto, largo=(0, 0, 1), fino=fino))
        if hueco:
            s.tubo(z1 - 0.3, z1 + 0.02, hueco, y, "negro", x, 0.0, fino=True)

    def blando(s, n, canto, fino=False):
        """Nada de aristas de taller: secciones más redondas y cantos gastados, menos en las miras."""
        if s.centro is not None or fino:
            return n, canto
        return 2 + (n - 2) * 0.55, canto * 1.7

    def caja(s, z0, z1, y0, y1, hw, mat="acero", n=5.0, canto=0.25, x=0.0, fino=False, hw1=None, sube=0.0):
        """Bloque de cantos redondeados; `sube`: cuánto se levanta la punta."""
        n, canto = s.blando(n, canto, fino)
        z = np.linspace(z0, z1, 3)
        C = np.stack([0 * z + x, (y0 + y1) / 2 + np.linspace(0, sube, 3), z], -1)
        s.pon(piel(C, np.tile([1., 0, 0], (3, 1)), np.tile([0, 1., 0], (3, 1)), np.linspace(hw, hw1 or hw, 3), abs(y1 - y0) / 2, n, mat, s.m, min(canto, hw * 0.6, abs(y1 - y0) * 0.3, abs(z1 - z0) * 0.45), largo=(0, 0, 1), fino=fino))

    def perfil(s, filas, hw, mat="acero", n=4.0, canto=0.3):
        s.madera(mat, filas, hw, *s.blando(n, canto))

    # -- barras y empuñaduras por una línea (z, y) o (z, y, x)
    def barra(s, pts, rn, rx=None, mat="acero", n=2.2, canto=0.15, curva=True, fino=False, cierra=False):
        P = np.array([[(p[2] if len(p) > 2 else 0.0), p[1], p[0]] for p in pts], float)
        rn = np.broadcast_to(np.asarray(rn, float), (len(P),))
        rx = rn if rx is None else np.broadcast_to(np.asarray(rx, float), (len(P),))
        d = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))])
        k = max(int(d[-1] / (4.0 if s.lejos else 0.7)), 2) + 1 if curva else len(P)
        q = np.linspace(0, d[-1], k) if curva else d
        f = PchipInterpolator if len(P) > 2 else (lambda a, b: (lambda t: np.interp(t, a, b)))
        P = np.stack([f(d, P[:, i])(q) for i in range(3)], -1)
        rn, rx = f(d, rn)(q), f(d, rx)(q)
        T = np.gradient(P, axis=0)
        T /= np.linalg.norm(T, axis=1, keepdims=True)
        # Los ejes acompañan a la curva sin torcerse
        x = np.array([1., 0, 0]) if abs(T[0, 0]) < 0.8 else np.array([0, 0, 1.])
        X = np.empty_like(P)
        for i in range(k):
            x = x - T[i] * (x @ T[i])
            x /= np.linalg.norm(x)
            X[i] = x
        s.pon(piel(P, X, np.cross(T, X), rx, rn, n, mat, max(s.m // 2, 6) if max(rn.max(), rx.max()) < 0.8 else s.m, canto, fino=fino, tapas=(not cierra, not cierra)))

    def aro(s, z, y, r, g, x=0.0, mat="acero_osc", fondo=None, fino=True):
        """Anillo de cara al ojo (alza)."""
        a = np.linspace(0, 2 * np.pi, 25)
        C = np.stack([x + r * np.cos(a), y + r * np.sin(a), 0 * a + z], -1)
        X = np.stack([np.cos(a), np.sin(a), 0 * a], -1)
        s.pon(piel(C, X, np.tile([0, 0, 1.], (25, 1)), g, fondo or g, 3.0, mat, 10, tapas=(False, False), fino=fino))

    def bola(s, z, y, x, r, mat="acero", estira=1.0):
        a = np.linspace(-1, 1, 5 if s.lejos else 11) * np.pi / 2 * 0.97
        k = len(a)
        C = np.stack([0 * a + x, 0 * a + y, z + r * estira * np.sin(a)], -1)
        s.pon(piel(C, np.tile([1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1)), r * np.cos(a), r * np.cos(a), 2, mat, max(s.m * 2 // 3, 6)))

    # -- piezas que se repiten
    def gatillo(s, z0, z1, y0, y1, mat="acero"):
        """Guardamonte entre z0 y z1, de y0 hasta y1, con su gatillo."""
        e = (y0 - y1) * 0.45
        s.barra([(z0, y0), (z0 + 0.15, y0 - e), (z0 + e * 0.8, y1 + 0.1), ((z0 + z1) / 2, y1), (z1 - e * 0.8, y1 + 0.1), (z1 - 0.15, y0 - e), (z1, y0)], 0.27, 0.62, mat, 2.6)
        z = z0 + (z1 - z0) * 0.42
        s.barra([(z, y0 + 0.3), (z + 0.35, y0 - e * 0.9), (z + 0.1, y0 - e * 1.5), (z + 0.6, y0 - e * 2.0)], 0.2, 0.32, "acero_claro", fino=True)

    def cantonera(s, z, up, dn, hw, mat="acero_osc"):
        s.caja(z - 0.9, z + 0.35, dn - 0.05, up + 0.05, hw * 1.04, mat, 2.6, 0.45)

    def abrazadera(s, z0, z1, up, dn, hw, mat="acero", n=2.5):
        s.caja(z0, z1, dn - 0.18, up + 0.18, hw + 0.16, mat, n, 0.12)

    @mira
    def punto(s, z, base, y=0.0, orejas=True, x=0.0, aro=False):
        """Punto de mira: su cima en la línea."""
        s.caja(z - 0.8, z + 0.8, base - 0.2, base + 0.45, 0.62, "acero_osc", 4, 0.15, x)
        s.caja(z - 0.35, z + 0.35, base, y, 0.13, "negro", 3, 0.05, x)
        if aro:
            s.aro(z, y - 0.05, 0.95, 0.13, x, fondo=0.7)
        elif orejas:
            for l in (-1, 1):
                s.barra([(z, base + 0.2, x + l * 0.60), (z, y - 0.6, x + l * 0.78), (z, y - 0.05, x + l * 0.98)], [0.55, 0.45, 0.3], 0.17, "acero_osc", 3.0, fino=True)

    @mira
    def alza_aro(s, z, base, x=0.0):
        """Alza de anillo entre dos orejas, sobre su base."""
        s.caja(z - 1.6, z + 1.8, base - 0.3, -1.35, 1.25, "acero_osc", 5, 0.2, x)
        s.caja(z - 0.18, z + 0.18, -1.6, -0.62, 0.5, "acero_osc", 5, 0.05, x, fino=True)
        s.aro(z, 0.0, 0.70, 0.17, x, fondo=0.2)
        for l in (-1, 1):
            s.barra([(z, -1.6, x + l * 1.12), (z, -0.4, x + l * 1.22), (z, 0.55, x + l * 1.18)], [1.1, 0.95, 0.6], 0.17, "acero", 4.0)
            s.tubo_x(z, -0.7, x + l * 1.4, 0.3, 0.55)

    @mira
    def alza_muesca(s, z, base, largo=5.0, x=0.0):
        """Alza de librillo: la muesca atrás y la rampa hacia delante."""
        s.caja(z - 0.3, z + largo, base - 0.2, -1.15, 0.95, "acero", 5, 0.2, x)
        s.perfil_x([(z + 0.1, -0.75, -1.2), (z + largo * 0.6, -0.95, -1.2), (z + largo - 0.3, -1.05, -1.25)], 0.72, x)
        for l in (-1, 1):
            s.caja(z - 0.22, z + 0.22, -1.3, 0.0, 0.33, "acero_osc", 4, 0.08, x + l * 0.62, fino=True)
        s.caja(z - 0.22, z + 0.22, -1.3, -0.62, 0.9, "acero_osc", 4, 0.08, x, fino=True)

    def perfil_x(s, filas, hw, x):
        f = np.asarray(filas, float)
        C = np.stack([0 * f[:, 0] + x, f[:, 1:].mean(1), f[:, 0]], -1)
        k = len(f)
        s.pon(piel(C, np.tile([1., 0, 0], (k, 1)), np.tile([0, 1., 0], (k, 1)), hw, (f[:, 1] - f[:, 2]) / 2, 4, "acero_osc", s.m, 0.1, fino=True))

    def tubo_x(s, z, y, x, medio, r, mat="acero", fino=True):
        """Cilindro atravesado (tornillos, botones)."""
        C = np.array([[x - medio, y, z], [x, y, z], [x + medio, y, z]])
        s.pon(piel(C, np.tile([0, 0, 1.], (3, 1)), np.tile([0, 1., 0], (3, 1)), r, r, 2, mat, max(s.m // 2, 8), min(medio, r) * 0.4, fino=fino))

    def ranuras(s, zs, y, hw, largo, alto):
        """Agujeros oscuros a los dos lados de una camisa."""
        for z in zs:
            for l in (-1, 1):
                C = np.array([[l * (hw - 0.05), y, z], [l * hw, y, z], [l * (hw + 0.06), y, z]])
                s.pon(piel(C, np.tile([0, 0, 1.], (3, 1)), np.tile([0, 1., 0], (3, 1)), largo / 2, alto / 2, 2.6, "negro", 14, fino=True))

    def cerrojo(s, z0, z1, y, zp, r=0.85, baja=True):
        """Cerrojo con su manivela, bajada a la derecha."""
        s.en(s.CERROJO)
        s.tubo(z0, z1, r, y, "acero_claro", canto=0.2)
        s.tubo(z0 - 1.6, z0 + 0.1, r * 1.12, y, "acero", canto=0.35)
        fin = (zp - 0.5, y - 3.6, 3.9)
        s.barra([(zp, y, 0.4), (zp, y - 0.6, 1.8), (zp - 0.2, y - 2.0, 2.9), fin], 0.42, mat="acero_claro")
        s.bola(fin[0], fin[1] - 0.4, fin[2] + 0.25, 0.98, "acero")
        s.datos["eje_cerrojo"] = (0, y)
        s.datos["pomo"] = (fin[2] + 0.25, fin[1] - 0.4, fin[0])
        s.en(s.CUERPO)

    def palanca(s, z, y, x=2.0):
        """Tirador de las automáticas."""
        s.en(s.CERROJO)
        s.barra([(z, y, x - 1.0), (z, y, x), (z - 0.2, y, x + 0.9)], 0.42, mat="acero_claro")
        s.bola(z - 0.2, y, x + 1.0, 0.55, "acero")
        s.datos["pomo"] = (x + 1.0, y, z - 0.2)
        s.en(s.CUERPO)

    def cargador(s, pts, prof, hw, mat="acero_osc", lateral=False):
        """Cargador por la línea central (z, y), con nervio y tapa."""
        s.en(s.CARGADOR)
        s.barra(pts, prof, hw, mat, 5.5, 0.12)
        (za, ya), (zb, yb) = pts[-2][:2], pts[-1][:2]
        d = np.array([zb - za, yb - ya]) / np.hypot(zb - za, yb - ya)
        s.barra([(zb, yb), (zb + d[0] * 0.7, yb + d[1] * 0.7)], prof + 0.25, hw + 0.2, "acero", 5.5, 0.12)
        for l in (-1, 1):
            s.barra([(p[0], p[1], l * hw) for p in pts], prof * 0.22, 0.12, "acero", 3, fino=True)
        s.datos["coge"] = tuple(np.array(pts[0][:2]) * 0.25 + np.array(pts[-1][:2]) * 0.75)
        s.en(s.CUERPO)

    def tornillo(s, z, y, hw, r=0.42, mat="acero_claro"):
        """Tornillo a los dos lados, con su ranura."""
        s.tubo_x(z, y, 0, hw, r, mat)
        for l in (-1, 1):
            s.barra([(z - r * 0.6, y - r * 0.3, l * (hw + 0.02)), (z + r * 0.6, y + r * 0.3, l * (hw + 0.02))], 0.07, 0.05, "negro", fino=True)

    def anilla(s, z, y, ancho=1.0, alto=1.5):
        """Anilla de la correa, colgada de `y`."""
        s.barra([(z, y + 0.4, -ancho * 0.5), (z, y - alto * 0.6, -ancho), (z, y - alto, 0), (z, y - alto * 0.6, ancho), (z, y + 0.4, ancho * 0.5)], 0.22, mat="acero_osc", fino=True)

    def bipode(s, z, y, z1):
        for l in (-1, 1):
            s.barra([(z, y, l * 0.8), (z1, y - 0.9, l * 1.7)], 0.42, mat="acero")
            s.bola(z1, y - 0.9, l * 1.7, 0.65, "acero_osc")
        s.caja(z - 1.2, z + 1.2, y - 0.6, y + 1.8, 1.5, "acero", 3)

    def pistolete(s, pts, prof, hw, mat, n=2.8):
        s.barra(pts, prof, hw, mat, n, 0.6)
