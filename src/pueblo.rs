//! Geometría fija del mapa: fachadas, tejados, iglesia, puentes, escombros,
//! árboles y suelo. Se construye una vez al arrancar y va a la tarjeta gráfica.

use crate::geo::*;
use crate::borgona;
use crate::lago;
use crate::brecourt;
use crate::estacion;
use crate::granja;
use crate::sainte_mere;
use crate::tunez;
use crate::math::*;
use crate::world::*;
use std::f32::consts::{FRAC_PI_2, TAU};

mod atrezo;

const WHITE: Col = [1.0, 1.0, 1.0, 1.0];
/// Piedra clara de los marcos y las esquinas
const TRIM: Col = [1.0, 0.98, 0.95, 1.0];
const DARK: Col = [0.10, 0.09, 0.11, 1.0];

/// Recortes del atlas: [u0, v0, u1, v1] sobre 2048×1024 píxeles.
const fn px(x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
    [x / 2048.0, y / 1024.0, (x + w) / 2048.0, (y + h) / 1024.0]
}
const LEAF: [[f32; 4]; 2] = [px(24.0, 24.0, 464.0, 464.0), px(536.0, 24.0, 464.0, 464.0)];
const IVY: [f32; 4] = px(1048.0, 24.0, 464.0, 464.0);
const WINDOW: [[f32; 4]; 2] = [px(1537.0, 1.0, 254.0, 510.0), px(1793.0, 1.0, 254.0, 510.0)];
const SHUTTER: [f32; 4] = px(1537.0, 513.0, 126.0, 510.0);
const DOOR: [f32; 4] = px(1665.0, 513.0, 254.0, 510.0);
const WHEAT: [f32; 4] = px(1044.0, 516.0, 488.0, 246.0);
const FROND: [f32; 4] = px(544.0, 868.0, 488.0, 150.0);
const GRASS: [f32; 4] = px(1044.0, 774.0, 488.0, 246.0);
const SIGNS: [([f32; 4], f32); 9] = [
    (px(0.0, 512.0, 512.0, 192.0), 0.375),
    (px(0.0, 712.0, 512.0, 100.0), 0.195),
    (px(0.0, 816.0, 512.0, 100.0), 0.195),
    (px(0.0, 920.0, 512.0, 100.0), 0.195),
    (px(540.0, 540.0, 240.0, 320.0), 1.333),
    (px(796.0, 540.0, 240.0, 320.0), 1.333),
    (px(1921.0, 513.0, 126.0, 246.0), 1.952),
    (px(1921.0, 765.0, 126.0, 126.0), 1.0),
    (px(1921.0, 897.0, 126.0, 126.0), 1.0),
];

fn material(mt: Mat) -> (f32, Col) {
    let (m, c) = match mt {
        Mat::Ground => (m::GROUND, [1.0, 1.0, 1.0]),
        Mat::Stone => (m::STONE, [1.0, 1.0, 1.0]),
        Mat::Ashlar => (m::ASHLAR, [1.0, 1.0, 1.0]),
        Mat::Plaster => (m::PLASTER, [1.0, 1.0, 1.0]),
        Mat::Wood | Mat::Bark => (m::WOOD, [1.0, 0.98, 0.95]),
        Mat::Sandbag => (m::CLOTH, [0.72, 0.62, 0.46]),
        Mat::Hedge => (m::LEAVES, [0.36, 0.44, 0.22]),
        Mat::Metal => (m::METAL, [0.36, 0.40, 0.34]),
        Mat::Roof => (m::ROOF, [1.0, 1.0, 1.0]),
        Mat::Hay => (m::HAY, [0.80, 0.66, 0.40]),
    };
    (m, [c[0], c[1], c[2], 1.0])
}

/// Nombre del rol del catálogo de modelos que puede sustituir a un objeto.
pub fn prop_role(p: &Prop) -> Option<&'static str> {
    Some(match p {
        Prop::Tree { .. } => "arbol",
        Prop::Tank(_) => "tanque",
        Prop::Cart(_) => "carro",
        Prop::Barrel(_) => "barril",
        Prop::Hay(_) => "paja",
        _ => return None,
    })
}

/// Construye el escenario sin los objetos cuyos roles estén en `skip` (los
/// sustituye un modelo de artista).
pub fn build(w: &World, skip: &[&str]) -> Vec<(Aabb, Geo)> {
    let mut g = Geo::new();
    let mut rng = Rng::new(1944);
    let boxes = w
        .blocks
        .iter()
        // El techo de los vagones también: dentro no se posa la nieve
        .filter(|b| !b.hidden || matches!(b.mat, Mat::Roof) || snowy(w.map_id) && b.mat == Mat::Wood && b.b.min.y > 3.0)
        .map(|b| b.b)
        .chain(w.props.iter().filter_map(|p| match p {
            Prop::House(h) if h.kind == Kind::Backdrop => Some(Aabb::new(v3(h.x0, 0.0, h.z0), v3(h.x1, h.eaves(), h.z1))),
            _ => None,
        }))
        .collect();
    let mut occ = Occluders::new(boxes, Vec::new());

    ground(&mut g, w);
    blocks(&mut g, w);
    for p in &w.props {
        if prop_role(p).is_some_and(|r| skip.contains(&r)) {
            continue;
        }
        match p {
            Prop::House(h) => house(&mut g, w, h, &mut rng),
            Prop::Nave(h) => roof(&mut g, h, &mut rng),
            Prop::Tower { b, top } => tower(&mut g, b, *top),
            Prop::Arch { x0, x1, z0, z1 } => arch(&mut g, *x0, *x1, *z0, *z1),
            Prop::Rubble { c, r, h } => rubble(&mut g, *c, *r, *h, &mut rng),
            Prop::Sign { c, n, kind, w } => {
                let (uv, k) = SIGNS[*kind as usize % SIGNS.len()];
                let r = side_of(*n);
                g.set(m::CARD);
                if *kind < 4 {
                    g.set(m::WOOD).obox(*c + *n * 0.03, [r, V3::UP, *n], [w * 0.5, w * k * 0.5, 0.03], [0.6, 0.5, 0.45, 1.0]);
                    g.set(m::CARD);
                }
                g.card(*c + *n * 0.07, r * (w * 0.5), V3::UP * (w * k * 0.5), *n, uv, WHITE);
            }
            Prop::Lamp(p) if w.map_id == LAKE => {
                // De globo, como las del parque
                g.set(m::METAL).cylinder(*p, *p + V3::UP * 3.4, 0.075, 0.05, 8, [0.30, 0.34, 0.36, 1.0], false);
                g.set(m::PLAIN).sphere_hi(*p + V3::UP * 3.62, v3(0.26, 0.26, 0.26), [0.86, 0.85, 0.78, 1.0]);
                g.cylinder(*p + V3::UP * 3.62, *p + V3::UP * 3.9, 0.275, 0.09, 14, [0.58, 0.59, 0.58, 1.0], true);
            }
            Prop::Lamp(p) => lamp(&mut g, *p),
            Prop::Tree { pos, size } => {
                let tint = if w.map_id == LAKE { [0.64, 0.76, 0.38] } else { [1.0; 3] };
                tree(&mut g, *pos, *size, snowy(w.map_id), tint, BARK, &mut rng)
            },
            Prop::Leafy { pos, size, tone } => {
                // Color de la hoja (las del atlas del lago son grises) y de la corteza
                let white = (m::PLAIN, [0.78, 0.78, 0.74, 1.0]);
                let (tint, bark) = match tone {
                    Tone::Lime => ([0.76, 0.84, 0.36], (m::BARK, [0.58, 0.46, 0.33, 1.0])),
                    Tone::Blossom => ([1.0, 0.70, 0.78], (m::BARK, [0.42, 0.32, 0.27, 1.0])),
                    Tone::Silver => ([0.62, 0.74, 0.46], BARK),
                    Tone::Dark => ([0.46, 0.62, 0.36], BARK),
                    Tone::Birch => ([0.82, 0.88, 0.40], white),
                    Tone::Poplar => ([0.64, 0.78, 0.42], white),
                    Tone::Willow => ([0.72, 0.82, 0.30], BARK),
                    Tone::Olive => ([0.50, 0.58, 0.42], BARK),
                };
                // Fuera del lago las hojas ya vienen verdes: el color solo las matiza
                let tint = if w.map_id == LAKE { tint } else { [tint[0] * 0.6 + 0.5, tint[1] * 0.4 + 0.65, tint[2] * 0.4 + 0.7] };
                tree(&mut g, *pos, *size, false, tint, bark, &mut rng);
                if *tone == Tone::Willow {
                    // Ramas que cuelgan hasta media altura
                    let base = g.id;
                    for k in 0..90 {
                        let a = k as f32 * 2.4;
                        let n = v3(a.cos(), 0.0, a.sin());
                        let top = *pos + n * (2.75 * size * rng.range(0.72, 1.0)) + V3::UP * (5.4 * size * rng.range(0.8, 1.05));
                        let l = rng.range(1.1, 1.9) * size;
                        let c = rng.range(0.8, 1.1);
                        g.set(m::CARD);
                        g.id = (base + (k % 9) as f32 * 0.11).fract();
                        g.auto = false;
                        g.card(top - V3::UP * l, side_of(n) * 0.34, V3::UP * l, n, LEAF[k % 2], [tint[0] * c, tint[1] * c, tint[2] * c, 1.0]);
                        g.auto = true;
                    }
                }
                if bark.0 == m::PLAIN {
                    // Pie agrietado y oscuro del tronco blanco
                    g.set(m::WOOD).cylinder(*pos, *pos + V3::UP * 0.75, 0.335, 0.29, 8, [0.46, 0.42, 0.40, 1.0], false);
                    g.set(m::PLAIN);
                    for _ in 0..11 {
                        let a = rng.range(0.0, TAU);
                        let (n, y) = (v3(a.cos(), 0.0, a.sin()), rng.range(0.85, 2.4));
                        g.obox(*pos + n * (0.285 - 0.03 * y) + V3::UP * y, [side_of(n), V3::UP, n], [rng.range(0.04, 0.11), 0.02, 0.035], [0.20, 0.19, 0.20, 1.0]);
                    }
                }
            }
            Prop::Rod { a, b, r, col } => g.set(m::PLAIN).cylinder(*a, *b, r[0], r[1], if r[0] > 0.1 { 12 } else { 6 }, [col[0], col[1], col[2], 1.0], r[0] > 0.04),
            Prop::Mound { c, r, h } => {
                g.set(m::GROUND);
                g.id = 0.42;
                let at = |i: usize, k: usize| {
                    let (t, a) = (i as f32 / 8.0, k as f32 * TAU / 32.0);
                    let slope = 2.0 * h * t / r;
                    let out = v3(a.cos(), 0.0, a.sin());
                    (*c + out * (r * t) + V3::UP * (h * (1.0 - t * t) + 0.02), (out * slope + V3::UP).norm())
                };
                let b = g.v.len() as u32;
                for i in 0..=8 {
                    for k in 0..=32 {
                        let (p, n) = at(i, k);
                        g.push(p, n, [0.0, 1.0, 0.98, 0.42]);
                    }
                }
                for i in 0..8u32 {
                    for k in 0..32u32 {
                        let q = b + i * 33 + k;
                        g.i.extend_from_slice(&[q, q + 1, q + 34, q, q + 34, q + 33]);
                    }
                }
            }
            Prop::Conifer { pos, h, slim } => conifer(&mut g, *pos, *h, *slim, &mut rng),
            Prop::Sandbags(b) => sandbags(&mut g, b, &mut rng),
            Prop::Hay(pos) => {
                g.set(m::HAY);
                let a = *pos + v3(-0.6, 0.62, 0.0);
                g.cylinder(a, a + V3::X * 1.2, 0.62, 0.62, 14, [0.80, 0.66, 0.40, 1.0], true);
            }
            Prop::Hedge(b) => hedge(&mut g, b, &mut rng),
            Prop::Stack { c, r, h } => {
                let col = [0.84, 0.68, 0.38, 1.0];
                g.set(m::HAY).cylinder(*c, *c + V3::UP * (h * 0.45), r * 0.88, *r, 24, col, false);
                g.cylinder(*c + V3::UP * (h * 0.42), *c + V3::UP * (h * 0.78), r * 1.06, r * 0.6, 24, col, false);
                g.cylinder(*c + V3::UP * (h * 0.77), *c + V3::UP * *h, r * 0.62, 0.08, 24, col, false);
            }
            Prop::Cloth { b, col } => {
                g.set(m::CLOTH).aabb(b, [col[0], col[1], col[2], 1.0]);
            }
            Prop::Jar(p) => {
                g.set(m::PLAIN);
                let id = g.id;
                for (y0, y1, r0, r1) in [(0.0, 0.42, 0.14, 0.29), (0.42, 0.68, 0.29, 0.17), (0.68, 0.76, 0.17, 0.12), (0.76, 0.85, 0.12, 0.18)] {
                    g.id = id;
                    g.auto = false;
                    g.cylinder(*p + V3::UP * y0, *p + V3::UP * y1, r0, r1, 14, [0.72, 0.42, 0.27, 1.0], y0 > 0.7);
                }
                g.auto = true;
            }
            Prop::Chute { c, out, r, green } => chute(&mut g, *c, *out, *r, *green),
            Prop::Glider { c, dir } => glider(&mut g, *c, *dir),
            Prop::Car { c, kind } => car(&mut g, *c, *kind),
            Prop::Rails { x0, x1, z } => {
                let mut x = *x0;
                while x < *x1 {
                    g.set(m::WOOD).aabb(&Aabb::new(v3(x, 0.0, z - 1.25), v3(x + 0.24, 0.07, z + 1.25)), shade([0.62, 0.52, 0.44, 1.0], rng.range(0.85, 1.1)));
                    x += 0.78;
                }
                for s in [-0.75f32, 0.75] {
                    g.set(m::METAL).aabb(&Aabb::new(v3(*x0, 0.07, z + s - 0.04), v3(*x1, 0.2, z + s + 0.04)), [0.40, 0.36, 0.35, 1.0]);
                }
            }
            Prop::WaterTower(c) => {
                g.set(m::STONE).cylinder(*c, *c + V3::UP * 7.0, 1.75, 1.5, 18, WHITE, false);
                g.set(m::WOOD).cylinder(*c + V3::UP * 6.9, *c + V3::UP * 10.4, 2.35, 2.35, 18, [0.80, 0.66, 0.54, 1.0], true);
                for y in [7.5f32, 9.7] {
                    g.set(m::METAL).cylinder(*c + V3::UP * y, *c + V3::UP * (y + 0.16), 2.41, 2.41, 18, [0.30, 0.29, 0.31, 1.0], false);
                }
                g.set(m::ROOF).cylinder(*c + V3::UP * 10.35, *c + V3::UP * 11.7, 2.75, 0.1, 18, WHITE, true);
            }
            Prop::Howitzer(c) => howitzer(&mut g, *c),
            Prop::Cask { c, r, along_x } => cask(&mut g, *c, *r, *along_x),
            Prop::Vines(b) => vines(&mut g, b, w.map_id, &mut rng),
            Prop::Hut(c) => {
                g.set(m::STONE).cylinder(*c, *c + V3::UP * 3.2, 2.25, 2.1, 20, WHITE, false);
                // Cubierta de lajas, en anillos
                for k in 0..6 {
                    let (a, b) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
                    g.cylinder(*c + V3::UP * (3.15 + 1.9 * a), *c + V3::UP * (3.15 + 1.9 * b), 2.45 * (1.0 - a * a) + 0.15, 2.3 * (1.0 - b * b) + 0.1, 20, shade(WHITE, 0.82 + 0.03 * k as f32), true);
                }
                g.set(m::CARD).card(*c + v3(0.0, 1.02, -2.24), V3::X * 0.55, V3::UP * 1.02, -V3::Z, DOOR, WHITE);
            }
            Prop::TownHall(b) => town_hall(&mut g, b),
            Prop::Kiosk(c) => kiosk(&mut g, *c),
            Prop::Bullring { c, r } => bullring(&mut g, *c, *r),
            Prop::Duck(p) => {
                let d = v3((p.x * 7.0).cos(), 0.0, (p.x * 7.0).sin());
                let (body, head) = if hash3(*p) < 0.5 { ([0.94, 0.93, 0.88, 1.0], [0.94, 0.93, 0.88, 1.0]) } else { ([0.60, 0.52, 0.44, 1.0], [0.14, 0.40, 0.28, 1.0]) };
                g.set(m::PLAIN).sphere_hi(*p + V3::UP * 0.06, v3(0.2 + 0.1 * d.x.abs(), 0.13, 0.2 + 0.1 * d.z.abs()), body);
                g.cylinder(*p + d * 0.2 + V3::UP * 0.08, *p + d * 0.25 + V3::UP * 0.3, 0.06, 0.05, 8, head, false);
                g.sphere_hi(*p + d * 0.26 + V3::UP * 0.33, v3(0.085, 0.08, 0.085), head);
                g.cylinder(*p + d * 0.32 + V3::UP * 0.32, *p + d * 0.44 + V3::UP * 0.3, 0.035, 0.02, 6, [0.90, 0.62, 0.20, 1.0], true);
            }
            Prop::Pump(p) => {
                let iron = [0.20, 0.30, 0.27, 1.0];
                g.set(m::METAL).cylinder(*p, *p + V3::UP * 1.25, 0.15, 0.12, 12, iron, true);
                g.cylinder(*p + V3::UP * 1.25, *p + V3::UP * 1.6, 0.17, 0.05, 12, iron, true);
                g.cylinder(*p + v3(0.05, 0.95, 0.0), *p + v3(0.75, 0.78, 0.0), 0.05, 0.06, 8, iron, true);
                g.cylinder(*p + v3(0.0, 1.3, 0.0), *p + v3(-0.55, 1.42, 0.0), 0.035, 0.03, 6, iron, true);
                g.cylinder(*p + v3(-0.55, 1.42, 0.0), *p + v3(-0.72, 0.6, 0.0), 0.03, 0.045, 6, iron, true);
            }
            Prop::Palm { pos, h } => palm(&mut g, *pos, *h, &mut rng),
            Prop::Dome { c, r } => {
                g.set(m::PLASTER).sphere_hi(*c, v3(*r, *r, *r), WHITE);
                g.set(m::METAL).cylinder(*c + V3::UP * (r * 0.98), *c + V3::UP * (r + 0.7), 0.06, 0.02, 6, [0.62, 0.48, 0.24, 1.0], false);
            }
            Prop::Vault { a, b, r } => {
                g.set(m::PLASTER).cylinder(*a, *b, *r, *r, 20, WHITE, true);
            }
            Prop::Hull { c, l, b, h, col } => atrezo::hull(&mut g, *c, *l, *b, *h, *col),
            Prop::Tent { c, hw, h, l, col } => atrezo::tent(&mut g, *c, *hw, *h, *l, *col),
            Prop::Spire { c, r, h, top } => atrezo::spire(&mut g, *c, *r, *h, *top),
            Prop::Pier(b) => atrezo::pier(&mut g, b),
            Prop::Tank(c) => tank(&mut g, *c),
            Prop::Glass { a, b, n } => glass(&mut g, *a, *b, *n),
            Prop::Cart(c) => cart(&mut g, *c),
            Prop::Barrel(pos) => {
                g.set(m::METAL);
                let col = [0.36, 0.40, 0.32, 1.0];
                g.cylinder(*pos, *pos + V3::UP * 0.9, 0.3, 0.3, 14, col, true);
                for y in [0.28, 0.58] {
                    g.cylinder(*pos + V3::UP * y, *pos + V3::UP * (y + 0.05), 0.32, 0.32, 14, col, true);
                }
            }
        }
    }
    litter(&mut g, w, &mut rng);
    weeds(&mut g, w, &mut rng);
    crops(&mut g, w, &mut rng);
    distance(&mut g, w, &mut rng);

    for vx in &mut g.v {
        vx.ao = if vx.p.x.abs().max(vx.p.z.abs()) > 72.0 { 0.9 } else { occ.ao_at(vx.p, vx.n).max(0.25) };
    }
    // Nada es del todo recto: muros y tejados se comban un poco
    for vx in &mut g.v {
        let k = (vx.p.y / 0.8).clamp(0.0, 1.0);
        let mut d = wobble(vx.p, if vx.m == m::ROOF { 0.09 } else { 0.035 }) * k;
        d.y *= 0.6;
        vx.p += d;
    }
    if std::env::var("DEIA_CAPTURA").is_ok() {
        println!("escenario: {} vértices, {} triángulos, {} bloques, {} puntos de paso", g.v.len(), g.tris(), w.blocks.len(), w.waypoints.len());
    }
    split_tiles(&g, 16.0)
}

