//! Dibujo de lo propio de Rostov, El Alamein, Leningrado, Villers-Bocage y el Rin:
//! barcos, hielo, tiendas, torres, fachadas de entramado y el horizonte de cada sitio.

use super::*;
use crate::{leningrado, rin, rostov, villers};

/// Casco con la proa hacia +X: planta redondeada que se abre hacia arriba y cubierta de tablas.
pub(super) fn hull(g: &mut Geo, c: V3, l: f32, b: f32, h: f32, col: [f32; 3]) {
    // Media manga en cada punto del largo, de popa a proa
    let half = |t: f32| if t < 0.12 { 0.72 + 0.28 * (t / 0.12) } else if t < 0.62 { 1.0 } else { (1.0 - ((t - 0.62) / 0.38).powf(1.9)).max(0.0) };
    const N: usize = 28;
    let at = |i: usize, s: f32, y: f32, f: f32| {
        let t = i as f32 / N as f32;
        // La proa se lanza hacia fuera por arriba
        let rake = if t > 0.8 { (t - 0.8) * 5.0 * 0.05 * l * (y / h - 1.0) } else { 0.0 };
        c + v3(-l + 2.0 * l * t + rake, y, s * b * half(t) * f)
    };
    let big = l > 10.0;
    let paint = [col[0], col[1], col[2], 1.0];
    let dark = shade(paint, 0.62);
    // Franjas: obra viva, línea clara y obra muerta
    let bands: &[(f32, f32, f32, f32, Col)] = if big { &[(0.0, 0.42, 0.84, 0.94, dark), (0.42, 0.50, 0.94, 0.95, [0.86, 0.82, 0.72, 1.0]), (0.50, 1.0, 0.95, 1.0, [0.17, 0.18, 0.20, 1.0])] } else { &[(0.0, 0.8, 0.66, 0.96, paint), (0.8, 1.0, 0.96, 1.02, dark)] };
    for s in [-1.0f32, 1.0] {
        for &(y0, y1, f0, f1, col) in bands {
            g.set(if big { m::METAL } else { m::PLAIN });
            g.next_id();
            g.auto = false;
            for i in 0..N {
                let q = [at(i, s, y0 * h, f0), at(i + 1, s, y0 * h, f0), at(i + 1, s, y1 * h, f1), at(i, s, y1 * h, f1)];
                let n = (q[1] - q[0]).cross(q[3] - q[0]).norm();
                let n = if n.z * s < 0.0 { -n } else { n };
                g.quad_n(q, n, col);
                if !big {
                    // Por dentro también se ve
                    g.quad_n(q, -n, shade(col, 0.7));
                }
            }
            g.auto = true;
        }
    }
    // Espejo de popa
    g.set(if big { m::METAL } else { m::PLAIN });
    let stern = [at(0, -1.0, 0.0, 0.84), at(0, 1.0, 0.0, 0.84), at(0, 1.0, h, 1.0), at(0, -1.0, h, 1.0)];
    g.quad_n(stern, -V3::X, if big { [0.17, 0.18, 0.20, 1.0] } else { paint });
    // Cubierta, o el fondo y las bancadas en una barca
    let y = if big { h - 0.02 } else { h * 0.38 };
    g.set(m::WOOD);
    g.next_id();
    g.auto = false;
    for i in 0..N {
        g.quad_n([at(i, -1.0, y, 0.98), at(i, 1.0, y, 0.98), at(i + 1, 1.0, y, 0.98), at(i + 1, -1.0, y, 0.98)], V3::UP, [0.78, 0.68, 0.56, 1.0]);
    }
    g.auto = true;
    if big {
        // Borda de la proa y el ancla
        g.set(m::PLAIN);
        for s in [-1.0f32, 1.0] {
            for i in N * 85 / 100..N {
                let q = [at(i, s, h, 1.0), at(i + 1, s, h, 1.0), at(i + 1, s, h + 0.7, 1.0), at(i, s, h + 0.7, 1.0)];
                for n in [V3::Z * s, -V3::Z * s] {
                    g.quad_n(q, n, [0.72, 0.70, 0.66, 1.0]);
                }
            }
            let a = at(N * 86 / 100, s, h * 0.62, 1.0) + V3::Z * (0.1 * s);
            g.set(m::METAL).cylinder(a, a - V3::UP * 0.9, 0.07, 0.07, 6, DARK, true);
            g.cylinder(a - V3::UP * 0.8 - V3::X * 0.4, a - V3::UP * 0.8 + V3::X * 0.4, 0.07, 0.07, 6, DARK, true);
            g.set(m::PLAIN);
        }
    } else {
        for x in [-0.35f32, 0.25] {
            g.set(m::WOOD).aabb(&Aabb::new(c + v3(l * x - 0.14, h * 0.7, -b * 0.92), c + v3(l * x + 0.14, h * 0.76, b * 0.92)), [0.70, 0.58, 0.46, 1.0]);
        }
    }
}

