//! Cuánto ocupa la partida en la red.

use deia::client::*;
use deia::math::Rng;
use deia::net::*;
use std::time::{Duration, Instant};
use deia::server::*;
use deia::sim::*;

/// Una partida de 16 con un jugador de verdad que se mueve y mira a su alrededor.
#[test]
fn la_partida_cabe_en_una_conexion_floja() {
    let mut s = Server::bind(ServerConfig { port: 0, modes: vec![Mode::Tdm], maps: vec![0], min_players: 1, max_players: 16, bots: 15, ..Default::default() }).unwrap();
    let world = deia::world::World::load_map(0);
    let mut c = NetClient::connect(([127, 0, 0, 1], s.local_port()).into(), "Medidor").unwrap();
    c.ready = true;
    let secs = 40;
    let mut from = (0, 0);
    for t in 0..secs * TICK_HZ {
        s.update();
        let k = t as f32 / 60.0;
        let inp = FrameInput { fwd: if (k * 0.4).sin() > -0.3 { 1.0 } else { 0.0 }, look_yaw: 0.02 * (k * 0.9).sin(), look_pitch: 0.004 * k.cos(), ..Default::default() };
        c.update(&inp, 1.0 / TICK_HZ as f32, &world);
        if t == 10 * TICK_HZ {
            from = (c.bytes_in, c.bytes_out);
        }
    }
    assert_eq!(c.status, Status::Connected);
    let rate = |n: usize| n as f32 / (secs - 10) as f32 / 1000.0;
    let (down, up) = (rate(c.bytes_in - from.0), rate(c.bytes_out - from.1));
    assert!(down < 7.0 && up < 3.5, "bajada {down}, subida {up} kB/s");
    println!("bajada {down:.1} kB/s, subida {up:.1} kB/s");
}

/// Intermediario que pierde uno de cada cuatro paquetes y retrasa el resto unos 80 ms.
/// A velocidad real: los reintentos al entrar van por reloj, y el sistema también tarda en entregar.
#[test]
fn se_juega_con_mala_conexion() {
    let mut s = Server::bind(ServerConfig { port: 0, modes: vec![Mode::Tdm], maps: vec![0], min_players: 1, max_players: 16, bots: 11, ..Default::default() }).unwrap();
    let world = deia::world::World::load_map(0);
    let udp = || {
        let u = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        u.set_nonblocking(true).unwrap();
        u
    };
    // Uno mira al cliente y el otro al servidor
    let (near, far) = (udp(), udp());
    let host: std::net::SocketAddr = ([127, 0, 0, 1], s.local_port()).into();
    let mut c = NetClient::connect(near.local_addr().unwrap(), "Lejos").unwrap();
    c.ready = true;
    let (mut client, mut wire, mut rng) = (None, std::collections::VecDeque::new(), Rng::new(11));
    let (mut news, mut last, mut worst, mut wait) = (0, 0, 0, 0);
    let mut buf = [0u8; 2048];
    let begin = Instant::now();
    for t in 0..20 * TICK_HZ {
        std::thread::sleep((begin + Duration::from_secs(t as u64) / TICK_HZ).saturating_duration_since(Instant::now()));
        while let Ok((n, from)) = near.recv_from(&mut buf) {
            client = Some(from);
            wire.push_back((t + 5, true, buf[..n].to_vec()));
        }
        while let Ok((n, _)) = far.recv_from(&mut buf) {
            wire.push_back((t + 5, false, buf[..n].to_vec()));
        }
        while wire.front().is_some_and(|w| w.0 <= t) {
            let (_, up, data) = wire.pop_front().unwrap();
            if rng.chance(0.25) {
                continue;
            }
            let _ = if up { far.send_to(&data, host) } else { near.send_to(&data, client.unwrap()) };
        }
        s.update();
        c.update(&FrameInput { fwd: 1.0, look_yaw: 0.01, ..Default::default() }, 1.0 / TICK_HZ as f32, &world);
        let tick = c.snap.as_ref().map_or(0, |s| s.tick);
        wait = if tick > last { 0 } else { wait + 1 };
        if last > 0 {
            news += (tick > last) as u32;
            worst = worst.max(wait);
        }
        last = tick;
    }
    assert_eq!(c.status, Status::Connected);
    // Llegan tres de cada cuatro y todas las que llegan se entienden
    assert!(news > 15 * 30 * 60 / 100, "solo {news} instantáneas");
    assert!(worst < 30, "{worst} ticks sin noticias");
}
