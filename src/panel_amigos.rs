//! Pantalla de amigos, la misma en el menú y en la pausa, y los avisos de lo que hacen.

use super::*;
use deia::amigos::{Doing, Id, News, MAX_TEXT};

/// Lo que la pantalla recuerda
#[derive(Default)]
pub struct FriendsUi {
    pub open: bool,
    /// Mi nombre, sin lo que se esté tecleando
    me: String,
    /// Con quién se habla
    with: Option<Id>,
    /// Lo que se han dicho, mientras el juego esté abierto: (mío, texto)
    talks: HashMap<Id, Vec<(bool, String)>>,
    /// Quién ha escrito y aún no se ha leído
    unread: Vec<Id>,
    draft: String,
    code: String,
    note: String,
    /// Quitar a un amigo pide confirmación
    sure: Option<Id>,
    /// Avisos: (quién, qué, invitación, segundos que le quedan)
    toasts: Vec<(String, String, Option<String>, f32)>,
}

/// Mensajes hechos, para un clic. A quien los recibe le salen en su idioma.
const QUICK: [&str; 3] = ["¿Jugamos?", "¿Me invitas?", "Ahora no puedo"];

/// «Zombis · Casco viejo de Pamplona»
fn what(d: Doing) -> String {
    let map = deia::world::MAPS.get(d.map as usize).map_or(lang::tr("un mapa propio"), |m| lang::tr(m));
    format!("{} · {map}", lang::tr(Mode::from_id(d.mode).name()))
}

impl App {
    /// Qué ven los amigos: solo si se juega, y a qué.
    fn doing(&self) -> Doing {
        let snap = self.client.as_ref().filter(|_| self.screen == Screen::Game && !self.training()).and_then(|c| c.snap.as_ref());
        snap.map_or(Doing::default(), |s| Doing { playing: true, mode: s.mode.id(), map: if deia::world::builtin(s.map as u32) { s.map as u8 } else { 255 } })
    }

    /// Por dónde se entra en la partida que se está jugando, si se puede invitar.
    fn my_place(&self) -> Option<String> {
        if self.screen != Screen::Game || self.training() {
            return None;
        }
        match &self.tunnel {
            Some(t) => matches!(t.state(), TunnelState::Ready(_)).then(|| t.code.clone()),
            // En un servidor por su dirección
            None => {
                let at = &self.settings.last_address;
                let c = self.client.as_ref().filter(|_| self.host.is_none())?;
                (self.settings.last_play == format!("unir:{at}") && resolve(at) == Some(c.server)).then(|| at.clone())
            }
        }
    }

    /// Una vez por cuadro: decir qué hago y atender lo que llegue.
    pub fn friends_step(&mut self, dt: f32) {
        let doing = self.doing();
        if self.focus == 0 {
            self.friends_ui.me = clean_name(&self.settings.name, 20);
        }
        self.friends.tick(self.settings.friends, &self.friends_ui.me, doing);
        self.friends_ui.toasts.retain_mut(|t| {
            t.3 -= dt;
            t.3 > 0.0
        });
        while let Some(n) = self.friends.next_news() {
            let ui = &mut self.friends_ui;
            let (who, text, place) = match n {
                News::Playing(f, d) => (f.name, format!("{}: {}", lang::tr("Está jugando"), what(d)), None),
                News::Invite(f, place) => (f.name, lang::tr("Te invita a su partida"), Some(place)),
                News::Added(f) => {
                    ui.with = Some(f.id);
                    ui.note.clear();
                    (f.name, lang::tr("Ya sois amigos"), None)
                }
                News::NotFound => {
                    ui.note = "No se ha podido. Comprueba el código, y que la otra persona siga con el juego abierto.".into();
                    continue;
                }
                News::Text(f, t) => {
                    let talk = ui.talks.entry(f.id).or_default();
                    talk.push((false, t.clone()));
                    if talk.len() > 50 {
                        talk.remove(0);
                    }
                    if ui.open && ui.with == Some(f.id) {
                        continue;
                    }
                    if !ui.unread.contains(&f.id) {
                        ui.unread.push(f.id);
                    }
                    (f.name, lang::tr(&t), None)
                }
            };
            // Una invitación nueva del mismo amigo sustituye a la de antes
            ui.toasts.retain(|t| t.0 != who || t.2.is_some() != place.is_some());
            let last = if place.is_some() { 30.0 } else { 7.0 };
            ui.toasts.push((who, text, place, last));
            if ui.toasts.len() > 3 {
                ui.toasts.remove(0);
            }
            self.sounds.play(&self.sounds.whistle, 0.2);
        }
    }

