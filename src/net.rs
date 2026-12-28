//! Protocolo de red sobre UDP: serialización binaria y tipos de mensaje.

use crate::math::*;
use crate::sim::{Ammo, Cmd, PState};
use crate::world::Turret;

pub const PROTOCOL: u16 = 31;
pub const DEFAULT_PORT: u16 = 28960;
pub const MAGIC: [u8; 2] = *b"ED";
/// Una instantánea cada 2 ticks = 30 por segundo.
pub const SNAP_EVERY: u32 = 2;
/// Instantáneas que se guardan para mandar solo lo que cambia (segundo y pico)
pub const KEPT: usize = 40;
pub const MAX_PACKET: usize = 1400;
pub const MAX_PLAYERS: usize = 20;
pub const TIMEOUT_SECS: f32 = 10.0;

// ----------------------------------------------------------------------
// Escritura / lectura
// ----------------------------------------------------------------------

#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn new(kind: u8) -> W {
        let mut w = W(Vec::with_capacity(256));
        w.0.extend_from_slice(&MAGIC);
        w.u8(kind);
        w
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn bool(&mut self, v: bool) {
        self.0.push(v as u8);
    }
    pub fn i8(&mut self, v: i8) {
        self.0.push(v as u8);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn v3(&mut self, v: V3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    /// Sitio de otro jugador, redondeado a 4 mm: los bits que sobran quedan a cero y no viajan.
    fn spot(&mut self, v: V3) {
        for x in [v.x, v.y, v.z] {
            self.f32((x * 256.0).round() / 256.0);
        }
    }
    /// Sitio de un aviso, a 4 mm y en 9 bytes (hasta 32 km).
    fn near(&mut self, v: V3) {
        for x in [v.x, v.y, v.z] {
            let k = (x * 256.0).round().clamp(-8_388_607.0, 8_388_607.0) as i32;
            self.0.extend_from_slice(&k.to_le_bytes()[..3]);
        }
    }
    /// Ángulo en [-PI, PI] cuantizado a 16 bits.
    pub fn angle(&mut self, a: f32) {
        self.i16((wrap_angle(a) / std::f32::consts::PI * 32767.0) as i16);
    }
    pub fn str(&mut self, s: &str) {
        let b = s.as_bytes();
        let mut n = b.len().min(120);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.u8(n as u8);
        self.0.extend_from_slice(&b[..n]);
    }
}

pub struct R<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> R<'a> {
    /// Valida la cabecera y devuelve (tipo, lector).
    pub fn open(b: &'a [u8]) -> Option<(u8, R<'a>)> {
        if b.len() < 3 || b[0..2] != MAGIC {
            return None;
        }
        Some((b[2], R { b, p: 3 }))
    }
    /// Lo que queda por leer.
    pub fn rest(&self) -> &'a [u8] {
        &self.b[self.p..]
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.p + n > self.b.len() {
            return None;
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    pub fn bool(&mut self) -> Option<bool> {
        self.u8().map(|v| v != 0)
    }
    pub fn i8(&mut self) -> Option<i8> {
        self.u8().map(|v| v as i8)
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|s| u16::from_le_bytes([s[0], s[1]]))
    }
    pub fn i16(&mut self) -> Option<i16> {
        self.take(2).map(|s| i16::from_le_bytes([s[0], s[1]]))
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    pub fn f32(&mut self) -> Option<f32> {
        let v = self.take(4).map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))?;
        if v.is_finite() {
            Some(v)
        } else {
            None
        }
    }
    pub fn v3(&mut self) -> Option<V3> {
        Some(v3(self.f32()?, self.f32()?, self.f32()?))
    }
    fn near(&mut self) -> Option<V3> {
        let mut x = || self.take(3).map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 256.0);
        Some(v3(x()?, x()?, x()?))
    }
    pub fn angle(&mut self) -> Option<f32> {
        self.i16().map(|v| v as f32 / 32767.0 * std::f32::consts::PI)
    }
    pub fn str(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let s = self.take(n)?;
        Some(String::from_utf8_lossy(s).into_owned())
    }
}

/// Limpia un nombre de jugador o servidor.
pub fn clean_name(s: &str, max: usize) -> String {
    let t: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string();
    if t.is_empty() {
        "Soldado".to_string()
    } else {
        t
    }
}

// ----------------------------------------------------------------------
// Tipos de mensaje
// ----------------------------------------------------------------------

pub mod c2s {
    pub const CONNECT: u8 = 1;
    pub const CMDS: u8 = 2;
    pub const DISCONNECT: u8 = 3;
    pub const DISCOVER: u8 = 4;
    /// Trozos del mapa del anfitrión (ver `mapas.rs`)
    pub const MAP_GET: u8 = 5;
    /// Voz cifrada (ver `voz.rs`)
    pub const VOICE: u8 = 6;
}

