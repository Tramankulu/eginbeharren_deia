#!/usr/bin/env python3
"""Cambia una copia de miniquad para que en Mac dibuje en una imagen y no en la ventana.

    python3 tools/revisa/mac_sin_ventana.py COPIA_DE_MINIQUAD

Solo para hacer capturas en las máquinas de GitHub: no tienen tarjeta gráfica y el
dibujo por programa de Apple se bloquea con la ventana. No se usa en el juego.
"""
import sys

ruta = sys.argv[1] + "/src/native/macos.rs"
s = open(ruta).read()


def cambia(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a)
    s = s.replace(a, b)


cambia("    attrs.push(NSOpenGLPFAAccelerated as _);\n", "")
cambia("        msg_send_![display.gl_context, setView:view];\n", "")
cambia("msg_send_!(display.gl_context, flushBuffer);", "")
cambia("msg_send_![self.gl_context, update];", "")
cambia("msg_send_![payload.gl_context, update];", "")
cambia("            get_proc_address(name.as_ptr() as _)\n        });\n", """            get_proc_address(name.as_ptr() as _)
        });
        let (mut fb, mut rb) = (0, [0; 2]);
        gl::glGenFramebuffers(1, &mut fb);
        gl::glBindFramebuffer(gl::GL_FRAMEBUFFER, fb);
        gl::glGenRenderbuffers(2, rb.as_mut_ptr());
        for (id, kind, at) in [(rb[0], 0x8058, 0x8CE0), (rb[1], 0x88F0, 0x821A)] {
            gl::glBindRenderbuffer(gl::GL_RENDERBUFFER, id);
            gl::glRenderbufferStorage(gl::GL_RENDERBUFFER, kind, conf.window_width as _, conf.window_height as _);
            gl::glFramebufferRenderbuffer(gl::GL_FRAMEBUFFER, at, gl::GL_RENDERBUFFER, id);
        }
        gl::glViewport(0, 0, conf.window_width as _, conf.window_height as _);
""")
open(ruta, "w").write(s)
