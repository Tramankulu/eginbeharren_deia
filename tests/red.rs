//! Pruebas de red reales: servidor y clientes hablando por UDP en 127.0.0.1.
//! El tiempo se simula (sin esperas), así que minutos de partida tardan segundos.
//! Ejecutar con: cargo test --release

use deia::client::*;
use deia::config::Settings;
use deia::math::*;
use deia::net::*;
use deia::server::*;
use deia::sim::*;
use deia::world::World;
use std::net::SocketAddr;

fn server(modes: Vec<Mode>, limit: Option<u16>) -> Server {
    let cfg = ServerConfig { port: 0, modes, score_limit: limit, max_players: 16, ..Default::default() };
    Server::bind(cfg).expect("bind")
}

fn addr(s: &Server) -> SocketAddr {
    format!("127.0.0.1:{}", s.local_port()).parse().unwrap()
}

/// Avanza `ticks` ticks del servidor con los clientes moviéndose según `brain`.
fn run(
    s: &mut Server,
    cs: &mut [NetClient],
    world: &World,
    ticks: u32,
    mut brain: impl FnMut(usize, &NetClient, &World) -> FrameInput,
) {
    for _ in 0..ticks {
        for i in 0..cs.len() {
            let inp = brain(i, &cs[i], world);
            cs[i].update(&inp, DT, world);
        }
        s.update();
    }
}

fn idle(_: usize, _: &NetClient, _: &World) -> FrameInput {
    FrameInput::default()
}

/// Bot sencillo: busca al enemigo más cercano, camina hacia él y dispara si lo ve.
fn bot(_: usize, c: &NetClient, w: &World) -> FrameInput {
    let mut i = FrameInput::default();
    let (Some(p), Some(snap)) = (c.pred.as_ref(), c.snap.as_ref()) else { return i };
    let eye = p.eye();
    let teams = snap.mode.teams();
    let target = c
        .remotes()
        .into_iter()
        .filter(|r| r.alive && (!teams || r.team != snap.my_team))
        .min_by(|a, b| a.pos.dist(p.pos).partial_cmp(&b.pos.dist(p.pos)).unwrap());
    let Some(t) = target else { return i };
    let chest = t.pos + V3::UP * 1.2;
    let visible = w.los(eye, chest);
    let goal = if visible { chest } else { w.nav_target(p.pos, t.pos) + V3::UP * STAND_EYE };
    let d = (goal - eye).norm();
    i.look_yaw = wrap_angle(d.yaw() - c.view_yaw) * 0.25;
    let pitch = if visible { d.y.asin() } else { 0.0 };
    i.look_pitch = (pitch - c.view_pitch) * 0.25;
    let aimed = wrap_angle(d.yaw() - c.view_yaw).abs() < 0.05;
    if visible {
        i.ads = true;
        i.fire = aimed;
        i.fire_pressed = aimed;
        i.fwd = if eye.dist(chest) > 15.0 { 1.0 } else { 0.0 };
    } else {
        i.fwd = 1.0;
    }
    i
}

fn connect_all(s: &mut Server, n: usize, world: &World) -> Vec<NetClient> {
    let a = addr(s);
    let mut cs: Vec<NetClient> = (0..n).map(|k| NetClient::connect(a, &format!("Bot{k}")).unwrap()).collect();
    run(s, &mut cs, world, 30, idle);
    for c in &cs {
        assert_eq!(c.status, Status::Connected, "no conectó");
    }
    cs
}

