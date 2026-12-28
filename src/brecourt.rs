//! La batería de Brécourt, la mañana del 6 de junio: cuatro obuses en sus pozos,
//! unidos por una trinchera en zigzag que cruza el mapa entre dos prados. Al
//! norte, la casa solariega; al sur, el campo por el que llegan los Aliados.
//! El sitio es real; el plano es nuestro y no sigue el de ningún otro juego.

use crate::math::*;
use crate::tunez::opposite;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Fondo de la trinchera: de pie se asoma la cabeza, en cuclillas no se ve a nadie
pub const TRENCH: f32 = -1.35;
/// Fondo de los pozos de los obuses
const PIT: f32 = -0.7;
/// Grueso del entablado
const LINING: f32 = 0.35;
pub const LANES: [[f32; 4]; 4] = [[0.0, 24.0, 0.0, 62.0], [-52.0, -62.0, -54.0, 62.0], [54.0, -62.0, 52.0, 62.0], [-52.0, 26.0, 52.0, 24.0]];

pub(crate) type Rect = [f32; 4];

/// Punto del borde de un rectángulo, a `inn` metros hacia dentro.
fn rim([x0, x1, z0, z1]: Rect, side: Side, q: f32, y: f32, inn: f32) -> V3 {
    match side {
        Side::S => v3(q, y, z0 + inn),
        Side::N => v3(q, y, z1 - inn),
        Side::W => v3(x0 + inn, y, q),
        Side::E => v3(x1 - inn, y, q),
    }
}

fn span([x0, x1, z0, z1]: Rect, side: Side) -> (f32, f32) {
    if side.along_x() { (x0, x1) } else { (z0, z1) }
}

impl World {
    /// Zanjas al aire, entabladas por dentro y abiertas donde se juntan dos.
    /// Cada una: planta (en metros enteros, por el suelo) y fondo. En `exits`,
    /// (zanja, lado, centro): por ahí se sale con escalones.
    pub(crate) fn trenches(&mut self, cuts: &[(Rect, f32)], exits: &[(usize, Side, f32)]) {
        for (i, &(r, y)) in cuts.iter().enumerate() {
            self.pits.push(Aabb::new(v3(r[0], y, r[2]), v3(r[1], 0.0, r[3])));
            for side in SIDES {
                let (a0, a1) = span(r, side);
                let mut open: Vec<(f32, f32)> = exits.iter().filter(|e| e.0 == i && e.1 == side).map(|e| (e.2 - 0.95, e.2 + 0.95)).collect();
                for &(o, oy) in cuts {
                    if o == r || (rim(r, side, 0.0, 0.0, 0.0) - rim(o, opposite(side), 0.0, 0.0, 0.0)).len() > 0.01 {
                        continue;
                    }
                    let (b0, b1) = span(o, side);
                    let (lo, hi) = (a0.max(b0) + LINING, a1.min(b1) - LINING);
                    if hi - lo < 1.0 {
                        continue;
                    }
                    open.push((lo, hi));
                    let mid = (lo + hi) * 0.5;
                    self.waypoints.extend([rim(r, side, mid, y, 0.9), rim(r, side, mid, y, 1.6)]);
                    // De la trinchera al pozo, más alto, se sube con un escalón
                    if oy > y {
                        self.add(rim(o, opposite(side), lo, y, 0.0), rim(o, opposite(side), hi, oy, 0.3), Mat::Wood);
                        self.add(rim(r, side, lo, y, 0.0), rim(r, side, hi, (y + oy) * 0.5, 0.4), Mat::Wood);
                    }
                }
                open.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut cur = a0;
                for (lo, hi) in open.into_iter().chain([(a1, a1)]) {
                    if lo - cur > 0.02 {
                        self.add(rim(r, side, cur, y, 0.0), rim(r, side, lo, 0.0, LINING), Mat::Wood);
                    }
                    cur = hi;
                }
            }
            // Puntos de paso por el eje
            let (l, w) = (r[1] - r[0], r[3] - r[2]);
            let n = (l.max(w) / 3.0).round().max(1.0) as i32;
            for k in 0..n {
                let f = (k as f32 + 0.5) / n as f32;
                self.waypoints.push(if l >= w { v3(r[0] + l * f, y, (r[2] + r[3]) * 0.5) } else { v3((r[0] + r[1]) * 0.5, y, r[2] + w * f) });
            }
        }
        for &(i, side, q) in exits {
            let (r, y) = cuts[i];
            let n = (-y / 0.34).ceil() as usize;
            for k in 0..n {
                // El primero, el de arriba, a ras de prado
                let inn = k as f32 * 0.38;
                self.add(rim(r, side, q - 0.95, y, inn), rim(r, side, q + 0.95, y * k as f32 / n as f32, inn + 0.38), Mat::Wood);
            }
            self.waypoints.extend([rim(r, side, q, 0.0, -0.9), rim(r, side, q, y, n as f32 * 0.38 + 0.6)]);
        }
    }

