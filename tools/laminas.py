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
    """Lámina ampliada por cuatro (`amplia.py`), con los colores del original."""
    if nombre not in _hojas and nombre.endswith("@"):
        # El brazo derecho de frente, girado hasta dejarlo colgando
        d = MEDIDAS[nombre[:-1]]
        (x, y), (a, b) = d["hombro"], d["puno"]
        M = cv2.getRotationMatrix2D((x * 4, y * 4), -np.degrees(np.arctan2(x - a, b - y)) * -1, 1)
        M[:, 2] += np.array([100 - x, 80 - y]) * 4
        _hojas[nombre] = cv2.warpAffine(hoja(nombre[:-1]), M, (800, 1520), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    if nombre not in _hojas:
        chica = cv2.imread(os.path.join(AQUI, nombre + ".png")).astype(np.float32)
        i = cv2.imread(os.path.join(AQUI, "x4", nombre + ".webp")).astype(np.float32)
        # Al ampliar se va un poco el tono: se corrige lo que cambia despacio
        d = chica - cv2.resize(i, chica.shape[1::-1], interpolation=cv2.INTER_AREA)
        i += cv2.resize(cv2.GaussianBlur(d, (0, 0), 3), i.shape[1::-1], interpolation=cv2.INTER_LINEAR)
        i = np.clip(i[..., ::-1] / 255, 0, 1)
        if nombre in MEDIDAS:
            # La tela sigue por fuera del contorno: así no asoman ni el papel ni la línea
            m = cv2.resize(cv2.erode(dibujado(chica), np.ones((3, 3), np.uint8), iterations=5), i.shape[1::-1], interpolation=cv2.INTER_NEAREST)
            _, lab = cv2.distanceTransformWithLabels(1 - m, cv2.DIST_L2, 5, labelType=cv2.DIST_LABEL_PIXEL)
            y, x = np.nonzero(m)
            de = np.zeros(lab.max() + 1, np.int64)
            de[lab[y, x]] = np.arange(len(y))
            f = m == 0
            q = de[lab[f]]
            i[f] = i[y[q], x[q]]
        _hojas[nombre] = i
    return _hojas[nombre]


def dibujado(h):
    """Dónde hay dibujo y no papel."""
    h = h.astype(int)
    fondo = np.median(h[:, :8].reshape(-1, 3), 0)
    m = ((np.abs(h - fondo).sum(2) > 45) | (h.max(2) - h.min(2) > 18)).astype(np.uint8)
    return cv2.morphologyEx(m, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))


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
            if self.img.rstrip("@") in MEDIDAS:
                return self.dentro  # aquí la tela sigue por fuera del contorno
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


