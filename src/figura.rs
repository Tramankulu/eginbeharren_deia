//! Soldados y armas: coloca las piezas esculpidas (`tools/figuras.py`) y
//! modela cada arma una sola vez, para primera persona, soldados y suelo.

use crate::geo::*;
use crate::math::*;
use crate::sim::{gun, nation as na, GunKind as K};
use std::f32::consts::PI;
use std::sync::OnceLock;

struct Piece {
    /// Posición, normal, luz de rincón y región
    v: Vec<(V3, V3, f32, u8)>,
    i: Vec<u16>,
}

fn pieces() -> &'static [Piece] {
    static P: OnceLock<Vec<Piece>> = OnceLock::new();
    P.get_or_init(|| {
        let d: &[u8] = include_bytes!("../assets/figuras/soldado.bin");
        let u16_at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
        let mut o = 2;
        (0..u16_at(0))
            .map(|_| {
                let nv = u16_at(o) as usize;
                let ni = u32::from_le_bytes([d[o + 2], d[o + 3], d[o + 4], d[o + 5]]) as usize;
                let p = o + 6;
                let n = p + nv * 6;
                let (ao, reg, idx) = (n + nv * 3, n + nv * 4, n + nv * 5);
                o = idx + ni * 2;
                let pos = |k: usize| u16_at(p + k * 2) as i16 as f32 / 20000.0;
                let nor = |k: usize| d[n + k] as i8 as f32 / 127.0;
                Piece {
                    v: (0..nv).map(|k| (v3(pos(k * 3), pos(k * 3 + 1), pos(k * 3 + 2)), v3(nor(k * 3), nor(k * 3 + 1), nor(k * 3 + 2)), d[ao + k] as f32 / 255.0, d[reg + k])).collect(),
                    i: (0..ni).map(|k| u16_at(idx + k * 2)).collect(),
                }
            })
            .collect()
    })
}

// Orden de las piezas en el archivo
const TORSO: usize = 0;
const PACK_ALLIED: usize = 1;
const PACK_AXIS: usize = 2;
const HEAD: usize = 3;
const HELMET_US: usize = 4;
const HELMET_UK: usize = 5;
const HELMET_RU: usize = 6;
const HELMET_DE: usize = 7;
const THIGH: usize = 8;
const SHIN: usize = 9;
const BOOT: usize = 10;
const UPPER_ARM: usize = 11;
const FOREARM: usize = 12;
const HAND: usize = 13;

type Pal = [[f32; 3]; 15];

/// Colores por región: guerrera, bolsillos, pantalón, polaina, bota, suela,
/// correaje, fundas, mochila, piel, pelo, ojos, casco, metal y boca.
fn palette(nation: u8) -> Pal {
    let skin = [0.88, 0.64, 0.47];
    let (hair, eye, sole, metal, lips) = ([0.24, 0.16, 0.11], [0.10, 0.07, 0.07], [0.13, 0.10, 0.09], [0.38, 0.38, 0.36], [0.62, 0.38, 0.29]);
    match nation {
        na::UK => [[0.50, 0.40, 0.25], [0.47, 0.37, 0.23], [0.47, 0.38, 0.25], [0.62, 0.55, 0.38], [0.18, 0.14, 0.12], sole, [0.66, 0.58, 0.40], [0.62, 0.54, 0.37], [0.60, 0.52, 0.36], skin, hair, eye, [0.38, 0.37, 0.24], metal, lips],
        na::RU => [[0.56, 0.49, 0.31], [0.52, 0.45, 0.28], [0.44, 0.40, 0.27], [0.15, 0.13, 0.12], [0.13, 0.11, 0.10], sole, [0.40, 0.27, 0.16], [0.42, 0.34, 0.21], [0.50, 0.46, 0.31], skin, hair, eye, [0.30, 0.36, 0.22], metal, lips],
        na::DE => [[0.40, 0.43, 0.39], [0.37, 0.40, 0.36], [0.37, 0.39, 0.38], [0.16, 0.14, 0.13], [0.14, 0.12, 0.11], sole, [0.17, 0.14, 0.12], [0.24, 0.20, 0.16], [0.46, 0.42, 0.31], skin, hair, eye, [0.31, 0.34, 0.31], [0.32, 0.35, 0.31], lips],
        na::ZOMBIE => [[0.33, 0.35, 0.29], [0.29, 0.31, 0.26], [0.29, 0.29, 0.25], [0.18, 0.16, 0.13], [0.15, 0.13, 0.11], sole, [0.18, 0.14, 0.12], [0.24, 0.20, 0.16], [0.36, 0.33, 0.25], [0.56, 0.64, 0.44], hair, [0.95, 0.80, 0.25], [0.29, 0.30, 0.26], metal, lips],
        _ => [[0.51, 0.45, 0.28], [0.47, 0.41, 0.25], [0.47, 0.41, 0.27], [0.62, 0.55, 0.38], [0.37, 0.24, 0.15], sole, [0.57, 0.49, 0.31], [0.55, 0.47, 0.29], [0.59, 0.51, 0.32], skin, hair, eye, [0.34, 0.35, 0.22], metal, lips],
    }
}

