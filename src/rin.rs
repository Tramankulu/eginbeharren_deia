//! Un pueblo a orillas del Rin, marzo de 1945: casas de entramado de madera
//! apretadas entre la muralla y el río, con viñas al otro lado de la puerta. Por el
//! este se puede vadear la orilla, entre barcazas y al pie de un puente volado.
//! El pueblo y su plano son inventados: no siguen los de ningún otro juego.

use crate::math::*;
use crate::piezas::Lot;
use crate::world::*;

/// Fondo del vado, nivel del agua y dónde empieza la orilla
pub const BED: f32 = -1.2;
pub const WATER: f32 = -0.62;
pub const BANK: f32 = 47.0;
/// Muralla (X) y plaza del mercado
pub const RAMPART: f32 = -41.0;
pub const SQUARE: [f32; 4] = [-22.0, 13.0, -13.5, 13.5];
/// Entramado (ver `House::seed`)
const TIMBER: u64 = 8;

impl World {
    /// Torre redonda de la muralla, maciza, con su capirote.
    fn turret_tower(&mut self, x: f32, z: f32) {
        let c = v3(x, 0.0, z);
        for (a, b) in [(2.5f32, 1.1f32), (1.1, 2.5), (1.9, 1.9)] {
            self.add_hidden(c - v3(a, 0.0, b), c + v3(a, 8.4, b), Mat::Stone);
        }
        self.add_hidden(c + v3(-1.6, 8.4, -1.6), c + v3(1.6, 11.0, 1.6), Mat::Roof);
        self.props.push(Prop::Spire { c, r: 2.6, h: 8.4, top: 5.6 });
    }

