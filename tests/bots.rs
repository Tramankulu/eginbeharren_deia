//! Partidas enteras jugadas por bots (sin esperas reales) y reglas nuevas:
//! clases, Cuartel General y Zombis.

use deia::client::*;
use deia::net::*;
use deia::server::*;
use deia::sim::*;
use deia::world::World;
use std::net::SocketAddr;

fn server(modes: Vec<Mode>, bots: usize, limit: Option<u16>) -> Server {
    let cfg = ServerConfig { port: 0, modes, score_limit: limit, max_players: 20, bots, bot_skill: 0.6, ..Default::default() };
    Server::bind(cfg).expect("bind")
}

fn total_kills(s: &Server) -> u32 {
    s.slots.iter().flatten().map(|p| p.kills as u32).sum()
}

/// Avanza hasta `secs` segundos simulados o hasta que acabe la partida.
fn play(s: &mut Server, secs: f32) -> bool {
    for _ in 0..(secs * TICK_HZ as f32) as u32 {
        s.update();
        if s.phase == Phase::Intermission {
            return true;
        }
    }
    false
}

#[test]
fn clases_validas_para_cada_nacion() {
    for nat in [nation::US, nation::UK, nation::RU, nation::DE] {
        for (c, class) in CLASSES.iter().enumerate() {
            let opts = Loadout::options(c as u8, nat);
            assert!(!opts.is_empty(), "{} sin armas para {}", class.name, nation_name(nat));
            let mut lo = Loadout { class: c as u8, perk: perk::GRENADIER, guns: [255; 3] };
            lo.guns[slot_of(gun(opts[0]).kind)] = opts[0];
            let (guns, nades) = lo.resolve(nat);
            assert!(guns.contains(&opts[0]) && (0..3).all(|k| slot_of(gun(guns[k]).kind) == k && gun(guns[k]).nation == nat));
            assert!(nades >= 2);
        }
    }
    // Un arma de otra nación no se puede elegir
    let (guns, _) = Loadout { class: 1, perk: 0, guns: [3, 255, 255] }.resolve(nation::RU);
    assert_eq!(gun(guns[0]).name, "PPSh-41");
    assert_eq!(level_of(0), 1);
    assert_eq!(level_of(xp_for_level(5)), 5);
    assert_eq!(level_of(u32::MAX), 20);
}

#[test]
fn bots_juegan_por_equipos() {
    let mut s = server(vec![Mode::Tdm], 10, Some(30));
    let ended = play(&mut s, 15.0 * 60.0);
    let kills = total_kills(&s);
    println!("por equipos: {:?} en {} s, {} bajas", s.team_scores, s.tick / TICK_HZ, kills);
    assert_eq!(s.player_count(), 10);
    assert!(kills >= 20, "los bots apenas combaten: {kills} bajas");
    assert!(ended, "la partida no terminó");
    // Equipos equilibrados
    let allies = s.slots.iter().flatten().filter(|p| p.team == ALLIES).count();
    assert_eq!(allies, 5);
}

#[test]
fn bots_juegan_buscar_y_destruir() {
    let mut s = server(vec![Mode::Sd], 8, Some(3));
    play(&mut s, 8.0 * 60.0);
    println!("buscar y destruir: ronda {} marcador {:?}", s.round, s.team_scores);
    assert!(s.round >= 3, "las rondas no avanzan");
}

#[test]
fn bots_juegan_cuartel_general() {
    let mut s = server(vec![Mode::Hq], 10, None);
    play(&mut s, 9.0 * 60.0);
    println!("cuartel general: {:?}", s.team_scores);
    assert!(s.team_scores[0] + s.team_scores[1] > 5, "nadie toma el cuartel");
}

#[test]
fn bots_juegan_captura_la_bandera() {
    let mut s = server(vec![Mode::Ctf], 10, Some(3));
    play(&mut s, 12.0 * 60.0);
    println!("bandera: {:?}, bajas {}", s.team_scores, total_kills(&s));
    assert!(total_kills(&s) > 10);
}

#[test]
fn zombis_por_oleadas() {
    waves(0);
    waves(deia::world::FARM);
    waves(deia::world::TUNIS);
    waves(deia::world::MERE);
    waves(deia::world::STATION);
    waves(deia::world::BRECOURT);
    waves(deia::world::BURGUNDY);
    waves(deia::world::LAKE);
    waves(deia::world::PAMPLONA);
}

