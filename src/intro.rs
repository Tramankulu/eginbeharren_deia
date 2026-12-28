//! Intro del juego: los tiros y las explosiones marcan el ritmo de `assets/sonidos/intro.ogg`.
//!
//! No es un vídeo: la dibuja el juego, en el mapa del menú, con los golpes de
//! `assets/intro.txt` (los dos archivos los escribe `tools/intro.py`).

use super::*;
use std::f32::consts::FRAC_PI_2;

const BEATS: &str = include_str!("../assets/intro.txt");
/// Lo que dura un compás, a 132 pulsos por minuto
const BAR: f32 = 240.0 / 132.0;
/// Desde aquí, el título
const TITLE: f32 = 8.0 * BAR;
pub const LONG: f32 = TITLE + 3.6;

struct Intro {
    t: f32,
    beats: Vec<(f32, char, f32)>,
    next: usize,
    /// Cuándo sonó por última vez cada instrumento, y cuántas veces
    last: HashMap<char, (f32, u32)>,
}

impl Intro {
    fn new() -> Intro {
        let beats = BEATS
            .lines()
            .filter_map(|l| {
                let mut p = l.split_whitespace();
                Some((p.next()?.parse().ok()?, p.next()?.chars().next()?, p.next()?.parse().ok()?))
            })
            .collect();
        Intro { t: 0.0, beats, next: 0, last: HashMap::new() }
    }
    fn age(&self, k: char) -> f32 {
        self.last.get(&k).map_or(99.0, |l| self.t - l.0)
    }
    fn count(&self, k: char) -> u32 {
        self.last.get(&k).map_or(0, |l| l.1)
    }
    /// Compás y pulso (0..4) en curso
    fn at(&self) -> (usize, f32) {
        ((self.t / BAR) as usize, (self.t / BAR).fract() * 4.0)
    }
}

/// Los cuatro tiradores: instrumento, nación y arma
const GUNNERS: [(char, u8, GunKind); 4] = [('A', nation::US, GunKind::Rifle), ('B', nation::DE, GunKind::Rifle), ('C', nation::UK, GunKind::Rifle), ('D', nation::RU, GunKind::Rifle)];

