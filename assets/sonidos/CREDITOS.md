# De dónde salen los sonidos

Todas las grabaciones son **CC0 1.0** (dominio público): se pueden usar, cambiar y
publicar sin pagar ni pedir permiso. Aun así, gracias a quienes las hicieron.
`tools/sonidos.py` las corta y las prepara (toma, segundo y ajustes de cada una).

| Sonidos | Grabación | De |
|---|---|---|
| `tiro_*`, `lejos_*`, cerrojos, cargadores, peines, correderas, tambor, seco, balas | [The Free Firearm Sound Library](https://opengameart.org/content/the-free-firearm-sound-library) ([copia en GitHub](https://github.com/buddingmonkey/FreeFirearmsSFXLibrary)) | Ben Jaszczak, Brian Nelson, Kevin Heras, Matthew Nanney |
| `zombi_*` | [Zombies Sound Pack](https://opengameart.org/content/zombies-sound-pack) | artisticdude |
| `jadeo_*`, `debil_*` | [Breathing Tired](https://opengameart.org/content/breathing-tired) | mikeask |
| `quejido_*`, `grito_*` | [Grunts of male death and pain](https://opengameart.org/content/grunts-of-male-death-and-pain) | thebardofblasphemy |
| `culatazo_*`, `impacto_*` (el golpe) | [37 hits/punches](https://opengameart.org/content/37-hitspunches) | Independent.nu (subido por qubodup) |
| `anda_*`, `corre_*` (suela) | [Fantozzi's Footsteps](https://opengameart.org/content/fantozzis-footsteps-grasssand-stone) | qubodup |
| Botas, ropa, correaje, madera y casquillos | [RPG Audio](https://kenney.nl/assets/rpg-audio) e [Impact Sounds](https://kenney.nl/assets/impact-sounds) | Kenney |

Armas grabadas de verdad en su versión de la época: M1911, Mosin-Nagant, PPSh-41,
Winchester M12, Springfield M1917 y Arisaka del .30-06. Las demás usan la grabación
del arma más parecida en cartucho y mecanismo, con el tono ajustado:

| En el juego | Grabada |
|---|---|
| Garand, Springfield, Kar98k, Gewehr 43, BAR, MG42 | Springfield M1917 y Arisaka (.30-06) |
| Lee-Enfield, SVT-40, DP-28, Vickers, Maxim, Browning | Mosin-Nagant (7,62×54) |
| M1 Carbine, Bren | SKS (7,62×39) |
| StG 44, FG 42 | AK-47 (7,62×39) |
| Thompson, M3 | M1911 (.45) |
| MP40, Sten | Carl Gustav M45 (9 mm) |
| PPS-43, Tokarev | PPSh-41 (7,62×25) |
| Luger, P38 | Walther PPQ (9 mm) |
| Webley, Nagant | S&W 642 (.38) |

Siguen sintetizados (`src/sfx.rs`): cohetes, explosiones, el «ping» del Garand, silbidos
de bala, latido, avisos y ambiente. El himno lo compone `tools/musica.py`,
y la percusión de la intro, `tools/intro.py`, con esas mismas grabaciones y golpes sintetizados.
