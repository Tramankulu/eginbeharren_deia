//! El parque del lago de Barañáin: agua por la rodilla con una isla en medio,
//! rodeada de paseo, césped y bloques de pisos de ladrillo. A un lado, el
//! anfiteatro; al otro, el parque infantil cubierto y las rampas.
//! El sitio es real; las medidas y la colocación, nuestras.

use crate::math::*;
use crate::tunez::turn;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Fondo del lago y superficie del agua: tumbado en el fondo, asoman los ojos
pub const BED: f32 = -0.6;
pub const WATER: f32 = -0.27;
/// Avenida a cada lado del parque: de `z` a `z`
pub const AVENUE: [f32; 2] = [22.5, 32.5];
/// Pasos entre bloques, que siguen como caminos hasta el agua
pub const PATHS: [f32; 4] = [-38.5, -13.0, 13.0, 38.5];
/// Arena del parque infantil
pub const SAND: [f32; 4] = [40.0, 57.0, -8.0, 8.0];

const YELLOW: [f32; 3] = [0.92, 0.74, 0.18];
const RED: [f32; 3] = [0.78, 0.24, 0.18];
const BLUE: [f32; 3] = [0.20, 0.42, 0.66];

/// Metros hacia dentro del agua (negativo, en tierra; aproximado).
pub fn shore(x: f32, z: f32) -> f32 {
    let bent = z - 3.0 * (x * 0.12).sin();
    let lake = (1.0 - ((x / 26.0).powi(2) + (bent / 13.5).powi(2)).sqrt()) * 13.5;
    lake.min(x.hypot(z) - 5.4)
}

impl World {
    fn painted(&mut self, a: V3, b: V3, col: [f32; 3], mat: Mat) {
        self.add_hidden(a, b, mat);
        self.props.push(Prop::Cloth { b: Aabb::new(a, b), col });
    }