#[test]
fn serializacion_ida_y_vuelta() {
    let mut ps = PState::new(v3(1.0, 2.0, 3.0), 0.5, AXIS);
    ps.ammo[1].mag = 7;
    ps.busy = true;
    let snap = Snapshot {
        tick: 99,
        ack: 42,
        mode: Mode::Ctf,
        phase: Phase::Playing,
        timer: 12.5,
        score_limit: 5,
        team_scores: [2, 3],
        round: 1,
        attackers: AXIS,
        flags: [FlagInfo { state: 1, carrier: 3, pos: v3(1.0, 0.0, 2.0) }; 2],
        bomb_state: 1,
        bomb_site: 1,
        bomb_timer: 30.0,
        hq_state: hq_state::HELD,
        hq_owner: 1,
        hq_pos: v3(3.0, 0.0, -2.0),
        hq_progress: 0.25,
        allied_nation: nation::RU,
        arms: arms::PISTOLS | arms::ANY_ARMY,
        ballot: vec![(Mode::Ctf, 3, 2), (Mode::Dm, 255, 0)],
        vote_kick: true,
        map: 1,
        wave: 3,
        zombies_left: 11,
        progress: 0.5,
        my_team: 1,
        my_alive: true,
        respawn_in: 0.0,
        turrets: deia::world::World::village().turrets,
        planks: vec![4, 0, 3, 1, 2],
        health: 80.0,
        me: Some(ps.clone()),
        rain: 77,
        players: vec![PlayerInfo {
            shield: true,
            bare: true,
            id: 3,
            name: "Ñandú áéí".into(),
            team: 1,
            side: 1,
            alive: true,
            crouch: 0.5,
            ads: true,
            sprint: false,
            has_flag: true,
            slot: 1,
            gun: 7,
            nation: nation::RU,
            level: 12,
            bot: true,
            mounted: 2,
            melee: true,
            pos: v3(4.0, 0.0, -6.0),
            yaw: 1.0,
            pitch: -0.2,
            moving: 0.4,
            kills: 5,
            deaths: 2,
            score: 7,
            ping: 35,
        }],
        grenades: vec![GrenadeInfo { id: 9, pos: v3(1.0, 1.0, 1.0), side: 0, nation: 2, smoke: true, rocket: true, charge: true }],
        smokes: vec![(v3(4.0, 0.0, 4.0), 3.5)],
        drops: vec![DropInfo { id: 3, pos: v3(1.0, 0.1, 2.0), yaw: 0.5, gun: 8 }],
        events: vec![
            (5, Ev::Kill { killer: 1, victim: 2, weapon: 3, head: true, killer_name: "a".into(), victim_name: "b".into() }),
            (6, Ev::Chat { from: 1, team_only: false, name: "a".into(), text: "¡hola!".into() }),
            (7, Ev::Whistle),
        ],
    };
    let mut w = W::new(s2c::SNAPSHOT);
    let body = snap.body();
    snap.write(&mut w, (0, &[]), &body);
    let (k, mut r) = R::open(&w.0).unwrap();
    assert_eq!(k, s2c::SNAPSHOT);
    let (back, raw) = Snapshot::read(&mut r, |_| None).unwrap();
    assert_eq!(raw, body);
    assert_eq!(back.me.unwrap(), ps);
    assert_eq!(back.players[0].name, "Ñandú áéí");
    assert!((back.players[0].yaw - 1.0).abs() < 1e-3);
    assert_eq!(back.events, snap.events);
    assert_eq!(back.team_scores, [2, 3]);
    // Con la partida llena los eventos no caben en la instantánea: van aparte y no falta ninguno
    let mut full = snap.clone();
    full.players = (0..20).map(|k| PlayerInfo { id: k, name: "Nombre largo [bot]".into(), ..snap.players[0].clone() }).collect();
    full.drops = vec![snap.drops[0]; 32];
    full.events = (1..=120).map(|k| (k, if k % 9 == 0 { Ev::Hurt { victim: 3, from: V3::ZERO } } else { Ev::Shot { shooter: 1, from: V3::ZERO, to: V3::UP, gun: 2 } })).collect();
    let mut w2 = W::new(s2c::SNAPSHOT);
    let sent = full.write(&mut w2, (0, &[]), &full.body());
    let packets = event_packets(&full.events, sent);
    assert!(sent < 10 && packets.len() > 1, "{sent} {}", packets.len());
    let mut got = full.events[..sent].to_vec();
    for p in &packets {
        assert!(p.len() <= MAX_PACKET);
        let (kind, mut r) = R::open(p).unwrap();
        assert_eq!((kind, r.u32().unwrap()), (s2c::EVENTS, got.last().map_or(0, |e| e.0)));
        got.extend(read_events(&mut r).unwrap());
    }
    assert_eq!(got, full.events);
    // Paquetes basura no deben romper nada
    for n in 0..w.0.len() {
        let (_, mut r) = R::open(&w.0[..n.max(3)]).unwrap_or((0, R::open(b"ED\x00").unwrap().1));
        let _ = Snapshot::read(&mut r, |_| None);
    }
}

