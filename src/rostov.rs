//! El puerto fluvial de Rostov del Don, en invierno: una dársena helada de lado a
//! lado con un carguero atrapado en medio. Se cruza por dos puentes, por la cubierta
//! del barco o por el hielo; en los muelles, naves de ladrillo, vagones y grúas.
//! El sitio es real; el plano es nuestro y no sigue el de ningún otro juego.

use crate::math::*;
use crate::world::*;

/// Hielo de la dársena y cubierta del carguero
pub const ICE: f32 = -1.35;
pub const DECK: f32 = 1.35;
/// Media anchura de la dársena
pub const DOCK: f32 = 12.0;
/// Vía de cada muelle
pub const TRACK: f32 = 16.2;
const HULL: f32 = 19.0;
const BRIDGES: [(f32, f32); 2] = [(-38.0, -33.0), (33.0, 38.0)];

impl World {
    /// Muros del muelle, con escaleras al hielo, y los dos puentes.
    fn docks(&mut self) {
        let y = ICE;
        self.pits.push(Aabb::new(v3(-64.0, y, -DOCK), v3(64.0, 0.0, DOCK)));
        for s in [-1.0f32, 1.0] {
            // El muro sur mira al norte, y al revés
            let (zq, dir) = (DOCK * s, -s);
            let stairs = [-56.0f32, -24.0, 17.0, 47.0].map(|x| if s < 0.0 { x } else { -x - 1.4 });
            let mut cuts: Vec<(f32, f32)> = BRIDGES.to_vec();
            cuts.extend(stairs.iter().map(|&x| (x, x + 1.4)));
            // Las pasarelas del barco salen del muelle
            cuts.extend([-6.0f32, 9.0].map(|x| if s < 0.0 { (x - 0.8, x + 0.8) } else { (-x - 0.8, -x + 0.8) }));
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut x = -64.0;
            for (c0, c1) in cuts.into_iter().chain([(64.0, 64.0)]) {
                self.add(v3(x, y, zq), v3(c0, 0.35, zq + 0.5 * dir), Mat::Ashlar);
                self.add(v3(c0, y, zq), v3(c1, 0.0, zq + 0.5 * dir), Mat::Ashlar);
                x = c1;
            }
            for x in stairs {
                for k in 0..4 {
                    let top = y * k as f32 / 4.0;
                    let (a, b) = if k == 0 { (x, x + 1.4) } else { (x + 1.4 + 0.5 * (k - 1) as f32, x + 1.4 + 0.5 * k as f32) };
                    self.add(v3(a, y, zq + 0.5 * dir), v3(b, top - 0.01, zq + 1.9 * dir), Mat::Ashlar);
                }
                self.waypoints.extend([v3(x + 0.7, 0.0, zq - 0.9 * dir), v3(x + 0.7, 0.0, zq + 1.2 * dir), v3(x + 3.7, y, zq + 1.2 * dir), v3(x + 3.7, y, zq + 3.4 * dir)]);
            }
            // Bolardos y neumáticos no: norays de hierro
            for x in [-44.0f32, -29.0, 0.0, 13.0, 29.0, 54.0] {
                let p = v3(x * -s, 0.0, zq - 0.7 * dir);
                self.add_hidden(p - v3(0.2, 0.0, 0.2), p + v3(0.2, 0.55, 0.2), Mat::Metal);
                self.rod(p, p + V3::UP * 0.42, 0.13, [0.22, 0.22, 0.24]);
                self.rod(p + V3::UP * 0.42, p + V3::UP * 0.56, 0.2, [0.22, 0.22, 0.24]);
            }
        }
        for (x0, x1) in BRIDGES {
            self.add(v3(x0, -0.3, -DOCK), v3(x1, 0.0, DOCK), Mat::Wood);
            for x in [x0 + 0.12, x1 - 0.12] {
                // Vigas de celosía: por los huecos se ve y se dispara
                self.add(v3(x - 0.12, 0.0, -DOCK), v3(x + 0.12, 0.42, DOCK), Mat::Metal);
                self.add(v3(x - 0.1, 1.35, -DOCK), v3(x + 0.1, 1.55, DOCK), Mat::Metal);
                for k in 0..=8 {
                    let z = lerp(-DOCK + 0.1, DOCK - 0.1, k as f32 / 8.0);
                    self.add(v3(x - 0.08, 0.42, z - 0.08), v3(x + 0.08, 1.35, z + 0.08), Mat::Metal);
                }
            }
            for z in [-13.4f32, -8.0, -3.0, 3.0, 8.0, 13.4] {
                self.waypoints.push(v3((x0 + x1) * 0.5, 0.0, z));
            }
        }
        // Compuertas que cierran la dársena
        for s in [-1.0f32, 1.0] {
            self.add(v3(63.2 * s, y, -DOCK), v3(64.0 * s, 0.9, DOCK), Mat::Wood);
        }
        for i in -12..=12 {
            for z in [-9.4f32, -6.2, 0.0, 6.2, 9.4] {
                self.waypoints.push(v3(i as f32 * 4.6, y, z));
            }
        }
        // Lo que ha quedado preso en el hielo
        for (x, z, l) in [(-27.0f32, 5.0f32, 2.6f32), (27.5, -5.4, 2.6), (-49.0, -3.0, 4.6), (49.0, 3.4, 4.6), (22.6, 7.4, 2.2), (-23.0, -7.6, 2.2)] {
            self.boat(v3(x, y, z), l, l * 0.34, if l > 4.0 { 1.4 } else { 0.95 }, if l > 4.0 { [0.26, 0.36, 0.42] } else { [0.56, 0.42, 0.28] });
        }
        for (x, z) in [(-15.0, 8.6), (15.0, -8.6), (0.0, 8.8), (0.0, -8.8), (-42.0, 7.0), (42.0, -7.0), (-57.0, 5.0), (57.0, -5.0)] {
            self.hedgehog(v3(x, y, z));
        }
    }

