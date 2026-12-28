//! Geometría generada por código: las piezas básicas, los personajes, las
//! armas y los objetos. El escenario fijo está en `pueblo`.
//!
//! Es Rust puro. Cada vértice lleva su color base, su normal, el material
//! (que el sombreador usa para elegir la textura), el sol y el cielo que ve, y
//! un número de pieza: donde cambia, el sombreador final traza tinta.

use crate::math::*;
use crate::world::Aabb;
use std::f32::consts::TAU;
use std::sync::OnceLock;

pub type Col = [f32; 4];

/// Identificadores de material (los interpreta el sombreador).
pub mod m {
    pub const PLAIN: f32 = 0.0;
    /// Suelo: el color dice cuánto hay de adoquín (r) y de hierba (g)
    pub const GROUND: f32 = 1.0;
    pub const PLASTER: f32 = 2.0;
    pub const ASHLAR: f32 = 3.0;
    pub const STONE: f32 = 4.0;
    pub const ROOF: f32 = 5.0;
    pub const WOOD: f32 = 6.0;
    pub const LEAVES: f32 = 7.0;
    pub const CLOTH: f32 = 8.0;
    /// Corteza de árbol
    pub const BARK: f32 = 9.0;
    pub const DIRT: f32 = 10.0;
    pub const METAL: f32 = 11.0;
    pub const HAY: f32 = 12.0;
    /// Cascote suelto
    pub const CHUNK: f32 = 13.0;
    /// Recorte del atlas, con transparencia
    pub const CARD: f32 = 14.0;
    pub const WATER: f32 = 15.0;
    /// Acero y madera de las armas (su textura se mueve con ellas)
    pub const GUN: f32 = 16.0;
    pub const GUNWOOD: f32 = 17.0;
    /// Soldados: textura propia (u en `ao`, v en `sun`) y el sol en el rojo
    pub const SOLDIER: f32 = 18.0;
    /// Armas dibujadas: como los soldados, con su propia textura
    pub const WEAPON: f32 = 19.0;
    /// Sin iluminación: cielo, humo, destellos, sombras de contacto.
    pub const SKY: f32 = 20.0;
    /// Humo espeso de incendio
    pub const SMOKE: f32 = 21.0;
    pub const GLOW: f32 = 22.0;
    pub const BLOB: f32 = 23.0;
    pub const SOFT: f32 = 24.0;
    pub const FLAME: f32 = 25.0;
    /// Sacos terreros de cerca y de lejos: `render` sube los dos como `CLOTH` y dibuja uno
    pub const SACK: f32 = 30.0;
    pub const SACK_FAR: f32 = 31.0;
}

/// Dirección hacia el sol: tarde de verano, luz baja y cálida.
pub fn sun_dir() -> V3 {
    v3(-0.52, 0.5, 0.69).norm()
}

pub const IDENT: [V3; 3] = [V3::X, V3::UP, V3::Z];

#[derive(Clone, Copy, Debug)]
pub struct Vtx {
    pub p: V3,
    /// Normal (en los billboards: coordenadas locales y un parámetro).
    pub n: V3,
    pub c: Col,
    pub sun: f32,
    pub ao: f32,
    pub m: f32,
    /// Coordenadas del atlas (solo en el escenario fijo)
    pub uv: [f32; 2],
}

pub struct Geo {
    pub v: Vec<Vtx>,
    pub i: Vec<u32>,
    /// Material y luz solar que se aplican a lo que se añada a continuación.
    pub mat: f32,
    pub sun: f32,
    /// Número de pieza (0..1): el contorno de tinta sale donde cambia
    pub id: f32,
    /// Cada primitiva estrena número
    pub auto: bool,
    /// Detalle de soldados y armas: 0 entero, y cada vez menos (`figura::LODS`)
    pub lod: usize,
}

impl Default for Geo {
    fn default() -> Self {
        Self::new()
    }
}

pub fn shade(c: Col, k: f32) -> Col {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

type Mesh3 = (Vec<V3>, Vec<[u32; 3]>);

fn subdivide(vs: &mut Vec<V3>, fs: &[[u32; 3]]) -> Vec<[u32; 3]> {
    let mut cache = std::collections::HashMap::new();
    let mut mid = |a: u32, b: u32, vs: &mut Vec<V3>| -> u32 {
        let key = (a.min(b), a.max(b));
        *cache.entry(key).or_insert_with(|| {
            vs.push(((vs[a as usize] + vs[b as usize]) * 0.5).norm());
            (vs.len() - 1) as u32
        })
    };
    let mut out = Vec::new();
    for f in fs {
        let a = mid(f[0], f[1], vs);
        let b = mid(f[1], f[2], vs);
        let c = mid(f[2], f[0], vs);
        out.push([f[0], a, c]);
        out.push([f[1], b, a]);
        out.push([f[2], c, b]);
        out.push([a, b, c]);
    }
    out
}

fn icosphere(level: usize) -> Mesh3 {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut vs: Vec<V3> = [
        (-1.0, t, 0.0),
        (1.0, t, 0.0),
        (-1.0, -t, 0.0),
        (1.0, -t, 0.0),
        (0.0, -1.0, t),
        (0.0, 1.0, t),
        (0.0, -1.0, -t),
        (0.0, 1.0, -t),
        (t, 0.0, -1.0),
        (t, 0.0, 1.0),
        (-t, 0.0, -1.0),
        (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| v3(x, y, z).norm())
    .collect();
    let mut fs: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..level {
        fs = subdivide(&mut vs, &fs);
    }
    (vs, fs)
}

/// Esfera unitaria: nivel 1 (80 triángulos) o 2 (320, más suave).
fn unit_sphere(level: usize) -> &'static Mesh3 {
    static S1: OnceLock<Mesh3> = OnceLock::new();
    static S2: OnceLock<Mesh3> = OnceLock::new();
    if level >= 2 {
        S2.get_or_init(|| icosphere(2))
    } else {
        S1.get_or_init(|| icosphere(1))
    }
}

/// Ruido de valor 3D suave en [0, 1).
pub fn noise3(p: V3) -> f32 {
    let (ix, iy, iz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (fx, fy, fz) = (p.x - ix, p.y - iy, p.z - iz);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy, sz) = (s(fx), s(fy), s(fz));
    let h = |dx: f32, dy: f32, dz: f32| hash3(v3(ix + dx, iy + dy, iz + dz) * 0.917);
    let a = lerp(lerp(h(0., 0., 0.), h(1., 0., 0.), sx), lerp(h(0., 1., 0.), h(1., 1., 0.), sx), sy);
    let b = lerp(lerp(h(0., 0., 1.), h(1., 0., 1.), sx), lerp(h(0., 1., 1.), h(1., 1., 1.), sx), sy);
    lerp(a, b, sz)
}

/// Desplazamiento suave que depende solo de la posición: aplicado a todos
/// los vértices, curva paredes y tejados sin abrir grietas entre caras.
pub fn wobble(p: V3, amp: f32) -> V3 {
    let q = p * 0.32;
    v3(noise3(q) - 0.5, noise3(q + v3(17.3, 5.1, 9.7)) - 0.5, noise3(q + v3(3.7, 23.9, 31.1)) - 0.5) * (2.0 * amp)
}

/// Triángulos de un polígono simple recorrido en sentido antihorario.
fn ear_clip(p: &[(f32, f32)]) -> Vec<[usize; 3]> {
    let cross = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut ids: Vec<usize> = (0..p.len()).collect();
    let mut out = Vec::new();
    while ids.len() > 3 {
        let n = ids.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ids[(i + n - 1) % n], ids[i], ids[(i + 1) % n]);
            cross(p[a], p[b], p[c]) > 0.0
                && ids.iter().all(|&q| q == a || q == b || q == c || cross(p[a], p[b], p[q]) < 0.0 || cross(p[b], p[c], p[q]) < 0.0 || cross(p[c], p[a], p[q]) < 0.0)
        });
        let i = ear.unwrap_or(0);
        out.push([ids[(i + n - 1) % n], ids[i], ids[(i + 1) % n]]);
        ids.remove(i);
    }
    out.push([ids[0], ids[1], ids[2]]);
    out
}