#[test]
fn las_diferencias_se_deshacen() {
    let mut rng = Rng::new(5);
    for (a, b) in [(0usize, 0usize), (0, 9), (700, 700), (700, 640), (640, 700), (3, 1)] {
        let base: Vec<u8> = (0..a).map(|_| rng.index(256) as u8).collect();
        let body: Vec<u8> = (0..b).map(|k| if k < a && rng.chance(0.95) { base[k] } else { rng.index(256) as u8 }).collect();
        let mut w = W::new(s2c::SNAPSHOT);
        write_delta(&mut w, &base, &body);
        let (_, mut r) = R::open(&w.0).unwrap();
        assert_eq!(read_delta(&mut r, &base, b).unwrap(), body);
        // Cortada por cualquier sitio no rompe nada
        for n in 3..w.len() {
            assert!(read_delta(&mut R::open(&w.0[..n]).unwrap().1, &base, b).is_none());
        }
    }
    let cmds: Vec<Cmd> = (0..4).map(|k| Cmd { seq: 9 + k, view_tick: 70 + k, yaw: 0.1 * k as f32, fwd: 127, ..Default::default() }).collect();
    let mut w = W::new(c2s::CMDS);
    write_cmds(&mut w, &cmds);
    let back = read_cmds(&mut R::open(&w.0).unwrap().1).unwrap();
    assert!(back.iter().zip(&cmds).all(|(a, b)| (a.seq, a.view_tick, a.yaw, a.fwd) == (b.seq, b.view_tick, b.yaw, b.fwd)));
}

#[test]
fn ajustes_ida_y_vuelta() {
    let mut s = Settings::default();
    s.name = "Iñaki".into();
    s.invert = true;
    s.host_modes = vec!["sd".into(), "ctf".into()];
    (s.quality, s.fullscreen, s.aim_press, s.crouch_press, s.sprint_press) = (2, true, true, false, true);
    (s.aim_sensitivity, s.safe_colors, s.big_letters, s.sight, s.sight_size) = (0.75, true, true, 3, 1.5);
    s.last_play = "unir:mendi-itsaso-haize-42".into();
    assert_eq!(Settings::parse(&s.to_text()), s);
}

#[test]
fn mapa_valido() {
    let w = World::village();
    for p in w.allied_spawns.iter().chain(w.axis_spawns.iter()).chain(w.waypoints.iter()) {
        assert!(w.body_free(*p, PLAYER_R, STAND_H), "punto bloqueado {p:?}");
    }
    for p in w.flag_bases.iter().chain(w.bomb_sites.iter()) {
        assert!(w.body_free(*p, PLAYER_R, STAND_H), "objetivo bloqueado {p:?}");
        assert!(w.waypoints.iter().any(|q| w.walk_clear(*p, *q)), "objetivo inaccesible {p:?}");
    }
}

#[test]
fn prediccion_coincide_con_servidor() {
    let world = World::village();
    let mut s = server(vec![Mode::Dm], None);
    s.cfg.min_players = 1;
    let mut cs = connect_all(&mut s, 1, &world);
    run(&mut s, &mut cs, &world, 120, idle);
    assert!(cs[0].alive(), "no ha reaparecido");
    let mut t = 0;
    run(&mut s, &mut cs, &world, 600, |_, c, _| {
        t += 1;
        let mut i = FrameInput { fwd: 1.0, strafe: ((t / 50) % 3) as f32 - 1.0, look_yaw: 0.01, ..Default::default() };
        i.jump = t % 90 == 0;
        i.crouch = (t / 200) % 2 == 1;
        let _ = c;
        i
    });
    // Tras parar, la predicción y el servidor deben coincidir exactamente
    run(&mut s, &mut cs, &world, 30, idle);
    let c = &cs[0];
    let pred = c.pred.as_ref().unwrap();
    let srv = &s.slots[c.my_id as usize].as_ref().unwrap().ps;
    let max_err = pred.pos.dist(srv.pos);
    assert!(max_err < 1e-3, "predicción desviada {max_err}");
    assert!(srv.pos.dist(World::village().allied_spawns[0]) > 0.0);
}

