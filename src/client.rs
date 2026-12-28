//! Cliente de red: conexión, predicción del propio jugador, reconciliación
//! con el servidor e interpolación del resto. Rust puro (sin gráficos).

use crate::mapas::{Download, Info};
use crate::math::*;
use crate::net::*;
use crate::sim::*;
use crate::voz;
use crate::world::World;
use std::path::PathBuf;
use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Instant;

/// Retraso de interpolación (ticks): 6 = 100 ms, dos instantáneas.
pub const INTERP_TICKS: f64 = 4.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Connecting,
    Connected,
    Failed(String),
}

/// Segundos de antes y de después de caer que se vuelven a ver, y lo que tarda en empezar.
const REPLAY_BEFORE: f64 = 3.5;
const REPLAY_AFTER: f64 = 0.7;
const REPLAY_WAIT: f64 = 1.3;
/// Lo que se guarda para la repetición, en pasos del servidor
const REPLAY_KEPT: f64 = 11.0 * TICK_HZ as f64;

/// La mejor jugada: bajas seguidas, con esto como mucho entre dos y en total.
const COMBO_GAP: f64 = 4.0;
const COMBO_LONG: f64 = 4.8;
/// Lo que tarda en salir al acabar la partida
const FINALE_WAIT: f64 = 2.0;
/// Lo que se ve antes de la primera baja
const COMBO_BEFORE: f64 = 2.5;

type Frame = (u32, Vec<PlayerInfo>, Vec<GrenadeInfo>);

/// Una racha en curso: la primera baja, la última y cuántas van (y si ya se ha guardado).
struct Combo {
    first: f64,
    last: f64,
    kills: u8,
    saved: bool,
}

/// Una jugada guardada para verla al acabar la partida.
struct Clip {
    killer: u8,
    kills: u8,
    from: f64,
    to: f64,
    frames: VecDeque<Frame>,
    past: VecDeque<(f64, Ev)>,
}

/// Los últimos segundos, vistos por quien te ha dado. Todo en pasos del servidor.
struct Replay {
    killer: u8,
    /// Cuándo empieza a verse y qué trozo se ve
    start: f64,
    from: f64,
    to: f64,
    /// Es la mejor jugada: se ve lo guardado en `best`
    best: bool,
    /// Copia de lo que se ve, cuando se repite desde el principio: lo reciente ya se habría borrado
    clip: Option<Clip>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    pub fwd: f32,
    pub strafe: f32,
    pub look_yaw: f32,
    pub look_pitch: f32,
    pub fire: bool,
    pub fire_pressed: bool,
    pub ads: bool,
    pub jump: bool,
    pub crouch: bool,
    pub prone: bool,
    pub sprint: bool,
    pub reload: bool,
    pub grenade: bool,
    pub use_key: bool,
    pub slot: Option<u8>,
    /// Rotar entre las tres armas: 1 la siguiente, -1 la anterior
    pub next_slot: i8,
    /// Culatazo (flanco)
    pub melee: bool,
    /// Granada de humo (flanco)
    pub smoke: bool,
    /// Coger o soltar la ametralladora montada (flanco)
    pub mount: bool,
    /// Que los bots cercanos le sigan, o que lo dejen (flanco)
    pub order: bool,
    /// Dejar la carga explosiva (flanco)
    pub charge: bool,
    /// Mirando por los prismáticos
    pub glass: bool,
}

/// Efectos del propio jugador predichos localmente (sin esperar al servidor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LocalFx {
    Shot { gun: u8 },
    Reload { gun: u8 },
    Ping,
    Dry,
    Throw,
    Switch,
    Melee,
    Mount,
}

pub fn resolve(addr: &str) -> Option<SocketAddr> {
    let a = addr.trim();
    if a.is_empty() {
        return None;
    }
    let with_port = if a.contains(':') { a.to_string() } else { format!("{a}:{DEFAULT_PORT}") };
    with_port.to_socket_addrs().ok()?.find(|s| s.is_ipv4())
}

