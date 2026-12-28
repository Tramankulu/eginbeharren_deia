//! Villers-Bocage, junio de 1944: una calle mayor ancha y recta, cortada por una
//! columna de tanques quemados, con su plaza en medio; a un lado, huertos de
//! manzanos entre setos, y al otro, corrales y patios. Por la calle se tira de
//! lejos; por detrás se rodea.
//! El sitio es real; el plano es nuestro y no sigue el de ningún otro juego.

use crate::math::*;
use crate::world::*;

/// Calle mayor (medio ancho) y plaza
pub const STREET: f32 = 6.4;
pub const SQUARE: [f32; 4] = [-20.0, 20.0, -13.5, 13.5];
/// Callejones entre la calle y los huertos (Z)
pub const ALLEYS: [f32; 4] = [-39.0, -14.0, 14.0, 39.0];

impl World {
    pub fn villers() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World::blank(VILLERS, [v3(-15.0, 0.0, 8.0), v3(15.0, 0.0, -8.0)]);
        w.lots(
            &[
                // Al oeste de la calle
                ([-18.0, -6.6, -55.0, -41.5], 3, Solid, &[E]),
                ([-18.0, -6.6, -37.0, -26.5], 3, Stairs, &[E, W]),
                ([-18.0, -6.6, -26.5, -15.5], 2, Solid, &[E, N]),
                // Al este
                ([6.6, 18.0, -54.0, -41.0], 2, Open, &[W, E]),
                ([6.6, 18.0, -37.5, -27.5], 3, Ruin, &[W, E]),
                ([6.6, 18.0, -27.5, -15.5], 3, Open, &[W, N]),
                // Cierran la plaza: el ayuntamiento y, enfrente, el hotel
                ([-33.0, -20.5, -7.5, 7.5], 3, Stairs, &[E, W]),
                // Por detrás
                ([-46.0, -35.0, -37.0, -26.5], 2, Stairs, &[E, N]),
                ([28.0, 39.0, -39.0, -28.0], 2, Stairs, &[W, N]),
                ([43.0, 54.0, -26.0, -15.5], 1, Open, &[W, N]),
                ([26.0, 37.0, -22.0, -12.0], 2, Solid, &[W, S]),
                ([42.0, 54.0, -51.0, -40.0], 2, Ruin, &[W, N]),
            ],
            0,
            &[(4, Solid), (11, Open)],
        );

        // ---- La columna: carros quemados en fila, a un lado y a otro de la calle
        for (x, z) in [(-1.2f32, -45.0f32), (2.2, -33.5), (-2.4, -22.0), (3.4, -4.5), (-3.4, 6.0), (2.4, 21.0), (-2.0, 34.0), (1.4, 46.0)] {
            w.tank(v3(x, 0.0, z));
        }

