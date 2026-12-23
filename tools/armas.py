"""Armas sacadas de las láminas: el perfil dibujado, con grosor y por las dos
caras, partido en cuerpo y piezas que se mueven (cargador, corredera…).

Las que no están en ninguna lámina se dibujan aquí con la madera y el acero de
las que sí. Escribe assets/figuras/armas.bin y assets/texturas/armas.jpg.
"""
import os
import struct
import cv2
import numpy as np
from scipy.spatial import Delaunay

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
AQUI = os.path.join(RAIZ, "tools", "laminas", "armas")
K = 3  # ampliación de los recortes
LADO = 4096
TINTA = (26, 21, 24)

# Medidas en píxeles de la lámina original (x0, y0: esquina del recorte).
#   largo: metros de punta a punta (x de culata y boca) · mano: empuñadura, a
#   la altura `zm` del arma · linea: fila de la línea de mira · apoyo: mano
#   izquierda · boca · alza y mira (x) · ventana: por donde salen los casquillos
#   cerrojo: su manivela o palanca · cargador, corredera, abate: piezas móviles
#   quita: correas y fondos · borra: lo que se tapa con lo de alrededor
FUSIL, PISTOLETE, PISTOLA, TUBO = -0.10, -0.045, -0.045, -0.055
A = {
    "M1 Garand": dict(f="garand", o=(18, 684), largo=(1.10, 20, 622), zm=FUSIL, mano=(168, 737), linea=694, apoyo=(330, 716), boca=(622, 711), alza=190, mira=602, ventana=(240, 706), cerrojo=(262, 709)),
    "M1 Carbine": dict(f="carbine", o=(38, 636), largo=(0.904, 42, 603), zm=FUSIL, mano=(170, 683), linea=642, apoyo=(395, 666), boca=(602, 658), alza=246, mira=588, ventana=(285, 655), cerrojo=(318, 660), cargador=[(277, 690), (319, 690), (321, 756), (277, 756)]),
    "Thompson": dict(f="thompson", o=(38, 756), largo=(0.813, 42, 566), zm=PISTOLETE, mano=(238, 834), linea=758, apoyo=(430, 838), boca=(565, 775), alza=218, mira=552, ventana=(345, 771), cerrojo=(375, 772), cargador=[(325, 787), (357, 787), (359, 880), (325, 880)], vertical=True, quita=[[(38, 872.5), (570, 872.5), (570, 877), (38, 877)], [(38, 756), (570, 756), (570, 757.5), (38, 757.5)]]),
    "BAR": dict(f="bar", o=(584, 800), largo=(1.19, 585, 1024), zm=FUSIL, mano=(708, 840), linea=807, apoyo=(845, 835), boca=(1022, 817), alza=715, mira=955, ventana=(772, 816), cerrojo=(745, 828), cargador=[(756, 846), (799, 844), (801, 884), (762, 890)], quita=[[(584, 890.5), (990, 890.5), (990, 894), (584, 894)], [(584, 800), (1030, 800), (1030, 805), (584, 805)]]),
    "Colt M1911": dict(f="colt", o=(768, 640), largo=(0.216, 928, 777), espejo=True, zm=PISTOLA, mano=(893, 712), linea=647, boca=(777, 660), alza=900, mira=787, ventana=(850, 655), corredera=[(770, 640), (909, 640), (906, 673), (808, 673), (800, 672), (770, 672)], quita=[[(768, 753), (934, 753), (934, 756), (768, 756)], [(768, 640), (934, 640), (934, 645), (768, 645)]]),
    "Bazooka M1": dict(f="bazooka", o=(606, 910), largo=(1.37, 612, 1096), zm=TUBO, mano=(834, 985), eje=945, apoyo=(938, 988), boca=(1096, 940), vertical=True, quita=[[(655, 963), (708, 963), (710, 973), (728, 973), (730, 963), (797, 963), (797, 975), (745, 1014), (700, 1014)]]),
    "Lee-Enfield": dict(f="enfield", o=(524, 170), largo=(1.13, 531, 900), zm=FUSIL, mano=(612, 198), linea=176, apoyo=(745, 194), boca=(899, 188), alza=652, mira=886, ventana=(668, 185), cerrojo=(630, 189), cargador=[(652, 204.5), (682, 202.5), (674, 219), (652, 222)], borra=[[(623, 189), (637, 189), (638, 203), (624, 203)]]),
    "Sten": dict(f="sten", o=(536, 360), largo=(0.76, 541, 871), zm=PISTOLETE, mano=(668, 414), linea=368, apoyo=(800, 379), boca=(870, 379), alza=664, mira=812, ventana=(776, 374), cerrojo=(735, 376), lado=(775, 379), quita=[[(536, 358), (640, 358), (640, 368), (536, 368)], [(845, 358), (876, 358), (876, 372), (850, 372)]], borra=[[(761, 377), (788, 377), (788, 390), (761, 390)]], tapa=[[(758, 388.5), (790, 388.5), (790, 405), (758, 405)]]),
    "Bren": dict(f="bren", o=(550, 546), largo=(1.156, 553, 902), zm=PISTOLETE, mano=(650, 641), linea=588, apoyo=(748, 616), boca=(900, 602), alza=632, mira=876, ventana=(706, 624), cerrojo=(725, 612), cargador=[(672, 600.5), (712, 600.5), (735, 572), (706, 544), (672, 566)], arriba=True, quita=[[(550, 546), (672, 546), (672, 586), (640, 594), (550, 594)], [(772, 546), (806, 546), (806, 564), (772, 564)]], asa=[(722, 578), (770, 580), (778, 604.5), (764, 604.5), (758, 598), (722, 596)]),
    "Webley": dict(f="webley", o=(716, 688), largo=(0.286, 720, 890), zm=PISTOLA, mano=(738, 772), linea=692, boca=(888, 706), alza=762, mira=882, abate=[(768, 688), (896, 688), (896, 716), (826, 722), (812, 742), (800, 740), (786, 737), (774, 735), (768, 712)], bisagra=(806, 733), tambor=(787, 720)),
    "PIAT": dict(f="piat", o=(582, 938), largo=(0.99, 588, 870), zm=TUBO, mano=(728, 1000), eje=975, apoyo=(780, 982), boca=(868, 972)),
    "Mosin-Nagant": dict(f="mosin", o=(20, 778), largo=(1.23, 28, 772), zm=FUSIL, mano=(172, 826), linea=782, apoyo=(440, 808), boca=(772, 801), alza=410, mira=754, ventana=(310, 792), cerrojo=(273, 793), borra=[[(262, 785), (285, 785), (285, 818), (262, 818)]], quita=[[(158, 846), (180, 851), (205, 861), (260, 859), (330, 845), (400, 830), (455, 819), (474, 815), (494, 813), (494, 834), (420, 852), (330, 877), (200, 884), (160, 868)], [(460, 830), (640, 830), (640, 870), (460, 870)], [(300, 884), (560, 884), (560, 892), (300, 892)], [(764, 815), (788, 815), (788, 892), (764, 892)]]),
    "PPSh-41": dict(f="ppsh", o=(45, 615), largo=(0.843, 50, 622), zm=FUSIL, mano=(222, 690), linea=627, apoyo=(470, 650), boca=(618, 648), alza=322, mira=580, ventana=(345, 640), cerrojo=(375, 653), tambor=(398, 716), quita=[[(352, 664), (440, 664), (440, 776), (352, 776)], [(455, 700), (600, 700), (600, 765), (455, 765)]]),
    "SVT-40": dict(f="svt", o=(12, 722), largo=(1.226, 20, 604), zm=FUSIL, mano=(138, 766), linea=732, apoyo=(420, 757), boca=(602, 752), alza=325, mira=575, ventana=(275, 750), cerrojo=(290, 756), cargador=[(233, 779), (292, 776), (295, 815), (240, 829)], quita=[[(455, 772), (614, 772), (614, 840), (455, 840)]]),
    "DP-28": dict(rellena=[(292, 913), (446, 912), (446, 929), (400, 931), (345, 937), (292, 936)], f="dp", o=(36, 878), largo=(1.27, 45, 716), zm=FUSIL, mano=(205, 941), linea=890, apoyo=(500, 913), boca=(712, 908), alza=265, mira=563, ventana=(345, 936), cerrojo=(330, 930), plato=(368, 912), quita=[[(294, 878), (442, 878), (442, 921), (400, 930), (336, 930), (294, 918)], [(430, 1001), (610, 1001), (610, 1018), (430, 1018)], [(575, 935), (724, 935), (724, 1018), (575, 1018)]]),
    "Nagant M1895": dict(f="nagant", o=(20, 888), largo=(0.235, 25, 176), zm=PISTOLA, mano=(50, 955), linea=892, boca=(174, 905), alza=72, mira=160, tambor=(100, 916), quita=[[(118, 932), (180, 932), (180, 1008), (124, 1008), (124, 945)]]),
    "Tokarev TT-33": dict(f="tokarev", o=(988, 618), largo=(0.195, 994, 1214), zm=PISTOLA, mano=(1040, 712), linea=626, boca=(1212, 640), alza=1030, mira=1200, ventana=(1110, 640), corredera=[(990, 618), (1222, 618), (1222, 651), (1172, 652), (1172, 661), (990, 662)], quita=[[(988, 618), (1230, 618), (1230, 624), (988, 624)], [(988, 773), (1230, 773), (1230, 778), (988, 778)], [(1114, 700), (1230, 700), (1230, 778), (1114, 778)]]),
    "Kar98k": dict(f="kar98k", o=(10, 880), largo=(1.11, 14, 656), zm=FUSIL, mano=(162, 937), linea=896, apoyo=(380, 915), boca=(654, 913), alza=345, mira=640, ventana=(268, 904), cerrojo=(216, 906), quita=[[(208, 880), (238, 880), (240, 897.5), (208, 897.5)], [(60, 986), (84, 985), (110, 1001), (180, 1005), (260, 995), (340, 979), (415, 957), (452, 936), (462, 933), (482, 932), (482, 955), (430, 994), (330, 1008), (200, 1024), (90, 1018), (60, 1002)], [(482, 985), (690, 985), (690, 1024), (482, 1024)]], borra=[[(206, 899), (223, 899), (223, 919), (206, 919)]]),
    "M1903 Springfield": dict(f="m1903", o=(858, 972), largo=(1.097, 861, 1239), zm=FUSIL, mano=(957, 1024), linea=978, apoyo=(1085, 1001), boca=(1237, 992), alza=1030, mira=1229, ventana=(1012, 988), cerrojo=(990, 995), borra=[[(983, 998), (998, 998), (999, 1019), (983, 1019)]], quita=[[(914, 1062), (926, 1058), (940, 1061), (960, 1066), (1010, 1069), (1060, 1057), (1095, 1034), (1112, 1011.5), (1134, 1009), (1134, 1024), (1110, 1048), (1060, 1080), (980, 1086), (915, 1074)]]),
    "MP40": dict(f="mp40", o=(18, 812), largo=(0.833, 22, 707), zm=PISTOLETE, mano=(238, 922), linea=821, apoyo=(400, 868), boca=(705, 847), alza=258, mira=687, ventana=(465, 842), cerrojo=(330, 845), cargador=[(438, 902), (486, 902), (500, 1012), (446, 1012)], quita=[[(700, 900), (716, 900), (716, 1012), (700, 1012)]]),
}