pub struct NetClient {
    sock: UdpSocket,
    pub server: SocketAddr,
    pub status: Status,
    pub my_id: u8,
    pub server_name: String,
    name: String,
    started: Instant,
    last_connect: Instant,
    last_recv: Instant,
    seq: u32,
    pending: VecDeque<Cmd>,
    /// La partida propia está parada: no se mueve nada, solo se sigue en contacto
    pub paused: bool,
    pub pred: Option<PState>,
    pred_err: V3,
    pub view_yaw: f32,
    pub view_pitch: f32,
    kick_back: f32,
    pub recoil: f32,
    pub muzzle: f32,
    pub snap: Option<Snapshot>,
    buf: VecDeque<Frame>,
    combos: HashMap<u8, Combo>,
    best: Option<Clip>,
    /// Cuándo empieza a verse la mejor jugada
    finale_at: Option<f64>,
    replay: Option<Replay>,
    /// Lo ocurrido en los últimos segundos, para la repetición
    past: VecDeque<(f64, Ev)>,
    clock: f64,
    have_clock: bool,
    last_event: u32,
    pub events: Vec<Ev>,
    pub local: Vec<LocalFx>,
    acc: f32,
    rng: Rng,
    replay_rng: Rng,
    edges: u16,
    pub slot: u8,
    pub team_req: u8,
    /// Ejército elegido (255 = el que toque en la partida)
    pub army: u8,
    /// Equipamiento elegido (se manda en cada paquete)
    pub loadout: Loadout,
    /// En el entrenamiento valen todas las armas, también las pistolas
    pub training: bool,
    /// Ya se han elegido las armas: el servidor puede hacerle aparecer
    pub ready: bool,
    /// Lo votado para la partida siguiente (su puesto en `Snapshot::ballot`; 255: nada)
    pub vote: u8,
    /// A quién se vota expulsar, con su nombre: el número pasa a otro si se va
    pub oust: Option<(u8, String)>,
    /// Claves de la voz: la oferta hasta que contesta el servidor, y luego lo acordado
    offer: Option<voz::Offer>,
    lock: Option<voz::Lock>,
    /// Voz recibida, por escuchar: de quién y las muestras
    pub heard: Vec<(u8, Vec<i16>)>,
    chat_id: u16,
    chat_pending: Option<(bool, String, u8)>,
    /// Últimas instantáneas en bruto: el servidor manda solo lo que cambia desde una de ellas
    bases: VecDeque<(u32, Vec<u8>)>,
    pub bytes_in: usize,
    pub bytes_out: usize,
    /// Huella del escenario local (se envía al conectar)
    map_id: u32,
    /// El anfitrión juega en un mapa suyo: se está bajando…
    pub download: Option<Download>,
    /// …o ya está en el disco y hay que abrirlo (ver `map_ready`)
    pub fetched: Option<(Info, PathBuf)>,
}

impl NetClient {
    pub fn connect(server: SocketAddr, name: &str) -> std::io::Result<NetClient> {
        Self::connect_map(server, name, 0)
    }

    pub fn connect_map(server: SocketAddr, name: &str, map_id: u32) -> std::io::Result<NetClient> {
        let sock = UdpSocket::bind(("0.0.0.0", 0))?;
        sock.set_nonblocking(true)?;
        let now = Instant::now();
        let mut c = NetClient {
            sock,
            server,
            status: Status::Connecting,
            my_id: 0,
            server_name: String::new(),
            name: clean_name(name, 20),
            map_id,
            download: None,
            fetched: None,
            started: now,
            last_connect: now,
            last_recv: now,
            seq: 0,
            pending: VecDeque::new(),
            paused: false,
            pred: None,
            pred_err: V3::ZERO,
            view_yaw: 0.0,
            view_pitch: 0.0,
            kick_back: 0.0,
            recoil: 0.0,
            muzzle: 0.0,
            snap: None,
            buf: VecDeque::new(),
            replay: None,
            past: VecDeque::new(),
            combos: HashMap::new(),
            best: None,
            finale_at: None,
            clock: 0.0,
            have_clock: false,
            last_event: 0,
            events: Vec::new(),
            local: Vec::new(),
            acc: 0.0,
            rng: Rng::new(now.elapsed().as_nanos() as u64 ^ 0x5eed),
            replay_rng: Rng::new(7),
            edges: 0,
            slot: 0,
            training: false,
            team_req: 0,
            army: 255,
            loadout: Loadout::default(),
            vote: 255,
            oust: None,
            // El juego lo pone a false hasta que se eligen las armas
            ready: true,
            offer: voz::Offer::new(),
            lock: None,
            heard: Vec::new(),
            chat_id: 0,
            chat_pending: None,
            bases: VecDeque::new(),
            bytes_in: 0,
            bytes_out: 0,
        };
        c.send_connect();
        Ok(c)
    }

    fn send(&mut self, w: &W) {
        self.bytes_out += w.len();
        let _ = self.sock.send_to(&w.0, self.server);
    }

    fn send_connect(&mut self) {
        let mut w = W::new(c2s::CONNECT);
        w.u16(PROTOCOL);
        w.str(&self.name);
        w.u32(self.map_id);
        if let Some(o) = &self.offer {
            w.0.extend(o.public);
        }
        self.send(&w);
        self.last_connect = Instant::now();
    }

    /// Ya se ha abierto el mapa del anfitrión: se vuelve a pedir la entrada.
    pub fn map_ready(&mut self, map_id: u32) {
        self.map_id = map_id;
        self.fetched = None;
        self.started = Instant::now();
        self.send_connect();
    }

    fn on_map_info(&mut self, info: Info) {
        if self.status != Status::Connecting || info.id == self.map_id || self.download.is_some() || self.fetched.is_some() {
            return;
        }
        match info.find() {
            Some(p) => self.fetched = Some((info, p)),
            None => self.download = Some(Download::new(info)),
        }
    }

    fn on_map_data(&mut self, r: &mut R) {
        let Some(d) = self.download.as_mut() else { return };
        if d.receive(r) == Some(true) {
            self.started = Instant::now();
        }
        if d.complete() {
            match d.save() {
                Ok(p) => self.fetched = Some((d.info, p)),
                Err(e) => self.status = Status::Failed(format!("No se ha podido guardar el mapa del anfitrión: {e}")),
            }
            self.download = None;
        }
    }

