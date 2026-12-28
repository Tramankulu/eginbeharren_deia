//! Servidor dedicado de Eginbeharraren deia (sin ventana).
//!
//! Uso: eginbeharraren-deia-server [--nombre "Mi servidor"] [--puerto 28960] [--max 12]
//!                      [--modos tdm,dm,sd,ctf,hq,zombis] [--limite N] [--tiempo MINUTOS]
//!                      [--bots N] [--nivel-bots 0-3] [--mapas carentan,granja,tunez,sainte-mere,stalingrado,brecourt,borgona,baranain,pamplona,rostov,alamein,leningrado,villers,rin] [--aliados eeuu|britanicos|rusos] [--codigo mendi-itsaso-haize-42]

use deia::net::{Mode, DEFAULT_PORT, MAX_PLAYERS};
use deia::server::{Server, ServerConfig};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn usage() -> ! {
    println!(
        "Servidor dedicado de Eginbeharraren deia\n\n\
         Opciones:\n  \
         --nombre TEXTO     Nombre que verán los jugadores\n  \
         --puerto N         Puerto UDP (por defecto {DEFAULT_PORT})\n  \
         --max N            Jugadores máximos (2-{MAX_PLAYERS}, por defecto 12)\n  \
         --modos LISTA      Rotación de modos: dm, tdm, sd, ctf, hq, zombis (por defecto tdm)\n  \
         --mapas LISTA      Mapas en rotación: carentan, granja, tunez, sainte-mere,\n                     stalingrado, brecourt, borgona, baranain, pamplona,\n                     rostov, alamein, leningrado, villers, rin (por defecto carentan)\n  \
         --limite N         Límite de puntuación (sustituye al del modo)\n  \
         --tiempo MIN       Límite de tiempo en minutos\n  \
         --bots N           Rellenar con bots hasta N jugadores (por defecto 0)\n  \
         --nivel-bots N     0 novatos, 1 regulares, 2 veteranos, 3 élite\n  \
         --aliados NACIÓN   eeuu, britanicos o rusos (por defecto eeuu)\n  \
         --armas TIPO       clasicas (una corta y una larga), todas, pistolas, subfusiles,\n                     fusiles, francotirador, escopetas o ametralladoras\n  \
         --armas-de QUIÉN   propias (las de tu ejército) o cualquiera\n  \
         --artilleria QUÉ   ninguna, efecto (solo se ve y se oye) o dano (por defecto dano)\n  \
         --lluvia SI        «no» para que nunca llueva\n  \
         --codigo CÓDIGO    Usar siempre este código (tres palabras y un número) en vez de uno nuevo\n\n\
         Para jugar por internet basta con pasar el código que sale al arrancar."
    );
    std::process::exit(0)
}

