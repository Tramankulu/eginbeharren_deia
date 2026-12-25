//! Sombreadores (GLSL ES 1.00): ilustración de tebeo con texturas pintadas,
//! sol de tarde con sombras nítidas azuladas y contorno de tinta.
//!
//! `VERTEX` recibe la geometría que cambia (personajes, armas):
//!   color → color base y número de pieza · normal → normal y sol (w)
//!   texcoord → oclusión ambiental (x) y material (y)
//! `STATIC_VERTEX`, el escenario fijo, con coordenadas del atlas. Los dos
//! comparten `FRAGMENT`, que deja el número de pieza en el alfa; `INK_FRAGMENT`
//! traza después la tinta donde ese número cambia.

pub const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying lowp vec4 color;
varying highp vec3 wpos;
varying highp vec4 nrm;
varying mediump vec2 info;
varying highp vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    vec4 w = Model * vec4(position, 1.0);
    gl_Position = Projection * w;
    wpos = w.xyz;
    color = color0 / 255.0;
    nrm = normal;
    info = texcoord;
    uv = vec2(0.0);
}
"#;

/// Variante de `FRAGMENT` para el escenario: `SOLID` (macizo, sin `discard`, para que la
/// tarjeta descarte lo tapado sin colorearlo) o `LEAF` (recortes con transparencia).
pub fn variant(kind: &str) -> String {
    FRAGMENT.replacen("#version 100", &format!("#version 100\n#define {kind}\n#define STATIC"), 1)
}

pub const STATIC_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec4 normal;
attribute vec4 texcoord;
attribute vec4 color0;
varying lowp vec4 color;
varying highp vec3 wpos;
varying highp vec4 nrm;
varying mediump vec2 info;
varying highp vec2 uv;
uniform mat4 ViewProj;
uniform highp float Time;
void main() {
    vec3 p = position;
    // Normales, atlas y oclusión vienen en 16 bits sin signo
    vec3 t = texcoord.xyz / 65535.0;
    if (normal.w > 13.5 && normal.w < 14.5 && t.y < 0.5 && t.x < 0.75) {
        // Las hojas tiemblan con el viento
        float ph = Time * 1.4 + p.x * 0.6 + p.y * 0.4;
        p += vec3(sin(ph), sin(ph * 1.3) * 0.5, cos(ph * 0.9)) * 0.022;
    }
    gl_Position = ViewProj * vec4(p, 1.0);
    wpos = p;
    color = color0 / 255.0;
    nrm = vec4(normal.xyz / 65535.0 * 2.0 - 1.0, 1.0);
    info = vec2(t.z, normal.w);
    uv = t.xy;
}
"#;

pub const FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying lowp vec4 color;
varying highp vec3 wpos;
varying highp vec4 nrm;
varying mediump vec2 info;
varying highp vec2 uv;

uniform sampler2D Ashlar;
uniform sampler2D Plaster;
uniform sampler2D Stone;
uniform sampler2D Cobble;
uniform sampler2D Dirt;
uniform sampler2D Grass;
uniform sampler2D Slate;
uniform sampler2D Wood;
uniform sampler2D Atlas;
uniform sampler2D Sky;
uniform sampler2D Shadow;
uniform sampler2D Soldier;
uniform sampler2D Weapon;
uniform vec3 SunDir;
uniform vec3 CamPos;
uniform highp float Time;
// Amanecer, invierno y nieve posada (esta, solo en el escenario)
uniform vec3 Mood;
uniform mat4 SunProj;

float hash(vec3 p) {
    p = fract(p * 0.3183099 + vec3(0.11, 0.17, 0.13));
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

float noise(vec3 x) {
    vec3 i = floor(x);
    vec3 f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(hash(i), hash(i + vec3(1.0, 0.0, 0.0)), f.x),
                   mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), f.x), f.y),
               mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), f.x),
                   mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), f.x), f.y), f.z);
}

