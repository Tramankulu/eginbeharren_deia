//! Simulación compartida entre servidor y cliente.
//! El cliente ejecuta exactamente el mismo `step` para predecir su propio
//! movimiento; el servidor lo ejecuta de forma autoritativa.

use crate::math::*;
use crate::world::*;
use std::f32::consts::PI;

pub const TICK_HZ: u32 = 60;
pub const DT: f32 = 1.0 / TICK_HZ as f32;
pub const GRAVITY: f32 = 16.0;
pub const PLAYER_R: f32 = 0.33;
pub const STAND_H: f32 = 1.8;
pub const CROUCH_H: f32 = 1.2;
pub const STAND_EYE: f32 = 1.65;
pub const CROUCH_EYE: f32 = 1.05;
pub const PRONE_H: f32 = 0.55;
pub const PRONE_EYE: f32 = 0.40;

/// Medida según la postura: 0 de pie, 1 agachado, 2 tumbado.
pub fn stance(stand: f32, crouch: f32, prone: f32, c: f32) -> f32 {
    if c <= 1.0 { lerp(stand, crouch, c) } else { lerp(crouch, prone, c - 1.0) }
}
pub const MAX_HEALTH: f32 = 100.0;
pub const START_GRENADES: u8 = 2;

pub const ALLIES: u8 = 0;
pub const AXIS: u8 = 1;

pub fn team_name(t: u8) -> &'static str {
    if t == ALLIES {
        "Aliados"
    } else {
        "Eje"
    }
}

// ----------------------------------------------------------------------
// Naciones
// ----------------------------------------------------------------------

pub mod nation {
    pub const US: u8 = 0;
    pub const UK: u8 = 1;
    pub const RU: u8 = 2;
    pub const DE: u8 = 3;
    /// Bando de los zombis (modo Zombis)
    pub const ZOMBIE: u8 = 4;
}

pub fn nation_name(n: u8) -> &'static str {
    match n {
        nation::US => "Estados Unidos",
        nation::UK => "Reino Unido",
        nation::RU => "Unión Soviética",
        nation::DE => "Alemania",
        _ => "Zombis",
    }
}

pub fn nation_short(n: u8) -> &'static str {
    match n {
        nation::US => "eeuu",
        nation::UK => "britanicos",
        nation::RU => "rusos",
        nation::DE => "alemanes",
        _ => "zombis",
    }
}

pub fn parse_nation(s: &str) -> Option<u8> {
    match s.trim().to_lowercase().as_str() {
        "eeuu" | "us" | "usa" | "americanos" | "estadounidenses" => Some(nation::US),
        "uk" | "britanicos" | "británicos" | "ingleses" => Some(nation::UK),
        "ru" | "rusos" | "sovieticos" | "soviéticos" | "urss" => Some(nation::RU),
        _ => None,
    }
}

// ----------------------------------------------------------------------
// Armas
// ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunKind {
    /// Fusil de cerrojo
    Rifle,
    Smg,
    /// Semiautomático
    Semi,
    /// Ametralladora ligera o fusil de asalto
    Support,
    /// Fusil con mira telescópica
    Sniper,
    Pistol,
    /// Escopeta: varios perdigones por disparo
    Shotgun,
    /// Lanzacohetes
    Rocket,
    /// Garras (zombis)
    Melee,
    /// Ametralladora pesada montada en un nido
    Mounted,
}

pub struct GunDef {
    pub name: &'static str,
    pub kind: GunKind,
    pub nation: u8,
    pub mag: u32,
    pub start_reserve: u32,
    pub interval: f32,
    pub auto: bool,
    pub damage: f32,
    pub head_mult: f32,
    pub spread_hip: f32,
    pub spread_ads: f32,
    pub spread_move: f32,
    pub bloom: f32,
    /// Retroceso vertical (radianes por disparo)
    pub kick: f32,
    /// Retroceso lateral máximo (radianes por disparo)
    pub kick_side: f32,
    pub reload: f32,
    pub reload_empty: f32,
    /// Multiplicador de daño más allá de 35 m.
    pub falloff: f32,
    pub ads_fov: f32,
}

impl GunDef {
    pub fn scoped(&self) -> bool {
        self.kind == GunKind::Sniper
    }
}

macro_rules! gun {
    ($name:expr, $kind:ident, $nat:expr, mag $mag:expr, res $res:expr, int $int:expr, auto $auto:expr, dmg $dmg:expr, head $head:expr,
     hip $hip:expr, ads $ads:expr, mov $mov:expr, bloom $bloom:expr, kick $kick:expr, side $side:expr, rel $rel:expr, rele $rele:expr,
     fall $fall:expr, fov $fov:expr) => {
        GunDef {
            name: $name,
            kind: GunKind::$kind,
            nation: $nat,
            mag: $mag,
            start_reserve: $res,
            interval: $int,
            auto: $auto,
            damage: $dmg,
            head_mult: $head,
            spread_hip: $hip,
            spread_ads: $ads,
            spread_move: $mov,
            bloom: $bloom,
            kick: $kick,
            kick_side: $side,
            reload: $rel,
            reload_empty: $rele,
            falloff: $fall,
            ads_fov: $fov,
        }
    };
}

use nation::{DE, RU, UK, US};

