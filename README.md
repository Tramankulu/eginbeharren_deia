# Eginbeharraren deia

Shooter **multijugador en línea** de la Segunda Guerra Mundial, escrito en Rust e inspirado en
los clásicos de 2005. Aliados contra Eje en Normandía, Túnez y Stalingrado.

- **Windows y Ubuntu**, con instaladores de doble clic.
- **Catorce mapas**: Carentan, de calles y casas; la granja, de campos abiertos entre setos; Túnez, de
  callejones y azoteas; Sainte-Mère-Église, con la plaza y su iglesia al amanecer; la estación de
  Stalingrado, nevada y llena de vagones; la batería de Brécourt, de trincheras y cañones; un
  pueblo de Borgoña, con viñas y bodega; el lago de Barañáin; el casco viejo de Pamplona; el puerto helado de Rostov; el desierto de
  El Alamein; los patios de Leningrado; la calle mayor de Villers-Bocage y un pueblo a orillas del Rin. Quien aloja puede jugar en uno suyo hecho en Blender: el juego se lo manda a los demás.
- **Seis modos**: Todos contra todos, Por equipos, Buscar y destruir, Captura la bandera, Cuartel General y Zombis.
- **Como en los viejos tiempos**: cualquiera crea partida desde el menú o lanza un servidor
  dedicado; los demás entran con un código o la ven aparecer sola en la red local.

**¿Quieres ayudar, o usas una IA para programar?** Empieza por [AGENTS.md](AGENTS.md) y
[CONTRIBUTING.md](CONTRIBUTING.md); lo que falta está en [docs/pendiente.md](docs/pendiente.md).

## Requisitos

| | Mínimo | Recomendado |
|---|---|---|
| **Sistema** | Windows 10 u 11 de 64 bits, o Ubuntu 22.04 o posterior de 64 bits | Lo mismo |
| **Procesador** | Dos núcleos, Intel o AMD | Cuatro núcleos, sobre todo para crear partidas con muchos bots |
| **Memoria** | 4 GB | 8 GB |
| **Gráfica** | Cualquiera con OpenGL 3.3, también la integrada en el procesador | Una dedicada, con 2 GB |
| **Pantalla** | 1280 × 720 | 1920 × 1080 |
| **Disco** | 200 MB, más los vídeos que se guarden | Lo mismo |
| **Para jugar por internet** | Una conexión normal; quien crea la partida, 2 Mb/s de subida | Por cable |

Teclado y ratón; el mando, el micrófono y los auriculares son opcionales. No hace falta instalar nada más.
Son orientativos: están calculados con lo que ocupa y gasta el juego, y falta medirlos en más equipos. Si el tuyo va justo, el juego baja solo la calidad de imagen,
y en *Ajustes › Imagen* se puede bajar a mano.

## Aspecto

![Tejados de Carentan](docs/capturas/tejados.jpg)

Ilustración de tebeo: contorno de tinta, sol de tarde con sombras nítidas y texturas que
parecen pintadas a mano. **Carentan** es la pelea de cerca: la calle mayor con sus fachadas de piedra
y contraventanas azules, el canal con tres puentes, la plaza y la iglesia con su torre
gótica, casas en las que se entra (en tres se sube al primer piso), ruinas y escombros por
los que se trepa, incendios y cazas que cruzan el cielo.

![La granja](docs/capturas/granja.jpg)

**La granja** es para fusiles y miras: setos altos con pasos, trigales en los que se esconde quien
se tumba (también de los bots), corral con casa, establo y un granero con altillo, una casa en
ruinas y un tanque quemado. Quien crea la partida elige uno de los mapas o todos al azar, y al acabar cada partida elige el mapa y el modo de la siguiente.

![Túnez](docs/capturas/tunez.jpg)

**Túnez** se pelea a dos alturas: por los callejones del zoco y por las azoteas, unidas con pasarelas.
En medio hay una vivienda excavada con dos túneles que salen detrás de cada bando; a los lados, la
mezquita y un ksar de graneros abovedados. El pueblo y su plano son inventados.

![Sainte-Mère-Église](docs/capturas/sainte-mere.jpg)

**Sainte-Mère-Église**, al amanecer del 6 de junio: la iglesia ocupa el centro de la plaza y corta la
vista, así que se pelea rodeándola o por dentro de la nave. Hay un paracaídas en la torre, una casa
ardiendo, y planeadores y paracaídas caídos en los prados de las salidas. El sitio es real; el plano es nuestro.

![Estación de Stalingrado](docs/capturas/stalingrado.jpg)

En la **estación de Stalingrado** nieva. Cuatro vías con trenes parten el mapa en dos, y se cruzan por
el paso subterráneo, por las dos pasarelas, entre los topes o por dentro de los vagones abiertos. Al sur
está el vestíbulo en ruinas y al norte el taller. Los Aliados son siempre soviéticos. Plano nuestro.

![Batería de Brécourt](docs/capturas/brecourt.jpg)

