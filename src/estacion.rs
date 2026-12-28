//! La estación de Stalingrado en invierno: cuatro vías con vagones que hacen de
//! muro, dos andenes, una pasarela a cada lado y un paso subterráneo. Al sur, el
//! vestíbulo en ruinas; al norte, el taller de locomotoras.
//! El plano es nuestro: no sigue el de ningún otro juego.

use crate::math::*;
use crate::tunez::{opposite, turn, DEN_Y};
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Suelo de los andenes y de los vagones
const PLATFORM: f32 = 0.9;
const FLOOR: f32 = 1.0;
/// Medio ancho de un vagón
pub const HALF: f32 = 1.4;
pub const TRACKS: [f32; 4] = [-12.0, -2.2, 2.2, 12.0];
/// Vestíbulo y taller (el segundo es el primero girado)
pub const HALL: [f32; 4] = [-22.0, 22.0, -42.0, -27.0];

impl World {
    pub(crate) fn wagon(&mut self, x: f32, z: f32, kind: Car) {
        let (l, h) = (kind.len() * 0.5, HALF);
        let mut hide = |x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, mat: Mat| self.add_hidden(v3(x + x0, y0, z + z0), v3(x + x1, y1, z + z1), mat);
        match kind {
            Car::Closed => hide(-l, l, 0.0, 3.55, -h, h, Mat::Wood),
            Car::Open => {
                hide(-l, l, 0.0, FLOOR, -h, h, Mat::Wood);
                hide(-l, l, 3.3, 3.55, -h, h, Mat::Wood);
                for s in [-1.0f32, 1.0] {
                    hide((l - 0.06) * s - 0.06, (l - 0.06) * s + 0.06, FLOOR, 3.3, -h, h, Mat::Wood);
                    for t in [-1.0f32, 1.0] {
                        let (a, b) = (1.2 * t, l * t);
                        hide(a.min(b), a.max(b), FLOOR, 3.3, (h - 0.06) * s - 0.06, (h - 0.06) * s + 0.06, Mat::Wood);
                    }
                }
            }
            Car::Flat => hide(-l, l, 0.0, FLOOR, -h, h, Mat::Wood),
            Car::Tank => {
                hide(-l, l, 0.0, FLOOR, -h, h, Mat::Metal);
                hide(-l + 0.5, l - 0.5, FLOOR, 3.3, -1.05, 1.05, Mat::Metal);
            }
            Car::Engine(d) => {
                hide(-l, l, 0.0, 1.35, -h, h, Mat::Metal);
                hide((-l * d).min((l - 3.4) * d), (-l * d).max((l - 3.4) * d), 1.35, 3.1, -1.0, 1.0, Mat::Metal);
                hide(((l - 3.4) * d).min(l * d), ((l - 3.4) * d).max(l * d), 1.35, 3.9, -h, h, Mat::Metal);
            }
        }
        self.props.push(Prop::Car { c: v3(x, 0.0, z), kind });
    }

    /// Escalones de `from` hacia `dir` en Z hasta la altura `h`.
    fn climb(&mut self, x: (f32, f32), from: f32, dir: f32, h: f32, thick: f32, mat: Mat) -> f32 {
        let n = (h / 0.33).ceil() as usize;
        let run = 0.36;
        for k in 0..n {
            let (z, top) = (from + dir * k as f32 * run, h * (k + 1) as f32 / n as f32);
            self.add(v3(x.0, (top - thick).max(0.0), z), v3(x.1, top, z + dir * run), mat);
        }
        let mid = (x.0 + x.1) * 0.5;
        let end = from + dir * n as f32 * run;
        self.waypoints.extend([v3(mid, 0.0, from - dir * 0.8), v3(mid, h, end + dir * 0.7)]);
        end
    }