        // ---- Setos: el borde, y los huertos y corrales de cada lado
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        for s in [1.0f32, -1.0] {
            let at = |a: f32, b: f32| if s > 0.0 { (a, b) } else { (-b, -a) };
            let g = |l: &[(f32, f32)]| -> Vec<(f32, f32)> { let mut v: Vec<_> = l.iter().map(|q| (q.0 * s, q.1)).collect(); v.sort_by(|a, b| a.0.total_cmp(&b.0)); v };
            let (a, b) = at(-62.5, -23.0);
            w.hedge(true, a, b, -46.0 * s, &g(&[(-55.0, 4.0), (-41.0, 4.0), (-28.0, 4.0)]));
            w.hedge(true, a, b, -20.0 * s, &g(&[(-52.0, 4.0), (-29.0, 4.0)]));
            let (a, b) = at(-45.0, -21.0);
            w.hedge(false, a, b, -50.0 * s, &g(&[(-32.0, 4.0)]));
            let (a, b) = at(-19.0, 14.4);
            w.hedge(false, a, b, -47.0 * s, &g(&[(-8.0, 4.0), (8.0, 4.0)]));
            // Tapias de los patios del otro lado
            let (a, b) = at(-55.0, -11.0);
            let m = |q: f32| if s > 0.0 { q + 55.0 } else { -q - 11.0 };
            w.wall(false, a, b, 22.6 * s, 0.4, 0.0, 1.9, vec![(m(-47.0), 2.6, 0.0, 9.0), (m(-33.0), 2.6, 0.0, 9.0), (m(-18.0), 2.6, 0.0, 9.0)], Mat::Stone);
            for q in [-47.0f32, -33.0, -18.0] {
                w.waypoints.push(v3(22.6 * s, 0.0, q * s));
            }
            let (a, b) = at(23.0, 61.0);
            let m = |q: f32| if s > 0.0 { q - 23.0 } else { 61.0 - q };
            w.wall(true, a, b, -26.8 * s, 0.4, 0.0, 1.5, vec![(m(26.0), 2.6, 0.0, 9.0), (m(41.0), 2.6, 0.0, 9.0), (m(57.0), 2.6, 0.0, 9.0)], Mat::Stone);
            for q in [26.0f32, 41.0, 57.0] {
                w.waypoints.push(v3(q * s, 0.0, -26.8 * s));
            }

            // Manzanos en cuadrícula
            for (i, x) in [-60.0f32, -55.4, -45.4, -40.6, -35.8].into_iter().enumerate() {
                for (j, z) in [-58.0f32, -52.6, -41.4, -23.8, -15.6, -10.6, -5.4].into_iter().enumerate() {
                    let on_house = (-47.0..-34.0).contains(&x) && (-38.0..-25.0).contains(&z);
                    if (i + 2 * j) % 3 == 0 || on_house {
                        continue;
                    }
                    let p = v3(x * s, 0.0, z * s);
                    w.add_hidden(p - v3(0.2, 0.0, 0.2), p + v3(0.2, 3.0, 0.2), Mat::Bark);
                    w.props.push(Prop::Leafy { pos: p, size: 0.72 + 0.16 * hash3(p), tone: if (i + j) % 4 == 1 { Tone::Lime } else { Tone::Dark } });
                }
            }
            for (x, z) in [(24.6, -55.0), (57.0, -34.0), (33.0, -55.5), (57.6, -56.0), (40.0, -10.0), (57.0, -8.0)] {
                w.tree(x * s, z * s);
            }

            w.nest(-9.4 * s, -12.0 * s, (s < 0.0) as u8);
            w.nest(-28.6 * s, -22.6 * s, (s < 0.0) as u8);
            for (x, z, along) in [(4.6, -40.4, true), (-4.6, -39.4, true), (0.0, -14.0, true), (9.0, -13.0, true), (-20.6, -34.0, false), (31.0, -44.0, true), (48.0, -33.0, true), (24.8, -8.0, true), (40.0, -5.0, true), (56.0, -20.0, true), (-39.0, -12.6, true), (-56.0, -34.0, true), (-36.0, -52.0, true), (0.0, -55.4, true), (-24.4, -41.0, true)] {
                w.bags(x * s, z * s, along);
            }
            for (x, z, l) in [(-19.4, -23.0, 0.0), (-19.4, -23.9, 0.0), (-19.4, -23.4, 1.0), (19.6, -44.0, 0.0), (20.6, -30.0, 0.0), (26.0, -31.0, 0.0), (41.0, -20.0, 0.0), (5.4, -20.0, 0.0), (-5.4, -31.0, 0.0), (24.0, -10.4, 0.0), (12.6, -11.6, 0.0), (13.5, -11.6, 0.0), (-34.0, -4.0, 0.0), (38.0, -48.0, 0.0), (-47.6, -29.0, 0.0), (55.4, -44.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(5.2, -25.0), (-5.2, -36.0), (20.4, -38.6), (-19.6, -38.8), (40.6, -28.6), (25.0, -23.6), (18.8, -3.0), (55.4, -24.0)] {
                w.barrel(x * s, z * s);
            }
            for (x, z, r) in [(-56.0, -15.0, 1.9), (48.0, -56.0, 2.0)] {
                w.stack(x * s, z * s, r);
            }
            for (x, z) in [(25.0, -42.0), (-38.0, -23.0), (46.0, -9.0)] {
                w.add_hidden(v3(x * s - 0.6, 0.0, z * s - 0.6), v3(x * s + 0.6, 1.2, z * s + 0.6), Mat::Hay);
                w.props.push(Prop::Hay(v3(x * s, 0.0, z * s)));
            }
            w.hay_cart(-25.0 * s, -30.0 * s);
            w.hay_cart(40.0 * s, -12.4 * s);
            for (x, z, r, h) in [(4.8, -31.0, 1.4, 0.6), (20.0, -34.4, 1.4, 0.6), (40.8, -45.0, 1.3, 0.6)] {
                w.rubble(v3(x * s, 0.0, z * s), r, h);
            }
            for (x, z) in [(-5.8, -48.0), (5.8, -36.0), (-5.8, -17.0), (5.8, -17.0), (-19.0, -11.0), (19.0, -12.4)] {
                w.street_lamp(x * s, z * s);
            }
            // Rótulos de los comercios (los de Carentan no: esos llevan su nombre)
            w.sign(v3(-6.6 * s, 3.0, -31.6 * s), V3::X * s, 1, 3.2);
            w.sign(v3(6.6 * s, 3.0, -20.0 * s), -V3::X * s, 2, 3.4);
            w.sign(v3(-20.5 * s, 3.05, 0.0), V3::X * s, 3, 3.0);
        }
        w.fires = vec![(v3(2.2, 1.8, -32.5), 0.6), (v3(-3.4, 1.8, 7.0), 0.6), (v3(-2.0, 1.8, 35.0), 0.55), (v3(12.0, 3.0, -32.0), 0.9), (v3(-90.0, 4.0, 110.0), 2.4), (v3(130.0, 4.0, 60.0), 2.6)];
        w.spawns([-60.0, -50.0, -42.0, -33.0, -24.0, -13.0, -4.0, 4.0, 13.0, 29.0, 38.0, 60.0]);
        w.finish();
        w
    }
}