/// Tienda de campaña: dos faldones de lona, el palo y los vientos.
pub(super) fn tent(g: &mut Geo, c: V3, hw: f32, h: f32, l: f32, col: [f32; 3]) {
    let col = [col[0], col[1], col[2], 1.0];
    for s in [-1.0f32, 1.0] {
        let n = v3(h * s, hw, 0.0).norm();
        for (d, k) in [(1.0f32, 1.0f32), (-1.0, 0.62)] {
            g.set(m::CLOTH).quad_grid(c + v3(hw * s, 0.0, -l) + n * (0.012 * d), V3::Z * (2.0 * l), v3(-hw * s, h, 0.0), n * d, shade(col, k), 6, 4);
        }
        // Puertas recogidas
        for z in [-l, l] {
            let (a, b) = (c + v3(hw * s, 0.0, z), c + v3(0.0, h, z));
            let m = a.lerp(b, 0.45) - V3::X * (0.25 * s);
            for d in [-1.0f32, 1.0] {
                g.set(m::CLOTH).tri(a + V3::Z * (0.01 * d), m + V3::Z * (0.01 * d), b + V3::Z * (0.01 * d), V3::Z * d, shade(col, 0.9));
            }
            g.set(m::PLAIN).cylinder(c + v3(hw * 0.5 * s, h * 0.5, z), c + v3((hw + 0.9) * s, 0.0, z + 0.5 * z.signum()), 0.012, 0.012, 4, [0.80, 0.74, 0.60, 1.0], false);
        }
    }
    for z in [-l, l] {
        g.set(m::WOOD).cylinder(c + v3(0.0, 0.0, z), c + v3(0.0, h + 0.15, z), 0.04, 0.04, 6, [0.6, 0.5, 0.4, 1.0], true);
    }
}

/// Torre redonda con capirote de teja.
pub(super) fn spire(g: &mut Geo, c: V3, r: f32, h: f32, top: f32) {
    g.set(m::STONE).cylinder(c, c + V3::UP * h, r * 1.04, r, 20, WHITE, false);
    g.set(m::ASHLAR).cylinder(c + V3::UP * (h - 0.35), c + V3::UP * h, r + 0.16, r + 0.2, 20, TRIM, true);
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + 0.4;
        let n = v3(a.cos(), 0.0, a.sin());
        for y in [3.0f32, 6.4] {
            g.set(m::PLAIN).obox(c + n * (r + 0.01) + V3::UP * y, [side_of(n), V3::UP, n], [0.11, 0.55, 0.05], DARK);
        }
    }
    g.set(m::ROOF).cylinder(c + V3::UP * (h - 0.05), c + V3::UP * (h + top), r + 0.42, 0.05, 20, WHITE, true);
    g.set(m::METAL).cylinder(c + V3::UP * (h + top - 0.1), c + V3::UP * (h + top + 0.9), 0.05, 0.02, 6, DARK, false);
}

/// Pila de un puente volado, con los hierros al aire.
pub(super) fn pier(g: &mut Geo, b: &Aabb) {
    g.set(m::ASHLAR).aabb_sub(b, WHITE, 1.4, &Default::default(), &[]);
    let c = b.center();
    g.aabb(&Aabb::new(v3(b.min.x - 0.3, b.max.y - 0.5, b.min.z - 0.3), v3(b.max.x + 0.3, b.max.y, b.max.z + 0.3)), TRIM);
    for k in 0..5 {
        let p = v3(c.x + (hash3(b.min + V3::X * k as f32) - 0.5) * 2.4, b.max.y, c.z - 2.2 + 1.1 * k as f32);
        g.set(m::METAL).cylinder(p, p + v3(1.2 * (k as f32 - 2.0) * 0.4, 1.4, 0.3), 0.05, 0.04, 5, [0.42, 0.28, 0.22, 1.0], false);
    }
}

