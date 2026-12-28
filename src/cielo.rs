//! Lo que pasa en el cielo y no decide nada: lluvia, aviones, antiaéreos y su artillería.

use super::*;

/// Cada cuánto pasan los aviones, y qué parte de ese tiempo se ven
const PASS: f32 = 38.0;
const SEEN: f32 = 0.6;

/// Hacia dónde vuelan y dónde va el primero; nada, si ahora no hay.
pub fn planes_at(t: f32) -> Option<(V3, V3)> {
    let u = (t / PASS).fract();
    let dir = v3(0.9, 0.0, 0.43).norm();
    (u <= SEEN).then(|| (v3(-20.0, 78.0, 90.0) + dir * lerp(-330.0, 330.0, u / SEEN), dir))
}

/// Dónde están los antiaéreos: fuera del mapa, a su alrededor
const GUNS_AT: [V3; 4] = [v3(-150.0, 0.0, 130.0), v3(140.0, 0.0, 165.0), v3(30.0, 0.0, -195.0), v3(-175.0, 0.0, -90.0)];
/// Entre estallido y estallido alrededor de los aviones
const FLAK: f32 = 0.45;

fn hash(a: f32, b: f32) -> f32 {
    deia::math::hash3(v3(a, b, 3.0))
}

/// Trazadoras que suben de lejos y nubecillas negras alrededor de los aviones.
pub fn anti_air(g: &mut Geo, cam: &Cam, t: f32) {
    let right = cam.fwd.cross(cam.up).norm();
    let up = right.cross(cam.fwd).norm();
    for (k, &at) in GUNS_AT.iter().enumerate() {
        // Cada pieza dispara una ráfaga y descansa
        let every = 10.0 + 2.7 * k as f32;
        let (n, u) = ((t / every).floor(), t % every);
        g.set(geo::m::GLOW);
        for j in 0..18 {
            let shot = j as f32 * 0.17;
            let age = u - shot;
            if !(0.0..2.2).contains(&age) {
                continue;
            }
            let target = planes_at(t - age).map_or(v3((hash(n, k as f32) - 0.5) * 160.0, 120.0, (hash(n, k as f32 + 9.0) - 0.5) * 160.0), |p| p.0 + p.1 * 40.0);
            let sway = v3(hash(n, shot) - 0.5, hash(n, shot + 5.0) - 0.5, hash(shot, n) - 0.5) * 26.0;
            let d = (target + sway - at).norm();
            let p = at + d * (170.0 * age) - V3::UP * (4.0 * age * age);
            let side = d.cross((p - cam.eye).norm()).norm() * 0.22;
            let a = (1.0 - age / 2.2).powf(0.5);
            g.quad_n([p - side, p + side, p + side - d * 8.0, p - side - d * 8.0], -cam.fwd, if k % 2 == 0 { [1.0, 0.72, 0.36, a] } else { [1.0, 0.92, 0.55, a] });
        }
    }
    let now = (t / FLAK).floor();
    for k in 0..10 {
        let n = now - k as f32;
        let Some((lead, _)) = planes_at(n * FLAK) else { continue };
        let age = t - n * FLAK;
        let p = lead + v3(hash(n, 1.0) - 0.5, (hash(n, 2.0) - 0.5) * 0.5, hash(n, 3.0) - 0.5) * 70.0 + V3::X * (age * 1.5);
        if age < 0.09 {
            g.set(geo::m::GLOW);
            g.billboard(p, right, up, 3.4, [1.0, 0.80, 0.42, 1.0], 0.0);
        }
        g.set(geo::m::SMOKE);
        for i in 0..3 {
            let o = right * ((hash(n, 4.0 + i as f32) - 0.5) * 2.6) + up * ((hash(n, 7.0 + i as f32) - 0.5) * 2.2);
            g.billboard(p + o, right, up, 1.6 + 1.1 * age.min(2.5), [0.16, 0.16, 0.18, 0.85 * (1.0 - age / 4.6).max(0.0)], hash(n, i as f32));
        }
    }
}

/// ¿Acaba de estallar uno junto a los aviones? (para que se oiga)
pub fn flak_burst(t: f32, dt: f32) -> bool {
    (t / FLAK).floor() != ((t - dt) / FLAK).floor() && planes_at(t).is_some()
}

/// Altura de lo que cubre este punto; cero, si está al raso.
pub fn roof(roofs: &[f32], p: V3) -> f32 {
    let cell = |x: f32| ((x + ROOFS as f32 * 0.5) as i32).clamp(0, ROOFS as i32 - 1) as usize;
    roofs.get(cell(p.z) * ROOFS + cell(p.x)).copied().unwrap_or(0.0).max(0.0)
}

