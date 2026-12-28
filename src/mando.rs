//! Mando de consola, para quien tenga uno: el teclado y el ratón siguen igual.
//!
//! En los menús mueve una flecha (palanca) o salta de botón en botón (cruceta).
//! `main.rs` y compañía preguntan por el ratón y las teclas a las funciones de
//! aquí, que suman lo del mando a lo de verdad: así ningún menú se entera.

use crate::teclas::Action;
use macroquad::prelude::{draw_circle, draw_triangle, get_last_key_pressed, vec2, Color, KeyCode, MouseButton, Rect, Vec2};
use std::cell::RefCell;

/// Botones, en el orden de `NAMES`.
const A: usize = 0;
const B: usize = 1;
const X: usize = 2;
const Y: usize = 3;
const LB: usize = 4;
const RB: usize = 5;
const SELECT: usize = 6;
pub const START: usize = 7;
const L3: usize = 8;
const R3: usize = 9;
const UP: usize = 10;
const DOWN: usize = 11;
const LEFT: usize = 12;
const RIGHT: usize = 13;
const LT: usize = 14;
const RT: usize = 15;
const NAMES: [&str; 16] = ["A", "B", "X", "Y", "LB", "RB", "Select", "Start", "L3", "R3", "↑", "↓", "←", "→", "LT", "RT"];

/// Para qué sirve cada botón en la partida: acción, botón y si hay que mantenerlo.
pub const LAYOUT: [(Action, usize, bool); 20] = [
    (Action::Fire, RT, false),
    (Action::Aim, LT, false),
    (Action::Jump, A, false),
    (Action::Crouch, B, false),
    (Action::Prone, B, true),
    (Action::Reload, X, false),
    (Action::Use, X, true),
    (Action::Swap, Y, false),
    (Action::Smoke, LB, false),
    (Action::Charge, LB, true),
    (Action::Grenade, RB, false),
    (Action::Sprint, L3, false),
    (Action::Melee, R3, false),
    (Action::Order, UP, false),
    (Action::Glass, UP, true),
    (Action::Kit, DOWN, false),
    (Action::Film, LEFT, false),
    (Action::NextGun, LEFT, false),
    (Action::Talk, RIGHT, false),
    (Action::Scores, SELECT, false),
];
/// Un botón con dos usos: menos de esto es pulsarlo; más, mantenerlo
const HOLD: f32 = 0.28;

/// Lo que dice el aparato: botones y ejes (palancas de -1 a 1, arriba y derecha en positivo; gatillos de 0 a 1).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Raw {
    buttons: u16,
    left: [f32; 2],
    right: [f32; 2],
    triggers: [f32; 2],
}

/// Qué hay en pantalla: de eso depende para qué sirve cada botón.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Playing,
    /// Un menú; dentro, qué tecla hace Start
    Menu(KeyCode),
}

struct Pad {
    device: Option<sys::Device>,
    /// Segundos hasta volver a buscar un mando
    search: f32,
    raw: Raw,
    /// Botones de este cuadro y del anterior
    now: u16,
    before: u16,
    held: [f32; 16],
    dt: f32,
    /// El último botón se pulsó en otra pantalla: soltarlo aquí no cuenta
    stale: u16,
    place: Place,
    run: bool,
    /// Lo último que se ha tocado es el mando
    active: bool,
    cursor: Vec2,
    mouse: Vec2,
    /// Botones de los menús: los del cuadro anterior y los que se van dibujando
    zones: [Vec<Rect>; 2],
    repeat: f32,
}

impl Pad {
    const NEW: Pad = Pad {
        device: None,
        search: 0.0,
        raw: Raw { buttons: 0, left: [0.0; 2], right: [0.0; 2], triggers: [0.0; 2] },
        now: 0,
        before: 0,
        held: [0.0; 16],
        dt: 0.0,
        stale: 0,
        place: Place::Playing,
        run: false,
        active: false,
        cursor: Vec2::ZERO,
        mouse: Vec2::ZERO,
        zones: [Vec::new(), Vec::new()],
        repeat: 0.0,
    };
}

thread_local! {
    static PAD: RefCell<Pad> = const { RefCell::new(Pad::NEW) };
}

