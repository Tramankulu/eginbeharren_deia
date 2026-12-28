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
        for c in 0..CLASSES.len() {
            let opts = Loadout::options(c as u8, nat);
            assert!(!opts.is_empty(), "clase {c} sin armas para {}", nation_name(nat));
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

/// Iban todos por el centro y ahí se mataban: en doce minutos nadie llegaba a la bandera, y si
/// llegaba no volvía. Aquí tienen que hacer las dos cosas.
#[test]
fn bots_capturan_la_bandera() {
    let (mut taken, mut scored, mut was) = (0, 0, [flag_state::HOME; 2]);
    for _ in 0..8 {
        let mut s = server(vec![Mode::Ctf], 10, Some(3));
        for _ in 0..5 * 60 * TICK_HZ {
            s.update();
            for (was, f) in was.iter_mut().zip(s.flags) {
                taken += (f.state == flag_state::CARRIED && *was != f.state) as u32;
                *was = f.state;
            }
            scored = scored.max(s.team_scores[0] + s.team_scores[1]);
            if scored > 0 && taken >= 4 {
                return;
            }
        }
    }
    panic!("los bots no juegan a la bandera: cogida {taken} veces, {scored} capturas");
}

/// La regla de armas de la partida la cumplen el equipo elegido, los bots y lo que se coge del suelo.
#[test]
fn cada_partida_decide_que_armas_valen() {
    let id = |n: &str| GUNS.iter().position(|g| g.name == n).unwrap() as u8;
    let kinds = |g: &[u8]| g.iter().map(|&g| gun(g).kind).collect::<Vec<_>>();
    let ask = |a: &str, b: &str| Loadout { guns: [id(a), id(b), 255], ..Default::default() };
    // Todas: dos largas a la vez, pero cada cual con las de su ejército
    let two = ask("M1 Garand", "BAR");
    assert_eq!(two.resolve_in(arms::ALL, nation::US).0[..2], [id("M1 Garand"), id("BAR")]);
    assert!(two.resolve_in(arms::ALL, nation::DE).0.iter().all(|&g| gun(g).nation == nation::DE));
    assert_eq!(two.resolve_in(arms::ALL | arms::ANY_ARMY, nation::DE).0[..2], [id("M1 Garand"), id("BAR")]);
    // Sin la regla, como siempre: una corta y una larga
    assert_eq!(two.resolve(nation::US).0.map(|g| slot_of(gun(g).kind)), [0, 1, 2]);
    for rule in 0..arms::COUNT {
        for nat in 0..4 {
            for rule in [rule, rule | arms::ANY_ARMY] {
                let (g, _) = Loadout::default().resolve_in(rule, nat);
                let opts = [choices(rule, nat, 0), choices(rule, nat, 1)];
                assert!(opts[0].contains(&g[0]) && opts[1].contains(&g[1]), "regla {rule}, nación {nat}: {g:?}");
                assert!(g[0] != g[1] || opts[1].len() == 1, "dos veces la misma arma");
                assert_eq!(gun(g[2]).kind, GunKind::Pistol, "sin pistola de reserva");
            }
        }
    }
    // Los bots también, y en la mano solo lo permitido
    for (rule, kind) in [(arms::PISTOLS, GunKind::Pistol), (arms::SHOTGUNS, GunKind::Shotgun), (arms::SNIPERS, GunKind::Sniper)] {
        let cfg = ServerConfig { port: 0, modes: vec![Mode::Tdm], bots: 8, arms: rule, ..Default::default() };
        let mut s = Server::bind(cfg).unwrap();
        play(&mut s, 60.0);
        for p in s.slots.iter().flatten() {
            assert_eq!(kinds(&p.ps.guns[..2]), [kind; 2], "{} no cumple la regla {rule}", p.name);
        }
        assert!(total_kills(&s) > 0, "con la regla {rule} no pelean");
    }
    // Del suelo: a la mano que se lleve, si la regla la admite
    assert_eq!(pickup_slot(arms::CLASSIC, id("Kar98k"), 0), Some(1));
    assert_eq!(pickup_slot(arms::ALL, id("Kar98k"), 0), Some(0));
    assert_eq!(pickup_slot(arms::PISTOLS, id("Kar98k"), 0), None);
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

/// Aparte, para que vayan a la vez que los de antes.
#[test]
fn zombis_por_oleadas_en_los_mapas_nuevos() {
    waves(deia::world::ROSTOV);
    waves(deia::world::ALAMEIN);
    waves(deia::world::LENINGRAD);
    waves(deia::world::VILLERS);
    waves(deia::world::RHINE);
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
    let pistols: Vec<u8> = Loadout::carryable(nation::DE).into_iter().filter(|&g| gun(g).kind == GunKind::Pistol).collect();
    assert_eq!(pistols.len(), 2);
    let (g, _) = Loadout { guns: [255, 255, pistols[1]], ..Default::default() }.resolve(nation::DE);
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
    assert!(s.drops.iter().any(|d| d.0.gun == deia::sim::AMMO_POUCH), "los caídos no dejan cartuchera");
    println!("armas en el suelo: hasta {most}, recogida alguna: {picked}");
    assert!(most >= 3);
    println!("segundos tumbados entre todos: {}", prone as u32 / TICK_HZ);
    assert!(prone > 0, "ningún bot se tumba nunca");
}

/// La cartuchera de un caído sirve para cualquiera, y con F su arma pasa a la mano.
#[test]
fn se_coge_la_municion_y_el_arma_del_caido() {
    use deia::sim::AMMO_POUCH;
    let mut s = server(vec![Mode::Tdm], 0, None);
    s.cfg.min_players = 1;
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let mut c = NetClient::connect(addr, "Vivo").unwrap();
    c.ready = true;
    let mut run = |s: &mut Server, secs: u32, use_key: bool| {
        for _ in 0..secs * TICK_HZ {
            c.update(&FrameInput { use_key, ..Default::default() }, DT, &world);
            s.update();
        }
    };
    run(&mut s, 12, false);
    let me = |s: &Server| s.slots.iter().flatten().find(|p| !p.is_bot()).map(|p| (p.alive, p.ps.pos, p.ps.guns, p.ps.ammo.iter().map(|a| a.reserve).collect::<Vec<_>>(), p.ps.slot, p.ps.grenades)).unwrap();
    let (alive, pos, guns, before, ..) = me(&s);
    assert!(alive);
    let drop = |s: &mut Server, id: u16, gun: u8, mag: u32| s.drops.push((DropInfo { id, pos, yaw: 0.0, gun }, mag, 30, 40.0));
    let grenades = me(&s).5;
    drop(&mut s, 900, AMMO_POUCH, 0);
    run(&mut s, 1, false);
    let (_, _, _, after, _, g) = me(&s);
    for k in 0..3 {
        assert_eq!(after[k], before[k] + gun(guns[k]).mag, "arma {k}");
    }
    assert!(s.drops.is_empty() && g == grenades, "la cartuchera no da granadas y se gasta");
    // Un arma que no lleva nadie de su bando
    let other = deia::sim::GUNS.iter().position(|d| d.name == "PPSh-41").unwrap() as u8;
    assert!(!guns.contains(&other));
    drop(&mut s, 901, other, 7);
    run(&mut s, 1, false);
    assert!(!me(&s).2.contains(&other), "se ha cambiado sin pulsar");
    run(&mut s, 1, true);
    let (_, _, now, _, slot, _) = me(&s);
    assert_eq!(now[slot as usize], other, "no la lleva en la mano");
    assert!(s.drops.iter().any(|d| d.0.gun == guns[slot as usize]), "la suya no se queda en el suelo");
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
    // Rotar va de la corta a la larga y vuelve: la pistola no se puede pedir
    for want in [1, 0, 1, 0] {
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
    let mut after = |s: &mut deia::server::Server, ammo: [u32; 2], slot: Option<u8>| {
        for (k, n) in ammo.into_iter().enumerate() {
            s.slots[me].as_mut().unwrap().ps.ammo[k] = Ammo { mag: n, reserve: 0 };
        }
        for k in 0..TICK_HZ {
            s.update();
            c.update(&FrameInput { slot: slot.filter(|_| k == 30), ..Default::default() }, DT, &world);
        }
        s.slots[me].as_ref().unwrap().ps.slot
    };
    assert_ne!(after(&mut s, [5, 5], Some(2)), 2, "se ha podido elegir la pistola");
    assert_eq!(after(&mut s, [0, 0], None), 2, "la pistola no sale con las otras dos vacías");
    assert_eq!(after(&mut s, [0, 0], Some(0)), 2, "ha guardado la pistola sin tener otra cosa");
    assert_eq!(after(&mut s, [0, 5], None), 1, "con balas otra vez, no vuelve a su arma");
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
        for tick in 0..90 * TICK_HZ {
            c.update(&FrameInput::default(), DT, &world);
            s.update();
            assert_ne!(s.phase, Phase::Intermission, "{mode:?}: la partida ha acabado al morir");
            let Some(me) = s.slots.iter_mut().flatten().find(|p| !p.is_bot()) else { continue };
            if me.alive && s.phase == Phase::Playing {
                // Un tiro basta, y cada segundo delante de un bot: que lo maten no depende de la suerte
                me.health = me.health.min(1.0);
                let team = me.team;
                if tick % TICK_HZ == 0 {
                    let foe = s.slots.iter().flatten().find(|p| p.is_bot() && p.alive && (mode == Mode::Dm || p.team != team)).map(|p| p.ps.pos + deia::math::V3::from_yaw(p.ps.yaw) * 3.0);
                    if let (Some(at), Some(me)) = (foe, s.slots.iter_mut().flatten().find(|p| !p.is_bot())) {
                        me.ps.pos = at;
                    }
                }
            }
            let Some(me) = s.slots.iter().flatten().find(|p| !p.is_bot()) else { continue };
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
            if mode == Mode::Zombies && s.phase == Phase::Playing {
                // A solas se acaba al superar la última oleada
                s.wave = SOLO_WAVES;
                s.slots.iter_mut().flatten().filter(|p| p.zombie).for_each(|p| p.alive = false);
            }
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
    s.wave = 5;
    s.phase = Phase::Intermission;
    s.choose(Choice::Wave);
    until(&mut s, &|s| s.wave == 5 && s.phase == Phase::Playing && alive(s));
    assert_eq!(s.wave, 5, "no se repite la misma oleada");
    s.choose(Choice::Play(Mode::Dm, 999));
    assert_eq!(s.mode, Mode::Zombies, "un mapa que no existe");
    // En plena partida, sin esperar a que acabe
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

/// Jugador de verdad en la primera ametralladora del mapa y un enemigo quieto delante,
/// a `dist` metros y `angle` radianes a un lado. Devuelve (balas que dan, balas tiradas).
fn rafaga(nat: u8, dist: f32, angle: f32, extra: f32, secs: f32) -> (u32, u32) {
    use deia::math::*;
    let mut s = server(vec![Mode::Tdm], 2, None);
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let t = world.turrets[0];
    let mut c = NetClient::connect(addr, "Sirviente").unwrap();
    c.ready = true;
    for _ in 0..12 * TICK_HZ {
        // Los bots, quietos: si no, una granada suya puede matar al jugador antes de empezar
        for p in s.slots.iter_mut().flatten().filter(|p| p.is_bot()) {
            p.ps.busy = true;
            p.ps.switch_t = 1.0;
        }
        c.update(&FrameInput::default(), DT, &world);
        s.update();
    }
    let me = s.slots.iter().position(|p| p.as_ref().is_some_and(|p| !p.is_bot())).unwrap();
    let team = s.slots[me].as_ref().unwrap().team;
    let foe = s.slots.iter().position(|p| p.as_ref().is_some_and(|p| p.is_bot() && p.team != team)).unwrap();
    let target = t.stand + V3::from_yaw(t.yaw + angle) * dist;
    let (mut hits, mut last) = (0, 0.0);
    for k in 0..(2.0 * TICK_HZ as f32 + secs * TICK_HZ as f32) as u32 {
        let firing = k >= 2 * TICK_HZ;
        for (id, p) in s.slots.iter_mut().enumerate() {
            let Some(p) = p else { continue };
            if id == me {
                p.health = 100.0;
                p.ps.nation = nat;
                if k == 0 {
                    p.ps.pos = t.stand;
                    p.ps.vel = V3::ZERO;
                }
            } else {
                // Los demás, quietos y sin disparar
                p.alive = id == foe;
                p.respawn_t = 9.0;
                p.ps.pos = if id == foe { target } else { v3(0.0, 0.0, 60.0) };
                p.ps.busy = true;
                p.ps.crouch = 0.0;
                // Si un bot se ha puesto en la ametralladora, que la suelte
                p.ps.mounted = NO_TURRET;
                p.ps.switch_t = 1.0;
                p.health = 100.0;
            }
        }
        if k == 90 {
            // Al centro del pecho desde el ojo; `extra` es lo que el ratón se pasa del tope
            let d = target + V3::UP * 1.1 - (t.stand + V3::UP * STAND_EYE);
            c.view_yaw = d.yaw();
            c.view_pitch = d.norm().y.asin();
        }
        let look_yaw = if k == 95 { extra } else if k == 100 { -extra } else { 0.0 };
        c.update(&FrameInput { mount: k == 30, fire: firing, look_yaw, ..Default::default() }, DT, &world);
        s.update();
        let h = s.slots[foe].as_ref().unwrap().health;
        hits += (h < 100.0) as u32;
        last = c.pred.as_ref().map_or(last, |p| p.heat);
    }
    assert!(c.pred.as_ref().unwrap().is_mounted() && last > 0.0);
    (hits, (secs / gun(mounted_gun(nat)).interval) as u32)
}

/// Apuntando al pecho y con el gatillo apretado, la mayoría de las balas tienen que dar.
#[test]
fn la_ametralladora_da_donde_se_mira() {
    for nat in [nation::US, nation::DE, nation::UK, nation::RU] {
        for (dist, min) in [(12.0, 0.85), (25.0, 0.6)] {
            let (hits, shots) = rafaga(nat, dist, 0.0, 0.0, 2.0);
            println!("{} a {dist} m: {hits} de {shots}", gun(mounted_gun(nat)).name);
            assert!(hits as f32 >= shots as f32 * min, "{} a {dist} m: {hits} de {shots}", gun(mounted_gun(nat)).name);
        }
    }
}

/// Gira 180 grados en total, y en el tope las balas siguen yendo adonde se mira.
#[test]
fn la_ametralladora_cubre_media_vuelta() {
    use deia::math::*;
    let w = World::village();
    let t = w.turrets[0];
    let mut c = PState::equip(t.stand, t.yaw, ALLIES, nation::US, &Loadout::default());
    let mut rng = Rng::new(1);
    step(&w, &mut c, &Cmd { yaw: t.yaw, buttons: btn::MOUNT, ..Default::default() }, &mut rng);
    for (want, got) in [(1.5, 1.5), (-1.5, -1.5), (2.4, MOUNT_ARC), (-2.4, -MOUNT_ARC)] {
        step(&w, &mut c, &Cmd { yaw: t.yaw + want, ..Default::default() }, &mut rng);
        assert!((wrap_angle(c.yaw - t.yaw) - got).abs() < 1e-3, "{want}");
    }
    // El ratón se pasa medio radián del tope: la vista se queda con el arma y vuelve con ella
    let (hits, shots) = rafaga(nation::US, 12.0, 0.0, 2.4, 2.0);
    println!("tras pasarse del tope: {hits} de {shots}");
    assert!(hits <= shots / 4, "la vista ha seguido girando sola");
}

/// Se levanta con esfuerzo, se anda despacio sin poder disparar y se fija en otro sitio.
#[test]
fn la_ametralladora_se_lleva_a_otro_sitio() {
    let mut s = server(vec![Mode::Tdm], 0, None);
    s.cfg.min_players = 1;
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let mut world = World::village();
    let home = world.turrets[0];
    let mut c = NetClient::connect(addr, "Forzudo").unwrap();
    c.ready = true;
    let mut run = |s: &mut Server, c: &mut NetClient, secs: f32, first: FrameInput, rest: FrameInput| {
        for k in 0..(secs * TICK_HZ as f32) as u32 {
            c.update(if k == 0 { &first } else { &rest }, DT, &world);
            if let Some(n) = c.snap.as_ref() {
                world.turrets.clone_from(&n.turrets);
            }
            s.update();
        }
    };
    let idle = FrameInput::default;
    run(&mut s, &mut c, 12.0, idle(), idle());
    let me = s.slots.iter().position(|p| p.as_ref().is_some_and(|p| !p.is_bot())).unwrap();
    s.slots[me].as_mut().unwrap().ps.pos = home.stand;
    run(&mut s, &mut c, 0.5, idle(), idle());
    run(&mut s, &mut c, 0.5, FrameInput { mount: true, ..idle() }, idle());
    assert!(c.pred.as_ref().unwrap().is_mounted());
    // Hacia atrás, disparando y queriendo correr
    c.view_yaw = home.yaw;
    let back = || FrameInput { fwd: -1.0, fire: true, sprint: true, jump: true, ..idle() };
    let from = home.stand;
    run(&mut s, &mut c, 1.0, FrameInput { reload: true, ..idle() }, back());
    let ps = |s: &Server| s.slots[me].as_ref().unwrap().ps.clone();
    assert!(ps(&s).is_carrying() && ps(&s).pos.dist(from) < 0.05, "se levanta sin esfuerzo");
    assert!(s.world.turrets[0].carried && c.snap.as_ref().unwrap().turrets[0].carried);
    run(&mut s, &mut c, 4.0, back(), back());
    let gone = ps(&s).pos.dist(from);
    assert!((3.0..6.0).contains(&gone), "ha andado {gone} m en 4 s");
    assert!(ps(&s).heat == 0.0, "ha disparado con ella a cuestas");
    // Fijarla y volver a usarla allí
    run(&mut s, &mut c, 0.7, FrameInput { mount: true, ..idle() }, idle());
    let t = s.world.turrets[0];
    assert!(!t.carried && !ps(&s).is_carrying() && t.stand.dist(home.stand) > 3.0, "{t:?}");
    run(&mut s, &mut c, 0.5, FrameInput { mount: true, ..idle() }, idle());
    assert!(ps(&s).is_mounted() && c.pred.as_ref().unwrap().is_mounted());
    // Otra vez en brazos; si cae, la ametralladora se queda allí y no desaparece
    run(&mut s, &mut c, 1.5, FrameInput { reload: true, ..idle() }, idle());
    assert!(s.world.turrets[0].carried);
    s.slots[me].as_mut().unwrap().alive = false;
    run(&mut s, &mut c, 0.2, idle(), idle());
    assert!(!s.world.turrets[0].carried && s.world.turrets[0].stand.dist(t.stand) < 0.5);
}

/// No se puede fijar dentro de una pared, pegada a otra ni en el aire, y en su nido sí.
#[test]
fn la_ametralladora_solo_se_fija_donde_cabe() {
    use deia::math::*;
    for map in 0..9 {
        let w = World::load_map(map);
        for (k, t) in w.turrets.iter().enumerate() {
            let mut w = World::load_map(map);
            assert!(w.turret_spot(t.stand, t.yaw).is_none(), "mapa {map}: dos en el mismo sitio");
            w.turrets[k].carried = true;
            let spot = w.turret_spot(t.stand, t.yaw).unwrap_or_else(|| panic!("mapa {map}: no cabe en su nido {k}"));
            assert!(spot.pos.dist(t.pos) < 0.15, "mapa {map}, nido {k}: {:?} y era {:?}", spot.pos, t.pos);
            assert!(w.turret_spot(t.stand + V3::UP * 8.0, t.yaw).is_none(), "en el aire");
        }
    }
}

/// Solo contra los zombis: caer no acaba la partida ni repite la oleada; se vuelve y se sigue.
/// Con otra persona, si caen todos, sí se acaba.
#[test]
fn caer_a_solas_ante_los_zombis_no_acaba_la_partida() {
    for (bots, people) in [(0, 1), (4, 1), (0, 2)] {
        let mut s = server(vec![Mode::Zombies], bots, None);
        (s.cfg.min_players, s.cfg.wait_humans) = (1, true);
        let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
        let world = World::village();
        let mut all: Vec<_> = (0..people).map(|k| NetClient::connect(addr, &format!("Solo {k}")).unwrap()).collect();
        all.iter_mut().for_each(|c| c.ready = true);
        let (mut deaths, mut back, mut was, mut wave, mut ended) = (0, 0, false, 0, false);
        // Hasta que pase lo que se busca: cuánto tardan en matarlo depende de la suerte
        for _ in 0..600 * TICK_HZ {
            if if people > 1 { ended } else { back > 1 } {
                break;
            }
            for c in all.iter_mut() {
                c.update(&FrameInput::default(), DT, &world);
            }
            s.update();
            ended |= s.phase == Phase::Intermission;
            assert!(ended || s.wave >= wave, "se repite la oleada");
            wave = s.wave;
            for p in s.slots.iter_mut().flatten().filter(|p| !p.zombie && p.alive) {
                p.health = p.health.min(1.0);
            }
            let alive = s.slots.iter().flatten().any(|p| !p.is_bot() && p.alive);
            deaths += (was && !alive) as u32;
            back += (deaths > 0 && !was && alive) as u32;
            was = alive;
        }
        println!("{people} personas y {bots} bots: {deaths} muertes, {back} vueltas, acabada: {ended}");
        assert!(deaths > 0, "no lo han matado");
        assert_eq!(ended, people > 1, "{people} personas, {bots} bots");
        assert!(people > 1 || back > 0, "no vuelve");
    }
}

/// Los bots ocupan las ametralladoras fijas, matan con ellas, y no se quedan a vivir ahí.
#[test]
fn los_bots_usan_las_ametralladoras() {
    let (mut kills, mut uses, mut left, mut mans) = (0, 0, 0, 0u32);
    for map in [0, deia::world::MERE, deia::world::PAMPLONA] {
        let mut s = server(vec![Mode::Tdm], 12, Some(999));
        s.reconfigure(ServerConfig { maps: vec![map], ..s.cfg.clone() });
        let mut was = vec![NO_TURRET; 64];
        let mut alive_kills = vec![0; 64];
        let mut here = 0;
        for _ in 0..200 * TICK_HZ {
            s.update();
            for (i, p) in s.slots.iter().enumerate() {
                let Some(p) = p else { continue };
                let now = if p.alive { p.ps.mounted } else { NO_TURRET };
                if now != NO_TURRET {
                    mans += 1;
                    here += (was[i] == NO_TURRET) as u32;
                    kills += (p.kills as u32).saturating_sub(alive_kills[i]);
                } else if was[i] != NO_TURRET && p.alive {
                    left += 1;
                }
                (was[i], alive_kills[i]) = (now, p.kills as u32);
            }
        }
        println!("mapa {map}: {here} veces, {} bajas en total", total_kills(&s));
        uses += here;
    }
    println!("{uses} veces, {left} abandonos, {kills} bajas, {:.0} s", mans as f32 / TICK_HZ as f32);
    assert!(uses >= 3 && kills > 0 && left > 0);
}

/// Las oleadas traen zombis distintos, y la décima, un gigante al que se acierta en todo el cuerpo.
#[test]
fn hay_zombis_distintos_y_un_gigante() {
    let share = |w: u16, k: u8| (0..100).filter(|i| zkind::pick(w, *i as f32 / 100.0) == k).count();
    assert_eq!(share(1, zkind::WALKER), 100, "la primera oleada es la de siempre");
    assert!(share(10, zkind::CRAWLER) > 5 && share(10, zkind::BRUTE) > 5 && share(40, zkind::WALKER) > 50);

    let mut s = server(vec![Mode::Zombies], 0, None);
    s.cfg.min_players = 1;
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let mut c = NetClient::connect(addr, "Solo").unwrap();
    c.ready = true;
    let mut giants = std::collections::HashSet::new();
    let (mut crawled, mut close) = (0.0f32, false);
    let mut secs = 0;
    for t in 0..600 * TICK_HZ {
        if close && crawled > 1.2 {
            break;
        }
        secs = t / TICK_HZ;
        c.update(&FrameInput::default(), DT, &world);
        s.update();
        if s.wave == 1 {
            s.wave = 9;
        }
        if s.wave == 10 && crawled == 0.0 {
            // Que vayan saliendo más, hasta que haya uno de los que se arrastran
            s.slots.iter_mut().flatten().filter(|p| p.zombie && matches!(p.level, zkind::WALKER | zkind::BRUTE)).for_each(|p| p.alive = false);
        }
        if s.wave == 9 {
            s.slots.iter_mut().flatten().filter(|p| p.zombie).for_each(|p| p.alive = false);
        }
        // Que no lo maten los demás: reaparecería lejos y el gigante tendría que volver a empezar
        s.slots.iter_mut().flatten().filter(|p| !p.zombie).for_each(|p| p.health = 100.0);
        let me = s.slots.iter().flatten().find(|p| !p.zombie && p.alive).map(|p| p.ps.pos);
        for (i, p) in s.slots.iter().enumerate() {
            let Some(p) = p.as_ref().filter(|p| p.zombie && p.alive && s.wave == 10) else { continue };
            match p.level {
                zkind::GIANT => {
                    giants.insert(i);
                    assert!(p.health > 1000.0, "el gigante aguanta poco: {}", p.health);
                    close |= me.is_some_and(|m| m.dist(p.ps.pos) < 3.0);
                }
                zkind::CRAWLER if p.ps.crouch > 1.9 => crawled = crawled.max(p.ps.vel.flat().len()),
                _ => {}
            }
        }
    }
    assert!(secs < 200, "el gigante tarda {secs} s");
    assert_eq!(giants.len(), 1, "gigantes: {giants:?}");
    assert!(crawled > 1.2, "el que se arrastra va a {crawled}");
    assert!(close, "el gigante no llega hasta el jugador");
}

/// Jugando solo, el menú para la partida; si hay alguien más, no.
#[test]
fn el_menu_para_la_partida_a_solas() {
    use std::sync::atomic::Ordering;
    let mut s = server(vec![Mode::Tdm], 8, None);
    s.cfg.min_players = 1;
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let world = World::village();
    let mut c = NetClient::connect(addr, "Solo").unwrap();
    c.ready = true;
    let run = |s: &mut Server, all: &mut [&mut NetClient], secs: u32| {
        for _ in 0..secs * TICK_HZ {
            for c in all.iter_mut() {
                c.update(&FrameInput::default(), DT, &world);
            }
            s.update();
        }
    };
    run(&mut s, &mut [&mut c], 12);
    let spots = |s: &Server| s.slots.iter().flatten().map(|p| (p.ps.pos, p.health)).collect::<Vec<_>>();
    let clock = |c: &NetClient| c.snap.as_ref().unwrap().timer;
    c.paused = true;
    s.live.paused.store(true, Ordering::Relaxed);
    run(&mut s, &mut [&mut c], 1);
    let (before, time) = (spots(&s), clock(&c));
    run(&mut s, &mut [&mut c], 15);
    assert_eq!(before, spots(&s), "algo se mueve en la pausa");
    assert!(clock(&c) == time && c.status == Status::Connected, "{:?}", c.status);
    // Y al volver, sigue
    c.paused = false;
    s.live.paused.store(false, Ordering::Relaxed);
    run(&mut s, &mut [&mut c], 3);
    assert!(before != spots(&s) && clock(&c) < time);
    // Con otra persona dentro, el menú de quien la aloja no para a nadie
    let mut other = NetClient::connect(addr, "Amiga").unwrap();
    other.ready = true;
    run(&mut s, &mut [&mut c, &mut other], 2);
    s.live.paused.store(true, Ordering::Relaxed);
    let before = spots(&s);
    run(&mut s, &mut [&mut c, &mut other], 3);
    assert!(before != spots(&s), "se ha parado con gente dentro");
}

/// Se salta al azar entre lo elegido: sale todo, y nunca dos veces seguidas el mismo mapa.
#[test]
fn se_salta_al_azar_entre_lo_elegido() {
    let (modes, maps) = (vec![Mode::Dm, Mode::Tdm], vec![1, deia::world::MERE, deia::world::LAKE]);
    let mut s = server(modes.clone(), 0, None);
    s.reconfigure(ServerConfig { maps: maps.clone(), shuffle: true, ..s.cfg.clone() });
    let mut seen = vec![(s.mode, s.world.map_id)];
    while seen.len() < 12 {
        s.phase = Phase::Intermission;
        while s.phase == Phase::Intermission {
            s.update();
        }
        seen.push((s.mode, s.world.map_id));
    }
    assert!(seen.iter().all(|p| modes.contains(&p.0) && maps.contains(&p.1)), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0].1 != w[1].1), "repite mapa: {seen:?}");
    let all: std::collections::HashSet<_> = seen[..6].iter().map(|p| (p.0.short(), p.1)).collect();
    assert_eq!(all.len(), 6, "no salen todas las parejas: {seen:?}");
}
