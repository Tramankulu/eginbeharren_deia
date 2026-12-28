//! Lo que le pasa al campo de batalla sin que dispare nadie: morteros, artillería, lluvia y
//! tormenta; y lo que se nota en el cuerpo: caídas, el casco y la protección al reaparecer.

use super::*;

/// Segundos con protección al reaparecer, y cuánto se puede uno mover sin perderla
pub const SHIELD_TIME: f32 = 4.0;
const SHIELD_ROOM: f32 = 1.5;
/// Velocidad al caer desde la que duele, y con la que se muere (4 y 9 metros)
const FALL_HURTS: f32 = 11.4;
const FALL_KILLS: f32 = 17.0;
/// Una de cada seis veces, el casco para el tiro que iba a matar
const HELMET_LUCK: f32 = 0.16;
/// Cuándo se avisa y cuándo sale quien no se mueve
const IDLE_WARN: f32 = 150.0;
pub const IDLE_OUT: f32 = 180.0;
const IDLE_TEXT: &str = "Llevabas mucho rato sin moverte y has dejado el sitio libre";
/// Con cuánta antelación se oye venir un proyectil
const WARNING: f32 = 1.5;
/// Un mortero hiere, pero no mata a quien está sano
const MORTAR_MAX: f32 = 60.0;
/// La artillería que se pide: cuántos, dónde caen y a cuánto hay que estar
const STRIKE_SHELLS: usize = 8;
const STRIKE_SPREAD: f32 = 9.0;
const STRIKE_MIN: f32 = 18.0;
/// Lo que tarda en aparecer la radio, al empezar y después de usarse
const RADIO_FIRST: f32 = 45.0;
const RADIO_AGAIN: f32 = 90.0;

/// Proyectil que viene de camino.
struct Shell {
    pos: V3,
    t: f32,
    warned: bool,
    /// Quién lo ha pedido; nadie, si es un mortero perdido
    owner: Option<usize>,
    /// Los de solo efecto no hacen daño
    harm: bool,
}

pub struct War {
    shells: Vec<Shell>,
    mortar_t: f32,
    radio_t: f32,
    /// Lluvia (0 a 1), hacia dónde va, cuánto dura y cuándo cae el rayo siguiente
    pub rain: f32,
    rain_to: f32,
    rain_t: f32,
    bolt_t: f32,
    /// `DEIA_GUERRA`: que pase todo enseguida y al lado, para mirarlo
    show: bool,
}

impl War {
    pub fn new() -> War {
        War { shells: Vec::new(), mortar_t: 60.0, radio_t: RADIO_FIRST, rain: 0.0, rain_to: 0.0, rain_t: 60.0, bolt_t: 10.0, show: std::env::var_os("DEIA_GUERRA").is_some() }
    }

    pub fn calm(&self) -> bool {
        self.shells.is_empty()
    }
}

/// En Túnez no llueve y en Stalingrado ya nieva.
pub fn can_rain(map: u32) -> bool {
    !matches!(map, crate::world::TUNIS | crate::world::STATION)
}

/// Dónde caería la artillería pedida así: ni a los pies ni fuera del mapa.
pub fn strike_spot(w: &World, eye: V3, dir: V3) -> Option<V3> {
    let at = eye + dir * w.raycast(eye, dir, 250.0)?;
    (at.dist_flat(eye) >= STRIKE_MIN && at.x.abs() < w.half && at.z.abs() < w.half).then_some(at)
}

impl Server {
    /// Al empezar una partida: a veces ya está lloviendo.
    pub(super) fn reset_war(&mut self) {
        self.war = War::new();
        self.war.mortar_t = self.rng.range(35.0, 80.0);
        if self.cfg.weather && can_rain(self.world.map_id) {
            self.war.rain_t = self.rng.range(40.0, 160.0);
            if self.rng.chance(0.3) {
                self.war.rain_to = self.rng.range(0.4, 1.0);
                self.war.rain = self.war.rain_to;
            }
        }
        if self.war.show {
            (self.war.mortar_t, self.war.radio_t) = (4.0, 2.0);
            if self.cfg.weather && can_rain(self.world.map_id) {
                (self.war.rain, self.war.rain_to, self.war.rain_t, self.war.bolt_t) = (1.0, 1.0, 400.0, 3.0);
            }
        }
    }