/// Arsenal completo. Los cuatro primeros conservan su número de siempre.
pub const GUNS: [GunDef; 43] = [
    gun!("M1 Garand", Rifle, US, mag 8, res 48, int 0.2, auto false, dmg 80.0, head 2.0, hip 0.045, ads 0.0015, mov 0.03, bloom 0.0, kick 0.045, side 0.012, rel 2.3, rele 2.0, fall 1.0, fov 45.0),
    gun!("Thompson", Smg, US, mag 30, res 120, int 0.086, auto true, dmg 35.0, head 2.2, hip 0.04, ads 0.012, mov 0.025, bloom 0.004, kick 0.012, side 0.010, rel 2.6, rele 3.0, fall 0.7, fov 55.0),
    gun!("Kar98k", Rifle, DE, mag 5, res 30, int 1.15, auto false, dmg 125.0, head 2.0, hip 0.06, ads 0.0008, mov 0.035, bloom 0.0, kick 0.07, side 0.014, rel 2.4, rele 2.8, fall 1.0, fov 40.0),
    gun!("MP40", Smg, DE, mag 32, res 128, int 0.105, auto true, dmg 34.0, head 2.2, hip 0.037, ads 0.011, mov 0.024, bloom 0.0035, kick 0.011, side 0.008, rel 2.5, rele 2.9, fall 0.7, fov 55.0),
    gun!("Lee-Enfield", Rifle, UK, mag 10, res 50, int 0.95, auto false, dmg 120.0, head 2.0, hip 0.058, ads 0.0009, mov 0.034, bloom 0.0, kick 0.066, side 0.014, rel 2.6, rele 3.2, fall 1.0, fov 40.0),
    gun!("Sten", Smg, UK, mag 32, res 128, int 0.11, auto true, dmg 34.0, head 2.2, hip 0.042, ads 0.013, mov 0.026, bloom 0.004, kick 0.012, side 0.010, rel 2.4, rele 2.8, fall 0.7, fov 55.0),
    gun!("Mosin-Nagant", Rifle, RU, mag 5, res 30, int 1.25, auto false, dmg 130.0, head 2.0, hip 0.062, ads 0.0008, mov 0.036, bloom 0.0, kick 0.075, side 0.016, rel 2.5, rele 3.0, fall 1.0, fov 40.0),
    gun!("PPSh-41", Smg, RU, mag 71, res 142, int 0.067, auto true, dmg 30.0, head 2.1, hip 0.046, ads 0.016, mov 0.028, bloom 0.005, kick 0.010, side 0.012, rel 3.2, rele 3.6, fall 0.65, fov 55.0),
    gun!("BAR", Support, US, mag 20, res 100, int 0.13, auto true, dmg 46.0, head 2.0, hip 0.055, ads 0.009, mov 0.04, bloom 0.006, kick 0.026, side 0.012, rel 2.8, rele 3.2, fall 0.85, fov 50.0),
    gun!("Bren", Support, UK, mag 30, res 90, int 0.12, auto true, dmg 46.0, head 2.0, hip 0.055, ads 0.008, mov 0.04, bloom 0.006, kick 0.022, side 0.010, rel 3.0, rele 3.4, fall 0.85, fov 50.0),
    gun!("DP-28", Support, RU, mag 47, res 94, int 0.11, auto true, dmg 46.0, head 2.0, hip 0.06, ads 0.010, mov 0.042, bloom 0.006, kick 0.022, side 0.012, rel 3.6, rele 4.0, fall 0.85, fov 50.0),
    gun!("StG 44", Smg, DE, mag 30, res 120, int 0.1, auto true, dmg 40.0, head 2.0, hip 0.048, ads 0.008, mov 0.032, bloom 0.005, kick 0.019, side 0.011, rel 2.6, rele 3.0, fall 0.8, fov 50.0),
    gun!("M1 Carbine", Semi, US, mag 15, res 75, int 0.14, auto false, dmg 55.0, head 2.0, hip 0.04, ads 0.004, mov 0.028, bloom 0.004, kick 0.024, side 0.010, rel 2.0, rele 2.3, fall 0.8, fov 50.0),
    gun!("Gewehr 43", Semi, DE, mag 10, res 60, int 0.2, auto false, dmg 80.0, head 2.0, hip 0.048, ads 0.0025, mov 0.03, bloom 0.004, kick 0.04, side 0.012, rel 2.6, rele 3.0, fall 0.95, fov 45.0),
    gun!("SVT-40", Semi, RU, mag 10, res 60, int 0.19, auto false, dmg 80.0, head 2.0, hip 0.05, ads 0.0025, mov 0.03, bloom 0.004, kick 0.042, side 0.014, rel 2.6, rele 3.0, fall 0.95, fov 45.0),
    gun!("Springfield (mira)", Sniper, US, mag 5, res 25, int 1.3, auto false, dmg 140.0, head 3.0, hip 0.09, ads 0.0, mov 0.05, bloom 0.0, kick 0.09, side 0.012, rel 2.8, rele 3.4, fall 1.0, fov 16.0),
    gun!("Kar98k (mira)", Sniper, DE, mag 5, res 25, int 1.3, auto false, dmg 140.0, head 3.0, hip 0.09, ads 0.0, mov 0.05, bloom 0.0, kick 0.09, side 0.012, rel 2.8, rele 3.4, fall 1.0, fov 16.0),
    gun!("Lee-Enfield (mira)", Sniper, UK, mag 10, res 30, int 1.1, auto false, dmg 135.0, head 3.0, hip 0.09, ads 0.0, mov 0.05, bloom 0.0, kick 0.085, side 0.012, rel 3.0, rele 3.6, fall 1.0, fov 16.0),
    gun!("Mosin-Nagant (mira)", Sniper, RU, mag 5, res 25, int 1.4, auto false, dmg 145.0, head 3.0, hip 0.09, ads 0.0, mov 0.05, bloom 0.0, kick 0.095, side 0.014, rel 2.9, rele 3.5, fall 1.0, fov 16.0),
    gun!("Colt M1911", Pistol, US, mag 7, res 28, int 0.17, auto false, dmg 45.0, head 2.0, hip 0.035, ads 0.012, mov 0.02, bloom 0.006, kick 0.03, side 0.012, rel 1.6, rele 1.9, fall 0.6, fov 62.0),
    gun!("Webley", Pistol, UK, mag 6, res 24, int 0.28, auto false, dmg 50.0, head 2.0, hip 0.035, ads 0.012, mov 0.02, bloom 0.006, kick 0.04, side 0.014, rel 2.4, rele 2.6, fall 0.6, fov 62.0),
    gun!("Tokarev TT-33", Pistol, RU, mag 8, res 32, int 0.16, auto false, dmg 40.0, head 2.0, hip 0.034, ads 0.011, mov 0.02, bloom 0.006, kick 0.028, side 0.012, rel 1.6, rele 1.9, fall 0.6, fov 62.0),
    gun!("Luger P08", Pistol, DE, mag 8, res 32, int 0.15, auto false, dmg 40.0, head 2.0, hip 0.033, ads 0.011, mov 0.02, bloom 0.006, kick 0.026, side 0.010, rel 1.6, rele 1.9, fall 0.6, fov 62.0),
    gun!("Garras", Melee, nation::ZOMBIE, mag 0, res 0, int 1.0, auto false, dmg 0.0, head 1.0, hip 0.0, ads 0.0, mov 0.0, bloom 0.0, kick 0.0, side 0.0, rel 1.0, rele 1.0, fall 1.0, fov 70.0),
    gun!("Walther P38", Pistol, DE, mag 8, res 32, int 0.16, auto false, dmg 40.0, head 2.0, hip 0.034, ads 0.011, mov 0.02, bloom 0.006, kick 0.028, side 0.011, rel 1.7, rele 2.0, fall 0.6, fov 62.0),
    gun!("M3 Grease Gun", Smg, US, mag 30, res 120, int 0.133, auto true, dmg 35.0, head 2.2, hip 0.036, ads 0.010, mov 0.022, bloom 0.003, kick 0.009, side 0.007, rel 2.7, rele 3.1, fall 0.7, fov 55.0),
    gun!("Sten Mk V", Smg, UK, mag 32, res 128, int 0.11, auto true, dmg 34.0, head 2.2, hip 0.038, ads 0.011, mov 0.024, bloom 0.0035, kick 0.010, side 0.008, rel 2.5, rele 2.9, fall 0.7, fov 55.0),
    gun!("PPS-43", Smg, RU, mag 35, res 140, int 0.086, auto true, dmg 30.0, head 2.1, hip 0.04, ads 0.012, mov 0.025, bloom 0.004, kick 0.011, side 0.010, rel 2.4, rele 2.8, fall 0.68, fov 55.0),
    gun!("FG 42", Support, DE, mag 20, res 100, int 0.08, auto true, dmg 46.0, head 2.0, hip 0.058, ads 0.009, mov 0.04, bloom 0.007, kick 0.028, side 0.016, rel 2.7, rele 3.1, fall 0.85, fov 48.0),
    gun!("M1903 Springfield", Rifle, US, mag 5, res 30, int 1.1, auto false, dmg 125.0, head 2.0, hip 0.06, ads 0.0008, mov 0.035, bloom 0.0, kick 0.07, side 0.014, rel 2.4, rele 2.8, fall 1.0, fov 40.0),
    gun!("MG42", Mounted, DE, mag 999, res 0, int 0.05, auto true, dmg 46.0, head 2.0, hip 0.007, ads 0.004, mov 0.0, bloom 0.002, kick 0.0018, side 0.0005, rel 1.0, rele 1.0, fall 0.9, fov 50.0),
    gun!("M1919 Browning", Mounted, US, mag 999, res 0, int 0.11, auto true, dmg 46.0, head 2.0, hip 0.006, ads 0.003, mov 0.0, bloom 0.002, kick 0.0015, side 0.0005, rel 1.0, rele 1.0, fall 0.9, fov 50.0),
    gun!("Vickers", Mounted, UK, mag 999, res 0, int 0.12, auto true, dmg 46.0, head 2.0, hip 0.006, ads 0.003, mov 0.0, bloom 0.002, kick 0.0015, side 0.0005, rel 1.0, rele 1.0, fall 0.9, fov 50.0),
    gun!("Maxim", Mounted, RU, mag 999, res 0, int 0.1, auto true, dmg 46.0, head 2.0, hip 0.006, ads 0.003, mov 0.0, bloom 0.002, kick 0.0015, side 0.0005, rel 1.0, rele 1.0, fall 0.9, fov 50.0),
    gun!("Nagant M1895", Pistol, RU, mag 7, res 28, int 0.27, auto false, dmg 40.0, head 2.0, hip 0.033, ads 0.010, mov 0.02, bloom 0.006, kick 0.034, side 0.012, rel 2.8, rele 3.0, fall 0.6, fov 62.0),
    gun!("Winchester M1897", Shotgun, US, mag 6, res 24, int 0.85, auto false, dmg 21.0, head 1.5, hip 0.012, ads 0.004, mov 0.012, bloom 0.0, kick 0.085, side 0.016, rel 2.8, rele 3.4, fall 0.35, fov 58.0),
    gun!("Winchester M1897", Shotgun, UK, mag 6, res 24, int 0.85, auto false, dmg 21.0, head 1.5, hip 0.012, ads 0.004, mov 0.012, bloom 0.0, kick 0.085, side 0.016, rel 2.8, rele 3.4, fall 0.35, fov 58.0),
    gun!("Winchester M1897", Shotgun, RU, mag 6, res 24, int 0.85, auto false, dmg 21.0, head 1.5, hip 0.012, ads 0.004, mov 0.012, bloom 0.0, kick 0.085, side 0.016, rel 2.8, rele 3.4, fall 0.35, fov 58.0),
    gun!("Winchester M1897", Shotgun, DE, mag 6, res 24, int 0.85, auto false, dmg 21.0, head 1.5, hip 0.012, ads 0.004, mov 0.012, bloom 0.0, kick 0.085, side 0.016, rel 2.8, rele 3.4, fall 0.35, fov 58.0),
    gun!("Bazooka M1", Rocket, US, mag 1, res 2, int 1.0, auto false, dmg 260.0, head 1.0, hip 0.05, ads 0.004, mov 0.04, bloom 0.0, kick 0.05, side 0.02, rel 3.4, rele 3.4, fall 1.0, fov 52.0),
    gun!("PIAT", Rocket, UK, mag 1, res 2, int 1.0, auto false, dmg 260.0, head 1.0, hip 0.05, ads 0.004, mov 0.04, bloom 0.0, kick 0.05, side 0.02, rel 3.4, rele 3.4, fall 1.0, fov 52.0),
    gun!("Panzerfaust", Rocket, RU, mag 1, res 2, int 1.0, auto false, dmg 260.0, head 1.0, hip 0.05, ads 0.004, mov 0.04, bloom 0.0, kick 0.05, side 0.02, rel 3.4, rele 3.4, fall 1.0, fov 52.0),
    gun!("Panzerschreck", Rocket, DE, mag 1, res 2, int 1.0, auto false, dmg 260.0, head 1.0, hip 0.05, ads 0.004, mov 0.04, bloom 0.0, kick 0.05, side 0.02, rel 3.4, rele 3.4, fall 1.0, fov 52.0),
];