/// Vigas a la vista de una fachada de entramado: carreras, pies derechos, aspas y hastial.
pub(super) fn timbers(g: &mut Geo, h: &House, side: Side, a0: f32) {
    let n = side.normal();
    let r = side_of(n);
    let (lo, hi) = if side.along_x() { (h.x0, h.x1) } else { (h.z0, h.z1) };
    // Castaño, casi negro o rojo de buey
    let col = [[0.36, 0.24, 0.16], [0.24, 0.18, 0.16], [0.46, 0.22, 0.16]][(h.seed / 13 % 3) as usize];
    let col = [col[0], col[1], col[2], 1.0];
    let sg = if r.dot(if side.along_x() { V3::X } else { V3::Z }) > 0.0 { 1.0 } else { -1.0 };
    let mut beam = |(q0, y0): (f32, f32), (q1, y1): (f32, f32), w: f32| {
        let (dq, dy) = (q1 - q0, y1 - y0);
        let l = dq.hypot(dy);
        if l > 0.05 {
            let u = r * (dq / l * sg) + V3::UP * (dy / l);
            g.set(m::GUNWOOD).obox(h.at(side, (q0 + q1) * 0.5, (y0 + y1) * 0.5, 0.035), [n.cross(u), u, n], [w, l * 0.5, 0.05], col);
        }
    };
    let bays = h.bays(side);
    let step = (hi - lo) / bays.len() as f32;
    // La planta baja es de obra, salvo en las de un piso
    let first = if h.floors > 1 { 1 } else { 0 };
    for f in first..h.floors {
        let (y0, y1) = (f as f32 * FLOOR_H + 0.12, (f + 1) as f32 * FLOOR_H - 0.02);
        beam((lo, y0), (hi, y0), 0.13);
        beam((lo, y1), (hi, y1), 0.10);
        for q in [lo + 0.1, hi - 0.1] {
            beam((q, y0), (q, y1), 0.12);
        }
        for (k, &(q, door)) in bays.iter().enumerate() {
            let q = a0 + q;
            let door = door && f == 0;
            for s in [-1.0f32, 1.0] {
                let e = q + s * (WIN_W * 0.5 + 0.26);
                beam((e, y0), (e, y1), 0.09);
                // Entre ventanas, aspas y tornapuntas alternas
                let far = (q + s * step * 0.5).clamp(lo + 0.2, hi - 0.2);
                if (far - e).abs() > 0.45 {
                    if (k + f as usize) % 2 == 0 {
                        beam((e, y0 + 0.1), (far, y1 - 0.1), 0.075);
                    }
                    beam((e, y0 + 1.0), (far, y0 + 1.0), 0.07);
                }
            }
            if !door {
                let sill = f as f32 * FLOOR_H + WIN_Y0[(f > 0) as usize];
                // Bajo la ventana, una cruz de San Andrés
                if f > 0 {
                    beam((q - WIN_W * 0.5 - 0.2, y0 + 0.08), (q + WIN_W * 0.5 + 0.2, sill - 0.12), 0.055);
                    beam((q + WIN_W * 0.5 + 0.2, y0 + 0.08), (q - WIN_W * 0.5 - 0.2, sill - 0.12), 0.055);
                }
            }
        }
    }
    // Hastial
    if side.along_x() != h.ridge_x() {
        let (y, rise, mid, half) = (h.eaves(), h.rise(), (lo + hi) * 0.5, (hi - lo) * 0.5);
        let under = |q: f32| y + rise * (1.0 - (q - mid).abs() / half) - 0.1;
        beam((lo, y), (hi, y), 0.13);
        for t in [0.36f32, 0.68] {
            let w = half * (1.0 - t) - 0.1;
            beam((mid - w, y + rise * t), (mid + w, y + rise * t), 0.09);
        }
        let posts = (half * 2.0 / 1.25) as i32;
        for k in 1..posts {
            let q = lerp(lo, hi, k as f32 / posts as f32);
            beam((q, y), (q, under(q)), 0.075);
        }
        for s in [-1.0f32, 1.0] {
            beam((mid + s * half * 0.62, y + 0.1), (mid + s * half * 0.2, y + rise * 0.36), 0.075);
            // Filos del tejado
            beam((mid + s * half, y), (mid, y + rise - 0.05), 0.11);
        }
        for (dq, t) in [(-0.95f32, 0.12f32), (0.95, 0.12), (0.0, 0.42)] {
            let c = h.at(side, mid + dq, y + rise * t + 0.6, 0.09);
            g.set(m::GUNWOOD).obox(c, [r, V3::UP, n], [0.46, 0.6, 0.02], col);
            g.set(m::CARD).card(c + n * 0.03, r * 0.38, V3::UP * 0.52, n, WINDOW[0], WHITE);
        }
    }
}

