//! Servidor autoritativo. Lo usan tanto el servidor dedicado como el
//! "Crear partida" del juego (en un hilo aparte).

use crate::bots::{BotView, Brain, PView};
use crate::math::*;
use crate::net::*;
use crate::sim::*;
use crate::voz;
use crate::mapas::{self, Info};
use crate::world::{builtin, Turret, World, MAPS, PLANKS, STATION};
mod guerra;
pub use guerra::{can_rain, IDLE_OUT, SHIELD_TIME, strike_spot};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct ServerConfig {
    pub name: String,
    pub port: u16,
    pub max_players: usize,
    /// Rotación de modos.
    pub modes: Vec<Mode>,
    /// Sustituye al límite de puntuación por defecto del modo.
    pub score_limit: Option<u16>,
    /// Sustituye al límite de tiempo por defecto (minutos).
    pub time_limit_min: Option<f32>,
    /// Jugadores necesarios para empezar a puntuar.
    pub min_players: usize,
    pub log: bool,
    /// Bots: se rellena con ellos hasta este número de jugadores (0 = sin bots)
    pub bots: usize,
    /// Puntería y reflejos de los bots (0 = novatos, 1 = veteranos)
    pub bot_skill: f32,
    /// Nación del bando aliado: estadounidenses, británicos o soviéticos
    pub allied_nation: u8,
    /// Qué armas se pueden llevar (ver `sim::arms`)
    pub arms: u8,
    /// Mapas en rotación (números de `world::MAPS`)
    pub maps: Vec<u32>,
    /// Entrenamiento: las personas no mueren, tienen munición sin fin y pueden
    /// llevar cualquier arma. Solo para jugar en este mismo equipo
    pub training: bool,
    /// La aloja un jugador: no se juega (ni entre bots) hasta que alguien, sea
    /// quien sea, haya entrado y elegido sus armas
    pub wait_humans: bool,
    /// Mapa propio (archivo y escala) en vez de `maps`
    pub scene: Option<(std::path::PathBuf, f32)>,
    /// Al acabar se salta al azar entre todos los modos y mapas de la lista, en vez de ir por orden
    pub shuffle: bool,
    /// Morteros perdidos: 0 ninguno, 1 solo se ven y se oyen, 2 también hieren
    pub mortar: u8,
    /// Llueve y escampa (donde puede llover)
    pub weather: bool,
    /// De vez en cuando aparece una radio con la que pedir artillería
    pub radio: bool,
}

/// A cuántos metros se oye el aviso de un bot, y cada cuánto puede haber uno por equipo.
const SAY_RANGE: f32 = 35.0;
const SAY_EVERY: u32 = 10 * TICK_HZ;
/// Hasta dónde llega «¡Seguidme!» y a cuántos bots.
pub const ORDER_RANGE: f32 = 40.0;
const ORDER_MAX: usize = 3;
/// Lo que se espera, como mucho, a quien ve la repetición: nadie se queda fuera a propósito.
/// (da tiempo a verla otra vez desde el principio, para guardarla en vídeo)
const REPLAY_WAIT: f32 = 9.0;
const KICKED: &str = "Quien aloja la partida te ha expulsado";
const VOTED_OUT: &str = "Te han expulsado del servidor";
/// Lo que vale un voto para expulsar, y lo que se tarda en poder cambiarlo.
const OUST_TIME: u32 = 90 * TICK_HZ;
const OUST_AGAIN: u32 = 5 * TICK_HZ;

/// Lo que puede pedir quien aloja la partida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// Al acabar: repetir la oleada en la que han caído
    Wave,
    /// Este modo en este mapa, ahora mismo
    Play(Mode, u32),
    /// Echar a este jugador, y que no vuelva a entrar
    Kick(u8),
}

/// Lo que comparte una partida en marcha con el menú de quien la aloja.
#[derive(Default)]
pub struct Live {
    /// Ajustes cambiados con la partida ya abierta
    pub news: std::sync::Mutex<Option<ServerConfig>>,
    /// Lo que quien la aloja ha elegido jugar ahora
    pub choice: std::sync::Mutex<Option<Choice>>,
    /// Quien la aloja está en un menú: si juega solo, se para
    pub paused: AtomicBool,
    /// Personas dentro, y quiénes son
    pub humans: std::sync::atomic::AtomicUsize,
    pub people: std::sync::Mutex<Vec<(u8, String)>>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            name: "Servidor de Eginbeharraren deia".into(),
            port: DEFAULT_PORT,
            max_players: 12,
            modes: vec![Mode::Tdm],
            score_limit: None,
            time_limit_min: None,
            min_players: 2,
            log: false,
            bots: 0,
            bot_skill: 0.5,
            allied_nation: nation::US,
            arms: arms::CLASSIC,
            maps: vec![0],
            training: false,
            wait_humans: false,
            scene: None,
            shuffle: false,
            mortar: 0,
            weather: false,
            radio: false,
        }
    }
}

impl ServerConfig {
    /// Mapa de la partida número `n`. Cuando modos y mapas dan la vuelta a la vez, se
    /// desfasan para que cada modo pase por todos los mapas.
    pub fn map_at(&self, n: usize) -> u32 {
        let (modes, maps) = (self.modes.len().max(1), self.maps.len().max(1));
        // Cada cuántas partidas se repetirían las parejas de modo y mapa
        let turn = (1..=maps).map(|k| k * modes).find(|t| t % maps == 0).unwrap_or(modes);
        let k = n + n / turn;
        self.maps.get(k % maps).copied().unwrap_or(0)
    }
}

/// Puntería de los bots según el nivel elegido (0 novato … 3 élite).
pub fn bot_skill_of(level: u8) -> f32 {
    [0.2, 0.45, 0.7, 0.92][(level as usize).min(3)]
}

pub const SD_ROUND_TIME: f32 = 150.0;
/// Jugando solo a zombis no se pierde al caer: se gana al superar esta oleada.
pub const SOLO_WAVES: u16 = 10;
/// Tiempo para tapiar y buscar munición antes de cada oleada.
pub const WAVE_BREAK: f32 = 20.0;
/// Lo que se tarda en clavar un tablón y lo que tarda un zombi en saltar una ventana.
pub const PLANK_TIME: f32 = 0.7;
const VAULT_TIME: f32 = 0.9;
pub const SD_BOMB_TIME: f32 = 45.0;
pub const SD_PLANT_TIME: f32 = 5.0;
pub const SD_DEFUSE_TIME: f32 = 7.0;
pub const SITE_RADIUS: f32 = 2.2;
pub const FLAG_RADIUS: f32 = 1.6;
pub const FLAG_RETURN: f32 = 30.0;
pub const HQ_RADIUS: f32 = 4.0;
/// Lo que dura una nube de humo (segundos) y su radio
pub const SMOKE_TIME: f32 = 24.0;
pub const SMOKE_RADIUS: f32 = 5.5;
/// Lo que tarda en desaparecer un arma tirada
pub const DROP_TIME: f32 = 40.0;
pub const HQ_CAPTURE: f32 = 8.0;
pub const HQ_DESTROY: f32 = 8.0;
pub const HQ_HOLD: f32 = 90.0;
/// Segundos entre cada punto del equipo que tiene el cuartel
pub const HQ_POINT_EVERY: f32 = 2.0;

fn default_limit(m: Mode) -> u16 {
    match m {
        Mode::Dm => 30,
        Mode::Tdm => 75,
        Mode::Sd => 4,
        Mode::Ctf => 5,
        Mode::Hq => 150,
        Mode::Zombies => 0,
    }
}

fn default_minutes(m: Mode) -> f32 {
    match m {
        Mode::Dm => 10.0,
        Mode::Tdm => 15.0,
        Mode::Sd => 0.0,
        Mode::Ctf => 15.0,
        Mode::Hq => 15.0,
        Mode::Zombies => 0.0,
    }
}

pub struct Slot {
    pub addr: SocketAddr,
    pub name: String,
    pub team: u8,
    pub ps: PState,
    pub alive: bool,
    pub health: f32,
    pub since_hit: f32,
    pub respawn_t: f32,
    /// Está viendo la repetición de su caída: se le espera para reaparecer
    pub watching: bool,
    pub last_seq: u32,
    pub last_recv: Instant,
    pub event_ack: u32,
    /// Última instantánea que ha confirmado y las que se le han mandado desde ella
    snap_ack: u32,
    sent: VecDeque<(u32, Vec<u8>)>,
    pub budget: f32,
    pub team_req: u8,
    /// Ejército que ha pedido (255 = el que toque)
    pub army: u8,
    pub kills: u16,
    pub deaths: u16,
    pub score: i16,
    pub ping: f32,
    pub last_chat: u16,
    /// Lo que vota para la partida siguiente (255: nada)
    vote: u8,
    /// A quién quiere expulsar (255: a nadie), lo último que pidió y cuándo
    oust: u8,
    oust_sent: u8,
    oust_tick: u32,
    /// Hasta cuándo no se le hace caso si vuelve a llamar a los bots
    next_order: u32,
    pub history: VecDeque<(u32, Body)>,
    pub use_held: bool,
    /// Zombi que está saltando una ventana: de dónde, a dónde y cuánto lleva (0 a 1)
    vault: Option<(V3, V3, f32)>,
    /// Claves de su voz y su mitad pública (`None` en los bots)
    lock: Option<(voz::Lock, [u8; 32])>,
    /// Paquetes de voz que aún puede mandar
    voice_budget: f32,
    pub progress: f32,
    pub loadout: Loadout,
    /// En un zombi, su clase (`sim::zkind`)
    pub level: u8,
    /// Controlado por el servidor (bot) en lugar de por un jugador
    pub bot: Option<Box<Brain>>,
    pub zombie: bool,
    /// Pausa entre zarpazos (zombis)
    pub melee_cd: f32,
    /// Recién aparecido y sin haber combatido: un cambio de equipamiento se
    /// aplica al momento (como al elegir arma antes de salir)
    pub fresh: f32,
    /// Ya ha elegido sus armas (hasta entonces no aparece)
    pub ready: bool,
    /// Segundos de protección que le quedan, y dónde ha aparecido
    pub shield: f32,
    born: V3,
    /// Lleva casco
    pub helmet: bool,
    /// Segundos sin tocar nada, y lo último que tocó
    pub idle: f32,
    last_input: Cmd,
}

impl Slot {
    pub fn is_bot(&self) -> bool {
        self.bot.is_some()
    }
}

pub struct Server {
    pub sock: UdpSocket,
    pub cfg: ServerConfig,
    pub world: World,
    /// Lo que queda por jugar, si va al azar
    bag: Vec<(Mode, u32)>,
    /// Las ametralladoras en su sitio de siempre: cada partida empieza así
    nests: Vec<Turret>,
    /// A quién ha echado quien aloja la partida
    banned: Vec<IpAddr>,
    /// Lo que se vota para la partida siguiente
    ballot: Vec<(Mode, u32)>,
    /// Zombis: la casa que defienden los bots
    den: Option<[f32; 4]>,
    /// Hasta cuándo callan los bots de cada equipo
    quiet_until: [u32; 2],
    pub war: guerra::War,
    pub slots: Vec<Option<Slot>>,
    pub tick: u32,
    pub rng: Rng,
    pub mode: Mode,
    mode_idx: usize,
    /// Partidas jugadas: decide el mapa
    played: usize,
    /// Mapa propio del anfitrión y los trozos que se han pedido
    map_file: Option<Vec<u8>>,
    map_queue: VecDeque<(SocketAddr, u32)>,
    secret: std::hash::RandomState,
    pub phase: Phase,
    pub phase_t: f32,
    pub team_scores: [u16; 2],
    pub round: u8,
    pub flags: [FlagInfo; 2],
    flag_drop_t: [f32; 2],
    pub bomb_state: u8,
    pub bomb_site: u8,
    pub bomb_timer: f32,
    pub grenades: Vec<Grenade>,
    next_grenade: u16,
    events: VecDeque<(u32, Ev)>,
    next_event: u32,
    warmup_count: f32,
    // Cuartel General
    pub hq_state: u8,
    pub hq_owner: u8,
    pub hq_pos: V3,
    pub hq_progress: f32,
    hq_timer: f32,
    hq_point_t: f32,
    hq_capturer: u8,
    hq_spots: Vec<V3>,
    hq_idx: usize,
    // Zombis
    pub wave: u16,
    pub zombies_to_spawn: u16,
    /// Falta que salga el gigante de esta oleada
    giant_due: bool,
    pub wave_break: f32,
    /// Disparos recientes (para que los bots «oigan»): (tirador, origen, tick)
    recent_shots: Vec<(u8, V3, u32)>,
    bot_check: f32,
    /// Nubes de humo: (posición, edad en segundos)
    pub smokes: Vec<(V3, f32)>,
    /// Armas en el suelo: (información, munición en cargador, en reserva, tiempo que les queda)
    pub drops: Vec<(DropInfo, u32, u32, f32)>,
    next_drop: u16,
    pub live: Arc<Live>,
}

/// El mapa propio, comprimido para mandarlo: solo si va entero en un archivo.
fn map_file(w: &World) -> Option<Vec<u8>> {
    let bytes = std::fs::read(&w.scene.as_ref()?.0).ok()?;
    let fits = bytes.len() <= mapas::MAX_SIZE && crate::model::Model::from_bytes(&bytes, None).is_ok();
    fits.then(|| mapas::squeeze(&bytes).ok())?
}

/// El mapa con el que se abre la partida: el propio, si lo hay y es válido.
fn first_world(cfg: &ServerConfig, map: u32) -> World {
    if let Some((file, scale)) = &cfg.scene {
        match mapas::open(file, *scale) {
            Ok(w) => return w,
            Err(e) => eprintln!("Mapa propio no válido, se usa uno del juego: {e}"),
        }
    }
    World::load_map(map)
}

/// Saca de la bolsa el siguiente modo y mapa. Hasta que no han salido todas las parejas no
/// se repite ninguna, y si se puede no sale dos veces seguidas el mismo mapa.
fn deal(cfg: &ServerConfig, bag: &mut Vec<(Mode, u32)>, rng: &mut Rng, last: u32) -> (Mode, u32) {
    if bag.is_empty() {
        *bag = cfg.modes.iter().flat_map(|&m| cfg.maps.iter().map(move |&k| (m, k))).collect();
    }
    // Se elige entre los mapas a los que les quedan más modos: así se pasa por todos antes de
    // volver a uno, y al final no queda el mismo dos veces
    let left = |i: usize| bag.iter().filter(|p| p.1 == bag[i].1).count();
    let score = |i: usize| if bag[i].1 == last { 0 } else { left(i) };
    let top = (0..bag.len()).map(score).max().unwrap_or(0);
    let best: Vec<usize> = (0..bag.len()).filter(|&i| score(i) == top).collect();
    match best.len() {
        0 => (Mode::Tdm, 0),
        n => bag.swap_remove(best[rng.index(n)]),
    }
}

impl Server {
    pub fn bind(cfg: ServerConfig) -> std::io::Result<Server> {
        let sock = UdpSocket::bind(("0.0.0.0", cfg.port))?;
        sock.set_nonblocking(true)?;
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        let mut rng = Rng::new(seed);
        let mut bag = Vec::new();
        let mode = cfg.modes.first().copied().unwrap_or(Mode::Tdm);
        let (mode, map) = if cfg.shuffle { deal(&cfg, &mut bag, &mut rng, 255) } else { (mode, cfg.map_at(0)) };
        let world = first_world(&cfg, map);
        let mut s = Server {
            bag,
            sock,
            map_file: map_file(&world),
            map_queue: VecDeque::new(),
            secret: Default::default(),
            nests: world.turrets.clone(),
            banned: Vec::new(),
            ballot: Vec::new(),
            den: None,
            war: guerra::War::new(),
            quiet_until: [0; 2],
            world,
            slots: (0..MAX_PLAYERS).map(|_| None).collect(),
            tick: 0,
            rng,
            mode,
            mode_idx: 0,
            played: 0,
            phase: Phase::Warmup,
            phase_t: 0.0,
            team_scores: [0, 0],
            round: 0,
            flags: [FlagInfo { state: flag_state::HOME, carrier: 0, pos: V3::ZERO }; 2],
            flag_drop_t: [0.0; 2],
            bomb_state: bomb_state::NONE,
            bomb_site: 0,
            bomb_timer: 0.0,
            grenades: Vec::new(),
            next_grenade: 1,
            events: VecDeque::new(),
            next_event: 1,
            warmup_count: -1.0,
            hq_state: hq_state::NONE,
            hq_owner: 0,
            hq_pos: V3::ZERO,
            hq_progress: 0.0,
            hq_timer: 0.0,
            hq_point_t: 0.0,
            hq_capturer: 0,
            hq_spots: Vec::new(),
            hq_idx: 0,
            wave: 0,
            zombies_to_spawn: 0,
            giant_due: false,
            wave_break: 0.0,
            recent_shots: Vec::new(),
            bot_check: 0.0,
            smokes: Vec::new(),
            drops: Vec::new(),
            next_drop: 1,
            live: Arc::default(),
            cfg,
        };
        s.hq_spots = hq_spots(&s.world);
        s.cfg.max_players = s.cfg.max_players.clamp(2, MAX_PLAYERS);
        if s.cfg.modes.is_empty() {
            s.cfg.modes.push(Mode::Tdm);
        }
        s.setup_mode();
        s.log(&format!(
            "Servidor \"{}\" escuchando en el puerto UDP {} · modos: {}",
            s.cfg.name,
            s.local_port(),
            s.cfg.modes.iter().map(|m| m.name()).collect::<Vec<_>>().join(", ")
        ));
        Ok(s)
    }

    pub fn local_port(&self) -> u16 {
        self.sock.local_addr().map(|a| a.port()).unwrap_or(self.cfg.port)
    }

    fn log(&self, s: &str) {
        if self.cfg.log {
            println!("[{:>6.0}s] {}", self.tick as f32 / TICK_HZ as f32, s);
        }
    }