/// Palanca sin el temblor del centro y con más pulso cerca de él.
fn stick(v: [f32; 2], curve: f32) -> Vec2 {
    let v = vec2(v[0], v[1]);
    let k = ((v.length() - 0.16) / 0.80).clamp(0.0, 1.0);
    v.normalize_or_zero() * k.powf(curve)
}

impl Pad {
    fn is(&self, b: usize) -> bool {
        self.now >> b & 1 == 1
    }
    fn hit(&self, b: usize) -> bool {
        self.is(b) && self.before >> b & 1 == 0
    }

    /// Lo que cambia en un cuadro, con lo que acaba de decir el aparato.
    fn step(&mut self, raw: Raw, place: Place, dt: f32, screen: Vec2) {
        (self.raw, self.dt) = (raw, dt);
        self.before = self.now;
        self.now = raw.buttons;
        for (k, b) in [LT, RT].into_iter().enumerate() {
            // Con margen entre pulsar y soltar: si no, a medio gatillo dispararía a trompicones
            let on = raw.triggers[k] > if self.before >> b & 1 == 1 { 0.25 } else { 0.4 };
            self.now = self.now & !(1 << b) | (on as u16) << b;
        }
        if self.now != self.before || stick(raw.left, 1.0) != Vec2::ZERO || stick(raw.right, 1.0) != Vec2::ZERO {
            self.active = true;
        }
        if std::mem::discriminant(&place) != std::mem::discriminant(&self.place) {
            self.stale = self.before;
            self.run = false;
            self.zones = Default::default();
        }
        self.place = place;
        for b in 0..16 {
            if self.hit(b) {
                self.stale &= !(1 << b);
                self.held[b] = 0.0;
            } else if self.is(b) {
                self.held[b] += dt;
            }
        }
        let move_ = stick(raw.left, 1.0);
        self.run = move_.y > 0.5 && (self.run != self.hit(L3));
        if let Place::Menu(_) = place {
            let speed = screen.y * 1.1 * dt;
            self.cursor = (self.cursor + stick(raw.left, 1.7) * vec2(1.0, -1.0) * speed).clamp(Vec2::ZERO, screen - 1.0);
            self.zones.swap(0, 1);
            self.zones[1].clear();
            self.repeat -= dt;
            for (b, d) in [(UP, vec2(0.0, -1.0)), (DOWN, vec2(0.0, 1.0)), (LEFT, vec2(-1.0, 0.0)), (RIGHT, vec2(1.0, 0.0))] {
                let again = self.is(b) && self.held[b] > 0.4 && self.repeat <= 0.0;
                if self.hit(b) || again {
                    self.repeat = 0.14;
                    if let Some(r) = next_zone(&self.zones[0], self.cursor, d) {
                        self.cursor = r.center();
                    }
                }
            }
        }
    }

    /// (se acaba de pulsar, está pulsado) para una acción de la partida.
    fn action(&self, a: Action) -> (bool, bool) {
        if self.place != Place::Playing {
            return (false, false);
        }
        if a == Action::Sprint {
            return (self.hit(L3), self.run || self.is(L3));
        }
        LAYOUT.iter().filter(|l| l.0 == a).fold((false, false), |(p, d), &(_, b, long)| {
            if self.stale >> b & 1 == 1 {
                return (p, d);
            }
            let double = LAYOUT.iter().any(|l| l.1 == b && l.2);
            let (on, hit) = match (double, long) {
                (false, _) => (self.is(b), self.hit(b)),
                // Justo al pasar el tiempo; `held` no se borra al soltar
                (true, true) => (self.is(b) && self.held[b] >= HOLD, self.is(b) && self.held[b] >= HOLD && self.held[b] - self.dt < HOLD),
                (true, false) => {
                    let tap = !self.is(b) && self.before >> b & 1 == 1 && self.held[b] < HOLD;
                    (tap, tap)
                }
            };
            (p || hit, d || on)
        })
    }

    fn key(&self, k: KeyCode) -> bool {
        match (self.place, k) {
            (Place::Playing, KeyCode::Escape) => self.hit(START),
            (Place::Menu(start), _) => k == start && self.hit(START) || k == KeyCode::Escape && self.hit(B),
            _ => false,
        }
    }
}