vec3 sky(vec3 d) {
    float h = clamp(d.y, 0.0, 1.0);
    float a = atan(d.z, d.x) / 6.2831853 + 0.5 + Time * 0.00025;
    // La mitad de arriba del panorama se comprime hacia el cénit
    vec3 c = texture2D(Sky, vec2(a * 1.0, 1.0 - pow(h, 0.72)), -8.0).rgb;
    c = mix(c, vec3(0.24, 0.45, 0.78), smoothstep(0.72, 0.95, h));
    float s = max(dot(d, SunDir), 0.0);
    // Al amanecer: rosa por el horizonte, malva arriba
    float l = dot(c, vec3(0.35, 0.45, 0.20));
    c = mix(c, mix(l * vec3(1.32, 0.90, 0.72) + vec3(0.06, 0.02, 0.0), l * vec3(0.78, 0.74, 1.04), smoothstep(0.0, 0.62, h + 0.25 * (1.0 - s))), Mood.x * 0.88);
    c = mix(c, vec3(0.30, 0.33, 0.36) + l * vec3(0.52, 0.55, 0.60), Mood.y * 0.9);
    return c + vec3(1.0, 0.85, 0.6) * (pow(s, 40.0) * 0.12 + pow(s, 900.0) * 0.8);
}

float shadow(vec3 p, vec3 n) {
    vec3 q = (SunProj * vec4(p + n * 0.07, 1.0)).xyz * 0.5 + 0.5;
    if (q.x < 0.0 || q.x > 1.0 || q.y < 0.0 || q.y > 1.0) return 1.0;
    float lit = 0.0;
    vec2 t = vec2(1.0 / 4096.0);
    vec2 f = fract(q.xy / t - 0.5);
    vec2 b = (floor(q.xy / t - 0.5) + 0.5) * t;
    vec4 e;
    for (int k = 0; k < 4; k++) {
        vec2 o = vec2(mod(float(k), 2.0), floor(float(k) / 2.0));
        vec3 s = texture2D(Shadow, b + o * t).rgb;
        float z = dot(s, vec3(1.0, 1.0 / 255.0, 1.0 / 65025.0));
        float v = step(q.z - 0.0006, z);
        if (k == 0) e.x = v; else if (k == 1) e.y = v; else if (k == 2) e.z = v; else e.w = v;
    }
    lit = mix(mix(e.x, e.y, f.x), mix(e.z, e.w, f.x), f.y);
    return smoothstep(0.25, 0.75, lit);
}