    /// Bucle principal a 60 ticks por segundo hasta que `stop` sea true.
    pub fn run(mut self, stop: Arc<AtomicBool>) {
        let step = Duration::from_nanos(1_000_000_000 / TICK_HZ as u64);
        let mut next = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let news = self.live.news.lock().unwrap().take();
            if let Some(cfg) = news {
                self.reconfigure(cfg);
            }
            let choice = self.live.choice.lock().unwrap().take();
            if let Some(c) = choice {
                self.choose(c);
            }
            self.update();
            self.live.humans.store(self.human_count(), Ordering::Relaxed);
            if self.tick % TICK_HZ == 0 {
                *self.live.people.lock().unwrap() = self.slots.iter().enumerate().filter_map(|(k, s)| Some((k as u8, s.as_ref().filter(|s| !s.is_bot())?.name.clone()))).collect();
            }
            next += step;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > Duration::from_millis(250) {
                next = now;
            }
        }
        self.shutdown("El servidor se ha cerrado");
    }

    /// Cambia los ajustes sin cerrar. El modo se aplica ya si nadie ha empezado
    /// a jugar; si no, en la siguiente partida.
    pub fn reconfigure(&mut self, cfg: ServerConfig) {
        let old = std::mem::replace(&mut self.cfg, cfg);
        self.cfg.max_players = self.cfg.max_players.clamp(2, MAX_PLAYERS);
        if self.cfg.modes.is_empty() {
            self.cfg.modes.push(Mode::Tdm);
        }
        if self.cfg.scene != old.scene && self.human_count() == 0 {
            // Con gente dentro no: solo se recibe un mapa al entrar
            self.use_world(first_world(&self.cfg, self.cfg.map_at(0)));
        }
        if self.cfg.modes == old.modes && self.cfg.maps == old.maps {
            return;
        }
        self.bag.clear();
        if self.cfg.shuffle && self.phase == Phase::Warmup && !self.any_human_ready() {
            let (mode, map) = deal(&self.cfg, &mut self.bag, &mut self.rng, 255);
            self.mode = mode;
            if self.world.scene.is_none() {
                self.set_map(map);
            }
            self.setup_mode();
        } else if self.phase == Phase::Warmup && !self.any_human_ready() {
            self.mode_idx = 0;
            self.mode = self.cfg.modes[0];
            self.played = 0;
            self.change_map();
            self.setup_mode();
        } else {
            self.mode_idx = self.cfg.modes.iter().position(|&m| m == self.mode).unwrap_or(self.cfg.modes.len() - 1);
        }
    }

    pub fn shutdown(&mut self, reason: &str) {
        for s in self.slots.iter().flatten() {
            let mut w = W::new(s2c::KICKED);
            w.str(reason);
            let _ = self.sock.send_to(&w.0, s.addr);
        }
    }

    pub fn player_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// Jugadores de verdad (sin bots).
    pub fn human_count(&self) -> usize {
        self.slots.iter().flatten().filter(|s| !s.is_bot()).count()
    }

    /// Regla de armas en vigor. Entrenando se prueban las de todos los ejércitos.
    fn arms(&self) -> u8 {
        if self.cfg.training { arms::ANY_ARMY } else { self.cfg.arms }
    }

    /// En Stalingrado, los Aliados son siempre soviéticos.
    fn allied_nation(&self) -> u8 {
        if self.world.map_id == STATION { nation::RU } else { self.cfg.allied_nation }
    }

    /// Nación de un bando en esta partida.
    pub fn nation_of(&self, side: u8) -> u8 {
        if self.mode == Mode::Zombies && side == AXIS {
            nation::ZOMBIE
        } else if side == AXIS {
            nation::DE
        } else {
            self.allied_nation()
        }
    }

    /// Nación de un jugador: la que haya elegido, si es de su bando y cabe en este
    /// mapa; si no, la que toque.
    fn nation_for(&self, id: usize, side: u8) -> u8 {
        let army = self.slots[id].as_ref().map_or(255, |s| s.army);
        if self.mode == Mode::Zombies && side == ALLIES && army == nation::DE {
            // Contra los zombis van todos juntos
            return army;
        }
        if side == ALLIES && army < nation::DE && self.world.map_id != STATION { army } else { self.nation_of(side) }
    }

    fn team_count(&self, t: u8) -> usize {
        self.slots.iter().flatten().filter(|s| s.team == t).count()
    }

    fn push(&mut self, e: Ev) {
        self.events.push_back((self.next_event, e));
        self.next_event += 1;
        while self.events.len() > 512 {
            self.events.pop_front();
        }
    }

    fn announce(&mut self, text: impl Into<String>, tone: u8) {
        let text = text.into();
        self.log(&text);
        self.push(Ev::Announce { text, tone });
    }

    pub fn score_limit(&self) -> u16 {
        self.cfg.score_limit.unwrap_or_else(|| default_limit(self.mode))
    }

    fn match_seconds(&self) -> f32 {
        self.cfg.time_limit_min.unwrap_or_else(|| default_minutes(self.mode)) * 60.0
    }

    fn side_of(&self, id: usize, team: u8) -> u8 {
        if self.mode.teams() || self.mode == Mode::Zombies {
            team
        } else {
            // Sin equipos, el bando solo decide el uniforme
            match self.slots.get(id).and_then(|s| s.as_ref()).map_or(255, |s| s.army) {
                nation::DE => AXIS,
                a if a < nation::DE => ALLIES,
                _ => (id % 2) as u8,
            }
        }
    }

    pub fn attackers(&self) -> u8 {
        if (self.round.max(1) as u32 - 1) / 3 % 2 == 0 {
            AXIS
        } else {
            ALLIES
        }
    }

    // ------------------------------------------------------------------
    // Red
    // ------------------------------------------------------------------

    fn recv_all(&mut self) {
        let mut buf = [0u8; 2048];
        for _ in 0..4096 {
            match self.sock.recv_from(&mut buf) {
                Ok((n, addr)) => {
                    let data = buf[..n].to_vec();
                    self.handle(&data, addr);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => break,
                // En Windows, un ICMP "puerto inalcanzable" aparece como error aquí: se ignora.
                Err(_) => continue,
            }
        }
    }

    fn slot_of(&self, addr: SocketAddr) -> Option<usize> {
        self.slots.iter().position(|s| s.as_ref().map(|s| s.addr == addr && !s.is_bot()).unwrap_or(false))
    }

    fn handle(&mut self, data: &[u8], addr: SocketAddr) {
        if self.cfg.training && !addr.ip().is_loopback() {
            return;
        }
        let Some((kind, mut r)) = R::open(data) else { return };
        match kind {
            c2s::DISCOVER => {
                let nonce = r.u32().unwrap_or(0);
                let mut w = W::new(s2c::INFO);
                w.u32(nonce);
                ServerInfo {
                    name: self.cfg.name.clone(),
                    mode: self.mode,
                    players: self.player_count() as u8,
                    max: self.cfg.max_players as u8,
                    port: self.local_port(),
                }
                .write(&mut w);
                let _ = self.sock.send_to(&w.0, addr);
            }
            c2s::CONNECT => {
                let (Some(proto), Some(name)) = (r.u16(), r.str()) else { return };
                let map = r.u32().unwrap_or(0);
                self.on_connect(addr, proto, &name, map, r.take(32));
            }
            c2s::CMDS => {
                if let Some(id) = self.slot_of(addr) {
                    self.on_cmds(id, &mut r);
                }
            }
            c2s::VOICE => {
                if let Some(id) = self.slot_of(addr) {
                    self.on_voice(id, r.rest());
                }
            }
            c2s::MAP_GET => self.send_map(addr, &mut r),
            c2s::DISCONNECT => {
                if let Some(id) = self.slot_of(addr) {
                    self.remove(id, "se ha desconectado");
                }
            }
            _ => {}
        }
    }

    /// ¿Oye `to` lo que dice `from`? En las partidas por equipos, mientras se juega, solo los
    /// suyos; antes y después, todos. Quien aún no ha elegido bando no oye a ninguno.
    fn hears(&self, from: usize, to: usize) -> bool {
        let (Some(a), Some(b)) = (&self.slots[from], &self.slots[to]) else { return false };
        let secret = self.mode.teams() && matches!(self.phase, Phase::Playing | Phase::RoundEnd);
        from != to && !b.is_bot() && (!secret || a.team == b.team && a.ready && b.ready)
    }

    /// Reparte la voz de `id`, cifrada otra vez para cada uno.
    fn on_voice(&mut self, id: usize, data: &[u8]) {
        let s = self.slots[id].as_mut().unwrap();
        // 50 paquetes por segundo es hablar sin parar: más es inundar a los demás
        if s.voice_budget < 1.0 {
            return;
        }
        s.voice_budget -= 1.0;
        let Some(voice) = s.lock.as_mut().and_then(|l| l.0.open(data)).filter(|v| v.len() == voz::BLOCK) else { return };
        let said = [&[id as u8], &voice[..]].concat();
        for to in 0..self.slots.len() {
            if !self.hears(id, to) {
                continue;
            }
            let o = self.slots[to].as_mut().unwrap();
            if let Some(sealed) = o.lock.as_mut().and_then(|l| l.0.seal(&said)) {
                let mut w = W::new(s2c::VOICE);
                w.0.extend(sealed);
                let _ = self.sock.send_to(&w.0, o.addr);
            }
        }
    }

    fn send_welcome(&self, id: usize) {
        let s = self.slots[id].as_ref().unwrap();
        let mut w = W::new(s2c::WELCOME);
        w.u8(id as u8);
        w.u32(self.tick);
        w.str(&self.cfg.name);
        w.u8(self.mode.id());
        if let Some((_, key)) = &s.lock {
            w.0.extend(key);
        }
        let _ = self.sock.send_to(&w.0, s.addr);
    }

    fn map_info(&self, addr: SocketAddr) -> Option<Info> {
        use std::hash::BuildHasher;
        let scale = self.world.scene.as_ref()?.1;
        let size = self.map_file.as_ref()?.len() as u32;
        Some(Info { id: self.world.map_id, scale, size, cookie: self.secret.hash_one(addr) as u32 })
    }

    /// Manda los trozos que se piden. Sin la clave que recibió esa dirección no se
    /// contesta: si no, cualquiera podría usar el servidor para inundar a otro.
    fn send_map(&mut self, addr: SocketAddr, r: &mut R) {
        let (Some(cookie), Some(n)) = (r.u32(), r.u8()) else { return };
        let Some(info) = self.map_info(addr).filter(|i| i.cookie == cookie) else { return };
        for _ in 0..(n as usize).min(mapas::PER_REQUEST) {
            let Some(k) = r.u32() else { return };
            // Lo que no quepa ahora espera en la cola
            if k < info.size.div_ceil(mapas::CHUNK as u32) && self.map_queue.len() < 4096 {
                self.map_queue.push_back((addr, k));
            }
        }
    }

    fn feed_maps(&mut self) {
        let Some(bytes) = &self.map_file else { return };
        for _ in 0..mapas::PER_TICK {
            let Some((addr, k)) = self.map_queue.pop_front() else { return };
            let from = k as usize * mapas::CHUNK;
            let mut w = W::new(s2c::MAP_DATA);
            w.u32(self.world.map_id);
            w.u32(k);
            w.0.extend_from_slice(&bytes[from..(from + mapas::CHUNK).min(bytes.len())]);
            let _ = self.sock.send_to(&w.0, addr);
        }
    }

    fn on_connect(&mut self, addr: SocketAddr, proto: u16, name: &str, map: u32, key: Option<&[u8]>) {
        if let Some(id) = self.slot_of(addr) {
            self.send_welcome(id);
            return;
        }
        let reject = |s: &Server, why: &str| {
            let mut w = W::new(s2c::REJECT);
            w.str(why);
            let _ = s.sock.send_to(&w.0, addr);
        };
        if proto != PROTOCOL {
            reject(self, "Versión del juego distinta a la del servidor");
            return;
        }
        if self.banned.contains(&addr.ip()) {
            reject(self, if self.cfg.wait_humans { KICKED } else { VOTED_OUT });
            return;
        }
        if self.human_count() >= self.cfg.max_players {
            reject(self, "El servidor está lleno");
            return;
        }
        // Los mapas del juego los tienen todos: el cliente cambia al que diga la
        // instantánea. Uno propio hay que mandárselo antes a quien no lo tenga
        if map != self.world.map_id && !builtin(self.world.map_id) {
            match self.map_info(addr) {
                Some(info) => {
                    let mut w = W::new(s2c::MAP_INFO);
                    info.write(&mut w);
                    let _ = self.sock.send_to(&w.0, addr);
                }
                None => reject(self, "El mapa del anfitrión no se puede enviar: tiene que ser un solo archivo .glb de menos de 64 MB"),
            }
            return;
        }
        // Un bot cede su sitio al jugador
        if self.slots.iter().all(|s| s.is_some()) || self.player_count() >= self.cfg.max_players {
            if let Some(b) = self.slots.iter().position(|s| s.as_ref().map(|s| s.is_bot() && !s.zombie).unwrap_or(false)) {
                self.remove_quiet(b);
            } else if let Some(b) = self.slots.iter().position(|s| s.as_ref().map(|s| s.is_bot()).unwrap_or(false)) {
                self.remove_quiet(b);
            }
        }
        let Some(id) = self.slots.iter().position(|s| s.is_none()) else {
            reject(self, "El servidor está lleno");
            return;
        };
        let mut name = clean_name(name, 20);
        let base = name.clone();
        let mut k = 2;
        while self.slots.iter().flatten().any(|s| s.name == name) {
            name = format!("{base} ({k})");
            k += 1;
        }
        let team = if self.mode == Mode::Zombies { ALLIES } else if self.mode.teams() { self.balanced_team() } else { 0 };
        let side = self.side_of(id, team);
        // Claves nuevas para la voz de cada persona
        let lock = key.and_then(|k| voz::Offer::new().and_then(|mut o| Some((o.agree(k, true)?, o.public))));
        self.slots[id] = Some(Slot {
            loadout: Loadout::default(),
            level: zkind::WALKER,
            bot: None,
            zombie: false,
            melee_cd: 0.0,
            fresh: 0.0,
            ready: false,
            addr,
            name: name.clone(),
            team,
            ps: PState::new(V3::ZERO, 0.0, side),
            alive: false,
            health: MAX_HEALTH,
            since_hit: 99.0,
            respawn_t: 0.5,
            watching: false,
            last_seq: 0,
            last_recv: Instant::now(),
            event_ack: self.next_event - 1,
            snap_ack: 0,
            sent: VecDeque::new(),
            budget: 4.0,
            team_req: 0,
            army: 255,
            kills: 0,
            deaths: 0,
            score: 0,
            ping: 0.0,
            last_chat: 0,
            vote: 255,
            oust: 255,
            oust_sent: 255,
            oust_tick: 0,
            next_order: 0,
            history: VecDeque::new(),
            use_held: false,
            vault: None,
            lock,
            voice_budget: 0.0,
            progress: 0.0,
            shield: 0.0,
            born: V3::ZERO,
            helmet: true,
            idle: 0.0,
            last_input: Cmd::default(),
        });
        self.send_welcome(id);
        let txt = if self.mode.teams() {
            if team == ALLIES { format!("{name} se une a los Aliados") } else { format!("{name} se une al Eje") }
        } else {
            format!("{name} se une a la partida")
        };
        self.announce(txt, tone::NEUTRAL);
    }

    fn balanced_team(&mut self) -> u8 {
        let a = self.team_count(ALLIES);
        let b = self.team_count(AXIS);
        // Con bots, se cuenta a los humanos para repartirlos también
        let (ha, hb) = (
            self.slots.iter().flatten().filter(|s| s.team == ALLIES && !s.is_bot()).count(),
            self.slots.iter().flatten().filter(|s| s.team == AXIS && !s.is_bot()).count(),
        );
        if a == b && ha != hb {
            return if ha < hb { ALLIES } else { AXIS };
        }
        if a < b {
            ALLIES
        } else if b < a {
            AXIS
        } else if self.team_scores[0] > self.team_scores[1] {
            AXIS
        } else if self.team_scores[1] > self.team_scores[0] {
            ALLIES
        } else if self.rng.chance(0.5) {
            ALLIES
        } else {
            AXIS
        }
    }

    /// Quita un bot sin anunciarlo.
    fn remove_quiet(&mut self, id: usize) {
        self.drop_flag(id);
        self.slots[id] = None;
    }

    fn kick(&mut self, id: usize) {
        let Some(addr) = self.slots.get(id).and_then(|s| s.as_ref()).filter(|s| !s.is_bot()).map(|s| s.addr) else { return };
        // En este mismo equipo solo está quien aloja: vetarlo le cerraría su partida
        if addr.ip() != Ipv4Addr::LOCALHOST {
            self.banned.push(addr.ip());
        }
        let mut w = W::new(s2c::KICKED);
        w.str(if self.cfg.wait_humans { KICKED } else { VOTED_OUT });
        for _ in 0..3 {
            let _ = self.sock.send_to(&w.0, addr);
        }
        self.remove(id, "ha sido expulsado de la partida");
    }

    /// Donde no hay quien aloje, se expulsa si lo pide más de la mitad de los demás, y al menos dos.
    fn vote_out(&mut self, id: usize, who: u8) {
        let tick = self.tick;
        let s = self.slots[id].as_mut().unwrap();
        if who == 255 {
            (s.oust, s.oust_sent) = (255, 255);
        }
        if who == s.oust_sent || s.oust_tick > 0 && tick_age(s.oust_tick, tick) < OUST_AGAIN {
            return;
        }
        (s.oust, s.oust_sent, s.oust_tick) = (who, who, tick);
        let name = s.name.clone();
        let Some(other) = self.slots.get(who as usize).and_then(|o| o.as_ref()).filter(|o| !o.is_bot() && who as usize != id).map(|o| o.name.clone()) else { return };
        if self.cfg.wait_humans {
            return;
        }
        let votes = self.slots.iter().flatten().filter(|s| s.oust == who && tick_age(s.oust_tick, tick) < OUST_TIME).count();
        let need = ((self.human_count() - 1) / 2 + 1).max(2);
        self.announce(format!("{name} vota expulsar a {other} ({votes} de {need})"), tone::NEUTRAL);
        if votes >= need {
            self.kick(who as usize);
        }
    }

    pub fn remove(&mut self, id: usize, why: &str) {
        if self.slots[id].is_none() {
            return;
        }
        self.drop_flag(id);
        let name = self.slots[id].as_ref().unwrap().name.clone();
        self.slots[id] = None;
        // Quien ocupe ahora su sitio no hereda los votos
        for s in self.slots.iter_mut().flatten().filter(|s| s.oust == id as u8) {
            s.oust = 255;
        }
        self.announce(format!("{name} {why}"), tone::NEUTRAL);
    }

    fn on_cmds(&mut self, id: usize, r: &mut R) {
        let (Some(snap_tick), Some(ev_ack), Some(team_req), Some(army), Some(class), Some(perk_id), Some(short), Some(long), Some(pistol), Some(ready), Some(watching), Some(vote), Some(oust), Some(chat_id)) =
            (r.u32(), r.u32(), r.u8(), r.u8(), r.u8(), r.u8(), r.u8(), r.u8(), r.u8(), r.bool(), r.bool(), r.u8(), r.u8(), r.u16())
        else {
            return;
        };
        {
            let s = self.slots[id].as_mut().unwrap();
            let changed = std::mem::replace(&mut s.army, army) != army;
            let side = s.ps.side;
            let (nat, rule) = (self.nation_for(id, side), self.arms());
            let s = self.slots[id].as_mut().unwrap();
            let new = Loadout { class: class.min(CLASSES.len() as u8 - 1), perk: perk_id.min(perk::COUNT - 1), guns: [short, long, pistol] };
            let training = self.cfg.training;
            if (new != s.loadout || changed) && s.alive && (s.fresh > 0.0 || training) && !s.ps.is_mounted() && !s.ps.is_carrying() {
                // Aún no ha entrado en combate: cambiar de armas ya
                let (pos, yaw, pitch) = (s.ps.pos, s.ps.yaw, s.ps.pitch);
                s.ps = PState::equip_in(rule, pos, yaw, side, nat, &new);
                s.ps.pitch = pitch;
            }
            s.loadout = new;
            s.ready = s.ready || ready;
            s.watching = watching;
            s.vote = vote;
        }
        self.vote_out(id, oust);
        let chat = if chat_id != 0 {
            let (Some(team_only), Some(text)) = (r.bool(), r.str()) else { return };
            Some((team_only, text))
        } else {
            None
        };
        let Some(mut cmds) = read_cmds(r) else { return };
        let tick = self.tick;
        {
            let s = self.slots[id].as_mut().unwrap();
            s.last_recv = Instant::now();
            if ev_ack > s.event_ack && ev_ack < self.next_event {
                s.event_ack = ev_ack;
            }
            if snap_tick <= tick && snap_tick > 0 {
                s.snap_ack = s.snap_ack.max(snap_tick);
                let p = (tick - snap_tick) as f32 * 1000.0 / TICK_HZ as f32;
                s.ping = if s.ping == 0.0 { p } else { s.ping * 0.9 + p * 0.1 };
            }
        }
        if let Some((team_only, text)) = chat {
            let s = self.slots[id].as_mut().unwrap();
            if chat_id != s.last_chat {
                s.last_chat = chat_id;
                let text: String = text.chars().filter(|c| !c.is_control()).take(100).collect();
                let name = s.name.clone();
                if !text.trim().is_empty() {
                    self.log(&format!("{name}: {text}"));
                    self.push(Ev::Chat { from: id as u8, team_only, name, text });
                }
            }
        }
        if team_req != 0 {
            self.request_team(id, team_req);
        }
        // Comandos en orden, una sola vez cada uno
        cmds.sort_by_key(|c| c.seq);
        for c in cmds {
            let s = self.slots[id].as_mut().unwrap();
            if c.seq <= s.last_seq {
                continue;
            }
            if s.budget < 1.0 {
                // Más comandos de los posibles: se descarta (antitrampas de velocidad)
                s.last_seq = c.seq;
                continue;
            }
            s.budget -= 1.0;
            s.last_seq = c.seq;
            self.apply_cmd(id, &c);
        }
    }

    fn request_team(&mut self, id: usize, req: u8) {
        if !self.mode.teams() || self.mode == Mode::Zombies {
            return;
        }
        let want = if req == 1 { ALLIES } else if req == 2 { AXIS } else { return };
        let s = self.slots[id].as_mut().unwrap();
        if s.team_req == req {
            return;
        }
        s.team_req = req;
        if s.team == want {
            return;
        }
        // Impedir desequilibrar más de un jugador (los bots se reparten solos)
        let humans = |t: u8| self.slots.iter().flatten().filter(|s| s.team == t && !s.is_bot()).count();
        let (mine, other) = (humans(want), humans(1 - want));
        if mine > other {
            let name = self.slots[id].as_ref().map(|s| s.name.clone()).unwrap_or_default();
            self.announce(format!("{name} no cabe en ese bando: los equipos quedarían desiguales"), tone::NEUTRAL);
            return;
        }
        self.drop_flag(id);
        let side = want;
        let s = self.slots[id].as_mut().unwrap();
        s.team = want;
        s.ps.side = side;
        s.alive = false;
        s.respawn_t = 1.0;
        let name = s.name.clone();
        self.announce(if want == ALLIES { format!("{name} se cambia a los Aliados") } else { format!("{name} se cambia al Eje") }, tone::NEUTRAL);
    }

    /// Quien juega solo en su partida la para al abrir un menú; con más gente, no.
    fn paused(&self) -> bool {
        self.live.paused.load(Ordering::Relaxed) && self.human_count() == 1
    }

    fn apply_cmd(&mut self, id: usize, cmd: &Cmd) {
        let frozen = self.phase == Phase::Intermission || self.paused();
        {
            let s = self.slots[id].as_mut().unwrap();
            let same = Cmd { seq: s.last_input.seq, view_tick: s.last_input.view_tick, slot: s.last_input.slot, ..*cmd };
            if same != s.last_input {
                (s.last_input, s.idle) = (same, 0.0);
            }
        }
        let pressed_use = {
            let s = self.slots[id].as_ref().unwrap();
            cmd.has(btn::USE) && !s.use_held && s.alive && !frozen
        };
        if pressed_use && self.return_grenade(id) {
            let s = self.slots[id].as_mut().unwrap();
            s.use_held = true;
            return;
        }
        // F junto a un arma del suelo (y lejos de las ametralladoras): cogerla
        let near_turret = {
            let p = self.slots[id].as_ref().unwrap().ps.pos;
            self.world.turrets.iter().any(|t| !t.carried && t.stand.dist_flat(p) < MOUNT_RANGE)
        };
        if pressed_use && !near_turret && self.pickup_weapon(id) {
            let s = self.slots[id].as_mut().unwrap();
            s.use_held = true;
            return;
        }
        if cmd.has(btn::ORDER) && !frozen {
            self.order(id);
        }
        // Una ametralladora montada solo la puede usar uno
        let mut cmd = *cmd;
        if cmd.has(btn::MOUNT) {
            let me = &self.slots[id].as_ref().unwrap().ps;
            if !me.is_mounted() && !me.is_carrying() {
                let pos = me.pos;
                let taken = |k: usize| self.slots.iter().enumerate().any(|(i, o)| i != id && o.as_ref().map(|o| o.alive && o.ps.mounted as usize == k).unwrap_or(false));
                let free = self.world.turrets.iter().enumerate().any(|(k, t)| !t.carried && t.stand.dist_flat(pos) < MOUNT_RANGE && !taken(k));
                if !free || self.slots[id].as_ref().unwrap().zombie {
                    cmd.buttons &= !btn::MOUNT;
                }
            }
        }
        let cmd = &cmd;
        let out = {
            let s = self.slots[id].as_mut().unwrap();
            s.use_held = cmd.has(btn::USE);
            if !s.alive || frozen || s.vault.is_some() {
                s.ps.yaw = cmd.yaw;
                s.ps.pitch = cmd.pitch;
                return;
            }
            step(&self.world, &mut s.ps, cmd, &mut self.rng)
        };
        // La que se lleva a cuestas va anotando el último sitio donde cabe, por si cae quien la lleva
        let ps = &self.slots[id].as_ref().unwrap().ps;
        let moved = out.place.or_else(|| (ps.is_carrying() && ps.grounded).then(|| self.world.turret_spot(ps.pos, ps.yaw)).flatten().map(|t| (ps.carrying, t)));
        if ps.is_carrying() {
            if let Some(t) = self.world.turrets.get_mut(ps.carrying as usize) {
                t.carried = true;
            }
        }
        if let Some((k, spot)) = moved {
            if let Some(t) = self.world.turrets.get_mut(k as usize) {
                *t = Turret { side: t.side, carried: out.place.is_none(), ..spot };
            }
        }
        let s = self.slots[id].as_ref().unwrap();
        let (pos, side, gun_id, nat) = (s.ps.pos, s.ps.side, s.ps.gun_id(), s.ps.nation);
        if out.shot.is_some() || out.throw.is_some() || out.melee.is_some() || out.strike.is_some() {
            if let Some(s) = self.slots[id].as_mut() {
                s.fresh = 0.0;
                s.shield = 0.0;
            }
        }
        if let Some((eye, dir)) = out.shot {
            self.recent_shots.push((id as u8, eye, self.tick));
            if crate::sim::gun(gun_id).kind == GunKind::Rocket {
                let pos = eye + dir * 0.7;
                self.push(Ev::Shot { shooter: id as u8, from: pos, to: pos + dir, gun: gun_id });
                let gid = self.next_grenade;
                self.next_grenade = self.next_grenade.wrapping_add(1).max(1);
                // Sale del ojo: pegado a una pared, estalla en la pared y no detrás
                self.grenades.push(Grenade { id: gid, pos: eye, vel: dir * crate::sim::ROCKET_SPEED, fuse: 4.0, owner: id as u8, side, bounce_cd: 0.0, nation: nat, smoke: false, rocket: true, charge: false });
            } else {
                self.fire(id, eye, dir, cmd.view_tick, gun_id);
            }
        }
        if let Some((p, v)) = out.throw {
            let gid = self.next_grenade;
            self.next_grenade = self.next_grenade.wrapping_add(1).max(1);
            let fuse = if out.charge { 5.0 } else if out.smoke { 1.6 } else { 3.0 };
            self.grenades.push(Grenade { id: gid, pos: p, vel: v, fuse, owner: id as u8, side, bounce_cd: 0.0, nation: nat, smoke: out.smoke, rocket: false, charge: out.charge });
            self.push(Ev::Throw { who: id as u8, pos: p });
        }
        if let Some((eye, dir)) = out.strike {
            self.strike(id, eye, dir);
        }
        if out.land > 0.0 {
            self.fall(id, out.land);
        }
        if let Some((eye, dir)) = out.melee {
            self.melee(id, eye, dir);
        }
        if out.reload {
            self.push(Ev::Reload { who: id as u8, pos });
        }
        if out.ping {
            self.push(Ev::Ping { who: id as u8, pos });
        }
    }

    /// Culatazo: da al enemigo más cercano que esté delante y a mano.
    fn melee(&mut self, id: usize, eye: V3, dir: V3) {
        let my_team = self.slots[id].as_ref().unwrap().team;
        let teams = self.mode.teams();
        let flat = dir.flat().norm();
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in self.slots.iter().enumerate() {
            let Some(s) = s else { continue };
            if i == id || !s.alive || (teams && s.team == my_team) {
                continue;
            }
            let to = s.ps.pos + V3::UP * 1.0 - (eye - V3::UP * 0.6);
            let d = to.flat().len();
            if d > MELEE_RANGE || to.y.abs() > 1.4 {
                continue;
            }
            if to.flat().norm().dot(flat) < 0.35 && d > 0.7 {
                continue;
            }
            if !self.world.los(eye, s.ps.pos + V3::UP * 1.1) {
                continue;
            }
            if best.map(|b| d < b.1).unwrap_or(true) {
                best = Some((i, d));
            }
        }
        let pos = eye + dir * 0.8;
        self.push(Ev::Melee { who: id as u8, pos, hit: best.is_some() });
        if let Some((victim, _)) = best {
            self.damage(victim, MELEE_DAMAGE, Some(id), weapon::BASH, false, eye);
        } else if let Some(k) = self.world.gap_near(self.slots[id].as_ref().unwrap().ps.pos).filter(|&k| self.world.planks[k] > 0 && (self.world.gaps[k].foot(0.0) - eye).flat().norm().dot(flat) > 0.5) {
            // Quien se ha encerrado tiene que poder salir
            self.break_boards(k, 2);
        }
    }

    /// Recoge una granada que haya a los pies y la lanza hacia donde se mira.
    fn return_grenade(&mut self, id: usize) -> bool {
        let s = self.slots[id].as_ref().unwrap();
        if s.zombie || s.ps.busy || s.ps.throw_t > 0.0 {
            return false;
        }
        let (pos, eye, f, side, vel) = (s.ps.pos, s.ps.eye(), s.ps.forward(), s.ps.side, s.ps.vel);
        let right = s.ps.right();
        let Some(g) = self.grenades.iter_mut().filter(|g| !g.smoke && !g.rocket && !g.charge && g.fuse > 0.25 && g.pos.dist_flat(pos) < 1.7 && (g.pos.y - pos.y).abs() < 1.6).min_by(|a, b| {
            a.pos.dist(pos).partial_cmp(&b.pos.dist(pos)).unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            return false;
        };
        g.owner = id as u8;
        g.side = side;
        g.pos = eye + f * 0.4 + right * 0.2;
        g.vel = f * 15.0 + V3::UP * 2.5 + vel.flat() * 0.5;
        let p = g.pos;
        if let Some(s) = self.slots[id].as_mut() {
            s.ps.throw_t = 0.8;
        }
        self.push(Ev::Throw { who: id as u8, pos: p });
        true
    }

    fn history_at(s: &Slot, tick: u32) -> Body {
        let mut best = (s.ps.pos, s.ps.yaw, s.ps.crouch);
        let mut bd = u32::MAX;
        for &(t, b) in s.history.iter() {
            let d = t.abs_diff(tick);
            if d < bd {
                bd = d;
                best = b;
            }
        }
        best
    }

    fn fire(&mut self, shooter: usize, eye: V3, dir: V3, view_tick: u32, gun: u8) {
        let def = crate::sim::gun(gun);
        let rewind = view_tick.clamp(self.tick.saturating_sub(TICK_HZ), self.tick);
        let my_team = self.slots[shooter].as_ref().unwrap().team;
        let teams = self.mode.teams();
        // Hasta dónde llega una bala en esa dirección y a quién da
        let trace = |dir: V3| {
            let mut max_t = self.world.raycast(eye, dir, 250.0).unwrap_or(250.0);
            let mut hit: Option<(usize, bool, f32)> = None;
            for (i, s) in self.slots.iter().enumerate() {
                let Some(s) = s else { continue };
                if i == shooter || !s.alive || (teams && s.team == my_team) {
                    continue;
                }
                if let Some((t, part)) = hit_body(s, Self::history_at(s, rewind), eye, dir, max_t) {
                    max_t = t;
                    hit = Some((i, part == Part::Head, match part { Part::Head => def.head_mult, Part::Body => 1.0, Part::Legs => LEG_MULT }));
                }
            }
            (max_t, hit)
        };
        let right = V3::right_of_yaw(dir.yaw());
        let from = eye + dir * 0.6 + right * 0.12 - V3::UP * 0.12;
        let mut hits: Vec<(usize, bool, f32)> = Vec::new();
        let reach;
        if def.kind == GunKind::Shotgun {
            // Cada perdigón va por su lado; el daño se junta por víctima
            let up = right.cross(dir).norm();
            let mut rng = Rng::new(self.tick as u64 * 97 + shooter as u64);
            for _ in 0..PELLETS {
                let (a, r) = (rng.range(0.0, std::f32::consts::TAU), PELLET_CONE * rng.f().sqrt());
                let (t, hit) = trace((dir + right * (r * a.cos()) + up * (r * a.sin())).norm());
                if let Some((victim, head, part)) = hit {
                    let dmg = def.damage * part * lerp(1.0, def.falloff, ((t - 8.0) / 20.0).clamp(0.0, 1.0));
                    match hits.iter_mut().find(|h| h.0 == victim) {
                        Some(h) => {
                            h.1 |= head;
                            h.2 += dmg;
                        }
                        None => hits.push((victim, head, dmg)),
                    }
                }
            }
            reach = trace(dir).0;
        } else {
            let (t, hit) = trace(dir);
            if let Some((victim, head, part)) = hit {
                hits.push((victim, head, def.damage * part * if t > 35.0 { def.falloff } else { 1.0 }));
            }
            reach = t;
        }
        self.push(Ev::Shot { shooter: shooter as u8, from, to: eye + dir * reach, gun });
        for (victim, head, dmg) in hits {
            self.damage(victim, dmg, Some(shooter), gun, head, eye);
        }
    }

    fn damage(&mut self, victim: usize, dmg: f32, attacker: Option<usize>, weapon: u8, head: bool, from: V3) {
        if self.phase == Phase::Intermission {
            return;
        }
        let Some(v) = self.slots[victim].as_mut() else { return };
        if !v.alive || v.shield > 0.0 {
            return;
        }
        let dmg = if v.ps.perk == perk::TOUGH && (weapon as usize) < GUNS.len() { dmg * 0.8 } else { dmg };
        if head && v.health <= dmg && self.saved_by_helmet(victim, from, weapon) {
            self.push(Ev::Hurt { victim: victim as u8, from });
            if let Some(a) = attacker {
                self.push(Ev::Hit { shooter: a as u8 });
            }
            return;
        }
        let Some(v) = self.slots[victim].as_mut() else { return };
        v.health -= dmg;
        if self.cfg.training && !v.is_bot() {
            // Se nota el golpe, pero no se muere
            v.health = v.health.max(45.0);
        }
        v.since_hit = 0.0;
        v.fresh = 0.0;
        self.push(Ev::Hurt { victim: victim as u8, from });
        if let Some(a) = attacker.filter(|a| *a != victim) {
            self.push(Ev::Hit { shooter: a as u8 });
        }
        if self.slots[victim].as_ref().unwrap().health <= 0.0 {
            self.kill(victim, attacker, weapon, head);
        }
    }

    fn respawn_delay(&self, team: u8) -> f32 {
        match (self.phase, self.mode) {
            (Phase::Warmup, _) => 2.0,
            (_, Mode::Ctf) => 5.0,
            // Quien tiene el cuartel tarda más en volver
            (_, Mode::Hq) if self.hq_state == hq_state::HELD && self.hq_owner == team => 10.0,
            _ => 3.0,
        }
    }

    fn push_drop(&mut self, pos: V3, yaw: f32, gun: u8, mag: u32, reserve: u32) {
        let id = self.next_drop;
        self.next_drop = self.next_drop.wrapping_add(1).max(1);
        self.drops.push((DropInfo { id, pos: v3(pos.x, pos.y + 0.06, pos.z), yaw, gun }, mag, reserve, DROP_TIME));
        while self.drops.len() > 32 {
            // Las cajas escondidas no caducan
            let old = self.drops.iter().position(|d| d.3 <= DROP_TIME).unwrap_or(0);
            self.drops.remove(old);
        }
    }

    /// Deja en el suelo un arma con su munición.
    fn drop_gun(&mut self, pos: V3, yaw: f32, gun: u8, mag: u32, reserve: u32) {
        if matches!(crate::sim::gun(gun).kind, GunKind::Mounted | GunKind::Melee) || mag + reserve == 0 {
            return;
        }
        self.push_drop(pos, yaw, gun, mag, reserve);
    }

    /// Munición del suelo al pasar por encima (si es de un arma que se lleva)
    /// y cambio de arma con F.
    fn update_drops(&mut self, dt: f32) {
        for d in self.drops.iter_mut() {
            d.3 -= dt;
        }
        self.drops.retain(|d| d.3 > 0.0);
        let mut k = 0;
        while k < self.drops.len() {
            let (info, mag, reserve, _) = self.drops[k];
            let mut taken = None;
            for (i, s) in self.slots.iter_mut().enumerate() {
                let Some(s) = s else { continue };
                if !s.alive || s.zombie || s.ps.pos.dist_flat(info.pos) > 1.0 || (s.ps.pos.y - info.pos.y).abs() > 1.2 {
                    continue;
                }
                if info.gun == FIELD_RADIO {
                    if s.is_bot() || s.ps.strikes > 0 {
                        continue;
                    }
                    s.ps.strikes = 1;
                    taken = Some(i);
                    break;
                }
                if matches!(info.gun, AMMO_BOX | AMMO_POUCH) {
                    // Las cajas escondidas son para la gente: un bot solo coge si anda justo
                    if info.gun == AMMO_BOX && s.is_bot() && (0..2).any(|k| s.ps.ammo[k].reserve > crate::sim::gun(s.ps.guns[k]).start_reserve / 3) {
                        continue;
                    }
                    // La cartuchera da un cargador para cada arma; la caja, dos y una granada
                    let mags = if info.gun == AMMO_BOX { 2 } else { 1 };
                    let mut got = false;
                    for slot in 0..3 {
                        let def = crate::sim::gun(s.ps.guns[slot]);
                        let cap = def.start_reserve * 2;
                        let a = &mut s.ps.ammo[slot];
                        if a.reserve < cap {
                            a.reserve = (a.reserve + def.mag * mags).min(cap);
                            got = true;
                        }
                    }
                    if info.gun == AMMO_BOX && s.ps.charges == 0 {
                        s.ps.charges = 1;
                        got = true;
                    }
                    if info.gun == AMMO_BOX && s.ps.grenades < 3 {
                        s.ps.grenades += 1;
                        got = true;
                    }
                    if got {
                        taken = Some(i);
                        break;
                    }
                    continue;
                }
                for slot in 0..3 {
                    if s.ps.guns[slot] != info.gun {
                        continue;
                    }
                    let def = crate::sim::gun(info.gun);
                    let cap = def.start_reserve * 2;
                    let a = &mut s.ps.ammo[slot];
                    if a.reserve < cap {
                        a.reserve = (a.reserve + mag + reserve).min(cap);
                        taken = Some(i);
                    }
                    break;
                }
                if taken.is_some() {
                    break;
                }
            }
            if let Some(i) = taken {
                self.push(Ev::Pickup { who: i as u8, pos: info.pos, gun: info.gun, weapon: false });
                self.drops.remove(k);
            } else {
                k += 1;
            }
        }
    }

    /// Cambia el arma del mismo tipo (corta o larga; sin esa regla, la de la mano) por la del suelo más cercana.
    fn pickup_weapon(&mut self, id: usize) -> bool {
        let Some(s) = self.slots[id].as_ref() else { return false };
        if s.zombie || s.ps.busy || s.ps.is_mounted() || s.ps.is_carrying() {
            return false;
        }
        let (pos, rule) = (s.ps.pos, self.arms());
        let Some(k) = self
            .drops
            .iter()
            .enumerate()
            .filter(|(_, d)| d.0.pos.dist_flat(pos) < 1.4 && is_gun(d.0.gun) && pickup_slot(rule, d.0.gun, s.ps.slot).is_some() && !s.ps.guns.contains(&d.0.gun))
            .min_by(|a, b| a.1 .0.pos.dist_flat(pos).partial_cmp(&b.1 .0.pos.dist_flat(pos)).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k)
        else {
            return false;
        };
        let (info, mag, reserve, _) = self.drops.remove(k);
        let s = self.slots[id].as_mut().unwrap();
        let Some(slot) = pickup_slot(rule, info.gun, s.ps.slot) else { return false };
        let old = (s.ps.guns[slot], s.ps.ammo[slot]);
        s.ps.guns[slot] = info.gun;
        s.ps.ammo[slot] = Ammo { mag, reserve };
        if s.ps.slot as usize == slot {
            s.ps.reload_t = 0.0;
            s.ps.switch_t = 0.5;
        }
        let (p, yaw) = (s.ps.pos, s.ps.yaw);
        self.drop_gun(p + V3::from_yaw(yaw) * 0.3, yaw, old.0, old.1.mag, old.1.reserve);
        self.push(Ev::Pickup { who: id as u8, pos: info.pos, gun: info.gun, weapon: true });
        true
    }

    fn kill(&mut self, victim: usize, attacker: Option<usize>, weapon: u8, head: bool) {
        self.drop_flag(victim);
        // El caído deja el arma que llevaba en la mano, y su cartuchera, que vale para cualquiera
        if let Some(v) = self.slots[victim].as_ref() {
            if !v.zombie && v.alive {
                let slot = (v.ps.slot as usize).min(2);
                let (pos, yaw, g, a) = (v.ps.pos, v.ps.yaw, v.ps.guns[slot], v.ps.ammo[slot]);
                let radio = v.ps.strikes > 0 && !self.cfg.training;
                self.drop_gun(pos, yaw, g, a.mag, a.reserve);
                self.push_drop(pos + V3::right_of_yaw(yaw) * 0.45, yaw, AMMO_POUCH, 0, 0);
                if radio {
                    self.drop_radio(pos - V3::right_of_yaw(yaw) * 0.5);
                }
            } else if v.zombie && v.alive {
                // La munición hay que buscarla: solo la dejan los grandes
                let (pos, yaw) = (v.ps.pos, v.ps.yaw);
                if matches!(v.level, zkind::BRUTE | zkind::GIANT) {
                    self.push_drop(pos, yaw, AMMO_BOX, 0, 0);
                }
            }
        }
        let counting = self.phase == Phase::Playing;
        let vt = self.slots[victim].as_ref().map(|v| v.team).unwrap_or(0);
        let delay = self.respawn_delay(vt);
        let (vname, vteam) = {
            let v = self.slots[victim].as_mut().unwrap();
            v.alive = false;
            v.health = 0.0;
            v.respawn_t = delay;
            v.progress = 0.0;
            if counting {
                v.deaths += 1;
            }
            (v.name.clone(), v.team)
        };
        let killer = attacker.filter(|&a| a != victim && self.slots[a].is_some());
        let mut kname = String::new();
        match killer {
            Some(a) => {
                let k = self.slots[a].as_mut().unwrap();
                kname = k.name.clone();
                let kteam = k.team;
                if counting {
                    k.kills += 1;
                    k.score += 1;
                    if self.mode == Mode::Tdm && kteam != vteam {
                        self.team_scores[kteam as usize] += 1;
                    }
                }
            }
            None => {
                // Un mortero no es culpa de nadie
                if counting && weapon != weapon::MORTAR && matches!(self.mode, Mode::Dm | Mode::Tdm) {
                    let v = self.slots[victim].as_mut().unwrap();
                    v.score -= 1;
                }
            }
        }
        let weapon = if killer.is_none() && !matches!(weapon, BOMB_W | weapon::MORTAR | weapon::FALL) { weapon::SUICIDE } else { weapon };
        self.log(&format!("{} -> {} ({})", if kname.is_empty() { "-" } else { &kname }, vname, weapon));
        self.push(Ev::Kill {
            killer: killer.map(|k| k as u8).unwrap_or(victim as u8),
            victim: victim as u8,
            weapon,
            head,
            killer_name: kname,
            victim_name: vname,
        });
        if counting {
            self.check_score_end();
        }
    }

    // ------------------------------------------------------------------
    // Reaparición
    // ------------------------------------------------------------------

    fn spawn(&mut self, id: usize) {
        let team = self.slots[id].as_ref().unwrap().team;
        let side = self.side_of(id, team);
        let (pos, yaw) = self.pick_spawn(id, team);
        let (nat, rule) = (self.nation_for(id, side), self.arms());
        let people = self.human_count().max(1) as f32;
        let zhealth = 60.0 + 12.0 * self.wave as f32;
        let s = self.slots[id].as_mut().unwrap();
        let mut lo = s.loadout;
        if !self.cfg.training && nat != nation::ZOMBIE {
            // La pistola la pone el juego: una cualquiera de su ejército
            let pistols: Vec<u8> = Loadout::carryable(nat).into_iter().filter(|&g| crate::sim::gun(g).kind == GunKind::Pistol).collect();
            lo.guns[2] = pistols[self.rng.index(pistols.len())];
        }
        s.ps = PState::equip_in(rule, pos, yaw, side, if s.zombie { nation::ZOMBIE } else { nat }, &lo);
        s.alive = true;
        s.fresh = 12.0;
        s.shield = if s.zombie { 0.0 } else { guerra::SHIELD_TIME };
        s.born = pos;
        s.helmet = !s.zombie && crate::figura::has_helmet(s.ps.nation, id as u8);
        s.health = if s.zombie {
            zhealth * match s.level {
                zkind::CRAWLER => 0.7,
                zkind::BRUTE => 3.5,
                zkind::GIANT => 6.0 + 3.0 * people,
                _ => 1.0,
            }
        } else {
            MAX_HEALTH
        };
        s.since_hit = 99.0;
        s.progress = 0.0;
        s.history.clear();
    }

    fn occupied(&self, p: V3, except: usize) -> bool {
        self.slots
            .iter()
            .enumerate()
            .any(|(i, s)| i != except && s.as_ref().map(|s| s.alive && s.ps.pos.dist_flat(p) < 1.2).unwrap_or(false))
    }

    fn pick_spawn(&mut self, id: usize, team: u8) -> (V3, f32) {
        if self.slots[id].as_ref().map(|s| s.zombie).unwrap_or(false) {
            return self.zombie_spawn(id);
        }
        let fixed: Option<&Vec<V3>> = match self.mode {
            Mode::Sd => Some(if team == self.attackers() { &self.world.axis_spawns } else { &self.world.allied_spawns }),
            Mode::Ctf => Some(if team == ALLIES { &self.world.allied_spawns } else { &self.world.axis_spawns }),
            Mode::Zombies => Some(&self.world.allied_spawns),
            _ => None,
        };
        if let Some(list) = fixed {
            let list = list.clone();
            let start = self.rng.index(list.len());
            for k in 0..list.len() {
                let p = list[(start + k) % list.len()];
                if !self.occupied(p, id) {
                    return (p, (v3(0.0, 0.0, 0.0) - p).yaw());
                }
            }
            let p = list[start] + v3(self.rng.range(-1.0, 1.0), 0.0, self.rng.range(-1.0, 1.0));
            return (p, (V3::ZERO - p).yaw());
        }
        // Reaparición dinámica: lejos de los enemigos y fuera de su vista
        let mut cands: Vec<V3> = self.world.waypoints.clone();
        cands.extend(self.world.allied_spawns.iter());
        cands.extend(self.world.axis_spawns.iter());
        let teams = self.mode.teams();
        let enemies: Vec<V3> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let s = s.as_ref()?;
                (i != id && s.alive && (!teams || s.team != team)).then(|| s.ps.eye())
            })
            .collect();
        let friends: Vec<V3> = if teams {
            self.slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    let s = s.as_ref()?;
                    (i != id && s.alive && s.team == team).then_some(s.ps.pos)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut best = (cands[0], f32::MIN);
        for &c in &cands {
            if self.occupied(c, id) {
                continue;
            }
            let eye = c + V3::UP * STAND_EYE;
            let mind = enemies.iter().map(|e| e.dist(eye)).fold(60.0f32, f32::min);
            let mut score = mind.min(60.0);
            if enemies.iter().any(|e| e.dist(eye) < 70.0 && self.world.los(*e, eye)) {
                score -= 40.0;
            }
            if let Some(fd) = friends.iter().map(|f| f.dist(c)).reduce(f32::min) {
                score += (25.0 - fd).max(0.0) * 0.4;
            }
            score += self.rng.range(0.0, 8.0);
            if score > best.1 {
                best = (c, score);
            }
        }
        let p = best.0;
        let face = enemies.first().copied().unwrap_or(V3::ZERO);
        (p, (face - p).yaw())
    }

    // ------------------------------------------------------------------
    // Modos de juego
    // ------------------------------------------------------------------

    fn setup_mode(&mut self) {
        // Los bots se vuelven a crear para el modo nuevo
        for i in 0..self.slots.len() {
            if self.slots[i].as_ref().map(|s| s.is_bot()).unwrap_or(false) {
                self.slots[i] = None;
            }
        }
        self.hq_state = hq_state::NONE;
        self.hq_progress = 0.0;
        self.hq_timer = 3.0;
        self.wave = 0;
        self.zombies_to_spawn = 0;
        self.wave_break = 0.0;
        self.world.board_up(self.mode == Mode::Zombies);
        self.den = None;
        self.smokes.clear();
        self.drops.clear();
        self.team_scores = [0, 0];
        self.round = 0;
        self.grenades.clear();
        self.bomb_state = bomb_state::NONE;
        self.bomb_timer = 0.0;
        for t in 0..2 {
            self.flags[t] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[t] };
        }
        // Reequilibrar equipos al cambiar de modo
        let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].is_some()).collect();
        for (k, &i) in ids.iter().enumerate() {
            let team = if self.mode == Mode::Zombies { ALLIES } else if self.mode.teams() { (k % 2) as u8 } else { 0 };
            let side = self.side_of(i, team);
            let s = self.slots[i].as_mut().unwrap();
            s.team = team;
            s.ps.side = side;
            s.team_req = 0;
            s.alive = false;
            s.respawn_t = 0.5;
            s.kills = 0;
            s.deaths = 0;
            s.score = 0;
        }
        self.phase = Phase::Warmup;
        self.warmup_count = -1.0;
        self.phase_t = 0.0;
        self.log(&format!("Modo: {}", self.mode.name()));
    }

    fn any_human_ready(&self) -> bool {
        self.slots.iter().flatten().any(|s| !s.is_bot() && s.ready)
    }

    /// La partida no empieza hasta que alguna persona haya elegido sus armas. No
    /// hace falta que sea quien la aloja: los amigos pueden ir empezando.
    fn waiting_for_humans(&self) -> bool {
        self.phase == Phase::Warmup && (self.cfg.wait_humans || self.human_count() > 0) && !self.any_human_ready()
    }

    fn enough_players(&self) -> bool {
        if self.cfg.wait_humans && !self.any_human_ready() {
            return false;
        }
        if self.mode == Mode::Zombies {
            return self.human_count() > 0;
        }
        let n = self.player_count();
        if n < self.cfg.min_players.max(1) {
            return false;
        }
        if self.mode.teams() && self.cfg.min_players >= 2 {
            return self.team_count(ALLIES) > 0 && self.team_count(AXIS) > 0;
        }
        true
    }

    fn start_match(&mut self) {
        self.team_scores = [0, 0];
        self.round = 0;
        self.grenades.clear();
        for t in 0..2 {
            self.flags[t] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[t] };
        }
        for s in self.slots.iter_mut().flatten() {
            s.kills = 0;
            s.deaths = 0;
            s.score = 0;
        }
        self.phase = Phase::Playing;
        self.reset_war();
        self.push(Ev::Whistle);
        self.hq_state = hq_state::NONE;
        self.hq_timer = 3.0;
        if self.mode == Mode::Zombies {
            self.wave = 0;
            self.phase_t = 0.0;
            let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| !s.zombie && s.ready).unwrap_or(false)).collect();
            for i in ids {
                self.spawn(i);
            }
            self.world.board_up(true);
            self.hide_ammo();
            self.wave_break = WAVE_BREAK;
            self.announce("Tapia puertas y ventanas y busca munición: ¡vienen zombis!", tone::ALERT);
        } else if self.mode == Mode::Sd {
            self.start_round();
        } else {
            self.phase_t = self.match_seconds();
            let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| s.ready).unwrap_or(false)).collect();
            for i in ids {
                self.spawn(i);
            }
            self.announce(format!("¡Empieza la partida! {}", self.mode.name()), tone::ALERT);
        }
    }

    fn start_round(&mut self) {
        self.round += 1;
        self.drops.clear();
        if self.round == 4 {
            self.announce("Descanso: los equipos cambian de papel", tone::NEUTRAL);
        }
        self.phase = Phase::Playing;
        self.phase_t = SD_ROUND_TIME;
        self.bomb_state = bomb_state::NONE;
        self.bomb_timer = 0.0;
        self.grenades.clear();
        let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| s.ready).unwrap_or(false)).collect();
        for i in ids {
            self.spawn(i);
        }
        let att = self.attackers();
        self.push(Ev::Whistle);
        self.announce(
            if att == ALLIES { format!("Ronda {}: atacan los Aliados. Destruid el objetivo A o B.", self.round) } else { format!("Ronda {}: ataca el Eje. Destruid el objetivo A o B.", self.round) },
            tone::ALERT,
        );
    }

    fn end_round(&mut self, winner: u8, reason: &str) {
        self.team_scores[winner as usize] += 1;
        self.phase = Phase::RoundEnd;
        self.phase_t = 6.0;
        for s in self.slots.iter_mut().flatten() {
            s.progress = 0.0;
            s.ps.busy = false;
        }
        let tone = if winner == ALLIES { tone::ALLIES } else { tone::AXIS };
        self.announce(if winner == ALLIES { format!("{reason}. Ronda para los Aliados.") } else { format!("{reason}. Ronda para el Eje.") }, tone);
        if self.team_scores[winner as usize] >= self.score_limit() {
            self.end_match();
        }
    }

    fn check_score_end(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        let limit = self.score_limit() as i32;
        let done = match self.mode {
            Mode::Dm => self.slots.iter().flatten().any(|s| s.score as i32 >= limit),
            Mode::Tdm | Mode::Ctf | Mode::Hq => self.team_scores.iter().any(|&t| t as i32 >= limit),
            Mode::Sd | Mode::Zombies => false,
        };
        if done {
            self.end_match();
        }
    }

    fn end_match(&mut self) {
        let text = match self.mode {
            Mode::Zombies => format!("Fin de la partida: habéis resistido {} oleadas", self.team_scores[0]),
            Mode::Dm => {
                let best = self.slots.iter().flatten().max_by_key(|s| (s.score, s.kills));
                match best {
                    Some(s) => format!("¡{} gana la partida con {} puntos!", s.name, s.score),
                    None => "Fin de la partida".to_string(),
                }
            }
            _ => {
                let [a, b] = self.team_scores;
                if a > b {
                    format!("¡Victoria de los Aliados! ({a} a {b})")
                } else if b > a {
                    format!("¡Victoria del Eje! ({b} a {a})")
                } else {
                    format!("Empate ({a} a {b})")
                }
            }
        };
        self.phase = Phase::Intermission;
        self.open_vote();
        // Primero se ve la mejor jugada; quien la aloja necesita además tiempo para elegir la siguiente
        self.phase_t = if self.cfg.wait_humans { 22.0 } else { 19.0 };
        self.grenades.clear();
        self.announce(text, tone::ALERT);
    }

    /// Pone el mapa que toca. Un escenario de Blender no se cambia.
    fn change_map(&mut self) {
        if self.world.scene.is_none() {
            self.set_map(self.cfg.map_at(self.played));
        }
    }

    fn use_world(&mut self, world: World) {
        self.war = guerra::War::new();
        self.map_file = map_file(&world);
        self.map_queue.clear();
        self.world = world;
        self.nests = self.world.turrets.clone();
        self.hq_spots = hq_spots(&self.world);
        self.hq_idx = 0;
    }

    fn set_map(&mut self, map: u32) {
        if self.world.map_id != map {
            self.use_world(World::load_map(map));
        }
    }

    /// Tres propuestas para la partida siguiente. Quien juega solo en su partida elige sin votar.
    fn open_vote(&mut self) {
        self.ballot.clear();
        self.slots.iter_mut().flatten().for_each(|s| s.vote = 255);
        if self.human_count() == 0 || self.cfg.wait_humans && self.human_count() == 1 {
            return;
        }
        let maps: Vec<u32> = match self.cfg.maps.len() {
            // Un mapa propio no se cambia con gente dentro
            _ if self.world.scene.is_some() => vec![255],
            0 | 1 if self.cfg.wait_humans => (0..MAPS.len() as u32).collect(),
            _ => self.cfg.maps.clone(),
        };
        let mut all: Vec<(Mode, u32)> = self.cfg.modes.iter().flat_map(|&m| maps.iter().map(move |&k| (m, k))).collect();
        while self.ballot.len() < 3 && !all.is_empty() {
            // Primero los mapas y modos que aún no han salido, para que haya de dónde elegir
            let now = [(self.mode, self.world.map_id)];
            let old = |o: &(Mode, u32)| self.ballot.iter().chain(&now).map(|b| (b.1 == o.1) as u32 * 2 + (b.0 == o.0) as u32).sum::<u32>();
            let best = all.iter().map(old).min().unwrap_or(0);
            let good: Vec<usize> = (0..all.len()).filter(|&k| old(&all[k]) == best).collect();
            let k = good[self.rng.index(good.len())];
            self.ballot.push(all.swap_remove(k));
        }
        if self.ballot.len() < 2 {
            self.ballot.clear();
        }
    }

    fn votes(&self, k: usize) -> usize {
        self.slots.iter().flatten().filter(|s| !s.is_bot() && s.vote as usize == k).count()
    }

    fn next_mode(&mut self) {
        self.played += 1;
        let top = (0..self.ballot.len()).map(|k| self.votes(k)).max().unwrap_or(0);
        if top > 0 {
            // Gana lo más votado; si hay empate, a suertes. Si nadie vota, sigue la rotación
            let best: Vec<usize> = (0..self.ballot.len()).filter(|&k| self.votes(k) == top).collect();
            let (mode, map) = self.ballot[best[self.rng.index(best.len())]];
            if self.world.scene.is_none() {
                self.set_map(map);
            }
            return self.start_mode(mode);
        }
        if self.cfg.shuffle {
            let (mode, map) = deal(&self.cfg, &mut self.bag, &mut self.rng, self.world.map_id);
            if self.world.scene.is_none() {
                self.set_map(map);
            }
            return self.start_mode(mode);
        }
        self.change_map();
        self.mode_idx = (self.mode_idx + 1) % self.cfg.modes.len();
        self.start_mode(self.cfg.modes[self.mode_idx]);
    }

    fn start_mode(&mut self, mode: Mode) {
        self.ballot.clear();
        self.mode = mode;
        self.world.turrets.clone_from(&self.nests);
        self.setup_mode();
        self.announce(format!("Siguiente partida: {}", mode.name()), tone::NEUTRAL);
    }

    /// Lo que pide quien aloja la partida; si ya no viene a cuento, no hace nada.
    pub fn choose(&mut self, c: Choice) {
        match (c, self.phase) {
            (Choice::Wave, Phase::Intermission) if self.mode == Mode::Zombies => {
                for s in self.slots.iter_mut().filter(|s| s.as_ref().is_some_and(|s| s.zombie)) {
                    *s = None;
                }
                self.zombies_to_spawn = 0;
                self.wave = self.wave.saturating_sub(1);
                self.world.board_up(true);
                self.wave_break = 10.0;
                self.phase = Phase::Playing;
            }
            (Choice::Play(mode, map), _) if crate::world::builtin(map) => {
                self.set_map(map);
                self.start_mode(mode);
            }
            // El mismo mapa propio, con otro modo
            (Choice::Play(mode, 255), _) if self.world.scene.is_some() => self.start_mode(mode),
            (Choice::Kick(id), _) => self.kick(id as usize),
            _ => {}
        }
    }

    fn drop_flag(&mut self, id: usize) {
        if self.mode != Mode::Ctf {
            return;
        }
        for t in 0..2 {
            if self.flags[t].state == flag_state::CARRIED && self.flags[t].carrier as usize == id {
                let pos = self.slots[id].as_ref().map(|s| s.ps.pos).unwrap_or(self.world.flag_bases[t]);
                self.flags[t] = FlagInfo { state: flag_state::DROPPED, carrier: 0, pos: v3(pos.x, 0.0, pos.z) };
                self.flag_drop_t[t] = FLAG_RETURN;
                self.announce(if t as u8 == ALLIES { "La bandera aliada ha caído".to_string() } else { "La bandera del Eje ha caído".to_string() }, tone::NEUTRAL);
            }
        }
    }

    fn update_mode(&mut self, dt: f32) {
        match self.phase {
            Phase::Warmup => {
                if self.enough_players() && !self.waiting_for_humans() {
                    if self.warmup_count < 0.0 {
                        self.warmup_count = 5.0;
                        self.announce("Hay jugadores suficientes: la partida empieza en 5 segundos", tone::NEUTRAL);
                    }
                    self.warmup_count -= dt;
                    self.phase_t = self.warmup_count.max(0.0);
                    if self.warmup_count <= 0.0 {
                        self.warmup_count = -1.0;
                        self.start_match();
                    }
                } else {
                    self.warmup_count = -1.0;
                    self.phase_t = 0.0;
                }
            }
            Phase::Playing => {
                if !self.enough_players() {
                    self.phase = Phase::Warmup;
                    self.announce("Esperando a más jugadores…", tone::NEUTRAL);
                    return;
                }
                match self.mode {
                    Mode::Sd => self.update_sd(dt),
                    Mode::Ctf => {
                        self.update_ctf(dt);
                        self.tick_match_clock(dt);
                    }
                    Mode::Hq => {
                        self.update_hq(dt);
                        self.tick_match_clock(dt);
                    }
                    Mode::Zombies => self.update_zombies(dt),
                    _ => self.tick_match_clock(dt),
                }
            }
            Phase::RoundEnd => {
                self.phase_t -= dt;
                if self.phase_t <= 0.0 {
                    self.start_round();
                }
            }
            Phase::Intermission => {
                self.phase_t -= dt;
                // Con todos los votos dentro no hay a qué esperar
                if !self.ballot.is_empty() && (0..self.ballot.len()).map(|k| self.votes(k)).sum::<usize>() == self.human_count() {
                    self.phase_t = self.phase_t.min(4.0);
                }
                if self.phase_t <= 0.0 {
                    self.next_mode();
                }
            }
        }
    }

    fn tick_match_clock(&mut self, dt: f32) {
        self.phase_t -= dt;
        if self.phase_t <= 0.0 && self.phase == Phase::Playing {
            self.announce("¡Se acabó el tiempo!", tone::NEUTRAL);
            self.end_match();
        }
    }

    fn update_ctf(&mut self, dt: f32) {
        for t in 0..2 {
            match self.flags[t].state {
                flag_state::HOME => self.flags[t].pos = self.world.flag_bases[t],
                flag_state::CARRIED => {
                    let c = self.flags[t].carrier as usize;
                    match self.slots.get(c).and_then(|s| s.as_ref()) {
                        Some(s) if s.alive => self.flags[t].pos = s.ps.pos,
                        _ => self.flags[t] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[t] },
                    }
                }
                _ => {
                    self.flag_drop_t[t] -= dt;
                    if self.flag_drop_t[t] <= 0.0 {
                        self.flags[t] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[t] };
                        self.announce(if t as u8 == ALLIES { "La bandera aliada vuelve a su base".to_string() } else { "La bandera del Eje vuelve a su base".to_string() }, tone::NEUTRAL);
                    }
                }
            }
        }
        for id in 0..self.slots.len() {
            let Some(s) = self.slots[id].as_ref() else { continue };
            if !s.alive {
                continue;
            }
            let (pos, team, name) = (s.ps.pos, s.team as usize, s.name.clone());
            let enemy = 1 - team;
            let ef = self.flags[enemy];
            if (ef.state == flag_state::HOME || ef.state == flag_state::DROPPED) && ef.pos.dist_flat(pos) < FLAG_RADIUS {
                self.flags[enemy] = FlagInfo { state: flag_state::CARRIED, carrier: id as u8, pos };
                let tone = if team == 0 { tone::ALLIES } else { tone::AXIS };
                self.announce(if enemy as u8 == ALLIES { format!("¡{name} tiene la bandera aliada!") } else { format!("¡{name} tiene la bandera del Eje!") }, tone);
            }
            let of = self.flags[team];
            if of.state == flag_state::DROPPED && of.pos.dist_flat(pos) < FLAG_RADIUS {
                self.flags[team] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[team] };
                self.slots[id].as_mut().unwrap().score += 2;
                self.announce(if team as u8 == ALLIES { format!("{name} devuelve la bandera aliada") } else { format!("{name} devuelve la bandera del Eje") }, tone::NEUTRAL);
            }
            let ef = self.flags[enemy];
            if ef.state == flag_state::CARRIED
                && ef.carrier as usize == id
                && self.flags[team].state == flag_state::HOME
                && pos.dist_flat(self.world.flag_bases[team]) < FLAG_RADIUS + 0.6
            {
                self.flags[enemy] = FlagInfo { state: flag_state::HOME, carrier: 0, pos: self.world.flag_bases[enemy] };
                self.team_scores[team] += 1;
                self.slots[id].as_mut().unwrap().score += 10;
                let tone = if team == 0 { tone::ALLIES } else { tone::AXIS };
                self.announce(if team as u8 == ALLIES { format!("¡{name} captura la bandera! Punto para los Aliados") } else { format!("¡{name} captura la bandera! Punto para el Eje") }, tone);
                self.push(Ev::Whistle);
                self.check_score_end();
            }
        }
    }

    fn update_sd(&mut self, dt: f32) {
        let att = self.attackers();
        let def = 1 - att;
        let sites = self.world.bomb_sites;
        let planted_at = sites[self.bomb_site as usize];
        let mut plant: Option<(usize, u8)> = None;
        let mut defused_by: Option<usize> = None;
        for id in 0..self.slots.len() {
            let Some(s) = self.slots[id].as_mut() else { continue };
            if !s.alive {
                s.progress = 0.0;
                s.ps.busy = false;
                continue;
            }
            let mut working = false;
            if s.use_held && s.ps.grounded {
                if self.bomb_state == bomb_state::NONE && s.team == att {
                    if let Some(site) = (0..2).find(|&k| sites[k].dist_flat(s.ps.pos) < SITE_RADIUS) {
                        working = true;
                        s.progress += dt / SD_PLANT_TIME;
                        if s.progress >= 1.0 && plant.is_none() {
                            plant = Some((id, site as u8));
                        }
                    }
                } else if self.bomb_state == bomb_state::PLANTED && s.team == def && planted_at.dist_flat(s.ps.pos) < SITE_RADIUS {
                    working = true;
                    s.progress += dt / SD_DEFUSE_TIME;
                    if s.progress >= 1.0 && defused_by.is_none() {
                        defused_by = Some(id);
                    }
                }
            }
            if !working {
                s.progress = 0.0;
            }
            s.ps.busy = working;
        }
        if let Some((id, site)) = plant {
            self.bomb_state = bomb_state::PLANTED;
            self.bomb_site = site;
            self.bomb_timer = SD_BOMB_TIME;
            for s in self.slots.iter_mut().flatten() {
                s.progress = 0.0;
                s.ps.busy = false;
            }
            let s = self.slots[id].as_mut().unwrap();
            s.score += 3;
            let name = s.name.clone();
            let letter = if site == 0 { "A" } else { "B" };
            self.announce(format!("¡{name} ha colocado la bomba en el objetivo {letter}!"), tone::ALERT);
        }
        if let Some(id) = defused_by {
            self.bomb_state = bomb_state::DEFUSED;
            let s = self.slots[id].as_mut().unwrap();
            s.score += 3;
            let name = s.name.clone();
            self.end_round(def, &format!("{name} ha desactivado la bomba"));
            return;
        }

        if self.bomb_state == bomb_state::PLANTED {
            self.bomb_timer -= dt;
            if self.bomb_timer <= 0.0 {
                self.bomb_state = bomb_state::EXPLODED;
                let p = self.world.bomb_sites[self.bomb_site as usize] + V3::UP * 0.5;
                self.explode(p, None, true, BOMB_W);
                self.end_round(att, "El objetivo ha sido destruido");
                return;
            }
        } else {
            self.phase_t -= dt;
            if self.phase_t <= 0.0 {
                self.end_round(def, "Se acabó el tiempo");
                return;
            }
        }
        let alive = |t: u8| self.slots.iter().flatten().filter(|s| s.team == t && s.alive).count();
        let (aa, da) = (alive(att), alive(def));
        if da == 0 {
            self.end_round(att, if def == ALLIES { "Los Aliados han sido eliminados" } else { "El Eje ha sido eliminado" });
        } else if aa == 0 && self.bomb_state == bomb_state::NONE {
            self.end_round(def, if att == ALLIES { "Los Aliados han sido eliminados" } else { "El Eje ha sido eliminado" });
        }
    }

    // ------------------------------------------------------------------
    // Granadas y explosiones
    // ------------------------------------------------------------------

    fn update_grenades(&mut self, dt: f32) {
        let mut booms = Vec::new();
        let mut bounces = Vec::new();
        for g in self.grenades.iter_mut() {
            if g.rocket {
                // Impacto directo en alguien que esté en el camino
                let (dir, d) = (g.vel.norm(), g.vel.len() * dt);
                let wall = self.world.raycast(g.pos, dir, d).unwrap_or(d);
                let direct = self.slots.iter().enumerate().filter_map(|(i, s)| {
                    let s = s.as_ref().filter(|s| s.alive && i != g.owner as usize)?;
                    hit_body(s, (s.ps.pos, s.ps.yaw, s.ps.crouch), g.pos, dir, wall).map(|h| h.0)
                }).reduce(f32::min);
                if let Some(t) = direct {
                    g.pos += dir * (t - 0.1).max(0.0);
                    g.fuse = 0.0;
                }
            }
            if g.fuse > 0.0 && grenade_step(&self.world, g, dt) {
                bounces.push(g.pos);
            }
            if g.fuse <= 0.0 {
                if g.smoke {
                    self.smokes.push((g.pos, 0.0));
                    self.events.push_back((self.next_event, Ev::Smoke { pos: g.pos }));
                    self.next_event += 1;
                } else {
                    let w = if g.rocket { crate::sim::nation_gun(g.nation, GunKind::Rocket) } else { weapon::GRENADE };
                    booms.push((g.pos, g.owner, if g.charge { weapon::CHARGE } else { w }));
                }
            }
        }
        self.grenades.retain(|g| g.fuse > 0.0);
        for s in self.smokes.iter_mut() {
            s.1 += dt;
        }
        self.smokes.retain(|s| s.1 < SMOKE_TIME);
        for p in bounces {
            self.push(Ev::Bounce { pos: p });
        }
        for (p, owner, w) in booms {
            let owner = owner as usize;
            let o = if self.slots[owner].is_some() { Some(owner) } else { None };
            if w == weapon::CHARGE {
                self.charge(p, o);
            } else {
                self.explode(p, o, false, w);
            }
        }
    }

    fn explode(&mut self, pos: V3, owner: Option<usize>, big: bool, w: u8) {
        self.push(Ev::Explosion { pos, big });
        let (radius, max_dmg) = if big { (14.0, 500.0) } else { (7.5, 230.0) };
        self.blast(pos, owner, radius, max_dmg, big, w);
    }

    // ------------------------------------------------------------------
    // Tick
    // ------------------------------------------------------------------

    pub fn update(&mut self) {
        let dt = DT;
        self.recv_all();
        self.feed_maps();
        self.tick += 1;

        let now = Instant::now();
        let timed_out: Vec<usize> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().filter(|s| !s.is_bot() && now.duration_since(s.last_recv).as_secs_f32() > TIMEOUT_SECS).map(|_| i))
            .collect();
        for i in timed_out {
            self.remove(i, "ha perdido la conexión");
        }

        if self.paused() {
            if self.tick % SNAP_EVERY == 0 {
                self.send_snapshots();
            }
            return;
        }

        // Si cae o se va quien llevaba una ametralladora, se queda en el último sitio donde cabía
        for (k, t) in self.world.turrets.iter_mut().enumerate().filter(|(_, t)| t.carried) {
            t.carried = self.slots.iter().flatten().any(|s| s.alive && s.ps.carrying as usize == k);
        }

        let can_respawn = matches!(self.phase, Phase::Warmup | Phase::Playing) && (!matches!(self.mode, Mode::Sd | Mode::Zombies) || self.phase == Phase::Warmup);
        // Quien juega solo contra los zombis vuelve enseguida: si no, caer sería el final
        let solo = self.mode == Mode::Zombies && self.phase == Phase::Playing && self.human_count() == 1;
        let waiting = self.waiting_for_humans();
        let mut to_spawn = Vec::new();
        for (i, s) in self.slots.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            if s.zombie {
                continue;
            }
            if waiting && s.is_bot() {
                // Los bots no salen a combatir hasta que haya con quién
                s.alive = false;
                continue;
            }
            s.budget = (s.budget + 1.0).min(10.0);
            if !s.ready {
                // Todavía eligiendo armas: no aparece
                s.respawn_t = s.respawn_t.min(0.3);
                continue;
            }
            if s.alive {
                s.fresh = (s.fresh - dt).max(0.0);
                s.since_hit += dt;
                if s.since_hit > 3.5 {
                    s.health = (s.health + 32.0 * dt).min(MAX_HEALTH);
                }
            } else {
                s.respawn_t -= dt;
                let watching = s.watching && s.respawn_t > -REPLAY_WAIT;
                if s.respawn_t <= 0.0 && !watching && (can_respawn || solo && !s.is_bot()) {
                    to_spawn.push(i);
                }
            }
        }
        for i in to_spawn {
            self.spawn(i);
        }

        self.bot_check -= dt;
        if self.bot_check <= 0.0 {
            self.bot_check = 1.0;
            self.manage_bots();
        }
        self.run_bots();
        self.recent_shots.retain(|s| tick_age(s.2, self.tick) < TICK_HZ);
        for s in self.slots.iter_mut().flatten() {
            s.voice_budget = (s.voice_budget + 55.0 * dt).min(30.0);
        }

        if self.cfg.training {
            for s in self.slots.iter_mut().flatten().filter(|s| s.alive && !s.is_bot()) {
                s.ps.refill();
            }
        }
        self.update_grenades(dt);
        self.update_drops(dt);
        self.fade_shields(dt);
        self.watch_idle(dt);
        self.update_war(dt);
        self.update_mode(dt);

        let tick = self.tick;
        for s in self.slots.iter_mut().flatten() {
            s.history.push_back((tick, (s.ps.pos, s.ps.yaw, s.ps.crouch)));
            while s.history.len() > TICK_HZ as usize + 10 {
                s.history.pop_front();
            }
        }

        if self.tick % SNAP_EVERY == 0 {
            self.send_snapshots();
        }
    }

    fn player_infos(&self) -> Vec<PlayerInfo> {
        let carrier = |id: usize| {
            self.mode == Mode::Ctf
                && self.flags.iter().any(|f| f.state == flag_state::CARRIED && f.carrier as usize == id)
        };
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let s = s.as_ref()?;
                Some(PlayerInfo {
                    id: i as u8,
                    name: s.name.clone(),
                    team: s.team,
                    side: s.ps.side,
                    alive: s.alive,
                    crouch: s.ps.crouch,
                    ads: s.ps.ads > 0.5,
                    sprint: s.ps.sprinting,
                    has_flag: carrier(i),
                    slot: s.ps.slot,
                    gun: s.ps.gun_id(),
                    nation: s.ps.nation,
                    level: s.level,
                    bot: s.is_bot(),
                    mounted: if s.alive { s.ps.mounted } else { NO_TURRET },
                    melee: s.ps.melee_t > 0.45,
                    shield: s.shield > 0.0,
                    bare: !s.helmet && crate::figura::has_helmet(s.ps.nation, i as u8),
                    pos: s.ps.pos,
                    yaw: s.ps.yaw,
                    pitch: s.ps.pitch,
                    moving: s.ps.moving,
                    kills: s.kills,
                    deaths: s.deaths,
                    score: s.score,
                    ping: s.ping.round() as u16,
                })
            })
            .collect()
    }

    fn send_snapshots(&mut self) {
        let players = self.player_infos();
        let grenades: Vec<GrenadeInfo> = self.grenades.iter().map(|g| GrenadeInfo { id: g.id, pos: g.pos, side: g.side, nation: g.nation, smoke: g.smoke, rocket: g.rocket, charge: g.charge }).collect();
        let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
        for (at, s) in self.slots.iter().enumerate().filter_map(|(k, s)| Some((k, s.as_ref()?))).filter(|(_, s)| !s.is_bot()) {
            let events: Vec<(u32, Ev)> = self
                .events
                .iter()
                .filter(|(id, e)| *id > s.event_ack && match e {
                    // Solo le importan a quien acierta
                    Ev::Hit { shooter: who } | Ev::Idle { who } => *who as usize == at,
                    _ => true,
                })
                .cloned()
                .collect();
            let snap = Snapshot {
                tick: self.tick,
                ack: s.last_seq,
                mode: self.mode,
                phase: self.phase,
                timer: self.phase_t.max(0.0),
                score_limit: self.score_limit(),
                team_scores: self.team_scores,
                round: self.round,
                attackers: self.attackers(),
                flags: self.flags,
                bomb_state: self.bomb_state,
                bomb_site: self.bomb_site,
                bomb_timer: self.bomb_timer.max(0.0),
                hq_state: self.hq_state,
                hq_owner: self.hq_owner,
                hq_pos: self.hq_pos,
                hq_progress: self.hq_progress,
                allied_nation: self.allied_nation(),
                arms: self.arms(),
                ballot: self.ballot.iter().enumerate().map(|(k, b)| (b.0, b.1 as u8, self.votes(k) as u8)).collect(),
                vote_kick: !self.cfg.wait_humans,
                map: if builtin(self.world.map_id) { self.world.map_id as u8 } else { 255 },
                rain: (self.war.rain * 255.0) as u8,
                wave: self.wave,
                zombies_left: self.zombies_left(),
                progress: s.progress,
                my_team: s.team,
                my_alive: s.alive,
                respawn_in: if s.alive { 0.0 } else { s.respawn_t.max(0.0) },
                health: s.health.max(0.0),
                turrets: self.world.turrets.clone(),
                planks: self.world.planks.clone(),
                me: if s.alive { Some(s.ps.clone()) } else { None },
                players: players.clone(),
                grenades: grenades.clone(),
                smokes: self.smokes.clone(),
                drops: self.drops.iter().map(|d| d.0).collect(),
                events,
            };
            let mut w = W::new(s2c::SNAPSHOT);
            let body = snap.body();
            let base = s.sent.iter().find(|b| b.0 == s.snap_ack).map_or((0, &[][..]), |b| (b.0, &b.1[..]));
            let sent = snap.write(&mut w, base, &body);
            let _ = self.sock.send_to(&w.0, s.addr);
            for p in event_packets(&snap.events, sent) {
                let _ = self.sock.send_to(&p, s.addr);
            }
            out.push((at, body));
        }
        for (at, body) in out {
            let Some(s) = self.slots[at].as_mut() else { continue };
            s.sent.push_back((self.tick, body));
            // Lo anterior a lo confirmado ya no sirve, y sin noticias se vuelve a mandar entero
            while s.sent.len() > KEPT || s.sent.front().is_some_and(|b| b.0 < s.snap_ack) {
                s.sent.pop_front();
            }
        }
    }
}