    pub(super) fn update_war(&mut self, dt: f32) {
        if self.war.show && !self.slots.iter().flatten().any(|s| s.alive && !s.is_bot()) {
            (self.war.mortar_t, self.war.radio_t) = (9.0, 1.0);
        }
        self.update_weather(dt);
        self.update_shells(dt);
        if self.phase != Phase::Playing {
            return;
        }
        if self.cfg.mortar > 0 {
            self.war.mortar_t -= dt;
            if self.war.mortar_t <= 0.0 {
                self.war.mortar_t = self.rng.range(60.0, 130.0);
                self.barrage();
            }
        }
        self.update_radio(dt);
    }

    fn update_weather(&mut self, dt: f32) {
        if !self.cfg.weather || !can_rain(self.world.map_id) {
            self.war.rain = 0.0;
            return;
        }
        let w = &mut self.war;
        w.rain_t -= dt;
        if w.rain_t <= 0.0 {
            // Tras la lluvia escampa siempre; estando seco, llueve la mitad de las veces
            let wet = w.rain_to > 0.0;
            w.rain_to = if !wet && self.rng.chance(0.5) { self.rng.range(0.4, 1.0) } else { 0.0 };
            w.rain_t = if w.rain_to > 0.0 { self.rng.range(80.0, 200.0) } else { self.rng.range(100.0, 260.0) };
        }
        w.rain += (w.rain_to - w.rain).clamp(-dt / 30.0, dt / 30.0);
        if w.rain > 0.65 {
            w.bolt_t -= dt;
            if w.bolt_t <= 0.0 {
                w.bolt_t = self.rng.range(8.0, 26.0);
                let far = self.rng.range(3.0, 45.0) as u8;
                self.push(Ev::Bolt { far });
            }
        }
    }

    /// Unos cuantos proyectiles de mortero cerca de donde hay gente, pero no encima.
    fn barrage(&mut self) {
        let people: Vec<V3> = self.slots.iter().flatten().filter(|s| s.alive && !s.is_bot()).map(|s| s.ps.pos).collect();
        let near = |p: &V3| people.iter().map(|q| q.dist_flat(*p)).fold(f32::MAX, f32::min);
        let spots: Vec<V3> = self.world.waypoints.iter().copied().filter(|p| (12.0..if self.war.show { 20.0 } else { 45.0 }).contains(&near(p))).collect();
        if spots.is_empty() {
            return;
        }
        let c = spots[self.rng.index(spots.len())];
        let n = 5 + self.rng.index(4);
        for k in 0..n {
            let at = c + v3(self.rng.range(-14.0, 14.0), 0.0, self.rng.range(-14.0, 14.0));
            let t = 2.0 + k as f32 * self.rng.range(1.2, 1.9);
            self.shell(at, t, None, self.cfg.mortar > 1);
        }
    }

    fn shell(&mut self, at: V3, t: f32, owner: Option<usize>, harm: bool) {
        // Cae del cielo: si hay un tejado, estalla en él
        let half = self.world.half - 1.0;
        let top = v3(at.x.clamp(-half, half), 70.0, at.z.clamp(-half, half));
        let y = self.world.raycast(top, -V3::UP, 90.0).map_or(self.world.floor_at(top), |d| 70.0 - d);
        self.war.shells.push(Shell { pos: v3(top.x, y + 0.1, top.z), t, warned: false, owner, harm });
    }