fn main() {
    let mut cfg = ServerConfig { log: true, mortar: 2, radio: true, weather: true, ..Default::default() };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut code = deia::tunel::new_code();
    let mut i = 0;
    let val = |i: usize| -> String {
        args.get(i + 1).cloned().unwrap_or_else(|| {
            eprintln!("Falta el valor de {}", args[i]);
            std::process::exit(2)
        })
    };
    while i < args.len() {
        match args[i].as_str() {
            "--nombre" | "--name" => cfg.name = val(i),
            "--puerto" | "--port" => cfg.port = val(i).parse().unwrap_or(DEFAULT_PORT),
            "--max" => cfg.max_players = val(i).parse().unwrap_or(12),
            "--modos" | "--modes" => {
                cfg.modes = val(i).split(',').filter_map(Mode::parse).collect();
                if cfg.modes.is_empty() {
                    eprintln!("Ningún modo válido. Usa dm, tdm, sd, ctf, hq o zombis.");
                    std::process::exit(2);
                }
            }
            "--mapas" => {
                cfg.maps = val(i)
                    .split(',')
                    .map(|m| match m.trim() {
                        "carentan" => 0,
                        "granja" => deia::world::FARM,
                        "tunez" => deia::world::TUNIS,
                        "sainte-mere" => deia::world::MERE,
                        "stalingrado" => deia::world::STATION,
                        "brecourt" => deia::world::BRECOURT,
                        "borgona" => deia::world::BURGUNDY,
                        "baranain" => deia::world::LAKE,
                        "pamplona" => deia::world::PAMPLONA,
                        "rostov" => deia::world::ROSTOV,
                        "alamein" => deia::world::ALAMEIN,
                        "leningrado" => deia::world::LENINGRAD,
                        "villers" => deia::world::VILLERS,
                        "rin" => deia::world::RHINE,
                        _ => {
                            eprintln!("Mapa desconocido: usa carentan, granja, tunez, sainte-mere, stalingrado, brecourt, borgona, baranain, pamplona, rostov, alamein, leningrado, villers o rin");
                            std::process::exit(2)
                        }
                    })
                    .collect()
            }
            "--limite" => cfg.score_limit = val(i).parse().ok(),
            "--tiempo" => cfg.time_limit_min = val(i).parse().ok(),
            "--bots" => cfg.bots = val(i).parse().unwrap_or(0),
            "--nivel-bots" => cfg.bot_skill = deia::server::bot_skill_of(val(i).parse().unwrap_or(1)),
            "--aliados" => {
                cfg.allied_nation = deia::sim::parse_nation(&val(i)).unwrap_or_else(|| {
                    eprintln!("Nación desconocida: usa eeuu, britanicos o rusos");
                    std::process::exit(2)
                })
            }
            "--armas" => {
                let k = deia::sim::arms::SHORT.iter().position(|n| *n == val(i)).unwrap_or_else(|| {
                    eprintln!("Tipo de armas desconocido: usa {}", deia::sim::arms::SHORT.join(", "));
                    std::process::exit(2)
                });
                cfg.arms = cfg.arms & deia::sim::arms::ANY_ARMY | k as u8;
            }
            "--armas-de" => {
                cfg.arms = cfg.arms % deia::sim::arms::ANY_ARMY
                    | match val(i).as_str() {
                        "propias" => 0,
                        "cualquiera" => deia::sim::arms::ANY_ARMY,
                        _ => {
                            eprintln!("Usa --armas-de propias o --armas-de cualquiera");
                            std::process::exit(2)
                        }
                    }
            }
            "--artilleria" => {
                (cfg.mortar, cfg.radio) = match val(i).as_str() {
                    "ninguna" => (0, false),
                    "efecto" => (1, false),
                    "dano" | "daño" => (2, true),
                    _ => {
                        eprintln!("Usa --artilleria ninguna, efecto o dano");
                        std::process::exit(2)
                    }
                }
            }
            "--lluvia" => cfg.weather = val(i) != "no",
            "--codigo" => {
                code = deia::tunel::parse_code(&val(i)).unwrap_or_else(|| {
                    eprintln!("Código no válido: tres palabras de la lista del juego y dos cifras, como mendi-itsaso-haize-42");
                    std::process::exit(2)
                })
            }
            "-h" | "--help" | "--ayuda" => usage(),
            other => {
                eprintln!("Opción desconocida: {other} (usa --ayuda)");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    if !args.iter().any(|a| a == "--mapas") {
        // Sin mapas pedidos, el primero propio que haya
        cfg.scene = deia::model::own_maps().into_iter().next().map(|m| (m.file, m.scale));
    }
    let server = match Server::bind(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("No se pudo abrir el puerto: {e}");
            std::process::exit(1);
        }
    };
    let tunnel = deia::tunel::Tunnel::host(server.local_port(), code);
    println!("Código para entrar por internet: {}", tunnel.code);
    println!("Escribe «gente» para ver quién hay, «expulsar NOMBRE» para echar a alguien, y Ctrl+C para cerrar.");
    let live = server.live.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let people = live.people.lock().unwrap().clone();
            let (order, who) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            match order.to_lowercase().as_str() {
                "" => {}
                "gente" if people.is_empty() => println!("No hay nadie."),
                "gente" => people.iter().for_each(|p| println!("  {}", p.1)),
                "expulsar" => match people.iter().find(|p| p.1.to_lowercase() == who.trim().to_lowercase()) {
                    Some(p) => *live.choice.lock().unwrap() = Some(deia::server::Choice::Kick(p.0)),
                    None => println!("No hay nadie que se llame «{}».", who.trim()),
                },
                _ => println!("Órdenes: gente, expulsar NOMBRE"),
            }
        }
    });
    server.run(Arc::new(AtomicBool::new(false)));
}
