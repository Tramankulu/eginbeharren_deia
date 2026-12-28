//! Teclas que elige el jugador: qué hace cada tecla o botón del ratón.

use crate::KeyCode::{self, *};
use macroquad::prelude::{get_last_key_pressed, is_key_down, is_key_pressed, is_mouse_button_down, is_mouse_button_pressed, MouseButton};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Key(KeyCode),
    Mouse(MouseButton),
}
use Input::*;

const L: Input = Mouse(MouseButton::Left);
const R: Input = Mouse(MouseButton::Right);
const M: Input = Mouse(MouseButton::Middle);

macro_rules! actions {
    ($($name:ident $id:literal $label:literal $main:expr, [$($alt:expr),*];)*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum Action { $($name),* }
        /// Acción, nombre en el archivo de ajustes, texto, tecla de serie y otras que
        /// también valen mientras no se les dé otro uso
        pub const ACTIONS: &[(Action, &str, &str, Input, &[Input])] = &[$((Action::$name, $id, $label, $main, &[$($alt),*])),*];
    };
}
actions! {
    Forward "adelante" "Avanzar" Key(W), [Key(Up)];
    Back "atras" "Retroceder" Key(S), [Key(Down)];
    Left "izquierda" "Izquierda" Key(A), [Key(KeyCode::Left)];
    Right "derecha" "Derecha" Key(D), [Key(KeyCode::Right)];
    Jump "saltar" "Saltar" Key(Space), [];
    Crouch "agacharse" "Agacharse" Key(C), [Key(LeftControl)];
    Prone "tumbarse" "Tumbarse" Key(Z), [];
    Sprint "correr" "Correr / aguantar el pulso" Key(LeftShift), [];
    Fire "disparar" "Disparar" L, [];
    Aim "apuntar" "Apuntar" R, [];
    Reload "recargar" "Recargar" Key(KeyCode::R), [];
    Melee "culatazo" "Culatazo" Key(V), [Key(E), M];
    Grenade "granada" "Granada" Key(G), [];
    Smoke "humo" "Humo" Key(H), [Key(Key4)];
    Use "usar" "Usar / coger" Key(F), [];
    Gun1 "arma1" "Arma corta" Key(Key1), [];
    Gun2 "arma2" "Arma larga" Key(Key2), [];
    Swap "cambiar_arma" "Cambiar de arma" Key(Q), [];
    Kit "equipamiento" "Equipamiento" Key(KeyCode::L), [];
    Team "equipo" "Equipo" Key(KeyCode::M), [];
    Chat "chat" "Chat" Key(T), [];
    TeamChat "chat_equipo" "Chat de equipo" Key(Y), [];
    Talk "hablar" "Hablar" Key(B), [];
    Order "ordenes" "¡Seguidme! (a los bots)" Key(X), [];
    Scores "marcador" "Marcador" Key(Tab), [];
    Film "guardar_video" "Guardar la repetición en vídeo" Key(F9), [];
    Charge "carga" "Carga explosiva" Key(Key3), [Key(K)];
    Glass "prismaticos" "Prismáticos" Key(Key5), [Key(P)];
    NextGun "arma_siguiente" "Siguiente arma (entrenamiento)" Key(N), [];
}

/// Teclas que se pueden elegir, con el nombre con que se guardan y se enseñan.
const NAMES: &[(KeyCode, &str)] = &[
    (A, "A"), (B, "B"), (C, "C"), (D, "D"), (E, "E"), (F, "F"), (G, "G"), (H, "H"), (I, "I"), (J, "J"), (K, "K"), (KeyCode::L, "L"), (KeyCode::M, "M"),
    (N, "N"), (O, "O"), (P, "P"), (Q, "Q"), (KeyCode::R, "R"), (S, "S"), (T, "T"), (U, "U"), (V, "V"), (W, "W"), (X, "X"), (Y, "Y"), (Z, "Z"),
    (Key0, "0"), (Key1, "1"), (Key2, "2"), (Key3, "3"), (Key4, "4"), (Key5, "5"), (Key6, "6"), (Key7, "7"), (Key8, "8"), (Key9, "9"),
    (F1, "F1"), (F2, "F2"), (F3, "F3"), (F4, "F4"), (F5, "F5"), (F6, "F6"), (F7, "F7"), (F8, "F8"), (F9, "F9"), (F10, "F10"), (F11, "F11"), (F12, "F12"),
    (Kp0, "Num 0"), (Kp1, "Num 1"), (Kp2, "Num 2"), (Kp3, "Num 3"), (Kp4, "Num 4"), (Kp5, "Num 5"), (Kp6, "Num 6"), (Kp7, "Num 7"), (Kp8, "Num 8"), (Kp9, "Num 9"),
    (Up, "↑"), (Down, "↓"), (KeyCode::Left, "←"), (KeyCode::Right, "→"), (Space, "Espacio"), (Tab, "Tab"), (Enter, "Intro"), (KpEnter, "Num Intro"),
    (Backspace, "Retroceso"), (LeftShift, "Mayús izq."), (RightShift, "Mayús der."), (LeftControl, "Ctrl izq."), (RightControl, "Ctrl der."),
    (LeftAlt, "Alt izq."), (RightAlt, "Alt der."), (CapsLock, "Bloq Mayús"), (Comma, ","), (Period, "."), (Minus, "-"), (Semicolon, ";"), (Apostrophe, "'"),
    (LeftBracket, "["), (RightBracket, "]"), (Slash, "/"), (Backslash, "\\"), (GraveAccent, "`"), (Insert, "Insert"), (Delete, "Supr"), (Home, "Inicio"),
    (End, "Fin"), (PageUp, "Re Pág"), (PageDown, "Av Pág"),
];
const BUTTONS: &[(Input, &str)] = &[(L, "Ratón izq."), (R, "Ratón der."), (M, "Ratón central")];

