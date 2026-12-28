//! La granja: campos de Normandía entre setos altos, con la casa y el granero
//! en medio. Mapa abierto, para fusiles y miras; Carentan es el de cerca.

use crate::math::*;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Alto y grueso de un seto
const HEDGE_H: f32 = 3.2;
const HEDGE_T: f32 = 1.5;
/// Altura del trigo
const CROP_H: f32 = 0.95;

/// Caminos de tierra, por tramos rectos (también los usa el dibujo del suelo).
pub const LANES: [[f32; 4]; 7] = [
    [0.0, -62.0, 0.0, -14.0],
    [0.0, 12.0, -4.0, 62.0],
    [-60.0, -7.0, -20.0, -7.0],
    [22.0, 3.0, 60.0, 3.0],
    [-46.0, -52.0, 46.0, -52.0],
    [-46.0, 50.0, 46.0, 50.0],
    [0.0, 12.0, 0.0, 14.0],
];
/// Corral de la casa: tierra pisada y empedrado
pub const YARD: [f32; 4] = [-21.0, 21.0, -15.0, 13.0];

impl World {
    /// Seto de `a0` a `a1` con pasos: (centro, ancho).
    pub(crate) fn hedge(&mut self, along_x: bool, a0: f32, a1: f32, c: f32, gaps: &[(f32, f32)]) {
        let mut cur = a0;
        for (g, w) in gaps.iter().copied().chain([(a1, 0.0)]) {
            let end = g - w / 2.0;
            let (lo, hi) = if along_x { (v3(cur, 0.0, c - HEDGE_T / 2.0), v3(end, HEDGE_H, c + HEDGE_T / 2.0)) } else { (v3(c - HEDGE_T / 2.0, 0.0, cur), v3(c + HEDGE_T / 2.0, HEDGE_H, end)) };
            self.add_hidden(lo, hi, Mat::Hedge);
            self.props.push(Prop::Hedge(Aabb::new(lo, hi)));
            // Un punto de paso en cada hueco: los bots cruzan por ahí
            if w > 0.0 {
                self.waypoints.push(if along_x { v3(g, 0.0, c) } else { v3(c, 0.0, g) });
            }
            cur = g + w / 2.0;
        }
    }

    /// Valla de madera: dos largueros y un poste cada dos metros.
    pub(crate) fn fence(&mut self, along_x: bool, a0: f32, a1: f32, c: f32) {
        let mut put = |p0: f32, p1: f32, y0: f32, y1: f32, t: f32| {
            if along_x {
                self.add(v3(p0, y0, c - t), v3(p1, y1, c + t), Mat::Wood);
            } else {
                self.add(v3(c - t, y0, p0), v3(c + t, y1, p1), Mat::Wood);
            }
        };
        for y in [0.42, 0.88] {
            put(a0, a1, y, y + 0.13, 0.035);
        }
        let n = ((a1 - a0) / 2.0).round() as i32;
        for k in 0..=n {
            let p = a0 + (a1 - a0) * k as f32 / n as f32;
            put(p - 0.07, p + 0.07, 0.0, 1.15, 0.07);
        }
    }

    pub(crate) fn stack(&mut self, x: f32, z: f32, r: f32) {
        let h = r * 1.7;
        for (q, y0, y1) in [(0.78, 0.0, 0.55), (0.55, 0.55, 0.9)] {
            self.add_hidden(v3(x - r * q, h * y0, z - r * q), v3(x + r * q, h * y1, z + r * q), Mat::Hay);
        }
        self.props.push(Prop::Stack { c: v3(x, 0.0, z), r, h });
    }