    /// El carguero: bodegas, puente de mando con azotea y dos pasarelas por banda.
    fn freighter(&mut self) {
        let (l, b, d) = (HULL, 4.0, DECK);
        self.add_hidden(v3(-l, ICE, -b), v3(l - 5.0, d, b), Mat::Metal);
        self.add_hidden(v3(l - 5.0, ICE, -b * 0.72), v3(l - 2.4, d, b * 0.72), Mat::Metal);
        self.add_hidden(v3(l - 2.4, ICE, -b * 0.36), v3(l - 0.4, d, b * 0.36), Mat::Metal);
        self.props.push(Prop::Hull { c: v3(0.0, ICE, 0.0), l, b, h: d - ICE, col: [0.34, 0.20, 0.18] });
        let gang = [-6.0f32, 9.0];
        for s in [-1.0f32, 1.0] {
            // Borda, con los pasos
            let mut x = -l;
            let mut at: Vec<f32> = gang.iter().map(|&g| if s < 0.0 { g } else { -g }).collect();
            at.sort_by(f32::total_cmp);
            for g in at.iter().copied().chain([l - 4.2]) {
                let end = if g > l - 5.0 { l - 5.0 } else { g - 0.8 };
                self.add_hidden(v3(x, d, s * b - 0.12 * s), v3(end, d + 0.95, s * b), Mat::Metal);
                self.cloth(v3(x, d, s * b - 0.12 * s), v3(end, d + 0.95, s * b), [0.72, 0.70, 0.66]);
                x = g + 0.8;
            }
            for g in at {
                // Cuatro tramos de tablones, del muelle a la cubierta
                for k in 0..4 {
                    let (z0, z1) = (DOCK - 2.0 * k as f32, DOCK - 2.0 * (k + 1) as f32);
                    let top = d * (k + 1) as f32 / 4.0;
                    self.add(v3(g - 0.8, top - 0.1, z0 * s), v3(g + 0.8, top, z1 * s), Mat::Wood);
                }
                for q in [-0.8f32, 0.8] {
                    self.rod(v3(g + q, 1.1, DOCK * s), v3(g + q, d + 1.0, b * s), 0.03, [0.3, 0.26, 0.22]);
                }
                self.waypoints.extend([v3(g, 0.0, (DOCK + 1.0) * s), v3(g, d * 0.5, 9.0 * s), v3(g, d, 4.6 * s), v3(g, d, 3.0 * s)]);
            }
        }
        self.add_hidden(v3(-l, d, -b), v3(-l + 0.12, d + 0.95, b), Mat::Metal);
        self.cloth(v3(-l, d, -b), v3(-l + 0.12, d + 0.95, b), [0.72, 0.70, 0.66]);
        // Puente de mando: caseta de paso, con escalera por fuera a la azotea
        let (x0, x1, h) = (-16.2f32, -10.6f32, 2.7f32);
        for x in [x0 + 0.1, x1 - 0.1] {
            self.wall(false, -2.3, 2.3, x, 0.2, d, h, vec![(2.3, 1.4, 0.0, 2.2), (0.75, 0.7, 1.0, 1.9), (3.85, 0.7, 1.0, 1.9)], Mat::Plaster);
        }
        for z in [-2.2f32, 2.2] {
            self.wall(true, x0 + 0.2, x1 - 0.2, z, 0.2, d, h, vec![(1.4, 1.1, 1.0, 1.9), (3.8, 1.1, 1.0, 1.9)], Mat::Plaster);
        }
        let top = d + h;
        self.add(v3(x0 - 0.2, top, -2.5), v3(x1 + 0.2, top + 0.15, 2.5), Mat::Wood);
        let roof = top + 0.15;
        for (a, b) in [((x0 - 0.2, -2.5), (x1 + 0.2, -2.4)), ((x0 - 0.2, 2.4), (x1 + 0.2, 2.5)), ((x0 - 0.2, -2.4), (x0 - 0.1, 2.4)), ((x1 + 0.1, -0.7), (x1 + 0.2, 2.4))] {
            self.add_hidden(v3(a.0, roof, a.1), v3(b.0, roof + 0.95, b.1), Mat::Metal);
            self.cloth(v3(a.0, roof, a.1), v3(b.0, roof + 0.95, b.1), [0.72, 0.70, 0.66]);
        }
        let n = 9;
        for k in 0..n {
            // Baja hacia proa, pegada a la caseta
            let x = x1 + 0.2 + 0.36 * (n - 1 - k) as f32;
            self.add(v3(x, d + (roof - d) * (k + 1) as f32 / n as f32 - 0.12, -2.3), v3(x + 0.36, d + (roof - d) * (k + 1) as f32 / n as f32, -1.0), Mat::Wood);
        }
        let foot = x1 + 0.2 + 0.36 * n as f32;
        // Zancas: los peldaños no cuelgan del aire
        for z in [-2.27f32, -1.03] {
            self.rod(v3(foot, d, z), v3(x1 + 0.3, roof - 0.16, z), 0.07, [0.46, 0.36, 0.28]);
        }
        self.waypoints.extend([v3(foot + 0.6, d, -1.65), v3(x1 - 0.8, roof, -1.65), v3(-12.2, roof, 1.0), v3(-13.4, d, 0.0), v3(x1 + 1.0, d, 0.4), v3(x0 - 1.0, d, 0.0), v3(x0 + 0.1, d, 0.0), v3(x1 - 0.1, d, 0.0), v3(-17.6, d, 0.0), v3(-13.4, d, 3.2), v3(-13.4, d, -3.2)]);
        // Chimenea, bodegas, palo y puntales
        self.add_hidden(v3(-14.9, roof, -0.55), v3(-13.8, roof + 3.4, 0.55), Mat::Metal);
        self.rod(v3(-14.35, roof, 0.0), v3(-14.35, roof + 3.4, 0.0), 0.62, [0.30, 0.18, 0.17]);
        self.rod(v3(-14.35, roof + 2.3, 0.0), v3(-14.35, roof + 2.9, 0.0), 0.65, [0.82, 0.76, 0.62]);
        for (a, b) in [(-3.6f32, 0.8f32), (4.6, 7.4), (11.2, 13.4)] {
            self.add(v3(a, d, -1.7), v3(b, d + 0.75, 1.7), Mat::Wood);
        }
        let mast = v3(2.7, d, 0.0);
        self.add_hidden(mast - v3(0.18, 0.0, 0.18), mast + v3(0.18, 9.0, 0.18), Mat::Metal);
        self.rod(mast, mast + V3::UP * 9.0, 0.16, [0.74, 0.62, 0.40]);
        for t in [v3(-5.6, 5.6, 1.6), v3(6.4, 5.4, -1.4)] {
            self.rod(mast + V3::UP * 1.1, mast + t, 0.09, [0.74, 0.62, 0.40]);
            self.rod(mast + V3::UP * 8.8, mast + t, 0.02, [0.2, 0.2, 0.2]);
        }
        for x in [-17.8f32, 15.0] {
            self.rod(mast + V3::UP * 8.9, v3(x, d + 0.9, 0.0), 0.02, [0.2, 0.2, 0.2]);
        }
        for x in [-8.2f32, -5.0, -1.4, 2.7, 6.0, 9.0, 12.4] {
            self.waypoints.extend([v3(x, d, -2.8), v3(x, d, 2.8)]);
        }
        self.waypoints.extend([v3(9.3, d, 0.0), v3(-5.4, d, 0.0), v3(14.6, d, 0.0)]);
        for (x, z) in [(-8.2f32, 1.2f32), (8.6, 0.6), (15.4, 0.6)] {
            self.add(v3(x - 0.4, d, z - 0.4), v3(x + 0.4, d + 0.8, z + 0.4), Mat::Wood);
        }
    }

