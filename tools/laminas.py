"""Piezas de los soldados sacadas de las láminas dibujadas.

El ancho de cada pieza se mide en la vista de frente y el fondo en la de perfil;
la pintura es el propio dibujo, enrollado alrededor de la forma. Las medidas son
filas (y, borde izquierdo, borde derecho) en píxeles de la lámina, por dentro de
la línea de tinta.
"""
import os
import cv2
import numpy as np

AQUI = os.path.join(os.path.dirname(os.path.abspath(__file__)), "laminas")
TINTA = np.array([0.10, 0.075, 0.065], np.float32)
# La luz del juego es cálida: se compensa para que la tela se vea del color de la lámina
TONO = {k: np.array(v, np.float32) for k, v in dict(us=(0.98, 1.10, 1.14), uk=(1.0, 1.08, 1.10), ru=(0.92, 1.03, 1.30), de=(1.02, 1.08, 1.12), abrigo_de=(1.02, 1.08, 1.12)).items()}
_hojas = {}


def hoja(nombre, k=4):
    """Lámina ampliada, con la línea de tinta nítida y sin el grano del papel."""
    if nombre not in _hojas:
        i = cv2.imread(os.path.join(AQUI, nombre + ".png"))
        i = cv2.fastNlMeansDenoisingColored(i, None, 4, 6, 5, 15)
        i = cv2.resize(i, None, fx=k, fy=k, interpolation=cv2.INTER_CUBIC)
        # Filtro de choque: devuelve el filo a los bordes que emborrona ampliar
        for _ in range(2):
            g = cv2.GaussianBlur(cv2.cvtColor(i, cv2.COLOR_BGR2GRAY), (0, 0), k * 0.45).astype(np.float32)
            lap = cv2.GaussianBlur(cv2.Laplacian(g, cv2.CV_32F, ksize=5), (0, 0), 1.0)[..., None]
            m = np.clip(lap / 140, -1, 1)
            n = np.ones((3, 3), np.uint8)
            i = np.clip(i + np.maximum(m, 0) * (cv2.erode(i, n).astype(np.float32) - i) - np.minimum(m, 0) * (cv2.dilate(i, n).astype(np.float32) - i), 0, 255).astype(np.uint8)
        _hojas[nombre] = i[..., ::-1].astype(np.float32) / 255
    return _hojas[nombre]


def entona(img, c):
    """Compensa la luz cálida en la tela; cuero negro y metal se quedan como están."""
    sat = (c.max(-1) - c.min(-1)) / np.maximum(c.max(-1), 0.05)
    w = np.clip((sat - 0.20) / 0.15, 0, 1)[..., None]
    return c * (1 + (TONO.get(img, 1.0) - 1) * w)


def refleja(y0):
    """Por encima de `y0` la chaqueta tapa la pierna: se repite la tela de debajo."""
    return lambda x, p: (x, np.where(p < y0, 2 * y0 - p, p))


