# Guía para quien contribuye (personas o IA)

Shooter multijugador de la Segunda Guerra Mundial en Rust (macroquad), solo para
**Windows y Ubuntu**, inspirado en Call of Duty 2 y con aspecto de lámina de anime.
Qué hace el juego y qué hay en cada archivo: [README.md](README.md). Lo que falta:
[docs/pendiente.md](docs/pendiente.md). Cómo mandar cambios: [CONTRIBUTING.md](CONTRIBUTING.md).

## Órdenes

```
sudo apt install pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev   # Ubuntu
cargo build --release
cargo test --release            # unos 8 min; tiene que pasar entero
pip install -r tools/requirements.txt   # solo para tocar dibujos, armas o sonidos
```

Usa siempre `--release`: sin optimizar, las pruebas con bots no llegan a tiempo.

## Lo que el dueño ha decidido (no lo cambies sin preguntar)

- **Nada de simbología nazi**: ni esvásticas, ni runas de las SS, ni el águila. Tampoco en
  texturas, carteles o ejemplos, aunque salga en una lámina de referencia.
- El idioma de serie es el **euskera**. Hay diez en total.
- Sin barra de salud, sin rangos ni desbloqueos.
- Solo **Windows y Ubuntu**: la versión para Mac se probó y se descartó.
- Antes de aparecer se eligen ejército y **dos armas**: corta y larga, salvo que quien crea la partida ponga otra regla (`sim::arms`), y en la partida se rota entre las dos. La **pistola** la pone el juego y no se puede elegir: sale sola cuando las otras dos se quedan sin balas (en el entrenamiento sí se pueden probar todas). Quien crea una partida con bots no empieza sin elegir.
- Todo lo que se incluya tiene que ser **libre**: hecho aquí o de dominio público (CC0). Se apunta de
  dónde sale (`assets/sonidos/CREDITOS.md`). Nada extraído de otros juegos.
- **Licencia:** gratis para uso no comercial; quien gane dinero con el juego paga, salvo con vídeos y
  directos, que son libres ([LICENSE](LICENSE)). No
  metas nada GPL ni «no comercial» de terceros: impediría vender esas licencias.
- El aspecto lo marcan `docs/referencias/` y `tools/laminas/`: formas redondeadas y suaves,
  sombra en dos tonos, contorno de tinta. El modelo es el dibujo a mano de las películas de Studio Ghibli,
  en **forma y color** (volúmenes blandos, pintura de gouache, tonos naturales), sin copiar sus personajes ni escenas.
- Los **mapas** se parecen a las 42 láminas del dueño en `docs/referencias/mapas/` (`MM_V.jpg`: mapa y vista):
  cielo azul acuarela con cúmulos crema de borde neto y panza malva; sol cálido y sombra clara y con color, nunca gris
  oscura; piedra a piedra, cada una de su tono, con la junta parda fina; línea de tinta fina en todo; copas redondas a
  ramilletes, amarillas al sol y verde azulado a la sombra; el sol cae a manchas bajo los árboles. Solo Sainte-Mère atardece.
- La **voz** va cifrada y el servidor solo la manda a quien puede oírla (`Server::hears`): por equipos y jugando, a los suyos. No se graba en los vídeos.
- **Amigos** (`src/amigos.rs`): sin cuentas ni servidor, cifrado de extremo a extremo. A quien no está en la lista no se le lee nada, y nada de lo que manda un amigo se hace sin que el jugador lo pulse.
- El **mando** es una posibilidad: el teclado y el ratón tienen que funcionar igual con él y sin él. En los menús se pregunta con `mando::hover` y las funciones de `mando.rs`, no con las de macroquad.
- El **registro** está apagado de serie y nunca lleva nombres, mensajes, direcciones ni códigos.
- Las partidas por internet van cifradas (`src/tunel.rs`). No añadas nada que abra puertos o mande datos sin cifrar.

## Reglas del código

- Comentarios, commits y textos en **castellano**; nombres del código en inglés en `src/` y en
  castellano en `tools/`. Los comentarios explican el porqué, no lo que ya se lee.
- **Textos que ve el jugador:** se escriben en castellano en el código y se traducen en
  `assets/idiomas/textos.txt`, una fila con todos los idiomas. `tests/idiomas.rs` lo comprueba.
- **Red:** si cambias lo que se escribe o se lee en `src/net.rs`, sube `PROTOCOL`. Todo lo que llega
  de la red puede venir mal: se lee con `?` y nunca con `unwrap`.
- **Lo que no cambia no ocupa:** la instantánea viaja como diferencia con otra anterior (`write_delta`).
  En `Snapshot::body` pon delante lo de tamaño fijo y redondea lo que no necesite todos los bits;
  `tests/ancho.rs` falla si engorda.
- **Mapas del anfitrión** (`src/mapas.rs`): llegan de un desconocido. Lo que lea un `.glb` tiene límites
  y no puede abrir otros archivos; `tests/modelos.rs` lo ataca con archivos rotos.
- **El servidor manda:** daño, munición y aciertos se deciden en `src/server.rs`. El cliente solo
  predice su movimiento, con el mismo `sim::step`.