En la **batería de Brécourt** una trinchera en zigzag cruza el mapa de lado a lado y une cuatro obuses.
Dentro se pelea a un metro; fuera, a través de los prados. De pie asoma la cabeza y en cuclillas no se ve
a nadie. Al norte está la casa solariega; al sur, una granja bombardeada. El plano es nuestro.

![Borgoña](docs/capturas/borgona.jpg)

**Borgoña** es otoño: una plaza con mercado de madera, casas con tejados de rombos esmaltados y, debajo,
una bodega con cuatro salidas. A los lados, viñas por las que se rodea agachado. El pueblo es inventado.

![Lago de Barañáin](docs/capturas/baranain.jpg)

El **lago de Barañáin** está medido sobre una foto aérea y vestido con fotos a pie de calle, en primavera: las
calas, la isla con su sauce, el mirador blanco, el adoquín en zigzag, el estanque entre álamos, las redes de
trepar, la tirolina, los troncos, la fuente verde, el skate tras su valla de barrotes, los montículos y los
adosados con sus jardines. Se cruza con el agua por la rodilla, y la orilla cubre a quien se agacha dentro.
Está encogido para jugar. La escultura es nuestra (un eguzkilore): la del parque tiene autor.

![Pamplona](docs/capturas/pamplona.jpg)

El **casco viejo de Pamplona** está en sanfermines. El encierro es la espina del mapa: Santo Domingo, la plaza
Consistorial, Mercaderes, la curva y la Estafeta, larga y estrecha, hasta la plaza de toros. Para no correrla de
frente están el zaguán del Ayuntamiento, la nave de San Cernin y los porches de la plaza del Castillo, con su
quiosco. Las calles se cruzan como en la ciudad, con el norte en su sitio; las medidas están encogidas.

![Puerto de Rostov](docs/capturas/rostov.jpg)

En el **puerto de Rostov** la dársena está helada y tiene un carguero atrapado en medio. Se cruza por los dos
puentes, por las pasarelas y la cubierta del barco o andando por el hielo, entre barcas presas. En los muelles hay
grúas, vagones y naves de ladrillo; desde la azotea del puente de mando se domina todo. Los Aliados son soviéticos.

![El Alamein](docs/capturas/alamein.jpg)

**El Alamein** es el más abierto: un apeadero blanco con su vía, dos líneas de trincheras con ramales y salidas,
fortines, campamentos y dunas a las que se sube. Para fusiles y miras. En Zombis no hay casas: solo se busca munición.

![Leningrado](docs/capturas/leningrado.jpg)

En **Leningrado** es otoño: una avenida con tranvías parados, por dentro de los que se pasa, y a los lados manzanas de
fachadas de color con patios que se comunican por las casas, los callejones y dos refugios bajo tierra. El más cerrado.

![Villers-Bocage](docs/capturas/villers.jpg)

En **Villers-Bocage** una columna de tanques quemados corta la calle mayor, de punta a punta del mapa. Por ella se
tira de lejos; por detrás se rodea, entre manzanos y setos a un lado y corrales con tapias al otro.

![Pueblo del Rin](docs/capturas/rin.jpg)

El **pueblo del Rin** tiene casas de entramado de madera, plaza con fuente y muralla con torres, y viñas al otro lado de
la puerta. Por el río se vadea junto a la orilla, entre barcazas y al pie de un puente volado. El pueblo es inventado.

Los planos de los cinco son nuestros: no siguen los de ningún otro juego.

Los soldados salen de las láminas dibujadas de `tools/laminas/`: `tools/laminas.py` mide en ellas la
silueta (de frente, de perfil y de espaldas), le da volumen y la viste con el propio dibujo, y
`tools/figuras.py` añade cabeza, casco y manos y lo junta todo. Las armas y las manos en primera persona
son volúmenes hechos con código (`tools/arsenal.py`, `tools/manos.py`; se exportan con `tools/exporta.py`). No hay modelos de terceros:
`tools/texturas.py` pinta las texturas y el cielo
y `src/pueblo.rs` levanta el mapa (`src/world.rs`, `src/granja.rs`, `src/tunez.rs`, `src/sainte_mere.rs`, `src/estacion.rs`, `src/brecourt.rs`, `src/borgona.rs`, `src/lago.rs`, `src/pamplona.rs`, `src/rostov.rs`, `src/alamein.rs`, `src/leningrado.rs`, `src/villers.rs`, `src/rin.rs`, con piezas comunes en `src/piezas.rs` y su dibujo en `src/pueblo/atrezo.rs`). La tinta se puede quitar en
*Ajustes › Imagen › Contorno de tinta*. Si el equipo va por debajo de 40 imágenes por segundo, el
juego baja solo la calidad de la imagen.

### Modelos de artista

Para llegar al aspecto de las ilustraciones de referencia (`docs/referencias/`), el juego
carga **modelos glTF con texturas pintadas a mano**: soldados animados, armas en primera
persona, objetos y un escenario completo hecho en Blender (Carentan), con las colisiones y
los puntos de reaparición marcados por el nombre de los objetos. Se dibujan con sombreado de
anime (luz y sombra en dos tonos, con el borde nítido) y contorno de tinta. Lo que falte se
sigue dibujando como siempre. Qué hay que encargar o comprar y cómo prepararlo:
**[docs/modelos.md](docs/modelos.md)**. Los mapas propios se eligen en «Crear partida», al final de la fila de mapas.

