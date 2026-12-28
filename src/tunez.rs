//! Túnez: pueblo encalado del sur, de callejones cortos y azoteas por las que se
//! cruza de casa en casa. En medio, una vivienda excavada con dos túneles; al
//! oeste, la mezquita; al este, un ksar de graneros abovedados.
//! El plano es nuestro: no sigue el de ningún otro juego.

use crate::math::*;
use crate::world::*;
use std::f32::consts::FRAC_PI_2;

/// Altura de una azotea de una planta
const H: f32 = 3.4;
/// Fondo del patio excavado
pub const DEN_Y: f32 = -3.0;
/// Plaza empedrada alrededor del patio
pub const SQUARE: [f32; 4] = [-22.0, 22.0, -17.0, 17.0];

const BLUE: [f32; 3] = [0.22, 0.42, 0.62];
const BEAM: [f32; 3] = [0.42, 0.30, 0.20];
const RED: [f32; 3] = [0.72, 0.28, 0.20];
const OCHRE: [f32; 3] = [0.86, 0.62, 0.28];

pub(crate) fn turn(r: [f32; 4]) -> [f32; 4] {
    [-r[1], -r[0], -r[3], -r[2]]
}

pub(crate) fn opposite(s: Side) -> Side {
    match s {
        Side::S => Side::N,
        Side::N => Side::S,
        Side::W => Side::E,
        Side::E => Side::W,
    }
}

/// Punto de una fachada: a lo largo, altura y hacia fuera.
fn at([x0, x1, z0, z1]: [f32; 4], side: Side, q: f32, y: f32, out: f32) -> V3 {
    match side {
        Side::S => v3(q, y, z0 - out),
        Side::N => v3(q, y, z1 + out),
        Side::W => v3(x0 - out, y, q),
        Side::E => v3(x1 + out, y, q),
    }
}

fn ends([x0, x1, z0, z1]: [f32; 4], side: Side) -> (f32, f32) {
    if side.along_x() { (x0, x1) } else { (z0, z1) }
}

pub(crate) struct Dar<'a> {
    pub(crate) r: [f32; 4],
    pub(crate) floors: u8,
    /// Fachadas con puerta; sin ninguna, la casa es maciza
    pub(crate) doors: &'a [Side],
    /// Escalera de obra por fuera hasta la azotea
    pub(crate) stair: Option<Side>,
    /// Pasos en el pretil para las pasarelas
    pub(crate) gaps: &'a [(Side, f32)],
}

impl World {
    pub(crate) fn cloth(&mut self, a: V3, b: V3, col: [f32; 3]) {
        self.props.push(Prop::Cloth { b: Aabb::new(a, b), col });
    }

    /// Caja pintada pegada a una fachada.
    fn trim(&mut self, r: [f32; 4], side: Side, (q0, q1): (f32, f32), (y0, y1): (f32, f32), out: f32, col: [f32; 3]) {
        self.cloth(at(r, side, q0, y0, -0.02), at(r, side, q1, y1, out), col);
    }