pub mod s2c {
    pub const WELCOME: u8 = 1;
    pub const REJECT: u8 = 2;
    pub const SNAPSHOT: u8 = 3;
    pub const INFO: u8 = 4;
    pub const KICKED: u8 = 5;
    /// Los eventos que no caben en la instantánea
    pub const EVENTS: u8 = 6;
    /// En vez de WELCOME: antes hay que tener este mapa
    pub const MAP_INFO: u8 = 7;
    pub const MAP_DATA: u8 = 8;
    /// Voz cifrada: quién habla y lo que dice
    pub const VOICE: u8 = 9;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dm,
    Tdm,
    Sd,
    Ctf,
    /// Cuartel General
    Hq,
    /// Supervivencia cooperativa contra oleadas de zombis
    Zombies,
}

impl Mode {
    pub const ALL: [Mode; 6] = [Mode::Dm, Mode::Tdm, Mode::Sd, Mode::Ctf, Mode::Hq, Mode::Zombies];
    pub fn id(self) -> u8 {
        match self {
            Mode::Dm => 0,
            Mode::Tdm => 1,
            Mode::Sd => 2,
            Mode::Ctf => 3,
            Mode::Hq => 4,
            Mode::Zombies => 5,
        }
    }
    pub fn from_id(v: u8) -> Mode {
        match v {
            1 => Mode::Tdm,
            2 => Mode::Sd,
            3 => Mode::Ctf,
            4 => Mode::Hq,
            5 => Mode::Zombies,
            _ => Mode::Dm,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Dm => "Todos contra todos",
            Mode::Tdm => "Por equipos",
            Mode::Sd => "Buscar y destruir",
            Mode::Ctf => "Captura la bandera",
            Mode::Hq => "Cuartel General",
            Mode::Zombies => "Zombis",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Mode::Dm => "dm",
            Mode::Tdm => "tdm",
            Mode::Sd => "sd",
            Mode::Ctf => "ctf",
            Mode::Hq => "hq",
            Mode::Zombies => "zombis",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        Mode::ALL.iter().copied().find(|m| m.short().eq_ignore_ascii_case(s.trim()))
    }
    pub fn teams(self) -> bool {
        self != Mode::Dm
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Esperando jugadores: se juega libre, sin puntuar.
    Warmup,
    Playing,
    /// Fin de ronda (Buscar y destruir).
    RoundEnd,
    /// Fin de partida: marcador final antes del siguiente modo.
    Intermission,
}

impl Phase {
    pub fn id(self) -> u8 {
        match self {
            Phase::Warmup => 0,
            Phase::Playing => 1,
            Phase::RoundEnd => 2,
            Phase::Intermission => 3,
        }
    }
    pub fn from_id(v: u8) -> Phase {
        match v {
            1 => Phase::Playing,
            2 => Phase::RoundEnd,
            3 => Phase::Intermission,
            _ => Phase::Warmup,
        }
    }
}

pub mod weapon {
    // 0..GUNS.len(): índice de GUNS
    pub const GRENADE: u8 = 200;
    pub const BOMB: u8 = 201;
    pub const SUICIDE: u8 = 202;
    /// Mordisco o zarpazo de zombi
    pub const MELEE: u8 = 203;
    /// Culatazo o cuchillada
    pub const BASH: u8 = 204;
    /// Mortero perdido, artillería pedida por radio, carga explosiva y caída
    pub const MORTAR: u8 = 205;
    pub const ARTILLERY: u8 = 206;
    pub const CHARGE: u8 = 207;
    pub const FALL: u8 = 208;
}

/// Estado del Cuartel General.
pub mod hq_state {
    /// Sin cuartel (entre uno y el siguiente)
    pub const NONE: u8 = 0;
    /// Esperando a que alguien lo tome
    pub const NEUTRAL: u8 = 1;
    /// En manos de un equipo
    pub const HELD: u8 = 2;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Shot { shooter: u8, from: V3, to: V3, gun: u8 },
    Hit { shooter: u8 },
    Hurt { victim: u8, from: V3 },
    Kill { killer: u8, victim: u8, weapon: u8, head: bool, killer_name: String, victim_name: String },
    Explosion { pos: V3, big: bool },
    Bounce { pos: V3 },
    Throw { who: u8, pos: V3 },
    Reload { who: u8, pos: V3 },
    Ping { who: u8, pos: V3 },
    Chat { from: u8, team_only: bool, name: String, text: String },
    Announce { text: String, tone: u8 },
    Whistle,
    /// Un zombi gruñe o ataca
    Growl { who: u8, pos: V3, attack: bool },
    /// Culatazo (y si ha dado a alguien)
    Melee { who: u8, pos: V3, hit: bool },
    /// Una granada de humo empieza a echar humo
    Smoke { pos: V3 },
    /// Alguien coge un arma o munición del suelo
    Pickup { who: u8, pos: V3, gun: u8, weapon: bool },
    /// Un tablón que se clava en un hueco (`up`) o que se rompe
    Plank { pos: V3, up: bool },
    /// Proyectil de mortero o artillería: se oye venir y, luego, cae
    Shell { pos: V3, landed: bool },
    /// Relámpago; el trueno llega `far` décimas de segundo después
    Bolt { far: u8 },
    /// El casco ha parado un tiro
    Helmet { who: u8, from: V3 },
    /// Lleva mucho sin moverse (solo le llega a quien es)
    Idle { who: u8 },
}

pub mod tone {
    pub const NEUTRAL: u8 = 0;
    pub const ALLIES: u8 = 1;
    pub const AXIS: u8 = 2;
    pub const ALERT: u8 = 3;
}

impl Ev {
    pub fn write(&self, w: &mut W) {
        match self {
            Ev::Shot { shooter, from, to, gun } => {
                w.u8(0);
                w.u8(*shooter);
                w.near(*from);
                w.near(*to);
                w.u8(*gun);
            }
            Ev::Hit { shooter } => {
                w.u8(1);
                w.u8(*shooter);
            }
            Ev::Hurt { victim, from } => {
                w.u8(2);
                w.u8(*victim);
                w.near(*from);
            }
            Ev::Kill { killer, victim, weapon, head, killer_name, victim_name } => {
                w.u8(3);
                w.u8(*killer);
                w.u8(*victim);
                w.u8(*weapon);
                w.bool(*head);
                w.str(killer_name);
                w.str(victim_name);
            }
            Ev::Explosion { pos, big } => {
                w.u8(4);
                w.near(*pos);
                w.bool(*big);
            }
            Ev::Bounce { pos } => {
                w.u8(5);
                w.near(*pos);
            }
            Ev::Throw { who, pos } => {
                w.u8(6);
                w.u8(*who);
                w.near(*pos);
            }
            Ev::Reload { who, pos } => {
                w.u8(7);
                w.u8(*who);
                w.near(*pos);
            }
            Ev::Ping { who, pos } => {
                w.u8(8);
                w.u8(*who);
                w.near(*pos);
            }
            Ev::Chat { from, team_only, name, text } => {
                w.u8(9);
                w.u8(*from);
                w.bool(*team_only);
                w.str(name);
                w.str(text);
            }
            Ev::Announce { text, tone } => {
                w.u8(10);
                w.str(text);
                w.u8(*tone);
            }
            Ev::Whistle => w.u8(11),
            Ev::Growl { who, pos, attack } => {
                w.u8(13);
                w.u8(*who);
                w.near(*pos);
                w.bool(*attack);
            }
            Ev::Melee { who, pos, hit } => {
                w.u8(14);
                w.u8(*who);
                w.near(*pos);
                w.bool(*hit);
            }
            Ev::Smoke { pos } => {
                w.u8(15);
                w.near(*pos);
            }
            Ev::Plank { pos, up } => {
                w.u8(17);
                w.near(*pos);
                w.bool(*up);
            }
            Ev::Shell { pos, landed } => {
                w.u8(18);
                w.near(*pos);
                w.bool(*landed);
            }
            Ev::Bolt { far } => {
                w.u8(19);
                w.u8(*far);
            }
            Ev::Helmet { who, from } => {
                w.u8(20);
                w.u8(*who);
                w.near(*from);
            }
            Ev::Idle { who } => {
                w.u8(21);
                w.u8(*who);
            }
            Ev::Pickup { who, pos, gun, weapon } => {
                w.u8(16);
                w.u8(*who);
                w.near(*pos);
                w.u8(*gun);
                w.bool(*weapon);
            }
        }
    }
    pub fn read(r: &mut R) -> Option<Ev> {
        Some(match r.u8()? {
            0 => Ev::Shot { shooter: r.u8()?, from: r.near()?, to: r.near()?, gun: r.u8()? },
            1 => Ev::Hit { shooter: r.u8()? },
            2 => Ev::Hurt { victim: r.u8()?, from: r.near()? },
            3 => Ev::Kill {
                killer: r.u8()?,
                victim: r.u8()?,
                weapon: r.u8()?,
                head: r.bool()?,
                killer_name: r.str()?,
                victim_name: r.str()?,
            },
            4 => Ev::Explosion { pos: r.near()?, big: r.bool()? },
            5 => Ev::Bounce { pos: r.near()? },
            6 => Ev::Throw { who: r.u8()?, pos: r.near()? },
            7 => Ev::Reload { who: r.u8()?, pos: r.near()? },
            8 => Ev::Ping { who: r.u8()?, pos: r.near()? },
            9 => Ev::Chat { from: r.u8()?, team_only: r.bool()?, name: r.str()?, text: r.str()? },
            10 => Ev::Announce { text: r.str()?, tone: r.u8()? },
            11 => Ev::Whistle,
            13 => Ev::Growl { who: r.u8()?, pos: r.near()?, attack: r.bool()? },
            14 => Ev::Melee { who: r.u8()?, pos: r.near()?, hit: r.bool()? },
            15 => Ev::Smoke { pos: r.near()? },
            17 => Ev::Plank { pos: r.near()?, up: r.bool()? },
            18 => Ev::Shell { pos: r.near()?, landed: r.bool()? },
            19 => Ev::Bolt { far: r.u8()? },
            20 => Ev::Helmet { who: r.u8()?, from: r.near()? },
            21 => Ev::Idle { who: r.u8()? },
            16 => Ev::Pickup { who: r.u8()?, pos: r.near()?, gun: r.u8()?, weapon: r.bool()? },
            _ => return None,
        })
    }
}

// ----------------------------------------------------------------------
// Compresión por diferencias
// ----------------------------------------------------------------------

/// Lo más que puede ocupar una instantánea sin comprimir.
const MAX_BODY: usize = 8192;

/// Quita los ceros: por cada ocho bytes, uno que dice cuáles vienen, y luego esos.
fn squeeze(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let masks = bytes.chunks(8).map(|c| c.iter().enumerate().fold(0, |m, (k, &b)| m | ((b != 0) as u8) << k)).collect();
    (masks, bytes.iter().copied().filter(|&b| b != 0).collect())
}

fn stretch(masks: &[u8], len: usize, r: &mut R) -> Option<Vec<u8>> {
    (0..len).map(|k| if masks[k / 8] >> (k % 8) & 1 == 1 { r.u8() } else { Some(0) }).collect()
}

/// Escribe `body` como diferencia con `base`, que ya tiene quien lo recibe (vacía: entero).
/// Lo que no ha cambiado son ceros y casi no ocupa; las marcas se comprimen igual.
pub fn write_delta(w: &mut W, base: &[u8], body: &[u8]) {
    let diff: Vec<u8> = body.iter().enumerate().map(|(k, b)| b ^ base.get(k).unwrap_or(&0)).collect();
    let (masks, data) = squeeze(&diff);
    let (top, masks) = squeeze(&masks);
    for part in [top, masks, data] {
        w.0.extend_from_slice(&part);
    }
}

/// Lo contrario de `write_delta`; `len` es lo que mide `body`.
pub fn read_delta(r: &mut R, base: &[u8], len: usize) -> Option<Vec<u8>> {
    let count = len.div_ceil(8);
    let top = r.take(count.div_ceil(8))?.to_vec();
    let masks = stretch(&top, count, r)?;
    let mut body = stretch(&masks, len, r)?;
    body.iter_mut().zip(base).for_each(|(b, o)| *b ^= o);
    Some(body)
}

fn write_cmd(w: &mut W, c: &Cmd) {
    w.u32(c.seq);
    w.u32(c.view_tick);
    w.f32(c.yaw);
    w.f32(c.pitch);
    w.i8(c.fwd);
    w.i8(c.strafe);
    w.u16(c.buttons);
    w.u8(c.slot);
}

fn read_cmd(r: &mut R) -> Option<Cmd> {
    Some(Cmd {
        seq: r.u32()?,
        view_tick: r.u32()?,
        yaw: r.f32()?,
        pitch: r.f32()?,
        fwd: r.i8()?,
        strafe: r.i8()?,
        buttons: r.u16()?,
        slot: r.u8()?,
    })
}

/// Lo que mide un comando sin comprimir.
const CMD_LEN: usize = 21;

fn cmd_bytes(c: &Cmd) -> Vec<u8> {
    let mut w = W::default();
    write_cmd(&mut w, c);
    w.0
}

/// Cómo sería el comando siguiente si el jugador no tocara nada.
fn next_cmd(c: &Cmd) -> Vec<u8> {
    cmd_bytes(&Cmd { seq: c.seq.wrapping_add(1), view_tick: c.view_tick.wrapping_add(1), ..*c })
}

/// Los últimos comandos (repetidos por si se pierde un paquete): el primero entero y de
/// los demás, solo lo que cambia.
pub fn write_cmds(w: &mut W, cmds: &[Cmd]) {
    w.u8(cmds.len() as u8);
    let mut base = Vec::new();
    for c in cmds {
        write_delta(w, &base, &cmd_bytes(c));
        base = next_cmd(c);
    }
}

pub fn read_cmds(r: &mut R) -> Option<Vec<Cmd>> {
    let mut base = Vec::new();
    (0..r.u8()?.min(8))
        .map(|_| {
            let c = read_cmd(&mut R { b: &read_delta(r, &base, CMD_LEN)?, p: 0 })?;
            base = next_cmd(&c);
            Some(c)
        })
        .collect()
}

/// Estado completo del propio jugador (para reconciliar la predicción).
pub fn write_pstate(w: &mut W, p: &PState) {
    w.v3(p.pos);
    w.v3(p.vel);
    w.f32(p.yaw);
    w.f32(p.pitch);
    w.u8(p.side);
    let flags = p.grounded as u8 | (p.crouching as u8) << 1 | (p.sprinting as u8) << 2 | (p.busy as u8) << 3 | (p.prone as u8) << 4 | (p.glass as u8) << 5;
    w.u8(flags);
    w.f32(p.crouch);
    w.f32(p.stamina);
    for a in &p.ammo {
        w.u16(a.mag as u16);
        w.u16(a.reserve as u16);
    }
    for g in p.guns {
        w.u8(g);
    }
    w.u8(p.nation);
    w.u8(p.perk);
    w.u8(p.smokes);
    w.u8(p.charges);
    w.u8(p.strikes);
    w.f32(p.melee_t);
    w.u8(p.mounted);
    w.u8(p.carrying);
    w.f32(p.heat);
    w.bool(p.overheated);
    w.u8(p.slot);
    w.f32(p.cooldown);
    w.f32(p.reload_t);
    w.f32(p.reload_total);
    w.f32(p.switch_t);
    w.f32(p.throw_t);
    w.u8(p.grenades);
    w.f32(p.ads);
    w.f32(p.bloom);
    w.f32(p.moving);
    w.f32(p.bob);
}

pub fn read_pstate(r: &mut R) -> Option<PState> {
    let pos = r.v3()?;
    let vel = r.v3()?;
    let yaw = r.f32()?;
    let pitch = r.f32()?;
    let side = r.u8()?;
    let flags = r.u8()?;
    let crouch = r.f32()?;
    let stamina = r.f32()?;
    let mut ammo = [Ammo::default(); 3];
    for a in ammo.iter_mut() {
        a.mag = r.u16()? as u32;
        a.reserve = r.u16()? as u32;
    }
    let guns = [r.u8()?, r.u8()?, r.u8()?];
    let nation = r.u8()?;
    let perk = r.u8()?;
    let smokes = r.u8()?;
    let charges = r.u8()?;
    let strikes = r.u8()?;
    let melee_t = r.f32()?;
    let mounted = r.u8()?;
    let carrying = r.u8()?;
    let heat = r.f32()?;
    let overheated = r.bool()?;
    Some(PState {
        guns,
        nation,
        perk,
        smokes,
        charges,
        strikes,
        glass: flags & 32 != 0,
        melee_t,
        mounted,
        carrying,
        heat,
        overheated,
        pos,
        vel,
        yaw,
        pitch,
        side,
        grounded: flags & 1 != 0,
        crouching: flags & 2 != 0,
        sprinting: flags & 4 != 0,
        busy: flags & 8 != 0,
        prone: flags & 16 != 0,
        crouch,
        stamina,
        ammo,
        slot: r.u8().filter(|s| *s < 3)?,
        cooldown: r.f32()?,
        reload_t: r.f32()?,
        reload_total: r.f32()?,
        switch_t: r.f32()?,
        throw_t: r.f32()?,
        grenades: r.u8()?,
        ads: r.f32()?,
        bloom: r.f32()?,
        moving: r.f32()?,
        bob: r.f32()?,
    })
}

/// Un jugador tal y como lo ven los demás.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub id: u8,
    pub name: String,
    pub team: u8,
    pub side: u8,
    pub alive: bool,
    pub crouch: f32,
    pub ads: bool,
    pub sprint: bool,
    pub has_flag: bool,
    pub slot: u8,
    /// Arma en la mano (índice de `GUNS`)
    pub gun: u8,
    pub nation: u8,
    /// En un zombi, su clase (`sim::zkind`)
    pub level: u8,
    pub bot: bool,
    /// Ametralladora montada que usa (255 = ninguna)
    pub mounted: u8,
    /// Dando un culatazo
    pub melee: bool,
    /// Recién aparecido: aún no se le puede herir
    pub shield: bool,
    /// Ha perdido el casco
    pub bare: bool,
    pub pos: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub moving: f32,
    pub kills: u16,
    pub deaths: u16,
    pub score: i16,
    pub ping: u16,
}

impl PlayerInfo {
    pub fn write(&self, w: &mut W) {
        w.u8(self.id);
        w.str(&self.name);
        w.u8(self.team);
        w.u8(self.side);
        let f = self.alive as u8 | (self.ads as u8) << 1 | (self.sprint as u8) << 2 | (self.has_flag as u8) << 3 | (self.bot as u8) << 4 | (self.shield as u8) << 5 | (self.bare as u8) << 6;
        w.u8(f);
        w.u8((self.crouch.clamp(0.0, 2.0) * 100.0).round() as u8);
        w.u8(self.slot);
        w.u8(self.gun);
        w.u8(self.nation);
        w.u8(self.level);
        w.u8(self.mounted);
        w.bool(self.melee);
        w.spot(self.pos);
        w.angle(self.yaw);
        w.angle(self.pitch);
        w.u8((self.moving.clamp(0.0, 1.0) * 255.0) as u8);
        w.u16(self.kills);
        w.u16(self.deaths);
        w.i16(self.score);
        w.u16(self.ping);
    }
    pub fn read(r: &mut R) -> Option<PlayerInfo> {
        let id = r.u8()?;
        let name = r.str()?;
        let team = r.u8()?;
        let side = r.u8()?;
        let f = r.u8()?;
        Some(PlayerInfo {
            id,
            name,
            team,
            side,
            alive: f & 1 != 0,
            ads: f & 2 != 0,
            sprint: f & 4 != 0,
            has_flag: f & 8 != 0,
            bot: f & 16 != 0,
            shield: f & 32 != 0,
            bare: f & 64 != 0,
            crouch: (r.u8()? as f32 / 100.0).min(2.0),
            slot: r.u8()?,
            gun: r.u8()?,
            nation: r.u8()?,
            level: r.u8()?,
            mounted: r.u8()?,
            melee: r.bool()?,
            pos: r.v3()?,
            yaw: r.angle()?,
            pitch: r.angle()?,
            moving: r.u8()? as f32 / 255.0,
            kills: r.u16()?,
            deaths: r.u16()?,
            score: r.i16()?,
            ping: r.u16()?,
        })
    }
}

pub mod flag_state {
    pub const HOME: u8 = 0;
    pub const CARRIED: u8 = 1;
    pub const DROPPED: u8 = 2;
}

pub mod bomb_state {
    pub const NONE: u8 = 0;
    pub const PLANTED: u8 = 1;
    pub const DEFUSED: u8 = 2;
    pub const EXPLODED: u8 = 3;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagInfo {
    pub state: u8,
    pub carrier: u8,
    pub pos: V3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrenadeInfo {
    pub id: u16,
    pub pos: V3,
    pub side: u8,
    pub nation: u8,
    pub smoke: bool,
    pub rocket: bool,
    pub charge: bool,
}

/// Instantánea del servidor tal y como la recibe un cliente concreto.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub tick: u32,
    pub ack: u32,
    pub mode: Mode,
    pub phase: Phase,
    pub timer: f32,
    pub score_limit: u16,
    pub team_scores: [u16; 2],
    pub round: u8,
    pub attackers: u8,
    pub flags: [FlagInfo; 2],
    pub bomb_state: u8,
    pub bomb_site: u8,
    pub bomb_timer: f32,
    pub hq_state: u8,
    pub hq_owner: u8,
    pub hq_pos: V3,
    /// Progreso de toma o destrucción del cuartel (0..1, por el equipo `hq_owner` o el atacante)
    pub hq_progress: f32,
    /// Nación de los Aliados en esta partida
    pub allied_nation: u8,
    /// Qué armas se pueden llevar (ver `sim::arms`)
    pub arms: u8,
    /// Lo que se vota para la partida siguiente: modo, mapa y votos (vacío si no se vota)
    pub ballot: Vec<(Mode, u8, u8)>,
    /// Aquí no hay quien aloje: se expulsa por votación
    pub vote_kick: bool,
    /// Mapa en juego (ver `world::MAPS`; 255: un escenario propio)
    pub map: u8,
    /// Cuánto llueve (0 a 255)
    pub rain: u8,
    /// Modo Zombis: oleada actual y zombis que quedan
    pub wave: u16,
    pub zombies_left: u16,
    /// Progreso propio colocando o desactivando la bomba (0..1).
    pub progress: f32,
    pub my_team: u8,
    pub my_alive: bool,
    pub respawn_in: f32,
    pub health: f32,
    /// Dónde está cada ametralladora: se pueden cambiar de sitio
    pub turrets: Vec<Turret>,
    /// Tablones de cada hueco (ver `World::gaps`); vacío si no se juega a zombis
    pub planks: Vec<u8>,
    pub me: Option<PState>,
    pub players: Vec<PlayerInfo>,
    pub grenades: Vec<GrenadeInfo>,
    /// Nubes de humo: (posición, segundos desde que empezaron)
    pub smokes: Vec<(V3, f32)>,
    /// Armas tiradas en el suelo
    pub drops: Vec<DropInfo>,
    pub events: Vec<(u32, Ev)>,
}

/// Arma que ha dejado un caído.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropInfo {
    pub id: u16,
    pub pos: V3,
    pub yaw: f32,
    pub gun: u8,
}

/// Información pública que un servidor anuncia en la red local.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub mode: Mode,
    pub players: u8,
    pub max: u8,
    pub port: u16,
}

