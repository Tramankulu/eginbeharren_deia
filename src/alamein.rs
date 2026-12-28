//! El Alamein, octubre de 1942: un apeadero blanco en medio del desierto, con dos
//! líneas de trincheras, fortines, campamentos y dunas. Es el mapa más abierto:
//! se avanza de duna en duna o por las zanjas, y mandan los fusiles.
//! El sitio es real; el plano es nuestro y no sigue el de ningún otro juego.

use crate::brecourt::{Rect, TRENCH};
use crate::math::*;
use crate::tunez::{opposite, turn, Dar};
use crate::world::*;

const SAND: [f32; 3] = [0.74, 0.64, 0.46];
const CANVAS: [f32; 3] = [0.66, 0.62, 0.46];

/// Trinchera del sur; la del norte es la misma girada.
const CUTS: [Rect; 17] = [
    [-50.0, -34.0, -24.0, -21.0],
    [-37.0, -34.0, -21.0, -15.0],
    [-34.0, -18.0, -18.0, -15.0],
    [-21.0, -18.0, -24.0, -18.0],
    [-18.0, -2.0, -24.0, -21.0],
    [-5.0, -2.0, -21.0, -15.0],
    [-2.0, 14.0, -18.0, -15.0],
    [11.0, 14.0, -24.0, -18.0],
    [14.0, 30.0, -24.0, -21.0],
    [27.0, 30.0, -21.0, -15.0],
    [30.0, 46.0, -18.0, -15.0],
    // Ramales hacia la retaguardia
    [-46.0, -43.0, -36.0, -24.0],
    [-12.0, -9.0, -36.0, -24.0],
    [20.0, 23.0, -36.0, -24.0],
    // Salidas al frente
    [-28.0, -25.0, -15.0, -12.0],
    [4.0, 7.0, -15.0, -12.0],
    [36.0, 39.0, -15.0, -12.0],
];
const EXITS: [(usize, Side, f32); 8] = [(11, Side::S, -44.5), (12, Side::S, -10.5), (13, Side::S, 21.5), (14, Side::N, -26.5), (15, Side::N, 5.5), (16, Side::N, 37.5), (0, Side::W, -22.5), (10, Side::E, -16.5)];

impl World {
    /// Fortín de hormigón: tres troneras y la entrada por detrás.
    fn pillbox(&mut self, x: f32, z: f32, s: f32) {
        let (hx, hz, t, h) = (2.7, 2.2, 0.55, 2.35);
        let (front, back) = (z + (hz - t / 2.0) * s, z - (hz - t / 2.0) * s);
        self.wall(true, x - hx, x + hx, front, t, 0.0, h, vec![(hx, 3.4, 1.05, 1.6)], Mat::Ashlar);
        self.wall(true, x - hx, x + hx, back, t, 0.0, h, vec![(hx, 1.3, 0.0, 2.1)], Mat::Ashlar);
        for e in [-1.0f32, 1.0] {
            self.wall(false, z - hz + t, z + hz - t, x + (hx - t / 2.0) * e, t, 0.0, h, vec![(hz - t, 1.6, 1.05, 1.6)], Mat::Ashlar);
        }
        self.add(v3(x - hx - 0.2, h, z - hz - 0.2), v3(x + hx + 0.2, h + 0.4, z + hz + 0.2), Mat::Ashlar);
        self.waypoints.extend([v3(x, 0.0, z), v3(x, 0.0, back - 1.3 * s), v3(x, 0.0, back)]);
    }

    /// Tienda de campaña abierta por las dos puntas. La lona tapa y se dibuja con las mismas cajas.
    fn tent(&mut self, x: f32, z: f32) {
        for s in [-1.0f32, 1.0] {
            for k in 0..5 {
                let (a, b) = (1.75 - 0.35 * k as f32, 1.75 - 0.35 * (k + 1) as f32);
                let (p, q) = (v3(x + a * s, 0.46 * k as f32, z - 2.4), v3(x + b * s, 0.46 * (k + 1) as f32 + 0.12, z + 2.4));
                self.add_hidden(p, q, Mat::Wood);
            }
        }
        self.props.push(Prop::Tent { c: v3(x, 0.0, z), hw: 1.85, h: 2.45, l: 2.5, col: CANVAS });
    }

