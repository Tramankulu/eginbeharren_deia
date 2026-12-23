//! Las armas: el perfil dibujado de `tools/armas.py` con sus piezas móviles, y
//! cómo se mueven al disparar y al recargar.

use crate::figura::{ammo_belt_gun, read_piece, rocket, Held, Piece};
use crate::geo::*;
use crate::math::*;
use crate::grabado::Pieza;
use crate::sim::{gun, GunKind as K};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

pub const STEEL: Col = [0.34, 0.35, 0.36, 1.0];
pub const BLUED: Col = [0.23, 0.24, 0.26, 1.0];
pub const BRASS: Col = [0.86, 0.66, 0.30, 1.0];
const COPPER: Col = [0.62, 0.36, 0.22, 1.0];

// Piezas de cada arma, en el orden del archivo
const BODY: usize = 0;
const MAG: usize = 1;
const SLIDE: usize = 2;
/// Cañón y tambor de un revólver que se abre
const BREAK: usize = 3;
/// Asa de transporte, a la derecha
const HANDLE: usize = 4;

/// Puntos (adelante, arriba) del arma; NONE si no lo tiene.
type P2 = Option<(f32, f32)>;

struct Art {
    grip: P2,
    fore: P2,
    muzzle: P2,
    port: P2,
    bolt: P2,
    hinge: P2,
    drum: P2,
    pan: P2,
    side_mag: P2,
    rear: f32,
    front: f32,
    /// La izquierda empuña un asidero vertical
    vertical: bool,
    /// De cerca y de lejos
    parts: [Vec<Piece>; 2],
}

impl Art {
    /// Cuánto sobresale el arma por encima de la línea de mira, entre el ojo y
    /// el punto (que sí llega a la línea).
    fn above_line(&self) -> f32 {
        let body = self.parts[0][BODY].v.iter().chain(if self.pan.is_some() { &self.parts[0][MAG].v[..] } else { &[] });
        body.filter(|q| q.0.z > self.rear - 0.13 && (q.0.z - self.front).abs() > 0.02).fold(-1.0f32, |m, q| m.max(q.0.y))
    }

    /// Baja el arma lo justo para que nada tape lo que se apunta.
    fn clear_sights(&mut self) {
        let lift = self.above_line() + 0.002;
        // Las pistolas apuntan con su propia corredera
        if lift <= 0.0 || self.rear == 0.0 && self.fore.is_none() {
            return;
        }
        for q in [&mut self.grip, &mut self.fore, &mut self.muzzle, &mut self.port, &mut self.bolt, &mut self.hinge, &mut self.drum, &mut self.pan, &mut self.side_mag].into_iter().flatten() {
            q.1 -= lift;
        }
        for v in self.parts.iter_mut().flatten().flat_map(|p| p.v.iter_mut()) {
            v.0.y -= lift;
        }
    }
}

fn arts() -> &'static HashMap<String, Art> {
    static A: OnceLock<HashMap<String, Art>> = OnceLock::new();
    A.get_or_init(|| {
        let d: &[u8] = include_bytes!("../assets/figuras/armas.bin");
        let mut o = 2;
        (0..u16::from_le_bytes([d[0], d[1]]))
            .map(|_| {
                let l = d[o] as usize;
                let name = String::from_utf8_lossy(&d[o + 1..o + 1 + l]).to_string();
                o += 1 + l;
                let mut f = || {
                    o += 4;
                    f32::from_le_bytes([d[o - 4], d[o - 3], d[o - 2], d[o - 1]])
                };
                let mut p = || {
                    let q = (f(), f());
                    (q.0 < 8.0).then_some(q)
                };
                let [grip, fore, muzzle, port, bolt, hinge, drum, pan, side_mag] = std::array::from_fn(|_| p());
                let (rear, front, vertical) = (f(), f(), f() > 0.5);
                let parts = std::array::from_fn(|_| (0..5).map(|_| read_piece(d, &mut o)).collect());
                let mut a = Art { grip, fore, muzzle, port, bolt, hinge, drum, pan, side_mag, rear, front, vertical, parts };
                a.clear_sights();
                (name, a)
            })
            .collect()
    })
}