void main() {
#ifdef LEAF
    // Lo transparente se tira antes de calcular nada
    vec4 leaf = texture2D(Atlas, uv);
    if (leaf.a < 0.5) discard;
    const float mat = 14.0;
#else
    float mat = info.y;
#endif
    vec3 base = color.rgb;
    vec3 p = wpos;
    vec3 v = p - CamPos;

#ifndef STATIC
    // ---- Sin iluminación ----
    if (mat > 19.5) {
        vec2 q = nrm.xy;
        float r = length(q);
        if (mat < 20.5) {
            gl_FragColor = vec4(sky(normalize(v)), 0.5);
            return;
        }
        if (mat < 21.5) {
            // Humo de incendio: coliflor de bordes netos, luz por arriba
            float n = noise(vec3(q * 2.2, nrm.z * 40.0 + Time * 0.12)) * 0.6 + noise(vec3(q * 5.0, nrm.z * 40.0)) * 0.3;
            float a = smoothstep(0.0, 0.16, 1.0 - r - n * 0.62);
            if (a < 0.02) discard;
            float l = q.y * 0.5 - q.x * 0.35 + n * 0.9;
            vec3 c = base * mix(0.62, 1.0, smoothstep(0.12, 0.2, l)) * mix(1.0, 1.35, smoothstep(0.52, 0.6, l));
            gl_FragColor = vec4(c, a * color.a);
            return;
        }
        if (mat < 22.5) {
            gl_FragColor = color;
            return;
        }
        if (mat < 23.5) {
            gl_FragColor = vec4(base, color.a * (1.0 - smoothstep(0.35, 0.9, r)));
            return;
        }
        if (mat < 24.5) {
            float a = (1.0 - smoothstep(0.3, 1.0, r)) * color.a;
            if (a < 0.01) discard;
            gl_FragColor = vec4(base * (0.85 + 0.25 * (q.y * 0.5 + 0.5)), a);
            return;
        }
        // Llama: lengua que sube, en tres tonos planos
        float n = noise(vec3(q.x * 2.5, q.y * 1.8 - Time * 3.2, nrm.z * 30.0));
        float w = (1.0 - q.y) * 0.5;
        float f = 1.0 - abs(q.x + (n - 0.5) * 0.7 * (q.y + 1.0)) / (0.15 + 0.75 * w) - max(-q.y - 0.6, 0.0) * 2.0 - n * 0.55 * (q.y * 0.5 + 0.5);
        if (f < 0.08 || q.y > 0.97) discard;
        vec3 c = mix(vec3(0.86, 0.26, 0.08), vec3(1.0, 0.56, 0.14), smoothstep(0.22, 0.28, f));
        c = mix(c, vec3(1.0, 0.88, 0.48), smoothstep(0.5, 0.56, f));
        gl_FragColor = vec4(c, color.a);
        return;
    }
#endif

    vec3 n = normalize(nrm.xyz);
    float id = color.a;
    // ---- Textura pintada de cada material ----
    vec3 an = abs(n);
    vec2 wall = vec2(an.x > an.z ? p.z : p.x, -p.y);
    vec2 q = an.y > 0.7 ? p.xz : wall;
    float ao = info.x;
#ifdef LEAF
    base *= leaf.rgb;
#else
    if (mat < 0.5) {
    } else if (mat < 1.5) {
        // Suelo: tierra, adoquín y hierba con bordes irregulares
        vec3 t = texture2D(Dirt, p.xz / 4.0).rgb;
        // El borde irregular solo se calcula donde lo hay: fuera de estos márgenes no cambia nada
        float e = 0.0;
        if (abs(base.r - 0.5) < 0.40 || abs(base.g - 0.5) < 0.45) e = noise(p * 1.7) * 0.6 + noise(p * 5.0) * 0.4 - 0.5;
        vec3 cob = texture2D(Cobble, p.xz / 2.7).rgb;
        t = mix(t, cob, smoothstep(0.46, 0.54, base.r + e * 0.7));
        t = mix(t, texture2D(Grass, p.xz / 5.0).rgb, smoothstep(0.46, 0.54, base.g + e * 0.8));
        base = t * base.b;
        // Manchas grandes, para que no se note la repetición
        base *= 0.9 + 0.2 * smoothstep(0.4, 0.6, noise(p * 0.23));
        id = 0.42;
    } else if (mat < 2.5) {
        base *= texture2D(Plaster, q / 4.6 + floor(p.y / 9.2) * 0.37).rgb;
        if (p.y < 1.3) base *= mix(vec3(0.74, 0.70, 0.68), vec3(1.0), smoothstep(0.0, 1.0, p.y + noise(p * 1.8) * 0.8 - 0.3));
    } else if (mat < 3.5) {
        base *= texture2D(Ashlar, q / 4.0).rgb;
        if (p.y < 1.2) base *= mix(vec3(0.72, 0.72, 0.66), vec3(1.0), smoothstep(-0.2, 0.9, p.y + noise(p * 1.8) * 0.7 - 0.2));
    } else if (mat < 4.5) {
        base *= texture2D(Stone, q / 3.0).rgb;
    } else if (mat < 5.5) {
        vec2 h = normalize(n.xz + 1e-4);
        base *= texture2D(Slate, vec2(p.x * h.y - p.z * h.x, -p.y / max(length(n.xz), 0.25)) / 3.2).rgb;
    } else if (mat < 6.5) {
        base *= texture2D(Wood, (an.y > 0.7 ? p.xz : wall.xy) / 1.7).rgb;
    } else if (mat < 7.5) {
        base *= 0.8 + 0.4 * smoothstep(0.4, 0.55, noise(p * 3.0));
    } else if (mat < 8.5) {
    } else if (mat < 9.5) {
    } else if (mat < 10.5) {
        base *= texture2D(Dirt, q / 4.0).rgb;
    } else if (mat < 11.5) {
        base = mix(base, vec3(0.42, 0.27, 0.18), smoothstep(0.62, 0.68, noise(p * 2.6)) * 0.35);
        base *= 1.0 + 0.08 * smoothstep(0.5, 0.56, noise(p * 6.0));
    } else if (mat < 12.5) {
        base *= 0.82 + 0.3 * smoothstep(0.35, 0.65, noise(vec3(p.x * 4.0, p.y * 24.0, p.z * 4.0)));
    } else if (mat < 13.5) {
        base *= 0.92 + 0.16 * step(0.5, noise(p * 9.0));
#ifndef STATIC
    } else if (mat < 14.5) {
        vec4 t = texture2D(Atlas, uv);
        if (t.a < 0.5) discard;
        base *= t.rgb;
    } else if (mat > 17.5) {
        vec2 st = vec2(info.x, nrm.w);
        base = mat > 18.5 ? texture2D(Weapon, st).rgb : texture2D(Soldier, st).rgb;
        ao = 0.9;
        if (color.g > 0.5) {
            // Zombi: carne verdosa, ropa podrida y sangre seca
            float l = dot(base, vec3(0.35, 0.5, 0.15));
            base = mix(base, l * vec3(0.98, 1.06, 0.78), 0.72);
            base = mix(base, vec3(0.33, 0.12, 0.09), 0.85 * smoothstep(0.76, 0.78, noise(vec3(nrm.w, info.x, 0.3) * 90.0)));
        }
    } else if (mat > 16.5) {
        base *= texture2D(Wood, vec2(nrm.w, info.x)).rgb * 1.25;
        ao = 0.9;
#endif
    } else if (mat < 15.5) {
        // Agua: reflejo del cielo y de las fachadas en franjas pintadas
        vec3 d = normalize(v);
        float w = noise(vec3(p.x * 0.9, p.z * 2.6, Time * 0.35));
        float f = pow(1.0 - max(-d.y, 0.0), 3.0);
        vec3 refl = sky(normalize(vec3(d.x + (w - 0.5) * 0.12, abs(d.y) + 0.08, d.z)));
        vec3 c = mix(base, refl * 0.85, 0.25 + 0.6 * f);
        c = mix(c, vec3(0.93, 0.95, 0.96), smoothstep(0.74, 0.78, w) * 0.45);
        c *= 0.62 + 0.38 * shadow(p, n);
        gl_FragColor = vec4(c, 0.2);
        return;
    }
#endif

    // Nieve en lo que mira hacia arriba, menos bajo techo
    if (Mood.z > 0.5 && mat > 1.5 && mat < 14.5) {
        float up = mat > 13.5 ? n.y * 0.8 : n.y;
        float lay = smoothstep(0.46, 0.54, up + (noise(p * 2.3) - 0.5) * 0.35) * smoothstep(0.50, 0.58, ao + (noise(p * 1.1) - 0.5) * 0.15);
        base = mix(base, vec3(0.93, 0.95, 0.99), lay);
    }

    // ---- Luz de ilustración: sol dorado, sombra azul violácea ----
    float ndl = dot(n, SunDir);
    if (mat > 13.5 && mat < 14.5) ndl = ndl * 0.6 + 0.35;
    float band = smoothstep(0.02, 0.14, ndl) * (0.80 + 0.20 * smoothstep(0.35, 0.5, ndl));
    float direct = band * (mat > 17.5 ? color.r : mat > 16.5 ? 1.0 : nrm.w);
    if (direct > 0.0) direct *= shadow(p, n);
    vec3 sun = mix(vec3(1.12, 1.02, 0.89), vec3(1.20, 0.90, 0.70), Mood.x);
    sun = mix(sun, vec3(1.04, 1.04, 1.06), Mood.y);
    vec3 shade = mix(vec3(0.50, 0.46, 0.50), vec3(0.56, 0.56, 0.67), 0.5 + 0.5 * n.y);
    shade *= mix(vec3(1.0), vec3(0.92, 0.88, 1.08), Mood.x) * mix(vec3(1.0), vec3(1.10, 1.18, 1.22), Mood.y);
    // Los soldados se leen bien también a la sombra
    if (mat > 17.5) {
        shade *= 1.38;
        sun *= 1.1;
    }
    // Rincones: la oclusión se oscurece en dos escalones
    float occ = 0.62 + 0.38 * smoothstep(0.3, 0.85, ao);
    vec3 c = base * mix(shade * occ, sun, direct);
    c += base * vec3(0.10, 0.07, 0.03) * (1.0 - direct) * max(-n.y * 0.5 + 0.5, 0.0) * ao;

    float d = length(v);
    vec3 vd = v / max(d, 0.001);
    if (mat > 10.5 && mat < 11.5 || mat > 15.5 && mat < 17.5) {
        float k = mat > 16.5 ? 0.35 : 1.0;
        vec3 h = normalize(SunDir - vd);
        c += vec3(0.9, 0.88, 0.82) * smoothstep(0.90, 0.93, dot(n, h)) * 0.22 * k * (0.35 + 0.65 * direct);
        float rim = 1.0 - max(dot(n, -vd), 0.0);
        c += vec3(0.30, 0.33, 0.40) * smoothstep(0.66, 0.72, rim) * 0.35 * k;
    }

    // Aceros y maderas de las armas: reflejo del cielo en el lomo y un brillo
    // alargado, como en las láminas (las primeras franjas de materiales.png)
    if (mat > 18.5) {
        float k = nrm.w < 0.1406 ? 1.0 : nrm.w < 0.1875 ? 0.0 : nrm.w < 0.375 ? 0.22 : 0.0;
        vec3 h = normalize(SunDir - vd);
        // A la sombra también se lee el volumen: medio tono hacia el cielo
        float side = dot(n, normalize(vec3(-SunDir.z * 0.4, 0.8, SunDir.x * 0.4) - vd * 0.6));
        c *= mix(0.80 + 0.34 * smoothstep(0.30, 0.42, side) + 0.16 * smoothstep(0.72, 0.80, side), 1.0, direct * 0.7);
        c += vec3(0.42, 0.43, 0.46) * smoothstep(0.86, 0.96, side) * 0.34 * k;
        c += vec3(0.90, 0.85, 0.75) * smoothstep(0.93, 0.965, dot(n, h)) * 0.30 * k * (0.25 + 0.75 * direct);
    }

    // ---- Perspectiva aérea: polvo y calima ----
    float fog = 1.0 - exp(-pow(d * 0.0046, 1.25));
    float glare = max(dot(vd, SunDir), 0.0);
    vec3 haze = mix(vec3(0.74, 0.80, 0.88), vec3(0.95, 0.86, 0.72), glare * glare * glare * 0.6);
    if (Mood.x > 0.0) haze = mix(haze, mix(vec3(0.72, 0.64, 0.76), vec3(1.0, 0.76, 0.58), glare * glare), Mood.x);
    haze = mix(haze, vec3(0.74, 0.79, 0.85), Mood.y);
    fog *= 1.0 + 0.7 * Mood.y;
    c = mix(c, haze, clamp(fog, 0.0, 0.82));
    // De lejos la tinta se desvanece
    gl_FragColor = vec4(c, mix(id, 0.5, smoothstep(8.0, 95.0, d) * 0.9));
}
"#;

