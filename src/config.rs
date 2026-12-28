//! Ajustes del jugador guardados en un archivo de texto sencillo.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub sensitivity: f32,
    pub invert: bool,
    pub volume: f32,
    /// Volumen de la música y del ambiente (aparte de los efectos)
    pub music: f32,
    /// Hablar con los demás: 0 nunca (ni se les oye), 1 pulsando la tecla, 2 con el micrófono abierto
    pub voice: u8,
    pub voice_volume: f32,
    pub fov: f32,
    /// Filtro de pintura sobre la imagen (se puede quitar en equipos lentos).
    pub paint: bool,
    /// Escalón de imagen: 0 automático, 1 alto, 2 medio, 3 bajo
    pub quality: u8,
    pub fullscreen: bool,
    /// Sensibilidad mientras se apunta, respecto a la normal
    pub aim_sensitivity: f32,
    /// Con una pulsación (si no, mientras se mantenga la tecla)
    pub aim_press: bool,
    pub crouch_press: bool,
    pub sprint_press: bool,
    /// Colores de equipo para daltónicos
    pub safe_colors: bool,
    pub big_letters: bool,
    /// Color y tamaño de la mira
    pub sight: u8,
    pub sight_size: f32,
    /// Lo último que se jugó: «partida», «entreno:modo» o «unir:código»
    pub last_play: String,
    pub last_address: String,
    pub host_name: String,
    pub host_port: u16,
    pub host_max: u8,
    /// Modos de la rotación al crear partida (identificadores cortos).
    pub host_modes: Vec<String>,
    /// Bots al crear partida (se rellena hasta este número de jugadores)
    pub host_bots: u8,
    /// Nivel de los bots: 0 novato, 1 regular, 2 veterano, 3 élite
    pub host_bot_skill: u8,
    /// Nación de los Aliados al crear partida (ver `sim::nation`)
    pub host_nation: u8,
    /// Qué armas se pueden llevar en ella (ver `sim::arms`)
    pub host_arms: u8,
    /// Artillería: 0 ninguna, 1 solo se ve y se oye, 2 con daño y con la radio para pedirla
    pub host_shells: u8,
    /// Que llueva y escampe
    pub host_weather: bool,
    /// Mapa al crear partida o entrenar (ver `world::MAPS`); el siguiente al último, todos
    pub host_map: u8,
    /// Mapas entre los que se salta al azar en la partida que se aloja
    pub host_maps: Vec<u8>,
    /// Mapa propio elegido, por su nombre (vacío: ninguno)
    pub host_scene: String,
    /// Experiencia acumulada (rango)
    /// Equipamiento: arma corta, arma larga, pistola y ventaja
    pub guns: [u8; 3],
    pub perk: u8,
    /// Último ejército elegido (255 = ninguno todavía)
    pub army: u8,
    /// Idioma de la interfaz (ver `lang::LANGS`); por defecto, euskera
    pub lang: String,
    /// Teclas cambiadas: acción y tecla (ver `teclas.rs`)
    pub keys: Vec<(String, String)>,
    /// Usar el mando, si hay uno
    pub pad: bool,
    pub pad_sensitivity: f32,
    /// Que los amigos vean cuándo se juega y puedan escribir (ver `amigos.rs`)
    pub friends: bool,
    /// Llevar un registro para averiguar fallos
    pub log: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: "Soldado".into(),
            sensitivity: 2.2,
            invert: false,
            volume: 0.8,
            music: 0.5,
            voice: 1,
            voice_volume: 1.0,
            fov: 70.0,
            paint: true,
            quality: 0,
            fullscreen: false,
            aim_sensitivity: 1.0,
            aim_press: false,
            crouch_press: true,
            sprint_press: false,
            safe_colors: false,
            big_letters: false,
            sight: 0,
            sight_size: 1.0,
            last_play: String::new(),
            last_address: String::new(),
            host_name: "Partida de Eginbeharraren deia".into(),
            host_port: crate::net::DEFAULT_PORT,
            host_max: 12,
            host_modes: vec!["tdm".into()],
            host_bots: 8,
            host_bot_skill: 1,
            host_nation: 0,
            host_arms: 0,
            host_shells: 2,
            host_weather: true,
            host_map: 0,
            host_maps: vec![0],
            host_scene: String::new(),
            guns: [255; 3],
            perk: 0,
            army: 255,
            lang: crate::lang::DEFAULT.into(),
            keys: Vec::new(),
            pad: true,
            pad_sensitivity: 1.0,
            friends: true,
            log: false,
        }
    }
}