### Capturas

| | |
|---|---|
| ![En primera persona](docs/capturas/primera-persona.jpg) | ![Recargando el Garand](docs/capturas/recarga.jpg) |
| ![Apuntando](docs/capturas/apuntando.jpg) | ![Soldados de tres ejércitos](docs/capturas/soldados.jpg) |
| ![De rodillas, tumbados y de pie](docs/capturas/posturas.jpg) | ![Elegir equipo](docs/capturas/equipamiento.jpg) |
| ![La repetición de tu caída](docs/capturas/repeticion.jpg) | ![Calle mayor](docs/capturas/calle-mayor.jpg) |
| ![El mercado](docs/capturas/mercado.jpg) | ![La bodega](docs/capturas/bodega.jpg) |
| ![En la trinchera](docs/capturas/trinchera.jpg) | ![Un obús en su pozo](docs/capturas/obus.jpg) |
| ![Sobre los trenes](docs/capturas/pasarela.jpg) | ![El vestíbulo](docs/capturas/vestibulo.jpg) |
| ![La plaza](docs/capturas/plaza.jpg) | ![La iglesia desde la plaza](docs/capturas/iglesia-plaza.jpg) |
| ![La mezquita](docs/capturas/mezquita.jpg) | ![El ksar](docs/capturas/ksar.jpg) |
| ![El corral de la granja](docs/capturas/corral.jpg) | ![El trigal](docs/capturas/trigal.jpg) |
| ![La iglesia](docs/capturas/iglesia.jpg) | |

## Instalar

Descarga el instalador de tu sistema desde la página **Releases** del repositorio:

| Sistema | Archivo | Notas |
|---|---|---|
| Windows | `EginbeharrarenDeia-…-Windows-Instalador.exe` | Crea accesos en el menú Inicio y el escritorio, y abre el cortafuegos para poder alojar partidas. También hay un `.zip` portable. |
| Ubuntu | `eginbeharraren-deia_…_amd64.deb` | Doble clic abre el Centro de aplicaciones; tras instalar, aparece en el menú de aplicaciones. Desde terminal: `sudo apt install ./eginbeharraren-deia_…_amd64.deb`. |

**Actualizar:** desde la 0.8.1, el menú principal avisa cuando hay una versión nueva y el botón
*Eguneratu / Actualizar* la descarga e instala (en Ubuntu pide la contraseña en una ventana; en
Windows, permiso para instalar) y el juego se reinicia solo. La versión instalada aparece abajo a la derecha del menú.
En Ubuntu, el Centro de aplicaciones no siempre sustituye un `.deb` que ya está instalado; para
pasar a mano a una versión nueva, en una terminal desde la carpeta de descargas:
`sudo apt install ./eginbeharraren-deia_…_amd64.deb`.

**Desinstalar en Ubuntu:** el juego aparece en el Centro de aplicaciones entre las instaladas
(*Gestionar*) y se quita desde ahí, o con `sudo apt remove eginbeharraren-deia`. En Windows, desde
*Configuración › Aplicaciones*.

Windows puede mostrar el aviso de SmartScreen porque el instalador no está firmado:
pulsa *Más información › Ejecutar de todas formas*.

## Jugar

**En la misma red (casa, LAN party):** uno pulsa *Crear partida* y los demás entran en
*Unirse a una partida*, donde aparece automáticamente.

**Por internet:** quien aloja (en Windows o en Ubuntu) pulsa *Crear partida* › *Generar código* y ve un **código**, como
`mendi-itsaso-haize-42`. Los demás lo escriben en *Unirse a una partida* y pueden empezar
aunque quien aloja todavía no haya entrado. No hay que saber qué es
una IP ni tocar el router. La conexión va cifrada de extremo a extremo; quien tenga el código puede
entrar mientras la partida siga abierta, así que dáselo solo a tus amigos. También se puede entrar
con `IP:puerto` si se abre el puerto UDP 28960.

**Servidor dedicado** (un PC o VPS siempre encendido, sin ventana):

```
eginbeharraren-deia-server --nombre "Mi servidor" --max 20 --modos tdm,hq,sd,ctf --bots 12 --aliados britanicos
```

| Opción | Significado |
|---|---|
| `--nombre` | Nombre que ven los jugadores |
| `--puerto` | Puerto UDP (por defecto 28960) |
| `--max` | Jugadores máximos (2–20) |
| `--mapas` | Rotación: `carentan`, `granja`, `tunez`, `sainte-mere`, `stalingrado`, `brecourt`, `borgona`, `baranain`, `pamplona`, `rostov`, `alamein`, `leningrado`, `villers`, `rin` |
| `--modos` | Rotación: `dm`, `tdm`, `sd`, `ctf`, `hq`, `zombis` |
| `--limite` | Límite de puntuación (sustituye al del modo) |
| `--tiempo` | Límite de tiempo en minutos |
| `--bots` | Rellenar con bots hasta ese número de jugadores (ceden su sitio a los humanos) |
| `--nivel-bots` | 0 novatos, 1 regulares, 2 veteranos, 3 élite |
| `--aliados` | Nación aliada: `eeuu`, `britanicos` o `rusos` (el Eje siempre es Alemania) |
| `--armas` | Qué se puede llevar: `clasicas` (una corta y una larga), `todas`, `pistolas`, `subfusiles`, `fusiles`, `francotirador`, `escopetas` o `ametralladoras` |
| `--armas-de` | `propias` (las de tu ejército) o `cualquiera` |
| `--artilleria` | Morteros sobre el mapa: `ninguna`, `efecto` (se ven y se oyen, no hieren) o `dano` (de serie) |
| `--lluvia` | `no` para que nunca llueva |

