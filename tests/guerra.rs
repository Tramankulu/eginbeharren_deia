//! Morteros, artillería, carga explosiva, lluvia, caídas, casco, protección al aparecer y quien no se mueve.

use deia::client::*;
use deia::math::*;
use deia::net::*;
use deia::server::*;
use deia::sim::*;
use deia::world::{World, PLANKS, STATION, TUNIS};
use std::net::SocketAddr;

fn cfg() -> ServerConfig {
    ServerConfig { port: 0, min_players: 1, ..Default::default() }
}

/// Partida con una persona dentro, ya jugando.
fn game(cfg: ServerConfig) -> (Server, NetClient, World) {
    let map = cfg.maps[0];
    let mut s = Server::bind(cfg).unwrap();
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let w = World::load_map(map);
    let mut c = NetClient::connect_map(addr, "Ane", w.map_id).unwrap();
    c.ready = true;
    for _ in 0..20 * TICK_HZ {
        turn(&mut s, &mut c, &w, &FrameInput::default());
        if s.phase == Phase::Playing && s.slots[0].as_ref().is_some_and(|p| p.alive) {
            return (s, c, w);
        }
    }
    panic!("no empieza");
}

fn turn(s: &mut Server, c: &mut NetClient, w: &World, i: &FrameInput) {
    c.update(i, DT, w);
    std::thread::sleep(std::time::Duration::from_micros(150));
    s.update();
}

fn me(s: &mut Server) -> &mut Slot {
    s.slots[0].as_mut().unwrap()
}

/// Avanza el servidor a solas y junta los avisos que cumplan `f`.
fn collect<T>(s: &mut Server, c: &mut NetClient, w: &World, secs: f32, mut f: impl FnMut(&Ev) -> Option<T>) -> Vec<T> {
    let mut out = Vec::new();
    for _ in 0..(secs / DT) as usize {
        turn(s, c, w, &FrameInput::default());
        out.extend(c.events.iter().filter_map(&mut f));
    }
    out
}

#[test]
fn el_mortero_avisa_hiere_y_no_mata_a_un_sano() {
    for (mortar, harm) in [(0, false), (1, false), (2, true)] {
        let (mut s, mut c, w) = game(ServerConfig { mortar, ..cfg() });
        let (mut heard, mut landed, mut lowest) = (0, 0, MAX_HEALTH);
        for _ in 0..170 * TICK_HZ {
            // Protegida no contaría, y curada cada golpe es el primero
            me(&mut s).shield = 0.0;
            turn(&mut s, &mut c, &w, &FrameInput::default());
            for e in &c.events {
                match e {
                    Ev::Shell { landed: false, .. } => heard += 1,
                    Ev::Shell { landed: true, pos } => {
                        landed += 1;
                        // Para que alguno la alcance de lleno
                        me(&mut s).ps.pos = v3(pos.x, w.floor_at(*pos), pos.z);
                    }
                    _ => {}
                }
            }
            lowest = lowest.min(me(&mut s).health);
            assert!(me(&mut s).alive, "la ha matado un mortero");
            me(&mut s).health = MAX_HEALTH;
        }
        assert_eq!((heard > 0, landed > 0), (mortar > 0, mortar > 0), "{mortar}: {heard} {landed}");
        println!("{mortar}: {heard} {landed} {lowest}");
        assert!(harm || lowest == MAX_HEALTH, "{mortar}: {lowest}");
        assert!(heard >= landed);
    }
}