def pieza(ancho, fondo, delante, detras, y0, y1, esc, filas=30, cols=36, n=2.3, relieves=(), modo="fb", px=900, costados=(None, None), domo=None, romo=0):
    """Malla (vértices, normales, uv, caras) y pintura de una pieza.

    ancho, fondo: vistas que dan la forma. delante, detras: vistas que la pintan
    (con modo "lados", por fuera y por dentro). relieves: (vista, x0, y0, x1, y1,
    alto) en píxeles del dibujo, para bolsas y mochilas. costados: vistas de perfil
    para el lado -x y el +x. domo: altura a partir de la cual se redondea. romo: metros
    en los que se cierra por arriba y por abajo, sin tapa a la vista."""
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

    if romo:
        ys += [q for k in (0.03, 0.12, 0.35, 0.65) for q in (y0 + k * romo, y1 - k * romo)]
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
        if romo:
            q = np.clip(np.minimum(y1 - Y, Y - y0) / romo, 0, 1)
            b = b * np.sqrt(np.clip(1 - (1 - q) ** 2, 0.002, 1))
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
# Las cuatro láminas tienen la misma disposición (frente, perfil mirando a la derecha y
# espalda) y unos 965 px de soldado. Filas: (y, borde izquierdo, borde derecho).
#   x: centro de cada vista      alto: coronilla y suela
#   cuello, bajo: dónde empieza y acaba la guerrera
#   bultos: cartucheras, de frente (f) y por detrás (d): vista, x0, y0, x1, y1, alto en metros
#   hombro, puno: de dónde a dónde va el brazo derecho de frente (se endereza en `hoja`)
#   tapa: filas del brazo de perfil que por dentro no se repiten (la bandera)
MEDIDAS = {
    "us": dict(
        x=(304, 764, 1226), alto=(22, 988), cuello=168, bajo=500,
        frente=[(168, 277, 336), (180, 262, 348), (190, 248, 362), (200, 226, 385), (215, 204, 407), (225, 203, 408), (260, 208, 404), (300, 213, 398), (335, 215, 395), (370, 217, 393), (377, 203, 405), (450, 203, 405), (500, 203, 408)],
        espalda=[(165, 1190, 1262), (175, 1180, 1272), (190, 1172, 1281), (200, 1145, 1306), (215, 1120, 1331), (225, 1118, 1333), (260, 1126, 1326), (300, 1132, 1320), (370, 1136, 1314), (378, 1122, 1330), (450, 1122, 1330), (500, 1125, 1327)],
        perfil=[(165, 722, 778), (180, 717, 790), (200, 707, 801), (220, 696, 811), (250, 693, 826), (290, 695, 838), (340, 699, 840), (370, 700, 840), (440, 695, 845), (500, 684, 852)],
        bultos=[("f", 204, 378, 274, 447, .034), ("f", 277, 378, 302, 440, .018), ("f", 305, 378, 330, 440, .018), ("f", 332, 378, 404, 447, .034), ("d", 1122, 379, 1185, 460, .050), ("d", 1267, 379, 1330, 460, .050)],
        hombro=(195, 240), puno=(90, 462),
        brazo=[(55, 95, 125), (70, 90, 135), (100, 86, 145), (140, 83, 150), (170, 80, 152), (200, 76, 150), (230, 70, 146), (260, 67, 140), (290, 67, 130), (310, 68, 123), (328, 68, 118)],
        manga=[(203, 735, 760), (210, 722, 773), (225, 710, 784), (250, 703, 789), (280, 702, 789), (320, 706, 785), (360, 706, 781), (390, 710, 782), (420, 717, 785), (445, 726, 786), (478, 730, 786)],
        mochila=[(224, 1168, 1283), (230, 1160, 1292), (260, 1157, 1293), (300, 1152, 1298), (340, 1152, 1299), (365, 1155, 1296), (376, 1170, 1282)],
        mochila_perfil=[(225, 660, 684), (235, 640, 690), (260, 633, 692), (300, 627, 693), (340, 628, 695), (370, 635, 697), (385, 650, 690)]),
    "uk": dict(
        x=(296, 762, 1234), alto=(17, 995), cuello=156, bajo=510, tapa=(218, 288),
        frente=[(156, 268, 330), (165, 256, 338), (175, 240, 352), (185, 200, 392), (195, 188, 404), (210, 190, 402), (260, 196, 397), (310, 200, 392), (350, 203, 390), (372, 205, 388), (380, 186, 406), (460, 186, 406), (510, 181, 411)],
        espalda=[(152, 1190, 1272), (165, 1175, 1290), (180, 1150, 1318), (192, 1126, 1341), (215, 1128, 1340), (300, 1138, 1330), (360, 1140, 1328), (380, 1125, 1343), (465, 1125, 1343), (510, 1120, 1347)],
        perfil=[(150, 732, 786), (165, 722, 800), (185, 712, 812), (205, 702, 820), (230, 698, 828), (260, 697, 836), (300, 699, 838), (350, 702, 840), (400, 700, 842), (460, 682, 842), (505, 668, 848)],
        bultos=[("f", 204, 284, 272, 369, .036), ("f", 321, 284, 389, 369, .036), ("f", 180, 374, 238, 470, .034), ("f", 356, 374, 412, 470, .034), ("d", 1120, 370, 1172, 470, .034), ("d", 1295, 370, 1348, 470, .034), ("d", 1181, 363, 1286, 427, .040)],
        hombro=(182, 225), puno=(82, 440),
        brazo=[(55, 92, 125), (80, 89, 135), (110, 86, 142), (150, 81, 150), (180, 75, 146), (200, 71, 145), (230, 69, 137), (260, 66, 132), (280, 63, 125), (300, 66, 117), (325, 66, 112)],
        manga=[(198, 745, 775), (205, 730, 785), (225, 717, 796), (260, 713, 799), (300, 716, 795), (340, 714, 794), (400, 723, 792), (425, 733, 794), (450, 737, 794)],
        mochila=[(170, 1160, 1308), (184, 1147, 1320), (200, 1145, 1323), (240, 1145, 1324), (300, 1138, 1331), (340, 1135, 1333), (355, 1142, 1326), (361, 1160, 1305)],
        mochila_perfil=[(163, 660, 690), (175, 642, 704), (190, 640, 705), (210, 643, 703), (220, 648, 700), (232, 632, 700), (260, 617, 697), (300, 615, 697), (335, 620, 697), (350, 632, 696), (358, 645, 695)]),
    "ru": dict(
        x=(310, 757, 1221), alto=(23, 985), cuello=163, bajo=512,
        frente=[(163, 282, 345), (175, 273, 352), (190, 262, 362), (200, 222, 398), (212, 204, 415), (225, 205, 414), (260, 211, 408), (300, 217, 403), (340, 219, 401), (358, 222, 397), (370, 215, 404), (420, 214, 405), (430, 212, 408), (500, 193, 426), (514, 197, 422)],
        espalda=[(158, 1182, 1260), (170, 1177, 1265), (185, 1172, 1270), (200, 1135, 1305), (212, 1117, 1324), (225, 1118, 1322), (300, 1130, 1311), (340, 1132, 1309), (370, 1122, 1320), (420, 1122, 1320), (440, 1116, 1326), (500, 1101, 1339), (514, 1106, 1335)],
        perfil=[(162, 724, 778), (180, 717, 792), (200, 704, 802), (220, 695, 808), (250, 684, 821), (300, 678, 832), (350, 683, 837), (370, 690, 834), (420, 692, 842), (440, 684, 845), (500, 661, 853), (515, 661, 855)],
        bultos=[("f", 209, 365, 271, 423, .034), ("f", 355, 365, 411, 423, .034), ("f", 302, 377, 332, 410, .008)],
        hombro=(197, 235), puno=(95, 455),
        brazo=[(50, 98, 125), (70, 90, 132), (100, 88, 142), (140, 86, 150), (180, 82, 148), (220, 77, 146), (250, 71, 143), (280, 72, 138), (300, 75, 126), (328, 75, 121)],
        manga=[(209, 735, 755), (220, 716, 769), (240, 704, 781), (265, 698, 786), (300, 693, 779), (340, 689, 769), (370, 688, 767), (400, 690, 767), (430, 697, 770), (455, 711, 770), (478, 718, 770)],
        mochila=[(356, 1130, 1311), (365, 1123, 1318), (390, 1120, 1321), (420, 1123, 1318), (437, 1136, 1306)],
        mochila_perfil=[(341, 655, 680), (350, 638, 688), (370, 629, 692), (395, 626, 692), (420, 636, 692), (436, 657, 690)]),
    "de": dict(
        x=(321, 764, 1219), alto=(15, 1005), cuello=157, bajo=510,
        frente=[(157, 293, 350), (170, 283, 362), (185, 262, 378), (200, 222, 420), (212, 219, 423), (250, 225, 418), (300, 231, 411), (330, 233, 410), (352, 238, 406), (365, 223, 417), (425, 223, 421), (440, 219, 424), (512, 204, 438)],
        espalda=[(150, 1180, 1257), (165, 1174, 1261), (190, 1140, 1300), (210, 1117, 1322), (250, 1123, 1316), (300, 1131, 1309), (345, 1133, 1303), (365, 1121, 1319), (428, 1119, 1321), (440, 1117, 1325), (512, 1102, 1338)],
        perfil=[(157, 718, 774), (175, 712, 789), (190, 707, 802), (210, 702, 809), (240, 698, 823), (270, 700, 834), (330, 703, 838), (370, 700, 832), (430, 695, 836), (500, 681, 849), (513, 680, 849)],
        bultos=[("f", 219, 366, 290, 425, .034), ("f", 357, 366, 421, 425, .034), ("f", 307, 372, 337, 404, .008), ("f", 221, 414, 296, 498, .010), ("f", 349, 414, 422, 498, .010), ("d", 1147, 365, 1183, 428, .032), ("d", 1252, 365, 1319, 428, .032), ("d", 1106, 400, 1149, 506, .045)],
        hombro=(212, 232), puno=(137, 475),
        brazo=[(55, 96, 125), (80, 91, 135), (110, 87, 143), (160, 81, 145), (200, 75, 140), (230, 71, 137), (260, 69, 133), (290, 69, 126), (300, 67, 127), (328, 65, 121)],
        manga=[(203, 735, 765), (215, 719, 779), (240, 709, 788), (270, 707, 788), (320, 708, 783), (340, 707, 782), (370, 709, 780), (420, 717, 784), (450, 724, 786), (485, 733, 790)],
        mochila=[(168, 1110, 1322), (178, 1098, 1334), (210, 1093, 1339), (240, 1096, 1336), (252, 1112, 1322)],
        mochila_perfil=[(175, 645, 690), (185, 632, 701), (205, 622, 706), (225, 620, 707), (245, 624, 706), (260, 637, 700), (268, 655, 690)]),
}


