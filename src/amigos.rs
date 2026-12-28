//! Amigos: saber cuándo juegan, escribirles e invitarles, sin cuentas ni servidor.
//!
//! Cada jugador tiene una clave que se crea sola y no sale de su equipo; la parte
//! pública es su identidad. Los juegos de dos amigos se buscan por ella en la red
//! iroh, como las partidas con código (ver `tunel.rs`), y hablan entre sí.
//!
//! Seguridad: todo va cifrado de extremo a extremo y cada extremo demuestra quién
//! es con su clave. Para hacerse amigos, uno crea un código de un solo uso y el
//! otro lo escribe: los dos han querido. A quien no está en la lista se le cuelga
//! sin leerle nada. Lo que mande un amigo también puede venir mal: se lee con `?`,
//! con tope de tamaño y de cantidad, y nunca hace nada sin que el jugador lo pulse.

use crate::net::{clean_name, Mode};
use crate::tunel::{key_of, new_code, parse_code};
use iroh::endpoint::{presets, Connection, RecvStream};
use iroh::{Endpoint, EndpointAddr, PublicKey, SecretKey};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::timeout;

const ALPN: &[u8] = b"eginbeharraren-deia/amigos/1";
const PAIR: &[u8] = b"eginbeharraren-deia/amistad/1";
/// Lo que vale un código de amistad sin usar
const OFFER_TIME: Duration = Duration::from_secs(600);
/// Cada cuánto se busca a los amigos que no están
const SEARCH: Duration = Duration::from_secs(15);
/// Cada cuánto se da señal de vida, y cuánto se espera la del otro
const BEAT: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(35);
/// No se avisa dos veces del mismo amigo en este tiempo, aunque salga y vuelva a entrar
const AGAIN: Duration = Duration::from_secs(300);
pub const MAX_FRIENDS: usize = 50;
pub const MAX_TEXT: usize = 120;
const MAX_FRAME: usize = 600;

pub type Id = [u8; 32];

#[derive(Clone, Debug, PartialEq)]
pub struct Friend {
    pub id: Id,
    pub name: String,
}

/// Lo que un amigo sabe del otro.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Doing {
    pub playing: bool,
    pub mode: u8,
    /// 255: un mapa propio
    pub map: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Playing(Friend, Doing),
    Text(Friend, String),
    /// Con el código de la partida
    Invite(Friend, String),
    Added(Friend),
    /// El código de amistad no ha servido
    NotFound,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Doing(String, Doing),
    Text(String),
    Invite(String),
}

/// Una invitación solo puede llevar un código o la dirección de un servidor.
fn valid_place(s: &str) -> bool {
    parse_code(s).as_deref() == Some(s) || s.len() <= 60 && s.contains(['.', ':']) && s.chars().all(|c| c.is_ascii_alphanumeric() || ".:-".contains(c))
}

impl Msg {
    /// Tamaño (2 octetos), clase y contenido.
    fn frame(&self) -> Vec<u8> {
        let body = match self {
            Msg::Doing(name, d) => [&[1, d.playing as u8, d.mode, d.map], name.as_bytes()].concat(),
            Msg::Text(t) => [&[2], t.as_bytes()].concat(),
            Msg::Invite(c) => [&[3], c.as_bytes()].concat(),
        };
        [&(body.len() as u16).to_le_bytes(), &body[..]].concat()
    }

    fn parse(b: &[u8]) -> Option<Msg> {
        match b {
            [1, playing, mode, map, name @ ..] => Some(Msg::Doing(clean_name(std::str::from_utf8(name).ok()?, 20), Doing { playing: *playing == 1, mode: Mode::from_id(*mode).id(), map: *map })),
            [2, t @ ..] => {
                let t: String = std::str::from_utf8(t).ok()?.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect();
                (!t.trim().is_empty()).then_some(Msg::Text(t))
            }
            [3, c @ ..] => std::str::from_utf8(c).ok().filter(|c| valid_place(c)).map(|c| Msg::Invite(c.to_string())),
            _ => None,
        }
    }
}

