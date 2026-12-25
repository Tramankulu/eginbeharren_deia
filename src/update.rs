//! Avisos de versión nueva y actualización desde el propio juego.
//!
//! Al arrancar se pregunta a GitHub cuál es la última versión publicada (con
//! `curl`, que traen Windows 10/11, macOS y Ubuntu, o `wget`). Si hay una más nueva:
//! - En Ubuntu, con el juego instalado desde el .deb, se descarga el paquete y
//!   se instala con `pkexec apt-get install`, que pide la contraseña en una
//!   ventana y sí sustituye la versión anterior. Después el juego se reinicia.
//! - En Windows, con el instalador, se descarga y se instala el nuevo, que al
//!   terminar vuelve a abrir el juego.
//! - En Mac se descarga el .dmg y se cambia la aplicación por la nueva.
//! - En los demás casos (zip portable, compilado a mano) se abre la página de
//!   descargas en el navegador.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub const REPO: &str = "Tramankulu/eginbeharren_deia";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Checking,
    UpToDate,
    /// Hay una versión nueva (sin la «v»)
    Available(String),
    Working,
    /// Instalada (y cuándo): el juego se reinicia
    Installed(std::time::Instant),
    /// Se ha abierto el instalador de Windows: el juego se cierra y él lo reabre
    Handed,
    Failed(String),
}