/// Ametralladora montada de cada nación.
/// Clases de zombi. Viajan en `PlayerInfo::level`, que a ellos no les sirve de otra cosa.
pub mod zkind {
    pub const WALKER: u8 = 0;
    /// Sin fuerzas en las piernas: se arrastra, y cuesta verlo y acertarle
    pub const CRAWLER: u8 = 1;
    /// Grande y lento, pega fuerte y aguanta mucho
    pub const BRUTE: u8 = 2;
    /// El gigante de cada décima oleada
    pub const GIANT: u8 = 3;

    /// Tamaño respecto a una persona
    pub fn size(kind: u8) -> f32 {
        [1.0, 1.0, 1.28, 1.7][(kind as usize).min(3)]
    }

    /// Qué sale en la oleada `wave`, con `luck` de 0 a 1.
    pub fn pick(wave: u16, luck: f32) -> u8 {
        let w = wave as f32;
        let crawl = ((w - 1.0) * 0.06).clamp(0.0, 0.18);
        let brute = ((w - 3.0) * 0.03).clamp(0.0, 0.16);
        if luck < crawl { CRAWLER } else if luck < crawl + brute { BRUTE } else { WALKER }
    }
}

/// «Arma» especial de las cajas de munición que dejan los zombis.
pub const AMMO_BOX: u8 = 254;
/// Cartuchera que deja cada caído: un cargador para cada arma de quien la coge.
pub const AMMO_POUCH: u8 = 253;
/// Radio para pedir artillería (en `DropInfo::gun`)
pub const FIELD_RADIO: u8 = 252;
/// ¿Es un arma lo que hay en el suelo?
pub fn is_gun(drop: u8) -> bool {
    drop < FIELD_RADIO
}

pub fn mounted_gun(n: u8) -> u8 {
    nation_gun(if n == nation::ZOMBIE { nation::DE } else { n }, GunKind::Mounted)
}

/// Distancia a la que se puede coger una ametralladora montada o dar un culatazo.
pub const MOUNT_RANGE: f32 = 1.4;
pub const MELEE_RANGE: f32 = 2.3;
pub const MELEE_DAMAGE: f32 = 135.0;
/// Giro máximo de una ametralladora montada a cada lado (radianes)
pub const MOUNT_ARC: f32 = std::f32::consts::FRAC_PI_2;
/// Lo que se tarda en levantarla en vilo y lo que se anda con ella a cuestas (m/s)
pub const LIFT_TIME: f32 = 1.2;
pub const CARRY_SPEED: f32 = 1.4;

pub const CLAWS: u8 = 23;

/// Todas las armas que se llevan en la mano, por ejércitos.
pub static TRAINING_GUNS: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| (0..4).flat_map(Loadout::carryable).collect());

pub fn gun(id: u8) -> &'static GunDef {
    &GUNS[(id as usize).min(GUNS.len() - 1)]
}

/// Recarga de una en una: lo que se tarda en empezar y en acabar.
pub const LOAD_IN: f32 = 0.35;
pub const LOAD_OUT: f32 = 0.50;

/// Segundos por cartucho en las armas que se cargan de uno en uno.
pub fn one_by_one(d: &GunDef) -> Option<f32> {
    match d.kind {
        GunKind::Shotgun => Some(0.50),
        _ if d.name == "Nagant M1895" => Some(0.36),
        _ => None,
    }
}

/// Lo que se tarda en recargar `n` cartuchos (o el cargador entero, `empty` si no quedaba nada).
pub fn reload_secs(d: &GunDef, n: u32, empty: bool) -> f32 {
    match one_by_one(d) {
        Some(each) => LOAD_IN + each * n as f32 + LOAD_OUT,
        None if empty => d.reload_empty,
        None => d.reload,
    }
}

/// Sitio de cada tipo de arma en el equipo: 0 corta, 1 larga, 2 pistola.
pub fn slot_of(kind: GunKind) -> usize {
    match kind {
        GunKind::Smg | GunKind::Shotgun => 0,
        GunKind::Pistol => 2,
        _ => 1,
    }
}

/// Qué armas se pueden llevar. Lo fija quien crea la partida: un tipo y, sumándole
/// `ANY_ARMY`, de cualquier ejército.
pub mod arms {
    /// Lo de siempre: una corta y una larga
    pub const CLASSIC: u8 = 0;
    /// Cualquiera en los dos huecos
    pub const ALL: u8 = 1;
    pub const PISTOLS: u8 = 2;
    pub const SMGS: u8 = 3;
    pub const RIFLES: u8 = 4;
    pub const SNIPERS: u8 = 5;
    pub const SHOTGUNS: u8 = 6;
    pub const SUPPORT: u8 = 7;
    pub const COUNT: u8 = 8;
    pub const ANY_ARMY: u8 = 16;
    pub const NAMES: [&str; COUNT as usize] = ["Una corta y una larga", "Todas", "Solo pistolas", "Solo subfusiles", "Solo fusiles", "Solo francotirador", "Solo escopetas", "Solo ametralladoras"];
    /// Como se escriben en las opciones del servidor
    pub const SHORT: [&str; COUNT as usize] = ["clasicas", "todas", "pistolas", "subfusiles", "fusiles", "francotirador", "escopetas", "ametralladoras"];
}

/// ¿Entra un arma de ese tipo en el hueco `slot` con la regla `rule`?
fn fits(rule: u8, kind: GunKind, slot: usize) -> bool {
    match rule % arms::ANY_ARMY {
        arms::ALL => true,
        arms::PISTOLS => kind == GunKind::Pistol,
        arms::SMGS => kind == GunKind::Smg,
        arms::RIFLES => matches!(kind, GunKind::Rifle | GunKind::Semi),
        arms::SNIPERS => kind == GunKind::Sniper,
        arms::SHOTGUNS => kind == GunKind::Shotgun,
        arms::SUPPORT => kind == GunKind::Support,
        _ => slot_of(kind) == slot,
    }
}