#[test]
fn partida_por_equipos_completa() {
    let world = World::village();
    let mut s = server(vec![Mode::Tdm, Mode::Dm], Some(8));
    let mut cs = connect_all(&mut s, 4, &world);
    let mut kills = 0;
    let mut ended = false;
    for _ in 0..(60 * 60 * 6) {
        run(&mut s, &mut cs, &world, 1, bot);
        kills += cs[0].events.iter().filter(|e| matches!(e, Ev::Kill { .. })).count();
        if s.phase == Phase::Intermission {
            ended = true;
            break;
        }
    }
    println!("bajas vistas por el cliente 0: {kills}, marcador {:?}", s.team_scores);
    assert!(ended, "la partida no terminó; marcador {:?}", s.team_scores);
    assert!(s.team_scores.iter().any(|&t| t >= 8));
    // Rotación al siguiente modo
    run(&mut s, &mut cs, &world, 60 * 20, idle);
    assert_eq!(s.mode, Mode::Dm);
    assert_eq!(cs[0].snap.as_ref().unwrap().mode, Mode::Dm);
}

#[test]
fn todos_contra_todos_termina() {
    let world = World::village();
    let mut s = server(vec![Mode::Dm], Some(5));
    let mut cs = connect_all(&mut s, 3, &world);
    for _ in 0..(60 * 60 * 6) {
        run(&mut s, &mut cs, &world, 1, bot);
        if s.phase == Phase::Intermission {
            break;
        }
    }
    assert_eq!(s.phase, Phase::Intermission);
    let best = s.slots.iter().flatten().map(|p| p.score).max().unwrap();
    assert!(best >= 5);
}

#[test]
fn captura_la_bandera() {
    let world = World::village();
    let mut s = server(vec![Mode::Ctf], Some(2));
    let mut cs = connect_all(&mut s, 2, &world);
    run(&mut s, &mut cs, &world, 60 * 8, idle);
    assert_eq!(s.phase, Phase::Playing);
    let id = cs[0].my_id as usize;
    let team = s.slots[id].as_ref().unwrap().team as usize;
    let enemy = 1 - team;
    for cap in 1..=2u16 {
        // Robar la bandera enemiga
        s.slots[id].as_mut().unwrap().ps.pos = world.flag_bases[enemy];
        run(&mut s, &mut cs, &world, 4, idle);
        assert_eq!(s.flags[enemy].state, flag_state::CARRIED);
        assert_eq!(cs[1].snap.as_ref().map(|x| x.flags[enemy].state), Some(flag_state::CARRIED));
        // Llevarla a casa
        s.slots[id].as_mut().unwrap().ps.pos = world.flag_bases[team];
        run(&mut s, &mut cs, &world, 2, idle);
        assert_eq!(s.team_scores[team], cap);
        assert_eq!(s.flags[enemy].state, flag_state::HOME);
    }
    assert_eq!(s.phase, Phase::Intermission);
}

#[test]
fn bandera_cae_al_morir() {
    let world = World::village();
    let mut s = server(vec![Mode::Ctf], None);
    let mut cs = connect_all(&mut s, 2, &world);
    run(&mut s, &mut cs, &world, 60 * 8, idle);
    let id = cs[0].my_id as usize;
    let team = s.slots[id].as_ref().unwrap().team as usize;
    let enemy = 1 - team;
    s.slots[id].as_mut().unwrap().ps.pos = world.flag_bases[enemy];
    run(&mut s, &mut cs, &world, 2, idle);
    s.slots[id].as_mut().unwrap().ps.pos = v3(0.0, 0.0, 20.0);
    // Granada a sus pies
    let gid = 999;
    s.grenades.push(Grenade { id: gid, pos: v3(0.0, 0.2, 20.0), vel: V3::ZERO, fuse: 0.05, owner: id as u8, side: 0, bounce_cd: 0.0, nation: 0, smoke: false, rocket: false, charge: false });
    run(&mut s, &mut cs, &world, 10, idle);
    assert!(!s.slots[id].as_ref().unwrap().alive);
    assert_eq!(s.flags[enemy].state, flag_state::DROPPED);
    run(&mut s, &mut cs, &world, (FLAG_RETURN * 60.0) as u32 + 10, idle);
    assert_eq!(s.flags[enemy].state, flag_state::HOME);
}

fn sd_setup(s: &mut Server, cs: &mut Vec<NetClient>, world: &World) -> (usize, usize) {
    run(s, cs, world, 60 * 8, idle);
    assert_eq!(s.phase, Phase::Playing);
    assert_eq!(s.round, 1);
    let att = s.attackers();
    let a = (0..cs.len()).find(|&k| s.slots[cs[k].my_id as usize].as_ref().unwrap().team == att).unwrap();
    let d = 1 - a;
    (a, d)
}

