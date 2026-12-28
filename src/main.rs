//! Eginbeharraren deia — shooter multijugador en línea de la Segunda Guerra Mundial.
//! Este archivo es la capa gráfica (macroquad): menús, entrada, dibujado, HUD y audio.
//! La red, la simulación y el servidor viven en la biblioteca `eginbeharraren-deia`.

#![windows_subsystem = "windows"]

mod arte;
mod render;
mod ajustes;
mod cielo;
mod intro;
mod mando;
mod panel_amigos;
mod registro;
mod teclas;

use deia::video::{Film, Note, Source};
use deia::client::{resolve, FrameInput, LanScanner, LocalFx, NetClient, Status};
use deia::config::Settings;
use deia::lang;
use deia::armas;
use deia::grabado::{self, Pieza};
use deia::figura::{self, SoldierLook, ViewParams};
use deia::geo::{self, Geo, Vtx};
use deia::math::{lerp, v3, Rng, V3};
use deia::net::*;
use deia::server::{spawn_listen_server, Choice, Live, ServerConfig, SITE_RADIUS};
use deia::sfx;
use deia::shader;
use deia::tunel::{State as TunnelState, Tunnel};
use mando::{is_key_pressed, is_mouse_button_down, is_mouse_button_pressed, mouse_position, Place};
use teclas::{Action, Keys, ACTIONS};
use deia::model::OwnMap;
use deia::sim::{arms, choices, gun, slot_of, zkind, TRAINING_GUNS, mounted_gun, MOUNT_RANGE, NO_TURRET, nation, nation_name, perk, perk_info, team_name, GunKind, Loadout, GUNS, MAX_HEALTH, stance, STAND_EYE};
use deia::world::{Aabb, World, PLANKS};
use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound};
use macroquad::miniquad::{BlendState, BlendValue, Equation};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const CREAM: Color = Color::new(0.95, 0.9, 0.78, 1.0);
const DIM: Color = Color::new(0.85, 0.82, 0.72, 0.85);
const GOLD: Color = Color::new(1.0, 0.82, 0.45, 1.0);

/// Lo que dura en pantalla el aspa de «le he dado»
const HIT_TIME: f32 = 0.45;

/// Campo de visión de los prismáticos, en grados
const GLASS_FOV: f32 = 13.0;

const TITLE: &str = "Eginbeharraren deia";

/// Si el juego ya está abierto, enseña su ventana y termina: un doble clic de
/// más no abre dos. El sistema suelta el cerrojo solo, aunque el juego falle.
fn only_one() {
    let Some(dir) = deia::config::config_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    // Sin permiso para escribir ahí, mejor jugar que no poder abrirlo
    let Ok(file) = std::fs::File::create(dir.join("abierto.lock")) else { return };
    if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        #[cfg(windows)]
        show_window();
        std::process::exit(0);
    }
    // El cerrojo dura lo que dure el programa
    std::mem::forget(file);
}

/// Trae al frente la ventana del juego que ya está abierto.
#[cfg(windows)]
fn show_window() {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn IsIconic(w: *mut c_void) -> i32;
        fn ShowWindow(w: *mut c_void, cmd: i32) -> i32;
        fn SetForegroundWindow(w: *mut c_void) -> i32;
    }
    const SW_RESTORE: i32 = 9;
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    // SAFETY: el título acaba en cero y la ventana se comprueba antes de usarla
    unsafe {
        let w = FindWindowW(std::ptr::null(), title.as_ptr());
        if !w.is_null() {
            if IsIconic(w) != 0 {
                ShowWindow(w, SW_RESTORE);
            }
            SetForegroundWindow(w);
        }
    }
}

/// Icono de la ventana y de la barra de tareas.
fn window_icon() -> Option<macroquad::miniquad::conf::Icon> {
    let im = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?;
    let at = |s: u32| im.resize_exact(s, s, image::imageops::FilterType::Lanczos3).to_rgba8().into_raw();
    Some(macroquad::miniquad::conf::Icon { small: at(16).try_into().ok()?, medium: at(32).try_into().ok()?, big: at(64).try_into().ok()? })
}

fn window_conf() -> Conf {
    // Las capturas de revisión sí pueden ir a la vez que una partida
    if std::env::var_os("DEIA_CAPTURA").is_none() {
        only_one();
    }
    let big = std::env::var_os("DEIA_PAISAJES").is_some();
    Conf {
        window_title: TITLE.to_owned(),
        icon: window_icon(),
        // El mismo nombre que el .desktop: así el dock de Ubuntu le pone su icono
        platform: macroquad::miniquad::conf::Platform { linux_wm_class: "eginbeharraren-deia", ..Default::default() },
        window_width: if big { 1920 } else { 1280 },
        window_height: if big { 1080 } else { 720 },
        window_resizable: true,
        sample_count: 4,
        fullscreen: std::env::var_os("DEIA_CAPTURA").is_none() && Settings::load().fullscreen,
        ..Default::default()
    }
}

fn tv(v: V3) -> Vec3 {
    vec3(v.x, v.y, v.z)
}

fn team_color(t: u8) -> Color {
    ajustes::team_colors()[(t != 0) as usize]
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

// ----------------------------------------------------------------------
// Audio
// ----------------------------------------------------------------------

/// Un sonido en cinco posiciones, de izquierda a derecha, para oír de dónde viene.
struct Spatial([Option<Snd>; 5]);

/// Un sonido y de dónde sale, para poder rehacerlo al guardar un vídeo.
struct Snd {
    sound: Sound,
    src: Source,
    pan: f32,
}

async fn load(bytes: &[u8], src: Source, pan: f32) -> Option<Snd> {
    Some(Snd { sound: load_sound_from_bytes(bytes).await.ok()?, src, pan })
}

async fn spatial(samples: Vec<f32>) -> Spatial {
    let mut v: [Option<Snd>; 5] = [None, None, None, None, None];
    let samples = Arc::new(samples);
    for (k, pan) in [-1.0f32, -0.5, 0.0, 0.5, 1.0].into_iter().enumerate() {
        v[k] = load(&sfx::to_wav_stereo(&samples, pan), Source::Pcm(samples.clone()), pan).await;
    }
    Spatial(v)
}

async fn spatials(v: &[&[u8]]) -> Vec<Spatial> {
    let mut out = Vec::new();
    for o in v {
        out.push(spatial(grabado::muestras(o)).await);
    }
    out
}

async fn oggs(v: &[&'static [u8]]) -> Vec<Option<Snd>> {
    let mut out = Vec::new();
    for o in v {
        out.push(load(o, Source::Ogg(o), 0.0).await);
    }
    out
}

const INTRO: &[u8] = include_bytes!("../assets/sonidos/intro.ogg");

struct Sounds {
    /// Disparo de cada familia (`grabado::tiro`): tres tomas de cerca, una para
    /// los demás, y el soplido de los lanzacohetes
    guns: Vec<Vec<Option<Snd>>>,
    guns_at: Vec<Spatial>,
    rocket: Option<Snd>,
    rocket_at: Spatial,
    far_rifle: Vec<Spatial>,
    far_smg: Vec<Spatial>,
    explosion: Spatial,
    incoming: Spatial,
    dive: Spatial,
    thunder: Option<Snd>,
    /// Bucle de lluvia, y a qué volumen va
    rain: Option<Snd>,
    rain_volume: f32,
    zombie: Vec<Spatial>,
    zombie_attack: Vec<Spatial>,
    zombie_death: Vec<Spatial>,
    /// Piezas del arma y equipo, en el orden de `Pieza`
    parts: Vec<Option<Snd>>,
    breath: Vec<Option<Snd>>,
    weak: Vec<Option<Snd>>,
    claw: Option<Snd>,
    heartbeat: Option<Snd>,
    walk: Vec<Option<Snd>>,
    run: Vec<Option<Snd>>,
    walk_at: Vec<Spatial>,
    run_at: Vec<Spatial>,
    jump: Option<Snd>,
    land: Option<Snd>,
    impact: Spatial,
    whiz: Option<Snd>,
    pin: Option<Snd>,
    swing: Option<Snd>,
    bash: Vec<Spatial>,
    flesh: Vec<Spatial>,
    ouch: Vec<Option<Snd>>,
    ouch_at: Vec<Spatial>,
    death: Vec<Spatial>,
    hiss: Spatial,
    /// Bucles de fondo: ambiente de batalla (en partida) y música (en los menús)
    ambience: Option<Snd>,
    music: Option<Sound>,
    intro: Option<Snd>,
    /// Qué bucle suena: 0 ninguno, 1 música, 2 ambiente
    bg: u8,
    bg_volume: f32,
    ping: Option<Snd>,
    hurt: Option<Snd>,
    bounce: Option<Snd>,
    throw: Option<Snd>,
    whistle: Option<Snd>,
    volume: f32,
    /// Lo que va sonando mientras se graba un vídeo
    log: RefCell<Option<Vec<Note>>>,
    /// Segundo de la grabación en curso
    now: Cell<f32>,
}

async fn snd(samples: Vec<f32>) -> Option<Snd> {
    let wav = sfx::to_wav(&samples);
    load(&wav, Source::Pcm(Arc::new(samples)), 0.0).await
}

impl Sounds {
    async fn load(volume: f32) -> Sounds {
        Sounds {
            guns: {
                let mut v = Vec::new();
                for t in grabado::TIROS {
                    v.push(oggs(&t.1).await);
                }
                v
            },
            guns_at: spatials(&grabado::TIROS.iter().map(|t| t.1[1]).collect::<Vec<_>>()).await,
            rocket: snd(sfx::rocket()).await,
            rocket_at: spatial(sfx::rocket()).await,
            far_rifle: spatials(&grabado::LEJOS_FUSIL).await,
            far_smg: spatials(&grabado::LEJOS_SUBFUSIL).await,
            explosion: spatial(sfx::explosion()).await,
            incoming: spatial(sfx::incoming()).await,
            dive: spatial(sfx::dive()).await,
            thunder: snd(sfx::thunder()).await,
            rain: snd(sfx::rain()).await,
            rain_volume: 0.0,
            zombie: spatials(&grabado::ZOMBI_GIME).await,
            zombie_attack: spatials(&grabado::ZOMBI_ATACA).await,
            zombie_death: spatials(&grabado::ZOMBI_MUERE).await,
            parts: oggs(grabado::PIEZAS).await,
            breath: oggs(&grabado::JADEO).await,
            weak: oggs(&grabado::DEBIL).await,
            claw: snd(sfx::claw()).await,
            heartbeat: snd(sfx::heartbeat()).await,
            walk: oggs(&grabado::ANDA).await,
            run: oggs(&grabado::CORRE).await,
            walk_at: spatials(&grabado::ANDA[..3]).await,
            run_at: spatials(&grabado::CORRE[..3]).await,
            jump: snd(sfx::jump()).await,
            land: snd(sfx::land()).await,
            impact: spatial(sfx::impact()).await,
            whiz: snd(sfx::whiz()).await,
            pin: snd(sfx::pin()).await,
            swing: snd(sfx::swing()).await,
            bash: spatials(&grabado::CULATAZO).await,
            flesh: spatials(&grabado::IMPACTO).await,
            ouch: oggs(&grabado::QUEJIDO).await,
            ouch_at: spatials(&grabado::QUEJIDO).await,
            death: spatials(&grabado::GRITO).await,
            hiss: spatial(sfx::smoke_hiss()).await,
            ambience: snd(sfx::ambience()).await,
            // Himno original, compuesto y grabado por `tools/musica.py`
            music: load_sound_from_bytes(include_bytes!("../assets/sonidos/himno.ogg")).await.ok(),
            intro: load(INTRO, Source::Ogg(INTRO), 0.0).await,
            bg: 0,
            bg_volume: -1.0,
            ping: snd(sfx::ping()).await,
            hurt: snd(sfx::hurt()).await,
            bounce: snd(sfx::bounce()).await,
            throw: snd(sfx::throw()).await,
            whistle: snd(sfx::whistle()).await,
            volume,
            log: Default::default(),
            now: Cell::new(0.0),
        }
    }
    /// Para oír cómo queda el volumen.
    fn test(&self) {
        self.play(&self.guns[0][0], 0.6);
    }

    fn part(&self, p: Pieza, v: f32) {
        self.play(&self.parts[p as usize], v);
    }

    /// Sonido colocado en el espacio: izquierda o derecha según de dónde
    /// venga, y algo más bajo si viene de detrás.
    fn play_at(&self, s: &Spatial, v: f32, pos: V3, ear: V3, yaw: f32) {
        let d = (pos - ear).flat();
        let (pan, front) = if d.len() < 0.5 {
            (0.0, 1.0)
        } else {
            let n = d.norm();
            (n.dot(V3::right_of_yaw(yaw)), n.dot(V3::from_yaw(yaw)))
        };
        let k = ((pan + 1.0) * 2.0).round().clamp(0.0, 4.0) as usize;
        let v = v * if front < -0.3 { 0.8 } else { 1.0 };
        self.play(&s.0[k], v);
    }

    /// Cambia el bucle de fondo (0 nada, 1 música, 2 ambiente) y su volumen.
    fn background(&mut self, which: u8, volume: f32) {
        if which != self.bg {
            for s in [self.music.as_ref(), self.ambience.as_ref().map(|s| &s.sound)].into_iter().flatten() {
                stop_sound(s);
            }
            let s = match which {
                1 => self.music.as_ref(),
                2 => self.ambience.as_ref().map(|s| &s.sound),
                _ => None,
            };
            if let Some(s) = s {
                play_sound(s, PlaySoundParams { looped: true, volume });
            }
            self.bg = which;
            self.bg_volume = volume;
        } else if (volume - self.bg_volume).abs() > 0.01 {
            for s in [self.music.as_ref(), self.ambience.as_ref().map(|s| &s.sound)].into_iter().flatten() {
                set_sound_volume(s, volume);
            }
            self.bg_volume = volume;
        }
    }

    /// Volumen de la lluvia; a cero, el bucle se para.
    fn rain(&mut self, volume: f32) {
        let Some(s) = &self.rain else { return };
        if volume > 0.0 && self.rain_volume == 0.0 {
            play_sound(&s.sound, PlaySoundParams { looped: true, volume });
        } else if volume == 0.0 && self.rain_volume > 0.0 {
            stop_sound(&s.sound);
        } else if (volume - self.rain_volume).abs() > 0.01 {
            set_sound_volume(&s.sound, volume);
        } else {
            return;
        }
        self.rain_volume = volume;
    }

    /// Empieza a apuntar lo que suena, con el ambiente de fondo.
    fn start_log(&self) {
        self.now.set(0.0);
        let bed = self.ambience.as_ref().map(|s| Note { at: 0.0, src: s.src.clone(), pan: 0.0, volume: 0.2, looped: true });
        *self.log.borrow_mut() = Some(bed.into_iter().collect());
    }

    fn play(&self, s: &Option<Snd>, v: f32) {
        if let Some(s) = s {
            let volume = (v * self.volume).clamp(0.0, 1.0);
            if volume > 0.01 {
                play_sound(&s.sound, PlaySoundParams { looped: false, volume });
            }
            if let Some(log) = self.log.borrow_mut().as_mut() {
                // En el vídeo, a volumen normal aunque aquí se juegue bajito
                log.push(Note { at: self.now.get(), src: s.src.clone(), pan: s.pan, volume: v.clamp(0.0, 1.0), looped: false });
            }
        }
    }
}

// ----------------------------------------------------------------------
// Efectos visuales locales
// ----------------------------------------------------------------------

/// Vaina (o peine) que salta del arma, bota y se queda un rato en el suelo.
struct Casing {
    pos: V3,
    vel: V3,
    /// Hacia dónde mira y alrededor de qué gira
    dir: V3,
    axis: V3,
    spin: f32,
    floor: f32,
    size: (f32, f32, bool),
    /// Segundos que lleva fuera; negativo si aún no ha saltado
    t: f32,
    rebounds: u8,
}

struct Fx {
    pos: V3,
    vel: V3,
    ttl: f32,
    max: f32,
    size: f32,
    grow: f32,
    gravity: f32,
    color: [f32; 3],
    alpha: f32,
}

#[allow(clippy::too_many_arguments)]
fn spray(v: &mut Vec<Fx>, rng: &mut Rng, pos: V3, n: usize, color: [f32; 3], speed: f32, up: f32, size: f32, ttl: f32, gravity: f32, grow: f32, alpha: f32) {
    for _ in 0..n {
        if v.len() > 900 {
            return;
        }
        let t = ttl * rng.range(0.6, 1.0);
        v.push(Fx {
            pos,
            vel: rng.dir() * speed * rng.range(0.3, 1.0) + V3::UP * up * rng.range(0.4, 1.0),
            ttl: t,
            max: t,
            size: size * rng.range(0.6, 1.3),
            grow,
            gravity,
            color,
            alpha,
        });
    }
}

struct Corpse {
    id: u8,
    pos: V3,
    yaw: f32,
    side: u8,
    nation: u8,
    gun: u8,
    size: f32,
    t: f32,
    /// Ha caído sin el casco
    bare: bool,
}

struct FeedLine {
    killer: String,
    kteam: u8,
    victim: String,
    vteam: u8,
    weapon: u8,
    head: bool,
    ttl: f32,
}

struct Cam {
    eye: V3,
    fwd: V3,
    up: V3,
    fov: f32,
}

fn project(cam: &Cam, p: V3) -> Option<Vec2> {
    let (sw, sh) = (screen_width(), screen_height());
    let right = cam.fwd.cross(cam.up).norm();
    let up = right.cross(cam.fwd).norm();
    let d = p - cam.eye;
    let z = d.dot(cam.fwd);
    if z < 0.2 {
        return None;
    }
    let t = (cam.fov.to_radians() * 0.5).tan();
    let x = d.dot(right) / (z * t * (sw / sh));
    let y = d.dot(up) / (z * t);
    if x.abs() > 1.2 || y.abs() > 1.2 {
        return None;
    }
    Some(vec2(sw * 0.5 * (1.0 + x), sh * 0.5 * (1.0 - y)))
}

// ----------------------------------------------------------------------
// Dibujado 3D con el sombreador propio
// ----------------------------------------------------------------------

const MESH_MAX_V: usize = 3000;
const MESH_MAX_I: usize = 4500;

fn vertex(v: &Vtx) -> Vertex {
    // La conversión ya recorta a 0..255
    let c = |x: f32| (x * 255.0 + 0.5) as u8;
    Vertex {
        position: vec3(v.p.x, v.p.y, v.p.z),
        uv: vec2(v.ao, v.m),
        color: [c(v.c[0]), c(v.c[1]), c(v.c[2]), c(v.c[3])],
        normal: vec4(v.n.x, v.n.y, v.n.z, v.sun),
    }
}

/// Reparte la geometría en mallas que quepan en un lote de macroquad y las entrega a
/// `draw` una a una, siempre en la misma memoria: pedirla en cada cuadro costaba más.
fn each_mesh(g: &Geo, mut draw: impl FnMut(&Mesh)) {
    /// Malla, sello y sitio de cada vértice, y último sello usado
    type Scratch = (Mesh, Vec<(u32, u16)>, u32);
    thread_local!(static SCRATCH: std::cell::RefCell<Scratch> = const { std::cell::RefCell::new((Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None }, Vec::new(), 0)) });
    SCRATCH.with_borrow_mut(|(mesh, seen, stamp)| {
        if seen.len() < g.v.len() {
            seen.resize(g.v.len(), (0, 0));
        }
        *stamp += 1;
        for t in g.i.chunks(3) {
            if mesh.vertices.len() + 3 > MESH_MAX_V || mesh.indices.len() + 3 > MESH_MAX_I {
                draw(mesh);
                mesh.vertices.clear();
                mesh.indices.clear();
                *stamp += 1;
            }
            for &i in t {
                let s = &mut seen[i as usize];
                if s.0 != *stamp {
                    *s = (*stamp, mesh.vertices.len() as u16);
                    mesh.vertices.push(vertex(&g.v[i as usize]));
                }
                mesh.indices.push(s.1);
            }
        }
        if !mesh.indices.is_empty() {
            draw(mesh);
        }
        mesh.vertices.clear();
        mesh.indices.clear();
    });
}

fn draw_geo(g: &Geo) {
    each_mesh(g, draw_mesh);
}

/// Material de lo que cambia en cada cuadro. Lo opaco deja su número de pieza
/// en el alfa (para la tinta); lo transparente respeta el que hubiera.
fn load_world_material(town: &render::Town, depth_test: bool, opaque: bool) -> Material {
    use macroquad::miniquad::BlendFactor::{One, OneMinusValue, Value, Zero};
    let blend = BlendState::new(Equation::Add, Value(BlendValue::SourceAlpha), OneMinusValue(BlendValue::SourceAlpha));
    let pipeline_params = PipelineParams {
        // miniquad no compara la profundidad si no se escribe
        depth_write: depth_test,
        depth_test: if depth_test { Comparison::LessOrEqual } else { Comparison::Always },
        color_blend: (!opaque).then_some(blend),
        alpha_blend: (!opaque).then_some(BlendState::new(Equation::Add, Zero, One)),
        ..Default::default()
    };
    let m = load_material(
        ShaderSource::Glsl { vertex: shader::VERTEX, fragment: shader::FRAGMENT },
        MaterialParams {
            pipeline_params,
            uniforms: vec![
                UniformDesc::new("SunDir", UniformType::Float3),
                UniformDesc::new("CamPos", UniformType::Float3),
                UniformDesc::new("Time", UniformType::Float1),
                UniformDesc::new("Mood", UniformType::Float3),
                UniformDesc::new("SunProj", UniformType::Mat4),
            ],
            textures: render::DYNAMIC.iter().map(|&k| render::TEXTURES[k]).chain([render::SOLDIER, render::WEAPON]).map(String::from).collect(),
        },
    )
    .unwrap_or_else(|e| panic!("No se pudo compilar el sombreador: {e:?}"));
    for k in render::DYNAMIC {
        m.set_texture(render::TEXTURES[k], town.textures[k].clone());
    }
    m.set_texture(render::SOLDIER, town.soldier.clone());
    m.set_texture(render::WEAPON, town.weapon.clone());
    m.set_uniform("SunProj", town.sun_proj);
    m
}

/// ¿Está el trozo dentro del campo de visión (y a menos de `max_dist`)?
fn visible(cam: &Cam, b: &Aabb, max_dist: f32) -> bool {
    let c = b.center();
    let r = b.size().len() * 0.5;
    let v = c - cam.eye;
    let dist = v.len();
    if dist - r > max_dist {
        return false;
    }
    if dist < r {
        return true;
    }
    let z = v.dot(cam.fwd);
    if z < -r {
        return false;
    }
    let aspect = screen_width() / screen_height().max(1.0);
    let half_v = (cam.fov.to_radians() * 0.5).tan();
    let half_d = (half_v * (1.0 + aspect * aspect).sqrt()).atan();
    let lateral = (v.len_sq() - z * z).max(0.0).sqrt();
    lateral <= z * half_d.tan() + r / half_d.cos()
}

struct Renderer {
    opaque: Material,
    trans: Material,
    town: render::Town,
    /// Cuánto llueve (0 a 1): nubla el cielo y espesa la bruma
    rain: f32,
    scratch: Geo,
    /// La escena se dibuja en esta imagen; al pasarla a pantalla se traza la tinta
    scene: Option<(RenderTarget, u32, u32)>,
    /// Escalón de `render::QUALITY` y media del tiempo por cuadro
    quality: usize,
    pace: f32,
    /// Escalón elegido en los ajustes; sin él, se adapta solo
    pub fixed: Option<usize>,
    ink: Material,
    pub ink_on: bool,
    grab: Option<(Texture2D, u32, u32)>,
    /// Modelos de artista (catálogo de modelos)
    art: arte::ArtSet,
    /// Daño recibido (0..1): emborrona y quita color a la imagen
    pub hurt: f32,
    hurt_mat: Material,
}

fn screen_material(fragment: &str, uniform: &str) -> Material {
    load_material(
        ShaderSource::Glsl { vertex: shader::SCREEN_VERTEX, fragment },
        MaterialParams {
            uniforms: vec![UniformDesc::new("Texel", UniformType::Float2), UniformDesc::new(uniform, UniformType::Float1)],
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("No se pudo compilar el efecto de pantalla: {e:?}"))
}

impl Renderer {
    fn new(world: &World) -> Renderer {
        let art = arte::ArtSet::load(world);
        let town = render::Town::new(&if art.has_scene { Vec::new() } else { deia::pueblo::build(world, &art.replaced) }, world.map_id);
        Renderer {
            art,
            opaque: load_world_material(&town, true, true),
            trans: load_world_material(&town, true, false),
            town,
            rain: 0.0,
            scratch: Geo::new(),
            scene: None,
            quality: 0,
            pace: 0.016,
            fixed: None,
            ink: screen_material(shader::INK_FRAGMENT, "Ink"),
            ink_on: true,
            grab: None,
            hurt: 0.0,
            hurt_mat: screen_material(shader::HURT_FRAGMENT, "Strength"),
        }
    }

    /// Cambia de escenario con el juego en marcha.
    fn set_world(&mut self, world: &World) {
        if !self.art.replaced.is_empty() || self.art.has_scene || world.scene.is_some() {
            self.art = arte::ArtSet::load(world);
        }
        self.town.rebuild(&if self.art.has_scene { Vec::new() } else { deia::pueblo::build(world, &self.art.replaced) }, world.map_id);
    }

    /// Termina la escena 3D: la pasa a pantalla con su tinta y deja la cámara
    /// lista para el HUD.
    fn finish(&mut self) {
        gl_use_default_material();
        set_default_camera();
        let Some((rt, w, h)) = self.scene.as_ref() else { return };
        let (tw, th) = (*w, *h);
        let (w, h) = ((screen_width() * screen_dpi_scale()) as u32, (screen_height() * screen_dpi_scale()) as u32);
        let texel = vec2(1.0 / w as f32, 1.0 / h as f32);
        let params = DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), flip_y: true, ..Default::default() };
        // La línea engorda con la resolución
        self.ink.set_uniform("Texel", vec2(1.0 / tw as f32, 1.0 / th as f32) * (th as f32 / 900.0).max(1.0));
        self.ink.set_uniform("Ink", if self.ink_on { 1.0f32 } else { 0.0 });
        gl_use_material(&self.ink);
        draw_texture_ex(&rt.texture, 0.0, 0.0, WHITE, params.clone());
        gl_use_default_material();
        let hurt = ((self.hurt - 0.25) / 0.75).clamp(0.0, 1.0);
        if hurt > 0.01 {
            if self.grab.as_ref().map(|g| g.1 != w || g.2 != h).unwrap_or(true) {
                let tex = Texture2D::from_rgba8(w as u16, h as u16, &vec![0u8; (w * h * 4) as usize]);
                tex.set_filter(FilterMode::Linear);
                self.grab = Some((tex, w, h));
            }
            let Some((tex, _, _)) = self.grab.as_ref() else { return };
            unsafe {
                get_internal_gl().flush();
            }
            tex.grab_screen();
            self.hurt_mat.set_uniform("Texel", texel);
            self.hurt_mat.set_uniform("Strength", hurt);
            gl_use_material(&self.hurt_mat);
            draw_texture_ex(tex, 0.0, 0.0, WHITE, params);
            gl_use_default_material();
        }
    }

    /// Cielo y escenario. Deja activo el material opaco.
    fn begin(&mut self, cam: &Cam, time: f32) {
        // Si va a menos de 40 imágenes por segundo de forma sostenida, se baja la calidad
        self.pace = lerp(self.pace, get_frame_time().min(0.2), 0.02);
        if let Some(q) = self.fixed.filter(|q| *q != self.quality) {
            self.quality = q;
            self.scene = None;
        }
        if self.fixed.is_none() && self.pace > 0.025 && self.quality + 1 < render::QUALITY.len() && std::env::var_os("DEIA_CAPTURA").is_none() {
            self.quality += 1;
            self.pace = 0.012;
            self.scene = None;
            registro::note(|| format!("Calidad de imagen: escalón {}", self.quality));
        }
        let (samples, scale) = render::QUALITY[self.quality];
        let dpi = screen_dpi_scale() * scale;
        let (w, h) = ((screen_width() * dpi).max(1.0) as u32, (screen_height() * dpi).max(1.0) as u32);
        if self.scene.as_ref().map(|s| s.1 != w || s.2 != h).unwrap_or(true) {
            let rt = render_target_ex(w, h, RenderTargetParams { sample_count: samples, depth: true });
            rt.texture.set_filter(FilterMode::Linear);
            render::deepen(rt.render_pass.raw_miniquad_id(), w, h, samples);
            self.scene = Some((rt, w, h));
        }
        let Some((rt, _, _)) = self.scene.as_ref() else { return };
        let camera = Camera3D {
            position: tv(cam.eye),
            target: tv(cam.eye + cam.fwd),
            up: tv(cam.up),
            fovy: cam.fov.to_radians(),
            // Plano cercano no demasiado pequeño: más precisión de profundidad
            z_near: 0.08,
            z_far: 1500.0,
            render_target: Some(rt.clone()),
            ..Default::default()
        };
        set_camera(&camera);
        self.town.mood.y = self.town.overcast.max(0.85 * self.rain);
        if self.town.mood.z <= 0.0 {
            // El sombreador lee ahí lo que llueve; en positivo, que hay nieve
            self.town.mood.z = -self.rain;
        }
        clear_background(Color::new(0.80, 0.89, 0.95, 0.5));
        let sun = geo::sun_dir();
        for m in [&self.opaque, &self.trans] {
            m.set_uniform("SunDir", vec3(sun.x, sun.y, sun.z));
            m.set_uniform("CamPos", tv(cam.eye));
            m.set_uniform("Time", time);
            m.set_uniform("Mood", vec3(self.town.mood.x, self.town.mood.y, self.town.mood.z.min(0.0)));
        }
        self.town.draw(rt.render_pass.raw_miniquad_id(), camera.matrix(), cam.eye, time, |b| visible(cam, b, 2000.0));
        // El cielo va después, y solo donde no lo tapa nada
        gl_use_material(&self.opaque);
        self.scratch.clear();
        geo::sky_dome(&mut self.scratch, cam.eye);
        draw_geo(&self.scratch);
        gl_use_material(&self.opaque);
        self.art.mats.set_camera(cam.eye);
        for s in &self.art.statics {
            if visible(cam, &s.bounds, 2000.0) {
                s.draw_opaque(&self.art.mats);
            }
        }
        for s in &self.art.statics {
            if visible(cam, &s.bounds, 2000.0) {
                s.draw_blend(&self.art.mats);
            }
        }
    }

    /// Detalle con el que dibujar un soldado o un arma en `p`: el que no se distingue del entero.
    fn lod(&self, cam: &Cam, p: V3) -> usize {
        let h = self.scene.as_ref().map_or(720.0, |s| s.2 as f32);
        figura::lod_for((p.dist(cam.eye) - 1.0).max(0.0) * 2.0 * (cam.fov.to_radians() * 0.5).tan() / h)
    }

    fn opaque(&self, g: &Geo) {
        gl_use_material(&self.opaque);
        draw_geo(g);
    }

    /// Dibuja los rectángulos de `g` (humo, sombras…) de lejos a cerca.
    fn transparent(&self, g: &Geo, eye: V3) {
        let mut quads: Vec<(f32, &[u32])> = g.i.chunks(6).map(|q| ((g.v[q[0] as usize].p + g.v[q[2] as usize].p).dist(eye * 2.0), q)).collect();
        quads.sort_by(|a, b| b.0.total_cmp(&a.0));
        let sorted = Geo { v: g.v.clone(), i: quads.into_iter().flat_map(|q| q.1.iter().copied()).collect(), ..Geo::new() };
        gl_use_material(&self.trans);
        draw_geo(&sorted);
    }

    fn end(&self) {
        gl_use_default_material();
    }
}

/// Columnas de humo y llamas de los incendios, de lejos a cerca.
/// Lado de la rejilla de techos, en metros
const ROOFS: usize = 128;

/// Altura del techo más alto en cada metro cuadrado, si nieva o puede llover: debajo no cae.
fn roofs(w: &World) -> Vec<f32> {
    if deia::world::arid(w.map_id) {
        return Vec::new();
    }
    let mut top = vec![0.0f32; ROOFS * ROOFS];
    let cell = |x: f32| ((x + ROOFS as f32 * 0.5) as i32).clamp(0, ROOFS as i32 - 1) as usize;
    for b in w.blocks.iter().filter(|b| b.b.size().x > 0.9 && b.b.size().z > 0.9) {
        for i in cell(b.b.min.x)..=cell(b.b.max.x) {
            for j in cell(b.b.min.z)..=cell(b.b.max.z) {
                top[j * ROOFS + i] = top[j * ROOFS + i].max(b.b.max.y);
            }
        }
    }
    top
}

/// Copos alrededor de la cámara: la misma nube se repite por todo el mapa.
fn snowfall(g: &mut Geo, map: u32, roofs: &[f32], cam: &Cam, t: f32) {
    if !deia::world::snowy(map) || roofs.is_empty() {
        return;
    }
    let right = cam.fwd.cross(cam.up).norm();
    let up = right.cross(cam.fwd).norm();
    const BOX: f32 = 22.0;
    g.set(geo::m::SOFT);
    for i in 0..900 {
        let h = |q: f32| deia::math::hash3(v3(i as f32, q, 7.0));
        let fall = 0.9 + 0.8 * h(1.0);
        let q = v3(h(2.0) * BOX + t * 0.7 + (t * 0.8 + h(3.0) * 6.0).sin() * 0.4, h(4.0) * BOX - t * fall, h(5.0) * BOX + t * 0.35 + (t * 0.7 + h(6.0) * 6.0).cos() * 0.4);
        let wrap = |a: f32, c: f32| c + (a - c + BOX * 0.5).rem_euclid(BOX) - BOX * 0.5;
        let p = v3(wrap(q.x, cam.eye.x), wrap(q.y, cam.eye.y), wrap(q.z, cam.eye.z));
        let cell = |x: f32| ((x + ROOFS as f32 * 0.5) as i32).clamp(0, ROOFS as i32 - 1) as usize;
        let d = p.dist(cam.eye);
        if p.y < roofs[cell(p.z) * ROOFS + cell(p.x)].max(0.0) || d < 0.7 || (p - cam.eye).dot(cam.fwd) < 0.0 {
            continue;
        }
        let a = (1.0 - d / (BOX * 0.5)).clamp(0.0, 1.0).powf(0.5);
        g.billboard(p, right, up, 0.026 + 0.03 * h(8.0), [1.0, 1.0, 1.0, a], 0.0);
    }
}

fn fires(g: &mut Geo, world: &World, cam: &Cam, t: f32) {
    let right = cam.fwd.cross(cam.up).norm();
    let up = right.cross(cam.fwd).norm();
    let mut order: Vec<&(V3, f32)> = world.fires.iter().collect();
    order.sort_by(|a, b| b.0.dist(cam.eye).total_cmp(&a.0.dist(cam.eye)));
    for (k, &&(mut p, s)) in order.iter().enumerate() {
        // Los de lejos arden en el suelo: más altos, desde un tejado se verían flotar
        if p.x.abs().max(p.z.abs()) > 76.0 {
            p.y = p.y.min(0.5 + 0.35 * s);
        }
        blaze(g, right, up, cam.eye, p, s, k, t, 1.0, 1.0);
    }
}

/// Un incendio con su columna de humo. `tall`: hasta dónde ha subido ya (1, entera); `alpha`: lo que queda de él.
fn blaze(g: &mut Geo, right: V3, up: V3, eye: V3, p: V3, s: f32, k: usize, t: f32, tall: f32, alpha: f32) {
    let seed = p.x * 0.37 + p.z * 0.11;
    let h = |i: usize, q: f32| deia::math::hash3(v3(i as f32, q, seed));
    const N: usize = 34;
    let mut puffs: Vec<(f32, usize)> = (0..N).map(|i| (((t * 0.045 + i as f32 / N as f32 + h(i, 0.0) * 0.02).fract()), i)).collect();
    // Lo más alto está más lejos en la columna inclinada
    puffs.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (u, i) in puffs.into_iter().filter(|p| p.0 < tall) {
        let y = u * 34.0 * s;
        let wide = (0.6 + 5.5 * u) * s;
        let c = p + v3(u * u * 16.0 * s, y, u * u * 5.0 * s) + (right * (h(i, 1.0) - 0.5) + V3::UP * (h(i, 2.0) - 0.5)) * wide * 0.9;
        let glow = (1.0 - u * 9.0).clamp(0.0, 1.0);
        let k = 0.23 + 0.16 * u + 0.05 * h(i, 3.0);
        let col = [k + glow * 0.45, k * 0.97 + glow * 0.16, k * 1.02, (1.0 - u).powf(0.6).min(1.0) * (u * 14.0).min(1.0) * 0.96 * alpha];
        g.set(geo::m::SMOKE);
        g.billboard(c, right, up, wide * (0.8 + 0.4 * h(i, 4.0)), col, h(i, 5.0));
    }
    if p.dist(eye) < 110.0 * s.max(1.0) && alpha >= 1.0 {
        g.set(geo::m::FLAME);
        for i in 0..9 {
            let size = s * (0.7 + 0.9 * h(i, 6.0));
            let q = p + right * ((h(i, 7.0) - 0.5) * 2.4 * s) + V3::UP * (size * 0.75 - 0.5);
            g.billboard(q, right, V3::UP, size, [1.0, 1.0, 1.0, 1.0], h(i + k, 8.0));
        }
        // Pavesas
        g.set(geo::m::GLOW);
        for i in 0..14 {
            let u = (t * (0.25 + 0.2 * h(i, 9.0)) + h(i, 10.0)).fract();
            let q = p + v3((h(i, 11.0) - 0.5) * 2.0 + u * 2.5 + (t * 2.0 + i as f32).sin() * 0.3, u * 9.0, (h(i, 12.0) - 0.5) * 2.0) * s;
            g.billboard(q, right, up, 0.035 + 0.02 * h(i, 13.0), [1.0, 0.62, 0.2, 1.0 - u], 0.0);
        }
    }
}