Con el servidor en marcha, en su ventana se puede escribir `gente` (quién hay) y `expulsar NOMBRE`.

En Windows hay un acceso «Servidor dedicado de Eginbeharraren deia» en el menú Inicio (edita
`servidor-dedicado.bat` para cambiar opciones). En Ubuntu, `eginbeharraren-deia-server` en una terminal.

### Modos

| Modo | Reglas |
|---|---|
| Todos contra todos | Gana el primero en llegar a 30 bajas (10 min). |
| Por equipos | Aliados contra Eje, 75 bajas (15 min). |
| Buscar y destruir | Rondas sin reaparición, 2 min 30 s. Los atacantes colocan la bomba (mantener F, 5 s) en el objetivo A o B; los defensores la desactivan (7 s) antes de 45 s. También se gana eliminando al otro equipo. Cambio de papeles a las 3 rondas; gana quien llegue a 4. Los caídos ven la ronda desde un compañero. |
| Captura la bandera | Roba la bandera enemiga y llévala a tu base con la tuya en casa. Si muere el portador, cae; un compañero la devuelve tocándola o vuelve sola en 30 s. 5 capturas (15 min). |
| Cuartel General | Aparece una radio en algún punto del pueblo. El primer equipo que se queda 8 s a su lado la toma y suma un punto cada 2 s; el enemigo la destruye quedándose 8 s sin defensores cerca. A los 90 s se traslada. Quien tiene el cuartel tarda más en reaparecer. 150 puntos (15 min). |
| Zombis | Cooperativo: todos contra oleadas de zombis cada vez más numerosos y duros; algunos acaban corriendo, pero esprintando se les deja atrás. Desde la segunda los hay que se arrastran, desde la cuarta los hay enormes y lentos, y cada décima trae un gigante. Quien cae vuelve en la siguiente oleada; si caen todos, se acaba. Jugando solo reapareces enseguida y la oleada sigue por donde iba; se gana al superar la décima. |

Con bots, la partida espera a que quien la crea elija sus armas.
Empieza cuando hay al menos dos jugadores (uno por equipo en los modos por equipos),
o en cuanto entras si hay bots; mientras tanto se juega en calentamiento. Al acabar se ve la
**mejor jugada** con los ojos de quien la hizo, sale el marcador final y **se vota entre todos** la siguiente partida, de tres propuestas.
Si nadie vota, se salta al azar a otro de los mapas y modos marcados al crearla (en el servidor dedicado, al siguiente de la rotación). Quien la aloja, y nadie más, puede cambiar de mapa y modo en plena partida:
**Esc › Mapa y modo**. A quien moleste lo echa con **Esc › Expulsar**,
y no puede volver a entrar. En un servidor dedicado, ese mismo botón es un voto: sale quien junte los de más de la mitad de los demás
(y al menos dos). Jugando solo, los menús paran la partida. Caben hasta 20 jugadores.

### Bots

Al crear partida se elige cuántos bots rellenan los huecos y su nivel. Se mueven por el mapa,
buscan cobertura cuando están heridos o recargando, flanquean, lanzan granadas a quien se esconde,
huyen de las granadas y avanzan en escuadras de tres. Con **X** les pides a los tres más cercanos que te
sigan, y con **X** otra vez los dejas ir. Avisan solo de lo útil («¡Granada! ¡A cubierto!», «¡Flanqueo por la
derecha!») y solo si los tienes cerca. Juegan los objetivos de cada modo (bomba, banderas, cuartel) y dejan su sitio
cuando entra una persona.

### Naciones, clases y armas

El Eje es siempre Alemania; los Aliados pueden ser estadounidenses, británicos o soviéticos
(se elige al crear la partida), cada uno con su uniforme, su casco y sus armas. Al entrar en la partida, antes de aparecer, eliges (y luego con la tecla **L** cuando quieras) ejército, un arma corta (subfusil o escopeta), una larga de ese
ejército, y ventaja. La pistola te la pone el juego y sale sola cuando las otras dos se quedan sin balas. El soldado sale al lado, sobre una peana giratoria: saluda al elegir ejército, recarga y encara cada arma que coges y se cuelga las demás. Si aún no has combatido desde que apareciste, el cambio es inmediato.