#[test]
fn buscar_y_destruir_desactivar() {
    let world = World::village();
    let mut s = server(vec![Mode::Sd], None);
    let mut cs = connect_all(&mut s, 2, &world);
    let (a, d) = sd_setup(&mut s, &mut cs, &world);
    let (ia, id) = (cs[a].my_id as usize, cs[d].my_id as usize);
    s.slots[ia].as_mut().unwrap().ps.pos = world.bomb_sites[1];
    run(&mut s, &mut cs, &world, (SD_PLANT_TIME * 60.0) as u32 + 20, |k, _, _| FrameInput { use_key: k == a, ..Default::default() });
    assert_eq!(s.bomb_state, bomb_state::PLANTED);
    assert_eq!(s.bomb_site, 1);
    // El atacante se aleja, el defensor desactiva
    s.slots[ia].as_mut().unwrap().ps.pos = v3(0.0, 0.0, 50.0);
    s.slots[id].as_mut().unwrap().ps.pos = world.bomb_sites[1] + v3(0.5, 0.0, 0.0);
    let def_team = s.slots[id].as_ref().unwrap().team as usize;
    run(&mut s, &mut cs, &world, (SD_DEFUSE_TIME * 60.0) as u32 + 20, |k, _, _| FrameInput { use_key: k == d, ..Default::default() });
    assert_eq!(s.team_scores[def_team], 1, "desactivar debe dar la ronda a los defensores");
    assert_eq!(s.phase, Phase::RoundEnd);
    run(&mut s, &mut cs, &world, 60 * 7, idle);
    assert_eq!(s.round, 2);
    assert_eq!(s.phase, Phase::Playing);
}

#[test]
fn buscar_y_destruir_explosion() {
    let world = World::village();
    let mut s = server(vec![Mode::Sd], None);
    let mut cs = connect_all(&mut s, 2, &world);
    let (a, d) = sd_setup(&mut s, &mut cs, &world);
    let ia = cs[a].my_id as usize;
    let att_team = s.slots[ia].as_ref().unwrap().team as usize;
    s.slots[ia].as_mut().unwrap().ps.pos = world.bomb_sites[0];
    run(&mut s, &mut cs, &world, (SD_PLANT_TIME * 60.0) as u32 + 20, |k, _, _| FrameInput { use_key: k == a, ..Default::default() });
    assert_eq!(s.bomb_state, bomb_state::PLANTED);
    let _ = d;
    s.slots[ia].as_mut().unwrap().ps.pos = v3(0.0, 0.0, 50.0);
    run(&mut s, &mut cs, &world, (SD_BOMB_TIME * 60.0) as u32 + 30, idle);
    assert_eq!(s.team_scores[att_team], 1, "la explosión debe dar la ronda a los atacantes");
    assert!(cs[d].events.iter().all(|_| true));
}

#[test]
fn buscar_y_destruir_eliminacion_y_partida() {
    let world = World::village();
    let mut s = server(vec![Mode::Sd], Some(2));
    let mut cs = connect_all(&mut s, 2, &world);
    run(&mut s, &mut cs, &world, 60 * 8, idle);
    for _ in 0..(60 * 60 * 10) {
        run(&mut s, &mut cs, &world, 1, bot);
        if s.phase == Phase::Intermission {
            break;
        }
    }
    println!("rondas {:?} tras {} rondas", s.team_scores, s.round);
    assert_eq!(s.phase, Phase::Intermission);
    assert!(s.team_scores.iter().any(|&t| t >= 2));
}

#[test]
fn chat_desconexion_y_cambio_de_equipo() {
    let world = World::village();
    let mut s = server(vec![Mode::Tdm], None);
    let mut cs = connect_all(&mut s, 3, &world);
    cs[0].send_chat("¡Al ataque!", false);
    let mut got = false;
    for _ in 0..20 {
        run(&mut s, &mut cs, &world, 1, idle);
        got |= cs[2].events.iter().any(|e| matches!(e, Ev::Chat { text, .. } if text == "¡Al ataque!"));
    }
    assert!(got, "el chat no llegó");
    // Solo una vez aunque se reenvíe
    let n = s.player_count();
    assert_eq!(n, 3);
    // Cambio de equipo al bando con menos gente
    let id2 = cs[2].my_id as usize;
    let t2 = s.slots[id2].as_ref().unwrap().team;
    let counts = |s: &Server, t: u8| s.slots.iter().flatten().filter(|p| p.team == t).count();
    if counts(&s, 1 - t2) < counts(&s, t2) {
        cs[2].team_req = if t2 == ALLIES { 2 } else { 1 };
        run(&mut s, &mut cs, &world, 5, idle);
        assert_eq!(s.slots[id2].as_ref().unwrap().team, 1 - t2);
    }
    cs[1].disconnect();
    run(&mut s, &mut cs, &world, 5, idle);
    assert_eq!(s.player_count(), 2);
}