#[test]
fn la_radio_aparece_se_coge_y_trae_artilleria() {
    let (mut s, mut c, w) = game(ServerConfig { radio: true, bots: 0, ..cfg() });
    for _ in 0..60 * TICK_HZ {
        turn(&mut s, &mut c, &w, &FrameInput::default());
        if s.drops.iter().any(|d| d.0.gun == FIELD_RADIO) {
            break;
        }
    }
    let at = s.drops.iter().find(|d| d.0.gun == FIELD_RADIO).expect("no aparece").0.pos;
    me(&mut s).ps.pos = at;
    collect(&mut s, &mut c, &w, 0.5, |_| None::<()>);
    assert_eq!(me(&mut s).ps.strikes, 1);
    assert!(!s.drops.iter().any(|d| d.0.gun == FIELD_RADIO));
    // Un sitio desde el que se vea el suelo a unos 30 metros
    let (eye, yaw) = w.waypoints.iter().filter(|p| p.y == 0.0).flat_map(|p| (0..12).map(move |k| (*p, k as f32 * 0.5))).find(|(p, y)| strike_spot(&w, *p + V3::UP * STAND_EYE, V3::from_yaw_pitch(*y, -0.05)).is_some_and(|q| q.dist_flat(*p) > 28.0)).unwrap();
    me(&mut s).ps.pos = eye;
    let aim = |c: &mut NetClient, pitch: f32| (c.view_yaw, c.view_pitch) = (yaw, pitch);
    let ask = |s: &mut Server, c: &mut NetClient| {
        let look = FrameInput { glass: true, ..Default::default() };
        (0..20).for_each(|_| turn(s, c, &w, &look));
        turn(s, c, &w, &FrameInput { fire: true, fire_pressed: true, ..look });
        (0..20).for_each(|_| turn(s, c, &w, &look));
    };
    let mag = me(&mut s).ps.ammo;
    aim(&mut c, -0.6);
    ask(&mut s, &mut c);
    assert_eq!(me(&mut s).ps.strikes, 1, "a los pies no se puede");
    aim(&mut c, -0.05);
    ask(&mut s, &mut c);
    assert_eq!((me(&mut s).ps.strikes, me(&mut s).ps.ammo), (0, mag), "pide fuego sin gastar una bala");
    let fell = collect(&mut s, &mut c, &w, 10.0, |e| match e {
        Ev::Shell { pos, landed: true } => Some(*pos),
        _ => None,
    });
    assert_eq!(fell.len(), 8);
    assert!(fell.iter().all(|p| p.dist_flat(fell[0]) < 20.0 && p.dist_flat(eye) > 8.0), "{fell:?}");
}

#[test]
fn la_carga_revienta_lo_tapiado_y_a_quien_este_cerca() {
    let (mut s, mut c, w) = game(ServerConfig { modes: vec![Mode::Zombies], ..cfg() });
    let k = (0..w.gaps.len()).find(|&k| !w.gaps[k].sealed).unwrap();
    s.world.planks[k] = PLANKS;
    me(&mut s).ps.pos = w.gaps[k].foot(1.0);
    assert_eq!(me(&mut s).ps.charges, 1);
    (c.view_yaw, c.view_pitch) = ((-w.gaps[k].out).yaw(), -1.2);
    turn(&mut s, &mut c, &w, &FrameInput { charge: true, ..Default::default() });
    collect(&mut s, &mut c, &w, 1.0, |_| None::<()>);
    assert_eq!((me(&mut s).ps.charges, s.grenades.iter().filter(|g| g.charge).count()), (0, 1));
    // Devolverla a mano, como una granada, no se puede
    turn(&mut s, &mut c, &w, &FrameInput { use_key: true, ..Default::default() });
    assert_eq!(s.world.planks[k], PLANKS);
    me(&mut s).ps.pos = w.allied_spawns[0];
    let booms = collect(&mut s, &mut c, &w, 5.0, |e| matches!(e, Ev::Explosion { big: true, .. }).then_some(()));
    assert_eq!((booms.len(), s.world.planks[k]), (1, 0));
}

#[test]
fn caer_de_alto_duele_y_de_muy_alto_mata() {
    let (mut s, mut c, w) = game(cfg());
    let mut drop = |h: f32| {
        // Donde no haya nada encima ni debajo
        let p = *w.waypoints.iter().find(|p| p.y == 0.0 && w.raycast(**p + V3::UP * 0.5, V3::UP, 40.0).is_none()).unwrap();
        if !me(&mut s).alive {
            collect(&mut s, &mut c, &w, 14.0, |_| None::<()>);
        }
        let m = me(&mut s);
        assert!(m.alive);
        (m.shield, m.health) = (0.0, MAX_HEALTH);
        (m.ps.pos, m.ps.vel, m.ps.grounded) = (p + V3::UP * h, V3::ZERO, false);
        collect(&mut s, &mut c, &w, 1.6, |_| None::<()>);
        (me(&mut s).alive, me(&mut s).health)
    };
    assert_eq!(drop(3.2), (true, MAX_HEALTH), "de un primer piso no pasa nada");
    let (alive, health) = drop(6.0);
    assert!(alive && (30.0..80.0).contains(&health), "{health}");
    assert!(!drop(10.0).0);
}