    /// Nave de ladrillo o de sillares sin tejado: arcos, brechas y cerchas.
    fn hall(&mut self, s: f32) {
        let [x0, x1, z0, z1] = HALL;
        let mat = if s > 0.0 { Mat::Ashlar } else { Mat::Stone };
        let (t, h) = (0.6, if s > 0.0 { 7.4 } else { 6.6 });
        let first = self.blocks.len();
        let rot = |x: f32, z: f32| v3(x * s, 0.0, z * s);
        // Fachadas largas: puerta en medio, ventanales y una brecha
        for (z, breach) in [(z0 + t * 0.5, 33.5f32), (z1 - t * 0.5, 9.5)] {
            // Tramos de distinta altura, como quedaron tras los bombardeos
            for (a, b, k) in [(x0, -12.0, 1.0f32), (-12.0, -4.0, 0.62), (-4.0, 4.0, 1.0), (4.0, 13.0, 0.8), (13.0, x1, 0.5)] {
                let ops: Vec<_> = [(22.0f32, 4.0f32, 0.0f32, 3.6f32), (breach, 2.6, 0.0, 9.0), (4.0, 1.7, 1.1, 4.6), (14.5, 1.7, 1.1, 4.6), (29.5, 1.7, 1.1, 4.6), (40.0, 1.7, 1.1, 4.6)]
                    .into_iter()
                    .filter(|o| x0 + o.0 > a && x0 + o.0 < b)
                    .map(|o| (o.0, o.1, o.2, o.3))
                    .collect();
                let (p0, p1) = if s > 0.0 { (a, b) } else { (-b, -a) };
                let ops = ops.into_iter().map(|o| (if s > 0.0 { x0 + o.0 - p0 } else { -(x0 + o.0) - p0 }, o.1, o.2, o.3)).collect();
                self.wall(true, p0, p1, z * s, t, 0.0, h * k, ops, mat);
            }
            for q in [0.0, x0 + breach] {
                self.waypoints.extend([rot(q, z - 1.2), rot(q, z + 1.2)]);
            }
        }
        for (x, k) in [(x0 + t * 0.5, 0.85f32), (x1 - t * 0.5, 0.6)] {
            let (a, b) = if s > 0.0 { (z0 + t, z1 - t) } else { (-z1 + t, -z0 - t) };
            self.wall(false, a, b, x * s, t, 0.0, h * k, vec![((b - a) * 0.5, 2.0, 0.0, 2.8), (2.4, 1.4, 1.1, 3.4), (b - a - 2.4, 1.4, 1.1, 3.4)], mat);
            let zc = (z0 + z1) * 0.5;
            self.waypoints.extend([rot(x - 1.3, zc), rot(x + 1.3, zc)]);
        }
        for b in &mut self.blocks[first..] {
            b.ruin = b.b.max.y > 3.0 && b.b.min.y < 3.7;
        }
        // Pilares, algunos partidos, y cerchas de hierro sobre los enteros
        for (k, x) in [-13.0f32, -7.5, 7.5, 13.0, 18.0].into_iter().enumerate() {
            for z in [-38.0f32, -31.0] {
                let top = if (k + (z > -34.0) as usize) % 3 == 0 { 2.3 } else { 5.6 };
                let p = rot(x, z);
                self.add(p - v3(0.4, 0.0, 0.4), p + v3(0.4, top, 0.4), mat);
                self.blocks.last_mut().unwrap().ruin = top < 3.0;
            }
        }
        for x in [-15.5f32, -7.5, 10.0, 18.0] {
            let p = rot(x, (z0 + z1) * 0.5);
            let l = (z1 - z0) * 0.5;
            for (y, w) in [(5.6f32, 0.14f32), (6.3, 0.1)] {
                self.add(p + v3(-w, y, -l), p + v3(w, y + 0.2, l), Mat::Metal);
            }
            for k in -3..=3 {
                self.add(p + v3(-0.06, 5.8, k as f32 * 2.2 - 0.06), p + v3(0.06, 6.3, k as f32 * 2.2 + 0.06), Mat::Metal);
            }
        }
        // Galería con escalera en un extremo
        let g = 3.3;
        let (gx0, gx1) = (x0 + t, x0 + 7.4);
        let mut slab = |a: (f32, f32, f32), b: (f32, f32, f32), m: Mat| self.add(v3(a.0 * s, a.1, a.2 * s), v3(b.0 * s, b.1, b.2 * s), m);
        slab((gx0, g - 0.22, z0 + t), (gx1, g, z1 - t - 5.0), Mat::Wood);
        slab((gx1 - 0.08, g, z0 + t), (gx1, g + 0.95, z1 - t - 5.0), Mat::Wood);
        slab((gx0 + 1.5, g, z1 - t - 5.08), (gx1, g + 0.95, z1 - t - 5.0), Mat::Wood);
        for z in [z0 + 1.2, z0 + 8.4] {
            slab((gx1 - 0.4, 0.0, z), (gx1 - 0.1, g - 0.22, z + 0.3), Mat::Wood);
        }
        let sx = if s > 0.0 { (gx0, gx0 + 1.4) } else { (-gx0 - 1.4, -gx0) };
        self.climb(sx, (z1 - t - 1.4) * s, -s, g, 9.0, Mat::Wood);
        self.waypoints.extend([rot(gx0 + 3.6, z0 + 5.0) + V3::UP * g, rot(gx0 + 3.6, z0 + 2.0) + V3::UP * g]);
        for (x, z, r, hh) in [(-1.5f32, -36.5f32, 1.7f32, 0.8f32), (11.5, -34.5, 2.0, 1.0), (16.0, -29.0, 1.5, 0.7), (-9.5, -29.6, 1.3, 0.6)] {
            self.rubble(rot(x, z), r, hh);
        }
    }

