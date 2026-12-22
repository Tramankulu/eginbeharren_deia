//! Soldados y armas: coloca las piezas esculpidas (`tools/figuras.py`) y
//! modela cada arma una sola vez, para primera persona, soldados y suelo.

use crate::geo::*;
use crate::math::*;
use crate::sim::{gun, nation as na, GunKind as K};
use std::f32::consts::PI;
use std::sync::OnceLock;

struct Piece {
    /// Posición, normal y sitio en la textura (`soldados.jpg`)
    v: Vec<(V3, V3, [f32; 2])>,
    i: Vec<u16>,
}

/// Piezas de cada ejército, en el orden de `sim::nation`.
fn pieces() -> &'static [Vec<Piece>] {
    static P: OnceLock<Vec<Vec<Piece>>> = OnceLock::new();
    P.get_or_init(|| {
        let d: &[u8] = include_bytes!("../assets/figuras/soldado.bin");
        let u16_at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
        let mut o = 0;
        (0..4)
            .map(|_| {
                let count = u16_at(o);
                o += 2;
                (0..count)
                    .map(|_| {
                        let nv = u16_at(o) as usize;
                        let ni = u32::from_le_bytes([d[o + 2], d[o + 3], d[o + 4], d[o + 5]]) as usize;
                        let p = o + 6;
                        let n = p + nv * 6;
                        let uv = n + nv * 3;
                        let idx = uv + nv * 4;
                        o = idx + ni * 2;
                        let pos = |k: usize| u16_at(p + k * 2) as i16 as f32 / 20000.0;
                        let nor = |k: usize| d[n + k] as i8 as f32 / 127.0;
                        let tex = |k: usize| u16_at(uv + k * 2) as f32 / 65535.0;
                        Piece {
                            v: (0..nv).map(|k| (v3(pos(k * 3), pos(k * 3 + 1), pos(k * 3 + 2)), v3(nor(k * 3), nor(k * 3 + 1), nor(k * 3 + 2)), [tex(k * 2), tex(k * 2 + 1)])).collect(),
                            i: (0..ni).map(|k| u16_at(idx + k * 2)).collect(),
                        }
                    })
                    .collect()
            })
            .collect()
    })
}

// Orden de las piezas en el archivo
const TORSO: usize = 0;
const PACK: usize = 1;
const HEAD: usize = 2;
const HELMET: usize = 3;
const LEG: usize = 4;
const BOOT: usize = 5;
const ARM: usize = 6;
const HAND: usize = 7;
/// Cabeza gritando
const SHOUT: usize = 8;
/// Mano izquierda que sostiene el arma desde abajo
const PALM: usize = 9;
/// Gorro de piel (URSS) o parches del brazo (EE. UU.)
const EXTRA: usize = 10;
/// Gorra pilotka (URSS)
const PILOTKA: usize = 11;

/// Torso con abrigo largo, en los ejércitos que lo llevan.
fn coat(nat: u8) -> Option<usize> {
    match nat {
        na::RU => Some(12),
        na::DE | na::ZOMBIE => Some(10),
        _ => None,
    }
}

/// Largo del muslo y del brazo: donde dobla la rodilla o el codo
const KNEE: f32 = 0.44;
const ELBOW: f32 = 0.29;

