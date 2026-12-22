//! Carentan: escaleras, canal y caminos, andados de verdad con la física del juego.

use deia::math::*;
use deia::net::*;
use deia::server::*;
use deia::sim::*;
use deia::world::*;

/// Camina de `a` a `b` por los puntos de paso. Devuelve dónde acaba.
fn walk(w: &World, a: V3, b: V3, secs: f32) -> V3 {
    let mut p = PState::equip(a, 0.0, ALLIES, nation::US, &Loadout::default());
    let mut rng = Rng::new(3);
    let mut next = b;
    for t in 0..(secs * TICK_HZ as f32) as u32 {
        if t % 15 == 0 || p.pos.dist_flat(next) < 0.6 {
            next = w.nav_target(p.pos, b);
        }
        let cmd = Cmd { yaw: (next - p.pos).yaw(), fwd: 127, ..Default::default() };
        step(w, &mut p, &cmd, &mut rng);
        if p.pos.dist(b) < 1.0 {
            break;
        }
    }
    p.pos
}

#[test]
fn se_sube_al_primer_piso_sin_saltar() {
    let w = World::village();
    let up: Vec<V3> = w.waypoints.iter().copied().filter(|p| p.y > 3.0).collect();
    assert!(up.len() >= 6, "faltan puntos en los primeros pisos: {}", up.len());
    let start = w.allied_spawns[6];
    for goal in up {
        let end = walk(&w, start, goal, 90.0);
        assert!(end.dist(goal) < 1.0, "no llega a {goal:?}: se queda en {end:?}");
    }
}

#[test]
fn se_sale_del_canal_andando() {
    let w = World::village();
    for x in [-55.0f32, -20.0, 8.0, 30.0, 58.0] {
        let from = v3(x, CANAL_Y, -18.0);
        assert_eq!(w.floor_at(from), CANAL_Y);
        for goal in [w.flag_bases[0], w.flag_bases[1]] {
            let end = walk(&w, from, goal, 120.0);
            assert!(end.dist(goal) < 1.0, "desde x={x} no sale: se queda en {end:?}");
        }
    }
}

#[test]
fn todas_las_salidas_llegan_a_los_objetivos() {
    let w = World::village();
    for s in w.allied_spawns.iter().chain(&w.axis_spawns) {
        for goal in w.bomb_sites {
            let end = walk(&w, *s, goal, 120.0);
            assert!(end.dist(goal) < 1.0, "de {s:?} a {goal:?} se queda en {end:?}");
        }
    }
}

#[test]
fn veinte_bots_caben_en_el_presupuesto() {
    let cfg = ServerConfig { port: 0, modes: vec![Mode::Tdm], score_limit: Some(500), max_players: 20, bots: 20, bot_skill: 0.6, ..Default::default() };
    let mut s = Server::bind(cfg).expect("bind");
    let t = std::time::Instant::now();
    let secs = 60;
    for _ in 0..secs * TICK_HZ {
        s.update();
    }
    let load = t.elapsed().as_secs_f32() / secs as f32;
    let kills: u32 = s.slots.iter().flatten().map(|p| p.kills as u32).sum();
    println!("20 bots: {:.0} % de un núcleo, {kills} bajas en {secs} s", load * 100.0);
    assert!(load < 0.5, "el servidor va justo: {load}");
    assert!(kills > 5);
}