/// Armas entre las que se elige para el hueco `slot` (0 o 1) con la regla `rule`, las propias
/// primero. Si el ejército no tiene ninguna de ese tipo, valen las de los demás: nadie se queda sin arma.
pub fn choices(rule: u8, nat: u8, slot: usize) -> Vec<u8> {
    let mut all: Vec<u8> = Loadout::carryable(nat).into_iter().filter(|&g| fits(rule, gun(g).kind, slot)).collect();
    if rule & arms::ANY_ARMY != 0 || all.is_empty() {
        all.extend(TRAINING_GUNS.iter().filter(|&&g| gun(g).nation != nat && fits(rule, gun(g).kind, slot)));
    }
    all
}

/// Hueco en el que entra un arma del suelo llevando en la mano la de `hand`, si la regla la
/// admite. Las del enemigo valen siempre: para eso son un botín.
pub fn pickup_slot(rule: u8, g: u8, hand: u8) -> Option<usize> {
    let hand = hand.min(1) as usize;
    [hand, 1 - hand].into_iter().find(|&k| TRAINING_GUNS.contains(&g) && fits(rule, gun(g).kind, k))
}

/// Primera arma de una nación con ese tipo.
pub fn nation_gun(n: u8, kind: GunKind) -> u8 {
    GUNS.iter().position(|g| g.nation == n && g.kind == kind).unwrap_or(0) as u8
}

// ----------------------------------------------------------------------
// Clases y ventajas
// ----------------------------------------------------------------------

/// Tipos de arma principal de cada clase: fusilero, asalto, apoyo y francotirador.
pub const CLASSES: [&[GunKind]; 4] =
    [&[GunKind::Rifle, GunKind::Semi], &[GunKind::Smg, GunKind::Shotgun], &[GunKind::Support, GunKind::Rocket], &[GunKind::Sniper]];

pub mod perk {
    pub const NONE: u8 = 0;
    pub const GRENADIER: u8 = 1;
    pub const LUNGS: u8 = 2;
    pub const BANDOLIER: u8 = 3;
    pub const QUICK_HANDS: u8 = 4;
    pub const STEADY: u8 = 5;
    pub const TOUGH: u8 = 6;
    pub const COUNT: u8 = 7;
}

/// (nombre, descripción)
pub fn perk_info(p: u8) -> (&'static str, &'static str) {
    match p {
        perk::GRENADIER => ("Granadero", "Una granada más"),
        perk::LUNGS => ("Pulmones de acero", "Corres el doble de tiempo"),
        perk::BANDOLIER => ("Cartucheras", "La mitad más de munición"),
        perk::QUICK_HANDS => ("Manos rápidas", "Recargas un 30 % más rápido"),
        perk::STEADY => ("Pulso firme", "Menos dispersión al moverte y mira más quieta"),
        perk::TOUGH => ("Piel dura", "Las balas te hacen un 20 % menos de daño"),
        _ => ("Sin ventaja", ""),
    }
}

/// Equipamiento elegido por el jugador antes de aparecer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loadout {
    /// Con qué clase sale a la calle: la de asalto, con la corta en la mano; las demás, con la larga
    pub class: u8,
    pub perk: u8,
    /// Arma corta, arma larga y pistola (255 = la de siempre de la nación). La pistola solo se
    /// elige en el entrenamiento; en la partida la pone el servidor
    pub guns: [u8; 3],
}

impl Default for Loadout {
    fn default() -> Self {
        Loadout { class: 1, perk: perk::NONE, guns: [255; 3] }
    }
}

impl Loadout {
    /// Armas válidas de la clase para una nación (en orden).
    pub fn options(class: u8, nat: u8) -> Vec<u8> {
        let kinds = CLASSES[(class as usize).min(CLASSES.len() - 1)];
        (0..GUNS.len() as u8).filter(|&g| GUNS[g as usize].nation == nat && kinds.contains(&GUNS[g as usize].kind)).collect()
    }
    /// Todas las armas que puede llevar un soldado de una nación (sin las montadas).
    pub fn carryable(nat: u8) -> Vec<u8> {
        (0..GUNS.len() as u8).filter(|&g| GUNS[g as usize].nation == nat && !matches!(GUNS[g as usize].kind, GunKind::Mounted | GunKind::Melee)).collect()
    }

    /// Las tres armas (corta, larga y pistola) y las granadas para una nación.
    pub fn resolve(&self, nat: u8) -> ([u8; 3], u8) {
        self.resolve_in(arms::CLASSIC, nat)
    }

    /// Lo mismo con la regla de armas de la partida.
    pub fn resolve_in(&self, rule: u8, nat: u8) -> ([u8; 3], u8) {
        if nat == nation::ZOMBIE {
            return ([CLAWS; 3], 0);
        }
        let mut guns = [0, 1, 2].map(|slot| {
            // La pistola de reserva va aparte: no depende del tipo de armas de la partida
            let all = choices(if slot == 2 { rule & arms::ANY_ARMY } else { rule }, nat, slot);
            let usual = nation_gun(nat, [GunKind::Smg, GunKind::Rifle, GunKind::Pistol][slot]);
            // Si el arma no vale aquí (al cambiar de bando), la equivalente; si no, la de siempre
            let same = GUNS.get(self.guns[slot] as usize).filter(|d| rule % arms::ANY_ARMY != 0 || slot_of(d.kind) == slot).and_then(|d| all.iter().copied().find(|&g| gun(g).kind == d.kind));
            [Some(self.guns[slot]), same, Some(usual)].into_iter().flatten().find(|g| all.contains(g)).unwrap_or(all[slot % all.len()])
        });
        // Dos iguales no sirven de nada
        if guns[0] == guns[1] {
            guns[1] = choices(rule, nat, 1).into_iter().find(|&g| g != guns[0]).unwrap_or(guns[1]);
        }
        let mut g = if matches!(gun(guns[1]).kind, GunKind::Support | GunKind::Sniper) { 1 } else { 2 };
        if self.perk == perk::GRENADIER {
            g += 1;
        }
        (guns, g)
    }
}

/// Botones de un comando. Los marcados "flanco" solo están activos en el
/// comando en que se pulsaron.
pub mod btn {
    pub const FIRE: u16 = 1;
    pub const FIRE_PRESSED: u16 = 2; // flanco
    pub const ADS: u16 = 4;
    pub const JUMP: u16 = 8; // flanco
    pub const CROUCH: u16 = 16;
    pub const SPRINT: u16 = 32;
    pub const RELOAD: u16 = 64; // flanco
    pub const GRENADE: u16 = 128; // flanco
    pub const USE: u16 = 256;
    /// Culatazo o cuchillada (flanco)
    pub const MELEE: u16 = 512;
    /// Granada de humo (flanco)
    pub const SMOKE: u16 = 1024;
    /// Coger o soltar una ametralladora montada (flanco)
    pub const MOUNT: u16 = 2048;
    pub const PRONE: u16 = 4096;
    /// Que los bots cercanos le sigan, o que dejen de hacerlo (flanco)
    pub const ORDER: u16 = 8192;
    /// Dejar la carga explosiva (flanco)
    pub const CHARGE: u16 = 16384;
    /// Mirar por los prismáticos
    pub const GLASS: u16 = 32768;
}

/// Un paso de entrada del jugador (uno por tick de 1/60 s).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cmd {
    pub seq: u32,
    /// Tick del servidor que el cliente estaba viendo (para compensar el lag).
    pub view_tick: u32,
    pub yaw: f32,
    pub pitch: f32,
    pub fwd: i8,
    pub strafe: i8,
    pub buttons: u16,
    pub slot: u8,
}