/// El botón al que salta la cruceta: el más cercano en esa dirección, mejor si está enfrente.
fn next_zone(zones: &[Rect], at: Vec2, d: Vec2) -> Option<Rect> {
    let cost = |r: &Rect| {
        let near = at.clamp(vec2(r.x, r.y), vec2(r.x + r.w, r.y + r.h));
        let along = (r.center() - at).dot(d);
        let aside = (near - at).dot(vec2(d.y, d.x)).abs();
        (along > 3.0 && !r.contains(at)).then_some(along + aside * 2.5)
    };
    zones.iter().filter_map(|r| cost(r).map(|c| (c, *r))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|z| z.1)
}

/// Una vez por cuadro, antes de dibujar nada.
pub fn frame(on: bool, place: Place, dt: f32) {
    PAD.with_borrow_mut(|p| {
        if !on {
            (p.device, p.active, p.now, p.before) = (None, false, 0, 0);
            return;
        }
        p.search -= dt;
        if p.device.is_none() && p.search <= 0.0 {
            p.search = 2.0;
            p.device = sys::Device::find();
        }
        let mouse: Vec2 = macroquad::prelude::mouse_position().into();
        let by_hand = mouse.distance(p.mouse) > 3.0 || get_last_key_pressed().is_some() || macroquad::prelude::is_mouse_button_pressed(MouseButton::Left);
        p.mouse = mouse;
        if by_hand {
            p.active = false;
        }
        if !p.active {
            p.cursor = mouse;
        }
        let raw = match p.device.as_mut().map(|d| d.read()) {
            Some(Some(raw)) => raw,
            Some(None) => {
                // Desenchufado: todo suelto
                p.device = None;
                Raw::default()
            }
            None => return,
        };
        let was = p.active;
        p.step(raw, place, dt, vec2(macroquad::prelude::screen_width(), macroquad::prelude::screen_height()));
        if was != p.active && place != Place::Playing {
            macroquad::prelude::show_mouse(!p.active);
        }
    })
}

/// La flecha del mando en los menús, por encima de todo lo demás.
pub fn draw() {
    PAD.with_borrow(|p| {
        if !p.active || p.place == Place::Playing {
            return;
        }
        let c = p.cursor;
        for (k, col) in [(1.0, Color::new(0.1, 0.08, 0.06, 1.0)), (0.72, Color::new(1.0, 0.82, 0.45, 1.0))] {
            let at = c + vec2(1.0, 2.0) * (1.0 - k) * 9.0;
            draw_triangle(at, at + vec2(0.0, 26.0) * k, at + vec2(19.0, 18.0) * k, col);
            draw_circle(at.x + 7.0 * k, at.y + 20.0 * k, 4.0 * k, col);
        }
    })
}

pub fn connected() -> bool {
    PAD.with_borrow(|p| p.device.is_some())
}

/// Se está jugando con el mando.
pub fn active() -> bool {
    PAD.with_borrow(|p| p.active)
}

/// Andar: (derecha, adelante), de -1 a 1.
pub fn walk() -> Vec2 {
    PAD.with_borrow(|p| if p.active { stick(p.raw.left, 1.0) } else { Vec2::ZERO })
}

/// Girar: (derecha, arriba), de -1 a 1.
pub fn look() -> Vec2 {
    PAD.with_borrow(|p| if p.active { stick(p.raw.right, 1.9) } else { Vec2::ZERO })
}

pub fn down(a: Action) -> bool {
    PAD.with_borrow(|p| p.action(a).1)
}

pub fn pressed(a: Action) -> bool {
    PAD.with_borrow(|p| p.action(a).0)
}

/// El botón de una acción, para los avisos en pantalla, si se juega con el mando.
pub fn label(a: Action) -> Option<&'static str> {
    active().then(|| LAYOUT.iter().find(|l| l.0 == a).map(|l| NAMES[l.1])).flatten()
}

pub fn name(b: usize) -> &'static str {
    NAMES[b]
}

// ---- Lo que usan los menús en lugar de lo de macroquad ----

pub fn mouse_position() -> (f32, f32) {
    PAD.with_borrow(|p| if p.active && p.place != Place::Playing { p.cursor.into() } else { macroquad::prelude::mouse_position() })
}

/// ¿Está el ratón, o la flecha del mando, encima de este botón? De paso lo apunta para la cruceta.
pub fn hover(r: Rect) -> bool {
    PAD.with_borrow_mut(|p| p.zones[1].push(r));
    r.contains(mouse_position().into())
}