/// Compara versiones «1.2.3». Devuelve true si `new` es mayor que `cur`.
pub fn newer(new: &str, cur: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> { s.trim().trim_start_matches('v').split('.').map(|p| p.trim().parse().unwrap_or(0)).collect() };
    let (a, b) = (parse(new), parse(cur));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// Saca `"tag_name": "v0.8.1"` de la respuesta de la API de GitHub.
pub fn tag_from_json(json: &str) -> Option<String> {
    let i = json.find("\"tag_name\"")?;
    let rest = &json[i + 10..];
    let rest = &rest[rest.find(':')? + 1..];
    let start = rest.find('"')? + 1;
    let end = rest[start..].find('"')? + start;
    Some(rest[start..end].trim_start_matches('v').to_string())
}

fn command(prog: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c.stdin(Stdio::null());
    c
}

/// Descarga una URL a texto (o a un archivo, si se da `out`).
fn fetch(url: &str, out: Option<&PathBuf>) -> Result<String, String> {
    let ua = format!("eginbeharraren-deia/{VERSION}");
    let mut tries: Vec<Command> = Vec::new();
    let mut c = command("curl");
    c.args(["-fsSL", "--max-time", "300", "-A", &ua]);
    if let Some(o) = out {
        c.arg("-o").arg(o);
    }
    c.arg(url);
    tries.push(c);
    if !cfg!(windows) {
        let mut w = command("wget");
        w.args(["-q", "--timeout=60", "-U", &ua]);
        match out {
            Some(o) => w.arg("-O").arg(o),
            None => w.args(["-O", "-"]),
        };
        w.arg(url);
        tries.push(w);
    }
    let mut last = String::from("no hay curl ni wget");
    for mut c in tries {
        match c.output() {
            Ok(o) if o.status.success() => return Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
            Ok(o) => last = String::from_utf8_lossy(&o.stderr).trim().to_string(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

pub fn releases_page() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

fn open_in_browser(url: &str) -> bool {
    if cfg!(windows) {
        command("cmd").args(["/C", "start", "", url]).spawn().is_ok()
    } else {
        command(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(url).spawn().is_ok()
    }
}

/// Cómo está instalado este ejecutable.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Install {
    Deb,
    WindowsSetup,
    MacApp,
    Other,
}

fn install_kind() -> Install {
    let exe = std::env::current_exe().ok();
    if cfg!(target_os = "linux") {
        let deb = exe.as_ref().map(|p| p.starts_with("/usr/bin")).unwrap_or(false)
            && std::path::Path::new("/var/lib/dpkg/info/eginbeharraren-deia.list").exists();
        return if deb { Install::Deb } else { Install::Other };
    }
    if cfg!(windows) {
        // El instalador deja su desinstalador junto al ejecutable
        let setup = exe.as_ref().and_then(|p| p.parent().map(|d| d.join("unins000.exe").exists())).unwrap_or(false);
        return if setup { Install::WindowsSetup } else { Install::Other };
    }
    if mac_app().is_some() {
        return Install::MacApp;
    }
    Install::Other
}

/// En Mac, la aplicación (`….app`) desde la que se ha abierto el juego.
fn mac_app() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok().filter(|_| cfg!(target_os = "macos"))?;
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// Cambia la aplicación `app` por la que trae `dmg`. La vieja no se borra hasta que la nueva está en su sitio.
fn replace_app(dmg: &Path, app: &Path) -> bool {
    let script = r#"set -e
m=$(mktemp -d)
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$m" "$1"
trap 'hdiutil detach -quiet -force "$m"' EXIT
rm -rf "$2.nueva" "$2.vieja"
ditto "$m/Eginbeharraren deia.app" "$2.nueva"
mv "$2" "$2.vieja"
mv "$2.nueva" "$2" || { mv "$2.vieja" "$2"; exit 1; }
rm -rf "$2.vieja""#;
    command("sh").args(["-c", script, "sh"]).arg(dmg).arg(app).status().is_ok_and(|s| s.success())
}

/// Abre la versión recién instalada del .deb o del .dmg. Espera un poco a que este
/// proceso termine, porque el juego no deja abrir dos a la vez.
pub fn reopen() {
    if let Some(app) = mac_app() {
        let _ = command("sh").args(["-c", "sleep 1; exec open \"$1\"", "sh"]).arg(app).spawn();
        return;
    }
    let _ = command("sh").args(["-c", "sleep 1; exec /usr/bin/eginbeharraren-deia"]).spawn();
}

pub struct Updater {
    pub state: Arc<Mutex<State>>,
}

impl Updater {
    /// Empieza a comprobar en segundo plano (no bloquea el arranque).
    pub fn start() -> Updater {
        // Para ver el aviso sin esperar a una versión de verdad
        if let Ok(v) = std::env::var("DEIA_NUEVA") {
            return Updater { state: Arc::new(Mutex::new(State::Available(v))) };
        }
        let state = Arc::new(Mutex::new(State::Checking));
        let s = state.clone();
        let _ = std::thread::Builder::new().name("actualizaciones".into()).spawn(move || {
            let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
            let next = match fetch(&url, None).ok().and_then(|j| tag_from_json(&j)) {
                Some(tag) if newer(&tag, VERSION) => State::Available(tag),
                Some(_) => State::UpToDate,
                // Sin conexión: no se molesta al jugador
                None => State::UpToDate,
            };
            *s.lock().unwrap() = next;
        });
        Updater { state }
    }

    pub fn get(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Descarga e instala la versión `ver` en segundo plano.
    pub fn install(&self, ver: String) {
        let s = self.state.clone();
        *s.lock().unwrap() = State::Working;
        let _ = std::thread::Builder::new().name("actualizar".into()).spawn(move || {
            let result = do_install(&ver);
            *s.lock().unwrap() = result;
        });
    }
}

fn do_install(ver: &str) -> State {
    let base = format!("https://github.com/{REPO}/releases/download/v{ver}");
    match install_kind() {
        Install::Deb => {
            let file = std::env::temp_dir().join(format!("eginbeharraren-deia_{ver}_amd64.deb"));
            if let Err(e) = fetch(&format!("{base}/eginbeharraren-deia_{ver}_amd64.deb"), Some(&file)) {
                return State::Failed(format!("No se pudo descargar: {e}"));
            }
            // pkexec pide la contraseña en una ventana; apt-get sí reemplaza la versión instalada
            let ok = command("pkexec")
                .args(["apt-get", "install", "-y", "--allow-downgrades"])
                .arg(&file)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            let _ = std::fs::remove_file(&file);
            if ok {
                State::Installed(std::time::Instant::now())
            } else {
                State::Failed(format!("sudo apt install ./eginbeharraren-deia_{ver}_amd64.deb"))
            }
        }
        Install::WindowsSetup => {
            let file = std::env::temp_dir().join(format!("EginbeharrarenDeia-{ver}-Windows-Instalador.exe"));
            if let Err(e) = fetch(&format!("{base}/EginbeharrarenDeia-{ver}-Windows-Instalador.exe"), Some(&file)) {
                return State::Failed(format!("No se pudo descargar: {e}"));
            }
            // Con «start» Windows pide permiso de administrador; si se niega, el juego sigue
            // abierto. En modo silencioso el instalador no pregunta nada y al acabar abre el juego
            match command("cmd").args(["/C", "start", ""]).arg(&file).args(["/SILENT", "/CLOSEAPPLICATIONS", "/NORESTART"]).status() {
                Ok(s) if s.success() => State::Handed,
                Ok(_) => State::Failed(releases_page()),
                Err(e) => State::Failed(e.to_string()),
            }
        }
        Install::MacApp => {
            let name = format!("EginbeharrarenDeia-{ver}-Mac.dmg");
            let file = std::env::temp_dir().join(&name);
            if let Err(e) = fetch(&format!("{base}/{name}"), Some(&file)) {
                return State::Failed(format!("No se pudo descargar: {e}"));
            }
            let ok = mac_app().is_some_and(|app| replace_app(&file, &app));
            let _ = std::fs::remove_file(&file);
            if ok {
                State::Installed(std::time::Instant::now())
            } else {
                // Sin permiso, o abierto desde el .dmg sin copiarlo a Aplicaciones
                let _ = open_in_browser(&releases_page());
                State::Failed(releases_page())
            }
        }
        Install::Other => {
            // Versión portable o compilada a mano: se abre la página de descargas
            let _ = open_in_browser(&releases_page());
            State::Failed(releases_page())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn la_aplicacion_de_mac_se_cambia_por_la_nueva() {
        let dir = std::env::temp_dir().join(format!("deia-{}", std::process::id()));
        let (new, app, dmg) = (dir.join("d/Eginbeharraren deia.app"), dir.join("Mi juego.app"), dir.join("n.dmg"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(new.join("v"), "nueva").unwrap();
        std::fs::write(app.join("v"), "vieja").unwrap();
        // Un .dmg que no llega entero deja la que había
        std::fs::write(&dmg, "roto").unwrap();
        assert!(!replace_app(&dmg, &app));
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "vieja");
        let made = command("hdiutil").args(["create", "-quiet", "-ov", "-srcfolder"]).arg(dir.join("d")).arg(&dmg).status().unwrap();
        assert!(made.success() && replace_app(&dmg, &app));
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "nueva");
        assert!(!dir.join("Mi juego.app.vieja").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn versiones() {
        assert!(newer("0.8.1", "0.8.0"));
        assert!(newer("v0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.99.99"));
        assert!(!newer("0.8.0", "0.8.0"));
        assert!(!newer("0.7.9", "0.8.0"));
        let j = r#"{"url":"x","tag_name": "v0.8.1","name":"y"}"#;
        assert_eq!(tag_from_json(j).as_deref(), Some("0.8.1"));
    }
}
