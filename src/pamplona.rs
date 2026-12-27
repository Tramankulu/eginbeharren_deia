//! El casco viejo de Pamplona en sanfermines: la cuesta de Santo Domingo, la plaza
//! Consistorial, Mercaderes, la curva y la Estafeta, con sus vallados, y la plaza
//! del Castillo con el quiosco y los porches.
//! Las calles son reales y se cruzan como allí; las medidas, encogidas y nuestras.
//! El norte es +Z y el este, -X (como en el minimapa).

use crate::math::*;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Fondo de los porches
pub const PORCH: f32 = 4.0;
/// El Ayuntamiento, con un paso por debajo
pub const TOWN_HALL: [f32; 4] = [-5.0, 13.0, 32.0, 49.0];
/// La Estafeta: entre estas dos `x`
pub const ESTAFETA: [f32; 2] = [-35.0, -29.0];
/// Centro del quiosco
pub const KIOSK: V3 = V3 { x: 6.0, y: 0.0, z: -25.0 };
/// Plaza de toros: centro y radio
pub const BULLRING: (V3, f32) = (V3 { x: -50.0, y: 0.0, z: -67.0 }, 13.5);

impl World {
    /// Manzana de casas estrechas, pared con pared, a lo largo de X o de Z.
    fn row(&mut self, r: [f32; 4], along_x: bool, kinds: &[Kind], doors: &[Side]) {
        let n = kinds.len() as f32;
        for (k, &kind) in kinds.iter().enumerate() {
            let (a, b) = (k as f32 / n, (k + 1) as f32 / n);
            let r = if along_x { [lerp(r[0], r[1], a), lerp(r[0], r[1], b), r[2], r[3]] } else { [r[0], r[1], lerp(r[2], r[3], a), lerp(r[2], r[3], b)] };
            let floors = 4 + (hash3(v3(r[1], 7.0, r[3])) * 1.99) as u8;
            self.house_styled(r, floors, kind, doors, 1 | (along_x as u64) << 1);
        }
    }

    /// Vallado del encierro: postes y cuatro tablones; se dispara entre ellos.
    /// `gap` es el centro del portillo.
    fn run_fence(&mut self, along_x: bool, a0: f32, a1: f32, c: f32, gap: f32) {
        let p = |q: f32, y: f32, o: f32| if along_x { v3(q, y, c + o) } else { v3(c + o, y, q) };
        for (a, b) in [(a0, gap - 0.9), (gap + 0.9, a1)] {
            if b - a < 0.3 {
                continue;
            }
            for y in [0.3f32, 0.72, 1.14, 1.56] {
                self.add(p(a, y, -0.05), p(b, y + 0.22, 0.05), Mat::Wood);
            }
            let n = ((b - a) / 1.8).ceil().max(1.0) as i32;
            for k in 0..=n {
                let q = lerp(a + 0.09, b - 0.09, k as f32 / n as f32);
                self.add(p(q - 0.09, 0.0, -0.09), p(q + 0.09, 1.9, 0.09), Mat::Wood);
            }
        }
        self.waypoints.extend([p(gap, 0.0, -1.0), p(gap, 0.0, 1.0)]);
    }

    /// Banderines de lado a lado de la calle.
    fn bunting(&mut self, a: V3, b: V3) {
        let n = (a.dist(b) / 0.55) as usize;
        let e = if (b - a).x.abs() > (b - a).z.abs() { v3(0.16, 0.0, 0.012) } else { v3(0.012, 0.0, 0.16) };
        for k in 1..n {
            let t = k as f32 / n as f32;
            let p = a.lerp(b, t) - V3::UP * (2.4 * t * (1.0 - t));
            let col = [[0.80, 0.14, 0.14], [0.95, 0.93, 0.88], [0.18, 0.46, 0.28]][k % 3];
            self.props.push(Prop::Cloth { b: Aabb::new(p - e, p + e + V3::UP * 0.36), col });
        }
    }

