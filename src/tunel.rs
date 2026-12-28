//! Partidas por internet con un código de palabras, sin IP ni abrir puertos.
//!
//! Quien crea la partida recibe un código («mendi-itsaso-haize-42»). De él sale
//! la clave de su equipo en la red iroh, que lo encuentra esté donde esté y une
//! los dos equipos: directamente si los routers dejan, y si no, por repetidores
//! públicos. El juego no se entera: habla con un puerto de su propio equipo y
//! aquí se llevan los paquetes de un lado a otro.
//!
//! Seguridad: todo va cifrado de extremo a extremo (TLS 1.3), así que los
//! repetidores no pueden leerlo. Quien entra solo alcanza el puerto del juego,
//! nada más del equipo, y solo mientras la partida está abierta.

use iroh::endpoint::{presets, Connection};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

const ALPN: &[u8] = b"eginbeharraren-deia/1";

/// Palabras de los códigos, en euskera y sin letras que falten en otros
/// teclados. No se puede cambiar el orden ni quitar ninguna: los códigos de
/// versiones distintas dejarían de entenderse. Sí se pueden añadir al final.
const WORDS: &str = "abesti adar aho aitona aitor aizkora akats alaba aldapa alga alkate altzari ama amets amona anaia \
apal arbola ardi ardo argazki argi arkatz arma arrain arrano arrats arrosa artile artzain aste asto \
atari ate atzo aulki aurpegi auto azal azeri azoka azukre baba bakar bake balea baratze barre \
baso bat begi behi belar beltz bero berri besarka besta beste bide bidaia bihotz bikain bila \
bitxi bizi bizkar borda borroka bota botila buru buztan dantza denda deia diru distira dorre \
ederra egia egun egur eguzki ekain ekaitz eliza elkar elur emaitza emakume enara enbor epel erbi \
erdi erle erloju ero errege erreka errota esku esne etxe euri euskal eztia festa finko futbol \
gabon gaizto gari garun gatz gau gazta gazte gela gerra gida giltza gizon goiz gona gorri goxo \
gozo gudari gurasoa gurdi gurpil hagin haitz haize haizea handi hankak haragi harea haritz harri \
haur hego herri hiri hitz hodei hondar hori horma hostoa hotz igande igel ihes ikastola ikatz \
ilargi ile ilun indar ipar irrati irri itsaso itsasontzi itzal izar izeba izen izotz jai jaki \
jauregi joko jolas josta kaiku kaixo kale kanpai kapela katu kea kide koala koko kolore kopa \
kutxa labe lagun laino lan landa lapur larru laster latz leiho leku lerro lezo liburu lili \
lore lur lurrun mahai maite makila mando marrazo martxo mendi mila min mokadu muino mundu musika \
musu nagusi neba negu neska olio ontzi opari orain oreina orri osaba osto otso paper \
pago pala panpina papera pilota plaza polit posta prest sagar sagu saltoki sare sari soka soinu \
sugar talde teila toki txakur txori ugarte uhin urdin urre urte uso xaboi zaldi zapi zeru \
zubi zuhaitz zuri";

/// Convierte lo que escriba alguien («Mendi itsaso haize 42») en un código, o
/// `None` si no lo es.
pub fn parse_code(text: &str) -> Option<String> {
    let parts: Vec<String> = text.split(|c: char| c.is_whitespace() || "-_,.".contains(c)).filter(|p| !p.is_empty()).map(str::to_lowercase).collect();
    let [a, b, c, n] = parts.as_slice() else { return None };
    let known = [a, b, c].iter().all(|w| WORDS.split(' ').any(|k| k == w.as_str()));
    let number = n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit());
    (known && number).then(|| parts.join("-"))
}

pub fn new_code() -> String {
    let words: Vec<&str> = WORDS.split(' ').collect();
    // Azar del sistema: dos partidas no deben coincidir
    let r = SecretKey::generate().to_bytes();
    let pick = |k: usize| u32::from_le_bytes([r[k], r[k + 1], r[k + 2], r[k + 3]]) as usize;
    format!("{}-{}-{}-{:02}", words[pick(0) % words.len()], words[pick(4) % words.len()], words[pick(8) % words.len()], pick(12) % 100)
}

