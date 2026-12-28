//! Piezas que comparten varios mapas: parapetos, bidones, farolas, naves de
//! almacén, grúas, tranvías, erizos, barcas y el telón de casas del borde.

use crate::math::*;
use crate::tunez::{opposite, turn};
use crate::world::*;

/// Casa de una lista: planta, pisos, tipo y fachadas con puerta.
pub(crate) type Lot = ([f32; 4], u8, Kind, &'static [Side]);

const RUST: [f32; 3] = [0.46, 0.30, 0.22];

impl World {
    /// Un mapa vacío, de 128 m de lado, con las banderas a sur y norte.
    pub(crate) fn blank(map_id: u32, bomb_sites: [V3; 2]) -> World {
        World {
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
            bomb_sites,
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id,
            scene: None,
        }
    }

    /// Doce salidas por bando, a los dos extremos.
    pub(crate) fn spawns(&mut self, xs: [f32; 12]) {
        for x in xs {
            self.allied_spawns.push(v3(x, 0.0, -60.6));
            self.axis_spawns.push(v3(-x, 0.0, 60.6));
        }
    }

    /// Las casas de la mitad sur y las mismas, giradas, en la norte. `swap` cambia el tipo
    /// de alguna al otro lado: que no sea un espejo.
    pub(crate) fn lots(&mut self, lots: &[Lot], style: u64, swap: &[(usize, Kind)]) {
        for (k, &(r, floors, kind, doors)) in lots.iter().enumerate() {
            self.house_styled(r, floors, kind, doors, style);
            let kind = swap.iter().find(|s| s.0 == k).map_or(kind, |s| s.1);
            let back: Vec<_> = doors.iter().copied().map(opposite).collect();
            self.house_styled(turn(r), floors, kind, &back, style);
        }
    }

    pub(crate) fn bags(&mut self, x: f32, z: f32, along_x: bool) {
        let (hx, hz) = if along_x { (1.5, 0.4) } else { (0.4, 1.5) };
        self.sandbags(v3(x - hx, 0.0, z - hz), v3(x + hx, 1.05, z + hz));
    }

    pub(crate) fn barrel(&mut self, x: f32, z: f32) {
        self.add_hidden(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, 0.9, z + 0.3), Mat::Metal);
        self.props.push(Prop::Barrel(v3(x, 0.0, z)));
    }

    pub(crate) fn street_lamp(&mut self, x: f32, z: f32) {
        self.add_hidden(v3(x - 0.09, 0.0, z - 0.09), v3(x + 0.09, 3.6, z + 0.09), Mat::Metal);
        self.props.push(Prop::Lamp(v3(x, 0.0, z)));
    }

    pub(crate) fn hay_cart(&mut self, x: f32, z: f32) {
        let c = v3(x, 0.0, z);
        self.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
        self.props.push(Prop::Cart(c));
    }

    /// Erizo antitanque: tres vigas cruzadas. Cubre a quien se agacha.
    pub(crate) fn hedgehog(&mut self, c: V3) {
        self.add_hidden(c - v3(0.5, 0.0, 0.5), c + v3(0.5, 1.0, 0.5), Mat::Metal);
        let a = hash3(c) * 3.0;
        for k in 0..3 {
            let t = a + k as f32 * std::f32::consts::TAU / 3.0;
            let d = v3(t.cos() * 0.62, 0.62, t.sin() * 0.62);
            let m = c + V3::UP * 0.62;
            self.rod(m - d, m + d, 0.075, RUST);
        }
    }

    /// Nave de almacén de ladrillo, con la cumbrera en Z y portones en los hastiales; en `sides`,
    /// a qué altura de Z llevan otro los costados oeste y este.
    pub(crate) fn shed(&mut self, r: [f32; 4], sides: [Option<f32>; 2]) {
        let [x0, x1, z0, z1] = r;
        let (t, h, w) = (0.5, 4.6, x1 - x0);
        let gate = |q: f32| (q, 3.2, 0.0, 3.3);
        for z in [z0 + t / 2.0, z1 - t / 2.0] {
            self.wall(true, x0, x1, z, t, 0.0, h, vec![(1.7, 1.0, 1.2, 2.5), gate(w * 0.5), (w - 1.7, 1.0, 1.2, 2.5)], Mat::Stone);
        }
        let mid = (x0 + x1) * 0.5;
        for (x, side) in [(x0 + t / 2.0, sides[0]), (x1 - t / 2.0, sides[1])] {
            let ops = side.map(|z| gate(z - z0 - t)).into_iter().collect();
            self.wall(false, z0 + t, z1 - t, x, t, 0.0, h, ops, Mat::Stone);
            if let Some(z) = side {
                self.waypoints.extend([v3(x - 1.4, 0.0, z), v3(x, 0.0, z), v3(x + 1.4, 0.0, z)]);
            }
        }
        // Tirantes de lado a lado
        for z in [z0 + (z1 - z0) / 3.0, z0 + (z1 - z0) * 2.0 / 3.0] {
            self.add(v3(x0 + t, h - 0.35, z - 0.12), v3(x1 - t, h - 0.1, z + 0.12), Mat::Wood);
        }
        let nave = House { x0, x1, z0, z1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Stone, seed: 7, tall: h };
        self.roof(&nave);
        self.props.push(Prop::Nave(nave));
        for z in [z0 - 1.2, z0 + 0.3, z0 + 1.8, (z0 + z1) * 0.5, z1 - 1.8, z1 - 0.3, z1 + 1.2] {
            self.waypoints.push(v3(mid, 0.0, z));
        }
    }

    /// Grúa de pórtico sobre la vía del muelle, con la pluma hacia `dir` en Z.
    pub(crate) fn crane(&mut self, x: f32, z: f32, dir: f32) {
        let green = [0.36, 0.44, 0.38];
        for (dx, dz) in [(-2.3f32, -2.7f32), (2.3, -2.7), (-2.3, 2.7), (2.3, 2.7)] {
            let p = v3(x + dx, 0.0, z + dz);
            self.add_hidden(p - v3(0.22, 0.0, 0.22), p + v3(0.22, 7.0, 0.22), Mat::Metal);
            self.rod(p, p + v3(-dx * 0.12, 7.0, 0.0), 0.2, green);
            self.cloth(p - v3(0.4, 0.0, 0.4), p + v3(0.4, 0.5, 0.4), RUST);
        }
        for s in [-1.0f32, 1.0] {
            self.rod(v3(x + 2.2 * s, 3.4, z - 2.7), v3(x + 2.2 * s, 3.4, z + 2.7), 0.08, green);
            for t in [-1.0f32, 1.0] {
                self.rod(v3(x - 2.2 * s, 3.5, z + 2.7 * t), v3(x + 2.0 * s, 6.9, z + 2.7 * t), 0.07, green);
            }
        }
        // Plataforma, caseta y contrapeso
        self.add_hidden(v3(x - 2.4, 7.0, z - 3.0), v3(x + 2.4, 7.4, z + 3.0), Mat::Metal);
        self.cloth(v3(x - 2.4, 7.0, z - 3.0), v3(x + 2.4, 7.4, z + 3.0), RUST);
        self.add_hidden(v3(x - 1.4, 7.4, z - 1.6), v3(x + 1.4, 9.8, z + 1.6), Mat::Metal);
        self.cloth(v3(x - 1.4, 7.4, z - 1.6), v3(x + 1.4, 9.8, z + 1.6), green);
        self.cloth(v3(x - 1.44, 8.3, z - 1.2), v3(x + 1.44, 9.3, z + 1.2), [0.16, 0.22, 0.26]);
        self.cloth(v3(x - 1.6, 9.8, z - 1.8), v3(x + 1.6, 9.95, z + 1.8), RUST);
        // Pluma: dos largueros en celosía, el cable y el gancho
        let (foot, tip) = (v3(x, 8.0, z + dir * 1.6), v3(x, 16.0, z + dir * 13.0));
        for s in [-1.0f32, 1.0] {
            let o = V3::X * (0.6 * s);
            self.rod(foot + o, tip + o * 0.3, 0.09, green);
            for k in 0..8 {
                let (a, b) = (k as f32 / 8.0, (k + 1) as f32 / 8.0);
                let at = |t: f32, s: f32| foot.lerp(tip, t) + V3::X * (0.6 * s * (1.0 - 0.7 * t));
                self.rod(at(a, s), at(b, -s), 0.04, green);
            }
        }
        self.rod(v3(x, 9.9, z), tip, 0.03, [0.2, 0.2, 0.2]);
        self.rod(tip, v3(tip.x, 7.0, tip.z), 0.025, [0.2, 0.2, 0.2]);
        self.cloth(v3(tip.x - 0.2, 6.6, tip.z - 0.2), v3(tip.x + 0.2, 7.0, tip.z + 0.2), RUST);
    }

    /// Tranvía parado (a lo largo de X): se cruza por dentro, de puerta a puerta.
    pub(crate) fn tram(&mut self, c: V3, col: [f32; 3]) {
        let cream = [0.90, 0.84, 0.66];
        let (l, h, floor) = (4.8, 1.15, 0.7);
        let mut put = |a: (f32, f32, f32), b: (f32, f32, f32), paint: [f32; 3]| {
            let (a, b) = (c + v3(a.0, a.1, a.2), c + v3(b.0, b.1, b.2));
            self.add_hidden(a, b, Mat::Metal);
            self.cloth(a, b, paint);
        };
        put((-l, 0.3, -h), (l, floor, h), [0.24, 0.22, 0.22]);
        put((-l - 0.1, 2.9, -h - 0.1), (l + 0.1, 3.1, h + 0.1), cream);
        // Linterna del techo, y faro y parachoques en cada testero
        put((-l + 0.5, 3.1, -0.72), (l - 0.5, 3.28, 0.72), [0.34, 0.38, 0.40]);
        put((-l + 0.3, 3.28, -0.85), (l - 0.3, 3.36, 0.85), cream);
        for s in [-1.0f32, 1.0] {
            put((l * s - 0.10, 1.0, -0.16), (l * s + 0.10, 1.32, 0.16), [0.96, 0.90, 0.70]);
            put((l * s - 0.16, 0.34, -h + 0.1), (l * s + 0.16, 0.62, h - 0.1), [0.24, 0.22, 0.22]);
            put((-l * s - 0.05, floor, -h), (-l * s + 0.05, 1.5, h), col);
            for z in [-h + 0.05, 0.0, h - 0.05] {
                put((-l * s - 0.05, 1.5, z - 0.05), (-l * s + 0.05, 2.9, z + 0.05), cream);
            }
            // Costados: dos puertas, zócalo de color y montantes de ventana
            for (a, b) in [(-l, -3.7f32), (-2.3, 2.3), (3.7, l)] {
                put((a, floor, h * s - 0.05), (b, 1.5, h * s + 0.05), col);
                put((a, 2.55, h * s - 0.05), (b, 2.9, h * s + 0.05), cream);
                let n = ((b - a) / 1.1).round().max(1.0) as i32;
                for k in 0..=n {
                    let x = lerp(a + 0.05, b - 0.05, k as f32 / n as f32);
                    put((x - 0.05, 1.5, h * s - 0.05), (x + 0.05, 2.55, h * s + 0.05), cream);
                }
            }
            for x in [-3.0f32, 3.0] {
                put((x - 0.7, 0.3, h * s - 0.02), (x + 0.7, 0.36, (h + 0.4) * s), [0.24, 0.22, 0.22]);
            }
        }
        for x in [-2.8f32, 2.8] {
            for z in [-0.75f32, 0.75] {
                for dx in [-0.6f32, 0.6] {
                    self.rod(c + v3(x + dx, 0.32, z - 0.06), c + v3(x + dx, 0.32, z + 0.06), 0.3, [0.2, 0.19, 0.2]);
                }
            }
            self.waypoints.extend([-2.1f32, 2.1].map(|z| c + v3(x + 0.2, 0.0, z)));
            self.waypoints.push(c + v3(x + 0.2, floor, 0.0));
        }
        self.waypoints.push(c + v3(0.0, floor, 0.0));
        self.rod(c + v3(0.0, 3.1, 0.0), c + v3(-1.6, 5.3, 0.0), 0.035, [0.2, 0.2, 0.2]);
    }

    /// Barca o barcaza (a lo largo de X), con la quilla en `c`.
    pub(crate) fn boat(&mut self, c: V3, l: f32, b: f32, h: f32, col: [f32; 3]) {
        for (f, g) in [(0.7f32, 1.0f32), (0.95, 0.45)] {
            self.add_hidden(c - v3(l * f, 0.0, b * g), c + v3(l * f, h, b * g), Mat::Wood);
        }
        self.props.push(Prop::Hull { c, l, b, h, col });
    }

    /// Casas que cierran el mapa por fuera; `skip` dice en qué tramos no van (lado y posición).
    pub(crate) fn backdrop(&mut self, floors: std::ops::Range<u8>, style: u64, skip: impl Fn(Side, f32) -> bool) {
        for k in 0..13 {
            let a = -66.0 + k as f32 * 10.0;
            for (n, (r, side)) in [([-77.0, -65.0, a, a + 9.8], Side::E), ([65.0, 77.0, a, a + 9.8], Side::W), ([a, a + 9.8, -77.0, -65.0], Side::N), ([a, a + 9.8, 65.0, 77.0], Side::S)].into_iter().enumerate() {
                if !skip(opposite(side), a + 5.0) {
                    let f = floors.start + (hash3(v3(a, n as f32, 6.0)) * (floors.end - floors.start) as f32) as u8;
                    self.house_styled(r, f, Kind::Backdrop, &[side], style);
                }
            }
        }
    }
}
