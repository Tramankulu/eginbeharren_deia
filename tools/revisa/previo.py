#!/usr/bin/env python3
"""Mira armas, manos y cabezas en segundos, sin compilar ni abrir el juego.

    python3 tools/revisa/previo.py armas "M1 Garand" "PPSh-41"
    python3 tools/revisa/previo.py manos "M1 Garand"
    python3 tools/revisa/previo.py cabezas [grito]

Escribe previo.png en la carpeta actual. De cada arma: perfil derecho, desde la
cadera y apuntando. Necesita gcc y lo de tools/requirements.txt.
"""
import ctypes, os, subprocess, sys, tempfile
import cv2
import numpy as np

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(AQUI))
so = os.path.join(tempfile.mkdtemp(), "ras.so")
subprocess.run(["gcc", "-O3", "-ffast-math", "-shared", "-fPIC", os.path.join(AQUI, "ras.c"), "-o", so, "-lm"], check=True)
ras = ctypes.CDLL(so).ras


def puntero(a, t):
    a = np.ascontiguousarray(a, t)
    return a, a.ctypes.data_as(ctypes.c_void_p)


def pinta(datos, tex, ojo, mira, fov, W, H):
    """Dibuja la malla (posición, normal, uv o color, tinta, caras) vista desde `ojo`."""
    P, N, U, I, F = datos
    ojo = np.array(ojo, float)
    f = np.array(mira, float) - ojo
    f /= np.linalg.norm(f)
    r = np.cross([0, 1, 0], f)
    r /= np.linalg.norm(r)
    u = np.cross(f, r)
    q = P - ojo
    k, z = H / 2 / np.tan(np.radians(fov) / 2), q @ f
    zz = np.maximum(z, .01)
    S = np.stack([W / 2 + q @ r / zz * k, H / 2 - q @ u / zz * k, z], -1)
    out = np.full((H, W, 3), (150, 170, 180), np.uint8)
    sol = r * 0.45 + np.array([0, 0.75, 0]) - f * 0.35
    a = [puntero(x, t) for x, t in ((S, np.float32), (N, np.float32), (U, np.float32), (I, np.float32), (F, np.int32), (tex, np.uint8), (sol / np.linalg.norm(sol), np.float32), (-f, np.float32))]
    ras(len(F), *[x[1] for x in a[:5]], W, H, a[5][1], tex.shape[1], tex.shape[0], out.ctypes.data_as(ctypes.c_void_p), a[6][1], a[7][1])
    return out


def armas(nombres):
    import arsenal, exporta, volumen
    tex, filas = volumen.materiales(), []
    for n in nombres or ["M1 Garand", "Thompson", "Kar98k", "MP40"]:
        s, d = arsenal.ARMAS[n](False)
        ms = [m for q in s.p for m in q]
        b = np.cumsum([0] + [len(m.V) for m in ms])
        D = [np.concatenate(q) for q in ([m.V for m in ms], [m.N for m in ms], [m.UV for m in ms], [np.full(len(m.V), exporta.IDS[k % len(exporta.IDS)]) for k, m in enumerate(ms)], [m.F + o for m, o in zip(ms, b)])]
        lo, hi = D[0].min(0), D[0].max(0)
        c, y = (lo[2] + hi[2]) / 2, (lo[1] + hi[1]) / 2
        fov = np.degrees(2 * np.arctan(max((hi[2] - lo[2]) * .40, (hi[1] - lo[1]) * 1.15) / 600))
        v = [pinta(D, tex, (300, y + 40, c - 40), (0, y, c), fov, 760, 290), pinta(D, tex, (-12.5, 11.8, -29), (-1, 7.8, 71), 60, 500, 290), pinta(D, tex, (0, 0, d["alza"] - 15), (0, 0, 100), 45, 330, 290)]
        cv2.putText(v[0], n, (8, 20), 0, .55, (0, 0, 0), 1)
        filas.append(np.hstack(v))
    return np.vstack(filas)