# ---------------------------------------------------------------- Dibujo
def nitida(i, k=K):
    i = cv2.fastNlMeansDenoisingColored(i, None, 3, 5, 5, 15)
    i = cv2.resize(i, None, fx=k, fy=k, interpolation=cv2.INTER_CUBIC)
    g = cv2.GaussianBlur(cv2.cvtColor(i, cv2.COLOR_BGR2GRAY), (0, 0), k * 0.45).astype(np.float32)
    m = np.clip(cv2.GaussianBlur(cv2.Laplacian(g, cv2.CV_32F, ksize=5), (0, 0), 1.0)[..., None] / 140, -1, 1)
    n = np.ones((3, 3), np.uint8)
    return np.clip(i + np.maximum(m, 0) * (cv2.erode(i, n).astype(np.float32) - i) - np.minimum(m, 0) * (cv2.dilate(i, n).astype(np.float32) - i), 0, 255).astype(np.uint8)


def silueta(i):
    """Lo que no es papel: ni unido al borde ni en huecos cerrados."""
    luz = i.sum(-1)
    fondo = np.median(i[luz > np.median(luz)], 0)  # el papel es lo más claro
    dif = np.abs(cv2.GaussianBlur(i, (0, 0), 1.0).astype(np.float32) - fondo).max(-1)
    papel = (dif < 34).astype(np.uint8)
    n, et, st, _ = cv2.connectedComponentsWithStats(papel, connectivity=4)
    fuera = np.zeros(n, bool)
    for k in range(1, n):
        x, y, w, h, a = st[k]
        toca = x == 0 or y == 0 or x + w == i.shape[1] or y + h == i.shape[0]
        media = np.abs(np.median(i[et == k], 0) - fondo).max()
        fuera[k] = toca or (a > 12 * K * K and media < 14) or (a > 0.03 * papel.size and media < 32)
    return (~fuera[et]).astype(np.uint8)