fn waves(map: u32) {
    let mut s = server(vec![Mode::Zombies], 4, None);
    s.reconfigure(ServerConfig { maps: vec![map], ..s.cfg.clone() });
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::load_map(map);
    let mut c = NetClient::connect(addr, "Superviviente").unwrap();
    let mut max_wave = 0;
    let mut zombies_seen = 0;
    for _ in 0..(10 * 60 * TICK_HZ) {
        c.update(&FrameInput::default(), DT, &world);
        s.update();
        max_wave = max_wave.max(s.wave);
        zombies_seen = zombies_seen.max(s.slots.iter().flatten().filter(|p| p.zombie).count());
        // A solas la partida no acaba: han caído todos y la oleada se repite
        if s.wave < max_wave {
            break;
        }
    }
    println!("zombis en el mapa {map}: oleada {max_wave}, máximo {zombies_seen} a la vez, fase {:?}", s.phase);
    assert!(max_wave >= 2, "los bots no superan ni la primera oleada");
    assert!(zombies_seen >= 4);
    // Los zombis no reciben instantáneas ni cuentan como humanos
    assert_eq!(s.human_count(), 1);
}

#[test]
fn ametralladora_montada_y_culatazo() {
    use deia::math::*;
    let w = World::village();
    assert_eq!(w.turrets.len(), 4);
    let t = w.turrets[0];
    let mut p = PState::equip(t.stand, t.yaw, ALLIES, nation::US, &Loadout::default());
    let mut rng = Rng::new(1);
    let mut cmd = Cmd { yaw: t.yaw, buttons: btn::MOUNT, ..Default::default() };
    let out = step(&w, &mut p, &cmd, &mut rng);
    assert_eq!(out.mount, Some(true));
    assert!(p.is_mounted());
    assert_eq!(gun(p.gun_id()).name, "M1919 Browning");
    // No se puede girar más allá del arco del nido
    cmd.buttons = 0;
    cmd.yaw = t.yaw + 2.5;
    for _ in 0..30 {
        step(&w, &mut p, &cmd, &mut rng);
    }
    assert!(wrap_angle(p.yaw - t.yaw).abs() <= MOUNT_ARC + 1e-3);
    // Fuego continuo hasta recalentar
    cmd.buttons = btn::FIRE;
    let mut shots = 0;
    for _ in 0..60 * 8 {
        if step(&w, &mut p, &cmd, &mut rng).shot.is_some() {
            shots += 1;
        }
        if p.overheated {
            break;
        }
    }
    assert!(p.overheated, "no se recalienta");
    assert!(shots > 20);
    // Soltar
    cmd.buttons = btn::MOUNT;
    let out = step(&w, &mut p, &cmd, &mut rng);
    assert_eq!(out.mount, Some(false));
    assert!(!p.is_mounted());
    // Culatazo y humo
    for _ in 0..40 {
        step(&w, &mut p, &Cmd { yaw: t.yaw, ..Default::default() }, &mut rng);
    }
    let out = step(&w, &mut p, &Cmd { yaw: t.yaw, buttons: btn::MELEE, ..Default::default() }, &mut rng);
    assert!(out.melee.is_some());
    for _ in 0..60 {
        step(&w, &mut p, &Cmd { yaw: t.yaw, ..Default::default() }, &mut rng);
    }
    let out = step(&w, &mut p, &Cmd { yaw: t.yaw, buttons: btn::SMOKE, ..Default::default() }, &mut rng);
    assert!(out.throw.is_some() && out.smoke);
    assert_eq!(p.smokes, 0);
    // Pistola a elegir en Alemania
    assert_eq!(Loadout::pistols(nation::DE).len(), 2);
    let (g, _) = Loadout { guns: [255, 255, Loadout::pistols(nation::DE)[1]], ..Default::default() }.resolve(nation::DE);
    assert_eq!(gun(g[2]).name, "Walther P38");
}

#[test]
fn las_copas_de_los_arboles_tapan_la_vista() {
    use deia::math::*;
    let w = World::village();
    assert!(!w.foliage.is_empty());
    let (c, r) = w.foliage[0];
    // A través de la copa no se ve; por debajo, sí (salvo que haya algo más)
    let a = c + v3(-r * 2.0, 0.0, 0.0);
    let b = c + v3(r * 2.0, 0.0, 0.0);
    assert!(!w.sight(a, b));
    assert!(w.los(a, b) || !w.sight(a, b));
}