def manos(armas_):
    """La mano izquierda bajo cada arma, como se ve en la partida, y por fuera."""
    import arsenal, exporta, manos as M, volumen
    piezas, pintura = M.todas()
    tex, filas = volumen.materiales(pintura), []
    for n in armas_ or ["M1 Garand", "PPSh-41", "Kar98k"]:
        s, d = arsenal.ARMAS[n](False)
        z, y = d["apoyo"]
        ms = [(m.V, m.N, m.UV, np.full(len(m.V), exporta.IDS[k % len(exporta.IDS)]), m.F) for k, m in enumerate(m for q in s.p for m in q)]
        m, p = M.une_mallas(piezas["sosten"]), M.POSTURAS["sosten"]
        en, e = np.array([0, y + 2.6, z]), np.array([-1, 1, 1])
        ms.append((m.V * e + en, m.N * e, m.UV, m.ids, m.F))
        mu, br, t = np.array(p["muneca"]) * e + en, np.array(p["brazo"]) * e + en, M.manga("tela_us")
        a = (mu - br) / np.linalg.norm(mu - br)
        x = np.cross([0, 1, 0], a) / np.linalg.norm(np.cross([0, 1, 0], a))
        R = np.stack([x, np.cross(a, x), a])
        ms.append((t.V @ R + mu + (br - mu) * .55, t.N @ R, t.UV, t.ids, t.F))
        b = np.cumsum([0] + [len(q[0]) for q in ms])
        D = [np.concatenate([q[i] for q in ms]) for i in range(4)] + [np.concatenate([q[4] + o for q, o in zip(ms, b)])]
        ojo = np.array((-12.5, 11.8, -29))
        filas.append(np.hstack([pinta(D, tex, ojo, (-3, y, z), 22, 620, 480), pinta(D, tex, (-45, 4, z + 6), (0, y, z), 28, 480, 480), pinta(D, tex, (-20, -28, z + 25), (0, y, z), 34, 480, 480)]))
    return np.vstack(filas)


def cabezas(grito):
    import figuras as F
    filas = []
    # Las tres caras de cada ejército; los soviéticos, además, con sus tres gorros
    for nac, q in ((n, q) for n in ("us", "uk", "ru", "de") for q in range(3)):
        gorro = ("", "pilotka", "ushanka")[q] if nac == "ru" else ""
        D, tex, b = [[], [], [], [], []], [], 0
        for tinta, (P, pinta_, lo, hi, *_) in ((.2, F.cabeza(nac, grito, q)), (.7, F.casco(nac, gorro))):
            v, f, n = F.malla(P, lo, hi, 10 ** 9, .0022)
            c = F.colorea(P, pinta_, v.astype(float), None, F.PAL[nac], .0009)
            tex.append(c)
            for q, x in zip(D, (v, n, None, np.full(len(v), tinta), f.astype(np.int64) + b)):
                q.append(x)
            b += len(v)
        # Cada vértice, su propio punto de color en una textura
        c = np.concatenate(tex)
        lado = int(np.ceil(np.sqrt(len(c))))
        t = np.zeros((lado * lado, 3), np.uint8)
        t[:len(c)] = np.round(np.clip(c[:, ::-1], 0, 1) * 255)
        i = np.arange(len(c))
        caras = np.concatenate(D[4])
        # shortcut: cada cara toma el color de un vértice; con la malla fina no se nota
        P_, N_ = np.concatenate(D[0])[caras].reshape(-1, 3), np.concatenate(D[1])[caras].reshape(-1, 3)
        uv = np.stack([(i % lado + .5) / lado, (i // lado + .5) / lado], -1)[np.repeat(caras[:, 0], 3)]
        M = [P_, N_, uv, np.concatenate(D[3])[caras].reshape(-1), np.arange(len(P_)).reshape(-1, 3)]
        filas.append(np.hstack([pinta(M, t.reshape(lado, lado, 3), (1.6 * np.sin(a), .16, 1.6 * np.cos(a)), (0, .14, 0), 16, 300, 340) for a in (0, .7, 1.57)]))
    return np.vstack([np.hstack(filas[k:k + 3]) for k in (0, 3, 6, 9)])


if __name__ == "__main__":
    que, resto = sys.argv[1] if len(sys.argv) > 1 else "armas", sys.argv[2:]
    cv2.imwrite("previo.png", cabezas("grito" in resto) if que == "cabezas" else {"armas": armas, "manos": manos}[que](resto))
    print("previo.png")