/// Fogonazo: estrella irregular de dos tonos.
fn muzzle_flash(g: &mut Geo, p: V3, right: V3, up: V3, size: f32, t: f32) {
    g.set(geo::m::GLOW);
    let n = right.cross(up);
    for (k, col) in [(1.0f32, [1.0, 0.58, 0.16, 0.95]), (0.55, [1.0, 0.94, 0.66, 1.0])] {
        for i in 0..7 {
            let a = i as f32 / 7.0 * std::f32::consts::TAU + t * 50.0;
            let l = size * k * (0.6 + 0.6 * deia::math::hash3(v3(i as f32, (t * 60.0).floor(), 1.0)));
            let d = right * a.cos() + up * a.sin();
            let s = d.cross(n).norm() * (size * k * 0.22);
            g.quad_n([p - s, p + s, p + d * l, p + d * l], n, col);
        }
    }
}

/// ¿Hay bots del equipo al alcance de la voz? ¿Y en la partida?
fn bot_mates(c: &NetClient) -> (bool, bool) {
    let Some(s) = c.snap.as_ref().filter(|s| s.mode.teams()) else { return (false, false) };
    let mine = |p: &&PlayerInfo| p.bot && p.team == s.my_team && p.nation != nation::ZOMBIE;
    let near = |p: &PlayerInfo| p.alive && c.eye().is_some_and(|e| e.dist(p.pos) < deia::server::ORDER_RANGE);
    (s.players.iter().filter(mine).any(near), s.players.iter().any(|p| mine(&p)))
}

/// Humo, chispas y tierra: un paso de `dt` segundos.
fn step_fx(fx: &mut Vec<Fx>, dt: f32) {
    for f in fx.iter_mut() {
        f.vel.y -= f.gravity * dt;
        f.pos += f.vel * dt;
        if f.pos.y < 0.02 {
            f.pos.y = 0.02;
            f.vel *= 0.3;
        }
        f.size += f.grow * dt;
        f.ttl -= dt;
    }
    fx.retain(|f| f.ttl > 0.0);
}

fn draw_fx(fx: &[Fx], pg: &mut Geo, right: V3, up: V3) {
    for f in fx {
        let a = f.alpha * (f.ttl / f.max).clamp(0.0, 1.0);
        let glow = f.color[0] > 0.9 && f.color[2] < 0.4;
        if glow {
            // Llamarada de borde irregular y corazón claro
            let n = right.cross(up);
            pg.set(geo::m::GLOW);
            for (k, col) in [(1.0f32, [f.color[0], f.color[1], f.color[2], a]), (0.55, [1.0, 0.93, 0.62, a])] {
                let edge = |i: usize| {
                    let i = i % 11;
                    let r = f.size * k * (0.62 + 0.38 * deia::math::hash3(v3(i as f32, f.max * 977.0, f.vel.x)));
                    let w = i as f32 / 11.0 * std::f32::consts::TAU;
                    f.pos + right * (w.cos() * r) + up * (w.sin() * r)
                };
                for i in 0..11 {
                    pg.quad_n([f.pos, edge(i), edge(i + 1), edge(i + 1)], n, col);
                }
            }
        } else {
            pg.set(geo::m::SOFT);
            pg.billboard(f.pos, right, up, f.size * 0.7, [f.color[0], f.color[1], f.color[2], a], 0.0);
        }
    }
}

/// Cazas aliados que cruzan el cielo en formación cada poco tiempo.
fn planes(g: &mut Geo, t: f32, half: f32) {
    let Some((lead, dir)) = cielo::planes_at(t) else { return };
    let col = [0.34, 0.37, 0.38, 1.0];
    let hit = cielo::Downed::now(t, half);
    g.set(geo::m::METAL);
    for (k, (a, b)) in cielo::WING.into_iter().enumerate() {
        let side = dir.cross(V3::UP).norm();
        let mut c = lead + dir * a + side * b + V3::UP * ((t * 0.9 + a).sin() * 0.8);
        let mut bank = 0.12 * (t * 0.5 + b).sin();
        let mut dir = dir;
        if let Some(d) = hit.as_ref().filter(|d| d.plane == k) {
            if d.fallen(t) {
                continue;
            }
            // Cae de morro y dando vueltas, cada vez más deprisa
            let age = d.age(t);
            c = d.pos(age);
            dir = (d.pos(age + 0.05) - c).norm();
            bank += 0.22 * age * age;
        }
        let side = dir.cross(V3::UP).norm();
        let level = side.cross(dir);
        let r = (side * bank.cos() + level * bank.sin()).norm();
        let up = r.cross(dir).norm();
        g.auto = false;
        g.cylinder(c - dir * 4.6, c + dir * 1.5, 0.28, 0.75, 8, col, false);
        g.cylinder(c + dir * 1.5, c + dir * 4.3, 0.75, 0.3, 8, col, true);
        g.sphere(c + up * 0.65 + dir * 0.2, v3(0.45, 0.45, 0.9), [0.25, 0.3, 0.36, 1.0]);
        for s in [-1.0f32, 1.0] {
            // Alas y cola, en trapecio
            for (o, len, root, tip) in [(0.7f32, 5.6f32, 1.25f32, 0.6f32), (-4.1, 1.9, 0.7, 0.4)] {
                let b = c + dir * o - up * if o > 0.0 { 0.3 } else { -0.1 };
                let e = b + r * (s * len) - dir * 0.3 + up * 0.35;
                for d in [-1.0f32, 1.0] {
                    let th = up * (0.09 * d);
                    g.quad_n([b + dir * root + th, e + dir * tip + th, e - dir * tip + th, b - dir * root + th], up * d, col);
                }
            }
        }
        let b = c - dir * 4.2;
        g.quad_n([b + dir * 0.7, b - dir * 0.5, b - dir * 0.7 + up * 1.7, b + up * 1.6], r, col);
        g.auto = true;
    }
}

/// Luz solar en un punto (0 = a la sombra).
fn sun_vis(world: &World, p: V3) -> f32 {
    if world.raycast(p, geo::sun_dir(), 80.0).is_some() {
        0.0
    } else {
        1.0
    }
}

// ----------------------------------------------------------------------
// Interfaz: textos, botones y campos
// ----------------------------------------------------------------------

struct Fonts {
    ui: Font,
    ui_bold: Font,
    title: Font,
    /// Para el cirílico (ruso), que Outfit no tiene
    cyr: Font,
    cyr_bold: Font,
}

thread_local! {
    // Fuentes «filtradas» a propósito: si se liberasen al salir, cuando ya no
    // hay contexto gráfico, el programa fallaría al cerrarse.
    static FONTS: RefCell<Option<&'static Fonts>> = const { RefCell::new(None) };
}

fn load_fonts() {
    let load = |b: &[u8]| load_ttf_font_from_bytes(b).ok();
    let (Some(ui), Some(ui_bold), Some(title), Some(cyr), Some(cyr_bold)) = (
        load(include_bytes!("../assets/fonts/Outfit-Regular.ttf")),
        load(include_bytes!("../assets/fonts/Outfit-Bold.ttf")),
        load(include_bytes!("../assets/fonts/Lora-Bold.ttf")),
        load(include_bytes!("../assets/fonts/DejaVuSans.ttf")),
        load(include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf")),
    ) else {
        return;
    };
    FONTS.with(|f| *f.borrow_mut() = Some(Box::leak(Box::new(Fonts { ui, ui_bold, title, cyr, cyr_bold }))));
}

#[derive(Clone, Copy)]
enum FontKind {
    Ui,
    Bold,
    Title,
}

/// Fuente para un texto: si lleva cirílico, una que lo tenga (Lora lo tiene;
/// para el resto se usa DejaVu Sans).
fn with_font<R>(k: FontKind, text: &str, f: impl FnOnce(Option<&Font>) -> R) -> R {
    let cyrillic = text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    FONTS.with(|fs| {
        let fs = fs.borrow();
        let font = fs.as_ref().map(|x| match (k, cyrillic) {
            (FontKind::Ui, false) => &x.ui,
            (FontKind::Bold, false) => &x.ui_bold,
            (FontKind::Title, _) => &x.title,
            (FontKind::Ui, true) => &x.cyr,
            (FontKind::Bold, true) => &x.cyr_bold,
        });
        f(font)
    })
}

fn text_wk(k: FontKind, s: &str, size: f32) -> f32 {
    let (s, size) = (lang::tr(s), size * if matches!(k, FontKind::Ui) { ajustes::letter() } else { 1.0 });
    with_font(k, &s, |f| measure_text(&s, f, size as u16, 1.0).width)
}

fn txt_k(k: FontKind, s: &str, x: f32, y: f32, size: f32, col: Color) {
    let s = lang::tr(s);
    let s = s.as_str();
    let size = size * if matches!(k, FontKind::Ui) { ajustes::letter() } else { 1.0 };
    with_font(k, s, |font| {
        let params = |c: Color| TextParams { font, font_size: size as u16, color: c, ..Default::default() };
        // La letra clara lleva filo oscuro todo alrededor: sobre las nubes no se leería
        let light = col.r * 0.3 + col.g * 0.6 + col.b * 0.1 > 0.35;
        let rim: &[(f32, f32)] = if light { &[(-1.2, -1.2), (1.2, -1.2), (-1.2, 1.2), (1.6, 1.6)] } else { &[(1.5, 1.5)] };
        for (dx, dy) in rim {
            draw_text_ex(s, x + dx, y + dy, params(Color::new(0.03, 0.05, 0.08, 0.8 * col.a)));
        }
        draw_text_ex(s, x, y, params(col));
    });
}

fn title_c(s: &str, x: f32, y: f32, size: f32, col: Color) {
    txt_k(FontKind::Title, s, x - text_wk(FontKind::Title, s, size) / 2.0, y, size, col);
}

fn bold_c(s: &str, x: f32, y: f32, size: f32, col: Color) {
    txt_k(FontKind::Bold, s, x - text_wk(FontKind::Bold, s, size) / 2.0, y, size, col);
}

fn text_w(s: &str, size: f32) -> f32 {
    text_wk(FontKind::Ui, s, size)
}

fn txt(s: &str, x: f32, y: f32, size: f32, col: Color) {
    txt_k(FontKind::Ui, s, x, y, size, col);
}

fn txt_c(s: &str, x: f32, y: f32, size: f32, col: Color) {
    txt(s, x - text_w(s, size) / 2.0, y, size, col);
}

fn txt_r(s: &str, x: f32, y: f32, size: f32, col: Color) {
    txt(s, x - text_w(s, size), y, size, col);
}

/// Rectángulo con esquinas redondeadas.
fn round_rect(r: Rect, rad: f32, c: Color) {
    use std::f32::consts::PI;
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, c);
    draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, c);
    draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, c);
    // Esquinas como abanicos de triángulos, sin solaparse con los rectángulos
    let corners = [
        (r.x + rad, r.y + rad, PI),
        (r.x + r.w - rad, r.y + rad, 1.5 * PI),
        (r.x + r.w - rad, r.y + r.h - rad, 0.0),
        (r.x + rad, r.y + r.h - rad, 0.5 * PI),
    ];
    let n = 6;
    for (cx, cy, a0) in corners {
        for k in 0..n {
            let a = a0 + k as f32 / n as f32 * PI * 0.5;
            let b = a0 + (k + 1) as f32 / n as f32 * PI * 0.5;
            draw_triangle(vec2(cx, cy), vec2(cx + rad * a.cos(), cy + rad * a.sin()), vec2(cx + rad * b.cos(), cy + rad * b.sin()), c);
        }
    }
}

fn panel(r: Rect, a: f32) {
    round_rect(Rect::new(r.x + 3.0, r.y + 5.0, r.w, r.h), 14.0, Color::new(0.0, 0.05, 0.1, 0.18 * a));
    round_rect(r, 14.0, Color::new(0.10, 0.17, 0.16, a * 0.92));
}

/// Tamaño de letra con el que `s` cabe en `max` píxeles (como mucho `size`).
fn fit(k: FontKind, s: &str, size: f32, max: f32) -> f32 {
    (size * max / text_wk(k, s, size).max(1.0)).min(size).floor()
}

fn button(r: Rect, label: &str) -> bool {
    let hover = mando::hover(r);
    round_rect(Rect::new(r.x + 2.0, r.y + 4.0, r.w, r.h), 12.0, Color::new(0.0, 0.05, 0.1, 0.25));
    let bg = if hover { Color::new(0.96, 0.78, 0.42, 0.97) } else { Color::new(0.98, 0.95, 0.87, 0.93) };
    round_rect(r, 12.0, bg);
    let ink = Color::new(0.24, 0.18, 0.12, 1.0);
    let size = fit(FontKind::Title, label, 24.0, r.w - 12.0) as u16;
    let label = lang::tr(label);
    let label = label.as_str();
    with_font(FontKind::Title, label, |font| {
        let w = measure_text(label, font, size, 1.0).width;
        draw_text_ex(label, r.x + (r.w - w) / 2.0, r.y + r.h / 2.0 + 8.0, TextParams { font, font_size: size, color: ink, ..Default::default() });
    });
    hover && is_mouse_button_pressed(MouseButton::Left)
}

fn small_button(r: Rect, label: &str) -> bool {
    let hover = mando::hover(r);
    let bg = if hover { Color::new(0.96, 0.78, 0.42, 0.97) } else { Color::new(0.94, 0.90, 0.80, 0.9) };
    round_rect(r, 8.0, bg);
    let ink = Color::new(0.24, 0.18, 0.12, 1.0);
    let size = fit(FontKind::Bold, label, 20.0, r.w - 12.0) as u16;
    let label = lang::tr(label);
    let label = label.as_str();
    with_font(FontKind::Bold, label, |font| {
        let w = measure_text(label, font, size, 1.0).width;
        draw_text_ex(label, r.x + (r.w - w) / 2.0, r.y + r.h / 2.0 + 7.0, TextParams { font, font_size: size, color: ink, ..Default::default() });
    });
    hover && is_mouse_button_pressed(MouseButton::Left)
}

/// Campo de texto. `focus` guarda qué campo tiene el foco.
fn text_field(r: Rect, label: &str, value: &mut String, id: u32, focus: &mut u32, max: usize, allowed: fn(char) -> bool) {
    let hover = mando::hover(r);
    if is_mouse_button_pressed(MouseButton::Left) {
        if hover {
            *focus = id;
        } else if *focus == id {
            *focus = 0;
        }
    }
    let focused = *focus == id;
    txt(label, r.x, r.y - 8.0, fit(FontKind::Ui, label, 20.0, r.w), DIM);
    round_rect(r, 8.0, Color::new(0.03, 0.07, 0.07, 0.7));
    if focused {
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, with_alpha(GOLD, 0.9));
    }
    if focused {
        while let Some(c) = get_char_pressed() {
            if !c.is_control() && allowed(c) && value.chars().count() < max {
                value.push(c);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            value.pop();
        }
    }
    let caret = if focused && (get_time() * 2.0) as i64 % 2 == 0 { "|" } else { "" };
    let size = fit(FontKind::Ui, value, 24.0, r.w - 24.0);
    txt(&format!("{value}{caret}"), r.x + 10.0, r.y + r.h / 2.0 + 8.0, size, CREAM);
}

fn any_char(_: char) -> bool {
    true
}
fn addr_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || ".:- ".contains(c)
}
/// Ancho que ocupan los botones y el valor de un `stepper`.
const STEPPER_W: f32 = 226.0;

/// Ajuste con botones - y +, en una fila de ancho `w`.
/// Alto de lo que se elige al acabar la partida, al pie de la pantalla.
const NEXT_H: f32 = 236.0;

fn stepper(x: f32, y: f32, w: f32, label: &str, value: &str) -> i32 {
    txt(label, x, y + 24.0, fit(FontKind::Ui, label, 22.0, w - STEPPER_W - 10.0), DIM);
    let x = x + w - STEPPER_W;
    let mut d = 0;
    if small_button(Rect::new(x, y, 36.0, 34.0), "-") {
        d = -1;
    }
    txt_c(value, x + STEPPER_W / 2.0, y + 25.0, fit(FontKind::Ui, value, 24.0, STEPPER_W - 84.0), CREAM);
    if small_button(Rect::new(x + STEPPER_W - 36.0, y, 36.0, 34.0), "+") {
        d = 1;
    }
    d
}

// ----------------------------------------------------------------------
// Aplicación
// ----------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug)]
enum Screen {
    Main,
    Join,
    Host,
    Options,
    Training,
    Friends,
    /// Buscando por internet la partida de un código
    Calling,
    Connecting,
    Game,
    Error(String),
}

struct Host {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    training: bool,
    port: u16,
    live: Arc<Live>,
}

struct App {
    settings: Settings,
    keys: Keys,
    /// Acción que espera su nueva tecla
    binding: Option<Action>,
    /// Qué otra acción ha cambiado de tecla al elegir una repetida
    key_note: String,
    /// Pestaña de los ajustes, y si están abiertos en plena partida
    options_tab: u8,
    options: bool,
    /// Fotos de los mapas, de tres en tres
    /// El anfitrión está eligiendo otro mapa o modo en plena partida
    changing: bool,
    /// Mapas propios y cuándo se miró la carpeta
    own_maps: (f64, Vec<OwnMap>),
    map_photos: Texture2D,
    /// Apuntar y correr, cuando se activan con una pulsación
    aim_on: bool,
    sprint_on: bool,
    /// Entrenamiento: ejército cuyas armas enseña el menú
    /// Ejército que se está viendo en el equipamiento
    kit_nation: u8,
    /// Lo que se está eligiendo para la siguiente partida, con la que se aloja acabada
    next: Option<(Mode, u8)>,
    /// Paso del equipamiento: 0 ejército, 1 arma principal, 2 secundaria
    kit_step: u8,
    /// Hacia dónde mira el soldado del equipamiento
    /// Lo que hace el soldado al elegir: 0 saluda, 1 prueba la corta, 2 la larga; y desde cuándo
    kit_act: u8,
    kit_turn: f32,
    /// Cámara: 0, el soldado entero; 1, de cerca para ver las manos
    kit_zoom: f32,
    screen: Screen,
    world: World,
    r: Renderer,
    dg: Geo,
    pg: Geo,
    sounds: Sounds,
    client: Option<NetClient>,
    host: Option<Host>,
    /// Conexión por internet: la que se ofrece o por la que se ha entrado
    tunnel: Option<Tunnel>,
    /// Cuándo se copió el código por última vez
    copied: f64,
    casings: Vec<Casing>,
    /// Cascos que han saltado, y a quién se le ha ido con el tiro que lo ha abatido
    hats: Vec<cielo::Hat>,
    popped: HashMap<u8, f32>,
    /// Lluvia que se ve; fulgor del relámpago, y truenos que faltan por oírse
    rain: f32,
    lightning: f32,
    thunders: Vec<f32>,
    /// Mirando por los prismáticos, y cuánto se han levantado ya (0 a 1)
    glass: bool,
    glass_t: f32,
    /// Segundos desde mi último disparo, y si su casquillo ya ha saltado
    shot_age: f32,
    ejected: bool,
    /// Sin aliento, y cuánto falta para la próxima respiración
    winded: bool,
    breath_t: f32,
    /// Por dónde iba mi recarga en el cuadro anterior, y si el arma estaba vacía
    reload_seen: (f32, bool),
    scanner: Option<LanScanner>,
    focus: u32,
    /// Aviso de versión nueva (no se comprueba en el modo de capturas)
    updater: Option<deia::update::Updater>,
    /// Aviso de versión nueva: ya ha sonado, y se ha dejado para luego
    update_seen: bool,
    update_later: bool,
    // En partida
    last_mouse: Option<Vec2>,
    /// Postura elegida: 0 de pie, 1 agachado, 2 tumbado
    stance: u8,
    pause: bool,
    team_menu: bool,
    chat: Option<(String, bool)>,
    feed: Vec<FeedLine>,
    chat_log: Vec<(String, Color, f32)>,
    announces: Vec<(String, u8, f32)>,
    tracers: Vec<(V3, V3, f32)>,
    fx: Vec<Fx>,
    indicators: Vec<(V3, f32)>,
    hitmarker: f32,
    /// El último acierto lo ha abatido
    hit_kill: bool,
    /// Desde dónde se oye cuando no se está vivo: la última cámara
    ear: V3,
    shake: f32,
    /// Balazo recibido: fuerza que queda (1 → 0) y de qué lado vino (-1 izquierda, 1 derecha)
    jolt: (f32, f32),
    /// Segundos desde el último balazo de cada uno
    flinch: HashMap<u8, f32>,
    /// Quién está recargando, qué arma y por dónde va (0..1)
    reloading: HashMap<u8, (u8, f32)>,
    corpses: Vec<Corpse>,
    alive_prev: HashMap<u8, bool>,
    walk: HashMap<u8, (V3, f32)>,
    fired: HashMap<u8, f32>,
    flash: HashMap<u8, f32>,
    /// Balas que se ha tragado cada ametralladora: (las que se ven entrar, las disparadas)
    belts: HashMap<u8, (f32, f32)>,
    /// Cuánto tiene encarada el arma cada soldado (0..1)
    aim: HashMap<u8, f32>,
    /// Tiempo desde el último culatazo de cada uno
    bash: HashMap<u8, f32>,
    /// Última posición y rumbo de cada cohete
    rocket_dir: HashMap<u16, V3>,
    rocket_at: HashMap<u16, V3>,
    my_death: Option<(V3, f32, f32)>,
    killed_by: Option<String>,
    killer_id: Option<u8>,
    /// Cuánto apunta quien se ve en la repetición (0..1)
    watch_ads: f32,
    /// Lista para echar a alguien: vacía al abrirla y, tras elegir, el nombre por confirmar
    kick_list: Option<String>,
    /// Micrófono y voces de los demás
    audio: deia::voz::Audio,
    /// Quién está hablando, y cuánto hace que no se le oye
    speaking: HashMap<u8, f32>,
    /// A quién se ha silenciado, por su nombre
    muted: Vec<String>,
    /// Lista de voces, en el menú de pausa
    voices: bool,
    friends: deia::amigos::Friends,
    friends_ui: panel_amigos::FriendsUi,
    /// Lo último que se apuntó en el registro, y los tiempos para el resumen
    logged: String,
    meter: registro::Meter,
    /// Repetición que se está grabando y segundos que lleva
    film: Option<(Film, f32)>,
    /// Vídeos que se están escribiendo
    filmed: Vec<Arc<std::sync::Mutex<Option<Result<std::path::PathBuf, String>>>>>,
    /// Menú de equipamiento (clase, arma y ventaja)
    loadout_menu: bool,
    /// Ya se ha mostrado el menú de equipamiento al entrar
    loadout_shown: bool,
    /// Avisos breves de lo que se recoge: (texto, tiempo)
    pops: Vec<(String, f32)>,
    heart_t: f32,
    /// Balanceo de la mira telescópica ya aplicado (yaw, pitch)
    sway: (f32, f32),
    breath: f32,
    /// Pasos propios: último paso dado, si estaba en el suelo y velocidad de caída
    step_n: i64,
    was_grounded: bool,
    fall: f32,
    /// Pasos de los demás (último paso de cada uno)
    remote_steps: HashMap<u8, i64>,
    spectate: usize,
    rng: Rng,
    clock: f32,
    /// Paso del modo de capturas (0 = desactivado o sin cámara impuesta).
    demo_step: usize,
    demo_view: usize,
    /// Arma que se enseña en las capturas: (índice, apuntando)
    demo_gun: Option<(u8, f32, armas::Motion)>,
    demo_seen: usize,
    /// Ya se ha pintado el aviso de que se cambia de mapa
    loading: bool,
    /// Techos, para que no nieve debajo (ver `snowfall`)
    roofs: Vec<f32>,
    /// Suavizado de la cámara en los escalones: (altura anterior, retraso)
    stair: (f32, f32),
}