def poligono(forma, q, o, k=K):
    m = np.zeros(forma[:2], np.uint8)
    cv2.fillPoly(m, [np.round((np.array(q, float) - o + 0.5) * k).astype(np.int32)], 1)
    return m


def mayor(m, minimo=0.02):
    n, et, st, _ = cv2.connectedComponentsWithStats(m, connectivity=8)
    if n < 2:
        return m
    a = st[1:, 4]
    return np.isin(et, 1 + np.where(a >= max(a.max() * minimo, 1))[0]).astype(np.uint8) if minimo < 1 else (et == 1 + a.argmax()).astype(np.uint8)


# ---------------------------------------------------------------- Malla
def grosor(m, img, esc, tope=None):
    """Medio grosor (m) y bisel (m) en cada punto: los tubos salen redondos; las
    maderas, anchas, y los cajones, planos."""
    d = cv2.distanceTransform(m, cv2.DIST_L2, 5) * esc
    R = np.zeros_like(d)
    for t in np.arange(1, int(0.034 / esc) + 2):
        c = cv2.distanceTransform((d < t * esc).astype(np.uint8), cv2.DIST_L2, 5)
        R[(c < t) & (m > 0)] = t * esc
    hsv = cv2.cvtColor(cv2.GaussianBlur(img, (0, 0), 3), cv2.COLOR_BGR2HSV)
    madera = ((hsv[..., 0] < 22) & (hsv[..., 1] > 95)).astype(np.uint8)
    madera = cv2.medianBlur(madera, 15)
    cap = np.where(madera > 0, 0.0215, 0.0165) if tope is None else np.full(d.shape, tope)
    half = np.minimum(R, cap)
    half = cv2.GaussianBlur(half, (0, 0), 2) / np.maximum(cv2.GaussianBlur(m.astype(np.float32), (0, 0), 2), 0.3)
    bis = np.where(R <= 0.0135, half, np.where(madera > 0, 0.010, 0.0045))
    if tope is not None:
        bis = np.minimum(half, 0.004)
    return half, np.minimum(bis, half), d


def cruz(a, b):
    return a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]


def malla(m, img, esc, tope=None, hd=1.0, lejos=False):
    """Vértices (x, y en píxeles; grosor), normales, puntos de textura y caras."""
    half, bis, d = grosor(m, img, esc, tope)
    b = np.maximum(bis, 1e-5)
    t = np.clip(d / b, 0, 1)
    alto = half - bis + bis * np.sqrt(np.clip(1 - (1 - t) ** 2, 0, 1))
    s = cv2.GaussianBlur(d, (0, 0), 1.5)
    gx, gy = cv2.Sobel(s, cv2.CV_32F, 1, 0, ksize=5), cv2.Sobel(s, cv2.CV_32F, 0, 1, ksize=5)
    g = np.maximum(np.hypot(gx, gy), 1e-9)
    fx, fy = -gx / g, -gy / g

    pts, clase, aros = [], [], []

    def anade(c, k, paso):
        c = c[:, 0, :].astype(float)
        a = cv2.approxPolyDP(c.astype(np.float32)[:, None], (4.0 if lejos else 1.0) * hd, True)[:, 0]
        r = []
        for i in range(len(a)):
            p, q = a[i], a[(i + 1) % len(a)]
            n = max(1, int(np.hypot(*(q - p)) / paso))
            r += [p + (q - p) * j / n for j in range(n)]
        i0 = len(pts)
        pts.extend(r)
        clase.extend([k] * len(r))
        return np.arange(i0, i0 + len(r))

    for c in cv2.findContours(m, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)[0]:
        if len(c) > 12:
            aros.append(anade(c, 0, 70 * hd if not lejos else 260 * hd))
    for nivel, paso in ((0.30, 70 * hd), (0.95, 90 * hd)) if not lejos else ((0.95, 260 * hd),):
        u = ((t >= nivel) & (m > 0)).astype(np.uint8)
        for c in cv2.findContours(u, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)[0]:
            if len(c) > 10:
                anade(c, 1, paso)
    P = np.array(pts)
    _, u = np.unique(np.round(P).astype(int), axis=0, return_index=True)
    viva = np.zeros(len(P), bool)
    viva[u] = True
    viva[np.array(clase) == 0] = True
    ren = np.cumsum(viva) - 1
    P, clase = P[viva], np.array(clase)[viva]
    aros = [ren[a] for a in aros]
    T = Delaunay(P + np.random.default_rng(1).normal(0, 1e-3, P.shape)).simplices
    cen = P[T].mean(1)
    med = (P[T] + P[np.roll(T, -1, 1)]) / 2
    holgada = cv2.dilate(m, np.ones((11, 11), np.uint8))
    en = lambda q, m=m: m[np.clip(np.round(q[..., 1]).astype(int), 0, m.shape[0] - 1), np.clip(np.round(q[..., 0]).astype(int), 0, m.shape[1] - 1)] > 0
    area = cruz(P[T[:, 1]] - P[T[:, 0]], P[T[:, 2]] - P[T[:, 0]])
    T = T[en(cen) & en(med, holgada).all(1) & (np.abs(area) > 0.2)]
    area = cruz(P[T[:, 1]] - P[T[:, 0]], P[T[:, 2]] - P[T[:, 0]])
    T[area < 0] = T[area < 0][:, ::-1]
    X, Y = np.clip(np.round(P).astype(int), 0, [m.shape[1] - 1, m.shape[0] - 1]).T
    h, tt = alto[Y, X], np.where(clase == 0, 0.0, t[Y, X])
    h = np.where(clase == 0, half[Y, X] - bis[Y, X], h)
    lado = np.sqrt(np.clip(1 - (1 - tt) ** 2, 0, 1))
    N = np.stack([fx[Y, X] * (1 - tt), fy[Y, X] * (1 - tt), np.maximum(lado, 0.12)], -1)
    # Los cantos toman el color de dentro, no la línea de tinta
    dentro = np.minimum(4.0 * K * hd, 0.55 * half[Y, X] / esc) * (clase == 0)
    UV = P - np.stack([fx[Y, X], fy[Y, X]], -1) * dentro[:, None]
    n = len(P)
    V = [np.column_stack([P, h]), np.column_stack([P, -h])]
    N = [N, N * [1, 1, -1]]
    F = [T, T[:, ::-1] + n]
    UV = [UV, UV]
    # Los cantos llevan sus propios puntos: su color sale de las bandas que hay
    # bajo el dibujo (arriba y abajo), para que la tinta no se estire a lo ancho
    base = 2 * n
    for a in aros:
        c = len(a)
        nn = np.column_stack([fx[Y[a], X[a]], fy[Y[a], X[a]], 0 * h[a]])
        fila = m.shape[0] + np.where(fy[Y[a], X[a]] < 0.3, 0, BANDA) + BANDA / 2
        for signo in (1, -1):
            V.append(np.column_stack([P[a], signo * h[a]]))
            N.append(nn)
            UV.append(np.column_stack([P[a][:, 0], fila + signo * BANDA * 0.3]))
        i = base + np.arange(c)
        j = np.roll(i, -1)
        sirve = (h[a] + np.roll(h[a], -1)) > 0.0006
        i, j = i[sirve], j[sirve]
        F += [np.stack([i, j, j + c], -1), np.stack([i, j + c, i + c], -1)]
        base += 2 * c
    V, N, UV, F = (np.concatenate(q) for q in (V, N, UV, F))
    return V, N / np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-6), UV, F