const BOMB_W: u8 = weapon::BOMB;

fn tick_age(t: u32, now: u32) -> u32 {
    now.saturating_sub(t)
}

/// Sitios posibles del Cuartel General: puntos de paso repartidos por el
/// centro del mapa, lejos de las zonas de reaparición.
fn hq_spots(w: &World) -> Vec<V3> {
    let mean = |v: &Vec<V3>| v.iter().fold(V3::ZERO, |a, b| a + *b) / v.len().max(1) as f32;
    let (a, b) = (mean(&w.allied_spawns), mean(&w.axis_spawns));
    let mut cands: Vec<V3> = w.waypoints.iter().copied().filter(|p| p.dist_flat(a) > 22.0 && p.dist_flat(b) > 22.0 && w.body_free(*p, 1.0, 1.8)).collect();
    cands.extend(w.bomb_sites.iter());
    let mut out: Vec<V3> = Vec::new();
    // Elegir puntos separados entre sí (al menos 18 m)
    while let Some(i) = cands.iter().position(|c| out.iter().all(|o| o.dist_flat(*c) > 18.0)) {
        out.push(cands.remove(i));
        if out.len() >= 8 {
            break;
        }
    }
    if out.is_empty() {
        out.push((a + b) * 0.5);
    }
    out
}