    /// El vaso del lago, por hileras de un metro, con un escalón en la orilla.
    fn basin(&mut self) {
        for j in -20..20 {
            let z = j as f32;
            let at = |i: i32| shore(i as f32 + 0.5, z + 0.5);
            let mut i = -30;
            while i < 30 {
                // 0 tierra firme, 1 borde de tierra, 2 escalón, 3 fondo
                let kind = |s: f32| if s < -1.7 { 0 } else if s < 0.0 { 1 } else if s < 1.0 { 2 } else { 3 };
                let (k, i0) = (kind(at(i)), i);
                while i < 30 && kind(at(i)) == k {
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
        for i in -6..=6 {
            for j in -4..=4 {
                let p = v3(i as f32 * 4.2, BED, j as f32 * 4.2);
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
            flag_bases: [v3(0.0, 0.0, -57.5), v3(0.0, 0.0, 57.5)],
            bomb_sites: [v3(-46.0, 0.0, 0.0), v3(45.0, 0.0, 0.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: LAKE,
            scene: None,
        };
        w.basin();

        // ---- La isla: bordillo con barandilla amarilla, abierta en las esquinas
        for s in [-1.0f32, 1.0] {
            for (y0, y1) in [(0.42f32, 0.48f32), (0.86, 0.94)] {
                w.painted(v3(-2.0, y0, s * 4.5 - 0.04), v3(2.0, y1, s * 4.5 + 0.04), YELLOW, Mat::Metal);
                w.painted(v3(s * 4.5 - 0.04, y0, -2.0), v3(s * 4.5 + 0.04, y1, 2.0), YELLOW, Mat::Metal);
            }
            for q in [-2.0f32, 0.0, 2.0] {
                for (x, z) in [(q, s * 4.5), (s * 4.5, q)] {
                    w.painted(v3(x - 0.05, 0.0, z - 0.05), v3(x + 0.05, 0.94, z + 0.05), YELLOW, Mat::Metal);
                }
            }
            w.tree(1.6 * s, -1.5 * s);
            w.sandbags(v3(-1.4 * s - 1.2, 0.0, -2.6 * s - 0.4), v3(-1.4 * s + 1.2, 1.05, -2.6 * s + 0.4));
        }
        // La caseta de los patos
        w.add(v3(-0.5, 0.0, -0.45), v3(0.5, 0.75, 0.45), Mat::Wood);
        w.painted(v3(-0.65, 0.75, -0.6), v3(0.65, 0.85, 0.6), RED, Mat::Wood);
        for (x, z) in [(-9.0, -3.0), (-10.1, -2.2), (-8.6, -1.4), (11.5, 4.6), (12.6, 5.6), (15.0, -2.0), (-15.5, 1.5)] {
            w.props.push(Prop::Duck(v3(x, WATER, z)));
        }

        // ---- Bloques de pisos; los del norte son los del sur girados
        let flats: [([f32; 4], u8, Kind); 5] =
            [([-60.0, -43.0, -46.0, -34.5], 5, Stairs), ([-34.0, -17.0, -46.0, -34.5], 7, Open), ([-9.0, 9.0, -46.0, -34.5], 8, Solid), ([17.0, 34.0, -46.0, -34.5], 6, Stairs), ([43.0, 60.0, -46.0, -34.5], 4, Open)];
        for (r, floors, kind) in flats {
            for r in [r, turn(r)] {
                w.house(r, floors, kind, &[N, S]);
                if kind == Solid {
                    continue;
                }
                // Tabique entre dos ventanas, con su puerta
                let x = lerp(r[0] + 0.4, r[1] - 0.4, 4.0 / 6.0);
                for f in 0..if kind == Stairs { 2 } else { 1 } {
                    let y = f as f32 * FLOOR_H;
                    w.wall(false, r[2] + 0.4, r[3] - 0.4, x, 0.2, y, FLOOR_H - 0.18, vec![(3.2, 1.5, 0.0, 2.4)], Mat::Wood);
                    w.waypoints.extend([v3(x - 1.0, y, r[2] + 3.6), v3(x + 1.2, y, r[2] + 3.6)]);
                }
            }
        }

        // ---- Anfiteatro al oeste: gradas en U frente a la tarima
        w.tiers(-50.0, [-9.0, 9.0], 6, 1.0, -1.0, Mat::Stone);
        w.add(v3(-56.5, 0.0, -9.0), v3(-56.0, 3.1, 9.0), Mat::Stone);
        w.waypoints.extend([-6.0f32, 0.0, 6.0].map(|z| v3(-55.4, 2.16, z)));
        for s in [-1.0f32, 1.0] {
            for k in 0..3 {
                let (h, z) = (0.36 * (k + 1) as f32, 9.0 + k as f32);
                w.add(v3(-50.0, 0.0, s * z), v3(-44.0, h, s * (z + 1.0)), Mat::Stone);
            }
        }
        w.add(v3(-43.5, 0.0, -3.5), v3(-39.0, 0.36, 3.5), Mat::Ashlar);
        for z in [-3.2f32, 2.8] {
            w.add(v3(-39.5, 0.36, z), v3(-39.1, 3.2, z + 0.4), Mat::Wood);
        }
        w.painted(v3(-39.6, 2.7, -3.4), v3(-39.0, 3.3, 3.4), RED, Mat::Wood);
        w.house([-54.0, -44.0, 14.5, 21.5], 1, Open, &[E, S]);
        w.sign(v3(-44.0, 3.0, 19.7), V3::X, 2, 2.6);

        // ---- Parque infantil al este, bajo su cubierta
        for x in [41.0f32, 48.5, 56.0] {
            for z in [-7.0f32, 7.0] {
                w.add(v3(x - 0.12, 0.0, z - 0.12), v3(x + 0.12, 4.6, z + 0.12), Mat::Metal);
            }
        }
        for (k, col) in [[0.93, 0.92, 0.88], [0.55, 0.74, 0.42], [0.93, 0.92, 0.88], [0.55, 0.74, 0.42], [0.93, 0.92, 0.88]].into_iter().enumerate() {
            // Cubierta abombada
            let (z, y) = (-7.75 + 3.1 * k as f32, 4.6 + [0.0, 0.35, 0.5, 0.35, 0.0][k]);
            w.painted(v3(40.4, y, z), v3(56.6, y + 0.14, z + 3.1), col, Mat::Metal);
        }
        // Torre con escalera y tobogán
        w.painted(v3(50.0, 1.32, -4.4), v3(52.6, 1.44, -1.8), YELLOW, Mat::Wood);
        w.tiers(48.4, [-4.0, -2.2], 4, 0.4, 1.0, Mat::Wood);
        for (x, z) in [(50.1f32, -4.3f32), (52.5, -4.3), (50.1, -1.9), (52.5, -1.9)] {
            w.painted(v3(x - 0.08, 0.0, z - 0.08), v3(x + 0.08, 3.0, z + 0.08), BLUE, Mat::Wood);
        }
        w.painted(v3(49.9, 3.0, -4.5), v3(52.7, 3.14, -1.7), RED, Mat::Wood);
        w.painted(v3(50.1, 1.44, -4.4), v3(52.5, 2.3, -4.3), BLUE, Mat::Wood);
        w.painted(v3(50.1, 1.44, -1.9), v3(52.5, 2.3, -1.8), BLUE, Mat::Wood);
        w.waypoints.push(v3(51.3, 1.44, -3.1));
        for k in 0..8 {
            let (x, y) = (52.6 + k as f32 * 0.36, 1.4 - k as f32 * 0.17);
            w.painted(v3(x, y - 0.17, -3.6), v3(x + 0.36, y, -2.6), RED, Mat::Metal);
        }
        // Columpios
        for x in [44.0f32, 49.6] {
            w.painted(v3(x - 0.07, 0.0, 4.4), v3(x + 0.07, 2.5, 4.54), BLUE, Mat::Metal);
        }
        w.painted(v3(43.9, 2.42, 4.4), v3(49.7, 2.54, 4.54), BLUE, Mat::Metal);
        for x in [45.4f32, 48.0] {
            for dx in [-0.25f32, 0.25] {
                w.props.push(Prop::Cloth { b: Aabb::new(v3(x + dx - 0.015, 0.55, 4.45), v3(x + dx + 0.015, 2.45, 4.48)), col: [0.3, 0.3, 0.32] });
            }
            w.props.push(Prop::Cloth { b: Aabb::new(v3(x - 0.28, 0.5, 4.32), v3(x + 0.28, 0.56, 4.62)), col: RED });
        }
        // Rampas de patinar y, enfrente, la caseta de cemento
        w.tiers(46.0, [13.5, 19.5], 4, 0.6, -1.0, Mat::Ashlar);
        w.tiers(52.0, [13.5, 19.5], 4, 0.6, 1.0, Mat::Ashlar);
        w.add(v3(47.6, 0.0, 16.0), v3(50.4, 0.5, 17.0), Mat::Ashlar);
        w.house([44.0, 54.0, -21.5, -14.5], 1, Open, &[W, N]);

        // ---- Lo que se repite, girado, en las dos mitades
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        w.hedge(true, -62.5, 62.5, -52.5, &[(-50.0, 5.0), (-26.0, 4.0), (0.0, 6.0), (26.0, 4.0), (48.0, 5.0)]);
        w.hedge(true, -62.5, 62.5, 52.5, &[(-48.0, 5.0), (-26.0, 4.0), (0.0, 6.0), (26.0, 4.0), (50.0, 5.0)]);
        for s in [1.0f32, -1.0] {
            // Tapias que cortan la vista de acera a acera
            for (x, z) in [(-40.8, -38.0), (-11.0, -43.0), (15.2, -38.5), (36.4, -43.0)] {
                w.wall(true, x * s - 2.0, x * s + 2.0, z * s, 0.35, 0.0, 1.9, vec![], Mat::Plaster);
            }
            // Rosales entre el paseo y la avenida
            for (a, b) in [(-34.0, -26.0), (-22.0, -16.5), (-9.5, -2.0), (2.0, 9.5), (16.5, 24.0), (28.0, 34.0)] {
                let (a, b) = (v3(a * s, 0.0, -21.0 * s - 0.35), v3(b * s, 1.05, -21.0 * s + 0.35));
                w.add_hidden(a, b, Mat::Hedge);
                w.props.push(Prop::Vines(Aabb::new(a, b)));
            }
            w.bus(v3(-21.0 * s, 0.0, -29.5 * s));
            w.sandbags(v3(20.0 * s - 1.5, 0.0, -18.6 * s - 0.4), v3(20.0 * s + 1.5, 1.05, -18.6 * s + 0.4));
            w.turrets.push(Turret { pos: v3(20.0 * s, 1.17, -18.6 * s), stand: v3(20.0 * s, 0.0, -18.6 * s - s * 1.15), yaw: s * FRAC_PI_2, side: if s > 0.0 { 0 } else { 1 } });
            for (x, z, along) in [(-29.0, -8.0, false), (30.0, -10.0, true), (3.0, -26.0, true), (30.0, -28.5, false), (-47.0, -28.0, true), (47.0, -27.0, true), (-6.0, -49.5, true), (13.0, -49.5, true), (-38.5, -49.0, true), (38.0, -48.5, true), (-33.5, 5.0, false), (56.0, -24.0, false)] {
                let (hx, hz) = if along { (1.5, 0.4) } else { (0.4, 1.5) };
                w.sandbags(v3(x * s - hx, 0.0, z * s - hz), v3(x * s + hx, 1.05, z * s + hz));
            }
            // Dentro del agua, para no cruzar a pecho descubierto
            for (x, z) in [(-13.0, -7.5), (12.0, -5.5)] {
                w.sandbags(v3(x * s - 1.4, BED, z * s - 0.4), v3(x * s + 1.4, 0.45, z * s + 0.4));
            }
            for (x, z, l) in [(-13.0, -33.0, 0.0), (-12.1, -33.0, 0.0), (-12.6, -33.0, 1.0), (39.0, -31.5, 0.0), (-52.0, -31.0, 0.0), (11.0, -29.0, 0.0), (-58.0, -20.0, 0.0), (58.5, -11.0, 0.0), (10.0, -52.0, 0.0), (-20.0, -50.0, 0.0), (24.0, -49.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z, along) in [(-24.0, -17.5, true), (4.0, -18.8, true), (31.0, 3.0, false), (-31.5, -14.0, false)] {
                w.bench(v3(x * s, 0.0, z * s), along);
            }
            for (x, z) in [(-16.0, -18.0), (8.0, -20.2), (28.5, -17.0), (-36.0, -33.6), (36.0, -33.6), (-32.0, 9.0)] {
                w.add_hidden(v3(x * s - 0.09, 0.0, z * s - 0.09), v3(x * s + 0.09, 3.6, z * s + 0.09), Mat::Metal);
                w.props.push(Prop::Lamp(v3(x * s, 0.0, z * s)));
            }
            // Abedules en la mediana y tilos en el césped
            for (x, z) in [(-56.0, -26.5), (-32.0, -26.0), (-8.0, -26.5), (8.0, -26.5), (24.0, -26.0), (40.0, -26.5), (-37.0, -17.0), (36.0, -16.0), (-36.0, 12.0), (-59.5, -13.0), (59.0, -9.5), (-28.0, -56.5), (14.0, -57.5), (52.0, -56.5), (-55.0, -57.0), (32.0, -18.8)] {
                w.tree(x * s, z * s);
            }
        }
        w.tank(v3(38.5, 0.0, 27.0));
        w.sign(v3(-7.0, 3.3, -34.5), V3::Z, 0, 2.1);
        w.sign(v3(5.4, 3.0, -34.5), V3::Z, 1, 3.0);
        w.sign(v3(-25.5, 3.0, 34.5), -V3::Z, 3, 3.2);
        w.sign(v3(0.0, 3.3, 34.5), -V3::Z, 0, 2.1);
        w.sign(v3(-44.0, 1.7, 16.1), V3::X, 5, 0.7);

        w.fires = vec![(v3(38.5, 1.8, 28.0), 0.55), (v3(-21.0, 2.7, -29.5), 0.6), (v3(100.0, 4.0, 110.0), 2.6), (v3(-130.0, 4.0, 20.0), 2.2)];
        for x in [-58.0f32, -46.0, -38.0, -31.0, -20.0, -5.0, 5.0, 18.0, 29.0, 36.0, 46.0, 58.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.8));
            w.axis_spawns.push(v3(-x, 0.0, 60.8));
        }
        w.finish();
        w
    }
}