    fn town_hall(&mut self) {
        let [x0, x1, z0, z1] = TOWN_HALL;
        let h = 13.6;
        // El zaguán, de la plaza al mercado
        self.add(v3(x0, 0.0, z0), v3(2.4, 4.4, z1), Mat::Ashlar);
        self.add(v3(5.6, 0.0, z0), v3(x1, 4.4, z1), Mat::Ashlar);
        self.add(v3(x0, 4.4, z0), v3(x1, h, z1), Mat::Ashlar);
        for q in [-8.2f32, -7.2, -3.3, -2.3, 2.3, 3.3, 7.2, 8.2] {
            self.add_hidden(v3(4.0 + q - 0.32, 0.0, z0 - 0.95), v3(4.0 + q + 0.32, 4.4, z0), Mat::Ashlar);
        }
        let roof = House { x0, x1, z0, z1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Ashlar, seed: 3 << 32, tall: h };
        self.roof(&roof);
        self.props.push(Prop::Nave(roof));
        self.props.push(Prop::TownHall(Aabb::new(v3(x0, 0.0, z0), v3(x1, h, z1))));
        for z in [z0 - 2.0, z0 + 2.0, z0 + 8.5, z1 - 2.0, z1 + 1.5] {
            self.waypoints.push(v3(4.0, 0.0, z));
        }
    }

    /// San Cernin: nave en la que se entra y dos torres hacia la plaza.
    fn saint_cernin(&mut self) {
        let (x0, x1, z0, z1, h, t) = (36.0f32, 50.0f32, 11.0f32, 27.0f32, 10.0f32, 0.6f32);
        let glass = [3.0f32, 11.0];
        for (z, n) in [(z0 + t / 2.0, -1.0f32), (z1 - t / 2.0, 1.0)] {
            let mut ops: Vec<_> = glass.iter().map(|&q| (q, 1.1, 3.0, 7.6)).collect();
            ops.push((7.0, 2.0, 0.0, 2.9));
            self.wall(true, x0, x1, z, t, 0.0, h, ops, Mat::Ashlar);
            for q in glass {
                self.props.push(Prop::Glass { a: v3(x0 + q - 0.55, 3.0, z), b: v3(x0 + q + 0.55, 7.6, z), n: V3::Z * n });
            }
            self.waypoints.extend([v3(43.0, 0.0, z + n * 1.4), v3(43.0, 0.0, z - n * 1.6)]);
        }
        self.wall(false, z0 + t, z1 - t, x0 + t / 2.0, t, 0.0, h, vec![(7.4, 2.0, 0.0, 2.9)], Mat::Ashlar);
        self.wall(false, z0 + t, z1 - t, x1 - t / 2.0, t, 0.0, h, vec![], Mat::Ashlar);
        self.waypoints.extend([v3(34.0, 0.0, 19.0), v3(38.0, 0.0, 19.0), v3(43.0, 0.0, 19.0)]);
        let nave = House { x0, x1, z0, z1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Ashlar, seed: 3 << 32, tall: h };
        self.roof(&nave);
        self.props.push(Prop::Nave(nave));
        for x in [45.0f32, 47.2] {
            for (a, b) in [(12.4f32, 17.6f32), (20.4, 25.6)] {
                self.add(v3(x, 0.0, a), v3(x + 0.45, 0.5, b), Mat::Wood);
            }
        }
        let (tall, flat) = (Aabb::new(v3(30.0, 0.0, 10.6), v3(36.0, 25.0, 16.6)), Aabb::new(v3(30.0, 0.0, 21.4), v3(36.0, 22.0, 27.4)));
        self.add(tall.min, tall.max, Mat::Ashlar);
        self.props.push(Prop::Tower { b: tall, top: 37.0 });
        self.add(flat.min, flat.max, Mat::Ashlar);
        for k in 0..4 {
            // Almenas
            let q = k as f32 * 1.7;
            for (a, b) in [(v3(30.0 + q, 22.0, 21.4), v3(30.9 + q, 23.0, 21.9)), (v3(30.0 + q, 22.0, 26.9), v3(30.9 + q, 23.0, 27.4)), (v3(30.0, 22.0, 21.4 + q), v3(30.5, 23.0, 22.3 + q)), (v3(35.5, 22.0, 21.4 + q), v3(36.0, 23.0, 22.3 + q))] {
                self.add(a, b, Mat::Ashlar);
            }
        }
    }

    /// Quiosco de música: tres gradas, ocho columnas y cubierta.
    fn kiosk(&mut self) {
        let c = KIOSK;
        for k in 0..3 {
            let r = 6.0 - 0.6 * k as f32;
            // Redondo a base de tres cajas
            for (a, b) in [(0.96f32, 0.38f32), (0.72, 0.72), (0.38, 0.96)] {
                self.add_hidden(c + v3(-r * a, 0.0, -r * b), c + v3(r * a, 0.36 * (k + 1) as f32, r * b), Mat::Stone);
            }
        }
        for k in 0..8 {
            let a = (k as f32 + 0.5) * std::f32::consts::TAU / 8.0;
            let p = c + v3(a.cos() * 3.9, 1.08, a.sin() * 3.9);
            self.add_hidden(p - v3(0.2, 0.0, 0.2), p + v3(0.2, 4.2, 0.2), Mat::Ashlar);
        }
        self.add_hidden(c + v3(-3.4, 5.28, -3.4), c + v3(3.4, 6.2, 3.4), Mat::Roof);
        self.props.push(Prop::Kiosk(c));
        self.waypoints.push(c + V3::UP * 1.08);
        for (x, z) in [(-7.2, 0.0), (7.2, 0.0), (0.0, -7.2), (0.0, 7.2)] {
            self.waypoints.push(c + v3(x, 0.0, z));
        }
    }