    fn update_shells(&mut self, dt: f32) {
        let mut landed = Vec::new();
        let mut coming = Vec::new();
        for s in self.war.shells.iter_mut() {
            s.t -= dt;
            if s.t < WARNING && !s.warned {
                s.warned = true;
                coming.push(s.pos);
            }
            if s.t <= 0.0 {
                landed.push((s.pos, s.owner, s.harm));
            }
        }
        self.war.shells.retain(|s| s.t > 0.0);
        for pos in coming {
            self.push(Ev::Shell { pos, landed: false });
        }
        for (pos, owner, harm) in landed {
            self.push(Ev::Shell { pos, landed: true });
            let owner = owner.filter(|&o| self.slots[o].is_some());
            match owner {
                Some(_) => self.blast(pos, owner, 8.0, 240.0, false, weapon::ARTILLERY),
                None if harm => self.blast(pos, None, 7.0, MORTAR_MAX, false, weapon::MORTAR),
                None => {}
            }
        }
    }

    /// Daño de algo que revienta en `pos`. No hiere a los compañeros de quien lo ha lanzado
    /// ni atraviesa paredes, salvo con `through`.
    pub(super) fn blast(&mut self, pos: V3, owner: Option<usize>, radius: f32, max_dmg: f32, through: bool, w: u8) {
        let teams = self.mode.teams();
        let owner_team = owner.and_then(|o| self.slots[o].as_ref()).map(|s| s.team);
        let origin = pos + V3::UP * 0.3;
        for i in 0..self.slots.len() {
            let Some(s) = self.slots[i].as_ref().filter(|s| s.alive) else { continue };
            if !through && teams && Some(i) != owner && Some(s.team) == owner_team {
                continue;
            }
            let c = s.ps.pos + V3::UP * 0.9;
            let d = c.dist(pos);
            if d < radius && (through || self.world.los(origin, c)) {
                let dmg = (max_dmg * (1.0 - d / radius).powf(1.3) + 10.0).min(max_dmg);
                self.damage(i, dmg, owner, w, false, pos);
            }
        }
    }

    /// La carga explosiva: más que una granada, y revienta lo tapiado. Junto a un tanque
    /// revientan también su munición y su depósito.
    pub(super) fn charge(&mut self, pos: V3, owner: Option<usize>) {
        self.push(Ev::Explosion { pos, big: true });
        for k in 0..self.world.planks.len() {
            if self.world.planks[k] > 0 && self.world.gaps[k].foot(0.0).dist_flat(pos) < 5.0 && pos.y < 3.0 {
                self.break_boards(k, PLANKS);
            }
        }
        self.blast(pos, owner, 10.0, 420.0, false, weapon::CHARGE);
        let tank = self.world.props.iter().find_map(|p| match p {
            crate::world::Prop::Tank(t) if t.dist_flat(pos) < 5.0 => Some(*t + V3::UP * 2.6),
            _ => None,
        });
        if let Some(t) = tank {
            self.push(Ev::Explosion { pos: t, big: true });
            self.blast(t, owner, 13.0, 300.0, false, weapon::CHARGE);
        }
    }

    // ---- Radio de artillería ----

    /// Hay una en el mapa o la lleva alguien; si no, al rato aparece otra.
    fn update_radio(&mut self, dt: f32) {
        if !self.cfg.radio || !self.war.calm() || self.hq_spots.is_empty() {
            return;
        }
        let there = self.drops.iter().any(|d| d.0.gun == FIELD_RADIO) || self.slots.iter().flatten().any(|s| s.alive && s.ps.strikes > 0);
        if there {
            self.war.radio_t = RADIO_AGAIN;
            return;
        }
        self.war.radio_t -= dt;
        if self.war.radio_t <= 0.0 {
            let mut p = self.hq_spots[self.rng.index(self.hq_spots.len())];
            if self.war.show {
                p = self.slots.iter().flatten().find(|s| s.alive && !s.is_bot()).map_or(p, |s| s.ps.pos + V3::from_yaw(s.ps.yaw) * 3.0);
            }
            self.drop_radio(p);
            self.announce("Hay una radio de artillería en el mapa: ¡encuéntrala!", tone::ALERT);
        }
    }

    pub(super) fn drop_radio(&mut self, p: V3) {
        let yaw = self.rng.range(0.0, 6.0);
        self.push_drop(p, yaw, FIELD_RADIO, 0, 0);
        // Espera a que la encuentren
        self.drops.last_mut().unwrap().3 = f32::MAX;
    }