    pub fn disconnect(&mut self) {
        let w = W::new(c2s::DISCONNECT);
        for _ in 0..3 {
            self.send(&w);
        }
        self.status = Status::Failed("Desconectado".into());
    }

    pub fn send_chat(&mut self, text: &str, team_only: bool) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        self.chat_id = self.chat_id.wrapping_add(1).max(1);
        self.chat_pending = Some((team_only, t.chars().take(100).collect(), 8));
    }

    pub fn render_tick(&self) -> f64 {
        self.clock - INTERP_TICKS
    }

    /// El instante que se está viendo, si es una repetición.
    fn replay_tick(&self) -> Option<f64> {
        self.replay.as_ref().filter(|r| self.clock >= r.start).map(|r| r.from + self.clock - r.start)
    }

    /// Lo grabado que se está viendo: lo reciente o la mejor jugada.
    fn film(&self) -> (&VecDeque<Frame>, &VecDeque<(f64, Ev)>) {
        match &self.best {
            Some(b) if self.replay.as_ref().is_some_and(|r| r.best) => (&b.frames, &b.past),
            _ => self.replay.as_ref().and_then(|r| r.clip.as_ref()).map_or((&self.buf, &self.past), |c| (&c.frames, &c.past)),
        }
    }

    /// Mientras se ve (o está a punto de verse) la mejor jugada: cuántas bajas tiene.
    pub fn finale(&self) -> Option<u8> {
        (self.finale_at.is_some() || self.replay.as_ref().is_some_and(|r| r.best)).then(|| self.best.as_ref().map(|b| b.kills)).flatten()
    }

    /// Apunta una baja, por si es de la mejor jugada de la partida.
    fn count_kill(&mut self, killer: u8, victim: u8) {
        let Some(s) = self.snap.as_ref().filter(|s| s.phase == Phase::Playing) else { return };
        let of = |id: u8| s.players.iter().find(|p| p.id == id);
        let (Some(k), Some(v)) = (of(killer), of(victim)) else { return };
        if killer == victim || k.nation == nation::ZOMBIE || s.mode.teams() && k.team == v.team {
            return;
        }
        let (now, hz) = (self.clock, TICK_HZ as f64);
        let c = self.combos.entry(killer).or_insert(Combo { first: now, last: now, kills: 0, saved: false });
        if now - c.last > COMBO_GAP * hz || now - c.first > COMBO_LONG * hz {
            (c.first, c.kills) = (now, 0);
        }
        (c.last, c.kills, c.saved) = (now, c.kills + 1, false);
    }

    /// Guarda las jugadas que igualan o mejoran a la mejor, en cuanto se ha visto cómo acaban.
    fn save_best(&mut self) {
        let hz = TICK_HZ as f64;
        for (&killer, c) in self.combos.iter_mut() {
            if c.saved || self.clock < c.last + (REPLAY_AFTER + 0.2) * hz {
                continue;
            }
            c.saved = true;
            if self.best.as_ref().is_some_and(|b| b.kills > c.kills) {
                continue;
            }
            // Solo mientras quien la hace siga en pie: no se mira con los ojos de un caído
            let since = c.first - COMBO_BEFORE * hz;
            let mut frames: VecDeque<Frame> = VecDeque::new();
            for f in self.buf.iter().rev().filter(|f| (f.0 as f64) <= c.last + REPLAY_AFTER * hz) {
                let alive = f.1.iter().any(|p| p.id == killer && p.alive);
                if (f.0 as f64) < since || !alive && (f.0 as f64) < c.last {
                    break;
                }
                frames.push_front(f.clone());
            }
            let Some(from) = frames.front().map(|f| f.0 as f64).filter(|f| c.last - f > hz) else { continue };
            let past = self.past.iter().filter(|e| e.0 >= from && e.0 <= c.last + REPLAY_AFTER * hz).cloned().collect();
            self.best = Some(Clip { killer, kills: c.kills, from, to: c.last + REPLAY_AFTER * hz, frames, past });
        }
    }

    /// Vuelve a poner desde el principio la repetición que se ve o, acabada la partida, la mejor
    /// jugada. `false` si no hay ninguna.
    pub fn rewind(&mut self) -> bool {
        let start = self.clock;
        if let Some(mut r) = self.replay.take_if(|r| start >= r.start) {
            if !r.best && r.clip.is_none() {
                let hz = TICK_HZ as f64;
                let frames = self.buf.iter().filter(|f| (r.from - hz..=r.to + hz).contains(&(f.0 as f64))).cloned().collect();
                let past = self.past.iter().filter(|e| (r.from..=r.to).contains(&e.0)).cloned().collect();
                r.clip = Some(Clip { killer: r.killer, kills: 0, from: r.from, to: r.to, frames, past });
            }
            self.replay = Some(Replay { start, ..r });
        } else if self.has_best() {
            self.finale_at = None;
            self.replay = self.best.as_ref().map(|b| Replay { killer: b.killer, start, from: b.from, to: b.to, best: true, clip: None });
        }
        self.replay.as_ref().is_some_and(|r| r.start == start)
    }

    /// Ha acabado la partida y hay una mejor jugada que volver a ver.
    pub fn has_best(&self) -> bool {
        self.best.is_some() && self.snap.as_ref().is_some_and(|s| s.phase == Phase::Intermission)
    }

    fn draw_tick(&self) -> f64 {
        self.replay_tick().unwrap_or(self.render_tick())
    }

    /// Hace cuántos segundos pasó lo que se está viendo (0 si no es una repetición).
    pub fn ago(&self) -> f32 {
        self.replay_tick().map_or(0.0, |t| ((self.render_tick() - t) / TICK_HZ as f64) as f32)
    }

    /// Quien te ha dado, mientras se ve la repetición desde sus ojos.
    pub fn watched(&self) -> Option<PlayerInfo> {
        self.replay_tick()?;
        let id = self.replay.as_ref()?.killer;
        self.remotes().into_iter().find(|p| p.id == id)
    }

    /// Prepara la repetición, si quien ha disparado estuvo vivo y a la vista el tiempo suficiente.
    fn plan_replay(&mut self, killer: u8) {
        let mut from = self.clock;
        for (tick, players, _) in self.buf.iter().rev() {
            if self.clock - *tick as f64 > REPLAY_BEFORE * TICK_HZ as f64 || !players.iter().any(|p| p.id == killer && p.alive) {
                break;
            }
            from = *tick as f64;
        }
        if self.clock - from > TICK_HZ as f64 {
            let hz = TICK_HZ as f64;
            self.replay = Some(Replay { killer, start: self.clock + REPLAY_WAIT * hz, from, to: self.clock + REPLAY_AFTER * hz, best: false, clip: None });
        }
    }

    /// Durante la repetición se oye y se ve lo de entonces, no lo de ahora.
    fn replay_events(&mut self, before: f64) {
        let world = |e: &Ev| matches!(e, Ev::Shot { .. } | Ev::Hurt { .. } | Ev::Explosion { .. } | Ev::Bounce { .. } | Ev::Throw { .. } | Ev::Reload { .. } | Ev::Ping { .. } | Ev::Growl { .. } | Ev::Melee { .. } | Ev::Smoke { .. } | Ev::Shell { .. } | Ev::Helmet { .. });
        self.past.extend(self.events.iter().filter(|e| world(e)).map(|e| (self.clock, e.clone())));
        while self.past.front().is_some_and(|e| e.0 < self.clock - REPLAY_KEPT) {
            self.past.pop_front();
        }
        self.save_best();
        if self.finale_at.is_some_and(|t| self.clock >= t) {
            self.finale_at = None;
            self.replay = self.best.as_ref().map(|b| Replay { killer: b.killer, start: self.clock, from: b.from, to: b.to, best: true, clip: None });
        }
        let Some(now) = self.replay_tick() else { return };
        let then: Vec<Ev> = self.film().1.iter().filter(|e| e.0 > before && e.0 <= now).map(|e| e.1.clone()).collect();
        self.events.retain(|e| !world(e));
        self.events.extend(then);
        if self.replay.as_ref().is_some_and(|r| now >= r.to) {
            self.replay = None;
        }
    }

    pub fn alive(&self) -> bool {
        self.pred.is_some()
    }

    /// Ojo de la cámara del jugador local (con corrección suavizada).
    pub fn eye(&self) -> Option<V3> {
        self.pred.as_ref().map(|p| p.eye() + self.pred_err)
    }

    pub fn me_info(&self) -> Option<&PlayerInfo> {
        self.snap.as_ref()?.players.iter().find(|p| p.id == self.my_id)
    }

    fn recv(&mut self, world: &World) {
        let mut buf = [0u8; 2048];
        for _ in 0..512 {
            match self.sock.recv_from(&mut buf) {
                Ok((n, from)) => {
                    if from != self.server {
                        continue;
                    }
                    self.bytes_in += n;
                    self.last_recv = Instant::now();
                    let data = buf[..n].to_vec();
                    self.handle(&data, world);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => break,
                Err(_) => continue,
            }
        }
    }

    fn handle(&mut self, data: &[u8], world: &World) {
        let Some((kind, mut r)) = R::open(data) else { return };
        match kind {
            s2c::VOICE => {
                let Some(said) = self.lock.as_mut().and_then(|l| l.open(r.rest())) else { return };
                if let Some((who, pcm)) = said.split_first().and_then(|(who, b)| Some((*who, voz::decode(b)?))) {
                    self.heard.push((who, pcm));
                }
            }
            s2c::WELCOME => {
                if self.status == Status::Connecting {
                    let (Some(id), Some(tick), Some(name)) = (r.u8(), r.u32(), r.str()) else { return };
                    self.my_id = id;
                    self.server_name = name;
                    self.clock = tick as f64;
                    self.have_clock = true;
                    self.status = Status::Connected;
                    let key = r.u8().and_then(|_mode| r.take(32));
                    self.lock = key.and_then(|k| self.offer.as_mut()?.agree(k, false));
                }
            }
            s2c::MAP_INFO => {
                if let Some(info) = Info::read(&mut r) {
                    self.on_map_info(info);
                }
            }
            s2c::MAP_DATA => self.on_map_data(&mut r),
            s2c::REJECT | s2c::KICKED => {
                let why = r.str().unwrap_or_else(|| "Rechazado por el servidor".into());
                self.status = Status::Failed(why);
            }
            s2c::SNAPSHOT => {
                if self.status != Status::Connected {
                    return;
                }
                let read = Snapshot::read(&mut r, |t| self.bases.iter().find(|b| b.0 == t).map(|b| &b.1[..]));
                if let Some((s, body)) = read {
                    self.bases.push_back((s.tick, body));
                    if self.bases.len() > KEPT {
                        self.bases.pop_front();
                    }
                    self.on_snapshot(s, world);
                }
            }
            s2c::EVENTS => {
                if self.status != Status::Connected {
                    return;
                }
                let (Some(after), Some(events)) = (r.u32(), read_events(&mut r)) else { return };
                if after <= self.last_event {
                    self.on_events(events);
                }
            }
            _ => {}
        }
    }

    fn on_events(&mut self, events: Vec<(u32, Ev)>) {
        for (id, e) in events {
            if id > self.last_event {
                self.last_event = id;
                // Lo que se coge del suelo pasa a la mano
                if let Ev::Pickup { who, gun, weapon: true, .. } = e {
                    if who == self.my_id {
                        let rule = self.snap.as_ref().map_or(0, |s| s.arms);
                        self.slot = crate::sim::pickup_slot(rule, gun, self.slot).unwrap_or(0) as u8;
                    }
                }
                if let Ev::Kill { killer, victim, .. } = e {
                    self.count_kill(killer, victim);
                    if victim == self.my_id && killer != victim {
                        self.plan_replay(killer);
                    }
                }
                self.events.push(e);
            }
        }
    }

    fn on_snapshot(&mut self, mut s: Snapshot, world: &World) {
        self.on_events(std::mem::take(&mut s.events));
        let newest = self.snap.as_ref().map(|p| p.tick).unwrap_or(0);
        if s.tick <= newest {
            return;
        }
        // Reloj del servidor
        let t = s.tick as f64;
        if !self.have_clock || (t - self.clock).abs() > 20.0 {
            self.clock = t;
            self.have_clock = true;
        } else {
            self.clock += (t - self.clock) * 0.05;
        }
        self.buf.push_back((s.tick, s.players.clone(), s.grenades.clone()));
        while self.buf.front().is_some_and(|b| (b.0 as f64) < t - REPLAY_KEPT) {
            self.buf.pop_front();
        }
        let (was, map) = self.snap.as_ref().map_or((s.phase, s.map), |p| (p.phase, p.map));
        if map != s.map {
            // En otro mapa, lo de antes ya no viene a cuento
            self.replay = None;
            self.past.clear();
            self.buf.drain(..self.buf.len() - 1);
        }
        if was != s.phase && s.phase == Phase::Intermission {
            self.replay = None;
            self.finale_at = Some(t + FINALE_WAIT * TICK_HZ as f64);
        } else if was != s.phase && matches!(was, Phase::Intermission | Phase::Warmup) {
            // Empieza otra partida
            (self.replay, self.finale_at, self.best) = (None, None, None);
            self.combos.clear();
        }
        // Reconciliación de la predicción
        self.pending.retain(|c| c.seq > s.ack);
        match (&s.me, s.my_alive) {
            (Some(ps), true) => {
                let mut p = ps.clone();
                for c in self.pending.iter() {
                    step(world, &mut p, c, &mut self.replay_rng);
                }
                match &self.pred {
                    Some(old) => {
                        let err = old.pos - p.pos;
                        self.pred_err = if err.len() < 2.0 { self.pred_err + err } else { V3::ZERO };
                    }
                    None => {
                        self.replay = None;
                        // Acabamos de reaparecer: mirar hacia donde el servidor indica
                        self.view_yaw = ps.yaw;
                        self.view_pitch = 0.0;
                        self.pred_err = V3::ZERO;
                        self.kick_back = 0.0;
                    }
                }
                self.pred = Some(p);
            }
            _ => self.pred = None,
        }
        self.snap = Some(s);
    }

    /// Segundos de ida y vuelta: órdenes mandadas que el servidor aún no ha confirmado.
    pub fn lag(&self) -> f32 {
        self.pending.len() as f32 * DT
    }

    /// Avanza un fotograma: recibe, genera comandos a 60 Hz, predice y envía.
    pub fn update(&mut self, inp: &FrameInput, dt: f32, world: &World) {
        self.events.clear();
        self.local.clear();
        let before = self.replay_tick().unwrap_or(f64::MAX);
        self.recv(world);

        match self.status {
            Status::Connecting => {
                if self.fetched.is_some() {
                    return;
                }
                if self.started.elapsed().as_secs_f32() > 8.0 {
                    self.status = Status::Failed("No se ha podido conectar con el servidor".into());
                } else if let Some(d) = self.download.as_mut() {
                    for w in d.requests() {
                        let _ = self.sock.send_to(&w.0, self.server);
                    }
                } else if self.last_connect.elapsed().as_secs_f32() > 0.5 {
                    self.send_connect();
                }
                return;
            }
            Status::Failed(_) => return,
            Status::Connected => {}
        }
        if self.last_recv.elapsed().as_secs_f32() > TIMEOUT_SECS {
            self.status = Status::Failed("Se ha perdido la conexión con el servidor".into());
            return;
        }

        // Vista (la orientación la decide el cliente)
        self.view_yaw = wrap_angle(self.view_yaw + inp.look_yaw);
        self.view_pitch = (self.view_pitch + inp.look_pitch).clamp(-1.45, 1.45);
        let rec = self.kick_back * (1.0 - (-7.0 * dt).exp());
        self.view_pitch -= rec;
        self.kick_back -= rec;
        self.recoil = (self.recoil - dt * 7.0).max(0.0);
        self.muzzle = (self.muzzle - dt).max(0.0);
        self.pred_err *= (-12.0 * dt).exp();

        if inp.fire_pressed {
            self.edges |= btn::FIRE_PRESSED;
        }
        if inp.jump {
            self.edges |= btn::JUMP;
        }
        if inp.reload {
            self.edges |= btn::RELOAD;
        }
        if inp.grenade {
            self.edges |= btn::GRENADE;
        }
        if inp.melee {
            self.edges |= btn::MELEE;
        }
        if inp.smoke {
            self.edges |= btn::SMOKE;
        }
        if inp.mount {
            self.edges |= btn::MOUNT;
        }
        if inp.order {
            self.edges |= btn::ORDER;
        }
        if inp.charge {
            self.edges |= btn::CHARGE;
        }
        if let Some(s) = inp.slot {
            self.slot = s.min(2);
        }
        if inp.next_slot != 0 {
            self.slot = if self.training { (self.slot as i8 + inp.next_slot).rem_euclid(3) as u8 } else { (self.slot == 0) as u8 };
        }

        if self.paused {
            self.send_cmds();
            return;
        }
        if inp.jump {
            // Se salta la repetición
            (self.replay, self.finale_at) = (None, None);
        }
        self.clock += dt as f64 * TICK_HZ as f64;
        self.replay_events(before);
        self.acc += dt;
        let mut n = 0;
        while self.acc >= DT && n < 6 {
            self.acc -= DT;
            n += 1;
            self.seq += 1;
            let mut b = self.edges;
            self.edges = 0;
            if inp.fire {
                b |= btn::FIRE;
            }
            if inp.ads {
                b |= btn::ADS;
            }
            if inp.crouch {
                b |= btn::CROUCH;
            }
            if inp.prone {
                b |= btn::PRONE;
            }
            if inp.sprint {
                b |= btn::SPRINT;
            }
            if inp.use_key {
                b |= btn::USE;
            }
            if inp.glass {
                b |= btn::GLASS;
            }
            // Arma vacía del todo (cargador y reserva): se saca otra que tenga munición
            if let Some(p) = self.pred.as_ref().filter(|p| !self.training && !p.is_mounted() && !p.is_carrying()) {
                self.slot = p.slot_for(self.slot);
            }
            let cmd = Cmd {
                seq: self.seq,
                view_tick: self.render_tick().max(0.0) as u32,
                yaw: self.view_yaw,
                pitch: self.view_pitch,
                fwd: Cmd::axis(inp.fwd),
                strafe: Cmd::axis(inp.strafe),
                buttons: b,
                slot: self.slot,
            };
            if let Some(p) = self.pred.as_mut() {
                let gun = p.gun_id();
                let side_kick = p.gun().kick_side * (1.0 - 0.4 * p.ads);
                let out = step(world, p, &cmd, &mut self.rng);
                let gun_after = p.gun_id();
                if p.is_mounted() {
                    // La vista se para donde se para el arma: si no, se mira a un lado y se dispara a otro
                    (self.view_yaw, self.view_pitch) = (p.yaw, p.pitch);
                }
                if out.shot.is_some() {
                    self.view_pitch = (self.view_pitch + out.kick).clamp(-1.45, 1.45);
                    // Sobre el trípode vuelve sola a su sitio; a pulso, solo en parte
                    self.kick_back += out.kick * if p.is_mounted() { 1.0 } else { 0.6 };
                    // Cada arma tira hacia un lado distinto
                    self.view_yaw += (self.rng.range(-1.0, 1.0) + 0.35) * side_kick;
                    self.recoil = 1.0;
                    self.muzzle = 0.05;
                    self.local.push(LocalFx::Shot { gun });
                }
                if out.reload {
                    self.local.push(LocalFx::Reload { gun: gun_after });
                }
                if out.ping {
                    self.local.push(LocalFx::Ping);
                }
                if out.dry {
                    self.local.push(LocalFx::Dry);
                }
                if out.throw.is_some() {
                    self.local.push(LocalFx::Throw);
                }
                if out.switched {
                    self.local.push(LocalFx::Switch);
                }
                if out.melee.is_some() {
                    self.local.push(LocalFx::Melee);
                }
                if out.mount.is_some() {
                    self.local.push(LocalFx::Mount);
                }
            }
            self.pending.push_back(cmd);
            while self.pending.len() > 180 {
                self.pending.pop_front();
            }
            self.send_cmds();
        }
        if self.acc > DT * 4.0 {
            self.acc = 0.0;
        }
    }

    /// Manda un paquete de voz (ver `voz::encode`). Sin claves no se manda nada.
    pub fn say(&mut self, block: &[u8]) {
        if let Some(sealed) = self.lock.as_mut().and_then(|l| l.seal(block)) {
            let mut w = W::new(c2s::VOICE);
            w.0.extend(sealed);
            self.send(&w);
        }
    }

    fn send_cmds(&mut self) {
        let mut w = W::new(c2s::CMDS);
        w.u32(self.snap.as_ref().map(|s| s.tick).unwrap_or(0));
        w.u32(self.last_event);
        w.u8(self.team_req);
        w.u8(self.army);
        w.u8(self.loadout.class);
        w.u8(self.loadout.perk);
        for g in self.loadout.guns {
            w.u8(g);
        }
        w.bool(self.ready);
        w.bool(self.replay.is_some());
        if let Some(s) = &self.snap {
            if s.phase != Phase::Intermission {
                self.vote = 255;
            }
            self.oust.take_if(|o| !s.players.iter().any(|p| p.id == o.0 && p.name == o.1));
        }
        w.u8(self.vote);
        w.u8(self.oust.as_ref().map_or(255, |o| o.0));
        match self.chat_pending.as_mut() {
            Some((team_only, text, left)) => {
                w.u16(self.chat_id);
                w.bool(*team_only);
                w.str(text);
                *left -= 1;
                if *left == 0 {
                    self.chat_pending = None;
                }
            }
            None => w.u16(0),
        }
        let k = self.pending.len().min(4);
        let last: Vec<Cmd> = self.pending.iter().skip(self.pending.len() - k).copied().collect();
        write_cmds(&mut w, &last);
        self.send(&w);
    }

    /// Los demás jugadores, en el instante que se dibuja. En la repetición, también uno mismo.
    pub fn remotes(&self) -> Vec<PlayerInfo> {
        let rt = self.draw_tick();
        let replay = self.replay_tick().is_some();
        let (a, b) = match self.bracket(rt) {
            Some(x) => x,
            None => return Vec::new(),
        };
        let film = self.film().0;
        let (ta, pa, _) = &film[a];
        let (tb, pb, _) = &film[b];
        let t = if tb > ta { ((rt - *ta as f64) / (*tb - *ta) as f64).clamp(0.0, 1.0) as f32 } else { 1.0 };
        pb.iter()
            .filter(|p| replay || p.id != self.my_id)
            .map(|p| {
                let mut out = p.clone();
                if let Some(o) = pa.iter().find(|o| o.id == p.id) {
                    if o.alive == p.alive && o.pos.dist(p.pos) < 5.0 {
                        out.pos = o.pos.lerp(p.pos, t);
                        out.yaw = o.yaw + wrap_angle(p.yaw - o.yaw) * t;
                        out.pitch = lerp(o.pitch, p.pitch, t);
                        out.crouch = lerp(o.crouch, p.crouch, t);
                        out.moving = lerp(o.moving, p.moving, t);
                    }
                }
                out
            })
            .collect()
    }

    pub fn grenades(&self) -> Vec<GrenadeInfo> {
        let rt = self.draw_tick();
        let Some((a, b)) = self.bracket(rt) else { return Vec::new() };
        let film = self.film().0;
        let (ta, _, ga) = &film[a];
        let (tb, _, gb) = &film[b];
        let t = if tb > ta { ((rt - *ta as f64) / (*tb - *ta) as f64).clamp(0.0, 1.0) as f32 } else { 1.0 };
        gb.iter()
            .map(|g| {
                let mut o = *g;
                if let Some(p) = ga.iter().find(|x| x.id == g.id) {
                    o.pos = p.pos.lerp(g.pos, t);
                }
                o
            })
            .collect()
    }

    fn bracket(&self, rt: f64) -> Option<(usize, usize)> {
        let film = self.film().0;
        if film.is_empty() {
            return None;
        }
        let last = film.len() - 1;
        if rt >= film[last].0 as f64 {
            return Some((last, last));
        }
        if rt <= film[0].0 as f64 {
            return Some((0, 0));
        }
        let i = film.partition_point(|b| (b.0 as f64) < rt);
        Some((i - 1, i))
    }
}