    /// Duna, con puntos de paso a media ladera: la cima no se ve desde el pie.
    fn dune(&mut self, c: V3, r: f32, h: f32) {
        self.mound(c, r, h);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let p = c + v3(a.cos(), 0.0, a.sin()) * (r * 0.62);
            let y = self.blocks.iter().filter(|b| p.x > b.b.min.x - 0.35 && p.x < b.b.max.x + 0.35 && p.z > b.b.min.z - 0.35 && p.z < b.b.max.z + 0.35).fold(0.0, |y: f32, b| y.max(b.b.max.y));
            self.waypoints.extend([p + V3::UP * (y + 0.01), c + v3(a.cos(), 0.0, a.sin()) * (r + 0.9)]);
        }
    }

    pub fn alamein() -> World {
        use Side::*;
        let mut w = World::blank(ALAMEIN, [v3(-22.0, 0.0, 6.0), v3(22.0, 0.0, -6.0)]);
        let mut cuts: Vec<(Rect, f32)> = CUTS.iter().map(|&r| (r, TRENCH)).collect();
        cuts.extend(CUTS.iter().map(|&r| (turn(r), TRENCH)));
        let mut exits = EXITS.to_vec();
        exits.extend(EXITS.iter().map(|&(i, side, q)| (i + CUTS.len(), opposite(side), -q)));
        w.trenches(&cuts, &exits);

        // ---- El apeadero, con la vía única
        w.props.push(Prop::Rails { x0: -76.0, x1: 76.0, z: 0.0 });
        w.dar(Dar { r: [-7.5, 6.0, 4.0, 10.6], floors: 1, doors: &[S, N], stair: Some(E), gaps: &[] });
        w.dar(Dar { r: [-7.0, 1.0, -10.8, -4.6], floors: 1, doors: &[N, S], stair: None, gaps: &[] });
        // Andenes
        w.add(v3(-12.0, 0.0, 1.9), v3(5.6, 0.33, 3.9), Mat::Ashlar);
        w.add(v3(-12.0, 0.0, -3.9), v3(12.0, 0.33, -1.9), Mat::Ashlar);
        for (a, b) in [(v3(-6.0, 2.0, 3.94), v3(4.6, 2.5, 4.0)), (v3(-6.0, 2.7, -4.6), v3(0.0, 3.1, -4.54))] {
            w.cloth(a, b, [0.24, 0.40, 0.56]);
        }
        for (x, kind) in [(-27.0f32, Car::Closed), (-39.0, Car::Flat), (18.5, Car::Open), (30.5, Car::Tank), (48.0, Car::Closed), (-55.0, Car::Tank)] {
            w.wagon(x, 0.0, kind);
        }
        for s in [-1.0f32, 1.0] {
            w.add(v3(17.8, 0.0, 1.4 * s), v3(19.2, 0.66, 1.9 * s), Mat::Wood);
            w.add(v3(17.8, 0.0, 1.9 * s), v3(19.2, 0.33, 2.3 * s), Mat::Wood);
            w.waypoints.push(v3(18.5, 0.0, 3.2 * s));
        }
        w.waypoints.push(v3(18.5, 1.0, 0.0));
        let c = v3(13.6, 0.0, 6.8);
        w.add_hidden(c - v3(1.5, 0.0, 1.5), c + v3(1.5, 7.0, 1.5), Mat::Stone);
        w.add_hidden(c + v3(-2.2, 7.0, -2.2), c + v3(2.2, 10.4, 2.2), Mat::Wood);
        w.props.push(Prop::WaterTower(c));
        // Postes del telégrafo a lo largo de la vía
        for k in -6..=6 {
            let p = v3(k as f32 * 10.0 + 3.0, 0.0, -13.4 + 26.8 * (k % 2 == 0) as u8 as f32);
            if w.floor_at(p) == 0.0 {
                w.add_hidden(p - v3(0.12, 0.0, 0.12), p + v3(0.12, 6.0, 0.12), Mat::Wood);
                w.rod(p, p + V3::UP * 6.2, 0.1, [0.48, 0.38, 0.30]);
                w.rod(p + v3(-0.9, 5.6, 0.0), p + v3(0.9, 5.6, 0.0), 0.05, [0.48, 0.38, 0.30]);
            }
        }

        for s in [1.0f32, -1.0] {
            let p = |x: f32, z: f32| v3(x * s, 0.0, z * s);
            // Dunas: se suben y tapan
            for (x, z, r, h) in [(-54.0, -10.0, 6.0, 1.8), (-41.0, -7.6, 4.6, 1.5), (45.0, -7.6, 5.0, 1.5), (55.0, -24.0, 6.0, 1.8), (-29.0, -31.0, 6.4, 2.1), (4.0, -31.5, 5.8, 1.8), (34.0, -32.0, 6.4, 2.1), (-55.0, -40.0, 5.6, 1.8), (52.0, -44.0, 6.0, 1.8), (-17.0, -9.0, 3.6, 1.2)] {
                w.dune(p(x, z), r, h);
            }
            w.pillbox(-39.0 * s, -28.6 * s, s);
            w.pillbox(43.5 * s, -22.6 * s, s);
            w.pillbox(16.0 * s, -30.6 * s, s);
            for (x, z) in [(-44.0, -48.0), (-38.6, -48.0), (-7.0, -47.0), (-1.6, -47.0), (24.0, -48.0), (29.4, -48.0)] {
                w.tent(x * s, z * s);
            }
            w.nest(-24.0 * s, -13.6 * s, (s < 0.0) as u8);
            w.nest(9.6 * s, -13.6 * s, (s < 0.0) as u8);
            w.nest(-10.0 * s, -19.4 * s, (s < 0.0) as u8);
            for (x, z, along) in [(-45.0, -19.4, true), (21.0, -19.2, true), (42.0, -13.4, true), (-31.0, -13.4, true), (-33.0, -41.0, true), (10.0, -41.0, true), (40.0, -41.0, true), (-18.0, -44.0, false), (47.0, -34.0, false), (-60.0, -24.0, true), (59.0, -14.0, true), (-52.0, -55.0, true), (14.0, -55.0, true)] {
                w.bags(x * s, z * s, along);
            }
            for (x, z, l) in [(-41.4, -44.4, 0.0), (-41.4, -45.3, 0.0), (-41.4, -44.8, 1.0), (-4.3, -43.0, 0.0), (26.7, -44.0, 0.0), (27.6, -44.0, 0.0), (-22.0, -52.0, 0.0), (12.0, -49.0, 0.0), (47.5, -52.0, 0.0), (-10.0, -40.0, 0.0), (20.0, -40.4, 0.0), (-13.4, -2.9, 0.0), (9.0, -6.6, 0.0), (9.9, -6.6, 0.0), (37.0, -4.0, 0.0), (-59.0, -31.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-36.0, -44.6), (-35.2, -44.2), (0.0, -42.8), (31.8, -44.0), (-49.0, -46.0), (6.4, -8.4), (-24.0, -4.0), (48.0, -30.0), (47.2, -30.4), (13.0, -4.6)] {
                w.barrel(x * s, z * s);
            }
            // Alambradas: estacas y tres hilos; frenan, no tapan
            for (x0, x1, z) in [(-46.0f32, -39.6f32, -12.4f32), (12.8, 25.0, -11.6), (40.6, 52.0, -11.8)] {
                w.add_hidden(p(x0, z) - v3(0.0, 0.0, 0.05), p(x1, z) + v3(0.0, 0.5, 0.05), Mat::Metal);
                let n = ((x1 - x0) / 1.6) as i32;
                for k in 0..=n {
                    let q = p(lerp(x0, x1, k as f32 / n as f32), z);
                    w.rod(q, q + V3::UP * 1.05, 0.03, [0.36, 0.30, 0.26]);
                    if k < n {
                        let r = p(lerp(x0, x1, (k + 1) as f32 / n as f32), z);
                        for y in [0.3f32, 0.62, 0.94] {
                            w.rod(q + V3::UP * y, r + V3::UP * (y + if k % 2 == 0 { 0.08 } else { -0.08 }), 0.012, [0.36, 0.30, 0.26]);
                        }
                    }
                }
            }
            for (x, z) in [(-52.0, -31.0), (58.0, -33.0), (-16.0, -56.0), (37.0, -57.0), (-58.0, -52.0), (17.6, -44.0)] {
                w.palm(x * s, z * s);
            }
            // Mantas y aperos junto a las tiendas
            for (x, z) in [(-41.0, -51.6), (-4.4, -50.6), (26.6, -51.6)] {
                w.cloth(p(x, z) - v3(0.9, 0.0, 0.45), p(x, z) + v3(0.9, 0.09, 0.45), SAND);
            }
        }
        w.tank(v3(-33.5, 0.0, 6.4));
        w.tank(v3(33.5, 0.0, -6.4));
        w.tank(v3(18.0, 0.0, 41.5));
        w.tank(v3(-45.0, 0.0, 40.0));
        w.tank(v3(-23.0, 0.0, -43.0));
        w.fires = vec![(v3(33.5, 1.8, -5.4), 0.6), (v3(-45.0, 1.8, 41.0), 0.55), (v3(-100.0, 2.0, 60.0), 1.6), (v3(120.0, 2.0, 30.0), 1.8), (v3(60.0, 2.0, -130.0), 1.6)];
        w.spawns([-57.0, -47.0, -34.0, -27.0, -17.5, -10.0, 3.0, 9.0, 19.0, 34.0, 44.0, 57.0]);
        w.finish();
        w
    }
}