    /// Pasarela de hierro por encima de las vías.
    fn overpass(&mut self, x: f32) {
        let (h, w, l) = (4.6, 1.2, 16.6);
        self.add(v3(x - w, h - 0.16, -l), v3(x + w, h, l), Mat::Wood);
        for s in [-1.0f32, 1.0] {
            self.add(v3(x + s * w - 0.05, h - 0.4, -l), v3(x + s * w + 0.05, h, l), Mat::Metal);
            for y in [0.5f32, 0.95] {
                self.add(v3(x + s * w - 0.03, h + y, -l), v3(x + s * w + 0.03, h + y + 0.07, l), Mat::Metal);
            }
            for k in -4..=4 {
                self.add(v3(x + s * w - 0.05, h, k as f32 * 4.1 - 0.05), v3(x + s * w + 0.05, h + 1.02, k as f32 * 4.1 + 0.05), Mat::Metal);
            }
            for z in [-16.2f32, -7.1, 7.1, 16.2] {
                self.add(v3(x + s * w - 0.12, 0.0, z - 0.12), v3(x + s * w + 0.12, h - 0.4, z + 0.12), Mat::Metal);
            }
            let n = (h / 0.33f32).ceil();
            self.climb((x - w, x + w), s * (l + n * 0.36), -s, h, 0.12, Mat::Wood);
        }
        for z in [-8.0f32, 0.0, 8.0] {
            self.waypoints.push(v3(x, h, z));
        }
    }

