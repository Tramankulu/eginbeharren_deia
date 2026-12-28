//! Un pueblo de viñedos en Borgoña, en otoño: calles cortas alrededor de una plaza
//! con su mercado de madera, una bodega excavada debajo y, a los dos lados, viñas
//! en hileras por las que se rodea agachado.
//! El pueblo y su plano son inventados: no siguen los de ningún otro juego.

use crate::math::*;
use crate::tunez::{opposite, turn, DEN_Y};
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Alto de las cepas: de pie se ve por encima, en cuclillas no
const VINE_H: f32 = 1.4;
/// Plaza y calles empedradas
pub const SQUARE: [f32; 4] = [-31.0, 31.0, -33.0, 33.0];

impl World {
    pub(crate) fn cask(&mut self, c: V3, r: f32, along_x: bool) {
        let l = r * 1.15;
        let e = if along_x { v3(l, 0.0, r * 0.85) } else { v3(r * 0.85, 0.0, l) };
        self.add_hidden(c - e, c + e + V3::UP * (r * 1.9), Mat::Wood);
        self.props.push(Prop::Cask { c, r, along_x });
    }

    /// Hileras de cepas; se saltan las que pisan una zona de `clear` (centro, radio).
    pub(crate) fn vines(&mut self, along_x: bool, lines: impl Iterator<Item = f32>, spans: &[(f32, f32)], clear: &[(f32, f32, f32)]) {
        for c in lines {
            for &(a, b) in spans {
                let (lo, hi) = if along_x { (v3(a, 0.0, c - 0.3), v3(b, VINE_H, c + 0.3)) } else { (v3(c - 0.3, 0.0, a), v3(c + 0.3, VINE_H, b)) };
                if clear.iter().any(|&(x, z, r)| x > lo.x - r && x < hi.x + r && z > lo.z - r && z < hi.z + r) {
                    continue;
                }
                self.add_hidden(lo, hi, Mat::Hedge);
                self.props.push(Prop::Vines(Aabb::new(lo, hi)));
            }
        }
    }