| Clase | Estados Unidos | Reino Unido | Unión Soviética | Alemania |
|---|---|---|---|---|
| Fusilero | M1 Garand · M1903 Springfield · M1 Carbine | Lee-Enfield | Mosin-Nagant · SVT-40 | Kar98k · Gewehr 43 |
| Asalto | Thompson · M3 Grease Gun | Sten · Sten Mk V | PPSh-41 · PPS-43 | MP40 · StG 44 |
| Apoyo | BAR | Bren | DP-28 | FG 42 |
| Francotirador | Springfield con mira | Lee-Enfield con mira | Mosin-Nagant con mira | Kar98k con mira |
| Pistola | Colt M1911 | Webley | Tokarev TT-33 · Nagant M1895 | Luger P08 · Walther P38 |
| Escopeta | Winchester M1897 | Winchester M1897 | Winchester M1897 | Winchester M1897 |
| Lanzacohetes | Bazooka M1 | PIAT | Panzerfaust | Panzerschreck |
| Ametralladora montada | M1919 Browning | Vickers | Maxim | MG42 |

**Ametralladoras montadas:** en los nidos tras los sacos terreros de cada bando. Acércate y pulsa
**F** para usarla (y otra vez F o salta para soltarla): cubre media vuelta (180°)
hacia delante, no se acaba la munición pero el cañón se recalienta si disparas demasiado seguido. Con
**R** la levantas para llevártela: se anda despacio, sin disparar ni correr, y con **F** se fija donde
estés, sobre un parapeto, un alféizar o en el suelo. Si caes con ella, ahí se queda. Los bots también las usan: rodéalos o ciégalos con humo. En los escenarios de
Blender se colocan con objetos llamados `AMETRALLADORA_ALIADOS` o `AMETRALLADORA_EJE`.

**Armas en el suelo:** quien cae deja el arma que llevaba en la mano con su munición, y una
cartuchera que da un cargador para cada una de tus armas al pasar por encima. Pasando
por encima de un arma igual a una de las tuyas coges su munición; con **F** cambias la tuya del
mismo tipo (corta o larga) por la del suelo.

**Regla de armas:** al crear la partida se elige **qué armas valen**: una corta y una larga, como siempre; todas,
en cualquiera de los dos huecos; o solo pistolas, subfusiles, fusiles, francotirador, escopetas o ametralladoras. Y
**de qué ejército**: del tuyo o de cualquiera. Si tu ejército no tiene ninguna de ese tipo, valen las de los demás. La
cumplen también los bots y lo que se coge del suelo.

**Zombis, tapiar y buscar:** antes de cada oleada hay 20 segundos. Junto a una puerta o una ventana, mantén **F** para
clavar tablones (cuatro por hueco). Cortan el paso, pero entre ellos se ve y se dispara. Los zombis los arrancan de uno en
uno, y por las ventanas abiertas saltan. Cada casa tiene hasta cuatro entradas; las demás ventanas están condenadas. Para salir de donde
te has encerrado, a culatazos. La **munición está escondida**, sobre todo dentro de las casas: arriba pone cuántas
cajas quedan por encontrar, y cada una da dos cargadores por arma y una granada. En Túnez y en El Alamein, que no tienen casas así, solo se busca.

**Granadas:** cada nación tiene la suya (Mk 2, Mills, RG-42 y la de mango alemana), y todos llevan
además una **granada de humo** (tecla **H**) que tapa la vista durante 24 s, también a los bots.
**Carga explosiva** (tecla **3**): una por vida, tarda cinco segundos y pega mucho más que una granada. Para tanques
con gente detrás, puertas tapiadas o un grupo de zombis. Las cajas de munición la reponen.
**Culatazo** con **V** (o el botón central del ratón): mata de un golpe a quemarropa.

**Artillería:** de vez en cuando caen **morteros**; se oyen silbar antes. Hieren, pero no matan a quien está sano.
Quien crea la partida elige que hagan daño, que solo se vean o que no haya. En el mapa aparece además una **radio de
artillería**: quien la coge mira con los **prismáticos** (tecla **5**, valen siempre), dispara y ahí caen los proyectiles.

**Tiempo:** puede empezar a llover y escampar, con niebla, relámpagos y truenos. Con lluvia se ve menos, y los bots
también. En el desierto no llueve; en Stalingrado y en Rostov nieva. Se puede apagar al crear la partida.

**Aviones:** pasan en formación cada poco y la antiaérea les tira. A veces derriba a uno, que cae ardiendo y se estrella
fuera del mapa; la columna de humo se queda un rato. Es solo decorado: no hiere a nadie.

**El cuerpo:** al aparecer hay **cuatro segundos de protección**, que se pierden al moverse o disparar. Caer desde alto hace
daño. Un tiro en la cabeza hace saltar el casco, y alguna vez (una por vida) el casco lo para; contra un francotirador o
una escopeta, nunca. Quien lleva dos minutos y medio sin tocar nada recibe un aviso, y a los tres minutos deja el sitio.

Cada arma tiene su cadencia, su daño y su retroceso (vertical y lateral). Con la mira
telescópica el pulso se mueve: agáchate o aguanta la respiración con **Shift**.