/// Busca servidores en la red local (y en este mismo PC).
pub struct LanScanner {
    sock: Option<UdpSocket>,
    nonce: u32,
    last: Option<Instant>,
    pub found: Vec<(SocketAddr, ServerInfo, Instant)>,
}

impl Default for LanScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl LanScanner {
    pub fn new() -> LanScanner {
        let sock = UdpSocket::bind(("0.0.0.0", 0)).ok().and_then(|s| {
            s.set_nonblocking(true).ok()?;
            let _ = s.set_broadcast(true);
            Some(s)
        });
        LanScanner { sock, nonce: 0x4634, last: None, found: Vec::new() }
    }

    pub fn poll(&mut self) {
        let Some(sock) = &self.sock else { return };
        if self.last.map(|t| t.elapsed().as_secs_f32() > 2.0).unwrap_or(true) {
            let mut w = W::new(c2s::DISCOVER);
            w.u32(self.nonce);
            for ip in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                let _ = sock.send_to(&w.0, SocketAddr::new(IpAddr::V4(ip), DEFAULT_PORT));
            }
            self.last = Some(Instant::now());
        }
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = sock.recv_from(&mut buf) {
            let Some((kind, mut r)) = R::open(&buf[..n]) else { continue };
            if kind != s2c::INFO || r.u32() != Some(self.nonce) {
                continue;
            }
            if let Some(info) = ServerInfo::read(&mut r) {
                // El mismo PC aparece por la IP local y por 127.0.0.1: preferir la de red
                let addr = SocketAddr::new(from.ip(), info.port);
                let now = Instant::now();
                match self.found.iter_mut().find(|f| f.0 == addr) {
                    Some(f) => {
                        f.1 = info;
                        f.2 = now;
                    }
                    None => self.found.push((addr, info, now)),
                }
            }
        }
        self.found.retain(|f| f.2.elapsed().as_secs_f32() < 7.0);
        let has_lan_copy = |f: &(SocketAddr, ServerInfo, Instant), all: &Vec<(SocketAddr, ServerInfo, Instant)>| {
            f.0.ip().is_loopback() && all.iter().any(|o| !o.0.ip().is_loopback() && o.1 == f.1)
        };
        let all = self.found.clone();
        self.found.retain(|f| !has_lan_copy(f, &all));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Rng;
    use crate::server::{spawn_listen_server, ServerConfig};

