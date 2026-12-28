//! Soldados: coloca las piezas esculpidas (`tools/figuras.py`) y las armas
//! (`armas.rs`) en primera persona, en las manos de otros y en el suelo.

use crate::armas::{bolt_on_left, draw_hand, gun_held, gun_model, motion, rear_sight, soldier_hand, swaps_mag, wrist_of, Grip, Hold, Motion, Shape, STEEL};
use crate::geo::*;
use crate::math::*;
use crate::sim::{gun, nation as na, GunKind as K};
use std::f32::consts::PI;
use std::sync::OnceLock;

pub(crate) struct Piece {
    /// Posición, normal y sitio en la textura (`soldados.jpg` o `materiales.png`)
    pub v: Vec<(V3, V3, [f32; 2])>,
    pub i: Vec<u16>,
}

/// Lee una pieza de `d` a partir de `o`, que queda detrás.
pub(crate) fn read_piece(d: &[u8], o: &mut usize) -> Piece {
    let u16_at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
    let nv = u16_at(*o) as usize;
    let ni = u32::from_le_bytes([d[*o + 2], d[*o + 3], d[*o + 4], d[*o + 5]]) as usize;
    let p = *o + 6;
    let n = p + nv * 6;
    let uv = n + nv * 3;
    let idx = uv + nv * 4;
    *o = idx + ni * 2;
    let pos = |k: usize| u16_at(p + k * 2) as i16 as f32 / 20000.0;
    let nor = |k: usize| d[n + k] as i8 as f32 / 127.0;
    let tex = |k: usize| u16_at(uv + k * 2) as f32 / 65535.0;
    Piece {
        v: (0..nv).map(|k| (v3(pos(k * 3), pos(k * 3 + 1), pos(k * 3 + 2)), v3(nor(k * 3), nor(k * 3 + 1), nor(k * 3 + 2)), [tex(k * 2), tex(k * 2 + 1)])).collect(),
        i: (0..ni).map(|k| u16_at(idx + k * 2)).collect(),
    }
}

/// Metros de detalle que pierde cada versión simplificada de una pieza.
pub const LODS: [f32; 4] = [0.0, 0.016, 0.04, 0.08];

/// La versión más ligera cuya pérdida no llega a un píxel, si uno mide `px` metros a esa distancia.
pub fn lod_for(px: f32) -> usize {
    LODS.iter().rposition(|&l| l <= px).unwrap_or(0)
}

/// Junta los puntos que caen en el mismo dado de `cell` metros. Los que caen en otro
/// trozo de la textura siguen aparte, pero en el mismo sitio: no se abren rendijas.
/// Devuelve también de qué punto sale cada uno.
pub(crate) fn thin(p: &Piece, cell: f32) -> (Piece, Vec<usize>) {
    use std::collections::HashMap;
    let dice = |q: V3| [q.x, q.y, q.z].map(|x| (x / cell).floor() as i32);
    let mut place: HashMap<[i32; 3], (V3, f32)> = HashMap::new();
    for v in &p.v {
        let e = place.entry(dice(v.0)).or_insert((V3::ZERO, 0.0));
        *e = (e.0 + v.0, e.1 + 1.0);
    }
    let mut known: HashMap<([i32; 3], [i32; 2]), u16> = HashMap::new();
    let (mut v, mut from) = (Vec::<(V3, V3, [f32; 2])>::new(), Vec::new());
    let to: Vec<u16> = p.v.iter().enumerate().map(|(k, &(q, n, uv))| {
        let key = (dice(q), uv.map(|t| (t * 24.0) as i32));
        let at = *known.entry(key).or_insert_with(|| {
            let (sum, count) = place[&key.0];
            v.push((sum / count, V3::ZERO, uv));
            from.push(k);
            (v.len() - 1) as u16
        });
        v[at as usize].1 += n;
        at
    }).collect();
    v.iter_mut().for_each(|p| p.1 = p.1.norm());
    let i = p.i.chunks(3).filter(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| dice(p.v[k as usize].0));
        a != b && b != c && a != c
    }).flatten().map(|&k| to[k as usize]).collect();
    (Piece { v, i }, from)
}

/// Piezas de cada ejército, en el orden de `sim::nation`.
fn pieces() -> &'static [Vec<Piece>] {
    &lods()[0]
}

fn lods() -> &'static [Vec<Vec<Piece>>] {
    static P: OnceLock<Vec<Vec<Vec<Piece>>>> = OnceLock::new();
    P.get_or_init(|| {
        let full = read_all();
        let mut all: Vec<Vec<Vec<Piece>>> = LODS[1..].iter().map(|&c| full.iter().map(|n| n.iter().map(|p| thin(p, c).0).collect()).collect()).collect();
        all.insert(0, full);
        all
    })
}

fn read_all() -> Vec<Vec<Piece>> {
    {
        let d: &[u8] = include_bytes!("../assets/figuras/soldado.bin");
        let mut o = 0;
        (0..4)
            .map(|_| {
                let count = u16::from_le_bytes([d[o], d[o + 1]]);
                o += 2;
                (0..count).map(|_| read_piece(d, &mut o)).collect()
            })
            .collect()
    }
}

// Orden de las piezas en el archivo
const TORSO: usize = 0;
const PACK: usize = 1;
const HEAD: usize = 2;
const HELMET: usize = 3;
const LEG: usize = 4;
const BOOT: usize = 5;
const ARM: usize = 6;
/// Cabeza gritando
const SHOUT: usize = 7;
/// Gorro de piel (URSS) o parches del brazo (EE. UU.)
const EXTRA: usize = 8;
/// Gorra pilotka (URSS)
const PILOTKA: usize = 9;

/// Cabeza del soldado `variant`: las caras segunda y tercera van al final del
/// archivo, tranquila y gritando. No va a la par del gorro (`variant % 3`).
fn head(nat: u8, variant: u8, shout: bool) -> usize {
    let n = pieces()[if nat == na::ZOMBIE { na::DE } else { nat.min(3) } as usize].len();
    match (variant / 3).wrapping_add(variant) % 3 {
        0 if shout => SHOUT,
        0 => HEAD,
        k => n - 6 + 2 * k as usize + shout as usize,
    }
}