/// Mapa de las capturas (`DEIA_MAPA`) o, sin ellas, el primero.
fn demo_map() -> u32 {
    std::env::var("DEIA_MAPA").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl App {
    fn new(settings: Settings, sounds: Sounds) -> App {
        let world = World::load_map(demo_map());
        let r = Renderer::new(&world);
        let photos = image::load_from_memory(include_bytes!("../assets/mapas.jpg")).expect("fotos de los mapas dañadas").to_rgba8();
        let mut app = App {
            updater: if std::env::var_os("DEIA_CAPTURA").is_some() { None } else { Some(deia::update::Updater::start()) },
            update_seen: false,
            update_later: false,
            keys: Keys::new(&settings.keys),
            binding: None,
            key_note: String::new(),
            options_tab: 0,
            options: false,
            map_photos: Texture2D::from_rgba8(photos.width() as u16, photos.height() as u16, &photos),
            aim_on: false,
            sprint_on: false,
            kit_nation: nation::US,
            next: None,
            kit_step: 0,
            kit_act: 0,
            kit_turn: 0.0,
            kit_zoom: 0.0,
            settings,
            screen: Screen::Main,
            roofs: roofs(&world),
            world,
            r,
            dg: Geo::new(),
            pg: Geo::new(),
            sounds,
            client: None,
            host: None,
            tunnel: None,
            copied: -9.0,
            casings: Vec::new(),
            hats: Vec::new(),
            popped: HashMap::new(),
            rain: 0.0,
            lightning: 0.0,
            thunders: Vec::new(),
            glass: false,
            glass_t: 0.0,
            shot_age: 9.0,
            ejected: true,
            winded: false,
            breath_t: 0.0,
            reload_seen: (0.0, false),
            scanner: None,
            focus: 0,
            last_mouse: None,
            stance: 0,
            pause: false,
            team_menu: false,
            chat: None,
            feed: Vec::new(),
            chat_log: Vec::new(),
            announces: Vec::new(),
            tracers: Vec::new(),
            fx: Vec::new(),
            indicators: Vec::new(),
            hitmarker: 0.0,
            hit_kill: false,
            ear: V3::ZERO,
            shake: 0.0,
            jolt: (0.0, 0.0),
            flinch: HashMap::new(),
            reloading: HashMap::new(),
            corpses: Vec::new(),
            alive_prev: HashMap::new(),
            walk: HashMap::new(),
            fired: HashMap::new(),
            flash: HashMap::new(),
            belts: HashMap::new(),
            aim: HashMap::new(),
            bash: HashMap::new(),
            rocket_dir: HashMap::new(),
            rocket_at: HashMap::new(),
            my_death: None,
            killed_by: None,
            killer_id: None,
            watch_ads: 0.0,
            kick_list: None,
            audio: Default::default(),
            speaking: HashMap::new(),
            muted: Vec::new(),
            voices: false,
            friends: deia::amigos::Friends::load(deia::config::config_dir(), deia::amigos::Net::from_env()),
            friends_ui: Default::default(),
            logged: String::new(),
            meter: Default::default(),
            film: None,
            filmed: Vec::new(),
            loadout_menu: false,
            loadout_shown: false,
            pops: Vec::new(),
            heart_t: 0.0,
            sway: (0.0, 0.0),
            breath: 4.0,
            step_n: 0,
            was_grounded: true,
            fall: 0.0,
            remote_steps: HashMap::new(),
            spectate: 0,
            rng: Rng::new((get_time() * 1e6) as u64 ^ 0xF44),
            clock: 0.0,
            changing: false,
            own_maps: (-9.0, Vec::new()),
            demo_step: 0,
            demo_view: 0,
            demo_gun: None,
            loading: false,
            demo_seen: 0,
            stair: (0.0, 0.0),
        };
        app.map_photos.set_filter(FilterMode::Linear);
        app.apply_settings();
        app
    }

    /// Mapa que se juega en la partida, si no es el que está puesto.
    fn wanted_map(&self) -> Option<u32> {
        let map = self.client.as_ref()?.snap.as_ref()?.map as u32;
        (deia::world::builtin(map) && map != self.world.map_id).then_some(map)
    }

    fn change_map(&mut self, map: u32) {
        self.put_world(World::load_map(map));
    }

    /// Abre el mapa que ha mandado el anfitrión (o el que ya se tenía).
    fn open_fetched(&mut self) {
        let Some((info, path)) = self.client.as_ref().and_then(|c| c.fetched.clone()) else { return };
        // El dibujo también lee el archivo: un mapa malicioso no cierra el juego
        let ok = info.load(&path).is_ok_and(|w| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.put_world(w))).is_ok() && self.r.art.has_scene
        });
        if ok {
            if let Some(c) = self.client.as_mut() {
                c.map_ready(info.id);
            }
        } else {
            self.change_map(0);
            self.leave(Some("El mapa del anfitrión está dañado.".into()));
        }
    }

    fn put_world(&mut self, world: World) {
        self.roofs = roofs(&world);
        self.world = world;
        self.r.set_world(&self.world);
        self.tracers.clear();
        self.fx.clear();
        self.hats.clear();
        self.corpses.clear();
    }

    fn grab(&self, on: bool) {
        // Eligiendo la siguiente partida hace falta el ratón
        let on = on && self.next.is_none();
        set_cursor_grab(on);
        show_mouse(!on);
    }

    fn reset_game_state(&mut self) {
        self.last_mouse = None;
        self.changing = false;
        self.stance = 0;
        (self.aim_on, self.sprint_on, self.options, self.glass) = (false, false, false, false);
        self.pause = false;
        self.team_menu = false;
        self.chat = None;
        self.feed.clear();
        self.chat_log.clear();
        self.announces.clear();
        self.tracers.clear();
        self.fx.clear();
        self.indicators.clear();
        self.flinch.clear();
        self.reloading.clear();
        self.jolt = (0.0, 0.0);
        self.corpses.clear();
        self.alive_prev.clear();
        self.walk.clear();
        self.fired.clear();
        self.flash.clear();
        self.my_death = None;
        self.killed_by = None;
        self.killer_id = None;
        self.loadout_menu = false;
        self.loadout_shown = false;
        self.pops.clear();
    }

    fn connect_to(&mut self, addr: std::net::SocketAddr) {
        self.reset_game_state();
        match NetClient::connect_map(addr, &self.settings.name, self.world.map_id) {
            Ok(mut c) => {
                // Como en CoD2: antes de aparecer se eligen las armas
                c.ready = std::env::var_os("DEIA_CAPTURA").is_some();
                self.client = Some(c);
                self.screen = Screen::Connecting;
            }
            Err(e) => self.screen = Screen::Error(format!("No se pudo abrir la red: {e}")),
        }
    }

    fn leave(&mut self, reason: Option<String>) {
        if let Some(c) = self.client.as_mut() {
            if c.status == Status::Connected {
                c.disconnect();
            }
        }
        // Al salir de una partida ajena, la que se tenga abierta sigue abierta
        if self.client.is_none() || self.host.is_none() || self.in_own_game() {
            self.close_host();
        }
        self.client = None;
        self.sounds.rain(0.0);
        (self.rain, self.r.rain, self.lightning) = (0.0, 0.0, 0.0);
        self.thunders.clear();
        self.friends_ui.open = false;
        self.end_film();
        // Cierra el micrófono
        self.audio = Default::default();
        self.speaking.clear();
        self.voices = false;
        self.grab(false);
        self.screen = match reason {
            Some(r) => Screen::Error(r),
            None => Screen::Main,
        };
    }

    /// Cierra la partida que se aloja (o la llamada a la de otro).
    fn close_host(&mut self) {
        if let Some(mut h) = self.host.take() {
            h.stop.store(true, Ordering::Relaxed);
            if let Some(t) = h.thread.take() {
                let _ = t.join();
            }
        }
        // Al final, para que lleguen las despedidas
        self.tunnel = None;
    }

    /// Se juega en la partida que se aloja, y no en la de otro.
    fn in_own_game(&self) -> bool {
        let (Some(c), Some(h)) = (&self.client, &self.host) else { return false };
        c.server.ip().is_loopback() && c.server.port() == h.port
    }

    /// ¿Juego en mi partida sin nadie más? Entonces los menús la paran.
    fn alone(&self) -> bool {
        self.in_own_game() && self.host.as_ref().is_some_and(|h| h.live.humans.load(Ordering::Relaxed) == 1)
    }

    fn training(&self) -> bool {
        self.host.as_ref().is_some_and(|h| h.training)
    }

    /// Equipamiento elegido. La pistola solo cuenta en el entrenamiento.
    fn loadout(&self) -> Loadout {
        let [short, long, pistol] = self.settings.guns;
        Loadout { class: 1, perk: self.settings.perk, guns: [short, long, if self.training() { pistol } else { 255 }] }
    }

    /// Número (desde 1) del arma que se lleva en la mano en el entrenamiento.
    fn training_gun(&self) -> usize {
        let g = self.client.as_ref().and_then(|c| c.pred.as_ref()).map(|p| p.guns[(p.slot as usize).min(2)]);
        TRAINING_GUNS.iter().position(|&x| Some(x) == g).map_or(0, |k| k + 1)
    }

    /// Abre una partida en este equipo; con un modo, es un entrenamiento a solas.
    fn start_host(&mut self, training: Option<Mode>) {
        self.settings.last_play = training.map_or("partida".into(), |m| format!("entreno:{}", m.short()));
        self.settings.save();
        if training.is_some() {
            self.close_host();
        }
        if self.host.is_none() && !self.open_host(training) {
            return;
        }
        let port = self.host.as_ref().map_or(0, |h| h.port);
        self.connect_to((std::net::Ipv4Addr::LOCALHOST, port).into());
    }

    fn host_config(&self) -> ServerConfig {
        let modes: Vec<Mode> = self.settings.host_modes.iter().filter_map(|m| Mode::parse(m)).collect();
        ServerConfig {
            name: clean_name(&self.settings.host_name, 32),
            port: self.settings.host_port,
            max_players: self.settings.host_max as usize,
            modes: if modes.is_empty() { vec![Mode::Tdm] } else { modes },
            bots: if self.settings.host_bots == 1 { 2 } else { self.settings.host_bots as usize },
            bot_skill: deia::server::bot_skill_of(self.settings.host_bot_skill),
            allied_nation: self.settings.host_nation,
            arms: self.settings.host_arms,
            mortar: self.settings.host_shells,
            radio: self.settings.host_shells > 1,
            weather: self.settings.host_weather,
            maps: self.settings.host_maps.iter().map(|&m| m as u32).collect(),
            shuffle: true,
            // Con bots se puede empezar a jugar solo
            min_players: if self.settings.host_bots > 0 { 1 } else { 2 },
            wait_humans: true,
            scene: self.own_maps.1.iter().find(|m| m.name == self.settings.host_scene).map(|m| (m.file.clone(), m.scale)),
            ..Default::default()
        }
    }

    /// Abre la partida sin entrar en ella: desde ese momento los amigos ya pueden
    /// jugar con el código, esté o no dentro quien la aloja.
    fn open_host(&mut self, training: Option<Mode>) -> bool {
        let mut cfg = self.host_config();
        if let Some(m) = training {
            cfg = ServerConfig { training: true, port: 0, modes: vec![m], bots: 7, bot_skill: deia::server::bot_skill_of(0), min_players: 1, maps: vec![(self.settings.host_map as u32).min(deia::world::MAPS.len() as u32 - 1)], ..cfg };
        }
        if let Some(Err(e)) = cfg.scene.as_ref().map(|(f, k)| deia::mapas::open(f, *k)) {
            self.screen = Screen::Error(format!("El mapa «{}» no se puede abrir.\n{e}", self.settings.host_scene));
            return false;
        }
        match spawn_listen_server(cfg) {
            Ok((port, stop, thread, live)) => {
                self.host = Some(Host { stop, thread: Some(thread), training: training.is_some(), port, live });
                self.tunnel = training.is_none().then(|| Tunnel::host(port, deia::tunel::new_code()));
                true
            }
            Err(e) => {
                self.screen = Screen::Error(format!(
                    "No se pudo abrir el puerto {}: {e}\n¿Hay otro servidor abierto en este equipo? Prueba con otro puerto.",
                    self.settings.host_port
                ));
                false
            }
        }
    }

    // ------------------------------------------------------------------
    // Menús
    // ------------------------------------------------------------------

    fn menu_camera(&self) -> Cam {
        let t = self.clock * 0.12;
        if self.world.map_id == deia::world::FARM {
            // Desde el camino, con la casa y el granero al fondo
            let eye = v3(-3.5 + 0.8 * t.sin(), 3.0 + 0.25 * (t * 0.7).cos(), -36.0 + 1.5 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(0.5 + 1.5 * (t * 0.6).sin(), 4.6, 4.0) - eye).norm(), up: V3::UP, fov: 62.0 };
        }
        if self.world.map_id == deia::world::ROSTOV {
            // En el muelle, con el carguero preso en el hielo
            let eye = v3(-27.0 + 0.6 * t.sin(), 2.2 + 0.15 * (t * 0.7).cos(), -13.2 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(4.0 + 1.2 * (t * 0.6).sin(), 3.2, 2.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::ALAMEIN {
            // Desde una duna, con el apeadero
            let eye = v3(-21.0 + 0.6 * t.sin(), 2.1 + 0.15 * (t * 0.7).cos(), -11.0 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(2.0 + 1.2 * (t * 0.6).sin(), 2.6, 7.0) - eye).norm(), up: V3::UP, fov: 64.0 };
        }
        if self.world.map_id == deia::world::LENINGRAD {
            // En la avenida, entre tranvías
            let eye = v3(-31.0 + 0.6 * t.sin(), 2.0 + 0.15 * (t * 0.7).cos(), 1.6 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(8.0 + 1.2 * (t * 0.6).sin(), 4.4, -4.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::VILLERS {
            // Al pie de la columna de tanques
            let eye = v3(-4.4 + 0.6 * t.sin(), 2.0 + 0.15 * (t * 0.7).cos(), -52.0 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(2.0 + 1.2 * (t * 0.6).sin(), 3.4, 0.0) - eye).norm(), up: V3::UP, fov: 62.0 };
        }
        if self.world.map_id == deia::world::RHINE {
            // En la plaza del mercado
            let eye = v3(8.5 + 0.6 * t.sin(), 2.0 + 0.15 * (t * 0.7).cos(), -11.4 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(-16.0 + 1.2 * (t * 0.6).sin(), 4.8, 9.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::PAMPLONA {
            // En la plaza Consistorial, delante del Ayuntamiento
            let eye = v3(-3.2 + 0.6 * t.sin(), 1.9 + 0.15 * (t * 0.7).cos(), 15.2 + 0.4 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(6.0 + 1.0 * (t * 0.6).sin(), 7.6, 32.0) - eye).norm(), up: V3::UP, fov: 70.0 };
        }
        if self.world.map_id == deia::world::LAKE {
            // En la orilla, con la isla y los pisos detrás
let eye = v3(38.0 + 0.8 * t.sin(), 2.1 + 0.15 * (t * 0.7).cos(), -23.0 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(20.0 + 1.2 * (t * 0.6).sin(), 2.6, 4.0) - eye).norm(), up: V3::UP, fov: 68.0 };
        }
        if self.world.map_id == deia::world::BURGUNDY {
            // En la plaza, con el mercado y los tejados de colores
            let eye = v3(-13.0 + 0.6 * t.sin(), 2.0 + 0.15 * (t * 0.7).cos(), -15.0 + 0.6 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(3.0 + 1.2 * (t * 0.6).sin(), 4.4, 8.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::BRECOURT {
            // Detrás de un obús, con el prado delante
            let eye = v3(-10.6 + 0.3 * t.sin(), 1.6 + 0.12 * (t * 0.7).cos(), 3.6 + 0.4 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(-14.5 + 0.8 * (t * 0.6).sin(), 0.7, -6.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::STATION {
            // Desde la pasarela, sobre los trenes
            let eye = v3(-26.6 + 0.3 * t.sin(), 6.6 + 0.2 * (t * 0.7).cos(), 8.0 + 1.5 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(2.0 + 1.5 * (t * 0.6).sin(), 3.6, -12.0) - eye).norm(), up: V3::UP, fov: 66.0 };
        }
        if self.world.map_id == deia::world::MERE {
            // Desde la plaza, con el paracaídas en la torre
            let eye = v3(-11.0 + 0.8 * t.sin(), 1.9 + 0.2 * (t * 0.7).cos(), -27.5 + 1.0 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(1.5 + 1.5 * (t * 0.6).sin(), 9.4, -4.0) - eye).norm(), up: V3::UP, fov: 64.0 };
        }
        if self.world.map_id == deia::world::TUNIS {
            // Desde una azotea, hacia la cúpula y el alminar
            let eye = v3(-14.5 + 0.8 * t.sin(), 5.3 + 0.2 * (t * 0.7).cos(), -29.0 + 1.0 * (t * 0.5).sin());
            return Cam { eye, fwd: (v3(-36.0 + 1.5 * (t * 0.6).sin(), 7.6, 6.0) - eye).norm(), up: V3::UP, fov: 62.0 };
        }
        // En la calle mayor, mirando a la iglesia, con un vaivén lento
        let eye = v3(-2.6 + 0.8 * t.sin(), 2.1 + 0.25 * (t * 0.7).cos(), -46.0 + 1.5 * (t * 0.5).sin());
        Cam { eye, fwd: (v3(0.6 + 1.5 * (t * 0.6).sin(), 7.5, 30.0) - eye).norm(), up: V3::UP, fov: 62.0 }
    }

    /// El mapa sin nadie dentro, visto desde `cam`.
    fn scenery(&mut self, cam: &Cam) {
        self.r.begin(cam, self.clock);
        let mut dg = std::mem::take(&mut self.dg);
        dg.clear();
        for s in self.world.bomb_sites.iter() {
            geo::bomb_site(&mut dg, *s);
        }
        for t in 0..2u8 {
            geo::flag(&mut dg, self.world.flag_bases[t as usize], t, self.clock, true);
        }
        planes(&mut dg, self.clock, self.world.half);
        self.r.opaque(&dg);
        self.dg = dg;
        let mut pg = std::mem::take(&mut self.pg);
        pg.clear();
        cielo::wrecks(&mut pg, cam, self.clock, self.world.half);
        fires(&mut pg, &self.world, cam, self.clock);
        snowfall(&mut pg, self.world.map_id, &self.roofs, cam, self.clock);
        self.r.transparent(&pg, cam.eye);
        self.pg = pg;
        self.r.end();
        self.r.finish();
    }

    fn menu_background(&mut self) {
        let cam = self.menu_camera();
        self.scenery(&cam);
        // Velo suave arriba para que el título se lea sobre el cielo
        let (sw, sh) = (screen_width(), screen_height());
        for k in 0..24 {
            let a = 0.3 * (1.0 - k as f32 / 24.0);
            draw_rectangle(0.0, k as f32 * 8.0, sw, 8.0, Color::new(0.05, 0.12, 0.2, a));
        }
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.03, 0.06, 0.12));
    }

    fn title(&self) {
        let cx = screen_width() / 2.0;
        let size = (screen_width() / 14.0).min(78.0);
        title_c("Eginbeharraren deia", cx, 112.0, size, Color::new(1.0, 0.98, 0.92, 1.0));
        // El panel de ajustes llega hasta aquí arriba
        if !matches!(self.screen, Screen::Options | Screen::Friends) {
            txt_c("Multijugador · 1944", cx, 150.0, 24.0, Color::new(1.0, 0.97, 0.9, 0.95));
        }
    }

    fn screen_main(&mut self) {
        self.menu_background();
        self.title();
        let cx = screen_width() / 2.0;
        if self.update_card(cx) {
            return;
        }
        let w = 360.0;
        if button(Rect::new(cx - w / 2.0, 178.0, w, 54.0), "Jugar ya") {
            return self.play_again();
        }
        let last = self.last_play();
        let size = fit(FontKind::Ui, &last, 18.0, w + 120.0);
        let wide = text_w(&last, size) + 24.0;
        round_rect(Rect::new(cx - wide / 2.0, 238.0, wide, 25.0), 8.0, Color::new(0.04, 0.08, 0.08, 0.7));
        txt_c(&last, cx, 256.0, size, CREAM);
        let mut y = 272.0;
        let mut b = |label: &str| {
            let r = Rect::new(cx - w / 2.0, y, w, 50.0);
            y += 60.0;
            button(r, label)
        };
        let friends = self.friends_label();
        let join = b("Unirse a una partida");
        let host = b(if self.host.is_some() { "Tu partida abierta" } else { "Crear partida" });
        let training = b("Entrenamiento");
        let quit = {
            let half = |k: f32, label: &str| button(Rect::new(cx - w / 2.0 + k * (w / 2.0 + 4.0), y, w / 2.0 - 4.0, 50.0), label);
            if half(0.0, &friends) {
                self.focus = 0;
                self.screen = Screen::Friends;
            }
            if half(1.0, "Ajustes") {
                self.focus = 0;
                self.screen = Screen::Options;
            }
            y += 60.0;
            let quit = button(Rect::new(cx - w / 2.0, y, w, 50.0), "Salir");
            y += 60.0;
            quit
        };
        txt_c(&format!("Jugador: {}", self.settings.name), cx, y + 20.0, 20.0, DIM);
        txt_r(&format!("v{}", deia::update::VERSION), screen_width() - 14.0, screen_height() - 14.0, 16.0, DIM);
        self.update_notice(cx, y + 50.0);
        if join {
            self.scanner = Some(LanScanner::new());
            self.focus = 0;
            self.screen = Screen::Join;
        }
        if host {
            self.focus = 0;
            self.screen = Screen::Host;
        }
        if training {
            self.screen = Screen::Training;
        }
        if quit {
            std::process::exit(0);
        }
    }

    /// Lo último que se jugó, para el botón «Jugar ya».
    fn last_play(&self) -> String {
        let entreno = self.settings.last_play.starts_with("entreno");
        let map = match self.settings.host_maps.as_slice() {
            _ if !self.settings.host_scene.is_empty() => self.settings.host_scene.clone().into(),
            _ if entreno => lang::tr(deia::world::MAPS[self.settings.host_map as usize % deia::world::MAPS.len()]),
            [one] => lang::tr(deia::world::MAPS[*one as usize % deia::world::MAPS.len()]),
            many => lang::tr(&format!("{} mapas, al azar", many.len())).to_string().into(),
        };
        let modes = |m: &str| m.split(',').filter_map(Mode::parse).map(|m| lang::tr(m.name())).collect::<Vec<_>>().join(", ");
        match self.settings.last_play.split_once(':') {
            _ if self.host.is_some() => lang::tr("Tu partida abierta"),
            Some(("entreno", m)) => format!("{} · {} · {map}", lang::tr("Entrenamiento"), modes(m)),
            Some(("unir", code)) => format!("{} · {code}", lang::tr("Unirse a una partida")),
            _ => format!("{} · {map}", modes(&self.settings.host_modes.join(","))),
        }
    }

    fn play_again(&mut self) {
        let last = self.settings.last_play.clone();
        match last.split_once(':') {
            // Con la partida abierta puede haber amigos dentro: no se cierra
            _ if self.host.is_some() => self.start_host(None),
            Some(("entreno", m)) => self.start_host(Some(Mode::parse(m).unwrap_or(Mode::Tdm))),
            Some(("unir", code)) => self.join(code),
            _ => self.start_host(None),
        }
    }

    /// Entra en la partida de un código o de una dirección.
    fn join(&mut self, text: &str) {
        self.settings.name = clean_name(&self.settings.name, 20);
        let code = deia::tunel::parse_code(text);
        // Con puntos, una dirección; si no, un código mal copiado
        let addr = resolve(text).filter(|_| code.is_none() && text.contains(['.', ':']));
        if code.is_none() && addr.is_none() {
            self.screen = Screen::Error("Ese código no es válido: son tres palabras y un número, como mendi-itsaso-haize-42.".into());
            return;
        }
        self.settings.last_address = code.clone().unwrap_or(text.to_string());
        self.settings.last_play = format!("unir:{}", self.settings.last_address);
        self.settings.save();
        self.scanner = None;
        if let Some(a) = addr {
            self.connect_to(a);
        } else if let Some(code) = code {
            self.close_host();
            self.tunnel = Some(Tunnel::join(code));
            self.screen = Screen::Calling;
        }
    }

    /// Aviso de versión nueva en el centro del menú, nada más abrir el juego.
    /// Tapa los botones hasta que se actualiza o se deja para luego.
    fn update_card(&mut self, cx: f32) -> bool {
        use deia::update::State;
        let Some(u) = self.updater.as_ref() else { return false };
        let state = u.get();
        if self.update_later || matches!(state, State::Checking | State::UpToDate) {
            return false;
        }
        if !self.update_seen {
            self.update_seen = true;
            self.sounds.play(&self.sounds.whistle, 0.25);
        }
        let r = Rect::new(cx - 340.0, 214.0, 680.0, 330.0);
        // El marco late para que no pase desapercibido
        let beat = 0.5 + 0.5 * (self.clock * 3.5).sin();
        for k in 0..5 {
            let g = k as f32 * 4.0;
            round_rect(Rect::new(r.x - g, r.y - g, r.w + 2.0 * g, r.h + 2.0 * g), 14.0 + g, with_alpha(GOLD, 0.05 + 0.13 * beat));
        }
        round_rect(Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), 12.0, GOLD);
        round_rect(r, 10.0, Color::new(0.07, 0.08, 0.07, 1.0));
        let line = |t: &str, y: f32, size: f32, c: Color| txt_c(t, cx, y, fit(FontKind::Ui, t, size, r.w - 60.0), c);
        let wide = Rect::new(cx - 290.0, r.y + 222.0, 360.0, 60.0);
        let side = Rect::new(cx + 90.0, r.y + 222.0, 200.0, 60.0);
        title_c("¡Nueva versión!", cx, r.y + 66.0, 46.0, GOLD);
        match state {
            State::Available(v) => {
                line(&format!("Tienes la v{} y ya está la v{v}", deia::update::VERSION), r.y + 116.0, 28.0, CREAM);
                line("Para jugar en línea todos necesitáis la misma versión.", r.y + 154.0, 20.0, DIM);
                line("Se descarga e instala sola en un momento.", r.y + 182.0, 20.0, DIM);
                if button(wide, "Actualizar ahora") || is_key_pressed(KeyCode::Enter) {
                    u.install(v);
                } else if button(side, "Más tarde") || is_key_pressed(KeyCode::Escape) {
                    self.update_later = true;
                }
            }
            State::Working => {
                line("Descargando e instalando la versión nueva…", r.y + 130.0, 26.0, CREAM);
                let bar = Rect::new(cx - 240.0, r.y + 180.0, 480.0, 14.0);
                round_rect(bar, 7.0, Color::new(1.0, 1.0, 1.0, 0.12));
                let at = (self.clock * 0.45).fract() * (bar.w - 120.0);
                round_rect(Rect::new(bar.x + at, bar.y, 120.0, bar.h), 7.0, GOLD);
            }
            State::Installed(since) => {
                line("Actualizado. Reiniciando el juego…", r.y + 140.0, 28.0, CREAM);
                if since.elapsed().as_secs_f32() > 1.5 {
                    deia::update::reopen();
                    std::process::exit(0);
                }
            }
            // El instalador de Windows cambia el .exe con el juego cerrado y lo vuelve a abrir
            State::Handed => std::process::exit(0),
            State::Failed(how) => {
                line("No se pudo actualizar. Hazlo a mano:", r.y + 120.0, 26.0, Color::new(1.0, 0.6, 0.4, 1.0));
                line(&how, r.y + 164.0, 20.0, CREAM);
                if button(Rect::new(cx - 150.0, wide.y, 300.0, 60.0), "Volver") || is_key_pressed(KeyCode::Escape) {
                    self.update_later = true;
                }
            }
            State::Checking | State::UpToDate => {}
        }
        true
    }

    /// Si se dejó para luego, un botón que late bajo el menú principal.
    fn update_notice(&mut self, cx: f32, y: f32) {
        let Some(deia::update::State::Available(v)) = self.updater.as_ref().map(|u| u.get()) else { return };
        let beat = 0.5 + 0.5 * (self.clock * 3.5).sin();
        let r = Rect::new(cx - 210.0, y - 12.0, 420.0, 50.0);
        round_rect(Rect::new(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0), 12.0, with_alpha(GOLD, 0.25 + 0.65 * beat));
        if button(r, &format!("Hay una versión nueva: v{v}")) {
            self.update_later = false;
        }
    }

    fn screen_join(&mut self) {
        self.menu_background();
        self.title();
        if let Some(s) = self.scanner.as_mut() {
            s.poll();
        }
        let cx = screen_width() / 2.0;
        let w = 720.0f32.min(screen_width() - 40.0);
        let x = cx - w / 2.0;
        panel(Rect::new(x - 20.0, 180.0, w + 40.0, 470.0), 0.8);
        text_field(Rect::new(x, 220.0, 300.0, 40.0), "Tu nombre", &mut self.settings.name, 1, &mut self.focus, 20, any_char);

        text_field(Rect::new(x, 304.0, 420.0, 40.0), "Código de la partida", &mut self.settings.last_address, 2, &mut self.focus, 60, addr_char);
        if small_button(Rect::new(x + 432.0, 304.0, 130.0, 40.0), "Pegar") {
            if let Some(t) = macroquad::miniquad::window::clipboard_get() {
                self.settings.last_address = t.chars().filter(|c| addr_char(*c)).take(60).collect::<String>().trim().to_string();
            }
        }
        let go = small_button(Rect::new(x + w - 146.0, 304.0, 146.0, 40.0), "Entrar") || (self.focus == 2 && is_key_pressed(KeyCode::Enter));
        let s = "El código te lo pasa quien crea la partida. También vale una dirección IP.";
        txt(s, x, 368.0, fit(FontKind::Ui, s, 18.0, w), DIM);

        txt("Partidas en tu red local", x, 412.0, 24.0, CREAM);
        let found: Vec<(std::net::SocketAddr, ServerInfo)> =
            self.scanner.as_ref().map(|s| s.found.iter().map(|f| (f.0, f.1.clone())).collect()).unwrap_or_default();
        let mut chosen = None;
        if found.is_empty() {
            txt("Buscando…", x, 444.0, 20.0, DIM);
        }
        for (k, (addr, info)) in found.iter().take(3).enumerate() {
            let r = Rect::new(x, 426.0 + k as f32 * 44.0, w, 38.0);
            let hover = mando::hover(r);
            draw_rectangle(r.x, r.y, r.w, r.h, if hover { Color::new(0.5, 0.42, 0.25, 0.8) } else { Color::new(0.1, 0.1, 0.08, 0.8) });
            txt(&info.name, r.x + 10.0, r.y + 26.0, 22.0, CREAM);
            txt_r(&format!("{} · {}/{} · {}", lang::tr(info.mode.name()), info.players, info.max, addr), r.x + r.w - 10.0, r.y + 26.0, 20.0, DIM);
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                chosen = Some(*addr);
            }
        }
        let back = small_button(Rect::new(x + w - 120.0, 580.0, 120.0, 40.0), "Volver") || is_key_pressed(KeyCode::Escape);
        if go {
            let text = self.settings.last_address.trim().to_string();
            return self.join(&text);
        }
        if let Some(a) = chosen {
            self.settings.name = clean_name(&self.settings.name, 20);
            self.settings.save();
            self.scanner = None;
            self.connect_to(a);
        } else if back {
            self.settings.save();
            self.scanner = None;
            self.screen = Screen::Main;
        }
    }

    fn screen_host(&mut self) {
        self.menu_background();
        self.title();
        let cx = screen_width() / 2.0;
        let w = 880.0f32.min(screen_width() - 60.0);
        // Dos columnas
        let col = (w - 40.0) / 2.0;
        let x = cx - w / 2.0;
        let x2 = x + col + 40.0;
        panel(Rect::new(x - 20.0, 172.0, w + 40.0, 530.0), 0.8);
        text_field(Rect::new(x, 208.0, col, 38.0), "Nombre de la partida", &mut self.settings.host_name, 3, &mut self.focus, 32, any_char);
        // El código para los amigos, antes incluso de empezar
        txt("Código para tus amigos", x2, 202.0, 18.0, DIM);
        let before = self.host_config();
        match self.tunnel.as_ref().map(|t| t.code.clone()) {
            None => {
                if button(Rect::new(x2, 208.0, col, 38.0), "Generar código") {
                    self.open_host(None);
                }
            }
            Some(code) => {
                round_rect(Rect::new(x2, 208.0, col - 214.0, 38.0), 6.0, Color::new(0.0, 0.0, 0.0, 0.45));
                txt(&code, x2 + 10.0, 234.0, fit(FontKind::Ui, &code, 20.0, col - 234.0), GOLD);
                if small_button(Rect::new(x2 + col - 206.0, 211.0, 100.0, 32.0), if get_time() - self.copied < 2.0 { "Copiado" } else { "Copiar" }) {
                    macroquad::miniquad::window::clipboard_set(&code);
                    self.copied = get_time();
                }
                if small_button(Rect::new(x2 + col - 98.0, 211.0, 98.0, 32.0), "Cerrar") {
                    self.close_host();
                }
            }
        }
        let d = stepper(x, 256.0, col, "Jugadores máximos", &self.settings.host_max.to_string());
        self.settings.host_max = (self.settings.host_max as i32 + d).clamp(2, MAX_PLAYERS as i32) as u8;
        let bots = if self.settings.host_bots == 0 { "Sin bots".to_string() } else { format!("Hasta {}", self.settings.host_bots) };
        let d = stepper(x, 292.0, col, "Bots", &bots);
        // «Hasta 1» contándote a ti sería ninguno: de 0 se pasa a 2
        let step = if d > 0 && self.settings.host_bots == 0 || d < 0 && self.settings.host_bots <= 2 { 2 * d } else { d };
        self.settings.host_bots = (self.settings.host_bots as i32 + step).clamp(0, MAX_PLAYERS as i32 - 1) as u8;
        let levels = ["Novatos", "Regulares", "Veteranos", "Élite"];
        let d = stepper(x, 328.0, col, "Nivel de los bots", levels[self.settings.host_bot_skill.min(3) as usize]);
        self.settings.host_bot_skill = (self.settings.host_bot_skill as i32 + d).clamp(0, 3) as u8;
        self.nation_stepper(x, 364.0, col);
        let shells = ["Ninguna", "Solo se ve y se oye", "Con daño"];
        let d = stepper(x, 400.0, col, "Artillería", shells[self.settings.host_shells.min(2) as usize]);
        self.settings.host_shells = (self.settings.host_shells as i32 + d).rem_euclid(3) as u8;
        let kind = self.settings.host_arms % arms::ANY_ARMY;
        let d = stepper(x2, 328.0, col, "Armas", arms::NAMES[kind as usize]);
        let kind = (kind as i32 + d).rem_euclid(arms::COUNT as i32) as u8;
        let any = (self.settings.host_arms >= arms::ANY_ARMY) ^ (stepper(x2, 364.0, col, "De qué ejército", if self.settings.host_arms >= arms::ANY_ARMY { "De cualquiera" } else { "Del tuyo" }) != 0);
        self.settings.host_arms = kind + any as u8 * arms::ANY_ARMY;
        self.settings.host_weather ^= stepper(x2, 400.0, col, "Tiempo", if self.settings.host_weather { "Llueve y escampa" } else { "Siempre despejado" }) != 0;
        self.pick_host_map(Rect::new(x2, 256.0, col, 66.0), Rect::new(x, 442.0, w, 44.0), true);

        let line = |s: &str, y: f32, size: f32, c: Color| txt(s, x, y, fit(FontKind::Ui, s, size, w), c);
        line("Modos (al acabar se salta al azar entre los que marques):", 507.0, 20.0, CREAM);
        let mode_w = (w - 24.0) / 3.0;
        for (k, m) in Mode::ALL.iter().enumerate() {
            let on = self.settings.host_modes.iter().position(|s| s == m.short());
            let r = Rect::new(x + (k % 3) as f32 * (mode_w + 12.0), 515.0 + (k / 3) as f32 * 35.0, mode_w, 30.0);
            let over = mando::hover(r);
            round_rect(r, 6.0, Color::new(0.03, 0.07, 0.07, if over { 0.9 } else { 0.55 }));
            ajustes::tick(Rect::new(r.x + 3.0, r.y + 3.0, 24.0, 24.0), on.is_some());
            txt(m.name(), r.x + 36.0, r.y + 21.0, fit(FontKind::Ui, m.name(), 19.0, r.w - 64.0), CREAM);
            if over && is_mouse_button_pressed(MouseButton::Left) {
                if on.is_none() {
                    self.settings.host_modes.push(m.short().to_string());
                } else if self.settings.host_modes.len() > 1 {
                    self.settings.host_modes.retain(|s| s != m.short());
                }
            }
        }
        // Lo que se cambie con la partida abierta le llega al momento
        let now = self.host_config();
        if let Some(h) = self.host.as_ref().filter(|_| now != before) {
            *h.live.news.lock().unwrap() = Some(now);
        }
        match (&self.host, self.tunnel.as_ref().map(|t| t.state())) {
            (Some(h), Some(state)) => {
                let s = match state {
                    TunnelState::Ready(_) => format!("Partida abierta. Jugadores dentro: {}. Pueden empezar sin ti.", h.live.humans.load(Ordering::Relaxed)),
                    TunnelState::Waiting => "Preparando el código para jugar por internet…".to_string(),
                    TunnelState::Failed => "Sin conexión a internet: solo se puede entrar desde tu red local.".to_string(),
                };
                line(&s, 603.0, 17.0, GOLD);
            }
            _ => line("Al generar el código se abre la partida: tus amigos ya pueden entrar y jugar, aunque tú no hayas entrado.", 603.0, 17.0, DIM),
        }
        line("En la misma red local te verán automáticamente en «Unirse a una partida».", 623.0, 17.0, DIM);
        let go = button(Rect::new(x, 636.0, 300.0, 50.0), if self.host.is_some() { "Entrar en la partida" } else { "Crear y entrar" });
        let back = button(Rect::new(x + w - 200.0, 636.0, 200.0, 50.0), "Volver") || is_key_pressed(KeyCode::Escape);
        if go {
            self.settings.save();
            self.start_host(None);
        } else if back {
            self.settings.save();
            self.screen = Screen::Main;
        }
    }

    /// Foto del mapa `k` (el siguiente al último, todos), recortada a `r`.
    fn map_photo(&self, r: Rect, k: usize) {
        let (tw, th) = (self.map_photos.width(), self.map_photos.height());
        let cell = if k < deia::world::MAPS.len() { Rect::new((k % 3) as f32 * 480.0, (k / 3) as f32 * 270.0, 480.0, 270.0) } else { Rect::new(0.0, 0.0, tw, th) };
        let h = (cell.w * r.h / r.w).min(cell.h);
        let source = Some(Rect::new(cell.x, cell.y + (cell.h - h) / 2.0, cell.w, h));
        draw_texture_ex(&self.map_photos, r.x, r.y, WHITE, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), source, ..Default::default() });
    }

    /// Elegir mapa: la foto grande en `big` y todas en la tira `strip`; con `all`, también todos al azar. Devuelve el elegido.
    /// Tira de fotos con los mapas de `on` marcados; devuelve el que se pulsa. Con `all` hay una
    /// para todos y, con `own`, al final van los propios y un botón para añadir otro.
    fn map_picker(&self, big: Option<Rect>, strip: Rect, all: bool, own: bool, on: &[usize]) -> Option<usize> {
        let base = deia::world::MAPS.len() + all as usize;
        let mine: &[OwnMap] = if own { &self.own_maps.1 } else { &[] };
        let n = base + mine.len() + own as usize;
        let (mut picked, mut over) = (None, None);
        let photo = |r: Rect, k: usize| {
            if k < base {
                return self.map_photo(r, k);
            }
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.16, 0.27, 0.25, 1.0));
            // Un mapa propio no tiene foto: su inicial
            let letter = mine.get(k - base).and_then(|m| m.name.chars().next()).map_or("+".into(), |c| c.to_uppercase().to_string());
            let size = (r.h * 0.7).min(60.0);
            txt_c(&letter, r.x + r.w / 2.0, r.y + r.h / 2.0 + size * 0.34, size, CREAM);
        };
        let w = (strip.w + 6.0) / n as f32 - 6.0;
        for k in 0..n {
            let r = Rect::new(strip.x + k as f32 * (w + 6.0), strip.y, w, strip.h);
            let hover = mando::hover(r);
            draw_rectangle(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, if on.contains(&k) { GOLD } else { with_alpha(CREAM, if hover { 0.7 } else { 0.0 }) });
            photo(r, k);
            if hover {
                over = Some(k);
                if is_mouse_button_pressed(MouseButton::Left) {
                    picked = Some(k);
                }
            }
        }
        // Sin el ratón encima se enseña lo elegido; si son varios, todos
        let several = on.len() > 1;
        let shown = over.unwrap_or(if several { deia::world::MAPS.len() } else { on.first().copied().unwrap_or(0) });
        let big = big.unwrap_or(Rect::new(strip.x, strip.y + strip.h + 6.0, strip.w, 34.0));
        if big.h > 34.0 {
            photo(big, shown);
        }
        draw_rectangle(big.x, big.y + big.h - 34.0, big.w, 34.0, Color::new(0.04, 0.08, 0.08, 0.78));
        let count = format!("{} mapas, al azar", on.len());
        let name: &str = match deia::world::MAPS.get(shown) {
            Some(m) => m,
            None if over.is_none() && several && on.len() < deia::world::MAPS.len() => count.as_str(),
            None if shown > 254 => "El mismo mapa",
            None if shown < base => "Todos, al azar",
            None => mine.get(shown - base).map_or("Añadir un mapa tuyo (.glb de Blender)", |m| &m.name),
        };
        txt_c(name, big.x + big.w / 2.0, big.y + big.h - 10.0, fit(FontKind::Ui, name, 22.0, big.w - 20.0), CREAM);
        picked
    }

    /// Mapas para la partida que se aloja (varios, y se salta al azar entre ellos) o, para
    /// entrenar, uno. Los propios van solos: a quien está dentro no se le puede mandar otro.
    fn pick_host_map(&mut self, big: Rect, strip: Rect, several: bool) {
        // Se mira la carpeta cada dos segundos: basta con dejar el archivo dentro
        if get_time() - self.own_maps.0 > 2.0 {
            self.own_maps = (get_time(), deia::model::own_maps());
        }
        let maps = deia::world::MAPS.len();
        let base = maps + several as usize;
        let mine = self.own_maps.1.iter().position(|m| m.name == self.settings.host_scene);
        let all = self.settings.host_maps.len() == maps;
        let on: Vec<usize> = match mine {
            Some(k) => vec![base + k],
            None if !several => vec![self.settings.host_map as usize],
            None if all => (0..=maps).collect(),
            None => self.settings.host_maps.iter().map(|&m| m as usize).collect(),
        };
        let Some(k) = self.map_picker(Some(big), strip, several, true, &on) else { return };
        if k >= base {
            if let Some(m) = self.own_maps.1.get(k - base) {
                self.settings.host_scene = m.name.clone();
            } else if let Some(d) = deia::model::maps_dir() {
                if std::fs::create_dir_all(&d).is_ok() {
                    if self.own_maps.1.is_empty() {
                        // Uno pequeño para empezar: se abre en Blender y se cambia
                        let _ = std::fs::write(d.join("Ejemplo.glb"), include_bytes!("../assets/modelos/ejemplo.glb"));
                    }
                    deia::update::open_outside(&d.to_string_lossy());
                }
            }
            return;
        }
        self.settings.host_scene.clear();
        let list = &mut self.settings.host_maps;
        if !several {
            self.settings.host_map = k as u8;
        } else if k == maps {
            *list = if all && mine.is_none() { vec![0] } else { (0..maps as u8).collect() };
        } else if all || mine.is_some() {
            // Con todos marcados, pulsar uno es quedarse solo con ese
            *list = vec![k as u8];
        } else if let Some(i) = list.iter().position(|&m| m as usize == k) {
            if list.len() > 1 {
                list.remove(i);
            }
        } else {
            list.push(k as u8);
            list.sort();
        }
    }

    fn nation_stepper(&mut self, x: f32, y: f32, w: f32) {
        let nats = [nation::US, nation::UK, nation::RU, nation::DE];
        let army = if self.settings.army == 255 { self.settings.host_nation } else { self.settings.army };
        let cur = nats.iter().position(|&n| n == army).unwrap_or(0);
        let d = stepper(x, y, w, "Tu ejército", nation_name(nats[cur]));
        if d != 0 {
            self.settings.army = nats[(cur as i32 + d).rem_euclid(4) as usize];
            // Los bots aliados, del mismo; con el alemán, siguen siendo los de antes
            if self.settings.army != nation::DE {
                self.settings.host_nation = self.settings.army;
            }
        }
    }

    fn screen_training(&mut self) {
        self.menu_background();
        self.title();
        let cx = screen_width() / 2.0;
        let x = cx - 440.0;
        panel(Rect::new(x - 20.0, 172.0, 920.0, 500.0), 0.8);
        title_c("Entrenamiento", cx, 212.0, 32.0, CREAM);
        let help = ["No puedes morir y la munición no se acaba. Los bots son novatos.", "Puedes llevar cualquier arma de cualquier ejército."];
        let size = help.iter().map(|l| fit(FontKind::Ui, l, 18.0, 440.0)).fold(18.0, f32::min);
        for (k, l) in help.iter().enumerate() {
            txt(l, x, 256.0 + k as f32 * 26.0, size, DIM);
        }
        self.nation_stepper(x, 320.0, 420.0);
        self.pick_host_map(Rect::new(x + 460.0, 236.0, 420.0, 154.0), Rect::new(x, 406.0, 880.0, 50.0), false);
        txt_c("Elige un modo para empezar:", cx, 490.0, 22.0, CREAM);
        for (k, m) in Mode::ALL.iter().enumerate() {
            if button(Rect::new(x + (k % 3) as f32 * 297.0, 504.0 + (k / 3) as f32 * 52.0, 286.0, 44.0), m.name()) {
                self.settings.save();
                self.start_host(Some(*m));
            }
        }
        if small_button(Rect::new(cx - 80.0, 616.0, 160.0, 40.0), "Volver") || is_key_pressed(KeyCode::Escape) {
            self.screen = Screen::Main;
        }
    }

    fn screen_options(&mut self) {
        self.menu_background();
        self.title();
        if self.options_panel() {
            self.screen = Screen::Main;
        }
    }

    /// Código de la partida que se aloja y botón para copiarlo.
    fn code_strip(&mut self, cx: f32, y: f32) {
        let Some(t) = &self.tunnel else { return };
        let line = match t.state() {
            TunnelState::Ready(_) => format!("Código para tus amigos: {}", t.code),
            TunnelState::Waiting => "Preparando el código para jugar por internet…".to_string(),
            TunnelState::Failed => "Sin conexión a internet: solo se puede entrar desde tu red local.".to_string(),
        };
        panel(Rect::new(cx - 220.0, y, 440.0, 38.0), 0.94);
        let ready = matches!(t.state(), TunnelState::Ready(_));
        let room = if ready { 316.0 } else { 420.0 };
        txt(&line, cx - 210.0, y + 25.0, fit(FontKind::Ui, &line, 18.0, room), if ready { GOLD } else { DIM });
        if ready && small_button(Rect::new(cx + 112.0, y + 4.0, 102.0, 30.0), if get_time() - self.copied < 2.0 { "Copiado" } else { "Copiar" }) {
            macroquad::miniquad::window::clipboard_set(&t.code);
            self.copied = get_time();
        }
    }

    fn screen_message(&mut self, title: &str, msg: &str, cancel: &str) -> bool {
        self.menu_background();
        self.title();
        let cx = screen_width() / 2.0;
        panel(Rect::new(cx - 360.0, 230.0, 720.0, 240.0), 0.85);
        txt_c(title, cx, 280.0, 32.0, GOLD);
        for (k, line) in msg.lines().enumerate() {
            txt_c(line, cx, 330.0 + k as f32 * 28.0, 22.0, CREAM);
        }
        button(Rect::new(cx - 120.0, 400.0, 240.0, 50.0), cancel) || is_key_pressed(KeyCode::Escape)
    }

    // ------------------------------------------------------------------
    // Partida
    // ------------------------------------------------------------------

    fn read_input(&mut self, ads: f32, typing: bool) -> FrameInput {
        let mp: Vec2 = mouse_position().into();
        let md = self.last_mouse.map(|l| mp - l).unwrap_or(Vec2::ZERO).clamp(vec2(-250.0, -250.0), vec2(250.0, 250.0));
        self.last_mouse = Some(mp);
        let mut i = FrameInput::default();
        if self.pause || self.team_menu || self.loadout_menu || self.next.is_some() || typing {
            return i;
        }
        let snap = self.client.as_ref().and_then(|c| c.snap.as_ref());
        let fov_k = snap
            .and_then(|_| self.client.as_ref()?.pred.as_ref().map(|p| p.gun().ads_fov / self.settings.fov))
            .unwrap_or(1.0);
        let alive = snap.is_some_and(|s| s.my_alive);
        // Con los prismáticos, tan despacio como lo que acercan
        let zoom = lerp(1.0, GLASS_FOV / self.settings.fov, self.glass_t);
        let s = self.settings.sensitivity * 0.001 * lerp(1.0, fov_k * self.settings.aim_sensitivity, ads) * zoom;
        let flip = if self.settings.invert { -1.0 } else { 1.0 };
        // El mando gira a tanto por segundo; también más despacio cuanto más aumenta la mira
        let (stick, step) = (mando::look(), 3.6 * self.settings.pad_sensitivity * lerp(1.0, fov_k * 0.75, ads) * zoom.max(0.3) * get_frame_time().min(0.1));
        i.look_yaw = md.x * s + stick.x * step;
        i.look_pitch = (stick.y * step * 0.65 - md.y * s) * flip;
        use Action::*;
        let k = &self.keys;
        let walk = mando::walk();
        i.fwd = (k.down(Forward) as i32 as f32 - k.down(Back) as i32 as f32 + walk.y).clamp(-1.0, 1.0);
        i.strafe = (k.down(Right) as i32 as f32 - k.down(Left) as i32 as f32 + walk.x).clamp(-1.0, 1.0);
        if self.settings.crouch_press || mando::active() {
            if k.pressed(Crouch) {
                self.stance = (self.stance != 1) as u8;
            }
        } else if self.stance != 2 || k.pressed(Crouch) {
            self.stance = k.down(Crouch) as u8;
        }
        if k.pressed(Prone) {
            self.stance = if self.stance == 2 { 0 } else { 2 };
        }
        i.jump = k.pressed(Jump);
        if i.jump {
            self.stance = 0;
        }
        // También vale tenerla ya pulsada al echar a andar
        let start = k.pressed(Sprint) || k.pressed(Forward) && k.down(Sprint);
        self.sprint_on = i.fwd > 0.5 && if self.sprint_on { !k.pressed(Sprint) } else { start };
        i.sprint = if self.settings.sprint_press { self.sprint_on } else { k.down(Sprint) };
        if i.sprint && i.fwd > 0.5 {
            self.stance = 0;
        }
        (i.crouch, i.prone) = (self.stance == 1, self.stance == 2);
        i.fire = k.down(Fire);
        i.fire_pressed = k.pressed(Fire);
        // Correr baja el arma; quieto, esa tecla aguanta el pulso
        self.aim_on = alive && !(i.sprint && i.fwd > 0.5) && (self.aim_on != k.pressed(Aim));
        i.ads = if self.settings.aim_press && !mando::active() { self.aim_on } else { k.down(Aim) };
        i.reload = k.pressed(Reload);
        i.grenade = k.pressed(Grenade);
        i.smoke = k.pressed(Smoke);
        i.melee = k.pressed(Melee);
        i.use_key = k.down(Use);
        i.mount = k.pressed(Use);
        i.order = k.pressed(Order);
        i.charge = k.pressed(Charge);
        self.glass = alive && !i.reload && !i.grenade && !i.charge && (self.glass != k.pressed(Glass));
        i.glass = self.glass;
        if k.pressed(Gun1) {
            i.slot = Some(0);
        }
        if k.pressed(Gun2) {
            i.slot = Some(1);
        }
        let (_, wy) = mouse_wheel();
        i.next_slot = if wy < -0.1 || k.pressed(Swap) { 1 } else { -((wy > 0.1) as i8) };
        i
    }

    fn game_frame(&mut self, dt: f32) {
        // Teclas de interfaz
        let typing = self.chat.is_some();
        if typing {
            let (mut text, team) = self.chat.take().unwrap();
            while let Some(c) = get_char_pressed() {
                if !c.is_control() && text.chars().count() < 100 {
                    text.push(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                text.pop();
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                if let Some(c) = self.client.as_mut() {
                    c.send_chat(&text, team);
                }
            } else if !is_key_pressed(KeyCode::Escape) {
                self.chat = Some((text, team));
            }
        } else if !self.pause && !self.team_menu && !self.loadout_menu {
            if self.keys.pressed(Action::Chat) {
                while get_char_pressed().is_some() {}
                self.chat = Some((String::new(), false));
            } else if self.keys.pressed(Action::TeamChat) {
                while get_char_pressed().is_some() {}
                self.chat = Some((String::new(), true));
            } else if self.keys.pressed(Action::Team) {
                self.team_menu = true;
                self.grab(false);
            } else if self.keys.pressed(Action::Kit) {
                self.open_kit();
            } else if self.training() && self.keys.pressed(Action::NextGun) {
                let g = TRAINING_GUNS[self.training_gun() % TRAINING_GUNS.len()];
                let slot = slot_of(gun(g).kind);
                self.settings.guns[slot] = g;
                if let Some(c) = self.client.as_mut() {
                    c.slot = slot as u8;
                }
            } else if is_key_pressed(KeyCode::Escape) && self.changing {
                self.changing = false;
            } else if is_key_pressed(KeyCode::Escape) {
                self.pause = true;
                self.kick_list = None;
                self.voices = false;
                self.grab(false);
            }
        } else if !self.options && !self.friends_ui.open && is_key_pressed(KeyCode::Escape) {
            self.pause = false;
            self.team_menu = false;
            if self.loadout_menu {
                self.settings.save();
            }
            self.loadout_menu = false;
            self.last_mouse = None;
            self.grab(true);
        }
        // Al entrar, elegir equipamiento
        if !self.loadout_shown && self.client.as_ref().map(|c| c.snap.is_some()).unwrap_or(false) && std::env::var_os("DEIA_CAPTURA").is_none() {
            // No se abre solo (en algunos equipos dejaba el ratón atrapado):
            // se avisa de que con L se eligen las armas
            self.loadout_shown = true;
            self.announces.push((format!("Pulsa {} para cambiar de armas", self.keys.label(Action::Kit)), tone::NEUTRAL, 6.0));
            if self.client.as_ref().is_some_and(|c| bot_mates(c).1) {
                self.announces.push((format!("Pulsa {} para que los bots de tu equipo te sigan", self.keys.label(Action::Order)), tone::NEUTRAL, 9.0));
            }
        }

        let ads = self.client.as_ref().and_then(|c| c.pred.as_ref().map(|p| p.ads)).unwrap_or(0.0);
        let mut inp = self.read_input(ads, self.chat.is_some());
        // Balanceo de la mira telescópica (menos agachado, con pulso firme o
        // aguantando la respiración con Mayúsculas)
        let scoped = self.client.as_ref().and_then(|c| c.pred.as_ref()).map(|p| (p.gun().scoped() && p.ads > 0.3, p.crouch, p.perk)).unwrap_or((false, 0.0, 0));
        let hold = scoped.0 && self.keys.down(Action::Sprint) && self.breath > 0.0;
        self.breath = if hold { self.breath - dt } else { (self.breath + dt * 0.5).min(4.0) };
        let amp = if scoped.0 { 0.012 * lerp(1.0, 0.5, scoped.1) * if scoped.2 == perk::STEADY { 0.5 } else { 1.0 } * if hold { 0.15 } else { 1.0 } } else { 0.0 };
        let t = self.clock;
        let want = (amp * (t * 0.9).sin() + amp * 0.4 * (t * 2.3).sin(), amp * 0.7 * (t * 1.3).sin());
        inp.look_yaw += want.0 - self.sway.0;
        inp.look_pitch += want.1 - self.sway.1;
        self.sway = want;
        let (loadout, training) = (self.loadout(), self.training());
        if let Some(c) = self.client.as_mut() {
            (c.loadout, c.training) = (loadout, training);
        }
        // Los menús paran la partida de quien juega solo; al elegir armas para entrar, todavía no
        let chosen = self.client.as_ref().is_some_and(|c| c.ready);
        let paused = self.alone() && (self.pause || self.team_menu || self.changing || self.loadout_menu && chosen);
        if let Some(h) = &self.host {
            h.live.paused.store(paused, Ordering::Relaxed);
        }
        let mut client = self.client.take().unwrap();
        if inp.order && client.alive() {
            let (mates, _) = bot_mates(&client);
            if !mates {
                self.announces.push(("No hay bots de tu equipo cerca".into(), tone::NEUTRAL, 2.5));
            }
        }
        client.paused = paused;
        client.update(&inp, dt, &self.world);
        self.voices(&mut client, dt);
        self.film_step(&mut client, dt);
        // Las ametralladoras cambian de sitio: manda el servidor
        if let Some(s) = client.snap.as_ref().filter(|s| s.turrets.len() == self.world.turrets.len()) {
            self.world.turrets.clone_from(&s.turrets);
        }
        // Lo tapiado corta el paso también aquí: si no, la predicción lo atravesaría
        if let Some(s) = client.snap.as_ref().filter(|s| s.planks.is_empty() || s.planks.len() == self.world.gaps.len()) {
            self.world.planks.clone_from(&s.planks);
        }
        if let Status::Failed(why) = client.status.clone() {
            self.client = Some(client);
            self.leave(Some(why));
            return;
        }
        self.process_events(&client, dt);
        if let Some(p) = client.pred.as_ref() {
            // Un paso cada media zancada del balanceo al andar
            let n = (p.bob / std::f32::consts::PI).floor() as i64;
            if n != self.step_n && p.grounded && p.moving > 0.15 {
                let v = if p.prone { 0.07 } else if p.crouching { 0.14 } else if p.sprinting { 0.6 } else { 0.4 };
                let set = if p.sprinting { &self.sounds.run } else { &self.sounds.walk };
                self.sounds.play(&set[(self.rng.range(0.0, set.len() as f32) as usize).min(set.len() - 1)], v);
            }
            self.step_n = n;
            // Jadea al quedarse sin aliento, hasta que lo recupera; herido,
            // respira despacio y ronco
            let (air, hurt) = (p.stamina / p.max_stamina(), client.snap.as_ref().is_some_and(|s| s.my_alive && s.health < 45.0));
            self.winded = air < if self.winded { 0.65 } else { 0.30 };
            self.breath_t -= dt;
            if self.breath_t <= 0.0 && (self.winded || hurt) {
                let k = (self.rng.range(0.0, 3.0) as usize).min(2);
                let (set, v, every) = if hurt { (&self.sounds.weak, 0.55, 1.75) } else { (&self.sounds.breath, 0.25 + 0.3 * (1.0 - air), 0.95 + 0.5 * air) };
                self.sounds.play(&set[k], v);
                self.breath_t = every;
            }
            if self.was_grounded && !p.grounded && p.vel.y > 1.0 {
                self.sounds.play(&self.sounds.jump, 0.45);
            }
            if !p.grounded {
                self.fall = self.fall.max(-p.vel.y);
            }
            if !self.was_grounded && p.grounded {
                if self.fall > 2.5 {
                    self.sounds.play(&self.sounds.land, (self.fall / 8.0).clamp(0.3, 0.8));
                }
                self.fall = 0.0;
            }
            self.was_grounded = p.grounded;
        }
        self.client = Some(client);

        // Espectador: clic para cambiar de jugador
        let c = self.client.as_ref().unwrap();
        if !c.alive() && !self.pause && !self.team_menu && !self.loadout_menu && (is_mouse_button_pressed(MouseButton::Left) || mando::pressed(Action::Fire)) {
            self.spectate += 1;
        }

        if let Some(p) = self.client.as_ref().and_then(|c| c.pred.as_ref()) {
            let d = p.pos.y - self.stair.0;
            let hop = p.grounded && d.abs() > 0.02 && d.abs() < 0.5;
            self.stair = (p.pos.y, (self.stair.1 - if hop { d } else { 0.0 }) * (-14.0 * dt).exp());
        }
        let up = self.client.as_ref().and_then(|c| c.pred.as_ref()).is_some_and(|p| p.glass);
        self.glass_t = (self.glass_t + if up { dt * 6.0 } else { -dt * 8.0 }).clamp(0.0, 1.0);
        let cam = self.game_camera();
        self.ear = cam.eye;
        self.r.rain = self.rain;
        self.r.ink_on = self.settings.paint;
        self.render_game(&cam);
        self.r.finish();
        if self.lightning > 0.0 && !self.loadout_menu {
            // Dos fogonazos seguidos, como los de verdad
            let k = if self.lightning > 0.72 || (0.35..0.55).contains(&self.lightning) { 1.0 } else { 0.25 };
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.88, 0.93, 1.0, 0.42 * self.lightning * k));
        }
        if self.demo_camera(self.demo_step).is_none() && !self.loadout_menu {
            self.hud(&cam);
        }
        self.draw_next();
        if self.team_menu {
            self.draw_team_menu();
        }
        if self.loadout_menu {
            self.draw_loadout_menu();
        }
        if self.options {
            self.options = !self.options_panel();
        } else if self.friends_ui.open {
            self.friends_panel();
        } else if self.pause {
            self.draw_pause();
        }
    }

    /// Hace saltar una vaina hacia la derecha y arriba.
    fn eject(&mut self, pos: V3, fwd: V3, right: V3, up: V3, size: (f32, f32, bool), wait: f32) {
        if self.casings.len() >= 80 {
            self.casings.remove(0);
        }
        let floor = self.world.raycast(pos, -V3::UP, 12.0).map_or(0.0, |t| pos.y - t);
        let mut n = |a: f32, b: f32| self.rng.range(a, b);
        let vel = right * n(1.3, 2.1) + up * n(1.2, 2.0) - fwd * n(0.1, 0.6);
        let (axis, spin) = ((V3::UP + right * n(-0.6, 0.6) + fwd * n(-0.6, 0.6)).norm(), n(14.0, 30.0));
        self.casings.push(Casing { pos, vel, dir: fwd, axis, spin, floor, size, t: -wait, rebounds: 0 });
    }

    /// Los ruidos de mi arma, al compás de lo que se ve: cerrojo y recarga.
    fn reload_noises(&mut self, c: &NetClient, dt: f32) {
        let Some(p) = c.pred.as_ref() else { return };
        let g = p.gun_id();
        for (t, part) in armas::cycle_noises(g) {
            if self.shot_age - dt < t && self.shot_age >= t {
                self.sounds.part(part, 0.55);
            }
        }
        let now = p.reloading().unwrap_or(0.0);
        let last = self.reload_seen.0;
        if now > 0.0 && last == 0.0 {
            self.reload_seen.1 = p.ammo[p.slot as usize].mag == 0;
        }
        self.reload_seen.0 = now;
        let crossed = |t: f32| now > 0.0 && last < t && now >= t;
        for (t, part) in armas::reload_noises(g, self.reload_seen.1, p.rounds()) {
            if crossed(t) {
                self.sounds.part(part, 0.6);
            }
        }
        if armas::dumps_brass(g).is_some_and(crossed) {
            let (f, r) = (V3::from_yaw(c.view_yaw), V3::right_of_yaw(c.view_yaw));
            for _ in 0..p.gun().mag {
                self.eject(p.eye() + f * 0.45 - V3::UP * 0.15, f, r * 0.15, V3::UP * 0.4, armas::casing_of(g), 0.0);
            }
        }
    }

    /// Lluvia, truenos, antiaéreos y el vaho de quien respira en Stalingrado.
    fn sky_step(&mut self, c: &NetClient, dt: f32) {
        let want = c.snap.as_ref().map_or(0.0, |s| s.rain as f32 / 255.0);
        self.rain = if (want - self.rain).abs() > 0.3 { want } else { self.rain + (want - self.rain) * (dt * 2.0).min(1.0) };
        self.lightning = (self.lightning - dt * 2.2).max(0.0);
        for t in self.thunders.iter_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.sounds.play(&self.sounds.thunder, self.rng.range(0.55, 0.9));
            }
        }
        self.thunders.retain(|t| *t > 0.0);
        let covered = cielo::roof(&self.roofs, self.ear) > self.ear.y;
        self.sounds.rain(self.rain * self.settings.volume * if covered { 0.28 } else { 0.5 });
        if cielo::flak_burst(self.clock, dt) {
            let v = self.rng.range(0.03, 0.07);
            self.sounds.play(&self.sounds.explosion.0[self.rng.index(5)], v);
        }
        if let Some((at, crash)) = cielo::shot_down(self.clock, dt, self.ear, self.world.half) {
            let sound = if crash { &self.sounds.explosion } else { &self.sounds.dive };
            self.sounds.play_at(sound, if crash { 0.5 } else { 0.3 }, at, self.ear, c.view_yaw);
        }
        if deia::world::snowy(self.world.map_id) {
            // Cada cual respira a su compás, y más deprisa si corre
            let puff = |id: u8, every: f32| ((self.clock + id as f32 * 0.73) / every).floor() != ((self.clock - dt + id as f32 * 0.73) / every).floor();
            let mut mouths: Vec<(V3, V3)> = c.remotes().iter().filter(|p| p.alive && p.nation != nation::ZOMBIE && p.pos.dist(self.ear) < 25.0 && puff(p.id, if p.sprint { 1.1 } else { 2.6 })).map(|p| {
                let f = V3::from_yaw_pitch(p.yaw, p.pitch * 0.6);
                (p.pos + V3::UP * stance(1.56, 1.06, 0.52, p.crouch) + f * 0.20, f)
            }).collect();
            if let Some(p) = c.pred.as_ref().filter(|p| c.watched().is_none() && puff(c.my_id, if p.sprinting { 1.1 } else { 2.6 })) {
                mouths.push((p.eye() + p.forward() * 0.34 - V3::UP * 0.13, p.forward()));
            }
            for (at, f) in mouths {
                let n = self.fx.len();
                spray(&mut self.fx, &mut self.rng, at, 4, [0.95, 0.97, 1.0], 0.10, 0.06, 0.045, 1.1, -0.10, 0.20, 0.26);
                self.fx[n..].iter_mut().for_each(|x| x.vel += f * 0.45);
            }
        }
    }

    fn process_events(&mut self, c: &NetClient, dt: f32) {
        let me = c.my_id;
        let snap = c.snap.as_ref();
        let my_team = snap.map(|s| s.my_team).unwrap_or(0);
        let teams = snap.map(|s| s.mode.teams()).unwrap_or(false);
        let ear = c.eye().filter(|_| c.watched().is_none()).unwrap_or(self.ear);
        // Voces y golpes: se apagan con la distancia hasta no oírse, y tras una pared llegan sordos
        let voice = |w: &World, p: V3, range: f32| (1.0 - p.dist(ear) / range).clamp(0.0, 1.0).powi(2) * if w.los(ear, p) { 1.0 } else { 0.45 };
        // Lo que revienta se oye de lejos y baja poco a poco; lo demás se apaga pronto
        let boom = |p: V3, range: f32| (1.0 - p.dist(ear) / range).clamp(0.0, 1.0);
        let near = |p: V3, range: f32| boom(p, range).powi(2);
        let watched = c.watched();
        let yaw = watched.as_ref().map_or(c.view_yaw, |k| k.yaw);
        // En la repetición, a uno mismo se le ve desde fuera, como a los demás
        let own = if watched.is_some() { 255 } else { me };
        let team_of = |id: u8| snap.and_then(|s| s.players.iter().find(|p| p.id == id)).map(|p| p.team).unwrap_or(0);

        for fx in &c.local {
            match *fx {
                LocalFx::Shot { gun: g } => {
                    let take = (self.rng.range(0.0, 3.0) as usize).min(2);
                    self.sounds.play(grabado::tiro(g).map_or(&self.sounds.rocket, |k| &self.sounds.guns[k][take]), 0.85);
                    self.shot_age = 0.0;
                    self.ejected = false;
                    if let Some(p) = c.pred.as_ref().filter(|p| p.is_mounted()) {
                        self.belts.entry(p.mounted).or_default().1 += 1.0;
                    }
                }
                LocalFx::Reload { .. } => {}
                LocalFx::Ping => {
                    self.sounds.play(&self.sounds.ping, 0.7);
                    // El peine del Garand salta con la última vaina
                    if let Some(p) = c.pred.as_ref() {
                        let (f, r) = (p.forward(), p.right());
                        self.eject(p.eye() + f * 0.4 + r * 0.06 - V3::UP * 0.05, f, r * 0.4, V3::UP * 1.4, (0.008, 0.03, false), 0.03);
                    }
                }
                LocalFx::Dry => {
                    let pistol = c.pred.as_ref().is_some_and(|p| p.gun().kind == GunKind::Pistol);
                    self.sounds.part(if pistol { Pieza::SecoPistola } else { Pieza::SecoFusil }, 0.6)
                }
                LocalFx::Throw => {
                    self.sounds.play(&self.sounds.pin, 0.5);
                    self.sounds.play(&self.sounds.throw, 0.6);
                }
                LocalFx::Switch => {
                    self.shot_age = 9.0;
                    self.sounds.part(Pieza::CambiaArma, 0.5)
                }
                LocalFx::Melee => self.sounds.play(&self.sounds.swing, 0.6),
                LocalFx::Mount => self.sounds.part(Pieza::MontaFusil, 0.6),
            }
        }

        for e in &c.events {
            match e {
                Ev::Shot { shooter, from, to, gun } => {
                    let kind = deia::sim::gun(*gun).kind;
                    let rocket = kind == GunKind::Rocket;
                    if !rocket {
                        self.tracers.push((*from, *to, 0.05));
                    }
                    if kind == GunKind::Shotgun {
                        // Los demás perdigones, abiertos en torno al primero
                        let d = *to - *from;
                        let side = d.cross(V3::UP).norm();
                        for _ in 0..6 {
                            let r = d.len() * deia::sim::PELLET_CONE;
                            let q = *to + side * self.rng.range(-r, r) + V3::UP * self.rng.range(-r, r);
                            self.tracers.push((*from, q, 0.05));
                            spray(&mut self.fx, &mut self.rng, q, 2, [0.55, 0.5, 0.42], 1.8, 1.2, 0.05, 0.4, 9.0, 0.0, 1.0);
                        }
                    }
                    if *shooter != own && !rocket {
                        // La bala pasa silbando cerca
                        let seg = *to - *from;
                        let len = seg.len().max(0.01);
                        let t = ((ear - *from).dot(seg) / (len * len)).clamp(0.0, 1.0);
                        let close = (*from + seg * t).dist(ear);
                        if close < 2.5 && from.dist(ear) > 4.0 && t < 0.99 {
                            self.sounds.play(&self.sounds.whiz, 0.7 * (1.0 - close / 2.5));
                        }
                    }
                    if to.dist(ear) < 25.0 && !rocket {
                        self.sounds.play_at(&self.sounds.impact, 0.35 * near(*to, 25.0), *to, ear, yaw);
                    }
                    spray(&mut self.fx, &mut self.rng, *to, 5, [0.55, 0.5, 0.42], 2.2, 1.4, 0.07, 0.5, 9.0, 0.0, 1.0);
                    if *shooter != own {
                        self.flash.insert(*shooter, 0.05);
                        self.fired.insert(*shooter, 0.0);
                        if let Some(o) = snap.and_then(|s| s.players.iter().find(|p| p.id == *shooter && p.mounted != NO_TURRET)) {
                            self.belts.entry(o.mounted).or_default().1 += 1.0;
                        }
                        self.reloading.remove(shooter);
                        let d = from.dist(ear);
                        if let Some(wait) = armas::eject_delay(*gun).filter(|_| d < 18.0) {
                            let f = (*to - *from).norm();
                            let r = f.cross(V3::UP).norm();
                            self.eject(*from + f * 0.40 + r * 0.12 - V3::UP * 0.12, f, r, V3::UP, armas::casing_of(*gun), wait);
                        }
                        let long = kind == GunKind::Sniper;
                        if d < 25.0 || long {
                            let s = grabado::tiro(*gun).map_or(&self.sounds.rocket_at, |k| &self.sounds.guns_at[k]);
                            self.sounds.play_at(s, 0.65 * boom(*from, if long { 220.0 } else { 60.0 }), *from, ear, yaw);
                        } else {
                            let far = if deia::sim::gun(*gun).auto { &self.sounds.far_smg } else { &self.sounds.far_rifle };
                            let far = &far[*shooter as usize % far.len()];
                            self.sounds.play_at(far, 0.6 * boom(*from, 160.0), *from, ear, yaw);
                        }
                    }
                }
                Ev::Hit { shooter } if *shooter == me => {
                    // Solo la cruz en la mira: el dueño no quiere que suene
                    self.hitmarker = HIT_TIME;
                    self.hit_kill = false;
                }
                Ev::Hit { .. } => {}
                Ev::Hurt { victim, from } => {
                    let k = self.rng.index(4);
                    if *victim == own {
                        // Varios balazos del mismo sitio son un solo arco: si no, se suman y ciegan
                        self.indicators.retain(|i| i.0.dist(*from) > 3.0);
                        self.indicators.push((*from, 1.2));
                        self.shake = (self.shake + 0.3).min(1.0);
                        self.sounds.play(&self.sounds.hurt, 0.8);
                        self.sounds.play(&self.sounds.flesh[k % 3].0[2], 1.0);
                        // En una ráfaga no se queja con cada bala
                        if self.jolt.0 < 0.3 {
                            self.sounds.play(&self.sounds.ouch[k], 0.9);
                        }
                        self.jolt = (1.0, (*from - ear).flat().norm().dot(V3::right_of_yaw(yaw)));
                    } else if let Some(p) = c.remotes().iter().find(|p| p.id == *victim) {
                        let at = p.pos + V3::UP * stance(1.25, 0.85, 0.35, p.crouch);
                        let toward = (*from - at).norm();
                        spray(&mut self.fx, &mut self.rng, at + toward * 0.25, 14, [0.55, 0.04, 0.03], 2.6, 1.2, 0.07, 0.55, 9.0, 0.0, 1.0);
                        // Una nube roja que se ve de lejos
                        spray(&mut self.fx, &mut self.rng, at + toward * 0.25, 5, [0.50, 0.06, 0.05], 0.7, 0.4, 0.16, 0.35, 0.0, 1.2, 0.7);
                        self.sounds.play_at(&self.sounds.flesh[k % 3], 0.9 * voice(&self.world, at, 32.0), at, ear, yaw);
                        if p.nation != nation::ZOMBIE && self.flinch.get(victim).map_or(true, |t| *t > 0.8) {
                            self.sounds.play_at(&self.sounds.ouch_at[k], 0.8 * voice(&self.world, at, 26.0), at, ear, yaw);
                        }
                        self.flinch.insert(*victim, 0.0);
                    }
                }
                Ev::Kill { killer, victim, weapon, head, killer_name, victim_name } => {
                    self.feed.push(FeedLine {
                        killer: killer_name.clone(),
                        kteam: team_of(*killer),
                        victim: victim_name.clone(),
                        vteam: team_of(*victim),
                        weapon: *weapon,
                        head: *head,
                        ttl: 6.0,
                    });
                    if self.feed.len() > 5 {
                        self.feed.remove(0);
                    }
                    // El casco sale volando con un tiro en la cabeza
                    if let Some(p) = snap.and_then(|s| s.players.iter().find(|p| p.id == *victim)).filter(|p| *head && !p.bare && figura::has_helmet(p.nation, p.id)) {
                        let from = snap.and_then(|s| s.players.iter().find(|k| k.id == *killer)).map_or(ear, |k| k.pos + V3::UP * 1.5);
                        self.hats.push(cielo::Hat::pop(p.nation, p.pos + V3::UP * stance(1.62, 1.12, 0.6, p.crouch), from, &self.world, &mut self.rng));
                        self.popped.insert(*victim, 1.0);
                        self.corpses.iter_mut().filter(|k| k.id == *victim).for_each(|k| k.bare = true);
                    }
                    if *victim == me {
                        self.killed_by = if killer != victim { Some(killer_name.clone()) } else { None };
                        self.killer_id = if killer != victim { Some(*killer) } else { None };
                    }
                    if *killer == me && *victim != me {
                        (self.hitmarker, self.hit_kill) = (HIT_TIME * 1.4, true);
                        let t = if *head { format!("¡Disparo a la cabeza a {victim_name}!") } else { format!("Has abatido a {victim_name}") };
                        self.announces.push((t, 99, 2.5));
                    }
                }
                Ev::Explosion { pos, big } => {
                    let k = if *big { 2.0 } else { 1.0 };
                    spray(&mut self.fx, &mut self.rng, *pos, (14.0 * k) as usize, [1.0, 0.62, 0.2], 7.0 * k, 2.0, 0.35 * k, 0.35, 0.0, 1.5, 0.95);
                    spray(&mut self.fx, &mut self.rng, *pos, (26.0 * k) as usize, [0.32, 0.31, 0.29], 3.0 * k, 2.5, 0.7 * k, 2.6, -0.4, 1.3, 0.75);
                    spray(&mut self.fx, &mut self.rng, *pos, (22.0 * k) as usize, [0.35, 0.28, 0.18], 9.0, 6.0, 0.12, 1.2, 16.0, 0.0, 1.0);
                    self.sounds.play_at(&self.sounds.explosion, boom(*pos, 150.0 * k), *pos, ear, yaw);
                    self.shake = (self.shake + (1.0 - pos.dist(ear) / (30.0 * k)).max(0.0)).min(1.2);
                }
                Ev::Shell { pos, landed: false } => self.sounds.play_at(&self.sounds.incoming, 0.9 * boom(*pos, 90.0), *pos, ear, yaw),
                Ev::Shell { pos, landed: true } => {
                    // Un surtidor de tierra, y humo que se queda
                    spray(&mut self.fx, &mut self.rng, *pos, 10, [1.0, 0.62, 0.2], 5.0, 2.0, 0.45, 0.25, 0.0, 1.5, 0.95);
                    spray(&mut self.fx, &mut self.rng, *pos, 34, [0.30, 0.24, 0.16], 3.2, 13.0, 0.26, 1.5, 13.0, 0.35, 0.95);
                    spray(&mut self.fx, &mut self.rng, *pos, 24, [0.36, 0.31, 0.24], 2.4, 5.5, 0.8, 2.8, 2.0, 1.4, 0.75);
                    self.sounds.play_at(&self.sounds.explosion, boom(*pos, 190.0), *pos, ear, yaw);
                    self.shake = (self.shake + 1.3 * (1.0 - pos.dist(ear) / 38.0).max(0.0)).min(1.4);
                }
                Ev::Bolt { far } => {
                    self.lightning = 1.0;
                    self.thunders.push(*far as f32 / 10.0);
                }
                Ev::Helmet { who, from } => {
                    let head = if *who == own { ear + V3::UP * 0.1 } else if let Some(p) = c.remotes().iter().find(|p| p.id == *who) { p.pos + V3::UP * stance(1.62, 1.12, 0.6, p.crouch) } else { continue };
                    let nat = if *who == me { c.pred.as_ref().map_or(0, |p| p.nation) } else { snap.and_then(|s| s.players.iter().find(|p| p.id == *who)).map_or(0, |p| p.nation) };
                    self.hats.push(cielo::Hat::pop(nat, head, *from, &self.world, &mut self.rng));
                    self.sounds.play_at(&self.sounds.impact, 0.9 * near(head, 40.0), head, ear, yaw);
                    if *who == own {
                        self.shake = (self.shake + 0.6).min(1.2);
                        self.jolt = (1.0, 0.0);
                        self.sounds.play(&self.sounds.ping, 0.7);
                        self.announces.push(("¡El casco te ha salvado la vida!".into(), tone::ALERT, 3.5));
                    }
                }
                Ev::Idle { .. } => self.announces.push(("¿Sigues ahí? Muévete o dejarás tu sitio a otro".into(), tone::ALERT, 12.0)),
                Ev::Bounce { pos } => self.sounds.play(&self.sounds.bounce, 0.5 * near(*pos, 30.0)),
                Ev::Throw { who, pos } if *who != own => self.sounds.play(&self.sounds.throw, 0.4 * near(*pos, 25.0)),
                Ev::Reload { who, pos } if *who != own => {
                    // De los demás se oye meter la munición
                    if let Some(p) = c.remotes().iter().find(|p| p.id == *who) {
                        self.reloading.insert(*who, (p.gun, 0.0));
                        if let Some(&(_, part)) = armas::reload_noises(p.gun, false, 4).get(1) {
                            self.sounds.part(part, 0.35 * near(*pos, 20.0));
                        }
                    }
                }
                Ev::Ping { who, pos } if *who != own => self.sounds.play(&self.sounds.ping, 0.6 * near(*pos, 40.0)),
                Ev::Throw { .. } | Ev::Reload { .. } | Ev::Ping { .. } => {}
                Ev::Chat { from, team_only, name, text } => {
                    let t = team_of(*from);
                    if *team_only && (!teams || t != my_team) {
                        continue;
                    }
                    let col = if teams { team_color(t) } else { CREAM };
                    let prefix = if *team_only { lang::tr("(equipo) ") } else { String::new() };
                    // Los avisos de los bots se traducen; lo que escriben las personas, no
                    let bot = snap.map(|s| s.players.iter().any(|p| p.id == *from && p.bot)).unwrap_or(false);
                    let text = if bot { lang::tr(text) } else { text.clone() };
                    self.chat_log.push((format!("{prefix}{name}: {text}"), col, 10.0));
                    if self.chat_log.len() > 8 {
                        self.chat_log.remove(0);
                    }
                }
                Ev::Announce { text, tone } => {
                    self.announces.push((text.clone(), *tone, 4.5));
                    if self.announces.len() > 4 {
                        self.announces.remove(0);
                    }
                }
                Ev::Whistle => self.sounds.play(&self.sounds.whistle, 0.35),
                Ev::Melee { who, pos, hit } => {
                    self.bash.insert(*who, 0.0);
                    if *hit {
                        let k = (self.rng.range(0.0, 3.0) as usize).min(2);
                        self.sounds.play_at(&self.sounds.bash[k], 0.9 * voice(&self.world, *pos, 25.0), *pos, ear, yaw);
                    } else if *who != own {
                        self.sounds.play(&self.sounds.swing, 0.4 * near(*pos, 12.0));
                    }
                }
                Ev::Pickup { who, pos, gun: g, weapon } => {
                    if *who == me {
                        self.sounds.part(if *weapon { Pieza::CogeArma } else { Pieza::Municion }, 0.7);
                        let t = if *g == deia::sim::AMMO_BOX {
                            "Munición y una granada".to_string()
                        } else if *g == deia::sim::FIELD_RADIO {
                            "Radio de artillería: mira por los prismáticos y dispara".to_string()
                        } else if *g == deia::sim::AMMO_POUCH {
                            "Munición".to_string()
                        } else if *weapon {
                            format!("Has cogido un {}", gun(*g).name)
                        } else {
                            format!("Munición de {}", gun(*g).name)
                        };
                        self.pops.push((t, 2.0));
                    } else {
                        self.sounds.part(Pieza::Municion, 0.25 * near(*pos, 12.0));
                    }
                }
                Ev::Plank { pos, up } => {
                    let k = (self.rng.range(0.0, 3.0) as usize).min(2);
                    self.sounds.play_at(&self.sounds.bash[k], if *up { 0.7 } else { 1.0 } * voice(&self.world, *pos, 30.0), *pos, ear, yaw);
                    if !up {
                        spray(&mut self.fx, &mut self.rng, *pos, 14, [0.45, 0.30, 0.17], 2.8, 1.6, 0.09, 0.7, 9.0, 0.0, 1.0);
                    }
                }
                Ev::Smoke { pos } => {
                    self.sounds.play_at(&self.sounds.hiss, 0.6 * near(*pos, 40.0), *pos, ear, yaw);
                }
                Ev::Growl { pos, attack, .. } => {
                    if *attack && pos.dist(ear) < 3.0 {
                        self.sounds.play(&self.sounds.claw, 0.8);
                    }
                    let set = if *attack { &self.sounds.zombie_attack } else { &self.sounds.zombie };
                    let k = (self.rng.range(0.0, 4.0) as usize).min(3);
                    self.sounds.play_at(&set[k], 0.8 * voice(&self.world, *pos + V3::UP, 35.0), *pos, ear, yaw);
                }
            }
        }

        // Cadáveres y animación de pasos de los demás
        let remotes = c.remotes();
        for p in &remotes {
            let was = self.alive_prev.insert(p.id, p.alive).unwrap_or(p.alive);
            if was && !p.alive {
                if p.nation == nation::ZOMBIE {
                    self.sounds.play_at(&self.sounds.zombie_death[p.id as usize % 3], 0.8 * voice(&self.world, p.pos + V3::UP, 35.0), p.pos, ear, yaw);
                } else {
                    let k = self.rng.index(3);
                    self.sounds.play_at(&self.sounds.death[k], 0.9 * voice(&self.world, p.pos + V3::UP, 32.0), p.pos, ear, yaw);
                }
                self.corpses.push(Corpse { id: p.id, pos: p.pos, yaw: p.yaw, side: p.side, nation: p.nation, gun: p.gun, size: if p.nation == nation::ZOMBIE { zkind::size(p.level) } else { 1.0 }, t: if p.crouch > 1.5 { 0.5 } else { 0.0 }, bare: p.bare || self.popped.contains_key(&p.id) });
            }
            if p.alive {
                self.corpses.retain(|k| k.id != p.id);
            }
            // Encara el arma al apuntar o al disparar; si no, la lleva baja
            let up = p.ads || p.mounted != NO_TURRET || self.flash.get(&p.id).is_some_and(|t| *t > -1.2);
            let a = self.aim.entry(p.id).or_insert(0.0);
            *a = (*a + if up { dt * 9.0 } else { -dt * 3.0 }).clamp(0.0, 1.0);
            let e = self.walk.entry(p.id).or_insert((p.pos, 0.0));
            e.1 += e.0.dist_flat(p.pos) * 2.6;
            e.0 = p.pos;
            let n = (e.1 / std::f32::consts::PI).floor() as i64;
            let last = self.remote_steps.insert(p.id, n).unwrap_or(n);
            if n != last && p.alive && p.pos.dist(ear) < 28.0 {
                let v = (if p.crouch > 0.5 { 0.2 } else if p.sprint { 0.9 } else { 0.6 }) * near(p.pos, 30.0);
                let set = if p.sprint { &self.sounds.run_at } else { &self.sounds.walk_at };
                self.sounds.play_at(&set[n.rem_euclid(3) as usize], v, p.pos, ear, yaw);
            }
        }
        // Mi propia muerte
        match (c.pred.as_ref(), self.my_death) {
            (None, None) => {
                if let Some(info) = c.me_info() {
                    if c.snap.is_some() && self.alive_prev.get(&me).copied().unwrap_or(false) {
                        self.my_death = Some((info.pos, c.view_yaw, 0.0));
                    }
                }
            }
            (Some(_), Some(_)) => {
                self.my_death = None;
                self.killed_by = None;
            }
            _ => {}
        }
        if watched.is_none() {
            self.alive_prev.insert(me, c.pred.is_some());
        }
        let up = watched.is_some_and(|k| k.ads);
        self.watch_ads = (self.watch_ads + if up { dt * 6.0 } else { -dt * 6.0 }).clamp(0.0, 1.0);
        if let Some(d) = self.my_death.as_mut() {
            d.2 += dt;
        }

        // Temporizadores
        self.hats.iter_mut().for_each(|h| h.step(dt));
        self.hats.retain(|h| h.t < 25.0);
        self.popped.retain(|_, t| {
            *t -= dt;
            *t > 0.0
        });
        self.sky_step(c, dt);
        for k in self.corpses.iter_mut() {
            k.t += dt;
        }
        self.corpses.retain(|k| k.t < 12.0);
        step_fx(&mut self.fx, dt);
        self.shot_age += dt;
        for k in self.casings.iter_mut() {
            k.t += dt;
            if k.t <= 0.0 || k.rebounds > 3 {
                continue;
            }
            k.vel.y -= 9.8 * dt;
            k.pos += k.vel * dt;
            let (sin, cos) = (k.spin * dt).sin_cos();
            k.dir = (k.dir * cos + k.axis.cross(k.dir) * sin).norm();
            if k.pos.y < k.floor + k.size.0 && k.vel.y < 0.0 {
                k.pos.y = k.floor + k.size.0;
                if k.rebounds == 0 {
                    self.sounds.part(Pieza::Casquillo, 0.18 * near(k.pos, 9.0));
                }
                k.rebounds += 1;
                k.vel = v3(k.vel.x * 0.45, -k.vel.y * 0.35, k.vel.z * 0.45);
                k.spin *= 0.6;
                if k.rebounds > 3 {
                    // Se queda tumbada
                    k.dir = v3(k.dir.x, 0.0, k.dir.z + 1e-3).norm();
                }
            }
        }
        self.casings.retain(|k| k.t < 8.0);
        self.reload_noises(c, dt);
        for t in self.tracers.iter_mut() {
            t.2 -= dt;
        }
        self.tracers.retain(|t| t.2 > 0.0);
        for i in self.indicators.iter_mut() {
            i.1 -= dt;
        }
        self.indicators.retain(|i| i.1 > 0.0);
        for f in self.feed.iter_mut() {
            f.ttl -= dt;
        }
        self.feed.retain(|f| f.ttl > 0.0);
        for l in self.chat_log.iter_mut() {
            l.2 -= dt;
        }
        for a in self.announces.iter_mut() {
            a.2 -= dt;
        }
        self.announces.retain(|a| a.2 > 0.0);
        for v in self.fired.values_mut() {
            *v += dt;
        }
        for v in self.flash.values_mut() {
            *v -= dt;
        }
        for v in self.bash.values_mut() {
            *v += dt;
        }
        let rockets: Vec<_> = c.grenades().into_iter().filter(|g| g.rocket).collect();
        self.rocket_at.retain(|id, _| rockets.iter().any(|g| g.id == *id));
        self.rocket_dir.retain(|id, _| rockets.iter().any(|g| g.id == *id));
        for g in rockets {
            let old = self.rocket_at.insert(g.id, g.pos).unwrap_or(g.pos);
            if old.dist(g.pos) > 0.05 {
                self.rocket_dir.insert(g.id, (g.pos - old).norm());
            }
        }
        self.hitmarker = (self.hitmarker - dt).max(0.0);
        self.shake = (self.shake - dt * 1.8).max(0.0);
        self.jolt.0 = (self.jolt.0 - dt * 2.6).max(0.0);
        for t in self.flinch.values_mut() {
            *t += dt;
        }
        // La cinta va detrás de los disparos: a tirones, pero sin saltos
        for b in self.belts.values_mut() {
            b.0 += (b.1 - b.0) * (1.0 - (-22.0 * dt).exp());
        }
        for (g, t) in self.reloading.values_mut() {
            *t += dt / deia::sim::reload_secs(gun(*g), 4, false);
        }
        for p in self.pops.iter_mut() {
            p.1 -= dt;
        }
        self.pops.retain(|p| p.1 > 0.0);
        // Latido con poca salud
        if let Some(s) = snap {
            if s.my_alive && s.health < 35.0 {
                self.heart_t -= dt;
                if self.heart_t <= 0.0 {
                    self.heart_t = lerp(0.65, 1.0, s.health / 35.0);
                    self.sounds.play(&self.sounds.heartbeat, 0.7);
                }
            }
        }
    }

    fn game_camera(&self) -> Cam {
        if self.loadout_menu {
            return kit_camera(self.kit_zoom);
        }
        if let Some(cam) = self.demo_camera(self.demo_step) {
            return cam;
        }
        let c = self.client.as_ref().unwrap();
        let t = self.clock;
        let snap = c.snap.as_ref();
        if snap.map(|s| s.phase == Phase::Intermission).unwrap_or(false) && c.watched().is_none() {
            let a = t * 0.06;
            let eye = v3(a.cos() * 34.0, 24.0, 12.0 + a.sin() * 34.0);
            return Cam { eye, fwd: (v3(0.0, 2.0, 12.0) - eye).norm(), up: V3::UP, fov: 55.0 };
        }
        // La repetición: con los ojos de quien ha disparado
        if let Some(k) = c.watched() {
            let eye = k.pos + V3::UP * stance(STAND_EYE, deia::sim::CROUCH_EYE, deia::sim::PRONE_EYE, k.crouch);
            return Cam { eye, fwd: V3::from_yaw_pitch(k.yaw, k.pitch), up: V3::UP, fov: lerp(self.settings.fov, gun(k.gun).ads_fov, self.watch_ads) };
        }
        if let (Some(p), Some(eye)) = (c.pred.as_ref(), c.eye()) {
            // Un balazo sacude la vista (sube y se ladea) sin mover la puntería
            let k = self.jolt.0 * self.jolt.0;
            let fwd = V3::from_yaw_pitch(c.view_yaw - 0.03 * k * self.jolt.1, c.view_pitch + 0.05 * k);
            let right = V3::right_of_yaw(c.view_yaw);
            let mut e = eye + V3::UP * self.stair.1;
            if self.shake > 0.0 {
                let s = self.shake * 0.05;
                e += V3::UP * ((t * 41.0).sin() * s) + right * ((t * 37.0).cos() * s);
            }
            let fov = lerp(lerp(self.settings.fov, p.gun().ads_fov, p.ads), GLASS_FOV, self.glass_t);
            return Cam { eye: e, fwd, up: (V3::UP + right * (0.09 * k * self.jolt.1)).norm(), fov };
        }
        // Muerto: en Buscar y destruir se sigue a un compañero; si no, cámara de muerte
        if let Some(s) = snap {
            let sd_wait = s.mode == Mode::Sd && (s.phase == Phase::Playing || s.phase == Phase::RoundEnd);
            let watch = self.my_death.map(|d| d.2 > 2.5).unwrap_or(true);
            if sd_wait && watch {
                let mates: Vec<PlayerInfo> = c.remotes().into_iter().filter(|p| p.alive && p.team == s.my_team).collect();
                if !mates.is_empty() {
                    let m = &mates[self.spectate % mates.len()];
                    let head = m.pos + V3::UP * STAND_EYE;
                    let back = -V3::from_yaw(m.yaw);
                    let dir = (back + V3::UP * 0.25).norm();
                    let dist = self.world.raycast(head, dir, 3.2).map(|t| (t - 0.3).max(0.3)).unwrap_or(3.2);
                    let eye = head + dir * dist;
                    return Cam { eye, fwd: (head + V3::from_yaw(m.yaw) * 4.0 - eye).norm(), up: V3::UP, fov: self.settings.fov };
                }
            }
        }
        match self.my_death {
            Some((pos, yaw, dt)) => {
                // Muerte cinematográfica: caída con giro, luego la cámara se
                // eleva sobre el cuerpo y se vuelve hacia quien te ha abatido
                let k = (dt / 0.9).min(1.0);
                let k = k * k * (3.0 - 2.0 * k);
                let fall_eye = pos + V3::UP * lerp(STAND_EYE, 0.35, k);
                let roll = 0.55 * k;
                let right = V3::right_of_yaw(yaw);
                if dt < 1.3 {
                    return Cam { eye: fall_eye, fwd: V3::from_yaw_pitch(yaw, -0.15 * k), up: V3::UP * roll.cos() + right * roll.sin(), fov: self.settings.fov };
                }
                let body = pos + V3::UP * 0.3;
                let killer = self.killer_id.and_then(|id| c.remotes().into_iter().find(|p| p.id == id && p.alive)).map(|p| p.pos + V3::UP * 1.3);
                let u = ((dt - 1.3) / 2.5).min(1.0);
                let u = u * u * (3.0 - 2.0 * u);
                // Órbita lenta alrededor del cuerpo, apartándose de las paredes
                let a = yaw + std::f32::consts::PI + (dt - 1.3) * 0.25;
                let dir = (V3::from_yaw(a) * 1.0 + V3::UP * lerp(0.4, 0.9, u)).norm();
                let dist = self.world.raycast(body, dir, lerp(1.5, 5.5, u)).map(|t| (t - 0.4).max(0.6)).unwrap_or(lerp(1.5, 5.5, u));
                let eye = body + dir * dist;
                let look = match killer {
                    Some(kp) if dt > 2.8 => body.lerp(kp, ((dt - 2.8) / 1.5).min(1.0) * 0.6),
                    _ => body,
                };
                let roll = 0.55 * (1.0 - u);
                let r = V3::right_of_yaw(a);
                return Cam { eye, fwd: (look - eye).norm(), up: V3::UP * roll.cos() + r * roll.sin(), fov: lerp(self.settings.fov, 55.0, u) };
            }
            None => {
                let base = c.me_info().map(|p| p.pos).unwrap_or(v3(0.0, 0.0, 0.0));
                let eye = base + v3(0.0, 30.0, -25.0);
                Cam { eye, fwd: (base - eye).norm(), up: V3::UP, fov: 60.0 }
            }
        }
    }

    fn render_game(&mut self, cam: &Cam) {
        self.r.begin(cam, self.clock);
        let c = self.client.as_ref().unwrap();
        let snap = c.snap.as_ref();
        let watched = c.watched();
        let hidden = watched.as_ref().map(|k| k.id);
        let allied = snap.map_or(nation::US, |s| s.allied_nation);
        let mut dg = std::mem::take(&mut self.dg);
        let mut pg = std::mem::take(&mut self.pg);
        dg.clear();
        pg.clear();
        cielo::wrecks(&mut pg, cam, self.clock, self.world.half);
        fires(&mut pg, &self.world, cam, self.clock);
        snowfall(&mut pg, self.world.map_id, &self.roofs, cam, self.clock);
        cielo::rainfall(&mut pg, &self.roofs, cam, self.clock, self.rain);
        cielo::anti_air(&mut pg, cam, self.clock);

        if let Some(s) = snap {
            match s.mode {
                Mode::Ctf => {
                    for t in 0..2 {
                        let f = s.flags[t];
                        geo::flag(&mut dg, self.world.flag_bases[t], t as u8, self.clock, true);
                        if f.state == flag_state::DROPPED {
                            geo::flag(&mut dg, f.pos, t as u8, self.clock, false);
                        }
                    }
                }
                Mode::Hq if s.hq_state != hq_state::NONE => {
                    let owner = if s.hq_state == hq_state::HELD { Some(s.hq_owner) } else { None };
                    geo::hq_radio(&mut dg, s.hq_pos, owner, self.clock);
                }
                Mode::Sd => {
                    for site in self.world.bomb_sites.iter() {
                        geo::bomb_site(&mut dg, *site);
                    }
                    if s.bomb_state == bomb_state::PLANTED {
                        geo::planted_bomb(&mut dg, self.world.bomb_sites[s.bomb_site as usize % 2], self.clock);
                    }
                }
                _ => {}
            }
        }

        let flag_of = |id: u8| -> Option<geo::Col> {
            let s = snap?;
            (0..2).find(|&t| s.flags[t].state == flag_state::CARRIED && s.flags[t].carrier == id).map(|t| geo::FLAG_COLORS[t])
        };
        let right = cam.fwd.cross(cam.up).norm();
        let up = right.cross(cam.fwd).norm();
        for p in c.remotes().iter().filter(|p| p.alive && hidden != Some(p.id) && visible(cam, &Aabb::cs(p.pos + V3::UP * 0.9, v3(2.4, 2.4, 2.4)), 400.0)) {
            // En una fija se agarra la que hay en el trípode, sea del ejército que sea
            let nest = self.world.turrets.get(p.mounted as usize);
            let nest_gun = nest.map(|t| mounted_gun(if t.side == 1 { nation::DE } else { snap.map_or(nation::US, |s| s.allied_nation) }));
            let look = SoldierLook {
                nation: p.nation,
                gun: nest_gun.unwrap_or(p.gun),
                crouch: p.crouch,
                pitch: p.pitch,
                has_flag: if p.has_flag { flag_of(p.id) } else { None },
                aim: self.aim.get(&p.id).copied().unwrap_or(0.0),
                bare: p.bare,
                variant: p.id,
                shout: self.flash.get(&p.id).is_some_and(|t| *t > -0.35) || self.flinch.get(&p.id).is_some_and(|t| *t < 0.5),
                melee: self.bash.get(&p.id).map_or(0.0, |t| (t / 0.6).min(1.0)),
                reload: self.reloading.get(&p.id).filter(|r| r.0 == p.gun && r.1 < 1.0).map(|r| r.1),
                flinch: self.flinch.get(&p.id).map_or(0.0, |t| (t / 0.05).min(1.0) * (1.0 - t / 0.40).max(0.0)),
                spare: [None; 2],
                mounted: nest.map(|t| t.pos),
                size: if p.nation == nation::ZOMBIE { zkind::size(p.level) } else { 1.0 },
                salute: 0.0,
            fine: false,
            };
            let walk = self.walk.get(&p.id).map(|w| w.1).unwrap_or(0.0);
            let sun = sun_vis(&self.world, p.pos + V3::UP * 1.2);
            let pose = arte::SoldierPose {
                pos: p.pos,
                yaw: p.yaw,
                pitch: p.pitch,
                moving: p.moving,
                sprint: p.sprint,
                crouch: p.crouch,
                time: self.clock + p.id as f32 * 0.37,
                dead: None,
                sun,
            };
            let art_ok = p.nation != nation::ZOMBIE && self.r.art.draw_soldier(p.side, gun(p.gun).kind == GunKind::Smg, &pose);
            if !art_ok {
                dg.lod = self.r.lod(cam, p.pos);
                figura::soldier(&mut dg, p.pos, p.yaw, None, walk, p.moving, &look);
            }
            pg.blob_shadow(p.pos, 0.55 * look.size, 0.35);
            if p.shield {
                // Aro a los pies de quien acaba de aparecer: aún no se le puede herir
                pg.set(geo::m::GLOW);
                let k = 0.5 + 0.5 * (self.clock * 6.0).sin();
                for i in 0..20 {
                    let at = |i: i32, q: f32| p.pos + V3::from_yaw(i as f32 * std::f32::consts::TAU / 20.0) * q + V3::UP * 0.05;
                    pg.quad_n([at(i, 0.50), at(i + 1, 0.50), at(i + 1, 0.60), at(i, 0.60)], V3::UP, [0.70, 0.90, 1.0, 0.35 + 0.35 * k]);
                }
            }
            if self.flash.get(&p.id).copied().unwrap_or(-1.0) > 0.0 {
                let f = V3::from_yaw_pitch(p.yaw, p.pitch);
                let m = p.pos + V3::UP * (stance(1.3, 0.85, 0.36, p.crouch)) + f * 1.05 + V3::right_of_yaw(p.yaw) * 0.08;
                muzzle_flash(&mut pg, m, right, up, 0.3, self.clock);
            }
        }
        for k in self.corpses.iter().filter(|k| visible(cam, &Aabb::cs(k.pos, v3(4.4, 2.4, 4.4)), 400.0)) {
            let look = SoldierLook { nation: k.nation, gun: k.gun, crouch: 0.0, pitch: 0.0, has_flag: None, aim: 1.0, bare: k.bare, variant: k.id, shout: false, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: None, size: k.size, fine: false };
            let sun = sun_vis(&self.world, k.pos + V3::UP * 0.4);
            let pose = arte::SoldierPose { pos: k.pos, yaw: k.yaw, pitch: 0.0, moving: 0.0, sprint: false, crouch: 0.0, time: 0.0, dead: Some(k.t), sun };
            if k.nation == nation::ZOMBIE || !self.r.art.draw_soldier(k.side, false, &pose) {
                dg.lod = self.r.lod(cam, k.pos);
                figura::soldier(&mut dg, k.pos, k.yaw, Some(k.t), 0.0, 0.0, &look);
            }
        }
        if self.demo_step == 8 {
            // Fila de modelos para revisar el diseño: de frente, de espaldas, caras y posturas
            let view = self.demo_view;
            // …y todas las armas de perfil
            for k in 0..if (4..7).contains(&view) { 18u8 } else { 0 } {
                let id = k + 18 * (view as u8 - 4);
                if (id as usize) < deia::sim::GUNS.len() {
                    let at = v3(1.45 - (k % 3) as f32 * 1.2, 2.2 - (k / 3) as f32 * 0.34, 29.0);
                    armas::gun_model(&mut dg, id, at, [-V3::Z, V3::UP, -V3::X], &Default::default(), true);
                }
            }
            for k in 0..if !(4..7).contains(&view) { 5u8 } else { 0 } {
                let pos = v3((k as f32 - 2.0) * if view == 2 { 0.55 } else { 0.9 }, 0.0, 30.0);
                let nat = [nation::US, nation::UK, nation::DE, nation::RU, nation::ZOMBIE][k as usize];
                let pose = if view == 3 { k } else { 0 };
                let kind = if k % 2 == 0 { GunKind::Smg } else { GunKind::Rifle };
                let look = SoldierLook {
                    nation: nat,
                    gun: deia::sim::nation_gun(nat.min(3), kind),
                    crouch: [0.0, 0.0, 2.0, 1.0, 2.0][pose as usize],
                    pitch: 0.0,
                    has_flag: None,
                    aim: (pose == 0 && view == 3 || pose >= 2) as u8 as f32,
                    bare: false, variant: if view == 7 { 2 } else if view < 3 { 1 + (view == 2) as u8 } else { 0 },
                    // La última vista: abrigos andando y culatazos
                    melee: if view == 7 && k < 2 { 0.5 } else { 0.0 },
                    shout: view >= 2 && k % 2 == 0,
                    flinch: if view == 7 && k == 2 { 1.0 } else { 0.0 },
                    reload: (view == 7 && k >= 3).then_some(0.24 * k as f32 - 0.44),
                    spare: [None; 2],
                    salute: 0.0,
                    size: 1.0,
                    mounted: None,
                    fine: false,
                };
                let yaw = if view == 1 { 1.9 } else { -1.15 } + if view == 3 { 0.8 } else { 0.0 };
                figura::soldier(&mut dg, pos, yaw, None, 0.9, if view == 7 && k >= 2 { 1.0 } else { matches!(pose, 1 | 4) as u8 as f32 }, &look);
                pg.blob_shadow(pos, 0.55, 0.35);
            }
        }
        // Ametralladoras montadas (la propia se ve en primera persona)
        if let Some(s) = snap {
            let mine = match (&watched, &c.pred) {
                (Some(k), _) => [k.mounted, NO_TURRET],
                (None, Some(p)) => [p.mounted, p.carrying],
                _ => [NO_TURRET; 2],
            };
            for (k, t) in self.world.turrets.iter().enumerate() {
                if t.carried || mine.contains(&(k as u8)) {
                    continue;
                }
                let user = c.remotes().into_iter().find(|p| p.alive && p.mounted as usize == k);
                let (yaw, pitch) = user.map(|p| (p.yaw, p.pitch)).unwrap_or((t.yaw, -0.05));
                let nat = if t.side == 1 { nation::DE } else { s.allied_nation };
                dg.lod = self.r.lod(cam, t.pos);
                let legs = self.world.raycast(t.pos, -V3::UP, 2.0).unwrap_or(0.14);
                figura::turret(&mut dg, t.pos, yaw, pitch, mounted_gun(nat), legs, self.belts.get(&(k as u8)).map_or(0.0, |b| b.0));
            }
            for (k, (g, &n)) in self.world.gaps.iter().zip(&self.world.planks).enumerate() {
                if n > 0 && visible(cam, &g.b, 400.0) {
                    dg.lod = self.r.lod(cam, g.b.center());
                    geo::planks(&mut dg, g, n, k as u64);
                }
            }
            // Humo: bolas grises que crecen y se deshacen
            for (k, (sp, age)) in s.smokes.iter().enumerate() {
                let age = age - c.ago();
                if age < 0.0 {
                    continue;
                }
                let fade = (age / 1.5).min(1.0) * ((deia::server::SMOKE_TIME - age) / 5.0).clamp(0.0, 1.0);
                let grow = (age / 4.0).min(1.0);
                let mut r = Rng::new(k as u64 * 31 + 7 + (sp.x * 10.0) as u64);
                for _ in 0..22 {
                    let a = r.range(0.0, std::f32::consts::TAU);
                    let d = r.range(0.0, deia::server::SMOKE_RADIUS * 0.75) * grow;
                    let h = r.range(0.3, 3.2) * (0.4 + 0.6 * grow);
                    let drift = V3::from_yaw(0.6) * (age * 0.08);
                    let p = *sp + v3(a.cos() * d, h, a.sin() * d) + drift;
                    let size = r.range(1.6, 2.6) * (0.5 + 0.5 * grow);
                    let shade = r.range(0.72, 0.86);
                    pg.set(geo::m::SOFT);
                    pg.billboard(p, right, up, size, [shade, shade, shade * 0.98, 0.55 * fade], 0.0);
                }
            }
        }
        if let Some(s) = snap {
            for d in s.drops.iter().filter(|d| visible(cam, &Aabb::cs(d.pos, v3(2.4, 1.0, 2.4)), 400.0)) {
                dg.lod = self.r.lod(cam, d.pos);
                if d.gun == deia::sim::AMMO_BOX {
                    geo::ammo_box(&mut dg, d.pos, d.yaw);
                } else if d.gun == deia::sim::AMMO_POUCH {
                    geo::ammo_pouch(&mut dg, d.pos, d.yaw);
                } else if d.gun == deia::sim::FIELD_RADIO {
                    geo::field_radio(&mut dg, d.pos, d.yaw);
                } else {
                    figura::dropped_gun(&mut dg, d.pos, d.yaw, d.gun);
                }
                // De cerca brilla un poco, para que se vea entre los escombros
                if d.pos.dist(cam.eye) < 14.0 {
                    pg.set(geo::m::SOFT);
                    pg.billboard(d.pos + V3::UP * 0.12, right, up, 0.55, [1.0, 0.90, 0.50, 0.34 + 0.14 * (self.clock * 3.0).sin()], 0.0);
                }
            }
        }
        dg.lod = 0;
        for g in c.grenades() {
            if g.rocket {
                // Cohete con su llama y su estela
                let dir = self.rocket_dir.get(&g.id).copied().unwrap_or(V3::X);
                figura::rocket(&mut dg, g.pos, dir);
                pg.set(geo::m::SOFT);
                for k in 0..7 {
                    let q = g.pos - dir * (0.5 + k as f32 * 0.55);
                    pg.billboard(q, right, up, 0.10 + k as f32 * 0.045, [0.86, 0.85, 0.82, 0.55 - k as f32 * 0.07], 0.0);
                }
                muzzle_flash(&mut pg, g.pos - dir * 0.32, right, up, 0.16, self.clock);
                continue;
            }
            if g.charge {
                geo::charge(&mut dg, g.pos, g.id as f32, self.clock);
                continue;
            }
            geo::grenade_of(&mut dg, g.pos, self.clock * 8.0 + g.id as f32, g.nation, g.smoke);
        }
        if self.loadout_menu {
            self.kit_soldier(&mut dg);
            pg.blob_shadow(KIT_STAGE, 0.42, 0.5);
        }
        planes(&mut dg, self.clock, self.world.half);
        self.hats.iter().for_each(|h| h.draw(&mut dg));
        for c in self.casings.iter().filter(|c| c.t > 0.0) {
            armas::cartridge(&mut dg, c.pos, c.dir, c.size, false);
        }
        dg.set(geo::m::PLAIN);
        self.r.opaque(&dg);

        // Arma en primera persona (encima de todo lo demás)
        let override_cam = self.loadout_menu || self.demo_camera(self.demo_step).is_some();
        if self.demo_step == 8 && self.demo_view == 7 {
            dg.clear();
            let vp = ViewParams { gun: 0, nation: nation::US, melee: 0.5, ads: 0.0, bob: 0.0, moving: 0.0, recoil: 0.0, lowered: 0.0, sprint: false, motion: Default::default() };
            figura::viewmodel(&mut dg, cam.eye, cam.fwd, right, up, &vp);
            self.r.opaque(&dg);
        }
        if let Some((g, ads, motion)) = self.demo_gun.filter(|_| !self.loadout_menu) {
            dg.clear();
            let vp = ViewParams { gun: g, nation: gun(g).nation, melee: 0.0, ads, bob: 0.0, moving: 0.0, recoil: 0.0, lowered: 0.0, sprint: false, motion };
            figura::viewmodel(&mut dg, cam.eye, cam.fwd, right, up, &vp);
            self.r.opaque(&dg);
        } else if let (Some(p), false) = (c.pred.as_ref(), override_cam || watched.is_some() || snap.is_some_and(|s| s.phase == Phase::Intermission)) {
            dg.clear();
            let sun = sun_vis(&self.world, cam.eye);
            let right = V3::right_of_yaw(c.view_yaw);
            let up = right.cross(cam.fwd).norm();
            let vp = ViewParams {
                gun: p.gun_id(),
                nation: p.nation,
                melee: if p.melee_t > 0.0 { 1.0 - p.melee_t / 0.75 } else { 0.0 },
                ads: p.ads,
                bob: p.bob,
                moving: p.moving,
                recoil: c.recoil,
                lowered: p.lowered(),
                sprint: p.sprinting,
                motion: if p.is_mounted() { armas::Motion { belt: self.belts.get(&p.mounted).map_or(0.0, |b| b.0), ..Default::default() } } else { armas::motion(p.gun_id(), self.shot_age, if p.reloading().is_some() { self.reload_seen.1 } else { p.ammo[p.slot as usize].mag == 0 }, p.reloading(), p.rounds()) },
            };
            let due = !self.ejected && armas::eject_delay(p.gun_id()).is_some_and(|t| self.shot_age >= t);
            let mut port = cam.eye + cam.fwd * 0.35 + right * 0.08 - up * 0.08;
            let gi = p.gun_id() as usize;
            let scoped_in = p.gun().scoped() && p.ads > 0.85;
            if scoped_in || self.glass_t > 0.4 {
                // Con la mira telescópica o los prismáticos puestos no se ve el arma
            } else if gi < 4 && self.r.art.has_view(gi) && p.melee_t <= 0.0 {
                let pose = arte::ViewPose {
                    eye: cam.eye,
                    fwd: cam.fwd,
                    right,
                    up,
                    ads: p.ads,
                    bob: p.bob,
                    moving: p.moving,
                    recoil: c.recoil,
                    lowered: p.lowered(),
                    sprint: p.sprinting,
                    sun,
                    time: self.clock,
                };
                if let Some(tip) = self.r.art.draw_view(gi, &pose) {
                    if c.muzzle > 0.0 {
                        pg.set(geo::m::GLOW);
                        pg.billboard(tip + cam.fwd * 0.03, right, up, 0.07, [1.0, 0.86, 0.5, 0.95], self.clock * 7.0);
                    }
                }
            } else {
                let held = figura::viewmodel(&mut dg, cam.eye, cam.fwd, right, up, &vp);
                port = held.port;
                self.r.opaque(&dg);
                if c.muzzle > 0.0 {
                    muzzle_flash(&mut pg, held.tip + cam.fwd * 0.05, right, up, 0.13, self.clock);
                }
            }
            if due {
                self.ejected = true;
                self.eject(port, cam.fwd, right, up, armas::casing_of(p.gun_id()), 0.0);
            }
        }

        // En la repetición, el arma de quien ha disparado
        if let Some(k) = watched.as_ref().filter(|k| !override_cam && k.alive && !(gun(k.gun).scoped() && self.watch_ads > 0.85)) {
            dg.clear();
            let nest = self.world.turrets.get(k.mounted as usize);
            let g = nest.map_or(k.gun, |t| mounted_gun(if t.side == 1 { nation::DE } else { allied }));
            let shot = self.fired.get(&k.id).copied().unwrap_or(9.0);
            let vp = ViewParams {
                gun: g,
                nation: k.nation,
                melee: self.bash.get(&k.id).map_or(0.0, |t| if *t < 0.75 { t / 0.75 } else { 0.0 }),
                ads: self.watch_ads,
                bob: self.walk.get(&k.id).map_or(0.0, |w| w.1),
                moving: k.moving,
                recoil: (1.0 - shot * 7.0).max(0.0),
                lowered: 0.0,
                sprint: k.sprint,
                motion: if nest.is_some() {
                    armas::Motion { belt: self.belts.get(&k.mounted).map_or(0.0, |b| b.0), ..Default::default() }
                } else {
                    armas::motion(g, shot, false, self.reloading.get(&k.id).filter(|r| r.0 == g && r.1 < 1.0).map(|r| r.1), 4)
                },
            };
            let held = figura::viewmodel(&mut dg, cam.eye, cam.fwd, right, up, &vp);
            self.r.opaque(&dg);
            if self.flash.get(&k.id).is_some_and(|t| *t > 0.0) && k.nation != nation::ZOMBIE {
                muzzle_flash(&mut pg, held.tip + cam.fwd * 0.05, right, up, 0.13, self.clock);
            }
        }

        // Humo, polvo, fogonazos y sombras de contacto
        draw_fx(&self.fx, &mut pg, right, up);
        self.r.transparent(&pg, cam.eye);
        self.r.end();
        for (a, b, t) in &self.tracers {
            draw_line_3d(tv(*a), tv(*b), Color::new(1.0, 0.9, 0.6, 0.8 * (t / 0.05).clamp(0.0, 1.0)));
        }
        self.dg = dg;
        self.pg = pg;
    }

    // ------------------------------------------------------------------
    // HUD
    // ------------------------------------------------------------------

    /// El aspa de haber dado a alguien y los arcos hacia quien te da a ti.
    fn draw_impacts(&self, cam: &Cam) {
        let (sw, sh) = (screen_width(), screen_height());
        let (cx, cy) = (sw / 2.0, sh / 2.0);
        // Fogonazo rojo en el instante del balazo
        let k = self.jolt.0 * self.jolt.0;
        if k > 0.01 {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.65, 0.02, 0.02, 0.14 * k));
        }
        let f = cam.fwd.flat().norm();
        let r = f.cross(V3::UP).norm();
        for (from, ttl) in &self.indicators {
            let d = (*from - cam.eye).flat();
            let ang = d.dot(r).atan2(d.dot(f));
            let a = (ttl / 0.9).min(1.0);
            // Arco fino y translúcido: avisa sin tapar
            for (grow, col) in [(0.003, Color::new(0.0, 0.0, 0.0, 0.14 * a)), (0.0, Color::new(0.80, 0.10, 0.08, 0.42 * a))] {
                let inner = sh * (0.225 - grow);
                let at = |k: f32, r: f32| vec2(cx + (ang + k * (0.30 + grow * 2.0)).sin() * r, cy - (ang + k * (0.30 + grow * 2.0)).cos() * r);
                let rim = |k: f32| sh * (0.225 + grow + 0.018 * (1.0 - k * k));
                for i in -8..8 {
                    let (a, b) = (i as f32 / 8.0, (i + 1) as f32 / 8.0);
                    draw_triangle(at(a, inner), at(b, inner), at(a, rim(a)), col);
                    draw_triangle(at(b, inner), at(a, rim(a)), at(b, rim(b)), col);
                }
            }
        }
        if self.hitmarker > 0.0 {
            // Aspa con filo negro, para que se vea sobre cualquier fondo; roja si ha caído
            let a = (self.hitmarker / HIT_TIME * 2.0).min(1.0);
            let col = if self.hit_kill { Color::new(1.0, 0.18, 0.12, a) } else { Color::new(1.0, 1.0, 1.0, a) };
            for (w, grow, col) in [(6.5, 1.8, Color::new(0.0, 0.0, 0.0, 0.7 * a)), (3.5, 0.0, col)] {
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let (i, o) = (7.0 - grow, 22.0 + grow);
                    draw_line(cx + sx * i, cy + sy * i, cx + sx * o, cy + sy * o, w, col);
                }
            }
        }
    }

    /// Los dos círculos de los prismáticos, con la distancia y, con la radio, el fuego que se puede pedir.
    fn glass_overlay(&self, cam: &Cam, p: &deia::sim::PState, sw: f32, sh: f32) {
        let (cx, cy, r) = (sw / 2.0, sh / 2.0, sh * 0.42);
        let black = Color::new(0.02, 0.02, 0.02, 1.0);
        // Por columnas: lo que queda fuera de los dos círculos
        let half = r * 0.62;
        let step = 3.0;
        let mut x = 0.0;
        while x < sw {
            let edge = |c: f32| (r * r - (x + step / 2.0 - c).powi(2)).max(0.0).sqrt();
            let open = edge(cx - half).max(edge(cx + half));
            draw_rectangle(x, 0.0, step + 0.5, cy - open, black);
            draw_rectangle(x, cy + open, step + 0.5, sh - cy - open, black);
            x += step;
        }
        let ink = Color::new(0.02, 0.02, 0.02, 0.85);
        draw_line(cx - 60.0, cy, cx - 10.0, cy, 1.5, ink);
        draw_line(cx + 10.0, cy, cx + 60.0, cy, 1.5, ink);
        for k in 1..=4 {
            let y = cy + k as f32 * 16.0;
            draw_line(cx - 6.0, y, cx + 6.0, y, 1.5, ink);
        }
        let far = self.world.raycast(cam.eye, cam.fwd, 250.0);
        let text = far.map_or("— m".to_string(), |d| format!("{d:.0} m"));
        let tag = Rect::new(cx - 60.0, cy + r * 0.62, 120.0, 34.0);
        round_rect(tag, 8.0, Color::new(0.0, 0.0, 0.0, 0.55));
        txt_c(&text, cx, tag.y + 25.0, 24.0, CREAM);
        if p.strikes > 0 {
            let ok = deia::server::strike_spot(&self.world, cam.eye, cam.fwd).is_some();
            let line = if ok { format!("{}: pedir fuego de artillería ahí", lang::tr(self.keys.label(Action::Fire))) } else { "Ahí no llega la artillería: demasiado cerca, o fuera del mapa".into() };
            let w = text_w(&line, 20.0) + 32.0;
            round_rect(Rect::new(cx - w / 2.0, tag.y - 42.0, w, 34.0), 8.0, Color::new(0.0, 0.0, 0.0, 0.55));
            txt_c(&line, cx, tag.y - 18.0, 20.0, if ok { GOLD } else { DIM });
        }
    }

    fn hud(&mut self, cam: &Cam) {
        let use_k = self.keys.label(Action::Use);
        let c = self.client.as_ref().unwrap();
        let Some(s) = c.snap.as_ref() else {
            txt_c("Recibiendo datos del servidor…", screen_width() / 2.0, screen_height() / 2.0, 28.0, CREAM);
            return;
        };
        let (sw, sh) = (screen_width(), screen_height());
        let (cx, cy) = (sw / 2.0, sh / 2.0);
        let teams = s.mode.teams();
        let me = c.my_id;
        let watched = c.watched();
        // La mejor jugada, al acabar: nada propio en pantalla
        let finale = c.finale().zip(watched.as_ref());

        // Sin barra de salud: el daño se ve en la pantalla (sangre en los
        // bordes, que late, y la imagen se emborrona y pierde color)
        if s.my_alive && watched.is_none() {
            let hurt = (1.0 - s.health / MAX_HEALTH).clamp(0.0, 1.0);
            self.r.hurt = hurt;
            if hurt > 0.01 {
                let pulse = if hurt > 0.6 { 0.85 + 0.15 * (self.clock * 7.0).sin() } else { 1.0 };
                draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.45, 0.0, 0.0, hurt * 0.14 * pulse));
                for k in 0..12 {
                    let inset = k as f32 * sh * 0.016;
                    let th = sh * 0.016;
                    let col = Color::new(0.5, 0.0, 0.0, hurt * 0.55 * pulse * (1.0 - k as f32 / 12.0).powf(1.5));
                    draw_rectangle(inset, inset, sw - 2.0 * inset, th, col);
                    draw_rectangle(inset, sh - inset - th, sw - 2.0 * inset, th, col);
                    draw_rectangle(inset, inset + th, th, sh - 2.0 * inset - 2.0 * th, col);
                    draw_rectangle(sw - inset - th, inset + th, th, sh - 2.0 * inset - 2.0 * th, col);
                }
                // Salpicaduras en las esquinas
                if hurt > 0.3 {
                    let a = (hurt - 0.3) / 0.7;
                    let mut r = Rng::new(7);
                    for _ in 0..18 {
                        let corner = r.index(4);
                        let (cx0, cy0) = [(0.0, 0.0), (sw, 0.0), (0.0, sh), (sw, sh)][corner];
                        let ang = r.range(0.0, std::f32::consts::TAU);
                        let d = r.range(0.0, sh * 0.25);
                        let rad = r.range(sh * 0.02, sh * 0.07) * (0.6 + a);
                        draw_circle(cx0 + ang.cos() * d, cy0 + ang.sin() * d, rad, Color::new(0.42, 0.02, 0.02, 0.55 * a * pulse));
                    }
                }
            }
        } else {
            self.r.hurt = 0.0;
        }

        // Dentro de una nube de humo no se ve casi nada
        let inside = s.smokes.iter().map(|(p, age)| {
            let age = (age - c.ago()).max(0.0);
            let d = (*p + V3::UP * 1.5).dist(cam.eye);
            let k = (1.0 - d / deia::server::SMOKE_RADIUS).clamp(0.0, 1.0) * (age / 2.0).min(1.0) * ((deia::server::SMOKE_TIME - age) / 5.0).clamp(0.0, 1.0);
            k
        }).fold(0.0f32, f32::max);
        if inside > 0.0 {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.78, 0.78, 0.76, (inside * 1.4).min(0.92)));
        }

        // Nombres sobre las cabezas
        let remotes = c.remotes();
        if watched.as_ref().is_some_and(|k| gun(k.gun).scoped() && self.watch_ads > 0.85) {
            scope_overlay(sw, sh);
        }
        // En el vídeo solo van la acción y su rótulo
        if self.film.is_some() && watched.is_some() {
            match finale {
                Some((kills, k)) => self.best_strip(kills, k, teams),
                None => self.replay_strip("REPETICIÓN", &self.killed_by.as_ref().map(|k| format!("Te ha abatido {k}")).unwrap_or_default(), team_color(1)),
            }
            return;
        }
        for p in remotes.iter().filter(|p| p.alive && watched.is_none()) {
            let head = p.pos + V3::UP * (stance(2.05, 1.5, 0.8, p.crouch));
            let mate = teams && p.team == s.my_team;
            let Some(sp) = project(cam, head) else { continue };
            let dist = head.dist(cam.eye);
            if mate && dist < 80.0 {
                txt_c(&p.name, sp.x, sp.y, 18.0, with_alpha(team_color(0), 0.9));
            } else if !mate && (sp - vec2(cx, cy)).length() < 40.0 && self.world.los(cam.eye, head - V3::UP * 0.3) {
                txt_c(&p.name, sp.x, sp.y, 18.0, team_color(1));
            }
        }
        // Objetivos en pantalla: rombo con la distancia, como en la brújula
        let my_pos = c.pred.as_ref().map(|p| p.pos).unwrap_or(cam.eye);
        let marker = |at: V3, label: &str, col: Color| {
            if let Some(sp) = project(cam, at) {
                diamond(sp.x, sp.y, 9.0, col);
                let d = format!("{:.0} m", at.dist_flat(my_pos));
                txt_c(&d, sp.x, sp.y - 16.0, 15.0, with_alpha(CREAM, 0.9));
                if !label.is_empty() {
                    txt_c(label, sp.x, sp.y + 30.0, 16.0, col);
                }
            }
        };
        if s.phase != Phase::Intermission && c.pred.is_some() {
            for d in s.drops.iter().filter(|d| d.gun == deia::sim::FIELD_RADIO) {
                marker(d.pos + V3::UP * 1.6, "Radio de artillería", GOLD);
            }
            if s.players.iter().any(|p| p.id == me && p.shield) {
                txt_c("Protegido hasta que te muevas o dispares", cx, cy + 110.0, 18.0, Color::new(0.70, 0.90, 1.0, 0.9));
            }
        }
        if s.mode == Mode::Sd {
            for (k, site) in self.world.bomb_sites.iter().enumerate() {
                let planted = s.bomb_state == bomb_state::PLANTED && s.bomb_site as usize == k;
                let col = if planted { Color::new(1.0, 0.3, 0.2, 1.0) } else { GOLD };
                marker(*site + V3::UP * 2.6, if k == 0 { "A" } else { "B" }, col);
            }
        }
        if s.mode == Mode::Ctf {
            for t in 0..2 {
                let f = s.flags[t];
                if f.state == flag_state::CARRIED && f.carrier == me {
                    continue;
                }
                let label = if t as u8 == s.my_team { "Tu bandera" } else { "Bandera enemiga" };
                marker(f.pos + V3::UP * 3.2, label, team_color(t as u8));
            }
            // Si llevo la bandera, el objetivo es mi base
            if s.flags.iter().any(|f| f.state == flag_state::CARRIED && f.carrier == me) {
                marker(self.world.flag_bases[s.my_team as usize % 2] + V3::UP * 3.2, "Tu base", GOLD);
            }
        }

        if let Some((kills, k)) = finale {
            self.best_strip(kills, k, teams);
        } else if let Some(p) = c.pred.as_ref().filter(|_| s.phase != Phase::Intermission) {
            // Retícula
            if p.ads < 0.4 && !p.glass && !p.sprinting && !p.busy {
                let gap = 5.0 + p.spread() / (cam.fov.to_radians() * 0.5).tan() * sh * 0.5;
                ajustes::draw_sight(vec2(cx, cy), gap, &self.settings, (1.0 - p.ads * 2.0).max(0.0));
            }
            let f = V3::from_yaw(c.view_yaw);
            let r = V3::right_of_yaw(c.view_yaw);
            let ang_to = |from: V3| {
                let d = (from - p.pos).flat();
                d.dot(r).atan2(d.dot(f))
            };
            // Granadas cercanas (también las propias: también hacen daño)
            let mut warn = false;
            for g in c.grenades() {
                if g.pos.dist(p.pos) < 8.0 {
                    warn = true;
                    let ang = ang_to(g.pos);
                    let dir = vec2(ang.sin(), -ang.cos());
                    let at = vec2(cx, cy) + dir * (sh * 0.12);
                    draw_circle(at.x, at.y, 15.0, Color::new(0.1, 0.1, 0.1, 0.75));
                    draw_circle_lines(at.x, at.y, 15.0, 2.0, GOLD);
                    txt_c("!", at.x, at.y + 8.0, 26.0, GOLD);
                }
            }
            if warn && (self.clock * 6.0).sin() > -0.3 {
                txt_c("¡GRANADA!", cx, sh * 0.3, 34.0, GOLD);
            }
            if p.reload_t > 0.0 {
                let prog = 1.0 - p.reload_t / p.reload_total;
                txt_c("Recargando", cx, cy + 58.0, 20.0, CREAM);
                draw_rectangle(cx - 70.0, cy + 66.0, 140.0, 5.0, Color::new(0.0, 0.0, 0.0, 0.5));
                draw_rectangle(cx - 70.0, cy + 66.0, 140.0 * prog, 5.0, CREAM);
            }
            // Munición (abajo a la derecha): cargador | reserva | granadas
            let def = p.gun();
            let a = p.ammo[p.slot as usize];
            if p.is_mounted() {
                // Calor del cañón en lugar de munición
                let w = 200.0;
                let (x, y) = (sw - 24.0 - w, sh - 34.0);
                txt_r(def.name, sw - 24.0, y - 18.0, 18.0, CREAM);
                draw_rectangle(x, y, w, 10.0, Color::new(0.0, 0.0, 0.0, 0.5));
                let col = if p.overheated { Color::new(1.0, 0.3, 0.2, 1.0) } else { Color::new(1.0, lerp(0.85, 0.35, p.heat), 0.3, 1.0) };
                draw_rectangle(x, y, w * p.heat, 10.0, col);
                if p.overheated {
                    txt_c("¡Cañón recalentado!", cx, cy + 70.0, 22.0, col);
                }
                txt_c(&format!("{use_k} o salto: soltar la ametralladora"), cx, sh - 40.0, 16.0, DIM);
                txt_c(&format!("{}: levantarla para llevarla a otro sitio", self.keys.label(Action::Reload)), cx, sh - 62.0, 16.0, DIM);
            } else if p.is_carrying() {
                txt_r(def.name, sw - 24.0, sh - 34.0, 18.0, CREAM);
                if self.world.turret_spot(p.pos, p.yaw).is_some() {
                    txt_c(&format!("Pulsa {use_k} para fijar aquí la ametralladora"), cx, cy + 150.0, 22.0, GOLD);
                } else {
                    txt_c("Aquí no cabe la ametralladora", cx, cy + 150.0, 20.0, Color::new(1.0, 0.6, 0.4, 1.0));
                }
            } else {
                hud_ammo(sw, sh, a.mag, a.reserve, def.mag, p.grenades, (&self.r.town.weapon, p.gun_id()), def.name);
                if p.smokes > 0 {
                    txt_r(&format!("Humo ×{} ({})", p.smokes, self.keys.label(Action::Smoke)), sw - 24.0, sh - 146.0, 15.0, DIM);
                }
                if p.charges > 0 {
                    txt_r(&format!("Carga explosiva ({})", self.keys.label(Action::Charge)), sw - 24.0, sh - 164.0, 15.0, DIM);
                }
                if p.strikes > 0 && !p.glass {
                    txt_r(&format!("Radio de artillería: prismáticos ({})", self.keys.label(Action::Glass)), sw - 24.0, sh - 184.0, 16.0, GOLD);
                }
                // Nido de ametralladora libre cerca
                let near_turret = self.world.turrets.iter().enumerate().find(|(k, t)| {
                    !t.carried && t.stand.dist_flat(p.pos) < MOUNT_RANGE && !c.remotes().iter().any(|o| o.alive && o.mounted as usize == *k)
                });
                // Arma en el suelo
                if near_turret.is_none() {
                    if let Some(d) = s.drops.iter().filter(|d| d.pos.dist_flat(p.pos) < 1.4 && deia::sim::is_gun(d.gun) && deia::sim::pickup_slot(s.arms, d.gun, p.slot).is_some() && !p.guns.contains(&d.gun)).min_by(|a, b| a.pos.dist_flat(p.pos).partial_cmp(&b.pos.dist_flat(p.pos)).unwrap()) {
                        txt_c(&format!("Pulsa {use_k} para cambiar tu {} por el {}", gun(p.guns[deia::sim::pickup_slot(s.arms, d.gun, p.slot).unwrap_or(0)]).name, gun(d.gun).name), cx, cy + 150.0, 22.0, GOLD);
                    }
                }
                if let Some((_, t)) = near_turret {
                    let nat = if t.side == 1 { nation::DE } else { s.allied_nation };
                    txt_c(&format!("Pulsa {use_k} para usar la {}", gun(mounted_gun(nat)).name), cx, cy + 150.0, 22.0, GOLD);
                }
            }
            // Puerta o ventana a mano, en Zombis
            if let Some(n) = self.world.gap_near(p.pos).map(|k| self.world.planks[k]) {
                if n < PLANKS {
                    txt_c(&format!("Mantén {use_k} para tapiar ({n} de {PLANKS})"), cx, cy + 140.0, 22.0, GOLD);
                } else {
                    txt_c(&format!("Tapiado. {}: romperlo para pasar", self.keys.label(Action::Melee)), cx, cy + 140.0, 18.0, DIM);
                }
            }
            if p.ammo.iter().all(|a| a.mag == 0 && a.reserve == 0) {
                txt_c(&format!("Sin munición: coge un arma del suelo ({use_k})"), cx, cy + 90.0, 20.0, Color::new(1.0, 0.6, 0.4, 1.0));
            }
            // Pista de objetivo
            let mut hint: Option<String> = None;
            if s.mode == Mode::Sd && s.phase == Phase::Playing {
                let at_site = |k: usize| self.world.bomb_sites[k].dist_flat(p.pos) < SITE_RADIUS;
                if s.bomb_state == bomb_state::NONE && s.my_team == s.attackers && (at_site(0) || at_site(1)) {
                    hint = Some(format!("Mantén {use_k} para colocar la bomba"));
                }
                if s.bomb_state == bomb_state::PLANTED && s.my_team != s.attackers && at_site(s.bomb_site as usize % 2) {
                    hint = Some(format!("Mantén {use_k} para desactivar la bomba"));
                }
            }
            if s.mode == Mode::Ctf && s.flags.iter().any(|f| f.state == flag_state::CARRIED && f.carrier == me) {
                hint = Some("¡Llevas la bandera! Vuelve a tu base".into());
            }
            if s.progress > 0.0 {
                let w = 260.0;
                draw_rectangle(cx - w / 2.0, cy + 100.0, w, 12.0, Color::new(0.0, 0.0, 0.0, 0.6));
                draw_rectangle(cx - w / 2.0, cy + 100.0, w * s.progress.min(1.0), 12.0, GOLD);
            }
            if let Some(h) = hint {
                txt_c(&h, cx, cy + 140.0, 24.0, GOLD);
            }
            // Granada a los pies: se puede devolver
            if c.grenades().iter().any(|g| g.pos.dist_flat(p.pos) < 1.7 && (g.pos.y - p.pos.y).abs() < 1.6) {
                txt_c(&format!("¡Pulsa {use_k} para devolver la granada!"), cx, cy + 120.0, 26.0, GOLD);
            }
            if self.glass_t > 0.4 {
                self.glass_overlay(cam, p, sw, sh);
            }
            // Mira telescópica
            if p.gun().scoped() && p.ads > 0.85 {
                scope_overlay(sw, sh);
            }
            // Cuartel General: progreso dentro
            if s.mode == Mode::Hq && s.hq_state != hq_state::NONE && p.pos.dist_flat(s.hq_pos) < deia::server::HQ_RADIUS && s.hq_progress > 0.0 {
                let label = if s.hq_state == hq_state::NEUTRAL { "Tomando el cuartel general…" } else if s.hq_owner == s.my_team { "¡Están destruyendo vuestro cuartel!" } else { "Destruyendo el cuartel general…" };
                let w = 260.0;
                txt_c(label, cx, cy + 90.0, 20.0, CREAM);
                draw_rectangle(cx - w / 2.0, cy + 100.0, w, 12.0, Color::new(0.0, 0.0, 0.0, 0.6));
                draw_rectangle(cx - w / 2.0, cy + 100.0, w * s.hq_progress.min(1.0), 12.0, GOLD);
            }
        } else if s.phase != Phase::Intermission {
            // Muerto
            let line = if !c.ready {
                "Elige tus armas para entrar en combate".to_string()
            } else if s.mode == Mode::Zombies && s.phase == Phase::Playing && s.players.iter().filter(|p| !p.bot).count() > 1 {
                "Has caído: volverás con la próxima oleada si tus compañeros resisten".to_string()
            } else if s.mode == Mode::Sd && s.phase == Phase::Playing {
                "Estás fuera de combate hasta la próxima ronda · Clic: cambiar de cámara".to_string()
            } else if s.respawn_in > 0.0 {
                format!("Reaparecerás en {:.0}", s.respawn_in.ceil())
            } else {
                "Esperando…".to_string()
            };
            let who = self.killed_by.as_ref().map(|k| format!("Te ha abatido {k}")).unwrap_or_default();
            if watched.is_some() {
                self.replay_strip("REPETICIÓN", &who, team_color(1));
            } else {
                txt_c(&line, cx, sh * 0.72, 26.0, CREAM);
                txt_c(&who, cx, sh * 0.72 + 30.0, 22.0, team_color(1));
            }
        }

        // Encima de todo (también de la mira telescópica) y aunque acabes de caer
        self.draw_impacts(cam);

        // Experiencia ganada
        for (k, (t, ttl)) in self.pops.iter().enumerate() {
            let a = (ttl / 0.5).min(1.0);
            txt_c(t, cx + 160.0, cy - 40.0 - k as f32 * 24.0 - (2.2 - ttl) * 10.0, 22.0, with_alpha(GOLD, a));
        }
        // Cuartel General en pantalla
        if s.mode == Mode::Hq && s.hq_state != hq_state::NONE {
            if let Some(sp) = project(cam, s.hq_pos + V3::UP * 3.5) {
                let col = if s.hq_state == hq_state::HELD { team_color(s.hq_owner) } else { CREAM };
                diamond(sp.x, sp.y, 10.0, col);
                let my_pos = c.pred.as_ref().map(|p| p.pos).unwrap_or(cam.eye);
                txt_c(&format!("{:.0} m", s.hq_pos.dist_flat(my_pos)), sp.x, sp.y - 16.0, 15.0, CREAM);
                txt_c("Cuartel", sp.x, sp.y + 30.0, 16.0, col);
            }
        }
        self.hud_top(s, me);
        self.hud_objective(c, s);
        self.hud_voices(s, me);
        if watched.is_none() {
            self.hud_compass(c, s);
        }

        // Muertes (arriba a la derecha)
        let mut y = 100.0;
        for f in &self.feed {
            let a = (f.ttl / 0.6).min(1.0);
            let w_name = match f.weapon {
                w if (w as usize) < GUNS.len() => GUNS[w as usize].name,
                weapon::GRENADE => "granada",
                weapon::BOMB => "bomba",
                weapon::MELEE => "zarpazo",
                weapon::BASH => "culatazo",
                weapon::ARTILLERY => "artillería",
                weapon::CHARGE => "carga explosiva",
                _ => "",
            };
            let w_name = lang::tr(w_name);
            // Sin nadie detrás: ha sido cosa suya, o de la guerra
            let alone = matches!(f.weapon, weapon::SUICIDE | weapon::FALL | weapon::MORTAR);
            let mid = if alone {
                lang::tr(match f.weapon {
                    weapon::FALL => " se ha matado al caer",
                    weapon::MORTAR => " ha caído por un mortero",
                    _ => " se ha suicidado",
                })
            } else {
                format!(" [{}{}] ", w_name, if f.head { lang::tr(" · cabeza") } else { String::new() })
            };
            let kc = if teams { team_color(f.kteam) } else { CREAM };
            let vc = if teams { team_color(f.vteam) } else { CREAM };
            if alone || f.killer.is_empty() {
                let x = sw - 20.0 - text_w(&f.victim, 20.0) - text_w(&mid, 20.0);
                txt(&f.victim, x, y, 20.0, with_alpha(vc, a));
                txt(&mid, x + text_w(&f.victim, 20.0), y, 20.0, with_alpha(DIM, a));
            } else {
                let total = text_w(&f.killer, 20.0) + text_w(&mid, 20.0) + text_w(&f.victim, 20.0);
                let x = sw - 20.0 - total;
                txt(&f.killer, x, y, 20.0, with_alpha(kc, a));
                txt(&mid, x + text_w(&f.killer, 20.0), y, 20.0, with_alpha(DIM, a));
                txt(&f.victim, x + text_w(&f.killer, 20.0) + text_w(&mid, 20.0), y, 20.0, with_alpha(vc, a));
            }
            y += 24.0;
        }

        // Avisos centrales
        for (k, (text, tone_id, ttl)) in self.announces.iter().enumerate() {
            let a = (ttl / 0.6).min(1.0);
            let col = match *tone_id {
                tone::ALLIES => team_color(0),
                tone::AXIS => team_color(1),
                tone::ALERT => GOLD,
                _ => DIM,
            };
            // Por debajo del recuadro del objetivo, que un aviso largo lo pisaría
            txt_c(text, cx, (sh * 0.2).max(184.0) + k as f32 * 28.0, 22.0, with_alpha(col, a));
        }

        // Chat
        let base_y = sh - 290.0;
        let typing = self.chat.is_some();
        let lines: Vec<&(String, Color, f32)> = self.chat_log.iter().filter(|l| typing || l.2 > 0.0).collect();
        for (k, (text, col, ttl)) in lines.iter().rev().take(6).enumerate() {
            let a = if typing { 1.0 } else { (ttl / 1.0).min(1.0) };
            txt(text, 20.0, base_y - k as f32 * 22.0, 20.0, with_alpha(*col, a));
        }
        if let Some((text, team)) = &self.chat {
            let label = lang::tr(if *team { "Equipo: " } else { "Todos: " });
            draw_rectangle(16.0, base_y + 10.0, 560.0, 30.0, Color::new(0.0, 0.0, 0.0, 0.6));
            let caret = if (self.clock * 2.0) as i64 % 2 == 0 { "|" } else { "" };
            txt(&format!("{label}{text}{caret}"), 24.0, base_y + 32.0, 20.0, CREAM);
        }

        // Marcador
        if s.phase == Phase::Intermission && c.finale().is_none() || (self.keys.down(Action::Scores) && !typing) {
            self.scoreboard(s, me);
        }

        let ping = c.me_info().map(|p| p.ping).unwrap_or(0);
        txt_r(&format!("{} fps · {} ms", get_fps(), ping), sw - 10.0, 22.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.45));
        if !typing && !self.pause && !self.team_menu && s.phase != Phase::Intermission {
            let help = {
                use Action::*;
                let k = |a| self.keys.label(a);
                if teams {
                    format!("{}: marcador · {}/{}: chat · {}: equipo · {}: equipamiento · {}: culatazo · {}: humo · {}: usar · {}: hablar · Esc: menú", k(Scores), k(Chat), k(TeamChat), k(Team), k(Kit), k(Melee), k(Smoke), k(Use), k(Talk))
                } else {
                    format!("{}: marcador · {}: chat · {}: equipamiento · {}: hablar · Esc: menú", k(Scores), k(Chat), k(Kit), k(Talk))
                }
            };
            txt_c(&help, cx, sh - 14.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.35));
            if self.training() {
                let n = self.training_gun();
                txt_c(&format!("Entrenamiento · {}: siguiente arma ({} de {})", self.keys.label(Action::NextGun), n, TRAINING_GUNS.len()), cx, sh - 34.0, 17.0, GOLD);
            }
        }
    }

    fn best_strip(&self, kills: u8, k: &PlayerInfo, teams: bool) {
        let line = if kills > 1 { format!("{}: {} bajas seguidas", k.name, kills) } else { k.name.clone() };
        self.replay_strip("LA MEJOR JUGADA", &line, if teams { team_color(k.team) } else { CREAM });
    }

    /// Franja de las repeticiones: abajo, para no tapar lo que se ve.
    fn replay_strip(&self, title: &str, line: &str, col: Color) {
        let (sw, y) = (screen_width(), screen_height() - 94.0);
        draw_rectangle(0.0, y - 34.0, sw, 104.0, Color::new(0.0, 0.0, 0.0, 0.55));
        txt_c(title, sw / 2.0, y, 28.0, GOLD);
        txt_c(line, sw / 2.0, y + 30.0, 22.0, col);
        // En el vídeo no pintan nada las teclas
        if self.film.is_none() {
            txt_c(&format!("{}: saltar la repetición · {}: guardarla en vídeo", self.keys.label(Action::Jump), self.keys.label(Action::Film)), sw / 2.0, y + 54.0, 17.0, CREAM);
        }
    }

    fn hud_top(&self, s: &Snapshot, me: u8) {
        let cx = screen_width() / 2.0;
        let t = s.timer.max(0.0) as u32;
        let clock = format!("{}:{:02}", t / 60, t % 60);
        match s.phase {
            Phase::Warmup => {
                let msg = if s.timer > 0.0 {
                    format!("La partida empieza en {:.0}", s.timer.ceil())
                } else if s.players.iter().any(|p| p.bot) {
                    // Con bots solo se espera a que las personas elijan armas
                    "Esperando…".to_string()
                } else if s.mode.teams() {
                    "Calentamiento: hace falta al menos un jugador en cada equipo".to_string()
                } else {
                    "Calentamiento: esperando a más jugadores".to_string()
                };
                txt_c(s.mode.name(), cx, 34.0, 24.0, CREAM);
                txt_c(&msg, cx, 62.0, 20.0, GOLD);
                return;
            }
            Phase::RoundEnd => txt_c(&format!("Siguiente ronda en {:.0}", s.timer.ceil()), cx, 92.0, 20.0, GOLD),
            _ => {}
        }
        if s.mode == Mode::Zombies {
            txt_c(&format!("Oleada {}", s.wave.max(1)), cx, 40.0, 32.0, Color::new(0.75, 0.95, 0.6, 1.0));
            let sub = if s.zombies_left == 0 && s.timer > 0.0 { format!("La siguiente oleada llega en {:.0} s", s.timer.ceil()) } else { format!("Quedan {} zombis", s.zombies_left) };
            txt_c(&sub, cx, 66.0, 18.0, DIM);
            let boxes = s.drops.iter().filter(|d| d.gun == deia::sim::AMMO_BOX).count();
            txt_c(&format!("Cajas de munición por encontrar: {boxes}"), cx, 88.0, 16.0, DIM);
            return;
        }
        if s.mode.teams() {
            let left = format!("Aliados {}", s.team_scores[0]);
            let right = format!("{} Eje", s.team_scores[1]);
            txt_r(&left, cx - 50.0, 38.0, 30.0, team_color(0));
            txt(&right, cx + 50.0, 38.0, 30.0, team_color(1));
            let mid = if s.mode == Mode::Sd && s.bomb_state == bomb_state::PLANTED {
                format!("{:.0}", s.bomb_timer.ceil())
            } else {
                clock
            };
            let col = if s.mode == Mode::Sd && s.bomb_state == bomb_state::PLANTED { Color::new(1.0, 0.3, 0.2, 1.0) } else { CREAM };
            txt_c(&mid, cx, 38.0, 26.0, col);
            let sub = match s.mode {
                Mode::Sd => {
                    let base = if s.attackers == deia::sim::ALLIES {
                        format!("Ronda {} · atacan los Aliados · gana quien llegue a {}", s.round, s.score_limit)
                    } else {
                        format!("Ronda {} · ataca el Eje · gana quien llegue a {}", s.round, s.score_limit)
                    };
                    let planted = if s.bomb_state == bomb_state::PLANTED { lang::tr(" · ¡BOMBA COLOCADA!") } else { String::new() };
                    format!("{}{}", lang::tr(&base), planted)
                }
                Mode::Ctf => format!("Captura la bandera · {} capturas para ganar", s.score_limit),
                Mode::Hq => format!("Cuartel General · {} puntos para ganar", s.score_limit),
                _ => format!("Por equipos · {} bajas para ganar", s.score_limit),
            };
            txt_c(&sub, cx, 64.0, 18.0, DIM);
            let mine = format!("Tu equipo: {}", team_name(s.my_team));
            txt_c(&mine, cx, 84.0, 16.0, team_color(s.my_team));
        } else {
            let mut ps: Vec<&PlayerInfo> = s.players.iter().collect();
            ps.sort_by_key(|p| -(p.score as i32));
            let my = s.players.iter().find(|p| p.id == me).map(|p| p.score).unwrap_or(0);
            let lead = ps.first().map(|p| format!("Líder: {} ({})", p.name, p.score)).unwrap_or_default();
            txt_c(&format!("Tú: {my}   ·   {lead}   ·   {clock}"), cx, 38.0, 24.0, CREAM);
            txt_c(&format!("Todos contra todos · {} bajas para ganar", s.score_limit), cx, 62.0, 18.0, DIM);
        }
    }

    /// Panel «OBJETIVO ACTUAL» (arriba a la izquierda).
    fn hud_objective(&self, c: &NetClient, s: &Snapshot) {
        let me = c.my_id;
        let enemy = if s.my_team == 0 { "las tropas del Eje" } else { "las tropas aliadas" };
        let carrying = s.flags.iter().any(|f| f.state == flag_state::CARRIED && f.carrier == me);
        let text = match s.mode {
            Mode::Dm => format!("Abate a quien encuentres · {} bajas para ganar", s.score_limit),
            Mode::Hq => match s.hq_state {
                hq_state::NEUTRAL => "Toma el cuartel general".to_string(),
                hq_state::HELD if s.hq_owner == s.my_team => "Defiende el cuartel general".to_string(),
                hq_state::HELD => "Destruye el cuartel general enemigo".to_string(),
                _ => "Prepárate: va a aparecer un cuartel general".to_string(),
            },
            Mode::Zombies if s.zombies_left == 0 => "Tapia las casas y busca munición".to_string(),
            Mode::Zombies => format!("Sobrevive · oleada {} · quedan {} zombis", s.wave, s.zombies_left),
            Mode::Tdm => format!("Elimina a {enemy}"),
            Mode::Ctf => {
                let mine = s.flags[s.my_team as usize % 2];
                if carrying {
                    "Lleva la bandera enemiga a tu base".to_string()
                } else if mine.state != flag_state::HOME {
                    "Recupera tu bandera".to_string()
                } else {
                    "Captura la bandera enemiga".to_string()
                }
            }
            Mode::Sd => {
                let site = if s.bomb_site % 2 == 0 { "A" } else { "B" };
                let planted = s.bomb_state == bomb_state::PLANTED;
                match (s.my_team == s.attackers, planted) {
                    (true, false) => "Coloca la bomba en A o B".to_string(),
                    (true, true) => format!("Defiende la bomba en {site}"),
                    (false, false) => "Defiende los objetivos A y B".to_string(),
                    (false, true) => format!("Desactiva la bomba en {site}"),
                }
            }
        };
        let w = text_w(&text, 19.0).max(text_w("OBJETIVO ACTUAL", 14.0)) + 62.0;
        // Si no cabe al lado del marcador, debajo
        let (x, y) = (16.0, if 16.0 + w > screen_width() / 2.0 - 330.0 { 100.0 } else { 14.0 });
        round_rect(Rect::new(x, y, w, 58.0), 6.0, Color::new(0.08, 0.08, 0.07, 0.55));
        txt_k(FontKind::Bold, "OBJETIVO ACTUAL", x + 14.0, y + 20.0, 14.0, with_alpha(CREAM, 0.85));
        diamond(x + 24.0, y + 39.0, 7.5, GOLD);
        txt(&text, x + 40.0, y + 46.0, 19.0, CREAM);
    }

    /// Minimapa (abajo a la izquierda): gira con la vista; casas y muros,
    /// compañeros en azul, enemigos en rojo cuando disparan.
    fn hud_compass(&self, c: &NetClient, s: &Snapshot) {
        let sh = screen_height();
        let size = 170.0;
        let (x0, y0) = (18.0, sh - 52.0 - size);
        let (bx, by) = (x0 + size / 2.0, y0 + size / 2.0);
        let br = size / 2.0;
        round_rect(Rect::new(x0 - 3.0, y0 - 3.0, size + 6.0, size + 6.0), 8.0, Color::new(0.08, 0.08, 0.07, 0.6));
        round_rect(Rect::new(x0, y0, size, size), 6.0, Color::new(0.33, 0.36, 0.24, 0.75));
        let center = c
            .pred
            .as_ref()
            .map(|p| p.pos)
            .or_else(|| self.my_death.map(|d| d.0))
            .unwrap_or(V3::ZERO);
        let f = V3::from_yaw(c.view_yaw);
        let r = V3::right_of_yaw(c.view_yaw);
        let scale = br / 42.0;
        let raw = |d: V3| vec2(bx, by) + vec2(d.dot(r), -d.dot(f)) * scale;
        let to = |d: V3| {
            let v = vec2(d.dot(r), -d.dot(f)) * scale;
            let lim = br - 7.0;
            vec2(bx, by) + vec2(v.x.clamp(-lim, lim), v.y.clamp(-lim, lim))
        };
        // Planta del pueblo, recortada al recuadro
        let dpi = screen_dpi_scale();
        unsafe {
            get_internal_gl().quad_gl.scissor(Some(((x0 * dpi) as i32, (y0 * dpi) as i32, (size * dpi) as i32, (size * dpi) as i32)));
        }
        // Trincheras, patios excavados y canal, en oscuro; el lago, azul
        let bottom = if self.world.map_id == deia::world::LAKE { Color::new(0.34, 0.52, 0.62, 0.9) } else { Color::new(0.10, 0.09, 0.07, 0.75) };
        for q in &self.world.pits {
            let (lo, hi) = (q.min - center, q.max - center);
            let p = [raw(v3(lo.x, 0.0, lo.z)), raw(v3(hi.x, 0.0, lo.z)), raw(v3(hi.x, 0.0, hi.z)), raw(v3(lo.x, 0.0, hi.z))];
            draw_triangle(p[0], p[1], p[2], bottom);
            draw_triangle(p[0], p[2], p[3], bottom);
        }
        for b in &self.world.blocks {
            if b.b.max.y < 1.0 || b.b.center().dist_flat(center) > 70.0 {
                continue;
            }
            let (lo, hi) = (b.b.min - center, b.b.max - center);
            let p = [raw(v3(lo.x, 0.0, lo.z)), raw(v3(hi.x, 0.0, lo.z)), raw(v3(hi.x, 0.0, hi.z)), raw(v3(lo.x, 0.0, hi.z))];
            let col = if b.mat == deia::world::Mat::Hedge { Color::new(0.42, 0.56, 0.30, 0.9) } else { Color::new(0.86, 0.8, 0.66, 0.85) };
            draw_triangle(p[0], p[1], p[2], col);
            draw_triangle(p[0], p[2], p[3], col);
        }
        unsafe {
            get_internal_gl().quad_gl.scissor(None);
        }
        let n = to(V3::Z * 1000.0);
        txt_c("N", n.x, n.y + 6.0, 16.0, CREAM);
        let teams = s.mode.teams();
        for p in c.remotes().iter().filter(|p| p.alive) {
            let v = to(p.pos - center);
            if teams && p.team == s.my_team {
                draw_circle(v.x, v.y, 4.0, Color::new(0.35, 0.6, 1.0, 1.0));
                draw_circle_lines(v.x, v.y, 4.0, 1.0, Color::new(0.05, 0.1, 0.25, 0.8));
            } else if let Some(t) = self.fired.get(&p.id) {
                if *t < 2.5 {
                    draw_circle(v.x, v.y, 4.5, Color::new(0.95, 0.15, 0.1, 1.0 - t / 2.5));
                }
            }
        }
        match s.mode {
            Mode::Sd => {
                for (k, site) in self.world.bomb_sites.iter().enumerate() {
                    let v = to(*site - center);
                    diamond(v.x, v.y, 8.0, GOLD);
                    txt_c(if k == 0 { "A" } else { "B" }, v.x, v.y - 10.0, 15.0, GOLD);
                }
            }
            Mode::Ctf => {
                for t in 0..2 {
                    let v = to(s.flags[t].pos - center);
                    draw_rectangle(v.x - 5.0, v.y - 5.0, 10.0, 10.0, team_color(t as u8));
                }
            }
            Mode::Hq if s.hq_state != hq_state::NONE => {
                let v = to(s.hq_pos - center);
                let col = if s.hq_state == hq_state::HELD { team_color(s.hq_owner) } else { CREAM };
                diamond(v.x, v.y, 8.0, col);
            }
            Mode::Zombies => {
                // Los zombis cercanos se oyen: puntos verdes
                for p in c.remotes().iter().filter(|p| p.alive && p.nation == nation::ZOMBIE && p.pos.dist_flat(center) < 30.0) {
                    let v = to(p.pos - center);
                    draw_circle(v.x, v.y, 3.5, Color::new(0.5, 0.9, 0.3, 0.9));
                }
            }
            _ => {}
        }
        draw_triangle(vec2(bx, by - 9.0), vec2(bx - 6.5, by + 6.0), vec2(bx + 6.5, by + 6.0), WHITE);
    }

    fn scoreboard(&self, s: &Snapshot, me: u8) {
        let (sw, sh) = (screen_width(), screen_height());
        let w = 760.0f32.min(sw - 40.0);
        let x = sw / 2.0 - w / 2.0;
        let y0 = 120.0;
        let rows = s.players.len().max(1) as f32;
        // Encima de lo que se elige al acabar, las filas se aprietan para caber
        let room = sh - y0 + 20.0 - if self.next.is_some() { NEXT_H } else { 20.0 };
        let line = ((room - 70.0) / (rows + 5.5)).min(26.0);
        panel(Rect::new(x - 10.0, y0 - 40.0, w + 20.0, ((rows + 5.5) * line + 80.0).min(room + 16.0)), 0.85);
        if s.phase == Phase::Intermission {
            txt_c("FIN DE LA PARTIDA", sw / 2.0, y0 - 10.0, 30.0, GOLD);
            if self.film.is_none() && self.client.as_ref().is_some_and(|c| c.has_best()) {
                txt_r(&format!("{}: guardar en vídeo la mejor jugada", self.keys.label(Action::Film)), sw - 16.0, 48.0, 18.0, GOLD);
            }
        } else {
            txt_c(&format!("{} · {}", c_name(&self.client), s.mode.name()), sw / 2.0, y0 - 10.0, 22.0, CREAM);
        }
        let header = |y: f32| {
            txt("Jugador", x + 10.0, y, 18.0, DIM);
            txt_r("Puntos", x + w - 250.0, y, 18.0, DIM);
            txt_r("Bajas", x + w - 170.0, y, 18.0, DIM);
            txt_r("Muertes", x + w - 80.0, y, 18.0, DIM);
            txt_r("Ping", x + w - 10.0, y, 18.0, DIM);
        };
        let size = 0.77 * line;
        let row = |p: &PlayerInfo, y: f32, col: Color| {
            if p.id == me {
                draw_rectangle(x, y - 0.73 * line, w, line, Color::new(1.0, 1.0, 1.0, 0.08));
            }
            let name = if p.alive || s.mode != Mode::Sd { p.name.clone() } else { format!("{} (caído)", p.name) };
            txt(&name, x + 10.0, y, size, col);
            txt_r(&p.score.to_string(), x + w - 250.0, y, size, CREAM);
            txt_r(&p.kills.to_string(), x + w - 170.0, y, size, CREAM);
            txt_r(&p.deaths.to_string(), x + w - 80.0, y, size, CREAM);
            txt_r(&p.ping.to_string(), x + w - 10.0, y, size, DIM);
        };
        let mut y = y0 + 24.0;
        if s.mode.teams() {
            for t in [0u8, 1u8] {
                let mut ps: Vec<&PlayerInfo> = s.players.iter().filter(|p| p.team == t).collect();
                if ps.is_empty() && s.mode == Mode::Zombies {
                    continue;
                }
                ps.sort_by_key(|p| (-(p.score as i32), -(p.kills as i32)));
                txt(&format!("{} — {}", team_name(t), s.team_scores[t as usize]), x + 10.0, y, 0.92 * line, team_color(t));
                y += line;
                header(y);
                y += line;
                for p in ps {
                    row(p, y, team_color(t));
                    y += line;
                }
                y += 0.4 * line;
            }
        } else {
            let mut ps: Vec<&PlayerInfo> = s.players.iter().collect();
            ps.sort_by_key(|p| (-(p.score as i32), -(p.kills as i32)));
            header(y);
            y += line;
            for p in ps {
                row(p, y, CREAM);
                y += line;
            }
        }
        if s.phase == Phase::Intermission {
            txt_c(&format!("Siguiente partida en {:.0} s", s.timer.ceil()), sw / 2.0, y + 20.0, 20.0, DIM);
        }
    }

    /// Al acabar la partida que se aloja, se elige en qué mapa y a qué se juega después.
    fn draw_next(&mut self) {
        let snap = self.client.as_ref().and_then(|c| c.snap.as_ref());
        // Lo siguiente se elige cuando acaba la mejor jugada
        let ended = snap.is_some_and(|s| s.phase == Phase::Intermission) && self.client.as_ref().is_some_and(|c| c.finale().is_none());
        let over = snap.filter(|_| ended || self.changing).map(|s| s.mode);
        let voting = ended && !self.changing && snap.is_some_and(|s| !s.ballot.is_empty());
        let Some(mode) = over.filter(|_| voting || self.in_own_game()) else {
            if self.next.take().is_some() && !self.pause && !self.team_menu && !self.loadout_menu {
                self.last_mouse = None;
                self.grab(true);
            }
            return;
        };
        if self.next.is_none() {
            self.next = Some((mode, if self.world.scene.is_some() { 255 } else { self.world.map_id.min(deia::world::MAPS.len() as u32 - 1) as u8 }));
            self.grab(false);
        }
        if self.pause || self.team_menu || self.loadout_menu {
            return;
        }
        if voting {
            return self.draw_vote();
        }
        let (mut m, mut map) = self.next.unwrap_or((mode, 0));
        let w = 880.0f32.min(screen_width() - 60.0);
        let (x, y) = (screen_width() / 2.0 - w / 2.0, screen_height() - NEXT_H);
        panel(Rect::new(x - 16.0, y, w + 32.0, NEXT_H - 8.0), 0.95);
        txt("Elige lo siguiente:", x, y + 24.0, 20.0, CREAM);
        map = self.map_picker(None, Rect::new(x, y + 36.0, w, 50.0), false, false, &[map as usize]).map_or(map, |k| k as u8);
        let mw = (w - 40.0) / 6.0;
        for (k, o) in Mode::ALL.iter().enumerate() {
            let r = Rect::new(x + k as f32 * (mw + 8.0), y + 134.0, mw, 32.0);
            if *o == m {
                round_rect(Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), 10.0, GOLD);
            }
            if small_button(r, o.name()) {
                m = *o;
            }
        }
        self.next = Some((m, map));
        let mut choice = button(Rect::new(x + w - 290.0, y + 178.0, 290.0, 42.0), "Jugar").then_some(Choice::Play(m, map as u32));
        let left = Rect::new(x, y + 178.0, 290.0, 42.0);
        if !ended {
            if button(left, "Volver a la partida") {
                self.changing = false;
            }
        } else if mode == Mode::Zombies && button(left, "Repetir la oleada") {
            choice = Some(Choice::Wave);
        }
        if let (Some(c), Some(h)) = (choice, &self.host) {
            *h.live.choice.lock().unwrap() = Some(c);
            self.changing = false;
        }
    }

    /// Con más gente, lo siguiente se vota: tres propuestas, y cada cual puede cambiar de idea.
    fn draw_vote(&mut self) {
        let hosting = self.in_own_game();
        let Some((c, s)) = self.client.as_ref().and_then(|c| Some((c, c.snap.as_ref()?))) else { return };
        let (ballot, mine, zombies) = (s.ballot.clone(), c.vote as usize, s.mode == Mode::Zombies);
        let w = 880.0f32.min(screen_width() - 60.0);
        let (x, y) = (screen_width() / 2.0 - w / 2.0, screen_height() - NEXT_H);
        panel(Rect::new(x - 16.0, y, w + 32.0, NEXT_H - 8.0), 0.95);
        txt("Vota la siguiente partida:", x, y + 26.0, 20.0, CREAM);
        let cw = (w + 12.0) / ballot.len() as f32 - 12.0;
        let mut pick = None;
        for (k, (mode, map, votes)) in ballot.into_iter().enumerate() {
            let r = Rect::new(x + k as f32 * (cw + 12.0), y + 40.0, cw, 140.0);
            let hover = mando::hover(r);
            draw_rectangle(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, if k == mine { GOLD } else { with_alpha(CREAM, if hover { 0.7 } else { 0.15 }) });
            match deia::world::MAPS.get(map as usize) {
                Some(_) => self.map_photo(r, map as usize),
                None => draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.16, 0.27, 0.25, 1.0)),
            }
            draw_rectangle(r.x, r.y + r.h - 50.0, r.w, 50.0, Color::new(0.04, 0.08, 0.08, 0.78));
            let name = deia::world::MAPS.get(map as usize).copied().unwrap_or("El mismo mapa");
            txt(name, r.x + 10.0, r.y + r.h - 28.0, fit(FontKind::Ui, name, 20.0, r.w - 70.0), CREAM);
            txt(mode.name(), r.x + 10.0, r.y + r.h - 8.0, fit(FontKind::Ui, mode.name(), 16.0, r.w - 70.0), DIM);
            txt_r(&votes.to_string(), r.x + r.w - 12.0, r.y + r.h - 13.0, 32.0, if k == mine { GOLD } else { CREAM });
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                pick = Some(k as u8);
            }
        }
        if let (Some(k), Some(c)) = (pick, self.client.as_mut()) {
            c.vote = k;
        }
        if hosting && zombies && small_button(Rect::new(x, y + 190.0, 290.0, 34.0), "Repetir la oleada") {
            if let Some(h) = &self.host {
                *h.live.choice.lock().unwrap() = Some(Choice::Wave);
            }
        }
    }

    /// Abre el equipamiento: la primera vez, por el ejército; luego, por las armas.
    fn open_kit(&mut self) {
        self.loadout_menu = true;
        self.grab(false);
        self.kit_turn = 0.0;
        let c = self.client.as_ref();
        self.kit_step = c.is_some_and(|c| c.ready) as u8;
        self.kit_act = self.kit_step;
        let mine = c.filter(|c| c.ready).and_then(|c| c.me_info()).map(|p| p.nation);
        let default = c.and_then(|c| c.snap.as_ref()).map_or(self.settings.host_nation, |s| s.allied_nation);
        let armies = self.armies();
        self.kit_nation = [mine.unwrap_or(255), self.settings.army, default].into_iter().find(|n| armies.contains(n)).unwrap_or(armies[0]);
    }

    /// Ejércitos entre los que se puede elegir en esta partida.
    fn armies(&self) -> Vec<u8> {
        if deia::world::soviet(self.world.map_id) { vec![nation::RU, nation::DE] } else { vec![nation::US, nation::UK, nation::RU, nation::DE] }
    }

    /// Armas (corta y larga) que se llevarán con el ejército a la vista.
    fn kit_guns(&self) -> [u8; 2] {
        let ([first, second, _], _) = self.loadout().resolve_in(self.arms(), self.kit_nation);
        [first, second]
    }

    /// Regla de armas de la partida en la que se está.
    fn arms(&self) -> u8 {
        self.client.as_ref().and_then(|c| c.snap.as_ref()).map_or(0, |s| s.arms)
    }

    /// Lo que tarda el soldado en saludar, o en recargar (algo más despacio que en la partida) y encarar.
    fn kit_end(&self) -> f32 {
        match self.kit_act {
            0 => SALUTE_T,
            k => deia::sim::reload_secs(gun(self.kit_guns()[k as usize - 1]), 4, true) * 1.2 + AIM_T,
        }
    }

    /// El soldado del equipamiento, con lo elegido hasta ahora, sobre su peana.
    fn kit_soldier(&self, dg: &mut geo::Geo) {
        let [short, long] = self.kit_guns();
        // Prueba cada arma; al pasar a la siguiente se cuelga las anteriores
        let (held, spare) = [(figura::NO_GUN, [None; 2]), (short, [None; 2]), (long, [Some(short), None])][self.kit_act as usize];
        let (reload, aim, salute) = kit_pose(self.kit_act, self.kit_end(), self.kit_turn);
        let (back, up) = (-kit_side(), V3::UP);
        dg.set(geo::m::PLAIN);
        dg.obox(KIT_STAGE + back * 3.2 + up * 0.5, [back.cross(up).norm(), up, back], [18.0, 8.0, 0.05], [0.86, 0.84, 0.78, 1.0]);
        // Peana giratoria: gira ella y el soldado va encima, quieto. De frente mientras actúa,
        // algo de lado al apuntar; con las dos armas, da la vuelta despacio
        let idle = (self.kit_turn - self.kit_end()).max(0.0);
        let turn = 0.55 * aim + if self.kit_act == 2 { idle * 0.45 } else { (idle * 0.7).sin() * 0.35 };
        let yaw = kit_side().yaw() + turn + 0.25;
        kit_stand(dg, yaw);
        let look = SoldierLook {
            nation: self.kit_nation,
            gun: held,
            crouch: 0.0,
            pitch: 0.0,
            has_flag: None,
            aim,
            bare: false, variant: self.client.as_ref().map_or(0, |c| c.my_id),
            melee: 0.0,
            shout: false,
            flinch: 0.0,
            reload,
            spare,
            salute,
            mounted: None,
            size: 1.0,
            fine: true,
        };
        figura::soldier(dg, KIT_STAGE, yaw, None, 0.0, 0.0, &look);
    }

    /// Fotos del soldado del equipamiento, de cerca y a lo largo de lo que hace.
    async fn muneco(&mut self, dir: &str, what: &str) {
        let zoom: f32 = std::env::var("DEIA_ZOOM").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        for name in what.split(',') {
            // Con un número en vez de un arma, el saludo de esa nación
            let act = if let Ok(n) = name.parse() {
                self.kit_nation = n;
                0
            } else {
                let g = GUNS.iter().position(|d| d.name == name && slot_of(d.kind) < 2).expect("arma corta o larga desconocida") as u8;
                self.kit_nation = gun(g).nation;
                let slot = slot_of(gun(g).kind);
                self.settings.guns[slot] = g;
                slot as u8 + 1
            };
            self.kit_act = act;
            let end = self.kit_end();
            for k in 0..10 {
                (self.kit_act, self.kit_turn) = (act, match k {
                    _ if act == 0 => 0.2 * k as f32,
                    0..=7 => (end - AIM_T) * (0.03 + 0.125 * k as f32),
                    8 => end - 0.8,
                    _ => end + 0.01,
                });
                let mut dg = geo::Geo::new();
                self.kit_soldier(&mut dg);
                let side = kit_side();
                let at = KIT_STAGE + V3::UP * if zoom > 1.0 { 1.25 } else { 0.95 };
                let eye = at + side * 4.0 + V3::UP * 0.15;
                self.r.begin(&Cam { eye, fwd: (at - eye).norm(), up: V3::UP, fov: 32.0 / zoom }, 5.0);
                self.r.opaque(&dg);
                self.r.finish();
                get_screen_data().export_png(&format!("{dir}/{}_{k}.png", name.replace(' ', "_")));
                next_frame().await;
            }
        }
    }

    fn draw_loadout_menu(&mut self) {
        let (sw, sh) = (screen_width(), screen_height());
        let dt = get_frame_time().min(0.1);
        self.kit_turn += dt;
        self.kit_zoom += ((self.kit_act > 0) as u8 as f32 - self.kit_zoom) * (dt * 5.0).min(1.0);
        // Acaba lo que está haciendo antes de coger el arma siguiente
        if self.kit_act < self.kit_step && self.kit_turn >= self.kit_end() {
            self.kit_act += 1;
            self.kit_turn = 0.0;
        }
        let w = (sw * 0.58).min(860.0);
        let x = sw - w - sw * 0.025;
        let (y, h) = (24.0, sh - 48.0);
        panel(Rect::new(x, y, w, h), 0.94);
        let (px, pw) = (x + 16.0, w - 32.0);
        let ready = self.client.as_ref().is_some_and(|c| c.ready);
        let armies = self.armies();
        let guns = self.kit_guns();
        let before = self.kit_step;

        // Pasos: se puede volver atrás pulsando en ellos
        let mouse: Vec2 = mouse_position().into();
        let click = is_mouse_button_pressed(MouseButton::Left);
        for (k, name) in (if self.arms() % arms::ANY_ARMY == arms::CLASSIC { ["Ejército", "Arma corta", "Arma larga"] } else { ["Ejército", "Primera arma", "Segunda arma"] }).into_iter().enumerate() {
            let r = Rect::new(px + k as f32 * (pw + 8.0) / 3.0, y + 14.0, (pw - 16.0) / 3.0, 40.0);
            let on = self.kit_step == k as u8;
            let open = ready || k as u8 <= self.kit_step;
            round_rect(r, 8.0, if on { Color::new(0.62, 0.5, 0.28, 0.95) } else { Color::new(0.06, 0.10, 0.10, 0.75) });
            // El número es la tecla con la que se saca el arma; el ejército no es un arma
            let label = if k == 0 { lang::tr(name).to_string() } else { format!("{k} · {}", lang::tr(name)) };
            txt_c(&label, r.x + r.w / 2.0, r.y + 27.0, fit(FontKind::Ui, &label, 20.0, r.w - 12.0), if open { CREAM } else { DIM });
            if open && click && r.contains(mouse) {
                self.kit_step = k as u8;
                (self.kit_act, self.kit_turn) = (k as u8, 0.0);
            }
        }

        let item = |r: Rect, sel: bool, title: &str, sub: &str, side: f32| -> bool {
            let hover = mando::hover(r);
            let bg = if sel {
                Color::new(0.62, 0.5, 0.28, 0.95)
            } else if hover {
                Color::new(0.25, 0.23, 0.18, 0.9)
            } else {
                Color::new(0.12, 0.12, 0.1, 0.85)
            };
            round_rect(r, 6.0, bg);
            if side < 0.0 {
                // Casilla estrecha: el nombre arriba y el arma debajo
                txt(title, r.x + 10.0, r.y + 17.0, 15.0, CREAM);
                return hover && click;
            }
            let big = (r.h * 0.42).clamp(15.0, 24.0);
            txt(title, r.x + 14.0, r.y + r.h * 0.48, fit(FontKind::Ui, title, big, r.w - side - 24.0), CREAM);
            if r.h >= 38.0 {
                txt(sub, r.x + 14.0, r.y + r.h * 0.84, fit(FontKind::Ui, sub, 14.0, r.w - side - 24.0), DIM);
            }
            hover && click
        };
        let kind_name = |d: &deia::sim::GunDef| match d.kind {
            GunKind::Rifle if d.name != "M1 Garand" => "fusil de cerrojo",
            GunKind::Rifle => "semiautomático",
            GunKind::Semi => "semiautomático",
            GunKind::Smg => "subfusil",
            GunKind::Support => "ametralladora ligera",
            GunKind::Sniper => "con mira telescópica",
            GunKind::Shotgun => "escopeta",
            GunKind::Rocket => "lanzacohetes",
            GunKind::Pistol => "pistola",
            _ => "",
        };
        // Un clic de este fotograma en los pasos no vale también para la lista
        let step = if self.kit_step == before { before } else { 9 };
        let list: Vec<u8> = match step {
            0 => armies.clone(),
            // La que ya se lleva en el otro hueco no se repite
            1 | 2 => {
                let mut all = choices(self.arms(), self.kit_nation, step as usize - 1);
                // La escopeta la llevan todos los ejércitos: con una basta
                let mut names = std::collections::HashSet::new();
                all.retain(|&g| names.insert(gun(g).name));
                if step == 2 && all.len() > 1 {
                    all.retain(|&g| g != guns[0]);
                }
                all
            }
            _ => Vec::new(),
        };
        let cur = match step {
            0 => self.kit_nation,
            k => guns[(k as usize - 1).min(1)],
        };
        let top = y + 66.0;
        let foot = y + h - if step == 2 { 146.0 } else { 86.0 };
        // Con las armas de todos los ejércitos no caben en una columna
        let cols = list.len().div_ceil(10).max(1);
        let lines = list.len().div_ceil(cols).max(1);
        let row = ((foot - top) / lines as f32).min(if step == 0 { 92.0 } else { 58.0 });
        let cw = (pw + 6.0) / cols as f32;
        let mut pick = None;
        let mut pictures = Vec::new();
        for (k, &g) in list.iter().enumerate() {
            let r = Rect::new(px + (k / lines) as f32 * cw, top + (k % lines) as f32 * row, cw - 6.0, row - 6.0);
            let hit = if step == 0 {
                let side = if g == nation::DE { "Eje" } else { "Aliados" };
                item(r, g == cur, nation_name(g), side, 0.0)
            } else {
                let d = gun(g);
                let (side, at) = if cols == 1 { (220.0, Rect::new(r.x + r.w - 214.0, r.y + 3.0, 204.0, r.h - 6.0)) } else { (-1.0, Rect::new(r.x + 10.0, r.y + 21.0, r.w - 20.0, r.h - 24.0)) };
                pictures.push((g, at));
                item(r, g == cur, d.name, &format!("{} · cargador {}", kind_name(d), d.mag), side)
            };
            if hit {
                pick = Some((g, true));
            }
        }
        for (g, b) in pictures {
            gun_picture(&self.r.town.weapon, g, b);
        }

        // Teclado: 1-9 elige y pasa al paso siguiente; las flechas solo mueven la marca
        let keys = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9];
        if let Some(&g) = keys.iter().position(|&k| is_key_pressed(k)).and_then(|k| list.get(k)) {
            pick = Some((g, true));
        }
        let d = is_key_pressed(KeyCode::Down) as i32 - is_key_pressed(KeyCode::Up) as i32;
        if d != 0 && !list.is_empty() {
            let i = list.iter().position(|&g| g == cur).unwrap_or(0) as i32;
            pick = Some((list[(i + d).rem_euclid(list.len() as i32) as usize], false));
        }
        if let Some((g, go)) = pick {
            match step {
                0 => self.kit_nation = g,
                k => self.settings.guns[k as usize - 1] = g,
            }
            (self.kit_act, self.kit_turn) = (step, 0.0);
            if go && step < 2 {
                self.kit_step += 1;
            }
        }
        if step == 2 {
            let (name, desc) = perk_info(self.settings.perk);
            let d = stepper(px, foot + 2.0, pw, "Ventaja", name) + is_key_pressed(KeyCode::E) as i32 - is_key_pressed(KeyCode::Q) as i32;
            self.settings.perk = (self.settings.perk as i32 + d).rem_euclid(perk::COUNT as i32) as u8;
            txt(desc, px, foot + 50.0, fit(FontKind::Ui, desc, 14.0, pw), DIM);
        }

        // Pie: atrás, seguir o aceptar. Hasta la última pantalla no se sale a combatir
        let by = y + h - 78.0;
        let hint = if mando::active() { "A: elegir · Start: seguir" } else { "Ratón, o teclado: 1-9 elegir · Q/E ventaja · Intro seguir · Retroceso volver" };
        let hint = lang::tr(hint);
        txt_c(&hint, px + pw / 2.0, by + 68.0, fit(FontKind::Ui, &hint, 14.0, pw), DIM);
        if step > 0 && step < 3 && (button(Rect::new(px, by + 6.0, 150.0, 40.0), "Atrás") || is_key_pressed(KeyCode::Backspace)) {
            self.kit_step = step - 1;
            (self.kit_act, self.kit_turn) = (step - 1, 0.0);
        }
        let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        if step < 2 && (button(Rect::new(px + pw / 2.0 - 120.0, by + 6.0, 240.0, 40.0), "Siguiente") || enter) && pick.is_none() {
            self.kit_step = step + 1;
        }
        let mut ok = step == 2 && (button(Rect::new(px + pw / 2.0 - 120.0, by + 6.0, 240.0, 40.0), "Aceptar") || enter);
        // Quien ya está jugando puede salir desde cualquier paso
        if ready && step < 2 {
            ok = button(Rect::new(px + pw - 150.0, by + 6.0, 150.0, 40.0), "Aceptar");
        }

        // Bajo el soldado, lo que lleva
        let cx = x / 2.0;
        panel(Rect::new(cx - (x - 40.0) / 2.0, sh - 129.0, x - 40.0, 95.0), 0.9);
        title_c(nation_name(self.kit_nation), cx, sh - 97.0, 28.0, CREAM);
        for (k, g) in self.kit_guns().into_iter().enumerate().filter(|(k, _)| ready || self.kit_step as usize > *k) {
            let col = if self.kit_step as usize == k + 1 { GOLD } else { CREAM };
            txt_c(gun(g).name, cx, sh - 73.0 + k as f32 * 23.0, fit(FontKind::Ui, gun(g).name, 20.0, x - 64.0), col);
        }
        if self.in_own_game() {
            self.code_strip(cx, 18.0);
        }
        if ok {
            self.settings.army = self.kit_nation;
            let loadout = self.loadout();
            if let Some(c) = self.client.as_mut() {
                c.loadout = loadout;
                c.army = self.kit_nation;
                c.team_req = if self.kit_nation == nation::DE { 2 } else { 1 };
                c.ready = true;
            }
            self.settings.save();
            self.loadout_menu = false;
            self.last_mouse = None;
            self.grab(true);
        }
    }

    fn draw_team_menu(&mut self) {
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.4));
        let cx = sw / 2.0;
        let teams = self.client.as_ref().and_then(|c| c.snap.as_ref()).map(|s| s.mode.teams()).unwrap_or(false);
        panel(Rect::new(cx - 200.0, sh * 0.3 - 50.0, 400.0, 300.0), 0.9);
        txt_c("Elegir equipo", cx, sh * 0.3 - 10.0, 30.0, CREAM);
        if !teams {
            txt_c("En este modo no hay equipos", cx, sh * 0.3 + 40.0, 22.0, DIM);
        }
        let mut pick = None;
        if teams {
            if button(Rect::new(cx - 160.0, sh * 0.3 + 20.0, 320.0, 48.0), "Aliados") {
                pick = Some(1);
            }
            if button(Rect::new(cx - 160.0, sh * 0.3 + 80.0, 320.0, 48.0), "Eje") {
                pick = Some(2);
            }
        }
        let close = button(Rect::new(cx - 160.0, sh * 0.3 + 160.0, 320.0, 48.0), "Cerrar");
        if let Some(t) = pick {
            if let Some(c) = self.client.as_mut() {
                c.team_req = t;
            }
        }
        if pick.is_some() || close {
            self.team_menu = false;
            self.last_mouse = None;
            self.grab(true);
        }
    }

    fn draw_pause(&mut self) {
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.45));
        let cx = sw / 2.0;
        if let Some(sure) = self.kick_list.take() {
            self.kick_list = self.draw_kick(sure);
            return;
        }
        if self.voices {
            self.draw_voices();
            return;
        }
        panel(Rect::new(cx - 220.0, sh * 0.25 - 50.0, 440.0, 480.0), 0.9);
        txt_c(if self.alone() { "EN PAUSA" } else { "MENÚ" }, cx, sh * 0.25 - 10.0, 34.0, CREAM);
        let hosting = self.in_own_game();
        if hosting {
            self.code_strip(cx, sh * 0.25 + 368.0);
        }
        let back = button(Rect::new(cx - 180.0, sh * 0.25 + 40.0, 360.0, 48.0), "Volver a la partida");
        let team = button(Rect::new(cx - 180.0, sh * 0.25 + 100.0, 175.0, 48.0), "Equipo");
        let kit = button(Rect::new(cx + 5.0, sh * 0.25 + 100.0, 175.0, 48.0), "Equipamiento");
        if kit {
            self.pause = false;
            self.open_kit();
        }
        let playing = hosting && self.client.as_ref().and_then(|c| c.snap.as_ref()).is_some_and(|s| s.phase != Phase::Intermission);
        if button(Rect::new(cx - 180.0, sh * 0.25 + 160.0, if playing { 175.0 } else { 360.0 }, 48.0), "Ajustes") {
            self.options = true;
        }
        if playing && button(Rect::new(cx + 5.0, sh * 0.25 + 160.0, 175.0, 48.0), "Mapa y modo") {
            self.changing = true;
            self.pause = false;
        }
        let label = if hosting { "Cerrar la partida" } else { "Desconectar" };
        if button(Rect::new(cx - 180.0, sh * 0.25 + 220.0, 175.0, 48.0), "Voces") {
            self.voices = true;
        }
        if button(Rect::new(cx + 5.0, sh * 0.25 + 220.0, 175.0, 48.0), &self.friends_label()) {
            (self.friends_ui.open, self.focus) = (true, 0);
        }
        // Echar a alguien, si hay a quién
        let by_vote = self.client.as_ref().and_then(|c| c.snap.as_ref()).is_some_and(|s| s.vote_kick && s.players.iter().filter(|p| !p.bot).count() > 2);
        let company = hosting && !self.alone() || by_vote;
        let quit = button(Rect::new(cx - 180.0, sh * 0.25 + 300.0, if company { 175.0 } else { 360.0 }, 48.0), label);
        if company && button(Rect::new(cx + 5.0, sh * 0.25 + 300.0, 175.0, 48.0), "Expulsar") {
            self.kick_list = Some(String::new());
        }
        if back {
            self.pause = false;
            self.last_mouse = None;
            self.grab(true);
        }
        if team {
            self.pause = false;
            self.team_menu = true;
        }
        if quit {
            self.leave(None);
        }
    }

    /// Manda lo que se dice y reproduce lo que llega.
    fn voices(&mut self, c: &mut NetClient, dt: f32) {
        let mode = self.settings.voice;
        let typing = self.chat.is_some() || self.options || self.friends_ui.open;
        let talking = c.status == Status::Connected && (mode == 2 || mode == 1 && !typing && self.keys.down(Action::Talk));
        self.audio.talk(talking, mode == 2);
        self.speaking.retain(|_, t| {
            *t += dt;
            *t < 0.35
        });
        for block in self.audio.said() {
            c.say(&block);
            self.speaking.insert(c.my_id, 0.0);
        }
        for (who, pcm) in std::mem::take(&mut c.heard) {
            let name = c.snap.as_ref().and_then(|s| s.players.iter().find(|p| p.id == who)).map(|p| &p.name);
            if mode == 0 || name.is_some_and(|n| self.muted.contains(n)) {
                continue;
            }
            self.audio.hear(who, &pcm, self.settings.voice_volume);
            self.speaking.insert(who, 0.0);
        }
    }

    /// Guardar en vídeo la repetición: se pone otra vez desde el principio y se graba mientras se ve.
    fn film_step(&mut self, c: &mut NetClient, dt: f32) {
        if let Some((_, t)) = &mut self.film {
            *t += dt;
            self.sounds.now.set(*t);
        } else if self.chat.is_none() && self.keys.pressed(Action::Film) && (c.watched().is_some() || c.has_best()) {
            let kind = if c.has_best() { "mejor-jugada" } else { "muerte" };
            match deia::video::new_path(kind) {
                Some(p) if c.rewind() => {
                    self.film = Some((Film::start(p), 0.0));
                    self.sounds.start_log();
                }
                Some(_) => {}
                None => self.announces.push(("No se ha podido crear la carpeta de vídeos".into(), tone::ALERT, 5.0)),
            }
        }
        let announces = &mut self.announces;
        self.filmed.retain(|f| match f.lock().unwrap().take() {
            None => true,
            Some(Ok(p)) => {
                announces.push((format!("Vídeo guardado: {}", p.display()), tone::ALLIES, 7.0));
                false
            }
            Some(Err(e)) => {
                registro::note(|| format!("Vídeo sin guardar: {e}"));
                announces.push((format!("No se ha podido guardar el vídeo: {e}"), tone::ALERT, 6.0));
                false
            }
        });
    }

    /// Con el cuadro ya dibujado: lo guarda en el vídeo y, solo en pantalla, avisa de que se graba.
    fn film_frame(&mut self) {
        let Some((film, t)) = &mut self.film else { return };
        if self.client.as_ref().is_none_or(|c| c.watched().is_none()) || *t > 20.0 {
            if *t > 0.3 {
                self.end_film();
            }
            return;
        }
        let size = fit(FontKind::Ui, "Guardando vídeo", 18.0, 130.0);
        // Las letras que salen por primera vez después de leer la pantalla no se pintan: se estrenan fuera de ella
        txt("Guardando vídeo", 0.0, -60.0, size, CREAM);
        if film.wants(*t) {
            let img = get_screen_data();
            film.frame(*t, img.width as usize, img.height as usize, img.bytes);
        }
        let x = screen_width() - 190.0;
        round_rect(Rect::new(x, 24.0, 174.0, 34.0), 8.0, Color::new(0.04, 0.08, 0.08, 0.8));
        draw_circle(x + 20.0, 41.0, 7.0, Color::new(0.95, 0.2, 0.15, 0.6 + 0.4 * (self.clock * 5.0).sin()));
        txt("Guardando vídeo", x + 36.0, 47.0, size, CREAM);
    }

    fn end_film(&mut self) {
        if let Some((mut film, _)) = self.film.take() {
            self.sounds.log.take().into_iter().flatten().for_each(|n| film.note(n));
            self.filmed.push(film.finish());
        }
    }

    /// Quién está hablando, a la izquierda, debajo del objetivo.
    fn hud_voices(&self, s: &Snapshot, me: u8) {
        let mut y = 192.0;
        let mut line = |text: &str, col: Color| {
            // Un micrófono pequeño y el nombre
            let w = text_w(text, 19.0);
            round_rect(Rect::new(16.0, y - 18.0, w + 44.0, 26.0), 8.0, Color::new(0.04, 0.08, 0.08, 0.72));
            round_rect(Rect::new(27.0, y - 14.0, 7.0, 11.0), 3.5, col);
            draw_line(30.5, y - 1.0, 30.5, y + 3.0, 2.0, col);
            draw_line(26.0, y + 3.0, 35.0, y + 3.0, 2.0, col);
            txt(text, 48.0, y + 1.0, 19.0, col);
            y += 30.0;
        };
        if self.audio.broken.load(Ordering::Relaxed) && self.keys.down(Action::Talk) {
            line("No se puede usar el micrófono", Color::new(1.0, 0.6, 0.4, 1.0));
        }
        let mut now: Vec<&PlayerInfo> = s.players.iter().filter(|p| self.speaking.contains_key(&p.id)).collect();
        now.sort_by_key(|p| (p.id != me, p.id));
        for p in now {
            line(&p.name, if p.id == me { GOLD } else if s.mode.teams() { team_color(p.team) } else { CREAM });
        }
    }

    /// Lista de personas para silenciar a quien se quiera.
    fn draw_voices(&mut self) {
        const ROWS: usize = 8;
        let people: Vec<String> = self.client.as_ref().and_then(|c| Some((c, c.snap.as_ref()?))).map_or(Vec::new(), |(c, s)| s.players.iter().filter(|p| !p.bot && p.id != c.my_id).map(|p| p.name.clone()).collect());
        let (cx, y) = (screen_width() / 2.0, screen_height() * 0.25);
        let cols = people.len().div_ceil(ROWS).max(1) as f32;
        let (w, rows) = (cols * 380.0, people.len().clamp(1, ROWS) as f32);
        let x = cx - w / 2.0;
        panel(Rect::new(x - 20.0, y - 50.0, w + 40.0, 170.0 + rows * 44.0), 0.95);
        txt_c("Voces", cx, y - 14.0, 28.0, CREAM);
        if people.is_empty() {
            txt_c("Todavía no hay nadie más", cx, y + 35.0, 20.0, DIM);
        }
        for (k, name) in people.into_iter().enumerate() {
            let (px, py) = (x + (k / ROWS) as f32 * 380.0, y + 10.0 + (k % ROWS) as f32 * 44.0);
            let muted = self.muted.contains(&name);
            txt(&name, px + 10.0, py + 25.0, 20.0, if muted { DIM } else { CREAM });
            if small_button(Rect::new(px + 210.0, py, 160.0, 36.0), if muted { "Volver a oír" } else { "Silenciar" }) {
                if muted {
                    self.muted.retain(|n| *n != name);
                } else {
                    self.muted.push(name);
                }
            }
        }
        let how = match self.settings.voice {
            0 => "Las voces están desactivadas en Ajustes › Sonido".to_string(),
            1 => format!("Mantén {} para hablar", self.keys.label(Action::Talk)),
            _ => "Micrófono abierto: te oyen al hablar".to_string(),
        };
        txt_c(&how, cx, y + 30.0 + rows * 44.0, fit(FontKind::Ui, &how, 18.0, w), DIM);
        if button(Rect::new(cx - 100.0, y + 50.0 + rows * 44.0, 200.0, 44.0), "Volver") {
            self.voices = false;
        }
    }

    /// Lista de personas para echar a una. `sure` es a quién se ha elegido, por confirmar;
    /// devuelve cómo queda la lista (`None`: cerrada).
    /// Sin quien aloje (servidores dedicados) es un voto.
    fn draw_kick(&mut self, mut sure: String) -> Option<String> {
        const ROWS: usize = 8;
        let c = self.client.as_ref()?;
        let people: Vec<PlayerInfo> = c.snap.as_ref()?.players.iter().filter(|p| !p.bot && p.id != c.my_id).cloned().collect();
        let vote = !self.in_own_game();
        let (cx, y) = (screen_width() / 2.0, screen_height() * 0.25);
        let cols = people.len().div_ceil(ROWS).max(1) as f32;
        let (w, rows) = (cols * 380.0, people.len().clamp(1, ROWS) as f32);
        let x = cx - w / 2.0;
        panel(Rect::new(x - 20.0, y - 50.0, w + 40.0, 140.0 + rows * 44.0), 0.95);
        txt_c(if vote { "Votar una expulsión" } else { "¿A quién expulsas?" }, cx, y - 14.0, 28.0, CREAM);
        for (k, p) in people.iter().enumerate() {
            let (px, py) = (x + (k / ROWS) as f32 * 380.0, y + 10.0 + (k % ROWS) as f32 * 44.0);
            txt(&p.name, px + 10.0, py + 25.0, 20.0, CREAM);
            let chosen = sure == p.name;
            if small_button(Rect::new(px + 230.0, py, 140.0, 36.0), if chosen { "¿Seguro?" } else { "Expulsar" }) {
                if chosen && vote {
                    if let Some(c) = self.client.as_mut() {
                        c.oust = Some((p.id, p.name.clone()));
                    }
                    return None;
                }
                if let (true, Some(h)) = (chosen, &self.host) {
                    *h.live.choice.lock().unwrap() = Some(Choice::Kick(p.id));
                    return None;
                }
                sure = p.name.clone();
            }
        }
        (!button(Rect::new(cx - 100.0, y + 26.0 + rows * 44.0, 200.0, 44.0), "Volver")).then_some(sure)
    }

    /// Un cuadro entero: el mando, los amigos y el registro, alrededor de lo de cada pantalla.
    fn turn(&mut self) {
        let dt = get_frame_time();
        let playing = self.screen == Screen::Game && !(self.pause || self.team_menu || self.loadout_menu || self.next.is_some());
        let start = if self.screen == Screen::Game && !self.loadout_menu { KeyCode::Escape } else { KeyCode::Enter };
        mando::frame(self.settings.pad, if playing { Place::Playing } else { Place::Menu(start) }, dt.min(0.1));
        self.friends_step(dt);
        self.log_step(dt);
        self.frame();
        self.draw_toasts();
        mando::draw();
    }

    /// Apunta en el registro lo que cambia y, cada diez segundos, cómo va. Nada que diga quién juega ni dónde.
    fn log_step(&mut self, dt: f32) {
        if registro::set(self.settings.log) {
            let s = &self.settings;
            let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
            registro::note(|| format!("Registro encendido · {} · {} · {cores} núcleos · {:.0}×{:.0} · calidad {} · tinta {} · voz {}", std::env::consts::OS, render::graphics_card(), screen_width(), screen_height(), s.quality, s.paint, s.voice));
            self.logged.clear();
        }
        if !registro::on() {
            return;
        }
        let tunnel = self.tunnel.as_ref().map_or("no", |t| match t.state() {
            TunnelState::Waiting => "esperando",
            TunnelState::Ready(_) => "lista",
            TunnelState::Failed => "falla",
        });
        let pad = if mando::active() { "en uso" } else if mando::connected() { "conectado" } else { "no" };
        let friends = self.friends.list();
        let mut now = format!("Pantalla {:?} · internet {tunnel} · mando {pad} · micrófono roto {} · amigos {} de {}", self.screen, self.audio.broken.load(Ordering::Relaxed), friends.iter().filter(|f| f.1.is_some()).count(), friends.len());
        let game = self.client.as_ref().and_then(|c| Some((c, c.snap.as_ref()?)));
        if let Some((_, s)) = game {
            let people = s.players.iter().filter(|p| !p.bot).count();
            now += &format!(" · {:?} en el mapa {} · {:?} · {people} personas · propia {}", s.mode, s.map, s.phase, self.in_own_game());
        }
        if now != self.logged {
            registro::note(|| now.clone());
            self.logged = now;
        }
        if let Some(line) = self.meter.frame(dt) {
            registro::note(|| match game {
                Some((c, s)) => format!("{line} · escalón {} · {} jugadores · retraso {:.0} ms · recibidos {} kB, enviados {} kB", self.r.quality, s.players.len(), c.lag() * 1000.0, c.bytes_in / 1000, c.bytes_out / 1000),
                None => format!("{line} · escalón {}", self.r.quality),
            });
        }
    }

    fn frame(&mut self) {
        let dt = get_frame_time().min(0.1);
        self.clock += dt;
        let f11 = teclas::Input::Key(KeyCode::F11);
        if self.binding.is_none() && is_key_pressed(KeyCode::F11) && ACTIONS.iter().all(|a| self.keys.get(a.0) != f11) {
            self.settings.fullscreen = !self.settings.fullscreen;
            set_fullscreen(self.settings.fullscreen);
            self.settings.save();
        }
        // Música en los menús y ambiente de batalla en partida
        let which = if self.screen == Screen::Game { 2 } else { 1 };
        let vol = self.settings.music * if which == 1 { 0.6 } else { 0.5 };
        self.sounds.background(if vol > 0.01 { which } else { 0 }, vol);
        let fetched = self.client.as_ref().is_some_and(|c| c.fetched.is_some());
        let map = self.wanted_map();
        if fetched || map.is_some() {
            // Primero el aviso y, en el cuadro siguiente, el trabajo
            self.loading = !self.loading;
            if self.loading {
                loading_screen();
            } else if let Some(map) = map {
                self.change_map(map);
            } else {
                self.open_fetched();
            }
            return;
        }
        match self.screen.clone() {
            Screen::Main => self.screen_main(),
            Screen::Join => self.screen_join(),
            Screen::Host => self.screen_host(),
            Screen::Options => self.screen_options(),
            Screen::Training => self.screen_training(),
            Screen::Friends => {
                self.menu_background();
                self.title();
                if self.friends_panel() {
                    self.screen = Screen::Main;
                }
            }
            Screen::Calling => {
                let (code, state) = self.tunnel.as_ref().map(|t| (t.code.clone(), t.state())).unwrap_or((String::new(), TunnelState::Failed));
                match state {
                    TunnelState::Ready(addr) => self.connect_to(addr),
                    TunnelState::Failed => self.leave(Some("No se encuentra la partida. Comprueba el código y que siga abierta.".into())),
                    TunnelState::Waiting => {
                        if self.screen_message("Conectando…", &format!("Buscando la partida {code}"), "Cancelar") {
                            self.leave(None);
                        }
                    }
                }
            }
            Screen::Connecting => {
                let mut c = self.client.take().unwrap();
                c.update(&FrameInput::default(), dt, &self.world);
                let target = c.server.to_string();
                match c.status.clone() {
                    Status::Connected => {
                        let choosing = !c.ready;
                        self.client = Some(c);
                        self.screen = Screen::Game;
                        self.last_mouse = None;
                        if choosing {
                            self.open_kit();
                            self.loadout_shown = true;
                        } else {
                            self.grab(true);
                        }
                    }
                    Status::Failed(why) => {
                        self.client = Some(c);
                        self.leave(Some(why));
                    }
                    Status::Connecting => {
                        let down = c.download.as_ref().map(|d| (d.progress(), d.info.size));
                        self.client = Some(c);
                        let msg = match down {
                            Some((p, size)) => format!("Descargando el mapa del anfitrión: {} de {} MB", (p * size as f32 / 1e6).round(), (size as f32 / 1e6).ceil()),
                            None => format!("Contactando con {target}"),
                        };
                        if self.screen_message("Conectando…", &msg, "Cancelar") {
                            self.leave(None);
                        }
                        if let Some((p, _)) = down {
                            let r = Rect::new(screen_width() / 2.0 - 240.0, 356.0, 480.0, 14.0);
                            round_rect(r, 6.0, Color::new(0.0, 0.0, 0.0, 0.5));
                            round_rect(Rect::new(r.x, r.y, r.w * p.max(0.03), r.h), 6.0, GOLD);
                        }
                    }
                }
            }
            Screen::Game => {
                if is_mouse_button_pressed(MouseButton::Left) && !self.pause && !self.team_menu && !self.loadout_menu {
                    self.grab(true);
                }
                self.game_frame(dt);
                self.film_frame();
            }
            Screen::Error(msg) => {
                if self.screen_message("Aviso", &msg, "Volver") {
                    self.screen = Screen::Main;
                }
            }
        }
    }
}