**Ventajas:** Granadero (una granada más), Pulmones de acero (corres el doble), Cartucheras
(+50 % de munición), Manos rápidas (recargas un 30 % antes), Pulso firme y Piel dura (−20 % de
daño de bala). Como en CoD2, no hay rangos ni desbloqueos: todo está disponible desde el principio.

**Sin barra de salud**, como en CoD2: al recibir daño la pantalla se tiñe de sangre, se
emborrona y oyes el corazón; si te cubres unos segundos te recuperas. Un arco rojo señala de dónde
viene cada disparo y un aspa en el centro avisa de que has dado a alguien (roja si ha caído). Las granadas que caen
cerca aparecen señaladas y se pueden **devolver con F**. Al morir, la cámara se separa de tu
cuerpo y enseguida ves **la repetición**: tus últimos segundos con los ojos de quien te ha dado, que se saltan con
Espacio. Con **F9** se vuelve a ver desde el principio y se guarda en **vídeo**. Los disparos y explosiones suenan a izquierda o
derecha según de dónde vengan.

### Amigos

En *Amigos*, en el menú principal o en la pausa, se ve quién tiene el juego abierto, si está jugando y a qué. Cuando uno se pone a jugar sale un
aviso, y desde ahí se le escribe o **se le invita a la partida**: entra con un clic. Solo llega mientras los dos tienen el juego abierto.

Para hacerse amigos, uno crea un código y el otro lo escribe; vale para una persona y diez minutos. No hay cuentas ni un servidor del juego: los dos
ordenadores hablan entre sí, **cifrado de extremo a extremo**, por el mismo camino que las partidas con código. Cada jugador se identifica con una
clave que no sale de su equipo (`amigos.clave`, en la carpeta de ajustes), y a quien no está en la lista no se le contesta. Como en cualquier conexión
directa, un amigo puede llegar a saber tu dirección IP. Se deja de ver a alguien con *Quitar*, y a todos desmarcando «Que mis amigos vean cuándo juego».

### Hablar

Mantén **B** para hablar con quien juega contigo; en *Ajustes › Sonido* se puede dejar el micrófono siempre abierto
(con auriculares) o quitar las voces. **En las partidas por equipos, mientras se juega, solo te oye tu equipo**; antes de
empezar y al acabar, todos. A la izquierda sale quién está hablando, y con *Esc › Voces* se silencia a quien se quiera.
El micrófono no se abre hasta que se habla por primera vez, y se cierra al salir de la partida.

La voz va **cifrada**, también en la red local, con claves nuevas en cada conexión. La reparte el servidor, que no se la manda a quien
no debe oírla; por eso el equipo de quien aloja la partida sí la tiene descifrada al pasar. En los vídeos no se graba.

### Vídeos

Con **F9**, mientras se ve la repetición de tu caída o, al acabar la partida, la mejor jugada, se guarda en un **MP4** (720p, con
sonido) en tu carpeta de vídeos, dentro de «Eginbeharraren deia». Se abre en cualquier ordenador o móvil. Solo lleva la acción y su rótulo.

### Entrenamiento

*Entrenamiento*, en el menú principal, abre una partida a solas contra bots novatos en el modo que
elijas. No puedes morir, la munición no se acaba y puedes llevar cualquier arma de cualquier
ejército: con **N** se pasa a la siguiente y con **L** se eligen de la lista.

### Mando

Si hay un mando enchufado se puede jugar con él; **el teclado y el ratón siguen valiendo igual**, y se pasa de uno a otro sin tocar nada. En los menús, la
palanca mueve una flecha, la cruceta salta de botón en botón, A elige y B vuelve. Qué hace cada botón, la sensibilidad y cómo quitarlo está en
*Ajustes › Mando*. En Ubuntu valen los que reconoce el sistema; en Windows, los de Xbox y compatibles y los de PlayStation. Para escribir (chat, códigos) hace falta
el teclado.

### Controles

Son las de serie; se cambian en *Ajustes → Teclas*.

| Tecla | Acción |
|---|---|
| WASD | Moverse |
| Ratón | Mirar · clic izquierdo dispara · clic derecho apunta con la mira |
| R | Recargar (la escopeta y el Nagant, cartucho a cartucho: disparar la interrumpe) |
| 1 / 2 | Arma corta / larga (la pistola sale sola, sin balas en las otras dos) |
| Q o rueda | Cambiar entre las dos |
| X | «¡Seguidme!»: los bots cercanos de tu equipo te siguen; otra vez, y siguen por su cuenta |
| G | Granada |
| F | Devolver una granada · mantener: colocar / desactivar bomba, o tapiar (Zombis) |
| L | Equipamiento: ejército, arma corta, arma larga y ventaja |
| V, E o botón central | Culatazo |
| H o 4 | Granada de humo |
| 3 o K | Carga explosiva |
| 5 o P | Prismáticos (con la radio, disparar pide artillería) |
| F junto a un nido | Usar / soltar la ametralladora montada |
| R usándola | Levantarla para llevarla a otro sitio (F la fija) |
| Shift con la mira telescópica | Aguantar la respiración |
| C o Ctrl | Agacharse · Espacio salta · Shift corre |
| Z | Tumbarse: eres un blanco más pequeño y disparas con más pulso, pero solo puedes reptar |
| Tab | Marcador |
| T / Y | Chat a todos / a tu equipo |
| B | Hablar (mantener) |
| F9 | Guardar la repetición o la mejor jugada en vídeo |
| M | Cambiar de equipo |
| Esc | Menú (sensibilidad, desconectar) |