#[test]
fn los_bots_no_disparan_desde_lejos_con_subfusil() {
    let mut s = server(vec![Mode::Tdm], 10, Some(200));
    let mut far = 0;
    let mut shots = 0;
    for _ in 0..(4 * 60 * TICK_HZ) {
        s.update();
        // Distancia al enemigo más cercano de cada bot que acaba de disparar
        for (i, p) in s.slots.iter().enumerate().filter_map(|(i, p)| p.as_ref().map(|p| (i, p))) {
            if p.alive && p.ps.cooldown > p.ps.gun().interval - deia::sim::DT * 1.5 && p.ps.cooldown > 0.0 {
                let d = s
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(j, o)| o.as_ref().filter(|o| j != i && o.alive && o.team != p.team).map(|o| o.ps.pos.dist(p.ps.pos)))
                    .fold(999.0f32, f32::min);
                shots += 1;
                if gun(p.ps.gun_id()).kind == GunKind::Smg && d > 45.0 || d > 105.0 {
                    far += 1;
                }
            }
        }
    }
    println!("disparos {shots}, de subfusil a más de 60 m: {far}, bajas {}", total_kills(&s));
    assert!(shots > 50);
    assert!(far * 20 < shots, "demasiados disparos de subfusil a distancia");
}

#[test]
fn los_caidos_dejan_su_arma() {
    let mut s = server(vec![Mode::Tdm], 10, Some(200));
    let mut most = 0;
    let mut prone = 0;
    let mut picked = false;
    let mut prev: Vec<u16> = Vec::new();
    for _ in 0..(3 * 60 * TICK_HZ) {
        s.update();
        most = most.max(s.drops.len());
        prone += s.slots.iter().flatten().filter(|p| p.alive && p.ps.prone).count();
        let ids: Vec<u16> = s.drops.iter().map(|d| d.0.id).collect();
        // Alguna desaparece antes de caducar: alguien ha cogido su munición
        if prev.iter().any(|id| !ids.contains(id)) && s.drops.iter().all(|d| d.3 > 1.0) {
            picked = true;
        }
        prev = ids;
    }
    println!("armas en el suelo: hasta {most}, recogida alguna: {picked}");
    assert!(most >= 3);
    println!("segundos tumbados entre todos: {}", prone as u32 / TICK_HZ);
    assert!(prone > 0, "ningún bot se tumba nunca");
}

#[test]
fn no_aparece_hasta_elegir_armas() {
    let mut s = server(vec![Mode::Tdm], 4, None);
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let mut c = NetClient::connect(addr, "Nuevo").unwrap();
    c.ready = false;
    for _ in 0..(15 * TICK_HZ) {
        c.update(&FrameInput::default(), DT, &world);
        s.update();
    }
    assert!(c.pred.is_none(), "ha aparecido sin elegir armas");
    assert_eq!(s.phase, Phase::Warmup, "la partida ha empezado sin el anfitrión");
    assert!(s.slots.iter().flatten().all(|p| !p.alive), "los bots juegan solos mientras elige");
    c.loadout = Loadout { class: 1, perk: 0, guns: [1, 0, 19] };
    c.ready = true;
    for _ in 0..(3 * TICK_HZ) {
        c.update(&FrameInput::default(), DT, &world);
        s.update();
    }
    let p = c.pred.as_ref().expect("no aparece tras elegir");
    // Corta, larga y pistola, y sale con la corta en la mano
    assert_eq!(p.guns.map(|g| slot_of(gun(g).kind)), [0, 1, 2]);
    assert_eq!(gun(p.guns[0]).kind, GunKind::Smg);
    // Rotar pasa por las tres y vuelve a la primera
    for want in [1, 2, 0] {
        c.update(&FrameInput { next_slot: 1, ..Default::default() }, DT, &world);
        for _ in 0..TICK_HZ / 2 {
            s.update();
            c.update(&FrameInput::default(), DT, &world);
        }
        assert_eq!(s.slots[c.my_id as usize].as_ref().unwrap().ps.slot, want);
    }
    // Sin munición en la que se lleva: se saca otra sola
    assert_eq!(c.slot, 0);
    let me = c.my_id as usize;
    s.slots[me].as_mut().unwrap().ps.ammo[0] = Ammo { mag: 0, reserve: 0 };
    for _ in 0..TICK_HZ {
        s.update();
        c.update(&FrameInput::default(), DT, &world);
    }
    assert_eq!(c.slot, 1, "no cambia de arma al quedarse sin balas");
}