/// Mira telescópica: todo negro salvo el círculo, con retícula.
fn scope_overlay(sw: f32, sh: f32) {
    let (cx, cy) = (sw / 2.0, sh / 2.0);
    let r = sh * 0.44;
    let black = Color::new(0.02, 0.02, 0.02, 1.0);
    draw_rectangle(0.0, 0.0, cx - r, sh, black);
    draw_rectangle(cx + r, 0.0, sw - cx - r, sh, black);
    // Esquinas del cuadrado alrededor del círculo
    let steps = 48;
    for k in 0..steps {
        let a0 = k as f32 / steps as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / steps as f32 * std::f32::consts::TAU;
        let p0 = vec2(cx + a0.cos() * r, cy + a0.sin() * r);
        let p1 = vec2(cx + a1.cos() * r, cy + a1.sin() * r);
        let far = |a: f32| {
            let (c, s) = (a.cos(), a.sin());
            let k = r * 1.5 / c.abs().max(s.abs());
            vec2(cx + c * k, cy + s * k)
        };
        draw_triangle(p0, p1, far(a1), black);
        draw_triangle(p0, far(a1), far(a0), black);
    }
    draw_circle_lines(cx, cy, r, 3.0, black);
    let ink = Color::new(0.02, 0.02, 0.02, 0.9);
    draw_line(cx - r, cy, cx - 6.0, cy, 1.5, ink);
    draw_line(cx + 6.0, cy, cx + r, cy, 1.5, ink);
    draw_line(cx, cy + 6.0, cx, cy + r, 2.5, ink);
    draw_line(cx, cy - r, cx, cy - r * 0.35, 1.5, ink);
}