def silueta(nac, x0, x1, ys):
    """Bordes de lo dibujado entre dos columnas, fila a fila."""
    m = dibujado(cv2.imread(os.path.join(AQUI, nac + ".png")))
    r = [(y, np.flatnonzero(m[y, x0:x1])) for y in ys]
    return [(y, x0 + int(q[0]), x0 + int(q[-1]) + 1) for y, q in r if len(q)]


def cuerpo(nac):
    """Torso, pierna, brazo y equipo de espalda de un ejército."""
    d = MEDIDAS[nac]
    xf, xs, xb = d["x"]
    e = 1.819 / (d["alto"][1] - d["alto"][0])
    medio = round(0.095 / e)  # de la cadera al centro de cada pierna
    recto = lambda x: ((0, x), (1000, x))
    v = lambda filas, y, s, eje, **k: Vista(nac, filas, y, s, eje, **dict(dict(dentro=4), **k))

    Y = ((d["cuello"], 0.608), (d["bajo"], -0.078))
    def hombros(filas):
        """Hasta los hombros manda el contorno; más abajo, donde ya está el brazo, las medidas."""
        a, b = min(q[1] for q in filas[:7]), max(q[2] for q in filas[:7])
        y = next(q[0] for q in filas if q[1] < a + 8)
        f = np.array(silueta(nac, a - 40, b + 40, range(filas[0][0], y, 2)), float)
        for k in (1, 2):
            q = np.pad(f[:, k], 4, mode="edge")
            f[:, k] = np.convolve(q, np.hanning(11)[1:-1] / np.hanning(11).sum(), "valid")
        return [(k, max(p, a), min(q, b)) for k, p, q in f] + [q for q in filas if q[0] >= y]
    if nac != "de":  # al alemán le asoma la manta por detrás
        d = dict(d, frente=hombros(d["frente"]), espalda=hombros(d["espalda"]))
    # La manta del soviético es una pieza aparte: debajo sigue la guerrera
    detras_ = (lambda x, p: (x, np.where((p > 350) & (p < 442), 350 - (p - 350) * 0.6, p))) if nac == "ru" else None
    tf, tb, ts = v(d["frente"], Y, -1, recto(xf)), v(d["espalda"], Y, 1, recto(xb), arreglo=detras_), v(d["perfil"], Y, 1, recto(xs))
    torso = dict(ancho=tf, fondo=ts, delante=tf, detras=tb, y0=-0.078, y1=0.602, esc=e, filas=26, cols=40, relieves=[({"f": tf, "d": tb}[q[0]], *q[1:]) for q in d["bultos"]])

    # La pierna derecha: de frente está a la izquierda y por detrás, a la derecha
    cadera = d["alto"][1] - 0.932 / e
    Y = ((cadera, 0.0), (cadera + 0.84 / e, -0.84))
    ys = [*range(round(cadera) + 26, 905, 6), 905]
    def pierna_(x0, x1, dentro_, s, alza=0.0, x_cadera=None):
        f = silueta(nac, x0, x1, ys)
        # Donde las dos se tocan, parte por la mitad
        f = [(y, max(a, x0 + 3) if dentro_ > 0 else a, min(b, x1 - 3) if dentro_ < 0 else b) for y, a, b in f]
        # Bajo la chaqueta, más estrecha: si no, asoma por encima al andar
        f = [(y, a + q * (dentro_ <= 0), b - q * (dentro_ >= 0)) for y, a, b in f for q in [max(0, (20 if dentro_ else 32) * (1 - (y - f[0][0]) / (75 if dentro_ else 110)))]]
        pie = (f[-1][1] + f[-1][2]) / 2
        c = x_cadera if x_cadera else (f[0][1] + f[0][2]) / 2
        corte = d["bajo"] + 14 + alza
        return v([(round(cadera) - 12, *f[0][1:])] + f, Y, s, ((cadera, c), (905, pie)), dentro=5.5, arreglo=refleja(corte))
    lf = pierna_(xf - 160, xf, -1, -1, x_cadera=xf - medio)
    lb = pierna_(xb, xb + 165, 1, 1, x_cadera=xb + medio)
    ls = pierna_(640, 880, 0, 1, alza=80, x_cadera=xs)
    pierna = dict(ancho=lf, fondo=ls, delante=lf, detras=lb, costados=(None, ls), y0=-0.862, y1=0.02, esc=e, filas=40, cols=24)

    f = d["brazo"]
    Y = ((f[0][0], 0.088), (f[-1][0], -0.535))
    af = Vista(nac + "@", f, Y, -1, ((94, 118), (328, 94)), dentro=4)
    f = d["manga"]
    Y = ((f[0][0], 0.088), (f[-1][0], -0.535))
    eje = ((f[2][0], (f[2][1] + f[2][2]) / 2), (f[-1][0], (f[-1][1] + f[-1][2]) / 2))
    as_ = v(f, Y, 1, eje)
    a, b = d.get("tapa", (0, 0))
    dentro_ = v(f, Y, 1, eje, arreglo=lambda x, p: (x, np.where((p > a) & (p < b), 2 * b - p, p)))

    class Ancho:
        """La manga cuelga más ceñida que con el brazo abierto de la lámina."""

        def medida(self, y, esc):
            return tuple(q * 0.86 for q in af.medida(y, esc))
    brazo = dict(ancho=Ancho(), fondo=as_, delante=as_, detras=dentro_, modo="lados", y0=-0.535, y1=0.088, domo=0.01, esc=e, filas=30, cols=24)

    Y = ((d["cuello"], 0.608), (d["bajo"], -0.078))
    f, p = d["mochila"], d["mochila_perfil"]
    alto = lambda y: 0.608 - (y - d["cuello"]) * 0.686 / (d["bajo"] - d["cuello"])
    y1, y0 = alto(f[0][0]), alto(f[-1][0])
    mb = v(f, Y, 1, recto(xb))
    ms = v(p, ((p[0][0], y1), (p[-1][0], y0)), 1, recto(xs), dentro=3)
    mochila = dict(ancho=mb, fondo=ms, delante=mb, detras=mb, costados=(ms, ms), y0=y0, y1=y1, esc=e, filas=22, cols=24, n=4.0, romo=0.05 if nac in ("ru", "de") else 0.03)
    return dict(torso=torso, pierna=pierna, brazo=brazo, mochila=mochila)