impl Cmd {
    pub fn has(&self, b: u16) -> bool {
        self.buttons & b != 0
    }
    pub fn fwd_f(&self) -> f32 {
        self.fwd as f32 / 127.0
    }
    pub fn strafe_f(&self) -> f32 {
        self.strafe as f32 / 127.0
    }
    pub fn axis(v: f32) -> i8 {
        (v.clamp(-1.0, 1.0) * 127.0).round() as i8
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ammo {
    pub mag: u32,
    pub reserve: u32,
}

/// Estado de un jugador que se simula (y se predice en su propio cliente).
#[derive(Clone, Debug, PartialEq)]
pub struct PState {
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub side: u8,
    pub grounded: bool,
    pub crouching: bool,
    pub prone: bool,
    /// Postura, con sus pasos intermedios: 0 de pie, 1 agachado, 2 tumbado
    pub crouch: f32,
    pub sprinting: bool,
    pub stamina: f32,
    pub ammo: [Ammo; 3],
    /// Arma corta, arma larga y pistola (índices de `GUNS`)
    pub guns: [u8; 3],
    pub nation: u8,
    pub perk: u8,
    pub slot: u8,
    pub cooldown: f32,
    pub reload_t: f32,
    pub reload_total: f32,
    pub switch_t: f32,
    pub throw_t: f32,
    pub grenades: u8,
    pub smokes: u8,
    /// Cargas explosivas, y ataques de artillería que puede pedir con la radio
    pub charges: u8,
    pub strikes: u8,
    /// Mirando por los prismáticos: ni dispara ni corre
    pub glass: bool,
    /// Tiempo que falta del culatazo en curso
    pub melee_t: f32,
    /// Ametralladora montada que se está usando (255 = ninguna)
    pub mounted: u8,
    /// Ametralladora que se lleva a cuestas (255 = ninguna)
    pub carrying: u8,
    /// Calor del cañón de la ametralladora montada (1 = recalentada)
    pub heat: f32,
    pub overheated: bool,
    pub ads: f32,
    pub bloom: f32,
    pub moving: f32,
    pub bob: f32,
    /// Ocupado colocando/desactivando la bomba: no se puede mover ni disparar.
    pub busy: bool,
}

impl PState {
    /// El arma que sale al pedir la de `want`: la corta o la larga, si le quedan balas; si no,
    /// la otra. La pistola no se elige: sale sola cuando las dos están vacías.
    pub fn slot_for(&self, want: u8) -> u8 {
        let left = |k: u8| k < 2 && self.ammo[k as usize].mag + self.ammo[k as usize].reserve > 0;
        [want, 0, 1].into_iter().find(|&k| left(k)).unwrap_or(2)
    }

    /// Entrenamiento: reserva, granadas y humo siempre llenos (recargar, se recarga).
    pub fn refill(&mut self) {
        for k in 0..3 {
            self.ammo[k].reserve = gun(self.guns[k]).start_reserve;
        }
        self.grenades = 3;
        self.smokes = 1;
        self.charges = 1;
        self.strikes = 1;
    }

    /// Jugador con las armas de siempre de su bando.
    pub fn new(pos: V3, yaw: f32, side: u8) -> PState {
        let n = if side == AXIS { nation::DE } else { nation::US };
        let mut p = PState::equip(pos, yaw, side, n, &Loadout::default());
        p.grenades = START_GRENADES;
        p
    }

    /// Jugador con el equipamiento elegido.
    pub fn equip(pos: V3, yaw: f32, side: u8, nat: u8, lo: &Loadout) -> PState {
        PState::equip_in(arms::CLASSIC, pos, yaw, side, nat, lo)
    }

    /// Lo mismo con la regla de armas de la partida.
    pub fn equip_in(rule: u8, pos: V3, yaw: f32, side: u8, nat: u8, lo: &Loadout) -> PState {
        let (guns, grenades) = lo.resolve_in(rule, nat);
        let extra = if lo.perk == perk::BANDOLIER { 1.5 } else { 1.0 };
        let a = |k: usize| {
            let d = gun(guns[k]);
            Ammo { mag: d.mag, reserve: (d.start_reserve as f32 * extra) as u32 }
        };
        PState {
            pos,
            vel: V3::ZERO,
            yaw,
            pitch: 0.0,
            side,
            grounded: true,
            crouching: false,
            prone: false,
            crouch: 0.0,
            sprinting: false,
            stamina: 4.0,
            ammo: [a(0), a(1), a(2)],
            guns,
            nation: nat,
            perk: lo.perk,
            slot: (lo.class != 1) as u8,
            cooldown: 0.0,
            reload_t: 0.0,
            reload_total: 1.0,
            switch_t: 0.0,
            throw_t: 0.0,
            grenades,
            smokes: if nat == nation::ZOMBIE { 0 } else { 1 },
            charges: if nat == nation::ZOMBIE { 0 } else { 1 },
            strikes: 0,
            glass: false,
            melee_t: 0.0,
            mounted: NO_TURRET,
            carrying: NO_TURRET,
            heat: 0.0,
            overheated: false,
            ads: 0.0,
            bloom: 0.0,
            moving: 0.0,
            bob: 0.0,
            busy: false,
        }
    }
    pub fn gun_id(&self) -> u8 {
        if self.mounted != NO_TURRET || self.is_carrying() {
            return mounted_gun(self.nation);
        }
        self.guns[(self.slot as usize).min(2)]
    }
    pub fn is_mounted(&self) -> bool {
        self.mounted != NO_TURRET
    }
    pub fn is_carrying(&self) -> bool {
        self.carrying != NO_TURRET
    }
    pub fn max_stamina(&self) -> f32 {
        if self.perk == perk::LUNGS {
            8.0
        } else {
            4.0
        }
    }
    pub fn eye(&self) -> V3 {
        self.pos + V3::UP * stance(STAND_EYE, CROUCH_EYE, PRONE_EYE, self.crouch)
    }
    pub fn height(&self) -> f32 {
        stance(STAND_H, CROUCH_H, PRONE_H, self.crouch)
    }
    pub fn forward(&self) -> V3 {
        V3::from_yaw_pitch(self.yaw, self.pitch)
    }
    pub fn right(&self) -> V3 {
        V3::right_of_yaw(self.yaw)
    }
    pub fn gun(&self) -> &'static GunDef {
        gun(self.gun_id())
    }
    pub fn spread(&self) -> f32 {
        let d = self.gun();
        let mut s = lerp(d.spread_hip, d.spread_ads, self.ads)
            + self.moving * d.spread_move * (1.0 - 0.7 * self.ads) * if self.perk == perk::STEADY { 0.5 } else { 1.0 }
            + self.bloom;
        if !self.grounded {
            s += 0.06;
        }
        if self.prone {
            s *= 0.5;
        } else if self.crouching {
            s *= 0.75;
        }
        s
    }
    fn hands(&self) -> f32 {
        if self.perk == perk::QUICK_HANDS { 0.7 } else { 1.0 }
    }
    /// Cartuchos que se van a meter en la recarga en curso.
    pub fn rounds(&self) -> u32 {
        let a = &self.ammo[self.slot as usize];
        one_by_one(self.gun()).map_or(self.gun().mag.saturating_sub(a.mag).min(a.reserve), |each| ((self.reload_total / self.hands() - LOAD_IN - LOAD_OUT) / each).round().max(0.0) as u32)
    }
    /// Avance de la recarga (0..1), si se está recargando.
    pub fn reloading(&self) -> Option<f32> {
        (self.reload_t > 0.0).then(|| 1.0 - self.reload_t / self.reload_total)
    }
    pub fn lowered(&self) -> f32 {
        if self.is_carrying() {
            return 0.25 + 0.75 * (self.switch_t / LIFT_TIME).min(1.0);
        }
        let mut l = 0.0f32;
        if self.switch_t > 0.0 {
            l = l.max((self.switch_t / 0.5 * PI).sin().abs());
        }
        if self.throw_t > 0.0 {
            l = l.max((self.throw_t / 0.8 * PI).sin());
        }
        if self.is_mounted() {
            l = 0.0;
        }
        if self.busy {
            l = 1.0;
        }
        l
    }
}

pub const NO_TURRET: u8 = 255;

#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome {
    /// (origen, dirección con dispersión aplicada)
    pub shot: Option<(V3, V3)>,
    pub throw: Option<(V3, V3)>,
    /// La granada lanzada es de humo
    pub smoke: bool,
    /// Lo lanzado es la carga explosiva
    pub charge: bool,
    /// Pide artillería ahí: (ojo, dirección)
    pub strike: Option<(V3, V3)>,
    /// Ha llegado al suelo a esta velocidad
    pub land: f32,
    /// Culatazo: (ojo, dirección)
    pub melee: Option<(V3, V3)>,
    /// Ha cogido (Some(true)) o soltado (Some(false)) una ametralladora
    pub mount: Option<bool>,
    /// Ha dejado fija la ametralladora que llevaba: (cuál, dónde)
    pub place: Option<(u8, Turret)>,
    pub reload: bool,
    pub ping: bool,
    pub dry: bool,
    pub switched: bool,
    /// Retroceso vertical a aplicar a la vista (radianes).
    pub kick: f32,
}