/// Rombo de objetivo (contorno oscuro y relleno de color).
fn diamond(x: f32, y: f32, r: f32, col: Color) {
    let ink = Color::new(0.1, 0.08, 0.06, 0.8);
    let (a, b, c, d) = (vec2(x, y - r - 2.0), vec2(x + r + 2.0, y), vec2(x, y + r + 2.0), vec2(x - r - 2.0, y));
    draw_triangle(a, b, c, ink);
    draw_triangle(a, c, d, ink);
    let (a, b, c, d) = (vec2(x, y - r), vec2(x + r, y), vec2(x, y + r), vec2(x - r, y));
    draw_triangle(a, b, c, col);
    draw_triangle(a, c, d, col);
    let k = r * 0.45;
    let (a, b, c, d) = (vec2(x, y - k), vec2(x + k, y), vec2(x, y + k), vec2(x - k, y));
    draw_triangle(a, b, c, ink);
    draw_triangle(a, c, d, ink);
}

/// Tarima del soldado que se equipa: por encima de los tejados, con un papel detrás,
/// como en las láminas.
const KIT_STAGE: V3 = V3 { x: 0.0, y: 60.0, z: 0.0 };

/// Lo que dura el saludo, y el encare que va detrás de la recarga de cada arma (segundos)
const SALUTE_T: f32 = 1.8;
const AIM_T: f32 = 1.6;
/// Saludo: segundo y postura, según la tabla del dueño (0 firmes, 0,45 brazo ante el cinturón, 1 en la visera)
const SALUTE: [(f32, f32); 7] = [(0.0, 0.0), (0.18, 0.45), (0.32, 0.85), (0.40, 1.0), (1.30, 1.0), (1.55, 0.45), (1.80, 0.0)];