Los *Ajustes* van en seis pestañas y se abren también en plena partida, con *Esc*:
- **Juego:** idioma, sensibilidad (y otra al apuntar), nombre, y si apuntar, agacharse y correr van manteniendo la tecla o con una pulsación.
- **Imagen:** pantalla completa (F11), calidad (automática, alta, media o baja), campo de visión, contorno, colores para
  daltónicos, letra grande, y color y tamaño de la mira.
- **Sonido:** efectos, música, y cómo se habla y a qué volumen.
- **Teclas:** si se elige una que ya se usaba, se intercambian y el juego avisa.
- **Mando:** usarlo o no, su sensibilidad y para qué sirve cada botón.
- **Registro:** apagado de serie. Encendido, apunta cada diez segundos en `registro.txt` cómo va el juego (fluidez, gráfica, conexión, voz, mando) para averiguar
  un fallo. No lleva nombres, mensajes, direcciones ni códigos. Los errores graves se apuntan siempre.

*Jugar ya*, en el menú principal, repite lo último que se jugó.

Si el arma que llevas se queda sin balas (cargador y reserva), se saca sola la otra.

### Idiomas

El juego arranca en **euskera**. En *Ezarpenak › Jokoa › Hizkuntza* se puede cambiar a castellano,
inglés, francés, alemán, ruso, catalán, gallego, valenciano o bretón.
Los avisos del servidor y de los bots se traducen en cada ordenador, así que
cada jugador los lee en su idioma aunque compartan partida.

Las traducciones están en `assets/idiomas/textos.txt`: una línea por frase, con el castellano en
la primera columna. Se pueden corregir o completar editando ese archivo (se incluye en el
ejecutable al compilar). Las de bretón, sobre todo, conviene que las revise alguien que lo hable.

## Cómo se generan los instaladores

Los compila GitHub gratis en sus máquinas Windows y Ubuntu (flujo
`.github/workflows/instaladores.yml`):

1. Sube el número de `version` en `Cargo.toml` y llévalo a `main`.
2. En *Actions › Instaladores › Run workflow*, lánzalo (o publica una etiqueta `v…`).
3. En unos 10 minutos aparecen en la pestaña **Releases** y el juego avisa a quien ya lo tiene.

El flujo `pruebas.yml` pasa las pruebas en Windows y Ubuntu en cada *pull request*.

## Compilar desde el código

```
cargo run --release                       # el juego
cargo run --release --bin eginbeharraren-deia-server # el servidor dedicado
cargo test --release                      # todas las pruebas
```

Para revisar los gráficos sin jugar: `DEIA_CAPTURA=capturas cargo run --release` abre una
partida local con bots, coloca la cámara en varios sitios y guarda imágenes en esa carpeta.
Con `DEIA_BANCO=5` además, mide cuánto tarda cada vista (la mejor de cinco) y sale.
Hay más herramientas en `tools/revisa/` (ver [AGENTS.md](AGENTS.md)).

En Ubuntu hacen falta antes: `sudo apt install pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev`.

## Cómo funciona la red

- **Servidor autoritativo** a 60 ticks/s sobre UDP; envía 30 instantáneas por segundo.
- **Solo viaja lo que cambia**: cada instantánea va como diferencia con la última que el jugador
  confirmó, y los comandos igual. Con 16 en la partida son unos 5 kB/s de bajada y 2,5 de subida por
  jugador (`tests/ancho.rs`). Los mapas propios se mandan comprimidos.
- **Predicción en el cliente**: tu movimiento se simula al instante con el mismo código que usa
  el servidor y se reconcilia en cuanto llega su respuesta, así que no notas el ping al moverte.
- **Interpolación** de los demás jugadores 67 ms en el pasado, para que se muevan suaves.
- **Compensación de lag**: al disparar, el servidor rebobina a los demás hasta el instante que tú
  veías. Acertar donde ves es acertar.
- Eventos fiables (bajas, chat, avisos) sobre UDP con confirmación; comandos redundantes contra
  pérdidas de paquetes; límite de comandos por tick contra trampas de velocidad.

`tests/red.rs` levanta un servidor real y varios clientes por UDP en 127.0.0.1. Juega partidas
completas con bots (por equipos, todos contra todos y buscar y destruir) y prueba capturas de
bandera, colocación, desactivación y explosión de la bomba. También comprueba la predicción, el chat,
las desconexiones, el servidor lleno y la compensación de lag. Con un objetivo en movimiento
acierta 8 de 8 disparos con compensación, frente a 2 de 8 sin ella.

## Estructura

