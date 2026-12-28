//! Pantalla de ajustes, con pestañas. Es la misma en el menú y en plena partida.

use super::*;
use std::cell::Cell;
use std::sync::atomic::AtomicU32;

/// Colores de equipo que distingue quien no diferencia el rojo del verde
static SAFE_COLORS: AtomicBool = AtomicBool::new(false);
/// Tamaño de la letra corriente, en tanto por ciento
static LETTER: AtomicU32 = AtomicU32::new(100);

pub fn team_colors() -> [Color; 2] {
    if SAFE_COLORS.load(Ordering::Relaxed) {
        [Color::new(0.42, 0.72, 1.0, 1.0), Color::new(1.0, 0.62, 0.12, 1.0)]
    } else {
        [Color::new(0.55, 0.78, 0.45, 1.0), Color::new(0.95, 0.45, 0.4, 1.0)]
    }
}

pub fn letter() -> f32 {
    LETTER.load(Ordering::Relaxed) as f32 / 100.0
}

const TABS: [&str; 6] = ["Juego", "Imagen", "Sonido", "Teclas", "Mando", "Registro"];
/// Color de la mira: el último no la dibuja
pub const SIGHTS: [(&str, [f32; 3]); 5] =
    [("Blanca", [1.0, 1.0, 1.0]), ("Verde", [0.35, 1.0, 0.35]), ("Amarilla", [1.0, 0.92, 0.2]), ("Azul claro", [0.3, 0.95, 1.0]), ("Sin mira", [0.0; 3])];
/// Cómo se habla (ver `Settings::voice`)
const VOICE: [&str; 3] = ["Desactivado", "Pulsando la tecla", "Micrófono abierto"];
const QUALITY: [&str; 4] = ["Automática", "Alta", "Media", "Baja"];

thread_local! {
    /// Barra que se está arrastrando
    static DRAG: Cell<&'static str> = const { Cell::new("") };
}

/// Valor de una barra de `lo` a `hi` cuando se pulsa en `k` (0 a 1), en pasos de `step`.
fn slide(k: f32, lo: f32, hi: f32, step: f32) -> f32 {
    (lo + (((hi - lo) * k.clamp(0.0, 1.0)) / step).round() * step).clamp(lo, hi)
}

/// Barra que se arrastra. Cambia `v` y devuelve `true` al soltarla.
fn slider(p: Vec2, w: f32, label: &'static str, shown: &str, v: &mut f32, (lo, hi, step): (f32, f32, f32)) -> bool {
    txt(label, p.x, p.y + 24.0, fit(FontKind::Ui, label, 22.0, w - 350.0), DIM);
    let bar = Rect::new(p.x + w - 330.0, p.y + 13.0, 250.0, 8.0);
    let mouse: Vec2 = mouse_position().into();
    let hover = mando::hover(Rect::new(bar.x - 12.0, p.y, bar.w + 24.0, 34.0));
    if hover && is_mouse_button_pressed(MouseButton::Left) {
        DRAG.set(label);
    }
    let dragging = DRAG.get() == label;
    if dragging {
        *v = slide((mouse.x - bar.x) / bar.w, lo, hi, step);
    }
    let k = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    round_rect(bar, 4.0, Color::new(0.0, 0.0, 0.0, 0.55));
    round_rect(Rect::new(bar.x, bar.y, (bar.w * k).max(8.0), bar.h), 4.0, GOLD);
    draw_circle(bar.x + bar.w * k, bar.y + 4.0, if hover || dragging { 12.0 } else { 10.0 }, CREAM);
    txt_r(shown, p.x + w, p.y + 25.0, 22.0, CREAM);
    let done = dragging && !is_mouse_button_down(MouseButton::Left);
    if done {
        DRAG.set("");
    }
    done
}

/// Casilla con su marca. Devuelve `true` al pulsarla.
pub fn tick(r: Rect, on: bool) -> bool {
    let hover = mando::hover(r);
    round_rect(r, 6.0, if hover { GOLD } else { CREAM });
    round_rect(Rect::new(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0), 4.0, if on { Color::new(0.24, 0.42, 0.24, 1.0) } else { Color::new(0.10, 0.15, 0.14, 1.0) });
    if on {
        let at = |x: f32, y: f32| (r.x + r.w * x, r.y + r.h * y);
        for (a, b) in [(at(0.24, 0.52), at(0.43, 0.72)), (at(0.43, 0.72), at(0.78, 0.28))] {
            draw_line(a.0, a.1, b.0, b.1, 4.0, CREAM);
        }
    }
    hover && is_mouse_button_pressed(MouseButton::Left)
}