/// Recarga, encare y saludo del soldado del equipamiento, `t` segundos después de elegir.
fn kit_pose(act: u8, end: f32, t: f32) -> (Option<f32>, f32, f32) {
    // Sube, se mantiene y baja; `slow`, lo que tarda en subir o bajar
    let hold = |from: f32, slow: f32| {
        let k = ((t - from) / slow).min((end - t) / slow).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    if act == 0 {
        let pose = SALUTE.windows(2).find(|w| t < w[1].0).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0));
        return (None, 0.0, pose);
    }
    let load = end - AIM_T;
    ((t < load).then_some(t / load), hold(load, 0.32), 0.0)
}

/// Peana del soldado: un torno de madera con aro de latón. Todo lo que lleva encima
/// (juntas, clavos y la chapa del frente) va con `yaw`, para que se vea girar.
fn kit_stand(g: &mut geo::Geo, yaw: f32) {
    let (f, r, u) = (V3::from_yaw(yaw), V3::right_of_yaw(yaw), V3::UP);
    let ax = [r, u, f];
    let (wood, dark, brass) = ([0.62, 0.43, 0.27, 1.0], [0.30, 0.19, 0.12, 1.0], [0.80, 0.62, 0.28, 1.0]);
    g.set(geo::m::PLAIN);
    g.cylinder(KIT_STAGE - u * 0.20, KIT_STAGE - u * 0.075, 0.74, 0.72, 48, dark, true);
    g.cylinder(KIT_STAGE - u * 0.075, KIT_STAGE - u * 0.045, 0.70, 0.70, 48, brass, true);
    g.cylinder(KIT_STAGE - u * 0.045, KIT_STAGE, 0.67, 0.655, 48, wood, true);
    // Juntas de las tablas
    for k in -3..=3 {
        let x = k as f32 * 0.17;
        g.obox(KIT_STAGE + r * x, ax, [0.005, 0.004, (0.64f32 * 0.64 - x * x).sqrt()], dark);
    }
    for k in 0..16 {
        let d = V3::from_yaw(yaw + (k as f32 + 0.5) * std::f32::consts::TAU / 16.0);
        g.obox(KIT_STAGE - u * 0.137 + d * 0.727, [d.cross(u).norm(), u, d], [0.014, 0.014, 0.008], brass);
    }
    // Chapa del frente
    g.obox(KIT_STAGE - u * 0.137 + f * 0.728, ax, [0.13, 0.036, 0.010], brass);
}

