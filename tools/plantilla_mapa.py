#!/usr/bin/env python3
"""Hace assets/modelos/ejemplo.glb: un mapa pequeño para abrir en Blender y cambiarlo.

Cada bloque son dos objetos: el que se ve y el `COL_…` que para balas y personas.
Los objetos vacíos (SALIDA_…, BANDERA_…, PASO_…) marcan sitios. Ver docs/modelos.md.
"""
import json, math, os, struct

nodos, mallas, vistas, accesos, bufer = [], [], [], [], bytearray()
COLORES = {"tierra": (.55, .47, .33), "ladrillo": (.72, .42, .30), "piedra": (.66, .63, .56), "madera": (.48, .32, .19), "saco": (.70, .60, .42)}
# El color de glTF es lineal; el de arriba, el que se ve
materiales = [{"name": k, "pbrMetallicRoughness": {"baseColorFactor": [*(c ** 2.2 for c in v), 1], "metallicFactor": 0}} for k, v in COLORES.items()]


def acceso(datos, forma, tipo, n, extra={}):
    while len(bufer) % 4:
        bufer.append(0)
    crudo = struct.pack("<%d%s" % (len(datos), forma), *datos)
    vistas.append({"buffer": 0, "byteOffset": len(bufer), "byteLength": len(crudo)})
    bufer.extend(crudo)
    accesos.append({"bufferView": len(vistas) - 1, "componentType": {"f": 5126, "H": 5123}[forma], "count": n, "type": tipo, **extra})
    return len(accesos) - 1


def cubo(material):
    p, nn, idx = [], [], []
    for eje in range(3):
        for s in (1, -1):
            n = [0, 0, 0]
            n[eje] = s
            a, b = [0, 0, 0], [0, 0, 0]
            a[(eje + 1) % 3], b[(eje + 2) % 3] = 1, s
            k = len(p) // 3
            for u, v in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                p += [(n[i] + a[i] * u + b[i] * v) / 2 for i in range(3)]
                nn += n
            idx += [k, k + 1, k + 2, k, k + 2, k + 3]
    prim = {"attributes": {"POSITION": acceso(p, "f", "VEC3", 24, {"min": [-.5] * 3, "max": [.5] * 3}), "NORMAL": acceso(nn, "f", "VEC3", 24)},
            "indices": acceso(idx, "H", "SCALAR", 36), "material": list(COLORES).index(material)}
    mallas.append({"name": material, "primitives": [prim]})
    return len(mallas) - 1


CUBO = {m: cubo(m) for m in COLORES}
cuenta = {}


def nombre(base):
    cuenta[base] = cuenta.get(base, 0) + 1
    return "%s_%02d" % (base, cuenta[base])


def bloque(material, x, z, ancho, alto, fondo, y=0.0, choca=True):
    sitio = {"translation": [x, y + alto / 2, z], "scale": [ancho, alto, fondo], "mesh": CUBO[material]}
    nodos.append({"name": nombre(material), **sitio})
    if choca:
        nodos.append({"name": nombre("COL_" + material), **sitio})


def marca(base, x, z, y=0.0, giro=0.0):
    nodos.append({"name": nombre(base), "translation": [x, y, z], "rotation": [0, math.sin(giro / 2), 0, math.cos(giro / 2)]})


bloque("tierra", 0, 0, 72, .2, 72, y=-.2, choca=False)
for s in (1, -1):
    bloque("piedra", 0, 34 * s, 70, 3, 1)
    bloque("piedra", 34 * s, 0, 1, 3, 70)
    # Una casa a cada lado, con puerta y ventana enfrentadas
    x, z = 14 * s, 4 * s
    for lado in (1, -1):
        bloque("ladrillo", x + 5 * lado, z, .4, 3.4, 9)
        for q in (-1, 1):
            bloque("ladrillo", x + 2.9 * q, z + 4.5 * lado, 4.2, 3.4, .4)
        bloque("ladrillo", x, z + 4.5 * lado, 1.7, 1.1, .4, y=2.3)
    bloque("madera", x, z, 10.8, .3, 9.8, y=3.4)
    # Parapetos y cajas en el centro
    bloque("saco", -4 * s, 12 * s, 3, 1.05, .8)
    bloque("madera", 5 * s, 9 * s, 1.2, 1.2, 1.2)
    bloque("madera", -9 * s, 3 * s, 1.2, 1.2, 1.2)
    bloque("piedra", -16 * s, 14 * s, 6, 1.2, .5)
    bando = "ALIADOS" if s < 0 else "EJE"
    for k in range(8):
        marca("SALIDA_" + bando, (k - 3.5) * 4, 28 * s, giro=math.pi if s > 0 else 0)
    marca("BANDERA_" + bando, 0, 25 * s)
    marca("AMETRALLADORA_" + bando, -4 * s, 12 * s, y=1.17, giro=math.pi if s > 0 else 0)
marca("BOMBA_A", 14, 4)
marca("BOMBA_B", -14, -4)
marca("LIMITE", 33, 33)
for x in range(-28, 29, 7):
    for z in range(-28, 29, 7):
        marca("PASO", x, z)
for s in (1, -1):
    for z in (-6.5, -4.5, 0, 4.5, 6.5):
        marca("PASO", 14 * s, 4 * s + z)

while len(bufer) % 4:
    bufer.append(0)
doc = {"asset": {"version": "2.0", "generator": "plantilla_mapa.py"}, "scene": 0, "scenes": [{"nodes": list(range(len(nodos)))}], "nodes": nodos,
       "meshes": mallas, "materials": materiales, "accessors": accesos, "bufferViews": vistas, "buffers": [{"byteLength": len(bufer)}]}
j = json.dumps(doc, separators=(",", ":")).encode()
j += b" " * (-len(j) % 4)
sale = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "modelos", "ejemplo.glb")
with open(sale, "wb") as f:
    f.write(struct.pack("<III", 0x46546C67, 2, 28 + len(j) + len(bufer)) + struct.pack("<II", len(j), 0x4E4F534A) + j + struct.pack("<II", len(bufer), 0x004E4942) + bufer)
print(sale, os.path.getsize(sale), "bytes")