    pub(crate) fn dar(&mut self, d: Dar) {
        let [x0, x1, z0, z1] = d.r;
        let h = d.floors as f32 * H;
        let t = 0.45;
        let inside = [x0 + t, x1 - t, z0 + t, z1 - t];
        if d.doors.is_empty() {
            self.add(v3(x0, 0.0, z0), v3(x1, h, z1), Mat::Plaster);
        } else {
            self.add(v3(x0, H - 0.25, z0), v3(x1, h, z1), Mat::Plaster);
        }
        for side in SIDES {
            let (a0, a1) = ends(d.r, side);
            let n = (((a1 - a0) / 3.6).round() as usize).max(1);
            let mut ops = Vec::new();
            for k in 0..n {
                let q = a0 + (k as f32 + 0.5) * (a1 - a0) / n as f32;
                let door = k == n / 2 && d.doors.contains(&side);
                // La escalera tapa los huecos de su fachada
                let behind = d.stair == Some(side) && (a0 + 0.2..a0 + 7.0).contains(&q) && !door;
                if behind {
                    continue;
                }
                if door {
                    ops.push((q, 1.5, 0.0, 2.45));
                    self.waypoints.extend([at(d.r, side, q, 0.0, 1.1), at(d.r, side, q, 0.0, -1.2)]);
                    for s in [-1.0f32, 1.0] {
                        self.trim(d.r, side, (q + s * 0.75, q + s * 0.93), (0.0, 2.45), 0.05, BLUE);
                    }
                    self.trim(d.r, side, (q - 0.93, q + 0.93), (2.45, 2.66), 0.07, BLUE);
                } else if !d.doors.is_empty() {
                    ops.push((q, 0.95, 1.15, 2.2));
                    self.trim(d.r, side, (q - 0.6, q + 0.6), (1.03, 1.15), 0.09, BLUE);
                    self.trim(d.r, side, (q - 0.6, q + 0.6), (2.2, 2.32), 0.09, BLUE);
                } else if k == n / 2 {
                    self.sign(at(d.r, side, q, 1.18, 0.0), side.normal(), 6, 1.22);
                } else {
                    self.sign(at(d.r, side, q, 1.75, 0.0), side.normal(), 7, 0.95);
                }
                if d.floors > 1 {
                    self.sign(at(d.r, side, q, H + 1.7, 0.0), side.normal(), 7, 0.95);
                }
                // Cabezas de las vigas
                for f in 1..=d.floors {
                    for s in [-0.9f32, 0.0, 0.9] {
                        self.trim(d.r, side, (q + s - 0.07, q + s + 0.07), (f as f32 * H - 0.42, f as f32 * H - 0.28), 0.32, BEAM);
                    }
                }
            }
            if !d.doors.is_empty() {
                let (p0, p1, c) = if side.along_x() { (x0, x1, at(d.r, side, 0.0, 0.0, -t / 2.0).z) } else { (z0 + t, z1 - t, at(d.r, side, 0.0, 0.0, -t / 2.0).x) };
                self.wall(side.along_x(), p0, p1, c, t, 0.0, H - 0.25, ops.iter().map(|o| (o.0 - p0, o.1, o.2, o.3)).collect(), Mat::Plaster);
            }
            // Pretil de la azotea, con los pasos de escaleras y pasarelas
            let mut gaps: Vec<_> = d.gaps.iter().filter(|g| g.0 == side).map(|g| g.1).collect();
            if d.stair == Some(side) {
                gaps.push(a0 + 5.3);
            }
            let pt = 0.32;
            let (p0, p1, c) = if side.along_x() { (x0, x1, at(d.r, side, 0.0, 0.0, -pt / 2.0).z) } else { (z0 + pt, z1 - pt, at(d.r, side, 0.0, 0.0, -pt / 2.0).x) };
            self.wall(side.along_x(), p0, p1, c, pt, h, 0.85, gaps.iter().map(|g| (g - p0, 1.35, 0.0, 9.0)).collect(), Mat::Plaster);
        }
        for (x, z) in [(x0, z0), (x1 - 0.5, z0), (x0, z1 - 0.5), (x1 - 0.5, z1 - 0.5)] {
            self.add(v3(x, h + 0.85, z), v3(x + 0.5, h + 1.15, z + 0.5), Mat::Plaster);
        }
        let mid = v3((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
        if !d.doors.is_empty() {
            self.waypoints.push(mid);
            self.crate_at(inside[1] - 0.6, inside[3] - 0.6, 0.0);
            self.jar(inside[0] + 0.5, inside[2] + 0.5, 0.0);
            self.jar(inside[0] + 1.3, inside[2] + 0.45, 0.0);
        }
        if let Some(side) = d.stair {
            let (a0, _) = ends(d.r, side);
            let (n, run, w) = (10 * d.floors as usize, 0.36, 1.3);
            for k in 0..n {
                let q = a0 + 1.0 + k as f32 * run;
                self.add(at(d.r, side, q, 0.0, 0.0), at(d.r, side, q + run, h * (k + 1) as f32 / n as f32, w), Mat::Plaster);
            }
            self.add(at(d.r, side, a0 + 4.6, 0.0, 0.0), at(d.r, side, a0 + 6.0, h, w), Mat::Plaster);
            self.waypoints.extend([at(d.r, side, a0 + 0.2, 0.0, w * 0.5), at(d.r, side, a0 + 5.3, h, w * 0.5), at(d.r, side, a0 + 5.3, h, -1.2)]);
        }
        if d.stair.is_some() || !d.gaps.is_empty() {
            self.waypoints.push(mid + V3::UP * h);
            for &(side, q) in d.gaps {
                self.waypoints.push(at(d.r, side, q, h, -1.0));
            }
        }
    }

    /// Pasarela de tablones entre dos azoteas.
    fn plank(&mut self, a: V3, b: V3) {
        let side = if (b - a).x.abs() > (b - a).z.abs() { V3::Z } else { V3::X } * 0.55;
        self.add(a - side - V3::UP * 0.12, b + side, Mat::Wood);
        self.waypoints.push((a + b) * 0.5);
    }

    pub(crate) fn jar(&mut self, x: f32, z: f32, y: f32) {
        self.add_hidden(v3(x - 0.27, y, z - 0.27), v3(x + 0.27, y + 0.85, z + 0.27), Mat::Stone);
        self.props.push(Prop::Jar(v3(x, y, z)));
    }

    pub(crate) fn palm(&mut self, x: f32, z: f32) {
        self.add_hidden(v3(x - 0.2, 0.0, z - 0.2), v3(x + 0.2, 5.0, z + 0.2), Mat::Bark);
        self.props.push(Prop::Palm { pos: v3(x, 0.0, z), h: 5.6 + 2.2 * hash3(v3(x, 1.0, z)) });
    }

    /// Puesto del zoco: cuatro palos y un toldo. El toldo para las balas: así
    /// tapa lo mismo a las personas que a los bots.
    fn stall(&mut self, x: f32, z: f32, along_x: bool, col: [f32; 3]) {
        let (hx, hz) = if along_x { (2.0, 1.2) } else { (1.2, 2.0) };
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let p = v3(x + sx * hx, 0.0, z + sz * hz);
            self.add(p - v3(0.06, 0.0, 0.06), p + v3(0.06, 2.5, 0.06), Mat::Wood);
        }
        let (a, b) = (v3(x - hx - 0.25, 2.5, z - hz - 0.25), v3(x + hx + 0.25, 2.56, z + hz + 0.25));
        self.add_hidden(a, b, Mat::Wood);
        // Franjas del toldo
        for k in 0..6 {
            let (f0, f1) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
            let (p, q) = if along_x { (v3(lerp(a.x, b.x, f0), a.y, a.z), v3(lerp(a.x, b.x, f1), b.y, b.z)) } else { (v3(a.x, a.y, lerp(a.z, b.z, f0)), v3(b.x, b.y, lerp(a.z, b.z, f1))) };
            self.cloth(p, q, if k % 2 == 0 { col } else { [0.92, 0.86, 0.72] });
        }
        let (cx, cz) = if along_x { (1.5, 0.4) } else { (0.4, 1.5) };
        self.add(v3(x - cx, 0.0, z - cz), v3(x + cx, 0.85, z + cz), Mat::Wood);
        self.cloth(v3(x - cx - 0.03, 0.5, z - cz - 0.03), v3(x + cx + 0.03, 0.88, z + cz + 0.03), col);
    }

    /// Fila de ghorfas: graneros abovedados de dos alturas; abajo se entra.
    /// `front` es la fachada de las puertas.
    fn ghorfas(&mut self, r: [f32; 4], n: usize, front: Side) {
        let [x0, x1, z0, z1] = r;
        let (a0, a1) = ends(r, front);
        let w = (a1 - a0) / n as f32;
        let (h1, h2, t) = (2.75, 5.0, 0.35);
        self.add(v3(x0, h1, z0), v3(x1, h2, z1), Mat::Plaster);
        let depth = if front.along_x() { z1 - z0 } else { x1 - x0 };
        self.add(at(r, front, a0, 0.0, -depth), at(r, front, a1, h1, -depth + t), Mat::Plaster);
        for k in 0..=n {
            let q = (a0 + k as f32 * w).clamp(a0 + t * 0.5, a1 - t * 0.5);
            self.add(at(r, front, q - t * 0.5, 0.0, -depth + t), at(r, front, q + t * 0.5, h1, 0.0), Mat::Plaster);
        }
        for k in 0..n {
            let q = a0 + (k as f32 + 0.5) * w;
            self.waypoints.extend([at(r, front, q, 0.0, 1.0), at(r, front, q, 0.0, -depth * 0.5)]);
            self.sign(at(r, front, q, h1 + 1.12, 0.0), front.normal(), 6, 0.95);
            // Dintel y peldaños volados, como en los ksar de verdad
            self.trim(r, front, (q - w * 0.5 + 0.2, q + w * 0.5 - 0.2), (h1 - 0.3, h1 - 0.12), 0.1, BEAM);
            self.trim(r, front, (q + w * 0.36, q + w * 0.36 + 0.35), (h1 + 0.25, h1 + 0.37), 0.4, BEAM);
            let (a, b) = (at(r, front, q, h2, 0.06), at(r, front, q, h2, -depth - 0.06));
            self.props.push(Prop::Vault { a, b, r: w * 0.5 });
            for (f, y0, y1) in [(0.46, 0.0, 0.4), (0.36, 0.4, 0.75)] {
                self.add_hidden(at(r, front, q - w * f, h2 + w * 0.5 * y0, 0.0), at(r, front, q + w * f, h2 + w * 0.5 * y1, -depth), Mat::Roof);
            }
        }
    }

    fn dome(&mut self, c: V3, r: f32) {
        for (f, y0, y1) in [(0.86, 0.0, 0.45), (0.62, 0.45, 0.75), (0.35, 0.75, 0.95)] {
            self.add_hidden(c + v3(-r * f, r * y0, -r * f), c + v3(r * f, r * y1, r * f), Mat::Roof);
        }
        self.props.push(Prop::Dome { c, r });
    }

    /// Excava cuartos `[x0, x1, z0, z1]`, con techo o al aire. Los muros van por dentro
    /// del hoyo y se abren donde se juntan dos.
    pub(crate) fn dig(&mut self, rooms: &[([f32; 4], bool)], mat: Mat) {
        let (y, t) = (DEN_Y, 0.5);
        for &(r, roof) in rooms {
            self.pits.push(Aabb::new(v3(r[0], y, r[2]), v3(r[1], 0.0, r[3])));
            if roof {
                self.add(v3(r[0], -0.45, r[2]), v3(r[1], 0.0, r[3]), Mat::Ground);
            }
            for side in SIDES {
                let (a0, a1) = ends(r, side);
                let doors: Vec<_> = rooms
                    .iter()
                    .filter(|o| o.0 != r)
                    .filter_map(|&(o, _)| {
                        let touch = (at(r, side, 0.0, 0.0, 0.0) - at(o, opposite(side), 0.0, 0.0, 0.0)).len() < 0.01;
                        let (b0, b1) = ends(o, side);
                        let (lo, hi) = (a0.max(b0), a1.min(b1));
                        (touch && hi - lo > 1.0).then_some(((lo + hi) * 0.5 - a0, hi - lo - 2.0 * t, 0.0, 2.45))
                    })
                    .collect();
                let c = at(r, side, 0.0, 0.0, -t * 0.5);
                let c = if side.along_x() { c.z } else { c.x };
                let (p0, p1) = if side.along_x() { (a0, a1) } else { (a0 + t, a1 - t) };
                self.wall(side.along_x(), p0, p1, c, t, y, -y - 0.45, doors.into_iter().map(|o| (o.0 + a0 - p0, o.1, o.2, o.3)).collect(), mat);
                if !roof {
                    self.add(at(r, side, a0, -0.45, 0.0), at(r, side, a1, 0.0, -t), mat);
                }
            }
        }
    }

    /// Escalera del fondo de lo excavado a la calle.
    pub(crate) fn dig_steps(&mut self, x0: f32, x1: f32, from: f32, dir: f32, run: f32) {
        let (y, n) = (DEN_Y, 10);
        for k in 0..n {
            let z = from + dir * k as f32 * run;
            self.add(v3(x0, y, z), v3(x1, y - y * (k + 1) as f32 / n as f32, z + dir * run), Mat::Plaster);
        }
        let (m, end) = ((x0 + x1) * 0.5, from + dir * n as f32 * run);
        self.waypoints.extend([v3(m, y, from - dir * 0.8), v3(m, 0.0, end + dir * 0.7)]);
    }

    /// Vivienda excavada: patio, dos cuartos y dos túneles que salen al zoco.
    fn den(&mut self) {
        let y = DEN_Y;
        // [x0, x1, z0, z1] y si lleva techo
        let rooms: [([f32; 4], bool); 7] = [
            ([-9.0, 9.0, -7.0, 7.0], false),
            ([-16.0, -9.0, -3.0, 3.0], true),
            ([9.0, 16.0, -3.0, 3.0], true),
            ([-8.0, -5.0, -20.0, -7.0], true),
            ([-8.0, -5.0, -26.0, -20.0], false),
            ([5.0, 8.0, 7.0, 20.0], true),
            ([5.0, 8.0, 20.0, 26.0], false),
        ];
        self.dig(&rooms, Mat::Plaster);
        self.dig_steps(-7.5, -5.5, -20.9, -1.0, 0.46);
        self.dig_steps(5.5, 7.5, 20.9, 1.0, 0.46);
        self.dig_steps(6.9, 8.5, -1.6 + 3.8, 1.0, 0.38);
        self.waypoints.extend([v3(-6.5, y, -8.2), v3(-6.5, y, -13.5), v3(-6.5, y, -5.0), v3(6.5, y, 8.2), v3(6.5, y, 13.5), v3(5.6, y, 5.2)]);
        self.waypoints.extend([v3(-12.5, y, 0.0), v3(-7.6, y, 0.0), v3(12.5, y, 0.0), v3(7.6, y, 0.0), v3(0.0, y, 0.0), v3(0.0, y, -5.0), v3(-4.0, y, 4.5), v3(3.0, y, -4.0)]);
        // Pretil a ras de plaza, con el paso de la escalera del patio
        for (along, a0, a1, c, ops) in [
            (true, -9.0f32, 9.0f32, -6.75f32, vec![]),
            (true, -9.0, 9.0, 6.75, vec![(16.7f32, 1.7f32, 0.0f32, 9.0f32)]),
            (false, -6.5, 6.5, -8.75, vec![]),
            (false, -6.5, 6.5, 8.75, vec![]),
            (false, -26.0, -20.0, -7.75, vec![]),
            (false, -26.0, -20.0, -5.25, vec![]),
            (true, -8.0, -5.0, -19.75, vec![]),
            (false, 20.0, 26.0, 7.75, vec![]),
            (false, 20.0, 26.0, 5.25, vec![]),
            (true, 5.0, 8.0, 19.75, vec![]),
        ] {
            self.wall(along, a0, a1, c, 0.5, 0.0, 0.8, ops, Mat::Plaster);
        }
        for (x, z) in [(-3.0, -5.9), (-2.2, -6.0), (3.4, 5.9), (-8.0, 4.8), (14.9, 1.9), (-14.9, -1.9)] {
            self.jar(x, z, y);
        }
        self.add(v3(-2.2, y, 1.6), v3(-0.6, y + 0.9, 2.6), Mat::Wood);
        self.add(v3(2.2, y, -1.8), v3(3.1, y + 0.9, -0.9), Mat::Wood);
        let den = [-8.5, 8.5, -6.5, 6.5];
        for (side, q) in [(Side::S, 2.0), (Side::N, -3.0)] {
            self.sign(at(den, side, q, y + 1.18, -0.01), -side.normal(), 6, 1.2);
            self.sign(at(den, side, q + 2.6, y + 1.5, -0.01), -side.normal(), 8, 1.5);
        }
    }

    pub fn tunis() -> World {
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
            flag_bases: [v3(5.5, 0.0, -58.5), v3(-5.5, 0.0, 58.5)],
            bomb_sites: [v3(-32.5, 0.0, -4.0), v3(39.0, 0.0, 4.0)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: TUNIS,
            scene: None,
        };

        // ---- Barrios: el del norte es el del sur girado media vuelta
        type Row = ([f32; 4], u8, &'static [Side], Option<Side>, &'static [(Side, f32)]);
        let quarter: [Row; 14] = [
            ([-60.0, -48.0, -55.0, -45.0], 1, &[], None, &[]),
            ([-43.0, -31.0, -55.0, -45.0], 1, &[E, N], Some(W), &[(E, -47.0)]),
            ([-26.0, -14.0, -55.0, -45.0], 1, &[], None, &[(W, -47.0), (N, -23.0)]),
            ([-9.0, 3.0, -55.0, -45.0], 2, &[], None, &[]),
            ([8.0, 20.0, -55.0, -45.0], 1, &[N, W], None, &[]),
            ([25.0, 37.0, -55.0, -45.0], 1, &[], Some(W), &[(N, 34.0)]),
            ([42.0, 58.0, -55.0, -45.0], 1, &[N, S], None, &[]),
            ([-56.0, -44.0, -40.0, -28.0], 1, &[S, E], Some(E), &[]),
            ([-38.0, -24.0, -40.0, -29.0], 2, &[], None, &[]),
            ([-19.0, -11.0, -40.0, -30.0], 1, &[S, N], None, &[]),
            ([-4.0, 8.0, -40.0, -29.0], 1, &[N, S], Some(E), &[]),
            ([14.0, 26.0, -40.0, -28.0], 1, &[E, N], None, &[(E, -32.0)]),
            ([32.0, 44.0, -40.0, -30.0], 1, &[], None, &[(W, -32.0), (S, 34.0)]),
            ([49.0, 60.0, -40.0, -28.0], 2, &[], None, &[]),
        ];
        for (r, floors, doors, stair, gaps) in quarter {
            w.dar(Dar { r, floors, doors, stair, gaps });
            let doors: Vec<_> = doors.iter().copied().map(opposite).collect();
            let gaps: Vec<_> = gaps.iter().map(|g| (opposite(g.0), -g.1)).collect();
            w.dar(Dar { r: turn(r), floors, doors: &doors, stair: stair.map(opposite), gaps: &gaps });
        }
        for s in [1.0f32, -1.0] {
            let p = |x: f32, z: f32| v3(x * s, H, z * s);
            w.plank(p(-31.32, -47.0), p(-25.68, -47.0));
            w.plank(p(25.68, -32.0), p(32.32, -32.0));
            w.plank(p(34.0, -45.32), p(34.0, -39.68));
        }

        w.den();

        // ---- Mezquita: sala de oración con cúpula, alminar cuadrado y patio
        let hall = [-57.0, -41.0, -8.0, 8.0];
        let (t, hh) = (0.55, 5.2);
        let arch = |q: f32| (q, 2.2, 0.0, 3.5);
        w.wall(false, -8.0, 8.0, -41.0 - t / 2.0, t, 0.0, hh, vec![arch(3.0), arch(8.0), arch(13.0)], Mat::Plaster);
        w.wall(false, -8.0, 8.0, -57.0 + t / 2.0, t, 0.0, hh, vec![(4.0, 0.9, 2.4, 3.8), (12.0, 0.9, 2.4, 3.8)], Mat::Plaster);
        for (z, s) in [(-8.0 + t / 2.0, S), (8.0 - t / 2.0, N)] {
            w.wall(true, -57.0 + t, -41.0 - t, z, t, 0.0, hh, vec![(4.0, 0.9, 2.2, 3.6), (9.0, 1.7, 0.0, 2.8)], Mat::Plaster);
            w.waypoints.extend([at(hall, s, -47.45, 0.0, 1.1), at(hall, s, -47.45, 0.0, -1.6)]);
        }
        w.add(v3(-57.0, hh, -8.0), v3(-41.0, hh + 0.35, 8.0), Mat::Plaster);
        w.add(v3(-53.5, hh + 0.35, -4.5), v3(-44.5, hh + 1.5, 4.5), Mat::Plaster);
        w.dome(v3(-49.0, hh + 1.45, 0.0), 4.2);
        for (x, z) in [(-52.5, -3.2), (-45.5, -3.2), (-52.5, 3.2), (-45.5, 3.2)] {
            w.add(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, hh, z + 0.3), Mat::Ashlar);
        }
        for z in [-5.0f32, 0.0, 5.0] {
            for s in [-1.0f32, 1.0] {
                w.trim(hall, E, (z + s * 1.1, z + s * 1.35), (0.0, 3.5), 0.08, OCHRE);
            }
            w.trim(hall, E, (z - 1.35, z + 1.35), (3.5, 3.8), 0.1, OCHRE);
            w.waypoints.extend([v3(-39.8, 0.0, z), v3(-42.8, 0.0, z)]);
        }
        w.trim(hall, E, (-8.0, 8.0), (4.5, 4.7), 0.07, BLUE);
        w.waypoints.extend([v3(-49.0, 0.0, 0.0), v3(-49.0, 0.0, -5.5), v3(-49.0, 0.0, 5.5)]);
        let mina = [-39.5, -35.5, 9.5, 13.5];
        w.add(v3(mina[0], 0.0, mina[2]), v3(mina[1], 15.0, mina[3]), Mat::Plaster);
        w.add(v3(mina[0] - 0.25, 15.0, mina[2] - 0.25), v3(mina[1] + 0.25, 15.4, mina[3] + 0.25), Mat::Ashlar);
        w.add(v3(-38.6, 15.4, 10.4), v3(-36.4, 18.4, 12.6), Mat::Plaster);
        w.props.push(Prop::Dome { c: v3(-37.5, 18.35, 11.5), r: 1.15 });
        for side in SIDES {
            let (a, b) = ends(mina, side);
            let q = (a + b) * 0.5;
            for y in [6.0f32, 12.2] {
                w.sign(at(mina, side, q, y, 0.0), side.normal(), 7, 1.1);
            }
            w.trim(mina, side, (a, b), (9.0, 9.25), 0.06, BLUE);
            w.trim(mina, side, (a, b), (14.2, 14.45), 0.06, OCHRE);
        }
        w.sign(at(mina, S, -37.5, 1.18, 0.0), -V3::Z, 6, 1.22);
        for (along, a0, a1, c, ops) in [
            (true, -40.5f32, -26.0f32, -14.0f32, vec![(8.0f32, 3.4f32, 0.0f32, 9.0f32)]),
            (true, -35.5, -26.0, 14.0, vec![(5.0, 3.4, 0.0, 9.0)]),
            (false, -14.0, 14.0, -26.0, vec![(8.0, 3.4, 0.0, 9.0), (20.5, 4.0, 0.0, 9.0)]),
        ] {
            w.wall(along, a0, a1, c, 0.4, 0.0, 2.3, ops, Mat::Plaster);
        }
        w.waypoints.extend([v3(-32.5, 0.0, -14.0), v3(-30.5, 0.0, 14.0), v3(-26.0, 0.0, -6.0), v3(-26.0, 0.0, 6.5)]);
        // Fuente del patio
        let f = v3(-31.5, 0.0, 3.0);
        for (a, b) in [((-1.3, -1.3), (1.3, -1.0)), ((-1.3, 1.0), (1.3, 1.3)), ((-1.3, -1.0), (-1.0, 1.0)), ((1.0, -1.0), (1.3, 1.0))] {
            w.add(f + v3(a.0, 0.0, a.1), f + v3(b.0, 0.75, b.1), Mat::Ashlar);
        }
        w.add(f + v3(-1.0, 0.0, -1.0), f + v3(1.0, 0.45, 1.0), Mat::Stone);
        w.add(f + v3(-0.2, 0.45, -0.2), f + v3(0.2, 1.3, 0.2), Mat::Ashlar);

        // ---- Ksar: patio cerrado de graneros
        w.ghorfas([33.0, 54.0, 9.0, 14.5], 7, S);
        w.ghorfas([33.0, 48.0, -14.5, -9.0], 5, N);
        w.ghorfas([27.5, 33.0, -14.5, -2.6], 4, E);
        w.ghorfas([27.5, 33.0, 2.6, 14.5], 4, E);
        w.add(v3(28.0, 2.9, -2.6), v3(32.5, 3.6, 2.6), Mat::Plaster);
        w.wall(false, -14.5, 14.5, 56.0, 0.5, 0.0, 2.6, vec![(8.5, 3.4, 0.0, 9.0), (21.0, 3.4, 0.0, 9.0)], Mat::Plaster);
        w.waypoints.extend([v3(26.2, 0.0, 0.0), v3(30.3, 0.0, 0.0), v3(34.6, 0.0, 0.0), v3(56.0, 0.0, -6.0), v3(56.0, 0.0, 6.5), v3(50.5, 0.0, -12.0)]);
        w.tank(v3(46.5, 0.0, -2.5));

        // ---- Zoco: dos calles de puestos a los lados de la plaza
        for (x, z, along, col) in [(-15.5, -12.0, true, RED), (-3.0, -11.5, true, OCHRE), (15.5, -11.5, true, BLUE), (18.0, -23.0, true, RED), (-20.0, -22.5, true, OCHRE), (19.0, 1.0, false, OCHRE)] {
            w.stall(x, z, along, col);
            w.stall(-x, -z, along, if col == RED { BLUE } else { RED });
        }
        // ---- Nidos, parapetos y trastos
        for (x, z, side) in [(9.5f32, -17.5f32, 0u8), (-9.5, 17.5, 1), (-36.0, -20.5, 0), (36.0, 20.5, 1)] {
            let s = if side == 0 { 1.0 } else { -1.0 };
            w.sandbags(v3(x - 1.5, 0.0, z - 0.4), v3(x + 1.5, 1.05, z + 0.4));
            w.turrets.push(Turret { pos: v3(x, 1.17, z), stand: v3(x, 0.0, z - s * 1.15), yaw: s * FRAC_PI_2, side, carried: false });
        }
        for s in [1.0f32, -1.0] {
            for (x, z, along) in [(-30.0, -20.5, true), (44.0, -20.5, true), (28.0, -42.5, false), (-21.5, -42.5, true), (4.0, -26.0, true), (-22.5, -9.0, false), (52.0, -23.5, true), (-58.5, -21.0, true), (11.0, -43.0, true), (-47.0, -42.6, true)] {
                let (hx, hz) = if along { (1.4, 0.4) } else { (0.4, 1.4) };
                w.sandbags(v3(x * s - hx, 0.0, z * s - hz), v3(x * s + hx, 1.05, z * s + hz));
            }
            for (x, z, l) in [(-28.5, -33.0, 0.0), (10.0, -34.6, 0.0), (22.6, -20.0, 0.0), (22.6, -19.1, 0.0), (22.6, -19.6, 1.0), (47.0, -38.0, 0.0), (-45.5, -47.0, 0.0), (5.4, -47.0, 0.0), (5.4, -47.9, 0.0), (-59.0, -36.0, 0.0), (39.5, -51.0, 0.0), (60.5, -50.0, 0.0), (-41.8, -30.0, 0.0)] {
                w.crate_at(x * s, z * s, l);
            }
            for (x, z) in [(-13.4, -27.5), (-12.6, -27.9), (-18.0, -13.5), (23.4, -44.0), (30.6, -29.0), (-29.0, -43.9), (-8.0, -43.8), (54.5, -43.8), (-3.0, -13.6)] {
                w.jar(x * s, z * s, 0.0);
            }
            for (x, z) in [(-21.5, -26.5), (21.0, -14.5), (-57.5, -24.5), (57.0, -25.0), (-16.5, -57.5), (30.0, -58.0), (45.0, -26.0), (-52.0, -58.0), (11.0, -22.5), (29.5, -36.5)] {
                w.palm(x * s, z * s);
            }
            let c = v3(-49.0 * s, 0.0, -20.5 * s);
            w.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(c));
            for (x, z) in [(12.5, -20.5), (-23.3, -31.0), (47.4, -30.5)] {
                w.add_hidden(v3(x * s - 0.3, 0.0, z * s - 0.3), v3(x * s + 0.3, 0.9, z * s + 0.3), Mat::Metal);
                w.props.push(Prop::Barrel(v3(x * s, 0.0, z * s)));
            }
        }
        for (x, z) in [(-28.5, -11.0), (-28.5, 10.5), (-37.5, -11.0), (36.5, -6.0), (51.5, 6.0)] {
            w.palm(x, z);
        }
        for (x, z) in [(35.0, 7.6), (35.8, 7.9), (47.0, 7.7), (39.0, -7.7), (52.8, -8.0)] {
            w.jar(x, z, 0.0);
        }
        // Alfombras a la venta en las fachadas del zoco
        for (r, side, q) in [([-4.0f32, 8.0f32, -40.0f32, -29.0f32], N, 6.6f32), ([14.0, 26.0, -40.0, -28.0], N, 24.6), ([-38.0, -24.0, -40.0, -29.0], N, -26.0)] {
            w.sign(at(r, side, q, 1.6, 0.02), side.normal(), 8, 1.5);
            w.sign(at(turn(r), opposite(side), -q, 1.6, 0.02), -side.normal(), 8, 1.5);
        }