struct Link {
    number: u64,
    out: UnboundedSender<Vec<u8>>,
    doing: Doing,
}

#[derive(Default)]
struct Shared {
    friends: Vec<Friend>,
    links: HashMap<Id, Link>,
    count: u64,
    /// Último aviso de cada uno
    told: HashMap<Id, Instant>,
    news: VecDeque<News>,
    /// Mi nombre y qué hago
    me: (String, Doing),
    /// Código de amistad ofrecido, y si ya se puede usar
    offer: Option<(String, bool)>,
    asking: bool,
    changed: bool,
}

type Common = Arc<Mutex<Shared>>;

fn lock(s: &Common) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn friend(&self, id: &Id) -> Option<Friend> {
        self.friends.iter().find(|f| f.id == *id).cloned()
    }

    fn tell(&mut self, n: News) {
        if self.news.len() < 50 {
            self.news.push_back(n);
        }
    }

    fn add(&mut self, id: Id, name: &str) {
        let f = Friend { id, name: clean_name(name, 20) };
        match self.friends.iter().position(|x| x.id == id) {
            Some(k) => self.friends[k] = f.clone(),
            None if self.friends.len() >= MAX_FRIENDS => return,
            None => self.friends.push(f.clone()),
        }
        self.changed = true;
        self.tell(News::Added(f));
    }

    fn receive(&mut self, id: Id, m: Msg) {
        let Some(f) = self.friend(&id) else { return };
        match m {
            Msg::Doing(name, doing) => {
                if name != f.name {
                    self.friends.iter_mut().filter(|f| f.id == id).for_each(|f| f.name = name.clone());
                    self.changed = true;
                }
                let Some(l) = self.links.get_mut(&id) else { return };
                let starts = doing.playing && !l.doing.playing;
                l.doing = doing;
                if starts && self.told.get(&id).is_none_or(|t| t.elapsed() > AGAIN) {
                    self.told.insert(id, Instant::now());
                    self.tell(News::Playing(Friend { id, name }, doing));
                }
            }
            Msg::Text(t) => self.tell(News::Text(f, t)),
            Msg::Invite(c) => self.tell(News::Invite(f, c)),
        }
    }
}

enum Order {
    Offer(String),
    Ask(String),
    Stop,
}

/// Por dónde se buscan: internet o, en las pruebas, este mismo equipo.
#[derive(Clone, Copy, PartialEq)]
pub enum Net {
    Internet,
    Local,
}

impl Net {
    /// `DEIA_LOCAL` une dos juegos del mismo equipo sin internet, para probar.
    pub fn from_env() -> Net {
        if std::env::var_os("DEIA_LOCAL").is_some() { Net::Local } else { Net::Internet }
    }

    async fn open(self, key: SecretKey, alpn: &[u8]) -> Option<Endpoint> {
        let port = local_port(&key.public());
        match self {
            Net::Internet => Endpoint::builder(presets::N0).secret_key(key).alpns(vec![alpn.to_vec()]).bind().await.ok(),
            Net::Local => Endpoint::builder(presets::Minimal).secret_key(key).alpns(vec![alpn.to_vec()]).clear_ip_transports().bind_addr((Ipv4Addr::LOCALHOST, port)).ok()?.bind().await.ok(),
        }
    }

    fn at(self, id: PublicKey) -> EndpointAddr {
        match self {
            Net::Internet => id.into(),
            Net::Local => EndpointAddr::new(id).with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, local_port(&id)))),
        }
    }
}

fn local_port(id: &PublicKey) -> u16 {
    let b = id.as_bytes();
    20000 + u16::from_le_bytes([b[0], b[1]]) % 12000
}

pub struct Friends {
    dir: Option<PathBuf>,
    key: Option<SecretKey>,
    net: Net,
    shared: Common,
    orders: Option<UnboundedSender<Order>>,
}