/// Nombre de una tecla (en castellano: `lang::tr` traduce los que hace falta).
pub fn name(i: Input) -> &'static str {
    match i {
        Key(k) => NAMES.iter().find(|n| n.0 == k).map_or("?", |n| n.1),
        m => BUTTONS.iter().find(|b| b.0 == m).map_or("?", |b| b.1),
    }
}

fn parse(s: &str) -> Option<Input> {
    NAMES.iter().find(|n| n.1 == s).map(|n| Key(n.0)).or_else(|| BUTTONS.iter().find(|b| b.1 == s).map(|b| b.0))
}

#[derive(Clone)]
pub struct Keys(Vec<Input>);

impl Keys {
    /// Desde los ajustes guardados (nombre de la acción, nombre de la tecla).
    pub fn new(saved: &[(String, String)]) -> Keys {
        let mut k = Keys(ACTIONS.iter().map(|a| a.3).collect());
        for (id, key) in saved {
            if let (Some(a), Some(i)) = (ACTIONS.iter().find(|a| a.1 == id), parse(key)) {
                k.set(a.0, i);
            }
        }
        k
    }

    /// Solo lo que no es de serie.
    pub fn save(&self) -> Vec<(String, String)> {
        ACTIONS.iter().zip(&self.0).filter(|(a, i)| a.3 != **i).map(|(a, i)| (a.1.to_string(), name(*i).to_string())).collect()
    }

    pub fn get(&self, a: Action) -> Input {
        self.0[a as usize]
    }

    /// Texto de la tecla de una acción (o del botón, si se juega con el mando), para los avisos en pantalla.
    pub fn label(&self, a: Action) -> &'static str {
        crate::mando::label(a).unwrap_or(name(self.get(a)))
    }

    /// Cambia una tecla. Si ya la usaba otra acción, se las intercambian: así
    /// ninguna acción se queda sin tecla ni una tecla hace dos cosas.
    /// Devuelve la otra acción, para poder avisar.
    pub fn set(&mut self, a: Action, i: Input) -> Option<Action> {
        let old = self.get(a);
        let other = self.0.iter().position(|x| *x == i).filter(|&o| o != a as usize);
        if let Some(o) = other {
            self.0[o] = old;
        }
        self.0[a as usize] = i;
        other.map(|o| ACTIONS[o].0)
    }

    fn any(&self, a: Action, f: impl Fn(Input) -> bool) -> bool {
        f(self.get(a)) || ACTIONS[a as usize].4.iter().any(|i| !self.0.contains(i) && f(*i))
    }
    pub fn down(&self, a: Action) -> bool {
        self.any(a, |i| match i {
            Key(k) => is_key_down(k),
            Mouse(b) => is_mouse_button_down(b),
        }) || crate::mando::down(a)
    }
    pub fn pressed(&self, a: Action) -> bool {
        self.any(a, |i| match i {
            Key(k) => is_key_pressed(k),
            Mouse(b) => is_mouse_button_pressed(b),
        }) || crate::mando::pressed(a)
    }
}

/// Lo que se acaba de pulsar, si se puede elegir como tecla.
pub fn just_pressed() -> Option<Input> {
    let key = get_last_key_pressed().filter(|k| NAMES.iter().any(|n| n.0 == *k)).map(Key);
    key.or_else(|| BUTTONS.iter().map(|b| b.0).find(|b| matches!(b, Mouse(m) if is_mouse_button_pressed(*m))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas() {
        for (k, a) in ACTIONS.iter().enumerate() {
            assert_eq!(a.0 as usize, k);
            assert_eq!(parse(name(a.3)), Some(a.3), "{}", a.1);
            assert!(!ACTIONS[..k].iter().any(|b| b.3 == a.3 || b.1 == a.1), "repetida: {}", a.1);
        }
        for (k, n) in NAMES.iter().enumerate() {
            assert!(!NAMES[..k].iter().any(|m| m.0 == n.0 || m.1 == n.1), "repetida: {}", n.1);
        }
        let mut k = Keys::new(&[]);
        assert!(k.save().is_empty());
        // Intercambio, y se conserva al guardar y volver a abrir
        assert_eq!(k.set(Action::Reload, Key(G)), Some(Action::Grenade));
        assert_eq!(k.set(Action::Reload, Key(G)), None);
        assert_eq!((k.get(Action::Reload), k.get(Action::Grenade)), (Key(G), Key(KeyCode::R)));
        k.set(Action::Jump, Mouse(MouseButton::Middle));
        let again = Keys::new(&k.save());
        assert_eq!(again.0, k.0);
        // Lo que no se entiende del archivo no estropea nada
        assert_eq!(Keys::new(&[("saltar".into(), "???".into()), ("volar".into(), "X".into())]).0, Keys::new(&[]).0);
    }
}
