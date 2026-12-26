#!/usr/bin/env python3
"""Maneja el juego de verdad con ratón y teclado simulados, y hace fotos (Linux).

    Xvfb :99 -screen 0 1280x720x24 &
    python3 tools/revisa/juega.py CARPETA paso paso…

Cada paso es «nombre,x,y» (clic), «nombre,k,Tecla» o «nombre,w,segundos», y deja
CARPETA/nombre.png. Entrar en un entrenamiento por equipos y recargar:

    python3 tools/revisa/juega.py fotos ent,640,362 modo,800,414 espera,w,12 \\
        ok,k,Return jugando,w,8 recarga,k,r mitad,w,1

Necesita python-xlib y opencv (tools/requirements.txt).
"""
import os, subprocess, sys, tempfile, time
import cv2
import numpy as np
from Xlib import X, XK, display
from Xlib.ext import xtest

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PANTALLA = os.environ.get("PANTALLA", ":99")
d = display.Display(PANTALLA)
raiz = d.screen().root


def suceso(tipo, detalle=0, **k):
    xtest.fake_input(d, tipo, detalle, **k)
    d.sync()


def clic(x, y):
    suceso(X.MotionNotify, x=x, y=y)
    time.sleep(1.5)
    suceso(X.ButtonPress, 1)
    time.sleep(.8)
    suceso(X.ButtonRelease, 1)
    time.sleep(1.5)


def tecla(t):
    c = d.keysym_to_keycode(XK.string_to_keysym(t))
    suceso(X.KeyPress, c)
    time.sleep(.8)
    suceso(X.KeyRelease, c)
    time.sleep(1.5)


def foto(carpeta, nombre):
    g = raiz.get_image(0, 0, 1280, 720, X.ZPixmap, 0xffffffff)
    cv2.imwrite(os.path.join(carpeta, nombre + ".png"), np.frombuffer(g.data, np.uint8).reshape(720, 1280, 4)[..., :3])


if __name__ == "__main__":
    carpeta = sys.argv[1]
    os.makedirs(carpeta, exist_ok=True)
    # Ajustes aparte, para no tocar los de quien lo lanza
    env = dict(os.environ, DISPLAY=PANTALLA, XDG_CONFIG_HOME=tempfile.mkdtemp())
    p = subprocess.Popen([os.path.join(RAIZ, "target/release/eginbeharraren-deia")], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(8)
        tecla("Return")   # salta la intro
        time.sleep(6)
        for paso in sys.argv[2:]:
            nombre, a, b = paso.split(",")
            if a == "k":
                tecla(b)
            elif a == "w":
                time.sleep(float(b))
            else:
                clic(int(a), int(b))
            foto(carpeta, nombre)
            print(nombre, "bien" if p.poll() is None else "EL JUEGO SE HA CERRADO")
    finally:
        p.kill()