    /// Lo que se añade al botón «Amigos»: cuántos están jugando, o que hay mensajes.
    pub fn friends_label(&self) -> String {
        let playing = self.friends.list().iter().filter(|(_, d)| d.is_some_and(|d| d.playing)).count();
        let new = if self.friends_ui.unread.is_empty() { "" } else { " •" };
        if playing > 0 { format!("{} ({playing}){new}", lang::tr("Amigos")) } else { format!("{}{new}", lang::tr("Amigos")) }
    }

    /// Avisos, en cualquier pantalla: arriba a la derecha y, en la partida, a la izquierda, que a la derecha salen las bajas.
    pub fn draw_toasts(&mut self) {
        let playing = self.screen == Screen::Game && !(self.pause || self.team_menu || self.loadout_menu);
        let mut go = None;
        let in_game = self.screen == Screen::Game;
        let mut y = if in_game { 84.0 } else { 16.0 };
        for (k, (who, text, place, left)) in self.friends_ui.toasts.iter().enumerate() {
            let (w, h) = (330.0, if place.is_some() { 104.0 } else { 62.0 });
            // Sale deslizándose
            let shown = (w + 14.0) * (left * 4.0).min(1.0);
            let x = if in_game { shown - w } else { screen_width() - shown };
            panel(Rect::new(x, y, w, h), 1.0);
            txt(who, x + 14.0, y + 25.0, fit(FontKind::Ui, who, 20.0, w - 28.0), GOLD);
            txt(text, x + 14.0, y + 49.0, fit(FontKind::Ui, text, 18.0, w - 28.0), CREAM);
            if let Some(p) = place {
                if playing {
                    let how = "En el menú de pausa puedes entrar";
                    txt(how, x + 14.0, y + 84.0, fit(FontKind::Ui, how, 16.0, w - 28.0), DIM);
                } else {
                    if small_button(Rect::new(x + 14.0, y + 60.0, 145.0, 34.0), "Entrar") {
                        go = Some((k, Some(p.clone())));
                    }
                    if small_button(Rect::new(x + 171.0, y + 60.0, 145.0, 34.0), "Ahora no") {
                        go = Some((k, None));
                    }
                }
            }
            y += h + 10.0;
        }
        if let Some((k, place)) = go {
            self.friends_ui.toasts.remove(k);
            if let Some(p) = place {
                self.friends_ui.open = false;
                if self.client.is_some() {
                    self.leave(None);
                }
                self.join(&p);
            }
        }
    }