fn art(idx: u8) -> Option<&'static Art> {
    let name = gun(idx).name.trim_end_matches(" (mira)");
    arts().get(if name == "Springfield" { "M1903 Springfield" } else { name })
}

/// A qué distancia del origen del arma está el alza (hacia la boca).
pub fn rear_sight(idx: u8) -> f32 {
    art(idx).map_or(0.10, |a| a.rear)
}

/// Perfil del arma para dibujarlo en pantalla: puntos (adelante, arriba), sitio
/// en `armas.jpg` y triángulos.
pub fn profile(idx: u8) -> Option<(Vec<([f32; 2], [f32; 2])>, Vec<u16>)> {
    let a = art(idx)?;
    let (mut v, mut i) = (Vec::new(), Vec::new());
    for p in &a.parts[1] {
        let b = v.len() as u16;
        v.extend(p.v.iter().map(|q| ([q.0.z, q.0.y], q.2)));
        // Solo la cara derecha
        i.extend(p.i.chunks(3).filter(|t| t.iter().all(|&k| p.v[k as usize].0.x >= 0.0)).flatten().map(|&k| b + k));
    }
    Some((v, i))
}

/// Tambor o plato visto de perfil, que no está en el dibujo: centro (adelante,
/// arriba) y mitad de su largo y de su alto.
pub fn profile_drum(idx: u8) -> Option<[f32; 4]> {
    let a = art(idx)?;
    a.pan.map(|(z, y)| [z, y, 0.118, 0.012]).or(a.drum.filter(|_| gun(idx).name == "PPSh-41").map(|(z, y)| [z, y, 0.026, 0.078]))
}

// ----------------------------------------------------------------------
// Movimiento
// ----------------------------------------------------------------------

/// Cómo se carga cada arma.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Load {
    /// Cargador, tambor o plato que se cambia entero
    Mag,
    /// Peine que se empuja desde arriba, con el cerrojo abierto
    Clip,
    /// Peine del Garand, que entra completo
    EnBloc,
    /// Cartuchos de uno en uno por debajo
    Shells,
    /// Revólver que se abre
    Break,
    /// Revólver que se carga de uno en uno
    Gate,
    Rocket,
}