const BOT_NAMES: [[&str; 12]; 5] = [
    ["Miller", "Jackson", "O'Brien", "Kowalski", "Russo", "Walker", "Hayes", "Novak", "Price", "Murphy", "Carter", "Hughes"],
    ["Davies", "MacGregor", "Evans", "Thompson", "Wright", "Price", "Fletcher", "Hall", "Baker", "Cole", "Turner", "Ward"],
    ["Ivanov", "Petrov", "Smirnov", "Volkov", "Sokolov", "Popov", "Kuznetsov", "Morozov", "Lebedev", "Orlov", "Zaitsev", "Belov"],
    ["Weber", "Fischer", "Schmidt", "Becker", "Hoffmann", "Krüger", "Wolf", "Braun", "Keller", "Lang", "Vogel", "Frank"],
    ["Zombi", "Caminante", "Podrido", "Hambriento", "Gruñón", "Sin nombre", "Mordedor", "Errante", "Pálido", "Lento", "Hueco", "Frío"],
];

impl Server {
    // ------------------------------------------------------------------
    // Bots
    // ------------------------------------------------------------------

    fn bot_name(&mut self, nat: u8) -> String {
        let list = BOT_NAMES[(nat as usize).min(4)];
        for _ in 0..30 {
            let base = list[self.rng.index(list.len())];
            let name = if nat == nation::ZOMBIE { base.to_string() } else { format!("{base} [bot]") };
            if !self.slots.iter().flatten().any(|s| s.name == name) {
                return name;
            }
        }
        format!("Bot {}", self.rng.index(1000))
    }