        // Telón: más pueblo alrededor, al que no se llega
        for k in 0..13 {
            let a = -66.0 + k as f32 * 10.0;
            for (s, r) in [(1.0, [-74.0, -64.0, a, a + 9.6]), (2.0, [64.0, 74.0, a, a + 9.6]), (3.0, [a, a + 9.6, -74.0, -64.0]), (4.0, [a, a + 9.6, 64.0, 74.0])] {
                let h = 3.2 + 3.4 * hash3(v3(a, s, 1.0));
                w.add(v3(r[0], 0.0, r[2]), v3(r[1], h, r[3]), Mat::Plaster);
                let side = [E, W, N, S][s as usize - 1];
                let q = a + 3.0 + 3.0 * hash3(v3(a, s, 2.0));
                w.sign(at(r, side, q, 1.18, 0.0), side.normal(), 6, 1.22);
                w.sign(at(r, side, q + 2.4, 1.9, 0.0), side.normal(), 7, 0.95);
                if h > 5.5 && s != 1.0 {
                    w.props.push(Prop::Dome { c: v3((r[0] + r[1]) * 0.5, h - 0.05, (r[2] + r[3]) * 0.5), r: 2.6 });
                }
            }
        }

        w.fires = vec![(v3(46.5, 1.8, -1.5), 0.55), (v3(-90.0, 4.0, 110.0), 2.4), (v3(130.0, 4.0, 40.0), 2.2)];
        for k in 0..12 {
            let x = -57.5 + k as f32 * 10.4;
            w.allied_spawns.push(v3(x, 0.0, -60.5));
            w.axis_spawns.push(v3(-x, 0.0, 60.5));
        }
        w.finish();
        w
    }
}