/// Profundidad vista desde el sol (se dibuja una vez, al arrancar).
pub const SHADOW_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec4 normal;
attribute vec4 texcoord;
attribute vec4 color0;
varying highp float z;
varying highp vec2 uv;
varying mediump float mat;
uniform mat4 ViewProj;
void main() {
    gl_Position = ViewProj * vec4(position, 1.0);
    z = gl_Position.z * 0.5 + 0.5;
    uv = texcoord.xy / 65535.0;
    mat = normal.w;
}
"#;

pub const SHADOW_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp float z;
varying highp vec2 uv;
varying mediump float mat;
uniform sampler2D Atlas;
void main() {
    if (mat > 14.5) discard;
    if (mat > 13.5 && texture2D(Atlas, uv).a < 0.5) discard;
    vec3 e = fract(z * vec3(1.0, 255.0, 65025.0));
    e.xy -= e.yz / 255.0;
    gl_FragColor = vec4(e, 1.0);
}
"#;

/// Pasada final: tinta donde cambia el número de pieza, y color.
pub const SCREEN_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying mediump vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

pub const INK_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying mediump vec2 uv;
uniform sampler2D Texture;
uniform vec2 Texel;
uniform float Ink;
void main() {
    vec4 t = texture2D(Texture, uv);
    vec3 c = t.rgb;
    vec2 o = Texel * 0.75;
    float a = texture2D(Texture, uv + o).a - texture2D(Texture, uv - o).a;
    float b = texture2D(Texture, uv + vec2(o.x, -o.y)).a - texture2D(Texture, uv + vec2(-o.x, o.y)).a;
    float e = smoothstep(0.025, 0.16, abs(a) + abs(b)) * Ink;
    c = mix(c, c * vec3(0.30, 0.24, 0.24), e * 0.88);
    // Etalonaje: contraste suave, luces cálidas
    c = clamp(c, 0.0, 1.0);
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.28);
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(l), c, 1.08);
    vec2 q = uv - 0.5;
    c *= 1.0 - dot(q, q) * 0.28;
    gl_FragColor = vec4(c, 1.0);
}
"#;

