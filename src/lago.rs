//! El parque del lago de Barañáin, medido sobre la foto aérea que pasó el dueño: el
//! lago con sus entrantes, la isla alargada y el mirador redondo; el paseo doble hasta
//! la glorieta, el estanque, la plaza roja, el skate y el parque infantil; y alrededor,
//! las hileras de adosados de ladrillo. Encogido para jugar, sobre todo a lo largo.
//! El norte es +Z y el este, -X (como en el minimapa).

use crate::math::*;
use crate::world::*;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::OnceLock;

/// Fondo del lago y superficie del agua: tumbado en el fondo, asoman los ojos
pub const BED: f32 = -0.6;
pub const WATER: f32 = -0.27;
/// Mirador redondo: centro y radio de la barandilla
pub const LOOKOUT: (V3, f32) = (V3 { x: 18.0, y: 0.0, z: 2.0 }, 6.35);
/// Glorieta del paseo
pub const CIRCLE: (V3, f32) = (V3 { x: -14.0, y: 0.0, z: 0.0 }, 8.0);
/// Estanque: x0, x1, z0, z1
pub const POND: [f32; 4] = [-41.0, -32.0, -2.0, 2.0];
pub const RED_SQUARE: [f32; 4] = [-51.5, -43.0, -4.5, 4.5];
pub const SKATE: [f32; 4] = [-53.0, -41.0, -16.0, -6.5];
pub const PLAYGROUND: [f32; 4] = [-53.5, -40.5, -26.0, -17.0];
/// Plazoleta redonda del nordeste
pub const ROUND: (V3, f32) = (V3 { x: -42.0, y: 0.0, z: 16.0 }, 4.2);
/// Pasos entre los adosados, que siguen como senderos por el césped
pub const PATHS: [f32; 4] = [38.0, 15.0, -7.3, -29.0];
/// Avenida del Valle, de `x` a `x`, y calles de detrás de las casas, de |z| a |z|
pub const AVENUE: [f32; 2] = [-61.5, -55.0];
pub const STREET: [f32; 2] = [43.0, 51.0];

const YELLOW: [f32; 3] = [0.92, 0.74, 0.18];
const RED: [f32; 3] = [0.78, 0.24, 0.18];
const BLUE: [f32; 3] = [0.20, 0.42, 0.66];

/// De un punto de la foto aérea (píxeles) al mapa: el paseo queda a lo largo de X.
fn photo(px: f32, py: f32) -> V3 {
    let (dx, dy) = (px - 550.0, py - 412.0);
    v3(LOOKOUT.0.x - 0.098 * (0.819 * dx + 0.574 * dy), 0.0, LOOKOUT.0.z + 0.098 * (0.574 * dx - 0.819 * dy))
}

/// Orillas, a línea cerrada y ya suavizada: la de fuera (con el mirador) y la de la isla.
pub fn shores() -> &'static [Vec<V3>; 2] {
    static S: OnceLock<[Vec<V3>; 2]> = OnceLock::new();
    S.get_or_init(|| {
        let mut outer = vec![(345.0, 140.0), (395.0, 143.0), (402.0, 168.0), (430.0, 195.0), (455.0, 212.0), (480.0, 220.0), (497.0, 205.0), (497.0, 150.0), (507.0, 122.0), (545.0, 125.0), (580.0, 150.0), (615.0, 188.0), (660.0, 233.0), (712.0, 252.0), (700.0, 300.0), (670.0, 350.0), (645.0, 395.0), (630.0, 418.0)];
        for k in 0..=13 {
            let a = (5.0 - 283.0 * k as f32 / 13.0).to_radians();
            outer.push((550.0 + 68.0 * a.cos(), 412.0 + 68.0 * a.sin()));
        }
        outer.extend([(566.0, 492.0), (545.0, 508.0), (520.0, 520.0), (490.0, 548.0), (420.0, 570.0), (360.0, 592.0), (318.0, 600.0), (305.0, 580.0), (300.0, 540.0), (290.0, 495.0), (262.0, 470.0), (235.0, 455.0), (213.0, 430.0), (207.0, 385.0), (238.0, 350.0), (280.0, 350.0), (330.0, 362.0), (372.0, 348.0), (383.0, 330.0), (355.0, 290.0), (320.0, 262.0), (316.0, 200.0), (322.0, 165.0)]);
        let isle = vec![(335.0, 440.0), (350.0, 405.0), (395.0, 385.0), (400.0, 330.0), (420.0, 280.0), (500.0, 265.0), (545.0, 258.0), (555.0, 280.0), (520.0, 310.0), (470.0, 330.0), (440.0, 370.0), (430.0, 430.0), (400.0, 480.0), (375.0, 492.0), (345.0, 470.0)];
        [outer, isle].map(|p| {
            let mut p: Vec<V3> = p.into_iter().map(|(x, y)| photo(x, y)).collect();
            for _ in 0..2 {
                // Recorta las esquinas (Chaikin)
                let n = p.len();
                p = (0..n).flat_map(|i| [p[i].lerp(p[(i + 1) % n], 0.25), p[i].lerp(p[(i + 1) % n], 0.75)]).collect();
            }
            p
        })
    })
}