/// Clave del código. Calcularla cuesta a propósito tiempo y memoria (unas
/// décimas y 32 MB): a un amigo le da igual, pero probar códigos al azar hasta
/// dar con una partida ajena llevaría años.
pub(crate) fn key_of(code: &str) -> SecretKey {
    let cost = argon2::Params::new(32 * 1024, 4, 1, Some(32)).expect("parámetros válidos");
    let mut key = [0u8; 32];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, cost)
        .hash_password_into(code.as_bytes(), b"eginbeharraren deia 2026", &mut key)
        .expect("tamaños válidos");
    SecretKey::from_bytes(&key)
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    /// Lista. Para quien se une, la dirección local a la que conectar el juego
    Ready(SocketAddr),
    Failed,
}

pub struct Tunnel {
    pub code: String,
    state: Arc<Mutex<State>>,
    stop: Option<oneshot::Sender<()>>,
}

impl Tunnel {
    /// Abre a internet el servidor que escucha en `port` de este equipo.
    pub fn host(port: u16, code: String) -> Tunnel {
        Tunnel::start(code, move |code, state| async move {
            let ep = Endpoint::builder(presets::N0).secret_key(key_of(&code)).alpns(vec![ALPN.to_vec()]).bind().await.ok()?;
            let online = ep.clone();
            tokio::spawn(async move {
                // Sin internet, se avisa pronto; si vuelve, el código sirve igual
                if timeout(Duration::from_secs(20), online.online()).await.is_err() {
                    *state.lock().unwrap() = State::Failed;
                    online.online().await;
                }
                *state.lock().unwrap() = State::Ready((Ipv4Addr::LOCALHOST, port).into());
            });
            Some((ep.clone(), accept(ep, port)))
        })
    }