/// Avanza un jugador un tick con un comando. Determinista salvo la dispersión.
pub fn step(world: &World, p: &mut PState, cmd: &Cmd, rng: &mut Rng) -> Outcome {
    let dt = DT;
    let mut out = Outcome::default();
    p.yaw = wrap_angle(cmd.yaw);
    p.pitch = cmd.pitch.clamp(-1.45, 1.45);
    p.bloom = (p.bloom - dt * 0.08).max(0.0);
    p.cooldown -= dt;
    p.switch_t = (p.switch_t - dt).max(0.0);
    p.throw_t = (p.throw_t - dt).max(0.0);
    p.melee_t = (p.melee_t - dt).max(0.0);
    p.heat = (p.heat - dt * 0.12).max(0.0);
    if p.overheated && p.heat < 0.35 {
        p.overheated = false;
    }

    // Ametralladora montada: coger y soltar
    if cmd.has(btn::MOUNT) && !p.busy {
        if p.is_carrying() {
            if let Some(t) = world.turret_spot(p.pos, p.yaw).filter(|_| p.switch_t <= 0.0 && p.grounded) {
                out.place = Some((p.carrying, t));
                out.mount = Some(false);
                p.carrying = NO_TURRET;
                p.switch_t = 0.5;
            }
        } else if p.is_mounted() {
            let t = world.turrets.get(p.mounted as usize).copied();
            p.mounted = NO_TURRET;
            if let Some(t) = t {
                p.pos = t.stand - V3::from_yaw(t.yaw) * 0.15;
            }
            p.switch_t = 0.3;
            out.mount = Some(false);
        } else if let Some(k) = world.turrets.iter().position(|t| !t.carried && t.stand.dist_flat(p.pos) < MOUNT_RANGE && (t.stand.y - p.pos.y).abs() < 0.8) {
            p.mounted = k as u8;
            p.reload_t = 0.0;
            p.crouching = false;
            p.prone = false;
            p.switch_t = 0.35;
            out.mount = Some(true);
        }
    }
    // Levantarla para llevársela a otro sitio
    if cmd.has(btn::RELOAD) && p.is_mounted() && !p.busy {
        p.pos = world.turrets.get(p.mounted as usize).map_or(p.pos, |t| t.stand);
        p.carrying = std::mem::replace(&mut p.mounted, NO_TURRET);
        p.switch_t = LIFT_TIME;
        p.ads = 0.0;
        out.mount = Some(false);
    }
    if let Some(t) = world.turrets.get(p.mounted as usize).copied() {
        // Quieto detrás del arma, con el giro limitado
        p.vel = V3::ZERO;
        p.grounded = true;
        p.sprinting = false;
        p.crouch = approach(p.crouch, 0.0, dt * 7.0);
        let rel = wrap_angle(p.yaw - t.yaw).clamp(-MOUNT_ARC, MOUNT_ARC);
        p.yaw = wrap_angle(t.yaw + rel);
        p.pos = world.gunner_spot(&t, p.yaw);
        p.pitch = p.pitch.clamp(-0.5, 0.45);
        p.ads = approach(p.ads, if cmd.has(btn::ADS) { 1.0 } else { 0.0 }, dt * 6.0);
        p.moving = 0.0;
        let def = p.gun();
        if cmd.has(btn::FIRE) && p.cooldown <= 0.0 && !p.overheated && p.switch_t <= 0.0 {
            p.cooldown = def.interval;
            p.heat += def.interval * 0.32 + 0.012;
            if p.heat >= 1.0 {
                p.heat = 1.0;
                p.overheated = true;
            }
            let spread = lerp(def.spread_hip, def.spread_ads, p.ads) + p.heat * 0.004;
            let f = p.forward();
            let r = p.right();
            let up = r.cross(f).norm();
            let a = rng.range(0.0, 2.0 * PI);
            let rr = spread * rng.f().sqrt();
            let dir = (f + r * (rr * a.cos()) + up * (rr * a.sin())).norm();
            out.shot = Some((p.eye(), dir));
            out.kick = def.kick;
        }
        if cmd.has(btn::JUMP) {
            p.mounted = NO_TURRET;
            p.pos = t.stand - V3::from_yaw(t.yaw) * 0.15;
            out.mount = Some(false);
        }
        return out;
    }

    // Con la ametralladora a cuestas solo se anda, de pie y despacio
    let carrying = p.is_carrying();
    let only_walk = Cmd { buttons: cmd.buttons & !(btn::SPRINT | btn::ADS | btn::CROUCH | btn::PRONE | btn::JUMP), ..*cmd };
    let cmd = if carrying { &only_walk } else { cmd };
    let still = p.busy || carrying && p.switch_t > 0.0;
    let fwd_in = if still { 0.0 } else { cmd.fwd_f() };
    let strafe_in = if still { 0.0 } else { cmd.strafe_f() };

    // Agacharse
    p.glass = cmd.has(btn::GLASS) && !carrying && !p.busy && p.reload_t <= 0.0 && p.throw_t <= 0.0;
    let can_stand = world.body_free(p.pos, PLAYER_R, STAND_H);
    if cmd.has(btn::CROUCH) {
        p.crouching = true;
    } else if p.crouching && can_stand {
        p.crouching = false;
    }
    // Tumbarse cuesta más que agacharse; para levantarse hace falta sitio
    if cmd.has(btn::PRONE) && p.grounded {
        p.prone = true;
    } else if p.prone && !cmd.has(btn::PRONE) && world.body_free(p.pos, PLAYER_R, CROUCH_H) {
        p.prone = false;
    }
    let low = if p.prone { 2.0 } else if p.crouching || !can_stand && p.crouch > 1.0 { 1.0 } else { 0.0 };
    p.crouch = approach(p.crouch, low, dt * if p.prone || p.crouch > 1.0 { 3.5 } else { 7.0 });

    // Correr
    p.sprinting = cmd.has(btn::SPRINT)
        && fwd_in > 0.5
        && !p.crouching
        && !p.glass
        && p.crouch < 1.0
        && p.stamina > 0.05
        && p.reload_t <= 0.0
        && !cmd.has(btn::ADS)
        && !cmd.has(btn::FIRE);
    if p.sprinting || carrying && fwd_in.abs() + strafe_in.abs() > 0.1 {
        p.stamina = (p.stamina - dt).max(0.0);
    } else {
        p.stamina = (p.stamina + dt * 0.6).min(p.max_stamina());
    }
    let ads_target = if cmd.has(btn::ADS) && p.reload_t <= 0.0 && p.switch_t <= 0.0 && !p.sprinting && !p.busy && !p.glass {
        1.0
    } else {
        0.0
    };
    p.ads = approach(p.ads, ads_target, dt * 6.0);

    // Movimiento
    let fwd = V3::from_yaw(p.yaw);
    let right = p.right();
    let mut wish = fwd * fwd_in + right * strafe_in;
    if wish.len() > 1.0 {
        wish = wish.norm();
    }
    let speed = if carrying {
        CARRY_SPEED
    } else if p.sprinting {
        6.8
    } else if p.crouch > 1.0 {
        if p.nation == nation::ZOMBIE { 1.7 } else { 1.0 }
    } else if p.crouching {
        2.4
    } else {
        4.4
    } * (1.0 - 0.45 * if p.glass { 1.0 } else { p.ads })
        * match p.gun().kind {
            GunKind::Sniper if p.ads > 0.5 => 0.7,
            GunKind::Rocket => 0.85,
            _ => 1.0,
        };
    let target = wish * speed;
    let k = ((if p.grounded { 14.0 } else { 2.5 }) * dt).min(1.0);
    p.vel.x += (target.x - p.vel.x) * k;
    p.vel.z += (target.z - p.vel.z) * k;
    if cmd.has(btn::JUMP) && p.grounded && !p.busy && p.crouch < 1.0 + 1e-3 && !p.prone {
        if p.crouching {
            if can_stand {
                p.crouching = false;
            }
        } else {
            p.vel.y = 5.6;
            p.grounded = false;
        }
    }
    p.vel.y -= GRAVITY * dt;
    let delta = p.vel * dt;
    let (np, grounded, _) = world.move_body(p.pos, PLAYER_R, p.height(), delta);
    if delta.y > 0.0 && np.y - p.pos.y < delta.y * 0.5 {
        p.vel.y = 0.0;
    }
    let actual = (np - p.pos) / dt;
    p.vel.x = actual.x;
    p.vel.z = actual.z;
    p.grounded = grounded;
    if grounded && p.vel.y < 0.0 {
        out.land = -p.vel.y;
        p.vel.y = 0.0;
    }
    p.pos = np;
    let hs = p.vel.flat().len();
    p.moving = (hs / 4.4).min(1.0);
    if p.grounded {
        p.bob += hs * dt * 1.8;
    }
    if carrying {
        return out;
    }
    if p.glass {
        // Con las dos manos en los prismáticos solo se puede pedir artillería
        if cmd.has(btn::FIRE_PRESSED) && p.strikes > 0 {
            out.strike = Some((p.eye(), p.forward()));
        }
        return out;
    }

    // Cambio de arma
    let want_slot = cmd.slot.min(2);
    if want_slot != p.slot && p.throw_t <= 0.0 && !p.busy {
        p.slot = want_slot;
        p.switch_t = 0.5;
        p.reload_t = 0.0;
        p.cooldown = p.cooldown.max(0.25);
        out.switched = true;
    }

    // Recarga en curso
    if p.reload_t > 0.0 {
        let def = p.gun();
        let before = p.reload_total - p.reload_t;
        p.reload_t -= dt;
        if let Some(each) = one_by_one(def) {
            // Cada cartucho cuenta en cuanto entra; con uno dentro ya se puede disparar
            let k = p.hands();
            let inside = |t: f32| ((t / k - LOAD_IN) / each + 0.35).floor().max(0.0) as u32;
            let n = p.rounds();
            let more = inside(before + dt).min(n) - inside(before).min(n);
            let a = &mut p.ammo[p.slot as usize];
            let more = more.min(def.mag - a.mag.min(def.mag)).min(a.reserve);
            a.mag += more;
            a.reserve -= more;
            if a.mag > 0 && cmd.has(btn::FIRE_PRESSED) || p.reload_t <= 0.0 {
                p.reload_t = 0.0;
            }
        } else if p.reload_t <= 0.0 {
            p.reload_t = 0.0;
            let a = &mut p.ammo[p.slot as usize];
            let take = (def.mag - a.mag).min(a.reserve);
            a.mag += take;
            a.reserve -= take;
        }
    }

    let def = p.gun();
    let ready = p.reload_t <= 0.0 && p.switch_t <= 0.0 && p.throw_t <= 0.0 && p.melee_t <= 0.0 && !p.busy;
    let ammo = p.ammo[p.slot as usize];
    if ready
        && ammo.reserve > 0
        && ammo.mag < def.mag
        && (cmd.has(btn::RELOAD) || (ammo.mag == 0 && p.cooldown <= 0.0))
    {
        p.reload_total = reload_secs(def, (def.mag - ammo.mag).min(ammo.reserve), ammo.mag == 0) * p.hands();
        p.reload_t = p.reload_total;
        out.reload = true;
        return out;
    }

    let trigger = if def.auto { cmd.has(btn::FIRE) } else { cmd.has(btn::FIRE_PRESSED) };
    if trigger && ready && p.cooldown <= 0.0 {
        if ammo.mag > 0 {
            p.sprinting = false;
            p.ammo[p.slot as usize].mag -= 1;
            p.cooldown = def.interval;
            let spread = p.spread();
            p.bloom = (p.bloom + def.bloom).min(0.035);
            let f = p.forward();
            let r = p.right();
            let up = r.cross(f).norm();
            let a = rng.range(0.0, 2.0 * PI);
            let rr = spread * rng.f().sqrt();
            let dir = (f + r * (rr * a.cos()) + up * (rr * a.sin())).norm();
            out.shot = Some((p.eye(), dir));
            out.kick = def.kick * (1.0 - 0.4 * p.ads) * if p.prone { 0.6 } else if p.crouching { 0.8 } else { 1.0 };
            if def.name == "M1 Garand" && p.ammo[p.slot as usize].mag == 0 {
                out.ping = true;
            }
        } else if cmd.has(btn::FIRE_PRESSED) {
            out.dry = true;
        }
    }

    let smoke = cmd.has(btn::SMOKE) && p.smokes > 0;
    if (cmd.has(btn::GRENADE) && p.grenades > 0 || smoke) && ready {
        if smoke {
            p.smokes -= 1;
        } else {
            p.grenades -= 1;
        }
        p.throw_t = 0.8;
        let f = p.forward();
        let origin = p.eye() + f * 0.4 + p.right() * 0.2;
        let vel = f * 15.0 + V3::UP * 2.5 + p.vel.flat() * 0.5;
        out.throw = Some((origin, vel));
        out.smoke = smoke;
        return out;
    }

    // La carga se deja a los pies, un poco por delante
    if cmd.has(btn::CHARGE) && p.charges > 0 && ready {
        p.charges -= 1;
        p.throw_t = 0.8;
        let f = p.forward();
        out.throw = Some((p.eye() + f * 0.35, f * 4.5 + V3::UP * 1.2 + p.vel.flat() * 0.5));
        out.charge = true;
        return out;
    }

    // Culatazo o cuchillada
    if cmd.has(btn::MELEE) && p.melee_t <= 0.0 && p.throw_t <= 0.0 && !p.busy && def.kind != GunKind::Melee {
        p.melee_t = 0.75;
        p.reload_t = 0.0;
        p.cooldown = p.cooldown.max(0.55);
        out.melee = Some((p.eye(), V3::from_yaw_pitch(p.yaw, p.pitch)));
    }
    out
}