/// Distancia con signo a una línea cerrada: positiva dentro.
fn inside(line: &[V3], x: f32, z: f32) -> f32 {
    let (mut d, mut odd) = (f32::MAX, false);
    for (i, a) in line.iter().enumerate() {
        let b = line[(i + 1) % line.len()];
        let (ex, ez, px, pz) = (b.x - a.x, b.z - a.z, x - a.x, z - a.z);
        let t = ((px * ex + pz * ez) / (ex * ex + ez * ez).max(1e-9)).clamp(0.0, 1.0);
        d = d.min((px - ex * t).hypot(pz - ez * t));
        if (a.z > z) != (b.z > z) && x < a.x + (z - a.z) / (b.z - a.z) * ex {
            odd = !odd;
        }
    }
    if odd { d } else { -d }
}

/// Metros hacia dentro del agua (negativo, en tierra).
pub fn shore(x: f32, z: f32) -> f32 {
    if x < 4.0 || z.abs() > 40.0 {
        return -20.0;
    }
    let [outer, isle] = shores();
    inside(outer, x, z).min(-inside(isle, x, z))
}

impl World {
    fn painted(&mut self, a: V3, b: V3, col: [f32; 3], mat: Mat) {
        self.add_hidden(a, b, mat);
        self.props.push(Prop::Cloth { b: Aabb::new(a, b), col });
    }

    /// El vaso del lago, por hileras de un metro, con un escalón en la orilla.
    fn basin(&mut self) {
        for j in -32..32 {
            let z = j as f32;
            let at = |i: i32| shore(i as f32 + 0.5, z + 0.5);
            let mut i = 6;
            while i < 58 {
                // 0 tierra firme, 1 borde de tierra, 2 escalón, 3 fondo
                let kind = |s: f32| if s < -1.7 { 0 } else if s < 0.0 { 1 } else if s < 1.0 { 2 } else { 3 };
                let (k, i0) = (kind(at(i)), i);
                while i < 58 && kind(at(i)) == k {
                    i += 1;
                }
                let (a, b) = (v3(i0 as f32, BED, z), v3(i as f32, 0.0, z + 1.0));
                match k {
                    1 => self.add_hidden(a, b, Mat::Ground),
                    2 => self.add_hidden(a, v3(b.x, BED * 0.5, b.z), Mat::Stone),
                    _ => {}
                }
                if k >= 2 {
                    // La misma tira de agua sigue al lado: un solo hoyo
                    match self.pits.last_mut() {
                        Some(p) if p.max.x == a.x && p.min.z == a.z => p.max.x = b.x,
                        _ => self.pits.push(Aabb::new(a, b)),
                    }
                }
            }
        }
        for i in 2..=13 {
            for j in -7..=7 {
                let p = v3(i as f32 * 4.0, BED, j as f32 * 4.0);
                if shore(p.x, p.z) > 1.8 {
                    self.waypoints.push(p);
                }
            }
        }
    }

    /// Escalones macizos que suben hacia `dir` en X: gradas y rampas.
    fn tiers(&mut self, x: f32, z: [f32; 2], n: usize, run: f32, dir: f32, mat: Mat) {
        for k in 0..n {
            let a = x + dir * k as f32 * run;
            self.add(v3(a, 0.0, z[0]), v3(a + dir * run, 0.36 * (k + 1) as f32, z[1]), mat);
        }
    }

    pub(crate) fn bench(&mut self, c: V3, along_x: bool) {
        let (l, d) = if along_x { (v3(0.9, 0.0, 0.0), v3(0.0, 0.0, 0.25)) } else { (v3(0.0, 0.0, 0.9), v3(0.25, 0.0, 0.0)) };
        self.add(c - l - d, c + l + d + V3::UP * 0.46, Mat::Wood);
    }