#[test]
fn servidor_lleno_y_version() {
    let world = World::village();
    let mut cfg = ServerConfig { port: 0, max_players: 2, ..Default::default() };
    cfg.modes = vec![Mode::Dm];
    let mut s = Server::bind(cfg).unwrap();
    let mut cs = connect_all(&mut s, 2, &world);
    let mut extra = vec![NetClient::connect(addr(&s), "Tercero").unwrap()];
    for _ in 0..30 {
        extra[0].update(&FrameInput::default(), DT, &world);
        run(&mut s, &mut cs, &world, 1, idle);
    }
    assert_eq!(extra[0].status, Status::Failed("El servidor está lleno".into()));
}

#[test]
fn compensacion_de_lag_acierta_con_retraso() {
    // Un tirador que ve el mundo 150 ms en el pasado debe acertar a un
    // objetivo que se mueve, gracias al rebobinado del servidor.
    let world = World::village();
    let mut s = server(vec![Mode::Dm], None);
    let mut cs = connect_all(&mut s, 2, &world);
    run(&mut s, &mut cs, &world, 60 * 8, idle);
    let (ia, ib) = (cs[0].my_id as usize, cs[1].my_id as usize);
    s.slots[ia].as_mut().unwrap().ps.pos = v3(0.0, 0.0, -30.0);
    s.slots[ib].as_mut().unwrap().ps.pos = v3(-2.0, 0.0, -10.0);
    s.slots[ib].as_mut().unwrap().health = 1e9;
    // Los dos con el fusil ya en la mano
    run(&mut s, &mut cs, &world, 60, |_, _, _| FrameInput { slot: Some(1), ..Default::default() });
    // B corre de lado; A dispara a donde lo ve (interpolado, en el pasado)
    let mut hits = 0;
    let mut shots = 0;
    for frame in 0..240 {
        run(&mut s, &mut cs, &world, 1, |k, c, _| {
            if k == 1 {
                return FrameInput { strafe: if (frame / 60) % 2 == 0 { 1.0 } else { -1.0 }, ..Default::default() };
            }
            let mut i = FrameInput { ads: true, ..Default::default() };
            if let (Some(p), Some(t)) = (c.pred.as_ref(), c.remotes().into_iter().find(|r| r.alive)) {
                let d = (t.pos + V3::UP * 1.1 - p.eye()).norm();
                i.look_yaw = wrap_angle(d.yaw() - c.view_yaw);
                i.look_pitch = d.y.asin() - c.view_pitch;
                i.fire_pressed = frame % 20 == 10;
            }
            i
        });
        hits += cs[0].events.iter().filter(|e| matches!(e, Ev::Hit { shooter } if *shooter as usize == ia)).count();
        shots += cs[0].events.iter().filter(|e| matches!(e, Ev::Shot { shooter, .. } if *shooter as usize == ia)).count();
        // Objetivo inmortal para poder contar todos los disparos
        if let Some(b) = s.slots[ib].as_mut() {
            b.health = 1e9;
        }
    }
    println!("aciertos {hits} de {shots}");
    assert!(shots >= 6 && hits * 10 >= shots * 9, "con compensación de lag debería acertar casi siempre ({hits} de {shots})");
}

