#!/usr/bin/env python3
"""Escribe assets/figuras/armas.bin y assets/texturas/materiales.png con las
armas de `arsenal.py` y las manos de `manos.py`."""
import os, struct
import cv2
import numpy as np
import volumen as V, arsenal, manos

IDS = [.15, .50, .80, .33, .65, .95, .24, .58, .88, .42, .72]  # tinta donde cambian
PUNTOS = ("mano", "eje", "apoyo", "boca", "ventana", "coge", "bisagra", "tambor", "carga")
SUELTOS = ("vertical", "lateral", "plato", "eje_cerrojo", "alza", "mira", "lado")


def pieza(mallas, k0=0):
    if not mallas:
        return struct.pack("<HI", 0, 0)
    v = np.concatenate([m.V for m in mallas]) / 100
    n = np.concatenate([m.N for m in mallas])
    t = np.concatenate([m.UV for m in mallas])
    i = np.concatenate([m.ids if m.ids is not None else np.full(len(m.V), IDS[(k + k0) % len(IDS)]) for k, m in enumerate(mallas)])
    b = np.cumsum([0] + [len(m.V) for m in mallas])
    f = np.concatenate([m.F + o for m, o in zip(mallas, b)])
    assert len(v) < 65536 and np.isfinite(v).all() and np.abs(v).max() < 1.6
    return (struct.pack("<HI", len(v), f.size) + np.round(v * 20000).astype("<i2").tobytes() + np.round(np.clip(n, -1, 1) * 127).astype("i1").tobytes()
            + np.round(np.clip(t, 0, 1) * 65535).astype("<u2").tobytes() + f.astype("<u2").tobytes() + np.round(i * 255).astype("u1").tobytes())


def main():
    d = bytearray(struct.pack("<H", len(arsenal.ARMAS)))
    for n, hace in arsenal.ARMAS.items():
        cerca, datos = hace(False)
        lejos, _ = hace(True)
        q = {**cerca.datos, **datos}
        q["eje_cerrojo"] = q.get("eje_cerrojo", (0, 9e2))[1] / 100
        for c in ("lateral", "alza", "mira", "lado"):
            q[c] = q.get(c, 0.0) / 100
        q["lateral"] *= cerca.ancho
        if "pomo" in q:
            q["pomo"] = np.array(q["pomo"]) * [cerca.ancho, 1, 1]
        nom = n.encode()
        d += struct.pack("<B", len(nom)) + nom
        for c in PUNTOS:
            d += struct.pack("<2f", *(q[c] if c == "eje" else np.array(q[c][:2]) / 100) if c in q else (9.0, 9.0))
        d += struct.pack("<3f", *(np.array(q["pomo"]) / 100 if "pomo" in q else (9.0, 9.0, 9.0)))
        d += struct.pack("<7f", *(float(q.get(c, 0)) for c in SUELTOS))
        for s in (cerca, lejos):
            k = 0
            for m in s.p:
                d += pieza(m, k)
                k += len(m)
        print(n, [sum(len(m.F) for q in s.p for m in q) for s in (cerca, lejos)])
    piezas, pintura = manos.todas()
    for n in manos.POSTURAS:
        for c in ("muneca", "brazo"):
            d += struct.pack("<3f", *(np.array(manos.POSTURAS[n][c]) / 100))
        d += pieza(piezas[n])
    for t in ("tela_us", "tela_uk", "tela_ru", "tela_de"):
        d += pieza([manos.manga(t)])
    open(os.path.join(V.RAIZ, "assets/figuras/armas.bin"), "wb").write(d)
    cv2.imwrite(os.path.join(V.RAIZ, "assets/texturas/materiales.png"), V.materiales(pintura))
    print(len(d) // 1024, "KB")


if __name__ == "__main__":
    main()