/// De dónde mira la cámara del equipamiento: con el sol de lado, que marca las sombras.
fn kit_side() -> V3 {
    V3::from_yaw(geo::sun_dir().yaw() - 0.85)
}

/// Cámara del equipamiento: el soldado a la izquierda y sitio para las listas.
fn kit_camera(zoom: f32) -> Cam {
    let side = kit_side();
    let eye = KIT_STAGE + side * 5.0 + V3::UP * 1.25;
    let right = (-side).cross(V3::UP).norm();
    let aspect = (screen_width() / screen_height()).clamp(1.2, 2.4);
    let (up, fov) = (0.62 + 0.12 * zoom, 39.0 - 11.0 * zoom);
    let off = 3.05 * (fov * 0.5).to_radians().tan();
    Cam { eye, fwd: (KIT_STAGE + V3::UP * up + right * (off * aspect) - eye).norm(), up: V3::UP, fov }
}

/// El arma de perfil en el rectángulo `b` (pegada a la derecha).
fn gun_picture(tex: &Texture2D, idx: u8, b: Rect) {
    let Some((v, i)) = armas::profile(idx) else { return };
    let (mut lo, mut hi) = ([9.0f32; 2], [-9.0f32; 2]);
    for (p, ..) in v {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let k = (b.w / (hi[0] - lo[0])).min(b.h / (hi[1] - lo[1]));
    let y0 = b.y + (b.h - (hi[1] - lo[1]) * k) / 2.0;
    // Primero el contorno de tinta y encima el arma
    let draw = |dx: f32, dy: f32, ink: bool| {
        let vertices = v.iter().map(|(p, t, l)| {
            let l = if ink { 0.10 } else { *l * 1.15 };
            let c = if ink { Color::new(l, l * 0.9, l * 0.9, 1.0) } else { Color::new(l, l, l, 1.0) };
            macroquad::models::Vertex::new(b.x + b.w - (hi[0] - p[0]) * k + dx, y0 + (hi[1] - p[1]) * k + dy, 0.0, t[0], t[1], c)
        });
        draw_mesh(&Mesh { vertices: vertices.collect(), indices: i.clone(), texture: Some(tex.clone()) });
    };
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        draw(dx, dy, true);
    }
    draw(0.0, 0.0, false);
}