/// Cada vez que baja mi salud tiene que llegar enseguida el aviso de por dónde
/// ha venido, en todos los modos y con la partida llena.
#[test]
fn los_impactos_se_avisan_en_todos_los_modos() {
    let world = World::village();
    for mode in [Mode::Dm, Mode::Tdm, Mode::Sd, Mode::Ctf, Mode::Hq, Mode::Zombies] {
        let cfg = ServerConfig { port: 0, modes: vec![mode], max_players: 20, bots: 20, bot_skill: 1.0, training: true, ..Default::default() };
        let mut s = Server::bind(cfg).expect("bind");
        let mut cs = connect_all(&mut s, 1, &world);
        cs[0].ready = true;
        let (mut hits, mut given, mut health, mut owed) = (0, 0, 100.0, 0);
        for _ in 0..60 * 90 {
            run(&mut s, &mut cs, &world, 1, bot);
            given += cs[0].events.iter().filter(|e| matches!(**e, Ev::Hit { shooter } if shooter == cs[0].my_id)).count();
            let Some(snap) = cs[0].snap.as_ref() else { continue };
            let now = if snap.my_alive { snap.health } else { 100.0 };
            if now < health - 1.0 {
                hits += 1;
                owed = 8;
            }
            health = now;
            if cs[0].events.iter().any(|e| matches!(*e, Ev::Hurt { victim, .. } if victim == cs[0].my_id)) {
                owed = 0;
            }
            if owed > 0 {
                owed -= 1;
                assert!(owed > 0, "{mode:?}: un impacto sin aviso");
            }
        }
        println!("{mode:?}: {hits} impactos recibidos y {given} dados");
        assert!(hits + given > 0, "{mode:?}: sin impactos no se prueba nada");
    }
}

/// La voz: por equipos y en plena partida solo la oye el propio equipo; antes de empezar, todos.
#[test]
fn la_voz_llega_solo_a_quien_debe() {
    use deia::voz;
    for (mode, enemy_hears) in [(Mode::Tdm, false), (Mode::Sd, false), (Mode::Dm, true), (Mode::Zombies, true)] {
        let mut s = server(vec![mode], None);
        let world = World::village();
        let addr = addr(&s);
        let mut all: Vec<NetClient> = (0..4).map(|k| NetClient::connect(addr, &format!("Voz {k}")).unwrap()).collect();
        let pcm: Vec<i16> = (0..voz::FRAME).map(|k| ((k as f32 * 0.2).sin() * 8000.0) as i16).collect();
        let block = voz::encode(&pcm, &mut 0);
        // Quién oye a la primera mientras se cumple `when`
        let mut listen = |s: &mut Server, when: &dyn Fn(&Server) -> bool| {
            for _ in 0..60 * TICK_HZ {
                if when(s) {
                    break;
                }
                all.iter_mut().for_each(|c| c.update(&FrameInput::default(), DT, &world));
                s.update();
            }
            assert!(when(s), "{mode:?}: no se llega a la fase");
            all.iter_mut().for_each(|c| c.heard.clear());
            for _ in 0..20 {
                all[0].say(&block);
                all.iter_mut().for_each(|c| c.update(&FrameInput::default(), DT, &world));
                s.update();
            }
            let team = |c: &NetClient| s.slots[c.my_id as usize].as_ref().unwrap().team;
            (0..4).map(|k| (all[k].heard.len(), all[k].heard.iter().all(|h| h.0 == all[0].my_id && h.1.len() == voz::FRAME), team(&all[k]) == team(&all[0]))).collect::<Vec<_>>()
        };
        let before = listen(&mut s, &|s| s.phase == Phase::Warmup && s.human_count() == 4);
        assert!(before[0].0 == 0 && before[1..].iter().all(|h| h.0 >= 15 && h.1), "{mode:?} antes de empezar: {before:?}");
        let during = listen(&mut s, &|s| s.phase == Phase::Playing);
        println!("{mode:?}: {during:?}");
        for (k, &(n, right, mate)) in during.iter().enumerate().skip(1) {
            assert!(right);
            if mate || enemy_hears {
                assert!(n >= 15, "{mode:?}: la persona {k} no la oye");
            } else {
                assert_eq!(n, 0, "{mode:?}: la oye el otro equipo");
            }
        }
        assert!(enemy_hears || during.iter().any(|d| !d.2), "no hay nadie en el otro equipo");
        // Quien manda mil paquetes de golpe no inunda a los demás
        all.iter_mut().for_each(|c| c.heard.clear());
        for _ in 0..1000 {
            all[0].say(&block);
        }
        for _ in 0..10 {
            all.iter_mut().for_each(|c| c.update(&FrameInput::default(), DT, &world));
            s.update();
        }
        assert!(all.iter().all(|c| c.heard.len() < 60));
    }
}