impl Friends {
    /// Lee la lista guardada en `dir`. No abre nada en la red hasta que hace falta.
    pub fn load(dir: Option<PathBuf>, net: Net) -> Friends {
        let mut shared = Shared::default();
        let text = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join("amigos.txt")).ok()).unwrap_or_default();
        for (id, name) in text.lines().filter_map(|l| l.split_once(' ')).filter_map(|(id, n)| Some((unhex(id)?, n))).take(MAX_FRIENDS) {
            if shared.friend(&id).is_none() {
                shared.friends.push(Friend { id, name: clean_name(name, 20) });
            }
        }
        Friends { dir, key: None, net, shared: Arc::new(Mutex::new(shared)), orders: None }
    }

    /// Los que están conectados primero, y qué hacen (`None`: no están).
    pub fn list(&self) -> Vec<(Friend, Option<Doing>)> {
        let s = lock(&self.shared);
        let mut l: Vec<_> = s.friends.iter().map(|f| (f.clone(), s.links.get(&f.id).map(|l| l.doing))).collect();
        l.sort_by_key(|(f, d)| (d.map_or(2, |d| !d.playing as u8), f.name.to_lowercase()));
        l
    }

    pub fn next_news(&self) -> Option<News> {
        lock(&self.shared).news.pop_front()
    }

    /// El código de amistad ofrecido, y si ya se puede usar.
    pub fn offer(&self) -> Option<(String, bool)> {
        lock(&self.shared).offer.clone()
    }

    pub fn asking(&self) -> bool {
        lock(&self.shared).asking
    }

    /// Una vez por cuadro. Con `on` falso, o sin amigos, no hay nada abierto en la red.
    pub fn tick(&mut self, on: bool, name: &str, doing: Doing) {
        let (busy, save) = {
            let mut s = lock(&self.shared);
            if s.me.1 != doing || s.me.0 != name {
                s.me = (name.to_string(), doing);
                let m = Msg::Doing(s.me.0.clone(), doing).frame();
                s.links.values().for_each(|l| drop(l.out.send(m.clone())));
            }
            (s.offer.is_some() || s.asking || !s.friends.is_empty(), std::mem::take(&mut s.changed))
        };
        if save {
            self.save();
        }
        if on && busy {
            self.start();
        } else if let Some(o) = self.orders.take() {
            let _ = o.send(Order::Stop);
            let mut s = lock(&self.shared);
            s.links.clear();
            (s.offer, s.asking) = (None, false);
        }
    }

    /// Crea un código de un solo uso para que alguien se haga amigo.
    pub fn make_offer(&mut self) {
        let code = new_code();
        lock(&self.shared).offer = Some((code.clone(), false));
        self.order(Order::Offer(code));
    }

    /// Usa el código que ha creado otro. Falso si no es un código.
    pub fn ask(&mut self, text: &str) -> bool {
        let Some(code) = parse_code(text) else { return false };
        lock(&self.shared).asking = true;
        self.order(Order::Ask(code));
        true
    }

    /// Falso si no está conectado.
    pub fn write(&self, to: &Id, text: &str) -> bool {
        Msg::parse(&[&[2], text.as_bytes()].concat()).is_some_and(|m| self.send(to, m))
    }

    pub fn invite(&self, to: &Id, place: &str) -> bool {
        valid_place(place) && self.send(to, Msg::Invite(place.to_string()))
    }

    fn send(&self, to: &Id, m: Msg) -> bool {
        lock(&self.shared).links.get(to).is_some_and(|l| l.out.send(m.frame()).is_ok())
    }

    /// Deja de ser amigo: ni ve cuándo se juega ni puede escribir.
    pub fn remove(&mut self, id: &Id) {
        let mut s = lock(&self.shared);
        s.friends.retain(|f| f.id != *id);
        s.links.remove(id);
        s.changed = true;
    }

    fn save(&self) {
        let Some(d) = &self.dir else { return };
        let text: String = lock(&self.shared).friends.iter().map(|f| format!("{} {}\n", hex(&f.id), f.name)).collect();
        // Primero en otro archivo: un corte de luz a medias no borra la lista
        let new = d.join("amigos.nuevo");
        if std::fs::write(&new, text).is_ok() {
            let _ = std::fs::rename(new, d.join("amigos.txt"));
        }
    }

    fn order(&mut self, o: Order) {
        self.start();
        if let Some(t) = &self.orders {
            let _ = t.send(o);
        }
    }

    fn start(&mut self) {
        if self.orders.as_ref().is_some_and(|o| !o.is_closed()) {
            return;
        }
        let key = self.key.get_or_insert_with(|| self.dir.as_deref().and_then(saved_key).unwrap_or_else(SecretKey::generate)).clone();
        let (tx, rx) = unbounded_channel();
        let (shared, net) = (self.shared.clone(), self.net);
        let run = move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            rt.block_on(work(net, key, shared, rx));
            rt.shutdown_background();
        };
        if std::thread::Builder::new().name("amigos".into()).spawn(run).is_ok() {
            self.orders = Some(tx);
        }
    }
}