fn click(f: impl Fn(&Pad) -> bool) -> bool {
    PAD.with_borrow(|p| p.place != Place::Playing && f(p))
}

pub fn is_mouse_button_pressed(b: MouseButton) -> bool {
    macroquad::prelude::is_mouse_button_pressed(b) || b == MouseButton::Left && click(|p| p.hit(A))
}

pub fn is_mouse_button_down(b: MouseButton) -> bool {
    macroquad::prelude::is_mouse_button_down(b) || b == MouseButton::Left && click(|p| p.is(A))
}

pub fn is_key_pressed(k: KeyCode) -> bool {
    macroquad::prelude::is_key_pressed(k) || PAD.with_borrow(|p| p.key(k))
}

/// Ubuntu: `/dev/input/js*`, que puede leer quien tiene la sesión abierta.
#[cfg(not(windows))]
mod sys {
    use super::*;
    use std::io::{ErrorKind, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    unsafe extern "C" {
        fn ioctl(fd: i32, request: std::ffi::c_ulong, ...) -> i32;
    }
    const O_NONBLOCK: i32 = 0o4000;
    const AXMAP: std::ffi::c_ulong = 0x8040_6a32;
    const BTNMAP: std::ffi::c_ulong = 0x8400_6a34;

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub(super) enum Axis {
        /// Palanca (0 izquierda, 1 derecha), componente y signo
        Stick(usize, usize, f32),
        Trigger(usize),
        Hat(bool),
        None,
    }

    /// Qué botón y qué eje es cada número de los que manda el aparato.
    pub(super) struct Map {
        pub(super) buttons: Vec<Option<usize>>,
        pub(super) axes: Vec<Axis>,
    }

    impl Map {
        /// De los códigos del sistema. `named`: los del medio van por su letra (X, Y) y no por su sitio.
        pub(super) fn new(buttons: &[u16], axes: &[u8], named: bool) -> Map {
            let (north, west) = if named { (X, Y) } else { (Y, X) };
            // Los de Xbox por Bluetooth mandan los gatillos por el pedal y el freno, y la palanca derecha por donde otros los gatillos
            let pedals = axes.contains(&9) && axes.contains(&10);
            Map {
                buttons: buttons
                    .iter()
                    .map(|b| match b {
                        0x130 => Some(A),
                        0x131 => Some(B),
                        0x133 => Some(north),
                        0x134 => Some(west),
                        0x136 => Some(LB),
                        0x137 => Some(RB),
                        0x13a => Some(SELECT),
                        0x13b => Some(START),
                        0x13d => Some(L3),
                        0x13e => Some(R3),
                        0x220 => Some(UP),
                        0x221 => Some(DOWN),
                        0x222 => Some(LEFT),
                        0x223 => Some(RIGHT),
                        _ => None,
                    })
                    .collect(),
                axes: axes
                    .iter()
                    .map(|a| match a {
                        0 => Axis::Stick(0, 0, 1.0),
                        1 => Axis::Stick(0, 1, -1.0),
                        2 if pedals => Axis::Stick(1, 0, 1.0),
                        5 if pedals => Axis::Stick(1, 1, -1.0),
                        2 | 10 => Axis::Trigger(0),
                        5 | 9 => Axis::Trigger(1),
                        3 if !pedals => Axis::Stick(1, 0, 1.0),
                        4 if !pedals => Axis::Stick(1, 1, -1.0),
                        16 => Axis::Hat(false),
                        17 => Axis::Hat(true),
                        _ => Axis::None,
                    })
                    .collect(),
            }
        }

        /// Un aviso del aparato: instante (4 octetos), valor (2), clase y número.
        pub(super) fn apply(&self, raw: &mut Raw, e: [u8; 8]) {
            let v = i16::from_le_bytes([e[4], e[5]]);
            let mut set = |b: usize, on: bool| raw.buttons = raw.buttons & !(1 << b) | (on as u16) << b;
            match (e[6] & 0x7f, e[7] as usize) {
                (1, n) => {
                    if let Some(&Some(b)) = self.buttons.get(n) {
                        set(b, v != 0);
                    }
                }
                (2, n) => match self.axes.get(n) {
                    Some(&Axis::Stick(s, k, sign)) => (if s == 0 { &mut raw.left } else { &mut raw.right })[k] = sign * v as f32 / 32767.0,
                    // Al enchufarlo dice cero, que sería medio apretado, hasta que se toca
                    Some(&Axis::Trigger(k)) => raw.triggers[k] = if e[6] & 0x80 != 0 { 0.0 } else { (v as f32 + 32767.0) / 65534.0 },
                    Some(&Axis::Hat(vertical)) => {
                        let (less, more) = if vertical { (UP, DOWN) } else { (LEFT, RIGHT) };
                        set(less, v < -16000);
                        set(more, v > 16000);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    pub(super) const XPAD: ([u16; 11], [u8; 8]) = ([0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e], [0, 1, 2, 3, 4, 5, 16, 17]);

    pub struct Device {
        file: std::fs::File,
        map: Map,
        raw: Raw,
        test: bool,
    }

    impl Device {
        fn open(path: &str) -> Option<std::fs::File> {
            std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(path).ok()
        }

        pub fn find() -> Option<Device> {
            // Para las pruebas: un mando de mentira que escribe en una tubería
            if let Ok(path) = std::env::var("DEIA_MANDO") {
                return Some(Device { file: Device::open(&path)?, map: Map::new(&XPAD.0, &XPAD.1, true), raw: Raw::default(), test: true });
            }
            (0..8).find_map(|n| {
                let file = Device::open(&format!("/dev/input/js{n}"))?;
                let (mut buttons, mut axes) = ([0u16; 512], [0u8; 64]);
                // SAFETY: el sistema escribe como mucho 1024 y 64 octetos, lo que miden las dos listas
                let ok = unsafe { ioctl(file.as_raw_fd(), BTNMAP, buttons.as_mut_ptr()) >= 0 && ioctl(file.as_raw_fd(), AXMAP, axes.as_mut_ptr()) >= 0 };
                // Ratones y sensores de movimiento también salen aquí: un mando tiene botón A
                if !ok || !buttons.contains(&0x130) {
                    return None;
                }
                let driver = std::fs::read_link(format!("/sys/class/input/js{n}/device/device/driver")).unwrap_or_default();
                let named = !driver.file_name().is_some_and(|d| ["playstation", "sony", "nintendo"].iter().any(|k| d.to_string_lossy().contains(k)));
                Some(Device { file, map: Map::new(&buttons, &axes, named), raw: Raw::default(), test: false })
            })
        }

        /// Cómo está ahora; `None` si lo han desenchufado.
        pub(super) fn read(&mut self) -> Option<Raw> {
            let mut e = [0u8; 8];
            // Con tope: un aparato averiado no puede parar el juego
            for _ in 0..512 {
                match self.file.read(&mut e) {
                    Ok(8) => self.map.apply(&mut self.raw, e),
                    Ok(_) if self.test => break,
                    Err(x) if x.kind() == ErrorKind::WouldBlock => break,
                    _ => return None,
                }
            }
            Some(self.raw)
        }
    }
}

/// Windows: XInput (los de Xbox y compatibles) y, para los de PlayStation, el sistema clásico.
#[cfg(windows)]
mod sys {
    use super::*;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct XState {
        packet: u32,
        buttons: u16,
        lt: u8,
        rt: u8,
        lx: i16,
        ly: i16,
        rx: i16,
        ry: i16,
    }
    /// `JOYINFOEX`: tamaño, qué se pide, X, Y, Z, R, U, V, botones, cuántos, cruceta y dos sin uso
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Joy([u32; 13]);

    #[link(name = "xinput9_1_0", kind = "raw-dylib")]
    unsafe extern "system" {
        fn XInputGetState(user: u32, state: *mut XState) -> u32;
    }
    #[link(name = "winmm", kind = "raw-dylib")]
    unsafe extern "system" {
        fn joyGetPosEx(id: u32, info: *mut Joy) -> u32;
        fn joyGetDevCapsA(id: usize, caps: *mut u32, size: u32) -> u32;
    }
    const SONY: u32 = 0x054C;

    fn xinput(user: u32) -> Option<Raw> {
        let mut s = XState::default();
        // SAFETY: `XState` es la estructura que rellena XInput
        if unsafe { XInputGetState(user, &mut s) } != 0 {
            return None;
        }
        // Bits de XInput, en el orden de los nuestros
        let bits = [0x1000, 0x2000, 0x4000, 0x8000, 0x100, 0x200, 0x20, 0x10, 0x40, 0x80, 1, 2, 4, 8];
        let buttons = bits.iter().enumerate().fold(0, |b, (k, bit)| b | ((s.buttons & bit != 0) as u16) << k);
        let f = |v: i16| v as f32 / 32767.0;
        Some(Raw { buttons, left: [f(s.lx), f(s.ly)], right: [f(s.rx), f(s.ry)], triggers: [s.lt as f32 / 255.0, s.rt as f32 / 255.0] })
    }

    fn sony(id: u32) -> Option<Raw> {
        let mut j = Joy::default();
        (j.0[0], j.0[1]) = (52, 0xff);
        // SAFETY: la estructura mide lo que dice su primer campo
        if unsafe { joyGetPosEx(id, &mut j) } != 0 {
            return None;
        }
        let [_, _, x, y, z, r, u, v, b, _, pov, ..] = j.0;
        // Cuadrado, equis, círculo, triángulo, L1, R1, L2, R2, Share, Options, L3, R3
        let ours = [X, A, B, Y, LB, RB, 16, 16, SELECT, START, L3, R3];
        let mut buttons = ours.iter().enumerate().filter(|(k, o)| **o < 16 && b >> k & 1 == 1).fold(0u16, |n, (_, o)| n | 1 << o);
        if pov < 36000 {
            // En centésimas de grado desde arriba, hacia la derecha
            for (at, o) in [(0, UP), (9000, RIGHT), (18000, DOWN), (27000, LEFT)] {
                let far = (pov as i32 - at).rem_euclid(36000);
                buttons |= ((far.min(36000 - far) <= 4500) as u16) << o;
            }
        }
        let f = |v: u32| v as f32 / 32767.5 - 1.0;
        Some(Raw { buttons, left: [f(x), -f(y)], right: [f(z), -f(r)], triggers: [u as f32 / 65535.0, v as f32 / 65535.0] })
    }

    pub enum Device {
        Xbox(u32),
        Sony(u32),
    }

    impl Device {
        pub fn find() -> Option<Device> {
            (0..4).find(|&n| xinput(n).is_some()).map(Device::Xbox).or_else(|| {
                (0..4)
                    .find(|&n| {
                        let mut caps = [0u32; 101];
                        // SAFETY: `JOYCAPSA` mide 404 octetos, lo que se le dice
                        let ok = unsafe { joyGetDevCapsA(n as usize, caps.as_mut_ptr(), 404) } == 0;
                        ok && caps[0] & 0xffff == SONY && sony(n).is_some()
                    })
                    .map(Device::Sony)
            })
        }

        pub(super) fn read(&mut self) -> Option<Raw> {
            match *self {
                Device::Xbox(n) => xinput(n),
                Device::Sony(n) => sony(n),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = vec2(1280.0, 720.0);
    fn with(b: &[usize]) -> Raw {
        Raw { buttons: b.iter().fold(0, |n, b| n | 1 << b), ..Default::default() }
    }

    #[test]
    fn un_boton_con_dos_usos() {
        let mut p = Pad::NEW;
        let run = |p: &mut Pad, frames: usize, b: &[usize]| {
            (0..frames).fold([0; 3], |mut n, _| {
                p.step(with(b), Place::Playing, 1.0 / 60.0, SCREEN);
                n[0] += p.action(Action::Reload).0 as i32;
                n[1] += p.action(Action::Use).0 as i32;
                n[2] += p.action(Action::Use).1 as i32;
                n
            })
        };
        // Un toque recarga, al soltar, y no coge nada
        assert_eq!(run(&mut p, 5, &[X]), [0, 0, 0]);
        assert_eq!(run(&mut p, 5, &[]), [1, 0, 0]);
        // Mantenido, usa y no recarga
        let n = run(&mut p, 60, &[X]);
        assert!(n[0] == 0 && n[1] == 1 && n[2] > 40, "{n:?}");
        assert_eq!(run(&mut p, 5, &[]), [0, 0, 0]);
    }

    #[test]
    fn lo_pulsado_en_un_menu_no_vale_en_la_partida() {
        let mut p = Pad::NEW;
        let menu = Place::Menu(KeyCode::Enter);
        for _ in 0..3 {
            p.step(with(&[B]), menu, 1.0 / 60.0, SCREEN);
        }
        assert!(p.active && !p.action(Action::Crouch).0);
        p.step(with(&[]), Place::Playing, 1.0 / 60.0, SCREEN);
        assert_eq!(p.action(Action::Crouch), (false, false));
        // Start abre la pausa jugando, y en un menú hace de Intro
        p.step(with(&[START]), Place::Playing, 1.0 / 60.0, SCREEN);
        assert!(p.key(KeyCode::Escape) && !p.key(KeyCode::Enter));
        p.step(with(&[]), menu, 1.0 / 60.0, SCREEN);
        p.step(with(&[START]), menu, 1.0 / 60.0, SCREEN);
        assert!(p.key(KeyCode::Enter) && !p.key(KeyCode::Escape));
    }

    #[test]
    fn correr_dura_hasta_que_se_para() {
        let mut p = Pad::NEW;
        let go = |b: &[usize], y: f32| Raw { left: [0.0, y], ..with(b) };
        p.step(go(&[L3], 1.0), Place::Playing, 0.016, SCREEN);
        for _ in 0..20 {
            p.step(go(&[], 1.0), Place::Playing, 0.016, SCREEN);
        }
        assert!(p.action(Action::Sprint).1);
        p.step(go(&[], 0.0), Place::Playing, 0.016, SCREEN);
        p.step(go(&[], 1.0), Place::Playing, 0.016, SCREEN);
        assert!(!p.action(Action::Sprint).1);
        // El temblor del centro no cuenta
        assert_eq!(stick([0.1, -0.1], 1.0), Vec2::ZERO);
        assert!((stick([0.0, 1.0], 1.9).y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn la_cruceta_salta_de_boton_en_boton() {
        let z = [Rect::new(100.0, 100.0, 300.0, 50.0), Rect::new(100.0, 170.0, 140.0, 50.0), Rect::new(260.0, 170.0, 140.0, 50.0), Rect::new(100.0, 240.0, 300.0, 50.0)];
        let go = |from: usize, d: Vec2| next_zone(&z, z[from].center(), d).map(|r| z.iter().position(|q| *q == r).unwrap());
        assert!(matches!(go(0, vec2(0.0, 1.0)), Some(1 | 2)));
        assert_eq!(go(1, vec2(1.0, 0.0)), Some(2));
        assert_eq!(go(2, vec2(-1.0, 0.0)), Some(1));
        assert_eq!(go(2, vec2(0.0, 1.0)), Some(3));
        assert_eq!(go(3, vec2(0.0, 1.0)), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn se_entiende_lo_que_manda_el_aparato() {
        use sys::*;
        let ev = |kind: u8, n: u8, v: i16| [0, 0, 0, 0, v.to_le_bytes()[0], v.to_le_bytes()[1], kind, n];
        let m = Map::new(&XPAD.0, &XPAD.1, true);
        let mut r = Raw::default();
        // Recién enchufado, los gatillos no disparan solos
        m.apply(&mut r, ev(0x82, 5, 0));
        assert_eq!(r, Raw::default());
        for e in [ev(1, 2, 1), ev(2, 1, -32767), ev(2, 5, 32767), ev(2, 7, 32767), ev(1, 99, 1), ev(2, 99, 1), ev(7, 0, 1)] {
            m.apply(&mut r, e);
        }
        assert_eq!(r.buttons, 1 << X | 1 << DOWN);
        assert!(r.left[1] > 0.99 && r.triggers[1] > 0.99 && r.triggers[0] == 0.0);
        // El de PlayStation va por sitio: a la izquierda, el cuadrado
        assert_eq!(Map::new(&[0x133, 0x134], &[], false).buttons, [Some(Y), Some(X)]);
        // El de Xbox por Bluetooth: palanca derecha en Z y Rz
        assert_eq!(Map::new(&[], &[2, 5, 10, 9], true).axes, [Axis::Stick(1, 0, 1.0), Axis::Stick(1, 1, -1.0), Axis::Trigger(0), Axis::Trigger(1)]);
    }
}