const BARK: (f32, Col) = (m::BARK, [0.54, 0.40, 0.29, 1.0]);

fn side_of(n: V3) -> V3 {
    V3::UP.cross(n).norm()
}

/// Cuánto hay de adoquín y de hierba en cada punto (el resto es tierra).
fn ground_mix(w: &World, x: f32, z: f32) -> (f32, f32) {
    if w.map_id == FARM {
        return farm_mix(w, x, z);
    }
    if let Some(m) = atrezo::mix(w, x, z) {
        return m;
    }
    if w.map_id == PAMPLONA {
        // Adoquín, gastado a trechos
        return ((1.1 - 1.3 * (noise2(x * 0.11, z * 0.11 + 9.0) - 0.55).max(0.0)).clamp(0.0, 1.0), 0.0);
    }
    if w.map_id == LAKE {
        // Césped, con la avenida, el paseo del lago y los caminos
        let n = noise2(x * 0.25 + 5.0, z * 0.25) - 0.5;
        if w.props.iter().any(|p| matches!(p, Prop::House(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1)) {
            return (0.9, 0.0);
        }
        let edge = |[x0, x1, z0, z1]: [f32; 4]| (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
        let round = |(c, r): (V3, f32)| r - (x - c.x).hypot(z - c.z);
        let q = z.abs();
        let s = lago::shore(x, z);
        let [a0, a1] = lago::AVENUE;
        let [t0, t1] = lago::STREET;
        // Asfalto y losas
        let trail = lago::PATHS.iter().map(|p| (x - p).abs()).fold(f32::MAX, f32::min);
        let walk = (1.6 - (q - 4.3).abs()).min(x + 33.0).min(9.0 - x);
        let hard = (x - a0).min(a1 - x).max((q - t0).min(t1 - q)).max(walk).max(round(lago::ROUND)).max(edge([-55.0, -30.5, -6.4, 6.4])).max(edge([-43.0, -41.0, 4.0, 14.0])).max(edge(lago::SKATE)).max(edge([-54.5, -39.5, -27.0, -16.0])).max((1.4 - trail).min(q - 29.0)).max((1.7 - (x + 14.0).abs()).min(q - 7.0).min(28.0 - q)).max((1.7 - (q - 28.0).abs()).min(57.0 - x)).max((1.0 - (s + 3.6).abs()).min(x - 14.0)).max(round(lago::CIRCLE));
        // Caminos de tierra: el que rodea el parque, el de la orilla y la glorieta
        let dirt = ((1.0 - trail).min(q - 5.0).min(29.0 - q).min(-1.0 - s)).max((1.6 - (x - 54.6).abs()).min(28.0 - q));
        let hard = (hard + 0.4 + 0.4 * n).clamp(0.0, 1.0);
        let dirt = (dirt + 0.5 + 0.8 * n).clamp(0.0, 1.0);
        // Bajo el caucho de las redes no crece nada
        let net = ((x - lago::NETS[0].x) / 4.2).hypot((z - (lago::NETS[0].z + lago::NETS[1].z) * 0.5) / 6.4) < 1.0;
        return (hard, if net { 0.0 } else { (1.0 - hard) * (1.0 - dirt) });
    }
    if w.map_id == BURGUNDY {
        // Empedrado en el pueblo; tierra al pie de las cepas y hierba entre ellas
        let n = noise2(x * 0.25 + 5.0, z * 0.25) - 0.5;
        let [x0, x1, z0, z1] = borgona::SQUARE;
        let town = (x - x0).min(x1 - x).min(z - z0).min(z1 - z).max(3.4 - x.abs()) * 0.5 + 0.6 + 1.6 * n;
        let vine = w.props.iter().map(|p| if let Prop::Vines(b) = p { (b.min.x - x).max(x - b.max.x).max(b.min.z - z).max(z - b.max.z) } else { f32::MAX }).fold(f32::MAX, f32::min);
        let indoors = w.props.iter().any(|p| matches!(p, Prop::House(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1));
        let grass = if indoors { 0.0 } else { (1.0 - town.max((0.9 + n - vine) * 1.4)).clamp(0.0, 1.0) };
        return (if indoors { 0.0 } else { town.clamp(0.0, 1.0) * (1.0 - grass) }, grass);
    }
    if w.map_id == BRECOURT {
        // Prado, con la tierra removida al borde de las trincheras
        let n = noise2(x * 0.3 + 5.0, z * 0.3) - 0.5;
        let dug = w.pits.iter().map(|p| (p.min.x - x).max(x - p.max.x).max(p.min.z - z).max(z - p.max.z)).fold(f32::MAX, f32::min);
        let lane = granja::lane_dist(&brecourt::LANES, x, z);
        let crop = w.crops.iter().map(|c| (x - c.min.x).min(c.max.x - x).min(z - c.min.z).min(c.max.z - z) * 0.5 + 0.5).fold(0.0, f32::max);
        let yard = (x + 17.0).min(9.0 - x).min(z - 26.0).min(46.0 - z) * 0.4 + 0.3 + n;
        let bare = (1.5 + n * 2.2 - dug).max((1.7 + n * 1.6 - lane) * 0.9).max(crop).max(yard).clamp(0.0, 1.0);
        return (if yard > 0.0 { (yard * noise2(x * 0.12 + 20.0, z * 0.12) * 1.5).min(1.0) } else { 0.0 }, 1.0 - bare);
    }
    if w.map_id == STATION {
        // Nieve pisada: asoma la tierra junto a las vías, en las puertas y bajo techo
        let n = noise2(x * 0.2 + 5.0, z * 0.2) - 0.5;
        let track = estacion::TRACKS.iter().map(|t| (z - t).abs()).fold(f32::MAX, f32::min);
        let [x0, x1, z0, z1] = estacion::HALL;
        let q = z.abs();
        let hall = if x > x0 && x < x1 && q > -z1 && q < -z0 { 0.45 } else { 0.0 };
        let indoors = w.props.iter().any(|p| matches!(p, Prop::House(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1));
        let snow = if indoors { 0.0 } else { (0.95 + 1.3 * n - hall - 0.35 * (1.5 - track).clamp(0.0, 1.0)).clamp(0.0, 1.0) };
        return ((if hall > 0.0 || indoors { 0.9 } else { 0.5 + n }) * (1.0 - snow), snow);
    }
    if w.map_id == MERE {
        let edge = |[x0, x1, z0, z1]: [f32; 4]| (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
        let n = 2.4 * (noise2(x * 0.22 + 5.0, z * 0.22) - 0.5);
        // Caminos: al pórtico, a las puertas de la nave y las calles
        let path = (x.abs() - 2.0).min(if x.abs() < 14.0 { (z - 3.0).abs() - 1.4 } else { 9.0 });
        let grass = ((edge(sainte_mere::YARD) + n).min(path + n * 0.5)).max(z.abs() - 44.0 + n - if x.abs() < 4.0 { 9.0 } else { 0.0 }).clamp(0.0, 1.0);
        let indoors = w.props.iter().any(|p| matches!(p, Prop::House(h) | Prop::Nave(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1));
        let cobble = (edge(sainte_mere::SQUARE).max(4.0 - x.abs()) * 0.4 + 0.5 + n * 0.5).clamp(0.0, 1.0);
        return if indoors { (0.0, 0.0) } else { (cobble * (1.0 - grass), grass) };
    }
    if w.map_id == TUNIS {
        let [x0, x1, z0, z1] = tunez::SQUARE;
        let square = (x - x0).min(x1 - x).min(z - z0).min(z1 - z) * 0.25;
        return ((square + 1.6 * (noise2(x * 0.14, z * 0.14 + 9.0) - 0.5)).clamp(0.0, 1.0), 0.0);
    }
    let green = [(-33.0, -20.0, -47.0, -41.0), (20.0, 33.0, -46.0, -40.0), (-33.0, -20.0, 6.0, 11.0), (20.0, 33.0, 5.0, 14.0), (-40.0, -11.0, 45.5, 58.0), (11.0, 40.0, 45.5, 58.0), (-60.0, -53.0, 44.0, 58.0), (52.0, 60.0, 44.0, 58.0)];
    let n = noise2(x * 0.16 + 5.0, z * 0.16) - 0.5;
    let inside = |b: &(f32, f32, f32, f32)| (x - b.0).min(b.1 - x).min(z - b.2).min(b.3 - z);
    let grass = green.iter().map(|b| (inside(b) * 0.5 + 0.5 + n).clamp(0.0, 1.0)).fold(0.0, f32::max);
    let mut cobble = (0.95 + 1.5 * (noise2(x * 0.09, z * 0.09 + 9.0) - 0.42)).clamp(0.0, 1.0);
    for p in &w.props {
        if let Prop::Rubble { c, r, .. } = p {
            let d = c.dist_flat(v3(x, 0.0, z)) / (r * 2.0);
            cobble = cobble.min(((d - 0.7) * 2.0).max(0.0));
        }
    }
    let indoors = w.props.iter().any(|p| matches!(p, Prop::House(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1));
    if indoors {
        return (0.0, 0.0);
    }
    (cobble * (1.0 - grass), grass)
}

/// La granja: hierba, salvo caminos de rodadas, trigales y el corral.
fn farm_mix(w: &World, x: f32, z: f32) -> (f32, f32) {
    let n = noise2(x * 0.3 + 5.0, z * 0.3) - 0.5;
    let [x0, x1, z0, z1] = granja::YARD;
    let yard = (x - x0).min(x1 - x).min(z - z0).min(z1 - z) * 0.4 + 0.3 + n;
    // Entre las dos rodadas crece hierba
    let lane = granja::lane_dist(&granja::LANES, x, z);
    let ruts = ((1.9 + n * 1.6 - lane) * 0.9).clamp(0.0, 1.0) * if lane < 0.45 { 0.35 } else { 1.0 };
    let crop = w.crops.iter().map(|c| (x - c.min.x).min(c.max.x - x).min(z - c.min.z).min(c.max.z - z) * 0.5 + 0.5).fold(0.0, f32::max);
    let bare = yard.max(ruts).max(crop).clamp(0.0, 1.0);
    let cobble = (yard.clamp(0.0, 1.0) * 1.6 * noise2(x * 0.12 + 20.0, z * 0.12)).min(1.0);
    (if yard > 0.0 { cobble } else { 0.0 }, 1.0 - bare)
}

/// Seto: talud de tierra con hierba y, encima, maleza cerrada.
fn hedge(g: &mut Geo, b: &Aabb, rng: &mut Rng) {
    let s = b.size();
    let along = if s.x > s.z { V3::X } else { V3::Z };
    let (len, half) = (s.x.max(s.z), s.x.min(s.z) * 0.5);
    let (c, side) = (v3(b.center().x, 0.0, b.center().z), along.cross(V3::UP).norm());
    let a = c - along * (len * 0.5);
    // Talud: perfil en trapecio
    g.set(m::GROUND);
    g.id = 0.42;
    for sg in [-1.0f32, 1.0] {
        let n = (side * sg + V3::UP * 0.5).norm();
        g.quad_grid(a + side * (sg * (half + 0.35)), along * len, side * (-sg * 0.45) + V3::UP, n, [0.0, 0.62, 0.86, 0.42], (len / 1.5).ceil() as usize, 2);
    }
    // Fondo oscuro para que no se vea el otro lado entre las hojas
    g.set(m::LEAVES).aabb(&Aabb::new(b.min + v3(0.35, 0.0, 0.35), b.max - v3(0.35, 0.45, 0.35)), [0.20, 0.27, 0.13, 1.0]);
    g.set(m::CARD);
    let id = g.id;
    g.auto = false;
    let n = (len / 0.34).ceil() as usize;
    for k in 0..n {
        let q = (k as f32 + rng.f()) / n as f32 * len;
        // Un tono cada pocos metros: la tinta separa las matas
        g.id = (id + (q / 2.6).floor() * 0.13).fract();
        let top = b.max.y + 0.35 * noise2(q * 0.5 + a.x, a.z) - 0.25;
        for (j, y) in [0.95f32, 1.65, 2.35].into_iter().enumerate() {
            for sg in [-1.0f32, 1.0] {
                if (k + j) % 2 == 1 && rng.chance(0.35) {
                    continue;
                }
                let r = rng.range(0.5, 0.78);
                let t = rng.range(-0.5, 0.5);
                let nn = (side * sg + V3::UP * 0.35 + along * t).norm();
                let e = V3::UP.cross(nn).norm();
                let u = nn.cross(e);
                let l = 0.72 + 0.13 * j as f32 + rng.range(-0.06, 0.06);
                g.card(a + along * q + side * (sg * (half - 0.1 + 0.2 * rng.f())) + V3::UP * (y + rng.range(-0.25, 0.25)), e * r, u * r, nn, if j == 0 { IVY } else { LEAF[rng.index(2)] }, [l, l, l * 0.95, 1.0]);
            }
        }
        let r = rng.range(0.55, 0.85);
        let l = rng.range(1.0, 1.14);
        let t = rng.range(-0.6, 0.6);
        let nn = (V3::UP + side * t).norm();
        g.card(a + along * q + side * rng.range(-0.3, 0.3) + V3::UP * top, along * r, (V3::UP * 0.7 + side * t).norm() * r, nn, LEAF[rng.index(2)], [l, l, l, 1.0]);
    }
    // Las cabeceras, junto a los pasos
    for (e, sg) in [(a, -1.0f32), (a + along * len, 1.0)] {
        for _ in 0..12 {
            let l = rng.range(0.75, 1.0);
            let r = rng.range(0.5, 0.75);
            g.card(e + side * rng.range(-half, half) + V3::UP * rng.range(0.7, 2.9), side * r, V3::UP * r, along * sg, LEAF[rng.index(2)], [l, l, l, 1.0]);
        }
    }
    g.auto = true;
}

/// Trigo: hileras de espigas cruzadas.
fn crops(g: &mut Geo, w: &World, rng: &mut Rng) {
    g.set(m::CARD);
    for c in &w.crops {
        // El mismo número que el suelo: sin raya de tinta donde nace la mies
        g.id = 0.42;
        g.auto = false;
        let mut z = c.min.z + 0.3;
        while z < c.max.z {
            let mut x = c.min.x + rng.f();
            while x < c.max.x {
                let p = v3(x, 0.0, z + rng.range(-0.15, 0.15));
                x += 0.95;
                if !w.body_free(p, 0.3, 0.8) {
                    continue;
                }
                let h = c.max.y * rng.range(0.9, 1.12);
                let a = rng.range(-0.7, 0.7);
                let l = rng.range(0.92, 1.08);
                g.card(p + V3::UP * (h * 0.5), v3(a.cos(), 0.0, a.sin()) * 0.95, V3::UP * (h * 0.5), V3::UP, WHEAT, [l, l, l, 1.0]);
            }
            z += 0.5;
        }
        g.auto = true;
    }
}

fn ground(g: &mut Geo, w: &World) {
    g.set(m::GROUND);
    let id = 0.42;
    let half = 76i32;
    if matches!(w.map_id, TUNIS | STATION | BRECOURT | BURGUNDY | LAKE | ROSTOV | ALAMEIN | LENINGRAD | RHINE) {
        dug_ground(g, w, half);
        return;
    }
    // Una franja a cada lado del canal, y el fondo
    let strips: Vec<(i32, i32, f32)> = if w.pits.is_empty() { vec![(-half, half, 0.0)] } else { vec![(-half, -24, 0.0), (-24, -12, CANAL_Y), (-12, half, 0.0)] };
    for (z0, z1, y) in strips {
        let base = g.v.len() as u32;
        for j in z0..=z1 {
            for i in -half..=half {
                let (x, z) = (i as f32, j as f32);
                let (c, gr) = if y < 0.0 { (0.0, 0.0) } else { ground_mix(w, x, z) };
                g.push(v3(x, y, z), V3::UP, [c, gr, 0.92 + 0.16 * noise2(x * 0.2, z * 0.2), id]);
            }
        }
        let wn = (2 * half + 1) as u32;
        for j in 0..(z1 - z0) as u32 {
            for i in 0..2 * half as u32 {
                let a = base + j * wn + i;
                g.i.extend_from_slice(&[a, a + wn + 1, a + 1, a, a + wn, a + wn + 1]);
            }
        }
    }
    for p in &w.pits {
        g.set(m::WATER);
        g.quad_grid(v3(p.min.x - 14.0, -1.55, p.min.z), V3::X * (p.size().x + 28.0), V3::Z * p.size().z, V3::UP, [0.26, 0.34, 0.34, 1.0], 60, 6);
    }
}

/// Suelo con hoyos sueltos: se quitan las baldosas de encima y se pone el fondo.
fn dug_ground(g: &mut Geo, w: &World, half: i32) {
    let mut sheet = |x0: i32, x1: i32, z0: i32, z1: i32, y: f32| {
        let base = g.v.len() as u32;
        let wn = (x1 - x0 + 1) as u32;
        for j in z0..=z1 {
            for i in x0..=x1 {
                let (x, z) = (i as f32, j as f32);
                let (c, gr) = if y < 0.0 { (0.0, 0.0) } else { ground_mix(w, x, z) };
                g.push(v3(x, y, z), V3::UP, [c, gr, 0.92 + 0.16 * noise2(x * 0.2, z * 0.2), 0.42]);
            }
        }
        for j in z0..z1 {
            for i in x0..x1 {
                // En el lago se corta de más: el bordillo tapa los dientes
                let lake = w.map_id == LAKE && [(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|d| lago::shore((i + d.0) as f32, (j + d.1) as f32) > -0.4);
                if y == 0.0 && (lake || w.floor_at(v3(i as f32 + 0.5, 0.0, j as f32 + 0.5)) < 0.0) {
                    continue;
                }
                let a = base + (j - z0) as u32 * wn + (i - x0) as u32;
                g.i.extend_from_slice(&[a, a + wn + 1, a + 1, a, a + wn, a + wn + 1]);
            }
        }
    };
    sheet(-half, half, -half, half, 0.0);
    if w.map_id == LAKE {
        lake(g, w);
        return;
    }
    for p in &w.pits {
        sheet(p.min.x as i32, p.max.x as i32, p.min.z as i32, p.max.z as i32, p.min.y);
    }
    atrezo::wet(g, w);
}

/// Agua, orillas, mirador, estanque y losas del parque.
fn lake(g: &mut Geo, w: &World) {
    // Verde mostaza: así baja el agua de verdad
    let murky = [0.12, 0.30, 0.27, 1.0];
    g.set(m::WATER).quad_grid(v3(10.0, lago::WATER, -30.0), V3::X * 44.0, V3::Z * 58.0, V3::UP, murky, 44, 58);
    let lip = [0.92, 0.92, 0.90, 1.0];
    for line in lago::shores() {
        let n = line.len();
        // Perpendicular a la orilla, hacia el agua
        let normals: Vec<V3> = (0..n)
            .map(|i| {
                let d = (line[(i + 1) % n] - line[(i + n - 1) % n]).norm();
                let k = d.cross(V3::UP).norm();
                if lago::shore(line[i].x + k.x * 0.3, line[i].z + k.z * 0.3) > 0.0 { k } else { -k }
            })
            .collect();
        // Perfil: metros hacia el agua y altura. El césped llega hasta un bordillo fino
        let cut = [(-2.7f32, 0.02f32), (-0.35, 0.02), (-0.35, 0.09), (0.0, 0.09), (0.0, -0.3), (1.0, -0.3), (1.05, lago::BED)];
        for (k, p) in cut.windows(2).enumerate() {
            g.set(if k == 0 { m::GROUND } else { m::ASHLAR });
            g.next_id();
            g.auto = false;
            if k == 0 {
                g.id = 0.42;
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let at = |i: usize, (s, y): (f32, f32)| v3(line[i].x + normals[i].x * s, y, line[i].z + normals[i].z * s);
                let q = [at(i, p[0]), at(j, p[0]), at(j, p[1]), at(i, p[1])];
                let level = p[0].1 == p[1].1;
                let nn = if level { V3::UP } else { normals[i] * (p[0].1 - p[1].1).signum() };
                if k == 0 {
                    let (c, gr) = ground_mix(w, q[0].x, q[0].z);
                    g.quad_n(q, nn, [c, gr, 0.98, 0.42]);
                } else {
                    g.quad_n(q, nn, lip);
                }
            }
            g.auto = true;
        }
    }

    // Mirador: suelo de ladrillo, parterres y pretil de balaustres
    let (c, r) = lago::LOOKOUT;
    let brick = [1.0, 0.70, 0.64, 1.0];
    let slab = |g: &mut Geo, mat: f32, pts: &[V3], y: f32, col: Col| {
        g.set(mat);
        g.next_id();
        g.auto = false;
        let mid = pts.iter().fold(V3::ZERO, |a, p| a + *p) * (1.0 / pts.len() as f32);
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            g.quad_n([mid + V3::UP * y, a + V3::UP * y, b + V3::UP * y, mid + V3::UP * y], V3::UP, col);
        }
        g.auto = true;
    };
    let disc = |c: V3, r: f32| -> Vec<V3> { (0..40).map(|k| c + v3((k as f32 * TAU / 40.0).cos() * r, 0.0, (k as f32 * TAU / 40.0).sin() * r)).collect() };
    slab(g, m::ASHLAR, &disc(c, r - 0.1), 0.035, brick);
    slab(g, m::ASHLAR, &[v3(14.5, 0.0, 5.5), v3(14.0, 0.0, -4.0), v3(8.6, 0.0, -6.0), v3(8.6, 0.0, 6.0)], 0.035, brick);
    for (p, len) in [(v3(3.0, 0.0, 2.4), 2.2f32), (v3(3.6, 0.0, -2.2), 1.7), (v3(-1.4, 0.0, 4.0), 1.5)] {
        g.set(m::GROUND);
        g.id = 0.42;
        let d = disc(V3::ZERO, 1.0);
        for i in 0..d.len() {
            let f = |q: V3| c + p + v3(q.x * len * 0.7, 0.06, q.z * len * 0.7);
            g.quad_n([f(V3::ZERO), f(d[i]), f(d[(i + 1) % d.len()]), f(V3::ZERO)], V3::UP, [0.0, 1.0, 1.0, 0.42]);
        }
    }
    let white = [0.97, 0.97, 0.95, 1.0];
    for k in 0..56 {
        let a = k as f32 * TAU / 56.0;
        if lago::lookout_gap(a) {
            continue;
        }
        let (n, t) = (v3(a.cos(), 0.0, a.sin()), v3(-a.sin(), 0.0, a.cos()));
        let p = c + n * (r + 0.05);
        let ax = [t, V3::UP, n];
        g.set(m::PLAIN).obox(p - V3::UP * 0.18, ax, [0.37, 0.42, 0.14], white);
        g.obox(p + V3::UP * 0.96, ax, [0.37, 0.06, 0.15], white);
        for q in [-0.18f32, 0.18] {
            g.cylinder(p + t * q + V3::UP * 0.24, p + t * q + V3::UP * 0.9, 0.075, 0.055, 8, white, false);
        }
    }

    // Glorieta, plaza roja, skate, plazoleta y parque infantil
    let rect = |[x0, x1, z0, z1]: [f32; 4]| vec![v3(x0, 0.0, z0), v3(x1, 0.0, z0), v3(x1, 0.0, z1), v3(x0, 0.0, z1)];
    slab(g, m::ASHLAR, &rect(lago::RED_SQUARE), 0.03, brick);
    slab(g, m::ASHLAR, &rect(lago::SKATE), 0.03, [0.98, 0.98, 1.0, 1.0]);
    slab(g, m::ASHLAR, &disc(lago::ROUND.0, lago::ROUND.1), 0.03, [1.0, 0.80, 0.70, 1.0]);
    slab(g, m::ASHLAR, &disc(lago::ROUND.0, lago::ROUND.1 - 1.1), 0.05, [0.80, 0.84, 0.90, 1.0]);
    slab(g, m::ASHLAR, &rect(lago::PLAYGROUND), 0.03, [0.62, 0.86, 0.66, 1.0]);

    // Caucho gris a manchas bajo las redes
    let blob = |x: f32, z: f32, a: f32, b: f32| -> Vec<V3> { (0..32).map(|k| k as f32 * TAU / 32.0).map(|t| v3(x + t.cos() * a * (1.0 + 0.13 * (3.0 * t).sin()), 0.0, z + t.sin() * b * (1.0 + 0.10 * (2.0 * t).cos()))).collect() };
    let [a, b] = lago::NETS;
    slab(g, m::PLAIN, &blob(a.x, (a.z + b.z) * 0.5, 3.3, 5.6), 0.03, [0.27, 0.29, 0.33, 1.0]);
    for (x, z, p, q) in [(1.2, 1.8, 1.7, 1.1), (-1.3, -1.2, 1.4, 1.6), (0.9, -5.6, 1.9, 1.3), (-1.6, -7.6, 1.1, 1.0)] {
        slab(g, m::PLAIN, &blob(a.x + x, a.z + z, p, q), 0.045, [0.62, 0.64, 0.66, 1.0]);
    }
    // Asfalto de la avenida y de las calles de detrás
    let tar = [0.40, 0.41, 0.44, 1.0];
    let ([a0, a1], [t0, t1]) = (lago::AVENUE, lago::STREET);
    slab(g, m::PLAIN, &rect([a0 + 1.4, a1 - 1.4, -t0, t0]), 0.02, tar);
    for s in [-1.0f32, 1.0] {
        slab(g, m::PLAIN, &rect([a0 + 1.4, 55.0, (s * t0).min(s * t1) + 1.4, (s * t0).max(s * t1) - 1.4]), 0.022, tar);
    }
    // Rampas del skate: ladrillo por detrás, con la pintura azul saltada
    for (x, dir) in [(-50.6f32, -1.0f32), (-44.0, 1.0)] {
        let (z0, z1) = (-14.5, -8.0);
        let (p, q) = (v3(x, 0.03, z0), v3(x + dir * 2.4, 1.5, z0));
        let l = V3::Z * (z1 - z0);
        g.set(m::ASHLAR).next_id();
        g.auto = false;
        g.quad_n([p, p + l, q + l, q], v3(-dir * 0.53, 0.85, 0.0), [0.92, 0.92, 0.94, 1.0]);
        g.auto = true;
        g.set(m::PLASTER);
        let foot = v3(q.x, 0.0, z0);
        g.quad_n([foot, foot + l, q + l, q], V3::X * dir, WHITE);
        for (z, n) in [(0.0, -V3::Z), (z1 - z0, V3::Z)] {
            let o = V3::Z * z;
            g.quad_n([p + o, foot + o, q + o, q + o], n, WHITE);
        }
        for k in 0..14 {
            let (h, z) = (hash3(v3(k as f32, dir, 1.0)), hash3(v3(k as f32, dir, 2.0)));
            g.set(m::PLAIN).quad(v3(q.x + dir * 0.012, 0.2 + h * 1.05, z0 + 0.6 + z * 5.3), V3::Z * (0.15 + 0.4 * h), V3::UP * (0.05 + 0.13 * z), V3::X * dir, [0.20, 0.50, 0.78, 1.0]);
        }
    }

    // Primavera: margaritas y dientes de león a corros, y pétalos al pie de los frutales
    let mut rng = Rng::new(56218);
    let speck = |g: &mut Geo, q: V3, l: f32, y: f32, col: Col| {
        if w.floor_at(q) < 0.0 || lago::shore(q.x, q.z) > -0.4 || !w.body_free(q, 0.05, 0.3) {
            return;
        }
        g.set(m::PLAIN);
        g.auto = false;
        // Del número del suelo: sin contorno de tinta
        g.id = 0.42;
        let (e, f, q) = (V3::X * l, V3::Z * l, q + V3::UP * y);
        g.quad_n([q - e, q - f, q + e, q + f], V3::UP, col);
        g.auto = true;
    };
    for _ in 0..5200 {
        let q = v3(rng.range(-55.0, 57.0), 0.0, rng.range(-30.0, 30.0));
        if noise2(q.x * 0.22 + 31.0, q.z * 0.22) < 0.52 || ground_mix(w, q.x, q.z).1 < 0.6 {
            continue;
        }
        if rng.chance(0.7) {
            speck(g, q, rng.range(0.045, 0.07), 0.09, [0.98, 0.98, 0.95, 1.0]);
            speck(g, q, 0.02, 0.095, [0.98, 0.80, 0.20, 1.0]);
        } else {
            speck(g, q, rng.range(0.04, 0.06), 0.09, [0.99, 0.84, 0.16, 1.0]);
        }
    }
    for p in &w.props {
        if let Prop::Leafy { pos, tone: Tone::Blossom, .. } = p {
            for _ in 0..45 {
                let (a, d) = (rng.range(0.0, TAU), 0.4 + 3.4 * rng.f());
                speck(g, *pos + v3(a.cos() * d, 0.0, a.sin() * d), rng.range(0.03, 0.055), 0.055, [0.99, 0.80, 0.86, 1.0]);
            }
        }
    }

    // Estanque
    let [x0, x1, z0, z1] = lago::POND;
    g.set(m::WATER).quad_grid(v3(x0, -0.14, z0), V3::X * (x1 - x0), V3::Z * (z1 - z0), V3::UP, [0.34, 0.36, 0.12, 1.0], 9, 4);
    g.set(m::ASHLAR);
    for (a, b) in [([x0 - 0.4, x1 + 0.4], [z0 - 0.4, z0]), ([x0 - 0.4, x1 + 0.4], [z1, z1 + 0.4]), ([x0 - 0.4, x0], [z0, z1]), ([x1, x1 + 0.4], [z0, z1])] {
        g.aabb(&Aabb::new(v3(a[0], -0.36, b[0]), v3(a[1], 0.05, b[1])), lip);
    }
    // Vallita de horquillas blancas
    let (c, hx, hz) = (v3((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5), (x1 - x0) * 0.5 + 0.55, (z1 - z0) * 0.5 + 0.55);
    for (dir, out, half, off) in [(V3::X, V3::Z, hx, hz), (V3::X, -V3::Z, hx, hz), (V3::Z, V3::X, hz, hx), (V3::Z, -V3::X, hz, hx)] {
        let n = (half * 2.0 / 0.34) as usize;
        for k in 0..n {
            let p = c + out * off + dir * (-half + 0.34 * (k as f32 + 0.5));
            let (a, b) = (p - dir * 0.12, p + dir * 0.12);
            g.set(m::PLAIN);
            for (s, e) in [(a, a + V3::UP * 0.3), (b, b + V3::UP * 0.3), (a + V3::UP * 0.3, b + V3::UP * 0.3)] {
                g.cylinder(s, e, 0.022, 0.022, 5, white, false);
            }
        }
    }
}

/// Tonel tumbado: duelas abombadas, aros de hierro y tapas.
fn cask(g: &mut Geo, c: V3, r: f32, along_x: bool) {
    let d = if along_x { V3::X } else { V3::Z };
    let o = c + V3::UP * (r * 0.98);
    let l = r * 1.15;
    let oak = shade([0.84, 0.64, 0.46, 1.0], 0.88 + 0.24 * hash3(c));
    let id = g.id;
    let radius = |t: f32| r * (0.98 - 0.17 * t * t);
    g.set(m::WOOD);
    for k in 0..6 {
        let (a, b) = (k as f32 / 3.0 - 1.0, (k + 1) as f32 / 3.0 - 1.0);
        g.id = id;
        g.auto = false;
        g.cylinder(o + d * (a * l), o + d * (b * l), radius(a), radius(b), 20, oak, false);
    }
    g.auto = true;
    for s in [-1.0f32, 1.0] {
        g.cylinder(o + d * (s * l * 0.96), o + d * (s * l * 0.93), radius(1.0) * 0.96, radius(1.0) * 0.96, 20, shade(oak, 0.78), true);
    }
    g.set(m::METAL);
    for t in [-0.93f32, -0.45, 0.45, 0.93] {
        g.cylinder(o + d * ((t - 0.05) * l), o + d * ((t + 0.05) * l), radius(t) + 0.015, radius(t) + 0.015, 20, [0.27, 0.26, 0.28, 1.0], false);
    }
    // Calzos
    let side = V3::UP.cross(d);
    for t in [-0.6f32, 0.6] {
        for s in [-1.0f32, 1.0] {
            g.set(m::WOOD).obox(c + d * (t * l) + side * (s * r * 0.62) + V3::UP * 0.07, [d, V3::UP, side], [0.09, 0.09, 0.16], [0.6, 0.5, 0.42, 1.0]);
        }
    }
}

/// Cepas en espaldera: postes, sarmientos y pámpanos de otoño.
fn vines(g: &mut Geo, b: &Aabb, map: u32, rng: &mut Rng) {
    let garden = matches!(map, LAKE | RHINE);
    let s = b.size();
    let (along, len) = if s.x > s.z { (V3::X, s.x) } else { (V3::Z, s.z) };
    let side = V3::UP.cross(along);
    let a = v3(b.center().x, 0.0, b.center().z) - along * (len * 0.5);
    let n = (len / 2.6).round().max(1.0) as usize;
    // En un jardín es un seto recortado: sin postes ni cepas
    for k in 0..if garden { 0 } else { n + 1 } {
        let p = a + along * (len * k as f32 / n as f32);
        g.set(m::WOOD).obox(p + V3::UP * 0.8, IDENT, [0.045, 0.8, 0.045], [0.74, 0.66, 0.58, 1.0]);
    }
    // Relleno oscuro: por entre las hojas no se ve, igual que no se dispara
    g.set(m::LEAVES).aabb(&Aabb::new(b.min + v3(0.16, 0.0, 0.16), b.max - v3(0.16, 0.22, 0.16)), if map == RHINE { [0.20, 0.31, 0.15, 1.0] } else if garden { [0.10, 0.17, 0.09, 1.0] } else { [0.34, 0.16, 0.10, 1.0] });
    let id = g.id;
    for k in 0..if garden { 0 } else { (len / 1.3) as usize } {
        let p = a + along * ((k as f32 + 0.5) * 1.3 + rng.range(-0.15, 0.15));
        g.id = id;
        g.auto = false;
        g.set(m::WOOD).cylinder(p, p + v3(rng.range(-0.1, 0.1), 0.55, rng.range(-0.1, 0.1)), 0.06, 0.035, 6, [0.46, 0.36, 0.30, 1.0], false);
    }
    g.set(m::CARD);
    let dense = if garden { 8.0 } else { 3.4 };
    for k in 0..(len * dense) as usize {
        let q = a + along * ((k as f32 + rng.f()) / dense);
        g.id = (id + ((k / 5) as f32) * 0.17).fract();
        for sg in [-1.0f32, 1.0] {
            let nn = (side * sg + V3::UP * rng.range(0.1, 0.6)).norm();
            let r = rng.range(0.34, 0.5);
            let y = if garden { rng.range(0.15, b.max.y) } else { rng.range(0.4, 1.2) };
            let l = 0.8 + 0.25 * y / 1.2;
            // Los altos son de hiedra; los bajos, de fotinia: brotes rojizos sobre hoja verde
            let t = if map == RHINE { [0.92, 0.96, 0.88] } else if !garden { [1.0; 3] } else if rng.chance(0.55) { if b.max.y > 1.2 { [0.22, 0.36, 0.17] } else { [0.50, 0.26, 0.17] } } else { [0.32, 0.42, 0.18] };
            g.sprig(q + side * (sg * rng.range(0.14, 0.3)) + V3::UP * y, r, nn, if garden { LEAF[rng.index(2)] } else { [IVY, LEAF[1], LEAF[0]][rng.index(5).min(2) % 3] }, [l * t[0], l * t[1], l * t[2], 1.0]);
        }
    }
    g.auto = true;
}

/// Obús de 105 en su pozo: ruedas, escudo, tubo con freno de boca y mástiles abiertos.
fn howitzer(g: &mut Geo, c: V3) {
    let (grey, dark, steel) = ([0.40, 0.41, 0.33, 1.0], [0.19, 0.19, 0.19, 1.0], [0.27, 0.28, 0.27, 1.0]);
    let at = |x: f32, y: f32, z: f32| c + v3(x, y, z);
    g.set(m::METAL);
    for s in [-1.0f32, 1.0] {
        let (a, b) = (at(s * 0.78, 0.66, 0.0), at(s * 0.98, 0.66, 0.0));
        g.cylinder(a, b, 0.66, 0.66, 24, dark, true);
        g.cylinder(b, b + V3::X * (s * 0.03), 0.52, 0.5, 24, grey, true);
        g.cylinder(b + V3::X * (s * 0.02), b + V3::X * (s * 0.09), 0.16, 0.11, 12, steel, true);
        for k in 0..8 {
            let a = k as f32 * TAU / 8.0;
            let q = b + v3(s * 0.03, a.sin() * 0.33, a.cos() * 0.33);
            g.cylinder(q, q + V3::X * (s * 0.02), 0.075, 0.075, 10, dark, true);
        }
        // Mástiles hacia atrás, con su reja clavada
        let (p, q) = (at(s * 0.3, 0.5, 0.25), at(s * 1.35, 0.1, 3.1));
        g.cylinder(p, q, 0.10, 0.075, 10, grey, true);
        g.obox(q + V3::UP * 0.05, IDENT, [0.22, 0.17, 0.05], steel);
    }
    g.cylinder(at(-0.8, 0.62, 0.0), at(0.8, 0.62, 0.0), 0.08, 0.08, 10, steel, false);
    g.obox(at(0.0, 0.82, 0.15), IDENT, [0.28, 0.22, 0.5], grey);
    // Escudo en dos hojas inclinadas, con el hueco del tubo
    let up = v3(0.0, 0.96, 0.28).norm();
    for s in [-1.0f32, 1.0] {
        g.obox(at(s * 0.62, 1.0, -0.24), [V3::X, up, V3::X.cross(up)], [0.42, 0.52, 0.025], grey);
        g.obox(at(s * 0.62, 1.55, -0.07), [V3::X, up, V3::X.cross(up)], [0.36, 0.10, 0.025], grey);
    }
    // Tubo, recuperadores y cierre
    let dir = v3(0.0, 0.13, -1.0).norm();
    let o = at(0.0, 1.02, 0.35);
    g.cylinder(o, o + dir * 1.3, 0.125, 0.115, 16, steel, true);
    g.cylinder(o + dir * 1.3, o + dir * 2.95, 0.10, 0.082, 16, steel, true);
    g.cylinder(o + dir * 2.85, o + dir * 3.2, 0.135, 0.135, 16, dark, true);
    for d in [-0.17f32, 0.17] {
        g.cylinder(o + V3::UP * d - dir * 0.1, o + V3::UP * d + dir * 1.55, 0.075, 0.075, 12, grey, true);
    }
    g.obox(o - dir * 0.12, [V3::X, V3::UP, V3::Z], [0.17, 0.17, 0.2], dark);
    // Vainas en el suelo
    for (x, z, a) in [(1.5f32, 1.4f32, 0.3f32), (1.3, 1.9, 1.2), (1.9, 2.1, 2.2), (-1.7, 1.2, 0.8)] {
        let p = at(x, 0.07, z);
        g.cylinder(p, p + v3(a.cos(), 0.0, a.sin()) * 0.4, 0.06, 0.055, 10, [0.80, 0.62, 0.30, 1.0], true);
    }
}

/// Vagones y locomotora, a lo largo de X.
fn car(g: &mut Geo, c: V3, kind: Car) {
    let l = kind.len() * 0.5;
    let h = estacion::HALF;
    let (iron, dark) = ([0.27, 0.26, 0.28, 1.0], [0.16, 0.15, 0.17, 1.0]);
    let bx = |g: &mut Geo, a: (f32, f32, f32), b: (f32, f32, f32), col: Col| g.aabb(&Aabb::new(c + v3(a.0, a.1, a.2), c + v3(b.0, b.1, b.2)), col);
    let wheel = |g: &mut Geo, x: f32, r: f32| {
        for s in [-1.0f32, 1.0] {
            let (a, b) = (c + v3(x, r + 0.18, s * 0.68), c + v3(x, r + 0.18, s * 0.84));
            g.set(m::METAL).cylinder(a, b, r, r, 18, iron, true);
            g.cylinder(b, b + V3::Z * (s * 0.05), r * 0.3, r * 0.22, 10, dark, true);
        }
    };
    // Bastidor: tapa la vista por debajo, igual que la colisión
    g.set(m::METAL);
    bx(g, (-l, 0.72, -h + 0.1), (l, 0.98, h - 0.1), iron);
    bx(g, (-l + 0.3, 0.05, -0.6), (l - 0.3, 0.75, 0.6), dark);
    for s in [-1.0f32, 1.0] {
        for z in [-0.75f32, 0.75] {
            g.set(m::METAL).cylinder(c + v3(s * l, 0.85, z), c + v3(s * (l + 0.28), 0.85, z), 0.06, 0.17, 10, iron, true);
        }
    }
    let red = shade([0.82, 0.46, 0.36, 1.0], 0.9 + 0.25 * hash3(c));
    match kind {
        Car::Closed | Car::Open => {
            for x in [-l + 1.3, -l + 2.7, l - 2.7, l - 1.3] {
                wheel(g, x, 0.38);
            }
            g.set(m::WOOD);
            bx(g, (-l, 0.95, -h), (l, 1.0, h), red);
            bx(g, (-l, 3.3, -h), (l, 3.42, h), red);
            // Techo abombado
            for (k, w) in [(0.0f32, 1.48f32), (0.09, 1.15), (0.17, 0.7)] {
                bx(g, (-l - 0.08, 3.4 + k, -w), (l + 0.08, 3.5 + k, w), shade(red, 0.75));
            }
            let door = if kind == Car::Open { 1.2 } else { 0.0 };
            if kind == Car::Open {
                // Suelo de tablas de color liso: es el material en el que no se posa la nieve. Algo más alto que la caja, que se comba
                g.set(m::PLAIN);
                for k in 0..15 {
                    let (x0, x1) = (lerp(-l + 0.12, l - 0.12, k as f32 / 15.0), lerp(-l + 0.12, l - 0.12, (k + 1) as f32 / 15.0));
                    bx(g, (x0, 1.0, -h + 0.13), (x1, 1.045, h - 0.13), shade([0.47, 0.33, 0.25, 1.0], 0.88 + 0.24 * hash3(v3(c.x, k as f32, c.z))));
                }
                g.set(m::WOOD);
            }
            for s in [-1.0f32, 1.0] {
                bx(g, (s * l - 0.06 * (1.0 + s), 1.0, -h), (s * l + 0.06 * (1.0 - s), 3.3, h), red);
                let z = |out: f32| s * (h - 0.12 + out);
                // Costados de tablas, con listones de refuerzo
                let mut x = -l;
                while x < l - 0.01 {
                    let e = (x + 0.49).min(l);
                    if e <= -door || x >= door || door == 0.0 {
                        bx(g, (x.max(if x < 0.0 { -l } else { door }), 1.0, z(0.0)), (if x < 0.0 && door > 0.0 { e.min(-door) } else { e }, 3.3, z(0.12)), shade(red, 0.88 + 0.22 * hash3(v3(c.x + x, s, c.z))));
                    } else if x < -door {
                        bx(g, (x, 1.0, z(0.0)), (-door, 3.3, z(0.12)), red);
                    } else if e > door {
                        bx(g, (door, 1.0, z(0.0)), (e, 3.3, z(0.12)), red);
                    }
                    x += 0.49;
                }
                for q in [-l + 0.08, -l * 0.55, l * 0.55, l - 0.08] {
                    bx(g, (q - 0.07, 1.0, z(0.12)), (q + 0.07, 3.3, z(0.18)), shade(red, 0.62));
                }
                // Hoja de la puerta: cerrada, o corrida a un lado
                let dx = if door > 0.0 { 2.45 } else { 0.0 };
                bx(g, (dx - 1.2, 1.05, z(0.12)), (dx + 1.2, 3.25, z(0.2)), shade(red, 0.84));
                for y in [1.15f32, 2.1, 3.05] {
                    bx(g, (dx - 1.2, y, z(0.2)), (dx + 1.2, y + 0.11, z(0.24)), shade(red, 0.6));
                }
                g.set(m::METAL);
                bx(g, (-1.4, 3.3, z(0.12)), (3.8, 3.36, z(0.26)), iron);
                g.set(m::WOOD);
            }
        }
        Car::Flat => {
            for x in [-l + 1.2, l - 1.2] {
                wheel(g, x, 0.38);
            }
            g.set(m::WOOD);
            bx(g, (-l, 0.95, -h), (l, 1.0, h), [0.78, 0.68, 0.58, 1.0]);
            for x in [-l + 0.2, -1.6, 1.6, l - 0.2] {
                for s in [-1.0f32, 1.0] {
                    bx(g, (x - 0.06, 0.8, s * h - 0.05), (x + 0.06, 1.35, s * h + 0.05), [0.6, 0.5, 0.42, 1.0]);
                }
            }
        }
        Car::Tank => {
            for x in [-l + 1.3, -l + 2.7, l - 2.7, l - 1.3] {
                wheel(g, x, 0.38);
            }
            let green = [0.34, 0.38, 0.32, 1.0];
            g.set(m::METAL).cylinder(c + v3(-l + 0.55, 2.15, 0.0), c + v3(l - 0.55, 2.15, 0.0), 1.18, 1.18, 24, green, true);
            g.cylinder(c + V3::UP * 3.2, c + V3::UP * 3.65, 0.42, 0.42, 14, green, true);
            for x in [-l + 1.4, 0.0, l - 1.4] {
                g.cylinder(c + v3(x - 0.06, 2.15, 0.0), c + v3(x + 0.06, 2.15, 0.0), 1.22, 1.22, 24, iron, false);
            }
        }
        Car::Engine(d) => {
            // `f` va de la chimenea (0) a la cabina
            let x = |f: f32| (-l + f) * d;
            let span = |a: f32, b: f32| (x(a).min(x(b)), x(a).max(x(b)));
            for f in [3.6f32, 5.4, 7.2] {
                wheel(g, x(f), 0.68);
            }
            wheel(g, x(1.5), 0.38);
            wheel(g, x(10.6), 0.45);
            g.set(m::METAL);
            let (a, b) = span(0.2, 9.4);
            bx(g, (a, 1.25, -h), (b, 1.34, h), iron);
            for s in [-1.0f32, 1.0] {
                g.obox(c + v3(x(5.4), 0.86, s * 1.02), IDENT, [2.1, 0.07, 0.04], [0.62, 0.60, 0.60, 1.0]);
                g.cylinder(c + v3(x(0.9), 0.95, s * 1.08), c + v3(x(2.3), 0.95, s * 1.08), 0.3, 0.3, 14, iron, true);
            }
            let boiler = [0.21, 0.23, 0.24, 1.0];
            let p = |f: f32, y: f32| c + v3(x(f), y, 0.0);
            g.cylinder(p(0.4, 2.25), p(9.3, 2.25), 0.95, 0.95, 24, boiler, true);
            g.cylinder(p(0.22, 2.25), p(0.42, 2.25), 0.78, 0.9, 24, dark, true);
            for f in [1.9f32, 3.8, 5.7, 7.6] {
                g.cylinder(p(f, 2.25), p(f + 0.1, 2.25), 0.98, 0.98, 24, iron, false);
            }
            for (f, r, y) in [(1.1f32, 0.3f32, 4.1f32), (3.4, 0.36, 3.55), (6.2, 0.4, 3.6)] {
                g.cylinder(p(f, 3.0), p(f, y), r, if f < 2.0 { r * 1.25 } else { r * 0.8 }, 16, boiler, true);
            }
            g.set(m::PLAIN).cylinder(p(0.05, 3.35), p(0.4, 3.35), 0.24, 0.24, 14, [0.92, 0.88, 0.70, 1.0], true);
            g.set(m::METAL);
            let (a, b) = span(9.1, 12.5);
            bx(g, (a, 1.3, -h), (b, 3.75, h), boiler);
            bx(g, (a - 0.2, 3.75, -h - 0.12), (b + 0.2, 3.9, h + 0.12), dark);
            let (a, b) = span(10.0, 11.3);
            bx(g, (a, 2.5, -h - 0.03), (b, 3.3, h + 0.03), [0.12, 0.13, 0.17, 1.0]);
            // Topes rojos
            let (a, b) = span(0.0, 0.2);
            bx(g, (a, 0.55, -h), (b, 1.25, h), [0.62, 0.20, 0.16, 1.0]);
        }
    }
}

/// Paracaídas de seda, a gajos: desinflado en el suelo o colgando de una pared.
fn chute(g: &mut Geo, c: V3, out: V3, r: f32, green: bool) {
    const N: usize = 20;
    const R: usize = 7;
    let hang = out.len_sq() > 0.5;
    let side = if hang { V3::UP.cross(out).norm() } else { V3::X };
    let at = |i: usize, j: usize| {
        let (a, t) = (i as f32 / N as f32 * TAU, j as f32 / R as f32);
        // Pliegues: más hondos hacia el borde
        let f = 0.5 + 0.5 * (a * N as f32 * 0.5).cos();
        let wild = noise2(a.cos() * 1.7 + c.x, a.sin() * 1.7 + c.z) - 0.5;
        if hang {
            let u = a.sin() * r * (0.25 + 0.75 * t) * (1.0 - 0.35 * t * t);
            c + side * (u + wild * t * 0.7) - V3::UP * (t * r * 1.9 * (0.72 + 0.28 * a.cos() + wild * 0.5)) + out * (0.12 + 0.55 * (t * 3.0).sin() * a.cos().max(0.0) + 0.16 * f * t)
        } else {
            let d = r * t * (1.0 + 0.35 * wild);
            // Más bajo que alguien tumbado: que no esconda a nadie
            let y = (0.34 * (1.0 - t * t) * (1.0 + 1.6 * (noise2(a.cos() * t * 2.0 + c.z, a.sin() * t * 2.0 + c.x) - 0.5)) + 0.13 * f * t).max(0.03);
            c + v3(a.cos() * d, y, a.sin() * d)
        }
    };
    let col = |i: usize| {
        let k = if i % 2 == 0 { 1.0 } else { 0.9 };
        if green { [0.42 * k, 0.50 * k, 0.30 * k, 1.0] } else { [0.97 * k, 0.94 * k, 0.86 * k, 1.0] }
    };
    g.set(m::CLOTH);
    let id = g.id;
    g.auto = false;
    for i in 0..N {
        g.id = (id + (i % 2) as f32 * 0.09).fract();
        for j in 0..R {
            let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let n = (q[2] - q[0]).cross(q[3] - q[1]).norm();
            let toward = if hang { out } else { V3::UP };
            g.quad_n(q, if n.dot(toward) < 0.0 { -n } else { n }, col(i));
        }
    }
    // Cordones hasta el arnés
    let end = if hang { c - V3::UP * (r * 2.9) + out * 0.5 } else { c + v3(r * 1.9, 0.12, r * 0.7) };
    for i in (0..N).step_by(2) {
        g.id = (id + 0.4).fract();
        let p = at(i, R);
        // En el suelo, los del lado contrario quedan debajo de la seda
        if !hang && (p - c).dot(end - c) < 0.0 {
            continue;
        }
        g.cylinder(p, end, 0.014, 0.014, 4, [0.86, 0.82, 0.70, 1.0], false);
    }
    g.auto = true;
    g.obox(end, IDENT, [0.13, 0.18, 0.10], [0.42, 0.40, 0.26, 1.0]);
}

/// Planeador de asalto de lona y madera, con las franjas de la invasión.
fn glider(g: &mut Geo, c: V3, dir: f32) {
    let (olive, white, black) = ([0.38, 0.41, 0.26, 1.0], [0.92, 0.90, 0.84, 1.0], [0.15, 0.14, 0.15, 1.0]);
    let at = |x: f32, y: f32, z: f32| c + v3(x * dir, y, z);
    g.set(m::CLOTH);
    // Fuselaje: aros de la cola al morro (x, alto del eje, radio)
    let rings = [(-6.6f32, 1.5f32, 0.12f32), (-4.6, 1.35, 0.42), (-2.4, 1.18, 0.78), (0.0, 1.08, 1.02), (2.6, 1.06, 1.08), (4.2, 1.02, 1.02), (5.1, 0.92, 0.72), (5.5, 0.85, 0.30)];
    let id = g.id;
    for q in rings.windows(2) {
        let (a, b) = (q[0], q[1]);
        // Tres franjas negras y blancas delante de la cola
        let bands: Vec<(f32, f32, Col)> = if a.0 == -4.6 { (0..5).map(|k| (k as f32 / 5.0, (k + 1) as f32 / 5.0, if k % 2 == 0 { white } else { black })).collect() } else { vec![(0.0, 1.0, olive)] };
        for (f0, f1, col) in bands {
            let p = |f: f32| (at(lerp(a.0, b.0, f), lerp(a.1, b.1, f), 0.0), lerp(a.2, b.2, f));
            let ((p0, r0), (p1, r1)) = (p(f0), p(f1));
            g.id = id;
            g.auto = false;
            g.cylinder(p0, p1, r0, r1, 18, col, b.0 > 5.4 || a.0 < -6.5);
        }
    }
    g.auto = true;
    // Cristales del morro
    for z in [-0.42f32, 0.42] {
        g.set(m::PLAIN).obox(at(4.72, 1.42, z), [v3(0.75 * dir, -0.66, 0.0), v3(0.66 * dir, 0.75, 0.0), V3::Z], [0.42, 0.07, 0.34], [0.46, 0.60, 0.68, 1.0]);
    }
    // Ala: entera a un lado y partida al otro
    g.set(m::CLOTH);
    for (z0, z1, col) in [(-10.5f32, -5.6f32, olive), (-5.6, -5.0, white), (-5.0, -4.4, black), (-4.4, -3.8, white), (-3.8, -3.2, black), (-3.2, -2.6, white), (-2.6, 2.6, olive), (2.6, 3.2, white), (3.2, 3.8, black), (3.8, 4.4, white), (4.4, 7.0, olive)] {
        g.aabb(&Aabb::new(at(-0.2, 2.14, z0), at(2.4, 2.34, z1)), col);
    }
    for s in [-1.0f32, 1.0] {
        g.set(m::METAL).cylinder(at(1.1, 0.75, s * 0.95), at(1.1, 2.15, s * 4.0), 0.05, 0.05, 6, olive, false);
    }
    g.set(m::CLOTH);
    // El trozo que se ha partido, caído de punta
    g.obox(at(0.6, 0.62, 9.2), [v3(dir, 0.0, 0.12), v3(0.0, 0.94, 0.34), v3(-0.12 * dir, -0.34, 0.94)], [1.25, 0.1, 1.7], olive);
    // Cola
    g.obox(at(-6.1, 2.2, 0.0), IDENT, [0.75, 0.95, 0.07], olive);
    g.obox(at(-6.0, 1.5, 0.0), IDENT, [0.6, 0.06, 2.0], olive);
    // Portón abierto y listones astillados
    g.set(m::WOOD);
    for (x, z, a) in [(2.6f32, 7.3f32, 0.5f32), (1.6, 7.4, -0.3), (0.6, 7.3, 0.2)] {
        g.obox(at(x - 0.4, 2.24, z), [V3::X, V3::UP, v3(a * 0.4, 0.0, 1.0).norm()], [0.05, 0.05, 0.45], [0.85, 0.72, 0.52, 1.0]);
    }
}

/// Palmera: tronco a anillos, un poco vencido, y penacho de hojas caídas.
fn palm(g: &mut Geo, pos: V3, h: f32, rng: &mut Rng) {
    let lean = v3(rng.range(-0.5, 0.5), 0.0, rng.range(-0.5, 0.5));
    let on = |t: f32| pos + V3::UP * (h * t) + lean * (t * t);
    g.set(m::BARK);
    let id = g.id;
    for k in 0..9 {
        g.id = id;
        g.auto = false;
        let (a, b) = (k as f32 / 9.0, (k + 1) as f32 / 9.0);
        g.cylinder(on(a), on(b), 0.19 - 0.05 * a, 0.23 - 0.05 * a, 9, [0.62, 0.46, 0.32, 1.0], false);
    }
    let top = on(1.0);
    g.set(m::CARD);
    for k in 0..15 {
        // Las de dentro, más tiesas y claras
        let inner = k >= 9;
        let a = k as f32 * 2.4 + rng.range(-0.2, 0.2);
        let out = v3(a.cos(), 0.0, a.sin());
        let side = V3::UP.cross(out);
        let mut up = if inner { 0.95 } else { 0.35 };
        let mut p = top;
        let l = rng.range(0.92, 1.12) * if inner { 0.8 } else { 1.0 };
        let c = if inner { 1.1 } else { 0.92 };
        g.id = (id + 0.2 + k as f32 * 0.13).fract();
        for s in 0..4 {
            let d = (out + V3::UP * up).norm() * (0.72 * l);
            let n = side.cross(d).norm();
            let n = if n.y < 0.0 { -n } else { n };
            let [u0, v0, u1, v1] = FROND;
            let uv = [lerp(u0, u1, s as f32 / 4.0), v0, lerp(u0, u1, (s + 1) as f32 / 4.0), v1];
            g.card(p + d * 0.5, d * 0.5, side * 0.46, n, uv, [c, c, c, 1.0]);
            p += d;
            up -= 0.55;
        }
    }
    g.auto = true;
}

fn blocks(g: &mut Geo, w: &World) {
    for b in &w.blocks {
        if b.hidden {
            continue;
        }
        let (mt, col) = material(b.mat);
        g.set(mt);
        let start = g.v.len();
        let cell = if b.b.size().x.max(b.b.size().z) > 2.0 { 1.4 } else { 0.0 };
        // Bordes de las cajas que tocan a esta: también se corta por ellos
        let mut extra = [Vec::new(), Vec::new(), Vec::new()];
        let mut touching = Vec::new();
        let grown = Aabb { min: b.b.min - v3(0.02, 0.02, 0.02), max: b.b.max + v3(0.02, 0.02, 0.02) };
        for o in &w.blocks {
            if o.hidden || std::ptr::eq(o, b) || !grown.overlaps(&o.b) {
                continue;
            }
            for (k, e) in extra.iter_mut().enumerate() {
                e.push(o.b.min.get(k));
                e.push(o.b.max.get(k));
            }
            touching.push(o.b);
        }
        let col = match b.mat {
            Mat::Wood => shade(col, 0.82 + 0.3 * hash3(b.b.min)),
            // El techo de la bodega es el empedrado de la plaza
            Mat::Ground if w.map_id == BURGUNDY => [1.0, 0.0, 1.0, 1.0],
            Mat::Plaster => w.props.iter().find_map(|p| matches!(p, Prop::House(h) if h.x0 <= b.b.min.x + 0.01 && h.x1 >= b.b.max.x - 0.01 && h.z0 <= b.b.min.z + 0.01 && h.z1 >= b.b.max.z - 0.01).then(|| if let Prop::House(h) = p { house_tint(h) } else { col })).unwrap_or(col),
            _ => col,
        };
        g.aabb_sub(&b.b, col, cell, &extra, &touching);
        if b.ruin {
            // Borde superior roto
            for vx in &mut g.v[start..] {
                if vx.p.y > b.b.max.y - 0.01 {
                    vx.p.y -= (0.7 * noise2(vx.p.x * 1.3 + 3.0, vx.p.z * 1.3)).min(b.b.size().y * 0.5);
                }
            }
        }
        let s = b.b.size();
        if b.mat == Mat::Wood && (s.x - 0.9).abs() < 0.01 && (s.y - 0.9).abs() < 0.01 {
            crate_frame(g, &b.b, [0.78, 0.74, 0.70, 1.0]);
        }
    }
}

/// Tono del revoco: cada casa el suyo.
fn house_tint(h: &House) -> Col {
    if h.basque() {
        // Ocre, salmón, hueso, verde salvia, almagre, azul gris y vainilla
        let t = [[1.0, 0.82, 0.50], [1.0, 0.72, 0.58], [1.04, 1.0, 0.90], [0.76, 0.88, 0.70], [0.88, 0.54, 0.42], [0.76, 0.86, 0.96], [1.02, 0.90, 0.68]][(h.seed % 7) as usize];
        return [t[0], t[1], t[2], 1.0];
    }
    if h.neva() {
        // Ocre imperial, rosa, pistacho, azul pálido, teja y crema
        let t = [[1.0, 0.80, 0.46], [0.98, 0.70, 0.62], [0.72, 0.86, 0.66], [0.68, 0.82, 0.94], [0.94, 0.70, 0.56], [1.0, 0.92, 0.72]][(h.seed % 6) as usize];
        return [t[0], t[1], t[2], 1.0];
    }
    if h.timbered() {
        let t = [[1.03, 1.0, 0.93], [1.02, 0.94, 0.78], [1.0, 0.86, 0.78], [0.98, 0.90, 0.72], [0.92, 0.96, 0.90]][(h.seed % 5) as usize];
        return [t[0], t[1], t[2], 1.0];
    }
    // Crema, ocre, rosa viejo, gris verdoso, azulado, blanco y melocotón
    let t = [[1.0, 0.98, 0.93], [1.0, 0.88, 0.66], [0.98, 0.82, 0.74], [0.86, 0.93, 0.84], [0.86, 0.92, 0.98], [1.02, 1.02, 1.02], [1.02, 0.90, 0.78]][(h.seed % 7) as usize];
    [t[0], t[1], t[2], 1.0]
}

fn house(g: &mut Geo, w: &World, h: &House, rng: &mut Rng) {
    let eaves = h.eaves();
    let backdrop = h.kind == Kind::Backdrop;
    if backdrop {
        let (mt, _) = material(h.mat);
        g.set(mt).aabb_sub(&Aabb::new(v3(h.x0, 0.0, h.z0), v3(h.x1, eaves, h.z1)), house_tint(h), 3.4, &Default::default(), &[]);
    }
    let lake = w.map_id == LAKE;
    let flat = lake && !h.terraced();
    if flat && h.kind != Kind::Ruin {
        // Azotea con pretil y casetón de la escalera
        g.set(m::ASHLAR).aabb(&Aabb::new(v3(h.x0 - 0.12, eaves, h.z0 - 0.12), v3(h.x1 + 0.12, eaves + 0.7, h.z1 + 0.12)), TRIM);
        if h.floors > 3 {
            let c = v3((h.x0 + h.x1) * 0.5, eaves + 0.7, (h.z0 + h.z1) * 0.5);
            g.set(m::PLASTER).aabb(&Aabb::new(c - v3(2.6, 0.0, 2.0), c + v3(2.6, 2.4, 2.0)), WHITE);
        }
    } else if h.kind != Kind::Ruin {
        roof(g, h, rng);
    }
    let houses: Vec<&House> = w.props.iter().filter_map(|p| if let Prop::House(o) = p { Some(o) } else { None }).collect();
    let taken = |p: V3| houses.iter().any(|o| p.x > o.x0 && p.x < o.x1 && p.z > o.z0 && p.z < o.z1 && p.y < o.eaves());
    for side in SIDES {
        if backdrop && !h.doors.contains(&side) {
            continue;
        }
        let n = side.normal();
        let r = side_of(n);
        let (a0, a1, _) = h.wall_line(side);
        // Medianeras: nada que adornar
        if taken(h.at(side, (a0 + a1) * 0.5, 0.5, 0.4)) {
            continue;
        }
        let ax = [r, V3::UP, n];
        let (lo, hi) = if side.along_x() { (h.x0, h.x1) } else { (h.z0, h.z1) };
        let solid_at = |q: f32, y: f32| h.kind != Kind::Ruin || w.blocks.iter().any(|b| !b.hidden && b.b.contains(h.at(side, q, y, -0.2)));
        // Esquinas de sillares alternos (el ladrillo de Barañáin no lleva)
        g.set(m::ASHLAR);
        let old_town = w.map_id == PAMPLONA && h.basque() && h.kind != Kind::Ruin;
        // En el casco viejo solo llevan sillares las casas de piedra
        let mut y = if lake || h.timbered() || old_town && h.mat != Mat::Ashlar { eaves } else { 0.0 };
        let mut long = false;
        while y < eaves - 0.3 {
            let l = if long { 0.62 } else { 0.4 };
            for (q, s) in [(lo, 1.0f32), (hi, -1.0)] {
                if solid_at(q + s * 0.6, y + 0.8) {
                    g.quad(h.at(side, q + s * l * 0.5, y + 0.2, 0.035), r * (l * 0.5), V3::UP * 0.19, n, shade(TRIM, rng.range(0.93, 1.04)));
                }
            }
            y += 0.41;
            long = !long;
        }
        if h.kind != Kind::Ruin && !h.timbered() {
            // Imposta entre pisos y cornisa
            for f in 1..h.floors {
                g.obox(h.at(side, (lo + hi) * 0.5, f as f32 * FLOOR_H + 0.05, 0.03), ax, [(hi - lo) * 0.5 + 0.03, 0.09, 0.05], TRIM);
            }
            g.obox(h.at(side, (lo + hi) * 0.5, eaves - 0.12, 0.08), ax, [(hi - lo) * 0.5 + 0.1, 0.13, 0.1], TRIM);
            if rng.chance(0.7) {
                g.set(m::METAL);
                let q = hi - 0.75;
                g.cylinder(h.at(side, q, 0.1, 0.1), h.at(side, q, eaves, 0.1), 0.055, 0.055, 6, [0.30, 0.30, 0.33, 1.0], false);
            }
        }
        if old_town {
            old_town_front(g, h, side, a0, rng);
        }
        if h.kind != Kind::Ruin && h.timbered() {
            atrezo::timbers(g, h, side, a0);
        }
        if h.kind != Kind::Ruin && h.neva() {
            atrezo::neva(g, h, side, a0);
        }
        for f in 0..h.floors {
            // El porche solo tiene huecos abajo por detrás; sus portales los pone el mapa
            if h.kind == Kind::Porch && f == 0 && n.dot(h.doors[0].normal()) > -0.5 {
                continue;
            }
            let y = f as f32 * FLOOR_H;
            let real = match h.kind {
                Kind::Open => f == 0,
                Kind::Stairs => f < 2,
                Kind::Ruin => true,
                _ => false,
            };
            for (q, door) in h.bays(side) {
                let q = a0 + q;
                let door = door && f == 0;
                let (hw, y0, y1) = if door { (DOOR_W * 0.5, 0.0, DOOR_H) } else { (WIN_W * 0.5, y + WIN_Y0[(f > 0) as usize], y + WIN_Y1) };
                if h.kind == Kind::Ruin && !(solid_at(q, y1 + 0.12) && solid_at(q + hw + 0.1, y0 + 0.8) && solid_at(q - hw - 0.1, y0 + 0.8)) {
                    continue;
                }
                let mid = (y0 + y1) * 0.5;
                let hh = (y1 - y0) * 0.5;
                if old_town && f > 0 && !real {
                    // Lo pone `old_town_front`
                    continue;
                }
                // Marco de sillares, dintel y alféizar
                g.set(m::ASHLAR);
                for s in [-1.0f32, 1.0] {
                    g.obox(h.at(side, q + s * (hw + 0.09), mid, 0.025), ax, [0.1, hh, 0.045], TRIM);
                }
                g.obox(h.at(side, q, y1 + 0.13, 0.04), ax, [hw + 0.28, 0.14, 0.07], TRIM);
                if door {
                    g.obox(h.at(side, q, 0.04, 0.2), ax, [hw + 0.15, 0.05, 0.22], TRIM);
                } else {
                    g.obox(h.at(side, q, y0 - 0.06, 0.09), ax, [hw + 0.24, 0.075, 0.12], TRIM);
                }
                g.set(m::CARD);
                if door {
                    if real {
                        // Hoja abierta hacia dentro
                        g.card(h.at(side, q - hw + 0.03, mid, -WALL_T - hw), n * hw, V3::UP * hh, r, DOOR, WHITE);
                    } else {
                        g.card(h.at(side, q, mid, 0.012), r * hw, V3::UP * hh, n, DOOR, WHITE);
                    }
                    continue;
                }
                if !real {
                    let broken = rng.chance(0.3) as usize;
                    g.card(h.at(side, q, mid, 0.012), r * hw, V3::UP * hh, n, WINDOW[broken], WHITE);
                }
                if lake {
                    if !real && f > 0 && side.along_x() {
                        balcony(g, h, side, q, y, rng);
                    }
                    continue;
                }
                if h.basque() && !real && f > 0 && rng.chance(0.8) {
                    iron_balcony(g, h, side, q, y, rng);
                }
                if h.kind == Kind::Ruin || old_town || h.neva() || snowy(w.map_id) || rng.chance(0.12) {
                    continue;
                }
                for s in [-1.0f32, 1.0] {
                    if rng.chance(0.14) {
                        continue;
                    }
                    // Contraventana abierta contra la pared, alguna descolgada
                    let tilt = if rng.chance(0.12) { rng.range(-0.16, 0.16) } else { 0.0 };
                    let (rr, uu) = (r * tilt.cos() + V3::UP * tilt.sin(), V3::UP * tilt.cos() - r * tilt.sin());
                    let c = h.at(side, q + s * (hw * 1.52 + 0.2), mid, 0.06);
                    g.set(m::PLAIN).obox(c, [rr, uu, n], [hw * 0.5, hh, 0.025], [0.34, 0.43, 0.48, 1.0]);
                    g.set(m::CARD).card(c + n * 0.032, rr * (hw * 0.5), uu * hh, n, SHUTTER, WHITE);
                }
            }
        }
        // Hiedra
        if !backdrop && !snowy(w.map_id) && !lake && !h.basque() && rng.chance(0.28) {
            let q0 = if rng.chance(0.5) { lo + 0.9 } else { hi - 0.9 };
            let top = rng.range(2.5, eaves * 0.8);
            g.set(m::CARD);
            let id = g.id;
            for k in 0..(top * 4.0) as usize {
                let y = k as f32 / 4.0;
                let q = q0 + rng.range(-1.0, 1.0) * (1.1 - 0.6 * y / top);
                if solid_at(q, y + 0.3) {
                    let s = rng.range(0.35, 0.6);
                    let a = rng.range(0.0, TAU);
                    g.id = id;
                    g.card(h.at(side, q, y + 0.2, 0.08 + 0.05 * rng.f()), (r * a.cos() + V3::UP * a.sin()) * s, (V3::UP * a.cos() - r * a.sin()) * s, n, IVY, WHITE);
                }
            }
        }
    }
}

/// Pisos altos de una casa del casco viejo de Pamplona: balconeras hasta el suelo con sus
/// hojas de madera, balcones de hierro sueltos o corridos, algún mirador blanco y alero de canes.
fn old_town_front(g: &mut Geo, h: &House, side: Side, a0: f32, rng: &mut Rng) {
    let n = side.normal();
    let r = side_of(n);
    let ax = [r, V3::UP, n];
    let (lo, hi) = if side.along_x() { (h.x0, h.x1) } else { (h.z0, h.z1) };
    let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let iron = [0.15, 0.17, 0.19, 1.0];
    // Verde botella, granate, nogal, gris claro y verde azulado
    let wood = [[0.16, 0.30, 0.22], [0.42, 0.15, 0.14], [0.40, 0.26, 0.16], [0.80, 0.79, 0.74], [0.20, 0.36, 0.38]][(h.seed / 7 % 5) as usize];
    let wood = [wood[0], wood[1], wood[2], 1.0];
    let bays = h.bays(side);
    let long = h.seed / 35 % 3 != 0;
    // El mirador va en una sola columna de huecos, de arriba abajo
    let glazed = (h.seed / 11 % 2 == 0 && bays.len() > 1).then_some((h.seed / 23) as usize % bays.len());
    let first = if h.kind == Kind::Stairs { 2 } else { 1 };
    for f in first..h.floors {
        let y = f as f32 * FLOOR_H;
        let (y0, y1) = (y + 0.22, y + WIN_Y1 + 0.12);
        let top = f + 1 == h.floors;
        for (k, &(q, _)) in bays.iter().enumerate() {
            let q = a0 + q;
            let (hw, c, hh) = (WIN_W * 0.46, (y0 + y1) * 0.5, (y1 - y0) * 0.5);
            if glazed == Some(k) && !top {
                bay_window(g, h, side, q, y);
                continue;
            }
            g.set(m::ASHLAR);
            for s in [-1.0f32, 1.0] {
                g.obox(h.at(side, q + s * (hw + 0.08), c, 0.02), ax, [0.09, hh, 0.035], TRIM);
            }
            g.obox(h.at(side, q, y1 + 0.10, 0.03), ax, [hw + 0.17, 0.11, 0.05], TRIM);
            g.set(m::CARD).card(h.at(side, q, c, 0.012), r * hw, V3::UP * hh, n, WINDOW[0], WHITE);
            // Hojas de madera plegadas a los lados; alguna, medio cerrada
            for s in [-1.0f32, 1.0] {
                let shut = rng.chance(0.18);
                let at = if shut { q + s * hw * 0.5 } else { q + s * (hw + 0.36) };
                let w = if shut { hw * 0.48 } else { 0.20 };
                g.set(m::GUNWOOD).obox(h.at(side, at, c, 0.045), ax, [w, hh - 0.03, 0.022], wood);
                for j in 0..3 {
                    g.obox(h.at(side, at, c + (j as f32 - 1.0) * hh * 0.62, 0.072), ax, [w * 0.72, hh * 0.24, 0.008], shade(wood, 1.22));
                }
            }
            if !long || top {
                railing(g, h, side, q, 0.88, y, iron, rng);
            }
        }
        if long && !top {
            // Balcón corrido, cortado por el mirador
            let cut = glazed.map(|k| a0 + bays[k].0);
            let spans = match cut {
                Some(q) => vec![(lo + 0.25, q - 0.95), (q + 0.95, hi - 0.25)],
                None => vec![(lo + 0.25, hi - 0.25)],
            };
            for (a, b) in spans.into_iter().filter(|s| s.1 - s.0 > 1.2) {
                railing(g, h, side, (a + b) * 0.5, (b - a) * 0.5, y, iron, rng);
            }
        }
    }
    // Alero volado sobre canes de madera
    let eaves = h.eaves();
    g.set(m::GUNWOOD).obox(h.at(side, mid, eaves - 0.05, 0.34), ax, [half + 0.05, 0.05, 0.36], [0.42, 0.29, 0.19, 1.0]);
    let count = (half * 2.0 / 0.7) as i32;
    for k in 0..=count {
        let q = lerp(lo + 0.15, hi - 0.15, k as f32 / count.max(1) as f32);
        g.obox(h.at(side, q, eaves - 0.18, 0.30), ax, [0.055, 0.08, 0.28], [0.36, 0.24, 0.15, 1.0]);
    }
}

/// Balcón de hierro de `half` metros a cada lado de `q`, con repisa de piedra; en fiestas, alguno
/// con la colgadura roja.
fn railing(g: &mut Geo, h: &House, side: Side, q: f32, half: f32, y: f32, iron: Col, rng: &mut Rng) {
    let n = side.normal();
    let ax = [side_of(n), V3::UP, n];
    g.set(m::ASHLAR).obox(h.at(side, q, y + 0.12, 0.30), ax, [half + 0.04, 0.07, 0.32], TRIM);
    g.set(m::METAL);
    let id = g.id;
    g.auto = false;
    let bars = (half * 2.0 / 0.19) as i32;
    for k in 0..=bars {
        g.id = id;
        g.quad(h.at(side, q - half + 0.02 + k as f32 * (half * 2.0 - 0.04) / bars as f32, y + 0.66, 0.58), ax[0] * 0.013, V3::UP * 0.46, n, iron);
    }
    g.auto = true;
    for (v, t) in [(1.13f32, 0.03f32), (0.28, 0.018)] {
        g.obox(h.at(side, q, y + v, 0.58), ax, [half, t, 0.025], iron);
    }
    for s in [-1.0f32, 1.0] {
        g.obox(h.at(side, q + s * (half - 0.02), y + 1.13, 0.30), ax, [0.022, 0.03, 0.29], iron);
        g.obox(h.at(side, q + s * (half - 0.02), y + 0.66, 0.30), ax, [0.012, 0.46, 0.012], iron);
    }
    if rng.chance(0.16) {
        g.set(m::CLOTH).obox(h.at(side, q, y + 0.62, 0.62), ax, [0.62, 0.50, 0.015], [0.76, 0.13, 0.14, 1.0]);
        g.obox(h.at(side, q, y + 0.20, 0.625), ax, [0.62, 0.05, 0.016], [0.88, 0.70, 0.30, 1.0]);
    }
}

/// Mirador: caja blanca acristalada que sobresale de la fachada.
fn bay_window(g: &mut Geo, h: &House, side: Side, q: f32, y: f32) {
    let n = side.normal();
    let r = side_of(n);
    let ax = [r, V3::UP, n];
    let white = [0.95, 0.94, 0.89, 1.0];
    let (hw, out) = (0.86, 0.62);
    g.set(m::PLASTER).obox(h.at(side, q, y + 0.42, out * 0.5), ax, [hw, 0.36, out * 0.5], white);
    g.obox(h.at(side, q, y + 3.04, out * 0.5), ax, [hw + 0.05, 0.20, out * 0.5 + 0.05], white);
    g.set(m::CARD);
    for k in 0..3 {
        let c = q + (k as f32 - 1.0) * hw * 0.66;
        g.card(h.at(side, c, y + 1.81, out), r * (hw * 0.32), V3::UP * 1.03, n, WINDOW[0], WHITE);
    }
    for s in [-1.0f32, 1.0] {
        g.card(h.at(side, q + s * hw, y + 1.81, out * 0.5), n * (out * 0.5), V3::UP * 1.03, r * s, WINDOW[0], WHITE);
    }
    g.set(m::PLAIN);
    for k in 0..4 {
        g.obox(h.at(side, q + (k as f32 / 1.5 - 1.0) * (hw - 0.04), y + 1.81, out), ax, [0.045, 1.05, 0.03], white);
    }
}

/// Balcón de forja, alguno engalanado de rojo. Como los de piso, por encima de quien juega.
fn iron_balcony(g: &mut Geo, h: &House, side: Side, q: f32, y: f32, rng: &mut Rng) {
    let n = side.normal();
    let ax = [side_of(n), V3::UP, n];
    let iron = [0.17, 0.18, 0.20, 1.0];
    g.set(m::ASHLAR).obox(h.at(side, q, y + 0.42, 0.28), ax, [0.95, 0.07, 0.3], TRIM);
    g.set(m::METAL);
    let id = g.id;
    g.auto = false;
    for k in 0..9 {
        g.id = id;
        g.quad(h.at(side, q - 0.9 + k as f32 * 0.225, y + 0.95, 0.54), ax[0] * 0.016, V3::UP * 0.46, n, iron);
    }
    g.auto = true;
    g.obox(h.at(side, q, y + 1.42, 0.54), ax, [0.95, 0.03, 0.03], iron);
    for s in [-1.0f32, 1.0] {
        g.obox(h.at(side, q + s * 0.92, y + 1.42, 0.28), ax, [0.025, 0.03, 0.28], iron);
    }
    if rng.chance(0.2) {
        g.set(m::CLOTH).obox(h.at(side, q, y + 0.9, 0.58), ax, [0.62, 0.52, 0.015], [0.76, 0.13, 0.14, 1.0]);
        g.obox(h.at(side, q, y + 0.46, 0.585), ax, [0.62, 0.05, 0.016], [0.88, 0.70, 0.30, 1.0]);
    }
}

/// Fachada barroca de tres cuerpos de columnas, con reloj, Hércules y la Fama.
fn town_hall(g: &mut Geo, b: &Aabb) {
    let (cx, z) = (b.center().x, b.min.z);
    let half = b.size().x * 0.5;
    let n = -V3::Z;
    let ax = [V3::X, V3::UP, V3::Z];
    let at = |q: f32, y: f32, out: f32| v3(cx + q, y, z - out);
    let gold = [0.86, 0.66, 0.26, 1.0];
    let iron = [0.17, 0.18, 0.20, 1.0];
    let stone = shade(TRIM, 1.04);
    let tiers = [(0.0f32, 4.4f32), (4.4, 9.0), (9.0, 13.6)];
    for (t, &(y0, y1)) in tiers.iter().enumerate() {
        let r = 0.3 - 0.03 * t as f32;
        for q in [-8.2f32, -7.2, -3.3, -2.3, 2.3, 3.3, 7.2, 8.2] {
            g.set(m::ASHLAR).obox(at(q, y0 + 0.35, 0.52), ax, [0.36, 0.35, 0.36], stone);
            g.cylinder(at(q, y0 + 0.7, 0.52), at(q, y1 - 0.85, 0.52), r, r * 0.86, 14, stone, false);
            g.cylinder(at(q, y1 - 0.85, 0.52), at(q, y1 - 0.6, 0.52), r * 0.9, r * 1.3, 14, if t == 2 { gold } else { stone }, true);
        }
        // Cornisa de cada cuerpo, más volada sobre las columnas
        g.set(m::ASHLAR).obox(at(0.0, y1 - 0.42, 0.42), ax, [half + 0.1, 0.18, 0.5], stone);
        g.obox(at(0.0, y1 - 0.16, 0.55), ax, [half + 0.3, 0.1, 0.62], shade(stone, 0.95));
        if t == 0 {
            g.set(m::CARD);
            for q in [-5.3f32, 5.3] {
                g.card(at(q, 2.1, 0.02), V3::X * 0.75, V3::UP * 1.2, n, WINDOW[0], WHITE);
            }
            g.set(m::ASHLAR);
            for s in [-1.0f32, 1.0] {
                g.obox(at(s * 1.78, 1.75, 0.1), ax, [0.17, 1.75, 0.16], stone);
                // Prudencia y Justicia, a los lados de la puerta
                statue(g, at(s * 4.05, 0.35, 0.45), 1.0, 0.0);
            }
            continue;
        }
        // Balcón corrido abajo; arriba, uno por hueco
        let rails: &[(f32, f32)] = if t == 1 { &[(0.0, half - 0.1)] } else { &[(-5.3, 1.35), (0.0, 1.5), (5.3, 1.35)] };
        for &(q, w) in rails {
            g.set(m::ASHLAR).obox(at(q, y0 + 0.05, 0.75), ax, [w, 0.09, 0.62], stone);
            g.set(m::METAL).obox(at(q, y0 + 1.12, 1.3), ax, [w, 0.04, 0.04], iron);
            let k = (w * 2.0 / 0.3) as usize;
            let id = g.id;
            g.auto = false;
            for i in 0..=k {
                g.id = id;
                g.obox(at(q - w + i as f32 * 2.0 * w / k as f32, y0 + 0.6, 1.3), ax, [0.018, 0.5, 0.018], iron);
            }
            g.auto = true;
        }
        for q in [-5.3f32, 0.0, 5.3] {
            g.set(m::ASHLAR).obox(at(q, y0 + 1.85, 0.05), ax, [0.98, 1.72, 0.07], stone);
            g.obox(at(q, y0 + 3.66, 0.16), ax, [1.15, 0.1, 0.2], stone);
            g.set(m::CARD).card(at(q, y0 + 1.75, 0.14), V3::X * 0.74, V3::UP * 1.55, n, WINDOW[0], WHITE);
            // Leones dorados en la reja: de lejos, un medallón
            g.set(m::PLAIN).sphere_hi(at(q, y0 + 0.62, 1.34), v3(0.24, 0.27, 0.04), gold);
        }
    }
    let top = b.max.y;
    // Balaustrada y ático con el reloj
    g.set(m::ASHLAR);
    for i in 0..=30 {
        let q = -half + i as f32 * half / 15.0;
        if q.abs() > 2.9 {
            g.obox(at(q, top + 0.45, 0.3), ax, [0.1, 0.4, 0.1], stone);
        }
    }
    g.obox(at(0.0, top + 0.92, 0.3), ax, [half + 0.1, 0.09, 0.2], stone);
    g.obox(at(0.0, top + 1.9, 0.0), ax, [2.6, 1.9, 0.6], stone);
    for s in [-1.0f32, 1.0] {
        g.cylinder(at(s * 2.2, top, 0.75), at(s * 2.2, top + 3.4, 0.75), 0.24, 0.21, 12, stone, true);
        g.obox(at(s * 3.0, top + 0.9, 0.1), ax, [0.5, 0.9, 0.4], stone);
    }
    g.obox(at(0.0, top + 3.75, 0.2), ax, [2.9, 0.16, 0.85], stone);
    // Frontón curvo, a dovelas
    for k in 0..9 {
        let a = (k as f32 + 0.5) * std::f32::consts::PI / 9.0;
        let d = V3::X * a.cos() + V3::UP * a.sin();
        g.obox(at(0.0, top + 3.7, 0.2) + v3(a.cos() * 2.3, a.sin() * 1.35, 0.0), [d, d.cross(n), n], [0.2, 0.5, 0.7], stone);
    }
    g.obox(at(0.0, top + 4.2, 0.0), ax, [1.9, 0.6, 0.45], stone);
    let (uv, _) = SIGNS[7];
    g.set(m::METAL).cylinder(at(0.0, top + 2.0, 0.58), at(0.0, top + 2.0, 0.72), 1.12, 1.12, 24, gold, true);
    g.set(m::CARD).card(at(0.0, top + 2.0, 0.74), V3::X * 0.98, V3::UP * 0.98, n, uv, WHITE);
    for s in [-1.0f32, 1.0] {
        statue(g, at(s * 7.7, top + 0.95, 0.3), 1.15, s);
    }
    statue(g, at(0.0, top + 5.1, 0.2), 1.1, 2.0);
    // Colgaduras y banderas lisas en el balcón
    for q in [-5.3f32, 0.0, 5.3] {
        g.set(m::CLOTH).obox(at(q, 4.85, 1.38), ax, [0.8, 0.62, 0.02], [0.74, 0.13, 0.14, 1.0]);
        g.obox(at(q, 4.27, 1.385), ax, [0.8, 0.06, 0.022], gold);
    }
    for (q, col) in [(-1.6f32, [0.76, 0.14, 0.15, 1.0]), (1.6, [0.16, 0.44, 0.28, 1.0])] {
        let (a, d) = (at(q, 5.3, 1.3), v3(0.0, 0.8, -0.6));
        g.set(m::METAL).cylinder(a, a + d * 2.6, 0.035, 0.03, 6, iron, false);
        g.set(m::CLOTH).quad(a + d * 1.9 - V3::UP * 0.55, d * 0.62, V3::UP * 0.55, V3::X, col);
        g.quad(a + d * 1.9 - V3::UP * 0.55, d * 0.62, V3::UP * 0.55, -V3::X, col);
    }
}

/// Estatua de piedra: túnica, cabeza y brazo. `pose` 0, serena; ±1, con la maza al
/// hombro; 2, con la trompeta.
fn statue(g: &mut Geo, p: V3, k: f32, pose: f32) {
    let col = shade(TRIM, 0.9);
    let up = |y: f32| p + V3::UP * (y * k);
    g.set(m::ASHLAR).obox(up(0.12), IDENT, [0.34 * k, 0.12 * k, 0.3 * k], shade(col, 0.92));
    g.set(m::PLAIN).cylinder(up(0.24), up(1.15), 0.3 * k, 0.2 * k, 10, col, false);
    g.cylinder(up(1.1), up(1.62), 0.2 * k, 0.25 * k, 10, col, true);
    g.sphere_hi(up(1.88), v3(0.14, 0.17, 0.14) * k, col);
    let hand = up(1.55) + if pose == 2.0 { v3(0.3, 0.5, -0.2) } else { v3(0.42 * if pose == 0.0 { 1.0 } else { pose }, 0.05, -0.12) } * k;
    g.cylinder(up(1.52), hand, 0.075 * k, 0.06 * k, 8, col, true);
    if pose == 2.0 {
        g.set(m::METAL).cylinder(up(1.86) - V3::Z * (0.14 * k), hand + v3(0.2, 0.5, -0.15) * k, 0.02 * k, 0.1 * k, 10, [0.86, 0.66, 0.26, 1.0], false);
    } else if pose != 0.0 {
        g.cylinder(hand - V3::UP * (0.35 * k), hand + v3(0.12 * pose, 0.85, 0.1) * k, 0.05 * k, 0.13 * k, 10, shade(col, 0.8), true);
    }
}

fn kiosk(g: &mut Geo, c: V3) {
    let stone = shade(TRIM, 1.03);
    g.set(m::ASHLAR);
    for k in 0..3 {
        g.cylinder(c + V3::UP * (0.36 * k as f32 - 0.02), c + V3::UP * (0.36 * (k + 1) as f32), 6.0 - 0.6 * k as f32, 6.0 - 0.6 * k as f32, 32, shade(stone, 0.96), true);
    }
    for k in 0..8 {
        let a = (k as f32 + 0.5) * TAU / 8.0;
        let p = c + v3(a.cos() * 3.9, 1.08, a.sin() * 3.9);
        g.cylinder(p, p + V3::UP * 0.3, 0.32, 0.28, 12, stone, true);
        g.cylinder(p + V3::UP * 0.3, p + V3::UP * 3.85, 0.23, 0.19, 12, stone, false);
        g.cylinder(p + V3::UP * 3.85, p + V3::UP * 4.2, 0.2, 0.36, 12, stone, true);
        // Remates sobre la cornisa
        let q = c + v3(a.cos() * 4.1, 6.35, a.sin() * 4.1);
        g.cylinder(q, q + V3::UP * 0.5, 0.2, 0.2, 10, stone, true);
        g.sphere_hi(q + V3::UP * 0.7, v3(0.24, 0.24, 0.24), stone);
    }
    for (y0, y1, r0, r1) in [(5.28f32, 5.95f32, 4.25f32, 4.25f32), (5.95, 6.35, 4.3, 4.75)] {
        g.cylinder(c + V3::UP * y0, c + V3::UP * y1, r0, r1, 32, stone, true);
    }
    // Cúpula de escamas y linterna
    g.set(m::ROOF);
    for k in 0..5 {
        let (a, b) = (k as f32 / 5.0, (k + 1) as f32 / 5.0);
        g.cylinder(c + V3::UP * (6.35 + 2.0 * (a * FRAC_PI_2).sin()), c + V3::UP * (6.35 + 2.0 * (b * FRAC_PI_2).sin()), 3.7 * (a * FRAC_PI_2).cos() + 0.4, 3.7 * (b * FRAC_PI_2).cos() + 0.4, 32, WHITE, true);
    }
    g.set(m::ASHLAR).cylinder(c + V3::UP * 8.2, c + V3::UP * 9.3, 0.42, 0.42, 12, stone, true);
    g.set(m::METAL).cylinder(c + V3::UP * 9.3, c + V3::UP * 10.4, 0.5, 0.02, 12, [0.30, 0.42, 0.38, 1.0], true);
}

/// Plaza de toros: dos pisos de arcos alrededor del ruedo.
fn bullring(g: &mut Geo, c: V3, r: f32) {
    let wall = [0.98, 0.90, 0.76, 1.0];
    g.set(m::PLASTER).cylinder(c, c + V3::UP * 9.0, r, r, 48, wall, true);
    for y in [4.3f32, 8.7] {
        g.set(m::ASHLAR).cylinder(c + V3::UP * y, c + V3::UP * (y + 0.4), r + 0.2, r + 0.2, 48, [0.86, 0.46, 0.36, 1.0], true);
    }
    let (uv, k) = SIGNS[6];
    for i in 0..28 {
        let a = i as f32 * TAU / 28.0;
        let n = v3(a.cos(), 0.0, a.sin());
        for (y, w) in [(0.0f32, 0.95f32), (4.8, 0.85)] {
            g.set(m::CARD).card(c + n * (r + 0.07) + V3::UP * (y + w * k * 0.97), side_of(n) * w, V3::UP * (w * k), n, uv, WHITE);
        }
    }
}

/// Balcón de piso, con su toldo o la ropa tendida. Va siempre por encima de
/// donde se asoma nadie: no tapa la vista.
fn balcony(g: &mut Geo, h: &House, side: Side, q: f32, y: f32, rng: &mut Rng) {
    let n = side.normal();
    let r = side_of(n);
    let ax = [r, V3::UP, n];
    if rng.chance(0.35) {
        // Persiana a medio bajar
        g.set(m::PLAIN).obox(h.at(side, q, y + 2.2, 0.03), ax, [WIN_W * 0.5, 0.32, 0.03], [0.86, 0.84, 0.76, 1.0]);
        return;
    }
    g.set(m::ASHLAR).obox(h.at(side, q, y + 0.12, 0.5), ax, [1.05, 0.1, 0.5], TRIM);
    g.set(m::PLASTER).obox(h.at(side, q, y + 0.62, 0.95), ax, [1.05, 0.4, 0.05], WHITE);
    g.set(m::METAL).obox(h.at(side, q, y + 1.08, 0.95), ax, [1.05, 0.03, 0.04], [0.25, 0.27, 0.28, 1.0]);
    for s in [-1.0f32, 1.0] {
        g.obox(h.at(side, q + s * 1.02, y + 0.62, 0.48), ax, [0.03, 0.45, 0.46], [0.25, 0.27, 0.28, 1.0]);
    }
    if rng.chance(0.4) {
        let col = [[0.24, 0.46, 0.32], [0.80, 0.42, 0.20], [0.86, 0.72, 0.36]][rng.index(3)];
        let (u, f) = (v3(0.0, 0.86, 0.0) - n * 0.5, v3(0.0, 0.5, 0.0) + n * 0.86);
        g.set(m::CLOTH).obox(h.at(side, q, y + 2.35, 0.48), [r, f.norm(), u.norm()], [1.05, 0.025, 0.56], [col[0], col[1], col[2], 1.0]);
    } else if rng.chance(0.4) {
        g.set(m::CLOTH);
        for k in 0..4 {
            let col = [[0.92, 0.90, 0.86], [0.42, 0.56, 0.74], [0.80, 0.36, 0.32], [0.92, 0.84, 0.60]][rng.index(4)];
            let l = rng.range(0.22, 0.42);
            g.obox(h.at(side, q - 0.75 + k as f32 * 0.5, y + 1.0 - l, 1.06), ax, [0.2, l, 0.012], [col[0], col[1], col[2], 1.0]);
        }
    }
}

/// Tejado de pizarra a dos aguas, con hastiales, buhardillas y chimeneas.
fn roof(g: &mut Geo, h: &House, rng: &mut Rng) {
    let (y, rise, along) = (h.eaves(), h.rise(), h.ridge_x());
    let (l0, l1, w0, w1) = if along { (h.x0, h.x1, h.z0, h.z1) } else { (h.z0, h.z1, h.x0, h.x1) };
    let wc = (w0 + w1) * 0.5;
    let p = |l: f32, w: f32, y: f32| if along { v3(l, y, w) } else { v3(w, y, l) };
    let dir = |l: f32, w: f32| p(l, w, 0.0);
    let half = wc - w0;
    let o = 0.32;
    let nave = h.floors == 0;
    for s in [-1.0f32, 1.0] {
        let we = wc + s * (half + o);
        let ye = y - o * rise / half;
        let n = (dir(0.0, s) * rise + V3::UP * half).norm();
        let (a, eu, ev) = (p(l0 - 0.12, we, ye), dir(l1 - l0 + 0.24, 0.0), p(l0 - 0.12, wc, y + rise) - p(l0 - 0.12, we, ye));
        g.set(m::ROOF);
        g.quad_grid(a, eu, ev, n, WHITE, ((l1 - l0) / 1.4).ceil() as usize, 4);
        g.set(m::WOOD);
        let down = V3::UP * -0.14;
        g.quad_grid(a + down, eu, ev, -n, [0.5, 0.45, 0.42, 1.0], 3, 2);
        g.quad_grid(a + down, eu, -down, dir(0.0, s), [0.55, 0.5, 0.46, 1.0], ((l1 - l0) / 1.4).ceil() as usize, 1);
        // Canto del tejado en los hastiales
        for (l, sg) in [(l0 - 0.12, -1.0f32), (l1 + 0.12, 1.0)] {
            g.next_id();
            let (e, t) = (p(l, we, ye), p(l, wc, y + rise));
            g.quad_n([e + down, e, t, t + down], dir(sg, 0.0), [0.62, 0.56, 0.5, 1.0]);
        }
        // Buhardillas
        if nave || h.basque() || h.terraced() || h.neva() {
            continue;
        }
        let k = (((l1 - l0) / 3.6) as usize).max(1);
        for i in 0..k {
            if !rng.chance(0.8) {
                continue;
            }
            let l = lerp(l0, l1, (i as f32 + 0.5) / k as f32);
            let out = 0.72;
            let (yb, ho) = (y + rise * (1.0 - out), 1.35);
            let front = p(l, wc + s * half * out, yb);
            let n = dir(0.0, s);
            let r = side_of(n);
            let back = half * (ho / rise).min(0.62);
            let (_, col) = (0, TRIM);
            g.set(m::ASHLAR);
            g.obox(front + V3::UP * (ho * 0.5 - 0.1) - n * (back * 0.5), [r, V3::UP, n], [0.62, ho * 0.5 + 0.1, back * 0.5], col);
            g.set(m::CARD).card(front + V3::UP * (ho * 0.5) + n * 0.015, r * 0.42, V3::UP * 0.52, n, WINDOW[0], WHITE);
            g.set(m::ROOF);
            let top = front + V3::UP * (ho + 0.5) - n * (back * 0.5);
            for t in [-1.0f32, 1.0] {
                let e = front + V3::UP * (ho - 0.08) - n * (back * 0.5) + r * (t * 0.8);
                let nn = (r * t * 0.55 + V3::UP * 0.8).norm();
                g.quad((e + top) * 0.5, n * (back * 0.5 + 0.18), (top - e) * 0.5, nn, WHITE);
            }
            g.set(m::ASHLAR).tri(front + V3::UP * ho + r * 0.62, front + V3::UP * ho - r * 0.62, front + V3::UP * (ho + 0.42), n, col);
        }
    }
    g.set(m::ROOF);
    g.cylinder(p(l0 - 0.12, wc, y + rise), p(l1 + 0.12, wc, y + rise), 0.12, 0.12, 6, [0.8, 0.8, 0.85, 1.0], true);
    // Hastiales
    let (mt, _) = material(h.mat);
    for (l, sg) in [(l0, -1.0f32), (l1, 1.0)] {
        g.set(mt).tri(p(l, w0, y), p(l, w1, y), p(l, wc, y + rise), dir(sg, 0.0), if h.mat == Mat::Plaster { house_tint(h) } else { WHITE });
    }
    if nave {
        return;
    }
    // Chimeneas en los extremos de la cumbrera
    for l in [l0 + 0.55, l1 - 0.55] {
        if rng.chance(0.25) {
            continue;
        }
        let hh = rng.range(0.9, 1.6);
        let c = p(l, wc + rng.range(-0.8, 0.8), y + rise - 0.2 + hh * 0.5);
        let e = if along { [0.42, 0.5 + hh * 0.5, 0.75] } else { [0.75, 0.5 + hh * 0.5, 0.42] };
        g.set(m::ASHLAR).obox(c, IDENT, e, [0.98, 0.9, 0.84, 1.0]);
        g.obox(c + V3::UP * e[1], IDENT, [e[0] + 0.08, 0.09, e[2] + 0.08], TRIM);
        for t in [-0.4f32, 0.0, 0.4] {
            let q = c + V3::UP * (e[1] + 0.05) + if along { V3::Z * t } else { V3::X * t };
            g.set(m::PLAIN).cylinder(q, q + V3::UP * 0.42, 0.12, 0.1, 8, [0.62, 0.36, 0.26, 1.0], true);
        }
    }
}

fn tower(g: &mut Geo, b: &Aabb, top: f32) {
    let (c, y) = (b.center(), b.max.y);
    let (hx, hz) = (b.size().x * 0.5, b.size().z * 0.5);
    let stone = TRIM;
    // Contrafuertes escalonados en las esquinas
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            g.set(m::ASHLAR);
            for (k, (e, hh)) in [(0.55, 9.0f32), (0.38, 17.0), (0.22, y)].into_iter().enumerate() {
                let q = v3(c.x + sx * hx, hh * 0.5, c.z + sz * hz);
                g.obox(q, IDENT, [0.42 + e * 0.5, hh * 0.5, 0.42 + e * 0.5], shade(stone, 1.0 - 0.03 * k as f32));
            }
            // Pináculos
            let q = v3(c.x + sx * hx, y, c.z + sz * hz);
            g.obox(q + V3::UP * 1.0, IDENT, [0.42, 1.0, 0.42], stone);
            g.cylinder(q + V3::UP * 2.0, q + V3::UP * 5.2, 0.52, 0.03, 4, stone, false);
        }
    }
    for h in [9.2f32, 16.6, y - 0.1] {
        g.set(m::ASHLAR).obox(v3(c.x, h, c.z), IDENT, [hx + 0.18, 0.16, hz + 0.18], stone);
    }
    for n in [V3::Z, -V3::Z, V3::X, -V3::X] {
        let r = side_of(n);
        let (out, wide) = if n.x.abs() > 0.5 { (hx, hz) } else { (hz, hx) };
        let at = |q: f32, h: f32, o: f32| v3(c.x, h, c.z) + n * (out + o) + r * q;
        // Ventanales del campanario, con celosía, y saeteras más abajo
        for (q, y0, hh, hw) in [(-wide * 0.4, 17.6, 5.6, 0.5), (wide * 0.4, 17.6, 5.6, 0.5), (0.0, 10.6, 4.4, 0.55)] {
            lancet(g, &|a, h, o| at(q + a, h, o), r, n, y0, hh, hw);
        }
        // Balaustrada
        g.set(m::ASHLAR);
        let k = 7;
        for i in 0..k {
            g.obox(at(lerp(-wide + 0.6, wide - 0.6, i as f32 / (k - 1) as f32), y + 0.5, 0.0), [r, V3::UP, n], [0.09, 0.45, 0.09], stone);
        }
        g.obox(at(0.0, y + 1.0, 0.0), [r, V3::UP, n], [wide, 0.09, 0.14], stone);
        if n.z < -0.5 {
            // Reloj, mirando a la calle mayor
            let o = at(0.0, 15.7, 0.0);
            g.set(m::PLAIN).cylinder(o, o + n * 0.1, 0.72, 0.72, 20, [0.30, 0.26, 0.26, 1.0], true);
            g.cylinder(o, o + n * 0.13, 0.6, 0.6, 20, [0.93, 0.88, 0.76, 1.0], true);
            for (a, l) in [(0.9f32, 0.42), (2.6, 0.3)] {
                let d = r * a.cos() + V3::UP * a.sin();
                g.obox(o + n * 0.15 + d * (l * 0.5), [d, d.cross(n), n], [l * 0.5, 0.03, 0.015], DARK);
            }
        }
    }
    // Pórtico apuntado sobre el paso
    g.set(m::ASHLAR);
    for sz in [-1.0f32, 1.0] {
        for sx in [-1.0f32, 1.0] {
            g.obox(v3(c.x + sx * 1.45, 2.2, c.z + sz * (hz + 0.08)), IDENT, [0.17, 2.2, 0.14], stone);
        }
        g.obox(v3(c.x, 4.55, c.z + sz * (hz + 0.08)), IDENT, [1.75, 0.2, 0.16], stone);
    }
    // Rosetón y arquivolta de la portada
    for sz in [-1.0f32, 1.0] {
        let o = v3(c.x, 7.0, c.z + sz * hz);
        let n = V3::Z * sz;
        g.set(m::ASHLAR).cylinder(o, o + n * 0.12, 1.25, 1.25, 28, stone, true);
        g.set(m::PLAIN).cylinder(o, o + n * 0.14, 1.0, 1.0, 28, [0.16, 0.18, 0.28, 1.0], true);
        g.set(m::ASHLAR);
        for k in 0..8 {
            let a = k as f32 * TAU / 16.0;
            let d = V3::X * a.cos() + V3::UP * a.sin();
            g.obox(o + n * 0.15, [d, d.cross(n), n], [1.0, 0.045, 0.03], stone);
        }
        g.cylinder(o, o + n * 0.19, 0.28, 0.28, 16, stone, true);
    }
    // Aguja octogonal con nervios
    let base = v3(c.x, y + 0.1, c.z);
    let tip = v3(c.x, top, c.z);
    g.set(m::ROOF).cylinder(base, tip, hx.min(hz) * 0.92, 0.05, 8, WHITE, false);
    g.set(m::METAL).cylinder(tip - V3::UP * 0.4, tip + V3::UP * 1.7, 0.06, 0.04, 6, [0.28, 0.27, 0.28, 1.0], false);
    g.obox(tip + V3::UP * 1.1, IDENT, [0.42, 0.05, 0.05], [0.28, 0.27, 0.28, 1.0]);
}

/// Ventana ojival: fondo oscuro, lamas y marco de piedra.
fn lancet(g: &mut Geo, at: &dyn Fn(f32, f32, f32) -> V3, r: V3, n: V3, y0: f32, hh: f32, hw: f32) {
    let ax = [r, V3::UP, n];
    g.set(m::PLAIN).quad(at(0.0, y0 + hh * 0.5, 0.02), r * hw, V3::UP * (hh * 0.5), n, [0.13, 0.12, 0.16, 1.0]);
    g.tri(at(-hw, y0 + hh, 0.02), at(hw, y0 + hh, 0.02), at(0.0, y0 + hh + hw * 1.7, 0.02), n, [0.13, 0.12, 0.16, 1.0]);
    g.set(m::WOOD);
    for k in 1..(hh / 0.5) as usize {
        g.obox(at(0.0, y0 + k as f32 * 0.5, 0.04), ax, [hw, 0.07, 0.03], [0.62, 0.6, 0.62, 1.0]);
    }
    g.set(m::ASHLAR);
    for s in [-1.0f32, 1.0] {
        g.obox(at(s * (hw + 0.07), y0 + hh * 0.5, 0.05), ax, [0.09, hh * 0.5, 0.08], TRIM);
        let (a, b) = (at(s * (hw + 0.07), y0 + hh, 0.05), at(0.0, y0 + hh + hw * 1.9, 0.05));
        let d = (b - a).norm();
        g.obox((a + b) * 0.5, [d, d.cross(n), n], [(b - a).len() * 0.5, 0.09, 0.08], TRIM);
    }
    g.obox(at(0.0, y0 - 0.08, 0.08), ax, [hw + 0.2, 0.08, 0.12], TRIM);
}

fn glass(g: &mut Geo, a: V3, b: V3, n: V3) {
    let pal = [[0.30, 0.42, 0.66], [0.74, 0.52, 0.26], [0.60, 0.26, 0.26], [0.32, 0.52, 0.42], [0.80, 0.70, 0.42]];
    let c = (a + b) * 0.5;
    let (hh, hw) = ((b.y - a.y) * 0.5, (b.z - a.z) * 0.5);
    let r = side_of(n);
    for s in [1.0f32, -1.0] {
        let o = c + n * (s * 0.1);
        for i in 0..2 {
            for j in 0..8 {
                let q = o + r * ((i as f32 - 0.5) * hw) + V3::UP * (((j as f32 + 0.5) / 8.0 - 0.5) * 2.0 * hh);
                let col = pal[(i * 3 + j * 2 + (a.z as usize)) % 5];
                g.set(m::PLAIN).quad(q, r * (hw * 0.5), V3::UP * (hh / 8.0), n * s, [col[0], col[1], col[2], 1.0]);
            }
        }
    }
    let at = |q: f32, h: f32, o: f32| v3(c.x, h, c.z) + n * (0.3 + o) + r * q;
    let ax = [r, V3::UP, n];
    g.set(m::ASHLAR);
    g.obox(at(0.0, c.y, 0.0), ax, [0.05, hh, 0.05], TRIM);
    for s in [-1.0f32, 1.0] {
        g.obox(at(s * (hw + 0.1), c.y, 0.0), ax, [0.12, hh, 0.1], TRIM);
    }
    g.obox(at(0.0, b.y + 0.12, 0.0), ax, [hw + 0.28, 0.14, 0.12], TRIM);
    g.obox(at(0.0, a.y - 0.08, 0.05), ax, [hw + 0.28, 0.09, 0.14], TRIM);
}

/// Arco rebajado: tímpanos a los dos lados y la bóveda por debajo.
fn arch(g: &mut Geo, x0: f32, x1: f32, z0: f32, z1: f32) {
    let (zc, hz) = ((z0 + z1) * 0.5, (z1 - z0) * 0.5 - 1.7);
    let y = |z: f32| {
        let t = ((z - zc) / hz).clamp(-1.0, 1.0);
        lerp(-1.9, -0.32, (1.0 - t * t).sqrt())
    };
    let n = 20;
    let zs: Vec<f32> = (0..=n).map(|k| zc - hz + 2.0 * hz * k as f32 / n as f32).collect();
    for k in 0..n {
        let (a, b) = (zs[k], zs[k + 1]);
        g.set(m::ASHLAR);
        for (x, s) in [(x0 - 0.03, -1.0f32), (x1 + 0.03, 1.0)] {
            g.id = 0.3 + 0.2 * s;
            g.quad_n([v3(x, y(a), a), v3(x, y(b), b), v3(x, 0.05, b), v3(x, 0.05, a)], V3::X * s, WHITE);
            // Dovelas
            g.next_id();
            let up = |z: f32| (v3(x + 0.04 * s, y(z), z), v3(x + 0.04 * s, (y(z) + 0.42).min(0.02), z + (z - zc) * 0.05));
            let (p, q) = (up(a), up(b));
            g.quad_n([p.0, q.0, q.1, p.1], V3::X * s, shade(TRIM, 0.96 + 0.08 * (k % 2) as f32));
        }
        g.id = 0.75;
        let nn = v3(0.0, -1.0, (zc - (a + b) * 0.5) / hz).norm();
        g.quad_n([v3(x0, y(a), a), v3(x1, y(a), a), v3(x1, y(b), b), v3(x0, y(b), b)], nn, [0.85, 0.82, 0.8, 1.0]);
    }
    // Albardilla de los pretiles
    for x in [x0 + 0.2, x1 - 0.2] {
        g.set(m::ASHLAR).obox(v3(x, 0.93, zc), IDENT, [0.28, 0.07, hz + 2.2], TRIM);
    }
}

fn rubble(g: &mut Geo, c: V3, r: f32, h: f32, rng: &mut Rng) {
    g.set(m::DIRT).cylinder(c - V3::UP * 0.05, c + V3::UP * (h * 0.8), r * 1.1, r * 0.15, 12, WHITE, false);
    for k in 0..(r * r * 26.0) as usize {
        let a = rng.range(0.0, TAU);
        let d = r * 1.45 * rng.f().sqrt();
        let y = (h * (1.0 - d / (r * 1.15))).max(0.0) * 0.9;
        let s = rng.range(0.07, 0.3) * if d > r { 0.6 } else { 1.0 };
        let u = (V3::UP + rng.dir() * 0.7).norm();
        let e = u.cross(rng.dir()).norm();
        let f = e.cross(u).norm();
        let q = c + v3(a.cos() * d, y + s * 0.2, a.sin() * d);
        if k % 23 == 5 {
            g.set(m::WOOD).obox(q + V3::UP * 0.2, [e, u, f], [rng.range(0.6, 1.2), 0.05, 0.09], [0.8, 0.75, 0.7, 1.0]);
        } else {
            g.set(m::CHUNK).obox(q, [e, u, f], [s * rng.range(0.8, 1.5), s * rng.range(0.5, 0.9), s], shade([0.80, 0.70, 0.57, 1.0], rng.range(0.82, 1.1)));
        }
    }
}

fn lamp(g: &mut Geo, p: V3) {
    let iron = [0.20, 0.21, 0.24, 1.0];
    g.set(m::METAL);
    g.cylinder(p, p + V3::UP * 0.5, 0.13, 0.1, 8, iron, false);
    g.cylinder(p + V3::UP * 0.5, p + V3::UP * 3.4, 0.055, 0.04, 8, iron, false);
    g.obox(p + V3::UP * 3.1, IDENT, [0.32, 0.02, 0.02], iron);
    g.set(m::PLAIN).cylinder(p + V3::UP * 3.42, p + V3::UP * 3.9, 0.11, 0.19, 6, [0.92, 0.88, 0.74, 1.0], true);
    g.set(m::METAL).cylinder(p + V3::UP * 3.9, p + V3::UP * 4.2, 0.25, 0.04, 6, iron, false);
}

/// Conífera: pisos de ramas caídas, más estrechos hacia la punta.
fn conifer(g: &mut Geo, pos: V3, h: f32, slim: bool, rng: &mut Rng) {
    g.set(m::WOOD).cylinder(pos, pos + V3::UP * (h * 0.85), 0.2, 0.05, 8, [0.52, 0.44, 0.40, 1.0], false);
    g.set(m::CARD);
    let base = g.id;
    let tiers = if slim { (h * 1.1) as usize } else { (h * 0.95) as usize };
    let tint = if slim { [0.30, 0.44, 0.24] } else { [0.30, 0.46, 0.30] };
    g.auto = false;
    for k in 0..tiers {
        let t = k as f32 / tiers as f32;
        let y = 0.55 + (h - 0.9) * t;
        let r = if slim { (0.105 * h).max(0.95) * (1.0 - t.powf(1.4)) + 0.12 } else { 0.27 * h * (1.0 - t).powf(0.85) + 0.15 };
        // Un tono por piso: la tinta los separa
        g.id = (base + k as f32 * 0.17).fract();
        let n = (14.0 + 16.0 * r) as usize;
        for i in 0..n {
            let a = (i as f32 + rng.f()) / n as f32 * TAU;
            let out = v3(a.cos(), 0.0, a.sin());
            let along = (out * 0.86 - V3::UP * 0.51).norm();
            let side = out.cross(V3::UP).norm();
            let nn = (out * 0.6 + V3::UP * 0.8).norm();
            let s = (0.42 + 0.30 * r) * rng.range(0.85, 1.15);
            let l = 0.62 + 0.42 * t + rng.range(-0.05, 0.05);
            g.card(pos + V3::UP * (y + s * 0.4) + out * (r * rng.range(0.45, 0.62)), side * s * 0.8, along * s, nn, LEAF[rng.index(2)], [tint[0] * l, tint[1] * l, tint[2] * l, 1.0]);
        }
    }
    g.auto = true;
}

fn tree(g: &mut Geo, pos: V3, size: f32, bare: bool, tint: [f32; 3], (mat, bark): (f32, Col), rng: &mut Rng) {
    g.set(mat);
    let id = g.id;
    let mid = pos + v3(rng.range(-0.25, 0.25), 2.6, rng.range(-0.25, 0.25));
    let center = pos + V3::UP * (5.6 * size);
    let limb = |g: &mut Geo, a: V3, b: V3, r0: f32, r1: f32| {
        g.id = id;
        g.auto = false;
        g.cylinder(a, b, r0, r1, 8, bark, false);
        g.auto = true;
    };
    limb(g, pos, mid, 0.3, 0.2);
    for k in 0..6 {
        let a = k as f32 * 1.05 + rng.f();
        limb(g, mid, center + v3(a.cos() * 1.7, rng.range(-0.8, 1.0), a.sin() * 1.7) * size, 0.13, 0.03);
    }
    if bare {
        // Pelado: cada rama se abre en otras más finas
        for k in 0..6 {
            let a = k as f32 * 1.05 + rng.f();
            let from = mid.lerp(center, rng.range(0.35, 0.8));
            let tip = center + v3(a.cos() * 2.0, rng.range(0.2, 2.2), a.sin() * 2.0) * size;
            limb(g, from, tip, 0.07, 0.02);
            for _ in 0..3 {
                limb(g, from.lerp(tip, rng.range(0.4, 0.8)), tip + rng.dir() * (1.1 * size), 0.035, 0.012);
            }
        }
        return;
    }
    // Copa: racimos de hojas dibujadas, en varias bolas
    g.set(m::CARD);
    let id = g.id;
    let mut blobs = vec![(center, 2.0)];
    for k in 0..7 {
        let a = k as f32 * TAU / 7.0 + rng.range(-0.3, 0.3);
        blobs.push((center + v3(a.cos() * 1.7, rng.range(-0.7, 0.9), a.sin() * 1.7) * size, rng.range(1.1, 1.5)));
    }
    // La cúpula: una copa redonda, no una seta
    for k in 0..4 {
        let a = k as f32 * TAU / 4.0 + rng.f();
        blobs.push((center + v3(a.cos() * 0.8, rng.range(1.2, 1.9), a.sin() * 0.8) * size, rng.range(1.0, 1.3)));
    }
    for (bi, (c, r)) in blobs.iter().enumerate() {
        for _ in 0..14 {
            let d = rng.dir();
            let d = v3(d.x, d.y * 0.85 + 0.1, d.z).norm();
            let q = *c + d * (r * size * rng.range(0.4, 0.8));
            let nn = ((q - center).norm() + d * 0.6).norm();
            let s = rng.range(0.6, 0.95) * size;
            let light = 0.78 + 0.34 * ((q.y - center.y) / (2.4 * size) * 0.5 + 0.5);
            // Un tono por bola: el contorno de tinta separa los volúmenes
            g.id = (id + bi as f32 * 0.13).fract();
            g.auto = false;
            g.sprig(q, s, nn, LEAF[rng.index(2)], [light * tint[0], light * tint[1], light * tint[2], 1.0]);
            g.auto = true;
        }
    }
}

/// Cascajo y tablas sueltas por las calles.
fn litter(g: &mut Geo, w: &World, rng: &mut Rng) {
    for k in 0..2600 {
        let p = v3(rng.range(-63.0, 63.0), 0.0, rng.range(-63.0, 63.0));
        // En grupos, no repartido por igual
        if noise2(p.x * 0.22, p.z * 0.22 + 40.0) < 0.52 || w.floor_at(p) < 0.0 || !w.body_free(p, 0.1, 0.5) {
            continue;
        }
        let s = rng.range(0.03, 0.12);
        let u = (V3::UP + rng.dir() * 0.4).norm();
        let e = u.cross(rng.dir()).norm();
        let f = e.cross(u).norm();
        if k % 40 == 0 {
            g.set(m::WOOD).obox(p + V3::UP * 0.03, [e, u, f], [0.5, 0.025, 0.07], [0.85, 0.8, 0.75, 1.0]);
        } else {
            g.set(m::CHUNK).obox(p + V3::UP * (s * 0.3), [e, u, f], [s * rng.range(0.8, 1.6), s * 0.6, s], shade([0.80, 0.71, 0.59, 1.0], rng.range(0.8, 1.1)));
        }
    }
}

/// Matas al pie de los muros y entre las piedras.
fn weeds(g: &mut Geo, w: &World, rng: &mut Rng) {
    if snowy(w.map_id) {
        return;
    }
    if arid(w.map_id) {
        // Matojos sueltos entre la arena, bajos: que no escondan a nadie
        g.set(m::CARD);
        for _ in 0..1500 {
            let p = v3(rng.range(-62.0, 62.0), 0.0, rng.range(-62.0, 62.0));
            if noise2(p.x * 0.12, p.z * 0.12 + 20.0) < 0.5 || w.floor_at(p).abs() > 0.05 || !w.body_free(p, 0.3, 1.0) {
                continue;
            }
            let s = rng.range(0.12, 0.24);
            let a = rng.range(0.0, TAU);
            for k in 0..2 {
                let a = a + k as f32 * 1.6;
                g.id = 0.42;
                g.auto = false;
                g.card(p + V3::UP * (s * 0.9), v3(a.cos(), 0.0, a.sin()) * (s * 1.7), V3::UP * s, V3::UP, GRASS, [1.0, 0.92, 0.70, 1.0]);
                g.auto = true;
            }
        }
        return;
    }
    let grassy = matches!(w.map_id, FARM | MERE | BRECOURT | BURGUNDY | LAKE | VILLERS | RHINE);
    let mut n = 0;
    for _ in 0..9000 {
        let p = v3(rng.range(-62.0, 62.0), 0.0, rng.range(-62.0, 62.0));
        let (_, green) = ground_mix(w, p.x, p.z);
        let foot = !w.body_free(p, 0.35, 0.5) && w.body_free(p, 0.02, 0.5);
        if w.floor_at(p) < 0.0 || !w.body_free(p, 0.02, 1.0) || !(foot && rng.chance(0.5) || green > 0.5) {
            continue;
        }
        n += 1;
        if n > 1500 && !grassy {
            break;
        }
        let s = if green > 0.5 { rng.range(0.16, 0.32) } else { rng.range(0.14, 0.34) };
        let a = rng.range(0.0, TAU);
        g.set(m::CARD);
        if grassy && !(foot && rng.chance(0.4)) {
            // Hierba en manchas, siempre más baja que alguien tumbado: que no esconda a nadie
            let s = s * if noise2(p.x * 0.15, p.z * 0.15 + 70.0) > 0.5 { 0.72 } else { 0.5 };
            g.id = 0.42;
            g.auto = false;
            // Cruzadas: así ninguna mata se ve de filo
            for a in [a, a + 1.6] {
                g.card(p + V3::UP * (s * 0.9), v3(a.cos(), 0.0, a.sin()) * (s * 2.4), V3::UP * s, V3::UP, GRASS, WHITE);
            }
            g.auto = true;
            continue;
        }
        let light = rng.range(0.85, 1.15);
        g.sprig(p + V3::UP * (s * 0.62), s, V3::UP, if rng.chance(0.5) { IVY } else { LEAF[1] }, [light, light, light * 0.9, 1.0]);
    }
}

/// Arena, lomas peladas y palmerales hasta el horizonte.
fn desert(g: &mut Geo, rng: &mut Rng, oasis: bool) {
    g.set(m::GROUND);
    g.id = 0.42;
    let far = 1500.0;
    for (x0, x1, z0, z1) in [(-far, far, 76.0, far), (-far, far, -far, -76.0), (76.0, far, -76.0, 76.0), (-far, -76.0, -76.0, 76.0)] {
        g.quad_grid(v3(x0, -0.05, z0), V3::X * (x1 - x0), V3::Z * (z1 - z0), V3::UP, [0.0, 0.0, 1.0, 0.42], 8, 8);
    }
    for k in 0..34 {
        let a = k as f32 * 2.4;
        let d = rng.range(230.0, 620.0);
        let r = rng.range(50.0, 130.0);
        let c = v3(a.cos() * d, -6.0, a.sin() * d);
        g.set(m::PLAIN).sphere_hi(c, v3(r, rng.range(24.0, 62.0), r * rng.range(0.6, 1.2)), shade([1.0, 0.64, 0.46, 1.0], rng.range(0.88, 1.08)));
    }
    for _ in 0..if oasis { 70 } else { 9 } {
        let a = rng.range(0.0, TAU);
        let d = rng.range(108.0, 210.0);
        let h = rng.range(6.0, 9.0);
        palm(g, v3(a.cos() * d, 0.0, a.sin() * d), h, rng);
    }
    if !oasis {
        // Dunas bajas alrededor: sin ellas el campo de batalla parece una mesa
        for _ in 0..80 {
            let (a, d) = (rng.range(0.0, TAU), rng.range(104.0, 230.0));
            let r = rng.range(9.0, 24.0);
            g.set(m::PLAIN).sphere_hi(v3(a.cos() * d, -1.0, a.sin() * d), v3(r, rng.range(2.4, 5.0), r * rng.range(0.5, 0.9)), shade([0.86, 0.70, 0.50, 1.0], rng.range(0.94, 1.06)));
        }
        return;
    }
    for _ in 0..60 {
        let a = rng.range(0.0, TAU);
        let d = rng.range(106.0, 190.0);
        let (c, s, h) = (v3(a.cos() * d, 0.0, a.sin() * d), rng.range(3.0, 6.0), rng.range(3.0, 7.0));
        g.set(m::PLASTER).aabb(&Aabb::new(c - v3(s, 0.0, s), c + v3(s, h, s)), WHITE);
        if rng.chance(0.3) {
            g.sphere_hi(c + V3::UP * h, v3(s * 0.6, s * 0.6, s * 0.6), WHITE);
        }
    }
}

/// Tejados y arboledas a lo lejos: el resto de la ciudad.
fn distance(g: &mut Geo, w: &World, rng: &mut Rng) {
    if arid(w.map_id) {
        desert(g, rng, w.map_id == TUNIS);
        return;
    }
    if atrezo::beyond(g, w, rng) {
        return;
    }
    let farm = matches!(w.map_id, FARM | MERE | BRECOURT | BURGUNDY | VILLERS);
    g.set(m::GROUND);
    g.id = 0.42;
    // En la granja se ve el horizonte desde el pajar
    let far = if farm || matches!(w.map_id, STATION | LAKE | PAMPLONA | ROSTOV) { 1500.0 } else { 400.0 };
    for (x0, x1, z0, z1) in [(-far, far, 76.0, far), (-far, far, -far, -76.0), (76.0, far, -76.0, 76.0), (-far, -76.0, -76.0, 76.0)] {
        g.quad_grid(v3(x0, -0.05, z0), V3::X * (x1 - x0), V3::Z * (z1 - z0), V3::UP, if farm || snowy(w.map_id) { [0.0, 1.0, 1.0, 0.42] } else { [0.2, 0.6, 1.0, 0.42] }, 8, 8);
    }
    if farm {
        // Campos con sus lindes, y el pueblo al norte
        for k in 0..46 {
            let a = k as f32 * 2.4;
            let d = rng.range(92.0, 250.0);
            let (c, l) = (v3(a.cos() * d, 0.0, a.sin() * d), rng.range(14.0, 40.0));
            let e = if rng.chance(0.5) { v3(l, 0.0, 1.2) } else { v3(1.2, 0.0, l) };
            g.set(m::LEAVES).aabb(&Aabb::new(c - e, c + e + V3::UP * rng.range(3.0, 5.0)), shade(if w.map_id == BURGUNDY { [0.60, 0.34, 0.18, 1.0] } else { [0.36, 0.44, 0.22, 1.0] }, rng.range(0.85, 1.1)));
        }
        tower(g, &Aabb::new(v3(-64.0, 0.0, 196.0), v3(-56.8, 25.0, 203.2)), 41.0);
    }
    if w.map_id == LAKE {
        // La sierra al sur, con sus molinos de viento, y el edificio blanco de bandas al oeste
        for k in 0..13 {
            let x = -620.0 + k as f32 * 105.0;
            let h = 44.0 + 26.0 * (k as f32 * 0.8).sin() + rng.range(0.0, 14.0);
            g.set(m::PLAIN).sphere_hi(v3(x, -8.0, -780.0), v3(120.0, h, 60.0), [0.34, 0.46, 0.58, 1.0]);
            if k % 2 == 0 {
                let p = v3(x, h - 14.0, -735.0);
                g.cylinder(p, p + V3::UP * 26.0, 0.9, 0.6, 5, WHITE, false);
                for b in 0..3 {
                    let a = b as f32 * TAU / 3.0 + k as f32;
                    g.cylinder(p + V3::UP * 26.0, p + v3(a.cos() * 13.0, 26.0 + a.sin() * 13.0, 0.0), 0.8, 0.2, 5, WHITE, false);
                }
            }
        }
        for f in 0..9 {
            let (c, e) = (v3(112.0, 1.6 + f as f32 * 3.0, 34.0), if f == 8 { 6.0 } else { 0.0 });
            g.set(m::PLAIN).aabb(&Aabb::new(c - v3(9.0 - e, 1.6, 17.0 - e), c + v3(9.0 - e, 0.0, 17.0 - e)), [0.16, 0.17, 0.21, 1.0]);
            g.aabb(&Aabb::new(c - v3(9.8 - e, 0.0, 17.8 - e), c + v3(9.8 - e, 1.4, 17.8 - e)), [0.94, 0.94, 0.95, 1.0]);
        }
    }
    if w.map_id == PAMPLONA {
        // La catedral, asomada por detrás de la Navarrería
        for x in [-60.0f32, -42.0] {
            tower(g, &Aabb::new(v3(x - 3.6, 0.0, 84.0), v3(x + 3.6, 25.0, 91.2)), 34.0);
        }
        g.set(m::ASHLAR).aabb(&Aabb::new(v3(-56.4, 0.0, 85.0), v3(-45.6, 17.0, 120.0)), WHITE);
    }
    for _ in 0..if farm { 9 } else { 120 } {
        let a = rng.range(0.0, TAU);
        let d = rng.range(112.0, 240.0);
        let (x, z) = (a.cos() * d, a.sin() * d);
        let (hw, hd) = (rng.range(4.0, 8.0), rng.range(4.0, 7.0));
        let h = House { x0: x - hw, x1: x + hw, z0: z - hd, z1: z + hd, floors: 2 + rng.index(3) as u8, kind: Kind::Backdrop, doors: vec![], mat: Mat::Plaster, seed: 1, tall: 0.0 };
        g.set(m::PLASTER).aabb(&Aabb::new(v3(h.x0, 0.0, h.z0), v3(h.x1, h.eaves(), h.z1)), WHITE);
        roof(g, &h, rng);
        for side in SIDES {
            let (a0, _, _) = h.wall_line(side);
            for (q, _) in h.bays(side) {
                for f in 0..h.floors {
                    let n = side.normal();
                    g.set(m::CARD).card(h.at(side, a0 + q, f as f32 * FLOOR_H + 1.6, 0.05), side_of(n) * 0.6, V3::UP * 0.9, n, WINDOW[0], WHITE);
                }
            }
        }
    }
    for _ in 0..if farm { 130 } else { 70 } {
        let a = rng.range(0.0, TAU);
        let d = rng.range(if farm { 72.0 } else { 84.0 }, 230.0);
        let s = rng.range(1.2, 2.0);
        tree(g, v3(a.cos() * d, -0.2, a.sin() * d), s, snowy(w.map_id), if w.map_id == LAKE { [0.60, 0.74, 0.38] } else { [1.0; 3] }, BARK, rng);
    }
}

fn cart(g: &mut Geo, c: V3) {
    let wood = [0.86, 0.78, 0.7, 1.0];
    g.set(m::WOOD);
    g.obox(c + v3(0.0, 0.62, 0.0), IDENT, [1.1, 0.06, 0.62], wood);
    for sz in [-1.0f32, 1.0] {
        g.obox(c + v3(0.0, 0.82, sz * 0.6), IDENT, [1.1, 0.18, 0.03], wood);
        let a = c + v3(0.1, 0.5, sz * 0.72);
        for k in 0..12 {
            let t = k as f32 / 12.0 * TAU;
            let d = v3(t.cos(), t.sin(), 0.0);
            g.obox(a + d * 0.46, [d, v3(-t.sin(), t.cos(), 0.0), V3::Z], [0.045, 0.13, 0.04], shade(wood, 0.8));
            g.cylinder(a, a + d * 0.45, 0.02, 0.02, 4, wood, false);
        }
        g.cylinder(a - V3::Z * 0.09, a + V3::Z * 0.09, 0.09, 0.09, 8, shade(wood, 0.7), true);
        g.cylinder(c + v3(-1.1, 0.6, sz * 0.25), c + v3(-2.2, 0.25, sz * 0.25), 0.04, 0.03, 6, wood, false);
    }
    g.set(m::HAY).sphere_hi(c + v3(0.0, 0.9, 0.0), v3(1.0, 0.42, 0.55), [0.80, 0.66, 0.40, 1.0]);
}

/// Listones en las aristas de una caja de munición.
fn crate_frame(g: &mut Geo, b: &Aabb, col: Col) {
    let (c, s, t) = (b.center(), b.size() * 0.5, 0.05);
    g.set(m::WOOD);
    for y in [-1.0f32, 1.0] {
        for q in [-1.0f32, 1.0] {
            g.obox(c + v3(0.0, y * (s.y - t + 0.01), q * (s.z - t + 0.015)), IDENT, [s.x + 0.012, t, t], col);
            g.obox(c + v3(q * (s.x - t + 0.015), y * (s.y - t + 0.01), 0.0), IDENT, [t, t, s.z + 0.012], col);
            g.obox(c + v3(q * (s.x - t + 0.012), 0.0, y * (s.z - t + 0.012)), IDENT, [t, s.y, t], col);
        }
    }
}

/// Carro de combate quemado: cañón hacia -Z.
fn tank(g: &mut Geo, c: V3) {
    let (olive, dark) = ([0.40, 0.38, 0.25, 1.0], [0.20, 0.19, 0.19, 1.0]);
    let ax = [V3::X, V3::UP, -V3::Z];
    g.set(m::METAL);
    // Casco: perfil lateral (adelante, arriba)
    let hull = [(-3.1, 0.55), (-2.7, 0.35), (2.3, 0.35), (2.95, 0.75), (2.85, 1.0), (1.55, 1.72), (-2.6, 1.6), (-3.05, 1.25)];
    g.extrude(c, ax, &hull, 1.02, 0.05, olive);
    let deck = [(-3.0, 1.12), (2.25, 1.12), (1.5, 1.68), (-2.6, 1.58)];
    g.extrude(c, ax, &deck, 1.5, 0.05, olive);
    for s in [-1.0f32, 1.0] {
        let x = c + V3::X * (s * 1.3);
        let track = [(-3.15, 0.62), (-2.7, 0.08), (2.35, 0.08), (3.1, 0.6), (3.0, 0.98), (2.6, 1.1), (-2.8, 1.1), (-3.1, 0.95)];
        g.extrude(x, ax, &track, 0.27, 0.03, dark);
        for k in 0..6 {
            let q = x + v3(s * 0.2, 0.36, 2.0 - k as f32 * 0.82);
            g.cylinder(q, q + V3::X * (s * 0.12), 0.27, 0.25, 12, shade(olive, 0.8), true);
            g.cylinder(q, q + V3::X * (s * 0.16), 0.09, 0.08, 8, shade(olive, 0.6), true);
        }
        for z in [-2.65f32, 2.65] {
            let q = x + v3(s * 0.2, 0.62, z);
            g.cylinder(q, q + V3::X * (s * 0.12), 0.3, 0.28, 12, shade(olive, 0.8), true);
        }
        // Eslabones
        for k in 0..26 {
            let z = c.z - 2.4 + k as f32 * 0.19;
            for y in [0.07f32, 1.1] {
                g.obox(v3(x.x, y, z), IDENT, [0.29, 0.025, 0.06], shade(dark, 0.85));
            }
        }
    }
    // Torre de fundición, girada, y cañón
    let (sn, cs) = 0.45f32.sin_cos();
    let f = v3(-sn, 0.0, -cs);
    let r = f.cross(V3::UP).norm();
    let t = c + v3(0.0, 1.66, 0.35);
    g.cylinder(t - V3::UP * 0.08, t + V3::UP * 0.5, 1.08, 0.98, 18, olive, false);
    g.sphere_hi(t + V3::UP * 0.48, v3(0.99, 0.32, 0.99), olive);
    g.obox(t + f * 0.95 + V3::UP * 0.28, [r, V3::UP, f], [0.42, 0.25, 0.2], shade(olive, 0.92));
    g.cylinder(t + f * 1.1 + V3::UP * 0.3, t + f * 3.6 + V3::UP * 0.12, 0.095, 0.075, 10, olive, true);
    g.cylinder(t + f * 3.45 + V3::UP * 0.13, t + f * 3.75 + V3::UP * 0.11, 0.11, 0.11, 10, shade(olive, 0.8), true);
    g.cylinder(t - f * 0.25 + r * 0.35 + V3::UP * 0.7, t - f * 0.25 + r * 0.35 + V3::UP * 0.88, 0.32, 0.3, 14, shade(olive, 0.75), true);
    // Estrella blanca en los costados de la torre
    for s in [-1.0f32, 1.0] {
        let o = t + r * (s * 1.05) + V3::UP * 0.2;
        g.set(m::PLAIN);
        g.next_id();
        g.auto = false;
        for k in 0..5 {
            let p = |a: f32, q: f32| o + (f * a.sin() + V3::UP * a.cos()) * q;
            let a = k as f32 * TAU / 5.0;
            for d in [-1.0f32, 1.0] {
                g.tri_n(o, p(a, 0.25), p(a + d * TAU / 10.0, 0.1), r * s, [0.88, 0.86, 0.78, 1.0]);
            }
        }
        g.auto = true;
    }
}

fn sandbags(g: &mut Geo, b: &Aabb, rng: &mut Rng) {
    let mut sacks: Vec<(V3, V3, Col)> = Vec::new();
    let along_x = b.size().x >= b.size().z;
    let (len, thick) = if along_x { (b.size().x, b.size().z) } else { (b.size().z, b.size().x) };
    let layers = (b.size().y / 0.21).round().max(1.0) as usize;
    let lh = b.size().y / layers as f32;
    let bag = 0.58;
    for l in 0..layers {
        for row in 0..2 {
            let mut t = if l % 2 == 1 { -bag * 0.5 } else { 0.0 };
            while t < len {
                let (t0, t1) = (t.max(0.0), (t + bag).min(len));
                if t1 - t0 > 0.12 {
                    let tc = (t0 + t1) * 0.5;
                    let y = b.min.y + (l as f32 + 0.5) * lh;
                    let off = (row as f32 - 0.5) * thick * 0.5;
                    let c = if along_x { v3(b.min.x + tc, y, b.center().z + off) } else { v3(b.center().x + off, y, b.min.z + tc) };
                    let half = (t1 - t0) * 0.5 + 0.03;
                    let deep = thick * 0.27;
                    sacks.push((c, v3(if along_x { half } else { deep }, lh * 0.64, if along_x { deep } else { half }), shade([0.74, 0.64, 0.48, 1.0], rng.range(0.86, 1.06))));
                }
                t += bag;
            }
        }
    }
    // De lejos, bolas con la cuarta parte de caras: a esa distancia no cambia ni un píxel
    let first = g.id;
    for (mat, level) in [(m::SACK, 2), (m::SACK_FAR, 1)] {
        // Los dos juegos llevan los mismos números de pieza: misma tinta
        g.id = first;
        for &(c, r, col) in &sacks {
            let from = g.i.len();
            let base = g.v.len();
            g.set(m::CLOTH).sphere_ex(c, r, col, level, None);
            g.v[base..].iter_mut().for_each(|v| v.m = mat);
            // Lo que queda dentro de otro saco no se ve nunca
            let within = |p: V3, (o, q, _): &(V3, V3, Col)| v3((p.x - o.x) / q.x, (p.y - o.y) / q.y, (p.z - o.z) / q.z).len() < 0.99;
            let faces = g.i.split_off(from);
            for f in faces.chunks(3) {
                if !sacks.iter().any(|s| s.0 != c && f.iter().all(|&k| within(g.v[k as usize].p, s))) {
                    g.i.extend_from_slice(f);
                }
            }
        }
    }
}