    pub fn burgundy() -> World {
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
            bomb_sites: [v3(-15.5, 0.0, 10.0), v3(33.0, 0.0, -13.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: BURGUNDY,
            scene: None,
        };

        // ---- La bodega: una nave bajo la plaza, dos salidas a ella y dos túneles
        w.dig(
            &[
                ([-12.0, 12.0, -6.0, 6.0], true),
                ([-10.0, -7.0, -19.0, -6.0], true),
                ([-10.0, -7.0, -25.0, -19.0], false),
                ([7.0, 10.0, 6.0, 19.0], true),
                ([7.0, 10.0, 19.0, 25.0], false),
                ([12.0, 15.0, -5.0, 1.0], true),
                ([12.0, 15.0, 1.0, 7.0], false),
                ([-15.0, -12.0, -1.0, 5.0], true),
                ([-15.0, -12.0, -7.0, -1.0], false),
            ],
            Mat::Stone,
        );
        for s in [-1.0f32, 1.0] {
            let y = DEN_Y;
            let xs = |x: f32| if s > 0.0 { (x, x + 2.0) } else { (-x - 2.0, -x) };
            let (a, b) = xs(7.5);
            w.dig_steps(a, b, s * 19.9, s, 0.46);
            let (a, b) = xs(12.5);
            w.dig_steps(a, b, s * 1.9, s, 0.46);
            // Pretiles de las cuatro bocas
            for x in [7.25f32, 9.75] {
                w.wall(false, (s * 22.0) - 3.0, (s * 22.0) + 3.0, x * s, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            }
            for x in [12.25f32, 14.75] {
                w.wall(false, (s * 4.0) - 3.0, (s * 4.0) + 3.0, x * s, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            }
            let (a, b) = (7.0 * s, 10.0 * s);
            w.wall(true, a.min(b), a.max(b), s * 19.25, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            let (a, b) = (12.0 * s, 15.0 * s);
            w.wall(true, a.min(b), a.max(b), s * 1.25, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            for (x, z) in [(8.5, 12.5), (8.5, 17.0), (8.5, 7.5), (8.5, 4.2), (13.5, -2.0), (10.8, -2.0), (4.0, 3.4), (-3.0, 3.4), (4.0, 0.0), (-9.0, 3.6), (8.5, 0.5)] {
                w.waypoints.push(v3(x * s, y, z * s));
            }
            // Pilares y toneles contra los muros
            for x in [-6.0f32, 0.0, 6.0] {
                w.add(v3(x * s - 0.3, y, s * 1.9 - 0.3), v3(x * s + 0.3, -0.45, s * 1.9 + 0.3), Mat::Ashlar);
            }
            for x in [-9.6f32, -7.6, -5.6, -3.6, -1.6, 0.4, 2.4, 4.4] {
                w.cask(v3(x * s, y, s * 4.7), 0.72, false);
            }
        }

        // ---- El mercado: tejado sobre postes de madera, en medio de la plaza
        for x in [-4.6f32, 0.0, 4.6] {
            for z in [-8.6f32, -2.9, 2.9, 8.6] {
                if x == 0.0 && z.abs() < 5.0 {
                    continue;
                }
                w.add(v3(x - 0.17, 0.0, z - 0.17), v3(x + 0.17, 4.2, z + 0.17), Mat::Wood);
                w.add(v3(x - 0.36, 0.0, z - 0.36), v3(x + 0.36, 0.5, z + 0.36), Mat::Ashlar);
            }
        }
        for x in [-4.6f32, 4.6] {
            w.add(v3(x - 0.14, 3.95, -8.9), v3(x + 0.14, 4.25, 8.9), Mat::Wood);
        }
        for z in [-8.6f32, -2.9, 2.9, 8.6] {
            w.add(v3(-4.8, 3.98, z - 0.12), v3(4.8, 4.22, z + 0.12), Mat::Wood);
        }
        let hall = House { x0: -5.6, x1: 5.6, z0: -9.4, z1: 9.4, floors: 0, kind: Solid, doors: vec![], mat: Mat::Wood, seed: 9, tall: 4.25 };
        w.roof(&hall);
        w.props.push(Prop::Nave(hall));
        // La prensa
        w.add(v3(-1.3, 0.0, -1.3), v3(1.3, 0.55, 1.3), Mat::Ashlar);
        w.cask(v3(0.0, 0.55, 0.0), 0.6, true);
        for (x, z) in [(-3.4, -6.0), (-3.4, -4.6), (3.4, 6.0), (3.4, 4.6)] {
            w.cask(v3(x, 0.0, z), 0.55, true);
        }

        // ---- Casas; la mitad norte es la sur girada
        let houses: [([f32; 4], u8, Kind, &[Side]); 8] = [
            ([-30.0, -19.0, -11.0, 3.0], 2, Stairs, &[E, W]),
            ([-2.0, 17.0, -30.0, -19.5], 2, Open, &[N, S]),
            ([-31.0, -19.0, -31.0, -20.0], 2, Solid, &[E, N]),
            ([-31.0, -20.0, -48.0, -37.0], 2, Ruin, &[N, E]),
            ([-14.0, -3.0, -47.0, -37.0], 2, Solid, &[N, E]),
            ([3.0, 14.0, -47.0, -36.5], 2, Stairs, &[N, S]),
            ([20.0, 31.0, -46.0, -36.0], 1, Open, &[N, W]),
            ([23.0, 32.0, -30.0, -20.0], 2, Ruin, &[W, N]),
        ];
        for (k, (r, floors, kind, doors)) in houses.into_iter().enumerate() {
            w.house(r, floors, kind, doors);
            // Al otro lado, alguna ruina por una maciza: que no sea un espejo
            let kind = match k {
                2 => Ruin,
                7 => Solid,
                _ => kind,
            };
            let back: Vec<_> = doors.iter().copied().map(opposite).collect();
            w.house(turn(r), floors, kind, &back);
        }

        // ---- Viñas, tapias con pasos y setos en el borde
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        w.hedge(true, -62.5, 62.5, -51.5, &[(-50.0, 5.0), (-17.0, 4.0), (0.0, 6.0), (17.0, 4.0), (48.0, 5.0)]);
        w.hedge(true, -62.5, 62.5, 51.5, &[(-48.0, 5.0), (-17.0, 4.0), (0.0, 6.0), (17.0, 4.0), (50.0, 5.0)]);
        for s in [1.0f32, -1.0] {
            let gaps = [6.0f32, 25.0, 38.0, 55.0, 74.0, 88.0];
            w.wall(false, -47.0, 47.0, 34.6 * s, 0.4, 0.0, 1.55, gaps.iter().map(|&g| (if s > 0.0 { g } else { 94.0 - g }, 3.0, 0.0, 9.0)).collect(), Mat::Stone);
            for g in gaps {
                w.waypoints.push(v3(34.6 * s, 0.0, (g - 47.0) * s));
            }
        }
        let clear = [(-49.0f32, 0.0f32, 4.6f32), (49.0, 0.0, 4.6), (-44.0, -27.0, 2.6), (44.0, 27.0, 2.6), (53.0, -24.0, 2.8), (-53.0, 24.0, 2.8)];
        // Al oeste, hileras a lo largo; al este, atravesadas
        w.vines(false, (0..8).map(|k| -60.4 + k as f32 * 3.1), &[(-47.0, -36.0), (-32.5, -20.0), (-16.5, -4.0), (0.0, 12.5), (16.0, 28.5), (32.0, 47.0)], &clear);
        w.vines(true, (0..29).map(|k| -46.0 + k as f32 * 3.28), &[(37.6, 47.0), (50.0, 60.6)], &clear);
        // Cabañas de viñador, redondas, de piedra
        for s in [1.0f32, -1.0] {
            let c = v3(-49.0 * s, 0.0, 0.0);
            w.add_hidden(c - v3(1.9, 0.0, 1.9), c + v3(1.9, 3.4, 1.9), Mat::Stone);
            w.add_hidden(c + v3(-1.1, 3.4, -1.1), c + v3(1.1, 4.8, 1.1), Mat::Roof);
            w.props.push(Prop::Hut(c));
            w.sandbags(v3(-44.0 * s - 1.5, 0.0, -27.0 * s - 0.4), v3(-44.0 * s + 1.5, 1.05, -27.0 * s + 0.4));
            let side = if s > 0.0 { 0u8 } else { 1 };
            for (x, z, mounted) in [(-44.0f32, -27.0f32, true), (-14.8, -12.5, true)] {
                if x > -20.0 {
                    w.sandbags(v3(x * s - 1.5, 0.0, z * s - 0.4), v3(x * s + 1.5, 1.05, z * s + 0.4));
                }
                if mounted {
                    w.turrets.push(Turret { pos: v3(x * s, 1.17, z * s), stand: v3(x * s, 0.0, z * s - s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
                }
            }
            let cart = v3(53.0 * s, 0.0, -24.0 * s);
            w.add_hidden(cart + v3(-1.1, 0.0, -0.65), cart + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(cart));

            for (x, z, along) in [(-6.0, -33.0, true), (18.0, -17.0, true), (9.0, -13.0, true), (-17.0, -34.0, false), (18.5, -33.0, true), (-32.6, -16.0, true), (8.0, -54.5, true), (-10.0, -54.5, true), (-16.5, 4.0, false), (40.0, -55.0, true)] {
                let (hx, hz) = if along { (1.5, 0.4) } else { (0.4, 1.5) };
                w.sandbags(v3(x * s - hx, 0.0, z * s - hz), v3(x * s + hx, 1.05, z * s + hz));
            }
            for (x, z, r) in [(-17.6, -8.0, 0.55), (-17.6, -6.6, 0.55), (-4.0, -17.8, 0.6), (17.8, -14.0, 0.5), (-32.5, -4.0, 0.55), (1.0, -35.0, 0.6), (32.5, -33.0, 0.5), (-16.0, -45.0, 0.6)] {
                w.cask(v3(x * s, 0.0, z * s), r, (x as i32) % 2 == 0);
            }
            for (x, z, l) in [(-12.5, -15.5, 0.0), (-13.4, -15.5, 0.0), (-13.0, -15.5, 1.0), (19.0, -23.0, 0.0), (-1.0, -34.0, 0.0), (17.0, -44.0, 0.0), (-33.0, -39.0, 0.0), (30.0, -50.0, 0.0), (-26.0, -55.0, 0.0), (5.0, -16.5, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-16.5, -18.0), (18.8, -18.4), (-1.5, -32.5), (17.5, -49.0), (-32.4, -34.0)] {
                w.add_hidden(v3(x * s - 0.09, 0.0, z * s - 0.09), v3(x * s + 0.09, 3.6, z * s + 0.09), Mat::Metal);
                w.props.push(Prop::Lamp(v3(x * s, 0.0, z * s)));
            }
            for (x, z, r, h) in [(-18.0, -39.5, 1.5, 0.7), (21.3, -24.5, 1.5, 0.7)] {
                w.rubble(v3(x * s, 0.0, z * s), r, h);
            }
            for (x, z) in [(10.5, -9.5), (-10.5, -9.8), (-34.0, -56.5), (24.0, -57.5), (-55.0, -57.0), (55.0, -56.0), (-12.0, -57.8), (0.5, -44.0), (33.0, -18.0)] {
                w.tree(x * s, z * s);
            }
        }
        w.tank(v3(18.0, 0.0, 33.5));
        w.sign(v3(-3.0, 2.95, -42.0), V3::X, 1, 3.0);
        w.sign(v3(7.5, 3.0, -19.5), V3::Z, 2, 3.4);
        w.sign(v3(-7.5, 3.0, 19.5), -V3::Z, 3, 3.0);
        w.sign(v3(-19.0, 1.7, -8.0), V3::X, 5, 0.8);

        w.fires = vec![(v3(18.0, 1.8, 34.5), 0.55), (v3(-26.0, 2.4, -42.0), 0.9), (v3(100.0, 4.0, 110.0), 2.6), (v3(-130.0, 4.0, 20.0), 2.2)];
        for x in [-58.0f32, -46.0, -39.0, -29.0, -20.0, -5.0, 5.0, 15.0, 29.0, 35.0, 46.0, 58.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.8));
            w.axis_spawns.push(v3(-x, 0.0, 60.8));
        }
        w.finish();
        w
    }
}