- **Avisos al jugador** (aciertos, impactos, chat…) son `Ev`. Con la partida llena no caben en la
  instantánea y van en paquetes aparte (`event_packets`); no los metas en otro sitio.
- Sin dependencias nuevas si se resuelve con unas líneas o con lo que ya hay.
- Cada arreglo lleva una prueba que falle sin él.

## Dibujos, armas y sonidos

Son **archivos generados**: no edites a mano `assets/figuras/*.bin`, `soldados.jpg` ni
`materiales.png`. Cambia el programa y vuelve a generarlos:

| Para cambiar | Edita | Ejecuta |
|---|---|---|
| Forma de un arma | `tools/arsenal.py` (medidas en cm; y = 0 es la línea de mira) | `python3 tools/exporta.py` |
| Manos (también las de los soldados), su pintura y mangas | `tools/manos.py` | `python3 tools/exporta.py` |
| Materiales de las armas | `MAT` en `tools/volumen.py` | `python3 tools/exporta.py` |
| Cabezas, cascos, botas | `tools/figuras.py`; las tres caras de cada ejército, en `CARAS` | `python3 tools/figuras.py` |
| Una lámina | `tools/laminas/` | `python3 tools/amplia.py PESOS.pth LÁMINA` y después `tools/figuras.py` |
| Cuerpos y ropa | `tools/laminas.py` y `tools/laminas/` | `python3 tools/figuras.py` |
| Calles, cielo, hojas y suelos | `tools/texturas.py`, `src/pueblo.rs` | `python3 tools/texturas.py` |
| Luz, sombra, tinta, agua, humo y calima de los mapas | `src/shader.rs` | compilar |
| Copas de los árboles | `tree()` en `src/pueblo.rs` (ramilletes que miran a la cámara: `Geo::sprig`) | compilar |
| Un mapa | `village()` en `src/world.rs`, `src/granja.rs`, `src/tunez.rs`, `src/sainte_mere.rs`, `src/estacion.rs`, `src/brecourt.rs`, `src/borgona.rs`, `src/lago.rs`, `src/pamplona.rs`, `src/rostov.rs`, `src/alamein.rs`, `src/leningrado.rs`, `src/villers.rs` o `src/rin.rs` (piezas comunes: `src/piezas.rs`; su dibujo: `src/pueblo/atrezo.rs`); uno nuevo se añade a `MAPS` | compilar; `DEIA_MAPA=1` en las capturas |
| Sonidos grabados | `tools/sonidos.py` (hacen falta las grabaciones originales); lo fuerte que suena cada uno, en `FUERZA` | `python3 tools/sonidos.py CARPETA` |
| La intro: ritmo / escenas | `COMPASES` en `tools/intro.py` / `src/intro.rs` | `python3 tools/intro.py`; `DEIA_INTRO=intro.mp4` graba las imágenes, sin sonido |
| Foto de un mapa en el menú | `assets/mapas.jpg`, celdas de 480 × 270 en el orden de `MAPS` | compilar |
| Movimiento de cerrojo y recarga | `motion()` en `src/armas.rs` | compilar |
| Dónde se ve el arma | `viewmodel()` en `src/figura.rs` | compilar |

### Mirar antes de dar algo por bueno

Un cambio visual que no se ha mirado no está hecho. Sin pantalla también se puede:

```
python3 tools/revisa/previo.py armas "M1 Garand"     # segundos, sin compilar
python3 tools/revisa/previo.py manos "M1 Garand"
python3 tools/revisa/previo.py cabezas grito
DEIA_MUNECO="Thompson,Kar98k,0" DEIA_CAPTURA=fotos …   # el soldado del equipamiento de cerca (0: su saludo); DEIA_ZOOM=2.3
tools/revisa/capturas.sh fotos 3                      # el juego de verdad, desde el arma 3
DEIA_RECARGA=1 tools/revisa/capturas.sh fotos 3 200   # la recarga paso a paso
python3 tools/revisa/juega.py fotos …                 # con ratón y teclado simulados
DEIA_PAISAJES=1 DEIA_CAPTURA=fotos …                  # todos los mapas a 1920 × 1080, sin soldados: para compararlos con las ilustraciones
python3 tools/revisa/pares.py fotos hojas             # con esas capturas: cada lámina de los mapas al lado del juego
DEIA_LOCAL=1 …                                        # amigos entre dos juegos de este equipo (cada uno con su XDG_CONFIG_HOME)
DEIA_GUERRA=1 …                                       # al servidor: diluvia, y morteros, radio y cascazos enseguida y al lado; al juego: cae un avión en cada vuelo
DEIA_MANDO=tubería …                                  # un mando de mentira: avisos de 8 octetos como los de /dev/input/js0
```

Revisa cada arma en la cadera, apuntando (la mira tiene que quedar libre) y recargando, y compárala
con las láminas. Sin tarjeta gráfica el juego va a unos 5 fps: eso no mide su rendimiento.

## Publicar una versión

La publica quien lleva el repositorio: subir `version` en `Cargo.toml`, llevarlo a `main` y lanzar
el flujo **Instaladores**. Los jugadores reciben el aviso al abrir el juego, así que en `main` solo
entra lo que pasa las pruebas.