/// Dónde da una bala.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Head,
    Body,
    Legs,
}

/// Dónde está cada jugador, para dispararle: sitio, giro y postura.
pub type Body = (V3, f32, f32);

/// Primer punto de un jugador que toca un rayo, a menos de `max` metros.
pub fn struck(body: Body, eye: V3, dir: V3, max: f32) -> Option<(f32, Part)> {
    let (pos, yaw, crouch) = body;
    let mut best: Option<(f32, Part)> = None;
    let mut test = |b: Aabb, part: Part| {
        if let Some((t, _)) = b.ray(eye, dir, best.map_or(max, |b| b.0)) {
            if t < best.map_or(max, |b| b.0) {
                best = Some((t, part));
            }
        }
    };
    if crouch > 1.5 {
        // Tumbado: la cabeza delante y el cuerpo hacia atrás, a ras de suelo
        let f = V3::from_yaw(yaw);
        test(Aabb::cs(pos + f * 0.05 + V3::UP * 0.34, v3(0.32, 0.32, 0.32)), Part::Head);
        for (back, h, part) in [(0.35, 0.42, Part::Body), (0.80, 0.34, Part::Body), (1.30, 0.28, Part::Legs)] {
            test(Aabb::cs(pos - f * back + V3::UP * (h * 0.5), v3(0.52, h, 0.52)), part);
        }
        return best;
    }
    let h = stance(1.45, 0.95, 0.55, crouch);
    test(Aabb::cs(pos + V3::UP * stance(1.62, 1.12, 0.60, crouch), v3(0.32, 0.34, 0.32)), Part::Head);
    test(Aabb::cs(pos + V3::UP * (h * 0.5), v3(0.6, h, 0.6)), Part::Body);
    best.map(|(t, part)| {
        let low = part == Part::Body && eye.y + dir.y * t < pos.y + stance(0.78, 0.35, 0.0, crouch);
        (t, if low { Part::Legs } else { part })
    })
}