    /// Obús de campaña, con el tubo hacia el sur.
    fn howitzer(&mut self, c: V3) {
        self.add_hidden(c + v3(-1.05, 0.0, -0.45), c + v3(1.05, 1.45, 0.45), Mat::Metal);
        self.add_hidden(c + v3(-0.2, 0.75, -2.6), c + v3(0.2, 1.2, -0.45), Mat::Metal);
        self.props.push(Prop::Howitzer(c));
    }

    pub fn brecourt() -> World {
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
            flag_bases: [v3(0.0, 0.0, -57.5), v3(0.0, 0.0, 57.5)],
            bomb_sites: [v3(-13.0, 0.0, 13.0), v3(27.5, 0.0, -9.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: BRECOURT,
            scene: None,
        };

        // ---- Trinchera en zigzag, ramales y pozos
        let t = TRENCH;
        w.trenches(
            &[
                ([-50.0, -36.0, 2.0, 5.0], t),
                ([-39.0, -36.0, -4.0, 2.0], t),
                ([-36.0, -20.0, -4.0, -1.0], t),
                ([-23.0, -20.0, -1.0, 5.0], t),
                ([-20.0, -4.0, 2.0, 5.0], t),
                ([-7.0, -4.0, -4.0, 2.0], t),
                ([-4.0, 10.0, -4.0, -1.0], t),
                ([7.0, 10.0, -1.0, 5.0], t),
                ([10.0, 26.0, 2.0, 5.0], t),
                ([23.0, 26.0, -4.0, 2.0], t),
                ([26.0, 40.0, -4.0, -1.0], t),
                ([37.0, 40.0, -1.0, 5.0], t),
                ([40.0, 50.0, 2.0, 5.0], t),
                // 13-15: ramales hacia el sur; 16-19, hacia el norte
                ([-31.0, -28.0, -21.0, -4.0], t),
                ([1.0, 4.0, -19.0, -4.0], t),
                ([30.0, 33.0, -21.0, -4.0], t),
                ([-45.0, -42.0, 5.0, 18.0], t),
                ([-12.0, -9.0, 5.0, 20.0], t),
                ([15.0, 18.0, 5.0, 20.0], t),
                ([43.0, 46.0, 5.0, 18.0], t),
                // 20-23: pozos de los obuses
                ([-49.0, -42.0, -6.0, 2.0], PIT),
                ([-17.0, -10.0, -6.0, 2.0], PIT),
                ([12.0, 19.0, -6.0, 2.0], PIT),
                ([42.0, 49.0, -6.0, 2.0], PIT),
                // 24-26: salidas al norte
                ([-34.0, -31.0, -1.0, 2.0], t),
                ([-1.0, 2.0, -1.0, 2.0], t),
                ([31.0, 34.0, -1.0, 2.0], t),
            ],
            &[
                (13, S, -29.5),
                (14, S, 2.5),
                (15, S, 31.5),
                (16, N, -43.5),
                (17, N, -10.5),
                (18, N, 16.5),
                (19, N, 44.5),
                (20, W, 0.2),
                (21, W, 0.2),
                (22, E, 0.2),
                (23, E, 0.2),
                (24, N, -32.5),
                (25, N, 0.5),
                (26, N, 32.5),
            ],
        );
        for (x, e) in [(-45.5f32, -1.0f32), (-13.5, -1.0), (15.5, 1.0), (45.5, 1.0)] {
            w.howitzer(v3(x, PIT, -2.8));
            // Sacos alrededor, con hueco para el tubo y para la salida
            for (a, b) in [((-3.9, -6.7), (-1.2, -6.0)), ((1.2, -6.7), (3.9, -6.0)), ((-e * 3.5, -6.0), (-e * 4.2, 1.6)), ((e * 3.5, -6.0), (e * 4.2, -1.2))] {
                w.sandbags(v3(x + a.0, 0.0, a.1), v3(x + b.0, 0.7, b.1));
            }
            for (dx, dz) in [(-e * 2.6, -4.9), (-e * 2.6, -4.0), (-e * 1.8, -4.9)] {
                w.add(v3(x + dx - 0.4, PIT, dz - 0.4), v3(x + dx + 0.4, PIT + 0.6, dz + 0.4), Mat::Wood);
            }
        }
        // Cajas dentro de la trinchera, pegadas a la pared: se rodean
        for (x, z) in [(-46.5, 4.25), (-26.0, -1.75), (-15.5, 4.25), (5.5, -1.75), (21.0, 4.25), (35.0, -1.75)] {
            w.add(v3(x - 0.4, t, z - 0.35), v3(x + 0.4, t + 0.6, z + 0.35), Mat::Wood);
        }

        // ---- La casa solariega y su corral, al norte
        w.house([-15.0, 1.0, 35.0, 46.0], 2, Stairs, &[S, N]);
        w.house([-27.0, -17.0, 27.0, 38.0], 1, Open, &[E, S]);
        w.barn(9.0, 21.0, 27.0, 45.0);
        for (along, a0, a1, c, ops) in [
            (true, -17.0f32, 9.0f32, 26.5f32, vec![(6.0f32, 3.0f32, 0.0f32, 9.0f32), (17.0, 6.0, 0.0, 9.0)]),
            (true, 1.0, 9.0, 45.0, vec![(4.0, 4.0, 0.0, 9.0)]),
            (false, 38.0, 45.0, -17.0, vec![(3.5, 2.4, 0.0, 9.0)]),
        ] {
            for o in &ops {
                w.waypoints.push(if along { v3(a0 + o.0, 0.0, c) } else { v3(c, 0.0, a0 + o.0) });
            }
            w.wall(along, a0, a1, c, 0.4, 0.0, 1.9, ops, Mat::Stone);
        }

        // ---- Al sur, una granja bombardeada
        w.house([-12.0, -1.0, -42.0, -32.0], 2, Ruin, &[N, S]);
        w.house([15.0, 26.0, -41.0, -31.0], 2, Stairs, &[N, W]);
        w.house([-34.0, -24.0, -40.0, -31.0], 1, Open, &[N, E]);

        // ---- Setos
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        w.hedge(true, -62.5, 62.5, -47.0, &[(-52.0, 5.0), (-28.0, 4.0), (0.0, 7.0), (28.0, 4.0), (54.0, 5.0)]);
        w.hedge(true, -62.5, 62.5, 49.0, &[(-53.0, 5.0), (-30.0, 4.0), (0.0, 7.0), (28.0, 4.0), (52.0, 5.0)]);
        w.hedge(true, -48.0, -20.0, -26.0, &[(-29.5, 5.0)]);
        w.hedge(true, 10.0, 48.0, -25.0, &[(31.5, 5.0)]);
        w.hedge(true, -49.0, -29.0, 23.0, &[(-43.5, 5.0)]);
        w.hedge(true, 24.0, 49.0, 23.0, &[(44.5, 5.0), (33.0, 4.0)]);
        w.hedge(false, 23.8, 48.2, -36.0, &[(35.0, 4.0)]);
        w.hedge(false, 23.8, 48.2, 36.0, &[(38.0, 4.0)]);
        w.crops = [[-61.0, -51.0, -44.0, -8.0], [38.0, 61.0, -44.0, -27.0], [38.5, 61.0, 27.0, 46.0]].map(|[x0, x1, z0, z1]| Aabb::new(v3(x0, 0.0, z0), v3(x1, 0.95, z1))).to_vec();

        // ---- Nidos, parapetos y restos
        for (x, z, side) in [(-22.0f32, -27.8f32, 0u8), (7.5, -27.0, 0), (22.0, 24.0, 1), (-27.0, 24.4, 1)] {
            let s = if side == 0 { 1.0 } else { -1.0 };
            w.sandbags(v3(x - 1.5, 0.0, z - 0.4), v3(x + 1.5, 1.05, z + 0.4));
            w.turrets.push(Turret { pos: v3(x, 1.17, z), stand: v3(x, 0.0, z - s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
        }
        for (x, z, along) in [(-8.0f32, -14.0f32, true), (16.0, -14.0, true), (-39.0, -13.0, true), (43.0, -14.0, true), (-24.0, 13.0, true), (4.0, 14.0, true), (30.0, 13.0, true), (-36.0, 14.0, true), (-56.0, 0.0, true), (56.0, 0.0, true), (-6.0, -50.5, true), (8.0, 52.5, true), (4.0, 31.0, true), (-55.0, 24.0, true), (55.0, -22.0, true)] {
            let (hx, hz) = if along { (1.6, 0.4) } else { (0.4, 1.6) };
            w.sandbags(v3(x - hx, 0.0, z - hz), v3(x + hx, 1.05, z + hz));
        }
        for (x, z, l) in [(-19.0, -18.0, 0.0), (-19.9, -18.0, 0.0), (12.0, -20.0, 0.0), (24.0, 10.5, 0.0), (24.9, 10.5, 0.0), (24.4, 10.5, 1.0), (-17.5, 12.0, 0.0), (-52.0, -4.0, 0.0), (52.5, 11.0, 0.0), (-5.0, 30.0, 0.0), (7.8, 33.0, 0.0), (-20.0, -36.0, 0.0), (9.0, -36.0, 0.0), (36.5, -14.0, 0.0)] {
            w.crate_at(x, z, l);
        }
        for (x, z) in [(-16.0, 28.0), (5.0, 43.0), (-22.8, -30.2), (13.6, -35.0), (38.0, 9.5)] {
            w.add_hidden(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, 0.9, z + 0.3), Mat::Metal);
            w.props.push(Prop::Barrel(v3(x, 0.0, z)));
        }
        for (x, z, r) in [(-37.0, 32.0, 2.0), (30.0, 34.0, 1.9), (5.0, -40.0, 1.8), (34.0, -36.0, 2.1), (-44.0, -36.0, 2.0)] {
            w.stack(x, z, r);
        }
        for (x, z) in [(-54.0, 12.0), (56.0, 14.0), (-48.5, -17.0), (49.0, -19.0), (25.0, 40.0), (-4.0, 16.0), (22.0, -15.0)] {
            w.add_hidden(v3(x - 0.6, 0.0, z - 0.6), v3(x + 0.6, 1.2, z + 0.6), Mat::Hay);
            w.props.push(Prop::Hay(v3(x, 0.0, z)));
        }
        for c in [v3(-9.0, 0.0, 30.0), v3(-40.0, 0.0, -29.5), v3(33.0, 0.0, 28.0)] {
            w.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(c));
        }
        w.tank(v3(-3.0, 0.0, -24.0));
        w.glider(v3(44.0, 0.0, -53.8), 1.0);
        for (x, z, r, green) in [(-40.0, -54.0, 2.6, false), (14.0, -52.5, 2.4, true), (-44.0, -20.0, 2.5, true), (40.0, 40.0, 2.3, false)] {
            w.chute(v3(x, 0.0, z), V3::ZERO, r, green);
        }
        for (x, z, r, h) in [(-13.8, -37.0, 1.6, 0.7), (1.8, -34.0, 1.5, 0.6)] {
            w.rubble(v3(x, 0.0, z), r, h);
        }
        for (x, z) in [
            (-34.0, -29.0), (-15.0, -29.0), (30.5, -28.5), (40.0, -22.0), (-57.0, 8.0), (57.0, -10.0), (-32.0, 26.5), (27.0, 27.0), (-20.0, 43.0), (25.0, 46.0), (6.5, 24.0),
            (-22.0, -55.0), (24.0, -57.0), (-55.0, -56.0), (56.0, -57.0), (-22.0, 56.0), (22.0, 56.0), (-42.0, 55.0), (43.0, 56.0), (-57.0, 44.0), (-48.0, 40.0), (-60.0, 30.0),
        ] {
            w.tree(x, z);
        }

        w.fires = vec![(v3(-3.0, 1.8, -23.0), 0.55), (v3(-6.5, 2.0, -37.0), 0.8), (v3(-100.0, 4.0, 90.0), 2.4), (v3(110.0, 4.0, 100.0), 2.8), (v3(150.0, 4.0, -10.0), 2.4)];
        for x in [-58.0f32, -49.0, -34.0, -28.0, -15.0, -5.0, 5.0, 19.0, 30.0, 35.0, 51.0, 59.5] {
            w.allied_spawns.push(v3(x, 0.0, -60.8));
            w.axis_spawns.push(v3(-x, 0.0, 60.8));
        }
        w.finish();
        w
    }
}
