//! Pruebas del cargador glTF y de los escenarios hechos en Blender.

use deia::model::*;
use deia::world::World;

/// Codifica bytes en base64 (para meter el búfer en el propio .gltf).
fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn f32s(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Un cubo unidad (8 vértices, 12 triángulos) y un búfer con todo.
fn cube() -> (Vec<u8>, usize, usize) {
    let mut pos = Vec::new();
    for i in 0..8 {
        pos.extend_from_slice(&[(i & 1) as f32 - 0.5, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32 - 0.5]);
    }
    let idx: [u16; 36] = [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5];
    let mut buf = f32s(&pos);
    let ioff = buf.len();
    buf.extend(idx.iter().flat_map(|x| x.to_le_bytes()));
    (buf, ioff, idx.len())
}

/// Escenario mínimo: una casa con su caja, las salidas y el límite.
fn scene() -> String {
    let (buf, ioff, icount) = cube();
    format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1,2,3,4,5]}}],
        "nodes":[
          {{"name":"Casa","mesh":0,"translation":[10,0,0],"scale":[4,3,4]}},
          {{"name":"COL_muro","mesh":0,"translation":[10,0,0],"scale":[4,3,4]}},
          {{"name":"SALIDA_ALIADOS.001","translation":[0,0,-20]}},
          {{"name":"SALIDA_EJE","translation":[0,0,20]}},
          {{"name":"PASO_1","translation":[0,0,0]}},
          {{"name":"LIMITE","translation":[30,0,30]}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
        "accessors":[
          {{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","min":[-0.5,0,-0.5],"max":[0.5,1,0.5]}},
          {{"bufferView":1,"componentType":5123,"count":{icount},"type":"SCALAR"}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{ioff}}},{{"buffer":0,"byteOffset":{ioff},"byteLength":{}}}],
        "buffers":[{{"byteLength":{},"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
        buf.len() - ioff,
        buf.len(),
        b64(&buf)
    )
}

#[test]
fn escenario_desde_nombres() {
    let json = scene();
    let dir = std::env::temp_dir().join(format!("deia-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mapa.gltf");
    std::fs::write(&path, &json).unwrap();

    let m = Model::load(&path).unwrap();
    assert_eq!(m.nodes.len(), 6);
    assert_eq!(m.drawables().len(), 2);
    let w = World::from_scene(&path, 1.0).unwrap();
    assert_eq!(w.blocks.len(), 1, "solo COL_muro es colisión");
    let b = w.blocks[0].b;
    assert!((b.min.x - 8.0).abs() < 1e-4 && (b.max.x - 12.0).abs() < 1e-4 && (b.max.y - 3.0).abs() < 1e-4, "{b:?}");
    assert_eq!(w.allied_spawns.len(), 1);
    assert_eq!(w.axis_spawns.len(), 1);
    assert!((w.half - 30.0).abs() < 1e-4);
    assert!(w.map_id != 0);
    // Un muro en medio corta el paso
    assert!(!w.walk_clear(deia::math::v3(5.0, 0.0, 0.0), deia::math::v3(15.0, 0.0, 0.0)));
    assert!(w.links.iter().any(|l| !l.is_empty()));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn esqueleto_y_animacion() {
    // Dos huesos: el segundo gira 90° sobre Z a lo largo de 1 s
    let (cbuf, ioff, icount) = cube();
    let mut buf = cbuf;
    let nverts = 8;
    // Articulaciones: los vértices de arriba (y=1) dependen del hueso 1
    let joints_off = buf.len();
    for i in 0..nverts {
        let j = if (i >> 1) & 1 == 1 { 1u8 } else { 0 };
        buf.extend_from_slice(&[j, 0, 0, 0]);
    }
    let weights_off = buf.len();
    for _ in 0..nverts {
        buf.extend(f32s(&[1.0, 0.0, 0.0, 0.0]));
    }
    let ibm_off = buf.len();
    let id = [1.0f32, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    buf.extend(f32s(&id));
    buf.extend(f32s(&id));
    let t_off = buf.len();
    buf.extend(f32s(&[0.0, 1.0]));
    let r_off = buf.len();
    let h = std::f32::consts::FRAC_1_SQRT_2;
    buf.extend(f32s(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, h, h]));
    let end = buf.len();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0,1]}}],
        "nodes":[{{"name":"cuerpo","mesh":0,"skin":0}},{{"name":"raiz","children":[2]}},{{"name":"Spine2"}}],
        "skins":[{{"joints":[1,2],"inverseBindMatrices":4}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":2,"WEIGHTS_0":3}},"indices":1}}]}}],
        "animations":[{{"name":"Walk","samplers":[{{"input":5,"output":6}}],"channels":[{{"sampler":0,"target":{{"node":2,"path":"rotation"}}}}]}}],
        "accessors":[
          {{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3"}},
          {{"bufferView":1,"componentType":5123,"count":{icount},"type":"SCALAR"}},
          {{"bufferView":2,"componentType":5121,"count":8,"type":"VEC4"}},
          {{"bufferView":3,"componentType":5126,"count":8,"type":"VEC4"}},
          {{"bufferView":4,"componentType":5126,"count":2,"type":"MAT4"}},
          {{"bufferView":5,"componentType":5126,"count":2,"type":"SCALAR"}},
          {{"bufferView":6,"componentType":5126,"count":2,"type":"VEC4"}}],
        "bufferViews":[
          {{"buffer":0,"byteOffset":0,"byteLength":{ioff}}},
          {{"buffer":0,"byteOffset":{ioff},"byteLength":{}}},
          {{"buffer":0,"byteOffset":{joints_off},"byteLength":{}}},
          {{"buffer":0,"byteOffset":{weights_off},"byteLength":{}}},
          {{"buffer":0,"byteOffset":{ibm_off},"byteLength":128}},
          {{"buffer":0,"byteOffset":{t_off},"byteLength":8}},
          {{"buffer":0,"byteOffset":{r_off},"byteLength":32}}],
        "buffers":[{{"byteLength":{end},"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
        joints_off - ioff,
        weights_off - joints_off,
        ibm_off - weights_off,
        b64(&buf)
    );
    let m = Model::from_bytes(json.as_bytes(), None).unwrap();
    assert_eq!(m.find_anim(&["walk"], &[]), Some(0));
    assert_eq!(m.find_node(&["spine2"]), Some(2));
    let mut posed = Vec::new();
    m.pose(&m.rest_globals(), &mut posed);
    let rest = posed[0].pos[2]; // (-0.5, 1, -0.5), hueso 1
    assert!((rest[0] + 0.5).abs() < 1e-5 && (rest[1] - 1.0).abs() < 1e-5);
    let g = m.globals(&m.local_pose(&[(0, 0.999, 1.0)]));
    m.pose(&g, &mut posed);
    let p = posed[0].pos[2];
    // Girado 90° sobre Z: (x, y) -> (-y, x)
    assert!((p[0] + 1.0).abs() < 0.02 && (p[1] + 0.5).abs() < 0.02, "{p:?}");
    let still = posed[0].pos[0]; // hueso 0, quieto
    assert!((still[0] + 0.5).abs() < 1e-5 && still[1].abs() < 1e-5);
    // Mezcla al 50 %: unos 45°
    let g = m.globals(&m.local_pose(&[(0, 0.999, 0.5), (0, 0.0, 0.5)]));
    m.pose(&g, &mut posed);
    let p = posed[0].pos[2];
    let ang = p[1].atan2(p[0]).to_degrees();
    let rest_ang = 1.0f32.atan2(-0.5).to_degrees();
    assert!(((ang - rest_ang) - 45.0).abs() < 3.0, "{ang} {rest_ang}");
}

#[test]
fn catalogo() {
    let dir = std::path::Path::new("/modelos");
    let e = parse_catalog("# comentario\nsoldado_aliado = gi.glb altura=1,8 giro=180\n\nvista_eje_fusil=k98.glb cadera=0.1/-0.2/0.3\n", dir);
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].role, "soldado_aliado");
    assert_eq!(e[0].num("altura"), Some(1.8));
    assert_eq!(e[0].file, dir.join("gi.glb"));
    assert_eq!(e[1].vec3("cadera"), Some([0.1, -0.2, 0.3]));
}

#[test]
fn json_basico() {
    let j = Json::parse(r#"{"a":[1,2.5,-3e2],"b":"hóla \"x\"","c":true,"d":null}"#).unwrap();
    assert_eq!(j.get("a").at(2).f(), Some(-300.0));
    assert_eq!(j.get("b").s(), Some("hóla \"x\""));
    assert_eq!(j.get("c").b(), Some(true));
    assert!(j.get("d").is_null() && j.get("zz").is_null());
}

/// El anfitrión juega en un mapa suyo: quien entra lo recibe, aunque se pierdan
/// paquetes, y la siguiente vez ya lo tiene.
#[test]
fn el_anfitrion_manda_su_mapa() {
    use deia::client::*;
    use deia::server::*;
    use std::net::{SocketAddr, UdpSocket};
    let dir = std::env::temp_dir().join(format!("deia-mapa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Relleno que no se comprime ni se repite: así un trozo mal puesto se nota
    let pad: String = (0..60_000u64).map(|k| format!("{:016x}", k.wrapping_mul(0x9E37_79B9_7F4A_7C15))).collect();
    std::fs::write(dir.join("mapa.gltf"), scene().replacen('{', &format!("{{\"extras\":\"{pad}\","), 1)).unwrap();
    std::env::set_var("DEIA_MODELOS", &dir);
    // Quien entra no tiene ese mapa entre los suyos
    let mut s = Server::bind(ServerConfig { port: 0, scene: Some((dir.join("mapa.gltf"), 1.0)), ..Default::default() }).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    std::env::set_var("APPDATA", &dir);
    let server: SocketAddr = format!("127.0.0.1:{}", s.local_port()).parse().unwrap();

    // Una red que pierde uno de cada ocho paquetes
    let (near, far) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
    near.set_nonblocking(true).unwrap();
    far.set_nonblocking(true).unwrap();
    let mut peer = None;
    let mut n = 0u32;
    let mut relay = || {
        let mut buf = [0u8; 2048];
        while let Ok((k, from)) = near.recv_from(&mut buf) {
            peer = Some(from);
            n += 1;
            if n % 8 != 0 {
                let _ = far.send_to(&buf[..k], server);
            }
        }
        while let Ok((k, _)) = far.recv_from(&mut buf) {
            n += 1;
            if let Some(p) = peer.filter(|_| n % 8 != 0) {
                let _ = near.send_to(&buf[..k], p);
            }
        }
    };
    let village = World::load_map(0);
    let addr = near.local_addr().unwrap();
    let mut c = NetClient::connect(addr, "Uno").unwrap();
    let start = std::time::Instant::now();
    let mut seen = false;
    while c.fetched.is_none() {
        assert!(start.elapsed().as_secs() < 30 && c.status == Status::Connecting, "no llega: {:?}", c.status);
        relay();
        s.update();
        c.update(&Default::default(), 1.0 / 60.0, &village);
        seen |= c.download.as_ref().is_some_and(|d| d.progress() > 0.2 && d.progress() < 0.9);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(seen, "la barra no avanza");
    let (info, path) = c.fetched.clone().unwrap();
    let w = info.load(&path).unwrap();
    assert_eq!((w.blocks.len(), w.map_id), (1, info.id));
    c.map_ready(info.id);
    for _ in 0..400 {
        relay();
        s.update();
        c.update(&Default::default(), 1.0 / 60.0, &w);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(c.status, Status::Connected);

    // Otro día: no se vuelve a bajar
    let mut c = NetClient::connect(server, "Dos").unwrap();
    for _ in 0..100 {
        s.update();
        c.update(&Default::default(), 1.0 / 60.0, &village);
        assert!(c.download.is_none(), "lo baja otra vez");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(c.fetched.is_some());

    // Sin la clave de su dirección, a nadie se le manda nada
    let spy = UdpSocket::bind("127.0.0.1:0").unwrap();
    spy.set_nonblocking(true).unwrap();
    let mut q = deia::net::W::new(deia::net::c2s::MAP_GET);
    q.u32(info.cookie ^ 1);
    q.u8(1);
    q.u32(0);
    spy.send_to(&q.0, server).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    s.update();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(spy.recv_from(&mut [0u8; 2048]).is_err());
    std::fs::remove_dir_all(&dir).ok();

    // Los mapas propios salen de la carpeta, y uno roto no impide jugar
    let mine = deia::model::maps_dir().unwrap();
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("Nuestro.glb"), scene()).unwrap();
    std::fs::write(mine.join("roto.glb"), "nada").unwrap();
    std::fs::write(mine.join("notas.txt"), "nada").unwrap();
    let maps = deia::model::own_maps();
    assert_eq!(maps.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Nuestro", "roto"]);
    let open = |k: usize| Server::bind(ServerConfig { port: 0, scene: Some((maps[k].file.clone(), 1.0)), ..Default::default() }).unwrap();
    assert_eq!(open(1).world.map_id, 0);
    let mut s = open(0);
    assert!(s.world.scene.is_some());
    // Al acabar se puede repetir ese mapa con otro modo, o pasar a uno del juego
    s.phase = deia::net::Phase::Intermission;
    s.choose(Choice::Play(deia::net::Mode::Dm, 255));
    assert!(s.world.scene.is_some() && s.mode == deia::net::Mode::Dm);
    s.phase = deia::net::Phase::Intermission;
    s.choose(Choice::Play(deia::net::Mode::Tdm, deia::world::FARM));
    assert!(s.world.scene.is_none() && s.world.map_id == deia::world::FARM);
}

/// Un mapa malicioso no cuelga el juego, no llena la memoria ni lee archivos del equipo.
#[test]
fn aguanta_mapas_maliciosos() {
    let dir = std::env::temp_dir().join(format!("deia-malo-{}", std::process::id())).join(deia::mapas::FOLDER);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("x.glb");
    let info = deia::mapas::Info { id: 1, scale: 1.0, size: 1, cookie: 0 };
    let load = |s: &[u8]| {
        std::fs::write(&path, s).unwrap();
        info.load(&path)
    };
    let good = scene();
    assert!(load(good.as_bytes()).is_ok());
    std::fs::write(dir.join("secreto.bin"), vec![0u8; 4096]).unwrap();
    let (a, b) = (good.find("\"uri\":\"").unwrap() + 7, good.rfind('"').unwrap());
    for bad in [
        "[".repeat(3_000_000),
        good.replace("\"count\":8", "\"count\":900000000000"),
        good.replace("\"count\":8", "\"count\":30000000").replace("\"bufferView\":0,", ""),
        good.replace("[30,0,30]", "[1e30,0,30]"),
        format!("{}secreto.bin{}", &good[..a], &good[b..]),
    ] {
        assert!(load(bad.as_bytes()).is_err(), "se acepta: {}…", &bad[..bad.len().min(3000)]);
    }
    let mut rng = deia::math::Rng::new(9);
    std::panic::set_hook(Box::new(|_| {}));
    for _ in 0..3000 {
        let mut s = good.clone().into_bytes();
        for _ in 0..1 + rng.index(4) {
            let k = rng.index(s.len());
            s[k] = b"0123456789{}[],:\"-e."[rng.index(20)];
        }
        let _ = load(&s);
    }
    let _ = std::panic::take_hook();
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// El mapa de ejemplo sirve para jugar: los bots se encuentran y luchan.
#[test]
fn el_mapa_de_ejemplo_se_puede_jugar() {
    use deia::server::*;
    let file = std::path::PathBuf::from("assets/modelos/ejemplo.glb");
    let mut s = Server::bind(ServerConfig { port: 0, bots: 8, scene: Some((file, 1.0)), ..Default::default() }).unwrap();
    assert!(s.world.scene.is_some() && s.world.turrets.len() == 2 && s.world.allied_spawns.len() == 8);
    for t in &s.world.turrets {
        // Mira al centro, con los sacos delante
        assert!(deia::math::V3::from_yaw(t.yaw).z * t.pos.z < 0.0, "{t:?}");
    }
    for _ in 0..120 * deia::sim::TICK_HZ {
        s.update();
    }
    let kills: u32 = s.slots.iter().flatten().map(|p| p.kills as u32).sum();
    assert!(kills > 5, "{kills} bajas");
}