/// Escribe los eventos que quepan en el paquete: el número del primero y, de cada uno,
/// cuánto va por delante del anterior.
fn write_events(w: &mut W, events: &[(u32, Ev)]) -> usize {
    let count_at = w.len();
    w.u8(0);
    let mut last = events.first().map_or(0, |e| e.0);
    w.u32(last);
    let mut n = 0u8;
    for (id, e) in events {
        let mut tmp = W(Vec::with_capacity(64));
        let Ok(gap) = u8::try_from(id - last) else { break };
        tmp.u8(gap);
        e.write(&mut tmp);
        if w.len() + tmp.len() > MAX_PACKET || n == 255 {
            break;
        }
        w.0.extend_from_slice(&tmp.0);
        last = *id;
        n += 1;
    }
    w.0[count_at] = n;
    n as usize
}

pub fn read_events(r: &mut R) -> Option<Vec<(u32, Ev)>> {
    let n = r.u8()?;
    let mut id = r.u32()?;
    (0..n)
        .map(|_| {
            id = id.checked_add(r.u8()? as u32)?;
            Some((id, Ev::read(r)?))
        })
        .collect()
}

/// Paquetes con los eventos que no cupieron en la instantánea (los primeros
/// `sent` sí). Cada uno dice qué evento va justo antes: si ese se perdió por el
/// camino, el cliente descarta el paquete y todo se le vuelve a mandar.
pub fn event_packets(events: &[(u32, Ev)], mut sent: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while sent < events.len() {
        let mut w = W::new(s2c::EVENTS);
        w.u32(if sent > 0 { events[sent - 1].0 } else { 0 });
        let n = write_events(&mut w, &events[sent..]);
        if n == 0 {
            break;
        }
        sent += n;
        out.push(w.0);
    }
    out
}

