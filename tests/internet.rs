//! Prueba real de las partidas por internet: un equipo aloja y otros entran con
//! el código. La lanza `.github/workflows/internet.yml` en máquinas distintas.
//!
//!   DEIA_PAPEL=anfitrion DEIA_CODIGO=mendi-itsaso-haize-42 cargo test --release --test internet -- --ignored --nocapture
//!   DEIA_PAPEL=invitado  (igual, en otro equipo)

use deia::client::{FrameInput, NetClient, Status};
use deia::server::{wait_until, Server, ServerConfig};
use deia::tunel::{parse_code, State, Tunnel};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_micros(16_667);

fn wait(t: &Tunnel, secs: u64) -> State {
    let start = Instant::now();
    while t.state() == State::Waiting && start.elapsed().as_secs() < secs {
        std::thread::sleep(Duration::from_millis(100));
    }
    t.state()
}

#[test]
#[ignore = "necesita internet y dos equipos"]
fn por_internet() {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("falta {k}"));
    let code = parse_code(&env("DEIA_CODIGO")).expect("código no válido");
    if env("DEIA_PAPEL") == "anfitrion" { host(code) } else { guest(code) }
}

fn host(code: String) {
    let guests: usize = std::env::var("DEIA_INVITADOS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let mut s = Server::bind(ServerConfig { port: 0, bots: 16, max_players: 20, ..Default::default() }).unwrap();
    let t = Tunnel::host(s.local_port(), code);
    assert!(matches!(wait(&t, 60), State::Ready(_)), "sin conexión a internet");
    println!("esperando a {guests} con el código {}", t.code);
    let (start, mut now, mut came, mut left) = (Instant::now(), 0, 0, None);
    // Hasta que hayan venido todos (a la vez o no) y se hayan ido
    while start.elapsed().as_secs() < 1500 && left.is_none_or(|l: Instant| l.elapsed().as_secs() < 5) {
        let frame = Instant::now();
        s.update();
        let n = s.human_count();
        if n > now {
            came += n - now;
            println!("ya han venido {came}, a los {} s", start.elapsed().as_secs());
        }
        now = n;
        if came >= guests && n == 0 && left.is_none() {
            left = Some(Instant::now());
        }
        wait_until(frame + FRAME);
    }
    assert!(came >= guests, "solo han entrado {came} de {guests}");
}

fn guest(code: String) {
    let start = Instant::now();
    let (t, addr) = loop {
        let try_ = Instant::now();
        let t = Tunnel::join(code.clone());
        if let State::Ready(a) = wait(&t, 60) {
            println!("encontrada en {:.1} s", try_.elapsed().as_secs_f32());
            break (t, a);
        }
        assert!(start.elapsed().as_secs() < 1200, "no se encuentra la partida");
        std::thread::sleep(Duration::from_secs(5));
    };
    let world = deia::world::World::village();
    let mut c = NetClient::connect(addr, "Lejano").unwrap();
    let (begin, mut ticks, mut last) = (Instant::now(), 0, 0);
    // Un minuto entero, para que se quede con los demás a la vez
    while begin.elapsed().as_secs() < 60 {
        let frame = Instant::now();
        c.update(&FrameInput { fwd: 1.0, ..Default::default() }, 1.0 / 60.0, &world);
        if let Some(s) = &c.snap {
            if s.tick != last {
                last = s.tick;
                ticks += 1;
            }
        }
        wait_until(frame + FRAME);
    }
    assert_eq!(c.status, Status::Connected, "se ha cortado");
    let s = c.snap.as_ref().expect("sin datos de la partida");
    let me = s.players.iter().find(|p| p.id == c.my_id).expect("no estoy en la partida");
    println!("{} jugadores, {ticks} instantáneas en 60 s, {} ms", s.players.len(), me.ping);
    // Otro invitado puede acabar de irse, y su bot aún no ha vuelto
    assert!(s.players.len() >= 14 && ticks > 1200, "llega a trompicones");
    c.disconnect();
    drop(t);
    std::thread::sleep(Duration::from_secs(1));
}