BANDA = 16


def con_cantos(img, m, esc):
    """El dibujo con dos bandas debajo: el color del borde de arriba y el del de
    abajo en cada columna, sin tinta ni brillos. El bisel de esos bordes toma
    también ese color: al apuntar se ve de canto y los brillos parecían cebra."""
    h, w = m.shape
    img = img.copy()
    ancho = max(int(0.0090 / esc), 4)
    f = cv2.medianBlur(img, 9)
    bandas = []
    for arriba in (True, False):
        mm = m if arriba else m[::-1]
        ff = f if arriba else f[::-1]
        y0 = np.where(mm.any(0), mm.argmax(0), 0)
        col = []
        for k in range(8, 30, 3):
            y = np.clip(y0 + k, 0, h - 1)
            c = ff[y, np.arange(w)].astype(np.float32)
            c[mm[y, np.arange(w)] == 0] = np.nan
            col.append(c)
        with np.errstate(all="ignore"):
            import warnings
            warnings.simplefilter("ignore")
            c = np.nanmedian(np.array(col), 0)
        c = np.where(np.isfinite(c), c, 60).astype(np.uint8)
        c = cv2.medianBlur(np.tile(c[None], (161, 1, 1)), 161)[80:81]
        c = cv2.GaussianBlur(c, (0, 0), 6)
        vista = img if arriba else img[::-1]
        x = np.where(m.any(0))[0]
        for k in range(-2, ancho):
            y = np.clip(y0[x] + k, 0, h - 1)
            a = min(1.0, 2.0 * (1 - k / ancho))
            vista[y, x] = (vista[y, x] * (1 - a) + c[0, x] * a).astype(np.uint8)
        b = np.tile(c, (BANDA, 1, 1)).astype(np.float32)
        # Un punto de luz en el lomo
        b[BANDA // 2 - 2:BANDA // 2 + 1] *= 1.12
        bandas.append(np.clip(b * (1.05 if arriba else 0.85), 0, 255).astype(np.uint8))
    return np.concatenate([img] + bandas)


# ---------------------------------------------------------------- Armas de las láminas
PIEZAS = ("cuerpo", "cargador", "corredera", "abate", "asa")
TOPES = {"cargador": 0.0115, "corredera": 0.0125, "abate": 0.0110, "asa": 0.0115}


def de_lamina(nombre, a):
    i = cv2.imread(os.path.join(AQUI, a["f"] + ".png"))
    o = np.array(a["o"], float)
    I = nitida(i)
    m = silueta(I)
    for q in a.get("quita", []):
        m &= 1 - poligono(I.shape, q, o)
    for q in a.get("tapa", []):
        m &= 1 - poligono(I.shape, q, o)
    for q in a.get("borra", []):
        z = poligono(I.shape, q, o) & m
        I = cv2.inpaint(I, cv2.dilate(z, np.ones((3, 3), np.uint8)), 5, cv2.INPAINT_TELEA)
    if "rellena" in a:
        z = poligono(I.shape, a["rellena"], o)
        I[z > 0] = (62, 58, 58)
        m |= z
    m = mayor(cv2.morphologyEx(m, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (3, 3))), 1.0)
    m = cv2.erode(m, np.ones((3, 3), np.uint8))
    fin = np.where(m.any(1))[0].max() + 8  # sin el papel de debajo
    m, I = m[:fin], I[:fin]
    partes, resto = {}, m.copy()
    for p in PIEZAS[1:]:
        if p in a:
            z = poligono(I.shape, a[p], o) & m
            partes[p] = mayor(z, 1.0)
            resto &= 1 - partes[p]
    partes["cuerpo"] = mayor(resto, 0.004)
    esc = a["largo"][0] / abs(a["largo"][2] - a["largo"][1])
    s = -1 if a.get("espejo") else 1
    linea = a.get("linea", a.get("eje", 0) - 0.05 / esc)
    local = lambda x, y: ((x - a["mano"][0]) * esc * s + a["zm"], (linea - y) * esc)
    pistola = a["zm"] == PISTOLA and nombre in ("Colt M1911", "Webley", "Nagant M1895", "Tokarev TT-33")
    sal = {}
    for p, z in partes.items():
        if z.sum() < 60:
            raise SystemExit(f"{nombre}: la pieza {p} ha salido vacía")
        tope = TOPES.get(p) if p != "cuerpo" else (0.0135 if pistola else None)
        if p == "cuerpo" and a["zm"] == TUBO:
            tope = None
        for lejos in (False, True):
            V, N, UV, F = malla(z, I, esc / K, tope, lejos=lejos)
            zz, yy = local(V[:, 0] / K - 0.5 + o[0], V[:, 1] / K - 0.5 + o[1])
            sal[p, lejos] = (np.stack([V[:, 2], yy, zz], -1), np.stack([N[:, 2], -N[:, 1], N[:, 0] * s], -1), UV, F)
    datos = {}
    for c in ("mano", "apoyo", "boca", "ventana", "cerrojo", "bisagra", "tambor", "plato", "lado"):
        if c in a:
            datos[c] = local(*a[c])
    datos["alza"], datos["mira"] = (local(a[c], 0)[0] if c in a else 0.0 for c in ("alza", "mira"))
    datos["vertical"] = a.get("vertical", False)
    return con_cantos(I, m, esc / K), sal, datos


