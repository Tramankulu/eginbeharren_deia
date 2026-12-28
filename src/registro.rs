//! Registro para averiguar fallos: `registro.txt`, en la carpeta de ajustes.
//!
//! Los errores graves se apuntan siempre. Lo demás (rendimiento, conexión, qué
//! funciona y qué no) solo con «Llevar un registro» encendido en Ajustes; apagado,
//! cuesta una comparación por cuadro. Nunca lleva nombres, mensajes, direcciones
//! ni códigos: se puede mandar a otra persona tal cual.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
/// Al pasar de aquí se empieza otro y se guarda solo el anterior
const MAX: u64 = 1 << 20;
/// Cada cuánto se apunta el resumen, en segundos
const EVERY: f32 = 10.0;

fn write(text: &str) {
    eprintln!("{text}");
    let Some(d) = deia::config::config_dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let path = d.join("registro.txt");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = std::fs::rename(&path, d.join("registro_anterior.txt"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{t}] v{} {text}", env!("CARGO_PKG_VERSION"));
    }
}

/// Un error grave: siempre.
pub fn error(text: &str) {
    write(text);
}

/// Lo demás, si está encendido.
pub fn note(text: impl FnOnce() -> String) {
    if on() {
        write(&text());
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Lo enciende o lo apaga. Verdadero si se acaba de encender.
pub fn set(want: bool) -> bool {
    !ON.swap(want, Ordering::Relaxed) && want
}

/// Abre la carpeta donde está.
pub fn open_folder() {
    if let Some(d) = deia::config::config_dir() {
        let _ = std::process::Command::new(if cfg!(windows) { "explorer" } else { "xdg-open" }).arg(d).spawn();
    }
}

/// Junta los tiempos de los cuadros para apuntar un resumen de vez en cuando.
#[derive(Default)]
pub struct Meter {
    t: f32,
    frames: Vec<f32>,
}

impl Meter {
    /// Con el tiempo de cada cuadro; devuelve el resumen cuando toca.
    pub fn frame(&mut self, dt: f32) -> Option<String> {
        if !on() {
            return None;
        }
        self.frames.push(dt * 1000.0);
        self.t += dt;
        (self.t >= EVERY).then(|| {
            let mut f = std::mem::take(&mut self.frames);
            f.sort_by(f32::total_cmp);
            // El 1 % peor dice si va a tirones aunque la media sea buena
            let line = format!("{:.0} fps de media; 1 % peor {:.0} ms; el peor {:.0} ms", f.len() as f32 / self.t, f[f.len() * 99 / 100], f[f.len() - 1]);
            self.t = 0.0;
            line
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_resumen_cuenta_los_tirones() {
        let mut m = Meter::default();
        assert_eq!((m.frame(20.0), m.frames.len()), (None, 0), "apagado no guarda nada");
        assert!(set(true) && !set(true));
        // Diez segundos a 60, con un tirón
        let line = (0..800).find_map(|k| m.frame(if k == 300 { 0.25 } else { 1.0 / 60.0 })).unwrap();
        assert_eq!(line, "59 fps de media; 1 % peor 17 ms; el peor 250 ms");
        assert!(m.frames.is_empty());
        set(false);
    }
}
