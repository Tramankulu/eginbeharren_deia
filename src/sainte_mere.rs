//! Sainte-Mère-Église al amanecer del 6 de junio: una plaza grande con la iglesia
//! en medio, así que nadie la cruza de un vistazo. Alrededor, casas; al norte y al
//! sur, prados con setos donde han caído planeadores y paracaídas.
//! El sitio es real; el plano es nuestro y no sigue el de ningún otro juego.

use crate::math::*;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Plaza empedrada
pub const SQUARE: [f32; 4] = [-28.0, 28.0, -24.0, 24.0];
/// Cementerio viejo con hierba alrededor de la iglesia
pub const YARD: [f32; 4] = [-14.0, 14.0, -13.0, 13.5];

impl World {
    /// Planeador roto: el morro hacia `dir` en X.
    pub(crate) fn glider(&mut self, c: V3, dir: f32) {
        for (x0, x1, y0, y1, hz) in [(-6.0f32, -2.0f32, 0.5f32, 1.5f32, 0.45f32), (-2.0, 1.0, 0.0, 2.0, 0.8), (1.0, 5.2, 0.0, 2.1, 0.95)] {
            self.add_hidden(c + v3(x0 * dir, y0, -hz), c + v3(x1 * dir, y1, hz), Mat::Wood);
        }
        // Las alas: por debajo se pasa de pie
        self.add_hidden(c + v3(-0.2 * dir, 2.12, -10.5), c + v3(2.4 * dir, 2.36, 7.0), Mat::Wood);
        self.props.push(Prop::Glider { c, dir });
    }

    pub(crate) fn chute(&mut self, c: V3, out: V3, r: f32, green: bool) {
        self.props.push(Prop::Chute { c, out, r, green });
    }