# ---------------------------------------------------------------- Armas dibujadas aquí
def material(color, h, w, veta=0.0, semilla=0):
    """Color plano con manchas de pincel; con `veta`, madera."""
    g = np.random.default_rng(semilla)
    def ruido(fx, fy):
        z = g.random((int(h / fy) + 2, int(w / fx) + 2)).astype(np.float32)
        return cv2.resize(z, (w, h), interpolation=cv2.INTER_CUBIC)
    k = 1 + 0.05 * np.sign(ruido(60, 34) - 0.62)
    if veta:
        onda = np.arange(h, dtype=np.float32)[:, None] / 9 + 5 * ruido(260, 50) + 1.2 * ruido(90, 12)
        f = onda % 1
        k *= 1 - veta * (f < 0.16) + 0.5 * veta * ((f > 0.45) & (f < 0.62))
    return np.clip(np.array(color, np.float32) * k[..., None], 0, 255).astype(np.uint8)


class Lienzo:
    """Perfil a 1,5 píxeles por milímetro; x desde la culata, y desde la mira."""
    ALTO = 60

    def __init__(self, largo, E=1.5):
        self.E = E
        self.w, self.h = int((largo + 40) * self.E), int(400 * self.E)
        self.img = np.full((self.h, self.w, 3), 230, np.uint8)
        self.m = np.zeros((self.h, self.w), np.uint8)
        self.piezas = {}
        colores = dict(acero=(82, 78, 76), negra=(60, 56, 56), chapa=(102, 98, 94), arena=(92, 138, 158), verde=(66, 104, 108))
        self.mat = {k: material(c, self.h, self.w, semilla=i) for i, (k, c) in enumerate(colores.items())}
        self.mat |= {"madera": material((46, 88, 148), self.h, self.w, 0.20, 7), "nogal": material((38, 60, 94), self.h, self.w, 0.22, 8)}

    def px(self, q):
        return np.round((np.array(q, float) + [20, self.ALTO]) * self.E * 16).astype(np.int32)

    def forma(self, q, mat, redondo=3, pieza="cuerpo", luz=1.0):
        z = np.zeros((self.h, self.w), np.uint8)
        cv2.fillPoly(z, [self.px(q)], 255, cv2.LINE_AA, 4)
        r = redondo * self.E
        if r:
            z = cv2.GaussianBlur(z, (0, 0), r)
        z = (z > 127).astype(np.uint8)
        # Volumen: luz arriba, sombra abajo, con corte limpio como en las láminas
        ys = np.arange(self.h)[:, None]
        arr = np.where(z.any(0), z.argmax(0), 0)
        aba = np.where(z.any(0), self.h - z[::-1].argmax(0), 1)
        t = np.clip((ys - arr) / np.maximum(aba - arr, 1), 0, 1)
        k = np.where(t < 0.16, 1.30, np.where(t > 0.70, 0.72, 1.0)) * luz
        k = cv2.GaussianBlur(k.astype(np.float32), (0, 0), 0.9)[..., None]
        c = np.clip(self.mat[mat] * k, 0, 255).astype(np.uint8)
        self.img = np.where(z[..., None] > 0, c, self.img)
        cs = cv2.findContours(z, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)[0]
        cv2.drawContours(self.img, cs, -1, TINTA, 4, cv2.LINE_AA)
        if pieza == "cuerpo":
            self.m |= z
        else:
            self.piezas[pieza] = self.piezas.get(pieza, 0 * z) | z

    def caja(self, x0, y0, x1, y1, mat, **k):
        self.forma([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], mat, **k)

    def barra(self, q, ancho, mat="acero"):
        """Varilla o guardamonte."""
        p = self.px(q)
        z = np.zeros_like(self.m)
        cv2.polylines(z, [p], False, 1, int(ancho * self.E), cv2.LINE_8, 4)
        self.img[z > 0] = TINTA
        y = np.zeros_like(self.m)
        cv2.polylines(y, [p], False, 1, max(1, int(ancho * self.E) - 5), cv2.LINE_8, 4)
        self.img[y > 0] = self.mat[mat][y > 0]
        self.m |= z

    def raya(self, *q, g=2, c=TINTA):
        cv2.polylines(self.img, [self.px(q)], False, c, g, cv2.LINE_AA, 4)

    def agujero(self, x, y, rx, ry):
        c = self.px((x, y))
        cv2.ellipse(self.img, tuple(int(v) for v in c), (int(rx * self.E * 16), int(ry * self.E * 16)), 0, 0, 360, (18, 16, 18), -1, cv2.LINE_AA, 4)

    def tornillo(self, x, y, r=3):
        self.agujero(x, y, r, r)
        c = self.px((x, y))
        cv2.circle(self.img, tuple(int(v) for v in c), int(r * 0.55 * self.E * 16), (120, 116, 112), -1, cv2.LINE_AA, 4)


def guardamonte(L, x, y, w=52, h=34):
    L.barra([(x - w / 2, y), (x - w / 2 + 6, y + h - 6), (x - w / 2 + 14, y + h), (x + w / 2 - 12, y + h), (x + w / 2 - 3, y + h - 8), (x + w / 2, y)], 5)
    L.barra([(x - 2, y), (x - 5, y + 12), (x + 1, y + 23)], 5)


