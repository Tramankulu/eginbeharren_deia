//! Efectos de sonido sintetizados por código (sin archivos externos).
//! Cada función devuelve muestras mono en [-1, 1]; `to_wav` las empaqueta en WAV.

use crate::math::Rng;
use std::f32::consts::TAU;

pub const RATE: u32 = 44100;

pub fn to_wav(s: &[f32]) -> Vec<u8> {
    let data_len = (s.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for &x in s {
        let i = (x.clamp(-1.0, 1.0) * 32000.0) as i16;
        v.extend_from_slice(&i.to_le_bytes());
    }
    v
}

fn gen(dur: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (dur * RATE as f32) as usize;
    (0..n).map(|i| f(i as f32 / RATE as f32)).collect()
}

/// Filtro paso bajo de un polo.
struct Lp {
    y: f32,
    a: f32,
}
impl Lp {
    fn new(cut: f32) -> Lp {
        Lp { y: 0.0, a: 1.0 - (-TAU * cut / RATE as f32).exp() }
    }
    fn run(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

fn normalize(mut v: Vec<f32>, peak: f32) -> Vec<f32> {
    let m = v.iter().fold(0.0f32, |a, &x| a.max(x.abs()));
    if m > 1e-6 {
        let k = peak / m;
        for x in v.iter_mut() {
            *x *= k;
        }
    }
    v
}

/// Más fuerza sin pasarse de pico: los más altos se redondean.
fn drive(v: Vec<f32>, k: f32, peak: f32) -> Vec<f32> {
    normalize(normalize(v, 1.0).into_iter().map(|x| (x * k).tanh()).collect(), peak)
}

/// Filtro paso alto de un polo.
struct Hp {
    lp: Lp,
}
impl Hp {
    fn new(cut: f32) -> Hp {
        Hp { lp: Lp::new(cut) }
    }
    fn run(&mut self, x: f32) -> f32 {
        x - self.lp.run(x)
    }
}

/// Reverberación de Schroeder (peines con amortiguación y pasatodos): la cola
/// que devuelven las casas y el campo abierto.
fn reverb(dry: &[f32], extra: f32, size: f32, damp: f32, wet: f32) -> Vec<f32> {
    let n = dry.len() + (extra * RATE as f32) as usize;
    let mut out = vec![0.0f32; n];
    let combs = [0.0297f32, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617];
    for (k, &d) in combs.iter().enumerate() {
        let len = ((d * size) * RATE as f32) as usize;
        let mut buf = vec![0.0f32; len.max(1)];
        let mut idx = 0;
        let mut f = 0.0f32;
        let fb = 0.84 - 0.02 * k as f32;
        for i in 0..n {
            let x = dry.get(i).copied().unwrap_or(0.0);
            let y = buf[idx];
            f = y * (1.0 - damp) + f * damp;
            buf[idx] = x + f * fb;
            idx = (idx + 1) % buf.len();
            out[i] += y / combs.len() as f32;
        }
    }
    for &d in &[0.005f32, 0.0017] {
        let len = (d * RATE as f32) as usize;
        let mut buf = vec![0.0f32; len.max(1)];
        let mut idx = 0;
        for x in out.iter_mut() {
            let b = buf[idx];
            let y = -*x + b;
            buf[idx] = *x + b * 0.5;
            idx = (idx + 1) % buf.len();
            *x = y;
        }
    }
    for i in 0..n {
        out[i] = dry.get(i).copied().unwrap_or(0.0) + out[i] * wet;
    }
    out
}

/// Receta de un disparo.
struct Shot {
    seed: u64,
    /// Chasquido supersónico de la bala (0 en las balas subsónicas, como la .45)
    crack: f32,
    /// Grave del estampido en la boca del cañón (Hz) y su duración
    boom_hz: f32,
    boom_decay: f32,
    /// Cuerpo de ruido del estampido: brillo y duración
    body_cut: f32,
    body_decay: f32,
    /// Saturación (los tiros reales saturan micrófono y oído)
    drive: f32,
    /// Mecanismo: chasquido metálico del cierre al ciclar (0 = nada) y cuándo
    mech: f32,
    mech_at: f32,
    /// Ecos y cola de reverberación
    room: f32,
    tail: f32,
    /// Lejanía: 0 = al lado, 1 = muy lejos (sin agudos y casi todo eco)
    far: f32,
}

fn gunshot(s: Shot) -> Vec<f32> {
    let mut r = Rng::new(s.seed);
    let mut crack_hp = Hp::new(3000.0);
    let mut body_lp = Lp::new(s.body_cut);
    let mut body_lp2 = Lp::new(s.body_cut * 0.25);
    let mut mech_hp = Hp::new(1800.0);
    let dry_len = 0.35f32.max(s.mech_at + 0.08);
    let mut boom_phase = 0.0f32;
    let mut dry = gen(dry_len, |t| {
        let n = r.f() * 2.0 - 1.0;
        // Chasquido: un clic de banda ancha de un milisegundo
        let crack = crack_hp.run(n) * (-t / 0.0007).exp() * 3.0 * s.crack;
        // Estampido: ruido grave y medio con ataque instantáneo
        let atk = (t / 0.0004).min(1.0);
        let body = (body_lp.run(n) * 1.4 * (-t / s.body_decay).exp() + body_lp2.run(n) * 2.2 * (-t / (s.body_decay * 2.2)).exp()) * atk;
        // Golpe de presión: un seno que baja de tono
        let f = s.boom_hz * (1.0 + 1.5 * (-t / 0.01).exp());
        boom_phase += TAU * f / RATE as f32;
        let boom = boom_phase.sin() * (-t / s.boom_decay).exp() * 1.3 * atk;
        let mut x = crack + body + boom;
        x = (x * s.drive).tanh() / s.drive.tanh();
        // Mecanismo: dos golpecitos metálicos
        if s.mech > 0.0 {
            for (dt, g) in [(0.0f32, 1.0f32), (0.022, 0.6)] {
                let u = t - s.mech_at - dt;
                if u >= 0.0 {
                    let ring = ((TAU * 3100.0 * u).sin() + 0.6 * (TAU * 4700.0 * u).sin()) * (-u / 0.012).exp();
                    x += (mech_hp.run(n) * 0.6 + ring * 0.4) * (-u / 0.01).exp() * s.mech * g * 0.25;
                }
            }
        }
        x
    });
    // Lejanía: el aire se come los agudos
    if s.far > 0.0 {
        let mut lp = Lp::new(lerp_f(6000.0, 700.0, s.far));
        let mut lp2 = Lp::new(lerp_f(9000.0, 1100.0, s.far));
        for x in dry.iter_mut() {
            *x = lp2.run(lp.run(*x));
        }
    }
    // Primeros rebotes en las fachadas (cada vez más apagados)
    let mut v = dry.clone();
    v.resize(dry.len() + (0.5 * RATE as f32) as usize, 0.0);
    let echoes = [(0.043f32, 0.32f32), (0.071, 0.22), (0.118, 0.2), (0.19, 0.14), (0.27, 0.1), (0.38, 0.07)];
    for (k, &(d, g)) in echoes.iter().enumerate() {
        let o = (d * RATE as f32) as usize;
        let mut lp = Lp::new(3500.0 / (1.0 + k as f32 * 0.7));
        for i in 0..dry.len() {
            if i + o < v.len() {
                v[i + o] += lp.run(dry[i]) * g * s.room * (1.0 + s.far);
            }
        }
    }
    let wet = s.room * (0.5 + 1.5 * s.far);
    let mut out = reverb(&v, s.tail, 1.0 + 0.6 * s.far, 0.35 + 0.3 * s.far, wet);
    // Fundido final suave para que no corte
    let n = out.len();
    let fade = (0.15 * RATE as f32) as usize;
    for i in 0..fade.min(n) {
        out[n - 1 - i] *= i as f32 / fade as f32;
    }
    normalize(out, 0.95)
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn explosion() -> Vec<f32> {
    let mut r = Rng::new(5);
    let (mut snap, mut lp, mut lp2, mut grit) = (Lp::new(5000.0), Lp::new(900.0), Lp::new(110.0), Lp::new(3000.0));
    drive(
        gen(2.6, |t| {
            let n = r.f() * 2.0 - 1.0;
            // El estallido seco, el cuerpo, el trueno que rueda y los cascotes al caer
            let burst = snap.run(n) * (-t / 0.035).exp() * 1.4;
            let body = lp.run(n) * (-t / 0.30).exp() * 1.3;
            let rumble = lp2.run(n) * (-t / 0.9).exp() * 3.5;
            let thump = (TAU * (62.0 - 24.0 * t.min(1.0)) * t).sin() * (-t / 0.25).exp() * 0.8;
            let debris = grit.run(if r.f() > 0.992 { n * 9.0 } else { 0.0 }) * ((t - 0.35) / 0.2).clamp(0.0, 1.0) * (-(t - 0.35).max(0.0) / 0.5).exp() * 0.35;
            (burst + body + rumble + thump + debris) * (t / 0.002).min(1.0) * ((2.6 - t) / 0.4).min(1.0)
        }),
        3.0,
        0.95,
    )
}

/// El "ping" del peine del Garand al quedarse vacío.
pub fn ping() -> Vec<f32> {
    let mut r = Rng::new(6);
    normalize(
        gen(0.9, |t| {
            let a = (TAU * 2750.0 * t).sin() * (-t / 0.22).exp() * 0.5;
            let b = (TAU * 4180.0 * t).sin() * (-t / 0.1).exp() * 0.3;
            let c = (TAU * 1370.0 * t).sin() * (-t / 0.3).exp() * 0.15;
            let click = (r.f() * 2.0 - 1.0) * (-t / 0.003).exp() * 0.5;
            a + b + c + click
        }),
        0.55,
    )
}

pub fn hurt() -> Vec<f32> {
    let mut r = Rng::new(10);
    let mut lp = Lp::new(280.0);
    drive(
        gen(0.35, |t| {
            let n = r.f() * 2.0 - 1.0;
            lp.run(n) * (-t / 0.1).exp() * 2.0 + (TAU * 85.0 * t).sin() * (-t / 0.09).exp()
        }),
        2.0,
        0.8,
    )
}

/// Silbido de bala que pasa cerca.
pub fn whiz() -> Vec<f32> {
    let mut r = Rng::new(11);
    let mut lp = Lp::new(3000.0);
    let mut lp2 = Lp::new(900.0);
    normalize(
        gen(0.22, |t| {
            let n = r.f() * 2.0 - 1.0;
            let band = lp.run(n) - lp2.run(n);
            let env = (-((t - 0.06) / 0.035).powi(2)).exp();
            band * env
        }),
        0.5,
    )
}

pub fn bounce() -> Vec<f32> {
    drive(
        gen(0.12, |t| {
            ((TAU * 1900.0 * t).sin() + (TAU * 3150.0 * t).sin() * 0.6) * (-t / 0.025).exp()
        }),
        1.5,
        0.3,
    )
}

pub fn throw() -> Vec<f32> {
    let mut r = Rng::new(12);
    let mut lp = Lp::new(1200.0);
    normalize(
        gen(0.35, |t| {
            let n = r.f() * 2.0 - 1.0;
            lp.run(n) * (t / 0.15).min(1.0) * (-(t - 0.15).max(0.0) / 0.08).exp()
        }),
        0.3,
    )
}

/// Silbato de oficial al empezar una oleada.
pub fn whistle() -> Vec<f32> {
    normalize(
        gen(1.0, |t| {
            let env = (t / 0.03).min(1.0) * if t > 0.8 { (1.0 - (t - 0.8) / 0.2).max(0.0) } else { 1.0 };
            // Frecuencia 2450 Hz con trino de ±140 Hz a 28 Hz (fase integrada)
            let phase = TAU * 2450.0 * t + (140.0 / 28.0) * (1.0 - (TAU * 28.0 * t).cos());
            phase.sin() * env
        }),
        0.45,
    )
}

/// Lanzacohetes: un soplido fuerte y grave.
pub fn rocket() -> Vec<f32> {
    gunshot(Shot { seed: 17, crack: 0.1, boom_hz: 48.0, boom_decay: 0.12, body_cut: 1800.0, body_decay: 0.22, drive: 2.2, mech: 0.0, mech_at: 0.0, room: 0.7, tail: 1.5, far: 0.0 })
}

/// Latido (cuando la salud está muy baja).
pub fn heartbeat() -> Vec<f32> {
    drive(
        gen(0.9, |t| {
            let beat = |t0: f32, a: f32| {
                let u = t - t0;
                if u < 0.0 {
                    0.0
                } else {
                    (TAU * (55.0 - 20.0 * u) * u).sin() * (-u / 0.07).exp() * a
                }
            };
            beat(0.0, 1.0) + beat(0.22, 0.7)
        }),
        2.0,
        0.9,
    )
}

/// Zarpazo o mordisco.
pub fn claw() -> Vec<f32> {
    let mut r = Rng::new(22);
    let mut lp = Lp::new(2500.0);
    normalize(
        gen(0.3, |t| {
            let n = lp.run(r.f() * 2.0 - 1.0);
            let thud = (TAU * 90.0 * t).sin() * (-t / 0.05).exp();
            (n * (-t / 0.08).exp() * 1.4 + thud) * (t / 0.004).min(1.0)
        }),
        0.85,
    )
}

/// WAV estéreo a partir de un sonido mono, colocado a la izquierda (-1) o a
/// la derecha (1). El oído lejano lo recibe algo después y más apagado, como
/// en la realidad: así se distingue de dónde viene un disparo.
pub fn to_wav_stereo(s: &[f32], pan: f32) -> Vec<u8> {
    let pan = pan.clamp(-1.0, 1.0);
    let a = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    let (gl, gr) = (a.cos() * 1.2, a.sin() * 1.2);
    let delay = (pan.abs() * 0.0006 * RATE as f32) as usize;
    let mut far = Lp::new(3500.0 - 2000.0 * pan.abs());
    let n = s.len() + delay;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    for i in 0..n {
        let x = s.get(i).copied().unwrap_or(0.0);
        let late = if i >= delay { far.run(s.get(i - delay).copied().unwrap_or(0.0)) } else { 0.0 };
        if pan >= 0.0 {
            r[i] = x * gr;
            l[i] = late * gl;
        } else {
            l[i] = x * gl;
            r[i] = late * gr;
        }
    }
    let data_len = (n * 4) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        for x in [l[i], r[i]] {
            v.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
        }
    }
    v
}

// ----------------------------------------------------------------------
// Pasos, saltos, impactos
// ----------------------------------------------------------------------

/// Salto: roce de la ropa y el equipo que tintinea.
pub fn jump() -> Vec<f32> {
    let mut r = Rng::new(130);
    let mut lp = Lp::new(1500.0);
    normalize(
        gen(0.3, |t| {
            let cloth = lp.run(r.f() * 2.0 - 1.0) * (t / 0.05).min(1.0) * (-t / 0.1).exp();
            let gear = ((TAU * 2300.0 * t).sin() + (TAU * 3400.0 * t).sin()) * (-(t - 0.04).max(0.0) / 0.02).exp() * if t > 0.04 { 0.15 } else { 0.0 };
            cloth + gear
        }),
        0.35,
    )
}

/// Caída al suelo tras un salto.
pub fn land() -> Vec<f32> {
    let mut r = Rng::new(131);
    let mut lp = Lp::new(500.0);
    let mut lp2 = Lp::new(2200.0);
    normalize(
        gen(0.28, |t| {
            let n = r.f() * 2.0 - 1.0;
            let thud = lp.run(n) * 3.0 * (-t / 0.05).exp();
            let gear = lp2.run(n) * (-(t - 0.02).max(0.0) / 0.04).exp() * 0.6;
            (thud + gear) * (t / 0.002).min(1.0)
        }),
        0.6,
    )
}

/// Bala que da en piedra o tierra cerca.
pub fn impact() -> Vec<f32> {
    let mut r = Rng::new(140);
    let mut lp = Lp::new(3500.0);
    normalize(
        gen(0.18, |t| {
            let n = lp.run(r.f() * 2.0 - 1.0);
            let ping = (TAU * (2600.0 - 3000.0 * t) * t).sin() * (-t / 0.03).exp() * 0.4;
            (n * (-t / 0.03).exp() + ping) * (t / 0.001).min(1.0)
        }),
        0.45,
    )
}

/// Seguro de la granada al quitarlo.
pub fn pin() -> Vec<f32> {
    normalize(
        gen(0.2, |t| {
            let a = (TAU * 3800.0 * t).sin() * (-t / 0.02).exp();
            let b = (TAU * 5100.0 * (t - 0.06).max(0.0)).sin() * (-(t - 0.06).max(0.0) / 0.03).exp() * if t > 0.06 { 0.7 } else { 0.0 };
            a + b
        }),
        0.3,
    )
}

// ----------------------------------------------------------------------
// Ambiente y música
// ----------------------------------------------------------------------

/// Bucle que empalma sin corte: los extremos se funden entre sí.
fn seamless(mut v: Vec<f32>, fade: usize) -> Vec<f32> {
    let n = v.len();
    let fade = fade.min(n / 2);
    let tail: Vec<f32> = v[n - fade..].to_vec();
    for i in 0..fade {
        let k = i as f32 / fade as f32;
        v[i] = v[i] * k + tail[i] * (1.0 - k);
    }
    v.truncate(n - fade);
    v
}

/// Ambiente de campo de batalla lejano: viento, pájaros, alguna ráfaga y
/// cañonazos a lo lejos. 40 s en bucle.
pub fn ambience() -> Vec<f32> {
    let dur = 42.0;
    let n = (dur * RATE as f32) as usize;
    let mut v = vec![0.0f32; n];
    let mut r = Rng::new(200);
    // Viento: ruido filtrado que sube y baja
    let mut lp = Lp::new(260.0);
    let mut lp2 = Lp::new(60.0);
    for (i, x) in v.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let gust = 0.55 + 0.3 * (t * 0.21).sin() + 0.15 * (t * 0.57 + 1.0).sin();
        let w = lp.run(r.f() * 2.0 - 1.0) * 1.6 + lp2.run(r.f() * 2.0 - 1.0) * 2.5;
        *x = w * gust * 0.35;
    }
    let mut add = |at: f32, s: &[f32], g: f32| {
        let o = (at * RATE as f32) as usize;
        for (k, x) in s.iter().enumerate() {
            if o + k < n {
                v[o + k] += x * g;
            }
        }
    };
    // Pájaros: trinos cortos
    let mut t = 1.0;
    while t < dur - 2.0 {
        let base = r.range(2600.0, 4200.0);
        let notes = 2 + r.index(4);
        let mut chirp = Vec::new();
        for k in 0..notes {
            let f0 = base * r.range(0.85, 1.15);
            let len = r.range(0.05, 0.12);
            for i in 0..(len * RATE as f32) as usize {
                let u = i as f32 / RATE as f32;
                let f = f0 + 900.0 * (u / len) * if k % 2 == 0 { 1.0 } else { -1.0 };
                chirp.push((TAU * f * u).sin() * (u / len * std::f32::consts::PI).sin());
            }
            chirp.extend(std::iter::repeat(0.0).take((r.range(0.03, 0.09) * RATE as f32) as usize));
        }
        add(t, &chirp, r.range(0.04, 0.09));
        t += r.range(1.5, 5.0);
    }
    // Ráfagas y cañonazos muy lejanos
    let far_shot = {
        let mut rr = Rng::new(210);
        let mut f = Lp::new(500.0);
        gen(0.6, |t| f.run(rr.f() * 2.0 - 1.0) * (-t / 0.12).exp() * (t / 0.004).min(1.0))
    };
    let boom = {
        let mut rr = Rng::new(211);
        let mut f = Lp::new(90.0);
        gen(3.0, |t| f.run(rr.f() * 2.0 - 1.0) * 4.0 * (-t / 0.8).exp() * (t / 0.03).min(1.0))
    };
    let mut t = 3.0;
    while t < dur - 4.0 {
        if r.chance(0.35) {
            add(t, &boom, r.range(0.25, 0.45));
        } else {
            let shots = 3 + r.index(7);
            let gap = r.range(0.09, 0.2);
            let g = r.range(0.08, 0.18);
            for k in 0..shots {
                add(t + k as f32 * gap * r.range(0.8, 1.3), &far_shot, g);
            }
        }
        t += r.range(2.5, 7.0);
    }
    normalize(seamless(v, (2.0 * RATE as f32) as usize), 0.55)
}

/// Barrido del culatazo.
pub fn swing() -> Vec<f32> {
    let mut r = Rng::new(150);
    let mut lp = Lp::new(900.0);
    let mut hp = Hp::new(300.0);
    normalize(
        gen(0.28, |t| {
            let env = (-((t - 0.1) / 0.05).powi(2)).exp();
            hp.run(lp.run(r.f() * 2.0 - 1.0)) * env
        }),
        0.35,
    )
}

/// Lluvia sobre el suelo y los tejados, en bucle.
pub fn rain() -> Vec<f32> {
    let mut r = Rng::new(160);
    let (mut hp, mut lp, mut body, mut drops) = (Hp::new(700.0), Lp::new(6500.0), Lp::new(500.0), Lp::new(2600.0));
    let v = gen(7.0, |t| {
        let n = r.f() * 2.0 - 1.0;
        let gust = 0.85 + 0.15 * (t * 0.9).sin();
        // Una cortina de ruido y, encima, goterones sueltos
        let big = drops.run(if r.f() > 0.9985 { n * 14.0 } else { 0.0 });
        (lp.run(hp.run(n)) * 0.7 + body.run(n) * 0.5 + big * 0.5) * gust
    });
    normalize(seamless(v, RATE as usize), 0.5)
}

/// Trueno: el chasquido, y el retumbar que se aleja a golpes.
pub fn thunder() -> Vec<f32> {
    let mut r = Rng::new(161);
    let (mut crack, mut low, mut deep) = (Lp::new(1500.0), Lp::new(220.0), Lp::new(70.0));
    drive(
        gen(5.5, |t| {
            let n = r.f() * 2.0 - 1.0;
            let rolls = 0.55 + 0.45 * ((t * 5.3).sin() * (t * 2.1 + 1.0).sin()).abs();
            let a = crack.run(n) * (-t / 0.10).exp() * 0.9;
            let b = low.run(n) * (-t / 1.1).exp() * 2.6 * rolls;
            let c = deep.run(n) * (-(t - 0.2).max(0.0) / 2.0).exp() * 5.0 * rolls;
            (a + b + c) * (t / 0.02).min(1.0) * ((5.5 - t) / 1.5).min(1.0)
        }),
        1.8,
        0.9,
    )
}

/// Avión que cae: el motor se atraganta y aúlla cada vez más agudo mientras se aleja.
pub fn dive() -> Vec<f32> {
    let mut r = Rng::new(163);
    let (mut lp, mut wind) = (Lp::new(1100.0), Lp::new(700.0));
    let mut phase = 0.0;
    normalize(
        gen(7.0, |t| {
            let u = t / 7.0;
            phase += (95.0 + 190.0 * u * u) / RATE as f32;
            let cough = if (t * 9.0).sin() + (t * 23.0).sin() > 0.9 - u { 1.0 } else { 0.55 };
            let motor = lp.run((phase % 1.0) * 2.0 - 1.0 + ((phase * 2.01) % 1.0 - 0.5) * 0.6) * cough;
            let howl = (phase * 3.0 * TAU).sin() * 0.35 * u;
            (motor + howl + wind.run(r.f() * 2.0 - 1.0) * 1.5 * u) * (t / 0.2).min(1.0) * (0.45 + 0.55 * u) * ((7.0 - t) / 0.1).min(1.0)
        }),
        0.6,
    )
}

/// Proyectil de mortero que baja: un silbido que cae y crece.
pub fn incoming() -> Vec<f32> {
    let mut r = Rng::new(162);
    let (mut hp, mut lp) = (Hp::new(900.0), Lp::new(3200.0));
    let mut phase = 0.0;
    normalize(
        gen(1.5, |t| {
            let u = t / 1.5;
            phase += TAU * (1750.0 - 950.0 * u * u) / RATE as f32;
            let air = lp.run(hp.run(r.f() * 2.0 - 1.0)) * 0.45;
            (phase.sin() * (0.8 + 0.2 * (t * 60.0).sin()) + air) * (0.08 + u * u) * ((1.5 - t) / 0.03).min(1.0)
        }),
        0.6,
    )
}

/// Siseo de la granada de humo.
pub fn smoke_hiss() -> Vec<f32> {
    let mut r = Rng::new(152);
    let mut hp = Hp::new(2500.0);
    let mut lp = Lp::new(7000.0);
    normalize(
        gen(3.5, |t| {
            let env = (t / 0.08).min(1.0) * (1.0 - (t / 3.5).powi(2)).max(0.0) * (0.8 + 0.2 * (t * 13.0).sin());
            lp.run(hp.run(r.f() * 2.0 - 1.0)) * env
        }),
        0.35,
    )
}