    /// Autobús atravesado en la avenida, a lo largo de X.
    fn bus(&mut self, c: V3) {
        let cream = [0.90, 0.85, 0.70];
        let green = [0.16, 0.36, 0.26];
        self.painted(c + v3(-4.6, 0.35, -1.2), c + v3(4.6, 1.45, 1.2), green, Mat::Metal);
        self.painted(c + v3(-4.4, 1.45, -1.15), c + v3(4.5, 2.75, 1.15), cream, Mat::Metal);
        self.add_hidden(c + v3(-4.0, 0.0, -1.1), c + v3(4.0, 0.35, 1.1), Mat::Metal);
        let glass = [0.16, 0.19, 0.26];
        let mut quad = |a: V3, b: V3, col| self.props.push(Prop::Cloth { b: Aabb::new(c + a, c + b), col });
        for k in 0..6 {
            let x = -4.0 + k as f32 * 1.38;
            quad(v3(x, 1.62, -1.19), v3(x + 1.12, 2.4, 1.19), glass);
        }
        quad(v3(-4.45, 1.6, -0.95), v3(4.55, 2.45, 0.95), glass);
        quad(v3(-4.65, 0.5, -1.0), v3(4.65, 0.66, 1.0), [0.6, 0.58, 0.55]);
        quad(v3(-4.3, 2.75, -1.0), v3(4.3, 2.84, 1.0), cream);
        for x in [-2.9f32, 2.7] {
            for s in [-1.0f32, 1.0] {
                self.props.push(Prop::Cask { c: c + v3(x, 0.0, s * 1.05), r: 0.45, along_x: false });
            }
        }
    }

    /// Árbol de otro color: ciruelo rojo, tilo o sauce gris.
    fn leafy(&mut self, p: V3, size: f32, tone: Tone) {
        self.add_hidden(p - v3(0.22, 0.0, 0.22), p + v3(0.22, 3.0, 0.22), Mat::Bark);
        self.props.push(Prop::Leafy { pos: p, size, tone });
    }

    /// Conífera hasta el suelo; `slim`, ciprés.
    fn conifer(&mut self, p: V3, h: f32, slim: bool) {
        self.add_hidden(p - v3(0.2, 0.0, 0.2), p + v3(0.2, 3.5, 0.2), Mat::Bark);
        self.props.push(Prop::Conifer { pos: p, h, slim });
    }

    /// Hilera de adosados de `x0` a `x1`, con los hastiales hacia el parque.
    fn terrace(&mut self, x0: f32, x1: f32, s: f32, kinds: &[Kind]) {
        use Side::*;
        let w = (x1 - x0) / kinds.len() as f32;
        for (k, &kind) in kinds.iter().enumerate() {
            let a = x0 + k as f32 * w;
            let (z0, z1) = if s > 0.0 { (32.5, 42.0) } else { (-42.0, -32.5) };
            self.house_styled([a, a + w, z0, z1], 3, kind, &[N, S], 4);
            // Jardincito con su seto bajo, abierto delante de la puerta
            for (q0, q1) in [(a + 0.2, a + w * 0.5 - 1.3), (a + w * 0.5 + 1.3, a + w - 0.2)] {
                let (lo, hi) = (v3(q0, 0.0, s * 30.2 - 0.25), v3(q1, 0.95, s * 30.2 + 0.25));
                self.add_hidden(lo, hi, Mat::Hedge);
                self.props.push(Prop::Vines(Aabb::new(lo, hi)));
            }
        }
    }