    pub fn rhine() -> World {
        use Kind::*;
        use Side::*;
        let mut w = World::blank(RHINE, [v3(-12.0, 0.0, 9.0), v3(9.0, 0.0, -9.6)]);
        w.flag_bases = [v3(20.0, 0.0, -57.5), v3(20.0, 0.0, 57.5)];

        // ---- El río y su orilla en escalones, de lado a lado
        w.pits.push(Aabb::new(v3(BANK, BED, -76.0), v3(76.0, 0.0, 76.0)));
        for k in 0..4 {
            let x = BANK + 0.55 * k as f32;
            w.add(v3(x, BED, -64.0), v3(x + 0.55, BED * (k + 1) as f32 / 5.0, 64.0), Mat::Stone);
        }
        for j in -12..=12 {
            let z = j as f32 * 4.8;
            w.waypoints.extend([v3(BANK - 1.2, 0.0, z), v3(BANK + 3.4, BED, z), v3(55.0, BED, z), v3(59.0, BED, z), v3(62.3, BED, z)]);
        }
        // El puente volado: el estribo, dos pilas y un trozo de tablero caído
        w.add(v3(43.5, 0.0, -3.2), v3(56.0, 0.32, 3.2), Mat::Ashlar);
        for z in [-3.2f32, 2.8] {
            w.add(v3(43.5, 0.32, z), v3(54.6, 1.2, z + 0.4), Mat::Ashlar);
        }
        w.add(v3(50.0, BED, -2.8), v3(52.4, 0.0, 2.8), Mat::Ashlar);
        w.add(v3(61.0, BED, -2.8), v3(63.6, 1.6, 2.8), Mat::Ashlar);
        w.rubble(v3(57.6, BED, 0.0), 2.6, 1.5);
        w.waypoints.extend([v3(42.4, 0.0, 0.0), v3(45.5, 0.32, 0.0), v3(49.5, 0.32, 0.0), v3(53.0, 0.32, 0.0), v3(55.2, 0.32, 0.0), v3(57.6, BED + 1.5, 0.0)]);
        // Al otro lado, lo que queda en pie
        for x in [84.0f32, 104.0, 124.0] {
            w.props.push(Prop::Pier(Aabb::new(v3(x - 1.6, BED - 1.0, -2.8), v3(x + 1.6, 1.9, 2.8))));
        }

        // ---- Casas: la mitad norte es la sur en un espejo de río
        let houses: [Lot; 14] = [
            ([30.5, 41.0, -19.5, -8.0], 3, Stairs, &[E, W]),
            ([30.5, 41.0, -34.0, -22.5], 3, Solid, &[W, E]),
            ([30.5, 41.0, -51.0, -39.0], 2, Open, &[W, E]),
            ([14.0, 25.0, -25.0, -14.5], 3, Solid, &[N, W, E]),
            ([14.0, 25.0, -38.5, -28.5], 2, Stairs, &[W, E]),
            ([14.0, 25.0, -52.0, -42.0], 2, Ruin, &[E, N]),
            ([-3.0, 9.0, -26.0, -15.5], 3, Open, &[N, S]),
            ([-3.0, 9.0, -41.0, -30.0], 3, Solid, &[N, S]),
            ([-3.0, 9.0, -54.0, -44.5], 2, Stairs, &[N, E]),
            ([-19.0, -8.0, -27.0, -15.5], 2, Stairs, &[N, E]),
            ([-19.0, -8.0, -42.0, -31.0], 3, Ruin, &[E, S]),
            ([-19.0, -8.0, -54.0, -45.0], 2, Solid, &[N, E]),
            ([-36.5, -25.0, -30.0, -18.0], 2, Open, &[E, W]),
            ([-36.5, -25.0, -47.0, -35.0], 3, Solid, &[E, N]),
        ];
        for (k, &(r, floors, kind, doors)) in houses.iter().enumerate() {
            // Las ruinas ya no enseñan vigas: solo piedra
            w.house_styled(r, floors, kind, doors, TIMBER);
            let back: Vec<Side> = doors.iter().map(|&d| if d.along_x() { crate::tunez::opposite(d) } else { d }).collect();
            let kind = match k {
                5 => Solid,
                11 => Ruin,
                13 => Stairs,
                _ => kind,
            };
            w.house_styled([r[0], r[1], -r[3], -r[2]], floors, kind, &back, TIMBER);
        }
        // Ayuntamiento, cerrando la plaza por el oeste
        w.house_styled([-36.5, -25.0, -7.0, 7.0], 3, Open, &[E, W], TIMBER);

        // ---- Muralla con la puerta, dos portillos y torres; delante, las viñas
        let holes = [18.0f32, 34.5, 64.0, 93.5, 110.0];
        w.wall(false, -64.0, 64.0, RAMPART, 1.0, 0.0, 4.2, holes.iter().map(|&h| (h, if h == 64.0 { 3.4 } else { 2.4 }, 0.0, 9.0)).collect(), Mat::Stone);
        for h in holes {
            w.waypoints.extend([-1.4f32, 0.0, 1.4].map(|d| v3(RAMPART + d, 0.0, h - 64.0)));
        }
        let mut z = -63.0;
        while z < 63.0 {
            if !holes.iter().any(|h| (h - 64.0 - z - 0.5).abs() < 2.6) {
                w.add(v3(RAMPART - 0.5, 4.2, z), v3(RAMPART + 0.5, 4.9, z + 1.0), Mat::Stone);
            }
            z += 2.0;
        }
        for s in [-1.0f32, 1.0] {
            // La torre de la puerta: dos machones y el cuerpo por encima del paso
            w.add(v3(RAMPART - 2.4, 0.0, 1.7 * s), v3(RAMPART + 2.4, 4.0, 3.9 * s), Mat::Stone);
            w.turret_tower(RAMPART, 22.0 * s);
            w.turret_tower(RAMPART, 39.0 * s);
        }
        w.add(v3(RAMPART - 2.4, 4.0, -3.9), v3(RAMPART + 2.4, 11.0, 3.9), Mat::Stone);
        let cap = House { x0: RAMPART - 2.6, x1: RAMPART + 2.6, z0: -4.1, z1: 4.1, floors: 0, kind: Solid, doors: vec![], mat: Mat::Stone, seed: 8 << 32, tall: 11.0 };
        w.roof(&cap);
        w.props.push(Prop::Nave(cap));
        w.vines(false, (0..6).map(|k| -61.4 + k as f32 * 3.2), &[(-55.0, -44.0), (-41.0, -31.0), (-27.0, -15.0), (-11.0, -3.5), (3.5, 11.0), (15.0, 27.0), (31.0, 41.0), (44.0, 55.0)], &[]);

        // ---- La plaza: fuente, tilo y puestos
        let f = v3(-5.0, 0.0, 0.0);
        for (a, b) in [((-1.6, -1.6), (1.6, -1.25)), ((-1.6, 1.25), (1.6, 1.6)), ((-1.6, -1.25), (-1.25, 1.25)), ((1.25, -1.25), (1.6, 1.25))] {
            w.add(f + v3(a.0, 0.0, a.1), f + v3(b.0, 0.8, b.1), Mat::Ashlar);
        }
        w.add(f + v3(-1.25, 0.0, -1.25), f + v3(1.25, 0.4, 1.25), Mat::Stone);
        w.add(f + v3(-0.25, 0.4, -0.25), f + v3(0.25, 2.2, 0.25), Mat::Ashlar);
        w.rod(f + V3::UP * 2.2, f + V3::UP * 2.9, 0.16, [0.34, 0.46, 0.42]);
        for s in [-1.0f32, 1.0] {
            for (x, z, tone) in [(-18.0f32, 10.6f32, Tone::Lime), (9.6, 11.0, Tone::Lime), (27.8, 25.0, Tone::Dark), (-22.0, 33.0, Tone::Lime), (43.6, 32.0, Tone::Lime), (43.8, 47.0, Tone::Lime), (43.6, 14.6, Tone::Lime), (-31.0, 53.0, Tone::Dark), (27.6, 56.0, Tone::Dark)] {
                let p = v3(x, 0.0, z * s);
                w.add_hidden(p - v3(0.25, 0.0, 0.25), p + v3(0.25, 3.6, 0.25), Mat::Bark);
                w.props.push(Prop::Leafy { pos: p, size: 0.9 + 0.3 * hash3(p), tone });
            }
            // Barcazas varadas y barcas
            w.boat(v3(55.6, BED, 22.0 * s), 5.4, 1.9, 1.75, [0.30, 0.34, 0.30]);
            w.boat(v3(60.4, BED, 41.0 * s), 2.6, 1.0, 1.15, [0.52, 0.38, 0.24]);
            w.boat(v3(53.6, BED, 10.0 * s), 2.4, 0.85, 1.05, [0.42, 0.30, 0.22]);
            for x in [44.8f32, 45.9] {
                w.barrel(x, 26.0 * s);
            }
            w.sandbags(v3(-22.4, 0.0, 12.0 * s - 0.4), v3(-19.4, 1.05, 12.0 * s + 0.4));
            let side = (s > 0.0) as u8;
            // Nidos: uno en la plaza y otro en el paseo del río
            w.nest(11.2, 13.4 * s, side);
            w.nest(43.6, 37.6 * s, side);
            for (x, z, along) in [(-12.6, 4.4, true), (2.4, 6.0, true), (27.6, 11.0, true), (27.8, 21.0, true), (11.4, 28.0, true), (27.8, 40.6, true), (-5.6, 29.0, true), (-22.0, 24.0, true), (-22.0, 43.0, true), (43.4, 21.0, true), (19.5, 5.0, false), (36.0, 5.2, true), (45.0, 52.0, true), (4.0, 57.5, true), (-34.0, 57.6, true), (32.0, 57.5, true), (-46.0, 1.8, true), (-52.0, 29.0, true), (-52.0, 13.0, true)] {
                w.bags(x, z * s, along);
            }
            for (x, z, l) in [(-23.6, 16.0, 0.0), (-23.6, 16.9, 0.0), (-23.6, 16.4, 1.0), (10.6, 22.0, 0.0), (26.4, 17.0, 0.0), (29.0, 28.0, 0.0), (29.0, 28.9, 0.0), (12.4, 44.0, 0.0), (-6.4, 36.0, 0.0), (-6.4, 48.0, 0.0), (28.6, 47.0, 0.0), (42.6, 24.6, 0.0), (-38.4, 26.0, 0.0), (-38.6, 45.0, 0.0), (21.0, 3.0, 0.0), (21.9, 3.0, 0.0), (-46.6, 25.0, 0.0)] {
                w.crate_at(x, z * s, l);
            }
            for (x, z, r) in [(-20.6, 19.0, 0.6), (-20.6, 20.5, 0.6), (12.2, 19.0, 0.55), (-38.6, 13.4, 0.6), (-38.6, 14.9, 0.6), (26.8, 31.6, 0.55)] {
                w.cask(v3(x, 0.0, z * s), r, false);
            }
            for (x, z, r, h) in [(12.0, 47.6, 1.2, 0.6), (-6.2, 40.6, 1.2, 0.6), (43.0, 5.2, 1.3, 0.6)] {
                w.rubble(v3(x, 0.0, z * s), r, h);
            }
            for (x, z) in [(-21.0, 14.4), (12.6, 14.2), (26.2, 27.0), (-6.0, 43.0), (42.4, 9.0), (42.4, 44.0)] {
                w.street_lamp(x, z * s);
            }
            for (x, z) in [(20.6, 9.4), (-21.4, 37.4), (27.4, 34.0), (-39.0, 5.0)] {
                w.hedgehog(v3(x, 0.0, z * s));
            }
        }
        w.hay_cart(3.4, -4.2);
        w.hay_cart(-15.6, 3.0);
        w.tank(v3(23.8, 0.0, -1.0));
        // Telón: más pueblo por el norte y el sur, y laderas por el oeste
        w.backdrop(2..4, TIMBER, |side, q| matches!(side, W | E) || !(-36.0..46.0).contains(&q));
        w.fires = vec![(v3(23.8, 1.8, 0.0), 0.55), (v3(19.5, 3.0, -47.0), 0.9), (v3(-13.5, 3.0, 36.0), 0.8), (v3(-90.0, 4.0, 90.0), 2.4), (v3(60.0, 4.0, 150.0), 2.6), (v3(20.0, 4.0, -140.0), 2.4)];
        for x in [-58.0f32, -49.0, -38.0, -28.0, -21.0, -11.0, -1.0, 9.5, 17.0, 23.0, 35.0, 43.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.6));
            w.axis_spawns.push(v3(x, 0.0, 60.6));
        }
        w.finish();
        w
    }
}