/// Torso con abrigo largo, en los ejércitos que lo llevan.
fn coat(nat: u8) -> Option<usize> {
    match nat {
        na::RU => Some(10),
        na::DE | na::ZOMBIE => Some(8),
        _ => None,
    }
}

/// Largo del muslo y del brazo: donde dobla la rodilla o el codo
const KNEE: f32 = 0.44;
const ELBOW: f32 = 0.29;

/// Añade una pieza; `f` lleva cada punto y su normal a su sitio.
fn put(g: &mut Geo, nat: u8, piece: usize, left: bool, f: impl Fn(V3, V3) -> (V3, V3)) {
    let zombie = nat == na::ZOMBIE;
    let Some(p) = lods()[g.lod][if zombie { na::DE } else { nat.min(3) } as usize].get(piece) else { return };
    let base = g.v.len() as u32;
    // Donde cambia el número hay contorno de tinta; la manga nace del hombro sin él
    const ID: [f32; 11] = [0.15, 0.45, 0.70, 0.95, 0.60, 0.85, 0.38, 0.70, 0.95, 0.95, 0.15];
    let id = if coat(nat) == Some(piece) { ID[TORSO] } else { *ID.get(piece).unwrap_or(&ID[HEAD]) } + if left { 0.13 } else { 0.0 };
    for &(q, n, uv) in &p.v {
        let (p, n) = f(q, n);
        let id = if piece == ARM { lerp(ID[TORSO], id, ((-q.y - 0.03) * 9.0).clamp(0.0, 1.0)) } else { id };
        let c = [g.sun, zombie as u8 as f32, 0.0, id];
        g.v.push(Vtx { p, n, c, sun: uv[1], ao: uv[0], m: m::SOLDIER, uv: [0.0; 2] });
    }
    g.i.extend(p.i.iter().map(|&i| base + i as u32));
}

/// Coloca una pieza rígida: origen, ejes (derecha, arriba, adelante) y escala.
fn place(g: &mut Geo, nat: u8, piece: usize, o: V3, ax: [V3; 3], s: f32) {
    let turn = |q: V3| ax[0] * q.x + ax[1] * q.y + ax[2] * q.z;
    put(g, nat, piece, false, |q, n| (o + turn(q) * s, turn(n)));
}