/// Modelos de artista (glTF): textura pintada con sombreado de anime.
/// Dos bandas de luz con el borde nítido, sombras azuladas, un brillo
/// pequeño y un filo de luz en el contorno. Con `Thick > 0` el mismo
/// programa dibuja el contorno de tinta: la malla se engorda a lo largo de
/// la normal (tanto más cuanto más lejos, para que la línea mida lo mismo en
/// pantalla) y solo se ven sus caras traseras.
///   color    → color del vértice por el del material
///   normal   → normal (xyz) y luz solar en ese punto (w)
///   texcoord → coordenadas de la textura
pub const ART_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

varying lowp vec4 color;
varying highp vec3 wpos;
varying mediump vec4 nrm;
varying mediump vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;
uniform highp vec3 CamPos;
uniform highp float Thick;

void main() {
    vec3 p = position;
    if (Thick > 0.0) {
        float d = length(p - CamPos);
        p += normal.xyz * clamp(d * 0.0034, 0.004, 0.14) * Thick;
    }
    vec4 w = Model * vec4(p, 1.0);
    gl_Position = Projection * w;
    wpos = w.xyz;
    color = color0 / 255.0;
    nrm = normal;
    uv = texcoord;
}
"#;

pub const ART_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

varying lowp vec4 color;
varying highp vec3 wpos;
varying mediump vec4 nrm;
varying mediump vec2 uv;