    /// Dibuja la pantalla; `true` al cerrarla.
    pub fn friends_panel(&mut self) -> bool {
        let cx = screen_width() / 2.0;
        let x = cx - 470.0;
        let playing = self.screen == Screen::Game;
        panel(Rect::new(x - 20.0, 130.0, 980.0, 570.0), if playing { 1.0 } else { 0.85 });
        self.friends_ui.open = true;
        let list = self.friends.list();
        let place = self.my_place();

        // ---- La lista ----
        txt("Amigos", x, 168.0, 26.0, GOLD);
        const ROWS: usize = 9;
        if list.is_empty() {
            for (k, l) in ["Aquí verás a tus amigos y si están jugando.", "Añade al primero con un código, a la derecha."].iter().enumerate() {
                txt(l, x, 210.0 + k as f32 * 26.0, fit(FontKind::Ui, l, 18.0, 440.0), DIM);
            }
        }
        let first = self.friends_ui.with.and_then(|w| list.iter().position(|f| f.0.id == w)).map_or(0, |k| k / ROWS * ROWS);
        for (k, (f, d)) in list.iter().skip(first).take(ROWS).enumerate() {
            let r = Rect::new(x, 184.0 + k as f32 * 46.0, 440.0, 42.0);
            let on = self.friends_ui.with == Some(f.id);
            let hover = mando::hover(r);
            round_rect(r, 8.0, if on { Color::new(0.42, 0.35, 0.22, 0.95) } else { Color::new(0.06, 0.10, 0.10, if hover { 1.0 } else { 0.7 }) });
            let dot = match d {
                Some(d) if d.playing => Color::new(0.45, 0.85, 0.40, 1.0),
                Some(_) => GOLD,
                None => with_alpha(DIM, 0.35),
            };
            draw_circle(r.x + 18.0, r.y + 21.0, 7.0, dot);
            txt(&f.name, r.x + 36.0, r.y + 28.0, fit(FontKind::Ui, &f.name, 20.0, 170.0), if d.is_some() { CREAM } else { DIM });
            let does = match d {
                Some(d) if d.playing => what(*d),
                Some(_) => lang::tr("En el menú"),
                None => lang::tr("No está"),
            };
            let new = self.friends_ui.unread.contains(&f.id);
            txt_r(&does, r.x + r.w - if new { 34.0 } else { 12.0 }, r.y + 27.0, fit(FontKind::Ui, &does, 16.0, 196.0), DIM);
            if new {
                draw_circle(r.x + r.w - 17.0, r.y + 21.0, 6.0, Color::new(0.95, 0.45, 0.35, 1.0));
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                (self.friends_ui.with, self.friends_ui.sure) = (Some(f.id), None);
                self.friends_ui.draft.clear();
                self.focus = 0;
            }
        }
        if list.len() > ROWS {
            let page = first / ROWS;
            let pages = list.len().div_ceil(ROWS);
            let d = stepper(x, 602.0, 440.0, "Página", &format!("{} / {pages}", page + 1));
            if d != 0 {
                self.friends_ui.with = list.get((page as i32 + d).rem_euclid(pages as i32) as usize * ROWS).map(|f| f.0.id);
            }
        }

        // ---- A la derecha: hablar con uno, o añadir ----
        let rx = x + 470.0;
        let chosen = self.friends_ui.with.and_then(|w| list.iter().find(|f| f.0.id == w));
        if let Some((f, d)) = chosen {
            self.friends_ui.unread.retain(|u| *u != f.id);
            let here = d.is_some();
            txt(&f.name, rx, 168.0, fit(FontKind::Ui, &f.name, 26.0, 250.0), GOLD);
            if small_button(Rect::new(rx + 270.0, 146.0, 200.0, 32.0), "Añadir a alguien") {
                self.friends_ui.with = None;
            }
            round_rect(Rect::new(rx, 190.0, 470.0, 236.0), 8.0, Color::new(0.03, 0.07, 0.07, 0.7));
            let talk = self.friends_ui.talks.get(&f.id).map_or(&[][..], |t| &t[..]);
            if talk.is_empty() {
                let l = if here { "Todavía no os habéis escrito." } else { "Solo se le puede escribir cuando tiene el juego abierto." };
                txt(l, rx + 14.0, 218.0, fit(FontKind::Ui, l, 17.0, 440.0), DIM);
            }
            for (k, (mine, t)) in talk.iter().rev().take(8).enumerate() {
                let y = 412.0 - k as f32 * 28.0;
                let size = fit(FontKind::Ui, t, 18.0, 440.0);
                if *mine { txt_r(t, rx + 456.0, y, size, DIM) } else { txt(t, rx + 14.0, y, size, CREAM) }
            }
            let mut say: Option<String> = None;
            for (k, q) in QUICK.iter().enumerate() {
                if small_button(Rect::new(rx + k as f32 * 159.0, 436.0, 152.0, 34.0), q) {
                    say = Some(q.to_string());
                }
            }
            text_field(Rect::new(rx, 482.0, 350.0, 38.0), "", &mut self.friends_ui.draft, 21, &mut self.focus, MAX_TEXT, any_char);
            let enter = self.focus == 21 && is_key_pressed(KeyCode::Enter);
            if small_button(Rect::new(rx + 360.0, 482.0, 110.0, 38.0), "Enviar") || enter {
                say = Some(std::mem::take(&mut self.friends_ui.draft));
            }
            if let Some(t) = say.filter(|t| !t.trim().is_empty()) {
                if self.friends.write(&f.id, &t) {
                    self.friends_ui.talks.entry(f.id).or_default().push((true, t));
                    self.friends_ui.note.clear();
                } else {
                    self.friends_ui.note = "Ahora no está: solo se le puede escribir cuando tiene el juego abierto.".into();
                }
            }
            match &place {
                Some(p) if here => {
                    if button(Rect::new(rx, 534.0, 300.0, 46.0), "Invitar a mi partida") {
                        self.friends_ui.note = if self.friends.invite(&f.id, p) { "Invitación enviada" } else { "Ahora no está: solo se le puede escribir cuando tiene el juego abierto." }.into();
                    }
                }
                _ => {
                    let l = if !here { "" } else if playing { "A esta partida no se puede invitar" } else { "Para invitar, crea una partida o entra en una" };
                    txt(l, rx, 562.0, fit(FontKind::Ui, l, 17.0, 300.0), DIM);
                }
            }
            let sure = self.friends_ui.sure == Some(f.id);
            if small_button(Rect::new(rx + 320.0, 540.0, 150.0, 34.0), if sure { "¿Seguro?" } else { "Quitar" }) {
                if sure {
                    self.friends.remove(&f.id);
                    (self.friends_ui.with, self.friends_ui.sure) = (None, None);
                } else {
                    self.friends_ui.sure = Some(f.id);
                }
            }
        } else {
            txt("Añadir a alguien", rx, 168.0, 26.0, GOLD);
            let l = "Uno crea el código y el otro lo escribe. Los dos, con el juego abierto.";
            txt(l, rx, 200.0, fit(FontKind::Ui, l, 17.0, 470.0), DIM);
            match self.friends.offer() {
                Some((code, ready)) => {
                    round_rect(Rect::new(rx, 220.0, 470.0, 86.0), 8.0, Color::new(0.03, 0.07, 0.07, 0.7));
                    if ready {
                        txt(&code, rx + 14.0, 252.0, fit(FontKind::Ui, &code, 26.0, 320.0), GOLD);
                        let l = "Dáselo a tu amigo: vale para una persona y diez minutos.";
                        txt(l, rx + 14.0, 288.0, fit(FontKind::Ui, l, 16.0, 440.0), DIM);
                        if small_button(Rect::new(rx + 350.0, 228.0, 110.0, 34.0), if get_time() - self.copied < 2.0 { "Copiado" } else { "Copiar" }) {
                            macroquad::miniquad::window::clipboard_set(&code);
                            self.copied = get_time();
                        }
                    } else {
                        txt("Preparando el código…", rx + 14.0, 270.0, 20.0, DIM);
                    }
                }
                None => {
                    if button(Rect::new(rx, 226.0, 300.0, 48.0), "Crear un código") {
                        self.settings.friends = true;
                        self.friends_ui.note.clear();
                        self.friends.make_offer();
                    }
                }
            }
            text_field(Rect::new(rx, 356.0, 300.0, 40.0), "O escribe el suyo", &mut self.friends_ui.code, 22, &mut self.focus, 40, addr_char);
            if small_button(Rect::new(rx + 310.0, 356.0, 75.0, 40.0), "Pegar") {
                self.friends_ui.code = macroquad::miniquad::window::clipboard_get().unwrap_or_default().trim().chars().take(40).collect();
            }
            let asking = self.friends.asking();
            let enter = self.focus == 22 && is_key_pressed(KeyCode::Enter);
            if (small_button(Rect::new(rx + 393.0, 356.0, 77.0, 40.0), if asking { "…" } else { "Añadir" }) || enter) && !asking {
                self.settings.friends = true;
                let ok = self.friends.ask(&self.friends_ui.code);
                self.friends_ui.note = if ok { "Buscando a tu amigo…" } else { "Ese código no es válido: son tres palabras y un número, como mendi-itsaso-haize-42." }.into();
                if ok {
                    self.friends_ui.code.clear();
                }
            }
            for (k, l) in ["Todo va cifrado de su equipo al tuyo y sin cuentas: nadie más puede leerlo.", "Tus amigos ven si estás jugando, a qué modo y en qué mapa. Nadie más."].iter().enumerate() {
                txt(l, rx, 470.0 + k as f32 * 26.0, fit(FontKind::Ui, l, 17.0, 470.0), DIM);
            }
        }
        let l = &self.friends_ui.note;
        txt(l, rx, 610.0, fit(FontKind::Ui, l, 17.0, 470.0), GOLD);

        txt("Que mis amigos vean cuándo juego", rx, 671.0, fit(FontKind::Ui, "Que mis amigos vean cuándo juego", 19.0, 420.0), DIM);
        if ajustes::tick(Rect::new(rx + 436.0, 648.0, 34.0, 34.0), self.settings.friends) {
            self.settings.friends ^= true;
        }
        let close = button(Rect::new(x, 646.0, 260.0, 42.0), "Volver") || is_key_pressed(KeyCode::Escape);
        if close {
            self.settings.save();
            (self.friends_ui.open, self.friends_ui.sure, self.focus) = (false, None, 0);
        }
        close
    }
}