class Vista:
    """Una vista de una pieza. `y`: (píxel, altura local) de dos puntos;
    `sentido`: +1 si el borde derecho del dibujo es el lado positivo del eje."""

    def __init__(self, img, filas, y, sentido, eje=None, k=4, tinte=None, arreglo=None, dentro=2.2):
        self.dentro = dentro
        self.img, self.sentido, self.k, self.tinte, self.arreglo = img, sentido, k, tinte, arreglo
        self.f = np.array(filas, float)
        (self.p0, self.l0), (self.p1, self.l1) = y
        self.eje = eje

    def px(self, y):
        return self.p0 + (y - self.l0) * (self.p1 - self.p0) / (self.l1 - self.l0)

    def bordes(self, y):
        p = self.px(y)
        return np.interp(p, self.f[:, 0], self.f[:, 1]), np.interp(p, self.f[:, 0], self.f[:, 2])

    def medida(self, y, esc):
        """Semiancho y centro (respecto del eje de la pieza), en metros."""
        a, b = self.bordes(y)
        p = self.px(y)
        (ya, xa), (yb, xb) = self.eje
        c = xa + (p - ya) * (xb - xa) / (yb - ya)
        return (b - a) / 2 * esc, ((a + b) / 2 - c) * esc * self.sentido

    def color(self, s, y):
        """Color del dibujo; `s` va de -1 a 1 de borde a borde."""
        a, b = self.bordes(y)
        p = np.clip(self.px(y), self.f[0, 0], self.f[-1, 0])
        # Donde la silueta va inclinada, la línea de tinta ocupa más a lo ancho
        def margen(col):
            q = np.arange(self.f[0, 0], self.f[-1, 0] + 1)
            m = self.dentro * np.minimum(np.hypot(1, np.gradient(np.interp(q, self.f[:, 0], self.f[:, col]))) * 1.25 - 0.25, 5)
            return np.interp(p, q, cv2.dilate(m.astype(np.float32)[:, None], np.ones((5, 1), np.uint8))[:, 0])
        a, b = a + margen(1), b - margen(2)
        x = (a + b) / 2 + s * self.sentido * (b - a) / 2
        if self.arreglo:
            x, p = self.arreglo(x, p)
        H = hoja(self.img, self.k)
        c = cv2.remap(H, ((x + 0.5) * self.k - 0.5).astype(np.float32), ((p + 0.5) * self.k - 0.5).astype(np.float32), cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        c = entona(self.img, c)
        return self.tinte(c) if self.tinte else c


def pieza(ancho, fondo, delante, detras, y0, y1, esc, filas=30, cols=36, n=2.3, relieves=(), modo="fb", px=900, costados=(None, None), domo=None):
    """Malla (vértices, normales, uv, caras) y pintura de una pieza.

    ancho, fondo: vistas que dan la forma. delante, detras: vistas que la pintan
    (con modo "lados", por fuera y por dentro). relieves: (vista, x0, y0, x1, y1,
    alto) en píxeles del dibujo, para bolsas y mochilas. costados: vistas de perfil
    para el lado -x y el +x. domo: altura a partir de la cual se redondea."""
    ys = list(np.linspace(y1, y0, filas))
    # u: 0..1 cada mitad de la vuelta. Se da la vuelta empezando por -x
    us = list(np.linspace(0, 1, cols // 2 + 1))
    giro = 0.0 if modo == "fb" else np.pi / 2
    mitades = (delante, detras)

    def s_de(u):
        th = (u - 0.5) * np.pi
        e = np.sign(np.sin(th)) * np.abs(np.sin(th)) ** (2 / n)
        return 0.55 * e + 0.45 * (2 * u - 1)

    tabla_u = np.linspace(0, 1, 2001)
    tabla_s = s_de(tabla_u)
    cajas = [[], []]
    extra = [[], []]
    for v, x0, a0, x1, a1, h in relieves:
        m = mitades.index(v)
        yl = sorted([v.l0 + (a - v.p0) * (v.l1 - v.l0) / (v.p1 - v.p0) for a in (a0, a1)])
        a, b = v.bordes((yl[0] + yl[1]) / 2)
        ss = sorted([((x - (a + b) / 2) / ((b - a) / 2) * v.sentido) for x in (x0, x1)])
        uu = np.interp(np.clip(ss, -1, 1), tabla_s, tabla_u)
        cajas[m].append((uu[0], uu[1], yl[0], yl[1], h))
        e = 0.004
        ys += [yl[0] - e, yl[0] + e, yl[1] - e, yl[1] + e]
        extra[m] += [uu[0] - 0.006, uu[0] + 0.006, uu[1] - 0.006, uu[1] + 0.006]

    def limpia(v, eps):
        r = []
        for x in sorted(v):
            if not r or x - r[-1] > eps:
                r.append(x)
        return np.array(r)

    ys = limpia([y for y in ys if min(y0, y1) <= y <= max(y0, y1)], 0.003)[::-1]
    V, U, F, base = [], [], [], 0
    lienzos = []
    alto = abs(y1 - y0)
    for m in range(2):
        u = limpia([x for x in us + extra[m] if 0 <= x <= 1], 0.005)
        u[0], u[-1] = 0, 1
        Y, W = np.meshgrid(ys, u, indexing="ij")
        a, cx = ancho.medida(Y, esc)
        b, cz = fondo.medida(Y, esc)
        if domo is not None:
            red = np.sqrt(np.clip(1 - (np.maximum(Y - domo, 0) / (y1 - domo + 1e-6)) ** 2, 0.02, 1))
            a, b = a * red, b * red
        th = (W - 0.5) * np.pi if m == 0 else np.pi - (W - 0.5) * np.pi
        th = th + giro
        pot = lambda t: np.sign(t) * np.abs(t) ** (2 / n)
        dx, dz = pot(np.sin(th)), pot(np.cos(th))
        P = np.stack([cx + a * dx, Y, cz + b * dz], -1)
        N = np.stack([np.sin(th) / a, 0 * a, np.cos(th) / b], -1)
        N /= np.linalg.norm(N, axis=-1, keepdims=True)
        for u0, u1, l0, l1, h in cajas[m]:
            P = P + N * (h * ((W > u0) & (W < u1) & (Y > l0) & (Y < l1)))[..., None]
        r, c = Y.shape
        V.append(P.reshape(-1, 3))
        U.append(np.stack([W, (y1 - Y) / alto], -1).reshape(-1, 2) * 1.0)
        i = base + np.arange(r * c).reshape(r, c)
        q = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4)
        if m == 1:
            q = q[:, ::-1]
        F.append(np.concatenate([q[:, [0, 1, 2]], q[:, [0, 2, 3]]]))
        base += r * c
        # Pintura de esta mitad
        largo = (np.pi * np.sqrt((a.max() ** 2 + b.max() ** 2) / 2)) * 1.05
        w, hh = int(largo * px), int(alto * px)
        tu, ty = np.meshgrid((np.arange(w) + 0.5) / w, y1 - (np.arange(hh) + 0.5) / hh * alto)
        c = mitades[m].color(s_de(tu) * (1 if m == 0 or modo == "fb" else -1), ty)
        # Hacia los costados manda la vista de perfil
        t = (tu - 0.5) * np.pi
        for lado, v in zip((-1, 1), costados):
            if v:
                corte = np.pi / 4 if n > 3 else 0.95
                q = np.clip((lado * t - corte) / (0.03 if n > 3 else 0.12) + 0.5, 0, 1)[..., None]
                z = np.abs(np.cos(t)) ** (2 / n) * (1 if m == 0 else -1)
                c = c * (1 - q) + v.color(0.5 * z + 0.5 * z * np.abs(z) ** 0.3, ty) * q
        lienzos.append(c)
    return V, U, F, lienzos, ys


def monta(partes):
    """Cierra los extremos y da normales. Devuelve v, n, uv por mitad y caras."""
    V, U, F, L, ys = partes
    v = np.concatenate(V)
    mitad = np.concatenate([np.full(len(x), k) for k, x in enumerate(V)])
    uv = np.concatenate(U)
    f = np.concatenate(F)
    # Tapas: un abanico por extremo, del color de la tinta (mitad 2)
    for fila in (0, -1):
        aro = []
        o = 0
        for m in range(2):
            c = len(V[m]) // len(ys)
            i = o + np.arange(c) + (0 if fila == 0 else (len(ys) - 1) * c)
            aro.append(i if m == 0 else i[::-1])
            o += len(V[m])
        aro = np.concatenate(aro)
        p = v[aro]
        k = len(v)
        v = np.concatenate([v, p, p.mean(0, keepdims=True)])
        mitad = np.concatenate([mitad, np.full(len(p) + 1, 2)])
        uv = np.concatenate([uv, np.full((len(p) + 1, 2), 0.5)])
        a = k + np.arange(len(p))
        t = np.stack([a, np.roll(a, -1), np.full(len(p), k + len(p))], -1)
        f = np.concatenate([f, t if fila == 0 else t[:, ::-1]])
    # Las caras deben mirar hacia fuera
    cen = v.mean(0)
    def fuera(f):
        a, b, c = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
        return np.cross(b - a, c - a), (a + b + c) / 3
    nn, cc = fuera(f)
    eje = np.stack([0 * cc[:, 0] + cen[0], cc[:, 1], 0 * cc[:, 0] + cen[2]], -1)
    lateral = mitad[f[:, 0]] < 2
    d = np.where(lateral, (nn * (cc - eje)).sum(1), nn[:, 1] * np.sign(cc[:, 1] - cen[1]))
    # Cada mitad se gira entera: las paredes de los relieves no se juzgan solas
    for m in range(2):
        g = mitad[f[:, 0]] == m
        d[g] = d[g].sum()
    f[d < 0] = f[d < 0][:, ::-1]
    nn, _ = fuera(f)
    # Normales suaves, compartidas por los puntos que coinciden en el espacio
    lat = f[lateral]
    clave = np.unique(np.round(v * 5000).astype(int), axis=0, return_inverse=True)[1].ravel()
    ac = np.zeros((clave.max() + 1, 3))
    for k in range(3):
        np.add.at(ac, clave[lat[:, k]], nn[lateral])
    n = ac[clave]
    tapa = mitad == 2
    n[tapa] = np.array([0, 1, 0]) * np.sign(v[tapa, 1:2] - cen[1])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
    return v.astype(np.float32), n.astype(np.float32), uv, mitad, f.astype(np.uint32), L


# ---------------------------------------------------------------- Medidas
def cuerpo(nac):
    """Torso, pierna, brazo y (si la hay) mochila de un ejército."""
    if nac in ("us", "uk"):
        e = 0.00382
        Y = ((282, 0.0), (502, -0.84))
        tf = Vista(nac, [(122, 117, 150), (130, 108, 158), (137, 95, 168), (143, 88, 178), (150, 87, 183), (160, 86, 182), (180, 85, 181), (200, 84, 181), (228, 83, 181), (262, 84, 188), (300, 82, 187)], Y, -1, ((122, 135), (300, 135)))
        tb = Vista(nac, [(122, 592, 628), (130, 585, 636), (137, 573, 647), (143, 565, 656), (150, 561, 661), (180, 560, 662), (228, 562, 662), (262, 556, 672), (296, 562, 672)], Y, 1, ((122, 610), (300, 610)))
        ts = Vista(nac, [(122, 294, 322), (130, 288, 324), (140, 282, 328), (150, 276, 331), (160, 269, 331), (180, 265, 331), (200, 260, 331), (228, 261, 331), (265, 262, 331), (300, 256, 333)], Y, -1, ((122, 297), (300, 297)))
        torso = dict(ancho=tf, fondo=ts, delante=tf, detras=tb, y0=-0.066, y1=0.608, esc=e, filas=24, cols=40, relieves=[
            (tf, 84, 225, 106, 260, 0.036), (tf, 106.5, 225, 131, 260, 0.040), (tf, 150, 225, 174, 260, 0.040), (tf, 174.5, 225, 187, 260, 0.036),
            *([(tf, 156, 176, 176, 222, 0.024)] if nac == "us" else [(tf, 92, 181, 127, 219, 0.036), (tf, 143, 181, 178, 219, 0.036)]), (tb, 563, 230, 600.5, 280, 0.055), (tb, 601.5, 230, 670, 280, 0.070)])
        lf = Vista(nac, [(282, 78, 134), (300, 76, 134), (320, 66, 134), (340, 64, 133), (360, 63, 130), (372, 72, 127), (390, 71, 121), (400, 62, 119), (410, 59, 121), (420, 62, 119), (430, 60, 112), (440, 56, 111), (448, 59, 112), (455, 66, 106), (460, 65, 101), (480, 63, 96), (490, 66, 94), (500, 64, 92)], Y, -1, ((282, 102), (502, 79)))
        lb = Vista(nac, [(296, 612, 670), (320, 612, 672), (340, 611, 674), (360, 613, 674), (374, 616, 667), (390, 619, 667), (400, 616, 668), (410, 615, 676), (420, 621, 679), (430, 617, 675), (440, 616, 674), (449, 626, 668), (455, 630, 665), (480, 636, 664), (500, 637, 664)], Y, 1, ((282, 640), (502, 651)), arreglo=refleja(300))
        ls = Vista(nac, [(282, 411, 474), (320, 412, 474), (340, 413, 474), (360, 415, 473), (380, 411, 472), (400, 412, 468), (412, 404, 463), (420, 401, 457), (430, 401, 458), (440, 405, 460), (449, 411, 450), (460, 412, 447), (480, 414, 444), (501, 415, 447)], Y, 1, ((282, 443), (502, 431)), arreglo=lambda x, p: (x, np.where(p < 328, 328 + (328 - p) * 0.8, p)))
        pierna = dict(ancho=lf, fondo=ls, delante=lf, detras=lb, costados=(None, ls), y0=-0.862, y1=0.02, esc=e, filas=34, cols=22)
        A = ((166, 0.0), (281, -0.535))
        af = Vista(nac, [(142, 172, 180), (147, 168, 186), (155, 168, 190), (166, 169, 193), (180, 171, 197), (200, 174, 202), (220, 178, 210), (240, 185, 213), (255, 189, 217), (262, 192, 219), (270, 195, 215), (291, 198, 214)], A, 1, ((166, 181), (291, 206)))
        as_ = Vista(nac, [(142, 301, 322), (146, 296, 326), (155, 292, 329), (166, 290, 330), (200, 289, 331), (220, 288, 331), (240, 286, 329), (255, 283, 325), (265, 284, 322), (270, 285, 319), (280, 283, 314), (291, 283, 309)], A, -1, ((166, 310), (291, 296)))
        brazo = dict(ancho=af, fondo=as_, delante=as_, detras=as_, modo="lados", y0=-0.535, y1=0.088, domo=0.01, esc=e, filas=26, cols=22)
        mb = Vista(nac, [(141, 581, 643), (146, 578, 647), (160, 572, 649), (180, 569, 652), (200, 570, 651), (208, 575, 646), (215, 584, 637)], Y, 1, ((140, 610), (217, 610)))
        ms = Vista(nac, [(160, 390, 408), (166, 384, 409), (180, 379, 409), (195, 376, 409), (207, 375, 409), (215, 378, 409), (221, 384, 407)], ((159, 0.541), (222, 0.249)), 1, ((140, 437), (217, 437)), dentro=1.2)
        mochila = dict(ancho=mb, fondo=ms, delante=mb, detras=mb, costados=(ms, ms), y0=0.249, y1=0.541, esc=e, filas=14, cols=24, n=4.0)
        return dict(torso=torso, pierna=pierna, brazo=brazo, mochila=mochila)
    if nac == "ru":
        e = 0.00376
        Y = ((309, 0.0), (532, -0.84))
        tf = Vista("ru", [(152, 147, 180), (158, 144, 182), (165, 134, 187), (169, 120, 203), (173, 114, 210), (180, 112, 212), (200, 113, 212), (220, 115, 212), (240, 115, 213), (262, 114, 216), (290, 113, 217), (318, 114, 218)], Y, -1, ((152, 164), (318, 165)), arreglo=lambda x, p: (np.where((p > 262) & (x < 165), 331.5 - x, x), p))
        tb = Vista("ru", [(150, 475, 503), (158, 468, 507), (165, 458, 518), (172, 455, 528), (180, 454, 531), (200, 459, 532), (220, 459, 532), (240, 459, 533), (260, 458, 540), (280, 452, 547), (300, 446, 539), (322, 442, 539)], ((152, 0.590), (322, -0.034)), 1, ((150, 494), (322, 494)))
        ts = Vista("ru", [(152, 318, 348), (158, 312, 351), (165, 307, 355), (180, 302, 360), (200, 294, 361), (220, 291, 361), (245, 289, 361), (262, 291, 360), (290, 286, 367), (318, 281, 371)], Y, -1, ((152, 326), (318, 326)))
        torso = dict(ancho=tf, fondo=ts, delante=tf, detras=tb, y0=-0.034, y1=0.590, esc=e, filas=24, cols=40, relieves=[
            (tf, 187, 244, 219, 280, 0.038), (tf, 116, 244, 148, 280, 0.038), (tb, 460, 246, 491, 270, 0.028), (tb, 509, 248, 545, 302, 0.055)])
        lf = Vista("ru", [(309, 165, 220), (325, 165, 219), (340, 164, 221), (360, 161, 227), (380, 163, 230), (390, 165, 228), (400, 170, 221), (410, 173, 217), (420, 171, 219), (430, 168, 219), (437, 172, 216), (443, 176, 213), (460, 176, 212), (480, 179, 212), (500, 180, 212), (512, 180, 212), (540, 181, 212)], Y, 1, ((309, 194), (532, 196)))
        lb = Vista("ru", [(334, 641, 683), (340, 641, 684), (360, 641, 685), (390, 639, 688), (400, 639, 687), (415, 641, 677), (430, 639, 679), (437, 642, 676), (444, 638, 670), (460, 638, 670), (480, 639, 669), (500, 639, 668), (540, 640, 667)], Y, 1, ((309, 660), (532, 654)), arreglo=refleja(338))
        ls = Vista("ru", [(309, 298, 370), (335, 297, 369), (360, 302, 370), (385, 304, 373), (400, 306, 369), (415, 313, 363), (430, 313, 371), (440, 319, 367), (447, 330, 368), (470, 331, 368), (490, 334, 366), (505, 335, 366), (520, 336, 367), (540, 336, 367)], Y, -1, ((309, 334), (532, 351)), arreglo=lambda x, p: (x, np.where(p < 374, 374 + (374 - p) * 0.5, p)))
        pierna = dict(ancho=lf, fondo=ls, delante=lf, detras=lb, costados=(None, ls), y0=-0.862, y1=0.02, esc=e, filas=34, cols=22)
        A = ((190, 0.0), (314, -0.535))
        af = Vista("ru", [(165, 200, 214), (175, 200, 218), (190, 201, 222), (207, 203, 228), (220, 206, 231), (240, 209, 237), (260, 212, 242), (280, 216, 245), (300, 220, 248), (308, 222, 246), (325, 225, 245)], A, 1, ((190, 211), (314, 235)))
        as_ = Vista("ru", [(165, 326, 352), (175, 322, 359), (190, 317, 363), (220, 315, 362), (250, 312, 359), (280, 308, 351), (300, 307, 341), (304, 307, 338), (318, 305, 334)], A, -1, ((190, 339), (314, 321)))
        brazo = dict(ancho=af, fondo=as_, delante=as_, detras=as_, modo="lados", y0=-0.535, y1=0.098, domo=0.01, esc=e, filas=26, cols=22)
        mb = Vista("ru", [(174, 614, 668), (179, 612, 670), (200, 612, 674), (220, 609, 676), (240, 608, 676), (249, 611, 673), (253, 615, 669)], Y, 1, ((172, 642), (254, 642)))
        ms = Vista("ru", [(189, 366, 378), (194, 366, 386), (205, 366, 394), (218, 365, 397), (240, 364, 398), (252, 366, 393), (259, 370, 386)], ((188, 0.515), (260, 0.207)), -1, ((172, 330), (254, 330)), dentro=1.2)
        mochila = dict(ancho=mb, fondo=ms, delante=mb, detras=mb, costados=(ms, ms), y0=0.207, y1=0.515, esc=e, filas=14, cols=24, n=4.0)
        return dict(torso=torso, pierna=pierna, brazo=brazo, mochila=mochila)
    # Alemán: no hay perfil de cuerpo entero, así que el fondo es el de los otros
    e = 0.00228
    Y = ((376, 0.0), (744, -0.84))
    d = -560
    q = lambda filas: [(y, a + d, b + d) for y, a, b in filas]
    ej = lambda a, b, c, f: ((a, b + d), (c, f + d))
    otro = cuerpo("us")
    ruso = cuerpo("ru")

    class Fondo:
        def __init__(self, v, esc, k=1.0):
            self.v, self.esc, self.k = v, esc, k

        def medida(self, y, _):
            a, c = self.v.medida(y, self.esc)
            return a * self.k, c

    YF = ((103, 0.608), (402, -0.075))
    tf = Vista("de", q([(103, 704, 756), (110, 700, 764), (118, 693, 784), (125, 682, 802), (135, 667, 810), (150, 658, 813), (170, 655, 811), (200, 653, 807), (240, 653, 810), (280, 653, 812), (310, 652, 812), (350, 653, 822), (380, 650, 828), (402, 651, 831)]), YF, -1, ej(103, 733, 402, 740), dentro=3)
    tb = Vista("de", q([(105, 1034, 1082), (112, 1024, 1090), (120, 1016, 1097), (130, 1003, 1106), (140, 990, 1125), (150, 988, 1136), (170, 991, 1139), (200, 993, 1141), (270, 994, 1143), (300, 990, 1146), (380, 986, 1147), (425, 982, 1146)]), ((105, 0.608), (425, -0.075)), 1, ej(105, 1062, 425, 1064), dentro=3)
    torso = dict(ancho=tf, fondo=Fondo(otro["torso"]["fondo"], 0.00382, 1.08), delante=tf, detras=tb, y0=-0.075, y1=0.600, esc=e, filas=26, cols=40, relieves=[
        (tf, 654, 250, 699, 309, 0.036), (tf, 746, 250, 806, 311, 0.036), (tf, 709, 274, 731, 294, 0.010), (tf, 764, 318, 820, 371, 0.022), (tb, 996, 272, 1046, 390, 0.050)])
    lf = Vista("de", q([(376, 652, 733), (400, 653, 733), (440, 648, 734), (480, 643, 725), (500, 641, 721), (540, 640, 719), (560, 635, 712), (580, 632, 718), (595, 637, 716), (615, 639, 709), (628, 646, 706), (640, 652, 699), (660, 653, 699), (680, 655, 697), (700, 655, 695), (715, 656, 696), (735, 652, 696), (750, 650, 696)]), Y, -1, ej(376, 693, 744, 675), dentro=6)
    lb = Vista("de", q([(430, 1063, 1143), (460, 1061, 1143), (480, 1057, 1143), (500, 1054, 1144), (520, 1056, 1143), (540, 1063, 1143), (560, 1067, 1144), (580, 1066, 1146), (600, 1075, 1147), (615, 1071, 1149), (630, 1073, 1149), (641, 1083, 1143), (650, 1088, 1135), (680, 1093, 1133), (715, 1095, 1135), (750, 1095, 1135)]), Y, 1, ej(376, 1100, 744, 1115), dentro=6, arreglo=refleja(445))
    pierna = dict(ancho=lf, fondo=Fondo(ruso["pierna"]["fondo"], 0.00376, 0.9), delante=lf, detras=lb, y0=-0.862, y1=0.02, esc=e, filas=34, cols=22)
    A = ((183, 0.0), (374, -0.535))
    af = Vista("de", q([(140, 812, 836), (150, 812, 846), (170, 813, 850), (200, 813, 856), (240, 817, 865), (260, 829, 869), (300, 838, 873), (330, 840, 879), (345, 840, 884), (374, 845, 882)]), A, 1, ej(183, 832, 374, 862), dentro=6)
    ab = Vista("de", q([(148, 966, 984), (160, 957, 985), (180, 951, 987), (220, 943, 988), (260, 933, 988), (300, 928, 978), (340, 925, 973), (370, 925, 962), (396, 928, 958)]), ((183, 0.0), (396, -0.535)), -1, ej(183, 968, 396, 943), dentro=7)
    brazo = dict(ancho=af, fondo=Fondo(otro["brazo"]["fondo"], 0.00382, 0.92), delante=af, detras=ab, y0=-0.535, y1=0.088, domo=0.01, esc=e, filas=26, cols=22)
    return dict(torso=torso, pierna=pierna, brazo=brazo)


def abrigo(nac):
    """Abrigo largo (soviético y alemán), hasta la rodilla."""
    tono = lambda *k: lambda c: np.clip(c * np.array(k, np.float32), 0, 1)
    f = lambda filas, dx, dy: [(y - dy, a - dx, b - dx) for y, a, b in filas]
    # Medio cuerpo del dibujo (el otro lo tapa el fusil) y su reflejo
    der = [(85, 466), (95, 471), (105, 480), (115, 498), (125, 508), (150, 510), (175, 500), (200, 493), (215, 504), (240, 511), (262, 511), (285, 511), (300, 516), (320, 521), (350, 531), (380, 541), (400, 546), (430, 554), (452, 557)]
    v1 = Vista("abrigo_de", f([(y, 874 - x, x) for y, x in der], 310, 70), ((15, 0.608), (382, -0.40)), -1, ((15, 127), (382, 127)), dentro=2.5,
               arreglo=lambda x, p: (np.where(x < 127, 254 - x, x), p), tinte=tono(1.25, 1.08, 0.78) if nac == "ru" else None)
    v2 = Vista("abrigo_ru", f([(104, 876, 932), (110, 870, 937), (120, 864, 943), (130, 862, 953), (150, 865, 963), (200, 868, 966), (240, 864, 978), (300, 864, 980), (345, 844, 976), (380, 840, 984), (400, 836, 990), (430, 830, 1000), (455, 828, 1000)], 800, 90), ((14, 0.608), (365, -0.40)), 1, ((14, 110), (365, 113)), dentro=2.5,
               tinte=tono(0.88, 1.0, 1.28) if nac == "de" else tono(1.1, 1.06, 0.92))
    t = cuerpo("us")["torso"]["fondo"]

    class Fondo:
        def medida(self, y, _):
            a, c = t.medida(np.maximum(y, -0.06), 0.00382)
            return a + np.clip(-0.02 - y, 0, 1) * 0.17, c * np.clip((y + 0.4) / 0.3, 0, 1)

    class Ancho:
        def medida(self, y, _):
            a, c = v1.medida(y, 0.0027)
            return np.maximum(a, np.interp(y, [0.05, 0.12, 0.45, 0.5], [0, 0.182, 0.182, 0])), c

    return dict(ancho=Ancho(), fondo=Fondo(), delante=v1, detras=v2, y0=-0.40, y1=0.600, esc=0.0027, filas=34, cols=40, px=750, relieves=[
        (v1, 152, 140, 203, 193, 0.038), (v1, 51, 140, 102, 193, 0.038)])


def parche_us():
    """Banderita del brazo derecho, tal y como está dibujada."""
    b = cuerpo("us")["brazo"]
    v, u = np.meshgrid(np.linspace(0, 1, 5), np.linspace(0, 1, 7), indexing="ij")
    y, z = -0.045 - v * 0.088, 0.052 - u * 0.104
    a, cx = b["ancho"].medida(y, b["esc"])
    f, cz = b["fondo"].medida(y, b["esc"])
    x = cx + a * np.clip(1 - np.abs((z - cz) / f) ** 2.3, 0.05, 1) ** (1 / 2.3) + 0.004
    p = np.stack([x, y, z], -1).reshape(-1, 3).astype(np.float32)
    n = np.tile(np.array([1, 0, 0], np.float32), (len(p), 1))
    i = np.arange(35).reshape(5, 7)
    q = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4)
    t = np.concatenate([q[:, [0, 1, 2]], q[:, [0, 2, 3]]])
    nn = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
    t[nn[:, 0] < 0] = t[nn[:, 0] < 0][:, ::-1]
    # u = 0 es la parte de delante: en el dibujo mira a la derecha
    H = hoja("us")[int(157.5 * 4):int(180.5 * 4), int(427 * 4):int(455 * 4)]
    uv = np.stack([1 - u, v], -1).reshape(-1, 2)
    return p, n, uv, np.zeros(len(p), int), t.astype(np.uint32), [cv2.resize(H, (150, 124), interpolation=cv2.INTER_AREA)]


# ---------------------------------------------------------------- Cara y cascos
def muestra(img, x, y, k=4):
    H = hoja(img, k)
    # remap no admite filas de más de 32767 puntos
    m = -(-len(x) // 1024) * 1024
    q = [np.resize((v + 0.5) * k - 0.5, m).reshape(-1, 1024).astype(np.float32) for v in (x, y)]
    return cv2.remap(H, *q, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE).reshape(-1, 3)[:len(x)]


def espalda(nac, p):
    """El dibujo de la espalda, de plano, sobre lo que sobresale de ella."""
    v = cuerpo(nac)["torso"]["detras"]
    x = v.eje[0][1] + p[:, 0] / 0.00228
    return entona(nac, muestra(nac, x, v.px(p[:, 1]))), 1.0


OVALO = np.array([(775, 98), (775, 126), (780, 140), (789, 155), (799, 166), (811, 171), (823, 166), (832, 155), (840, 140), (845, 126), (846, 98), (811, 91)], np.float32)
_ov = np.zeros((800, 800), np.uint8)
cv2.fillPoly(_ov, [np.round((OVALO - [740, 60]) * 5).astype(np.int32)], 255)
_ov = cv2.GaussianBlur(_ov, (0, 0), 5).astype(np.float32) / 255


def cara(p, n):
    """Retrato de frente sobre la cabeza: color y opacidad en cada punto."""
    x = 811 - p[:, 0] / 0.00158
    y = 115 + (0.1385 - p[:, 1]) / 0.00136
    m = _ov[np.clip((y - 60) * 5, 0, 799).astype(int), np.clip((x - 740) * 5, 0, 799).astype(int)]
    return muestra("ru", x, y), m * np.clip((n[:, 2] - 0.10) / 0.12, 0, 1) * (p[:, 2] > 0)


def piel():
    return np.median(hoja("ru")[130 * 4:145 * 4, 778 * 4:795 * 4].reshape(-1, 3), 0)


# Cada vista: hoja, silueta de arriba y borde de abajo (polilíneas en píxeles) y
# dónde caen los extremos del casco; `s` es el sentido del eje horizontal
CASCOS = {
    "us": dict(
        delante=("casco_us", [(414, 100), (418, 85), (425, 60), (440, 38), (460, 24), (483, 20), (506, 24), (526, 38), (541, 60), (548, 85), (552, 100)], [(414, 113), (430, 107), (460, 101), (483, 100), (506, 101), (536, 107), (552, 113)], -1),
        lado=("casco_us", [(12, 108), (22, 90), (28, 62), (45, 30), (75, 11), (115, 5), (155, 13), (185, 35), (200, 58), (208, 85), (218, 98)], [(12, 117), (40, 122), (70, 119), (110, 109), (150, 96), (185, 91), (205, 94), (218, 102)], 1),
        detras=("casco_us", [(679, 108), (686, 90), (690, 65), (705, 40), (728, 25), (753, 20), (780, 25), (803, 40), (816, 65), (822, 90), (827, 108)], [(679, 115), (700, 116), (753, 118), (805, 116), (827, 115)], 1)),
    "ru": dict(
        delante=("ru", [(731, 135), (742, 105), (752, 75), (770, 50), (790, 38), (810, 35), (832, 40), (852, 55), (868, 80), (876, 108), (884, 135)], [(731, 140), (745, 115), (765, 99), (790, 89), (810, 86), (832, 88), (852, 97), (872, 115), (884, 140)], -1),
        lado=("cascos", [(243, 126), (252, 105), (260, 70), (275, 42), (300, 26), (330, 22), (360, 28), (385, 50), (400, 80), (408, 98), (417, 110)], [(243, 131), (270, 131), (300, 122), (330, 107), (360, 100), (385, 102), (405, 110), (417, 116)], 1),
        detras=("cascos", [(444, 115), (455, 85), (465, 58), (480, 38), (500, 28), (520, 25), (542, 29), (562, 42), (578, 65), (588, 90), (598, 108)], [(444, 119), (470, 128), (520, 131), (570, 126), (598, 113)], 1)),
    "de": dict(
        delante=None,
        lado=("de", [(664, 180), (680, 150), (692, 105), (705, 65), (735, 32), (775, 19), (820, 20), (860, 40), (888, 75), (902, 110), (930, 146)], [(664, 191), (700, 196), (740, 185), (780, 162), (815, 143), (850, 133), (890, 137), (930, 153)], 1),
        detras=("cascos", [(8, 130), (18, 105), (25, 75), (35, 50), (55, 35), (97, 28), (138, 35), (158, 50), (168, 75), (175, 105), (185, 130)], [(8, 136), (40, 144), (97, 149), (150, 146), (185, 137)], 1)),
    "uk": dict(
        delante=None,
        lado=("cascos", [(649, 125), (660, 100), (668, 65), (690, 38), (720, 24), (745, 22), (775, 30), (800, 52), (812, 75), (822, 92), (829, 100)], [(649, 131), (680, 131), (710, 124), (745, 112), (775, 100), (805, 95), (829, 103)], 1),
        detras=("cascos", [(842, 130), (853, 100), (862, 70), (880, 45), (900, 35), (918, 33), (940, 38), (962, 52), (980, 75), (992, 100), (1003, 118)], [(842, 136), (880, 144), (920, 146), (970, 138), (1003, 122)], 1)),
}


def casco(nac, p, n, borde, lo, hi):
    """Color del casco dibujado; `borde` es la altura del ala bajo cada punto y
    lo, hi la caja del casco."""
    v = CASCOS[nac]
    az = np.arctan2(p[:, 0], p[:, 2])
    cx, cz = (lo[0] + hi[0]) / 2, (lo[2] + hi[2]) / 2
    rx, rz = (hi[0] - lo[0]) / 2, (hi[2] - lo[2]) / 2
    lat = np.clip((p[:, 1] - borde) / (hi[1] - borde), 0, 1)  # 0 en el ala, 1 en la coronilla
    r = np.hypot((p[:, 0] - cx) / rx, (p[:, 2] - cz) / rz)
    sal = np.zeros((len(p), 3), np.float32)

    def pon(m, vista, h):
        img, sup, inf, s = vista
        a, b = np.array(sup, float), np.array(inf, float)
        u = (a[0, 0] + a[-1, 0]) / 2 + np.clip(h * s, -0.985, 0.985) * (a[-1, 0] - a[0, 0]) / 2
        # A media altura las líneas del dibujo ya suben por la cúpula
        t = np.clip(1 - np.sqrt(np.clip(1 - np.clip(r, 0, 1) ** 2, 0, 1)) * 0 - lat, 0.03, 0.97)
        y0, y1 = np.interp(u, a[:, 0], a[:, 1]), np.interp(u, b[:, 0], b[:, 1])
        techo = a[:, 1].min()
        # Altura real salvo que se salga de la silueta
        y = np.clip(techo + t * (y1 - techo), y0 + 2.5, y1 - 1.5)
        c = muestra(img, u, y)
        sal[m] = c[m]

    f, d = np.abs(az) < 0.75, np.abs(az) > 2.4
    pon(f, v["delante"] or v["detras"], (p[:, 0] - cx) / rx * (1 if v["delante"] else 1))
    pon(d, v["detras"], (p[:, 0] - cx) / rx)
    pon(~f & ~d, v["lado"], (p[:, 2] - cz) / rz)
    return sal