fn tick_row(p: Vec2, w: f32, label: &str, on: &mut bool) -> bool {
    txt(label, p.x, p.y + 24.0, fit(FontKind::Ui, label, 22.0, w - 60.0), DIM);
    let hit = tick(Rect::new(p.x + w - 34.0, p.y, 34.0, 34.0), *on);
    *on ^= hit;
    hit
}

/// Elegir entre mantener la tecla o pulsarla una vez.
fn hold_row(p: Vec2, w: f32, label: &str, press: &mut bool) {
    *press ^= stepper(p.x, p.y, w, label, if *press { "Pulsar" } else { "Mantener" }) != 0;
}

impl App {
    /// Pone en marcha lo que dicen los ajustes.
    pub fn apply_settings(&mut self) {
        let s = &self.settings;
        self.r.ink_on = s.paint;
        self.r.fixed = [None, Some(0), Some(2), Some(4)][s.quality.min(3) as usize];
        self.sounds.volume = s.volume;
        SAFE_COLORS.store(s.safe_colors, Ordering::Relaxed);
        LETTER.store(if s.big_letters { 120 } else { 100 }, Ordering::Relaxed);
    }

    /// Dibuja los ajustes; `true` al cerrarlos.
    pub fn options_panel(&mut self) -> bool {
        let playing = self.screen == Screen::Game;
        let cx = screen_width() / 2.0;
        let x = cx - 470.0;
        panel(Rect::new(x - 20.0, 130.0, 980.0, 570.0), if playing { 1.0 } else { 0.85 });
        let waiting = self.binding;
        let click = is_mouse_button_pressed(MouseButton::Left) && waiting.is_none();
        for (k, name) in TABS.iter().enumerate() {
            let r = Rect::new(x + k as f32 * 158.0, 146.0, 150.0, 40.0);
            let on = self.options_tab == k as u8;
            let hover = mando::hover(r);
            round_rect(r, 8.0, if on { Color::new(0.62, 0.5, 0.28, 0.95) } else { Color::new(0.06, 0.10, 0.10, if hover { 1.0 } else { 0.75 }) });
            txt_c(name, r.x + r.w / 2.0, r.y + 27.0, 21.0, CREAM);
            if hover && click {
                self.options_tab = k as u8;
                self.key_note.clear();
            }
        }
        let w = 660.0;
        let row = |k: usize| vec2(cx - w / 2.0, 212.0 + k as f32 * 50.0);
        match self.options_tab {
            0 => {
                let label = if lang::current() == "en" { lang::tr("Idioma") } else { format!("{} · Language", lang::tr("Idioma")) };
                let d = stepper(row(0).x, row(0).y, w, &label, lang::display_name(&self.settings.lang));
                if d != 0 {
                    self.settings.lang = lang::cycle(&self.settings.lang, d).to_string();
                    lang::set(&self.settings.lang);
                }
                let s = &mut self.settings;
                let shown = format!("{:.1}", s.sensitivity);
                slider(row(1), w, "Sensibilidad del ratón", &shown, &mut s.sensitivity, (0.2, 10.0, 0.1));
                let shown = format!("{:.0} %", s.aim_sensitivity * 100.0);
                slider(row(2), w, "Sensibilidad al apuntar", &shown, &mut s.aim_sensitivity, (0.2, 2.0, 0.05));
                tick_row(row(3), w, "Invertir eje vertical", &mut s.invert);
                hold_row(row(4), w, "Tecla de apuntar", &mut s.aim_press);
                hold_row(row(5), w, "Tecla de agacharse", &mut s.crouch_press);
                hold_row(row(6), w, "Tecla de correr", &mut s.sprint_press);
                // En partida ya no se puede cambiar de nombre
                if !playing {
                    let p = row(7);
                    txt("Tu nombre", p.x, p.y + 26.0, 22.0, DIM);
                    text_field(Rect::new(p.x + w - 330.0, p.y, 330.0, 38.0), "", &mut s.name, 5, &mut self.focus, 20, any_char);
                }
            }
            1 => {
                let s = &mut self.settings;
                if tick_row(row(0), w, "Pantalla completa (F11)", &mut s.fullscreen) {
                    set_fullscreen(s.fullscreen);
                }
                let d = stepper(row(1).x, row(1).y, w, "Calidad de imagen", QUALITY[s.quality.min(3) as usize]);
                s.quality = (s.quality as i32 + d).rem_euclid(4) as u8;
                let shown = format!("{:.0}°", s.fov);
                slider(row(2), w, "Campo de visión", &shown, &mut s.fov, (60.0, 90.0, 1.0));
                tick_row(row(3), w, "Contorno de tinta", &mut s.paint);
                tick_row(row(4), w, "Colores para daltónicos", &mut s.safe_colors);
                tick_row(row(5), w, "Letra grande", &mut s.big_letters);
                let d = stepper(row(6).x, row(6).y, w, "Color de la mira", SIGHTS[s.sight.min(4) as usize].0);
                s.sight = (s.sight as i32 + d).rem_euclid(SIGHTS.len() as i32) as u8;
                let shown = format!("{:.0} %", s.sight_size * 100.0);
                slider(row(7), w, "Tamaño de la mira", &shown, &mut s.sight_size, (0.5, 2.0, 0.1));
                // Muestra de cómo queda
                let at = vec2(cx + w / 2.0 + 75.0, row(6).y + 42.0);
                round_rect(Rect::new(at.x - 46.0, at.y - 46.0, 92.0, 92.0), 10.0, Color::new(0.45, 0.50, 0.42, 1.0));
                draw_sight(at, 7.0, s, 1.0);
            }
            2 => {
                let s = &mut self.settings;
                let shown = format!("{:.0} %", s.volume * 100.0);
                let done = slider(row(0), w, "Volumen de efectos", &shown, &mut s.volume, (0.0, 1.0, 0.05));
                let shown = format!("{:.0} %", s.music * 100.0);
                slider(row(1), w, "Música y ambiente", &shown, &mut s.music, (0.0, 1.0, 0.05));
                self.sounds.volume = self.settings.volume;
                if done || small_button(Rect::new(row(2).x + w - 226.0, row(2).y, 226.0, 36.0), "Probar") {
                    self.sounds.test();
                }
                let s = &mut self.settings;
                let d = stepper(row(4).x, row(4).y, w, "Hablar con los demás", VOICE[s.voice.min(2) as usize]);
                s.voice = (s.voice as i32 + d).rem_euclid(3) as u8;
                let shown = format!("{:.0} %", s.voice_volume * 100.0);
                slider(row(5), w, "Volumen de las voces", &shown, &mut s.voice_volume, (0.0, 2.0, 0.05));
                for (k, line) in ["La voz va cifrada. En las partidas por equipos, mientras se juega, solo te oye tu equipo.", "Con el micrófono abierto, mejor con auriculares: si no, los demás se oirán a sí mismos."].iter().enumerate() {
                    txt(line, row(6).x, row(6).y + 18.0 + k as f32 * 24.0, fit(FontKind::Ui, line, 17.0, w), DIM);
                }
            }
            3 => self.key_rows(x),
            4 => {
                let s = &mut self.settings;
                tick_row(row(0), w, "Usar el mando si hay uno enchufado", &mut s.pad);
                let there = if !s.pad { "" } else if mando::connected() { "Mando conectado" } else { "No se ve ningún mando. El teclado y el ratón valen siempre." };
                txt(there, row(1).x, row(1).y + 16.0, fit(FontKind::Ui, there, 18.0, w), if mando::connected() { GOLD } else { DIM });
                let shown = format!("{:.0} %", s.pad_sensitivity * 100.0);
                slider(row(2), w, "Sensibilidad del mando", &shown, &mut s.pad_sensitivity, (0.3, 2.5, 0.05));
                // Para qué sirve cada botón, en dos columnas
                let mut rows = vec![(lang::tr("Andar"), lang::tr("Palanca izquierda")), (lang::tr("Mirar"), lang::tr("Palanca derecha")), (lang::tr("Pausa"), mando::name(mando::START).to_string())];
                rows.extend(mando::LAYOUT.iter().map(|&(a, b, long)| {
                    let b = mando::name(b);
                    (lang::tr(ACTIONS[a as usize].2), if long { format!("{b} ({})", lang::tr("mantener")) } else { b.to_string() })
                }));
                let col = rows.len().div_ceil(2);
                for (k, (what, which)) in rows.iter().enumerate() {
                    let p = vec2(x + (k / col) as f32 * 490.0, 370.0 + (k % col) as f32 * 22.5);
                    txt(what, p.x, p.y, fit(FontKind::Ui, what, 18.0, 290.0), DIM);
                    txt_r(which, p.x + 450.0, p.y, fit(FontKind::Ui, which, 18.0, 150.0), CREAM);
                }
            }
            _ => {
                tick_row(row(0), w, "Llevar un registro", &mut self.settings.log);
                let help = [
                    "Apunta en un archivo cómo va el juego: fluidez, conexión, voz, mando y errores.",
                    "Sirve para averiguar un fallo. Enciéndelo, juega un rato y manda el archivo registro.txt.",
                    "No lleva nombres, mensajes, direcciones ni códigos. Apagado, no gasta nada.",
                ];
                for (k, l) in help.iter().enumerate() {
                    txt(l, row(1).x, row(1).y + 24.0 + k as f32 * 28.0, fit(FontKind::Ui, l, 18.0, w), DIM);
                }
                if button(Rect::new(cx - 160.0, row(4).y, 320.0, 48.0), "Abrir la carpeta") {
                    registro::open_folder();
                }
            }
        }
        self.apply_settings();
        // La pulsación que asigna una tecla no cuenta además para cerrar
        let close = button(Rect::new(x, 646.0, 260.0, 42.0), "Guardar y volver") || is_key_pressed(KeyCode::Escape);
        if close && waiting.is_none() {
            self.settings.name = clean_name(&self.settings.name, 20);
            self.settings.keys = self.keys.save();
            self.settings.save();
            self.key_note.clear();
        }
        close && waiting.is_none()
    }

