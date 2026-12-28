//! Leningrado, otoño de 1941: una avenida con tranvías parados y, a los dos lados,
//! manzanas de pisos con patios interiores que se comunican por las casas, por los
//! callejones y por refugios bajo tierra. El mapa más cerrado: subfusiles y zombis.
//! El plano es nuestro: no sigue el de ningún otro juego.

use crate::math::*;
use crate::tunez::DEN_Y;
use crate::world::*;

/// Fachadas pastel (ver `House::seed`)
const NEVA: u64 = 16;
/// Media anchura de la avenida y de la calle que la cruza
pub const AVENUE: f32 = 8.6;
pub const CROSS: f32 = 5.0;
/// Patios y plaza con tierra y hierba, de la mitad sur
pub const YARDS: [[f32; 4]; 2] = [[-44.0, -18.0, -36.0, -20.0], [18.0, 46.0, -35.0, -20.0]];

impl World {
    pub fn leningrad() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World::blank(LENINGRAD, [v3(-30.5, 0.0, 34.0), v3(30.5, 0.0, -34.0)]);

        // ---- Refugios bajo el patio del suroeste y el del noreste
        let mut rooms = Vec::new();
        for s in [1.0f32, -1.0] {
            for (r, roof) in [([-42.0f32, -20.0, -32.0, -28.0], true), ([-42.0, -39.0, -28.0, -22.0], false), ([-23.0, -20.0, -28.0, -22.0], false)] {
                rooms.push((if s > 0.0 { r } else { crate::tunez::turn(r) }, roof));
            }
        }
        w.dig(&rooms, Mat::Stone);
        for s in [1.0f32, -1.0] {
            for (x0, x1) in [(-41.5f32, -39.5f32), (-22.5, -20.5)] {
                let (a, b) = (x0 * s, x1 * s);
                w.dig_steps(a.min(b), a.max(b), -26.9 * s, s, 0.46);
                for x in [x0 - 0.25, x1 + 0.25] {
                    let (a, b) = (-28.0 * s, -22.0 * s);
                    w.wall(false, a.min(b), a.max(b), x * s, 0.5, 0.0, 0.8, vec![], Mat::Stone);
                }
                w.wall(true, a.min(b) - 0.5, a.max(b) + 0.5, -27.75 * s, 0.5, 0.0, 0.8, vec![], Mat::Stone);
            }
            for x in [-40.5f32, -36.0, -31.0, -26.0, -21.5] {
                w.waypoints.push(v3(x * s, DEN_Y, -30.0 * s));
            }
            // Techo de tablones apuntalado
            w.add(v3(-41.5 * s, -0.53, -31.5 * s), v3(-20.5 * s, -0.45, -28.5 * s), Mat::Wood);
            for x in [-35.0f32, -27.0] {
                w.add(v3(x * s - 0.1, DEN_Y, -28.7 * s), v3(x * s + 0.1, -0.53, -28.5 * s), Mat::Wood);
            }
            // Bocas de los refugios: se entra por el paso entre el pretil y las casas
            for x in [-43.6f32, -40.5, -37.6, -31.0, -24.8, -21.5, -18.4] {
                w.waypoints.push(v3(x * s, 0.0, -21.0 * s));
            }
            // Bancos y literas contra la pared
            for x in [-37.5f32, -33.5, -28.5, -24.8] {
                w.add(v3(x * s - 0.95, DEN_Y, -31.45 * s), v3(x * s + 0.95, DEN_Y + 0.45, -30.9 * s), Mat::Wood);
            }
        }