    /// Busca la partida de ese código.
    pub fn join(code: String) -> Tunnel {
        Tunnel::start(code, move |code, state| async move {
            let to = key_of(&code).public().into();
            // La misma identidad mientras el juego esté abierto: así vale el veto de quien aloja
            static ME: std::sync::OnceLock<SecretKey> = std::sync::OnceLock::new();
            let me = ME.get_or_init(SecretKey::generate).clone();
            let ep = Endpoint::builder(presets::N0).secret_key(me).bind().await.ok()?;
            Some((ep.clone(), call(ep, to, state)))
        })
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    fn start<F, Fut, Work>(code: String, setup: F) -> Tunnel
    where
        F: FnOnce(String, Arc<Mutex<State>>) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Option<(Endpoint, Work)>>,
        Work: std::future::Future<Output = ()>,
    {
        let state = Arc::new(Mutex::new(State::Waiting));
        let (stop, stopped) = oneshot::channel();
        let (c, s) = (code.clone(), state.clone());
        let run = move || {
            let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else {
                *s.lock().unwrap() = State::Failed;
                return;
            };
            rt.block_on(async {
                let Some((ep, work)) = setup(c, s.clone()).await else {
                    *s.lock().unwrap() = State::Failed;
                    return;
                };
                tokio::select! {
                    _ = work => {}
                    _ = stopped => {}
                }
                // Un momento para que salga la despedida del juego
                sleep(Duration::from_millis(150)).await;
                let _ = timeout(Duration::from_millis(700), ep.close()).await;
            });
            rt.shutdown_background();
        };
        if std::thread::Builder::new().name("internet".into()).spawn(run).is_err() {
            *state.lock().unwrap() = State::Failed;
        }
        Tunnel { code, state, stop: Some(stop) }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
    }
}

/// Conexiones a la vez: de sobra para una partida llena, y nadie puede agotar
/// el equipo de quien aloja abriendo miles.
const MAX_CONNS: usize = 40;

/// Dirección de este equipo (127.x.x.x) para un invitado, siempre la misma para la misma identidad.
fn local_of(id: &[u8; 32]) -> Ipv4Addr {
    Ipv4Addr::new(127, 1 + id[0] % 254, id[1], 1 + id[2] % 254)
}

async fn accept(ep: Endpoint, port: u16) {
    let room = Arc::new(tokio::sync::Semaphore::new(MAX_CONNS));
    while let Some(incoming) = ep.accept().await {
        let Ok(place) = room.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        tokio::spawn(async move {
            let _place = place;
            let Ok(Ok(conn)) = timeout(Duration::from_secs(10), async { incoming.await }).await else { return };
            // Cada amigo, desde su propia dirección: así el servidor los distingue y puede vetar a uno
            let Ok(sock) = UdpSocket::bind((local_of(conn.remote_id().as_bytes()), 0)).await else { return };
            bridge(&conn, &sock, Some((Ipv4Addr::LOCALHOST, port).into())).await;
        });
    }
}

async fn call(ep: Endpoint, to: EndpointAddr, state: Arc<Mutex<State>>) {
    // El código recién creado puede tardar unos segundos en conocerse
    for _ in 0..4 {
        if let Ok(Ok(conn)) = timeout(Duration::from_secs(8), ep.connect(to.clone(), ALPN)).await {
            let Ok(sock) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await else { break };
            let Ok(addr) = sock.local_addr() else { break };
            *state.lock().unwrap() = State::Ready(addr);
            bridge(&conn, &sock, None).await;
            return;
        }
        sleep(Duration::from_secs(1)).await;
    }
    *state.lock().unwrap() = State::Failed;
}

/// Lleva los paquetes entre `conn` y el juego hasta que se corte la conexión.
/// Sin `peer`, la dirección del juego es la del primero que hable.
async fn bridge(conn: &Connection, sock: &UdpSocket, mut peer: Option<SocketAddr>) {
    let mut buf = [0u8; 2048];
    let mut seq = 0u8;
    let mut half = Joiner::default();
    loop {
        tokio::select! {
            r = conn.read_datagram() => {
                let Ok(d) = r else { return };
                if let (Some(p), Some(data)) = (half.push(&d), peer) {
                    let _ = sock.send_to(&p, data).await;
                }
            }
            r = sock.recv_from(&mut buf) => match r {
                Ok((n, from)) => {
                    let peer = *peer.get_or_insert(from);
                    // Nadie más de este equipo se cuela en la conexión
                    if from.port() != peer.port() {
                        continue;
                    }
                    seq = seq.wrapping_add(1);
                    for p in split(&buf[..n], seq, conn.max_datagram_size().unwrap_or(1100)) {
                        let _ = conn.send_datagram(p.into());
                    }
                }
                // Windows avisa así de que el otro extremo aún no escucha
                Err(_) => sleep(Duration::from_millis(20)).await,
            }
        }
    }
}

/// Un paquete entero (0) o en dos mitades (1 y 2, con su número) si no cabe.
fn split(data: &[u8], seq: u8, max: usize) -> Vec<Vec<u8>> {
    if data.len() < max {
        return vec![[&[0], data].concat()];
    }
    let (a, b) = data.split_at(data.len() / 2);
    vec![[&[1, seq], a].concat(), [&[2, seq], b].concat()]
}

/// Junta las mitades; si se pierde una, se descarta la otra.
#[derive(Default)]
struct Joiner(Option<(u8, u8, Vec<u8>)>);

impl Joiner {
    fn push(&mut self, d: &[u8]) -> Option<Vec<u8>> {
        match d {
            [0, data @ ..] => Some(data.to_vec()),
            [part @ (1 | 2), seq, data @ ..] => match self.0.take() {
                Some((p, s, first)) if s == *seq && p != *part => Some(if p == 1 { [&first, data].concat() } else { [data, &first].concat() }),
                _ => {
                    self.0 = Some((*part, *seq, data.to_vec()));
                    None
                }
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigos() {
        let words: Vec<&str> = WORDS.split(' ').collect();
        let unique: std::collections::HashSet<_> = words.iter().collect();
        assert_eq!(unique.len(), words.len(), "palabras repetidas");
        assert!(words.len() >= 256 && words.iter().all(|w| w.len() >= 2 && w.bytes().all(|b| b.is_ascii_lowercase())));
        for _ in 0..50 {
            let c = new_code();
            assert_eq!(parse_code(&c).as_deref(), Some(c.as_str()));
        }
        assert_eq!(parse_code("  Mendi ITSASO haize 42\n").as_deref(), Some("mendi-itsaso-haize-42"));
        for bad in ["", "mendi-itsaso-42", "mendi-itsaso-xyz-42", "mendi-itsaso-haize-4", "192.168.1.20", "85.12.3.4:28960", "mi.servidor.com"] {
            assert_eq!(parse_code(bad), None, "{bad}");
        }
        assert_ne!(key_of("mendi-itsaso-haize-42").public(), key_of("mendi-itsaso-haize-43").public());
    }

    #[test]
    fn mitades() {
        let data: Vec<u8> = (0..1400).map(|k| k as u8).collect();
        let mut j = Joiner::default();
        assert_eq!(j.push(&split(&data[..900], 1, 1100)[0]).as_deref(), Some(&data[..900]));
        for flip in [false, true] {
            let mut p = split(&data, 7, 1100);
            assert!(p.len() == 2 && p.iter().all(|x| x.len() <= 1100));
            if flip {
                p.reverse();
            }
            assert_eq!(j.push(&p[0]), None);
            assert_eq!(j.push(&p[1]), Some(data.clone()));
        }
        // Se pierde una mitad: la del paquete siguiente no se mezcla con ella
        assert_eq!(j.push(&split(&data, 8, 1100)[0]), None);
        assert_eq!(j.push(&split(&data, 9, 1100)[1]), None);
        assert_eq!(j.push(&split(&data, 9, 1100)[0]), Some(data));
    }

    /// Una partida de verdad por el túnel, sin salir de este equipo.
    #[test]
    fn se_juega_a_traves_del_tunel() {
        use crate::client::*;
        use crate::server::*;
        let server = Server::bind(ServerConfig { port: 0, bots: 12, ..Default::default() }).unwrap();
        let (port, live) = (server.local_port(), server.live.clone());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s2 = stop.clone();
        let game = std::thread::spawn(move || server.run(s2));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let state = Arc::new(Mutex::new(State::Waiting));
        rt.block_on(async {
            let local = |k: SecretKey| Endpoint::builder(presets::Minimal).secret_key(k).alpns(vec![ALPN.to_vec()]).bind();
            let host = local(key_of("mendi-itsaso-haize-42")).await.unwrap();
            let at = host.bound_sockets().iter().find(|a| a.is_ipv4()).unwrap().port();
            let to = EndpointAddr::new(host.id()).with_ip_addr((Ipv4Addr::LOCALHOST, at).into());
            tokio::spawn(accept(host, port));
            tokio::spawn(call(local(SecretKey::generate()).await.unwrap(), to, state.clone()));
        });
        let t = std::time::Instant::now();
        let addr = loop {
            match state.lock().unwrap().clone() {
                State::Ready(a) => break a,
                s => assert!(s != State::Failed && t.elapsed().as_secs() < 20, "no conecta"),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let world = crate::world::World::village();
        let mut c = NetClient::connect(addr, "Lejano").unwrap();
        while t.elapsed().as_secs() < 30 && c.snap.as_ref().is_none_or(|s| s.players.len() < 12) {
            c.update(&FrameInput::default(), 1.0 / 60.0, &world);
            std::thread::sleep(Duration::from_millis(16));
        }
        assert_eq!(c.status, Status::Connected);
        assert!(c.snap.as_ref().is_some_and(|s| s.players.len() >= 12), "no llegan las instantáneas grandes");
        // Lo echan: sale, y no puede volver por la misma conexión
        assert!(live.humans.load(std::sync::atomic::Ordering::Relaxed) == 1);
        *live.choice.lock().unwrap() = Some(Choice::Kick(c.my_id));
        let until = |c: &mut NetClient| {
            let t = std::time::Instant::now();
            while t.elapsed().as_secs() < 5 && !matches!(c.status, Status::Failed(_)) {
                c.update(&FrameInput::default(), 1.0 / 60.0, &world);
                std::thread::sleep(Duration::from_millis(16));
            }
            c.status.clone()
        };
        let out = Status::Failed("Te han expulsado del servidor".into());
        assert_eq!(until(&mut c), out);
        c.status = Status::Connecting;
        c.map_ready(world.map_id);
        assert_eq!(until(&mut c), out, "ha vuelto a entrar");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        game.join().unwrap();
    }
}