#[test]
fn los_amigos_empiezan_sin_quien_la_crea() {
    for mode in [Mode::Dm, Mode::Tdm, Mode::Sd, Mode::Ctf, Mode::Hq, Mode::Zombies] {
        let mut s = server(vec![mode], 6, None);
        s.cfg.min_players = 1;
        s.cfg.wait_humans = true;
        let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
        let world = World::village();
        let run = |s: &mut Server, cs: &mut [NetClient], secs: u32| {
            for _ in 0..secs * TICK_HZ {
                cs.iter_mut().for_each(|c| c.update(&FrameInput::default(), DT, &world));
                s.update();
            }
        };
        run(&mut s, &mut [], 10);
        assert_eq!(s.phase, Phase::Warmup, "{mode:?}: los bots han empezado solos");
        // Entra un amigo y todavía elige armas
        let mut cs = vec![NetClient::connect(addr, "Amigo").unwrap()];
        cs[0].ready = false;
        run(&mut s, &mut cs, 10);
        assert_eq!(s.phase, Phase::Warmup, "{mode:?} ha empezado sin nadie listo");
        cs[0].ready = true;
        run(&mut s, &mut cs, 7);
        assert_eq!(s.phase, Phase::Playing, "{mode:?} no empieza sin el anfitrión");
        assert!(cs[0].pred.is_some(), "{mode:?}: el amigo no aparece");
        // Quien la aloja llega después, con la partida en marcha
        cs.push(NetClient::connect(addr, "Anfitrión").unwrap());
        run(&mut s, &mut cs, 5);
        assert_eq!(s.phase, Phase::Playing, "{mode:?} se ha parado al llegar el anfitrión");
        assert!(s.human_count() == 2 && cs[1].snap.is_some(), "{mode:?}: el anfitrión no entra");
    }
}

/// Jugando a solas, que te maten no acaba la partida en ningún modo que reaparezca,
/// y en zombis se repite la oleada.
#[test]
fn morir_a_solas_no_acaba_la_partida() {
    let mut total = (0, 0);
    for mode in [Mode::Dm, Mode::Tdm, Mode::Ctf, Mode::Hq] {
        let mut s = server(vec![mode], 6, None);
        s.cfg.min_players = 1;
        let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
        let world = World::village();
        let mut c = NetClient::connect(addr, "Solo").unwrap();
        c.ready = true;
        let (mut deaths, mut back, mut was) = (0, 0, false);
        for _ in 0..90 * TICK_HZ {
            c.update(&FrameInput::default(), DT, &world);
            s.update();
            assert_ne!(s.phase, Phase::Intermission, "{mode:?}: la partida ha acabado al morir");
            let Some(me) = s.slots.iter_mut().flatten().find(|p| !p.is_bot()) else { continue };
            if me.alive && s.phase == Phase::Playing {
                // A tiro de cualquiera
                me.health = me.health.min(1.0);
            }
            deaths += (was && !me.alive) as u32;
            back += (deaths > 0 && !was && me.alive) as u32;
            was = me.alive;
        }
        total = (total.0 + deaths, total.1 + back);
    }
    assert!(total.0 > 0 && total.1 > 0, "{} muertes y {} vueltas", total.0, total.1);
}

/// Todos los modos acaban y dan paso a otro mapa, también a solas y en zombis.
#[test]
fn todos_los_modos_acaban_y_cambian_de_mapa() {
    for mode in Mode::ALL {
        let mut s = server(vec![mode], if mode == Mode::Zombies { 0 } else { 6 }, Some(1));
        (s.cfg.min_players, s.cfg.maps) = (1, vec![0, deia::world::FARM]);
        let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
        let world = World::village();
        let mut c = NetClient::connect(addr, "Solo").unwrap();
        c.ready = true;
        let mut ended = false;
        for _ in 0..20 * 60 * TICK_HZ {
            c.update(&FrameInput::default(), DT, &world);
            s.update();
            ended |= s.phase == Phase::Intermission;
            if ended && s.phase != Phase::Intermission {
                break;
            }
        }
        assert!(ended, "{mode:?} no acaba nunca");
        assert_eq!(s.world.map_id, deia::world::FARM, "{mode:?} repite mapa");
    }
}

/// Quien aloja la partida decide qué se juega después.
#[test]
fn al_acabar_se_elige_lo_siguiente() {
    let mut s = server(vec![Mode::Zombies], 0, None);
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let mut c = NetClient::connect(addr, "Anfitrión").unwrap();
    (c.ready, c.army) = (true, nation::DE);
    let mut until = |s: &mut Server, what: &dyn Fn(&Server) -> bool| {
        for _ in 0..240 * TICK_HZ {
            c.update(&FrameInput::default(), DT, &world);
            s.update();
            if what(s) {
                return;
            }
        }
        panic!("no llega: {:?}, oleada {}", s.phase, s.wave);
    };
    let alive = |s: &Server| s.slots.iter().flatten().any(|p| !p.is_bot() && p.alive);
    until(&mut s, &|s| s.phase == Phase::Playing && alive(s));
    // Fuera de tiempo no hace nada
    s.choose(Choice::Play(Mode::Tdm, 1));
    assert_eq!((s.mode, s.world.map_id), (Mode::Zombies, 0));
    s.wave = 5;
    until(&mut s, &|s| s.phase == Phase::Intermission);
    s.choose(Choice::Wave);
    until(&mut s, &|s| s.phase == Phase::Playing && alive(s));
    assert_eq!(s.wave, 5, "no se repite la misma oleada");
    s.choose(Choice::End);
    assert_eq!(s.phase, Phase::Intermission);
    s.choose(Choice::Play(Mode::Dm, 999));
    assert_eq!(s.phase, Phase::Intermission, "un mapa que no existe");
    s.choose(Choice::Play(Mode::Dm, deia::world::TUNIS));
    assert_eq!((s.mode, s.world.map_id, s.phase), (Mode::Dm, deia::world::TUNIS, Phase::Warmup));
}