fn hud_ammo(sw: f32, sh: f32, mag: u32, reserve: u32, mag_size: u32, grenades: u8, art: (&Texture2D, u8), name: &str) {
    let y = sh - 24.0;
    let low = mag * 4 <= mag_size;
    let big_col = if low { Color::new(1.0, 0.45, 0.35, 1.0) } else { WHITE };
    let gn = grenades.to_string();
    let res = reserve.to_string();
    let big = mag.to_string();
    // De derecha a izquierda: granadas, reserva, cargador
    let mut x = sw - 24.0;
    let wg = text_w(&gn, 30.0);
    txt(&gn, x - wg, y, 30.0, WHITE);
    x -= wg + 8.0;
    // granada: cuerpo y espoleta
    draw_circle(x - 8.0, y - 10.0, 8.0, WHITE);
    draw_rectangle(x - 11.0, y - 23.0, 6.0, 5.0, WHITE);
    draw_line(x - 5.0, y - 21.0, x, y - 15.0, 2.0, WHITE);
    x -= 26.0;
    draw_line(x, y - 30.0, x, y + 2.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.6));
    x -= 12.0;
    let wr = text_w(&res, 24.0);
    txt(&res, x - wr, y, 24.0, Color::new(1.0, 1.0, 1.0, 0.85));
    x -= wr + 12.0;
    draw_line(x, y - 30.0, x, y + 2.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.6));
    x -= 12.0;
    let wb = text_w(&big, 46.0);
    txt(&big, x - wb, y + 2.0, 46.0, big_col);
    // Silueta y nombre del arma encima
    gun_picture(art.0, art.1, Rect::new(sw - 226.0, y - 92.0, 200.0, 50.0));
    txt_r(name, sw - 26.0, y - 100.0, 16.0, with_alpha(CREAM, 0.8));
}

fn c_name(c: &Option<NetClient>) -> String {
    c.as_ref().map(|c| c.server_name.clone()).unwrap_or_default()
}

// ----------------------------------------------------------------------
// Capturas automáticas (solo para desarrollo)
// ----------------------------------------------------------------------

/// Posturas de cada arma en las capturas
const DEMO_POSES: usize = 6;

/// Con la variable de entorno `DEIA_CAPTURA=carpeta`, el juego abre una
/// partida local con bots, coloca la cámara en varios sitios y guarda
/// capturas en esa carpeta. Sirve para revisar los gráficos sin jugar.
struct Demo {
    dir: String,
    step: usize,
    t: f32,
    stop: Arc<AtomicBool>,
}

fn demo_bot(addr: std::net::SocketAddr, name: String, stop: Arc<AtomicBool>, seed: u64) {
    let world = World::load_map(demo_map());
    let Ok(mut c) = NetClient::connect_map(addr, &name, world.map_id) else { return };
    let mut rng = Rng::new(seed);
    let mut goal = world.waypoints[rng.index(world.waypoints.len())];
    let mut yaw_off = 0.0f32;
    while !stop.load(Ordering::Relaxed) {
        let mut inp = FrameInput::default();
        if let Some(p) = c.pred.as_ref() {
            if p.pos.dist_flat(goal) < 2.0 || rng.chance(0.002) {
                goal = world.waypoints[rng.index(world.waypoints.len())];
            }
            let next = world.nav_target(p.pos, goal);
            let want = (next - p.pos).yaw();
            inp.look_yaw = deia::math::wrap_angle(want - c.view_yaw) * 0.2;
            yaw_off += 0.01;
            inp.fwd = if rng.chance(0.97) { 1.0 } else { 0.0 };
            inp.crouch = (yaw_off * 0.3).sin() > 0.85;
        }
        c.update(&inp, 1.0 / 60.0, &world);
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    c.disconnect();
}

impl App {
    /// Devuelve la cámara impuesta por la demo, si la hay.
    fn demo_camera(&self, step: usize) -> Option<Cam> {
        let look = |eye: V3, target: V3, fov: f32| Some(Cam { eye, fwd: (target - eye).norm(), up: V3::UP, fov });
        if self.world.map_id != 0 {
            // Las mismas capturas, con sitios de cada mapa
            let shots: [([f32; 3], [f32; 3], f32); 8] = if self.world.map_id == deia::world::TUNIS {
                [
                    ([-1.5, 1.75, -25.0], [-14.0, 3.6, 6.0], 72.0),
                    ([13.0, 1.75, -9.5], [-8.0, -0.6, 3.0], 74.0),
                    ([-30.0, 17.0, -52.0], [4.0, 0.0, 2.0], 76.0),
                    ([-29.0, 1.75, -9.5], [-46.0, 4.6, 4.0], 74.0),
                    ([36.0, 1.75, 6.5], [50.0, 2.2, -6.0], 74.0),
                    ([-37.0, 5.0, -50.0], [-15.0, 3.6, -38.0], 70.0),
                    ([-4.5, -1.35, -5.6], [4.0, -1.0, 6.0], 78.0),
                    ([-1.5, 1.75, -25.0], [-14.0, 3.6, 6.0], 72.0),
                ]
            } else if self.world.map_id == deia::world::PAMPLONA {
                [
                    ([1.0, 1.75, 14.8], [5.0, 7.8, 32.0], 78.0),
                    ([-32.0, 1.75, 14.0], [-32.0, 3.6, -20.0], 74.0),
                    ([30.0, 25.0, -50.0], [-4.0, 0.0, 0.0], 74.0),
                    ([24.0, 1.75, -38.0], [2.0, 4.6, -14.0], 76.0),
                    ([-14.0, 1.75, 17.0], [-34.0, 3.6, 17.5], 74.0),
                    ([26.0, 1.75, -6.0], [2.0, 2.0, -7.0], 74.0),
                    ([4.0, 1.75, 21.0], [34.0, 9.0, 18.0], 76.0),
                    ([1.0, 1.75, 14.8], [5.0, 7.8, 32.0], 78.0),
                ]
            } else if self.world.map_id == deia::world::LAKE {
                [
                    ([13.0, 1.75, -20.0], [22.5, 1.5, 4.0], 74.0),
                    ([10.5, 1.75, 1.0], [-14.0, 2.0, 0.0], 74.0),
                    ([52.0, 34.0, -44.0], [2.0, 0.0, 4.0], 74.0),
                    ([-30.4, 1.75, -5.6], [-36.6, 2.0, -13.0], 78.0),
                    ([20.0, 1.65, 1.0], [38.0, 1.0, 6.0], 76.0),
                    ([-38.9, 1.75, -4.6], [-43.0, 1.3, -14.0], 76.0),
                    ([-8.0, 5.0, 33.0], [6.0, 1.5, 6.0], 80.0),
                    ([13.0, 1.75, -20.0], [22.5, 1.5, 4.0], 74.0),
                ]
            } else if self.world.map_id == deia::world::BURGUNDY {
                [
                    ([-12.0, 1.75, -16.0], [2.0, 4.0, 6.0], 74.0),
                    ([-47.8, 1.75, -34.0], [-49.5, 1.5, 0.0], 70.0),
                    ([-46.0, 21.0, -50.0], [2.0, 0.0, 0.0], 74.0),
                    ([33.0, 1.75, -30.0], [47.0, 0.9, -12.0], 74.0),
                    ([10.6, -1.35, 0.4], [-8.0, -1.9, 0.6], 80.0),
                    ([18.0, 1.75, 15.0], [-8.0, 4.6, 24.0], 74.0),
                    ([0.0, 1.75, -34.5], [-22.0, 3.4, -28.0], 74.0),
                    ([-12.0, 1.75, -16.0], [2.0, 4.0, 6.0], 74.0),
                ]
            } else if self.world.map_id == deia::world::BRECOURT {
                [
                    ([-24.0, 0.28, -2.5], [-37.0, -0.9, -2.4], 74.0),
                    ([-9.0, 1.75, -9.5], [-15.0, 0.1, -1.0], 72.0),
                    ([-40.0, 20.0, -34.0], [4.0, 0.0, 8.0], 74.0),
                    ([3.0, 1.75, 23.0], [-6.0, 3.6, 40.0], 74.0),
                    ([-18.5, 0.25, 3.5], [-4.0, -0.4, 3.0], 76.0),
                    ([30.0, 1.75, -30.0], [30.0, 0.8, 0.0], 70.0),
                    ([-43.4, 1.05, 0.9], [-46.2, 0.2, -4.0], 74.0),
                    ([-24.0, 0.28, -2.5], [-37.0, -0.9, -2.4], 74.0),
                ]
            } else if self.world.map_id == deia::world::STATION {
                [
                    ([-23.0, 2.6, -8.8], [2.0, 2.2, -4.6], 72.0),
                    ([-25.0, 1.75, -19.5], [0.0, 4.4, -29.0], 74.0),
                    ([-44.0, 22.0, -52.0], [2.0, 0.0, -4.0], 74.0),
                    ([17.0, 1.75, -35.0], [-14.0, 3.4, -36.5], 76.0),
                    ([-27.0, 6.25, 9.0], [2.0, 1.0, -14.0], 74.0),
                    ([0.0, -1.35, -15.0], [0.0, -1.6, 10.0], 74.0),
                    ([3.6, 2.65, -2.2], [-6.0, 2.2, -2.0], 80.0),
                    ([-20.5, 2.6, -6.2], [2.0, 2.6, -1.0], 72.0),
                ]
            } else if self.world.map_id == deia::world::ROSTOV {
                [
                    ([-29.0, 2.0, -13.0], [2.0, 3.0, 2.0], 74.0),
                    ([-10.0, 3.0, -3.0], [12.0, 2.6, 1.0], 76.0),
                    ([-46.0, 24.0, -46.0], [6.0, 0.0, 4.0], 74.0),
                    ([-40.2, 1.75, -34.0], [-36.0, 2.4, -20.0], 78.0),
                    ([-26.0, 0.35, -9.0], [6.0, 0.6, 1.0], 74.0),
                    ([24.0, 1.75, -19.6], [-14.0, 5.0, -14.0], 74.0),
                    ([-12.4, 5.9, 1.0], [20.0, 0.0, 16.0], 78.0),
                    ([-29.0, 2.0, -13.0], [2.0, 3.0, 2.0], 74.0),
                ]
            } else if self.world.map_id == deia::world::ALAMEIN {
                [
                    ([-20.0, 1.75, -10.5], [0.0, 2.4, 7.0], 72.0),
                    ([-26.5, 0.25, -16.5], [-6.0, -0.2, -16.5], 76.0),
                    ([-44.0, 22.0, -46.0], [4.0, 0.0, 4.0], 74.0),
                    ([-46.0, 1.75, -53.0], [-36.0, 1.4, -42.0], 74.0),
                    ([-39.0, 1.7, -28.8], [-34.0, 1.3, 0.0], 74.0),
                    ([3.0, 4.0, -31.0], [-4.0, 1.0, 6.0], 70.0),
                    ([22.0, 1.75, 3.2], [0.0, 2.4, 3.0], 72.0),
                    ([-20.0, 1.75, -10.5], [0.0, 2.4, 7.0], 72.0),
                ]
            } else if self.world.map_id == deia::world::LENINGRAD {
                [
                    ([-31.0, 1.9, 1.4], [6.0, 3.6, -4.0], 74.0),
                    ([-18.0, 1.75, -33.0], [-36.0, 3.0, -20.0], 76.0),
                    ([-46.0, 30.0, -54.0], [4.0, 0.0, 2.0], 74.0),
                    ([0.0, 1.75, -50.0], [0.0, 3.6, 0.0], 74.0),
                    ([-23.0, -1.35, -30.0], [-42.0, -1.7, -30.0], 78.0),
                    ([44.0, 1.75, -33.0], [22.0, 3.4, -16.0], 76.0),
                    ([-18.6, 2.3, -3.3], [-13.0, 2.1, -2.6], 80.0),
                    ([-31.0, 1.9, 1.4], [6.0, 3.6, -4.0], 74.0),
                ]
            } else if self.world.map_id == deia::world::VILLERS {
                [
                    ([-4.6, 1.75, -52.0], [2.0, 2.8, 0.0], 70.0),
                    ([-3.0, 1.75, -13.0], [-24.0, 4.0, 3.0], 74.0),
                    ([-46.0, 25.0, -52.0], [4.0, 0.0, 2.0], 74.0),
                    ([-57.0, 1.75, -56.0], [-40.0, 1.8, -36.0], 74.0),
                    ([21.0, 1.75, -8.0], [44.0, 1.8, -20.0], 74.0),
                    ([-12.5, 4.95, -34.0], [2.0, 1.0, -18.0], 74.0),
                    ([12.0, 1.75, 12.0], [-8.0, 2.6, -12.0], 74.0),
                    ([-4.6, 1.75, -52.0], [2.0, 2.8, 0.0], 70.0),
                ]
            } else if self.world.map_id == deia::world::RHINE {
                [
                    ([8.0, 1.75, -11.0], [-16.0, 4.2, 10.0], 74.0),
                    ([43.4, 1.75, -26.0], [52.0, 0.4, 2.0], 72.0),
                    ([-52.0, 24.0, -46.0], [18.0, 0.0, 4.0], 74.0),
                    ([27.7, 1.75, -50.0], [28.0, 4.2, -6.0], 74.0),
                    ([-52.0, 1.75, -12.6], [-40.0, 5.0, 1.0], 74.0),
                    ([57.0, 0.3, -30.0], [34.0, 3.6, -4.0], 74.0),
                    ([-22.0, 1.75, 30.0], [-10.0, 4.4, 8.0], 74.0),
                    ([8.0, 1.75, -11.0], [-16.0, 4.2, 10.0], 74.0),
                ]
            } else if self.world.map_id == deia::world::MERE {
                [
                    ([-4.6, 1.75, -28.0], [-0.6, 9.6, -5.0], 72.0),
                    ([-27.0, 1.75, 9.0], [2.0, 4.0, 2.0], 74.0),
                    ([-38.0, 21.0, -56.0], [2.0, 1.0, 0.0], 74.0),
                    ([14.0, 1.75, 17.5], [40.0, 3.6, -9.0], 74.0),
                    ([-44.0, 1.75, -57.5], [-28.0, 1.6, -50.0], 74.0),
                    ([-13.0, 4.95, -31.0], [4.0, 5.0, 6.0], 70.0),
                    ([0.0, 1.75, 7.8], [0.0, 4.0, -8.0], 76.0),
                    ([-4.6, 1.75, -28.0], [-0.6, 9.6, -5.0], 72.0),
                ]
            } else {
                [
                    ([-1.5, 1.75, -40.0], [0.0, 3.4, 0.0], 68.0),
                    ([5.0, 1.7, -13.0], [-10.0, 3.0, 8.0], 72.0),
                    ([-34.0, 17.0, -44.0], [4.0, 1.0, 6.0], 74.0),
                    ([-30.0, 1.7, -17.0], [-52.0, 1.0, -34.0], 70.0),
                    ([32.0, 1.7, -16.0], [40.0, 1.4, 0.0], 68.0),
                    ([14.0, 4.35, 5.4], [4.0, 0.5, 40.0], 65.0),
                    ([12.0, 1.7, -9.5], [15.5, 2.0, 6.0], 78.0),
                    ([-1.5, 1.75, -40.0], [0.0, 3.4, 0.0], 68.0),
                ]
            };
            let (e, t, f) = shots[[2, 3, 6, 7, 9, 10, 12].iter().position(|&s| s == step).unwrap_or(7)];
            let (e, t) = (v3(e[0], e[1], e[2]), v3(t[0], t[1], t[2]));
            if step != 4 && step != 8 {
                return (step >= 2 && step != 5).then_some(Cam { eye: e, fwd: (t - e).norm(), up: V3::UP, fov: f });
            }
        }
        match step {
            2 => look(v3(-2.8, 1.75, -50.0), v3(1.0, 4.6, 0.0), 68.0),
            3 => look(v3(-10.0, 1.7, -27.0), v3(6.0, 2.6, 6.0), 72.0),
            4 => {
                let c = self.client.as_ref()?;
                let p = c.remotes().into_iter().filter(|p| p.alive).min_by(|a, b| {
                    a.pos.dist(v3(0.0, 0.0, 0.0)).partial_cmp(&b.pos.dist(v3(0.0, 0.0, 0.0))).unwrap()
                })?;
                let f = V3::from_yaw(p.yaw);
                let eye = p.pos + f * 3.2 + V3::right_of_yaw(p.yaw) * 1.2 + V3::UP * 1.5;
                look(eye, p.pos + V3::UP * 1.1, 55.0)
            }
            6 => look(v3(-30.0, 13.0, -30.0), v3(2.0, 6.0, 20.0), 72.0),
            7 => look(v3(-14.0, 1.8, 26.0), v3(3.0, 9.0, 44.0), 75.0),
            8 if (4..7).contains(&self.demo_view) => look(v3(0.0, 1.3, 26.4), v3(0.0, 1.3, 30.0), 47.0),
            8 if self.demo_view == 2 => look(v3(0.0, 1.6, 27.4), v3(0.0, 1.55, 30.0), 24.0),
            8 => look(v3(0.0, 1.35, 27.0), v3(0.0, 0.95, 30.0), 47.0),
            9 => look(v3(-1.0, 1.7, 22.5), v3(5.6, 1.4, 29.5), 62.0),
            10 => look(v3(3.0, 1.7, 14.0), v3(-6.0, 3.0, 6.0), 65.0),
            12 => look(v3(-0.6, 1.8, -31.8), v3(-3.1, 1.1, -28.4), 60.0),
            13.. => look(v3(-2.8, 1.7, -40.0), v3(0.5, 3.4, 0.0), if self.demo_gun.is_some_and(|g| g.1 > 0.5) { 50.0 } else { 70.0 }),
            _ => None,
        }
    }

    fn demo_frame(&mut self, demo: &mut Demo, dt: f32) -> bool {
        demo.t += dt;
        let shot = |name: &str, dir: &str| {
            let path = format!("{dir}/{name}.png");
            get_screen_data().export_png(&path);
            println!("captura: {path}");
        };
        // Con DEIA_PAISAJES, fotos grandes de todos los mapas, sin soldados ni marcador
        if std::env::var_os("DEIA_PAISAJES").is_some() {
            const VIEWS: [usize; 6] = [2, 3, 6, 7, 9, 10];
            let (map, view) = (demo.step / VIEWS.len(), demo.step % VIEWS.len());
            if map >= deia::world::MAPS.len() {
                return false;
            }
            if self.world.map_id != map as u32 {
                self.change_map(map as u32);
            }
            // A mitad del paso de los aviones no: que salga el cielo limpio
            self.clock = 30.0;
            if let Some(cam) = self.demo_camera(VIEWS[view]) {
                self.scenery(&cam);
                unsafe { get_internal_gl() }.flush();
                shot(&format!("{:02}_{}", map + 1, view + 1), &demo.dir);
            }
            demo.step += 1;
            return true;
        }
        // Con DEIA_PANTALLAS solo se revisan los menús, en todos los idiomas
        if std::env::var_os("DEIA_PANTALLAS").is_some() {
            let k = demo.step;
            if k % 2 == 1 {
                shot(&format!("{}_{}", lang::current(), ["crear", "unirse", "entreno", "juego", "imagen", "sonido", "teclas", "menu"][k / 2 % 8]), &demo.dir);
            } else {
                let Some(l) = lang::LANGS.get(k / 16) else { return false };
                lang::set(l.0);
                self.settings.lang = l.0.into();
                self.settings.host_bots = 12;
                let at = k / 2 % 8;
                self.options_tab = (at as u8).saturating_sub(3);
                self.screen = [Screen::Host, Screen::Join, Screen::Training, Screen::Options, Screen::Main][if at == 7 { 4 } else { at.min(3) }].clone();
            }
            demo.step += 1;
            return true;
        }
        match demo.step {
            0 => {
                if demo.t > 0.5 {
                    shot("menu", &demo.dir);
                    self.settings.host_port = 28977;
                    self.settings.host_modes = vec!["tdm".into()];
                    self.start_host(None);
                    if self.host.is_some() {
                        let addr: std::net::SocketAddr = ([127, 0, 0, 1], self.settings.host_port).into();
                        for k in 0..5 {
                            let stop = demo.stop.clone();
                            std::thread::spawn(move || demo_bot(addr, format!("Bot{k}"), stop, k as u64 + 7));
                        }
                    }
                    demo.step = 1;
                    demo.t = 0.0;
                }
            }
            1 => {
                // Para mirar solo soldados y armas no hace falta que empiece la batalla
                if demo.t > if ["DEIA_SOLDADOS", "DEIA_MAPA"].iter().any(|v| std::env::var_os(v).is_some()) { 1.5 } else { 6.0 } {
                    demo.step = if std::env::var_os("DEIA_SOLDADOS").is_some() { 8 } else { 2 };
                    demo.t = 0.0;
                }
            }
            8 => {
                if demo.t > 0.2 {
                    shot(&format!("modelos_{}", self.demo_view), &demo.dir);
                    self.demo_view += 1;
                    demo.t = 0.0;
                    if self.demo_view == if std::env::var_os("DEIA_SOLDADOS").is_some() { std::env::var("DEIA_VISTAS").map_or(8, |v| v.parse().unwrap_or(8)) } else { 4 } {
                        // Con DEIA_SOLDADOS=n solo se revisan los soldados y las armas desde la n
                        demo.step = std::env::var("DEIA_SOLDADOS").map_or(9, |v| 13 + DEMO_POSES * v.parse::<usize>().unwrap_or(0));
                    }
                }
            }
            2 | 3 | 4 | 6 | 7 | 9 | 10 => {
                if demo.t > 0.4 {
                    let name = ["", "", "pueblo", "puente", "soldados", "", "tejados", "iglesia", "modelos", "tanque", "detalle"][demo.step];
                    shot(name, &demo.dir);
                    demo.step = if demo.step == 4 { 5 } else { demo.step + 1 };
                    demo.t = 0.0;
                }
            }
            5 => {
                if demo.t > 0.4 {
                    shot("primera_persona", &demo.dir);
                    demo.step = 6;
                    demo.t = 0.0;
                }
            }
            11 => {
                if !self.loadout_menu {
                    self.open_kit();
                }
                (self.kit_step, self.kit_act) = (2, 2);
                if demo.t > 1.0 {
                    shot("equipamiento", &demo.dir);
                    self.loadout_menu = false;
                    demo.step = 12;
                    demo.t = 0.0;
                }
            }
            12 => {
                if demo.t > 0.4 {
                    shot("ametralladora", &demo.dir);
                    demo.step = 13;
                    demo.t = 0.0;
                }
            }
            // Todas las armas, en la mano y apuntando
            k @ 13.. if (k - 13) / DEMO_POSES < deia::sim::GUNS.len() => {
                let (g, pose) = (((k - 13) / DEMO_POSES) as u8, (k - 13) % DEMO_POSES);
                if self.demo_seen == k {
                    shot(&format!("arma_{g:02}_{pose}"), &demo.dir);
                    demo.step += 1;
                } else {
                    // DEIA_RECARGA=parcial: con balas aún dentro
                    let dry = std::env::var("DEIA_RECARGA").map_or(true, |v| v != "parcial");
                    let at = |t: f32| armas::motion(g, 9.0, dry, Some(t), if dry { 6 } else { 3 });
                    // Cadera, apuntando, cerrojo atrás y tres momentos de la recarga
                    let m = [Default::default(), Default::default(), armas::motion(g, armas::eject_delay(g).unwrap_or(9.0), false, None, 0), at(0.27), at(0.52), at(0.80)][pose];
                    // Con DEIA_RECARGA, seis momentos de la recarga
                    let m = if std::env::var_os("DEIA_RECARGA").is_some() { at(0.10 + 0.15 * pose as f32) } else { m };
                    self.demo_gun = Some((g, (pose == 1 && std::env::var_os("DEIA_RECARGA").is_none()) as u8 as f32, m));
                    self.demo_seen = k;
                }
            }
            _ => {
                demo.stop.store(true, Ordering::Relaxed);
                self.leave(None);
                return false;
            }
        }
        true
    }
}

fn loading_screen() {
    let (cx, cy) = (screen_width() / 2.0, screen_height() / 2.0);
    clear_background(Color::new(0.80, 0.89, 0.95, 1.0));
    title_c("Eginbeharraren deia", cx, cy, 56.0, Color::new(0.24, 0.30, 0.36, 1.0));
    bold_c("Preparando el mapa…", cx, cy + 44.0, 22.0, Color::new(0.30, 0.38, 0.44, 1.0));
}

#[macroquad::main(window_conf)]
async fn main() {
    // Cualquier error grave (también del servidor en su hilo) queda en el registro
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current().name().unwrap_or("principal").to_string();
        registro::error(&format!("ERROR en el hilo «{thread}»: {info}"));
    }));
    load_fonts();
    // Pantalla de carga mientras se prepara el escenario
    for _ in 0..2 {
        loading_screen();
        next_frame().await;
    }
    let mut demo = std::env::var("DEIA_CAPTURA").ok().map(|dir| {
        let _ = std::fs::create_dir_all(&dir);
        Demo { dir, step: 0, t: 0.0, stop: Arc::new(AtomicBool::new(false)) }
    });
    let mut settings = if demo.is_some() { Settings { host_map: demo_map() as u8, host_maps: vec![demo_map() as u8], host_weather: false, ..Default::default() } } else { Settings::load() };
    if std::env::var("DEIA_PINTURA").map(|v| v == "no").unwrap_or(false) {
        settings.paint = false;
    }
    if let Ok(l) = std::env::var("DEIA_IDIOMA") {
        settings.lang = l;
    }
    lang::set(&settings.lang);
    let sounds = Sounds::load(settings.volume).await;
    let t0 = get_time();
    let mut app = App::new(settings, sounds);
    if demo.is_some() {
        println!("escenario preparado en {:.2} s", get_time() - t0);
    }
    // DEIA_INTRO=archivo.mp4 la graba (hace falta ffmpeg)
    if let Ok(f) = std::env::var("DEIA_INTRO") {
        app.intro(Some(f)).await;
        return;
    }
    if demo.is_none() {
        app.intro(None).await;
    }
    // El soldado del equipamiento de cerca: DEIA_MUNECO="Thompson,Kar98k,0" (armas o, con un número, el saludo de esa nación)
    if let (Some(d), Ok(what)) = (demo.as_ref(), std::env::var("DEIA_MUNECO")) {
        app.muneco(&d.dir, &what).await;
        return;
    }
    // Banco de pruebas: el mismo escenario quieto, para comparar tiempos e imágenes entre versiones
    if let (Some(d), Ok(n)) = (demo.as_ref(), std::env::var("DEIA_BANCO")) {
        let n = n.parse().unwrap_or(10);
        for step in [2, 3, 6, 7, 9, 10, 12] {
            let Some(cam) = app.demo_camera(step) else { continue };
            // El mejor cuadro: lo demás es ruido de la máquina
            let mut ms = f64::MAX;
            for _ in 0..n {
                let t0 = get_time();
                app.r.begin(&cam, 5.0);
                app.r.finish();
                next_frame().await;
                ms = ms.min((get_time() - t0) * 1000.0);
            }
            app.r.begin(&cam, 5.0);
            app.r.finish();
            get_screen_data().export_png(&format!("{}/banco_{step}.png", d.dir));
            println!("vista {step}: {ms:.0} ms");
            next_frame().await;
        }
        // Lo que cuesta al procesador preparar veinte soldados, y cómo se ven a varias distancias
        let look = |k: u8| SoldierLook { nation: k % 4, gun: deia::sim::nation_gun(k % 4, GunKind::Rifle), crouch: 0.0, pitch: 0.0, has_flag: None, aim: 1.0, bare: false, variant: k, shout: false, melee: 0.0, flinch: 0.0, reload: None, spare: [None; 2], salute: 0.0, mounted: None, size: 1.0, fine: false };
        let cam = Cam { eye: v3(0.0, 1.7, -60.0), fwd: V3::Z, up: V3::UP, fov: 70.0 };
        for far in [6.0f32, 14.0, 24.0, 40.0, 70.0] {
            let (mut g, mut best) = (Geo::new(), [f64::MAX; 2]);
            for _ in 0..40 {
                let t0 = get_time();
                g.clear();
                for k in 0..20u8 {
                    let p = v3((k as f32 - 9.5) * far * 0.06, 0.0, far - 60.0);
                    g.lod = if std::env::var_os("DEIA_ENTERO").is_some() { 0 } else { app.r.lod(&cam, p) };
                    figura::soldier(&mut g, p, 0.3 * k as f32, None, 0.9, 1.0, &look(k));
                }
                let t1 = get_time();
                each_mesh(&g, |m| assert!(!m.indices.is_empty()));
                best = [best[0].min(t1 - t0), best[1].min(get_time() - t1)];
            }
            println!("vista soldados a {far} m: {} vértices, crear {:.2} ms, empaquetar {:.2} ms", g.v.len(), best[0] * 1000.0, best[1] * 1000.0);
            app.r.begin(&cam, 5.0);
            app.r.opaque(&g);
            app.r.finish();
            get_screen_data().export_png(&format!("{}/soldados_{far}.png", d.dir));
            next_frame().await;
        }
        return;
    }
    prevent_quit();
    loop {
        if is_quit_requested() {
            let online = app.tunnel.is_some();
            app.leave(None);
            if demo.is_none() {
                app.settings.save();
            }
            if online {
                // Que dé tiempo a avisar a los demás
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            break;
        }
        if let Some(d) = demo.as_mut() {
            app.demo_step = d.step;
        }
        let ft0 = get_time();
        app.turn();
        let ft = get_time() - ft0;
        if ft > 1.0 {
            registro::note(|| format!("Cuadro lento: {:.0} ms en {:?}", ft * 1000.0, app.screen));
        }
        if let Some(mut d) = demo.take() {
            let dt = get_frame_time().min(0.1);
            if app.demo_frame(&mut d, dt) {
                demo = Some(d);
            } else {
                break;
            }
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_soldado_saluda_recarga_y_apunta() {
        // Empieza y acaba firmes, y a mitad tiene la mano en la visera
        assert_eq!([0.0, 0.18, 0.40, 1.20, 1.55, 9.0].map(|t| kit_pose(0, SALUTE_T, t).2), [0.0, 0.45, 1.0, 1.0, 0.45, 0.0]);
        for (act, end) in [(1, 3.9), (2, 4.2), (3, 3.6)] {
            assert!(matches!(kit_pose(act, end, 0.5), (Some(_), aim, _) if aim == 0.0));
            assert_eq!(kit_pose(act, end, end - 0.8), (None, 1.0, 0.0));
            assert_eq!(kit_pose(act, end, end + 1.0), (None, 0.0, 0.0));
        }
    }
}