    pub fn add_bot(&mut self, team: u8, zombie: bool) -> Option<usize> {
        let id = self.slots.iter().position(|s| s.is_none())?;
        let side = if zombie { AXIS } else { self.side_of(id, team) };
        let nat = if zombie { nation::ZOMBIE } else { self.nation_of(side) };
        let name = self.bot_name(nat);
        let skill = (self.cfg.bot_skill + self.rng.range(-0.15, 0.15)).clamp(0.0, 1.0);
        let class = self.rng.index(CLASSES.len()) as u8;
        // Pocos francotiradores: cambian a fusilero la mitad de las veces
        let class = if class == 3 && self.rng.chance(0.5) { 0 } else { class };
        let perk_id = self.rng.index(perk::COUNT as usize) as u8;
        let mut opts = Loadout::options(class, nat);
        // Los bots no llevan lanzacohetes: se volarían a sí mismos
        opts.retain(|&g| crate::sim::gun(g).kind != GunKind::Rocket);
        let mut guns = [255; 3];
        if !opts.is_empty() {
            let g = opts[self.rng.index(opts.len())];
            guns[slot_of(crate::sim::gun(g).kind)] = g;
        }
        if self.arms() % arms::ANY_ARMY != arms::CLASSIC && !zombie {
            for k in 0..2 {
                let mut all = choices(self.arms(), nat, k);
                all.retain(|&g| crate::sim::gun(g).kind != GunKind::Rocket);
                guns[k] = all[self.rng.index(all.len())];
            }
        }
        let brain = Brain::new(skill, zombie, (self.rng.f() * 4.0e9) as u64 + id as u64);
        self.slots[id] = Some(Slot {
            addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            name,
            team: if zombie { AXIS } else { team },
            ps: PState::new(V3::ZERO, 0.0, side),
            alive: false,
            health: MAX_HEALTH,
            since_hit: 99.0,
            respawn_t: 0.5 + self.rng.range(0.0, 1.0),
            watching: false,
            last_seq: 0,
            last_recv: Instant::now(),
            event_ack: self.next_event - 1,
            snap_ack: 0,
            sent: VecDeque::new(),
            budget: 4.0,
            team_req: 0,
            army: 255,
            kills: 0,
            deaths: 0,
            score: 0,
            ping: 0.0,
            last_chat: 0,
            vote: 255,
            oust: 255,
            oust_sent: 255,
            oust_tick: 0,
            next_order: 0,
            history: VecDeque::new(),
            use_held: false,
            vault: None,
            lock: None,
            voice_budget: 0.0,
            progress: 0.0,
            loadout: Loadout { class, perk: perk_id, guns },
            level: zkind::WALKER,
            bot: Some(Box::new(brain)),
            zombie,
            melee_cd: 0.0,
            fresh: 0.0,
            ready: true,
            shield: 0.0,
            born: V3::ZERO,
            helmet: true,
            idle: 0.0,
            last_input: Cmd::default(),
        });
        Some(id)
    }