/// Fachada de Leningrado: zócalo, pilastras y frontones blancos sobre el color.
pub(super) fn neva(g: &mut Geo, h: &House, side: Side, a0: f32) {
    let n = side.normal();
    let ax = [side_of(n), V3::UP, n];
    let (lo, hi) = if side.along_x() { (h.x0, h.x1) } else { (h.z0, h.z1) };
    let (mid, half, eaves) = ((lo + hi) * 0.5, (hi - lo) * 0.5, h.eaves());
    let bays = h.bays(side);
    let step = (hi - lo) / bays.len() as f32;
    g.set(m::PLAIN);
    let white = [0.94, 0.93, 0.89, 1.0];
    for k in 1..bays.len() {
        let q = lo + step * k as f32;
        let (a, b) = (FLOOR_H + 0.15, eaves - 0.3);
        g.obox(h.at(side, q, (a + b) * 0.5, 0.05), ax, [0.17, (b - a) * 0.5, 0.06], white);
        g.obox(h.at(side, q, b - 0.1, 0.07), ax, [0.26, 0.1, 0.08], white);
        g.obox(h.at(side, q, a + 0.1, 0.07), ax, [0.24, 0.12, 0.08], white);
    }
    g.obox(h.at(side, mid, eaves - 0.08, 0.2), ax, [half + 0.22, 0.09, 0.22], white);
    g.obox(h.at(side, mid, FLOOR_H + 0.05, 0.08), ax, [half + 0.06, 0.12, 0.1], white);
    // Frontoncillos sobre las ventanas del principal
    for &(q, _) in &bays {
        let (q, y) = (a0 + q, FLOOR_H + WIN_Y1 + 0.32);
        g.obox(h.at(side, q, y, 0.1), ax, [WIN_W * 0.5 + 0.3, 0.05, 0.12], white);
        let p = |d: f32, u: f32| h.at(side, q + d, y + u, 0.12);
        g.tri(p(-WIN_W * 0.5 - 0.3, 0.05), p(WIN_W * 0.5 + 0.3, 0.05), p(0.0, 0.38), n, white);
    }
}