    pub fn pamplona() -> World {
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
            flag_bases: [v3(18.0, 0.0, -57.0), v3(17.0, 0.0, 56.5)],
            bomb_sites: [v3(-32.0, 0.0, 6.0), v3(30.5, 0.0, -1.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: PAMPLONA,
            scene: None,
        };
        w.town_hall();
        w.saint_cernin();
        w.kiosk();

        // ---- Manzanas: al norte, junto a la muralla
        w.row([46.0, 56.0, 34.0, 49.0], true, &[Stairs], &[S, N]);
        w.row([21.0, 41.0, 34.0, 49.0], true, &[Open, Solid, Solid], &[S, N]);
        // Entre Mercaderes y la Navarrería
        w.row([-28.0, -10.0, 21.0, 33.0], true, &[Solid, Stairs, Solid], &[S, N]);
        w.row([-28.0, -10.0, 38.0, 49.0], true, &[Solid, Solid, Solid], &[S, N]);
        w.row([-50.0, -33.0, 21.0, 34.0], true, &[Solid, Open], &[S, N]);
        w.row([-50.0, -33.0, 39.0, 49.0], true, &[Ruin, Solid], &[S, N]);
        // Entre la plaza Consistorial y la del Castillo
        w.row([33.0, 50.0, -10.0, 5.0], true, &[Stairs, Solid], &[S, N]);
        w.row([12.0, 28.0, -8.0, 12.0], true, &[Porch, Porch], &[S, N]);
        w.row([-9.0, 8.0, -8.0, 14.0], true, &[Porch, Porch], &[S, N]);
        w.row([-29.0, -15.0, -2.0, 14.0], false, &[Open, Solid], &[E, W]);
        // La Estafeta, a los dos lados
        w.row([-47.0, -35.0, 2.0, 16.0], false, &[Stairs, Solid], &[E, W]);
        w.row([-47.0, -35.0, -15.0, -3.0], false, &[Solid, Solid], &[E, W]);
        w.row([-47.0, -35.0, -32.0, -20.0], false, &[Solid, Open], &[E, W]);
        w.row([-47.0, -35.0, -47.0, -37.0], false, &[Ruin], &[E, W]);
        w.row([-29.0, -17.0, -21.0, -6.0], false, &[Solid, Open], &[E, W]);
        w.row([-29.0, -17.0, -50.0, -26.0], false, &[Solid, Solid, Stairs], &[E, W]);
        // Porches de la plaza del Castillo
        w.row([33.0, 50.0, -37.0, -15.0], false, &[Porch, Porch], &[W, E]);
        w.row([24.0, 44.0, -51.0, -42.0], true, &[Porch, Porch], &[N, S]);
        w.row([-8.0, 12.0, -51.0, -42.0], true, &[Porch, Porch], &[N, S]);
        // Los bordes
        w.row([56.5, 66.0, -50.0, 50.0], false, &[Solid; 10], &[W]);
        w.row([-66.0, -55.5, -50.0, 50.0], false, &[Solid; 10], &[E]);
        for (r, h) in [([-64.0, 64.0, 63.0, 64.0], 4.6), ([-64.0, 64.0, -64.0, -63.0], 4.6), ([55.5, 56.5, -63.0, -50.0], 4.6), ([55.5, 56.5, 50.0, 63.0], 4.6), ([-56.5, -55.5, 50.0, 63.0], 4.6)] {
            w.add(v3(r[0], 0.0, r[2]), v3(r[1], h, r[3]), Mat::Stone);
            let garita = v3((r[0] + r[1]) * 0.5, h, (r[2] + r[3]) * 0.5);
            if r[1] - r[0] > 20.0 {
                // La muralla, con su garita
                w.add(garita - v3(0.8, 0.0, 0.5), garita + v3(0.8, 2.2, 0.5), Mat::Ashlar);
            }
        }

        // ---- Plaza de toros, al final de la Estafeta
        let (c, r) = BULLRING;
        for (a, b) in [(0.94f32, 0.34f32), (0.72, 0.70), (0.34, 0.94)] {
            w.add_hidden(c - v3(r * a, 0.0, r * b), c + v3(r * a, 9.0, r * b), Mat::Plaster);
        }
        w.props.push(Prop::Bullring { c, r });

        // ---- El encierro: vallados en las bocacalles, con portillo
        let [east, west] = ESTAFETA;
        for (z0, z1, x, gap) in [(16.2, 20.8, east - 0.6, 18.0), (-3.0, 2.0, east - 0.4, 0.0), (-20.0, -15.0, east - 0.4, -17.8), (-37.0, -32.0, east - 0.4, -34.0), (-6.0, -2.0, west + 0.4, -4.2), (-26.0, -21.0, west + 0.4, -23.2)] {
            w.run_fence(false, z0, z1, x, gap);
        }
        w.run_fence(true, -10.0, -5.0, 31.6, -8.0);
        w.run_fence(true, -33.0, -28.0, 21.4, -30.2);
        w.run_fence(true, 21.2, 29.8, 33.4, 24.5);
        w.run_fence(true, -15.0, -9.0, 13.4, -11.4);
        w.run_fence(true, 8.0, 12.0, 11.4, 9.8);
        for z in [-44.0f32, -36.0, -28.5, -12.0, -8.5, 4.0, 10.5] {
            let y = 6.3 + hash3(v3(1.0, z, 2.0));
            w.bunting(v3(east, y, z), v3(west, y, z + 1.0));
        }
        for x in [-24.0f32, -17.0, -1.0] {
            w.bunting(v3(x, 6.6, 14.0), v3(x + 0.8, 6.8, if x < -5.0 { 21.0 } else { 32.0 }));
        }

        // ---- Barricadas, carros y cajas
        for (x, z, along) in [
            (-33.4f32, -8.0f32, true), (-30.6, -29.5, true), (-33.4, -41.0, true), (-30.6, 9.5, true),
            (-20.0, 19.6, false), (0.5, 17.5, true), (13.0, 21.0, false), (22.0, 25.5, true), (6.5, 27.0, true), (15.0, 37.5, true), (19.0, 44.0, true),
            (-7.5, 40.0, true), (-30.5, 37.0, true), (44.0, 41.0, true), (47.0, 31.0, false), (53.0, 18.0, true), (53.0, -2.0, true), (53.0, -26.0, true),
            (31.0, 7.5, true), (30.5, -8.5, true), (22.0, -14.0, true), (-6.0, -14.5, true), (22.0, -31.0, false), (-10.0, -30.0, false), (6.0, -36.5, true), (17.0, -44.0, true), (-12.5, -44.0, true),
            (-49.5, -8.0, true), (-49.5, 24.0, true), (-51.0, -30.0, true), (-12.0, 4.0, true), (35.0, -55.0, true), (0.0, -55.5, true), (-22.0, -55.0, true), (-20.0, 54.0, true), (4.0, 54.5, true), (38.0, 54.0, true),
        ] {
            let (hx, hz) = if along { (1.4, 0.4) } else { (0.4, 1.4) };
            w.sandbags(v3(x - hx, 0.0, z - hz), v3(x + hx, 1.05, z + hz));
        }
        for (x, z, l) in [(-29.7, -13.0, 0.0), (-34.3, -24.0, 0.0), (-34.3, -24.9, 0.0), (-34.3, -24.4, 1.0), (-29.7, 1.0, 0.0), (-17.0, 15.0, 0.0), (-16.0, 15.0, 0.0), (12.0, 13.2, 0.0), (20.4, 40.0, 0.0), (13.7, 47.0, 0.0), (28.7, -12.6, 0.0), (28.7, -13.6, 0.0), (28.7, -13.0, 1.0), (9.0, 3.0, 0.0), (45.0, 30.0, 0.0), (-15.6, -23.0, 0.0), (-48.0, 18.0, 0.0), (-52.0, 40.0, 0.0), (51.0, -12.0, 0.0), (14.0, -50.0, 0.0), (23.0, -48.0, 0.0), (-14.0, -52.0, 0.0), (43.0, 30.0, 0.0)] {
            w.crate_at(x, z, l);
        }
        for p in [v3(-20.5, 0.0, 16.4), v3(20.0, 0.0, 15.0), v3(-31.0, 0.0, -18.0), v3(12.0, 0.0, -51.8 + 1.2)] {
            if w.body_free(p, 1.0, 1.0) {
                w.add_hidden(p + v3(-1.1, 0.0, -0.65), p + v3(1.1, 0.9, 0.65), Mat::Wood);
                w.props.push(Prop::Cart(p));
            }
        }
        // Barriles de las tabernas
        for (x, z) in [(-28.4, -3.0), (-14.4, 8.0), (-14.4, 9.2), (29.0, 28.8), (-9.6, 26.0), (-34.4, 3.0), (32.4, -12.0)] {
            w.add_hidden(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, 0.9, z + 0.3), Mat::Metal);
            w.props.push(Prop::Barrel(v3(x, 0.0, z)));
        }
        for (x, z) in [(14.5, 30.5), (-6.0, 15.4), (24.5, 14.0), (18.5, -17.0), (-7.0, -17.0), (18.5, -34.0), (-7.0, -34.0), (-29.5, 17.5), (51.0, 8.0), (-50.8, 0.0), (18.0, -53.0), (12.0, 51.5)] {
            w.add_hidden(v3(x - 0.09, 0.0, z - 0.09), v3(x + 0.09, 3.6, z + 0.09), Mat::Metal);
            w.props.push(Prop::Lamp(v3(x, 0.0, z)));
        }
        for (x, z) in [(23.5, -20.0), (23.5, -36.5), (-9.5, -19.5), (-9.5, -36.0), (48.0, -57.0), (-34.0, 56.0), (45.0, 57.0)] {
            w.tree(x, z);
        }
        for (x, z, along) in [(16.0, -20.0, true), (-3.5, -20.0, true), (16.0, -31.5, true), (-3.5, -31.5, true), (17.0, 13.6, true)] {
            w.bench(v3(x, 0.0, z), along);
        }
        w.tank(v3(17.0, 0.0, -11.5));
        // Una enfila la Chapitela; la otra, la plaza Consistorial
        w.turrets.push(Turret { pos: v3(-12.5, 1.17, -44.0), stand: v3(-12.5, 0.0, -45.15), yaw: FRAC_PI_2, side: 0, carried: false });
        w.turrets.push(Turret { pos: v3(15.0, 1.17, 37.5), stand: v3(15.0, 0.0, 38.65), yaw: -FRAC_PI_2, side: 1, carried: false });

        // ---- Rótulos y carteles
        for (p, n, kind, size) in [
            (v3(18.0, 2.85, -4.0), -V3::Z, 2, 3.0),
            (v3(-1.0, 2.85, -4.0), -V3::Z, 1, 3.0),
            (v3(37.0, 2.85, -25.0), -V3::X, 2, 3.0),
            (v3(2.0, 2.85, -46.0), V3::Z, 3, 3.0),
            (v3(-35.0, 3.0, -9.0), V3::X, 1, 2.4),
            (v3(-29.0, 3.0, -38.0), -V3::X, 2, 2.4),
            (v3(-19.0, 3.0, 21.0), -V3::Z, 3, 2.6),
            (v3(-35.0, 1.75, -6.0), V3::X, 4, 0.8),
            (v3(-29.0, 1.75, 11.9), -V3::X, 4, 0.8),
            (v3(20.0, 1.75, 12.0), V3::Z, 4, 0.8),
            (v3(-10.0, 1.75, 27.0), V3::X, 5, 0.8),
            (v3(30.0, 1.75, 24.4), -V3::X, 4, 0.8),
            (v3(-35.0, 2.9, 14.8), V3::X, 8, 0.6),
            (v3(21.0, 2.9, 35.0), -V3::X, 8, 0.6),
        ] {
            w.sign(p, n, kind, size);
        }
        // Portales, al fondo de los porches
        for x in [15.0f32, 21.0, 25.5, -6.5, 3.5] {
            w.sign(v3(x, 1.27, -4.0), -V3::Z, 6, 1.3);
        }

        w.fires = vec![(v3(17.0, 1.8, -10.5), 0.55), (v3(-41.0, 2.4, -42.0), 0.9), (v3(-44.0, 2.4, 44.0), 0.8), (v3(100.0, 4.0, 110.0), 2.6), (v3(-130.0, 4.0, 20.0), 2.2)];
        for x in [-31.0f32, -25.0, -17.0, -10.0, -3.0, 5.0, 11.0, 23.0, 29.0, 38.0, 44.0, 52.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.5));
        }
        for x in [-52.0f32, -46.0, -40.0, -28.0, -21.0, -12.0, -3.0, 8.0, 25.0, 33.0, 40.0, 52.0] {
            w.axis_spawns.push(v3(x, 0.0, 60.5));
        }
        w.finish();
        w
    }
}