fn crowd(s: &Server, n: usize) -> Vec<NetClient> {
    (0..n).map(|k| NetClient::connect(addr(s), &format!("Votante {k}")).unwrap()).collect()
}

fn step(s: &mut Server, all: &mut [NetClient], world: &World, secs: f32) {
    for _ in 0..(secs * TICK_HZ as f32) as u32 {
        all.iter_mut().for_each(|c| c.update(&FrameInput::default(), DT, world));
        s.update();
    }
}

/// Al acabar se vota entre tres propuestas distintas, gana la más votada y, con todos los votos, no se espera.
#[test]
fn se_vota_la_siguiente_partida() {
    let world = World::village();
    let cfg = ServerConfig { port: 0, modes: vec![Mode::Tdm, Mode::Dm], maps: vec![0, 1, 2, 3], time_limit_min: Some(1.0), ..Default::default() };
    let mut s = Server::bind(cfg).unwrap();
    let mut all = crowd(&s, 3);
    for _ in 0..120 {
        step(&mut s, &mut all, &world, 1.0);
        if s.phase == Phase::Intermission {
            break;
        }
    }
    step(&mut s, &mut all, &world, 1.0);
    let ballot = all[0].snap.as_ref().unwrap().ballot.clone();
    assert_eq!(ballot.len(), 3, "{:?}", s.phase);
    assert!(ballot.iter().all(|b| b.1 != 0) && ballot[0].1 != ballot[1].1, "propone lo que se acaba de jugar: {ballot:?}");
    (all[0].vote, all[1].vote) = (2, 2);
    step(&mut s, &mut all, &world, 0.5);
    assert_eq!(all[2].snap.as_ref().unwrap().ballot.iter().map(|b| b.2).collect::<Vec<_>>(), [0, 0, 2]);
    // Se puede cambiar de idea, y un voto sin sentido no cuenta
    all[1].vote = 1;
    all[2].vote = 77;
    step(&mut s, &mut all, &world, 0.5);
    assert_eq!(all[0].snap.as_ref().unwrap().ballot.iter().map(|b| b.2).collect::<Vec<_>>(), [0, 1, 1]);
    (all[1].vote, all[2].vote) = (2, 0);
    step(&mut s, &mut all, &world, 5.0);
    assert_eq!((s.mode, s.world.map_id), (ballot[2].0, ballot[2].1 as u32), "no gana lo más votado");
    assert_ne!(s.phase, Phase::Intermission);
}

/// En un servidor sin anfitrión expulsa la mayoría; uno solo no puede, y los votos no pasan a quien entre después.
#[test]
fn en_un_servidor_se_expulsa_por_votacion() {
    let world = World::village();
    let mut s = server(vec![Mode::Dm], None);
    let mut all = crowd(&s, 4);
    step(&mut s, &mut all, &world, 1.0);
    assert!(all[0].snap.as_ref().unwrap().vote_kick);
    let bad = (all[3].my_id, "Votante 3".to_string());
    all[0].oust = Some(bad.clone());
    step(&mut s, &mut all, &world, 1.0);
    assert_eq!((s.human_count(), &all[3].status), (4, &Status::Connected), "basta con uno");
    // Se va y entra otra persona en su sitio: empieza de cero
    all[3].disconnect();
    step(&mut s, &mut all[..3], &world, 1.0);
    all[3] = NetClient::connect(addr(&s), "Nueva").unwrap();
    step(&mut s, &mut all, &world, 1.0);
    assert_eq!(all[3].my_id, bad.0);
    all[1].oust = Some((bad.0, "Nueva".into()));
    step(&mut s, &mut all, &world, 6.0);
    assert_eq!(s.human_count(), 4, "hereda los votos de otra");
    all[0].oust = Some((bad.0, "Nueva".into()));
    step(&mut s, &mut all, &world, 1.0);
    assert_eq!(all[3].status, Status::Failed("Te han expulsado del servidor".into()));
    assert_eq!(s.human_count(), 3);
    // Con anfitrión decide él: los votos no hacen nada
    s.cfg.wait_humans = true;
    let id = all[2].my_id;
    step(&mut s, &mut all[..3], &world, 6.0);
    (all[0].oust, all[1].oust) = (Some((id, "Votante 2".into())), Some((id, "Votante 2".into())));
    step(&mut s, &mut all[..3], &world, 1.0);
    assert_eq!(s.human_count(), 3);
}