    pub(crate) fn nest(&mut self, x: f32, z: f32, side: u8) {
        let s = if side == 0 { 1.0 } else { -1.0 };
        let sb = 1.05;
        self.sandbags(v3(x - 1.5, 0.0, z - 0.4), v3(x + 1.5, sb, z + 0.4));
        self.turrets.push(Turret { pos: v3(x, sb + 0.12, z), stand: v3(x, 0.0, z - s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
    }

    /// Granero: nave de piedra de lado a lado, con altillo al fondo.
    pub(crate) fn barn(&mut self, x0: f32, x1: f32, z0: f32, z1: f32) {
        let (t, h, loft) = (0.5, 4.8, 2.7);
        let w = x1 - x0;
        let gate = |q: f32| (q, 3.0, 0.0, 3.2);
        self.wall(true, x0, x1, z0 + t / 2.0, t, 0.0, h, vec![gate(w * 0.5)], Mat::Stone);
        // Al norte: ventanucos abajo y la boca del pajar arriba
        self.wall(true, x0, x1, z1 - t / 2.0, t, 0.0, h, vec![(2.2, 1.1, 1.0, 2.2), (w * 0.5, 1.8, 3.35, 4.5), (w - 2.2, 1.1, 1.0, 2.2)], Mat::Stone);
        for x in [x0 + t / 2.0, x1 - t / 2.0] {
            self.wall(false, z0 + t, z1 - t, x, t, 0.0, h, vec![gate(3.6), (z1 - z0 - 5.4, 1.3, 3.5, 4.4)], Mat::Stone);
        }
        let (n, run) = (8, 0.4);
        let edge = z0 + 8.6 + n as f32 * run;
        let (sx0, sx1) = (x1 - t - 1.4, x1 - t);
        for k in 0..n {
            let z = z0 + 8.6 + k as f32 * run;
            self.add(v3(sx0, 0.0, z), v3(sx1, loft * (k + 1) as f32 / n as f32, z + run), Mat::Wood);
        }
        self.add(v3(x0 + t, loft - 0.18, edge), v3(x1 - t, loft, z1 - t), Mat::Wood);
        self.add(v3(x0 + t, loft, edge), v3(sx0 - 0.1, loft + 0.9, edge + 0.08), Mat::Wood);
        for x in [x0 + w / 3.0, x0 + w * 2.0 / 3.0] {
            self.add(v3(x - 0.13, 0.0, edge + 0.1), v3(x + 0.13, loft - 0.18, edge + 0.36), Mat::Wood);
        }
        let nave = House { x0, x1, z0, z1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Stone, seed: 7, tall: h };
        self.roof(&nave);
        self.props.push(Prop::Nave(nave));
        let (mx, mid) = ((x0 + x1) * 0.5, (sx0 + sx1) * 0.5);
        self.waypoints.extend([v3(mid, 0.0, z0 + 7.8), v3(mid, loft, edge + 0.6), v3(mx, loft, edge + 2.0), v3(mx, loft, z1 - 1.3)]);
        self.waypoints.extend([v3(mx, 0.0, z0 - 1.2), v3(mx, 0.0, z0 + 1.6), v3(mx, 0.0, z0 + 4.1), v3(x0 - 1.2, 0.0, z0 + 4.1), v3(x1 + 1.2, 0.0, z0 + 4.1), v3(mx, 0.0, z0 + 7.8)]);
        // Pacas arriba, para asomarse por la boca
        self.add(v3(x0 + t + 0.1, loft, z1 - 2.0), v3(x0 + t + 1.5, loft + 0.8, z1 - t - 0.1), Mat::Hay);
        self.add(v3(x0 + t + 0.1, 0.0, z0 + 9.2), v3(x0 + t + 1.7, 0.85, z0 + 11.4), Mat::Hay);
        self.add(v3(x0 + t + 0.1, 0.85, z0 + 9.6), v3(x0 + t + 1.2, 1.6, z0 + 11.0), Mat::Hay);
    }

    /// Los Aliados salen por el sur y el Eje por el norte, como en Carentan.
    pub fn farm() -> World {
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
            flag_bases: [v3(0.0, 0.0, -57.5), v3(-3.5, 0.0, 57.5)],
            bomb_sites: [v3(-3.0, 0.0, 3.0), v3(35.5, 0.0, -1.5)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: FARM,
            scene: None,
        };

        // ---- Setos: el borde del mapa y las lindes de los campos
        for c in [-63.3f32, 63.3] {
            w.hedge(true, -64.0, 64.0, c, &[]);
            w.hedge(false, -62.5, 62.5, c, &[]);
        }
        w.hedge(true, -62.5, 62.5, -41.0, &[(-46.0, 5.0), (-24.0, 3.0), (0.0, 7.0), (22.0, 3.0), (46.0, 5.0)]);
        w.hedge(true, -62.5, 62.5, 41.0, &[(-48.0, 5.0), (-26.5, 4.0), (-2.6, 7.0), (22.0, 3.0), (46.0, 5.0)]);
        w.hedge(true, -26.0, 26.0, -23.0, &[(-16.0, 3.0), (0.0, 7.0), (15.0, 4.0)]);
        w.hedge(true, -26.0, 26.0, 23.0, &[(-17.0, 4.0), (-1.0, 7.0), (14.0, 3.0)]);
        w.hedge(false, -40.2, 40.2, -26.8, &[(-31.0, 4.0), (-7.0, 7.0), (11.0, 3.0), (31.0, 4.0)]);
        w.hedge(false, -40.2, 40.2, 26.8, &[(-32.0, 4.0), (-13.0, 3.0), (3.0, 7.0), (31.0, 4.0)]);
        w.hedge(true, -62.5, -27.6, 17.0, &[(-54.0, 4.0), (-36.0, 5.0)]);
        w.crops = [[-61.0, -29.0, -39.0, -19.0], [-61.0, -29.0, 19.0, 39.0], [30.0, 61.0, 17.0, 39.0]].map(|[x0, x1, z0, z1]| Aabb::new(v3(x0, 0.0, z0), v3(x1, CROP_H, z1))).to_vec();

        // ---- El corral: casa, establo y granero alrededor
        w.house([-20.0, -8.0, 4.0, 14.0], 2, Stairs, &[S, N]);
        w.house([-20.0, -10.0, -16.0, -9.0], 1, Open, &[N, S]);
        w.barn(8.0, 20.0, -11.0, 7.0);
        let (sw, st) = (1.9, 0.2);
        for (along, a0, a1, c, ops) in [
            (true, -10.0f32, 8.0f32, -15.0f32, vec![(10.0f32, 6.0f32, 0.0f32, 9.0f32)]),
            (true, -8.0, 20.0, 13.0, vec![(7.6, 6.0, 0.0, 9.0), (21.0, 3.0, 0.0, 9.0)]),
            (false, -9.0, 4.0, -20.0, vec![(3.6, 4.6, 0.0, 9.0)]),
            (false, 7.0, 13.0, 20.0, vec![]),
        ] {
            w.wall(along, a0, a1, c, st * 2.0, 0.0, sw, ops, Mat::Stone);
        }
        // Pozo
        let p = v3(1.5, 0.0, -4.5);
        for (a, b) in [((-0.95, -0.95), (0.95, -0.65)), ((-0.95, 0.65), (0.95, 0.95)), ((-0.95, -0.65), (-0.65, 0.65)), ((0.65, -0.65), (0.95, 0.65))] {
            w.add(p + v3(a.0, 0.0, a.1), p + v3(b.0, 0.9, b.1), Mat::Ashlar);
        }
        w.add(p + v3(-0.65, 0.0, -0.65), p + v3(0.65, 0.35, 0.65), Mat::Stone);
        for x in [-0.8f32, 0.8] {
            w.add(p + v3(x - 0.08, 0.9, -0.08), p + v3(x + 0.08, 2.3, 0.08), Mat::Wood);
        }
        w.add(p + v3(-0.9, 2.05, -0.06), p + v3(0.9, 2.2, 0.06), Mat::Wood);
        w.add(p + v3(-1.05, 2.3, -0.7), p + v3(1.05, 2.38, 0.7), Mat::Wood);

        // ---- Campos: una casa en ruinas al oeste, un tanque al este
        w.house([-50.0, -40.0, -3.0, 6.0], 2, Ruin, &[E, S]);
        w.house([46.0, 55.0, -14.0, -6.0], 1, Ruin, &[W, N]);
        w.tank(v3(38.0, 0.0, -6.0));

        // Tapias bajas: se dispara por encima, de pie o en cuclillas
        for (a, b) in [
            ((-60.0, -15.0), (-51.0, -14.5)),
            ((-46.0, -15.0), (-31.0, -14.5)),
            ((-60.0, 11.0), (-52.0, 11.5)),
            ((-37.0, 10.0), (-30.0, 10.5)),
            ((30.0, 11.5), (40.0, 12.0)),
            ((46.0, 11.5), (60.0, 12.0)),
            ((-20.0, 27.5), (-9.0, 28.0)),
            ((6.0, 28.0), (20.0, 28.5)),
            ((-20.0, -29.0), (-8.0, -28.5)),
            ((7.0, -29.0), (18.0, -28.5)),
        ] {
            w.add(v3(a.0, 0.0, a.1), v3(b.0, 0.95, b.1), Mat::Stone);
        }
        for (along, a0, a1, c) in [(true, 30.0, 40.0, -20.0), (true, 45.0, 59.0, -20.0), (false, -37.0, -24.0, 40.0), (true, -22.0, -10.0, -35.0), (true, 8.0, 20.0, 35.0), (false, 42.5, 47.0, -14.0), (false, -48.0, -43.0, 12.0)] {
            w.fence(along, a0, a1, c);
        }

        // ---- Ametralladoras: guardan el camino y el campo del este
        w.nest(-4.6, -26.5, 0);
        w.nest(-6.0, 26.5, 1);
        w.nest(43.0, -24.5, 0);
        w.nest(43.0, 14.5, 1);
        for (a, b) in [
            ((3.4, -26.9), (6.4, -26.1)),
            ((3.0, 26.1), (6.0, 26.9)),
            ((-24.0, -2.4), (-21.6, -1.6)),
            ((22.4, 7.2), (25.4, 8.0)),
            ((29.0, -32.0), (32.0, -31.2)),
            ((-33.0, 29.0), (-30.0, 29.8)),
            ((-8.0, -47.0), (-4.0, -46.2)),
            ((4.0, 46.0), (8.0, 46.8)),
            ((52.0, 0.0), (55.0, 0.8)),
            ((-36.0, -2.0), (-35.2, 2.0)),
        ] {
            w.sandbags(v3(a.0, 0.0, a.1), v3(b.0, 1.05, b.1));
        }

        // ---- Almiares, pacas, carros y trastos
        for (x, z, r) in [(33.0, -27.0, 2.0), (52.0, -28.0, 2.3), (57.0, 5.5, 1.9), (31.5, 8.0, 1.7), (-56.0, -8.0, 2.0), (-32.0, 2.5, 1.7), (-14.0, 47.0, 2.0), (30.0, 54.0, 2.2), (16.0, -47.0, 1.9), (-34.0, -56.0, 2.1), (14.0, 18.0, 1.8)] {
            w.stack(x, z, r);
        }
        for (x, z) in [(47.0, -2.5), (48.4, -2.5), (30.5, -15.0), (56.0, -33.0), (6.4, 9.5), (6.4, 10.9), (-54.0, 1.5), (-10.5, 18.5), (24.0, -18.0), (-24.0, 34.0), (37.0, 45.0)] {
            w.add_hidden(v3(x - 0.6, 0.0, z - 0.6), v3(x + 0.6, 1.2, z + 0.6), Mat::Hay);
            w.props.push(Prop::Hay(v3(x, 0.0, z)));
        }
        for c in [v3(-5.0, 0.0, -11.5), v3(36.0, 0.0, 6.5), v3(-38.0, 0.0, -9.5), v3(9.0, 0.0, 53.0)] {
            w.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(c));
        }
        for (x, z, l) in [(6.6, -2.5, 0.0), (6.6, -1.5, 0.0), (6.6, -2.0, 1.0), (-7.0, 6.0, 0.0), (-18.6, -7.4, 0.0), (40.8, -3.0, 0.0), (41.8, -3.0, 0.0), (22.0, -7.0, 0.0), (-48.0, 9.0, 0.0), (0.6, 19.0, 0.0), (0.6, 18.1, 0.0), (-3.4, -20.0, 0.0), (18.0, 46.0, 0.0), (-20.0, -46.0, 0.0)] {
            w.crate_at(x, z, l);
        }
        for (x, z) in [(-7.4, 9.5), (-7.4, 10.3), (7.3, 5.2), (-9.3, -10.0), (34.8, -8.6)] {
            w.add_hidden(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, 0.9, z + 0.3), Mat::Metal);
            w.props.push(Prop::Barrel(v3(x, 0.0, z)));
        }

        // ---- Manzanos al sur y al norte, y árboles sueltos en las lindes
        for (x, z) in [
            (-38.0, -46.5), (-28.0, -46.0), (-19.0, -56.5), (-10.0, -56.0), (10.0, -56.5), (20.0, -56.0), (29.0, -46.5), (38.0, -56.5), (54.0, -47.0), (-55.0, -47.0),
            (-40.0, 56.0), (-30.0, 45.5), (-20.0, 56.0), (12.0, 57.0), (22.0, 46.0), (39.0, 56.5), (55.0, 47.0), (-56.0, 46.0),
            (-23.5, -19.5), (23.5, 19.0), (-23.0, 19.5), (23.0, -26.5), (-34.0, 13.0), (-58.0, 14.0), (59.0, -17.0), (30.5, -37.0), (5.0, 9.0), (-29.5, -11.5), (59.0, 14.5), (-12.0, -32.5), (13.0, 32.0),
        ] {
            w.tree(x, z);
        }

        w.fires = vec![(v3(38.0, 1.8, -5.0), 0.55), (v3(-46.0, 2.5, 1.5), 0.8), (v3(-120.0, 3.0, 90.0), 2.4), (v3(40.0, 4.0, 160.0), 2.6), (v3(140.0, 4.0, -30.0), 2.0)];
        for k in 0..12 {
            let x = -57.0 + k as f32 * 10.4;
            w.allied_spawns.push(v3(x, 0.0, -60.8));
            w.axis_spawns.push(v3(x, 0.0, 60.8));
        }
        w.finish();
        w
    }
}

/// Distancia al camino más cercano.
pub fn lane_dist(lanes: &[[f32; 4]], x: f32, z: f32) -> f32 {
    lanes
        .iter()
        .map(|&[x0, z0, x1, z1]| {
            let (p, a, d) = (v3(x, 0.0, z), v3(x0, 0.0, z0), v3(x1 - x0, 0.0, z1 - z0));
            p.dist(a + d * ((p - a).dot(d) / d.len_sq()).clamp(0.0, 1.0))
        })
        .fold(f32::MAX, f32::min)
}