/// Lluvia alrededor de la cámara (`k`, de 0 a 1) y salpicaduras donde cae.
pub fn rainfall(g: &mut Geo, roofs: &[f32], cam: &Cam, t: f32, k: f32) {
    if k < 0.02 || roofs.is_empty() {
        return;
    }
    const BOX: f32 = 18.0;
    let wrap = |a: f32, c: f32| c + (a - c + BOX * 0.5).rem_euclid(BOX) - BOX * 0.5;
    let fall = v3(1.6, -17.0, 0.7);
    let d = fall.norm();
    // Con aumento, las gotas de cerca serían barrotes
    let zoom = (cam.fov / 60.0).min(1.0);
    g.set(geo::m::GLOW);
    for i in 0..(1100.0 * k) as usize {
        let h = |q: f32| hash(i as f32, q);
        let q = v3(h(1.0), h(2.0), h(3.0)) * BOX + fall * (t * (0.9 + 0.2 * h(4.0)));
        let p = v3(wrap(q.x, cam.eye.x), wrap(q.y, cam.eye.y), wrap(q.z, cam.eye.z));
        let to = p - cam.eye;
        let far = to.len();
        if far < 1.6 / zoom || to.dot(cam.fwd) < 0.0 || p.y < roof(roofs, p) {
            continue;
        }
        let side = d.cross(to / far).norm() * (0.0030 + 0.0017 * far) * zoom;
        let a = (0.30 + 0.24 * k) * (1.0 - far / (BOX * 0.62)).clamp(0.0, 1.0);
        let tail = p - d * (0.55 + 0.40 * h(5.0));
        g.quad_n([p - side, p + side, tail + side, tail - side], -cam.fwd, [0.80, 0.86, 0.93, a]);
    }
    g.set(geo::m::SOFT);
    for i in 0..(110.0 * k) as usize {
        let u = t * 2.4 + hash(i as f32, 11.0);
        let (n, u) = (u.floor(), u.fract());
        let p = cam.eye + v3(hash(i as f32, n) - 0.5, 0.0, hash(n, i as f32 + 0.5) - 0.5) * 20.0;
        let y = roof(roofs, p);
        if y > cam.eye.y {
            continue;
        }
        g.billboard(v3(p.x, y + 0.03, p.z), V3::X, V3::Z, 0.04 + 0.13 * u, [0.90, 0.94, 0.98, 0.65 * (1.0 - u)], 0.0);
    }
}

/// Casco que salta de una cabeza y rueda por el suelo.
pub struct Hat {
    pub nation: u8,
    pub pos: V3,
    pub vel: V3,
    pub axis: V3,
    pub up: V3,
    pub spin: f32,
    pub floor: f32,
    pub t: f32,
}

impl Hat {
    /// `from`: de dónde ha venido el tiro.
    pub fn pop(nation: u8, head: V3, from: V3, world: &World, rng: &mut Rng) -> Hat {
        let away = (head - from).flat().norm();
        let floor = world.raycast(head, -V3::UP, 12.0).map_or(0.0, |t| head.y - t);
        let vel = away * rng.range(1.2, 2.6) + V3::UP * rng.range(2.2, 3.4) + rng.dir() * 0.5;
        Hat { nation, pos: head, vel, axis: (away.cross(V3::UP) * -1.0 + rng.dir() * 0.3).norm(), up: V3::UP, spin: rng.range(6.0, 11.0), floor, t: 0.0 }
    }

    pub fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.vel.len() < 0.05 && self.pos.y <= self.floor + 0.02 {
            return;
        }
        self.vel.y -= 9.8 * dt;
        self.pos += self.vel * dt;
        let (sin, cos) = (self.spin * dt).sin_cos();
        self.up = (self.up * cos + self.axis.cross(self.up) * sin).norm();
        if self.pos.y < self.floor {
            self.pos.y = self.floor;
            self.vel = v3(self.vel.x * 0.5, -self.vel.y * 0.35, self.vel.z * 0.5);
            self.spin *= 0.5;
            if self.vel.y < 0.4 {
                // Se queda boca abajo o de pie, según cómo caiga
                (self.vel, self.spin) = (V3::ZERO, 0.0);
                self.up = (self.up * 0.35 + V3::UP * if self.up.y < 0.0 { -1.0 } else { 1.0 }).norm();
            }
        }
    }

    pub fn draw(&self, g: &mut Geo) {
        let f = if self.up.x.abs() < 0.9 { V3::X } else { V3::Z };
        let r = f.cross(self.up).norm();
        // La pieza tiene el origen en el cuello: se baja para que apoye el casco
        figura::helmet(g, self.nation, self.pos - self.up * if self.up.y < 0.0 { 0.36 } else { 0.16 }, [r, self.up, self.up.cross(r)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_casco_acaba_quieto_en_el_suelo() {
        let w = World::village();
        let mut rng = Rng::new(4);
        for k in 0..20 {
            let head = w.allied_spawns[k % w.allied_spawns.len()] + V3::UP * 1.6;
            let mut h = Hat::pop(0, head, head + V3::from_yaw(k as f32) * 20.0, &w, &mut rng);
            for _ in 0..600 {
                h.step(1.0 / 60.0);
            }
            assert!(h.vel.len() < 0.05 && (h.pos.y - h.floor).abs() < 0.05 && h.pos.dist(head) < 9.0, "{:?} {:?}", h.pos, h.vel);
        }
    }

    #[test]
    fn la_antiaerea_solo_revienta_con_aviones() {
        let bursts: Vec<f32> = (0..(PASS * 60.0) as usize).map(|k| k as f32 / 60.0).filter(|&t| flak_burst(t, 1.0 / 60.0)).collect();
        assert!((40..60).contains(&bursts.len()) && bursts.iter().all(|&t| planes_at(t).is_some()), "{}", bursts.len());
    }
}
