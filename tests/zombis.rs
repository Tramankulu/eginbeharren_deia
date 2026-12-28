//! Zombis: casas que se tapian y munición que hay que buscar.

use deia::client::*;
use deia::math::*;
use deia::net::*;
use deia::server::*;
use deia::sim::*;
use deia::world::*;
use std::net::SocketAddr;

fn alone(map: u32) -> (Server, NetClient, World) {
    with_bots(map, 0)
}

fn with_bots(map: u32, bots: usize) -> (Server, NetClient, World) {
    let cfg = ServerConfig { port: 0, modes: vec![Mode::Zombies], maps: vec![map], min_players: 1, wait_humans: true, bots, ..Default::default() };
    let mut s = Server::bind(cfg).unwrap();
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let mut c = NetClient::connect(addr, "Sola").unwrap();
    c.ready = true;
    let mut w = World::load_map(map);
    for _ in 0..20 * TICK_HZ {
        turn(&mut s, &mut c, &mut w, &FrameInput::default());
        if s.phase == Phase::Playing && c.pred.is_some() {
            break;
        }
    }
    (s, c, w)
}

/// Un paso de todo, con la jugadora a salvo.
fn turn(s: &mut Server, c: &mut NetClient, w: &mut World, i: &FrameInput) {
    c.update(i, DT, w);
    if let Some(snap) = &c.snap {
        w.planks.clone_from(&snap.planks);
    }
    s.update();
    for p in s.slots.iter_mut().flatten().filter(|p| !p.zombie && p.alive) {
        p.health = MAX_HEALTH;
    }
}

fn me(s: &mut Server) -> &mut PState {
    &mut s.slots.iter_mut().flatten().find(|p| !p.is_bot()).unwrap().ps
}

#[test]
fn en_cada_casa_se_puede_uno_encerrar() {
    for map in 0..MAPS.len() as u32 {
        let w = World::load_map(map);
        let mut houses: Vec<[f32; 4]> = w.gaps.iter().map(|g| g.house).collect();
        houses.dedup();
        for h in &houses {
            let open: Vec<&Gap> = w.gaps.iter().filter(|g| g.house == *h && !g.sealed).collect();
            assert!((1..=4).contains(&open.len()), "{}: {} huecos en {h:?}", MAPS[map as usize], open.len());
        }
        println!("{}: {} casas, {} huecos abiertos", MAPS[map as usize], houses.len(), w.gaps.iter().filter(|g| !g.sealed).count());
        assert!(houses.len() > 1 || map == TUNIS, "{} sin casas", MAPS[map as usize]);
        // Fuera de los zombis, nada está tapiado
        assert!(w.planks.is_empty());
    }
}

#[test]
fn se_tapia_no_se_pasa_y_se_rompe() {
    let (mut s, mut c, mut w) = alone(0);
    let k = w.gaps.iter().position(|g| g.door).unwrap();
    let g = w.gaps[k];
    me(&mut s).pos = g.foot(-1.2);
    c.view_yaw = g.out.yaw();
    for _ in 0..TICK_HZ {
        turn(&mut s, &mut c, &mut w, &FrameInput::default());
    }
    let hold = FrameInput { use_key: true, ..Default::default() };
    for _ in 0..(PLANK_TIME * 4.6 * TICK_HZ as f32) as u32 {
        turn(&mut s, &mut c, &mut w, &hold);
    }
    assert_eq!((s.world.planks[k], w.planks[k]), (PLANKS, PLANKS), "no se ha tapiado");
    // Se ve entre los tablones, pero no se pasa
    let out = |p: V3| (p - g.foot(0.0)).dot(g.out);
    assert!(s.world.sight(g.foot(-1.2) + V3::UP * 1.5, g.foot(1.2) + V3::UP * 1.5));
    for _ in 0..2 * TICK_HZ {
        turn(&mut s, &mut c, &mut w, &FrameInput { fwd: 1.0, ..Default::default() });
    }
    assert!(out(me(&mut s).pos) < 0.0, "se atraviesa lo tapiado");
    assert!(out(c.pred.as_ref().unwrap().pos) < 0.0, "la predicción lo atraviesa");
    // A culatazos se sale
    for k in 0..5 * TICK_HZ {
        turn(&mut s, &mut c, &mut w, &FrameInput { fwd: 1.0, melee: k % 60 == 0, ..Default::default() });
    }
    assert!(out(me(&mut s).pos) > 0.5, "no se puede salir");
}