| Archivo | Contenido |
|---|---|
| `src/main.rs` | El juego: menús, entrada, dibujado, HUD, sonido (macroquad) |
| `src/bin/eginbeharraren-deia-server.rs` | Servidor dedicado |
| `src/server.rs` | Servidor: conexiones, modos, reapariciones, compensación de lag |
| `src/server/guerra.rs` | Morteros, radio, carga, caídas, casco, protección, tiempo y ausentes |
| `src/cielo.rs` | Lluvia, antiaéreos, aviones derribados y cascos que saltan |
| `src/amigos.rs` | Amigos: quién está, mensajes e invitaciones, cifrado y sin servidor |
| `src/panel_amigos.rs` | La pantalla de amigos y sus avisos |
| `src/mando.rs` | Mando de consola (Ubuntu y Windows) |
| `src/registro.rs` | Registro para averiguar fallos |
| `src/voz.rs` | Hablar: micrófono, compresión, cifrado y mezcla |
| `src/video.rs` | Guardar repeticiones en MP4 |
| `src/client.rs` | Cliente: conexión, predicción, interpolación, búsqueda en red local |
| `src/net.rs` | Protocolo binario y mensajes |
| `src/sim.rs` | Simulación compartida: movimiento, armas, granadas |
| `src/world.rs` | Mapa, colisiones, rayos, navegación |
| `src/bots.rs` | Inteligencia de los bots: percepción, cobertura, flanqueo, granadas, objetivos y zombis |
| `src/model.rs` | Cargador glTF 2.0 (mallas, texturas, esqueletos, animaciones) y catálogo de modelos |
| `src/arte.rs` | Modelos de artista en el juego: sombreado de anime, contorno, soldados, armas, escenario |
| `src/pueblo.rs` | Geometría del mapa: fachadas, tejados, iglesia, puentes, árboles, suelo |
| `src/figura.rs` | Soldados y armas, en primera y tercera persona |
| `src/geo.rs` | Piezas geométricas básicas y objetos sueltos |
| `src/render.rs` | Texturas, escenario en la tarjeta gráfica y mapa de sombras |
| `src/shader.rs` | Sombreadores: materiales, luz, humo, agua y contorno de tinta |
| `src/armas.rs` | Las armas: piezas móviles, recarga, casquillos |
| `src/grabado.rs` | Sonidos reales: disparos, cerrojos, recargas, pasos, respiración y zombis (`assets/sonidos/CREDITOS.md`) |
| `src/sfx.rs` | Sonidos sintetizados: explosiones, ambiente, avisos |
| `src/config.rs` | Ajustes guardados |
| `src/ajustes.rs` | Pantalla de ajustes, con sus pestañas |
| `assets/mapas.jpg` | Fotos de los mapas para el menú, de tres en tres y en el orden de `MAPS` |
| `src/update.rs` | Aviso de versión nueva y actualización desde el menú |
| `src/lang.rs` | Traducción de la interfaz (tabla en `assets/idiomas/textos.txt`) |
| `tools/` | Programas (Python) que generan `assets/texturas/`, `assets/figuras/`, `assets/sonidos/` y el icono |
| `assets/fonts/` | Tipografías Lora y Outfit (licencia SIL OFL) y DejaVu Sans para el cirílico (licencia incluida) |
| `tools/revisa/` | Para mirar armas, soldados y pantallas sin jugar |
| `packaging/` | Instaladores de cada sistema |

### Música

El himno del menú es una composición original (`tools/musica.py`). Está grabado con el banco de
sonidos FluidR3 GM, © 2000-2002, 2008 Frank Wen, de licencia MIT.

La intro, que se salta con Intro, es una percusión original tocada con los tiros y las explosiones del
juego (`tools/intro.py`); las imágenes las dibuja el propio juego al compás (`src/intro.rs`).

## Licencia

**Gratis para todo lo que no sea ganar dinero**: jugar, copiarlo, compartirlo, estudiarlo y cambiarlo, con la
licencia [PolyForm Noncommercial 1.0.0](LICENSE). Vale también para centros de enseñanza, asociaciones sin
ánimo de lucro y administraciones públicas.

**Los vídeos y directos también son gratis, aunque ganen dinero**: puedes publicar partidas en YouTube, Twitch o
donde quieras y cobrar por publicidad, suscripciones, donativos o patrocinios, sin pedir permiso.

**Para sacarle rendimiento económico al juego en sí** (venderlo, cobrar por jugar o por servidores, ponerle publicidad, usarlo en un
producto o servicio de pago…) hace falta antes un acuerdo de pago con el autor. Para pedirlo, abre una
[*issue*](https://github.com/Tramankulu/eginbeharren_deia/issues/new) y se concreta en privado.

Este resumen es orientativo; lo que vale es el texto de [LICENSE](LICENSE). Las piezas de otros conservan la suya:
las tipografías (`assets/fonts/`), los sonidos de dominio público (`assets/sonidos/CREDITOS.md`), el banco FluidR3
del himno y las bibliotecas de Rust que se indican en `Cargo.toml`.

*In English: free for any noncommercial use under PolyForm Noncommercial 1.0.0; videos and streams
may be monetised; any other commercial use requires a paid licence from the author. Open an issue to ask for one.*