/// Coloca una extremidad que dobla: `a` manda por encima de la articulación
/// (a `joint` del origen), `b` por debajo, y la tela pasa de una a otra.
fn limb(g: &mut Geo, nat: u8, piece: usize, o: V3, a: [V3; 3], b: [V3; 3], joint: f32, stretch: f32, s: f32, left: bool) {
    let turn = |x: &[V3; 3], q: V3| x[0] * q.x + x[1] * q.y + x[2] * q.z;
    let mid = o - a[1] * (joint * s);
    put(g, nat, piece, left, |q, n| {
        // La manga se estrecha hacia el puño
        let k = match piece {
            ARM => 1.0 - 0.24 * ((-q.y - 0.10) / 0.42).clamp(0.0, 1.0),
            // El muslo, más fino donde va bajo la chaqueta, para que no asome por encima
            LEG => 0.76 + 0.24 * (-q.y / 0.30).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let q = v3(q.x * k, q.y, q.z * k);
        let w = ((-q.y - joint + 0.075) / 0.15).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        let low = (q.y + joint) * if q.y < -joint { stretch } else { 1.0 };
        let p = (o + turn(&a, q) * s).lerp(mid + turn(&b, v3(q.x, low, q.z)) * s, w);
        (p, turn(&a, n).lerp(turn(&b, n), w).norm())
    });
}

/// Gira los ejes `from` lo justo para que su -Y apunte a `down`, sin torcerlos.
fn swing(from: [V3; 3], down: V3) -> [V3; 3] {
    let (a, b) = (-from[1], down.norm());
    let s = a + b;
    let k = 1.0 / (1.0 + a.dot(b)).max(0.02);
    let turn = |v: V3| (v - s * (v.dot(s) * k) + b * (2.0 * v.dot(a))).norm();
    [turn(from[0]), -b, turn(from[2])]
}

/// Sin nada en las manos (al elegir ejército)
pub const NO_GUN: u8 = 253;

/// ¿Lleva casco este soldado? (los soviéticos, uno de cada tres; los demás van con gorro o gorra)
pub fn has_helmet(nat: u8, variant: u8) -> bool {
    match nat {
        na::ZOMBIE => false,
        na::RU => variant % 3 == 0,
        _ => true,
    }
}

/// Un casco suelto, por el aire o en el suelo.
pub fn helmet(g: &mut Geo, nat: u8, at: V3, ax: [V3; 3]) {
    place(g, nat, HELMET, at, ax, 1.02);
}

pub struct SoldierLook {
    /// Nación (uniforme y casco); ver `sim::nation`
    pub nation: u8,
    /// Arma en la mano (índice de `GUNS`)
    pub gun: u8,
    pub crouch: f32,
    pub pitch: f32,
    pub has_flag: Option<Col>,
    /// 0 = arma baja, cruzada ante el pecho; 1 = encarada
    pub aim: f32,
    /// Distingue a unos soldados de otros (gorro, gorra o casco)
    pub variant: u8,
    /// Ha perdido el casco
    pub bare: bool,
    /// Avance del culatazo (0..1; 0 = sin culatazo)
    pub melee: f32,
    /// Grita (al disparar)
    pub shout: bool,
    /// Se encoge por un balazo (0..1)
    pub flinch: f32,
    /// Por dónde va la recarga (0..1)
    pub reload: Option<f32>,
    /// Las otras armas, a la espalda y en la cadera (solo se saben las de uno mismo)
    pub spare: [Option<u8>; 2],
    /// Armas con todo el detalle (en el equipamiento, donde se miran de cerca)
    pub fine: bool,
    /// Saludo militar, sin arma: 0 firmes, 0,45 la mano pasa por el cinturón, 1 en la visera
    pub salute: f32,
    /// Ametralladora fija que maneja, por donde se sujeta al trípode: la dibuja `turret`
    pub mounted: Option<V3>,
    /// Tamaño (hay zombis más grandes que una persona)
    pub size: f32,
}

/// Dibuja un soldado. Devuelve cuánto le ha faltado a los brazos (derecho e izquierdo)
/// para llegar a donde tenían que ir las manos.
#[allow(clippy::too_many_arguments)]
pub fn soldier(g: &mut Geo, pos: V3, yaw: f32, death_t: Option<f32>, walk: f32, moving: f32, look: &SoldierLook) -> [f32; 2] {
    let start = g.v.len();
    let fwd0 = V3::from_yaw(yaw);
    let r = V3::right_of_yaw(yaw);
    let dead = death_t.is_some();
    let nat = look.nation;
    let zombie = nat == na::ZOMBIE;
    // Al caer, el cuerpo gira hacia atrás en torno a los pies
    let k = death_t.map_or(0.0, |t| (t * 2.2).min(1.0));
    let k = k * k * (3.0 - 2.0 * k);
    // Tumbado, gira hacia delante: la cabeza queda donde estaban los pies
    let lie = if dead { 0.0 } else { (look.crouch - 1.0).clamp(0.0, 1.0) };
    let (theta, lift) = ((k - lie) * PI * 0.5, k * 0.2 + lie * 0.15);
    let u = V3::UP * theta.cos() - fwd0 * theta.sin();
    let f = fwd0 * theta.cos() + V3::UP * theta.sin();
    let crouch = if dead { 0.0 } else if lie > 0.0 { 1.0 - lie } else { look.crouch };
    let mv = if dead { 0.0 } else { moving.min(1.0) };
    let origin = pos + V3::UP * lift - fwd0 * (lie * 1.50);
    // Hacia dónde mira y apunta, esté como esté el cuerpo
    let (af, au) = if dead { (f, u) } else { (fwd0, V3::UP) };
    let at = |x: f32, y: f32, z: f32| origin + r * x + u * y + f * z;
    let bob = (walk * 2.0).sin().abs() * 0.035 * mv;
    let hip_y = 0.93 - crouch * 0.44 - bob;
    let hips = at(0.0, hip_y, -crouch * 0.10);

    // Piernas: muslo, pantorrilla y bota
    let dir = |a: f32| (f * a.sin() - u * a.cos()).norm();
    let mut legs = [(V3::ZERO, [V3::ZERO; 3]); 2];
    for (sx, phase) in [(-1.0f32, 0.0f32), (1.0, PI)] {
        let step = (walk + phase).sin();
        // De rodillas: una pierna delante y la otra apoyada detrás
        let kneel = if sx < 0.0 { 1.45 } else { 0.25 };
        let thigh = if dead { sx * 0.12 + 0.1 } else { lerp(0.08 * sx.max(0.0) + step * 0.62 * mv, kneel, crouch) };
        let bend = if dead { 0.25 } else { lerp(0.12 + mv * (0.25 + 0.75 * (walk + phase).cos().max(0.0)), if sx < 0.0 { 1.5 } else { 1.75 }, crouch) };
        // Tumbado, las piernas abiertas; al reptar, encoge una y luego la otra
        let (thigh, bend) = (lerp(thigh, 0.04, lie), lerp(bend, 0.08 + 0.7 * step.max(0.0) * mv, lie));
        let hip = hips + r * (sx * 0.095);
        let out = r * (sx * (0.05 + lie * (0.18 + 0.25 * step.max(0.0) * mv)));
        let td = (dir(thigh) + out).norm();
        let knee = hip + td * KNEE;
        let sd = (dir(thigh - bend) + out * 0.3).norm();
        let ankle = knee + sd * 0.40;
        // El bolsillo y los cordones, hacia fuera
        let a = swing([r * sx, u, f], td);
        legs[(sx > 0.0) as usize] = (hip, [a[0] * sx, a[1], a[2]]);
        limb(g, nat, LEG, hip, a, swing(a, sd), KNEE, 1.0, 1.0, sx < 0.0);
        let toe = if dead { 0.5 } else { lerp((-(thigh - bend) * 0.75).clamp(-0.6, 0.3), if sx < 0.0 { 0.0 } else { -1.1 }, crouch) };
        let toe = lerp(toe, -0.75, lie);
        let bf = (f * toe.cos() + u * toe.sin() + r * (sx * 0.12)).norm();
        let bu = (u - bf * u.dot(bf)).norm();
        place(g, nat, BOOT, ankle, [bu.cross(bf).norm(), bu, bf], 1.0);
    }

    // La recarga la hace todo el cuerpo: sube el arma, baja la vista a las manos, se vence hacia
    // la cartuchera y acusa cada golpe
    let mut mo = look.reload.filter(|_| !zombie && !dead && look.gun != NO_GUN).map_or_else(Motion::default, |t| motion(look.gun, 9.0, look.fine, Some(t), 4));
    let busy = mo.tilt * (1.0 - lie);
    let pouch = [mo.left, mo.right].iter().map(|h| (h.to == Hold::Pouch) as u8 as f32 * h.k + (h.from == Hold::Pouch) as u8 as f32 * (1.0 - h.k)).fold(mo.mag, f32::max) * busy;

    // Tronco inclinado hacia delante al correr y al agacharse
    let lean = if dead { 0.0 } else if lie > 0.0 { lerp(0.32, -0.30, lie) } else { 0.10 + 0.20 * mv + 0.22 * crouch + if zombie { 0.18 } else { 0.0 } - 0.50 * look.flinch } + 0.05 * busy + 0.07 * pouch - 0.05 * mo.jolt * busy;
    let tu = (u * lean.cos() + f * lean.sin()).norm();
    let tf = (f * lean.cos() - u * lean.sin()).norm();
    // Al apuntar se perfila: el hombro del arma larga atrás; el de la pistola, delante
    let side_on = look.aim * if look.gun == NO_GUN || look.reload.is_some() { 0.0 } else if gun(look.gun).kind == K::Pistol { -0.75 } else { 0.25 };
    let twist: f32 = side_on * (1.0 - lie) + if dead || zombie { 0.0 } else { if look.gun == NO_GUN { 0.0 } else { 0.35 - 0.25 * lie } } + 0.45 * look.flinch + 0.14 * pouch;
    let (tr, tf) = ((r * twist.cos() - tf * twist.sin()).norm(), (tf * twist.cos() + r * twist.sin()).norm());
    let tax = [tr, tu, tf];
    let on = |x: f32, y: f32, z: f32| hips + tr * x + tu * y + tf * z;
    // El faldón de la chaqueta, o del abrigo, sigue a los muslos, cada lado al suyo: rígido, el
    // muslo lo atravesaba al correr
    let piece = coat(nat).filter(|_| look.variant % 3 == 2).unwrap_or(TORSO);
    let turn = |a: &[V3; 3], q: V3| a[0] * q.x + a[1] * q.y + a[2] * q.z;
    let ease = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    put(g, nat, piece, false, |q, n| {
        let (p0, n0) = (hips + turn(&tax, q), turn(&tax, n));
        let low = ease(-q.y / 0.20);
        if low <= 0.0 {
            return (p0, n0);
        }
        let side = ease(q.x / 0.22 + 0.5);
        let by = |k: usize| {
            let (hip, a) = &legs[k];
            (*hip + turn(a, q - v3(if k == 1 { 0.095 } else { -0.095 }, 0.0, 0.0)), turn(a, n))
        };
        let ((pl, nl), (pr, nr)) = (by(0), by(1));
        let n = n0.lerp(nl.lerp(nr, side), low).norm();
        (p0.lerp(pl.lerp(pr, side), low) + n * (0.014 * low), n)
    });
    if !zombie {
        place(g, nat, PACK, hips, tax, 1.0);
    }
    // Cabeza: mira al frente aunque el tronco se incline
    let pitch = if dead { 0.0 } else { look.pitch.clamp(-1.0, 1.0) };
    let nod = pitch * 0.7 - 0.38 * busy - 0.16 * pouch;
    let hf = (af * nod.cos() + au * nod.sin() - r * (0.16 * pouch) + (au * 0.35 - r * 0.25) * look.flinch + if zombie { r * 0.25 } else { V3::ZERO }).norm();
    let hr = hf.cross(au).norm();
    let hax = [hr, hr.cross(hf).norm(), hf];
    let neck = on(0.0, 0.55, 0.01);
    place(g, nat, head(nat, look.variant, look.shout || zombie), neck, hax, 1.0);
    // Solo algunos zombis conservan el casco; los soviéticos llevan casco, gorro o gorra
    if !look.bare && (!zombie || look.variant % 2 == 0) {
        let hat = if nat == na::RU { [HELMET, EXTRA, PILOTKA][look.variant as usize % 3] } else { HELMET };
        place(g, nat, hat, neck, hax, 1.02);
    }
    if let Some(fc) = look.has_flag {
        g.set(m::PLAIN);
        g.cylinder(on(-0.1, 0.0, -0.32), on(-0.1, 1.6, -0.32), 0.02, 0.02, 6, [0.45, 0.33, 0.22, 1.0], false);
        g.obox(on(-0.1, 1.3, -0.6), [r, u, f], [0.015, 0.22, 0.26], fc);
    }

    let mut backs = 0.0;
    for idx in look.spare.into_iter().flatten() {
        let (base, f, u) = if gun(idx).kind == K::Pistol {
            // En la cadera, boca abajo
            (on(0.205, 0.03, 0.02), (tr * 0.12 - tu).norm(), tf)
        } else {
            // A la espalda, por fuera de la mochila; si van dos, se cruzan
            let s = 1.0 - 2.0 * backs;
            backs += 1.0;
            (on(0.17 * s, 0.10, -0.30 - 0.07 * (backs - 1.0)), (tu * 0.86 - tr * (0.50 * s)).norm(), -tf)
        };
        gun_model(g, idx, base, [f.cross(u).norm(), u, f], &Motion::default(), look.fine);
    }

    // Arma en la línea de tiro y brazos hacia sus empuñaduras
    let pf = (af * pitch.cos() + au * pitch.sin()).norm();
    let armed = !zombie && look.gun != NO_GUN && death_t.map_or(true, |t| t < 0.25);
    let shoulders = [on(0.185, 0.44, 0.0), on(-0.185, 0.44, 0.0)];
    // Mano abierta: hacia dónde van los dedos `z` y hacia dónde mira la palma
    let open = |at: V3, z: V3, palm: V3, s: f32| {
        let z = z.norm();
        let x = -(palm - z * palm.dot(z)).norm();
        Grip { shape: Shape::Open, at, ax: [x, x.cross(z).norm() * s, z] }
    };
    let hang = |s: f32| open(on(0.25 * s, -0.165, 0.03), -tu + tf * 0.12, -tr * s, s);
    let mut hands = [hang(1.0), hang(-1.0)];
    if let Some(at) = look.mounted.filter(|_| !dead) {
        // El arma ya está en el trípode: de `gun_held` solo interesan las manos
        let (base, ax) = on_tripod(at, yaw, look.pitch);
        let (nv, ni) = (g.v.len(), g.i.len());
        hands = gun_held(g, look.gun, base, ax, &Motion::default(), false, None).hands;
        g.v.truncate(nv);
        g.i.truncate(ni);
    } else if armed {
        let kind = gun(look.gun).kind;
        let pistol = kind == K::Pistol;
        // La pistola, a brazo tendido
        let up_base = neck + au * 0.03 + if pistol { r * 0.10 + pf * 0.57 } else { r * 0.09 + pf * 0.30 };
        // Sin apuntar, el arma cruza el pecho con la boca arriba, hacia la izquierda
        let k = if kind == K::Rocket { 1.0 } else if look.reload.is_some() { lie } else { look.aim.clamp(lie, 1.0) };
        let k = k * k * (3.0 - 2.0 * k);
        let (low, low_f) = if pistol { (on(0.10, 0.27, 0.33), tf * 0.80 + tu * 0.42 - tr * 0.30) } else { (on(0.035, 0.225, 0.25), tu * 0.60 - tr * 0.70 + tf * 0.30) };
        // Para recargar la levanta y la acuesta ante el pecho, donde se ve lo que hacen las manos
        let (low, low_f) = if pistol {
            (low.lerp(on(0.07, 0.33, 0.33), busy), low_f.norm().lerp(tf * 0.62 + tu * 0.40 - tr * 0.55, busy))
        } else {
            (low.lerp(on(0.045, 0.30, 0.29), busy), low_f.norm().lerp(tu * 0.36 - tr * 0.80 + tf * 0.42, busy))
        };
        let base = low.lerp(up_base, k) - tu * (0.014 * mo.jolt * busy);
        // Culatazo: el arma gira y la culata sale por delante
        let mk = (look.melee * PI).sin();
        let base = base.lerp(on(0.10, 0.50, 0.30), mk);
        let pf = low_f.norm().lerp(pf, k).norm().lerp((u * 0.75 - r * 0.75 - f * 0.55).norm(), mk).norm();
        let gr = pf.cross(au).norm();
        if kind == K::Rocket && gun(look.gun).name != "Panzerfaust" {
            // Estos se cargan por una punta del tubo, adonde no llega el brazo: solo va a por el cohete
            mo.round = None;
            for h in [&mut mo.left.from, &mut mo.left.to] {
                *h = if *h == Hold::Round { Hold::Pouch } else { *h };
            }
        }
        // El Panzerfaust se echa atrás para alcanzar la punta, donde va la cabeza
        let base = if gun(look.gun).name == "Panzerfaust" { base - pf * (0.17 * mo.tilt) } else { base };
        let belt = [on(0.12, 0.05, 0.19), on(-0.12, 0.05, 0.19)];
        let held = gun_held(g, look.gun, base, [gr, gr.cross(pf).norm(), pf], &mo, look.fine, Some(belt));
        hands = held.hands;
        if pistol {
            // La izquierda cuelga hasta que hace falta
            let l = &mo.left;
            let busy = if l.resting() { 0.0 } else if l.from == Hold::Rest { l.k } else if l.to == Hold::Rest { 1.0 - l.k } else { 1.0 };
            hands[1] = hang(-1.0).toward(hands[1], busy, tf * 0.12);
        }
        for (h, s) in hands.iter_mut().zip([1.0f32, -1.0]) {
            // Lo que se agarra por un eje se agarra desde donde viene el brazo
            if matches!(h.shape, Shape::Fist | Shape::Pinch) {
                let y = h.ax[1];
                let from = shoulders[(s < 0.0) as usize] - tu * 0.27 + tr * (0.13 * s);
                let z = h.at - from;
                let z = (z - y * z.dot(y)).norm();
                h.ax = [z.cross(y).norm() * s, y, z];
            }
        }
    } else if zombie && !dead {
        let sw = (walk * 0.5).sin() * 0.07;
        // Arrastrándose, una mano tira del cuerpo y luego la otra
        let pull = (walk * 1.5).sin() * 0.16;
        let reach = if lie > 0.5 { [(0.26, 1.72 + pull, 0.10), (-0.28, 1.72 - pull, 0.10)] } else { [(0.17, 1.40 + sw, 0.52), (-0.21, 1.34 - sw, 0.46)] };
        hands = [(at(reach[0].0, reach[0].1, reach[0].2), 1.0f32), (at(reach[1].0, reach[1].1, reach[1].2), -1.0)].map(|(at, s)| open(at, f - u * 0.35, -u - r * (0.2 * s), s));
    } else if dead {
        hands = [open(on(0.42, 0.10, 0.12), tr - tu * 0.4, tf, 1.0), open(on(-0.45, 0.28, 0.05), -tr - tu * 0.2, tf, -1.0)];
    } else {
        // Los británicos enseñan la palma; los demás la llevan hacia abajo
        let face = if nat == na::UK { tf * 0.9 + tu * 0.35 } else { tf * 0.35 - tu * 0.85 };
        let keys = [
            hands[0],
            open(on(0.055, 0.085, 0.215), -tr * 0.95 - tu * 0.25 + tf * 0.1, -tf - tu * 0.3, 1.0),
            open(neck + hax[0] * 0.150 + hax[1] * 0.185 + hax[2] * 0.075, -tr * 0.76 + tu * 0.55 + tf * 0.22, face - tr * 0.3, 1.0),
        ];
        let (a, b, k) = if look.salute < 0.45 { (keys[0], keys[1], look.salute / 0.45) } else { (keys[1], keys[2], (look.salute - 0.45) / 0.55) };
        // Al subir, la mano sale por delante de la cara, no a través
        hands[0] = a.toward(b, k, tf * 0.10 + tr * 0.10);
    }
    let mut short = [0.0; 2];
    for (h, side) in hands.iter_mut().zip([1.0f32, -1.0]) {
        let sh = shoulders[(side < 0.0) as usize];
        let (la, lb) = (ELBOW, 0.255);
        // Si no llega, la mano se queda donde alcanza el brazo: nunca se separa de él
        let (wrist, _) = wrist_of(h);
        let d = wrist - sh;
        let miss = (d.len() - (la + lb - 0.012)).max(0.0);
        short[(side < 0.0) as usize] = miss;
        h.at += d.norm() * -miss;
        let (wrist, out) = wrist_of(h);
        let d = wrist - sh;
        let len = d.len().max(0.12);
        let dn = d.norm();
        let a = (la * la - lb * lb + len * len) / (2.0 * len);
        let bow = (la * la - a * a).max(0.0).sqrt();
        // El codo, abajo y hacia fuera, y donde menos tuerza la muñeca
        let want = -au * 0.75 + r * (side * (0.55 + 0.35 * lie)) + (wrist + out * lb - sh - dn * a).norm() * 0.5;
        // Firmes, los codos van atrás y pegados al cuerpo
        let want = if look.gun == NO_GUN && !dead { r * (side * 0.25) - tf } else { want };
        let want = if side > 0.0 { want.lerp(r - au * 0.30, look.salute.min(0.7) / 0.7) } else { want };
        let bend = (want - dn * want.dot(dn)).norm();
        let elbow = sh + dn * a + bend * bow;
        let skin = g.v.len();
        soldier_hand(g, h, elbow);
        if zombie {
            g.v[skin..].iter_mut().for_each(|v| v.c[1] = 1.0);
        }
        let cuff = wrist + (elbow - wrist).norm() * 0.012;
        let up_arm = swing([tr * side, tu, tf], elbow - sh);
        let fore = swing(up_arm, cuff - elbow);
        limb(g, nat, ARM, sh, up_arm, fore, ELBOW, ((cuff - elbow).len() / 0.25).clamp(0.9, 1.1), 1.0, side < 0.0);
        if side > 0.0 && nat == na::US {
            place(g, nat, EXTRA, sh, up_arm, 1.0);
        }
    }
    if look.size != 1.0 {
        for v in &mut g.v[start..] {
            v.p = pos + (v.p - pos) * look.size;
        }
    }
    g.set(m::PLAIN);
    short
}

/// Empuñaduras y boca de un arma ya colocada.
pub struct Held {
    pub tip: V3,
    /// Ventana por donde salen los casquillos
    pub port: V3,
    /// Las manos del jugador en primera persona: derecha e izquierda
    pub hands: [Grip; 2],
}


/// Las manos vacías de un zombi: no hay arma que dibujar.
pub(crate) fn bare_hands(base: V3, ax: [V3; 3]) -> Held {
    let [r, u, f] = ax;
    let (a, b) = (base - u * 0.075 - f * 0.045, base - r * 0.012 - u * 0.085 - f * 0.040);
    let hands = [Grip { shape: Shape::Fist, at: a, ax: [r, u, f] }, Grip { shape: Shape::Fist, at: b, ax: [-r, u, f] }];
    Held { tip: base, port: base, hands }
}

#[derive(Default)]
pub struct ViewParams {
    /// Índice en sim::GUNS
    pub gun: u8,
    /// Nación (color de las mangas)
    pub nation: u8,
    /// Avance del culatazo (0..1; 0 = sin culatazo)
    pub melee: f32,
    pub ads: f32,
    pub bob: f32,
    pub moving: f32,
    pub recoil: f32,
    pub lowered: f32,
    pub sprint: bool,
    /// Cerrojo, cargador y demás piezas que se mueven
    pub motion: Motion,
}

/// Cuánto se empina el arma para enseñar el cargador: los fusiles y el BAR, casi de pie.
fn show_up(idx: u8) -> f32 {
    (swaps_mag(idx) && matches!(gun(idx).kind, K::Semi | K::Support)) as u8 as f32
}

/// Cómo se ladea el arma al recargar: giro a la izquierda, cabeceo y vuelco. Con `cock`
/// pasa de enseñar el cargador a enseñar el cerrojo, esté a un lado o al otro.
fn reload_pose(idx: u8, cock: f32) -> [f32; 3] {
    let bolt = if gun(idx).kind == K::Pistol { [0.34, 0.40, 0.10] } else if bolt_on_left(idx) { [0.34, 0.30, 0.50] } else { [0.10, 0.24, -0.34] };
    let (mag, bolt) = match gun(idx).name {
        // Primero boca arriba, a soltar las vainas; luego abajo, a llenarlo
        "Webley" => return [0, 1, 2].map(|k| lerp([0.30, 0.95, 0.30][k], [0.42, 0.10, 0.30][k], cock)),
        // La portilla está a la derecha
        "Nagant M1895" => return [0.55, 0.45, -0.30],
        // El tubo se cruza por delante para ver entrar el cohete por detrás; el PIAT, por la boca
        "PIAT" => return [0.50, -0.10, 0.10],
        _ if gun(idx).kind == K::Rocket => return [1.25, 0.12, 0.0],
        // Las del cargador a un lado o encima
        _ => ([0.30, 0.34, 0.24], bolt),
    };
    let mag = match gun(idx).kind {
        // Al abrir y cerrar se vuelca hacia la mano del cerrojo; al llenarlo enseña la ventana
        K::Rifle | K::Sniper => return [0, 1, 2].map(|k| lerp([0.34, 0.30, 0.30][k], [0.20, 0.26, -0.16][k], cock)),
        K::Pistol => [0.42, 0.62, 0.42],
        K::Shotgun => [0.55, 0.42, 0.85],
        _ if show_up(idx) > 0.0 => [0.24, 0.78, 0.55],
        _ if swaps_mag(idx) => [0.52, 0.42, 0.78],
        _ => mag,
    };
    [0, 1, 2].map(|k| lerp(mag[k], bolt[k], cock))
}

/// Arma y manos en primera persona. Devuelve el arma ya colocada.
pub fn viewmodel(g: &mut Geo, eye: V3, fwd: V3, right: V3, up: V3, v: &ViewParams) -> Held {
    let ads = v.ads;
    let kind = gun(v.gun).kind;
    let (hip, aim) = match kind {
        K::Mounted => (v3(0.0, -0.10, 0.40), v3(0.0, 0.0, 0.34)),
        K::Pistol | K::Melee => (v3(0.105, -0.105, 0.39), v3(0.0, 0.0, 0.40)),
        // Al apuntar, el alza queda pegada al ojo (la mira telescópica, a su distancia)
        K::Sniper => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.25)),
        // El alza va sobre el cañón: el cajón no puede quedar detrás del ojo
        K::Shotgun => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.30 - rear_sight(v.gun))),
        K::Rocket => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.17)),
        _ => (v3(0.122, -0.112, 0.27), v3(0.0, 0.0, 0.15 - rear_sight(v.gun))),
    };
    let mut off = hip.lerp(aim, ads);
    let mk = (v.melee * PI).sin();
    off = off.lerp(v3(-0.12, -0.16, 0.56), mk);
    let loose = 1.0 - ads * 0.88;
    off.x += v.bob.sin() * 0.012 * v.moving * loose;
    off.y -= v.bob.cos().abs() * 0.011 * v.moving * loose;
    off.z -= v.recoil * 0.055;
    off.y += v.recoil * 0.006 * loose - v.lowered * 0.28;
    // Desde la cadera, el cañón apunta hacia el centro de la pantalla
    let (mut yaw, mut pitch) = (-0.115 * (1.0 - ads), 0.045 * (1.0 - ads) + v.recoil * 0.05);
    if kind == K::Mounted {
        (yaw, pitch) = (0.0, v.recoil * 0.015);
    }
    if v.sprint {
        off = off + v3(-0.02, -0.075, -0.03);
        yaw -= 0.75;
        pitch -= 0.25;
    }
    // Al recargar, el arma sube y se ladea; con el cerrojo, solo un poco
    let mo = &v.motion;
    let work = if kind == K::Pistol { v3(0.03, -0.02, 0.39) } else if gun(v.gun).name == "PIAT" { v3(0.02, -0.11, 0.46) } else if matches!(kind, K::Rifle | K::Sniper) { v3(0.055, -0.050, 0.30) } else if kind == K::Rocket { v3(0.0, -0.20, 1.05) } else { v3(0.075, -0.030, 0.38) + v3(0.0, -0.10, 0.02) * (show_up(v.gun) * (1.0 - mo.cock)) };
    off = off.lerp(work, mo.tilt);
    off.y += mo.jolt * 0.010 - mo.away * 0.75;
    let show = reload_pose(v.gun, mo.cock);
    yaw -= mo.tilt * show[0];
    pitch += mo.jolt * (0.025 + 0.030 * mo.tilt) + mo.tilt * show[1] + mo.turn * 0.02 * (1.0 - mo.tilt);
    // Culatazo: el cañón se va a la izquierda y la culata cruza por delante
    yaw -= mk * 1.75;
    pitch -= mk * 0.45;
    let f = (fwd * (yaw.cos() * pitch.cos()) + right * (yaw.sin() * pitch.cos()) + up * pitch.sin()).norm();
    let r0 = f.cross(up).norm();
    let u0 = r0.cross(f).norm();
    let roll = -0.10 * (1.0 - ads) * (kind != K::Mounted) as i32 as f32 - mo.tilt * show[2] - mo.turn * 0.10 * (1.0 - mo.tilt);
    let (r, u) = ((r0 * roll.cos() + u0 * roll.sin()).norm(), (u0 * roll.cos() - r0 * roll.sin()).norm());
    let base = eye + right * off.x + up * off.y + fwd * off.z;
    let held = gun_model(g, v.gun, base, [r, u, f], mo, true);
    let nat = v.nation;
    let two = kind == K::Mounted;
    // La pistola, con una mano; el brazo baja más para no tapar la vista
    let pistol = matches!(kind, K::Pistol | K::Melee);
    let low = if pistol { 0.10 } else { 0.0 };
    let to_r = eye + right * 0.27 - up * (0.42 + low) - fwd * (0.12 - low);
    // Al meter balas en un fusil el codo se abre, para que la manga libre el pomo del cerrojo
    let clear = if matches!(kind, K::Rifle | K::Sniper) { mo.tilt * (1.0 - mo.cock) } else { 0.0 };
    let to_r = to_r + (right * 0.30 + up * 0.20) * clear;
    // Si la mano izquierda sube a un cargador de arriba, el codo se abre y no tapa el arma
    let open = ((held.hands[1].at - eye).dot(up) + 0.16).clamp(0.0, 0.12) * 4.0;
    let to_l = eye - right * (0.36 + open) - up * (0.42 + low) + fwd * (0.05 + low);
    // Con el alza en el ojo, la derecha queda detrás de la vista; la izquierda sigue sosteniendo
    if ads < 0.5 || pistol || two {
        draw_hand(g, nat, &held.hands[0], to_r);
    }
    if !pistol || !mo.left.resting() {
        draw_hand(g, nat, &held.hands[1], to_l);
    }
    held
}