impl App {
    /// Pone la intro hasta que acaba o se pulsa Intro. Con `film`, en vez de seguir al reloj
    /// graba 30 imágenes por segundo en ese archivo.
    pub async fn intro(&mut self, film: Option<String>) {
        use std::io::Write;
        let mut it = Intro::new();
        if film.is_some() {
            self.r.fixed = Some(1);
        }
        let mut pipe = film.as_ref().map(|f| {
            let size = format!("{}x{}", screen_width(), screen_height());
            let args = ["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "30", "-i", "-", "-vf", "vflip", "-c:v", "libx264", "-crf", "18", "-preset", "veryfast", "-pix_fmt", "yuv420p", f];
            std::process::Command::new("ffmpeg").args(args).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg")
        });
        if film.is_none() {
            self.sounds.play(&self.sounds.intro, 1.0);
        }
        let start = get_time();
        while it.t < LONG {
            let now = if film.is_some() { it.t + 1.0 / 30.0 } else { (get_time() - start) as f32 };
            let dt = (now - it.t).max(0.0);
            it.t = now;
            self.clock += dt;
            mando::frame(self.settings.pad, Place::Menu(KeyCode::Enter), dt.min(0.1));
            self.intro_step(&mut it, dt.min(0.1));
            self.intro_draw(&it);
            if let Some(p) = pipe.as_mut() {
                p.stdin.as_mut().unwrap().write_all(&get_screen_data().bytes).unwrap();
            }
            let skip = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
            // Antes de salir se cierra el cuadro: si no, el menú recibiría la misma pulsación
            next_frame().await;
            if skip {
                break;
            }
        }
        if let Some(mut p) = pipe {
            drop(p.stdin.take());
            let _ = p.wait();
        }
        if let Some(s) = &self.sounds.intro {
            stop_sound(&s.sound);
        }
        self.fx.clear();
        self.shake = 0.0;
    }

    fn intro_boom(&mut self, at: V3, k: f32) {
        spray(&mut self.fx, &mut self.rng, at, (14.0 * k) as usize, [1.0, 0.62, 0.2], 7.0 * k, 2.0, 0.35 * k, 0.35, 0.0, 1.5, 0.95);
        spray(&mut self.fx, &mut self.rng, at, (26.0 * k) as usize, [0.32, 0.31, 0.29], 3.0 * k, 2.5, 0.7 * k, 2.2, -0.4, 1.3, 0.75);
        spray(&mut self.fx, &mut self.rng, at, (22.0 * k) as usize, [0.35, 0.28, 0.18], 9.0, 6.0, 0.12, 1.2, 16.0, 0.0, 1.0);
    }

    fn intro_step(&mut self, it: &mut Intro, dt: f32) {
        while let Some(&(t, k, v)) = it.beats.get(it.next).filter(|b| b.0 <= it.t) {
            it.next += 1;
            let n = it.last.get(&k).map_or(0, |l| l.1) + 1;
            it.last.insert(k, (t, n));
            let side = if n % 2 == 0 { 1.0 } else { -1.0 };
            let bar = (t / BAR + 0.01) as usize;
            match (k, bar) {
                ('K', 0 | 1) => self.intro_boom(v3(side * (1.5 + n as f32 * 0.4), 1.0, -46.0 + n as f32 * 1.2), 1.8),
                ('K', 5) => self.intro_boom(v3(side * 3.0, 0.7, -45.5 + (n % 3) as f32 * 2.0), 1.5),
                ('K', 4) => self.intro_boom(v3(-6.0 + side * 2.5, 0.8, -14.0), 1.6),
                ('K', 2 | 3 | 6) => self.intro_boom(v3(side * 3.2, 0.8, -46.0), 1.2),
                ('K', 7) => {}
                ('K', _) => self.intro_boom(v3(3.0, 0.8, -34.0), 1.2),
                ('X', _) => {
                    for (x, z) in [(0.0, -40.0), (-3.0, -33.0), (3.2, -30.0), (-1.0, -22.0)] {
                        self.intro_boom(v3(x, 1.2, z), 2.0);
                    }
                }
                _ => continue,
            }
            self.shake = (self.shake + 0.55 * v).min(1.0);
        }
        self.shake *= (-5.0 * dt).exp();
        step_fx(&mut self.fx, dt);
        // La cinta de la ametralladora corre con sus disparos
        let b = self.belts.entry(0).or_default();
        b.1 = it.count('M') as f32;
        b.0 += (b.1 - b.0) * (1.0 - (-22.0 * dt).exp());
    }

    /// Un soldado de la intro; `kick`, lo que hace que disparó.
    fn intro_soldier(&self, dg: &mut Geo, pg: &mut Geo, (pos, yaw): (V3, f32), who: u8, idx: u8, kick: f32, cam: &Cam) {
        let k = (-14.0 * kick).exp();
        let f = V3::from_yaw(yaw);
        let look = SoldierLook { nation: who, gun: idx, crouch: 0.0, pitch: 0.07 * k, has_flag: None, aim: 1.0, bare: false, variant: 1, shout: kick < 0.35, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: true };
        figura::soldier(dg, pos - f * (0.05 * k), yaw, None, 0.0, 0.0, &look);
        pg.blob_shadow(pos, 0.55, 0.35);
        if kick < 0.07 {
            let right = cam.fwd.cross(cam.up).norm();
            muzzle_flash(pg, pos + V3::UP * 1.56 + f * 1.22 + V3::right_of_yaw(yaw) * 0.09, right, right.cross(cam.fwd).norm(), 0.42, self.clock);
        }
    }

    fn intro_draw(&mut self, it: &Intro) {
        let (bar, beat) = it.at();
        let u = (it.t / BAR).fract();
        let nest = self.world.turrets[0];
        let look = |eye: V3, at: V3, fov: f32| Cam { eye, fwd: (at - eye).norm(), up: V3::UP, fov };
        // Los cuatro, en fila a lo ancho de la calle, apuntando más allá de la cámara
        let place = |k: usize| (v3(2.0 - k as f32 * 1.35, 0.0, -53.5 + k as f32 * 0.35), -FRAC_PI_2 + 0.32);
        // Quién ha tocado el último
        let solo = (0..4).min_by(|a, b| it.age(GUNNERS[*a].0).total_cmp(&it.age(GUNNERS[*b].0))).unwrap();
        let close = |k: usize, far: f32| {
            let (p, yaw) = place(k);
            let head = p + V3::UP * 1.55;
            look(head + V3::from_yaw(yaw - 0.62) * far + V3::UP * 0.05, head + V3::from_yaw(yaw) * 0.52, 52.0)
        };
        // Pausa antes del golpe final: solo una vaina que cae
        let hush = bar == 7 && beat >= 2.5;
        let ground = v3(0.6, 0.0, -55.0);
        let mut cam = match bar {
            0 => look(v3(1.2, 1.5, -60.0 + 2.0 * u), v3(0.0, 3.4, -30.0), 58.0),
            1 => {
                let (p, yaw) = place(1);
                look(p + V3::UP * 1.45 + V3::from_yaw(yaw - 0.75) * (1.35 - 0.2 * u), p + V3::UP * 1.28 + V3::from_yaw(yaw) * 0.25, 48.0)
            }
            2 => look(v3(1.7 - 2.2 * u, 1.3, -56.9), v3(0.4 - 0.5 * u, 1.42, -53.0), 64.0),
            3 => close(solo, 2.0),
            4 => look(nest.pos + V3::right_of_yaw(nest.yaw) * (1.5 - 0.5 * u) + V3::from_yaw(nest.yaw) * 1.5 + V3::UP * 0.45, nest.pos + V3::UP * 0.15, 56.0),
            5 => look(v3(0.8 - 1.2 * u, 0.75, -56.5), v3(0.0, 1.5, -44.0), 66.0),
            6 => close(beat as usize % 4, 1.95 - 0.2 * beat.fract()),
            7 if hush => look(ground + v3(0.05, 0.16, -0.62), ground + V3::UP * 0.13, 40.0),
            7 => {
                let k = beat / 2.5;
                look(nest.pos + V3::from_yaw(nest.yaw) * (3.4 - 1.5 * k) + V3::right_of_yaw(nest.yaw) * (0.55 - 0.25 * k) + V3::UP * 0.34, nest.pos + V3::UP * 0.24, 50.0 - 12.0 * k)
            }
            _ => self.menu_camera(),
        };
        let s = self.shake * 0.05;
        let j = |k: f32| (self.clock * k).sin() * s;
        cam.eye += v3(j(71.0), j(83.0), 0.0) * if hush { 0.0 } else { 1.0 };
        cam.fwd = (cam.fwd + v3(j(57.0), j(67.0), 0.0) * 0.5).norm();

        self.r.ink_on = self.settings.paint;
        self.r.begin(&cam, self.clock);
        let (mut dg, mut pg) = (std::mem::take(&mut self.dg), std::mem::take(&mut self.pg));
        dg.clear();
        pg.clear();
        dg.lod = 0;
        fires(&mut pg, &self.world, &cam, self.clock);
        let right = cam.fwd.cross(cam.up).norm();
        let up = right.cross(cam.fwd).norm();
        let rifle = |k: usize| deia::sim::nation_gun(GUNNERS[k].1, GUNNERS[k].2);
        match bar {
            1 => {
                // Al compás de los cerrojos, carga el fusil
                let (p, yaw) = place(1);
                let look = SoldierLook { nation: nation::DE, gun: rifle(1), crouch: 0.0, pitch: 0.0, has_flag: None, aim: 0.0, bare: false, variant: 1, shout: false, melee: 0.0, flinch: 0.0, reload: Some(0.04 + 0.92 * u), spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: true };
                figura::soldier(&mut dg, p, yaw, None, 0.0, 0.0, &look);
                pg.blob_shadow(p, 0.55, 0.35);
            }
            2 | 3 | 6 => {
                for (k, g) in GUNNERS.iter().enumerate() {
                    self.intro_soldier(&mut dg, &mut pg, place(k), g.1, rifle(k), it.age(g.0), &cam);
                }
            }
            4 | 7 if !hush => {
                let idx = mounted_gun(nation::US);
                let sweep = if bar == 4 { (it.t * 1.6).sin() * 0.16 } else { 0.0 };
                let yaw = nest.yaw + sweep;
                let look = SoldierLook { nation: nation::US, gun: idx, crouch: 0.0, pitch: 0.0, has_flag: None, aim: 1.0, bare: false, variant: 1, shout: it.age('M') < 0.2, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: Some(nest.pos), size: 1.0, fine: true };
                figura::soldier(&mut dg, self.world.gunner_spot(&nest, yaw), yaw, None, 0.0, 0.0, &look);
                let jolt = V3::from_yaw(yaw) * (-0.025 * (-30.0 * it.age('M')).exp());
                figura::turret(&mut dg, nest.pos + jolt, yaw, 0.0, idx, 0.14, self.belts.get(&0).map_or(0.0, |b| b.0));
                if it.age('M') < 0.045 {
                    muzzle_flash(&mut pg, nest.pos + V3::UP * 0.23 + V3::from_yaw(yaw) * 0.86, right, up, 0.36, self.clock);
                }
            }
            5 => {
                // Corren hacia la cámara entre las explosiones
                for k in 0..4 {
                    let z = -47.0 - 6.6 * u + k as f32 * 0.9 + if k % 2 == 0 { 0.6 } else { 0.0 };
                    let p = v3([0.9, -0.7, 1.9, -1.9][k], 0.0, z);
                    let who = [nation::US, nation::UK, nation::US, nation::RU][k];
                    let look = SoldierLook { nation: who, gun: deia::sim::nation_gun(who, GunKind::Rifle), crouch: 0.0, pitch: 0.0, has_flag: None, aim: 0.0, bare: false, variant: k as u8 % 3, shout: k % 2 == 0, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: true };
                    figura::soldier(&mut dg, p, -FRAC_PI_2, None, it.t * 9.0 + k as f32 * 1.3, 1.0, &look);
                    pg.blob_shadow(p, 0.55, 0.35);
                }
            }
            7 => {
                // La vaina cae, rebota y rueda
                let s = (beat - 2.5) * BAR / 4.0;
                let y = if s < 0.22 { 0.30 - 6.0 * s * s } else { (0.012 + 0.10 * (1.0 - ((s - 0.36) / 0.14).powi(2))).max(0.012) };
                let a = s * 17.0;
                armas::cartridge(&mut dg, ground + v3(0.06 - 0.12 * s, y, 0.0), v3(a.cos(), a.sin() * (y > 0.013) as u8 as f32, 0.25).norm(), (0.0065, 0.062, false), false);
            }
            _ => {}
        }
        self.r.opaque(&dg);
        draw_fx(&self.fx, &mut pg, right, up);
        self.r.transparent(&pg, cam.eye);
        self.r.end();
        self.r.finish();
        (self.dg, self.pg) = (dg, pg);

        let (sw, sh) = (screen_width(), screen_height());
        let full = |c: [f32; 3], a: f32| draw_rectangle(0.0, 0.0, sw, sh, Color::new(c[0], c[1], c[2], a.clamp(0.0, 1.0)));
        // Fogonazo de cada explosión, y fundido al empezar
        full([1.0, 0.86, 0.62], 0.34 * (-9.0 * it.age('K')).exp() * (bar > 1 && bar < 7) as u8 as f32);
        full([0.0; 3], 1.0 - it.t / 0.5);
        if hush {
            full([0.02, 0.03, 0.05], 0.45);
        }
        // Franjas de cine, que se abren con el título
        let open = ((it.t - TITLE) / 0.5).clamp(0.0, 1.0);
        let band = sh * 0.10 * (1.0 - open);
        draw_rectangle(0.0, 0.0, sw, band, BLACK);
        draw_rectangle(0.0, sh - band, sw, band + 1.0, BLACK);
        if bar < 8 {
            txt_r("Intro: saltar", sw - 24.0, sh - band * 0.4, 20.0, Color::new(1.0, 1.0, 1.0, 0.6));
        } else {
            let s = it.t - TITLE;
            full([1.0, 0.95, 0.84], 1.0 - s / 0.9);
            let a = ((s - 0.25) / 0.6).clamp(0.0, 1.0);
            // Entra grande y se asienta donde lo pone el menú
            let k = 1.0 + 0.9 * (1.0 - a).powi(3);
            let size = (sw / 14.0).min(78.0);
            title_c("Eginbeharraren deia", sw / 2.0, 112.0 + (1.0 - a) * sh * 0.25, size * k, Color::new(1.0, 0.98, 0.92, a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los golpes van en orden, caben en la intro y el último gran golpe es el del título.
    #[test]
    fn los_golpes_cuadran_con_las_escenas() {
        let it = Intro::new();
        assert_eq!(it.beats.len(), BEATS.lines().filter(|l| !l.starts_with('#')).count());
        assert!(it.beats.windows(2).all(|w| w[0].0 <= w[1].0) && it.beats.last().unwrap().0 < LONG);
        let x = it.beats.iter().find(|b| b.1 == 'X').unwrap().0;
        assert!((x - TITLE).abs() < 0.01, "{x} y {TITLE}");
    }
}