def dibujadas():
    """Nombre -> (lienzo, datos). Las medidas son milímetros de las de verdad."""
    s = {}
    # --- StG 44
    L = Lienzo(940)
    guardamonte(L, 330, 108)
    L.caja(700, 48, 940, 65, "acero", redondo=1)
    L.caja(560, 22, 800, 37, "acero", redondo=1)
    L.forma([(0, 62), (0, 190), (30, 196), (225, 122), (240, 50), (120, 46)], "madera", redondo=4)
    L.caja(0, 60, 9, 194, "acero", redondo=2)
    L.forma([(486, 96), (532, 96), (536, 170), (566, 262), (518, 280), (492, 205)], "negra", redondo=2, pieza="cargador")
    for x in (500, 514):
        L.raya((x, 110), (x + 3, 190), (x + 24, 258))
    L.forma([(255, 100), (302, 100), (292, 150), (284, 205), (236, 200), (250, 150)], "nogal", redondo=4)
    for k in range(6):
        L.raya((258 - k * 2, 122 + k * 12), (290 - k * 1, 124 + k * 12), g=1)
    L.forma([(222, 28), (565, 26), (565, 98), (545, 112), (470, 112), (462, 102), (225, 108)], "chapa", redondo=3)
    L.raya((240, 66), (460, 66)); L.raya((240, 72), (400, 72), g=1)
    L.caja(452, 40, 528, 60, "negra", redondo=2)
    L.forma([(560, 40), (762, 42), (762, 86), (560, 96)], "acero", redondo=4)
    for k in range(4):
        L.agujero(600 + k * 42, 78, 9, 4)
    L.forma([(812, 48), (816, 6), (828, 6), (836, 48)], "acero", redondo=1)
    L.caja(792, 18, 842, 72, "acero", redondo=2); L.caja(920, 44, 940, 69, "acero", redondo=2)
    L.forma([(392, 28), (404, 10), (450, 8), (462, 28)], "acero", redondo=2)
    for q in ((250, 50), (300, 90), (440, 90)):
        L.tornillo(*q)
    s["StG 44"] = (L, dict(zm=PISTOLETE, mano=(268, 152), apoyo=(655, 70), boca=(940, 56), alza=430, mira=822, ventana=(490, 50), cerrojo=(430, 56)))
    # --- Gewehr 43
    L = Lienzo(1117)
    guardamonte(L, 378, 88)
    L.caja(860, 34, 1117, 50, "acero", redondo=1)
    L.forma([(428, 80), (522, 80), (518, 150), (446, 158)], "acero", redondo=2, pieza="cargador")
    L.raya((460, 92), (464, 148)); L.raya((490, 92), (492, 146))
    L.forma([(0, 62), (0, 186), (24, 190), (240, 140), (296, 146), (330, 100), (430, 90), (700, 82), (880, 72), (880, 40), (560, 34), (330, 46), (280, 62), (235, 56)], "madera", redondo=5)
    L.caja(0, 60, 9, 188, "acero", redondo=2)
    L.forma([(318, 20), (560, 20), (566, 52), (330, 58), (312, 40)], "chapa", redondo=3)
    L.caja(416, 26, 520, 42, "negra", redondo=2)
    L.raya((330, 48), (558, 44))
    L.forma([(566, 26), (866, 32), (866, 46), (566, 46)], "nogal", redondo=3)
    for x in (640, 868):
        L.caja(x, 28, x + 16, 82, "acero", redondo=2)
    L.forma([(1052, 40), (1058, 4), (1068, 4), (1076, 40)], "acero", redondo=1)
    L.caja(1040, 26, 1084, 56, "acero", redondo=2)
    L.forma([(570, 28), (580, 8), (640, 12), (646, 28)], "acero", redondo=2)
    s["Gewehr 43"] = (L, dict(zm=FUSIL, mano=(268, 98), apoyo=(690, 60), boca=(1117, 42), alza=596, mira=1063, ventana=(470, 34), cerrojo=(440, 36)))
    # --- FG 42
    L = Lienzo(975)
    guardamonte(L, 372, 98)
    L.caja(700, 40, 960, 55, "acero", redondo=1)
    L.barra([(640, 84), (800, 72), (868, 80)], 9)
    L.forma([(0, 34), (0, 150), (30, 156), (190, 112), (232, 96), (232, 32)], "madera", redondo=5)
    L.caja(0, 32, 9, 153, "acero", redondo=2)
    L.forma([(300, 92), (342, 92), (318, 196), (268, 188)], "nogal", redondo=4)
    L.forma([(222, 24), (560, 22), (560, 96), (300, 98), (222, 88)], "chapa", redondo=3)
    L.raya((236, 58), (548, 56))
    L.caja(440, 36, 520, 54, "negra", redondo=2)
    L.forma([(556, 30), (716, 34), (716, 78), (556, 86)], "madera", redondo=4)
    for k in range(5):
        L.raya((580 + k * 26, 38), (580 + k * 26, 78))
    L.caja(925, 34, 975, 62, "acero", redondo=2)
    for k in range(4):
        L.agujero(936 + k * 9, 48, 2.5, 5)
    L.forma([(862, 42), (867, 4), (877, 4), (884, 42)], "acero", redondo=1); L.caja(850, 30, 892, 62, "acero", redondo=2)
    L.forma([(420, 24), (426, 6), (446, 6), (452, 24)], "acero", redondo=1)
    s["FG 42"] = (L, dict(zm=PISTOLETE, mano=(306, 142), apoyo=(640, 58), boca=(975, 48), alza=436, mira=872, ventana=(480, 45), cerrojo=(455, 60), lado=(478, 62)))
    # --- M3
    L = Lienzo(745)
    guardamonte(L, 350, 92, 56, 38)
    L.barra([(262, 62), (60, 62), (12, 66), (8, 160), (60, 150), (262, 90)], 8)
    L.caja(560, 48, 745, 62, "acero", redondo=1)
    L.caja(438, 100, 484, 272, "acero", redondo=2, pieza="cargador")
    L.raya((452, 116), (452, 262)); L.raya((469, 116), (469, 262))
    L.forma([(268, 92), (312, 92), (300, 200), (252, 196)], "chapa", redondo=4)
    L.forma([(250, 28), (540, 28), (540, 92), (250, 94)], "chapa", redondo=9)
    L.raya((252, 62), (538, 62), g=1)
    L.caja(424, 80, 498, 118, "chapa", redondo=3)
    L.caja(420, 32, 506, 52, "negra", redondo=3)
    L.forma([(536, 36), (566, 40), (566, 74), (536, 82)], "acero", redondo=2)
    L.forma([(716, 50), (720, 10), (729, 10), (735, 50)], "acero", redondo=1)
    L.caja(284, 8, 294, 32, "acero", redondo=1)
    s["M3 Grease Gun"] = (L, dict(zm=PISTOLETE, mano=(284, 146), apoyo=(460, 112), boca=(745, 55), alza=289, mira=725, ventana=(462, 42), cerrojo=(400, 76), vertical=True))
    # --- PPS-43
    L = Lienzo(820)
    guardamonte(L, 402, 100)
    L.barra([(310, 48), (30, 60), (12, 64), (16, 170), (40, 168), (34, 80), (310, 82)], 9)
    L.forma([(470, 96), (518, 96), (524, 180), (556, 262), (512, 282), (480, 200)], "acero", redondo=2, pieza="cargador")
    L.raya((484, 112), (490, 190), (518, 262)); L.raya((502, 110), (508, 188), (536, 256))
    L.forma([(322, 96), (366, 96), (352, 196), (306, 190)], "nogal", redondo=4)
    for k in range(6):
        L.raya((324 - k * 2, 116 + k * 12), (356 - k * 2, 118 + k * 12), g=1)
    L.forma([(300, 26), (560, 26), (560, 98), (300, 102)], "chapa", redondo=4)
    L.raya((306, 62), (556, 60)); L.caja(430, 34, 505, 52, "negra", redondo=2)
    L.forma([(556, 26), (800, 28), (812, 40), (812, 72), (790, 78), (556, 82)], "chapa", redondo=3)
    for k in range(5):
        L.agujero(592 + k * 40, 54, 14, 7)
    L.caja(455, 90, 530, 116, "acero", redondo=2)
    L.forma([(752, 30), (757, 2), (767, 2), (773, 30)], "acero", redondo=1)
    L.forma([(360, 28), (368, 8), (392, 8), (398, 28)], "acero", redondo=1)
    for q in ((320, 46), (320, 84), (545, 84)):
        L.tornillo(*q)
    s["PPS-43"] = (L, dict(zm=PISTOLETE, mano=(336, 146), apoyo=(620, 58), boca=(812, 54), alza=380, mira=762, ventana=(466, 43), cerrojo=(420, 66)))
    # --- Sten Mk V
    L = Lienzo(762)
    guardamonte(L, 322, 96)
    L.caja(640, 44, 762, 58, "acero", redondo=1)
    L.forma([(0, 60), (0, 182), (24, 186), (160, 130), (236, 104), (236, 42), (130, 56)], "madera", redondo=5)
    L.caja(0, 58, 9, 184, "acero", redondo=2)
    L.forma([(242, 92), (288, 92), (278, 196), (232, 192)], "madera", redondo=5)
    L.forma([(228, 28), (560, 28), (560, 76), (400, 78), (380, 98), (240, 100)], "acero", redondo=3)
    L.raya((300, 52), (470, 52), g=3)
    L.caja(478, 22, 540, 86, "chapa", redondo=3)
    L.caja(494, 34, 526, 50, "negra", redondo=2)
    L.caja(556, 30, 650, 74, "acero", redondo=3)
    for k in range(4):
        L.agujero(572 + k * 20, 44, 4, 4); L.agujero(582 + k * 20, 60, 4, 4)
    L.forma([(728, 48), (733, 6), (743, 6), (749, 48)], "acero", redondo=1); L.caja(716, 38, 756, 64, "acero", redondo=2)
    L.caja(238, 8, 250, 34, "acero", redondo=1)
    s["Sten Mk V"] = (L, dict(zm=PISTOLETE, mano=(262, 144), apoyo=(604, 52), boca=(762, 51), alza=244, mira=738, ventana=(510, 42), cerrojo=(420, 52), lado=(510, 54)))
    # --- Winchester M1897
    L = Lienzo(1000)
    guardamonte(L, 356, 96)
    L.caja(520, 26, 1000, 45, "acero", redondo=1)
    L.caja(500, 54, 900, 76, "acero", redondo=2)
    L.forma([(0, 74), (0, 200), (24, 204), (200, 150), (258, 154), (318, 96), (318, 48), (230, 66)], "madera", redondo=5)
    L.caja(0, 72, 9, 202, "acero", redondo=2)
    L.forma([(306, 40), (330, 22), (520, 20), (524, 92), (340, 100), (306, 86)], "chapa", redondo=3)
    L.caja(392, 32, 478, 52, "negra", redondo=2)
    L.raya((330, 72), (510, 70))
    L.forma([(302, 44), (288, 22), (296, 14), (318, 34)], "acero", redondo=1)
    L.forma([(548, 46), (740, 46), (740, 84), (548, 84)], "madera", redondo=6, pieza="corredera")
    for k in range(13):
        L.raya((562 + k * 13, 50), (562 + k * 13, 80), g=2)
    L.caja(750, 18, 950, 50, "chapa", redondo=4)
    for k in range(8):
        L.agujero(770 + k * 23, 28, 5, 3); L.agujero(781 + k * 23, 40, 5, 3)
    L.caja(900, 18, 930, 84, "acero", redondo=3)
    L.forma([(978, 28), (981, 8), (989, 8), (993, 28)], "acero", redondo=1)
    for q in ((330, 86), (500, 82), (420, 82)):
        L.tornillo(*q)
    s["Winchester M1897"] = (L, dict(zm=FUSIL, mano=(262, 108), apoyo=(644, 66), boca=(1000, 35), alza=420, mira=985, ventana=(436, 42), cerrojo=(436, 42)))
    # --- Luger P08
    L = Lienzo(222, 4.0)
    guardamonte(L, 92, 38, 44, 26)
    L.forma([(98, 11), (222, 13), (222, 23), (98, 27)], "acero", redondo=1)
    L.forma([(24, 30), (62, 34), (40, 132), (0, 126)], "nogal", redondo=2)
    for k in range(9):
        L.raya((24 - k * 2.6, 44 + k * 9), (52 - k * 2.4, 50 + k * 9), g=1); L.raya((22 - k * 2.6, 56 + k * 8), (54 - k * 2.4, 42 + k * 9), g=1)
    L.forma([(6, 22), (16, 8), (112, 8), (116, 32), (108, 42), (24, 44)], "chapa", redondo=2)
    L.raya((20, 28), (112, 28))
    L.forma([(12, 8), (22, 2), (92, 2), (98, 16), (20, 18)], "acero", redondo=1.5, pieza="corredera")
    L.tornillo(36, 11, 8)
    L.forma([(205, 14), (208, 2), (214, 2), (218, 14)], "acero", redondo=0.6)
    s["Luger P08"] = (L, dict(zm=PISTOLA, mano=(32, 78), boca=(222, 18), alza=18, mira=211, ventana=(82, 8)))
    # --- Walther P38
    L = Lienzo(216, 4.0)
    guardamonte(L, 96, 40, 46, 28)
    L.forma([(150, 13), (216, 13), (216, 26), (150, 28)], "acero", redondo=1)
    L.forma([(26, 34), (68, 38), (52, 136), (8, 132)], "nogal", redondo=2.5)
    for k in range(10):
        L.raya((26 - k * 1.7, 48 + k * 8), (60 - k * 1.6, 51 + k * 8), g=1)
    L.forma([(12, 26), (152, 28), (152, 42), (70, 46), (20, 42)], "chapa", redondo=1.5)
    L.forma([(14, 8), (22, 4), (120, 4), (126, 12), (156, 14), (156, 28), (14, 28)], "acero", redondo=1.5, pieza="corredera")
    for k in range(7):
        L.raya((20 + k * 4, 9), (20 + k * 4, 25), g=2)
    L.forma([(8, 12), (0, 4), (4, 0), (16, 14)], "acero", redondo=0.6)
    L.forma([(200, 14), (203, 3), (208, 3), (212, 14)], "acero", redondo=0.6)
    L.tornillo(38, 90, 4)
    s["Walther P38"] = (L, dict(zm=PISTOLA, mano=(38, 82), boca=(216, 19), alza=22, mira=206, ventana=(100, 10)))
    # --- Panzerfaust y Panzerschreck (el tubo va a 50 mm bajo la mira)
    L = Lienzo(1045)
    L.forma([(790, 26), (850, -14), (940, -16), (1000, 20), (1045, 44), (1045, 56), (1000, 80), (940, 116), (850, 114), (790, 74)], "arena", redondo=5, pieza="cargador")
    L.raya((852, -12), (852, 112), g=3); L.raya((940, -14), (940, 114), g=3)
    L.caja(0, 28, 800, 72, "arena", redondo=2)
    for x in (4, 380, 760):
        L.caja(x, 26, x + 14, 74, "acero", redondo=1)
    L.caja(430, 14, 520, 30, "acero", redondo=2)
    L.forma([(500, 14), (506, -40), (520, -40), (526, 14)], "acero", redondo=1)
    s["Panzerfaust"] = (L, dict(zm=TUBO, mano=(400, 78), apoyo=(560, 50), boca=(1045, 50), alza=512, mira=900))
    L = Lienzo(1640)
    L.caja(0, 4, 1640, 96, "verde", redondo=2)
    for x in (0, 300, 640, 1010, 1300, 1622):
        L.caja(x, 0, x + 18, 100, "acero", redondo=2)
    L.forma([(820, 94), (866, 94), (850, 200), (800, 196)], "madera", redondo=4)
    L.forma([(1000, 94), (1040, 94), (1030, 196), (988, 194)], "acero", redondo=4)
    guardamonte(L, 900, 96)
    s["Panzerschreck"] = (L, dict(zm=TUBO, mano=(834, 146), apoyo=(1014, 146), boca=(1640, 50), alza=700, mira=1100, vertical=True))
    return s