/// Cohete en vuelo: cuerpo, ojiva y aletas.
pub fn rocket(g: &mut Geo, p: V3, dir: V3) {
    let r = dir.cross(V3::UP).norm();
    let u = r.cross(dir).norm();
    g.set(m::METAL);
    g.cylinder(p - dir * 0.24, p + dir * 0.06, 0.018, 0.026, 10, [0.44, 0.43, 0.26, 1.0], true);
    g.cylinder(p + dir * 0.06, p + dir * 0.22, 0.034, 0.008, 12, [0.36, 0.36, 0.22, 1.0], true);
    for a in [r, u] {
        g.obox(p - dir * 0.22, [a, a.cross(dir).norm(), dir], [0.055, 0.003, 0.035], [0.30, 0.30, 0.20, 1.0]);
    }
    g.set(m::PLAIN);
}

/// Arma caída en el suelo, tumbada de lado.
pub fn dropped_gun(g: &mut Geo, pos: V3, yaw: f32, idx: u8) {
    let f = V3::from_yaw(yaw + 0.6);
    let r = V3::right_of_yaw(yaw + 0.6);
    gun_model(g, idx, pos + V3::UP * 0.03 + r * 0.06, [V3::UP, -r, f], &Motion::default(), false);
}

/// Dónde va el arma sobre el trípode de `pos`, y sus ejes.
fn on_tripod(pos: V3, yaw: f32, pitch: f32) -> (V3, [V3; 3]) {
    let r = V3::right_of_yaw(yaw);
    let f = (V3::from_yaw(yaw) * pitch.cos() + V3::UP * pitch.sin()).norm();
    let u = r.cross(f).norm();
    let u = if u.y < 0.0 { -u } else { u };
    (pos + u * 0.23 - f * 0.05, [r, u, f])
}