/// Añade una pieza; `f` lleva cada punto y su normal a su sitio.
fn put(g: &mut Geo, nat: u8, piece: usize, left: bool, f: impl Fn(V3, V3) -> (V3, V3)) {
    let zombie = nat == na::ZOMBIE;
    let Some(p) = pieces()[if zombie { na::DE } else { nat.min(3) } as usize].get(piece) else { return };
    let base = g.v.len() as u32;
    // Donde cambia el número hay contorno de tinta; la manga nace del hombro sin él
    const ID: [f32; 13] = [0.15, 0.45, 0.70, 0.95, 0.60, 0.85, 0.38, 0.68, 0.70, 0.68, 0.95, 0.95, 0.15];
    let id = if coat(nat) == Some(piece) { ID[TORSO] } else { ID[piece] } + if left { 0.13 } else { 0.0 };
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

/// Mano cerrada en torno a `grip` (dirección `axis`), con la muñeca hacia
/// `wrist`. Devuelve dónde queda la muñeca.
fn hand(g: &mut Geo, nat: u8, grip: V3, axis: V3, wrist: V3, left: bool) -> V3 {
    let z = axis.norm();
    let y = (wrist - z * wrist.dot(z)).norm();
    // La pieza es una mano izquierda; la derecha es su espejo
    let x = y.cross(z).norm() * if left { 1.0 } else { -1.0 };
    let o = grip + x * 0.013 + y * 0.075;
    place(g, nat, HAND, o, [x, y, z], 1.0);
    o + y * 0.03
}

/// Mano que apoya el arma: la palma mira hacia arriba, bajo el guardamanos
/// `grip`. Devuelve la muñeca.
fn palm(g: &mut Geo, nat: u8, grip: V3, ax: [V3; 3]) -> V3 {
    place(g, nat, PALM, grip, ax, 1.0);
    grip - ax[0] * 0.034 - ax[1] * 0.066 - ax[2] * 0.102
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
    /// Avance del culatazo (0..1; 0 = sin culatazo)
    pub melee: f32,
    /// Grita (al disparar)
    pub shout: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn soldier(g: &mut Geo, pos: V3, yaw: f32, death_t: Option<f32>, walk: f32, moving: f32, look: &SoldierLook) {
    let fwd0 = V3::from_yaw(yaw);
    let r = V3::right_of_yaw(yaw);
    let dead = death_t.is_some();
    let nat = look.nation;
    let zombie = nat == na::ZOMBIE;
    // Al caer, el cuerpo gira hacia atrás en torno a los pies
    let k = death_t.map_or(0.0, |t| (t * 2.2).min(1.0));
    let k = k * k * (3.0 - 2.0 * k);
    let (theta, lift) = (k * PI * 0.5, k * 0.2);
    let u = V3::UP * theta.cos() - fwd0 * theta.sin();
    let f = fwd0 * theta.cos() + V3::UP * theta.sin();
    let crouch = if dead { 0.0 } else { look.crouch };
    let mv = if dead { 0.0 } else { moving.min(1.0) };
    let origin = pos + V3::UP * lift;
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
        let hip = hips + r * (sx * 0.095);
        let out = r * (sx * 0.05);
        let td = (dir(thigh) + out).norm();
        let knee = hip + td * KNEE;
        let sd = (dir(thigh - bend) + out * 0.3).norm();
        let ankle = knee + sd * 0.40;
        // El bolsillo y los cordones, hacia fuera
        let a = swing([r * sx, u, f], td);
        legs[(sx > 0.0) as usize] = (hip, [a[0] * sx, a[1], a[2]]);
        limb(g, nat, LEG, hip, a, swing(a, sd), KNEE, 1.0, 1.0, sx < 0.0);
        let toe = if dead { 0.5 } else { lerp((-(thigh - bend) * 0.75).clamp(-0.6, 0.3), if sx < 0.0 { 0.0 } else { -1.1 }, crouch) };
        let bf = (f * toe.cos() + u * toe.sin() + r * (sx * 0.12)).norm();
        let bu = (u - bf * u.dot(bf)).norm();
        place(g, nat, BOOT, ankle, [bu.cross(bf).norm(), bu, bf], 1.0);
    }

    // Tronco inclinado hacia delante al correr y al agacharse
    let lean = if dead { 0.0 } else { 0.10 + 0.20 * mv + 0.22 * crouch + if zombie { 0.18 } else { 0.0 } };
    let tu = (u * lean.cos() + f * lean.sin()).norm();
    let tf = (f * lean.cos() - u * lean.sin()).norm();
    let twist: f32 = if dead || zombie { 0.0 } else { 0.35 };
    let (tr, tf) = ((r * twist.cos() - tf * twist.sin()).norm(), (tf * twist.cos() + r * twist.sin()).norm());
    let tax = [tr, tu, tf];
    let on = |x: f32, y: f32, z: f32| hips + tr * x + tu * y + tf * z;
    match coat(nat).filter(|_| look.variant % 3 == 2) {
        // Los faldones del abrigo siguen a los muslos, cada lado al suyo
        Some(piece) => {
            let turn = |a: &[V3; 3], q: V3| a[0] * q.x + a[1] * q.y + a[2] * q.z;
            let ease = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
            put(g, nat, piece, false, |q, n| {
                let side = ease(q.x / 0.22 + 0.5);
                let low = ease(-q.y / 0.20);
                let by = |k: usize| {
                    let (hip, a) = &legs[k];
                    (*hip + turn(a, q - v3(if k == 1 { 0.095 } else { -0.095 }, 0.0, 0.0)), turn(a, n))
                };
                let ((pl, nl), (pr, nr)) = (by(0), by(1));
                let (p0, n0) = (hips + turn(&tax, q), turn(&tax, n));
                (p0.lerp(pl.lerp(pr, side), low), n0.lerp(nl.lerp(nr, side), low).norm())
            });
        }
        None => place(g, nat, TORSO, hips, tax, 1.0),
    }
    if !zombie {
        place(g, nat, PACK, hips, tax, 1.0);
    }
    // Cabeza: mira al frente aunque el tronco se incline
    let pitch = if dead { 0.0 } else { look.pitch.clamp(-1.0, 1.0) };
    let hf = (f * (pitch * 0.7).cos() + u * (pitch * 0.7).sin() + if zombie { r * 0.25 } else { V3::ZERO }).norm();
    let hr = hf.cross(u).norm();
    let hax = [hr, hr.cross(hf).norm(), hf];
    let neck = on(0.0, 0.55, 0.01);
    place(g, nat, if look.shout || zombie { SHOUT } else { HEAD }, neck, hax, 1.0);
    // Solo algunos zombis conservan el casco; los soviéticos llevan casco, gorro o gorra
    if !zombie || look.variant % 2 == 0 {
        let hat = if nat == na::RU { [HELMET, EXTRA, PILOTKA][look.variant as usize % 3] } else { HELMET };
        place(g, nat, hat, neck, hax, 1.02);
    }
    if let Some(fc) = look.has_flag {
        g.set(m::PLAIN);
        g.cylinder(on(-0.1, 0.0, -0.32), on(-0.1, 1.6, -0.32), 0.02, 0.02, 6, [0.45, 0.33, 0.22, 1.0], false);
        g.obox(on(-0.1, 1.3, -0.6), [r, u, f], [0.015, 0.22, 0.26], fc);
    }

    // Arma en la línea de tiro y brazos hacia sus empuñaduras
    let pf = (f * pitch.cos() + u * pitch.sin()).norm();
    let pu = (u * pitch.cos() - f * pitch.sin()).norm();
    let armed = !zombie && death_t.map_or(true, |t| t < 0.25);
    let (sh_r, sh_l) = (on(0.185, 0.44, 0.0), on(-0.185, 0.44, 0.0));
    let (hand_r, hand_l);
    if armed {
        let kind = gun(look.gun).kind;
        let up_base = neck + u * 0.03 + if kind == K::Pistol { r * 0.05 + pf * 0.42 } else { r * 0.09 + pf * 0.32 - pu * 0.01 };
        // Sin apuntar, el arma cruza el pecho con la boca baja
        let k = if kind == K::Rocket { 1.0 } else { look.aim.clamp(0.0, 1.0) };
        let k = k * k * (3.0 - 2.0 * k);
        let (low, low_f) = if kind == K::Pistol { (on(0.10, 0.20, 0.36), f * 0.85 - u * 0.5 - r * 0.15) } else { (on(0.07, 0.24, 0.27), f * 0.72 - u * 0.36 - r * 0.62) };
        let base = low.lerp(up_base, k);
        // Culatazo: el arma gira y la culata sale por delante
        let mk = (look.melee * PI).sin();
        let base = base.lerp(on(0.10, 0.50, 0.30), mk);
        let pf = low_f.norm().lerp(pf, k).norm().lerp((u * 0.75 - r * 0.75 - f * 0.55).norm(), mk).norm();
        let gr = pf.cross(u).norm();
        let gax = [gr, gr.cross(pf).norm(), pf];
        let mut held = gun_model(g, look.gun, base, gax);
        // La mano izquierda, hasta donde llegue el brazo
        while (held.left - sh_l).len() > 0.47 && held.left_axis.dot(pf) > 0.9 && (held.left - held.right).dot(pf) > 0.12 {
            held.left += -pf * 0.02;
        }
        hand_r = hand(g, nat, held.right, held.right_axis, sh_r - u * 0.27 + tr * 0.14 - held.right, false);
        hand_l = if held.cradle { palm(g, nat, held.left, gax) } else { hand(g, nat, held.left, held.left_axis, sh_l - u * 0.27 - tr * 0.14 - held.left, true) };
    } else {
        let sw = (walk * 0.5).sin() * 0.07;
        let (a, b) = if zombie && !dead { (at(0.17, 1.40 + sw, 0.52), at(-0.21, 1.34 - sw, 0.46)) } else { (on(0.42, 0.1, 0.12), on(-0.45, 0.28, 0.05)) };
        hand_r = hand(g, nat, a, r, sh_r - a, false);
        hand_l = hand(g, nat, b, r, sh_l - b, true);
    }
    for (sh, wrist, side) in [(sh_r, hand_r, 1.0f32), (sh_l, hand_l, -1.0)] {
        let (la, lb) = (ELBOW, 0.25);
        let d = wrist - sh;
        let len = d.len().clamp(0.08, la + lb - 0.01);
        let dn = d.norm();
        let a = (la * la - lb * lb + len * len) / (2.0 * len);
        let h = (la * la - a * a).max(0.0).sqrt();
        let want = -u + r * (side * 0.55);
        let bend = (want - dn * want.dot(dn)).norm();
        let elbow = sh + dn * a + bend * h;
        let up_arm = swing([tr * side, tu, tf], elbow - sh);
        let fore = swing(up_arm, wrist - elbow);
        limb(g, nat, ARM, sh, up_arm, fore, ELBOW, ((wrist - elbow).len() / lb).clamp(0.9, 1.3), 1.0, side < 0.0);
        if side > 0.0 && nat == na::US {
            place(g, nat, EXTRA, sh, up_arm, 1.0);
        }
    }
    g.set(m::PLAIN);
}

/// Empuñaduras y boca de un arma ya colocada.
pub struct Held {
    pub tip: V3,
    pub right: V3,
    pub right_axis: V3,
    pub left: V3,
    pub left_axis: V3,
    /// La izquierda sostiene desde abajo (si no, empuña `left_axis`)
    pub cradle: bool,
}

const WOODS: Col = [0.80, 0.62, 0.43, 1.0];
const DARK_WOOD: Col = [0.54, 0.42, 0.31, 1.0];
const STEEL: Col = [0.34, 0.35, 0.36, 1.0];
const BLUED: Col = [0.23, 0.24, 0.26, 1.0];
const LEATHER: Col = [0.47, 0.32, 0.20, 1.0];
const BRASS: Col = [0.70, 0.54, 0.26, 1.0];

/// A qué distancia del origen del arma está el alza (hacia la boca).
fn rear_sight(idx: u8) -> f32 {
    let def = gun(idx);
    match def.name {
        "M1 Garand" => -0.028,
        "Thompson" => -0.055,
        "Sten" | "Sten Mk V" | "M3 Grease Gun" | "PPS-43" => -0.10,
        "BAR" | "Bren" => -0.07,
        "DP-28" => -0.05,
        "PPSh-41" | "StG 44" | "FG 42" => 0.03,
        "MP40" => 0.05,
        _ if def.kind == K::Shotgun => 0.05,
        _ => 0.10,
    }
}

/// Dibuja un arma. El origen está bajo el alza y la línea de mira es y = 0;
/// `ax` = derecha, arriba y adelante.
pub fn gun_model(g: &mut Geo, idx: u8, base: V3, ax: [V3; 3]) -> Held {
    let def = gun(idx);
    let name = def.name;
    let [r, u, f] = ax;
    let at = |x: f32, y: f32, z: f32| base + r * x + u * y + f * z;
    // Piezas de perfil (adelante, arriba) y tubos
    let part = |g: &mut Geo, mat: f32, x: f32, prof: &[(f32, f32)], hw: f32, bevel: f32, col: Col| {
        let start = g.v.len();
        g.set(mat).extrude(base + r * x, ax, prof, hw, bevel, col);
        if mat == m::GUNWOOD {
            // La veta va con el arma, no con el mundo
            for v in &mut g.v[start..] {
                let q = v.p - base;
                v.ao = q.dot(f) * 0.9 + 2.0;
                v.sun = q.dot(u) * 1.6 + q.dot(r) * 1.1 + 2.0;
            }
        }
    };
    let tube = |g: &mut Geo, y: f32, z0: f32, z1: f32, rad: f32, col: Col| {
        g.set(m::GUN).cylinder(at(0.0, y, z0), at(0.0, y, z1), rad, rad, 12, col, true);
    };
    let rect = |z0: f32, z1: f32, y0: f32, y1: f32| [(z0, y0), (z1, y0), (z1, y1), (z0, y1)];
    // Guardamonte y gatillo
    let guard = |g: &mut Geo, z: f32, y: f32| {
        for (a, b) in [((0.045, 0.0), (0.035, -0.032)), ((0.035, -0.032), (-0.025, -0.034)), ((-0.025, -0.034), (-0.045, 0.0))] {
            let (p, q) = (at(0.0, y + a.1, z + a.0), at(0.0, y + b.1, z + b.0));
            let d = (q - p).norm();
            g.set(m::GUN).obox((p + q) * 0.5, [r, d.cross(r).norm(), d], [0.0065, 0.002, (q - p).len() * 0.5], BLUED);
        }
        g.obox(at(0.0, y - 0.014, z + 0.002), ax, [0.003, 0.013, 0.004], STEEL);
    };
    // Punto de mira con orejetas y alza de anillo o de muesca
    let front = |g: &mut Geo, y: f32, z: f32, ears: bool| {
        g.set(m::GUN).obox(at(0.0, (y - 0.002) * 0.5, z), ax, [0.0018, (0.002 - y) * 0.5, 0.005], BLUED);
        if ears {
            for s in [-1.0f32, 1.0] {
                g.obox(at(s * 0.009, (y + 0.006) * 0.5, z), ax, [0.0018, (0.008 - y) * 0.5, 0.006], BLUED);
            }
        }
        g.obox(at(0.0, y, z), ax, [0.011, 0.004, 0.012], STEEL);
    };
    let ring = |g: &mut Geo, z: f32| {
        g.set(m::GUN);
        g.next_id();
        g.auto = false;
        for k in 0..12 {
            let a = (k as f32 + 0.5) / 12.0 * 2.0 * PI;
            let d = r * a.cos() + u * a.sin();
            g.obox(at(0.0, 0.0, z) + d * 0.0072, [d, f.cross(d).norm(), f], [0.0022, 0.0022, 0.003], STEEL);
        }
        g.auto = true;
    };
    let notch = |g: &mut Geo, y: f32, z: f32| {
        g.set(m::GUN);
        for s in [-1.0f32, 1.0] {
            g.obox(at(s * 0.0065, (y - 0.001) * 0.5, z), ax, [0.0042, (0.0 - y) * 0.5, 0.003], BLUED);
        }
        g.obox(at(0.0, y, z - 0.02), ax, [0.010, 0.004, 0.028], STEEL);
    };
    let bipod = |g: &mut Geo, z: f32| {
        g.set(m::GUN).cylinder(at(0.0, -0.052, z - 0.014), at(0.0, -0.052, z + 0.014), 0.012, 0.012, 8, STEEL, true);
        for s in [-1.0f32, 1.0] {
            let foot = at(s * 0.075, -0.215, z + 0.045);
            g.cylinder(at(s * 0.010, -0.052, z), foot, 0.0052, 0.0048, 6, STEEL, false);
            g.obox(foot, ax, [0.012, 0.004, 0.016], STEEL);
        }
    };
    // Agujeros de una camisa redonda de radio `rad`
    let holes = |g: &mut Geo, y: f32, rad: f32, z0: f32, step: f32, n: usize| {
        for k in 0..n {
            for a in [-0.35f32, 0.5, PI - 0.5, PI + 0.35] {
                let d = r * a.cos() + u * a.sin();
                g.set(m::GUN).obox(at(0.0, y, z0 + k as f32 * step) + d * rad, [d, d.cross(f).norm(), f], [0.0012, 0.0042, 0.0065], [0.06, 0.06, 0.07, 1.0]);
            }
        }
    };
    // Correa portafusil, colgando entre la culata y la caña
    let strap = |g: &mut Geo, a: (f32, f32), b: (f32, f32), sag: f32| {
        let p = |t: f32| at(0.0, lerp(a.1, b.1, t) - sag * 4.0 * t * (1.0 - t), lerp(a.0, b.0, t));
        g.next_id();
        g.auto = false;
        for k in 0..10 {
            let (q0, q1) = (p(k as f32 / 10.0), p((k + 1) as f32 / 10.0));
            let d = (q1 - q0).norm();
            g.set(m::PLAIN).obox((q0 + q1) * 0.5, [r, d.cross(r).norm(), d], [0.011, 0.0016, (q1 - q0).len() * 0.52], if def.nation == na::DE { LEATHER } else { [0.58, 0.49, 0.30, 1.0] });
        }
        g.auto = true;
    };
    let rifle_grip = (at(0.0, -0.075, -0.10), (f * 0.75 + u * 0.45).norm());
    let pistol_grip = |y: f32, z: f32| (at(0.0, y, z), (u * 0.95 + f * 0.25).norm());

    let (tip, right, left, left_axis);
    match def.kind {
        K::Rifle | K::Sniper | K::Semi => {
            let garand = name == "M1 Garand";
            let carbine = name == "M1 Carbine";
            let bolt = def.kind != K::Semi && !garand;
            let l = if carbine { 0.80 } else { 1.0 };
            let w = if name.starts_with("Mosin") || name == "SVT-40" { [0.80, 0.57, 0.37, 1.0] } else if def.nation == na::DE { [0.70, 0.54, 0.39, 1.0] } else { WOODS };
            let (lee, mosin) = (name.starts_with("Lee"), name.starts_with("Mosin"));
            // Hasta dónde llega la madera y dónde acaba el cañón
            let (wood, mz) = if lee { (0.60, 0.70) } else if mosin { (0.60, 0.79) } else if name.starts_with("Kar98k") { (0.50, 0.68) } else { (0.44 * l, 0.70 * l) };
            // Culata y caña de una pieza
            let stock = [
                (-0.44, -0.050),
                (-0.445, -0.175),
                (-0.30, -0.150),
                (-0.155, -0.104),
                (-0.095, -0.106),
                (-0.045, -0.088),
                (0.03, -0.076),
                (0.16, -0.074),
                (wood + 0.02, -0.060),
                (wood + 0.03, -0.036),
                (0.02, -0.036),
                (-0.075, -0.044),
                (-0.15, -0.060),
            ];
            part(g, m::GUNWOOD, 0.0, &stock, 0.0225, 0.009, w);
            // Cantonera
            part(g, m::GUN, 0.0, &[(-0.439, -0.048), (-0.449, -0.050), (-0.455, -0.177), (-0.443, -0.177)], 0.0215, 0.003, STEEL);
            if garand {
                // Guardamanos en dos piezas, cajón de mecanismos y cilindro de gases
                part(g, m::GUNWOOD, 0.0, &[(0.135, -0.040), (0.33, -0.038), (0.33, -0.014), (0.15, -0.012)], 0.0205, 0.009, w);
                part(g, m::GUNWOOD, 0.0, &[(0.345, -0.058), (0.50, -0.052), (0.50, -0.016), (0.345, -0.015)], 0.0195, 0.008, w);
                part(g, m::GUN, 0.0, &[(0.329, -0.062), (0.348, -0.062), (0.348, -0.011), (0.329, -0.011)], 0.0225, 0.003, BLUED);
                part(g, m::GUN, 0.0, &[(-0.075, -0.045), (0.14, -0.045), (0.145, -0.014), (0.05, -0.012), (0.0, -0.016), (-0.055, -0.012), (-0.078, -0.026)], 0.0215, 0.004, BLUED);
                // Cerrojo y varilla de maniobra
                g.set(m::GUN).cylinder(at(0.0, -0.013, 0.015), at(0.0, -0.013, 0.115), 0.0095, 0.0095, 10, [0.34, 0.35, 0.38, 1.0], true);
                part(g, m::GUN, 0.024, &rect(0.0, 0.33, -0.040, -0.029), 0.003, 0.001, STEEL);
                g.obox(at(0.033, -0.030, 0.055), ax, [0.010, 0.006, 0.008], STEEL);
                // Protección del alza: dos orejas con sus ruedas
                for s in [-1.0f32, 1.0] {
                    part(g, m::GUN, s * 0.0165, &[(-0.052, -0.018), (0.012, -0.018), (-0.010, 0.012), (-0.030, 0.016), (-0.044, 0.010)], 0.0028, 0.001, BLUED);
                    g.set(m::GUN).cylinder(at(s * 0.020, -0.006, -0.028), at(s * 0.031, -0.006, -0.028), 0.0105, 0.0105, 12, STEEL, true);
                }
                g.obox(at(0.0, -0.013, -0.028), ax, [0.006, 0.007, 0.006], STEEL);
                ring(g, -0.028);
                tube(g, -0.026, 0.50, 0.665, 0.0075, BLUED);
                tube(g, -0.043, 0.50, 0.625, 0.0085, STEEL);
                front(g, -0.018, 0.612, true);
                guard(g, -0.012, -0.078);
            } else {
                // Guardamanos corrido, cajón y cañón a la vista
                part(g, m::GUNWOOD, 0.0, &[(0.16 * l, -0.040), (wood, -0.038), (wood, -0.017), (0.18 * l, -0.014)], 0.0185, 0.008, w);
                part(g, m::GUN, 0.0, &[(-0.07, -0.046), (0.155 * l, -0.046), (0.16 * l, -0.018), (0.04, -0.016), (-0.05, -0.022)], 0.0175, 0.005, BLUED);
                for z in [0.30 * l, wood + 0.005] {
                    part(g, m::GUN, 0.0, &rect(z - 0.008, z + 0.008, -0.070, -0.015), 0.0225, 0.004, STEEL);
                }
                tube(g, -0.027, wood, mz, 0.0078, BLUED);
                if mosin {
                    // Baqueta bajo el cañón
                    tube(g, -0.045, wood, mz - 0.03, 0.0032, STEEL);
                }
                if name == "SVT-40" {
                    // Ranuras del guardamanos y cilindro de gases
                    for k in 0..4 {
                        for s in [-1.0f32, 1.0] {
                            g.set(m::GUN).obox(at(s * 0.0186, -0.027, 0.24 + k as f32 * 0.045), ax, [0.0008, 0.0035, 0.014], [0.06, 0.06, 0.07, 1.0]);
                        }
                    }
                    tube(g, -0.010, 0.44, 0.56, 0.0060, STEEL);
                }
                if bolt {
                    // Cerrojo con su bola
                    g.set(m::GUN).cylinder(at(0.0, -0.026, -0.075), at(0.0, -0.026, 0.07), 0.0085, 0.0085, 14, [0.44, 0.45, 0.48, 1.0], true);
                    let (a, b) = (at(0.008, -0.028, -0.028), if mosin { at(0.056, -0.034, -0.022) } else { at(0.046, -0.052, -0.040) });
                    g.cylinder(a, b, 0.0042, 0.0042, 8, [0.40, 0.41, 0.44, 1.0], false);
                    g.sphere_hi(b, v3(0.0098, 0.0098, 0.0098), [0.34, 0.35, 0.38, 1.0]);
                }
                if name == "Gewehr 43" || name == "SVT-40" || carbine || name.starts_with("Lee-Enfield") {
                    let d = if carbine { 0.155 } else { 0.130 };
                    part(g, m::GUN, 0.0, &[(0.03, -0.070), (0.045, -d), (0.100, -d - 0.004), (0.095, -0.070)], 0.0115, 0.002, STEEL);
                }
                if name.starts_with("Lee-Enfield") {
                    // Boca chata característica
                    part(g, m::GUN, 0.0, &rect(0.625, 0.655, -0.058, -0.014), 0.0205, 0.003, BLUED);
                }
                if name == "SVT-40" {
                    tube(g, -0.027, 0.66, 0.735, 0.0125, BLUED);
                    holes(g, -0.027, 0.0122, 0.675, 0.020, 3);
                }
                front(g, -0.019, mz - 0.035, lee || carbine);
                if def.kind == K::Sniper {
                    // Mira telescópica
                    let y = 0.0;
                    tube(g, y, -0.13, 0.14, 0.0125, BLUED);
                    for (a, b, c, d) in [(-0.20f32, -0.13f32, 0.0185f32, 0.0125f32), (0.14, 0.20, 0.0125, 0.021)] {
                        g.set(m::GUN).cylinder(at(0.0, y, a), at(0.0, y, b), c, d, 14, BLUED, true);
                    }
                    g.cylinder(at(0.0, y + 0.008, 0.0), at(0.0, y + 0.026, 0.0), 0.0095, 0.0095, 10, STEEL, true);
                    for z in [-0.075f32, 0.085] {
                        part(g, m::GUN, 0.0, &rect(z - 0.008, z + 0.008, -0.030, 0.006), 0.0155, 0.003, STEEL);
                    }
                } else {
                    notch(g, -0.018, 0.10);
                }
                guard(g, -0.02, -0.080);
            }
            let end = if name.starts_with("Mosin") { 0.79 } else { 0.71 * l };
            strap(g, (-0.34, -0.165), (0.44 * l, -0.072), 0.085);
            tip = at(0.0, -0.026, end);
            right = rifle_grip;
            left = at(0.0, -0.046, 0.25 * l + 0.04);
            left_axis = f;
        }
        K::Smg | K::Support | K::Mounted => {
            let ly;
            let lz;
            let mut la = f;
            let mut rg = pistol_grip(-0.10, -0.045);
            let mut muzzle = 0.46;
            let butt = |g: &mut Geo, col: Col| {
                part(g, m::GUNWOOD, 0.0, &[(-0.40, -0.055), (-0.405, -0.165), (-0.26, -0.135), (-0.09, -0.072), (-0.06, -0.034), (-0.16, -0.040), (-0.30, -0.046)], 0.0205, 0.009, col);
            };
            let grip = |g: &mut Geo, z: f32, y: f32, col: Col| {
                part(g, m::GUNWOOD, 0.0, &[(z + 0.018, y), (z - 0.002, y - 0.098), (z - 0.036, y - 0.092), (z - 0.022, y)], 0.0145, 0.006, col);
            };
            match name {
                "Thompson" => {
                    butt(g, WOODS);
                    grip(g, -0.035, -0.052, WOODS);
                    part(g, m::GUN, 0.0, &[(-0.10, -0.054), (0.22, -0.058), (0.22, -0.016), (-0.08, -0.016), (-0.10, -0.030)], 0.0185, 0.005, STEEL);
                    part(g, m::GUNWOOD, 0.0, &[(0.235, -0.066), (0.40, -0.060), (0.40, -0.038), (0.235, -0.036)], 0.0185, 0.008, WOODS);
                    part(g, m::GUN, 0.0, &rect(0.105, 0.145, -0.235, -0.056), 0.0105, 0.002, BLUED);
                    tube(g, -0.028, 0.22, 0.47, 0.0095, BLUED);
                    // Aletas de refrigeración
                    for k in 0..9 {
                        tube(g, -0.028, 0.235 + k as f32 * 0.016, 0.242 + k as f32 * 0.016, 0.0135, STEEL);
                    }
                    g.obox(at(0.024, -0.026, 0.08), ax, [0.010, 0.005, 0.005], STEEL);
                    ring(g, -0.055);
                    g.obox(at(0.0, -0.012, -0.055), ax, [0.010, 0.006, 0.006], STEEL);
                    front(g, -0.020, 0.45, false);
                    guard(g, 0.018, -0.056);
                    grip(g, 0.29, -0.062, WOODS);
                    ly = -0.110;
                    lz = 0.275;
                    la = (u * 0.95 + f * 0.2).norm();
                    muzzle = 0.48;
                }
                "MP40" => {
                    part(g, m::GUN, 0.0, &[(-0.12, -0.062), (0.15, -0.062), (0.16, -0.046), (-0.12, -0.044)], 0.0175, 0.004, [0.24, 0.17, 0.13, 1.0]);
                    tube(g, -0.030, -0.13, 0.17, 0.0185, BLUED);
                    tube(g, -0.030, 0.17, 0.21, 0.0215, STEEL);
                    tube(g, -0.030, 0.21, 0.43, 0.0085, BLUED);
                    part(g, m::GUN, 0.0, &rect(0.165, 0.200, -0.255, -0.045), 0.0115, 0.002, BLUED);
                    part(g, m::GUN, 0.0, &rect(0.158, 0.207, -0.090, -0.048), 0.0165, 0.003, STEEL);
                    grip(g, -0.035, -0.058, DARK_WOOD);
                    // Culata plegable
                    for s in [-1.0f32, 1.0] {
                        g.set(m::GUN).cylinder(at(s * 0.016, -0.060, -0.09), at(s * 0.014, -0.075, -0.33), 0.0045, 0.0045, 6, STEEL, false);
                    }
                    part(g, m::GUN, 0.0, &[(-0.325, -0.03), (-0.335, -0.135), (-0.343, -0.135), (-0.335, -0.03)], 0.016, 0.002, STEEL);
                    notch(g, -0.014, 0.05);
                    front(g, -0.022, 0.41, true);
                    guard(g, 0.018, -0.062);
                    ly = -0.040;
                    lz = 0.112;
                    muzzle = 0.44;
                }
                "Sten" | "Sten Mk V" | "M3 Grease Gun" | "PPS-43" => {
                    let sten = name.starts_with("Sten");
                    let (mk5, pps) = (name == "Sten Mk V", name == "PPS-43");
                    let rad = if sten { 0.0185 } else { 0.024 };
                    tube(g, -0.030, -0.14, if sten { 0.24 } else { 0.16 }, rad, STEEL);
                    tube(g, -0.030, 0.16, if sten { 0.30 } else { 0.22 }, rad * 0.75, BLUED);
                    tube(g, -0.030, 0.22, 0.38, 0.0085, BLUED);
                    if sten {
                        // Cargador lateral, a la izquierda
                        g.set(m::GUN).obox(at(-0.120, -0.030, 0.13), ax, [0.095, 0.011, 0.018], BLUED);
                        g.obox(at(-0.034, -0.030, 0.13), ax, [0.020, 0.016, 0.026], STEEL);
                        holes(g, -0.030, rad * 0.98, 0.175, 0.020, 3);
                        ly = -0.026;
                        lz = 0.24;
                    } else if pps {
                        // Camisa con ranuras y cargador curvo
                        part(g, m::GUN, 0.0, &[(0.13, -0.052), (0.385, -0.048), (0.395, -0.012), (0.13, -0.012)], 0.0185, 0.006, STEEL);
                        for k in 0..4 {
                            for s in [-1.0f32, 1.0] {
                                g.set(m::GUN).obox(at(s * 0.0186, -0.030, 0.19 + k as f32 * 0.052), ax, [0.0008, 0.0085, 0.017], [0.06, 0.06, 0.07, 1.0]);
                            }
                        }
                        part(g, m::GUN, 0.0, &[(0.075, -0.045), (0.085, -0.14), (0.108, -0.225), (0.145, -0.215), (0.122, -0.135), (0.116, -0.045)], 0.012, 0.002, BLUED);
                        ly = -0.029;
                        lz = 0.185;
                    } else {
                        part(g, m::GUN, 0.0, &rect(0.075, 0.112, -0.235, -0.045), 0.012, 0.002, BLUED);
                        ly = -0.030;
                        lz = 0.180;
                    }
                    part(g, m::GUN, 0.0, &[(-0.055, -0.045), (0.05, -0.045), (0.05, -0.062), (-0.055, -0.066)], 0.012, 0.002, STEEL);
                    if mk5 {
                        // El Mk V lleva culata y empuñadura de madera
                        butt(g, WOODS);
                        grip(g, -0.035, -0.062, WOODS);
                    } else if sten {
                        // Culata de varilla, en bucle
                        grip(g, -0.035, -0.062, STEEL);
                        let loop_ = [(-0.13, -0.045), (-0.20, -0.075), (-0.26, -0.040), (-0.40, -0.045), (-0.41, -0.175), (-0.20, -0.095)];
                        for k in 0..5 {
                            let (a, b) = (loop_[k], loop_[k + 1]);
                            g.set(m::GUN).cylinder(at(0.0, a.1, a.0), at(0.0, b.1, b.0), 0.0062, 0.0062, 7, STEEL, true);
                        }
                        g.cylinder(at(0.0, -0.095, -0.20), at(0.0, -0.075, -0.20), 0.0062, 0.0062, 7, STEEL, true);
                    } else {
                        grip(g, -0.035, -0.062, if pps { DARK_WOOD } else { STEEL });
                        for y in [-0.045f32, -0.11] {
                            g.set(m::GUN).cylinder(at(0.0, y, -0.13), at(0.0, y - 0.01, -0.35), 0.005, 0.005, 6, STEEL, false);
                        }
                        part(g, m::GUN, 0.0, &rect(-0.355, -0.345, -0.145, -0.035), 0.015, 0.002, STEEL);
                    }
                    ring(g, -0.10);
                    g.obox(at(0.0, -0.011, -0.10), ax, [0.006, 0.006, 0.003], STEEL);
                    front(g, -0.021, 0.36, false);
                    guard(g, 0.018, -0.063);
                    muzzle = 0.39;
                }
                "PPSh-41" => {
                    part(g, m::GUNWOOD, 0.0, &[(-0.42, -0.060), (-0.425, -0.170), (-0.27, -0.140), (-0.12, -0.092), (0.04, -0.086), (0.13, -0.076), (0.13, -0.050), (-0.10, -0.046), (-0.25, -0.052)], 0.0215, 0.009, WOODS);
                    part(g, m::GUN, 0.0, &[(-0.12, -0.050), (0.15, -0.054), (0.44, -0.050), (0.455, -0.010), (0.12, -0.012), (-0.10, -0.018)], 0.0185, 0.007, STEEL);
                    // Ranuras de la camisa
                    for k in 0..4 {
                        for s in [-1.0f32, 1.0] {
                            g.set(m::GUN).obox(at(s * 0.0186, -0.030, 0.20 + k as f32 * 0.062), ax, [0.0008, 0.0085, 0.021], [0.06, 0.06, 0.07, 1.0]);
                        }
                    }
                    g.set(m::GUN).cylinder(at(-0.024, -0.125, 0.105), at(0.024, -0.125, 0.105), 0.072, 0.072, 20, BLUED, true);
                    g.cylinder(at(-0.027, -0.125, 0.105), at(0.027, -0.125, 0.105), 0.022, 0.022, 12, STEEL, true);
                    notch(g, -0.014, 0.03);
                    front(g, -0.012, 0.42, true);
                    guard(g, -0.02, -0.088);
                    rg = (at(0.0, -0.085, -0.11), rifle_grip.1);
                    // Por delante del tambor, bajo la camisa
                    ly = -0.030;
                    lz = 0.238;
                }
                "StG 44" | "FG 42" => {
                    let stg = name == "StG 44";
                    butt(g, DARK_WOOD);
                    grip(g, -0.035, -0.066, DARK_WOOD);
                    part(g, m::GUN, 0.0, &[(-0.10, -0.066), (0.20, -0.070), (0.20, -0.020), (-0.08, -0.018)], 0.0165, 0.004, STEEL);
                    part(g, m::GUN, 0.0, &[(0.205, -0.066), (0.37, -0.060), (0.37, -0.020), (0.205, -0.020)], 0.0185, 0.007, BLUED);
                    if stg {
                        part(g, m::GUN, 0.0, &[(0.085, -0.066), (0.10, -0.15), (0.13, -0.225), (0.172, -0.212), (0.142, -0.14), (0.132, -0.066)], 0.0115, 0.002, BLUED);
                    } else {
                        g.set(m::GUN).obox(at(-0.10, -0.035, 0.10), ax, [0.080, 0.012, 0.024], BLUED);
                        for s in [-1.0f32, 1.0] {
                            g.cylinder(at(s * 0.012, -0.060, 0.40), at(s * 0.020, -0.075, 0.20), 0.005, 0.005, 6, STEEL, false);
                        }
                    }
                    tube(g, -0.030, 0.37, 0.52, 0.0085, BLUED);
                    tube(g, -0.014, 0.20, 0.45, 0.0065, STEEL);
                    notch(g, -0.016, 0.03);
                    front(g, -0.020, 0.46, true);
                    guard(g, 0.018, -0.068);
                    ly = -0.040;
                    lz = 0.29;
                    muzzle = 0.53;
                }
                "BAR" | "Bren" | "DP-28" => {
                    butt(g, if name == "BAR" { DARK_WOOD } else { WOODS });
                    grip(g, -0.035, -0.058, if name == "BAR" { DARK_WOOD } else { WOODS });
                    part(g, m::GUN, 0.0, &[(-0.11, -0.062), (0.19, -0.068), (0.19, -0.018), (-0.09, -0.018)], 0.0205, 0.004, STEEL);
                    match name {
                        "BAR" => {
                            part(g, m::GUNWOOD, 0.0, &[(0.20, -0.076), (0.40, -0.068), (0.40, -0.034), (0.20, -0.030)], 0.0225, 0.009, WOODS);
                            part(g, m::GUN, 0.0, &rect(0.075, 0.145, -0.180, -0.062), 0.0125, 0.002, BLUED);
                        }
                        "Bren" => {
                            // Cargador curvo por arriba, algo a la izquierda de la mira
                            part(g, m::GUN, -0.030, &[(0.045, -0.020), (0.115, -0.020), (0.128, 0.05), (0.150, 0.105), (0.182, 0.155), (0.120, 0.185), (0.082, 0.120), (0.058, 0.05)], 0.0125, 0.003, BLUED);
                            // Asa de transporte
                            g.set(m::GUN).cylinder(at(0.0, -0.030, 0.255), at(0.040, 0.000, 0.255), 0.005, 0.005, 6, STEEL, false);
                            g.set(m::GUNWOOD).cylinder(at(0.040, 0.000, 0.235), at(0.040, 0.000, 0.335), 0.0125, 0.0105, 10, WOODS, true);
                        }
                        _ => {
                            g.set(m::GUN).cylinder(at(0.0, -0.030, 0.10), at(0.0, -0.014, 0.10), 0.118, 0.118, 28, BLUED, true);
                            tube(g, -0.030, 0.20, 0.46, 0.0185, STEEL);
                            holes(g, -0.030, 0.0182, 0.235, 0.032, 7);
                            g.set(m::GUN);
                            g.cylinder(at(0.0, -0.014, 0.10), at(0.0, -0.010, 0.10), 0.032, 0.032, 14, STEEL, true);
                        }
                    }
                    tube(g, -0.030, 0.19, 0.67, 0.0105, BLUED);
                    tube(g, -0.052, 0.19, 0.55, 0.0075, STEEL);
                    if name == "Bren" || name == "DP-28" {
                        g.set(m::GUN).cylinder(at(0.0, -0.030, 0.67), at(0.0, -0.030, 0.72), 0.0105, 0.018, 12, STEEL, true);
                    }
                    bipod(g, 0.56);
                    if name == "DP-28" {
                        notch(g, -0.014, -0.05);
                    } else {
                        ring(g, -0.07);
                        g.obox(at(0.0, -0.012, -0.07), ax, [0.010, 0.007, 0.005], STEEL);
                    }
                    front(g, -0.018, 0.63, true);
                    guard(g, 0.018, -0.066);
                    lz = 0.30;
                    ly = if name == "BAR" { -0.048 } else { -0.036 };
                    muzzle = 0.73;
                }
                _ => {
                    assert!(def.kind == K::Mounted, "el arma {name} no tiene modelo");
                    // Ametralladoras pesadas: cajón, camisa y cinta
                    let water = name == "Vickers" || name == "Maxim";
                    part(g, m::GUN, 0.0, &[(-0.16, -0.125), (0.22, -0.125), (0.22, -0.030), (-0.14, -0.030), (-0.16, -0.045)], 0.042, 0.005, STEEL);
                    if water {
                        tube(g, -0.075, 0.22, 0.72, 0.050, [0.36, 0.38, 0.27, 1.0]);
                        for k in 0..7 {
                            tube(g, -0.075, 0.26 + k as f32 * 0.065, 0.27 + k as f32 * 0.065, 0.053, [0.30, 0.32, 0.23, 1.0]);
                        }
                    } else {
                        tube(g, -0.072, 0.22, 0.74, 0.030, BLUED);
                        for k in 0..8 {
                            for a in 0..4 {
                                let (s, c) = (a as f32 * PI * 0.5 + 0.6).sin_cos();
                                let d = r * c + u * s;
                                g.set(m::GUN).obox(at(0.0, -0.072, 0.27 + k as f32 * 0.058) + d * 0.0295, [d, d.cross(f).norm(), f], [0.0015, 0.008, 0.018], [0.05, 0.05, 0.06, 1.0]);
                            }
                        }
                    }
                    tube(g, -0.073, 0.72, 0.80, 0.013, BLUED);
                    if name == "MG42" {
                        butt(g, DARK_WOOD);
                    }
                    // Cinta de cartuchos y su caja
                    for k in 0..9 {
                        let q = k as f32;
                        let y = -0.062 - 0.0022 * q * q;
                        g.set(m::GUN).cylinder(at(-0.050 - q * 0.014, y, 0.055), at(-0.050 - q * 0.014, y, 0.125), 0.0060, 0.0035, 7, BRASS, true);
                    }
                    g.set(m::GUN).obox(at(-0.175, -0.29, 0.09), ax, [0.075, 0.065, 0.10], [0.36, 0.37, 0.24, 1.0]);
                    // Asas
                    for s in [-1.0f32, 1.0] {
                        g.set(m::GUN).cylinder(at(s * 0.038, -0.135, -0.19), at(s * 0.038, -0.045, -0.19), 0.013, 0.013, 10, DARK_WOOD, true);
                        g.cylinder(at(s * 0.030, -0.085, -0.15), at(s * 0.038, -0.085, -0.19), 0.006, 0.006, 6, STEEL, false);
                    }
                    ring(g, 0.02);
                    g.obox(at(0.0, -0.020, 0.02), ax, [0.005, 0.014, 0.004], STEEL);
                    front(g, -0.035, 0.66, false);
                    rg = (at(0.038, -0.090, -0.19), u);
                    let tip = at(0.0, -0.073, 0.82);
                    return Held { tip, right: rg.0, right_axis: rg.1, left: at(-0.038, -0.090, -0.19), left_axis: u, cradle: false };
                }
            }
            tip = at(0.0, -0.030, muzzle);
            right = rg;
            left = at(0.0, ly, lz);
            left_axis = la;
        }
        K::Shotgun => {
            // Winchester M1897: martillo a la vista, camisa perforada y corredera de madera
            part(g, m::GUNWOOD, 0.0, &[(-0.44, -0.055), (-0.445, -0.175), (-0.30, -0.147), (-0.155, -0.102), (-0.09, -0.092), (-0.08, -0.046), (-0.16, -0.057)], 0.0215, 0.009, WOODS);
            part(g, m::GUN, 0.0, &[(-0.439, -0.053), (-0.449, -0.055), (-0.455, -0.177), (-0.443, -0.177)], 0.0205, 0.003, STEEL);
            part(g, m::GUN, 0.0, &[(-0.095, -0.086), (0.12, -0.080), (0.12, -0.014), (-0.03, -0.012), (-0.085, -0.040)], 0.0185, 0.004, STEEL);
            part(g, m::GUN, 0.0, &[(-0.052, -0.030), (-0.070, -0.006), (-0.080, -0.010), (-0.070, -0.040)], 0.0040, 0.001, BLUED);
            part(g, m::GUN, 0.0186, &rect(0.0, 0.075, -0.052, -0.030), 0.0012, 0.0004, BLUED);
            tube(g, -0.024, 0.12, 0.62, 0.0100, BLUED);
            tube(g, -0.022, 0.33, 0.57, 0.0155, STEEL);
            holes(g, -0.022, 0.0153, 0.35, 0.026, 8);
            tube(g, -0.054, 0.12, 0.55, 0.0100, BLUED);
            part(g, m::GUN, 0.0, &rect(0.555, 0.585, -0.068, -0.014), 0.0145, 0.003, BLUED);
            // Corredera estriada
            g.set(m::GUNWOOD).cylinder(at(0.0, -0.054, 0.19), at(0.0, -0.054, 0.33), 0.0205, 0.0205, 14, WOODS, true);
            for k in 0..7 {
                g.set(m::PLAIN).cylinder(at(0.0, -0.054, 0.203 + k as f32 * 0.018), at(0.0, -0.054, 0.207 + k as f32 * 0.018), 0.0211, 0.0211, 14, [0.24, 0.15, 0.10, 1.0], false);
            }
            notch(g, -0.012, 0.05);
            front(g, -0.012, 0.600, true);
            guard(g, -0.02, -0.084);
            strap(g, (-0.34, -0.165), (0.53, -0.066), 0.085);
            tip = at(0.0, -0.024, 0.625);
            right = rifle_grip;
            left = at(0.0, -0.052, 0.26);
            left_axis = f;
        }
        K::Rocket => {
            // Tubo al hombro: queda a la derecha de la línea de mira
            const X: f32 = 0.085;
            const Y: f32 = -0.050;
            let olive = [0.46, 0.45, 0.25, 1.0];
            let ring_at = |g: &mut Geo, z0: f32, z1: f32, r0: f32, r1: f32, c: Col| {
                g.set(m::METAL).cylinder(at(X, Y, z0), at(X, Y, z1), r0, r1, 18, c, true);
            };
            let hold = |g: &mut Geo, z: f32| part(g, m::GUNWOOD, X, &[(z + 0.018, Y - 0.030), (z - 0.004, Y - 0.135), (z - 0.038, Y - 0.130), (z - 0.022, Y - 0.030)], 0.0145, 0.006, WOODS);
            // Mira a la izquierda del tubo
            let sights = |g: &mut Geo, z0: f32, z1: f32| {
                ring(g, z0);
                g.set(m::GUN).obox(at(X * 0.42, -0.020, z0), ax, [X * 0.42, 0.004, 0.005], STEEL);
                front(g, -0.018, z1, false);
                g.set(m::GUN).obox(at(X * 0.42, -0.022, z1), ax, [X * 0.42, 0.004, 0.005], STEEL);
            };
            let mut z_tip = 0.78;
            match name {
                "Bazooka M1" => {
                    ring_at(g, -0.60, 0.70, 0.033, 0.033, olive);
                    ring_at(g, 0.70, 0.76, 0.034, 0.054, olive);
                    ring_at(g, -0.65, -0.60, 0.050, 0.034, olive);
                    for z in [-0.30f32, 0.02, 0.42] {
                        ring_at(g, z - 0.010, z + 0.010, 0.037, 0.037, shade(olive, 0.8));
                    }
                    hold(g, -0.045);
                    hold(g, 0.13);
                    sights(g, 0.0, 0.42);
                }
                "PIAT" => {
                    ring_at(g, -0.30, 0.36, 0.035, 0.035, olive);
                    ring_at(g, 0.36, 0.56, 0.043, 0.043, olive);
                    ring_at(g, 0.56, 0.62, 0.043, 0.062, olive);
                    // Hombrera de lona, guardamonte grande y monopié
                    part(g, m::PLAIN, X, &[(-0.42, Y - 0.075), (-0.30, Y - 0.040), (-0.30, Y + 0.036), (-0.42, Y + 0.050)], 0.036, 0.012, [0.66, 0.57, 0.38, 1.0]);
                    for (a, b) in [((0.03, -0.035), (0.03, -0.150)), ((0.03, -0.150), (-0.09, -0.150)), ((-0.09, -0.150), (-0.09, -0.035)), ((-0.03, -0.035), (-0.045, -0.13))] {
                        g.set(m::GUN).cylinder(at(X, Y + a.1, a.0), at(X, Y + b.1, b.0), 0.0075, 0.0075, 7, STEEL, true);
                    }
                    g.cylinder(at(X, Y - 0.03, 0.26), at(X, Y - 0.20, 0.27), 0.007, 0.007, 7, STEEL, true);
                    g.obox(at(X, Y - 0.20, 0.27), ax, [0.028, 0.004, 0.022], STEEL);
                    sights(g, 0.0, 0.34);
                    z_tip = 0.64;
                }
                "Panzerfaust" => {
                    let sand = [0.60, 0.54, 0.34, 1.0];
                    ring_at(g, -0.36, 0.34, 0.023, 0.023, sand);
                    ring_at(g, 0.34, 0.42, 0.026, 0.070, sand);
                    ring_at(g, 0.42, 0.50, 0.071, 0.071, sand);
                    ring_at(g, 0.50, 0.60, 0.070, 0.018, sand);
                    ring_at(g, 0.45, 0.465, 0.072, 0.072, [0.55, 0.20, 0.14, 1.0]);
                    g.set(m::GUN).obox(at(X, Y + 0.030, 0.06), ax, [0.010, 0.008, 0.050], STEEL);
                    sights(g, 0.0, 0.30);
                    z_tip = 0.62;
                }
                _ => {
                    // Panzerschreck, con su escudo y la ventanilla
                    let grey = [0.45, 0.45, 0.37, 1.0];
                    ring_at(g, -0.62, 0.68, 0.043, 0.043, grey);
                    for z in [-0.60f32, -0.25, 0.30, 0.66] {
                        ring_at(g, z - 0.010, z + 0.010, 0.048, 0.048, shade(grey, 0.8));
                    }
                    g.set(m::METAL);
                    g.next_id();
                    g.auto = false;
                    for (x0, x1, y0, y1) in [(-0.125f32, -0.065f32, -0.17f32, 0.095f32), (0.050, 0.19, -0.17, 0.095), (-0.065, 0.050, 0.058, 0.095), (-0.065, 0.050, -0.17, -0.040)] {
                        g.obox(at((x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.20), ax, [(x1 - x0) * 0.5, (y1 - y0) * 0.5, 0.0025], grey);
                    }
                    g.auto = true;
                    hold(g, -0.045);
                    hold(g, 0.12);
                    sights(g, 0.0, 0.40);
                    z_tip = 0.70;
                }
            }
            tip = at(X, Y, z_tip);
            right = (at(X, Y - 0.085, if name == "Panzerfaust" { -0.10 } else { -0.055 }), u);
            (left, left_axis) = match name {
                "Panzerfaust" => (at(X, Y, 0.12), f),
                "PIAT" => (at(X, Y - 0.013, 0.12), f),
                _ => (at(X, Y - 0.085, 0.12), u),
            };
        }
        K::Pistol | K::Melee => {
            let luger = name.starts_with("Luger");
            let revolver = name == "Webley" || name == "Nagant M1895";
            let len = if name == "Webley" { 0.18 } else if revolver { 0.165 } else { 0.155 };
            // Corredera, armazón y empuñadura
            if luger || name.starts_with("Walther") {
                tube(g, -0.013, 0.03, len, 0.0065, BLUED);
                part(g, m::GUN, 0.0, &[(-0.055, -0.030), (0.075, -0.030), (0.070, -0.006), (-0.045, -0.004)], 0.0115, 0.003, STEEL);
                if luger {
                    for s in [-1.0f32, 1.0] {
                        g.set(m::GUN).cylinder(at(s * 0.010, -0.004, -0.022), at(s * 0.019, -0.004, -0.022), 0.011, 0.011, 12, BLUED, true);
                    }
                }
            } else if revolver {
                // Cañón, puente sobre el tambor, armazón y martillo
                let fat = if name == "Webley" { 0.0095 } else { 0.0070 };
                part(g, m::GUN, 0.0, &[(0.02, -0.030), (len, -0.025), (len, -0.006), (0.02, -0.004)], fat, 0.002, BLUED);
                part(g, m::GUN, 0.0, &[(-0.058, -0.050), (0.035, -0.052), (0.035, -0.040), (-0.030, -0.040), (-0.030, -0.010), (0.03, -0.010), (0.03, -0.003), (-0.045, -0.003), (-0.060, -0.016)], 0.0105, 0.002, BLUED);
                g.set(m::GUN).cylinder(at(0.0, -0.025, -0.029), at(0.0, -0.025, 0.020), 0.0205, 0.0205, 14, STEEL, true);
                for k in 0..7 {
                    let a = k as f32 / 7.0 * 2.0 * PI;
                    let d = r * a.cos() + u * a.sin();
                    g.obox(at(0.0, -0.025, 0.006) + d * 0.0202, [d, d.cross(f).norm(), f], [0.0010, 0.0028, 0.013], [0.10, 0.10, 0.12, 1.0]);
                }
                part(g, m::GUN, 0.0, &[(-0.052, -0.014), (-0.072, 0.004), (-0.080, 0.002), (-0.066, -0.022)], 0.0035, 0.001, STEEL);
            } else {
                part(g, m::GUN, 0.0, &[(-0.060, -0.026), (len, -0.026), (len, -0.004), (-0.056, -0.003)], 0.0125, 0.003, BLUED);
                part(g, m::GUN, 0.0, &[(-0.055, -0.040), (len - 0.03, -0.038), (len - 0.02, -0.026), (-0.058, -0.026)], 0.0105, 0.002, STEEL);
                for k in 0..5 {
                    for s in [-1.0f32, 1.0] {
                        g.set(m::GUN).obox(at(s * 0.0126, -0.015, -0.050 + k as f32 * 0.007), ax, [0.0006, 0.008, 0.0015], [0.05, 0.05, 0.06, 1.0]);
                    }
                }
            }
            let slant = if luger { 0.045 } else { 0.022 };
            if !revolver && !luger {
                part(g, m::GUN, 0.0, &[(-0.054, -0.006), (-0.066, 0.002), (-0.072, -0.004), (-0.060, -0.022)], 0.0032, 0.001, STEEL);
            }
            if name == "Tokarev TT-33" {
                // Cachas negras con la estrella en un círculo
                for s in [-1.0f32, 1.0] {
                    g.set(m::GUN).cylinder(at(s * 0.012, -0.078, -0.044), at(s * 0.0146, -0.078, -0.044), 0.0085, 0.0085, 12, STEEL, true);
                }
            }
            if revolver {
                part(g, m::GUNWOOD, 0.0, &[(-0.020, -0.045), (-0.034, -0.082), (-0.046, -0.128), (-0.086, -0.132), (-0.092, -0.108), (-0.068, -0.062), (-0.058, -0.026)], 0.0140, 0.006, WOODS);
            } else {
            part(g, m::GUNWOOD, 0.0, &[(-0.012, -0.032), (-0.012 - slant, -0.125), (-0.052 - slant, -0.118), (-0.055, -0.030)], 0.0135, 0.005, if name == "Tokarev TT-33" { [0.24, 0.20, 0.19, 1.0] } else { DARK_WOOD });
            }
            notch(g, -0.006, -0.045);
            g.set(m::GUN).obox(at(0.0, -0.003, len - 0.012), ax, [0.0014, 0.0045, 0.004], STEEL);
            guard(g, 0.018, -0.036);
            tip = at(0.0, -0.013, len + 0.005);
            right = (at(0.0, -0.075, -0.045), (u * 0.95 + f * 0.28).norm());
            left = at(-0.012, -0.085, -0.040);
            left_axis = (u * 0.8 + f * 0.6).norm();
        }
    }
    g.set(m::PLAIN);
    Held { tip, right: right.0, right_axis: right.1, left, left_axis, cradle: left_axis.dot(f) > 0.99 }
}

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
}

/// Arma y manos en primera persona. Devuelve la boca del cañón.
pub fn viewmodel(g: &mut Geo, eye: V3, fwd: V3, right: V3, up: V3, v: &ViewParams) -> V3 {
    let ads = v.ads;
    let kind = gun(v.gun).kind;
    let (hip, aim) = match kind {
        K::Mounted => (v3(0.0, -0.10, 0.40), v3(0.0, 0.0, 0.34)),
        K::Pistol | K::Melee => (v3(0.12, -0.115, 0.46), v3(0.0, 0.0, 0.42)),
        // Al apuntar, el alza queda pegada al ojo (la mira telescópica, a su distancia)
        K::Sniper => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.25)),
        K::Rocket => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.17)),
        _ => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.15 - rear_sight(v.gun))),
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
    // Culatazo: el cañón se va a la izquierda y la culata cruza por delante
    yaw -= mk * 1.75;
    pitch -= mk * 0.45;
    let f = (fwd * (yaw.cos() * pitch.cos()) + right * (yaw.sin() * pitch.cos()) + up * pitch.sin()).norm();
    let r0 = f.cross(up).norm();
    let u0 = r0.cross(f).norm();
    let roll = -0.10 * (1.0 - ads) * (kind != K::Mounted) as i32 as f32;
    let (r, u) = ((r0 * roll.cos() + u0 * roll.sin()).norm(), (u0 * roll.cos() - r0 * roll.sin()).norm());
    let base = eye + right * off.x + up * off.y + fwd * off.z;
    let held = gun_model(g, v.gun, base, [r, u, f]);
    let nat = v.nation;
    let two = kind == K::Mounted;
    // La pistola, con una mano; el brazo baja más para no tapar la vista
    let pistol = matches!(kind, K::Pistol | K::Melee);
    let low = if pistol { 0.10 } else { 0.0 };
    let to_r = eye + right * 0.27 - up * (0.42 + low) - fwd * (0.12 - low);
    let to_l = eye - right * 0.24 - up * (0.42 + low) + fwd * (0.05 + low);
    // Con un arma larga, la mano del gatillo queda pegada a la cara: no se ve
    let near = (pistol || two || v.melee > 0.0).then(|| hand(g, nat, held.right, held.right_axis, if pistol { -f + r * 0.30 } else { -f * 0.75 - u * 0.55 + r * 0.45 }, false));
    // Con el alza en el ojo, el arma tapa también la de apoyo
    let far = (two || !pistol && ads < 0.5).then(|| {
        if held.cradle {
            palm(g, nat, held.left, [r, u, f])
        } else {
            hand(g, nat, held.left, held.left_axis, if two { -f * 0.75 - u * 0.55 - r * 0.45 } else { -f * 0.35 - u * 0.55 - r * 0.80 }, true)
        }
    });
    // Antebrazos hasta fuera del encuadre
    for (w, to) in near.map(|w| (w, to_r)).into_iter().chain(far.map(|w| (w, to_l))) {
        let d = (to - w).norm();
        let ax = swing([right, up, fwd], -d);
        let s = if pistol { 0.78 } else { 1.1 };
        limb(g, nat, ARM, w + d * ((0.25 + ELBOW) * s), ax, ax, ELBOW, 1.0, s, false);
    }
    held.tip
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
    gun_model(g, idx, pos + V3::UP * 0.03 + r * 0.06, [V3::UP, -r, f]);
}