    /// Una partida malintencionada no puede cerrar el juego de quien se une:
    /// se le dan paquetes de verdad con bytes cambiados o cortados.
    #[test]
    fn aguanta_partidas_malintencionadas() {
        let world = World::load_map(0);
        let mut rng = Rng::new(5);
        for mode in Mode::ALL {
            let cfg = ServerConfig { port: 0, bots: 8, min_players: 1, modes: vec![mode], ..Default::default() };
            let (port, stop, thread, _) = spawn_listen_server(cfg).unwrap();
            let mut c = NetClient::connect_map(format!("127.0.0.1:{port}").parse().unwrap(), "Uno", world.map_id).unwrap();
            c.ready = true;
            let mut good: Vec<Vec<u8>> = Vec::new();
            let mut buf = [0u8; 2048];
            let start = Instant::now();
            while good.len() < 60 && start.elapsed().as_secs() < 10 {
                while let Ok((n, _)) = c.sock.recv_from(&mut buf) {
                    c.handle(&buf[..n], &world);
                    good.push(buf[..n].to_vec());
                }
                c.update(&FrameInput::default(), DT, &world);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(good.len() >= 60 && c.snap.is_some(), "{mode:?}: {} paquetes", good.len());
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            thread.join().unwrap();
            let bases = c.bases.clone();
            // Sin tocar se entienden todas las que aún tienen la suya guardada
            let whole = good.iter().rev().filter(|p| p[2] == s2c::SNAPSHOT).take(KEPT / 2);
            assert!(whole.clone().count() > 10 && whole.clone().all(|p| {
                let mut r = R::open(p).unwrap().1;
                Snapshot::read(&mut r, |t| bases.iter().find(|b| b.0 == t).map(|b| &b.1[..])).is_some()
            }));
            let mut read = 0;
            for k in 0..4000 {
                // La mitad se estropea ya comprimida; la otra mitad, por dentro
                let inside = k % 2 == 0;
                let mut p = if inside { bases[rng.index(bases.len())].1.clone() } else { good[rng.index(good.len())].clone() };
                for _ in 0..1 + rng.index(6) {
                    let k = 3 + rng.index(p.len().max(4) - 3);
                    if k < p.len() {
                        p[k] = if rng.index(3) == 0 { 255 } else { rng.index(256) as u8 };
                    }
                }
                if rng.index(4) == 0 {
                    p.truncate(rng.index(p.len()));
                }
                if inside {
                    let mut w = W::new(s2c::SNAPSHOT);
                    w.u32(0);
                    w.u16(p.len() as u16);
                    write_delta(&mut w, &[], &p);
                    w.u8(0);
                    w.u32(0);
                    p = w.0;
                }
                // Sin memoria de los anteriores: un número de orden falso haría
                // que se descartaran todos los siguientes
                c.snap = None;
                c.buf.clear();
                c.bases = bases.clone();
                c.handle(&p, &world);
                read += c.snap.is_some() as u32;
                c.last_recv = Instant::now();
                c.status = Status::Connected;
                c.update(&FrameInput { fwd: 1.0, fire: true, ..Default::default() }, DT, &world);
                let _ = (c.remotes(), c.grenades(), c.eye(), c.me_info());
            }
            assert!(read > 1000, "solo se han leído {read}");
        }
    }
}