    /// Quien lleva la radio pide fuego adonde mira con los prismáticos.
    pub(super) fn strike(&mut self, id: usize, eye: V3, dir: V3) {
        let s = self.slots[id].as_ref().unwrap();
        if s.ps.strikes == 0 || self.phase == Phase::Intermission {
            return;
        }
        let Some(at) = strike_spot(&self.world, eye, dir) else { return };
        let s = self.slots[id].as_mut().unwrap();
        s.ps.strikes -= 1;
        let name = s.name.clone();
        for k in 0..STRIKE_SHELLS {
            let (a, r) = (self.rng.range(0.0, std::f32::consts::TAU), STRIKE_SPREAD * self.rng.f().sqrt());
            self.shell(at + v3(a.cos() * r, 0.0, a.sin() * r), 3.5 + k as f32 * 0.55, Some(id), true);
        }
        self.war.radio_t = RADIO_AGAIN;
        self.announce(format!("{name} ha pedido fuego de artillería"), tone::ALERT);
    }

    // ---- El cuerpo ----

    /// Golpe al caer desde alto. Los zombis no lo notan.
    pub(super) fn fall(&mut self, id: usize, speed: f32) {
        if speed > FALL_HURTS && !self.slots[id].as_ref().unwrap().zombie {
            let dmg = 100.0 * ((speed - FALL_HURTS) / (FALL_KILLS - FALL_HURTS)).min(1.0);
            let from = self.slots[id].as_ref().unwrap().ps.pos;
            self.damage(id, dmg.max(12.0), None, weapon::FALL, false, from);
        }
    }

    /// Lo que se pierde al disparar, al alejarse o con el tiempo.
    pub(super) fn fade_shields(&mut self, dt: f32) {
        for s in self.slots.iter_mut().flatten().filter(|s| s.shield > 0.0) {
            s.shield = if s.ps.pos.dist_flat(s.born) > SHIELD_ROOM { 0.0 } else { s.shield - dt };
        }
    }

    /// ¿Para el casco este tiro? Solo una vez, y se pierde. Contra un francotirador o una
    /// escopeta de cerca no hay casco que valga.
    pub(super) fn saved_by_helmet(&mut self, victim: usize, from: V3, weapon: u8) -> bool {
        let lucky = !matches!(crate::sim::gun(weapon).kind, GunKind::Sniper | GunKind::Shotgun) && (self.war.show || self.rng.chance(HELMET_LUCK));
        let v = self.slots[victim].as_mut().unwrap();
        if !v.helmet || !lucky {
            return false;
        }
        v.helmet = false;
        v.health = v.health.min(20.0);
        v.since_hit = 0.0;
        self.push(Ev::Helmet { who: victim as u8, from });
        true
    }

    /// Quien no toca nada en tres minutos deja el sitio. Quien aloja la partida, no: es suya.
    pub(super) fn watch_idle(&mut self, dt: f32) {
        if self.phase != Phase::Playing || self.cfg.training || self.human_count() < 2 {
            return;
        }
        let (mut warn, mut out) = (Vec::new(), Vec::new());
        for (i, s) in self.slots.iter_mut().enumerate().filter_map(|(i, s)| Some((i, s.as_mut()?))) {
            // Muerto no se puede hacer nada: ese rato no cuenta
            if s.is_bot() || s.addr.ip() == Ipv4Addr::LOCALHOST || !s.alive && s.ready {
                continue;
            }
            let before = s.idle;
            s.idle += dt;
            if before < IDLE_WARN && s.idle >= IDLE_WARN {
                warn.push(i);
            }
            if s.idle >= IDLE_OUT {
                out.push(i);
            }
        }
        for i in warn {
            self.push(Ev::Idle { who: i as u8 });
        }
        for i in out {
            let addr = self.slots[i].as_ref().unwrap().addr;
            let mut w = W::new(s2c::KICKED);
            w.str(IDLE_TEXT);
            for _ in 0..3 {
                let _ = self.sock.send_to(&w.0, addr);
            }
            self.remove(i, "se ha ido: no se movía");
        }
    }
}