uniform sampler2D Texture;
uniform vec3 SunDir;
uniform highp vec3 CamPos;
uniform highp float Thick;
uniform float Cut;

vec3 sky(vec3 d) {
    float h = d.y;
    vec3 zenith = vec3(0.22, 0.48, 0.86);
    vec3 horizon = vec3(0.80, 0.89, 0.95);
    vec3 c = mix(horizon, zenith, pow(clamp(h, 0.0, 1.0), 0.5));
    float s = max(dot(d, SunDir), 0.0);
    c = mix(c, vec3(1.0, 0.93, 0.78), pow(s, 6.0) * 0.35);
    return c;
}

void main() {
    vec4 t = texture2D(Texture, uv) * color;
    if (t.a < Cut) {
        discard;
    }
    vec3 base = t.rgb;
    vec3 v = wpos - CamPos;
    float d = length(v);
    vec3 vd = v / max(d, 0.001);
    float fog = clamp(1.0 - exp(-pow(d * 0.0042, 1.35)), 0.0, 0.9);
    vec3 haze = sky(normalize(vec3(vd.x, max(vd.y, 0.02) * 0.5, vd.z)));

    if (Thick > 0.0) {
        // Tinta: oscura y cálida, del color de lo que rodea
        vec3 ink = base * vec3(0.30, 0.25, 0.24) + vec3(0.035, 0.03, 0.035);
        gl_FragColor = vec4(mix(ink, haze, fog * 0.85), 1.0);
        return;
    }

    vec3 n = normalize(nrm.xyz);
    if (!gl_FrontFacing) {
        n = -n;
    }
    float sunv = nrm.w;
    float ndl = dot(n, SunDir);
    // Dos bandas: luz y sombra, con un escalón intermedio dentro de la sombra
    float lit = smoothstep(0.0, 0.07, ndl) * sunv;
    float mid = smoothstep(-0.42, -0.32, ndl);
    vec3 sunCol = vec3(1.0, 0.94, 0.82) * 1.07;
    vec3 shade = mix(vec3(0.50, 0.53, 0.72), vec3(0.62, 0.65, 0.82), mid);
    // El cielo aclara un poco lo que mira hacia arriba
    shade *= 0.92 + 0.12 * clamp(n.y, 0.0, 1.0);
    vec3 c = base * mix(shade, sunCol, lit);
    // Brillo pequeño y recortado
    vec3 h = normalize(SunDir - vd);
    c += vec3(1.0, 0.96, 0.86) * smoothstep(0.93, 0.955, dot(n, h)) * lit * 0.14;
    // Filo de luz en el contorno
    float rim = smoothstep(0.64, 0.74, 1.0 - max(dot(n, -vd), 0.0));
    c += base * sunCol * rim * (0.12 + 0.2 * lit);

    gl_FragColor = vec4(mix(c, haze, fog), t.a);
}
"#;