/// Coloca una pieza: origen, ejes (derecha, arriba, adelante) y escala.
fn place(g: &mut Geo, piece: usize, o: V3, ax: [V3; 3], scale: V3, pal: &Pal, tint: f32) {
    let p = &pieces()[piece];
    let base = g.v.len() as u32;
    let sun = g.sun;
    for &(q, n, ao, r) in &p.v {
        let r = r as usize;
        let c = pal[r];
        let k = tint * (0.66 + 0.34 * ao);
        g.v.push(Vtx {
            p: o + ax[0] * (q.x * scale.x) + ax[1] * (q.y * scale.y) + ax[2] * (q.z * scale.z),
            n: ax[0] * n.x + ax[1] * n.y + ax[2] * n.z,
            c: [c[0] * k, c[1] * k, c[2] * k, (r as f32 * 0.137 + piece as f32 * 0.29).fract()],
            sun,
            ao: 0.45 + 0.55 * ao,
            m: if r == 13 { m::GUN } else { m::CLOTH },
            uv: [0.0; 2],
        });
    }
    g.i.extend(p.i.iter().map(|&i| base + i as u32));
}

const ONE: V3 = V3 { x: 1.0, y: 1.0, z: 1.0 };

/// Ejes con -Y a lo largo de `down` y el frente lo más cerca de `front`.
fn limb_axes(down: V3, front: V3) -> [V3; 3] {
    let y = -down.norm();
    let z = (front - y * front.dot(y)).norm();
    [y.cross(z).norm(), y, z]
}

/// Mano cerrada en torno a `grip` (dirección `axis`), con la muñeca hacia
/// `wrist`. Devuelve dónde queda la muñeca.
fn hand(g: &mut Geo, grip: V3, axis: V3, wrist: V3, left: bool, s: f32, pal: &Pal) -> V3 {
    let z = axis.norm();
    let y = (wrist - z * wrist.dot(z)).norm();
    let x = y.cross(z).norm();
    let x = if left { -x } else { x };
    let o = grip + (x * 0.013 + y * 0.075) * s;
    place(g, HAND, o, [x, y, z], ONE * s, pal, 1.0);
    o + y * (0.03 * s)
}

pub struct SoldierLook {
    /// Nación (uniforme y casco); ver `sim::nation`
    pub nation: u8,
    /// Arma en la mano (índice de `GUNS`)
    pub gun: u8,
    pub crouch: f32,
    pub pitch: f32,
    pub has_flag: Option<Col>,
}