/// Con todos los mapas, cada modo pasa por todos.
#[test]
fn cada_modo_recorre_todos_los_mapas() {
    for modes in 1..=6usize {
        let cfg = ServerConfig { modes: Mode::ALL[..modes].to_vec(), maps: (0..9).collect(), ..Default::default() };
        for m in 0..modes {
            let seen: std::collections::HashSet<u32> = (0..modes * 9).filter(|n| n % modes == m).map(|n| cfg.map_at(n)).collect();
            assert_eq!(seen.len(), 9, "modo {m} de {modes}");
        }
    }
}

/// Un zombi nunca corre tanto como una persona que esprinta, y en la quinta oleada
/// casi todos siguen siendo más lentos que quien anda.
#[test]
fn de_los_zombis_se_puede_huir() {
    let w = World::village();
    let speed = |cmd: Cmd| {
        let mut p = PState::new(w.allied_spawns[0], 0.0, ALLIES);
        let mut rng = deia::math::Rng::new(1);
        let mut top = 0.0f32;
        for _ in 0..TICK_HZ {
            step(&w, &mut p, &cmd, &mut rng);
            top = top.max(p.vel.flat().len());
        }
        top
    };
    let run = |fwd: f32, sprint: bool| speed(Cmd { fwd: Cmd::axis(fwd), buttons: if sprint { btn::SPRINT } else { 0 }, ..Default::default() });
    let (walk, sprint) = (run(1.0, false), run(1.0, true));
    for wave in 1..40 {
        let paces: Vec<f32> = (0..20).map(|k| deia::bots::zombie_pace(wave, k as f32 / 20.0)).map(|(f, s)| run(f, s)).collect();
        assert!(paces.iter().all(|&v| v < sprint * 0.85), "oleada {wave}: {paces:?} contra {sprint}");
        if wave <= 7 {
            assert!(paces.iter().all(|&v| v < walk), "oleada {wave}: {paces:?} contra {walk}");
        }
    }
}

/// Se lucha con el ejército que se elige: su bando, su uniforme y sus armas.
#[test]
fn se_elige_el_ejercito() {
    let addr = |s: &Server| -> SocketAddr { format!("127.0.0.1:{}", s.local_port()).parse().unwrap() };
    for (map, mode, army, team, want) in [
        (0, Mode::Tdm, nation::UK, 1, nation::UK),
        (0, Mode::Tdm, nation::DE, 2, nation::DE),
        (0, Mode::Dm, nation::RU, 1, nation::RU),
        (0, Mode::Dm, nation::DE, 2, nation::DE),
        (0, Mode::Zombies, nation::RU, 1, nation::RU),
        (0, Mode::Zombies, nation::DE, 1, nation::DE),
        // En Stalingrado solo hay soviéticos y alemanes; y un número raro no rompe nada
        (deia::world::STATION, Mode::Tdm, nation::US, 1, nation::RU),
        (0, Mode::Tdm, 77, 1, nation::US),
    ] {
        let mut s = server(vec![mode], 4, None);
        s.reconfigure(ServerConfig { maps: vec![map], min_players: 1, wait_humans: true, ..s.cfg.clone() });
        let world = World::load_map(map);
        let mut c = NetClient::connect(addr(&s), "Quinto").unwrap();
        (c.army, c.team_req, c.ready) = (army, team, true);
        for _ in 0..10 * TICK_HZ {
            c.update(&FrameInput::default(), DT, &world);
            s.update();
        }
        let me = s.slots.iter().flatten().find(|p| !p.is_bot()).unwrap();
        assert_eq!(me.ps.nation, want, "mapa {map}, {mode:?}, ejército {army}");
        assert_eq!(gun(me.ps.guns[0]).nation, want);
        if mode.teams() {
            assert_eq!(me.team, team - 1);
        }
    }
}