/// Ametralladora pesada sobre su trípode.
pub fn turret(g: &mut Geo, pos: V3, yaw: f32, pitch: f32, idx: u8) {
    let f0 = V3::from_yaw(yaw);
    let r = V3::right_of_yaw(yaw);
    let f = (f0 * pitch.cos() + V3::UP * pitch.sin()).norm();
    let u = r.cross(f).norm();
    let u = if u.y < 0.0 { -u } else { u };
    g.set(m::GUN);
    for (dx, dz) in [(-0.35f32, -0.35f32), (0.35, -0.35), (0.0, 0.4)] {
        g.cylinder(pos + V3::UP * 0.05, pos + r * dx + f0 * dz - V3::UP * 0.14, 0.022, 0.018, 8, STEEL, false);
    }
    g.cylinder(pos - V3::UP * 0.02, pos + V3::UP * 0.12, 0.05, 0.04, 12, STEEL, true);
    gun_model(g, idx, pos + u * 0.23 - f * 0.05, [r, u, f]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todas_las_armas_y_naciones() {
        assert!(pieces().iter().all(|p| p.len() > PALM));
        assert!(pieces()[na::US as usize].len() > EXTRA && pieces()[na::RU as usize].len() > PILOTKA);
        let mut g = Geo::new();
        for idx in 0..crate::sim::GUNS.len() as u8 {
            for nation in [na::US, na::UK, na::RU, na::DE, na::ZOMBIE] {
                g.clear();
                let look = SoldierLook { nation, gun: idx, crouch: 0.5, pitch: 0.3, has_flag: None, aim: 0.5, variant: idx, shout: idx % 2 == 0, melee: idx as f32 / 50.0 };
                soldier(&mut g, V3::ZERO, 0.4, None, 1.0, 1.0, &look);
                for v in &g.v {
                    assert!(v.p.len().is_finite() && v.p.len() < 3.0, "arma {idx}: vértice en {:?}", v.p);
                    assert!((v.n.len() - 1.0).abs() < 0.15, "arma {idx}: normal {:?}", v.n);
                }
            }
        }
    }

    #[test]
    fn veinte_soldados_se_montan_a_tiempo() {
        let mut g = Geo::new();
        let t = std::time::Instant::now();
        for _ in 0..50 {
            g.clear();
            for k in 0..20u8 {
                let look = SoldierLook { nation: k % 4, gun: k % 8, crouch: 0.0, pitch: 0.0, has_flag: None, aim: 0.0, variant: k, shout: false, melee: 0.0 };
                soldier(&mut g, V3::ZERO, 0.4, None, 1.0, 1.0, &look);
            }
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0 / 50.0;
        println!("20 soldados: {ms:.2} ms, {} triángulos", g.i.len() / 3);
        // Sin optimizar va mucho más lento; el límite es para la versión que se publica
        assert!(cfg!(debug_assertions) || ms < 12.0, "montar los soldados tarda {ms} ms");
    }
}