/// Adoquín y hierba de los mapas de esta tanda; `None`, si el mapa no es de ella.
pub(super) fn mix(w: &World, x: f32, z: f32) -> Option<(f32, f32)> {
    let n = noise2(x * 0.22 + 5.0, z * 0.22) - 0.5;
    let edge = |[x0, x1, z0, z1]: [f32; 4]| (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
    let indoors = w.props.iter().any(|p| matches!(p, Prop::House(h) | Prop::Nave(h) if x > h.x0 && x < h.x1 && z > h.z0 && z < h.z1));
    Some(match w.map_id {
        ROSTOV => {
            // Los muelles están barridos; lo demás, nieve pisada
            let quay = (4.5 - (z.abs() - 16.0).abs()).clamp(0.0, 1.0);
            let snow = if indoors { 0.0 } else { (0.98 + 1.4 * n - 0.42 * quay).clamp(0.0, 1.0) };
            ((1.0 - snow) * if indoors { 0.8 } else { 0.9 }, snow)
        }
        ALAMEIN => (0.0, 0.0),
        LENINGRAD => {
            let yard = leningrado::YARDS.iter().flat_map(|&r| [r, tunez::turn(r)]).map(|r| edge(r) * 0.6 + 0.4 + 2.0 * n).fold(-1.0, f32::max).clamp(0.0, 1.0);
            if indoors { (0.0, 0.0) } else { ((1.0 - yard) * (1.12 - 0.5 * noise2(x * 0.1, z * 0.1 + 9.0)).clamp(0.0, 1.0), yard * (0.5 + 1.2 * n).clamp(0.0, 1.0)) }
        }
        VILLERS => {
            let street = (villers::STREET + 0.4 - x.abs()).max(edge(villers::SQUARE)) * 0.6 + 0.4 + 1.4 * n;
            let alley = villers::ALLEYS.iter().map(|a| 1.5 - (z - a).abs()).fold(-9.0, f32::max).min(25.0 - x.abs());
            let yards = (3.6 - (x.abs() - 20.4).abs()).min(57.0 - z.abs());
            let bare = street.max(alley + 0.4 + 2.0 * n).max(yards * 0.5 + 2.0 * n).clamp(0.0, 1.0);
            if indoors { (0.0, 0.0) } else { (street.clamp(0.0, 1.0), 1.0 - bare) }
        }
        RHINE => {
            // Empedrado de muralla a río; fuera, tierra de viña y hierba
            let town = ((x - rin::RAMPART) * 0.5 + 0.6 + 1.4 * n).clamp(0.0, 1.0);
            let green = ((noise2(x * 0.09 + 30.0, z * 0.09) - 0.62) * 5.0).clamp(0.0, 0.8);
            let vine = w.props.iter().map(|p| if let Prop::Vines(b) = p { (b.min.x - x).max(x - b.max.x).max(b.min.z - z).max(z - b.max.z) } else { f32::MAX }).fold(f32::MAX, f32::min);
            let outside = (1.0 - town) * (1.0 - ((0.8 + n - vine) * 1.4).clamp(0.0, 1.0));
            if indoors { (0.0, 0.0) } else { (town * (1.0 - green), outside.max(town * green)) }
        }
        _ => return None,
    })
}

/// Hielo o agua en lo hondo de los mapas que lo tienen.
pub(super) fn wet(g: &mut Geo, w: &World) {
    if w.map_id == ROSTOV {
        // Hielo: azul verdoso, con manchas de nieve y grietas
        g.set(m::WATER);
        g.next_id();
        g.auto = false;
        let y = rostov::ICE + 0.012;
        let d = rostov::DOCK as i32;
        let base = g.v.len() as u32;
        for j in -d * 2..=d * 2 {
            for i in -128..=128i32 {
                let (x, z) = (i as f32 * 0.5, j as f32 * 0.5);
                let k = ((noise2(x * 0.16 + 3.0, z * 0.24) - 0.40) * 7.0).clamp(0.0, 1.0);
                let c = |a: f32, b: f32| lerp(a, b, k);
                g.push(v3(x, y, z), V3::UP, [c(0.16, 0.95), c(0.42, 0.94), c(0.58, 0.95), 1.0]);
            }
        }
        let wn = 257u32;
        for j in 0..(4 * d) as u32 {
            for i in 0..256u32 {
                let a = base + j * wn + i;
                g.i.extend_from_slice(&[a, a + wn + 1, a + 1, a, a + wn, a + wn + 1]);
            }
        }
        for k in 0..46 {
            let h = |q: f32| hash3(v3(k as f32, q, 9.0));
            let mut p = v3(-62.0 + 124.0 * h(1.0), y + 0.006, -11.0 + 22.0 * h(2.0));
            let mut a = h(3.0) * TAU;
            for s in 0..5 {
                let q = p + v3(a.cos(), 0.0, a.sin()) * (0.6 + 1.2 * h(4.0 + s as f32));
                if q.z.abs() < rostov::DOCK - 0.6 && q.x.abs() < 63.0 {
                    let e = (q - p).norm().cross(V3::UP) * (0.03 * (1.0 - 0.15 * s as f32));
                    g.quad_n([p - e, p + e, q + e, q - e], V3::UP, [0.84, 0.93, 0.97, 1.0]);
                }
                p = q;
                a += (h(10.0 + s as f32) - 0.5) * 1.5;
            }
        }
        g.auto = true;
    }
    if w.map_id == RHINE {
        // La contrahuella de arriba: sin ella, desde el agua se veía por debajo del suelo
        g.set(m::STONE).aabb_sub(&Aabb::new(v3(rin::BANK - 0.3, -0.3, -64.0), v3(rin::BANK + 0.01, -0.01, 64.0)), WHITE, 6.0, &Default::default(), &[]);
        g.set(m::WATER).quad_grid(v3(rin::BANK, rin::WATER, -420.0), V3::X * 200.0, V3::Z * 840.0, V3::UP, [0.14, 0.34, 0.42, 1.0], 50, 210);
    }
}

/// El horizonte de los mapas de esta tanda. Devuelve si ya está puesto el suelo de lejos.
pub(super) fn beyond(g: &mut Geo, w: &World, rng: &mut Rng) -> bool {
    if w.map_id != RHINE {
        return false;
    }
    g.set(m::GROUND);
    g.id = 0.42;
    let (far, bank, other) = (1500.0, rin::BANK, rin::BANK + 190.0);
    for (x0, x1, z0, z1) in [(-far, bank, 76.0, far), (-far, bank, -far, -76.0), (-far, -76.0, -76.0, 76.0), (other, far, -far, far)] {
        g.quad_grid(v3(x0, -0.05, z0), V3::X * (x1 - x0), V3::Z * (z1 - z0), V3::UP, [0.0, 1.0, 1.0, 0.42], 8, 8);
    }
    for (x, z0, z1) in [(bank - 0.6, 64.0, 420.0), (bank - 0.6, -420.0, -64.0), (other - 0.2, -420.0, 420.0)] {
        g.set(m::STONE).aabb_sub(&Aabb::new(v3(x, rin::BED, z0), v3(x + 0.8, 0.12, z1)), WHITE, 6.0, &Default::default(), &[]);
    }
    // Laderas a los dos lados del valle, y un castillo en ruinas en la de enfrente
    for k in 0..30 {
        let z = -900.0 + k as f32 * 62.0;
        for (x, s) in [(520.0f32, 1.0f32), (-420.0, -1.0)] {
            let h = 74.0 + 34.0 * (k as f32 * 0.9 + s).sin() + rng.range(0.0, 18.0);
            g.set(m::LEAVES).sphere_hi(v3(x + 40.0 * (k as f32 * 1.7).cos(), -14.0, z), v3(150.0, h, 130.0), shade([0.34, 0.50, 0.36, 1.0], rng.range(0.86, 1.08)));
        }
    }
    let c = v3(430.0, 62.0, -60.0);
    for (dx, dz, r, h) in [(0.0f32, 0.0f32, 7.0f32, 34.0f32), (6.0, 26.0, 5.0, 22.0), (4.0, -22.0, 5.0, 20.0)] {
        g.set(m::STONE).cylinder(c + v3(dx, -20.0, dz), c + v3(dx, h, dz), r, r * 0.95, 14, WHITE, true);
    }
    g.aabb(&Aabb::new(c + v3(-3.0, -20.0, -22.0), c + v3(5.0, 12.0, 26.0)), WHITE);
    for _ in 0..34 {
        // El pueblo de la otra orilla
        let (z, d) = (rng.range(-190.0, 210.0), rng.range(8.0, 60.0));
        let (hw, hd) = (rng.range(4.0, 6.5), rng.range(4.0, 6.0));
        let h = House { x0: other + d - hw, x1: other + d + hw, z0: z - hd, z1: z + hd, floors: 2 + rng.index(2) as u8, kind: Kind::Backdrop, doors: vec![Side::W], mat: Mat::Plaster, seed: 8 << 32 | rng.index(900) as u64, tall: 0.0 };
        g.set(m::PLASTER).aabb(&Aabb::new(v3(h.x0, 0.0, h.z0), v3(h.x1, h.eaves(), h.z1)), house_tint(&h));
        roof(g, &h, rng);
        let (a0, _, _) = h.wall_line(Side::W);
        timbers(g, &h, Side::W, a0);
    }
    tower(g, &Aabb::new(v3(other + 30.0, 0.0, 28.0), v3(other + 36.0, 20.0, 34.0)), 38.0);
    for _ in 0..150 {
        let side = rng.chance(0.55);
        let (x, z) = if side { (other + rng.range(6.0, 130.0), rng.range(-330.0, 330.0)) } else { (rng.range(-240.0, -78.0), rng.range(-240.0, 240.0)) };
        tree(g, v3(x, -0.2, z), rng.range(1.2, 2.0), false, [0.72, 0.80, 0.42], BARK, rng);
    }
    // Más pueblo río arriba y río abajo
    for _ in 0..40 {
        let s = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let (x, z) = (rng.range(-30.0, 38.0), s * rng.range(86.0, 170.0));
        let (hw, hd) = (rng.range(4.0, 6.5), rng.range(4.0, 6.0));
        let h = House { x0: x - hw, x1: x + hw, z0: z - hd, z1: z + hd, floors: 2, kind: Kind::Backdrop, doors: vec![], mat: Mat::Plaster, seed: 8 << 32 | rng.index(900) as u64, tall: 0.0 };
        g.set(m::PLASTER).aabb(&Aabb::new(v3(h.x0, 0.0, h.z0), v3(h.x1, h.eaves(), h.z1)), house_tint(&h));
        roof(g, &h, rng);
    }
    true
}
