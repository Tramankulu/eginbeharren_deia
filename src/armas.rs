//! Las armas: el perfil dibujado de `tools/arsenal.py` con sus piezas móviles, y
//! cómo se mueven al disparar y al recargar.

use crate::figura::{bare_hands, read_piece, rocket, thin, Held, Piece, LODS};
use crate::geo::*;
use crate::math::*;
use crate::grabado::Pieza;
use crate::sim::{gun, one_by_one, reload_secs, GunKind as K, LOAD_IN, LOAD_OUT};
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
const BREAK: usize = 3;
const BOLT: usize = 4;

/// Puntos (adelante, arriba) del arma; None si no lo tiene.
type P2 = Option<(f32, f32)>;

/// Malla, número de tinta de cada punto y sus versiones simplificadas (`figura::LODS`).
struct Solid(Piece, Vec<f32>, Vec<Solid>);

struct Art {
    grip: P2,
    /// Hacia dónde sube la empuñadura (adelante, arriba)
    grip_up: P2,
    /// Mano izquierda: por dónde va el arma y su cara de abajo
    fore: P2,
    muzzle: P2,
    port: P2,
    mag: P2,
    hinge: P2,
    drum: P2,
    gate: P2,
    knob: V3,
    vertical: bool,
    /// Cargador que entra por la izquierda: dónde se coge
    side_mag: f32,
    pan: bool,
    bolt_y: f32,
    rear: f32,
    /// Solo lo miran las pruebas
    #[allow(dead_code)]
    front: f32,
    /// Lo que se aparta el arma de sus miras
    side: f32,
    /// De cerca y de lejos
    parts: [Vec<Solid>; 2],
}

/// Una mano del jugador: muñeca, antebrazo y malla.
struct Pose {
    wrist: V3,
    arm: V3,
    skin: Solid,
}

struct Kit {
    guns: HashMap<String, Art>,
    poses: Vec<Pose>,
    /// Manga de cada ejército, en el orden de `sim::nation`
    sleeves: Vec<Solid>,
}

fn kit() -> &'static Kit {
    static A: OnceLock<Kit> = OnceLock::new();
    A.get_or_init(|| {
        let d: &[u8] = include_bytes!("../assets/figuras/armas.bin");
        fn f(d: &[u8], o: &mut usize) -> f32 {
            *o += 4;
            f32::from_le_bytes([d[*o - 4], d[*o - 3], d[*o - 2], d[*o - 1]])
        }
        fn vec(d: &[u8], o: &mut usize) -> V3 {
            v3(f(d, o), f(d, o), f(d, o))
        }
        fn solid(d: &[u8], o: &mut usize) -> Solid {
            let p = read_piece(d, o);
            let ids: Vec<f32> = d[*o..*o + p.v.len()].iter().map(|&b| b as f32 / 255.0).collect();
            *o += p.v.len();
            let less = LODS[1..].iter().map(|&c| {
                let (q, from) = thin(&p, c);
                Solid(q, from.iter().map(|&k| ids[k]).collect(), Vec::new())
            }).collect();
            Solid(p, ids, less)
        }
        let mut o = 2;
        let guns = (0..u16::from_le_bytes([d[0], d[1]]))
            .map(|_| {
                let l = d[o] as usize;
                let name = String::from_utf8_lossy(&d[o + 1..o + 1 + l]).to_string();
                o += 1 + l;
                let [grip, grip_up, fore, muzzle, port, mag, hinge, drum, gate] = std::array::from_fn(|_| {
                    let q = (f(d, &mut o), f(d, &mut o));
                    (q.0 < 8.0).then_some(q)
                });
                let knob = vec(d, &mut o);
                let [vertical, side_mag, pan, bolt_y, rear, front, side] = std::array::from_fn(|_| f(d, &mut o));
                let parts = std::array::from_fn(|_| (0..5).map(|_| solid(d, &mut o)).collect());
                (name, Art { grip, grip_up, fore, muzzle, port, mag, hinge, drum, gate, knob, vertical: vertical > 0.5, side_mag, pan: pan > 0.5, bolt_y, rear, front, side, parts })
            })
            .collect();
        let poses = (0..5).map(|_| Pose { wrist: vec(d, &mut o), arm: vec(d, &mut o), skin: solid(d, &mut o) }).collect();
        let sleeves = (0..4).map(|_| solid(d, &mut o)).collect();
        Kit { guns, poses, sleeves }
    })
}

fn art(idx: u8) -> Option<&'static Art> {
    let name = gun(idx).name.trim_end_matches(" (mira)");
    kit().guns.get(if name == "Springfield" { "M1903 Springfield" } else { name })
}

/// A qué distancia del origen del arma está el alza (hacia la boca).
pub fn rear_sight(idx: u8) -> f32 {
    art(idx).map_or(0.10, |a| a.rear)
}

/// Perfil del arma para dibujarlo en pantalla: puntos (adelante, arriba), sitio
/// en `materiales.png`, luz, y triángulos del fondo hacia delante.
pub type Profile = (Vec<([f32; 2], [f32; 2], f32)>, Vec<u16>);

pub fn profile(idx: u8) -> Option<&'static Profile> {
    static P: OnceLock<Vec<Option<Profile>>> = OnceLock::new();
    P.get_or_init(|| {
        (0..crate::sim::GUNS.len() as u8)
            .map(|idx| {
                let a = art(idx)?;
                let (mut v, mut t) = (Vec::new(), Vec::new());
                for p in a.parts[1].iter().map(|s| &s.0) {
                    let b = v.len();
                    v.extend(p.v.iter().map(|q| {
                        let l = q.1.dot(v3(0.5, 0.8, -0.2).norm());
                        ([q.0.z, q.0.y], q.2, 0.62 + 0.62 * ((l + 0.1) * 1.4).clamp(0.0, 1.0))
                    }));
                    for k in p.i.chunks(3) {
                        let q = [0, 1, 2].map(|n| &p.v[k[n] as usize]);
                        if q.iter().map(|q| q.1.x).sum::<f32>() > 0.0 {
                            t.push((q.iter().map(|q| q.0.x).sum::<f32>(), [0, 1, 2].map(|n| (b + k[n] as usize) as u16)));
                        }
                    }
                }
                t.sort_by(|a, b| a.0.total_cmp(&b.0));
                Some((v, t.into_iter().flat_map(|t| t.1).collect()))
            })
            .collect()
    })[idx as usize]
        .as_ref()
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
    /// Donde siempre: la derecha en la empuñadura, la izquierda bajo la caña
    #[default]
    Rest,
    /// En el cargador, lo acompañe a donde vaya
    Mag,
    /// Con el peine o el cartucho
    Round,
    /// En el cerrojo o la palanca
    Bolt,
    /// Fuera de la vista, buscando en la cartuchera
    Pouch,
}