    fn key_rows(&mut self, x: f32) {
        let help = "Pulsa una acción y después la tecla o el botón del ratón que quieras. Esc: cancelar";
        let line = if self.key_note.is_empty() { help } else { &self.key_note };
        txt_c(line, x + 470.0, 208.0, fit(FontKind::Ui, line, 18.0, 930.0), if self.key_note.is_empty() { CREAM } else { GOLD });
        let waiting = self.binding;
        if let Some(a) = waiting {
            if is_key_pressed(KeyCode::Escape) {
                self.binding = None;
            } else if let Some(i) = teclas::just_pressed() {
                self.key_note = match self.keys.set(a, i) {
                    Some(b) => format!("Esa tecla ya se usaba. {} pasa a {}", lang::tr(ACTIONS[b as usize].2), lang::tr(teclas::name(self.keys.get(b)))),
                    None => String::new(),
                };
                self.binding = None;
            }
        }
        for (k, a) in ACTIONS.iter().enumerate() {
            // Dos columnas, quepan las que quepan
            let col = ACTIONS.len().div_ceil(2);
            let (px, py) = (x + (k / col) as f32 * 490.0, 218.0 + (k % col) as f32 * (424.0 / col as f32));
            txt(a.2, px, py + 22.0, fit(FontKind::Ui, a.2, 20.0, 260.0), DIM);
            let label = if self.binding == Some(a.0) { "Pulsa una tecla…" } else { teclas::name(self.keys.get(a.0)) };
            if small_button(Rect::new(px + 270.0, py, 180.0, (424.0 / col as f32 - 2.0).min(29.0)), label) && waiting.is_none() {
                self.binding = Some(a.0);
            }
        }
        if small_button(Rect::new(x + 290.0, 646.0, 260.0, 42.0), "Teclas de serie") && waiting.is_none() {
            self.keys = Keys::new(&[]);
            self.key_note.clear();
        }
    }
}

/// Mira en cruz, con el color y el tamaño elegidos.
pub fn draw_sight(c: Vec2, gap: f32, s: &Settings, alpha: f32) {
    let i = s.sight.min(4) as usize;
    if i == 4 {
        return;
    }
    let [r, g, b] = SIGHTS[i].1;
    let (len, thick) = (9.0 * s.sight_size, 2.0 * s.sight_size.max(1.0));
    for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
        let (from, to) = (c + d * gap, c + d * (gap + len));
        draw_line(from.x, from.y, to.x, to.y, thick, Color::new(r, g, b, 0.85 * alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_barra_no_se_sale_y_va_a_pasos() {
        assert_eq!([-3.0, 0.0, 0.5, 1.0, 7.0].map(|k| slide(k, 60.0, 90.0, 1.0)), [60.0, 60.0, 75.0, 90.0, 90.0]);
        assert!((slide(0.33, 0.0, 1.0, 0.05) - 0.35).abs() < 1e-5);
        // Los escalones de calidad que se eligen existen
        assert!(render::QUALITY.len() > 4);
    }
}