pub struct Grenade {
    pub id: u16,
    pub pos: V3,
    pub vel: V3,
    pub fuse: f32,
    pub owner: u8,
    pub side: u8,
    pub bounce_cd: f32,
    /// Nación de quien la lanzó (decide el modelo) y si es de humo
    pub nation: u8,
    pub smoke: bool,
    /// Cohete: vuela casi recto y estalla al chocar
    pub rocket: bool,
    /// Carga explosiva
    pub charge: bool,
}

/// Perdigones por disparo de escopeta y cuánto se abren (radianes)
pub const PELLETS: usize = 9;
/// Un tiro en las piernas hace menos daño.
pub const LEG_MULT: f32 = 0.75;
pub const PELLET_CONE: f32 = 0.05;
pub const ROCKET_SPEED: f32 = 42.0;

/// Física de una granada. Devuelve true si ha rebotado con fuerza.
pub fn grenade_step(world: &World, g: &mut Grenade, dt: f32) -> bool {
    let mut bounced = false;
    g.fuse -= dt;
    if g.rocket {
        g.vel.y -= 2.0 * dt;
        let (dir, d) = (g.vel.norm(), g.vel.len() * dt);
        let floor = g.pos.y + g.vel.y * dt < world.floor_at(g.pos);
        if let Some(t) = world.raycast(g.pos, dir, d) {
            g.pos += dir * (t - 0.05).max(0.0);
            g.fuse = 0.0;
        } else if floor {
            g.fuse = 0.0;
        } else {
            g.pos += dir * d;
        }
        return false;
    }
    g.bounce_cd -= dt;
    g.vel.y -= GRAVITY * dt;
    for axis in 0..3 {
        let mut np = g.pos;
        np.set(axis, np.get(axis) + g.vel.get(axis) * dt);
        let bb = Aabb::cs(np, v3(0.16, 0.16, 0.16));
        let hit = (axis == 1 && np.y < world.floor_at(np) + 0.08) || world.blocks.iter().any(|b| b.b.overlaps(&bb));
        if hit {
            let speed = g.vel.len();
            g.vel.set(axis, -g.vel.get(axis) * 0.35);
            for o in 0..3 {
                if o != axis {
                    g.vel.set(o, g.vel.get(o) * 0.7);
                }
            }
            if speed > 2.5 && g.bounce_cd <= 0.0 {
                g.bounce_cd = 0.15;
                bounced = true;
            }
        } else {
            g.pos = np;
        }
    }
    g.pos.y = g.pos.y.max(world.floor_at(g.pos) + 0.08);
    bounced
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La misma bala hace el mismo daño la dispare quien la dispare, y ningún
    /// ejército tiene un arma que mate mucho antes que las de su clase.
    #[test]
    fn el_dano_es_justo() {
        let by = |n: &str| GUNS.iter().find(|g| g.name == n).unwrap_or_else(|| panic!("{n}"));
        let shots = |g: &GunDef, k: f32| (MAX_HEALTH / (g.damage * k)).ceil() as i32;
        for same in [
            &["Thompson", "M3 Grease Gun"][..],
            &["MP40", "Sten", "Sten Mk V"],
            &["PPSh-41", "PPS-43"],
            &["Luger P08", "Walther P38"],
            &["M1 Garand", "Gewehr 43", "SVT-40"],
            &["BAR", "Bren", "DP-28", "FG 42", "MG42", "M1919 Browning", "Vickers", "Maxim"],
        ] {
            assert!(same.iter().all(|n| by(n).damage == by(same[0]).damage), "{same:?}");
        }
        for g in GUNS.iter() {
            let (body, leg) = (shots(g, 1.0), shots(g, LEG_MULT));
            let ttk = (body - 1) as f32 * g.interval;
            match g.kind {
                GunKind::Rifle if g.interval > 0.5 => assert!(body == 1 && leg == 2, "{}", g.name),
                GunKind::Sniper => assert!(body == 1 && leg == 1, "{}", g.name),
                GunKind::Rifle | GunKind::Semi => assert!(body == 2 && shots(g, g.head_mult) == 1, "{}", g.name),
                GunKind::Smg => assert!((3..=4).contains(&body) && (0.16..0.27).contains(&ttk), "{}: {ttk}", g.name),
                GunKind::Pistol => assert!((2..=3).contains(&body), "{}", g.name),
                GunKind::Support | GunKind::Mounted => assert!(body == 3, "{}", g.name),
                GunKind::Shotgun | GunKind::Rocket | GunKind::Melee => {}
            }
        }
    }

    #[test]
    fn la_escopeta_se_carga_cartucho_a_cartucho() {
        let w = World::village();
        let id = |n: &str| GUNS.iter().position(|g| g.name == n).unwrap() as u8;
        let mut rng = Rng::new(3);
        let spawn = || PState::equip(w.allied_spawns[0], 0.0, ALLIES, nation::US, &Loadout { class: 1, perk: 0, guns: [id("Winchester M1897"), 255, 255] });
        let press = |buttons: u16| Cmd { buttons, ..Default::default() };
        // Tiempo hasta acabar de recargar con `mag` cartuchos dentro
        let mut time = |mag: u32| {
            let mut p = spawn();
            p.ammo[0].mag = mag;
            let total = p.ammo[0].mag + p.ammo[0].reserve;
            let mut last = mag;
            step(&w, &mut p, &press(btn::RELOAD), &mut rng);
            let mut t = 0;
            while p.reload_t > 0.0 {
                step(&w, &mut p, &press(0), &mut rng);
                assert!(p.ammo[0].mag <= last + 1 && p.ammo[0].mag + p.ammo[0].reserve == total);
                last = p.ammo[0].mag;
                t += 1;
            }
            assert_eq!(p.ammo[0].mag, 6);
            t as f32 * DT
        };
        let (one, three, six) = (time(5), time(3), time(0));
        assert!(one < 1.5 && (three - one - 1.0).abs() < 0.05 && six > 3.5, "{one} {three} {six}");
        // A medio cargar, un disparo la interrumpe y sale con lo que haya
        let mut p = spawn();
        p.ammo[0].mag = 0;
        for _ in 0..(1.3 / DT) as u32 {
            step(&w, &mut p, &press(btn::RELOAD), &mut rng);
        }
        let had = p.ammo[0].mag;
        let out = step(&w, &mut p, &press(btn::FIRE | btn::FIRE_PRESSED), &mut rng);
        assert!((1..6).contains(&had) && out.shot.is_some() && p.reload_t <= 0.0 && p.ammo[0].mag == had - 1, "{had}");
    }

    #[test]
    fn al_cambiar_de_bando_se_conserva_el_tipo_de_arma() {
        let id = |n: &str| GUNS.iter().position(|g| g.name == n).unwrap() as u8;
        let lo = Loadout { class: 2, perk: 0, guns: [id("Winchester M1897"), id("Bazooka M1"), id("Nagant M1895")] };
        for (nat, long, pistol) in [(nation::US, "Bazooka M1", "Colt M1911"), (nation::DE, "Panzerschreck", "Luger P08"), (nation::UK, "PIAT", "Webley"), (nation::RU, "Panzerfaust", "Nagant M1895")] {
            let (g, _) = lo.resolve(nat);
            assert_eq!(g.map(|g| gun(g).name), ["Winchester M1897", long, pistol]);
            assert!(g.iter().all(|&g| gun(g).nation == nat));
        }
        // Cada arma en su sitio, aunque el cliente pida otra cosa; y sin elegir (255), las de siempre
        for guns in [[id("Colt M1911"), id("Thompson"), id("M1 Garand")], [255; 3], [200; 3]] {
            let (g, _) = Loadout { class: 1, perk: 0, guns }.resolve(nation::US);
            assert_eq!(g.map(|g| gun(g).name), ["Thompson", "M1 Garand", "Colt M1911"]);
        }
    }
}
