//! Los mapas: escaleras, canal y caminos, andados de verdad con la física del juego.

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
    for (w, floors) in [(World::village(), 6), (World::farm(), 4), (World::tunis(), 20), (World::sainte_mere(), 8), (World::station(), 14), (World::brecourt(), 6), (World::burgundy(), 8), (World::lake(), 8), (World::pamplona(), 8), (World::rostov(), 8), (World::alamein(), 1), (World::leningrad(), 10), (World::villers(), 8), (World::rhine(), 10)] {
        let up: Vec<V3> = w.waypoints.iter().copied().filter(|p| p.y > 2.5).collect();
        assert!(up.len() >= floors, "faltan puntos en los primeros pisos: {}", up.len());
        let start = w.allied_spawns[6];
        for goal in up {
            let end = walk(&w, start, goal, 90.0);
            assert!(end.dist(goal) < 1.0, "mapa {}: no llega a {goal:?}: se queda en {end:?}", w.map_id);
        }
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
    for w in (0..MAPS.len() as u32).map(World::load_map) {
        for s in w.allied_spawns.iter().chain(&w.axis_spawns) {
            assert!(w.body_free(*s, 0.4, 1.8), "salida tapada: {s:?}");
            for goal in w.bomb_sites.into_iter().chain(w.flag_bases) {
                let end = walk(&w, *s, goal, 120.0);
                assert!(end.dist(goal) < 1.0, "mapa {}: de {s:?} a {goal:?} se queda en {end:?}", w.map_id);
            }
        }
        for t in &w.turrets {
            assert!(w.body_free(t.stand, 0.4, 1.8), "ametralladora tapada: {:?}", t.stand);
        }
    }
}

/// Tumbado entre el trigo no se ve ni se es visto; de pie, sí. Las balas pasan.
#[test]
fn el_trigo_esconde_a_quien_se_tumba() {
    let w = World::farm();
    let (a, b) = (v3(-50.0, 0.0, -30.0), v3(-35.0, 0.0, -30.0));
    let (up, low) = (V3::UP * STAND_EYE, V3::UP * PRONE_EYE);
    assert!(w.sight(a + up, b + up));
    assert!(!w.sight(a + low, b + low) && !w.sight(a + up, b + low));
    assert!(w.los(a + low, b + low));
    assert!(w.sight(a + low, a + low + V3::X * 2.0));
}