        // ---- Manzanas; la mitad norte es la sur girada
        w.lots(
            &[
                // Frente a la avenida, al oeste
                ([-57.0, -46.0, -20.0, -9.0], 4, Solid, &[N, E]),
                ([-42.0, -30.0, -20.0, -9.0], 3, Stairs, &[N, S]),
                ([-30.0, -19.0, -20.0, -9.0], 4, Solid, &[N]),
                ([-16.0, -6.0, -20.0, -9.0], 3, Open, &[N, W]),
                // El resto del patio
                ([-16.0, -6.0, -35.0, -23.5], 4, Solid, &[E, W]),
                ([-57.0, -46.0, -35.0, -23.5], 3, Open, &[W, E]),
                ([-57.0, -45.0, -50.0, -38.5], 3, Ruin, &[N, E]),
                ([-41.5, -30.0, -50.0, -38.5], 4, Solid, &[N, S]),
                ([-30.0, -18.5, -50.0, -38.5], 3, Stairs, &[N, S]),
                ([-16.0, -6.0, -50.0, -38.5], 3, Ruin, &[E, N]),
                // Al este, la plaza bombardeada
                ([6.0, 17.0, -20.0, -9.0], 3, Ruin, &[N, W]),
                ([17.0, 29.0, -20.0, -9.0], 4, Solid, &[N, S]),
                ([32.5, 45.0, -20.0, -9.0], 3, Open, &[N, S]),
                ([48.0, 58.0, -21.0, -9.0], 4, Solid, &[W, N]),
                ([48.0, 58.0, -36.0, -24.5], 3, Stairs, &[W, S]),
                ([6.0, 16.0, -35.0, -23.5], 3, Stairs, &[W, E]),
                ([6.0, 17.0, -50.0, -38.5], 4, Solid, &[W, N]),
                ([20.5, 32.0, -50.0, -38.5], 3, Open, &[N, S]),
                ([32.0, 44.0, -50.0, -38.5], 4, Solid, &[N]),
                ([48.0, 58.0, -50.0, -39.5], 3, Ruin, &[W, N]),
            ],
            NEVA,
            &[(6, Solid), (10, Solid), (18, Ruin)],
        );
        w.backdrop(3..6, NEVA, |side, q| matches!(side, W | E) && q.abs() < 6.0);