/// Con la casa entera tapiada los zombis tardan, pero entran: por las puertas y por las ventanas.
#[test]
fn los_zombis_rompen_y_entran() {
    let (mut doors, mut windows, mut broken) = (0, 0, 0);
    for map in [0, MERE, PAMPLONA, LAKE] {
        let (mut s, mut c, mut w) = alone(map);
        let house = w.gaps.iter().find(|g| w.gaps.iter().any(|o| o.house == g.house && !o.door && !o.sealed)).unwrap().house;
        let mid = v3((house[0] + house[1]) * 0.5, 0.0, (house[2] + house[3]) * 0.5);
        let mine: Vec<usize> = (0..w.gaps.len()).filter(|&k| w.gaps[k].house == house).collect();
        s.world.planks.iter_mut().for_each(|n| *n = PLANKS);
        let mut was = vec![None; MAX_PLAYERS];
        let (mut entered, start) = (0, s.tick);
        for _ in 0..150 * TICK_HZ {
            me(&mut s).pos = mid;
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
            for (i, z) in s.slots.iter().enumerate().filter_map(|(i, z)| Some((i, z.as_ref()?))).filter(|(_, z)| z.zombie && z.alive) {
                let inside = s.world.house_of(z.ps.pos) == Some(house);
                if inside && was[i] == Some(false) {
                    entered += 1;
                    let g = mine.iter().map(|&k| &s.world.gaps[k]).min_by(|a, b| a.foot(0.0).dist_flat(z.ps.pos).total_cmp(&b.foot(0.0).dist_flat(z.ps.pos))).unwrap();
                    assert!(!g.sealed && g.foot(0.0).dist_flat(z.ps.pos) < 1.3, "mapa {map}: ha entrado por donde no hay hueco, en {:?}", z.ps.pos);
                    if g.door { doors += 1 } else { windows += 1 }
                }
                was[i] = Some(inside);
            }
            if entered >= 5 {
                break;
            }
        }
        broken += mine.iter().filter(|&&k| s.world.planks[k] < PLANKS).count();
        println!("mapa {map}: {entered} dentro a los {} s", (s.tick - start) / TICK_HZ);
        assert!(entered >= 5, "mapa {map}: los zombis no consiguen entrar ({entered})");
    }
    println!("{doors} por la puerta y {windows} por la ventana; {broken} huecos rotos");
    assert!(doors > 0 && windows > 0 && broken >= 4);
}

#[test]
fn la_municion_esta_escondida() {
    for map in 0..MAPS.len() as u32 {
        let (s, ..) = alone(map);
        let boxes: Vec<V3> = s.drops.iter().filter(|d| d.0.gun == AMMO_BOX).map(|d| d.0.pos).collect();
        let me = s.slots.iter().flatten().find(|p| !p.is_bot()).unwrap().ps.pos;
        println!("{}: {} cajas, {} en casas", MAPS[map as usize], boxes.len(), boxes.iter().filter(|b| s.world.house_of(**b).is_some()).count());
        assert!(boxes.len() >= 3, "{}: {} cajas", MAPS[map as usize], boxes.len());
        assert!(boxes.iter().all(|b| b.dist(me) > 10.0), "a la vista");
    }
}