def de_lienzo(nombre, L, a):
    esc = 0.001 / L.E
    todo = L.m.copy()
    for z in L.piezas.values():
        todo |= z
    fin = np.where(todo.any(1))[0].max() + 8
    L.m, L.img, todo = L.m[:fin], L.img[:fin], todo[:fin]
    L.piezas = {k: z[:fin] for k, z in L.piezas.items()}
    x0, y0 = a["mano"]
    local = lambda x, y: ((x - x0) * 0.001 + a["zm"], -y * 0.001)
    sal = {}
    for p, z in {**L.piezas, "cuerpo": L.m}.items():
        tope = TOPES.get(p)
        if p == "cuerpo" and a["zm"] == PISTOLA:
            if nombre in ("Luger P08", "Walther P38"):
                tope = 0.0125
        if nombre == "Winchester M1897" and p == "corredera":
            tope = 0.019
        if nombre == "Panzerfaust":
            tope = 0.066 if p == "cargador" else None
        for lejos in (False, True):
            V, N, UV, F = malla(z, L.img, esc, tope, hd=1.8 if L.E > 2 else 1.0, lejos=lejos)
            zz, yy = local(V[:, 0] / L.E - 20, V[:, 1] / L.E - L.ALTO)
            sal[p, lejos] = (np.stack([V[:, 2], yy, zz], -1), np.stack([N[:, 2], -N[:, 1], N[:, 0]], -1), UV, F)
    datos = {c: local(*a[c]) for c in ("mano", "apoyo", "boca", "ventana", "cerrojo", "lado") if c in a}
    datos["alza"], datos["mira"] = local(a["alza"], 0)[0], local(a["mira"], 0)[0]
    datos["vertical"] = a.get("vertical", False)
    return con_cantos(L.img, todo, esc), sal, datos


