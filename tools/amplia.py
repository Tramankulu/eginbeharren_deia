"""Amplía por cuatro las láminas sin emborronar la línea, con Real-ESRGAN anime.

    python3 tools/amplia.py PESOS.pth [lámina…]

Solo hace falta al cambiar una lámina: el resultado se guarda en laminas/x4/.
Necesita torch y los pesos RealESRGAN_x4plus_anime_6B.pth (licencia BSD-3), de
github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.2.4
"""
import glob
import os
import sys
import cv2
import numpy as np
import torch
import torch.nn.functional as F

AQUI = os.path.join(os.path.dirname(os.path.abspath(__file__)), "laminas")


def amplia(w, img, trozo=160, borde=16):
    """La red RRDB de seis bloques, a trozos para no llenar la memoria."""
    conv = lambda n, x: F.conv2d(x, w[n + ".weight"], w[n + ".bias"], padding=1)
    lrelu = lambda x: F.leaky_relu(x, 0.2)

    def denso(n, x):
        t = [x]
        for k in range(1, 5):
            t.append(lrelu(conv(f"{n}.conv{k}", torch.cat(t, 1))))
        return x + 0.2 * conv(f"{n}.conv5", torch.cat(t, 1))

    def red(x):
        a = b = conv("conv_first", x)
        for k in range(6):
            c = b
            for j in (1, 2, 3):
                c = denso(f"body.{k}.rdb{j}", c)
            b = b + 0.2 * c
        a = a + conv("conv_body", b)
        for n in ("conv_up1", "conv_up2"):
            a = lrelu(conv(n, F.interpolate(a, scale_factor=2)))
        return conv("conv_last", lrelu(conv("conv_hr", a)))

    h, l = img.shape[:2]
    p = np.pad(img, ((borde, borde), (borde, borde), (0, 0)), "reflect").astype(np.float32) / 255
    out = np.zeros((h * 4, l * 4, 3), np.uint8)
    for y in range(0, h, trozo):
        for x in range(0, l, trozo):
            a, b = min(trozo, h - y), min(trozo, l - x)
            t = torch.from_numpy(p[y:y + a + 2 * borde, x:x + b + 2 * borde].transpose(2, 0, 1).copy())[None]
            r = red(t)[0].numpy().transpose(1, 2, 0)
            k = borde * 4
            out[y * 4:(y + a) * 4, x * 4:(x + b) * 4] = np.round(np.clip(r[k:k + a * 4, k:k + b * 4], 0, 1) * 255)
    return out


if __name__ == "__main__":
    w = torch.load(sys.argv[1], map_location="cpu", weights_only=True)["params_ema"]
    os.makedirs(os.path.join(AQUI, "x4"), exist_ok=True)
    with torch.inference_mode():
        for n in sys.argv[2:] or [os.path.basename(p)[:-4] for p in glob.glob(os.path.join(AQUI, "*.png"))]:
            i = cv2.imread(os.path.join(AQUI, n + ".png"))[..., ::-1]
            cv2.imwrite(os.path.join(AQUI, "x4", n + ".webp"), amplia(w, i)[..., ::-1], [cv2.IMWRITE_WEBP_QUALITY, 92])
            print(n, i.shape)