fn load_of(idx: u8) -> Load {
    let d = gun(idx);
    match d.kind {
        K::Rifle | K::Sniper if d.name == "M1 Garand" => Load::EnBloc,
        K::Rifle | K::Sniper => Load::Clip,
        K::Shotgun => Load::Shells,
        K::Rocket => Load::Rocket,
        _ if d.name == "Webley" => Load::Break,
        _ if d.name == "Nagant M1895" => Load::Gate,
        _ => Load::Mag,
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Hold {
    /// Bajo la caña, como siempre
    #[default]
    Fore,
    Mag,
    Round,
}

/// Postura de las piezas móviles. En reposo, todo a cero.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Cerrojo, corredera o palanca: 0 cerrado, 1 atrás del todo
    pub bolt: f32,
    /// Manivela del cerrojo: 0 bajada, 1 levantada
    pub turn: f32,
    /// Cargador: 0 en su sitio, 1 fuera del todo
    pub mag: f32,
    /// Revólver abierto
    pub open: f32,
    /// Lo que entra en el arma: 0 lejos, 1 dentro
    pub round: Option<f32>,
    pub left: Hold,
    /// La derecha suelta el gatillo y mueve el cerrojo
    pub right_on_bolt: bool,
    /// El arma se ladea para enseñar lo que se hace
    pub tilt: f32,
}

/// De 0 a 1, suave, mientras `t` va de `a` a `b`.
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Va y vuelve: sube de `a` a `b`, se queda, y baja de `c` a `d`.
fn trip(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    ramp(t, a, b) - ramp(t, c, d)
}

fn bolt_action(idx: u8) -> bool {
    load_of(idx) == Load::Clip
}

/// Segundos desde el disparo hasta que salta el casquillo; None si no salta.
pub fn eject_delay(idx: u8) -> Option<f32> {
    let d = gun(idx);
    match load_of(idx) {
        Load::Clip => Some(d.interval * 0.44),
        Load::Shells => Some(d.interval * 0.40),
        Load::Break | Load::Gate | Load::Rocket => None,
        _ if d.kind == K::Melee => None,
        _ => Some(0.02),
    }
}

/// Vaina que deja: radio, largo y si es un cartucho de escopeta.
pub fn casing_of(idx: u8) -> (f32, f32, bool) {
    match gun(idx).kind {
        K::Pistol | K::Smg if gun(idx).name != "StG 44" => (0.0048, 0.021, false),
        K::Shotgun => (0.0102, 0.062, true),
        _ => (0.0058, 0.050, false),
    }
}

/// Dónde están las piezas `shot` segundos después del último disparo y con la
/// recarga por `reload` (0..1). `dry`: el arma está vacía.
pub fn motion(idx: u8, shot: f32, dry: bool, reload: Option<f32>) -> Motion {
    let d = gun(idx);
    let how = load_of(idx);
    let mut m = Motion::default();
    // Se queda abierta al vaciarse
    let holds = how == Load::EnBloc || how == Load::Mag && matches!(d.kind, K::Semi | K::Pistol);
    let Some(t) = reload else {
        let c = shot / d.interval;
        match how {
            Load::Clip => {
                m.turn = trip(c, 0.24, 0.32, 0.70, 0.78);
                m.bolt = trip(c, 0.32, 0.45, 0.54, 0.70);
                m.right_on_bolt = c > 0.18 && c < 0.84;
            }
            Load::Shells => m.bolt = trip(c, 0.24, 0.40, 0.50, 0.68),
            Load::EnBloc | Load::Mag if d.kind != K::Melee => m.bolt = if dry && holds { 1.0 } else { (shot / d.interval.min(0.10)).clamp(0.0, 1.0) }.min(1.0),
            _ => {}
        }
        if matches!(how, Load::EnBloc | Load::Mag) && !(dry && holds) {
            m.bolt = (m.bolt * PI).sin().max(0.0);
        }
        if how == Load::Rocket && dry {
            m.mag = 1.0;
        }
        return m;
    };
    m.tilt = trip(t, 0.0, 0.12, 0.90, 1.0);
    match how {
        Load::Mag => {
            m.mag = trip(t, 0.16, 0.32, 0.44, 0.62);
            m.left = if t > 0.08 && t < 0.67 { Hold::Mag } else { Hold::Fore };
            if holds && dry {
                m.bolt = 1.0 - ramp(t, 0.76, 0.79);
            } else if dry {
                m.bolt = trip(t, 0.72, 0.79, 0.82, 0.86);
            }
            m.right_on_bolt = dry && d.kind != K::Pistol && t > 0.68 && t < 0.88;
        }
        Load::Clip => {
            m.turn = trip(t, 0.05, 0.10, 0.88, 0.92);
            m.bolt = trip(t, 0.10, 0.18, 0.80, 0.88);
            m.right_on_bolt = !(0.22..0.76).contains(&t) && t < 0.95;
            m.round = (t > 0.22 && t < 0.72).then(|| ramp(t, 0.26, 0.66));
        }
        Load::EnBloc => {
            m.bolt = if dry { 1.0 - ramp(t, 0.74, 0.78) } else { trip(t, 0.06, 0.14, 0.74, 0.78) };
            m.right_on_bolt = !dry && t > 0.03 && t < 0.18;
            m.round = (t > 0.22 && t < 0.70).then(|| ramp(t, 0.30, 0.62));
        }
        Load::Shells | Load::Gate => {
            const N: f32 = 4.0;
            let c = (t - 0.12) / 0.72 * N;
            m.round = (0.0..N).contains(&c).then(|| ramp(c.fract(), 0.15, 0.75));
            if how == Load::Shells {
                m.bolt = trip(t, 0.86, 0.90, 0.92, 0.97);
            }
        }
        Load::Break => {
            m.open = trip(t, 0.08, 0.20, 0.76, 0.84);
            m.round = (t > 0.34 && t < 0.70).then(|| ramp(t, 0.38, 0.62));
        }
        Load::Rocket => {
            m.mag = 1.0 - ramp(t, 0.30, 0.70);
            m.round = (t > 0.16 && t < 0.80).then(|| ramp(t, 0.25, 0.72));
        }
    }
    if m.round.is_some() {
        m.left = Hold::Round;
    }
    m
}

/// Ruidos de la recarga: a qué altura (0..1) y qué pieza.
pub fn reload_noises(idx: u8, dry: bool) -> Vec<(f32, Pieza)> {
    use Pieza::*;
    let d = gun(idx);
    let mut v = match load_of(idx) {
        Load::Mag => {
            let (out, into, cock) = match d.kind {
                K::Pistol => (PistolaFuera, PistolaDentro, Corredera),
                _ if matches!(d.name, "PPSh-41" | "DP-28") => (TamborFuera, TamborDentro, MontaSubfusil),
                K::Smg if d.name != "StG 44" => (SubfusilFuera, SubfusilDentro, MontaSubfusil),
                _ => (CargadorFuera, CargadorDentro, if d.kind == K::Semi { SueltaCerrojo } else { MontaFusil }),
            };
            vec![(0.17, out), (0.59, into), (0.74, cock)]
        }
        Load::Clip => return vec![(0.05, CerrojoAbre), (0.34, Peine), (0.80, CerrojoCierra)],
        Load::EnBloc => return vec![(0.06, CerrojoAbre), (0.50, PeineGarand), (0.75, SueltaCerrojo)][dry as usize..].to_vec(),
        Load::Shells => return vec![(0.22, Cartucho), (0.40, Cartucho), (0.58, Cartucho), (0.76, Cartucho), (0.86, CorrederaEscopeta)],
        Load::Gate => return vec![(0.12, RevolverAbre), (0.24, Bala), (0.42, Bala), (0.60, Bala), (0.78, Bala), (0.90, RevolverCierra)],
        Load::Break => return vec![(0.10, RevolverAbre), (0.24, Casquillo), (0.58, Peine), (0.80, RevolverCierra)],
        Load::Rocket => return vec![(0.18, Cartucho), (0.66, CargadorDentro)],
    };
    if !dry {
        v.pop();
    }
    v
}

/// Ruidos al meter la bala siguiente a mano, en segundos desde el disparo.
pub fn cycle_noises(idx: u8) -> Vec<(f32, Pieza)> {
    let t = gun(idx).interval;
    match load_of(idx) {
        Load::Clip => vec![(0.24 * t, Pieza::CerrojoAbre), (0.52 * t, Pieza::CerrojoCierra)],
        Load::Shells => vec![(0.24 * t, Pieza::CorrederaEscopeta)],
        _ => vec![],
    }
}

/// Las vainas de un revólver que se abre caen todas a la vez.
pub fn dumps_brass(idx: u8) -> Option<f32> {
    (load_of(idx) == Load::Break).then_some(0.22)
}

// ----------------------------------------------------------------------
// Modelo
// ----------------------------------------------------------------------

/// Añade una pieza del arma; `f` la lleva a su sitio.
fn put(g: &mut Geo, p: &Piece, id: f32, f: impl Fn(V3, V3) -> (V3, V3)) {
    let base = g.v.len() as u32;
    for &(q, n, uv) in &p.v {
        let (p, n) = f(q, n);
        g.v.push(Vtx { p, n, c: [g.sun, 0.0, 0.0, id], sun: uv[1], ao: uv[0], m: m::WEAPON, uv: [0.0; 2] });
    }
    g.i.extend(p.i.iter().map(|&i| base + i as u32));
}

/// Vaina (o cartucho entero, con `bullet`) centrada en `p`, a lo largo de `d`.
pub fn cartridge(g: &mut Geo, p: V3, d: V3, (rad, len, shell): (f32, f32, bool), bullet: bool) {
    let h = d * (len * 0.5);
    g.set(m::METAL);
    if shell {
        g.cylinder(p - h * 0.5, p + h, rad, rad, 8, [0.66, 0.16, 0.12, 1.0], true);
        g.cylinder(p - h, p - h * 0.5, rad * 1.04, rad * 1.04, 8, BRASS, true);
        return;
    }
    g.cylinder(p - h, p + h, rad, rad * 0.82, 8, BRASS, true);
    if bullet {
        g.cylinder(p + h, p + h * 1.75, rad * 0.62, rad * 0.12, 7, COPPER, true);
    }
}

/// Dibuja un arma. El origen está bajo el alza y la línea de mira es y = 0;
/// `ax` = derecha, arriba y adelante. `near`: con todo el detalle.
pub fn gun_model(g: &mut Geo, idx: u8, base: V3, ax: [V3; 3], mo: &Motion, near: bool) -> Held {
    let def = gun(idx);
    let Some(a) = art(idx) else { return ammo_belt_gun(g, idx, base, ax) };
    let parts = &a.parts[!near as usize];
    let [r, u, f] = ax;
    let turn = |q: V3| r * q.x + u * q.y + f * q.z;
    let rocket_gun = def.kind == K::Rocket;
    // El tubo va al hombro: a la derecha de la línea de mira
    let side = if rocket_gun { 0.085 } else { 0.0 };
    let base = base + r * side;
    let at = |x: f32, y: f32, z: f32| base + turn(v3(x, y, z));
    let place = |g: &mut Geo, k: usize, id: f32, o: V3| put(g, &parts[k], id, |q, n| (base + turn(q + o), turn(n)));
    let how = load_of(idx);
    let pistol = def.kind == K::Pistol;
    let up_mag = a.pan.is_some() || def.name == "Bren";
    let bren = v3(if def.name == "Bren" { -0.030 } else { 0.0 }, 0.0, 0.0);

    place(g, BODY, 0.33, V3::ZERO);
    place(g, HANDLE, 0.80, v3(0.045, 0.0, 0.0));
    let port = a.port.unwrap_or((0.05, -0.03));

    // Corredera de pistola o de escopeta
    let slide = match def.kind {
        K::Shotgun => v3(0.0, 0.0, -0.085 * mo.bolt),
        _ if def.name.starts_with("Luger") => v3(0.0, 0.016, -0.018) * mo.bolt,
        _ => v3(0.0, 0.0, -0.034 * mo.bolt),
    };
    place(g, SLIDE, 0.52, slide);

    // Revólver que se abre: gira por la bisagra, con la boca hacia abajo
    if let Some((hz, hy)) = a.hinge {
        let (s, c) = (mo.open * 0.95).sin_cos();
        let rot = |q: V3| v3(q.x, q.y * c - q.z * s, q.y * s + q.z * c);
        let h = v3(0.0, hy, hz);
        put(g, &parts[BREAK], 0.52, |q, n| (base + turn(h + rot(q - h)), turn(rot(n))));
    }

    // Cargador: sale hacia abajo, hacia arriba (Bren, DP) o a la izquierda
    let out = if up_mag { v3(-0.17, 0.10, 0.02) } else if a.side_mag.is_some() { v3(-0.34, -0.10, 0.0) } else if rocket_gun { v3(0.0, 0.0, 0.0) } else { v3(0.0, -0.25, 0.04) };
    let mut mag_at = V3::ZERO;
    let shown = mo.mag < 0.98;
    let drop = out * mo.mag;
    if !parts[MAG].v.is_empty() && shown {
        let sum = parts[MAG].v.iter().fold(V3::ZERO, |a, q| a + q.0);
        mag_at = sum / parts[MAG].v.len() as f32 + bren + drop;
        if !rocket_gun && !up_mag {
            // Lo coge por abajo, para que se vea el cargador y no solo el puño
            let low = parts[MAG].v.iter().fold(9.0f32, |a, q| a.min(q.0.y)) + drop.y;
            mag_at.y = lerp(mag_at.y, low, 0.55);
        }
        // La cabeza del Panzerfaust llega por delante
        place(g, MAG, 0.62, drop + bren + if rocket_gun { v3(-0.10, -0.12, 0.35) * mo.mag } else { V3::ZERO });
    }
    if let Some((z, y)) = a.drum.filter(|_| def.name == "PPSh-41") {
        mag_at = v3(0.0, y, z) + drop;
        if shown {
            let c = base + turn(mag_at);
            g.set(m::GUN).cylinder(c - f * 0.026, c + f * 0.026, 0.078, 0.078, 22, BLUED, true);
            for (rad, h) in [(0.060, 0.028), (0.022, 0.031)] {
                g.cylinder(c - f * h, c + f * h, rad, rad, 18, STEEL, true);
            }
        }
    }
    if let Some((z, y)) = a.pan {
        mag_at = v3(0.0, y, z) + drop;
        if shown {
            let c = base + turn(mag_at);
            g.set(m::GUN).cylinder(c - u * 0.008, c + u * 0.008, 0.118, 0.118, 28, BLUED, true);
            for (rad, h) in [(0.092, 0.011), (0.030, 0.015)] {
                g.cylinder(c, c + u * h, rad, rad, 24, STEEL, true);
            }
        }
    }
    if let Some((z, y)) = a.side_mag {
        mag_at = v3(-0.125, y, z) + drop;
        if shown {
            g.set(m::GUN).obox(base + turn(mag_at), ax, [0.098, 0.011, 0.017], BLUED);
        }
        g.set(m::GUN).obox(at(-0.034, y, z), ax, [0.020, 0.016, 0.026], STEEL);
    }
    let (gz, gy) = a.grip.unwrap_or((-0.045, -0.075));
    if pistol && how == Load::Mag {
        // Dentro de la empuñadura: solo se ve al sacarlo
        let axis = (u * 0.95 + f * 0.28).norm();
        mag_at = v3(0.0, gy, gz) - v3(0.0, 0.95, 0.28) * (0.035 + 0.22 * mo.mag);
        if mo.mag > 0.02 && shown {
            let q = base + turn(mag_at);
            g.set(m::GUN).obox(q, [r, axis, r.cross(axis).norm()], [0.0075, 0.050, 0.014], STEEL);
        }
    }

    // Cerrojo de manivela, o la palanca de las automáticas
    let mut knob = at(0.0, port.1, port.0);
    if let Some((z, y)) = a.bolt {
        let z = z - mo.bolt * if bolt_action(idx) { 0.085 } else { 0.055 };
        g.set(m::GUN);
        if bolt_action(idx) {
            let (s, c) = lerp(-0.95, 0.45, mo.turn).sin_cos();
            let arm = r * c + u * s;
            g.cylinder(at(0.0, y, z - 0.045), at(0.0, y, z + 0.085), 0.0088, 0.0088, 12, [0.55, 0.56, 0.58, 1.0], true);
            let from = at(0.0, y, z) + arm * 0.008;
            knob = at(0.0, y, z - 0.006) + arm * 0.050;
            g.cylinder(from, knob, 0.0045, 0.0045, 8, [0.44, 0.45, 0.47, 1.0], false);
            g.sphere_hi(knob, v3(0.0098, 0.0098, 0.0098), [0.36, 0.37, 0.39, 1.0]);
        } else {
            knob = at(0.026, y, z);
            g.obox(knob, ax, [0.012, 0.0045, 0.0055], STEEL);
        }
    }
    // Recámara abierta, con el hueco oscuro
    if mo.bolt > 0.15 && !pistol && near {
        g.set(m::GUN).obox(at(0.0, port.1 + 0.002, port.0), ax, [0.0172, 0.0065, 0.020], [0.05, 0.05, 0.06, 1.0]);
    }

    // Miras: el punto queda en la línea y el alza, por debajo o en anillo
    if !pistol {
        let x = -side;
        g.set(m::GUN);
        if rocket_gun {
            for (z, w) in [(0.0f32, 0.010f32), (0.36, 0.0018)] {
                g.obox(at(x * 0.5, -0.020, z), ax, [side * 0.5, 0.004, 0.005], STEEL);
                g.obox(at(x, -0.010, z), ax, [w, 0.008, 0.003], BLUED);
            }
        } else {
            g.obox(at(0.0, -0.007, a.front), ax, [0.0016, 0.007, 0.004], BLUED);
        }
        g.next_id();
        g.auto = false;
        let rz = if rocket_gun { 0.0 } else { a.rear };
        for k in 0..12 {
            let q = (k as f32 + 0.5) / 12.0 * 2.0 * PI;
            let d = r * q.cos() + u * q.sin();
            g.obox(at(x, 0.0, rz) + d * 0.0072, [d, f.cross(d).norm(), f], [0.0018, 0.0022, 0.0025], STEEL);
        }
        g.auto = true;
    }
    if def.kind == K::Sniper {
        // Mira telescópica
        let tube = |g: &mut Geo, z0: f32, z1: f32, r0: f32, r1: f32| {
            g.set(m::GUN).cylinder(at(0.0, 0.0, z0), at(0.0, 0.0, z1), r0, r1, 14, BLUED, true);
        };
        tube(g, -0.13, 0.14, 0.0125, 0.0125);
        tube(g, -0.20, -0.13, 0.0185, 0.0125);
        tube(g, 0.14, 0.20, 0.0125, 0.021);
        g.cylinder(at(0.0, 0.008, 0.0), at(0.0, 0.026, 0.0), 0.0095, 0.0095, 10, STEEL, true);
        for z in [-0.075f32, 0.085] {
            g.obox(at(0.0, -0.014, z), ax, [0.0145, 0.018, 0.008], STEEL);
        }
    }

    // Lo que se está metiendo en el arma
    let mut round_at = at(0.0, port.1, port.0);
    if let Some(k) = mo.round {
        let far = 1.0 - k;
        let size = casing_of(idx);
        match how {
            Load::Clip | Load::EnBloc => {
                let c = at(-0.16 * far, port.1 + 0.030 + 0.07 * far, port.0 - 0.04 * far);
                round_at = c - r * 0.045 + u * 0.020 - f * 0.01;
                for n in 0..5 {
                    cartridge(g, c + u * (n as f32 * 0.0125 - 0.012), f, size, true);
                }
                g.set(m::GUN).obox(c + u * 0.013 - f * 0.026, ax, [0.0075, 0.034, 0.003], STEEL);
            }
            Load::Shells => {
                round_at = at(0.0, port.1 - 0.040 - 0.16 * far, port.0 + 0.02 - 0.05 * far);
                cartridge(g, round_at, f, size, true);
            }
            Load::Gate | Load::Break => {
                let (z, y) = a.drum.unwrap_or(port);
                round_at = at(0.020 + 0.03 * far, y + 0.03 * mo.open + 0.12 * far * if how == Load::Break { 1.0 } else { -0.4 }, z - 0.05 - 0.05 * far);
                for n in 0..if how == Load::Break { 6 } else { 1 } {
                    let q = n as f32 / 6.0 * 2.0 * PI;
                    let ring = if how == Load::Break { (r * q.cos() + f * q.sin()) * 0.011 } else { V3::ZERO };
                    cartridge(g, round_at + ring, if how == Load::Break { -u } else { f }, (0.0052, 0.024, false), true);
                }
            }
            Load::Rocket if def.name != "Panzerfaust" => {
                // Por detrás del tubo; en el PIAT, por la boca
                let (mz, my) = a.muzzle.unwrap_or((0.7, -0.05));
                let z = if def.name == "PIAT" { mz + 0.02 + 0.34 * far } else { mz - gun_length(a) + 0.10 - 0.62 * far };
                round_at = at(-0.05 * far, my - 0.05 * far, z);
                rocket(g, round_at, f);
            }
            _ => round_at = at(-0.10 * mo.mag, -0.05 - 0.12 * mo.mag, a.muzzle.map_or(0.6, |q| q.0) - 0.15 + 0.35 * mo.mag),
        }
    }

    g.set(m::PLAIN);
    let (mz, my) = a.muzzle.unwrap_or((0.5, -0.03));
    let right_axis = if rocket_gun { u } else if pistol || gz > -0.06 { (u * 0.95 + f * 0.27).norm() } else { (f * 0.75 + u * 0.45).norm() };
    let (left, left_axis) = match a.fore {
        Some((z, y)) => (at(0.0, y, z), if a.vertical { (u * 0.95 + f * 0.2).norm() } else { f }),
        None => (at(-0.012, gy - 0.010, gz + 0.005), (u * 0.8 + f * 0.6).norm()),
    };
    let (left, left_axis) = match mo.left {
        Hold::Fore => (left, left_axis),
        Hold::Mag => (base + turn(mag_at + if mag_at == V3::ZERO { out } else { V3::ZERO }), if up_mag { r } else if a.side_mag.is_some() { f } else { u }),
        Hold::Round => (round_at, if rocket_gun { f } else { (f * 0.8 + r * 0.6).norm() }),
    };
    Held {
        tip: at(0.0, my, mz + 0.005),
        port: at(0.02, port.1, port.0),
        // En la pistola, más abajo: si no, el puño tapa la corredera y las miras
        right: if mo.right_on_bolt { knob } else { at(0.0, gy - if pistol { 0.026 } else { 0.0 }, gz - if pistol { 0.004 } else { 0.0 }) },
        right_axis: if mo.right_on_bolt { (f * 0.9 - u * 0.4).norm() } else { right_axis },
        left,
        left_axis,
        cradle: mo.left == Hold::Fore && a.fore.is_some() && !a.vertical,
    }
}

/// De la culata a la boca.
fn gun_length(a: &Art) -> f32 {
    let (lo, hi) = a.parts[1][BODY].v.iter().fold((9.0f32, -9.0f32), |(l, h), q| (l.min(q.0.z), h.max(q.0.z)));
    hi - lo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::GUNS;

    #[test]
    fn todas_tienen_dibujo() {
        for (k, d) in GUNS.iter().enumerate() {
            let need = !matches!(d.kind, K::Mounted | K::Melee);
            assert_eq!(art(k as u8).is_some(), need, "{}", d.name);
            if let Some(a) = art(k as u8) {
                assert!(a.grip.is_some() && a.muzzle.is_some(), "{}", d.name);
                assert!(a.parts[0][BODY].v.len() > a.parts[1][BODY].v.len(), "{}", d.name);
                assert_eq!(a.bolt.is_some() || !bolt_action(k as u8), true, "{}", d.name);
            }
        }
    }

    /// Al apuntar, el arma no tapa el blanco.
    #[test]
    fn la_linea_de_mira_esta_libre() {
        for (k, d) in GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee | K::Pistol | K::Rocket)) {
            let a = art(k as u8).unwrap();
            assert!(a.above_line() < 0.0, "{}: {}", d.name, a.above_line());
        }
    }

    /// Al terminar de disparar y de recargar, todo vuelve a su sitio y sin saltos.
    #[test]
    fn el_movimiento_empieza_y_acaba_en_reposo() {
        for (k, d) in GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee)) {
            let k = k as u8;
            let end = motion(k, d.interval.max(0.1), false, None);
            assert!(end.bolt < 0.02 && end.turn < 0.02 && !end.right_on_bolt, "{}: {end:?}", d.name);
            for dry in [false, true] {
                let (a, b) = (motion(k, 9.0, dry, Some(0.0)), motion(k, 9.0, dry, Some(1.0)));
                assert!(a.tilt < 0.01 && b.tilt < 0.01, "{}", d.name);
                assert!(b.bolt < 0.02 && b.mag < 0.02 && b.open < 0.02 && b.round.is_none(), "{}: {b:?}", d.name);
                assert!((motion(k, 9.0, dry, None).bolt - a.bolt).abs() < 0.02, "{}: salto al empezar", d.name);
                let mut last = a;
                for n in 1..=200 {
                    let q = motion(k, 9.0, dry, Some(n as f32 / 200.0));
                    assert!((q.bolt - last.bolt).abs() < 0.35 && (q.mag - last.mag).abs() < 0.35, "{}", d.name);
                    last = q;
                }
            }
            // Todo casquillo salta con el arma abierta
            if let Some(t) = eject_delay(k) {
                assert!(motion(k, t, false, None).bolt > 0.3, "{}", d.name);
            }
        }
    }
}