/// Visión herida: la imagen se emborrona y pierde color según `Strength`.
pub const HURT_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying mediump vec2 uv;
uniform sampler2D Texture;
uniform vec2 Texel;
uniform float Strength;

void main() {
    vec2 c = uv - 0.5;
    // Más borroso hacia los bordes
    float edge = clamp(length(c) * 1.6, 0.0, 1.0);
    float r = Strength * (2.0 + 6.0 * edge);
    vec3 acc = vec3(0.0);
    float w = 0.0;
    for (int y = -2; y <= 2; y++) {
        for (int x = -2; x <= 2; x++) {
            vec2 o = vec2(float(x), float(y));
            float k = exp(-dot(o, o) * 0.35);
            acc += texture2D(Texture, uv + o * Texel * r).rgb * k;
            w += k;
        }
    }
    vec3 col = acc / w;
    float grey = dot(col, vec3(0.3, 0.59, 0.11));
    col = mix(col, vec3(grey) * vec3(1.05, 0.92, 0.9), Strength * 0.6);
    gl_FragColor = vec4(col, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// En Mac no enlaza un sombreador si las dos mitades declaran la misma variable
    /// con otra precisión, así que las compartidas la llevan escrita.
    #[test]
    fn las_variables_compartidas_llevan_la_misma_precision() {
        let uniforms = |s: &str| -> Vec<(String, String)> {
            let lines = s.lines().filter_map(|l| l.trim().strip_prefix("uniform ")?.strip_suffix(';').map(str::to_owned));
            lines.filter_map(|l| l.rsplit_once(' ').map(|(kind, name)| (name.to_owned(), kind.to_owned()))).collect()
        };
        for (vs, fs) in [
            (VERTEX, FRAGMENT),
            (STATIC_VERTEX, FRAGMENT),
            (SHADOW_VERTEX, SHADOW_FRAGMENT),
            (SCREEN_VERTEX, INK_FRAGMENT),
            (SCREEN_VERTEX, HURT_FRAGMENT),
            (ART_VERTEX, ART_FRAGMENT),
        ] {
            for (name, kind) in uniforms(vs) {
                let Some((_, other)) = uniforms(fs).into_iter().find(|u| u.0 == name) else { continue };
                assert!(kind == other && kind.starts_with("highp"), "{name}: «{kind}» y «{other}»");
            }
        }
    }
}