/// Ametralladora pesada sobre su trípode; `legs`, a qué altura queda de donde se apoya.
pub fn turret(g: &mut Geo, pos: V3, yaw: f32, pitch: f32, idx: u8, legs: f32, belt: f32) {
    let f0 = V3::from_yaw(yaw);
    let (base, ax) = on_tripod(pos, yaw, pitch);
    let [r, u, f] = ax;
    g.set(m::GUN);
    let open = 1.0 + (legs - 0.14).max(0.0) * 0.3;
    for (dx, dz) in [(-0.35f32, -0.35f32), (0.35, -0.35), (0.0, 0.4)] {
        g.cylinder(pos + V3::UP * 0.05, pos + (r * dx + f0 * dz) * open - V3::UP * legs, 0.022, 0.018, 8, STEEL, false);
    }
    g.cylinder(pos - V3::UP * 0.02, pos + V3::UP * 0.12, 0.05, 0.04, 12, STEEL, true);
    gun_model(g, idx, base, ax, &Motion { belt, ..Default::default() }, g.lod == 0);
    if legs > 0.3 {
        // Sin parapeto debajo, la caja de munición cuelga de un brazo
        g.cylinder(pos + V3::UP * 0.03, pos - r * 0.185 + f * 0.04 - u * 0.11, 0.014, 0.014, 8, STEEL, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quien maneja una ametralladora fija no lleva otra igual en las manos, y llega a las asas.
    #[test]
    fn la_ametralladora_fija_no_sale_doble() {
        let w = crate::world::World::load_map(0);
        let t = w.turrets[0];
        for idx in [30u8, 31, 32, 33] {
            let mut look = SoldierLook { nation: na::US, gun: idx, crouch: 0.0, pitch: 0.0, has_flag: None, aim: 1.0, bare: false, variant: 1, shout: false, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: Some(t.pos), size: 1.0, fine: false };
            let draw = |look: &SoldierLook| {
                let mut g = Geo::new();
                let miss = soldier(&mut g, w.gunner_spot(&t, t.yaw), t.yaw, None, 0.0, 0.0, look);
                (g.v.iter().filter(|v| v.m != m::SOLDIER).count(), miss)
            };
            let (fixed, miss) = draw(&look);
            look.mounted = None;
            let mut only = Geo::new();
            gun_model(&mut only, idx, V3::ZERO, [V3::X, V3::UP, V3::Z], &Motion::default(), false);
            assert_eq!(draw(&look).0 - fixed, only.v.len(), "{idx}: el arma sale en las manos");
            assert!(miss.iter().all(|m| *m < 0.08), "{idx}: no llega a las asas {miss:?}");
        }
    }

    /// De lejos se dibuja con menos puntos, pero la silueta no puede cambiar.
    #[test]
    fn de_lejos_ocupa_lo_mismo_con_menos() {
        for (k, cell) in LODS.iter().enumerate().skip(1) {
            let count = |l: usize| super::lods()[l].iter().flatten().map(|p| p.i.len()).sum::<usize>();
            assert!(count(k) < count(k - 1));
            for (a, b) in super::lods()[0].iter().flatten().zip(super::lods()[k].iter().flatten()).filter(|(_, b)| !b.i.is_empty()) {
                let top = |p: &Piece| p.v.iter().map(|v| v.0.y).fold(f32::MIN, f32::max);
                assert!((top(a) - top(b)).abs() <= *cell && b.i.iter().all(|&i| (i as usize) < b.v.len()));
            }
        }
    }

    #[test]
    fn todas_las_armas_y_naciones() {
        assert!(pieces().iter().all(|p| p.len() > SHOUT));
        assert!(pieces()[na::US as usize].len() > EXTRA && pieces()[na::RU as usize].len() > PILOTKA);
        // Las tres caras son piezas distintas y ninguna es un gorro ni un abrigo
        for nat in [na::US, na::UK, na::RU, na::DE] {
            let faces: std::collections::HashSet<_> = (0..9).flat_map(|v| [head(nat, v, false), head(nat, v, true)]).collect();
            assert_eq!(faces.len(), 6);
            assert!(faces.iter().all(|&k| k == HEAD || k == SHOUT || k >= pieces()[nat as usize].len() - 4));
            assert!(coat(nat).is_none_or(|c| !faces.contains(&c)));
        }
        let mut g = Geo::new();
        for idx in 0..crate::sim::GUNS.len() as u8 {
            for nation in [na::US, na::UK, na::RU, na::DE, na::ZOMBIE] {
                g.clear();
                let look = SoldierLook { nation, gun: idx, crouch: 0.5, pitch: 0.3, has_flag: None, aim: 0.5, bare: false, variant: idx, shout: idx % 2 == 0, melee: idx as f32 / 50.0, flinch: 0.5, reload: Some(nation as f32 * 0.24), spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: false };
                soldier(&mut g, V3::ZERO, 0.4, None, 1.0, 1.0, &look);
                for v in &g.v {
                    assert!(v.p.len().is_finite() && v.p.len() < 3.0, "arma {idx}: vértice en {:?}", v.p);
                    assert!((v.n.len() - 1.0).abs() < 0.15, "arma {idx}: normal {:?}", v.n);
                }
            }
        }
    }

    /// De pie, quieto, recargando o apuntando, las manos llegan a donde agarran.
    #[test]
    fn las_manos_llegan_a_todas_las_armas() {
        let mut bad = Vec::new();
        for (idx, d) in crate::sim::GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee)) {
            let mut worst = [0.0f32; 2];
            for t in 0..=42 {
                let (reload, aim) = if t <= 40 { (Some(t as f32 / 40.0), 0.0) } else { (None, (t - 41) as f32) };
                let look = SoldierLook { nation: d.nation, gun: idx as u8, crouch: 0.0, pitch: 0.0, has_flag: None, aim, bare: false, variant: 0, shout: false, melee: 0.0, flinch: 0.0, reload, spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: false };
                let mut g = Geo::new();
                g.lod = 3;
                let miss = soldier(&mut g, V3::ZERO, 0.0, None, 0.0, 0.0, &look);
                worst = [0, 1].map(|k| worst[k].max(miss[k]));
            }
            if worst.iter().any(|w| *w > 0.03) {
                bad.push(format!("{}: {worst:.3?}", d.name));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn al_apuntar_se_ve_la_mano_izquierda() {
        for (idx, d) in crate::sim::GUNS.iter().enumerate().filter(|(_, d)| !matches!(d.kind, K::Mounted | K::Melee | K::Pistol)) {
            let (mut all, mut alone) = (Geo::new(), Geo::new());
            let v = ViewParams { gun: idx as u8, ads: 1.0, ..Default::default() };
            let ax = [V3::Z.cross(V3::UP).norm(), V3::UP, V3::Z];
            viewmodel(&mut all, V3::ZERO, V3::Z, ax[0], V3::UP, &v);
            gun_model(&mut alone, idx as u8, V3::ZERO, ax, &Motion::default(), true);
            assert!(all.v.len() > alone.v.len(), "{}: sin mano al apuntar", d.name);
        }
    }

    #[test]
    fn veinte_soldados_se_montan_a_tiempo() {
        let mut g = Geo::new();
        let t = std::time::Instant::now();
        for _ in 0..50 {
            g.clear();
            for k in 0..20u8 {
                let look = SoldierLook { nation: k % 4, gun: k % 8, crouch: 0.0, pitch: 0.0, has_flag: None, aim: 0.0, bare: false, variant: k, shout: false, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: false };
                soldier(&mut g, V3::ZERO, 0.4, None, 1.0, 1.0, &look);
            }
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0 / 50.0;
        println!("20 soldados: {ms:.2} ms, {} triángulos", g.i.len() / 3);
        // Sin optimizar va mucho más lento; el límite es para la versión que se publica
        assert!(cfg!(debug_assertions) || ms < 25.0, "montar los soldados tarda {ms} ms");
    }
}