#[allow(clippy::too_many_arguments)]
pub fn soldier(g: &mut Geo, pos: V3, yaw: f32, death_t: Option<f32>, walk: f32, moving: f32, look: &SoldierLook) {
    let fwd0 = V3::from_yaw(yaw);
    let r = V3::right_of_yaw(yaw);
    let dead = death_t.is_some();
    let nat = look.nation;
    let zombie = nat == na::ZOMBIE;
    let pal = palette(nat);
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
    for (sx, phase) in [(-1.0f32, 0.0f32), (1.0, PI)] {
        let swing = (walk + phase).sin();
        // De rodillas: una pierna delante y la otra apoyada detrás
        let kneel = if sx < 0.0 { 1.45 } else { 0.25 };
        let thigh = if dead { sx * 0.12 + 0.1 } else { lerp(0.08 * sx.max(0.0) + swing * 0.62 * mv, kneel, crouch) };
        let bend = if dead { 0.25 } else { lerp(0.12 + mv * (0.25 + 0.75 * (walk + phase).cos().max(0.0)), if sx < 0.0 { 1.5 } else { 1.75 }, crouch) };
        let hip = hips + r * (sx * 0.095);
        let out = r * (sx * 0.05);
        let td = (dir(thigh) + out).norm();
        let knee = hip + td * 0.44;
        let sd = (dir(thigh - bend) + out * 0.3).norm();
        let ankle = knee + sd * 0.40;
        let ax = |d: V3| {
            let mut a = limb_axes(d, f);
            if sx < 0.0 {
                a[0] = -a[0];
            }
            a
        };
        place(g, THIGH, hip, ax(td), ONE, &pal, 1.0);
        place(g, SHIN, knee, ax(sd), ONE, &pal, 1.0);
        let toe = if dead { 0.5 } else { lerp((-(thigh - bend) * 0.75).clamp(-0.6, 0.3), if sx < 0.0 { 0.0 } else { -1.1 }, crouch) };
        let bf = (f * toe.cos() + u * toe.sin() + r * (sx * 0.12)).norm();
        let bu = (u - bf * u.dot(bf)).norm();
        place(g, BOOT, ankle, [bu.cross(bf).norm(), bu, bf], ONE, &pal, 1.0);
    }

    // Tronco inclinado hacia delante al correr y al agacharse
    let lean = if dead { 0.0 } else { 0.10 + 0.20 * mv + 0.22 * crouch + if zombie { 0.18 } else { 0.0 } };
    let tu = (u * lean.cos() + f * lean.sin()).norm();
    let tf = (f * lean.cos() - u * lean.sin()).norm();
    let twist: f32 = if dead || zombie { 0.0 } else { 0.35 };
    let (tr, tf) = ((r * twist.cos() - tf * twist.sin()).norm(), (tf * twist.cos() + r * twist.sin()).norm());
    let tax = [tr, tu, tf];
    let on = |x: f32, y: f32, z: f32| hips + tr * x + tu * y + tf * z;
    place(g, TORSO, hips, tax, ONE, &pal, 1.0);
    if !zombie {
        place(g, if nat == na::DE { PACK_AXIS } else { PACK_ALLIED }, hips, tax, ONE, &pal, 1.0);
    }
    // Cabeza: mira al frente aunque el tronco se incline
    let pitch = if dead { 0.0 } else { look.pitch.clamp(-1.0, 1.0) };
    let hf = (f * (pitch * 0.7).cos() + u * (pitch * 0.7).sin() + if zombie { r * 0.25 } else { V3::ZERO }).norm();
    let hr = hf.cross(u).norm();
    let hax = [hr, hr.cross(hf).norm(), hf];
    let neck = on(0.0, 0.55, 0.01);
    place(g, HEAD, neck, hax, ONE, &pal, 1.0);
    let helmet = match nat {
        na::UK => Some(HELMET_UK),
        na::RU => Some(HELMET_RU),
        na::DE => Some(HELMET_DE),
        // Solo algunos zombis conservan el casco
        na::ZOMBIE => (look.gun % 2 == 0).then_some(HELMET_DE),
        _ => Some(HELMET_US),
    };
    if let Some(h) = helmet {
        place(g, h, neck, hax, ONE * 1.02, &pal, 1.0);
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
        let gax = [r, pu, pf];
        let kind = gun(look.gun).kind;
        let base = neck + u * 0.03 + if kind == K::Pistol { r * 0.05 + pf * 0.42 } else { r * 0.09 + pf * 0.32 - pu * 0.01 };
        let mut held = gun_model(g, look.gun, base, gax);
        // La mano izquierda, hasta donde llegue el brazo
        while (held.left - sh_l).len() > 0.47 && held.left_axis.dot(pf) > 0.9 && (held.left - held.right).dot(pf) > 0.12 {
            held.left += -pf * 0.02;
        }
        hand_r = hand(g, held.right, held.right_axis, -pf * 0.7 - pu * 0.6 + r * 0.5, false, 1.0, &pal);
        hand_l = hand(g, held.left, held.left_axis, -pu * 0.8 - r * 0.6 - pf * 0.3, true, 1.0, &pal);
    } else {
        let sw = (walk * 0.5).sin() * 0.07;
        let (a, b) = if zombie && !dead { (at(0.17, 1.40 + sw, 0.52), at(-0.21, 1.34 - sw, 0.46)) } else { (on(0.42, 0.1, 0.12), on(-0.45, 0.28, 0.05)) };
        hand_r = hand(g, a, r, sh_r - a, false, 1.0, &pal);
        hand_l = hand(g, b, r, sh_l - b, true, 1.0, &pal);
    }
    for (sh, wrist, side) in [(sh_r, hand_r, 1.0f32), (sh_l, hand_l, -1.0)] {
        let (la, lb) = (0.29, 0.25);
        let d = wrist - sh;
        let len = d.len().clamp(0.08, la + lb - 0.01);
        let dn = d.norm();
        let a = (la * la - lb * lb + len * len) / (2.0 * len);
        let h = (la * la - a * a).max(0.0).sqrt();
        let want = -u + r * (side * 0.55);
        let bend = (want - dn * want.dot(dn)).norm();
        let elbow = sh + dn * a + bend * h;
        place(g, UPPER_ARM, sh, limb_axes(elbow - sh, f), ONE, &pal, 1.0);
        let fl = (wrist - elbow).len() / 0.25;
        place(g, FOREARM, elbow, limb_axes(wrist - elbow, f), v3(1.0, fl.clamp(0.9, 1.3), 1.0), &pal, 1.0);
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
}

const WOODS: Col = [0.62, 0.42, 0.29, 1.0];
const DARK_WOOD: Col = [0.42, 0.28, 0.20, 1.0];
const STEEL: Col = [0.20, 0.21, 0.24, 1.0];
const BLUED: Col = [0.13, 0.14, 0.17, 1.0];
const BRASS: Col = [0.70, 0.54, 0.26, 1.0];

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
    let rifle_grip = (at(0.0, -0.075, -0.10), (f * 0.75 + u * 0.45).norm());
    let pistol_grip = |y: f32, z: f32| (at(0.0, y, z), (u * 0.95 + f * 0.25).norm());

    let (tip, right, left, left_axis);
    match def.kind {
        K::Rifle | K::Sniper | K::Semi => {
            let garand = name == "M1 Garand";
            let carbine = name == "M1 Carbine";
            let bolt = def.kind != K::Semi && !garand;
            let l = if carbine { 0.80 } else { 1.0 };
            let w = if name.starts_with("Mosin") || name == "SVT-40" { [0.60, 0.36, 0.22, 1.0] } else if def.nation == na::DE { [0.52, 0.35, 0.24, 1.0] } else { WOODS };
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
                (0.46 * l, -0.062),
                (0.47 * l, -0.036),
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
                part(g, m::GUNWOOD, 0.0, &[(0.16 * l, -0.040), (0.44 * l, -0.038), (0.44 * l, -0.017), (0.18 * l, -0.014)], 0.0185, 0.008, w);
                part(g, m::GUN, 0.0, &[(-0.07, -0.046), (0.155 * l, -0.046), (0.16 * l, -0.018), (0.04, -0.016), (-0.05, -0.022)], 0.0175, 0.005, BLUED);
                for z in [0.30f32, 0.445] {
                    part(g, m::GUN, 0.0, &rect(z * l - 0.008, z * l + 0.008, -0.070, -0.015), 0.0225, 0.004, STEEL);
                }
                tube(g, -0.027, 0.44 * l, 0.70 * l, 0.0078, BLUED);
                if bolt {
                    // Cerrojo con su bola
                    g.set(m::GUN).cylinder(at(0.0, -0.026, -0.075), at(0.0, -0.026, 0.07), 0.0085, 0.0085, 14, [0.44, 0.45, 0.48, 1.0], true);
                    let (a, b) = (at(0.008, -0.028, -0.028), at(0.046, -0.052, -0.040));
                    g.cylinder(a, b, 0.0042, 0.0042, 8, [0.40, 0.41, 0.44, 1.0], false);
                    g.sphere_hi(b, v3(0.0098, 0.0098, 0.0098), [0.34, 0.35, 0.38, 1.0]);
                }
                if name == "Gewehr 43" || name == "SVT-40" || carbine || name.starts_with("Lee-Enfield") {
                    let d = if carbine { 0.155 } else { 0.130 };
                    part(g, m::GUN, 0.0, &[(0.03, -0.070), (0.045, -d), (0.100, -d - 0.004), (0.095, -0.070)], 0.0115, 0.002, STEEL);
                }
                if name.starts_with("Lee-Enfield") {
                    // Boca chata característica
                    part(g, m::GUN, 0.0, &rect(0.455, 0.505, -0.066, -0.014), 0.0205, 0.003, BLUED);
                }
                if name == "SVT-40" {
                    tube(g, -0.027, 0.66, 0.735, 0.0125, BLUED);
                }
                front(g, -0.019, 0.665 * l, name.starts_with("Lee") || carbine);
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
            tip = at(0.0, -0.026, 0.71 * l);
            right = rifle_grip;
            left = at(0.0, -0.058, 0.25 * l + 0.04);
            left_axis = f;
        }
        K::Smg | K::Support | K::Mounted => {
            let mut ly = -0.06;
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
                    ly = -0.052;
                    lz = 0.31;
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
                    ly = -0.140;
                    lz = 0.183;
                    la = u;
                    muzzle = 0.44;
                }
                "Sten" | "M3 Grease Gun" => {
                    let sten = name == "Sten";
                    let rad = if sten { 0.0185 } else { 0.024 };
                    tube(g, -0.030, -0.14, if sten { 0.24 } else { 0.16 }, rad, STEEL);
                    tube(g, -0.030, 0.16, if sten { 0.30 } else { 0.22 }, rad * 0.75, BLUED);
                    tube(g, -0.030, 0.22, 0.38, 0.0085, BLUED);
                    if sten {
                        // Cargador lateral, a la izquierda
                        g.set(m::GUN).obox(at(-0.095, -0.030, 0.13), ax, [0.075, 0.009, 0.016], BLUED);
                        g.obox(at(-0.030, -0.030, 0.13), ax, [0.016, 0.014, 0.024], STEEL);
                        ly = -0.055;
                        lz = 0.24;
                    } else {
                        part(g, m::GUN, 0.0, &rect(0.075, 0.112, -0.235, -0.045), 0.012, 0.002, BLUED);
                        ly = -0.130;
                        lz = 0.094;
                        la = u;
                    }
                    part(g, m::GUN, 0.0, &[(-0.055, -0.045), (0.05, -0.045), (0.05, -0.062), (-0.055, -0.066)], 0.012, 0.002, STEEL);
                    grip(g, -0.035, -0.062, STEEL);
                    for y in [-0.045f32, -0.11] {
                        g.set(m::GUN).cylinder(at(0.0, y, -0.13), at(0.0, y - 0.01, -0.35), 0.005, 0.005, 6, STEEL, false);
                    }
                    part(g, m::GUN, 0.0, &rect(-0.355, -0.345, -0.145, -0.035), 0.015, 0.002, STEEL);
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
                    ly = -0.125;
                    lz = 0.13;
                    la = r;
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
                            part(g, m::GUN, -0.016, &[(0.055, -0.020), (0.105, -0.020), (0.125, 0.06), (0.155, 0.125), (0.110, 0.135), (0.078, 0.06)], 0.011, 0.002, BLUED);
                        }
                        _ => {
                            g.set(m::GUN).cylinder(at(0.0, -0.016, 0.10), at(0.0, -0.002, 0.10), 0.105, 0.105, 24, BLUED, true);
                            g.cylinder(at(0.0, -0.002, 0.10), at(0.0, 0.002, 0.10), 0.032, 0.032, 14, STEEL, true);
                        }
                    }
                    tube(g, -0.030, 0.19, 0.67, 0.0105, BLUED);
                    tube(g, -0.052, 0.19, 0.55, 0.0075, STEEL);
                    if name == "Bren" || name == "DP-28" {
                        g.set(m::GUN).cylinder(at(0.0, -0.030, 0.67), at(0.0, -0.030, 0.72), 0.0105, 0.018, 12, STEEL, true);
                    }
                    for s in [-1.0f32, 1.0] {
                        // Bípode plegado
                        g.set(m::GUN).cylinder(at(s * 0.012, -0.050, 0.60), at(s * 0.024, -0.082, 0.36), 0.0052, 0.0052, 6, STEEL, false);
                    }
                    if name == "DP-28" {
                        notch(g, -0.014, -0.05);
                    } else {
                        ring(g, -0.07);
                        g.obox(at(0.0, -0.012, -0.07), ax, [0.010, 0.007, 0.005], STEEL);
                    }
                    front(g, -0.018, 0.63, true);
                    guard(g, 0.018, -0.066);
                    lz = 0.30;
                    ly = -0.070;
                    muzzle = 0.73;
                }
                _ => {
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
                    return Held { tip, right: rg.0, right_axis: rg.1, left: at(-0.038, -0.090, -0.19), left_axis: u };
                }
            }
            tip = at(0.0, -0.030, muzzle);
            right = rg;
            left = at(0.0, ly, lz);
            left_axis = la;
        }
        K::Pistol | K::Melee => {
            let luger = name.starts_with("Luger");
            let len = if name == "Webley" { 0.18 } else { 0.155 };
            // Corredera, armazón y empuñadura
            if luger || name.starts_with("Walther") {
                tube(g, -0.013, 0.03, len, 0.0065, BLUED);
                part(g, m::GUN, 0.0, &[(-0.055, -0.030), (0.075, -0.030), (0.070, -0.006), (-0.045, -0.004)], 0.0115, 0.003, STEEL);
                if luger {
                    for s in [-1.0f32, 1.0] {
                        g.set(m::GUN).cylinder(at(s * 0.010, -0.004, -0.022), at(s * 0.019, -0.004, -0.022), 0.011, 0.011, 12, BLUED, true);
                    }
                }
            } else if name == "Webley" {
                part(g, m::GUN, 0.0, &[(0.02, -0.032), (len, -0.026), (len, -0.006), (0.02, -0.005)], 0.0085, 0.002, BLUED);
                g.set(m::GUN).cylinder(at(0.0, -0.022, -0.028), at(0.0, -0.022, 0.022), 0.0205, 0.0205, 6, STEEL, true);
                part(g, m::GUN, 0.0, &[(-0.055, -0.05), (0.03, -0.05), (0.03, -0.040), (-0.03, -0.005), (-0.055, -0.010)], 0.008, 0.002, BLUED);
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
            part(g, m::GUNWOOD, 0.0, &[(-0.012, -0.032), (-0.012 - slant, -0.125), (-0.052 - slant, -0.118), (-0.055, -0.030)], 0.0135, 0.005, DARK_WOOD);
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
    Held { tip, right: right.0, right_axis: right.1, left, left_axis }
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
        K::Pistol | K::Melee => (v3(0.12, -0.115, 0.46), v3(0.0, 0.0, 0.50)),
        _ => (v3(0.125, -0.118, 0.29), v3(0.0, 0.0, 0.25)),
    };
    let mut off = hip.lerp(aim, ads);
    // Culatazo: el arma sale hacia delante y a la izquierda
    let mk = (v.melee * PI).sin();
    off.z += mk * 0.25;
    off.x -= mk * 0.12;
    off.y += mk * 0.04;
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
    let f = (fwd * (yaw.cos() * pitch.cos()) + right * (yaw.sin() * pitch.cos()) + up * pitch.sin()).norm();
    let r0 = f.cross(up).norm();
    let u0 = r0.cross(f).norm();
    let roll = -0.10 * (1.0 - ads) * (kind != K::Mounted) as i32 as f32;
    let (r, u) = ((r0 * roll.cos() + u0 * roll.sin()).norm(), (u0 * roll.cos() - r0 * roll.sin()).norm());
    let base = eye + right * off.x + up * off.y + fwd * off.z;
    let held = gun_model(g, v.gun, base, [r, u, f]);
    let pal = palette(v.nation);
    let two = kind == K::Mounted;
    let wr = hand(g, held.right, held.right_axis, -f * 0.75 - u * 0.55 + r * 0.45, false, 1.0, &pal);
    let wl = hand(g, held.left, held.left_axis, if two { -f * 0.75 - u * 0.55 - r * 0.45 } else { -f * 0.55 - u * 0.75 - r * 0.55 }, true, 1.0, &pal);
    // Antebrazos hasta fuera del encuadre
    // (con pistola, los brazos bajan más para no tapar la vista)
    let low = if matches!(kind, K::Pistol | K::Melee) { 0.30 } else { 0.0 };
    for (w, to) in [(wr, eye + right * 0.27 - up * (0.42 + low) - fwd * (0.12 - low)), (wl, eye - right * 0.24 - up * (0.42 + low) + fwd * (0.05 + low))] {
        let d = (to - w).norm();
        let elbow = w + d * 0.27;
        place(g, FOREARM, elbow, limb_axes(w - elbow, up), v3(1.12, 1.12, 1.12), &pal, 1.0);
        place(g, UPPER_ARM, elbow, limb_axes(d, up), v3(1.0, 1.3, 1.0), &pal, 1.0);
    }
    held.tip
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
        assert_eq!(pieces().len(), HAND + 1);
        let mut g = Geo::new();
        for idx in 0..crate::sim::GUNS.len() as u8 {
            for nation in [na::US, na::UK, na::RU, na::DE, na::ZOMBIE] {
                g.clear();
                let look = SoldierLook { nation, gun: idx, crouch: 0.5, pitch: 0.3, has_flag: None };
                soldier(&mut g, V3::ZERO, 0.4, None, 1.0, 1.0, &look);
                for v in &g.v {
                    assert!(v.p.len().is_finite() && v.p.len() < 3.0, "arma {idx}: vértice en {:?}", v.p);
                    assert!((v.n.len() - 1.0).abs() < 0.15, "arma {idx}: normal {:?}", v.n);
                }
            }
        }
    }
}