impl Snapshot {
    /// Escribe la instantánea como diferencia con `base`: el tick y los bytes (`body`) de
    /// otra que el cliente ya tiene, o tick 0 y nada. Los eventos se añaden mientras quepan
    /// en el paquete; devuelve cuántos: los demás van aparte (`event_packets`).
    pub fn write(&self, w: &mut W, (tick, base): (u32, &[u8]), body: &[u8]) -> usize {
        w.u32(tick);
        w.u16(body.len() as u16);
        write_delta(w, base, body);
        write_events(w, &self.events)
    }

    /// Lee la instantánea y devuelve también sus bytes, para la diferencia siguiente.
    /// `base` da los de la instantánea de ese tick, si se tiene.
    pub fn read<'a>(r: &mut R, base: impl Fn(u32) -> Option<&'a [u8]>) -> Option<(Snapshot, Vec<u8>)> {
        let tick = r.u32()?;
        let len = r.u16()? as usize;
        if len > MAX_BODY {
            return None;
        }
        let body = read_delta(r, if tick == 0 { &[] } else { base(tick)? }, len)?;
        let mut snap = Snapshot::parse(&mut R { b: &body, p: 0 })?;
        snap.events = read_events(r)?;
        Some((snap, body))
    }

    /// Todo menos los eventos, sin comprimir. Lo que tiene siempre el mismo tamaño va
    /// delante, para que lo demás no se descoloque de una vez a otra.
    pub fn body(&self) -> Vec<u8> {
        let w = &mut W(Vec::with_capacity(1400));
        w.u32(self.tick);
        w.u32(self.ack);
        w.u8(self.mode.id());
        w.u8(self.phase.id());
        w.f32(self.timer);
        w.u16(self.score_limit);
        w.u16(self.team_scores[0]);
        w.u16(self.team_scores[1]);
        w.u8(self.round);
        w.u8(self.attackers);
        for f in &self.flags {
            w.u8(f.state);
            w.u8(f.carrier);
            w.v3(f.pos);
        }
        w.u8(self.bomb_state);
        w.u8(self.bomb_site);
        w.f32(self.bomb_timer);
        w.u8(self.hq_state);
        w.u8(self.hq_owner);
        w.v3(self.hq_pos);
        w.f32(self.hq_progress);
        w.u8(self.allied_nation);
        w.u8(self.arms);
        w.bool(self.vote_kick);
        w.u8(self.map);
        w.u8(self.rain);
        w.u16(self.wave);
        w.u16(self.zombies_left);
        w.f32(self.progress);
        w.u8(self.my_team);
        w.bool(self.my_alive);
        w.f32(self.respawn_in);
        w.f32(self.health);
        w.u8(self.ballot.len() as u8);
        for (mode, map, votes) in &self.ballot {
            w.u8(mode.id());
            w.u8(*map);
            w.u8(*votes);
        }
        // Dos huecos por byte
        w.u8(self.planks.len() as u8);
        for p in self.planks.chunks(2) {
            w.u8(p[0] | p.get(1).unwrap_or(&0) << 4);
        }
        w.u8(self.turrets.len() as u8);
        for t in &self.turrets {
            w.v3(t.pos);
            w.v3(t.stand);
            w.f32(t.yaw);
            w.u8(t.side);
            w.bool(t.carried);
        }
        w.u8(self.players.len() as u8);
        for p in &self.players {
            p.write(w);
        }
        match &self.me {
            Some(p) => {
                w.u8(1);
                write_pstate(w, p);
            }
            None => w.u8(0),
        }
        w.u8(self.grenades.len() as u8);
        for g in &self.grenades {
            w.u16(g.id);
            w.spot(g.pos);
            w.u8(g.side);
            w.u8(g.nation);
            w.bool(g.smoke);
            w.bool(g.rocket);
            w.bool(g.charge);
        }
        w.u8(self.smokes.len().min(16) as u8);
        for (p, t) in self.smokes.iter().take(16) {
            w.v3(*p);
            w.f32(*t);
        }
        w.u8(self.drops.len().min(32) as u8);
        for d in self.drops.iter().take(32) {
            w.u16(d.id);
            w.v3(d.pos);
            w.angle(d.yaw);
            w.u8(d.gun);
        }
        std::mem::take(&mut w.0)
    }

    fn parse(r: &mut R) -> Option<Snapshot> {
        let tick = r.u32()?;
        let ack = r.u32()?;
        let mode = Mode::from_id(r.u8()?);
        let phase = Phase::from_id(r.u8()?);
        let timer = r.f32()?;
        let score_limit = r.u16()?;
        let team_scores = [r.u16()?, r.u16()?];
        let round = r.u8()?;
        let attackers = r.u8()?;
        let mut flags = [FlagInfo { state: 0, carrier: 0, pos: V3::ZERO }; 2];
        for f in flags.iter_mut() {
            f.state = r.u8()?;
            f.carrier = r.u8()?;
            f.pos = r.v3()?;
        }
        let bomb_state = r.u8()?;
        let bomb_site = r.u8()?;
        let bomb_timer = r.f32()?;
        let hq_state = r.u8()?;
        let hq_owner = r.u8()?;
        let hq_pos = r.v3()?;
        let hq_progress = r.f32()?;
        let allied_nation = r.u8()?;
        let arms = r.u8()?;
        let vote_kick = r.bool()?;
        let map = r.u8()?;
        let rain = r.u8()?;
        let wave = r.u16()?;
        let zombies_left = r.u16()?;
        let progress = r.f32()?;
        let my_team = r.u8()?;
        let my_alive = r.bool()?;
        let respawn_in = r.f32()?;
        let health = r.f32()?;
        let nb = r.u8()? as usize;
        let mut ballot = Vec::with_capacity(nb);
        for _ in 0..nb {
            ballot.push((Mode::from_id(r.u8()?), r.u8()?, r.u8()?));
        }
        let np = r.u8()? as usize;
        let mut planks = Vec::with_capacity(np + 1);
        for _ in 0..np.div_ceil(2) {
            let b = r.u8()?;
            planks.extend([b & 15, b >> 4]);
        }
        planks.truncate(np);
        let nt = r.u8()? as usize;
        let mut turrets = Vec::with_capacity(nt);
        for _ in 0..nt {
            turrets.push(Turret { pos: r.v3()?, stand: r.v3()?, yaw: r.f32()?, side: r.u8()?, carried: r.bool()? });
        }
        let np = r.u8()? as usize;
        let mut players = Vec::with_capacity(np);
        for _ in 0..np {
            players.push(PlayerInfo::read(r)?);
        }
        let me = if r.u8()? == 1 { Some(read_pstate(r)?) } else { None };
        let ng = r.u8()? as usize;
        let mut grenades = Vec::with_capacity(ng);
        for _ in 0..ng {
            grenades.push(GrenadeInfo { id: r.u16()?, pos: r.v3()?, side: r.u8()?, nation: r.u8()?, smoke: r.bool()?, rocket: r.bool()?, charge: r.bool()? });
        }
        let ns = r.u8()? as usize;
        let mut smokes = Vec::with_capacity(ns);
        for _ in 0..ns {
            smokes.push((r.v3()?, r.f32()?));
        }
        let nd = r.u8()? as usize;
        let mut drops = Vec::with_capacity(nd);
        for _ in 0..nd {
            drops.push(DropInfo { id: r.u16()?, pos: r.v3()?, yaw: r.angle()?, gun: r.u8()? });
        }
        Some(Snapshot {
            tick,
            ack,
            mode,
            phase,
            timer,
            score_limit,
            team_scores,
            round,
            attackers,
            flags,
            bomb_state,
            bomb_site,
            bomb_timer,
            hq_state,
            hq_owner,
            hq_pos,
            hq_progress,
            allied_nation,
            arms,
            vote_kick,
            ballot,
            map,
            rain,
            wave,
            zombies_left,
            progress,
            my_team,
            my_alive,
            respawn_in,
            health,
            turrets,
            planks,
            me,
            players,
            grenades,
            smokes,
            drops,
            events: Vec::new(),
        })
    }
}

impl ServerInfo {
    pub fn write(&self, w: &mut W) {
        w.str(&self.name);
        w.u8(self.mode.id());
        w.u8(self.players);
        w.u8(self.max);
        w.u16(self.port);
    }
    pub fn read(r: &mut R) -> Option<ServerInfo> {
        Some(ServerInfo { name: r.str()?, mode: Mode::from_id(r.u8()?), players: r.u8()?, max: r.u8()?, port: r.u16()? })
    }
}