/// Una mano va de un sitio a otro: `k` de 0 (aún en `from`) a 1 (ya en `to`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Reach {
    pub from: Hold,
    pub to: Hold,
    pub k: f32,
}

impl Reach {
    /// Adónde ha salido la mano según el momento `t`; cada viaje dura `d`.
    fn at(t: f32, d: f32, keys: &[(f32, Hold)]) -> Reach {
        let mut r = Reach::default();
        for &(t0, to) in keys.iter().take_while(|k| t >= k.0) {
            r = Reach { from: r.to, to, k: ramp(t, t0, t0 + d) };
        }
        r
    }
    pub fn resting(&self) -> bool {
        self.to == Hold::Rest && (self.k >= 1.0 || self.from == Hold::Rest)
    }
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
    /// El cargador vacío, que se suelta y cae: 0 en su sitio, 1 fuera de la vista
    pub fall: Option<f32>,
    /// Revólver abierto
    pub open: f32,
    /// Lo que entra en el arma: 0 lejos, 1 dentro
    pub round: Option<f32>,
    /// Balas que lleva la mano, y cuánto las ha empujado ya el pulgar (0 a 1)
    pub count: u8,
    pub push: f32,
    /// Peine que salta del arma: cuánto ha volado (0 a 1) y las balas que aún lleva
    pub toss: Option<(f32, u8)>,
    /// El arma gastada se tira y sube otra: 0 en las manos, 1 fuera de la vista
    pub away: f32,
    pub left: Reach,
    pub right: Reach,
    /// El arma sube y se ladea para enseñar lo que se hace
    pub tilt: f32,
    /// Ya no enseña el cargador, sino el cerrojo: 0 a 1
    pub cock: f32,
    /// Sacudida del arma al encajar algo
    pub jolt: f32,
    /// Balas de la cinta que se ha tragado ya una ametralladora montada
    pub belt: f32,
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

/// Golpe en `t0` que se apaga enseguida.
fn knock(t: f32, t0: f32) -> f32 {
    let q = (t - t0) / 0.05;
    if (0.0..4.0).contains(&q) { (q * 2.2).sin() * (-q * 1.1).exp() } else { 0.0 }
}

/// Tiene la palanca de montar a la izquierda (MP40, BAR…): la alcanza la mano izquierda.
pub fn bolt_on_left(idx: u8) -> bool {
    art(idx).is_some_and(|a| a.knob.x < 0.0)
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
/// recarga por `reload` (0..1). `dry`: el arma está vacía; `rounds`: cuántos cartuchos se
/// meten, si van de uno en uno.
/// Cómo se llena un fusil de cerrojo: cuántas veces va la mano, y si lleva peine o balas sueltas.
/// Con mira no cabe el peine; con pocas balas gastadas no merece la pena.
fn feeds(idx: u8, dry: bool, rounds: u32) -> (u32, bool) {
    let d = gun(idx);
    if d.kind == K::Sniper || !dry && rounds < 5 {
        (if dry { 5 } else { rounds.clamp(1, 5) }, false)
    } else {
        (if dry { d.mag.div_ceil(5) } else { 1 }, true)
    }
}
/// Entre qué alturas de la recarga se meten las balas de un fusil de cerrojo.
const FEED: (f32, f32) = (0.27, 0.75);

pub fn motion(idx: u8, shot: f32, dry: bool, reload: Option<f32>, rounds: u32) -> Motion {
    use Hold::*;
    let d = gun(idx);
    let how = load_of(idx);
    let mut m = Motion::default();
    // Se queda abierta al vaciarse
    let holds = how == Load::EnBloc || how == Load::Mag && matches!(d.kind, K::Semi | K::Pistol);
    let Some(t) = reload else {
        let c = shot / d.interval;
        match how {
            Load::Clip => {
                m.turn = trip(c, 0.26, 0.34, 0.72, 0.80);
                m.bolt = trip(c, 0.33, 0.47, 0.55, 0.72);
                m.right = Reach::at(c, 0.12, &[(0.12, Bolt), (0.82, Rest)]);
                m.jolt = 0.5 * (knock(c, 0.46) + knock(c, 0.72));
            }
            Load::Shells => {
                m.bolt = trip(c, 0.24, 0.40, 0.50, 0.68);
                m.jolt = 0.5 * (knock(c, 0.40) + knock(c, 0.68));
            }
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
    m.tilt = trip(t, 0.0, 0.14, 0.86, 1.0);
    match how {
        Load::Mag => {
            // El que va encima o al lado no cae solo: hay que quitarlo
            let drops = dry && (swaps_mag(idx) || d.kind == K::Pistol);
            if dry && !drops {
                m.mag = trip(t, 0.14, 0.30, 0.36, 0.55);
                m.jolt = 0.7 * knock(t, 0.14) + 1.3 * knock(t, 0.55);
            } else if dry {
                // Vacío: lo suelta, cae solo y la mano ya viene con otro
                m.fall = (0.13..0.36).contains(&t).then(|| (t - 0.13) / 0.23);
                m.mag = trip(t, 0.13, 0.20, 0.36, 0.55);
                m.jolt = 0.7 * knock(t, 0.13) + 1.3 * knock(t, 0.55);
            } else {
                // Con balas dentro: lo saca a mano, se lo guarda y vuelve con uno lleno
                m.mag = trip(t, 0.18, 0.40, 0.48, 0.74);
                m.jolt = 0.7 * knock(t, 0.18) + 1.3 * knock(t, 0.74);
            }
            // El cerrojo, con la mano del lado en que esté
            let lefty = dry && (d.kind == K::Pistol || bolt_on_left(idx));
            m.left = match (dry, lefty) {
                (true, _) if !drops => Reach::at(t, 0.10, &[(0.03, Mag), (0.60, Rest)]),
                (true, true) => Reach::at(t, 0.09, &[(0.03, Mag), (0.15, Pouch), (0.27, Mag), (0.59, Bolt), (0.84, Rest)]),
                (true, false) => Reach::at(t, 0.10, &[(0.03, Mag), (0.15, Pouch), (0.27, Mag), (0.60, Rest)]),
                _ => Reach::at(t, 0.12, &[(0.05, Mag), (0.80, Rest)]),
            };
            m.cock = if dry { trip(t, 0.56, 0.68, 0.86, 1.0) } else { 0.0 };
            if holds && dry {
                m.bolt = 1.0 - ramp(t, 0.76, 0.79);
                m.jolt += 0.8 * knock(t, 0.78);
            } else if dry {
                m.bolt = trip(t, 0.74, 0.81, 0.83, 0.86);
                m.jolt += 0.8 * knock(t, 0.85);
            }
            if dry && !lefty {
                m.right = Reach::at(t, 0.09, &[(0.64, Bolt), (0.86, Rest)]);
            }
        }
        Load::Clip => {
            m.turn = trip(t, 0.10, 0.15, 0.86, 0.90);
            m.bolt = trip(t, 0.14, 0.23, 0.77, 0.87);
            m.cock = 1.0 - trip(t, 0.20, 0.30, 0.72, 0.80);
            m.jolt = 0.6 * knock(t, 0.23) + 0.9 * knock(t, 0.87);
            let (n, clip) = feeds(idx, dry, rounds);
            let wide = (FEED.1 - FEED.0) / n as f32;
            // Qué viaje es y cuánto lleva de él
            let c = ((t - FEED.0) / wide).clamp(0.0, n as f32);
            let (k, u) = (c.floor().min(n as f32 - 1.0), c - c.floor().min(n as f32 - 1.0));
            let at = |k: f32, u: f32| FEED.0 + (k + u) * wide;
            if clip {
                m.count = 5;
                // El pulgar baja las balas; el peine vacío se queda puesto hasta que lo quitan
                m.push = ramp(u, 0.52, 0.80);
                let last = k == n as f32 - 1.0;
                m.round = (t > FEED.0 && (u < 0.88 || last && t < 0.80)).then(|| ramp(u, 0.02, 0.44));
                let off = if t >= 0.80 { Some(0.80) } else if last && k > 0.0 && u < 0.5 { Some(at(k - 1.0, 0.88)) } else { None };
                m.toss = off.map(|t0| ((t - t0) / 0.17, 0)).filter(|q| q.0 < 1.0);
                m.jolt += 0.5 * knock(t, at(k, 0.46)) + 0.7 * knock(t, at(k, 0.80));
                let mut path = vec![(0.02, Bolt), (0.215, Pouch)];
                for q in 0..n {
                    path.push((at(q as f32, 0.0) - 0.03, Round));
                    path.push((at(q as f32, 0.88), if q + 1 < n { Pouch } else { Bolt }));
                }
                path.push((0.91, Rest));
                m.right = Reach::at(t, 0.07, &path);
            } else {
                m.count = 1;
                m.round = (t > FEED.0 && t < FEED.1).then(|| trip(u, 0.02, 0.62, 0.74, 1.0));
                m.push = if u < 0.80 { ramp(u, 0.60, 0.72) } else { 1.0 };
                m.jolt += 0.4 * knock(t, at(k, 0.66));
                m.right = Reach::at(t, 0.08, &[(0.02, Bolt), (0.20, Round), (FEED.1 - 0.02, Bolt), (0.91, Rest)]);
            }
        }
        Load::EnBloc => {
            m.bolt = if dry { 1.0 - ramp(t, 0.77, 0.80) } else { trip(t, 0.10, 0.18, 0.77, 0.80) };
            m.count = 8;
            m.round = (t > 0.28 && t < 0.72).then(|| ramp(t, 0.32, 0.56));
            m.push = ramp(t, 0.58, 0.69);
            m.cock = trip(t, 0.66, 0.76, 0.86, 1.0);
            // A medias: abre, y el peine empezado salta con las balas que le quedan
            if !dry {
                m.toss = (0.20..0.42).contains(&t).then(|| ((t - 0.20) / 0.22, 8u32.saturating_sub(rounds).clamp(1, 7) as u8));
                m.jolt = 0.7 * knock(t, 0.20);
            }
            // Mete el pulgar y lo quita deprisa, antes de que el cerrojo lo pille
            m.right = if dry { Reach::at(t, 0.10, &[(0.06, Pouch), (0.27, Round), (0.70, Rest)]) } else { Reach::at(t, 0.08, &[(0.01, Bolt), (0.20, Pouch), (0.28, Round), (0.70, Rest)]) };
            m.jolt += 0.6 * knock(t, 0.69) + 1.2 * knock(t, 0.79);
        }
        Load::Shells | Load::Gate => {
            // En segundos: lo que dura depende de los que falten
            let (n, each) = (rounds.max(1) as f32, one_by_one(d).unwrap_or(0.5));
            let total = reload_secs(d, rounds.max(1), dry);
            let s = t * total;
            let c = (s - LOAD_IN) / each;
            m.tilt = trip(s, 0.0, 0.30, total - 0.30, total);
            m.round = (0.0..n).contains(&c).then(|| trip(c.fract(), 0.05, 0.62, 0.70, 1.0));
            m.left = Reach::at(s, 0.16, &[(0.02, Pouch), (LOAD_IN - 0.12, Round), (total - LOAD_OUT, Rest)]);
            m.jolt = if m.round.is_some() { 0.6 * knock(c.fract(), 0.62) } else { 0.0 };
            // Con un cartucho ya en la recámara no hace falta bombear
            if how == Load::Shells && dry {
                m.bolt = trip(s, total - 0.30, total - 0.20, total - 0.16, total - 0.05);
                m.jolt += 0.8 * knock(s, total - 0.05);
            }
        }
        Load::Break => {
            m.open = trip(t, 0.08, 0.20, 0.78, 0.86);
            // Boca arriba para que caigan las vainas; luego abajo, y de tres en tres
            m.cock = trip(t, 0.24, 0.34, 0.76, 0.88);
            m.count = 3;
            m.push = (t < 0.52) as u8 as f32;
            m.round = [0.30, 0.52].iter().find(|a| (0.0..0.22).contains(&(t - **a))).map(|a| ramp(t, a + 0.01, a + 0.17));
            m.left = Reach::at(t, 0.08, &[(0.10, Pouch), (0.28, Round), (0.52, Pouch), (0.545, Round), (0.74, Rest)]);
            m.jolt = 1.1 * knock(t, 0.20) + 0.5 * knock(t, 0.47) + 0.5 * knock(t, 0.69) + 1.2 * knock(t, 0.86);
        }
        Load::Rocket if d.name == "Panzerfaust" => {
            // De un solo uso: el tubo gastado se tira y se saca otro
            m.tilt = 0.0;
            m.away = trip(t, 0.06, 0.34, 0.52, 0.88);
            m.mag = 1.0 - ramp(t, 0.40, 0.46);
            m.jolt = 0.8 * knock(t, 0.88);
        }
        Load::Rocket => {
            m.mag = 1.0 - ramp(t, 0.30, 0.70);
            m.round = (t > 0.18 && t < 0.80).then(|| ramp(t, 0.25, 0.72));
            m.left = Reach::at(t, 0.10, &[(0.06, Pouch), (0.18, Round), (0.76, Rest)]);
            m.jolt = 0.8 * knock(t, 0.72);
        }
    }
    m
}

/// Ruidos de la recarga: a qué altura (0..1) y qué pieza.
pub fn reload_noises(idx: u8, dry: bool, rounds: u32) -> Vec<(f32, Pieza)> {
    use Pieza::*;
    let d = gun(idx);
    if let Some(each) = one_by_one(d) {
        let total = reload_secs(d, rounds.max(1), dry);
        let shell = d.kind == K::Shotgun;
        let mut v = match (shell, dry) {
            (true, true) => vec![(total - 0.30, CorrederaEscopeta)],
            (true, false) => vec![],
            _ => vec![(total - 0.25, RevolverCierra)],
        };
        v.extend((0..rounds.max(1)).map(|k| (LOAD_IN + each * (k as f32 + 0.62), if shell { Cartucho } else { Bala })));
        if !shell {
            v.push((0.12, RevolverAbre));
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        return v.into_iter().map(|(t, p)| (t / total, p)).collect();
    }
    let mut v = match load_of(idx) {
        Load::Mag => {
            let (out, into, cock) = match d.kind {
                K::Pistol => (PistolaFuera, PistolaDentro, Corredera),
                _ if matches!(d.name, "PPSh-41" | "DP-28") => (TamborFuera, TamborDentro, MontaSubfusil),
                K::Smg if d.name != "StG 44" => (SubfusilFuera, SubfusilDentro, MontaSubfusil),
                _ => (CargadorFuera, CargadorDentro, if d.kind == K::Semi { SueltaCerrojo } else { MontaFusil }),
            };
            if dry { vec![(0.13, out), (0.54, into), (0.75, cock)] } else { vec![(0.18, out), (0.73, into), (0.75, cock)] }
        }
        Load::Clip => {
            let (n, clip) = feeds(idx, dry, rounds);
            let wide = (FEED.1 - FEED.0) / n as f32;
            let mut v = vec![(0.10, CerrojoAbre)];
            v.extend((0..n).map(|k| (FEED.0 + (k as f32 + if clip { 0.50 } else { 0.62 }) * wide, if clip { Peine } else { Bala })));
            v.push((0.80, CerrojoCierra));
            return v;
        }
        Load::EnBloc => return vec![(0.10, CerrojoAbre), (0.58, PeineGarand), (0.78, SueltaCerrojo)][dry as usize..].to_vec(),
        Load::Shells | Load::Gate => Vec::new(), // de uno en uno: arriba
        Load::Break => return vec![(0.10, RevolverAbre), (0.24, Casquillo), (0.46, Bala), (0.68, Bala), (0.80, RevolverCierra)],
        Load::Rocket if d.name == "Panzerfaust" => return vec![(0.30, CargadorFuera), (0.84, CargadorDentro)],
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

/// Añade una malla; `f` la lleva a su sitio.
fn put(g: &mut Geo, s: &Solid, f: impl Fn(V3, V3) -> (V3, V3)) {
    let s = if g.lod > 0 { &s.2[g.lod - 1] } else { s };
    let base = g.v.len() as u32;
    for (&(q, n, uv), &id) in s.0.v.iter().zip(&s.1) {
        let (p, n) = f(q, n);
        g.v.push(Vtx { p, n, c: [g.sun, 0.0, 0.0, id], sun: uv[1], ao: uv[0], m: m::WEAPON, uv: [0.0; 2] });
    }
    g.i.extend(s.0.i.iter().map(|&i| base + i as u32));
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

/// Cinta de una ametralladora montada: sube de la caja y entra en el arma, una bala por
/// disparo (`fed`). Una de cada cinco es trazadora, y por ella se nota que corre.
fn feed_belt(g: &mut Geo, at: impl Fn(V3) -> V3, ax: [V3; 3], fed: f32, cloth: bool) {
    const STEP: f32 = 0.0150;
    // De la boca de alimentación al interior de la caja, en arco
    let curve = |t: f32| v3(-0.026, -0.064, 0.082) * ((1.0 - t) * (1.0 - t)) + v3(-0.180, -0.050, 0.082) * (2.0 * t * (1.0 - t)) + v3(-0.180, -0.245, 0.082) * (t * t);
    let first = fed.floor();
    let mut next = STEP * (1.0 - (fed - first));
    let (mut n, mut run, mut last) = (first as u32, 0.0, curve(0.0));
    for k in 1..=60 {
        let q = curve(k as f32 / 60.0);
        run += q.dist(last);
        if run >= next {
            let way = (q - last).norm();
            let way = (at(way) - at(V3::ZERO)).norm();
            cartridge(g, at(q), ax[2], (0.0062, 0.055, false), true);
            if n % 5 == 0 {
                g.cylinder(at(q + V3::Z * 0.036), at(q + V3::Z * 0.0495), 0.0044, 0.0012, 7, [0.80, 0.16, 0.10, 1.0], true);
                g.cylinder(at(q - V3::Z * 0.0290), at(q - V3::Z * 0.0270), 0.0052, 0.0064, 8, [0.80, 0.16, 0.10, 1.0], true);
            }
            let (long, tint) = if cloth { (0.017, [0.76, 0.69, 0.50, 1.0]) } else { (0.008, STEEL) };
            g.set(if cloth { m::PLAIN } else { m::GUN });
            g.obox(at(q - V3::Z * 0.006), [way, ax[2].cross(way).norm(), ax[2]], [STEP * 0.5, 0.0068, long], tint);
            next += STEP;
            n += 1;
        }
        last = q;
    }
    g.set(m::PLAIN);
}

/// Un peine con `n` balas (una sola va sin él), centrado en el origen de `at`. Han bajado
/// `sunk`, y las que quedan por debajo de `floor` ya están dentro del arma.
#[allow(clippy::too_many_arguments)]
fn clip(g: &mut Geo, at: impl Fn(V3) -> V3, ax: [V3; 3], size: (f32, f32, bool), n: u8, bloc: bool, sunk: f32, floor: Option<f32>) {
    let rows = if bloc { 2 } else { 1 };
    for k in 0..n {
        let y = if n == 1 && !bloc { 0.0 } else { (k / rows) as f32 * 0.0118 - 0.020 } - sunk;
        if floor.is_none_or(|v| y > v) {
            cartridge(g, at(v3(if bloc { (k % 2) as f32 * 0.0116 - 0.0058 } else { 0.0 }, y, 0.0)), ax[2], size, true);
        }
    }
    g.set(m::GUN);
    if bloc && floor.is_none_or(|v| -sunk > v - 0.010) {
        for s in [-1.0, 1.0] {
            g.obox(at(v3(0.0126 * s, -0.004 - sunk, -0.020)), ax, [0.0012, 0.022, 0.016], STEEL);
        }
        g.obox(at(v3(0.0, -0.004 - sunk, -0.036)), ax, [0.0134, 0.022, 0.0014], STEEL);
    } else if !bloc && n != 1 {
        g.obox(at(v3(0.0, 0.004, -0.026)), ax, [0.0075, 0.032, 0.003], STEEL);
    }
}

/// Se le cambia un cargador que va por debajo: al recargar se ladea para enseñarlo.
pub fn swaps_mag(idx: u8) -> bool {
    load_of(idx) == Load::Mag && gun(idx).kind != K::Pistol && art(idx).is_some_and(|a| !a.pan && a.side_mag == 0.0) && gun(idx).name != "Bren"
}

/// Cómo coge algo una mano.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Trigger = 0,
    Fist = 1,
    Cradle = 2,
    Pinch = 3,
    Open = 4,
}

/// Una mano puesta en su sitio: qué coge, dónde, y los ejes de la postura.
#[derive(Clone, Copy)]
pub struct Grip {
    pub shape: Shape,
    pub at: V3,
    pub ax: [V3; 3],
}

impl Grip {
    /// A medio camino hacia `o`, por un arco hacia abajo.
    pub fn toward(self, o: Grip, k: f32, sag: V3) -> Grip {
        let mix = |i: usize| self.ax[i].lerp(o.ax[i], k);
        let z = mix(2).norm();
        let y = (mix(1) - z * mix(1).dot(z)).norm();
        // El eje x puede ser de cualquiera de los dos lados: es una mano u otra
        let x = y.cross(z).norm();
        let x = if x.dot(mix(0)) < 0.0 { -x } else { x };
        Grip { shape: if k < 0.5 { self.shape } else { o.shape }, at: self.at.lerp(o.at, k) + sag * (k * PI).sin(), ax: [x, y, z] }
    }
}

/// Dónde acaba la muñeca de una mano y hacia dónde le sale el antebrazo.
pub fn wrist_of(h: &Grip) -> (V3, V3) {
    let p = &kit().poses[h.shape as usize];
    let turn = |q: V3| h.ax[0] * q.x + h.ax[1] * q.y + h.ax[2] * q.z;
    (h.at + turn(p.wrist), turn(p.arm - p.wrist).norm())
}

/// Mano de un soldado, sin manga: la muñeca dobla para que el antebrazo salga hacia `elbow`.
pub fn soldier_hand(g: &mut Geo, h: &Grip, elbow: V3) {
    let turn = |q: V3| h.ax[0] * q.x + h.ax[1] * q.y + h.ax[2] * q.z;
    let (wrist, a) = wrist_of(h);
    let b = (elbow - wrist).norm();
    // El giro más corto que lleva `a` a `b`
    let s = a + b;
    let k = 1.0 / (1.0 + a.dot(b)).max(0.05);
    let bent = |v: V3| v - s * (v.dot(s) * k) + b * (2.0 * v.dot(a));
    put(g, &kit().poses[h.shape as usize].skin, |q, n| {
        let (p, n) = (h.at + turn(q) - wrist, turn(n));
        let w = ((p.dot(a) + 0.022) / 0.044).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        (wrist + p.lerp(bent(p), w), n.lerp(bent(n), w).norm())
    });
}

/// Dibuja una mano y su manga; el brazo viene de `elbow`.
pub fn draw_hand(g: &mut Geo, nat: u8, h: &Grip, elbow: V3) {
    let k = kit();
    let p = &k.poses[h.shape as usize];
    let turn = |q: V3| h.ax[0] * q.x + h.ax[1] * q.y + h.ax[2] * q.z;
    put(g, &p.skin, |q, n| (h.at + turn(q), turn(n)));
    let (wrist, arm) = (h.at + turn(p.wrist), h.at + turn(p.arm));
    // La manga sigue a la muñeca y busca el codo
    let cuff = wrist.lerp(arm, 0.55);
    let back = ((arm - wrist).norm() * 0.55 + (elbow - cuff).norm() * 0.75).norm();
    let x = back.cross(V3::UP).norm();
    let y = x.cross(back).norm();
    put(g, &k.sleeves[nat.min(3) as usize], |q, n| {
        // Sale recta de la muñeca y se dobla hacia el codo
        let t = (-q.z / 0.12).clamp(0.0, 1.0);
        let d = (arm - wrist).norm().lerp(back, t).norm();
        (cuff + x * q.x + y * q.y - d * q.z, x * n.x + y * n.y - back * n.z)
    });
}

/// Dibuja un arma. El origen está bajo el alza y la línea de mira es y = 0;
/// `ax` = derecha, arriba y adelante. `near`: con todo el detalle.
pub fn gun_model(g: &mut Geo, idx: u8, base: V3, ax: [V3; 3], mo: &Motion, near: bool) -> Held {
    gun_held(g, idx, base, ax, mo, near, None)
}

/// Como `gun_model`, en manos de un soldado: `belt` son sus cartucheras (derecha e
/// izquierda), de donde sale la munición y adonde va el cargador vacío.
pub fn gun_held(g: &mut Geo, idx: u8, base: V3, ax: [V3; 3], mo: &Motion, near: bool, belt: Option<[V3; 2]>) -> Held {
    let def = gun(idx);
    let Some(a) = art(idx) else { return bare_hands(base, ax) };
    let parts = &a.parts[!near as usize];
    let [r, u, f] = ax;
    let turn = |q: V3| r * q.x + u * q.y + f * q.z;
    let rocket_gun = def.kind == K::Rocket;
    // El tubo va al hombro: a la derecha de la línea de mira
    let side = if rocket_gun { 0.085 } else { 0.0 };
    let base = base + r * side;
    let at = |x: f32, y: f32, z: f32| base + turn(v3(x, y, z));
    let place = |g: &mut Geo, k: usize, o: V3| put(g, &parts[k], |q, n| (base + turn(q + o), turn(n)));
    let how = load_of(idx);
    let pistol = def.kind == K::Pistol;
    // De dónde sale la munición, en los ejes del arma: de la cartuchera o de fuera de la vista
    let from = |side: usize, unseen: V3| belt.map_or(unseen, |b| v3((b[side] - base).dot(r), (b[side] - base).dot(u), (b[side] - base).dot(f)));

    place(g, BODY, V3::ZERO);
    if def.kind == K::Mounted {
        feed_belt(g, |q| base + turn(q), ax, mo.belt, def.name != "MG42");
    }
    if def.kind == K::Sniper {
        for p in &kit().guns["mira"].parts[!near as usize][..1] {
            put(g, p, |q, n| (base + turn(q), turn(n)));
        }
    }

    // Corredera de pistola o de escopeta
    let slide = match def.kind {
        K::Shotgun => v3(0.0, 0.0, -0.085 * mo.bolt),
        _ if def.name.starts_with("Luger") => v3(0.0, 0.016, -0.018) * mo.bolt,
        _ => v3(0.0, 0.0, -0.034 * mo.bolt),
    };
    place(g, SLIDE, slide);

    // Revólver que se abre: gira por la bisagra, con la boca hacia abajo
    let hinge = a.hinge.map_or(V3::ZERO, |(z, y)| v3(0.0, y, z));
    let (hs, hc) = (mo.open * 0.95).sin_cos();
    let swing = |q: V3| hinge + v3(q.x, (q.y - hinge.y) * hc - (q.z - hinge.z) * hs, (q.y - hinge.y) * hs + (q.z - hinge.z) * hc);
    put(g, &parts[BREAK], |q, n| (base + turn(swing(q)), turn(swing(n + hinge) - hinge)));

    // Cargador: sale hacia abajo, hacia arriba (Bren, DP) o a la izquierda
    let up_mag = a.pan || def.name == "Bren";
    let out = if rocket_gun {
        v3(-0.10, -0.12, 0.35)
    } else if a.pan {
        v3(-0.46, -0.16, -0.04)
    } else if up_mag {
        v3(-0.42, -0.26, -0.06)
    } else if a.side_mag != 0.0 {
        v3(-0.36, -0.26, -0.05)
    } else {
        v3(-0.09, -0.36, 0.03)
    };
    let held_at = a.mag.map_or(V3::ZERO, |(z, y)| v3(a.side_mag - if a.pan { 0.11 } else { 0.0 } + a.side, y, z));
    let out = if belt.is_some() { from(1, out) - held_at } else { out };
    // Primero sale recto y luego se va hacia la cartuchera
    let straight = v3(if a.side_mag != 0.0 { out.x * 0.5 } else { 0.0 }, if a.side_mag != 0.0 { 0.0 } else if up_mag { 0.10 } else if belt.is_some() { -0.12 } else { out.y * 0.5 }, 0.0);
    let drop = straight * (mo.mag * (1.0 - mo.mag) * 2.0) + out * (mo.mag * mo.mag);
    // El de abajo entra y sale basculando sobre su encaje, como los de verdad
    let (ks, kc) = if swaps_mag(idx) { (-0.55 * (mo.mag * 2.5).min(1.0)).sin_cos() } else { (0.0, 1.0) };
    let seat = a.mag.map_or(V3::ZERO, |(z, y)| v3(0.0, y + 0.07, z));
    let rock = |q: V3| v3(q.x, q.y * kc - q.z * ks, q.y * ks + q.z * kc);
    let mag_at = seat + rock(held_at - seat) + drop;
    if let Some(k) = mo.fall {
        // El vacío cae a plomo, girando un poco, hacia donde esté el suelo
        let down = V3::UP * (-0.9 * k * k) + turn(straight.norm()) * (0.10 * k.min(0.4));
        let (ts, tc) = (k * 0.9).sin_cos();
        let tumble = |q: V3| v3(q.x, q.y * tc - q.z * ts, q.y * ts + q.z * tc);
        put(g, &parts[MAG], |q, n| (base + turn(held_at + tumble(q - held_at)) + down, turn(tumble(n))));
    } else if mo.mag < 0.98 && (!pistol || mo.mag > 0.0 || near) {
        put(g, &parts[MAG], |q, n| (base + turn(seat + rock(q - seat) + drop), turn(rock(n))));
    }

    // Cerrojo: gira por su eje y retrocede
    let port = a.port.unwrap_or((0.05, -0.03));
    let back = mo.bolt * if bolt_action(idx) { 0.085 } else { 0.055 };
    let (bs, bc) = (if bolt_action(idx) { mo.turn * 1.15 } else { 0.0 }).sin_cos();
    let work = |q: V3| v3(q.x * bc - (q.y - a.bolt_y) * bs, a.bolt_y + q.x * bs + (q.y - a.bolt_y) * bc, q.z - back);
    let spin = |n: V3| v3(n.x * bc - n.y * bs, n.x * bs + n.y * bc, n.z);
    put(g, &parts[BOLT], |q, n| (base + turn(if bolt_action(idx) { work(q) } else { q - V3::Z * back }), turn(spin(n))));
    let knob = base + turn(if pistol { v3(0.0, port.1 + 0.012, port.0 - 0.05) + slide } else if a.knob.x > 8.0 { v3(0.02, port.1, port.0) } else if bolt_action(idx) { work(a.knob) } else { a.knob - V3::Z * back });

    // Miras de los lanzacohetes, a la izquierda del tubo
    if rocket_gun {
        g.set(m::GUN);
        let x = -side;
        for (z, w) in [(0.0f32, 0.010f32), (0.36, 0.0018)] {
            g.obox(at(x * 0.5, -0.020, z), ax, [side * 0.5, 0.004, 0.005], STEEL);
            g.obox(at(x, -0.010, z), ax, [w, 0.008, 0.003], BLUED);
        }
        g.next_id();
        g.auto = false;
        for k in 0..12 {
            let q = (k as f32 + 0.5) / 12.0 * 2.0 * PI;
            let d = r * q.cos() + u * q.sin();
            g.obox(at(x, 0.0, 0.0) + d * 0.0072, [d, f.cross(d).norm(), f], [0.0018, 0.0022, 0.0025], STEEL);
        }
        g.auto = true;
    }

    // Lo que se está metiendo en el arma
    let mut round_at = at(0.0, port.1, port.0);
    if let Some(k) = mo.round {
        let far = 1.0 - k;
        let size = casing_of(idx);
        // Curva de `from` a `to` que pasa cerca de `via`
        let path = |from: V3, via: V3, to: V3| from * (far * far) + via * (2.0 * k * far) + to * (k * k);
        match how {
            Load::Clip | Load::EnBloc => {
                // Viene de la derecha, se apoya encima y el pulgar empuja abajo
                let bloc = how == Load::EnBloc;
                let top = port.1 + if mo.count > 1 { 0.030 } else { 0.012 };
                let c = path(from(0, v3(0.20, -0.22, port.0 - 0.10)), v3(0.05, port.1 + 0.16, port.0), v3(0.0, top, port.0));
                // Lo que ya ha bajado de la ventana no se ve
                let sunk = mo.push * if bloc { 0.075 } else if mo.count > 1 { 0.066 } else { 0.030 };
                clip(g, |q| base + turn(c + q), ax, size, mo.count, bloc, sunk, (k > 0.98).then_some(port.1 - 0.012 - c.y));
                round_at = base + turn(c) + u * (if mo.count > 1 { 0.030 } else { 0.010 } - sunk * 0.8) + r * 0.012 - f * 0.006;
            }
            Load::Shells => {
                let (z, y) = a.gate.unwrap_or(port);
                round_at = base + turn(path(from(1, v3(-0.16, y - 0.26, z - 0.06)), v3(-0.02, y - 0.10, z - 0.02), v3(0.0, y + 0.010, z + 0.02)));
                cartridge(g, round_at, f, size, true);
            }
            Load::Gate | Load::Break => {
                let (z, y) = a.drum.unwrap_or(port);
                let to = if how == Load::Break { swing(v3(0.0, y, z - 0.035)) } else { v3(0.022, y + 0.004, z - 0.035) };
                round_at = base + turn(path(from(1, v3(-0.18, -0.26, z - 0.08)), to + v3(-0.02, 0.05, -0.08), to));
                let d = if how == Load::Break { (f * hc - u * hs).norm() } else { f };
                let (ra, rb) = (r, d.cross(r));
                for n in 0..if how == Load::Break { 6 } else { 1 } {
                    if how == Load::Break && (n < 3) != (mo.push > 0.5) {
                        continue;
                    }
                    let q = n as f32 / 6.0 * 2.0 * PI;
                    let ring = if how == Load::Break { (ra * q.cos() + rb * q.sin()) * 0.013 } else { V3::ZERO };
                    cartridge(g, round_at + ring, d, (0.0052, 0.024, false), true);
                }
            }
            Load::Rocket if def.name != "Panzerfaust" => {
                // Por detrás del tubo; en el PIAT, por la boca
                let (mz, my) = a.muzzle.unwrap_or((0.7, -0.05));
                let z = if def.name == "PIAT" { mz + 0.02 + 0.34 * far } else { mz - 1.30 + 0.10 - 0.62 * far };
                round_at = at(-0.05 * far, my - 0.05 * far, z);
                rocket(g, round_at, f);
            }
            _ => round_at = base + turn(mag_at),
        }
    }

    // Peine que salta: arriba, a la derecha y dando vueltas
    if let Some((k, n)) = mo.toss {
        let c = at(0.0, port.1 + 0.02, port.0) + r * (0.34 * k) + u * (0.40 * k) - V3::UP * (0.62 * k * k) - f * (0.05 * k);
        let (ts, tc) = (k * 9.0).sin_cos();
        let (tu, tf) = (u * tc + f * ts, f * tc - u * ts);
        clip(g, |q| c + r * q.x + tu * q.y + tf * q.z, [r, tu, tf], casing_of(idx), n, how == Load::EnBloc, 0.0, None);
    }

    g.set(m::PLAIN);
    // Sitios de cada mano. La izquierda es el espejo de la derecha: su eje x va al revés
    let (gz, gy) = a.grip.unwrap_or((-0.045, -0.075));
    let (ez, ey) = a.grip_up.unwrap_or((0.3, 0.95));
    let grip = Grip { shape: Shape::Trigger, at: at(a.side, gy, gz), ax: [r, u * ey + f * ez, f * ey - u * ez] };
    let pouch = |s: f32| match belt {
        // En la cartuchera, con el dorso hacia fuera y la mano entrando de lado
        Some(b) => Grip { shape: Shape::Pinch, at: b[(s < 0.0) as usize], ax: [(b[0] - b[1]).cross(V3::UP).norm() * -1.0, V3::UP, (b[1] - b[0]).norm() * s] },
        None => Grip { shape: Shape::Pinch, at: at(0.16 * s, -0.42, 0.02), ax: [r * s, u, f] },
    };
    let rest = match a.fore {
        Some((z, y)) if a.vertical => Grip { shape: Shape::Fist, at: at(a.side, y, z), ax: [-r, u * 0.97 + f * 0.24, f * 0.97 - u * 0.24] },
        Some((z, y)) => Grip { shape: Shape::Cradle, at: at(a.side, y + 0.026, z) + turn(if def.kind == K::Shotgun { slide } else { V3::ZERO }), ax: [-r, u, f] },
        None => pouch(-1.0),
    };
    // Las montadas se llevan con las dos asas
    let spade = |s: f32| Grip { shape: Shape::Fist, at: at(0.043 * s, gy, gz), ax: [r * s, u, f] };
    let hold = |h: Hold, s: f32| match h {
        Hold::Rest if def.kind == K::Mounted => spade(s),
        Hold::Rest => if s > 0.0 { grip } else { rest },
        Hold::Mag => {
            let p = base + turn(mag_at);
            if a.side_mag != 0.0 {
                Grip { shape: Shape::Fist, at: p, ax: [-u, r, f] }
            } else if a.pan {
                Grip { shape: Shape::Pinch, at: p, ax: [-r, u, f] }
            } else {
                Grip { shape: Shape::Fist, at: p, ax: [r * s, turn(rock(V3::UP)), turn(rock(V3::Z))] }
            }
        }
        Hold::Round => Grip { shape: Shape::Pinch, at: round_at, ax: [r * s, u, f] },
        Hold::Bolt => Grip { shape: Shape::Pinch, at: knob, ax: [r * s, (u * 0.9 + r * 0.3 * s).norm(), f] },
        Hold::Pouch => pouch(s),
    };
    let reach = |q: &Reach, s: f32| hold(q.from, s).toward(hold(q.to, s), q.k, -u * 0.03);
    let (mz, my) = a.muzzle.unwrap_or((0.5, -0.03));
    let (left, right) = (reach(&mo.left, -1.0), reach(&mo.right, 1.0));
    if def.kind == K::Mounted {
        return Held { tip: at(0.0, my, mz + 0.005), port: at(0.045, port.1, port.0), right: right.at, right_axis: u, left: left.at, left_axis: u, cradle: false, hands: [right, left] };
    }
    Held {
        tip: at(0.0, my, mz + 0.005),
        port: at(0.02, port.1, port.0),
        right: grip.at,
        right_axis: grip.ax[1],
        left: if a.fore.is_none() { grip.at - r * 0.012 - u * 0.01 } else if a.vertical { rest.at } else { rest.at - u * 0.026 },
        left_axis: if a.fore.is_none() { (u * 0.8 + f * 0.6).norm() } else if a.vertical { rest.ax[1] } else { f },
        cradle: a.fore.is_some() && !a.vertical,
        hands: [right, left],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::GUNS;

    /// La cinta avanza hacia el arma, y a las cinco balas (de una trazadora a otra) está como al principio.
    #[test]
    fn la_cinta_corre_con_los_disparos() {
        let draw = |fed: f32| {
            let mut g = Geo::new();
            feed_belt(&mut g, |q| q, [V3::X, V3::UP, V3::Z], fed, true);
            g.v.iter().map(|v| v.p).collect::<Vec<_>>()
        };
        let (still, half, again) = (draw(0.0), draw(0.5), draw(5.0));
        assert_eq!(still, again);
        assert!(half[0].x > still[0].x, "la cinta va hacia la caja");
    }

    #[test]
    fn todas_tienen_dibujo() {
        for (k, d) in GUNS.iter().enumerate() {
            let need = d.kind != K::Melee;
            assert_eq!(art(k as u8).is_some(), need, "{}", d.name);
            if let Some(a) = art(k as u8) {
                assert!(a.grip.is_some() && a.muzzle.is_some(), "{}", d.name);
                assert!(a.parts[0][BODY].0.v.len() > a.parts[1][BODY].0.v.len(), "{}", d.name);
                assert!(a.knob.x < 1.0 || !bolt_action(k as u8), "{}", d.name);
                assert!(profile(k as u8).is_some_and(|p| p.1.len() > 300 && p.1.len() <= 5000), "{}: {}", d.name, profile(k as u8).unwrap().1.len());
            }
        }
    }

    /// Al apuntar, el arma no tapa el blanco.
    #[test]
    fn la_linea_de_mira_esta_libre() {
        for (k, d) in GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee | K::Pistol | K::Rocket)) {
            let a = art(k as u8).unwrap();
            // Nada llega a la línea entre el ojo y el punto, salvo el anillo del alza
            let top = a.parts[0].iter().flat_map(|s| &s.0.v).map(|q| q.0).filter(|q| q.x.abs() < 0.004 && q.z > a.rear - 0.13 && (q.z - a.front).abs() > 0.02 && (q.z - a.rear).abs() > 0.02).fold(-1.0f32, |m, q| m.max(q.y));
            assert!(top < -0.004, "{}: {top}", d.name);
        }
    }

    /// Con el arma vacía el cargador se suelta y se monta; con balas dentro, ni una cosa ni la otra.
    #[test]
    fn recarga_completa_y_parcial() {
        for (k, d) in GUNS.iter().enumerate().filter(|(k, d)| load_of(*k as u8) == Load::Mag && !matches!(d.kind, K::Mounted | K::Melee)) {
            let k = k as u8;
            let run = |dry: bool| (0..=100).map(move |n| motion(k, 9.0, dry, Some(n as f32 / 100.0), 0)).collect::<Vec<_>>();
            let cocks = |m: &[Motion]| m.iter().any(|m| m.left.to == Hold::Bolt || m.right.to == Hold::Bolt);
            let (full, part) = (run(true), run(false));
            assert!(cocks(&full) && !cocks(&part), "{}", d.name);
            assert!(part.iter().all(|m| m.fall.is_none() && m.bolt == 0.0), "{}", d.name);
            // El plato y los cargadores de encima o de lado no se caen solos
            assert_eq!(full.iter().any(|m| m.fall.is_some()), swaps_mag(k) || d.kind == K::Pistol, "{}", d.name);
            assert!(full.iter().chain(&part).any(|m| m.mag > 0.98), "{}: no cambia de cargador", d.name);
        }
        let by_name = |n: &str| GUNS.iter().position(|d| d.name == n).unwrap() as u8;
        assert!(["MP40", "BAR", "StG 44"].iter().all(|n| bolt_on_left(by_name(n))) && !bolt_on_left(by_name("Thompson")));
    }

    /// Los fusiles, vacíos, con peine; a medias, con las balas que faltan; con mira, siempre sueltas.
    #[test]
    fn cada_fusil_se_llena_a_su_manera() {
        let by_name = |n: &str| GUNS.iter().position(|d| d.name == n).unwrap() as u8;
        assert_eq!(feeds(by_name("Kar98k"), true, 5), (1, true));
        assert_eq!(feeds(by_name("Lee-Enfield"), true, 10), (2, true));
        assert_eq!(feeds(by_name("Kar98k"), false, 3), (3, false));
        assert!(!feeds(by_name("Kar98k (mira)"), true, 5).1);
        // Tantos ruidos como viajes de la mano
        let load = |k: u8, dry: bool, n: u32| reload_noises(k, dry, n).iter().filter(|q| matches!(q.1, Pieza::Bala | Pieza::Peine)).count();
        assert_eq!((load(by_name("Lee-Enfield"), true, 10), load(by_name("Mosin-Nagant"), false, 3)), (2, 3));
        // El Garand a medias escupe el peine con lo que le queda; vacío, ya lo escupió
        let g = by_name("M1 Garand");
        assert_eq!(motion(g, 9.0, false, Some(0.3), 3).toss.unwrap().1, 5);
        assert!((0..100).all(|n| motion(g, 9.0, true, Some(n as f32 / 100.0), 8).toss.is_none()));
        // La escopeta solo se bombea si estaba vacía
        let s = by_name("Winchester M1897");
        let pumps = |dry| (0..200).any(|n| motion(s, 9.0, dry, Some(n as f32 / 200.0), 3).bolt > 0.9);
        assert!(pumps(true) && !pumps(false));
    }

    /// Al terminar de disparar y de recargar, todo vuelve a su sitio y sin saltos.
    #[test]
    fn el_movimiento_empieza_y_acaba_en_reposo() {
        for (k, d) in GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee)) {
            let k = k as u8;
            let end = motion(k, d.interval.max(0.1), false, None, 0);
            assert!(end.bolt < 0.02 && end.turn < 0.02 && end.right.resting(), "{}: {end:?}", d.name);
            for dry in [false, true] {
                let (a, b) = (motion(k, 9.0, dry, Some(0.0), 4), motion(k, 9.0, dry, Some(1.0), 4));
                assert!(a.tilt < 0.01 && b.tilt < 0.01, "{}", d.name);
                assert!(b.bolt < 0.02 && b.mag < 0.02 && b.open < 0.02 && b.round.is_none() && b.left.resting() && b.right.resting(), "{}: {b:?}", d.name);
                assert!((motion(k, 9.0, dry, None, 0).bolt - a.bolt).abs() < 0.02, "{}: salto al empezar", d.name);
                let mut last = a;
                for n in 1..=200 {
                    let q = motion(k, 9.0, dry, Some(n as f32 / 200.0), 4);
                    assert!((q.bolt - last.bolt).abs() < 0.35 && (q.mag - last.mag).abs() < 0.35, "{}", d.name);
                    last = q;
                }
            }
            // Todo casquillo salta con el arma abierta
            if let Some(t) = eject_delay(k) {
                assert!(motion(k, t, false, None, 0).bolt > 0.3, "{}", d.name);
            }
        }
    }
}