    /// Añade o quita bots para llegar al número configurado.
    fn manage_bots(&mut self) {
        if self.mode == Mode::Zombies {
            // Los soldados bots acompañan a los humanos; los zombis van aparte
            let soldiers = self.slots.iter().flatten().filter(|s| s.is_bot() && !s.zombie).count();
            let humans = self.human_count();
            let want = self.cfg.bots.min(4).saturating_sub(humans);
            if soldiers < want {
                self.add_bot(ALLIES, false);
            } else if soldiers > want {
                if let Some(i) = self.slots.iter().position(|s| s.as_ref().map(|s| s.is_bot() && !s.zombie).unwrap_or(false)) {
                    self.remove_quiet(i);
                }
            }
            return;
        }
        let target = self.cfg.bots.min(self.cfg.max_players);
        let total = self.player_count();
        if total < target {
            let team = if self.mode.teams() {
                let (a, b) = (self.team_count(ALLIES), self.team_count(AXIS));
                if a <= b { ALLIES } else { AXIS }
            } else {
                0
            };
            self.add_bot(team, false);
        } else if total > target {
            // Quitar un bot del equipo más numeroso
            let (a, b) = (self.team_count(ALLIES), self.team_count(AXIS));
            let from = if a >= b { ALLIES } else { AXIS };
            let pick = self
                .slots
                .iter()
                .position(|s| s.as_ref().map(|s| s.is_bot() && (!self.mode.teams() || s.team == from)).unwrap_or(false))
                .or_else(|| self.slots.iter().position(|s| s.as_ref().map(|s| s.is_bot()).unwrap_or(false)));
            if let Some(i) = pick {
                self.remove_quiet(i);
            }
        } else if self.mode.teams() {
            // Reequilibrar con bots si un equipo tiene dos más que el otro
            let (a, b) = (self.team_count(ALLIES), self.team_count(AXIS));
            if a.abs_diff(b) >= 2 {
                let from = if a > b { ALLIES } else { AXIS };
                if let Some(i) = self.slots.iter().position(|s| s.as_ref().map(|s| s.is_bot() && s.team == from).unwrap_or(false)) {
                    self.remove_quiet(i);
                    self.add_bot(1 - from, false);
                }
            }
        }
    }