impl Geo {
    pub fn new() -> Geo {
        Geo { v: Vec::with_capacity(4096), i: Vec::with_capacity(8192), mat: m::PLAIN, sun: 1.0, id: 0.1, auto: true, lod: 0 }
    }
    pub fn clear(&mut self) {
        self.v.clear();
        self.i.clear();
        self.mat = m::PLAIN;
        self.sun = 1.0;
        self.id = 0.1;
        self.auto = true;
        self.lod = 0;
    }
    pub fn tris(&self) -> usize {
        self.i.len() / 3
    }
    pub fn set(&mut self, mat: f32) -> &mut Geo {
        self.mat = mat;
        self
    }
    /// Estrena número de pieza (salvo con `auto` apagado).
    pub fn next_id(&mut self) {
        if self.auto {
            self.id = (self.id + 0.618).fract();
        }
    }
    /// Vértice con el color tal cual (sin poner el número de pieza en el alfa).
    pub fn push(&mut self, p: V3, n: V3, c: Col) -> u32 {
        self.v.push(Vtx { p, n, c, sun: self.sun, ao: 1.0, m: self.mat, uv: [0.0; 2] });
        (self.v.len() - 1) as u32
    }
    fn vert(&mut self, p: V3, n: V3, c: Col) -> u32 {
        let c = if self.mat < m::SKY { [c[0], c[1], c[2], self.id] } else { c };
        self.push(p, n, c)
    }

    /// Rectángulo suelto: centro y semiejes.
    pub fn quad(&mut self, c: V3, eu: V3, ev: V3, n: V3, col: Col) {
        self.next_id();
        self.quad_n([c - eu - ev, c + eu - ev, c + eu + ev, c - eu + ev], n, col);
    }