    pub fn rostov() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World::blank(ROSTOV, [v3(-15.0, 0.0, 28.0), v3(15.0, 0.0, -28.0)]);
        w.docks();
        w.freighter();
        for z in [-TRACK, TRACK] {
            w.props.push(Prop::Rails { x0: -76.0, x1: 76.0, z });
        }
        for s in [1.0f32, -1.0] {
            for (x, kind) in [(-55.0f32, Car::Closed), (-21.0, Car::Flat), (5.0, Car::Open), (22.5, Car::Tank), (50.0, Car::Closed)] {
                w.wagon(x * s, -TRACK * s, kind);
            }
            w.waypoints.extend([v3(5.0 * s, 1.0, -TRACK * s), v3(5.0 * s, 0.0, -13.6 * s), v3(5.0 * s, 0.0, -18.8 * s)]);
            for z in [-14.4f32, -18.4] {
                // Un cajón para subir al vagón
                let e = if z < -16.0 { -18.1 } else { -14.8 };
                w.add(v3(5.0 * s - 0.6, 0.0, z * s), v3(5.0 * s + 0.6, 0.66, e * s), Mat::Wood);
                w.add(v3(5.0 * s - 0.6, 0.0, (z + if z < -16.0 { -0.4 } else { 0.4 }) * s), v3(5.0 * s + 0.6, 0.33, z * s), Mat::Wood);
            }
            w.crane(-10.0 * s, -TRACK * s, s);
            w.crane(36.0 * s, -TRACK * s, s);
        }
        // Naves: una doble, comunicada, y otra suelta
        for s in [1.0f32, -1.0] {
            let r = |a: f32, b: f32| if s > 0.0 { [a, b, -36.0, -20.5] } else { [-b, -a, 20.5, 36.0] };
            let q = |a: Option<f32>, b: Option<f32>| if s > 0.0 { [a, b] } else { [b.map(|z| -z), a.map(|z| -z)] };
            w.shed(r(-46.0, -34.5), q(Some(-28.0), Some(-26.0)));
            w.shed(r(-34.5, -23.0), q(Some(-26.0), Some(-31.0)));
            w.shed(r(-7.0, 5.0), q(Some(-31.0), Some(-25.0)));
            for (x, z, l) in [(-44.4, -22.2, 0.0), (-44.4, -23.1, 0.0), (-44.4, -22.6, 1.0), (-37.0, -33.0, 0.0), (-36.1, -33.0, 0.0), (-43.0, -33.5, 0.0), (-32.6, -22.4, 0.0), (-25.0, -23.0, 0.0), (-25.0, -23.9, 0.0), (-25.0, -23.4, 1.0), (-32.0, -33.6, 0.0), (-5.4, -22.4, 0.0), (-5.4, -23.3, 0.0), (3.4, -34.0, 0.0), (2.5, -34.0, 0.0), (3.0, -34.0, 1.0), (3.2, -29.0, 0.0), (-19.0, -21.6, 0.0), (9.0, -21.0, 0.0), (-13.0, -36.5, 0.0), (45.4, -21.5, 0.0), (45.4, -22.4, 0.0), (-60.0, -21.0, 0.0), (29.0, -40.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-41.0, -30.0), (-30.0, -29.0), (-3.6, -28.0), (-17.4, -24.0), (-16.6, -24.2), (11.0, -36.0), (47.0, -40.0), (-48.6, -39.4), (21.0, -21.0)] {
                w.barrel(x * s, z * s);
            }
        }
        w.lots(
            &[
                ([-61.0, -50.0, -36.0, -23.0], 3, Ruin, &[E, N]),
                ([12.0, 24.0, -36.0, -25.0], 2, Stairs, &[N, S]),
                ([30.0, 43.0, -37.0, -25.0], 3, Solid, &[N]),
                ([50.0, 61.0, -37.0, -24.0], 2, Open, &[W, N]),
                ([-60.0, -48.0, -55.0, -43.0], 3, Solid, &[N]),
                ([-42.0, -30.0, -54.0, -43.0], 2, Stairs, &[N, E]),
                ([-23.0, -11.0, -55.0, -43.0], 3, Ruin, &[N, S]),
                ([-4.0, 9.0, -54.0, -43.0], 2, Open, &[N, S]),
                ([15.0, 27.0, -55.0, -43.0], 3, Solid, &[N]),
                ([33.0, 45.0, -54.0, -43.0], 3, Ruin, &[N, W]),
                ([50.0, 61.0, -55.0, -43.0], 3, Solid, &[W]),
            ],
            0,
            &[(2, Ruin), (6, Solid)],
        );
        w.backdrop(2..5, 0, |side, q| matches!(side, W | E) && q.abs() < 22.0);
        for s in [1.0f32, -1.0] {
            w.nest(-13.0 * s, -19.4 * s, (s < 0.0) as u8);
            w.nest(28.0 * s, -19.6 * s, (s < 0.0) as u8);
            for (x, z, along) in [(-30.0, -13.9, true), (14.0, -13.9, true), (-52.0, -13.9, true), (44.0, -13.9, true), (-35.5, -14.6, true), (8.0, -39.0, true), (-20.0, -40.0, false), (46.6, -29.0, false), (-27.0, -39.4, true), (30.0, -58.0, true), (-10.0, -58.0, true), (8.7, -28.0, false)] {
                w.bags(x * s, z * s, along);
            }
            for (x, z) in [(-19.5, -39.6), (28.0, -41.0), (-47.6, -21.6), (10.4, -41.6), (47.0, -56.5), (-26.6, -56.5)] {
                w.street_lamp(x * s, z * s);
            }
            for (x, z, r, h) in [(-48.4, -29.0, 1.5, 0.7), (-17.0, -41.4, 1.6, 0.7), (31.4, -48.0, 1.4, 0.6)] {
                w.rubble(v3(x * s, 0.0, z * s), r, h);
            }
            for (x, z) in [(-45.6, -57.0), (11.5, -58.0), (30.0, -46.0), (-26.5, -48.0)] {
                w.tree(x * s, z * s);
            }
            for (x, z) in [(-17.0, -33.0), (26.6, -30.0), (46.0, -18.6)] {
                w.hedgehog(v3(x * s, 0.0, z * s));
            }
        }
        w.tank(v3(-12.0, 0.0, 46.0));
        w.fires = vec![(v3(-54.0, 4.0, 48.0), 0.9), (v3(-17.0, 3.5, -49.0), 0.8), (v3(-120.0, 4.0, 10.0), 2.6), (v3(90.0, 4.0, 120.0), 2.8), (v3(130.0, 4.0, -40.0), 2.4)];
        w.spawns([-58.0, -46.5, -36.0, -26.5, -17.0, -7.0, 2.0, 12.0, 21.0, 30.0, 47.0, 58.0]);
        w.finish();
        w
    }
}