    fn bot_view(&self) -> BotView {
        let players = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let s = s.as_ref()?;
                Some(PView {
                    id: i as u8,
                    team: s.team,
                    alive: s.alive,
                    pos: s.ps.pos,
                    eye: s.ps.eye(),
                    crouch: s.ps.crouch,
                    zombie: s.zombie,
                    bot: s.is_bot(),
                    yaw: s.ps.yaw,
                    carrying: self.mode == Mode::Ctf && self.flags.iter().any(|f| f.state == flag_state::CARRIED && f.carrier as usize == i),
                    moving: s.ps.moving,
                    mounted: s.ps.mounted,
                })
            })
            .collect();
        BotView {
            mode: self.mode,
            phase: self.phase,
            teams: self.mode.teams(),
            players,
            grenades: self.grenades.iter().map(|g| (g.pos, g.fuse, self.slots.get(g.owner as usize).and_then(|s| s.as_ref()).map(|s| s.team).unwrap_or(9))).collect(),
            shots: self.recent_shots.iter().map(|s| (s.0, s.1)).collect(),
            flags: self.flags,
            flag_bases: self.world.flag_bases,
            bomb_state: self.bomb_state,
            bomb_site: self.bomb_site,
            bomb_sites: self.world.bomb_sites,
            attackers: self.attackers(),
            hq_state: self.hq_state,
            hq_pos: self.hq_pos,
            smokes: self.smokes.iter().map(|s| s.0).collect(),
            den: self.den,
            rain: self.war.rain,
        }
    }

    /// La casa que defienden los bots en Zombis: en la que esté la gente y, si no hay nadie en ninguna,
    /// la última o la más cercana a alguien. Con la oleada en marcha solo se encierran para acompañar
    /// a alguien, y salen a por los últimos: si uno se atasca lejos, no acabaría nunca.
    fn pick_den(&self) -> Option<[f32; 4]> {
        let left = self.zombies_to_spawn as usize + self.slots.iter().flatten().filter(|s| s.zombie && s.alive).count();
        let people: Vec<V3> = self.slots.iter().flatten().filter(|s| !s.is_bot() && s.alive).map(|s| s.ps.pos).collect();
        let near = |h: &[f32; 4]| people.first().map_or(0.0, |p| p.dist_flat(v3((h[0] + h[1]) * 0.5, 0.0, (h[2] + h[3]) * 0.5)));
        let company = people.iter().find_map(|p| self.world.house_of(*p));
        if left > 0 {
            return company.filter(|_| left > 2);
        }
        company.or(self.den).or_else(|| self.world.gaps.iter().map(|g| g.house).min_by(|a, b| near(a).total_cmp(&near(b))))
    }

    /// Un bot avisa a su equipo, si le sirve a alguien: a una persona que ande cerca, y sin atosigar.
    fn bot_says(&mut self, id: usize, text: String) {
        let s = self.slots[id].as_ref().unwrap();
        let useful = self.slots.iter().flatten().any(|p| !p.is_bot() && p.alive && p.team == s.team && p.ps.pos.dist(s.ps.pos) < SAY_RANGE);
        let quiet = &mut self.quiet_until[s.team as usize % 2];
        if self.mode.teams() && s.alive && !s.zombie && useful && self.tick >= *quiet {
            *quiet = self.tick + SAY_EVERY;
            let name = s.name.clone();
            self.push(Ev::Chat { from: id as u8, team_only: true, name, text });
        }
    }

    /// «¡Seguidme!»: los bots más cercanos del equipo le siguen; si ya lo hacían, vuelven a lo suyo.
    fn order(&mut self, id: usize) {
        let tick = self.tick;
        let s = self.slots[id].as_mut().unwrap();
        if !self.mode.teams() || !s.alive || s.is_bot() || tick < s.next_order {
            return;
        }
        s.next_order = tick + TICK_HZ;
        let (team, pos) = (s.team, s.ps.pos);
        let mut mates: Vec<(usize, f32, bool)> = (0..self.slots.len())
            .filter_map(|i| {
                let p = self.slots[i].as_ref().filter(|p| p.alive && !p.zombie && p.team == team && !p.ps.is_mounted())?;
                Some((i, p.ps.pos.dist(pos), p.bot.as_ref()?.follow == Some(id as u8)))
            })
            .collect();
        let release = mates.iter().any(|m| m.2);
        mates.retain(|m| if release { m.2 } else { m.1 < ORDER_RANGE });
        mates.sort_by(|a, b| a.1.total_cmp(&b.1));
        mates.truncate(ORDER_MAX);
        for m in &mates {
            if let Some(b) = self.slots[m.0].as_mut().and_then(|p| p.bot.as_mut()) {
                b.obey((!release).then_some(id as u8));
            }
        }
        if let Some(&(i, ..)) = mates.first() {
            let name = self.slots[i].as_ref().unwrap().name.clone();
            self.push(Ev::Chat { from: i as u8, team_only: true, name, text: if release { "¡Entendido, seguimos por nuestra cuenta!" } else { "¡Te seguimos!" }.into() });
        }
    }

    fn run_bots(&mut self) {
        let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| s.is_bot()).unwrap_or(false)).collect();
        if ids.is_empty() {
            return;
        }
        let view = self.bot_view();
        let tick = self.tick;
        for id in ids {
            let (cmd, say) = {
                let s = self.slots[id].as_mut().unwrap();
                let mut brain = s.bot.take().unwrap();
                let cmd = brain.think(id as u8, &view, &self.world, &s.ps, s.alive, s.health, tick);
                let say = brain.say.take();
                s.bot = Some(brain);
                (cmd, say)
            };
            if let Some(text) = say {
                self.bot_says(id, text);
            }
            let s = self.slots[id].as_mut().unwrap();
            s.last_seq = cmd.seq;
            s.last_recv = Instant::now();
            self.apply_cmd(id, &cmd);
        }
    }

    // ------------------------------------------------------------------
    // Cuartel General
    // ------------------------------------------------------------------

    fn update_hq(&mut self, dt: f32) {
        let inside = |s: &Server, t: u8| {
            s.slots.iter().flatten().filter(|p| p.alive && p.team == t && p.ps.pos.dist_flat(s.hq_pos) < HQ_RADIUS && (p.ps.pos.y - s.hq_pos.y).abs() < 2.5).count()
        };
        match self.hq_state {
            hq_state::NONE => {
                self.hq_timer -= dt;
                if self.hq_timer <= 0.0 {
                    let n = self.hq_spots.len();
                    let mut k = self.rng.index(n);
                    if n > 1 && k == self.hq_idx {
                        k = (k + 1) % n;
                    }
                    self.hq_idx = k;
                    self.hq_pos = self.hq_spots[k];
                    self.hq_state = hq_state::NEUTRAL;
                    self.hq_progress = 0.0;
                    self.announce("¡Ha aparecido un cuartel general! Tomadlo", tone::ALERT);
                    self.push(Ev::Whistle);
                }
            }
            hq_state::NEUTRAL => {
                let (a, b) = (inside(self, ALLIES), inside(self, AXIS));
                let who = match (a > 0, b > 0) {
                    (true, false) => Some(ALLIES),
                    (false, true) => Some(AXIS),
                    _ => None,
                };
                match who {
                    Some(t) => {
                        if t != self.hq_capturer {
                            self.hq_capturer = t;
                            self.hq_progress = 0.0;
                        }
                        let n = if t == ALLIES { a } else { b };
                        self.hq_progress += dt / HQ_CAPTURE * (1.0 + 0.25 * (n as f32 - 1.0)).min(2.0);
                        if self.hq_progress >= 1.0 {
                            self.hq_state = hq_state::HELD;
                            self.hq_owner = t;
                            self.hq_progress = 0.0;
                            self.hq_timer = HQ_HOLD;
                            self.hq_point_t = 0.0;
                            let ids: Vec<usize> = (0..self.slots.len())
                                .filter(|&i| self.slots[i].as_ref().map(|p| p.alive && p.team == t && p.ps.pos.dist_flat(self.hq_pos) < HQ_RADIUS).unwrap_or(false))
                                .collect();
                            for i in ids {
                                self.slots[i].as_mut().unwrap().score += 5;
                            }
                            let tone = if t == ALLIES { tone::ALLIES } else { tone::AXIS };
                            self.announce(if t == ALLIES { "Los Aliados han tomado el cuartel general".to_string() } else { "El Eje ha tomado el cuartel general".to_string() }, tone);
                        }
                    }
                    None if a == 0 && b == 0 => self.hq_progress = (self.hq_progress - dt / HQ_CAPTURE * 0.5).max(0.0),
                    None => {}
                }
            }
            _ => {
                let owner = self.hq_owner;
                self.hq_point_t += dt;
                while self.hq_point_t >= HQ_POINT_EVERY {
                    self.hq_point_t -= HQ_POINT_EVERY;
                    self.team_scores[owner as usize] += 1;
                }
                let (mine, theirs) = (inside(self, owner), inside(self, 1 - owner));
                if theirs > 0 && mine == 0 {
                    self.hq_progress += dt / HQ_DESTROY;
                } else {
                    self.hq_progress = (self.hq_progress - dt / HQ_DESTROY * 0.5).max(0.0);
                }
                self.hq_timer -= dt;
                if self.hq_progress >= 1.0 {
                    let enemy = 1 - owner;
                    let ids: Vec<usize> = (0..self.slots.len())
                        .filter(|&i| self.slots[i].as_ref().map(|p| p.alive && p.team == enemy && p.ps.pos.dist_flat(self.hq_pos) < HQ_RADIUS).unwrap_or(false))
                        .collect();
                    for i in ids {
                        self.slots[i].as_mut().unwrap().score += 5;
                    }
                    self.hq_state = hq_state::NONE;
                    self.hq_timer = 6.0;
                    self.hq_progress = 0.0;
                    let tone = if enemy == ALLIES { tone::ALLIES } else { tone::AXIS };
                    self.announce(if enemy == ALLIES { "¡Los Aliados han destruido el cuartel general enemigo!".to_string() } else { "¡El Eje ha destruido el cuartel general enemigo!".to_string() }, tone);
                    self.push(Ev::Explosion { pos: self.hq_pos + V3::UP * 0.5, big: false });
                } else if self.hq_timer <= 0.0 {
                    self.hq_state = hq_state::NONE;
                    self.hq_timer = 6.0;
                    self.hq_progress = 0.0;
                    self.announce("El cuartel general se traslada a otro sitio", tone::NEUTRAL);
                }
                self.check_score_end();
            }
        }
    }

    // ------------------------------------------------------------------
    // Zombis
    // ------------------------------------------------------------------

    fn zombies_left(&self) -> u16 {
        if self.mode != Mode::Zombies {
            return 0;
        }
        self.zombies_to_spawn + self.slots.iter().flatten().filter(|s| s.zombie && s.alive).count() as u16
    }

    fn start_wave(&mut self) {
        self.wave += 1;
        let humans = self.slots.iter().flatten().filter(|s| !s.zombie).count() as u16;
        self.zombies_to_spawn = 4 + self.wave * 3 + humans.saturating_sub(1) * 2;
        self.wave_break = 0.0;
        self.giant_due = self.wave % 10 == 0;
        self.revive();
        self.announce(if self.giant_due { format!("Oleada {}: ¡viene el gigante!", self.wave) } else { format!("Oleada {}: ¡ya vienen!", self.wave) }, tone::ALERT);
        self.push(Ev::Whistle);
    }

    /// Los caídos vuelven entre oleadas, a tiempo de ayudar.
    fn revive(&mut self) {
        let ids: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| !s.zombie && !s.alive && s.ready).unwrap_or(false)).collect();
        for i in ids {
            self.spawn(i);
        }
        // Los bots no buscan cajas, que son para la gente: se les repone
        for s in self.slots.iter_mut().flatten().filter(|s| !s.zombie && s.is_bot()) {
            for k in 0..3 {
                s.ps.ammo[k].reserve = s.ps.ammo[k].reserve.max(crate::sim::gun(s.ps.guns[k]).start_reserve);
            }
        }
    }

    fn zombie_spawn(&mut self, _id: usize) -> (V3, f32) {
        // Lejos de los vivos y fuera de su vista
        let humans: Vec<V3> = self.slots.iter().flatten().filter(|s| !s.zombie && s.alive).map(|s| s.ps.eye()).collect();
        let mut cands: Vec<V3> = self.world.waypoints.clone();
        cands.extend(self.world.axis_spawns.iter());
        let mut best = (cands[0], f32::MIN);
        for c in cands {
            let eye = c + V3::UP * 1.5;
            let d = humans.iter().map(|h| h.dist(eye)).fold(200.0f32, f32::min);
            let seen = humans.iter().any(|h| h.dist(eye) < 50.0 && self.world.los(*h, eye));
            // Ni dentro de la casa en la que se defienden
            let shared = self.world.house_of(c).is_some_and(|h| humans.iter().any(|p| self.world.house_of(*p) == Some(h)));
            let score = if d < 14.0 || shared { -100.0 } else { 50.0 - (d - 30.0).abs() } - if seen { 40.0 } else { 0.0 } + self.rng.range(0.0, 15.0);
            if score > best.1 {
                best = (c, score);
            }
        }
        let face = humans.first().copied().unwrap_or(V3::ZERO);
        (best.0, (face - best.0).yaw())
    }

    fn update_zombies(&mut self, dt: f32) {
        self.build_boards(dt);
        if self.tick % TICK_HZ == 0 {
            self.den = self.pick_den();
        }
        // Ataques cuerpo a cuerpo
        let humans: Vec<(usize, V3)> = (0..self.slots.len())
            .filter_map(|i| self.slots[i].as_ref().filter(|s| !s.zombie && s.alive).map(|s| (i, s.ps.pos)))
            .collect();
        let zombies: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].as_ref().map(|s| s.zombie).unwrap_or(false)).collect();
        let dmg = (28.0 + 1.5 * self.wave as f32).min(45.0);
        for &z in &zombies {
            let s = self.slots[z].as_mut().unwrap();
            s.melee_cd -= dt;
            if !s.alive {
                continue;
            }
            self.breach(z, dt);
            let s = self.slots[z].as_mut().unwrap();
            if s.melee_cd > 0.0 {
                continue;
            }
            let (zp, zf) = (s.ps.pos, V3::from_yaw(s.ps.yaw));
            let (reach, force) = (0.35 + zkind::size(s.level), [1.0, 0.8, 1.5, 2.0][(s.level as usize).min(3)]);
            if let Some(&(h, hp)) = humans.iter().find(|(_, hp)| hp.dist_flat(zp) < reach && (hp.y - zp.y).abs() < 1.2 && (*hp - zp).flat().norm().dot(zf) > 0.2) {
                s.melee_cd = 1.1;
                self.push(Ev::Growl { who: z as u8, pos: zp, attack: true });
                self.damage(h, dmg * force, Some(z), weapon::MELEE, false, zp + V3::UP);
                let _ = hp;
            } else if self.rng.chance(0.002) {
                self.push(Ev::Growl { who: z as u8, pos: zp, attack: false });
            }
        }
        // Retirar zombis caídos y hacer salir nuevos
        for &z in &zombies {
            // Uno encajado en algún sitio no puede dejar la oleada sin acabar
            if self.slots[z].as_ref().is_some_and(|s| s.alive && s.vault.is_none() && s.bot.as_ref().is_some_and(|b| b.parked.1 > 12.0)) {
                let (pos, _) = self.zombie_spawn(z);
                let s = self.slots[z].as_mut().unwrap();
                s.ps.pos = pos;
                s.bot.as_mut().unwrap().parked = (pos, 0.0);
                s.bot.as_mut().unwrap().gap = None;
            }
            let s = self.slots[z].as_ref().unwrap();
            if !s.alive && s.respawn_t < -2.0 {
                self.slots[z] = None;
            } else if !s.alive {
                self.slots[z].as_mut().unwrap().respawn_t -= dt;
            }
        }
        if self.wave_break > 0.0 {
            self.wave_break -= dt;
            self.phase_t = self.wave_break.max(0.0);
            if self.wave_break <= 0.0 {
                self.start_wave();
            }
            return;
        }
        let alive_z = self.slots.iter().flatten().filter(|s| s.zombie && s.alive).count();
        // Cuantos menos quedan para defenderse, menos zombis a la vez
        let living = self.slots.iter().flatten().filter(|s| !s.zombie && s.alive).count();
        let cap = (5 + self.wave as usize).min(8 + 2 * living).min(14);
        if self.zombies_to_spawn > 0 && alive_z < cap && self.rng.chance(0.04) {
            if let Some(id) = self.add_bot(AXIS, true) {
                self.zombies_to_spawn -= 1;
                let kind = if std::mem::take(&mut self.giant_due) { zkind::GIANT } else { zkind::pick(self.wave, self.rng.range(0.0, 1.0)) };
                self.slots[id].as_mut().unwrap().level = kind;
                self.spawn(id);
                let pace = crate::bots::zombie_pace(self.wave, self.rng.range(0.0, 1.0));
                if let Some(b) = self.slots[id].as_mut().and_then(|s| s.bot.as_mut()) {
                    (b.zombie_speed, b.zombie_sprint) = match kind {
                        zkind::CRAWLER => (1.0, false),
                        zkind::BRUTE => (0.42, false),
                        zkind::GIANT => (0.50, false),
                        _ => pace,
                    };
                    b.zombie_crawls = kind == zkind::CRAWLER;
                }
            }
        }
        if living == 0 && self.human_count() != 1 {
            self.team_scores[0] = self.wave.saturating_sub(1);
            self.end_match();
            return;
        }
        if self.zombies_to_spawn == 0 && self.zombies_left() == 0 {
            self.team_scores[0] = self.wave;
            if self.human_count() == 1 && self.wave >= SOLO_WAVES {
                self.end_match();
                return;
            }
            self.announce(format!("¡Oleada {} superada! La siguiente llega en 20 segundos", self.wave), tone::ALLIES);
            self.wave_break = WAVE_BREAK;
            self.revive();
            self.hide_ammo();
        }
    }

    /// Repone las cajas de munición escondidas por el mapa: dentro de las casas y lejos de la gente.
    fn hide_ammo(&mut self) {
        let people: Vec<V3> = self.slots.iter().flatten().filter(|s| !s.zombie && s.alive).map(|s| s.ps.pos).collect();
        let want = (3 + people.len()).min(8);
        loop {
            let boxes: Vec<V3> = self.drops.iter().filter(|d| d.0.gun == AMMO_BOX).map(|d| d.0.pos).collect();
            if boxes.len() >= want {
                return;
            }
            let near = |p: V3| people.iter().map(|q| q.dist(p)).fold(f32::MAX, f32::min);
            let spots: Vec<V3> = self.world.waypoints.iter().copied().filter(|p| (12.0..60.0).contains(&near(*p)) && boxes.iter().all(|b| b.dist(*p) > 12.0)).collect();
            let indoors: Vec<V3> = spots.iter().copied().filter(|p| self.world.house_of(*p).is_some()).collect();
            let from = if indoors.is_empty() || self.rng.chance(0.25) { spots } else { indoors };
            if from.is_empty() {
                return;
            }
            let (p, yaw) = (from[self.rng.index(from.len())], self.rng.range(-3.0, 3.0));
            self.push_drop(p, yaw, AMMO_BOX, 0, 0);
            // Espera a que la encuentren
            self.drops.last_mut().unwrap().3 = f32::MAX;
        }
    }

    /// Tapiar a base de mantener «usar» junto a una puerta o una ventana.
    fn build_boards(&mut self, dt: f32) {
        for id in 0..self.slots.len() {
            let Some(s) = self.slots[id].as_ref().filter(|s| !s.zombie) else { continue };
            let pos = s.ps.pos;
            let free = |k: &usize| {
                let g = &self.world.gaps[*k];
                // Ni con alguien en medio ni con un zombi ya encima
                self.world.planks[*k] < PLANKS
                    && !self.slots.iter().flatten().any(|o| o.alive && (World::body_box(o.ps.pos, crate::sim::PLAYER_R, 1.8).overlaps(&g.b) || o.zombie && o.ps.pos.dist_flat(g.foot(0.0)) < 1.6))
            };
            let gap = Some(()).filter(|_| s.alive && s.use_held && s.ps.grounded && !s.ps.is_mounted() && !s.ps.is_carrying()).and_then(|_| self.world.gap_near(pos)).filter(free);
            let s = self.slots[id].as_mut().unwrap();
            let Some(k) = gap else {
                s.progress = 0.0;
                continue;
            };
            s.progress += dt / PLANK_TIME;
            if s.progress >= 1.0 {
                s.progress = 0.0;
                self.world.planks[k] += 1;
                let pos = self.world.gaps[k].b.center();
                self.push(Ev::Plank { pos, up: true });
            }
        }
    }

    /// Arranca `n` tablones de un hueco.
    fn break_boards(&mut self, k: usize, n: u8) {
        self.world.planks[k] = self.world.planks[k].saturating_sub(n);
        let pos = self.world.gaps[k].b.center();
        self.push(Ev::Plank { pos, up: false });
    }

    /// Los zombis rompen lo tapiado y saltan por las ventanas abiertas.
    fn breach(&mut self, z: usize, dt: f32) {
        let s = self.slots[z].as_mut().unwrap();
        if let Some((from, to, t)) = s.vault {
            let t = (t + dt / VAULT_TIME).min(1.0);
            s.ps.pos = from.lerp(to, t) + V3::UP * ((t * std::f32::consts::PI).sin() * 1.05);
            s.ps.vel = V3::ZERO;
            s.vault = (t < 1.0).then_some((from, to, t));
            return;
        }
        let Some(k) = s.bot.as_ref().and_then(|b| b.gap) else { return };
        let (Some(&n), pos) = (self.world.planks.get(k), s.ps.pos) else { return };
        let g = self.world.gaps[k];
        let d = (pos - g.foot(0.0)).dot(g.out);
        let along = (pos - g.foot(0.0) - g.out * d).flat().len();
        if d.abs() > 1.1 || along > 0.6 || pos.y > 0.6 {
            return;
        }
        if n > 0 && s.melee_cd <= 0.0 {
            s.melee_cd = 1.1;
            let force = match s.level {
                zkind::GIANT => PLANKS,
                zkind::BRUTE => 2,
                _ => 1,
            };
            self.push(Ev::Growl { who: z as u8, pos, attack: true });
            self.break_boards(k, force);
        } else if n == 0 && !g.door && d.abs() > 0.3 {
            s.vault = Some((pos, V3 { y: pos.y, ..g.foot(-d.signum()) }, 0.0));
        }
    }
}


/// Dónde da un disparo en el cuerpo de `s`, contando que hay zombis más grandes que una persona.
fn hit_body(s: &Slot, body: Body, eye: V3, dir: V3, max: f32) -> Option<(f32, Part)> {
    let k = if s.zombie { zkind::size(s.level) } else { 1.0 };
    struck(body, body.0 + (eye - body.0) * (1.0 / k), dir, max / k).map(|(t, part)| (t * k, part))
}