    /// Rectángulo con un recorte del atlas.
    pub fn card(&mut self, c: V3, eu: V3, ev: V3, n: V3, uv: [f32; 4], col: Col) {
        let b = self.v.len();
        self.quad(c, eu, ev, n, col);
        for (k, t) in [[uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]], [uv[0], uv[1]]].into_iter().enumerate() {
            self.v[b + k].uv = t;
        }
    }

    /// Ramillete de copa: el sombreador lo planta de cara a quien mira, así nunca se ve de canto.
    /// El medio lado viaja, en negativo, donde los demás llevan el sol.
    pub fn sprig(&mut self, c: V3, half: f32, n: V3, uv: [f32; 4], col: Col) {
        let b = self.v.len();
        self.card(c, V3::ZERO, V3::ZERO, n, uv, col);
        for v in &mut self.v[b..] {
            v.sun = -half;
        }
    }

    /// Prisma a partir de un perfil (adelante, arriba), con los cantos
    /// biselados. `ax` = [derecha, arriba, adelante]; `hw` es medio grosor.
    pub fn extrude(&mut self, o: V3, ax: [V3; 3], profile: &[(f32, f32)], hw: f32, bevel: f32, col: Col) {
        self.next_id();
        // Los cantos del acero, gastados y claros, como en las láminas
        let worn = if self.mat == m::GUN { shade(col, 1.55) } else { col };
        let n = profile.len();
        let area: f32 = (0..n).map(|i| { let (a, b) = (profile[i], profile[(i + 1) % n]); a.0 * b.1 - b.0 * a.1 }).sum();
        let mut pr: Vec<(f32, f32)> = profile.to_vec();
        if area < 0.0 {
            pr.reverse();
        }
        // Perfil encogido para la cara plana
        let inner: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let (a, b, c) = (pr[(i + n - 1) % n], pr[i], pr[(i + 1) % n]);
                let nrm = |p: (f32, f32), q: (f32, f32)| { let (dx, dy) = (q.0 - p.0, q.1 - p.1); let l = dx.hypot(dy).max(1e-6); (-dy / l, dx / l) };
                let (n0, n1) = (nrm(a, b), nrm(b, c));
                let (mx, my) = (n0.0 + n1.0, n0.1 + n1.1);
                let k = bevel * 2.0 / (mx * mx + my * my).max(0.6);
                (b.0 + mx * k, b.1 + my * k)
            })
            .collect();
        let at = |p: (f32, f32), x: f32| o + ax[2] * p.0 + ax[1] * p.1 + ax[0] * x;
        let tris = ear_clip(&inner);
        for s in [-1.0f32, 1.0] {
            let nn = ax[0] * s;
            for t in &tris {
                self.tri_n(at(inner[t[0]], hw * s), at(inner[t[1]], hw * s), at(inner[t[2]], hw * s), nn, col);
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let e = (at(pr[j], 0.0) - at(pr[i], 0.0)).norm();
                let out = e.cross(ax[0]).norm();
                let out = if out.dot(at(pr[i], 0.0) - at(inner[i], 0.0)) < 0.0 { -out } else { out };
                let edge = hw - bevel;
                self.quad_n([at(inner[i], hw * s), at(inner[j], hw * s), at(pr[j], edge * s), at(pr[i], edge * s)], (nn + out).norm(), worn);
                if s > 0.0 {
                    self.quad_n([at(pr[i], -edge), at(pr[j], -edge), at(pr[j], edge), at(pr[i], edge)], out, col);
                }
            }
        }
    }

    pub fn tri_n(&mut self, a: V3, b: V3, c: V3, n: V3, col: Col) {
        let i0 = self.vert(a, n, col);
        let i1 = self.vert(b, n, col);
        let i2 = self.vert(c, n, col);
        self.i.extend_from_slice(&[i0, i1, i2]);
    }

    /// Triángulo con normal calculada; `up` orienta la normal hacia ese lado.
    pub fn tri(&mut self, a: V3, b: V3, c: V3, toward: V3, col: Col) {
        let mut n = (b - a).cross(c - a).norm();
        if n.dot(toward) < 0.0 {
            n = -n;
        }
        self.tri_n(a, b, c, n, col);
    }

    pub fn quad_n(&mut self, q: [V3; 4], n: V3, col: Col) {
        let b = self.v.len() as u32;
        for p in q {
            self.vert(p, n, col);
        }
        self.i.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    /// Cuadrilátero subdividido en `nu` x `nv` celdas (para que la luz
    /// precalculada tenga detalle en superficies grandes).
    #[allow(clippy::too_many_arguments)]
    pub fn quad_grid(&mut self, o: V3, eu: V3, ev: V3, n: V3, col: Col, nu: usize, nv: usize) {
        self.next_id();
        let b = self.v.len() as u32;
        for j in 0..=nv {
            for i in 0..=nu {
                let p = o + eu * (i as f32 / nu as f32) + ev * (j as f32 / nv as f32);
                self.vert(p, n, col);
            }
        }
        let w = (nu + 1) as u32;
        for j in 0..nv as u32 {
            for i in 0..nu as u32 {
                let a = b + j * w + i;
                self.i.extend_from_slice(&[a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
    }

    /// Caja orientada: centro, ejes (derecha, arriba, adelante) y semitamaños.
    pub fn obox(&mut self, c: V3, ax: [V3; 3], h: [f32; 3], col: Col) {
        self.obox_sub(c, ax, h, col, 0.0);
    }

    /// Caja orientada con caras subdivididas en una cuadrícula global de
    /// `cell` metros: las cajas vecinas comparten los cortes y, al curvarse,
    /// no se abren rendijas entre ellas.
    pub fn obox_sub(&mut self, c: V3, ax: [V3; 3], h: [f32; 3], col: Col, cell: f32) {
        self.obox_sub_ex(c, ax, h, col, cell, &[Vec::new(), Vec::new(), Vec::new()]);
    }

    /// Como `obox_sub`, cortando además por las coordenadas `extra` de cada
    /// eje (los bordes de las cajas vecinas, para no dejar uniones en T).
    pub fn obox_sub_ex(&mut self, c: V3, ax: [V3; 3], h: [f32; 3], col: Col, cell: f32, extra: &[Vec<f32>; 3]) {
        let cuts = |k: usize| -> Vec<f32> {
            let a = c.dot(ax[k]) - h[k];
            let b = c.dot(ax[k]) + h[k];
            let mut pts: Vec<f32> = Vec::new();
            if cell > 0.0 {
                let mut x = (a / cell).floor() * cell + cell;
                while x < b - 0.02 {
                    pts.push(x);
                    x += cell;
                }
            }
            pts.extend(extra[k].iter().copied());
            pts.retain(|&x| x > a + 0.02 && x < b - 0.02);
            pts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            pts.dedup_by(|p, q| (*p - *q).abs() < 0.02);
            let mut out = vec![0.0];
            out.extend(pts.iter().map(|&x| (x - a) / (b - a)));
            out.push(1.0);
            out
        };
        let all = [cuts(0), cuts(1), cuts(2)];
        for k in 0..3 {
            let (ui, vi) = ((k + 1) % 3, (k + 2) % 3);
            let n = ax[k];
            let eu = ax[ui] * (2.0 * h[ui]);
            let ev = ax[vi] * (2.0 * h[vi]);
            for s in [1.0f32, -1.0] {
                let o = c + n * (h[k] * s) - eu * 0.5 - ev * 0.5;
                self.next_id();
                self.quad_cuts(o, eu, ev, n * s, col, &all[ui], &all[vi]);
            }
        }
    }

    /// Caja alineada a los ejes con las caras cortadas en coordenadas
    /// absolutas: los vértices compartidos con las cajas vecinas salen
    /// bit a bit iguales, así que al curvarse no se abren rendijas.
    /// Las celdas de cara pegadas a una caja vecina (`touching`) no se
    /// generan: no se ven y competirían en profundidad con la fachada.
    pub fn aabb_sub(&mut self, b: &Aabb, col: Col, cell: f32, extra: &[Vec<f32>; 3], touching: &[Aabb]) {
        let cuts = |k: usize| -> Vec<f32> {
            let (a, z) = (b.min.get(k), b.max.get(k));
            let mut pts: Vec<f32> = Vec::new();
            if cell > 0.0 {
                let mut x = (a / cell).floor() * cell + cell;
                while x < z - 0.02 {
                    pts.push(x);
                    x += cell;
                }
            }
            pts.extend(extra[k].iter().copied());
            pts.retain(|&x| x > a + 0.02 && x < z - 0.02);
            pts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            pts.dedup_by(|p, q| (*p - *q).abs() < 0.02);
            let mut out = vec![a];
            out.extend(pts);
            out.push(z);
            out
        };
        let all = [cuts(0), cuts(1), cuts(2)];
        for k in 0..3 {
            let (ui, vi) = ((k + 1) % 3, (k + 2) % 3);
            for (fixed, sgn) in [(b.max.get(k), 1.0f32), (b.min.get(k), -1.0)] {
                let n = V3::axis(k) * sgn;
                // Las caras del mismo plano comparten número: sin tinta entre bloques contiguos
                self.id = hash3(v3(self.mat, k as f32 + sgn * 0.25, (fixed * 4.0).round()));
                let base = self.v.len() as u32;
                for &cv in &all[vi] {
                    for &cu in &all[ui] {
                        let mut p = V3::ZERO;
                        p.set(k, fixed);
                        p.set(ui, cu);
                        p.set(vi, cv);
                        self.vert(p, n, col);
                    }
                }
                let w = all[ui].len() as u32;
                for j in 0..(all[vi].len() - 1) as u32 {
                    for i in 0..(all[ui].len() - 1) as u32 {
                        let mut c = n * 0.01;
                        c.set(k, fixed + sgn * 0.01);
                        c.set(ui, (all[ui][i as usize] + all[ui][i as usize + 1]) * 0.5);
                        c.set(vi, (all[vi][j as usize] + all[vi][j as usize + 1]) * 0.5);
                        if touching.iter().any(|o| o.contains(c)) {
                            continue;
                        }
                        let a = base + j * w + i;
                        self.i.extend_from_slice(&[a, a + 1, a + w + 1, a, a + w + 1, a + w]);
                    }
                }
            }
        }
    }

    /// Cuadrilátero cortado en las fracciones dadas de cada lado.
    #[allow(clippy::too_many_arguments)]
    pub fn quad_cuts(&mut self, o: V3, eu: V3, ev: V3, n: V3, col: Col, us: &[f32], vs: &[f32]) {
        let b = self.v.len() as u32;
        for &fv in vs {
            for &fu in us {
                self.vert(o + eu * fu + ev * fv, n, col);
            }
        }
        let w = us.len() as u32;
        for j in 0..(vs.len() - 1) as u32 {
            for i in 0..(us.len() - 1) as u32 {
                let a = b + j * w + i;
                self.i.extend_from_slice(&[a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
    }

    pub fn aabb(&mut self, b: &Aabb, col: Col) {
        let s = b.size() * 0.5;
        self.obox(b.center(), IDENT, [s.x, s.y, s.z], col);
    }

    /// Esfera (o elipsoide) de normales suaves.
    pub fn sphere(&mut self, c: V3, r: V3, col: Col) {
        self.sphere_ex(c, r, col, 1, None);
    }

    /// Esfera más redonda (para personajes y primeros planos).
    pub fn sphere_hi(&mut self, c: V3, r: V3, col: Col) {
        self.sphere_ex(c, r, col, 2, None);
    }

    /// Esfera con nivel de detalle y, opcionalmente, normales "compartidas":
    /// se mezclan con la dirección desde `nc.0`, para que un grupo de bolas
    /// se ilumine como un solo volumen esponjoso (copas, setos).
    pub fn sphere_ex(&mut self, c: V3, r: V3, col: Col, level: usize, nc: Option<(V3, f32)>) {
        self.next_id();
        let (vs, fs) = unit_sphere(level);
        let b = self.v.len() as u32;
        for &u in vs {
            let p = c + v3(u.x * r.x, u.y * r.y, u.z * r.z);
            let mut n = v3(u.x / r.x, u.y / r.y, u.z / r.z).norm();
            if let Some((center, k)) = nc {
                n = (n * (1.0 - k) + (p - center).norm() * k).norm();
            }
            self.vert(p, n, col);
        }
        for f in fs {
            self.i.extend_from_slice(&[b + f[0], b + f[1], b + f[2]]);
        }
    }

    /// Cilindro (o tronco de cono) de `a` a `b`, con normales suaves.
    #[allow(clippy::too_many_arguments)]
    pub fn cylinder(&mut self, a: V3, b: V3, r0: f32, r1: f32, sides: usize, col: Col, caps: bool) {
        self.next_id();
        let axis = (b - a).norm();
        let helper = if axis.y.abs() < 0.9 { V3::UP } else { V3::X };
        let u = axis.cross(helper).norm();
        let w = axis.cross(u).norm();
        let base = self.v.len() as u32;
        let slope = (r0 - r1) / (b - a).len().max(1e-4);
        for k in 0..=sides {
            let ang = k as f32 / sides as f32 * TAU;
            let d = u * ang.cos() + w * ang.sin();
            let n = (d + axis * slope).norm();
            self.vert(a + d * r0, n, col);
            self.vert(b + d * r1, n, col);
        }
        for k in 0..sides as u32 {
            let i = base + k * 2;
            self.i.extend_from_slice(&[i, i + 2, i + 3, i, i + 3, i + 1]);
        }
        if caps {
            for (p, r, n) in [(a, r0, -axis), (b, r1, axis)] {
                let c = self.vert(p, n, col);
                let first = self.v.len() as u32;
                for k in 0..=sides {
                    let ang = k as f32 / sides as f32 * TAU;
                    self.vert(p + (u * ang.cos() + w * ang.sin()) * r, n, col);
                }
                for k in 0..sides as u32 {
                    self.i.extend_from_slice(&[c, first + k, first + k + 1]);
                }
            }
        }
    }

    /// Cuadrado orientado a la cámara. En la normal guarda las coordenadas
    /// locales (-1..1) y un parámetro libre para el sombreador.
    pub fn billboard(&mut self, c: V3, right: V3, up: V3, size: f32, col: Col, param: f32) {
        let b = self.v.len() as u32;
        for (u, w) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + right * (u * size) + up * (w * size);
            self.vert(p, v3(u, w, param), col);
        }
        self.i.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    /// Mancha de sombra suave en el suelo, bajo un personaje u objeto.
    pub fn blob_shadow(&mut self, pos: V3, r: f32, alpha: f32) {
        let old = self.mat;
        self.mat = m::BLOB;
        let b = self.v.len() as u32;
        for (u, w) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = v3(pos.x + u * r, pos.y + 0.025, pos.z + w * r);
            self.vert(p, v3(u, w, 0.0), [0.08, 0.10, 0.22, alpha]);
        }
        self.i.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        self.mat = old;
    }
}

// ----------------------------------------------------------------------
// Ruido determinista
// ----------------------------------------------------------------------

fn hash2(x: i32, z: i32) -> f32 {
    hash3(v3(x as f32 * 1.37, 0.73, z as f32 * 0.91))
}

/// Ruido de valor 2D suave en [0, 1).
pub fn noise2(x: f32, z: f32) -> f32 {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let (fx, fz) = (x - x.floor(), z - z.floor());
    let (sx, sz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let a = lerp(hash2(ix, iz), hash2(ix + 1, iz), sx);
    let b = lerp(hash2(ix, iz + 1), hash2(ix + 1, iz + 1), sx);
    lerp(a, b, sz)
}

// ----------------------------------------------------------------------
// Luz precalculada: sombras del sol y oclusión ambiental
// ----------------------------------------------------------------------

/// Ocultadores para los rayos de sombra, con una rejilla 2D que acelera.
pub struct Occluders {
    boxes: Vec<Aabb>,
    spheres: Vec<(V3, f32)>,
    cells: Vec<Vec<u32>>,
    stamp: Vec<u32>,
    ray: u32,
}

const GRID_MIN: f32 = -84.0;
const GRID_CELL: f32 = 4.0;
const GRID_N: usize = 42;

impl Occluders {
    pub fn new(boxes: Vec<Aabb>, spheres: Vec<(V3, f32)>) -> Occluders {
        let mut cells = vec![Vec::new(); GRID_N * GRID_N];
        let n = boxes.len();
        let cell_of = |x: f32| (((x - GRID_MIN) / GRID_CELL).floor() as i32).clamp(0, GRID_N as i32 - 1) as usize;
        let mut put = |id: u32, min: V3, max: V3| {
            for ix in cell_of(min.x)..=cell_of(max.x) {
                for iz in cell_of(min.z)..=cell_of(max.z) {
                    cells[iz * GRID_N + ix].push(id);
                }
            }
        };
        for (i, b) in boxes.iter().enumerate() {
            put(i as u32, b.min, b.max);
        }
        for (i, &(c, r)) in spheres.iter().enumerate() {
            put((n + i) as u32, c - v3(r, r, r), c + v3(r, r, r));
        }
        let total = boxes.len() + spheres.len();
        Occluders { boxes, spheres, cells, stamp: vec![0; total], ray: 0 }
    }

    fn test(&self, id: u32, o: V3, d: V3, max_t: f32) -> bool {
        let id = id as usize;
        if id < self.boxes.len() {
            return self.boxes[id].ray(o, d, max_t).is_some();
        }
        let (c, r) = self.spheres[id - self.boxes.len()];
        let oc = o - c;
        let b = oc.dot(d);
        let cc = oc.dot(oc) - r * r;
        let disc = b * b - cc;
        if disc < 0.0 {
            return false;
        }
        let t = -b - disc.sqrt();
        let t2 = -b + disc.sqrt();
        (t > 0.0 && t < max_t) || (t <= 0.0 && t2 > 0.0)
    }

    /// ¿Hay algo entre `o` y `o + d * max_t`? (`d` normalizado)
    pub fn hit(&mut self, o: V3, d: V3, max_t: f32) -> bool {
        if d.y < -1e-4 && o.y > 0.0 && !(-24.0..-12.0).contains(&o.z) && -o.y / d.y < max_t {
            return true;
        }
        self.ray = self.ray.wrapping_add(1);
        let ray = self.ray;
        let size = GRID_CELL * GRID_N as f32;
        // Recortar el rayo a la rejilla
        let (mut t0, mut t1) = (0.0f32, max_t);
        for (oa, da) in [(o.x, d.x), (o.z, d.z)] {
            if da.abs() < 1e-8 {
                if oa < GRID_MIN || oa > GRID_MIN + size {
                    return false;
                }
            } else {
                let (mut a, mut b) = ((GRID_MIN - oa) / da, (GRID_MIN + size - oa) / da);
                if a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                t0 = t0.max(a);
                t1 = t1.min(b);
            }
        }
        if t0 > t1 {
            return false;
        }
        let p = o + d * t0;
        let mut ix = (((p.x - GRID_MIN) / GRID_CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let mut iz = (((p.z - GRID_MIN) / GRID_CELL).floor() as i32).clamp(0, GRID_N as i32 - 1);
        let step = |dv: f32| if dv > 0.0 { 1 } else { -1 };
        let (sx, sz) = (step(d.x), step(d.z));
        let next = |i: i32, s: i32, ov: f32, dv: f32| {
            if dv.abs() < 1e-8 {
                f32::INFINITY
            } else {
                let edge = GRID_MIN + (i + if s > 0 { 1 } else { 0 }) as f32 * GRID_CELL;
                (edge - ov) / dv
            }
        };
        let mut tx = next(ix, sx, o.x, d.x);
        let mut tz = next(iz, sz, o.z, d.z);
        let dtx = if d.x.abs() < 1e-8 { f32::INFINITY } else { GRID_CELL / d.x.abs() };
        let dtz = if d.z.abs() < 1e-8 { f32::INFINITY } else { GRID_CELL / d.z.abs() };
        loop {
            let cell = iz as usize * GRID_N + ix as usize;
            for k in 0..self.cells[cell].len() {
                let id = self.cells[cell][k];
                if self.stamp[id as usize] == ray {
                    continue;
                }
                self.stamp[id as usize] = ray;
                if self.test(id, o, d, max_t) {
                    return true;
                }
            }
            let t = tx.min(tz);
            if t > t1 || (d.y > 0.0 && o.y + d.y * t > 30.0) {
                return false;
            }
            if tx < tz {
                ix += sx;
                tx += dtx;
            } else {
                iz += sz;
                tz += dtz;
            }
            if ix < 0 || iz < 0 || ix >= GRID_N as i32 || iz >= GRID_N as i32 {
                return false;
            }
        }
    }

    /// Cuánto cielo ve un punto (1 = todo, 0 = encerrado).
    pub fn ao_at(&mut self, p: V3, n: V3) -> f32 {
        let t = if n.y.abs() < 0.9 { V3::UP } else { V3::X };
        let u = n.cross(t).norm();
        let w = n.cross(u);
        let o = p + n * 0.05;
        let mut open = 0.0;
        let dirs = 7;
        for k in 0..dirs {
            let a = k as f32 / dirs as f32 * TAU + 0.4;
            let el = if k % 2 == 0 { 0.35 } else { 0.75 };
            let d = (n * el + (u * a.cos() + w * a.sin()) * (1.0 - el * el).sqrt()).norm();
            if !self.hit(o, d, 2.6) {
                open += 1.0;
            }
        }
        // Mirar también hacia arriba para captar techos y aleros
        if !self.hit(o, (n + V3::UP * 2.0).norm(), 6.0) {
            open += 1.0;
        }
        open / (dirs + 1) as f32
    }
}

/// Divide la geometría en losetas por la posición de cada triángulo.
pub fn split_tiles(g: &Geo, tile: f32) -> Vec<(Aabb, Geo)> {
    use std::collections::HashMap;
    let mut map: HashMap<(i32, i32), (Geo, Vec<u32>)> = HashMap::new();
    for t in g.i.chunks(3) {
        let c = (g.v[t[0] as usize].p + g.v[t[1] as usize].p + g.v[t[2] as usize].p) / 3.0;
        let big = c.x.abs().max(c.z.abs()) > 80.0;
        let size = if big { tile * 5.0 } else { tile };
        let key = ((c.x / size).floor() as i32 + if big { 10_000 } else { 0 }, (c.z / size).floor() as i32);
        let entry = map.entry(key).or_insert_with(|| (Geo::new(), vec![u32::MAX; g.v.len()]));
        let (geo, remap) = entry;
        for &i in t {
            if remap[i as usize] == u32::MAX {
                geo.v.push(g.v[i as usize]);
                remap[i as usize] = (geo.v.len() - 1) as u32;
            }
            geo.i.push(remap[i as usize]);
        }
    }
    let mut out: Vec<(Aabb, Geo)> = map
        .into_values()
        .map(|(geo, _)| {
            let mut min = v3(f32::MAX, f32::MAX, f32::MAX);
            let mut max = v3(f32::MIN, f32::MIN, f32::MIN);
            for vx in &geo.v {
                // Un ramillete ocupa más que su punto (ver `sprig`)
                let r = v3(1.0, 1.0, 1.0) * ((-vx.sun).max(0.0) * 1.42);
                let (a, b) = (vx.p - r, vx.p + r);
                min = v3(min.x.min(a.x), min.y.min(a.y), min.z.min(a.z));
                max = v3(max.x.max(b.x), max.y.max(b.y), max.z.max(b.z));
            }
            (Aabb { min, max }, geo)
        })
        .collect();
    out.sort_by(|a, b| a.0.min.x.partial_cmp(&b.0.min.x).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// ----------------------------------------------------------------------
// Cielo
// ----------------------------------------------------------------------

/// Cúpula del cielo centrada en la cámara (el color lo pinta el sombreador).
pub fn sky_dome(g: &mut Geo, eye: V3) {
    g.set(m::SKY);
    g.sphere_hi(eye, v3(1490.0, 1490.0, 1490.0), [1.0, 1.0, 1.0, 1.0]);
}

// ----------------------------------------------------------------------
// Personajes y objetos
// ----------------------------------------------------------------------

pub fn grenade(g: &mut Geo, pos: V3, spin: f32, allied: bool) {
    let a = V3::from_yaw(spin);
    let r = V3::right_of_yaw(spin);
    g.set(m::METAL);
    if allied {
        g.sphere(pos, v3(0.055, 0.07, 0.055), [0.30, 0.36, 0.22, 1.0]);
    } else {
        g.set(m::WOOD);
        g.cylinder(pos - a * 0.17, pos + a * 0.14, 0.03, 0.03, 6, [0.56, 0.42, 0.26, 1.0], true);
        g.set(m::METAL);
        g.cylinder(pos + a * 0.14, pos + a * 0.25, 0.06, 0.06, 8, [0.32, 0.36, 0.32, 1.0], true);
        let _ = r;
    }
    g.set(m::PLAIN);
}

pub const FLAG_COLORS: [Col; 2] = [[0.34, 0.50, 0.26, 1.0], [0.72, 0.16, 0.14, 1.0]];

/// Bandera clavada en el suelo (ondea con el tiempo).
pub fn flag(g: &mut Geo, pos: V3, team: u8, t: f32, base: bool) {
    let c = FLAG_COLORS[team.min(1) as usize];
    if base {
        g.set(m::STONE);
        g.cylinder(pos, pos + V3::UP * 0.12, 1.0, 0.9, 14, [0.72, 0.68, 0.60, 1.0], true);
    }
    g.set(m::WOOD);
    g.cylinder(pos, pos + V3::UP * 2.8, 0.035, 0.03, 6, [0.50, 0.38, 0.24, 1.0], false);
    g.set(m::CLOTH);
    let wave = (t * 3.0).sin() * 0.15;
    let f = V3::from_yaw(wave);
    let r = V3::right_of_yaw(wave);
    g.obox(pos + V3::UP * 2.45 + f * 0.45, [r, V3::UP, f], [0.015, 0.3, 0.42], c);
    g.obox(pos + V3::UP * 2.45 + f * 0.45 + r * 0.02, [r, V3::UP, f], [0.01, 0.08, 0.12], [0.95, 0.95, 0.9, 1.0]);
    g.set(m::PLAIN);
}

/// Objetivo de Buscar y destruir: cañón antitanque con cajas de munición.
pub fn bomb_site(g: &mut Geo, pos: V3) {
    let metal = [0.38, 0.42, 0.34, 1.0];
    let wood = [0.58, 0.42, 0.26, 1.0];
    g.set(m::WOOD);
    g.obox(pos + v3(1.2, 0.45, 0.6), IDENT, [0.5, 0.45, 0.35], wood);
    g.obox(pos + v3(1.2, 1.05, 0.6), IDENT, [0.4, 0.15, 0.3], wood);
    g.set(m::METAL);
    g.obox(pos + v3(-1.0, 0.7, -0.8), IDENT, [0.9, 0.15, 0.5], metal);
    g.cylinder(pos + v3(-1.0, 0.95, -0.7), pos + v3(-1.0, 0.95, 0.6), 0.07, 0.06, 8, metal, true);
    g.obox(pos + v3(-1.0, 0.9, -1.0), IDENT, [0.55, 0.35, 0.05], metal);
    for sx in [-1.0f32, 1.0] {
        g.cylinder(pos + v3(-1.0 + sx * 0.95, 0.35, -0.8), pos + v3(-1.0 + sx * 0.85, 0.35, -0.8), 0.35, 0.35, 12, [0.18, 0.18, 0.18, 1.0], true);
    }
    g.set(m::PLAIN);
}

pub fn planted_bomb(g: &mut Geo, pos: V3, t: f32) {
    g.set(m::WOOD);
    g.obox(pos + V3::UP * 0.12, IDENT, [0.22, 0.12, 0.15], [0.45, 0.36, 0.26, 1.0]);
    g.set(m::GLOW);
    let blink = if (t * 6.0).sin() > 0.0 { [1.0, 0.15, 0.08, 1.0] } else { [0.35, 0.06, 0.05, 1.0] };
    g.obox(pos + V3::UP * 0.27, IDENT, [0.04, 0.03, 0.04], blink);
    g.set(m::PLAIN);
}

/// Cuartel General: radio de campaña sobre cajas, con antena y un banderín
/// del color del equipo que lo tiene (o blanco si está libre).
pub fn hq_radio(g: &mut Geo, pos: V3, owner: Option<u8>, t: f32) {
    let wood = [0.55, 0.42, 0.27, 1.0];
    let olive = [0.36, 0.40, 0.28, 1.0];
    g.set(m::WOOD);
    g.obox(pos + v3(0.0, 0.3, 0.0), IDENT, [0.55, 0.3, 0.4], wood);
    g.obox(pos + v3(0.7, 0.22, 0.3), IDENT, [0.3, 0.22, 0.25], shade(wood, 0.9));
    g.set(m::METAL);
    g.obox(pos + v3(0.0, 0.82, 0.0), IDENT, [0.32, 0.22, 0.2], olive);
    g.obox(pos + v3(0.0, 0.85, 0.205), IDENT, [0.24, 0.12, 0.01], [0.15, 0.15, 0.14, 1.0]);
    g.cylinder(pos + v3(0.22, 1.04, 0.0), pos + v3(0.25, 3.2, 0.0), 0.012, 0.006, 5, [0.2, 0.2, 0.2, 1.0], false);
    g.set(m::GLOW);
    let on = (t * 3.0).sin() > 0.0;
    g.obox(pos + v3(-0.15, 0.95, 0.21), IDENT, [0.025, 0.025, 0.01], if on { [1.0, 0.75, 0.2, 1.0] } else { [0.4, 0.3, 0.1, 1.0] });
    g.set(m::CLOTH);
    let c = match owner {
        Some(t) => FLAG_COLORS[t.min(1) as usize],
        None => [0.92, 0.9, 0.84, 1.0],
    };
    let wave = (t * 2.5).sin() * 0.2;
    let f = V3::from_yaw(wave);
    let r = V3::right_of_yaw(wave);
    g.obox(pos + v3(0.25, 2.95, 0.0) + f * 0.3, [r, V3::UP, f], [0.01, 0.16, 0.28], c);
    g.set(m::PLAIN);
}

/// Granada de mano con la forma de su nación.
pub fn grenade_of(g: &mut Geo, pos: V3, spin: f32, nation: u8, smoke: bool) {
    use crate::sim::nation as na;
    if smoke {
        g.set(m::METAL);
        let a = V3::from_yaw(spin);
        g.cylinder(pos - V3::UP * 0.07, pos + V3::UP * 0.07, 0.035, 0.035, 8, [0.55, 0.57, 0.52, 1.0], true);
        let _ = a;
        g.set(m::PLAIN);
        return;
    }
    // La Mk II, la F-1 y la Mills son todas de piña; la alemana, de palo
    grenade(g, pos, spin, nation != na::DE);
}


/// Radio de campaña: la mochila con sus mandos, el auricular y la antena.
pub fn field_radio(g: &mut Geo, pos: V3, yaw: f32) {
    let ax = [V3::right_of_yaw(yaw), V3::UP, V3::from_yaw(yaw)];
    let at = |x: f32, y: f32, z: f32| pos + ax[0] * x + V3::UP * y + ax[2] * z;
    let (olive, dark) = ([0.42, 0.44, 0.27, 1.0], [0.16, 0.16, 0.15, 1.0]);
    g.set(m::METAL);
    g.next_id();
    g.obox(at(0.0, 0.18, 0.0), ax, [0.17, 0.21, 0.10], olive);
    g.next_id();
    g.obox(at(0.0, 0.40, 0.0), ax, [0.18, 0.025, 0.11], [0.35, 0.37, 0.23, 1.0]);
    for x in [-0.09, 0.0, 0.09] {
        g.cylinder(at(x, 0.32, 0.10), at(x, 0.32, 0.125), 0.024, 0.020, 10, dark, true);
    }
    g.set(m::PLAIN);
    g.obox(at(0.0, 0.17, 0.102), ax, [0.10, 0.06, 0.004], [0.86, 0.80, 0.55, 1.0]);
    // Auricular colgado y antena
    g.next_id();
    g.cylinder(at(0.20, 0.36, 0.05), at(0.22, 0.14, 0.05), 0.022, 0.022, 8, dark, true);
    g.sphere(at(0.20, 0.37, 0.05), v3(0.038, 0.038, 0.038), dark);
    g.sphere(at(0.22, 0.13, 0.05), v3(0.038, 0.038, 0.038), dark);
    g.set(m::METAL);
    g.cylinder(at(-0.13, 0.42, 0.0), at(-0.17, 1.35, 0.02), 0.008, 0.004, 6, dark, true);
}

/// Carga explosiva: un macuto de lona con cartuchos atados y la mecha.
pub fn charge(g: &mut Geo, pos: V3, yaw: f32, t: f32) {
    let ax = [V3::right_of_yaw(yaw), V3::UP, V3::from_yaw(yaw)];
    let at = |x: f32, y: f32, z: f32| pos + ax[0] * x + V3::UP * (y - 0.06) + ax[2] * z;
    g.set(m::PLAIN);
    g.next_id();
    g.obox(at(0.0, 0.05, 0.0), ax, [0.17, 0.05, 0.12], [0.58, 0.50, 0.32, 1.0]);
    for (k, x) in [-0.10, -0.035, 0.035, 0.10].into_iter().enumerate() {
        g.next_id();
        g.cylinder(at(x, 0.125, -0.13), at(x, 0.125, 0.13), 0.032, 0.032, 10, if k % 2 == 0 { [0.72, 0.30, 0.20, 1.0] } else { [0.66, 0.26, 0.18, 1.0] }, true);
    }
    g.next_id();
    for z in [-0.06, 0.06] {
        g.obox(at(0.0, 0.10, z), ax, [0.145, 0.065, 0.012], [0.28, 0.22, 0.15, 1.0]);
    }
    // El reloj parpadea
    let on = (t * 4.0).fract() < 0.5;
    g.sphere(at(0.0, 0.175, 0.0), v3(0.022, 0.022, 0.022), if on { [1.0, 0.35, 0.2, 1.0] } else { [0.35, 0.10, 0.08, 1.0] });
}

/// Cartuchera de lona con dos bolsillos, tirada en el suelo.
pub fn ammo_pouch(g: &mut Geo, pos: V3, yaw: f32) {
    let ax = [V3::right_of_yaw(yaw), V3::UP, V3::from_yaw(yaw)];
    let at = |x: f32, y: f32, z: f32| pos + ax[0] * x + V3::UP * y + ax[2] * z;
    g.set(m::PLAIN);
    g.obox(at(0.0, -0.035, 0.0), ax, [0.24, 0.008, 0.035], [0.42, 0.34, 0.22, 1.0]);
    for x in [-0.085, 0.085] {
        g.next_id();
        g.obox(at(x, 0.005, 0.0), ax, [0.070, 0.042, 0.055], [0.62, 0.55, 0.36, 1.0]);
        g.next_id();
        g.obox(at(x, 0.047, 0.006), ax, [0.074, 0.008, 0.062], [0.54, 0.47, 0.30, 1.0]);
        g.obox(at(x, 0.020, 0.060), ax, [0.012, 0.030, 0.006], [0.38, 0.26, 0.16, 1.0]);
    }
}

/// Caja de munición (la dejan los zombis).
/// Los `n` tablones clavados de través en una puerta o una ventana, cada uno a su aire.
pub fn planks(g: &mut Geo, gap: &crate::world::Gap, n: u8, seed: u64) {
    let (c, size) = (gap.b.center(), gap.b.size());
    let along = gap.out.cross(V3::UP).norm();
    let w = size.x * along.x.abs() + size.z * along.z.abs();
    let mut r = Rng::new(seed * 97 + 5);
    for k in 0..crate::world::PLANKS {
        let (tilt, shade, slide) = (r.range(-0.13, 0.13), r.range(0.85, 1.12), r.range(-0.06, 0.06));
        if k >= n {
            break;
        }
        // En una puerta se empieza por el medio, que es lo que más tapa
        let row = [1.0, 2.0, 0.0, 3.0][k as usize];
        let y = gap.b.min.y + size.y * (0.14 + 0.24 * row);
        let ax_u = (along + V3::UP * tilt).norm();
        let at = V3 { y, ..c } + gap.out * (0.22 + 0.012 * k as f32) + along * slide;
        g.set(m::WOOD);
        g.obox(at, [ax_u, gap.out.cross(ax_u).norm(), gap.out], [w * 0.5 + 0.20, 0.115, 0.022], [0.62 * shade, 0.45 * shade, 0.27 * shade, 1.0]);
        g.set(m::METAL);
        for s in [-1.0f32, 1.0] {
            for d in [-0.045f32, 0.045] {
                g.obox(at + ax_u * (s * (w * 0.5 + 0.10)) + V3::UP * d + gap.out * 0.026, [along, V3::UP, gap.out], [0.012, 0.012, 0.006], [0.25, 0.24, 0.24, 1.0]);
            }
        }
    }
}

pub fn ammo_box(g: &mut Geo, pos: V3, yaw: f32) {
    let f = V3::from_yaw(yaw);
    let r = V3::right_of_yaw(yaw);
    let ax = [r, V3::UP, f];
    g.set(m::WOOD);
    g.obox(pos + V3::UP * 0.12, ax, [0.22, 0.12, 0.14], [0.45, 0.48, 0.30, 1.0]);
    g.set(m::METAL);
    g.obox(pos + V3::UP * 0.25, ax, [0.06, 0.015, 0.03], [0.2, 0.2, 0.2, 1.0]);
    g.set(m::PLAIN);
    g.obox(pos + V3::UP * 0.12 + f * 0.141, ax, [0.12, 0.05, 0.002], [0.92, 0.85, 0.4, 1.0]);
}