/// Con dos modos y dos mapas, cada modo pasa por los dos mapas; y quien juega
/// se entera del cambio aunque su menú tuviera puesto el otro.
#[test]
fn la_partida_cambia_de_mapa() {
    let cfg = ServerConfig { port: 0, modes: vec![Mode::Tdm, Mode::Dm], maps: vec![0, FARM], bots: 4, ..Default::default() };
    let seen: std::collections::HashSet<_> = (0..4).map(|n| (cfg.modes[n % 2].short(), cfg.map_at(n))).collect();
    assert_eq!(seen.len(), 4);

    let mut s = Server::bind(ServerConfig { maps: vec![FARM], ..cfg.clone() }).unwrap();
    let old = World::village();
    let mut c = deia::client::NetClient::connect(format!("127.0.0.1:{}", s.local_port()).parse().unwrap(), "Uno").unwrap();
    c.ready = false;
    let map_after = |s: &mut Server, c: &mut deia::client::NetClient| {
        for _ in 0..60 {
            s.update();
            c.update(&Default::default(), 1.0 / 60.0, &old);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        c.snap.as_ref().expect("sin conexión").map
    };
    assert_eq!(map_after(&mut s, &mut c), FARM as u8);
    s.reconfigure(ServerConfig { maps: vec![0], ..cfg });
    assert_eq!(map_after(&mut s, &mut c), 0);
}

#[test]
fn veinte_bots_caben_en_el_presupuesto() {
    for map in 0..MAPS.len() as u32 {
        twenty(map);
    }
}

fn twenty(map: u32) {
    let cfg = ServerConfig { port: 0, modes: vec![Mode::Tdm], maps: vec![map], score_limit: Some(500), max_players: 20, bots: 20, bot_skill: 0.6, ..Default::default() };
    let mut s = Server::bind(cfg).expect("bind");
    let t = std::time::Instant::now();
    let secs = 60;
    for _ in 0..secs * TICK_HZ {
        s.update();
    }
    let load = t.elapsed().as_secs_f32() / secs as f32;
    let kills: u32 = s.slots.iter().flatten().map(|p| p.kills as u32).sum();
    println!("mapa {map}, 20 bots: {:.0} % de un núcleo, {kills} bajas en {secs} s", load * 100.0);
    // Con margen: en GitHub comparte la máquina con las demás pruebas
    assert!(load < 0.7, "el servidor va justo: {load}");
    assert!(kills > 5);
}

/// En los mapas abiertos hay pelea en todos los modos (el de zombis, en `bots.rs`: pide una persona).
#[test]
fn todos_los_modos_en_todos_los_mapas() {
    for map in 0..MAPS.len() as u32 {
        for mode in Mode::ALL.into_iter().filter(|&m| m != Mode::Zombies) {
            let mut s = Server::bind(ServerConfig { port: 0, modes: vec![mode], maps: vec![map], min_players: 1, max_players: 12, bots: 12, ..Default::default() }).unwrap();
            let mut kills = 0;
            // Un minuto como poco; y si la partida sale sosa, se le da hasta cinco
            for t in 0..300 * TICK_HZ {
                if t > 60 * TICK_HZ && kills >= 5 {
                    break;
                }
                s.update();
                kills = kills.max(s.slots.iter().flatten().map(|p| p.kills as u32).sum());
            }
            println!("{} {mode:?}: {kills} bajas, marcador {:?}", MAPS[map as usize], s.team_scores);
            assert!(kills >= 5, "{} {mode:?}: solo {kills} bajas en cinco minutos", MAPS[map as usize]);
        }
    }
}

/// Las vías se cruzan por arriba, por abajo y por dentro de los vagones; y allí
/// los Aliados son soviéticos, elija lo que elija el anfitrión.
#[test]
fn se_cruzan_las_vias() {
    let w = World::station();
    for mid in [v3(-27.0, 4.6, 0.0), v3(27.0, 4.6, 0.0), v3(0.0, deia::tunez::DEN_Y, 0.0), v3(0.0, 1.0, 0.0), v3(-34.0, 1.0, 0.0)] {
        for (a, b) in [(v3(-8.0, 0.0, -24.0), mid), (mid, v3(8.0, 0.0, 24.0))] {
            let end = walk(&w, a, b, 90.0);
            assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
        }
    }
    let s = Server::bind(ServerConfig { port: 0, maps: vec![STATION], allied_nation: nation::US, ..Default::default() }).unwrap();
    assert_eq!(s.nation_of(ALLIES), nation::RU);
}

/// Se recorre toda la trinchera, se entra en los cuatro pozos y se sale a los dos
/// prados; y dentro, agachado, no se ve a nadie de fuera.
#[test]
fn la_trinchera_se_recorre_y_cubre() {
    let w = World::brecourt();
    let t = deia::brecourt::TRENCH;
    let (west, east) = (v3(-48.0, t, 3.5), v3(48.0, t, 3.5));
    let mut goals = vec![(west, east), (east, west), (west, v3(2.0, 0.0, -26.0)), (east, v3(-10.0, 0.0, 24.0))];
    goals.extend([-45.5f32, -13.5, 15.5, 45.5].map(|x| (west, v3(x, -0.7, 0.2))));
    for (a, b) in goals {
        let end = walk(&w, a, b, 90.0);
        assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
    }
    let (inside, field) = (v3(-28.0, t, -2.5), v3(-24.0, STAND_EYE, 14.0));
    assert!(w.los(inside + V3::UP * STAND_EYE, field) && !w.los(inside + V3::UP * CROUCH_EYE, field));
}

/// De la calle se baja al patio excavado y se sale por el otro túnel.
#[test]
fn se_cruza_por_los_tuneles() {
    // La bodega de Borgoña, además, da a la plaza por dos escaleras
    let w = World::burgundy();
    let cellar = v3(4.0, deia::tunez::DEN_Y, 0.0);
    for out in [v3(-8.5, 0.0, -26.5), v3(8.5, 0.0, 26.5), v3(13.5, 0.0, 8.5), v3(-13.5, 0.0, -8.5)] {
        for (a, b) in [(out, cellar), (cellar, out)] {
            let end = walk(&w, a, b, 60.0);
            assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
        }
    }
    let w = World::tunis();
    let (south, den, north) = (v3(-6.5, 0.0, -27.5), v3(0.0, deia::tunez::DEN_Y, 0.0), v3(6.5, 0.0, 27.5));
    for (a, b) in [(south, den), (den, north), (north, den), (den, south)] {
        let end = walk(&w, a, b, 60.0);
        assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
    }
}

/// El lago se cruza andando por cualquier orilla, se sube a la isla y se sale.
#[test]
fn se_vadea_el_lago() {
    let w = World::lake();
    // Cala del sur, isla y cala del norte
    let (wet, isle, north) = (v3(21.0, deia::lago::BED, -9.5), v3(30.7, 0.0, -5.5), v3(20.0, deia::lago::BED, 15.0));
    assert!(deia::lago::shore(isle.x, isle.z) < -0.5 && deia::lago::shore(wet.x, wet.z) > 1.5 && deia::lago::shore(north.x, north.z) > 1.5);
    for (a, b) in [(v3(14.6, 0.0, -21.7), wet), (wet, isle), (v3(8.2, 0.0, 21.5), north)] {
        for (a, b) in [(a, b), (b, a)] {
            let end = walk(&w, a, b, 60.0);
            assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
        }
    }
    // Nadie queda plantado en el agua: ni árboles, ni cajas, ni casas
    for p in &w.props {
        if let deia::world::Prop::Tree { pos, .. } | deia::world::Prop::Leafy { pos, .. } | deia::world::Prop::Conifer { pos, .. } = p {
            assert!(deia::lago::shore(pos.x, pos.z) < -0.2, "árbol en el agua: {pos:?}");
        }
    }
    assert_eq!(w.floor_at(wet), deia::lago::BED);
    assert!(PRONE_EYE + deia::lago::BED > deia::lago::WATER, "tumbado, los ojos quedan bajo el agua");
}

/// El encierro, de Santo Domingo a la plaza de toros, y los atajos: el zaguán del
/// Ayuntamiento, la nave de San Cernin, el quiosco y los porches.
#[test]
fn se_corre_el_encierro() {
    let w = World::pamplona();
    let p = |x: f32, y: f32, z: f32| v3(x, y, z);
    let run = [p(17.0, 0.0, 52.0), p(16.0, 0.0, 28.0), p(-12.0, 0.0, 17.5), p(-32.0, 0.0, 16.0), p(-32.0, 0.0, -20.0), p(-32.0, 0.0, -52.0)];
    let others = [(p(4.0, 0.0, 28.0), p(4.0, 0.0, 51.0)), (p(20.0, 0.0, 20.0), p(43.0, 0.0, 19.0)), (p(-6.0, 0.0, -25.0), pamplona_kiosk()), (p(10.0, 0.0, -10.0), p(20.0, 0.0, -5.6))];
    for (a, b) in run.windows(2).map(|q| (q[0], q[1])).chain(others) {
        for (a, b) in [(a, b), (b, a)] {
            let end = walk(&w, a, b, 60.0);
            assert!(end.dist(b) < 1.0, "de {a:?} a {b:?} se queda en {end:?}");
        }
    }
}

/// Los mapas nuevos se cruzan por donde se dice: hielo y carguero, trincheras, tranvía y refugio, río.
#[test]
fn se_cruza_por_los_sitios_de_cada_mapa() {
    use deia::{rin, rostov};
    let p = v3;
    let (ice, deck, den, trench) = (rostov::ICE, rostov::DECK, deia::tunez::DEN_Y, deia::brecourt::TRENCH);
    let cases = [
        (World::rostov(), vec![p(0.0, 0.0, -19.0), p(-6.0, deck, 3.0), p(-13.4, deck, 0.0), p(-12.2, deck + 2.85, 1.0), p(9.5, deck, -1.0), p(-23.0, ice, 6.2), p(-55.0, ice, 0.0), p(55.0, ice, 0.0), p(35.5, 0.0, 0.0), p(5.0, 1.0, -rostov::TRACK), p(0.0, 0.0, 19.0)]),
        (World::alamein(), vec![p(0.0, 0.0, -57.5), p(-10.5, trench, -30.0), p(-48.0, trench, -22.5), p(44.0, trench, -16.5), p(5.5, 0.0, -10.4), p(18.5, 1.0, 0.0), p(34.0, 2.1, 32.0 - 64.0), p(-39.0, 0.0, -28.6), p(-1.0, 0.0, 7.0), p(44.0, trench, 22.5), p(0.0, 0.0, 57.5)]),
        (World::leningrad(), vec![p(0.0, 0.0, -40.0), p(-31.0, den, -30.0), p(-30.0, 0.0, -26.0), p(-17.0, 0.7, -3.0), p(39.0, 0.7, -3.0), p(31.0, den, 30.0), p(0.0, 0.0, 40.0)]),
        (World::villers(), vec![p(0.0, 0.0, -57.5), p(-27.0, 0.0, 0.0), p(0.0, 0.0, 28.0), p(57.0, 0.0, 30.0), p(-57.0, 0.0, -30.0), p(0.0, 0.0, 57.5)]),
        (World::rhine(), vec![p(20.0, 0.0, -57.5), p(58.0, rin::BED, -48.0), p(57.6, rin::BED + 1.5, 0.0), p(53.0, 0.32, 0.0), p(rin::RAMPART, 0.0, 0.0), p(-60.0, 0.0, 30.0), p(60.0, rin::BED, 33.6), p(20.0, 0.0, 57.5)]),
    ];
    for (w, stops) in cases {
        for q in stops.windows(2) {
            for (a, b) in [(q[0], q[1]), (q[1], q[0])] {
                assert!(w.body_free(a + V3::UP * 0.02, 0.35, 1.8), "mapa {}: tapado {a:?}", w.map_id);
                let end = walk(&w, a, b, 90.0);
                assert!(end.dist(b) < 1.0, "mapa {}: de {a:?} a {b:?} se queda en {end:?}", w.map_id);
            }
        }
    }
    for map in [ROSTOV, LENINGRAD] {
        let s = Server::bind(ServerConfig { port: 0, maps: vec![map], allied_nation: nation::US, ..Default::default() }).unwrap();
        assert_eq!(s.nation_of(ALLIES), nation::RU);
    }
}

fn pamplona_kiosk() -> V3 {
    deia::pamplona::KIOSK + V3::UP * 1.08
}

/// Quien usa una ametralladora fija gira con ella sin meterse en los sacos ni en las paredes.
#[test]
fn el_tirador_gira_con_la_ametralladora() {
    for map in 0..MAPS.len() as u32 {
        let w = World::load_map(map);
        for t in &w.turrets {
            for k in -9..=9 {
                let p = w.gunner_spot(t, t.yaw + k as f32 / 9.0 * MOUNT_ARC);
                assert!(w.body_free(p, 0.3, STAND_H), "{}: dentro de algo en {p:?}", MAPS[map as usize]);
                assert!(p.dist_flat(t.pos) < 0.9, "{}: a {} m del arma", MAPS[map as usize], p.dist_flat(t.pos));
            }
        }
    }
}

/// Los ramilletes de las copas son un punto que el sombreador agranda: si la loseta no contara
/// con su tamaño, el árbol desaparecería al salir su centro de la pantalla.
#[test]
fn la_loseta_abarca_los_ramilletes() {
    let mut g = deia::geo::Geo::new();
    g.set(deia::geo::m::CARD).sprig(v3(4.0, 5.0, 4.0), 1.2, V3::UP, [0.0, 0.0, 0.2, 0.4], [1.0; 4]);
    let (b, _) = &deia::geo::split_tiles(&g, 16.0)[0];
    assert!(b.min.x <= 2.8 && b.max.x >= 5.2 && b.min.y <= 3.8 && b.max.y >= 6.2);
}