def abrigo(nac):
    """Abrigo largo (soviético y alemán), hasta la rodilla."""
    tono = lambda *k: lambda c: np.clip(c * np.array(k, np.float32), 0, 1)
    f = lambda filas, dx, dy: [(y - dy, a - dx, b - dx) for y, a, b in filas]
    # Medio cuerpo del dibujo (el otro lo tapa el fusil) y su reflejo
    der = [(85, 466), (95, 471), (105, 480), (115, 498), (125, 508), (150, 510), (175, 500), (200, 493), (215, 504), (240, 511), (262, 511), (285, 511), (300, 516), (320, 521), (350, 531), (380, 541), (400, 546), (430, 554), (452, 557)]
    v1 = Vista("abrigo_de", f([(y, 874 - x, x) for y, x in der], 310, 70), ((15, 0.608), (382, -0.40)), -1, ((15, 127), (382, 127)), dentro=2.5,
               arreglo=lambda x, p: (np.where(x < 127, 254 - x, x), p), tinte=tono(1.46, 1.32, 0.92) if nac == "ru" else None)
    v2 = Vista("abrigo_ru", f([(104, 876, 932), (110, 870, 937), (120, 864, 943), (130, 862, 953), (150, 865, 963), (200, 868, 966), (240, 864, 978), (300, 864, 980), (345, 844, 976), (380, 840, 984), (400, 836, 990), (430, 830, 1000), (455, 828, 1000)], 800, 90), ((14, 0.608), (365, -0.40)), 1, ((14, 110), (365, 113)), dentro=2.5,
               tinte=tono(0.88, 1.0, 1.28) if nac == "de" else tono(1.30, 1.38, 1.25))
    t = cuerpo(nac)["torso"]

    class Fondo:
        def medida(self, y, _):
            a, c = t["fondo"].medida(np.maximum(y, -0.06), t["esc"])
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
    H = cv2.imread(os.path.join(AQUI, "parche_us.png"))[..., ::-1].astype(np.float32) / 255
    uv = np.stack([1 - u, v], -1).reshape(-1, 2)
    return p, n, uv, np.zeros(len(p), int), t.astype(np.uint32), [cv2.resize(H, (150, 124), interpolation=cv2.INTER_AREA)]


def piel():
    return np.array([253, 183, 146], np.float32) / 255
