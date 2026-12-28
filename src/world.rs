//! Los mapas (Carentan, aquí; la granja, en `granja.rs`; Túnez, en `tunez.rs`;
//! Sainte-Mère-Église, en `sainte_mere.rs`; Stalingrado, en `estacion.rs`;
//! Brécourt, en `brecourt.rs`; Borgoña, en `borgona.rs`; Barañáin, en `lago.rs`; Pamplona, en `pamplona.rs`; Rostov, El Alamein, Leningrado,
//! Villers-Bocage y el Rin, en `rostov.rs`, `alamein.rs`, `leningrado.rs`, `villers.rs` y `rin.rs`), hechos de cajas alineadas a los ejes,
//! con colisiones, trazado de rayos y línea de visión.

use crate::math::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Aabb {
    pub fn new(a: V3, b: V3) -> Aabb {
        Aabb {
            min: v3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: v3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }
    pub fn cs(center: V3, size: V3) -> Aabb {
        let h = size * 0.5;
        Aabb {
            min: center - h,
            max: center + h,
        }
    }
    pub fn center(&self) -> V3 {
        (self.min + self.max) * 0.5
    }
    pub fn size(&self) -> V3 {
        self.max - self.min
    }
    pub fn overlaps(&self, o: &Aabb) -> bool {
        self.min.x < o.max.x
            && self.max.x > o.min.x
            && self.min.y < o.max.y
            && self.max.y > o.min.y
            && self.min.z < o.max.z
            && self.max.z > o.min.z
    }
    pub fn contains(&self, p: V3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
    /// Metros del tramo de `a` a `b` que caen dentro de la caja.
    pub fn span(&self, a: V3, b: V3) -> f32 {
        let d = b - a;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for k in 0..3 {
            let (o, v, lo, hi) = (a.get(k), d.get(k), self.min.get(k), self.max.get(k));
            if v.abs() < 1e-6 {
                if o < lo || o > hi {
                    return 0.0;
                }
                continue;
            }
            let (p, q) = ((lo - o) / v, (hi - o) / v);
            t0 = t0.max(p.min(q));
            t1 = t1.min(p.max(q));
        }
        (t1 - t0).max(0.0) * d.len()
    }
    /// Intersección rayo-caja (método de las losas). Devuelve distancia y normal de entrada.
    pub fn ray(&self, o: V3, d: V3, max_t: f32) -> Option<(f32, V3)> {
        let mut tmin = 0.0f32;
        let mut tmax = max_t;
        let mut n = V3::ZERO;
        for axis in 0..3 {
            let oa = o.get(axis);
            let da = d.get(axis);
            let mn = self.min.get(axis);
            let mx = self.max.get(axis);
            if da.abs() < 1e-9 {
                if oa < mn || oa > mx {
                    return None;
                }
            } else {
                let inv = 1.0 / da;
                let mut t1 = (mn - oa) * inv;
                let mut t2 = (mx - oa) * inv;
                let mut sign = -1.0;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                    sign = 1.0;
                }
                if t1 > tmin {
                    tmin = t1;
                    n = V3::axis(axis) * sign;
                }
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }
        Some((tmin, n))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mat {
    Ground,
    /// Mampostería de piedra irregular
    Stone,
    /// Sillares de caliza
    Ashlar,
    Plaster,
    Wood,
    Sandbag,
    Hedge,
    Metal,
    Roof,
    Bark,
    Hay,
}

pub struct Block {
    pub b: Aabb,
    pub mat: Mat,
    /// Solo colisión: lo dibuja un `Prop` con una forma más bonita.
    pub hidden: bool,
    /// Muro de una casa en ruinas (se dibuja con el borde roto).
    pub ruin: bool,
}

/// Elementos que se dibujan con formas propias (no son cajas).
/// No afectan a la jugabilidad: las colisiones siguen siendo los bloques.
/// Color de las hojas de un árbol del parque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    /// Tilo, verde claro
    Lime,
    /// Frutal en flor
    Blossom,
    /// Sauce, gris plateado
    Silver,
    Dark,
    /// Abedul
    Birch,
    /// Álamo blanco
    Poplar,
    /// Sauce llorón
    Willow,
    Olive,
}

#[derive(Clone, Debug)]
pub enum Prop {
    House(House),
    /// Nave de la iglesia (solo el tejado; los muros son bloques)
    Nave(House),
    /// Torre con campanario y aguja hasta `top`
    Tower { b: Aabb, top: f32 },
    /// Bóveda bajo un puente de piedra
    Arch { x0: f32, x1: f32, z0: f32, z1: f32 },
    /// Montón de cascotes
    Rubble { c: V3, r: f32, h: f32 },
    /// Rótulo o cartel en una fachada (0 Carentan, 1-3 comercios, 4-5 carteles; de Túnez, 6 puerta, 7 celosía y 8 alfombra)
    Sign { c: V3, n: V3, kind: u8, w: f32 },
    Lamp(V3),
    Tree { pos: V3, size: f32 },
    Sandbags(Aabb),
    Hay(V3),
    Barrel(V3),
    /// Tanque destruido (centro del casco a ras de suelo; el cañón apunta a -Z).
    Tank(V3),
    /// Carro de heno (a lo largo de X).
    Cart(V3),
    /// Seto de bocage: talud de tierra y maleza encima
    Hedge(Aabb),
    /// Almiar: pajar redondo al aire libre
    Stack { c: V3, r: f32, h: f32 },
    /// Caja de color liso: telas, vigas y marcos pintados
    Cloth { b: Aabb, col: [f32; 3] },
    /// Tinaja de barro
    Jar(V3),
    Palm { pos: V3, h: f32 },
    /// Media esfera encalada
    Dome { c: V3, r: f32 },
    /// Bóveda de cañón de `a` a `b`
    Vault { a: V3, b: V3, r: f32 },
    /// Paracaídas caído: tendido, o colgando de una pared que mira a `out`
    Chute { c: V3, out: V3, r: f32, green: bool },
    /// Planeador de asalto, con el morro hacia `dir` en X
    Glider { c: V3, dir: f32 },
    /// Vagón o locomotora sobre la vía (a lo largo de X)
    Car { c: V3, kind: Car },
    Rails { x0: f32, x1: f32, z: f32 },
    WaterTower(V3),
    /// Obús de campaña, con el tubo hacia -Z
    Howitzer(V3),
    /// Tonel tumbado
    Cask { c: V3, r: f32, along_x: bool },
    /// Hilera de cepas emparradas
    Vines(Aabb),
    /// Cabaña redonda de piedra
    Hut(V3),
    /// Pato, a flote
    Duck(V3),
    /// Árbol frondoso de otro color
    Leafy { pos: V3, size: f32, tone: Tone },
    /// Conífera de `h` metros; `slim`, ciprés
    Conifer { pos: V3, h: f32, slim: bool },
    /// Fachada del Ayuntamiento de Pamplona, mirando a -Z
    TownHall(Aabb),
    /// Quiosco de música
    Kiosk(V3),
    Bullring { c: V3, r: f32 },
    /// Barra redonda de `a` a `b`: troncos, cuerdas, postes y rejas
    Rod { a: V3, b: V3, r: [f32; 2], col: [f32; 3] },
    /// Montículo de césped (se pisa por escalones escondidos)
    Mound { c: V3, r: f32, h: f32 },
    /// Bomba de agua de hierro
    Pump(V3),
    /// Casco de barco a lo largo de X, con la proa hacia +X: medio largo, medio ancho y alto
    Hull { c: V3, l: f32, b: f32, h: f32, col: [f32; 3] },
    /// Tienda de campaña a lo largo de Z: medio ancho, alto y medio largo
    Tent { c: V3, hw: f32, h: f32, l: f32, col: [f32; 3] },
    /// Torre redonda: radio, alto del muro y del capirote
    Spire { c: V3, r: f32, h: f32, top: f32 },
    /// Pila suelta de un puente volado
    Pier(Aabb),
    /// Vidriera: rectángulo de `a` a `b` en el plano del muro, mirando a `n`.
    Glass { a: V3, b: V3, n: V3 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Car {
    /// De mercancías, cerrado
    Closed,
    /// Con las puertas abiertas: se cruza por dentro
    Open,
    /// Plataforma
    Flat,
    /// Cisterna
    Tank,
    /// Locomotora, con la chimenea hacia `-dir` en X
    Engine(f32),
}

impl Car {
    pub fn len(self) -> f32 {
        match self {
            Car::Flat => 10.0,
            Car::Engine(_) => 12.5,
            _ => 11.0,
        }
    }
}

/// Orientación de una fachada: sur (-Z), norte (+Z), oeste (-X), este (+X).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    S,
    N,
    W,
    E,
}

pub const SIDES: [Side; 4] = [Side::S, Side::N, Side::W, Side::E];

impl Side {
    pub fn along_x(self) -> bool {
        matches!(self, Side::S | Side::N)
    }
    pub fn normal(self) -> V3 {
        match self {
            Side::S => -V3::Z,
            Side::N => V3::Z,
            Side::W => -V3::X,
            Side::E => V3::X,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Maciza: solo se ve por fuera
    Solid,
    /// Se entra en la planta baja
    Open,
    /// Se entra y se sube al primer piso
    Stairs,
    Ruin,
    /// Con porche en la fachada de su primera puerta; lo demás, macizo
    Porch,
    /// Telón de fondo, fuera del mapa
    Backdrop,
}

pub const FLOOR_H: f32 = 3.3;
pub const WALL_T: f32 = 0.4;
pub const WIN_W: f32 = 1.1;
/// Alféizar en la planta baja y en las demás
pub const WIN_Y0: [f32; 2] = [1.0, 0.75];
pub const WIN_Y1: f32 = 2.5;
pub const DOOR_W: f32 = 1.4;
pub const DOOR_H: f32 = 2.4;
/// Fondo del canal
pub const CANAL_Y: f32 = -2.4;
/// Desnivel que se sube sin saltar
pub const STEP_UP: f32 = 0.37;

/// Casa: la colisión son bloques; `geo` le pone ventanas, tejado y demás.
#[derive(Clone, Debug)]
pub struct House {
    pub x0: f32,
    pub x1: f32,
    pub z0: f32,
    pub z1: f32,
    pub floors: u8,
    pub kind: Kind,
    pub doors: Vec<Side>,
    pub mat: Mat,
    /// Los 32 bits altos son el estilo: 1, casa de Pamplona; 2, con el caballete en X; 4, adosado (5, con el caballete en X); 8, entramado de madera; 16, fachada de Leningrado
    pub seed: u64,
    /// Altura de los muros cuando no tiene pisos (iglesia, granero)
    pub tall: f32,
}

impl House {
    /// Altura del alero.
    pub fn eaves(&self) -> f32 {
        if self.floors == 0 {
            self.tall
        } else {
            self.floors as f32 * FLOOR_H + 0.25
        }
    }
    /// Adosado de Barañáin: tejado de teja a dos aguas y hastial a la calle.
    pub fn terraced(&self) -> bool {
        self.seed >> 34 & 1 != 0
    }
    /// Casa de Pamplona: revoco de color y tejado tendido, con el alero a la calle.
    pub fn basque(&self) -> bool {
        matches!(self.seed >> 32, 1..=3)
    }
    /// Casa alemana de entramado: vigas a la vista y tejado empinado.
    pub fn timbered(&self) -> bool {
        self.seed >> 35 & 1 != 0
    }
    /// Fachada pastel con molduras blancas.
    pub fn neva(&self) -> bool {
        self.seed >> 36 & 1 != 0
    }
    pub fn ridge_x(&self) -> bool {
        if self.basque() {
            return self.seed >> 33 != 0;
        }
        if self.terraced() {
            return self.seed >> 32 & 1 != 0;
        }
        self.floors != 0 && self.x1 - self.x0 >= self.z1 - self.z0
    }
    pub fn rise(&self) -> f32 {
        let span = if self.ridge_x() { self.z1 - self.z0 } else { self.x1 - self.x0 };
        if self.timbered() { (span * 0.62).min(6.6) } else if self.neva() { span * 0.2 } else if self.basque() { span * 0.17 } else { (span * 0.42).min(4.6) }
    }
    /// Inicio y fin del muro a lo largo de la fachada y su eje.
    pub fn wall_line(&self, side: Side) -> (f32, f32, f32) {
        let t = WALL_T;
        match side {
            Side::S => (self.x0, self.x1, self.z0 + t / 2.0),
            Side::N => (self.x0, self.x1, self.z1 - t / 2.0),
            Side::W => (self.z0 + t, self.z1 - t, self.x0 + t / 2.0),
            Side::E => (self.z0 + t, self.z1 - t, self.x1 - t / 2.0),
        }
    }
    /// Huecos de una fachada: (posición desde el inicio del muro, ¿es puerta?).
    pub fn bays(&self, side: Side) -> Vec<(f32, bool)> {
        let (a0, a1, _) = self.wall_line(side);
        let len = a1 - a0;
        let n = ((len / 2.7).round() as usize).max(1);
        (0..n).map(|k| ((k as f32 + 0.5) * len / n as f32, k == n / 2 && self.doors.contains(&side))).collect()
    }
    /// Punto de una fachada: `q` a lo largo, altura y distancia hacia fuera.
    pub fn at(&self, side: Side, q: f32, y: f32, out: f32) -> V3 {
        match side {
            Side::S => v3(q, y, self.z0 - out),
            Side::N => v3(q, y, self.z1 + out),
            Side::W => v3(self.x0 - out, y, q),
            Side::E => v3(self.x1 + out, y, q),
        }
    }
}

/// Ametralladora pesada montada sobre un parapeto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turret {
    /// Donde está el arma (a la altura del parapeto)
    pub pos: V3,
    /// Donde se pone quien dispara
    pub stand: V3,
    /// Hacia dónde apunta en reposo
    pub yaw: f32,
    /// Bando al que pertenece el nido (decide el modelo)
    pub side: u8,
    /// Alguien se la está llevando: ni se ve ni se puede usar
    pub carried: bool,
}

/// Puerta o ventana de la planta baja de una casa. En Zombis se tapian con tablones.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    pub b: Aabb,
    /// Hacia la calle
    pub out: V3,
    pub door: bool,
    /// Ventana condenada: ni se abre ni se rompe
    pub sealed: bool,
    /// Planta de su casa: x0, x1, z0, z1
    pub house: [f32; 4],
}

impl Gap {
    /// Al pie del hueco, `d` metros hacia la calle (o hacia dentro, si es negativo).
    pub fn foot(&self, d: f32) -> V3 {
        self.b.center().flat() + self.out * d
    }
}

/// Tablones que caben en un hueco.
pub const PLANKS: u8 = 4;

/// Distancia máxima entre puntos de paso vecinos
const LINK_MAX: f32 = 13.0;

pub struct World {
    /// Ametralladoras montadas
    pub turrets: Vec<Turret>,
    /// Puertas y ventanas que se pueden tapiar
    pub gaps: Vec<Gap>,
    /// Tablones que tiene puestos cada uno (vacío si no se juega a zombis). Cortan el paso, pero
    /// entre ellos se ve y se dispara
    pub planks: Vec<u8>,
    /// Copas de árbol y matorrales: tapan la vista (no las balas). (centro, radio)
    pub foliage: Vec<(V3, f32)>,
    /// Trigales: tapan la vista de quien está tumbado dentro (no las balas)
    pub crops: Vec<Aabb>,
    pub blocks: Vec<Block>,
    pub props: Vec<Prop>,
    /// Focos de incendio: (dónde, tamaño)
    pub fires: Vec<(V3, f32)>,
    /// Hoyos en el suelo (el canal): su `min.y` es el fondo
    pub pits: Vec<Aabb>,
    pub half: f32,
    /// Reaparición del bando aliado (sur) y del Eje (norte).
    pub allied_spawns: Vec<V3>,
    pub axis_spawns: Vec<V3>,
    /// Bases de bandera: [Aliados, Eje].
    pub flag_bases: [V3; 2],
    /// Objetivos de Buscar y destruir: [A, B].
    pub bomb_sites: [V3; 2],
    /// Puntos de paso: sirven de patrulla y de "navegación" básica para la IA.
    pub waypoints: Vec<V3>,
    /// Grafo de puntos de paso: vecinos alcanzables en línea recta y su distancia.
    pub links: Vec<Vec<(usize, f32)>>,
    /// Huella del escenario (0 = el pueblo de serie). Cliente y servidor
    /// deben coincidir.
    pub map_id: u32,
    /// Escenario hecho en Blender (si lo hay): se dibuja en vez del pueblo.
    pub scene: Option<(std::path::PathBuf, f32)>,
}

impl World {
    pub fn body_box(pos: V3, r: f32, h: f32) -> Aabb {
        Aabb {
            min: v3(pos.x - r, pos.y, pos.z - r),
            max: v3(pos.x + r, pos.y + h, pos.z + r),
        }
    }

    pub fn body_free(&self, pos: V3, r: f32, h: f32) -> bool {
        let bb = Self::body_box(pos, r, h);
        pos.x.abs() < self.half - r
            && pos.z.abs() < self.half - r
            && !self.solid().any(|b| b.overlaps(&bb))
    }

    /// Todo lo que corta el paso: el mapa y lo tapiado.
    fn solid(&self) -> impl Iterator<Item = &Aabb> {
        let boards = self.gaps.iter().zip(&self.planks).filter(|(_, n)| **n > 0).map(|(g, _)| &g.b);
        self.blocks.iter().map(|b| &b.b).chain(boards)
    }

    /// Dónde está quien dispara una ametralladora mirando a `yaw`: detrás de las asas, y gira con
    /// ella hasta donde le dejan el parapeto o las paredes.
    pub fn gunner_spot(&self, t: &Turret, yaw: f32) -> V3 {
        let rel = wrap_angle(yaw - t.yaw);
        let at = |k: f32| V3 { y: t.stand.y, ..t.pos - V3::from_yaw(t.yaw + rel * k) * 0.80 };
        let free = |p: V3| self.body_free(p, crate::sim::PLAYER_R, crate::sim::STAND_H);
        if free(at(1.0)) {
            return at(1.0);
        }
        if !free(at(0.0)) {
            return t.stand;
        }
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..7 {
            let m = (a + b) * 0.5;
            if free(at(m)) { a = m } else { b = m }
        }
        at(a)
    }

    /// Dónde quedaría una ametralladora que se fija desde `pos` mirando a `yaw`: sobre un
    /// parapeto o un alféizar si lo hay, o en el suelo. `None` si no cabe.
    pub fn turret_spot(&self, pos: V3, yaw: f32) -> Option<Turret> {
        let f = V3::from_yaw(yaw);
        let top = pos + f * 1.15 + V3::UP * 1.35;
        let near = self.turrets.iter().any(|t| !t.carried && t.stand.dist(pos) < crate::sim::MOUNT_RANGE * 2.0);
        if near || !self.los(pos + V3::UP * 1.35, top + f * 0.3) {
            return None;
        }
        let rest = top.y - self.raycast(top, -V3::UP, 1.6)? - pos.y;
        let h = if rest > 0.6 { rest + 0.12 } else { 1.17 };
        (rest < 1.15).then_some(Turret { pos: pos + f * 1.15 + V3::UP * h, stand: pos, yaw, side: 0, carried: false })
    }

    /// Altura del terreno (sin contar bloques).
    pub fn floor_at(&self, p: V3) -> f32 {
        self.pits.iter().find(|q| p.x >= q.min.x && p.x <= q.max.x && p.z >= q.min.z && p.z <= q.max.z).map_or(0.0, |q| q.min.y)
    }

    /// Distancia a lo primero que toca un rayo (incluido el suelo). `d` debe estar normalizado.
    pub fn raycast(&self, o: V3, d: V3, max_t: f32) -> Option<f32> {
        let mut lim = max_t;
        let mut best = None;
        if d.y < -1e-6 {
            let mut last = f32::NAN;
            for y in std::iter::once(0.0).chain(self.pits.iter().map(|p| p.min.y)) {
                if y == last {
                    continue;
                }
                last = y;
                let t = (y - o.y) / d.y;
                if t >= 0.0 && t < lim && self.floor_at(o + d * t) == y {
                    lim = t;
                    best = Some(t);
                }
            }
        }
        for b in &self.blocks {
            if let Some((t, _)) = b.b.ray(o, d, lim) {
                if t < lim {
                    lim = t;
                    best = Some(t);
                }
            }
        }
        best
    }

    pub fn los(&self, a: V3, b: V3) -> bool {
        let d = b - a;
        let len = d.len();
        if len < 1e-4 {
            return true;
        }
        self.raycast(a, d / len, len - 0.05).is_none()
    }

    /// Se puede caminar en línea recta (a la altura de rodillas y pecho).
    pub fn walk_clear(&self, a: V3, b: V3) -> bool {
        let up = |p: V3, h: f32| p + V3::UP * h;
        // En una escalera, la línea de abajo pasa por encima de los peldaños
        let low = if (a.y - b.y).abs() > 0.5 { 0.85 } else { 0.5 };
        if (a.y - b.y).abs() > a.dist_flat(b) * 1.1 + 0.6 || !self.los(up(a, low), up(b, low)) || !self.los(up(a, 1.3), up(b, 1.3)) {
            return false;
        }
        if self.pits.is_empty() && (a.y - b.y).abs() <= 0.3 {
            return true;
        }
        // Sobre un hoyo o cambiando de altura se va pisando: ni saltos ni bordillos
        let near = Aabb::new(a, b);
        let under: Vec<Aabb> = self.blocks.iter().map(|q| q.b).filter(|q| q.min.x <= near.max.x && q.max.x >= near.min.x && q.min.z <= near.max.z && q.max.z >= near.min.z).collect();
        let n = (a.dist_flat(b) / 0.25).ceil().max(1.0) as i32;
        let mut h = a.y;
        for k in 0..=n {
            let p = a.lerp(b, k as f32 / n as f32);
            let mut top = self.floor_at(p);
            for q in under.iter().filter(|q| p.x >= q.min.x && p.x <= q.max.x && p.z >= q.min.z && p.z <= q.max.z && q.min.y < h + 1.0) {
                if q.max.y > h + STEP_UP + 0.02 {
                    return false;
                }
                top = top.max(q.max.y);
            }
            if top < h - 0.5 {
                return false;
            }
            h = top;
        }
        (h - b.y).abs() < 0.4
    }

    /// Mueve un cuerpo cilíndrico (aprox. caja) deslizando contra las paredes.
    /// Devuelve (posición nueva, en_suelo, bloqueado_horizontalmente).
    pub fn move_body(&self, pos: V3, r: f32, h: f32, delta: V3) -> (V3, bool, bool) {
        let steps = ((delta.len() / 0.2).ceil() as i32).clamp(1, 16);
        let d = delta / steps as f32;
        let mut p = pos;
        let mut grounded = false;
        let mut blocked = false;
        for _ in 0..steps {
            for axis in [0usize, 2, 1] {
                let da = d.get(axis);
                if da == 0.0 {
                    continue;
                }
                p.set(axis, p.get(axis) + da);
                let bb = Self::body_box(p, r, h);
                if axis != 1 && d.y <= 0.0 {
                    // Un escalón bajo se sube andando
                    let top = self.solid().filter(|b| b.overlaps(&bb)).fold(p.y, |t, b| t.max(b.max.y));
                    let up = v3(p.x, top + 1e-3, p.z);
                    if top > p.y && top - p.y <= STEP_UP && self.body_free(up, r, h) {
                        p = up;
                        grounded = true;
                        continue;
                    }
                }
                for b in self.solid() {
                    if !b.overlaps(&bb) {
                        continue;
                    }
                    match axis {
                        1 => {
                            if da > 0.0 {
                                p.y = p.y.min(b.min.y - h - 1e-3);
                            } else {
                                p.y = p.y.max(b.max.y + 1e-3);
                                grounded = true;
                            }
                        }
                        _ => {
                            let v = if da > 0.0 {
                                (b.min.get(axis) - r - 1e-3).min(p.get(axis))
                            } else {
                                (b.max.get(axis) + r + 1e-3).max(p.get(axis))
                            };
                            p.set(axis, v);
                            blocked = true;
                        }
                    }
                }
            }
            let floor = self.floor_at(p);
            if p.y < floor {
                p.y = floor;
                grounded = true;
            }
            let lim = self.half - r - 0.05;
            if p.x.abs() > lim || p.z.abs() > lim {
                p.x = p.x.clamp(-lim, lim);
                p.z = p.z.clamp(-lim, lim);
                blocked = true;
            }
        }
        if !grounded {
            let mut probe = Self::body_box(p, r * 0.9, h);
            probe.min.y -= 0.03;
            probe.max.y = probe.min.y + 0.05;
            grounded = p.y <= self.floor_at(p) + 0.02 || self.solid().any(|b| b.overlaps(&probe));
        }
        (p, grounded, blocked)
    }

    // ------------------------------------------------------------------
    // Construcción del mapa
    // ------------------------------------------------------------------

    pub(crate) fn add(&mut self, a: V3, b: V3, mat: Mat) {
        let bb = Aabb::new(a, b);
        self.blocks.push(Block { b: bb, mat, hidden: false, ruin: false });
    }

    /// Bloque de colisión que no se dibuja como caja.
    pub(crate) fn add_hidden(&mut self, a: V3, b: V3, mat: Mat) {
        self.add(a, b, mat);
        self.blocks.last_mut().unwrap().hidden = true;
    }

    /// Muro recto con huecos (puertas, ventanas, brechas), desde `yb`.
    /// Cada hueco: (centro desde el inicio del muro, ancho, y_inferior, y_superior).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wall(&mut self, along_x: bool, a0: f32, a1: f32, c: f32, t: f32, yb: f32, h: f32, mut ops: Vec<(f32, f32, f32, f32)>, mat: Mat) {
        ops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let seg = |s: &mut World, p0: f32, p1: f32, y0: f32, y1: f32| {
            if p1 - p0 < 0.01 || y1 - y0 < 0.01 {
                return;
            }
            if along_x {
                s.add(v3(p0, yb + y0, c - t / 2.0), v3(p1, yb + y1, c + t / 2.0), mat);
            } else {
                s.add(v3(c - t / 2.0, yb + y0, p0), v3(c + t / 2.0, yb + y1, p1), mat);
            }
        };
        let mut cur = a0;
        for &(oc, ow, y0, y1) in ops.iter() {
            let s = (a0 + oc - ow / 2.0).max(cur);
            let e = (a0 + oc + ow / 2.0).min(a1);
            seg(self, cur, s, 0.0, h);
            seg(self, s, e, 0.0, y0.min(h));
            if y1 < h {
                seg(self, s, e, y1, h);
            }
            cur = e.max(cur);
        }
        seg(self, cur, a1, 0.0, h);
    }

    /// Una casa de Carentan. `doors` son las fachadas con puerta.
    pub(crate) fn house(&mut self, r: [f32; 4], floors: u8, kind: Kind, doors: &[Side]) {
        self.house_styled(r, floors, kind, doors, 0);
    }

    pub(crate) fn house_styled(&mut self, r: [f32; 4], floors: u8, kind: Kind, doors: &[Side], style: u64) {
        let [x0, x1, z0, z1] = r;
        let hv = hash3(v3(x0, floors as f32, z0));
        // En Barañáin los bloques son de ladrillo
        let mat = if kind == Kind::Ruin || hv < 0.3 && style & 24 == 0 && (self.map_id != LAKE || style == 0) { Mat::Ashlar } else { Mat::Plaster };
        let house = House { x0, x1, z0, z1, floors, kind, doors: doors.to_vec(), mat, seed: (hv * 1e6) as u64 | style << 32, tall: 0.0 };
        let (h, t) = (house.eaves(), WALL_T);
        match kind {
            Kind::Backdrop => {}
            Kind::Solid => self.add(v3(x0, 0.0, z0), v3(x1, h, z1), mat),
            Kind::Porch => {
                let (front, d) = (doors[0], crate::pamplona::PORCH);
                let n = front.normal();
                let (a0, a1) = if front.along_x() { (x0, x1) } else { (z0, z1) };
                let depth = if front.along_x() { z1 - z0 } else { x1 - x0 };
                self.add(v3(x0, FLOOR_H, z0), v3(x1, h, z1), mat);
                self.add(house.at(front, a0, 0.0, -d), house.at(front, a1, FLOOR_H, -depth), mat);
                let k = ((a1 - a0) / 3.6).round().max(1.0) as i32;
                for i in 0..=k {
                    let q = lerp(a0 + 0.35, a1 - 0.35, i as f32 / k as f32);
                    self.add(house.at(front, q - 0.35, 0.0, -0.75), house.at(front, q + 0.35, FLOOR_H, -0.05), Mat::Ashlar);
                }
                let mid = house.at(front, (a0 + a1) * 0.5, 0.0, 0.0);
                self.waypoints.extend([mid - n * 2.4, house.at(front, a0 + 1.0, 0.0, -2.4), house.at(front, a1 - 1.0, 0.0, -2.4)]);
                for i in 0..k {
                    self.waypoints.push(house.at(front, lerp(a0 + 0.35, a1 - 0.35, (i as f32 + 0.5) / k as f32), 0.0, 1.0));
                }
            }
            Kind::Open | Kind::Stairs => {
                let real = if kind == Kind::Stairs { 2 } else { 1 };
                for f in 0..real {
                    for side in SIDES {
                        let (a0, a1, c) = house.wall_line(side);
                        let ops = house
                            .bays(side)
                            .into_iter()
                            .map(|(q, door)| if door && f == 0 { (q, DOOR_W, 0.0, DOOR_H) } else { (q, WIN_W, WIN_Y0[(f > 0) as usize], WIN_Y1) })
                            .collect();
                        self.wall(side.along_x(), a0, a1, c, t, f as f32 * FLOOR_H, FLOOR_H, ops, mat);
                    }
                }
                let y = FLOOR_H;
                if kind == Kind::Stairs {
                    // Escalera pegada al muro oeste y hueco en el forjado
                    let (sx0, sx1, sz0) = (x0 + t, x0 + t + 1.3, z0 + t + 1.3);
                    let n = 10;
                    let run = 0.36;
                    for k in 0..n {
                        let z = sz0 + k as f32 * run;
                        self.add(v3(sx0, 0.0, z), v3(sx1, (k + 1) as f32 * y / n as f32, z + run), Mat::Wood);
                    }
                    let hole = sz0 + n as f32 * run;
                    self.add(v3(sx1, y - 0.18, z0 + t), v3(x1 - t, y, z1 - t), Mat::Wood);
                    self.add(v3(sx0, y - 0.18, hole), v3(sx1, y, z1 - t), Mat::Wood);
                    // Barandilla del hueco
                    self.add(v3(sx1, y, z0 + t), v3(sx1 + 0.08, y + 0.95, hole - 0.9), Mat::Wood);
                    self.add(v3(x0, 2.0 * y, z0), v3(x1, h, z1), mat);
                    let mid = (sx0 + sx1) * 0.5;
                    self.waypoints.extend([v3(mid, 0.0, sz0 - 0.7), v3(mid, y, hole + 0.55), v3((sx1 + x1) * 0.5, y, (z0 + z1) * 0.5)]);
                } else {
                    self.add(v3(x0, y, z0), v3(x1, h, z1), mat);
                }
                // Los pasos por las puertas
                for &side in doors {
                    let (a0, _, _) = house.wall_line(side);
                    for (q, door) in house.bays(side) {
                        if door {
                            for d in [-1.0f32, 1.1] {
                                self.waypoints.push(house.at(side, a0 + q, 0.0, d));
                            }
                        }
                    }
                }
                self.waypoints.push(v3((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5));
                self.crate_at(x1 - 1.1, z1 - 1.1, 0.0);
            }
            Kind::Ruin => {
                // Cáscara: tramos de muro de distinta altura, altos en las esquinas
                let mut rng = Rng::new(house.seed);
                for side in SIDES {
                    let (a0, a1, c) = house.wall_line(side);
                    let len = a1 - a0;
                    let bays = house.bays(side);
                    let n = bays.len().max(1);
                    let w = len / n as f32;
                    for k in 0..n {
                        let edge = ((k as f32 + 0.5) / n as f32 - 0.5).abs() * 2.0;
                        let hh = (h * (0.22 + 0.6 * edge * rng.range(0.7, 1.15)) + rng.range(-0.5, 0.5)).clamp(1.1, h);
                        let breach = !doors.contains(&side) && k == n / 2 && rng.chance(0.6);
                        let (p0, p1) = (a0 + k as f32 * w, a0 + (k + 1) as f32 * w);
                        let mut ops = Vec::new();
                        if breach || bays[k].1 {
                            ops.push((w * 0.5, if breach { 1.9 } else { DOOR_W }, 0.0, if breach { 9.0 } else { DOOR_H }));
                        } else if hh > WIN_Y1 + 0.3 {
                            ops.push((w * 0.5, WIN_W, WIN_Y0[0], WIN_Y1));
                        }
                        let first = self.blocks.len();
                        self.wall(side.along_x(), p0, p1, c, t, 0.0, hh.min(FLOOR_H), ops, mat);
                        if hh > FLOOR_H {
                            let ops = if hh > FLOOR_H + WIN_Y1 + 0.2 { vec![(w * 0.5, WIN_W, WIN_Y0[1], WIN_Y1)] } else { vec![] };
                            self.wall(side.along_x(), p0, p1, c, t, FLOOR_H, hh - FLOOR_H, ops, mat);
                        }
                        for b in &mut self.blocks[first..] {
                            b.ruin = (b.b.max.y - hh).abs() < 0.01;
                        }
                        if breach || bays[k].1 {
                            for d in [-1.1f32, 1.2] {
                                self.waypoints.push(house.at(side, (p0 + p1) * 0.5, 0.0, d));
                            }
                        }
                    }
                }
                let (cx, cz) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
                self.rubble(v3(cx + rng.range(-0.8, 0.8), 0.0, cz + rng.range(-0.8, 0.8)), (x1 - x0).min(z1 - z0) * 0.27, 1.0);
                self.add(v3(cx - 0.7, 0.8, cz - 0.14), v3(cx + 0.7, 1.05, cz + 0.14), Mat::Wood);
            }
        }
        if !matches!(kind, Kind::Ruin | Kind::Backdrop) && (self.map_id != LAKE || house.terraced()) {
            self.roof(&house);
        }
        self.props.push(Prop::House(house));
    }

    /// Colisión del tejado: capas que se estrechan.
    pub(crate) fn roof(&mut self, h: &House) {
        let (y, rise, n) = (h.eaves(), h.rise(), 5);
        for k in 0..n {
            let f = 0.5 * (k as f32 + 0.5) / n as f32;
            let (ix, iz) = if h.ridge_x() { (0.0, (h.z1 - h.z0) * f) } else { ((h.x1 - h.x0) * f, 0.0) };
            let (a, b) = (y + rise * k as f32 / n as f32, y + rise * (k + 1) as f32 / n as f32);
            self.add_hidden(v3(h.x0 + ix, a, h.z0 + iz), v3(h.x1 - ix, b, h.z1 - iz), Mat::Roof);
        }
    }

    /// Montón de cascotes por el que se puede trepar.
    pub(crate) fn rubble(&mut self, c: V3, r: f32, h: f32) {
        let n = (h / 0.3).ceil() as i32;
        for k in 0..n {
            let q = r * (1.0 - 0.8 * k as f32 / n as f32) * 0.8;
            self.add_hidden(v3(c.x - q, c.y + h * k as f32 / n as f32, c.z - q), v3(c.x + q, c.y + h * (k + 1) as f32 / n as f32, c.z + q), Mat::Stone);
        }
        self.props.push(Prop::Rubble { c, r, h });
    }

    pub(crate) fn crate_at(&mut self, x: f32, z: f32, level: f32) {
        let y = level * 0.9;
        self.add(v3(x - 0.45, y, z - 0.45), v3(x + 0.45, y + 0.9, z + 0.45), Mat::Wood);
    }

    pub(crate) fn tree(&mut self, x: f32, z: f32) {
        self.add_hidden(v3(x - 0.25, 0.0, z - 0.25), v3(x + 0.25, 4.0, z + 0.25), Mat::Bark);
        self.props.push(Prop::Tree { pos: v3(x, 0.0, z), size: 1.0 + 0.3 * hash3(v3(x, 3.0, z)) });
    }

    pub(crate) fn sandbags(&mut self, a: V3, b: V3) {
        self.add_hidden(a, b, Mat::Sandbag);
        self.props.push(Prop::Sandbags(Aabb::new(a, b)));
    }

    pub(crate) fn tank(&mut self, t: V3) {
        for (a, b) in [((-1.6, 0.0, -3.4), (-1.0, 1.15, 3.4)), ((1.0, 0.0, -3.4), (1.6, 1.15, 3.4)), ((-1.05, 0.35, -3.2), (1.05, 1.55, 3.0)), ((-0.95, 1.55, -0.9), (0.95, 2.35, 1.1))] {
            self.add_hidden(t + v3(a.0, a.1, a.2), t + v3(b.0, b.1, b.2), Mat::Metal);
        }
        self.props.push(Prop::Tank(t));
    }

    pub(crate) fn sign(&mut self, c: V3, n: V3, kind: u8, w: f32) {
        self.props.push(Prop::Sign { c, n, kind, w });
    }

    /// Iglesia: torre con un pórtico de paso y nave detrás, al norte. `dz` la
    /// mueve desde su sitio en Carentan.
    pub(crate) fn church(&mut self, dz: f32, spire: bool) {
        let w = self;
        let (x0, x1, z0, z1, hh, t) = (-8.0f32, 8.0f32, dz + 46.0, dz + 58.0, 9.0f32, 0.6f32);
        let win: Vec<_> = [3.0, 9.0].iter().map(|&q| (q, 1.1, 2.8, 7.0)).collect();
        let mut side_ops = win.clone();
        side_ops.push((6.0, 1.7, 0.0, 2.7));
        w.wall(true, x0, x1, z0 + t / 2.0, t, 0.0, hh, vec![(8.0, 2.4, 0.0, 3.6)], Mat::Ashlar);
        w.wall(true, x0, x1, z1 - t / 2.0, t, 0.0, hh, vec![(8.0, 2.0, 0.0, 2.8)], Mat::Ashlar);
        for (x, nx) in [(x0 + t / 2.0, -1.0f32), (x1 - t / 2.0, 1.0)] {
            w.wall(false, z0 + t, z1 - t, x, t, 0.0, hh, side_ops.iter().map(|o| (o.0 - t, o.1, o.2, o.3)).collect(), Mat::Ashlar);
            for &(q, ow, y0, y1) in &win {
                let z = z0 + q;
                w.props.push(Prop::Glass { a: v3(x, y0, z - ow / 2.0), b: v3(x, y1, z + ow / 2.0), n: v3(nx, 0.0, 0.0) });
            }
            for z in [z0 + 0.3, z0 + 11.3] {
                let bx = x + nx * 0.75;
                w.add(v3(bx - 0.5, 0.0, z - 0.4), v3(bx + 0.5, 6.5, z + 0.4), Mat::Ashlar);
            }
        }
        let nave = House { x0, x1, z0, z1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Ashlar, seed: 5, tall: hh };
        w.roof(&nave);
        w.props.push(Prop::Nave(nave));
        // Torre: abajo, un pórtico de paso; arriba, maciza
        let (tx, tz0, tz1, th) = (3.6f32, dz + 40.0, dz + 46.0, if spire { 25.0f32 } else { 17.0 });
        for s in [-1.0f32, 1.0] {
            w.add(v3(s * 1.3, 0.0, tz0), v3(s * tx, 4.4, tz1), Mat::Ashlar);
        }
        w.add(v3(-tx, 4.4, tz0), v3(tx, th, tz1), Mat::Ashlar);
        if spire {
            w.add_hidden(v3(-1.6, th, tz0 + 1.4), v3(1.6, th + 8.0, tz1 - 1.4), Mat::Roof);
            w.props.push(Prop::Tower { b: Aabb::new(v3(-tx, 0.0, tz0), v3(tx, th, tz1)), top: 41.0 });
        } else {
            // Torre normanda, con tejado a dos aguas
            let top = House { x0: -tx, x1: tx, z0: tz0, z1: tz1, floors: 0, kind: Kind::Solid, doors: vec![], mat: Mat::Ashlar, seed: 6, tall: th };
            w.roof(&top);
            w.props.push(Prop::Nave(top));
            let slats = [0.16, 0.14, 0.17];
            let trim = [0.80, 0.74, 0.64];
            for y in [9.4f32, 12.6] {
                w.props.push(Prop::Cloth { b: Aabb::new(v3(-tx - 0.12, y - 0.12, tz0 - 0.12), v3(tx + 0.12, y + 0.12, tz1 + 0.12)), col: trim });
            }
            for q in [-1.5f32, 1.5] {
                for (y0, y1) in [(10.0f32, 12.0f32), (13.2, 16.2)] {
                    for (g, col) in [(0.0f32, slats), (0.16, trim)] {
                        // El marco, por detrás de la celosía
                        let d = if g > 0.0 { 0.05 } else { 0.09 };
                        let (h, y0, y1) = (0.5 + g, y0 - g, y1 + g);
                        w.props.push(Prop::Cloth { b: Aabb::new(v3(q - h, y0, tz0 - d), v3(q + h, y1, tz1 + d)), col });
                        w.props.push(Prop::Cloth { b: Aabb::new(v3(-tx - d, y0, (tz0 + tz1) * 0.5 + q - h), v3(tx + d, y1, (tz0 + tz1) * 0.5 + q + h)), col });
                    }
                }
            }
        }
        for k in 0..3 {
            let z = dz + 49.0 + k as f32 * 2.2;
            for (a, b) in [(-6.6f32, -1.6f32), (1.6, 6.6)] {
                w.add(v3(a, 0.0, z), v3(b, 0.5, z + 0.45), Mat::Wood);
            }
        }
        w.waypoints.extend([v3(0.0, 0.0, dz + 38.5), v3(0.0, 0.0, dz + 43.0), v3(0.0, 0.0, dz + 47.8), v3(0.0, 0.0, dz + 52.0), v3(0.0, 0.0, dz + 56.5), v3(0.0, 0.0, dz + 59.5)]);
    }

    /// Carentan: el pueblo del juego. Los Aliados salen por el sur, el Eje por
    /// el norte, y entre los dos está el canal con sus tres puentes.
    pub fn village() -> World {
        use Kind::*;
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
            pits: vec![Aabb::new(v3(-64.0, CANAL_Y, -24.0), v3(64.0, 0.0, -12.0))],
            half: 64.0,
            allied_spawns: Vec::new(),
            axis_spawns: Vec::new(),
            flag_bases: [v3(0.0, 0.0, -60.0), v3(0.0, 0.0, 60.5)],
            bomb_sites: [v3(-13.0, 0.0, 33.0), v3(27.0, 0.0, 9.5)],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: 0,
            scene: None,
        };

        // ---- Orilla sur
        let south: [([f32; 4], u8, Kind, &[Side]); 14] = [
            ([-17.0, -5.0, -57.0, -49.0], 3, Solid, &[E]),
            ([-17.0, -5.0, -49.0, -41.0], 3, Open, &[E, W]),
            ([-17.0, -5.0, -38.0, -31.0], 3, Stairs, &[E, S]),
            ([5.0, 17.0, -57.0, -50.0], 3, Solid, &[W]),
            ([5.0, 17.0, -50.0, -43.0], 3, Ruin, &[W, E]),
            ([5.0, 17.0, -40.0, -31.0], 3, Solid, &[W, N]),
            ([-33.0, -20.0, -57.0, -47.0], 2, Open, &[N, W]),
            ([-33.0, -20.0, -41.0, -31.0], 3, Solid, &[N]),
            ([20.0, 33.0, -57.0, -46.0], 2, Solid, &[W, E]),
            ([20.0, 33.0, -40.0, -31.0], 3, Ruin, &[N, S]),
            ([-52.0, -40.0, -57.0, -45.0], 3, Solid, &[E]),
            ([-52.0, -40.0, -42.0, -31.0], 2, Open, &[E, N]),
            ([40.0, 52.0, -57.0, -46.0], 3, Ruin, &[W, N]),
            ([40.0, 52.0, -43.0, -31.0], 2, Solid, &[W]),
        ];
        // ---- Orilla norte, plaza e iglesia
        let north: [([f32; 4], u8, Kind, &[Side]); 18] = [
            ([-17.0, -5.0, -5.0, 4.0], 3, Stairs, &[S, E]),
            ([-17.0, -5.0, 4.0, 13.0], 3, Solid, &[E]),
            ([-17.0, -5.0, 16.0, 23.0], 2, Ruin, &[E, N]),
            ([5.0, 17.0, -5.0, 5.0], 3, Ruin, &[W, S]),
            ([5.0, 17.0, 9.0, 16.0], 3, Open, &[W, E]),
            ([5.0, 17.0, 16.0, 23.0], 3, Solid, &[W, N]),
            ([-33.0, -20.0, -5.0, 6.0], 3, Solid, &[S]),
            ([-33.0, -20.0, 11.0, 23.0], 2, Open, &[S, E]),
            ([20.0, 33.0, -5.0, 5.0], 2, Open, &[S, N]),
            ([20.0, 33.0, 14.0, 23.0], 3, Solid, &[S]),
            ([-33.0, -20.0, 27.0, 41.0], 3, Solid, &[E]),
            ([20.0, 33.0, 27.0, 41.0], 3, Stairs, &[W, E]),
            ([-52.0, -40.0, -5.0, 9.0], 3, Ruin, &[E, S]),
            ([-52.0, -40.0, 13.0, 27.0], 3, Solid, &[E]),
            ([-52.0, -40.0, 31.0, 45.0], 2, Open, &[E, W]),
            ([40.0, 52.0, -5.0, 9.0], 3, Solid, &[W, S]),
            ([40.0, 52.0, 13.0, 27.0], 2, Open, &[W, E]),
            ([40.0, 52.0, 31.0, 45.0], 3, Ruin, &[W, S]),
        ];
        for (r, floors, kind, doors) in south.into_iter().chain(north) {
            w.house(r, floors, kind, doors);
        }
        // Telón: manzanas alrededor del mapa, a las que no se llega
        for k in 0..13 {
            let a = -66.0 + k as f32 * 10.0;
            let floors = |s: f32| 2 + (hash3(v3(a, s, 1.0)) * 2.0) as u8;
            if !(-34.0..-11.0).contains(&a) {
                w.house([-76.0, -64.0, a, a + 10.0], floors(1.0), Backdrop, &[E]);
                w.house([64.0, 76.0, a, a + 10.0], floors(2.0), Backdrop, &[W]);
            }
            w.house([a, a + 10.0, -76.0, -64.0], floors(3.0), Backdrop, &[N]);
            w.house([a, a + 10.0, 64.0, 76.0], floors(4.0), Backdrop, &[S]);
        }

        // ---- Canal: muelles con pretil, escaleras y tres puentes
        let y = CANAL_Y;
        let bridges = [(-47.0f32, -43.0f32, Mat::Ashlar), (-4.5, 4.5, Mat::Ashlar), (42.0, 45.0, Mat::Wood)];
        let stairs = [(-30.0f32, -24.0f32), (12.0, -24.0), (-12.0, -12.0), (30.0, -12.0)];
        for (zq, dir) in [(-24.0f32, 1.0f32), (-12.0, -1.0)] {
            let gaps: Vec<f32> = stairs.iter().filter(|s| s.1 == zq).map(|s| s.0).collect();
            let mut cuts: Vec<(f32, f32, bool)> = bridges.iter().map(|b| (b.0, b.1, true)).collect();
            cuts.extend(gaps.iter().map(|&x| (x, x + 1.4, false)));
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut x = -64.0;
            for (c0, c1, _) in cuts.into_iter().chain([(64.0, 64.0, true)]) {
                w.add(v3(x, y, zq), v3(c0, 0.85, zq + 0.5 * dir), Mat::Stone);
                if c1 > c0 {
                    w.add(v3(c0, y, zq), v3(c1, 0.0, zq + 0.5 * dir), Mat::Stone);
                }
                x = c1;
            }
            for x in gaps {
                for k in 0..8 {
                    let top = -0.3 * k as f32;
                    let (a, b) = if k == 0 { (x, x + 1.4) } else { (x + 1.4 + 0.5 * (k - 1) as f32, x + 1.4 + 0.5 * k as f32) };
                    w.add(v3(a, y, zq + 0.5 * dir), v3(b, top - 0.02, zq + 1.8 * dir), Mat::Ashlar);
                }
                w.waypoints.extend([v3(x + 0.7, 0.0, zq - 0.9 * dir), v3(x + 0.7, 0.0, zq + 1.1 * dir), v3(x + 5.8, y, zq + 1.1 * dir), v3(x + 5.8, y, zq + 4.0 * dir)]);
            }
        }
        for (x0, x1, mat) in bridges {
            w.add(v3(x0, -0.35, -24.0), v3(x1, 0.0, -12.0), mat);
            for x in [x0, x1 - 0.4] {
                w.add(v3(x, 0.0, -24.0), v3(x + 0.4, 0.9, -12.0), if mat == Mat::Wood { mat } else { Mat::Stone });
            }
            if mat == Mat::Ashlar {
                w.props.push(Prop::Arch { x0, x1, z0: -23.5, z1: -12.5 });
                for (za, zb) in [(-23.5, -21.6), (-14.4, -12.5)] {
                    w.add(v3(x0, y, za), v3(x1, -0.35, zb), Mat::Ashlar);
                }
            }
            for z in [-26.0f32, -21.0, -18.0, -15.0, -10.0] {
                w.waypoints.push(v3((x0 + x1) * 0.5, 0.0, z));
            }
        }

        w.church(0.0, true);

        // ---- Nidos de ametralladora a los dos lados del puente mayor
        let sb = 1.05;
        for x in [-3.1f32, 3.1] {
            w.sandbags(v3(x - 1.5, 0.0, -28.8), v3(x + 1.5, sb, -28.0));
            w.turrets.push(Turret { pos: v3(x, sb + 0.12, -28.4), stand: v3(x, 0.0, -29.55), yaw: std::f32::consts::FRAC_PI_2, side: 0, carried: false });
            w.sandbags(v3(x - 1.5, 0.0, -7.6), v3(x + 1.5, sb, -6.8));
            w.turrets.push(Turret { pos: v3(x, sb + 0.12, -7.2), stand: v3(x, 0.0, -6.05), yaw: -std::f32::consts::FRAC_PI_2, side: 1, carried: false });
        }
        for (a, b) in [
            ((-12.0, -26.6), (-8.0, -25.8)),
            ((22.0, -27.0), (26.0, -26.2)),
            ((-40.0, -10.0), (-36.0, -9.2)),
            ((18.0, -9.6), (22.0, -8.8)),
            ((-8.5, 27.0), (-4.5, 27.8)),
            ((7.0, 36.0), (11.0, 36.8)),
            ((-18.0, 45.0), (-14.0, 45.8)),
            ((14.0, 48.0), (18.0, 48.8)),
            ((-37.5, 24.0), (-34.5, 24.8)),
            ((35.0, 28.0), (38.0, 28.8)),
            ((-2.5, -45.6), (1.0, -44.8)),
        ] {
            w.sandbags(v3(a.0, 0.0, a.1), v3(b.0, sb, b.1));
        }

        // Tanque quemado en la plaza
        w.tank(v3(5.6, 0.0, 29.5));

        // Tapias de patios y huertos
        let sw = 1.9;
        for (a, b) in [
            ((-20.4, -47.0), (-20.0, -43.2)),
            ((-33.0, -47.0), (-32.6, -41.0)),
            ((20.0, -46.0), (20.4, -42.8)),
            ((32.6, -44.2), (33.0, -40.0)),
            ((-33.0, 6.0), (-32.6, 9.2)),
            ((-20.4, 7.8), (-20.0, 11.0)),
            ((20.0, 5.0), (20.4, 8.0)),
            ((32.6, 10.5), (33.0, 14.0)),
            ((-30.0, 47.0), (-14.0, 47.4)),
            ((14.0, 52.0), (30.0, 52.4)),
        ] {
            w.add(v3(a.0, 0.0, a.1), v3(b.0, sw, b.1), Mat::Stone);
        }

        // Cascotes en las calles, sobre todo al pie de las ruinas
        for (x, z, r, h) in [
            (4.0, -46.5, 1.7, 0.7),
            (3.6, 1.5, 2.0, 0.9),
            (-3.7, 19.5, 1.7, 0.7),
            (11.0, 7.0, 1.5, 0.8),
            (26.0, -29.4, 1.8, 0.8),
            (38.0, -50.0, 1.8, 0.7),
            (-38.2, 2.0, 1.9, 0.8),
            (38.0, 38.0, 1.8, 0.8),
            (-1.8, -36.0, 1.1, 0.45),
            (15.0, 41.0, 1.5, 0.6),
            (-57.0, 4.0, 2.0, 0.8),
            (57.0, -38.0, 2.0, 0.8),
        ] {
            w.rubble(v3(x, 0.0, z), r, h);
        }

        for (x, z, l) in [
            (-4.2, -54.0, 0.0),
            (-4.2, -53.1, 0.0),
            (-4.2, -53.5, 1.0),
            (3.9, -33.0, 0.0),
            (-18.6, -30.2, 0.0),
            (-6.5, -9.5, 0.0),
            (-7.4, -9.5, 0.0),
            (9.0, -8.0, 0.0),
            (4.2, 12.0, 0.0),
            (-36.0, -36.0, 0.0),
            (-36.0, -35.1, 0.0),
            (36.5, 4.0, 0.0),
            (36.5, 4.9, 0.0),
            (36.5, 4.4, 1.0),
            (-15.5, 36.0, 0.0),
            (-14.6, 36.0, 0.0),
            (28.8, 11.8, 0.0),
            (-55.0, -28.0, 0.0),
            (56.0, 18.0, 0.0),
            (-58.0, 36.0, 0.0),
        ] {
            w.crate_at(x, z, l);
        }
        for (x, z) in [(-4.4, -39.6), (4.4, 6.4), (-19.0, 24.6), (19.2, -6.2), (54.0, -8.0), (-54.5, 11.0), (24.0, 8.0)] {
            w.add_hidden(v3(x - 0.3, 0.0, z - 0.3), v3(x + 0.3, 0.9, z + 0.3), Mat::Metal);
            w.props.push(Prop::Barrel(v3(x, 0.0, z)));
        }
        for (x, z) in [(-26.0, -44.0), (-55.0, 52.0), (-53.6, 52.0), (56.0, 50.0)] {
            w.add_hidden(v3(x - 0.6, 0.0, z - 0.6), v3(x + 0.6, 1.2, z + 0.6), Mat::Hay);
            w.props.push(Prop::Hay(v3(x, 0.0, z)));
        }
        for c in [v3(-12.0, 0.0, 28.0), v3(27.5, 0.0, -43.0)] {
            w.add_hidden(c + v3(-1.1, 0.0, -0.65), c + v3(1.1, 0.9, 0.65), Mat::Wood);
            w.props.push(Prop::Cart(c));
        }
        for (x, z) in [
            (-22.0, -28.0),
            (36.0, -27.5),
            (-55.0, -26.5),
            (55.5, -27.0),
            (-26.0, 8.6),
            (30.0, 7.5),
            (-17.0, 26.5),
            (17.0, 26.0),
            (-17.0, 41.5),
            (17.5, 43.0),
            (-25.0, 53.0),
            (24.0, 57.0),
            (-44.0, 55.0),
            (45.0, 54.0),
            (-30.0, -44.0),
            (23.0, -43.0),
        ] {
            w.tree(x, z);
        }
        for (x, z) in [(-4.6, -30.4), (4.6, -47.0), (4.6, -10.6), (-4.6, 14.6), (-18.6, 31.0), (18.6, 34.0), (-19.0, -9.0), (34.0, -10.0)] {
            w.add_hidden(v3(x - 0.09, 0.0, z - 0.09), v3(x + 0.09, 3.6, z + 0.09), Mat::Metal);
            w.props.push(Prop::Lamp(v3(x, 0.0, z)));
        }

        let (e, o, n, s) = (V3::X, -V3::X, V3::Z, -V3::Z);
        w.sign(v3(-5.0, 2.95, -53.0), e, 0, 2.6);
        w.sign(v3(5.0, 3.05, -53.5), o, 1, 3.4);
        w.sign(v3(-9.5, 3.05, -31.0), n, 2, 3.6);
        w.sign(v3(5.0, 3.05, 19.5), o, 3, 3.0);
        w.sign(v3(-5.0, 1.7, -45.0 - 2.0), e, 4, 0.8);
        w.sign(v3(-5.0, 1.7, 8.4), e, 5, 0.8);
        w.sign(v3(12.0, 2.95, -57.0), s, 0, 2.4);
        w.sign(v3(-12.0, 2.95, 23.0), n, 0, 0.0);
        w.props.retain(|p| !matches!(p, Prop::Sign { w, .. } if *w <= 0.0));

        // Incendios (humo y llamas); los de fuera del mapa, solo humo a lo lejos
        w.fires = vec![(v3(11.0, 2.5, 0.0), 1.0), (v3(5.6, 1.8, 30.5), 0.55), (v3(46.0, 3.0, 38.0), 0.9), (v3(-96.0, 4.0, 70.0), 2.2), (v3(60.0, 4.0, 120.0), 2.6), (v3(120.0, 4.0, -60.0), 2.0)];

        for x in [-60.0f32, -46.0, -36.5, -18.5, -9.0, -3.0, 3.0, 9.0, 18.5, 36.5, 46.0, 60.0] {
            w.allied_spawns.push(v3(x, 0.0, -60.5));
        }
        for x in [-58.0f32, -50.0, -40.0, -33.0, -22.0, -12.0, 12.0, 20.0, 30.0, 38.0, 48.0, 58.0] {
            w.axis_spawns.push(v3(x, 0.0, 60.5));
        }
        w.finish();
        w
    }

    /// Lo que se calcula con el mapa ya montado: caminos de los bots y copas.
    pub(crate) fn finish(&mut self) {
        let w = self;
        // Malla de puntos de paso sobre lo que queda libre
        let n = (w.half / 4.5) as i32;
        for i in -n..=n {
            for j in -n..=n {
                let p = v3(i as f32 * 4.5, 0.0, j as f32 * 4.5);
                if w.floor_at(p) == 0.0 {
                    w.waypoints.push(p);
                }
            }
        }
        let mut pts = std::mem::take(&mut w.waypoints);
        pts.retain(|p| w.body_free(*p, 0.5, 1.8));
        w.waypoints = pts;
        w.build_links();
        w.keep_connected();
        w.compute_foliage();
        w.find_gaps();
    }

    /// Puertas y ventanas de las casas en las que se entra. Por las puertas y por un par de
    /// ventanas se puede pasar; las demás quedan condenadas, que doce huecos no hay quien los defienda.
    fn find_gaps(&mut self) {
        let mut gaps = Vec::new();
        for p in &self.props {
            let Prop::House(h) = p else { continue };
            if !matches!(h.kind, Kind::Open | Kind::Stairs) {
                continue;
            }
            let mut windows = 0;
            // Primero las fachadas sin puerta, para que haya que vigilar los cuatro lados
            let (back, front): (Vec<Side>, Vec<Side>) = SIDES.iter().partition(|s| !h.doors.contains(s));
            for side in back.into_iter().chain(front) {
                let (a0, _, _) = h.wall_line(side);
                let bays = h.bays(side);
                let (n, mut used) = (bays.len(), false);
                for (k, (q, door)) in bays.into_iter().enumerate() {
                    let (w, y0, y1) = if door { (DOOR_W, 0.0, DOOR_H) } else { (WIN_W, WIN_Y0[0], WIN_Y1) };
                    let b = Aabb::new(h.at(side, a0 + q - w / 2.0, y0, 0.0), h.at(side, a0 + q + w / 2.0, y1, -WALL_T));
                    let mut g = Gap { b, out: side.normal(), door, sealed: false, house: [h.x0, h.x1, h.z0, h.z1] };
                    if door {
                        // Alguna da a la escalera y por ahí no se cabe
                        g.sealed = !self.body_free(g.foot(-0.75), 0.4, 1.8) || !self.body_free(g.foot(0.75), 0.4, 1.8);
                    } else {
                        // La del medio, si por los dos lados cabe alguien y se llega andando
                        let reach = |d: f32| self.body_free(g.foot(d), 0.4, 1.8) && self.waypoints.iter().any(|w| w.y == 0.0 && w.dist_flat(g.foot(d)) < 8.0 && self.walk_clear(*w, g.foot(d)));
                        g.sealed = used || windows == 2 || k + 1 < n.div_ceil(2) || !reach(1.0) || !reach(-1.0);
                        used |= !g.sealed;
                        windows += !g.sealed as u8;
                    }
                    gaps.push(g);
                }
            }
        }
        self.gaps = gaps;
    }

    /// Prepara los tablones para una partida de zombis, o los quita.
    pub fn board_up(&mut self, on: bool) {
        self.planks = self.gaps.iter().filter(|_| on).map(|g| if g.sealed { PLANKS } else { 0 }).collect();
    }

    /// Casa en la que está `p`, si está en alguna que se pueda tapiar.
    pub fn house_of(&self, p: V3) -> Option<[f32; 4]> {
        self.gaps.iter().map(|g| g.house).find(|h| p.x > h[0] && p.x < h[1] && p.z > h[2] && p.z < h[3])
    }

    /// El hueco que se puede tapiar o romper desde `p`, si hay alguno a mano.
    pub fn gap_near(&self, p: V3) -> Option<usize> {
        (0..self.planks.len()).filter(|&k| !self.gaps[k].sealed && p.y < 1.0 && self.gaps[k].foot(0.0).dist_flat(p) < 1.7).min_by(|&a, &b| self.gaps[a].foot(0.0).dist_flat(p).total_cmp(&self.gaps[b].foot(0.0).dist_flat(p)))
    }

    /// Quita los puntos de paso a los que no se llega desde la salida aliada.
    fn keep_connected(&mut self) {
        let n = self.waypoints.len();
        let s = self.allied_spawns[self.allied_spawns.len() / 2];
        let first = (0..n).filter(|&i| self.waypoints[i].y == 0.0).min_by(|&a, &b| self.waypoints[a].dist(s).total_cmp(&self.waypoints[b].dist(s))).unwrap_or(0);
        let mut seen = vec![false; n];
        let mut stack = vec![first];
        seen[first] = true;
        while let Some(i) = stack.pop() {
            for &(j, _) in &self.links[i] {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let mut k = 0;
        self.waypoints.retain(|_| {
            k += 1;
            seen[k - 1]
        });
        self.build_links();
    }

    /// Copas de los árboles (como en el dibujo: una nube de hojas a media altura).
    fn compute_foliage(&mut self) {
        // En invierno no hay hojas que tapen
        if snowy(self.map_id) {
            return;
        }
        self.foliage = self
            .props
            .iter()
            .filter_map(|p| match p {
                Prop::Tree { pos, size } | Prop::Leafy { pos, size, .. } => Some((*pos + V3::UP * (5.6 * size), 2.9 * size)),
                _ => None,
            })
            .collect();
        // Las coníferas tapan desde el suelo: varias bolas, cada vez menores
        for p in &self.props {
            if let Prop::Conifer { pos, h, slim } = *p {
                let r = if slim { 0.95 } else { 0.24 * h };
                self.foliage.extend((0..5).map(|k| { let t = k as f32 / 5.0; (pos + V3::UP * (0.6 + r + (h - r) * t * 0.9), r * (1.0 - 0.75 * t)) }));
            }
        }
    }

    /// ¿Se ve `b` desde `a`? Como `los`, pero también tapan las copas de los árboles.
    pub fn sight(&self, a: V3, b: V3) -> bool {
        if !self.los(a, b) {
            return false;
        }
        let d = b - a;
        let l2 = d.len_sq().max(1e-6);
        // Entre el trigo se ve a un par de metros
        if self.crops.iter().any(|c| c.span(a, b) > 3.0) {
            return false;
        }
        !self.foliage.iter().any(|&(c, r)| {
            let t = ((c - a).dot(d) / l2).clamp(0.0, 1.0);
            (a + d * t).dist(c) < r * 0.85
        })
    }

    /// Como `walk_clear`, con el ancho del cuerpo. Las líneas van lo bastante
    /// juntas para no saltarse el palo de un toldo o de una valla.
    fn walk_wide(&self, a: V3, b: V3) -> bool {
        let side = (b - a).flat().cross(V3::UP).norm() * 0.34;
        [0.0f32, 1.0, -1.0, 0.5, -0.5].iter().all(|&k| self.walk_clear(a + side * k, b + side * k))
    }

    /// Siguiente punto hacia el que caminar para llegar a `goal`
    /// (Dijkstra sobre el grafo de puntos de paso).
    pub fn nav_target(&self, from: V3, goal: V3) -> V3 {
        if self.walk_wide(from, goal) {
            return goal;
        }
        let wp = &self.waypoints;
        let n = wp.len();
        let mut dist = vec![f32::MAX; n];
        let mut prev = vec![usize::MAX; n];
        let mut done = vec![false; n];
        // Solo se prueban los puntos cercanos; si no hay ninguno a la vista, todos
        for (reach, wide) in [(LINK_MAX, true), (LINK_MAX, false), (f32::MAX, true), (f32::MAX, false)] {
            for i in 0..n {
                if from.dist(wp[i]) < reach && if wide { self.walk_wide(from, wp[i]) } else { self.walk_clear(from, wp[i]) } {
                    dist[i] = from.dist_flat(wp[i]);
                }
            }
            if dist.iter().any(|d| *d < f32::MAX) {
                break;
            }
        }
        let near = |reach: f32, wide: bool| -> Vec<bool> { (0..n).map(|i| wp[i].dist(goal) < reach && if wide { self.walk_wide(wp[i], goal) } else { self.walk_clear(wp[i], goal) }).collect() };
        let mut ends = near(LINK_MAX, true);
        for (reach, wide) in [(LINK_MAX, false), (f32::MAX, false)] {
            if !ends.contains(&true) {
                ends = near(reach, wide);
            }
        }
        let mut best_end: Option<(usize, f32)> = None;
        loop {
            let mut u = usize::MAX;
            let mut ud = f32::MAX;
            for i in 0..n {
                if !done[i] && dist[i] < ud {
                    ud = dist[i];
                    u = i;
                }
            }
            if u == usize::MAX {
                break;
            }
            done[u] = true;
            if ends[u] {
                let total = ud + wp[u].dist_flat(goal);
                if best_end.map(|b| total < b.1).unwrap_or(true) {
                    best_end = Some((u, total));
                }
            }
            for &(v, w) in &self.links[u] {
                if ud + w < dist[v] {
                    dist[v] = ud + w;
                    prev[v] = u;
                }
            }
        }
        let Some((end, _)) = best_end else { return goal };
        let mut path = vec![end];
        while let Some(&last) = path.last() {
            if prev[last] == usize::MAX {
                break;
            }
            path.push(prev[last]);
        }
        path.reverse();
        // Al llegar a un punto se pasa al siguiente, salvo que haya una esquina en medio
        let mut pts = path.into_iter().map(|i| wp[i]).chain([goal]);
        let first = pts.next().unwrap_or(goal);
        match pts.next() {
            Some(second) if first.dist_flat(from) < 1.2 && (first.dist_flat(from) < 0.35 || self.walk_wide(from, second)) => second,
            _ => first,
        }
    }

    fn build_links(&mut self) {
        let n = self.waypoints.len();
        // En un mapa hecho a mano con pocos puntos se admiten tramos largos
        let max = if n > 150 { LINK_MAX } else { f32::MAX };
        let mut links = vec![Vec::new(); n];
        for i in 0..n {
            for j in (i + 1)..n {
                let (a, b) = (self.waypoints[i], self.waypoints[j]);
                if a.dist(b) < max && self.walk_wide(a, b) {
                    let d = a.dist_flat(b);
                    links[i].push((j, d));
                    links[j].push((i, d));
                }
            }
        }
        self.links = links;
    }
}

// ----------------------------------------------------------------------
// Escenarios hechos en Blender (rol «escenario» del catálogo de modelos)
// ----------------------------------------------------------------------

/// Mapas del juego; su número es el `map_id`. Los escenarios de Blender llevan
/// como número la huella del archivo.
pub const MAPS: [&str; 14] = ["Carentan", "La granja", "Túnez", "Sainte-Mère-Église", "Estación de Stalingrado", "Batería de Brécourt", "Borgoña", "Lago de Barañáin", "Pamplona", "Puerto de Rostov", "El Alamein", "Leningrado", "Villers-Bocage", "Pueblo del Rin"];
pub const FARM: u32 = 1;
pub const TUNIS: u32 = 2;
pub const MERE: u32 = 3;
pub const STATION: u32 = 4;
pub const BRECOURT: u32 = 5;
pub const BURGUNDY: u32 = 6;
pub const LAKE: u32 = 7;
pub const PAMPLONA: u32 = 8;
pub const ROSTOV: u32 = 9;
pub const ALAMEIN: u32 = 10;
pub const LENINGRAD: u32 = 11;
pub const VILLERS: u32 = 12;
pub const RHINE: u32 = 13;

/// Mapas nevados: cae nieve, no hay hojas y se ve el aliento.
pub fn snowy(map: u32) -> bool {
    matches!(map, STATION | ROSTOV)
}

/// Mapas de desierto: ni lluvia ni hierba.
pub fn arid(map: u32) -> bool {
    matches!(map, TUNIS | ALAMEIN)
}

/// Donde los Aliados son siempre soviéticos, elija lo que elija el anfitrión.
pub fn soviet(map: u32) -> bool {
    matches!(map, STATION | ROSTOV | LENINGRAD)
}

pub fn builtin(map_id: u32) -> bool {
    (map_id as usize) < MAPS.len()
}

impl World {
    /// Uno de los mapas del juego.
    pub fn load_map(map_id: u32) -> World {
        match map_id {
            FARM => World::farm(),
            TUNIS => World::tunis(),
            MERE => World::sainte_mere(),
            STATION => World::station(),
            BRECOURT => World::brecourt(),
            BURGUNDY => World::burgundy(),
            LAKE => World::lake(),
            PAMPLONA => World::pamplona(),
            ROSTOV => World::rostov(),
            ALAMEIN => World::alamein(),
            LENINGRAD => World::leningrad(),
            VILLERS => World::villers(),
            RHINE => World::rhine(),
            _ => World::village(),
        }
    }

    /// Construye el mapa a partir de los nombres de los objetos:
    ///  - `COL...`: caja de colisión (su caja envolvente; no se dibuja).
    ///    Un sufijo indica el material: `COL_madera`, `COL_metal`, `COL_seto`...
    ///  - `SALIDA_ALIADOS...` / `SALIDA_EJE...`: puntos de reaparición.
    ///  - `BANDERA_ALIADOS` / `BANDERA_EJE`, `BOMBA_A` / `BOMBA_B`.
    ///  - `PASO...`: puntos de paso para los bots.
    /// El suelo está a altura 0 y el mapa centrado en el origen.
    pub fn from_scene(path: &std::path::Path, scale: f32) -> Result<World, String> {
        use crate::model::*;
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let m = Model::from_bytes(&bytes, folder(path)).map_err(|e| format!("{}: {e}", path.display()))?;
        let g = m.rest_globals();
        let mut posed = Vec::new();
        m.pose(&g, &mut posed);
        let s = scale;
        let at = |k: usize| v3(g[k][12] * s, g[k][13] * s, g[k][14] * s);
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
            flag_bases: [V3::ZERO; 2],
            bomb_sites: [V3::ZERO; 2],
            waypoints: Vec::new(),
            links: Vec::new(),
            map_id: fingerprint(&bytes) ^ (scale.to_bits()),
            scene: Some((path.to_path_buf(), scale)),
        };
        // Geometría por nodo (para las cajas de colisión)
        let mut per_node: Vec<Vec<usize>> = vec![Vec::new(); m.nodes.len()];
        {
            let mut k = 0;
            for (node, mesh) in m.drawables() {
                for _ in &m.meshes[mesh] {
                    per_node[node].push(k);
                    k += 1;
                }
            }
        }
        let mut flags = [None, None];
        let mut bombs = [None, None];
        let mut extent: f32 = 10.0;
        for (k, n) in m.nodes.iter().enumerate() {
            let name = n.name.to_uppercase();
            let p = at(k);
            if name.starts_with("COL") {
                let (lo, hi) = Model::bounds(&per_node[k].iter().map(|&i| posed[i].clone()).collect::<Vec<_>>());
                if hi[0] - lo[0] <= 0.0 && hi[1] - lo[1] <= 0.0 {
                    continue;
                }
                let low = name.to_lowercase();
                let mat = if low.contains("madera") || low.contains("wood") {
                    Mat::Wood
                } else if low.contains("metal") {
                    Mat::Metal
                } else if low.contains("seto") || low.contains("hedge") || low.contains("arbusto") {
                    Mat::Hedge
                } else if low.contains("saco") {
                    Mat::Sandbag
                } else if low.contains("paja") || low.contains("heno") {
                    Mat::Hay
                } else if low.contains("ladrillo") {
                    Mat::Ashlar
                } else if low.contains("tierra") || low.contains("suelo") {
                    Mat::Ground
                } else if low.contains("arbol") || low.contains("tronco") {
                    Mat::Bark
                } else {
                    Mat::Stone
                };
                let b = Aabb::new(v3(lo[0] * s, lo[1] * s, lo[2] * s), v3(hi[0] * s, hi[1] * s, hi[2] * s));
                w.blocks.push(Block { b, mat, hidden: true, ruin: false });
            } else if name.starts_with("SALIDA_ALIADO") {
                w.allied_spawns.push(v3(p.x, p.y.max(0.0), p.z));
            } else if name.starts_with("SALIDA_EJE") {
                w.axis_spawns.push(v3(p.x, p.y.max(0.0), p.z));
            } else if name.starts_with("BANDERA_ALIADO") {
                flags[0] = Some(p);
            } else if name.starts_with("BANDERA_EJE") {
                flags[1] = Some(p);
            } else if name.starts_with("BOMBA_A") {
                bombs[0] = Some(p);
            } else if name.starts_with("BOMBA_B") {
                bombs[1] = Some(p);
            } else if name.starts_with("AMETRALLADORA") {
                // El +Z del objeto es hacia donde apunta
                let m = g[k];
                let f = v3(m[8], 0.0, m[10]).norm();
                let yaw = f.yaw();
                let side = if name.contains("EJE") { 1 } else { 0 };
                w.turrets.push(Turret { pos: p, stand: v3(p.x, 0.0, p.z) - f * 1.15, yaw, side, carried: false });
            } else if name.starts_with("PASO") {
                w.waypoints.push(v3(p.x, p.y.max(0.0), p.z));
            } else if name.starts_with("LIMITE") {
                extent = extent.max(p.x.abs()).max(p.z.abs());
            }
        }
        if w.allied_spawns.is_empty() || w.axis_spawns.is_empty() {
            return Err("faltan puntos SALIDA_ALIADOS y SALIDA_EJE".into());
        }
        // Límite del mapa: el objeto LIMITE más lejano o, si no hay, la
        // geometría visible
        if extent <= 10.0 {
            let (lo, hi) = Model::bounds(&posed);
            extent = [lo[0], lo[2], hi[0], hi[2]].iter().map(|v| v.abs() * s).fold(10.0, f32::max);
        }
        // Más grande no cabe en las sombras, y los puntos de paso no se acabarían nunca
        if !(extent <= 300.0) || w.blocks.len() > 20_000 || w.waypoints.len() + w.allied_spawns.len() + w.axis_spawns.len() > 3000 {
            return Err("el mapa es demasiado grande".into());
        }
        w.half = extent;
        let mean = |v: &Vec<V3>| v.iter().fold(V3::ZERO, |a, b| a + *b) / v.len() as f32;
        let (sa, sx) = (mean(&w.allied_spawns), mean(&w.axis_spawns));
        w.flag_bases = [flags[0].unwrap_or(sa), flags[1].unwrap_or(sx)];
        let mid = (sa + sx) * 0.5;
        w.bomb_sites = [bombs[0].unwrap_or(mid + (sx - sa).cross(V3::UP).norm() * 8.0), bombs[1].unwrap_or(mid - (sx - sa).cross(V3::UP).norm() * 8.0)];
        if w.waypoints.is_empty() {
            // Sin puntos de paso: una rejilla sobre las zonas libres
            let step = 6.0;
            let n = (extent / step) as i32;
            for i in -n..=n {
                for j in -n..=n {
                    let p = v3(i as f32 * step, 0.0, j as f32 * step);
                    if w.body_free(p, 0.4, 1.8) {
                        w.waypoints.push(p);
                    }
                }
            }
        }
        w.waypoints.extend(w.allied_spawns.clone());
        w.waypoints.extend(w.axis_spawns.clone());
        w.build_links();
        Ok(w)
    }
}