/// Carpeta de configuración según el sistema operativo.
pub fn config_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "windows") {
        env("APPDATA").map(|p| p.join("EginbeharrarenDeia"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config"))).map(|p| p.join("eginbeharraren-deia"))
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        config_dir().map(|d| d.join("ajustes.txt"))
    }

    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "nombre" => s.name = crate::net::clean_name(v, 20),
                "sensibilidad" => s.sensitivity = v.parse().unwrap_or(s.sensitivity),
                "invertir" => s.invert = v == "si",
                "volumen" => s.volume = v.parse().unwrap_or(s.volume),
                "campo_vision" => s.fov = v.parse().unwrap_or(s.fov),
                "pintura" => s.paint = v != "no",
                "calidad" => s.quality = v.parse().unwrap_or(0).min(3),
                "pantalla_completa" => s.fullscreen = v == "si",
                "sensibilidad_apuntar" => s.aim_sensitivity = v.parse().unwrap_or(1.0),
                "apuntar_pulsando" => s.aim_press = v == "si",
                "agacharse_pulsando" => s.crouch_press = v != "no",
                "correr_pulsando" => s.sprint_press = v == "si",
                "daltonicos" => s.safe_colors = v == "si",
                "letra_grande" => s.big_letters = v == "si",
                "mira_color" => s.sight = v.parse().unwrap_or(0).min(4),
                "mira_tamano" => s.sight_size = v.parse().unwrap_or(1.0),
                "ultima_partida" => s.last_play = v.to_string(),
                "ultima_direccion" => s.last_address = v.to_string(),
                "servidor_nombre" => s.host_name = crate::net::clean_name(v, 32),
                "servidor_puerto" => s.host_port = v.parse().unwrap_or(s.host_port),
                "servidor_max" => s.host_max = v.parse().unwrap_or(s.host_max),
                "servidor_modos" => {
                    let m: Vec<String> = v
                        .split(',')
                        .filter(|x| crate::net::Mode::parse(x).is_some())
                        .map(|x| x.trim().to_lowercase())
                        .collect();
                    if !m.is_empty() {
                        s.host_modes = m;
                    }
                }
                "servidor_bots" => s.host_bots = v.parse().unwrap_or(s.host_bots),
                "servidor_nivel_bots" => s.host_bot_skill = v.parse().unwrap_or(s.host_bot_skill),
                "servidor_mapa" => {
                    s.host_map = v.parse().unwrap_or(0);
                    // Antes solo se podía uno, o todos
                    let n = crate::world::MAPS.len() as u8;
                    s.host_maps = if s.host_map < n { vec![s.host_map] } else { (0..n).collect() };
                }
                "servidor_mapas" => s.host_maps = v.split(',').filter_map(|m| m.trim().parse().ok()).filter(|&m| (m as usize) < crate::world::MAPS.len()).collect(),
                "servidor_mapa_propio" => s.host_scene = v.to_string(),
                "servidor_aliados" => s.host_nation = crate::sim::parse_nation(v).unwrap_or(0),
                "servidor_armas" => s.host_arms = v.parse().ok().filter(|a| a % crate::sim::arms::ANY_ARMY < crate::sim::arms::COUNT && *a < 2 * crate::sim::arms::ANY_ARMY).unwrap_or(0),
                "mando" => s.pad = v != "no",
                "sensibilidad_mando" => s.pad_sensitivity = v.parse::<f32>().unwrap_or(1.0).clamp(0.3, 2.5),
                "amigos" => s.friends = v != "no",
                "registro" => s.log = v == "si",
                "servidor_artilleria" => s.host_shells = v.parse::<u8>().unwrap_or(2).min(2),
                "servidor_tiempo" => s.host_weather = v != "no",
                "musica" => s.music = v.parse::<f32>().unwrap_or(0.5).clamp(0.0, 1.0),
                "voz" => s.voice = v.parse::<u8>().unwrap_or(1).min(2),
                "volumen_voz" => s.voice_volume = v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 2.0),
                "arma_corta" => s.guns[0] = v.parse().unwrap_or(255),
                "arma_larga" => s.guns[1] = v.parse().unwrap_or(255),
                "ventaja" => s.perk = v.parse().unwrap_or(0),
                "ejercito" => s.army = crate::sim::parse_nation(v).unwrap_or(255),
                "idioma" if crate::lang::LANGS.iter().any(|l| l.0 == v) => s.lang = v.to_string(),
                k => {
                    if let Some(a) = k.strip_prefix("tecla_") {
                        s.keys.push((a.to_string(), v.to_string()));
                    }
                }
            }
        }
        s.host_bots = s.host_bots.min(crate::net::MAX_PLAYERS as u8 - 1);
        s.host_bot_skill = s.host_bot_skill.min(3);
        s.host_map = s.host_map.min(crate::world::MAPS.len() as u8 - 1);
        s.host_maps.sort();
        s.host_maps.dedup();
        if s.host_maps.is_empty() {
            s.host_maps.push(0);
        }
        s.perk = s.perk.min(crate::sim::perk::COUNT - 1);
        s.sensitivity = s.sensitivity.clamp(0.2, 10.0);
        s.aim_sensitivity = s.aim_sensitivity.clamp(0.2, 2.0);
        s.sight_size = s.sight_size.clamp(0.5, 2.0);
        s.volume = s.volume.clamp(0.0, 1.0);
        s.fov = s.fov.clamp(60.0, 90.0);
        s.host_max = s.host_max.clamp(2, crate::net::MAX_PLAYERS as u8);
        s
    }

    pub fn to_text(&self) -> String {
        let mut t = self.base_text();
        t.push_str(&format!(
            "servidor_bots={}\nservidor_nivel_bots={}\nservidor_aliados={}\nservidor_armas={}\nservidor_mapa={}\nservidor_mapas={}\nservidor_mapa_propio={}\nmusica={:.2}\nvoz={}\nvolumen_voz={:.2}\narma_corta={}\narma_larga={}\nventaja={}\nejercito={}\nidioma={}\n",
            self.host_bots,
            self.host_bot_skill,
            crate::sim::nation_short(self.host_nation),
            self.host_arms,
            self.host_map,
            self.host_maps.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(","),
            self.host_scene,
            self.music,
            self.voice,
            self.voice_volume,
            self.guns[0],
            self.guns[1],
            self.perk,
            crate::sim::nation_short(self.army),
            self.lang
        ));
        let yes = |b: bool| if b { "si" } else { "no" };
        t.push_str(&format!(
            "calidad={}\npantalla_completa={}\nsensibilidad_apuntar={:.2}\napuntar_pulsando={}\nagacharse_pulsando={}\ncorrer_pulsando={}\ndaltonicos={}\nletra_grande={}\nmira_color={}\nmira_tamano={:.1}\nultima_partida={}\nmando={}\nsensibilidad_mando={:.2}\namigos={}\nregistro={}\nservidor_artilleria={}\nservidor_tiempo={}\n",
            self.quality,
            yes(self.fullscreen),
            self.aim_sensitivity,
            yes(self.aim_press),
            yes(self.crouch_press),
            yes(self.sprint_press),
            yes(self.safe_colors),
            yes(self.big_letters),
            self.sight,
            self.sight_size,
            self.last_play,
            yes(self.pad),
            self.pad_sensitivity,
            yes(self.friends),
            yes(self.log),
            self.host_shells,
            yes(self.host_weather)
        ));
        for (a, k) in &self.keys {
            t.push_str(&format!("tecla_{a}={k}\n"));
        }
        t
    }

    fn base_text(&self) -> String {
        format!(
            "nombre={}\nsensibilidad={:.2}\ninvertir={}\nvolumen={:.2}\ncampo_vision={:.0}\npintura={}\nultima_direccion={}\nservidor_nombre={}\nservidor_puerto={}\nservidor_max={}\nservidor_modos={}\n",
            self.name,
            self.sensitivity,
            if self.invert { "si" } else { "no" },
            self.volume,
            self.fov,
            if self.paint { "si" } else { "no" },
            self.last_address,
            self.host_name,
            self.host_port,
            self.host_max,
            self.host_modes.join(","),
        )
    }

    pub fn load() -> Settings {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Settings::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, self.to_text());
        }
    }
}