#[test]
fn recien_aparecido_no_se_le_hiere_hasta_que_se_mueve() {
    let (mut s, mut c, w) = game(cfg());
    let up = |s: &mut Server| {
        let m = me(s);
        (m.shield, m.health) = (SHIELD_TIME, MAX_HEALTH);
    };
    let hurt = |s: &mut Server, c: &mut NetClient| {
        let from = me(s).ps.pos;
        s.grenades.push(Grenade { id: 7, pos: from + V3::X, vel: V3::ZERO, fuse: 0.01, owner: 200, side: 0, bounce_cd: 0.0, nation: 0, smoke: false, rocket: false, charge: false });
        for _ in 0..3 {
            turn(s, c, &w, &FrameInput::default());
        }
        me(s).health < MAX_HEALTH
    };
    s.slots.resize_with(201.max(s.slots.len()), || None);
    up(&mut s);
    assert!(!hurt(&mut s, &mut c));
    // Se acaba sola…
    collect(&mut s, &mut c, &w, SHIELD_TIME + 0.2, |_| None::<()>);
    assert!(hurt(&mut s, &mut c));
    // …y al disparar
    if !me(&mut s).alive {
        collect(&mut s, &mut c, &w, 14.0, |_| None::<()>);
    }
    collect(&mut s, &mut c, &w, 1.0, |_| None::<()>);
    up(&mut s);
    for _ in 0..30 {
        turn(&mut s, &mut c, &w, &FrameInput { fire: true, fire_pressed: true, ..Default::default() });
    }
    assert_eq!(me(&mut s).shield, 0.0);
}

#[test]
fn llueve_y_escampa_donde_puede_llover() {
    for map in [0, TUNIS, STATION] {
        let mut s = Server::bind(ServerConfig { weather: true, maps: vec![map], ..cfg() }).unwrap();
        let (mut wet, mut dry) = (0u32, 0u32);
        for _ in 0..40 * 60 * TICK_HZ {
            s.update();
            assert!((0.0..=1.0).contains(&s.war.rain));
            *(if s.war.rain > 0.3 { &mut wet } else { &mut dry }) += 1;
        }
        assert_eq!((wet > 0, dry > 0), (can_rain(map), true), "mapa {map}: {wet} {dry}");
    }
}

#[test]
fn quien_no_se_mueve_deja_el_sitio() {
    let (mut s, mut c, w) = game(cfg());
    let addr: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();
    let mut other = NetClient::connect_map(addr, "Beñat", w.map_id).unwrap();
    other.ready = true;
    let both = |s: &mut Server, c: &mut NetClient, o: &mut NetClient, secs: f32| {
        let mut asked = 0;
        for k in 0..(secs / DT) as usize {
            // Ane se mueve; Beñat, no
            c.view_yaw = k as f32 * 0.01;
            c.update(&FrameInput::default(), DT, &w);
            o.update(&FrameInput::default(), DT, &w);
            asked += o.events.iter().filter(|e| matches!(e, Ev::Idle { .. })).count();
            assert!(!c.events.iter().any(|e| matches!(e, Ev::Idle { .. })), "el aviso le llega a quien no es");
            std::thread::sleep(std::time::Duration::from_micros(100));
            s.update();
        }
        asked
    };
    both(&mut s, &mut c, &mut other, 6.0);
    assert_eq!(s.human_count(), 2);
    // Quien está en el mismo equipo que el servidor es quien aloja: no se le echa
    let id = other.my_id as usize;
    s.slots[id].as_mut().unwrap().idle = IDLE_OUT + 5.0;
    both(&mut s, &mut c, &mut other, 1.0);
    assert_eq!(s.human_count(), 2);
    // Desde otro equipo, sí: se le avisa y, si sigue igual, sale
    let real = s.slots[id].as_ref().unwrap().addr;
    let far = |s: &mut Server, on: bool| s.slots[id].as_mut().unwrap().addr = if on { "10.0.0.9:9".parse().unwrap() } else { real };
    s.slots[id].as_mut().unwrap().idle = IDLE_OUT - 31.0;
    for _ in 0..90 {
        far(&mut s, true);
        s.update();
    }
    far(&mut s, false);
    assert_eq!(both(&mut s, &mut c, &mut other, 0.5), 1);
    s.slots[id].as_mut().unwrap().idle = IDLE_OUT - 0.05;
    far(&mut s, true);
    for _ in 0..10 {
        s.update();
    }
    assert_eq!(s.human_count(), 1);
}