# ---------------------------------------------------------------- Archivo
def main():
    armas = {n: de_lamina(n, a) for n, a in A.items()}
    armas.update({n: de_lienzo(n, L, a) for n, (L, a) in dibujadas().items()})
    # Recortes a lo justo, colocados por estantes
    cajas = {}
    for n, (img, partes, _) in armas.items():
        uv = np.concatenate([p[2] for p in partes.values()])
        a, b = np.floor(uv.min(0) - 5).astype(int), np.ceil(uv.max(0) + 6).astype(int)
        a, b = np.maximum(a, 0), np.minimum(b, [img.shape[1], img.shape[0]])
        cajas[n] = (a, b)
    k = 1.0
    while True:
        x = y = fila = 0
        sitio = {}
        for n in sorted(cajas, key=lambda n: -(cajas[n][1] - cajas[n][0])[1]):
            w, h = np.ceil((cajas[n][1] - cajas[n][0]) * k).astype(int)
            if x + w + 4 > LADO:
                x, y, fila = 0, y + fila + 4, 0
            sitio[n] = (x, y, w, h)
            x, fila = x + w + 4, max(fila, h)
        if y + fila <= LADO // 2:
            break
        k *= 0.96
    print(f"dibujos al {k * 100:.0f} %")
    hoja = np.zeros((LADO // 2, LADO, 3), np.uint8)
    d = bytearray(struct.pack("<H", len(armas)))
    for n, (img, partes, datos) in armas.items():
        x, y, w, h = sitio[n]
        a, b = cajas[n]
        hoja[y:y + h, x:x + w] = cv2.resize(img[a[1]:b[1], a[0]:b[0]], (w, h), interpolation=cv2.INTER_AREA)
        nom = n.encode()
        d += struct.pack("<B", len(nom)) + nom
        nada = (9.0, 9.0)
        for c in ("mano", "apoyo", "boca", "ventana", "cerrojo", "bisagra", "tambor", "plato", "lado"):
            d += struct.pack("<2f", *datos.get(c, nada))
        d += struct.pack("<3f", datos["alza"], datos["mira"], float(datos["vertical"]))
        total = [0, 0]
        for p, lejos in [(p, l) for l in (False, True) for p in PIEZAS]:
            v, nn, uv, f = partes.get((p, lejos), (np.zeros((0, 3)), np.zeros((0, 3)), np.zeros((0, 2)), np.zeros((0, 3), int)))
            d += struct.pack("<HI", len(v), f.size)
            d += np.round(v * 20000).astype("<i2").tobytes()
            d += np.round(np.clip(nn, -1, 1) * 127).astype("i1").tobytes()
            t = ((uv - a + 0.5) * [w / (b[0] - a[0]), h / (b[1] - a[1])] + [x, y]) / [LADO, LADO // 2]
            d += np.round(np.clip(t, 0, 1) * 65535).astype("<u2").tobytes()
            d += f.astype("<u2").tobytes()
            total[lejos] += len(f)
        print(f"  {n}: {total} caras, {[p for p in PIEZAS if (p, False) in partes]}")
    open(os.path.join(RAIZ, "assets/figuras/armas.bin"), "wb").write(d)
    # Fondo lejos del blanco para que no asome en los bordes
    cv2.imwrite(os.path.join(RAIZ, "assets/texturas/armas.jpg"), hoja, [cv2.IMWRITE_JPEG_QUALITY, 92])


if __name__ == "__main__":
    main()