    /// Los Aliados salen por el sur, detrás del vestíbulo; el Eje, por el norte.
    pub fn station() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World {
            turrets: Vec::new(),
            gaps: Vec::new(),
            planks: Vec::new(),
            foliage: Vec::new(),
            crops: Vec::new(),
            blocks: Vec::new(),
            props: Vec::new(),
            fires: Vec::new(),
            pits: Vec::new(),
            half: 64.0,
            allied_spawns: Vec::new(),
            axis_spawns: Vec::new(),
            flag_bases: [v3(0.0, 0.0, -57.0), v3(0.0, 0.0, 57.0)],
            bomb_sites: [v3(-38.0, 0.0, 19.0), v3(38.0, 0.0, -19.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: STATION,
            scene: None,
        };

        // ---- Paso subterráneo de lado a lado de las vías
        w.dig(&[([-2.0, 2.0, -18.0, 18.0], true), ([-2.0, 2.0, -24.0, -18.0], false), ([-2.0, 2.0, 18.0, 24.0], false)], Mat::Stone);
        for s in [-1.0f32, 1.0] {
            w.dig_steps(-1.5, 1.5, s * 18.9, s, 0.46);
            for x in [-1.75f32, 1.75] {
                w.wall(false, s * 21.0 - 3.0, s * 21.0 + 3.0, x, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            }
            w.wall(true, -2.0, 2.0, s * 18.25, 0.5, 0.0, 0.8, vec![], Mat::Stone);
        }
        for z in [-16.0f32, -10.0, -4.0, 0.0, 4.0, 10.0, 16.0] {
            w.waypoints.push(v3(0.0, DEN_Y, z));
        }
        w.add(v3(0.5, DEN_Y, -7.0), v3(1.5, DEN_Y + 0.9, -6.0), Mat::Wood);
        w.add(v3(-1.5, DEN_Y, 6.0), v3(-0.5, DEN_Y + 0.9, 7.0), Mat::Wood);

        // ---- Vías y vagones; la mitad norte es la sur girada
        for z in TRACKS {
            w.props.push(Prop::Rails { x0: -76.0, x1: 76.0, z });
        }
        for s in [1.0f32, -1.0] {
            for (x, z, kind) in [
                (-57.0, -12.0, Car::Tank),
                (-45.0, -12.0, Car::Closed),
                (-14.5, -12.0, Car::Flat),
                (10.0, -12.0, Car::Closed),
                (39.5, -12.0, Car::Open),
                (52.5, -12.0, Car::Closed),
                (-58.0, -2.2, Car::Closed),
                (-46.0, -2.2, Car::Flat),
                (-34.0, -2.2, Car::Open),
                (-13.0, -2.2, Car::Engine(-s)),
                (0.0, -2.2, Car::Open),
                (13.0, -2.2, Car::Closed),
                (34.0, -2.2, Car::Open),
                (46.5, -2.2, Car::Tank),
            ] {
                w.wagon(x * s, z * s, kind);
            }
            // Andén, con escalones en las cabeceras y por los dos bordes
            w.add(v3(-41.0, 0.0, -9.9 * s), v3(41.0, PLATFORM, -4.3 * s), Mat::Ashlar);
            for x in [-41.0f32, 41.0] {
                let d = x.signum();
                for k in 0..2 {
                    w.add(v3(x + d * k as f32 * 0.4, 0.0, -9.0 * s), v3(x + d * (k + 1) as f32 * 0.4, PLATFORM * (2 - k) as f32 / 3.0, -5.2 * s), Mat::Ashlar);
                }
                w.waypoints.extend([v3(x + d * 1.5, 0.0, -7.1 * s), v3(x - d * 0.9, PLATFORM, -7.1 * s)]);
            }
            for (x, edge, d) in [(-27.0f32, -9.9f32, -1.0f32), (-3.5, -9.9, -1.0), (22.0, -9.9, -1.0), (-24.0, -4.3, 1.0), (23.0, -4.3, 1.0)] {
                for k in 0..2 {
                    let z = edge + d * k as f32 * 0.34;
                    w.add(v3((x - 1.6) * s, 0.0, z * s), v3((x + 1.6) * s, PLATFORM * (2 - k) as f32 / 3.0, (z + d * 0.34) * s), Mat::Wood);
                }
                w.waypoints.extend([v3(x * s, 0.0, (edge + d * 1.3) * s), v3(x * s, PLATFORM, (edge - d * 0.8) * s)]);
            }
            for k in -9..=9 {
                w.waypoints.push(v3(k as f32 * 4.2, PLATFORM, -7.1 * s));
            }
            // Por los vagones abiertos se cruza de andén a andén
            for x in [-34.0f32, 0.0, 34.0] {
                w.add(v3(x - 0.9, 0.86, -4.4 * s), v3(x + 0.9, FLOOR, -3.5 * s), Mat::Wood);
                w.waypoints.extend([v3(x, PLATFORM, -5.1 * s), v3(x, FLOOR, -2.2 * s), v3(x + 3.4, FLOOR, -2.2 * s), v3(x - 3.4, FLOOR, -2.2 * s)]);
            }
            w.add(v3((39.5 - 0.9) * s, 0.86, -10.7 * s), v3((39.5 + 0.9) * s, FLOOR, -9.8 * s), Mat::Wood);
            w.waypoints.extend([v3(39.5 * s, FLOOR, -12.0 * s), v3(39.5 * s, PLATFORM, -9.0 * s)]);
            // Marquesina: postes de hierro y techo de tablas a trozos
            for x in [-18.0f32, -12.0, -6.0, 6.0, 12.0, 18.0] {
                let p = v3(x * s, PLATFORM, -7.1 * s);
                w.add(p - v3(0.1, 0.0, 0.1), p + v3(0.1, 3.0, 0.1), Mat::Metal);
                w.add(p + v3(-0.08, 2.85, -2.0), p + v3(0.08, 3.0, 2.0), Mat::Metal);
            }
            for (a, b) in [(-18.4f32, -11.6f32), (5.6, 18.4)] {
                w.add(v3(a * s, PLATFORM + 3.0, -9.2 * s), v3(b * s, PLATFORM + 3.12, -5.0 * s), Mat::Wood);
            }
            for (x, z) in [(-15.0, -8.2), (-9.0, -6.0), (9.0, -8.2), (15.0, -6.0), (29.0, -8.6), (-31.0, -8.6)] {
                w.add(v3(x * s - 1.1, PLATFORM, z * s - 0.28), v3(x * s + 1.1, PLATFORM + 0.48, z * s + 0.28), Mat::Wood);
            }
            for (x, z) in [(-21.0, -8.0), (3.6, -5.6), (25.5, -7.8), (37.0, -5.6)] {
                w.add(v3(x * s - 0.45, PLATFORM, z * s - 0.45), v3(x * s + 0.45, PLATFORM + 0.9, z * s + 0.45), Mat::Wood);
            }
            w.hall(s);
            w.overpass(-27.0 * s);
        }
        // Traviesa entre los dos vagones del centro
        for x in [-34.0f32, 0.0, 34.0] {
            w.add(v3(x - 0.9, 0.86, -0.9), v3(x + 0.9, FLOOR, 0.9), Mat::Wood);
            w.waypoints.push(v3(x, FLOOR, 0.0));
        }

        // ---- Bloques de pisos en ruinas alrededor
        let blocks: [([f32; 4], u8, Kind, &[Side]); 8] = [
            ([-60.0, -48.0, -53.0, -41.0], 3, Ruin, &[N, E]),
            ([-42.0, -30.0, -54.0, -43.0], 3, Solid, &[N]),
            ([-61.0, -50.0, -34.0, -22.0], 2, Stairs, &[E, N]),
            ([-44.0, -33.0, -36.0, -25.0], 3, Ruin, &[N, S]),
            ([30.0, 42.0, -54.0, -43.0], 2, Open, &[N, W]),
            ([48.0, 60.0, -53.0, -41.0], 3, Solid, &[W]),
            ([32.0, 43.0, -37.0, -26.0], 3, Stairs, &[N, W]),
            ([50.0, 61.0, -34.0, -22.0], 3, Ruin, &[W, N]),
        ];
        for (r, floors, kind, doors) in blocks {
            w.house(r, floors, kind, doors);
            let back: Vec<_> = doors.iter().copied().map(opposite).collect();
            w.house(turn(r), floors, kind, &back);
        }
        for k in 0..13 {
            let a = -66.0 + k as f32 * 10.0;
            let floors = |s: f32| 2 + (hash3(v3(a, s, 5.0)) * 3.0) as u8;
            // Las vías siguen fuera del mapa por los dos costados
            if !(-24.0..14.0).contains(&a) {
                w.house([-77.0, -65.0, a, a + 9.8], floors(1.0), Backdrop, &[E]);
                w.house([65.0, 77.0, a, a + 9.8], floors(2.0), Backdrop, &[W]);
            }
            w.house([a, a + 9.8, -77.0, -65.0], floors(3.0), Backdrop, &[N]);
            w.house([a, a + 9.8, 65.0, 77.0], floors(4.0), Backdrop, &[S]);
        }

        // ---- Depósito de agua, nidos y trastos
        for s in [1.0f32, -1.0] {
            let c = v3(-46.5 * s, 0.0, -18.5 * s);
            w.add_hidden(c - v3(1.5, 0.0, 1.5), c + v3(1.5, 7.0, 1.5), Mat::Stone);
            w.add_hidden(c + v3(-2.2, 7.0, -2.2), c + v3(2.2, 10.4, 2.2), Mat::Wood);
            w.props.push(Prop::WaterTower(c));
            for (x, z) in [(-12.0f32, -19.0f32), (24.5, -24.5)] {
                let side = if s > 0.0 { 0u8 } else { 1 };
                let p = v3(x * s, 0.0, z * s);
                w.sandbags(p + v3(-1.5, 0.0, -0.4), p + v3(1.5, 1.05, 0.4));
                w.turrets.push(Turret { pos: p + V3::UP * 1.17, stand: p - V3::Z * (s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
            }
            for (x, z, along) in [(9.0f32, -20.0f32, true), (-22.0, -21.0, true), (39.0, -22.6, true), (-38.0, -20.0, true), (46.5, -24.0, false), (-46.6, -30.0, false), (8.0, -46.5, true), (-9.0, -46.5, true), (26.0, -36.0, false), (-26.0, -46.0, true), (47.0, -7.0, false), (-47.0, -7.0, false)] {
                let (hx, hz) = if along { (1.5, 0.4) } else { (0.4, 1.5) };
                w.sandbags(v3(x * s - hx, 0.0, z * s - hz), v3(x * s + hx, 1.05, z * s + hz));
            }
            for (x, z, l) in [(16.5, -18.0, 0.0), (17.4, -18.0, 0.0), (16.9, -18.0, 1.0), (-31.0, -17.5, 0.0), (5.5, -30.0, 0.0), (-6.0, -34.0, 0.0), (33.0, -17.0, 0.0), (-24.4, -39.0, 0.0), (45.5, -38.0, 0.0), (-46.0, -39.0, 0.0), (-14.0, -50.0, 0.0), (20.0, -49.0, 0.0), (55.0, -18.0, 0.0), (-14.5, -12.0, FLOOR / 0.9)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-18.0, -24.5), (12.5, -24.8), (46.0, -28.5), (-29.0, -38.0), (28.0, -40.0), (18.6, -36.0)] {
                w.add_hidden(v3(x * s - 0.3, 0.0, z * s - 0.3), v3(x * s + 0.3, 0.9, z * s + 0.3), Mat::Metal);
                w.props.push(Prop::Barrel(v3(x * s, 0.0, z * s)));
            }
            for (x, z, r, h) in [(-31.5, -30.5, 1.7, 0.8), (47.5, -31.0, 1.8, 0.8), (-46.0, -47.0, 1.8, 0.9), (24.6, -30.0, 1.4, 0.6), (-24.5, -33.0, 1.4, 0.6)] {
                w.rubble(v3(x * s, 0.0, z * s), r, h);
            }
            for (x, z) in [(-7.0, -24.8), (7.0, -24.8), (28.5, -48.0), (-45.0, -56.5), (-28.0, -57.5)] {
                w.add_hidden(v3(x * s - 0.09, 0.0, z * s - 0.09), v3(x * s + 0.09, 3.6, z * s + 0.09), Mat::Metal);
                w.props.push(Prop::Lamp(v3(x * s, 0.0, z * s)));
            }
            // Árboles pelados
            for (x, z) in [(-20.0, -53.5), (14.0, -53.0), (45.0, -57.0), (-46.0, -34.5), (24.5, -52.0), (-61.5, -38.0)] {
                w.tree(x * s, z * s);
            }
        }
        w.tank(v3(-9.5, 0.0, -53.0));
        w.tank(v3(31.0, 0.0, 22.5));

        w.fires = vec![(v3(31.0, 1.8, 23.5), 0.55), (v3(-54.0, 4.0, -47.0), 1.0), (v3(55.0, 4.0, 28.0), 0.9), (v3(-110.0, 4.0, 60.0), 2.6), (v3(70.0, 4.0, 130.0), 2.8), (v3(120.0, 4.0, -40.0), 2.4), (v3(-60.0, 4.0, -130.0), 2.4)];
        for x in [-58.0f32, -51.0, -39.0, -33.0, -23.0, -14.0, 5.0, 12.0, 21.0, 33.0, 50.0, 58.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.5));
            w.axis_spawns.push(v3(-x, 0.0, 60.5));
        }
        w.finish();
        w
    }
}