/// Los bots tapian la casa donde está la gente, la defienden y no encierran fuera a nadie.
#[test]
fn los_bots_tapian_y_defienden() {
    for map in [0, MERE, PAMPLONA] {
        let (mut s, mut c, mut w) = with_bots(map, 5);
        let house = w.gaps.iter().find(|g| w.gaps.iter().any(|o| o.house == g.house && !o.door && !o.sealed)).unwrap().house;
        let mid = v3((house[0] + house[1]) * 0.5, 0.0, (house[2] + house[3]) * 0.5);
        let mine: Vec<usize> = (0..w.gaps.len()).filter(|&k| w.gaps[k].house == house && !w.gaps[k].sealed).collect();
        let door = *mine.iter().find(|&&k| w.gaps[k].door).unwrap();
        // Dentro toda la preparación: la cierran entera
        s.wave_break = 45.0;
        for _ in 0..44 * TICK_HZ {
            me(&mut s).pos = mid;
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
        }
        let bots = |s: &Server| s.slots.iter().flatten().filter(|p| p.is_bot() && !p.zombie).map(|p| p.ps.pos).collect::<Vec<_>>();
        let inside = bots(&s).iter().filter(|p| s.world.house_of(**p) == Some(house)).count();
        let planks: Vec<u8> = mine.iter().map(|&k| s.world.planks[k]).collect();
        println!("mapa {map}: {inside} de {} bots dentro, tablones {planks:?}", bots(&s).len());
        assert!(bots(&s).len() >= 3 && inside * 3 >= bots(&s).len() * 2, "mapa {map}: no van a la casa");
        assert!(planks.iter().map(|n| *n as usize).sum::<usize>() * 4 >= mine.len() * 4 * 3, "mapa {map}: no tapian: {planks:?}");
        // Durante la oleada, desde dentro, matan
        for _ in 0..60 * TICK_HZ {
            me(&mut s).pos = mid;
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
        }
        let kills: u32 = s.slots.iter().flatten().filter(|p| p.is_bot() && !p.zombie).map(|p| p.kills as u32).sum();
        println!("  {kills} zombis abatidos por los bots, oleada {}", s.wave);
        assert!(kills >= 3, "mapa {map}: los bots no defienden");
        // El último, atascado lejos: salen a por él, que si no la oleada no acaba
        let far = w.allied_spawns.iter().chain(&w.axis_spawns).copied().max_by(|a, b| a.dist(mid).total_cmp(&b.dist(mid))).unwrap();
        for _ in 0..90 * TICK_HZ {
            if s.slots.iter().flatten().any(|z| z.zombie && z.alive) {
                break;
            }
            me(&mut s).pos = mid;
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
        }
        s.zombies_to_spawn = 0;
        let last = s.slots.iter().position(|z| z.as_ref().is_some_and(|z| z.zombie && z.alive)).unwrap();
        for z in s.slots.iter_mut().enumerate().filter(|(k, z)| *k != last && z.as_ref().is_some_and(|z| z.zombie)).map(|z| z.1) {
            *z = None;
        }
        let wave = s.wave;
        let mut out = 0;
        for _ in 0..90 * TICK_HZ {
            me(&mut s).pos = mid;
            for z in s.slots.iter_mut().flatten().filter(|z| z.zombie && z.alive) {
                z.ps.pos = far;
            }
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
            out = out.max(bots(&s).iter().filter(|p| p.dist_flat(mid) > 20.0).count());
            if out > 0 || s.wave != wave {
                break;
            }
        }
        assert!(out > 0, "mapa {map}: nadie sale a por el último");
        // Con ella fuera, una puerta se queda libre
        for &k in &mine {
            s.world.planks[k] = 0;
        }
        for z in s.slots.iter_mut().filter(|z| z.as_ref().is_some_and(|z| z.zombie)) {
            *z = None;
        }
        s.zombies_to_spawn = 0;
        s.wave_break = 45.0;
        for _ in 0..30 * TICK_HZ {
            me(&mut s).pos = w.gaps[door].foot(6.0);
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
        }
        assert!(mine.iter().any(|&k| w.gaps[k].door && s.world.planks[k] < PLANKS), "mapa {map}: la dejan fuera");
    }
}

/// En Barañáin empujaban contra la torre del tobogán, que por debajo parecía hueca.
#[test]
fn nadie_se_atasca_en_la_torre_del_tobogan() {
    let tower = v3(-47.7, 0.0, -21.6);
    for (from, prey) in [((-45.4, -20.3), (-41.0, -34.0)), ((-47.7, -19.0), (-41.0, -34.0)), ((-49.0, -19.4), (-41.0, -34.0)), ((-48.4, -24.1), (-47.0, 5.0)), ((-47.0, -24.1), (-47.0, 5.0))] {
        let (mut s, mut c, mut w) = alone(LAKE);
        let mut placed = None;
        for t in 0..60 * TICK_HZ {
            me(&mut s).pos = v3(prey.0, 0.0, prey.1);
            s.wave_break = s.wave_break.min(0.5);
            turn(&mut s, &mut c, &mut w, &FrameInput::default());
            let Some(z) = s.slots.iter_mut().flatten().find(|z| z.zombie && z.alive) else { continue };
            if placed.is_none() {
                (placed, z.ps.pos) = (Some(t), v3(from.0, 0.0, from.1));
            }
            // Antes de los doce segundos, que es cuando se recoloca a los atascados
            if placed.is_some_and(|p| t == p + 8 * TICK_HZ) {
                assert!(z.ps.pos.dist_flat(tower) > 3.5, "sigue en {:?}", z.ps.pos);
                break;
            }
        }
        assert!(placed.is_some());
    }
}