    pub fn lake() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World {
            turrets: Vec::new(),
            foliage: Vec::new(),
            crops: Vec::new(),
            blocks: Vec::new(),
            props: Vec::new(),
            fires: Vec::new(),
            pits: Vec::new(),
            half: 64.0,
            allied_spawns: Vec::new(),
            axis_spawns: Vec::new(),
            flag_bases: [v3(0.0, 0.0, -47.0), v3(0.0, 0.0, 47.0)],
            bomb_sites: [LOOKOUT.0, v3(-47.2, 0.0, 0.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: LAKE,
            scene: None,
        };
        w.basin();

        // ---- Mirador: pretil blanco por todo el borde menos por donde llega el paseo
        let (c, r) = LOOKOUT;
        for k in 0..28 {
            let a = k as f32 * PI / 14.0;
            let p = c + v3(a.cos() * r, 0.0, a.sin() * r);
            // El cuello mira al sudeste de la foto: hacia el paseo
            if lookout_gap(a) {
                continue;
            }
let p = c.lerp(p, 0.97);
            w.add_hidden(v3(p.x - 0.55, BED, p.z - 0.55), v3(p.x + 0.55, 1.0, p.z + 0.55), Mat::Ashlar);
        }
        w.waypoints.extend([c, c + v3(3.0, 0.0, 1.5), c + v3(1.0, 0.0, -3.5), c + v3(-5.0, 0.0, -3.0), c + v3(0.0, 0.0, 4.0)]);
        for (x, z) in [(2.6, 2.6), (3.2, -2.0), (-1.2, 4.0)] {
            w.leafy(c + v3(x, 0.0, z), 0.55, Tone::Lime);
        }
        w.sandbags(c + v3(-1.6, 0.0, -1.2), c + v3(1.4, 1.05, -0.4));

        // ---- Isla y orillas, arboladas como en la foto
        for (x, y, h) in [(420.0, 300.0, 0.0f32), (412.0, 345.0, 0.0), (392.0, 408.0, 0.0), (372.0, 455.0, 0.0), (468.0, 296.0, 0.0), (530.0, 280.0, 1.0)] {
            w.leafy(photo(x, y), 0.8, if h > 0.0 { Tone::Lime } else { Tone::Silver });
        }
        for (x, y, h) in [(296.0, 172.0, 7.5f32), (285.0, 235.0, 9.0), (262.0, 310.0, 8.0), (205.0, 352.0, 9.0), (308.0, 318.0, 7.0), (345.0, 325.0, 6.0), (245.0, 255.0, 8.5), (232.0, 520.0, 8.0), (270.0, 545.0, 7.0), (200.0, 480.0, 7.5)] {
            w.conifer(photo(x, y), h, false);
        }
        for (x, y) in [(432.0, 165.0), (468.0, 188.0), (590.0, 118.0), (640.0, 170.0), (240.0, 200.0), (250.0, 580.0), (330.0, 640.0), (440.0, 612.0), (180.0, 420.0)] {
            let p = photo(x, y);
            w.tree(p.x, p.z);
        }
        // Barrera de árboles oscuros entre el lago y la pradera
        for (x, y) in [(725.0, 285.0), (712.0, 325.0), (695.0, 360.0), (672.0, 395.0), (520.0, 562.0), (555.0, 535.0), (588.0, 520.0)] {
            w.leafy(photo(x, y), 0.85, Tone::Dark);
        }
        for (x, y) in [(300.0, 440.0), (330.0, 520.0), (440.0, 470.0), (460.0, 240.0), (560.0, 180.0), (600.0, 270.0), (240.0, 400.0)] {
            w.props.push(Prop::Duck(v3(photo(x, y).x, WATER, photo(x, y).z)));
        }

        // ---- Paseo doble con los árboles redondos en medio, y la glorieta
        for (x, tone) in [(3.0f32, Tone::Lime), (-1.5, Tone::Dark), (-23.5, Tone::Lime), (-27.5, Tone::Dark)] {
            w.leafy(v3(x, 0.0, 0.0), 0.75, tone);
        }
        let g = CIRCLE.0;
        w.add(g + v3(-3.0, 0.0, -1.6), g + v3(3.0, 0.36, 1.6), Mat::Ashlar);
        for (x, h) in [(-1.4f32, 3.4f32), (0.0, 4.6), (1.4, 3.0)] {
            // La escultura del 0,7 %: aquí, tres prismas nuestros
            w.add(g + v3(x - 0.3, 0.36, -0.3), g + v3(x + 0.3, h, 0.3), Mat::Metal);
        }
        for s in [-1.0f32, 1.0] {
            // Hileras cruzadas: tilos en la glorieta y ciruelos rojos antes del estanque
            for k in 0..5 {
                w.leafy(v3(-14.0 + 0.8 * (k % 2) as f32, 0.0, s * (10.5 + 3.6 * k as f32)), 0.85, Tone::Lime);
                w.leafy(v3(-30.4 - 0.7 * (k % 2) as f32, 0.0, s * (8.0 + 3.9 * k as f32)), 0.95, Tone::Plum);
            }
            // Arbustos a los lados del paseo
            for (x, l) in [(7.0f32, 2.4f32), (0.5, 3.0), (-4.5, 2.2), (-22.8, 3.0), (-27.2, 1.6)] {
                let (lo, hi) = (v3(x - l * 0.5, 0.0, s * 7.2 - 0.4), v3(x + l * 0.5, 1.1, s * 7.2 + 0.4));
                w.add_hidden(lo, hi, Mat::Hedge);
                w.props.push(Prop::Vines(Aabb::new(lo, hi)));
            }
            for (x, z) in [(1.5f32, 11.0f32), (-3.0, 13.5), (4.5, 14.5), (-7.5, 11.5)] {
                w.leafy(v3(x, 0.0, s * z), 0.75, if (x + z) as i32 % 2 == 0 { Tone::Dark } else { Tone::Plum });
            }
        }
        // Al norte, pradera y coníferas; al sur, arboleda cerrada
        for (x, z, h, slim) in [(-19.5, 12.0, 7.5, false), (-24.0, 15.0, 6.5, false), (-19.0, 18.5, 9.5, true), (-22.0, 22.5, 9.0, true), (-26.5, 20.0, 8.0, false), (-26.0, 10.5, 10.0, true), (-35.5, 20.5, 7.0, false), (-50.5, 21.0, 7.5, false), (-36.0, -21.5, 8.0, false), (-37.5, -11.0, 7.0, false)] {
            w.conifer(v3(x, 0.0, z), h, slim);
        }
        for (x, z) in [(-19.0, -12.0), (-24.5, -13.5), (-20.0, -18.5), (-26.0, -20.0), (-19.0, -24.0), (5.0, -20.0), (-1.0, -22.5), (-7.0, -19.0), (9.0, -24.0), (5.0, 23.5), (-10.0, 23.5), (-47.5, 10.5), (-51.0, 14.5), (-36.0, 11.0), (-52.0, -28.0)] {
            w.tree(x, z);
        }

        // ---- Estanque verdoso entre sauces grises, y la plaza roja
        let [x0, x1, z0, z1] = POND;
        w.pits.push(Aabb::new(v3(x0, -0.36, z0), v3(x1, 0.0, z1)));
        for (a, b) in [(v3(x0 - 1.0, -0.36, z0 - 1.0), v3(x0, 0.0, z1 + 1.0)), (v3(x1, -0.36, z0 - 1.0), v3(x1 + 1.0, 0.0, z1 + 1.0)), (v3(x0, -0.36, z0 - 1.0), v3(x1, 0.0, z0)), (v3(x0, -0.36, z1), v3(x1, 0.0, z1 + 1.0))] {
            w.add_hidden(a, b, Mat::Ground);
        }
        for (x, z) in [(-33.0, 4.6), (-36.8, 5.2), (-40.5, 4.5), (-33.4, -4.8), (-37.2, -5.2), (-41.0, -4.7)] {
            w.leafy(v3(x, 0.0, z), 0.85, Tone::Silver);
        }

        // ---- Skate: losa con rampas enfrentadas y cajón
        w.tiers(-50.6, [-14.5, -8.0], 4, 0.6, -1.0, Mat::Ashlar);
        w.tiers(-44.0, [-14.5, -8.0], 4, 0.6, 1.0, Mat::Ashlar);
        w.add(v3(-48.9, 0.0, -11.7), v3(-45.7, 0.5, -10.7), Mat::Ashlar);

        // ---- Parque infantil: nave abierta de cubierta blanca y remate oscuro
        let [x0, x1, z0, z1] = PLAYGROUND;
        for x in [x0 + 0.3, (x0 + x1) * 0.5, x1 - 0.3] {
            for z in [z0 + 0.3, z1 - 0.3] {
                w.add(v3(x - 0.14, 0.0, z - 0.14), v3(x + 0.14, 4.8, z + 0.14), Mat::Metal);
            }
        }
        w.painted(v3(x0, 4.8, z0), v3(x1, 5.0, z1), [0.94, 0.94, 0.92], Mat::Metal);
        let dark = [0.17, 0.19, 0.25];
        for (a, b) in [(v3(x0, 3.2, z0), v3(x1, 4.8, z0 + 0.12)), (v3(x0, 3.2, z1 - 0.12), v3(x1, 4.8, z1)), (v3(x0, 3.2, z0), v3(x0 + 0.12, 4.8, z1)), (v3(x1 - 0.12, 3.2, z0), v3(x1, 4.8, z1))] {
            w.painted(a, b, dark, Mat::Metal);
        }
        // Torre con escalera y tobogán
        let o = v3(-49.0, 0.0, -21.6);
        w.painted(o + v3(0.0, 1.32, -1.3), o + v3(2.6, 1.44, 1.3), YELLOW, Mat::Wood);
        w.tiers(o.x - 1.6, [o.z - 0.9, o.z + 0.9], 4, 0.4, 1.0, Mat::Wood);
        for (x, z) in [(0.1f32, -1.2f32), (2.5, -1.2), (0.1, 1.2), (2.5, 1.2)] {
            w.painted(o + v3(x - 0.08, 0.0, z - 0.08), o + v3(x + 0.08, 3.0, z + 0.08), BLUE, Mat::Wood);
        }
        w.painted(o + v3(-0.1, 3.0, -1.4), o + v3(2.7, 3.14, 1.4), RED, Mat::Wood);
        for z in [-1.3f32, 1.2] {
            w.painted(o + v3(0.1, 1.44, z), o + v3(2.5, 2.3, z + 0.1), BLUE, Mat::Wood);
        }
        w.waypoints.push(o + v3(1.3, 1.44, 0.0));
        for k in 0..8 {
            let (x, y) = (2.6 + k as f32 * 0.36, 1.4 - k as f32 * 0.17);
            w.painted(o + v3(x, y - 0.17, -0.5), o + v3(x + 0.36, y, 0.5), RED, Mat::Metal);
        }

        // ---- Casas: adosados al norte y al sur, bloques detrás y la curva del oeste
        w.terrace(17.5, 35.0, 1.0, &[Solid, Stairs, Solid]);
        w.terrace(-4.8, 12.5, 1.0, &[Open, Solid, Stairs]);
        w.terrace(-26.5, -9.8, 1.0, &[Solid, Stairs, Solid]);
        w.terrace(-53.5, -31.5, 1.0, &[Solid, Open, Solid, Solid]);
        w.terrace(17.5, 35.0, -1.0, &[Solid, Stairs, Solid]);
        w.terrace(-4.8, 12.5, -1.0, &[Stairs, Solid, Open]);
        w.terrace(-26.5, -9.8, -1.0, &[Solid, Stairs, Solid]);
        w.terrace(-53.5, -31.5, -1.0, &[Solid, Solid, Open, Solid]);
        for k in 0..6 {
            w.house_styled([56.5, 65.0, -27.0 + k as f32 * 9.0, -18.0 + k as f32 * 9.0], 3, Solid, &[W], 5);
        }
        for s in [-1.0f32, 1.0] {
            w.house_styled([41.0, 53.0, if s > 0.0 { 32.5 } else { -42.0 }, if s > 0.0 { 42.0 } else { -32.5 }], 3, Solid, &[N, S], 4);
            for (x0, x1, floors) in [(44.0, 60.0, 5), (22.0, 40.0, 6), (0.0, 18.0, 5), (-22.0, -4.0, 7), (-44.0, -26.0, 5), (-60.0, -48.0, 8)] {
                w.house([x0, x1, if s > 0.0 { 52.5 } else { -62.5 }, if s > 0.0 { 62.5 } else { -52.5 }], floors, Solid, &[if s > 0.0 { S } else { N }]);
            }
            for k in 0..2 {
                let z = 3.0 + 22.5 * k as f32;
                w.house([-68.0, -62.2, if s > 0.0 { z } else { -z - 19.0 }, if s > 0.0 { z + 19.0 } else { -z }], 6, Solid, &[E]);
            }
        }
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }

        // ---- Lo que se repite en las dos mitades
        for s in [1.0f32, -1.0] {
            // Tapias en los pasos entre casas: que no se vea de calle a calle
            for (x, z, l) in [(36.6f32, 43.4f32, 2.2f32), (16.0, 43.4, 2.2), (-6.4, 43.4, 2.2), (-28.0, 43.4, 2.2)] {
                w.wall(true, x - l * 0.5, x + l * 0.5, z * s, 0.35, 0.0, 1.9, vec![], Mat::Plaster);
            }
            w.bus(v3(8.0 * s, 0.0, 46.0 * s + s));
            for (x, z, along) in [(27.0, 27.0, true), (3.0, 26.0, true), (-12.0, 26.8, true), (-33.5, 26.0, true), (-21.0, 9.5, true), (-9.5, 16.5, false), (9.5, 9.0, true), (-34.0, 13.5, false), (-46.0, 6.6, true), (-54.0, 9.0, false), (44.0, 30.0, true), (-58.0, 22.0, true), (-58.0, 38.0, true), (25.0, 46.0, false), (-24.0, 46.0, false), (-42.0, 46.5, false), (52.0, 28.0, false)] {
                let (hx, hz) = if along { (1.5, 0.4) } else { (0.4, 1.5) };
                w.sandbags(v3(x - hx, 0.0, z * s - hz), v3(x + hx, 1.05, z * s + hz));
            }
            for (x, z, l) in [(14.0, 40.0, 0.0), (14.0, 39.0, 0.0), (14.0, 39.4, 1.0), (-8.6, 34.0, 0.0), (-30.0, 41.0, 0.0), (37.0, 35.0, 0.0), (33.0, 45.0, 0.0), (-14.0, 50.0, 0.0), (-55.0, 33.0, 0.0), (-34.0, 44.6, 0.0)] {
                w.crate_at(x, z * s, l);
            }
            for (x, z, along) in [(5.0, 6.5, true), (-20.5, 5.0, false), (-9.0, 5.8, false), (10.0, 27.5, true), (-20.0, 27.5, true)] {
                w.bench(v3(x, 0.0, z * s), along);
            }
            for (x, z) in [(0.0, 6.4), (-10.0, 8.6), (-25.0, 6.4), (-43.5, 5.2), (22.0, 30.8), (-6.0, 30.6), (-54.4, 0.8), (-54.4, 24.0)] {
                w.add_hidden(v3(x - 0.09, 0.0, z * s - 0.09), v3(x + 0.09, 3.6, z * s + 0.09), Mat::Metal);
                w.props.push(Prop::Lamp(v3(x, 0.0, z * s)));
            }
            for z in [6.0f32, 14.0, 30.0, 45.0] {
                w.tree(-58.2, z * s);
            }
        }
        for (x, y) in [(300.0, 575.0), (430.0, 545.0), (450.0, 225.0), (330.0, 190.0)] {
            // Dentro del agua, junto a la orilla
            let p = photo(x, y);
            if shore(p.x, p.z) > 2.2 {
                w.sandbags(v3(p.x - 1.4, BED, p.z - 0.4), v3(p.x + 1.4, 0.45, p.z + 0.4));
            }
        }
        w.turrets.push(Turret { pos: v3(6.0, 1.17, -26.5), stand: v3(6.0, 0.0, -27.65), yaw: FRAC_PI_2, side: 0 });
        w.turrets.push(Turret { pos: v3(-4.0, 1.17, 26.5), stand: v3(-4.0, 0.0, 27.65), yaw: -FRAC_PI_2, side: 1 });
        w.sandbags(v3(4.5, 0.0, -26.9), v3(7.5, 1.05, -26.1));
        w.sandbags(v3(-5.5, 0.0, 26.1), v3(-2.5, 1.05, 26.9));
        w.tank(v3(-58.2, 0.0, -20.0));
        w.sign(v3(-47.0, 4.0, PLAYGROUND[3] + 0.02), V3::Z, 0, 2.0);
        w.sign(v3(-17.0, 2.9, -32.5), V3::Z, 1, 2.6);
        w.sign(v3(-1.0, 2.9, 32.5), -V3::Z, 2, 2.6);

        w.fires = vec![(v3(-58.2, 1.8, -19.0), 0.55), (v3(8.0, 2.7, 47.0), 0.6), (v3(100.0, 4.0, 110.0), 2.6), (v3(-130.0, 4.0, 20.0), 2.2)];
        for x in [-52.0f32, -46.0, -37.0, -29.0, -18.0, -8.0, 1.5, 16.0, 21.0, 30.0, 38.0, 46.0] {
            w.allied_spawns.push(v3(x, 0.0, -49.8));
            w.axis_spawns.push(v3(x, 0.0, 49.8));
        }
        w.finish();
        w
    }
}

/// Tramo del mirador sin pretil: por donde llega el paseo.
pub fn lookout_gap(a: f32) -> bool {
    // En la foto se abre hacia el sudeste; aquí, hacia -X y algo al sur
    let to = photo(612.0, 478.0) - LOOKOUT.0;
    wrap_angle(a - to.z.atan2(to.x)).abs() < 0.72
}