/// Lanza un servidor en un hilo (para "Crear partida"). Devuelve el puerto
/// real y la bandera para detenerlo.
pub fn spawn_listen_server(cfg: ServerConfig) -> std::io::Result<(u16, Arc<AtomicBool>, std::thread::JoinHandle<()>, Arc<Live>)> {
    let server = Server::bind(cfg)?;
    let port = server.local_port();
    let live = server.live.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let h = std::thread::Builder::new().name("servidor".into()).spawn(move || server.run(s2))?;
    Ok((port, stop, h, live))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un aliado con `arma` y un enemigo a `d` metros, en plena calle.
    fn duel(arma: &str, d: f32) -> Server {
        let mut s = Server::bind(ServerConfig { port: 0, modes: vec![Mode::Tdm], ..Default::default() }).unwrap();
        let g = GUNS.iter().position(|g| g.name == arma).unwrap() as u8;
        for (team, z) in [(ALLIES, -46.0), (AXIS, -46.0 + d)] {
            let id = s.add_bot(team, false).unwrap();
            let slot = s.slots[id].as_mut().unwrap();
            let nat = if team == ALLIES { nation::US } else { nation::DE };
            slot.ps = PState::equip(v3(-2.8, 0.0, z), std::f32::consts::FRAC_PI_2, team, nat, &{
                let mut lo = Loadout { class: 0, ..Default::default() };
                lo.guns[slot_of(crate::sim::gun(g).kind)] = g;
                lo
            });
            slot.ps.slot = slot_of(crate::sim::gun(g).kind) as u8;
            slot.alive = true;
            slot.health = MAX_HEALTH;
        }
        s.phase = Phase::Playing;
        s
    }

    fn shoot(s: &mut Server) {
        let ps = &mut s.slots[0].as_mut().unwrap().ps;
        ps.ads = 1.0;
        let cmd = Cmd { yaw: ps.yaw, pitch: ps.pitch, buttons: btn::FIRE | btn::FIRE_PRESSED | btn::ADS, slot: ps.slot, ..Default::default() };
        s.apply_cmd(0, &cmd);
    }

    /// Al caer se ven los últimos segundos con los ojos de quien ha disparado, sin reaparecer
    /// a medias; si se salta, se vuelve al combate sin esperar más de lo normal.
    #[test]
    fn se_repite_la_caida_vista_por_quien_dispara() {
        use crate::client::{FrameInput, NetClient, Status};
        let mut s = Server::bind(ServerConfig { port: 0, modes: vec![Mode::Tdm], min_players: 1, bots: 2, ..Default::default() }).unwrap();
        let world = World::load_map(0);
        let mut c = NetClient::connect_map(format!("127.0.0.1:{}", s.local_port()).parse().unwrap(), "Uno", world.map_id).unwrap();
        let run = |s: &mut Server, c: &mut NetClient, jump: bool| {
            // El enemigo camina en línea recta y nadie más hace daño
            for p in s.slots.iter_mut().flatten() {
                p.health = MAX_HEALTH;
                p.ps.busy = p.is_bot();
            }
            for p in s.slots.iter_mut().flatten().filter(|p| p.is_bot()) {
                p.ps.pos.x = -2.0 + (s.tick % 600) as f32 * 0.005;
            }
            s.update();
            c.update(&FrameInput { jump, ..Default::default() }, DT, &world);
        };
        for _ in 0..12 * TICK_HZ {
            run(&mut s, &mut c, false);
        }
        assert!(c.status == Status::Connected && c.alive(), "no ha entrado");
        let me = c.my_id as usize;
        let foe = s.slots.iter().position(|p| p.as_ref().is_some_and(|p| p.is_bot() && p.alive)).unwrap();
        // Entera, saltada, y casi entera y otra vez desde el principio (para guardarla en vídeo)
        for (skip, again) in [(false, false), (true, false), (false, true)] {
            let mut seen: Vec<(f32, V3)> = Vec::new();
            s.kill(me, Some(foe), 0, false);
            let mut wait = 0;
            while !c.alive() || wait < 10 {
                run(&mut s, &mut c, skip && seen.len() > 20);
                wait += 1;
                assert!(wait < 15 * TICK_HZ, "no reaparece");
                if again && seen.len() as u32 == 3 * TICK_HZ {
                    assert!(c.rewind());
                }
                if let Some(k) = c.watched() {
                    assert_eq!(k.id as usize, foe);
                    assert!(!c.alive(), "ha reaparecido a media repetición");
                    assert!(c.remotes().iter().any(|p| p.id as usize == me), "no se ve a quien cae");
                    seen.push((c.ago(), k.pos));
                }
            }
            let secs = wait as f32 / TICK_HZ as f32;
            if skip {
                assert!(seen.len() < 30 && secs < 3.6, "saltada: {} cuadros y {secs} s", seen.len());
            } else if again {
                let (first, second) = seen.split_at(3 * TICK_HZ as usize);
                assert!(second.len() as u32 > 3 * TICK_HZ && secs < 11.0, "{} cuadros y {secs} s", second.len());
                assert!(second[3..150].iter().zip(&first[3..150]).all(|(a, b)| a.1.dist(b.1) < 0.1), "no se ve lo mismo");
            } else {
                assert!(seen.len() as u32 > 3 * TICK_HZ && secs < 6.5, "{} cuadros y {secs} s", seen.len());
                assert!(seen[0].0 > 4.0 && seen.windows(2).filter(|w| w[0].1.dist(w[1].1) > 0.0).count() > seen.len() / 2, "no se mueve");
            }
            for _ in 0..5 * TICK_HZ {
                run(&mut s, &mut c, false);
            }
        }
    }

    /// Una persona con su cliente en una partida por equipos con bots, ya dentro.
    fn with_bots(bots: usize) -> (Server, crate::client::NetClient, World) {
        use crate::client::{FrameInput, NetClient};
        let mut s = Server::bind(ServerConfig { port: 0, modes: vec![Mode::Tdm], min_players: 1, bots, ..Default::default() }).unwrap();
        let world = World::load_map(0);
        let mut c = NetClient::connect_map(format!("127.0.0.1:{}", s.local_port()).parse().unwrap(), "Uno", world.map_id).unwrap();
        for k in 0..40 * TICK_HZ {
            // Un tiro en la cabeza puede haberlo tumbado justo al final: se espera a que vuelva
            if k > 20 * TICK_HZ && c.alive() {
                break;
            }
            s.slots.iter_mut().flatten().for_each(|p| p.health = MAX_HEALTH);
            s.update();
            c.update(&FrameInput::default(), DT, &world);
        }
        assert!(c.alive() && s.phase == Phase::Playing, "no ha entrado");
        (s, c, world)
    }

    /// «¡Seguidme!»: van con quien los llama, se quedan a su lado y lo dejan si se les vuelve a llamar.
    #[test]
    fn los_bots_siguen_a_quien_los_llama() {
        use crate::client::FrameInput;
        let (mut s, mut c, world) = with_bots(8);
        let me = c.my_id as usize;
        let team = s.slots[me].as_ref().unwrap().team;
        // Sin enemigos: aquí solo se mira si acompañan
        let mates: Vec<usize> = (0..s.slots.len()).filter(|&i| s.slots[i].as_ref().is_some_and(|p| p.is_bot() && p.team == team)).collect();
        assert!(mates.len() >= 3, "{} compañeros", mates.len());
        let mut run = |s: &mut Server, order: bool, secs: u32, to: Option<V3>| {
            for k in 0..secs * TICK_HZ {
                for p in s.slots.iter_mut().flatten() {
                    p.health = MAX_HEALTH;
                    if p.team != team {
                        (p.alive, p.respawn_t) = (false, 9.0);
                    }
                }
                // Camina con sus teclas, por donde iría un bot
                let mut inp = FrameInput { order: order && k == 0, ..Default::default() };
                if let (Some(to), Some(p)) = (to, s.slots[me].as_ref()) {
                    let d = (s.world.nav_target(p.ps.pos, to) - p.ps.pos).flat();
                    if d.len() > 0.1 && p.ps.pos.dist_flat(to) > 1.0 {
                        inp.look_yaw = wrap_angle(d.yaw() - c.view_yaw);
                        inp.fwd = 1.0;
                    }
                }
                s.update();
                c.update(&inp, DT, &world);
            }
            c.events.clone()
        };
        // Que estén todos en pie y nadie en una ametralladora
        run(&mut s, false, 9, None);
        s.slots.iter_mut().flatten().for_each(|p| p.ps.mounted = NO_TURRET);
        // En plena calle
        let at = v3(-2.8, 0.0, -46.0);
        s.slots[me].as_mut().unwrap().ps.pos = at;
        for (k, &i) in mates.iter().enumerate() {
            s.slots[i].as_mut().unwrap().ps.pos = at + v3(0.0, 0.0, 1.0 + k as f32);
        }
        run(&mut s, true, 1, None);
        let following = |s: &Server| -> Vec<usize> { mates.iter().copied().filter(|&i| s.slots[i].as_ref().unwrap().bot.as_ref().unwrap().follow == Some(me as u8)).collect() };
        assert_eq!(following(&s).len(), 3, "no le hacen caso");
        let to = *s.world.waypoints.iter().filter(|w| (25.0..45.0).contains(&w.dist_flat(at))).min_by(|a, b| a.z.abs().total_cmp(&b.z.abs())).unwrap();
        run(&mut s, false, 20, Some(to));
        let here = s.slots[me].as_ref().unwrap().ps.pos;
        assert!(here.dist_flat(at) > 15.0, "no se ha movido");
        for i in following(&s) {
            let d = s.slots[i].as_ref().unwrap().ps.pos.dist(here);
            let p = s.slots[i].as_ref().unwrap();
            assert!(d < 9.0, "uno se ha quedado a {d} m, en {:?}; quien guía, en {here:?} desde {at:?}", p.ps.pos);
        }
        assert_eq!(following(&s).len(), 3);
        run(&mut s, true, 1, None);
        assert!(following(&s).is_empty(), "no lo dejan");
    }

    /// Al acabar se ve la mejor jugada, no la última baja, y nada antes de tiempo.
    #[test]
    fn al_acabar_se_ve_la_mejor_jugada() {
        use crate::client::FrameInput;
        let (mut s, mut c, world) = with_bots(8);
        let side = |s: &Server, t: u8| -> Vec<usize> { (0..s.slots.len()).filter(|&i| s.slots[i].as_ref().is_some_and(|p| p.is_bot() && p.team == t)).collect() };
        let (a, b) = (side(&s, ALLIES), side(&s, AXIS));
        let run = |s: &mut Server, c: &mut crate::client::NetClient, secs: f32| {
            for _ in 0..(secs * TICK_HZ as f32) as u32 {
                for p in s.slots.iter_mut().flatten() {
                    p.health = MAX_HEALTH;
                    p.ps.busy = p.is_bot();
                }
                s.update();
                c.update(&FrameInput::default(), DT, &world);
            }
        };
        // Todo lo de antes de esto queda atrás: aquí no dispara nadie más
        run(&mut s, &mut c, 6.0);
        s.kill(b[0], Some(a[0]), 0, false);
        run(&mut s, &mut c, 1.5);
        s.kill(b[1], Some(a[0]), 0, false);
        run(&mut s, &mut c, 1.5);
        s.kill(b[2], Some(a[0]), 0, false);
        run(&mut s, &mut c, 7.0);
        s.kill(a[1], Some(b[0]), 0, false);
        run(&mut s, &mut c, 0.2);
        assert_eq!(c.finale(), None);
        s.end_match();
        run(&mut s, &mut c, 1.0);
        assert!(c.finale() >= Some(3) && c.watched().is_none(), "{:?}", c.finale());
        run(&mut s, &mut c, 1.5);
        assert_eq!(c.watched().map(|p| p.id as usize), Some(a[0]));
        run(&mut s, &mut c, 9.0);
        assert!(c.finale().is_none() && c.watched().is_none(), "no acaba");
        assert_eq!(s.phase, Phase::Intermission, "no queda tiempo para el marcador");
        // Mientras está el marcador se puede volver a poner
        assert!(c.has_best() && c.rewind());
        run(&mut s, &mut c, 0.5);
        assert_eq!(c.watched().map(|p| p.id as usize), Some(a[0]));
    }

    /// Los avisos de los bots, pocos y solo de quien anda cerca.
    #[test]
    fn los_bots_no_llenan_el_chat() {
        use crate::client::FrameInput;
        let (mut s, mut c, world) = with_bots(12);
        let mut said = 0;
        for _ in 0..90 * TICK_HZ {
            s.update();
            c.update(&FrameInput::default(), DT, &world);
            let mine = c.snap.as_ref().unwrap().my_team;
            said += c.events.iter().filter(|e| matches!(e, Ev::Chat { from, .. } if c.snap.as_ref().unwrap().players.iter().any(|p| p.id == *from && p.team == mine))).count();
        }
        assert!(said <= 10, "{said} avisos en minuto y medio");
    }

    #[test]
    fn la_escopeta_mata_de_cerca_y_apenas_hiere_de_lejos() {
        let mut near = duel("Winchester M1897", 5.0);
        shoot(&mut near);
        assert!(!near.slots[1].as_ref().unwrap().alive, "a 5 m debe matar de un tiro");
        let mut far = duel("Winchester M1897", 32.0);
        shoot(&mut far);
        let foe = far.slots[1].as_ref().unwrap();
        assert!(foe.alive && foe.health > 50.0, "a 32 m no debe matar: {}", foe.health);
    }

    #[test]
    fn el_casco_salva_alguna_vez_y_solo_una() {
        let mut s = duel("Thompson", 10.0);
        let id = GUNS.iter().position(|g| g.name == "Thompson").unwrap() as u8;
        let (mut saved, sniper) = (0, GUNS.iter().position(|g| g.kind == GunKind::Sniper).unwrap() as u8);
        for k in 0..600 {
            // Que no se acabe la partida a mitad
            s.team_scores = [0, 0];
            s.slots.iter_mut().flatten().for_each(|p| p.score = 0);
            let v = s.slots[1].as_mut().unwrap();
            (v.alive, v.health, v.helmet, v.shield) = (true, 30.0, k % 2 == 0, 0.0);
            s.damage(1, 90.0, Some(0), if k % 4 == 2 { sniper } else { id }, true, V3::ZERO);
            let v = s.slots[1].as_ref().unwrap();
            if v.alive {
                assert!(k % 4 == 0 && !v.helmet && v.health <= 20.0, "{k}");
                saved += 1;
            }
        }
        // Uno de cada seis, de los 150 que podían
        assert!((8..50).contains(&saved), "{saved}");
    }

    #[test]
    fn en_las_piernas_duele_menos() {
        let hit = |pitch: f32| {
            let mut s = duel("M1903 Springfield", 5.0);
            s.slots[0].as_mut().unwrap().ps.pitch = pitch;
            shoot(&mut s);
            let foe = s.slots[1].as_ref().unwrap();
            (foe.alive, foe.health)
        };
        assert!(!hit(-0.08).0, "en el pecho mata");
        let (alive, health) = hit(-0.25);
        assert!(alive && health < 10.0, "en las piernas deja malherido: {health}");
    }

    #[test]
    fn tumbado_es_un_blanco_bajo_y_largo() {
        let shot = |pitch: f32, prone: bool| {
            let mut s = duel("M1 Garand", 8.0);
            let foe = &mut s.slots[1].as_mut().unwrap().ps;
            // Mira hacia quien dispara: el cuerpo queda detrás de la cabeza
            foe.yaw = -std::f32::consts::FRAC_PI_2;
            foe.crouch = if prone { 2.0 } else { 0.0 };
            s.slots[0].as_mut().unwrap().ps.pitch = pitch;
            shoot(&mut s);
            s.slots[1].as_ref().unwrap().health
        };
        assert!(shot(-0.06, false) < MAX_HEALTH, "de pie, al pecho");
        assert_eq!(shot(-0.06, true), MAX_HEALTH, "tumbado, la bala pasa por encima");
        assert!(shot(-(1.30f32 / 8.0).atan(), true) < MAX_HEALTH, "apuntando al suelo sí da");
    }

    #[test]
    fn el_cohete_vuela_y_estalla_al_chocar() {
        let mut s = duel("Bazooka M1", 20.0);
        shoot(&mut s);
        assert_eq!(s.grenades.len(), 1);
        assert!(s.slots[1].as_ref().unwrap().alive, "el cohete tarda en llegar");
        for _ in 0..TICK_HZ {
            s.update_grenades(DT);
        }
        assert!(s.grenades.is_empty(), "no ha estallado");
        assert!(!s.slots[1].as_ref().unwrap().alive, "el impacto directo debe matar");
        assert!(s.slots[0].as_ref().unwrap().alive, "a 20 m quien dispara está a salvo");
    }

    /// Nadie puede tumbar la partida con paquetes estropeados o malintencionados.
    #[test]
    fn aguanta_paquetes_malintencionados() {
        let mut s = Server::bind(ServerConfig { port: 0, bots: 6, min_players: 1, ..Default::default() }).unwrap();
        let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
        let mut w = W::new(c2s::CONNECT);
        w.u16(PROTOCOL);
        w.str("Malo");
        w.u32(s.world.map_id);
        let mut rng = Rng::new(99);
        let mut entered = 0;
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, -0.0];
        for round in 0..6000 {
            s.handle(&w.0, addr);
            // Cabecera buena y contenido al azar, con números imposibles de vez en cuando
            let mut p = W::new((round % 7) as u8);
            for _ in 0..rng.index(120) {
                match rng.index(4) {
                    0 => p.f32(odd[rng.index(odd.len())]),
                    1 => p.u8(1),
                    _ => p.u8(rng.index(256) as u8),
                }
            }
            s.handle(&p.0, addr);
            let cmd = Cmd { seq: round, yaw: odd[rng.index(6)], pitch: odd[rng.index(6)], fwd: 127, strafe: -127, buttons: rng.index(65536) as u16, slot: 255, view_tick: u32::MAX };
            let mut c = W::new(c2s::CMDS);
            c.u32(u32::MAX);
            c.u32(u32::MAX);
            for _ in 0..7 {
                c.u8(255);
            }
            c.u8(1);
            c.u8(1);
            c.u8(rng.index(256) as u8);
            c.u8(rng.index(256) as u8);
            c.u16(0);
            write_cmds(&mut c, &[cmd]);
            s.handle(&c.0, addr);
            if let Some(id) = s.slot_of(addr) {
                let ps = &s.slots[id].as_ref().unwrap().ps;
                assert!(ps.pos.len().is_finite() && ps.yaw.is_finite() && ps.pitch.is_finite());
                entered += (s.slots[id].as_ref().unwrap().last_seq > 0) as u32;
            }
            s.update();
        }
        // Que los comandos llegan de verdad a la simulación
        assert!(entered > 1000, "{entered}");
    }

    #[test]
    fn se_avisa_a_quien_da_y_a_quien_recibe() {
        let mut s = duel("M1 Garand", 5.0);
        s.events.clear();
        // Da igual con qué: aquí, una granada
        s.damage(1, 10.0, Some(0), weapon::GRENADE, false, V3::ZERO);
        s.damage(1, 10.0, Some(1), weapon::GRENADE, false, V3::ZERO);
        let count = |f: &dyn Fn(&Ev) -> bool| s.events.iter().filter(|e| f(&e.1)).count();
        assert_eq!(count(&|e| matches!(e, Ev::Hurt { victim: 1, .. })), 2);
        assert_eq!(count(&|e| matches!(e, Ev::Hit { shooter: 0 })), 1);
        assert_eq!(count(&|e| matches!(e, Ev::Hit { shooter: 1 })), 0, "hacerse daño no es acertar");
    }

    #[test]
    fn en_el_entrenamiento_no_se_muere_y_valen_todas_las_armas() {
        let mut s = duel("M1 Garand", 5.0);
        s.cfg.training = true;
        // El de la posición 0 pasa a ser una persona
        s.slots[0].as_mut().unwrap().bot = None;
        // Sin casco: si no, alguna vez salva
        s.slots[1].as_mut().unwrap().helmet = false;
        for _ in 0..30 {
            s.damage(0, 500.0, Some(1), 0, true, V3::ZERO);
        }
        assert!(s.slots[0].as_ref().unwrap().alive);
        s.damage(1, 500.0, Some(0), 0, true, V3::ZERO);
        assert!(!s.slots[1].as_ref().unwrap().alive, "los bots sí caen");
        for &g in TRAINING_GUNS.iter() {
            s.slots[0].as_mut().unwrap().loadout.guns[slot_of(crate::sim::gun(g).kind)] = g;
            s.spawn(0);
            assert!(s.slots[0].as_ref().unwrap().ps.guns.contains(&g));
        }
        assert!(!TRAINING_GUNS.contains(&CLAWS) && TRAINING_GUNS.len() == GUNS.len() - 5);
    }
}