        // ---- La avenida: raíles, tranvías, postes y catenaria
        for z in [-3.75f32, -2.25, 2.25, 3.75] {
            w.cloth(v3(-76.0, 0.0, z - 0.05), v3(76.0, 0.035, z + 0.05), [0.34, 0.33, 0.35]);
        }
        for s in [1.0f32, -1.0] {
            w.tram(v3(-17.0 * s, 0.0, -3.0 * s), if s > 0.0 { [0.66, 0.20, 0.16] } else { [0.20, 0.36, 0.52] });
            w.tram(v3(39.0 * s, 0.0, -3.0 * s), if s > 0.0 { [0.20, 0.36, 0.52] } else { [0.66, 0.20, 0.16] });
            w.rod(v3(-76.0, 5.4, 3.0 * s), v3(76.0, 5.4, 3.0 * s), 0.02, [0.16, 0.16, 0.18]);
            for x in [-52.0f32, -32.0, -8.0, 8.0, 30.0, 52.0] {
                let p = v3(x, 0.0, 7.9 * s);
                w.add_hidden(p - v3(0.12, 0.0, 0.12), p + v3(0.12, 6.2, 0.12), Mat::Metal);
                w.rod(p, p + V3::UP * 6.4, 0.1, [0.22, 0.28, 0.26]);
                w.rod(p + V3::UP * 5.7, v3(x, 5.5, 0.0), 0.025, [0.16, 0.16, 0.18]);
            }
            // Barricadas y erizos
            w.nest(-3.0 * s, -10.5 * s, (s < 0.0) as u8);
            w.nest(30.8 * s, -10.8 * s, (s < 0.0) as u8);
            for (x, z, along) in [(-26.0, -1.0, false), (3.0, -7.4, true), (-36.0, -6.6, true), (22.0, -6.6, true), (-46.0, -2.0, false), (12.0, -1.2, false), (50.0, -6.8, true), (0.0, -30.0, true), (3.0, -44.0, true), (-3.2, -22.0, true), (24.0, -36.6, true), (-44.0, -36.8, true), (31.0, -21.6, true), (46.4, -37.8, true), (-60.5, -30.0, true), (60.5, -30.0, true), (-24.0, -53.0, true), (26.0, -53.0, true)] {
                w.bags(x * s, z * s, along);
            }
            for (x, z) in [(-9.0, 0.4), (6.0, -4.0), (-34.0, -1.8), (26.0, -3.4), (-55.0, -5.0), (0.0, -14.8), (0.0, -37.0), (45.6, -23.0), (-17.4, -36.8)] {
                w.hedgehog(v3(x * s, 0.0, z * s));
            }
            // Leña apilada, cajas y bidones en los patios
            for (x, z, along) in [(-38.0, -34.6, true), (-45.2, -31.0, false), (21.0, -34.0, true), (47.2, -30.0, false)] {
                let (hx, hz) = if along { (1.3, 0.4) } else { (0.4, 1.3) };
                let c = v3(x * s, 0.0, z * s);
                w.add_hidden(c - v3(hx, 0.0, hz), c + v3(hx, 1.1, hz), Mat::Bark);
                for k in 0..5 {
                    for j in 0..(6 - k % 2) {
                        let q = -1.05 + 0.4 * j as f32 + 0.2 * (k % 2) as f32;
                        let o = c + if along { v3(q, 0.13 + 0.22 * k as f32, 0.0) } else { v3(0.0, 0.13 + 0.22 * k as f32, q) };
                        let d = if along { V3::Z * hz } else { V3::X * hx };
                        w.rod(o - d, o + d, 0.12, [0.56, 0.42, 0.28]);
                    }
                }
            }
            for (x, z, l) in [(-28.0, -23.4, 0.0), (-27.1, -23.4, 0.0), (-17.0, -29.0, 0.0), (28.0, -21.2, 0.0), (28.0, -22.1, 0.0), (28.0, -21.6, 1.0), (36.0, -33.6, 0.0), (18.4, -26.0, 0.0), (-44.4, -10.4, 0.0), (47.0, -10.4, 0.0), (-3.8, -46.0, 0.0), (4.2, -52.6, 0.0), (-43.2, -47.0, 0.0), (45.4, -46.0, 0.0), (19.0, -47.0, 0.0), (-60.6, -46.0, 0.0), (60.4, -16.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-19.4, -22.0), (-43.8, -20.8), (38.0, -22.0), (4.4, -20.8), (-4.4, -36.0), (30.6, -37.2), (18.6, -10.4), (-59.8, -12.0)] {
                w.barrel(x * s, z * s);
            }
            for (x, z, r, h) in [(18.6, -29.0, 1.6, 0.7), (9.0, -7.6, 1.4, 0.6), (-43.6, -41.5, 1.4, 0.7), (46.0, -44.0, 1.5, 0.7), (-3.6, -40.6, 1.2, 0.5)] {
                w.rubble(v3(x * s, 0.0, z * s), r, h);
            }
            for (x, z) in [(-31.0, -25.0), (-35.5, -24.2), (-26.5, -34.6), (24.0, -30.6), (33.0, -26.0), (41.0, -31.6), (38.0, -24.6), (-43.0, -56.0), (12.0, -56.0), (36.0, -56.6)] {
                w.tree(x * s, z * s);
            }
            for (x, z) in [(-4.6, -21.8), (4.6, -36.6), (-17.8, -8.0), (31.0, -8.0), (-59.0, -21.0), (59.4, -37.0)] {
                w.street_lamp(x * s, z * s);
            }
        }
        w.tank(v3(-2.0, 0.0, 28.0));
        w.fires = vec![(v3(11.5, 3.0, -14.0), 0.9), (v3(-52.0, 3.0, -44.0), 0.8), (v3(-2.0, 1.8, 29.0), 0.55), (v3(-110.0, 4.0, 60.0), 2.8), (v3(80.0, 4.0, 130.0), 2.8), (v3(130.0, 4.0, -50.0), 2.6), (v3(-60.0, 4.0, -140.0), 2.6)];
        w.spawns([-58.5, -48.0, -38.0, -28.0, -17.0, -7.0, 0.0, 7.0, 18.0, 30.0, 46.0, 58.5]);
        w.finish();
        w
    }
}