    /// Los Aliados salen por el sur y el Eje por el norte, como siempre.
    pub fn sainte_mere() -> World {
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
            bomb_sites: [v3(-22.0, 0.0, 3.0), v3(22.0, 0.0, -3.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: MERE,
            scene: None,
        };

        // ---- Iglesia, con el paracaídas enganchado en la torre
        w.church(-49.0, false);
        w.chute(v3(-2.6, 17.2, -9.05), -V3::Z, 2.6, false);

        // ---- Casas alrededor de la plaza y en las calles de atrás
        let houses: [([f32; 4], u8, Kind, &[Side]); 26] = [
            ([-56.0, -44.0, -39.0, -28.0], 2, Open, &[E, S]),
            ([-38.0, -27.0, -39.0, -28.0], 2, Solid, &[N, E]),
            ([-21.0, -9.0, -40.0, -29.0], 2, Stairs, &[N, S]),
            ([8.0, 19.0, -39.0, -28.0], 2, Open, &[N, W]),
            ([25.0, 37.0, -40.0, -29.0], 2, Ruin, &[N, S]),
            ([43.0, 55.0, -39.0, -28.0], 3, Solid, &[W, N]),
            ([-54.0, -43.0, 28.0, 39.0], 3, Solid, &[E, S]),
            ([-37.0, -25.0, 29.0, 40.0], 2, Ruin, &[S, N]),
            ([-19.0, -8.0, 28.0, 39.0], 2, Open, &[S, E]),
            ([9.0, 21.0, 29.0, 40.0], 2, Stairs, &[S, N]),
            ([27.0, 38.0, 28.0, 39.0], 2, Solid, &[S, W]),
            ([44.0, 56.0, 28.0, 39.0], 2, Open, &[W, N]),
            // Oeste y este de la plaza
            ([-43.0, -32.0, -21.0, -11.0], 2, Solid, &[E]),
            ([-43.0, -32.0, -11.0, -1.0], 2, Stairs, &[E, W]),
            ([-43.0, -32.0, 6.0, 15.0], 2, Open, &[E, W]),
            ([-43.0, -32.0, 15.0, 24.0], 3, Solid, &[E]),
            ([32.0, 43.0, 11.0, 21.0], 2, Solid, &[W]),
            ([32.0, 43.0, 1.0, 11.0], 2, Stairs, &[W, E]),
            ([32.0, 43.0, -15.0, -5.0], 2, Ruin, &[W, E]),
            ([32.0, 43.0, -24.0, -15.0], 2, Solid, &[W]),
            ([-61.0, -51.0, -22.0, -12.0], 1, Open, &[E, N]),
            ([-61.0, -51.0, -5.0, 5.0], 2, Solid, &[E]),
            ([-61.0, -51.0, 11.0, 22.0], 2, Ruin, &[E, S]),
            ([51.0, 61.0, 12.0, 22.0], 1, Open, &[W, S]),
            ([51.0, 61.0, -5.0, 5.0], 2, Solid, &[W]),
            ([51.0, 61.0, -22.0, -11.0], 2, Ruin, &[W, N]),
        ];
        for (r, floors, kind, doors) in houses {
            w.house(r, floors, kind, doors);
        }

        // ---- Prados: setos, planeadores y paracaídas
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        w.hedge(true, -62.5, 62.5, -45.0, &[(-48.0, 4.0), (-23.0, 5.0), (0.0, 8.0), (22.0, 4.0), (48.0, 5.0)]);
        w.hedge(true, -62.5, 62.5, 45.0, &[(-48.0, 5.0), (-22.0, 4.0), (0.0, 8.0), (23.0, 5.0), (48.0, 4.0)]);
        w.glider(v3(-34.0, 0.0, -52.5), 1.0);
        w.glider(v3(34.0, 0.0, 53.5), -1.0);
        for (x, z, r, green) in [(14.0, -54.0, 2.7, true), (-10.0, 53.0, 2.6, false), (-50.0, 51.0, 2.4, true), (47.0, -53.0, 2.5, false), (17.5, 14.5, 2.4, true)] {
            w.chute(v3(x, 0.0, z), V3::ZERO, r, green);
        }
        // Uno en un tejado de la plaza
        w.chute(v3(-31.95, 6.6, -16.0), V3::X, 2.3, true);

        // ---- Tapia baja alrededor de la iglesia, con brechas
        for (along, a0, a1, c, gaps) in [
            (true, -14.0f32, 14.0f32, -13.0f32, vec![(5.0f32, 2.4f32), (14.0, 5.0), (23.0, 2.4)]),
            (true, -14.0, 14.0, 13.5, vec![(6.0, 2.4), (14.0, 4.0), (22.0, 3.4)]),
            (false, -12.8, 13.3, -14.0, vec![(6.0, 3.0), (15.8, 3.0)]),
            (false, -12.8, 13.3, 14.0, vec![(9.0, 3.0), (20.0, 3.0)]),
        ] {
            for &(g, _) in &gaps {
                w.waypoints.push(if along { v3(a0 + g, 0.0, c) } else { v3(c, 0.0, a0 + g) });
            }
            w.wall(along, a0, a1, c, 0.45, 0.0, 0.95, gaps.iter().map(|g| (g.0, g.1, 0.0, 9.0)).collect(), Mat::Stone);
        }
        // Lápidas viejas
        for (x, z) in [(-11.8, -9.0), (-11.8, -6.5), (-11.8, 7.0), (-11.8, 9.5), (11.8, -8.5), (11.8, 4.0), (11.8, 6.5), (11.8, 9.0)] {
            w.add(v3(x - 0.09, 0.0, z - 0.4), v3(x + 0.09, 1.0, z + 0.4), Mat::Ashlar);
        }

        // ---- La bomba de agua de la plaza
        let p = v3(-19.0, 0.0, -13.0);
        w.add(p + v3(-0.5, 0.0, -0.5), p + v3(0.5, 0.35, 0.5), Mat::Ashlar);
        w.add_hidden(p + v3(-0.2, 0.35, -0.2), p + v3(0.2, 1.9, 0.2), Mat::Metal);
        w.props.push(Prop::Pump(p + V3::UP * 0.35));
        for (a, b) in [((0.6, -0.6), (2.6, -0.4)), ((0.6, 0.4), (2.6, 0.6)), ((0.6, -0.4), (0.8, 0.4)), ((2.4, -0.4), (2.6, 0.4))] {
            w.add(p + v3(a.0, 0.0, a.1), p + v3(b.0, 0.7, b.1), Mat::Ashlar);
        }
        w.add(p + v3(0.8, 0.0, -0.4), p + v3(2.4, 0.5, 0.4), Mat::Stone);

        // ---- Nidos, parapetos y trastos
        for (x, z, side) in [(10.5f32, -25.0f32, 0u8), (-10.5, 25.0, 1), (-25.0, -26.0, 0), (25.0, 26.0, 1)] {
            let s = if side == 0 { 1.0 } else { -1.0 };
            w.sandbags(v3(x - 1.5, 0.0, z - 0.4), v3(x + 1.5, 1.05, z + 0.4));
            w.turrets.push(Turret { pos: v3(x, 1.17, z), stand: v3(x, 0.0, z - s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
        }
        for s in [1.0f32, -1.0] {
            for (x, z, along) in [(-4.5, -24.0, true), (20.0, -19.0, true), (-26.0, -8.0, false), (25.5, -10.0, false), (-20.0, 11.0, true), (47.0, -17.0, true), (-47.5, -25.0, true), (-3.0, -42.0, true), (40.0, -47.8, true), (-14.0, -48.5, true), (47.0, 3.0, false)] {
                let (hx, hz) = if along { (1.5, 0.4) } else { (0.4, 1.5) };
                w.sandbags(v3(x * s - hx, 0.0, z * s - hz), v3(x * s + hx, 1.05, z * s + hz));
            }
            for (x, z, l) in [(-23.5, -20.5, 0.0), (-24.4, -20.5, 0.0), (-23.9, -20.5, 1.0), (22.5, -26.5, 0.0), (6.5, -34.0, 0.0), (41.0, -33.0, 0.0), (-47.0, -8.0, 0.0), (-46.1, -8.0, 0.0), (47.5, -7.0, 0.0), (-42.0, -34.5, 0.0), (28.5, -52.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(30.6, -25.5), (-30.5, -24.0), (-23.6, -34.0), (48.6, -20.0)] {
                w.add_hidden(v3(x * s - 0.3, 0.0, z * s - 0.3), v3(x * s + 0.3, 0.9, z * s + 0.3), Mat::Metal);
                w.props.push(Prop::Barrel(v3(x * s, 0.0, z * s)));
            }
            for (x, z) in [(-6.5, -26.6), (24.5, -16.0), (-28.6, 1.5), (47.5, 9.0), (29.0, -27.4)] {
                w.add_hidden(v3(x * s - 0.09, 0.0, z * s - 0.09), v3(x * s + 0.09, 3.6, z * s + 0.09), Mat::Metal);
                w.props.push(Prop::Lamp(v3(x * s, 0.0, z * s)));
            }
            // Castaños en fila por la plaza y manzanos en los prados
            for (x, z) in [(-19.0, -20.0), (-19.0, -4.5), (-19.0, 19.0), (12.0, -18.5), (-12.0, -18.5), (19.0, -10.5), (-55.0, -52.0), (-17.0, -57.0), (22.0, -58.0), (56.0, -58.5), (57.0, -47.5), (-47.0, -14.5), (-6.0, -50.0)] {
                w.tree(x * s, z * s);
            }
        }
        w.tank(v3(21.0, 0.0, 9.0));
        for c in [v3(-24.0, 0.0, 14.5), v3(47.0, 0.0, 24.0), v3(-47.0, 0.0, -43.0)] {
            w.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(c));
        }
        for (x, z, r, h) in [(30.5, -11.5, 1.6, 0.7), (-24.0, 27.5, 1.6, 0.7), (24.0, -26.6, 1.3, 0.6), (-49.0, 17.0, 1.7, 0.8), (49.0, -15.5, 1.6, 0.7), (4.5, 27.5, 1.4, 0.6)] {
            w.rubble(v3(x, 0.0, z), r, h);
        }
        w.sign(v3(-32.0, 2.95, 10.5), V3::X, 1, 3.2);
        w.sign(v3(32.0, 2.95, 16.0), -V3::X, 3, 3.0);
        w.sign(v3(-15.0, 2.95, -29.0), V3::Z, 2, 3.4);
        w.sign(v3(-32.0, 1.7, -13.4), V3::X, 4, 0.8);

        // Arde la casa del este de la plaza, como aquella noche
        w.fires = vec![(v3(37.5, 2.6, -10.0), 1.35), (v3(35.0, 1.2, -7.5), 0.7), (v3(21.0, 1.8, 10.0), 0.5), (v3(-90.0, 4.0, 120.0), 2.2), (v3(120.0, 4.0, 90.0), 2.6)];
        for x in [-58.0f32, -48.0, -42.5, -25.5, -13.0, -4.0, 4.0, 9.0, 26.0, 36.0, 43.0, 52.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.8));
            w.axis_spawns.push(v3(-x, 0.0, 60.8));
        }
        w.finish();
        w
    }
}
