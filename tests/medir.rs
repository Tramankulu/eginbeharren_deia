use deia::client::*;
use deia::server::*;
use std::time::{Duration, Instant};
#[test]
fn medir() {
    for us in [1000u64, 4000, 16_667] {
        let t = Instant::now();
        let mut worst = Duration::ZERO;
        for _ in 0..60 { let a = Instant::now(); std::thread::sleep(Duration::from_micros(us)); worst = worst.max(a.elapsed()); }
        println!("MEDIDA dormir {us} us: media {:?}, peor {worst:?}", t.elapsed() / 60);
    }
    println!("MEDIDA nucleos {:?}", std::thread::available_parallelism());
    let mut s = Server::bind(ServerConfig { port: 0, bots: 16, max_players: 20, ..Default::default() }).unwrap();
    let mut c = NetClient::connect(format!("127.0.0.1:{}", s.local_port()).parse().unwrap(), "Uno").unwrap();
    let world = deia::world::World::village();
    c.ready = true;
    let (mut su, mut cu, mut n, mut snaps, mut last, mut worst) = (0.0, 0.0, 0, 0, 0, 0.0f64);
    let begin = Instant::now();
    while begin.elapsed().as_secs() < 20 {
        let a = Instant::now(); s.update(); let b = Instant::now();
        c.update(&FrameInput { fwd: 1.0, ..Default::default() }, 1.0 / 60.0, &world);
        su += (b - a).as_secs_f64(); worst = worst.max((b - a).as_secs_f64()); cu += b.elapsed().as_secs_f64(); n += 1;
        if let Some(x) = &c.snap { if x.tick != last { last = x.tick; snaps += 1; } }
        std::thread::sleep(Duration::from_micros(16_667).saturating_sub(a.elapsed()));
    }
    println!("MEDIDA vueltas {n} en 20 s, servidor {:.2} ms (peor {:.1}), cliente {:.2} ms, instantáneas {snaps}", su / n as f64 * 1e3, worst * 1e3, cu / n as f64 * 1e3);
}