impl Drop for Friends {
    fn drop(&mut self) {
        if let Some(o) = &self.orders {
            let _ = o.send(Order::Stop);
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Id> {
    let s = s.trim().as_bytes();
    if s.len() != 64 {
        return None;
    }
    let mut id = [0; 32];
    for (k, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(std::str::from_utf8(&s[k * 2..k * 2 + 2]).ok()?, 16).ok()?;
    }
    Some(id)
}

/// La clave de este jugador. La primera vez se crea, y solo él puede leer el archivo.
fn saved_key(dir: &Path) -> Option<SecretKey> {
    use std::io::Write;
    let path = dir.join("amigos.clave");
    if let Some(k) = std::fs::read_to_string(&path).ok().and_then(|t| unhex(&t)) {
        return Some(SecretKey::from_bytes(&k));
    }
    let _ = std::fs::create_dir_all(dir);
    let key = SecretKey::generate();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(&path).ok()?.write_all(hex(&key.to_bytes()).as_bytes()).ok()?;
    Some(key)
}

async fn work(net: Net, key: SecretKey, shared: Common, mut orders: UnboundedReceiver<Order>) {
    let Some(ep) = net.open(key, ALPN).await else {
        // Se vuelve a intentar con calma: sin red, `start` lo llamaría en cada cuadro
        let _ = timeout(SEARCH, async { while !matches!(orders.recv().await, None | Some(Order::Stop)) {} }).await;
        let mut s = lock(&shared);
        (s.offer, s.asking) = (None, false);
        return;
    };
    let me = *ep.id().as_bytes();
    let calling: Arc<Mutex<HashSet<Id>>> = Default::default();
    let mut search = tokio::time::interval(SEARCH);
    let mut offered: Option<tokio::task::JoinHandle<()>> = None;
    loop {
        tokio::select! {
            i = ep.accept() => {
                let Some(i) = i else { break };
                let shared = shared.clone();
                tokio::spawn(async move {
                    let Ok(Ok(conn)) = timeout(Duration::from_secs(10), async { i.await }).await else { return };
                    link(conn, shared, false).await;
                });
            }
            _ = search.tick() => seek(net, &ep, &shared, &calling, me),
            o = orders.recv() => match o {
                None | Some(Order::Stop) => break,
                Some(Order::Offer(code)) => {
                    offered.take().inspect(|t| t.abort());
                    offered = Some(tokio::spawn(offer(net, code, me, shared.clone())));
                }
                Some(Order::Ask(code)) => {
                    let (ep, shared, calling) = (ep.clone(), shared.clone(), calling.clone());
                    tokio::spawn(async move {
                        let got = ask(net, &ep, &code, &shared).await;
                        let mut s = lock(&shared);
                        s.asking = false;
                        match got {
                            Some((id, name)) if id != me => {
                                s.add(id, &name);
                                drop(s);
                                seek(net, &ep, &shared, &calling, me);
                            }
                            _ => s.tell(News::NotFound),
                        }
                    });
                }
            },
        }
    }
    lock(&shared).links.clear();
    let _ = timeout(Duration::from_millis(500), ep.close()).await;
}

/// Llama a los amigos que no están. De cada pareja llama solo uno, para no cruzarse.
fn seek(net: Net, ep: &Endpoint, shared: &Common, calling: &Arc<Mutex<HashSet<Id>>>, me: Id) {
    let away: Vec<Id> = {
        let s = lock(shared);
        s.friends.iter().map(|f| f.id).filter(|id| me < *id && !s.links.contains_key(id)).collect()
    };
    for id in away {
        let Ok(key) = PublicKey::from_bytes(&id) else { continue };
        if !calling.lock().unwrap().insert(id) {
            continue;
        }
        let (ep, shared, calling) = (ep.clone(), shared.clone(), calling.clone());
        tokio::spawn(async move {
            let conn = timeout(Duration::from_secs(10), ep.connect(net.at(key), ALPN)).await;
            calling.lock().unwrap().remove(&id);
            if let Ok(Ok(conn)) = conn {
                link(conn, shared, true).await;
            }
        });
    }
}

/// Conversación con un amigo, hasta que se vaya. A quien no lo es se le cuelga.
async fn link(conn: Connection, shared: Common, caller: bool) {
    let id = *conn.remote_id().as_bytes();
    let known = lock(&shared).friend(&id).is_some();
    let streams = async { if caller { conn.open_bi().await } else { conn.accept_bi().await } };
    let streams = if known { timeout(Duration::from_secs(10), streams).await.ok().and_then(|s| s.ok()) } else { None };
    let Some((mut send, mut recv)) = streams else {
        conn.close(0u32.into(), b"");
        return;
    };
    let (out, mut queue) = unbounded_channel::<Vec<u8>>();
    let number = {
        let mut s = lock(&shared);
        s.count += 1;
        let number = s.count;
        s.links.insert(id, Link { number, out, doing: Doing::default() });
        number
    };
    let writes = async {
        let mut beat = tokio::time::interval(BEAT);
        loop {
            let m = tokio::select! {
                m = queue.recv() => m,
                _ = beat.tick() => {
                    let s = lock(&shared);
                    Some(Msg::Doing(s.me.0.clone(), s.me.1).frame())
                }
            };
            let Some(m) = m else { return };
            if send.write_all(&m).await.is_err() {
                return;
            }
        }
    };
    let reads = async {
        // Tope de mensajes: 40 de golpe y dos por segundo
        let (mut room, mut last) = (40.0f32, Instant::now());
        while let Ok(Some(b)) = timeout(SILENCE, frame(&mut recv)).await {
            room = (room + last.elapsed().as_secs_f32() * 2.0).min(40.0) - 1.0;
            last = Instant::now();
            if room < 0.0 {
                return;
            }
            // Lo que no se entiende se salta: puede ser de una versión más nueva
            if let Some(m) = Msg::parse(&b) {
                lock(&shared).receive(id, m);
            }
        }
    };
    tokio::select! {
        _ = writes => {}
        _ = reads => {}
    }
    conn.close(0u32.into(), b"");
    let mut s = lock(&shared);
    if s.links.get(&id).is_some_and(|l| l.number == number) {
        s.links.remove(&id);
    }
}

async fn frame(r: &mut RecvStream) -> Option<Vec<u8>> {
    let mut n = [0; 2];
    r.read_exact(&mut n).await.ok()?;
    let n = u16::from_le_bytes(n) as usize;
    if n > MAX_FRAME {
        return None;
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b).await.ok()?;
    Some(b)
}

/// Espera a quien use el código. Su identidad la demuestra al conectar; la mía se la digo.
async fn offer(net: Net, code: String, me: Id, shared: Common) {
    let done = timeout(OFFER_TIME, async {
        let c = code.clone();
        let key = tokio::task::spawn_blocking(move || key_of(&c)).await.ok()?;
        let ep = net.open(key, PAIR).await?;
        if net == Net::Internet {
            timeout(Duration::from_secs(20), ep.online()).await.ok()?;
        }
        if let Some(o) = lock(&shared).offer.as_mut().filter(|o| o.0 == code) {
            o.1 = true;
        }
        let who = loop {
            let i = ep.accept().await?;
            let Ok(Ok(conn)) = timeout(Duration::from_secs(10), async { i.await }).await else { continue };
            let talk = async {
                let (mut send, mut recv) = conn.accept_bi().await.ok()?;
                let name = String::from_utf8(frame(&mut recv).await?).ok()?;
                let mine = [&me[..], lock(&shared).me.0.as_bytes()].concat();
                send.write_all(&[&(mine.len() as u16).to_le_bytes(), &mine[..]].concat()).await.ok()?;
                // Hasta que cuelgue: así se sabe que lo ha recibido
                conn.closed().await;
                Some(name)
            };
            if let Ok(Some(name)) = timeout(Duration::from_secs(10), talk).await {
                break (*conn.remote_id().as_bytes(), name);
            }
        };
        let _ = timeout(Duration::from_millis(500), ep.close()).await;
        Some(who)
    });
    let who = done.await.ok().flatten();
    let mut s = lock(&shared);
    if s.offer.as_ref().is_some_and(|o| o.0 == code) {
        s.offer = None;
    }
    match who {
        Some((id, name)) if id != me => s.add(id, &name),
        _ => s.tell(News::NotFound),
    }
}

/// Identidad y nombre de quien ha creado ese código.
async fn ask(net: Net, ep: &Endpoint, code: &str, shared: &Common) -> Option<(Id, String)> {
    let c = code.to_string();
    let to = tokio::task::spawn_blocking(move || key_of(&c)).await.ok()?.public();
    let name = lock(shared).me.0.clone();
    // Un código recién creado puede tardar unos segundos en conocerse
    for _ in 0..3 {
        if let Ok(Ok(conn)) = timeout(Duration::from_secs(8), ep.connect(net.at(to), PAIR)).await {
            let talk = async {
                let (mut send, mut recv) = conn.open_bi().await.ok()?;
                send.write_all(&[&(name.len() as u16).to_le_bytes(), name.as_bytes()].concat()).await.ok()?;
                let b = frame(&mut recv).await?;
                let (id, name) = b.split_at_checked(32)?;
                Some((id.try_into().ok()?, String::from_utf8(name.to_vec()).ok()?))
            };
            let got = timeout(Duration::from_secs(10), talk).await.ok().flatten();
            conn.close(0u32.into(), b"");
            if got.is_some() {
                return got;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(what: &str, mut f: impl FnMut() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed().as_secs() < 40, "no llega: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("deia-amigos-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn se_hacen_amigos_se_avisan_y_se_escriben() {
        let (da, db) = (dir("a"), dir("b"));
        let mut a = Friends::load(Some(da.clone()), Net::Local);
        let mut b = Friends::load(Some(db.clone()), Net::Local);
        let (idle, zombies) = (Doing::default(), Doing { playing: true, mode: Mode::Zombies.id(), map: 3 });
        a.tick(true, "Ane", idle);
        b.tick(true, "Beñat", idle);
        assert!(a.orders.is_none(), "sin amigos no se abre nada");
        a.make_offer();
        until("código listo", || a.offer().unwrap().1);
        assert!(!b.ask("esto no es un código"));
        assert!(b.ask(&a.offer().unwrap().0));
        let (mut na, mut nb) = (Vec::new(), Vec::new());
        until("conectados", || {
            a.tick(true, "Ane", idle);
            b.tick(true, "Beñat", idle);
            na.extend(a.next_news());
            nb.extend(b.next_news());
            [&a, &b].iter().all(|f| f.list().iter().any(|(_, d)| d.is_some()))
        });
        assert!(matches!(&na[..], [News::Added(f)] if f.name == "Beñat"), "{na:?}");
        assert!(matches!(&nb[..], [News::Added(f)] if f.name == "Ane"), "{nb:?}");
        assert_eq!((a.offer(), b.asking()), (None, false));
        let (fa, fb) = (b.list()[0].0.clone(), a.list()[0].0.clone());

        // Uno se pone a jugar: el otro lo sabe, y solo una vez aunque salga y entre
        for d in [zombies, idle, zombies] {
            a.tick(true, "Ane", d);
        }
        until("aviso", || b.next_news() == Some(News::Playing(fa.clone(), zombies)));
        assert!(b.write(&fa.id, "¿Me invitas?\n") && !b.write(&fa.id, " \n "));
        until("mensaje", || a.next_news() == Some(News::Text(fb.clone(), "¿Me invitas?".into())));
        assert!(a.invite(&fb.id, "mendi-itsaso-haize-42") && !a.invite(&fb.id, "algo raro"));
        until("invitación", || b.next_news() == Some(News::Invite(fa.clone(), "mendi-itsaso-haize-42".into())));
        assert_eq!(b.next_news(), None);

        // Escondido: el otro deja de verlo, y al volver lo recupera con la lista guardada
        b.tick(false, "Beñat", idle);
        until("se va", || a.list()[0].1.is_none());
        drop(b);
        let mut b = Friends::load(Some(db.clone()), Net::Local);
        assert_eq!(b.list()[0].0, fa);
        until("vuelve", || {
            b.tick(true, "Beñat", idle);
            b.list()[0].1 == Some(zombies)
        });

        // Un desconocido que sabe su identidad no entra ni se entera de nada
        let mut c = Friends::load(None, Net::Local);
        lock(&c.shared).friends.push(fa.clone());
        lock(&c.shared).friends.push(fb.clone());
        c.tick(true, "Cotilla", idle);
        let t = Instant::now();
        while t.elapsed().as_secs() < 3 {
            c.tick(true, "Cotilla", idle);
            assert!(c.next_news().is_none() && a.next_news().is_none());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(a.list().len(), 1);

        // Quitarlo corta por los dos lados
        a.remove(&fb.id);
        until("fuera", || b.list()[0].1.is_none());
        assert!(!b.write(&fa.id, "¿Hola?"));
        for d in [da, db] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn lo_que_llega_mal_no_hace_nada() {
        for m in [Msg::Doing("Ane".into(), Doing { playing: true, mode: Mode::Ctf.id(), map: 255 }), Msg::Text("Kaixo".into()), Msg::Invite("85.12.3.4:28960".into())] {
            assert_eq!(Msg::parse(&m.frame()[2..]), Some(m));
        }
        assert_eq!(Msg::parse(&[&[2], "a\u{1b}\n".as_bytes(), "ñ".repeat(500).as_bytes()].concat()), Some(Msg::Text(format!("a{}", "ñ".repeat(MAX_TEXT - 1)))));
        for bad in [&[][..], &[1, 1], &[2], &[2, 0xff], &[3], b"\x03hola", b"\x03http://malo.com/x", b"\x03a.b c", &[9, 9, 9]] {
            assert_eq!(Msg::parse(bad), None, "{bad:?}");
        }
        assert_eq!((unhex("zz"), unhex(&"zz".repeat(32)), unhex(&"ñ".repeat(32))), (None, None, None));
        assert_eq!(unhex(&hex(&[7; 32])), Some([7; 32]));
    }
}
